//! Keyboard macros: a run of text commands recorded once and played back as many times as the job
//! needs, which is what the function key of UltraEdit and EmEditor is for.
//!
//! Recording gathers the commands that change the text in front of the person — the operations of
//! Edit, of the menus of the selection and of the tools bar — and nothing else. A macro that
//! reopened a dialog would stop at the dialog and wait for an answer nobody means to give it, so
//! opening files, saving, comparing and the windows of the app stay out of the sequence.
//!
//! One play of the sequence is one undo step: the file comes back from a run of a dozen operations
//! with a single Ctrl+Z, the way it would from one operation.
//!
//! The steps run one at a time, each after the answer before it came back. An operation over the
//! text is done on a worker, and steps sent in the same frame would all answer the text as it stood
//! when they were sent — the document would take the first of them and refuse the rest as stale, so
//! a macro of two plays would have changed the file once.

use std::collections::VecDeque;

use egui::{Key, KeyboardShortcut, RichText};

use super::commands::{capture_modifiers, key_from_string, key_text, pressed_key, Cmd, Keymap};
use super::i18n::{tr, trf};
use super::VerilumeApp;

/// A macro the person kept (Edit → Macros → Save macro): a name and the commands it runs, in order.
#[derive(Clone, Debug, PartialEq)]
pub struct StoredMacro {
    pub name: String,
    pub steps: Vec<Cmd>,
}

/// The most steps one macro gathers. Recording is easy to leave on, and a sequence of a thousand
/// commands is not something anyone plays; gathering stops at the limit rather than growing past
/// the point where the macro is still something a person recognises.
pub const MAX_STEPS: usize = 1_000;

/// The most plays of one `Play macro`, counted by the field in the Macros submenu. A play runs on
/// the interface thread, so the count is kept where even the longest macro stays minutes rather
/// than hours.
pub const MAX_PLAYS: i32 = 1_000;

/// The recorder's own state: whether it gathers, what it gathered, how often a play repeats it and
/// the name typed for it.
#[derive(Clone, Debug)]
pub struct Recorder {
    /// Whether the commands run now belong to the macro being made.
    pub on: bool,
    /// The steps of the macro being made, in the order they were run.
    pub draft: Vec<Cmd>,
    /// Plays per `Play macro`.
    pub times: i32,
    /// The name typed in the submenu for the draft.
    pub name: String,
    /// Set while a sequence runs, so that playing does not record itself.
    playing: bool,
    /// The play in progress, which the app steps through one frame at a time in `tick_play`.
    run: Option<Run>,
    /// The macro whose key is being captured, by its name. While it is set the keys of the frame
    /// belong to the binding rather than to the commands, which is why the menu closes to ask.
    pub binding: Option<String>,
}

/// One play in progress. A step that changes the text is answered by a worker a frame or two later,
/// so the run keeps its place and waits: running the whole sequence in one frame would send every
/// step against the same text, and the document would take the first answer and refuse the rest as
/// stale — `2 times` would then be one play of the sequence, which is not what the field counts.
#[derive(Clone, Debug)]
struct Run {
    /// The steps of the macro, in the order they run.
    steps: Vec<Cmd>,
    /// Which step of `steps` comes next, wrapping at the end of the sequence.
    at: usize,
    /// The steps left on the tab playing now.
    left: usize,
    /// Plays per tab, for the notice at the end of the run.
    times: i32,
    /// The undo groups the tab had when its own run began.
    before: usize,
    /// The text operation the run waits an answer for, or None while it may take the next step.
    waiting: Option<u64>,
    /// The tabs still to take the run, in the order of the tab bar.
    queue: VecDeque<u64>,
    /// The tab the steps run on now, which the run switches the view to.
    doc: Option<u64>,
    /// The tab the person was on when the run began, which it returns to.
    home: Option<u64>,
    /// Tabs played and tabs passed over, for the notice of a run over the open files.
    played: usize,
    skipped: usize,
    /// Whether the run was asked of every tab rather than of the one in front.
    all: bool,
}

impl Run {
    fn new(steps: &[Cmd], times: i32, tabs: VecDeque<u64>, home: Option<u64>, all: bool) -> Self {
        Self {
            steps: steps.to_vec(),
            at: 0,
            left: 0,
            times,
            before: 0,
            waiting: None,
            queue: tabs,
            doc: None,
            home,
            played: 0,
            skipped: 0,
            all,
        }
    }

    /// The step to run now, or None when the tab is through its repeats.
    fn next(&mut self) -> Option<Cmd> {
        if self.left == 0 {
            return None;
        }
        let cmd = self.steps[self.at];
        self.at += 1;
        if self.at == self.steps.len() {
            self.at = 0;
        }
        self.left -= 1;
        Some(cmd)
    }
}

impl Default for Recorder {
    fn default() -> Self {
        Self {
            on: false,
            draft: Vec::new(),
            times: 1,
            name: String::new(),
            playing: false,
            run: None,
            binding: None,
        }
    }
}

impl Recorder {
    /// Whether a play is stepping through the document right now, which is the reason a second play or
    /// a recording waits for it: both would run against a text that is still being changed.
    pub fn playing(&self) -> bool {
        self.playing
    }

    /// Adds `cmd` to the draft when a recording runs, and says whether the step still fit. A
    /// command outside a macro, and every command while a sequence plays, is skipped quietly.
    pub(crate) fn gather(&mut self, cmd: Cmd) -> bool {
        if self.playing || !recordable(cmd) {
            return true;
        }
        if !self.on {
            return true;
        }
        if self.draft.len() >= MAX_STEPS {
            return false;
        }
        self.draft.push(cmd);
        true
    }
}

/// Whether `cmd` belongs in a macro: it changes the text of the document in front of the person and
/// asks nothing of them while it does. Every command that opens a window or a dialog, works on
/// files rather than on the text, or moves the view rather than the caret is left out, as are the
/// recorder's own commands and the ones of the clipboard.
pub fn recordable(cmd: Cmd) -> bool {
    matches!(
        cmd,
        Cmd::Text(_)
            | Cmd::SelectAll
            | Cmd::AddNextOccurrence
            | Cmd::DuplicateLine
            | Cmd::MoveLineUp
            | Cmd::MoveLineDown
            | Cmd::InsertLineAbove
            | Cmd::InsertLineBelow
            | Cmd::DeleteLine
            | Cmd::ToggleComment
    )
}

/// The steps of a macro read back from the settings file, with the commands another version does
/// not know left out, so that a file from a newer program still plays the steps it has in common
/// with this one.
pub fn from_ids(ids: &[String]) -> Vec<Cmd> {
    ids.iter()
        .filter_map(|id| Cmd::from_id(id))
        .filter(|c| recordable(*c))
        .collect()
}

/// A macro's steps as the settings file keeps them: command ids in order.
pub fn to_ids(steps: &[Cmd]) -> Vec<String> {
    steps.iter().map(|c| c.id()).collect()
}

/// Whether `k` may be the key of a macro: one of the function keys, or a key with Ctrl or Alt held.
/// Shift alone does not qualify, because it is the key a person holds to type a capital, and a bare
/// letter would be typed into the document instead of reaching the macro. The capture refuses such a
/// key and a binding read back from a settings file is dropped rather than honoured.
pub fn bindable(k: KeyboardShortcut) -> bool {
    let m = k.modifiers;
    if m.command || m.ctrl || m.alt {
        return true;
    }
    k.logical_key
        .name()
        .strip_prefix('F')
        .is_some_and(|n| n.parse::<u8>().is_ok_and(|i| (1..=35).contains(&i)))
}

/// The settings id a macro's key is kept under. No command wears the prefix, so a version that does
/// not know the feature drops the line instead of binding a key to nothing.
pub fn key_id(name: &str) -> String {
    format!("macro.{name}")
}

/// The macro a settings id binds, or None when the id names a command.
pub fn key_id_of(id: &str) -> Option<&str> {
    id.strip_prefix("macro.").filter(|n| !n.is_empty())
}

/// Routes one `key=` line of the settings file: to the keys of the macros when it names one, and to
/// the bindings of the commands otherwise. An unreadable binding, a key a macro cannot wear and an
/// id of another version are all left out, which is what a file from a newer program looks like.
pub fn bind_key(keymap: &mut Keymap, id: &str, value: &str) {
    let Some(k) = key_from_string(value) else {
        return;
    };
    match key_id_of(id) {
        Some(name) => {
            if let Some(k) = k.filter(|k| bindable(*k)) {
                keymap.macros.insert(name.to_string(), k);
            }
        }
        None => {
            if let Some(c) = Cmd::from_id(id) {
                keymap.changed.insert(c, k);
            }
        }
    }
}

/// What the Macros submenu asked for, done after its widgets let go of the app.
enum Act {
    Toggle,
    Play,
    Clear,
    Save(String),
    Times(i32),
    PlaySaved(usize),
    PlayAll,
    Delete(usize),
    Bind(String),
}

impl VerilumeApp {
    /// Edit → Macros → Record macro: starts the gathering, or stops it. A run stopped with nothing
    /// in it is forgotten, so a slip of the key leaves no empty macro behind.
    pub(crate) fn toggle_recording(&mut self) {
        let r = &mut self.macro_ui;
        if r.on {
            r.on = false;
            let steps = r.draft.len();
            let text = if steps == 0 {
                tr("The recording stopped with nothing in it.").to_string()
            } else {
                trf(
                    "Recorded {count} steps. Play them with F10, or keep them under a name.",
                    &[("count", &steps.to_string())],
                )
            };
            self.notify(text, None);
            return;
        }
        let can = self
            .docs
            .get(self.active)
            .is_some_and(|d| d.is_ready() && !d.read_only);
        if !can {
            self.notify(
                tr("Open a file to record a macro of the commands you run on it.").to_string(),
                None,
            );
            return;
        }
        r.on = true;
        r.draft.clear();
        self.notify(
            tr("Recording: every command that changes the text becomes a step of the macro.")
                .to_string(),
            None,
        );
    }

    /// Keeps the draft as a macro of that name, over the macro of that name if there was one.
    pub(crate) fn save_macro(&mut self, name: &str) {
        let name = name.trim().replace(['|', ';', '\n', '\r'], " ");
        let steps = self.macro_ui.draft.clone();
        if name.is_empty() || steps.is_empty() {
            return;
        }
        let m = StoredMacro {
            name: name.clone(),
            steps,
        };
        match self.settings.macros.iter_mut().find(|x| x.name == name) {
            Some(x) => *x = m,
            None => self.settings.macros.push(m),
        }
        self.persist_state();
        self.notify(
            trf("Saved the macro {name}.", &[("name", &name)]).to_string(),
            None,
        );
    }

    pub(crate) fn delete_macro(&mut self, i: usize) {
        if let Some(m) = self.settings.macros.get(i) {
            let name = m.name.clone();
            self.settings.macros.remove(i);
            self.keymap.macros.remove(&name);
            if self.macro_ui.binding.as_deref() == Some(name.as_str()) {
                self.macro_ui.binding = None;
            }
            self.persist_state();
        }
    }

    /// Edit → Macros → Bind a key: the next key the person presses becomes the key of this macro.
    /// The menu closes to ask, because a menu keeps its keys to itself and the app would never hear
    /// the one that is wanted.
    pub(crate) fn start_bind(&mut self, name: String) {
        self.macro_ui.binding = Some(name.clone());
        self.shortcuts_ui.capturing = None;
        self.notify(
            trf("Press the key for “{name}”.", &[("name", &name)]).to_string(),
            None,
        );
    }

    /// Takes the key a binding waits for, which the frame holds when nothing else wanted it. Called
    /// on every frame beside the stepping of a play, since the capture outlives the menu that began
    /// it and the shortcuts of the commands are held back while it runs.
    pub(crate) fn macro_capture(&mut self, ctx: &egui::Context) {
        let Some(name) = self.macro_ui.binding.clone() else {
            return;
        };
        let Some((key, m)) = pressed_key(ctx, &mut self.clip_keys) else {
            return;
        };
        if key == Key::Escape && m.is_none() {
            self.macro_ui.binding = None;
            return;
        }
        let norm = capture_modifiers(m);
        if matches!(key, Key::Backspace | Key::Delete) && !(norm.command || norm.alt) {
            // A key pressed at the prompt of a binding nobody wants means "leave it unbound", which
            // is the answer a person looks for when the menu asked for a key they meant to give
            // another macro.
            self.keymap.macros.remove(&name);
            self.macro_ui.binding = None;
            self.persist_state();
            self.notify(
                trf("“{name}” has no key of its own.", &[("name", &name)]).to_string(),
                None,
            );
            return;
        }
        let new = KeyboardShortcut::new(norm, key);
        if !bindable(new) {
            self.notify(
                tr("A macro key is a function key, or a key with Ctrl or Alt, so that typing still types.")
                    .to_string(),
                None,
            );
            return;
        }
        let owner = self.keymap.owner(new);
        if let Some(o) = owner {
            if o.fixed_key() {
                self.notify(
                    trf(
                        "{key} is used by “{cmd}”, which cannot be changed.",
                        &[("key", &key_text(new)), ("cmd", tr(o.label()))],
                    )
                    .to_string(),
                    None,
                );
                return;
            }
        }
        // The key gives way to the macro the way it gives way to another command, and the message
        // names whatever lost it, because a key that went quiet on its own is what a person cannot
        // find again.
        let lost = match owner {
            Some(o) => Some(tr(o.label()).to_string()),
            None => self.keymap.macro_owner(new).filter(|other| *other != name),
        };
        if let Some(o) = owner {
            self.keymap.changed.insert(o, None);
        }
        self.keymap.macros.insert(name.clone(), new);
        self.macro_ui.binding = None;
        self.persist_state();
        let text = key_text(new);
        let said = match lost {
            Some(other) => trf(
                "{key} was moved from “{cmd}”.",
                &[("key", &text), ("cmd", &other)],
            ),
            None => trf("{key} plays “{name}”.", &[("key", &text), ("name", &name)]),
        };
        self.notify(said, None);
    }

    /// Plays the macro whose key was pressed. The commands are matched before this runs, so a key
    /// that a command waits for — which a settings file from another machine can arrange — stays the
    /// command's, and the macro that is played is the one of the name it is kept under.
    pub(crate) fn macro_shortcuts(&mut self, ctx: &egui::Context) {
        if self.macro_ui.playing() {
            return;
        }
        let mut bound = self.keymap.macro_bindings();
        // More modifiers first, because egui matches a shortcut with extra modifiers held too:
        // Ctrl+Shift+F7 has to win over the Ctrl+F7 of another macro.
        let n = |m: egui::Modifiers| m.shift as u8 + m.alt as u8 + (m.command || m.ctrl) as u8;
        bound.sort_by_key(|(_, k)| std::cmp::Reverse(n(k.modifiers)));
        for (name, k) in bound {
            if self.keymap.owner(k).is_some() {
                continue;
            }
            let hit = self
                .clip_keys
                .take_shortcut(ctx, k.logical_key, k.modifiers, || {
                    ctx.input_mut(|i| i.consume_shortcut(&k))
                });
            if !hit {
                continue;
            }
            match self.settings.macros.iter().position(|m| m.name == name) {
                Some(i) => self.play_saved(ctx, i),
                None => {
                    // The macro is gone and only its key came back with the settings, so the key
                    // goes too rather than sitting on a name that plays nothing.
                    self.keymap.macros.remove(&name);
                    self.persist_state();
                }
            }
            return;
        }
    }

    /// Plays the draft, which is what F10 and the submenu's button do.
    pub(crate) fn play_draft(&mut self, ctx: &egui::Context) {
        let (steps, times) = (self.macro_ui.draft.clone(), self.macro_ui.times);
        self.play(ctx, &steps, times);
    }

    pub(crate) fn play_saved(&mut self, ctx: &egui::Context, i: usize) {
        let Some(m) = self.settings.macros.get(i).cloned() else {
            return;
        };
        self.play(ctx, &m.steps, 1);
    }

    /// Plays the draft on every tab that takes it, which is what the recorded run is for: the same
    /// operations on this file, the next one and the one after it. The count of plays in the submenu
    /// is kept per tab, so a tab gets the run of steps as many times as it says.
    pub(crate) fn play_all_tabs(&mut self, ctx: &egui::Context) {
        let (steps, times) = (self.macro_ui.draft.clone(), self.macro_ui.times);
        if steps.is_empty() || !(1..=MAX_PLAYS).contains(&times) || self.macro_ui.playing() {
            return;
        }
        let tabs: VecDeque<u64> = self
            .docs
            .iter()
            .filter(|d| d.editable())
            .map(|d| d.id)
            .collect();
        if tabs.len() < 2 {
            self.notify(
                tr("Two tabs that take edits are needed to play a macro on every tab.").to_string(),
                None,
            );
            return;
        }
        let home = self.docs.get(self.active).map(|d| d.id);
        self.macro_ui.playing = true;
        self.macro_ui.run = Some(Run::new(&steps, times, tabs, home, true));
        self.tick_play(ctx);
    }

    /// Runs `steps` in order, `times` over, as one undo step. A step whose own conditions are not
    /// met does nothing, as it would from the menu, and the run goes on with the next one.
    fn play(&mut self, ctx: &egui::Context, steps: &[Cmd], times: i32) {
        if steps.is_empty() || !(1..=MAX_PLAYS).contains(&times) {
            return;
        }
        // Playing while the recording runs would gather the play into the macro being made.
        if self.macro_ui.on {
            self.notify(
                tr("Stop the recording before playing the macro.").to_string(),
                None,
            );
            return;
        }
        // One play at a time: a second would run its steps against the text the first is changing.
        if self.macro_ui.playing {
            return;
        }
        if !self.docs.get(self.active).is_some_and(|d| d.editable()) {
            self.notify(
                tr("The document is read-only (Edit → Read-only).").to_string(),
                None,
            );
            return;
        }
        let id = self.docs[self.active].id;
        self.macro_ui.playing = true;
        self.macro_ui.run = Some(Run::new(steps, times, [id].into(), Some(id), false));
        self.tick_play(ctx);
    }

    /// Takes the play in progress as far as it comes without an answer from a worker, which for a
    /// macro of the whole-document operations is one step. Called on every frame, so the run ends on
    /// the frame its last answer lands; a macro of the steps that answer at once is through in the
    /// frame that asked for it.
    pub(crate) fn tick_play(&mut self, ctx: &egui::Context) {
        let Some(mut run) = self.macro_ui.run.take() else {
            return;
        };
        if let Some(job) = run.waiting {
            if self.text_landed < job {
                self.macro_ui.run = Some(run);
                return;
            }
            run.waiting = None;
        }
        let mut stopped = false;
        loop {
            let on_tab = run
                .doc
                .and_then(|id| self.docs.iter().position(|d| d.id == id));
            let i = match on_tab {
                Some(i) if run.left > 0 => i,
                // The tab is through its repeats, or was closed while the run went on, so the run
                // moves to the next one the queue holds.
                _ => {
                    if self.step_tab(&mut run) {
                        continue;
                    }
                    break;
                }
            };
            self.active = i;
            if !self.docs[i].editable() {
                // The file went away, turned read-only or began loading partway through the run, so
                // the run stops where it stands instead of claiming plays it did not make.
                stopped = true;
                break;
            }
            let Some(cmd) = run.next() else { continue };
            self.run(ctx, cmd);
            if self.text_job > self.text_landed {
                // The step reads and writes the text on a worker, so the one after it waits for the
                // document this leaves.
                run.waiting = Some(self.text_job);
                break;
            }
        }
        if !stopped && (run.waiting.is_some() || run.left > 0) {
            self.macro_ui.run = Some(run);
            return;
        }
        self.macro_ui.playing = false;
        // The last tab of a run is closed off by the step that found the queue empty, so only a run
        // that stopped with steps still on the tab it stands on is left to settle here.
        self.end_tab(&mut run, false);
        if let Some(h) = run
            .home
            .and_then(|id| self.docs.iter().position(|d| d.id == id))
        {
            // The person came back to the tab they were on, whichever one the run last touched.
            self.active = h;
        }
        let count = run.steps.len().to_string();
        let said = if run.all {
            let tabs = run.played.to_string();
            if run.skipped == 0 {
                trf(
                    "Played {count} steps on {tabs} tabs. One Ctrl+Z takes each run back.",
                    &[("count", &count), ("tabs", &tabs)],
                )
            } else {
                let all = (run.played + run.skipped).to_string();
                trf(
                    "Played {count} steps on {tabs} of {all} tabs; the rest could not take it. One Ctrl+Z takes each run back.",
                    &[("count", &count), ("tabs", &tabs), ("all", &all)],
                )
            }
        } else if run.played == 0 {
            // The one tab the run had took no step at all, which is what the play refused on.
            tr("The document is read-only (Edit → Read-only).").to_string()
        } else {
            trf(
                "Played {count} steps {times} times. One Ctrl+Z takes the run back.",
                &[("count", &count), ("times", &run.times.to_string())],
            )
        };
        self.notify(said, None);
    }

    /// Closes the run's place on the tab it was using: the steps it made there become one undo step,
    /// and the tab counts as played only when it took the whole of them.
    fn end_tab(&mut self, run: &mut Run, whole: bool) {
        let Some(id) = run.doc else { return };
        run.doc = None;
        if let Some(i) = self.docs.iter().position(|d| d.id == id) {
            let added = self.docs[i].undo.len().saturating_sub(run.before);
            self.docs[i].merge_undo(added);
        }
        if whole {
            run.played += 1;
        } else {
            run.skipped += 1;
        }
    }

    /// Moves the run onto the next tab of its queue: the tab it was on has its steps merged into one
    /// undo step, and a tab that was closed, turned read-only or is still loading is passed over
    /// rather than waited on. False when the queue holds nothing more, which ends the play.
    fn step_tab(&mut self, run: &mut Run) -> bool {
        self.end_tab(run, run.left == 0);
        run.left = 0;
        run.at = 0;
        while let Some(id) = run.queue.pop_front() {
            let Some(i) = self.docs.iter().position(|d| d.id == id) else {
                run.skipped += 1;
                continue;
            };
            if !self.docs[i].editable() {
                run.skipped += 1;
                continue;
            }
            run.doc = Some(id);
            run.before = self.docs[i].undo.len();
            run.left = run.steps.len() * run.times as usize;
            self.active = i;
            return true;
        }
        false
    }
    /// Edit → Macros: the recorder, the plays of the steps gathered, and the macros kept by name.
    pub(super) fn macros_menu(&mut self, ui: &mut egui::Ui) {
        ui.set_min_width(320.0);
        let recording = self.macro_ui.on;
        let playing = self.macro_ui.playing;
        let steps = self.macro_ui.draft.len();
        let mut times = self.macro_ui.times;
        let mut name = self.macro_ui.name.clone();
        let mut act = None;

        let record_label = if recording {
            tr("Stop recording")
        } else {
            tr("Record macro")
        };
        // The keys a person can bind to the two commands, shown as the menus show them.
        let rec_key = self.keymap.get(Cmd::MacroRecord).map(key_text);
        let play_key = self.keymap.get(Cmd::MacroPlay).map(key_text);
        let tip = if recording {
            tr("The steps run from now are added to the macro")
        } else {
            tr("Starts an empty macro and gathers the text commands run from here")
        };
        let mut b = egui::Button::new(record_label).selected(recording);
        if let Some(k) = rec_key {
            b = b.shortcut_text(k);
        }
        if ui
            .add_enabled(recording || !playing, b)
            .on_hover_text(tip)
            .clicked()
        {
            act = Some(Act::Toggle);
        }
        ui.label(trf(
            "The macro has {count} steps.",
            &[("count", &steps.to_string())],
        ));
        ui.horizontal(|ui| {
            let mut b = egui::Button::new(tr("Play macro"));
            if let Some(k) = play_key {
                b = b.shortcut_text(k);
            }
            if ui
                .add_enabled(steps > 0 && !recording && !playing, b)
                .on_hover_text(tr("Runs the steps once for each play counted here"))
                .clicked()
            {
                act = Some(Act::Play);
            }
            if ui
                .add(
                    egui::DragValue::new(&mut times)
                        .range(1..=MAX_PLAYS)
                        .speed(1),
                )
                .on_hover_text(tr("How many times one play runs the steps"))
                .changed()
            {
                act = Some(Act::Times(times.clamp(1, MAX_PLAYS)));
            }
            ui.label(tr("times"));
        });
        let tabs = self.docs.iter().filter(|d| d.editable()).count();
        if ui
            .add_enabled(
                steps > 0 && !recording && !playing && tabs > 1,
                egui::Button::new(tr("Play on every tab")),
            )
            .on_hover_text(tr(
                "Runs the steps on each tab that takes edits, as one undo step per tab",
            ))
            .clicked()
        {
            act = Some(Act::PlayAll);
        }
        if steps > 0
            && ui
                .button(tr("Forget the steps"))
                .on_hover_text(tr(
                    "Empties the macro without touching the macros kept by name",
                ))
                .clicked()
        {
            act = Some(Act::Clear);
        }
        ui.separator();
        ui.horizontal(|ui| {
            ui.add(
                egui::TextEdit::singleline(&mut name)
                    .desired_width(160.0)
                    .hint_text(tr("Name")),
            );
            let ok = !name.trim().is_empty() && steps > 0;
            if ui
                .add_enabled(ok, egui::Button::new(tr("Save macro")))
                .on_hover_text(tr(
                    "Keeps the steps under this name, over the macro of that name",
                ))
                .clicked()
            {
                act = Some(Act::Save(name.clone()));
            }
        });
        if !self.settings.macros.is_empty() {
            ui.separator();
            ui.label(tr("Kept macros"));
        }
        for (i, m) in self.settings.macros.iter().enumerate() {
            ui.horizontal(|ui| {
                let tip = m
                    .steps
                    .iter()
                    .map(|c| tr(c.label()))
                    .collect::<Vec<_>>()
                    .join(" → ");
                if ui
                    .button(tr("Play"))
                    .on_hover_text(RichText::new(tip).monospace())
                    .clicked()
                {
                    act = Some(Act::PlaySaved(i));
                }
                let name = m.name.clone();
                let bound = self.keymap.macros.get(&name).copied();
                let capturing = self.macro_ui.binding.as_deref() == Some(name.as_str());
                let shown = match (&bound, capturing) {
                    (_, true) => tr("press keys…").to_string(),
                    (Some(k), false) => key_text(*k),
                    (None, false) => tr("Bind a key").to_string(),
                };
                if ui
                    .add(egui::Button::new(RichText::new(shown).monospace()).selected(capturing))
                    .on_hover_text(tr(
                        "A key that plays this macro. Esc cancels the capture and Backspace takes the key away",
                    ))
                    .clicked()
                {
                    act = Some(Act::Bind(name.clone()));
                }
                if ui
                    .button(RichText::new("×"))
                    .on_hover_text(tr("Delete the macro"))
                    .clicked()
                {
                    act = Some(Act::Delete(i));
                }
                let count = m.steps.len();
                ui.label(trf(
                    "{name} ({count} steps)",
                    &[("name", &name), ("count", &count.to_string())],
                ));
            });
        }

        self.macro_ui.name = name;
        self.macro_ui.times = times;
        let Some(act) = act else { return };
        let ctx = ui.ctx().clone();
        match act {
            Act::Toggle => self.toggle_recording(),
            Act::Play => self.play_draft(&ctx),
            Act::PlayAll => self.play_all_tabs(&ctx),
            Act::Clear => self.macro_ui.draft.clear(),
            Act::Save(name) => self.save_macro(&name),
            Act::Times(n) => self.macro_ui.times = n,
            Act::PlaySaved(i) => {
                self.play_saved(&ctx, i);
                ui.close();
            }
            Act::Delete(i) => self.delete_macro(i),
            Act::Bind(name) => {
                self.start_bind(name);
                ui.close();
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use verilume::textops::Op;

    #[test]
    fn only_the_commands_that_change_the_text_are_gathered() {
        assert!(recordable(Cmd::Text(Op::SortAsc)));
        assert!(recordable(Cmd::SelectAll));
        assert!(recordable(Cmd::DeleteLine));
        // A dialog, a file, a view, the clipboard: none of them belong in a macro.
        for cmd in [
            Cmd::Open,
            Cmd::Save,
            Cmd::Compare,
            Cmd::Find,
            Cmd::Replace,
            Cmd::RunCommand,
            Cmd::WordWrap,
            Cmd::ZoomIn,
            Cmd::Undo,
            Cmd::Redo,
            Cmd::Cut,
            Cmd::Copy,
            Cmd::Paste,
            Cmd::MacroRecord,
            Cmd::MacroPlay,
            Cmd::MacroPlayAll,
        ] {
            assert!(!recordable(cmd), "{cmd:?} is not a step");
        }
        // Every command of the app is judged one way or the other, and the steps are a handful.
        let n = Cmd::all().filter(|c| recordable(*c)).count();
        assert!((20..60).contains(&n), "{n} recordable commands");
    }

    #[test]
    fn a_run_records_nothing_and_a_stopped_run_gathers_nothing() {
        let mut r = Recorder::default();
        // Off: the commands are the person's own, not the macro's.
        assert!(r.gather(Cmd::Text(Op::SortAsc)));
        assert!(r.draft.is_empty());
        r.on = true;
        assert!(r.gather(Cmd::Text(Op::SortAsc)));
        assert!(r.gather(Cmd::SelectAll));
        // A command outside the macro is skipped but is not a refusal.
        assert!(r.gather(Cmd::Save));
        assert_eq!(r.draft.len(), 2);
        // While a sequence plays nothing is gathered, so playing cannot lengthen the macro.
        r.playing = true;
        assert!(r.gather(Cmd::Text(Op::Reverse)));
        r.playing = false;
        assert_eq!(r.draft.len(), 2);
    }

    #[test]
    fn a_play_runs_the_steps_in_order_as_many_times_as_asked() {
        let run = |times: i32| {
            Run::new(
                &[Cmd::SelectAll, Cmd::DeleteLine],
                times,
                [1].into(),
                Some(1),
                false,
            )
        };
        let mut run = run(3);
        assert_eq!(run.left, 0, "the tab is taken by the step that opens it");
        let app_steps = |run: &mut Run| {
            run.left = run.steps.len() * run.times as usize;
            std::iter::from_fn(|| run.next())
                .take(4)
                .collect::<Vec<Cmd>>()
        };
        let got = app_steps(&mut run);
        assert_eq!(
            got,
            vec![
                Cmd::SelectAll,
                Cmd::DeleteLine,
                Cmd::SelectAll,
                Cmd::DeleteLine
            ]
        );
        assert_eq!(run.left, 2);
        assert!(run.next().is_some());
        assert!(run.next().is_some());
        assert_eq!(run.left, 0);
        assert!(run.next().is_none(), "a finished play takes no more steps");
    }

    #[test]
    fn a_run_over_tabs_opens_its_first_tab_before_it_takes_a_step() {
        // The queue is the tab bar's order, and a tab is opened onto its own count of plays rather
        // than sharing the one the run began with.
        let mut run = Run::new(
            &[Cmd::SelectAll, Cmd::DeleteLine],
            2,
            [7, 8, 9].into(),
            Some(7),
            true,
        );
        assert_eq!(run.queue.len(), 3);
        assert_eq!(run.played, 0);
        assert!(
            run.doc.is_none(),
            "the first step of the run opens the first tab"
        );
        assert_eq!(
            run.next(),
            None,
            "no tab is playing yet, so there is no step to run"
        );
    }

    #[test]
    fn a_macro_stops_growing_at_its_limit() {
        let mut r = Recorder {
            on: true,
            draft: vec![Cmd::SelectAll; MAX_STEPS],
            ..Default::default()
        };
        assert!(
            !r.gather(Cmd::Text(Op::Reverse)),
            "a full macro refuses a step"
        );
        assert_eq!(r.draft.len(), MAX_STEPS);
    }

    #[test]
    fn only_a_key_that_does_not_type_binds_a_macro() {
        let m = |mods: egui::Modifiers, k: Key| KeyboardShortcut::new(mods, k);
        let none = egui::Modifiers::NONE;
        assert!(bindable(m(none, Key::F7)), "a function key binds");
        assert!(bindable(m(none, Key::F24)));
        assert!(bindable(m(egui::Modifiers::CTRL, Key::J)));
        assert!(bindable(m(egui::Modifiers::ALT, Key::Num2)));
        // A bare letter, a digit and Shift+A are what a person types, so they bind nothing.
        for (mods, k) in [
            (none, Key::A),
            (none, Key::Num7),
            (none, Key::Slash),
            (egui::Modifiers::SHIFT, Key::A),
        ] {
            assert!(!bindable(m(mods, k)), "{mods:?}+{k:?} would eat typing");
        }
    }

    #[test]
    fn a_macro_key_line_is_not_a_command_key_line() {
        assert_eq!(key_id("Rev odd"), "macro.Rev odd");
        assert_eq!(key_id_of("macro.Rev odd"), Some("Rev odd"));
        // A command id, however it is spelled, never names a macro.
        assert_eq!(key_id_of("macro_record"), None);
        assert_eq!(key_id_of("text.reverse"), None);
        assert_eq!(key_id_of("macro."), None);
        assert_eq!(key_id_of("open"), None);
        let mut keymap = Keymap::default();
        bind_key(&mut keymap, "macro.Rev odd", "ctrl+shift+F7");
        bind_key(&mut keymap, &Cmd::MacroRecord.id(), "ctrl+F9");
        bind_key(&mut keymap, &Cmd::Undo.id(), "none");
        // A key a macro cannot wear, an id of another version and a binding that cannot be read are
        // all dropped rather than bound to nothing.
        bind_key(&mut keymap, "macro.Just A", "A");
        bind_key(&mut keymap, "no_such_command", "ctrl+J");
        bind_key(&mut keymap, "macro.Broken", "not a key");
        bind_key(&mut keymap, "macro.Gone", "none");
        assert_eq!(
            keymap.macro_bindings(),
            vec![(
                "Rev odd".to_string(),
                key_from_string("ctrl+shift+F7").unwrap().unwrap()
            )]
        );
        let mut got: Vec<String> = keymap.changed.keys().map(|c| c.id()).collect();
        got.sort();
        assert_eq!(got.len(), 2, "{got:?}");
        assert!(got.contains(&Cmd::MacroRecord.id()));
        // A removed binding is kept as the removal, which is how `none` survives the file.
        assert!(got.contains(&Cmd::Undo.id()));
        assert_eq!(keymap.changed[&Cmd::Undo], None);
    }

    #[test]
    fn steps_survive_the_settings_line() {
        let steps = vec![Cmd::SelectAll, Cmd::Text(Op::SortAsc), Cmd::DeleteLine];
        let ids = to_ids(&steps);
        assert_eq!(ids, ["select_all", "text.sortasc", "delete_line"]);
        assert_eq!(from_ids(&ids), steps);
        // A command of another version, and one that is not a step, are left out.
        let mixed: Vec<String> = ["select_all", "no_such_command", "open", "delete_line"]
            .iter()
            .map(|s| s.to_string())
            .collect();
        assert_eq!(from_ids(&mixed), vec![Cmd::SelectAll, Cmd::DeleteLine]);
        assert!(from_ids(&[]).is_empty());
    }
}
