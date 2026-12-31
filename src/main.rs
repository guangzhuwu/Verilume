//! Verilume desktop application entry point.
#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]

mod app;
mod bench_ui;
mod cli;
mod instance;
mod menus;
#[cfg(target_os = "macos")]
mod open_docs;
mod self_test;
#[cfg(target_os = "linux")]
mod startup_notify;
mod view;

use std::path::PathBuf;
use std::time::Instant;

/// Shows a message on the console and, in a Windows release build (which has no console), in a
/// dialog.
fn tell(title: &str, text: &str, error: bool) {
    if error {
        eprintln!("{text}");
    } else {
        println!("{text}");
    }
    if cfg!(all(windows, not(debug_assertions))) {
        rfd::MessageDialog::new()
            .set_level(if error {
                rfd::MessageLevel::Error
            } else {
                rfd::MessageLevel::Info
            })
            .set_title(title)
            .set_description(text)
            .set_buttons(rfd::MessageButtons::Ok)
            .show();
    }
}

/// Copies standard input into a temporary file on a thread and returns the file, which the
/// editor then follows as it grows.
fn stdin_to_temp() -> std::io::Result<PathBuf> {
    let dir = verilume::decompress::temp_dir().join(format!("{}-stdin", std::process::id()));
    std::fs::create_dir_all(&dir)?;
    let path = dir.join("stdin.txt");
    // Whatever a pipeline holds is the size of the file, which nobody agreed to, and the copy
    // runs on its own thread while the window is already open.
    let mut file = verilume::decompress::create_guarded(&path, 1 << 20)?;
    std::thread::Builder::new()
        .name("stdin".into())
        .spawn(move || {
            if let Err(e) = std::io::copy(&mut std::io::stdin().lock(), &mut file) {
                // The editor shows what arrived before the failure, so a person reading a document
                // that stops early is told why it does.
                eprintln!("verilume: stdin: {e}");
            }
        })?;
    Ok(path)
}

/// Lets a windowed build (Windows release) print to the console it was started from.
#[cfg(windows)]
fn attach_console() {
    #[link(name = "kernel32")]
    extern "system" {
        fn AttachConsole(process: u32) -> i32;
    }
    const ATTACH_PARENT_PROCESS: u32 = u32::MAX;
    // SAFETY: a plain Win32 call without pointers; failing (no parent console) is harmless.
    unsafe {
        AttachConsole(ATTACH_PARENT_PROCESS);
    }
}

/// Keeps a tool run off the desktop it was started from: the process is not an application the
/// window server lets activate, so it has no Dock tile, no menu bar and no keyboard, and the user's
/// own frontmost application is never disturbed. Must run before the event loop starts, which is
/// what reads the policy, and says through [`winit::platform::macos::claim_activation_policy`]
/// that the policy it just set is the one to keep — otherwise winit answers for an un-bundled
/// binary and makes it a regular application again.
#[cfg(target_os = "macos")]
fn stay_unseen() {
    use objc2_app_kit::{NSApplication, NSApplicationActivationPolicy};
    use objc2_foundation::MainThreadMarker;
    #[cfg(vendored_winit)]
    winit::platform::macos::claim_activation_policy();
    let Some(mtm) = MainThreadMarker::new() else {
        return;
    };
    let app = NSApplication::sharedApplication(mtm);
    app.setActivationPolicy(NSApplicationActivationPolicy::Prohibited);
}

/// Blots the windows of an unseen tool run out of the user's sight: the window server composites
/// nothing of them, so the desktop looks exactly as it did, and the mouse reaches whatever is
/// behind them. The window itself stays visible to the application and where it was put, so it is
/// still painted at the rate a live window is: the checks resize it and count frames, and a window
/// the toolkit considers hidden is painted on a slow timer instead. Every window of the process is
/// taken, every frame, because a window can appear after the first one.
#[cfg(target_os = "macos")]
pub(crate) fn veil_windows() {
    use objc2_app_kit::{NSApplication, NSWindow};
    use objc2_foundation::MainThreadMarker;
    let Some(mtm) = MainThreadMarker::new() else {
        return;
    };
    for window in NSApplication::sharedApplication(mtm).windows().iter() {
        let Ok(window) = window.downcast::<NSWindow>() else {
            continue;
        };
        if window.alphaValue() != 0.0 {
            window.setAlphaValue(0.0);
        }
        if !window.ignoresMouseEvents() {
            window.setIgnoresMouseEvents(true);
        }
    }
}

/// The activation policy AppKit answers for this process: 0 is `Regular`, 1 `Accessory` and 2
/// `Prohibited`. Only a prohibited one is out of the window server's reach for the menu bar and the
/// keyboard, which is the other half of [`veil_windows`]'s job, and the half that winit decides
/// unless [`stay_unseen`] claimed the policy first.
#[cfg(target_os = "macos")]
pub(crate) fn activation_policy() -> isize {
    use objc2_app_kit::NSApplication;
    use objc2_foundation::MainThreadMarker;
    let Some(mtm) = MainThreadMarker::new() else {
        return -1;
    };
    NSApplication::sharedApplication(mtm).activationPolicy().0
}

/// Every window AppKit knows for this process and the ones a user could still see or click instead
/// of their own: none of the latter means [`veil_windows`] did its job. For the self-test step that
/// proves a tool run stays off the desktop.
#[cfg(target_os = "macos")]
pub(crate) fn desktop_windows() -> (usize, Vec<String>) {
    use objc2_app_kit::{NSApplication, NSWindow};
    use objc2_foundation::MainThreadMarker;
    let Some(mtm) = MainThreadMarker::new() else {
        return (0, Vec::new());
    };
    let mut all = 0usize;
    let mut left = Vec::new();
    for window in NSApplication::sharedApplication(mtm).windows().iter() {
        let Ok(window) = window.downcast::<NSWindow>() else {
            continue;
        };
        all += 1;
        if window.alphaValue() == 0.0 && window.ignoresMouseEvents() {
            continue;
        }
        let f = window.frame();
        left.push(format!(
            "{:.0}x{:.0} at {:.0},{:.0}: alpha {:.2}, click-through {}",
            f.size.width,
            f.size.height,
            f.origin.x,
            f.origin.y,
            window.alphaValue(),
            window.ignoresMouseEvents()
        ));
    }
    (all, left)
}

fn main() -> eframe::Result {
    // `verilume --filter …` and the other script commands run without a window.
    let raw: Vec<String> = std::env::args().skip(1).collect();
    if raw
        .first()
        .is_some_and(|a| verilume::headless::is_command(a))
    {
        #[cfg(windows)]
        if cfg!(not(debug_assertions)) {
            attach_console();
        }
        // The log formats saved in the app (File → Log formats) work here too.
        verilume::settings_file::load_log_formats();
        let code = verilume::headless::run(
            &raw,
            &mut std::io::stdout().lock(),
            &mut std::io::stderr().lock(),
        );
        std::process::exit(code);
    }
    let process_start = Instant::now();
    let mut user = cli::UserArgs::default();
    let mut errors = Vec::new();
    let mut bench: Option<(PathBuf, PathBuf)> = None;
    let mut bench_json: Option<PathBuf> = None;
    let mut screenshot: Option<PathBuf> = None;
    let mut scenario = bench_ui::Scenario::Scroll;
    let mut self_test: Option<PathBuf> = None;
    let mut tour: Option<PathBuf> = None;
    let mut demo: Option<PathBuf> = None;
    let mut demo_for: Option<self_test::demos::Audience> = None;
    let mut args = std::env::args_os().skip(1);
    while let Some(a) = args.next() {
        match a.to_str() {
            Some("--bench-ui") => {
                let file = args
                    .next()
                    .map(PathBuf::from)
                    .expect("--bench-ui needs a file");
                bench = Some((file, PathBuf::from("bench-ui-report.txt")));
            }
            Some("--bench-json") => {
                bench_json = Some(
                    args.next()
                        .map(PathBuf::from)
                        .expect("--bench-json needs a file"),
                );
            }
            Some("--screenshot") => screenshot = args.next().map(PathBuf::from),
            Some("--self-test") => self_test = Some(PathBuf::from("self-test-report.txt")),
            Some("--screenshots") => {
                tour = Some(
                    args.next()
                        .map(PathBuf::from)
                        .unwrap_or_else(|| PathBuf::from("docs/img")),
                )
            }
            Some("--demo") => {
                demo = Some(
                    args.next()
                        .map(PathBuf::from)
                        .unwrap_or_else(|| PathBuf::from("target/demo")),
                )
            }
            Some("--demo-for") => {
                let name = args
                    .next()
                    .and_then(|s| s.into_string().ok())
                    .unwrap_or_default();
                match self_test::demos::Audience::parse(&name) {
                    Some(a) => demo_for = Some(a),
                    None => {
                        eprintln!("--demo-for takes devops, data, dba or soc");
                        std::process::exit(2);
                    }
                }
            }
            Some("--scenario") => {
                let s = args
                    .next()
                    .and_then(|s| s.into_string().ok())
                    .unwrap_or_default();
                scenario = match s.split_once(':') {
                    Some(("search", p)) => bench_ui::Scenario::Search(p.to_string()),
                    _ if s == "edit" => bench_ui::Scenario::Edit,
                    _ if s == "view" => bench_ui::Scenario::View {
                        hex: false,
                        wrap: false,
                    },
                    _ if s == "wrap" => bench_ui::Scenario::View {
                        hex: false,
                        wrap: true,
                    },
                    _ if s == "hex" => bench_ui::Scenario::View {
                        hex: true,
                        wrap: false,
                    },
                    _ if s == "close-search" => bench_ui::Scenario::CloseDuring { replace: false },
                    _ if s == "close-replace" => bench_ui::Scenario::CloseDuring { replace: true },
                    _ if s == "cycles" => bench_ui::Scenario::Cycles,
                    _ => bench_ui::Scenario::Scroll,
                };
            }
            Some("--report") if self_test.is_some() => self_test = args.next().map(PathBuf::from),
            Some("--report") => {
                if let (Some(b), Some(p)) = (bench.as_mut(), args.next()) {
                    b.1 = PathBuf::from(p);
                }
            }
            Some(s) => {
                if let Err(e) = cli::take(
                    &mut user,
                    s,
                    &mut || args.next().and_then(|x| x.into_string().ok()),
                    &|p| p.exists(),
                ) {
                    errors.push(e);
                }
            }
            // A path that is not valid Unicode.
            None => user.files.push((PathBuf::from(a), None)),
        }
    }
    if user.help {
        tell("Verilume", cli::USAGE, false);
        return Ok(());
    }
    if user.version {
        tell(
            "Verilume",
            &format!("Verilume {}", env!("CARGO_PKG_VERSION")),
            false,
        );
        return Ok(());
    }
    if !errors.is_empty() {
        tell(
            "Verilume",
            &format!("{}\n\n{}", errors.join("\n"), cli::USAGE),
            true,
        );
        std::process::exit(2);
    }

    // Files go to the Verilume already running, unless asked otherwise.
    let tools = bench.is_some() || self_test.is_some() || tour.is_some() || demo.is_some();
    // A benchmark told to read a settings file measures the launch a person gets: `bench/run.sh
    // --with-state` points it at a state folder of its own, so what a returning start spends on
    // that file becomes a stage in the record rather than a path no measurement has ever taken.
    // Every other tool run, and every benchmark without the switch, keeps its hands off a person's
    // file.
    let warm = bench.is_some() && verilume::env_string("BENCH_PERSIST").is_some();
    let settings = if tools && !warm {
        app::Startup::Fresh
    } else {
        app::Startup::FromFile
    };
    if !tools && !user.new_window && !user.stdin && !user.files.is_empty() {
        let start = app::StartOptions {
            files: user.files.clone(),
            find: user.find.clone(),
            follow: user.follow,
            hex: user.hex,
            stdin: None,
            activation: instance::activation_token(),
        };
        if instance::lock_path().is_some_and(|lock| instance::try_send(&lock, &start)) {
            #[cfg(target_os = "linux")]
            startup_notify::finish();
            return Ok(());
        }
    }

    // The screenshot tour and the demo recording open their big file themselves, after the
    // demo files are created.
    let default_big = if demo.is_some() {
        "testdata/random-lines-50g.txt"
    } else {
        "testdata/random-lines-10g.txt"
    };
    let tour_file = (tour.is_some() || demo.is_some()).then(|| {
        user.files
            .pop()
            .map(|f| f.0)
            .unwrap_or_else(|| PathBuf::from(default_big))
    });
    let stdin = match user.stdin.then(stdin_to_temp) {
        Some(Ok(p)) => Some(p),
        Some(Err(e)) => {
            tell(
                "Verilume",
                &format!("Could not read standard input: {e}"),
                true,
            );
            None
        }
        None => None,
    };
    let start = app::StartOptions {
        files: user.files,
        find: user.find,
        follow: user.follow,
        hex: user.hex,
        stdin,
        activation: None,
    };
    if !tools {
        // The Linux desktop's dark or light preference, asked while the window is created.
        app::theme::probe_desktop();
    }

    let mut viewport = egui::ViewportBuilder::default()
        .with_title("Verilume")
        // Matches packaging/linux/verilume.desktop, so Linux desktops show the right icon.
        .with_app_id("verilume")
        .with_inner_size([1200.0, 800.0])
        .with_drag_and_drop(true);
    // Without an icon eframe shows its own egui logo in the title bar and taskbar.
    if let Ok(icon) = eframe::icon_data::from_png_bytes(include_bytes!("../assets/icon-256.png")) {
        viewport = viewport.with_icon(icon);
    }
    // A tool run that takes no pictures has no business on the desktop it was started from. Its
    // window is placed where no display reaches rather than hidden: the checks resize it and count
    // frames, and a hidden window is painted on a slow timer and is not resized by the desktop.
    let unseen = (bench.is_some() || self_test.is_some())
        && screenshot.is_none()
        && verilume::env_var("WINDOW").is_none();
    if unseen {
        viewport = viewport.with_position(egui::pos2(-30_000.0, -30_000.0));
    }
    let mut options = eframe::NativeOptions {
        viewport,
        ..Default::default()
    };
    // The window opens where the last one closed; not for the self-test and the other tools,
    // whose pictures need the same window every time.
    if !tools {
        let new_window = user.new_window;
        options.window_builder = Some(Box::new(move |b| app::window_place::restore(b, new_window)));
    }
    // Finder does not put the file it opens an application with into the arguments; it sends an
    // event to the running process, and to a new one while it is starting (see `open_docs`).
    #[cfg(target_os = "macos")]
    if !tools {
        open_docs::start();
    }
    #[cfg(target_os = "macos")]
    if unseen {
        stay_unseen();
    }
    let result = eframe::run_native(
        "Verilume",
        options,
        Box::new(move |cc| {
            let mut app = app::VerilumeApp::new(cc, start, process_start, settings);
            #[cfg(target_os = "macos")]
            {
                app.unseen = unseen;
                // The window exists by now; blot it out before it is first painted.
                if unseen {
                    veil_windows();
                }
            }
            // The self-test, the tour, the demo and the benchmark drive and capture the main
            // window only, so the find window is drawn inside it there — including a benchmark that
            // was told to read a settings file, whose pictures have to stay comparable.
            if tools {
                cc.egui_ctx.set_embed_viewports(true);
                // A tool run drives the editor from a known state, not the Finder-first launch home.
                app.show_editor();
            } else {
                // Files asked of a second copy arrive here, and Finder gives its document to the
                // process it started, which is what `open_docs` was listening for.
                if let Some(lock) = instance::lock_path() {
                    app.start_instance_server(lock);
                }
                #[cfg(target_os = "macos")]
                app.take_opened();
            }
            if let Some((file, report)) = bench {
                let mut b = bench_ui::BenchUi::new(file, report);
                b.screenshot = screenshot.clone();
                b.scenario = scenario;
                b.json = bench_json.clone();
                app.bench = Some(b);
            }
            if let Some(report) = self_test {
                let dir = screenshot
                    .as_ref()
                    .and_then(|p| p.parent().map(|d| d.to_path_buf()));
                app.self_test = Some(self_test::SelfTest::new(report, dir));
            }
            if let (Some(dir), Some(file)) = (tour.or(demo.clone()), tour_file) {
                let _ = std::fs::create_dir_all(&dir);
                app.self_test = Some(if let (true, Some(who)) = (demo.is_some(), demo_for) {
                    self_test::SelfTest::audience_demo(dir, who)
                } else if demo.is_some() {
                    self_test::SelfTest::demo(dir, file)
                } else {
                    self_test::SelfTest::tour(dir, file)
                });
            }
            Ok(Box::new(app))
        }),
    );
    if let Err(e) = &result {
        // A release build on Windows has no console, so without this the window just never appears.
        rfd::MessageDialog::new()
            .set_level(rfd::MessageLevel::Error)
            .set_title("Verilume")
            .set_description(format!(
                "Verilume could not open its window:\n\n{e}\n\nVerilume draws with OpenGL 2.0 or \
                 newer; updating the graphics driver usually helps."
            ))
            .set_buttons(rfd::MessageButtons::Ok)
            .show();
    }
    // A window that closed is not a run that proved anything: without this, `--self-test` leaves
    // happily whatever the steps found, and no script can gate on it. A benchmark scenario that
    // judged its own footprint (the cycles run) fails the same way.
    let failed = self_test::FAILED.load(std::sync::atomic::Ordering::Relaxed)
        || bench_ui::FAILED.load(std::sync::atomic::Ordering::Relaxed);
    if result.is_ok() && failed {
        std::process::exit(1);
    }
    result
}
