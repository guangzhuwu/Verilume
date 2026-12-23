//! Workspace / corpus mode: a persistent metadata manifest for a folder of many small files,
//! incremental reads of that manifest, bounded parallel search over its entries, and corpus stats.
//!
//! The manifest is JSON Lines so a corpus of a million files can be written and read without
//! loading it into memory. The first line is a header naming the root; every later line is one
//! file's relative path, size and modification time. Search checks each entry against the file
//! on disk and reports changed, missing, binary and unreadable files rather than hiding them.

use std::collections::{BTreeMap, VecDeque};
use std::fs::{self, File};
use std::io::{self, BufRead, BufReader, BufWriter, Write};
use std::ops::ControlFlow;
use std::path::{Path, PathBuf};
use std::sync::mpsc;
use std::sync::{Arc, Condvar, Mutex};
use std::time::{SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};

use crate::encoding::Codec;
use crate::find_files::{open_text, search_text, wildcard};
use crate::jobs::CancelToken;
use crate::search::{Matcher, Query};

const FORMAT: &str = "verilume-workspace";
const VERSION: u32 = 1;
pub const DEFAULT_MAX_FILES: u64 = 1_000_000;
pub const DEFAULT_LIMIT: usize = 1000;
pub const MAX_JOBS: usize = 64;

/// The manifest's first line.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct Header {
    pub format: String,
    pub version: u32,
    pub root: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub created: Option<u64>,
}

/// One indexed file, with a path relative to the manifest root and `/` separators.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct Entry {
    pub path: String,
    pub size: u64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mtime: Option<u64>,
}

/// Options for building a manifest.
pub struct IndexOpts<'a> {
    pub names: &'a [String],
    pub except: &'a [String],
    pub hidden: bool,
    pub max_files: Option<u64>,
    pub cancel: &'a CancelToken,
}

/// What building a manifest did.
#[derive(Clone, Debug, Default)]
pub struct IndexSummary {
    pub root: PathBuf,
    pub files: u64,
    pub bytes: u64,
    pub excluded: Vec<usize>,
    pub unreadable: u64,
    pub capped: bool,
    pub cancelled: bool,
}

impl IndexSummary {
    pub fn left_out(&self) -> usize {
        self.excluded.iter().sum()
    }

    /// The `--except` rules that took nothing away.
    pub fn unused_except<'a>(&self, except: &'a [String]) -> Vec<&'a str> {
        except
            .iter()
            .zip(&self.excluded)
            .filter(|(_, n)| **n == 0)
            .map(|(p, _)| p.as_str())
            .collect()
    }
}

fn bad(path: &Path, msg: impl Into<String>) -> io::Error {
    io::Error::new(
        io::ErrorKind::InvalidData,
        format!("{}: {}", path.display(), msg.into()),
    )
}

fn rel_string(p: &Path) -> String {
    p.components()
        .map(|c| c.as_os_str().to_string_lossy())
        .collect::<Vec<_>>()
        .join("/")
}

fn mtime_secs(md: &fs::Metadata) -> Option<u64> {
    md.modified()
        .ok()
        .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
        .map(|d| d.as_secs())
}

fn ours(name: &str) -> bool {
    name.ends_with(".verilume.tmp") || name.ends_with(".bigtext.tmp") || name.ends_with(".bak.tmp")
}

/// Writes a manifest for `dir` to `dest` atomically. The walk skips hidden folders unless asked
/// for them, applies the same `--names`/`--except` masks as the other folder tools, and orders
/// names within each folder so the manifest is stable across runs.
pub fn write_index(dir: &Path, dest: &Path, opts: &IndexOpts) -> io::Result<IndexSummary> {
    if dest.is_dir() {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            format!("{} is a folder, not a manifest file", dest.display()),
        ));
    }
    let root = fs::canonicalize(dir)?;
    // Canonicalize the destination's folder too: without it, a manifest written through a
    // symlinked root (on macOS /var -> /private/var) would index its own previous version.
    let dest_abs = match (dest.parent(), dest.file_name()) {
        (Some(parent), Some(name)) => {
            let parent = if parent.as_os_str().is_empty() {
                Path::new(".")
            } else {
                parent
            };
            fs::canonicalize(parent)
                .map(|p| p.join(name))
                .unwrap_or_else(|_| {
                    std::path::absolute(dest).unwrap_or_else(|_| dest.to_path_buf())
                })
        }
        _ => std::path::absolute(dest).unwrap_or_else(|_| dest.to_path_buf()),
    };
    let skip_rel = dest_abs.strip_prefix(&root).ok().map(Path::to_path_buf);
    let temp = crate::save::temp_path_for(dest);
    let file = crate::save::create_temp(&temp, dest)?;
    let mut w = BufWriter::new(file);
    let summary = match write_index_to_root(&root, &mut w, opts, skip_rel.as_deref()) {
        Ok(s) => s,
        Err(e) => {
            drop(w);
            let _ = fs::remove_file(&temp);
            return Err(e);
        }
    };
    if let Err(e) = w.flush() {
        drop(w);
        let _ = fs::remove_file(&temp);
        return Err(e);
    }
    let file = match w.into_inner() {
        Ok(f) => f,
        Err(e) => {
            let _ = fs::remove_file(&temp);
            return Err(e.into_error());
        }
    };
    if let Err(e) = file.sync_all() {
        drop(file);
        let _ = fs::remove_file(&temp);
        return Err(e);
    }
    drop(file);
    crate::save::finalize(&temp, dest, false)
        .map_err(|msg| io::Error::new(io::ErrorKind::Other, msg))?;
    Ok(summary)
}

fn write_index_to_root<W: Write>(
    root: &Path,
    w: &mut W,
    opts: &IndexOpts,
    skip_rel: Option<&Path>,
) -> io::Result<IndexSummary> {
    let header = Header {
        format: FORMAT.into(),
        version: VERSION,
        root: root.to_string_lossy().into_owned(),
        created: SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .ok()
            .map(|d| d.as_secs()),
    };
    serde_json::to_writer(&mut *w, &header).map_err(|e| io::Error::new(io::ErrorKind::Other, e))?;
    w.write_all(b"\n")?;
    let mut summary = IndexSummary {
        root: root.to_path_buf(),
        excluded: vec![0; opts.except.len()],
        ..Default::default()
    };
    let mut dirs = vec![root.to_path_buf()];
    while let Some(d) = dirs.pop() {
        if opts.cancel.is_cancelled() {
            summary.cancelled = true;
            break;
        }
        let rd = match fs::read_dir(&d) {
            Ok(rd) => rd,
            Err(e) if d == root => return Err(e),
            Err(_) => {
                summary.unreadable += 1;
                continue;
            }
        };
        let mut entries = Vec::new();
        for e in rd {
            match e {
                Ok(e) => entries.push(e),
                Err(_) => summary.unreadable += 1,
            }
        }
        entries.sort_by_key(|e| e.file_name());
        let mut subdirs = Vec::new();
        let mut stopped = false;
        for e in entries {
            if opts.cancel.is_cancelled() {
                summary.cancelled = true;
                stopped = true;
                break;
            }
            if let Some(max) = opts.max_files {
                if summary.files >= max {
                    summary.capped = true;
                    stopped = true;
                    break;
                }
            }
            let name = e.file_name().to_string_lossy().into_owned();
            let Ok(t) = e.file_type() else {
                summary.unreadable += 1;
                continue;
            };
            let asked = || opts.names.is_empty() || opts.names.iter().any(|p| wildcard(p, &name));
            let walked = opts.hidden || !name.starts_with('.');
            let fits = opts.except.iter().position(|p| wildcard(p, &name));
            if let Some(k) = fits.filter(|_| if t.is_dir() { walked } else { asked() }) {
                summary.excluded[k] += 1;
                continue;
            }
            if t.is_dir() {
                if walked {
                    subdirs.push(e.path());
                }
            } else if t.is_file() && asked() {
                if ours(&name) {
                    continue;
                }
                let path = e.path();
                let rel = match path.strip_prefix(root) {
                    Ok(rel) => rel,
                    Err(_) => continue,
                };
                if skip_rel.is_some_and(|skip| skip == rel) {
                    continue;
                }
                let md = match e.metadata() {
                    Ok(md) => md,
                    Err(_) => {
                        summary.unreadable += 1;
                        continue;
                    }
                };
                let size = md.len();
                let entry = Entry {
                    path: rel_string(rel),
                    size,
                    mtime: mtime_secs(&md),
                };
                serde_json::to_writer(&mut *w, &entry)
                    .map_err(|e| io::Error::new(io::ErrorKind::Other, e))?;
                w.write_all(b"\n")?;
                summary.files += 1;
                summary.bytes += size;
                if let Some(max) = opts.max_files {
                    if summary.files >= max {
                        summary.capped = true;
                        stopped = true;
                        break;
                    }
                }
            }
        }
        if stopped {
            break;
        }
        for d in subdirs.into_iter().rev() {
            dirs.push(d);
        }
    }
    Ok(summary)
}

/// Streaming reader for a manifest.
pub struct Manifest {
    path: PathBuf,
    reader: BufReader<File>,
    header: Header,
    line_no: usize,
}

impl Manifest {
    pub fn open(path: &Path) -> io::Result<Manifest> {
        let file = File::open(path).map_err(|e| bad(path, format!("{e}")))?;
        let mut reader = BufReader::new(file);
        let mut line = String::new();
        let header = loop {
            line.clear();
            let n = reader.read_line(&mut line)?;
            if n == 0 {
                return Err(bad(path, "empty workspace manifest"));
            }
            if line.trim().is_empty() {
                continue;
            }
            let h: Header = serde_json::from_str(line.trim())
                .map_err(|e| bad(path, format!("not a workspace manifest: {e}")))?;
            if h.format != FORMAT {
                return Err(bad(
                    path,
                    format!(
                        "not a workspace manifest (format is {:?}, expected {:?})",
                        h.format, FORMAT
                    ),
                ));
            }
            if h.version != VERSION {
                return Err(bad(
                    path,
                    format!(
                        "workspace manifest version {} is not supported (this build reads {})",
                        h.version, VERSION
                    ),
                ));
            }
            break h;
        };
        Ok(Manifest {
            path: path.to_path_buf(),
            reader,
            header,
            line_no: 1,
        })
    }

    pub fn header(&self) -> &Header {
        &self.header
    }

    pub fn root(&self) -> PathBuf {
        PathBuf::from(&self.header.root)
    }

    /// The next entry, or `None` at the end. A damaged line stops the read with the line number.
    pub fn next_entry(&mut self) -> io::Result<Option<Entry>> {
        let mut line = String::new();
        loop {
            line.clear();
            let n = self.reader.read_line(&mut line)?;
            if n == 0 {
                return Ok(None);
            }
            self.line_no += 1;
            if line.trim().is_empty() {
                continue;
            }
            let entry: Entry = serde_json::from_str(line.trim()).map_err(|e| {
                bad(
                    &self.path,
                    format!("line {}: not a workspace entry: {e}", self.line_no),
                )
            })?;
            return Ok(Some(entry));
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ExtStat {
    pub extension: String,
    pub files: u64,
    pub bytes: u64,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Stats {
    pub root: PathBuf,
    pub files: u64,
    pub bytes: u64,
    pub extensions: Vec<ExtStat>,
}

/// Files, bytes and extension breakdown of a manifest, streamed one entry at a time.
pub fn stats(index: &Path, cancel: &CancelToken) -> io::Result<Stats> {
    let mut m = Manifest::open(index)?;
    let root = m.root();
    let mut by_ext: BTreeMap<String, (u64, u64)> = BTreeMap::new();
    let mut files = 0u64;
    let mut bytes = 0u64;
    while let Some(entry) = m.next_entry()? {
        if cancel.is_cancelled() {
            break;
        }
        files += 1;
        bytes += entry.size;
        let name = entry.path.rsplit('/').next().unwrap_or(&entry.path);
        let ext = match name.rfind('.') {
            Some(i) if i > 0 && i + 1 < name.len() => name[i + 1..].to_ascii_lowercase(),
            _ => "(none)".to_string(),
        };
        let slot = by_ext.entry(ext).or_default();
        slot.0 += 1;
        slot.1 += entry.size;
    }
    let mut extensions: Vec<ExtStat> = by_ext
        .into_iter()
        .map(|(extension, (files, bytes))| ExtStat {
            extension,
            files,
            bytes,
        })
        .collect();
    extensions.sort_by(|a, b| {
        b.bytes
            .cmp(&a.bytes)
            .then(b.files.cmp(&a.files))
            .then(a.extension.cmp(&b.extension))
    });
    Ok(Stats {
        root,
        files,
        bytes,
        extensions,
    })
}

/// Options for searching a manifest.
#[derive(Clone, Debug)]
pub struct SearchOpts {
    pub names: Vec<String>,
    pub except: Vec<String>,
    pub jobs: usize,
    pub limit: usize,
    pub max_file: Option<u64>,
}

impl Default for SearchOpts {
    fn default() -> Self {
        SearchOpts {
            names: Vec::new(),
            except: Vec::new(),
            jobs: default_jobs(),
            limit: DEFAULT_LIMIT,
            max_file: None,
        }
    }
}

pub fn default_jobs() -> usize {
    std::thread::available_parallelism()
        .map(|n| n.get())
        .unwrap_or(1)
        .clamp(1, 16)
}

/// One match in a workspace file.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct MatchRecord {
    pub file: String,
    pub line: u64,
    pub offset: u64,
    pub text: String,
}

#[derive(Clone, Debug, Default)]
pub struct SearchSummary {
    pub root: PathBuf,
    /// Files opened as text and searched, including files with no match.
    pub searched: u64,
    pub matched_files: u64,
    pub hits: u64,
    pub stopped_at_limit: bool,
    pub skipped_binary: u64,
    pub skipped_missing: u64,
    pub skipped_unreadable: u64,
    pub skipped_large: u64,
    /// Files whose size or modification time differs from the manifest.
    pub changed: u64,
    pub first_error: Option<String>,
}

#[derive(Clone, Debug)]
pub struct SearchOutcome {
    pub summary: SearchSummary,
    pub hits: Vec<MatchRecord>,
}

#[derive(Clone, Debug)]
enum Problem {
    Binary,
    Missing,
    Unreadable(String),
    TooLarge,
}

#[derive(Clone, Debug)]
struct FileOutcome {
    matches: Vec<MatchRecord>,
    changed: bool,
    searched: bool,
    problem: Option<Problem>,
}

struct Task {
    seq: usize,
    entry: Entry,
}

struct TaskResult {
    seq: usize,
    outcome: FileOutcome,
}

#[derive(Default)]
struct Queue {
    tasks: VecDeque<Task>,
    done: bool,
}

type SharedQueue = Arc<(Mutex<Queue>, Condvar)>;

struct Shutdown {
    pair: SharedQueue,
}

impl Drop for Shutdown {
    fn drop(&mut self) {
        let (lock, cv) = &*self.pair;
        let mut q = lock.lock().unwrap_or_else(|p| p.into_inner());
        q.done = true;
        cv.notify_all();
    }
}

/// Searches the files named by `index` in parallel with at most `jobs` workers. Results are
/// emitted in manifest order, and at most `limit` matches are returned globally and per file.
pub fn search(
    index: &Path,
    query: &Query,
    opts: &SearchOpts,
    cancel: &CancelToken,
) -> io::Result<SearchOutcome> {
    if opts.limit == 0 {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "search limit must be at least 1",
        ));
    }
    let mut manifest = Manifest::open(index)?;
    let root = manifest.root();
    // Reject a broken pattern once, before any worker sees it. The per-file matcher still builds
    // against each file's own codec.
    Matcher::new(query, Codec::utf8())
        .map_err(|e| io::Error::new(io::ErrorKind::InvalidInput, e))?;
    let jobs = opts.jobs.clamp(1, MAX_JOBS);
    let names = &opts.names;
    let except = &opts.except;
    let pair: SharedQueue = Arc::new((Mutex::new(Queue::default()), Condvar::new()));
    let outcome = std::thread::scope(|scope| -> io::Result<SearchOutcome> {
        let _shutdown = Shutdown { pair: pair.clone() };
        let (tx, rx) = mpsc::channel::<TaskResult>();
        for _ in 0..jobs {
            let tx = tx.clone();
            let pair = pair.clone();
            let worker_root = &root;
            scope.spawn(move || worker_loop(worker_root, query, opts, cancel, pair, tx));
        }
        drop(tx);
        let window = (jobs * 2).max(4);
        let mut next_seq = 0usize;
        let mut next_out = 0usize;
        let mut in_flight = 0usize;
        let mut eof = false;
        let mut pending: BTreeMap<usize, FileOutcome> = BTreeMap::new();
        let mut summary = SearchSummary {
            root: root.clone(),
            ..Default::default()
        };
        let mut hits: Vec<MatchRecord> = Vec::new();
        let mut stopped = false;
        loop {
            while !eof && in_flight < window {
                let next = loop {
                    match manifest.next_entry()? {
                        None => {
                            eof = true;
                            break None;
                        }
                        Some(entry) => {
                            let name = entry.path.rsplit('/').next().unwrap_or(&entry.path);
                            if !names.is_empty() && !names.iter().any(|p| wildcard(p, name)) {
                                continue;
                            }
                            if except.iter().any(|p| wildcard(p, name)) {
                                continue;
                            }
                            if cancel.is_cancelled() {
                                eof = true;
                                break None;
                            }
                            break Some(entry);
                        }
                    }
                };
                let Some(entry) = next else { break };
                let task = Task {
                    seq: next_seq,
                    entry,
                };
                next_seq += 1;
                in_flight += 1;
                let (lock, cv) = &*pair;
                let mut q = lock.lock().unwrap_or_else(|p| p.into_inner());
                q.tasks.push_back(task);
                cv.notify_one();
            }
            if in_flight == 0 {
                break;
            }
            let res = match rx.recv() {
                Ok(r) => r,
                Err(_) => {
                    return Err(io::Error::new(
                        io::ErrorKind::Other,
                        "workspace search worker stopped",
                    ))
                }
            };
            in_flight -= 1;
            pending.insert(res.seq, res.outcome);
            while let Some(outcome) = pending.remove(&next_out) {
                next_out += 1;
                if outcome.changed {
                    summary.changed += 1;
                }
                if outcome.searched {
                    summary.searched += 1;
                }
                match outcome.problem {
                    Some(Problem::Binary) => summary.skipped_binary += 1,
                    Some(Problem::Missing) => summary.skipped_missing += 1,
                    Some(Problem::TooLarge) => summary.skipped_large += 1,
                    Some(Problem::Unreadable(why)) => {
                        summary.skipped_unreadable += 1;
                        if summary.first_error.is_none() {
                            summary.first_error = Some(why);
                        }
                    }
                    None => {}
                }
                if !outcome.matches.is_empty() {
                    summary.matched_files += 1;
                    for rec in outcome.matches {
                        if hits.len() >= opts.limit {
                            stopped = true;
                            break;
                        }
                        hits.push(rec);
                    }
                }
                if hits.len() >= opts.limit {
                    stopped = true;
                    break;
                }
            }
            if stopped {
                break;
            }
        }
        if stopped {
            summary.stopped_at_limit = true;
        }
        summary.hits = hits.len() as u64;
        Ok(SearchOutcome { summary, hits })
    })?;
    Ok(outcome)
}

fn worker_loop(
    root: &Path,
    query: &Query,
    opts: &SearchOpts,
    cancel: &CancelToken,
    pair: SharedQueue,
    tx: mpsc::Sender<TaskResult>,
) {
    loop {
        let task = {
            let (lock, cv) = &*pair;
            let mut q = lock.lock().unwrap_or_else(|p| p.into_inner());
            loop {
                if let Some(t) = q.tasks.pop_front() {
                    break Some(t);
                }
                if q.done {
                    break None;
                }
                q = cv.wait(q).unwrap_or_else(|p| p.into_inner());
            }
        };
        let Some(task) = task else { return };
        let outcome = search_entry(root, &task.entry, query, opts, cancel);
        if tx
            .send(TaskResult {
                seq: task.seq,
                outcome,
            })
            .is_err()
        {
            return;
        }
    }
}

fn search_entry(
    root: &Path,
    entry: &Entry,
    query: &Query,
    opts: &SearchOpts,
    cancel: &CancelToken,
) -> FileOutcome {
    let skip = |problem: Problem| FileOutcome {
        matches: Vec::new(),
        changed: false,
        searched: false,
        problem: Some(problem),
    };
    let path = root.join(&entry.path);
    let md = match fs::metadata(&path) {
        Ok(md) => md,
        Err(e) if e.kind() == io::ErrorKind::NotFound => return skip(Problem::Missing),
        Err(e) => return skip(Problem::Unreadable(format!("{}: {e}", path.display()))),
    };
    if !md.is_file() {
        return skip(Problem::Missing);
    }
    let changed = md.len() != entry.size
        || match (entry.mtime, mtime_secs(&md)) {
            (Some(a), Some(b)) => a != b,
            _ => false,
        };
    if opts.max_file.is_some_and(|max| md.len() > max) {
        return FileOutcome {
            matches: Vec::new(),
            changed,
            searched: false,
            problem: Some(Problem::TooLarge),
        };
    }
    let buf = match open_text(&path) {
        Ok(None) => {
            return FileOutcome {
                matches: Vec::new(),
                changed,
                searched: false,
                problem: Some(Problem::Binary),
            }
        }
        Ok(Some(buf)) => buf,
        Err(e) => {
            return FileOutcome {
                matches: Vec::new(),
                changed,
                searched: false,
                problem: Some(Problem::Unreadable(format!("{}: {e}", path.display()))),
            }
        }
    };
    let m = match Matcher::new(query, buf.codec) {
        Ok(m) => m,
        Err(e) => {
            return FileOutcome {
                matches: Vec::new(),
                changed,
                searched: false,
                problem: Some(Problem::Unreadable(format!("{}: {e}", entry.path))),
            }
        }
    };
    let mut matches = Vec::new();
    let _ = search_text(&buf, &m, cancel, |h| {
        matches.push(MatchRecord {
            file: entry.path.clone(),
            line: h.line,
            offset: h.start,
            text: h.text,
        });
        if matches.len() >= opts.limit {
            ControlFlow::Break(())
        } else {
            ControlFlow::Continue(())
        }
    });
    FileOutcome {
        matches,
        changed,
        searched: true,
        problem: None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn put(root: &Path, rel: &str, bytes: &[u8]) {
        let p = root.join(rel);
        if let Some(dir) = p.parent() {
            fs::create_dir_all(dir).unwrap();
        }
        fs::write(p, bytes).unwrap();
    }

    fn query(pattern: &str) -> Query {
        Query {
            pattern: pattern.into(),
            case_sensitive: true,
            ..Default::default()
        }
    }

    #[test]
    fn writes_and_reads_a_manifest() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        put(root, "a.jsonl", b"{}\n");
        put(root, "sub/b.md", b"hello\n");
        put(root, ".git/config", b"secret\n");
        put(root, ".hidden", b"dotfile\n");
        put(root, "vendor/c.jsonl", b"{}\n");
        let index = root.join("corpus.jsonl");
        let opts = IndexOpts {
            names: &[],
            except: &["vendor".to_string()],
            hidden: false,
            max_files: None,
            cancel: &CancelToken::new(),
        };
        let s = write_index(root, &index, &opts).unwrap();
        assert_eq!(s.files, 3);
        assert_eq!(s.left_out(), 1);
        assert_eq!(s.unused_except(&opts.except).len(), 0);
        let mut m = Manifest::open(&index).unwrap();
        assert_eq!(m.header().format, FORMAT);
        assert_eq!(m.root(), fs::canonicalize(root).unwrap());
        let mut paths = Vec::new();
        while let Some(e) = m.next_entry().unwrap() {
            paths.push(e.path);
        }
        assert_eq!(paths, vec![".hidden", "a.jsonl", "sub/b.md"]);
        // The manifest itself is not in the manifest.
        assert!(!paths.contains(&"corpus.jsonl".to_string()));

        // A second run overwrites atomically without leaving a temp file behind.
        let s2 = write_index(root, &index, &opts).unwrap();
        assert_eq!(s2.files, 3);
        assert!(fs::read_dir(root).unwrap().all(|e| {
            let n = e.unwrap().file_name().to_string_lossy().into_owned();
            !n.ends_with(".verilume.tmp")
        }));

        // Hidden folders are included when asked for.
        let hid = IndexOpts {
            hidden: true,
            ..opts
        };
        let s3 = write_index(root, &index, &hid).unwrap();
        assert_eq!(s3.files, 4);
        let mut m = Manifest::open(&index).unwrap();
        let mut seen = Vec::new();
        while let Some(e) = m.next_entry().unwrap() {
            seen.push(e.path);
        }
        assert!(seen.contains(&".git/config".to_string()), "{seen:?}");
    }

    #[test]
    fn caps_and_rejects_bad_manifests() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        for i in 0..5 {
            put(root, &format!("f{i}.txt"), b"x\n");
        }
        let index = dir.path().join("index.jsonl");
        let opts = IndexOpts {
            names: &[],
            except: &[],
            hidden: false,
            max_files: Some(2),
            cancel: &CancelToken::new(),
        };
        let s = write_index(root, &index, &opts).unwrap();
        assert_eq!(s.files, 2);
        assert!(s.capped);

        fs::write(dir.path().join("bad.jsonl"), b"not json\n").unwrap();
        let err = Manifest::open(&dir.path().join("bad.jsonl")).err().unwrap();
        assert_eq!(err.kind(), io::ErrorKind::InvalidData);
        assert!(err.to_string().contains("not a workspace manifest"));
    }

    #[test]
    fn searches_in_parallel_with_bounded_stale_counts() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        for i in 0..20 {
            put(
                root,
                &format!("sub{i:02}/file{i:02}.txt"),
                format!("heading {i}\nERROR line {i}\n").as_bytes(),
            );
        }
        put(root, "bin.dat", b"ERROR\0\0\x01");
        put(root, "later.txt", b"ERROR changed later\n");
        let index = dir.path().join("index.jsonl");
        let opts = IndexOpts {
            names: &[],
            except: &[],
            hidden: false,
            max_files: None,
            cancel: &CancelToken::new(),
        };
        write_index(root, &index, &opts).unwrap();
        // Change one file after indexing and remove another.
        put(root, "later.txt", b"ERROR changed content\n");
        fs::remove_file(root.join("sub00/file00.txt")).unwrap();
        let o = search(
            &index,
            &query("ERROR"),
            &SearchOpts {
                jobs: 4,
                ..Default::default()
            },
            &CancelToken::new(),
        )
        .unwrap();
        assert_eq!(o.hits.len(), 20);
        assert_eq!(o.summary.matched_files, 20);
        assert_eq!(o.summary.searched, 20);
        assert_eq!(o.summary.skipped_binary, 1);
        assert_eq!(o.summary.skipped_missing, 1);
        assert_eq!(o.summary.changed, 1);
        assert!(!o.summary.stopped_at_limit);
        // Manifest order is deterministic and sequential jobs give the same list.
        let o1 = search(
            &index,
            &query("ERROR"),
            &SearchOpts {
                jobs: 1,
                ..Default::default()
            },
            &CancelToken::new(),
        )
        .unwrap();
        assert_eq!(o.hits, o1.hits);
        let first = &o.hits[0];
        assert_eq!(first.file, "later.txt");
        assert_eq!(first.line, 1);

        // Limit stops deterministically at the first N hits.
        let cut = search(
            &index,
            &query("ERROR"),
            &SearchOpts {
                jobs: 4,
                limit: 5,
                ..Default::default()
            },
            &CancelToken::new(),
        )
        .unwrap();
        assert_eq!(cut.hits.len(), 5);
        assert!(cut.summary.stopped_at_limit);
        assert_eq!(cut.hits, o.hits[..5]);

        // Case-insensitive and regex searches follow the same query flags as grep.
        let ci = search(
            &index,
            &Query {
                pattern: "error".into(),
                case_sensitive: false,
                ..Default::default()
            },
            &SearchOpts {
                jobs: 2,
                ..Default::default()
            },
            &CancelToken::new(),
        )
        .unwrap();
        assert_eq!(ci.hits.len(), 20);
        let re = search(
            &index,
            &Query {
                pattern: "ERROR line [0-9]+$".into(),
                regex: true,
                case_sensitive: true,
                ..Default::default()
            },
            &SearchOpts {
                jobs: 2,
                ..Default::default()
            },
            &CancelToken::new(),
        )
        .unwrap();
        assert_eq!(re.hits.len(), 19);
    }

    #[test]
    fn search_filters_and_stats() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        put(root, "a.jsonl", b"needle one\n");
        put(root, "b.md", b"needle two\n");
        put(root, "c.md", b"nothing\n");
        let index = dir.path().join("index.jsonl");
        let opts = IndexOpts {
            names: &[],
            except: &[],
            hidden: false,
            max_files: None,
            cancel: &CancelToken::new(),
        };
        let s = write_index(root, &index, &opts).unwrap();
        assert_eq!(s.files, 3);
        let st = stats(&index, &CancelToken::new()).unwrap();
        assert_eq!(st.files, 3);
        assert_eq!(st.bytes, s.bytes);
        assert_eq!(
            st.extensions
                .iter()
                .map(|e| (e.extension.as_str(), e.files))
                .collect::<Vec<_>>(),
            vec![("md", 2), ("jsonl", 1)]
        );
        let o = search(
            &index,
            &query("needle"),
            &SearchOpts {
                names: vec!["*.md".into()],
                jobs: 2,
                ..Default::default()
            },
            &CancelToken::new(),
        )
        .unwrap();
        assert_eq!(o.hits.len(), 1);
        assert_eq!(o.hits[0].file, "b.md");
        let o = search(
            &index,
            &query("needle"),
            &SearchOpts {
                except: vec!["*.md".into()],
                jobs: 2,
                ..Default::default()
            },
            &CancelToken::new(),
        )
        .unwrap();
        assert_eq!(o.hits.len(), 1);
        assert_eq!(o.hits[0].file, "a.jsonl");
        // A broken regex is an error, not an empty answer.
        let bad = search(
            &index,
            &Query {
                pattern: "(".into(),
                regex: true,
                case_sensitive: true,
                ..Default::default()
            },
            &SearchOpts::default(),
            &CancelToken::new(),
        )
        .err()
        .unwrap();
        assert_eq!(bad.kind(), io::ErrorKind::InvalidInput);
    }
}
