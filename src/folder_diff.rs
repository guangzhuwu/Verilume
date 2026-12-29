//! Comparing two folders: which names both sides hold, which hold different bytes, and which one
//! side has alone. Nothing here asks the user or names a command: the window's Compare folders… and
//! `verilume-cli diff-dir` both show what [`compare`] found and open a pair in the file comparison
//! when they are told to.
//!
//! Only the two name lists a folder is working on are held at once, and only the names the sides do
//! not agree about become rows, so a pair of trees costs the differences and nothing else. Bytes are
//! read only where the sizes match and a real comparison was asked for, from both files at once into
//! one pair of buffers, so a 40 GB video is answered for without holding 40 GB of anything.

use std::cmp::Ordering;
use std::fs::File;
use std::io::{self, Read};
use std::path::{Path, PathBuf};
use std::time::SystemTime;

use crate::find_files::wildcard;
use crate::jobs::{CancelToken, Progress};
use crate::limits::Skips;

/// Rows a run reports before it says it stopped rather than go on, and how deep it goes before it
/// calls what it cannot see unknown. A folder past the depth is not compared, and the run counts it
/// instead of quietly reporting the names under it as missing.
const MAX_ROWS: usize = 100_000;
const MAX_DEPTH: u32 = 64;
/// Bytes read from each side at a time while two files are compared.
const CHUNK: usize = 1 << 15;

/// What one side holds at a name.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Side {
    /// A folder, which the walk goes into on both sides at once. A link to one is not a folder: the
    /// run compares the link and does not climb through it, so a tree pointing back at itself cannot
    /// run away.
    pub dir: bool,
    pub size: u64,
    pub when: Option<SystemTime>,
    /// The name is there and what it holds could not be read, which is a third answer besides the
    /// bytes being the same or not.
    pub broken: bool,
}

/// How a name stands between the two folders.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    /// Both sides hold it and the rule the run was given says they are the same. These get a count
    /// and no row.
    Same,
    /// Both sides hold a file and they are not the same.
    Differ,
    /// The first folder holds it and the second does not.
    OnlyA,
    /// The second holds it and the first does not.
    OnlyB,
    /// A folder on one side where the other has a file: the two trees disagree about what this is,
    /// which no amount of comparing bytes settles.
    Clash,
    /// The run could not tell, because a file would not open or a folder would not list.
    Unknown,
}

/// One name the two folders do not agree about.
#[derive(Clone, Debug)]
pub struct Row {
    /// Where it is, relative to the folder it was met in, so the row can be read against either side
    /// and joined back to the folder it belongs to.
    pub rel: PathBuf,
    pub kind: Kind,
    pub a: Option<Side>,
    pub b: Option<Side>,
    /// For the row of a folder one side has alone: what its whole subtree holds, since the run
    /// reports the folder instead of every file in it.
    pub files: u64,
    pub bytes: u64,
}

/// What settles whether two files are the same file.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum By {
    /// The same size is the same file: one listing and no reading, which is the only way two huge
    /// trees answer in seconds.
    Size,
    /// The same size and the same bytes, read from both files at once.
    #[default]
    Content,
}

/// What the run counts as one file, and what it leaves out of the walk.
#[derive(Clone, Debug)]
pub struct Opts {
    pub by: By,
    /// Names beginning with a dot. Off, because a folder's `.git` and `.DS_Store` are not the
    /// difference anyone is looking for.
    pub hidden: bool,
    /// Masks a file's name must fit before it is looked at. The same masks cut both sides, so a name
    /// the run was told to ignore is never reported as missing from the other folder.
    pub patterns: Vec<String>,
    /// Pair `Report.TXT` in one folder with `report.txt` in the other, for trees that come from
    /// machines whose folders do not tell capitals from small letters.
    pub ignore_case: bool,
}

impl Default for Opts {
    fn default() -> Self {
        Opts {
            by: By::Content,
            hidden: false,
            patterns: Vec::new(),
            ignore_case: false,
        }
    }
}

/// What the two folders turned out to be.
#[derive(Clone, Debug, Default)]
pub struct Report {
    /// The names the sides do not agree about, in the order the walk met them: a folder's own row
    /// comes before what was found inside it.
    pub rows: Vec<Row>,
    pub same: u64,
    pub differ: u64,
    pub only_a: u64,
    pub only_b: u64,
    pub clash: u64,
    pub unknown: u64,
    /// Bytes of the files each side holds, including what the run did not read.
    pub bytes_a: u64,
    pub bytes_b: u64,
    /// Files whose bytes were read from both sides to answer whether they are the same.
    pub read: u64,
    /// Folders the walk would have gone into but for the depth it stops at.
    pub too_deep: u64,
    pub cancelled: bool,
    pub capped: bool,
    /// Rows refused or cut once the row limit was reached.
    pub skipped_rows: u64,
    /// What could not be read, with what the system said about it: a folder that would not list has
    /// no answer in it, and the window has to be able to say so.
    pub errors: Vec<(PathBuf, String)>,
}

impl Report {
    /// Names one side has alone either way, which is what a copy across would move.
    pub fn missing(&self) -> u64 {
        self.only_a + self.only_b
    }

    /// Rows and folders left out under the row and depth limits, each named with its limit.
    pub fn skips(&self) -> Skips {
        let mut s = Skips::new();
        s.record(
            "folder_diff.rows",
            self.skipped_rows,
            "rows",
            "MAX_ROWS",
            MAX_ROWS as u64,
            "rows",
        );
        s.record(
            "folder_diff.depth",
            self.too_deep,
            "folders",
            "MAX_DEPTH",
            MAX_DEPTH as u64,
            "levels",
        );
        s
    }
}

/// The two folders at once. Either folder asked for has to be a folder that reads: a run that cannot
/// list one of them has no answer to give, so it says so rather than report an empty difference.
pub fn compare(
    a: &Path,
    b: &Path,
    opts: &Opts,
    cancel: &CancelToken,
    progress: Option<&Progress>,
) -> io::Result<Report> {
    for p in [a, b] {
        let md = std::fs::metadata(p)?;
        if !md.is_dir() {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                format!("{} is not a folder", p.display()),
            ));
        }
    }
    let mut run = Run {
        opts,
        cancel,
        progress,
        out: Report::default(),
        stopped: false,
    };
    run.walk(a, b, Path::new(""), 0);
    Ok(run.out)
}

struct Run<'a> {
    opts: &'a Opts,
    cancel: &'a CancelToken,
    progress: Option<&'a Progress>,
    out: Report,
    stopped: bool,
}

impl Run<'_> {
    /// Two folders held at the same place in the two trees. A folder that will not list is counted
    /// as unknown: the names under it are not missing, they are not known.
    fn walk(&mut self, a: &Path, b: &Path, rel: &Path, depth: u32) {
        if self.stopped {
            return;
        }
        if depth >= MAX_DEPTH {
            self.out.too_deep += 1;
            self.out.unknown += 1;
            self.push(Row {
                rel: rel.to_path_buf(),
                kind: Kind::Unknown,
                a: None,
                b: None,
                files: 0,
                bytes: 0,
            });
            return;
        }
        let (an, bn) = match (self.names(a), self.names(b)) {
            (Ok(x), Ok(y)) => (x, y),
            (Err(e), _) | (_, Err(e)) => {
                self.out.unknown += 1;
                self.out.errors.push((rel.to_path_buf(), e.to_string()));
                return;
            }
        };
        // Two lists in the same order meet each other name by name.
        let (mut i, mut j) = (0usize, 0usize);
        while i < an.len() || j < bn.len() {
            if self.stopped {
                return;
            }
            if self.cancel.is_cancelled() {
                self.stopped = true;
                self.out.cancelled = true;
                return;
            }
            let order = match (an.get(i), bn.get(j)) {
                (Some(x), Some(y)) => x.key.cmp(&y.key),
                (Some(_), None) => Ordering::Less,
                (None, Some(_)) => Ordering::Greater,
                (None, None) => break,
            };
            match order {
                Ordering::Less => {
                    let e = an[i].clone();
                    self.alone(rel.join(&e.name), &a.join(&e.name), e.side, true);
                    i += 1;
                }
                Ordering::Greater => {
                    let e = bn[j].clone();
                    self.alone(rel.join(&e.name), &b.join(&e.name), e.side, false);
                    j += 1;
                }
                Ordering::Equal => {
                    let x = an[i].clone();
                    let y = bn[j].clone();
                    i += 1;
                    j += 1;
                    self.meet(a, b, rel.join(&x.name), x, y, depth);
                }
            }
            if let Some(p) = self.progress {
                p.add(1);
            }
        }
    }

    /// One name both sides hold. The two spellings can differ when the run pairs without case, so
    /// each path is built from its own side's name. A name whose own side could not be read answers
    /// as unknown before anything else: the run does not know whether it is a folder to walk into.
    fn meet(&mut self, a: &Path, b: &Path, rel: PathBuf, x: Entry, y: Entry, depth: u32) {
        let (na, nb) = (x.name.as_str(), y.name.as_str());
        let (sa, sb) = (x.side, y.side);
        if !sa.broken {
            self.out.bytes_a += sa.size;
        }
        if !sb.broken {
            self.out.bytes_b += sb.size;
        }
        if sa.broken || sb.broken {
            self.out.unknown += 1;
            self.push(Row {
                rel,
                kind: Kind::Unknown,
                a: Some(sa),
                b: Some(sb),
                files: 0,
                bytes: 0,
            });
            return;
        }
        match (sa.dir, sb.dir) {
            (true, true) => self.walk(&a.join(na), &b.join(nb), &rel, depth + 1),
            (false, false) => self.files(&rel, &a.join(na), &b.join(nb), sa, sb),
            _ => {
                self.out.clash += 1;
                self.push(Row {
                    rel,
                    kind: Kind::Clash,
                    a: Some(sa),
                    b: Some(sb),
                    files: 0,
                    bytes: 0,
                });
            }
        }
    }

    /// A file both sides hold, neither of them broken. The size answers first because it is free,
    /// and only files that agree on it are read.
    fn files(&mut self, rel: &Path, pa: &Path, pb: &Path, sa: Side, sb: Side) {
        let kind = if sa.size != sb.size {
            Kind::Differ
        } else if self.opts.by == By::Size || sa.size == 0 {
            Kind::Same
        } else {
            self.out.read += 1;
            match same_bytes(pa, pb, self.cancel) {
                Ok(true) => Kind::Same,
                Ok(false) => Kind::Differ,
                Err(e) => {
                    if e.kind() == io::ErrorKind::Interrupted {
                        self.stopped = true;
                        self.out.cancelled = true;
                        return;
                    }
                    self.out.errors.push((rel.to_path_buf(), e.to_string()));
                    Kind::Unknown
                }
            }
        };
        if kind == Kind::Same {
            self.out.same += 1;
            return;
        }
        if kind == Kind::Unknown {
            self.out.unknown += 1;
        } else {
            self.out.differ += 1;
        }
        self.push(Row {
            rel: rel.to_path_buf(),
            kind,
            a: Some(sa),
            b: Some(sb),
            files: 0,
            bytes: 0,
        });
    }

    /// A name one folder holds alone. A folder there is one row carrying what is under it rather
    /// than a row for every file: an entire `node_modules` the other side lacks is one fact. The
    /// counters of the file rows live on the sides, so only the folder row carries a total.
    fn alone(&mut self, rel: PathBuf, path: &Path, side: Side, in_a: bool) {
        let (a, b) = if in_a {
            (Some(side), None)
        } else {
            (None, Some(side))
        };
        if side.broken {
            self.out.unknown += 1;
            self.push(Row {
                rel,
                kind: Kind::Unknown,
                a,
                b,
                files: 0,
                bytes: 0,
            });
            return;
        }
        let sub = if side.dir {
            self.count(path)
        } else {
            Subtree {
                files: 1,
                bytes: side.size,
                broken: 0,
                cut: Cut::Whole,
            }
        };
        self.out.unknown += sub.broken;
        match sub.cut {
            Cut::Whole => {}
            Cut::TooDeep => self.out.too_deep += 1,
            Cut::TooMany => {
                self.out.capped = true;
                self.out.skipped_rows += 1;
            }
            Cut::Cancelled => {
                self.stopped = true;
                self.out.cancelled = true;
            }
        }
        if in_a {
            self.out.only_a += 1;
            self.out.bytes_a += sub.bytes;
        } else {
            self.out.only_b += 1;
            self.out.bytes_b += sub.bytes;
        }
        let (files, bytes) = if side.dir {
            (sub.files, sub.bytes)
        } else {
            (0, 0)
        };
        self.push(Row {
            rel,
            kind: if in_a { Kind::OnlyA } else { Kind::OnlyB },
            a,
            b,
            files,
            bytes,
        });
    }

    /// What a folder one side has alone holds: counted, not listed.
    fn count(&self, dir: &Path) -> Subtree {
        let mut out = Counter {
            run: self,
            files: 0,
            bytes: 0,
            broken: 0,
        };
        let cut = out.go(dir);
        Subtree {
            files: out.files,
            bytes: out.bytes,
            broken: out.broken,
            cut,
        }
    }

    /// The names of one folder with what each holds, in the order the comparison meets them. A
    /// folder is kept whatever its name is, since the walk has to be able to reach inside it.
    fn names(&self, dir: &Path) -> io::Result<Vec<Entry>> {
        let mut out = Vec::new();
        for e in std::fs::read_dir(dir)? {
            let Ok(e) = e else { continue };
            let name = e.file_name().to_string_lossy().into_owned();
            if !self.opts.hidden && name.starts_with('.') {
                continue;
            }
            let path = e.path();
            // A link is read as what it points at, and a folder it points at is not climbed into.
            let Ok(md) = std::fs::metadata(&path) else {
                // The name is in the folder and what it holds cannot be seen: a link pointing
                // nowhere, or an entry this user may not ask about. It is not the same as anything
                // and it is not different either, so the name is kept and answered as unknown.
                if self.fits(&name) {
                    out.push(Entry {
                        key: key_of(&name, self.opts.ignore_case),
                        name,
                        side: Side {
                            dir: false,
                            size: 0,
                            when: None,
                            broken: true,
                        },
                    });
                }
                continue;
            };
            let link = match e.file_type() {
                Ok(t) => t.is_symlink(),
                Err(_) => std::fs::symlink_metadata(&path).is_ok_and(|m| m.is_symlink()),
            };
            let dir = md.is_dir() && !link;
            if !dir && !self.fits(&name) {
                continue;
            }
            out.push(Entry {
                key: key_of(&name, self.opts.ignore_case),
                name,
                side: Side {
                    dir,
                    size: if dir { 0 } else { md.len() },
                    when: md.modified().ok(),
                    broken: false,
                },
            });
        }
        out.sort_by(|x, y| x.key.cmp(&y.key));
        Ok(out)
    }

    fn fits(&self, name: &str) -> bool {
        self.opts.patterns.is_empty() || self.opts.patterns.iter().any(|p| wildcard(p, name))
    }

    fn push(&mut self, row: Row) {
        if self.out.rows.len() >= MAX_ROWS {
            self.out.capped = true;
            self.out.skipped_rows += 1;
            self.stopped = true;
            return;
        }
        self.out.rows.push(row);
    }
}

/// One name a folder holds, with the key the two sides pair it by. Computing the key once per name
/// rather than in every comparison keeps a large folder from paying for the pairing twice.
#[derive(Clone, Debug)]
struct Entry {
    key: String,
    name: String,
    side: Side,
}

/// What counting the inside of a folder one side has alone came to.
struct Subtree {
    files: u64,
    bytes: u64,
    /// Names inside it that could not be seen, which are counted but hold no known bytes.
    broken: u64,
    cut: Cut,
}

/// Why a count stopped where it did, which decides what the report is allowed to claim.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Cut {
    /// The whole folder was counted.
    Whole,
    /// A folder deeper than the walk goes was left uncounted.
    TooDeep,
    /// The count reached what a run carries and stopped.
    TooMany,
    /// The run was cancelled.
    Cancelled,
}

/// One level of a one-sided folder at a time, so the run holds a level rather than the tree.
struct Counter<'a, 'b> {
    run: &'a Run<'b>,
    files: u64,
    bytes: u64,
    broken: u64,
}

impl Counter<'_, '_> {
    fn go(&mut self, dir: &Path) -> Cut {
        let mut level = vec![dir.to_path_buf()];
        let mut depth = 0u32;
        while !level.is_empty() {
            depth += 1;
            if depth > MAX_DEPTH {
                return Cut::TooDeep;
            }
            let mut next = Vec::new();
            for d in level.drain(..) {
                let Ok(entries) = std::fs::read_dir(&d) else {
                    // Nothing under it can be counted, and guessing a number is worse than saying
                    // the folder is unknown.
                    self.broken += 1;
                    continue;
                };
                for e in entries.flatten() {
                    if self.run.cancel.is_cancelled() {
                        return Cut::Cancelled;
                    }
                    let name = e.file_name().to_string_lossy().into_owned();
                    if !self.run.opts.hidden && name.starts_with('.') {
                        continue;
                    }
                    let Ok(ty) = e.file_type() else { continue };
                    if ty.is_dir() {
                        next.push(e.path());
                        continue;
                    }
                    if !self.run.fits(&name) {
                        continue;
                    }
                    match std::fs::metadata(e.path()) {
                        Ok(md) => {
                            self.files += 1;
                            self.bytes += md.len();
                        }
                        Err(_) => {
                            // A copy across would have to carry the name, so it is counted, but no
                            // bytes of it are known.
                            self.files += 1;
                            self.broken += 1;
                        }
                    }
                    if self.files >= MAX_ROWS as u64 {
                        return Cut::TooMany;
                    }
                }
            }
            level = next;
        }
        Cut::Whole
    }
}

/// The name two entries pair by.
fn key_of(name: &str, ignore_case: bool) -> String {
    if ignore_case {
        name.to_lowercase()
    } else {
        name.to_string()
    }
}

/// Whether two files hold the same bytes, reading both as it goes and stopping at the first pair of
/// chunks that differ.
fn same_bytes(a: &Path, b: &Path, cancel: &CancelToken) -> io::Result<bool> {
    let mut fa = File::open(a)?;
    let mut fb = File::open(b)?;
    let (mut ba, mut bb) = ([0u8; CHUNK], [0u8; CHUNK]);
    loop {
        if cancel.is_cancelled() {
            return Err(io::Error::new(io::ErrorKind::Interrupted, "stopped"));
        }
        let na = fill(&mut fa, &mut ba)?;
        let nb = fill(&mut fb, &mut bb)?;
        if na != nb || ba[..na] != bb[..na] {
            return Ok(false);
        }
        if na == 0 {
            return Ok(true);
        }
    }
}

/// Reads until the buffer is full or the file is done, so a short read is not taken for the end.
fn fill(f: &mut File, buf: &mut [u8]) -> io::Result<usize> {
    let mut n = 0;
    while n < buf.len() {
        match f.read(&mut buf[n..]) {
            Ok(0) => break,
            Ok(k) => n += k,
            Err(e) if e.kind() == io::ErrorKind::Interrupted => {}
            Err(e) => return Err(e),
        }
    }
    Ok(n)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn touch(dir: &Path, rel: &str, text: &str) -> PathBuf {
        let p = dir.join(rel);
        std::fs::create_dir_all(p.parent().unwrap()).unwrap();
        std::fs::write(&p, text).unwrap();
        p
    }

    fn run(a: &Path, b: &Path, opts: &Opts) -> Report {
        let c = CancelToken::new();
        compare(a, b, opts, &c, None).unwrap()
    }

    fn kinds(r: &Report) -> Vec<(String, Kind)> {
        r.rows
            .iter()
            .map(|x| (x.rel.to_string_lossy().replace('\\', "/"), x.kind))
            .collect()
    }

    #[test]
    fn files_that_match_get_a_count_and_no_row() {
        let da = tempfile::tempdir().unwrap();
        let db = tempfile::tempdir().unwrap();
        touch(da.path(), "a.log", "ERROR\n");
        touch(db.path(), "a.log", "ERROR\n");
        let r = run(da.path(), db.path(), &Opts::default());
        assert_eq!(r.same, 1);
        assert!(r.rows.is_empty(), "{:?}", kinds(&r));
        assert_eq!((r.bytes_a, r.bytes_b), (6, 6));
    }

    #[test]
    fn the_quick_answer_reads_no_bytes() {
        let da = tempfile::tempdir().unwrap();
        let db = tempfile::tempdir().unwrap();
        touch(da.path(), "a.log", "ERROR\n");
        touch(db.path(), "a.log", "WARN!\n");
        let quick = run(
            da.path(),
            db.path(),
            &Opts {
                by: By::Size,
                ..Default::default()
            },
        );
        assert_eq!(quick.same, 1);
        assert_eq!(quick.read, 0, "the quick run read {} files", quick.read);
        let thorough = run(da.path(), db.path(), &Opts::default());
        assert_eq!(thorough.differ, 1);
        assert_eq!(kinds(&thorough), vec![("a.log".into(), Kind::Differ)]);
        assert_eq!(thorough.read, 1);
    }

    #[test]
    fn a_size_that_differs_needs_no_reading() {
        let da = tempfile::tempdir().unwrap();
        let db = tempfile::tempdir().unwrap();
        touch(da.path(), "a.log", "ERROR ERROR\n");
        touch(db.path(), "a.log", "E\n");
        let r = run(da.path(), db.path(), &Opts::default());
        assert_eq!(r.differ, 1);
        assert_eq!(r.read, 0);
        let row = &r.rows[0];
        assert_eq!(
            (row.a.as_ref().unwrap().size, row.b.as_ref().unwrap().size),
            (12, 2)
        );
        assert!(row.a.as_ref().unwrap().when.is_some(), "no date to show");
    }

    #[test]
    fn a_name_one_side_has_alone_is_one_row_whether_it_is_a_file_or_a_folder() {
        let da = tempfile::tempdir().unwrap();
        let db = tempfile::tempdir().unwrap();
        touch(da.path(), "only.txt", "here\n");
        touch(da.path(), "sub/one.log", "1\n");
        touch(da.path(), "sub/deep/two.log", "22\n");
        touch(db.path(), "keep.log", "k\n");
        let r = run(da.path(), db.path(), &Opts::default());
        assert_eq!(
            kinds(&r),
            vec![
                ("keep.log".into(), Kind::OnlyB),
                ("only.txt".into(), Kind::OnlyA),
                ("sub".into(), Kind::OnlyA),
            ]
        );
        let sub = r.rows.iter().find(|x| x.rel == Path::new("sub")).unwrap();
        assert_eq!((sub.files, sub.bytes), (2, 5));
        for x in &r.rows[..2] {
            assert_eq!(
                (x.files, x.bytes),
                (0, 0),
                "a file row repeats its own side"
            );
        }
        assert_eq!((r.only_a, r.only_b), (2, 1));
        assert_eq!((r.bytes_a, r.bytes_b), (5 + 5, 2));
        assert_eq!(r.missing(), 3);
    }

    #[test]
    fn a_folder_on_one_side_of_a_file_is_a_clash_and_not_a_difference() {
        let da = tempfile::tempdir().unwrap();
        let db = tempfile::tempdir().unwrap();
        touch(da.path(), "thing/inside.log", "x\n");
        touch(db.path(), "thing", "a file\n");
        let r = run(da.path(), db.path(), &Opts::default());
        assert_eq!(kinds(&r), vec![("thing".into(), Kind::Clash)]);
        assert_eq!(r.clash, 1);
        assert_eq!(r.differ, 0);
    }

    #[test]
    fn differences_inside_a_folder_are_named_by_where_they_are() {
        let da = tempfile::tempdir().unwrap();
        let db = tempfile::tempdir().unwrap();
        touch(da.path(), "x/y/deep.log", "one\n");
        touch(db.path(), "x/y/deep.log", "two\n");
        touch(da.path(), "x/same.log", "s\n");
        touch(db.path(), "x/same.log", "s\n");
        let r = run(da.path(), db.path(), &Opts::default());
        assert_eq!(kinds(&r), vec![("x/y/deep.log".into(), Kind::Differ)]);
        assert_eq!(r.same, 1);
    }

    #[test]
    fn a_dot_folder_is_left_out_until_it_is_asked_for() {
        let da = tempfile::tempdir().unwrap();
        let db = tempfile::tempdir().unwrap();
        touch(da.path(), ".git/config", "x\n");
        touch(db.path(), ".git/config", "y\n");
        let r = run(da.path(), db.path(), &Opts::default());
        assert!(r.rows.is_empty(), "{:?}", kinds(&r));
        assert_eq!(r.same, 0);
        let all = run(
            da.path(),
            db.path(),
            &Opts {
                hidden: true,
                ..Default::default()
            },
        );
        assert_eq!(kinds(&all), vec![(".git/config".into(), Kind::Differ)]);
    }

    #[test]
    fn a_mask_cuts_both_sides_so_it_hides_a_name_it_cannot_match() {
        let da = tempfile::tempdir().unwrap();
        let db = tempfile::tempdir().unwrap();
        touch(da.path(), "a.log", "1\n");
        touch(da.path(), "a.txt", "1\n");
        touch(db.path(), "a.log", "2\n");
        let logs = run(
            da.path(),
            db.path(),
            &Opts {
                patterns: vec!["*.log".into()],
                ..Default::default()
            },
        );
        assert_eq!(kinds(&logs), vec![("a.log".into(), Kind::Differ)]);
        let all = run(da.path(), db.path(), &Opts::default());
        assert_eq!(
            kinds(&all),
            vec![
                ("a.log".into(), Kind::Differ),
                ("a.txt".into(), Kind::OnlyA)
            ]
        );
    }

    #[test]
    fn a_name_written_with_another_case_pairs_when_the_folders_allow_it() {
        let da = tempfile::tempdir().unwrap();
        let db = tempfile::tempdir().unwrap();
        touch(da.path(), "Report.TXT", "same\n");
        touch(db.path(), "report.txt", "same\n");
        let exact = run(da.path(), db.path(), &Opts::default());
        assert_eq!(
            kinds(&exact),
            vec![
                ("Report.TXT".into(), Kind::OnlyA),
                ("report.txt".into(), Kind::OnlyB),
            ]
        );
        let loose = run(
            da.path(),
            db.path(),
            &Opts {
                ignore_case: true,
                ..Default::default()
            },
        );
        assert_eq!(loose.same, 1, "{:?}", kinds(&loose));
        assert!(loose.rows.is_empty());
    }

    #[test]
    fn a_link_that_points_nowhere_is_answered_as_unknown_and_the_run_goes_on() {
        let da = tempfile::tempdir().unwrap();
        let db = tempfile::tempdir().unwrap();
        let (gone, sub) = (da.path().join("gone.log"), da.path().join("sub.dir"));
        #[cfg(unix)]
        {
            std::os::unix::fs::symlink("nowhere", &gone).unwrap();
            std::os::unix::fs::symlink("nowhere", &sub).unwrap();
        }
        #[cfg(windows)]
        {
            std::os::windows::fs::symlink_file("nowhere.log", &gone).unwrap();
            std::os::windows::fs::symlink_file("nowhere.log", &sub).unwrap();
        }
        touch(db.path(), "gone.log", "x\n");
        touch(db.path(), "sub.dir/inside.log", "x\n");
        touch(da.path(), "next.log", "n\n");
        touch(db.path(), "next.log", "n\n");
        let r = run(da.path(), db.path(), &Opts::default());
        assert_eq!(r.clash, 0, "{:?}", kinds(&r));
        assert_eq!(r.differ, 0, "{:?}", kinds(&r));
        assert!(
            r.errors.is_empty(),
            "a name the listing gave is not a folder that would not list: {:?}",
            r.errors
        );
        #[cfg(any(unix, windows))]
        {
            assert_eq!(r.same, 1, "{:?}", kinds(&r));
            assert_eq!(r.unknown, 2, "{:?}", kinds(&r));
            assert_eq!(
                kinds(&r),
                vec![
                    ("gone.log".into(), Kind::Unknown),
                    ("sub.dir".into(), Kind::Unknown),
                ]
            );
            assert_eq!(r.read, 1, "the only pair that could be read was next.log");
            assert_eq!(
                (r.bytes_a, r.bytes_b),
                (2, 4),
                "a name no one can see holds no bytes"
            );
        }
    }

    #[test]
    fn a_folder_that_is_not_there_is_an_answer_of_its_own() {
        let db = tempfile::tempdir().unwrap();
        touch(db.path(), "keep.log", "k\n");
        let c = CancelToken::new();
        let missing = Path::new("/no-such-folder-anywhere-41f");
        let e = compare(missing, db.path(), &Opts::default(), &c, None).unwrap_err();
        assert!(
            e.kind() == io::ErrorKind::NotFound,
            "the run said {e} instead of saying it is not there"
        );
        let not_a_folder = compare(
            &db.path().join("keep.log"),
            db.path(),
            &Opts::default(),
            &c,
            None,
        )
        .unwrap_err();
        assert_eq!(not_a_folder.kind(), io::ErrorKind::InvalidInput);
    }

    #[test]
    fn a_run_stopped_on_the_way_keeps_what_it_knew() {
        let da = tempfile::tempdir().unwrap();
        let db = tempfile::tempdir().unwrap();
        for i in 0..1000 {
            touch(da.path(), &format!("f{i}.log"), "one\n");
            touch(db.path(), &format!("f{i}.log"), "two\n");
        }
        let c = CancelToken::new();
        let p = Progress::default();
        // Stop the walk as soon as it has counted one name, so it is asked to halt with nearly the
        // whole folder still walking. The watcher is waiting before the run starts, and a thousand
        // names take milliseconds, so the stop is heard long before the answer is done.
        let (watch, token) = (p.clone(), c.clone());
        let guard = std::thread::spawn(move || {
            for _ in 0..2000 {
                if watch.done() > 0 {
                    token.cancel();
                    return;
                }
                std::thread::sleep(std::time::Duration::from_millis(1));
            }
        });
        let r = compare(da.path(), db.path(), &Opts::default(), &c, Some(&p)).unwrap();
        guard.join().unwrap();
        assert!(r.cancelled, "a walk that was stopped did not say so");
        assert!(
            !r.rows.is_empty(),
            "a run that stopped kept nothing it knew"
        );
        assert!(
            r.rows.len() < 1000,
            "{} rows for a run that stopped early",
            r.rows.len()
        );
        assert!(p.done() > 0, "the walk counted nothing for the bar");
    }

    #[test]
    fn a_run_asked_for_before_it_starts_writes_no_rows_and_says_so() {
        let da = tempfile::tempdir().unwrap();
        let db = tempfile::tempdir().unwrap();
        touch(da.path(), "a.log", "one\n");
        touch(db.path(), "a.log", "two\n");
        let c = CancelToken::new();
        c.cancel();
        let r = compare(da.path(), db.path(), &Opts::default(), &c, None).unwrap();
        assert!(r.cancelled);
        assert!(r.rows.is_empty(), "{:?}", kinds(&r));
        assert_eq!((r.differ, r.same, r.read), (0, 0, 0));
    }

    #[test]
    fn the_same_bytes_of_two_big_files_answer_without_holding_them() {
        let da = tempfile::tempdir().unwrap();
        let db = tempfile::tempdir().unwrap();
        let block = vec![7u8; CHUNK * 3 + 11];
        std::fs::write(da.path().join("big.bin"), &block).unwrap();
        let mut last = block.clone();
        *last.last_mut().unwrap() = 8;
        std::fs::write(db.path().join("big.bin"), &last).unwrap();
        let r = run(da.path(), db.path(), &Opts::default());
        assert_eq!((r.differ, r.read), (1, 1));
        std::fs::write(db.path().join("big.bin"), &block).unwrap();
        let same = run(da.path(), db.path(), &Opts::default());
        assert_eq!(same.same, 1);
        assert!(same.rows.is_empty(), "{:?}", kinds(&same));
    }

    #[test]
    fn an_empty_folder_against_a_full_one_answers_for_every_name_it_holds() {
        let da = tempfile::tempdir().unwrap();
        let db = tempfile::tempdir().unwrap();
        touch(da.path(), "keep/a.log", "1\n");
        touch(da.path(), "keep/b.log", "22\n");
        touch(da.path(), "top.log", "333\n");
        let r = run(db.path(), da.path(), &Opts::default());
        assert_eq!(
            kinds(&r),
            vec![
                ("keep".into(), Kind::OnlyB),
                ("top.log".into(), Kind::OnlyB),
            ]
        );
        assert_eq!((r.only_b, r.only_a), (2, 0));
        let keep = &r.rows[0];
        assert_eq!((keep.files, keep.bytes), (2, 5));
        assert_eq!(r.bytes_b, 5 + 4);
    }
}
