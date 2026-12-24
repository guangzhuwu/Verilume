//! File → Workspace / Corpus manifest…: the files one manifest names, each with the word that
//! says how it stands against the folder now. The reader streams the manifest and stats every
//! path, so a folder of a million small files costs the walk and not the file opens; nothing
//! here writes unless the person presses Refresh, which runs the same in-place update the CLI
//! `workspace refresh` does. A row's path is a link: clicking it opens the file it names, or the
//! archive it lives in. When the manifest itself is missing, the window offers to build one from
//! a folder.

use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use egui::{FontId, TextEdit};

use verilume::file::display_path;
use verilume::jobs::{human_bytes, CancelToken};
use verilume::workspace::{
    refresh, write_index, Entry, IndexOpts, Manifest, RefreshOpts, Stamp, Status,
};

use super::filter_panel::fmt_count;
use super::i18n::{tr, trf};
use super::native_dialog;
use super::tasks::TaskOutcome;
use super::VerilumeApp;

/// Rows kept in memory. A manifest can name millions of files; the window lists the head of that
/// pile and says how many were left out. Counts below cover everything, not only what is shown.
const SHOWN: usize = 2000;

/// One file the manifest names, and the word that says how it stands against the folder now. The
/// words come from `verilume::workspace::Status`, not a new table, so a row reads the same as the
/// `workspace diff` CLI prints for the same condition.
pub(crate) struct Row {
    pub path: String,
    pub status: &'static str,
    pub size: u64,
}

#[derive(Default, Clone, Copy)]
pub(crate) struct RowCounts {
    pub same: u64,
    pub changed: u64,
    pub added: u64,
    pub removed: u64,
    pub missing: u64,
    pub unreadable: u64,
    pub total: u64,
}

/// What a worker turned a manifest into: the header's root, the rows, and either an answer or the
/// reason it stopped. Cancellation and a bad file share the shape so the caller has one arm.
pub(crate) struct Loaded {
    pub manifest: PathBuf,
    pub root: PathBuf,
    pub rows: Vec<Row>,
    pub counts: RowCounts,
    pub truncated: bool,
    pub cancelled: bool,
    pub read_error: Option<String>,
    /// When the worker built a fresh manifest, its destination path; the caller opens it.
    pub wrote_index: Option<PathBuf>,
    /// Set when the worker ran `workspace::refresh`: the manifest on disk has been replaced and
    /// the rows are what moved, not the whole folder.
    pub refreshed: bool,
}

#[derive(Default)]
pub(crate) struct WorkspaceUi {
    pub open: bool,
    /// The manifest path as typed or picked. Kept as a String so a person can paste one.
    pub manifest: String,
    /// What the last successful read reported as the manifest's own root.
    pub root: Option<PathBuf>,
    pub rows: Vec<Row>,
    pub counts: RowCounts,
    pub note: String,
    pub error: Option<String>,
    /// Set when the manifest is not there, so the window offers to build one from a folder.
    pub offer_index: bool,
    pub busy: bool,
    pub task: Option<u64>,
    pub focus: bool,
    pub loaded: bool,
    pub truncated: bool,
    /// True when the list came from a refresh, so only the paths that moved are shown. Cleared by
    /// any new load or index.
    pub refreshed: bool,
}

impl VerilumeApp {
    pub(crate) fn open_workspace_window(&mut self) {
        self.ws_win.open = true;
        self.ws_win.focus = true;
    }

    /// Starts a worker that opens the manifest, then stats every file it names. A missing manifest
    /// short-circuits to the error and the offer to index; the file is never opened.
    pub(crate) fn start_workspace_load(&mut self) {
        if self.ws_win.busy {
            return;
        }
        let path = PathBuf::from(self.ws_win.manifest.trim());
        if path.as_os_str().is_empty() {
            self.ws_win.error = Some(tr("Name a manifest first.").into());
            self.ws_win.offer_index = false;
            return;
        }
        if !path.is_file() {
            self.ws_win.error = Some(trf(
                "The manifest is not there: {path}",
                &[("path", &display_path(&path))],
            ));
            self.ws_win.offer_index = true;
            self.ws_win.loaded = false;
            self.ws_win.rows.clear();
            self.ws_win.counts = RowCounts::default();
            self.ws_win.root = None;
            self.ws_win.note = String::new();
            return;
        }
        self.ws_win.error = None;
        self.ws_win.offer_index = false;
        self.ws_win.loaded = false;
        self.ws_win.refreshed = false;
        self.ws_win.note = String::new();
        self.ws_win.rows.clear();
        self.ws_win.counts = RowCounts::default();
        self.ws_win.truncated = false;
        self.ws_win.busy = true;
        let p = path.clone();
        self.ws_win.task = Some(self.spawn_task(
            tr("Read workspace manifest").into(),
            move |_progress, cancel| TaskOutcome::Workspace(Box::new(read_manifest(&p, cancel))),
        ));
    }

    pub(crate) fn on_workspace_done(&mut self, l: Loaded) {
        self.ws_win.busy = false;
        self.ws_win.task = None;
        if let Some(dest) = &l.wrote_index {
            self.ws_win.manifest = display_path(dest);
            self.ws_win.error = None;
            self.ws_win.offer_index = false;
            self.start_workspace_load();
            return;
        }
        if let Some(msg) = l.read_error {
            self.ws_win.error = Some(msg);
            self.ws_win.loaded = false;
            self.ws_win.refreshed = false;
            return;
        }
        self.ws_win.manifest = display_path(&l.manifest);
        self.ws_win.root = Some(l.root.clone());
        self.ws_win.rows = l.rows;
        self.ws_win.counts = l.counts;
        self.ws_win.truncated = l.truncated;
        self.ws_win.loaded = true;
        self.ws_win.refreshed = l.refreshed;
        self.ws_win.note = summary(&l.counts, l.truncated, l.cancelled, l.refreshed);
    }

    /// Native folder picker, then a worker that writes a manifest beside it and reopens the window
    /// on the fresh file. The guard on the writer's side lives in `write_index`, not here.
    pub(crate) fn workspace_index_folder(&mut self) {
        if self.ws_win.busy {
            return;
        }
        let dlg = native_dialog::file().set_title(tr("Folder"));
        let Some(dir) = dlg.pick_folder() else {
            return;
        };
        let name = dir
            .file_name()
            .map(|s| s.to_string_lossy().to_string())
            .unwrap_or_else(|| "workspace".into());
        let dest = dir.with_file_name(format!("{name}.verilume.jsonl"));
        self.ws_win.error = None;
        self.ws_win.offer_index = false;
        self.ws_win.busy = true;
        self.ws_win.rows.clear();
        self.ws_win.counts = RowCounts::default();
        self.ws_win.note = String::new();
        self.ws_win.loaded = false;
        self.ws_win.refreshed = false;
        let d = dir.clone();
        let t = dest.clone();
        self.ws_win.task = Some(
            self.spawn_task(tr("Index a folder").into(), move |_progress, cancel| {
                TaskOutcome::Workspace(Box::new(index_folder(&d, &t, cancel)))
            }),
        );
    }

    /// Rewrite the manifest to match the folder and list only the paths that moved. A manifest
    /// whose file went missing between browse and refresh takes the same error path as Load; a
    /// refresh the person cancels is refused by `workspace::refresh` and the manifest on disk is
    /// left alone, so no temporary file lingers either.
    pub(crate) fn workspace_refresh(&mut self) {
        if self.ws_win.busy {
            return;
        }
        let path = PathBuf::from(self.ws_win.manifest.trim());
        if path.as_os_str().is_empty() {
            self.ws_win.error = Some(tr("Name a manifest first.").into());
            self.ws_win.offer_index = false;
            return;
        }
        if !path.is_file() {
            self.ws_win.error = Some(trf(
                "The manifest is not there: {path}",
                &[("path", &display_path(&path))],
            ));
            self.ws_win.offer_index = true;
            self.ws_win.loaded = false;
            self.ws_win.refreshed = false;
            self.ws_win.rows.clear();
            self.ws_win.counts = RowCounts::default();
            self.ws_win.root = None;
            self.ws_win.note = String::new();
            return;
        }
        self.ws_win.error = None;
        self.ws_win.offer_index = false;
        self.ws_win.loaded = false;
        self.ws_win.refreshed = false;
        self.ws_win.note = String::new();
        self.ws_win.rows.clear();
        self.ws_win.counts = RowCounts::default();
        self.ws_win.truncated = false;
        self.ws_win.busy = true;
        let p = path.clone();
        self.ws_win.task = Some(self.spawn_task(
            tr("Refresh workspace manifest").into(),
            move |_progress, cancel| TaskOutcome::Workspace(Box::new(refresh_manifest(&p, cancel))),
        ));
    }

    /// Opens the file one row names. The row's path is relative to the manifest's root, and the
    /// root was resolved when the manifest was read, so the join here does no more work than the
    /// CLI's own `root/path` in `workspace diff`.
    pub(crate) fn open_workspace_row(&mut self, idx: usize) {
        let Some(root) = self.ws_win.root.clone() else {
            return;
        };
        let Some(row) = self.ws_win.rows.get(idx) else {
            return;
        };
        let abs = root.join(&row.path);
        self.open_path(abs);
    }

    pub(super) fn workspace_window(&mut self, ctx: &egui::Context) {
        if !self.ws_win.open {
            return;
        }
        let mut open = true;
        let mut load = false;
        let mut stop = false;
        let mut browse = false;
        let mut index = false;
        let mut refresh = false;
        let mut pick: Option<usize> = None;
        let font = FontId::monospace(self.settings.font_size.min(14.0));
        egui::Window::new(tr("Workspace / Corpus"))
            .id(egui::Id::new("workspace-window"))
            .open(&mut open)
            .default_size([760.0, 520.0])
            .show(ctx, |ui| {
                egui::Grid::new("workspace")
                    .num_columns(3)
                    .spacing([8.0, 6.0])
                    .show(ui, |ui| {
                        ui.label(tr("Manifest"));
                        let r = ui.add(
                            TextEdit::singleline(&mut self.ws_win.manifest)
                                .desired_width(470.0)
                                .hint_text(tr("a workspace manifest")),
                        );
                        if self.ws_win.focus {
                            r.request_focus();
                            self.ws_win.focus = false;
                        }
                        if r.lost_focus() && ui.input(|x| x.key_pressed(egui::Key::Enter)) {
                            load = true;
                        }
                        if ui.button(tr("Browse…")).clicked() {
                            browse = true;
                        }
                        ui.end_row();
                    });
                ui.add_space(4.0);
                ui.horizontal(|ui| {
                    let idle = !self.ws_win.busy;
                    if ui
                        .add_enabled(
                            idle && !self.ws_win.manifest.trim().is_empty(),
                            egui::Button::new(tr("Load")),
                        )
                        .clicked()
                    {
                        load = true;
                    }
                    if ui
                        .add_enabled(
                            idle && !self.ws_win.manifest.trim().is_empty(),
                            egui::Button::new(tr("Refresh")),
                        )
                        .on_hover_text(tr(
                            "Update the manifest from the folder and list only what moved.",
                        ))
                        .clicked()
                    {
                        refresh = true;
                    }
                    if self.ws_win.busy {
                        if ui.button(tr("Cancel")).clicked() {
                            stop = true;
                        }
                        ui.spinner();
                        ui.label(tr("Reading the manifest…"));
                    }
                    if self.ws_win.offer_index && ui.button(tr("Index a folder…")).clicked() {
                        index = true;
                    }
                });
                if let Some(e) = &self.ws_win.error {
                    let fg = ui.visuals().error_fg_color;
                    ui.colored_label(fg, e);
                }
                if !self.ws_win.note.is_empty() {
                    ui.weak(&self.ws_win.note);
                }
                if let Some(root) = &self.ws_win.root {
                    ui.weak(trf("Root: {path}", &[("path", &display_path(root))]));
                }
                ui.separator();
                egui::ScrollArea::vertical()
                    .auto_shrink([false, false])
                    .show(ui, |ui| {
                        self.workspace_rows(ui, &font, &mut pick);
                    });
            });
        if browse {
            let dlg = native_dialog::file().set_title(tr("Manifest"));
            if let Some(p) = dlg.pick_file() {
                self.ws_win.manifest = display_path(&p);
                self.ws_win.error = None;
                self.ws_win.offer_index = false;
                self.ws_win.loaded = false;
            }
        }
        if load {
            self.start_workspace_load();
        }
        if stop {
            if let Some(id) = self.ws_win.task {
                if let Some(t) = self.tasks.iter().find(|t| t.id == id) {
                    t.cancel.cancel();
                }
            }
        }
        if index {
            self.workspace_index_folder();
        }
        if refresh {
            self.workspace_refresh();
        }
        if let Some(i) = pick {
            self.open_workspace_row(i);
        }
        if !open || ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
            self.ws_win.open = false;
        }
    }

    fn workspace_rows(&mut self, ui: &mut egui::Ui, font: &FontId, pick: &mut Option<usize>) {
        if self.ws_win.busy {
            ui.weak(tr("Reading the manifest…"));
            return;
        }
        if !self.ws_win.loaded {
            ui.weak(tr("Nothing to show yet. Name a manifest and press Load."));
            return;
        }
        let rows = std::mem::take(&mut self.ws_win.rows);
        let root = self.ws_win.root.clone();
        egui::Grid::new("workspace-rows")
            .num_columns(3)
            .spacing([8.0, 2.0])
            .show(ui, |ui| {
                ui.label(tr("Status"));
                ui.label(tr("Path"));
                ui.label(tr("Size"));
                ui.end_row();
                for (i, r) in rows.iter().enumerate() {
                    ui.label(egui::RichText::new(r.status).font(font.clone()));
                    let tip = root
                        .as_ref()
                        .map(|rt| display_path(&rt.join(&r.path)))
                        .unwrap_or_default();
                    let name = ui
                        .add(
                            egui::Label::new(egui::RichText::new(&r.path).font(font.clone()))
                                .truncate()
                                .sense(egui::Sense::click()),
                        )
                        .on_hover_text(tip);
                    if name.clicked() {
                        *pick = Some(i);
                    }
                    ui.label(egui::RichText::new(human_bytes(r.size)).font(font.clone()));
                    ui.end_row();
                }
            });
        self.ws_win.rows = rows;
    }
}

/// Open the manifest, walk every entry, and stat each one against the header's root. A manifest
/// that cannot be read, a folder that has moved, and a run the person cancelled all come back as
/// the same `Loaded` shape so the caller has one arm to write.
fn read_manifest(path: &Path, cancel: &CancelToken) -> Loaded {
    let empty = Loaded {
        manifest: path.to_path_buf(),
        root: PathBuf::new(),
        rows: Vec::new(),
        counts: RowCounts::default(),
        truncated: false,
        cancelled: false,
        read_error: None,
        wrote_index: None,
        refreshed: false,
    };
    let mut m = match Manifest::open(path) {
        Ok(m) => m,
        Err(e) => {
            return Loaded {
                read_error: Some(e.to_string()),
                ..empty
            }
        }
    };
    let root = m.root();
    let mut rows: Vec<Row> = Vec::new();
    let mut counts = RowCounts::default();
    let mut truncated = false;
    let mut cancelled = false;
    loop {
        if cancel.is_cancelled() {
            cancelled = true;
            break;
        }
        match m.next_entry() {
            Ok(None) => break,
            Ok(Some(entry)) => {
                counts.total += 1;
                let (status, size) = stat_row(&root, &entry);
                match status {
                    "same" => counts.same += 1,
                    "changed" => counts.changed += 1,
                    "missing" => counts.missing += 1,
                    _ => counts.unreadable += 1,
                }
                if rows.len() < SHOWN {
                    rows.push(Row {
                        path: entry.path,
                        status,
                        size,
                    });
                } else {
                    truncated = true;
                }
            }
            Err(e) => {
                return Loaded {
                    read_error: Some(e.to_string()),
                    root,
                    rows,
                    counts,
                    truncated,
                    cancelled,
                    manifest: path.to_path_buf(),
                    wrote_index: None,
                    refreshed: false,
                }
            }
        }
    }
    Loaded {
        manifest: path.to_path_buf(),
        root,
        rows,
        counts,
        truncated,
        cancelled,
        read_error: None,
        wrote_index: None,
        refreshed: false,
    }
}

/// One path of the index, weighed against the folder: the same comparison `workspace diff` runs
/// when it decides `same`, `changed`, `missing`, or `unreadable`, taken from the size and the
/// modification time recorded in the manifest. A folder that sits where a file was is `missing`.
fn stat_row(root: &Path, entry: &Entry) -> (&'static str, u64) {
    let abs = root.join(&entry.path);
    match fs::metadata(&abs) {
        Ok(md) if !md.is_file() => ("missing", 0),
        Ok(md) => {
            let now = Stamp::of(&md);
            let st = if entry.stamp().differs(&now) {
                "changed"
            } else {
                "same"
            };
            (st, md.len())
        }
        Err(e) if e.kind() == io::ErrorKind::NotFound => ("missing", 0),
        Err(_) => ("unreadable", 0),
    }
}

/// Turn a `Status` into the same word the CLI prints. `OverLimit` maps to `over_limit`, which is
/// how serde's snake_case spelling of the variant appears in a `--json` report, so a script and the
/// window agree on the string.
fn status_word(s: Status) -> &'static str {
    match s {
        Status::Added => "added",
        Status::Removed => "removed",
        Status::Changed => "changed",
        Status::Same => "same",
        Status::Unreadable => "unreadable",
        Status::OverLimit => "over_limit",
        Status::Missing => "missing",
    }
}

/// Rewrite the manifest in place and describe what the folder did meanwhile. The writer's temp
/// path is what `workspace::refresh` removes on a cancelled or failed run, so no `.tmp` name
/// lingers in the folder after the worker returns, and an interrupted refresh leaves the old
/// manifest usable. Cancelled runs never reach the caller as `refreshed`; the error branch takes
/// over and the window keeps showing the previous list.
fn refresh_manifest(path: &Path, cancel: &CancelToken) -> Loaded {
    let opts = RefreshOpts::new(cancel);
    match refresh(path, &opts) {
        Ok(diff) => {
            let total = diff
                .same
                .saturating_add(diff.changed)
                .saturating_add(diff.added)
                .saturating_add(diff.removed)
                .saturating_add(diff.missing)
                .saturating_add(diff.unreadable)
                .saturating_add(diff.over_limit);
            let counts = RowCounts {
                same: diff.same,
                changed: diff.changed,
                added: diff.added,
                removed: diff.removed,
                missing: diff.missing,
                unreadable: diff.unreadable,
                total,
            };
            let mut rows: Vec<Row> = Vec::new();
            let mut truncated = diff.truncated;
            for ch in diff.rows.into_iter() {
                if rows.len() >= SHOWN {
                    truncated = true;
                    break;
                }
                let size = ch
                    .to
                    .as_ref()
                    .or(ch.from.as_ref())
                    .map(|s| s.size)
                    .unwrap_or(0);
                rows.push(Row {
                    path: ch.path,
                    status: status_word(ch.status),
                    size,
                });
            }
            Loaded {
                manifest: path.to_path_buf(),
                root: diff.root,
                rows,
                counts,
                truncated,
                cancelled: false,
                read_error: None,
                wrote_index: None,
                refreshed: true,
            }
        }
        Err(e) => Loaded {
            manifest: path.to_path_buf(),
            root: PathBuf::new(),
            rows: Vec::new(),
            counts: RowCounts::default(),
            truncated: false,
            cancelled: e.kind() == io::ErrorKind::Interrupted,
            read_error: Some(e.to_string()),
            wrote_index: None,
            refreshed: false,
        },
    }
}

/// Build a fresh manifest for a folder and hand the caller the path so it can be read back.
fn index_folder(dir: &Path, dest: &Path, cancel: &CancelToken) -> Loaded {
    let opts = IndexOpts {
        names: &[],
        except: &[],
        hidden: false,
        max_files: None,
        cancel,
    };
    match write_index(dir, dest, &opts) {
        Ok(_) => Loaded {
            manifest: dest.to_path_buf(),
            root: dir.to_path_buf(),
            rows: Vec::new(),
            counts: RowCounts::default(),
            truncated: false,
            cancelled: false,
            read_error: None,
            wrote_index: Some(dest.to_path_buf()),
            refreshed: false,
        },
        Err(e) => Loaded {
            manifest: dest.to_path_buf(),
            root: dir.to_path_buf(),
            rows: Vec::new(),
            counts: RowCounts::default(),
            truncated: false,
            cancelled: false,
            read_error: Some(e.to_string()),
            wrote_index: None,
            refreshed: false,
        },
    }
}

/// One line under the buttons: what the manifest said, and whether the list stopped early. The
/// words mirror the row column so a person reads them the same way in the CLI and here. A refresh
/// adds one more sentence, because the rows below show only the paths that moved, not the whole
/// folder the counts speak for.
fn summary(counts: &RowCounts, truncated: bool, cancelled: bool, refreshed: bool) -> String {
    let mut s = trf(
        "{total} files: {same} same, {changed} changed, {added} added, \
         {removed} removed, {missing} missing, {unreadable} unreadable.",
        &[
            ("total", &fmt_count(counts.total)),
            ("same", &fmt_count(counts.same)),
            ("changed", &fmt_count(counts.changed)),
            ("added", &fmt_count(counts.added)),
            ("removed", &fmt_count(counts.removed)),
            ("missing", &fmt_count(counts.missing)),
            ("unreadable", &fmt_count(counts.unreadable)),
        ],
    );
    if refreshed {
        s.push(' ');
        s.push_str(tr("After a refresh, only the paths that moved are listed."));
    }
    if truncated {
        s.push(' ');
        s.push_str(&trf(
            "Only the first {n} rows are listed; the counts cover everything.",
            &[("n", &fmt_count(SHOWN as u64))],
        ));
    }
    if cancelled {
        s.push(' ');
        s.push_str(tr(
            "Stopped while it read: the counts cover what it reached.",
        ));
    }
    s
}
