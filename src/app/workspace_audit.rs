//! The audit half of the workspace window: one row per file, saying what the checkers found in it,
//! over the whole manifest or over the rows a person chose. The judgement is not written here. It
//! belongs to `verilume::workspace::audit`, which the CLI's `workspace audit` calls too, so the
//! numbers in this window and the numbers in a terminal are read off the same rows by the same code
//! rather than being two opinions that happen to agree today.
//!
//! What the window adds is the part a terminal has no use for: a scope that can be a choice instead
//! of an index, a filter that leaves only the rows someone came to read, a click that opens the
//! file, and two reports that can be handed to somebody else. Nothing here writes to a file the
//! audit touched; the only files it creates are the reports, and those go through the disk guard.

use std::collections::HashSet;
use std::fmt::Write as _;
use std::io::Write as _;
use std::path::PathBuf;

use egui::FontId;

use verilume::file::display_path;
use verilume::jobs::{CancelToken, Progress};
use verilume::limits::Skips;
use verilume::report::Report;
use verilume::workspace::{
    audit_entries_with_ledgers, checked_formats, AuditCounts, AuditOpts, AuditRow, AuditRun,
    AuditStatus, Entry, Manifest,
};

use super::filter_panel::{file_name, fmt_count};
use super::i18n::{tr, trf};
use super::native_dialog;
use super::report_export;
use super::tasks::{self, TaskOutcome};
use super::{same_path, VerilumeApp};

/// The most files one window audit opens. The CLI will walk a million because a terminal prints as
/// it goes and forgets; a window keeps every row it read for the filter, the export and the click,
/// so it stops at a number it can hold and says how much of the index it never opened.
pub(crate) const AUDIT_MAX: u64 = 50_000;

/// Which files an audit was asked for.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum AuditScope {
    /// Every file the manifest names, up to [`AUDIT_MAX`].
    Everything,
    /// The chosen rows, and nothing beside them.
    Selection,
}

impl AuditScope {
    /// The scope as the reports name it. English in both, because a report is read long after the
    /// window that wrote it was closed, and by something that was not told which language was on
    /// screen.
    fn key(self) -> &'static str {
        match self {
            AuditScope::Everything => "workspace",
            AuditScope::Selection => "selection",
        }
    }
}

/// Which rows the list leaves. A status is a word the CLI prints for the same condition, so the
/// chips are worded in that vocabulary rather than a second one invented for the window.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub(crate) enum AuditFilter {
    #[default]
    All,
    /// Anything that is not `ok`, which is the reason a person opens an audit at all.
    Problems,
    Findings,
    Changed,
    Missing,
    Unreadable,
    /// Both kinds of file the audit passed over: the ones past the caps and the ones that are not
    /// text.
    Skipped,
}

/// The chips, in the order the window shows them.
const FILTERS: [AuditFilter; 7] = [
    AuditFilter::All,
    AuditFilter::Problems,
    AuditFilter::Findings,
    AuditFilter::Changed,
    AuditFilter::Missing,
    AuditFilter::Unreadable,
    AuditFilter::Skipped,
];

impl AuditFilter {
    /// Whether a row of this status belongs under this filter.
    fn holds(self, s: AuditStatus) -> bool {
        use AuditFilter::*;
        use AuditStatus as S;
        match self {
            All => true,
            Problems => !matches!(s, S::Ok),
            Findings => s == S::Findings,
            Changed => s == S::Changed,
            Missing => s == S::Missing,
            Unreadable => s == S::Unreadable,
            Skipped => matches!(s, S::Skipped | S::SkippedBinary),
        }
    }

    /// The chip's label. The six status words come from the library and are not translated, for the
    /// same reason the manifest list does not translate its words: they are the CLI's vocabulary,
    /// and they appear in the exported report beside the rows they describe.
    fn label(self) -> &'static str {
        use AuditStatus as S;
        match self {
            AuditFilter::All => "All",
            AuditFilter::Problems => "Problems",
            AuditFilter::Findings => S::Findings.word(),
            AuditFilter::Changed => S::Changed.word(),
            AuditFilter::Missing => S::Missing.word(),
            AuditFilter::Unreadable => S::Unreadable.word(),
            AuditFilter::Skipped => S::Skipped.word(),
        }
    }

    /// How many rows this chip would leave, read off the counts the run carries rather than by
    /// walking the rows a second time.
    fn count(self, c: &AuditCounts) -> u64 {
        match self {
            AuditFilter::All => {
                c.ok + c.findings
                    + c.changed
                    + c.missing
                    + c.unreadable
                    + c.skipped
                    + c.skipped_binary
            }
            AuditFilter::Problems => c.findings + c.changed + c.missing + c.unreadable,
            AuditFilter::Findings => c.findings,
            AuditFilter::Changed => c.changed,
            AuditFilter::Missing => c.missing,
            AuditFilter::Unreadable => c.unreadable,
            AuditFilter::Skipped => c.skipped + c.skipped_binary,
        }
    }
}

/// What a worker turned a manifest and a scope into: the answer, how many files the scope named in
/// all, and the reason it stopped if it never got that far. One shape for the finished run, the
/// cancelled run and the unreadable index, so the caller writes one arm.
pub(crate) struct Audited {
    pub scope: AuditScope,
    pub run: AuditRun,
    /// Files this scope names in total. `None` when the walk was cancelled before it
    /// reached the end of an index it could not count, which is an honest unknown rather
    /// than a zero.
    pub named: Option<u64>,
    pub error: Option<String>,
}

impl Audited {
    /// An answer that says nothing, because the index could not be read at all.
    fn failed(scope: AuditScope, error: String) -> Self {
        Audited {
            scope,
            run: AuditRun {
                root: PathBuf::new(),
                rows: Vec::new(),
                counts: AuditCounts::default(),
                over_limit: false,
                truncated: false,
                index_capped: None,
                cancelled: false,
                ledgers: Vec::new(),
                schema: false,
                shape: None,
                chat: false,
                skips: Skips::new(),
            },
            named: None,
            error: Some(error),
        }
    }
}

/// What the window holds of one audit: the answer, the scope it covered, and the view it is
/// drawn under. The filter and the row indexes live here rather than beside it because they are
/// said of this run: an answer that arrives late must not be drawn under a chip chosen over a
/// different one.
pub(crate) struct Audit {
    pub scope: AuditScope,
    pub named: Option<u64>,
    pub run: AuditRun,
    pub filter: AuditFilter,
    /// Indexes into `run.rows` that the filter leaves, in the order of the run. Rebuilt when the
    /// answer arrives and when a chip is pressed, so drawing a frame costs the rows on screen
    /// rather than the whole audit twice over.
    pub shown: Vec<u32>,
}

impl Audit {
    /// Files the scope named that this audit never opened. Unknown when the walk was cut short, in
    /// which case the window declines to guess.
    pub(crate) fn not_opened(&self) -> Option<u64> {
        self.named
            .map(|total| total.saturating_sub(self.run.rows.len() as u64))
    }

    /// How many rows are wrong, which is the number a person is really looking for.
    pub(crate) fn attention(&self) -> u64 {
        let c = &self.run.counts;
        c.findings + c.changed + c.missing + c.unreadable
    }

    /// Which rows the chip leaves. Called when the answer arrives and when a chip is pressed, never
    /// while the list is being drawn.
    pub(crate) fn reveal_rows(&mut self) {
        let f = self.filter;
        self.shown = self
            .run
            .rows
            .iter()
            .enumerate()
            .filter(|(_, r)| f.holds(r.status))
            .map(|(i, _)| i as u32)
            .collect();
    }
}

impl VerilumeApp {
    /// Audits the whole manifest or the choice. Both roads read the same index and end in the same
    /// `audit_entries` call, so a selection is not a lighter kind of answer than a workspace: the
    /// same probe, the same checkers and the same status words stand behind both.
    pub(crate) fn workspace_audit(&mut self, scope: AuditScope) {
        if self.ws_win.busy {
            return;
        }
        let want = match scope {
            AuditScope::Everything => Vec::new(),
            AuditScope::Selection => self.workspace_selection_rows(),
        };
        if scope == AuditScope::Selection && want.is_empty() {
            self.ws_win.error = Some(tr("Choose the files to audit first.").into());
            return;
        }
        let Some(index) = self.workspace_manifest_path() else {
            return;
        };
        let ledgers = self.ws_win.audit_ledgers.clone();
        let schema = self.ws_win.audit_schema;
        let shape = self.ws_win.audit_shape.clone();
        let chat = self.ws_win.audit_chat;
        self.ws_win.error = None;
        // The answer on screen is about files this scope named. A new scope, or a list that has
        // since been replaced, makes those rows mean something else.
        self.ws_win.audit = None;
        self.ws_win.busy = true;
        let label: String = match scope {
            AuditScope::Everything => tr("Audit workspace").into(),
            AuditScope::Selection => tr("Audit selection").into(),
        };
        let request = AuditRequest {
            index,
            scope,
            want,
            ledgers,
            schema,
            shape,
            chat,
        };
        let id = self.spawn_task(label, move |progress: &Progress, cancel| {
            TaskOutcome::WorkspaceAudit(Box::new(read_audit(request, progress, cancel)))
        });
        self.ws_win.task = Some(id);
    }

    /// Replaces the ledger selection with the paths chosen through the native picker. A new set of
    /// ledgers means the answer on screen was about another question, so it is cleared rather than
    /// left beside a toolbar naming different ledgers.
    pub(crate) fn pick_audit_ledgers(&mut self) {
        if self.ws_win.busy {
            return;
        }
        let Some(picked) = native_dialog::file()
            .set_title(tr("Choose the ledgers of the campaign"))
            .add_filter("JSON Lines", &["jsonl"])
            .add_filter("*", &["*"])
            .pick_files()
        else {
            return;
        };
        let mut all: Vec<PathBuf> = Vec::new();
        for one in picked {
            if !all.iter().any(|have| same_path(have, &one)) {
                all.push(one);
            }
        }
        self.set_audit_ledgers(all);
    }

    /// Drops the ledger selection, and with it the audit that was checked against it.
    pub(crate) fn clear_audit_ledgers(&mut self) {
        if self.ws_win.busy {
            return;
        }
        self.set_audit_ledgers(Vec::new());
    }

    fn set_audit_ledgers(&mut self, ledgers: Vec<PathBuf>) {
        let same = self.ws_win.audit_ledgers.len() == ledgers.len()
            && self
                .ws_win
                .audit_ledgers
                .iter()
                .zip(&ledgers)
                .all(|(a, b)| same_path(a, b));
        if same {
            return;
        }
        self.ws_win.audit_ledgers = ledgers;
        self.ws_win.audit = None;
        self.ws_win.error = None;
    }

    /// Turns JSON schema drift on or off for the next audit. A changed answer clears the audit on
    /// screen, because those rows answered a different question.
    pub(crate) fn set_audit_schema(&mut self, on: bool) {
        if self.ws_win.busy || self.ws_win.audit_schema == on {
            return;
        }
        self.ws_win.audit_schema = on;
        self.ws_win.audit = None;
        self.ws_win.error = None;
    }

    /// Turns chat-record checking on or off for the next audit. A changed answer clears the audit
    /// on screen, because those rows answered a different question.
    pub(crate) fn set_audit_chat(&mut self, on: bool) {
        if self.ws_win.busy || self.ws_win.audit_chat == on {
            return;
        }
        self.ws_win.audit_chat = on;
        self.ws_win.audit = None;
        self.ws_win.error = None;
    }

    /// Replaces the shape reference with the file chosen through the native picker.
    pub(crate) fn pick_audit_shape(&mut self) {
        if self.ws_win.busy {
            return;
        }
        let Some(picked) = native_dialog::file()
            .set_title(tr("Choose the shape reference"))
            .add_filter("JSON Lines", &["jsonl"])
            .add_filter("JSON", &["json", "ndjson"])
            .add_filter("*", &["*"])
            .pick_file()
        else {
            return;
        };
        self.set_audit_shape(Some(picked));
    }

    /// Drops the shape reference, and with it the audit that was compared against it.
    pub(crate) fn clear_audit_shape(&mut self) {
        if self.ws_win.busy {
            return;
        }
        self.set_audit_shape(None);
    }

    pub(crate) fn set_audit_shape(&mut self, shape: Option<PathBuf>) {
        let same = match (&self.ws_win.audit_shape, &shape) {
            (Some(a), Some(b)) => same_path(a, b),
            (None, None) => true,
            _ => false,
        };
        if same {
            return;
        }
        self.ws_win.audit_shape = shape;
        self.ws_win.audit = None;
        self.ws_win.error = None;
    }

    /// Takes the finished audit. A cancelled run is kept rather than thrown away: the files it did
    /// open are answered for, and the note says the rest is not.
    pub(crate) fn on_audit_done(&mut self, a: Audited) {
        self.ws_win.busy = false;
        self.ws_win.task = None;
        if let Some(msg) = a.error {
            self.ws_win.error = Some(msg);
            self.ws_win.audit = None;
            return;
        }
        let mut audit = Audit {
            scope: a.scope,
            named: a.named,
            run: a.run,
            filter: AuditFilter::default(),
            shown: Vec::new(),
        };
        audit.reveal_rows();
        self.ws_win.audit = Some(audit);
    }

    /// The chosen rows as the manifest names them: relative paths, in the order they were chosen,
    /// which is the order the audit reads them and the order the report lists them.
    fn workspace_selection_rows(&self) -> Vec<String> {
        self.ws_win
            .sel
            .iter()
            .filter_map(|i| self.ws_win.rows.get(*i))
            .map(|r| r.path.clone())
            .collect()
    }

    /// Opens the file one audit row names at the line its first finding sits on. The path is
    /// relative to the root the manifest was built from, and the run carries that root with it, so
    /// the join needs nothing from the list.
    pub(crate) fn open_audit_file(&mut self, at: usize) {
        let Some((path, line)) = self.ws_win.audit.as_ref().and_then(|a| {
            let row = a.run.rows.get(at)?;
            Some((a.run.root.join(&row.path), row.first_line))
        }) else {
            return;
        };
        self.open_path_at(path, line);
    }

    /// Writes the audit somewhere the person chose. The text is built in the worker, because a
    /// report of fifty thousand rows is not something to format between two frames.
    fn export_audit(&mut self, markdown: bool) {
        if self.ws_win.busy {
            return;
        }
        let Some(a) = self.ws_win.audit.as_ref() else {
            return;
        };
        let (run, scope, named) = (a.run.clone(), a.scope, a.named);
        let name = format!(
            "workspace-audit-{}.{}",
            scope.key(),
            if markdown { "md" } else { "json" }
        );
        let title = if markdown {
            tr("Export the audit as Markdown")
        } else {
            tr("Export the audit as JSON")
        };
        let Some(target) = self.pick_output_file(title, &name) else {
            return;
        };
        self.ws_win.busy = true;
        let id = self.spawn_task(tr("Saving").into(), move |_: &Progress, _: &CancelToken| {
            let text = if markdown {
                audit_markdown(&run, scope, named)
            } else {
                audit_json(&run, scope, named)
            };
            tasks::write_via_temp(&target, |w| {
                w.write_all(text.as_bytes())?;
                Ok(Some(trf(
                    "Audit written to {file}.",
                    &[("file", &file_name(&target))],
                )))
            })
        });
        self.ws_win.task = Some(id);
    }

    /// Exports the audit as the shared Markdown and JSON report pair beside each other. The report
    /// model is built on the worker, so an audit of fifty thousand rows is not shaped between two
    /// frames.
    pub(crate) fn export_audit_report(&mut self) {
        if self.ws_win.busy {
            return;
        }
        let Some(a) = self.ws_win.audit.as_ref() else {
            return;
        };
        let (run, scope, named) = (a.run.clone(), a.scope, a.named);
        let stem = format!("workspace-audit-{}", scope.key());
        let title = tr("Export audit report…");
        let spawned = report_export::save_with_dialog(self, title, &stem, move || {
            audit_report(&run, scope, named)
        });
        if let Some(id) = spawned {
            self.ws_win.busy = true;
            self.ws_win.task = Some(id);
        }
    }

    /// The same export at a path the caller names, which is how a test reaches the writer without
    /// the operating system's save dialog.
    pub(crate) fn export_audit_report_to(&mut self, target: PathBuf) {
        if self.ws_win.busy {
            return;
        }
        let Some(a) = self.ws_win.audit.as_ref() else {
            return;
        };
        let (run, scope, named) = (a.run.clone(), a.scope, a.named);
        let id = report_export::spawn_save(self, &target, move || audit_report(&run, scope, named));
        self.ws_win.busy = true;
        self.ws_win.task = Some(id);
    }

    /// The audit as it reads: what was asked for, what came back, which rows the chip leaves, and
    /// the two reports. Drawn only while an answer is held, so there is no empty box inviting a
    /// dead click.
    pub(crate) fn workspace_audit_block(&mut self, ui: &mut egui::Ui, font: &FontId) {
        if self.ws_win.audit.is_none() {
            return;
        }
        // Taken out rather than borrowed: the block reads the answer, and the things a click in it
        // does need the window back.
        let held = self.ws_win.audit.take();
        let Some(a) = held.as_ref() else {
            return;
        };
        let mut filter = None;
        let mut open = None;
        let mut json = false;
        let mut md = false;
        let mut report = false;
        let files = a.run.rows.len();
        let attention = a.attention();
        let left = a.not_opened();
        let scope_line = match a.scope {
            AuditScope::Everything => trf(
                "Audit of the workspace: {n} files opened, {attention} need looking at.",
                &[
                    ("n", &fmt_count(files as u64)),
                    ("attention", &fmt_count(attention)),
                ],
            ),
            AuditScope::Selection => trf(
                "Audit of the chosen files: {n} files opened, {attention} need looking at.",
                &[
                    ("n", &fmt_count(files as u64)),
                    ("attention", &fmt_count(attention)),
                ],
            ),
        };
        // The row height has to be known before the list is cut into frames, and it is the
        // height of the text the rows are made of, so the list scrolls by whole rows.
        let row_h = ui.ctx().fonts_mut(|f| f.row_height(font)) + 4.0;
        ui.group(|ui| {
            ui.weak(egui::RichText::new(scope_line).strong());
            // A file outside the checked list is opened, compared with the index, and then reported
            // as `ok` by the simple fact that nobody looked inside it. Said here, once, because a
            // clean row that was never checked is the one way an audit can be believed wrongly.
            ui.weak(trf(
                "Checked formats: {list}. Any other file is opened and compared with the index \
                 and reads ok because no checker looks inside it.",
                &[("list", &checked_formats().join(", "))],
            ));
            if a.run.schema {
                ui.weak(tr("JSON schema findings were counted."));
            }
            if a.run.chat {
                ui.weak(tr("JSON Lines were checked as chat records."));
            }
            if let Some(shape) = &a.run.shape {
                ui.weak(trf(
                    "Shape reference: {name}",
                    &[("name", &file_name(shape))],
                ));
            }
            if !a.run.ledgers.is_empty() {
                let names = a
                    .run
                    .ledgers
                    .iter()
                    .map(|p| file_name(p))
                    .collect::<Vec<String>>()
                    .join(", ");
                ui.weak(trf("Checked against ledgers: {list}", &[("list", &names)]));
            }
            if let Some(n) = left {
                if n > 0 {
                    ui.weak(trf(
                        "{n} files this scope names were not opened.",
                        &[("n", &fmt_count(n))],
                    ));
                }
            } else {
                ui.weak(tr(
                    "The audit stopped before the index was counted, so what it did not look at \
                     is unknown.",
                ));
            }
            if a.run.cancelled {
                ui.weak(tr("The audit stopped before it finished."));
            }
            if a.run.over_limit {
                ui.weak(trf(
                    "Some file had more to say than {n} lines, so its count outruns the lines \
                     shown here.",
                    &[("n", &fmt_count(verilume::workspace::DEFAULT_LIMIT as u64))],
                ));
            }
            if let Some(n) = a.run.skips.notice() {
                ui.weak(format!("Short of the whole file: {n}"));
            }
            ui.horizontal(|ui| {
                for f in FILTERS {
                    let n = f.count(&a.run.counts);
                    // A chip for a status no row has would be a button that shows an empty list,
                    // so it is left out rather than disabled: the counts that are here are the
                    // choices.
                    if f != AuditFilter::All && n == 0 {
                        continue;
                    }
                    let label = format!("{} {}", tr(f.label()), fmt_count(n));
                    if ui
                        .selectable_label(
                            a.filter == f,
                            egui::RichText::new(label).font(font.clone()),
                        )
                        .on_hover_text(tr("Shows only these rows in the list below."))
                        .clicked()
                    {
                        filter = Some(f);
                    }
                }
            });
            egui::ScrollArea::vertical()
                .id_salt("workspace-audit-rows")
                .auto_shrink([false, false])
                .max_height(240.0)
                .show_rows(ui, row_h, a.shown.len(), |ui, range| {
                    for &k in &a.shown[range] {
                        let row = &a.run.rows[k as usize];
                        let name = a.run.root.join(&row.path);
                        if ui
                            .add(
                                egui::Button::new(
                                    egui::RichText::new(audit_line(row)).font(font.clone()),
                                )
                                .truncate(),
                            )
                            .on_hover_text(trf("Opens {path}.", &[("path", &display_path(&name))]))
                            .clicked()
                        {
                            open = Some(k as usize);
                        }
                    }
                });
            ui.horizontal(|ui| {
                if ui.button(tr("Export JSON")).clicked() {
                    json = true;
                }
                if ui
                    .button(tr("Export Markdown"))
                    .on_hover_text(tr("Writes every file the audit opened."))
                    .clicked()
                {
                    md = true;
                }
                if ui.button(tr("Export audit report…")).clicked() {
                    report = true;
                }
            });
        });
        self.ws_win.audit = held;
        if let Some(f) = filter {
            if let Some(a) = self.ws_win.audit.as_mut() {
                a.filter = f;
                a.reveal_rows();
            }
        }
        if let Some(i) = open {
            self.open_audit_file(i);
        }
        if json {
            self.export_audit(false);
        }
        if md {
            self.export_audit(true);
        }
        if report {
            self.export_audit_report();
        }
    }
}

/// One audit the window hands a worker: the manifest, the scope it covers and the checks the
/// toolbar turned on.
struct AuditRequest {
    index: PathBuf,
    scope: AuditScope,
    want: Vec<String>,
    ledgers: Vec<PathBuf>,
    schema: bool,
    shape: Option<PathBuf>,
    chat: bool,
}

/// Opens the index and audits the files this scope covers, in a worker thread. A selection is
/// resolved against the manifest rather than the window's own rows because `changed` is measured
/// against the stamp the index was built with: a row on screen holds what the file is now, and a
/// file compared with itself is always clean.
fn read_audit(request: AuditRequest, progress: &Progress, cancel: &CancelToken) -> Audited {
    let AuditRequest {
        index,
        scope,
        want,
        ledgers,
        schema,
        shape,
        chat,
    } = request;
    // The reason the index failed is shown in the folder's own words, the way a failed read of the
    // manifest reports it everywhere else in this window.
    let mut m = match Manifest::open(&index) {
        Ok(m) => m,
        Err(e) => return Audited::failed(scope, e.to_string()),
    };
    let shape_reference = match &shape {
        Some(path) => match verilume::workspace::read_shape_reference(path, cancel) {
            Ok(reference) => Some(reference),
            Err(e) => return Audited::failed(scope, e),
        },
        None => None,
    };
    let root = m.root();
    let wanted: Option<HashSet<&str>> = match scope {
        AuditScope::Everything => None,
        AuditScope::Selection => Some(want.iter().map(|s| s.as_str()).collect()),
    };
    let mut entries: Vec<Entry> = Vec::new();
    let mut named = 0u64;
    // Only true when the walk saw the index empty. A cancelled read cannot name what it did not
    // reach, and saying so is the difference between a short audit and an incomplete one.
    let mut counted = false;
    loop {
        if cancel.is_cancelled() {
            break;
        }
        let next = match m.next_entry() {
            Ok(Some(e)) => Some(e),
            Ok(None) => {
                counted = true;
                None
            }
            Err(e) => return Audited::failed(scope, e.to_string()),
        };
        let Some(entry) = next else { break };
        named += 1;
        // Past the cap the index is counted and not stored, so the header can say how much of
        // it was never opened without holding a row for every file that was not.
        let keep = match wanted {
            None => (entries.len() as u64) < AUDIT_MAX,
            Some(ref w) => w.contains(entry.path.as_str()),
        };
        if keep {
            entries.push(entry);
        }
        // A choice is small and known, so once every chosen path has been found there is nothing
        // left for this walk to do, and a million files it will not audit are not worth parsing.
        if wanted.is_some() && entries.len() == want.len() {
            counted = true;
            break;
        }
    }
    let opts = AuditOpts {
        progress: Some(progress),
        max: AUDIT_MAX,
        schema,
        shape: shape_reference.as_ref(),
        chat,
        ..AuditOpts::new(cancel)
    };
    // The bar covers the reading rather than the walk, because a manifest header does not say how
    // many entries it holds: the count it is given is the number of files this audit means to open.
    progress.set_total(entries.len() as u64);
    let mut run = match audit_entries_with_ledgers(&root, &entries, &opts, &ledgers) {
        Ok(run) => run,
        Err(e) => return Audited::failed(scope, e),
    };
    // The walk gave up before the index was empty, which no row can tell from the inside.
    run.cancelled |= !counted;
    let named = match scope {
        AuditScope::Selection => Some(want.len() as u64),
        AuditScope::Everything if counted => Some(named),
        AuditScope::Everything => None,
    };
    Audited {
        scope,
        run,
        named,
        error: None,
    }
}

/// The first thing a row has to say, with the line it sits on when the checker gave one.
fn problem_note(r: &AuditRow) -> String {
    let said = r
        .error
        .as_deref()
        .or_else(|| r.details.first().map(|d| d.as_str()))
        .unwrap_or("");
    match (r.first_line, said.is_empty()) {
        (Some(line), false) => format!("line {line}: {said}"),
        (Some(line), true) => format!("line {line}"),
        (None, _) => said.to_string(),
    }
}

/// One row of the list: the word the CLI prints for the same condition, how much the checker
/// counted, the name, and the first thing said about it. A row with nothing to say shows its
/// word and its name, which is the audit reporting that it looked and found nothing rather than
/// an empty cell.
pub(crate) fn audit_line(r: &AuditRow) -> String {
    let note = problem_note(r);
    if note.is_empty() {
        format!("{:<12}{:>6}  {}", r.status.word(), r.findings, r.path)
    } else {
        format!(
            "{:<12}{:>6}  {}   {}",
            r.status.word(),
            r.findings,
            r.path,
            note
        )
    }
}

/// The audit in the shared report model: one row per file the audit opened, with the file's real
/// readable path and the audit's own words, plus a cancelled row for files the run never reached.
/// A skipped or missing file is never counted as done.
pub(crate) fn audit_report(run: &AuditRun, scope: AuditScope, named: Option<u64>) -> Report {
    verilume::workspace::audit_report(run, scope.key(), named)
}

/// The audit in the same machine form the CLI writes, with the two facts only a window run knows:
/// which scope was asked for, and how much of it was never opened.
pub(crate) fn audit_json(run: &AuditRun, scope: AuditScope, named: Option<u64>) -> String {
    let c = &run.counts;
    let left = named.map(|n| n.saturating_sub(run.rows.len() as u64));
    serde_json::json!({
        "command": "workspace audit",
        "reported_by": "gui",
        "scope": scope.key(),
        "root": display_path(&run.root),
        "files": run.rows.len(),
        "files_not_opened": left,
        "checked_formats": checked_formats(),
        "ledgers": run
            .ledgers
            .iter()
            .map(|p| display_path(p))
            .collect::<Vec<String>>(),
        "schema": run.schema,
        "shape": run.shape.as_ref().map(|p| display_path(p)),
        "chat": run.chat,
        "ok": c.ok,
        "findings": c.findings,
        "changed": c.changed,
        "missing": c.missing,
        "unreadable": c.unreadable,
        "skipped": c.skipped,
        "skipped_binary": c.skipped_binary,
        "over_limit": run.over_limit,
        "truncated": run.truncated,
        "cancelled": run.cancelled,
        "skipped_over_limit": run.skips.total(),
        "limit_bytes": run.skips.limit_bytes(),
        "skips": run.skips.json(),
        "rows": run.rows,
    })
    .to_string()
}

/// One value of a table cell: a path or a complaint can hold a newline or a bar, and a report whose
/// rows no longer line up is a report nobody can read.
fn cell(s: &str) -> String {
    s.replace('|', "\\|").replace(['\n', '\r', '\t'], " ")
}

/// The audit as a document. The Markdown lists the files with something to report and says so,
/// because a table of fifty thousand `ok` rows hides the four lines someone needs; the JSON beside
/// it is the complete answer for anything that has to count them.
pub(crate) fn audit_markdown(run: &AuditRun, scope: AuditScope, named: Option<u64>) -> String {
    let c = &run.counts;
    let left = named.map(|n| n.saturating_sub(run.rows.len() as u64));
    let attention = c.findings + c.changed + c.missing + c.unreadable;
    let mut out = String::new();
    let _ = writeln!(out, "# workspace audit ({})\n", scope.key());
    let _ = writeln!(out, "root: {}", display_path(&run.root));
    if run.schema {
        let _ = writeln!(out, "JSON schema findings were counted");
    }
    if run.chat {
        let _ = writeln!(out, "JSON Lines checked as chat records");
    }
    if let Some(shape) = &run.shape {
        let _ = writeln!(out, "JSON shape reference: {}", display_path(shape));
    }
    if !run.ledgers.is_empty() {
        let names = run
            .ledgers
            .iter()
            .map(|p| display_path(p))
            .collect::<Vec<String>>()
            .join(", ");
        let _ = writeln!(out, "checked against repair ledgers: {names}");
    }
    let _ = writeln!(out, "files opened: {}", fmt_count(run.rows.len() as u64));
    match left {
        Some(0) | None => {}
        Some(n) => {
            let _ = writeln!(out, "files not opened: {}", fmt_count(n));
        }
    }
    let _ = writeln!(out, "need looking at: {}\n", fmt_count(attention));
    let _ = writeln!(out, "| status | files |");
    let _ = writeln!(out, "| --- | ---: |");
    for s in [
        AuditStatus::Findings,
        AuditStatus::Changed,
        AuditStatus::Missing,
        AuditStatus::Unreadable,
        AuditStatus::Skipped,
        AuditStatus::SkippedBinary,
        AuditStatus::Ok,
    ] {
        let n = match s {
            AuditStatus::Ok => c.ok,
            AuditStatus::Findings => c.findings,
            AuditStatus::Changed => c.changed,
            AuditStatus::Missing => c.missing,
            AuditStatus::Unreadable => c.unreadable,
            AuditStatus::Skipped => c.skipped,
            AuditStatus::SkippedBinary => c.skipped_binary,
        };
        if n == 0 {
            continue;
        }
        let _ = writeln!(out, "| {} | {} |", s.word(), fmt_count(n));
    }
    let _ = writeln!(
        out,
        "\nChecked formats: {}. Any other file is opened and compared with the index and reads \
         `ok` because no checker looks inside it.",
        checked_formats().join(", ")
    );
    if run.over_limit {
        let _ = writeln!(
            out,
            "\nSome file had more to say than {} lines, so its count outruns the lines shown.",
            verilume::workspace::DEFAULT_LIMIT
        );
    }
    if let Some(n) = run.skips.notice() {
        let _ = writeln!(out, "\nShort of the whole file: {n}");
    }
    if run.cancelled {
        let _ = writeln!(out, "\nThe audit stopped before it finished.");
    }
    let _ = writeln!(
        out,
        "\nRows with nothing to report are left out. The JSON export lists every file.\n"
    );
    let _ = writeln!(out, "| status | findings | path | first problem |");
    let _ = writeln!(out, "| --- | ---: | --- | --- |");
    let mut shown = 0usize;
    for r in &run.rows {
        if r.status == AuditStatus::Ok {
            continue;
        }
        let note = problem_note(r);
        let _ = writeln!(
            out,
            "| {} | {} | {} | {} |",
            r.status.word(),
            fmt_count(r.findings),
            cell(&r.path),
            cell(&note)
        );
        shown += 1;
    }
    if shown == 0 {
        let _ = writeln!(out, "|  |  |  |");
    }
    out
}
