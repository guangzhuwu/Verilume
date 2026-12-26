//! Bounded parallel search over the files a manifest names, in manifest order.

use std::collections::{BTreeMap, VecDeque};
use std::fs;
use std::io;
use std::ops::ControlFlow;
use std::path::{Path, PathBuf};
use std::sync::mpsc;
use std::sync::{Arc, Condvar, Mutex};

use serde::Serialize;

use crate::encoding::Codec;
use crate::find_files::{open_text, search_text, wildcard};
use crate::jobs::{CancelToken, Progress};
use crate::search::{Matcher, Query};
use crate::text::TextBuf;

use super::manifest::{Entry, Manifest, Stamp};
use super::{DEFAULT_LIMIT, MAX_JOBS};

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
    search_with_progress(index, query, opts, None, cancel)
}

/// The same search, reporting the manifest entries submitted and finished in order through
/// `progress`. A manifest header does not say how many entries it holds, so the total is the
/// number read so far and is set to the count finished once the walk ends.
pub fn search_with_progress(
    index: &Path,
    query: &Query,
    opts: &SearchOpts,
    progress: Option<&Progress>,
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
                if let Some(p) = progress {
                    p.set_total(next_seq as u64);
                }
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
                Err(_) => return Err(io::Error::other("workspace search worker stopped")),
            };
            in_flight -= 1;
            pending.insert(res.seq, res.outcome);
            while let Some(outcome) = pending.remove(&next_out) {
                next_out += 1;
                if let Some(p) = progress {
                    p.set_done(next_out as u64);
                }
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
        if let Some(p) = progress {
            p.set_total(next_out as u64);
            p.set_done(next_out as u64);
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

/// What measuring one file of the folder came to, before anyone looks inside its text. Every walk
/// of a manifest owes the same answers, and a search that calls a file "binary" while an audit
/// calls the same file "unreadable" is a contradiction no later test catches, so the measuring
/// lives here once and both walks read the same pair.
pub(crate) struct Probe {
    /// Whether the file on disk differs from what the index recorded. `false` is a real answer
    /// only for a name with nothing behind it; the rest of the cases say so by being `None`.
    pub(crate) changed: bool,
    /// What the folder says about the file now, when it would say anything at all: the size and
    /// the modification time an audit row carries.
    pub(crate) now: Option<Stamp>,
    pub(crate) turn: Turn,
}

/// How far getting to a file's text got.
pub(crate) enum Turn {
    /// The name the index holds has no file behind it: it was removed, or it is a folder.
    Missing,
    /// Something refused to be read, which is a permission, or a name chasing its own tail.
    /// Says which path and what it answered.
    Unreadable(String),
    /// Longer than the byte cap the run was given, so its text was never taken in.
    TooLarge,
    /// The bytes are there and are not text.
    Binary,
    /// The text, decoded.
    Text(TextBuf),
}

/// Measures one entry against the folder: the name, then the size cap, then the codec. A name
/// that is gone and a name that cannot be told apart are different answers, because one is a
/// file the person deleted and the other is a file the program was not allowed to see.
pub(crate) fn probe(root: &Path, entry: &Entry, max_file: Option<u64>) -> Probe {
    let path = root.join(&entry.path);
    let unknown = |why: String| Probe {
        changed: false,
        now: None,
        turn: Turn::Unreadable(why),
    };
    let md = match fs::metadata(&path) {
        Ok(md) => md,
        Err(e) if e.kind() == io::ErrorKind::NotFound => {
            return Probe {
                changed: false,
                now: None,
                turn: Turn::Missing,
            }
        }
        Err(e) => return unknown(format!("{}: {e}", path.display())),
    };
    if !md.is_file() {
        return Probe {
            changed: false,
            now: None,
            turn: Turn::Missing,
        };
    }
    let now = Stamp::of(&md);
    let changed = entry.stamp().differs(&now);
    let told = |turn: Turn| Probe {
        changed,
        now: Some(now),
        turn,
    };
    if max_file.is_some_and(|max| now.size > max) {
        return told(Turn::TooLarge);
    }
    match open_text(&path) {
        Ok(None) => told(Turn::Binary),
        Ok(Some(text)) => told(Turn::Text(text)),
        Err(e) => told(Turn::Unreadable(format!("{}: {e}", path.display()))),
    }
}

fn search_entry(
    root: &Path,
    entry: &Entry,
    query: &Query,
    opts: &SearchOpts,
    cancel: &CancelToken,
) -> FileOutcome {
    let p = probe(root, entry, opts.max_file);
    let changed = p.changed;
    let stop = |changed: bool, problem: Problem| FileOutcome {
        matches: Vec::new(),
        changed,
        searched: false,
        problem: Some(problem),
    };
    let buf = match p.turn {
        Turn::Missing => return stop(false, Problem::Missing),
        Turn::Unreadable(why) => return stop(changed, Problem::Unreadable(why)),
        Turn::TooLarge => return stop(changed, Problem::TooLarge),
        Turn::Binary => return stop(changed, Problem::Binary),
        Turn::Text(buf) => buf,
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
    use crate::workspace::{stats, write_index, IndexOpts};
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
    fn search_counts_a_change_within_the_same_second() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        put(root, "a.txt", b"needle one\n");
        let index = dir.path().join("index.jsonl");
        let opts = IndexOpts {
            names: &[],
            except: &[],
            hidden: false,
            max_files: None,
            cancel: &CancelToken::new(),
        };
        write_index(root, &index, &opts).unwrap();
        // The same length: only the nanosecond the index kept tells these two writes apart.
        put(root, "a.txt", b"needle two\n");
        let o = search(
            &index,
            &query("needle"),
            &SearchOpts {
                jobs: 1,
                ..Default::default()
            },
            &CancelToken::new(),
        )
        .unwrap();
        assert_eq!(o.summary.changed, 1);
        assert_eq!(o.hits.len(), 1);
    }

    #[test]
    fn search_with_progress_finishes_every_entry() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        put(root, "a.txt", b"needle one\n");
        put(root, "b.txt", b"nothing\n");
        put(root, "c.txt", b"needle two\n");
        let index = dir.path().join("index.jsonl");
        let opts = IndexOpts {
            names: &[],
            except: &[],
            hidden: false,
            max_files: None,
            cancel: &CancelToken::new(),
        };
        write_index(root, &index, &opts).unwrap();
        let progress = Progress::default();
        let o = search_with_progress(
            &index,
            &query("needle"),
            &SearchOpts {
                jobs: 2,
                ..Default::default()
            },
            Some(&progress),
            &CancelToken::new(),
        )
        .unwrap();
        assert_eq!(o.hits.len(), 2);
        assert_eq!(progress.total(), 3);
        assert_eq!(progress.done(), 3);
        assert_eq!(progress.fraction(), 1.0);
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
