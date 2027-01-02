//! The corpus manifest: the file that indexes a folder of many small files, and the comparisons
//! of that index with the folder as it is now, or with another index.

use std::cmp::Ordering;
use std::collections::BTreeMap;
use std::fs::{self, File};
use std::io::{self, BufRead, BufReader, BufWriter, Write};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};

use crate::find_files::wildcard;
use crate::jobs::CancelToken;

use super::{mtime_ns, mtime_secs};

const FORMAT: &str = "verilume-workspace";
/// What this build writes. Version 1 has no `mtime_ns`; version 3 records the symbolic-link policy
/// in `follow_links`; version 4 may end with a `trailer` record naming the `--max` that stopped the
/// walk. Older versions are still read (see `Manifest::open`); a newer one is refused by number
/// rather than read as if the missing record were no record.
const VERSION: u32 = 4;
/// The oldest manifest version this build can read.
const MIN_VERSION: u32 = 1;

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

fn ours(name: &str) -> bool {
    name.ends_with(".verilume.tmp") || name.ends_with(".bigtext.tmp") || name.ends_with(".bak.tmp")
}

/// The key that orders manifest entries the way the walk writes them: every folder's files first,
/// then its subfolders by name, depth first. A plain byte sort of the paths is not this order,
/// because a folder's name is a prefix of the paths inside it (`a` and `a-b` sort the other way).
/// Comparing two paths by these keys is what lets a refresh merge the index with a fresh walk.
pub fn walk_key(path: &str) -> String {
    let mut key = String::with_capacity(path.len() + 4);
    let mut dirs = path.split('/');
    let file = dirs.next_back().unwrap_or("");
    for d in dirs {
        key.push('\u{1}');
        key.push_str(d);
        key.push('\u{0}');
    }
    key.push('\u{0}');
    key.push_str(file);
    key
}

/// The manifest's first line.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct Header {
    pub format: String,
    pub version: u32,
    pub root: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub created: Option<u64>,
    #[serde(default, skip_serializing_if = "is_false")]
    pub follow_links: bool,
}

/// The last record of a manifest, written only when `--max` ended the walk. It has to come last:
/// the header is line 1 and is written before the first folder is read, so only the walk can say
/// whether it stopped early. A manifest carrying this record is not the whole folder, and a reader
/// that cannot see it must not answer as though it were.
#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct Trailer {
    /// How many files the walk had indexed when `--max` stopped it.
    pub capped: u64,
}

/// The record as it sits on its line: `{"trailer":{"capped":4}}`. Naming the record is what lets a
/// reader tell it from an entry, rather than relying on a rule about the last line.
#[derive(Serialize, Deserialize)]
struct TrailerLine {
    trailer: Trailer,
}

fn is_false(v: &bool) -> bool {
    !*v
}

/// One indexed file, with a path relative to the manifest root and `/` separators. Version 1
/// manifests have no `mtime_ns`, so a same-second change cannot be seen in them.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct Entry {
    pub path: String,
    pub size: u64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mtime: Option<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mtime_ns: Option<u64>,
}

impl Entry {
    pub fn stamp(&self) -> Stamp {
        Stamp {
            size: self.size,
            mtime: self.mtime,
            mtime_ns: self.mtime_ns,
        }
    }
}

/// What the index knows about one file, and what the folder says now: the pair every comparison of
/// an index with a folder, or with another index, works from.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize)]
pub struct Stamp {
    pub size: u64,
    pub mtime: Option<u64>,
    pub mtime_ns: Option<u64>,
}

impl Stamp {
    /// What the file on disk is right now.
    pub fn of(md: &fs::Metadata) -> Stamp {
        Stamp {
            size: md.len(),
            mtime: mtime_secs(md),
            mtime_ns: mtime_ns(md),
        }
    }

    /// Whether two stamps describe a different file. The nanoseconds decide when both sides have
    /// them; a version 1 index, which has none, falls back to whole seconds. A file with no
    /// timestamp at all is taken to be the same as itself.
    pub fn differs(&self, other: &Stamp) -> bool {
        if self.size != other.size {
            return true;
        }
        match (self.mtime_ns, other.mtime_ns) {
            (Some(a), Some(b)) => a != b,
            _ => match (self.mtime, other.mtime) {
                (Some(a), Some(b)) => a != b,
                _ => false,
            },
        }
    }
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

/// Writes a manifest for `dir` to `dest` atomically. The walk skips hidden folders unless asked
/// for them, applies the same `--names`/`--except` masks as the other folder tools, and orders
/// names within each folder so the manifest is stable across runs.
pub fn write_index(dir: &Path, dest: &Path, opts: &IndexOpts) -> io::Result<IndexSummary> {
    write_index_with_links(dir, dest, opts, false)
}

/// Like [`write_index`], with directory links followed when `follow_links` is true. The header
/// records the choice so a later refresh follows the same policy.
pub fn write_index_with_links(
    dir: &Path,
    dest: &Path,
    opts: &IndexOpts,
    follow_links: bool,
) -> io::Result<IndexSummary> {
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
    // An index is as large as the folder it lists, which is a number nobody agreed to.
    let mut w = BufWriter::new(crate::decompress::guarded(&temp, file));
    let summary = match write_index_to_root(
        &root,
        &mut w,
        opts,
        skip_rel.as_deref(),
        Some(dest_abs.as_path()),
        follow_links,
    ) {
        Ok(s) => s,
        Err(e) => {
            drop(w);
            let _ = fs::remove_file(&temp);
            return Err(e);
        }
    };
    commit_temp(temp, dest, w)?;
    Ok(summary)
}

/// Flushes, syncs and moves the temporary file onto its target, so a reader either sees the whole
/// new manifest or the old one. The temp file is gone either way.
fn commit_temp(
    temp: PathBuf,
    dest: &Path,
    mut w: BufWriter<crate::decompress::SpaceGuard<File>>,
) -> io::Result<()> {
    if let Err(e) = w.flush() {
        drop(w);
        let _ = fs::remove_file(&temp);
        return Err(e);
    }
    let guard = match w.into_inner() {
        Ok(g) => g,
        Err(e) => {
            let _ = fs::remove_file(&temp);
            return Err(e.into_error());
        }
    };
    // The guard owns the handle, so the file to bring to the disk is the one it is watching.
    if let Err(e) = guard.inner().sync_all() {
        drop(guard);
        let _ = fs::remove_file(&temp);
        return Err(e);
    }
    drop(guard);
    crate::save::finalize(&temp, dest, false).map_err(io::Error::other)
}

fn write_index_to_root<W: Write>(
    root: &Path,
    w: &mut W,
    opts: &IndexOpts,
    skip_rel: Option<&Path>,
    skip_abs: Option<&Path>,
    follow_links: bool,
) -> io::Result<IndexSummary> {
    write_header(w, root, follow_links)?;
    let mut walk = Walker::new(root, opts, skip_rel, skip_abs, follow_links);
    while let Some(entry) = walk.next()? {
        write_entry(w, &entry)?;
    }
    if walk.summary.capped {
        write_trailer(w, walk.summary.files)?;
    }
    Ok(walk.summary)
}

/// Records that the walk stopped early. A capped index is written on purpose, so the fact sits in
/// the file and not only in the run's stderr, which nobody re-reads before `stats`.
fn write_trailer<W: Write>(w: &mut W, files: u64) -> io::Result<()> {
    let line = TrailerLine {
        trailer: Trailer { capped: files },
    };
    serde_json::to_writer(&mut *w, &line).map_err(io::Error::other)?;
    w.write_all(b"\n")
}

fn write_header<W: Write>(w: &mut W, root: &Path, follow_links: bool) -> io::Result<()> {
    let header = Header {
        format: FORMAT.into(),
        version: VERSION,
        root: root.to_string_lossy().into_owned(),
        created: SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .ok()
            .map(|d| d.as_secs()),
        follow_links,
    };
    serde_json::to_writer(&mut *w, &header).map_err(io::Error::other)?;
    w.write_all(b"\n")
}

/// One folder on the walk stack. With `--follow-links` its canonical path and the chain of
/// canonical folders above it are carried along, so a link back to any of them is skipped
/// instead of walked forever. A chain, not just a prefix test, is what catches two sibling
/// links that chase each other.
struct DirWork {
    path: PathBuf,
    canon: Option<PathBuf>,
    ancestors: Option<Arc<Ancestor>>,
}

struct Ancestor {
    canon: PathBuf,
    parent: Option<Arc<Ancestor>>,
}

fn is_ancestor(anc: &Option<Arc<Ancestor>>, target: &Path) -> bool {
    let mut at = anc.as_deref();
    while let Some(a) = at {
        if a.canon == target {
            return true;
        }
        at = a.parent.as_deref();
    }
    false
}

struct QueuedFile {
    path: PathBuf,
    md: fs::Metadata,
}

/// Walks a folder in the order a manifest stores its entries, one file at a time: every folder's
/// files by name, then its subfolders by name, depth first. Nothing about the folder is held in
/// memory beyond the folder being read, so a refresh of a million files costs a folder's names.
/// Directory links are never walked unless `follow_links` is set; file links are listed only when
/// their resolved target stays inside the root.
struct Walker<'a> {
    root: &'a Path,
    opts: &'a IndexOpts<'a>,
    follow_links: bool,
    skip_rel: Option<PathBuf>,
    skip_abs: Option<PathBuf>,
    stack: Vec<DirWork>,
    files: Vec<QueuedFile>,
    summary: IndexSummary,
    done: bool,
}

impl<'a> Walker<'a> {
    fn new(
        root: &'a Path,
        opts: &'a IndexOpts<'a>,
        skip_rel: Option<&Path>,
        skip_abs: Option<&Path>,
        follow_links: bool,
    ) -> Walker<'a> {
        Walker {
            root,
            opts,
            follow_links,
            skip_rel: skip_rel.map(Path::to_path_buf),
            skip_abs: skip_abs.map(Path::to_path_buf),
            stack: vec![DirWork {
                path: root.to_path_buf(),
                canon: follow_links.then(|| root.to_path_buf()),
                ancestors: None,
            }],
            files: Vec::new(),
            summary: IndexSummary {
                root: root.to_path_buf(),
                excluded: vec![0; opts.except.len()],
                ..Default::default()
            },
            done: false,
        }
    }

    /// The next file, or `None` when the folder is walked, cancelled or cut by `--max`.
    fn next(&mut self) -> io::Result<Option<Entry>> {
        loop {
            if self.done {
                return Ok(None);
            }
            if let Some(max) = self.opts.max_files {
                if self.summary.files >= max {
                    self.summary.capped = true;
                    self.done = true;
                    return Ok(None);
                }
            }
            if self.opts.cancel.is_cancelled() {
                self.summary.cancelled = true;
                self.done = true;
                return Ok(None);
            }
            let Some(file) = self.files.pop() else {
                let Some(d) = self.stack.pop() else {
                    self.done = true;
                    return Ok(None);
                };
                self.open(&d)?;
                continue;
            };
            if let Some(entry) = self.entry(&file) {
                self.summary.files += 1;
                self.summary.bytes += entry.size;
                return Ok(Some(entry));
            }
        }
    }

    /// Reads one folder: its files queue up for `next` and its subfolders go on the stack, so the
    /// stack's top is always the next folder the walk descends into.
    fn open(&mut self, d: &DirWork) -> io::Result<()> {
        let rd = match fs::read_dir(&d.path) {
            Ok(rd) => rd,
            Err(e) if d.path == self.root => return Err(e),
            Err(_) => {
                self.summary.unreadable += 1;
                return Ok(());
            }
        };
        let mut entries = Vec::new();
        for e in rd {
            match e {
                Ok(e) => entries.push(e),
                Err(_) => self.summary.unreadable += 1,
            }
        }
        entries.sort_by_key(|e| e.file_name());
        let mut subdirs = Vec::new();
        let mut files = Vec::new();
        for e in entries {
            let name = e.file_name().to_string_lossy().into_owned();
            let Ok(t) = e.file_type() else {
                self.summary.unreadable += 1;
                continue;
            };
            let path = e.path();
            let is_link = t.is_symlink();
            let mut is_dir = t.is_dir();
            let mut is_file = t.is_file();
            let mut resolved: Option<PathBuf> = None;
            let mut link_md: Option<fs::Metadata> = None;
            if is_link {
                let target = match fs::canonicalize(&path) {
                    Ok(target) => target,
                    Err(_) => {
                        self.summary.unreadable += 1;
                        continue;
                    }
                };
                if self.skip_abs.as_deref() == Some(target.as_path()) {
                    continue;
                }
                if !target.starts_with(self.root) {
                    let outside_dir = fs::metadata(&target).map(|m| m.is_dir()).unwrap_or(false);
                    if self.follow_links && outside_dir {
                        return Err(io::Error::new(
                            io::ErrorKind::InvalidInput,
                            format!(
                                "{}: symbolic link leads outside the workspace root {}",
                                path.display(),
                                self.root.display()
                            ),
                        ));
                    }
                    continue;
                }
                let md = match fs::metadata(&target) {
                    Ok(md) => md,
                    Err(_) => {
                        self.summary.unreadable += 1;
                        continue;
                    }
                };
                is_dir = md.is_dir();
                is_file = md.is_file();
                link_md = Some(md);
                resolved = Some(target);
            }
            let asked =
                || self.opts.names.is_empty() || self.opts.names.iter().any(|p| wildcard(p, &name));
            let walked = self.opts.hidden || !name.starts_with('.');
            let fits = self.opts.except.iter().position(|p| wildcard(p, &name));
            if let Some(k) = fits.filter(|_| if is_dir { walked } else { asked() }) {
                self.summary.excluded[k] += 1;
                continue;
            }
            if is_dir {
                if !walked || (is_link && !self.follow_links) {
                    continue;
                }
                let canon = if self.follow_links {
                    let target = match resolved {
                        Some(target) => target,
                        None => match fs::canonicalize(&path) {
                            Ok(target) => target,
                            Err(_) => {
                                self.summary.unreadable += 1;
                                continue;
                            }
                        },
                    };
                    if d.canon.as_deref() == Some(target.as_path())
                        || is_ancestor(&d.ancestors, &target)
                    {
                        continue;
                    }
                    Some(target)
                } else {
                    None
                };
                let ancestors = if self.follow_links {
                    d.canon.as_ref().map(|c| {
                        Arc::new(Ancestor {
                            canon: c.clone(),
                            parent: d.ancestors.clone(),
                        })
                    })
                } else {
                    None
                };
                subdirs.push(DirWork {
                    path,
                    canon,
                    ancestors,
                });
            } else if is_file && asked() {
                if let Ok(rel) = path.strip_prefix(self.root) {
                    if self.skip_rel.as_deref().is_some_and(|skip| skip == rel) {
                        continue;
                    }
                }
                if ours(&name) {
                    continue;
                }
                let md = match link_md {
                    Some(md) => md,
                    None => match e.metadata() {
                        Ok(md) => md,
                        Err(_) => {
                            self.summary.unreadable += 1;
                            continue;
                        }
                    },
                };
                files.push(QueuedFile { path, md });
            }
        }
        for s in subdirs.into_iter().rev() {
            self.stack.push(s);
        }
        self.files = files;
        self.files.reverse(); // `next` pops, so the last name comes off first
        Ok(())
    }

    /// One queued file as a manifest entry, or `None` when it is a file of Verilume's own or the
    /// manifest being written.
    fn entry(&self, file: &QueuedFile) -> Option<Entry> {
        let rel = file.path.strip_prefix(self.root).ok()?;
        Some(Entry {
            path: rel_string(rel),
            size: file.md.len(),
            mtime: mtime_secs(&file.md),
            mtime_ns: mtime_ns(&file.md),
        })
    }
}

/// What one path of a comparison turned out to be. `same` is counted and never listed as a row.
/// The audit's own vocabulary is separate, in `AuditStatus`, because a comparison of an index with a
/// folder reports whether each path moved, while an audit opens files and reports what is wrong in
/// them; `SearchSummary::skipped_binary` is the search-side count of files it declined to open.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Status {
    /// The index names a file the folder no longer has, or the newer index dropped the path.
    Removed,
    /// The folder has a file the index does not name, or the newer index added the path.
    Added,
    /// Both sides name the file and its size or modification time differs.
    Changed,
    /// Both sides name the file and it matches.
    Same,
    /// The file the index names could not be read at all (permission, or it is not a file).
    Unreadable,
    /// The index is complete up to `--max`, and this path fell past the cut.
    OverLimit,
    /// The index names a file the folder does not have, found by checking entries one by one.
    Missing,
}

/// One path of a comparison, with both sides' size and modification time.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Change {
    pub path: String,
    pub status: Status,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub from: Option<Stamp>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub to: Option<Stamp>,
}

/// The counts of a refresh or a difference, and the rows that explain them. The counts cover the
/// whole comparison; only the rows stop at `--limit`, which is what `truncated` says.
#[derive(Clone, Debug, Default)]
pub struct Diff {
    pub root: PathBuf,
    pub added: u64,
    pub removed: u64,
    pub changed: u64,
    pub same: u64,
    pub missing: u64,
    pub unreadable: u64,
    pub over_limit: u64,
    /// The walk reached `--max`, so the new index is not the whole folder.
    pub capped: bool,
    /// An index in this comparison stopped at a `--max` of N, so the counts below cannot see past
    /// N: a refresh names the file it wrote, `diff` names one it read. Without this a partial index
    /// and an empty folder both read as `removed`, and a partial one beside a full index as growth.
    pub partial: Option<u64>,
    pub truncated: bool,
    pub rows: Vec<Change>,
}

impl Diff {
    /// Everything but `same`: this is what makes a command exit 1 rather than 0.
    pub fn findings(&self) -> u64 {
        self.added + self.removed + self.changed + self.missing + self.unreadable + self.over_limit
    }

    fn add(
        &mut self,
        limit: usize,
        status: Status,
        path: &str,
        from: Option<Stamp>,
        to: Option<Stamp>,
    ) {
        match status {
            Status::Added => self.added += 1,
            Status::Removed => self.removed += 1,
            Status::Changed => self.changed += 1,
            Status::Same => self.same += 1,
            Status::Missing => self.missing += 1,
            Status::Unreadable => self.unreadable += 1,
            Status::OverLimit => self.over_limit += 1,
        }
        if status == Status::Same {
            return;
        }
        if self.rows.len() >= limit {
            self.truncated = true;
            return;
        }
        self.rows.push(Change {
            path: path.to_string(),
            status,
            from,
            to,
        });
    }
}

/// Options for refreshing an index in place. The same folder filters `workspace index` takes, plus
/// the folder to point the index at when it moved.
pub struct RefreshOpts<'a> {
    pub names: &'a [String],
    pub except: &'a [String],
    pub hidden: bool,
    pub max_files: Option<u64>,
    /// Rebase the index onto this folder instead of the one its header names.
    pub root: Option<&'a Path>,
    /// How many rows to keep.
    pub limit: usize,
    pub cancel: &'a CancelToken,
}

impl<'a> RefreshOpts<'a> {
    pub fn new(cancel: &'a CancelToken) -> RefreshOpts<'a> {
        RefreshOpts {
            names: &[],
            except: &[],
            hidden: false,
            max_files: None,
            root: None,
            limit: crate::workspace::DEFAULT_LIMIT,
            cancel,
        }
    }
}

/// A manifest path is a relative name inside the root: no parent step, no root or drive prefix.
/// Rejecting anything else keeps a hand-edited or hostile manifest from reaching outside the root
/// through search, audit, difference or refresh.
fn safe_rel(path: &str) -> bool {
    if path.is_empty() || path.contains('\\') {
        return false;
    }
    let mut normal = 0;
    for c in Path::new(path).components() {
        if matches!(c, std::path::Component::Normal(_)) {
            normal += 1;
        } else {
            return false;
        }
    }
    normal > 0
}

/// Streaming reader for a manifest.
pub struct Manifest {
    path: PathBuf,
    reader: BufReader<File>,
    header: Header,
    line_no: usize,
    /// Set when the stream has read the trailer, so `None` means either a whole folder or a file
    /// nobody has read to the end yet. `capped` answers only after `next_entry` returns `None`.
    trailer: Option<Trailer>,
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
            if !(MIN_VERSION..=VERSION).contains(&h.version) {
                return Err(bad(
                    path,
                    format!(
                        "workspace manifest version {} is not supported (this build reads {} to {})",
                        h.version, MIN_VERSION, VERSION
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
            trailer: None,
        })
    }

    pub fn header(&self) -> &Header {
        &self.header
    }

    pub fn root(&self) -> PathBuf {
        PathBuf::from(&self.header.root)
    }

    /// The `--max` that ended the walk, once the entries have been read to the end. `None` means
    /// the manifest names the whole folder, or that the read has not reached the last record yet.
    pub fn capped(&self) -> Option<u64> {
        self.trailer.map(|t| t.capped)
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
            let text = line.trim();
            let entry: Entry = match serde_json::from_str(text) {
                Ok(e) => e,
                // A line that is not an entry gets exactly one other reading: the trailer, which
                // ends the file. Everything else keeps the entry error, because a damaged line is
                // the thing a person has to be told about and must not look like the end.
                Err(e) => match serde_json::from_str::<TrailerLine>(text) {
                    Ok(t) => {
                        self.trailer = Some(t.trailer);
                        return Ok(None);
                    }
                    Err(_) => {
                        return Err(bad(
                            &self.path,
                            format!("line {}: not a workspace entry: {e}", self.line_no),
                        ))
                    }
                },
            };
            if !safe_rel(&entry.path) {
                return Err(bad(
                    &self.path,
                    format!(
                        "line {}: path {:?} leaves the workspace root",
                        self.line_no, entry.path
                    ),
                ));
            }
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
    /// The `--max` that ended the indexing walk, so these counts cover part of the folder and not
    /// all of it. Read from the manifest, not from the run: `stats` never saw the walk.
    pub partial: Option<u64>,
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
        partial: m.capped(),
    })
}

/// Brings an index up to date with its folder and says what the folder did meanwhile. The new
/// index is written beside the old one and moved over only once it is complete, so an interrupted
/// refresh leaves the old index usable. A folder that moved or was renamed is an error unless
/// `opts.root` names the new place: silently following a stale path would index the wrong folder.
pub fn refresh(index: &Path, opts: &RefreshOpts) -> io::Result<Diff> {
    refresh_with_links(index, opts, false)
}

/// Like [`refresh`], following directory links when `follow_links` is true or the existing
/// manifest's header says it already did.
pub fn refresh_with_links(
    index: &Path,
    opts: &RefreshOpts,
    follow_links: bool,
) -> io::Result<Diff> {
    if index.is_dir() {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            format!("{} is a folder, not a manifest file", index.display()),
        ));
    }
    let mut old = Manifest::open(index)?;
    let follow_links = follow_links || old.header().follow_links;
    let named = old.root();
    let root = match opts.root {
        Some(dir) => fs::canonicalize(dir)
            .map_err(|e| io::Error::new(e.kind(), format!("{}: {e}", dir.display())))?,
        None => fs::canonicalize(&named).map_err(|_| {
            io::Error::new(
                io::ErrorKind::NotFound,
                format!(
                    "{}: the folder this index names, {}, is no longer there; pass --root DIR \
                     if the folder moved or was renamed",
                    index.display(),
                    named.display()
                ),
            )
        })?,
    };
    // An index kept inside its own folder must not list itself.
    let index_abs = fs::canonicalize(index).ok();
    let skip_rel = index_abs
        .as_deref()
        .and_then(|abs| abs.strip_prefix(&root).ok().map(Path::to_path_buf));
    let io_opts = IndexOpts {
        names: opts.names,
        except: opts.except,
        hidden: opts.hidden,
        max_files: opts.max_files,
        cancel: opts.cancel,
    };
    let temp = crate::save::temp_path_for(index);
    let file = crate::save::create_temp(&temp, index)?;
    // A refresh rewrites the whole index, so the walk is what fills the volume, not the file it
    // replaces.
    let mut w = BufWriter::new(crate::decompress::guarded(&temp, file));
    let mut diff = Diff {
        root: root.clone(),
        ..Default::default()
    };
    if let Err(e) = refresh_into(
        index,
        &root,
        &mut old,
        &mut w,
        &io_opts,
        skip_rel.as_deref(),
        index_abs.as_deref(),
        follow_links,
        opts.limit,
        &mut diff,
    ) {
        drop(w);
        let _ = fs::remove_file(&temp);
        return Err(e);
    }
    commit_temp(temp, index, w)?;
    Ok(diff)
}

/// Which side of the merge a path belongs to.
enum Side {
    First,
    Second,
    Both,
}

/// Merges the old index with a fresh walk of the folder. Both sides arrive in the order the index
/// stores, so one pass over the two of them classifies every path and memory stays with the folder
/// being read, not with the number of files.
#[allow(clippy::too_many_arguments)]
fn refresh_into(
    index: &Path,
    root: &Path,
    old: &mut Manifest,
    w: &mut BufWriter<crate::decompress::SpaceGuard<File>>,
    opts: &IndexOpts,
    skip_rel: Option<&Path>,
    skip_abs: Option<&Path>,
    follow_links: bool,
    limit: usize,
    diff: &mut Diff,
) -> io::Result<()> {
    write_header(w, root, follow_links)?;
    let mut walk = Walker::new(root, opts, skip_rel, skip_abs, follow_links);
    let mut last_key: Option<String> = None;
    let mut disk = walk.next()?;
    let mut held = next_ordered(old, &mut last_key)?;
    loop {
        if walk.summary.cancelled {
            return Err(io::Error::new(
                io::ErrorKind::Interrupted,
                format!("{}: the refresh was cancelled", index.display()),
            ));
        }
        let side = match (&disk, &held) {
            (None, None) => break,
            (Some(_), None) => Side::First,
            (None, Some(_)) => Side::Second,
            (Some(d), Some(x)) => match walk_key(&d.path).cmp(&walk_key(&x.path)) {
                Ordering::Less => Side::First,
                Ordering::Greater => Side::Second,
                Ordering::Equal => Side::Both,
            },
        };
        match side {
            Side::First => {
                let d = disk.as_ref().unwrap();
                diff.add(limit, Status::Added, &d.path, None, Some(d.stamp()));
                write_entry(w, d)?;
                disk = walk.next()?;
            }
            Side::Second => {
                // Past a --max cut the file is still in the folder, only left out of the index.
                let x = held.as_ref().unwrap();
                let status = if walk.summary.capped {
                    Status::OverLimit
                } else {
                    Status::Removed
                };
                diff.add(limit, status, &x.path, Some(x.stamp()), None);
                held = next_ordered(old, &mut last_key)?;
            }
            Side::Both => {
                let (d, x) = (disk.as_ref().unwrap(), held.as_ref().unwrap());
                let (from, to) = (x.stamp(), d.stamp());
                let status = if from.differs(&to) {
                    Status::Changed
                } else {
                    Status::Same
                };
                diff.add(limit, status, &d.path, Some(from), Some(to));
                write_entry(w, d)?;
                disk = walk.next()?;
                held = next_ordered(old, &mut last_key)?;
            }
        }
    }
    diff.capped = walk.summary.capped;
    // A refresh that stopped early writes the same record the readers below expect, so the index on
    // disk never claims more of the folder than it names. The number is the new file's own, not the
    // old one's: a full walk here settles what the old index had left out.
    diff.partial = walk.summary.capped.then_some(walk.summary.files);
    if walk.summary.capped {
        write_trailer(w, walk.summary.files)?;
    }
    Ok(())
}

/// The next entry of an index, insisting on the order a manifest stores: a file that sorts before
/// the one before it means the index was edited or written by something else, and merging with it
/// would invent changes.
fn next_ordered(old: &mut Manifest, last_key: &mut Option<String>) -> io::Result<Option<Entry>> {
    let Some(entry) = old.next_entry()? else {
        return Ok(None);
    };
    let key = walk_key(&entry.path);
    if last_key.as_ref().is_some_and(|before| *before >= key) {
        return Err(bad(
            &old.path,
            format!(
                "line {} ({}) is not in the order Verilume writes an index; \
                 index the folder again",
                old.line_no, entry.path
            ),
        ));
    }
    *last_key = Some(key);
    Ok(Some(entry))
}

fn write_entry<W: Write>(w: &mut W, entry: &Entry) -> io::Result<()> {
    serde_json::to_writer(&mut *w, entry).map_err(io::Error::other)?;
    w.write_all(b"\n")
}

/// Compares two indexes: what `b` added, dropped and saw change since `a`. Both are streamed, so
/// comparing a million-entry pair costs two entries of memory. `a` is the older index, so a path
/// only it names comes out `removed`.
pub fn diff_manifests(a: &Path, b: &Path, limit: usize, cancel: &CancelToken) -> io::Result<Diff> {
    let mut older = Manifest::open(a)?;
    let mut newer = Manifest::open(b)?;
    // `a` is the side the difference is read from, so its root names the comparison.
    let mut diff = Diff {
        root: older.root(),
        ..Default::default()
    };
    let mut last_older = None;
    let mut last_newer = None;
    let mut left = next_ordered(&mut older, &mut last_older)?;
    let mut right = next_ordered(&mut newer, &mut last_newer)?;
    loop {
        if cancel.is_cancelled() {
            return Err(io::Error::new(
                io::ErrorKind::Interrupted,
                "the difference was cancelled",
            ));
        }
        let side = match (&left, &right) {
            (None, None) => break,
            (Some(_), None) => Side::First,
            (None, Some(_)) => Side::Second,
            (Some(x), Some(y)) => match walk_key(&x.path).cmp(&walk_key(&y.path)) {
                Ordering::Less => Side::First,
                Ordering::Greater => Side::Second,
                Ordering::Equal => Side::Both,
            },
        };
        match side {
            Side::First => {
                let x = left.as_ref().unwrap();
                let from = x.stamp();
                diff.add(limit, Status::Removed, &x.path, Some(from), None);
                left = next_ordered(&mut older, &mut last_older)?;
            }
            Side::Second => {
                let y = right.as_ref().unwrap();
                let to = y.stamp();
                diff.add(limit, Status::Added, &y.path, None, Some(to));
                right = next_ordered(&mut newer, &mut last_newer)?;
            }
            Side::Both => {
                let (x, y) = (left.as_ref().unwrap(), right.as_ref().unwrap());
                let (from, to) = (x.stamp(), y.stamp());
                let status = if from.differs(&to) {
                    Status::Changed
                } else {
                    Status::Same
                };
                diff.add(limit, status, &y.path, Some(from), Some(to));
                left = next_ordered(&mut older, &mut last_older)?;
                right = next_ordered(&mut newer, &mut last_newer)?;
            }
        }
    }
    // Either side being capped stops this comparison from seeing the files past it. The line the
    // person reads names the number rather than the side: which index is short is in its trailer.
    diff.partial = older.capped().or(newer.capped());
    Ok(diff)
}

/// Checks an index against the folder as it is now, one entry at a time: no walk, so nothing new
/// turns up. Use `refresh` to find the files the index never saw.
pub fn diff_disk(index: &Path, limit: usize, cancel: &CancelToken) -> io::Result<Diff> {
    let mut m = Manifest::open(index)?;
    let named = m.root();
    let root = fs::canonicalize(&named).map_err(|e| {
        io::Error::new(
            e.kind(),
            format!(
                "{}: the folder this index names, {}, is no longer there: {e}",
                index.display(),
                named.display()
            ),
        )
    })?;
    let mut diff = Diff {
        root: root.clone(),
        ..Default::default()
    };
    while let Some(entry) = m.next_entry()? {
        if cancel.is_cancelled() {
            return Err(io::Error::new(
                io::ErrorKind::Interrupted,
                "the difference was cancelled",
            ));
        }
        let from = entry.stamp();
        let path = root.join(&entry.path);
        let resolved = match fs::canonicalize(&path) {
            Ok(r) => r,
            Err(e) if e.kind() == io::ErrorKind::NotFound => {
                diff.add(limit, Status::Missing, &entry.path, Some(from), None);
                continue;
            }
            Err(_) => {
                diff.add(limit, Status::Unreadable, &entry.path, Some(from), None);
                continue;
            }
        };
        if !resolved.starts_with(&root) {
            diff.add(limit, Status::Unreadable, &entry.path, Some(from), None);
            continue;
        }
        match fs::metadata(&resolved) {
            Ok(md) if md.is_file() => {
                let to = Stamp::of(&md);
                let status = if from.differs(&to) {
                    Status::Changed
                } else {
                    Status::Same
                };
                diff.add(limit, status, &entry.path, Some(from), Some(to));
            }
            // A folder or a socket where the index named a file.
            Ok(_) => diff.add(limit, Status::Missing, &entry.path, Some(from), None),
            Err(e) if e.kind() == io::ErrorKind::NotFound => {
                diff.add(limit, Status::Missing, &entry.path, Some(from), None)
            }
            // A permission or an I/O error: the file may well be there and unchanged.
            Err(_) => diff.add(limit, Status::Unreadable, &entry.path, Some(from), None),
        }
    }
    // The index decided which files to check, so a capped index leaves the rest of the folder
    // unexamined rather than unseen: "nothing changed" would be the wrong comfort.
    diff.partial = m.capped();
    Ok(diff)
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
        assert_eq!(s.unused_except(opts.except).len(), 0);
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
    fn writes_the_current_version_and_reads_older_versions() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        put(root, "one.txt", b"one\n");
        let index = dir.path().join("index.jsonl");
        let opts = IndexOpts {
            names: &[],
            except: &[],
            hidden: false,
            max_files: None,
            cancel: &CancelToken::new(),
        };
        write_index(root, &index, &opts).unwrap();
        let lines: Vec<String> = fs::read_to_string(&index)
            .unwrap()
            .lines()
            .map(str::to_string)
            .collect();
        let head: serde_json::Value = serde_json::from_str(&lines[0]).unwrap();
        assert_eq!(head["version"], 4, "{}", lines[0]);
        assert!(head.get("follow_links").is_none(), "{}", lines[0]);
        let rec: serde_json::Value = serde_json::from_str(&lines[1]).unwrap();
        assert_eq!(rec["path"], "one.txt");
        assert_eq!(rec["size"], 4);
        assert!(rec["mtime_ns"].is_number(), "{rec}");

        // A version 1 manifest, whose entries carry no nanoseconds, still opens and reads.
        let root_s = head["root"].as_str().unwrap();
        fs::write(
            &index,
            format!(
                "{{\"format\":\"verilume-workspace\",\"version\":1,\"root\":\"{root_s}\"}}\n\
                 {{\"path\":\"one.txt\",\"size\":4,\"mtime\":1700000000}}\n"
            ),
        )
        .unwrap();
        let mut m = Manifest::open(&index).unwrap();
        assert_eq!(m.header().version, 1);
        let e = m.next_entry().unwrap().unwrap();
        assert_eq!(e.mtime, Some(1_700_000_000));
        assert_eq!(e.mtime_ns, None);
        assert!(m.next_entry().unwrap().is_none());
    }

    #[test]
    fn a_version_newer_than_this_build_is_refused() {
        let dir = tempfile::tempdir().unwrap();
        let index = dir.path().join("index.jsonl");
        fs::write(
            &index,
            "{\"format\":\"verilume-workspace\",\"version\":9,\"root\":\"/nowhere\"}\n",
        )
        .unwrap();
        let err = Manifest::open(&index).err().unwrap();
        assert_eq!(err.kind(), io::ErrorKind::InvalidData);
        assert!(
            err.to_string().contains("version 9 is not supported"),
            "{err}"
        );
    }

    #[test]
    fn entries_follow_the_walk_order_not_a_plain_sort() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        put(root, "a.txt", b"file\n");
        put(root, "a/y.txt", b"in a\n");
        put(root, "a-b/x.txt", b"in a-b\n");
        put(root, "a/b/z.txt", b"deeper\n");
        let index = dir.path().join("index.jsonl");
        let opts = IndexOpts {
            names: &[],
            except: &[],
            hidden: false,
            max_files: None,
            cancel: &CancelToken::new(),
        };
        write_index(root, &index, &opts).unwrap();
        let mut m = Manifest::open(&index).unwrap();
        let mut paths = Vec::new();
        while let Some(e) = m.next_entry().unwrap() {
            paths.push(e.path);
        }
        // Every folder's files come first, then its subfolders by name, depth first.
        assert_eq!(paths, vec!["a.txt", "a/y.txt", "a/b/z.txt", "a-b/x.txt"]);
        let mut plain = paths.clone();
        plain.sort();
        assert_ne!(plain, paths, "a plain byte sort is not the walk order");
        for w in paths.windows(2) {
            assert!(walk_key(&w[0]) < walk_key(&w[1]), "{w:?}");
        }
    }

    #[test]
    fn refresh_reports_added_removed_and_changed_and_repeats_cleanly() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().join("corpus");
        put(&root, "same.txt", b"same\n");
        put(&root, "edit.txt", b"one\n");
        put(&root, "gone.txt", b"bye\n");
        put(&root, "sub/keep.txt", b"keep\n");
        let index = dir.path().join("index.jsonl");
        let cancel = CancelToken::new();
        let opts = IndexOpts {
            names: &[],
            except: &[],
            hidden: false,
            max_files: None,
            cancel: &cancel,
        };
        write_index(&root, &index, &opts).unwrap();

        // The folder moved on: an edit of the same length, a deletion and a new file.
        put(&root, "edit.txt", b"two\n");
        fs::remove_file(root.join("gone.txt")).unwrap();
        put(&root, "sub/new.txt", b"fresh\n");

        let ropts = RefreshOpts {
            limit: 10,
            ..RefreshOpts::new(&cancel)
        };
        let d = refresh(&index, &ropts).unwrap();
        assert_eq!(
            d.rows
                .iter()
                .map(|c| (c.path.as_str(), c.status))
                .collect::<Vec<_>>(),
            vec![
                ("edit.txt", Status::Changed),
                ("gone.txt", Status::Removed),
                ("sub/new.txt", Status::Added),
            ]
        );
        assert_eq!((d.added, d.removed, d.changed, d.same), (1, 1, 1, 2));
        assert_eq!(
            (d.unreadable, d.over_limit, d.capped, d.truncated),
            (0, 0, false, false)
        );
        // A row carries both sides, so the change can be checked without opening either file.
        let edit = &d.rows[0];
        let (from, to) = (edit.from.unwrap(), edit.to.unwrap());
        assert_eq!((from.size, to.size), (4, 4));
        assert!(from.mtime_ns.is_some() && to.mtime_ns.is_some());
        assert_ne!(from.mtime_ns, to.mtime_ns);

        // The refreshed index is what a full index of the folder holds now.
        let mut after = Vec::new();
        let mut m = Manifest::open(&index).unwrap();
        while let Some(e) = m.next_entry().unwrap() {
            after.push(e.path);
        }
        assert_eq!(
            after,
            vec!["edit.txt", "same.txt", "sub/keep.txt", "sub/new.txt"]
        );
        assert_eq!(
            m.header().root,
            fs::canonicalize(&root).unwrap().display().to_string()
        );

        // Nothing changed since, so the same refresh finds nothing and leaves no temp file.
        let d2 = refresh(&index, &ropts).unwrap();
        assert_eq!(
            (d2.added, d2.removed, d2.changed, d2.same, d2.unreadable),
            (0, 0, 0, 4, 0)
        );
        assert!(d2.rows.is_empty());
        assert!(fs::read_dir(dir.path()).unwrap().all(|e| {
            let n = e.unwrap().file_name().to_string_lossy().into_owned();
            !n.ends_with(".verilume.tmp")
        }));
    }

    #[test]
    fn refresh_walks_the_folder_with_the_options_it_is_given() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().join("corpus");
        put(&root, "keep.md", b"keep\n");
        put(&root, "skip.jsonl", b"skip\n");
        put(&root, ".hidden", b"dot\n");
        let index = dir.path().join("index.jsonl");
        let cancel = CancelToken::new();
        let opts = IndexOpts {
            names: &[],
            except: &[],
            hidden: false,
            max_files: None,
            cancel: &cancel,
        };
        write_index(&root, &index, &opts).unwrap();

        // A refresh that excludes a file leaves it out of the index, which is what `removed` means.
        let except = ["*.jsonl".to_string()];
        let d = refresh(
            &index,
            &RefreshOpts {
                except: &except,
                ..RefreshOpts::new(&cancel)
            },
        )
        .unwrap();
        assert_eq!((d.added, d.removed, d.changed, d.same), (0, 1, 0, 2));
        assert_eq!(d.rows[0].path, "skip.jsonl");
        assert_eq!(d.rows[0].status, Status::Removed);
        let mut m = Manifest::open(&index).unwrap();
        let mut paths = Vec::new();
        while let Some(e) = m.next_entry().unwrap() {
            paths.push(e.path);
        }
        assert_eq!(paths, vec![".hidden", "keep.md"]);

        // `--names` narrows the index the same way: what no longer matches leaves it.
        let names = ["*.md".to_string()];
        let d = refresh(
            &index,
            &RefreshOpts {
                names: &names,
                ..RefreshOpts::new(&cancel)
            },
        )
        .unwrap();
        assert_eq!((d.added, d.removed, d.changed, d.same), (0, 1, 0, 1));
        assert_eq!(d.rows[0].path, ".hidden");
        assert_eq!(d.rows[0].status, Status::Removed);
    }

    #[test]
    fn refresh_refuses_a_folder_that_is_no_longer_there() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().join("corpus");
        put(&root, "a.txt", b"a\n");
        put(&root, "sub/b.txt", b"b\n");
        let index = dir.path().join("index.jsonl");
        let cancel = CancelToken::new();
        let opts = IndexOpts {
            names: &[],
            except: &[],
            hidden: false,
            max_files: None,
            cancel: &cancel,
        };
        write_index(&root, &index, &opts).unwrap();
        let moved = dir.path().join("renamed");
        fs::rename(&root, &moved).unwrap();

        let before = fs::read_to_string(&index).unwrap();
        let err = refresh(&index, &RefreshOpts::new(&cancel)).err().unwrap();
        assert!(err.to_string().contains("is no longer there"), "{err}");
        assert_eq!(
            fs::read_to_string(&index).unwrap(),
            before,
            "the index survives"
        );

        // Naming the new folder rebases the index onto it; the files themselves did not change.
        let d = refresh(
            &index,
            &RefreshOpts {
                root: Some(&moved),
                ..RefreshOpts::new(&cancel)
            },
        )
        .unwrap();
        assert_eq!((d.added, d.removed, d.changed, d.same), (0, 0, 0, 2));
        let m = Manifest::open(&index).unwrap();
        assert_eq!(
            m.header().root,
            fs::canonicalize(&moved).unwrap().display().to_string()
        );
    }

    #[test]
    fn refresh_of_an_unsorted_index_says_so_instead_of_guessing() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().join("corpus");
        put(&root, "a.txt", b"a\n");
        put(&root, "z.txt", b"z\n");
        let index = dir.path().join("index.jsonl");
        let root_abs = fs::canonicalize(&root).unwrap();
        fs::write(
            &index,
            format!(
                "{{\"format\":\"verilume-workspace\",\"version\":1,\"root\":\"{}\"}}\n\
                 {{\"path\":\"z.txt\",\"size\":2}}\n{{\"path\":\"a.txt\",\"size\":2}}\n",
                root_abs.display()
            ),
        )
        .unwrap();
        let err = refresh(&index, &RefreshOpts::new(&CancelToken::new()))
            .err()
            .unwrap();
        assert!(err.to_string().contains("not in the order"), "{err}");
    }

    #[test]
    fn a_capped_refresh_marks_what_the_cut_left_out() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().join("corpus");
        for i in 0..5 {
            put(&root, &format!("f{i}.txt"), b"x\n");
        }
        let index = dir.path().join("index.jsonl");
        let cancel = CancelToken::new();
        let opts = IndexOpts {
            names: &[],
            except: &[],
            hidden: false,
            max_files: None,
            cancel: &cancel,
        };
        write_index(&root, &index, &opts).unwrap();

        let d = refresh(
            &index,
            &RefreshOpts {
                max_files: Some(2),
                ..RefreshOpts::new(&cancel)
            },
        )
        .unwrap();
        // The three files past the cut are still in the folder, so they are not `removed`.
        assert_eq!(
            (d.added, d.removed, d.changed, d.same, d.over_limit),
            (0, 0, 0, 2, 3)
        );
        assert!(d.capped);
        assert_eq!(d.partial, Some(2));
        assert_eq!(
            d.rows
                .iter()
                .map(|c| (c.path.as_str(), c.status))
                .collect::<Vec<_>>(),
            vec![
                ("f2.txt", Status::OverLimit),
                ("f3.txt", Status::OverLimit),
                ("f4.txt", Status::OverLimit),
            ]
        );
        let mut m = Manifest::open(&index).unwrap();
        let mut paths = Vec::new();
        while let Some(e) = m.next_entry().unwrap() {
            paths.push(e.path);
        }
        assert_eq!(paths, vec!["f0.txt", "f1.txt"]);
        // The file the refresh committed carries the cut, so a later read has no way to mistake it
        // for the whole folder.
        let body = fs::read_to_string(&index).unwrap();
        assert_eq!(body.lines().last().unwrap(), "{\"trailer\":{\"capped\":2}}");
        assert_eq!(m.capped(), Some(2));
    }

    #[test]
    fn rows_stop_at_the_limit_but_the_counts_do_not() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().join("corpus");
        for i in 0..5 {
            put(&root, &format!("f{i}.txt"), b"x\n");
        }
        let index = dir.path().join("index.jsonl");
        let cancel = CancelToken::new();
        let opts = IndexOpts {
            names: &[],
            except: &[],
            hidden: false,
            max_files: None,
            cancel: &cancel,
        };
        write_index(&root, &index, &opts).unwrap();
        for i in 2..5 {
            fs::remove_file(root.join(format!("f{i}.txt"))).unwrap();
        }
        let d = refresh(
            &index,
            &RefreshOpts {
                limit: 2,
                ..RefreshOpts::new(&cancel)
            },
        )
        .unwrap();
        assert_eq!(d.removed, 3);
        assert_eq!(d.rows.len(), 2);
        assert!(d.truncated);
        assert_eq!(d.findings(), 3);
    }

    #[test]
    fn diff_of_two_indexes_lists_what_moved_between_them() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().join("corpus");
        put(&root, "edit.txt", b"one\n");
        put(&root, "gone.txt", b"bye\n");
        put(&root, "same.txt", b"stay\n");
        let a = dir.path().join("a.jsonl");
        let b = dir.path().join("b.jsonl");
        let cancel = CancelToken::new();
        let opts = IndexOpts {
            names: &[],
            except: &[],
            hidden: false,
            max_files: None,
            cancel: &cancel,
        };
        write_index(&root, &a, &opts).unwrap();
        put(&root, "edit.txt", b"two\n");
        fs::remove_file(root.join("gone.txt")).unwrap();
        put(&root, "new.txt", b"fresh\n");
        write_index(&root, &b, &opts).unwrap();

        let d = diff_manifests(&a, &b, 10, &cancel).unwrap();
        assert_eq!(
            d.rows
                .iter()
                .map(|c| (c.path.as_str(), c.status))
                .collect::<Vec<_>>(),
            vec![
                ("edit.txt", Status::Changed),
                ("gone.txt", Status::Removed),
                ("new.txt", Status::Added),
            ]
        );
        assert_eq!((d.added, d.removed, d.changed, d.same), (1, 1, 1, 1));
        assert_eq!(d.findings(), 3);
        let edit = &d.rows[0];
        assert_eq!((edit.from.unwrap().size, edit.to.unwrap().size), (4, 4));
        assert_ne!(edit.from.unwrap().mtime_ns, edit.to.unwrap().mtime_ns);
        assert_eq!(d.rows[1].to, None);
        assert_eq!(d.rows[2].from, None);

        // An index never differs from itself.
        let same = diff_manifests(&a, &a, 10, &cancel).unwrap();
        assert_eq!((same.findings(), same.same, same.rows.len()), (0, 3, 0));
        // The roots differ, which is worth saying out loud.
        let c = dir.path().join("elsewhere");
        fs::create_dir_all(&c).unwrap();
        let other = dir.path().join("c.jsonl");
        write_index(&c, &other, &opts).unwrap();
        let d = diff_manifests(&a, &other, 10, &cancel).unwrap();
        assert_eq!((d.added, d.removed), (0, 3));
        assert_eq!(d.root, fs::canonicalize(&root).unwrap());
    }

    #[test]
    fn diff_of_an_index_and_the_folder_names_the_files_that_are_gone() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().join("corpus");
        put(&root, "edit.txt", b"one\n");
        put(&root, "gone.txt", b"bye\n");
        put(&root, "same.txt", b"stay\n");
        let index = dir.path().join("index.jsonl");
        let cancel = CancelToken::new();
        let opts = IndexOpts {
            names: &[],
            except: &[],
            hidden: false,
            max_files: None,
            cancel: &cancel,
        };
        write_index(&root, &index, &opts).unwrap();
        put(&root, "edit.txt", b"a longer line\n");
        fs::remove_file(root.join("gone.txt")).unwrap();
        // A path that became a folder is not the file the index named.
        put(&root, "sub/keep.txt", b"keep\n");
        let sub = dir.path().join("corpus/sub");
        fs::remove_dir_all(&sub).ok();
        fs::remove_file(root.join("same.txt")).unwrap();
        fs::create_dir(root.join("same.txt")).unwrap();

        let d = diff_disk(&index, 10, &cancel).unwrap();
        assert_eq!(
            d.rows
                .iter()
                .map(|c| (c.path.as_str(), c.status))
                .collect::<Vec<_>>(),
            vec![
                ("edit.txt", Status::Changed),
                ("gone.txt", Status::Missing),
                ("same.txt", Status::Missing),
            ]
        );
        assert_eq!((d.changed, d.missing, d.same), (1, 2, 0));
        assert_eq!(d.rows[0].to.unwrap().size, 14);
        assert_eq!(d.rows[0].from.unwrap().size, 4);
        // Nothing new shows up: this command only checks what the index already claims.
        assert_eq!(d.added, 0);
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
    fn a_capped_index_tells_the_next_reader_where_it_stopped() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().join("corpus");
        for i in 0..5 {
            put(&root, &format!("f{i}.txt"), b"x\n");
        }
        let index = dir.path().join("index.jsonl");
        let cancel = CancelToken::new();
        let opts = IndexOpts {
            names: &[],
            except: &[],
            hidden: false,
            max_files: Some(2),
            cancel: &cancel,
        };
        write_index(&root, &index, &opts).unwrap();

        // The cap belongs to the file and not to the run that wrote it: `stats` runs later, in a
        // different process, and has no other way to learn that three more files are on disk.
        let st = stats(&index, &cancel).unwrap();
        assert_eq!((st.files, st.partial), (2, Some(2)));
        let d = diff_disk(&index, 10, &cancel).unwrap();
        assert_eq!(d.partial, Some(2));

        // The record form gives the same answer: the trailer ends the stream, it is not an entry.
        let mut m = Manifest::open(&index).unwrap();
        let mut seen = Vec::new();
        while let Some(e) = m.next_entry().unwrap() {
            seen.push(e.path);
        }
        assert_eq!(seen, vec!["f0.txt".to_string(), "f1.txt".to_string()]);
        assert_eq!(m.capped(), Some(2));

        let body = fs::read_to_string(&index).unwrap();
        assert_eq!(body.lines().last().unwrap(), "{\"trailer\":{\"capped\":2}}");
    }

    #[test]
    fn a_whole_index_volunteers_no_cap() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().join("corpus");
        for i in 0..3 {
            put(&root, &format!("f{i}.txt"), b"x\n");
        }
        let index = dir.path().join("index.jsonl");
        let cancel = CancelToken::new();
        let opts = IndexOpts {
            names: &[],
            except: &[],
            hidden: false,
            max_files: None,
            cancel: &cancel,
        };
        write_index(&root, &index, &opts).unwrap();
        assert_eq!(stats(&index, &cancel).unwrap().partial, None);
        assert!(
            !fs::read_to_string(&index).unwrap().contains("trailer"),
            "an index that covers the folder must not end with a record about a cut"
        );
    }

    #[test]
    fn a_line_that_is_neither_entry_nor_trailer_names_its_line() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().join("corpus");
        for i in 0..3 {
            put(&root, &format!("f{i}.txt"), b"x\n");
        }
        let index = dir.path().join("index.jsonl");
        let cancel = CancelToken::new();
        let opts = IndexOpts {
            names: &[],
            except: &[],
            hidden: false,
            max_files: None,
            cancel: &cancel,
        };
        write_index(&root, &index, &opts).unwrap();
        // Garble the middle entry, so the read passes a good line before the bad one.
        let body = fs::read_to_string(&index).unwrap();
        let mut lines: Vec<&str> = body.lines().collect();
        lines[2] = "{\"path\": ";
        fs::write(&index, format!("{}\n", lines.join("\n"))).unwrap();

        let mut m = Manifest::open(&index).unwrap();
        let first = m.next_entry().unwrap().unwrap();
        assert_eq!(first.path, "f0.txt");
        let err = m.next_entry().err().unwrap();
        assert_eq!(err.kind(), io::ErrorKind::InvalidData);
        let msg = err.to_string();
        assert!(msg.contains("line 3: not a workspace entry"), "{msg}");
        // Only a trailer may end the stream quietly; a broken line must not.
        assert_eq!(m.capped(), None);
    }

    #[test]
    fn long_and_unicode_paths_survive_index_refresh_and_diff() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().join("corpus");
        let mut rel = PathBuf::new();
        for i in 0..15 {
            rel.push(format!("level-{i:02}-{}", "x".repeat(12)));
        }
        let deep_rel = rel.join("日志-café.jsonl");
        let chars = deep_rel.to_string_lossy().len();
        assert!(chars > 260, "the nested path is only {chars} bytes");
        let deep = root.join(&deep_rel);
        fs::create_dir_all(deep.parent().unwrap()).unwrap();
        fs::write(&deep, b"{\"id\":1}\n").unwrap();
        put(&root, "flat.txt", b"flat\n");

        let index = dir.path().join("corpus.workspace.jsonl");
        let cancel = CancelToken::new();
        let opts = IndexOpts {
            names: &[],
            except: &[],
            hidden: false,
            max_files: None,
            cancel: &cancel,
        };
        write_index(&root, &index, &opts).unwrap();
        let expected = rel_string(&deep_rel);
        let mut paths = Vec::new();
        let mut m = Manifest::open(&index).unwrap();
        while let Some(e) = m.next_entry().unwrap() {
            paths.push(e.path);
        }
        assert_eq!(paths, vec!["flat.txt".to_string(), expected.clone()]);
        let same = diff_disk(&index, 10, &cancel).unwrap();
        assert_eq!((same.findings(), same.same), (0, 2));

        fs::write(&deep, b"{\"id\":2}\n").unwrap();
        let ropts = RefreshOpts {
            limit: 10,
            ..RefreshOpts::new(&cancel)
        };
        let d = refresh(&index, &ropts).unwrap();
        assert_eq!((d.changed, d.same), (1, 1));
        assert_eq!(d.rows[0].path, expected);
        assert_eq!(d.rows[0].status, Status::Changed);
        let again = refresh(&index, &ropts).unwrap();
        assert_eq!((again.findings(), again.same), (0, 2));
    }

    #[cfg(unix)]
    fn link(target: &Path, at: &Path) {
        std::os::unix::fs::symlink(target, at).unwrap();
    }

    #[cfg(unix)]
    fn indexed_paths(index: &Path) -> Vec<String> {
        let mut m = Manifest::open(index).unwrap();
        let mut paths = Vec::new();
        while let Some(e) = m.next_entry().unwrap() {
            paths.push(e.path);
        }
        paths
    }

    #[cfg(unix)]
    #[test]
    fn default_symlinks_include_files_inside_root_and_never_climb_folders() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().join("corpus");
        let outside = dir.path().join("outside");
        put(&root, "top.txt", b"top\n");
        put(&root, "real/one.txt", b"one\n");
        put(&outside, "secret.txt", b"secret\n");
        link(&root.join("real/one.txt"), &root.join("alias.txt"));
        link(&outside.join("secret.txt"), &root.join("escape.txt"));
        link(&root.join("real"), &root.join("linked"));

        let index = dir.path().join("corpus.workspace.jsonl");
        let cancel = CancelToken::new();
        let opts = IndexOpts {
            names: &[],
            except: &[],
            hidden: false,
            max_files: None,
            cancel: &cancel,
        };
        write_index(&root, &index, &opts).unwrap();
        assert_eq!(
            indexed_paths(&index),
            vec![
                "alias.txt".to_string(),
                "top.txt".to_string(),
                "real/one.txt".to_string()
            ]
        );
        let header = Manifest::open(&index).unwrap().header().clone();
        assert_eq!(header.version, 4);
        assert!(!header.follow_links);
    }

    #[cfg(unix)]
    #[test]
    fn follow_links_opt_in_walks_a_folder_link_and_refuses_outside() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().join("corpus");
        let outside = dir.path().join("outside");
        put(&root, "top.txt", b"top\n");
        put(&root, "real/one.txt", b"one\n");
        put(&outside, "secret.txt", b"secret\n");
        link(&root.join("real/one.txt"), &root.join("alias.txt"));
        link(&root.join("real"), &root.join("linked"));

        let index = dir.path().join("corpus.workspace.jsonl");
        let cancel = CancelToken::new();
        let opts = IndexOpts {
            names: &[],
            except: &[],
            hidden: false,
            max_files: None,
            cancel: &cancel,
        };
        write_index_with_links(&root, &index, &opts, true).unwrap();
        assert_eq!(
            indexed_paths(&index),
            vec![
                "alias.txt".to_string(),
                "top.txt".to_string(),
                "linked/one.txt".to_string(),
                "real/one.txt".to_string()
            ]
        );
        let header = Manifest::open(&index).unwrap().header().clone();
        assert_eq!(header.version, 4);
        assert!(header.follow_links);

        link(&outside, &root.join("out"));
        let refused = dir.path().join("refused.workspace.jsonl");
        let err = write_index_with_links(&root, &refused, &opts, true).unwrap_err();
        assert!(
            err.to_string().contains("outside the workspace root"),
            "{err}"
        );
        assert!(!refused.exists());
    }

    #[cfg(unix)]
    #[test]
    fn follow_links_stops_at_a_link_that_chases_itself() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().join("corpus");
        put(&root, "a/file.txt", b"a\n");
        put(&root, "b/other.txt", b"b\n");
        link(&root.join("b"), &root.join("a/to_b"));
        link(&root.join("a"), &root.join("b/to_a"));
        link(&root, &root.join("self"));

        let index = dir.path().join("corpus.workspace.jsonl");
        let cancel = CancelToken::new();
        let opts = IndexOpts {
            names: &[],
            except: &[],
            hidden: false,
            max_files: None,
            cancel: &cancel,
        };
        write_index_with_links(&root, &index, &opts, true).unwrap();
        assert_eq!(
            indexed_paths(&index),
            vec![
                "a/file.txt".to_string(),
                "a/to_b/other.txt".to_string(),
                "b/other.txt".to_string(),
                "b/to_a/file.txt".to_string()
            ]
        );
    }

    #[cfg(unix)]
    #[test]
    fn refresh_follows_the_manifest_policy_and_upgrades_older_versions() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().join("corpus");
        put(&root, "real/one.txt", b"one\n");
        link(&root.join("real"), &root.join("linked"));
        let index = dir.path().join("corpus.workspace.jsonl");
        let cancel = CancelToken::new();
        let opts = IndexOpts {
            names: &[],
            except: &[],
            hidden: false,
            max_files: None,
            cancel: &cancel,
        };
        write_index(&root, &index, &opts).unwrap();
        let v3 = fs::read_to_string(&index).unwrap();
        fs::write(&index, v3.replacen("\"version\":3", "\"version\":2", 1)).unwrap();
        let ropts = RefreshOpts::new(&cancel);

        let d = refresh(&index, &ropts).unwrap();
        assert_eq!(d.findings(), 0);
        assert_eq!(indexed_paths(&index), vec!["real/one.txt".to_string()]);
        let m = Manifest::open(&index).unwrap();
        assert_eq!(m.header().version, 4);
        assert!(!m.header().follow_links);

        let d = refresh_with_links(&index, &ropts, true).unwrap();
        assert_eq!(d.findings(), 1);
        assert_eq!(
            indexed_paths(&index),
            vec!["linked/one.txt".to_string(), "real/one.txt".to_string()]
        );
        assert!(Manifest::open(&index).unwrap().header().follow_links);

        let d = refresh(&index, &ropts).unwrap();
        assert_eq!(d.findings(), 0);
        assert!(Manifest::open(&index).unwrap().header().follow_links);
    }

    #[test]
    fn refresh_upgrades_a_version_one_manifest_without_inventing_changes() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().join("corpus");
        put(&root, "real/one.txt", b"one\n");
        let index = dir.path().join("corpus.workspace.jsonl");
        let md = fs::metadata(root.join("real/one.txt")).unwrap();
        let root_s = fs::canonicalize(&root).unwrap();
        let old = format!(
            "{{\"format\":\"verilume-workspace\",\"version\":1,\"root\":{:?}}}\n\
             {{\"path\":\"real/one.txt\",\"size\":4,\"mtime\":{}}}\n",
            root_s.to_string_lossy(),
            mtime_secs(&md).unwrap()
        );
        fs::write(&index, old).unwrap();
        let cancel = CancelToken::new();
        let d = refresh(&index, &RefreshOpts::new(&cancel)).unwrap();
        assert_eq!(d.findings(), 0);
        let m = Manifest::open(&index).unwrap();
        assert_eq!(m.header().version, 4);
        assert!(!m.header().follow_links);
        assert_eq!(indexed_paths(&index), vec!["real/one.txt".to_string()]);
    }

    #[test]
    fn a_manifest_path_cannot_leave_its_root() {
        let dir = tempfile::tempdir().unwrap();
        for (i, path) in ["../outside.txt", "/etc/passwd", "a/../../b.txt"]
            .into_iter()
            .enumerate()
        {
            let index = dir.path().join(format!("bad{i}.jsonl"));
            let text = format!(
                "{{\"format\":\"verilume-workspace\",\"version\":3,\"root\":{:?}}}\n\
                 {{\"path\":{path:?},\"size\":1}}\n",
                dir.path().to_string_lossy()
            );
            fs::write(&index, text).unwrap();
            let mut m = Manifest::open(&index).unwrap();
            let err = m.next_entry().unwrap_err();
            assert!(
                err.to_string().contains("leaves the workspace root"),
                "{path}: {err}"
            );
        }
    }
}
