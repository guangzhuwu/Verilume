//! The side bar's file operations: New file…, New folder…, Rename…, Cut / Copy / Paste / Duplicate
//! (moving and copying files and whole folders between the folders of the tree) and moving a file
//! or folder to the Recycle Bin (the Trash on macOS and Linux), so a mistake can be undone there.
//! Tabs of the files involved are closed first (reopened after a rename or a move); a file with
//! unsaved changes stops the operation.

use std::path::{Path, PathBuf};
use std::sync::mpsc::{channel, Receiver, Sender};

use egui::Key;
use verilume::file::display_path;
use verilume::fsops::{Action, Done};
use verilume::rename;

use super::i18n::{tr, trf};
use super::VerilumeApp;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NameKind {
    NewFile,
    NewFolder,
    Rename,
}

/// The paths the side bar's Cut or Copy holds for its Paste, and whether pasting moves them. It is
/// kept apart from the text clipboard on purpose: cutting a file must not throw away the text the
/// user copied from a document, and pasting into a document must not paste a path.
pub struct Clip {
    pub paths: Vec<PathBuf>,
    pub cut: bool,
}

/// What the side bar asked of a folder: put the paths there, make copies of them there, or
/// duplicate them beside themselves — the last has no destination to name.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Job {
    Move,
    Copy,
    Dupe,
}

impl Job {
    fn action(self) -> Action {
        match self {
            Job::Move => Action::Move,
            Job::Copy | Job::Dupe => Action::Copy,
        }
    }

    /// The word over the task's progress bar.
    pub fn label(self) -> &'static str {
        match self {
            Job::Move => tr("Move"),
            Job::Copy => tr("Copy"),
            Job::Dupe => tr("Duplicate"),
        }
    }
}

/// A paste of files or folders into a folder, as the window needs it back: what the worker did, the
/// tabs it still owes to their new places and the folders whose listings went stale with it.
pub struct FileJob {
    pub job: Job,
    /// The folder the items went into; `None` for a duplicate, which uses each item's own folder.
    pub dir: Option<PathBuf>,
    /// The folders the items came from, which have to be read again as much as the destination.
    pub parents: Vec<PathBuf>,
    /// The tabs closed before the run, by the path they had then.
    pub tabs: Vec<PathBuf>,
    /// A finished cut takes the paths off the clipboard; a cancelled or failed one leaves them for
    /// the user to try again.
    pub clears_clip: bool,
    pub done: Done,
    /// The item the file system refused, with its reason, and what did happen before it.
    pub failed: Option<(PathBuf, String)>,
}

/// The dialog asking for a name.
pub struct NameDialog {
    pub kind: NameKind,
    /// The folder to create in, or the file or folder to rename.
    pub base: PathBuf,
    pub name: String,
    pub error: Option<String>,
    focus: bool,
}

pub struct FileOps {
    pub dialog: Option<NameDialog>,
    tx: Sender<(PathBuf, Result<(), String>)>,
    rx: Receiver<(PathBuf, Result<(), String>)>,
    /// Moves to the trash still running.
    pub trashing: usize,
    /// What Cut or Copy left for Paste to work on.
    pub clip: Option<Clip>,
    /// The paste still running, as its task id (one at a time: two of them would answer each
    /// other's folders in an order nobody can read).
    pub busy: Option<u64>,
}

impl Default for FileOps {
    fn default() -> Self {
        let (tx, rx) = channel();
        FileOps {
            dialog: None,
            tx,
            rx,
            trashing: 0,
            clip: None,
            busy: None,
        }
    }
}

/// Why `name` cannot be a file name here, if it cannot.
pub fn bad_name(name: &str) -> Option<&'static str> {
    let n = name.trim();
    if n.is_empty() {
        return Some("Type a name.");
    }
    if !verilume::fsops::name_ok(n) {
        return Some("This name cannot be used for a file.");
    }
    None
}

/// "the Recycle Bin" or "the Trash", as this system calls it.
pub fn trash_label() -> &'static str {
    if cfg!(windows) {
        tr("Move to the Recycle Bin")
    } else {
        tr("Move to the Trash")
    }
}

/// `p`'s name for a message, with the whole path when it has none (a drive or a root folder).
pub fn name_of(p: &Path) -> String {
    p.file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_else(|| display_path(p))
}

/// Why a paste was refused, before it wrote anything.
fn refused_text(r: &verilume::fsops::Refused) -> String {
    match r {
        verilume::fsops::Refused::NoFolder(p) => trf(
            "“{name}” is not a folder any more.",
            &[("name", &name_of(p))],
        ),
        verilume::fsops::Refused::Gone(p) => {
            trf("“{name}” is not there any more.", &[("name", &name_of(p))])
        }
        verilume::fsops::Refused::AlreadyThere(p) => trf(
            "“{name}” is already in that folder.",
            &[("name", &name_of(p))],
        ),
        verilume::fsops::Refused::IntoItself { from, into } => trf(
            "A folder cannot go inside itself: “{into}” is part of “{name}”.",
            &[("name", &name_of(from)), ("into", &name_of(into))],
        ),
    }
}

/// `p` is `root` or inside it (with or without the long-path prefix).
fn under(p: &Path, root: &Path) -> bool {
    let (p, root) = (
        PathBuf::from(display_path(p)),
        PathBuf::from(display_path(root)),
    );
    p == root || p.starts_with(&root)
}

impl VerilumeApp {
    pub(crate) fn ask_name(&mut self, kind: NameKind, base: PathBuf) {
        let name = if kind == NameKind::Rename {
            base.file_name()
                .map(|n| n.to_string_lossy().into_owned())
                .unwrap_or_default()
        } else {
            String::new()
        };
        self.file_ops.dialog = Some(NameDialog {
            kind,
            base,
            name,
            error: None,
            focus: true,
        });
    }

    /// The tabs of files at or under `path`; an error naming one with unsaved changes.
    pub(crate) fn tabs_under(&self, path: &Path) -> Result<Vec<(u64, PathBuf)>, String> {
        let mut v = Vec::new();
        for d in &self.docs {
            let Some(p) = d.path.as_deref().filter(|p| under(p, path)) else {
                continue;
            };
            if d.is_modified() {
                return Err(trf(
                    "Save or close “{name}” first: it has unsaved changes.",
                    &[("name", &d.title)],
                ));
            }
            v.push((d.id, p.to_path_buf()));
        }
        Ok(v)
    }

    /// The tabs of every file a whole batch of moves reaches, gathered in one pass over the open
    /// documents rather than one pass over the documents per name: a batch of ten thousand names
    /// asking ten thousand times is a hundred million path comparisons inside one frame.
    ///
    /// The batch is read the way its names are read afterwards, through [`rename::Carried`]: a move
    /// reaches a document when its own name or a folder above it stands in the batch.
    ///
    /// The order is the one [`Self::tabs_under`] would have answered in for each name in turn,
    /// because a caller closes these tabs and opens them again in it. The error names the same
    /// document the asking would have named: the first unsaved one the batch reaches, read against
    /// the name that reaches it first.
    pub(crate) fn tabs_under_moves(
        &self,
        moves: &rename::Carried,
    ) -> Result<Vec<(u64, PathBuf)>, String> {
        let mut found: Vec<(usize, usize)> = Vec::new();
        for (n, d) in self.docs.iter().enumerate() {
            if let Some(p) = d.path.as_deref() {
                if let Some(at) = moves.reaches_at(p) {
                    found.push((at, n));
                }
            }
        }
        found.sort_unstable();
        let mut v: Vec<(u64, PathBuf)> = Vec::with_capacity(found.len());
        for (_, n) in found {
            let d = &self.docs[n];
            let Some(p) = d.path.as_deref() else {
                continue;
            };
            if d.is_modified() {
                return Err(trf(
                    "Save or close “{name}” first: it has unsaved changes.",
                    &[("name", &d.title)],
                ));
            }
            if !v.iter().any(|(_, q)| super::same_path(q, p)) {
                v.push((d.id, p.to_path_buf()));
            }
        }
        Ok(v)
    }

    /// The side bar shows `dir` again with what changed in it.
    pub(crate) fn reread(&mut self, dir: &Path) {
        self.folder.expanded.insert(dir.to_path_buf());
        self.refresh_folder();
    }

    fn apply_name(&mut self) -> Result<(), String> {
        let Some(d) = &self.file_ops.dialog else {
            return Ok(());
        };
        let (kind, base, name) = (d.kind, d.base.clone(), d.name.trim().to_string());
        if let Some(e) = bad_name(&name) {
            return Err(tr(e).into());
        }
        let parent = if kind == NameKind::Rename {
            base.parent().map(Path::to_path_buf).unwrap_or_default()
        } else {
            base.clone()
        };
        let target = parent.join(&name);
        // A rename that only changes the case of letters is fine on case-insensitive disks.
        let same = kind == NameKind::Rename
            && base
                .file_name()
                .is_some_and(|n| n.to_string_lossy().eq_ignore_ascii_case(&name));
        if target.exists() && !same {
            return Err(tr("A file or folder with this name is already there.").into());
        }
        let io = |e: std::io::Error| super::friendly_io(&e, &target);
        match kind {
            NameKind::NewFile => {
                std::fs::OpenOptions::new()
                    .write(true)
                    .create_new(true)
                    .open(&target)
                    .map_err(io)?;
                self.reread(&parent);
                self.open_path(target);
            }
            NameKind::NewFolder => {
                std::fs::create_dir(&target).map_err(io)?;
                self.reread(&parent);
                self.folder.expanded.insert(target);
            }
            NameKind::Rename => {
                let tabs = self.tabs_under(&base)?;
                let paths: Vec<PathBuf> = tabs.iter().map(|(_, p)| p.clone()).collect();
                for (id, _) in &tabs {
                    self.close_tab(*id, true);
                }
                if let Err(e) = std::fs::rename(&base, &target) {
                    for (_, p) in tabs {
                        self.open_path(p);
                    }
                    return Err(io(e));
                }
                // Expanded folders inside a renamed folder stay expanded.
                let one = [(base.clone(), target.clone())];
                self.move_expanded(&rename::Carried::new(&one));
                self.reopen_tabs(&paths, &one);
                self.reread(&parent);
            }
        }
        self.persist_state();
        Ok(())
    }

    /// Cut / Copy: says what it took, because a click on a menu item is the only answer the window
    /// can give about a clipboard nothing is pasted from yet.
    pub(crate) fn set_clip(&mut self, paths: Vec<PathBuf>, cut: bool) {
        if paths.is_empty() {
            return;
        }
        let text = if paths.len() == 1 {
            let name = name_of(&paths[0]);
            if cut {
                trf("Cut “{name}”.", &[("name", &name)])
            } else {
                trf("Copied “{name}”.", &[("name", &name)])
            }
        } else {
            let n = paths.len().to_string();
            if cut {
                trf("Cut {n} files.", &[("n", &n)])
            } else {
                trf("Copied {n} files.", &[("n", &n)])
            }
        };
        self.file_ops.clip = Some(Clip { paths, cut });
        self.notify(text, None);
    }

    /// Paste: what the clipboard holds goes into `dir`, moved when it was cut and left in place
    /// when it was only copied.
    pub(crate) fn paste_files(&mut self, dir: PathBuf) {
        let Some(clip) = &self.file_ops.clip else {
            return;
        };
        let (cut, paths) = (clip.cut, clip.paths.clone());
        self.file_job(
            if cut { Job::Move } else { Job::Copy },
            Some(dir),
            paths,
            cut,
        );
    }

    /// Duplicate: a copy of every path next to itself, which is the one job whose items do not
    /// share a folder — a mixed selection copies each file where it lives.
    pub(crate) fn duplicate(&mut self, paths: Vec<PathBuf>) {
        self.file_job(Job::Dupe, None, paths, false);
    }

    /// Carries `paths` into `dir` (or where they already are) on a worker.
    ///
    /// A move closes the tabs of the files it takes, which is also where it asks permission: a tab
    /// with unsaved changes would go on showing text whose file is somewhere else now, so the
    /// whole run is refused before a byte is written. A copy touches no tab, since the file it
    /// reads stays exactly where it was.
    pub(crate) fn file_job(
        &mut self,
        job: Job,
        dir: Option<PathBuf>,
        paths: Vec<PathBuf>,
        clears_clip: bool,
    ) {
        if paths.is_empty() || self.file_ops.busy.is_some() {
            return;
        }
        let pairs = match dir.as_deref() {
            Some(d) => verilume::fsops::plan(&paths, d, job.action()),
            None => verilume::fsops::plan_dupes(&paths),
        };
        let pairs = match pairs {
            Ok(p) => p,
            Err(r) => {
                self.error = Some(refused_text(&r));
                return;
            }
        };
        let mut parents = dir.clone().into_iter().collect::<Vec<_>>();
        let mut closed: Vec<(u64, PathBuf)> = Vec::new();
        for p in &paths {
            if let Some(par) = p.parent() {
                if !parents.iter().any(|q| super::same_path(q, par)) {
                    parents.push(par.to_path_buf());
                }
            }
            if job == Job::Move {
                match self.tabs_under(p) {
                    Ok(t) => closed.extend(t),
                    Err(e) => {
                        self.error = Some(e);
                        return;
                    }
                }
            }
        }
        let tabs: Vec<PathBuf> = closed.iter().map(|(_, p)| p.clone()).collect();
        for (id, _) in &closed {
            self.close_tab(*id, true);
        }
        let action = job.action();
        let label = job.label().to_string();
        let id = self.spawn_task(label, move |progress, cancel| {
            let (done, failed) = match verilume::fsops::run(action, &pairs, progress, cancel) {
                Ok(d) => (d, None),
                Err(f) => {
                    let e = super::friendly_io(&f.cause, &f.item);
                    (f.done, Some((f.item, e)))
                }
            };
            super::tasks::TaskOutcome::FileJob(Box::new(FileJob {
                job,
                dir,
                parents,
                tabs,
                clears_clip,
                done,
                failed,
            }))
        });
        self.file_ops.busy = Some(id);
    }

    /// What a finished paste leaves in the window: the folders it changed read again, the tabs of
    /// the moved files opened where their files are, and a sentence saying how much happened.
    pub(crate) fn on_file_job(&mut self, j: FileJob) {
        self.file_ops.busy = None;
        self.move_expanded(&rename::Carried::new(&j.done.pairs));
        self.reopen_tabs(&j.tabs, &j.done.pairs);
        for p in &j.parents {
            self.reread(p);
        }
        // A cut that did not finish keeps its paths: the user can point the rest somewhere else.
        if j.clears_clip && j.failed.is_none() && !j.done.cancelled {
            self.file_ops.clip = None;
        }
        let folder = j.dir.as_deref().map(name_of).unwrap_or_default();
        if let Some((item, e)) = &j.failed {
            let name = name_of(item);
            let head = if j.job == Job::Move {
                trf("Could not move {name}", &[("name", &name)])
            } else {
                trf("Could not copy {name}", &[("name", &name)])
            };
            self.error = Some(format!("{head}: {e}"));
            return;
        }
        // One item is named, because the user clicked on that name; several are counted, because no
        // one of their names would say what happened.
        let n = j.done.pairs.len();
        let what = if n == 1 {
            name_of(&j.done.pairs[0].0)
        } else {
            trf("{n} files", &[("n", &n.to_string())])
        };
        let text = match (j.job, j.done.cancelled) {
            (Job::Move, false) => trf(
                "Moved {what} into “{folder}”.",
                &[("what", &what), ("folder", &folder)],
            ),
            (Job::Move, true) => trf("Cancelled; moved {what}.", &[("what", &what)]),
            (Job::Copy, false) => trf(
                "Copied {what} into “{folder}”.",
                &[("what", &what), ("folder", &folder)],
            ),
            (Job::Copy, true) => trf("Cancelled; copied {what}.", &[("what", &what)]),
            (Job::Dupe, false) => trf("Duplicated {what}.", &[("what", &what)]),
            (Job::Dupe, true) => trf("Cancelled; duplicated {what}.", &[("what", &what)]),
        };
        self.notify(text, None);
    }

    /// Keeps the tree open where it was open when a folder moved. Only folders answer here, and the
    /// rewrite is lexical: the old paths are gone by the time it runs, and a file's path holds no
    /// expanded folder anyway.
    ///
    /// The batch is indexed by the names it starts from, so a folder is asked about the moves that
    /// reach it rather than against every move of it: a side bar with two hundred folders open
    /// and a batch of twenty thousand names is forty thousand walks otherwise.
    pub(crate) fn move_expanded(&mut self, moved: &rename::Carried) {
        let going: Vec<(PathBuf, PathBuf)> = self
            .folder
            .expanded
            .iter()
            .filter(|p| moved.reaches(p))
            .map(|p| (p.clone(), moved.follow(p)))
            .collect();
        for (from, to) in going {
            self.folder.expanded.remove(&from);
            self.folder.expanded.insert(to);
        }
    }

    /// Opens the tabs a rename or a move closed, where their files are now. A file the run did not
    /// reach — a cancel, or a refusal partway through — is opened where it still is, so that no tab
    /// is lost to a job that only did half of what was asked.
    fn reopen_tabs(&mut self, tabs: &[PathBuf], moved: &[(PathBuf, PathBuf)]) {
        for p in tabs {
            let to = moved.iter().find(|(f, _)| under(p, f)).map(|(f, t)| {
                t.join(
                    p.strip_prefix(f)
                        .unwrap_or_else(|_| std::path::Path::new("")),
                )
            });
            self.open_path(to.unwrap_or_else(|| p.clone()));
        }
    }

    /// Asks before moving `path` to the trash.
    pub(crate) fn ask_trash(&mut self, path: PathBuf) {
        let name = path
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_else(|| display_path(&path));
        let message = if cfg!(windows) {
            trf(
                "Move “{name}” to the Recycle Bin? It can be restored from there.",
                &[("name", &name)],
            )
        } else {
            trf(
                "Move “{name}” to the Trash? It can be put back from there.",
                &[("name", &name)],
            )
        };
        self.confirm = Some(super::Confirm {
            title: trash_label().into(),
            message,
            action: super::ConfirmAction::Trash(path),
            checkbox: None,
        });
    }

    /// Moves `path` to the trash on a worker, its tabs closed first.
    pub(crate) fn trash_now(&mut self, path: PathBuf) {
        let tabs = match self.tabs_under(&path) {
            Ok(t) => t,
            Err(e) => {
                self.error = Some(e);
                return;
            }
        };
        for (id, _) in tabs {
            self.close_tab(id, true);
        }
        let (tx, waker) = (self.file_ops.tx.clone(), self.waker.clone());
        self.file_ops.trashing += 1;
        verilume::jobs::spawn("trash", move || {
            let r = super::shell::move_to_trash(&path);
            let _ = tx.send((path, r));
            waker();
        });
    }

    /// Takes finished moves to the trash; draws the name dialog.
    pub(super) fn file_ops_window(&mut self, ctx: &egui::Context) {
        while let Ok((path, r)) = self.file_ops.rx.try_recv() {
            self.file_ops.trashing = self.file_ops.trashing.saturating_sub(1);
            let name = path
                .file_name()
                .map(|n| n.to_string_lossy().into_owned())
                .unwrap_or_default();
            match r {
                Ok(()) => {
                    let text = if cfg!(windows) {
                        trf("Moved {name} to the Recycle Bin.", &[("name", &name)])
                    } else {
                        trf("Moved {name} to the Trash.", &[("name", &name)])
                    };
                    self.notify(text, None);
                    self.folder.expanded.retain(|p| !under(p, &path));
                    if let Some(parent) = path.parent() {
                        self.reread(parent);
                    }
                }
                Err(e) => {
                    self.error = Some(format!(
                        "{}: {e}",
                        trf("Could not move {name}", &[("name", &name)])
                    ))
                }
            }
        }
        let Some(d) = &mut self.file_ops.dialog else {
            return;
        };
        let title = match d.kind {
            NameKind::NewFile => tr("New file"),
            NameKind::NewFolder => tr("New folder"),
            NameKind::Rename => tr("Rename"),
        };
        let (mut ok, mut cancel) = (false, false);
        egui::Modal::new(egui::Id::new("name-dialog")).show(ctx, |ui| {
            ui.set_width(380.0);
            ui.heading(title);
            ui.weak(display_path(if d.kind == NameKind::Rename {
                d.base.parent().unwrap_or(&d.base)
            } else {
                &d.base
            }));
            let r = ui.add(
                egui::TextEdit::singleline(&mut d.name)
                    .hint_text(tr("Name"))
                    .desired_width(f32::INFINITY),
            );
            if d.focus {
                r.request_focus();
                // A rename selects the name without its extension.
                if d.kind == NameKind::Rename {
                    let stem = d.name.rfind('.').filter(|&i| i > 0).unwrap_or(d.name.len());
                    let mut state = egui::TextEdit::load_state(ui.ctx(), r.id).unwrap_or_default();
                    state
                        .cursor
                        .set_char_range(Some(egui::text::CCursorRange::two(
                            egui::text::CCursor::new(0),
                            egui::text::CCursor::new(d.name[..stem].chars().count()),
                        )));
                    state.store(ui.ctx(), r.id);
                }
                d.focus = false;
            }
            if r.changed() {
                d.error = None;
            }
            if let Some(e) = &d.error {
                ui.colored_label(ui.visuals().error_fg_color, e);
            }
            ui.add_space(4.0);
            ui.horizontal(|ui| {
                let label = if d.kind == NameKind::Rename {
                    tr("Rename")
                } else {
                    tr("Create")
                };
                ok = ui.button(label).clicked() || ui.input(|i| i.key_pressed(Key::Enter));
                cancel =
                    ui.button(tr("Cancel")).clicked() || ui.input(|i| i.key_pressed(Key::Escape));
            });
        });
        if cancel {
            self.file_ops.dialog = None;
        } else if ok {
            match self.apply_name() {
                Ok(()) => self.file_ops.dialog = None,
                Err(e) => {
                    if let Some(d) = &mut self.file_ops.dialog {
                        d.error = Some(e);
                    }
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_that_cannot_be_files() {
        assert_eq!(bad_name("  "), Some("Type a name."));
        assert!(bad_name("a/b").is_some() && bad_name("..").is_some());
        assert_eq!(bad_name("notes.txt"), None);
        assert_eq!(bad_name("a:b").is_some(), cfg!(windows));
    }

    #[test]
    fn moves_a_file_to_the_trash() {
        // Only where a trash surely exists: on a desktop, not on a CI runner without one.
        if std::env::var_os("BIGTEXT_TRASH_TEST").is_none() {
            return;
        }
        let dir = tempfile::tempdir().unwrap();
        let f = dir.path().join("gone.txt");
        std::fs::write(&f, "x").unwrap();
        super::super::shell::move_to_trash(&f).unwrap();
        assert!(!f.exists());
    }
}
