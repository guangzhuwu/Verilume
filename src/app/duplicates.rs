//! File → Find duplicate files…: one folder and the names inside it that hold the same bytes. The
//! engine ([`verilume::duplicates`]) walks the folder and answers which names are copies, what they
//! weigh and what they are worth; this window shows that answer, opens a pair of the names in the
//! file comparison, puts the digest on the clipboard, and asks before it moves anything to the trash.
//!
//! Nothing here writes over a file. The one action that changes the disk is the trash, which goes
//! through the same question the side bar asks and can be undone from where the file lands.

use std::path::{Path, PathBuf};

use egui::text::{LayoutJob, TextFormat};
use egui::{Color32, FontId, TextEdit};

use verilume::duplicates::{self, Group, Opts, Report};
use verilume::file::display_path;
use verilume::find_files;
use verilume::jobs::human_bytes;

use super::filter_panel::fmt_count;
use super::i18n::{tr, trf};
use super::tasks::TaskOutcome;
use super::{shell, VerilumeApp};

/// Groups the list shows, and names of one group. A folder can hold tens of thousands of both, and
/// the window is for the top of that pile: the copies that waste the most.
const SHOWN: usize = 300;
const SHOWN_NAMES: usize = 200;

/// The answer of a run, kept with the folder it was about: a name is only a place in a folder, and
/// the window has to know which folder to add it back to.
pub struct Done {
    pub dir: PathBuf,
    pub rep: Report,
    /// Which run produced this answer, so an answer for a scope already replaced is dropped.
    token: u64,
}

/// What a row asks for.
enum Act {
    /// Open one file as a tab.
    Open(PathBuf),
    /// Open two of a group's names in the side-by-side comparison.
    Both(PathBuf, PathBuf),
    Reveal(PathBuf),
    Trash(PathBuf),
}

#[derive(Default)]
pub struct DupesUi {
    pub open: bool,
    pub dir: String,
    /// Masks a file's name must fit. Empty means every name.
    pub names: String,
    /// Smallest file to ask about, written the way the command line writes it: `4k`, `1 MB`.
    pub min: String,
    /// Walk into `.git` and the rest.
    pub hidden: bool,
    /// Files chosen outside this window, which become the whole scope of the next run. The
    /// workspace plan hands a selection here, so the comparison covers exactly the rows the
    /// preview listed rather than walking their folder again.
    pub only: Vec<PathBuf>,
    pub task: Option<u64>,
    pub busy: bool,
    pub note: String,
    pub done: Option<Done>,
    pub(crate) focus: bool,
    /// Bumped whenever the scope changes or a new run starts, so a late answer for an old scope
    /// cannot replace the list that is on screen now.
    generation: u64,
}

impl VerilumeApp {
    pub(crate) fn open_duplicates(&mut self) {
        if !self.dupes.only.is_empty() {
            self.drop_duplicate_choice();
        }
        self.dupes.open = true;
        self.dupes.focus = true;
        if self.dupes.dir.is_empty() {
            self.dupes.dir = self
                .folder
                .root
                .as_deref()
                .or(self
                    .docs
                    .get(self.active)
                    .and_then(|d| d.unpacked_from.as_deref().or(d.path.as_deref()))
                    .and_then(Path::parent))
                .map(display_path)
                .unwrap_or_default();
        }
    }

    /// Opens the duplicate window on the files a workspace plan listed, with their folder as the
    /// display root. Nothing is compared yet: Find in the window asks for that, and the list stays
    /// the answer.
    pub(crate) fn open_duplicates_for(&mut self, paths: Vec<PathBuf>) {
        self.forget_dupes_run();
        let dir = self
            .ws_win
            .root
            .clone()
            .or_else(|| {
                paths
                    .first()
                    .and_then(|p| p.parent().map(Path::to_path_buf))
            })
            .unwrap_or_default();
        self.dupes.dir = display_path(&dir);
        self.dupes.only = paths;
        self.dupes.done = None;
        self.dupes.note.clear();
        self.dupes.open = true;
        self.dupes.focus = true;
    }

    /// Gives up the files handed over from outside and the answer taken from them. The next Find
    /// searches the folder field instead.
    pub(crate) fn drop_duplicate_choice(&mut self) {
        self.forget_dupes_run();
        self.dupes.only.clear();
        self.dupes.done = None;
        self.dupes.note.clear();
    }

    /// Stops waiting on a run whose scope is being replaced. The worker is cancelled and its answer
    /// is ignored by generation, so a late result cannot land under the new scope.
    fn forget_dupes_run(&mut self) {
        if let Some(id) = self.dupes.task.take() {
            if let Some(t) = self.tasks.iter().find(|t| t.id == id) {
                t.cancel.cancel();
            }
        }
        self.dupes.busy = false;
        self.dupes.generation = self.dupes.generation.wrapping_add(1);
    }

    /// Walks the folder on a worker. A file is read once its size has repeated and its front page has
    /// agreed, so the run costs the copies rather than the folder.
    pub(crate) fn start_duplicates(&mut self) {
        if self.dupes.busy {
            return;
        }
        let only = self.dupes.only.clone();
        let dir = if only.is_empty() {
            let dir = PathBuf::from(self.dupes.dir.trim());
            if dir.as_os_str().is_empty() {
                self.error = Some(tr("Name a folder first.").into());
                return;
            }
            if !dir.is_dir() {
                self.error = Some(trf(
                    "“{dir}” is not a folder.",
                    &[("dir", &display_path(&dir))],
                ));
                return;
            }
            dir
        } else {
            let field = PathBuf::from(self.dupes.dir.trim());
            if field.is_dir() {
                field
            } else {
                self.ws_win
                    .root
                    .clone()
                    .or_else(|| only.first().and_then(|p| p.parent().map(Path::to_path_buf)))
                    .unwrap_or_default()
            }
        };
        let min_size = match self.dupes.min.trim() {
            "" => 1,
            t => {
                let Some(n) = verilume::headless::parse_size(t) else {
                    self.error = Some(trf(
                        "“{size}” is not a size. Try 4 KB or 10 MB.",
                        &[("size", t)],
                    ));
                    return;
                };
                n
            }
        };
        let opts = Opts {
            min_size,
            hidden: self.dupes.hidden,
            patterns: find_files::patterns(&self.dupes.names),
        };
        // The old list speaks of another folder.
        self.dupes.done = None;
        self.dupes.note = String::new();
        self.dupes.busy = true;
        self.dupes.generation = self.dupes.generation.wrapping_add(1);
        let token = self.dupes.generation;
        let ask = dir.clone();
        let list = only;
        self.dupes.task = Some(self.spawn_task(
            tr("Find duplicate files").into(),
            move |progress, cancel| {
                let found = if list.is_empty() {
                    duplicates::find(&ask, &opts, cancel, Some(progress))
                } else {
                    duplicates::find_list(&ask, &list, &opts, cancel, Some(progress))
                };
                match found {
                    Ok(rep) => TaskOutcome::Dupes(Box::new(Done {
                        dir: ask.clone(),
                        rep,
                        token,
                    })),
                    Err(e) => TaskOutcome::Failed(super::friendly_io(&e, &ask)),
                }
            },
        ));
    }

    pub(crate) fn on_dupes_done(&mut self, d: Done) {
        if d.token != self.dupes.generation {
            return;
        }
        self.dupes.busy = false;
        self.dupes.task = None;
        let r = &d.rep;
        let mut note = if r.groups.is_empty() {
            trf(
                "Nothing here is a copy of anything else: {n} files were looked at.",
                &[("n", &fmt_count(r.files))],
            )
        } else {
            String::new()
        };
        if r.cancelled {
            add(
                &mut note,
                &trf(
                    "Stopped while it walked: the list holds the {n} groups it had found by then.",
                    &[("n", &fmt_count(r.groups.len() as u64))],
                ),
            );
        } else if r.capped {
            add(
                &mut note,
                &trf(
                    "The folder holds more copies than this lists: it stopped at {n} groups.",
                    &[("n", &fmt_count(r.groups.len() as u64))],
                ),
            );
        }
        if r.too_deep > 0 {
            add(
                &mut note,
                &trf(
                    "{n} folders are deeper than the walk goes and stay uncounted.",
                    &[("n", &fmt_count(r.too_deep))],
                ),
            );
        }
        self.dupes.note = note;
        let said = !self.dupes.note.is_empty();
        self.dupes.done = Some(d);
        if said {
            let note = self.dupes.note.clone();
            self.notify(note, None);
        }
    }

    pub(super) fn duplicates_window(&mut self, ctx: &egui::Context) {
        if !self.dupes.open {
            return;
        }
        let mut open = true;
        let mut run = false;
        let mut stop = false;
        let mut browse = false;
        let mut drop_only = false;
        let scoped = !self.dupes.only.is_empty();
        let chosen = self.dupes.only.len();
        let font = FontId::monospace(self.settings.font_size.min(14.0));
        // Whether there is a list to copy, which is all the frame needs: the text itself is built when
        // the button is pressed, because tens of thousands of names are not worth a line each frame.
        let has_list = self
            .dupes
            .done
            .as_ref()
            .is_some_and(|d| !d.rep.groups.is_empty());
        egui::Window::new(tr("Find duplicate files"))
            .id(egui::Id::new("duplicates-window"))
            .open(&mut open)
            .default_size([760.0, 520.0])
            .show(ctx, |ui| {
                egui::Grid::new("duplicates")
                    .num_columns(3)
                    .spacing([8.0, 6.0])
                    .show(ui, |ui| {
                        ui.label(tr("Folder"));
                        let r = ui.add_enabled(
                            !scoped,
                            TextEdit::singleline(&mut self.dupes.dir)
                                .desired_width(470.0)
                                .hint_text(tr("a folder")),
                        );
                        if self.dupes.focus && !scoped {
                            r.request_focus();
                            self.dupes.focus = false;
                        }
                        if !scoped
                            && r.lost_focus()
                            && ui.input(|x| x.key_pressed(egui::Key::Enter))
                        {
                            run = true;
                        }
                        if ui
                            .add_enabled(!scoped, egui::Button::new(tr("Browse…")))
                            .clicked()
                        {
                            browse = true;
                        }
                        ui.end_row();
                        ui.label(tr("File names"));
                        ui.add_enabled(
                            !scoped,
                            TextEdit::singleline(&mut self.dupes.names)
                                .desired_width(470.0)
                                .hint_text(tr("*.log *.txt (empty: all files)")),
                        );
                        ui.end_row();
                        ui.label(tr("Smallest file"));
                        let smallest = ui.add(
                            TextEdit::singleline(&mut self.dupes.min)
                                .desired_width(120.0)
                                .hint_text(tr("1 MB (empty: every file)")),
                        );
                        if self.dupes.focus && scoped {
                            smallest.request_focus();
                            self.dupes.focus = false;
                        }
                        smallest.on_hover_text(tr(
                            "Files smaller than this are left out of the answer. A folder is full of empty and one-line files that are copies of nothing anyone cares about.",
                        ));
                        ui.end_row();
                        ui.label("");
                        ui.add_enabled(
                            !scoped,
                            egui::Checkbox::new(&mut self.dupes.hidden, tr("Include hidden names")),
                        )
                        .on_hover_text(tr(
                            "Look inside .git and at names beginning with a dot, which are left \
                             out by default.",
                        ));
                        ui.end_row();
                    });
                ui.add_space(4.0);
                if scoped {
                    ui.horizontal(|ui| {
                        ui.weak(trf(
                            "Only the {n} files chosen in the workspace window are compared.",
                            &[("n", &fmt_count(chosen as u64))],
                        ));
                        if ui
                            .add_enabled(
                                !self.dupes.busy,
                                egui::Button::new(tr("Compare a folder instead")),
                            )
                            .clicked()
                        {
                            drop_only = true;
                        }
                    });
                }
                ui.horizontal(|ui| {
                    let idle = !self.dupes.busy;
                    let ready = !self.dupes.only.is_empty()
                        || !self.dupes.dir.trim().is_empty();
                    if ui
                        .add_enabled(idle && ready, egui::Button::new(tr("Find")))
                        .clicked()
                    {
                        run = true;
                    }
                    if self.dupes.busy {
                        if ui.button(tr("Cancel")).clicked() {
                            stop = true;
                        }
                        ui.spinner();
                    }
                    if has_list
                        && ui
                            .add_enabled(idle, egui::Button::new(tr("Copy the list")))
                            .on_hover_text(tr(
                                "The digest, the size and the whole path of every name, one line each",
                            ))
                            .clicked()
                    {
                        if let Some(text) = self.copy_all() {
                            ui.ctx().copy_text(text);
                        }
                    }
                });
                if !self.dupes.note.is_empty() {
                    ui.weak(&self.dupes.note);
                }
                ui.separator();
                egui::ScrollArea::vertical()
                    .auto_shrink([false, false])
                    .show(ui, |ui| {
                        self.duplicates_list(ui, &font);
                    });
            });
        if drop_only {
            self.drop_duplicate_choice();
        }
        if browse {
            let mut dlg = crate::app::native_dialog::file().set_title(tr("Folder"));
            if !self.dupes.dir.is_empty() {
                dlg = dlg.set_directory(&self.dupes.dir);
            }
            if let Some(d) = dlg.pick_folder() {
                self.dupes.dir = display_path(&d);
            }
        }
        if run {
            self.start_duplicates();
        }
        if stop {
            if let Some(id) = self.dupes.task {
                if let Some(t) = self.tasks.iter().find(|t| t.id == id) {
                    t.cancel.cancel();
                }
            }
        }
        if !open || ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
            self.dupes.open = false;
        }
    }

    /// The whole answer as text, for a script or a note: one line per name, groups in the order the
    /// list shows them. `None` when there is nothing to copy yet.
    pub(crate) fn copy_all(&self) -> Option<String> {
        let d = self.dupes.done.as_ref()?;
        if d.rep.groups.is_empty() {
            return None;
        }
        let mut out = String::new();
        for g in d.rep.groups.iter().take(SHOWN) {
            for f in &g.files {
                out.push_str(&format!(
                    "{} {}  {}\n",
                    g.hash,
                    human_bytes(g.size),
                    display_path(&d.dir.join(&f.rel))
                ));
            }
        }
        Some(out)
    }

    /// The counts of an answer and then the groups, the ones that waste most first.
    fn duplicates_list(&mut self, ui: &mut egui::Ui, font: &FontId) {
        let scoped = !self.dupes.only.is_empty();
        let Some(done) = &self.dupes.done else {
            ui.weak(tr(if scoped {
                "Press Find. Nothing is written: the list is the answer."
            } else {
                "Name a folder and press Find. Nothing is written: the list is the answer."
            }));
            return;
        };
        let r = &done.rep;
        if r.groups.is_empty() {
            return;
        }
        ui.strong(trf(
            "{groups} groups hold {names} names that could go, worth {size}.",
            &[
                ("groups", &fmt_count(r.groups.len() as u64)),
                ("names", &fmt_count(r.dupes)),
                ("size", &human_bytes(r.wasted)),
            ],
        ));
        if scoped {
            ui.weak(trf(
                "{files} files chosen, {bytes} of them; {read} of them read, {cost} of bytes.",
                &[
                    ("files", &fmt_count(r.files)),
                    ("bytes", &human_bytes(r.bytes)),
                    ("read", &fmt_count(r.hashed)),
                    ("cost", &human_bytes(r.read_bytes)),
                ],
            ));
        } else {
            ui.weak(trf(
                "{files} files in the folder, {bytes} of them; {read} of them read, {cost} of \
                 bytes.",
                &[
                    ("files", &fmt_count(r.files)),
                    ("bytes", &human_bytes(r.bytes)),
                    ("read", &fmt_count(r.hashed)),
                    ("cost", &human_bytes(r.read_bytes)),
                ],
            ));
        }
        if r.groups.len() > SHOWN {
            ui.weak(trf(
                "The list shows the {n} groups that waste most of the {total}.",
                &[
                    ("n", &fmt_count(SHOWN as u64)),
                    ("total", &fmt_count(r.groups.len() as u64)),
                ],
            ));
        }
        ui.separator();
        let (dir, busy) = (done.dir.clone(), self.dupes.busy);
        let mut act: Option<Act> = None;
        for (i, g) in r.groups.iter().enumerate().take(SHOWN) {
            egui::CollapsingHeader::new(group_head(g, font, ui.visuals()))
                .id_salt(("dupe-group", i))
                .default_open(i < 3)
                .show(ui, |ui| {
                    group_names(ui, g, &dir, font, busy, &mut act);
                });
        }
        if !r.errors.is_empty() {
            let n = r.errors.len();
            ui.collapsing(format!("{} ({n})", tr("Could not be read")), |ui| {
                for (rel, why) in r.errors.iter().take(400) {
                    ui.horizontal(|ui| {
                        ui.label(trf("{name}:", &[("name", rel.to_string_lossy().as_ref())]));
                        ui.weak(why.clone());
                    });
                }
            });
        }
        match act {
            Some(Act::Open(p)) => self.open_path(p),
            Some(Act::Both(x, y)) => self.open_pair(&x, &y),
            Some(Act::Reveal(p)) => self.shell_file(&p, shell::ShellAction::Reveal),
            Some(Act::Trash(p)) => self.ask_trash(vec![p]),
            None => {}
        }
    }
}

/// A run has a few things to say, so each of them adds a sentence to the note.
fn add(note: &mut String, said: &str) {
    if !note.is_empty() {
        note.push(' ');
    }
    note.push_str(said);
}

/// One group's line: what it weighs, how many names hold it, what giving the rest up frees, and the
/// digest that says what the bytes are.
fn group_head(g: &Group, font: &FontId, v: &egui::Visuals) -> LayoutJob {
    let mut job = LayoutJob::default();
    let mut text = |s: String, color: Color32| {
        job.append(
            &s,
            0.0,
            TextFormat {
                font_id: font.clone(),
                color,
                ..Default::default()
            },
        );
    };
    text(human_bytes(g.size), v.strong_text_color());
    text(
        format!(
            "  {} {}",
            fmt_count(g.files.len() as u64),
            tr(if g.unique() == 1 {
                "names of one file"
            } else {
                "names of the same bytes"
            })
        ),
        v.text_color(),
    );
    let wasted = g.wasted();
    text(
        if wasted == 0 {
            format!("  {}", tr("nothing to gain"))
        } else {
            format!(
                "  {}",
                trf("frees {size}", &[("size", &human_bytes(wasted))])
            )
        },
        if wasted == 0 {
            v.weak_text_color()
        } else {
            v.text_color()
        },
    );
    text(
        format!("  {}", g.hash.chars().take(12).collect::<String>()),
        v.weak_text_color(),
    );
    job
}

/// The names of one group, the first of them the one the list keeps.
fn group_names(
    ui: &mut egui::Ui,
    g: &Group,
    dir: &Path,
    font: &FontId,
    busy: bool,
    act: &mut Option<Act>,
) {
    let first = dir.join(&g.files[0].rel);
    for (n, f) in g.files.iter().enumerate().take(SHOWN_NAMES) {
        let path = dir.join(&f.rel);
        ui.horizontal(|ui| {
            let name = ui
                .add(
                    egui::Label::new(name_job(&f.rel, font, ui.visuals(), n == 0))
                        .sense(egui::Sense::click()),
                )
                .on_hover_text(trf(
                    "{path} — {size}. The first name of a group is the one this list keeps.",
                    &[
                        ("path", &display_path(&path)),
                        ("size", &human_bytes(f.size)),
                    ],
                ));
            if name.clicked() {
                *act = Some(Act::Open(path.clone()));
            }
            if n > 0
                && ui
                    .small_button(tr("Compare with the first"))
                    .on_hover_text(tr(
                        "Open these two files side by side with the differences marked",
                    ))
                    .clicked()
            {
                *act = Some(Act::Both(first.clone(), path.clone()));
            }
            if busy {
                return;
            }
            if ui
                .small_button(tr("Show in folder"))
                .on_hover_text(display_path(&path))
                .clicked()
            {
                *act = Some(Act::Reveal(path.clone()));
            }
            if ui
                .small_button(super::file_ops::trash_label())
                .on_hover_text(if n == 0 {
                    tr("This name is the one the list would keep, so the group would lose its bytes")
                } else {
                    tr("Move this copy away; the folder keeps the bytes under the other names")
                })
                .clicked()
            {
                *act = Some(Act::Trash(path));
            }
        });
    }
    if g.files.len() > SHOWN_NAMES {
        ui.weak(trf(
            "{n} more names of the same bytes are not listed here",
            &[("n", &fmt_count((g.files.len() - SHOWN_NAMES) as u64))],
        ));
    }
}

/// One name: its folders weak so the name itself is what the eye stops on, and a mark on the name the
/// sweep would leave in place.
fn name_job(rel: &Path, font: &FontId, v: &egui::Visuals, kept: bool) -> LayoutJob {
    let mut job = LayoutJob::default();
    let rel = rel.to_string_lossy().into_owned();
    let (dir, name) = match rel.rfind('/') {
        Some(i) => (rel[..i + 1].to_string(), rel[i + 1..].to_string()),
        None => (String::new(), rel),
    };
    let fmt = |color: Color32| TextFormat {
        font_id: font.clone(),
        color,
        ..Default::default()
    };
    job.append(&dir, 0.0, fmt(v.weak_text_color()));
    job.append(
        &name,
        0.0,
        fmt(if kept {
            v.strong_text_color()
        } else {
            v.text_color()
        }),
    );
    if kept {
        job.append(&format!("  {}", tr("kept")), 0.0, fmt(v.weak_text_color()));
    }
    job
}
