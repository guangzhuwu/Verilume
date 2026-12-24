//! macOS does not put the files it asks an application to open in the command line: a
//! double-click in Finder, "Open With" and a drag onto the Dock icon are an Apple Event, and an
//! application that does not answer for them is reported as one that "cannot open files in the
//! Text format". AppKit gives that event to the application's delegate, which belongs to the
//! windowing layer; winit says nothing of these files, so its `set_open_documents_handler` is
//! asked here, and they take the same road as the files of a second launch (see
//! [`crate::instance`]).

use std::path::PathBuf;
use std::sync::{Arc, Mutex, OnceLock};

/// The window that opens the files.
type Deliver = Arc<dyn Fn(Vec<PathBuf>) + Send + Sync>;

/// Whatever the events bring, and whoever is to take it.
#[derive(Default)]
struct Arrivals {
    /// The window, once it exists.
    deliver: Option<Deliver>,
    /// The files of a cold launch, which arrive before the window is built.
    waiting: Vec<PathBuf>,
}

/// Takes `paths`: to the window at once, or kept until there is one. The window is asked with the
/// lock gone, so that opening a file may answer another event.
fn take_from(arrivals: &Mutex<Arrivals>, paths: Vec<PathBuf>) {
    let mut arrivals = arrivals.lock().unwrap();
    let Some(deliver) = arrivals.deliver.clone() else {
        arrivals.waiting.extend(paths);
        return;
    };
    drop(arrivals);
    deliver(paths);
}

/// Gives `arrivals` the window `deliver` and returns the files that came before it.
fn attach(arrivals: &Mutex<Arrivals>, deliver: Deliver) -> Vec<PathBuf> {
    let mut arrivals = arrivals.lock().unwrap();
    arrivals.deliver = Some(deliver);
    std::mem::take(&mut arrivals.waiting)
}

/// The queue of this process, because the system names one handler for the whole application.
static ARRIVALS: OnceLock<Mutex<Arrivals>> = OnceLock::new();

fn arrivals() -> &'static Mutex<Arrivals> {
    ARRIVALS.get_or_init(|| Mutex::new(Arrivals::default()))
}

/// Listens for the files this application is asked to open, until it ends. Called before the
/// window exists so that the event of a cold launch is not missed. Without the vendored winit there
/// is no handler to set, and Finder reports the application as one that cannot open the file.
pub fn start() {
    #[cfg(vendored_winit)]
    winit::platform::macos::set_open_documents_handler(Some(arrive));
}

/// The files the system sent, into the queue of this process.
#[cfg_attr(not(vendored_winit), allow(dead_code))]
fn arrive(paths: Vec<PathBuf>) {
    take_from(arrivals(), paths);
}

/// Takes the files with `deliver`; those that came before it are delivered now.
pub fn deliver_to(deliver: impl Fn(Vec<PathBuf>) + Send + Sync + 'static) {
    let deliver = Arc::new(deliver);
    let waiting = attach(arrivals(), deliver.clone());
    if !waiting.is_empty() {
        deliver(waiting);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Records what the window is asked to open.
    fn window() -> (Deliver, Arc<Mutex<Vec<PathBuf>>>) {
        let opened = Arc::new(Mutex::new(Vec::new()));
        let took = opened.clone();
        (
            Arc::new(move |files: Vec<PathBuf>| took.lock().unwrap().extend(files)),
            opened,
        )
    }

    /// A cold launch brings its file while the window is still being built.
    #[test]
    fn what_comes_before_the_window_waits_and_then_goes_to_it() {
        let arrivals = Mutex::new(Arrivals::default());
        take_from(&arrivals, vec![PathBuf::from("/tmp/早.txt")]);
        assert_eq!(
            arrivals.lock().unwrap().waiting,
            vec![PathBuf::from("/tmp/早.txt")]
        );

        let (deliver, _) = window();
        let waiting = attach(&arrivals, deliver);
        assert_eq!(waiting, vec![PathBuf::from("/tmp/早.txt")]);
        assert!(arrivals.lock().unwrap().waiting.is_empty());
    }

    /// With a window, the next files go straight to it, and in the order they came.
    #[test]
    fn what_comes_after_the_window_goes_straight_to_it() {
        let arrivals = Mutex::new(Arrivals::default());
        let (deliver, opened) = window();
        attach(&arrivals, deliver.clone());

        take_from(&arrivals, vec![PathBuf::from("/tmp/晚.txt")]);
        take_from(&arrivals, vec![PathBuf::from("/tmp/中文 报告.txt")]);
        take_from(&arrivals, Vec::new());

        assert_eq!(
            *opened.lock().unwrap(),
            vec![
                PathBuf::from("/tmp/晚.txt"),
                PathBuf::from("/tmp/中文 报告.txt")
            ]
        );
        assert!(arrivals.lock().unwrap().waiting.is_empty());
    }
}
