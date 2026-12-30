//! Replace in files: the matches of one search in every file of a folder, or of a list handed over
//! from outside, counted first and written after, one file at a time. Nothing here asks the user or
//! names a command: the window shows what [`scan`] or [`scan_list`] found and calls
//! [`replace_paths`] when it is told to.
//!
//! Each file is read, written to a temp beside it and swapped in with one rename, so no file is
//! ever part-rewritten. A file is witnessed when it is read, and a file another program changed
//! while the run worked is left alone rather than written back over: a sweep of a thousand logs
//! takes minutes, and a log is being written.

use std::io;
use std::ops::ControlFlow;
use std::path::{Path, PathBuf};

use crate::find_files::{list_files, open_text, search_text, MAX_FILES};
use crate::replace::Template;
use crate::save::{self, Transform};
use crate::search::{Matcher, Query, SearchEnd};
use crate::witness::{Stale, Witness};
#[cfg(test)]
use verilume_repair::progress::CancelFlag;
use verilume_repair::progress::{Cancel, Counter, Progress};

/// What the run passed a file over with: the reason, in a type the window puts into words.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Pass {
    /// Its bytes do not look like text.
    Binary,
    /// It is an archive rather than a text file: its name says gzip, and the text inside it is not
    /// the bytes on disk, so replacing in it would leave a broken file where a real one was.
    Packed,
    /// Its owner marked it not writable, so writing it would be a change the mark protects against.
    ReadOnly,
    /// The search cannot be used in the file's encoding; the text is the search library's own.
    Pattern(String),
    /// The file could not be read, or its new text could not be put in its place.
    Io(String),
    /// Another program changed the file while the run read it, so its new text was not written.
    Changed(Stale),
    /// The task was stopped while the file was being written, so it was left as it was.
    Cancelled,
}

/// One file the search found matches in.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Tally {
    pub path: PathBuf,
    /// How many matches its text holds.
    pub hits: u64,
}

/// What a look over a folder says: where the matches are, and what was passed over.
#[derive(Clone, Debug, Default)]
pub struct Scan {
    /// The files with at least one match, in the order the walk gave them.
    pub tallies: Vec<Tally>,
    /// The files that were looked at and set aside, with why.
    pub passed: Vec<(PathBuf, Pass)>,
    /// Every match in `tallies` added up.
    pub matches: u64,
    /// How many files were searched to the end; the ones set aside are counted in
    /// [`Scan::passed`] instead.
    pub read: usize,
    /// The task was cancelled; what was read up to that point is still reported.
    pub cancelled: bool,
    /// The walk reached [`MAX_FILES`] files, so the folder holds more than were searched.
    pub capped: bool,
    /// Names the leaving-out rules kept out of the walk. A sweep is the one action here that cannot be
    /// undone in bulk, so a folder that was meant to be skipped has to be visible in the answer.
    pub excluded: usize,
    /// The rules that took nothing away, in the words they were typed in. A folder name one letter
    /// wrong is the mistake that leaves a vendor tree in the list of files to rewrite.
    pub unused: Vec<String>,
}

/// One file the run rewrote.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Change {
    pub path: PathBuf,
    /// The matches it replaced, counted as they were written.
    pub hits: u64,
    /// The size of the new text.
    pub bytes: u64,
}

/// What a run of [`replace_paths`] did.
#[derive(Clone, Debug, Default)]
pub struct Written {
    /// The files it put new text in.
    pub changes: Vec<Change>,
    /// The files it set aside, with why.
    pub passed: Vec<(PathBuf, Pass)>,
    /// Every replacement added up.
    pub replacements: u64,
    /// The size of every new text added up.
    pub bytes: u64,
    /// The task was cancelled; `changes` holds the files that were finished.
    pub cancelled: bool,
}

/// Whether a name belongs to Verilume's own work in a folder rather than to the user: the temp file
/// a save is still writing, the copy `ReplaceFileW` makes on Windows, or the `--bak` copy a past run
/// left as its way back. A sweep of `*.tmp` must not rewrite the file that is about to become a log,
/// and a second sweep must not edit the safety copy the first one made — which is the one file in the
/// folder whose text a person may still need to read.
pub(crate) fn ours(path: &Path) -> bool {
    let Some(name) = path.file_name() else {
        return false;
    };
    let name = name.to_string_lossy();
    name.ends_with(".verilume.tmp")
        || name.ends_with(".bigtext.tmp")
        || name.ends_with(".bak.tmp")
        || name.ends_with(".bak")
}

/// Whether the file is something Verilume reads by unpacking it rather than text it can put back. A
/// week of logs is half `.gz` by name alone, and a sweep must not answer that with a byte heuristic:
/// the replacement text streamed into a `.gz` is a file nothing can open afterwards.
fn packed(path: &Path) -> bool {
    crate::decompress::detect(path).is_some()
}

/// Every file under `dir` whose name fits `globs` and fits none of `except`, with how many matches of
/// `query` each one holds.
///
/// Each file is read with its own encoding, so a folder of UTF-8 and UTF-16 logs is searched in one
/// run, and nothing is written. A file that does not look like text, that cannot be read, or whose
/// encoding the search cannot be used in is reported in [`Scan::passed`] rather than stopping the
/// run; a file with no match is not reported at all, which is what makes an empty [`Scan::tallies`]
/// a complete answer.
pub fn scan(
    dir: &Path,
    query: &Query,
    globs: &[String],
    except: &[String],
    recursive: bool,
    cancel: &dyn Cancel,
    progress: Option<&dyn Progress>,
) -> io::Result<Scan> {
    let found = list_files(dir, globs, except, recursive, cancel)?;
    // All three describe the walk, so they are read before it gives up its list, which the tally
    // loop then takes by slice.
    let excluded = found.left_out();
    let unused = except
        .iter()
        .zip(&found.excluded)
        .filter(|(_, taken)| **taken == 0)
        .map(|(p, _)| p.clone())
        .collect();
    let files = found.files;
    let capped = files.len() >= MAX_FILES;
    let mut out = scan_list(&files, query, cancel, progress);
    out.capped = capped;
    out.excluded = excluded;
    out.unused = unused;
    Ok(out)
}

/// How many matches of `query` each file of `paths` holds, with no walk and nothing written.
///
/// The list is the whole scope: no name rule is consulted, because the files were named already,
/// and a rule that fitted nothing would warn about a walk that never happened. [`Scan::capped`],
/// [`Scan::excluded`] and [`Scan::unused`] therefore stay empty, and [`Scan::read`] counts to the
/// length of the list. A file the list names that no longer exists is reported in
/// [`Scan::passed`] like any other, which is what makes a stale handover visible instead of quiet.
pub fn scan_list(
    paths: &[PathBuf],
    query: &Query,
    cancel: &dyn Cancel,
    progress: Option<&dyn Progress>,
) -> Scan {
    let mut out = Scan::default();
    if cancel.is_cancelled() {
        // Nothing was read, so the files the list still names are not a claim that they hold no
        // match.
        out.cancelled = true;
        return out;
    }
    let total = paths.len() as u64;
    if let Some(p) = progress {
        p.set_total(total);
    }
    for (i, path) in paths.iter().enumerate() {
        if ours(path) {
            continue;
        }
        if cancel.is_cancelled() {
            out.cancelled = true;
            break;
        }
        if let Some(p) = progress {
            p.set_done(i as u64);
        }
        match count_one(path, query, cancel) {
            Peek::Stop => {
                out.cancelled = true;
                break;
            }
            Peek::Skip(why) => out.passed.push((path.clone(), why)),
            Peek::None => out.read += 1,
            Peek::Some(hits) => {
                out.read += 1;
                out.matches += hits;
                out.tallies.push(Tally {
                    path: path.clone(),
                    hits,
                });
            }
        }
    }
    if let Some(p) = progress {
        p.set_done(total);
    }
    out
}

/// What looking at one file says about it.
enum Peek {
    /// The file holds this many matches.
    Some(u64),
    /// The file holds none.
    None,
    /// The file was not searched.
    Skip(Pass),
    /// The task was cancelled in the middle of the file.
    Stop,
}

/// Counting the matches of `query` in `path`, reading it the way Find in files does.
fn count_one(path: &Path, query: &Query, cancel: &dyn Cancel) -> Peek {
    if packed(path) {
        return Peek::Skip(Pass::Packed);
    }
    let buf = match open_text(path) {
        Ok(None) => return Peek::Skip(Pass::Binary),
        Ok(Some(buf)) => buf,
        Err(e) => return Peek::Skip(Pass::Io(save::describe(&e, path))),
    };
    let m = match Matcher::new(query, buf.codec) {
        Ok(m) => m,
        Err(e) => return Peek::Skip(Pass::Pattern(e)),
    };
    let mut hits = 0u64;
    let end = search_text(&buf, &m, cancel, |_| {
        hits += 1;
        ControlFlow::Continue(())
    });
    if end == SearchEnd::Cancelled {
        return Peek::Stop;
    }
    if hits == 0 {
        Peek::None
    } else {
        Peek::Some(hits)
    }
}

/// The files [`replace_paths`] may write, from the files a [`scan`] found matches in.
pub fn paths(tallies: &[Tally]) -> Vec<PathBuf> {
    tallies.iter().map(|t| t.path.clone()).collect()
}

/// Replacing every match of `query` with `tpl` in each file of `paths`, one file at a time.
///
/// A file whose text holds no match is left alone: its bytes, its date and its owner are not
/// touched and no backup is made of it. With `backup`, the text that was there goes to
/// `<file>.bak` beside it, the way a save puts it there, so the file can be compared with what it
/// was and put back. With `force`, a file another program changed in the middle of the run is
/// written anyway, and its own newer text is lost: a script with no one to ask has to be told
/// twice. A file that cannot be written is reported and the run goes on with the rest; the files it
/// finished stay finished.
///
/// The counts are what the writing found, not what an earlier [`scan`] said: a file that was
/// changed between the look and the run is replaced as it is now, which is the only text the run
/// can answer for. `progress` counts files, not bytes: one bar for the whole folder.
pub fn replace_paths(
    paths: &[PathBuf],
    query: &Query,
    tpl: &Template,
    backup: bool,
    force: bool,
    cancel: &dyn Cancel,
    progress: Option<&dyn Progress>,
) -> Written {
    let mut out = Written::default();
    let total = paths.len() as u64;
    if let Some(p) = progress {
        p.set_total(total);
    }
    for (i, path) in paths.iter().enumerate() {
        if cancel.is_cancelled() {
            out.cancelled = true;
            break;
        }
        if let Some(p) = progress {
            p.set_done(i as u64);
        }
        match write_one(path, query, tpl, backup, force, cancel) {
            Ok(Some(change)) => {
                out.replacements += change.hits;
                out.bytes += change.bytes;
                out.changes.push(change);
            }
            Ok(None) => {}
            Err(Pass::Cancelled) => {
                out.cancelled = true;
                break;
            }
            Err(why) => out.passed.push((path.clone(), why)),
        }
    }
    if let Some(p) = progress {
        p.set_done(total);
    }
    out
}

/// Replacing in one file: `Ok(None)` when its text holds no match, `Err` when it was not written.
fn write_one(
    path: &Path,
    query: &Query,
    tpl: &Template,
    backup: bool,
    force: bool,
    cancel: &dyn Cancel,
) -> Result<Option<Change>, Pass> {
    if ours(path) {
        return Ok(None);
    }
    if packed(path) {
        return Err(Pass::Packed);
    }
    if !force && save::read_only(path) {
        return Err(Pass::ReadOnly);
    }
    let buf = match open_text(path) {
        Ok(None) => return Err(Pass::Binary),
        Ok(Some(buf)) => buf,
        Err(e) => return Err(Pass::Io(save::describe(&e, path))),
    };
    // Of the bytes this run reads, so that what came after them can be told from them.
    let was = Witness::of(&buf.source);
    let m = Matcher::new(query, buf.codec).map_err(Pass::Pattern)?;
    let (temp, stats) = match save::write_temp(
        &buf,
        path,
        Transform::Replace {
            matcher: &m,
            template: tpl,
            range: 0..buf.len(),
        },
        cancel,
        &Counter::default(),
    ) {
        Ok(x) => x,
        Err(save::SaveError::Cancelled) => return Err(Pass::Cancelled),
        Err(save::SaveError::Io(e)) => return Err(Pass::Io(e)),
    };
    // The handle the old text was read through goes before its place is taken: on Windows the swap
    // refuses to work while a process still holds the file open.
    drop(buf);
    if stats.count == 0 {
        // Nothing matched after all, so the file keeps its own date and no backup is made of it.
        let _ = std::fs::remove_file(&temp);
        return Ok(None);
    }
    if let Some(stale) = may_write(&was, path, force) {
        let _ = std::fs::remove_file(&temp);
        return Err(Pass::Changed(stale));
    }
    // The swap moves the temp file into the old one's place, so the old file's own marks are gone
    // unless they are carried across: a sweep of a folder of 0600 exports must not return a folder
    // anyone on the machine can read.
    if let Ok(md) = std::fs::metadata(path) {
        let _ = std::fs::set_permissions(&temp, md.permissions());
    }
    save::finalize(&temp, path, backup).map_err(Pass::Io)?;
    Ok(Some(Change {
        path: path.to_path_buf(),
        hits: stats.count,
        bytes: stats.bytes_out,
    }))
}

/// Whether the text just built from `was` may still go into `path`'s place: `None` when the file is
/// the one that was read, and [`Stale`] with how it is not. `force` answers the question in advance,
/// which is what loses whatever was written since.
pub fn may_write(was: &Witness, path: &Path, force: bool) -> Option<Stale> {
    if force {
        return None;
    }
    was.stale(path)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::find_files::patterns;

    fn query(pattern: &str) -> Query {
        Query {
            pattern: pattern.into(),
            case_sensitive: true,
            ..Default::default()
        }
    }

    fn put(dir: &Path, name: &str, text: &[u8]) -> PathBuf {
        let p = dir.join(name);
        if let Some(d) = p.parent() {
            std::fs::create_dir_all(d).unwrap();
        }
        std::fs::write(&p, text).unwrap();
        p
    }

    fn counted(scan: &Scan) -> Vec<(String, u64)> {
        let mut got: Vec<(String, u64)> = scan
            .tallies
            .iter()
            .map(|t| {
                (
                    t.path.file_name().unwrap().to_string_lossy().into_owned(),
                    t.hits,
                )
            })
            .collect();
        got.sort();
        got
    }

    #[test]
    fn counts_the_matches_of_every_file_without_writing() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        let a = put(root, "a.log", b"one\ntwo ERROR here\nthree ERROR\n");
        put(root, "b.txt", b"ERROR not a log\n");
        put(root, "sub/c.log", b"ERROR\nquiet\nERROR again\n");
        put(root, "quiet.log", b"nothing to see\n");
        let c = CancelFlag::new();
        let scan = scan(
            root,
            &query("ERROR"),
            &patterns("*.log"),
            &[],
            true,
            &c,
            None,
        )
        .unwrap();
        assert_eq!(
            counted(&scan),
            vec![("a.log".to_string(), 2), ("c.log".to_string(), 2)]
        );
        assert_eq!(scan.matches, 4);
        assert_eq!(scan.read, 3);
        assert_eq!(scan.passed, vec![]);
        assert!(!scan.cancelled);
        assert!(!scan.capped);
        // A look writes nothing: not into the file, and not a temp of ours beside it.
        assert_eq!(
            std::fs::read_to_string(&a).unwrap(),
            "one\ntwo ERROR here\nthree ERROR\n"
        );
        assert_eq!(std::fs::read_dir(root).unwrap().count(), 4);
    }

    #[test]
    fn a_leaving_out_rule_holds_a_folder_out_of_the_count() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        put(root, "a.log", b"ERROR\n");
        put(root, "vendor/b.log", b"ERROR ERROR\n");
        put(root, "vendor/c.log", b"ERROR\n");
        let c = CancelFlag::new();
        let kept = scan(
            root,
            &query("ERROR"),
            &[],
            &patterns("vendor"),
            true,
            &c,
            None,
        )
        .unwrap();
        assert_eq!(counted(&kept), vec![("a.log".to_string(), 1)]);
        // The folder is one name left out, not two, because what was inside it was never read.
        assert_eq!(kept.excluded, 1);
        assert!(kept.unused.is_empty());
        // A rule that fits nothing is the mistake worth telling the person about, since the count of
        // files it leaves in looks exactly like a folder that was searched.
        let mistyped = scan(
            root,
            &query("ERROR"),
            &[],
            &patterns("vendr"),
            true,
            &c,
            None,
        )
        .unwrap();
        assert_eq!(
            counted(&mistyped),
            vec![
                ("a.log".to_string(), 1),
                ("b.log".to_string(), 2),
                ("c.log".to_string(), 1),
            ]
        );
        assert_eq!(mistyped.excluded, 0);
        assert_eq!(mistyped.unused, vec!["vendr".to_string()]);
    }

    #[test]
    fn a_handed_list_is_counted_without_a_walk_or_a_name_rule() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        let outside = tempfile::tempdir().unwrap();
        let a = put(root, "a.log", b"ERROR\nERROR\n");
        let vendored = put(root, "vendor/v.log", b"ERROR ERROR ERROR\n");
        let q = put(outside.path(), "elsewhere.txt", b"ERROR\n");
        let quiet = put(root, "quiet.log", b"nothing\n");
        let gone = root.join("gone.log");
        let c = CancelFlag::new();
        // A rule that fits nothing is invisible here: nothing was filtered, so there is no mistyped
        // name to warn about, and a `capped` that never applied would read as a bigger folder.
        let scan = scan_list(&[a, vendored, q, quiet, gone], &query("ERROR"), &c, None);
        assert_eq!(scan.matches, 6);
        assert_eq!(scan.read, 4);
        assert_eq!(scan.tallies.len(), 3);
        assert!(!scan.capped);
        assert_eq!(scan.excluded, 0);
        assert!(scan.unused.is_empty());
        // The file that is no longer there is reported rather than counted as searched.
        assert_eq!(scan.passed.len(), 1);
        assert!(matches!(scan.passed[0].1, Pass::Io(_)));
        // A file outside the folder the choice came from is searched like any other: the list is
        // the scope, and no folder rule could have kept anything out of it.
        let names: Vec<String> = scan
            .tallies
            .iter()
            .map(|t| t.path.file_name().unwrap().to_string_lossy().into_owned())
            .collect();
        assert_eq!(
            names,
            vec![
                "a.log".to_string(),
                "v.log".to_string(),
                "elsewhere.txt".to_string()
            ]
        );
        // Nothing was written by the look, and no temp of ours was made beside either file.
        assert_eq!(
            std::fs::read_to_string(root.join("a.log")).unwrap(),
            "ERROR\nERROR\n"
        );
        assert_eq!(std::fs::read_dir(root).unwrap().count(), 3);
        assert_eq!(std::fs::read_dir(outside.path()).unwrap().count(), 1);
    }

    #[test]
    fn rewrites_the_files_that_hold_matches_and_leaves_the_rest() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        let a = put(root, "a.log", b"x ERROR y\nERROR\n");
        let q = put(root, "q.log", b"nothing\n");
        let c = CancelFlag::new();
        let scan = scan(root, &query("ERROR"), &[], &[], false, &c, None).unwrap();
        let out = replace_paths(
            &paths(&scan.tallies),
            &query("ERROR"),
            &Template::verbatim("WARN"),
            false,
            false,
            &c,
            None,
        );
        assert_eq!(out.replacements, 2);
        assert_eq!(out.bytes, "x WARN y\nWARN\n".len() as u64);
        assert_eq!(out.changes.len(), 1);
        assert_eq!(out.changes[0].path, a);
        assert_eq!(out.passed, vec![]);
        assert!(!out.cancelled);
        assert_eq!(std::fs::read_to_string(&a).unwrap(), "x WARN y\nWARN\n");
        assert_eq!(std::fs::read_to_string(&q).unwrap(), "nothing\n");
        // Without a backup the folder holds the same files it did before.
        assert_eq!(std::fs::read_dir(root).unwrap().count(), 2);
    }

    #[test]
    fn a_backup_holds_the_text_that_was_there() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        let a = put(root, "a.log", b"ERROR\n");
        let c = CancelFlag::new();
        let out = replace_paths(
            std::slice::from_ref(&a),
            &query("ERROR"),
            &Template::verbatim("WARN"),
            true,
            false,
            &c,
            None,
        );
        assert_eq!(out.changes.len(), 1);
        assert_eq!(std::fs::read_to_string(&a).unwrap(), "WARN\n");
        assert_eq!(
            std::fs::read_to_string(root.join("a.log.bak")).unwrap(),
            "ERROR\n"
        );
    }

    /// A save renames a fresh file over the target, so the marks the target had are not there after
    /// it unless the run carries them across.
    #[cfg(unix)]
    #[test]
    fn a_rewritten_file_keeps_the_permissions_it_had() {
        use std::os::unix::fs::PermissionsExt;
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        let a = put(root, "secret.log", b"ERROR\n");
        std::fs::set_permissions(&a, std::fs::Permissions::from_mode(0o600)).unwrap();
        let mode = |p: &Path| std::fs::metadata(p).unwrap().permissions().mode() & 0o777;
        let c = CancelFlag::new();
        let out = replace_paths(
            std::slice::from_ref(&a),
            &query("ERROR"),
            &Template::verbatim("WARN"),
            true,
            false,
            &c,
            None,
        );
        assert_eq!(out.changes.len(), 1);
        assert_eq!(std::fs::read_to_string(&a).unwrap(), "WARN\n");
        assert_eq!(mode(&a), 0o600, "the swap made the file world-readable");
        assert_eq!(
            mode(&root.join("secret.log.bak")),
            0o600,
            "the copy of what was there is open to everyone"
        );
    }

    #[test]
    fn a_search_that_does_not_compile_is_reported_for_every_file_it_reached() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        put(root, "a.log", b"ERROR\n");
        put(root, "b.log", b"ERROR\n");
        let c = CancelFlag::new();
        let mut q = query("(ERROR");
        q.regex = true;
        let scan = scan(root, &q, &[], &[], false, &c, None).unwrap();
        assert!(scan.tallies.is_empty());
        assert_eq!(scan.passed.len(), 2);
        assert!(scan
            .passed
            .iter()
            .all(|(_, w)| matches!(w, Pass::Pattern(_))));
        let out = replace_paths(
            &[root.join("a.log")],
            &q,
            &Template::verbatim("x"),
            false,
            false,
            &c,
            None,
        );
        assert_eq!(out.changes, vec![]);
        assert!(matches!(out.passed.as_slice(), [(_, Pass::Pattern(_))]));
        assert_eq!(
            std::fs::read_to_string(root.join("a.log")).unwrap(),
            "ERROR\n"
        );
    }

    #[test]
    fn a_file_that_is_not_text_is_passed_over() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        let bin = put(root, "bin.log", b"ERROR\0\0\x01\x02");
        let c = CancelFlag::new();
        let out = replace_paths(
            std::slice::from_ref(&bin),
            &query("ERROR"),
            &Template::verbatim("WARN"),
            false,
            false,
            &c,
            None,
        );
        assert_eq!(out.changes, vec![]);
        assert!(matches!(out.passed.as_slice(), [(_, Pass::Binary)]));
        assert_eq!(std::fs::read(&bin).unwrap(), b"ERROR\0\0\x01\x02");
    }

    #[test]
    fn an_archive_is_left_an_archive_even_when_told_to_write() {
        use std::io::Write;
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        let mut e = flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::fast());
        e.write_all(b"ERROR packed\n").unwrap();
        let gz = put(root, "old.log.gz", &e.finish().unwrap());
        let was = std::fs::read(&gz).unwrap();
        let c = CancelFlag::new();
        let scan = scan(root, &query("ERROR"), &[], &[], false, &c, None).unwrap();
        assert!(scan.tallies.is_empty());
        assert!(matches!(scan.passed.as_slice(), [(_, Pass::Packed)]));
        // `--force` answers the question about a file another program changed, not about a file
        // whose bytes are not the text at all: the answer put there would open as nothing.
        let out = replace_paths(
            std::slice::from_ref(&gz),
            &query("ERROR"),
            &Template::verbatim("WARN"),
            false,
            true,
            &c,
            None,
        );
        assert_eq!(out.changes, vec![]);
        assert!(matches!(out.passed.as_slice(), [(_, Pass::Packed)]));
        assert_eq!(std::fs::read(&gz).unwrap(), was);
    }

    #[cfg(unix)]
    #[test]
    fn a_file_its_owner_marked_read_only_is_not_touched() {
        use std::os::unix::fs::PermissionsExt;
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        let locked = put(root, "locked.log", b"ERROR\n");
        std::fs::set_permissions(&locked, std::fs::Permissions::from_mode(0o444)).unwrap();
        let c = CancelFlag::new();
        let out = replace_paths(
            std::slice::from_ref(&locked),
            &query("ERROR"),
            &Template::verbatim("WARN"),
            false,
            false,
            &c,
            None,
        );
        assert_eq!(out.changes, vec![]);
        assert!(matches!(out.passed.as_slice(), [(_, Pass::ReadOnly)]));
        assert_eq!(std::fs::read_to_string(&locked).unwrap(), "ERROR\n");
        // `force` is the answer a script gives when it means to write over the mark, and the only
        // way the same call writes at all.
        let out = replace_paths(
            std::slice::from_ref(&locked),
            &query("ERROR"),
            &Template::verbatim("WARN"),
            false,
            true,
            &c,
            None,
        );
        assert_eq!(out.changes.len(), 1);
        assert_eq!(std::fs::read_to_string(&locked).unwrap(), "WARN\n");
        std::fs::set_permissions(&locked, std::fs::Permissions::from_mode(0o644)).unwrap();
    }

    #[test]
    fn the_run_leaves_verilumes_own_temp_files_alone() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        put(root, "notes.txt", b"ERROR\n");
        put(root, ".about.txt.1-2a3.verilume.tmp", b"ERROR\n");
        put(root, "old.txt.bak.tmp", b"ERROR\n");
        // The way back a past run left behind. Sweeping the folder twice must not edit it: it is the
        // only file here whose text says what the folder used to hold.
        put(root, "old.txt.bak", b"ERROR\n");
        let c = CancelFlag::new();
        let scan = scan(root, &query("ERROR"), &[], &[], true, &c, None).unwrap();
        assert_eq!(counted(&scan), vec![("notes.txt".to_string(), 1)]);
        assert_eq!(scan.read, 1);
        assert!(!scan.capped);
        // Asked for by name, a temp file is still not written: the same rule holds on both paths.
        let out = replace_paths(
            &[root.join("old.txt.bak.tmp")],
            &query("ERROR"),
            &Template::verbatim("WARN"),
            false,
            false,
            &c,
            None,
        );
        assert_eq!(out.changes, vec![]);
        assert_eq!(out.passed, vec![]);
        let out = replace_paths(
            &[root.join("old.txt.bak")],
            &query("ERROR"),
            &Template::verbatim("WARN"),
            false,
            false,
            &c,
            None,
        );
        assert_eq!(out.changes, vec![]);
        assert_eq!(
            std::fs::read_to_string(root.join("old.txt.bak")).unwrap(),
            "ERROR\n"
        );
        assert_eq!(
            std::fs::read_to_string(root.join("old.txt.bak.tmp")).unwrap(),
            "ERROR\n"
        );
        assert_eq!(
            std::fs::read_to_string(root.join(".about.txt.1-2a3.verilume.tmp")).unwrap(),
            "ERROR\n"
        );
    }

    #[test]
    fn a_file_changed_while_it_was_read_is_written_anyway_only_when_told_to() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        let a = put(root, "a.log", b"ERROR one\nERROR two\n");
        let was = Witness::at(&a).unwrap();
        // Nothing has happened to it: the run may write.
        assert_eq!(may_write(&was, &a, false), None);
        std::fs::write(&a, b"ERROR one\n").unwrap();
        // The file is 10 bytes shorter than the witness measured, and writing the output the run
        // built from the longer text would bring those bytes back to life.
        assert_eq!(
            may_write(&was, &a, false),
            Some(Stale::Truncated { by: 10 })
        );
        assert_eq!(may_write(&was, &a, true), None);
    }

    #[test]
    fn a_run_cancelled_before_it_starts_writes_nothing() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        let a = put(root, "a.log", b"ERROR\n");
        let c = CancelFlag::new();
        c.cancel();
        let out = replace_paths(
            std::slice::from_ref(&a),
            &query("ERROR"),
            &Template::verbatim("WARN"),
            false,
            false,
            &c,
            None,
        );
        assert!(out.cancelled);
        assert_eq!(out.changes, vec![]);
        assert_eq!(std::fs::read_to_string(&a).unwrap(), "ERROR\n");
        let scan = scan(root, &query("ERROR"), &[], &[], false, &c, None).unwrap();
        assert!(scan.cancelled);
        assert!(scan.tallies.is_empty());
        // The list has its own start, and an empty answer from it is no claim that the files hold
        // no match.
        let listed = scan_list(std::slice::from_ref(&a), &query("ERROR"), &c, None);
        assert!(listed.cancelled);
        assert!(listed.tallies.is_empty());
        assert_eq!(listed.read, 0);
    }

    #[test]
    fn a_run_cancelled_halfway_writes_no_file_halfway() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        // Big enough that the watcher gets its cancellation in while the first file is still being
        // streamed, so the files after it are never reached.
        let mut text = b"ERROR ".to_vec();
        text.extend_from_slice(&[b'x'; 48 << 20]);
        let big = put(root, "big.log", &text);
        let small = put(root, "small.log", b"ERROR\n");
        let c = CancelFlag::new();
        let watcher = {
            let c = c.clone();
            let root = root.to_path_buf();
            std::thread::spawn(move || {
                for _ in 0..200_000 {
                    let writing = std::fs::read_dir(&root)
                        .unwrap()
                        .flatten()
                        .any(|e| e.file_name().to_string_lossy().ends_with(".verilume.tmp"));
                    if writing {
                        c.cancel();
                        return;
                    }
                    std::thread::sleep(std::time::Duration::from_micros(200));
                }
            })
        };
        let out = replace_paths(
            &[big.clone(), small.clone()],
            &query("ERROR"),
            &Template::verbatim("WARN"),
            false,
            false,
            &c,
            None,
        );
        watcher.join().unwrap();
        assert!(out.cancelled, "{out:?}");
        assert!(
            !out.changes.iter().any(|ch| ch.path == small),
            "the run went past the cancellation: {out:?}",
        );
        assert_eq!(std::fs::read_to_string(&small).unwrap(), "ERROR\n");
        // Whichever way the timing went, the stopped file holds the text the run read, and no
        // half-written temp of it is left in the folder.
        let left = std::fs::read(&big).unwrap();
        assert!(left.len() == text.len() || out.changes.iter().any(|ch| ch.path == big));
        let temp: Vec<String> = std::fs::read_dir(root)
            .unwrap()
            .flatten()
            .map(|e| e.file_name().to_string_lossy().into_owned())
            .filter(|n| n.ends_with(".verilume.tmp"))
            .collect();
        assert_eq!(temp, Vec::<String>::new());
    }
}
