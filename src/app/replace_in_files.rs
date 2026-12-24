//! Search → Replace in files…: count the matches of the search text in every file of a folder whose
//! name fits, show the files that hold them, and replace in the ones that are still checked. The
//! list comes before the write on purpose: a sweep of a folder is the one edit in Verilume that can
//! spread a mistake into a thousand files, and the count is what a person agrees to.

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};

use egui::text::{LayoutJob, TextFormat};
use egui::{Color32, FontId, RichText, TextEdit};

use verilume::encoding::Codec;
use verilume::find_files;
use verilume::jobs::human_bytes;
use verilume::replace::Template;
use verilume::replace_files::{self, Pass, Scan};
use verilume::search::{Matcher, Query};

use super::filter_panel::fmt_count;
use super::i18n::{tr, trf};
use super::tasks::TaskOutcome;
use super::{same_path, VerilumeApp};

/// What a count covered, so the list and the answer can name it. A folder walk and a list handed
/// over from the workspace window answer to different sentences, and a count that says "of
/// /some/folder" for files it never walked is the difference between a preview and a false promise:
/// this one is followed by a write.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Scope {
    Folder,
    Chosen,
}

/// What the counting found, kept until the sweep runs or a new count replaces it.
pub struct Plan {
    /// The folder the list was cut from, so editing the field cannot move the list under the sweep.
    /// For [`Scope::Chosen`] it is the folder the names are shown against, not a folder that was
    /// walked: the sweep writes the list, and a list may reach outside the folder it came from.
    pub dir: PathBuf,
    /// Which scope produced this list, so the sweep's answer is described by the run that made it.
    pub scope: Scope,
    /// The search the counting used. The sweep writes with this one rather than with whatever the
    /// field says now: the list on screen is what the person agreed to.
    pub query: Query,
    pub scan: Scan,
    /// Rows taken out of the sweep by hand.
    pub off: HashSet<usize>,
    /// Rows the sweep may not touch: their file is open here with changes that were never saved.
    pub locked: HashSet<usize>,
}

/// The answer a preview run brings back.
pub struct Found {
    pub dir: PathBuf,
    pub scope: Scope,
    pub query: Query,
    /// The count, or the sentence saying why there is none.
    pub scan: Result<Scan, String>,
    /// Files whose tab holds unsaved changes: reading them from disk would answer for text nobody
    /// has seen, so their rows come back locked.
    pub dirty: Vec<PathBuf>,
}

/// The answer a sweep run brings back. A run that was stopped in the middle brings this too: the
/// files it finished stay finished, and the window has to say which ones those were.
pub struct Swept {
    pub dir: PathBuf,
    pub out: replace_files::Written,
    /// Files that held matches but were not in the list the sweep was given.
    pub skipped: usize,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Busy {
    #[default]
    Idle,
    Preview,
    Sweep,
}

pub struct ReplaceUi {
    pub open: bool,
    pub dir: String,
    pub names: String,
    /// Names to keep out of the sweep. A folder has no Undo, so the rule that keeps a vendor tree away
    /// from a thousand writes belongs next to the rule that picks the files to write.
    pub except: String,
    pub recursive: bool,
    /// Files chosen outside this window, by name, which become the whole scope of the next count.
    /// The workspace plan hands the batch over here, because a sweep is the one edit in Verilume
    /// that cannot be undone in bulk and a person has to see the list before a byte changes. The
    /// list outlives one count, so several patterns can be tried over it, and the dialog names it
    /// until it is dropped or replaced by the sweep of a folder.
    pub only: Vec<PathBuf>,
    /// Put the old text of each written file in `<file>.bak` beside it. On: a folder has no Undo, and
    /// a copy that is not wanted is worth less than one that was.
    pub backup: bool,
    pub plan: Option<Plan>,
    pub result: Option<Swept>,
    /// The run in flight, so the window knows that the answer it is waiting on is its own.
    pub task: Option<u64>,
    pub busy: Busy,
    /// What the last run said, shown under the buttons.
    pub note: String,
    /// Ask that the Find field be focused when the window opens, so a plan that reached from the
    /// workspace window can be typed in without a click first.
    pub(crate) focus: bool,
}

impl Default for ReplaceUi {
    fn default() -> Self {
        ReplaceUi {
            open: false,
            dir: String::new(),
            names: "*.log *.txt".into(),
            except: String::new(),
            recursive: true,
            only: Vec::new(),
            backup: true,
            plan: None,
            result: None,
            task: None,
            busy: Busy::Idle,
            note: String::new(),
            focus: false,
        }
    }
}

/// Why a file was left as it was, in the few words a summary line has room for.
fn pass_label(why: &Pass) -> &'static str {
    match why {
        Pass::Binary => "not text",
        Pass::Packed => "an archive",
        Pass::ReadOnly => "read-only",
        Pass::Pattern(_) => "the pattern did not fit",
        Pass::Io(_) => "could not be read",
        Pass::Changed(_) => "changed on disk",
        Pass::Cancelled => "stopped",
    }
}

/// The fullest sentence a passed file carries: an engine message is worth more than the kind.
fn pass_detail(why: &Pass, path: &Path) -> String {
    let file = verilume::file::display_path(path);
    match why {
        Pass::Io(e) | Pass::Pattern(e) => e.clone(),
        Pass::Changed(stale) => super::ops::stale_words(*stale, &file),
        _ => file,
    }
}

/// `2 not text, 1 read-only`, in the order the files were met.
fn pass_words(passed: &[(PathBuf, Pass)]) -> String {
    let mut order: Vec<&'static str> = Vec::new();
    let mut n: HashMap<&'static str, usize> = HashMap::new();
    for (_, why) in passed {
        let label = pass_label(why);
        *n.entry(label).or_default() += 1;
        if !order.contains(&label) {
            order.push(label);
        }
    }
    order
        .iter()
        .map(|l| format!("{} {}", n[l], tr(l)))
        .collect::<Vec<_>>()
        .join(", ")
}

impl VerilumeApp {
    pub(crate) fn open_replace_in_files(&mut self) {
        self.repl.open = true;
        self.repl.focus = true;
        if self.repl.dir.is_empty() {
            self.repl.dir = self
                .folder
                .root
                .as_deref()
                .map(verilume::file::display_path)
                .unwrap_or_default();
        }
        if self.repl.dir.is_empty() {
            if let Some(dir) = self
                .docs
                .get(self.active)
                .and_then(|d| d.unpacked_from.as_deref().or(d.path.as_deref()))
                .and_then(Path::parent)
            {
                self.repl.dir = verilume::file::display_path(dir);
            }
        }
    }

    /// Gives up the files handed over from outside, and the count taken from them goes with them.
    /// The sweep writes the rows of the count it was given, so keeping a count whose choice was
    /// dropped would offer to rewrite files nobody is asking about any more.
    pub(crate) fn drop_replace_choice(&mut self) {
        self.repl.only.clear();
        self.repl.plan = None;
        self.repl.note = String::new();
    }

    /// Counts the matches in the folder on a worker. Nothing is written: the list is the question.
    pub(crate) fn start_replace_preview(&mut self) {
        if self.repl.busy != Busy::Idle {
            return;
        }
        let query = self.search.query.clone();
        if query.pattern.is_empty() {
            return;
        }
        if let Err(e) = Matcher::new(&query, Codec::utf8()) {
            self.error = Some(e);
            return;
        }
        let only = self.repl.only.clone();
        let scope = if only.is_empty() {
            Scope::Folder
        } else {
            Scope::Chosen
        };
        let field = PathBuf::from(self.repl.dir.trim());
        if scope == Scope::Folder && !field.is_dir() {
            self.error = Some(trf("“{dir}” is not a folder.", &[("dir", &self.repl.dir)]));
            return;
        }
        // The folder a chosen list is shown against is the one the names came from, not one that
        // was walked. A list can hold a file from elsewhere, and its row says so by not shortening.
        let dir = match scope {
            Scope::Chosen => self
                .ws_win
                .root
                .clone()
                .or_else(|| only.first().and_then(|p| p.parent().map(Path::to_path_buf)))
                .unwrap_or_default(),
            Scope::Folder => field,
        };
        // A tab with unsaved edits is the one file whose text on disk is not the text in use: the
        // sweep would write under it, and its own Save would write over the sweep.
        let dirty: Vec<PathBuf> = self
            .docs
            .iter()
            .filter(|d| d.is_modified())
            .filter_map(|d| d.path.clone())
            .collect();
        self.search.remember();
        let names = find_files::patterns(&self.repl.names);
        let except = find_files::patterns(&self.repl.except);
        let recursive = self.repl.recursive;
        // The old list speaks of another search or another folder.
        self.repl.plan = None;
        self.repl.result = None;
        self.repl.note = String::new();
        self.repl.busy = Busy::Preview;
        let (walk, ask) = (dir.clone(), query.clone());
        self.repl.task = Some(self.spawn_task(
            tr("Replace in files").into(),
            move |progress, cancel| {
                let scan = match scope {
                    Scope::Chosen => Ok(replace_files::scan_list(
                        &only,
                        &ask,
                        cancel,
                        Some(progress),
                    )),
                    Scope::Folder => replace_files::scan(
                        &walk,
                        &ask,
                        &names,
                        &except,
                        recursive,
                        cancel,
                        Some(progress),
                    )
                    .map_err(|e| super::friendly_io(&e, &walk)),
                };
                TaskOutcome::SweepFound(Box::new(Found {
                    dir,
                    scope,
                    query,
                    scan,
                    dirty,
                }))
            },
        ));
    }

    /// Replaces in every counted file that is still checked, on a worker, one file at a time.
    pub(crate) fn start_replace_sweep(&mut self) {
        if self.repl.busy != Busy::Idle {
            return;
        }
        let Some(plan) = &self.repl.plan else {
            return;
        };
        let paths: Vec<PathBuf> = plan
            .scan
            .tallies
            .iter()
            .enumerate()
            .filter(|(i, _)| !plan.off.contains(i) && !plan.locked.contains(i))
            .map(|(_, t)| t.path.clone())
            .collect();
        if paths.is_empty() {
            return;
        }
        let skipped = plan.scan.tallies.len() - paths.len();
        let query = plan.query.clone();
        let tpl = Template::new(&self.search.replace_with, query.regex);
        let (backup, dir) = (self.repl.backup, plan.dir.clone());
        self.repl.busy = Busy::Sweep;
        self.repl.note = String::new();
        self.repl.task = Some(self.spawn_task(
            tr("Replace in files").into(),
            move |progress, cancel| {
                let out = replace_files::replace_paths(
                    &paths,
                    &query,
                    &tpl,
                    backup,
                    false,
                    cancel,
                    Some(progress),
                );
                TaskOutcome::SweepWritten(Box::new(Swept { dir, out, skipped }))
            },
        ));
    }

    pub(crate) fn on_sweep_found(&mut self, f: Found) {
        self.repl.busy = Busy::Idle;
        self.repl.task = None;
        let kept = match f.scope {
            // The window moved on while the count ran: the answer is about a folder, or a list,
            // that nobody is asking about any more.
            Scope::Folder => !self.repl.dir.trim().is_empty(),
            Scope::Chosen => !self.repl.only.is_empty(),
        };
        if !kept {
            return;
        }
        let scan = match f.scan {
            Ok(s) => s,
            Err(e) => {
                self.error = Some(e);
                return;
            }
        };
        let locked: HashSet<usize> = scan
            .tallies
            .iter()
            .enumerate()
            .filter(|(_, t)| {
                f.dirty
                    .iter()
                    .any(|p| p == &t.path || same_path(p, &t.path))
            })
            .map(|(i, _)| i)
            .collect();
        self.repl.note = if scan.cancelled {
            trf(
                "Counting stopped after {done} files: the list holds what was found by then.",
                &[("done", &fmt_count(scan.read as u64))],
            )
        } else if scan.capped {
            trf(
                "The folder holds more files than this counts: {done} were looked at.",
                &[("done", &fmt_count(scan.read as u64))],
            )
        } else {
            String::new()
        };
        self.repl.plan = Some(Plan {
            dir: f.dir,
            scope: f.scope,
            query: f.query,
            scan,
            off: HashSet::new(),
            locked,
        });
    }

    pub(crate) fn on_sweep_written(&mut self, s: Swept) {
        self.repl.busy = Busy::Idle;
        self.repl.task = None;
        let n = s.out.changes.len();
        let matches = s.out.replacements;
        let files = fmt_count(n as u64);
        self.repl.note = if s.out.cancelled {
            trf(
                "Stopped after {n} matches in {files} files.",
                &[("n", &fmt_count(matches)), ("files", &files)],
            )
        } else if matches == 0 {
            tr("Nothing was replaced: every file was left as it was.").into()
        } else {
            trf(
                "Replaced {n} matches in {files} files ({size}).",
                &[
                    ("n", &fmt_count(matches)),
                    ("files", &files),
                    ("size", &human_bytes(s.out.bytes)),
                ],
            )
        };
        if s.skipped > 0 {
            self.repl.note.push(' ');
            self.repl.note.push_str(&trf(
                "{n} files were taken out of the list.",
                &[("n", &s.skipped.to_string())],
            ));
        }
        // The count is spent: the files it named hold what they hold now.
        self.repl.plan = None;
        self.repl.result = Some(s);
        if n == 0 {
            self.notify(self.repl.note.clone(), None);
            return;
        }
        let moved: Vec<PathBuf> = self
            .repl
            .result
            .as_ref()
            .map(|s| s.out.changes.iter().map(|c| c.path.clone()).collect())
            .unwrap_or_default();
        // The tabs show the file, and the file moved: read again every one of them, so what is on
        // screen is what the sweep wrote and a later Save does not put the old text back.
        let (tx, waker) = (self.tx.clone(), self.waker.clone());
        for d in &mut self.docs {
            if d.path
                .as_deref()
                .is_some_and(|p| moved.iter().any(|m| same_path(p, m)))
            {
                super::reload(d, &tx, &waker, false);
            }
        }
        if self.folder.root.is_some() {
            // The copies the sweep made are new files in the tree.
            self.refresh_folder();
        }
        self.notify(self.repl.note.clone(), None);
    }

    pub(super) fn replace_in_files_window(&mut self, ctx: &egui::Context) {
        if !self.repl.open {
            return;
        }
        let mut open = true;
        let mut preview = false;
        let mut sweep = false;
        let mut stop = false;
        let font = FontId::monospace(self.settings.font_size.min(14.0));
        egui::Window::new(tr("Replace in files"))
            .open(&mut open)
            .default_size([660.0, 480.0])
            .show(ctx, |ui| {
                egui::Grid::new("replace-in-files")
                    .num_columns(2)
                    .spacing([8.0, 6.0])
                    .show(ui, |ui| {
                        ui.label(tr("Find"));
                        ui.horizontal(|ui| {
                            let r = ui.add(
                                TextEdit::singleline(&mut self.search.query.pattern)
                                    .desired_width(360.0)
                                    .hint_text(tr("text or regex"))
                                    .font(egui::TextStyle::Monospace),
                            );
                            if self.repl.focus {
                                r.request_focus();
                                self.repl.focus = false;
                            }
                            if r.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)) {
                                preview = true;
                            }
                            let q = &mut self.search.query;
                            ui.toggle_value(&mut q.case_sensitive, RichText::new("Aa").monospace())
                                .on_hover_text(tr("Case sensitive"));
                            ui.toggle_value(&mut q.whole_word, RichText::new("W").monospace())
                                .on_hover_text(tr(
                                    "Whole word: an ASCII pattern is bounded by ASCII, so caf \
                                     matches the start of café; a pattern with letters outside \
                                     ASCII is bounded by whole words of that script.",
                                ));
                            ui.toggle_value(&mut q.regex, RichText::new(".*").monospace())
                                .on_hover_text(tr("Regular expression (linear time)"));
                        });
                        ui.end_row();
                        ui.label(tr("Replace with"));
                        ui.horizontal(|ui| {
                            ui.add(
                                TextEdit::singleline(&mut self.search.replace_with)
                                    .desired_width(360.0)
                                    .hint_text(tr("replacement text, $1 for a group"))
                                    .font(egui::TextStyle::Monospace),
                            )
                            .on_hover_text(tr(
                                "\\u and \\l write the next character in the other case, \\U and \\L every character up to \\E.",
                            ));
                            // The same ask as the search bar's, on the same field, so a sweep taken
                            // from here shapes its writing by each file's own spelling.
                            ui.toggle_value(
                                &mut self.search.keep_case,
                                RichText::new(tr("Keep case")),
                            )
                            .on_hover_text(tr("The replacement takes the case of its match."));
                        });
                        ui.end_row();
                        ui.label(tr("Folder"));
                        ui.horizontal(|ui| {
                            ui.add(TextEdit::singleline(&mut self.repl.dir).desired_width(360.0));
                            if ui.button(tr("Browse…")).clicked() {
                                let mut dlg =
                                    crate::app::native_dialog::file().set_title(tr("Folder"));
                                if !self.repl.dir.is_empty() {
                                    dlg = dlg.set_directory(&self.repl.dir);
                                }
                                if let Some(d) = dlg.pick_folder() {
                                    self.repl.dir = verilume::file::display_path(&d);
                                }
                            }
                        });
                        ui.end_row();
                        ui.label(tr("File names"));
                        ui.add(
                            TextEdit::singleline(&mut self.repl.names)
                                .desired_width(360.0)
                                .hint_text(tr("*.log *.txt (empty: all files)")),
                        );
                        ui.end_row();
                        ui.label(tr("Except"));
                        ui.add(
                            TextEdit::singleline(&mut self.repl.except)
                                .desired_width(360.0)
                                .hint_text(tr("node_modules; *.min.js (empty: nothing kept out)")),
                        )
                        .on_hover_text(tr(
                            "Names to keep out, in the same way. A folder named here is not entered at all, which is how a vendor tree is left alone.",
                        ));
                        ui.end_row();
                        ui.label("");
                        ui.horizontal(|ui| {
                            ui.checkbox(&mut self.repl.recursive, tr("Include sub-folders"));
                            ui.checkbox(&mut self.repl.backup, tr("Keep a .bak copy"))
                                .on_hover_text(tr(
                                    "Each file the sweep writes leaves its old text in <file>.bak beside it.",
                                ));
                        });
                        ui.end_row();
                    });
                ui.add_space(4.0);
                // The list the count will use is named before the buttons, because the folder field
                // beside it still holds a path the count will not look at.
                if !self.repl.only.is_empty() {
                    let mut drop = false;
                    ui.horizontal(|ui| {
                        ui.weak(trf(
                            "Only the {n} files chosen in the workspace window.",
                            &[("n", &fmt_count(self.repl.only.len() as u64))],
                        ));
                        if ui.button(tr("Replace in a folder instead")).clicked() {
                            drop = true;
                        }
                    });
                    if drop {
                        self.drop_replace_choice();
                    }
                }
                ui.horizontal(|ui| {
                    let idle = self.repl.busy == Busy::Idle;
                    let scoped =
                        !self.repl.dir.trim().is_empty() || !self.repl.only.is_empty();
                    let ready = !self.search.query.pattern.is_empty() && scoped;
                    if ui
                        .add_enabled(idle && ready, egui::Button::new(tr("Preview")))
                        .clicked()
                    {
                        preview = true;
                    }
                    let chosen = self
                        .repl
                        .plan
                        .as_ref()
                        .map(|p| p.scan.tallies.iter().enumerate().any(|(i, _)| !p.off.contains(&i) && !p.locked.contains(&i)))
                        .unwrap_or(false);
                    if ui
                        .add_enabled(idle && chosen, egui::Button::new(tr("Replace in these files")))
                        .clicked()
                    {
                        sweep = true;
                    }
                    if self.repl.busy != Busy::Idle {
                        if ui.button(tr("Cancel")).clicked() {
                            stop = true;
                        }
                        ui.spinner();
                    }
                });
                if !self.repl.note.is_empty() {
                    ui.weak(&self.repl.note);
                }
                ui.separator();
                egui::ScrollArea::vertical()
                    .auto_shrink([false, false])
                    .show(ui, |ui| {
                        self.replace_in_files_list(ui, &font);
                    });
            });
        if preview {
            self.start_replace_preview();
        }
        if sweep {
            self.start_replace_sweep();
        }
        if stop {
            if let Some(id) = self.repl.task {
                if let Some(t) = self.tasks.iter().find(|t| t.id == id) {
                    t.cancel.cancel();
                }
            }
        }
        if !open || ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
            self.repl.open = false;
        }
    }

    /// The counted files with a box each, and the files the sweep will leave alone for its own reasons.
    fn replace_in_files_list(&mut self, ui: &mut egui::Ui, font: &FontId) {
        let mut opened: Option<PathBuf> = None;
        let mut off: Option<HashSet<usize>> = None;
        if let Some(plan) = &self.repl.plan {
            let s = &plan.scan;
            ui.strong(trf(
                "{n} matches in {files} files",
                &[
                    ("n", &fmt_count(s.matches)),
                    ("files", &fmt_count(s.tallies.len() as u64)),
                ],
            ));
            ui.weak(match plan.scope {
                Scope::Folder => trf(
                    "looked in {done} files of {dir}",
                    &[
                        ("done", &fmt_count(s.read as u64)),
                        ("dir", &verilume::file::display_path(&plan.dir)),
                    ],
                ),
                Scope::Chosen => trf(
                    "looked in {done} files from the workspace choice",
                    &[("done", &fmt_count(s.read as u64))],
                ),
            });
            if s.excluded > 0 {
                ui.weak(trf(
                    "{n} names were left out",
                    &[("n", &fmt_count(s.excluded as u64))],
                ));
            }
            // The point of the field is the folder it kept away; a rule that fits nothing has to say
            // so, because the sweep otherwise looks like it read the whole tree and chose to skip none.
            for p in s.unused.iter().take(3) {
                ui.weak(trf("“{p}” took nothing away.", &[("p", p)]));
            }
            if !plan.locked.is_empty() {
                ui.colored_label(
                    ui.visuals().error_fg_color,
                    trf(
                        "{n} of them are open here with changes that were not saved: save or close those files first.",
                        &[("n", &plan.locked.len().to_string())],
                    ),
                );
            }
            let mut taken = plan.off.clone();
            let dir = plan.dir.clone();
            let rows: Vec<(usize, PathBuf, u64, bool, bool)> = s
                .tallies
                .iter()
                .enumerate()
                .map(|(i, t)| {
                    (
                        i,
                        t.path.clone(),
                        t.hits,
                        !taken.contains(&i),
                        plan.locked.contains(&i),
                    )
                })
                .collect();
            ui.strong(tr("Replace in:")).on_hover_text(tr(
                "Take a file out of the list to leave it exactly as it is.",
            ));
            for (i, path, hits, on, locked) in rows {
                ui.horizontal(|ui| {
                    let mut box_on = on;
                    let tip = if locked {
                        tr("This file is open here with unsaved changes.").into()
                    } else {
                        verilume::file::display_path(&path)
                    };
                    let box_ui = ui
                        .add_enabled(!locked, egui::Checkbox::new(&mut box_on, ""))
                        .on_hover_text(tip);
                    if box_ui.changed() && !locked {
                        if box_on {
                            taken.remove(&i);
                        } else {
                            taken.insert(i);
                        }
                    }
                    let rel = path
                        .strip_prefix(&dir)
                        .map(Path::to_path_buf)
                        .unwrap_or_else(|_| path.clone());
                    let shown = verilume::file::display_path(&rel);
                    super::fonts::note_missing(ui.ctx(), font, &shown);
                    let job = file_job(&shown, hits, font, ui.visuals(), locked);
                    if ui
                        .add(egui::Label::new(job).sense(egui::Sense::click()))
                        .on_hover_text(verilume::file::display_path(&path))
                        .clicked()
                    {
                        opened = Some(path.clone());
                    }
                });
            }
            off = Some(taken);
            list_passed(ui, &s.passed, &dir);
        } else if let Some(done) = &self.repl.result {
            ui.label(tr("Replaced:"));
            for c in done.out.changes.iter().take(400) {
                ui.horizontal(|ui| {
                    let rel = c
                        .path
                        .strip_prefix(&done.dir)
                        .map(Path::to_path_buf)
                        .unwrap_or_else(|_| c.path.clone());
                    let shown = verilume::file::display_path(&rel);
                    super::fonts::note_missing(ui.ctx(), font, &shown);
                    ui.add(egui::Label::new(LayoutJob::simple(
                        shown,
                        font.clone(),
                        ui.visuals().text_color(),
                        0.0,
                    )));
                    ui.weak(trf(
                        "{n} matches, {size}",
                        &[("n", &fmt_count(c.hits)), ("size", &human_bytes(c.bytes))],
                    ));
                });
            }
            list_passed(ui, &done.out.passed, &done.dir);
        } else {
            ui.weak(tr(
                "Preview counts the matches first; nothing is written until you say Replace.",
            ));
        }
        if let Some(p) = off {
            if let Some(plan) = self.repl.plan.as_mut() {
                plan.off = p;
            }
        }
        if let Some(p) = opened {
            self.open_path(p);
        }
    }
}

/// One counted file in the list: its place in the folder, and how many matches wait in it.
fn file_job(name: &str, hits: u64, font: &FontId, v: &egui::Visuals, locked: bool) -> LayoutJob {
    let mut job = LayoutJob::default();
    let file = TextFormat {
        font_id: font.clone(),
        color: if locked {
            v.weak_text_color()
        } else {
            super::theme::role(
                Color32::from_rgb(90, 160, 220),
                super::theme::Tone::Info,
                v.dark_mode,
            )
        },
        ..Default::default()
    };
    let weak = TextFormat {
        font_id: font.clone(),
        color: v.weak_text_color(),
        ..Default::default()
    };
    job.append(name, 0.0, file);
    job.append(&format!("  {}", fmt_count(hits)), 0.0, weak);
    job
}

/// The files the sweep refuses for reasons of its own, counted by kind and named in full under it.
fn list_passed(ui: &mut egui::Ui, passed: &[(PathBuf, Pass)], dir: &Path) {
    if passed.is_empty() {
        return;
    }
    ui.collapsing(format!("{} ({})", tr("Left alone"), passed.len()), |ui| {
        ui.label(trf("Skipped: {kinds}.", &[("kinds", &pass_words(passed))]));
        for (path, why) in passed.iter().take(400) {
            let rel = path
                .strip_prefix(dir)
                .map(Path::to_path_buf)
                .unwrap_or_else(|_| path.clone());
            ui.horizontal(|ui| {
                ui.label(verilume::file::display_path(&rel));
                let detail = pass_detail(why, path);
                ui.weak(tr(pass_label(why))).on_hover_text(detail);
            });
        }
    });
}
