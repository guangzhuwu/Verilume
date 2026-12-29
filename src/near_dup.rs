//! Near-duplicate and leakage checks over the text records of JSON Lines evaluation datasets.
//!
//! Each record's text is normalized into word shingles (character shingles for short text) and
//! summarized with a MinHash sketch. A banded LSH index finds near matches without comparing every
//! pair, so the check streams records from disk and keeps only the sketches and band heads.

use std::collections::HashMap;
use std::io;

use serde_json::Value;

use crate::jobs::{CancelToken, Progress};
use crate::limits::Skips;
use crate::lines::LineReader;
use crate::text::TextBuf;

/// Similarity at or above which a pair is reported unless `--threshold` says otherwise.
pub const DEFAULT_THRESHOLD: f64 = 0.8;
/// Most findings kept.
pub const FINDINGS_MAX: usize = 10_000;

const HASHES: usize = 32;
const ROWS: usize = 4;
const BANDS: usize = HASHES / ROWS;
const FEATURES_MAX: usize = 2048;

const fn mix64(mut x: u64) -> u64 {
    x ^= x >> 30;
    x = x.wrapping_mul(0xbf58_476d_1ce4_e5b9);
    x ^= x >> 27;
    x = x.wrapping_mul(0x94d0_49bb_1331_11eb);
    x ^ (x >> 31)
}

const fn seed(i: usize) -> u64 {
    mix64(0x9e37_79b9_7f4a_7c15u64.wrapping_add((i as u64).wrapping_mul(0xbf58_476d_1ce4_e5b9)))
}

const SEEDS: [u64; HASHES] = {
    let mut out = [0u64; HASHES];
    let mut i = 0;
    while i < HASHES {
        out[i] = seed(i);
        i += 1;
    }
    out
};

const FNV_OFFSET: u64 = 0xcbf2_9ce4_8422_2325;
const FNV_PRIME: u64 = 0x0000_0100_0000_01b3;

fn fnv_bytes(mut h: u64, bytes: &[u8]) -> u64 {
    for &b in bytes {
        h ^= b as u64;
        h = h.wrapping_mul(FNV_PRIME);
    }
    h
}

fn hash_shingle(bytes: &[u8]) -> u64 {
    mix64(fnv_bytes(FNV_OFFSET, bytes))
}

fn hash_window(window: &[String]) -> u64 {
    let mut h = FNV_OFFSET;
    for (i, token) in window.iter().enumerate() {
        if i > 0 {
            h ^= b' ' as u64;
            h = h.wrapping_mul(FNV_PRIME);
        }
        h = fnv_bytes(h, token.as_bytes());
    }
    mix64(h)
}

fn hash_chars(window: &[char]) -> u64 {
    let mut h = FNV_OFFSET;
    for &ch in window {
        for b in (ch as u32).to_le_bytes() {
            if b != 0 {
                h ^= b as u64;
                h = h.wrapping_mul(FNV_PRIME);
            }
        }
    }
    mix64(h)
}

fn is_cjk(ch: char) -> bool {
    matches!(
        ch as u32,
        0x3040..=0x30ff
            | 0x3400..=0x4dbf
            | 0x4e00..=0x9fff
            | 0xac00..=0xd7af
            | 0xf900..=0xfaff
            | 0x20000..=0x2a6df
    )
}

fn push_token(tokens: &mut Vec<String>, cur: &mut String) {
    if !cur.is_empty() {
        tokens.push(std::mem::take(cur));
    }
}

fn tokenize(text: &str) -> Vec<String> {
    let mut tokens = Vec::new();
    let mut cur = String::new();
    for ch in text.chars() {
        if ch.is_alphanumeric() {
            if is_cjk(ch) {
                push_token(&mut tokens, &mut cur);
                tokens.push(ch.to_lowercase().collect());
            } else {
                for lower in ch.to_lowercase() {
                    cur.push(lower);
                }
            }
        } else {
            push_token(&mut tokens, &mut cur);
        }
    }
    push_token(&mut tokens, &mut cur);
    tokens
}

fn features(tokens: &[String]) -> Vec<u64> {
    if tokens.len() >= 8 {
        return tokens.windows(3).map(hash_window).collect();
    }
    let compact: String = tokens.concat();
    let chars: Vec<char> = compact.chars().collect();
    if chars.len() >= 4 {
        chars.windows(4).map(hash_chars).collect()
    } else {
        tokens.iter().map(|t| hash_shingle(t.as_bytes())).collect()
    }
}

#[derive(Clone)]
struct Sketch {
    sig: [u16; HASHES],
}

impl Sketch {
    fn new(text: &str) -> Option<Sketch> {
        let tokens = tokenize(text);
        if tokens.is_empty() {
            return None;
        }
        let mut feats = features(&tokens);
        if feats.is_empty() {
            return None;
        }
        feats.sort_unstable();
        feats.dedup();
        feats.truncate(FEATURES_MAX);
        let mut sig = [u16::MAX; HASHES];
        for &h in &feats {
            for (i, slot) in sig.iter_mut().enumerate() {
                let v = mix64(h ^ SEEDS[i]) as u16;
                if v < *slot {
                    *slot = v;
                }
            }
        }
        Some(Sketch { sig })
    }
}

fn similarity(a: &[u16; HASHES], b: &[u16; HASHES]) -> f64 {
    let same = a.iter().zip(b).filter(|(x, y)| x == y).count();
    same as f64 / HASHES as f64
}

fn band_key(sig: &[u16; HASHES], band: usize) -> u64 {
    let mut key = 0u64;
    for i in 0..ROWS {
        key = (key << 16) | sig[band * ROWS + i] as u64;
    }
    key
}

struct Entry {
    line: u64,
    at: u64,
    sig: [u16; HASHES],
}

struct Index {
    entries: Vec<Entry>,
    bands: [HashMap<u64, u32>; BANDS],
    next: Vec<[u32; BANDS]>,
}

impl Index {
    fn new() -> Index {
        Index {
            entries: Vec::new(),
            bands: std::array::from_fn(|_| HashMap::new()),
            next: Vec::new(),
        }
    }

    fn best(&self, sig: &[u16; HASHES], threshold: f64) -> Option<(u32, f64)> {
        let mut candidates = Vec::new();
        for (band, map) in self.bands.iter().enumerate() {
            let Some(&head) = map.get(&band_key(sig, band)) else {
                continue;
            };
            let mut cur = head;
            while cur != u32::MAX {
                candidates.push(cur);
                cur = self.next[cur as usize][band];
            }
        }
        candidates.sort_unstable();
        candidates.dedup();
        let mut best: Option<(u32, f64)> = None;
        for id in candidates {
            let score = similarity(sig, &self.entries[id as usize].sig);
            if score >= threshold && best.is_none_or(|(_, was)| score > was) {
                best = Some((id, score));
            }
        }
        best
    }

    fn insert(&mut self, line: u64, at: u64, sig: [u16; HASHES]) {
        if self.entries.len() >= u32::MAX as usize {
            return;
        }
        let id = self.entries.len() as u32;
        let mut links = [u32::MAX; BANDS];
        for (band, map) in self.bands.iter_mut().enumerate() {
            if let Some(old) = map.insert(band_key(&sig, band), id) {
                links[band] = old;
            }
        }
        self.entries.push(Entry { line, at, sig });
        self.next.push(links);
    }

    fn record(&self, id: u32) -> (u64, u64) {
        let entry = &self.entries[id as usize];
        (entry.line, entry.at)
    }
}

/// Settings for a near-duplicate or leakage check.
#[derive(Clone, Debug)]
pub struct Options {
    /// Dotted path of the text field, or `None` to pick a common one (`messages`, `text`, ...).
    pub field: Option<String>,
    /// Similarity at or above which a pair is reported.
    pub threshold: f64,
}

impl Default for Options {
    fn default() -> Options {
        Options {
            field: None,
            threshold: DEFAULT_THRESHOLD,
        }
    }
}

/// One pair of records at or above the threshold.
#[derive(Clone, Debug, PartialEq)]
pub struct Finding {
    /// 1-based physical line in the checked file.
    pub left: u64,
    pub left_at: u64,
    /// 1-based physical line in the same file or in the corpus file.
    pub right: u64,
    pub right_at: u64,
    pub similarity: f64,
}

/// How many records a file held, and how they were read.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ReadStats {
    pub records: u64,
    pub used: u64,
    pub missing: u64,
    pub bad: u64,
}

/// What one check found.
#[derive(Clone, Debug, PartialEq)]
pub struct Report {
    pub scanned: ReadStats,
    pub corpus: Option<ReadStats>,
    pub findings: Vec<Finding>,
    pub capped: bool,
    /// Findings beyond [`FINDINGS_MAX`] that were not listed.
    pub skipped_findings: u64,
}

impl Report {
    /// Findings left out under the finding limit, named with that limit.
    pub fn skips(&self) -> Skips {
        let mut s = Skips::new();
        s.record(
            "near_dup.findings",
            self.skipped_findings,
            "records",
            "FINDINGS_MAX",
            FINDINGS_MAX as u64,
            "findings",
        );
        s
    }
}

/// What a cleaning run found and wrote: the same report a check gives, plus the lines kept and
/// the records left out. `dropped` counts matches even after the findings list is capped.
#[derive(Clone, Debug, PartialEq)]
pub struct Cleaned {
    pub report: Report,
    pub kept: u64,
    pub dropped: u64,
}

fn non_empty(s: String) -> Option<String> {
    if s.trim().is_empty() {
        None
    } else {
        Some(s)
    }
}

fn value_at<'a>(value: &'a Value, path: &str) -> Option<&'a Value> {
    if path.is_empty() {
        return None;
    }
    if let Value::Object(map) = value {
        if let Some(found) = map.get(path) {
            return Some(found);
        }
    }
    let mut cur = value;
    for seg in path.split('.') {
        cur = match cur {
            Value::Object(map) => map.get(seg)?,
            Value::Array(items) => items.get(seg.parse::<usize>().ok()?)?,
            _ => return None,
        };
    }
    Some(cur)
}

fn item_text(item: &Value) -> Option<String> {
    match item {
        Value::String(s) => non_empty(s.clone()),
        Value::Object(map) => {
            for key in ["content", "value", "text"] {
                if let Some(text) = map.get(key).and_then(value_text) {
                    return Some(text);
                }
            }
            None
        }
        _ => None,
    }
}

fn value_text(value: &Value) -> Option<String> {
    match value {
        Value::String(s) => non_empty(s.clone()),
        Value::Array(items) => {
            let parts: Vec<String> = items.iter().filter_map(item_text).collect();
            non_empty(parts.join("\n"))
        }
        Value::Object(map) => {
            for key in ["content", "value", "text", "prompt", "completion"] {
                if let Some(text) = map.get(key).and_then(value_text) {
                    return Some(text);
                }
            }
            None
        }
        _ => None,
    }
}

fn object_text(value: &Value, field: Option<&str>) -> Option<String> {
    if let Some(path) = field {
        return value_at(value, path).and_then(value_text);
    }
    let Value::Object(map) = value else {
        return value_text(value);
    };
    if let Some(messages) = map.get("messages").and_then(Value::as_array) {
        let parts: Vec<String> = messages.iter().filter_map(item_text).collect();
        if let Some(text) = non_empty(parts.join("\n")) {
            return Some(text);
        }
    }
    if let Some(turns) = map.get("conversations").and_then(Value::as_array) {
        let parts: Vec<String> = turns.iter().filter_map(item_text).collect();
        if let Some(text) = non_empty(parts.join("\n")) {
            return Some(text);
        }
    }
    if map.contains_key("prompt") || map.contains_key("completion") {
        let prompt = map.get("prompt").and_then(Value::as_str).unwrap_or("");
        let completion = map.get("completion").and_then(Value::as_str).unwrap_or("");
        if let Some(text) = non_empty(format!("{prompt}\n{completion}")) {
            return Some(text);
        }
    }
    if let Some(instruction) = map.get("instruction").and_then(Value::as_str) {
        let input = map.get("input").and_then(Value::as_str).unwrap_or("");
        if let Some(text) = non_empty(format!("{instruction}\n{input}")) {
            return Some(text);
        }
    }
    for key in ["text", "question", "input", "query", "problem", "content"] {
        if let Some(text) = map
            .get(key)
            .and_then(Value::as_str)
            .and_then(|s| non_empty(s.into()))
        {
            return Some(text);
        }
    }
    None
}

/// The text a record is compared by, from `field` or a common dataset field.
pub fn record_text(value: &Value, field: Option<&str>) -> Option<String> {
    object_text(value, field)
}

fn validate_options(opts: &Options) -> io::Result<()> {
    if !opts.threshold.is_finite() || !(0.0..=1.0).contains(&opts.threshold) {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "threshold must be between 0 and 1",
        ));
    }
    Ok(())
}

fn scan_lines(
    buf: &TextBuf,
    opts: &Options,
    cancel: &CancelToken,
    progress: Option<&Progress>,
    base: u64,
    mut line_at: impl FnMut(u64, u64, u64, Option<Sketch>) -> io::Result<()>,
) -> io::Result<Option<ReadStats>> {
    let mut stats = ReadStats::default();
    let mut r = LineReader::new(buf);
    let mut line_no = 0u64;
    let mut seen = 0u32;
    let bom = buf.codec.bom_len as u64;
    loop {
        seen += 1;
        if seen.is_multiple_of(4096) {
            if cancel.is_cancelled() {
                return Ok(None);
            }
            if let Some(p) = progress {
                p.set_done(base + r.taken());
            }
        }
        let Some((off, line)) = r.next()? else {
            break;
        };
        line_no += 1;
        let mut sketch = None;
        if !line.trim_ascii().is_empty() {
            stats.records += 1;
            let decoded: String;
            let text = if buf.codec.unit() == 1 {
                std::str::from_utf8(line).ok()
            } else {
                decoded = buf.codec.decode_lossy(line);
                Some(decoded.as_str())
            };
            let Some(text) = text else {
                stats.bad += 1;
                let end = bom + r.taken();
                line_at(line_no, off, end, None)?;
                continue;
            };
            let value: Value = match serde_json::from_str(text) {
                Ok(v) => v,
                Err(_) => {
                    stats.bad += 1;
                    let end = bom + r.taken();
                    line_at(line_no, off, end, None)?;
                    continue;
                }
            };
            let Some(text) = record_text(&value, opts.field.as_deref()) else {
                stats.missing += 1;
                let end = bom + r.taken();
                line_at(line_no, off, end, None)?;
                continue;
            };
            sketch = match Sketch::new(&text) {
                Some(sketch) => {
                    stats.used += 1;
                    Some(sketch)
                }
                None => {
                    stats.missing += 1;
                    None
                }
            };
        }
        let end = bom + r.taken();
        line_at(line_no, off, end, sketch)?;
    }
    if let Some(p) = progress {
        p.set_done(base + r.taken());
    }
    Ok(Some(stats))
}

fn scan_file(
    buf: &TextBuf,
    opts: &Options,
    cancel: &CancelToken,
    progress: Option<&Progress>,
    base: u64,
    mut visit: impl FnMut(u64, u64, Sketch),
) -> io::Result<Option<ReadStats>> {
    scan_lines(buf, opts, cancel, progress, base, |line, at, _, sketch| {
        if let Some(sketch) = sketch {
            visit(line, at, sketch);
        }
        Ok(())
    })
}

/// Checks one file for records that repeat or nearly repeat an earlier record.
pub fn check_within(
    buf: &TextBuf,
    opts: &Options,
    cancel: &CancelToken,
    progress: Option<&Progress>,
) -> io::Result<Option<Report>> {
    validate_options(opts)?;
    if let Some(p) = progress {
        p.set_total(buf.len());
    }
    let mut index = Index::new();
    let mut findings = Vec::new();
    let mut capped = false;
    let mut skipped_findings = 0u64;
    let stats = {
        let mut visit = |line: u64, at: u64, sketch: Sketch| {
            if let Some((id, similarity)) = index.best(&sketch.sig, opts.threshold) {
                if findings.len() < FINDINGS_MAX {
                    let (right, right_at) = index.record(id);
                    findings.push(Finding {
                        left: line,
                        left_at: at,
                        right,
                        right_at,
                        similarity,
                    });
                } else {
                    capped = true;
                    skipped_findings += 1;
                }
            }
            index.insert(line, at, sketch.sig);
        };
        match scan_file(buf, opts, cancel, progress, 0, &mut visit)? {
            Some(s) => s,
            None => return Ok(None),
        }
    };
    Ok(Some(Report {
        scanned: stats,
        corpus: None,
        findings,
        capped,
        skipped_findings,
    }))
}

/// Checks `eval` for records that repeat or nearly repeat a record in `train`.
pub fn check_against(
    eval: &TextBuf,
    train: &TextBuf,
    opts: &Options,
    cancel: &CancelToken,
    progress: Option<&Progress>,
) -> io::Result<Option<Report>> {
    validate_options(opts)?;
    if let Some(p) = progress {
        p.set_total(train.len() + eval.len());
    }
    let mut index = Index::new();
    let Some(corpus) = scan_file(train, opts, cancel, progress, 0, |line, at, sketch| {
        index.insert(line, at, sketch.sig);
    })?
    else {
        return Ok(None);
    };
    let mut findings = Vec::new();
    let mut capped = false;
    let mut skipped_findings = 0u64;
    let scanned = {
        let mut visit = |line: u64, at: u64, sketch: Sketch| {
            if let Some((id, similarity)) = index.best(&sketch.sig, opts.threshold) {
                if findings.len() < FINDINGS_MAX {
                    let (right, right_at) = index.record(id);
                    findings.push(Finding {
                        left: line,
                        left_at: at,
                        right,
                        right_at,
                        similarity,
                    });
                } else {
                    capped = true;
                    skipped_findings += 1;
                }
            }
        };
        match scan_file(eval, opts, cancel, progress, train.len(), &mut visit)? {
            Some(s) => s,
            None => return Ok(None),
        }
    };
    Ok(Some(Report {
        scanned,
        corpus: Some(corpus),
        findings,
        capped,
        skipped_findings,
    }))
}

struct CleanRun {
    scanned: ReadStats,
    findings: Vec<Finding>,
    capped: bool,
    skipped_findings: u64,
    kept: u64,
    dropped: u64,
}

/// The index a cleaning run compares against, and whether a record it keeps joins that index.
struct CleanIndex {
    index: Index,
    insert_kept: bool,
}

impl CleanIndex {
    fn clean_file(
        &mut self,
        buf: &TextBuf,
        out: &mut dyn io::Write,
        opts: &Options,
        cancel: &CancelToken,
        progress: Option<&Progress>,
        base: u64,
    ) -> io::Result<Option<CleanRun>> {
        let bom = buf.codec.bom_len as u64;
        if bom > 0 {
            let head = buf
                .read(0..bom)
                .ok_or_else(|| io::Error::other("could not read the file"))?;
            out.write_all(&head)?;
        }
        let mut findings = Vec::new();
        let mut capped = false;
        let mut skipped_findings = 0u64;
        let mut kept = 0u64;
        let mut dropped = 0u64;
        let mut scratch = Vec::new();
        let stats = scan_lines(
            buf,
            opts,
            cancel,
            progress,
            base,
            |line, at, end, sketch| {
                if let Some(sketch) = sketch {
                    if let Some((id, similarity)) = self.index.best(&sketch.sig, opts.threshold) {
                        if findings.len() < FINDINGS_MAX {
                            let (right, right_at) = self.index.record(id);
                            findings.push(Finding {
                                left: line,
                                left_at: at,
                                right,
                                right_at,
                                similarity,
                            });
                        } else {
                            capped = true;
                            skipped_findings += 1;
                        }
                        dropped += 1;
                        return Ok(());
                    }
                    if self.insert_kept {
                        self.index.insert(line, at, sketch.sig);
                    }
                }
                let n = buf
                    .read_to(at..end, &mut scratch)
                    .ok_or_else(|| io::Error::other("could not read the file"))?;
                out.write_all(&scratch[..n])?;
                kept += 1;
                Ok(())
            },
        )?;
        let Some(scanned) = stats else {
            return Ok(None);
        };
        Ok(Some(CleanRun {
            scanned,
            findings,
            capped,
            skipped_findings,
            kept,
            dropped,
        }))
    }
}

/// Writes `buf` without the records that repeat or nearly repeat an earlier kept record; every
/// other line, including bad JSON and blank lines, is copied byte for byte.
pub fn clean_within(
    buf: &TextBuf,
    out: &mut dyn io::Write,
    opts: &Options,
    cancel: &CancelToken,
    progress: Option<&Progress>,
) -> io::Result<Option<Cleaned>> {
    validate_options(opts)?;
    if let Some(p) = progress {
        p.set_total(buf.len());
    }
    let mut index = CleanIndex {
        index: Index::new(),
        insert_kept: true,
    };
    let Some(run) = index.clean_file(buf, out, opts, cancel, progress, 0)? else {
        return Ok(None);
    };
    Ok(Some(Cleaned {
        report: Report {
            scanned: run.scanned,
            corpus: None,
            findings: run.findings,
            capped: run.capped,
            skipped_findings: run.skipped_findings,
        },
        kept: run.kept,
        dropped: run.dropped,
    }))
}

/// Writes `eval` without the records that also appear in `train`; every other line is copied byte
/// for byte.
pub fn clean_against(
    eval: &TextBuf,
    train: &TextBuf,
    out: &mut dyn io::Write,
    opts: &Options,
    cancel: &CancelToken,
    progress: Option<&Progress>,
) -> io::Result<Option<Cleaned>> {
    validate_options(opts)?;
    if let Some(p) = progress {
        p.set_total(train.len() + eval.len());
    }
    let mut index = CleanIndex {
        index: Index::new(),
        insert_kept: false,
    };
    let Some(corpus) = scan_file(train, opts, cancel, progress, 0, |line, at, sketch| {
        index.index.insert(line, at, sketch.sig);
    })?
    else {
        return Ok(None);
    };
    let Some(run) = index.clean_file(eval, out, opts, cancel, progress, train.len())? else {
        return Ok(None);
    };
    Ok(Some(Cleaned {
        report: Report {
            scanned: run.scanned,
            corpus: Some(corpus),
            findings: run.findings,
            capped: run.capped,
            skipped_findings: run.skipped_findings,
        },
        kept: run.kept,
        dropped: run.dropped,
    }))
}

/// Writes `train` without the records that appear in `eval`; every other line is copied byte for
/// byte. The evaluation file is the indexed side, so a large training file streams past in one
/// pass.
pub fn clean_train(
    eval: &TextBuf,
    train: &TextBuf,
    out: &mut dyn io::Write,
    opts: &Options,
    cancel: &CancelToken,
    progress: Option<&Progress>,
) -> io::Result<Option<Cleaned>> {
    validate_options(opts)?;
    if let Some(p) = progress {
        p.set_total(eval.len() + train.len());
    }
    let mut index = CleanIndex {
        index: Index::new(),
        insert_kept: false,
    };
    let Some(scanned) = scan_file(eval, opts, cancel, progress, 0, |line, at, sketch| {
        index.index.insert(line, at, sketch.sig);
    })?
    else {
        return Ok(None);
    };
    let Some(run) = index.clean_file(train, out, opts, cancel, progress, eval.len())? else {
        return Ok(None);
    };
    let findings = run
        .findings
        .into_iter()
        .map(|f| Finding {
            left: f.right,
            left_at: f.right_at,
            right: f.left,
            right_at: f.left_at,
            similarity: f.similarity,
        })
        .collect();
    Ok(Some(Cleaned {
        report: Report {
            scanned,
            corpus: Some(run.scanned),
            findings,
            capped: run.capped,
            skipped_findings: run.skipped_findings,
        },
        kept: run.kept,
        dropped: run.dropped,
    }))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::encoding::Codec;
    use crate::file::{OpenMode, Source};
    use std::io::Write;
    use std::sync::Arc;

    fn buf(data: &[u8]) -> (tempfile::NamedTempFile, TextBuf) {
        let mut f = tempfile::NamedTempFile::new().unwrap();
        f.write_all(data).unwrap();
        f.flush().unwrap();
        let src = Arc::new(Source::open(f.path(), OpenMode::Auto).unwrap());
        let idx = crate::index::build_blocking(&src, Codec::utf8());
        let mut t = TextBuf::new(src, idx, Codec::utf8());
        t.blocking = true;
        (f, t)
    }

    fn report(text: &str, opts: &Options) -> Report {
        let (_f, t) = buf(text.as_bytes());
        check_within(&t, opts, &CancelToken::new(), None)
            .unwrap()
            .unwrap()
    }

    #[test]
    fn repeated_and_near_records_are_paired_with_their_first() {
        let text = concat!(
            "{\"text\":\"The capital of France is Paris, a city on the Seine.\"}\n",
            "{\"text\":\"  the CAPITAL of France is Paris a city on the Seine \"}\n",
            "{\"text\":\"The capital of France is Paris, a city on the Seine river.\"}\n",
            "{\"text\":\"Bananas are yellow tropical fruits rich in potassium.\"}\n",
        );
        let r = report(text, &Options::default());
        assert_eq!(r.scanned.records, 4);
        assert_eq!(r.scanned.used, 4);
        assert_eq!(r.findings.len(), 2);
        assert_eq!((r.findings[0].left, r.findings[0].right), (2, 1));
        assert_eq!(r.findings[0].similarity, 1.0);
        assert_eq!((r.findings[1].left, r.findings[1].right), (3, 1));
        assert!(r.findings[1].similarity >= 0.8);
        let strict = Options {
            threshold: 0.95,
            ..Options::default()
        };
        let r = report(text, &strict);
        assert_eq!(r.findings.len(), 1);
        assert_eq!(r.findings[0].left, 2);
    }

    #[test]
    fn a_named_field_picks_what_is_compared() {
        let text = concat!(
            "{\"question\":\"What is 2+2?\",\"answer\":\"4\"}\n",
            "{\"question\":\"What is 2+3?\",\"answer\":\"4\"}\n",
            "{\"question\":\"What is 2+2?\",\"answer\":\"four\"}\n",
        );
        let opts = Options {
            field: Some("question".into()),
            threshold: 0.95,
        };
        let r = report(text, &opts);
        assert_eq!(r.findings.len(), 1);
        assert_eq!((r.findings[0].left, r.findings[0].right), (3, 1));
        assert_eq!(r.findings[0].similarity, 1.0);
    }

    #[test]
    fn chat_messages_are_read_when_no_field_is_named() {
        let text = concat!(
            "{\"messages\":[{\"role\":\"user\",\"content\":\"Explain gravity in one sentence.\"},",
            "{\"role\":\"assistant\",\"content\":\"Mass attracts mass.\"}]}\n",
            "{\"messages\":[{\"role\":\"user\",\"content\":\"Explain gravity in one sentence.\"},",
            "{\"role\":\"assistant\",\"content\":\"Mass attracts mass.\"}]}\n",
        );
        let r = report(text, &Options::default());
        assert_eq!(r.scanned.used, 2);
        assert_eq!(r.findings.len(), 1);
        assert_eq!((r.findings[0].left, r.findings[0].right), (2, 1));
        assert_eq!(r.findings[0].similarity, 1.0);
    }

    #[test]
    fn leakage_against_a_corpus_names_both_lines() {
        let train = concat!(
            "{\"text\":\"Explain the water cycle in detail.\"}\n",
            "{\"text\":\"Unrelated training example about baking bread.\"}\n",
        );
        let eval = concat!(
            "{\"text\":\"Explain the water cycle in detail.\"}\n",
            "{\"text\":\"What is the capital of Japan?\"}\n",
            "not json\n",
        );
        let (_ft, train_buf) = buf(train.as_bytes());
        let (_fe, eval_buf) = buf(eval.as_bytes());
        let r = check_against(
            &eval_buf,
            &train_buf,
            &Options::default(),
            &CancelToken::new(),
            None,
        )
        .unwrap()
        .unwrap();
        assert_eq!(r.corpus.as_ref().unwrap().records, 2);
        assert_eq!(r.corpus.as_ref().unwrap().used, 2);
        assert_eq!(r.scanned.records, 3);
        assert_eq!(r.scanned.used, 2);
        assert_eq!(r.scanned.bad, 1);
        assert_eq!(r.findings.len(), 1);
        assert_eq!((r.findings[0].left, r.findings[0].right), (1, 1));
        assert_eq!(r.findings[0].right_at, 0);
    }

    #[test]
    fn offsets_follow_physical_lines_and_broken_records_are_counted() {
        let text = concat!(
            "{\"text\":\"same phrase for testing\"}\n",
            "\n",
            "{\"text\":\"same phrase for testing\"}\n",
            "{\"id\":1}\n",
            "42\n",
            "{bad\n",
        );
        let r = report(text, &Options::default());
        assert_eq!(r.scanned.records, 5);
        assert_eq!(r.scanned.used, 2);
        assert_eq!(r.scanned.missing, 2);
        assert_eq!(r.scanned.bad, 1);
        assert_eq!(r.findings.len(), 1);
        assert_eq!((r.findings[0].left, r.findings[0].right), (3, 1));
        assert_eq!(r.findings[0].right_at, 0);
        assert!(r.findings[0].left_at > r.findings[0].right_at);
    }

    #[test]
    fn bad_threshold_and_cancel_are_refused() {
        let (_f, t) = buf(b"{\"text\":\"hello\"}\n");
        let bad = Options {
            threshold: 1.5,
            ..Options::default()
        };
        assert!(check_within(&t, &bad, &CancelToken::new(), None).is_err());
        assert!(clean_within(&t, &mut Vec::new(), &bad, &CancelToken::new(), None).is_err());
        let (_e, e) = buf(b"{\"text\":\"hello\"}\n");
        assert!(clean_train(&e, &t, &mut Vec::new(), &bad, &CancelToken::new(), None).is_err());
        let cancel = CancelToken::new();
        cancel.cancel();
        let (_g, t) = buf(&b"{\"text\":\"x\"}\n".repeat(5000));
        assert!(check_within(&t, &Options::default(), &cancel, None)
            .unwrap()
            .is_none());
        assert!(
            clean_within(&t, &mut Vec::new(), &Options::default(), &cancel, None)
                .unwrap()
                .is_none()
        );
        assert!(
            clean_train(&e, &t, &mut Vec::new(), &Options::default(), &cancel, None)
                .unwrap()
                .is_none()
        );
    }

    #[test]
    fn cleaning_keeps_the_first_record_and_copies_every_other_line() {
        let text = concat!(
            "{\"text\":\"The capital of France is Paris, a city on the Seine.\"}\r\n",
            "\n",
            "{\"text\":\"  the CAPITAL of France is Paris a city on the Seine \"}\r\n",
            "not json\r\n",
            "{\"text\":\"Bananas are yellow tropical fruits rich in potassium.\"}\r\n",
        );
        let (_f, t) = buf(text.as_bytes());
        let mut out = Vec::new();
        let c = clean_within(&t, &mut out, &Options::default(), &CancelToken::new(), None)
            .unwrap()
            .unwrap();
        assert_eq!(c.report.scanned.records, 4);
        assert_eq!(c.report.scanned.used, 3);
        assert_eq!(c.report.scanned.bad, 1);
        assert_eq!(c.report.findings.len(), 1);
        assert_eq!(
            (c.report.findings[0].left, c.report.findings[0].right),
            (3, 1)
        );
        assert_eq!(c.dropped, 1);
        assert_eq!(c.kept, 4);
        let want = concat!(
            "{\"text\":\"The capital of France is Paris, a city on the Seine.\"}\r\n",
            "\n",
            "not json\r\n",
            "{\"text\":\"Bananas are yellow tropical fruits rich in potassium.\"}\r\n",
        );
        assert_eq!(String::from_utf8(out).unwrap(), want);
    }

    #[test]
    fn cleaning_against_a_corpus_drops_only_the_leaked_record() {
        let train = concat!(
            "{\"text\":\"Explain the water cycle in detail.\"}\n",
            "{\"text\":\"Unrelated training example about baking bread.\"}\n",
        );
        let eval = concat!(
            "{\"id\":1,\"text\":\"Explain the water cycle in detail.\"}\n",
            "not json\n",
            "{\"id\":2,\"text\":\"What is the capital of Japan?\"}\n",
        );
        let (_ft, train_buf) = buf(train.as_bytes());
        let (_fe, eval_buf) = buf(eval.as_bytes());
        let mut out = Vec::new();
        let c = clean_against(
            &eval_buf,
            &train_buf,
            &mut out,
            &Options::default(),
            &CancelToken::new(),
            None,
        )
        .unwrap()
        .unwrap();
        assert_eq!(c.report.corpus.as_ref().unwrap().used, 2);
        assert_eq!(c.report.findings.len(), 1);
        assert_eq!(
            (c.report.findings[0].left, c.report.findings[0].right),
            (1, 1)
        );
        assert_eq!(c.dropped, 1);
        assert_eq!(c.kept, 2);
        assert_eq!(
            String::from_utf8(out).unwrap(),
            concat!(
                "not json\n",
                "{\"id\":2,\"text\":\"What is the capital of Japan?\"}\n",
            )
        );
    }

    #[test]
    fn cleaning_a_training_corpus_drops_the_records_the_eval_file_holds() {
        let eval = concat!(
            "{\"id\":1,\"text\":\"Explain the water cycle in detail.\"}\n",
            "{\"id\":2,\"text\":\"What is the capital of Japan?\"}\n",
        );
        let train = concat!(
            "{\"text\":\"Explain the water cycle in detail.\"}\r\n",
            "not json\r\n",
            "{\"text\":\"Unrelated training example about baking bread.\"}\r\n",
            "{\"text\":\"What is the capital of Japan?\"}\r\n",
        );
        let (_fe, eval_buf) = buf(eval.as_bytes());
        let (_ft, train_buf) = buf(train.as_bytes());
        let mut out = Vec::new();
        let c = clean_train(
            &eval_buf,
            &train_buf,
            &mut out,
            &Options::default(),
            &CancelToken::new(),
            None,
        )
        .unwrap()
        .unwrap();
        assert_eq!(c.report.scanned.records, 2);
        assert_eq!(c.report.scanned.used, 2);
        assert_eq!(c.report.scanned.missing, 0);
        assert_eq!(c.report.scanned.bad, 0);
        let corpus = c.report.corpus.as_ref().unwrap();
        assert_eq!(corpus.records, 4);
        assert_eq!(corpus.used, 3);
        assert_eq!(corpus.missing, 0);
        assert_eq!(corpus.bad, 1);
        assert_eq!(c.report.findings.len(), 2);
        assert_eq!(
            (c.report.findings[0].left, c.report.findings[0].right),
            (1, 1)
        );
        assert_eq!(c.report.findings[0].left_at, 0);
        assert_eq!(c.report.findings[0].right_at, 0);
        assert_eq!(c.report.findings[0].similarity, 1.0);
        assert_eq!(
            (c.report.findings[1].left, c.report.findings[1].right),
            (2, 4)
        );
        assert!(c.report.findings[1].left_at < c.report.findings[1].right_at);
        assert!(!c.report.capped);
        assert_eq!(c.dropped, 2);
        assert_eq!(c.kept, 2);
        let want = concat!(
            "not json\r\n",
            "{\"text\":\"Unrelated training example about baking bread.\"}\r\n",
        );
        assert_eq!(String::from_utf8(out).unwrap(), want);
    }

    fn chain() -> (String, String, String) {
        let base: Vec<String> = (0..120).map(|i| format!("w{i}")).collect();
        let make = |repl: &[(usize, &str)]| {
            let mut words = base.clone();
            for &(i, word) in repl {
                words[i] = word.to_string();
            }
            words.join(" ")
        };
        let b = [(10, "b10"), (11, "b11"), (12, "b12")];
        let c = [
            (10, "b10"),
            (11, "b11"),
            (12, "b12"),
            (80, "c80"),
            (81, "c81"),
            (82, "c82"),
        ];
        (make(&[]), make(&b), make(&c))
    }

    #[test]
    fn cleaning_compares_a_record_with_the_kept_one_and_not_the_dropped_one() {
        let (a, b, c) = chain();
        let text = format!("{{\"text\":\"{a}\"}}\n{{\"text\":\"{b}\"}}\n{{\"text\":\"{c}\"}}\n");
        let (_f, t) = buf(text.as_bytes());
        let check = check_within(&t, &Options::default(), &CancelToken::new(), None)
            .unwrap()
            .unwrap();
        assert_eq!(check.findings.len(), 2);
        assert_eq!((check.findings[1].left, check.findings[1].right), (3, 2));
        let mut out = Vec::new();
        let cleaned = clean_within(&t, &mut out, &Options::default(), &CancelToken::new(), None)
            .unwrap()
            .unwrap();
        assert_eq!(cleaned.report.findings.len(), 1);
        assert_eq!(
            (
                cleaned.report.findings[0].left,
                cleaned.report.findings[0].right
            ),
            (2, 1)
        );
        assert_eq!(cleaned.kept, 2);
        assert_eq!(cleaned.dropped, 1);
        let want = format!("{{\"text\":\"{a}\"}}\n{{\"text\":\"{c}\"}}\n");
        assert_eq!(String::from_utf8(out).unwrap(), want);
    }
}
