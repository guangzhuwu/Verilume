//! Edit → Text → Sort by column…: the lines of the selection, or of the whole document, ordered by
//! one field of each line rather than by its first byte, which is what `sort -k`, EmEditor's column
//! sort and UltraEdit's sorting of a cut-and-paste block are for. The rule is the sorting engine's
//! own, so the preview the dialog shows, the edit it writes and the temporary runs a document too big
//! for memory goes through all answer with the same comparison.

use bigtext::extsort::{Key, SortSpec};

use super::i18n::tr;
use super::text_tools::Job;
use super::{form, BigTextApp};

/// Lines shown in the preview, which is enough to recognise a listing by.
const PREVIEW_LINES: usize = 12;
/// Bytes read for it, so that a document of long lines still gives the lines above.
const PREVIEW_BYTES: u64 = 64 * 1024;

/// The separators offered as buttons: the ones a machine writes between fields.
pub const SEPS: [char; 5] = [',', ';', '\t', '|', ' '];

/// What the buttons and the field stand for, so that a tab and a space are visible rather than two
/// blanks of different widths.
fn shown(sep: char) -> String {
    match sep {
        '\t' => "⇥".into(),
        ' ' => "␣".into(),
        c => c.to_string(),
    }
}

#[derive(Clone, Debug)]
pub struct SortColUi {
    pub open: bool,
    /// Which field of the line decides the order, counted from 1 the way `sort -k` counts it.
    pub field: usize,
    pub sep: char,
    /// The field that types a separator of somebody's own.
    pub typed: String,
    /// Ordered by the number the field starts with rather than by its text.
    pub numbers: bool,
    /// Every run of digits in the text compares as the number it is written with, so `v1.2.9`
    /// stands before `v1.2.10` the way a folder of versioned files is ordered.
    pub natural: bool,
    /// Lines repeating a value the run has already seen in the column drop out, which is the pass
    /// that wants one line per id rather than one line per whole record.
    pub unique: bool,
    /// Whether A and a are the same letter, which a mixed-case listing usually wants ignored.
    pub match_case: bool,
    pub reverse: bool,
    /// Whether the caret has been put in the column field yet.
    focus: bool,
}

impl Default for SortColUi {
    fn default() -> Self {
        Self {
            open: false,
            field: 1,
            sep: ',',
            typed: ",".into(),
            numbers: false,
            natural: false,
            unique: false,
            match_case: false,
            reverse: false,
            focus: true,
        }
    }
}

impl SortColUi {
    /// The rule the engine reads: a field of the line, with the whole line settling what the field
    /// cannot.
    pub fn spec(&self) -> SortSpec {
        SortSpec {
            reverse: self.reverse,
            numeric: self.numbers,
            natural: self.natural,
            ignore_case: !self.match_case,
            mode: if self.unique {
                bigtext::extsort::SortMode::Unique
            } else {
                bigtext::extsort::SortMode::Sort
            },
            key: Some(Key {
                field: self.field.max(1),
                sep: self.sep,
            }),
            ..Default::default()
        }
    }
}

/// The lines `text` has, up to what the preview can show.
fn head(text: &str) -> Vec<&str> {
    text.lines().take(PREVIEW_LINES).collect()
}

impl BigTextApp {
    pub(crate) fn open_sort_column(&mut self) {
        let ui = &mut self.sort_col;
        ui.open = true;
        ui.focus = true;
        ui.typed = shown(ui.sep);
    }

    /// What the person is sorting: the selection, or the whole document with nothing in it.
    fn sort_range(&self) -> Option<std::ops::Range<u64>> {
        let d = self.docs.get(self.active)?;
        let (s, e) = d.selection();
        Some(if s == e {
            d.min_caret()..d.buf.len()
        } else {
            s..e
        })
    }

    /// The lines before and after, of the first bytes of what is being sorted, so that the order the
    /// dialog will write is the order on the screen when Apply is pressed.
    pub(crate) fn sort_preview(&self) -> Vec<(String, String)> {
        let Some(range) = self.sort_range() else {
            return Vec::new();
        };
        let Some(d) = self.docs.get(self.active) else {
            return Vec::new();
        };
        let Some(bytes) = d
            .buf
            .read(range.start..(range.start + PREVIEW_BYTES).min(range.end))
        else {
            return Vec::new();
        };
        // Cut at a whole line so that the last one shown is not half of a record.
        let text = d.buf.codec.decode_lossy(&bytes);
        let cut = text
            .rfind('\n')
            .filter(|i| *i + 1 < text.len())
            .map(|i| i + 1);
        let text = match cut {
            Some(i) => text[..i].to_string(),
            None => text,
        };
        let spec = self.sort_col.spec();
        let sorted = bigtext::textops::sort_lines_by(&text, &spec);
        let (before, after) = (head(&text), head(&sorted));
        (0..before.len().max(after.len()))
            .map(|i| {
                (
                    before.get(i).copied().unwrap_or("").to_string(),
                    after.get(i).copied().unwrap_or("").to_string(),
                )
            })
            .collect()
    }

    pub(super) fn sort_column_window(&mut self, ctx: &egui::Context) {
        if !self.sort_col.open {
            return;
        }
        let editable = self.docs.get(self.active).is_some_and(|d| d.editable());
        let selected = self
            .docs
            .get(self.active)
            .is_some_and(|d| d.has_selection());
        let rows = self.sort_preview();
        let mut open = true;
        let mut go = false;
        form::dialog(tr("Sort by column"), ctx)
            .open(&mut open)
            .collapsible(false)
            .resizable(false)
            .default_width(520.0)
            .show(ctx, |ui| {
                form::roomy(ui);
                ui.label(tr("The lines are ordered by the field at this position in each line, counted from 1. A line the field cannot be found in comes last, and lines with the same field are settled by the whole line."));
                ui.add_space(4.0);
                egui::Grid::new("sort-column")
                    .spacing(form::GRID_SPACING)
                    .show(ui, |ui| {
                        ui.label(tr("Column"));
                        let n = ui.add(
                            egui::DragValue::new(&mut self.sort_col.field)
                                .range(1..=999)
                                .speed(1),
                        );
                        if self.sort_col.focus {
                            n.request_focus();
                            self.sort_col.focus = false;
                        }
                        ui.end_row();
                        ui.label(tr("Separator"));
                        ui.horizontal(|ui| {
                            for s in SEPS {
                                if ui
                                    .selectable_label(self.sort_col.sep == s, shown(s))
                                    .clicked()
                                {
                                    self.sort_col.sep = s;
                                    self.sort_col.typed = shown(s);
                                }
                            }
                            ui.add(
                                egui::TextEdit::singleline(&mut self.sort_col.typed)
                                    .char_limit(2)
                                    .desired_width(48.0)
                                    .hint_text("␣"),
                            );
                        });
                        ui.end_row();
                    });
                // What is typed rather than clicked is the separator the sort uses; the field shows
                // the tab and the space as marks, so it only answers for itself when it says
                // something else.
                if self.sort_col.typed != shown(self.sort_col.sep) {
                    if let Some(c) = self.sort_col.typed.chars().next() {
                        self.sort_col.sep = c;
                        self.sort_col.typed = shown(c);
                    }
                }
                ui.add_space(2.0);
                ui.checkbox(&mut self.sort_col.numbers, tr("Numbers in the column"));
                ui.checkbox(
                    &mut self.sort_col.natural,
                    tr("Smart order, 1.2.9 before 1.2.10"),
                );
                ui.checkbox(&mut self.sort_col.unique, tr("Drop lines repeating the column's value"));
                ui.checkbox(&mut self.sort_col.match_case, tr("Match case"));
                ui.checkbox(&mut self.sort_col.reverse, tr("Reverse the order"));
                ui.separator();
                if rows.is_empty() {
                    ui.weak(tr("Nothing to sort."));
                } else {
                    let scope = if selected {
                        tr("Selection")
                    } else {
                        tr("Whole document")
                    };
                    ui.horizontal(|ui| {
                        ui.weak(tr("Preview"));
                        ui.weak(scope);
                    });
                    egui::Grid::new("sort-column-preview")
                        .num_columns(2)
                        .striped(true)
                        .show(ui, |ui| {
                            for (b, a) in rows.iter() {
                                ui.label(egui::RichText::new(short(b)).monospace().weak());
                                ui.label(egui::RichText::new(short(a)).monospace().strong());
                                ui.end_row();
                            }
                        });
                }
                ui.separator();
                ui.horizontal(|ui| {
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if ui
                            .add_enabled(editable, egui::Button::new(tr("Sort by column")))
                            .on_disabled_hover_text(tr("The text cannot be written in this document."))
                            .clicked()
                        {
                            go = true;
                        }
                    });
                });
            });
        if go {
            self.sort_the_lines();
        } else if !open {
            self.sort_col.open = false;
        }
    }

    /// Sorts what the dialog shows, as one undo step, or asks first when the document is too big for
    /// memory and the lines will be ordered through temporary files instead.
    pub(crate) fn sort_the_lines(&mut self) {
        let Some(range) = self.sort_range() else {
            return;
        };
        let spec = self.sort_col.spec();
        self.sort_col.open = false;
        self.change_text(Job::Column(spec), range);
    }
}

/// A line of the preview, kept to the width of the dialog.
fn short(s: &str) -> String {
    let mut out: String = s.chars().take(64).collect();
    if out.chars().count() < s.chars().count() {
        out.push('…');
    }
    out.replace('\t', " ")
}
