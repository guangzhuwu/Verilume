//! Replace in this column… (a column header's menu): the matches of a pattern in one column's
//! values become the replacement text while every other column keeps its text, previewed on the
//! rows on screen and then written into every record (one undo step up to 64 MB, a rewrite of the
//! file above).

use egui::RichText;
use verilume::csv::Rewrite;
use verilume::encoding::Codec;
use verilume::replace::{replace_bytes, Template};
use verilume::search::{Matcher, Query};

use super::i18n::{tr, trf};
use super::VerilumeApp;

/// Cell changes the preview lists.
pub(crate) const PREVIEW_CELLS: usize = 12;

/// A value shown in the preview, which is a column of text and may hold anything.
const SHOWN: usize = 60;

pub struct ColumnReplaceDialog {
    pub col: usize,
    /// The column's name, which the title and the report are named by.
    pub name: String,
    pub query: Query,
    pub with: String,
    /// The first record names the columns instead of being a row of them.
    pub header: bool,
    focus: bool,
    /// The matcher built for the query last typed, kept so that a frame of the open dialog asks
    /// the pattern nothing while it stands unchanged.
    built: Option<(Query, Result<Matcher, String>)>,
}

impl VerilumeApp {
    /// Opens the dialog for column `col`, asking the find bar's pattern first: what a user just
    /// searched for is usually what they mean to change.
    pub(crate) fn open_replace_in_column(&mut self, col: usize, name: &str) {
        let (header, mut query) = (
            self.docs
                .get(self.active)
                .is_some_and(|d| d.table_state.header),
            self.search.query.clone(),
        );
        query.dot_all = false;
        self.replace_col = Some(ColumnReplaceDialog {
            col,
            name: name.to_string(),
            query,
            with: String::new(),
            header,
            focus: true,
            built: None,
        });
    }

    pub(super) fn replace_col_window(&mut self, ctx: &egui::Context) {
        if self.replace_col.is_none() {
            return;
        }
        if let Some(dlg) = self.replace_col.as_mut() {
            if dlg.built.as_ref().map(|b| &b.0) != Some(&dlg.query) {
                let m = Matcher::new(&dlg.query, Codec::utf8());
                dlg.built = Some((dlg.query.clone(), m));
            }
        }
        // The rows are read before the dialog is borrowed again, and the replacement runs on them
        // here rather than in the frame, so that what is shown is what the rewrite will do.
        let (col, header) = self
            .replace_col
            .as_ref()
            .map(|d| (d.col, d.header))
            .unwrap_or_default();
        let rows = self.preview_rows(header);
        let (changed, error, ready) = match self.replace_col.as_ref() {
            Some(dlg) => {
                let error = dlg.built.as_ref().and_then(|b| b.1.as_ref().err()).cloned();
                let cells = dlg
                    .built
                    .as_ref()
                    .and_then(|b| b.1.as_ref().ok())
                    .map(|m| changed_cells(m, &dlg.with, dlg.query.regex, col, &rows))
                    .unwrap_or_default();
                let ready = !dlg.query.pattern.is_empty() && error.is_none();
                (cells, error, ready)
            }
            None => (Vec::new(), None, false),
        };
        let Some(dlg) = self.replace_col.as_mut() else {
            return;
        };
        let mut open = true;
        let mut go = false;
        egui::Window::new(trf("Replace in “{name}”", &[("name", &dlg.name)]))
            .open(&mut open)
            .collapsible(false)
            .resizable(true)
            .default_width(480.0)
            .show(ctx, |ui| {
                egui::Grid::new("col-replace").num_columns(2).show(ui, |ui| {
                    ui.label(tr("Find"));
                    let f = ui.add(
                        egui::TextEdit::singleline(&mut dlg.query.pattern)
                            .desired_width(320.0)
                            .font(egui::TextStyle::Monospace),
                    );
                    if dlg.focus {
                        f.request_focus();
                        dlg.focus = false;
                    }
                    ui.end_row();
                    ui.label(tr("Replace with"));
                    ui.add(
                        egui::TextEdit::singleline(&mut dlg.with)
                            .desired_width(320.0)
                            .font(egui::TextStyle::Monospace)
                            .hint_text("$1, ${name}, \\u, \\U..\\E"),
                    )
                    .on_hover_text(tr(
                        "\\u and \\l write the next character in the other case, \\U and \\L every character up to \\E.",
                    ));
                    ui.end_row();
                });
                ui.horizontal(|ui| {
                    ui.toggle_value(&mut dlg.query.case_sensitive, RichText::new("Aa").monospace())
                        .on_hover_text(tr("Case sensitive"));
                    ui.toggle_value(&mut dlg.query.whole_word, RichText::new("W").monospace())
                        .on_hover_text(tr(
                            "Whole word: an ASCII pattern is bounded by ASCII, so caf matches \
                             the start of café; a pattern with letters outside ASCII is bounded \
                             by whole words of that script.",
                        ));
                    ui.toggle_value(&mut dlg.query.regex, RichText::new(".*").monospace())
                        .on_hover_text(tr("Regular expression (linear time)"));
                    ui.checkbox(&mut dlg.header, tr("First row is header"));
                });
                ui.weak(tr("Only this column is searched, each value as the whole text it is: ^, $ and a whole word are the cell's own edges, $1 is its own group, and \\n and \\t are a line break and a tab."));
                ui.separator();
                if let Some(e) = &error {
                    ui.colored_label(ui.visuals().error_fg_color, e);
                } else if changed.is_empty() {
                    ui.weak(tr("No value on screen matches."));
                } else {
                    ui.label(tr("Preview (rows on screen):"));
                    egui::Grid::new("col-replace-preview")
                        .num_columns(3)
                        .striped(true)
                        .show(ui, |ui| {
                            for (before, after) in &changed {
                                ui.label(RichText::new(short(before)).monospace().weak());
                                ui.label(RichText::new("→").weak());
                                ui.label(RichText::new(short(after)).monospace().strong());
                                ui.end_row();
                            }
                        });
                }
                ui.separator();
                go = ui
                    .add_enabled(ready, egui::Button::new(tr("Replace All")))
                    .clicked();
            });
        if go {
            self.apply_replace_in_column();
        } else if !open || ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
            self.replace_col = None;
        }
    }

    /// Applies what the dialog holds, which is what its button does: one path for the click and for
    /// the self-test, so that the test cannot pass by way of a shortcut the UI does not offer.
    pub(crate) fn apply_replace_in_column(&mut self) {
        let Some(dlg) = self.replace_col.take() else {
            return;
        };
        self.ask_rewrite(Rewrite::ReplaceColumn {
            col: dlg.col,
            query: dlg.query,
            with: dlg.with,
            header: dlg.header,
        });
    }
}

/// The values of column `col` the replacement would change, as (before, after), out of the rows
/// given. A value that matches and comes back the same is not a change to show.
pub(crate) fn changed_cells(
    m: &Matcher,
    with: &str,
    regex: bool,
    col: usize,
    rows: &[Vec<String>],
) -> Vec<(String, String)> {
    let tpl = Template::new(with, regex);
    let mut out = Vec::new();
    for row in rows {
        let Some(v) = row.get(col) else { continue };
        let (new, n) = replace_bytes(m, &tpl, v.as_bytes());
        if n == 0 {
            continue;
        }
        let after = String::from_utf8_lossy(&new).into_owned();
        if after != *v {
            out.push((v.clone(), after));
            if out.len() >= PREVIEW_CELLS {
                break;
            }
        }
    }
    out
}

fn short(v: &str) -> String {
    let cut: String = v.chars().take(SHOWN).collect();
    if cut.chars().count() < v.chars().count() {
        format!("{cut}…")
    } else {
        cut
    }
}
