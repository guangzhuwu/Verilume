//! Search → Find in files…: the search pattern in every file of a folder whose name fits
//! (`*.log *.txt`), listed as file:line with the text around each match. Click one to open
//! the file there. Open tabs are searched with their unsaved edits.

use std::ops::ControlFlow;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use egui::text::{LayoutJob, TextFormat};
use egui::{Color32, FontId, RichText, TextEdit};

use verilume::encoding::Codec;
use verilume::find_files::{self, Hit};
use verilume::jobs::{self, CancelToken, Progress, Throttle};
use verilume::search::{Matcher, Query};
use verilume::text::TextBuf;

use super::document::Restore;
use super::filter_panel::fmt_count;
use super::i18n::{tr, trf};
use super::{same_path, VerilumeApp};

/// Matches kept at most.
pub const HITS_CAP: usize = 100_000;

#[derive(Default)]
pub struct FilesData {
    /// Files with matches.
    pub files: Vec<PathBuf>,
    /// Matches: index into `files`, match.
    pub hits: Vec<(usize, Hit)>,
    pub total: usize,
    pub searched: usize,
    pub binary: usize,
    /// Names the leaving-out rule kept out of the walk.
    pub excluded: usize,
    /// The rules that took nothing away, in the words they were typed in.
    pub unused: Vec<String>,
    pub errors: Vec<String>,
    pub capped: bool,
    /// The folder walk stopped with names still in front of it because the list was full.
    /// `capped` is about the matches; this is about the files the run was ever shown, which is
    /// the difference between a folder searched and the first `MAX_FILES` names of one.
    pub files_capped: bool,
    pub done: bool,
    pub elapsed: Option<Duration>,
}

pub struct FilesResults {
    pub query: Query,
    pub dir: PathBuf,
    pub data: Arc<Mutex<FilesData>>,
    pub cancel: CancelToken,
    pub progress: Progress,
}

pub struct FilesUi {
    /// The dialog.
    pub open: bool,
    pub dir: String,
    pub names: String,
    /// Names to keep out of the search, which is how a folder of logs says "not the vendor tree".
    pub except: String,
    pub recursive: bool,
    /// The sweep asks of the tabs that are open, with their unsaved edits, rather than of a folder.
    pub open_only: bool,
    pub results: Option<FilesResults>,
    /// The hit opened last (F4 goes on from it).
    pub current: Option<usize>,
    focus: bool,
    /// Keeps `current` in view in the list of hits.
    pub rows: super::keynav::RowReveal,
}

impl Default for FilesUi {
    fn default() -> Self {
        FilesUi {
            open: false,
            dir: String::new(),
            names: "*.log *.txt".into(),
            except: String::new(),
            recursive: true,
            open_only: false,
            results: None,
            current: None,
            focus: false,
            rows: Default::default(),
        }
    }
}

impl FilesUi {
    pub fn is_running(&self) -> bool {
        self.results
            .as_ref()
            .is_some_and(|r| !r.data.lock().unwrap().done)
    }
}

/// Matchers for each encoding met, built on first use.
struct Matchers {
    query: Query,
    built: Vec<(Codec, Arc<Matcher>)>,
}

impl Matchers {
    fn get(&mut self, codec: Codec) -> Option<Arc<Matcher>> {
        if let Some((_, m)) = self.built.iter().find(|(c, _)| *c == codec) {
            return Some(m.clone());
        }
        let m = Arc::new(Matcher::new(&self.query, codec).ok()?);
        self.built.push((codec, m.clone()));
        Some(m)
    }
}

/// Everything a search job needs.
struct Job {
    dir: PathBuf,
    names: Vec<String>,
    except: Vec<String>,
    recursive: bool,
    matchers: Matchers,
    /// Open tabs (searched with their unsaved edits).
    open: Vec<(PathBuf, TextBuf)>,
    /// Only these tabs rather than a folder walk: the list of files is the list of tabs.
    open_only: bool,
    data: Arc<Mutex<FilesData>>,
    cancel: CancelToken,
    progress: Progress,
    waker: verilume::jobs::Waker,
}

fn search_job(job: Job) {
    let Job {
        dir,
        names,
        except,
        recursive,
        open_only,
        mut matchers,
        open,
        data,
        cancel,
        progress,
        waker,
    } = job;
    let started = Instant::now();
    // The sweep of the open tabs has no folder to walk and no rule to leave things out with: its
    // list of files is exactly the tabs that name one.
    let (files, left, unused, listed) = if open_only {
        (
            open.iter().map(|(p, _)| p.clone()).collect(),
            0usize,
            Vec::new(),
            false,
        )
    } else {
        let found = match find_files::list_files(&dir, &names, &except, recursive, &cancel) {
            Ok(f) => f,
            Err(e) => {
                let mut g = data.lock().unwrap();
                g.errors.push(super::friendly_io(&e, &dir));
                g.done = true;
                drop(g);
                waker();
                return;
            }
        };
        let left = found.left_out();
        // A rule that took nothing is the one worth naming: the count of files cannot tell a folder
        // that was skipped from a folder whose name was typed one letter wrong.
        let unused = except
            .iter()
            .zip(&found.excluded)
            .filter(|(_, taken)| **taken == 0)
            .map(|(p, _)| p.clone())
            .collect();
        (found.files, left, unused, found.capped)
    };
    {
        let mut g = data.lock().unwrap();
        g.total = files.len();
        g.excluded = left;
        g.unused = unused;
        g.files_capped = listed;
    }
    progress.set_total(files.len() as u64);
    let mut throttle = Throttle::new(Duration::from_millis(100));
    let mut count = 0usize;
    'files: for (n, path) in files.iter().enumerate() {
        if cancel.is_cancelled() {
            break;
        }
        let buf = match open.iter().find(|(p, _)| same_path(p, path)) {
            Some((_, b)) => Ok(Some(b.clone())),
            None => find_files::open_text(path),
        };
        let buf = match buf {
            Ok(Some(b)) => b,
            Ok(None) => {
                let mut g = data.lock().unwrap();
                g.binary += 1;
                g.searched = n + 1;
                continue;
            }
            Err(e) => {
                let mut g = data.lock().unwrap();
                g.errors.push(super::friendly_io(&e, path));
                g.searched = n + 1;
                continue;
            }
        };
        let Some(m) = matchers.get(buf.codec) else {
            data.lock().unwrap().searched = n + 1;
            continue;
        };
        let mut batch = Vec::new();
        let mut file_index = None;
        find_files::search_text(&buf, &m, &cancel, |hit| {
            if count >= HITS_CAP {
                return ControlFlow::Break(());
            }
            count += 1;
            batch.push(hit);
            if throttle.ready() {
                let mut g = data.lock().unwrap();
                let i = *file_index.get_or_insert_with(|| {
                    g.files.push(path.clone());
                    g.files.len() - 1
                });
                g.hits.extend(batch.drain(..).map(|h| (i, h)));
                drop(g);
                waker();
            }
            ControlFlow::Continue(())
        });
        let mut g = data.lock().unwrap();
        if !batch.is_empty() {
            let i = *file_index.get_or_insert_with(|| {
                g.files.push(path.clone());
                g.files.len() - 1
            });
            g.hits.extend(batch.drain(..).map(|h| (i, h)));
        }
        g.searched = n + 1;
        drop(g);
        progress.set_done(n as u64 + 1);
        if count >= HITS_CAP {
            data.lock().unwrap().capped = true;
            break 'files;
        }
    }
    let mut g = data.lock().unwrap();
    g.done = true;
    g.elapsed = Some(started.elapsed());
    drop(g);
    waker();
}

impl VerilumeApp {
    pub(crate) fn open_find_in_files(&mut self) {
        self.files.open = true;
        self.files.focus = true;
        // The open folder first, as Sublime Text searches its folders.
        if let (true, Some(root)) = (self.files.dir.is_empty(), self.folder.root.as_deref()) {
            self.files.dir = verilume::file::display_path(root);
        }
        if self.files.dir.is_empty() {
            if let Some(dir) = self
                .docs
                .get(self.active)
                .and_then(|d| d.unpacked_from.as_deref().or(d.path.as_deref()))
                .and_then(Path::parent)
            {
                self.files.dir = verilume::file::display_path(dir);
            }
        }
    }

    /// Search → Find in open tabs: the panel's query asked of every tab that names a file, unsaved
    /// edits and all, with no folder walk at all. With nothing typed yet the dialog opens holding
    /// the tick rather than refusing in silence.
    pub(crate) fn find_open_tabs(&mut self) {
        self.files.open_only = true;
        if self.search.query.pattern.is_empty() {
            self.files.open = true;
            self.files.focus = true;
            return;
        }
        self.start_find_in_files();
    }

    /// Starts searching the folder of the dialog.
    pub(crate) fn start_find_in_files(&mut self) {
        let query = self.search.query.clone();
        if query.pattern.is_empty() {
            return;
        }
        if let Err(e) = Matcher::new(&query, Codec::utf8()) {
            self.error = Some(e);
            return;
        }
        let open_only = self.files.open_only;
        let dir = PathBuf::from(self.files.dir.trim());
        if !open_only && !dir.is_dir() {
            self.error = Some(trf("“{dir}” is not a folder.", &[("dir", &self.files.dir)]));
            return;
        }
        if let Some(r) = self.files.results.take() {
            r.cancel.cancel();
        }
        self.search.remember();
        let open: Vec<(PathBuf, TextBuf)> = self
            .docs
            .iter()
            .filter(|d| d.is_ready() && !d.temporary)
            .filter_map(|d| Some((d.path.clone()?, d.buf.snapshot())))
            .collect();
        if open_only && open.is_empty() {
            self.error = Some(
                tr("None of the open tabs names a file, so there is nothing to sweep.").into(),
            );
            return;
        }
        let data = Arc::new(Mutex::new(FilesData::default()));
        let (cancel, progress) = (CancelToken::new(), Progress::default());
        // A new list: F4 starts from its first hit, not from the old list's position.
        self.files.current = None;
        self.files.results = Some(FilesResults {
            query: query.clone(),
            dir: dir.clone(),
            data: data.clone(),
            cancel: cancel.clone(),
            progress: progress.clone(),
        });
        self.files.open = false;
        let names = find_files::patterns(&self.files.names);
        let except = find_files::patterns(&self.files.except);
        let recursive = self.files.recursive;
        let waker = self.waker.clone();
        let job = Job {
            dir,
            names,
            except,
            recursive,
            open_only,
            matchers: Matchers {
                query,
                built: Vec::new(),
            },
            open,
            data,
            cancel,
            progress,
            waker,
        };
        jobs::spawn("find-in-files", move || search_job(job));
    }

    /// Opens the file of match `i` there.
    pub(crate) fn open_files_hit(&mut self, i: usize) {
        self.files.current = Some(i);
        let Some(r) = &self.files.results else { return };
        let (path, start, end) = {
            let g = r.data.lock().unwrap();
            let Some((f, h)) = g.hits.get(i) else { return };
            (g.files[*f].clone(), h.start, h.end)
        };
        match self
            .docs
            .iter()
            .position(|d| d.path.as_deref().is_some_and(|p| same_path(p, &path)))
        {
            Some(k) if self.docs[k].is_ready() => {
                self.active = k;
                let d = &mut self.docs[k];
                let len = d.buf.len();
                d.select(start.min(len), end.min(len));
                d.view.center();
            }
            _ => {
                self.open_path(path);
                if let Some(d) = self.docs.get_mut(self.active) {
                    if d.is_ready() {
                        d.select(start, end);
                        d.view.center();
                    } else {
                        d.restore = Some(Restore {
                            select: Some((start, end)),
                            ..Default::default()
                        });
                    }
                }
            }
        }
    }

    pub(super) fn find_in_files_window(&mut self, ctx: &egui::Context) {
        if !self.files.open {
            return;
        }
        let mut open = true;
        let mut go = false;
        let mut close = false;
        egui::Window::new(tr("Find in files"))
            .open(&mut open)
            .collapsible(false)
            .resizable(false)
            .show(ctx, |ui| {
                egui::Grid::new("find-in-files")
                    .num_columns(2)
                    .spacing([8.0, 6.0])
                    .show(ui, |ui| {
                        ui.label(tr("Find"));
                        ui.horizontal(|ui| {
                            let r = ui.add(
                                TextEdit::singleline(&mut self.search.query.pattern)
                                    .desired_width(300.0)
                                    .hint_text(tr("text or regex"))
                                    .font(egui::TextStyle::Monospace),
                            );
                            if self.files.focus {
                                r.request_focus();
                                self.files.focus = false;
                            }
                            if r.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)) {
                                go = true;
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
                        ui.label(tr("Folder"));
                        ui.horizontal(|ui| {
                            ui.add_enabled(
                                !self.files.open_only,
                                TextEdit::singleline(&mut self.files.dir).desired_width(300.0),
                            );
                            if ui
                                .add_enabled(!self.files.open_only, egui::Button::new(tr("Browse…")))
                                .clicked()
                            {
                                let mut dlg =
                                    crate::app::native_dialog::file().set_title(tr("Folder"));
                                if !self.files.dir.is_empty() {
                                    dlg = dlg.set_directory(&self.files.dir);
                                }
                                if let Some(d) = dlg.pick_folder() {
                                    self.files.dir = verilume::file::display_path(&d);
                                }
                            }
                        });
                        ui.end_row();
                        ui.label(tr("File names"));
                        ui.add_enabled(
                            !self.files.open_only,
                            TextEdit::singleline(&mut self.files.names)
                                .desired_width(300.0)
                                .hint_text(tr("*.log *.txt (empty: all files)")),
                        )
                        .on_hover_text(tr(
                            "The names to search, with * and ? standing in for what you leave out. Separate several with a space, a comma or a semicolon.",
                        ));
                        ui.end_row();
                        ui.label(tr("Except"));
                        ui.add_enabled(
                            !self.files.open_only,
                            TextEdit::singleline(&mut self.files.except)
                                .desired_width(300.0)
                                .hint_text(tr("node_modules; *.min.js (empty: nothing kept out)")),
                        )
                        .on_hover_text(tr(
                            "Names to keep out, in the same way. A folder named here is not entered at all, which is how a vendor tree is left alone.",
                        ));
                        ui.end_row();
                        ui.label("");
                        ui.checkbox(&mut self.files.open_only, tr("Open tabs only"));
                        ui.end_row();
                        ui.label("");
                        ui.add_enabled(
                            !self.files.open_only,
                            egui::Checkbox::new(&mut self.files.recursive, tr("Include sub-folders")),
                        );
                        ui.end_row();
                    });
                ui.add_space(4.0);
                ui.horizontal(|ui| {
                    let ok = !self.search.query.pattern.is_empty()
                        && (self.files.open_only || !self.files.dir.trim().is_empty());
                    if ui.add_enabled(ok, egui::Button::new(tr("Find"))).clicked() {
                        go = true;
                    }
                    if ui.button(tr("Cancel")).clicked() {
                        close = true;
                    }
                });
            });
        if go {
            self.start_find_in_files();
        }
        if !open || close || ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
            self.files.open = false;
        }
    }

    pub(super) fn files_panel(&mut self, ui: &mut egui::Ui) {
        let font = FontId::monospace(self.settings.font_size.min(14.0));
        let mut close = false;
        let mut jump = None;
        let mut again = false;
        {
            let Some(r) = &self.files.results else { return };
            let g = r.data.lock().unwrap();
            ui.horizontal(|ui| {
                ui.strong(trf(
                    "{n} matches of “{p}” in {files} files",
                    &[
                        ("n", &fmt_count(g.hits.len() as u64)),
                        ("p", &r.query.pattern),
                        ("files", &fmt_count(g.files.len() as u64)),
                    ],
                ));
                ui.weak(trf(
                    "searched {done} of {total} files in {dir}",
                    &[
                        ("done", &fmt_count(g.searched as u64)),
                        ("total", &fmt_count(g.total as u64)),
                        ("dir", &verilume::file::display_path(&r.dir)),
                    ],
                ));
                if g.capped {
                    ui.label(trf(
                        "(stopped at {n})",
                        &[("n", &fmt_count(HITS_CAP as u64))],
                    ));
                }
                if g.files_capped {
                    ui.label(trf(
                        "(stopped listing at {n} files)",
                        &[("n", &fmt_count(find_files::MAX_FILES as u64))],
                    ));
                }
                if g.binary > 0 {
                    ui.weak(trf(
                        "{n} binary files skipped",
                        &[("n", &g.binary.to_string())],
                    ));
                }
                if g.excluded > 0 {
                    ui.weak(trf(
                        "{n} names were left out",
                        &[("n", &fmt_count(g.excluded as u64))],
                    ));
                }
                if !g.done {
                    let f = r.progress.fraction();
                    ui.add(
                        egui::ProgressBar::new(f)
                            .desired_width(140.0)
                            .text(format!("{:.0}%", f * 100.0)),
                    );
                    ui.ctx().request_repaint_after(Duration::from_millis(100));
                    if ui.small_button(tr("Cancel")).clicked() {
                        r.cancel.cancel();
                    }
                } else if let Some(t) = g.elapsed {
                    ui.label(format!("{} {:.2}s", tr("in"), t.as_secs_f64()));
                }
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if ui.small_button("×").clicked() {
                        close = true;
                    }
                    if ui.small_button(tr("Search again")).clicked() {
                        again = true;
                    }
                });
            });
            for e in g.errors.iter().take(3) {
                ui.colored_label(ui.visuals().error_fg_color, e);
            }
            // A rule that fits nothing is worth a line of its own: the search looks like it ran, and
            // the folder it was meant to skip is in the answer.
            for p in g.unused.iter().take(3) {
                ui.weak(trf("“{p}” took nothing away.", &[("p", p)]));
            }
            let row_h = ui.ctx().fonts_mut(|f| f.row_height(&font)) + 2.0;
            let n = g.hits.len();
            drop(g);
            let data = r.data.clone();
            let dir = r.dir.clone();
            // The hit opened last is marked and, when F4 moves on, kept in view.
            let cur = self.files.current.filter(|&c| c < n);
            let mut list = egui::ScrollArea::both().auto_shrink([false, false]);
            if let Some(y) = self
                .files
                .rows
                .offset(cur, row_h + ui.spacing().item_spacing.y)
            {
                list = list.vertical_scroll_offset(y);
            }
            let mut drawn = 0..0;
            let out = list.show_rows(ui, row_h, n, |ui, range| {
                drawn = range.clone();
                ui.style_mut().wrap_mode = Some(egui::TextWrapMode::Extend);
                let g = data.lock().unwrap();
                for i in range.start..range.end.min(g.hits.len()) {
                    let (f, h) = &g.hits[i];
                    let name = g.files[*f]
                        .strip_prefix(&dir)
                        .map(Path::to_path_buf)
                        .unwrap_or_else(|_| g.files[*f].clone());
                    let shown = verilume::file::display_path(&name);
                    super::fonts::note_missing(ui.ctx(), &font, &shown);
                    let job = hit_job(&shown, h, &font, ui.visuals());
                    if ui.selectable_label(cur == Some(i), job).clicked() {
                        jump = Some(i);
                    }
                }
            });
            self.files.rows.seen(drawn, out.inner_rect.height());
        }
        if let Some(i) = jump {
            self.open_files_hit(i);
        }
        if close {
            if let Some(r) = self.files.results.take() {
                r.cancel.cancel();
            }
        }
        if again {
            self.files.open = true;
        }
    }
}

fn hit_job(name: &str, h: &Hit, font: &FontId, v: &egui::Visuals) -> LayoutJob {
    let mut job = LayoutJob::default();
    let file = TextFormat {
        font_id: font.clone(),
        color: super::theme::role(
            Color32::from_rgb(90, 160, 220),
            super::theme::Tone::Info,
            v.dark_mode,
        ),
        ..Default::default()
    };
    let weak = TextFormat {
        font_id: font.clone(),
        color: v.weak_text_color(),
        ..Default::default()
    };
    let normal = TextFormat {
        font_id: font.clone(),
        color: v.text_color(),
        ..Default::default()
    };
    let hl = TextFormat {
        font_id: font.clone(),
        color: v.strong_text_color(),
        background: v.selection.bg_fill,
        ..Default::default()
    };
    job.append(name, 0.0, file);
    job.append(&format!(":{}  ", h.line), 0.0, weak);
    let (a, b) = h.mark;
    job.append(&h.text[..a], 0.0, normal.clone());
    job.append(&h.text[a..b], 0.0, hl);
    job.append(&h.text[b..], 0.0, normal);
    job
}
