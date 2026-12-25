//! File → Repair records from a patch file…: the batch repair of the command line, run on the file
//! this document shows. The patch file holds the records as they should be, and a campaign's rounds
//! are added one after another: their corrections merge into one set, which two files that say
//! different things about one field refuse to decide by order. The window first says what would
//! change and writes nothing, then repairs through a temp file with a ledger beside the records, so
//! the run can be undone record for record.

use std::path::PathBuf;

use verilume::file::display_path;
use verilume::jobs::{CancelToken, Progress};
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

/// A run, as its worker hands it back.
pub struct Run {
    pub kind: Kind,
    /// The counts, or the words that say why there are none.
    pub result: Result<Outcome, String>,
    /// What the file still fails to say, for a run that only asked.
    pub check: Option<repair::Check>,
    /// Where the undo record of this run went.
    pub ledger: Option<PathBuf>,
    pub target: PathBuf,
}

/// What the window holds between frames: the records file, the patch files, the key, the ledger, and
/// what the runs said.
#[derive(Default)]
pub struct RepairUi {
    pub open: bool,
    /// The records file — the document's own, so the window cannot be pointed elsewhere.
    pub target: PathBuf,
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
    /// A run in flight: the buttons wait, and the window says what it is waiting for. The task that
    /// owns it frees the window when the run is cancelled instead of answering with a result.
    pub busy: Option<Kind>,
    pub task: Option<u64>,
    /// What the last preview found.
    pub preview: Option<Outcome>,
    /// The ledger of a run that landed, which is all an undo needs.
    pub landed: Option<PathBuf>,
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

/// One finished repair run as the shared report: what it wrote, what it found already in place,
/// what it did not take, and — for a check — whether the file agreed. A preview writes nothing and
/// says so in its counts rather than being reported as a repair that landed.
fn repair_report(run: &Run, ui: &RepairUi) -> Report {
    let mut report = Report::new("verilume", env!("CARGO_PKG_VERSION"), report::now());
    let target = display_path(&run.target);
    let kind_word = match run.kind {
        Kind::Preview => "preview",
        Kind::Applied => "repair",
        Kind::Restored => "undo",
        Kind::Replayed => "replay",
        Kind::Checked => "check",
    };
    report.notice(format!("run: {kind_word}"));
    let ledger = run.ledger.clone().unwrap_or_else(|| ui.ledger.clone());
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
        report.notice(format!(
            "undo record: {}",
            display_path(run.ledger.as_ref().unwrap_or(&ledger))
        ));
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
    match &run.result {
        Err(e) => {
            report.push(ReportRow::new(target, Status::Refused, e.clone()).with_inputs(inputs));
        }
        Ok(_) if run.kind == Kind::Checked => {
            let ok = run.check.as_ref().is_some_and(|c| c.is_ok());
            let absent = run
                .check
                .as_ref()
                .map_or(0, |c| (c.wrong.len() + c.absent.len()) as u64);
            let reason = match &run.check {
                Some(c) if c.is_ok() => "the file says what every correction says".to_string(),
                Some(c) => format!("the file does not hold {absent} corrections: {}", c.words()),
                None => "the check ended without a verdict".to_string(),
            };
            let status = if ok { Status::Ok } else { Status::Findings };
            report.push(
                ReportRow::new(target, status, reason)
                    .with_inputs(inputs)
                    .with_counts(0, 0, absent)
                    .with_verified(ok),
            );
        }
        Ok(o) => {
            let changed = o.applied.len() as u64;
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
            if o.untouched > 0 {
                reason.push_str(&format!("; {} lines left as they were", o.untouched));
            }
            let status = match run.kind {
                Kind::Preview => Status::Findings,
                _ if (changed == 0 && o.already == 0) || not_taken > 0 => Status::Findings,
                _ => Status::Ok,
            };
            let row = if run.kind == Kind::Preview {
                ReportRow::new(target, status, reason)
                    .with_inputs(inputs)
                    .with_counts(0, o.already, changed + not_taken)
            } else {
                ReportRow::new(target, status, reason)
                    .with_inputs(inputs)
                    .with_counts(changed, o.already, not_taken)
            };
            report.push(row);
        }
    }
    report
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

    /// The same window, opened on whether the file already says what the patches say.
    pub(crate) fn open_repair_check(&mut self, target: PathBuf, patches: Vec<PathBuf>) {
        self.open_repair_on(target, patches, Kind::Checked);
    }

    /// Opens the window on a records file and its correcting patches, and asks `first` of them.
    /// Split from the file picker so a drag, a saved search or a test can reach the same place.
    fn open_repair_on(&mut self, target: PathBuf, patches: Vec<PathBuf>, first: Kind) {
        let stem = target
            .file_stem()
            .map(|s| s.to_string_lossy().into_owned())
            .unwrap_or_else(|| "records".into());
        let ledger = target
            .parent()
            .unwrap_or(std::path::Path::new("."))
            .join(format!("{stem}.verilume-ledger.jsonl"));
        let ui = &mut self.repair;
        ui.open = true;
        ui.target = target;
        ui.patches = patches;
        ui.key = repair::DEFAULT_KEY.into();
        ui.no_add = false;
        ui.protect = String::new();
        ui.write_only = String::new();
        ui.ledger = ledger;
        ui.preview = None;
        ui.landed = None;
        ui.checked = None;
        ui.report = None;
        ui.note = String::new();
        self.repair_run(first);
    }

    /// Runs one of the four questions the window asks, on a worker with the status bar's Cancel.
    pub(crate) fn repair_run(&mut self, kind: Kind) {
        let ui = &self.repair;
        // An undo takes its corrections from the ledger of the run it undoes, not from the patches,
        // so the file the window names stays the one the user chose.
        let (target, patches, undo_from, key, ledger) = (
            ui.target.clone(),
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
            // The records file among the patches would be correcting itself, which is a name a
            // pattern or a careless pick gets wrong more than a patch clash ever is.
            if let Some(one) = patches.iter().find(|p| same_path(p, &target)) {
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
            None
        } else {
            self.repair.preview.clone()
        };
        // Whatever the run says about the file, the verdict of the last check is a file that may
        // still be moving.
        self.repair.checked = None;
        let label = match kind {
            Kind::Preview => tr("Checking what would change"),
            Kind::Applied => tr("Repairing"),
            Kind::Restored => tr("Restoring"),
            Kind::Replayed => tr("Replaying"),
            Kind::Checked => tr("Verifying the file"),
        }
        .into();
        let run = move |progress: &Progress, cancel: &CancelToken| -> TaskOutcome {
            let failed = |e: String| {
                TaskOutcome::Repair(Box::new(Run {
                    kind,
                    result: Err(e),
                    check: None,
                    ledger: None,
                    target: target.clone(),
                }))
            };
            let (fixes, key) = match kind {
                // A ledger carries its own key: what it says a field held is what goes back, and
                // guessing it from the window would undo the wrong records. The file the window has
                // open is also what picks among the records files one ledger can speak for, and a lone
                // name the window is asked to write on has to be a name nothing else answers to: a
                // campaign's shared ledger, or a ledger still holding the values of a file that is
                // sitting there unrepaired, cannot restore this document.
                Kind::Restored => {
                    match repair::undo_written(std::slice::from_ref(&undo_from), &target) {
                        Ok(u) => (u.fixes, u.key),
                        Err(e) => return failed(e),
                    }
                }
                // A replay reads the ledger the box names rather than the one a run just wrote, because
                // the file it is for is the point: after an undo the box still holds the rounds the run
                // read, and before any run at all it holds the ledger a campaign left behind.
                Kind::Replayed => {
                    match repair::replay_written(std::slice::from_ref(&ledger), &target) {
                        Ok(u) => (u.fixes, u.key),
                        Err(e) => return failed(e),
                    }
                }
                // Several rounds are merged before the records file is read, so the campaign costs
                // one pass and a disagreement between two files is named instead of ordered.
                _ => match repair::load_many(&patches, &key) {
                    Ok(f) => (f, key.clone()),
                    // Every disagreement the rounds left, named: a window that showed only the first
                    // would have the user fix one and come back for the next.
                    Err(e) => return failed(e.to_string()),
                },
            };
            // A ledger holds values the file once did have, which is not a patch inventing a field,
            // so the window's rules — rules about patches — say nothing about a run that reads one.
            // The command line refuses the two together, and the window leaves them out instead. The
            // rule is built here because the worker owns the list it borrows.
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
            // A check reads the file the patches speak of and writes nothing: it answers whether
            // the file says what they say, which is the question a campaign asks after a round.
            if kind == Kind::Checked {
                return match repair::verify(&target, &fixes, &key, rule) {
                    Ok(c) => TaskOutcome::Repair(Box::new(Run {
                        kind,
                        result: Ok(Outcome::default()),
                        check: Some(c),
                        ledger: None,
                        target,
                    })),
                    Err(e) => failed(e),
                };
            }
            if kind == Kind::Preview {
                let watch = repair::Watch {
                    progress: Some(progress),
                    cancel: Some(cancel),
                };
                progress.set_total(repair::work_size(&target));
                let sink = repair::watched(std::io::sink(), &watch);
                return match repair::merge(
                    &target,
                    &fixes,
                    &key,
                    rule,
                    &mut std::io::BufWriter::new(sink),
                ) {
                    Ok(o) => TaskOutcome::Repair(Box::new(Run {
                        kind,
                        result: Ok(o),
                        check: None,
                        ledger: None,
                        target,
                    })),
                    Err(_) if cancel.is_cancelled() => TaskOutcome::Cancelled,
                    Err(e) => failed(e),
                };
            }
            // What the file was before any of this, so the swap can be refused if another program
            // wrote it while the merge ran.
            let was = Witness::at(&target);
            let name = file_name(&target);
            let watch = repair::Watch {
                progress: Some(progress),
                cancel: Some(cancel),
            };
            // Only a repair needs an undo record: an undo is where the loop ends and a replay reads the
            // very file its own round would go into, so logging either would grow the ledger it reads.
            let record = if kind == Kind::Applied {
                Some(ledger.as_path())
            } else {
                None
            };
            let r = repair::in_place(&target, &fixes, &key, rule, record, false, &watch, || {
                was.as_ref()
                    .and_then(|w| w.stale(&target))
                    .map(|s| stale_words(s, &name))
            });
            match r {
                Ok(o) => TaskOutcome::Repair(Box::new(Run {
                    kind,
                    result: Ok(o),
                    check: None,
                    // The file the run speaks of: where its undo went, or where its values came from.
                    ledger: Some(match kind {
                        Kind::Applied | Kind::Replayed => ledger,
                        _ => undo_from,
                    }),
                    target,
                })),
                Err(_) if cancel.is_cancelled() => TaskOutcome::Cancelled,
                Err(e) => failed(e),
            }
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
        let target = run.target.clone();
        // A preview asked for automatically after a write is only refreshing the counts; the report
        // belongs to the write that landed rather than to the look that follows it.
        if !(run.kind == Kind::Preview && self.repair.landed.is_some()) {
            self.repair.report = Some(repair_report(&run, &self.repair));
        }
        let run_preview;
        match run.result {
            Err(e) => {
                // The note has no room for the list a refusal between rounds carries, so it keeps the
                // sentence that counts them and the modal a click opens keeps every one.
                self.repair.note = e.lines().next().unwrap_or_default().to_string();
                self.error = Some(e);
                return;
            }
            Ok(outcome) => match run.kind {
                // A check answers about the file as it stands, so it moves nothing and needs no
                // reload: the window keeps the verdict beside the patches it was about.
                Kind::Checked => {
                    self.repair.checked = run.check;
                    return;
                }
                Kind::Preview => {
                    self.repair.preview = Some(outcome);
                    return;
                }
                Kind::Applied | Kind::Restored | Kind::Replayed => {
                    let n = outcome.applied.len();
                    // The counts on screen are the ones from before the file moved: ask again.
                    run_preview = self.repair.open && n > 0;
                    let ledger = run.ledger.clone();
                    self.repair.landed = match (&ledger, n, run.kind) {
                        // Undoing is not something to undo: only a run that wrote the file leaves a
                        // ledger behind, and a replay's rounds are the ones an undo takes back.
                        (Some(l), n, Kind::Applied | Kind::Replayed) if n > 0 => Some(l.clone()),
                        _ => None,
                    };
                    self.repair.note = match (&ledger, n) {
                        // A run that repaired nothing because the rule refused everything is not a run
                        // whose work was already done, and telling them apart is the point of the rule.
                        (Some(_), 0) if !outcome.novel.is_empty() => {
                            tr("Nothing was repaired: the patches spoke only of fields the records do not have.").into()
                        }
                        // The rules agree in the count and differ in what a person does next: one says
                        // a patch has a misspelling in it, the others say the run was told to leave
                        // these columns alone, whether by naming them or by naming the ones to write.
                        (Some(_), 0) if !outcome.kept.is_empty() => {
                            tr("Nothing was repaired: the rule held back every field the patches spoke of.").into()
                        }
                        (Some(_), 0) => tr("Nothing needed changing.").into(),
                        (Some(l), n) if run.kind == Kind::Applied => trf(
                            "Repaired {n} records; the undo record went to {file}.",
                            &[("n", &n.to_string()), ("file", &file_name(l))],
                        ),
                        (_, n) if run.kind == Kind::Replayed => trf(
                            "Replayed {n} records from {file}.",
                            &[
                                ("n", &n.to_string()),
                                ("file", &file_name(run.ledger.as_ref().unwrap_or(&target))),
                            ],
                        ),
                        (_, n) => trf(
                            "Restored {n} records from {file}.",
                            &[
                                ("n", &n.to_string()),
                                ("file", &file_name(run.ledger.as_ref().unwrap_or(&target))),
                            ],
                        ),
                    };
                    if n == 0 {
                        self.notify(self.repair.note.clone(), None);
                        return;
                    }
                }
            },
        }
        // The document shows the file, and the file moved: read it again so the window and the file
        // agree, and so a later Save is not writing over the repair.
        if let Some(i) = self
            .docs
            .iter()
            .position(|d| d.path.as_deref().is_some_and(|p| same_path(p, &target)))
        {
            let (tx, waker) = (self.tx.clone(), self.waker.clone());
            super::reload(&mut self.docs[i], &tx, &waker, false);
        }
        if let Some(l) = &run.ledger {
            self.notify(self.repair.note.clone(), Some(l.clone()));
        }
        if run_preview {
            self.repair_run(Kind::Preview);
        }
    }

    pub(super) fn repair_window(&mut self, ctx: &egui::Context) {
        if !self.repair.open {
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
                w.label(trf(
                    "Records file: {file}",
                    &[("file", &file_name(&ui.target))],
                ));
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
                    // A refused field is the part of the answer a campaign reads by name: it is the
                    // part that says a patch has a misspelling in it. With rounds merged, the name of
                    // the one that asked is what makes the line number mean anything.
                    if !p.novel.is_empty() {
                        let shown: Vec<String> = p
                            .novel
                            .iter()
                            .take(12)
                            .map(|n| {
                                // Where the name came from and what the record calls the same
                                // thing: a symbol, so the sentence around it stays in any language.
                                let mut from = Vec::new();
                                if let Some(f) = &n.patch {
                                    from.push(format!("{}:{}", file_name(f), n.line));
                                }
                                if let Some(ne) = &n.near {
                                    from.push(format!("→ {ne}"));
                                }
                                match from.is_empty() {
                                    true => format!("{}.{}", n.key_json, n.field),
                                    false => {
                                        format!("{}.{} ({})", n.key_json, n.field, from.join(", "))
                                    }
                                }
                            })
                            .collect();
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
                        let shown: Vec<String> = p
                            .kept
                            .iter()
                            .take(12)
                            .map(|k| match &k.patch {
                                Some(f) => format!(
                                    "{}.{} ({}:{})",
                                    k.key_json,
                                    k.field,
                                    file_name(f),
                                    k.line
                                ),
                                None => format!("{}.{}", k.key_json, k.field),
                            })
                            .collect();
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
                                for x in p.applied.iter().take(200) {
                                    let fields: Vec<String> = x
                                        .edits
                                        .iter()
                                        .map(|e| {
                                            let before = e
                                                .before
                                                .as_ref()
                                                .map(|v| p.codec.decode_lossy(v))
                                                .unwrap_or_else(|| "—".into());
                                            format!(
                                                "{}: {before} → {}",
                                                e.field,
                                                String::from_utf8_lossy(&e.after)
                                            )
                                        })
                                        .collect();
                                    w.monospace(format!(
                                        "{} {} {}",
                                        x.line,
                                        x.key_json,
                                        fields.join(", ")
                                    ));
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
                self.repair_run(Kind::Preview);
            }
        }
        if clear {
            self.repair.patches.clear();
            self.repair.preview = None;
        }
        if let Some(n) = dropped {
            if n < self.repair.patches.len() {
                self.repair.patches.remove(n);
                self.repair.preview = None;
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
            result,
            check: None,
            ledger: Some("/records/a.verilume-ledger.jsonl".into()),
            target: "/records/a.jsonl".into(),
        }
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
        run.ledger = None;
        run.check = Some(repair::Check {
            wrong: vec!["{\"id\":2}".into()],
            ..Default::default()
        });
        let j = repair_report(&run, &ui()).json();
        assert_eq!(j["summary"]["findings"], 1);
        assert_eq!(j["rows"][0]["verified"], false);
        assert_eq!(j["rows"][0]["not_taken"].as_u64(), Some(1));
        run.check = Some(repair::Check::default());
        let j = repair_report(&run, &ui()).json();
        assert_eq!(j["summary"]["ok"], 1);
        assert_eq!(j["rows"][0]["verified"], true);
    }
}
