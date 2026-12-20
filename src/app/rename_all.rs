//! File → Rename files…: one rule over the names chosen in the side bar, every name shown as it
//! would become before a single one of them is written to the folder.
//!
//! The rules live in [`bigtext::rename`], which answers in types rather than words: what each file
//! would be called and, where the folder cannot hold that, which of its reasons applies. This window
//! shows that answer one row at a time — the name a file has, the name it would take, and the reason
//! a row stands out of the run — and then applies the rows that can stand in the order that makes the
//! names free. A tick beside a name takes that one file out of the run by hand, which is how a batch of
//! two thousand is corrected without throwing the batch away. Nothing is asked per file: the preview is
//! the question, and Apply is the answer.
//! `bigtext-cli rename` is the same rule and the same plan with no window and no Apply button, for the
//! batch a script names rather than a person selects.

use std::collections::HashSet;
use std::path::{Path, PathBuf};

use egui::text::{LayoutJob, TextFormat};
use egui::{Color32, FontId, TextEdit};

use bigtext::file::display_path;
use bigtext::rename::{self, Case, Count, Row, Spec, Why};

use super::file_ops::name_of;
use super::i18n::{tr, trf};
use super::{same_path, BigTextApp};

/// Names the list shows. A folder can hold tens of thousands, and the window is for the top of that
/// pile; the run itself takes every row, listed here or not.
const SHOWN: usize = 400;

/// What the window holds: the rule as it is typed, the names it is read against, and the plan of the
/// two together.
#[derive(Default)]
pub struct RenameUi {
    pub open: bool,
    /// The rule. The counter is left out of it and held in the boxes below, because a field holding
    /// `1` while a person types `12` is a field that fights them.
    pub spec: Spec,
    pub numbering: bool,
    pub start: String,
    pub step: String,
    pub width: String,
    /// The names chosen when the window was opened: a plan is only ever about these.
    pub files: Vec<PathBuf>,
    pub rows: Vec<Row>,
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
    focus: bool,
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

    /// The rows a run would carry out, which is every name the rule changes and the folder can take,
    /// in the order that makes each name free before it is claimed, minus the ones ticked out by hand.
    /// The order is read from the whole list on purpose: a name the batch refused because a rival of
    /// itself wanted it stays refused when that rival is left out, because the folder is asked what it
    /// holds now, and the rival is still standing in it.
    pub(crate) fn todo(&self) -> Vec<usize> {
        rename::order(&self.rows)
            .into_iter()
            .filter(|&i| !self.left_out(&self.rows[i].from))
            .collect()
    }
}

/// What a batch of renames is: the name each file stood under and the name it took, in the order the
/// moves were carried out. A run and an undo of it are both a list of these.
type Moves = Vec<(PathBuf, PathBuf)>;

impl BigTextApp {
    /// Opens the window over `files`: the side bar's choice, or the one file it was opened on.
    pub(crate) fn open_rename_all(&mut self, files: Vec<PathBuf>) {
        if files.is_empty() {
            self.error =
                Some(tr("Choose the files to rename in the folder list, then ask again.").into());
            return;
        }
        self.ren.files = files;
        self.ren.open = true;
        self.ren.focus = true;
        // A new batch is a new question; the ticks of the last one are about other files.
        self.ren.skip.clear();
        // The list speaks of the names it was made from, and these are new ones.
        self.ren.seen = None;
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
                let at = self.ren.todo();
                ui.horizontal(|ui| {
                    let can = !at.is_empty();
                    if ui
                        .add_enabled(can, egui::Button::new(tr("Apply")))
                        .on_hover_text(tr(
                            "Write these names to the folder. Files already open follow their new names.",
                        ))
                        .clicked()
                    {
                        apply = true;
                    }
                    ui.strong(self.rename_said(&self.ren.rows, &at));
                });
                ui.separator();
                egui::ScrollArea::vertical()
                    .auto_shrink([false, false])
                    .show(ui, |ui| {
                        let moved =
                            self.rename_list(ui, &self.ren.rows, &font, base.as_deref(), &at);
                        for (from, in_run) in moved {
                            self.ren.leave_out(&from, !in_run);
                        }
                    });
            });
        if apply {
            self.apply_rename_all();
        }
        if !open || ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
            self.ren.open = false;
        }
    }

    /// The plan for the rule as it now stands, rebuilt only when the rule or the names moved under
    /// it. The folder is asked what it holds, which is why a row can be refused for a name the batch
    /// does not move away. The rows are kept rather than returned: a list of two thousand names is
    /// not something to copy on every frame the window is drawn.
    fn rename_refresh(&mut self) {
        let rule = self.ren.rule();
        if self.ren.seen.as_ref() != Some(&rule) {
            let held = |p: &Path| p.exists();
            self.ren.rows = rename::plan(&rule, &self.ren.files, &held);
            self.ren.seen = Some(rule);
        }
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

    /// The names, old and new on one line, with the reason a row stands out of the run and the tick
    /// that takes a file out of it by hand. Returns the rows whose tick moved together with what the
    /// tick now says, which the window answers once the list is drawn: the rows are read while the list
    /// stands, and the ticks belong to the app.
    ///
    /// `at` is the run the window was asked for, read once for the frame: ordering the whole batch
    /// is the work behind it, and a batch of twenty thousand names is not something to order twice
    /// to draw one frame.
    fn rename_list(
        &self,
        ui: &mut egui::Ui,
        rows: &[Row],
        font: &FontId,
        base: Option<&Path>,
        at: &[usize],
    ) -> Vec<(PathBuf, bool)> {
        let mut moved = Vec::new();
        if rows.is_empty() {
            ui.weak(tr(
                "No name to work on: choose the files in the folder list first.",
            ));
            return moved;
        }
        if at.is_empty() {
            ui.weak(tr("Nothing to apply."));
        }
        ui.weak(tr("Take the tick off a name to leave that file as it is."));
        for r in rows.iter().take(SHOWN) {
            // The tick answers whether the file is in the run. The row under it keeps the name the
            // rule would have given it even while it is ticked out, so a file can be put back in from
            // what the list already shows rather than from memory.
            let mut in_run = !self.ren.left_out(&r.from);
            if ui
                .checkbox(&mut in_run, "")
                .on_hover_text(tr("Rename this file with the rest of them."))
                .changed()
            {
                moved.push((r.from.clone(), in_run));
            }
            ui.add(egui::Label::new(row_job(
                r,
                font,
                ui.visuals(),
                base,
                !in_run,
            )));
        }
        if rows.len() > SHOWN {
            ui.weak(trf(
                "{n} more names are not listed here, but the run takes them all the same.",
                &[("n", &(rows.len() - SHOWN).to_string())],
            ));
        }
        moved
    }

    /// Writes the plan to the folder, in the order the engine says the names come free. A name the
    /// system refuses stops the run where it stands: what is done stays done, what is not keeps its
    /// name, and every tab comes back where its file actually is.
    pub(crate) fn apply_rename_all(&mut self) {
        let at = self.ren.todo();
        if at.is_empty() {
            return;
        }
        let moves = planned(&self.ren.rows, &at);
        let Some((applied, stopped)) = self.write_moves(&moves) else {
            return;
        };
        // What the run wrote is what an undo has to go back along, and a run that stopped partway is
        // undoable up to where it stopped.
        let n = applied.len();
        self.resync_after(&applied);
        self.ren.last = applied;
        match stopped {
            Some(e) => {
                self.error = Some(trf(
                    "{n} names were written, then the folder said no: {error}",
                    &[("n", &n.to_string()), ("error", &e)],
                ));
            }
            None => {
                self.notify(trf("Renamed {n} files.", &[("n", &n.to_string())]), None);
            }
        }
    }

    /// Puts the names of the last batch back. The batch comes back whole or not at all: every name the
    /// run wrote has to be where the run left it and every name it took has to be free, because a file
    /// that moved on its own meanwhile, or a name something else claimed, is not a thing to rename over
    /// — the refusal says which file and stops before the folder is touched. The moves then go in the
    /// reverse order, so a file inside a folder the batch renamed comes back before the folder does.
    pub(crate) fn undo_rename_all(&mut self) {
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
        let Some((undone, stopped)) = self.write_moves(&moves) else {
            self.ren.last = last;
            return;
        };
        // The names that came back are off the list; the ones the folder refused to take are still
        // there, so a second try after the person clears the way has the same batch to work from.
        self.ren.last.truncate(last.len() - undone.len());
        self.resync_after(&undone);
        let n = undone.len();
        match stopped {
            Some(e) => {
                self.error = Some(trf(
                    "{n} names went back, then the folder said no: {error}",
                    &[("n", &n.to_string()), ("error", &e)],
                ));
            }
            None => {
                self.notify(
                    trf("The {n} names went back.", &[("n", &n.to_string())]),
                    None,
                );
            }
        }
    }

    /// Carries a list of moves, which a run and an undo both are: the tabs of every name they touch go
    /// first and come back at the place the move left them, the folder view follows, and the state is
    /// written. A name the system refuses stops the list where it stands — taking back what already
    /// went through would be a second chance to lose a name, so the run says how far it got instead.
    /// `None` means the work never started, with the reason already said.
    fn write_moves(&mut self, moves: &[(PathBuf, PathBuf)]) -> Option<(Moves, Option<String>)> {
        // The batch read by name once, so that the gathering below asks each open document, folder
        // and tab about the names that reach it rather than walking the batch per name.
        let batch = rename::Carried::new(moves);
        // A file open in a tab would be read again from a place it no longer has, so the tabs of
        // everything the moves touch go first and come back afterwards.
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
        let mut applied: Moves = Vec::with_capacity(moves.len());
        let mut stopped: Option<String> = None;
        for (from, to) in moves {
            if let Err(e) = std::fs::rename(from, to) {
                stopped = Some(super::friendly_io(&e, from));
                break;
            }
            applied.push((from.clone(), to.clone()));
        }
        // Only the names that went through: a run that stopped partway leaves the rest of the batch
        // standing where it stood, and the tree, the tabs and the plan follow what was written.
        let done = rename::Carried::new(&applied);
        self.move_expanded(&done);
        for (_, p) in &tabs {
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
        self.persist_state();
        Some((applied, stopped))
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
        self.ren.seen = None;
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
    use super::*;

    fn row(from: &str, to: &str) -> Row {
        Row {
            from: PathBuf::from(from),
            to: to.into(),
            why: None,
        }
    }

    fn plan() -> RenameUi {
        RenameUi {
            rows: vec![
                row("a.txt", "x.txt"),
                row("b.txt", "y.txt"),
                row("c.txt", "z.txt"),
            ],
            ..Default::default()
        }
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
        ui.rows = vec![row("c.txt", "q.txt"), row("a.txt", "w.txt")];
        assert_eq!(ui.todo(), vec![1]);
        // A rule that leaves the ticked file under its own name has nothing there to take out of the
        // run, and the tick that still stands on it costs the batch nothing.
        ui.rows = vec![row("c.txt", "c.txt"), row("a.txt", "w.txt")];
        assert_eq!(ui.todo(), vec![1]);
    }
}
