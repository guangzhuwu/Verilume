//! File → Repair records from a patch file…: the batch repair of the command line, run on the file
//! this document shows. The patch file holds the records as they should be, and a campaign's rounds
//! are added one after another: their corrections merge into one set, which two files that say
//! different things about one field refuse to decide by order. The window first says what would
//! change and writes nothing, then repairs through a temp file with a ledger beside the records, so
//! the run can be undone record for record.

use std::path::{Path, PathBuf};

use verilume::file::display_path;
use verilume::jobs::{CancelToken, Progress};
use verilume::proposal;
use verilume::readback::{self, ProofStatus};
use verilume::repair::{self, Outcome};
use verilume::report::{self, Report, Row as ReportRow, Status};
use verilume::witness::Witness;

use super::filter_panel::{file_name, fmt_count};
use super::i18n::{tr, trf};
use super::native_dialog;
use super::ops::stale_words;
use super::report_export;
use super::tasks::TaskOutcome;
use super::{same_path, VerilumeApp};

/// Which question a finished run answered.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    /// What would the patch change, writing nothing.
    Preview,
    /// The repair, moved into place.
    Applied,
    /// The values from before, put back from the ledger.
    Restored,
    /// What the rounds left, put back from the ledger: the same file the undo reads, read the other way.
    Replayed,
    /// Does the file say what the patches say?
    Checked,
}

impl Kind {
    /// Does this run read a ledger rather than the patch files? Its rules and its counts come from the
    /// rounds, so the window's own rules about patches say nothing about it.
    fn reads_ledger(self) -> bool {
        matches!(self, Kind::Restored | Kind::Replayed)
    }
}

/// What one run came to for one records file.
#[derive(Clone)]
pub struct FileRun {
    pub target: PathBuf,
    /// The counts, or the words that say why there are none.
    pub result: Result<Outcome, String>,
    /// What the file still fails to say, for a run that only asked.
    pub check: Option<repair::Check>,
    /// Where the undo record of this run went, or the ledger the values came from.
    pub ledger: Option<PathBuf>,
}

/// A run, as its worker hands it back.
pub struct Run {
    pub kind: Kind,
    /// One entry per records file the run reached, in the order the window named them.
    pub files: Vec<FileRun>,
    /// Whether the run stopped before every chosen file was reached. The files already written
    /// keep their place here, so their undo record is not lost with the cancelled remainder.
    pub cancelled: bool,
}

/// The ledger a single records file keeps beside itself when the window opens.
fn ledger_beside(target: &Path) -> PathBuf {
    let stem = target
        .file_stem()
        .map(|s| s.to_string_lossy().into_owned())
        .unwrap_or_else(|| "records".into());
    target
        .parent()
        .unwrap_or(Path::new("."))
        .join(format!("{stem}.verilume-ledger.jsonl"))
}

/// One ledger for every file a batch repairs: the rounds name the file each entry came from, so
/// one undo record can put the whole batch back record for record.
fn batch_ledger(first: &Path) -> PathBuf {
    first
        .parent()
        .unwrap_or(Path::new("."))
        .join("repair-batch.verilume-ledger.jsonl")
}

/// What the window holds between frames: the records file, the patch files, the key, the ledger, and
/// what the runs said.
#[derive(Default)]
pub struct RepairUi {
    pub open: bool,
    /// The records file — the document's own, or the first of a workspace selection.
    pub target: PathBuf,
    /// The rest of a workspace selection, when one repair run reaches several records files.
    pub others: Vec<PathBuf>,
    /// The patch files, in the order they were added, which merge into one set of corrections.
    pub patches: Vec<PathBuf>,
    /// Key fields, comma separated, as `--key` takes them.
    pub key: String,
    /// Write only the fields a record already has, so a misspelling in a patch is named instead of
    /// becoming a field of its own.
    pub no_add: bool,
    /// Fields the run never writes, comma separated, as `--protect` takes them: the ones a campaign
    /// decided belong to something else, whatever the patches say about them.
    pub protect: String,
    /// The fields a run writes, comma separated, as `--write-only` takes them: a patch of whole
    /// records says more than a round was asked to change, and this is the rule that holds when the
    /// corpus grows a column nobody thought about.
    pub write_only: String,
    /// Where the undo record goes.
    pub ledger: PathBuf,
    /// The workspace root and proposal id when the window was opened from the proposals inbox, so a
    /// successful apply can be linked back to that proposal without touching its metadata.
    pub proposal_source: Option<(PathBuf, String)>,
    /// A run in flight: the buttons wait, and the window says what it is waiting for. The task that
    /// owns it frees the window when the run is cancelled instead of answering with a result.
    pub busy: Option<Kind>,
    pub task: Option<u64>,
    /// What the last preview found.
    pub preview: Option<Outcome>,
    /// The per-file answer of that preview, so a batch can break its totals down by file.
    pub preview_files: Vec<FileRun>,
    /// The files of the newest run, so each file's proof status stays visible after it finishes.
    pub last_files: Vec<FileRun>,
    /// What the newest run asked.
    pub last_kind: Option<Kind>,
    /// The ledger of a run that landed, which is all an undo needs.
    pub landed: Option<PathBuf>,
    /// The files the landed or restored run changed, which is the scope of its undo or replay.
    pub landed_files: Vec<PathBuf>,
    /// The files of the newest run that failed, so a batch names each one after the dialog closes.
    pub failed_files: Vec<(PathBuf, String)>,
    /// A report save in flight, which disables the buttons while the pair is written.
    pub saving: bool,
    /// The newest run as the shared report, kept until the next run replaces it.
    pub report: Option<Report>,
    /// What the last check of the file found, which a run that writes takes back.
    pub checked: Option<repair::Check>,
    /// What the last run said, kept on screen while the window is open.
    pub note: String,
}

/// A comma list of field names as the command line takes one: trimmed, with blanks dropped and a
/// name given twice counting once.
fn field_names(list: &str) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for f in list.split(',') {
        let f = f.trim();
        if !f.is_empty() && !out.iter().any(|k| k == f) {
            out.push(f.to_string());
        }
    }
    out
}

impl RepairUi {
    /// Puts the window on a fresh set of records files and patches.
    fn begin(
        &mut self,
        target: PathBuf,
        others: Vec<PathBuf>,
        patches: Vec<PathBuf>,
        ledger: PathBuf,
    ) {
        self.open = true;
        self.target = target;
        self.others = others;
        self.patches = patches;
        self.key = repair::DEFAULT_KEY.into();
        self.no_add = false;
        self.protect = String::new();
        self.write_only = String::new();
        self.ledger = ledger;
        self.proposal_source = None;
        self.preview = None;
        self.preview_files.clear();
        self.last_files.clear();
        self.last_kind = None;
        self.landed = None;
        self.landed_files.clear();
        self.failed_files.clear();
        self.checked = None;
        self.report = None;
        self.note = String::new();
    }

    /// Every records file this window acts on, in the order the window names them.
    fn target_paths(&self) -> Vec<PathBuf> {
        let mut out = Vec::with_capacity(1 + self.others.len());
        out.push(self.target.clone());
        out.extend(self.others.iter().cloned());
        out
    }

    /// The key fields as the engine wants them, with the command line's default when the box is empty.
    fn key_fields(&self) -> Vec<String> {
        let mut out = field_names(&self.key);
        if out.is_empty() {
            out.push(repair::DEFAULT_KEY.to_string());
        }
        out
    }

    /// The fields to hold back. An empty list is itself an answer: nothing is protected, and a
    /// default field would be a rule the user never asked for.
    fn protected_fields(&self) -> Vec<String> {
        field_names(&self.protect)
    }

    /// The fields a run writes, and no other. Empty means the window names no such list, which is
    /// the same answer as naming every field there is.
    fn written_fields(&self) -> Vec<String> {
        field_names(&self.write_only)
    }
}

/// Links a successful proposal apply back to the proposal it came from. Only a real apply that
/// changed records and wrote a ledger gets a record; previews, failures and no-change runs write
/// nothing.
fn record_proposal_apply(
    source: &Option<(PathBuf, String)>,
    kind: Kind,
    changed: usize,
    target: &Path,
    ledger: Option<&Path>,
) -> Result<(), String> {
    if kind != Kind::Applied || changed == 0 {
        return Ok(());
    }
    let (Some((root, id)), Some(ledger)) = (source, ledger) else {
        return Ok(());
    };
    proposal::mark_applied(root, id, target, ledger).map(|_| ())
}

/// The visible word for a file's read-back status.
fn proof_word(status: ProofStatus) -> Option<&'static str> {
    match status {
        ProofStatus::NotChecked => None,
        ProofStatus::Confirmed => Some(tr("Confirmed")),
        ProofStatus::Unconfirmed => Some(tr("Unconfirmed")),
        ProofStatus::Drifted => Some(tr("Drifted")),
    }
}

/// The summary line that states the three proof counts.
fn proof_summary(confirmed: u64, unconfirmed: u64, drifted: u64) -> String {
    trf(
        "Proof: {confirmed} confirmed, {unconfirmed} unconfirmed, {drifted} drifted.",
        &[
            ("confirmed", &confirmed.to_string()),
            ("unconfirmed", &unconfirmed.to_string()),
            ("drifted", &drifted.to_string()),
        ],
    )
}

/// One finished repair run as the shared report: one row for every records file it reached.
fn repair_report(run: &Run, ui: &RepairUi) -> Report {
    let mut report = Report::new("verilume", env!("CARGO_PKG_VERSION"), report::now());
    let kind_word = match run.kind {
        Kind::Preview => "preview",
        Kind::Applied => "repair",
        Kind::Restored => "undo",
        Kind::Replayed => "replay",
        Kind::Checked => "check",
    };
    report.notice(format!("run: {kind_word}"));
    if run.cancelled {
        report.notice("stopped before every chosen file was reached");
    }
    let ledger = run
        .files
        .iter()
        .find_map(|f| f.ledger.clone())
        .unwrap_or_else(|| ui.ledger.clone());
    let inputs: Vec<String> = if run.kind.reads_ledger() {
        vec![display_path(&ledger)]
    } else {
        ui.patches.iter().map(|p| display_path(p)).collect()
    };
    if run.kind.reads_ledger() {
        report.notice(format!("ledger: {}", display_path(&ledger)));
    } else if !inputs.is_empty() {
        report.notice(format!("patches: {}", inputs.join(", ")));
    }
    if run.kind == Kind::Applied {
        report.notice(format!("undo record: {}", display_path(&ledger)));
    }
    report.notice(format!("key fields: {}", ui.key_fields().join(",")));
    if ui.no_add {
        report.notice("rule: never add a field the record does not have");
    }
    if !ui.protect.trim().is_empty() {
        report.notice(format!(
            "rule: protected fields: {}",
            ui.protected_fields().join(",")
        ));
    }
    if !ui.write_only.trim().is_empty() {
        report.notice(format!(
            "rule: write only fields: {}",
            ui.written_fields().join(",")
        ));
    }
    for file in &run.files {
        let target = display_path(&file.target);
        match &file.result {
            Err(e) => {
                report.push(
                    ReportRow::new(target, Status::Refused, e.clone()).with_inputs(inputs.clone()),
                );
            }
            Ok(_) if run.kind == Kind::Checked => {
                let ok = file.check.as_ref().is_some_and(|c| c.is_ok());
                let absent = file
                    .check
                    .as_ref()
                    .map_or(0, |c| (c.wrong.len() + c.absent.len()) as u64);
                let reason = match &file.check {
                    Some(c) if c.is_ok() => "the file says what every correction says".to_string(),
                    Some(c) => {
                        format!("the file does not hold {absent} corrections: {}", c.words())
                    }
                    None => "the check ended without a verdict".to_string(),
                };
                let status = if ok { Status::Ok } else { Status::Findings };
                report.push(
                    ReportRow::new(target, status, reason)
                        .with_inputs(inputs.clone())
                        .with_counts(0, 0, absent)
                        .with_verified(ok),
                );
            }
            Ok(o) => {
                let written = o.applied.len() as u64;
                let changed = if run.kind == Kind::Preview {
                    written
                } else {
                    o.confirmed
                };
                let refused = o.unwritten(false) as u64;
                let held = o.kept.len() as u64;
                let not_taken = refused + held;
                let mut reason = if run.kind == Kind::Preview {
                    format!(
                        "preview only: {changed} of {} records would change, {} already say so",
                        o.records, o.already
                    )
                } else {
                    let verb = match run.kind {
                        Kind::Restored => "restored",
                        Kind::Replayed => "replayed",
                        _ => "repaired",
                    };
                    if changed == 0 && o.already == 0 {
                        "nothing needed changing".to_string()
                    } else {
                        format!("{verb} {changed} records; {} already agreed", o.already)
                    }
                };
                if refused > 0 {
                    reason.push_str(&format!("; {refused} corrections the file would not take"));
                }
                if held > 0 {
                    reason.push_str(&format!("; {held} fields held back by the rule"));
                }
                if run.kind != Kind::Preview && (o.unconfirmed > 0 || o.drifted > 0) {
                    reason.push_str(&readback::summary_suffix(
                        o.unconfirmed,
                        o.drifted,
                        &o.not_confirmed,
                    ));
                }
                if o.untouched > 0 {
                    reason.push_str(&format!("; {} lines left as they were", o.untouched));
                }
                let status = match run.kind {
                    Kind::Preview => Status::Findings,
                    _ if (changed == 0 && o.already == 0)
                        || not_taken > 0
                        || o.unconfirmed > 0
                        || o.drifted > 0 =>
                    {
                        Status::Findings
                    }
                    _ => Status::Ok,
                };
                let row = if run.kind == Kind::Preview {
                    ReportRow::new(target, status, reason)
                        .with_inputs(inputs.clone())
                        .with_counts(0, o.already, changed + not_taken)
                } else {
                    ReportRow::new(target, status, reason)
                        .with_inputs(inputs.clone())
                        .with_counts(changed, o.already, not_taken)
                };
                report.push(row);
            }
        }
    }
    report
}

/// Adds up what several records files would change or did change, leaving the per-file rows in
/// `Run::files`. The codec comes from the first file that answered, which is only used when the
/// window has one file; a batch breaks its lists down from `preview_files` instead.
fn combined_preview(files: &[FileRun]) -> Option<Outcome> {
    let mut all: Option<Outcome> = None;
    for file in files {
        let Ok(o) = &file.result else { continue };
        match &mut all {
            Some(t) => {
                t.records = t.records.saturating_add(o.records);
                t.applied.extend(o.applied.iter().cloned());
                t.already = t.already.saturating_add(o.already);
                t.missing.extend(o.missing.iter().cloned());
                t.ambiguous.extend(o.ambiguous.iter().cloned());
                t.untouched = t.untouched.saturating_add(o.untouched);
                t.repeated = t.repeated.saturating_add(o.repeated);
                t.novel.extend(o.novel.iter().cloned());
                t.kept.extend(o.kept.iter().cloned());
            }
            None => all = Some(o.clone()),
        }
    }
    all
}

/// The verdict of several checks: one file's verdict stands as it is, and a batch qualifies every
/// disagreeing key with the file that holds it so the list still names where to look.
fn combined_check(files: &[FileRun]) -> Option<repair::Check> {
    let many = files.len() > 1;
    let mut all = repair::Check::default();
    let mut found = false;
    for file in files {
        let Some(check) = &file.check else { continue };
        found = true;
        if !many {
            return Some(check.clone());
        }
        for key in &check.wrong {
            all.wrong
                .push(format!("{}: {key}", file_name(&file.target)));
        }
        all.drifted.extend(check.drifted.iter().cloned());
        all.absent.extend(check.absent.iter().cloned());
    }
    found.then_some(all)
}

/// One refused field as the preview lists it, naming the round that asked and the field the
/// record calls almost the same thing.
fn novel_line(n: &repair::Novel) -> String {
    let mut from = Vec::new();
    if let Some(f) = &n.patch {
        from.push(format!("{}:{}", file_name(f), n.line));
    }
    if let Some(near) = &n.near {
        from.push(format!("→ {near}"));
    }
    match from.is_empty() {
        true => format!("{}.{}", n.key_json, n.field),
        false => format!("{}.{} ({})", n.key_json, n.field, from.join(", ")),
    }
}

/// One field the rule held back, with the round that asked for it.
fn kept_line(k: &repair::Kept) -> String {
    match &k.patch {
        Some(f) => format!("{}.{} ({}:{})", k.key_json, k.field, file_name(f), k.line),
        None => format!("{}.{}", k.key_json, k.field),
    }
}

/// One record the preview would rewrite, with the value on each side of every field.
fn edit_line(o: &Outcome, x: &repair::Applied) -> String {
    let fields: Vec<String> = x
        .edits
        .iter()
        .map(|e| {
            let before = e
                .before
                .as_ref()
                .map(|v| o.codec.decode_lossy(v))
                .unwrap_or_else(|| "—".into());
            format!(
                "{}: {before} → {}",
                e.field,
                String::from_utf8_lossy(&e.after)
            )
        })
        .collect();
    format!("{} {} {}", x.line, x.key_json, fields.join(", "))
}

impl VerilumeApp {
    /// The patch files a question about a records file is asked with: one picker with one set of
    /// filters, so the doors into the window cannot drift apart.
    fn patch_picker(&self) -> Option<Vec<PathBuf>> {
        native_dialog::file()
            .set_title(tr("Choose the patch file"))
            .add_filter("JSON Lines, JSON", &["jsonl", "json", "ndjson"])
            .add_filter("*", &["*"])
            .pick_files()
    }

    pub(crate) fn repair_records(&mut self) {
        let Some(d) = self.docs.get(self.active) else {
            return;
        };
        if !d.is_ready() || d.temporary {
            return;
        }
        let Some(target) = d.path.clone() else {
            return;
        };
        // The repair writes the file on disk, so edits that never reached it would be stepped over —
        // or, once the file is read back, lost.
        if d.is_modified() {
            self.error = Some(tr(
                "This window has changes that are not in the file. Save it (Ctrl+S) first, then repair the file.",
            )
            .into());
            return;
        }
        let Some(patches) = self.patch_picker() else {
            return;
        };
        self.open_repair_all(target, patches);
    }

    /// Asks whether the file on disk already says what the patches say, which is the question a
    /// campaign asks after a round landed rather than before it. Unsaved edits in the tab are no
    /// reason to refuse it: this run reads the file and writes nothing, and the answer is about the
    /// file. The window is the repair window, so the rules that shaped the answer (the key, the
    /// protected fields) are the ones on screen rather than ones a refusal cannot show.
    pub(crate) fn verify_file(&mut self) {
        let Some(d) = self.docs.get(self.active) else {
            return;
        };
        if !d.is_ready() || d.temporary {
            return;
        }
        let Some(target) = d.path.clone() else {
            return;
        };
        let Some(patches) = self.patch_picker() else {
            return;
        };
        if patches.is_empty() {
            return;
        }
        self.open_repair_check(target, patches);
    }

    /// Opens the window on a records file and its patches and asks what the patches would change.
    pub(crate) fn open_repair_all(&mut self, target: PathBuf, patches: Vec<PathBuf>) {
        self.open_repair_on(target, patches, Kind::Preview);
    }

    /// Opens the window on a proposal's patch under the key the proposal named. The patch is one
    /// file and the records are its target; the run previews before anything is written.
    pub(crate) fn open_repair_proposal(
        &mut self,
        root: PathBuf,
        id: String,
        target: PathBuf,
        patch: PathBuf,
        key: &[String],
    ) {
        let ledger = ledger_beside(&target);
        self.repair.begin(target, Vec::new(), vec![patch], ledger);
        self.repair.proposal_source = Some((root, id));
        self.repair.key = key.join(",");
        self.repair_run(Kind::Preview);
    }

    /// The same window, opened on whether the file already says what the patches say.
    pub(crate) fn open_repair_check(&mut self, target: PathBuf, patches: Vec<PathBuf>) {
        self.open_repair_on(target, patches, Kind::Checked);
    }

    /// Opens the window on a records file and its correcting patches, and asks `first` of them.
    /// Split from the file picker so a drag, a saved search or a test can reach the same place.
    fn open_repair_on(&mut self, target: PathBuf, patches: Vec<PathBuf>, first: Kind) {
        let ledger = ledger_beside(&target);
        self.repair.begin(target, Vec::new(), patches, ledger);
        self.repair_run(first);
    }

    /// Opens the window on a workspace selection: the chosen records files share one patch list,
    /// one set of rules and one ledger, and the first preview waits until patches are added.
    pub(crate) fn open_repair_batch(&mut self, files: Vec<PathBuf>) {
        let mut targets: Vec<PathBuf> = Vec::new();
        for file in files {
            if !targets.iter().any(|held| same_path(held, &file)) {
                targets.push(file);
            }
        }
        let Some(first) = targets.first().cloned() else {
            self.error = Some(tr("Choose rows first, then ask for a repair.").into());
            return;
        };
        // The repair writes the file on disk, so edits that never reached it would be stepped over
        // or lost once the file is read back, exactly as they would for the single-file entry.
        let edited = self.docs.iter().any(|d| {
            d.is_modified()
                && d.path
                    .as_ref()
                    .is_some_and(|p| targets.iter().any(|t| same_path(p, t)))
        });
        if edited {
            self.error = Some(
                tr(
                    "This window has changes that are not in the file. Save it (Ctrl+S) first, \
                     then repair the file.",
                )
                .into(),
            );
            return;
        }
        targets.remove(0);
        let ledger = if targets.is_empty() {
            ledger_beside(&first)
        } else {
            batch_ledger(&first)
        };
        self.repair.begin(first, targets, Vec::new(), ledger);
    }

    /// Runs one of the five questions the window asks, on a worker with the status bar's Cancel.
    pub(crate) fn repair_run(&mut self, kind: Kind) {
        let ui = &self.repair;
        // An undo takes its corrections from the ledger of the run it undoes, not from the patches,
        // so the files the window names stay the ones the user chose. After a batch landed, the
        // undone and replayed files are the ones that run changed rather than the whole selection.
        let targets = if kind.reads_ledger() && !ui.landed_files.is_empty() {
            ui.landed_files.clone()
        } else {
            ui.target_paths()
        };
        let (patches, undo_from, key, ledger) = (
            ui.patches.clone(),
            ui.landed.clone().unwrap_or_default(),
            ui.key_fields(),
            ui.ledger.clone(),
        );
        // Whether a patch may give a record a field it never had, and which fields the run must not
        // write at all: the same rules for the look, the write and the check afterwards, or the window
        // would disagree with itself.
        let (no_add, protect, written) = (ui.no_add, ui.protected_fields(), ui.written_fields());
        if !kind.reads_ledger() {
            if patches.is_empty() {
                self.repair_refused(tr("Choose the patch file first."));
                return;
            }
            // A records file among the patches would be correcting itself, which is a name a
            // pattern or a careless pick gets wrong more than a patch clash ever is.
            if let Some(one) = patches
                .iter()
                .find(|p| targets.iter().any(|t| same_path(p, t)))
            {
                let words = trf(
                    "A patch file is the records file, which cannot correct itself: {file}",
                    &[("file", &file_name(one))],
                );
                self.repair_refused(&words);
                return;
            }
        }
        // Without a place for the undo record, a repair is a change no one can take back.
        if kind == Kind::Applied && ledger.as_os_str().is_empty() {
            self.repair_refused(tr("Say where the undo record goes before repairing."));
            return;
        }
        // A replay has nothing to read until a ledger is named, and the rounds it writes are the ones
        // that file holds rather than any of the patch list's.
        if kind == Kind::Replayed && ledger.as_os_str().is_empty() {
            self.repair_refused(tr("Say which ledger holds the rounds to put back."));
            return;
        }
        self.repair.busy = Some(kind);
        self.repair.preview = if kind == Kind::Preview {
            self.repair.preview_files.clear();
            None
        } else {
            self.repair.preview.clone()
        };
        // Whatever the run says about the file, the verdict of the last check is a file that may
        // still be moving.
        self.repair.checked = None;
        self.repair.failed_files.clear();
        let label = match kind {
            Kind::Preview => tr("Checking what would change"),
            Kind::Applied => tr("Repairing"),
            Kind::Restored => tr("Restoring"),
            Kind::Replayed => tr("Replaying"),
            Kind::Checked => tr("Verifying the file"),
        }
        .into();
        let ledger_source = match kind {
            Kind::Restored => undo_from.clone(),
            _ => ledger.clone(),
        };
        let run = move |progress: &Progress, cancel: &CancelToken| -> TaskOutcome {
            let fail_all = |e: String| {
                TaskOutcome::Repair(Box::new(Run {
                    kind,
                    files: targets
                        .iter()
                        .map(|target| FileRun {
                            target: target.clone(),
                            result: Err(e.clone()),
                            check: None,
                            ledger: None,
                        })
                        .collect(),
                    cancelled: false,
                }))
            };
            // A ledger carries its own key: what it says a field held is what goes back, and
            // guessing it from the window would undo the wrong records. Its rounds are read once
            // for the whole batch, and each file asks them which entries are its own.
            let rounds = if kind.reads_ledger() {
                match repair::Rounds::read(std::slice::from_ref(&ledger_source)) {
                    Ok(rounds) => Some(rounds),
                    Err(e) => return fail_all(e),
                }
            } else {
                None
            };
            // Several rounds are merged before the records files are read, so the campaign costs
            // one load and a disagreement between two files is named instead of ordered.
            let loaded = if kind.reads_ledger() {
                None
            } else {
                match repair::load_many(&patches, &key) {
                    Ok(fixes) => Some((fixes, key.clone())),
                    Err(e) => return fail_all(e.to_string()),
                }
            };
            // A ledger holds values the file once did have, which is not a patch inventing a
            // field, so the window's rules — rules about patches — say nothing about a run that
            // reads one. The command line refuses the two together, and the window leaves them out
            // instead. The rule is built here because the worker owns the list it borrows.
            let written_rule = repair::Rule {
                no_add,
                keep: &protect,
                only: &written,
            };
            let rule = if kind.reads_ledger() {
                repair::Rule::default()
            } else {
                written_rule
            };
            if kind == Kind::Preview {
                let total = targets
                    .iter()
                    .fold(0u64, |acc, t| acc.saturating_add(repair::work_size(t)));
                progress.set_total(total);
            }
            let mut files: Vec<FileRun> = Vec::with_capacity(targets.len());
            let mut stopped = false;
            for target in &targets {
                if cancel.is_cancelled() {
                    stopped = true;
                    break;
                }
                let undo = rounds.as_ref().map(|rounds| match kind {
                    Kind::Restored => rounds.undo_written(target),
                    Kind::Replayed => rounds.replay_written(target),
                    _ => unreachable!(),
                });
                let undo = match undo {
                    Some(Ok(undo)) => Some(undo),
                    Some(Err(e)) => {
                        files.push(FileRun {
                            target: target.clone(),
                            result: Err(e),
                            check: None,
                            ledger: None,
                        });
                        continue;
                    }
                    None => None,
                };
                let (fixes, target_key) = match &undo {
                    Some(undo) => (undo.fixes.as_slice(), undo.key.as_slice()),
                    None => {
                        let (fixes, key) = loaded.as_ref().expect("patches loaded before the loop");
                        (fixes.as_slice(), key.as_slice())
                    }
                };
                // A check reads the file the patches speak of and writes nothing: it answers
                // whether the file says what they say, which is the question a campaign asks after
                // a round.
                if kind == Kind::Checked {
                    match repair::verify(target, fixes, target_key, rule) {
                        Ok(check) => files.push(FileRun {
                            target: target.clone(),
                            result: Ok(Outcome::default()),
                            check: Some(check),
                            ledger: None,
                        }),
                        Err(e) => files.push(FileRun {
                            target: target.clone(),
                            result: Err(e),
                            check: None,
                            ledger: None,
                        }),
                    }
                    continue;
                }
                if kind == Kind::Preview {
                    let watch = repair::Watch {
                        progress: Some(progress),
                        cancel: Some(cancel),
                        ..Default::default()
                    };
                    let sink = repair::watched(std::io::sink(), &watch);
                    match repair::merge(
                        target,
                        fixes,
                        target_key,
                        rule,
                        &mut std::io::BufWriter::new(sink),
                    ) {
                        Ok(outcome) => files.push(FileRun {
                            target: target.clone(),
                            result: Ok(outcome),
                            check: None,
                            ledger: None,
                        }),
                        Err(_) if cancel.is_cancelled() => {
                            stopped = true;
                            break;
                        }
                        Err(e) => files.push(FileRun {
                            target: target.clone(),
                            result: Err(e),
                            check: None,
                            ledger: None,
                        }),
                    }
                    continue;
                }
                // What the file was before any of this, so the swap can be refused if another
                // program wrote it while the merge ran.
                let was = Witness::at(target);
                let name = file_name(target);
                let watch = repair::Watch {
                    progress: Some(progress),
                    cancel: Some(cancel),
                    ..Default::default()
                };
                // Only a repair needs an undo record: an undo is where the loop ends and a replay
                // reads the very file its own round would go into, so logging either would grow the
                // ledger it reads.
                let record = if kind == Kind::Applied {
                    Some(ledger.as_path())
                } else {
                    None
                };
                let action = match kind {
                    Kind::Applied => "window repair",
                    Kind::Replayed => "window replay",
                    Kind::Restored => "window revert",
                    _ => "window preview",
                };
                let r = match verilume::attribution::with_attribution(
                    verilume::attribution::Origin::Window,
                    Some(action),
                    || {
                        repair::in_place(
                            target,
                            fixes,
                            target_key,
                            rule,
                            record,
                            false,
                            &watch,
                            || {
                                was.as_ref()
                                    .and_then(|w| w.stale(target))
                                    .map(|s| stale_words(s, &name))
                            },
                        )
                    },
                ) {
                    Ok(r) => r,
                    Err(e) => Err(e),
                };
                match r {
                    Ok(outcome) => files.push(FileRun {
                        target: target.clone(),
                        result: Ok(outcome),
                        check: None,
                        // The file the run speaks of: where its undo went, or where its values came
                        // from.
                        ledger: Some(match kind {
                            Kind::Applied | Kind::Replayed => ledger.clone(),
                            _ => undo_from.clone(),
                        }),
                    }),
                    Err(_) if cancel.is_cancelled() => {
                        stopped = true;
                        break;
                    }
                    Err(e) => files.push(FileRun {
                        target: target.clone(),
                        result: Err(e),
                        check: None,
                        ledger: None,
                    }),
                }
            }
            if stopped && (files.is_empty() || matches!(kind, Kind::Preview | Kind::Checked)) {
                return TaskOutcome::Cancelled;
            }
            TaskOutcome::Repair(Box::new(Run {
                kind,
                files,
                cancelled: stopped,
            }))
        };
        self.repair.task = Some(self.spawn_task(label, run));
    }

    /// Says why a run did not start: in the window, beside the files it was asked about, and in the
    /// toast that a click elsewhere does not clear.
    fn repair_refused(&mut self, words: &str) {
        self.repair.note = words.to_string();
        self.error = Some(words.to_string());
    }

    /// Puts the values from before the landed run back, which is all its ledger holds.
    pub(crate) fn repair_undo(&mut self) {
        if self.repair.landed.is_some() {
            self.repair_run(Kind::Restored);
        }
    }

    /// Puts the file back the way its rounds left it, which is the half no patch file carries: a field
    /// a round took out of a record stays out.
    pub(crate) fn repair_replay(&mut self) {
        if !self.repair.ledger.as_os_str().is_empty() {
            self.repair_run(Kind::Replayed);
        }
    }

    pub(super) fn on_repair_done(&mut self, run: Run) {
        self.repair.busy = None;
        let kind = run.kind;
        self.repair.last_kind = Some(kind);
        self.repair.last_files = run.files.clone();
        let many = run.files.len() > 1;
        self.repair.failed_files = run
            .files
            .iter()
            .filter_map(|f| match &f.result {
                Err(e) => Some((f.target.clone(), e.clone())),
                Ok(_) => None,
            })
            .collect();
        // A preview asked for automatically after a write is only refreshing the counts; the report
        // belongs to the write that landed rather than to the look that follows it.
        if !(kind == Kind::Preview && self.repair.landed.is_some()) {
            self.repair.report = Some(repair_report(&run, &self.repair));
        }
        let errors: Vec<String> = self
            .repair
            .failed_files
            .iter()
            .map(|(_, e)| e.clone())
            .collect();
        let failure = (!errors.is_empty()).then(|| {
            let shown = if many {
                errors.join("\n\n")
            } else {
                errors[0].clone()
            };
            let first = errors[0].lines().next().unwrap_or_default().to_string();
            (first, shown)
        });
        match kind {
            Kind::Checked => {
                if let Some(check) = combined_check(&run.files) {
                    self.repair.checked = Some(check);
                }
                if let Some((first, shown)) = failure {
                    self.repair.note = first;
                    self.error = Some(shown);
                }
                return;
            }
            Kind::Preview => {
                self.repair.preview_files = run.files.clone();
                if let Some(preview) = combined_preview(&run.files) {
                    self.repair.preview = Some(preview);
                }
                if let Some((first, shown)) = failure {
                    self.repair.note = first;
                    self.error = Some(shown);
                }
                return;
            }
            Kind::Applied | Kind::Restored | Kind::Replayed => {}
        }
        let mut changed = 0usize;
        let mut novel = 0usize;
        let mut kept = 0usize;
        let mut confirmed_total = 0u64;
        let mut unconfirmed_total = 0u64;
        let mut drifted_total = 0u64;
        let mut touched: Vec<PathBuf> = Vec::new();
        for file in &run.files {
            let Ok(outcome) = &file.result else { continue };
            let n = outcome.applied.len();
            changed += outcome.confirmed as usize;
            novel += outcome.novel.len();
            kept += outcome.kept.len();
            confirmed_total += outcome.confirmed;
            unconfirmed_total += outcome.unconfirmed;
            drifted_total += outcome.drifted;
            if n > 0 {
                touched.push(file.target.clone());
            }
        }
        let ledger = run.files.iter().find_map(|f| f.ledger.clone());
        let proposal_record = record_proposal_apply(
            &self.repair.proposal_source,
            kind,
            changed,
            &self.repair.target,
            ledger.as_deref(),
        );
        if let Some((first, shown)) = failure {
            self.repair.note = first;
            self.error = Some(shown);
        }
        if changed == 0 {
            if errors.is_empty()
                && !touched.is_empty()
                && (unconfirmed_total > 0 || drifted_total > 0)
            {
                self.repair.landed = match (&ledger, kind) {
                    (Some(l), Kind::Applied | Kind::Replayed) => Some(l.clone()),
                    _ => None,
                };
                self.repair.landed_files = touched.clone();
                self.repair.note = proof_summary(confirmed_total, unconfirmed_total, drifted_total);
                self.notify(self.repair.note.clone(), ledger.clone());
                for target in &touched {
                    if let Some(i) = self
                        .docs
                        .iter()
                        .position(|d| d.path.as_deref().is_some_and(|p| same_path(p, target)))
                    {
                        let (tx, waker) = (self.tx.clone(), self.waker.clone());
                        super::reload(&mut self.docs[i], &tx, &waker, false);
                    }
                }
                if self.proposals.open {
                    self.proposals_scan();
                }
                return;
            }
            if errors.is_empty() {
                self.repair.landed = None;
                if kind != Kind::Restored {
                    self.repair.landed_files.clear();
                }
                self.repair.note = if novel > 0 {
                    tr(
                        "Nothing was repaired: the patches spoke only of fields the records do \
                         not have.",
                    )
                    .into()
                } else if kept > 0 {
                    tr(
                        "Nothing was repaired: the rule held back every field the patches \
                         spoke of.",
                    )
                    .into()
                } else {
                    tr("Nothing needed changing.").into()
                };
                self.notify(self.repair.note.clone(), None);
            }
            if self.proposals.open {
                self.proposals_scan();
            }
            return;
        }
        self.repair.landed = match (&ledger, kind) {
            (Some(l), Kind::Applied | Kind::Replayed) => Some(l.clone()),
            _ => None,
        };
        // The files the run moved are the scope of the undo that just happened as well as of the
        // replay that can follow it, so the next ledger run does not sweep the whole batch.
        self.repair.landed_files = touched.clone();
        let ledger_name = ledger.as_ref().map(|p| file_name(p)).unwrap_or_default();
        self.repair.note = match kind {
            Kind::Applied => {
                if touched.len() > 1 {
                    trf(
                        "Repaired {n} records in {files} files; the undo record went to {file}.",
                        &[
                            ("n", &changed.to_string()),
                            ("files", &touched.len().to_string()),
                            ("file", &ledger_name),
                        ],
                    )
                } else {
                    trf(
                        "Repaired {n} records; the undo record went to {file}.",
                        &[("n", &changed.to_string()), ("file", &ledger_name)],
                    )
                }
            }
            Kind::Replayed => {
                if touched.len() > 1 {
                    trf(
                        "Replayed {n} records in {files} files from {file}.",
                        &[
                            ("n", &changed.to_string()),
                            ("files", &touched.len().to_string()),
                            ("file", &ledger_name),
                        ],
                    )
                } else {
                    trf(
                        "Replayed {n} records from {file}.",
                        &[("n", &changed.to_string()), ("file", &ledger_name)],
                    )
                }
            }
            _ => {
                if touched.len() > 1 {
                    trf(
                        "Restored {n} records in {files} files from {file}.",
                        &[
                            ("n", &changed.to_string()),
                            ("files", &touched.len().to_string()),
                            ("file", &ledger_name),
                        ],
                    )
                } else {
                    trf(
                        "Restored {n} records from {file}.",
                        &[("n", &changed.to_string()), ("file", &ledger_name)],
                    )
                }
            }
        };
        if unconfirmed_total > 0 || drifted_total > 0 {
            self.repair.note.push(' ');
            self.repair.note.push_str(&proof_summary(
                confirmed_total,
                unconfirmed_total,
                drifted_total,
            ));
        }
        if let Err(e) = proposal_record {
            if self.repair.note.is_empty() {
                self.repair.note = e.clone();
            } else {
                self.repair.note.push(' ');
                self.repair.note.push_str(&e);
            }
            if self.error.is_none() {
                self.error = Some(e);
            }
        }
        if run.cancelled {
            let stop = tr(
                "Stopped before every chosen file was reached; what was written keeps its undo \
                 record.",
            );
            if self.repair.note.is_empty() {
                self.repair.note = stop.to_string();
            } else {
                self.repair.note.push(' ');
                self.repair.note.push_str(stop);
            }
        }
        // The documents show the files, and the files moved: read them again so a window and its
        // file agree, and so a later Save is not writing over the repair.
        for target in &touched {
            if let Some(i) = self
                .docs
                .iter()
                .position(|d| d.path.as_deref().is_some_and(|p| same_path(p, target)))
            {
                let (tx, waker) = (self.tx.clone(), self.waker.clone());
                super::reload(&mut self.docs[i], &tx, &waker, false);
            }
        }
        self.notify(self.repair.note.clone(), ledger.clone());
        if self.proposals.open {
            self.proposals_scan();
        }
        if self.repair.open && errors.is_empty() && !run.cancelled {
            self.repair_run(Kind::Preview);
        }
    }

    fn cancel_repair_task(&self) {
        if let Some(id) = self.repair.task {
            if let Some(t) = self.tasks.iter().find(|t| t.id == id) {
                t.cancel.cancel();
            }
        }
    }

    pub(super) fn repair_window(&mut self, ctx: &egui::Context) {
        if !self.repair.open {
            if self.repair.busy.is_some() {
                self.cancel_repair_task();
            }
            return;
        }
        let mut open = true;
        let mut add = false;
        let mut clear = false;
        let mut dropped: Option<usize> = None;
        let mut check = false;
        let mut recheck = false;
        let mut verify = false;
        let mut apply = false;
        let mut undo = false;
        let mut replay = false;
        let mut ledger_browse = false;
        let mut save_report = false;
        let ui = &mut self.repair;
        egui::Window::new(tr("Repair records"))
            .open(&mut open)
            .default_size([620.0, 460.0])
            .resizable(true)
            .show(ctx, |w| {
                if ui.others.is_empty() {
                    w.label(trf(
                        "Records file: {file}",
                        &[("file", &file_name(&ui.target))],
                    ));
                } else {
                    let count = 1 + ui.others.len();
                    w.label(trf(
                        "Records files: {n}",
                        &[("n", &fmt_count(count as u64))],
                    ));
                    let names: Vec<String> = std::iter::once(&ui.target)
                        .chain(ui.others.iter())
                        .take(6)
                        .map(|p| file_name(p))
                        .collect();
                    w.weak(egui::RichText::new(names.join(", ")).monospace());
                    if count > names.len() {
                        w.weak(trf(
                            "{n} more names not shown here.",
                            &[("n", &fmt_count((count - names.len()) as u64))],
                        ));
                    }
                }
                w.horizontal(|w| {
                    match ui.patches.as_slice() {
                        [one] => {
                            w.label(trf("Patch file: {file}", &[("file", &file_name(one))]));
                        }
                        many if many.len() > 1 => {
                            w.label(trf(
                                "Patch files: {n}",
                                &[("n", &fmt_count(many.len() as u64))],
                            ));
                        }
                        _ => {
                            w.label(trf("Patch file: {file}", &[("file", "—")]));
                        }
                    }
                    if w.button(tr("Add files…")).clicked() {
                        add = true;
                    }
                    if !ui.patches.is_empty() && w.button(tr("Remove all")).clicked() {
                        clear = true;
                    }
                });
                // Several rounds are one campaign, so each is named where it can be dropped.
                if ui.patches.len() > 1 {
                    egui::ScrollArea::vertical()
                        .max_height(84.0)
                        .auto_shrink([false, true])
                        .show(w, |w| {
                            for (n, p) in ui.patches.iter().enumerate() {
                                w.horizontal(|w| {
                                    if w.small_button(tr("Remove")).clicked() {
                                        dropped = Some(n);
                                    }
                                    w.label(file_name(p));
                                });
                            }
                        });
                }
                w.horizontal(|w| {
                    w.label(tr("Key fields"));
                    w.add(
                        egui::TextEdit::singleline(&mut ui.key)
                            .desired_width(160.0)
                            .hint_text(repair::DEFAULT_KEY),
                    );
                });
                // A rule about the patches, so it is asked beside them: a field the record never had
                // is either new or a misspelling, and only the records file can tell which. Ticking it
                // asks the question again, because the answer moves.
                if w.checkbox(
                    &mut ui.no_add,
                    tr("Never add a field the record does not have"),
                )
                .changed()
                {
                    recheck = true;
                }
                // The other rule a campaign brings: a field another process owns, or one whose value
                // is settled, is named here so no round of patches writes it. Typed, so the question
                // is asked again when the list is finished rather than on every keystroke. The hint is
                // a pair of field names, which no language has a word for.
                w.horizontal(|w| {
                    w.label(tr("Protect fields"));
                    let typed = w.add(
                        egui::TextEdit::singleline(&mut ui.protect)
                            .desired_width(160.0)
                            .hint_text("answer,explanation"),
                    );
                    if typed.lost_focus() && w.input(|i| i.key_pressed(egui::Key::Enter)) {
                        recheck = true;
                    }
                });
                // A patch of whole records is what a generated round leaves behind, and the columns it
                // carries unasked are the ones a person never sees go wrong. Naming what to write is
                // the rule that still holds when the corpus grows a field nobody thought about.
                w.horizontal(|w| {
                    w.label(tr("Write only these fields"));
                    let typed = w.add(
                        egui::TextEdit::singleline(&mut ui.write_only)
                            .desired_width(160.0)
                            .hint_text("analysis"),
                    );
                    if typed.lost_focus() && w.input(|i| i.key_pressed(egui::Key::Enter)) {
                        recheck = true;
                    }
                });
                w.horizontal(|w| {
                    w.label(tr("Undo record (ledger)"));
                    let mut text = ui.ledger.to_string_lossy().into_owned();
                    let edited = w
                        .add(egui::TextEdit::singleline(&mut text).desired_width(280.0))
                        .changed();
                    if edited {
                        ui.ledger = PathBuf::from(text);
                    }
                    if w.button(tr("Browse…")).clicked() {
                        ledger_browse = true;
                    }
                });
                w.separator();
                let busy = ui.busy.is_some() || ui.saving;
                w.horizontal(|w| {
                    w.add_enabled_ui(!busy, |w| {
                        if w.button(tr("Check again")).clicked() {
                            check = true;
                        }
                        let ver = w.add_enabled(
                            !ui.patches.is_empty(),
                            egui::Button::new(tr("Verify the file")),
                        );
                        if ver.clicked() {
                            verify = true;
                        }
                        let n = ui.preview.as_ref().map_or(0, |p| p.applied.len());
                        let label = if n == 0 {
                            tr("Repair records").to_string()
                        } else {
                            trf("Repair {n} records", &[("n", &fmt_count(n as u64))])
                        };
                        if w.add_enabled_ui(ui.preview.is_some(), |w| w.button(&label).clicked())
                            .inner
                        {
                            apply = true;
                        }
                        if w.add_enabled_ui(ui.landed.is_some(), |w| {
                            w.button(tr("Undo this repair"))
                        })
                        .inner
                        .clicked()
                        {
                            undo = true;
                        }
                        // What a ledger says the rounds left is a file no patch list can rewrite: the
                        // field a round took out of a record is gone from the patches too, so asking
                        // for it to stay gone is a question only the ledger answers.
                        let back = w.add_enabled(
                            !ui.ledger.as_os_str().is_empty(),
                            egui::Button::new(tr("Put the rounds back")),
                        );
                        if back.clicked() {
                            replay = true;
                        }
                    });
                    if let Some(kind) = ui.busy {
                        w.spinner();
                        w.label(match kind {
                            Kind::Preview => tr("Checking what would change"),
                            Kind::Applied => tr("Repairing"),
                            Kind::Restored => tr("Restoring"),
                            Kind::Replayed => tr("Replaying"),
                            Kind::Checked => tr("Verifying the file"),
                        });
                    }
                });
                if let Some(p) = &ui.preview {
                    w.strong(trf(
                        "{n} of {total} records will change, {done} already say so.",
                        &[
                            ("n", &fmt_count(p.applied.len() as u64)),
                            ("total", &fmt_count(p.records)),
                            ("done", &fmt_count(p.already)),
                        ],
                    ));
                    let mut extra: Vec<String> = Vec::new();
                    if !p.missing.is_empty() {
                        extra.push(trf(
                            "{n} corrections the file does not have",
                            &[("n", &fmt_count(p.missing.len() as u64))],
                        ));
                    }
                    if !p.ambiguous.is_empty() {
                        extra.push(trf(
                            "{n} keys the file holds more than once",
                            &[("n", &fmt_count(p.ambiguous.len() as u64))],
                        ));
                    }
                    if p.untouched > 0 {
                        extra.push(trf(
                            "{n} lines that are not records",
                            &[("n", &fmt_count(p.untouched))],
                        ));
                    }
                    if !extra.is_empty() {
                        w.weak(extra.join(", "));
                    }
                    if !ui.others.is_empty() {
                        for file in &ui.preview_files {
                            let Ok(o) = &file.result else { continue };
                            w.weak(trf(
                                "File {file}: {n} of {total} records would change, {done} already \
                                 say so.",
                                &[
                                    ("file", &file_name(&file.target)),
                                    ("n", &fmt_count(o.applied.len() as u64)),
                                    ("total", &fmt_count(o.records)),
                                    ("done", &fmt_count(o.already)),
                                ],
                            ));
                        }
                    }
                    // A refused field is the part of the answer a campaign reads by name: it is the
                    // part that says a patch has a misspelling in it. With rounds merged, the name of
                    // the one that asked is what makes the line number mean anything.
                    if !p.novel.is_empty() {
                        let shown: Vec<String> = if ui.others.is_empty() {
                            p.novel.iter().take(12).map(novel_line).collect()
                        } else {
                            let mut out = Vec::new();
                            'files: for file in &ui.preview_files {
                                let Ok(o) = &file.result else { continue };
                                for n in &o.novel {
                                    if out.len() >= 12 {
                                        break 'files;
                                    }
                                    out.push(format!(
                                        "{}: {}",
                                        file_name(&file.target),
                                        novel_line(n)
                                    ));
                                }
                            }
                            out
                        };
                        w.weak(trf(
                            "{n} fields refused: the record does not have them ({list})",
                            &[
                                ("n", &fmt_count(p.novel.len() as u64)),
                                ("list", &shown.join(", ")),
                            ],
                        ));
                        if p.novel.len() > 12 {
                            w.weak(trf(
                                "… and {n} more.",
                                &[("n", &fmt_count((p.novel.len() - 12) as u64))],
                            ));
                        }
                    }
                    // Held back is not refused: the file has these fields and the patch has an opinion
                    // about them, and the rule said the opinion is not this run's to write. The names
                    // are what a campaign checks it did not overstep.
                    if !p.kept.is_empty() {
                        let shown: Vec<String> = if ui.others.is_empty() {
                            p.kept.iter().take(12).map(kept_line).collect()
                        } else {
                            let mut out = Vec::new();
                            'files: for file in &ui.preview_files {
                                let Ok(o) = &file.result else { continue };
                                for k in &o.kept {
                                    if out.len() >= 12 {
                                        break 'files;
                                    }
                                    out.push(format!(
                                        "{}: {}",
                                        file_name(&file.target),
                                        kept_line(k)
                                    ));
                                }
                            }
                            out
                        };
                        w.weak(trf(
                            "{n} fields the rule held back ({list})",
                            &[
                                ("n", &fmt_count(p.kept.len() as u64)),
                                ("list", &shown.join(", ")),
                            ],
                        ));
                        if p.kept.len() > 12 {
                            w.weak(trf(
                                "… and {n} more.",
                                &[("n", &fmt_count((p.kept.len() - 12) as u64))],
                            ));
                        }
                    }
                    if !p.applied.is_empty() {
                        w.separator();
                        egui::ScrollArea::vertical()
                            .max_height(220.0)
                            .auto_shrink([false, true])
                            .show(w, |w| {
                                if ui.others.is_empty() {
                                    for x in p.applied.iter().take(200) {
                                        w.monospace(edit_line(p, x));
                                    }
                                } else {
                                    let mut shown = 0usize;
                                    'files: for file in &ui.preview_files {
                                        let Ok(o) = &file.result else { continue };
                                        for x in &o.applied {
                                            if shown >= 200 {
                                                break 'files;
                                            }
                                            w.monospace(format!(
                                                "{} {}",
                                                file_name(&file.target),
                                                edit_line(o, x)
                                            ));
                                            shown += 1;
                                        }
                                    }
                                }
                                if p.applied.len() > 200 {
                                    w.weak(trf(
                                        "… and {n} more.",
                                        &[("n", &fmt_count((p.applied.len() - 200) as u64))],
                                    ));
                                }
                            });
                    }
                }
                if matches!(
                    ui.last_kind,
                    Some(Kind::Applied | Kind::Restored | Kind::Replayed)
                ) {
                    let mut confirmed = 0u64;
                    let mut unconfirmed = 0u64;
                    let mut drifted = 0u64;
                    for file in &ui.last_files {
                        if let Ok(o) = &file.result {
                            confirmed += o.confirmed;
                            unconfirmed += o.unconfirmed;
                            drifted += o.drifted;
                        }
                    }
                    w.separator();
                    w.strong(proof_summary(confirmed, unconfirmed, drifted));
                    egui::ScrollArea::vertical()
                        .max_height(140.0)
                        .auto_shrink([false, true])
                        .show(w, |w| {
                            for file in &ui.last_files {
                                match &file.result {
                                    Err(e) => {
                                        w.horizontal_wrapped(|w| {
                                            w.colored_label(
                                                w.visuals().error_fg_color,
                                                tr("Refused"),
                                            );
                                            w.monospace(file_name(&file.target));
                                            w.weak(e.lines().next().unwrap_or_default());
                                        });
                                    }
                                    Ok(o) => {
                                        let status = if o.unconfirmed > 0 {
                                            Some(ProofStatus::Unconfirmed)
                                        } else if o.drifted > 0 {
                                            Some(ProofStatus::Drifted)
                                        } else if !o.applied.is_empty() {
                                            Some(ProofStatus::Confirmed)
                                        } else {
                                            None
                                        };
                                        w.horizontal_wrapped(|w| {
                                            if let Some(status) = status {
                                                let words = proof_word(status).unwrap_or_default();
                                                let color = match status {
                                                    ProofStatus::Confirmed => {
                                                        super::theme::ok_text(w)
                                                    }
                                                    ProofStatus::Unconfirmed
                                                    | ProofStatus::Drifted => {
                                                        w.visuals().error_fg_color
                                                    }
                                                    ProofStatus::NotChecked => {
                                                        w.visuals().weak_text_color()
                                                    }
                                                };
                                                w.colored_label(color, words);
                                            }
                                            w.monospace(file_name(&file.target));
                                            w.weak(proof_summary(
                                                o.confirmed,
                                                o.unconfirmed,
                                                o.drifted,
                                            ));
                                        });
                                        for failure in o.not_confirmed.iter().take(3) {
                                            w.weak(format!("  {}", failure.words()));
                                        }
                                        if o.not_confirmed.len() > 3 {
                                            w.weak(trf(
                                                "… and {n} more.",
                                                &[(
                                                    "n",
                                                    &fmt_count((o.not_confirmed.len() - 3) as u64),
                                                )],
                                            ));
                                        }
                                    }
                                }
                            }
                        });
                }
                if let Some(c) = &ui.checked {
                    w.separator();
                    if c.is_ok() {
                        w.strong(tr("The file says what every correction says."));
                    } else {
                        w.strong(trf(
                            "The file does not hold {n} corrections.",
                            &[("n", &fmt_count((c.wrong.len() + c.absent.len()) as u64))],
                        ));
                        if !c.wrong.is_empty() {
                            let keys: Vec<&str> =
                                c.wrong.iter().take(20).map(String::as_str).collect();
                            w.weak(trf(
                                "Records that disagree: {keys}",
                                &[("keys", &keys.join(", "))],
                            ));
                            if c.wrong.len() > 20 {
                                w.weak(trf(
                                    "… and {n} more.",
                                    &[("n", &fmt_count((c.wrong.len() - 20) as u64))],
                                ));
                            }
                        }
                        if !c.absent.is_empty() {
                            w.weak(trf(
                                "{n} corrections the file does not have",
                                &[("n", &fmt_count(c.absent.len() as u64))],
                            ));
                        }
                    }
                }
                if !ui.note.is_empty() {
                    w.separator();
                    w.label(&ui.note);
                }
                if !ui.others.is_empty() && !ui.failed_files.is_empty() {
                    if ui.note.is_empty() {
                        w.separator();
                    }
                    for (path, why) in &ui.failed_files {
                        w.weak(trf(
                            "File {file}: {e}",
                            &[
                                ("file", &file_name(path)),
                                ("e", why.lines().next().unwrap_or_default()),
                            ],
                        ));
                    }
                }
                if ui.report.is_some() {
                    w.horizontal(|w| {
                        w.add_enabled_ui(!busy, |w| {
                            if w.button(tr("Save report…")).clicked() {
                                save_report = true;
                            }
                        });
                    });
                }
            });
        self.repair.open = open;
        if !self.repair.open && self.repair.busy.is_some() {
            self.cancel_repair_task();
        }
        if add {
            if let Some(files) = native_dialog::file()
                .set_title(tr("Choose the patch file"))
                .add_filter("JSON Lines, JSON", &["jsonl", "json", "ndjson"])
                .add_filter("*", &["*"])
                .pick_files()
            {
                for f in files {
                    if !self.repair.patches.iter().any(|p| same_path(p, &f)) {
                        self.repair.patches.push(f);
                    }
                }
                self.repair.preview = None;
                self.repair.preview_files.clear();
                self.repair_run(Kind::Preview);
            }
        }
        if clear {
            self.repair.patches.clear();
            self.repair.preview = None;
            self.repair.preview_files.clear();
            self.repair.failed_files.clear();
        }
        if let Some(n) = dropped {
            if n < self.repair.patches.len() {
                self.repair.patches.remove(n);
                self.repair.preview = None;
                self.repair.preview_files.clear();
                if !self.repair.patches.is_empty() {
                    self.repair_run(Kind::Preview);
                }
            }
        }
        if ledger_browse {
            let name = self
                .repair
                .ledger
                .file_name()
                .map(|n| n.to_string_lossy().into_owned())
                .unwrap_or_else(|| "verilume-ledger.jsonl".into());
            if let Some(p) = self.pick_output_file(tr("Undo record (ledger)"), &name) {
                self.repair.ledger = p;
            }
        }
        // The rule changed with a patch list in hand, so the numbers on screen answer the rule that
        // no longer holds. With nothing to preview, ticking the box is not a question.
        if recheck && self.repair.busy.is_none() && !self.repair.patches.is_empty() {
            self.repair_run(Kind::Preview);
        }
        if check {
            self.repair_run(Kind::Preview);
        }
        if verify {
            self.repair_run(Kind::Checked);
        }
        if apply {
            self.repair_run(Kind::Applied);
        }
        if undo {
            self.repair_undo();
        }
        if replay {
            self.repair_replay();
        }
        if save_report {
            self.export_repair_report();
        }
    }

    /// Saves the newest run's report as the Markdown and JSON pair. The report is already built, so
    /// the save writes what the window showed rather than asking the file a second time.
    pub(crate) fn export_repair_report(&mut self) {
        if self.repair.busy.is_some() || self.repair.saving {
            return;
        }
        let Some(report) = self.repair.report.clone() else {
            return;
        };
        let base = self
            .repair
            .target
            .file_stem()
            .and_then(|s| s.to_str())
            .unwrap_or("records");
        let stem = format!("{base}-repair-report");
        let title = tr("Save report…");
        if let Some(id) = report_export::save_with_dialog(self, title, &stem, move || report) {
            self.repair.saving = true;
            self.repair.task = Some(id);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn applied(n: usize) -> Vec<repair::Applied> {
        (0..n)
            .map(|i| repair::Applied {
                line: i as u64 + 1,
                key_json: format!("{{\"id\":{i}}}"),
                edits: Vec::new(),
            })
            .collect()
    }

    fn ui() -> RepairUi {
        RepairUi {
            patches: vec!["/patch/p1.jsonl".into()],
            ledger: "/records/a.verilume-ledger.jsonl".into(),
            target: "/records/a.jsonl".into(),
            ..Default::default()
        }
    }

    fn run(kind: Kind, result: Result<Outcome, String>) -> Run {
        Run {
            kind,
            files: vec![FileRun {
                target: "/records/a.jsonl".into(),
                result,
                check: None,
                ledger: Some("/records/a.verilume-ledger.jsonl".into()),
            }],
            cancelled: false,
        }
    }

    #[test]
    fn only_a_real_proposal_apply_with_changes_links_the_ledger() {
        let d = tempfile::tempdir().unwrap();
        let root = d.path().to_path_buf();
        let records = root.join("records.jsonl");
        std::fs::write(&records, "{\"id\":1,\"answer\":\"A\"}\n").unwrap();
        let p = proposal::create_at(
            &root,
            "records.jsonl",
            &["id".into()],
            "{\"id\":1,\"answer\":\"B\"}",
            "",
            std::time::UNIX_EPOCH + std::time::Duration::from_secs(1_700_000_000),
        )
        .unwrap();
        let ledger = root.join("records.verilume-ledger.jsonl");
        std::fs::write(&ledger, "{\"at\":1}\n").unwrap();
        std::fs::write(&records, "{\"id\":1,\"answer\":\"B\"}\n").unwrap();
        let source = Some((root.clone(), p.id.clone()));
        let sidecar = root
            .join(proposal::DIR)
            .join(format!("{}.applied.json", p.id));
        assert!(record_proposal_apply(&source, Kind::Preview, 1, &records, Some(&ledger)).is_ok());
        assert!(!sidecar.exists());
        assert!(record_proposal_apply(&source, Kind::Applied, 0, &records, Some(&ledger)).is_ok());
        assert!(!sidecar.exists());
        assert!(record_proposal_apply(&None, Kind::Applied, 1, &records, Some(&ledger)).is_ok());
        assert!(!sidecar.exists());
        assert!(record_proposal_apply(&source, Kind::Applied, 1, &records, None).is_ok());
        assert!(!sidecar.exists());
        assert!(record_proposal_apply(&source, Kind::Applied, 1, &records, Some(&ledger)).is_ok());
        assert!(sidecar.is_file());
        assert_eq!(
            proposal::list(&root).unwrap().proposals[0].state,
            proposal::State::Applied
        );
        let before = std::fs::read(&sidecar).unwrap();
        assert!(record_proposal_apply(&source, Kind::Restored, 1, &records, Some(&ledger)).is_ok());
        assert_eq!(std::fs::read(&sidecar).unwrap(), before);
    }

    #[test]
    fn a_preview_counts_nothing_as_done() {
        let run = run(
            Kind::Preview,
            Ok(Outcome {
                records: 2,
                applied: applied(1),
                already: 1,
                ..Default::default()
            }),
        );
        let j = repair_report(&run, &ui()).json();
        assert_eq!(j["summary"]["ok"], 0);
        assert_eq!(j["summary"]["findings"], 1);
        let row = &j["rows"][0];
        assert_eq!(row["status"], "findings");
        assert_eq!(row["changed"].as_u64(), Some(0));
        assert_eq!(row["already"].as_u64(), Some(1));
        assert_eq!(row["not_taken"].as_u64(), Some(1));
        assert!(row["reason"].as_str().unwrap().contains("preview"));
    }

    #[test]
    fn a_repair_counts_what_it_wrote_and_what_it_refused() {
        let run = run(
            Kind::Applied,
            Ok(Outcome {
                records: 3,
                applied: applied(2),
                confirmed: 2,
                already: 1,
                novel: vec![repair::Novel {
                    key_json: "{\"id\":9}".into(),
                    field: "explaintion".into(),
                    line: 2,
                    patch: Some("/patch/p1.jsonl".into()),
                    near: Some("explanation".into()),
                }],
                kept: vec![repair::Kept {
                    key_json: "{\"id\":8}".into(),
                    field: "answer".into(),
                    line: 3,
                    patch: Some("/patch/p1.jsonl".into()),
                }],
                ..Default::default()
            }),
        );
        let j = repair_report(&run, &ui()).json();
        assert_eq!(j["summary"]["ok"], 0);
        assert_eq!(j["summary"]["findings"], 1);
        let row = &j["rows"][0];
        assert_eq!(row["path"], "/records/a.jsonl");
        assert_eq!(row["status"], "findings");
        assert_eq!(row["changed"].as_u64(), Some(2));
        assert_eq!(row["already"].as_u64(), Some(1));
        assert_eq!(row["not_taken"].as_u64(), Some(2));
        assert_eq!(row["inputs"][0], "/patch/p1.jsonl");
        let notices = j["notices"].as_array().unwrap();
        assert!(notices
            .iter()
            .any(|n| n.as_str().is_some_and(|s| s.contains("undo record"))));
    }

    #[test]
    fn a_check_records_its_verdict() {
        let mut run = run(Kind::Checked, Ok(Outcome::default()));
        run.files[0].ledger = None;
        run.files[0].check = Some(repair::Check {
            wrong: vec!["{\"id\":2}".into()],
            ..Default::default()
        });
        let j = repair_report(&run, &ui()).json();
        assert_eq!(j["summary"]["findings"], 1);
        assert_eq!(j["rows"][0]["verified"], false);
        assert_eq!(j["rows"][0]["not_taken"].as_u64(), Some(1));
        run.files[0].check = Some(repair::Check::default());
        let j = repair_report(&run, &ui()).json();
        assert_eq!(j["summary"]["ok"], 1);
        assert_eq!(j["rows"][0]["verified"], true);
    }

    #[test]
    fn a_batch_report_keeps_one_row_per_file() {
        let run = Run {
            kind: Kind::Preview,
            files: vec![
                FileRun {
                    target: "/records/a.jsonl".into(),
                    result: Ok(Outcome {
                        records: 2,
                        applied: applied(1),
                        already: 1,
                        ..Default::default()
                    }),
                    check: None,
                    ledger: Some("/records/repair-batch.verilume-ledger.jsonl".into()),
                },
                FileRun {
                    target: "/records/b.jsonl".into(),
                    result: Err("no records file was read".into()),
                    check: None,
                    ledger: None,
                },
            ],
            cancelled: true,
        };
        let j = repair_report(&run, &ui()).json();
        assert_eq!(j["rows"].as_array().unwrap().len(), 2);
        assert_eq!(j["rows"][0]["path"], "/records/a.jsonl");
        assert_eq!(j["rows"][1]["path"], "/records/b.jsonl");
        assert_eq!(j["rows"][1]["status"], "refused");
        let notices = j["notices"].as_array().unwrap();
        assert!(notices
            .iter()
            .any(|n| n.as_str().is_some_and(|s| s.contains("stopped before"))));
    }

    #[test]
    fn a_batch_combines_counts_and_keeps_file_names_on_checks() {
        let files = vec![
            FileRun {
                target: "/records/a.jsonl".into(),
                result: Ok(Outcome {
                    records: 2,
                    applied: applied(1),
                    ..Default::default()
                }),
                check: Some(repair::Check {
                    wrong: vec!["{\"id\":2}".into()],
                    ..Default::default()
                }),
                ledger: None,
            },
            FileRun {
                target: "/records/b.jsonl".into(),
                result: Ok(Outcome {
                    records: 4,
                    applied: applied(2),
                    ..Default::default()
                }),
                check: Some(repair::Check::default()),
                ledger: None,
            },
        ];
        let sum = combined_preview(&files).unwrap();
        assert_eq!(sum.records, 6);
        assert_eq!(sum.applied.len(), 3);
        let check = combined_check(&files).unwrap();
        assert_eq!(check.wrong, vec!["a.jsonl: {\"id\":2}".to_string()]);
        assert!(combined_preview(&files[..1]).is_some());
        assert!(combined_check(&files[1..]).unwrap().is_ok());
    }
}
