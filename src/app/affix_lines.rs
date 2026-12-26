//! Edit → Text → Prefix and suffix…: the same text written at the start and the end of the lines
//! of the selection, or of a whole document, with the rhythm that says which lines get them. It is
//! EditPad Pro's Block ▸ Prefix/Suffix and the string UltraEdit inserts every nth line, and it is
//! what turns a column of words into quoted CSV fields, or a flat listing into an indented one,
//! without a regular expression. Like the column sort beside it, the dialog shows the lines as they
//! will come out before a byte of the document is touched.

use std::ops::Range;

use verilume::textops::AffixSpec;

use super::i18n::tr;
use super::preview;
use super::text_tools::Job;
use super::{form, VerilumeApp};

#[derive(Clone, Debug, Default)]
pub struct AffixUi {
    pub open: bool,
    /// Typed with the escapes in it, which [`AffixUi::spec`] turns into the characters themselves.
    pub before: String,
    pub after: String,
    /// The affixes fall on every `every`-th line, the first of them at line `start`.
    pub every: u32,
    pub start: u32,
    /// Whether the caret has been put in the prefix field yet.
    focus: bool,
}

impl AffixUi {
    /// The rule the pass reads. The count starts at the first line of what is being changed, so a
    /// listing whose first line is a header keeps it alone with `start` at 2.
    pub fn spec(&self) -> AffixSpec {
        AffixSpec {
            before: unescape(&self.before),
            after: unescape(&self.after),
            every: self.every.max(1),
            start: self.start.max(1),
        }
    }
}

/// A backslash followed by an n, an r or a t in a typed field becomes the character it names, which
/// is how a tab and a separator line are entered where a key press would only move the caret. A
/// backslash before anything else is kept as it is, so a path or a character class reads as typed.
fn unescape(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut chars = s.chars().peekable();
    while let Some(c) = chars.next() {
        if c != '\\' {
            out.push(c);
            continue;
        }
        match chars.peek() {
            Some('n') => out.push('\n'),
            Some('r') => out.push('\r'),
            Some('t') => out.push('\t'),
            _ => {
                out.push(c);
                continue;
            }
        }
        chars.next();
    }
    out
}

impl VerilumeApp {
    pub(crate) fn open_affix_lines(&mut self) {
        let ui = &mut self.affix;
        ui.open = true;
        ui.focus = true;
    }

    /// What the person is dressing: the selection, or the whole document with nothing in it.
    fn affix_range(&self) -> Option<Range<u64>> {
        let d = self.docs.get(self.active)?;
        Some(d.selection_or_all())
    }

    /// The lines before and after, of the first bytes of what is being changed, so the text the
    /// dialog will write is the text on the screen when its button is pressed.
    pub(crate) fn affix_preview(&self) -> preview::Preview {
        let Some(d) = self.docs.get(self.active) else {
            return preview::Preview::default();
        };
        let spec = self.affix.spec();
        preview::before_after(d, |text| verilume::textops::affix_lines(text, &spec))
    }

    pub(super) fn affix_lines_window(&mut self, ctx: &egui::Context) {
        if !self.affix.open {
            return;
        }
        let editable = self.docs.get(self.active).is_some_and(|d| d.editable());
        let selected = self
            .docs
            .get(self.active)
            .is_some_and(|d| d.has_selection());
        let rows = self.affix_preview();
        let mut open = true;
        let mut go = false;
        form::dialog(tr("Prefix and suffix"), ctx)
            .open(&mut open)
            .collapsible(false)
            .resizable(false)
            .default_width(560.0)
            .show(ctx, |ui| {
                form::roomy(ui);
                ui.label(tr("The affixes go on the lines of the selection."));
                ui.label(tr("With nothing selected, every line gets them."));
                ui.label(tr("A backslash before n or t writes a break or a tab."));
                ui.add_space(4.0);
                let marks: [(&str, &str); 2] = [(r"\t", tr("Tab")), (r"\n", tr("Line break"))];
                egui::Grid::new("affix-lines")
                    .spacing(form::GRID_SPACING)
                    .show(ui, |ui| {
                        for (row, first) in [("Prefix", true), ("Suffix", false)] {
                            ui.label(tr(row));
                            let slot = if first {
                                &mut self.affix.before
                            } else {
                                &mut self.affix.after
                            };
                            let edit = ui.add(
                                egui::TextEdit::singleline(slot)
                                    .desired_width(280.0)
                                    .hint_text(if first { "\"" } else { "\"," }),
                            );
                            if first && self.affix.focus {
                                edit.request_focus();
                                self.affix.focus = false;
                            }
                            for (mark, name) in marks {
                                if ui.button(tr(name)).clicked() {
                                    slot.push_str(mark);
                                }
                            }
                            ui.end_row();
                        }
                        ui.label(tr("Every"));
                        ui.add(
                            egui::DragValue::new(&mut self.affix.every)
                                .range(1..=9999)
                                .suffix(tr(" lines")),
                        );
                        ui.label(tr("Starting at line"));
                        ui.add(
                            egui::DragValue::new(&mut self.affix.start)
                                .range(1..=999_999)
                                .speed(1),
                        );
                        ui.end_row();
                    });
                ui.separator();
                if rows.rows.is_empty() {
                    ui.weak(tr("Nothing to change."));
                } else {
                    preview::columns(ui, "affix-lines-preview", &rows, selected);
                }
                ui.separator();
                ui.horizontal(|ui| {
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if ui
                            .add_enabled(editable, egui::Button::new(tr("Add prefix and suffix")))
                            .on_disabled_hover_text(tr(
                                "The text cannot be written in this document.",
                            ))
                            .clicked()
                        {
                            go = true;
                        }
                    });
                });
            });
        if go {
            self.add_affixes();
        } else if !open {
            self.affix.open = false;
        }
    }

    /// Writes the dialog's affixes as one undo step, or says so when there is more text than the
    /// operation can be given at a time.
    pub(crate) fn add_affixes(&mut self) {
        let Some(range) = self.affix_range() else {
            return;
        };
        let spec = self.affix.spec();
        self.affix.open = false;
        self.change_text(Job::Affix(spec), range);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn typed_escapes_become_the_characters_they_name() {
        assert_eq!(unescape(r"a\tb"), "a\tb");
        assert_eq!(unescape(r"x\ny"), "x\ny");
        assert_eq!(unescape(r"p\rq"), "p\rq");
        // Not an escape of ours, and not eaten: a path or a character class reads as it is typed.
        assert_eq!(unescape(r"c:\dir\file"), r"c:\dir\file");
        assert_eq!(unescape(r"[\d]+\."), r"[\d]+\.");
        assert_eq!(unescape("tail\\"), "tail\\");
        assert_eq!(unescape(""), "");
    }

    #[test]
    fn the_dialog_always_counts_from_the_first_line() {
        let ui = AffixUi {
            before: "\"".into(),
            after: "\",".into(),
            every: 0,
            start: 0,
            ..Default::default()
        };
        let spec = ui.spec();
        assert_eq!((spec.every, spec.start), (1, 1));
        assert_eq!(spec.before, "\"");
        assert_eq!(spec.after, "\",");
    }
}
