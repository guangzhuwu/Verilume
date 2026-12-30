//! Sorting the lines of a file of any size: runs of up to [`RUN_BYTES`] are sorted in memory
//! and written to temporary files, then merged (a k-way merge, in two levels past
//! [`MERGE_WAYS`] runs). Equal lines can be dropped (unique) or counted (most frequent first).

use std::cmp::{Ordering, Reverse};
use std::collections::BinaryHeap;
use std::fs::File;
use std::io::{self, BufReader, Read, Write};

use crate::encoding::Codec;
use crate::lines::LineReader;
use crate::spill::{read_record, Spill, SpillWriter};
use crate::text::TextBuf;
#[cfg(test)]
use verilume_repair::progress::CancelFlag;
use verilume_repair::progress::{Cancel, Progress};

/// Bytes of lines sorted in memory at a time.
pub const RUN_BYTES: usize = 64 << 20;
/// Runs merged at once.
const MERGE_WAYS: usize = 256;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum SortMode {
    #[default]
    Sort,
    /// Sorted, with each line once.
    Unique,
    /// Each line once with how many times it occurs (`count<TAB>line`), most frequent first.
    Count,
}

/// The one field of a line that a batch is ordered by, counted the way `sort -k` counts it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Key {
    /// Which field, from 1.
    pub field: usize,
    /// The character lines are cut at. A space or a tab cuts at runs of itself, so a column-aligned
    /// listing and a line with doubled separators both give the same field.
    pub sep: char,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct SortSpec {
    pub reverse: bool,
    /// By the number at the start of the line (lines without one go last).
    pub numeric: bool,
    pub ignore_case: bool,
    /// Digit runs inside the text compare as numbers, so `v1.2.10` follows `v1.2.9` the way the
    /// file names in a folder do. Only the reading of the text changes; the field, the missing-field
    /// refusal and the whole-line fallback all stay.
    pub natural: bool,
    pub mode: SortMode,
    /// Counts as UTF-8 CSV (`count,line` with a header) rather than `count<TAB>line`.
    pub counts_csv: bool,
    /// What the counted column is called in that header, "line" when left alone. The word listing
    /// sets "word"; nothing about the counting or the quoting changes, only the heading word.
    pub count_label: Option<&'static str>,
    /// By one field of each line rather than by the whole line, which is what turns a sort of log and
    /// listing text into ordering by the column that matters. Equal keys still fall back to the whole
    /// line, and a line that has no such field goes last rather than being guessed at.
    pub key: Option<Key>,
    /// By the count of characters in the line rather than by its text, counting characters and not
    /// bytes so a line of CJK stands at its spoken length. Equal counts fall back to the whole line
    /// the way every other key of this engine settles them.
    pub length: bool,
}

/// The field a [`Key`] asks for, with its blanks taken off the ends.
fn field_of(s: &str, k: Key) -> Option<&str> {
    // Field one is what `sort -k1` means; a number below it is refused where the request is read.
    let nth = k.field.checked_sub(1)?;
    let blank = k.sep == ' ' || k.sep == '\t';
    s.split(k.sep)
        .filter(|p| !blank || !p.trim().is_empty())
        .nth(nth)
        .map(str::trim)
}

/// How two key texts order under the rest of the rule, and whether that answer is already final: a
/// field with no number belongs at the end of the run reversed or not, which is what the numeric read
/// of a whole line already says, and reversing it would put the lines that answer no question first.
fn key_order(spec: &SortSpec, a: &str, b: &str) -> (Ordering, bool) {
    if !spec.numeric {
        return (ord_text(spec, a, b), false);
    }
    match (leading_number(a), leading_number(b)) {
        (Some(p), Some(q)) => (p.total_cmp(&q).then_with(|| ord_text(spec, a, b)), false),
        (Some(_), None) => (Ordering::Less, true),
        (None, Some(_)) => (Ordering::Greater, true),
        (None, None) => (ord_text(spec, a, b), false),
    }
}

fn text_order(a: &str, b: &str, ignore_case: bool) -> Ordering {
    if ignore_case {
        a.to_lowercase().cmp(&b.to_lowercase())
    } else {
        a.cmp(b)
    }
}

/// The text part of the rule: plain bytes, folded, or read with its digit runs standing for
/// numbers, which is the one reading under which an ordered listing of versions, releases and
/// `part-2` before `part-10` comes out the order a person says the names are in.
fn ord_text(spec: &SortSpec, a: &str, b: &str) -> Ordering {
    if spec.natural {
        natural_order(a, b, spec.ignore_case)
    } else {
        text_order(a, b, spec.ignore_case)
    }
}

/// Where the run of ASCII digits starting at `i` ends.
fn digits_end(cs: &[char], mut i: usize) -> usize {
    while cs.get(i).is_some_and(|c| c.is_ascii_digit()) {
        i += 1;
    }
    i
}

fn fold(c: char) -> char {
    c.to_lowercase().next().unwrap_or(c)
}

/// Two texts compared so that each run of digits answers as the number it is written with: `9`
/// before `10`, a run of equal value settling by how it was written (the shorter, plainer spelling
/// first) before the rest of the text is asked. A digit facing a letter is no run at all, and the
/// letters keep their ordinary order around the numbers.
fn natural_order(a: &str, b: &str, ignore_case: bool) -> Ordering {
    let (xa, xb): (Vec<char>, Vec<char>) = (a.chars().collect(), b.chars().collect());
    let (mut p, mut q) = (0usize, 0usize);
    loop {
        let (Some(ca), Some(cb)) = (xa.get(p), xb.get(q)) else {
            return xa.len().cmp(&xb.len());
        };
        let (ca, cb) = (*ca, *cb);
        if ca.is_ascii_digit() && cb.is_ascii_digit() {
            let (ea, eb) = (digits_end(&xa, p), digits_end(&xb, q));
            let (ra, rb) = (&xa[p..ea], &xb[q..eb]);
            let na = ra.iter().position(|c| *c != '0').unwrap_or(ra.len());
            let nb = rb.iter().position(|c| *c != '0').unwrap_or(rb.len());
            let (va, vb) = (&ra[na..], &rb[nb..]);
            match va.len().cmp(&vb.len()).then_with(|| va.cmp(vb)) {
                Ordering::Equal => {
                    // The same number written with more zeros stands after the plain one.
                    if ra.len() != rb.len() {
                        return ra.len().cmp(&rb.len());
                    }
                }
                o => return o,
            }
            p = ea;
            q = eb;
            continue;
        }
        let o = if ignore_case {
            fold(ca).cmp(&fold(cb))
        } else {
            ca.cmp(&cb)
        };
        if o != Ordering::Equal {
            return o;
        }
        p += 1;
        q += 1;
    }
}

fn leading_number(s: &str) -> Option<f64> {
    let t = s.trim_start();
    let end = t
        .char_indices()
        .find(|&(i, c)| !(c.is_ascii_digit() || c == '.' || (i == 0 && (c == '-' || c == '+'))))
        .map(|x| x.0)
        .unwrap_or(t.len());
    t[..end].parse().ok()
}

/// How two lines (raw bytes in `codec`) compare under `spec`.
fn compare(codec: &Codec, spec: &SortSpec, a: &[u8], b: &[u8]) -> Ordering {
    let rev = |o: Ordering| if spec.reverse { o.reverse() } else { o };
    if codec.enc == crate::encoding::Encoding::Utf8
        && !spec.numeric
        && !spec.natural
        && !spec.length
        && !spec.ignore_case
        && spec.key.is_none()
    {
        return rev(a.cmp(b));
    }
    let (x, y) = (codec.decode_lossy(a), codec.decode_lossy(b));
    let by_text = || ord_text(spec, &x, &y);
    // One field decides the order, and the line as a whole settles what that field cannot.
    if let Some(k) = spec.key {
        return match (field_of(&x, k), field_of(&y, k)) {
            (None, None) => rev(by_text()),
            // A line the field was never found in stands at the end whichever way the run goes, which
            // is the answer a line without a number gets from a numeric sort.
            (None, Some(_)) => Ordering::Greater,
            (Some(_), None) => Ordering::Less,
            (Some(p), Some(q)) => {
                let (o, fixed) = key_order(spec, p, q);
                let o = if fixed { o } else { rev(o) };
                match o {
                    Ordering::Equal => rev(by_text()),
                    settled => settled,
                }
            }
        };
    }
    if spec.length {
        // The count decides it; the line as a whole settles what the count cannot.
        return rev(x.chars().count().cmp(&y.chars().count()).then_with(by_text));
    }
    if !spec.numeric {
        return rev(by_text());
    }
    // Lines without a number go last, reversed or not.
    match (leading_number(&x), leading_number(&y)) {
        (Some(p), Some(q)) => rev(p.total_cmp(&q).then_with(by_text)),
        (Some(_), None) => Ordering::Less,
        (None, Some(_)) => Ordering::Greater,
        (None, None) => rev(by_text()),
    }
}

/// Text that is already decoded, so that [`compare_lines`] answers through the very `compare` a
/// file's raw lines go through instead of a second reading of the rule.
const TEXT_CODEC: Codec = Codec {
    enc: crate::encoding::Encoding::Utf8,
    nl: crate::encoding::NlByte::Lf,
    bom_len: 0,
};

/// How two lines of text compare under `spec`. The window sorts a selection with this, so what a
/// person sees in the preview is the answer the same lines get from a sort through temporary runs.
pub fn compare_lines(spec: &SortSpec, a: &str, b: &str) -> Ordering {
    compare(&TEXT_CODEC, spec, a.as_bytes(), b.as_bytes())
}

/// Whether an adjacent pair drops out of a unique run. Without a key this is what it always was, the
/// two lines being the same bytes; with one it is the field that repeats, which is the pass that
/// wants one line per id. Two lines the field was never found in say nothing about each other and
/// repeat only when they are wholly the same, the same answer the ordering gives them: lines that
/// answer no question are kept rather than collapsed into an arbitrary one of themselves.
fn same_key(codec: &Codec, spec: &SortSpec, a: &[u8], b: &[u8]) -> bool {
    if a == b {
        return true;
    }
    let Some(k) = spec.key else {
        return false;
    };
    let (x, y) = (codec.decode_lossy(a), codec.decode_lossy(b));
    match (field_of(&x, k), field_of(&y, k)) {
        (Some(p), Some(q)) => key_order(spec, p, q).0 == Ordering::Equal,
        _ => false,
    }
}

/// Whether two adjacent lines of text repeat each other's key, the question a unique sort of a
/// selection asks of them. Like [`compare_lines`] it is the engine's own answer, so the lines a
/// person watches drop out of the preview are the lines that drop out of a run through temporary
/// files.
pub fn same_key_lines(spec: &SortSpec, a: &str, b: &str) -> bool {
    same_key(&TEXT_CODEC, spec, a.as_bytes(), b.as_bytes())
}

fn write_record(w: &mut impl Write, b: &[u8]) -> io::Result<()> {
    w.write_all(&(b.len() as u32).to_le_bytes())?;
    w.write_all(b)
}

fn next_record(r: &mut impl Read) -> io::Result<Option<Vec<u8>>> {
    let mut n = [0u8; 4];
    if !read_record(r, &mut n)? {
        return Ok(None);
    }
    let mut b = vec![0u8; u32::from_le_bytes(n) as usize];
    r.read_exact(&mut b)?;
    Ok(Some(b))
}

/// Sorts records (stable) with `cmp`, through temporary runs when they do not fit in
/// `run_bytes`; `emit` gets them in order. `None` when cancelled.
fn external_sort(
    mut records: impl FnMut() -> io::Result<Option<Vec<u8>>>,
    cmp: &dyn Fn(&[u8], &[u8]) -> Ordering,
    run_bytes: usize,
    cancel: &dyn Cancel,
    emit: &mut dyn FnMut(&[u8]) -> io::Result<()>,
) -> io::Result<Option<()>> {
    let mut spill: Option<Spill> = None;
    let mut runs: Vec<String> = Vec::new();
    let mut batch: Vec<Vec<u8>> = Vec::new();
    let mut size = 0usize;
    let mut done = false;
    while !done {
        match records()? {
            Some(r) => {
                size += r.len() + 24;
                batch.push(r);
            }
            None => done = true,
        }
        if cancel.is_cancelled() {
            return Ok(None);
        }
        if size >= run_bytes || (done && !runs.is_empty() && !batch.is_empty()) {
            batch.sort_by(|a, b| cmp(a, b));
            let s = match &spill {
                Some(s) => s,
                None => spill.insert(Spill::new("sort")?),
            };
            let name = format!("run-{}", runs.len());
            let mut w = s.create(&name)?;
            for r in batch.drain(..) {
                write_record(&mut w, &r)?;
            }
            w.flush()?;
            runs.push(name);
            size = 0;
        }
    }
    let Some(spill) = spill else {
        // All in memory.
        batch.sort_by(|a, b| cmp(a, b));
        for r in &batch {
            emit(r)?;
        }
        return Ok(Some(()));
    };
    // Merge in levels of at most MERGE_WAYS runs, keeping runs in input order (stable).
    let mut level = 0;
    while runs.len() > MERGE_WAYS {
        let mut next = Vec::new();
        for (k, group) in runs.chunks(MERGE_WAYS).enumerate() {
            let name = format!("merge-{level}-{k}");
            let mut w = spill.create(&name)?;
            merge(&spill, group, cmp, cancel, &mut |r| write_record(&mut w, r))?;
            w.flush()?;
            next.push(name);
        }
        runs = next;
        level += 1;
    }
    merge(&spill, &runs, cmp, cancel, emit)
}

/// One record at the head of a run, ordered for a min-heap (ties go to the earlier run).
struct Head<'a> {
    rec: Vec<u8>,
    run: usize,
    cmp: &'a dyn Fn(&[u8], &[u8]) -> Ordering,
}

impl PartialEq for Head<'_> {
    fn eq(&self, o: &Self) -> bool {
        self.cmp(o) == Ordering::Equal
    }
}
impl Eq for Head<'_> {}
impl PartialOrd for Head<'_> {
    fn partial_cmp(&self, o: &Self) -> Option<Ordering> {
        Some(self.cmp(o))
    }
}
impl Ord for Head<'_> {
    fn cmp(&self, o: &Self) -> Ordering {
        (self.cmp)(&self.rec, &o.rec).then(self.run.cmp(&o.run))
    }
}

fn merge(
    spill: &Spill,
    runs: &[String],
    cmp: &dyn Fn(&[u8], &[u8]) -> Ordering,
    cancel: &dyn Cancel,
    emit: &mut dyn FnMut(&[u8]) -> io::Result<()>,
) -> io::Result<Option<()>> {
    let mut readers: Vec<BufReader<File>> = runs
        .iter()
        .map(|r| spill.open(r))
        .collect::<io::Result<_>>()?;
    let mut heap = BinaryHeap::new();
    for (i, r) in readers.iter_mut().enumerate() {
        if let Some(rec) = next_record(r)? {
            heap.push(Reverse(Head { rec, run: i, cmp }));
        }
    }
    let mut n = 0u64;
    while let Some(Reverse(h)) = heap.pop() {
        emit(&h.rec)?;
        if let Some(rec) = next_record(&mut readers[h.run])? {
            heap.push(Reverse(Head {
                rec,
                run: h.run,
                cmp,
            }));
        }
        n += 1;
        if n.is_multiple_of(65_536) && cancel.is_cancelled() {
            return Ok(None);
        }
    }
    Ok(Some(()))
}

/// Writes the document's lines sorted (unique, or counted) by `spec`, each ending with `eol`
/// (encoded), keeping a byte order mark. Returns the lines written, or `None` when cancelled.
pub fn sort_to(
    buf: &TextBuf,
    spec: SortSpec,
    eol: &[u8],
    out: &mut dyn Write,
    cancel: &dyn Cancel,
    progress: Option<&dyn Progress>,
) -> io::Result<Option<u64>> {
    sort_runs(buf, spec, eol, out, cancel, progress, RUN_BYTES)
}

#[allow(clippy::too_many_arguments)]
fn sort_runs(
    buf: &TextBuf,
    spec: SortSpec,
    eol: &[u8],
    out: &mut dyn Write,
    cancel: &dyn Cancel,
    progress: Option<&dyn Progress>,
    run_bytes: usize,
) -> io::Result<Option<u64>> {
    let codec = buf.codec;
    if let Some(p) = progress {
        p.set_total(buf.len());
    }
    if spec.counts_csv {
        let label = spec.count_label.unwrap_or("line");
        out.write_all(format!("count,{label}\n").as_bytes())?;
    } else {
        let bom = buf
            .read(0..codec.bom_len as u64)
            .ok_or_else(|| io::Error::other("Could not read the document"))?;
        out.write_all(&bom)?;
    }
    let mut lines = LineReader::new(buf);
    let mut read = 0u64;
    let records = || -> io::Result<Option<Vec<u8>>> {
        let r = lines.next()?.map(|(_, l)| l.to_vec());
        read += 1;
        if read.is_multiple_of(65_536) {
            if let Some(p) = progress {
                p.set_done(lines.taken());
            }
        }
        Ok(r)
    };
    let line_cmp = |a: &[u8], b: &[u8]| compare(&codec, &spec, a, b);
    let mut written = 0u64;
    let mut prev: Option<Vec<u8>> = None;
    let mut count = 0u64;
    match spec.mode {
        SortMode::Sort => {
            let r = external_sort(records, &line_cmp, run_bytes, cancel, &mut |l| {
                written += 1;
                out.write_all(l)?;
                out.write_all(eol)
            })?;
            Ok(r.map(|_| written))
        }
        SortMode::Unique => {
            let r = external_sort(records, &line_cmp, run_bytes, cancel, &mut |l| {
                if prev.as_ref().is_some_and(|p| same_key(&codec, &spec, p, l)) {
                    return Ok(());
                }
                prev = Some(l.to_vec());
                written += 1;
                out.write_all(l)?;
                out.write_all(eol)
            })?;
            Ok(r.map(|_| written))
        }
        SortMode::Count => {
            // Counted runs of equal lines, then sorted by count (most first), line order kept.
            let mut counted: Vec<Vec<u8>> = Vec::new();
            let push = |prev: &Option<Vec<u8>>, count: u64, counted: &mut Vec<Vec<u8>>| {
                if let Some(p) = prev {
                    let mut rec = (u64::MAX - count).to_be_bytes().to_vec();
                    rec.extend_from_slice(p);
                    counted.push(rec);
                }
            };
            // The counted lines are themselves sorted externally (they can be as many).
            let mut spill_counts: Option<(Spill, SpillWriter)> = None;
            let mut kept = 0usize;
            let r = external_sort(records, &line_cmp, run_bytes, cancel, &mut |l| {
                if prev.as_deref() == Some(l) {
                    count += 1;
                    return Ok(());
                }
                push(&prev, count, &mut counted);
                kept += counted.last().map_or(0, |c| c.len());
                if kept > run_bytes {
                    let (_, w) = match &mut spill_counts {
                        Some(x) => x,
                        None => {
                            let s = Spill::new("counts")?;
                            let w = s.create("counted")?;
                            spill_counts.insert((s, w))
                        }
                    };
                    for c in counted.drain(..) {
                        write_record(w, &c)?;
                    }
                    kept = 0;
                }
                prev = Some(l.to_vec());
                count = 1;
                Ok(())
            })?;
            if r.is_none() {
                return Ok(None);
            }
            push(&prev, count, &mut counted);
            let mut from_disk = match spill_counts {
                Some((s, mut w)) => {
                    w.flush()?;
                    drop(w);
                    Some((s.open("counted")?, s))
                }
                None => None,
            };
            let mut mem = counted.into_iter();
            let records = || -> io::Result<Option<Vec<u8>>> {
                if let Some((r, _)) = &mut from_disk {
                    if let Some(rec) = next_record(r)? {
                        return Ok(Some(rec));
                    }
                }
                Ok(mem.next())
            };
            let by_count = |a: &[u8], b: &[u8]| a[..8].cmp(&b[..8]);
            let tab = codec.encode("\t");
            let r = external_sort(records, &by_count, run_bytes, cancel, &mut |rec| {
                let n = u64::MAX - u64::from_be_bytes(rec[..8].try_into().unwrap());
                written += 1;
                if spec.counts_csv {
                    let line = crate::csv::quote_field(
                        &codec.decode_lossy(&rec[8..]),
                        crate::csv::Dialect::new(b','),
                    );
                    return writeln!(out, "{n},{line}");
                }
                out.write_all(&codec.encode(&n.to_string()))?;
                out.write_all(&tab)?;
                out.write_all(&rec[8..])?;
                out.write_all(eol)
            })?;
            Ok(r.map(|_| written))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::file::{OpenMode, Source};
    use crate::index::LineIndex;
    use std::sync::Arc;

    fn buf(data: &[u8]) -> (tempfile::NamedTempFile, TextBuf) {
        let mut f = tempfile::NamedTempFile::new().unwrap();
        f.write_all(data).unwrap();
        f.flush().unwrap();
        let s = Arc::new(Source::open(f.path(), OpenMode::Auto).unwrap());
        let det = crate::encoding::detect(data, true);
        (
            f,
            TextBuf::new(s.clone(), LineIndex::new(s.len()), det.codec),
        )
    }

    fn sorted(data: &str, spec: SortSpec, run_bytes: usize) -> String {
        let (_f, b) = buf(data.as_bytes());
        let mut out = Vec::new();
        sort_runs(
            &b,
            spec,
            b"\n",
            &mut out,
            &CancelFlag::new(),
            None,
            run_bytes,
        )
        .unwrap()
        .unwrap();
        String::from_utf8(out).unwrap()
    }

    #[test]
    fn modes_in_memory_and_through_runs() {
        let text = "pear\napple\nPear\nbanana\napple\n10 x\n9 y\napple\n";
        for run in [usize::MAX, 30, 1] {
            assert_eq!(
                sorted(text, SortSpec::default(), run),
                "10 x\n9 y\nPear\napple\napple\napple\nbanana\npear\n",
                "run {run}"
            );
            assert_eq!(
                sorted(
                    text,
                    SortSpec {
                        mode: SortMode::Unique,
                        ..Default::default()
                    },
                    run
                ),
                "10 x\n9 y\nPear\napple\nbanana\npear\n"
            );
            assert_eq!(
                sorted(
                    text,
                    SortSpec {
                        reverse: true,
                        ..Default::default()
                    },
                    run
                )
                .lines()
                .next(),
                Some("pear")
            );
            assert_eq!(
                sorted(
                    text,
                    SortSpec {
                        numeric: true,
                        ..Default::default()
                    },
                    run
                )
                .lines()
                .take(2)
                .collect::<Vec<_>>(),
                ["9 y", "10 x"]
            );
            // Ignoring case keeps the original order of equal keys (stable).
            assert!(
                sorted(
                    text,
                    SortSpec {
                        ignore_case: true,
                        ..Default::default()
                    },
                    run
                )
                .contains("pear\nPear\n"),
                "run {run}"
            );
            assert_eq!(
                sorted(
                    text,
                    SortSpec {
                        mode: SortMode::Count,
                        ..Default::default()
                    },
                    run
                ),
                "3\tapple\n1\t10 x\n1\t9 y\n1\tPear\n1\tbanana\n1\tpear\n",
                "run {run}"
            );
            assert!(sorted(
                "b,1\na\nb,1\n",
                SortSpec {
                    mode: SortMode::Count,
                    counts_csv: true,
                    ..Default::default()
                },
                run
            )
            .starts_with("count,line\n2,\"b,1\"\n1,a\n"));
            assert!(sorted(
                "b,1\na\nb,1\n",
                SortSpec {
                    mode: SortMode::Count,
                    counts_csv: true,
                    count_label: Some("word"),
                    ..Default::default()
                },
                run
            )
            .starts_with("count,word\n2,\"b,1\"\n1,a\n"));
        }
    }

    #[test]
    fn many_runs_merge_in_levels_and_keep_the_bom() {
        let text: String = (0..3000)
            .map(|i| format!("{:04}\n", (i * 7919) % 3000))
            .collect();
        let out = sorted(&text, SortSpec::default(), 8);
        let want: String = (0..3000).map(|i| format!("{i:04}\n")).collect();
        assert!(out == want);
        let with_bom = "\u{feff}b\na\n".to_string();
        assert_eq!(sorted(&with_bom, SortSpec::default(), 1), "\u{feff}a\nb\n");
        // UTF-16, CRLF.
        let utf16: Vec<u8> = [0xFF, 0xFE]
            .into_iter()
            .chain(
                "b\r\nä\r\na\r\n"
                    .encode_utf16()
                    .flat_map(|u| u.to_le_bytes()),
            )
            .collect();
        let (_f, b) = buf(&utf16);
        let mut out = Vec::new();
        let eol: Vec<u8> = "\r\n"
            .encode_utf16()
            .flat_map(|u| u.to_le_bytes())
            .collect();
        sort_runs(
            &b,
            SortSpec::default(),
            &eol,
            &mut out,
            &CancelFlag::new(),
            None,
            1,
        )
        .unwrap()
        .unwrap();
        let back = String::from_utf16(
            &out[2..]
                .chunks(2)
                .map(|c| u16::from_le_bytes([c[0], c[1]]))
                .collect::<Vec<_>>(),
        )
        .unwrap();
        assert_eq!(back, "a\r\nb\r\nä\r\n");
        let c = CancelFlag::new();
        c.cancel();
        let (_g, b) = buf(text.as_bytes());
        assert_eq!(
            sort_runs(&b, SortSpec::default(), b"\n", &mut Vec::new(), &c, None, 8).unwrap(),
            None
        );
    }

    /// Ordered by one column of each line, which is what makes a log or a listing sortable at all.
    #[test]
    fn a_sort_can_take_its_order_from_one_field_of_the_line() {
        let text = "bob,3,x\nann,10,y\ncid,1,z\n";
        let by = |spec: SortSpec| -> Vec<String> {
            sorted(text, spec, usize::MAX)
                .lines()
                .map(str::to_string)
                .collect()
        };
        let col = |field: usize| Key { field, sep: ',' };
        // Without a column the line is read from its first byte, so this is an order of names.
        assert_eq!(by(SortSpec::default()), ["ann,10,y", "bob,3,x", "cid,1,z"]);
        assert_eq!(
            by(SortSpec {
                key: Some(col(2)),
                ..Default::default()
            }),
            ["cid,1,z", "ann,10,y", "bob,3,x"]
        );
        // The column read as a number, so ten is after three rather than before it.
        assert_eq!(
            by(SortSpec {
                key: Some(col(2)),
                numeric: true,
                ..Default::default()
            }),
            ["cid,1,z", "bob,3,x", "ann,10,y"]
        );
        assert_eq!(
            by(SortSpec {
                key: Some(col(2)),
                numeric: true,
                reverse: true,
                ..Default::default()
            }),
            ["ann,10,y", "bob,3,x", "cid,1,z"]
        );
        // Equal fields are settled by the line itself, which is what makes the run repeatable.
        let same = "zed,4,b\nann,4,a\nmike,4,c\n";
        assert_eq!(
            sorted(
                same,
                SortSpec {
                    key: Some(col(2)),
                    ..Default::default()
                },
                usize::MAX
            )
            .lines()
            .collect::<Vec<_>>(),
            ["ann,4,a", "mike,4,c", "zed,4,b"]
        );
        // A line with no such field is not guessed at: it stands at the end, reversed or not.
        let short = "a,9\nb\nc,1\n";
        for rev in [false, true] {
            let got = sorted(
                short,
                SortSpec {
                    key: Some(col(2)),
                    reverse: rev,
                    ..Default::default()
                },
                usize::MAX,
            );
            let lines: Vec<&str> = got.lines().collect();
            assert_eq!(
                lines.last(),
                Some(&"b"),
                "reverse {rev} put the short line elsewhere"
            );
            assert_eq!(lines.len(), 3);
        }
        // A column-aligned listing, where runs of blanks rather than one character divide the fields:
        // the blanks a line starts with do not shift the count, and a heading with no number in the
        // column is a line the column says nothing about.
        let wide = "  30  beta\n 9 alpha\n  20 gamma\n size name\n";
        assert_eq!(
            sorted(
                wide,
                SortSpec {
                    key: Some(Key { field: 1, sep: ' ' }),
                    numeric: true,
                    ..Default::default()
                },
                usize::MAX,
            )
            .lines()
            .collect::<Vec<_>>(),
            [" 9 alpha", "  20 gamma", "  30  beta", " size name"]
        );
        assert_eq!(
            sorted(
                wide,
                SortSpec {
                    key: Some(Key { field: 2, sep: ' ' }),
                    ..Default::default()
                },
                usize::MAX,
            )
            .lines()
            .collect::<Vec<_>>(),
            [" 9 alpha", "  30  beta", "  20 gamma", " size name"]
        );
        // The same rule through temporary runs of one line each, which merges rather than sorts.
        assert_eq!(
            sorted(
                text,
                SortSpec {
                    key: Some(col(2)),
                    ..Default::default()
                },
                1
            )
            .lines()
            .collect::<Vec<_>>(),
            ["cid,1,z", "ann,10,y", "bob,3,x"]
        );
    }

    /// What [`compare_lines`] says about two lines is what the runs say about the whole file, which is
    /// the promise the sort-by-column dialog makes when it shows its preview before it writes.
    #[test]
    fn the_order_of_text_agrees_with_the_order_of_the_runs() {
        let text = "zed,4,b\nann,4,a\nmike,2,c\nbob,x\nkim,10,y\n";
        let col = |field: usize| Key { field, sep: ',' };
        let specs = [
            SortSpec::default(),
            SortSpec {
                reverse: true,
                ..Default::default()
            },
            SortSpec {
                ignore_case: true,
                ..Default::default()
            },
            SortSpec {
                numeric: true,
                ..Default::default()
            },
            SortSpec {
                key: Some(col(2)),
                ..Default::default()
            },
            SortSpec {
                key: Some(col(1)),
                reverse: true,
                ..Default::default()
            },
            SortSpec {
                key: Some(col(2)),
                numeric: true,
                reverse: true,
                ..Default::default()
            },
        ];
        for spec in specs {
            // Sorted in memory the way the window does it, against the same lines through runs of
            // every size, including one line each.
            let mut lines: Vec<&str> = text.lines().collect();
            lines.sort_by(|a, b| compare_lines(&spec, a, b));
            for run in [usize::MAX, 12, 1] {
                let out = sorted(text, spec, run);
                let through: Vec<&str> = out.lines().collect();
                assert_eq!(lines, through, "{spec:?} through runs of {run}");
            }
        }
    }

    #[test]
    fn a_unique_run_drops_repeats_of_the_column() {
        let text = "bob,3,x\nann,3,y\ncid,1,z\nno_comma\nzz,1,w\n";
        let spec = SortSpec {
            mode: SortMode::Unique,
            key: Some(Key { field: 2, sep: ',' }),
            ..Default::default()
        };
        // One line per value of the second field, the first of each in the run's own order; the
        // line the field was never found in stands apart, kept although another line also lacks it.
        let want = "cid,1,z\nann,3,y\nno_comma\n";
        for run in [usize::MAX, 12, 1] {
            assert_eq!(sorted(text, spec, run), want, "runs of {run}");
        }
        assert_eq!(crate::textops::sort_lines_by(text, &spec), want);
        // Case belongs to the field the way it belongs to the order: asked to ignore it, two
        // spellings of one value are one value; not asked, both stand.
        let pair = "1,Ann,x\n2,ann,y\n";
        let loose = SortSpec {
            ignore_case: true,
            ..spec
        };
        assert_eq!(sorted(pair, loose, usize::MAX), "1,Ann,x\n");
        assert_eq!(sorted(pair, spec, usize::MAX), pair);
        // A unique sort that was never given a column repeats only the wholly same line, which is
        // what it has always dropped.
        let whole = SortSpec {
            mode: SortMode::Unique,
            ..Default::default()
        };
        assert_eq!(sorted("b\na\nb\na\n", whole, usize::MAX), "a\nb\n");
    }

    #[test]
    fn the_natural_order_reads_every_digit_run_as_a_number() {
        // Where byte order puts `10` among the `1`s, the smart order answers with the order the
        // names are said in — versions, releases, and a `part-2` that comes before `part-10`.
        let text = "v1.10.0\nv1.2.10\nv1.2.9\nrel 2\nrel 10\n";
        let spec = SortSpec {
            natural: true,
            ..Default::default()
        };
        let want = "rel 2\nrel 10\nv1.2.9\nv1.2.10\nv1.10.0\n";
        for run in [usize::MAX, 12, 1] {
            assert_eq!(sorted(text, spec, run), want, "runs of {run}");
        }
        assert_eq!(crate::textops::sort_lines_by(text, &spec), want);
        // Byte order, for the record, is the reading that disagrees.
        assert_eq!(
            crate::textops::sort_lines_by(text, &SortSpec::default()),
            "rel 10\nrel 2\nv1.10.0\nv1.2.10\nv1.2.9\n"
        );
        // One number written plainly stands before the same number padded, which is the spelling
        // the run had to settle somehow, and reverse turns the whole reading around with it.
        let loose = SortSpec {
            natural: true,
            ignore_case: true,
            ..Default::default()
        };
        assert_eq!(sorted("a01b\na1b\n", loose, usize::MAX), "a1b\na01b\n");
        // The spelling settles the pair before the text behind the numbers is asked, which is why
        // `a1z` stands first even though its `z` is the larger letter.
        assert_eq!(sorted("a01a\na1z\n", loose, usize::MAX), "a1z\na01a\n");
        let back = SortSpec {
            reverse: true,
            ..spec
        };
        assert_eq!(
            sorted(text, back, usize::MAX),
            "v1.10.0\nv1.2.10\nv1.2.9\nrel 10\nrel 2\n"
        );
        // The same reading reaches a named field, and a unique run asks of the field exactly what
        // the ordering asked: two spellings of one number are one order apart and both stand,
        // because the run that padded them differently wrote different values.
        let keyed = SortSpec {
            natural: true,
            key: Some(Key { field: 2, sep: ',' }),
            ..Default::default()
        };
        assert_eq!(
            sorted("x,part-10,a\nx,part-2,b\n", keyed, usize::MAX),
            "x,part-2,b\nx,part-10,a\n"
        );
        let u = SortSpec {
            mode: SortMode::Unique,
            ..keyed
        };
        // The drop asks of the field exactly what the ordering asked: the twice-written
        // `part-10` is one value and the second line goes, while `part-02` stands beside
        // `part-2` because the smart order itself tells those spellings apart.
        assert_eq!(
            sorted(
                "v,part-10,z\nv,part-2,y\nv,part-10,w\nv,part-02,x\n",
                u,
                usize::MAX
            ),
            "v,part-2,y\nv,part-02,x\nv,part-10,w\n"
        );
    }
}
