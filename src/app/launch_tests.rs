//! What a start that read the settings file must have done — and must not have done — by the time
//! the first frame is painted. These tests plant a profile rather than writing one, so they take a
//! person's launch path without touching a person's file.

use std::time::Instant;

use verilume::logformat;
use verilume::startup::Stage;

use super::extras::Persisted;
use super::theme::{CodeTheme, Theme};
use super::{AfterPaint, StartOptions, Startup, VerilumeApp};

/// A profile planted from a settings file is on the screen in the frame the window first draws: the
/// scale and the theme are in the context before the constructor returns, the journal folder is
/// queued rather than opened, and the saved log formats arrive with none of them compiled.
#[test]
fn a_returning_start_shows_its_look_and_defers_its_housekeeping() {
    let ctx = egui::Context::default();
    let cc = eframe::CreationContext::_new_kittest(ctx.clone());
    // What the panel saves: an interface scale, a theme that is not the built-in one, and log
    // formats whose expressions each cost a compile.
    let formats: Vec<(String, String)> = (0..600)
        .map(|i| {
            (
                format!("App {i}"),
                format!(r"^(?P<time{i}>\S+ \S+) (?P<lvl{i}>\w+) (?P<msg{i}>.*)"),
            )
        })
        .collect();
    let planted = formats.len() as u64;
    let paid = logformat::custom_format_compiles();
    let p = Persisted {
        loaded: true,
        scale: Some(150),
        theme: Some(Theme::Light),
        code_theme: Some(CodeTheme::Monokai),
        recovery: Some(true),
        index_cache: Some(false),
        log_formats: formats.clone(),
        ..Default::default()
    };
    let mut app = VerilumeApp::new(
        &cc,
        StartOptions::default(),
        Instant::now(),
        Startup::Planted(Box::new(p.clone())),
    );
    // egui takes a zoom set between passes at the start of the next one, so the scale a frame
    // paints with is readable only once that frame's pass has run — one pass is the claim. The pass
    // wants its fonts uploaded; nothing here uploads them.
    let frame = || ctx.run_ui(egui::RawInput::default(), |_| {}).textures_delta;
    frame().clear();
    // The visual subset is applied inside the constructor, so frame one is drawn in it.
    assert!(
        (ctx.zoom_factor() - 1.5).abs() < 0.01,
        "the saved scale is on the context, not on the next frame"
    );
    assert_eq!(
        super::theme::shown(&ctx),
        Theme::Light,
        "the saved theme is what frame one shows"
    );
    // A second frame changes nothing of the look: a visual setting moved after paint shows
    // here as a restyle between the two, which is the defect the requirement names.
    let (scale, theme) = (ctx.zoom_factor(), super::theme::shown(&ctx));
    frame().clear();
    assert_eq!(
        (ctx.zoom_factor(), super::theme::shown(&ctx)),
        (scale, theme),
        "frame two draws in the look frame one had"
    );
    assert_eq!(app.settings.scale, 150);
    assert_eq!(app.settings.theme, Theme::Light);
    assert_eq!(app.settings.code_theme, CodeTheme::Monokai);
    assert!(
        app.startup.elapsed(Stage::SettingsLoaded).is_some(),
        "the read is on the launch clock"
    );
    // The journal folder is handed to a later frame: no directory, lock file or listing was needed
    // to paint the window.
    assert!(
        app.recovery.dir.is_none(),
        "the constructor opened no journal folder"
    );
    assert!(
        app.recovery.enabled,
        "the saved setting to keep a journal is taken"
    );
    // The update business is frame-path work, so a start that has painted nothing has asked nothing
    // and shown nothing: no consent dialog and no feed can be why a first screen is slow or blank.
    assert!(
        app.first_frame.is_none() && !app.update.dialog_open(),
        "the launch asked the update question before it had a painted frame"
    );
    // Whatever the platform resolves for the folder, it arrives as queued work rather than as
    // a done fact.
    for step in &app.after_paint {
        assert!(
            matches!(step, AfterPaint::Recovery(_)),
            "only the journal folder is handed over"
        );
    }
    // The saved expressions reached the readers that need them, and the start paid nothing for
    // them: the 341 ms a heavy profile used to spend before its first frame.
    assert_eq!(app.settings.log_formats.len() as u64, planted);
    assert_eq!(
        logformat::custom_formats_lines().len() as u64,
        planted,
        "the start hands its formats over as saved"
    );
    assert_eq!(
        logformat::custom_format_compiles() - paid,
        0,
        "the start compiled none of them"
    );
    let asked = logformat::custom_formats();
    assert_eq!(
        asked.len() as u64,
        planted,
        "the first reader compiles them all, so none is lost to the deferral"
    );
    assert_eq!(
        logformat::custom_format_compiles() - paid,
        planted,
        "and it is that reader that pays, once"
    );
    // What the handover actually does must not change what the person has already seen. The folder
    // is swapped for a throwaway one first: a test has no business opening a person's journal.
    let dir = tempfile::tempdir().unwrap();
    for step in &mut app.after_paint {
        let AfterPaint::Recovery(known) = step;
        *known = dir.path().to_path_buf();
    }
    app.run_after_paint();
    frame().clear();
    assert_eq!(
        (ctx.zoom_factor(), super::theme::shown(&ctx)),
        (scale, theme),
        "the work handed past the first frame restyled the window"
    );
    assert!(app.after_paint.is_empty(), "the handover runs once");
    assert_eq!(
        app.recovery.dir.as_deref(),
        Some(dir.path()),
        "and the journal opens after the frame the person saw"
    );
    // A profile that saves nothing leaves the readers holding nothing, which an empty saved list
    // says for itself once it has been asked about.
    let bare = Persisted {
        log_formats: Vec::new(),
        ..p
    };
    let plain = VerilumeApp::new(
        &cc,
        StartOptions::default(),
        Instant::now(),
        Startup::Planted(Box::new(bare)),
    );
    assert!(
        logformat::custom_formats_lines().is_empty(),
        "no saved format reaches a reader that never had one"
    );
    assert_eq!(plain.settings.scale, 150);
}

/// A start that read nothing has nothing to defer and nothing to hand over, and the hand-off runs
/// once: a frame cannot pay for the same folder twice.
#[test]
fn a_fresh_start_queues_no_folder() {
    let mut app = super::test_app();
    assert!(app.after_paint.is_empty());
    assert!(app.recovery.dir.is_none());
    let dir = tempfile::tempdir().unwrap();
    app.after_paint
        .push_back(AfterPaint::Recovery(dir.path().to_path_buf()));
    app.run_after_paint();
    assert_eq!(app.recovery.dir.as_deref(), Some(dir.path()));
    assert!(app.after_paint.is_empty());
    app.run_after_paint();
}

/// Finder-first: a fresh start lands in the two-folder browser, not the editor welcome. The view
/// mode is runtime state defaulting to on, so the backing untitled buffer is covered by the panes.
#[test]
fn a_fresh_start_shows_the_file_workspace() {
    let app = super::test_app();
    assert!(app.file_ws.visible, "a fresh start shows the browser");
    assert!(
        app.docs[app.active].path.is_none(),
        "a backing untitled buffer"
    );
}

/// Opening a file is the single editor transition: the browser gives way to the editor, and the
/// toggle brings the browser back without losing the document.
#[test]
fn opening_a_file_leaves_the_browser_for_the_editor() {
    let mut app = super::test_app();
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("a.txt");
    std::fs::write(&file, "a\n").unwrap();
    assert!(app.file_ws.visible);
    app.open_path(file.clone());
    assert!(!app.file_ws.visible, "opening a file shows the editor");
    assert!(app.docs[app.active].path.is_some());
    app.toggle_workspace();
    assert!(app.file_ws.visible, "the toggle returns to the browser");
    assert_eq!(
        app.docs.len(),
        1,
        "the document stays open behind the browser"
    );
}

/// An archive member opens through its own branch of the funnel and still lands in the editor.
#[test]
fn opening_an_archive_member_shows_the_editor() {
    let mut app = super::test_app();
    app.open_path_member(
        std::path::PathBuf::from("/x/a.zip"),
        Some("inner.txt".into()),
    );
    assert!(!app.file_ws.visible);
    assert_eq!(app.docs[app.active].member.as_deref(), Some("inner.txt"));
}

/// Raw bytes of an archive open through their own branch and still land in the editor.
#[test]
fn opening_raw_archive_bytes_shows_the_editor() {
    let mut app = super::test_app();
    let dir = tempfile::tempdir().unwrap();
    let zip = dir.path().join("a.zip");
    // An empty-zip end-of-central-directory record is enough for the archive sniff.
    std::fs::write(&zip, b"PK\x05\x06").unwrap();
    app.open_path_raw(zip);
    assert!(!app.file_ws.visible);
    assert!(app.docs[app.active].raw);
}

/// An investigation case opens in its own window: this window keeps the view it had.
#[test]
fn opening_a_case_keeps_this_windows_view() {
    let mut app = super::test_app();
    let dir = tempfile::tempdir().unwrap();
    let case = dir.path().join("c.verilume-case");
    std::fs::write(&case, "{}").unwrap();
    assert!(app.file_ws.visible);
    app.open_path(case);
    assert!(
        app.file_ws.visible,
        "a case does not flip this window to the editor"
    );
    assert!(app.case.open);
}

/// A new untitled buffer is for typing, so it opens in the editor even from the browser.
#[test]
fn a_new_buffer_opens_in_the_editor() {
    let mut app = super::test_app();
    assert!(app.file_ws.visible);
    let ctx = egui::Context::default();
    app.run(&ctx, super::commands::Cmd::New);
    assert!(!app.file_ws.visible, "New shows the editor");
    assert!(app.docs[app.active].path.is_none());
}

/// Closing the last document returns to the browser home rather than a blank welcome.
#[test]
fn closing_the_last_document_returns_to_the_browser() {
    let mut app = super::test_app();
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("a.txt");
    std::fs::write(&file, "a\n").unwrap();
    app.open_path(file);
    assert!(!app.file_ws.visible);
    let id = app.docs[app.active].id;
    app.close_tab(id, true);
    assert!(
        app.file_ws.visible,
        "closing the last file returns to the browser"
    );
    assert_eq!(app.docs.len(), 1);
    assert!(app.docs[0].path.is_none());
}

/// The toggle flips the central view both ways.
#[test]
fn the_toggle_flips_between_browser_and_editor() {
    let mut app = super::test_app();
    assert!(app.file_ws.visible);
    app.toggle_workspace();
    assert!(!app.file_ws.visible);
    app.toggle_workspace();
    assert!(app.file_ws.visible);
}
