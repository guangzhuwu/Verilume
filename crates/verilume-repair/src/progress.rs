//! Cancellation and progress contracts owned by the repair engine.

use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::Arc;

/// Cooperative cancellation read by the engine; the owner of a run provides cancellation.
pub trait Cancel: Send + Sync {
    fn is_cancelled(&self) -> bool;
}

/// Progress reporting consumed by the engine.
pub trait Progress: Send + Sync {
    fn set_total(&self, total: u64);
    fn set_done(&self, done: u64);
    fn add(&self, n: u64);
    fn done(&self) -> u64;
    fn total(&self) -> u64;
    fn fraction(&self) -> f32 {
        let total = self.total();
        if total == 0 {
            0.0
        } else {
            (self.done() as f64 / total as f64).clamp(0.0, 1.0) as f32
        }
    }
}

/// A cancellation flag a caller can set and share with a run.
#[derive(Clone, Default, Debug)]
pub struct CancelFlag(Arc<AtomicBool>);

impl CancelFlag {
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

impl Cancel for CancelFlag {
    fn is_cancelled(&self) -> bool {
        CancelFlag::is_cancelled(self)
    }
}

/// A progress counter (`done` out of `total` units, usually bytes).
#[derive(Clone, Default, Debug)]
pub struct Counter {
    done: Arc<AtomicU64>,
    total: Arc<AtomicU64>,
}

impl Counter {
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
        let total = self.total();
        if total == 0 {
            0.0
        } else {
            (self.done() as f64 / total as f64).clamp(0.0, 1.0) as f32
        }
    }
}

impl Progress for Counter {
    fn set_total(&self, total: u64) {
        Counter::set_total(self, total);
    }
    fn set_done(&self, done: u64) {
        Counter::set_done(self, done);
    }
    fn add(&self, n: u64) {
        Counter::add(self, n);
    }
    fn done(&self) -> u64 {
        Counter::done(self)
    }
    fn total(&self) -> u64 {
        Counter::total(self)
    }
    fn fraction(&self) -> f32 {
        Counter::fraction(self)
    }
}

/// A silent progress implementation for callers that only want the result.
#[derive(Clone, Copy, Default, Debug)]
pub struct NoopProgress;

impl NoopProgress {
    pub fn set_total(&self, _total: u64) {}
    pub fn set_done(&self, _done: u64) {}
    pub fn add(&self, _n: u64) {}
    pub fn done(&self) -> u64 {
        0
    }
    pub fn total(&self) -> u64 {
        0
    }
    pub fn fraction(&self) -> f32 {
        0.0
    }
}

impl Progress for NoopProgress {
    fn set_total(&self, total: u64) {
        NoopProgress::set_total(self, total);
    }
    fn set_done(&self, done: u64) {
        NoopProgress::set_done(self, done);
    }
    fn add(&self, n: u64) {
        NoopProgress::add(self, n);
    }
    fn done(&self) -> u64 {
        NoopProgress::done(self)
    }
    fn total(&self) -> u64 {
        NoopProgress::total(self)
    }
    fn fraction(&self) -> f32 {
        NoopProgress::fraction(self)
    }
}
