//! File → Reconcile a campaign against its ledgers…: the walk of `verilume ledger LEDGER… --files`,
//! run over the ledgers a campaign left in a folder. A campaign repairs a records file round by round
//! and writes one ledger per round, so a folder of rounds is more record than a person can hold: what
//! the rounds signed for and what the file says now are read back from the ledgers instead. Each file
//! gets one of four answers — it is not there, it could not be read, it holds what its newest round
//! left, or it says otherwise — and a file that says what the rounds *found* rather than what they left
//! is an undid campaign rather than an edited one. Where a patch folder is named, a drift comes back
//! with the patch that answers it, which is the file the repair window runs.

use std::path::PathBuf;

use verilume::file::display_path;
use verilume::jobs::{CancelToken, Progress};
use verilume::repair::{self, ReconAsk};
use verilume::report::{self, Report, Row as ReportRow, Status};
use verilume::witness::Witness;

use super::filter_panel::{file_name, fmt_count};
use super::i18n::{tr, trf};
use super::native_dialog;
use super::ops::stale_words;
use super::report_export;
use super::shell::ShellAction;
use super::tasks::TaskOutcome;
use super::{same_path, theme, VerilumeApp};

/// How many of a drifted file's findings the row names before it counts the rest, which is the depth a
/// window reads at: a list of rows is scrolled, so it keeps the few that say what kind of drift it is.
const NAMED: usize = 4;

/// One records file of the campaign: the counts its rounds add up to and what the walk found there.
/// The finding is kept in the engine's own shape rather than in words the window chose, so that the
/// window and the command line cannot drift apart about what one folder of ledgers says.
pub struct Row {
    /// The file as the oldest round that spoke of it spelled it, which is the name a person reads.
    pub file: PathBuf,
    pub rounds: u64,
    pub entries: u64,
    pub records: u64,
    pub changes: u64,
    pub found: repair::Recon,
}

/// What a walk came to, counted over its files. Named apart from the rows because the rows of a
/// campaign of two hundred files are scrolled past, and the sentence that says whether the campaign
/// needs anything at all is this count.
#[derive(Clone, Copy, Debug, Default)]
pub struct Totals {
    pub files: usize,
    /// Files that still say what their newest round left.
    pub holds: usize,
    pub drift: usize,
    pub refused: usize,
    /// Files the rounds spoke of that are nowhere to be found.
    pub gone: usize,
    pub wrong: u64,
    pub absent: u64,
    /// Patches the walk left in the folder, which is how a person tells an answered drift from a named
    /// one — a campaign with a thousand drifted records and no patch folder has a report, not a repair.
    pub patched: usize,
}

/// A walk a worker finished: the rows and their totals, and the key the rounds found their records by,
/// which a folder of patches cannot say and a repair run has to be given.
pub struct Walk {
    pub result: Result<Vec<Row>, String>,
    pub totals: Totals,
    pub key: Vec<String>,
    /// Whether the walk was cut short by the status bar's Cancel, which is the difference between a
    /// half list of findings and a list of the findings there are.
    pub partial: bool,
}

/// Which way a campaign run read its rounds: back to what they found there, or forward to what they
/// left. The same folder of ledgers answers both, and a person reading the report afterwards has to know
/// which of the two the numbers are about.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Direction {
    Back,
    Forward,
}

/// What a campaign run did about one of its files.
#[derive(Debug)]
pub enum Did {
    /// The ledgers name the file and nobody can open it: its rounds still stand in the ledger, and the
    /// run had nothing to write on.
    Missing,
    /// The run was handed something the file would not do, in the engine's own words — which are the
    /// words the command line prints for the same refusal, because both ask the engine.
    Refused(String),
    /// The file's own counts, from the write that landed.
    Wrote(Box<repair::Outcome>),
}

/// One file a campaign run was asked about.
#[derive(Debug)]
pub struct Step {
    /// The file as the rounds spelled it, which is the name a person reads and the one a report of a
    /// file nobody can open still has to use.
    pub named: PathBuf,
    /// Where it stood when the run was asked, which is what the run wrote: the name as spelled, or the
    /// file beside the ledger that recorded its rounds.
    pub at: Option<PathBuf>,
    pub did: Did,
}

/// A campaign run a worker finished: what it did file by file, the counts those files add up to, and
/// whether Cancel cut it short. A campaign is written in several files at once, so the report is the
/// difference between a campaign put back and a campaign put back except for the one nobody found.
pub struct Written {
    pub direction: Direction,
    /// What the run did, or the words that say why it did nothing at all.
    pub result: Result<Vec<Step>, String>,
    pub counts: repair::CampaignCounts,
    pub partial: bool,
}

/// What the window holds between frames: the ledgers it was given, the rules of the walk, and what the
/// last walk said.
#[derive(Default)]
pub struct ReconUi {
    pub open: bool,
    /// The ledgers of the campaign, which the engine reads oldest round first.
    pub ledgers: Vec<PathBuf>,
    /// Cut a patch of every drift into this folder; empty means the walk only answers.
    pub into: PathBuf,
    /// Name every record that drifted rather than the first few of them.
    pub all_findings: bool,
    /// Write a patch over the one already in the folder of that name.
    pub force: bool,
    /// Say a removed field with a null, which is the patch a merge run reads as taking it out.
    pub merge: bool,
    /// A walk in flight, with the task that owns it so that cancelling it frees the window.
    pub busy: bool,
    pub task: Option<u64>,
    /// What the window says it is doing while `busy` holds, which is a walk or a campaign run and not
    /// both at once — one folder of ledgers is asked one question at a time.
    pub doing: String,
    pub rows: Vec<Row>,
    pub totals: Option<Totals>,
    /// The last campaign run's report, file by file, kept while the window is open: the rows
    /// below it answer what the files say now, which is a different question from what the run did
    /// to them.
    pub written: Option<Written>,
    /// The key the rounds used, read off the ledgers rather than typed: a key the window guessed would
    /// answer for the wrong records.
    pub key: Vec<String>,
    pub note: String,
    /// Where this frame put the buttons the self-test clicks.
    pub(crate) seen: Seen,
}

impl ReconUi {
    /// Whether the walk reads the ledgers for their finding alone, with no patch folder asked of it.
    fn answers_only(&self) -> bool {
        self.into.as_os_str().is_empty()
    }
}

/// Where the window's own buttons are this frame, for the self-test to click and to check that a row
/// whose drift was answered puts its patch within reach. Like `ErrorSeen`, it is written every frame
/// the window is open and holds nothing the window itself uses.
#[derive(Default)]
pub(crate) struct Seen {
    /// The button that starts a walk, whose name is the answer the walk gives.
    pub(crate) action: Option<egui::Rect>,
    /// The two buttons that write the campaign: the whole of it back, and the whole of it forward.
    pub(crate) back: Option<egui::Rect>,
    pub(crate) on: Option<egui::Rect>,
    /// The first drifted row's hand-off to the repair window, and the patch a person may want to see.
    pub(crate) repair: Option<egui::Rect>,
    pub(crate) show: Option<egui::Rect>,
}

impl VerilumeApp {
    /// Asks for the ledgers and walks them. Split from the picker so a drag, a saved search or a test
    /// can reach the same place.
    pub(crate) fn reconcile_campaign(&mut self) {
        let Some(files) = self.pick_ledgers() else {
            return;
        };
        self.open_reconcile(files);
    }

    /// The native picker for a campaign's ledgers, which is a question the operating system answers
    /// only to a window that is frontmost — so the walk itself is reached without it, by `open_reconcile`.
    fn pick_ledgers(&self) -> Option<Vec<PathBuf>> {
        native_dialog::file()
            .set_title(tr("Choose the ledgers of the campaign"))
            .add_filter("JSON Lines", &["jsonl"])
            .add_filter("*", &["*"])
            .pick_files()
    }

    /// Opens the window on a campaign's ledgers and asks what its files say now.
    pub(crate) fn open_reconcile(&mut self, ledgers: Vec<PathBuf>) {
        if ledgers.is_empty() {
            return;
        }
        let ui = &mut self.recon;
        ui.open = true;
        ui.ledgers = ledgers;
        ui.rows = Vec::new();
        ui.totals = None;
        ui.written = None;
        ui.key = Vec::new();
        ui.note = String::new();
        self.reconcile_run();
    }

    /// Walks the campaign on a worker with the status bar's Cancel. One walk answers the whole folder,
    /// so the window has nothing to show until it is done and says so with a spinner rather than an
    /// empty table that reads as a campaign with nothing wrong.
    pub(crate) fn reconcile_run(&mut self) {
        let ui = &self.recon;
        if ui.busy {
            return;
        }
        if ui.ledgers.is_empty() {
            self.reconcile_refused(tr("Choose the ledgers of the campaign first."));
            return;
        }
        // A folder that cannot be made is worth saying before the files are read rather than after the
        // first drift is found, because by then the walk has already asked about everything else.
        let into = (!ui.into.as_os_str().is_empty()).then(|| ui.into.clone());
        if let Some(dir) = &into {
            if dir.exists() && !dir.is_dir() {
                let words = trf(
                    "The patch folder is a file, not a folder: {file}",
                    &[("file", &file_name(dir))],
                );
                self.reconcile_refused(&words);
                return;
            }
        }
        let (ledgers, force, merge, every) =
            (ui.ledgers.clone(), ui.force, ui.merge, ui.all_findings);
        self.recon.busy = true;
        self.recon.note = String::new();
        let label = tr("Reconciling a campaign");
        self.recon.doing = label.into();
        let label = label.into();
        let run = move |progress: &Progress, cancel: &CancelToken| -> TaskOutcome {
            let stopped = |e: String| {
                TaskOutcome::Reconcile(Box::new(Walk {
                    result: Err(e),
                    totals: Totals::default(),
                    key: Vec::new(),
                    partial: false,
                }))
            };
            // The rounds of several ledgers fold into one answer per file, and their key with them:
            // what the campaign was written with is what its files are asked with.
            let got = match repair::campaign_state(&ledgers) {
                Ok(got) => got,
                Err(e) => return stopped(e),
            };
            let key = got.key.clone();
            progress.set_total(got.files.len() as u64);
            let ask = ReconAsk {
                ledgers: &ledgers,
                key: &key,
                into: into.as_deref(),
                force,
                merge,
                every,
            };
            // The patch names the folder has taken, kept across the whole walk so that two records
            // files of one name get two patches instead of one written over the other.
            let mut used = std::collections::HashSet::new();
            let mut rows: Vec<Row> = Vec::new();
            let mut totals = Totals::default();
            for state in &got.files {
                if cancel.is_cancelled() {
                    return TaskOutcome::Reconcile(Box::new(Walk {
                        result: Ok(rows),
                        totals,
                        key,
                        partial: true,
                    }));
                }
                let found = repair::reconcile_file(state, &ask, &mut used);
                totals.files += 1;
                match &found.check {
                    // Not there is not unreadable: the rounds still say what was done to the file, and
                    // a campaign that archived its outputs is not a campaign that went wrong.
                    None if found.refused.is_none() => totals.gone += 1,
                    None => totals.refused += 1,
                    Some(check) if check.is_ok() => totals.holds += 1,
                    Some(check) => {
                        totals.drift += 1;
                        totals.wrong += check.wrong.len() as u64;
                        totals.absent += check.absent.len() as u64;
                    }
                }
                if matches!(&found.patch, Some(Ok(Some(_)))) {
                    totals.patched += 1;
                }
                rows.push(Row {
                    file: state.file.clone(),
                    rounds: state.rounds,
                    entries: state.entries,
                    records: state.records,
                    changes: state.changes,
                    found,
                });
                progress.add(1);
            }
            TaskOutcome::Reconcile(Box::new(Walk {
                result: Ok(rows),
                totals,
                key,
                partial: false,
            }))
        };
        self.recon.task = Some(self.spawn_task(label, run));
    }

    /// Says why a walk did not start, beside the ledgers it was asked about.
    fn reconcile_refused(&mut self, words: &str) {
        self.recon.note = words.to_string();
        self.error = Some(words.to_string());
    }

    /// Writes every records file the campaign's ledgers hold rounds of, one write each, back to what its
    /// rounds found or forward to what they left — the window's half of `repair --all-files`, on a worker
    /// with the status bar's progress and its Cancel. The files, the pairing of a round with one of them,
    /// and what counts as leaving the campaign standing are the engine's answers
    /// ([`repair::campaign_plan`] and [`repair::CampaignCounts`]), so a window cannot call a folder of
    /// rounds restored that the terminal still calls unfinished. Each file gets its own line, because a
    /// run that wrote four of five files has to say which one it did not.
    pub(crate) fn campaign_run(&mut self, forward: bool) {
        let ui = &self.recon;
        // One question of one folder at a time: a run that wrote files while a walk was reading them
        // would answer about a campaign that was moving under it.
        if ui.busy {
            return;
        }
        if ui.ledgers.is_empty() {
            self.reconcile_refused(tr("Choose the ledgers of the campaign first."));
            return;
        }
        let ledgers = ui.ledgers.clone();
        self.recon.busy = true;
        self.recon.note = String::new();
        let direction = match forward {
            true => Direction::Forward,
            false => Direction::Back,
        };
        let label = match forward {
            true => tr("Replaying a campaign forward"),
            false => tr("Putting a campaign back"),
        };
        self.recon.doing = label.into();
        let label = label.into();
        let run = move |progress: &Progress, cancel: &CancelToken| -> TaskOutcome {
            let said = |steps: Vec<Step>, counts: repair::CampaignCounts, partial: bool| {
                TaskOutcome::CampaignWritten(Box::new(Written {
                    direction,
                    result: Ok(steps),
                    counts,
                    partial,
                }))
            };
            let stopped = |e: String| {
                TaskOutcome::CampaignWritten(Box::new(Written {
                    direction,
                    result: Err(e),
                    counts: repair::CampaignCounts::default(),
                    partial: false,
                }))
            };
            // The rounds of the whole folder are read once, and each file is asked of them: what a
            // campaign's shared ledger answers for one file is not what it answers for another.
            let rounds = match repair::Rounds::read(&ledgers) {
                Ok(rounds) => rounds,
                Err(e) => return stopped(e),
            };
            let plan = repair::campaign_plan(&rounds);
            progress.set_total(plan.len() as u64);
            let mut counts = repair::CampaignCounts::default();
            let mut steps: Vec<Step> = Vec::new();
            for file in &plan {
                if cancel.is_cancelled() {
                    return said(steps, counts, true);
                }
                let named = file.named.clone();
                let Some(at) = file.at.clone() else {
                    // A campaign whose outputs were archived or deleted leaves the ledger as the record
                    // of what was done there, and which file could not be written is the useful half.
                    counts.missing += 1;
                    steps.push(Step {
                        named,
                        at: None,
                        did: Did::Missing,
                    });
                    progress.add(1);
                    continue;
                };
                // The corrections, then the write: a file whose rounds cannot be folded for it is refused
                // before anything of it moves, which is the order that leaves a campaign half-written the
                // least often.
                let got = repair::campaign_corrections(&rounds, &at, forward).and_then(|undo| {
                    // What the file was before this write, so the swap can be refused if another
                    // program moved it while the merge ran.
                    let was = Witness::at(&at);
                    let name = file_name(&at);
                    let watch = repair::Watch {
                        progress: Some(progress),
                        cancel: Some(cancel),
                        ..Default::default()
                    };
                    match verilume::attribution::with_attribution(
                        verilume::attribution::Origin::Window,
                        Some("window reconcile"),
                        || {
                            repair::in_place(
                                &at,
                                &undo.fixes,
                                &undo.key,
                                repair::Rule::default(),
                                // An undo is where the loop ends and a replay reads the very file
                                // its own round would go into, so logging either would grow the
                                // ledger it reads.
                                None,
                                false,
                                &watch,
                                || {
                                    was.as_ref()
                                        .and_then(|w| w.stale(&at))
                                        .map(|s| stale_words(s, &name))
                                },
                            )
                        },
                    ) {
                        Ok(got) => got,
                        Err(e) => Err(e),
                    }
                });
                match got {
                    Ok(outcome) => {
                        counts.unwritten += outcome.unwritten(false);
                        // Sorted by what the file did rather than by a code: a file that wrote its
                        // corrections and refused one of them is not one that took nothing.
                        if outcome.took_nothing() {
                            counts.nothing += 1;
                        } else {
                            counts.settled += 1;
                        }
                        steps.push(Step {
                            named,
                            at: Some(at),
                            did: Did::Wrote(Box::new(outcome)),
                        });
                    }
                    // Cancel is not a refusal: the file it was writing is left as it was, and the run
                    // says how far it got rather than blaming the campaign for it.
                    Err(_) if cancel.is_cancelled() => return said(steps, counts, true),
                    Err(e) => {
                        counts.refused += 1;
                        steps.push(Step {
                            named,
                            at: Some(at),
                            did: Did::Refused(e),
                        });
                    }
                }
                progress.add(1);
            }
            said(steps, counts, false)
        };
        self.recon.task = Some(self.spawn_task(label, run));
    }

    pub(super) fn on_campaign_written(&mut self, got: Written) {
        self.recon.busy = false;
        self.recon.task = None;
        self.recon.written = Some(got);
        let written = self.recon.written.as_ref().unwrap();
        let words = written_counts(written);
        let changed = match &written.result {
            Ok(steps) => steps
                .iter()
                .filter(|s| matches!(&s.did, Did::Wrote(o) if !o.applied.is_empty()))
                .count(),
            Err(_) => 0,
        };
        self.recon.note = words.clone();
        // A run that moved files is worth a toast: the window can be behind another tab by the time it
        // lands, and the number of files it wrote is the thing a person acts on.
        self.notify(words, None);
        // The document shows the file, and the file moved: read again every tab that holds one of them,
        // so the table and the text agree with the disk the run wrote.
        if changed > 0 {
            let moved: Vec<PathBuf> = self
                .recon
                .written
                .as_ref()
                .map(|w| {
                    w.result
                        .as_ref()
                        .ok()
                        .map(|steps| {
                            steps
                                .iter()
                                .filter(
                                    |s| matches!(&s.did, Did::Wrote(o) if !o.applied.is_empty()),
                                )
                                .filter_map(|s| s.at.clone())
                                .collect()
                        })
                        .unwrap_or_default()
                })
                .unwrap_or_default();
            let (tx, waker) = (self.tx.clone(), self.waker.clone());
            for d in &mut self.docs {
                if d.path
                    .as_deref()
                    .is_some_and(|p| moved.iter().any(|m| same_path(p, m)))
                {
                    super::reload(d, &tx, &waker, false);
                }
            }
            // Ask the walk again: the campaign has moved, and the answer the window shows about what its
            // files say now is the one from before the run.
            self.reconcile_run();
        }
    }

    pub(super) fn on_reconcile_done(&mut self, walk: Walk) {
        self.recon.busy = false;
        self.recon.task = None;
        self.recon.key = walk.key.clone();
        let totals = walk.totals;
        match walk.result {
            // A campaign whose ledgers cannot be folded into rounds has no findings to show, only the
            // refusal — which is the walk's own words about the ledgers, not a summary of them.
            Err(e) => {
                self.error = Some(e.clone());
                self.recon.rows.clear();
                self.recon.totals = None;
                self.recon.note = e.lines().next().unwrap_or_default().to_string();
            }
            Ok(rows) => {
                self.recon.rows = rows;
                self.recon.totals = Some(totals);
                self.recon.note = if walk.partial {
                    trf(
                        "{n} of the files were asked before the walk was cancelled.",
                        &[("n", &fmt_count(totals.files as u64))],
                    )
                } else if totals.drift == 0 && totals.refused == 0 && totals.gone == 0 {
                    trf(
                        "{n} files all hold what their rounds left.",
                        &[("n", &fmt_count(totals.files as u64))],
                    )
                } else {
                    trf(
                        "{drift} of {n} files say otherwise, and {patched} patches were cut.",
                        &[
                            ("drift", &fmt_count(totals.drift as u64)),
                            ("n", &fmt_count(totals.files as u64)),
                            ("patched", &fmt_count(totals.patched as u64)),
                        ],
                    )
                };
            }
        }
    }

    /// The last campaign run as the shared report, one row per file it was asked about. The counts
    /// are the file's own from the write that landed, and a file the run did not reach or could not
    /// correct stays out of the settled count rather than being reported as done.
    pub(crate) fn reconcile_report(&self) -> Option<Report> {
        let got = self.recon.written.as_ref()?;
        let mut report = Report::new("verilume", env!("CARGO_PKG_VERSION"), report::now());
        let direction = match got.direction {
            Direction::Back => "put the campaign back",
            Direction::Forward => "replayed the campaign forward",
        };
        report.notice(format!("run: {direction}"));
        let ledgers: Vec<String> = self.recon.ledgers.iter().map(|p| display_path(p)).collect();
        if !ledgers.is_empty() {
            report.notice(format!("ledgers: {}", ledgers.join(", ")));
        }
        let patch_dir = if self.recon.into.as_os_str().is_empty() {
            None
        } else {
            Some(display_path(&self.recon.into))
        };
        if let Some(dir) = &patch_dir {
            report.notice(format!("patch folder: {dir}"));
        }
        if !self.recon.key.is_empty() {
            report.notice(format!("key fields: {}", self.recon.key.join(",")));
        }
        if got.partial {
            report.notice(format!(
                "the run was cancelled after {} files",
                got.counts.total()
            ));
        }
        let mut inputs = ledgers;
        if let Some(dir) = patch_dir {
            inputs.push(dir);
        }
        let cancelled = got.partial;
        match &got.result {
            Err(e) => {
                let path = inputs.first().cloned().unwrap_or_default();
                report.push(
                    ReportRow::new(path, Status::Refused, e.clone()).with_inputs(inputs.clone()),
                );
            }
            Ok(steps) if steps.is_empty() => {
                report.notice("the ledgers hold the rounds of no file");
            }
            Ok(steps) => {
                for step in steps {
                    let path = display_path(step.at.as_deref().unwrap_or(&step.named));
                    let row = match &step.did {
                        Did::Missing => {
                            ReportRow::new(path, Status::Refused, "the file is not there")
                                .with_inputs(inputs.clone())
                        }
                        Did::Refused(why) => ReportRow::new(path, Status::Refused, why.clone())
                            .with_inputs(inputs.clone()),
                        Did::Wrote(o) => {
                            let changed = o.applied.len() as u64;
                            let not_taken = (o.unwritten(false) + o.kept.len()) as u64;
                            let verb = match got.direction {
                                Direction::Back => "put back",
                                Direction::Forward => "replayed",
                            };
                            let mut reason = if changed == 0 && o.already == 0 {
                                "the file took none of the corrections".to_string()
                            } else if changed == 0 {
                                format!("0 records {verb}; {} already agreed", o.already)
                            } else {
                                format!("{changed} records {verb}; {} already agreed", o.already)
                            };
                            if o.unwritten(false) > 0 {
                                reason.push_str(&format!(
                                    "; {} corrections the file would not take",
                                    o.unwritten(false)
                                ));
                            }
                            if !o.kept.is_empty() {
                                reason.push_str(&format!(
                                    "; {} fields held back by the rule",
                                    o.kept.len()
                                ));
                            }
                            if o.untouched > 0 {
                                reason.push_str(&format!(
                                    "; {} lines left as they were",
                                    o.untouched
                                ));
                            }
                            let status = if (changed == 0 && o.already == 0) || not_taken > 0 {
                                Status::Findings
                            } else {
                                Status::Ok
                            };
                            ReportRow::new(path, status, reason)
                                .with_inputs(inputs.clone())
                                .with_counts(changed, o.already, not_taken)
                        }
                    };
                    report.push(row);
                }
            }
        }
        if cancelled {
            let path = inputs.first().cloned().unwrap_or_default();
            report.push(
                ReportRow::new(
                    path,
                    Status::Cancelled,
                    "the run was cancelled before the campaign finished",
                )
                .with_inputs(inputs.clone()),
            );
        }
        Some(report)
    }

    /// Saves the last campaign run's report as the Markdown and JSON pair. The report is built
    /// before the dialog so a run with nothing to say opens no dialog at all.
    pub(crate) fn export_reconcile_report(&mut self) {
        if self.recon.busy {
            return;
        }
        let Some(report) = self.reconcile_report() else {
            return;
        };
        let base = self
            .recon
            .ledgers
            .first()
            .and_then(|p| p.file_stem())
            .and_then(|s| s.to_str())
            .unwrap_or("campaign")
            .to_string();
        let stem = format!("{base}-report");
        let title = tr("Save report…");
        if let Some(id) = report_export::save_with_dialog(self, title, &stem, move || report) {
            self.recon.busy = true;
            self.recon.task = Some(id);
        }
    }

    pub(super) fn reconcile_window(&mut self, ctx: &egui::Context) {
        if !self.recon.open {
            return;
        }
        let mut open = true;
        let mut add = false;
        let mut clear = false;
        let mut dropped: Option<usize> = None;
        let mut browse = false;
        let mut walk = false;
        // Which way the last campaign run was asked to write: back, forward, or not at all this frame.
        let mut write: Option<bool> = None;
        // Where the drift of one file is answered by a patch the repair window can run, and which patch
        // a click asked to be shown. Collected here because the rows are drawn from the window's own
        // state, which the app cannot borrow twice.
        let mut repair: Option<(PathBuf, Vec<PathBuf>)> = None;
        let mut reveal: Option<PathBuf> = None;
        let mut save_report = false;
        let mut seen = Seen::default();
        let ui = &mut self.recon;
        egui::Window::new(tr("Reconcile a campaign"))
            .open(&mut open)
            .default_size([680.0, 480.0])
            .resizable(true)
            .show(ctx, |w| {
                w.horizontal(|w| {
                    match ui.ledgers.as_slice() {
                        [one] => {
                            w.label(trf("Ledger: {file}", &[("file", &file_name(one))]));
                        }
                        many if many.len() > 1 => {
                            w.label(trf(
                                "Ledgers of the campaign: {n}",
                                &[("n", &fmt_count(many.len() as u64))],
                            ));
                        }
                        _ => {
                            w.label(trf("Ledger: {file}", &[("file", "—")]));
                        }
                    }
                    if w.button(tr("Add files…")).clicked() {
                        add = true;
                    }
                    if !ui.ledgers.is_empty() && w.button(tr("Remove all")).clicked() {
                        clear = true;
                    }
                });
                // Named one at a time because a campaign's rounds are added as they are found, and the
                // order they are added in says nothing about the rounds: the ledgers date themselves.
                if ui.ledgers.len() > 1 {
                    egui::ScrollArea::vertical()
                        .max_height(70.0)
                        .auto_shrink([false, true])
                        .show(w, |w| {
                            for (n, p) in ui.ledgers.iter().enumerate() {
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
                    w.label(tr("Patch folder"));
                    let mut text = ui.into.to_string_lossy().into_owned();
                    let edited = w
                        .add(egui::TextEdit::singleline(&mut text).desired_width(300.0))
                        .changed();
                    if edited {
                        ui.into = PathBuf::from(text);
                    }
                    if w.button(tr("Browse…")).clicked() {
                        browse = true;
                    }
                });
                // Rules of the walk rather than of a file, so they are ticked before it runs and the
                // button says what the next run will do with them.
                w.horizontal(|w| {
                    w.checkbox(&mut ui.all_findings, tr("Name every record that drifted"));
                });
                w.horizontal(|w| {
                    w.checkbox(&mut ui.force, tr("Write over a patch already there"));
                });
                w.horizontal(|w| {
                    w.checkbox(
                        &mut ui.merge,
                        tr("Carry the fields a round took out as nulls (--merge-patch)"),
                    );
                });
                w.separator();
                let busy = ui.busy;
                w.horizontal(|w| {
                    // One button, whose name is the answer the next walk gives: with no folder it only
                    // reads, with one it leaves the corrections on disk as well.
                    let label = match ui.answers_only() {
                        true => tr("Ask what its files say now"),
                        false => tr("Cut a patch per drifted file"),
                    };
                    w.add_enabled_ui(!busy, |w| {
                        let here = w.button(label);
                        seen.action = seen.action.or(Some(here.rect));
                        if here.clicked() {
                            walk = true;
                        }
                    });
                    if busy {
                        w.spinner();
                        w.label(ui.doing.clone());
                    }
                });
                // The two answers a walk cannot give, which are the ones a campaign is run for: putting
                // the whole folder back, and putting it forward again. They write, so they wait for the
                // walk the way the walk waits for them.
                w.horizontal(|w| {
                    w.add_enabled_ui(!busy, |w| {
                        let here = w.button(tr("Put the whole campaign back"));
                        seen.back = seen.back.or(Some(here.rect));
                        if here.clicked() {
                            write = Some(false);
                        }
                        let here = w.button(tr("Replay the campaign forward"));
                        seen.on = seen.on.or(Some(here.rect));
                        if here.clicked() {
                            write = Some(true);
                        }
                    });
                });
                // The last campaign run, file by file. It is read above the walk's answer because the two
                // talk about different moments: the run says what it moved, and the walk says what the
                // files say now that it moved them.
                if let Some(got) = &ui.written {
                    w.separator();
                    let mut which = match got.direction {
                        Direction::Back => tr("Put the campaign back").to_string(),
                        Direction::Forward => tr("Replayed the campaign forward").to_string(),
                    };
                    // A run Cancel stopped leaves the files it had not reached alone, which is the fact a
                    // person needs before they trust the counts below it to describe the whole campaign.
                    if got.partial {
                        which.push_str(&trf(
                            ", {n} of its files were reached",
                            &[("n", &fmt_count(got.counts.total() as u64))],
                        ));
                    }
                    w.strong(which);
                    // The counts line is drawn here as well as being the note, because the run asks the
                    // walk again and the walk's answer takes the note over.
                    w.horizontal(|w| {
                        w.label(written_counts(got));
                        w.add_enabled_ui(!ui.busy, |w| {
                            if w.button(tr("Save report…")).clicked() {
                                save_report = true;
                            }
                        });
                    });
                    egui::ScrollArea::vertical()
                        .max_height(200.0)
                        .auto_shrink([false, true])
                        .show(w, |w| match &got.result {
                            // The ledgers refused the whole run, so there is no file-by-file answer — only
                            // the engine's words about the folder, which may name the round at fault.
                            Err(e) => {
                                for line in e.lines() {
                                    w.monospace(line.to_string());
                                }
                            }
                            Ok(steps) => {
                                for step in steps {
                                    w.vertical(|w| {
                                        w.horizontal(|w| {
                                            w.label(file_name(&step.named));
                                            // A campaign whose rounds live apart from its files writes
                                            // the file it found, which is not the name the ledger spells.
                                            match &step.at {
                                                Some(at)
                                                    if file_name(at) != file_name(&step.named) =>
                                                {
                                                    w.weak(at.to_string_lossy().into_owned());
                                                }
                                                _ => {}
                                            }
                                        });
                                        for line in written_report(step, got.direction) {
                                            match line.kind {
                                                ReportKind::Said => w.strong(line.text),
                                                ReportKind::Weak => w.weak(line.text),
                                                ReportKind::Warn => {
                                                    w.colored_label(theme::warn_text(w), line.text)
                                                }
                                                ReportKind::Mono => w.monospace(line.text),
                                            };
                                        }
                                    });
                                }
                            }
                        });
                }
                if let Some(t) = &ui.totals {
                    w.separator();
                    // The count first, because it is the part that says whether anything is to do; the
                    // rows below are the part that says what.
                    w.strong(trf(
                        "{n} files: {holds} hold what their rounds left, {drift} say otherwise, {refused} could not be read, {gone} are not there.",
                        &[
                            ("n", &fmt_count(t.files as u64)),
                            ("holds", &fmt_count(t.holds as u64)),
                            ("drift", &fmt_count(t.drift as u64)),
                            ("refused", &fmt_count(t.refused as u64)),
                            ("gone", &fmt_count(t.gone as u64)),
                        ],
                    ));
                    let mut parts: Vec<String> = Vec::new();
                    if t.wrong > 0 {
                        parts.push(trf(
                            "{n} records say otherwise",
                            &[("n", &fmt_count(t.wrong))],
                        ));
                    }
                    if t.absent > 0 {
                        parts.push(trf(
                            "{n} corrections the file does not have",
                            &[("n", &fmt_count(t.absent))],
                        ));
                    }
                    if t.patched > 0 {
                        parts.push(trf(
                            "{n} patches cut",
                            &[("n", &fmt_count(t.patched as u64))],
                        ));
                    }
                    if !parts.is_empty() {
                        w.weak(parts.join(", "));
                    }
                    // The key is what a repair run has to be told and what no patch file says about
                    // itself, so a campaign that reads its drift off this window reads the key too.
                    if !ui.key.is_empty() {
                        w.weak(trf(
                            "The rounds keyed their records by {key}.",
                            &[("key", &ui.key.join(","))],
                        ));
                    }
                }
                if !ui.rows.is_empty() {
                    w.separator();
                    egui::ScrollArea::vertical()
                        .max_height(320.0)
                        .auto_shrink([false, true])
                        .show(w, |w| {
                            for row in &ui.rows {
                                w.vertical(|w| {
                                    w.horizontal(|w| {
                                        w.label(file_name(&row.file));
                                        w.weak(trf(
                                            "{rounds} rounds, {entries} entries, {records} records, {changes} changes",
                                            &[
                                                ("rounds", &fmt_count(row.rounds)),
                                                ("entries", &fmt_count(row.entries)),
                                                ("records", &fmt_count(row.records)),
                                                ("changes", &fmt_count(row.changes)),
                                            ],
                                        ));
                                    });
                                    row_words(w, row, &mut repair, &mut reveal, &mut seen);
                                    w.separator();
                                });
                            }
                        });
                }
                if !ui.note.is_empty() {
                    w.label(ui.note.clone());
                }
            });
        self.recon.open = open;
        self.recon.seen = seen;
        if add {
            if let Some(files) = self.pick_ledgers() {
                for f in files {
                    if !self.recon.ledgers.iter().any(|p| same_path(p, &f)) {
                        self.recon.ledgers.push(f);
                    }
                }
                // A run of the campaign before it grew has no more claim on the window than a walk of
                // the ledgers it no longer holds.
                self.recon.written = None;
                self.reconcile_run();
            }
        }
        if clear {
            self.recon.ledgers.clear();
            self.recon.rows.clear();
            self.recon.totals = None;
            self.recon.written = None;
        }
        if let Some(n) = dropped {
            if n < self.recon.ledgers.len() {
                self.recon.ledgers.remove(n);
                self.recon.written = None;
                self.reconcile_run();
            }
        }
        if browse {
            if let Some(dir) = native_dialog::file().pick_folder() {
                self.recon.into = dir;
            }
        }
        if walk {
            self.reconcile_run();
        }
        if let Some(forward) = write {
            self.campaign_run(forward);
        }
        if save_report {
            self.export_reconcile_report();
        }
        // The patch folder a campaign chose is where its answers are, so showing one row's patch shows
        // the folder the walk wrote them all into.
        if let Some(p) = reveal {
            self.shell_file(&p, ShellAction::Reveal);
        }
        if let Some((target, patches)) = repair {
            self.open_repair_all(target, patches);
        }
    }
}

/// The closing line of a campaign run: how many files it was asked about and what each of the four
/// answers was. The counts are the same engine counts the command line ends its walk with, so a window
/// cannot report a campaign the terminal calls unfinished; the words are the window's own, translated,
/// and they name what the run *did* rather than whether each file agreed. It is drawn in the report as
/// well as put in the note, because a run that moved files asks the walk again and the walk's answer
/// takes the note over.
pub(crate) fn written_counts(got: &Written) -> String {
    let counts = got.counts;
    match &got.result {
        // The ledgers themselves are the problem, which is the engine's sentence about them.
        Err(e) => e.lines().next().unwrap_or_default().to_string(),
        Ok(_) if counts.total() == 0 => {
            tr("The ledgers hold the rounds of no file, so there is nothing there to write.")
                .to_string()
        }
        Ok(_) => {
            // Two sentences rather than one with a word swapped in, because the languages differ about
            // where the verb of a count goes.
            match got.direction {
                Direction::Back => trf(
                    "{n} records files: {settled} put back, {nothing} took nothing, {missing} are not there, {refused} refused.",
                    &[
                        ("n", &fmt_count(counts.total() as u64)),
                        ("settled", &fmt_count(counts.settled as u64)),
                        ("nothing", &fmt_count(counts.nothing as u64)),
                        ("missing", &fmt_count(counts.missing as u64)),
                        ("refused", &fmt_count(counts.refused as u64)),
                    ],
                ),
                Direction::Forward => trf(
                    "{n} records files: {settled} replayed, {nothing} took nothing, {missing} are not there, {refused} refused.",
                    &[
                        ("n", &fmt_count(counts.total() as u64)),
                        ("settled", &fmt_count(counts.settled as u64)),
                        ("nothing", &fmt_count(counts.nothing as u64)),
                        ("missing", &fmt_count(counts.missing as u64)),
                        ("refused", &fmt_count(counts.refused as u64)),
                    ],
                ),
            }
        }
    }
}

/// How a line of a campaign run's report about one file is drawn. The kind is part of the finding: which
/// count the run stands on, which numbers only explain it, and which lines a person has to act on.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum ReportKind {
    /// The headline count of the file.
    Said,
    /// A number that only explains the headline.
    Weak,
    /// Something the file would not take.
    Warn,
    /// One named finding, in the record's own key.
    Mono,
}

/// One line of that report.
#[derive(Debug)]
struct ReportLine {
    kind: ReportKind,
    text: String,
}

/// What a campaign run did about one of its files, in the counts the write itself returned. Three
/// findings a walk cannot make belong here: how much the file took, how much it had already been told,
/// and how much it would not swallow — a campaign whose report says only "done" is a campaign a person
/// has to reconcile by hand to learn that one round of it was refused. The lines are made apart from
/// being drawn so that a report can be counted, not only looked at.
fn written_report(step: &Step, forward: Direction) -> Vec<ReportLine> {
    let mut out: Vec<ReportLine> = Vec::new();
    let mut say = |kind: ReportKind, text: String| out.push(ReportLine { kind, text });
    match &step.did {
        // The rounds still stand in the ledger; the file they describe is not there to be moved, so no
        // correction of this campaign was written anywhere.
        Did::Missing => say(ReportKind::Weak, tr("the file is not there").to_string()),
        // The engine's own sentence, which is the sentence the command line prints for the same refusal.
        Did::Refused(why) => {
            for line in why.lines() {
                say(ReportKind::Warn, line.to_string());
            }
        }
        Did::Wrote(o) => {
            let n = o.applied.len();
            let said = match forward {
                Direction::Forward => trf(
                    "{n} records replayed to what their rounds left",
                    &[("n", &fmt_count(n as u64))],
                ),
                Direction::Back => trf(
                    "{n} records put back to what their rounds found",
                    &[("n", &fmt_count(n as u64))],
                ),
            };
            if n == 0 && o.already == 0 {
                say(
                    ReportKind::Weak,
                    tr("the file took none of the corrections").to_string(),
                );
            } else if n == 0 {
                say(ReportKind::Weak, said);
            } else {
                say(ReportKind::Said, said);
            }
            // The file agreeing beforehand is the reason a campaign can be run twice without harm, and
            // the number of files where it happened is what tells that from a campaign that did nothing.
            if o.already > 0 {
                say(
                    ReportKind::Weak,
                    trf(
                        "{n} already said what the rounds left",
                        &[("n", &fmt_count(o.already))],
                    ),
                );
            }
            if o.untouched > 0 {
                say(
                    ReportKind::Weak,
                    trf(
                        "{n} lines were left as they were",
                        &[("n", &fmt_count(o.untouched))],
                    ),
                );
            }
            let held = o.unwritten(false);
            if held > 0 {
                // Warn-coloured, because a campaign that took most of its corrections and refused a few
                // reads as a success in every count above this one.
                say(
                    ReportKind::Warn,
                    trf(
                        "{n} corrections the file would not take",
                        &[("n", &fmt_count(held as u64))],
                    ),
                );
                // Named one kind at a time, because the kind is what a person acts on: a field the
                // record never had is a misspelling in the round, a key the file does not hold is a
                // record that went missing, and a key of several lines is one the round cannot answer.
                let mut shown = 0usize;
                for v in o.novel.iter().take(NAMED) {
                    shown += 1;
                    // The patch is named as well as the line, since a campaign reads its rounds together
                    // and a line number means nothing on its own across a folder of them.
                    let from = match &v.patch {
                        Some(p) => file_name(p),
                        None => tr("the ledger").to_string(),
                    };
                    say(
                        ReportKind::Mono,
                        trf(
                            "{key} has no field {field} ({from})",
                            &[("key", &v.key_json), ("field", &v.field), ("from", &from)],
                        ),
                    );
                }
                for k in o.ambiguous.iter().take(NAMED) {
                    shown += 1;
                    say(
                        ReportKind::Mono,
                        trf("{key} stands for more than one record", &[("key", k)]),
                    );
                }
                for u in o.missing.iter().take(NAMED) {
                    shown += 1;
                    say(
                        ReportKind::Mono,
                        trf("the file holds no record {key}", &[("key", &u.key_json)]),
                    );
                }
                let more = held - shown.min(held);
                if more > 0 {
                    say(
                        ReportKind::Weak,
                        trf("… and {n} more.", &[("n", &fmt_count(more as u64))]),
                    );
                }
            }
        }
    }
    out
}

/// What the walk said about one file, in the four answers it has: where the file is, whether it
/// agrees, and what answers the disagreement when a patch folder was named.
fn row_words(
    w: &mut egui::Ui,
    row: &Row,
    repair: &mut Option<(PathBuf, Vec<PathBuf>)>,
    reveal: &mut Option<PathBuf>,
    seen: &mut Seen,
) {
    let found = &row.found;
    let Some(target) = &found.target else {
        // A campaign that archived or deleted its outputs leaves the ledger as the record of a file no
        // longer here. The rounds still add up; there is nothing to ask the file.
        w.weak(tr("the file is not there"));
        return;
    };
    let Some(check) = &found.check else {
        w.weak(trf(
            "it cannot be read: {why}",
            &[("why", &found.refused.clone().unwrap_or_default())],
        ));
        return;
    };
    if check.is_ok() {
        w.weak(tr("holds what its rounds left"));
        return;
    }
    // One sentence with two endings, read as prose rather than as two counters.
    let otherwise = |n: usize| trf("{n} records say otherwise", &[("n", &fmt_count(n as u64))]);
    let missing = |n: usize| {
        trf(
            "{n} corrections the file does not have",
            &[("n", &fmt_count(n as u64))],
        )
    };
    let parts = match (check.wrong.len(), check.absent.len()) {
        (0, m) => missing(m),
        (n, 0) => otherwise(n),
        (n, m) => format!("{}, {}", otherwise(n), missing(m)),
    };
    // Said as a finding about the file rather than an accusation: a campaign undone on purpose and one
    // whose output was replaced by an older copy look the same from here.
    let tail = match found.undone {
        true => tr(", and it says what the rounds found there, which is what an undo leaves"),
        false => "",
    };
    w.colored_label(theme::warn_text(w), format!("{parts}{tail}"));
    // The sample the walk was told to keep: which record, which field, and what each side holds there,
    // which is what tells an edit after the round from an older copy of the file.
    for d in check.drifted.iter().take(NAMED) {
        w.monospace(format!(
            "{} {}: {}, not {}",
            d.key, d.field, d.says, d.meant
        ));
    }
    if check.drifted.len() > NAMED {
        w.weak(trf(
            "… and {n} more.",
            &[("n", &fmt_count((check.drifted.len() - NAMED) as u64))],
        ));
    }
    match &found.patch {
        Some(Ok(Some(patch))) => {
            // A patch is narrower than the round that drifted: it says what a field should hold and
            // never that a field is to go, so the window says what it left out rather than letting a
            // folder that filled up read as a full answer.
            let mut said = trf(
                "{n} records put in {file}",
                &[
                    ("n", &fmt_count(patch.records as u64)),
                    ("file", &file_name(&patch.at)),
                ],
            );
            if patch.held_back > 0 {
                said.push_str(&trf(
                    ", {n} fields a patch cannot carry",
                    &[("n", &fmt_count(patch.held_back as u64))],
                ));
            }
            if patch.removals > 0 {
                said.push_str(&trf(
                    ", {n} removals carried as nulls",
                    &[("n", &fmt_count(patch.removals as u64))],
                ));
            }
            w.weak(said);
            w.horizontal(|w| {
                let here = w.small_button(tr("Repair this file"));
                seen.repair = seen.repair.or(Some(here.rect));
                if here.clicked() {
                    // The repair window is the same run the command line prints: the patch in, then the
                    // file checked against it, with a ledger beside the records so it comes undone.
                    *repair = Some((target.clone(), vec![patch.at.clone()]));
                }
                let here = w.small_button(tr("Show patch"));
                seen.show = seen.show.or(Some(here.rect));
                if here.clicked() {
                    *reveal = Some(patch.at.clone());
                }
            });
        }
        // The drift was named and nothing was written: a record the file lost is beyond any patch,
        // which finds its record by key.
        Some(Ok(None)) => {
            w.weak(tr("no patch: the drift holds nothing a patch carries"));
        }
        Some(Err(why)) => {
            w.weak(trf("the patch was not written: {why}", &[("why", why)]));
        }
        None => {}
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn wrote(applied: usize, already: u64, untouched: u64) -> Did {
        Did::Wrote(Box::new(repair::Outcome {
            records: applied as u64 + untouched,
            applied: (0..applied)
                .map(|n| repair::Applied {
                    line: n as u64 + 1,
                    key_json: format!("{{\"id\":{n}}}"),
                    edits: Vec::new(),
                })
                .collect(),
            already,
            untouched,
            ..Default::default()
        }))
    }

    fn step(did: Did) -> Step {
        Step {
            named: "/somewhere/a.jsonl".into(),
            at: Some("/somewhere/a.jsonl".into()),
            did,
        }
    }

    fn kinds(lines: &[ReportLine]) -> Vec<ReportKind> {
        lines.iter().map(|l| l.kind).collect()
    }

    /// The report of a file the run could not reach says only that, because a count of what was written
    /// there would read as though something had been.
    #[test]
    fn a_file_that_is_not_there_is_said_once() {
        let got = written_report(
            &Step {
                named: "/somewhere/a.jsonl".into(),
                at: None,
                did: Did::Missing,
            },
            Direction::Back,
        );
        assert_eq!(kinds(&got), vec![ReportKind::Weak]);
    }

    /// A refusal is the engine's own sentence, kept whole: it may name the round at fault, and a report
    /// that trimmed it to its first line would hide which of six ledgers was meant.
    #[test]
    fn a_refusal_keeps_every_line_of_the_engine_words() {
        let got = written_report(
            &step(Did::Refused(
                "the file cannot be read: is a directory\nround 2 (l2.jsonl): no key".into(),
            )),
            Direction::Forward,
        );
        let said: Vec<&str> = got.iter().map(|l| l.text.as_str()).collect();
        assert_eq!(
            (kinds(&got), said),
            (
                vec![ReportKind::Warn; 2],
                vec![
                    "the file cannot be read: is a directory",
                    "round 2 (l2.jsonl): no key"
                ]
            )
        );
    }

    /// The headline carries the count of what the file took, and the two numbers beside it explain it
    /// rather than reporting findings of their own.
    #[test]
    fn a_write_leads_with_what_it_changed_and_explains_the_rest() {
        let got = written_report(&step(wrote(2, 3, 4)), Direction::Back);
        assert_eq!(
            kinds(&got),
            vec![ReportKind::Said, ReportKind::Weak, ReportKind::Weak]
        );
        // The counts are the finding, whatever language the window speaks.
        assert!(got[0].text.contains('2'), "{}", got[0].text);
        assert!(got[1].text.contains('3'), "{}", got[1].text);
        assert!(got[2].text.contains('4'), "{}", got[2].text);
    }

    /// A file that took nothing is not given a count to boast from, and a file whose records already
    /// agreed is counted with the same weak voice — the difference between the two is the `already`
    /// line, which only the second has.
    #[test]
    fn a_file_that_took_nothing_is_not_reported_as_a_write() {
        let none = written_report(&step(wrote(0, 0, 0)), Direction::Forward);
        assert_eq!(kinds(&none), vec![ReportKind::Weak]);
        assert!(!none[0].text.contains('0'), "{}", none[0].text);
        let agreed = written_report(&step(wrote(0, 2, 0)), Direction::Forward);
        assert_eq!(kinds(&agreed), vec![ReportKind::Weak, ReportKind::Weak]);
        assert!(agreed[1].text.contains('2'), "{}", agreed[1].text);
    }

    /// What a file would not swallow is warned about and then named, a few of each kind: a campaign can
    /// hold back a thousand fields, and a report that listed them is a report nobody reads.
    #[test]
    fn a_run_held_back_warns_once_and_names_a_few() {
        let novel = (1..=10)
            .map(|n| repair::Novel {
                key_json: format!("{{\"n\":{n}}}"),
                field: "explaintion".into(),
                line: n,
                patch: Some("/somewhere/p1.jsonl".into()),
                near: Some("explanation".into()),
            })
            .collect();
        let ambiguous: Vec<String> = (1..=10).map(|n| format!("{{\"a\":{n}}}")).collect();
        let got = written_report(
            &step(Did::Wrote(Box::new(repair::Outcome {
                applied: vec![repair::Applied {
                    line: 1,
                    key_json: "{\"id\":1}".into(),
                    edits: Vec::new(),
                }],
                novel,
                ambiguous,
                ..Default::default()
            }))),
            Direction::Back,
        );
        let mut ks = kinds(&got);
        let tail = ks.pop().unwrap();
        assert_eq!(
            ks,
            vec![
                ReportKind::Said,
                ReportKind::Warn,
                ReportKind::Mono,
                ReportKind::Mono,
                ReportKind::Mono,
                ReportKind::Mono,
                ReportKind::Mono,
                ReportKind::Mono,
                ReportKind::Mono,
                ReportKind::Mono
            ],
            "{got:?}"
        );
        assert_eq!(tail, ReportKind::Weak, "{got:?}");
        let all: String = got
            .iter()
            .map(|l| l.text.as_str())
            .collect::<Vec<_>>()
            .join("\n");
        for n in 1..=4 {
            assert!(all.contains(&format!("\"n\":{n}")), "{all}");
            assert!(all.contains(&format!("\"a\":{n}")), "{all}");
        }
        for n in 5..=10 {
            assert!(!all.contains(&format!("\"n\":{n}")), "{all}");
            assert!(!all.contains(&format!("\"a\":{n}")), "{all}");
        }
        // The patch is named beside the line, since a campaign reads its rounds together.
        assert!(all.contains("p1.jsonl"), "{all}");
        // Twenty were held back and eight were named, so the remainder is the last line's business.
        assert!(got[1].text.contains("20"), "{}", got[1].text);
        assert!(got.last().unwrap().text.contains('2'), "{:?}", got.last());
    }

    /// A record the file does not hold is a finding of its own kind, and it is counted among what the
    /// file would not take even though nothing about it was written.
    #[test]
    fn a_record_the_file_lost_is_named_as_held_back() {
        let missing = (1..=5)
            .map(|n| repair::Unfound {
                key_json: format!("{{\"m\":{n}}}"),
                line: n,
                patch: None,
            })
            .collect();
        let got = written_report(
            &step(Did::Wrote(Box::new(repair::Outcome {
                missing,
                ..Default::default()
            }))),
            Direction::Forward,
        );
        assert_eq!(
            kinds(&got),
            vec![
                ReportKind::Weak,
                ReportKind::Warn,
                ReportKind::Mono,
                ReportKind::Mono,
                ReportKind::Mono,
                ReportKind::Mono,
                ReportKind::Weak,
            ],
            "{got:?}"
        );
        let all: String = got
            .iter()
            .map(|l| l.text.as_str())
            .collect::<Vec<_>>()
            .join("\n");
        for n in 1..=4 {
            assert!(all.contains(&format!("\"m\":{n}")), "{all}");
        }
        assert!(!all.contains("\"m\":5"), "{all}");
    }

    /// The exported report is judged from its own summary, not from the counts the window printed:
    /// a missing file and a refusal are refused rows, and a run Cancel cut short says cancelled
    /// rather than counting the files it never reached as settled.
    #[test]
    fn a_report_keeps_what_did_not_land_out_of_done() {
        let mut app = crate::app::test_app();
        app.recon.ledgers = vec!["/somewhere/l1.jsonl".into()];
        app.recon.written = Some(Written {
            direction: Direction::Forward,
            result: Ok(vec![
                step(wrote(2, 1, 4)),
                Step {
                    named: "/somewhere/b.jsonl".into(),
                    at: None,
                    did: Did::Missing,
                },
                Step {
                    named: "/somewhere/c.jsonl".into(),
                    at: None,
                    did: Did::Refused("cannot write /somewhere/c.jsonl".into()),
                },
            ]),
            counts: repair::CampaignCounts::default(),
            partial: true,
        });
        let report = app.reconcile_report().expect("the run has a report");
        let j = report.json();
        assert_eq!(j["summary"]["ok"], 1);
        assert_eq!(j["summary"]["findings"], 0);
        assert_eq!(j["summary"]["refused"], 2);
        assert_eq!(j["summary"]["cancelled"], 1);
        let rows = j["rows"].as_array().unwrap();
        assert_eq!(rows.len(), 4);
        let wrote = rows
            .iter()
            .find(|r| r["path"] == "/somewhere/a.jsonl")
            .unwrap();
        assert_eq!(
            (wrote["status"].as_str(), wrote["changed"].as_u64()),
            (Some("ok"), Some(2))
        );
        assert_eq!(wrote["already"].as_u64(), Some(1));
        assert_eq!(wrote["not_taken"].as_u64(), Some(0));
        let cancelled = rows.iter().find(|r| r["status"] == "cancelled").unwrap();
        assert!(cancelled["reason"].as_str().unwrap().contains("cancelled"));
    }

    /// A file that wrote some corrections and refused others is a finding rather than a finished
    /// row, and the count it did not take is named beside the ones it did.
    #[test]
    fn a_report_keeps_unwritten_corrections_as_findings() {
        let mut app = crate::app::test_app();
        app.recon.written = Some(Written {
            direction: Direction::Back,
            result: Ok(vec![step(Did::Wrote(Box::new(repair::Outcome {
                applied: vec![repair::Applied {
                    line: 1,
                    key_json: "{\"id\":1}".into(),
                    edits: Vec::new(),
                }],
                novel: vec![repair::Novel {
                    key_json: "{\"id\":2}".into(),
                    field: "explaintion".into(),
                    line: 2,
                    patch: None,
                    near: Some("explanation".into()),
                }],
                ..Default::default()
            })))]),
            counts: repair::CampaignCounts::default(),
            partial: false,
        });
        let j = app.reconcile_report().unwrap().json();
        assert_eq!(j["summary"]["ok"], 0);
        assert_eq!(j["summary"]["findings"], 1);
        let row = &j["rows"][0];
        assert_eq!(row["changed"].as_u64(), Some(1));
        assert_eq!(row["not_taken"].as_u64(), Some(1));
        assert!(row["reason"].as_str().unwrap().contains("would not take"));
    }
}
