//! File → Ledger browser…: what a campaign's ledgers recorded, one field of one record per row.
//! The reconcile window says what a folder of rounds left each records file saying; this answers
//! the question a person asks when a file does not say what they expected, which is which round
//! touched this record and what it wrote over. The rows come from the reader an undo trusts
//! ([`repair::for_each_entry`]) and in the order the rounds were run, so a list that says a field
//! changed cannot disagree with the run that could put its value back.

use std::path::PathBuf;

use verilume::columnar::clip;
use verilume::jobs::{CancelToken, Progress};
use verilume::repair::{self, EntryWalk};

use super::filter_panel::{file_name, fmt_count};
use super::i18n::{tr, trf};
use super::native_dialog;
use super::tasks::TaskOutcome;
use super::{same_path, VerilumeApp};

/// How many changes the list holds before it says there are more: fifty thousand edits is not a
/// thing to put on screen, and a window that tried would spend the memory and the frame both.
const CAP: usize = 400;

/// How much of a value a row shows before the ellipsis. The change is read from the ledger and not
/// edited here, so the whole of a long value stays where it is, one keystroke away in the file.
const WIDTH: usize = 44;

/// How many of a ledger's unreadable lines the window names before it counts the rest.
const NAMED: usize = 4;

/// One field of one record, as one round of the campaign left it in its ledger.
#[derive(Debug)]
pub struct Row {
    /// Which round wrote it, counted from the oldest ledger of the walk.
    pub round: usize,
    /// Where the record stood in the file the round read.
    pub line: u64,
    /// The record's key as the ledger spells it, JSON text such as `{"id":7}`.
    pub key: String,
    /// The file the round read, when the ledger names one.
    pub file: Option<PathBuf>,
    pub field: String,
    /// What the field held before the round and what it left: `None` is the field not being there.
    pub before: Option<String>,
    pub after: Option<String>,
    /// Entry point, caller label and proof status, absent on entries written before they existed.
    pub origin: Option<String>,
    pub actor: Option<String>,
    pub confirmed: Option<bool>,
    /// The later entry that changed the same field of the same record, when one exists.
    pub superseded_by: Option<repair::LedgerSource>,
}

/// A walk a worker finished: the rows it kept, and what the ledgers say about themselves.
#[derive(Debug)]
pub struct Read {
    /// The rows the filters left, or the words that say why the list has none.
    pub rows: Result<Vec<Row>, String>,
    /// Entries the ledgers hold, counted over the whole of them however the list was cut.
    pub entries: u64,
    /// Entries the walk looked at before it stopped.
    pub read: u64,
    /// The key fields the rounds found their records by.
    pub keys: Vec<String>,
    /// The records files the rounds spoke of, which is how a row with no file of its own is opened.
    pub files: Vec<PathBuf>,
    /// Lines the ledgers hold that are not records, each named with the ledger it came from.
    pub refused: Vec<String>,
    /// Whether the list hit its cap before the walk reached the end, even inside one entry.
    pub capped: bool,
}

impl Read {
    /// A walk that refused to start, with a shape so the window can still say why it lists nothing.
    fn refusal(words: String) -> Read {
        Read {
            rows: Err(words),
            entries: 0,
            read: 0,
            keys: Vec::new(),
            files: Vec::new(),
            refused: Vec::new(),
            capped: false,
        }
    }

    /// Whether the list is the head of the campaign rather than the whole of it, which a person
    /// reading forty rows has to know before concluding that nothing else changed. Seen by the
    /// self-test because a window that says nothing about its own cut is the defect a test cannot
    /// catch from the rows.
    pub(crate) fn part(&self) -> bool {
        self.entries > self.read
    }

    /// What the walk counted, in the window's own words. The rows the filters left are asked rather
    /// than stored, because that number belongs to the question on screen, not to the ledgers.
    fn tally(&self, kept: usize) -> String {
        trf(
            "{entries} entries in the ledgers; {shown} read; {kept} changes listed.",
            &[
                ("entries", &fmt_count(self.entries)),
                ("shown", &fmt_count(self.read)),
                ("kept", &fmt_count(kept as u64)),
            ],
        )
    }
}

/// What the window holds between frames: the ledgers, the two filters, and what the last walk said.
#[derive(Default)]
pub struct LedgerUi {
    pub open: bool,
    /// The ledgers of the campaign, in the order they were chosen. The walk puts them in round
    /// order by itself, so a folder picked newest first still reads oldest first.
    pub ledgers: Vec<PathBuf>,
    /// List only the changes to a field whose name holds this text. Empty lists every field.
    pub field: String,
    /// List only the records whose key holds this text.
    pub record: String,
    /// List only the changes whose records file path holds this text. Empty lists every file.
    pub file: String,
    /// List only the changes written through an entry point holding this text.
    pub origin: String,
    /// Exact record key of the history question in flight, and the file it was asked about.
    pub history_key: Option<String>,
    pub history_file: Option<PathBuf>,
    /// A walk in flight: the filters wait, and the task that owns it frees the window when it ends,
    /// because a run that was cancelled answers nothing about the ledgers it read.
    pub busy: bool,
    /// A question asked while a walk held the window: kept rather than dropped, because a folder
    /// gains a round, or a filter changes, mid-read, and the answer a person wants is the one to
    /// the question they are asking now, which the window starts as soon as the walk answers.
    pub pending: bool,
    pub task: Option<u64>,
    pub list: Option<Read>,
    /// What the last walk said about itself, kept on screen while the window is open.
    pub note: String,
}

impl VerilumeApp {
    /// Asks for a folder's ledgers and reads them. Split from the picker because the operating
    /// system answers that only to a frontmost window, so the walk is reached without it by
    /// [`VerilumeApp::open_ledger_browser`].
    pub(crate) fn browse_ledgers(&mut self) {
        let Some(files) = self.ledger_picker() else {
            return;
        };
        self.open_ledger_browser(files);
    }

    /// The one picker the window's doors share, with the one set of filters.
    fn ledger_picker(&self) -> Option<Vec<PathBuf>> {
        native_dialog::file()
            .set_title(tr("Choose the ledgers of the campaign"))
            .add_filter("JSON Lines", &["jsonl"])
            .add_filter("*", &["*"])
            .pick_files()
    }

    /// Opens the window on a campaign's ledgers and reads them. The filters are kept rather than
    /// cleared: the same folder is read again after each round lands, and the question about it is
    /// the one a person is chasing.
    pub(crate) fn open_ledger_browser(&mut self, ledgers: Vec<PathBuf>) {
        if ledgers.is_empty() {
            return;
        }
        let ui = &mut self.ledger;
        ui.open = true;
        ui.ledgers = ledgers;
        ui.field.clear();
        ui.record.clear();
        ui.file.clear();
        ui.origin.clear();
        ui.history_key = None;
        ui.history_file = None;
        ui.list = None;
        ui.pending = false;
        ui.note = String::new();
        self.ledger_run();
    }

    /// Lists the history of one record in one file: every round that touched it, oldest first,
    /// with the field, both values, origin and confirmation. The filters other than the file and
    /// key are cleared so the history is the whole of what happened to that record rather than a
    /// cut of an earlier question.
    pub(crate) fn ledger_history(&mut self, file: Option<&std::path::Path>, key: &str) {
        self.ledger.open = true;
        self.ledger.file = file.map(file_name).unwrap_or_default();
        self.ledger.record = key.to_string();
        self.ledger.field.clear();
        self.ledger.origin.clear();
        self.ledger.history_key = Some(key.to_string());
        self.ledger.history_file = file.map(PathBuf::from);
        self.ledger_run();
    }

    /// Adds ledgers to the folder already read, which is what a campaign whose round just landed
    /// needs: the same question, asked of one more round. A ledger named twice is one round.
    fn add_ledgers(&mut self, more: Vec<PathBuf>) {
        let mut all = std::mem::take(&mut self.ledger.ledgers);
        for one in more {
            if !all.iter().any(|have| same_path(have, &one)) {
                all.push(one);
            }
        }
        self.ledger.ledgers = all;
        self.ledger_run();
    }

    /// Reads the ledgers on a worker with the status bar's Cancel, keeping at most [`CAP`] rows so
    /// the window holds a list of changes rather than the campaign. No progress bar: the walk is
    /// counted in entries, which a ledger does not say before it is read, and a bar that filled at
    /// the end would say less than the spinner beside the words the window already has.
    pub(crate) fn ledger_run(&mut self) {
        if self.ledger.busy {
            self.ledger.pending = true;
            return;
        }
        let ui = &self.ledger;
        if ui.ledgers.is_empty() {
            self.ledger_refused(tr("Choose the ledgers of the campaign first."));
            return;
        }
        let (ledgers, record) = (ui.ledgers.clone(), ui.record.trim().to_string());
        // A field's name is what the round spelled it, and a person looking for `answer` does not
        // know or care whether the corpus wrote `Answer`.
        let field = ui.field.trim().to_lowercase();
        let file = ui.file.trim().to_lowercase();
        let origin = ui.origin.trim().to_lowercase();
        let exact_key = ui.history_key.clone().filter(|k| *k == record);
        let exact_file = ui
            .history_file
            .clone()
            .filter(|p| file_name(p).to_lowercase() == file);
        self.ledger.busy = true;
        self.ledger.note = String::new();
        let label = tr("Reading the ledgers").to_string();
        let run = move |_progress: &Progress, cancel: &CancelToken| -> TaskOutcome {
            let watch = repair::Watch {
                progress: None,
                cancel: Some(cancel),
                ..Default::default()
            };
            let mut rows: Vec<Row> = Vec::new();
            let found = repair::for_each_entry(&ledgers, &watch, |e| {
                if let Some(want) = &exact_key {
                    if e.key != *want {
                        return true;
                    }
                } else if !record.is_empty() && !e.key.contains(&record) {
                    return true;
                }
                if let Some(want) = &exact_file {
                    if !e.file.as_deref().is_some_and(|p| same_path(p, want)) {
                        return true;
                    }
                } else if !file.is_empty() {
                    let named = e
                        .file
                        .as_ref()
                        .map(|f| f.to_string_lossy().to_lowercase().contains(&file))
                        .unwrap_or(false);
                    if !named {
                        return true;
                    }
                }
                if !origin.is_empty() {
                    let from = e
                        .origin
                        .as_deref()
                        .map(|o| o.to_lowercase().contains(&origin))
                        .unwrap_or(false);
                    if !from {
                        return true;
                    }
                }
                for c in &e.changes {
                    if !field.is_empty() && !c.field.to_lowercase().contains(&field) {
                        continue;
                    }
                    rows.push(Row {
                        round: e.round,
                        line: e.line,
                        key: e.key.clone(),
                        file: e.file.clone(),
                        field: c.field.clone(),
                        // The flags say a field was absent, the text cannot: a removal comes back
                        // as the sentinel the ledger writes, and showing those bytes as a value
                        // would tell a person the round left an exclamation mark where it left
                        // nothing at all.
                        before: if c.added {
                            None
                        } else {
                            c.before.as_deref().map(|v| clip(v, WIDTH))
                        },
                        after: if c.gone {
                            None
                        } else {
                            c.after.as_deref().map(|v| clip(v, WIDTH))
                        },
                        origin: e.origin.clone(),
                        actor: e.actor.clone(),
                        confirmed: e.confirmed,
                        superseded_by: c.superseded_by.clone(),
                    });
                    if rows.len() >= CAP {
                        break;
                    }
                }
                rows.len() < CAP
            });
            match found {
                Ok(got) => TaskOutcome::Ledger(Box::new(kept(rows, got))),
                // A cancelled walk hands back no counts, because it stopped inside the file that
                // holds them, so the window keeps the run it can stand behind rather than a part of
                // one.
                Err(_) if cancel.is_cancelled() => TaskOutcome::Cancelled,
                Err(e) => TaskOutcome::Ledger(Box::new(Read::refusal(e))),
            }
        };
        self.ledger.task = Some(self.spawn_task(label, run));
    }

    /// Says why a walk did not start, in the window beside the ledgers it was asked about and in
    /// the toast that a click elsewhere does not clear.
    fn ledger_refused(&mut self, words: &str) {
        self.ledger.note = words.to_string();
        self.error = Some(words.to_string());
    }

    pub(super) fn on_ledger_done(&mut self, read: Read) {
        self.ledger.busy = false;
        match &read.rows {
            Err(e) => {
                self.ledger.note = e.clone();
                self.error = Some(e.clone());
            }
            Ok(rows) => self.ledger.note = read.tally(rows.len()),
        }
        self.ledger.list = Some(read);
    }

    pub(super) fn ledger_window(&mut self, ctx: &egui::Context) {
        if !self.ledger.open {
            return;
        }
        let mut open = true;
        let mut again = false;
        let mut add = false;
        let mut goto: Option<(PathBuf, u64)> = None;
        let mut history: Option<(Option<PathBuf>, String)> = None;
        // The ledgers are the subject, so they are the title: a window named for what it is called
        // would have to be read together with the line inside it to know what it looked at.
        let title = trf(
            "Ledgers of the campaign: {n}",
            &[("n", &fmt_count(self.ledger.ledgers.len() as u64))],
        );
        let ui = &mut self.ledger;
        egui::Window::new(title)
            .open(&mut open)
            .default_size([760.0, 460.0])
            .resizable(true)
            .show(ctx, |w| {
                if w.button(tr("Add files…")).clicked() {
                    add = true;
                }
                // The key the rounds used is read off the ledgers rather than typed, because a
                // campaign that wrote its records by `id` is a campaign whose rows are found by
                // `id`.
                if let Some(keys) = ui.list.as_ref().filter(|l| !l.keys.is_empty()) {
                    w.horizontal(|w| {
                        w.label(tr("Key fields"));
                        w.label(keys.keys.join(","));
                    });
                }
                // One records file is worth naming; several are named by the rows themselves,
                // because one ledger can speak for a whole folder of files.
                if let Some(one) = ui.list.as_ref().filter(|l| l.files.len() == 1) {
                    if let Some(file) = one.files.first() {
                        w.label(trf("Records file: {file}", &[("file", &file_name(file))]));
                    }
                }
                w.separator();
                // Typed, so the question is asked again when the word is finished rather than on
                // every keystroke, which is the difference between reading a folder and re-reading
                // it.
                w.horizontal(|w| {
                    w.label(tr("Field"));
                    let typed = w
                        .add(
                            egui::TextEdit::singleline(&mut ui.field)
                                .desired_width(180.0)
                                .hint_text("answer"),
                        )
                        .lost_focus();
                    if typed && w.input(|i| i.key_pressed(egui::Key::Enter)) {
                        again = true;
                    }
                });
                w.horizontal(|w| {
                    w.label(tr("Records"));
                    let typed = w
                        .add(
                            egui::TextEdit::singleline(&mut ui.record)
                                .desired_width(180.0)
                                .hint_text("{\"id\":7}"),
                        )
                        .lost_focus();
                    if typed && w.input(|i| i.key_pressed(egui::Key::Enter)) {
                        again = true;
                    }
                });
                w.horizontal(|w| {
                    w.label(tr("File"));
                    let typed = w
                        .add(
                            egui::TextEdit::singleline(&mut ui.file)
                                .desired_width(180.0)
                                .hint_text("records.jsonl"),
                        )
                        .lost_focus();
                    if typed && w.input(|i| i.key_pressed(egui::Key::Enter)) {
                        again = true;
                    }
                });
                w.horizontal(|w| {
                    w.label(tr("Origin"));
                    let typed = w
                        .add(
                            egui::TextEdit::singleline(&mut ui.origin)
                                .desired_width(180.0)
                                .hint_text("command line"),
                        )
                        .lost_focus();
                    if typed && w.input(|i| i.key_pressed(egui::Key::Enter)) {
                        again = true;
                    }
                });
                w.separator();
                if ui.busy {
                    w.spinner();
                    w.label(tr("Reading the ledgers"));
                    return;
                }
                if !ui.note.is_empty() {
                    w.label(ui.note.clone());
                }
                let Some(list) = ui.list.as_ref() else {
                    w.label(tr("Nothing to list."));
                    return;
                };
                let Ok(rows) = list.rows.as_ref() else {
                    // The refusal's words are the line above, which is where a person reads them
                    // with the ledgers they are about.
                    return;
                };
                // A file column is only worth its width when one ledger speaks for several files.
                let many = list.files.len() > 1;
                if rows.is_empty() {
                    w.label(tr("Nothing to list."));
                } else {
                    // The columns are named once, so a hundred rows scan without a word in front of
                    // every value. The line number is the button: it is the place the file is
                    // wanted, and it needs no label of its own.
                    egui::Grid::new("ledger-rows")
                        .num_columns(if many { 12 } else { 11 })
                        .striped(true)
                        .spacing([10.0, 2.0])
                        .show(w, |g| {
                            g.label(tr("Round"));
                            g.label(tr("Line"));
                            g.label(tr("Records"));
                            g.label(tr("Field"));
                            g.label(tr("Before"));
                            g.label(tr("After"));
                            g.label(tr("Origin"));
                            g.label(tr("Actor"));
                            g.label(tr("Confirmed"));
                            g.label(tr("Superseded"));
                            g.label(tr("History"));
                            if many {
                                g.label(tr("File"));
                            }
                            let only = (list.files.len() == 1).then(|| list.files[0].clone());
                            for r in rows {
                                g.label(r.round.to_string());
                                if g.button(r.line.to_string()).clicked() {
                                    if let Some(f) = r.file.clone().or(only.clone()) {
                                        goto = Some((f, r.line));
                                    }
                                }
                                g.label(clip(&r.key, 20));
                                g.label(r.field.clone());
                                g.label(value(&r.before));
                                g.label(value(&r.after));
                                g.label(clip(&dash(&r.origin), 20));
                                g.label(clip(&dash(&r.actor), 20));
                                g.label(confirmation(r.confirmed));
                                g.label(clip(&superseded(&r.superseded_by), 24));
                                if g.button(tr("History")).clicked() {
                                    history =
                                        Some((r.file.clone().or(only.clone()), r.key.clone()));
                                }
                                if many {
                                    let named = r
                                        .file
                                        .as_ref()
                                        .or(only.as_ref())
                                        .map(|p| clip(&file_name(p), 18))
                                        .unwrap_or_default();
                                    g.label(named);
                                }
                            }
                        });
                }
                if list.part() {
                    w.label(trf(
                        "And {n} more.",
                        &[("n", &fmt_count(list.entries.saturating_sub(list.read)))],
                    ));
                }
                if list.capped {
                    w.label(format!(
                        "The list stops at {CAP} changes; the ledgers may hold more."
                    ));
                }
                if !list.refused.is_empty() {
                    w.separator();
                    w.label(tr("These lines of the file were refused:"));
                    for line in list.refused.iter().take(NAMED) {
                        w.label(clip(line, 90));
                    }
                    if list.refused.len() > NAMED {
                        w.label(trf(
                            "And {n} more.",
                            &[("n", &fmt_count((list.refused.len() - NAMED) as u64))],
                        ));
                    }
                }
            });
        ui.open = open;
        if again {
            self.ledger_run();
        }
        if let Some((file, key)) = history {
            self.ledger_history(file.as_deref(), &key);
        }
        if add {
            if let Some(more) = self.ledger_picker() {
                self.add_ledgers(more);
            }
        }
        // The question a walk was holding is asked of the walk that followed it, with the words now
        // in the boxes rather than the ones typed before. A window closed on this frame is not left
        // open by a run nobody is waiting for.
        if self.ledger.pending && !self.ledger.busy && open {
            self.ledger.pending = false;
            self.ledger_run();
        }
        if let Some((file, line)) = goto {
            self.open_path_at(file, Some(line));
        }
    }
}

/// The rows and the counts of the walk that read them, in the shape the window shows.
fn kept(rows: Vec<Row>, got: EntryWalk) -> Read {
    Read {
        rows: Ok(rows),
        entries: got.entries,
        read: got.shown,
        keys: got.key,
        files: got.files,
        refused: got.refused,
        capped: got.stopped,
    }
}

/// A value as the row shows it, with the dash that says the field was not there at all.
fn value(v: &Option<String>) -> String {
    v.clone().unwrap_or_else(|| "—".into())
}

fn dash(v: &Option<String>) -> String {
    v.clone().unwrap_or_else(|| "—".into())
}

fn confirmation(v: Option<bool>) -> String {
    match v {
        Some(true) => tr("Confirmed").to_string(),
        Some(false) => tr("Unconfirmed").to_string(),
        None => "—".into(),
    }
}

/// The later round that replaced this field's value, named with its ledger line so it can be
/// looked up, or the dash that says this change still stands.
fn superseded(by: &Option<repair::LedgerSource>) -> String {
    match by {
        Some(s) => format!(
            "{} {} · {}:{}",
            tr("Round"),
            s.round,
            file_name(&s.ledger),
            s.line
        ),
        None => "—".into(),
    }
}
