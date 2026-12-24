//! The batch entry on the workspace selection: what the chosen rows would do, said before any of
//! it happens. WS-5 asks for the skeleton "selection, plan preview, run" rather than a button that
//! acts on a single click, because the same block later carries the write side (replace, rename,
//! dupes) and a person should meet one shape twice rather than two shapes once.
//!
//! Nothing here reads, writes or renames a file on its own. Opening is handed to
//! `VerilumeApp::open_path`, the same entry a tab, a drag-drop and the command line all arrive by,
//! so an archive member and a plain text file keep the handling they already have.

use std::path::PathBuf;

use super::filter_panel::fmt_count;
use super::i18n::{tr, trf};
use super::VerilumeApp;

/// Files one plan opens as tabs. Each file takes a tab and its own reading worker, so a folder of a
/// million names must not reach the tab strip whole. The preview names how many it leaves out
/// instead of quietly opening a subset: a person who chose two hundred files and got fifty tabs has
/// to know which of the two they are looking at.
pub(crate) const OPEN_CAP: usize = 50;

/// What a plan does. The write side of WS-5 adds an arm here rather than a second dialog, so the
/// preview, the cap and the discard read the same way for every action.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Action {
    /// Open the chosen files as tabs, capped at `OPEN_CAP`.
    Open,
}

/// A plan that was built and shown but not run. The paths are resolved when the person asks for the
/// plan, so the list on screen and the list that runs are the same list even if the manifest is
/// read again in between.
pub(crate) struct Pending {
    pub action: Action,
    /// Every chosen file, in the order it was chosen.
    pub paths: Vec<PathBuf>,
    /// How many of `paths` the cap will not reach.
    pub left_out: usize,
}

impl Pending {
    /// The files this plan actually touches: the whole choice when no cap bit, or its head.
    pub(crate) fn taking(&self) -> &[PathBuf] {
        &self.paths[..self.paths.len() - self.left_out]
    }
}

impl VerilumeApp {
    /// The absolute path each chosen row names, joined through the manifest's own root. A row index
    /// the list no longer holds is skipped rather than guessed at, so a choice cannot resolve
    /// against a folder that a later read swapped in.
    pub(crate) fn workspace_selection_paths(&self) -> Vec<PathBuf> {
        let Some(root) = self.ws_win.root.as_ref() else {
            return Vec::new();
        };
        self.ws_win
            .sel
            .iter()
            .filter_map(|i| self.ws_win.rows.get(*i))
            .map(|r| root.join(&r.path))
            .collect()
    }

    /// Bytes the chosen rows report, added so wide that a folder too large for `u64` still answers
    /// with the largest number it can rather than wrapping into a small one.
    pub(crate) fn workspace_selection_bytes(&self) -> u64 {
        self.ws_win
            .sel
            .iter()
            .filter_map(|i| self.ws_win.rows.get(*i))
            .fold(0u64, |acc, r| acc.saturating_add(r.size))
    }

    /// Builds the open plan for the current choice: resolve every chosen row, then measure the
    /// choice against `OPEN_CAP` so the preview can name what will be left out. An empty choice is
    /// refused here rather than by opening nothing, which is the difference between a plan and a
    /// button that silently did nothing.
    pub(crate) fn plan_workspace_open(&mut self) {
        let paths = self.workspace_selection_paths();
        if paths.is_empty() {
            self.ws_win.error = Some(tr("Choose rows first, then ask for a plan.").into());
            self.ws_win.plan = None;
            return;
        }
        self.ws_win.error = None;
        let left_out = paths.len().saturating_sub(OPEN_CAP);
        self.ws_win.plan = Some(Pending {
            action: Action::Open,
            paths,
            left_out,
        });
    }

    /// Runs the plan the person agreed to, through the app's one entry for a file.
    pub(crate) fn apply_workspace_plan(&mut self) {
        let Some(pending) = self.ws_win.plan.take() else {
            return;
        };
        for p in pending.taking() {
            self.open_path(p.clone());
        }
    }

    /// Forgets the plan without running it. The choice itself stays, so a person can change the
    /// rows and ask again instead of starting over.
    pub(crate) fn discard_workspace_plan(&mut self) {
        self.ws_win.plan = None;
    }

    /// The preview block: what the plan does, how far it reaches, and the two ways out of it. Drawn
    /// only while a plan is pending, so there is no empty panel inviting a dead click.
    pub(crate) fn workspace_plan_block(&mut self, ui: &mut egui::Ui) {
        let Some(pending) = self.ws_win.plan.as_ref() else {
            return;
        };
        // Read everything the block shows before it is drawn: the borrow of the plan has to end
        // here, because the buttons at the bottom of it take the plan back out again.
        let Action::Open = pending.action;
        let taking = pending.taking().len();
        let chosen = pending.paths.len();
        let left_out = pending.left_out;
        let names: Vec<String> = pending
            .taking()
            .iter()
            .take(6)
            .map(|p| {
                p.file_name()
                    .map(|s| s.to_string_lossy().into_owned())
                    .unwrap_or_else(|| p.display().to_string())
            })
            .collect();
        let hidden = taking - names.len();
        ui.group(|ui| {
            ui.label(trf(
                "Plan: open {n} files as tabs.",
                &[("n", &fmt_count(taking as u64))],
            ));
            // Only a choice the cap actually cut gets the sentence about what it leaves out, so an
            // ordinary plan does not spend a line saying nothing was skipped.
            if left_out > 0 {
                ui.weak(trf(
                    "Opens {kept} of {chosen} chosen files. {left} are left out: one plan \
                     opens at most {cap} tabs.",
                    &[
                        ("kept", &fmt_count(taking as u64)),
                        ("chosen", &fmt_count(chosen as u64)),
                        ("left", &fmt_count(left_out as u64)),
                        ("cap", &fmt_count(OPEN_CAP as u64)),
                    ],
                ));
            }
            for n in &names {
                ui.weak(egui::RichText::new(n).monospace());
            }
            if hidden > 0 {
                ui.weak(trf(
                    "{n} more names not shown here.",
                    &[("n", &fmt_count(hidden as u64))],
                ));
            }
            let mut apply = false;
            let mut discard = false;
            ui.horizontal(|ui| {
                if ui.button(tr("Apply")).clicked() {
                    apply = true;
                }
                if ui.button(tr("Discard")).clicked() {
                    discard = true;
                }
            });
            if apply {
                self.apply_workspace_plan();
            } else if discard {
                self.discard_workspace_plan();
            }
        });
    }

    /// One line about the choice, so a person can see what a plan would cover before asking for it.
    /// The count and the bytes come from the rows as the last read left them, which is the same
    /// figure the list shows.
    pub(crate) fn workspace_selection_note(&self) -> String {
        let chosen = self.ws_win.sel.len();
        if chosen == 0 {
            return String::new();
        }
        let held = self.workspace_selection_paths().len();
        let bytes = verilume::jobs::human_bytes(self.workspace_selection_bytes());
        if held == chosen {
            return trf(
                "{n} rows chosen, {bytes} together.",
                &[("n", &fmt_count(chosen as u64)), ("bytes", &bytes)],
            );
        }
        trf(
            "{n} rows chosen, {bytes} together; {held} still name a file in this list.",
            &[
                ("n", &fmt_count(chosen as u64)),
                ("bytes", &bytes),
                ("held", &fmt_count(held as u64)),
            ],
        )
    }
}
