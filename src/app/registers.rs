//! Edit → Registers… : eight slots a piece of text is put in and taken out of, which is how one
//! field travels from a file to another while the ring of copies keeps forgetting it. The ring
//! holds the last thirty texts copied and drops what is over a megabyte; a register keeps one text
//! until it is put elsewhere and is named by its number. A register is written into the settings
//! file only when the person asks for it, as the ring of copies is, because a text big enough to
//! fill a slot is far too big to rewrite on every keystroke.

use super::clipboard::{label, CLIP_BYTES_MAX};
use super::i18n::tr;
use super::preview;
use super::VerilumeApp;

/// Slots, numbered from one on the screen.
pub const SLOTS: usize = 8;

#[derive(Default)]
pub struct Registers {
    /// One text per slot, empty where nothing was ever put. Kept shorter than [`SLOTS`] until the
    /// first text arrives.
    pub items: Vec<String>,
    /// Kept in the settings file between sessions.
    pub keep: bool,
    /// The window is open, with this slot chosen.
    pub open: Option<usize>,
    /// Enter or Esc pressed this frame, taken before the text view sees them.
    keys: Option<bool>,
    moved: bool,
}

impl Registers {
    /// What slot `i` holds, and nothing where it was never written.
    pub fn slot(&self, i: usize) -> Option<&str> {
        self.items
            .get(i)
            .map(String::as_str)
            .filter(|t| !t.is_empty())
    }

    /// Writes `text` into slot `i`, over whatever was there. Refused when the text is longer than a
    /// register holds, which is the length the ring of copies holds.
    pub fn put(&mut self, i: usize, text: &str) -> bool {
        self.set(i, text)
    }

    /// Adds `text` after what slot `i` already holds, which is how two selections far apart in a
    /// file are gathered into one register before either is moved.
    pub fn append(&mut self, i: usize, text: &str) -> bool {
        let had = self.items.get(i).map(String::as_str).unwrap_or("");
        let joined = format!("{had}{text}");
        self.set(i, &joined)
    }

    fn set(&mut self, i: usize, text: &str) -> bool {
        if i >= SLOTS || text.len() > CLIP_BYTES_MAX {
            return false;
        }
        self.items.resize(SLOTS, String::new());
        self.items[i] = text.to_string();
        true
    }

    /// Empties slot `i`, which is what its row then says.
    pub fn clear(&mut self, i: usize) {
        if let Some(t) = self.items.get_mut(i) {
            t.clear();
        }
    }

    /// The slots with a text in them, with the number each is kept under, so that a settings file
    /// holds no rows for the empty ones.
    pub fn saved(&self) -> Vec<(usize, String)> {
        self.items
            .iter()
            .enumerate()
            .filter(|(_, t)| !t.is_empty())
            .map(|(i, t)| (i, t.clone()))
            .collect()
    }

    /// Reads a row of the settings file back. A slot the panel does not have, which is what a file
    /// written by a bigger panel than this one holds, is left out rather than grown back.
    pub fn restore(&mut self, i: usize, text: &str) {
        if i >= SLOTS || text.is_empty() {
            return;
        }
        self.items.resize(SLOTS, String::new());
        self.items[i] = text.to_string();
    }

    /// Reads every row the settings file held, and takes the rows themselves as the answer that
    /// keeping was on when the file was written.
    pub fn load(&mut self, rows: &[(usize, String)]) {
        self.keep = !rows.is_empty();
        for (i, t) in rows {
            self.restore(*i, t);
        }
    }
}

/// What the window was asked to do with the chosen slot, kept until after the frame so the drawing
/// holds no borrow of the app.
enum Act {
    Take,
    Cut,
    Append,
    Swap,
    Paste,
    Clear,
}

/// A button of the window, greyed out when the slot or the document cannot answer for it.
fn ask(ui: &mut egui::Ui, name: &'static str, on: bool) -> bool {
    ui.add_enabled(on, egui::Button::new(tr(name))).clicked()
}

impl VerilumeApp {
    pub(crate) fn open_registers(&mut self) {
        self.registers.open = Some(0);
    }

    /// The text a register action takes: the selection, with the line saying why there is none.
    fn taken(&self) -> Result<String, &'static str> {
        let Some(d) = self.docs.get(self.active) else {
            return Err("Nothing selected to keep.");
        };
        match d.selection_text(CLIP_BYTES_MAX as u64) {
            None => Err("Nothing selected to keep."),
            Some(Err(_)) => Err("The selection is too long to keep."),
            Some(Ok(text)) => Ok(text),
        }
    }

    /// The selection, or the refusal that explains why it is not there.
    fn take_selection(&mut self) -> Option<String> {
        match self.taken() {
            Ok(text) => Some(text),
            Err(why) => {
                self.notify(tr(why).into(), None);
                None
            }
        }
    }

    /// Whether the document the panel works on takes edits at all.
    fn doc_editable(&self) -> bool {
        self.docs.get(self.active).is_some_and(|d| d.editable())
    }

    /// Writes `new` over the selection, which a cut does with nothing and a swap with the text the
    /// slot held. A read-only document is told rather than written into.
    fn reg_write(&mut self, new: &str) -> bool {
        let Some(d) = self.docs.get_mut(self.active) else {
            return false;
        };
        if !d.editable() {
            self.notify(tr("The document is read-only").into(), None);
            return false;
        }
        crate::view::text_view::paste(d, new);
        true
    }

    /// Puts the selection in slot `i`, or adds it there, and cuts it out of the document when
    /// asked. A cut into a read-only document is refused outright: a slot holding a text the file
    /// still shows would be a promise of a removal that never happened.
    pub(crate) fn reg_take(&mut self, i: usize, append: bool, cut: bool) {
        if cut && !self.doc_editable() {
            self.notify(tr("The document is read-only").into(), None);
            return;
        }
        let Some(text) = self.take_selection() else {
            return;
        };
        let ok = if append {
            self.registers.append(i, &text)
        } else {
            self.registers.put(i, &text)
        };
        if !ok {
            self.notify(tr("The selection is too long to keep.").into(), None);
            return;
        }
        if cut {
            self.reg_write("");
        }
        self.persist_state();
    }

    /// Gives slot `i` the selection and writes its former text over the selection, as one edit the
    /// person can undo whole. Undoing brings the text back to the document only: the slot keeps the
    /// text the swap left in it, since a register is not part of the file's own history.
    pub(crate) fn reg_swap(&mut self, i: usize) {
        let Some(was) = self.registers.slot(i).map(str::to_string) else {
            return;
        };
        if !self.doc_editable() {
            self.notify(tr("The document is read-only").into(), None);
            return;
        }
        let Some(text) = self.take_selection() else {
            return;
        };
        if !self.reg_write(&was) {
            return;
        }
        self.registers.put(i, &text);
        self.persist_state();
    }

    /// Copies slot `i` into the document at its selection or its caret, and back into the ring.
    pub(crate) fn reg_paste(&mut self, i: usize) {
        let Some(text) = self.registers.slot(i).map(str::to_string) else {
            return;
        };
        self.registers.open = None;
        if let Some(ctx) = self.ctx_clone() {
            ctx.copy_text(text.clone());
        }
        match self.docs.get_mut(self.active) {
            Some(d) if d.editable() => crate::view::text_view::paste(d, &text),
            _ => self.notify(
                tr("The document is read-only: the text was copied to the clipboard.").into(),
                None,
            ),
        }
    }

    /// Empties slot `i`, which is what its row says it holds afterwards.
    pub(crate) fn reg_clear(&mut self, i: usize) {
        self.registers.clear(i);
        self.persist_state();
    }

    /// The two halves of the exchange the Swap button offers: what the selection is, and what the
    /// slot holds and would give back. Nothing is shown where one side is missing, because there is
    /// no exchange to promise yet.
    pub(crate) fn reg_rows(&self, sel: usize) -> Option<Vec<(String, String)>> {
        let d = self.docs.get(self.active)?;
        if !d.has_selection() {
            return None;
        }
        let kept = self.registers.slot(sel)?;
        Some(preview::pair(&self.taken().ok()?, kept))
    }

    /// The window's keys, taken at the start of the frame so the document does not get them.
    pub(super) fn registers_keys(&mut self, ctx: &egui::Context) {
        let Some(sel) = self.registers.open else {
            return;
        };
        let (up, down, enter, esc) = ctx.input_mut(|i| {
            (
                i.consume_key(egui::Modifiers::NONE, egui::Key::ArrowUp),
                i.consume_key(egui::Modifiers::NONE, egui::Key::ArrowDown),
                i.consume_key(egui::Modifiers::NONE, egui::Key::Enter),
                i.consume_key(egui::Modifiers::NONE, egui::Key::Escape),
            )
        });
        let last = SLOTS - 1;
        let sel = if up {
            sel.saturating_sub(1)
        } else if down {
            (sel + 1).min(last)
        } else {
            sel
        };
        self.registers.open = Some(sel);
        self.registers.moved = up || down;
        self.registers.keys = if enter {
            Some(true)
        } else if esc {
            Some(false)
        } else {
            None
        };
    }

    pub(super) fn registers_window(&mut self, ctx: &egui::Context) {
        let Some(chosen) = self.registers.open else {
            return;
        };
        let keys = self.registers.keys.take();
        let moved = std::mem::take(&mut self.registers.moved);
        let (enter, esc) = (keys == Some(true), keys == Some(false));
        let mut sel = chosen;
        let mut act: Option<Act> = None;
        let mut keep = self.registers.keep;
        let (have, edit) = self
            .docs
            .get(self.active)
            .map(|d| (d.has_selection(), d.editable()))
            .unwrap_or((false, false));
        let rows = self.reg_rows(sel);
        egui::Window::new(tr("Registers"))
            .collapsible(false)
            .resizable(false)
            .anchor(egui::Align2::CENTER_TOP, [0.0, 80.0])
            .show(ctx, |ui| {
                ui.weak(tr("↑ ↓ to choose, Enter to paste, Esc to close"));
                ui.separator();
                for i in 0..SLOTS {
                    let text = self.registers.slot(i).unwrap_or("");
                    let row = if text.is_empty() {
                        format!("{}  —", i + 1)
                    } else {
                        format!("{}  {}", i + 1, label(text))
                    };
                    let r = ui.selectable_label(i == sel, egui::RichText::new(row).monospace());
                    if i == sel && moved {
                        r.scroll_to_me(None);
                    }
                    if r.clicked() {
                        sel = i;
                    }
                }
                if let Some(rows) = &rows {
                    ui.separator();
                    preview::columns(ui, "registers-swap", rows, true);
                }
                ui.separator();
                let held = self.registers.slot(sel).is_some();
                ui.horizontal(|ui| {
                    if ask(ui, "Copy", have) {
                        act = Some(Act::Take);
                    }
                    if ask(ui, "Cut", have && edit) {
                        act = Some(Act::Cut);
                    }
                    if ask(ui, "Append", have) {
                        act = Some(Act::Append);
                    }
                    if ask(ui, "Swap", have && edit && held) {
                        act = Some(Act::Swap);
                    }
                });
                ui.horizontal(|ui| {
                    if ask(ui, "Paste", held) {
                        act = Some(Act::Paste);
                    }
                    if ask(ui, "Clear", held) {
                        act = Some(Act::Clear);
                    }
                });
                ui.checkbox(&mut keep, tr("Keep across restarts"));
            });
        if enter || matches!(act, Some(Act::Paste)) {
            self.reg_paste(sel);
        } else {
            match act {
                Some(Act::Take) => self.reg_take(sel, false, false),
                Some(Act::Cut) => self.reg_take(sel, false, true),
                Some(Act::Append) => self.reg_take(sel, true, false),
                Some(Act::Swap) => self.reg_swap(sel),
                Some(Act::Clear) => self.reg_clear(sel),
                _ => {}
            }
            if esc {
                self.registers.open = None;
            } else {
                self.registers.open = Some(sel);
            }
        }
        if keep != self.registers.keep {
            self.registers.keep = keep;
            self.persist_state();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_slot_holds_one_text_until_it_is_put_again_or_emptied() {
        let mut r = Registers::default();
        assert_eq!(r.slot(0), None);
        assert!(r.put(0, "alpha"));
        assert_eq!(r.slot(0), Some("alpha"));
        assert!(r.put(7, "seven"));
        assert!(!r.put(SLOTS, "no such slot"));
        assert!(r.append(0, " beta"));
        assert_eq!(r.slot(0), Some("alpha beta"));
        assert_eq!(
            r.saved(),
            vec![(0, "alpha beta".to_string()), (7, "seven".to_string())]
        );
        r.clear(0);
        assert_eq!(r.slot(0), None);
        assert_eq!(r.saved(), vec![(7, "seven".to_string())]);
    }

    #[test]
    fn appending_gathers_selections_and_a_longer_one_is_refused() {
        let mut r = Registers::default();
        assert!(r.put(2, "first,"));
        assert!(r.append(2, "second"));
        assert_eq!(r.slot(2), Some("first,second"));
        assert!(!r.put(3, &"x".repeat(CLIP_BYTES_MAX + 1)));
        assert_eq!(r.slot(3), None);
        // Two halves that fit on their own but not together: the slot keeps the first whole.
        let half = "y".repeat(CLIP_BYTES_MAX / 2 + 1);
        assert!(r.put(4, &half));
        assert!(!r.append(4, &half));
        assert_eq!(r.slot(4), Some(half.as_str()));
    }

    #[test]
    fn the_rows_of_a_file_fill_the_slots_say_keeping_was_on_and_drop_the_rest() {
        let mut r = Registers::default();
        r.load(&[(1, "one".into()), (99, "a slot this panel has not".into())]);
        assert!(
            r.keep,
            "a file with rows in it was written by a keeping panel"
        );
        assert_eq!(r.slot(1), Some("one"));
        assert_eq!(r.saved().len(), 1);
        let mut q = Registers::default();
        q.load(&[]);
        assert!(
            !q.keep,
            "no rows means nothing was kept, not that keeping was on and empty"
        );
        q.keep = true;
        q.load(&[]);
        assert!(!q.keep);
    }

    #[test]
    fn a_settings_row_fills_its_slot_and_a_bigger_one_is_ignored() {
        let mut r = Registers::default();
        r.restore(3, "from the file");
        assert_eq!(r.slot(3), Some("from the file"));
        assert_eq!(r.saved().len(), 1);
        r.restore(99, "from a future version");
        assert_eq!(r.saved().len(), 1);
        r.restore(0, "");
        assert_eq!(r.slot(0), None);
    }
}
