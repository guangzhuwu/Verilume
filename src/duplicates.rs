//! Finding the files of one folder that hold the same bytes: what [`find`] answers, and nothing else.
//! The window shows the groups, opens a pair of them in the file comparison and moves a copy to the
//! Recycle Bin; the command line prints them.
//!
//! The walk never holds the tree: one level of folder names at a time, and a `Vec` of the files it
//! found, each with the size the listing already gave it. Two files of different sizes cannot be the
//! same bytes, so the size settles most of a folder before a byte of it is read; of the files whose
//! size repeated, only the front pages are read next, and only what still agrees after that is read
//! whole. A folder of a hundred thousand files where thirty are copies costs thirty-odd reads, not a
//! hundred thousand.
//!
//! Bytes are never trusted from memory: two names can stand on the same bytes without either being a
//! copy of the other, which is what a hard link is, so a group says how many sets of bytes it really
//! stands on and prices its waste with that rather than with the number of names. Where the system
//! cannot say which bytes a name stands on, every name is taken as its own, which is the answer that
//! overstates the waste rather than the one that hides it.

use std::collections::{HashMap, HashSet};
use std::fs::File;
use std::hash::{DefaultHasher, Hasher};
use std::io::{self, Read};
use std::path::{Path, PathBuf};

use crate::find_files::wildcard;
use crate::jobs::{CancelToken, Progress};
use crate::limits::Skips;
use sha2::{Digest, Sha256};

/// Files a walk keeps before it says it stopped rather than go on, the groups it reports, and how
/// deep it goes before it calls what it cannot see uncounted.
const MAX_FILES: u64 = 1_000_000;
const MAX_GROUPS: usize = 50_000;
const MAX_DEPTH: u32 = 64;
/// Bytes read from the front of a file before anything is read whole. Copies of one file agree here
/// whether or not they agree everywhere, so this answers most pairs on its own. A file no longer than
/// a page is read whole by the page, which is why such a file needs no third look.
pub const HEAD: usize = 1 << 16;
/// Bytes of a file read at a time while it is digested.
const CHUNK: usize = 1 << 18;

/// One file the walk met, named by where it sits under the folder that was asked about.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Found {
    pub rel: PathBuf,
    pub size: u64,
    /// Which bytes the name stands on, for the systems that can say: two names of one file are not
    /// two copies of it. `None` where the system cannot tell, which leaves every name its own file.
    pub id: Option<(u64, u64)>,
}

/// Files whose bytes turned out to agree. The names are in folder order, so the first is the one a
/// sweep leaves where it is and the rest are the ones it offers to move away.
#[derive(Clone, Debug)]
pub struct Group {
    pub size: u64,
    /// The SHA-256 of the bytes every name in the group stands on, in hex, which is what the window
    /// and the command line show and what a caller can weigh one more file against afterwards.
    pub hash: String,
    pub files: Vec<Found>,
}

impl Group {
    /// How many sets of bytes the names stand on, which is one when they are one file under several
    /// names and the number of names when each of them holds its own copy.
    pub fn unique(&self) -> u64 {
        let mut ids: Vec<(u64, u64)> = Vec::with_capacity(self.files.len());
        for f in &self.files {
            match f.id {
                Some(id) if !ids.contains(&id) => ids.push(id),
                Some(_) => {}
                None => ids.push((ids.len() as u64, !0)),
            }
        }
        ids.len() as u64
    }

    /// Bytes the folder gives up if every name but one of the group is removed. Names of one and the
    /// same file hold nothing of their own, so giving one up gives up nothing and is not counted.
    pub fn wasted(&self) -> u64 {
        self.size.saturating_mul(self.unique().saturating_sub(1))
    }
}

/// What the run is asked to look at.
#[derive(Clone, Debug)]
pub struct Opts {
    /// Files smaller than this are left out of the answer and counted as skipped. A folder is full of
    /// empty and one-line files that are copies of nothing anyone cares about.
    pub min_size: u64,
    /// Names beginning with a dot, which are left out by default: a folder's `.git` is a tree of
    /// copies of objects by design, and moving them away would break the folder that holds them.
    pub hidden: bool,
    /// Masks a file's name must fit before it is looked at. Empty means every name.
    pub patterns: Vec<String>,
}

impl Default for Opts {
    fn default() -> Self {
        Opts {
            min_size: 1,
            hidden: false,
            patterns: Vec::new(),
        }
    }
}

/// What the folder turned out to hold.
#[derive(Clone, Debug, Default)]
pub struct Report {
    /// The groups of files with the same bytes, the ones that waste most first.
    pub groups: Vec<Group>,
    /// Bytes the groups hold more than once, summed over the groups.
    pub wasted: u64,
    /// Names beyond the one each group keeps, which is what a sweep would move to the Recycle Bin.
    /// [`Report::wasted`] is what they are worth, which is less when names share their bytes.
    pub dupes: u64,
    /// Files the walk took, whether or not their size repeated.
    pub files: u64,
    /// Bytes of those files.
    pub bytes: u64,
    /// Files left out because they were smaller than what was asked for.
    pub skipped: u64,
    /// Files whose front page was read.
    pub heads: u64,
    /// Files read whole, which for a file no longer than a page is what the page itself already did.
    pub hashed: u64,
    /// Bytes of those reads, which is what the run cost.
    pub read_bytes: u64,
    /// Files whose size repeated, which is everything past the answer the listing gave for free.
    pub candidates: u64,
    /// Folders the walk would have gone into but for the depth it stops at.
    pub too_deep: u64,
    pub cancelled: bool,
    /// The run stopped at one of its limits, so the answer is the beginning of the folder.
    pub capped: bool,
    /// Files left out when the file limit was reached.
    pub skipped_files: u64,
    /// Groups left out when the group limit was reached.
    pub skipped_groups: u64,
    /// What would not open or would not list, with what the system said about it.
    pub errors: Vec<(PathBuf, String)>,
}

impl Report {
    /// How many files the folder holds more than once.
    pub fn in_groups(&self) -> u64 {
        self.groups.iter().map(|g| g.files.len() as u64).sum()
    }

    /// Files, groups and folders left out under the walk's limits, each named with its limit.
    pub fn skips(&self) -> Skips {
        let mut s = Skips::new();
        s.record(
            "duplicates.files",
            self.skipped_files,
            "files",
            "MAX_FILES",
            MAX_FILES,
            "files",
        );
        s.record(
            "duplicates.groups",
            self.skipped_groups,
            "groups",
            "MAX_GROUPS",
            MAX_GROUPS as u64,
            "groups",
        );
        s.record(
            "duplicates.depth",
            self.too_deep,
            "folders",
            "MAX_DEPTH",
            MAX_DEPTH as u64,
            "levels",
        );
        s
    }
}

/// Walks `dir` and answers which of its files hold the same bytes. A folder asked for that is not a
/// folder, or will not read, has no answer: the run says so instead of reporting a folder of nothing.
/// A run that was stopped on the way keeps the groups it settled and says that it was stopped, which
/// is an answer a window can show, rather than the nothing that would look like a clean folder.
pub fn find(
    dir: &Path,
    opts: &Opts,
    cancel: &CancelToken,
    progress: Option<&Progress>,
) -> io::Result<Report> {
    let md = std::fs::metadata(dir)?;
    if !md.is_dir() {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            format!("{} is not a folder", dir.display()),
        ));
    }
    let mut run = Run {
        root: dir,
        opts,
        cancel,
        progress,
        out: Report::default(),
        stopped: false,
        files: Vec::new(),
    };
    run.walk();
    run.settle();
    Ok(run.out)
}

/// Compares only the files in `paths`, with `root` as the folder their relative names are shown
/// against. The list is the whole scope: hidden names and name masks describe a walk and are not
/// applied again here, while `min_size` still leaves out files too small to be worth a group.
pub fn find_list(
    root: &Path,
    paths: &[PathBuf],
    opts: &Opts,
    cancel: &CancelToken,
    progress: Option<&Progress>,
) -> io::Result<Report> {
    let mut run = Run {
        root,
        opts,
        cancel,
        progress,
        out: Report::default(),
        stopped: false,
        files: Vec::new(),
    };
    run.list(paths);
    run.settle();
    Ok(run.out)
}

struct Run<'a> {
    /// The folder that was asked about: every name the walk kept is relative to it, so this is what a
    /// later phase adds it back to before it can open the file.
    root: &'a Path,
    opts: &'a Opts,
    cancel: &'a CancelToken,
    progress: Option<&'a Progress>,
    out: Report,
    /// Set as soon as a phase has to stop, so no later one claims more than the run knows.
    stopped: bool,
    files: Vec<Found>,
}

/// What reading a file's front page turned out to be: the whole answer for a short file, and for a
/// long one only a reason to read the rest, or none at all.
enum Page {
    /// The file was no longer than a page, so its digest is the answer and nothing is read again.
    Whole(String),
    /// The sum of the page, which two files holding different bytes do not share.
    Head(u64),
    /// The file would not open, or had changed since the folder listed it, so nothing is known.
    Broken,
}

impl Run<'_> {
    /// One level of folders at a time, so the run holds a level rather than the tree, and a link to a
    /// folder is not climbed, which is what keeps a tree pointing back at itself from running away.
    fn walk(&mut self) {
        let mut level = vec![(PathBuf::new(), self.root.to_path_buf())];
        let mut depth = 0u32;
        while !level.is_empty() && !self.stopped {
            depth += 1;
            if depth > MAX_DEPTH {
                self.out.too_deep += level.len() as u64;
                return;
            }
            let mut next = Vec::new();
            for (rel, here) in level.drain(..) {
                let Ok(entries) = std::fs::read_dir(&here) else {
                    // The names under it are neither copies nor not-copies, so the folder is said
                    // about rather than passed over as though it held nothing.
                    self.out
                        .errors
                        .push((rel, io::Error::last_os_error().to_string()));
                    continue;
                };
                for e in entries.flatten() {
                    if self.cancel.is_cancelled() {
                        self.stop(true);
                        return;
                    }
                    let name = e.file_name().to_string_lossy().into_owned();
                    if !self.opts.hidden && name.starts_with('.') {
                        continue;
                    }
                    let at = rel.join(&name);
                    let path = e.path();
                    let Ok(md) = std::fs::metadata(&path) else {
                        self.out
                            .errors
                            .push((at, io::Error::last_os_error().to_string()));
                        continue;
                    };
                    if md.is_dir() {
                        if !e.file_type().is_ok_and(|t| t.is_symlink()) {
                            next.push((at, path));
                        }
                        continue;
                    }
                    if !self.fits(&name) {
                        continue;
                    }
                    self.out.files += 1;
                    self.out.bytes += md.len();
                    if let Some(p) = self.progress {
                        p.add(1);
                    }
                    if md.len() < self.opts.min_size {
                        self.out.skipped += 1;
                        continue;
                    }
                    if self.files.len() as u64 >= MAX_FILES {
                        self.out.capped = true;
                        self.out.skipped_files += 1;
                        self.stopped = true;
                        return;
                    }
                    self.files.push(Found {
                        rel: at,
                        size: md.len(),
                        id: identity(&md),
                    });
                }
            }
            level = next;
        }
    }

    /// The given files, in the order they were handed over: no folder is walked and the walk's
    /// hidden and name filters are not applied a second time to a list already chosen.
    fn list(&mut self, paths: &[PathBuf]) {
        let mut seen: HashSet<&PathBuf> = HashSet::new();
        for path in paths {
            if !seen.insert(path) {
                continue;
            }
            if self.cancel.is_cancelled() {
                self.stop(true);
                return;
            }
            let rel = match path.strip_prefix(self.root) {
                Ok(r) if r.as_os_str().is_empty() => PathBuf::from("."),
                Ok(r) => r.to_path_buf(),
                Err(_) => path.clone(),
            };
            let Ok(md) = std::fs::metadata(path) else {
                self.out
                    .errors
                    .push((rel, io::Error::last_os_error().to_string()));
                continue;
            };
            if !md.is_file() {
                self.out
                    .errors
                    .push((rel, format!("{} is not a file", path.display())));
                continue;
            }
            self.out.files += 1;
            self.out.bytes += md.len();
            if let Some(p) = self.progress {
                p.add(1);
            }
            if md.len() < self.opts.min_size {
                self.out.skipped += 1;
                continue;
            }
            if self.files.len() as u64 >= MAX_FILES {
                self.out.capped = true;
                self.out.skipped_files += 1;
                self.stopped = true;
                return;
            }
            self.files.push(Found {
                rel,
                size: md.len(),
                id: identity(&md),
            });
        }
    }

    /// The files whose size repeated, then their front pages, then their whole bytes. Each phase hands
    /// the next one only what it could not answer.
    fn settle(&mut self) {
        let mut by_size: HashMap<u64, Vec<Found>> = HashMap::new();
        for f in self.files.drain(..) {
            by_size.entry(f.size).or_default().push(f);
        }
        let mut sizes: Vec<u64> = by_size
            .iter()
            .filter(|(_, v)| v.len() > 1)
            .map(|(s, _)| *s)
            .collect();
        sizes.sort_unstable();
        // The size is part of the key because a group is one size, which keeps a digest that repeats
        // by accident from joining files that no folder could hold twice at once anyway.
        let mut by_hash: HashMap<(u64, String), Vec<Found>> = HashMap::new();
        for size in sizes {
            if self.stopped {
                break;
            }
            let list = by_size.remove(&size).unwrap_or_default();
            self.out.candidates += list.len() as u64;
            let mut by_head: HashMap<u64, Vec<Found>> = HashMap::new();
            for f in list {
                if self.cancel.is_cancelled() {
                    self.stop(true);
                    break;
                }
                match self.page(&f.rel, f.size) {
                    Page::Whole(hash) => by_hash.entry((size, hash)).or_default().push(f),
                    Page::Head(sum) => by_head.entry(sum).or_default().push(f),
                    Page::Broken => {
                        if self.stopped {
                            break;
                        }
                    }
                }
            }
            for (_, list) in by_head {
                if list.len() > 1 {
                    self.whole(&mut by_hash, size, list);
                }
                if self.stopped {
                    break;
                }
            }
        }
        drop(by_size);
        let mut groups: Vec<Group> = by_hash
            .into_iter()
            .filter(|(_, files)| files.len() > 1)
            .map(|((size, hash), mut files)| {
                // A folder lists its names in whatever order it keeps them, which is not an answer
                // anyone can compare between two runs of the same folder.
                files.sort_by(|a, b| a.rel.cmp(&b.rel));
                Group { size, hash, files }
            })
            .collect();
        groups.sort_by(|a, b| {
            b.wasted()
                .cmp(&a.wasted())
                .then_with(|| a.files[0].rel.cmp(&b.files[0].rel))
        });
        if groups.len() > MAX_GROUPS {
            self.out.skipped_groups = groups.len() as u64 - MAX_GROUPS as u64;
            groups.truncate(MAX_GROUPS);
            self.out.capped = true;
        }
        self.out.dupes = groups.iter().map(|g| g.files.len() as u64 - 1).sum();
        self.out.wasted = groups.iter().map(Group::wasted).sum();
        self.out.groups = groups;
    }

    /// The files whose front pages agreed, read the rest of the way. A page agrees for copies and for
    /// files made the same way and changed afterwards, which is what this settles.
    fn whole(&mut self, by: &mut HashMap<(u64, String), Vec<Found>>, size: u64, list: Vec<Found>) {
        for f in list {
            if self.cancel.is_cancelled() {
                self.stop(true);
                return;
            }
            let Some(hash) = self.digest(&f.rel, size) else {
                if self.stopped {
                    return;
                }
                continue;
            };
            self.out.hashed += 1;
            by.entry((size, hash)).or_default().push(f);
        }
    }

    /// The front of a file, which for a file no longer than a page is the whole of it.
    fn page(&mut self, rel: &Path, size: u64) -> Page {
        let want = (size as usize).min(HEAD);
        let mut buf = vec![0u8; want];
        let mut f = match self.open(rel) {
            Some(f) => f,
            None => return Page::Broken,
        };
        let Some(got) = self.read_into(&mut f, &mut buf, rel) else {
            return Page::Broken;
        };
        if got != want {
            // The file held less than the folder said it did, which is a file the run has no answer
            // for: what it is now is not what the size was asked about.
            self.stale(rel, size, got as u64);
            return Page::Broken;
        }
        self.out.heads += 1;
        if size > HEAD as u64 {
            let mut h = DefaultHasher::new();
            h.write(&buf);
            return Page::Head(h.finish());
        }
        self.out.hashed += 1;
        Page::Whole(hex(&buf))
    }

    /// A file's whole bytes in hex, or `None` when it would not open, would not read, or had changed
    /// since the folder listed it.
    fn digest(&mut self, rel: &Path, size: u64) -> Option<String> {
        let mut f = self.open(rel)?;
        let mut h = Sha256::new();
        let mut buf = vec![0u8; CHUNK];
        let mut got = 0u64;
        loop {
            if self.cancel.is_cancelled() {
                self.stop(true);
                return None;
            }
            let n = self.fill(&mut f, &mut buf, rel)?;
            if n == 0 {
                break;
            }
            h.update(&buf[..n]);
            got += n as u64;
            self.out.read_bytes += n as u64;
        }
        if got != size {
            self.stale(rel, size, got);
            return None;
        }
        let out = h.finalize();
        Some(out.iter().map(|b| format!("{b:02x}")).collect::<String>())
    }

    /// Reads until `buf` is full and says how much came, which is the question a page asks: the file
    /// that ends early has changed, and the one that will not read is not known at all.
    fn read_into(&mut self, f: &mut File, buf: &mut [u8], rel: &Path) -> Option<usize> {
        let mut got = 0;
        while got < buf.len() {
            let n = self.fill(f, &mut buf[got..], rel)?;
            if n == 0 {
                break;
            }
            got += n;
        }
        self.out.read_bytes += got as u64;
        Some(got)
    }

    /// Reads what it can into `buf` and says how much, which is all a caller needs to know: the empty
    /// read that ends a file is not an error, and a read broken only to be tried again is not either.
    fn fill(&mut self, f: &mut File, buf: &mut [u8], rel: &Path) -> Option<usize> {
        loop {
            match f.read(buf) {
                Ok(n) => return Some(n),
                Err(e) if e.kind() == io::ErrorKind::Interrupted => {}
                Err(e) => {
                    self.out.errors.push((rel.to_path_buf(), e.to_string()));
                    return None;
                }
            }
        }
    }

    fn open(&mut self, rel: &Path) -> Option<File> {
        match File::open(self.root.join(rel)) {
            Ok(f) => Some(f),
            Err(e) => {
                self.out.errors.push((rel.to_path_buf(), e.to_string()));
                None
            }
        }
    }

    /// The listing said one size and the file held another, which means the folder changed while it
    /// was being read. The file is dropped and the report says why, rather than the run quietly
    /// answering for bytes it never saw.
    fn stale(&mut self, rel: &Path, size: u64, got: u64) {
        self.out.errors.push((
            rel.to_path_buf(),
            format!("the folder said {size} bytes and the file held {got}"),
        ));
    }

    fn stop(&mut self, cancelled: bool) {
        self.out.cancelled = self.out.cancelled || cancelled;
        self.stopped = true;
    }

    fn fits(&self, name: &str) -> bool {
        self.opts.patterns.is_empty() || self.opts.patterns.iter().any(|p| wildcard(p, name))
    }
}

/// The SHA-256 of bytes, in hex.
fn hex(buf: &[u8]) -> String {
    Sha256::digest(buf)
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect::<String>()
}

/// Which bytes a name stands on, where the system can say. Two names of one file hold the same bytes
/// without either being a copy of the other, and the waste an answer prices has to know that.
fn identity(md: &std::fs::Metadata) -> Option<(u64, u64)> {
    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt;
        Some((md.dev(), md.ino()))
    }
    #[cfg(not(unix))]
    {
        let _ = md;
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn touch(dir: &Path, rel: &str, text: &[u8]) -> PathBuf {
        let p = dir.join(rel);
        std::fs::create_dir_all(p.parent().unwrap()).unwrap();
        std::fs::write(&p, text).unwrap();
        p
    }

    fn run(dir: &Path, opts: &Opts) -> Report {
        let c = CancelToken::new();
        find(dir, opts, &c, None).unwrap()
    }

    fn first(r: &Report) -> Vec<String> {
        r.groups
            .iter()
            .map(|g| g.files[0].rel.to_string_lossy().into_owned())
            .collect()
    }

    fn bytes(n: usize, b: u8) -> Vec<u8> {
        vec![b; n]
    }

    #[test]
    fn two_names_of_one_content_are_a_group_worth_what_the_copy_costs() {
        let d = tempfile::tempdir().unwrap();
        touch(d.path(), "keep.log", b"ERROR the disk is full\n");
        touch(d.path(), "old/keep.log", b"ERROR the disk is full\n");
        let r = run(d.path(), &Opts::default());
        assert_eq!(r.groups.len(), 1, "{:?}", first(&r));
        let g = &r.groups[0];
        assert_eq!(g.files.len(), 2);
        assert_eq!(g.unique(), 2, "two files were taken for one");
        assert_eq!((g.wasted(), r.dupes), (23, 1));
        assert_eq!((r.wasted, r.files, r.bytes, r.in_groups()), (23, 2, 46, 2));
    }

    #[test]
    fn the_group_carries_the_digest_of_the_bytes_it_holds() {
        let d = tempfile::tempdir().unwrap();
        touch(d.path(), "a.bin", b"same\n");
        touch(d.path(), "b.bin", b"same\n");
        let r = run(d.path(), &Opts::default());
        assert_eq!(r.groups[0].hash, hex(b"same\n"));
        assert_eq!(r.groups[0].hash.len(), 64, "not a SHA-256 in hex");
    }

    #[test]
    fn a_size_that_repeats_with_other_bytes_is_no_group() {
        let d = tempfile::tempdir().unwrap();
        touch(d.path(), "a.log", b"aaaa\n");
        touch(d.path(), "b.log", b"bbbb\n");
        touch(d.path(), "c.log", b"cccc\n");
        let r = run(d.path(), &Opts::default());
        assert!(r.groups.is_empty(), "{:?}", first(&r));
        assert_eq!((r.files, r.candidates, r.hashed), (3, 3, 3));
        assert_eq!((r.dupes, r.wasted), (0, 0));
    }

    #[test]
    fn a_file_that_was_never_copied_is_never_read() {
        let d = tempfile::tempdir().unwrap();
        touch(d.path(), "one.log", &bytes(100, 1));
        touch(d.path(), "two.log", &bytes(200, 2));
        touch(d.path(), "three.log", &bytes(300, 3));
        let r = run(d.path(), &Opts::default());
        assert_eq!(r.files, 3);
        assert_eq!(
            (r.candidates, r.heads, r.hashed, r.read_bytes),
            (0, 0, 0, 0),
            "a folder of unique sizes cost {} bytes of reading",
            r.read_bytes
        );
        assert!(r.groups.is_empty());
    }

    #[test]
    fn a_pair_that_agrees_on_its_page_and_nowhere_else_is_settled_by_the_rest() {
        let d = tempfile::tempdir().unwrap();
        let a = bytes(HEAD + 1, 7);
        let mut b = bytes(HEAD + 1, 7);
        *b.last_mut().unwrap() = 8;
        touch(d.path(), "a.bin", &a);
        touch(d.path(), "b.bin", &b);
        let r = run(d.path(), &Opts::default());
        assert!(r.groups.is_empty(), "the page was taken for the file");
        assert_eq!((r.candidates, r.heads, r.hashed), (2, 2, 2));
        // The page and then the file: what the second look costs is the price of not reading a
        // folder's every byte for a pair the page could have answered alone.
        assert_eq!(r.read_bytes, 4 * HEAD as u64 + 2);
    }

    #[test]
    fn a_copy_of_a_big_file_is_found_without_holding_either() {
        let d = tempfile::tempdir().unwrap();
        let big = bytes(HEAD * 3 + 11, 9);
        touch(d.path(), "a.bin", &big);
        touch(d.path(), "sub/b.bin", &big);
        let r = run(d.path(), &Opts::default());
        assert_eq!(r.groups.len(), 1);
        let g = &r.groups[0];
        assert_eq!((g.size, g.files.len()), (big.len() as u64, 2));
        assert_eq!(g.hash, hex(&big));
        assert_eq!(g.wasted(), big.len() as u64);
        assert_eq!((r.files, r.candidates), (2, 2));
    }

    #[test]
    fn a_shorter_file_than_a_page_is_read_once_and_answered() {
        let d = tempfile::tempdir().unwrap();
        let small = bytes(1000, 4);
        touch(d.path(), "a.bin", &small);
        touch(d.path(), "b.bin", &small);
        let r = run(d.path(), &Opts::default());
        assert_eq!((r.groups.len(), r.heads, r.hashed), (1, 2, 2));
        assert_eq!(
            r.read_bytes, 2000,
            "the page read the file twice: {}",
            r.read_bytes
        );
    }

    #[test]
    fn the_groups_come_back_with_the_biggest_waste_first() {
        let d = tempfile::tempdir().unwrap();
        touch(d.path(), "pair.bin", &bytes(4096, 1));
        touch(d.path(), "pair2.bin", &bytes(4096, 1));
        for n in 0..4 {
            touch(d.path(), &format!("quad{n}.bin"), &bytes(2048, 2));
        }
        let r = run(d.path(), &Opts::default());
        assert_eq!(
            first(&r),
            vec!["quad0.bin".to_string(), "pair.bin".to_string()]
        );
        assert_eq!(
            r.groups.iter().map(Group::wasted).collect::<Vec<_>>(),
            vec![6144, 4096]
        );
        assert_eq!((r.dupes, r.wasted), (4, 10240));
    }

    #[test]
    fn empty_files_are_left_out_until_someone_asks_for_them() {
        let d = tempfile::tempdir().unwrap();
        for n in 0..3 {
            touch(d.path(), &format!("e{n}.log"), b"");
        }
        let r = run(d.path(), &Opts::default());
        assert_eq!((r.files, r.skipped, r.groups.len()), (3, 3, 0));
        let asked = run(
            d.path(),
            &Opts {
                min_size: 0,
                ..Default::default()
            },
        );
        assert_eq!(
            (asked.groups.len(), asked.in_groups(), asked.dupes),
            (1, 3, 2)
        );
        assert_eq!(asked.wasted, 0, "an empty file wastes nothing");
        assert_eq!(asked.read_bytes, 0);
    }

    #[test]
    fn masks_narrow_what_the_walk_looks_at() {
        let d = tempfile::tempdir().unwrap();
        for n in ["a.log", "b.log", "a.txt", "b.txt"] {
            touch(d.path(), n, b"copy\n");
        }
        let r = run(
            d.path(),
            &Opts {
                patterns: vec!["*.log".into()],
                ..Default::default()
            },
        );
        assert_eq!((r.files, r.groups.len(), r.in_groups()), (2, 1, 2));
        let all = run(d.path(), &Opts::default());
        assert_eq!((all.files, all.groups.len(), all.in_groups()), (4, 1, 4));
    }

    #[test]
    fn hidden_names_are_left_out_unless_asked() {
        let d = tempfile::tempdir().unwrap();
        touch(d.path(), "cache/.a", b"same\n");
        touch(d.path(), "cache/.b", b"same\n");
        let r = run(d.path(), &Opts::default());
        assert_eq!(r.files, 0);
        let asked = run(
            d.path(),
            &Opts {
                hidden: true,
                ..Default::default()
            },
        );
        assert_eq!((asked.files, asked.groups.len()), (2, 1));
    }

    #[test]
    fn the_names_of_a_group_come_back_in_folder_order() {
        let d = tempfile::tempdir().unwrap();
        touch(d.path(), "two/a.log", b"1\n");
        touch(d.path(), "one/deep/b.log", b"1\n");
        touch(d.path(), "one/a.log", b"1\n");
        let r = run(d.path(), &Opts::default());
        assert_eq!(r.groups.len(), 1);
        assert_eq!(
            r.groups[0]
                .files
                .iter()
                .map(|f| f.rel.clone())
                .collect::<Vec<_>>(),
            vec![
                PathBuf::from("one/a.log"),
                PathBuf::from("one/deep/b.log"),
                PathBuf::from("two/a.log"),
            ],
            "the names came back in the order the disk kept them"
        );
    }

    #[test]
    fn a_missing_folder_has_no_answer() {
        let d = tempfile::tempdir().unwrap();
        let c = CancelToken::new();
        assert!(find(&d.path().join("nope"), &Opts::default(), &c, None).is_err());
        let file = touch(d.path(), "a.log", b"x\n");
        let e = find(&file, &Opts::default(), &c, None).unwrap_err();
        assert_eq!(e.kind(), io::ErrorKind::InvalidInput, "{e}");
    }

    #[cfg(unix)]
    #[test]
    fn a_name_that_will_not_read_is_said_about() {
        let d = tempfile::tempdir().unwrap();
        touch(d.path(), "a.log", b"copy\n");
        touch(d.path(), "b.log", b"copy\n");
        std::os::unix::fs::symlink(d.path().join("gone.log"), d.path().join("gone-link.log"))
            .unwrap();
        let r = run(d.path(), &Opts::default());
        assert_eq!(r.groups.len(), 1);
        assert_eq!(r.files, 2, "a name that is not there was counted");
        assert!(
            r.errors
                .iter()
                .any(|(p, _)| p == Path::new("gone-link.log")),
            "{:?}",
            r.errors
        );
    }

    #[test]
    fn a_run_asked_for_before_it_starts_finds_nothing_and_says_so() {
        let d = tempfile::tempdir().unwrap();
        touch(d.path(), "a.log", b"copy\n");
        touch(d.path(), "b.log", b"copy\n");
        let c = CancelToken::new();
        c.cancel();
        let r = find(d.path(), &Opts::default(), &c, None).unwrap();
        assert!(r.cancelled);
        assert!(r.groups.is_empty(), "{:?}", first(&r));
        assert_eq!((r.files, r.heads, r.hashed), (0, 0, 0));
    }

    #[test]
    fn a_run_stopped_on_the_way_keeps_what_it_knew() {
        let d = tempfile::tempdir().unwrap();
        for n in 0..1000 {
            touch(d.path(), &format!("k{n}.log"), b"copy\n");
            touch(d.path(), &format!("u{n}.log"), b"solo contents here\n");
        }
        let c = CancelToken::new();
        let p = Progress::default();
        // Stop the walk as soon as it has counted one name, so it is asked to halt with nearly the
        // whole folder still walking. The watcher is waiting before the run starts, and a couple of
        // thousand names take milliseconds, so the stop is heard long before the answer is done.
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
        let r = find(d.path(), &Opts::default(), &c, Some(&p)).unwrap();
        guard.join().unwrap();
        assert!(r.cancelled, "a run that was stopped did not say so");
        assert!(
            r.files < 2000,
            "{} files for a run that stopped early",
            r.files
        );
        assert!(p.done() > 0, "the walk counted nothing for the bar");
    }

    #[test]
    fn a_name_past_the_depth_is_counted_instead_of_walked() {
        let d = tempfile::tempdir().unwrap();
        let mut deep = d.path().to_path_buf();
        for n in 0..MAX_DEPTH + 6 {
            deep = deep.join(format!("l{n}"));
        }
        std::fs::create_dir_all(&deep).unwrap();
        touch(&deep, "bottom.log", b"copy\n");
        touch(d.path(), "top.log", b"copy\n");
        let r = run(d.path(), &Opts::default());
        assert!(r.too_deep > 0, "the walk said nothing about the depth");
        assert_eq!(r.files, 1, "what sits below the depth was answered for");
    }

    #[cfg(unix)]
    #[test]
    fn two_names_of_one_file_are_not_a_copy_of_it() {
        let d = tempfile::tempdir().unwrap();
        let one = touch(d.path(), "real.log", b"only one of these\n");
        std::fs::hard_link(&one, d.path().join("also.log")).unwrap();
        let r = run(d.path(), &Opts::default());
        assert_eq!(r.groups.len(), 1, "{:?}", first(&r));
        let g = &r.groups[0];
        assert_eq!(g.files.len(), 2, "the second name was not seen");
        assert_eq!(g.unique(), 1, "one file was taken for two");
        assert_eq!((g.wasted(), r.wasted, r.dupes), (0, 0, 1));
    }

    #[cfg(unix)]
    #[test]
    fn a_link_to_a_file_is_read_as_the_file_and_a_link_to_a_folder_is_not_climbed() {
        let d = tempfile::tempdir().unwrap();
        let sub = d.path().join("sub");
        std::fs::create_dir(&sub).unwrap();
        let one = touch(d.path(), "real.log", b"a copy and a link\n");
        std::os::unix::fs::symlink(&one, sub.join("link.log")).unwrap();
        // A folder holding a link back to the folder above it, which is the shape that sends a
        // recursive walk away for good.
        std::os::unix::fs::symlink(d.path(), d.path().join("self")).unwrap();
        let r = run(d.path(), &Opts::default());
        assert_eq!(r.files, 2, "the tree was walked twice: {} files", r.files);
        assert_eq!(r.groups.len(), 1);
        let g = &r.groups[0];
        assert_eq!((g.files.len(), g.unique(), g.wasted()), (2, 1, 0));
    }

    #[test]
    fn an_explicit_list_compares_only_the_files_it_was_given() {
        let d = tempfile::tempdir().unwrap();
        let a = touch(d.path(), "a.log", b"same bytes\n");
        let b = touch(d.path(), "sub/b.log", b"same bytes\n");
        touch(d.path(), "c.log", b"same bytes\n");
        let s1 = touch(d.path(), "small1.log", b"x");
        let s2 = touch(d.path(), "small2.log", b"x");
        let c = CancelToken::new();
        let opts = Opts {
            min_size: 2,
            hidden: false,
            patterns: Vec::new(),
        };
        let r = find_list(d.path(), &[a, b, s1, s2], &opts, &c, None).unwrap();
        assert_eq!(r.groups.len(), 1, "{:?}", first(&r));
        let names: Vec<String> = r.groups[0]
            .files
            .iter()
            .map(|f| f.rel.to_string_lossy().into_owned())
            .collect();
        assert_eq!(names, ["a.log", "sub/b.log"]);
        assert_eq!((r.files, r.skipped, r.dupes), (4, 2, 1));
        assert!(r
            .groups
            .iter()
            .flat_map(|g| &g.files)
            .all(|f| f.rel != Path::new("c.log")));
    }

    #[test]
    fn an_explicit_list_does_not_apply_the_walk_filters_again() {
        let d = tempfile::tempdir().unwrap();
        let a = touch(d.path(), ".a.log", b"hidden copy\n");
        let b = touch(d.path(), "b.log", b"hidden copy\n");
        let c = CancelToken::new();
        let opts = Opts {
            min_size: 1,
            hidden: false,
            patterns: vec!["*.txt".into()],
        };
        let r = find_list(d.path(), &[a, b], &opts, &c, None).unwrap();
        assert_eq!(r.groups.len(), 1);
        assert_eq!(r.files, 2);
    }

    #[test]
    fn an_explicit_list_says_which_entries_could_not_be_used() {
        let d = tempfile::tempdir().unwrap();
        let good = touch(d.path(), "a.log", b"copy\n");
        let missing = d.path().join("gone.log");
        let c = CancelToken::new();
        let r = find_list(
            d.path(),
            &[good, missing, d.path().to_path_buf()],
            &Opts::default(),
            &c,
            None,
        )
        .unwrap();
        assert_eq!(r.files, 1);
        assert_eq!(r.errors.len(), 2, "{:?}", r.errors);
        assert!(r.errors.iter().any(|(p, _)| p == Path::new("gone.log")));
        assert!(r.errors.iter().any(|(p, _)| p == Path::new(".")));
    }
}
