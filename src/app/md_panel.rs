//! The rendered view of a Markdown file (View → Markdown preview, View → Markdown split preview): the
//! blocks are read on a worker thread, because the pane paints a document rather than lines and a file
//! of any size should be open before its last line was looked at. The pane itself is
//! [`crate::view::md_view`]; this module reads the file and keeps the reading answerable to the text
//! on screen.

use std::sync::{Arc, Mutex};
use std::time::Duration;

use verilume::jobs::{self, CancelToken, Progress};
use verilume::markdown::{self, Blocks};

use super::VerilumeApp;

/// How a Markdown file is shown.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum MdMode {
    /// Its own text, with the `#` and the `*` standing in it as they were written.
    #[default]
    Off,
    /// The document it describes, filling the pane.
    Rendered,
    /// Both at once, the source on the left, keeping the same place in the file.
    Split,
}

/// What the read found, kept behind a lock the pane takes each frame.
#[derive(Default)]
pub struct MdData {
    /// Shared rather than stored outright, so a frame reads a file's worth of ranges without copying
    /// any of them.
    pub blocks: Arc<Blocks>,
    pub done: bool,
    pub error: Option<String>,
}

/// The blocks of one document.
pub struct MdResults {
    pub version: u64,
    pub data: Arc<Mutex<MdData>>,
    pub cancel: CancelToken,
    pub progress: Progress,
}

impl MdResults {
    pub fn is_running(&self) -> bool {
        !self.data.lock().unwrap().done
    }
}

#[derive(Default)]
pub struct MdUi {
    /// Frames a changed document has waited for its preview to be read again.
    wait: u8,
    /// How many times the reader was set going, which is how turning the view off and on again can be
    /// shown to cost nothing while an edit can be shown to cost one pass over the file.
    pub reads: u64,
}

/// Frames a changed document waits before its preview is read again: a keystroke in the middle of a word
/// is not worth a pass over the file. Typing draws frames itself, so the count only runs on after the
/// last keystroke, at the wake below, which puts the pause at about half a second.
const LIVE_FRAMES: u8 = 15;

/// How long the wait sleeps between the frames it counts: long enough that a document being left alone
/// wakes the application a dozen times a second rather than constantly, short enough that a reader is not
/// still looking at the words they changed a second ago.
const LIVE_WAKE: Duration = Duration::from_millis(33);

/// Whether the file is written in Markdown: from the name it has, or from what its text was taken to be
/// when it opened. The preview follows the format the file is shown as, so a `.md` file whose
/// highlighting was set to another language is not rendered behind the choice.
pub(crate) fn is_markdown(d: &super::document::Document) -> bool {
    const NAMES: [&str; 5] = ["md", "markdown", "mdown", "mdwn", "mkd"];
    let named = d
        .path
        .as_ref()
        .and_then(|p| p.extension())
        .is_some_and(|e| NAMES.iter().any(|n| e.eq_ignore_ascii_case(n)));
    named || d.effective_lang() == crate::view::highlight::Lang::Markdown
}

impl VerilumeApp {
    /// Turns the rendered view on or off, the `split` kinds asking for the source beside the document.
    pub(crate) fn toggle_md(&mut self, split: bool) {
        let Some(d) = self.docs.get_mut(self.active) else {
            return;
        };
        let want = if split {
            MdMode::Split
        } else {
            MdMode::Rendered
        };
        d.md_mode = if d.md_mode == want { MdMode::Off } else { want };
        if d.md_mode == MdMode::Off {
            self.md.wait = 0;
            return;
        }
        // The blocks of a file that has not changed since they were read are kept, which is what makes
        // switching back and forth between the views cost nothing.
        let stale = d.md.as_ref().is_none_or(|r| r.version != d.version);
        if stale {
            self.start_md();
        }
    }

    /// Reads the active document's blocks on a worker thread, cancelling whatever read it replaced.
    pub(crate) fn start_md(&mut self) {
        let Some(d) = self.docs.get_mut(self.active) else {
            return;
        };
        if !d.is_ready() {
            return;
        }
        self.md.wait = 0;
        self.md.reads += 1;
        if let Some(m) = d.md.take() {
            m.cancel.cancel();
        }
        let data = Arc::new(Mutex::new(MdData::default()));
        let (cancel, progress) = (CancelToken::new(), Progress::new(d.buf.len()));
        d.md = Some(MdResults {
            version: d.version,
            data: data.clone(),
            cancel: cancel.clone(),
            progress: progress.clone(),
        });
        let snap = d.buf.snapshot();
        let waker = self.waker.clone();
        jobs::spawn("markdown", move || {
            let partial = |b: &Blocks| {
                data.lock().unwrap().blocks = Arc::new(b.clone());
                waker();
            };
            let r = markdown::scan(&snap, &cancel, Some(&progress), partial);
            let mut m = data.lock().unwrap();
            match r {
                Ok(Some(x)) => m.blocks = Arc::new(x),
                Ok(None) => {}
                Err(e) => m.error = Some(e.to_string()),
            }
            m.done = true;
            drop(m);
            waker();
        });
    }

    /// Keeps the preview of a document being edited honest: after the typing pauses, the blocks are
    /// read again, so the rendered pane shows the words on screen rather than the ones from before the
    /// last keystroke. Called once a frame whether a preview is open or not.
    pub(crate) fn md_live(&mut self, ctx: &egui::Context) {
        let Some(d) = self.docs.get_mut(self.active) else {
            self.md.wait = 0;
            return;
        };
        if d.md_mode == MdMode::Off {
            self.md.wait = 0;
            return;
        }
        if !d.is_ready() {
            return;
        }
        // A document that came to the preview by a road other than its own command — a session put back,
        // a tab turned to, a file finished opening after the command — is read the moment it is looked at.
        if d.md.is_none() {
            self.start_md();
            return;
        }
        if d.md.as_ref().is_some_and(|r| r.version == d.version) {
            self.md.wait = 0;
            return;
        }
        // A read of a file nobody asked for is the waste worth avoiding, so the pause is counted in
        // frames rather than in time: an idle application draws no frames and reads nothing.
        self.md.wait += 1;
        if self.md.wait >= LIVE_FRAMES {
            self.start_md();
        } else {
            ctx.request_repaint_after(LIVE_WAKE);
        }
    }
}
