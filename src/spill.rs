//! Temporary files for comparisons that do not fit in memory, in a folder of their own in the
//! temp directory; dropping a [`Spill`] deletes the files it made and then the folder. Every file is
//! written through the space guard, so a comparison that outgrows the volume stops with a sentence
//! instead of taking the disk with it.

use std::cell::RefCell;
use std::fs::File;
use std::io::{self, BufReader, BufWriter, Read};
use std::path::{Path, PathBuf};

pub(crate) struct Spill {
    dir: PathBuf,
    made: RefCell<Vec<PathBuf>>,
}

/// What [`Spill::create`] hands out: a buffered file that stops a run before it takes the volume,
/// because a comparison spills files as large as the data being compared and nobody asked first.
pub(crate) type SpillWriter = crate::decompress::SpaceGuard<BufWriter<File>>;

impl Spill {
    pub fn new(name: &str) -> io::Result<Spill> {
        let dir = crate::decompress::temp_file(name)
            .parent()
            .map(Path::to_path_buf)
            .unwrap_or_else(std::env::temp_dir);
        std::fs::create_dir_all(&dir)?;
        Ok(Spill {
            dir,
            made: RefCell::new(Vec::new()),
        })
    }

    pub fn path(&self, name: &str) -> PathBuf {
        self.dir.join(name)
    }

    pub fn create(&self, name: &str) -> io::Result<SpillWriter> {
        let p = self.path(name);
        let w = crate::decompress::create_guarded(&p, 64 << 10)?;
        self.made.borrow_mut().push(p);
        Ok(w)
    }

    pub fn open(&self, name: &str) -> io::Result<BufReader<File>> {
        Ok(BufReader::with_capacity(
            256 << 10,
            File::open(self.path(name))?,
        ))
    }
}

impl Drop for Spill {
    fn drop(&mut self) {
        for p in self.made.borrow().iter() {
            let _ = std::fs::remove_file(p);
        }
        // Only when that left it empty.
        let _ = std::fs::remove_dir(&self.dir);
    }
}

/// Fills `b` from `r`: false at the end (a cut-off record counts as the end).
pub(crate) fn read_record(r: &mut impl Read, b: &mut [u8]) -> io::Result<bool> {
    match r.read_exact(b) {
        Ok(()) => Ok(true),
        Err(e) if e.kind() == io::ErrorKind::UnexpectedEof => Ok(false),
        Err(e) => Err(e),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_space::with_free;
    use std::io::Write;

    /// A spill that outgrows the volume stops with the reason, and its half-written file goes with
    /// the [`Spill`] rather than staying behind to be wondered at.
    #[test]
    fn a_spill_stops_before_it_takes_the_volume() {
        let s = Spill::new("spill-guard-runaway").unwrap();
        let dir = s.dir.clone();
        let p = s.path("runaway.bin");
        let chunk = vec![7u8; 1 << 20];
        let out = with_free(1, || {
            let mut w = s.create("runaway.bin").unwrap();
            let mut e = None;
            for _ in 0..64 {
                if let Err(x) = w.write_all(&chunk) {
                    e = Some(x);
                    break;
                }
            }
            e
        });
        let e = out.expect("a volume with a byte free cannot hold 64 MB of spill");
        assert_eq!(e.kind(), io::ErrorKind::StorageFull, "{e}");
        assert!(e.to_string().contains("free"), "{e}");
        assert!(
            p.exists(),
            "the partial file is there while the Spill lives"
        );
        drop(s);
        assert!(!p.exists(), "dropping the Spill takes the partial file");
        assert!(!dir.exists(), "and its folder");
    }

    /// A volume with room is not asked about at all before the first look, and a spill that fits
    /// writes every byte.
    #[test]
    fn a_spill_with_room_writes_everything() {
        let s = Spill::new("spill-guard-normal").unwrap();
        let p = s.path("whole.bin");
        let data: Vec<u8> = (0..600_000).map(|i| (i % 251) as u8).collect();
        with_free(1 << 40, || {
            let mut w = s.create("whole.bin").unwrap();
            w.write_all(&data).unwrap();
            w.flush().unwrap();
        });
        assert_eq!(std::fs::read(&p).unwrap(), data);
        // Read back through the Spill's own reader, which is how a comparison returns to it.
        let mut back = Vec::new();
        s.open("whole.bin").unwrap().read_to_end(&mut back).unwrap();
        assert_eq!(back, data);
        drop(s);
        assert!(!p.exists());
    }
}
