//! The audit: one row for every file it was pointed at, saying what opening it turned up. A search
//! answers "where does this pattern appear". An audit answers the question a folder of data files
//! is really asked, which is "which of these files can I not trust", and it has to answer it about
//! every file rather than about the ones that matched. The scope is either an index on disk or a
//! list of entries a caller already holds, and both roads run over the same rows, so a window that
//! audits the files it is showing reports exactly what the terminal reports about them. An audit
//! and a search read the same index and measure each file with the same [`probe`], so they cannot
//! disagree about what a changed or a binary file was; what differs is only what they do with a
//! file that opened. A command and a GUI workflow are meant to read this one model rather than each
//! keep their own answer to the question, so the row and the status words below are the whole
//! contract.

use std::collections::{BTreeMap, HashMap, HashSet};
use std::io;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Arc;

use serde::Serialize;

use crate::chat_check;
use crate::csv;
use crate::csv_check;
use crate::encoding;
use crate::file::{display_path, OpenMode, Source};
use crate::index::LineIndex;
use crate::jobs::{CancelToken, Progress};
use crate::json_check;
use crate::json_fields::{self, Fields};
use crate::limits::Skips;
use crate::repair::{self, FileState, ReconAsk};
use crate::report::{Report as SharedReport, Row as ReportRow, Status};
use crate::text::TextBuf;

use super::manifest::{Entry, Manifest};
use super::search::{probe, Turn};
use super::{default_jobs, MAX_JOBS};

/// What looking at one file came to. The row carries the most severe answer it found, because an
/// audit is read from the top for the files that need a person: a file that could not be opened,
/// or is gone at all, says more than one that opened and had a problem, and either says more than
/// one that is merely stale. Where a file would have counted twice, the details still hold both.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum AuditStatus {
    /// Opened, and the checker for its format named nothing.
    Ok,
    /// Opened, and the checker for its format counted something.
    Findings,
    /// Opened and clean, but no longer the file the index described.
    Changed,
    /// The name the index holds has no file behind it.
    Missing,
    /// There is something there and it would not be read: a permission, or a name that chases its
    /// own tail. The row keeps what the folder answered in `error`.
    Unreadable,
    /// Not looked at, because the run stopped at `max` or the file is over the byte cap.
    Skipped,
    /// The bytes are not text, so no text checker has anything to say about them.
    SkippedBinary,
}

impl AuditStatus {
    /// The word the terminal and the JSON both print. There is no default arm: a new status is a
    /// compile error here rather than a row that silently reports as `ok`.
    pub fn word(self) -> &'static str {
        use AuditStatus::*;
        match self {
            Ok => "ok",
            Findings => "findings",
            Changed => "changed",
            Missing => "missing",
            Unreadable => "unreadable",
            Skipped => "skipped",
            SkippedBinary => "skipped_binary",
        }
    }
}

/// How many rows fell in each status. Read off the rows, and never stored apart from them.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize)]
pub struct AuditCounts {
    pub ok: u64,
    pub findings: u64,
    pub changed: u64,
    pub missing: u64,
    pub unreadable: u64,
    pub skipped: u64,
    pub skipped_binary: u64,
}

impl AuditCounts {
    fn add(&mut self, status: AuditStatus) {
        use AuditStatus::*;
        let n = match status {
            Ok => &mut self.ok,
            Findings => &mut self.findings,
            Changed => &mut self.changed,
            Missing => &mut self.missing,
            Unreadable => &mut self.unreadable,
            Skipped => &mut self.skipped,
            SkippedBinary => &mut self.skipped_binary,
        };
        *n += 1;
    }
}

/// One record a repair ledger still disagrees with, kept in the run as data rather than only in
/// the row's prose so a script reading the export does not have to parse the sentence.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct LedgerMismatch {
    /// The record's key, as the correction spelled it.
    pub key: String,
    /// The field the two sides say differently.
    pub field: String,
    /// What the file holds there.
    pub says: String,
    /// What the newest round left there.
    pub meant: String,
}

/// What the repair ledgers a run was given said about one file they named. The counts are the
/// ledger's own; the two drift counts are what deciding whether the file still stands needs, and
/// `drift` is the sample the engine checked rather than every drifting record.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct LedgerCheck {
    /// How many rounds wrote to this file.
    pub rounds: u64,
    /// How many entries those rounds held about it.
    pub entries: u64,
    /// How many distinct records those entries spoke about.
    pub records: u64,
    /// How many field changes those entries recorded.
    pub changes: u64,
    /// Records the file says differently from what the newest round left.
    pub says_otherwise: u64,
    /// Records the rounds wrote that the file does not hold at all.
    pub not_in_file: u64,
    /// The drifting records the engine sampled, with the value each side holds.
    pub drift: Vec<LedgerMismatch>,
    /// The file says what the oldest round found instead: the campaign looks undone.
    pub undone: bool,
}

/// One file of the folder, as the audit saw it.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct AuditRow {
    /// The path the index names, relative to the root the manifest was built from.
    pub path: String,
    pub status: AuditStatus,
    /// What the checker counted, which can be more than `details` is allowed to show.
    pub findings: u64,
    /// What was found, most frequent kind first up to `limit`. A file no checker covers shows
    /// nothing here, which is the report saying it did not look rather than that all is well.
    pub details: Vec<String>,
    /// The line the first finding sits on, counted from one. A clean or unread file has none, and
    /// the window uses it to open a row at the problem rather than at the top of the file.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub first_line: Option<u64>,
    /// What the folder answered, kept in its own words for the rows where nothing was read.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub size: Option<u64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub mtime_ns: Option<u64>,
    /// What the repair ledgers said, when the audit was given any and they named this file. A
    /// clean file still carries the ledger counts so a clean answer is distinguishable from a file
    /// no ledger ever spoke of.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub ledger: Option<LedgerCheck>,
}

/// A baseline JSON corpus read once before an audit starts. Every worker compares its JSON files
/// with the same census, so the reference is read once per run rather than once per file.
pub struct ShapeReference {
    pub path: PathBuf,
    pub fields: Fields,
}

/// Reads the JSON records of a reference file, compressed or not, into a census the audit can
/// compare other files against. A file that holds no JSON records is refused rather than treated as
/// an empty shape, because every field of every audited file would then read as added.
pub fn read_shape_reference(path: &Path, cancel: &CancelToken) -> Result<ShapeReference, String> {
    let unpacked = match crate::decompress::detect(path) {
        Some(kind) => {
            let temp = crate::decompress::unpack(path, kind, cancel, &Progress::default())
                .map_err(|e| format!("{}: {e}", display_path(path)))?
                .ok_or_else(|| "cancelled".to_string())?;
            Some(temp)
        }
        None => None,
    };
    let source_path = unpacked.as_deref().unwrap_or(path);
    let read = (|| -> Result<Fields, String> {
        let src = Source::open(source_path, OpenMode::Auto)
            .map_err(|e| format!("{}: {e}", display_path(path)))?;
        let n = src.len().min(1 << 20);
        let sample = src
            .read(0..n)
            .map_err(|e| format!("{}: {e}", display_path(path)))?;
        let det = encoding::detect(&sample, n == src.len());
        if det.looks_binary {
            return Err(format!("{}: not text", display_path(path)));
        }
        let len = src.len();
        let mut buf = TextBuf::new(Arc::new(src), LineIndex::new(len), det.codec);
        buf.blocking = true;
        let fields = json_fields::field_stats(&buf, cancel, None)
            .map_err(|e| format!("{}: {e}", display_path(path)))?
            .ok_or_else(|| "cancelled".to_string())?;
        if fields.records == 0 {
            return Err(format!("{}: no JSON records", display_path(path)));
        }
        Ok(fields)
    })();
    if let Some(temp) = unpacked {
        let _ = std::fs::remove_file(temp);
    }
    read.map(|fields| ShapeReference {
        path: path.to_path_buf(),
        fields,
    })
}

/// How much an audit may do.
pub struct AuditOpts<'a> {
    pub cancel: &'a CancelToken,
    /// Told once for every file the audit answered for, so a caller with a bar to draw can watch it
    /// fill. A terminal prints as it goes and passes `None`.
    pub progress: Option<&'a Progress>,
    /// The most detail lines one row may carry.
    pub limit: usize,
    pub jobs: usize,
    /// How many files to open. Everything past the cut is still a row, marked `skipped`, so the
    /// counts add up to the whole index rather than to the part that was read.
    pub max: u64,
    /// Bytes a file may be and still be taken in. A longer one is `skipped` with the cap named.
    pub max_file: Option<u64>,
    /// Also count the fields JSON records do not agree on: missing, mixed kinds and close names.
    pub schema: bool,
    /// Also compare the shape of each JSON file against this reference corpus.
    pub shape: Option<&'a ShapeReference>,
    /// Read each JSON Lines record as a chat conversation instead of as arbitrary JSON.
    pub chat: bool,
}

impl<'a> AuditOpts<'a> {
    /// An audit that stops when told to, opens what the defaults allow and shows a handful of
    /// lines per file.
    pub fn new(cancel: &'a CancelToken) -> Self {
        AuditOpts {
            cancel,
            progress: None,
            limit: super::DEFAULT_LIMIT,
            jobs: default_jobs(),
            max: super::DEFAULT_MAX_FILES,
            max_file: None,
            schema: false,
            shape: None,
            chat: false,
        }
    }
}

/// What an audit came back with.
#[derive(Clone, Debug)]
pub struct AuditRun {
    pub root: PathBuf,
    pub rows: Vec<AuditRow>,
    pub counts: AuditCounts,
    /// Some file had more to say than `limit` lines, so its `findings` outnumbers its `details`.
    pub over_limit: bool,
    /// The index named more files than `max`, so the tail of it was never opened.
    pub truncated: bool,
    /// The index this audit read was itself capped: the walk that wrote it stopped at N files on
    /// `--max`, so the files past N were never named and so never opened. `truncated` is about this
    /// run's own limit; a capped index is about the run that made it, and the manifest alone says so.
    pub index_capped: Option<u64>,
    /// The token was seen before the walk finished. `rows` is what was read by then, and nothing
    /// is claimed about the rest.
    pub cancelled: bool,
    /// The repair ledgers the run checked files against, in the order they were given. Empty when
    /// the audit only ran the format checkers.
    pub ledgers: Vec<PathBuf>,
    /// Whether JSON schema drift was counted in each file's verdict.
    pub schema: bool,
    /// The corpus JSON shapes were compared against, when one was given.
    pub shape: Option<PathBuf>,
    /// Whether JSON Lines were read as chat conversations.
    pub chat: bool,
    /// Records or lines a checker left out because its own limit was reached, each under its stage.
    pub skips: Skips,
}

/// The extensions an audit has a checker for. A file outside this list is reported against the
/// checks that ran and not against the checks that did not, so a caller can say which is which.
pub fn checked_formats() -> &'static [&'static str] {
    &["csv", "tsv", "psv", "json", "jsonl", "ndjson"]
}

/// The audit in the shared report model: one row per file the audit opened, with the file's real
/// readable path and the audit's own words, plus a cancelled row for files the run never reached.
/// A skipped or missing file is never counted as done. Both the window and the command line build
/// their exported reports from this one answer.
pub fn audit_report(run: &AuditRun, scope: &str, named: Option<u64>) -> SharedReport {
    let mut report = SharedReport::new("verilume", env!("CARGO_PKG_VERSION"), crate::report::now());
    report.notice(format!("scope: {scope}"));
    report.notice(format!("workspace root: {}", display_path(&run.root)));
    report.notice(format!("checked formats: {}", checked_formats().join(", ")));
    if run.schema {
        report.notice("JSON schema findings were counted".to_string());
    }
    if let Some(shape) = &run.shape {
        report.notice(format!(
            "JSON shapes checked against: {}",
            display_path(shape)
        ));
    }
    if run.chat {
        report.notice("JSON Lines checked as chat records".to_string());
    }
    if !run.ledgers.is_empty() {
        let names = run
            .ledgers
            .iter()
            .map(|p| display_path(p))
            .collect::<Vec<String>>()
            .join(", ");
        report.notice(format!("checked against repair ledgers: {names}"));
    }
    let left = named.map(|n| n.saturating_sub(run.rows.len() as u64));
    if let Some(n) = left.filter(|&n| n > 0) {
        report.notice(format!("{n} files this scope names were not opened."));
    }
    if run.over_limit {
        report.notice(format!(
            "some file had more than {} findings, so its count outruns its details",
            super::DEFAULT_LIMIT
        ));
    }
    if run.truncated {
        report.notice("the index named more files than the audit opened".to_string());
    }
    if let Some(n) = run.index_capped {
        report.notice(format!(
            "the index stopped at a --max of {n}, so the paths past it were never named"
        ));
    }
    if run.cancelled {
        report.notice("the audit stopped before it finished".to_string());
    }
    if let Some(n) = run.skips.notice() {
        report.notice(n);
    }
    report.add_skips(&run.skips);
    for r in &run.rows {
        let status = match r.status {
            AuditStatus::Ok => Status::Ok,
            AuditStatus::Findings | AuditStatus::Changed => Status::Findings,
            AuditStatus::Missing | AuditStatus::Unreadable => Status::Refused,
            AuditStatus::Skipped | AuditStatus::SkippedBinary => Status::Cancelled,
        };
        let mut parts: Vec<String> = Vec::new();
        if r.findings > 0 {
            parts.push(format!("{} findings", r.findings));
        }
        if let Some(line) = r.first_line {
            parts.push(format!("line {line}"));
        }
        if let Some(e) = &r.error {
            parts.push(e.clone());
        }
        if !r.details.is_empty() {
            parts.push(r.details.join("; "));
        }
        if parts.is_empty() {
            parts.push(r.status.word().to_string());
        }
        report.push(ReportRow::new(
            display_path(&run.root.join(&r.path)),
            status,
            parts.join("; "),
        ));
    }
    if run.cancelled || left.is_some_and(|n| n > 0) {
        let reason = match (run.cancelled, left) {
            (true, Some(n)) if n > 0 => {
                format!("the audit stopped before it finished; {n} files were not opened")
            }
            (true, _) => "the audit stopped before it finished".to_string(),
            (false, Some(n)) => format!("{n} files this scope names were not opened"),
            (false, _) => String::new(),
        };
        report.push(ReportRow::new(
            display_path(&run.root),
            Status::Cancelled,
            reason,
        ));
    }
    report
}

/// The checker a file's name points at. This is the whole of the format decision: the audit reads
/// the paths the index holds, so a table inside a folder of logs is a table without anyone saying
/// so, and a file with no name to go by is left to the checks nobody wrote for it.
enum Format {
    Table(u8),
    Json,
    JsonLines,
    None,
}

impl Format {
    fn of(path: &str) -> Format {
        let name = path.rsplit('/').next().unwrap_or(path);
        let ext = name
            .rsplit_once('.')
            .map(|(_, e)| e.to_ascii_lowercase())
            .unwrap_or_default();
        match ext.as_str() {
            "csv" => Format::Table(b','),
            "tsv" => Format::Table(b'\t'),
            "psv" => Format::Table(b'|'),
            "json" => Format::Json,
            "jsonl" | "ndjson" => Format::JsonLines,
            _ => Format::None,
        }
    }
}

/// What the checkers saw in one file: how much, and the lines the report is allowed to show.
struct Report {
    findings: u64,
    details: Vec<String>,
    /// The line the first complaint sits on, counted from one, when the checker gave positions.
    first_line: Option<u64>,
    /// The details were cut at the limit.
    over: bool,
    /// What a checker or field counter left out over its own limit.
    skips: Skips,
}

/// The one-based line a byte offset falls on. A checker reports positions inside the same buffer
/// the file was read into, so this is the position a person sees in an editor.
fn line_at(text: &TextBuf, at: u64) -> u64 {
    text.line_of(at).0 + 1
}

/// What reading an index yields: the root it names, the entries it lists, and the two reasons the
/// list may not be the folder - the token was seen mid-read (`stopped`), or the walk that wrote the
/// index stopped at `--max` (`capped`).
struct IndexRead {
    root: PathBuf,
    entries: Vec<Entry>,
    stopped: bool,
    capped: Option<u64>,
}

/// Reads the index at `index` into entries, with the root it names and whether the walk stopped on
/// the cancel token before the index was empty.
fn read_index(index: &Path, opts: &AuditOpts) -> io::Result<IndexRead> {
    let mut manifest = Manifest::open(index)?;
    let named = manifest.root();
    let root = std::fs::canonicalize(&named).unwrap_or(named);
    let mut entries: Vec<Entry> = Vec::new();
    let mut stopped = false;
    while let Some(entry) = manifest.next_entry()? {
        if opts.cancel.is_cancelled() {
            stopped = true;
            break;
        }
        entries.push(entry);
    }
    Ok(IndexRead {
        root,
        entries,
        stopped,
        capped: manifest.capped(),
    })
}

/// Audits every file the index at `index` names, in index order, with at most `jobs` workers.
pub fn audit_disk(index: &Path, opts: &AuditOpts) -> io::Result<AuditRun> {
    let read = read_index(index, opts)?;
    let mut run = audit_entries(&read.root, &read.entries, opts);
    // The read gave up before the index was empty, which no row can tell from the inside.
    run.cancelled |= read.stopped;
    run.index_capped = read.capped;
    Ok(run)
}

/// Audits every file the index names and checks the files a repair campaign's ledgers name against
/// the newest round each ledger holds. The ledger engine is the one `ledger --files` asks, so a
/// drift finding in the window means the same thing as the same finding in a terminal; nothing is
/// written, and a file whose rounds are undone is reported as such rather than as a fresh edit.
pub fn audit_disk_with_ledgers(
    index: &Path,
    opts: &AuditOpts,
    ledgers: &[PathBuf],
) -> Result<AuditRun, String> {
    let drift = drift_index(ledgers)?;
    let read = read_index(index, opts).map_err(|e| e.to_string())?;
    let mut run = audit_entries_with(&read.root, &read.entries, opts, drift.as_ref());
    run.cancelled |= read.stopped;
    run.index_capped = read.capped;
    Ok(run)
}

/// The same ledger-aware audit over entries a caller already holds, without writing an index just
/// to read it back.
pub fn audit_entries_with_ledgers(
    root: &Path,
    entries: &[Entry],
    opts: &AuditOpts,
    ledgers: &[PathBuf],
) -> Result<AuditRun, String> {
    let drift = drift_index(ledgers)?;
    Ok(audit_entries_with(root, entries, opts, drift.as_ref()))
}

/// Audits the files these entries name, in the order they are given, with no index read at all. A
/// window that already holds its rows hands them over here rather than writing an index just to
/// read it back: the list a person chose is the scope, and the same [`probe`], the same checkers
/// and the same status words answer for it as for [`audit_disk`], so a count in a window and a
/// count in a terminal cannot drift apart. The entry keeps the stamp the index was built with,
/// which is what a `changed` row is measured against; a caller that hands over a freshly stat'd
/// file gets `ok` where it meant "not compared", and says so in its own words.
pub fn audit_entries(root: &Path, entries: &[Entry], opts: &AuditOpts) -> AuditRun {
    audit_entries_with(root, entries, opts, None)
}

fn audit_entries_with(
    root: &Path,
    entries: &[Entry],
    opts: &AuditOpts,
    drift: Option<&DriftIndex>,
) -> AuditRun {
    let root_buf = std::fs::canonicalize(root).unwrap_or_else(|_| root.to_path_buf());
    let root = root_buf.as_path();
    let look = (entries.len() as u64).min(opts.max) as usize;
    let ledger_paths = drift.map(|d| d.ledgers.clone()).unwrap_or_default();
    let shape_path = opts.shape.map(|s| s.path.clone());
    let workers = opts.jobs.clamp(1, MAX_JOBS).min(look.max(1));
    let next = Arc::new(AtomicUsize::new(0));
    let mut slots: Vec<Option<AuditRow>> = entries.iter().map(|_| None).collect();
    let mut skip_slots: Vec<Option<Skips>> = entries.iter().map(|_| None).collect();
    let mut over_limit = false;
    std::thread::scope(|scope| {
        let mut handles = Vec::with_capacity(workers);
        for _ in 0..workers {
            let (entries, root, opts, next) = (entries, root, opts, next.clone());
            handles.push(scope.spawn(move || {
                let mut mine = Vec::new();
                loop {
                    let at = next.fetch_add(1, Ordering::Relaxed);
                    if at >= look || opts.cancel.is_cancelled() {
                        break;
                    }
                    let Some(looked) = audit_entry(root, &entries[at], opts, drift) else {
                        break;
                    };
                    // Said per file the audit finished looking at, which is what a bar is for.
                    // A run cut short keeps fewer rows than this counts, because the assembly
                    // stops at the first hole the workers left.
                    if let Some(p) = opts.progress {
                        p.add(1);
                    }
                    mine.push((at, looked));
                }
                mine
            }));
        }
        for handle in handles {
            for (at, looked) in handle
                .join()
                .unwrap_or_else(|p| std::panic::resume_unwind(p))
            {
                over_limit |= looked.over;
                skip_slots[at] = Some(looked.skips);
                slots[at] = Some(looked.row);
            }
        }
    });
    let mut rows = Vec::with_capacity(entries.len());
    let mut counts = AuditCounts::default();
    let mut skips = Skips::new();
    for (at, entry) in entries.iter().enumerate() {
        if at >= look {
            // Past the cut the file was never opened, so nothing about it is known: not its size,
            // and certainly not whether it is clean.
            let row = AuditRow {
                path: entry.path.clone(),
                status: AuditStatus::Skipped,
                findings: 0,
                details: Vec::new(),
                first_line: None,
                error: None,
                size: None,
                mtime_ns: None,
                ledger: None,
            };
            counts.add(row.status);
            rows.push(row);
            continue;
        }
        let Some(row) = slots[at].take() else {
            // A worker gave up before this one, which is the only way a slot stays empty.
            return AuditRun {
                root: root.to_path_buf(),
                rows,
                counts,
                over_limit,
                truncated: look < entries.len(),
                index_capped: None,
                cancelled: true,
                ledgers: ledger_paths,
                schema: opts.schema,
                shape: shape_path,
                chat: opts.chat,
                skips,
            };
        };
        if let Some(s) = skip_slots[at].take() {
            skips.extend(&s);
        }
        counts.add(row.status);
        rows.push(row);
    }
    AuditRun {
        truncated: look < entries.len(),
        index_capped: None,
        cancelled: false,
        over_limit,
        root: root.to_path_buf(),
        rows,
        counts,
        ledgers: ledger_paths,
        schema: opts.schema,
        shape: shape_path,
        chat: opts.chat,
        skips,
    }
}

/// A row and the one flag about it that the run needs and the row has no place for: whether its
/// details were cut.
struct Looked {
    row: AuditRow,
    over: bool,
    skips: Skips,
}

/// One file, opened and looked at. `None` only when the token was seen part way through reading
/// it, which is the caller's cue to stop rather than a finding about the file.
fn audit_entry(
    root: &Path,
    entry: &Entry,
    opts: &AuditOpts,
    drift: Option<&DriftIndex>,
) -> Option<Looked> {
    let p = probe(root, entry, opts.max_file);
    let mut row = AuditRow {
        path: entry.path.clone(),
        status: AuditStatus::Ok,
        findings: 0,
        details: Vec::new(),
        first_line: None,
        error: None,
        size: p.now.map(|s| s.size),
        mtime_ns: p.now.and_then(|s| s.mtime_ns),
        ledger: None,
    };
    let mut over = false;
    let mut skips = Skips::new();
    let turn = match p.turn {
        Turn::Missing => AuditStatus::Missing,
        Turn::Unreadable(why) => {
            row.error = Some(why);
            AuditStatus::Unreadable
        }
        Turn::TooLarge => {
            row.error = opts.max_file.map(|max| format!("larger than {max} bytes"));
            AuditStatus::Skipped
        }
        Turn::Binary => AuditStatus::SkippedBinary,
        Turn::Text(text) => match inspect(&text, &entry.path, opts) {
            Err(e) => {
                row.error = Some(format!("{}: {e}", entry.path));
                AuditStatus::Unreadable
            }
            Ok(Some(seen)) => {
                row.findings = seen.findings;
                row.details = seen.details;
                row.first_line = seen.first_line;
                over = seen.over;
                skips = seen.skips;
                if seen.findings > 0 {
                    AuditStatus::Findings
                } else if p.changed {
                    AuditStatus::Changed
                } else {
                    AuditStatus::Ok
                }
            }
            Ok(None) => return None,
        },
    };
    row.status = turn;
    if let Some(index) = drift {
        if matches!(
            row.status,
            AuditStatus::Ok | AuditStatus::Changed | AuditStatus::Findings
        ) {
            let full = root.join(&entry.path);
            match index.find(&full) {
                Some(state) if index.check(state, opts, &mut row) => over = true,
                Some(_) => {}
                None => {}
            }
        }
    }
    Some(Looked { row, over, skips })
}

/// The ledgers of one campaign, folded once and indexed by where each records file can be found.
struct DriftIndex {
    key: Vec<String>,
    ledgers: Vec<PathBuf>,
    files: Vec<FileState>,
    by_path: HashMap<String, usize>,
}

/// Reads the ledgers once per run and maps every file they name, by the spelling the ledger used,
/// the resolved target, and the real path of each, so a manifest row finds its state whatever way
/// the two roads spelled the same file.
fn drift_index(ledgers: &[PathBuf]) -> Result<Option<DriftIndex>, String> {
    if ledgers.is_empty() {
        return Ok(None);
    }
    let campaign = repair::campaign_state(ledgers)?;
    let mut by_path = HashMap::new();
    for (i, state) in campaign.files.iter().enumerate() {
        insert_path(&mut by_path, &state.file, i);
        if let Some(target) = repair::campaign_target(&state.file, ledgers) {
            insert_path(&mut by_path, &target, i);
        }
    }
    Ok(Some(DriftIndex {
        key: campaign.key,
        ledgers: ledgers.to_vec(),
        files: campaign.files,
        by_path,
    }))
}

fn path_key(p: &Path) -> String {
    let joined = if p.is_absolute() {
        p.to_path_buf()
    } else {
        std::env::current_dir()
            .map(|cwd| cwd.join(p))
            .unwrap_or_else(|_| p.to_path_buf())
    };
    let shown = display_path(&joined);
    if cfg!(windows) {
        shown.replace('/', "\\").to_ascii_lowercase()
    } else {
        shown
    }
}

fn insert_path(map: &mut HashMap<String, usize>, path: &Path, at: usize) {
    map.entry(path_key(path)).or_insert(at);
    if let Ok(real) = std::fs::canonicalize(path) {
        map.entry(path_key(&real)).or_insert(at);
    }
}

impl DriftIndex {
    fn find(&self, path: &Path) -> Option<&FileState> {
        let at = self.by_path.get(&path_key(path)).copied().or_else(|| {
            std::fs::canonicalize(path)
                .ok()
                .and_then(|real| self.by_path.get(&path_key(&real)).copied())
        })?;
        self.files.get(at)
    }

    /// Asks one file the campaign's question and folds what came back into its audit row. Returns
    /// whether the row's details were cut at the limit. The question is the same `reconcile_file`
    /// call the terminal runs, with no patch folder, so nothing can be written here.
    fn check(&self, state: &FileState, opts: &AuditOpts, row: &mut AuditRow) -> bool {
        let ask = ReconAsk {
            ledgers: &self.ledgers,
            key: &self.key,
            into: None,
            force: false,
            merge: false,
            every: false,
        };
        let mut used = HashSet::new();
        let found = repair::reconcile_file(state, &ask, &mut used);
        let Some(check) = &found.check else {
            if let Some(why) = &found.refused {
                row.status = AuditStatus::Unreadable;
                if row.error.is_none() {
                    row.error = Some(why.clone());
                } else {
                    row.details.insert(0, format!("ledger drift: {why}"));
                }
            }
            return false;
        };
        let says = check.wrong.len() as u64;
        let absent = check.absent.len() as u64;
        let total = says + absent;
        row.ledger = Some(LedgerCheck {
            rounds: state.rounds,
            entries: state.entries,
            records: state.records,
            changes: state.changes,
            says_otherwise: says,
            not_in_file: absent,
            drift: check
                .drifted
                .iter()
                .map(|d| LedgerMismatch {
                    key: d.key.clone(),
                    field: d.field.clone(),
                    says: d.says.clone(),
                    meant: d.meant.clone(),
                })
                .collect(),
            undone: found.undone,
        });
        if total == 0 {
            return false;
        }
        let limit = opts.limit.max(1);
        let mut added: Vec<String> = Vec::new();
        added.push(drift_summary(says, absent, found.undone));
        let mut cut = false;
        for d in &check.drifted {
            if added.len() < limit {
                added.push(format!(
                    "says otherwise: {} {}: {}, not {}",
                    d.key, d.field, d.says, d.meant
                ));
            } else {
                cut = true;
            }
        }
        for f in &check.absent {
            if added.len() < limit {
                added.push(format!("not in the file: {}", f.key_json));
            } else {
                cut = true;
                break;
            }
        }
        let mut details = added;
        details.append(&mut row.details);
        if details.len() > limit {
            details.truncate(limit);
            cut = true;
        }
        row.details = details;
        row.findings += total;
        row.status = AuditStatus::Findings;
        cut
    }
}

/// The one-line summary of a ledger check, worded as the command line words it: how many records
/// still disagree, how many the file no longer holds, and whether the file looks undone.
fn drift_summary(says: u64, absent: u64, undone: bool) -> String {
    let mut parts: Vec<String> = Vec::new();
    if says > 0 {
        parts.push(counted(
            says,
            "record says otherwise",
            "records say otherwise",
        ));
    }
    if absent == 1 {
        parts.push("1 not in the file".to_string());
    } else if absent > 1 {
        parts.push(format!("{absent} not in the file"));
    }
    let mut text = format!("ledger drift: {}", parts.join(", "));
    if undone {
        text.push_str("; it says what the rounds found there, which is what an undo leaves");
    }
    text
}

/// Runs whatever the format has for the file.
fn inspect(text: &TextBuf, path: &str, opts: &AuditOpts) -> io::Result<Option<Report>> {
    match Format::of(path) {
        Format::Table(preferred) => table(text, preferred, opts),
        Format::Json => json(text, opts, false),
        Format::JsonLines => json(text, opts, true),
        Format::None => Ok(Some(Report {
            findings: 0,
            details: Vec::new(),
            first_line: None,
            over: false,
            skips: Skips::new(),
        })),
    }
}

/// The kinds a table check names, in the order the report shows them, each with both numbers.
const TABLE_KINDS: [(&str, &str); 6] = [
    (
        "record with the wrong field count",
        "records with the wrong field count",
    ),
    ("stray quote", "stray quotes"),
    ("unclosed quote", "unclosed quotes"),
    ("control character", "control characters"),
    ("value that is not a number", "values that are not a number"),
    (
        "record too long to look into",
        "records too long to look into",
    ),
];

fn kind_of(kind: csv_check::Kind) -> usize {
    use csv_check::Kind::*;
    match kind {
        Fields { .. } => 0,
        StrayQuote { .. } => 1,
        Unclosed { .. } => 2,
        Control { .. } => 3,
        NotNumber { .. } => 4,
        Huge => 5,
    }
}

/// Counts what a table's records are wrong about. The problems are tallied rather than kept: a
/// folder of broken exports is a folder of a million problems, and a row shows a handful of lines.
fn table(text: &TextBuf, preferred: u8, opts: &AuditOpts) -> io::Result<Option<Report>> {
    let bom = text.codec.bom_len as u64;
    let Some(sample) = text.read(bom..(bom + 64 * 1024).min(text.len())) else {
        let why = "the bytes could not be read";
        return Err(io::Error::other(why));
    };
    let whole = bom + sample.len() as u64 == text.len();
    let guess = csv::detect_table(&text.codec, &sample, whole, preferred, bom);
    let mut tally = [0u64; TABLE_KINDS.len()];
    let mut found = 0u64;
    let mut first_at: Option<u64> = None;
    let Some(checked) = csv_check::check(
        text,
        guess.dialect,
        guess.header,
        &[],
        opts.cancel,
        None,
        |p| {
            found += 1;
            if first_at.is_none() {
                first_at = Some(p.start);
            }
            tally[kind_of(p.kind)] += 1;
        },
    )?
    else {
        return Ok(None);
    };
    let mut details: Vec<(u64, usize)> = tally
        .iter()
        .enumerate()
        .filter(|(_, n)| **n > 0)
        .map(|(kind, n)| (*n, kind))
        .collect();
    // The most common mistake first, and the kind breaking the tie so two runs say the same thing.
    details.sort_by(|a, b| b.0.cmp(&a.0).then(a.1.cmp(&b.1)));
    let over = details.len() > opts.limit;
    details.truncate(opts.limit.max(1));
    let mut lines: Vec<String> = details
        .iter()
        .map(|(n, kind)| counted(*n, TABLE_KINDS[*kind].0, TABLE_KINDS[*kind].1))
        .collect();
    if checked.capped {
        lines.push(format!(
            "the first {} problems only",
            csv_check::PROBLEMS_MAX
        ));
    }
    Ok(Some(Report {
        findings: found,
        details: lines,
        first_line: first_at.map(|at| line_at(text, at)),
        over,
        skips: checked.skips(),
    }))
}

/// "{n} {one}", or "{n} {many}" for everything but the lone case.
fn counted(n: u64, one: &str, many: &str) -> String {
    if n == 1 {
        format!("{n} {one}")
    } else {
        format!("{n} {many}")
    }
}

/// Counts what a JSON document or a JSON Lines file is wrong about, by message: the same message
/// twice is the same mistake in two places, and one line saying so is worth more than two.
fn json(text: &TextBuf, opts: &AuditOpts, lines: bool) -> io::Result<Option<Report>> {
    let mut tally: BTreeMap<String, u64> = BTreeMap::new();
    let mut found = 0u64;
    let mut first_at: Option<u64> = None;
    let mut skips = Skips::new();
    let as_chat = lines && opts.chat;
    let capped = if as_chat {
        let mut note = |p: &chat_check::ChatProblem| {
            found += 1;
            if first_at.is_none() {
                first_at = Some(p.at);
            }
            *tally.entry(p.message.clone()).or_insert(0) += 1;
        };
        match chat_check::check_lines(text, opts.cancel, None, &mut note)? {
            Some(checked) => {
                skips.extend(&checked.skips());
                checked.capped
            }
            None => return Ok(None),
        }
    } else if lines {
        // A lines check names each problem as it goes, so every one of them is counted even where
        // the checker itself stops keeping the list.
        let mut note = |p: &json_check::JsonProblem| {
            found += 1;
            if first_at.is_none() {
                first_at = Some(p.at);
            }
            *tally.entry(p.message.clone()).or_insert(0) += 1;
        };
        match json_check::check_lines(text, opts.cancel, None, &mut note)? {
            Some(checked) => {
                skips.extend(&checked.skips());
                checked.capped
            }
            None => return Ok(None),
        }
    } else {
        let checked = match json_check::check_document(text, opts.cancel, None) {
            Some(checked) => checked,
            None => return Ok(None),
        };
        first_at = checked.problems.first().map(|p| p.at);
        // A document check hands its problems back at the end instead, and holds no more than its
        // own cap, which the details say out loud rather than letting the count read as total.
        for p in &checked.problems {
            found += 1;
            *tally.entry(p.message.clone()).or_insert(0) += 1;
        }
        skips.extend(&checked.skips());
        checked.capped
    };
    let mut ranked: Vec<(u64, &String)> = tally.iter().map(|(m, n)| (*n, m)).collect();
    ranked.sort_by(|a, b| b.0.cmp(&a.0).then(a.1.cmp(b.1)));
    let mut details: Vec<String> = ranked
        .iter()
        .map(|(n, message)| {
            if *n == 1 {
                (*message).clone()
            } else {
                format!("{n} of: {message}")
            }
        })
        .collect();
    let mut extra_findings = 0u64;
    if opts.schema || opts.shape.is_some() {
        match json_fields::field_stats(text, opts.cancel, None) {
            Ok(Some(fields)) => {
                skips.extend(&fields.skips());
                if opts.schema {
                    let d = fields.drift();
                    extra_findings += d.findings() as u64;
                    details.extend(schema_lines(&d, fields.records));
                }
                if let Some(shape) = opts.shape {
                    if fields.records == 0 {
                        extra_findings += 1;
                        details.push("shape: no JSON records to compare".to_string());
                    } else {
                        let d = shape.fields.shape_diff(&fields);
                        extra_findings += d.findings() as u64;
                        details.extend(shape_lines(&d));
                    }
                }
            }
            Ok(None) => return Ok(None),
            Err(e) => {
                extra_findings += 1;
                details.push(format!("JSON fields: {e}"));
            }
        }
    }
    let max = opts.limit.max(1);
    let over = details.len() > max;
    details.truncate(max);
    if capped {
        let cap = if as_chat {
            chat_check::PROBLEMS_MAX
        } else {
            json_check::PROBLEMS_MAX
        };
        details.push(format!("the first {cap} problems only"));
    }
    Ok(Some(Report {
        findings: found + extra_findings,
        details,
        first_line: first_at.map(|at| line_at(text, at)),
        over,
        skips,
    }))
}

/// The schema drift of a corpus as detail lines, each naming its kind before the field, so a row
/// says which question a finding answered as well as which field failed it.
fn schema_lines(d: &json_fields::Drift, records: u64) -> Vec<String> {
    let mut lines = Vec::new();
    for (path, seen) in &d.missing {
        lines.push(format!(
            "schema: not in every record: {path} ({seen} of {records})"
        ));
    }
    for (path, types) in &d.mixed {
        lines.push(format!(
            "schema: more than one kind of value: {path} ({types})"
        ));
    }
    for (a, b, edits) in &d.clashes {
        lines.push(format!(
            "schema: names that read as each other misspelled: {a}, {b} ({edits} edits)"
        ));
    }
    lines
}

/// The ways a corpus differs from the reference shape as detail lines. The reference is the first
/// side, so a field only it held was dropped and a field only this file holds was added.
fn shape_lines(d: &json_fields::ShapeDiff) -> Vec<String> {
    let mut lines = Vec::new();
    for (path, (seen, records)) in &d.dropped {
        lines.push(format!(
            "shape: only in the reference: {path} ({seen} of {records})"
        ));
    }
    for (path, (seen, records)) in &d.added {
        lines.push(format!(
            "shape: only in this file: {path} ({seen} of {records})"
        ));
    }
    for (path, was, now) in &d.kinds {
        lines.push(format!("shape: kind changed: {path}: {was} -> {now}"));
    }
    for (path, x, y) in &d.optional {
        lines.push(format!(
            "shape: held by every record on one side only: {path}: {} of {}, {} of {}",
            x.0, x.1, y.0, y.1
        ));
    }
    lines
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::workspace::{write_index, IndexOpts};
    use std::fs;
    use std::path::Path;

    fn put(root: &Path, rel: &str, bytes: &[u8]) {
        let at = root.join(rel);
        if let Some(dir) = at.parent() {
            fs::create_dir_all(dir).unwrap();
        }
        fs::write(at, bytes).unwrap();
    }

    /// Indexes `folder` into `at`, outside the folder so that the index never names itself.
    fn index(folder: &Path, at: &Path) {
        let cancel = CancelToken::new();
        let opts = IndexOpts {
            names: &[],
            except: &[],
            hidden: false,
            max_files: None,
            cancel: &cancel,
        };
        write_index(folder, at, &opts).unwrap();
    }

    fn opts(cancel: &CancelToken, max: u64) -> AuditOpts<'_> {
        AuditOpts {
            cancel,
            progress: None,
            limit: 8,
            jobs: 2,
            max,
            max_file: None,
            schema: false,
            shape: None,
            chat: false,
        }
    }

    fn row<'a>(run: &'a AuditRun, path: &str) -> &'a AuditRow {
        match run.rows.iter().find(|r| r.path == path) {
            Some(r) => r,
            None => {
                let names: Vec<&str> = run.rows.iter().map(|r| r.path.as_str()).collect();
                panic!("no row for {path}, only {names:?}");
            }
        }
    }

    /// The whole point of the model: one row per file, each carrying the one status that matters,
    /// and counts that add up to the rows rather than to the files that were easy to read.
    #[test]
    fn rows_carry_status_and_counts() {
        let dir = tempfile::tempdir().unwrap();
        let folder = dir.path().join("folder");
        let at = dir.path().join("idx.jsonl");
        put(&folder, "good.csv", b"a,b\n1,2\n");
        put(&folder, "bad.csv", b"a,b\n1,\"2\"x\n");
        put(&folder, "unclosed.csv", b"a,b\n\"1,2\n3,4\n");
        put(&folder, "grid.tsv", b"x\ty\n1\t2\n");
        put(&folder, "blob.bin", b"a,b\nc,d\0\0\x01");
        put(&folder, "gone.csv", b"a,b\n1,2\n");
        put(&folder, "plain.txt", b"nothing to check here\n");
        put(&folder, "stale.csv", b"a,b\n1,2\n");
        put(&folder, "both.csv", b"a,b\n1,2\n");
        index(&folder, &at);
        fs::remove_file(folder.join("gone.csv")).unwrap();
        put(&folder, "stale.csv", b"a,b,c\n1,2,3\n4,5,6\n");
        put(&folder, "both.csv", b"a,b\n1,\"2\"x\n");

        let cancel = CancelToken::new();
        let run = audit_disk(&at, &opts(&cancel, 100)).unwrap();
        assert_eq!(run.rows.len(), 9);
        assert_eq!(row(&run, "good.csv").status, AuditStatus::Ok);
        assert_eq!(row(&run, "grid.tsv").status, AuditStatus::Ok);
        assert_eq!(row(&run, "plain.txt").status, AuditStatus::Ok);
        assert_eq!(row(&run, "blob.bin").status, AuditStatus::SkippedBinary);
        assert_eq!(row(&run, "gone.csv").status, AuditStatus::Missing);
        assert_eq!(row(&run, "stale.csv").status, AuditStatus::Changed);

        let bad = row(&run, "bad.csv");
        assert_eq!(bad.status, AuditStatus::Findings);
        assert!(bad.findings >= 1, "the stray quote was not counted");
        assert!(
            bad.details.iter().any(|d| d.contains("stray quote")),
            "{:?}",
            bad.details
        );
        // Every line leads with the count it stands for, which is what lets a table column hold it.
        assert!(
            bad.details
                .iter()
                .all(|d| d.chars().next().is_some_and(|c| c.is_ascii_digit())),
            "{:?}",
            bad.details
        );
        // A quoted field that runs to the end of the file is a real complaint even where the
        // checker's own first answer is that the record came up short.
        let open = row(&run, "unclosed.csv");
        assert_eq!(open.status, AuditStatus::Findings);
        assert!(
            open.details.iter().any(|d| d.contains("field count")),
            "{:?}",
            open.details
        );
        assert!(row(&run, "good.csv").details.is_empty());
        assert!(row(&run, "gone.csv").size.is_none());
        assert_eq!(row(&run, "stale.csv").size, Some(18));

        // A file both changed and wrong is reported as wrong first: the finding is what sends a
        // person to open it, and the change is secondary. Proves the Findings/Changed precedence.
        let both = row(&run, "both.csv");
        assert_eq!(both.status, AuditStatus::Findings);
        assert!(both.details.iter().any(|d| d.contains("stray quote")));

        let total = run.counts.ok
            + run.counts.findings
            + run.counts.changed
            + run.counts.missing
            + run.counts.unreadable
            + run.counts.skipped
            + run.counts.skipped_binary;
        assert_eq!(total, run.rows.len() as u64);
        assert_eq!(run.counts.ok, 3);
        assert_eq!(run.counts.findings, 3);
        assert_eq!(run.counts.skipped_binary, 1);
        assert_eq!(run.counts.missing, 1);
        assert_eq!(run.counts.changed, 1);
        assert!(!run.cancelled && !run.truncated);
    }

    /// A name that is there and cannot be read is a different answer from a name that is gone, and
    /// the row has to carry what the folder actually said, because "permission denied" and "no such
    /// file" send a person to different places.
    #[test]
    #[cfg(unix)]
    fn an_unreadable_name_keeps_what_the_folder_said() {
        let dir = tempfile::tempdir().unwrap();
        let folder = dir.path().join("folder");
        let at = dir.path().join("idx.jsonl");
        put(&folder, "loop.csv", b"a,b\n1,2\n");
        index(&folder, &at);
        // A pair of links chasing each other: the name exists and the metadata call cannot settle
        // it, which no amount of permission fiddling would show as reliably on a root runner.
        fs::remove_file(folder.join("loop.csv")).unwrap();
        std::os::unix::fs::symlink("loop2.csv", folder.join("loop.csv")).unwrap();
        std::os::unix::fs::symlink("loop.csv", folder.join("loop2.csv")).unwrap();

        let cancel = CancelToken::new();
        let run = audit_disk(&at, &opts(&cancel, 100)).unwrap();
        let looped = row(&run, "loop.csv");
        assert_eq!(looped.status, AuditStatus::Unreadable);
        assert_eq!(looped.findings, 0);
        assert!(looped.details.is_empty());
        let why = looped.error.as_deref().unwrap_or_default();
        assert!(why.contains("loop.csv"), "{why}");
        assert!(!why.is_empty());
    }

    /// The cut is a fact about the report, not a licence to guess: files past `max` are rows saying
    /// nothing was done, and the counts still cover the index the whole way through.
    #[test]
    fn rows_stop_at_max() {
        let dir = tempfile::tempdir().unwrap();
        let folder = dir.path().join("folder");
        let at = dir.path().join("idx.jsonl");
        for n in 0..5 {
            put(&folder, &format!("f{n}.csv"), b"a,b\n1,2\n");
        }
        index(&folder, &at);

        let cancel = CancelToken::new();
        let run = audit_disk(&at, &opts(&cancel, 2)).unwrap();
        assert_eq!(run.rows.len(), 5);
        assert_eq!(run.counts.ok, 2);
        assert_eq!(run.counts.skipped, 3);
        assert!(run.truncated);
        assert_eq!(row(&run, "f2.csv").status, AuditStatus::Skipped);
        assert_eq!(row(&run, "f4.csv").status, AuditStatus::Skipped);
        // An unopened file is not reported as if it had been measured.
        assert_eq!(row(&run, "f4.csv").size, None);
        assert_eq!(row(&run, "f4.csv").mtime_ns, None);
        assert!(row(&run, "f0.csv").size.is_some());
    }

    /// Stopping is not the same as finding nothing: a cancelled run says it was cancelled and
    /// invents no rows for the files it never got to.
    #[test]
    fn cancel_leaves_no_invented_rows() {
        let dir = tempfile::tempdir().unwrap();
        let folder = dir.path().join("folder");
        let at = dir.path().join("idx.jsonl");
        for n in 0..6 {
            put(&folder, &format!("f{n}.csv"), b"a,b\n1,2\n");
        }
        index(&folder, &at);

        let cancel = CancelToken::new();
        cancel.cancel();
        let run = audit_disk(&at, &opts(&cancel, 100)).unwrap();
        assert!(run.cancelled);
        assert!(run.rows.is_empty(), "{:?}", run.rows);
        assert_eq!(run.counts, AuditCounts::default());
        // The same index with the same options and no token says the opposite, which is the only
        // thing that makes the assertion above about cancelling rather than about reading.
        let open = CancelToken::new();
        let done = audit_disk(&at, &opts(&open, 100)).unwrap();
        assert!(!done.cancelled);
        assert_eq!(done.rows.len(), 6);
        assert_eq!(done.counts.ok, 6);
    }

    /// The bar a caller draws is filled by this count, so it has to be the files the audit really
    /// answered for: none when nothing was opened, all of them when the run was left alone.
    #[test]
    fn progress_counts_the_files_answered() {
        let dir = tempfile::tempdir().unwrap();
        let folder = dir.path().join("folder");
        let at = dir.path().join("idx.jsonl");
        for n in 0..24 {
            put(&folder, &format!("f{n}.csv"), b"a,b\n1,2\n");
        }
        index(&folder, &at);

        let cancel = CancelToken::new();
        let p = Progress::new(24);
        let read = AuditOpts {
            progress: Some(&p),
            ..opts(&cancel, 100)
        };
        let run = audit_disk(&at, &read).unwrap();
        assert_eq!(p.done(), 24);
        assert_eq!(p.done(), run.rows.len() as u64);

        // Pre-cancelling proves the empty end of the range: nothing was looked at, so nothing is
        // claimed for it. The middle of the range belongs to the window, where the cut lands while
        // files are still being read.
        let cut = CancelToken::new();
        cut.cancel();
        let quiet = Progress::new(24);
        let stop = audit_disk(
            &at,
            &AuditOpts {
                progress: Some(&quiet),
                ..opts(&cut, 100)
            },
        )
        .unwrap();
        assert_eq!(quiet.done(), 0);
        assert!(stop.cancelled && stop.rows.is_empty(), "{stop:?}");
    }

    /// The dispatcher is the part a caller cannot see, so it is named here: a table by any of three
    /// extensions, a document, and one record per line, each reporting against its own checker.
    #[test]
    fn each_format_is_checked_by_the_engine_that_knows_it() {
        let dir = tempfile::tempdir().unwrap();
        let folder = dir.path().join("folder");
        let at = dir.path().join("idx.jsonl");
        put(&folder, "rows.jsonl", b"{\"a\":1}\n{\"a\":2\n");
        put(&folder, "doc.json", b"{\"a\": [1, 2}\n");
        put(&folder, "pipe.psv", b"a|b|c\n1|2|3|4\n");
        index(&folder, &at);

        let cancel = CancelToken::new();
        let run = audit_disk(&at, &opts(&cancel, 100)).unwrap();
        for name in ["rows.jsonl", "doc.json"] {
            let r = row(&run, name);
            assert_eq!(r.status, AuditStatus::Findings, "{name}: {:?}", r.details);
            assert!(!r.details.is_empty(), "{name} said nothing");
        }
        // A pipe-separated table is a table: read as commas both rows are a single field each and
        // nothing is wrong with either, so the finding below only exists if the pipe was honoured.
        let psv = row(&run, "pipe.psv");
        assert_eq!(psv.status, AuditStatus::Findings, "{:?}", psv.details);
        assert!(psv.details.iter().any(|d| d.contains("field count")));
        assert!(checked_formats().contains(&"psv"));
    }

    /// `--chat` asks the JSON Lines checker to read each record as a conversation: a record that
    /// parses as JSON but holds no dialogue is a finding, an unknown role is a finding, a valid
    /// conversation passes, and a JSON document is left to the document checker.
    #[test]
    fn chat_option_checks_json_lines_as_conversations() {
        let dir = tempfile::tempdir().unwrap();
        let folder = dir.path().join("folder");
        let at = dir.path().join("idx.jsonl");
        put(
            &folder,
            "good.jsonl",
            b"{\"messages\":[{\"role\":\"user\",\"content\":\"hi\"},\
              {\"role\":\"assistant\",\"content\":\"hello\"}]}\n",
        );
        put(
            &folder,
            "bad.jsonl",
            b"{\"a\":1}\n{\"messages\":[{\"role\":\"wizard\",\"content\":\"x\"},\
              {\"role\":\"user\",\"content\":\"q\"},\
              {\"role\":\"assistant\",\"content\":\"a\"}]}\n",
        );
        put(
            &folder,
            "broken.jsonl",
            b"{\"messages\":[{\"role\":\"user\",\"content\":\"q\"},\
              {\"role\":\"assistant\",\"content\":\"a\"}]}\n{\"a\":1}\n",
        );
        put(&folder, "doc.json", b"{\"a\":1}\n");
        index(&folder, &at);

        let cancel = CancelToken::new();
        let plain = audit_disk(&at, &opts(&cancel, 100)).unwrap();
        assert!(!plain.chat);
        assert_eq!(row(&plain, "bad.jsonl").status, AuditStatus::Ok);

        let chat = audit_disk(
            &at,
            &AuditOpts {
                chat: true,
                ..opts(&cancel, 100)
            },
        )
        .unwrap();
        assert!(chat.chat);
        assert!(audit_report(&chat, "workspace", None)
            .notices
            .iter()
            .any(|n| n == "JSON Lines checked as chat records"));
        assert_eq!(row(&chat, "good.jsonl").status, AuditStatus::Ok);
        assert_eq!(row(&chat, "doc.json").status, AuditStatus::Ok);

        let bad = row(&chat, "bad.jsonl");
        assert_eq!(bad.status, AuditStatus::Findings, "{:?}", bad.details);
        assert_eq!(bad.findings, 2, "{:?}", bad.details);
        assert_eq!(bad.first_line, Some(1));
        assert!(
            bad.details.iter().any(|d| d.contains("no messages")),
            "{:?}",
            bad.details
        );
        assert!(
            bad.details.iter().any(|d| d.contains("unknown role")),
            "{:?}",
            bad.details
        );

        let broken = row(&chat, "broken.jsonl");
        assert_eq!(broken.status, AuditStatus::Findings, "{:?}", broken.details);
        assert_eq!(broken.findings, 1, "{:?}", broken.details);
        assert_eq!(broken.first_line, Some(2));
    }

    /// A finding keeps the line it sits on, because a window that opens a file at its top for a
    /// fault on line forty thousand has only half answered where the fault is.
    #[test]
    fn a_finding_names_the_line_it_sits_on() {
        let dir = tempfile::tempdir().unwrap();
        let folder = dir.path().join("folder");
        let at = dir.path().join("idx.jsonl");
        put(&folder, "three.csv", b"a,b\n1,2\n3,4,5\n");
        put(&folder, "lines.jsonl", b"{\"a\":1}\n{\"a\":\n");
        put(&folder, "doc.json", b"{\"a\": [1, 2}\n");
        put(&folder, "good.csv", b"a,b\n1,2\n");
        index(&folder, &at);

        let cancel = CancelToken::new();
        let run = audit_disk(&at, &opts(&cancel, 100)).unwrap();
        assert_eq!(row(&run, "three.csv").first_line, Some(3));
        assert_eq!(row(&run, "lines.jsonl").first_line, Some(2));
        assert_eq!(row(&run, "doc.json").first_line, Some(1));
        assert_eq!(row(&run, "good.csv").first_line, None);
    }

    /// When a file has more kinds of problem than the report will show, the row keeps the whole
    /// count and says the details were cut, so a person knows to widen the limit rather than trust
    /// the single line as the full story.
    #[test]
    fn details_stop_at_the_limit_and_say_so() {
        let dir = tempfile::tempdir().unwrap();
        let folder = dir.path().join("folder");
        let at = dir.path().join("idx.jsonl");
        // Two distinct kinds: a record with the wrong field count and an unclosed quote.
        put(&folder, "two.csv", b"a,b\nc,d\ne,f,g\nh,\"open\n");
        index(&folder, &at);

        let cancel = CancelToken::new();
        let mut tight = opts(&cancel, 100);
        tight.limit = 1;
        let run = audit_disk(&at, &tight).unwrap();
        let two = row(&run, "two.csv");
        assert_eq!(two.status, AuditStatus::Findings);
        assert_eq!(two.findings, 2, "the count must survive the cut");
        assert_eq!(two.details.len(), 1, "{:?}", two.details);
        assert!(run.over_limit, "the cut was not recorded on the run");
    }

    fn entries(at: &Path) -> Vec<Entry> {
        let mut manifest = Manifest::open(at).unwrap();
        let mut held = Vec::new();
        while let Some(entry) = manifest.next_entry().unwrap() {
            held.push(entry);
        }
        held
    }

    /// The two scopes are one judgement. A window hands over the rows it is showing instead of
    /// writing an index just to read it back, so every file in that list has to answer exactly as
    /// the terminal answers about it; if it did not, the window would be offering a second opinion
    /// rather than the same audit over fewer files.
    #[test]
    fn a_handed_list_of_entries_answers_like_the_same_index() {
        let dir = tempfile::tempdir().unwrap();
        let folder = dir.path().join("folder");
        let at = dir.path().join("idx.jsonl");
        put(&folder, "good.csv", b"a,b\n1,2\n");
        put(&folder, "bad.csv", b"a,b\n1,\"2\"x\n");
        put(&folder, "gone.csv", b"a,b\n1,2\n");
        put(&folder, "stale.csv", b"a,b\n1,2\n");
        put(&folder, "blob.bin", b"a,b\nc,d\0\0\x01");
        put(&folder, "quiet.csv", b"a,b\n1,23\n");
        index(&folder, &at);
        fs::remove_file(folder.join("gone.csv")).unwrap();
        put(&folder, "stale.csv", b"a,b,c\n1,2,3\n");
        // Same length, so only the stamp the entry carries can tell that this file moved.
        put(&folder, "quiet.csv", b"a,b\n9,87\n");

        let whole = CancelToken::new();
        let from_index = audit_disk(&at, &opts(&whole, 100)).unwrap();
        let held = entries(&at);
        assert_eq!(held.len(), 6);
        let cancel = CancelToken::new();
        let handed = audit_entries(&from_index.root, &held, &opts(&cancel, 100));
        assert_eq!(handed.rows.len(), from_index.rows.len());
        for (a, b) in handed.rows.iter().zip(&from_index.rows) {
            assert_eq!(a.path, b.path);
            assert_eq!(a.status, b.status, "{}", a.path);
            assert_eq!(a.findings, b.findings, "{}", a.path);
            assert_eq!(a.details, b.details, "{}", a.path);
            assert_eq!(a.error, b.error, "{}", a.path);
        }
        assert_eq!(handed.counts, from_index.counts);
        assert_eq!(handed.root, from_index.root);
        assert!(!handed.cancelled && !handed.truncated && !handed.over_limit);
        // A subset holds to the subset and to the order it was given, which is the choice a person
        // made rather than the order the walk happened to return.
        let pick = |name: &str| held.iter().find(|e| e.path == name).unwrap().clone();
        let some = vec![pick("quiet.csv"), pick("bad.csv")];
        let part = audit_entries(&from_index.root, &some, &opts(&cancel, 100));
        let names: Vec<&str> = part.rows.iter().map(|r| r.path.as_str()).collect();
        assert_eq!(names, ["quiet.csv", "bad.csv"]);
        assert_eq!(
            part.rows[0].status,
            AuditStatus::Changed,
            "the entry's stamp was not what it was measured against"
        );
        assert_eq!(
            part.counts.changed, 1,
            "the stamp the entry carried was not used"
        );
        assert_eq!(part.counts.findings, 1);
        assert_eq!(part.counts.ok, 0, "{:?}", part.rows);
        assert!(!part.truncated && !part.cancelled);
    }

    /// A ledger round line for the fixtures: one field changed from `before` to `after` on the
    /// record keyed by `id`. Written with `json!` so a temp path never needs hand escaping.
    fn ledger_round(path: &Path, rows: &[(&Path, u64, &str, &str)]) {
        let mut out = String::new();
        for (i, (file, key, before, after)) in rows.iter().enumerate() {
            let line = serde_json::json!({
                "at": 100 + i as u64,
                "file": file.to_string_lossy(),
                "line": key,
                "key": {"id": key},
                "changes": [{
                    "field": "q",
                    "before": before,
                    "after": after,
                    "added": false,
                }],
            });
            out.push_str(&line.to_string());
            out.push('\n');
        }
        fs::write(path, out).unwrap();
    }

    /// The ledger check runs through the same question `ledger --files` asks, reports drift as a
    /// finding without writing a byte, and tells an edited file from one whose campaign was undone.
    #[test]
    fn ledger_drift_is_reported_without_touching_files() {
        let dir = tempfile::tempdir().unwrap();
        let folder = dir.path().join("folder");
        let at = dir.path().join("idx.jsonl");
        put(&folder, "clean.jsonl", b"{\"id\":1,\"q\":\"new\"}\n");
        put(&folder, "drifted.jsonl", b"{\"id\":1,\"q\":\"HACKED\"}\n");
        put(&folder, "undone.jsonl", b"{\"id\":1,\"q\":\"old\"}\n");
        index(&folder, &at);
        let ledger = dir.path().join("campaign.jsonl");
        ledger_round(
            &ledger,
            &[
                (&folder.join("clean.jsonl"), 1, "old", "new"),
                (&folder.join("drifted.jsonl"), 1, "old", "new"),
                (&folder.join("undone.jsonl"), 1, "old", "new"),
            ],
        );
        let before: Vec<Vec<u8>> = ["clean.jsonl", "drifted.jsonl", "undone.jsonl"]
            .iter()
            .map(|name| fs::read(folder.join(name)).unwrap())
            .collect();

        let cancel = CancelToken::new();
        let run = audit_disk_with_ledgers(&at, &opts(&cancel, 100), std::slice::from_ref(&ledger))
            .unwrap();
        assert_eq!(run.ledgers, vec![ledger.clone()]);
        assert_eq!(run.counts.ok, 1);
        assert_eq!(run.counts.findings, 2);

        let clean = row(&run, "clean.jsonl");
        assert_eq!(clean.status, AuditStatus::Ok);
        assert_eq!(clean.findings, 0);
        assert!(clean.details.is_empty());
        let kept = clean.ledger.as_ref().unwrap();
        assert_eq!(
            (kept.rounds, kept.entries, kept.records, kept.changes),
            (1, 1, 1, 1)
        );
        assert_eq!((kept.says_otherwise, kept.not_in_file), (0, 0));
        assert!(kept.drift.is_empty() && !kept.undone);

        let drifted = row(&run, "drifted.jsonl");
        assert_eq!(drifted.status, AuditStatus::Findings);
        assert_eq!(drifted.findings, 1);
        assert_eq!(
            drifted.details,
            vec![
                "ledger drift: 1 record says otherwise".to_string(),
                "says otherwise: {\"id\":1} q: \"HACKED\", not \"new\"".to_string(),
            ]
        );
        let check = drifted.ledger.as_ref().unwrap();
        assert_eq!((check.says_otherwise, check.not_in_file), (1, 0));
        assert_eq!(
            check.drift,
            vec![LedgerMismatch {
                key: "{\"id\":1}".into(),
                field: "q".into(),
                says: "\"HACKED\"".into(),
                meant: "\"new\"".into(),
            }]
        );
        assert!(!check.undone);

        let undone = row(&run, "undone.jsonl");
        assert_eq!(undone.status, AuditStatus::Findings);
        assert_eq!(undone.findings, 1);
        assert!(
            undone.details[0].contains("what an undo leaves"),
            "{:?}",
            undone.details
        );
        let check = undone.ledger.as_ref().unwrap();
        assert!(check.undone);
        assert_eq!(check.says_otherwise, 1);

        // Reporting drift is not repairing it: every file still holds exactly the bytes it had.
        for (name, want) in ["clean.jsonl", "drifted.jsonl", "undone.jsonl"]
            .iter()
            .zip(&before)
        {
            assert_eq!(&fs::read(folder.join(name)).unwrap(), want, "{name} moved");
        }

        // The report names the ledgers it asked, and a hand-held entry list gets the same answer.
        let report = audit_report(&run, "workspace", Some(3));
        assert!(
            report
                .notices
                .iter()
                .any(|n| n.contains("checked against repair ledgers:")),
            "{:?}",
            report.notices
        );
        let held = entries(&at);
        let again =
            audit_entries_with_ledgers(&run.root, &held, &opts(&cancel, 100), &[ledger]).unwrap();
        for (a, b) in again.rows.iter().zip(&run.rows) {
            assert_eq!(a.path, b.path);
            assert_eq!(a.status, b.status);
            assert_eq!(a.findings, b.findings);
            assert_eq!(a.details, b.details);
            assert_eq!(a.ledger, b.ledger);
        }

        // A tight limit keeps the whole count and the summary, and says the details were cut.
        let mut tight = opts(&cancel, 100);
        tight.limit = 1;
        let cut =
            audit_disk_with_ledgers(&at, &tight, &[dir.path().join("campaign.jsonl")]).unwrap();
        let trimmed = row(&cut, "drifted.jsonl");
        assert_eq!(trimmed.findings, 1);
        assert_eq!(trimmed.details.len(), 1);
        assert!(cut.over_limit);
    }

    /// The other half of a campaign check: a record the file lost, a file that is gone, and a
    /// ledger written with a bare name beside the records it names all come out the same way.
    #[test]
    fn ledger_drift_counts_missing_records_and_finds_a_bare_name() {
        let dir = tempfile::tempdir().unwrap();
        let folder = dir.path().join("folder");
        let at = dir.path().join("idx.jsonl");
        put(&folder, "lost.jsonl", b"{\"id\":2,\"q\":\"other\"}\n");
        put(&folder, "bare.jsonl", b"{\"id\":1,\"q\":\"HACKED\"}\n");
        put(&folder, "gone.jsonl", b"{\"id\":1,\"q\":\"new\"}\n");
        index(&folder, &at);
        fs::remove_file(folder.join("gone.jsonl")).unwrap();
        // The ledger sits beside the records and spells each by its bare name, which is how a
        // campaign run from a folder writes it.
        let ledger = folder.join("campaign.jsonl");
        ledger_round(
            &ledger,
            &[
                (Path::new("lost.jsonl"), 1, "old", "new"),
                (Path::new("bare.jsonl"), 1, "old", "new"),
                (Path::new("gone.jsonl"), 1, "old", "new"),
            ],
        );

        let cancel = CancelToken::new();
        let run = audit_disk_with_ledgers(&at, &opts(&cancel, 100), &[ledger]).unwrap();
        let lost = row(&run, "lost.jsonl");
        assert_eq!(lost.status, AuditStatus::Findings);
        assert_eq!(lost.findings, 1);
        assert_eq!(
            lost.details,
            vec![
                "ledger drift: 1 not in the file".to_string(),
                "not in the file: {\"id\":1}".to_string(),
            ]
        );
        let check = lost.ledger.as_ref().unwrap();
        assert_eq!((check.says_otherwise, check.not_in_file), (0, 1));
        assert!(check.drift.is_empty());

        let bare = row(&run, "bare.jsonl");
        assert_eq!(bare.status, AuditStatus::Findings);
        assert_eq!(bare.findings, 1);
        assert!(
            bare.ledger.is_some(),
            "bare ledger name did not match the record"
        );

        let gone = row(&run, "gone.jsonl");
        assert_eq!(gone.status, AuditStatus::Missing);
        assert!(gone.ledger.is_none());
        assert_eq!(gone.findings, 0);
    }

    /// A ledger that disagrees with itself is a refusal, not a clean audit: the campaign cannot
    /// say which key finds its records, so the run says so instead of reporting every file clean.
    #[test]
    fn a_broken_ledger_is_an_error_rather_than_a_clean_audit() {
        let dir = tempfile::tempdir().unwrap();
        let folder = dir.path().join("folder");
        let at = dir.path().join("idx.jsonl");
        put(&folder, "a.jsonl", b"{\"id\":1,\"q\":\"new\"}\n");
        index(&folder, &at);
        let one = dir.path().join("one.jsonl");
        let two = dir.path().join("two.jsonl");
        ledger_round(&one, &[(&folder.join("a.jsonl"), 1, "old", "new")]);
        fs::write(
            &two,
            concat!(
                "{\"at\":9,\"file\":\"a.jsonl\",\"line\":1,\"key\":{\"name\":\"x\"},",
                "\"changes\":[{\"field\":\"q\",\"before\":\"old\",\"after\":\"new\",",
                "\"added\":false}]}\n"
            ),
        )
        .unwrap();
        let cancel = CancelToken::new();
        let why = audit_disk_with_ledgers(&at, &opts(&cancel, 100), &[one, two]).unwrap_err();
        assert!(!why.is_empty());
    }

    /// Schema drift is opt-in, so a plain audit says nothing about it and the same files checked
    /// with `schema` name the missing field, the mixed kind and the close names without writing.
    #[test]
    fn schema_findings_are_opt_in_and_leave_files_alone() {
        let dir = tempfile::tempdir().unwrap();
        let folder = dir.path().join("folder");
        let at = dir.path().join("idx.jsonl");
        let drift_bytes = concat!(
            "{\"id\":1,\"answer\":\"a\",\"score\":1,\"extra\":\"x\"}\n",
            "{\"id\":2,\"answe\":\"b\",\"score\":\"high\"}\n"
        );
        let clean_bytes = "{\"id\":1,\"answer\":\"a\",\"score\":1}\n";
        put(&folder, "drift.jsonl", drift_bytes.as_bytes());
        put(&folder, "clean.jsonl", clean_bytes.as_bytes());
        index(&folder, &at);

        let cancel = CancelToken::new();
        let plain = audit_disk(&at, &opts(&cancel, 100)).unwrap();
        assert_eq!(row(&plain, "drift.jsonl").status, AuditStatus::Ok);
        assert!(!plain.schema && plain.shape.is_none());

        let mut schema_opts = opts(&cancel, 100);
        schema_opts.schema = true;
        let run = audit_disk(&at, &schema_opts).unwrap();
        assert!(run.schema && run.shape.is_none());
        assert_eq!(row(&run, "clean.jsonl").status, AuditStatus::Ok);
        let drift = row(&run, "drift.jsonl");
        assert_eq!(drift.status, AuditStatus::Findings);
        assert_eq!(drift.findings, 5);
        assert_eq!(
            drift.details,
            vec![
                "schema: not in every record: answer (1 of 2)".to_string(),
                "schema: not in every record: extra (1 of 2)".to_string(),
                "schema: not in every record: answe (1 of 2)".to_string(),
                "schema: more than one kind of value: score (string | number)".to_string(),
                "schema: names that read as each other misspelled: answer, answe (1 edits)"
                    .to_string(),
            ],
            "{:?}",
            drift.details
        );
        assert_eq!(
            fs::read(folder.join("drift.jsonl")).unwrap(),
            drift_bytes.as_bytes()
        );
        assert_eq!(
            fs::read(folder.join("clean.jsonl")).unwrap(),
            clean_bytes.as_bytes()
        );
    }

    /// A reference corpus makes every JSON file in the audit answer how its shape moved: fields
    /// lost or gained, kinds that changed and fields that stopped filling every record. The same
    /// files without a reference are clean, so the findings come from the comparison alone.
    #[test]
    fn shape_reference_reports_dropped_added_changed_and_optional_fields() {
        let dir = tempfile::tempdir().unwrap();
        let folder = dir.path().join("folder");
        let at = dir.path().join("idx.jsonl");
        let reference_path = dir.path().join("reference.jsonl");
        let reference_bytes = concat!(
            "{\"id\":1,\"answer\":\"a\",\"score\":1}\n",
            "{\"id\":2,\"answer\":\"b\",\"score\":2}\n"
        );
        fs::write(&reference_path, reference_bytes).unwrap();
        put(&folder, "clean.jsonl", reference_bytes.as_bytes());
        let renamed = concat!(
            "{\"id\":1,\"answe\":\"a\",\"score\":\"high\"}\n",
            "{\"id\":2,\"answe\":\"b\",\"score\":2}\n"
        );
        put(&folder, "renamed.jsonl", renamed.as_bytes());
        let optional = concat!(
            "{\"id\":1,\"answer\":\"a\",\"score\":1}\n",
            "{\"id\":2,\"answer\":\"b\"}\n"
        );
        put(&folder, "optional.jsonl", optional.as_bytes());
        index(&folder, &at);

        let cancel = CancelToken::new();
        let plain = audit_disk(&at, &opts(&cancel, 100)).unwrap();
        assert_eq!(row(&plain, "renamed.jsonl").status, AuditStatus::Ok);

        let reference = read_shape_reference(&reference_path, &cancel).unwrap();
        assert_eq!(reference.fields.records, 2);
        let mut shaped = opts(&cancel, 100);
        shaped.shape = Some(&reference);
        let run = audit_disk(&at, &shaped).unwrap();
        assert_eq!(run.shape.as_deref(), Some(reference_path.as_path()));
        assert!(!run.schema);
        assert_eq!(row(&run, "clean.jsonl").status, AuditStatus::Ok);

        let moved = row(&run, "renamed.jsonl");
        assert_eq!(moved.status, AuditStatus::Findings);
        assert_eq!(moved.findings, 3);
        assert_eq!(
            moved.details,
            vec![
                "shape: only in the reference: answer (2 of 2)".to_string(),
                "shape: only in this file: answe (2 of 2)".to_string(),
                "shape: kind changed: score: number -> string | number".to_string(),
            ],
            "{:?}",
            moved.details
        );

        let partly = row(&run, "optional.jsonl");
        assert_eq!(partly.status, AuditStatus::Findings);
        assert_eq!(partly.findings, 1);
        assert_eq!(
            partly.details,
            vec!["shape: held by every record on one side only: score: 2 of 2, 1 of 2".to_string()]
        );
        assert_eq!(
            fs::read(folder.join("renamed.jsonl")).unwrap(),
            renamed.as_bytes()
        );
    }

    /// A reference with no JSON records would make every audited field read as added, so it is
    /// refused before the walk starts rather than reported as a shape.
    #[test]
    fn a_shape_reference_without_records_is_refused() {
        let dir = tempfile::tempdir().unwrap();
        let empty = dir.path().join("empty.jsonl");
        fs::write(&empty, b"null\n").unwrap();
        let cancel = CancelToken::new();
        let why = read_shape_reference(&empty, &cancel).err().unwrap();
        assert!(why.contains("no JSON records"), "{why}");
        let missing = dir.path().join("missing.jsonl");
        assert!(read_shape_reference(&missing, &cancel).is_err());
    }

    #[test]
    fn workspace_audit_report_carries_its_skips() {
        let mut skips = Skips::new();
        skips.record(
            "csv_check.problems",
            7,
            "problems",
            "PROBLEMS_MAX",
            1_000_000,
            "problems",
        );
        let run = AuditRun {
            root: PathBuf::from("/tmp"),
            rows: Vec::new(),
            counts: Default::default(),
            over_limit: false,
            truncated: false,
            index_capped: None,
            cancelled: false,
            ledgers: Vec::new(),
            schema: false,
            shape: None,
            chat: false,
            skips,
        };
        let report = audit_report(&run, "test", None);
        assert!(report
            .notices
            .iter()
            .any(|n| n.contains("skipped over limit")));
        let md = report.markdown();
        assert!(md.contains("## Skipped over limit"), "{md}");
        assert!(md.contains("csv_check.problems: 7 problems"), "{md}");
        let j = report.json();
        assert_eq!(j["skipped_over_limit"], 7);
        assert_eq!(j["skips"][0]["stage"], "csv_check.problems");
    }

    /// A capped index is the one gap no row can show: the files past the cut were never named, so
    /// nothing was skipped, truncated or cancelled. The run reads clean and the folder is not.
    #[test]
    fn a_capped_index_is_named_in_every_form_of_the_report() {
        let dir = tempfile::tempdir().unwrap();
        let folder = dir.path().join("folder");
        for i in 0..4 {
            put(&folder, &format!("f{i}.csv"), b"a,b\n1,2\n");
        }
        let at = dir.path().join("idx.jsonl");
        let cancel = CancelToken::new();
        let wopts = IndexOpts {
            names: &[],
            except: &[],
            hidden: false,
            max_files: Some(2),
            cancel: &cancel,
        };
        write_index(&folder, &at, &wopts).unwrap();
        let run = audit_disk(&at, &opts(&cancel, 8)).unwrap();
        assert_eq!(run.index_capped, Some(2));
        assert!(!run.truncated, "the cut is the index's, not this run's");
        let report = audit_report(&run, "workspace", None);
        let notice = report
            .notices
            .iter()
            .find(|n| n.contains("--max"))
            .expect("a capped index must be named in the report");
        assert!(notice.contains("--max of 2"), "{notice}");
        assert!(report.markdown().contains("--max"));
    }
}
