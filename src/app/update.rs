//! Update check (from Help, and once a day when the user agreed to it) and the update dialog.
//! Nothing goes out on its own until the user answers the question asked at the first start.
//! The dialog shows the release notes first and installs only after the user agrees; "Skip this
//! version" keeps the automatic check from offering that version again.

use std::mem;
use std::path::PathBuf;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use egui::RichText;

use verilume::jobs::{self, human_bytes, CancelToken, Progress};
use verilume::update::{self, Block, Channel, Manager, Method, Span, Version};

use super::extras::Persisted;
use super::i18n::{tr, trf};
use super::{Msg, VerilumeApp};

/// Automatic checks run at most this often (seconds).
const CHECK_INTERVAL: u64 = 24 * 60 * 60;
/// The next try after an automatic check failed (offline, say).
const RETRY_AFTER: Duration = Duration::from_secs(60 * 60);

pub enum Event {
    Checked(Result<Option<Box<Offer>>, String>),
    Downloaded(Result<Pending, String>),
}

/// A newer release, ready to show.
pub struct Offer {
    version: Version,
    page: String,
    /// "What's new" of every release newer than the running one, newest first.
    notes: Vec<(Version, Vec<Block>)>,
    method: Method,
}

/// A downloaded update that takes effect when Verilume restarts.
pub enum Pending {
    /// The executable was replaced; a restart runs the new one.
    Replaced { version: Version, exe: PathBuf },
    /// The installer runs when Verilume exits.
    Installer { version: Version, setup: PathBuf },
}

#[derive(Default)]
enum Stage {
    #[default]
    Idle,
    /// The first start: may Verilume check on its own?
    Ask,
    /// A check the user asked for is running.
    Checking,
    Offer(Box<Offer>),
    Downloading {
        offer: Box<Offer>,
        progress: Progress,
        cancel: CancelToken,
    },
    /// `UpdateUi::pending` is set: restart now or later.
    Ready,
    UpToDate,
    Failed {
        title: &'static str,
        message: String,
    },
}

pub struct UpdateUi {
    stage: Stage,
    /// A check is running on a worker.
    running: bool,
    /// Check automatically (saved; only after the user said so).
    pub auto: bool,
    /// The user has chosen whether to check automatically (saved).
    pub asked: bool,
    /// The question was put off for this session (Escape).
    ask_later: bool,
    /// "Skip this version" (saved).
    pub skipped: Option<Version>,
    /// Which releases are offered: stable only (the default), or candidates too (saved).
    pub channel: Channel,
    /// Unix time of the last successful check (saved).
    pub last_check: u64,
    retry_at: Option<Instant>,
    pending: Option<Pending>,
    /// "Restart now" was chosen: on exit the update is applied and Verilume starts again.
    pub restart: bool,
}

impl Default for UpdateUi {
    fn default() -> Self {
        UpdateUi {
            stage: Stage::Idle,
            running: false,
            auto: false,
            asked: false,
            ask_later: false,
            skipped: None,
            channel: Channel::Stable,
            last_check: 0,
            retry_at: None,
            pending: None,
            restart: false,
        }
    }
}

impl UpdateUi {
    pub fn restore(&mut self, p: &Persisted) {
        // Settings from before the question: having turned the check off is an answer; having
        // left it on (the old default) is not.
        self.asked = p.update_asked.unwrap_or(p.update_check == Some(false));
        self.auto = self.asked && p.update_check.unwrap_or(false);
        self.skipped = p.skip_version.as_deref().and_then(Version::parse);
        self.channel = p.channel.unwrap_or(Channel::Stable);
        self.last_check = p.update_checked.unwrap_or(0);
    }

    pub fn dialog_open(&self) -> bool {
        !matches!(self.stage, Stage::Idle)
    }

    /// Self-test: the first start's question (the self-test never saves, so it is not asked).
    pub(crate) fn test_ask(&mut self) {
        self.stage = Stage::Ask;
    }

    /// Self-test: (asked, put off for this session, the question on screen).
    pub(crate) fn test_state(&self) -> (bool, bool, bool) {
        (self.asked, self.ask_later, matches!(self.stage, Stage::Ask))
    }

    /// Self-test: offers the next patch version, updated by `method`, with one note.
    pub(crate) fn test_offer(&mut self, method: Method) {
        let current = Version::current();
        let version = Version::new(current.major, current.minor, current.patch + 1);
        self.test_offer_at(method, version);
    }

    /// Self-test: offers a candidate the next patch release precedes, with one note.
    pub(crate) fn test_offer_candidate(&mut self, method: Method) {
        let current = Version::current();
        let version = Version::parse(&format!(
            "{}.{}.{}-beta.1",
            current.major,
            current.minor,
            current.patch + 1
        ))
        .unwrap_or(current);
        self.test_offer_at(method, version);
    }

    fn test_offer_at(&mut self, method: Method, version: Version) {
        // Long enough to reach the box's ceiling, which is the shape whose answer has to stay in the
        // window: a release with a dozen lines is what an update note really looks like.
        let long = (1..=12)
            .map(|i| {
                format!("- **Change number {i}**: what a line of release notes says about it, in a sentence or two about the thing the version now does.\n")
            })
            .collect::<String>();
        let notes = vec![(version.clone(), update::parse_notes(&long))];
        self.stage = Stage::Offer(Box::new(Offer {
            version,
            page: update::RELEASES_PAGE.into(),
            notes,
            method,
        }));
    }

    /// Self-test: the heading and notice the offer dialog shows.
    pub(crate) fn test_offer_text(&self) -> Option<(String, String)> {
        let Stage::Offer(o) = &self.stage else {
            return None;
        };
        Some((
            offer_heading(&o.version).to_owned(),
            candidate_notice(&o.version).unwrap_or_default().to_owned(),
        ))
    }

    /// Self-test: closes the dialog.
    pub(crate) fn test_close(&mut self) {
        self.stage = Stage::Idle;
    }

    /// Self-test: whether the dialog showing is the one offering a version.
    pub(crate) fn is_offering(&self) -> bool {
        matches!(self.stage, Stage::Offer(_))
    }
}

/// What the offer says to a copy a package manager installed: the sentence and the command.
fn package_hint(m: Manager) -> (String, &'static str) {
    let text = match m {
        Manager::Aur => tr("This copy was installed from the AUR. Update it with your AUR helper, for example:").to_owned(),
        Manager::Deb => tr("This copy was installed from the .deb package. Download the new package, then install it with:").to_owned(),
        Manager::Rpm | Manager::RpmZypper => tr("This copy was installed from the .rpm package. Download the new package, then install it with:").to_owned(),
        _ => trf("This copy was installed with {manager}. To update it, run:", &[("manager", m.name())]),
    };
    (text, m.command())
}

/// The offer's buttons besides "Remind me later" and "Skip": (Update now, Open download page).
fn offer_buttons(method: &Method) -> (bool, bool) {
    match method {
        Method::Replace { .. } | Method::Installer { .. } => (true, false),
        Method::Manual | Method::Package(Manager::Deb | Manager::Rpm | Manager::RpmZypper) => {
            (false, true)
        }
        Method::Package(_) => (false, false),
    }
}

/// Removes what an earlier update left behind (on a worker: it touches the file system).
pub fn cleanup_in_background() {
    jobs::spawn("update-cleanup", || {
        if let Ok(exe) = update::current_exe() {
            update::cleanup(&exe);
        }
    });
}

fn now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

fn find_update(channel: Channel) -> Result<Option<Box<Offer>>, String> {
    let releases = update::check_channel(Version::current(), channel)?;
    let Some(latest) = releases.first() else {
        return Ok(None);
    };
    let method = match update::current_exe() {
        Ok(exe) => update::method(latest, &exe),
        Err(_) => Method::Manual,
    };
    let notes = releases
        .iter()
        .map(|r| {
            (
                r.version.clone(),
                update::parse_notes(update::whats_new(&r.notes)),
            )
        })
        .collect();
    Ok(Some(Box::new(Offer {
        version: latest.version.clone(),
        page: latest.page.clone(),
        notes,
        method,
    })))
}

enum Action {
    Update,
    Close,
    Skip,
    Cancel,
    Restart,
    /// The answer to the first start's question.
    Auto(bool),
    Open(String),
    Copy(&'static str),
}

impl VerilumeApp {
    /// Starts the automatic check when it is due; called every frame.
    pub(super) fn update_tick(&mut self) {
        // A frame the person has not seen yet is no place for update business: the question and the
        // check both wait until the window has been painted, so neither a dialog nor a thread
        // spawned for a feed can be what holds a first screen. Development builds, benchmarks and
        // the self-test never check on their own.
        if self.first_frame.is_none() || !self.persist || cfg!(debug_assertions) {
            return;
        }
        let u = &self.update;
        // The first start asks before anything goes out.
        if !u.asked && !u.ask_later && !u.dialog_open() {
            self.update.stage = Stage::Ask;
            return;
        }
        if self.check_due() {
            self.check_for_updates(false);
        }
    }

    /// Whether the automatic check may go out now: a painted frame, an agreement to check, nothing
    /// already running or waiting for an answer, and the day since the last one come round. The
    /// request itself runs on a worker either way; this says whether the app asks for it.
    fn check_due(&self) -> bool {
        let u = &self.update;
        self.first_frame.is_some()
            && u.auto
            && self.persist
            && !u.running
            && u.pending.is_none()
            && !u.dialog_open()
            && u.retry_at.is_none_or(|t| Instant::now() >= t)
            && now().abs_diff(u.last_check) >= CHECK_INTERVAL
    }

    /// Help > Check for updates (`manual`: the dialog shows the answer, even "up to date"),
    /// or the automatic check.
    pub(super) fn check_for_updates(&mut self, manual: bool) {
        let u = &mut self.update;
        if manual {
            if u.pending.is_some() {
                u.stage = Stage::Ready;
                return;
            }
            u.stage = Stage::Checking;
        }
        if u.running {
            return;
        }
        u.running = true;
        let channel = u.channel;
        let (tx, waker) = (self.tx.clone(), self.waker.clone());
        jobs::spawn("update-check", move || {
            let _ = tx.send(Msg::Update(Event::Checked(find_update(channel))));
            waker();
        });
    }

    pub(super) fn on_update_event(&mut self, event: Event) {
        let u = &mut self.update;
        match event {
            Event::Checked(result) => {
                u.running = false;
                // The user is waiting for this answer (Help > Check for updates).
                let waiting = matches!(u.stage, Stage::Checking);
                match result {
                    Ok(found) => {
                        u.last_check = now();
                        u.retry_at = None;
                        match found {
                            Some(offer)
                                if waiting
                                    || (!u.dialog_open()
                                        && u.skipped.as_ref() != Some(&offer.version)) =>
                            {
                                u.stage = Stage::Offer(offer)
                            }
                            None if waiting => u.stage = Stage::UpToDate,
                            _ => {}
                        }
                        self.persist_state();
                    }
                    Err(message) => {
                        u.retry_at = Some(Instant::now() + RETRY_AFTER);
                        if waiting {
                            u.stage = Stage::Failed {
                                title: "Could not check for updates",
                                message,
                            };
                        }
                    }
                }
            }
            Event::Downloaded(result) => {
                if !matches!(u.stage, Stage::Downloading { .. }) {
                    return;
                }
                let Stage::Downloading { offer, cancel, .. } = mem::take(&mut u.stage) else {
                    return;
                };
                u.stage = match result {
                    Ok(p) => {
                        u.pending = Some(p);
                        Stage::Ready
                    }
                    Err(_) if cancel.is_cancelled() => Stage::Offer(offer),
                    Err(message) => Stage::Failed {
                        title: "The update failed",
                        message,
                    },
                };
            }
        }
    }

    fn start_update(&mut self) {
        let Stage::Offer(offer) = mem::take(&mut self.update.stage) else {
            return;
        };
        let (progress, cancel) = (Progress::default(), CancelToken::new());
        let (method, version) = (offer.method.clone(), offer.version.clone());
        let (p, c, tx, waker) = (
            progress.clone(),
            cancel.clone(),
            self.tx.clone(),
            self.waker.clone(),
        );
        jobs::spawn("update-download", move || {
            let result = match method {
                Method::Replace { asset, exe } => update::update_exe(&asset, &exe, &p, &c)
                    .map(|()| Pending::Replaced { version, exe }),
                Method::Installer { asset } => {
                    let setup = update::download_dir().join(&asset.name);
                    update::download(&asset, &setup, &p, &c)
                        .map(|()| Pending::Installer { version, setup })
                }
                Method::Package(_) | Method::Manual => {
                    Err(tr("This copy of Verilume cannot update itself.").into())
                }
            };
            let _ = tx.send(Msg::Update(Event::Downloaded(result)));
            waker();
        });
        self.update.stage = Stage::Downloading {
            offer,
            progress,
            cancel,
        };
    }

    /// On exit: runs the downloaded installer, or starts the new version after "Restart now".
    pub(super) fn apply_update_on_exit(&mut self) {
        let restart = self.update.restart;
        let Some(p) = self.update.pending.take() else {
            return;
        };
        if matches!(p, Pending::Replaced { .. }) && !restart {
            return;
        }
        // The new process restores this session: `on_exit` has written it already.
        let result = match &p {
            Pending::Replaced { exe, .. } => update::relaunch(exe),
            Pending::Installer { setup, .. } => update::run_installer(setup, restart),
        };
        if let Err(e) = result {
            // The window is gone by now.
            rfd::MessageDialog::new()
                .set_level(rfd::MessageLevel::Error)
                .set_title("Verilume")
                .set_description(trf(
                    "Could not start the update: {e}",
                    &[("e", &e.to_string())],
                ))
                .set_buttons(rfd::MessageButtons::Ok)
                .show();
        }
    }

    pub(super) fn update_dialog(&mut self, ctx: &egui::Context) {
        // Waits behind the other dialogs (unsaved changes, errors).
        if !self.update.dialog_open() || self.confirm.is_some() || self.error.is_some() {
            return;
        }
        let current = Version::current();
        let mut action = None;
        let u = &mut self.update;
        let auto = u.auto;
        let modal = egui::Modal::new(egui::Id::new("update")).show(ctx, |ui| {
            ui.set_width(560.0);
            match &u.stage {
                Stage::Idle => {}
                Stage::Ask => {
                    ui.heading(tr("Check for updates automatically?"));
                    ui.label(tr(
                        "Verilume can ask GitHub once a day whether a newer version is out. Only \
                         that request goes out, with Verilume's version; nothing about you or your \
                         files.",
                    ));
                    ui.add_space(4.0);
                    ui.weak(tr("Help → Check for updates… works either way, and the Help menu changes this choice later."));
                    ui.add_space(6.0);
                    ui.horizontal(|ui| {
                        if ui.button(RichText::new(tr("Check automatically")).strong()).clicked() {
                            action = Some(Action::Auto(true));
                        }
                        if ui.button(tr("Don't check")).clicked() {
                            action = Some(Action::Auto(false));
                        }
                    });
                }
                Stage::Checking => {
                    ui.horizontal(|ui| {
                        ui.spinner();
                        ui.label(tr("Checking for updates…"));
                    });
                    ui.add_space(6.0);
                    if ui.button(tr("Cancel")).clicked() {
                        action = Some(Action::Close);
                    }
                }
                Stage::Offer(o) => {
                    ui.heading(offer_heading(&o.version));
                    if let Some(note) = candidate_notice(&o.version) {
                        ui.label(RichText::new(note).strong());
                    }
                    ui.label(trf(
                        "Verilume {new} is available. You have {current}.",
                        &[
                            ("new", &o.version.to_string()),
                            ("current", &current.to_string()),
                        ],
                    ));
                    ui.add_space(6.0);
                    notes_ui(ui, o);
                    ui.add_space(6.0);
                    match &o.method {
                        Method::Package(m) => {
                            let (text, command) = package_hint(*m);
                            ui.label(text);
                            ui.horizontal(|ui| {
                                ui.code(command);
                                if ui.small_button(tr("Copy")).clicked() {
                                    action = Some(Action::Copy(command));
                                }
                            });
                        }
                        Method::Manual => {
                            ui.label(tr("This release has no download for your platform."));
                        }
                        Method::Replace { .. } | Method::Installer { .. } => {}
                    }
                    let (update_now, download_page) = offer_buttons(&o.method);
                    ui.horizontal(|ui| {
                        if update_now && ui.button(RichText::new(tr("Update now")).strong()).clicked() {
                            action = Some(Action::Update);
                        }
                        if download_page && ui.button(tr("Open download page")).clicked() {
                            action = Some(Action::Open(o.page.clone()));
                        }
                        if ui.button(tr("Remind me later")).clicked() {
                            action = Some(Action::Close);
                        }
                        if ui.button(tr("Skip this version")).clicked() {
                            action = Some(Action::Skip);
                        }
                    });
                    ui.add_space(2.0);
                    ui.checkbox(&mut u.auto, tr("Check for updates automatically"));
                }
                Stage::Downloading { offer, progress, cancel } => {
                    ui.heading(trf(
                        "Downloading Verilume {v}",
                        &[("v", &offer.version.to_string())],
                    ));
                    ui.add_space(6.0);
                    let text = trf("{done} of {total}", &[("done", &human_bytes(progress.done())), ("total", &human_bytes(progress.total()))]);
                    ui.add(egui::ProgressBar::new(progress.fraction()).text(text));
                    ui.add_space(6.0);
                    if cancel.is_cancelled() {
                        ui.add_enabled(false, egui::Button::new(tr("Cancelling…")));
                    } else if ui.button(tr("Cancel")).clicked() {
                        action = Some(Action::Cancel);
                    }
                    ui.ctx().request_repaint_after(Duration::from_millis(100));
                }
                Stage::Ready => {
                    let (version, text) = match &u.pending {
                        Some(Pending::Replaced { version, .. }) => {
                            (
                                version.clone(),
                                tr(
                                    "The new version starts the next time you open Verilume. \
                                     Restart now to switch to it; your open files reopen.",
                                ),
                            )
                        }
                        Some(Pending::Installer { version, .. }) => {
                            (
                                version.clone(),
                                tr(
                                    "The installer runs when Verilume closes. Restart now to \
                                     install it; Verilume then reopens with your files.",
                                ),
                            )
                        }
                        None => (current, ""),
                    };
                    ui.heading(trf("Verilume {v} is ready", &[("v", &version.to_string())]));
                    ui.label(text);
                    ui.add_space(6.0);
                    ui.horizontal(|ui| {
                        if ui.button(RichText::new(tr("Restart now")).strong()).clicked() {
                            action = Some(Action::Restart);
                        }
                        if ui.button(tr("Later")).clicked() {
                            action = Some(Action::Close);
                        }
                    });
                }
                Stage::UpToDate => {
                    ui.heading(tr("Verilume is up to date"));
                    ui.label(trf("You have the latest version, {v}.", &[("v", &current.to_string())]));
                    ui.add_space(6.0);
                    if ui.button(tr("OK")).clicked() {
                        action = Some(Action::Close);
                    }
                }
                Stage::Failed { title, message } => {
                    ui.heading(tr(title));
                    ui.label(message);
                    ui.add_space(6.0);
                    ui.horizontal(|ui| {
                        if ui.button(tr("Open download page")).clicked() {
                            action = Some(Action::Open(update::RELEASES_PAGE.into()));
                        }
                        if ui.button(tr("Close")).clicked() {
                            action = Some(Action::Close);
                        }
                    });
                }
            }
        });
        // Escape or a click outside: the same as "Remind me later" / "Later" / "Close"; the first
        // start's question comes back next time.
        if action.is_none() && modal.should_close() && !matches!(u.stage, Stage::Downloading { .. })
        {
            u.ask_later |= matches!(u.stage, Stage::Ask);
            action = Some(Action::Close);
        }
        if u.auto != auto {
            u.asked = true;
            self.persist_state();
        }
        match action {
            Some(Action::Update) => self.start_update(),
            Some(Action::Close) => self.update.stage = Stage::Idle,
            Some(Action::Skip) => {
                if let Stage::Offer(o) = mem::take(&mut self.update.stage) {
                    self.update.skipped = Some(o.version.clone());
                    self.persist_state();
                }
            }
            Some(Action::Cancel) => {
                if let Stage::Downloading { cancel, .. } = &self.update.stage {
                    cancel.cancel();
                }
            }
            Some(Action::Restart) => {
                if self.writes_in_progress() {
                    self.error = Some(
                        tr("A file is being saved. Restart Verilume when saving has finished.")
                            .into(),
                    );
                } else {
                    self.update.stage = Stage::Idle;
                    self.update.restart = true;
                    ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                }
            }
            Some(Action::Auto(on)) => {
                let u = &mut self.update;
                (u.auto, u.asked, u.stage) = (on, true, Stage::Idle);
                self.persist_state();
            }
            Some(Action::Open(url)) => {
                ctx.open_url(egui::OpenUrl::new_tab(url));
                self.update.stage = Stage::Idle;
            }
            Some(Action::Copy(text)) => ctx.copy_text(text.into()),
            None => {}
        }
    }
}

fn offer_heading(version: &Version) -> &'static str {
    if version.is_prerelease() {
        tr("Candidate build available")
    } else {
        tr("Update available")
    }
}

fn candidate_notice(version: &Version) -> Option<&'static str> {
    version
        .is_prerelease()
        .then(|| tr("This is a candidate build, not a stable release."))
}

fn notes_ui(ui: &mut egui::Ui, o: &Offer) {
    versions_ui(ui, &o.notes, 360.0, OFFER_CHROME);
    ui.hyperlink_to(tr("Full release notes on GitHub"), &o.page);
}

/// What the dialog after an update keeps for itself around the notes: the heading, the line saying
/// which version, the link under the notes and the row that answers. Measured as the points a box
/// of 360 points of notes comes to, of which the chrome is not notes.
pub(crate) const OFFER_CHROME: f32 = 210.0;

/// What the "what's new" dialog keeps for itself: the links under the notes and the row that closes
/// it, measured as the points a box of 420 points of notes comes to, of which the chrome is not
/// notes.
pub(crate) const WHATS_NEW_CHROME: f32 = 80.0;

/// "What's new in X.Y.Z" and its notes for each version, newest first, in a scrolling box that leaves
/// its dialog's own `chrome` points of the window, so that the row answering it stays where it shows.
pub(super) fn versions_ui(
    ui: &mut egui::Ui,
    notes: &[(Version, Vec<Block>)],
    max_height: f32,
    chrome: f32,
) {
    let tall = crate::app::dialog_room(ui.ctx(), chrome, max_height);
    egui::Frame::new()
        .fill(ui.visuals().extreme_bg_color)
        .corner_radius(4.0)
        .inner_margin(10.0)
        .show(ui, |ui| {
            egui::ScrollArea::vertical()
                // The dialog's own floor: a scroll area keeps 64 points of content unless it is told
                // otherwise, which a short window does not have.
                .min_scrolled_height(crate::app::DIALOG_TEXT_MIN)
                .max_height(tall)
                .auto_shrink([false, true])
                .show(ui, |ui| {
                    for (v, blocks) in notes {
                        ui.horizontal(|ui| {
                            ui.label(
                                RichText::new(trf("What's new in {v}", &[("v", &v.to_string())]))
                                    .strong()
                                    .size(16.0),
                            );
                            if v.is_prerelease() {
                                let colour = ui.visuals().warn_fg_color;
                                ui.label(
                                    RichText::new(tr("Candidate build")).strong().color(colour),
                                );
                            }
                        });
                        if blocks.is_empty() {
                            ui.weak(tr("No release notes."));
                        }
                        for b in blocks {
                            block_ui(ui, b);
                        }
                        ui.add_space(10.0);
                    }
                });
        });
}

pub(super) fn block_ui(ui: &mut egui::Ui, b: &Block) {
    match b {
        Block::Heading(spans) => {
            ui.add_space(4.0);
            spans_ui(ui, spans, true);
        }
        Block::Paragraph(spans) => spans_ui(ui, spans, false),
        Block::Item(depth, spans) => {
            // Numbered items carry their number in the text.
            let numbered = matches!(spans.first(), Some(Span::Text(t)) if t.split_once(". ").is_some_and(|(n, _)| !n.is_empty() && n.bytes().all(|b| b.is_ascii_digit())));
            ui.horizontal(|ui| {
                ui.add_space(4.0 + 16.0 * *depth as f32);
                if !numbered {
                    ui.label("•");
                }
                spans_ui(ui, spans, false);
            });
        }
        Block::Code(text) => {
            ui.label(RichText::new(text.trim_end()).monospace());
        }
    }
}

/// One wrapped paragraph of inline spans.
fn spans_ui(ui: &mut egui::Ui, spans: &[Span], strong: bool) {
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing.x = 0.0;
        for s in spans {
            match s {
                Span::Text(t) if strong => {
                    ui.label(RichText::new(t).strong());
                }
                Span::Text(t) => {
                    ui.label(t);
                }
                Span::Strong(t) => {
                    ui.label(RichText::new(t).strong());
                }
                Span::Strike(t) => {
                    let struck = RichText::new(t).strikethrough();
                    ui.label(if strong { struck.strong() } else { struck });
                }
                Span::Code(t) => {
                    ui.label(RichText::new(t).code());
                }
                Span::Link(t, url) => {
                    ui.hyperlink_to(t, url);
                }
            }
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_check_waits_for_a_frame_the_person_has_seen() {
        let mut app = crate::app::test_app();
        app.persist = true;
        app.update.asked = true;
        app.update.auto = true;
        // Everything the schedule asks for is in place except the painted frame.
        assert!(
            !app.check_due(),
            "the launch frame is for showing the document, not for going out"
        );
        app.first_frame = Some(std::time::Duration::from_millis(1));
        assert!(
            app.check_due(),
            "a frame the person has seen is open to the check"
        );
        app.update.running = true;
        assert!(
            !app.check_due(),
            "and only one check is in flight at a time"
        );
        app.update.running = false;
        app.update.pending = Some(Pending::Replaced {
            version: Version::parse("9.9.9").unwrap(),
            exe: PathBuf::from("/a/Verilume"),
        });
        assert!(
            !app.check_due(),
            "an answer waiting to be applied holds the next check too"
        );
    }

    #[test]
    fn checks_on_its_own_only_after_the_user_agreed() {
        let restored = |check: Option<bool>, asked: Option<bool>| {
            let mut u = UpdateUi::default();
            u.restore(&Persisted {
                update_check: check,
                update_asked: asked,
                ..Default::default()
            });
            (u.asked, u.auto)
        };
        // A first start, and settings saved before the question with the old default (on): ask.
        assert_eq!(restored(None, None), (false, false));
        assert_eq!(restored(Some(true), None), (false, false));
        // Turned off before the question: that is an answer.
        assert_eq!(restored(Some(false), None), (true, false));
        assert_eq!(restored(Some(true), Some(true)), (true, true));
        assert_eq!(restored(Some(false), Some(true)), (true, false));
    }

    #[test]
    fn a_package_managers_copy_is_told_its_command() {
        let (scoop, cmd) = package_hint(Manager::Scoop);
        assert_eq!(
            (scoop.as_str(), cmd),
            (
                "This copy was installed with Scoop. To update it, run:",
                "scoop update verilume"
            )
        );
        assert!(package_hint(Manager::Homebrew).0.contains("Homebrew"));
        assert!(package_hint(Manager::Deb)
            .0
            .contains("Download the new package"));
        assert!(package_hint(Manager::Rpm).0.contains(".rpm package"));
        let (suse, cmd) = package_hint(Manager::RpmZypper);
        assert!(suse.contains(".rpm package") && cmd.starts_with("sudo zypper install"));
        assert!(package_hint(Manager::Aur).0.contains("AUR helper"));
        // Only a copy Verilume can replace gets "Update now"; the .deb gets the download page.
        let asset = update::Asset {
            name: "verilume-linux-x64.AppImage".into(),
            url: String::new(),
            size: 1,
            sha256: None,
            signature: None,
        };
        assert_eq!(
            offer_buttons(&Method::Replace {
                asset: asset.clone(),
                exe: PathBuf::from("/a/b.AppImage")
            }),
            (true, false)
        );
        assert_eq!(offer_buttons(&Method::Installer { asset }), (true, false));
        assert_eq!(
            offer_buttons(&Method::Package(Manager::Scoop)),
            (false, false)
        );
        assert_eq!(offer_buttons(&Method::Package(Manager::Deb)), (false, true));
        assert_eq!(offer_buttons(&Method::Package(Manager::Rpm)), (false, true));
        assert_eq!(
            offer_buttons(&Method::Package(Manager::RpmZypper)),
            (false, true)
        );
        assert_eq!(offer_buttons(&Method::Manual), (false, true));
    }
}
