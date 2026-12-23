//! The system's file dialogs (rfd), owned by Verilume's window.
//!
//! A dialog without an owner is a window of its own: a click on Verilume put it behind, while
//! Verilume waited for it and looked hung (discussion #20). An owned dialog stays in front of
//! Verilume, and Verilume's window stays out of the way until it is closed.

use std::cell::RefCell;

thread_local! {
    /// A dialog with the window set as its owner, copied for each dialog. rfd keeps the raw
    /// window handle, and the window lives as long as the app.
    static OWNED: RefCell<Option<rfd::FileDialog>> = const { RefCell::new(None) };
}

/// Notes the window that file dialogs belong to (each frame; only the first one counts).
pub fn remember(frame: &eframe::Frame) {
    OWNED.with(|o| {
        let mut o = o.borrow_mut();
        if o.is_none() {
            *o = Some(rfd::FileDialog::new().set_parent(frame));
        }
    });
}

/// A file dialog owned by Verilume's window (on another thread, or before the first frame, one
/// of its own, as before).
pub fn file() -> rfd::FileDialog {
    OWNED.with(|o| o.borrow().clone()).unwrap_or_default()
}
