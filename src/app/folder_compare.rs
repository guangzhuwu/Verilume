//! File → Compare folders…: two folders and the names they do not agree about. The engine
//! ([`verilume::folder_diff`]) answers which names are missing on one side, which hold different
//! bytes and which cannot be told; this window shows that list and carries a row into the file
//! comparison, the folder it belongs to, or the other folder.
//!
//! Nothing here writes over a file. The one action that changes the disk copies a name across
//! where the other folder does not hold it yet, and says so when it turns out to hold it after all.

use std::path::{Path, PathBuf};

use egui::text::{LayoutJob, TextFormat};
use egui::{Color32, FontId, TextEdit};

use verilume::file::display_path;
use verilume::find_files;
use verilume::folder_diff::{self, By, Kind, Opts, Report, Row, Side};
use verilume::jobs::human_bytes;

use super::filter_panel::fmt_count;
use super::i18n::{tr, trf};
use super::tasks::TaskOutcome;
use super::{same_path, VerilumeApp};

/// The answer of a run, kept with the folders it was about: a row is only a place in a folder, and
/// the window has to know which folder to join it back to.
pub struct Done {
    pub a: PathBuf,
    pub b: PathBuf,
    pub rep: Report,
}

/// What a row asks for.
enum Act {
    /// Open one file as a tab.
    Open(PathBuf),
    /// Open a pair of files in the side-by-side comparison.
    Both(PathBuf, PathBuf),
    /// Copy a name into the folder that lacks it, as `into` holds it now.
    Across {
        from: PathBuf,
        into: PathBuf,
    },
    Reveal(PathBuf),
}

#[derive(Default)]
pub struct CompareUi {
    pub open: bool,
    pub a: String,
    pub b: String,
    /// Masks a file's name must fit. Empty means every name, which is what a folder comparison is
    /// usually for.
    pub names: String,
    /// Answer from the sizes alone.
    pub quick: bool,
    /// Walk into `.git` and the rest.
    pub hidden: bool,
    /// Pair `Report.TXT` with `report.txt`.
    pub ignore_case: bool,
    pub task: Option<u64>,
    pub busy: bool,
    pub note: String,
    pub done: Option<Done>,
    /// Show only the rows of one kind.
    pub filter: Option<Kind>,
    focus: bool,
}

/// The few words that say what a row is, used both on the chips and in the sentences.
fn kind_word(k: Kind) -> &'static str {
    match k {
        Kind::Same => "Same",
        Kind::Differ => "Different",
        Kind::OnlyA => "Only in the first",
        Kind::OnlyB => "Only in the second",
        Kind::Clash => "Folder against a file",
        Kind::Unknown => "Could not be told",
    }
}

/// The colour a row's name wears, which is how the list is read at a glance.
fn kind_color(k: Kind, v: &egui::Visuals) -> Color32 {
    use super::theme::{role, Tone};
    match k {
        Kind::Same => role(Color32::from_rgb(80, 170, 100), Tone::Ok, v.dark_mode),
        Kind::Differ => role(Color32::from_rgb(225, 170, 60), Tone::Warn, v.dark_mode),
        Kind::OnlyA | Kind::OnlyB => role(Color32::from_rgb(90, 160, 220), Tone::Info, v.dark_mode),
        Kind::Clash => role(Color32::from_rgb(230, 100, 90), Tone::Bad, v.dark_mode),
        Kind::Unknown => v.weak_text_color(),
    }
}

impl VerilumeApp {
    pub(crate) fn open_folder_compare(&mut self) {
        self.cmp.open = true;
        self.cmp.focus = true;
        if self.cmp.a.is_empty() {
            self.cmp.a = self
                .folder
                .root
                .as_deref()
                .map(display_path)
                .unwrap_or_default();
        }
        if self.cmp.b.is_empty() {
            if let Some(dir) = self
                .docs
                .get(self.active)
                .and_then(|d| d.unpacked_from.as_deref().or(d.path.as_deref()))
                .and_then(Path::parent)
            {
                let here = display_path(dir);
                if here != self.cmp.a {
                    self.cmp.b = here;
                }
            }
        }
    }

    /// Walks both folders on a worker. Nothing is written, and no file is opened until its size has
    /// answered for it.
    pub(crate) fn start_folder_compare(&mut self) {
        if self.cmp.busy {
            return;
        }
        let (a, b) = (
            PathBuf::from(self.cmp.a.trim()),
            PathBuf::from(self.cmp.b.trim()),
        );
        if a.as_os_str().is_empty() || b.as_os_str().is_empty() {
            self.error = Some(tr("Name both folders first.").into());
            return;
        }
        if same_path(&a, &b) {
            self.error =
                Some(tr("These are the same folder, so nothing can differ between them.").into());
            return;
        }
        for p in [&a, &b] {
            if !p.is_dir() {
                self.error = Some(trf(
                    "“{dir}” is not a folder.",
                    &[("dir", &display_path(p))],
                ));
                return;
            }
        }
        let opts = Opts {
            by: if self.cmp.quick {
                By::Size
            } else {
                By::Content
            },
            hidden: self.cmp.hidden,
            patterns: find_files::patterns(&self.cmp.names),
            ignore_case: self.cmp.ignore_case,
        };
        // The old list speaks of another pair of folders.
        self.cmp.done = None;
        self.cmp.note = String::new();
        self.cmp.busy = true;
        self.cmp.task =
            Some(
                self.spawn_task(tr("Compare folders").into(), move |progress, cancel| {
                    match folder_diff::compare(&a, &b, &opts, cancel, Some(progress)) {
                        Ok(rep) => TaskOutcome::Folders(Box::new(Done {
                            a: a.clone(),
                            b: b.clone(),
                            rep,
                        })),
                        Err(e) => TaskOutcome::Failed(super::friendly_io(&e, &a)),
                    }
                }),
            );
    }

    pub(crate) fn on_folders_done(&mut self, d: Done) {
        self.cmp.busy = false;
        self.cmp.task = None;
        let r = &d.rep;
        self.cmp.note = if r.cancelled {
            trf(
                "Stopped while it walked: the list holds the {n} differences it had found by then.",
                &[("n", &fmt_count(r.rows.len() as u64))],
            )
        } else if r.capped {
            trf(
                "The folders disagree about more than this lists: it stopped at {n}.",
                &[("n", &fmt_count(r.rows.len() as u64))],
            )
        } else if r.rows.is_empty() {
            trf(
                "Nothing differs: {n} names are the same on both sides.",
                &[("n", &fmt_count(r.same))],
            )
        } else {
            String::new()
        };
        if r.too_deep > 0 {
            if !self.cmp.note.is_empty() {
                self.cmp.note.push(' ');
            }
            self.cmp.note.push_str(&trf(
                "{n} folders are deeper than the walk goes and stay unknown.",
                &[("n", &fmt_count(r.too_deep))],
            ));
        }
        let said = !self.cmp.note.is_empty();
        self.cmp.done = Some(d);
        if said {
            let note = self.cmp.note.clone();
            self.notify(note, None);
        }
    }

    pub(super) fn folder_compare_window(&mut self, ctx: &egui::Context) {
        if !self.cmp.open {
            return;
        }
        let mut open = true;
        let mut run = false;
        let mut swap = false;
        let mut stop = false;
        let mut browse: Option<usize> = None;
        let font = FontId::monospace(self.settings.font_size.min(14.0));
        egui::Window::new(tr("Compare folders"))
            .id(egui::Id::new("folder-compare-window"))
            .open(&mut open)
            .default_size([760.0, 520.0])
            .show(ctx, |ui| {
                egui::Grid::new("folder-compare")
                    .num_columns(3)
                    .spacing([8.0, 6.0])
                    .show(ui, |ui| {
                        for (i, what) in [tr("First folder"), tr("Second folder")]
                            .into_iter()
                            .enumerate()
                        {
                            ui.label(what);
                            let field = match i {
                                0 => &mut self.cmp.a,
                                _ => &mut self.cmp.b,
                            };
                            let r = ui.add(
                                TextEdit::singleline(field)
                                    .desired_width(470.0)
                                    .hint_text(tr("a folder")),
                            );
                            if i == 0 && self.cmp.focus {
                                r.request_focus();
                                self.cmp.focus = false;
                            }
                            if r.lost_focus() && ui.input(|x| x.key_pressed(egui::Key::Enter)) {
                                run = true;
                            }
                            if ui.button(tr("Browse…")).clicked() {
                                browse = Some(i);
                            }
                            ui.end_row();
                        }
                        ui.label(tr("File names"));
                        ui.add(
                            TextEdit::singleline(&mut self.cmp.names)
                                .desired_width(470.0)
                                .hint_text(tr("*.log *.txt (empty: all files)")),
                        );
                        ui.end_row();
                        ui.label("");
                        ui.horizontal(|ui| {
                            ui.checkbox(&mut self.cmp.quick, tr("Sizes only"))
                                .on_hover_text(tr(
                                    "Say two files are the same when their sizes match. Nothing is read, so two huge folders answer in seconds.",
                                ));
                            ui.checkbox(&mut self.cmp.hidden, tr("Include hidden names"))
                                .on_hover_text(tr(
                                    "Look inside .git and at names beginning with a dot, which are left out by default.",
                                ));
                            ui.checkbox(&mut self.cmp.ignore_case, tr("Ignore the case of names"))
                                .on_hover_text(tr(
                                    "Pair REPORT.LOG in one folder with report.log in the other.",
                                ));
                        });
                        ui.end_row();
                    });
                ui.add_space(4.0);
                ui.horizontal(|ui| {
                    let idle = !self.cmp.busy;
                    let named = !self.cmp.a.trim().is_empty() && !self.cmp.b.trim().is_empty();
                    if ui
                        .add_enabled(idle && named, egui::Button::new(tr("Compare")))
                        .clicked()
                    {
                        run = true;
                    }
                    if ui
                        .add_enabled(
                            idle,
                            egui::Button::new(tr("Swap the folders")),
                        )
                        .on_hover_text(tr("Compare the same pair the other way round"))
                        .clicked()
                    {
                        swap = true;
                    }
                    if self.cmp.busy {
                        if ui.button(tr("Cancel")).clicked() {
                            stop = true;
                        }
                        ui.spinner();
                    }
                });
                if !self.cmp.note.is_empty() {
                    ui.weak(&self.cmp.note);
                }
                ui.separator();
                egui::ScrollArea::vertical()
                    .auto_shrink([false, false])
                    .show(ui, |ui| {
                        self.folder_compare_list(ui, &font);
                    });
            });
        if let Some(i) = browse {
            let mut dlg = crate::app::native_dialog::file().set_title(tr("Folder"));
            let now = if i == 0 { &self.cmp.a } else { &self.cmp.b };
            if !now.is_empty() {
                dlg = dlg.set_directory(now);
            }
            if let Some(d) = dlg.pick_folder() {
                let text = display_path(&d);
                if i == 0 {
                    self.cmp.a = text;
                } else {
                    self.cmp.b = text;
                }
            }
        }
        if swap {
            std::mem::swap(&mut self.cmp.a, &mut self.cmp.b);
            self.cmp.filter = match self.cmp.filter {
                Some(Kind::OnlyA) => Some(Kind::OnlyB),
                Some(Kind::OnlyB) => Some(Kind::OnlyA),
                other => other,
            };
        }
        if run {
            self.start_folder_compare();
        }
        if stop {
            if let Some(id) = self.cmp.task {
                if let Some(t) = self.tasks.iter().find(|t| t.id == id) {
                    t.cancel.cancel();
                }
            }
        }
        if !open || ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
            self.cmp.open = false;
        }
    }

    /// The counts of an answer, the chips that narrow the list, and the rows.
    fn folder_compare_list(&mut self, ui: &mut egui::Ui, font: &FontId) {
        let Some(done) = &self.cmp.done else {
            ui.weak(tr(
                "Name two folders and press Compare. Nothing is written: the list is the answer.",
            ));
            return;
        };
        let r = &done.rep;
        ui.strong(trf(
            "{n} the two folders do not agree about",
            &[("n", &fmt_count(r.rows.len() as u64))],
        ));
        let parts: Vec<String> = [
            (Kind::Differ, r.differ),
            (Kind::OnlyA, r.only_a),
            (Kind::OnlyB, r.only_b),
            (Kind::Clash, r.clash),
            (Kind::Unknown, r.unknown),
        ]
        .into_iter()
        .filter(|(_, n)| *n > 0)
        .map(|(k, n)| format!("{} {}", fmt_count(n), tr(kind_word(k))))
        .collect();
        if parts.is_empty() {
            ui.weak(trf(
                "{n} names are the same on both sides",
                &[("n", &fmt_count(r.same))],
            ));
        } else {
            ui.weak(parts.join(", "));
        }
        ui.weak(trf(
            "{a} in the first folder, {b} in the second; {read} files read to answer.",
            &[
                ("a", &human_bytes(r.bytes_a)),
                ("b", &human_bytes(r.bytes_b)),
                ("read", &fmt_count(r.read)),
            ],
        ));
        ui.horizontal(|ui| {
            if ui
                .selectable_label(self.cmp.filter.is_none(), tr("Everything"))
                .clicked()
            {
                self.cmp.filter = None;
            }
            for k in [
                Kind::Differ,
                Kind::OnlyA,
                Kind::OnlyB,
                Kind::Clash,
                Kind::Unknown,
            ] {
                if ui
                    .selectable_label(self.cmp.filter == Some(k), tr(kind_word(k)))
                    .clicked()
                {
                    self.cmp.filter = Some(k);
                }
            }
        });
        ui.separator();
        let rows = shown_rows(r, self.cmp.filter);
        let mut act: Option<Act> = None;
        let (busy, (a, b)) = (self.cmp.busy, (done.a.clone(), done.b.clone()));
        for i in rows {
            let row = &r.rows[i];
            let (pa, pb) = pair(row, &a, &b);
            ui.horizontal(|ui| {
                let job = row_job(row, font, ui.visuals());
                let name = ui
                    .add(egui::Label::new(job).sense(egui::Sense::click()))
                    .on_hover_text(hover(row, &a, &b));
                let one = pa.clone().or_else(|| pb.clone());
                if name.clicked() {
                    if let (Some(x), Some(y)) = (&pa, &pb) {
                        act = Some(Act::Both(x.clone(), y.clone()));
                    } else if let Some(p) = one.as_ref() {
                        act = Some(Act::Open(p.clone()));
                    }
                }
                if busy {
                    return;
                }
                // Whether each side is a folder is something the walk already learned, so the row
                // never asks the disk again while the list is on screen.
                let both_files = row.a.is_some_and(|s| !s.dir) && row.b.is_some_and(|s| !s.dir);
                if both_files {
                    if ui
                        .small_button(tr("Open both"))
                        .on_hover_text(tr(
                            "Open these two files side by side with the differences marked",
                        ))
                        .clicked()
                    {
                        if let (Some(x), Some(y)) = (&pa, &pb) {
                            act = Some(Act::Both(x.clone(), y.clone()));
                        }
                    }
                } else if let (Some(from), into) = (
                    pa.clone().or_else(|| pb.clone()),
                    if pa.is_some() { &b } else { &a },
                ) {
                    let into = into.join(row.rel.parent().unwrap_or(Path::new("")));
                    if ui
                        .small_button(tr("Copy across"))
                        .on_hover_text(if row.a.is_some() {
                            tr("Put this name in the second folder, where the first one holds it")
                        } else {
                            tr("Put this name in the first folder, where the second one holds it")
                        })
                        .clicked()
                    {
                        act = Some(Act::Across { from, into });
                    }
                }
                if let Some(p) = one {
                    if ui
                        .small_button(tr("Show in folder"))
                        .on_hover_text(display_path(&p))
                        .clicked()
                    {
                        act = Some(Act::Reveal(p));
                    }
                }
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
            Some(Act::Across { from, into }) => self.copy_across(&from, &into),
            Some(Act::Reveal(p)) => self.shell_file(&p, super::shell::ShellAction::Reveal),
            None => {}
        }
    }

    /// Opens a pair the comparison found in the side-by-side comparison of two files: bytes for
    /// files whose lines make no sense, lines for everything else.
    pub(crate) fn open_pair(&mut self, a: &Path, b: &Path) {
        let bytes = super::bin_compare::looks_binary(a) || super::bin_compare::looks_binary(b);
        self.compare_texts.bytes = bytes;
        for (i, f) in [a, b].into_iter().enumerate() {
            self.compare_texts.sides[i] = super::compare_texts::Side {
                text: String::new(),
                file: Some(f.to_path_buf()),
            };
        }
        self.compare_texts.open = false;
        if bytes {
            self.start_compare_bytes();
        } else {
            self.start_compare_texts();
        }
    }

    /// Copies a name the other folder does not hold into the place it belongs. The target existing
    /// means the folders changed while the list was on screen, which is the one case where copying
    /// across would not be what the row said — so it stops and says so rather than making a second
    /// file nobody asked for.
    pub(crate) fn copy_across(&mut self, from: &Path, into: &Path) {
        let Some(name) = from.file_name() else {
            return;
        };
        let to = into.join(name);
        if to.symlink_metadata().is_ok() {
            self.error = Some(trf(
                "{dir} holds {name} now, so nothing was copied. Compare the folders again.",
                &[
                    ("dir", &display_path(into)),
                    ("name", name.to_string_lossy().as_ref()),
                ],
            ));
            return;
        }
        if !into.is_dir() {
            if let Err(e) = std::fs::create_dir_all(into) {
                self.error = Some(super::friendly_io(&e, into));
                return;
            }
        }
        self.file_job(
            super::file_ops::Job::Copy,
            Some(into.to_path_buf()),
            vec![from.to_path_buf()],
            false,
        );
    }
}

/// The rows to show, in the order a person reads a folder: together by the folder a name sits in,
/// and numbers inside a name read as numbers, so `part 2` comes before `part 10`.
fn shown_rows(r: &Report, filter: Option<Kind>) -> Vec<usize> {
    let mut rows: Vec<usize> = (0..r.rows.len())
        .filter(|i| filter.is_none_or(|k| r.rows[*i].kind == k))
        .collect();
    rows.sort_by(|x, y| {
        let (a, b) = (&r.rows[*x].rel, &r.rows[*y].rel);
        let (da, db) = (a.parent().unwrap_or(a), b.parent().unwrap_or(b));
        da.to_string_lossy()
            .cmp(&db.to_string_lossy())
            .then_with(|| {
                super::folder_tree::natural(
                    &file_name(a).to_string_lossy(),
                    &file_name(b).to_string_lossy(),
                )
            })
    });
    rows
}

fn file_name(rel: &Path) -> &Path {
    rel.file_name().map(Path::new).unwrap_or(rel)
}

/// The absolute paths a row speaks of, either of them absent when only one folder holds the name.
fn pair(row: &Row, a: &Path, b: &Path) -> (Option<PathBuf>, Option<PathBuf>) {
    let one = |root: &Path, side: Option<&Side>| side.map(|_| root.join(row.rel.as_path()));
    (one(a, row.a.as_ref()), one(b, row.b.as_ref()))
}

/// What a row is worth saying: the whole path on each side, and what the side holds.
fn hover(row: &Row, a: &Path, b: &Path) -> String {
    let (pa, pb) = pair(row, a, b);
    let side = |p: Option<PathBuf>, s: Option<Side>| match (p, s) {
        (Some(p), Some(s)) => {
            let what = if s.dir {
                tr("folder")
            } else if s.broken {
                tr("could not be read")
            } else {
                tr("file")
            };
            let mut t = format!("{} — {what}, {}", display_path(&p), human_bytes(s.size));
            if let Some(w) = s.when {
                t.push(' ');
                t.push_str(&super::archive::date(w));
            }
            t
        }
        _ => tr("not there").into(),
    };
    format!(
        "{}\n{}\n{}",
        tr(kind_word(row.kind)),
        side(pa, row.a),
        side(pb, row.b)
    )
}

/// One row: the name, in the colour of what it is, and the size or the count that says how big.
fn row_job(row: &Row, font: &FontId, v: &egui::Visuals) -> LayoutJob {
    let mut job = LayoutJob::default();
    let rel = row.rel.to_string_lossy().into_owned();
    let (dir, name) = match rel.rfind('/') {
        Some(i) => (rel[..i + 1].to_string(), rel[i + 1..].to_string()),
        None => (String::new(), rel),
    };
    job.append(
        &dir,
        0.0,
        TextFormat {
            font_id: font.clone(),
            color: v.weak_text_color(),
            ..Default::default()
        },
    );
    job.append(
        &name,
        0.0,
        TextFormat {
            font_id: font.clone(),
            color: kind_color(row.kind, v),
            ..Default::default()
        },
    );
    let tail = if row.files > 0 {
        trf(
            "  {n} files, {size}",
            &[
                ("n", &fmt_count(row.files)),
                ("size", &human_bytes(row.bytes)),
            ],
        )
    } else {
        let (a, b) = (row.a.map(|s| s.size), row.b.map(|s| s.size));
        match (a, b) {
            (Some(x), Some(y)) if x == y => format!("  {}", human_bytes(x)),
            (Some(x), Some(y)) => format!("  {} → {}", human_bytes(x), human_bytes(y)),
            (Some(x), None) | (None, Some(x)) => format!("  {}", human_bytes(x)),
            (None, None) => String::new(),
        }
    };
    job.append(
        &tail,
        0.0,
        TextFormat {
            font_id: font.clone(),
            color: v.weak_text_color(),
            ..Default::default()
        },
    );
    job
}
