//! The line index of a file that was already counted once, kept between runs so that opening it
//! again starts with exact line numbers instead of counting newlines from the first byte.
//!
//! EmEditor's advertised reopen — 48 GB back with line numbers in a fiftieth of a second — is the
//! number people repeat about that program, and it is not a faster counter. Nothing here reads the
//! file either: the checkpoints are last run's answer, held in a folder beside the settings and
//! refused unless the witness written with them still describes the file. A wrong index is worse
//! than a slow one — every line number, offset and jump would be quietly off — so a cache that
//! cannot be vouched for is dropped and the file is counted as though for the first time.
//!
//! A cache holds one count per 64 KB block plus a fingerprint, which is why a folder of them is
//! kilobytes rather than copies of somebody's data. No text from the file is ever written here.

use std::fs;
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::sync::Mutex;

use sha2::{Digest, Sha256};

use crate::encoding::{Codec, Encoding, NlByte};
use crate::file::Source;
use crate::index::BLOCK;
use crate::witness::{Witness, BYTES};

/// Below this many bytes a file is counted in a blink, so a cache for it would only take up the
/// time it saves. The threshold is where the feature stops being worth its clutter, not where
/// counting becomes impossible.
pub const MIN_FILE: u64 = 8 * 1024 * 1024;

/// Caches the folder keeps before the oldest are dropped, which is what stops a habit of opening
/// big files from growing a folder nobody will ever clean.
const KEEP: usize = 100;

/// The bytes that say what wrote these, including the layout's number: a cache made by another
/// version fails here rather than where a wrong count would look like a right one.
const MAGIC: [u8; 6] = *b"BTIDX\x01";
/// Where the fields below the magic begin.
const ENC: usize = MAGIC.len();
const NL: usize = ENC + 1;
const BOM: usize = NL + 1;
const BLOCK_AT: usize = BOM + 4;
const COUNT: usize = BLOCK_AT + 8;
const PROBE_AT: usize = COUNT + 8;
const BODY: usize = PROBE_AT + BYTES;

/// The folder caches live in, set once at startup from the settings; `None` turns the whole thing
/// off, which is the state of a run with nowhere to write.
static DIR: Mutex<Option<PathBuf>> = Mutex::new(None);

/// Says where caches may be read and written (`None`: never). Called at startup and whenever the
/// setting changes, as [`crate::decompress::set_unpack_dir`] does for unpacked copies.
pub fn set_dir(dir: Option<PathBuf>) {
    *DIR.lock().unwrap() = dir;
}

/// The folder caches are kept in, if the feature is on: what a document needs in order to know
/// whether asking for a count to be remembered would go anywhere.
pub fn folder() -> Option<PathBuf> {
    DIR.lock().unwrap().clone()
}

/// Whether a file of `len` bytes is large enough that remembering its index pays.
pub fn worth(len: u64) -> bool {
    len >= MIN_FILE
}

/// The name this file's cache goes under. The key is a digest of the whole path, not its tail:
/// `/logs/app.log` and `/backup/logs/app.log` are different files whose caches must not be found
/// by each other, however little the counts inside them differ.
fn cached(dir: &Path, path: &Path) -> PathBuf {
    let key = Sha256::digest(canonical(path).as_os_str().as_encoded_bytes());
    let hex: String = key[..16].iter().map(|b| format!("{b:02x}")).collect();
    dir.join(format!("{hex}.idx"))
}

/// The path a cache is keyed by: what the file actually is, where that can be read, so that two
/// names for one file share one cache and one name for two files do not.
fn canonical(path: &Path) -> PathBuf {
    fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf())
}

/// The number that stands for an encoding in a cache. Read back through [`Encoding::ALL`], so a
/// version that reorders the list refuses old caches instead of misreading them.
fn enc_id(enc: Encoding) -> u8 {
    Encoding::ALL
        .iter()
        .position(|e| *e == enc)
        .unwrap_or(Encoding::ALL.len()) as u8
}

/// The number that stands for a line-ending rule, next to the one for the encoding.
fn nl_id(nl: NlByte) -> u8 {
    match nl {
        NlByte::Lf => 0,
        NlByte::Cr => 1,
    }
}

/// The cache file for `src`, as a whole write and a rename, so that a crash or a full disk leaves
/// the previous cache or none — never half an index, which is the one answer a reader could
/// mistake for a complete one.
pub fn save(
    dir: &Path,
    src: &Source,
    codec: Codec,
    witness: Witness,
    cp: &[u64],
) -> io::Result<()> {
    let Some(path) = src.path() else {
        return Ok(());
    };
    if src.is_remote() {
        return Ok(());
    }
    let mut b = Vec::with_capacity(BODY + cp.len() * 8);
    b.extend_from_slice(&MAGIC);
    b.push(enc_id(codec.enc));
    b.push(nl_id(codec.nl));
    b.extend_from_slice(&(codec.bom_len as u32).to_le_bytes());
    b.extend_from_slice(&BLOCK.to_le_bytes());
    b.extend_from_slice(&(cp.len() as u64).to_le_bytes());
    b.extend_from_slice(&witness.to_bytes());
    for v in cp {
        b.extend_from_slice(&v.to_le_bytes());
    }
    let final_at = cached(dir, path);
    let tmp = final_at.with_extension(format!("{}.tmp", std::process::id()));
    fs::create_dir_all(dir)?;
    // Eight bytes for every 64 KiB block is a megabyte of cache for eight of the log, so a cache is
    // a file whose size the source decides rather than this program.
    let written = (|| -> io::Result<()> {
        let mut w = crate::decompress::create_guarded(&tmp, 1 << 20)?;
        w.write_all(&b)?;
        w.flush()?;
        drop(w);
        fs::rename(&tmp, &final_at)
    })();
    if let Err(e) = written {
        // Half a cache is worse than none, and its remains take the room the next attempt needs.
        let _ = fs::remove_file(&tmp);
        return Err(e);
    }
    prune(dir);
    Ok(())
}

/// Reads back the checkpoints for `src`: `None` unless every check that makes them safe holds,
/// which is the same as saying there was no cache.
///
/// Refused when the layout is not this one, when the block size changed, when the encoding or the
/// line-ending rule differs from the one the count was taken with, when the count does not match
/// the bytes it claims to cover, when the file's witness says it is no longer what was counted, and
/// — the one that would otherwise be invisible — when the checkpoints stop short of the file's
/// end, because a partial index read as exact is a wrong total in the status bar.
pub fn load(dir: &Path, src: &Source, codec: Codec) -> Option<Vec<u64>> {
    let path = src.path()?;
    if src.is_remote() {
        return None;
    }
    let b = fs::read(cached(dir, path)).ok()?;
    if b.len() < BODY || b[..MAGIC.len()] != MAGIC {
        return None;
    }
    let num = |k: usize| -> Option<u64> { Some(u64::from_le_bytes(b[k..k + 8].try_into().ok()?)) };
    // The count per block means nothing under another encoding: a UTF-16 newline is two bytes, and
    // a document read with a rule the operator chose would not have the lines that were counted.
    let bom = u32::from_le_bytes(b[BOM..BOM + 4].try_into().ok()?) as usize;
    if b[ENC] != enc_id(codec.enc) || b[NL] != nl_id(codec.nl) || bom != codec.bom_len {
        return None;
    }
    if num(BLOCK_AT)? != BLOCK {
        return None;
    }
    let n = num(COUNT)? as usize;
    if n < 2 || b.len() != BODY + n * 8 {
        return None;
    }
    let witness = Witness::from_bytes(&b[PROBE_AT..BODY])?;
    if witness.stale(path).is_some() || witness.len() != src.len() {
        return None;
    }
    let mut cp = Vec::with_capacity(n);
    for chunk in b[BODY..].chunks(8) {
        cp.push(u64::from_le_bytes(chunk.try_into().ok()?));
    }
    // Running totals only ever rise, and the last one has to speak for the whole file.
    if cp[0] != 0 || cp.windows(2).any(|w| w[1] < w[0]) {
        return None;
    }
    if (cp.len() as u64 - 1) * BLOCK < src.len() {
        return None;
    }
    Some(cp)
}

/// The cache of `src`, if the feature is on, the file is big enough to be worth it and the saved
/// count can still be trusted.
pub fn restore(src: &Source, codec: Codec) -> Option<Vec<u64>> {
    let dir = folder()?;
    if !worth(src.len()) {
        return None;
    }
    load(&dir, src, codec)
}

/// Empties the folder, for the person who would rather not have the counts kept at all. Only this
/// program's own cache files are removed, and the folder is left where it is.
pub fn clear() {
    let Some(dir) = folder() else { return };
    let Ok(entries) = fs::read_dir(&dir) else {
        return;
    };
    for e in entries.flatten() {
        let at = e.path();
        if at.extension().is_some_and(|x| x == "idx") {
            let _ = fs::remove_file(&at);
        }
    }
}

/// Drops the oldest caches until [`KEEP`] remain. Done after a write rather than on a schedule,
/// because that is the only moment the folder is known to be in use.
fn prune(dir: &Path) {
    let Ok(entries) = fs::read_dir(dir) else {
        return;
    };
    let mut kept: Vec<(std::time::SystemTime, PathBuf)> = entries
        .flatten()
        .filter(|e| e.path().extension().is_some_and(|x| x == "idx"))
        .filter_map(|e| {
            let at = e.path().clone();
            let when = fs::metadata(&at).ok()?.modified().ok()?;
            Some((when, at))
        })
        .collect();
    if kept.len() <= KEEP {
        return;
    }
    kept.sort_by_key(|a| a.0);
    for (_, at) in &kept[..kept.len() - KEEP] {
        let _ = fs::remove_file(at);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::file::OpenMode;
    use crate::index::{build_blocking, LineIndex};
    use crate::test_space::with_free;
    use std::sync::Arc;

    /// A file of numbered lines, opened the way the program opens one.
    fn written(dir: &Path, name: &str, count: usize) -> Arc<Source> {
        let path = dir.join(name);
        let body: String = (0..count)
            .map(|i| format!("{i:>8}  value-{}\n", i % 13))
            .collect();
        fs::write(&path, body).unwrap();
        Arc::new(Source::open(&path, OpenMode::Auto).unwrap())
    }

    /// Writes `cp` as the cache of `src`, which is what the indexer does when it finishes.
    fn remembered(dir: &Path, src: &Source, cp: &[u64]) {
        save(dir, src, Codec::utf8(), Witness::of(src), cp).unwrap();
    }

    #[test]
    fn a_whole_count_round_trips() {
        let dir = tempfile::tempdir().unwrap();
        let src = written(dir.path(), "app.log", 5_000);
        let index = build_blocking(&src, Codec::utf8());
        let cp = index.checkpoints();
        assert!(cp.len() > 2, "the file should span more than one block");
        remembered(dir.path(), &src, &cp);
        assert_eq!(
            load(dir.path(), &src, Codec::utf8()).as_deref(),
            Some(&cp[..])
        );
    }

    #[test]
    fn a_cache_the_volume_cannot_hold_keeps_the_old_one() {
        let dir = tempfile::tempdir().unwrap();
        let src = written(dir.path(), "app.log", 5_000);
        let index = build_blocking(&src, Codec::utf8());
        let cp = index.checkpoints();
        remembered(dir.path(), &src, &cp);
        // Eight bytes per 64 KiB block: a cache this long is one the guard has asked about.
        let big = vec![0u64; 1_200_000];
        let e = with_free(1, || {
            save(dir.path(), &src, Codec::utf8(), Witness::of(&src), &big)
        })
        .expect_err("a volume holding one byte was given nine megabytes of cache");
        assert!(e.to_string().contains("free after"), "{e}");
        // The cache that answered before is the answer still, and none of the attempt is left.
        assert_eq!(
            load(dir.path(), &src, Codec::utf8()).as_deref(),
            Some(&cp[..])
        );
        let left: Vec<String> = fs::read_dir(dir.path())
            .unwrap()
            .flatten()
            .map(|e| e.file_name().to_string_lossy().into_owned())
            .filter(|n| n.contains(".tmp"))
            .collect();
        assert!(left.is_empty(), "the refused cache left {left:?}");
    }

    #[test]
    fn a_count_short_of_the_file_is_refused() {
        let dir = tempfile::tempdir().unwrap();
        let src = written(dir.path(), "app.log", 5_000);
        remembered(dir.path(), &src, &[0, 40]);
        assert_eq!(load(dir.path(), &src, Codec::utf8()), None);
    }

    #[test]
    fn another_rule_for_lines_voids_the_count() {
        let dir = tempfile::tempdir().unwrap();
        let src = written(dir.path(), "app.log", 400);
        let cp = vec![0, 400];
        remembered(dir.path(), &src, &cp);
        let utf16 = Codec::new(Encoding::Utf16Le, NlByte::Lf, 2);
        assert_eq!(load(dir.path(), &src, utf16), None);
        let cr = Codec::new(Encoding::Utf8, NlByte::Cr, 0);
        assert_eq!(load(dir.path(), &src, cr), None);
        assert_eq!(
            load(dir.path(), &src, Codec::utf8()).as_deref(),
            Some(&cp[..])
        );
    }

    #[test]
    fn a_rewritten_file_voids_its_cache() {
        let dir = tempfile::tempdir().unwrap();
        let src = written(dir.path(), "app.log", 5_000);
        let cp = build_blocking(&src, Codec::utf8()).checkpoints();
        remembered(dir.path(), &src, &cp);
        let path = src.path().unwrap().to_path_buf();
        drop(src);
        let mut body = fs::read(&path).unwrap();
        let mid = body.len() / 2;
        for b in &mut body[mid..mid + 20] {
            *b = b'Z';
        }
        fs::write(&path, &body).unwrap();
        let now = Source::open(&path, OpenMode::Auto).unwrap();
        assert_eq!(load(dir.path(), &now, Codec::utf8()), None);
    }

    #[test]
    fn a_same_length_rewrite_rebuilds_the_index_behind_the_cache() {
        let dir = tempfile::tempdir().unwrap();
        let src = written(dir.path(), "app.log", 500_000);
        assert!(worth(src.len()), "fixture must be large enough to cache");
        let first = build_blocking(&src, Codec::utf8());
        let first_cp = first.checkpoints();
        let first_lines = first.total_lines().unwrap();
        remembered(dir.path(), &src, &first_cp);
        assert_eq!(
            load(dir.path(), &src, Codec::utf8()).as_deref(),
            Some(&first_cp[..])
        );
        let path = src.path().unwrap().to_path_buf();
        drop(first);
        drop(src);
        // Same length, one newline replaced inside the fingerprinted middle window.
        let mut body = fs::read(&path).unwrap();
        let mid = body.len() / 2;
        let at = mid
            + body[mid..]
                .iter()
                .position(|&b| b == b'\n')
                .expect("a newline after the middle");
        body[at] = b' ';
        fs::write(&path, &body).unwrap();
        let now = Arc::new(Source::open(&path, OpenMode::Auto).unwrap());
        assert_eq!(load(dir.path(), &now, Codec::utf8()), None);
        let rebuilt = build_blocking(&now, Codec::utf8());
        assert_eq!(rebuilt.total_lines(), Some(first_lines - 1));
        let new_cp = rebuilt.checkpoints();
        remembered(dir.path(), &now, &new_cp);
        assert_eq!(
            load(dir.path(), &now, Codec::utf8()).as_deref(),
            Some(&new_cp[..])
        );
    }

    #[test]
    fn a_grown_file_voids_its_cache() {
        let dir = tempfile::tempdir().unwrap();
        let src = written(dir.path(), "app.log", 400);
        let cp = vec![0, 400];
        remembered(dir.path(), &src, &cp);
        fs::OpenOptions::new()
            .append(true)
            .open(src.path().unwrap())
            .unwrap()
            .write_all(b"999  value-1\n")
            .unwrap();
        let opened = Source::open(src.path().unwrap(), OpenMode::Auto).unwrap();
        assert_eq!(load(dir.path(), &opened, Codec::utf8()), None);
    }

    #[test]
    fn a_broken_cache_is_no_cache() {
        let dir = tempfile::tempdir().unwrap();
        let src = written(dir.path(), "app.log", 400);
        let cp = vec![0, 200, 400];
        let path = cached(dir.path(), src.path().unwrap());
        let whole = {
            remembered(dir.path(), &src, &cp);
            fs::read(&path).unwrap()
        };
        assert_eq!(
            load(dir.path(), &src, Codec::utf8()).as_deref(),
            Some(&cp[..])
        );
        // Cut short, of another layout, and with a count that runs backwards.
        for bytes in [
            whole[..BODY - 1].to_vec(),
            whole[..whole.len() - 4].to_vec(),
            {
                let mut b = whole.clone();
                b[5] = b'9';
                b
            },
            {
                let mut b = whole.clone();
                b[MAGIC.len()] = 251;
                b
            },
            {
                let mut b = whole.clone();
                b[BODY + 16..BODY + 24].copy_from_slice(&9u64.to_le_bytes());
                b
            },
        ] {
            fs::write(&path, &bytes).unwrap();
            assert_eq!(load(dir.path(), &src, Codec::utf8()), None);
        }
    }

    #[test]
    fn nothing_to_read_is_quickly_answered() {
        let dir = tempfile::tempdir().unwrap();
        let src = Source::empty();
        save(dir.path(), &src, Codec::utf8(), Witness::of(&src), &[0, 1]).unwrap();
        assert_eq!(fs::read_dir(dir.path()).unwrap().count(), 0);
        assert_eq!(load(dir.path(), &src, Codec::utf8()), None);
    }

    #[test]
    fn the_folder_keeps_a_bounded_number_of_caches() {
        let dir = tempfile::tempdir().unwrap();
        for i in 0..KEEP + 40 {
            let src = written(dir.path(), &format!("f{i}.log"), 3);
            remembered(dir.path(), &src, &[0, 3]);
        }
        let caches = fs::read_dir(dir.path())
            .unwrap()
            .flatten()
            .filter(|e| e.path().extension().is_some_and(|x| x == "idx"))
            .count();
        assert_eq!(caches, KEEP);
    }

    /// A file of `len` bytes whose head is real text and whose tail is holes: the way a test opens
    /// a big file without paying for it on disk.
    fn sparse(dir: &Path, name: &str, len: u64) -> Arc<Source> {
        let path = dir.join(name);
        let head: String = (0..500)
            .map(|i| format!("{i:>8}  value-{}\n", i % 13))
            .collect();
        let mut body = head.into_bytes();
        while (body.len() as u64) < len {
            body.extend_from_slice(&[0u8; 4 * 1024]);
        }
        body.truncate(len as usize);
        fs::write(&path, &body).unwrap();
        Arc::new(Source::open(&path, OpenMode::Auto).unwrap())
    }

    #[test]
    fn a_finished_count_is_written_and_read_back() {
        let dir = tempfile::tempdir().unwrap();
        let src = sparse(dir.path(), "big.log", MIN_FILE + 8 * 1024);
        let index = build_blocking(&src, Codec::utf8());
        index.remember(dir.path().to_path_buf(), Witness::of(&src));
        index.remember_now(&src, Codec::utf8());
        let cp = load(dir.path(), &src, Codec::utf8()).expect("a cache of the file just counted");
        assert_eq!(cp, index.checkpoints());
        // Read back as an index, it is finished before it is used, and says the same total.
        let again = LineIndex::with_prefix(src.len(), cp);
        assert!(again.is_done());
        assert_eq!(again.total_lines(), index.total_lines());
    }

    #[test]
    fn a_small_file_is_never_written_to_the_folder() {
        let dir = tempfile::tempdir().unwrap();
        let src = written(dir.path(), "small.log", 5_000);
        let index = build_blocking(&src, Codec::utf8());
        index.remember(dir.path().to_path_buf(), Witness::of(&src));
        index.remember_now(&src, Codec::utf8());
        assert_eq!(
            fs::read_dir(dir.path()).unwrap().count(),
            1,
            "only the log itself"
        );
    }

    #[test]
    fn a_count_of_another_length_is_not_written() {
        let dir = tempfile::tempdir().unwrap();
        let src = sparse(dir.path(), "big.log", MIN_FILE + 8 * 1024);
        let index = build_blocking(&src, Codec::utf8());
        // A witness of some other, shorter file: the count would be right for nothing on disk.
        let other = written(dir.path(), "other.log", 400);
        index.remember(dir.path().to_path_buf(), Witness::of(&other));
        index.remember_now(&src, Codec::utf8());
        let caches = fs::read_dir(dir.path())
            .unwrap()
            .flatten()
            .filter(|e| e.path().extension().is_some_and(|x| x == "idx"))
            .count();
        assert_eq!(caches, 0);
    }

    #[test]
    fn clearing_empties_the_folder() {
        let dir = tempfile::tempdir().unwrap();
        let src = written(dir.path(), "app.log", 400);
        remembered(dir.path(), &src, &[0, 400]);
        assert!(cached(dir.path(), src.path().unwrap()).exists());
        set_dir(Some(dir.path().to_path_buf()));
        clear();
        set_dir(None);
        assert!(!cached(dir.path(), src.path().unwrap()).exists());
        assert!(src.path().unwrap().exists(), "only the cache is removed");
    }

    #[test]
    fn small_files_are_left_alone() {
        assert!(!worth(0));
        assert!(!worth(MIN_FILE - 1));
        assert!(worth(MIN_FILE));
    }
}
