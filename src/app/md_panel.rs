//! The rendered view of a Markdown file (View → Markdown preview, View → Markdown split preview): the
//! blocks are read on a worker thread, because the pane paints a document rather than lines and a file
//! of any size should be open before its last line was looked at. The pane itself is
//! [`crate::view::md_view`]; this module reads the file and keeps the reading answerable to the text
//! on screen.

use std::sync::{Arc, Mutex};
use std::time::Duration;

use verilume::filter;
use verilume::jobs::{self, CancelToken, Progress};
use verilume::lines::LineReader;
use verilume::markdown::{self, Blocks, Kind};
use verilume::text::TextBuf;

use crate::view::highlight;

use super::VerilumeApp;

/// Most fenced blocks whose words are coloured on the worker, and most lines of one of them: a file
/// of a thousand fences colours the ones a reader is likely to reach rather than spending the read on
/// all of them, and the rest paint as plain text.
const CODE_BLOCKS_MAX: usize = 256;
const CODE_LINES_MAX: usize = 4096;

/// One line of a fence, coloured: where it begins in the file and the spans its words fall into.
pub struct CodeLine {
    pub at: u64,
    pub spans: Vec<(usize, usize, highlight::Kind)>,
}

/// A fenced block read for its colour, the fences themselves left out as the frame they are.
pub struct CodeBlock {
    pub start: u64,
    pub end: u64,
    pub lines: Vec<CodeLine>,
}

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
    /// The colour of the fenced blocks, read on the worker beside the blocks so a frame paints them
    /// without tokenizing anything itself.
    pub code: Arc<Vec<CodeBlock>>,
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
    /// Where the toolbar drew the three views of the file in front in the last frame, and the view
    /// it drew pressed; `None` when it drew nothing, which is every frame without a Markdown file
    /// in front and every frame with the toolbar put away. Cleared at the start of each frame, so
    /// it never answers for a bar that is no longer there.
    pub bar: Option<(MdMode, [egui::Rect; 3])>,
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

/// Reads the fenced blocks for their colour on the worker, carrying the highlighter's state down the
/// lines of each fence so a string or comment that spans lines stays one colour. Bounded by block and
/// line counts and answerable to cancellation, so a file of fences costs a bounded pass.
fn build_code(buf: &TextBuf, blocks: &Blocks, cancel: &CancelToken) -> Vec<CodeBlock> {
    let mut out = Vec::new();
    for seam in &blocks.seams {
        if seam.kind != Kind::Code || out.len() >= CODE_BLOCKS_MAX || cancel.is_cancelled() {
            continue;
        }
        let lang = fence_lang(buf, seam.start);
        let mut st = highlight::State::start(lang, true);
        let mut lines = Vec::new();
        let mut rd = LineReader::at(buf, seam.start);
        while let Ok(Some((off, raw))) = rd.next() {
            if off > seam.end || lines.len() >= CODE_LINES_MAX {
                break;
            }
            let text = buf.codec.decode_lossy(raw);
            let mut spans = Vec::new();
            st = highlight::spans_from(lang, st, &text, true, &mut spans);
            lines.push(CodeLine { at: off, spans });
        }
        out.push(CodeBlock {
            start: seam.start,
            end: seam.end,
            lines,
        });
    }
    out
}

/// The language a fence names on its opening line, read as the file's own extension would be: `rust`
/// as `rs`, `python` as `py`, and an unknown name left as plain text rather than guessed at.
fn fence_lang(buf: &TextBuf, code_start: u64) -> highlight::Lang {
    let plain = highlight::Lang::Plain;
    let Some(fs) = filter::line_start_at(buf, code_start.saturating_sub(1)) else {
        return plain;
    };
    let mut rd = LineReader::at(buf, fs);
    let Ok(Some((_, raw))) = rd.next() else {
        return plain;
    };
    let text = buf.codec.decode_lossy(raw);
    let info = text.trim().trim_start_matches(['`', '~']).trim();
    let word = info
        .split_whitespace()
        .next()
        .unwrap_or("")
        .to_ascii_lowercase();
    let ext = match word.as_str() {
        "" | "text" | "txt" | "plain" => return plain,
        "rust" => "rs",
        "python" => "py",
        "bash" | "shell" | "zsh" => "sh",
        "javascript" => "js",
        "typescript" => "ts",
        "golang" => "go",
        "ruby" => "rb",
        "csharp" => "cs",
        "c++" => "cpp",
        "markdown" => "md",
        "yml" => "yaml",
        w => w,
    };
    highlight::Lang::from_path(Some(std::path::Path::new(&format!("x.{ext}"))))
}

impl VerilumeApp {
    /// Sets the view of the active Markdown file. A view already in force is left alone, so
    /// pressing the view on screen changes nothing and reads nothing.
    pub(crate) fn set_md_mode(&mut self, mode: MdMode) {
        let Some(d) = self.docs.get_mut(self.active) else {
            return;
        };
        if d.md_mode == mode {
            return;
        }
        d.md_mode = mode;
        if mode == MdMode::Off {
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

    /// Turns the rendered view on or off, the `split` kinds asking for the source beside the
    /// document.
    pub(crate) fn toggle_md(&mut self, split: bool) {
        let want = if split {
            MdMode::Split
        } else {
            MdMode::Rendered
        };
        let Some(d) = self.docs.get(self.active) else {
            return;
        };
        let next = if d.md_mode == want { MdMode::Off } else { want };
        self.set_md_mode(next);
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
                Ok(Some(x)) => {
                    let code = build_code(&snap, &x, &cancel);
                    m.blocks = Arc::new(x);
                    m.code = Arc::new(code);
                }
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
    /// last keystroke. Called once a frame whether a preview is open or not, which is also where
    /// what the toolbar drew last frame is let go of.
    pub(crate) fn md_live(&mut self, ctx: &egui::Context) {
        self.md.bar = None;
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::document::Document;

    /// The view already in force is left alone, and the two chords still flip between their view
    /// and the text.
    #[test]
    fn a_view_in_force_reads_nothing_and_the_chords_still_flip() {
        let mut app = crate::app::test_app();
        let mut d = Document::untitled(900, 1);
        d.md_mode = MdMode::Rendered;
        app.docs.push(d);
        app.active = app.docs.len() - 1;
        let mode = |app: &VerilumeApp| app.docs[app.active].md_mode;

        let reads = app.md.reads;
        app.set_md_mode(MdMode::Rendered);
        assert_eq!(app.md.reads, reads, "the view in force read the file again");

        app.toggle_md(false);
        assert_eq!(mode(&app), MdMode::Off);
        app.toggle_md(true);
        assert_eq!(mode(&app), MdMode::Split);
        app.toggle_md(true);
        assert_eq!(mode(&app), MdMode::Off);
        app.set_md_mode(MdMode::Split);
        assert_eq!(mode(&app), MdMode::Split);
        app.set_md_mode(MdMode::Off);
        assert_eq!(mode(&app), MdMode::Off);

        if let Some(m) = app.docs[app.active].md.take() {
            m.cancel.cancel();
        }
    }
}
