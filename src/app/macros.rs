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

use egui::RichText;

use super::commands::{key_text, Cmd};
use super::i18n::{tr, trf};
use super::BigTextApp;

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
    /// The steps left in the play, counting its repeats.
    left: usize,
    /// Plays, for the notice at the end of the run.
    times: i32,
    /// The undo groups the document had when the play began.
    before: usize,
    /// The text operation the run waits an answer for, or None while it may take the next step.
    waiting: Option<u64>,
}

impl Run {
    fn new(steps: &[Cmd], times: i32, before: usize) -> Self {
        Self {
            steps: steps.to_vec(),
            at: 0,
            left: steps.len() * times as usize,
            times,
            before,
            waiting: None,
        }
    }

    /// The step to run now, or None when the play is through its repeats.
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

/// What the Macros submenu asked for, done after its widgets let go of the app.
enum Act {
    Toggle,
    Play,
    Clear,
    Save(String),
    Times(i32),
    PlaySaved(usize),
    Delete(usize),
}

impl BigTextApp {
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
        if i < self.settings.macros.len() {
            self.settings.macros.remove(i);
            self.persist_state();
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
        let before = self.docs[self.active].undo.len();
        self.macro_ui.playing = true;
        self.macro_ui.run = Some(Run::new(steps, times, before));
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
        while let Some(cmd) = run.next() {
            if !self.docs.get(self.active).is_some_and(|d| d.editable()) {
                // The file went away or turned read-only partway through, so the run stops where it
                // stands instead of claiming plays it did not make.
                stopped = true;
                break;
            }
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
        // The run's undo steps are the groups added since it began, however many a step of it made.
        if let Some(d) = self.docs.get_mut(self.active) {
            let added = d.undo.len().saturating_sub(run.before);
            d.merge_undo(added);
        }
        if stopped {
            return;
        }
        self.notify(
            trf(
                "Played {count} steps {times} times. One Ctrl+Z takes the run back.",
                &[
                    ("count", &run.steps.len().to_string()),
                    ("times", &run.times.to_string()),
                ],
            )
            .to_string(),
            None,
        );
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
                    &[("name", &m.name.clone()), ("count", &count.to_string())],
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
            Act::Clear => self.macro_ui.draft.clear(),
            Act::Save(name) => self.save_macro(&name),
            Act::Times(n) => self.macro_ui.times = n,
            Act::PlaySaved(i) => {
                self.play_saved(&ctx, i);
                ui.close();
            }
            Act::Delete(i) => self.delete_macro(i),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use bigtext::textops::Op;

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
        let mut run = Run::new(&[Cmd::SelectAll, Cmd::DeleteLine], 3, 0);
        assert_eq!(run.left, 6, "three plays of a macro of two steps");
        let got: Vec<Cmd> = std::iter::from_fn(|| run.next()).take(4).collect();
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
