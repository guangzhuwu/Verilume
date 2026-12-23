//! Search → Replace with a list of pairs…: one window holds the list, reads it as it is typed and
//! asks it of the document in a single walk, so a bulk correction of a dozen spellings is one pass
//! rather than a dozen. It takes the same list `verilume-cli replace --pairs` takes — what to find,
//! a tab or `=>`, then what to write, with `#` lines and empty lines left out — so a list written
//! for a script runs here as it stands. The write is the one Replace All makes: an undoable batch
//! up to `UNDO_THRESHOLD` replacements, and beyond that the atomic on-disk rewrite that the confirm
//! window offers.

use std::sync::{Arc, Mutex};

use verilume::jobs::{self, CancelToken};
use verilume::replace::{self, Template};
use verilume::search::{self, Matcher, Query, SearchEnd};

use super::document::Document;
use super::i18n::{tr, trf};
use super::VerilumeApp;

/// What the window holds: the list as typed, the four flags it is read under, and the answers it
/// gave, which stay between the times the window is opened, because such a list is worked on.
#[derive(Default)]
pub struct PairsUi {
    pub open: bool,
    /// The list, lines and all, exactly as it stands in the field.
    pub list: String,
    /// Whether the finding side of a line is a pattern or the text it was typed as.
    pub regex: bool,
    /// Whether each line finds whole words only.
    pub whole: bool,
    /// Whether the finding side of a line cares about case.
    pub case: bool,
    /// Whether each line writes itself in the case its match had, which is how one line of a list
    /// mends a name the text spells `THE`, `The` and `the` in the same sweep.
    pub keep: bool,
    /// The tab the answers below belong to.
    pub(crate) doc: u64,
    /// Why the list answers nothing, in the words of the reader that refused it.
    pub(crate) error: Option<String>,
    /// Pairs the list holds while it reads.
    pub(crate) pairs: usize,
    /// What a count found, over the version of the document it was counted on.
    pub(crate) hits: Option<(u64, u64)>,
    /// A count a worker is making now.
    count: Option<Counter>,
    /// The tab an apply was asked of, whose answer this window is waiting for.
    ran: Option<u64>,
    /// What the last apply did.
    pub(crate) answer: Option<String>,
}

/// A count of the matches of a list, on a worker, over one tab as it stood (`doc`, `version`).
struct Counter {
    doc: u64,
    version: u64,
    cancel: CancelToken,
    /// The whole count, which the worker writes only when it walked the document to its end.
    result: Arc<Mutex<Option<u64>>>,
}

/// The list as the engine reads it: one alternation of its lines, each in a group of its own, asked
/// of the engine as a pattern either way, since a plain line is escaped before it joins the
/// alternation and a whole-word line carries its bounds already. The case flag is the engine's own.
fn pairs_query(
    pairs: &[replace::Pair],
    regex: bool,
    whole: bool,
    case: bool,
) -> Result<Query, String> {
    let pending = Template::pairs(pairs, regex, whole)?;
    Ok(Query {
        pattern: pending.pattern().to_string(),
        regex: true,
        case_sensitive: case,
        whole_word: false,
        dot_all: false,
    })
}

impl VerilumeApp {
    /// Search → Replace with a list of pairs…: the window opens on the tab standing now.
    pub(crate) fn open_pairs_win(&mut self) {
        self.pairs_win.open = true;
    }

    /// The matcher of the window's list and its bound template, or the reason the list does not
    /// read: a line with no separator, a pattern the engine will not take, a group that is not in
    /// the pattern the engine compiled.
    fn pairs_parts(&self, d: &Document) -> Result<(Arc<Matcher>, Template), String> {
        let ui = &self.pairs_win;
        let pairs = replace::pair_list(&ui.list)?;
        let q = pairs_query(&pairs, ui.regex, ui.whole, ui.case)?;
        let m = Arc::new(Matcher::new(&q, d.buf.codec)?);
        let tpl = Template::pairs(&pairs, ui.regex, ui.whole)?
            .keeping_case(ui.keep)
            .bind(&m)?;
        Ok((m, tpl))
    }

    /// Counts what the list finds, on a worker, as the find bar counts a pattern. A file read over
    /// the network is refused, since a count of it is a read of all of it.
    pub(crate) fn pairs_count(&mut self) {
        self.pairs_win.error = None;
        self.pairs_win.hits = None;
        let Some(d) = self.docs.get(self.active) else {
            return;
        };
        if d.remote_ssh.is_some() || d.buf.source.is_remote() {
            self.pairs_win.error = Some(
                tr("A file read over the network is not counted, since counting reads all of it.")
                    .into(),
            );
            return;
        }
        if !d.is_ready() {
            return;
        }
        let (id, version, len) = (d.id, d.version, d.buf.len());
        let snap = d.buf.snapshot();
        let m = match self.pairs_parts(d) {
            Ok((m, _)) => m,
            Err(e) => {
                self.pairs_win.error = Some(e);
                return;
            }
        };
        let cancel = CancelToken::new();
        let result: Arc<Mutex<Option<u64>>> = Arc::new(Mutex::new(None));
        self.pairs_win.count = Some(Counter {
            doc: id,
            version,
            cancel: cancel.clone(),
            result: result.clone(),
        });
        let waker = self.waker.clone();
        jobs::spawn("pairs-count", move || {
            let mut hits = 0u64;
            let end = search::search_forward_par(&snap, &m, 0..len, &cancel, None, |_, _| {
                hits += 1;
                !cancel.is_cancelled()
            });
            if end == SearchEnd::Completed && !cancel.is_cancelled() {
                *result.lock().unwrap() = Some(hits);
            }
            waker();
        });
    }

    /// Asks the list of the whole tab, through the worker, the guard and the undo step Replace All
    /// uses; its answer comes back to [`Self::pairs_answered`] rather than to the find bar alone.
    pub(crate) fn pairs_apply(&mut self) {
        self.pairs_win.error = None;
        self.pairs_win.hits = None;
        self.pairs_win.answer = None;
        self.pairs_stop();
        let Some(d) = self.docs.get(self.active) else {
            return;
        };
        if !d.editable() {
            self.pairs_win.error = Some(tr("Document is read-only").into());
            return;
        }
        let (id, len) = (d.id, d.buf.len());
        let (m, tpl) = match self.pairs_parts(d) {
            Ok(x) => x,
            Err(e) => {
                self.pairs_win.error = Some(e);
                return;
            }
        };
        // Only a run that reached a worker has an answer coming: a tab with a job already on it
        // leaves the window waiting for nothing.
        self.pairs_win.ran = self.replace_run(id, m, tpl, 0..len).then_some(id);
    }

    /// Takes the count a worker came back with, and drops it when its tab is no longer the one
    /// standing, or was edited while the walk ran: a number that quietly disagrees with the text on
    /// the screen is worse than no number.
    fn pairs_poll(&mut self) {
        let Some(c) = self.pairs_win.count.as_ref() else {
            return;
        };
        let Some(n) = c.result.lock().ok().and_then(|r| *r) else {
            return;
        };
        let (doc, version) = (c.doc, c.version);
        self.pairs_win.count = None;
        let current = self
            .docs
            .iter()
            .find(|d| d.id == doc)
            .is_some_and(|d| d.version == version);
        if current && self.pairs_win.doc == doc {
            self.pairs_win.hits = Some((version, n));
        }
    }

    /// Ends a count the window no longer wants: the tab changed, or the person pressed Stop.
    fn pairs_stop(&mut self) {
        if let Some(c) = self.pairs_win.count.take() {
            c.cancel.cancel();
        }
    }

    /// The answer of a replace this window asked for, kept beside the list that made it.
    pub(super) fn pairs_answered(&mut self, doc: u64, count: usize) {
        let ui = &mut self.pairs_win;
        if ui.ran != Some(doc) {
            return;
        }
        ui.ran = None;
        ui.answer = Some(if count == 0 {
            tr("No matches").into()
        } else {
            trf(
                "Replaced {n} matches (undo with Ctrl+Z)",
                &[("n", &count.to_string())],
            )
        });
    }

    /// Lets go of an apply whose answer will not come here: the tab went past `UNDO_THRESHOLD` to
    /// the on-disk path, where the confirm window and the write tell what happened.
    pub(super) fn pairs_disarmed(&mut self, doc: u64) {
        if self.pairs_win.ran == Some(doc) {
            self.pairs_win.ran = None;
        }
    }

    pub(super) fn pairs_window(&mut self, ctx: &egui::Context) {
        self.pairs_poll();
        if !self.pairs_win.open {
            return;
        }
        // The list is read again every frame, which is what a person editing it wants to see answer
        // at once: how many pairs it holds now, and what the line that does not read is missing.
        let (pairs, err) = match replace::pair_list(&self.pairs_win.list) {
            Ok(p) => (p.len(), None),
            Err(e) => (0, Some(e)),
        };
        self.pairs_win.error = err;
        self.pairs_win.pairs = pairs;
        let active = self.docs.get(self.active).map(|d| d.id).unwrap_or(0);
        if self.pairs_win.doc != active {
            self.pairs_win.doc = active;
            self.pairs_win.hits = None;
            self.pairs_win.answer = None;
            self.pairs_stop();
        }
        let counting = self.pairs_win.count.is_some();
        let editable = self.docs.get(self.active).is_some_and(|d| d.editable());
        // Whether the count still stands is a thing about the tab, not about the window.
        let stale = self
            .pairs_win
            .hits
            .is_some_and(|(v, _)| !self.docs.get(self.active).is_some_and(|d| d.version == v));
        let mut out = PairsEvent::default();
        let win = &mut self.pairs_win;
        egui::Window::new(tr("Replace with a list of pairs"))
            .id(egui::Id::new("pairs-win"))
            .open(&mut win.open)
            .collapsible(false)
            .resizable(true)
            .default_width(520.0)
            .show(ctx, |ui| {
                ui.label(tr("One pair a line: what to find, a tab or =>, then what to write. A line that starts with # is a note, and an empty line is a gap."));
                ui.add(
                    egui::TextEdit::multiline(&mut win.list)
                        .desired_rows(12)
                        .desired_width(f32::INFINITY)
                        .font(egui::TextStyle::Monospace),
                );
                ui.horizontal(|ui| {
                    ui.checkbox(&mut win.regex, tr("The finding is a pattern"));
                    ui.checkbox(&mut win.whole, tr("Whole word"));
                    ui.checkbox(&mut win.case, tr("Case sensitive"));
                });
                ui.horizontal(|ui| {
                    ui.checkbox(&mut win.keep, tr("Keep the case of each match"))
                        .on_hover_text(tr("Each line takes the case of the match it answered."));
                });
                ui.horizontal(|ui| match &win.error {
                    Some(e) => {
                        ui.colored_label(ui.style().visuals.error_fg_color, e.clone());
                    }
                    None => {
                        ui.label(trf("{n} pairs", &[("n", &win.pairs.to_string())]));
                    }
                });
                ui.horizontal(|ui| {
                    if counting {
                        if ui.button(tr("Stop")).clicked() {
                            out.stop = true;
                        }
                        ui.label(tr("Counting…"));
                    } else if ui
                        .add_enabled(
                            win.error.is_none(),
                            egui::Button::new(tr("Count the matches")),
                        )
                        .clicked()
                    {
                        out.count = true;
                    }
                    ui.separator();
                    if ui
                        .add_enabled(
                            editable && win.error.is_none() && !counting,
                            egui::Button::new(tr("Replace all")),
                        )
                        .clicked()
                    {
                        out.apply = true;
                    }
                });
                if let Some((_, n)) = win.hits {
                    ui.label(if stale {
                        tr("The document changed since the count; run it again.").to_string()
                    } else {
                        trf(
                            "{n} pairs, {m} matches",
                            &[("n", &win.pairs.to_string()), ("m", &n.to_string())],
                        )
                    });
                }
                if let Some(a) = &win.answer {
                    ui.label(a.clone());
                }
            });
        // The window's own close box was written through `win`, which cannot outlive the drawing.
        let open = win.open;
        if out.count {
            self.pairs_count();
        }
        if out.apply {
            self.pairs_apply();
        }
        if out.stop || !open {
            self.pairs_stop();
        }
    }
}

/// What the window asked for this frame, taken out of the borrow it was drawn under.
#[derive(Default)]
struct PairsEvent {
    count: bool,
    apply: bool,
    stop: bool,
}
