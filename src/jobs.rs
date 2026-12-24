//! Background-job plumbing: cancellation tokens, progress counters and UI wakers.

use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};

/// Cooperative cancellation flag shared between the UI and a worker.
#[derive(Clone, Default, Debug)]
pub struct CancelToken(Arc<AtomicBool>);

impl CancelToken {
    pub fn new() -> Self {
        Self::default()
    }
    pub fn cancel(&self) {
        self.0.store(true, Ordering::Relaxed);
    }
    pub fn is_cancelled(&self) -> bool {
        self.0.load(Ordering::Relaxed)
    }
}

/// Progress counter (`done` out of `total` units, usually bytes).
#[derive(Clone, Default, Debug)]
pub struct Progress {
    done: Arc<AtomicU64>,
    total: Arc<AtomicU64>,
}

impl Progress {
    pub fn new(total: u64) -> Self {
        let p = Self::default();
        p.set_total(total);
        p
    }
    pub fn set_total(&self, total: u64) {
        self.total.store(total, Ordering::Relaxed);
    }
    pub fn set_done(&self, done: u64) {
        self.done.store(done, Ordering::Relaxed);
    }
    pub fn add(&self, n: u64) {
        self.done.fetch_add(n, Ordering::Relaxed);
    }
    pub fn done(&self) -> u64 {
        self.done.load(Ordering::Relaxed)
    }
    pub fn total(&self) -> u64 {
        self.total.load(Ordering::Relaxed)
    }
    pub fn fraction(&self) -> f32 {
        let t = self.total();
        if t == 0 {
            0.0
        } else {
            (self.done() as f64 / t as f64).clamp(0.0, 1.0) as f32
        }
    }
}

/// Wakes the UI (normally `egui::Context::request_repaint`).
pub type Waker = Arc<dyn Fn() + Send + Sync>;

pub fn noop_waker() -> Waker {
    Arc::new(|| {})
}

/// Rate limiter for wakeups/progress messages from tight worker loops.
pub struct Throttle {
    last: Instant,
    interval: Duration,
}

impl Throttle {
    pub fn new(interval: Duration) -> Self {
        Self {
            last: Instant::now(),
            interval,
        }
    }
    /// Returns true at most once per interval.
    pub fn ready(&mut self) -> bool {
        if self.last.elapsed() >= self.interval {
            self.last = Instant::now();
            true
        } else {
            false
        }
    }
}

/// Spawns a named worker thread.
///
/// A job that panics is contained here and recorded (see [`worker_panic`]). Left alone it would stop
/// the work in silence: the thread is gone, the answer nobody is waiting for never arrives, and the
/// panel keeps showing a spinner for a job that no longer exists — which reads as a slow machine
/// rather than as a bug. The thread's name is what makes the difference reportable.
pub fn spawn<F: FnOnce() + Send + 'static>(name: &str, f: F) -> std::thread::JoinHandle<()> {
    let named = name.to_string();
    std::thread::Builder::new()
        .name(named.clone())
        .spawn(move || {
            let _ = catch(&named, f);
        })
        .expect("failed to spawn worker thread")
}

/// Runs `f`, turning a panic into the message a caller can show, and records it under `name`.
///
/// A worker that dies on the way never sends the answer its caller waits on. Code that already handles
/// a failure — the status bar dropping its task, the window re-enabling its buttons — never learns the
/// job ended, so the wait goes on forever. Handing back an error the same way `?` would is what lets
/// that existing cleanup run.
pub fn catch<F: FnOnce() -> R, R>(name: &str, f: F) -> Result<R, String> {
    match std::panic::catch_unwind(std::panic::AssertUnwindSafe(f)) {
        Ok(value) => Ok(value),
        Err(p) => {
            // `&*p` and not `&p`: the box is itself `Any + Send`, so a reference to it makes the trait
            // object describe a `Box<dyn Any>` rather than the message inside, which reads back as
            // "carried no message" and loses the only useful part of the panic.
            let msg = panic_text(&*p);
            note_panic(name, &msg);
            Err(msg)
        }
    }
}

/// The message a panic carried, or the fact that it carried none.
fn panic_text(payload: &(dyn std::any::Any + Send)) -> String {
    payload
        .downcast_ref::<String>()
        .cloned()
        .or_else(|| payload.downcast_ref::<&str>().map(|s| (*s).to_string()))
        .unwrap_or_else(|| "the job failed without a message".into())
}

/// What the last worker that died with a panic was doing, as `job: message`. Only the last is kept,
/// because one is enough to find the bug, and a run that dies in a worker is a run whose later jobs
/// may fail for the same reason.
static WORKER_PANIC: std::sync::Mutex<Option<String>> = std::sync::Mutex::new(None);

/// How many worker threads have died with a panic since the process started, which is what the checks
/// count: a run that finishes with a dead worker proved less than it looks.
static WORKER_PANICS: AtomicU64 = AtomicU64::new(0);

/// The last worker that died with a panic, as `job: message`.
pub fn worker_panic() -> Option<String> {
    WORKER_PANIC
        .lock()
        .unwrap_or_else(|p| p.into_inner())
        .clone()
}

/// The last worker that died with a panic, and forget it.
///
/// Something that provoked a panic on purpose uses this to say so: the record is what the checks read,
/// and a run that killed a worker to prove the kill is reported should not be blamed for it.
pub fn take_worker_panic() -> Option<String> {
    WORKER_PANIC
        .lock()
        .unwrap_or_else(|p| p.into_inner())
        .take()
}

/// How many worker threads have died with a panic since the process started.
pub fn worker_panics() -> u64 {
    WORKER_PANICS.load(Ordering::Relaxed)
}

fn note_panic(name: &str, msg: &str) {
    // The default hook has already written the file and line to stderr by now; this is the part that
    // says which job it was, which is what a person can act on.
    eprintln!("verilume: the {name} job stopped with an error: {msg}");
    WORKER_PANICS.fetch_add(1, Ordering::Relaxed);
    *WORKER_PANIC.lock().unwrap_or_else(|p| p.into_inner()) = Some(format!("{name}: {msg}"));
}

/// Formats a byte count for humans ("1.23 GB").
pub fn human_bytes(n: u64) -> String {
    const UNITS: [&str; 5] = ["B", "KB", "MB", "GB", "TB"];
    let mut v = n as f64;
    let mut u = 0;
    while v >= 1024.0 && u + 1 < UNITS.len() {
        v /= 1024.0;
        u += 1;
    }
    if u == 0 {
        format!("{n} B")
    } else {
        format!("{v:.2} {}", UNITS[u])
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The two probes below read the one record that the whole process shares, so they take turns
    /// instead of racing each other for what the last panic said.
    static PROBE: std::sync::Mutex<()> = std::sync::Mutex::new(());

    /// A job that panics is the failure a program is not meant to notice, and a worker that stops
    /// without answering is what a permanent spinner is made of. Both halves matter: the caller survives
    /// with its join succeeding, and the run records which job died.
    #[test]
    fn a_panicking_job_is_contained_and_named() {
        let guard = PROBE.lock().unwrap_or_else(|p| p.into_inner());
        let before = worker_panics();
        let h = spawn("panic-probe", || panic!("the probe"));
        assert!(h.join().is_ok(), "the panic stayed in its own thread");
        let h = spawn("panic-probe-owned", || {
            panic!("{}", "a message built at run time".to_string())
        });
        assert!(h.join().is_ok());
        assert!(
            worker_panics() >= before + 2,
            "neither panic was counted: {} then, {} now",
            before,
            worker_panics()
        );
        let last = worker_panic().unwrap_or_default();
        assert!(last.contains("panic-probe"), "and the job is named: {last}");
        drop(guard);
    }

    /// A job that answers with an error is a job whose caller can run the cleanup it already has for a
    /// failure: the value comes back when there is one, the message when there is not, and the message
    /// is the one the panic carried rather than a line number.
    #[test]
    fn a_caught_job_returns_its_value_or_the_message_of_its_panic() {
        let guard = PROBE.lock().unwrap_or_else(|p| p.into_inner());
        assert_eq!(catch("calm-probe", || 6 * 7), Ok(42));
        let before = worker_panics();
        let msg = catch("catch-probe", || panic!("{}", "the reason".to_string())).unwrap_err();
        assert_eq!(msg, "the reason");
        assert_eq!(
            worker_panics(),
            before + 1,
            "a job that answered counted its panic once"
        );
        assert_eq!(worker_panic().as_deref(), Some("catch-probe: the reason"));
        assert_eq!(
            take_worker_panic().as_deref(),
            Some("catch-probe: the reason"),
            "and reading it acknowledges it"
        );
        assert_eq!(worker_panic(), None);
        drop(guard);
    }
}
