//! The lines a dialog shows before it writes. Two dialogs, and the ones after them, promise that
//! the text on the screen is the text the button changes; that promise is only kept while they read
//! the same lines and cut them the same way, so the reading, the cut and the drawing live here once
//! rather than in each dialog.

use super::document::Document;
use super::i18n::{tr, trf};

/// Lines shown in a preview, which is enough to recognise a listing by.
const LINES: usize = 12;
/// Bytes read for a preview, so that a document of long lines still gives the lines above.
const BYTES: u64 = 64 * 1024;
/// How much of a line a preview column holds: the dialog is not a horizontal scroller.
const COL_CHARS: usize = 64;

/// What a preview shows and how much of the change it leaves out.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Preview {
    pub rows: Vec<(String, String)>,
    /// More lines belong to the change than the preview shows.
    pub more: bool,
    /// At least one shown line is longer than the column and cut with an ellipsis.
    pub cut: bool,
}

/// The lines the dialog works on, before and after `make` has rewritten them, so that a table can
/// draw them side by side. Empty when the document has nothing to change or its first bytes are not
/// loaded yet, which a dialog reads as no button to press.
pub fn before_after(d: &Document, make: impl FnOnce(&str) -> String) -> Preview {
    let range = d.selection_or_all();
    let cap = (range.start + BYTES).min(range.end);
    let Some(bytes) = d.buf.read(range.start..cap) else {
        return Preview::default();
    };
    let read = d.buf.codec.decode_lossy(&bytes);
    let text = read.as_str();
    // Only the window's own end cuts a line in half. Where the selection stops in the middle of a
    // line, the button writes as far as that point too, so hiding the line would promise a smaller
    // change than the change is.
    let text = if cap < range.end {
        whole_lines(text)
    } else {
        text
    };
    let dressed = make(text);
    let mut preview = pair(text, &dressed);
    // The byte window stopped before the range's end: lines past it are part of the change.
    preview.more |= cap < range.end;
    preview
}

/// The front of `text` down to its last whole line, so that the last line shown is not half of a
/// record. A text with one line and no break after it is a record of its own, and stays whole.
fn whole_lines(text: &str) -> &str {
    match text.rfind('\n').filter(|i| *i + 1 < text.len()) {
        Some(i) => &text[..i + 1],
        None => text,
    }
}

/// The first [`LINES`] lines of each text, lined up from the top: a pass that adds lines, such as
/// an affix with a break in it, leaves the before column short, and a pass that drops them, such
/// as a sort that keeps the first of each value, leaves the after column short. Two texts that
/// simply differ, such as a selection and the register it would be swapped with, line up the same.
pub fn pair(before: &str, after: &str) -> Preview {
    let more = exceeds(before) || exceeds(after);
    let (before, after) = (head(before), head(after));
    let rows: Vec<(String, String)> = (0..before.len().max(after.len()))
        .map(|i| {
            (
                before.get(i).copied().unwrap_or("").to_string(),
                after.get(i).copied().unwrap_or("").to_string(),
            )
        })
        .collect();
    let cut = rows
        .iter()
        .any(|(b, a)| b.chars().count() > COL_CHARS || a.chars().count() > COL_CHARS);
    Preview { rows, more, cut }
}

/// The lines `text` has, up to what the preview can show.
fn head(text: &str) -> Vec<&str> {
    text.lines().take(LINES).collect()
}

/// Whether `text` has more lines than the preview shows.
fn exceeds(text: &str) -> bool {
    text.lines().nth(LINES).is_some()
}

/// A line of the preview, kept to the width of the dialog.
fn short(s: &str) -> String {
    let mut out: String = s.chars().take(COL_CHARS).collect();
    if out.chars().count() < s.chars().count() {
        out.push('…');
    }
    out.replace('\t', " ")
}

/// The preview itself: which lines the change covers, then the two columns of them, the old drawn
/// weak and the new strong, followed by what the preview leaves out. `preview` comes from
/// [`before_after`] and its rows are not empty.
pub fn columns(ui: &mut egui::Ui, id: &str, preview: &Preview, selected: bool) {
    let scope = if selected {
        tr("Selection")
    } else {
        tr("Whole document")
    };
    ui.horizontal(|ui| {
        ui.weak(tr("Preview"));
        ui.weak(scope);
    });
    egui::Grid::new(id)
        .num_columns(2)
        .striped(true)
        .show(ui, |ui| {
            for (b, a) in &preview.rows {
                ui.label(egui::RichText::new(short(b)).monospace().weak());
                ui.label(egui::RichText::new(short(a)).monospace().strong());
                ui.end_row();
            }
        });
    if preview.more {
        ui.weak(trf(
            "Only the first {n} lines are shown; the change is not limited to them.",
            &[("n", &LINES.to_string())],
        ));
    }
    if preview.cut {
        ui.weak(trf(
            "Lines longer than {n} characters are cut in this preview; the change keeps them whole.",
            &[("n", &COL_CHARS.to_string())],
        ));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_preview_never_shows_half_a_line() {
        // The byte window ends in the middle of the third line, which is the third of a record.
        assert_eq!(whole_lines("one\ntwo\nthr"), "one\ntwo\n");
        // A whole line at the end is a line of its own, and stays.
        assert_eq!(whole_lines("one\ntwo\n"), "one\ntwo\n");
        assert_eq!(whole_lines("one"), "one");
        assert_eq!(whole_lines(""), "");
        // A Windows line keeps its carriage return with it rather than leaving it as the last line
        // shown on its own, and the feed that ends it is the cut.
        assert_eq!(whole_lines("one\r\ntwo\r\n"), "one\r\ntwo\r\n");
        assert_eq!(whole_lines("one\r\ntw"), "one\r\n");
    }

    #[test]
    fn both_columns_survive_a_pass_that_changes_the_line_count() {
        // An affix with a break in it writes more lines than it was given, and the columns are the
        // two lists lined up from the top, so the new one runs past the old one rather than losing
        // its tail.
        let p = pair("a\nb\n", "a\nx\nb\ny\n");
        assert_eq!(p.rows.len(), 4);
        assert_eq!(p.rows[1], ("b".to_string(), "x".to_string()));
        assert_eq!(p.rows[3], (String::new(), "y".to_string()));
        // And a sort that drops repeats leaves the after column short instead.
        let p = pair("a\nb\nc\n", "a\n");
        assert_eq!(p.rows.len(), 3);
        assert_eq!(p.rows[2], ("c".to_string(), String::new()));
    }

    #[test]
    fn the_preview_stops_at_the_line_budget() {
        let many: String = (0..40).map(|i| format!("line {i}\n")).collect();
        let p = pair(&many, &many);
        assert_eq!(p.rows.len(), LINES);
        assert_eq!(p.rows[0].0, "line 0");
        assert_eq!(p.rows[LINES - 1].0, format!("line {}", LINES - 1));
        assert!(p.more, "a text past the budget says its tail is not shown");
        assert!(!p.cut, "short lines are shown whole");
        // Exactly the budget is the whole text, not a cut.
        let fit: String = (0..LINES).map(|i| format!("line {i}\n")).collect();
        assert!(!pair(&fit, &fit).more);
    }

    #[test]
    fn a_long_line_is_cut_once_and_says_so() {
        let long = "x".repeat(COL_CHARS + 5);
        let cut = short(&long);
        assert_eq!(cut, format!("{}…", "x".repeat(COL_CHARS)));
        // A line that fits is shown as it is, and a tab is a space wide rather than a caret.
        assert_eq!(short("abc"), "abc");
        assert_eq!(short("a\tb"), "a b");
        // The preview flags a column that was cut, on either side.
        assert!(pair(&long, "x").cut);
        assert!(pair("x", &long).cut);
        assert!(!pair("x", "y").cut);
    }

    #[test]
    fn a_line_is_cut_at_characters_not_bytes() {
        // The budget counts the glyphs a person reads, so a line of them exactly filling the column
        // keeps all of them, which a byte cut would not.
        let cjk = "记录".repeat(COL_CHARS / 2);
        assert_eq!(short(&cjk), cjk);
        assert_eq!(cjk.len(), COL_CHARS * 3);
        // One glyph more than the column and the mark is what says so, with no half character.
        let cut = short(&format!("{cjk}x"));
        assert_eq!(cut.chars().count(), COL_CHARS + 1);
        assert!(cut.ends_with('…'));
        assert_eq!(&cut[..cut.len() - '…'.len_utf8()], &cjk[..]);
    }
}
