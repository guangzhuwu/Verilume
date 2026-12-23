//! File → Rename files…: one rule over the names chosen in the side bar, every name shown as it
//! would become before a single one of them is written to the folder.
//!
//! The rules live in [`verilume::rename`], which answers in types rather than words: what each file
//! would be called and, where the folder cannot hold that, which of its reasons applies. This window
//! shows that answer one row at a time — the name a file has, the name it would take, and the reason
//! a row stands out of the run — and then applies the rows that can stand in the order that makes the
//! names free. A tick beside a name takes that one file out of the run by hand, which is how a batch of
//! two thousand is corrected without throwing the batch away. Nothing is asked per file: the preview is
//! the question, and Apply is the answer. The folders are walked on a worker, so the list can lag
//! the rule by that walk; while it does, the window says so and Apply stays shut, because a lagging
//! list is the answer to a rule nobody holds any more.
//! `verilume-cli rename` is the same rule and the same plan with no window and no Apply button,
//! for the
//! batch a script names rather than a person selects.

use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::sync::mpsc::{channel, Receiver, Sender};

use egui::text::{LayoutJob, TextFormat};
use egui::{Color32, FontId, TextEdit};

use verilume::file::display_path;
use verilume::jobs::{self, Waker};
use verilume::rename::{self, Case, Count, Row, Spec, Why};

use super::file_ops::name_of;
use super::i18n::{tr, trf};
use super::{same_path, VerilumeApp};

/// Names the list shows. A folder can hold tens of thousands, and the window is for the top of that
/// pile; the run itself takes every row, listed here or not.
const SHOWN: usize = 400;

/// What the window holds: the rule as it is typed, the names it is read against, and the plan of the
/// two together.
pub struct RenameUi {
    pub open: bool,
    /// The rule. The counter is left out of it and held in the boxes below, because a field holding
    /// `1` while a person types `12` is a field that fights them.
    pub spec: Spec,
    pub numbering: bool,
    pub start: String,
    pub step: String,
    pub width: String,
    /// The names chosen when the window was opened: a plan is only ever about these, and these are
    /// the folders a worker walks. Shared rather than copied because asking for a walk hands the
    /// batch to the worker, and twenty thousand names are not something to clone on a frame.
    pub files: std::sync::Arc<[PathBuf]>,
    /// The answer to the rule as it stood when the folders were walked: what each name would be
    /// called, and the sequence a run takes them in. One asking makes both halves, so they are kept
    /// as one value — an order read apart from the rows it settled says nothing about which list it
    /// came from. `seen` says whether the answer is the rule as it stands now.
    pub plan: rename::Plan,
    /// The files left out of the run by hand, kept by the name they have rather than by the place in
    /// the list, because the list is read again whenever the rule is edited and a row would move under
    /// the tick. A file the run renames is not in here; a file the run leaves alone still is, so the
    /// tick stands where the person put it across every rule they try.
    pub skip: HashSet<PathBuf>,
    /// The names the last run wrote, in the order it wrote them, each with the name the file stood
    /// under before. This is what **File → Undo the last rename** goes back along, and it is kept
    /// across the window closing because the question "was that batch right?" arrives a minute after
    /// the batch does.
    pub last: Vec<(PathBuf, PathBuf)>,
    /// The rule the rows were made from, which is all that says whether the list has gone stale.
    pub(crate) seen: Option<Spec>,
    /// The list of names the rows were made from, by number rather than by copy: a folder read for
    /// one batch of names answers nothing once the window is pointed at another, however well its
    /// rule matches. Raised every time the names under the window change.
    batch: u64,
    /// The reading a worker is doing right now, by batch and rule. Held so that a rule typed a
    /// keystroke at a time over twenty thousand names asks the folder once, not once per key.
    asking: Option<(u64, Spec)>,
    /// The end a worker answers on, and the end the window reads the answer from. Rows and their
    /// order come back as one value, so a frame can never pair a list with the sequence of another.
    tx: Sender<Planned>,
    rx: Receiver<Planned>,
    /// The task a batch of names is on, with its id: a run of twenty thousand renames belongs on a
    /// worker, and while it is there the window neither replans against the folder — the names are
    /// on their way — nor lets a second batch start on top of it.
    pub(crate) busy: Option<u64>,
    pub(crate) task: Option<u64>,
    focus: bool,
}

impl Default for RenameUi {
    fn default() -> Self {
        let (tx, rx) = channel();
        RenameUi {
            open: false,
            spec: Spec::default(),
            numbering: false,
            start: String::new(),
            step: String::new(),
            width: String::new(),
            files: std::sync::Arc::from(Vec::new()),
            plan: rename::Plan::default(),
            skip: HashSet::new(),
            last: Vec::new(),
            seen: None,
            batch: 0,
            asking: None,
            tx,
            rx,
            busy: None,
            task: None,
            focus: false,
        }
    }
}

impl RenameUi {
    /// The rule as its boxes stand now.
    pub(crate) fn rule(&self) -> Spec {
        let mut s = self.spec.clone();
        s.count = self.numbering.then(|| Count {
            start: self.start.trim().parse().unwrap_or(1),
            step: self.step.trim().parse().unwrap_or(1),
            width: self.width.trim().parse().unwrap_or(0),
        });
        s
    }

    /// Whether the rows on the screen answer the rule as its boxes stand: false while a worker is
    /// out walking the folders, which is when they are the answer to the rule before it. Nothing to
    /// read is nothing to wait for, so an empty batch of names is answered by the list it shows.
    pub(crate) fn stale(&self) -> bool {
        !self.files.is_empty() && self.seen.as_ref() != Some(&self.rule())
    }

    /// The answers a worker has left since the frame before. One about another batch of names is
    /// dropped; one about a rule the person has typed over leaves the rows alone, because those are
    /// what they are reading while the folders are walked again. Either way the asking is over, so
    /// the newest rule is what gets asked next.
    fn answers(&mut self) {
        let rule = self.rule();
        while let Ok((batch, spec, plan)) = self.rx.try_recv() {
            if batch != self.batch {
                continue;
            }
            self.asking = None;
            if spec == rule {
                self.plan = plan;
                self.seen = Some(spec);
            }
        }
    }

    /// Keeps the list answering the rule in the boxes: the answers that landed are taken, and if
    /// none of them was for the rule as it stands, one reading of the folders goes out on a worker.
    /// At most one is in flight, and the list a person sees is allowed to lag by the walk of the
    /// folder — some fifty ms over twenty thousand names — because no frame of typing is made to
    /// pay it. The batch itself travels to the worker as the same list, for twenty thousand names
    /// cloned is a frame of its own. Apply stays shut over a lagging list, so a lag is something
    /// read, not something run.
    pub(crate) fn refresh(&mut self, waker: &Waker) {
        self.answers();
        if self.stale() && self.asking.is_none() {
            let (batch, spec, files) = (self.batch, self.rule(), self.files.clone());
            self.asking = Some((batch, spec.clone()));
            let (tx, waker) = (self.tx.clone(), waker.clone());
            jobs::spawn("rename-preview", move || {
                let plan = rename::settled_on_disk(&spec, &files);
                let _ = tx.send((batch, spec, plan));
                waker();
            });
        }
    }

    /// Says that the rows came from names the window no longer holds, so the folders are walked
    /// again. An answer about the old names is dropped by the batch it carries, not drawn over the
    /// new ones.
    pub(crate) fn list_changed(&mut self) {
        self.seen = None;
        self.batch += 1;
        self.asking = None;
    }

    /// Whether this file was ticked out of the run.
    pub(crate) fn left_out(&self, from: &Path) -> bool {
        self.skip.contains(from)
    }

    /// What a tick moving on a row means: the file stands out of the run, or joins it again.
    pub(crate) fn leave_out(&mut self, from: &Path, out: bool) {
        if out {
            self.skip.insert(from.to_path_buf());
        } else {
            self.skip.remove(from);
        }
    }

    /// The rows a run would carry out: every name the rule changes and the folder can take, in the
    /// order that makes each name free before it is claimed, minus the ones ticked out by hand. The
    /// order is the settled one: the plan looked at the whole list on purpose, so a name the batch
    /// refused because a rival of itself wanted it stays refused when that rival is left out,
    /// because the folder is asked what it holds now and the rival is still standing in it.
    pub(crate) fn todo(&self) -> Vec<usize> {
        self.plan
            .at
            .iter()
            .copied()
            .filter(|&i| !self.left_out(&self.plan.rows[i].from))
            .collect()
    }
}

/// What a batch of renames is: the name each file stood under and the name it took, in the order the
/// moves were carried out. A run and an undo of it are both a list of these.
type Moves = Vec<(PathBuf, PathBuf)>;

/// What the reading of a batch hands back to the window: the plan, with the batch of names and the
/// rule it was read from, so that an answer about names or a rule the person has moved on from is
/// recognisable as one instead of being drawn as the list.
type Planned = (u64, Spec, rename::Plan);

/// What a batch of names on a worker hands back: the names the folder took, the name it
/// refused, the tabs the run closed, and what the window remembered of the batch before it wrote.
pub(crate) struct Renaming {
    /// The names that went through, in the order the folder took them, which is what an undo goes
    /// back along and what the tree, the tabs and the plan are read against.
    pub(crate) applied: Moves,
    /// The name the folder refused, in the words the app has for it, and why.
    pub(crate) stopped: Option<String>,
    /// The tabs closed for the run, each by the name its file stood under then.
    pub(crate) tabs: Vec<PathBuf>,
    /// Whether this batch was a run of the plan or the undo of one, which is all the notice needs
    /// to tell the two apart.
    pub(crate) undo: bool,
    /// The ledger as it stood before the batch went out. An undo takes the part it put back off the
    /// front of it; a run leaves the old one behind and keeps what it wrote.
    pub(crate) before: Moves,
}

impl VerilumeApp {
    /// Opens the window over `files`: the side bar's choice, or the one file it was opened on.
    pub(crate) fn open_rename_all(&mut self, files: Vec<PathBuf>) {
        if files.is_empty() {
            self.error =
                Some(tr("Choose the files to rename in the folder list, then ask again.").into());
            return;
        }
        self.ren.files = std::sync::Arc::from(files);
        self.ren.open = true;
        self.ren.focus = true;
        // A new batch is a new question; the ticks of the last one are about other files.
        self.ren.skip.clear();
        // The list speaks of the names it was made from, and these are new ones.
        self.ren.list_changed();
    }

    pub(super) fn rename_all_window(&mut self, ctx: &egui::Context) {
        if !self.ren.open {
            return;
        }
        let mut open = true;
        let mut apply = false;
        let font = FontId::monospace(self.settings.font_size.min(14.0));
        // The folder the batch sits in, said once in the title rather than on every row.
        let base = common_folder(&self.ren.files);
        let title = match base.as_deref() {
            Some(d) => format!("{} — {}", tr("Rename files"), display_path(d)),
            None => tr("Rename files").into(),
        };
        egui::Window::new(title)
            .id(egui::Id::new("rename-all-window"))
            .open(&mut open)
            .default_size([840.0, 560.0])
            .show(ctx, |ui| {
                // Two rows of the same shape, laid out by hand: a `Grid` decides its column widths
                // from what the cells asked for, and a `TextEdit` asks for what the cell gave it, so
                // the pair settles on nothing. A fixed label slot keeps the columns straight instead.
                let label = |ui: &mut egui::Ui, text: &'static str| {
                    ui.add_sized([110.0, 18.0], egui::Label::new(tr(text)));
                };
                ui.horizontal(|ui| {
                    label(ui, "Take out");
                    let r = ui.add(
                        TextEdit::singleline(&mut self.ren.spec.find)
                            .desired_width(240.0)
                            .hint_text(tr("text, or a pattern")),
                    );
                    if self.ren.focus {
                        r.request_focus();
                        self.ren.focus = false;
                    }
                    label(ui, "Put in");
                    ui.add(
                        TextEdit::singleline(&mut self.ren.spec.with)
                            .desired_width(240.0)
                            .hint_text("$1  {n}"),
                    )
                    .on_hover_text(tr(
                        "With a pattern, $1 to $99 write the groups of the match and $$ writes a dollar sign. {n} writes the number.",
                    ));
                });
                ui.horizontal(|ui| {
                    label(ui, "Before");
                    ui.add(
                        TextEdit::singleline(&mut self.ren.spec.prefix)
                            .desired_width(240.0)
                            .hint_text(tr("text to start the name with")),
                    );
                    label(ui, "After");
                    ui.add(
                        TextEdit::singleline(&mut self.ren.spec.suffix)
                            .desired_width(240.0)
                            .hint_text(tr("text before the extension")),
                    );
                });
                ui.horizontal(|ui| {
                    ui.checkbox(&mut self.ren.spec.regex, tr("Pattern"))
                        .on_hover_text(tr(
                            "Read what to take out as a regular expression instead of as the text itself.",
                        ));
                    ui.checkbox(&mut self.ren.spec.whole, tr("Whole name"))
                        .on_hover_text(tr(
                            "Change what follows the last dot too. By default the kind of the file is left as it is written.",
                        ));
                    ui.checkbox(&mut self.ren.numbering, tr("Number them"))
                        .on_hover_text(tr(
                            "Count the files. {n} in a rule writes the number; with nothing else to write it into, it goes after the name.",
                        ));
                    ui.label(tr("from"));
                    ui.add(
                        TextEdit::singleline(&mut self.ren.start)
                            .desired_width(46.0)
                            .hint_text("1"),
                    );
                    ui.label(tr("by"));
                    ui.add(
                        TextEdit::singleline(&mut self.ren.step)
                            .desired_width(46.0)
                            .hint_text("1"),
                    );
                    ui.label(tr("digits"));
                    ui.add(
                        TextEdit::singleline(&mut self.ren.width)
                            .desired_width(46.0)
                            .hint_text("0"),
                    )
                    .on_hover_text(tr("Shorter numbers are filled with zeros to this many digits: 3 writes 007."));
                    ui.label(tr("Letters"));
                    egui::ComboBox::from_id_salt("rename-case")
                        .selected_text(case_name(self.ren.spec.case))
                        .show_ui(ui, |ui| {
                            for c in Case::ALL {
                                ui.selectable_value(&mut self.ren.spec.case, c, case_name(c));
                            }
                        });
                });
                ui.add_space(4.0);
                self.rename_refresh();
                // A batch on a worker holds the folder, the tabs and the ledger, so the window
                // offers no second run of a plan whose names are on their way, and a tick moved
                // during the run is left alone: the batch was already read off the rows.
                let busy = self.ren.busy.is_some();
                let at = self.ren.todo();
                // The rows are a worker's answer, so they lag the rule by the walk of the folder.
                // Apply answers the preview, not the boxes, so it waits with the rows rather than
                // writing a batch whose names have been typed over.
                let stale = self.ren.stale();
                ui.horizontal(|ui| {
                    let can = !busy && !stale && !at.is_empty();
                    if ui
                        .add_enabled(can, egui::Button::new(tr("Apply")))
                        .on_hover_text(tr(
                            "Write these names to the folder. Files already open follow their new names.",
                        ))
                        .clicked()
                    {
                        apply = true;
                    }
                    if stale {
                        ui.spinner();
                        ui.label(tr("Reading the list…"));
                    }
                    let said = self.rename_said(&self.ren.plan.rows, &at);
                    if stale {
                        ui.weak(said);
                    } else {
                        ui.strong(said);
                    }
                });
                ui.separator();
                self.rename_tips(ui, &at, stale);
                // One line per name in a `show_rows` list: twenty thousand names used to draw four
                // hundred of them every frame, which is a frame the folder does not owe.
                let row_h = ui.ctx().fonts_mut(|f| f.row_height(&font)) + 6.0;
                egui::ScrollArea::vertical()
                    .auto_shrink([false, false])
                    .show_rows(ui, row_h, self.ren.plan.rows.len().min(SHOWN), |ui, range| {
                        let moved = self.rename_rows(
                            ui,
                            &self.ren.plan.rows,
                            range,
                            &font,
                            base.as_deref(),
                        );
                        for (from, in_run) in moved {
                            if !busy {
                                self.ren.leave_out(&from, !in_run);
                            }
                        }
                    });
                let more = self.ren.plan.rows.len().saturating_sub(SHOWN);
                if more > 0 {
                    ui.weak(trf(
                        "{n} more names are not listed here, but the run takes them all the same.",
                        &[("n", &more.to_string())],
                    ));
                }
            });
        if apply {
            self.apply_rename_all();
        }
        if !open || ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
            self.ren.open = false;
        }
    }

    /// Keeps the plan on the screen answering the rule in the boxes, on a worker rather than on the
    /// frame. The folders of the batch are read once each to say what they hold, which is why a row
    /// can be refused for a name the batch does not move away — and why a rule typed over twenty
    /// thousand names asks for a quarter less than a look at each of them did. That asking is now
    /// some fifty ms of a worker's time and none of a frame's: the rows lag the rule by the walk,
    /// the window says so, and Apply waits with it. The plan is kept rather than returned, for a
    /// list of two thousand names is not something to copy on every frame the window is drawn.
    fn rename_refresh(&mut self) {
        // A batch on a worker is a folder whose names are on their way: asking it what it holds
        // would draw a plan out of half the names arriving. `list_changed` answers the run by
        // making the list read again from the folder as it stands once the worker is done.
        if self.ren.busy.is_some() {
            return;
        }
        let waker = self.waker.clone();
        self.ren.refresh(&waker);
    }

    /// What the run would do, in one line: how many names change and how many cannot, how many a hand
    /// took out of it, and the count of files when nothing changes at all.
    pub(crate) fn rename_said(&self, rows: &[Row], at: &[usize]) -> String {
        let all = rows.len();
        let n = at.len();
        // One row, one answer: a hand left it out, the run cannot do it, or the rule has it. A file
        // that is left out has no reason to show, so the tick is said before the refusal.
        let mut hand = 0;
        let mut refused = 0;
        for r in rows {
            if self.ren.left_out(&r.from) {
                hand += 1;
            } else if r.why.is_some() {
                refused += 1;
            }
        }
        if n == 0 {
            if refused > 0 {
                let mut said =
                    tr("No name here can be written. The reasons are on the rows.").to_string();
                if hand > 0 {
                    said.push_str(&trf(
                        " {n} are left out by hand.",
                        &[("n", &hand.to_string())],
                    ));
                }
                return said;
            }
            if hand > 0 {
                return trf(
                    "Nothing will be written: {n} are left out by hand.",
                    &[("n", &hand.to_string())],
                );
            }
            return trf(
                "Nothing changes: these {n} names already answer the rule.",
                &[("n", &all.to_string())],
            );
        }
        let left = all - n - refused - hand;
        let mut said = trf(
            "{n} of {all} names change.",
            &[("n", &n.to_string()), ("all", &all.to_string())],
        );
        if refused > 0 {
            said.push_str(&trf(" {n} cannot be done.", &[("n", &refused.to_string())]));
        }
        if hand > 0 {
            said.push_str(&trf(
                " {n} are left out by hand.",
                &[("n", &hand.to_string())],
            ));
        }
        if left > 0 {
            said.push_str(&trf(
                " {n} keep the name they have.",
                &[("n", &left.to_string())],
            ));
        }
        said
    }

    /// What stands over the list: the read the list is waiting for, the run it has nothing for, and
    /// the way one file is left out of it by hand. Said above the list rather than at the top of it
    /// because the list itself is drawn a screenful at a time.
    fn rename_tips(&self, ui: &mut egui::Ui, at: &[usize], stale: bool) {
        if self.ren.plan.rows.is_empty() {
            // The first answer about a batch of names is what fills the list, so an empty one while
            // the worker is still walking the folders is the read, not a folder with nothing in it.
            if stale {
                ui.spinner();
                ui.label(tr("Reading the list…"));
            } else {
                ui.weak(tr(
                    "No name to work on: choose the files in the folder list first.",
                ));
            }
            return;
        }
        if at.is_empty() && !stale {
            ui.weak(tr("Nothing to apply."));
        }
        ui.weak(tr("Take the tick off a name to leave that file as it is."));
    }

    /// The names in view, one to a line: the tick that takes a file out of the run, the name it
    /// holds, the name the rule would give it, and the reason a row stands out. A row too wide for
    /// the window is cut and said whole in its tip, for a wrapped line has no height the scroll bar
    /// can count on.
    ///
    /// Returns the rows whose tick moved and what the tick now says, which the window answers once
    /// the list is drawn: the rows are read while the list stands, and the ticks belong to the app.
    fn rename_rows(
        &self,
        ui: &mut egui::Ui,
        rows: &[Row],
        range: std::ops::Range<usize>,
        font: &FontId,
        base: Option<&Path>,
    ) -> Vec<(PathBuf, bool)> {
        let mut moved = Vec::new();
        ui.spacing_mut().item_spacing.y = 0.0;
        for i in range {
            let r = &rows[i];
            // The row keeps the name the rule would give it even while its file is ticked out, so a
            // file can be put back into the run from what the list shows rather than from memory.
            let out = self.ren.left_out(&r.from);
            let said = row_said(r);
            ui.horizontal(|ui| {
                let mut in_run = !out;
                if ui
                    .checkbox(&mut in_run, "")
                    .on_hover_text(tr("Rename this file with the rest of them."))
                    .changed()
                {
                    moved.push((r.from.clone(), in_run));
                }
                let job = row_job(r, font, ui.visuals(), base, !in_run);
                ui.add(egui::Label::new(job).truncate()).on_hover_text(said);
            });
        }
        moved
    }

    /// Puts the plan on a worker, in the order the engine says the names come free. A name the
    /// system refuses stops the run where it stands: what is done stays done, what is not
    /// keeps its name, and every tab comes back where its file actually is.
    pub(crate) fn apply_rename_all(&mut self) {
        // A batch is the preview, and a preview the worker has not answered yet is the one from the
        // rule before, which is not a batch to write. The button says so; this is the same gate, so
        // that no other way of asking runs a list nobody looked at.
        if self.ren.busy.is_some() || self.ren.stale() {
            return;
        }
        let at = self.ren.todo();
        if at.is_empty() {
            return;
        }
        let moves = planned(&self.ren.plan.rows, &at);
        self.start_moves(moves, false, Vec::new());
    }

    /// Puts the names of the last batch back. The batch comes back whole or not at all: every name
    /// the run wrote has to be where the run left it and every name it took has to be free, because
    /// a file that moved on its own meanwhile, or a name something else claimed, is not a thing
    /// to rename over — the refusal says which file and stops before the folder is touched. The
    /// precheck reads in 77 ms over 20,000 names, so it stays here; the writes it authorises are
    /// 1,097 ms and go on a worker. The moves then go in the reverse order, so a file inside a
    /// folder the batch renamed comes back before the folder does.
    pub(crate) fn undo_rename_all(&mut self) {
        if self.ren.busy.is_some() {
            return;
        }
        let last = std::mem::take(&mut self.ren.last);
        if last.is_empty() {
            self.error = Some(
                tr("No batch of renames has been written since the last one came back.").into(),
            );
            return;
        }
        for (from, to) in &last {
            if std::fs::symlink_metadata(to).is_err() {
                self.error = Some(trf(
                    "{name} is not where the batch left it, so nothing was put back.",
                    &[("name", &display_path(to))],
                ));
                self.ren.last = last;
                return;
            }
            if std::fs::symlink_metadata(from).is_ok() {
                self.error = Some(trf(
                    "{name} is standing where the batch took it from, so nothing was put back.",
                    &[("name", &display_path(from))],
                ));
                self.ren.last = last;
                return;
            }
        }
        let moves: Moves = last
            .iter()
            .rev()
            .map(|(from, to)| (to.clone(), from.clone()))
            .collect();
        let before = last.clone();
        if self.start_moves(moves, true, before).is_none() {
            self.ren.last = last;
        }
    }

    /// Puts a batch of names on a worker, which is what a run and an undo both are: twenty
    /// thousand renames measured 1,097 ms, and a frame is given 16. The tabs of every name
    /// the batch reaches go first — a tab whose file moves is a tab showing text from a place it
    /// left — and come back at the place the move leaves them, which the frame answering the
    /// worker does. `None` means the run never started, with the reason already said.
    ///
    /// The worker never winds a batch back, and a stop between two names leaves the names before it
    /// written: taking them back would be a second chance to lose one, so the notice says how
    /// far the run got and the ledger keeps that much to undo.
    fn start_moves(&mut self, moves: Moves, undo: bool, before: Moves) -> Option<()> {
        // The batch read by name once, so that the gathering asks each open document about
        // the names that reach it rather than walking the batch per name.
        let batch = rename::Carried::new(&moves);
        let tabs = match self.tabs_under_moves(&batch) {
            Ok(v) => v,
            Err(e) => {
                self.error = Some(e);
                return None;
            }
        };
        for (id, _) in &tabs {
            self.close_tab(*id, true);
        }
        let tabs: Vec<PathBuf> = tabs.into_iter().map(|(_, p)| p).collect();
        let label = tr(if undo {
            "Undo the last rename"
        } else {
            "Rename files"
        })
        .to_string();
        let id = self.spawn_task(label, move |progress, cancel| {
            // Whether the batch ended because the folder refused a name or because Cancel was
            // pressed makes no difference to what follows: the names that went through are the
            // ones the tree, the tabs and the ledger have to answer for.
            let (applied, stopped) = match verilume::fsops::rename_all(&moves, progress, cancel) {
                Ok(d) => (d.pairs, None),
                Err(f) => {
                    let e = super::friendly_io(&f.cause, &f.item);
                    (f.done.pairs, Some(e))
                }
            };
            super::tasks::TaskOutcome::Renamed(Box::new(Renaming {
                applied,
                stopped,
                tabs,
                undo,
                before,
            }))
        });
        self.ren.busy = Some(id);
        self.ren.task = Some(id);
        Some(())
    }

    /// What a finished batch leaves in the window: the folder view and the closed tabs follow the
    /// names that went through, the ledger is read at the place the run left it, and the list
    /// of rows is stale until the folder is asked again. A run stopped by the Cancel button is said
    /// by the count it reached, which is the sentence a finished run says too; no new words are
    /// needed for a stop the person asked for themselves.
    pub(crate) fn on_renamed(&mut self, r: Renaming) {
        self.ren.busy = None;
        self.ren.task = None;
        let applied = r.applied;
        let done = rename::Carried::new(&applied);
        self.move_expanded(&done);
        for p in &r.tabs {
            let where_now = done.follow(p);
            self.open_path(where_now);
        }
        let mut dirs: Vec<PathBuf> = Vec::new();
        for (_, to) in &applied {
            if let Some(d) = to.parent() {
                if !dirs.iter().any(|x| same_path(x, d)) {
                    dirs.push(d.to_path_buf());
                }
            }
        }
        for d in &dirs {
            self.reread(d);
        }
        let n = applied.len();
        self.resync_after(&applied);
        if r.undo {
            // The names that came back are off the ledger; the ones the folder refused to take,
            // or that the stop never reached, are still there, so a second try after the person
            // clears the way has the same batch to work from.
            let rest = r.before.len().saturating_sub(n);
            self.ren.last = r.before.into_iter().take(rest).collect();
        } else {
            // What the run wrote is what an undo has to go back along, up to where it stopped.
            self.ren.last = applied;
        }
        match r.stopped {
            Some(e) => {
                self.error = Some(trf(
                    if r.undo {
                        "{n} names went back, then the folder said no: {error}"
                    } else {
                        "{n} names were written, then the folder said no: {error}"
                    },
                    &[("n", &n.to_string()), ("error", &e)],
                ));
            }
            // A run the person stopped between two names says the same count as one that finished:
            // the bar was on the screen while they watched it fill, and the number is what they
            // asked for — how many names the folder took.
            None => {
                self.notify(
                    trf(
                        if r.undo {
                            "The {n} names went back."
                        } else {
                            "Renamed {n} files."
                        },
                        &[("n", &n.to_string())],
                    ),
                    None,
                );
            }
        }
        self.persist_state();
    }

    /// The window speaks of the names the folder holds now, so everything it remembers of the batch is
    /// read at the place the moves left it: the files the plan was made from, the ticks standing on
    /// them, and the fact that the list is stale. A tick in particular stands on a file rather than on
    /// a place in the list — without this, a file left out on purpose is renamed by the next run
    /// because its parent folder is not where the tick was put.
    fn resync_after(&mut self, applied: &[(PathBuf, PathBuf)]) {
        let applied = rename::Carried::new(applied);
        self.ren.files = self.ren.files.iter().map(|p| applied.follow(p)).collect();
        self.ren.skip = self.ren.skip.iter().map(|p| applied.follow(p)).collect();
        self.ren.list_changed();
    }
}

/// The moves a plan asks for, each name read at the place the earlier moves of the same batch leave it:
/// a folder this run renames carries its contents along, so a row inside it stands somewhere else by
/// the time its own turn comes. Nothing is written here — the list is the plan as the folder will hold
/// it, path by path, which is also what the tabs have to be gathered against.
fn planned(rows: &[Row], at: &[usize]) -> Moves {
    let mut batch = rename::Carried::default();
    for &i in at {
        let from = batch.follow(&rows[i].from);
        let to = from
            .parent()
            .map(|d| d.join(&rows[i].to))
            .unwrap_or_else(|| PathBuf::from(&rows[i].to));
        batch.add(&from, &to);
    }
    batch.moves().to_vec()
}

/// Where the batch sits: the folder all the names are under, which may be the folder of one of them
/// or a higher one. Said once in the title, so a row need only name its folder when it stands in
/// another place than the rest.
fn common_folder(files: &[PathBuf]) -> Option<PathBuf> {
    let mut out = files.first()?.parent()?.to_path_buf();
    for p in files.iter().skip(1) {
        let d = p.parent()?;
        while !d.starts_with(&out) {
            if !out.pop() {
                return None;
            }
        }
    }
    Some(out)
}

/// The letters of a name, as the box calls them.
fn case_name(c: Case) -> &'static str {
    match c {
        Case::Keep => tr("as written"),
        Case::Lower => tr("lower"),
        Case::Upper => tr("UPPER"),
        Case::Title => tr("Each Word"),
    }
}

/// Why a row stands out of the run. The pattern's own complaint is the library's text, kept as
/// written because it quotes the rule rather than the folder.
fn why_text(w: &Why) -> String {
    match w {
        Why::Empty => tr("The rule leaves no name to call the file by.").into(),
        Why::Illegal => tr("That is not a name a folder can hold.").into(),
        Why::Pattern(e) => trf("The pattern cannot be read: {e}", &[("e", e)]),
        Why::Clashes => tr("Another file of this batch wants the same name.").into(),
        Why::Exists => tr("The folder holds that name for something else.").into(),
        Why::Cycle => {
            tr("Two files want each other's place, and no order of renames gets there.").into()
        }
    }
}

/// The whole of a row in plain words, for the tip of a line the window is too narrow to show. The
/// list cuts a row at its width, so this is the only place a long name says both of its names.
fn row_said(r: &Row) -> String {
    let mut said = display_path(&r.from);
    said.push_str("  →  ");
    said.push_str(&r.to);
    if let Some(w) = &r.why {
        said.push_str("  ");
        said.push_str(&why_text(w));
    }
    said
}

/// One row: the name it has, the name it would take, and the reason it may not. A row that changes
/// nothing is weak, because a list of two thousand names is read for the ones that move. A row taken
/// out of the run by hand is weak too, so the names that stand come first.
fn row_job(
    r: &Row,
    font: &FontId,
    v: &egui::Visuals,
    base: Option<&Path>,
    skipped: bool,
) -> LayoutJob {
    let mut job = LayoutJob::default();
    let fmt = |color: Color32| TextFormat {
        font_id: font.clone(),
        color: if skipped { v.weak_text_color() } else { color },
        ..Default::default()
    };
    // The folder the whole batch sits in is said by the window, so a row names its folder only when
    // it stands somewhere else — which is the one thing a person cannot tell from the name alone.
    let here = r.from.parent();
    let folder = if here == base {
        String::new()
    } else {
        here.map(display_path)
            .filter(|d| !d.is_empty())
            .map(|d| format!("{d}/"))
            .unwrap_or_default()
    };
    job.append(&folder, 0.0, fmt(v.weak_text_color()));
    job.append(&name_of(&r.from), 0.0, fmt(v.text_color()));
    match &r.why {
        Some(w) => {
            job.append("  ", 0.0, fmt(v.weak_text_color()));
            job.append(
                why_text(w).as_str(),
                0.0,
                fmt(Color32::from_rgb(205, 49, 49)),
            );
        }
        None if r.same() => {
            job.append("  =  ", 0.0, fmt(v.weak_text_color()));
            job.append(tr("unchanged"), 0.0, fmt(v.weak_text_color()));
        }
        None => {
            job.append("  →  ", 0.0, fmt(v.weak_text_color()));
            job.append(&r.to, 0.0, fmt(v.strong_text_color()));
        }
    }
    if skipped {
        job.append("  ", 0.0, fmt(v.weak_text_color()));
        job.append(tr("left out"), 0.0, fmt(v.weak_text_color()));
    }
    job
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use super::*;

    fn row(from: &str, to: &str) -> Row {
        Row {
            from: PathBuf::from(from),
            to: to.into(),
            why: None,
        }
    }

    /// The list a rebuilt rule leaves behind: the rows with the order that goes with them, stamped
    /// with the rule they were read from, which is the whole of what a frame then has to answer.
    fn replan(ui: &mut RenameUi, rows: Vec<Row>) {
        let at = rename::order(&rows);
        ui.plan = rename::Plan { rows, at };
        ui.seen = Some(ui.rule());
    }

    fn plan() -> RenameUi {
        let mut ui = RenameUi::default();
        replan(
            &mut ui,
            vec![
                row("a.txt", "x.txt"),
                row("b.txt", "y.txt"),
                row("c.txt", "z.txt"),
            ],
        );
        ui
    }

    /// A tick takes one file out of the run and leaves the order of the rest of them alone.
    #[test]
    fn a_file_left_out_by_hand_stays_where_it_is() {
        let mut ui = plan();
        assert_eq!(ui.todo(), vec![0, 1, 2]);
        assert!(!ui.left_out(Path::new("b.txt")));
        ui.leave_out(Path::new("b.txt"), true);
        assert!(ui.left_out(Path::new("b.txt")));
        assert_eq!(ui.todo(), vec![0, 2]);
        // The tick goes back the way it came, and the run is the run it was before.
        ui.leave_out(Path::new("b.txt"), false);
        assert_eq!(ui.todo(), vec![0, 1, 2]);
        assert!(!ui.left_out(Path::new("b.txt")));
    }

    /// The list is made again whenever the rule is edited, so a tick is held by the file's name and
    /// not by its place: the same file under a new rule is still the file it was ticked out of.
    #[test]
    fn a_tick_follows_the_file_into_the_next_rule() {
        let mut ui = plan();
        ui.skip.insert(PathBuf::from("c.txt"));
        replan(&mut ui, vec![row("c.txt", "q.txt"), row("a.txt", "w.txt")]);
        assert_eq!(ui.todo(), vec![1]);
        // A rule that leaves the ticked file under its own name has nothing there to take out of the
        // run, and the tick that still stands on it costs the batch nothing.
        replan(&mut ui, vec![row("c.txt", "c.txt"), row("a.txt", "w.txt")]);
        assert_eq!(ui.todo(), vec![1]);
    }

    /// The reading of a folder is a worker's job: the frame that notices the rule moved asks once,
    /// holds the list it has until the answer comes, and keeps at most one walk in flight so that a
    /// rule typed a keystroke at a time over twenty thousand names costs the folder one walk.
    #[test]
    fn a_list_is_read_on_a_worker_and_lands_as_an_answer() {
        let dir = temp_dir("worker");
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).expect("fixture folder");
        let names = ["one.txt", "two.txt"];
        for n in names {
            std::fs::write(dir.join(n), b"x").expect("fixture file");
        }
        let files: std::sync::Arc<[PathBuf]> = names.iter().map(|n| dir.join(n)).collect();
        let mut ui = RenameUi {
            files,
            ..Default::default()
        };
        ui.spec.suffix = "-x".into();
        let waker = jobs::noop_waker();
        ui.refresh(&waker);
        assert!(ui.stale(), "the frame that asks has no rows of its own");
        let asked = ui.asking.clone();
        assert!(asked.is_some(), "the walk is on a worker, not on the frame");
        for _ in 0..400 {
            if ui.stale() {
                ui.refresh(&waker);
                if ui.stale() {
                    assert_eq!(ui.asking, asked, "a walk on its way is not asked for twice");
                    std::thread::sleep(Duration::from_millis(5));
                }
            } else {
                break;
            }
        }
        assert!(!ui.stale(), "the worker never answered");
        let got: Vec<String> = ui.plan.rows.iter().map(|r| r.to.clone()).collect();
        assert_eq!(got, ["one-x.txt", "two-x.txt"]);
        assert_eq!(
            ui.todo(),
            vec![0, 1],
            "the order arrives with the rows it was settled with"
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// An answer to the rule a person has typed over is not drawn — the rows on the screen are the
    /// ones being read — but the walk it came from is over, so the newest rule is asked next.
    #[test]
    fn an_answer_to_an_older_rule_leaves_the_list_alone() {
        let mut ui = RenameUi {
            files: std::sync::Arc::from(vec![PathBuf::from("nowhere").join("a.txt")]),
            ..Default::default()
        };
        // A plan the window holds from a rule before, with the order that was settled with it.
        replan(&mut ui, vec![row("a.txt", "a-x.txt")]);
        let shown = ui.plan.rows.first().map(|r| r.to.clone());
        ui.spec.suffix = "-old".into();
        let old = ui.rule();
        ui.spec.suffix = String::new();
        let now = ui.rule();
        assert_ne!(old, now, "the rule was typed over while the walk was on");
        ui.asking = Some((ui.batch, old.clone()));
        let rows = vec![row("a.txt", "a-old.txt")];
        let at = rename::order(&rows);
        ui.tx
            .send((ui.batch, old, rename::Plan { rows, at }))
            .unwrap();
        ui.answers();
        let still = ui.plan.rows.first().map(|r| r.to.clone());
        assert_eq!(still, shown, "the list of a rule nobody holds is not drawn");
        assert!(ui.asking.is_none(), "and the walk it came from has ended");
    }

    /// New names under the window are a new question, and the batch number is what makes an answer
    /// the old question's worker is still bringing back recognisable as one.
    #[test]
    fn a_new_batch_of_names_outdates_the_answer_on_its_way() {
        let mut ui = plan();
        ui.files = std::sync::Arc::from(vec![PathBuf::from("nowhere").join("a.txt")]);
        let (before, tx) = (ui.batch, ui.tx.clone());
        assert!(!ui.stale(), "the rows answer the rule as it stands");
        ui.list_changed();
        assert!(
            ui.stale(),
            "and the list is stale until the new names are walked"
        );
        assert!(ui.batch > before, "each batch of names is numbered apart");
        tx.send((before, ui.rule(), rename::Plan::default()))
            .unwrap();
        ui.answers();
        assert!(
            ui.stale(),
            "so an answer to the batch before is dropped, not drawn"
        );
    }

    /// A folder of the fixture's own, out of the way of any real file.
    fn temp_dir(what: &str) -> PathBuf {
        std::env::temp_dir().join(format!("verilume-rename-{what}-{}", std::process::id()))
    }
}
