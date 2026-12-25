//! File → Workspace / Corpus manifest…: the files one manifest names, each with the word that
//! says how it stands against the folder now. The reader streams the manifest and stats every
//! path, so a folder of a million small files costs the walk and not the file opens; nothing
//! here writes unless the person presses Refresh, which runs the same in-place update the CLI
//! `workspace refresh` does. Diff… compares the manifest with a second one, the way the CLI's
//! `workspace diff A B` does, and writes neither file. A row's path is a link: clicking it opens
//! the file it names, or the archive it lives in. When the manifest itself is missing, the window
//! offers to build one from a folder.

use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use egui::{FontId, TextEdit};

use verilume::file::display_path;
use verilume::jobs::{human_bytes, CancelToken};
use verilume::workspace::{
    diff_manifests, refresh, write_index, Diff, Entry, IndexOpts, Manifest, RefreshOpts, Stamp,
    Status, DEFAULT_LIMIT,
};

use super::filter_panel::fmt_count;
use super::folder_tree::How;
use super::i18n::{tr, trf};
use super::native_dialog;
use super::tasks::TaskOutcome;
use super::workspace_audit::AuditScope;
use super::workspace_plan::Pending;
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
    /// Set when the worker rewrote the manifest or compared it with another one, so the rows are
    /// what moved rather than the whole folder.
    pub moved_only: bool,
    /// When the worker compared the current manifest with another, that other path; the window
    /// shows it beside the root so a person knows which pair the counts describe.
    pub against: Option<PathBuf>,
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
    /// True when the list came from a refresh or a diff, so only the paths that moved are shown.
    /// Cleared by any new load or index.
    pub moved_only: bool,
    /// The other manifest the last diff compared with; shown under Root when the list came from
    /// a diff and cleared on every other action.
    pub against: Option<PathBuf>,
    /// Chosen rows, in the order they were taken rather than the order of the list, which is how
    /// the side bar keeps a choice too. Row indexes, because the rows themselves are rebuilt by
    /// every read and an index is what the drawn list can point back at.
    pub sel: Vec<usize>,
    /// The row a shift-click extends from, as the side bar does.
    pub anchor: Option<usize>,
    /// A plan shown to the person and waiting for Apply or Discard. Nothing happens before it.
    pub plan: Option<Pending>,
    /// The last audit's answer, with the filter it is being read under. Cleared whenever the list
    /// it describes is replaced, because its rows name files the window no longer shows.
    pub audit: Option<super::workspace_audit::Audit>,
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
            self.ws_win.moved_only = false;
            self.forget_workspace_list();
            self.ws_win.rows.clear();
            self.ws_win.counts = RowCounts::default();
            self.ws_win.root = None;
            self.ws_win.note = String::new();
            return;
        }
        self.ws_win.error = None;
        self.ws_win.offer_index = false;
        self.ws_win.loaded = false;
        self.ws_win.moved_only = false;
        self.forget_workspace_list();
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
            self.ws_win.moved_only = false;
            self.forget_workspace_list();
            return;
        }
        self.ws_win.manifest = display_path(&l.manifest);
        self.ws_win.root = Some(l.root.clone());
        // The list is about to be a different list, so the indexes a choice was made of mean
        // something else now. The worker's own `against` is written back a few lines below.
        self.forget_workspace_list();
        self.ws_win.rows = l.rows;
        self.ws_win.counts = l.counts;
        self.ws_win.truncated = l.truncated;
        self.ws_win.loaded = true;
        self.ws_win.moved_only = l.moved_only;
        self.ws_win.against = l.against.clone();
        self.ws_win.note = summary(
            &l.counts,
            l.truncated,
            l.cancelled,
            l.moved_only,
            l.against.is_some(),
        );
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
        self.ws_win.moved_only = false;
        self.forget_workspace_list();
        let d = dir.clone();
        let t = dest.clone();
        self.ws_win.task = Some(
            self.spawn_task(tr("Index a folder").into(), move |_progress, cancel| {
                TaskOutcome::Workspace(Box::new(index_folder(&d, &t, cancel)))
            }),
        );
    }

    /// The manifest named in the field, or the reason the window cannot act on it. Refresh and Diff
    /// both read it before they spawn, so a blank name and a file that went missing share one
    /// message and one reset here rather than repeating it in each action.
    pub(crate) fn workspace_manifest_path(&mut self) -> Option<PathBuf> {
        let path = PathBuf::from(self.ws_win.manifest.trim());
        if path.as_os_str().is_empty() {
            self.ws_win.error = Some(tr("Name a manifest first.").into());
            self.ws_win.offer_index = false;
            return None;
        }
        if !path.is_file() {
            self.ws_win.error = Some(trf(
                "The manifest is not there: {path}",
                &[("path", &display_path(&path))],
            ));
            self.ws_win.offer_index = true;
            self.ws_win.loaded = false;
            self.ws_win.moved_only = false;
            self.forget_workspace_list();
            self.ws_win.rows.clear();
            self.ws_win.counts = RowCounts::default();
            self.ws_win.root = None;
            self.ws_win.note = String::new();
            return None;
        }
        Some(path)
    }

    /// Shared tail of Refresh and Diff: drop the old list, then let the worker either rewrite the
    /// manifest from the folder or compare it with a second one. Both answers list only the paths
    /// that moved, so the only difference is whether the window names the other manifest.
    fn start_workspace_compare(&mut self, path: PathBuf, other: Option<PathBuf>) {
        self.ws_win.error = None;
        self.ws_win.offer_index = false;
        self.ws_win.loaded = false;
        self.ws_win.moved_only = false;
        self.forget_workspace_list();
        self.ws_win.note = String::new();
        self.ws_win.rows.clear();
        self.ws_win.counts = RowCounts::default();
        self.ws_win.truncated = false;
        self.ws_win.busy = true;
        let p = path.clone();
        let id = match other {
            Some(o) => {
                let label = tr("Diff workspace manifest").into();
                self.spawn_task(label, move |_progress, cancel| {
                    TaskOutcome::Workspace(Box::new(diff_against_manifest(&p, &o, cancel)))
                })
            }
            None => {
                let label = tr("Refresh workspace manifest").into();
                self.spawn_task(label, move |_progress, cancel| {
                    TaskOutcome::Workspace(Box::new(refresh_manifest(&p, cancel)))
                })
            }
        };
        self.ws_win.task = Some(id);
    }

    /// Rewrite the manifest to match the folder and list only the paths that moved. A manifest
    /// whose file went missing between browse and refresh takes the same error path as Load; a
    /// refresh the person cancels is refused by `workspace::refresh` and the manifest on disk is
    /// left alone, so no temporary file lingers either.
    pub(crate) fn workspace_refresh(&mut self) {
        if self.ws_win.busy {
            return;
        }
        let Some(path) = self.workspace_manifest_path() else {
            return;
        };
        self.start_workspace_compare(path, None);
    }

    /// Native file picker for the second manifest, then the read-only comparison. The walk is
    /// split out so a self-test can diff two manifests it wrote without a dialog on screen.
    pub(crate) fn workspace_diff_against(&mut self) {
        if self.ws_win.busy {
            return;
        }
        let Some(path) = self.workspace_manifest_path() else {
            return;
        };
        let dlg = native_dialog::file().set_title(tr("Newer manifest"));
        let Some(other) = dlg.pick_file() else {
            return;
        };
        self.start_workspace_compare(path, Some(other));
    }

    /// Compare with a manifest whose path is already known: the same walk the picker starts, for
    /// the self-test and any caller that resolved the second file elsewhere.
    pub(crate) fn workspace_diff_with(&mut self, other: PathBuf) {
        if self.ws_win.busy {
            return;
        }
        let Some(path) = self.workspace_manifest_path() else {
            return;
        };
        self.start_workspace_compare(path, Some(other));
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

    /// Chooses one row of the list, the way the side bar does: a plain click holds that row alone,
    /// a command click adds or drops it, a shift click takes the run from the anchor. The choice is
    /// kept as row indexes in the order it was taken, because a plan reads the rows back out of the
    /// list and the person's order is what the preview should match.
    pub(crate) fn choose_workspace_row(&mut self, idx: usize, how: How) {
        if self.ws_win.rows.get(idx).is_some() {
            match how {
                How::One => {
                    self.ws_win.sel = vec![idx];
                    self.ws_win.anchor = Some(idx);
                }
                How::Add => {
                    let at = self.ws_win.sel.iter().position(|x| *x == idx);
                    match at {
                        Some(i) => {
                            self.ws_win.sel.remove(i);
                        }
                        None => self.ws_win.sel.push(idx),
                    }
                    self.ws_win.anchor = Some(idx);
                }
                How::Range => {
                    let from = self.ws_win.anchor;
                    match from {
                        Some(from) => {
                            let (lo, hi) = (from.min(idx), from.max(idx));
                            self.ws_win.sel = (lo..=hi).collect();
                        }
                        None => {
                            self.ws_win.sel = vec![idx];
                            self.ws_win.anchor = Some(idx);
                        }
                    }
                }
            }
        }
        // A choice is a claim about the list as drawn. Once it changes, any plan built from the
        // older claim has to go, or the preview would name files the person no longer chose.
        self.ws_win.plan = None;
    }

    /// Forgets everything that was true of the list the window no longer shows: the choice, any
    /// plan waiting on it, and the second manifest a diff named. Every action that replaces the
    /// list calls this, because a row index left over from the previous manifest would otherwise
    /// open a different file under the same number.
    pub(crate) fn forget_workspace_list(&mut self) {
        self.ws_win.against = None;
        self.ws_win.sel.clear();
        self.ws_win.anchor = None;
        self.ws_win.plan = None;
        self.ws_win.audit = None;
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
        let mut diff = false;
        let mut plan = false;
        let mut seek = false;
        let mut write = false;
        let mut rename = false;
        let mut dupes_sel = false;
        let mut audit_sel = false;
        let mut audit_all = false;
        let mut pick: Option<(usize, How)> = None;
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
                ui.horizontal_wrapped(|ui| {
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
                    if ui
                        .add_enabled(
                            idle && !self.ws_win.manifest.trim().is_empty(),
                            egui::Button::new(tr("Diff…")),
                        )
                        .on_hover_text(tr(
                            "Compare the manifest with another and list only what moved, \
                             without writing either file.",
                        ))
                        .clicked()
                    {
                        diff = true;
                    }
                    if ui
                        .add_enabled(
                            idle && !self.ws_win.sel.is_empty(),
                            egui::Button::new(tr("Open selection")),
                        )
                        .on_hover_text(tr(
                            "Show what opening the chosen files would do, then open them \
                             from the preview.",
                        ))
                        .clicked()
                    {
                        plan = true;
                    }
                    if ui
                        .add_enabled(
                            idle && !self.ws_win.sel.is_empty(),
                            egui::Button::new(tr("Search selection")),
                        )
                        .on_hover_text(tr(
                            "Show which files a search would cover, then type the pattern \
                             in Find in Files.",
                        ))
                        .clicked()
                    {
                        seek = true;
                    }
                    if ui
                        .add_enabled(
                            idle && !self.ws_win.sel.is_empty(),
                            egui::Button::new(tr("Replace selection")),
                        )
                        .on_hover_text(tr(
                            "Show which files a replace would reach, then type the search and \
                             the text in Replace in files.",
                        ))
                        .clicked()
                    {
                        write = true;
                    }
                    if ui
                        .add_enabled(
                            idle && !self.ws_win.sel.is_empty(),
                            egui::Button::new(tr("Rename selection")),
                        )
                        .on_hover_text(tr(
                            "Show what renaming would reach, then set the rule in Rename files.",
                        ))
                        .clicked()
                    {
                        rename = true;
                    }
                    if ui
                        .add_enabled(
                            idle && !self.ws_win.sel.is_empty(),
                            egui::Button::new(tr("Find duplicates in selection")),
                        )
                        .on_hover_text(tr(
                            "Show which chosen files hold the same bytes, without changing any of \
                             them.",
                        ))
                        .clicked()
                    {
                        dupes_sel = true;
                    }
                    if self.ws_win.busy {
                        if ui.button(tr("Cancel")).clicked() {
                            stop = true;
                        }
                        ui.spinner();
                        ui.label(tr("Reading the manifest…"));
                    }
                    // Audits are asked for in the same breath as the plans, because the question
                    // "what is wrong in these files" is what a person asks after choosing them.
                    if ui
                        .add_enabled(
                            idle && !self.ws_win.sel.is_empty(),
                            egui::Button::new(tr("Audit selection")),
                        )
                        .on_hover_text(tr(
                            "Open each chosen file and report what is wrong in it, without \
                             changing anything.",
                        ))
                        .clicked()
                    {
                        audit_sel = true;
                    }
                    if ui
                        .add_enabled(
                            idle && !self.ws_win.manifest.trim().is_empty(),
                            egui::Button::new(tr("Audit workspace")),
                        )
                        .on_hover_text(trf(
                            "Open the files this manifest names, up to {n}, and report what is \
                             wrong in each one.",
                            &[("n", &fmt_count(super::workspace_audit::AUDIT_MAX))],
                        ))
                        .clicked()
                    {
                        audit_all = true;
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
                if let Some(other) = &self.ws_win.against {
                    ui.weak(trf(
                        "Against: {path} (the older side is the manifest above)",
                        &[("path", &display_path(other))],
                    ));
                }
                ui.separator();
                let note = self.workspace_selection_note();
                if !note.is_empty() {
                    ui.weak(note);
                }
                self.workspace_plan_block(ui);
                // The audit comes before the list because it is the shorter answer: a person who
                // asked what is wrong reads that first, then scrolls for the files themselves.
                self.workspace_audit_block(ui, &font);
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
                self.ws_win.moved_only = false;
                self.forget_workspace_list();
                self.ws_win.rows.clear();
                self.ws_win.counts = RowCounts::default();
                self.ws_win.root = None;
                self.ws_win.note = String::new();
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
        if diff {
            self.workspace_diff_against();
        }
        if plan {
            self.plan_workspace_open();
        }
        if seek {
            self.plan_workspace_search();
        }
        if write {
            self.plan_workspace_replace();
        }
        if rename {
            self.plan_workspace_rename();
        }
        if dupes_sel {
            self.plan_workspace_duplicates();
        }
        if audit_sel {
            self.workspace_audit(AuditScope::Selection);
        }
        if audit_all {
            self.workspace_audit(AuditScope::Everything);
        }
        if let Some((i, how)) = pick {
            self.choose_workspace_row(i, how);
            if how == How::One {
                self.open_workspace_row(i);
            }
        }
        if !open || ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
            self.ws_win.open = false;
        }
    }

    fn workspace_rows(
        &mut self,
        ui: &mut egui::Ui,
        font: &FontId,
        pick: &mut Option<(usize, How)>,
    ) {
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
        // The choice is a set of indexes, looked up once per drawn row: scanning the list for
        // each row would be a square per frame, and both lists can hold a few thousand rows.
        let sel: std::collections::HashSet<usize> = self.ws_win.sel.iter().copied().collect();
        egui::Grid::new("workspace-rows")
            .num_columns(3)
            .spacing([8.0, 2.0])
            .show(ui, |ui| {
                ui.label(tr("Status"));
                ui.label(tr("Path"));
                ui.label(tr("Size"));
                ui.end_row();
                let (cmd, shift) = ui.input(|i| (i.modifiers.command, i.modifiers.shift));
                for (i, r) in rows.iter().enumerate() {
                    ui.label(egui::RichText::new(r.status).font(font.clone()));
                    let tip = root
                        .as_ref()
                        .map(|rt| display_path(&rt.join(&r.path)))
                        .unwrap_or_default();
                    // A chosen row wears the side bar's own selected fill, so the two lists say the
                    // same thing about a choice with one visual rather than two.
                    let name = ui
                        .add(
                            egui::Button::selectable(
                                sel.contains(&i),
                                egui::RichText::new(&r.path).font(font.clone()),
                            )
                            .truncate(),
                        )
                        .on_hover_text(tip);
                    if name.clicked() {
                        let how = if shift {
                            How::Range
                        } else if cmd {
                            How::Add
                        } else {
                            How::One
                        };
                        *pick = Some((i, how));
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
        moved_only: false,
        against: None,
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
                    moved_only: false,
                    against: None,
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
        moved_only: false,
        against: None,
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

/// Turn the rows a comparison produced into the window's list. `refresh` and `diff_manifests` both
/// hand back a `Diff`, and in both cases `rows` holds only the paths that moved, which is why the
/// caller sets `moved_only`. The size column prefers the newer stamp so a person sees what the
/// folder or the second manifest now says, falling back to the older one for a removed path.
fn moved_rows(diff: &Diff) -> (Vec<Row>, RowCounts, bool) {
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
    for ch in diff.rows.iter() {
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
            path: ch.path.clone(),
            status: status_word(ch.status),
            size,
        });
    }
    (rows, counts, truncated)
}

/// Rewrite the manifest in place and describe what the folder did meanwhile. The writer's temp
/// path is what `workspace::refresh` removes on a cancelled or failed run, so no `.tmp` name
/// lingers in the folder after the worker returns, and an interrupted refresh leaves the old
/// manifest usable. Cancelled runs never reach the caller as `moved_only`; the error branch takes
/// over and the window keeps showing the previous list.
fn refresh_manifest(path: &Path, cancel: &CancelToken) -> Loaded {
    match refresh(path, &RefreshOpts::new(cancel)) {
        Ok(diff) => {
            let (rows, counts, truncated) = moved_rows(&diff);
            let root = diff.root;
            Loaded {
                manifest: path.to_path_buf(),
                root,
                rows,
                counts,
                truncated,
                cancelled: false,
                read_error: None,
                wrote_index: None,
                moved_only: true,
                against: None,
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
            moved_only: false,
            against: None,
        },
    }
}

/// Compare the manifest in the field with a second one and list only the paths that moved between
/// them. Neither file is opened for writing, so this answers the same questions a refresh does
/// without touching the folder or the manifest: paths only in the older side are `removed`, paths
/// only in the newer side are `added`, and a path on both sides with a different stamp is
/// `changed`. A cancelled walk returns the error and leaves both files as they were.
fn diff_against_manifest(current: &Path, other: &Path, cancel: &CancelToken) -> Loaded {
    match diff_manifests(current, other, DEFAULT_LIMIT, cancel) {
        Ok(diff) => {
            let (rows, counts, truncated) = moved_rows(&diff);
            let root = diff.root;
            Loaded {
                manifest: current.to_path_buf(),
                root,
                rows,
                counts,
                truncated,
                cancelled: false,
                read_error: None,
                wrote_index: None,
                moved_only: true,
                against: Some(other.to_path_buf()),
            }
        }
        Err(e) => Loaded {
            manifest: current.to_path_buf(),
            root: PathBuf::new(),
            rows: Vec::new(),
            counts: RowCounts::default(),
            truncated: false,
            cancelled: e.kind() == io::ErrorKind::Interrupted,
            read_error: Some(e.to_string()),
            wrote_index: None,
            moved_only: false,
            against: Some(other.to_path_buf()),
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
            moved_only: false,
            against: None,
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
            moved_only: false,
            against: None,
        },
    }
}

/// One line under the buttons: what the manifest said, and whether the list stopped early. The
/// words mirror the row column so a person reads them the same way in the CLI and here. A refresh
/// or a diff adds one more sentence, because the rows below show only the paths that moved, not
/// the whole folder the counts speak for; the sentence names which action, so the list reads
/// correctly whether it came from the folder or from a second manifest.
fn summary(
    counts: &RowCounts,
    truncated: bool,
    cancelled: bool,
    moved_only: bool,
    diffed: bool,
) -> String {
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
    if moved_only {
        s.push(' ');
        if diffed {
            s.push_str(tr("After a diff, only the paths that moved are listed."));
        } else {
            s.push_str(tr("After a refresh, only the paths that moved are listed."));
        }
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
