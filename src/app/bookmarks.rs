//! Edit → Bookmarks…: the bookmarked lines of the active document with their notes, to go to,
//! annotate and hand on as Markdown (the findings of an investigation, for a ticket or a report), and
//! the same marks as whole lines — copied, extracted to a document of their own, deleted, or the file
//! cut down to them — which is what the marks are put on a log for.

use std::path::Path;

use verilume::file;
use verilume::text::TextBuf;

use super::document::EditKind;
use super::filter_panel::fmt_count;
use super::i18n::{tr, trf};
use super::VerilumeApp;

/// A bookmarked line's text in the window is cut after this many characters.
const SHOWN_CHARS: usize = 160;

/// A line's text in the Markdown is cut after this many bytes.
const EXPORT_BYTES: u64 = 4096;

/// The width the note box keeps in the list.
const NOTE_W: f32 = 240.0;

/// What the list leaves for the line number and the remove button. The line's text is the only
/// column whose length varies, so it is given the rest: were it to size itself, the rows of a
/// list that draws only what is in view would move the note box as the reader scrolled.
const SIDE_W: f32 = 130.0;

#[derive(Default)]
pub struct BookmarksUi {
    pub open: bool,
    /// Give the note of this bookmark (a line start) the keyboard on the next frame.
    pub focus: Option<u64>,
    /// Keeps the row whose note is to be typed in view, the list drawing only the rows it has.
    view: super::keynav::RowReveal,
}

/// A bookmark in the Markdown: its line number, the line's text and the note.
pub struct Entry<'a> {
    pub line: (u64, bool),
    pub text: String,
    pub note: Option<&'a str>,
}

/// The line starting at `ls`, decoded, without its line break, cut after `max` bytes.
fn line_text(buf: &TextBuf, ls: u64, max: u64) -> String {
    let end = buf.len().min(ls + max);
    let b = buf.read(ls..end).map(|b| b.to_vec()).unwrap_or_default();
    let t = buf.codec.decode_lossy(&b);
    let line = t.split(['\n', '\r']).next().unwrap_or_default();
    if line.len() < t.len() || end == buf.len() {
        line.to_string()
    } else {
        format!("{line}…")
    }
}

/// `s` cut to `n` characters, with an ellipsis when it was longer.
fn cut(s: &str, n: usize) -> String {
    match s.char_indices().nth(n) {
        Some((i, _)) => format!("{}…", &s[..i]),
        None => s.to_string(),
    }
}

fn line_label(line: (u64, bool)) -> String {
    let n = fmt_count(line.0);
    if line.1 {
        n
    } else {
        format!("~{n}")
    }
}

/// The bookmarks as Markdown: a heading per bookmark with its line number and note, and the
/// line in a code block.
pub fn markdown(title: &str, path: Option<&Path>, entries: &[Entry]) -> String {
    let mut s = format!("# {}\n\n", trf("Bookmarks in {name}", &[("name", title)]));
    if let Some(p) = path {
        s.push_str(&format!("`{}`\n\n", file::display_path(p)));
    }
    for e in entries {
        let line = trf("Line {n}", &[("n", &line_label(e.line))]);
        match e.note.map(str::trim).filter(|n| !n.is_empty()) {
            // A note of several lines: the first is the heading, the rest a paragraph.
            Some(n) => {
                let mut it = n.lines();
                let first = it.next().unwrap_or_default();
                s.push_str(&format!("## {line}: {first}\n\n"));
                let rest: Vec<&str> = it.map(str::trim_end).collect();
                let rest = rest.join("\n");
                if !rest.trim().is_empty() {
                    s.push_str(rest.trim());
                    s.push_str("\n\n");
                }
            }
            None => s.push_str(&format!("## {line}\n\n")),
        }
        // A fence longer than any run of backticks in the line.
        let mut run = 0;
        let mut longest = 0;
        for c in e.text.chars() {
            run = if c == '`' { run + 1 } else { 0 };
            longest = longest.max(run);
        }
        let fence = "`".repeat((longest + 1).max(3));
        s.push_str(&format!("{fence}text\n{}\n{fence}\n\n", e.text));
    }
    s.truncate(s.trim_end().len());
    s.push('\n');
    s
}

impl VerilumeApp {
    /// The active document's bookmarks as Markdown (`None` without bookmarks).
    pub(crate) fn bookmarks_markdown(&self) -> Option<(String, String)> {
        let d = self.docs.get(self.active)?;
        if d.bookmarks.is_empty() {
            return None;
        }
        let entries: Vec<Entry> = d
            .bookmarks
            .iter()
            .map(|&at| {
                let (n, exact) = d.buf.line_of(at);
                Entry {
                    line: (n + 1, exact),
                    text: line_text(&d.buf, at, EXPORT_BYTES),
                    note: d.bookmark_notes.get(&at).map(String::as_str),
                }
            })
            .collect();
        let path = d.unpacked_from.as_deref().or(d.path.as_deref());
        Some((d.title.clone(), markdown(&d.title, path, &entries)))
    }

    /// Edit → Note on this line: bookmarks the caret's line and shows its note, ready to type.
    pub(crate) fn note_on_line(&mut self) {
        let Some(d) = self.docs.get_mut(self.active) else {
            return;
        };
        let Some(ls) = d.caret_line_start() else {
            return;
        };
        let note = d.bookmark_notes.get(&ls).cloned().unwrap_or_default();
        d.set_bookmark_note(ls, &note);
        self.bookmarks.open = true;
        self.bookmarks.focus = Some(ls);
    }

    pub(crate) fn copy_bookmarks_markdown(&mut self) {
        let Some((_, md)) = self.bookmarks_markdown() else {
            return;
        };
        if let Some(ctx) = self.ctx_clone() {
            ctx.copy_text(md);
        }
        self.notify(tr("Bookmarks copied as Markdown.").into(), None);
    }

    pub(crate) fn save_bookmarks_markdown(&mut self) {
        let Some((title, md)) = self.bookmarks_markdown() else {
            return;
        };
        let stem = Path::new(&title)
            .file_stem()
            .map(|s| s.to_string_lossy().into_owned())
            .unwrap_or_else(|| "bookmarks".into());
        let mut dlg = super::native_dialog::file()
            .set_title(tr("Save bookmarks as Markdown"))
            .set_file_name(format!("{stem} bookmarks.md"))
            .add_filter("Markdown", &["md"]);
        if let Some(dir) = self
            .docs
            .get(self.active)
            .and_then(|d| d.unpacked_from.as_ref().or(d.path.as_ref()))
            .and_then(|p| p.parent())
        {
            dlg = dlg.set_directory(file::display_path(dir));
        }
        let Some(path) = dlg.save_file() else { return };
        match std::fs::write(&path, md) {
            Ok(()) => self.notify(
                trf(
                    "Bookmarks saved to {file}.",
                    &[("file", &path.display().to_string())],
                ),
                Some(path),
            ),
            Err(e) => self.notify(format!("{}: {e}", path.display()), None),
        }
    }

    pub(super) fn bookmarks_window(&mut self, ctx: &egui::Context) {
        if !self.bookmarks.open {
            return;
        }
        let doc = self.docs.get(self.active);
        let ui_state = &mut self.bookmarks;
        let mut open = true;
        let (mut goto, mut remove, mut set) = (None, None, None);
        let (mut copy, mut save, mut to_case) = (false, false, false);
        egui::Window::new(tr("Bookmarks"))
            .open(&mut open)
            .default_size([720.0, 420.0])
            .resizable(true)
            .collapsible(false)
            .show(ctx, |ui| {
                let Some(d) = doc else {
                    ui.weak(tr("Open a file first."));
                    return;
                };
                ui.horizontal(|ui| {
                    ui.strong(&d.title);
                    let any = !d.bookmarks.is_empty();
                    if ui
                        .add_enabled(any, egui::Button::new(tr("Copy as Markdown")))
                        .clicked()
                    {
                        copy = true;
                    }
                    if ui
                        .add_enabled(any, egui::Button::new(tr("Save as Markdown…")))
                        .clicked()
                    {
                        save = true;
                    }
                    let can = any && super::case_window::origin(d).is_some();
                    if ui
                        .add_enabled(can, egui::Button::new(tr("Add to case")))
                        .on_hover_text(tr("Puts the bookmarked lines with their notes into the investigation case (File → Investigation case)"))
                        .clicked()
                    {
                        to_case = true;
                    }
                });
                if d.bookmarks.is_empty() {
                    ui.weak(tr("No bookmarks yet. Ctrl+F2 bookmarks the caret's line, or every line the selection touches; Ctrl+Shift+F2 puts a note on it."));
                    return;
                }
                ui.weak(tr("A click on a line number goes there. The notes go along with the session and into the Markdown."));
                ui.separator();
                let focus = ui_state.focus.take();
                // Only the rows in view are drawn, so the height of a row and the width of the text
                // column, the one column whose length varies, are settled before the list is
                // walked: left to the rows to decide, the note box and the remove button would
                // move as the reader scrolled.
                let h = ui
                    .spacing()
                    .interact_size
                    .y
                    .max(ui.text_style_height(&egui::TextStyle::Body) + 4.0);
                let text_w = (ui.available_width()
                    - NOTE_W
                    - SIDE_W
                    - 4.0 * ui.spacing().item_spacing.x)
                    .max(80.0);
                let step = h + ui.spacing().item_spacing.y;
                let target = focus.and_then(|at| d.bookmarks.binary_search(&at).ok());
                let total = d.bookmarks.len();
                let mut list = egui::ScrollArea::vertical().auto_shrink([false, false]);
                if let Some(y) = ui_state.view.offset(target, step) {
                    list = list.vertical_scroll_offset(y);
                }
                let mut drawn = 0..0;
                let out = list.show_rows(ui, h, total, |ui, range| {
                    drawn = range.clone();
                    egui::Grid::new("bookmarks_list")
                        .striped(true)
                        .start_row(range.start)
                        .num_columns(4)
                        .show(ui, |ui| {
                            // Read as it is drawn: a mark costs a lookup of its line in the file,
                            // and the marks of a whole file are more than a frame can afford.
                            let notes = &d.bookmark_notes;
                            for &at in &d.bookmarks[range] {
                                let (ln, exact) = d.buf.line_of(at);
                                let line = (ln + 1, exact);
                                let text = cut(&line_text(&d.buf, at, 1024), SHOWN_CHARS);
                                if ui
                                    .link(line_label(line))
                                    .on_hover_text(tr("Go to this line"))
                                    .clicked()
                                {
                                    goto = Some(at);
                                }
                                let mut note = notes.get(&at).cloned().unwrap_or_default();
                                // Sized, as a grid cell would keep it as narrow as the
                                // column was.
                                let resp = ui.add_sized(
                                    [NOTE_W, h],
                                    egui::TextEdit::singleline(&mut note)
                                        .id_salt(("bookmark_note", d.id, at))
                                        .hint_text(tr("Add a note")),
                                );
                                if focus == Some(at) {
                                    resp.request_focus();
                                    resp.scroll_to_me(Some(egui::Align::Center));
                                }
                                if resp.changed() {
                                    set = Some((at, note));
                                }
                                ui.add_sized(
                                    [text_w, h],
                                    egui::Label::new(
                                        egui::RichText::new(&text).monospace().weak(),
                                    )
                                    .truncate(),
                                );
                                if ui
                                    .small_button("×")
                                    .on_hover_text(tr("Remove this bookmark"))
                                    .clicked()
                                {
                                    remove = Some(at);
                                }
                                ui.end_row();
                            }
                        });
                });
                ui_state.view.seen(drawn, out.inner_rect.height());
            });
        if let Some(d) = self.docs.get_mut(self.active) {
            if let Some((at, note)) = set {
                d.set_bookmark_note(at, &note);
            }
            if let Some(at) = remove {
                if let Ok(i) = d.bookmarks.binary_search(&at) {
                    d.bookmarks.remove(i);
                    d.bookmark_notes.remove(&at);
                }
            }
            if let Some(at) = goto {
                let at = at.min(d.buf.len());
                d.set_caret(at, false);
                d.view.center();
            }
        }
        if copy {
            self.copy_bookmarks_markdown();
        }
        if save {
            self.save_bookmarks_markdown();
        }
        if to_case {
            self.add_bookmarks_to_case();
        }
        self.bookmarks.open = open;
    }

    /// Edit → Bookmarks → Copy bookmarked lines: the marked lines in the order the file has them, on
    /// the clipboard, which is how the shortlist of a log gets into a ticket without a rewrite.
    pub(crate) fn copy_bookmark_lines(&mut self) {
        let found = match self.docs.get(self.active) {
            Some(d) => {
                let marks = d.bookmarks.clone();
                d.bookmark_lines_text(&marks)
            }
            None => return,
        };
        match found {
            Ok((text, n)) => {
                if let Some(ctx) = self.ctx_clone() {
                    ctx.copy_text(text);
                }
                self.notify(trf("Copied {n} lines", &[("n", &n.to_string())]), None);
            }
            Err(why) => self.error = Some(tr(why).into()),
        }
    }

    /// Edit → Bookmarks → Extract bookmarked lines to a new document: EmEditor's extract command, for
    /// the case where the marked lines are the work and the file is to stay as it was.
    pub(crate) fn extract_bookmark_lines(&mut self) {
        let found = match self.docs.get(self.active) {
            Some(d) => {
                let marks = d.bookmarks.clone();
                d.bookmark_lines_text(&marks)
            }
            None => return,
        };
        let (text, n) = match found {
            Ok(v) => v,
            Err(why) => {
                self.error = Some(tr(why).into());
                return;
            }
        };
        self.new_doc();
        let Some(d) = self.docs.last_mut() else {
            return;
        };
        let bytes = d.buf.codec.encode(&text);
        d.edit(0..0, &bytes, EditKind::Other);
        self.persist_state();
        self.notify(
            trf(
                "Extracted {n} lines into a new document",
                &[("n", &n.to_string())],
            ),
            None,
        );
    }

    /// Edit → Bookmarks → Delete bookmarked lines, and Delete lines without a bookmark: the cut is one
    /// batch, so one Ctrl+Z brings the file back whole.
    pub(crate) fn drop_bookmark_lines(&mut self, drop_marked: bool) {
        let limit = self.settings.undo_threshold;
        let found = match self.docs.get_mut(self.active) {
            Some(d) => {
                let marks = d.bookmarks.clone();
                d.drop_marked_lines(&marks, drop_marked, limit)
            }
            None => return,
        };
        match found {
            Ok(n) => {
                let msg = if drop_marked {
                    trf(
                        "Deleted {n} lines (undo with Ctrl+Z).",
                        &[("n", &n.to_string())],
                    )
                } else {
                    trf(
                        "Kept {n} bookmarked lines (undo with Ctrl+Z).",
                        &[("n", &n.to_string())],
                    )
                };
                self.notify(msg, None);
                self.persist_state();
            }
            Err(why) => self.error = Some(tr(why).into()),
        }
    }

    /// Ctrl+F2 over a block: every line the selection touches flips, which is how the interesting run of
    /// a log gets its marks with one key press. The marks on the gutter are the answer; the command says
    /// nothing, as the single-line mark never did.
    pub(crate) fn toggle_bookmark_lines(&mut self) {
        let found = match self.docs.get_mut(self.active) {
            Some(d) => d.toggle_marked_lines(),
            None => return,
        };
        if let Err(why) = found {
            self.error = Some(tr(why).into());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bookmarks_as_markdown() {
        let md = markdown(
            "shop.log",
            None,
            &[
                Entry {
                    line: (2, true),
                    text: "WARN slow `pay` call".into(),
                    note: Some("Slow provider\nStarted at 10:00, see the ticket."),
                },
                Entry {
                    line: (1_204, false),
                    text: "ERROR ```x```".into(),
                    note: Some("  "),
                },
            ],
        );
        assert_eq!(
            md,
            "# Bookmarks in shop.log\n\n\
             ## Line 2: Slow provider\n\n\
             Started at 10:00, see the ticket.\n\n\
             ```text\nWARN slow `pay` call\n```\n\n\
             ## Line ~1,204\n\n\
             ````text\nERROR ```x```\n````\n"
        );
    }

    #[test]
    fn a_line_is_cut_and_loses_its_break() {
        assert_eq!(cut("abcdef", 3), "abc…");
        assert_eq!(line_label((5, true)), "5");
        assert_eq!(line_label((5, false)), "~5");
    }
}
