//! Edit → Complete word (**Ctrl+Space**): the rest of the word at the caret, taken from the words
//! the file already holds. It is what UltraEdit's *Complete Word* and EmEditor's word completion do
//! for a name typed the same way in a dozen lines, and it is the one completion a plain text editor
//! can offer without a language server: the file's own vocabulary.
//!
//! The list is built on a worker off a snapshot of the buffer, because a completion asked for in a
//! 400 MB log must not cost the frame that asked for it. It is read once per version: the keys typed
//! while the popup stands narrow what the list holds rather than reading the file again, and the word
//! being typed is the one thing that has to be current — that comes off the buffer at the caret,
//! which is a row of text and not a scan.

use std::cmp::Ordering;
use std::collections::HashMap;
use std::sync::mpsc;

use egui::{Key, Modifiers};

use super::document::EditKind;
use super::filter_panel::fmt_count;
use super::i18n::{tr, trf};
use super::{Document, VerilumeApp};

/// How much of a file the word list is built from.
pub const SCAN_MAX: u64 = 16 * 1024 * 1024;
/// Distinct words the list holds, most used first.
const WORD_MAX: usize = 20_000;
/// Rows the popup lists, and the most a filter is asked to keep.
const SHOWN: usize = 120;
/// The longest word the list holds, so a run of digits in a data file is not a word.
const WORD_LEN: usize = 64;
/// How far left of the caret a word being typed is looked for.
const TYPED_MAX: usize = 64;

/// One distinct word of the file and how often it stands there.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Word {
    pub name: String,
    pub count: u32,
}

/// Whether a character belongs to a word, as the editor's own double-click counts them.
fn word_char(c: char) -> bool {
    c.is_alphanumeric() || c == '_'
}

/// `hay` begins with `needle`, ignoring case.
fn begins(hay: &str, needle: &str) -> bool {
    let mut h = hay.chars().flat_map(char::to_lowercase);
    needle
        .chars()
        .flat_map(char::to_lowercase)
        .all(|n| h.next() == Some(n))
}

/// Lower-cased order without building either lower-cased string.
fn by_name(a: &str, b: &str) -> Ordering {
    let x = a.chars().flat_map(char::to_lowercase);
    let y = b.chars().flat_map(char::to_lowercase);
    x.cmp(y)
}

/// The distinct words of `text` and whether the list was cut: the most used first, and words of the
/// same count by name. A word is a run of the characters the editor counts as one, so `foo.bar` is
/// two words and `snake_case` is one, and a run longer than [`WORD_LEN`] — a digit string, a hash —
/// is no word at all. The cut is a fact about the file rather than about the word being typed: a
/// word that stands in the file but was not among the most used `WORD_MAX` of them is missing from
/// every popup, so the popup says so instead of looking like a file with no such word in it.
pub fn words_of(text: &str) -> (Vec<Word>, bool) {
    let mut counts: HashMap<String, u32> = HashMap::new();
    let mut run = String::new();
    // Once a run passes the length of a word it is dropped whole, so a long number is not offered as
    // the first WORD_LEN digits of itself.
    let mut long = false;
    let put = |run: &str, long: bool, counts: &mut HashMap<String, u32>| {
        if !long && !run.is_empty() {
            *counts.entry(run.to_string()).or_insert(0) += 1;
        }
    };
    for c in text.chars() {
        if word_char(c) {
            if !long {
                if run.len() >= WORD_LEN {
                    long = true;
                } else {
                    run.push(c);
                }
            }
            continue;
        }
        put(&run, long, &mut counts);
        run.clear();
        long = false;
    }
    put(&run, long, &mut counts);
    let mut out: Vec<Word> = counts
        .into_iter()
        .map(|(name, count)| Word { name, count })
        .collect();
    out.sort_by(|a, b| {
        b.count
            .cmp(&a.count)
            .then_with(|| by_name(&a.name, &b.name))
    });
    let capped = out.len() > WORD_MAX;
    out.truncate(WORD_MAX);
    (out, capped)
}

/// The word the caret stands at the end of, and where it begins: what has been typed of it. None when
/// the caret does not follow a word, or follows a selection rather than a place to write, which is
/// where there is nothing to complete.
pub fn typed_word(doc: &Document) -> Option<(u64, String)> {
    let caret = doc.view.caret;
    if doc.view.anchor != caret || caret == 0 {
        return None;
    }
    let mut chars = Vec::new();
    let mut off = caret;
    while chars.len() < TYPED_MAX && off > 0 {
        let prev = doc.buf.prev_char(off);
        let Some(b) = doc.buf.read(prev..off) else {
            break;
        };
        let Some(c) = doc.buf.codec.decode_lossy(&b).chars().next() else {
            break;
        };
        if !word_char(c) {
            break;
        }
        chars.push(c);
        off = prev;
    }
    if chars.is_empty() {
        return None;
    }
    chars.reverse();
    Some((off, chars.into_iter().collect()))
}

/// What the popup holds: the document it belongs to, the word being typed, and the words of the file
/// that go on with it.
#[derive(Default)]
pub struct Complete {
    /// The document the list was read from.
    doc: u64,
    /// The version it was read at, so a second Ctrl+Space after an edit reads the file again.
    version: u64,
    /// Where the word being typed begins, in bytes.
    at: u64,
    /// What has been typed of it.
    prefix: String,
    open: bool,
    pick: usize,
    /// The rows of the popup: the words that begin with `prefix` and add something to it.
    shown: Vec<(String, u32)>,
    words: Option<Vec<Word>>,
    /// More distinct words stood in the scanned text than the list holds.
    capped: bool,
    /// More words begin with what was typed than the popup lists.
    more: bool,
    rx: Option<mpsc::Receiver<(Vec<Word>, bool)>>,
}

impl Complete {
    /// Restates the rows for the word as it now stands, which is what a letter typed into the editor
    /// does to the popup: a walk of the list and no reading of the file.
    fn refilter(&mut self, prefix: String) {
        let Some(words) = &self.words else { return };
        // One row more than the popup lists is asked for, because whether more exist is worth
        // saying and how many more is not worth walking the whole list on every letter typed.
        let hits: Vec<&Word> = words
            .iter()
            .filter(|w| w.name.len() > prefix.len() && begins(&w.name, &prefix))
            .take(SHOWN + 1)
            .collect();
        self.more = hits.len() > SHOWN;
        self.shown = hits
            .into_iter()
            .take(SHOWN)
            .map(|w| (w.name.clone(), w.count))
            .collect();
        self.prefix = prefix;
        self.pick = 0;
    }
}

impl VerilumeApp {
    /// Edit → Complete word. A list read from the version the file is on now is kept, so pressing the
    /// key again after typing does not read the file a second time.
    pub(crate) fn open_complete(&mut self) {
        let Some(d) = self.docs.get(self.active) else {
            return;
        };
        if !d.editable() {
            return;
        }
        let Some((at, prefix)) = typed_word(d) else {
            self.notify(
                tr("Nothing to complete: type the first letters of a word first.").to_string(),
                None,
            );
            return;
        };
        let (doc, version) = (d.id, d.version);
        let held = self
            .complete
            .as_ref()
            .filter(|p| p.doc == doc && p.version == version)
            .map(|p| (p.words.clone(), p.capped));
        let mut c = Complete {
            doc,
            version,
            at,
            prefix,
            open: true,
            ..Default::default()
        };
        match held {
            Some((words, capped)) => {
                c.words = words;
                c.capped = capped;
                let prefix = c.prefix.clone();
                c.refilter(prefix);
            }
            None => {
                let (snap, len) = (d.buf.snapshot(), d.buf.len());
                let (tx, rx) = mpsc::channel();
                let waker = self.waker.clone();
                verilume::jobs::spawn("complete", move || {
                    let n = len.min(SCAN_MAX);
                    let (list, capped) = snap
                        .read(0..n)
                        .map(|b| words_of(&snap.codec.decode_lossy(&b)))
                        .unwrap_or_default();
                    let _ = tx.send((list, capped));
                    waker();
                });
                c.rx = Some(rx);
            }
        }
        self.complete = Some(c);
    }

    /// Whether the completion popup stands over the text.
    pub(crate) fn complete_open(&self) -> bool {
        self.complete.as_ref().is_some_and(|c| c.open)
    }

    /// The rows the popup lists, which is what a test waits on: the list is read on a worker, so the
    /// frames between the key and the rows are part of the feature.
    pub(crate) fn complete_rows(&self) -> Vec<String> {
        self.complete
            .as_ref()
            .map(|c| c.shown.iter().map(|(n, _)| n.clone()).collect())
            .unwrap_or_default()
    }

    fn close_complete(&mut self) {
        if let Some(c) = self.complete.as_mut() {
            c.open = false;
        }
    }

    /// Writes the rest of `word` at the caret of `doc`, as one undo step of its own, which is what
    /// makes one Ctrl+Z take the completion back and leave the letters the person typed standing.
    fn complete_tail(&mut self, doc: u64, word: &str, typed: &str) {
        let tail: String = word.chars().skip(typed.chars().count()).collect();
        if tail.is_empty() {
            return;
        }
        let Some(d) = self.docs.iter_mut().find(|d| d.id == doc) else {
            return;
        };
        if !d.editable() {
            return;
        }
        let bytes = d.buf.codec.encode(&tail);
        let caret = d.view.caret;
        d.edit(caret..caret, &bytes, EditKind::Other);
    }

    /// The popup's keys, taken before the editor reads the frame: the arrows move the choice, Tab and
    /// Enter take it, and Esc leaves the word as it was typed. Letters are not taken at all, because
    /// the word being completed is what the person is typing and the popup follows it.
    pub(crate) fn tick_complete(&mut self, ctx: &egui::Context) {
        let Some(state) = self.complete.as_ref().filter(|c| c.open) else {
            return;
        };
        let (doc, at) = (state.doc, state.at);
        // The popup lives while the caret sits at the end of the word it was asked about. Anywhere
        // else — an arrow key, a click, another tab, a command that moved it — it is through.
        let on_tab = self.docs.get(self.active).is_some_and(|d| d.id == doc);
        let typed = if on_tab {
            self.docs
                .iter()
                .find(|d| d.id == doc)
                .filter(|d| d.editable() && d.view.text_focused)
                .and_then(typed_word)
                .filter(|(start, _)| *start == at)
                .map(|(_, word)| word)
        } else {
            None
        };
        let Some(typed) = typed else {
            self.close_complete();
            return;
        };
        let (up, down, esc, asked) = ctx.input_mut(|i| {
            let up = i.consume_key(Modifiers::NONE, Key::ArrowUp);
            let down = i.consume_key(Modifiers::NONE, Key::ArrowDown);
            let esc = i.consume_key(Modifiers::NONE, Key::Escape);
            // Enter and Tab are watched for here and taken below, once the rows of a list that landed
            // in this very frame are known.
            let asked = i.key_pressed(Key::Enter) || i.key_pressed(Key::Tab);
            (up, down, esc, asked)
        });
        if let Some(c) = self.complete.as_mut() {
            // The file was read on a worker, so the rows of a list that has now landed are stated
            // here rather than at the open, which is where nothing was known yet.
            let fresh = match &c.rx {
                Some(rx) => match rx.try_recv() {
                    Ok((words, capped)) => {
                        c.words = Some(words);
                        c.capped = capped;
                        c.rx = None;
                        true
                    }
                    Err(_) => false,
                },
                None => false,
            };
            if fresh || c.prefix != typed {
                c.refilter(typed.clone());
            }
            if up {
                c.pick = c.pick.saturating_sub(1);
            }
            if down && c.pick + 1 < c.shown.len() {
                c.pick += 1;
            }
        }
        // Only a row that is there is taken: with nothing to take, Enter means the Enter the editor
        // always gave it.
        let hold = self.complete.as_ref().is_some_and(|c| !c.shown.is_empty());
        let take = asked && hold;
        if take {
            ctx.input_mut(|i| {
                i.consume_key(Modifiers::NONE, Key::Enter);
                i.consume_key(Modifiers::NONE, Key::Tab);
            });
        }
        if esc {
            self.close_complete();
            return;
        }
        if !take {
            return;
        }
        let word = self
            .complete
            .as_ref()
            .and_then(|c| c.shown.get(c.pick))
            .map(|(name, _)| name.clone());
        self.close_complete();
        if let Some(word) = word {
            self.complete_tail(doc, &word, &typed);
        }
    }

    /// The list itself, hung under the caret an input method is hung under, which is the one place on
    /// the screen known to be where the word is.
    pub(crate) fn complete_window(&mut self, ctx: &egui::Context) {
        let Some(c) = self.complete.as_mut() else {
            return;
        };
        if !c.open {
            return;
        }
        let (doc, prefix, pick, rows, cut, more) = (
            c.doc,
            c.prefix.clone(),
            c.pick,
            c.shown.clone(),
            c.capped,
            c.more,
        );
        let reading = c.words.is_none() || c.rx.is_some();
        let anchor = self
            .docs
            .iter()
            .find(|d| d.id == doc)
            .and_then(|d| d.view.ime_rect);
        let mut chosen: Option<usize> = None;
        egui::Area::new(egui::Id::new("complete"))
            .order(egui::Order::Foreground)
            .movable(false)
            .fixed_pos(anchor.map_or(egui::Pos2::ZERO, |r| r.left_bottom()))
            .show(ctx, |ui| {
                egui::Frame::popup(ui.style()).show(ui, |ui| {
                    ui.set_max_width(360.0);
                    egui::ScrollArea::vertical()
                        .max_height(280.0)
                        .auto_shrink([true, true])
                        .show(ui, |ui| {
                            let weak = ui.visuals().weak_text_color();
                            for (k, (name, count)) in rows.iter().enumerate() {
                                let r = ui.add(
                                    egui::Button::selectable(k == pick, name).shortcut_text(
                                        egui::RichText::new(count.to_string()).color(weak),
                                    ),
                                );
                                if k == pick {
                                    r.scroll_to_me(None);
                                }
                                if r.clicked() {
                                    chosen = Some(k);
                                }
                            }
                            if rows.is_empty() && !reading {
                                ui.weak(tr(
                                    "No word in this file begins with the one at the caret.",
                                ));
                            }
                            // Two ways the list is shorter than the file, and the person choosing a
                            // row cannot tell them apart from the rows themselves.
                            if more {
                                ui.weak(trf(
                                    "Only the first {n} matches are shown, and more words begin \
                                     with this one.",
                                    &[("n", &SHOWN.to_string())],
                                ));
                            }
                            if cut {
                                ui.weak(trf(
                                    "Only the {n} most used words of the file are kept, so a rare \
                                     word is missing.",
                                    &[("n", &fmt_count(WORD_MAX as u64))],
                                ));
                            }
                        });
                    ui.separator();
                    ui.weak(tr(
                        "Tab or Enter takes the row, Esc leaves the word as typed.",
                    ));
                });
            });
        let Some(k) = chosen else { return };
        let Some((word, _)) = rows.get(k) else { return };
        let word = word.clone();
        c.pick = k;
        c.open = false;
        self.complete_tail(doc, &word, &prefix);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn names(text: &str) -> Vec<String> {
        words_of(text).0.into_iter().map(|w| w.name).collect()
    }

    #[test]
    fn the_most_used_word_is_offered_first() {
        let text = "subscription subscription subscriptionId sub sub_sub other\n";
        // Three `subscription` first, then the words of one count in name order, so the same file
        // always offers the same list.
        assert_eq!(
            names(text),
            vec!["subscription", "other", "sub", "sub_sub", "subscriptionId"]
        );
    }

    #[test]
    fn words_break_where_the_editor_breaks_them() {
        // Punctuation and space end a word, an underscore does not, and a run of digits past the
        // length of a word is data rather than a word.
        assert_eq!(names("foo.bar foo_bar"), vec!["bar", "foo", "foo_bar"]);
        let digits = "0".repeat(WORD_LEN + 5);
        assert_eq!(names(&digits), Vec::<String>::new());
        // The run that was too long is dropped whole, and the word beside it is kept: a hash in a log
        // is not offered, and the log around it still is.
        assert_eq!(names(&format!("{digits} reset")), vec!["reset"]);
        assert_eq!(names("   \n\t "), Vec::<String>::new());
    }

    #[test]
    fn the_filter_ignores_case_and_wants_more_than_was_typed() {
        let words = vec![
            Word {
                name: "subscription".into(),
                count: 5,
            },
            Word {
                name: "sub".into(),
                count: 9,
            },
            Word {
                name: "SUBMIT".into(),
                count: 1,
            },
        ];
        let mut c = Complete {
            words: Some(words),
            ..Default::default()
        };
        c.refilter("sub".into());
        // `sub` itself is not a row, because completing it would add nothing.
        assert_eq!(
            c.shown.iter().map(|(n, _)| n.as_str()).collect::<Vec<_>>(),
            vec!["subscription", "SUBMIT"]
        );
        c.refilter("S".into());
        assert_eq!(
            c.shown.iter().map(|(n, _)| n.as_str()).collect::<Vec<_>>(),
            vec!["subscription", "sub", "SUBMIT"]
        );
        c.refilter("zz".into());
        assert!(c.shown.is_empty());
    }

    /// Both lists the popup stands on are cut, and each cut says so. The file's word list keeps
    /// the `WORD_MAX` most used words and drops the rest; the popup lists the first `SHOWN` of
    /// the words that begin with what was typed. Rows alone cannot tell the two cases apart — an
    /// empty tail of the list looks the same as a list that was cut — so the flags are the part
    /// under test.
    #[test]
    fn a_cut_word_list_and_a_cut_row_list_say_so() {
        let many = |n: usize| -> String { (0..n).map(|i| format!("q{i} ")).collect() };
        let (list, capped) = words_of(&many(WORD_MAX + 1));
        assert_eq!(list.len(), WORD_MAX);
        assert!(capped, "one word more than the list holds was dropped");
        let (_, at_last) = words_of(&many(WORD_MAX));
        assert!(!at_last, "a file that fills the list exactly lost nothing");
        let (_, flat) = words_of("alpha beta alpha\n");
        assert!(!flat, "a file of few words is not cut");

        let words: Vec<Word> = (0..=SHOWN)
            .map(|i| Word {
                name: format!("pref{i}"),
                count: 1,
            })
            .collect();
        let mut c = Complete {
            words: Some(words),
            ..Default::default()
        };
        c.refilter("pref".into());
        assert_eq!(c.shown.len(), SHOWN);
        assert!(c.more, "another word begins with what was typed");
        c.refilter("pref12xyz".into());
        assert!(c.shown.is_empty() && !c.more);
    }
}
