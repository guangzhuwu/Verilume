//! What a file was when something read it, so that a write later on can be checked against it.
//!
//! A document's text points *into* the file it was opened from: an unedited piece is an offset,
//! not a copy (see [`crate::file::Source`]). Writing such a document back does not merely lose the
//! edits of whoever read the file next — it replaces bytes this process never saw. So something has
//! to answer "is this still the file I read?" before a write replaces a file, and neither cheap
//! answer is enough on its own:
//!
//! * the length misses an edit that kept it (a fixed-width record corrected in place, a
//!   same-length re-serialization);
//! * the change time misses anything done within the resolution it counts (a second on FAT and
//!   most network volumes), and it is no witness anyway — a restore, a copy or `touch -r` sets it
//!   to whatever the tool likes.
//!
//! A witness therefore carries the length and the time *and* the digests of three fixed windows:
//! the beginning, the middle and the end. Re-reading them where they were taken tells the two
//! hazards apart, which is what a user needs to be told: a log that grew at the end is not the same
//! thing as a file rewritten under them. The cost is constant, three windows of a few kilobytes,
//! whether the file is a kilobyte or fifty gigabytes.

use std::path::Path;
use std::time::{Duration, SystemTime};

use sha2::{Digest, Sha256};

use crate::file::{file_id, file_id_of, read_exact_at, Source};

/// Bytes digested at each window. A change further in than these three windows is not noticed,
/// which is the accepted cost: the alternative is to hash the file, and that is a whole read of a
/// file this program exists to open without reading.
const WINDOW: u64 = 64 * 1024;

/// The digests of a file's three windows, with the offsets they were taken at. A witness re-reads
/// *its own* offsets rather than the new file's, because where the windows were is what separates
/// an append from a rewrite.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Probe {
    /// `(offset, digest from there)`, at the start, the middle and the end.
    windows: [(u64, [u8; 32]); 3],
    /// The length the windows were taken over, which says how many bytes each covers.
    len: u64,
}

impl Probe {
    /// The offsets of the windows of a file `len` bytes long. A file shorter than three windows
    /// overlaps them, so its last window ends where the file does.
    fn starts(len: u64) -> [u64; 3] {
        [0, len / 2, len.saturating_sub(WINDOW)]
    }

    /// Digests the windows, with `read` supplying the bytes from an offset. A `false` from `read`
    /// gives the witness up rather than guessing: without a probe, a witness compares length and
    /// time as it did before this existed, so a file that is merely slow never blocks a write.
    fn measure(len: u64, mut read: impl FnMut(u64, &mut [u8]) -> bool) -> Option<Probe> {
        let mut windows = [(0u64, [0u8; 32]); 3];
        for (i, start) in Probe::starts(len).into_iter().enumerate() {
            let n = WINDOW.min(len.saturating_sub(start)) as usize;
            let mut buf = vec![0u8; n];
            if !read(start, &mut buf) {
                return None;
            }
            windows[i] = (start, Sha256::digest(&buf).into());
        }
        Some(Probe { windows, len })
    }

    /// How many bytes of the window at `i` were read: all of them up to the witnessed length.
    fn span(&self, i: usize) -> u64 {
        WINDOW.min(self.len.saturating_sub(self.windows[i].0))
    }

    /// Whether every window still holds the same bytes.
    fn holds(&self, mut read: impl FnMut(u64, &mut [u8]) -> bool) -> bool {
        (0..self.windows.len()).all(|i| {
            let (start, want) = self.windows[i];
            let mut buf = vec![0u8; self.span(i) as usize];
            read(start, &mut buf) && Sha256::digest(&buf).as_slice() == want
        })
    }

    /// Whether the first window still holds: an appending writer leaves the front of a file alone.
    fn front_holds(&self, mut read: impl FnMut(u64, &mut [u8]) -> bool) -> bool {
        let (start, want) = self.windows[0];
        let mut buf = vec![0u8; self.span(0) as usize];
        read(start, &mut buf) && Sha256::digest(&buf).as_slice() == want
    }
}

/// What a file was: enough to tell, later, whether it is still that.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Witness {
    len: u64,
    modified: Option<SystemTime>,
    /// Which file the path named, as volume and number: `None` where that cannot be read, and for
    /// a source with no path at all.
    id: Option<(u64, u64)>,
    probe: Option<Probe>,
}

/// How a file is no longer the one a witness was taken of.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Stale {
    /// The path names another file: a rotated log, or a writer that replaced it wholesale. Nothing
    /// the document points into is here any more.
    Replaced,
    /// The same file, with bytes moved where the document read them.
    Rewritten,
    /// The file grew by `by` bytes and its front is as it was: an appending writer, as a log is.
    Appended { by: u64 },
    /// The file lost `by` bytes from its end.
    Truncated { by: u64 },
}

impl Witness {
    /// The witness of what a source holds. The windows come through the source, so a witness is of
    /// the bytes a document can actually see. A remote one is not probed: three round trips to ask
    /// a question its length answers well enough, over a link that may be down.
    pub fn of(source: &Source) -> Witness {
        let probe = match (source.path(), source.is_remote()) {
            (Some(_), false) => {
                Probe::measure(source.len(), |off, buf| source.read_into(off, buf).is_ok())
            }
            _ => None,
        };
        Witness {
            len: source.len(),
            modified: source.modified(),
            // Taken from the path, as `at` and `stale` take theirs, so the two are the same kind of
            // answer.
            id: source.path().and_then(file_id),
            probe,
        }
    }

    /// The witness of the file `path` names now, or `None` when there is no such file.
    pub fn at(path: &Path) -> Option<Witness> {
        let file = std::fs::File::open(path).ok()?;
        let meta = file.metadata().ok()?;
        if !meta.is_file() {
            return None;
        }
        let len = meta.len();
        Some(Witness {
            len,
            modified: meta.modified().ok(),
            id: file_id_of(&file),
            probe: Probe::measure(len, |off, buf| read_exact_at(&file, buf, off).is_ok()),
        })
    }

    /// How the file `path` names is no longer what this witness was of, or `None` when it is, or
    /// when there is no file to compare with. A file that is gone is not a warning: writing the
    /// document brings it back, and its absence is not another program holding a newer version.
    pub fn stale(&self, path: &Path) -> Option<Stale> {
        let file = std::fs::File::open(path).ok()?;
        let meta = file.metadata().ok()?;
        if !meta.is_file() {
            return None;
        }
        let read = |off: u64, buf: &mut [u8]| read_exact_at(&file, buf, off).is_ok();
        // Another file behind the same name is the worst case and the only one the rest of the
        // answers cannot be inferred from, so it comes first.
        if let (Some(was), Some(now)) = (self.id, file_id_of(&file)) {
            if was != now {
                return Some(Stale::Replaced);
            }
        }
        let len = meta.len();
        if len == self.len {
            // The same length says nothing, and a change time that moved says nothing either: a
            // touch, a restore or a copy of identical bytes is not a hazard worth a question.
            return if self.probe.is_none_or(|p| p.holds(read)) {
                None
            } else {
                Some(Stale::Rewritten)
            };
        }
        match self.probe {
            // Without a probe, growth is the weaker thing that is still known to be true.
            None => Some(grew(len, self.len)),
            Some(p) if len > self.len && p.front_holds(read) => {
                Some(Stale::Appended { by: len - self.len })
            }
            Some(_) => Some(grew(len, self.len)),
        }
    }

    /// Whether the file `path` names still has the bytes this witness was taken over. True when
    /// there is no probe to check, and for a file that is gone.
    pub fn intact(&self, path: &Path) -> bool {
        let Some(probe) = self.probe else { return true };
        match std::fs::File::open(path) {
            Ok(f) => probe.holds(|off, buf| read_exact_at(&f, buf, off).is_ok()),
            Err(_) => true,
        }
    }

    /// The length this witness was taken over.
    pub fn len(&self) -> u64 {
        self.len
    }

    /// Whether there was nothing to witness, which is why such a document has nothing to lose.
    pub fn is_empty(&self) -> bool {
        self.len == 0
    }

    /// The change time this witness holds, which a document also keeps for its own use.
    pub fn modified(&self) -> Option<SystemTime> {
        self.modified
    }

    /// Which file this was taken of, as volume and number, or `None` when the file could not be
    /// asked and when the source has no file behind it. Names are not the same thing as this answer:
    /// a volume that ignores the case of letters, a name in Apple's decomposed spelling and a symlink
    /// each give one file several of them.
    pub fn file_id(&self) -> Option<(u64, u64)> {
        self.id
    }

    /// A short digest of this witness, for naming what a file looked like when it was last seen.
    /// Fixed cost, like the witness itself, rather than a hash of the whole file.
    pub fn digest(&self) -> String {
        let bytes: [u8; 32] = Sha256::digest(self.to_bytes()).into();
        crate::readback::hex_sha256(&bytes)
    }

    /// The witness as a fixed number of bytes, for a cache that has to answer, when it is read
    /// back on the next run, whether the file it describes is still the one that was read.
    ///
    /// Fixed size on purpose: a cache cut short by a full disk then fails the length check instead
    /// of being trusted with half a witness, and a witness is the only thing standing between a
    /// saved index and the line numbers of another file.
    pub fn to_bytes(&self) -> [u8; BYTES] {
        /// A time counted from the epoch, which is what every real volume gives; the sentinel
        /// marks "this witness holds no time" rather than a date.
        fn nanos(t: SystemTime) -> Option<i64> {
            Some(t.duration_since(SystemTime::UNIX_EPOCH).ok()?.as_nanos() as i64)
        }
        let mut b = [0u8; BYTES];
        b[..4].copy_from_slice(&MAGIC);
        let at = self.modified.and_then(nanos);
        b[4] = at.is_some() as u8
            | ((self.id.is_some() as u8) << 1)
            | ((self.probe.is_some() as u8) << 2);
        b[5..13].copy_from_slice(&self.len.to_le_bytes());
        b[13..21].copy_from_slice(&at.unwrap_or(UNKNOWN_TIME).to_le_bytes());
        let (dev, ino) = self.id.unwrap_or((UNKNOWN_ID, UNKNOWN_ID));
        b[21..29].copy_from_slice(&dev.to_le_bytes());
        b[29..37].copy_from_slice(&ino.to_le_bytes());
        if let Some(p) = &self.probe {
            b[PROBE..PROBE + 8].copy_from_slice(&p.len.to_le_bytes());
            for (i, (off, digest)) in p.windows.iter().enumerate() {
                let w = WINDOWS + i * 40;
                b[w..w + 8].copy_from_slice(&off.to_le_bytes());
                b[w + 8..w + 40].copy_from_slice(digest);
            }
        }
        b
    }

    /// The other half of [`Witness::to_bytes`]: `None` for anything this did not write, so that a
    /// cache made by another version, of another file, or only partly on disk is no cache at all.
    pub fn from_bytes(b: &[u8]) -> Option<Witness> {
        if b.len() != BYTES || b[..4] != MAGIC || b[4] & !0b111 != 0 {
            return None;
        }
        let num =
            |k: usize| -> Option<u64> { Some(u64::from_le_bytes(b[k..k + 8].try_into().ok()?)) };
        let len = num(5)?;
        let modified = if b[4] & 1 != 0 {
            let n = i64::from_le_bytes(b[13..21].try_into().ok()?);
            if n == UNKNOWN_TIME {
                return None;
            }
            SystemTime::UNIX_EPOCH.checked_add(Duration::from_nanos(n as u64))
        } else {
            None
        };
        let id = if b[4] & 2 != 0 {
            let (dev, ino) = (num(21)?, num(29)?);
            (dev != UNKNOWN_ID && ino != UNKNOWN_ID).then_some((dev, ino))
        } else {
            None
        };
        let probe = if b[4] & 4 != 0 {
            let mut windows = [(0u64, [0u8; 32]); 3];
            for (i, w) in windows.iter_mut().enumerate() {
                let at = WINDOWS + i * 40;
                let mut digest = [0u8; 32];
                digest.copy_from_slice(&b[at + 8..at + 40]);
                *w = (num(at)?, digest);
            }
            Some(Probe {
                windows,
                len: num(37)?,
            })
        } else {
            None
        };
        Some(Witness {
            len,
            modified,
            id,
            probe,
        })
    }
}

/// Size of [`Witness::to_bytes`], the same for a kilobyte file and a terabyte one.
pub const BYTES: usize = WINDOWS + 3 * 40;
/// The four bytes that say what wrote these. A cache of an older layout fails here, not later,
/// where a wrong answer would be a wrong line number.
const MAGIC: [u8; 4] = *b"BTW1";
/// Where the probe writes: its length, then the three windows it measured.
const PROBE: usize = 37;
/// Where the three windows begin, each an offset it was taken at and the digest of the bytes there.
const WINDOWS: usize = PROBE + 8;
/// The change time of a witness that holds none.
const UNKNOWN_TIME: i64 = i64::MIN;
/// Half of a file id that holds none. Both halves are checked together, so one sentinel is enough.
const UNKNOWN_ID: u64 = u64::MAX;

/// The answer for a length that moved without the front holding: which way, and by how much.
fn grew(now: u64, was: u64) -> Stale {
    if now > was {
        Stale::Appended { by: now - was }
    } else if now < was {
        Stale::Truncated { by: was - now }
    } else {
        Stale::Rewritten
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::file::OpenMode;
    use std::io::{Read, Seek, SeekFrom, Write};
    use std::path::PathBuf;

    /// A file of `len` bytes with varied content, so that an edit anywhere changes a digest.
    fn made(dir: &Path, name: &str, len: u64) -> PathBuf {
        let path = dir.join(name);
        let body: Vec<u8> = (0..len.min(4096)).map(|i| b'a' + (i % 26) as u8).collect();
        let mut f = std::fs::File::create(&path).unwrap();
        f.write_all(&body).unwrap();
        if len > body.len() as u64 {
            f.set_len(len).unwrap();
        }
        f.sync_all().unwrap();
        path
    }

    /// Sets a file's change time back to what it was, which is how an edit made within the second
    /// the time counts — the case length and time alone cannot see — reaches a test.
    fn keep_time(path: &Path, then: SystemTime) {
        let f = std::fs::OpenOptions::new().write(true).open(path).unwrap();
        f.set_modified(then).unwrap();
        drop(f);
    }

    /// Writes `body` over the file at `off`, leaving its length alone.
    fn edit(path: &Path, off: u64, body: &[u8]) {
        let mut f = std::fs::OpenOptions::new().write(true).open(path).unwrap();
        f.seek(SeekFrom::Start(off)).unwrap();
        f.write_all(body).unwrap();
        f.sync_all().unwrap();
    }

    /// The same file, untouched, is still the file the witness was taken of.
    #[test]
    fn the_same_file_is_not_stale() {
        let dir = tempfile::tempdir().unwrap();
        let path = made(dir.path(), "same.log", 90_000);
        let src = Source::open(&path, OpenMode::Auto).unwrap();
        let w = Witness::of(&src);
        assert_eq!(w.stale(&path), None);
        assert!(w.intact(&path));
    }

    /// The hole this exists for: the length and the change time both say nothing happened, because
    /// the edit kept the length and fell inside the resolution of the time.
    #[test]
    fn a_same_length_edit_at_the_same_time_is_still_stale() {
        let dir = tempfile::tempdir().unwrap();
        let path = made(dir.path(), "fixed.txt", 90_000);
        let then = std::fs::metadata(&path).unwrap().modified().unwrap();
        let w = Witness::at(&path).unwrap();
        edit(&path, 40, b"ZZZZZZZZZZ");
        keep_time(&path, then);
        let m = std::fs::metadata(&path).unwrap();
        assert_eq!(m.len(), 90_000, "the edit kept the length");
        assert_eq!(m.modified().unwrap(), then, "and the time says nothing");
        assert_eq!(
            w.stale(&path),
            Some(Stale::Rewritten),
            "only the windows could notice"
        );
    }

    /// Identical bytes with a newer time is not a hazard, and asking about it would teach people to
    /// answer the question without reading it.
    #[test]
    fn a_touch_is_not_a_change() {
        let dir = tempfile::tempdir().unwrap();
        let path = made(dir.path(), "copied.txt", 90_000);
        let w = Witness::at(&path).unwrap();
        let mut same = [0u8; 10];
        let mut r = std::fs::File::open(&path).unwrap();
        r.seek(SeekFrom::Start(40)).unwrap();
        r.read_exact(&mut same).unwrap();
        drop(r);
        edit(&path, 40, &same);
        keep_time(
            &path,
            SystemTime::UNIX_EPOCH + std::time::Duration::from_secs(1_700_000_000),
        );
        assert_eq!(w.stale(&path), None);
    }

    /// A log that grew at the end gets its own answer, because saving over it loses only what the
    /// writer added and the user may well not care.
    #[test]
    fn a_file_that_grew_reads_as_appended() {
        let dir = tempfile::tempdir().unwrap();
        let path = made(dir.path(), "grow.log", 90_000);
        let w = Witness::at(&path).unwrap();
        let mut f = std::fs::OpenOptions::new()
            .append(true)
            .open(&path)
            .unwrap();
        f.write_all(&[b'x'; 5_000]).unwrap();
        drop(f);
        assert_eq!(w.stale(&path), Some(Stale::Appended { by: 5_000 }));
    }

    /// A file made shorter lost bytes the document points into.
    #[test]
    fn a_file_that_shrank_reads_as_truncated() {
        let dir = tempfile::tempdir().unwrap();
        let path = made(dir.path(), "cut.log", 90_000);
        let w = Witness::at(&path).unwrap();
        std::fs::File::options()
            .write(true)
            .open(&path)
            .unwrap()
            .set_len(40_000)
            .unwrap();
        assert_eq!(w.stale(&path), Some(Stale::Truncated { by: 50_000 }));
    }

    /// A writer that replaces a file leaves the same name, often a similar length, and sometimes the
    /// same content: the file number is what shows it.
    #[test]
    fn a_name_that_means_another_file_is_replaced() {
        let dir = tempfile::tempdir().unwrap();
        let path = made(dir.path(), "app.log", 90_000);
        let w = Witness::at(&path).unwrap();
        let fresh = dir.path().join("new.log");
        std::fs::write(&fresh, vec![b'q'; 90_000]).unwrap();
        std::fs::rename(&fresh, &path).unwrap();
        assert_eq!(
            w.stale(&path),
            Some(Stale::Replaced),
            "same length, same name, another file"
        );
    }

    /// A file that is gone says nothing: the write is what brings it back.
    #[test]
    fn a_missing_file_is_not_stale() {
        let dir = tempfile::tempdir().unwrap();
        let path = made(dir.path(), "gone.txt", 1_000);
        let w = Witness::at(&path).unwrap();
        std::fs::remove_file(&path).unwrap();
        assert_eq!(w.stale(&path), None);
        assert!(Witness::at(&path).is_none());
    }

    /// Three windows whatever the length, so a fifty gigabyte log is witnessed for the same few
    /// kilobytes as a small one — which is what makes the check affordable before every write.
    #[test]
    #[cfg(not(windows))]
    // Windows reserves the 50 GB this extends to, and the runner does not have it to give.
    fn a_giant_file_costs_three_windows() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("huge.log");
        let big = 50 * 1024 * 1024 * 1024;
        std::fs::File::create(&path).unwrap().set_len(big).unwrap();
        let w = Witness::at(&path).unwrap();
        assert_eq!(w.len(), big);
        let p = w.probe.unwrap();
        assert_eq!(p.windows.map(|(off, _)| off), [0, big / 2, big - WINDOW]);
        assert_eq!(p.span(0), WINDOW);
        assert_eq!(w.stale(&path), None);
        edit(&path, 8, b"late");
        assert_eq!(w.stale(&path), Some(Stale::Rewritten));
    }

    /// A file shorter than one window is witnessed and noticed all the same.
    #[test]
    fn a_short_file_is_witnessed_too() {
        let dir = tempfile::tempdir().unwrap();
        let path = made(dir.path(), "tiny.txt", 12);
        let w = Witness::at(&path).unwrap();
        assert_eq!(w.stale(&path), None);
        let body = std::fs::read(&path).unwrap();
        std::fs::write(&path, &body).unwrap();
        assert_eq!(w.stale(&path), None, "the same twelve bytes");
        std::fs::write(&path, b"123456789013").unwrap();
        assert_eq!(w.stale(&path), Some(Stale::Rewritten));
    }

    /// A source with no file behind it has nothing to be stale about.
    #[test]
    fn an_empty_source_is_witnessed_without_a_path() {
        let w = Witness::of(&Source::empty());
        assert_eq!(w.len(), 0);
        assert_eq!(w.probe.map(|p| p.len), None);
        assert_eq!(w.stale(Path::new("/nonexistent-verilume")), None);
    }

    /// What a witness is for: written to a cache and read back on the next run, it answers exactly
    /// as the one in memory did, including the change that left the length and the time alone.
    #[test]
    fn a_witness_survives_its_bytes() {
        let dir = tempfile::tempdir().unwrap();
        let path = made(dir.path(), "held.log", 200 * 1024);
        let w = Witness::at(&path).unwrap();
        let back = Witness::from_bytes(&w.to_bytes()).unwrap();
        assert_eq!(back, w);
        assert_eq!(back.stale(&path), None);
        let then = w.modified();
        edit(&path, 100 * 1024, b"moved");
        if let Some(then) = then {
            keep_time(&path, then);
        }
        assert_eq!(
            back.stale(&path),
            Some(Stale::Rewritten),
            "a change in the middle, with the time put back"
        );
    }

    /// A cache written for one file does not vouch for another of the same size: the windows were
    /// taken over different bytes, which is the case a length and a time would wave through.
    #[test]
    fn another_files_witness_does_not_pass() {
        let dir = tempfile::tempdir().unwrap();
        let a = made(dir.path(), "a.log", 300 * 1024);
        let b = made(dir.path(), "b.log", 300 * 1024);
        let back = Witness::from_bytes(&Witness::at(&a).unwrap().to_bytes()).unwrap();
        assert!(
            back.stale(&b).is_some(),
            "the same length is not the same file"
        );
    }

    /// Bytes that are not this layout, or not whole, are no witness. A cache a full disk left half
    /// written has to be refused, not read for the part that happens to be there.
    #[test]
    fn bytes_must_be_a_whole_witness() {
        let dir = tempfile::tempdir().unwrap();
        let path = made(dir.path(), "s.log", 4096);
        let b = Witness::at(&path).unwrap().to_bytes();
        assert!(Witness::from_bytes(&b[..BYTES - 1]).is_none());
        assert!(Witness::from_bytes(&[]).is_none());
        let mut magic = b;
        magic[0] = b'X';
        assert!(Witness::from_bytes(&magic).is_none());
        let mut flags = b;
        flags[4] = 0b1000;
        assert!(Witness::from_bytes(&flags).is_none());
    }

    /// A witness with no file to hold has nothing to lose on the way back.
    #[test]
    fn a_witness_of_nothing_round_trips() {
        let w = Witness::of(&Source::empty());
        assert_eq!(Witness::from_bytes(&w.to_bytes()), Some(w));
    }
}
