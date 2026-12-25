//! Tests that ask a volume how much room is left in it. The answer comes from one process-wide
//! variable that every guarded writer reads, so all such tests, in whichever module they live,
//! turn it through the one lock here rather than each keeping its own.

/// One test at a time may answer for the volume of the whole process, which is what a fake is.
static HELD: std::sync::Mutex<()> = std::sync::Mutex::new(());

/// Answers that the volume has `free` bytes left while `body` runs, then gives the real answer
/// back, even when the run fails. The same knob the library's own tests turn.
pub(crate) fn with_free<T>(free: u64, body: impl FnOnce() -> T) -> T {
    let held = HELD.lock().unwrap_or_else(|e| e.into_inner());
    let was = std::env::var("VERILUME_FAKE_FREE").ok();
    std::env::set_var("VERILUME_FAKE_FREE", free.to_string());
    let r = std::panic::catch_unwind(std::panic::AssertUnwindSafe(body));
    match was {
        Some(v) => std::env::set_var("VERILUME_FAKE_FREE", v),
        None => std::env::remove_var("VERILUME_FAKE_FREE"),
    }
    drop(held);
    r.unwrap_or_else(|_| panic!("the write under a full volume panicked"))
}

/// The volume, kept out of other tests' hands for as long as the guard lives. A test that writes
/// files and reads the volume's answer back as a finding (the random edit-and-save model, for one)
/// holds this, because a fake set by the test running next to it is seen by every writer in the
/// process: the model then saves onto a volume with a thousand bytes left and asks a question no
/// disk would have asked.
pub(crate) fn real() -> std::sync::MutexGuard<'static, ()> {
    HELD.lock().unwrap_or_else(|e| e.into_inner())
}

/// The paths in `dir`, sorted: what a run left behind, if anything.
pub(crate) fn dir_read(dir: &std::path::Path) -> Vec<std::path::PathBuf> {
    let mut v: Vec<std::path::PathBuf> = std::fs::read_dir(dir)
        .unwrap()
        .flatten()
        .map(|e| e.path())
        .collect();
    v.sort();
    v
}
