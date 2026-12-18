//! File → Rename files…: one rule over the names chosen in the side bar, every name shown as it
//! would become before a single one of them is written to the folder.
//!
//! The rules live in [`bigtext::rename`], which answers in types rather than words: what each file
//! would be called and, where the folder cannot hold that, which of its reasons applies. This window
//! shows that answer one row at a time — the name a file has, the name it would take, and the reason
//! a row is left out — and then applies the rows that can stand in the order that makes the names
//! free. Nothing is asked per file: the preview is the question, and Apply is the answer.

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

    /// The rows a run would carry out, which is every name the rule changes and the folder can take,
    /// in the order that makes each name free before it is claimed.
    pub(crate) fn todo(&self) -> Vec<usize> {
        rename::order(&self.rows)
    }
}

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
                        self.rename_list(ui, &self.ren.rows, &font, base.as_deref());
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

    /// What the run would do, in one line: how many names change and how many cannot, with the
    /// count of files when nothing changes at all.
    fn rename_said(&self, rows: &[Row], at: &[usize]) -> String {
        let all = rows.len();
        let n = at.len();
        if n == 0 {
            return if rows.iter().all(|r| r.same()) {
                trf(
                    "Nothing changes: these {n} names already answer the rule.",
                    &[("n", &all.to_string())],
                )
            } else {
                tr("No name here can be written. The reasons are on the rows.").into()
            };
        }
        let refused = rows.iter().filter(|r| r.why.is_some()).count();
        let left = all - n - refused;
        let mut said = trf(
            "{n} of {all} names change.",
            &[("n", &n.to_string()), ("all", &all.to_string())],
        );
        if refused > 0 {
            said.push_str(&trf(" {n} cannot be done.", &[("n", &refused.to_string())]));
        }
        if left > 0 {
            said.push_str(&trf(
                " {n} keep the name they have.",
                &[("n", &left.to_string())],
            ));
        }
        said
    }

    /// The names, old and new on one line, with the reason a row stands out of the run.
    fn rename_list(&self, ui: &mut egui::Ui, rows: &[Row], font: &FontId, base: Option<&Path>) {
        if rows.is_empty() {
            ui.weak(tr(
                "No name to work on: choose the files in the folder list first.",
            ));
            return;
        }
        if self.ren.todo().is_empty() {
            ui.weak(tr("Nothing to apply."));
        }
        for r in rows.iter().take(SHOWN) {
            ui.add(egui::Label::new(row_job(r, font, ui.visuals(), base)));
        }
        if rows.len() > SHOWN {
            ui.weak(trf(
                "{n} more names are not listed here, but the run takes them all the same.",
                &[("n", &(rows.len() - SHOWN).to_string())],
            ));
        }
    }

    /// Writes the plan to the folder, in the order the engine says the names come free. A name the
    /// system refuses stops the run where it stands: what is done stays done, what is not keeps its
    /// name, and every tab comes back where its file actually is.
    pub(crate) fn apply_rename_all(&mut self) {
        let rows = self.ren.rows.clone();
        let at = self.ren.todo();
        if at.is_empty() {
            return;
        }
        // A file open in a tab would be read again from a place it no longer has, so the tabs of
        // everything the run touches go first and come back afterwards.
        let mut tabs: Vec<(u64, PathBuf)> = Vec::new();
        for i in &at {
            for (id, p) in match self.tabs_under(&rows[*i].from) {
                Ok(v) => v,
                Err(e) => {
                    self.error = Some(e);
                    return;
                }
            } {
                if !tabs.iter().any(|(_, q)| same_path(q, &p)) {
                    tabs.push((id, p));
                }
            }
        }
        for (id, _) in &tabs {
            self.close_tab(*id, true);
        }
        let mut applied: Vec<(PathBuf, PathBuf)> = Vec::new();
        let mut stopped: Option<String> = None;
        for &i in &at {
            // A folder this same run renamed carries its contents along, so the row's own place is
            // the one the earlier renames left, not the one the plan was read from.
            let from = follow(&rows[i].from, &applied);
            let to = from
                .parent()
                .map(|d| d.join(&rows[i].to))
                .unwrap_or_else(|| PathBuf::from(&rows[i].to));
            if let Err(e) = std::fs::rename(&from, &to) {
                stopped = Some(super::friendly_io(&e, &from));
                break;
            }
            applied.push((from, to));
        }
        self.move_expanded(&applied);
        for (_, p) in &tabs {
            let where_now = follow(p, &applied);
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
        // The names the run did not reach are the names the files have now, so the list is read
        // again from where the run left them rather than from where it started.
        self.ren.files = self.ren.files.iter().map(|p| follow(p, &applied)).collect();
        self.ren.seen = None;
        let n = applied.len();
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

/// Where `p` stands after a run of renames: each one that moved a folder moved what was in it too.
fn follow(p: &Path, applied: &[(PathBuf, PathBuf)]) -> PathBuf {
    let mut out = p.to_path_buf();
    for (from, to) in applied {
        if let Ok(rest) = out.strip_prefix(from) {
            out = to.join(rest);
        }
    }
    out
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
/// nothing is weak, because a list of two thousand names is read for the ones that move.
fn row_job(r: &Row, font: &FontId, v: &egui::Visuals, base: Option<&Path>) -> LayoutJob {
    let mut job = LayoutJob::default();
    let fmt = |color: Color32| TextFormat {
        font_id: font.clone(),
        color,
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
    job
}
