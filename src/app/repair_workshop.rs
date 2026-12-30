//! File → JSON/CSV repair workshop…: one batch repair window over folders and chosen files of
//! JSON Lines and CSV/TSV data. The engine, journal and undo live in the library
//! (`verilume::repair_workshop` and `verilume::fix_journal`); this window is their adapter.

use std::path::{Path, PathBuf};

use verilume::file::display_path;
use verilume::fix_journal::{
    self, Counts, QuarantineOutcome, QuarantineReport, UndoReport, UndoStatus,
};
use verilume::jobs::{CancelToken, Progress};
use verilume::json_fix::FixOptions;
use verilume::limits::Skips;
use verilume::readback::ProofStatus;
use verilume::repair_workshop::{
    self, CsvOverrides, Discovery, RowStatus, ScanOptions, Totals, WorkshopOptions, WorkshopReport,
};
use verilume::report::{self, Report, Row as ReportRow, Status};

use super::i18n::{tr, trf};
use super::report_export;
use super::same_path;
use super::tasks::TaskOutcome;
use super::VerilumeApp;

/// What the workshop background job was asked to do.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mode {
    Scan,
    Preview,
    Apply,
    Undo,
}

impl Mode {
    fn words(self) -> &'static str {
        match self {
            Mode::Scan => tr("Scanning files"),
            Mode::Preview => tr("Previewing the repairs"),
            Mode::Apply => tr("Applying the repairs"),
            Mode::Undo => tr("Undoing the repairs"),
        }
    }
}

/// What a workshop job answered.
pub enum Outcome {
    Scanned(Discovery),
    Report(WorkshopReport),
    Undone {
        journal: PathBuf,
        report: UndoReport,
    },
}

/// The workshop job's answer or the reason it could not run.
pub struct Done {
    pub result: Result<Outcome, String>,
}

/// What the workshop window holds between frames.
#[derive(Default)]
pub struct WorkshopUi {
    pub open: bool,
    pub folder: String,
    pub files: Vec<PathBuf>,
    pub recursive: bool,
    pub names: String,
    pub except: String,
    pub journal: String,
    pub quarantine: String,
    pub unwrap: bool,
    pub skip: String,
    pub quote: String,
    pub delimiter: String,
    pub header: Option<bool>,
    pub force: bool,
    pub backup: bool,
    pub busy: Option<Mode>,
    pub saving: bool,
    pub task: Option<u64>,
    pub scan: Option<Discovery>,
    pub report: Option<WorkshopReport>,
    pub undo: Option<(PathBuf, UndoReport)>,
    pub error: Option<String>,
    pub note: String,
}

/// The state a row shows, separate from translated words.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RowState {
    Changed,
    WouldChange,
    Clean,
    Refused,
    Cancelled,
}

impl From<RowStatus> for RowState {
    fn from(status: RowStatus) -> Self {
        match status {
            RowStatus::Changed => RowState::Changed,
            RowStatus::WouldChange => RowState::WouldChange,
            RowStatus::Clean => RowState::Clean,
            RowStatus::Refused => RowState::Refused,
            RowStatus::Cancelled => RowState::Cancelled,
        }
    }
}

impl RowState {
    fn keeps_counts(self) -> bool {
        matches!(
            self,
            RowState::Changed | RowState::WouldChange | RowState::Clean
        )
    }

    fn word(self) -> &'static str {
        match self {
            RowState::Changed => tr("Changed"),
            RowState::WouldChange => tr("Would change"),
            RowState::Clean => tr("Clean"),
            RowState::Refused => tr("Refused"),
            RowState::Cancelled => tr("Cancelled"),
        }
    }
}

/// The state an undo row shows, separate from translated words.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum UndoState {
    Restored,
    AlreadyRestored,
    WouldRestore,
    Refused,
    Blocked,
}

impl From<UndoStatus> for UndoState {
    fn from(status: UndoStatus) -> Self {
        match status {
            UndoStatus::Restored => UndoState::Restored,
            UndoStatus::AlreadyRestored => UndoState::AlreadyRestored,
            UndoStatus::WouldRestore => UndoState::WouldRestore,
            UndoStatus::Refused => UndoState::Refused,
            UndoStatus::Blocked => UndoState::Blocked,
        }
    }
}

impl UndoState {
    fn word(self) -> &'static str {
        match self {
            UndoState::Restored => tr("Restored"),
            UndoState::AlreadyRestored => tr("Already restored"),
            UndoState::WouldRestore => tr("Would restore"),
            UndoState::Refused => tr("Refused"),
            UndoState::Blocked => tr("Blocked"),
        }
    }
}

/// One row of a workshop report ready to draw.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RowView {
    pub path: String,
    pub state: RowState,
    pub counts: Counts,
    pub confirmation: ProofStatus,
    pub reason: String,
    pub journal: Option<PathBuf>,
    pub quarantine: Option<PathBuf>,
    pub skips: Skips,
}

/// A whole workshop report ready to draw.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RunView {
    pub preview: bool,
    pub rows: Vec<RowView>,
    pub totals: Totals,
    pub skips: Skips,
}

impl RunView {
    pub fn from_report(report: &WorkshopReport) -> Self {
        let mut skips = Skips::new();
        let rows = report
            .rows
            .iter()
            .map(|row| {
                let state = RowState::from(row.status);
                let counts = if state.keeps_counts() {
                    row.counts.clone()
                } else {
                    Counts {
                        records: 0,
                        repaired: 0,
                        unrepaired: 0,
                    }
                };
                skips.extend(&row.skips);
                RowView {
                    path: display_path(&row.path),
                    state,
                    counts,
                    confirmation: row.confirmation,
                    reason: row.reason.clone(),
                    journal: row.journal.clone(),
                    quarantine: row.quarantine.clone(),
                    skips: row.skips.clone(),
                }
            })
            .collect();
        Self {
            preview: report.preview,
            rows,
            totals: report.totals(),
            skips,
        }
    }
}

/// The visible word for a row's read-back status, or none when no write was checked.
pub(crate) fn confirmation_words(status: ProofStatus) -> Option<&'static str> {
    match status {
        ProofStatus::NotChecked => None,
        ProofStatus::Confirmed => Some(tr("Confirmed")),
        ProofStatus::Unconfirmed => Some(tr("Unconfirmed")),
        ProofStatus::Drifted => Some(tr("Drifted")),
    }
}

/// The summary line that states the three proof counts of a run.
pub(crate) fn proof_summary(totals: &Totals) -> String {
    trf(
        "Proof: {confirmed} confirmed, {unconfirmed} unconfirmed, {drifted} drifted.",
        &[
            ("confirmed", &totals.confirmed.to_string()),
            ("unconfirmed", &totals.unconfirmed.to_string()),
            ("drifted", &totals.drifted.to_string()),
        ],
    )
}

/// The inputs and options one background run was started with.
struct Settings {
    mode: Mode,
    inputs: Vec<PathBuf>,
    scan: ScanOptions,
    options: WorkshopOptions,
}

fn trimmed(text: &str) -> Option<String> {
    let text = text.trim();
    (!text.is_empty()).then(|| text.to_string())
}

fn settings_from_ui(ui: &WorkshopUi, mode: Mode) -> Result<Settings, String> {
    let mut inputs = Vec::new();
    if let Some(folder) = trimmed(&ui.folder) {
        inputs.push(PathBuf::from(folder));
    }
    for file in &ui.files {
        if !inputs.iter().any(|p| same_path(p, file)) {
            inputs.push(file.clone());
        }
    }
    if inputs.is_empty() {
        return Err(tr("Choose a folder or add files first.").to_string());
    }
    let journal = trimmed(&ui.journal).map(PathBuf::from);
    let quarantine = trimmed(&ui.quarantine).map(PathBuf::from);
    if mode == Mode::Apply && journal.is_none() {
        return Err(tr("Say where the journal goes before applying.").to_string());
    }
    let skip = trimmed(&ui.skip);
    let quote = trimmed(&ui.quote);
    let delimiter = trimmed(&ui.delimiter);
    let csv = CsvOverrides::parse(
        skip.as_deref(),
        quote.as_deref(),
        delimiter.as_deref(),
        ui.header,
    )?;
    Ok(Settings {
        mode,
        inputs,
        scan: ScanOptions {
            recursive: ui.recursive,
            names: trimmed(&ui.names),
            except: trimmed(&ui.except),
            quarantine_dir: quarantine.clone(),
            journal: journal.clone(),
        },
        options: WorkshopOptions {
            jsonl: FixOptions { unwrap: ui.unwrap },
            csv,
            quarantine_dir: quarantine,
            journal,
            force: ui.force,
            backup: ui.backup,
        },
    })
}

fn workshop_task(settings: Settings, progress: &Progress, cancel: &CancelToken) -> TaskOutcome {
    let mode = settings.mode;
    if cancel.is_cancelled() {
        return TaskOutcome::Cancelled;
    }
    let discovery = match repair_workshop::discover(&settings.inputs, &settings.scan) {
        Ok(discovery) => discovery,
        Err(e) => {
            return TaskOutcome::Workshop(Box::new(Done { result: Err(e) }));
        }
    };
    if mode == Mode::Scan {
        if cancel.is_cancelled() {
            return TaskOutcome::Cancelled;
        }
        return TaskOutcome::Workshop(Box::new(Done {
            result: Ok(Outcome::Scanned(discovery)),
        }));
    }
    let result = match mode {
        Mode::Preview => {
            repair_workshop::preview_workshop(&discovery, &settings.options, cancel, Some(progress))
                .map(Outcome::Report)
        }
        Mode::Apply => match verilume::attribution::with_attribution(
            verilume::attribution::Origin::Window,
            Some("window workshop"),
            || {
                repair_workshop::apply_workshop(
                    &discovery,
                    &settings.options,
                    cancel,
                    Some(progress),
                )
            },
        ) {
            Ok(result) => result.map(Outcome::Report),
            Err(e) => Err(e),
        },
        Mode::Scan | Mode::Undo => unreachable!(),
    };
    TaskOutcome::Workshop(Box::new(Done { result }))
}

fn journal_path(journal: &Path, file: &str) -> PathBuf {
    let path = Path::new(file);
    if path.is_absolute() {
        return path.to_path_buf();
    }
    match journal.parent().filter(|p| !p.as_os_str().is_empty()) {
        Some(dir) => dir.join(path),
        None => path.to_path_buf(),
    }
}

fn quarantine_words(q: &QuarantineReport) -> String {
    match &q.outcome {
        QuarantineOutcome::Removed => "removed".to_string(),
        QuarantineOutcome::WouldRemove => "would be removed".to_string(),
        QuarantineOutcome::AlreadyAbsent => "already absent".to_string(),
        QuarantineOutcome::KeptModified => "kept (modified)".to_string(),
        QuarantineOutcome::KeptError(reason) => format!("kept: {reason}"),
        QuarantineOutcome::KeptTargetRefused => "kept (target refused)".to_string(),
    }
}

fn quarantine_ui_words(q: &QuarantineReport) -> String {
    match &q.outcome {
        QuarantineOutcome::Removed => tr("Removed").to_string(),
        QuarantineOutcome::WouldRemove => tr("Would remove").to_string(),
        QuarantineOutcome::AlreadyAbsent => tr("Already absent").to_string(),
        QuarantineOutcome::KeptModified => tr("Kept (modified)").to_string(),
        QuarantineOutcome::KeptError(reason) => trf("Kept: {reason}", &[("reason", reason)]),
        QuarantineOutcome::KeptTargetRefused => tr("Kept").to_string(),
    }
}

fn already_count(counts: &Counts) -> u64 {
    counts
        .records
        .saturating_sub(counts.repaired)
        .saturating_sub(counts.unrepaired)
}

/// Builds the shared report model from a workshop preview or apply run.
pub fn workshop_report(run: &WorkshopReport) -> Report {
    let mut out = Report::new("verilume", env!("CARGO_PKG_VERSION"), report::now());
    out.notice(if run.preview {
        "run: preview"
    } else {
        "run: apply"
    });
    if run.preview {
        out.notice("preview only: nothing was written");
    }
    if run.cancelled() {
        out.notice("stopped before every chosen file was reached");
    }
    if run.skipped > 0 {
        out.notice(format!("skipped: {} files left out", run.skipped));
    }
    for row in &run.rows {
        out.add_skips(&row.skips);
        let status = match row.status {
            RowStatus::Changed if row.confirmation == ProofStatus::Unconfirmed => Status::Findings,
            RowStatus::Changed | RowStatus::Clean => Status::Ok,
            RowStatus::WouldChange => Status::Findings,
            RowStatus::Refused => Status::Refused,
            RowStatus::Cancelled => Status::Cancelled,
        };
        let reason = if row.reason.is_empty() {
            match row.status {
                RowStatus::Changed => format!(
                    "changed {} of {} records; {} left unrepaired",
                    row.counts.repaired, row.counts.records, row.counts.unrepaired
                ),
                RowStatus::WouldChange => format!(
                    "preview only: {} of {} records would change; {} left unrepaired",
                    row.counts.repaired, row.counts.records, row.counts.unrepaired
                ),
                RowStatus::Clean => "nothing needed changing".to_string(),
                RowStatus::Refused => "refused".to_string(),
                RowStatus::Cancelled => "cancelled before this file was reached".to_string(),
            }
        } else {
            row.reason.clone()
        };
        let mut inputs = Vec::new();
        if let Some(journal) = &row.journal {
            inputs.push(display_path(journal));
        }
        if let Some(quarantine) = &row.quarantine {
            inputs.push(display_path(quarantine));
        }
        let mut built = ReportRow::new(display_path(&row.path), status, reason).with_inputs(inputs);
        if matches!(
            row.status,
            RowStatus::Changed | RowStatus::WouldChange | RowStatus::Clean
        ) {
            let already = already_count(&row.counts);
            let (changed, not_taken) = if run.preview {
                (0, row.counts.repaired + row.counts.unrepaired)
            } else if row.confirmation == ProofStatus::Unconfirmed {
                (0, row.counts.unrepaired)
            } else {
                (row.counts.repaired, row.counts.unrepaired)
            };
            built = built.with_counts(changed, already, not_taken);
        }
        out.push(built);
    }
    out
}

/// Builds the shared report model from a journal undo run.
pub fn undo_report(run: &UndoReport, journal: &Path) -> Report {
    let mut out = Report::new("verilume", env!("CARGO_PKG_VERSION"), report::now());
    out.notice("run: undo");
    if run.dry_run {
        out.notice("dry run: nothing was written");
    }
    if run.skipped > 0 {
        out.notice(format!("skipped: {} already undone entries", run.skipped));
    }
    for row in &run.rows {
        let status = match row.status {
            UndoStatus::Restored | UndoStatus::AlreadyRestored => Status::Ok,
            UndoStatus::WouldRestore => Status::Findings,
            UndoStatus::Refused | UndoStatus::Blocked => Status::Refused,
        };
        let path = display_path(&journal_path(journal, &row.file));
        let mut reason = row.reason.clone().unwrap_or_else(|| match row.status {
            UndoStatus::Restored => "restored".to_string(),
            UndoStatus::AlreadyRestored => "already restored".to_string(),
            UndoStatus::WouldRestore => "would restore".to_string(),
            UndoStatus::Refused => "refused".to_string(),
            UndoStatus::Blocked => "blocked".to_string(),
        });
        let mut inputs = vec![display_path(journal)];
        if let Some(quarantine) = &row.quarantine {
            let sidecar = journal_path(journal, &quarantine.file);
            inputs.push(display_path(&sidecar));
            reason.push_str(&format!(
                "; quarantine: {} {}",
                display_path(&sidecar),
                quarantine_words(quarantine)
            ));
        }
        out.push(ReportRow::new(path, status, reason).with_inputs(inputs));
    }
    out
}

fn undo_task(journal: PathBuf, cancel: &CancelToken) -> TaskOutcome {
    if cancel.is_cancelled() {
        return TaskOutcome::Cancelled;
    }
    let result = fix_journal::undo_journal(&journal, false)
        .map(|report| Outcome::Undone { journal, report });
    TaskOutcome::Workshop(Box::new(Done { result }))
}

enum Action {
    PickFolder,
    PickFiles,
    ClearFiles,
    RemoveFile(usize),
    PickJournal,
    PickQuarantine,
    Run(Mode),
    Undo,
    SaveReport,
    Cancel,
}

impl VerilumeApp {
    /// Opens the workshop window.
    pub(crate) fn open_repair_workshop(&mut self) {
        self.workshop.open = true;
    }

    fn cancel_workshop_task(&self) {
        if let Some(id) = self.workshop.task {
            if let Some(t) = self.tasks.iter().find(|t| t.id == id) {
                t.cancel.cancel();
            }
        }
    }

    fn workshop_refused(&mut self, words: &str) {
        self.workshop.error = Some(words.to_string());
        self.workshop.note = words.to_string();
        self.error = Some(words.to_string());
    }

    pub(crate) fn workshop_run(&mut self, mode: Mode) {
        if mode == Mode::Undo {
            self.workshop_undo();
            return;
        }
        if self.workshop.busy.is_some() || self.workshop.saving {
            return;
        }
        let settings = match settings_from_ui(&self.workshop, mode) {
            Ok(settings) => settings,
            Err(e) => {
                self.workshop_refused(&e);
                return;
            }
        };
        self.workshop.busy = Some(mode);
        self.workshop.error = None;
        self.workshop.note.clear();
        let label = mode.words().to_string();
        let id = self.spawn_task(label, move |progress, cancel| {
            workshop_task(settings, progress, cancel)
        });
        self.workshop.task = Some(id);
    }

    /// Undoes the configured journal on a worker and shows the fresh undo rows.
    pub(crate) fn workshop_undo(&mut self) {
        if self.workshop.busy.is_some() || self.workshop.saving {
            return;
        }
        let Some(journal) = trimmed(&self.workshop.journal).map(PathBuf::from) else {
            let words = tr("Say which journal to undo.").to_string();
            self.workshop_refused(&words);
            return;
        };
        self.workshop.busy = Some(Mode::Undo);
        self.workshop.error = None;
        self.workshop.note.clear();
        let label = Mode::Undo.words().to_string();
        let id = self.spawn_task(label, move |_progress, cancel| undo_task(journal, cancel));
        self.workshop.task = Some(id);
    }

    fn workshop_report_export(&self) -> Option<(Report, &'static str)> {
        if let Some((journal, run)) = &self.workshop.undo {
            Some((undo_report(run, journal), "workshop-undo-report"))
        } else {
            self.workshop
                .report
                .as_ref()
                .map(|run| (workshop_report(run), "workshop-report"))
        }
    }

    /// Saves the newest workshop or undo result as a redacted Markdown and JSON pair.
    pub(crate) fn export_workshop_report(&mut self) {
        if self.workshop.busy.is_some() || self.workshop.saving {
            return;
        }
        let Some((report, stem)) = self.workshop_report_export() else {
            return;
        };
        let title = tr("Save report…");
        if let Some(id) = report_export::save_with_dialog(self, title, stem, move || report) {
            self.workshop.saving = true;
            self.workshop.task = Some(id);
        }
    }

    /// The same export at a path the caller names, which is how a test reaches the writer without
    /// the operating system's save dialog.
    pub(crate) fn export_workshop_report_to(&mut self, target: PathBuf) {
        if self.workshop.busy.is_some() || self.workshop.saving {
            return;
        }
        let Some((report, _)) = self.workshop_report_export() else {
            return;
        };
        let id = report_export::spawn_save(self, &target, move || report);
        self.workshop.saving = true;
        self.workshop.task = Some(id);
    }

    pub(super) fn on_workshop_done(&mut self, done: Done) {
        self.workshop.busy = None;
        self.workshop.task = None;
        match done.result {
            Ok(Outcome::Scanned(discovery)) => {
                self.workshop.scan = Some(discovery);
                self.workshop.report = None;
                self.workshop.undo = None;
                self.workshop.error = None;
                self.workshop.note.clear();
            }
            Ok(Outcome::Report(report)) => {
                let cancelled = report.cancelled();
                let preview = report.preview;
                self.workshop.report = Some(report);
                self.workshop.undo = None;
                self.workshop.scan = None;
                self.workshop.error = None;
                if cancelled {
                    self.workshop.note = if preview {
                        tr("Cancelled. The file on disk was not modified.").to_string()
                    } else {
                        tr(
                            "Stopped before every chosen file was reached; what was written \
                             keeps its undo record.",
                        )
                        .to_string()
                    };
                } else {
                    self.workshop.note.clear();
                }
            }
            Ok(Outcome::Undone { journal, report }) => {
                let empty = report.rows.is_empty();
                self.workshop.undo = Some((journal, report));
                self.workshop.report = None;
                self.workshop.scan = None;
                self.workshop.error = None;
                self.workshop.note = if empty {
                    tr("Nothing left to undo.").to_string()
                } else {
                    String::new()
                };
            }
            Err(e) => {
                self.workshop.error = Some(e.clone());
                self.workshop.note = e.clone();
                self.error = Some(e);
            }
        }
    }

    pub(super) fn repair_workshop_window(&mut self, ctx: &egui::Context) {
        if !self.workshop.open {
            if self.workshop.busy.is_some() {
                self.cancel_workshop_task();
            }
            return;
        }
        let job_progress = self.workshop.task.and_then(|id| {
            self.tasks
                .iter()
                .find(|t| t.id == id)
                .map(|t| t.progress.fraction())
        });
        let mut actions: Vec<Action> = Vec::new();
        {
            let WorkshopUi {
                open,
                folder,
                files,
                recursive,
                names,
                except,
                journal,
                quarantine,
                unwrap,
                skip,
                quote,
                delimiter,
                header,
                force,
                backup,
                busy,
                saving,
                scan,
                report,
                undo,
                error,
                note,
                ..
            } = &mut self.workshop;
            let locked = busy.is_some() || *saving;
            let has_report = report.is_some() || undo.is_some();
            egui::Window::new(tr("JSON/CSV repair workshop"))
                .open(open)
                .default_size([980.0, 640.0])
                .resizable(true)
                .show(ctx, |ui| {
                    ui.horizontal(|ui| {
                        ui.label(tr("Folder"));
                        ui.add_enabled(
                            !locked,
                            egui::TextEdit::singleline(folder).desired_width(360.0),
                        );
                        if ui
                            .add_enabled(!locked, egui::Button::new(tr("Choose folder…")))
                            .clicked()
                        {
                            actions.push(Action::PickFolder);
                        }
                    });
                    ui.horizontal(|ui| {
                        ui.label(tr("Files"));
                        if ui
                            .add_enabled(!locked, egui::Button::new(tr("Choose files…")))
                            .clicked()
                        {
                            actions.push(Action::PickFiles);
                        }
                        if !files.is_empty()
                            && ui
                                .add_enabled(!locked, egui::Button::new(tr("Clear")))
                                .clicked()
                        {
                            actions.push(Action::ClearFiles);
                        }
                    });
                    if files.is_empty() {
                        ui.weak(tr("None"));
                    } else {
                        egui::ScrollArea::vertical()
                            .id_salt("workshop_files")
                            .max_height(72.0)
                            .show(ui, |ui| {
                                for (i, file) in files.iter().enumerate() {
                                    ui.horizontal(|ui| {
                                        ui.monospace(display_path(file));
                                        if ui
                                            .add_enabled(!locked, egui::Button::new(tr("Remove")))
                                            .clicked()
                                        {
                                            actions.push(Action::RemoveFile(i));
                                        }
                                    });
                                }
                            });
                    }
                    ui.horizontal(|ui| {
                        ui.add_enabled(
                            !locked,
                            egui::Checkbox::new(recursive, tr("Include subfolders")),
                        );
                        ui.label(tr("Names"));
                        ui.add_enabled(
                            !locked,
                            egui::TextEdit::singleline(names).desired_width(110.0),
                        );
                        ui.label(tr("Except"));
                        ui.add_enabled(
                            !locked,
                            egui::TextEdit::singleline(except).desired_width(110.0),
                        );
                    });
                    ui.horizontal(|ui| {
                        ui.label(tr("Journal"));
                        ui.add_enabled(
                            !locked,
                            egui::TextEdit::singleline(journal).desired_width(360.0),
                        );
                        if ui
                            .add_enabled(!locked, egui::Button::new(tr("Browse…")))
                            .clicked()
                        {
                            actions.push(Action::PickJournal);
                        }
                    });
                    ui.horizontal(|ui| {
                        ui.label(tr("Quarantine folder"));
                        ui.add_enabled(
                            !locked,
                            egui::TextEdit::singleline(quarantine).desired_width(360.0),
                        );
                        if ui
                            .add_enabled(!locked, egui::Button::new(tr("Browse…")))
                            .clicked()
                        {
                            actions.push(Action::PickQuarantine);
                        }
                    });
                    ui.horizontal(|ui| {
                        ui.add_enabled(
                            !locked,
                            egui::Checkbox::new(unwrap, tr("Unwrap JSON strings")),
                        );
                        ui.add_enabled(
                            !locked,
                            egui::Checkbox::new(backup, tr("Keep backup (.bak)")),
                        );
                        ui.add_enabled(
                            !locked,
                            egui::Checkbox::new(force, tr("Overwrite existing files and sidecars")),
                        );
                    });
                    ui.horizontal(|ui| {
                        ui.label(tr("Skip lines before the table"));
                        ui.add_enabled(
                            !locked,
                            egui::TextEdit::singleline(skip).desired_width(40.0),
                        );
                        ui.label(tr("Quote"));
                        ui.add_enabled(
                            !locked,
                            egui::TextEdit::singleline(quote).desired_width(32.0),
                        );
                        ui.label(tr("Delimiter character"));
                        ui.add_enabled(
                            !locked,
                            egui::TextEdit::singleline(delimiter).desired_width(40.0),
                        );
                        ui.label(tr("Header"));
                        let selected = match *header {
                            None => tr("Auto"),
                            Some(true) => tr("First row is header"),
                            Some(false) => tr("No header"),
                        };
                        if locked {
                            ui.weak(selected);
                        } else {
                            egui::ComboBox::from_id_salt("workshop_header")
                                .selected_text(selected)
                                .show_ui(ui, |ui| {
                                    if ui.selectable_label(header.is_none(), tr("Auto")).clicked() {
                                        *header = None;
                                    }
                                    if ui
                                        .selectable_label(
                                            *header == Some(true),
                                            tr("First row is header"),
                                        )
                                        .clicked()
                                    {
                                        *header = Some(true);
                                    }
                                    if ui
                                        .selectable_label(*header == Some(false), tr("No header"))
                                        .clicked()
                                    {
                                        *header = Some(false);
                                    }
                                });
                        }
                    });
                    ui.separator();
                    ui.horizontal(|ui| {
                        if ui
                            .add_enabled(!locked, egui::Button::new(tr("Scan")))
                            .clicked()
                        {
                            actions.push(Action::Run(Mode::Scan));
                        }
                        if ui
                            .add_enabled(!locked, egui::Button::new(tr("Preview")))
                            .clicked()
                        {
                            actions.push(Action::Run(Mode::Preview));
                        }
                        if ui
                            .add_enabled(!locked, egui::Button::new(tr("Apply")))
                            .clicked()
                        {
                            actions.push(Action::Run(Mode::Apply));
                        }
                        if ui
                            .add_enabled(!locked, egui::Button::new(tr("Undo")))
                            .clicked()
                        {
                            actions.push(Action::Undo);
                        }
                        if ui
                            .add_enabled(
                                !locked && has_report,
                                egui::Button::new(tr("Save report…")),
                            )
                            .clicked()
                        {
                            actions.push(Action::SaveReport);
                        }
                        if let Some(mode) = *busy {
                            ui.spinner();
                            ui.label(mode.words());
                            if let Some(fraction) = job_progress {
                                ui.add(
                                    egui::ProgressBar::new(fraction)
                                        .desired_width(140.0)
                                        .text(format!("{:.0}%", fraction * 100.0)),
                                );
                            }
                            if ui.button(tr("Cancel")).clicked() {
                                actions.push(Action::Cancel);
                            }
                        } else if *saving {
                            ui.spinner();
                            ui.label(tr("Saving"));
                        }
                    });
                    if let Some(e) = error.as_ref() {
                        ui.colored_label(ui.visuals().error_fg_color, e);
                    }
                    if !note.is_empty() && error.as_deref() != Some(note.as_str()) {
                        ui.weak(note.as_str());
                    }
                    if let Some(discovery) = scan.as_ref() {
                        ui.separator();
                        ui.strong(trf(
                            "{n} files found, {skipped} skipped.",
                            &[
                                ("n", &discovery.targets.len().to_string()),
                                ("skipped", &discovery.skipped.to_string()),
                            ],
                        ));
                        egui::ScrollArea::vertical()
                            .id_salt("workshop_scan")
                            .auto_shrink([false, false])
                            .show(ui, |ui| {
                                for target in &discovery.targets {
                                    ui.horizontal_wrapped(|ui| {
                                        ui.weak(target.format.as_str());
                                        ui.monospace(display_path(&target.path));
                                    });
                                }
                            });
                    }
                    if let Some(report) = report.as_ref() {
                        let view = RunView::from_report(report);
                        ui.separator();
                        ui.strong(trf(
                            "Files: {scanned} scanned, {changed} changed, {clean} clean, \
                             {refused} refused, {cancelled} cancelled, {skipped} skipped.",
                            &[
                                ("scanned", &view.totals.scanned.to_string()),
                                ("changed", &view.totals.changed.to_string()),
                                ("clean", &view.totals.clean.to_string()),
                                ("refused", &view.totals.refused.to_string()),
                                ("cancelled", &view.totals.cancelled.to_string()),
                                ("skipped", &view.totals.skipped.to_string()),
                            ],
                        ));
                        ui.weak(trf(
                            "Records: {records} read, {repaired} repaired, \
                             {unrepaired} unrepaired.",
                            &[
                                ("records", &view.totals.records.to_string()),
                                ("repaired", &view.totals.repaired.to_string()),
                                ("unrepaired", &view.totals.unrepaired.to_string()),
                            ],
                        ));
                        if !view.preview {
                            ui.weak(proof_summary(&view.totals));
                        }
                        if let Some(notice) = view.skips.notice() {
                            ui.weak(format!("Short of the whole file: {notice}"));
                        }
                        egui::ScrollArea::vertical()
                            .id_salt("workshop_rows")
                            .auto_shrink([false, false])
                            .show(ui, |ui| {
                                for row in &view.rows {
                                    ui.horizontal_wrapped(|ui| {
                                        let color = match row.state {
                                            RowState::Changed => super::theme::ok_text(ui),
                                            RowState::WouldChange => super::theme::warn_text(ui),
                                            RowState::Refused => ui.visuals().error_fg_color,
                                            RowState::Clean | RowState::Cancelled => {
                                                ui.visuals().weak_text_color()
                                            }
                                        };
                                        ui.colored_label(color, row.state.word());
                                        if let Some(words) = confirmation_words(row.confirmation) {
                                            let proof = match row.confirmation {
                                                ProofStatus::Confirmed => super::theme::ok_text(ui),
                                                ProofStatus::Unconfirmed | ProofStatus::Drifted => {
                                                    ui.visuals().error_fg_color
                                                }
                                                ProofStatus::NotChecked => color,
                                            };
                                            ui.colored_label(proof, words);
                                        }
                                        ui.monospace(row.path.as_str());
                                        if row.state.keeps_counts() {
                                            ui.weak(trf(
                                                "{records} records, {repaired} repaired, \
                                                 {unrepaired} unrepaired",
                                                &[
                                                    ("records", &row.counts.records.to_string()),
                                                    ("repaired", &row.counts.repaired.to_string()),
                                                    (
                                                        "unrepaired",
                                                        &row.counts.unrepaired.to_string(),
                                                    ),
                                                ],
                                            ));
                                        }
                                        if !row.reason.is_empty() {
                                            ui.weak(row.reason.as_str());
                                        }
                                        if let Some(notice) = row.skips.notice() {
                                            ui.weak(format!("Short of the whole file: {notice}"));
                                        }
                                        if let Some(path) = &row.journal {
                                            ui.weak(format!(
                                                "{}: {}",
                                                tr("Journal"),
                                                display_path(path)
                                            ));
                                        }
                                        if let Some(path) = &row.quarantine {
                                            ui.weak(format!(
                                                "{}: {}",
                                                tr("Quarantine folder"),
                                                display_path(path)
                                            ));
                                        }
                                    });
                                }
                            });
                    }
                    if let Some((journal, run)) = undo.as_ref() {
                        let mut restored = 0u64;
                        let mut already = 0u64;
                        for row in &run.rows {
                            match row.status {
                                UndoStatus::Restored => restored += 1,
                                UndoStatus::AlreadyRestored => already += 1,
                                _ => {}
                            }
                        }
                        ui.separator();
                        ui.strong(trf(
                            "Undo: {restored} restored, {already} already restored, \
                             {refused} refused, {skipped} skipped.",
                            &[
                                ("restored", &restored.to_string()),
                                ("already", &already.to_string()),
                                ("refused", &run.refused_count().to_string()),
                                ("skipped", &run.skipped.to_string()),
                            ],
                        ));
                        ui.weak(format!("{}: {}", tr("Journal"), display_path(journal)));
                        egui::ScrollArea::vertical()
                            .id_salt("workshop_undo_rows")
                            .auto_shrink([false, false])
                            .show(ui, |ui| {
                                for row in &run.rows {
                                    let state = UndoState::from(row.status);
                                    ui.horizontal_wrapped(|ui| {
                                        let color = match state {
                                            UndoState::Restored | UndoState::AlreadyRestored => {
                                                super::theme::ok_text(ui)
                                            }
                                            UndoState::WouldRestore => super::theme::warn_text(ui),
                                            UndoState::Refused | UndoState::Blocked => {
                                                ui.visuals().error_fg_color
                                            }
                                        };
                                        ui.colored_label(color, state.word());
                                        ui.monospace(display_path(&journal_path(
                                            journal, &row.file,
                                        )));
                                        if let Some(reason) = &row.reason {
                                            ui.weak(reason.as_str());
                                        }
                                        if let Some(q) = &row.quarantine {
                                            ui.weak(format!(
                                                "{}: {} ({})",
                                                tr("Quarantine folder"),
                                                display_path(&journal_path(journal, &q.file)),
                                                quarantine_ui_words(q)
                                            ));
                                        }
                                    });
                                }
                            });
                    }
                });
        }
        if !self.workshop.open && self.workshop.busy.is_some() {
            self.cancel_workshop_task();
        }
        for action in actions {
            match action {
                Action::PickFolder => self.pick_workshop_folder(),
                Action::PickFiles => self.pick_workshop_files(),
                Action::ClearFiles => {
                    self.workshop.files.clear();
                    self.workshop.scan = None;
                    self.workshop.report = None;
                    self.workshop.undo = None;
                    self.workshop.error = None;
                    self.workshop.note.clear();
                }
                Action::RemoveFile(i) => {
                    if i < self.workshop.files.len() {
                        self.workshop.files.remove(i);
                    }
                    self.workshop.scan = None;
                    self.workshop.report = None;
                    self.workshop.undo = None;
                    self.workshop.error = None;
                    self.workshop.note.clear();
                }
                Action::PickJournal => self.pick_workshop_journal(),
                Action::PickQuarantine => self.pick_workshop_quarantine(),
                Action::Run(mode) => self.workshop_run(mode),
                Action::Undo => self.workshop_undo(),
                Action::SaveReport => self.export_workshop_report(),
                Action::Cancel => self.cancel_workshop_task(),
            }
        }
    }

    fn pick_workshop_folder(&mut self) {
        let mut dlg = super::native_dialog::file().set_title(tr("Folder"));
        let start = trimmed(&self.workshop.folder).or_else(|| {
            self.docs
                .get(self.active)
                .and_then(|d| d.path.as_ref())
                .and_then(|p| p.parent())
                .map(display_path)
        });
        if let Some(dir) = start.as_deref() {
            dlg = dlg.set_directory(dir);
        }
        if let Some(dir) = dlg.pick_folder() {
            self.workshop.folder = display_path(&dir);
        }
    }

    fn pick_workshop_files(&mut self) {
        let picked = super::native_dialog::file()
            .set_title(tr("Files"))
            .add_filter("JSON Lines, CSV", &["jsonl", "ndjson", "csv", "tsv"])
            .add_filter("*", &["*"])
            .pick_files();
        for path in picked.unwrap_or_default() {
            if !self.workshop.files.iter().any(|f| same_path(f, &path)) {
                self.workshop.files.push(path);
            }
        }
    }

    fn pick_workshop_journal(&mut self) {
        let name = self
            .workshop
            .files
            .first()
            .and_then(|p| p.file_stem())
            .map(|s| format!("{}.fix.jsonl", s.to_string_lossy()))
            .unwrap_or_else(|| "line-fix.jsonl".to_string());
        if let Some(path) = self.pick_output_file(tr("Journal"), &name) {
            self.workshop.journal = display_path(&path);
            self.workshop.error = None;
        }
    }

    fn pick_workshop_quarantine(&mut self) {
        let mut dlg = super::native_dialog::file().set_title(tr("Quarantine folder"));
        if let Some(dir) = trimmed(&self.workshop.quarantine) {
            dlg = dlg.set_directory(dir);
        }
        if let Some(dir) = dlg.pick_folder() {
            self.workshop.quarantine = display_path(&dir);
            self.workshop.error = None;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{
        settings_from_ui, undo_report, undo_task, workshop_report, Mode, Outcome, RowState,
        RunView, WorkshopUi,
    };
    use crate::app::commands::Cmd;
    use crate::app::tasks::TaskOutcome;
    use std::path::{Path, PathBuf};
    use verilume::file::display_path;
    use verilume::fix_journal::{
        Counts, QuarantineOutcome, QuarantineReport, UndoReport, UndoRow, UndoStatus,
    };
    use verilume::jobs::CancelToken;
    use verilume::limits::Skips;
    use verilume::readback::ProofStatus;
    use verilume::repair_workshop::{
        self, Row, RowStatus, ScanOptions, Totals, WorkshopOptions, WorkshopReport,
    };
    use verilume::report::Status;

    fn counts(records: u64, repaired: u64, unrepaired: u64) -> Counts {
        Counts {
            records,
            repaired,
            unrepaired,
        }
    }

    fn zero() -> Counts {
        counts(0, 0, 0)
    }

    fn row(
        path: &str,
        status: RowStatus,
        counts: Counts,
        reason: &str,
        journal: Option<&str>,
        quarantine: Option<&str>,
    ) -> Row {
        Row {
            path: PathBuf::from(path),
            status,
            counts,
            confirmation: if status == RowStatus::Changed {
                ProofStatus::Confirmed
            } else {
                ProofStatus::NotChecked
            },
            reason: reason.to_string(),
            journal: journal.map(PathBuf::from),
            quarantine: quarantine.map(PathBuf::from),
            skips: Skips::new(),
        }
    }

    fn shown(path: &str) -> String {
        display_path(&PathBuf::from(path))
    }

    #[test]
    fn workshop_command_opens_the_window() {
        let mut app = crate::app::test_app();
        let ctx = egui::Context::default();
        assert!(!app.workshop.open);
        app.run(&ctx, Cmd::RepairWorkshop);
        assert!(app.workshop.open);
    }

    #[test]
    fn refused_and_cancelled_rows_keep_zero_counts() {
        let report = WorkshopReport {
            preview: false,
            rows: vec![
                row(
                    "data/a.jsonl",
                    RowStatus::Changed,
                    counts(2, 2, 0),
                    "",
                    Some("data/a.fix.jsonl"),
                    None,
                ),
                row(
                    "data/b.csv",
                    RowStatus::Clean,
                    counts(3, 0, 1),
                    "",
                    None,
                    None,
                ),
                row(
                    "data/c.jsonl",
                    RowStatus::Refused,
                    counts(9, 9, 9),
                    "read-only",
                    None,
                    None,
                ),
                row(
                    "data/d.csv",
                    RowStatus::Cancelled,
                    counts(8, 8, 8),
                    "",
                    None,
                    None,
                ),
            ],
            skipped: 2,
        };
        let view = RunView::from_report(&report);
        assert!(!view.preview);
        let states: Vec<RowState> = view.rows.iter().map(|r| r.state).collect();
        assert_eq!(
            states,
            vec![
                RowState::Changed,
                RowState::Clean,
                RowState::Refused,
                RowState::Cancelled,
            ]
        );
        assert_eq!(view.rows[0].path, shown("data/a.jsonl"));
        assert_eq!(view.rows[0].counts, counts(2, 2, 0));
        assert_eq!(
            view.rows[0].journal,
            Some(PathBuf::from("data/a.fix.jsonl"))
        );
        assert_eq!(view.rows[1].counts, counts(3, 0, 1));
        assert_eq!(view.rows[2].counts, zero());
        assert_eq!(view.rows[2].reason, "read-only");
        assert_eq!(view.rows[3].counts, zero());
        assert_eq!(
            view.totals,
            Totals {
                scanned: 4,
                changed: 1,
                clean: 1,
                refused: 1,
                cancelled: 1,
                skipped: 2,
                records: 5,
                repaired: 2,
                unrepaired: 1,
                confirmed: 1,
                unconfirmed: 0,
                drifted: 0,
            }
        );
    }

    #[test]
    fn preview_rows_are_would_change_and_count_as_changed() {
        let report = WorkshopReport {
            preview: true,
            rows: vec![
                row(
                    "data/a.jsonl",
                    RowStatus::WouldChange,
                    counts(4, 3, 1),
                    "",
                    None,
                    Some("data/quarantine/a.jsonl"),
                ),
                row(
                    "data/b.csv",
                    RowStatus::Clean,
                    counts(1, 0, 0),
                    "",
                    None,
                    None,
                ),
            ],
            skipped: 1,
        };
        let view = RunView::from_report(&report);
        assert!(view.preview);
        assert_eq!(view.rows[0].state, RowState::WouldChange);
        assert_eq!(view.rows[0].counts, counts(4, 3, 1));
        assert_eq!(
            view.rows[0].quarantine,
            Some(PathBuf::from("data/quarantine/a.jsonl"))
        );
        assert_eq!(view.rows[1].state, RowState::Clean);
        assert_eq!(
            view.totals,
            Totals {
                scanned: 2,
                changed: 1,
                clean: 1,
                refused: 0,
                cancelled: 0,
                skipped: 1,
                records: 5,
                repaired: 3,
                unrepaired: 1,
                confirmed: 0,
                unconfirmed: 0,
                drifted: 0,
            }
        );
    }

    #[test]
    fn cancelled_batch_keeps_completed_rows_and_journal() {
        let report = WorkshopReport {
            preview: false,
            rows: vec![
                row(
                    "data/a.jsonl",
                    RowStatus::Changed,
                    counts(1, 1, 0),
                    "",
                    Some("data/fix.jsonl"),
                    None,
                ),
                row(
                    "data/b.csv",
                    RowStatus::Cancelled,
                    counts(7, 7, 7),
                    "",
                    None,
                    None,
                ),
            ],
            skipped: 0,
        };
        assert!(report.cancelled());
        let view = RunView::from_report(&report);
        assert_eq!(view.rows[0].state, RowState::Changed);
        assert_eq!(view.rows[0].journal, Some(PathBuf::from("data/fix.jsonl")));
        assert_eq!(view.rows[1].state, RowState::Cancelled);
        assert_eq!(view.rows[1].counts, zero());
        assert_eq!(
            view.totals,
            Totals {
                scanned: 2,
                changed: 1,
                clean: 0,
                refused: 0,
                cancelled: 1,
                skipped: 0,
                records: 1,
                repaired: 1,
                unrepaired: 0,
                confirmed: 1,
                unconfirmed: 0,
                drifted: 0,
            }
        );
    }

    #[test]
    fn settings_map_inputs_options_and_require_journal_only_for_apply() {
        let ui = WorkshopUi {
            folder: "data".into(),
            files: vec![
                PathBuf::from("data").join("a.jsonl"),
                PathBuf::from("data").join("a.jsonl"),
                PathBuf::from("data").join("b.csv"),
            ],
            recursive: true,
            names: "*.jsonl".into(),
            except: "*.bak".into(),
            journal: "data/fix.jsonl".into(),
            quarantine: "data/quarantine".into(),
            unwrap: true,
            skip: "1".into(),
            quote: "'".into(),
            delimiter: ";".into(),
            header: Some(false),
            force: true,
            backup: true,
            ..Default::default()
        };
        let settings = settings_from_ui(&ui, Mode::Apply).expect("mapped settings");
        assert_eq!(settings.mode, Mode::Apply);
        assert_eq!(
            settings.inputs,
            vec![
                PathBuf::from("data"),
                PathBuf::from("data").join("a.jsonl"),
                PathBuf::from("data").join("b.csv"),
            ]
        );
        assert!(settings.scan.recursive);
        assert_eq!(settings.scan.names.as_deref(), Some("*.jsonl"));
        assert_eq!(settings.scan.except.as_deref(), Some("*.bak"));
        assert_eq!(settings.scan.journal, Some(PathBuf::from("data/fix.jsonl")));
        assert_eq!(
            settings.scan.quarantine_dir,
            Some(PathBuf::from("data/quarantine"))
        );
        assert!(settings.options.jsonl.unwrap);
        assert_eq!(settings.options.csv.skip, Some(1));
        assert_eq!(settings.options.csv.quote, Some(b'\''));
        assert_eq!(settings.options.csv.delimiter, Some(b';'));
        assert_eq!(settings.options.csv.header, Some(false));
        assert_eq!(
            settings.options.journal,
            Some(PathBuf::from("data/fix.jsonl"))
        );
        assert_eq!(
            settings.options.quarantine_dir,
            Some(PathBuf::from("data/quarantine"))
        );
        assert!(settings.options.force);
        assert!(settings.options.backup);

        assert!(settings_from_ui(&WorkshopUi::default(), Mode::Scan).is_err());
        let folder_only = WorkshopUi {
            folder: "data".into(),
            ..Default::default()
        };
        assert!(settings_from_ui(&folder_only, Mode::Apply).is_err());
        let preview = settings_from_ui(&folder_only, Mode::Preview).expect("preview settings");
        assert_eq!(preview.options.journal, None);
        assert_eq!(preview.options.quarantine_dir, None);
        assert!(preview.scan.journal.is_none());
        assert_eq!(Path::new(&preview.inputs[0]), Path::new("data"));
    }

    #[test]
    fn exported_workshop_report_carries_rows_summary_and_redacts() {
        let token = "ghp_0123456789abcdefghijklmnopqrstuvwxyz";
        let mut skipped = row(
            "data/a.jsonl",
            RowStatus::Changed,
            counts(3, 2, 1),
            &format!("failed for alice@example.com with {token}"),
            Some("data/fix.jsonl"),
            Some("data/quarantine/a.jsonl"),
        );
        skipped.skips.record(
            "json_fix.problems",
            3,
            "lines",
            "PROBLEMS_MAX",
            10_000,
            "problems",
        );
        let report = WorkshopReport {
            preview: false,
            rows: vec![
                skipped,
                row(
                    "data/b.csv",
                    RowStatus::Refused,
                    counts(5, 5, 5),
                    "read-only",
                    None,
                    None,
                ),
            ],
            skipped: 2,
        };
        let exported = workshop_report(&report);
        assert_eq!(exported.summary.ok, 1);
        assert_eq!(exported.summary.findings, 0);
        assert_eq!(exported.summary.refused, 1);
        assert_eq!(exported.summary.cancelled, 0);
        assert_eq!(exported.summary.total(), 2);
        assert_eq!(exported.rows.len(), 2);
        assert_eq!(exported.rows[0].path, shown("data/a.jsonl"));
        assert_eq!(exported.rows[0].status, Status::Ok);
        assert_eq!(exported.rows[0].changed, Some(2));
        assert_eq!(exported.rows[0].already, Some(0));
        assert_eq!(exported.rows[0].not_taken, Some(1));
        assert_eq!(
            exported.rows[0].inputs,
            vec![shown("data/fix.jsonl"), shown("data/quarantine/a.jsonl")]
        );
        assert_eq!(exported.rows[1].status, Status::Refused);
        assert_eq!(exported.rows[1].changed, None);
        assert_eq!(exported.rows[1].reason, "read-only");
        let md = exported.markdown();
        let value = exported.json();
        assert_eq!(exported.skips.total(), 3);
        assert_eq!(value["skipped_over_limit"], 3);
        assert_eq!(value["skips"][0]["stage"], "json_fix.problems");
        assert!(md.contains("## Skipped over limit"), "{md}");
        let json_text = serde_json::to_string_pretty(&value).unwrap();
        assert_eq!(value["summary"]["ok"], 1);
        assert_eq!(value["summary"]["refused"], 1);
        assert_eq!(value["rows"].as_array().unwrap().len(), 2);
        assert_eq!(value["rows"][0]["status"], "ok");
        assert_eq!(value["rows"][1]["status"], "refused");
        for text in [&md, &json_text] {
            assert!(!text.contains("alice@example.com"), "{text}");
            assert!(!text.contains(token), "{text}");
            assert!(text.contains("<email-"), "{text}");
            assert!(text.contains("<token-"), "{text}");
            assert!(text.contains("a.jsonl"), "{text}");
        }
    }

    #[test]
    fn preview_and_cancelled_rows_keep_their_report_status() {
        let report = WorkshopReport {
            preview: true,
            rows: vec![
                row(
                    "data/a.jsonl",
                    RowStatus::WouldChange,
                    counts(4, 3, 1),
                    "",
                    None,
                    None,
                ),
                row(
                    "data/b.csv",
                    RowStatus::Clean,
                    counts(3, 0, 0),
                    "",
                    None,
                    None,
                ),
                row(
                    "data/c.jsonl",
                    RowStatus::Cancelled,
                    counts(9, 9, 9),
                    "",
                    None,
                    None,
                ),
            ],
            skipped: 1,
        };
        let exported = workshop_report(&report);
        assert_eq!(exported.summary.findings, 1);
        assert_eq!(exported.summary.ok, 1);
        assert_eq!(exported.summary.cancelled, 1);
        assert_eq!(exported.summary.total(), 3);
        assert_eq!(exported.rows[0].status, Status::Findings);
        assert_eq!(exported.rows[0].changed, Some(0));
        assert_eq!(exported.rows[0].already, Some(0));
        assert_eq!(exported.rows[0].not_taken, Some(4));
        assert_eq!(exported.rows[1].status, Status::Ok);
        assert_eq!(exported.rows[1].changed, Some(0));
        assert_eq!(exported.rows[1].already, Some(3));
        assert_eq!(exported.rows[1].not_taken, Some(0));
        assert_eq!(exported.rows[2].status, Status::Cancelled);
        assert_eq!(exported.rows[2].changed, None);
    }

    #[test]
    fn report_pair_paths_share_the_workshop_stem() {
        use crate::app::report_export::pair_paths;
        assert_eq!(
            pair_paths(Path::new("workshop-report.md")),
            (
                PathBuf::from("workshop-report.md"),
                PathBuf::from("workshop-report.json")
            )
        );
        assert_eq!(
            pair_paths(Path::new("workshop-report.json")),
            (
                PathBuf::from("workshop-report.md"),
                PathBuf::from("workshop-report.json")
            )
        );
    }

    #[test]
    fn undo_report_maps_rows_inputs_and_quarantine_outcomes() {
        let undo = UndoReport {
            rows: vec![
                UndoRow {
                    line: 4,
                    ordinal: 2,
                    file: "a.jsonl".into(),
                    status: UndoStatus::Restored,
                    reason: None,
                    quarantine: Some(QuarantineReport {
                        file: "q/a.jsonl".into(),
                        outcome: QuarantineOutcome::Removed,
                    }),
                },
                UndoRow {
                    line: 6,
                    ordinal: 1,
                    file: "b.csv".into(),
                    status: UndoStatus::Refused,
                    reason: Some("drifted: alice@example.com".into()),
                    quarantine: Some(QuarantineReport {
                        file: "q/b.csv".into(),
                        outcome: QuarantineOutcome::KeptTargetRefused,
                    }),
                },
            ],
            skipped: 1,
            dry_run: false,
        };
        let journal = PathBuf::from("data/fix.jsonl");
        let exported = undo_report(&undo, &journal);
        assert_eq!(exported.summary.ok, 1);
        assert_eq!(exported.summary.refused, 1);
        assert_eq!(exported.summary.total(), 2);
        assert_eq!(exported.rows[0].path, shown("data/a.jsonl"));
        assert_eq!(exported.rows[0].status, Status::Ok);
        assert_eq!(exported.rows[0].changed, None);
        assert_eq!(exported.rows[0].inputs.len(), 2);
        assert_eq!(exported.rows[0].inputs[0], shown("data/fix.jsonl"));
        assert_eq!(exported.rows[0].inputs[1], shown("data/q/a.jsonl"));
        assert!(exported.rows[0].reason.contains("removed"));
        assert_eq!(exported.rows[1].path, shown("data/b.csv"));
        assert_eq!(exported.rows[1].status, Status::Refused);
        assert!(exported.rows[1].reason.contains("kept"));

        let md = exported.markdown();
        let value = exported.json();
        assert_eq!(value["summary"]["ok"], 1);
        assert_eq!(value["summary"]["refused"], 1);
        assert!(!md.contains("alice@example.com"));
        assert!(!value.to_string().contains("alice@example.com"));
        assert!(md.contains("<email-"));
    }

    #[test]
    fn window_undo_restores_once_and_the_second_undo_is_a_noop() {
        let dir = tempfile::tempdir().unwrap();
        let data = dir.path().join("data");
        std::fs::create_dir_all(&data).unwrap();
        let target = data.join("bad.jsonl");
        let original = b"{\"a\":1,}\n";
        std::fs::write(&target, original).unwrap();
        let journal = dir.path().join("ledger.jsonl");
        let options = WorkshopOptions {
            journal: Some(journal.clone()),
            ..WorkshopOptions::default()
        };
        let found = repair_workshop::discover(&[data], &ScanOptions::default()).unwrap();
        let applied =
            repair_workshop::apply_workshop(&found, &options, &CancelToken::new(), None).unwrap();
        assert_eq!(applied.rows[0].status, RowStatus::Changed);
        assert_eq!(std::fs::read(&target).unwrap(), b"{\"a\":1}\n");

        let first = match undo_task(journal.clone(), &CancelToken::new()) {
            TaskOutcome::Workshop(done) => done.result.expect("undo result"),
            _ => panic!("unexpected task outcome"),
        };
        let report = match first {
            Outcome::Undone {
                journal: used,
                report,
            } => {
                assert_eq!(used, journal);
                report
            }
            _ => panic!("unexpected outcome"),
        };
        assert_eq!(report.rows.len(), 1);
        assert_eq!(report.rows[0].status, UndoStatus::Restored);
        assert_eq!(std::fs::read(&target).unwrap(), original);
        let exported = undo_report(&report, &journal);
        assert_eq!(exported.summary.ok, 1);
        assert_eq!(exported.rows[0].status, Status::Ok);

        let second = match undo_task(journal.clone(), &CancelToken::new()) {
            TaskOutcome::Workshop(done) => done.result.expect("undo result"),
            _ => panic!("unexpected task outcome"),
        };
        let report = match second {
            Outcome::Undone {
                journal: used,
                report,
            } => {
                assert_eq!(used, journal);
                report
            }
            _ => panic!("unexpected outcome"),
        };
        assert!(report.rows.is_empty());
        assert_eq!(report.skipped, 1);
        assert!(report.ok());
        assert_eq!(std::fs::read(&target).unwrap(), original);
        let exported = undo_report(&report, &journal);
        assert_eq!(exported.rows.len(), 0);
        assert_eq!(exported.summary.total(), 0);
    }
}
