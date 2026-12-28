//! File → Patch proposals…: the corrections an agent filed under the workspace's
//! `.verilume/proposals` folder, listed beside the records file each one speaks of. A proposal is
//! only a suggestion until a person opens it in the repair window, which previews the exact records
//! it would change and applies it through the same ledger an undo reads. Dismissing moves the pair
//! aside instead of deleting it, so a refused suggestion stays available for inspection.

use std::path::{Path, PathBuf};

use verilume::proposal::{self, Listing};

use super::i18n::{tr, trf};
use super::native_dialog;
use super::VerilumeApp;

/// What the window holds between frames: the workspace root the proposals are read from, and what
/// the last listing said.
#[derive(Default)]
pub struct ProposalsUi {
    pub open: bool,
    /// The workspace root whose `.verilume/proposals` folder is listed.
    pub root: Option<PathBuf>,
    pub listing: Listing,
    /// What the last scan said, kept on screen while the window is open.
    pub note: String,
}

fn state_label(state: proposal::State) -> &'static str {
    match state {
        proposal::State::Pending => tr("Pending"),
        proposal::State::Applied => tr("Applied"),
        proposal::State::Dismissed => tr("Dismissed"),
    }
}

fn proposal_group(
    w: &mut egui::Ui,
    p: &proposal::Entry,
    preview: &mut Option<String>,
    dismiss: &mut Option<String>,
) {
    w.group(|w| {
        w.horizontal(|w| {
            w.strong(&p.id);
            w.label(state_label(p.state));
            if p.state != proposal::State::Dismissed {
                if w.button(tr("Preview")).clicked() {
                    *preview = Some(p.id.clone());
                }
                if w.button(tr("Dismiss")).clicked() {
                    *dismiss = Some(p.id.clone());
                }
            }
            w.weak(&p.created);
        });
        w.label(trf("Records file: {file}", &[("file", &p.target)]));
        w.horizontal(|w| {
            w.label(tr("Key"));
            w.label(p.key.join(","));
            w.label(tr("Rows"));
            w.label(p.rows.to_string());
        });
        if let Some(applied) = &p.applied {
            w.horizontal(|w| {
                w.label(trf("Applied at {time}", &[("time", &applied.at)]));
                if let Some(ledger) = &applied.ledger {
                    w.weak(trf("Ledger: {file}", &[("file", ledger)]));
                }
            });
            if applied.undone {
                w.colored_label(
                    w.visuals().warn_fg_color,
                    tr("Undone: the records file no longer says what this proposal asked."),
                );
            }
        }
        if !p.reason.is_empty() {
            w.label(&p.reason);
        }
        w.weak(&p.patch);
    });
}

/// The workspace root a folder pick names. Picking the proposals folder itself is the same as
/// picking the workspace, because that is the place the command's copy speaks of.
pub(super) fn root_of_pick(picked: &Path) -> PathBuf {
    let here = Some(picked);
    let proposals = here.and_then(Path::file_name).and_then(|n| n.to_str()) == Some("proposals")
        && here
            .and_then(Path::parent)
            .and_then(Path::file_name)
            .and_then(|n| n.to_str())
            == Some(".verilume");
    if proposals {
        if let Some(root) = picked.parent().and_then(Path::parent) {
            return root.to_path_buf();
        }
    }
    picked.to_path_buf()
}

impl VerilumeApp {
    /// Opens the window on the workspace root in view, or the folder of the active document, and
    /// lists the proposals under it.
    pub(crate) fn open_proposals(&mut self) {
        let root = self
            .ws_win
            .root
            .as_ref()
            .filter(|p| p.is_dir())
            .cloned()
            .or_else(|| {
                self.docs
                    .get(self.active)
                    .and_then(|d| d.path.as_ref())
                    .and_then(|p| p.parent())
                    .filter(|p| p.is_dir())
                    .map(Path::to_path_buf)
            })
            .or_else(|| std::env::current_dir().ok())
            .unwrap_or_else(|| PathBuf::from("."));
        self.open_proposals_at(root);
    }

    /// Opens the window on one workspace root. Split from the picker so a folder, a workspace or a
    /// test reaches the same listing.
    pub(crate) fn open_proposals_at(&mut self, root: PathBuf) {
        let ui = &mut self.proposals;
        ui.open = true;
        ui.root = Some(root);
        ui.listing = Listing::default();
        ui.note.clear();
        self.proposals_scan();
    }

    /// Reads the proposals folder again and keeps what it found. A listing that refused says why in
    /// the window and in the toast, because an unsafe `.verilume` is not an empty folder.
    pub(crate) fn proposals_scan(&mut self) {
        let Some(root) = self.proposals.root.clone() else {
            return;
        };
        match proposal::list(&root) {
            Ok(listing) => {
                self.proposals.listing = listing;
                self.proposals.note.clear();
            }
            Err(e) => {
                self.proposals.listing = Listing::default();
                self.proposals.note = e.clone();
                self.error = Some(e);
            }
        }
    }

    fn choose_proposal_root(&mut self) {
        let Some(picked) = native_dialog::file()
            .set_title(tr("Choose folder…"))
            .pick_folder()
        else {
            return;
        };
        self.open_proposals_at(root_of_pick(&picked));
    }

    /// Opens a listed proposal's patch in the repair window under the key the proposal named, so a
    /// composite key previews the records the agent meant rather than the default `id`.
    pub(crate) fn preview_proposal(&mut self, id: &str) {
        let Some(root) = self.proposals.root.clone() else {
            return;
        };
        let Some(p) = self
            .proposals
            .listing
            .proposals
            .iter()
            .find(|p| p.id == id && p.state != proposal::State::Dismissed)
            .cloned()
        else {
            return;
        };
        let target = p.target_path(&root);
        let patch = root.join(proposal::DIR).join(&p.patch);
        self.open_repair_proposal(root, p.id.clone(), target, patch, &p.key);
    }

    /// Moves a dismissed proposal's metadata and patch aside, keeping both, and lists again.
    pub(crate) fn dismiss_proposal(&mut self, id: &str) {
        let Some(root) = self.proposals.root.clone() else {
            return;
        };
        match proposal::dismiss(&root, id) {
            Ok(()) => self.proposals_scan(),
            Err(e) => {
                self.proposals.note = e.clone();
                self.error = Some(e);
            }
        }
    }

    pub(super) fn proposals_window(&mut self, ctx: &egui::Context) {
        if !self.proposals.open {
            return;
        }
        let mut open = true;
        let mut choose = false;
        let mut refresh = false;
        let mut preview: Option<String> = None;
        let mut dismiss: Option<String> = None;
        let ui = &mut self.proposals;
        egui::Window::new(tr("Patch proposals…"))
            .open(&mut open)
            .default_size([760.0, 460.0])
            .resizable(true)
            .show(ctx, |w| {
                w.horizontal(|w| {
                    if w.button(tr("Choose folder…")).clicked() {
                        choose = true;
                    }
                    if w.button(tr("Refresh")).clicked() {
                        refresh = true;
                    }
                });
                if let Some(root) = &ui.root {
                    let shown = root.display().to_string();
                    w.label(trf("Root: {path}", &[("path", &shown)]));
                }
                if !ui.note.is_empty() {
                    let note = ui.note.clone();
                    w.label(note);
                }
                w.separator();
                if !ui.listing.proposals.is_empty() {
                    let counts = ui.listing.counts;
                    w.label(trf(
                        "Proposals: {pending} pending, {applied} applied, {dismissed} dismissed, {undone} undone",
                        &[
                            ("pending", &counts.pending.to_string()),
                            ("applied", &counts.applied.to_string()),
                            ("dismissed", &counts.dismissed.to_string()),
                            ("undone", &counts.undone.to_string()),
                        ],
                    ));
                }
                if ui.listing.proposals.is_empty() && ui.listing.problems.is_empty() {
                    w.label(tr("Nothing to list."));
                }
                let active: Vec<&proposal::Entry> = ui
                    .listing
                    .proposals
                    .iter()
                    .filter(|p| p.state != proposal::State::Dismissed)
                    .collect();
                let dismissed: Vec<&proposal::Entry> = ui
                    .listing
                    .proposals
                    .iter()
                    .filter(|p| p.state == proposal::State::Dismissed)
                    .collect();
                for p in active {
                    proposal_group(w, p, &mut preview, &mut dismiss);
                }
                if !dismissed.is_empty() {
                    if !ui.listing.proposals.is_empty()
                        && ui
                            .listing
                            .proposals
                            .iter()
                            .any(|p| p.state != proposal::State::Dismissed)
                    {
                        w.separator();
                    }
                    w.strong(tr("Dismissed proposals"));
                    for p in dismissed {
                        proposal_group(w, p, &mut preview, &mut dismiss);
                    }
                }
                for problem in &ui.listing.problems {
                    w.colored_label(w.visuals().warn_fg_color, problem);
                }
            });
        if !open {
            self.proposals.open = false;
        }
        if choose {
            self.choose_proposal_root();
        }
        if refresh {
            self.proposals_scan();
        }
        if let Some(id) = preview {
            self.preview_proposal(&id);
        }
        if let Some(id) = dismiss {
            self.dismiss_proposal(&id);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn picking_the_proposals_folder_names_the_workspace_it_sits_in() {
        let root = Path::new("work");
        assert_eq!(
            root_of_pick(&root.join(".verilume").join("proposals")),
            root
        );
        assert_eq!(root_of_pick(root), root);
    }
}
