//! What cutting, copying and pasting files and folders means on disk: the questions a paste has
//! to answer before it writes a byte, and the write itself.
//!
//! [`plan`] settles which name each item takes where it is going, and refuses the pastes that
//! have no meaning — a folder into itself, a file into the folder already holding it. [`run`]
//! carries a plan out, counting the bytes for the progress bar and asking the cancellation gate
//! between chunks of a copy, so a Stop answers inside a five-gigabyte file rather than when that
//! file ends. Like the rest of the library this module answers in types; the sentences the window
//! shows, translated, are the app's.

use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};

use crate::decompress::create_new_guarded;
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

/// What to do when a paste meets a name already taken in the destination.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum Conflict {
    /// Keep what is there and give the incoming item a free numbered name.
    #[default]
    KeepBoth,
    /// Write the incoming item over what is there.
    Replace,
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

/// How a finished job is wound back.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Undo {
    /// A move: put each item back, as (where it is now, where it was).
    MoveBack(Vec<(PathBuf, PathBuf)>),
    /// A copy: the copies it made, for the caller to put in the Trash. The sources were never
    /// touched, so they stay where they were.
    Trash(Vec<PathBuf>),
}

/// The reverse of a finished job, from the pairs it recorded. A move returns each item to its
/// original place; a copy lists the copies it made for the Trash. Only the finished pairs are wound
/// back, so a cancelled job undoes just the part it carried out.
pub fn undo(action: Action, done: &Done) -> Undo {
    match action {
        Action::Move => Undo::MoveBack(
            done.pairs
                .iter()
                .map(|(f, t)| (t.clone(), f.clone()))
                .collect(),
        ),
        Action::Copy => Undo::Trash(done.pairs.iter().map(|(_, t)| t.clone()).collect()),
    }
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
    i == o
        || i.strip_prefix(&o)
            .is_some_and(|rest| rest.starts_with(std::path::MAIN_SEPARATOR))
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
/// same does not put them both at one place. Taken names get the next free numbered name; see
/// [`plan_with`] for the Replace policy.
pub fn plan(
    paths: &[PathBuf],
    dir: &Path,
    action: Action,
) -> Result<Vec<(PathBuf, PathBuf)>, Refused> {
    plan_with(paths, dir, action, Conflict::KeepBoth)
}

/// [`plan`] with an explicit collision policy. With [`Conflict::Replace`] an incoming item takes
/// the plain name even when something else is there; the source itself is never replaced (copying
/// a file into its own folder still keeps both) and a second incoming item of the same name in one
/// batch takes the next free numbered name rather than overwriting the first.
pub fn plan_with(
    paths: &[PathBuf],
    dir: &Path,
    action: Action,
    conflict: Conflict,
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
        let natural = dir.join(&name);
        let replace = conflict == Conflict::Replace
            && std::fs::symlink_metadata(&natural).is_ok()
            && key(&natural) != key(p)
            && !taken.iter().any(|t| key(t) == key(&natural));
        let to = if replace {
            natural
        } else {
            free_among(dir, &name, &taken)
        };
        taken.push(to.clone());
        v.push((p.clone(), to));
    }
    Ok(v)
}

/// The incoming items whose plain name in `dir` is already taken by something other than the item
/// itself, as (from, existing). The window asks Replace / Keep Both before starting a job whose
/// list is not empty.
pub fn conflicts(paths: &[PathBuf], dir: &Path) -> Vec<(PathBuf, PathBuf)> {
    let mut out = Vec::new();
    for p in paths {
        let Some(name) = p.file_name() else {
            continue;
        };
        let target = dir.join(name);
        if std::fs::symlink_metadata(&target).is_ok() && key(&target) != key(p) {
            out.push((p.clone(), target));
        }
    }
    out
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

/// The bytes a copy moves before it asks the gate again. One chunk is the unit a cancel is allowed
/// to interrupt, so Stop and Pause answer within this much of a large file, not when the file ends.
const COPY_CHUNK: u64 = 8 * 1024 * 1024;

/// What copying one item achieved. The counts are the names and bytes that landed on the volume,
/// not the ones the plan named: a run the gate stopped inside a folder leaves those files behind,
/// and the number a person reads has to match what the folder holds afterwards.
#[derive(Debug, Default)]
struct Moved {
    files: usize,
    bytes: u64,
    stopped: bool,
}

impl Moved {
    /// What a copy answers when the gate stopped it: no name taken, and nothing to count.
    const fn stopped() -> Self {
        Self {
            files: 0,
            bytes: 0,
            stopped: true,
        }
    }
}

/// Asks the volume to hand `part` the blocks `from` already holds, and answers with the size that
/// sharing made in no time at all. On APFS a five-gigabyte copy returns in microseconds, which is
/// why the streamed path below is the fallback rather than the rule.
#[cfg(target_os = "macos")]
fn reflink(from: &Path, part: &Path) -> io::Result<u64> {
    let size = std::fs::metadata(from)?.len();
    let (src, dst) = (c_path(from)?, c_path(part)?);
    // SAFETY: both pointers come from CStrings that outlive the call, and `clonefile` reads the
    // first path and creates the second. A refusal creates nothing, which the caller confirms.
    if unsafe { libc::clonefile(src.as_ptr(), dst.as_ptr(), 0) } != 0 {
        return Err(io::Error::last_os_error());
    }
    Ok(size)
}

/// The same call through `FICLONE`, which needs both files open and writes into one that exists.
#[cfg(target_os = "linux")]
fn reflink(from: &Path, part: &Path) -> io::Result<u64> {
    use std::os::fd::AsRawFd;
    let size = std::fs::metadata(from)?.len();
    let src = std::fs::File::open(from)?;
    let dst = std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(part)?;
    // SAFETY: both descriptors are alive for the whole call and `FICLONE` takes no argument beyond
    // the two files it was issued on; the zero is what the ioctl's vararg slot expects.
    if unsafe { libc::ioctl(dst.as_raw_fd(), libc::FICLONE, 0) } != 0 {
        return Err(io::Error::last_os_error());
    }
    drop(src);
    Ok(size)
}

/// A platform with no block-sharing call: every copy is made of bytes.
#[cfg(not(any(target_os = "macos", target_os = "linux")))]
fn reflink(_from: &Path, _part: &Path) -> io::Result<u64> {
    Err(io::Error::new(
        io::ErrorKind::Unsupported,
        "this file system has no block-sharing call",
    ))
}

/// A path as the C library wants it. The bytes come from the `OsStr` rather than from a lossy
/// string, because a name that is not valid UTF-8 is still a name the copy has to honor.
#[cfg(any(target_os = "macos", target_os = "linux"))]
fn c_path(p: &Path) -> io::Result<std::ffi::CString> {
    use std::ffi::CString;
    use std::os::unix::ffi::OsStrExt;
    CString::new(p.as_os_str().as_bytes())
        .map_err(|_| io::Error::new(io::ErrorKind::InvalidInput, "the path holds a NUL byte"))
}

/// Copies `from` into `to` so that `to` names whole bytes or nothing at all.
///
/// The volume is asked to share blocks first, which on APFS makes a gigabyte copy finish at once;
/// where it refuses, the bytes go through [`copy_reader`]. Either way the file lands by one rename
/// from a sibling temp, so the wanted name is never wearing a truncated file. Every production call
/// uses [`COPY_CHUNK`] for `chunk`; a test names a smaller one to stop a copy mid-file.
fn copy_stream(
    from: &Path,
    to: &Path,
    progress: &dyn Progress,
    cancel: &dyn Cancel,
    chunk: u64,
) -> io::Result<Moved> {
    if cancel.is_cancelled() {
        return Ok(Moved::stopped());
    }
    let bits = std::fs::metadata(from)?.permissions();
    let part = crate::save::temp_path_for(to);
    match reflink(from, &part) {
        Ok(bytes) => {
            progress.add(bytes);
            land(&part, to, bits, bytes)
        }
        // A volume that will not share blocks is an ordinary place to copy a file, not a failure.
        Err(_) => {
            let _ = std::fs::remove_file(&part);
            let mut rd = std::fs::File::open(from)?;
            copy_reader(&mut rd, to, bits, progress, cancel, chunk)
        }
    }
}

/// Reads `rd` into `to`, which it either fills completely or leaves free.
///
/// The reader is an argument rather than a path the function opens itself, because the guarantee
/// that matters here is one a person cannot check by looking: a copy a failing volume breaks after
/// four kilobytes of twelve must not leave a short file carrying the name of the whole one. A test
/// that wants to prove that needs a reader that fails, and a real file it can trust to read happily
/// is the one thing it cannot arrange on a healthy machine.
fn copy_reader<R: Read>(
    rd: &mut R,
    to: &Path,
    bits: std::fs::Permissions,
    progress: &dyn Progress,
    cancel: &dyn Cancel,
    chunk: u64,
) -> io::Result<Moved> {
    let part = crate::save::temp_path_for(to);
    match fill_part(rd, &part, progress, cancel, chunk) {
        Ok(Some(bytes)) => land(&part, to, bits, bytes),
        // The button was answered, so the bytes that came are dropped rather than renamed onto a
        // name the user just said no to.
        Ok(None) => {
            let _ = std::fs::remove_file(&part);
            Ok(Moved::stopped())
        }
        Err(e) => {
            let _ = std::fs::remove_file(&part);
            Err(e)
        }
    }
}

/// Writes `part` in `chunk`-sized pieces, asking the gate after each. `Ok(None)` is the stop, which
/// is not an error: the run answered the button, and the caller drops what was written.
fn fill_part<R: Read>(
    rd: &mut R,
    part: &Path,
    progress: &dyn Progress,
    cancel: &dyn Cancel,
    chunk: u64,
) -> io::Result<Option<u64>> {
    let mut wr = create_new_guarded(part, 8 << 20)?;
    let mut buf = vec![0u8; chunk as usize];
    let mut total: u64 = 0;
    loop {
        let n = rd.read(&mut buf)?;
        if n == 0 {
            break;
        }
        wr.write_all(&buf[..n])?;
        total += n as u64;
        progress.add(n as u64);
        if cancel.is_cancelled() {
            return Ok(None);
        }
    }
    wr.flush()?;
    // The archive path in this module brings the bytes to the volume before it calls a file
    // finished, and a copy the queue reports as done owes the same: a rename that outran the buffer
    // would leave an empty file where the copy should be.
    wr.inner().get_ref().sync_all()?;
    Ok(Some(total))
}

/// Moves the finished temp onto the wanted name.
///
/// The bits come from the file being copied, never from the name being written to; taking them from
/// the destination would quietly change the permissions of everything the queue copies. What
/// travels is the source's mode and nothing more, which is what `std::fs::copy` carries as well.
fn land(part: &Path, to: &Path, bits: std::fs::Permissions, bytes: u64) -> io::Result<Moved> {
    std::fs::set_permissions(part, bits)
        .and_then(|()| std::fs::rename(part, to))
        .inspect_err(|_| {
            let _ = std::fs::remove_file(part);
        })?;
    Ok(Moved {
        files: 1,
        bytes,
        stopped: false,
    })
}

/// Copies the tree at `from` into `to`, which it creates. A cancelled run leaves the files it
/// finished and says how many that was: taking names the user can see would be the worse answer,
/// and the count in the message is the one that matches the folder.
fn copy_tree(
    from: &Path,
    to: &Path,
    progress: &dyn Progress,
    cancel: &dyn Cancel,
) -> io::Result<Moved> {
    std::fs::create_dir_all(to)?;
    let mut out = Moved::default();
    let mut stack = vec![(from.to_path_buf(), to.to_path_buf())];
    'walk: while let Some((src, dst)) = stack.pop() {
        if cancel.is_cancelled() {
            out.stopped = true;
            break;
        }
        let rd = std::fs::read_dir(&src)?;
        for e in rd.flatten() {
            if cancel.is_cancelled() {
                out.stopped = true;
                break;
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
                let one = copy_stream(&s, &d, progress, cancel, COPY_CHUNK)?;
                out.files += one.files;
                out.bytes += one.bytes;
                if one.stopped {
                    out.stopped = true;
                    break 'walk;
                }
            }
        }
    }
    if out.stopped && out.files == 0 {
        // Nothing of the user's landed under the name this run made, so the folder goes too. Only
        // an empty one: a call that made nested folders is not a call that knows they are spare.
        let _ = std::fs::remove_dir(to);
    }
    Ok(out)
}

/// Copies one item, file or folder, and answers with what the volume holds afterwards.
fn copy_one(
    from: &Path,
    to: &Path,
    progress: &dyn Progress,
    cancel: &dyn Cancel,
) -> io::Result<Moved> {
    if std::fs::metadata(from).is_ok_and(|m| m.is_dir()) {
        copy_tree(from, to, progress, cancel)
    } else {
        copy_stream(from, to, progress, cancel, COPY_CHUNK)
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
    planned: Moved,
    progress: &dyn Progress,
    cancel: &dyn Cancel,
    verify: bool,
) -> io::Result<Moved> {
    match std::fs::rename(from, to) {
        // A rename moves the whole item in one file-system call, so every byte the plan counted
        // really did change names. The number a stop can produce is zero, not a fraction.
        Ok(()) => Ok(planned),
        Err(e) if is_across_volumes(&e) => copy_verify_remove(from, to, progress, cancel, verify),
        Err(e) => Err(e),
    }
}

/// A move across volumes is a copy then a delete. With verify on, the copy is checked before the
/// source goes, so a mismatch leaves the source intact rather than losing it.
///
/// A copy the gate stopped is the same kind of case as a mismatch and gets the same answer: the
/// source stays. Before this, a Stop pressed halfway through a folder on a second volume deleted
/// the source and left the destination holding part of it — the one outcome a move must never
/// produce, since neither place has the whole thing any more.
fn copy_verify_remove(
    from: &Path,
    to: &Path,
    progress: &dyn Progress,
    cancel: &dyn Cancel,
    verify: bool,
) -> io::Result<Moved> {
    let moved = copy_one(from, to, progress, cancel)?;
    if moved.stopped {
        return Ok(moved);
    }
    if verify {
        verify_pair(from, to)?;
    }
    remove_tree(from).map(|()| moved)
}

/// The SHA-256 of a file's bytes, streamed so a large file is hashed without being held in memory.
fn file_sha256(path: &Path) -> io::Result<String> {
    crate::fix_journal::digest_file(path)
        .map(|d| d.sha256)
        .map_err(io::Error::other)
}

/// Checks that every file under `from` landed at `to` with the same bytes. A single file is one
/// item; a folder is checked file by file at the matching relative place. A missing or differing
/// destination is a mismatch, named so the job fails rather than reporting a copy it did not make.
fn verify_pair(from: &Path, to: &Path) -> io::Result<()> {
    for (f, _) in contents(&[from.to_path_buf()]) {
        let rel = f.strip_prefix(from).unwrap_or(&f);
        let t = if rel.as_os_str().is_empty() {
            to.to_path_buf()
        } else {
            to.join(rel)
        };
        if file_sha256(&f)? != file_sha256(&t)? {
            return Err(io::Error::other(
                "the destination did not match the source (checksum mismatch)",
            ));
        }
    }
    Ok(())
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
/// rather than copied still counts the files it relocated. Cancel is looked at between items,
/// between the files of one copied folder, and between the chunks of one copied file, so a Stop
/// answers while a large copy is still running. What a stopped run reports in `Done` is what the
/// volume actually holds: the files it wrote and the bytes they carry, with no pair recorded for a
/// move whose source never went anywhere.
pub fn run(
    action: Action,
    pairs: &[(PathBuf, PathBuf)],
    progress: &dyn Progress,
    cancel: &dyn Cancel,
) -> Result<Done, Failed> {
    run_with(action, pairs, false, progress, cancel)
}

/// [`run`] with an explicit replacement switch. Only a Replace plan passes `true`: it removes an
/// existing destination (never the source itself) immediately before writing. A KeepBoth plan
/// passes `false`, so a name that became taken after planning is never deleted by a race.
pub fn run_with(
    action: Action,
    pairs: &[(PathBuf, PathBuf)],
    replace: bool,
    progress: &dyn Progress,
    cancel: &dyn Cancel,
) -> Result<Done, Failed> {
    run_inner(action, pairs, replace, false, progress, cancel)
}

/// [`run_with`] with a checksum verify switch. With `verify` on, a copy hashes source and
/// destination and a move checks the destination before removing the source; a mismatch fails the
/// job. The hashing runs here, on the worker the caller runs this on, never in a frame.
pub fn run_with_verify(
    action: Action,
    pairs: &[(PathBuf, PathBuf)],
    replace: bool,
    verify: bool,
    progress: &dyn Progress,
    cancel: &dyn Cancel,
) -> Result<Done, Failed> {
    run_inner(action, pairs, replace, verify, progress, cancel)
}

fn run_inner(
    action: Action,
    pairs: &[(PathBuf, PathBuf)],
    replace: bool,
    verify: bool,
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
        if std::fs::symlink_metadata(to).is_ok() && key(from) != key(to) {
            if !replace {
                return Err(Failed {
                    item: from.clone(),
                    cause: io::Error::new(
                        io::ErrorKind::AlreadyExists,
                        "the destination name was taken",
                    ),
                    done,
                });
            }
            if let Err(cause) = remove_tree(to) {
                return Err(Failed {
                    item: from.clone(),
                    cause,
                    done,
                });
            }
        }
        let planned = Moved {
            files: items.len(),
            bytes,
            stopped: false,
        };
        let r = match action {
            Action::Copy => copy_one(from, to, progress, cancel).and_then(|moved| {
                // Checking a copy the gate stopped would report the half that is missing as a
                // checksum mismatch, which is a worse answer than the one the button asked for.
                if verify && !moved.stopped {
                    verify_pair(from, to)?;
                }
                Ok(moved)
            }),
            Action::Move => move_one(from, to, planned, progress, cancel, verify),
        };
        let moved = match r {
            Ok(m) => m,
            Err(cause) => {
                return Err(Failed {
                    item: from.clone(),
                    cause,
                    done,
                })
            }
        };
        done.files += moved.files;
        done.bytes += moved.bytes;
        // A stopped move names no finished item: the source is still where it was, and winding the
        // pair back would point a half-made destination on top of it. A stopped copy did put files
        // down under a name the user can see, so that one belongs in the Trash list.
        if !moved.stopped || (action == Action::Copy && moved.files > 0) {
            done.pairs.push((from.clone(), to.clone()));
        }
        if moved.stopped || cancel.is_cancelled() {
            done.cancelled = true;
            break;
        }
    }
    Ok(done)
}

/// How many files and bytes a zip archive holds once [`compress`] finishes.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Zipped {
    pub files: usize,
    pub bytes: u64,
    pub cancelled: bool,
}

/// The item and reason that stopped [`compress`]; anything it wrote at the target is removed.
#[derive(Debug)]
pub struct ZipFailed {
    pub item: PathBuf,
    pub cause: io::Error,
}

fn zip_err(e: zip::result::ZipError) -> io::Error {
    match e {
        zip::result::ZipError::Io(e) => e,
        other => io::Error::other(other),
    }
}

fn zip_name(name: &str) -> String {
    name.replace('\\', "/")
}

#[allow(clippy::too_many_arguments)]
fn add_to_zip<W: Write + io::Seek>(
    zip: &mut zip::ZipWriter<W>,
    src: &Path,
    name: &str,
    progress: &dyn Progress,
    cancel: &dyn Cancel,
    files: &mut usize,
    bytes: &mut u64,
) -> Result<bool, (PathBuf, io::Error)> {
    if cancel.is_cancelled() {
        return Ok(true);
    }
    let md = std::fs::metadata(src).map_err(|e| (src.to_path_buf(), e))?;
    let opts = zip::write::SimpleFileOptions::default()
        .compression_method(zip::CompressionMethod::Deflated);
    if md.is_dir() {
        let dir_name = format!("{}/", zip_name(name));
        zip.add_directory(dir_name.as_str(), opts)
            .map_err(|e| (src.to_path_buf(), zip_err(e)))?;
        let rd = std::fs::read_dir(src).map_err(|e| (src.to_path_buf(), e))?;
        let mut children: Vec<PathBuf> = Vec::new();
        for e in rd {
            let e = e.map_err(|e| (src.to_path_buf(), e))?;
            let t = e.file_type().map_err(|e| (src.to_path_buf(), e))?;
            if t.is_symlink() {
                continue;
            }
            children.push(e.path());
        }
        children.sort();
        for child in children {
            if cancel.is_cancelled() {
                return Ok(true);
            }
            let child_name = child
                .file_name()
                .map(|n| n.to_string_lossy().into_owned())
                .unwrap_or_default();
            if child_name.is_empty() {
                continue;
            }
            let next = format!("{}/{}", zip_name(name), zip_name(&child_name));
            if add_to_zip(zip, &child, &next, progress, cancel, files, bytes)? {
                return Ok(true);
            }
        }
    } else if md.is_file() {
        zip.start_file(zip_name(name), opts)
            .map_err(|e| (src.to_path_buf(), zip_err(e)))?;
        let mut f = std::fs::File::open(src).map_err(|e| (src.to_path_buf(), e))?;
        let mut buf = vec![0u8; 1 << 20];
        loop {
            if cancel.is_cancelled() {
                return Ok(true);
            }
            let n = f.read(&mut buf).map_err(|e| (src.to_path_buf(), e))?;
            if n == 0 {
                break;
            }
            zip.write_all(&buf[..n])
                .map_err(|e| (src.to_path_buf(), e))?;
            progress.add(n as u64);
            *bytes += n as u64;
        }
        *files += 1;
    }
    Ok(false)
}

/// Writes the chosen files and folders into a new zip at `target`, preserving their names and
/// nested relative paths, including empty folders, and leaving out links met inside a tree. The
/// archive is created only when `target` is free (through the space guard), on a worker. Cancel or
/// any failure removes the partial archive and returns why instead of leaving half a file behind.
pub fn compress(
    paths: &[PathBuf],
    target: &Path,
    progress: &dyn Progress,
    cancel: &dyn Cancel,
) -> Result<Zipped, ZipFailed> {
    let items = contents(paths);
    progress.set_total(items.iter().map(|(_, b)| *b).sum());
    progress.set_done(0);
    let guard = create_new_guarded(target, 1 << 20).map_err(|cause| ZipFailed {
        item: target.to_path_buf(),
        cause,
    })?;
    let mut zip = zip::ZipWriter::new(guard);
    let mut out = Zipped::default();
    let mut problem: Option<ZipFailed> = None;
    for p in paths {
        let Some(name) = p.file_name() else {
            problem = Some(ZipFailed {
                item: p.clone(),
                cause: io::Error::new(io::ErrorKind::InvalidInput, "a path needs a name to zip"),
            });
            break;
        };
        let name = name.to_string_lossy().into_owned();
        match add_to_zip(
            &mut zip,
            p,
            &name,
            progress,
            cancel,
            &mut out.files,
            &mut out.bytes,
        ) {
            Ok(true) => {
                out.cancelled = true;
                break;
            }
            Ok(false) => {}
            Err((item, cause)) => {
                problem = Some(ZipFailed { item, cause });
                break;
            }
        }
    }
    if problem.is_some() || out.cancelled {
        drop(zip);
    } else {
        let finished = zip.finish().map_err(|e| ZipFailed {
            item: target.to_path_buf(),
            cause: zip_err(e),
        });
        match finished {
            Ok(mut guard) => {
                let sync = guard
                    .flush()
                    .and_then(|_| guard.inner().get_ref().sync_all());
                drop(guard);
                if let Err(cause) = sync {
                    problem = Some(ZipFailed {
                        item: target.to_path_buf(),
                        cause,
                    });
                }
            }
            Err(f) => problem = Some(f),
        }
    }
    if problem.is_some() || out.cancelled {
        let _ = std::fs::remove_file(target);
    }
    if let Some(f) = problem {
        return Err(f);
    }
    Ok(out)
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
    fn a_name_with_a_unicode_prefix_is_not_taken_for_a_parent() {
        let dir = tempfile::tempdir().unwrap();
        let p = dir.path();
        // Moving "中" into its sibling "中文" is an ordinary paste. The path test must compare
        // the separator after the prefix rather than slicing the next byte, which falls inside
        // a multi-byte character when the sibling's name begins with the same characters.
        let (src, into) = (p.join("中"), p.join("中文"));
        fs::create_dir(&src).unwrap();
        fs::create_dir(&into).unwrap();
        let got = plan(std::slice::from_ref(&src), &into, Action::Move).unwrap();
        assert_eq!(got, vec![(src, into.join("中"))]);
        // A folder that really does sit inside the other is still refused.
        let inner = into.join("子");
        fs::create_dir(&inner).unwrap();
        assert_eq!(
            plan(std::slice::from_ref(&into), &inner, Action::Move).unwrap_err(),
            Refused::IntoItself {
                from: into,
                into: inner
            }
        );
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
        let m = copy_tree(&src, &into.join("part"), &pr, &cancel).unwrap();
        assert_eq!(
            (m.files, m.bytes, m.stopped),
            (0, 0, true),
            "a token set before the walk stops it at the top"
        );
        assert!(
            !into.join("part").exists(),
            "a folder the user cancelled before its first byte is not left in the destination"
        );
    }

    /// A gate wired to the job's own byte count, so a test stops a copy at a number of bytes it
    /// can name rather than at a guess about how often the loop happens to ask.
    struct TripAt {
        pr: Counter,
        after: u64,
    }

    impl Cancel for TripAt {
        fn is_cancelled(&self) -> bool {
            self.pr.done() >= self.after
        }
    }

    #[test]
    fn a_cancelled_copy_leaves_nothing_under_the_name_it_wanted() {
        let dir = tempfile::tempdir().unwrap();
        let p = dir.path();
        let (src, into) = (p.join("src"), p.join("into"));
        fs::create_dir(&src).unwrap();
        fs::create_dir(&into).unwrap();
        let a = src.join("a.bin");
        fs::write(&a, vec![b'a'; 12 * 1024]).unwrap();
        let to = into.join("a.bin");
        let pr = Counter::default();
        // The gate already says stop. A copy that answers by writing the file anyway leaves the
        // destination name holding bytes the user asked to cancel, which is the harder thing to
        // notice than a file that never appeared.
        copy_one(&a, &to, &pr, &TripAt { pr: pr.clone(), after: 0 }).unwrap();
        assert!(!to.exists(), "the wanted name stays free");
        let left: Vec<_> = fs::read_dir(&into)
            .unwrap()
            .map(|e| e.unwrap().file_name())
            .collect();
        assert!(left.is_empty(), "and no part file behind it: {left:?}");
    }

    #[test]
    fn a_cancelled_folder_copy_counts_the_files_it_wrote() {
        let dir = tempfile::tempdir().unwrap();
        let p = dir.path();
        let (src, into) = (p.join("src"), p.join("into"));
        fs::create_dir(&src).unwrap();
        fs::create_dir(&into).unwrap();
        for n in 0..5 {
            fs::write(src.join(format!("f{n}.bin")), vec![b'x'; 1024]).unwrap();
        }
        let pr = Counter::default();
        // Stopped after the second file lands, so the counts the job reports are the ones a person
        // can still find on disk - not the five the plan named.
        let gate = TripAt {
            pr: pr.clone(),
            after: 2 * 1024,
        };
        let pairs = plan(std::slice::from_ref(&src), &into, Action::Copy).unwrap();
        let done = run(Action::Copy, &pairs, &pr, &gate).unwrap();
        assert!(done.cancelled);
        assert_eq!(done.files, 2, "two files were written, five were planned");
        assert_eq!(done.bytes, 2 * 1024);
        assert_eq!(
            done.pairs.len(),
            1,
            "what landed is what undo has to take back"
        );
        assert!(into.join("src").is_dir());
    }

    #[test]
    fn a_copy_keeps_the_source_permission_bits() {
        let dir = tempfile::tempdir().unwrap();
        let p = dir.path();
        let (src, into) = (p.join("src"), p.join("into"));
        fs::create_dir(&src).unwrap();
        fs::create_dir(&into).unwrap();
        let a = src.join("a.bin");
        fs::write(&a, vec![b'a'; 1024]).unwrap();
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            // A mode no umask produces by accident, so a copy that created its own file and kept
            // the created bits would be caught rather than shipping an unreadable-by-group file.
            fs::set_permissions(&a, fs::Permissions::from_mode(0o604)).unwrap();
            let pr = Counter::default();
            copy_one(&a, &into.join("a.bin"), &pr, &CancelFlag::new()).unwrap();
            let got = fs::metadata(into.join("a.bin")).unwrap().permissions().mode();
            assert_eq!(got & 0o777, 0o604, "a copy is the file it copied");
        }
    }

    /// A reader that fails once its bytes are spent, which is how "a broken copy leaves nothing"
    /// becomes a property the suite proves rather than one the reader of the code has to trust.
    struct FailsAfter {
        left: usize,
    }

    impl Read for FailsAfter {
        fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
            if self.left == 0 {
                return Err(io::Error::other("the volume said no"));
            }
            let n = self.left.min(buf.len());
            for b in &mut buf[..n] {
                *b = b'x';
            }
            self.left -= n;
            Ok(n)
        }
    }

    #[test]
    fn a_copy_that_fails_partway_leaves_nothing_under_the_name_it_wanted() {
        let dir = tempfile::tempdir().unwrap();
        let p = dir.path();
        let (src, into) = (p.join("src"), p.join("into"));
        fs::create_dir(&src).unwrap();
        fs::create_dir(&into).unwrap();
        let a = src.join("a.bin");
        fs::write(&a, vec![b'a'; 12 * 1024]).unwrap();
        let to = into.join("a.bin");
        let pr = Counter::default();
        // The reader dies after four kilobytes of a twelve-kilobyte file. An error half way through
        // is the case this whole shape exists for: a file wearing the name the user asked for and
        // holding a third of its bytes reads as a complete file everywhere else in the app.
        let mut rd = FailsAfter { left: 4 * 1024 };
        let e = copy_reader(
            &mut rd,
            &to,
            fs::metadata(&a).unwrap().permissions(),
            &pr,
            &CancelFlag::new(),
            2 * 1024,
        )
        .unwrap_err();
        assert_eq!(e.to_string(), "the volume said no", "the reason travels");
        assert_eq!(pr.done(), 4 * 1024, "the bar says what was written");
        assert!(!to.exists(), "the wanted name stays free");
        let left: Vec<_> = fs::read_dir(&into)
            .unwrap()
            .map(|e| e.unwrap().file_name())
            .collect();
        assert!(left.is_empty(), "and no part file behind it: {left:?}");
    }

    #[test]
    fn a_stop_inside_a_streamed_copy_drops_the_bytes_it_wrote() {
        let dir = tempfile::tempdir().unwrap();
        let p = dir.path();
        let (src, into) = (p.join("src"), p.join("into"));
        fs::create_dir(&src).unwrap();
        fs::create_dir(&into).unwrap();
        let a = src.join("a.bin");
        fs::write(&a, vec![b'a'; 12 * 1024]).unwrap();
        let to = into.join("a.bin");
        let pr = Counter::default();
        // Called with a reader rather than through `copy_one` on purpose: a volume that shares
        // blocks answers a whole file at once and never enters the chunk loop, so the copy that a
        // Stop catches part way through - the one a five-gigabyte file on another volume produces -
        // is otherwise a path this suite only runs where the fast call is missing.
        let mut rd = fs::File::open(&a).unwrap();
        let m = copy_reader(
            &mut rd,
            &to,
            fs::metadata(&a).unwrap().permissions(),
            &pr,
            &TripAt {
                pr: pr.clone(),
                after: 4 * 1024,
            },
            4 * 1024,
        )
        .unwrap();
        assert!(m.stopped, "the gate caught it between two chunks");
        assert_eq!((m.files, m.bytes), (0, 0), "and nothing counts as kept");
        assert_eq!(pr.done(), 4 * 1024, "the bar counted the chunk it wrote");
        assert!(!to.exists(), "the wanted name stays free");
        let left: Vec<_> = fs::read_dir(&into)
            .unwrap()
            .map(|e| e.unwrap().file_name())
            .collect();
        assert!(left.is_empty(), "and no part file behind it: {left:?}");
    }

    #[test]
    fn a_stopped_move_across_volumes_keeps_the_source() {
        let dir = tempfile::tempdir().unwrap();
        let p = dir.path();
        let (src, into) = (p.join("src"), p.join("into"));
        fs::create_dir(&src).unwrap();
        fs::create_dir(&into).unwrap();
        let a = src.join("a.bin");
        fs::write(&a, vec![b'a'; 12 * 1024]).unwrap();
        let to = into.join("a.bin");
        let pr = Counter::default();
        // A move between volumes is a copy and then a delete, and Stop arrives in front of the
        // delete. Removing the source after a part of it crossed leaves neither place holding the
        // file, which is the one answer a move is never allowed to give.
        let m = copy_verify_remove(
            &a,
            &to,
            &pr,
            &TripAt {
                pr: pr.clone(),
                after: 0,
            },
            true,
        )
        .unwrap();
        assert!(m.stopped, "the job says it stopped");
        assert_eq!(m.files, 0, "and counts nothing as kept");
        assert!(a.exists(), "the source is where it always was");
        assert!(!to.exists(), "and no half copy stands in the destination");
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

    #[test]
    fn replace_overwrites_but_keep_both_and_self_copy_do_not() {
        let dir = tempfile::tempdir().unwrap();
        let p = dir.path();
        let (src, into) = (p.join("src"), p.join("into"));
        fs::create_dir(&src).unwrap();
        fs::create_dir(&into).unwrap();
        let a = src.join("a.txt");
        write(&a, "new");
        write(&into.join("a.txt"), "old");
        assert_eq!(
            conflicts(std::slice::from_ref(&a), &into),
            vec![(a.clone(), into.join("a.txt"))]
        );
        assert!(
            conflicts(std::slice::from_ref(&a), &src).is_empty(),
            "a file's own place is not a conflict"
        );
        assert_eq!(
            plan_with(
                std::slice::from_ref(&a),
                &into,
                Action::Copy,
                Conflict::KeepBoth
            )
            .unwrap(),
            vec![(a.clone(), into.join("a 2.txt"))]
        );
        let pairs = plan_with(
            std::slice::from_ref(&a),
            &into,
            Action::Copy,
            Conflict::Replace,
        )
        .unwrap();
        assert_eq!(pairs, vec![(a.clone(), into.join("a.txt"))]);
        run_with(
            Action::Copy,
            &pairs,
            true,
            &Counter::default(),
            &CancelFlag::new(),
        )
        .unwrap();
        assert_eq!(fs::read(into.join("a.txt")).unwrap(), b"new");
        assert_eq!(fs::read(&a).unwrap(), b"new");

        // Copying into the same folder keeps both even under Replace.
        let pairs = plan_with(
            std::slice::from_ref(&a),
            &src,
            Action::Copy,
            Conflict::Replace,
        )
        .unwrap();
        assert_eq!(pairs, vec![(a.clone(), src.join("a 2.txt"))]);
        run_with(
            Action::Copy,
            &pairs,
            true,
            &Counter::default(),
            &CancelFlag::new(),
        )
        .unwrap();
        assert_eq!(fs::read(&a).unwrap(), b"new");
        assert_eq!(fs::read(src.join("a 2.txt")).unwrap(), b"new");

        // A second item of the same name in one batch takes the next free name.
        let other = p.join("other");
        fs::create_dir(&other).unwrap();
        write(&other.join("a.txt"), "later");
        let pairs = plan_with(
            &[a.clone(), other.join("a.txt")],
            &into,
            Action::Copy,
            Conflict::Replace,
        )
        .unwrap();
        assert_eq!(
            pairs,
            vec![
                (a.clone(), into.join("a.txt")),
                (other.join("a.txt"), into.join("a 2.txt"))
            ]
        );

        // Moving a folder over a taken folder replaces it wholly.
        write(&src.join("box").join("in.txt"), "fresh");
        write(&into.join("box").join("stale.txt"), "stale");
        let pairs = plan_with(&[src.join("box")], &into, Action::Move, Conflict::Replace).unwrap();
        run_with(
            Action::Move,
            &pairs,
            true,
            &Counter::default(),
            &CancelFlag::new(),
        )
        .unwrap();
        assert_eq!(fs::read(into.join("box").join("in.txt")).unwrap(), b"fresh");
        assert!(!into.join("box").join("stale.txt").exists());
        assert!(!src.join("box").exists());

        // A KeepBoth run refuses a destination that appeared after planning.
        write(&src.join("race.txt"), "mine");
        write(&into.join("race.txt"), "theirs");
        let race = vec![(src.join("race.txt"), into.join("race.txt"))];
        let failed = run(Action::Copy, &race, &Counter::default(), &CancelFlag::new()).unwrap_err();
        assert_eq!(failed.cause.kind(), io::ErrorKind::AlreadyExists);
        assert_eq!(fs::read(into.join("race.txt")).unwrap(), b"theirs");
    }

    #[test]
    fn one_replace_choice_resolves_every_collision_in_the_batch() {
        let dir = tempfile::tempdir().unwrap();
        let p = dir.path();
        let (src, into) = (p.join("src"), p.join("into"));
        fs::create_dir(&src).unwrap();
        fs::create_dir(&into).unwrap();
        let (a, b) = (src.join("a.txt"), src.join("b.txt"));
        write(&a, "new a");
        write(&b, "new b");
        write(&into.join("a.txt"), "old a");
        write(&into.join("b.txt"), "old b");
        let paths = vec![a.clone(), b.clone()];
        assert_eq!(conflicts(&paths, &into).len(), 2);

        // One Replace policy settles both taken names the same way, without asking again.
        let pairs = plan_with(&paths, &into, Action::Copy, Conflict::Replace).unwrap();
        assert_eq!(
            pairs,
            vec![
                (a.clone(), into.join("a.txt")),
                (b.clone(), into.join("b.txt"))
            ]
        );
        run_with(
            Action::Copy,
            &pairs,
            true,
            &Counter::default(),
            &CancelFlag::new(),
        )
        .unwrap();
        assert_eq!(fs::read(into.join("a.txt")).unwrap(), b"new a");
        assert_eq!(fs::read(into.join("b.txt")).unwrap(), b"new b");
        assert_eq!(fs::read(&a).unwrap(), b"new a");
        assert_eq!(fs::read(&b).unwrap(), b"new b");

        // KeepBoth likewise applies to the whole batch: both incoming names are numbered.
        let pairs = plan_with(&paths, &into, Action::Copy, Conflict::KeepBoth).unwrap();
        assert_eq!(
            pairs,
            vec![
                (a.clone(), into.join("a 2.txt")),
                (b.clone(), into.join("b 2.txt"))
            ]
        );
    }

    #[test]
    fn undo_a_move_returns_each_item_to_its_original_place() {
        let dir = tempfile::tempdir().unwrap();
        let p = dir.path();
        let (src, into) = (p.join("src"), p.join("into"));
        fs::create_dir(&src).unwrap();
        fs::create_dir(&into).unwrap();
        let a = src.join("a.txt");
        write(&a, "alpha");
        let pairs = vec![(a.clone(), into.join("a.txt"))];
        let done = run_with(
            Action::Move,
            &pairs,
            false,
            &Counter::default(),
            &CancelFlag::new(),
        )
        .unwrap();
        assert!(!a.exists());
        let Undo::MoveBack(back) = undo(Action::Move, &done) else {
            panic!("a move must wind back by moving");
        };
        assert_eq!(back, vec![(into.join("a.txt"), a.clone())]);
        run_with(
            Action::Move,
            &back,
            false,
            &Counter::default(),
            &CancelFlag::new(),
        )
        .unwrap();
        assert_eq!(fs::read(&a).unwrap(), b"alpha");
        assert!(!into.join("a.txt").exists());
    }

    #[test]
    fn undo_a_copy_lists_the_copies_for_the_trash_and_keeps_the_sources() {
        let dir = tempfile::tempdir().unwrap();
        let p = dir.path();
        let (src, into) = (p.join("src"), p.join("into"));
        fs::create_dir(&src).unwrap();
        fs::create_dir(&into).unwrap();
        let (a, b) = (src.join("a.txt"), src.join("b.txt"));
        write(&a, "alpha");
        write(&b, "beta");
        let pairs = vec![
            (a.clone(), into.join("a.txt")),
            (b.clone(), into.join("b.txt")),
        ];
        let done = run_with(
            Action::Copy,
            &pairs,
            false,
            &Counter::default(),
            &CancelFlag::new(),
        )
        .unwrap();
        assert_eq!(
            undo(Action::Copy, &done),
            Undo::Trash(vec![into.join("a.txt"), into.join("b.txt")])
        );
        // The sources were never touched.
        assert_eq!(fs::read(&a).unwrap(), b"alpha");
        assert_eq!(fs::read(&b).unwrap(), b"beta");

        // A cancelled job undoes only the part it carried out.
        let part = Done {
            pairs: vec![(a.clone(), into.join("a.txt"))],
            files: 1,
            bytes: 5,
            cancelled: true,
        };
        assert_eq!(
            undo(Action::Copy, &part),
            Undo::Trash(vec![into.join("a.txt")])
        );
    }

    /// A progress hook that rewrites one file each time the copy counts a chunk. A copy can no
    /// longer land short on its own, so a failing check is provoked the way it happens for real:
    /// one side changes while the job is running.
    struct Corrupt(Counter, PathBuf);

    impl Progress for Corrupt {
        fn set_total(&self, total: u64) {
            self.0.set_total(total);
        }
        fn set_done(&self, done: u64) {
            self.0.set_done(done);
        }
        fn add(&self, n: u64) {
            self.0.add(n);
            let _ = fs::write(&self.1, b"corrupted");
        }
        fn done(&self) -> u64 {
            self.0.done()
        }
        fn total(&self) -> u64 {
            self.0.total()
        }
    }

    #[test]
    fn verify_a_copy_passes_when_the_bytes_match() {
        let dir = tempfile::tempdir().unwrap();
        let p = dir.path();
        let (src, into) = (p.join("src"), p.join("into"));
        fs::create_dir(&src).unwrap();
        fs::create_dir(&into).unwrap();
        let a = src.join("a.txt");
        write(&a, "alpha");
        let pairs = vec![(a.clone(), into.join("a.txt"))];
        run_with_verify(
            Action::Copy,
            &pairs,
            false,
            true,
            &Counter::default(),
            &CancelFlag::new(),
        )
        .unwrap();
        assert_eq!(fs::read(into.join("a.txt")).unwrap(), b"alpha");
        assert_eq!(fs::read(&a).unwrap(), b"alpha");

        // A whole folder is checked file by file at the matching relative place.
        let tree = src.join("tree");
        write(&tree.join("x.txt"), "xx");
        write(&tree.join("sub").join("y.txt"), "yy");
        let pairs = vec![(tree.clone(), into.join("tree"))];
        run_with_verify(
            Action::Copy,
            &pairs,
            false,
            true,
            &Counter::default(),
            &CancelFlag::new(),
        )
        .unwrap();
        assert_eq!(fs::read(into.join("tree").join("x.txt")).unwrap(), b"xx");
        assert_eq!(
            fs::read(into.join("tree").join("sub").join("y.txt")).unwrap(),
            b"yy"
        );
    }

    #[test]
    fn verify_a_copy_fails_when_the_destination_does_not_match() {
        let dir = tempfile::tempdir().unwrap();
        let p = dir.path();
        let (src, into) = (p.join("src"), p.join("into"));
        fs::create_dir(&src).unwrap();
        fs::create_dir(&into).unwrap();
        let a = src.join("a.txt");
        write(&a, "alpha");
        let pairs = vec![(a.clone(), into.join("a.txt"))];
        let corrupt = Corrupt(Counter::default(), a.clone());
        let err = run_with_verify(
            Action::Copy,
            &pairs,
            false,
            true,
            &corrupt,
            &CancelFlag::new(),
        )
        .unwrap_err();
        assert_eq!(err.item, a);
        assert!(err.cause.to_string().contains("mismatch"));
        // A copy that fails its check is not one of the finished items: the window must not rename
        // the tabs to a place it has just told the person it cannot trust.
        assert!(err.done.pairs.is_empty());
        assert_eq!(
            fs::read(into.join("a.txt")).unwrap(),
            b"alpha",
            "the destination holds the bytes the source had when it crossed"
        );
    }

    #[test]
    fn verify_before_remove_keeps_the_source_when_the_copy_is_wrong() {
        let dir = tempfile::tempdir().unwrap();
        let p = dir.path();
        let (src, into) = (p.join("src"), p.join("into"));
        fs::create_dir(&src).unwrap();
        fs::create_dir(&into).unwrap();
        let a = src.join("a.txt");
        write(&a, "alpha");
        let to = into.join("a.txt");
        let corrupt = Corrupt(Counter::default(), a.clone());
        let r = copy_verify_remove(&a, &to, &corrupt, &CancelFlag::new(), true);
        assert!(r.is_err());
        // The check ran before the delete, so the source is still there to try again.
        assert!(a.exists(), "a move whose copy failed its check keeps the original");
        assert_eq!(fs::read(&to).unwrap(), b"alpha");

        // With the bytes matching, the same path copies, checks and then removes the source.
        let b = src.join("b.txt");
        write(&b, "beta");
        copy_verify_remove(
            &b,
            &into.join("b.txt"),
            &Counter::default(),
            &CancelFlag::new(),
            true,
        )
        .unwrap();
        assert!(!b.exists());
        assert_eq!(fs::read(into.join("b.txt")).unwrap(), b"beta");
    }

    struct StopProgress(Counter, CancelFlag);

    impl Progress for StopProgress {
        fn set_total(&self, total: u64) {
            self.0.set_total(total);
        }
        fn set_done(&self, done: u64) {
            self.0.set_done(done);
        }
        fn add(&self, n: u64) {
            self.0.add(n);
            self.1.cancel();
        }
        fn done(&self) -> u64 {
            self.0.done()
        }
        fn total(&self) -> u64 {
            self.0.total()
        }
    }

    fn read_zip(p: &Path) -> zip::ZipArchive<fs::File> {
        zip::ZipArchive::new(fs::File::open(p).unwrap()).unwrap()
    }

    fn zip_text(z: &mut zip::ZipArchive<fs::File>, name: &str) -> String {
        let mut f = z.by_name(name).unwrap();
        let mut out = Vec::new();
        std::io::Read::read_to_end(&mut f, &mut out).unwrap();
        String::from_utf8(out).unwrap()
    }

    #[test]
    fn compress_keeps_nested_names_empty_folders_and_leaves_links_out() {
        let dir = tempfile::tempdir().unwrap();
        let p = dir.path();
        let tree = p.join("tree");
        write(&tree.join("a.txt"), "hello");
        write(&tree.join("sub").join("b.txt"), "world");
        fs::create_dir_all(tree.join("sub").join("empty")).unwrap();
        let link = tree.join("link.txt");
        #[cfg(unix)]
        std::os::unix::fs::symlink(tree.join("a.txt"), &link).unwrap();
        #[cfg(windows)]
        std::os::windows::fs::symlink_file(tree.join("a.txt"), &link).unwrap();
        let target = p.join("tree.zip");
        let (pr, cancel) = (Counter::default(), CancelFlag::new());
        let done = compress(std::slice::from_ref(&tree), &target, &pr, &cancel).unwrap();
        assert_eq!((done.files, done.bytes, done.cancelled), (2, 10, false));
        assert_eq!((pr.done(), pr.total()), (10, 10));
        let mut z = read_zip(&target);
        assert!(z.by_name("tree/").is_ok());
        assert!(z.by_name("tree/sub/empty/").is_ok());
        assert!(z.by_name("tree/link.txt").is_err());
        assert_eq!(zip_text(&mut z, "tree/a.txt"), "hello");
        assert_eq!(zip_text(&mut z, "tree/sub/b.txt"), "world");

        // A single file is stored under its own name.
        let target = p.join("one.zip");
        let done = compress(
            std::slice::from_ref(&tree.join("a.txt")),
            &target,
            &Counter::default(),
            &CancelFlag::new(),
        )
        .unwrap();
        assert_eq!((done.files, done.bytes), (1, 5));
        assert_eq!(zip_text(&mut read_zip(&target), "a.txt"), "hello");
    }

    #[test]
    fn a_cancelled_or_failed_compress_removes_the_partial_archive() {
        let dir = tempfile::tempdir().unwrap();
        let p = dir.path();
        let a = p.join("a.txt");
        write(&a, "hello");
        let flag = CancelFlag::new();
        let stop = StopProgress(Counter::default(), flag.clone());
        let target = p.join("stop.zip");
        let done = compress(std::slice::from_ref(&a), &target, &stop, &flag).unwrap();
        assert!(done.cancelled);
        assert!(!target.exists(), "a cancelled archive is not left behind");

        let before = p.join("taken.zip");
        write(&before, "keep");
        let failed = compress(
            std::slice::from_ref(&a),
            &before,
            &Counter::default(),
            &CancelFlag::new(),
        )
        .unwrap_err();
        assert_eq!(failed.item, before);
        assert_eq!(fs::read(p.join("taken.zip")).unwrap(), b"keep");
    }
}
