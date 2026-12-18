//! File → Reconcile a campaign against its ledgers…: the walk of `bigtext ledger LEDGER… --files`,
//! run over the ledgers a campaign left in a folder. A campaign repairs a records file round by round
//! and writes one ledger per round, so a folder of rounds is more record than a person can hold: what
//! the rounds signed for and what the file says now are read back from the ledgers instead. Each file
//! gets one of four answers — it is not there, it could not be read, it holds what its newest round
//! left, or it says otherwise — and a file that says what the rounds *found* rather than what they left
//! is an undid campaign rather than an edited one. Where a patch folder is named, a drift comes back
//! with the patch that answers it, which is the file the repair window runs.

use std::path::PathBuf;

use bigtext::jobs::{CancelToken, Progress};
use bigtext::repair::{self, ReconAsk};

use super::filter_panel::{file_name, fmt_count};
use super::i18n::{tr, trf};
use super::native_dialog;
use super::shell::ShellAction;
use super::tasks::TaskOutcome;
use super::{same_path, theme, BigTextApp};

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
    pub rows: Vec<Row>,
    pub totals: Option<Totals>,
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
    /// The first drifted row's hand-off to the repair window, and the patch a person may want to see.
    pub(crate) repair: Option<egui::Rect>,
    pub(crate) show: Option<egui::Rect>,
}

impl BigTextApp {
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
        let label = tr("Reconciling a campaign").into();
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
        // Where the drift of one file is answered by a patch the repair window can run, and which patch
        // a click asked to be shown. Collected here because the rows are drawn from the window's own
        // state, which the app cannot borrow twice.
        let mut repair: Option<(PathBuf, Vec<PathBuf>)> = None;
        let mut reveal: Option<PathBuf> = None;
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
                        w.label(tr("Reconciling a campaign"));
                    }
                });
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
                self.reconcile_run();
            }
        }
        if clear {
            self.recon.ledgers.clear();
            self.recon.rows.clear();
            self.recon.totals = None;
        }
        if let Some(n) = dropped {
            if n < self.recon.ledgers.len() {
                self.recon.ledgers.remove(n);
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
