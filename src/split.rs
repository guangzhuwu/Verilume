//! Cutting a document into pieces: the byte range of a line range, and splitting the whole
//! document into part files of a given size, line count or span of its own clock, always at line
//! boundaries. Both stream, so any file size works.

use crate::decompress::{create_new_guarded, Kind, Packer, SpaceGuard, SPACE_CHECK};
use std::fs::{self, File};
use std::io::{self, BufWriter, Write};
use std::ops::Range;
use std::path::{Path, PathBuf};

use crate::jobs::{CancelToken, Progress};
use crate::lines::LineReader;
use crate::text::TextBuf;
use crate::timestamp::Clock;

const STEP: u64 = 16 << 20;

/// Exact start of 0-based `line`: from the line index when it already covers it, otherwise by
/// counting line breaks from the start. `None` when the line does not exist or on cancel.
pub fn exact_line_start(
    buf: &TextBuf,
    line: u64,
    cancel: &CancelToken,
    progress: Option<&Progress>,
) -> Option<u64> {
    if line == 0 {
        return Some(0);
    }
    if let Some((off, true)) = buf.line_start(line) {
        return Some(off);
    }
    let codec = buf.codec;
    let unit = codec.unit() as u64;
    let len = buf.len();
    let mut seen = 0u64;
    let mut pos = 0u64;
    while pos < len {
        if cancel.is_cancelled() {
            return None;
        }
        let end = (pos + STEP).min(len);
        let b = buf.read(pos..end)?;
        let n = codec.count_nl(&b, pos);
        if seen + n >= line {
            let i = codec.nth_nl(&b, pos, line - seen)?;
            return Some(pos + i as u64 + unit);
        }
        seen += n;
        if let Some(p) = progress {
            p.set_done(end);
        }
        pos = end;
    }
    None
}

/// Byte range of the 1-based, inclusive line range `from..=to` (including the last line's
/// break). `None` when `from` is past the end or on cancel.
pub fn line_range(
    buf: &TextBuf,
    from: u64,
    to: u64,
    cancel: &CancelToken,
    progress: Option<&Progress>,
) -> Option<Range<u64>> {
    if let Some(p) = progress {
        p.set_total(buf.len());
    }
    let start = exact_line_start(buf, from.max(1) - 1, cancel, progress)?;
    let end = exact_line_start(buf, to.max(from), cancel, progress);
    if cancel.is_cancelled() {
        return None;
    }
    Some(start.max(buf.codec.bom_len as u64)..end.unwrap_or(buf.len()))
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SplitBy {
    /// Parts of at least this many bytes (each ends at the first line break after the size).
    Bytes(u64),
    /// Parts of this many lines.
    Lines(u64),
    /// Parts of this many milliseconds of the document's own clock: a part ends before the first
    /// line whose timestamp falls in the next window, so the windows lie on the multiples of
    /// `step` rather than on where the first part happened to begin.
    Time(i64),
}

/// How a CSV is split: between records only, and with its header row at the top of every
/// part when `repeat_header` (the header is then not counted as a row).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CsvSplit {
    pub dialect: crate::csv::Dialect,
    pub repeat_header: bool,
}

/// `app.log` → `app.part001.log` in `dir`.
pub fn part_path(dir: &Path, name: &str, n: usize) -> PathBuf {
    let p = Path::new(name);
    let stem = p
        .file_stem()
        .map(|s| s.to_string_lossy().into_owned())
        .unwrap_or_else(|| name.to_string());
    match p.extension() {
        Some(ext) => dir.join(format!("{stem}.part{n:03}.{}", ext.to_string_lossy())),
        None => dir.join(format!("{stem}.part{n:03}")),
    }
}

/// [`part_path`] with the compression's extension added (`app.part001.log.gz`).
pub fn packed_part_path(dir: &Path, name: &str, n: usize, pack: Option<Kind>) -> PathBuf {
    let p = part_path(dir, name, n);
    match pack {
        Some(k) => {
            let mut s = p.into_os_string();
            s.push(".");
            s.push(k.extension());
            PathBuf::from(s)
        }
        None => p,
    }
}

struct Parts<'a> {
    dir: &'a Path,
    name: &'a str,
    pack: Option<Kind>,
    bom: Vec<u8>,
    /// Written after the byte order mark at the top of every part but the first.
    header: Vec<u8>,
    cur: Option<Packer<SpaceGuard<BufWriter<File>>>>,
    made: Vec<PathBuf>,
    bytes: u64,
    lines: u64,
    /// Bytes of every part written so far, which outlives the part it was written for: the volume is
    /// asked about the run, because a part is usually far smaller than the file being split. The first
    /// look is a whole [`crate::decompress::SPACE_CHECK`] in, on the same grace the guard inside one
    /// writer gives, so splitting a small file never stats the volume.
    taken: u64,
}

impl Parts<'_> {
    fn write(&mut self, b: &[u8]) -> io::Result<()> {
        if b.is_empty() {
            return Ok(());
        }
        if self.cur.is_none() {
            let p = packed_part_path(self.dir, self.name, self.made.len() + 1, self.pack);
            // `create_new`, so a part that is already there stops the run instead of being cut down,
            // and guarded, so a split of a file larger than the volume stops part way with a sentence.
            let g = create_new_guarded(&p, 8 << 20)?;
            self.made.push(p);
            let mut w = Packer::new(g, self.pack)?;
            w.write_all(&self.bom)?;
            self.taken += self.bom.len() as u64;
            if self.made.len() > 1 {
                w.write_all(&self.header)?;
                self.taken += self.header.len() as u64;
            }
            self.cur = Some(w);
        }
        self.bytes += b.len() as u64;
        self.taken += b.len() as u64;
        self.cur.as_mut().unwrap().write_all(b)
    }

    fn close(&mut self) -> io::Result<()> {
        self.bytes = 0;
        self.lines = 0;
        if let Some(w) = self.cur.take() {
            let mut w = w.finish()?;
            w.flush()?;
            w.inner().get_ref().sync_all()?;
            // One part is rarely what took the volume, and the guard inside a writer only ever looks
            // at the single file it wraps, so the total the run has reached is asked here, at the
            // moment its part is actually on the volume.
            if self.taken >= SPACE_CHECK {
                crate::decompress::check_run(self.dir, self.taken)?;
            }
        }
        Ok(())
    }
}

/// Splits the document into part files in `dir` named after `name` (see [`part_path`]),
/// compressed with `pack` when given. A part never ends inside a line, and with `csv` never
/// inside a record (a quoted field may hold line breaks; `SplitBy::Lines` then counts
/// records); documents with a byte order mark get it at the start of every part.
/// [`SplitBy::Time`] cuts on the timestamps the lines carry instead, which no `csv` has.
/// Returns the files written, or `None` when cancelled (the parts are then removed, as they are
/// on an error).
#[allow(clippy::too_many_arguments)]
pub fn split_to_files(
    buf: &TextBuf,
    by: SplitBy,
    dir: &Path,
    name: &str,
    pack: Option<Kind>,
    csv: Option<CsvSplit>,
    cancel: &CancelToken,
    progress: &Progress,
) -> io::Result<Option<Vec<PathBuf>>> {
    if csv.is_some() && matches!(by, SplitBy::Time(_)) {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "a CSV record may hold a line break, so a time split has no line \
             to read its timestamp from: split the records by size or by count",
        ));
    }
    let codec = buf.codec;
    let mut csv_state = crate::csv::State::FieldStart;
    let unit = codec.unit() as u64;
    let bom = codec.bom_len as u64;
    let len = buf.len();
    progress.set_total(len);
    let mut parts = Parts {
        dir,
        name,
        pack,
        bom: buf.read(0..bom).map(|b| b.into_owned()).unwrap_or_default(),
        header: Vec::new(),
        cur: None,
        made: Vec::new(),
        bytes: 0,
        lines: 0,
        taken: 0,
    };
    // The header record, repeated in every part and not counted as a row.
    let mut header_end = 0;
    if let Some(c) = csv.filter(|c| c.repeat_header) {
        let first = c.dialect.first(buf);
        if let Some(b) = buf.read(first..(first + (64 << 10)).min(len)) {
            if let Some(r) = crate::csv::records_in(&codec, c.dialect, &b, false, 1).first() {
                header_end = first + r.2 as u64;
                parts.header = b[..r.2].to_vec();
            }
        }
    }
    let r = (|| -> io::Result<bool> {
        if let (None, SplitBy::Time(step)) = (csv, by) {
            return time_walk(buf, step, bom, &mut parts, cancel, progress);
        }
        let mut pos = bom;
        while pos < len {
            if cancel.is_cancelled() {
                return Ok(false);
            }
            let end = (pos + STEP).min(len);
            let b = buf
                .read(pos..end)
                .ok_or_else(|| io::Error::other("Could not read the document"))?;
            let mut i = 0usize;
            while i < b.len() {
                let base = pos + i as u64;
                let rest = &b[i..];
                // Index into `rest` just past the line break that ends the current part, if any.
                let cut = match (csv, by) {
                    (Some(c), _) => record_cut(
                        &mut csv_state,
                        c.dialect,
                        codec,
                        rest,
                        base,
                        header_end,
                        by,
                        &mut parts,
                    ),
                    (None, SplitBy::Lines(n)) => {
                        let want = n.max(1) - parts.lines;
                        match codec.nth_nl(rest, base, want) {
                            Some(k) => Some(k + unit as usize),
                            None => {
                                parts.lines += codec.count_nl(rest, base);
                                None
                            }
                        }
                    }
                    (None, SplitBy::Bytes(n)) => {
                        let from = n
                            .saturating_sub(parts.bytes)
                            .saturating_sub(1)
                            .min(rest.len() as u64) as usize;
                        let from = from - (base as usize + from) % unit as usize;
                        codec
                            .find_nl(&rest[from..], base + from as u64)
                            .map(|k| from + k + unit as usize)
                    }
                    // Reached by no split: the time cut answers from `time_walk` before this loop.
                    (None, SplitBy::Time(_)) => None,
                };
                match cut {
                    Some(k) => {
                        parts.write(&rest[..k])?;
                        parts.close()?;
                        i += k;
                    }
                    None => {
                        parts.write(rest)?;
                        i = b.len();
                    }
                }
            }
            progress.set_done(end);
            pos = end;
        }
        parts.close()?;
        Ok(true)
    })();
    match r {
        Ok(true) => Ok(Some(std::mem::take(&mut parts.made))),
        other => {
            drop(parts.cur.take());
            for p in &parts.made {
                let _ = fs::remove_file(p);
            }
            other.map(|_| None)
        }
    }
}

/// The parts of a document cut by the clock its own lines carry: every part holds the lines of one
/// `step`-wide window, the windows lie on the multiples of `step` counted from the midnight those
/// lines print, and a line with no timestamp of its own stays with the window of the line above it,
/// which is what keeps a stack trace with the exception that threw it.
///
/// The walk that finds the boundaries runs one line ahead of the writing that cuts at them, because
/// a line is only known to be whole once its break has been read, and the part ends *before* the
/// line that crossed into the next window rather than after the last one that did not.
fn time_walk(
    buf: &TextBuf,
    step: i64,
    bom: u64,
    parts: &mut Parts,
    cancel: &CancelToken,
    progress: &Progress,
) -> io::Result<bool> {
    let step = step.max(1);
    let codec = buf.codec;
    let mut clock = Clock::default();
    let mut dated = None;
    let mut window: Option<i64> = None;
    // The byte the part being written starts at; the next boundary hands it to the following part.
    let mut done = bom.min(buf.len());
    let mut chunk: Vec<u8> = Vec::new();
    let mut lines = LineReader::new(buf);
    while let Some((off, line)) = lines.next()? {
        if cancel.is_cancelled() {
            return Ok(false);
        }
        let Some(st) = crate::gaps::stamp(codec, line) else {
            continue;
        };
        let d = *dated.get_or_insert(st.has_date);
        let win = clock.key(st, d).div_euclid(step);
        if window.is_none() || window == Some(win) {
            // The first timestamp the document carries opens the part it is in, so the untimed
            // lines above it — a banner, a header — belong to no earlier window and ride along.
            window = Some(win);
            continue;
        }
        if !write_range(buf, done..off, parts, &mut chunk, cancel)? {
            return Ok(false);
        }
        progress.set_done(off);
        done = off;
        window = Some(win);
    }
    if window.is_none() {
        return Err(io::Error::other(
            "no line of the document had a timestamp, so there is no clock to cut it by",
        ));
    }
    if !write_range(buf, done..buf.len(), parts, &mut chunk, cancel)? {
        return Ok(false);
    }
    progress.set_done(buf.len());
    Ok(true)
}

/// Writes `range` into the part being made in pieces of at most [`STEP`] bytes and closes it, so a
/// window of a busy log costs no more memory than a part of any other size. `false` means the job
/// was cancelled before the whole range was written.
fn write_range(
    buf: &TextBuf,
    range: Range<u64>,
    parts: &mut Parts,
    chunk: &mut Vec<u8>,
    cancel: &CancelToken,
) -> io::Result<bool> {
    let mut p = range.start;
    while p < range.end {
        if cancel.is_cancelled() {
            return Ok(false);
        }
        let to = (p + STEP).min(range.end);
        let n = buf
            .read_to(p..to, chunk)
            .ok_or_else(|| io::Error::other("Could not read the document"))?;
        parts.write(&chunk[..n])?;
        p = to;
    }
    parts.close()?;
    Ok(true)
}

/// Where in `rest` (at offset `base`) the current part ends for a CSV: just past the line break
/// of the record that makes it `n` records long, or the first record that ends past `n` bytes.
/// Counts the records it passes in `parts.lines`, except those ending by `header_end`; `st`
/// carries the quote state between calls.
#[allow(clippy::too_many_arguments)]
fn record_cut(
    st: &mut crate::csv::State,
    d: crate::csv::Dialect,
    codec: crate::encoding::Codec,
    rest: &[u8],
    base: u64,
    header_end: u64,
    by: SplitBy,
    parts: &mut Parts,
) -> Option<usize> {
    let unit = codec.unit();
    let nl = crate::csv::nl_value(&codec);
    let mut j = 0;
    while j + unit <= rest.len() {
        let c = crate::csv::unit_at(codec.enc, rest, j);
        j += unit;
        if st.step(c, d, nl) != crate::csv::Step::RecordEnd || base + (j as u64) <= header_end {
            continue;
        }
        parts.lines += 1;
        let done = match by {
            SplitBy::Lines(n) => parts.lines >= n.max(1),
            SplitBy::Bytes(n) => parts.bytes + j as u64 >= n,
            // Unreachable: a CSV is refused the time split above, where the walk of the records
            // would have to decide which line of a multi-line record owns its timestamp.
            SplitBy::Time(_) => false,
        };
        if done {
            return Some(j);
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::encoding::{Codec, Encoding, NlByte};
    use crate::file::{OpenMode, Source};
    use crate::index;
    use std::sync::Arc;

    fn buf_with(data: &[u8], codec: Codec) -> (tempfile::NamedTempFile, TextBuf) {
        let mut f = tempfile::NamedTempFile::new().unwrap();
        f.write_all(data).unwrap();
        f.flush().unwrap();
        let src = Arc::new(Source::open(f.path(), OpenMode::Auto).unwrap());
        let idx = index::build_blocking(&src, codec);
        let mut t = TextBuf::new(src, idx, codec);
        t.blocking = true;
        (f, t)
    }

    #[test]
    fn csv_parts_repeat_the_header() {
        let data = b"id,note\n1,\"a\nb\"\n2,c\n3,d\n";
        let (_f, t) = buf_with(data, Codec::utf8());
        let dir = tempfile::tempdir().unwrap();
        let files = split_to_files(
            &t,
            SplitBy::Lines(2),
            dir.path(),
            "t.csv",
            None,
            Some(CsvSplit {
                dialect: crate::csv::Dialect::new(b','),
                repeat_header: true,
            }),
            &CancelToken::new(),
            &Progress::default(),
        )
        .unwrap()
        .unwrap();
        let parts: Vec<String> = files
            .iter()
            .map(|f| String::from_utf8(fs::read(f).unwrap()).unwrap())
            .collect();
        assert_eq!(parts, ["id,note\n1,\"a\nb\"\n2,c\n", "id,note\n3,d\n"]);
    }

    /// `--time` cuts on the clock the lines print: the hour that opened at `10:00:00` keeps the two
    /// lines and the continuation under them, and `11:00:00` opens the next part.
    #[test]
    fn time_parts_hold_one_window_of_the_logs_clock() {
        let data = b"2024-05-01 10:00:00 one\n2024-05-01 10:00:02 two\n    ... 3 more\n\
                    2024-05-01 11:00:00 three\n2024-05-01 11:59:59 four\n";
        let (_f, t) = buf_with(data, Codec::utf8());
        let dir = tempfile::tempdir().unwrap();
        let files = split_to_files(
            &t,
            SplitBy::Time(3_600_000),
            dir.path(),
            "t.log",
            None,
            None,
            &CancelToken::new(),
            &Progress::default(),
        )
        .unwrap()
        .unwrap();
        let parts: Vec<String> = files
            .iter()
            .map(|f| String::from_utf8(fs::read(f).unwrap()).unwrap())
            .collect();
        assert_eq!(
            parts,
            [
                "2024-05-01 10:00:00 one\n2024-05-01 10:00:02 two\n    ... 3 more\n",
                "2024-05-01 11:00:00 three\n2024-05-01 11:59:59 four\n"
            ]
        );
    }

    /// Times with no date still make windows: the clock counts the day that rolled over at
    /// midnight, so a half-hour part ends at the half hour rather than wherever the log began.
    #[test]
    fn time_parts_follow_times_without_a_date() {
        let data = b"23:40:00 a\n23:59:59 b\n00:00:01 c\n00:20:00 d\n";
        let (_f, t) = buf_with(data, Codec::utf8());
        let dir = tempfile::tempdir().unwrap();
        let files = split_to_files(
            &t,
            SplitBy::Time(30 * 60_000),
            dir.path(),
            "t.log",
            None,
            None,
            &CancelToken::new(),
            &Progress::default(),
        )
        .unwrap()
        .unwrap();
        let parts: Vec<String> = files
            .iter()
            .map(|f| String::from_utf8(fs::read(f).unwrap()).unwrap())
            .collect();
        assert_eq!(
            parts,
            ["23:40:00 a\n23:59:59 b\n", "00:00:01 c\n00:20:00 d\n"]
        );
    }

    /// A document the clock cannot read is a refusal, not one part holding the whole of it, which
    /// is what a time split of prose would otherwise quietly write.
    /// The untimed lines above the first timestamp belong to no earlier window: instead of standing
    /// alone in a part of their own, they open it with the line that has a time.
    #[test]
    fn untimed_lines_ride_with_the_first_window() {
        let data = b"# started by cron\n2024-05-01 10:00:00 one\n2024-05-01 11:00:00 two\n";
        let (_f, t) = buf_with(data, Codec::utf8());
        let dir = tempfile::tempdir().unwrap();
        let files = split_to_files(
            &t,
            SplitBy::Time(3_600_000),
            dir.path(),
            "t.log",
            None,
            None,
            &CancelToken::new(),
            &Progress::default(),
        )
        .unwrap()
        .unwrap();
        let parts: Vec<String> = files
            .iter()
            .map(|f| String::from_utf8(fs::read(f).unwrap()).unwrap())
            .collect();
        assert_eq!(
            parts,
            [
                "# started by cron\n2024-05-01 10:00:00 one\n",
                "2024-05-01 11:00:00 two\n"
            ]
        );
    }

    /// A document the clock cannot read is a refusal, not one part holding the whole of it, which
    /// is what a time split of prose would otherwise quietly write.
    #[test]
    fn time_parts_need_times_in_the_document() {
        let (_f, t) = buf_with(b"alpha\nbeta\n", Codec::utf8());
        let dir = tempfile::tempdir().unwrap();
        let e = split_to_files(
            &t,
            SplitBy::Time(3_600_000),
            dir.path(),
            "t.log",
            None,
            None,
            &CancelToken::new(),
            &Progress::default(),
        )
        .unwrap_err();
        assert!(e.to_string().contains("timestamp"), "{e}");
        assert_eq!(fs::read_dir(dir.path()).unwrap().count(), 0);
    }

    /// A record whose field holds a line break has no line of its own to read a time from, so the
    /// two are refused together before anything is written.
    #[test]
    fn a_csv_is_refused_the_time_split() {
        let (_f, t) = buf_with(b"id,t\n1,\"a\nb\"\n", Codec::utf8());
        let dir = tempfile::tempdir().unwrap();
        let e = split_to_files(
            &t,
            SplitBy::Time(3_600_000),
            dir.path(),
            "t.csv",
            None,
            Some(CsvSplit {
                dialect: crate::csv::Dialect::new(b','),
                repeat_header: false,
            }),
            &CancelToken::new(),
            &Progress::default(),
        )
        .unwrap_err();
        assert_eq!(e.kind(), io::ErrorKind::InvalidInput, "{e}");
        assert_eq!(fs::read_dir(dir.path()).unwrap().count(), 0);
    }

    #[test]
    fn csv_parts_end_between_records() {
        let data = b"id,note\n1,\"a\nb\"\n2,c\n3,\"d\ne\nf\"\n4,g\n";
        let (_f, t) = buf_with(data, Codec::utf8());
        let dir = tempfile::tempdir().unwrap();
        let files = split_to_files(
            &t,
            SplitBy::Lines(2),
            dir.path(),
            "t.csv",
            None,
            Some(CsvSplit {
                dialect: crate::csv::Dialect::new(b','),
                repeat_header: false,
            }),
            &CancelToken::new(),
            &Progress::default(),
        )
        .unwrap()
        .unwrap();
        let parts: Vec<String> = files
            .iter()
            .map(|f| String::from_utf8(fs::read(f).unwrap()).unwrap())
            .collect();
        assert_eq!(
            parts,
            ["id,note\n1,\"a\nb\"\n", "2,c\n3,\"d\ne\nf\"\n", "4,g\n"]
        );
        let dir = tempfile::tempdir().unwrap();
        let files = split_to_files(
            &t,
            SplitBy::Bytes(12),
            dir.path(),
            "t.csv",
            None,
            Some(CsvSplit {
                dialect: crate::csv::Dialect::new(b','),
                repeat_header: false,
            }),
            &CancelToken::new(),
            &Progress::default(),
        )
        .unwrap()
        .unwrap();
        let first = String::from_utf8(fs::read(&files[0]).unwrap()).unwrap();
        assert_eq!(first, "id,note\n1,\"a\nb\"\n");
    }

    #[test]
    fn line_ranges_with_and_without_the_index() {
        let (_f, mut t) = buf_with(b"l1\nl2\nl3\nl4", Codec::utf8());
        let c = CancelToken::new();
        assert_eq!(line_range(&t, 2, 3, &c, None), Some(3..9));
        assert_eq!(line_range(&t, 4, 9, &c, None), Some(9..11));
        assert_eq!(line_range(&t, 5, 6, &c, None), None);
        // An edit makes the counts inexact on a fresh buffer: the slow path must agree.
        t.replace(0..0, b"x\n");
        assert_eq!(line_range(&t, 3, 3, &c, None), Some(5..8));
    }

    fn split(data: &[u8], codec: Codec, by: SplitBy) -> Vec<Vec<u8>> {
        let (_f, t) = buf_with(data, codec);
        let dir = tempfile::tempdir().unwrap();
        let files = split_to_files(
            &t,
            by,
            dir.path(),
            "app.log",
            None,
            None,
            &CancelToken::new(),
            &Progress::default(),
        )
        .unwrap()
        .unwrap();
        files.iter().map(|p| fs::read(p).unwrap()).collect()
    }

    #[test]
    fn split_by_lines_and_size() {
        let data = b"a\nbb\nccc\ndddd\ne";
        assert_eq!(
            split(data, Codec::utf8(), SplitBy::Lines(2)),
            vec![b"a\nbb\n".to_vec(), b"ccc\ndddd\n".to_vec(), b"e".to_vec()]
        );
        assert_eq!(
            split(data, Codec::utf8(), SplitBy::Lines(5)),
            vec![data.to_vec()]
        );
        // At least 4 bytes per part, ending at the next line break.
        assert_eq!(
            split(data, Codec::utf8(), SplitBy::Bytes(4)),
            vec![
                b"a\nbb\n".to_vec(),
                b"ccc\n".to_vec(),
                b"dddd\n".to_vec(),
                b"e".to_vec()
            ]
        );
        assert_eq!(
            split(b"a\nb\n", Codec::utf8(), SplitBy::Lines(1)),
            vec![b"a\n".to_vec(), b"b\n".to_vec()]
        );
        assert_eq!(
            part_path(Path::new("d"), "app.log", 7),
            Path::new("d").join("app.part007.log")
        );
    }

    #[test]
    fn compressed_parts() {
        let data: Vec<u8> = (0..20_000)
            .flat_map(|i: u32| format!("line {i}\n").into_bytes())
            .collect();
        let (_f, t) = buf_with(&data, Codec::utf8());
        let dir = tempfile::tempdir().unwrap();
        let files = split_to_files(
            &t,
            SplitBy::Lines(7000),
            dir.path(),
            "app.log",
            Some(Kind::Zstd),
            None,
            &CancelToken::new(),
            &Progress::default(),
        )
        .unwrap()
        .unwrap();
        assert_eq!(
            files
                .iter()
                .map(|p| p.file_name().unwrap().to_string_lossy().into_owned())
                .collect::<Vec<_>>(),
            [
                "app.part001.log.zst",
                "app.part002.log.zst",
                "app.part003.log.zst"
            ]
        );
        let mut all = Vec::new();
        for p in &files {
            crate::decompress::unpack_to(
                p,
                Kind::Zstd,
                &mut all,
                &CancelToken::new(),
                &Progress::default(),
            )
            .unwrap()
            .unwrap();
        }
        assert!(all == data);
    }

    #[test]
    fn split_utf16_keeps_the_bom_in_every_part() {
        let codec = Codec::new(Encoding::Utf16Le, NlByte::Lf, 2);
        let mut data = vec![0xFF, 0xFE];
        data.extend(codec.encode("one\ntwo\nthree\n"));
        let parts = split(&data, codec, SplitBy::Lines(2));
        let mut first = vec![0xFF, 0xFE];
        first.extend(codec.encode("one\ntwo\n"));
        let mut second = vec![0xFF, 0xFE];
        second.extend(codec.encode("three\n"));
        assert_eq!(parts, vec![first, second]);
    }

    #[test]
    fn existing_part_is_not_overwritten() {
        let (_f, t) = buf_with(b"a\nb\nc\n", Codec::utf8());
        let dir = tempfile::tempdir().unwrap();
        fs::write(part_path(dir.path(), "x.txt", 2), b"keep").unwrap();
        let r = split_to_files(
            &t,
            SplitBy::Lines(1),
            dir.path(),
            "x.txt",
            None,
            None,
            &CancelToken::new(),
            &Progress::default(),
        );
        assert!(r.is_err());
        assert!(
            !part_path(dir.path(), "x.txt", 1).exists(),
            "partial output removed"
        );
        assert_eq!(
            fs::read(part_path(dir.path(), "x.txt", 2)).unwrap(),
            b"keep"
        );
    }

    /// A split writes parts as large as the file it was handed, which is the one output a person never
    /// sized: the run stops with the guard's sentence, and the parts it had reached go with it rather
    /// than staying to hold the room the run could not use.
    #[test]
    fn a_split_stops_before_it_takes_the_volume() {
        let line = b"2024-05-01 10:00:00 INFO worker 7 heartbeat ok queue 12 latency 3ms\n";
        let data = line.repeat(150_000);
        assert!(data.len() > (8 << 20), "the guard first looks 8 MB in");
        let (_f, t) = buf_with(&data, Codec::utf8());
        let dir = tempfile::tempdir().unwrap();
        let e = crate::test_space::with_free(1, || {
            split_to_files(
                &t,
                SplitBy::Bytes(4 << 20),
                dir.path(),
                "big.log",
                None,
                None,
                &CancelToken::new(),
                &Progress::default(),
            )
            .err()
        })
        .expect("a volume with a byte free cannot hold a 10 MB split");
        assert_eq!(e.kind(), io::ErrorKind::StorageFull, "{e}");
        assert!(e.to_string().contains("free after"), "{e}");
        assert_eq!(
            fs::read_dir(dir.path()).unwrap().count(),
            0,
            "the parts written before the refusal go with the run"
        );
    }
}
