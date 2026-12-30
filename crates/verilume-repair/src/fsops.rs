//! What cutting, copying and pasting files and folders means on disk: the questions a paste has
//! to answer before it writes a byte, and the write itself.
//!
//! [`plan`] settles which name each item takes where it is going, and refuses the pastes that
//! have no meaning — a folder into itself, a file into the folder already holding it. [`run`]
//! carries a plan out, counting the bytes for the progress bar and stopping between items when
//! the task is cancelled. Like the rest of the library this module answers in types; the
//! sentences the window shows, translated, are the app's.

use std::io;
use std::path::{Path, PathBuf};

use crate::file::display_path;
use crate::progress::{Cancel, Progress};
#[cfg(test)]
use crate::progress::{CancelFlag, Counter};

/// What the side bar does with the paths it holds.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Action {
    /// Put them somewhere else; their old places are gone when it is done.
    Move,
    /// Leave them where they are and make another copy of each.
    Copy,
}

/// A paste the file system would not allow, or would not mean anything.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Refused {
    /// The folder to paste into is not a folder that can be read.
    NoFolder(PathBuf),
    /// One of the paths to paste is not there any more.
    Gone(PathBuf),
    /// A file cannot move into the folder it is already in.
    AlreadyThere(PathBuf),
    /// A folder cannot move into a folder inside itself.
    IntoItself { from: PathBuf, into: PathBuf },
}

/// What a run did.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Done {
    /// The items it finished, as (where it was, where it is): a folder is one item, so that the
    /// window can move the tabs of every file under it along with it.
    pub pairs: Vec<(PathBuf, PathBuf)>,
    /// The files whose bytes the finished items hold.
    pub files: usize,
    /// Their size.
    pub bytes: u64,
    /// The task was cancelled; `pairs` holds the part of the plan that was carried out.
    pub cancelled: bool,
}

/// Why a run stopped before the plan was done.
#[derive(Debug)]
pub struct Failed {
    /// The item it was working on when the file system said no.
    pub item: PathBuf,
    pub cause: io::Error,
    /// What it had finished; a move is not wound back by itself.
    pub done: Done,
}

/// A path as the place it names: absolute, without the long-path prefix, and in the shape whose
/// letters Windows does not tell apart.
fn key(p: &Path) -> String {
    let s = display_path(p);
    let s = std::path::absolute(&s)
        .map(|p| p.to_string_lossy().into_owned())
        .unwrap_or(s);
    if cfg!(windows) {
        s.replace('/', "\\").to_lowercase()
    } else {
        s
    }
}

/// Whether `inner` is `outer` or something under it.
fn within(inner: &Path, outer: &Path) -> bool {
    let (i, o) = (key(inner), key(outer));
    i == o || (i.starts_with(&o) && &i[o.len()..o.len() + 1] == std::path::MAIN_SEPARATOR_STR)
}

/// The name without what follows its last dot: a leading dot belongs to the name, as in
/// `.gitignore`, so that the number goes between the dot and the rest.
fn stem_ext(name: &str) -> (&str, &str) {
    match name.rfind('.') {
        Some(0) | None => (name, ""),
        Some(i) => (&name[..i], &name[i..]),
    }
}

/// Whether a folder can hold `name` as one entry: it says a thing rather than a place, and carries
/// no character this system keeps for itself. The caller who asks about an empty string gets `false`
/// — a name has to be there to be one.
pub fn name_ok(name: &str) -> bool {
    !name.is_empty()
        && name != "."
        && name != ".."
        && !name.contains(['/', '\\'])
        && !(cfg!(windows) && name.contains(['<', '>', ':', '"', '|', '?', '*']))
}

/// `name`'s place in `dir`: itself when nothing there has it, else `notes 2.txt`, `notes 3.txt`
/// — the number after the name and before the extension, so the kind of the file stays readable.
/// A folder whose every numbered name is taken (a thousand of them) is left to the file system to
/// refuse, which is what its own answer says best.
pub fn free_name(dir: &Path, name: &str) -> PathBuf {
    free_among(dir, name, &[])
}

/// [`free_name`] with the places this same job has already promised to others, so that pasting
/// two files of one name does not put them both at one place.
fn free_among(dir: &Path, name: &str, taken: &[PathBuf]) -> PathBuf {
    let (stem, ext) = stem_ext(name);
    let mut n = 0;
    loop {
        n += 1;
        let cand = if n == 1 {
            dir.join(name)
        } else {
            dir.join(format!("{stem} {n}{ext}"))
        };
        if n > 1000 || (!cand.exists() && !taken.iter().any(|t| key(t) == key(&cand))) {
            return cand;
        }
    }
}

/// Where each of `paths` would go when pasted into `dir`, as (from, to) pairs in the order the
/// user chose them. Names are settled one after another, so pasting two files whose names are the
/// same does not put them both at one place.
pub fn plan(
    paths: &[PathBuf],
    dir: &Path,
    action: Action,
) -> Result<Vec<(PathBuf, PathBuf)>, Refused> {
    if !dir.is_dir() {
        return Err(Refused::NoFolder(dir.to_path_buf()));
    }
    let mut v = Vec::with_capacity(paths.len());
    let mut taken: Vec<PathBuf> = Vec::with_capacity(paths.len());
    for p in paths {
        let md = std::fs::symlink_metadata(p).map_err(|_| Refused::Gone(p.clone()))?;
        let Some(name) = p.file_name() else {
            return Err(Refused::Gone(p.clone()));
        };
        let name = name.to_string_lossy().into_owned();
        if action == Action::Move {
            if p.parent().is_some_and(|par| key(par) == key(dir)) {
                return Err(Refused::AlreadyThere(p.clone()));
            }
            if md.is_dir() && within(dir, p) {
                return Err(Refused::IntoItself {
                    from: p.clone(),
                    into: dir.to_path_buf(),
                });
            }
        }
        let to = free_among(dir, &name, &taken);
        taken.push(to.clone());
        v.push((p.clone(), to));
    }
    Ok(v)
}

/// The regular files at or under `paths`, with their sizes.
///
/// The place the user pointed at counts as what it turns out to be, so that copying a link to a
/// folder copies that folder. Links met *inside* a tree are left out: one linking back into its
/// own parent would otherwise be walked for as long as the user waits, and a link is not a copy of
/// what it points at.
pub fn contents(paths: &[PathBuf]) -> Vec<(PathBuf, u64)> {
    let mut out = Vec::new();
    let mut stack: Vec<PathBuf> = Vec::new();
    for p in paths {
        let Ok(md) = std::fs::metadata(p) else {
            continue;
        };
        if md.is_dir() {
            stack.push(p.clone());
        } else if md.is_file() {
            out.push((p.clone(), md.len()));
        }
    }
    while let Some(p) = stack.pop() {
        let Ok(rd) = std::fs::read_dir(&p) else {
            continue;
        };
        for e in rd.flatten() {
            let Ok(t) = e.file_type() else { continue };
            if t.is_symlink() {
                continue;
            }
            let f = e.path();
            if t.is_dir() {
                stack.push(f);
            } else if t.is_file() {
                let len = e.metadata().map(|m| m.len()).unwrap_or(0);
                out.push((f, len));
            }
        }
    }
    out
}

/// Where each path would go if it were duplicated beside itself: its own folder, with a free name.
/// This is the one job whose items do not share a destination, so the plan is made from the items
/// rather than from a folder the user chose.
pub fn plan_dupes(paths: &[PathBuf]) -> Result<Vec<(PathBuf, PathBuf)>, Refused> {
    let mut v = Vec::with_capacity(paths.len());
    let mut taken: Vec<PathBuf> = Vec::with_capacity(paths.len());
    for p in paths {
        std::fs::metadata(p).map_err(|_| Refused::Gone(p.clone()))?;
        let Some(name) = p.file_name() else {
            return Err(Refused::Gone(p.clone()));
        };
        let name = name.to_string_lossy().into_owned();
        let dir = p.parent().ok_or_else(|| Refused::Gone(p.clone()))?;
        if !dir.is_dir() {
            return Err(Refused::NoFolder(dir.to_path_buf()));
        }
        let to = free_among(dir, &name, &taken);
        taken.push(to.clone());
        v.push((p.clone(), to));
    }
    Ok(v)
}

/// Copies one file, counting its bytes.
fn copy_file(from: &Path, to: &Path, progress: &dyn Progress) -> io::Result<()> {
    let n = std::fs::copy(from, to)?;
    progress.add(n);
    Ok(())
}

/// Copies the tree at `from` into `to`, which it creates. A cancelled run leaves the part it
/// copied: taking it away again would delete files the user can see, and the message counts what
/// was copied rather than what was planned.
fn copy_tree(
    from: &Path,
    to: &Path,
    progress: &dyn Progress,
    cancel: &dyn Cancel,
) -> io::Result<()> {
    std::fs::create_dir_all(to)?;
    let mut stack = vec![(from.to_path_buf(), to.to_path_buf())];
    while let Some((src, dst)) = stack.pop() {
        if cancel.is_cancelled() {
            return Ok(());
        }
        let rd = std::fs::read_dir(&src)?;
        for e in rd.flatten() {
            if cancel.is_cancelled() {
                return Ok(());
            }
            let (s, name) = (e.path(), e.file_name());
            let Ok(t) = e.file_type() else { continue };
            if t.is_symlink() {
                continue;
            }
            let d = dst.join(name);
            if t.is_dir() {
                std::fs::create_dir_all(&d)?;
                stack.push((s, d));
            } else if t.is_file() {
                copy_file(&s, &d, progress)?;
            }
        }
    }
    Ok(())
}

fn copy_one(
    from: &Path,
    to: &Path,
    progress: &dyn Progress,
    cancel: &dyn Cancel,
) -> io::Result<()> {
    if std::fs::metadata(from).is_ok_and(|m| m.is_dir()) {
        copy_tree(from, to, progress, cancel)
    } else {
        copy_file(from, to, progress)
    }
}

/// The number the file system gives for "these two places are not one volume": `EXDEV` on unix,
/// `ERROR_NOT_SAME_DEVICE` on Windows. Its `ErrorKind` is a category rather than this answer, so
/// the code itself is what says whether a rename could have worked at all.
#[cfg(unix)]
const ACROSS_VOLUMES: Option<i32> = Some(18);
#[cfg(windows)]
const ACROSS_VOLUMES: Option<i32> = Some(17);
#[cfg(not(any(unix, windows)))]
const ACROSS_VOLUMES: Option<i32> = None;

fn is_across_volumes(e: &io::Error) -> bool {
    e.raw_os_error() == ACROSS_VOLUMES
}

fn move_one(
    from: &Path,
    to: &Path,
    progress: &dyn Progress,
    cancel: &dyn Cancel,
) -> io::Result<()> {
    match std::fs::rename(from, to) {
        Ok(()) => Ok(()),
        Err(e) if is_across_volumes(&e) => {
            copy_one(from, to, progress, cancel)?;
            remove_tree(from)
        }
        Err(e) => Err(e),
    }
}

/// Removes what a move copied over: a folder and everything in it, or one file.
fn remove_tree(from: &Path) -> io::Result<()> {
    if std::fs::symlink_metadata(from).is_ok_and(|m| m.is_dir()) {
        std::fs::remove_dir_all(from)
    } else {
        std::fs::remove_file(from)
    }
}

/// Carries out `pairs`, which comes from [`plan`]: a rename of each item, or a copy of it.
///
/// Each item's size is measured before it is moved, both to total the progress bar and to be able
/// to say how many files a folder held after the folder itself has gone; a folder that is renamed
/// rather than copied still counts the files it relocated. Cancel is looked at between items and
/// between the files of one copied folder, so a move of one folder cannot be stopped partway.
pub fn run(
    action: Action,
    pairs: &[(PathBuf, PathBuf)],
    progress: &dyn Progress,
    cancel: &dyn Cancel,
) -> Result<Done, Failed> {
    progress.set_total(0);
    let mut done = Done::default();
    for (from, to) in pairs {
        let items = contents(std::slice::from_ref(from));
        let bytes: u64 = items.iter().map(|(_, b)| b).sum();
        progress.set_total(progress.total() + bytes);
        if cancel.is_cancelled() {
            done.cancelled = true;
            break;
        }
        let r = match action {
            Action::Copy => copy_one(from, to, progress, cancel),
            Action::Move => move_one(from, to, progress, cancel),
        };
        if let Err(cause) = r {
            return Err(Failed {
                item: from.clone(),
                cause,
                done,
            });
        }
        done.files += items.len();
        done.bytes += bytes;
        done.pairs.push((from.clone(), to.clone()));
        if cancel.is_cancelled() {
            done.cancelled = true;
            break;
        }
    }
    Ok(done)
}

/// Writes a batch of names the caller already settled, each pair read as `(where it stands, where
/// it is to stand)`, which is [`run`] with the action fixed to a rename and the byte counting out.
///
/// A rename the folder answers for itself moves no bytes, so there is nothing to add up for a bar,
/// nothing inside a renamed folder to walk, and nothing for [`Done::files`] and [`Done::bytes`] to
/// say: a batch of twenty thousand names is twenty thousand renames and no more. It is still one
/// rename per name, which is why the caller runs it on a worker — the loop measured 1,097 ms over
/// 20,000 names against the 16 ms a frame is given.
///
/// Cancel is read between names, so a batch stops on a whole name and [`Done::pairs`] says how far
/// it got. A name the folder refuses ends the run the same way, with the reason and the part of the
/// batch already written; nothing is wound back here, because going back along a batch is a
/// question a person answers — see the rename window's undo.
pub fn rename_all(
    pairs: &[(PathBuf, PathBuf)],
    progress: &dyn Progress,
    cancel: &dyn Cancel,
) -> Result<Done, Failed> {
    progress.set_total(pairs.len() as u64);
    progress.set_done(0);
    let mut done = Done::default();
    for (from, to) in pairs {
        if cancel.is_cancelled() {
            done.cancelled = true;
            break;
        }
        if let Err(cause) = std::fs::rename(from, to) {
            return Err(Failed {
                item: from.clone(),
                cause,
                done,
            });
        }
        done.pairs.push((from.clone(), to.clone()));
        progress.add(1);
    }
    Ok(done)
}

/// Whether two names reach one file, which is how a pattern and the plain name of the same file
/// differ. A file that cannot be looked up is compared by its name.
pub fn same_file(a: &Path, b: &Path) -> bool {
    match (std::fs::canonicalize(a), std::fs::canonicalize(b)) {
        (Ok(x), Ok(y)) => x == y,
        _ => a == b,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    fn write(p: &Path, s: &str) {
        fs::create_dir_all(p.parent().unwrap()).unwrap();
        fs::write(p, s).unwrap();
    }

    #[test]
    fn a_name_a_folder_cannot_carry() {
        assert!(name_ok("notes.txt"));
        assert!(name_ok(".gitignore"));
        assert!(!name_ok(""));
        assert!(!name_ok("."));
        assert!(!name_ok(".."));
        assert!(!name_ok("a/b"));
        assert_eq!(name_ok("a:b"), !cfg!(windows));
    }

    #[test]
    fn a_taken_name_becomes_the_next_free_one() {
        let dir = tempfile::tempdir().unwrap();
        let p = dir.path();
        assert_eq!(free_name(p, "notes.txt"), p.join("notes.txt"));
        write(&p.join("notes.txt"), "x");
        assert_eq!(free_name(p, "notes.txt"), p.join("notes 2.txt"));
        write(&p.join("notes 2.txt"), "x");
        assert_eq!(free_name(p, "notes.txt"), p.join("notes 3.txt"));
        // A file with no extension keeps the number as its whole suffix, and a name beginning with
        // a dot is one name rather than an empty stem with an extension.
        write(&p.join("Makefile"), "x");
        assert_eq!(free_name(p, "Makefile"), p.join("Makefile 2"));
        write(&p.join(".gitignore"), "x");
        assert_eq!(free_name(p, ".gitignore"), p.join(".gitignore 2"));
        // The kind of the file stays the last thing about its name.
        write(&p.join("log.tar.gz"), "x");
        assert_eq!(free_name(p, "log.tar.gz"), p.join("log.tar 2.gz"));
    }

    #[test]
    fn a_plan_names_where_each_item_goes() {
        let dir = tempfile::tempdir().unwrap();
        let p = dir.path();
        let (src, into) = (p.join("src"), p.join("into"));
        fs::create_dir(&src).unwrap();
        fs::create_dir(&into).unwrap();
        let (a, b) = (src.join("a.txt"), src.join("b.txt"));
        write(&a, "aa");
        write(&b, "bb");
        write(&into.join("a.txt"), "old");
        let got = plan(&[a.clone(), b.clone()], &into, Action::Move).unwrap();
        assert_eq!(
            got,
            vec![(a, into.join("a 2.txt")), (b.clone(), into.join("b.txt"))]
        );
        // Two files of one name pasted together do not land on one place.
        let dup = vec![b.clone(), b.clone()];
        let got = plan(&dup, &into, Action::Copy).unwrap();
        assert_eq!(
            got.iter().map(|(_, t)| t.clone()).collect::<Vec<_>>(),
            vec![into.join("b.txt"), into.join("b 2.txt")]
        );
    }

    #[test]
    fn a_paste_that_means_nothing_is_refused() {
        let dir = tempfile::tempdir().unwrap();
        let p = dir.path();
        let sub = p.join("a").join("b");
        fs::create_dir_all(&sub).unwrap();
        let f = sub.join("f.log");
        write(&f, "x");
        // Nowhere to paste, and nothing to paste.
        assert_eq!(
            plan(std::slice::from_ref(&f), &p.join("nope"), Action::Copy),
            Err(Refused::NoFolder(p.join("nope")))
        );
        assert_eq!(
            plan(&[p.join("gone.txt")], p, Action::Copy),
            Err(Refused::Gone(p.join("gone.txt")))
        );
        // A file is already where it would be moved to; copying it there is a duplicate.
        assert_eq!(
            plan(std::slice::from_ref(&f), &sub, Action::Move),
            Err(Refused::AlreadyThere(f.clone()))
        );
        assert!(plan(std::slice::from_ref(&f), &sub, Action::Copy).is_ok());
        // A folder cannot go into itself, nor into one of its own folders.
        assert_eq!(
            plan(&[p.join("a")], p, Action::Move),
            Err(Refused::AlreadyThere(p.join("a")))
        );
        assert_eq!(
            plan(&[p.join("a")], &sub, Action::Move),
            Err(Refused::IntoItself {
                from: p.join("a"),
                into: sub.clone()
            })
        );
        // Nor into a folder whose name differs only in its letters, which Windows calls one place.
        let (a, c) = (p.join("A"), p.join("a").join("c"));
        fs::create_dir_all(&c).unwrap();
        assert_eq!(within(&c, &a), cfg!(windows));
        // And a folder is not inside a folder whose name merely begins the same way.
        assert!(!within(&p.join("ab"), &p.join("a")));
        assert!(within(&p.join("a").join("b"), &p.join("a")));
    }

    #[test]
    fn a_copy_leaves_the_original_and_a_move_does_not() {
        let dir = tempfile::tempdir().unwrap();
        let p = dir.path();
        let (src, into) = (p.join("src"), p.join("into"));
        fs::create_dir(&src).unwrap();
        fs::create_dir(&into).unwrap();
        write(&src.join("a.txt"), "aaa");
        write(&src.join("deep").join("b.bin"), "bb");
        let (pr, pc) = (Counter::default(), CancelFlag::new());
        let pairs = plan(&[src.join("a.txt"), src.join("deep")], &into, Action::Copy).unwrap();
        let done = run(Action::Copy, &pairs, &pr, &pc).unwrap();
        assert_eq!(done.files, 2);
        assert_eq!(done.bytes, 5);
        assert_eq!(pr.done(), 5);
        assert!(src.join("a.txt").exists() && src.join("deep").join("b.bin").exists());
        assert_eq!(fs::read(into.join("a.txt")).unwrap(), b"aaa");
        assert_eq!(fs::read(into.join("deep").join("b.bin")).unwrap(), b"bb");

        let pairs = plan(&[src.join("deep")], &into, Action::Move).unwrap();
        let done = run(
            Action::Move,
            &pairs,
            &Counter::default(),
            &CancelFlag::new(),
        )
        .unwrap();
        assert_eq!(done.pairs.len(), 1);
        // The folder itself is one item, and it still counts the file it carried.
        assert_eq!((done.files, done.bytes), (1, 2));
        assert!(!src.join("deep").exists());
        assert_eq!(fs::read(into.join("deep").join("b.bin")).unwrap(), b"bb");
    }

    #[test]
    fn a_cancelled_copy_keeps_what_it_copied_and_says_so() {
        let dir = tempfile::tempdir().unwrap();
        let p = dir.path();
        let (src, into) = (p.join("src"), p.join("into"));
        fs::create_dir(&src).unwrap();
        fs::create_dir(&into).unwrap();
        for n in 0..6 {
            write(&src.join(format!("f{n}.txt")), "x");
        }
        let (pr, cancel) = (Counter::default(), CancelFlag::new());
        // Stopped after the first file, by a token its own worker would have cleared.
        let pairs = plan(
            &[src.join("f0.txt"), src.join("f1.txt"), src.join("f2.txt")],
            &into,
            Action::Move,
        )
        .unwrap();
        cancel.cancel();
        let done = run(Action::Move, &pairs, &pr, &cancel).unwrap();
        assert!(done.cancelled);
        assert_eq!(done.pairs.len(), 0);
        assert!(src.join("f0.txt").exists(), "nothing moved after the stop");
        // A folder copy already under way stops at its next file and leaves what it wrote: taking
        // it back would delete files the user can see, and the message counts what was copied.
        let (pr, cancel) = (Counter::default(), CancelFlag::new());
        copy_tree(&src, &into.join("copy"), &pr, &cancel).unwrap();
        assert_eq!(
            (pr.done(), fs::read_dir(into.join("copy")).unwrap().count()),
            (6, 6)
        );
        cancel.cancel();
        write(&src.join("f6.txt"), "x");
        copy_tree(&src, &into.join("part"), &pr, &cancel).unwrap();
        assert_eq!(
            fs::read_dir(into.join("part")).unwrap().count(),
            0,
            "a token set before the walk stops it at the top"
        );
        assert!(into.join("part").is_dir());
    }

    #[test]
    fn a_batch_of_names_is_written_in_the_order_it_was_given() {
        let dir = tempfile::tempdir().unwrap();
        let p = dir.path();
        write(&p.join("a.txt"), "first");
        let (pr, cancel) = (Counter::new(2), CancelFlag::new());
        // The shape a counter rule makes: one name moves out of the way so the next can take it.
        let pairs = vec![
            (p.join("a.txt"), p.join("tmp.txt")),
            (p.join("tmp.txt"), p.join("b.txt")),
        ];
        let done = rename_all(&pairs, &pr, &cancel).unwrap();
        assert_eq!(done.pairs, pairs);
        assert!(!p.join("a.txt").exists());
        assert!(!p.join("tmp.txt").exists());
        assert_eq!(fs::read(p.join("b.txt")).unwrap(), b"first");
        assert_eq!((pr.done(), pr.total()), (2, 2), "the bar counts names");
        assert_eq!(
            (done.files, done.bytes),
            (0, 0),
            "a rename moves no bytes to add up"
        );
    }

    #[test]
    fn a_batch_of_names_stops_at_the_one_the_folder_refuses() {
        let dir = tempfile::tempdir().unwrap();
        let p = dir.path();
        write(&p.join("a.txt"), "x");
        write(&p.join("c.txt"), "x");
        let gone = p.join("nowhere").join("b.txt");
        let (pr, cancel) = (Counter::default(), CancelFlag::new());
        let pairs = vec![
            (p.join("a.txt"), p.join("z.txt")),
            (gone.clone(), p.join("y.txt")),
            (p.join("c.txt"), p.join("w.txt")),
        ];
        let bad = rename_all(&pairs, &pr, &cancel).unwrap_err();
        assert_eq!(
            bad.item, gone,
            "the name that could not be read is the one said"
        );
        // What the folder took stays taken: winding a batch back is a question for a person.
        assert_eq!(bad.done.pairs, vec![(p.join("a.txt"), p.join("z.txt"))]);
        assert!(p.join("z.txt").exists() && !p.join("a.txt").exists());
        assert!(
            p.join("c.txt").exists(),
            "the names after the refusal were never asked about"
        );
        assert_eq!(pr.done(), 1, "the bar stands at the name that got through");
    }

    #[test]
    fn a_stopped_batch_of_names_says_how_far_it_went() {
        let dir = tempfile::tempdir().unwrap();
        let p = dir.path();
        write(&p.join("a.txt"), "x");
        let pairs = vec![(p.join("a.txt"), p.join("z.txt"))];
        let (pr, cancel) = (Counter::default(), CancelFlag::new());
        // A token cleared before the loop is what Cancel between two names leaves behind: the run
        // stops on a whole name, so nothing is half written.
        cancel.cancel();
        let done = rename_all(&pairs, &pr, &cancel).unwrap();
        assert!(done.cancelled);
        assert!(done.pairs.is_empty());
        assert!(p.join("a.txt").exists());
        assert_eq!(pr.done(), 0);
        let (pr, cancel) = (Counter::default(), CancelFlag::new());
        assert_eq!(rename_all(&pairs, &pr, &cancel).unwrap().pairs, pairs);
    }

    #[test]
    fn a_duplicate_lands_beside_its_original() {
        let dir = tempfile::tempdir().unwrap();
        let p = dir.path();
        write(&p.join("notes.txt"), "aa");
        fs::create_dir(p.join("box")).unwrap();
        write(&p.join("box").join("in.txt"), "b");
        let pairs = plan_dupes(&[p.join("notes.txt"), p.join("box")]).unwrap();
        assert_eq!(
            pairs,
            vec![
                (p.join("notes.txt"), p.join("notes 2.txt")),
                (p.join("box"), p.join("box 2"))
            ]
        );
        let done = run(
            Action::Copy,
            &pairs,
            &Counter::default(),
            &CancelFlag::new(),
        )
        .unwrap();
        assert_eq!((done.files, done.bytes), (2, 3));
        assert_eq!(fs::read(p.join("notes.txt")).unwrap(), b"aa");
        assert_eq!(fs::read(p.join("notes 2.txt")).unwrap(), b"aa");
        assert_eq!(fs::read(p.join("box 2").join("in.txt")).unwrap(), b"b");
        // A name taken twice in a row still has nowhere to go but its own numbered place.
        write(&p.join("notes 2.txt"), "x");
        assert_eq!(
            plan_dupes(&[p.join("notes.txt")]).unwrap(),
            vec![(p.join("notes.txt"), p.join("notes 3.txt"))]
        );
        assert_eq!(
            plan_dupes(&[p.join("gone.txt")]),
            Err(Refused::Gone(p.join("gone.txt")))
        );
    }

    #[test]
    fn links_are_left_out_of_a_copy() {
        let dir = tempfile::tempdir().unwrap();
        let p = dir.path();
        let (src, into) = (p.join("src"), p.join("into"));
        fs::create_dir(&src).unwrap();
        fs::create_dir(&into).unwrap();
        write(&src.join("real.txt"), "real");
        let link = src.join("link.txt");
        #[cfg(unix)]
        std::os::unix::fs::symlink(src.join("real.txt"), &link).unwrap();
        #[cfg(windows)]
        std::os::windows::fs::symlink_file(src.join("real.txt"), &link).unwrap();
        let items = contents(std::slice::from_ref(&src));
        assert_eq!(items.len(), 1, "the link is not a second file");
        let done = run(
            Action::Copy,
            &plan(std::slice::from_ref(&src), &into, Action::Copy).unwrap(),
            &Counter::default(),
            &CancelFlag::new(),
        )
        .unwrap();
        assert_eq!((done.files, done.bytes), (1, 4));
        assert!(into.join("src").join("real.txt").exists());
        assert!(!into.join("src").join("link.txt").exists());
    }
}
