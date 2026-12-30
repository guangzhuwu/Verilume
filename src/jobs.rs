//! Background-job plumbing: cancellation tokens, progress counters and UI wakers.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

pub use verilume_repair::worker::{
    catch, human_bytes, noop_waker, spawn, take_worker_panic, worker_panic, worker_panics,
    Throttle, Waker,
};

/// Cooperative cancellation flag shared between the UI and a worker.
#[derive(Clone, Default, Debug)]
pub struct CancelToken(verilume_repair::progress::CancelFlag);

impl CancelToken {
    pub fn new() -> Self {
        Self::default()
    }
    pub fn cancel(&self) {
        self.0.cancel();
    }
    pub fn is_cancelled(&self) -> bool {
        self.0.is_cancelled()
    }
}

impl verilume_repair::progress::Cancel for CancelToken {
    fn is_cancelled(&self) -> bool {
        CancelToken::is_cancelled(self)
    }
}

struct Wake {
    waker: Waker,
    throttle: Mutex<Throttle>,
    started: AtomicBool,
}

impl Wake {
    fn ping(&self) {
        let first = !self.started.swap(true, Ordering::Relaxed);
        let ready = self
            .throttle
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .ready();
        if first || ready {
            (self.waker)();
        }
    }
}

/// Progress counter (`done` out of `total` units, usually bytes), optionally waking the UI.
#[derive(Clone, Default)]
pub struct Progress {
    inner: verilume_repair::progress::Counter,
    wake: Option<Arc<Wake>>,
}

impl std::fmt::Debug for Progress {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Progress")
            .field("done", &self.done())
            .field("total", &self.total())
            .field("waker", &self.wake.is_some())
            .finish()
    }
}

impl Progress {
    pub fn new(total: u64) -> Self {
        let p = Self::default();
        p.set_total(total);
        p
    }
    pub fn with_waker(mut self, waker: Waker) -> Self {
        self.wake = Some(Arc::new(Wake {
            waker,
            throttle: Mutex::new(Throttle::new(Duration::from_millis(50))),
            started: AtomicBool::new(false),
        }));
        self
    }
    fn ping(&self) {
        if let Some(wake) = &self.wake {
            wake.ping();
        }
    }
    pub fn set_total(&self, total: u64) {
        self.inner.set_total(total);
        self.ping();
    }
    pub fn set_done(&self, done: u64) {
        self.inner.set_done(done);
        self.ping();
    }
    pub fn add(&self, n: u64) {
        self.inner.add(n);
        self.ping();
    }
    pub fn done(&self) -> u64 {
        self.inner.done()
    }
    pub fn total(&self) -> u64 {
        self.inner.total()
    }
    pub fn fraction(&self) -> f32 {
        self.inner.fraction()
    }
}

impl verilume_repair::progress::Progress for Progress {
    fn set_total(&self, total: u64) {
        Progress::set_total(self, total);
    }
    fn set_done(&self, done: u64) {
        Progress::set_done(self, done);
    }
    fn add(&self, n: u64) {
        Progress::add(self, n);
    }
    fn done(&self) -> u64 {
        Progress::done(self)
    }
    fn total(&self) -> u64 {
        Progress::total(self)
    }
    fn fraction(&self) -> f32 {
        Progress::fraction(self)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::AtomicUsize;

    #[test]
    fn waker_progress_repaints_and_delegates_to_engine_trait() {
        let woken = Arc::new(AtomicUsize::new(0));
        let count = woken.clone();
        let p = Progress::default().with_waker(Arc::new(move || {
            count.fetch_add(1, Ordering::Relaxed);
        }));
        let trait_ref: &dyn verilume_repair::progress::Progress = &p;
        trait_ref.set_total(100);
        assert_eq!(
            woken.load(Ordering::Relaxed),
            1,
            "the first update wakes at once"
        );
        trait_ref.set_done(25);
        assert_eq!(
            woken.load(Ordering::Relaxed),
            1,
            "a second update is throttled"
        );
        assert_eq!(trait_ref.total(), 100);
        assert_eq!(trait_ref.done(), 25);
        assert!((trait_ref.fraction() - 0.25).abs() < f32::EPSILON);
        let clone = p.clone();
        clone.add(25);
        assert_eq!(p.done(), 50);
        assert_eq!(Progress::new(10).total(), 10);
        assert_eq!(Progress::default().fraction(), 0.0);
        let cancel = CancelToken::new();
        let engine_cancel: &dyn verilume_repair::progress::Cancel = &cancel;
        assert!(!engine_cancel.is_cancelled());
        cancel.cancel();
        assert!(engine_cancel.is_cancelled());
    }
}
