//! An open document: text buffer, undo history, view state and its background jobs.

use std::collections::BTreeMap;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::{Duration, Instant};

use verilume::encoding::{Detected, LineEnding};
use verilume::file::{self, Source};
use verilume::index::{self, LineIndex};
use verilume::index_cache;
use verilume::jobs::{CancelToken, Waker};
use verilume::text::rows;
use verilume::text::{History, Rebased, Swap, TextBuf};
use verilume::witness::{Stale, Witness};

/// Line commands (duplicate/delete line) scan at most this far on the UI thread; longer lines
/// can still be selected and edited.
const LINE_CMD_LIMIT: u64 = 8 * 1024 * 1024;
/// Lines a block mark (Ctrl+F2) walks and holds at once. This is the cost of the walk and of a mark
/// per line, not of an undo step, so it does not follow the undo limit of File → Save options:
/// raising that one to keep a million replacements undoable should not make a million marks
/// cheap, and lowering it should not stop a block from being marked.
const MARK_LIMIT: usize = 50_000;
/// A selection and the document version: (start, end, version).
type SelKey = (u64, u64, u64);

/// Characters of a selection are counted (on the UI thread) up to this size.
pub const SEL_CHARS_MAX: u64 = 4 * 1024 * 1024;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum EditKind {
    Typing,
    Delete,
    Other,
}

pub struct UndoGroup {
    pub swaps: Vec<Swap>,
    pub sel_before: (u64, u64),
    pub sel_after: (u64, u64),
    pub kind: EditKind,
    pub at: Instant,
    /// Content state ids before and after this group (see `Document::is_modified`).
    pub state_before: u64,
    pub state_after: u64,
    /// The group's edits in bytes (start, removed, inserted), so undo and redo move bookmarks
    /// back and forth; none for a batch edit (its bookmarks only stay inside the text).
    pub edits: Vec<(u64, u64, u64)>,
}

#[derive(Clone, Debug, PartialEq)]
pub enum DocState {
    Loading,
    Ready,
    /// Saving/replacing: the source is released while the file is being swapped on disk.
    Finalizing(String),
    Failed(String),
}

#[derive(Clone, Debug, PartialEq)]
pub enum Banner {
    Binary,
    ChangedOnDisk {
        deleted: bool,
        grown: bool,
    },
    /// Following went on in a new file after the log was rotated (to this file, when known).
    Rotated(Option<std::path::PathBuf>),
    Info(String),
    Error(String),
}

/// Per-document view state (positions are byte offsets in the document).
pub struct ViewState {
    /// Folded values (sorted, not overlapping), for the version `folds_version`.
    pub folds: Vec<crate::view::folds::Fold>,
    pub folds_version: u64,
    /// View → Wrap at: the column rows wrap at (`None`: the pane's width).
    pub wrap_column: Option<usize>,
    /// What the last frame gave screen readers (tests read it).
    pub a11y_last: Option<String>,
    pub top: u64,
    pub scroll_x: f32,
    pub caret: u64,
    pub anchor: u64,
    pub desired_cell: Option<u32>,
    /// The right-click menu is on the line numbers: the start of the line clicked.
    pub menu_line: Option<u64>,
    pub wrap: bool,
    pub rows_on_screen: usize,
    pub text_cols: usize,
    pub max_cells: u32,
    pub scroll_to_caret: bool,
    pub center_caret: bool,
    /// Jumps so far (Go to, F3, a click in a list…), for Back / Forward.
    pub jumps: u64,
    pub pending_goto_line: Option<(u64, u64)>,
    pub wheel_rem: f32,
    pub hex_top: u64,
    /// The hex view: whether its keys mean the character itself in the letters column rather than the
    /// two digits of a byte in the digits column, which is the side the caret was last placed on.
    pub hex_ascii: bool,
    /// In the digits column, the first digit typed and the byte it belongs to, waiting for its other
    /// half. Nothing is written until the pair is whole, so a byte is never left half changed.
    pub hex_pending: Option<(u64, u8)>,
    pub first_paint: Option<Instant>,
    pub dragging: bool,
    /// Whole lines dragged from the line numbers: the line pressed first, from its start to
    /// the next line's start.
    pub line_drag: Option<(u64, u64)>,
    pub width_cache: std::collections::HashMap<u64, u32>,
    pub width_cache_version: u64,
    /// Geometry of the last painted text area (hit testing in the self-test).
    pub text_rect: Option<egui::Rect>,
    /// Geometry of the last painted vertical scroll bar, whose marks are hit too (self-test).
    pub bar_rect: Option<egui::Rect>,
    /// Geometry of the Markdown rendering's text area, whose lines are hit too (tests read it).
    pub md_rect: Option<egui::Rect>,
    /// What the Markdown rendering painted last frame: the first words of the blocks it set, with what
    /// each was read as (tests read it).
    pub md_painted: Vec<(String, &'static str)>,
    /// Every link the rendering set last frame, with where clicking it goes. One entry per line its
    /// words wrap over, so a label over two lines can be hit on either one (tests read it).
    pub md_links: Vec<(egui::Rect, String)>,
    /// Every group of words the rendering set last frame, with the byte its first letter stands at:
    /// the places on the page a click can be answered, and with what (tests read it).
    pub md_hits: Vec<(egui::Rect, u64)>,
    /// Every mark the rendering laid behind its words last frame, with the bytes of the file it
    /// hides: the document's chosen words as they stand on the page, and where a find's match was
    /// set, which is what a search leaves lit (tests read it).
    pub md_marks: Vec<(egui::Rect, u64, u64)>,
    /// The strip the Markdown rendering scrolled by last frame, which is where its own marks are
    /// painted (tests read it).
    pub md_bar: Option<egui::Rect>,
    /// The pixel rows of that strip the marks filled last frame, so that a search lights a
    /// rendering the way it lights a file read as lines (tests read it).
    pub md_bar_rows: Vec<usize>,
    /// What the last press on that strip was asked to do: the byte the pixels named on their own,
    /// the mark the press answered to when a row near them held one, and the block the pane moved
    /// to (tests read it).
    pub md_bar_press: Option<(u64, Option<u64>, u64)>,
    /// A press out on the strip is answered with the strip over the pane, and egui takes the
    /// pane's keyboard back for that frame; this asks for it again on the next one.
    pub md_ask_focus: bool,
    /// What the scroll bar said about the pointer last frame, or `None` when it said nothing.
    pub bar_tip: Option<String>,
    pub cell: egui::Vec2,
    pub scroll_marks: crate::view::text_view::ScrollMarks,
    /// Highlighting state at the start of rows seen so far.
    pub hl: crate::view::hl_rows::HlCache,
    /// Column (block) selection, made with Alt+drag.
    pub block: Option<crate::view::block::Block>,
    pub block_drag: bool,
    /// More cursors (anchor, caret) besides `anchor`/`caret` (Ctrl+D, Ctrl+click, Alt+click).
    pub extra: Vec<(u64, u64)>,
    /// The cell column each cursor keeps through Up and Down (the main one, then `extra`'s);
    /// any other key forgets it.
    pub extra_goals: Vec<u32>,
    /// The document version the extra cursors belong to; any other edit drops them.
    pub extra_version: u64,
    /// The selection before an Alt+press, for adding a cursor when it turns out to be a click.
    pub alt_prev: Option<(u64, u64)>,
    /// The indentation step of code (cells) guessed from the start of the file, and the version
    /// it was guessed for.
    pub indent_unit: Option<(u64, u32)>,
    /// Indent guides painted in the last frame (tests read it).
    pub guides: usize,
    /// Sections painted in the last frame in a colour the line asked for rather than one the
    /// language did, with the block behind them (tests read it).
    pub painted: Vec<(String, egui::Color32, egui::Color32)>,
    /// What an input method is composing, drawn at the caret.
    pub preedit: crate::view::text_view::Preedit,
    /// Where the input method's window was asked to go in the last frame (tests read it).
    pub ime_rect: Option<egui::Rect>,
    /// Whether the text area held the keys in the last frame. Popups that answer to a key the
    /// editor also wants — word completion — need it to know when the person looked away.
    pub text_focused: bool,
}

impl ViewState {
    /// Centres the caret after a jump and counts the jump.
    pub fn center(&mut self) {
        self.center_caret = true;
        self.jumps += 1;
    }
}

impl Default for ViewState {
    fn default() -> Self {
        ViewState {
            jumps: 0,
            top: 0,
            scroll_x: 0.0,
            caret: 0,
            anchor: 0,
            desired_cell: None,
            menu_line: None,
            wrap: false,
            rows_on_screen: 40,
            text_cols: 120,
            max_cells: 0,
            scroll_to_caret: false,
            center_caret: false,
            pending_goto_line: None,
            wheel_rem: 0.0,
            hex_top: 0,
            hex_ascii: false,
            hex_pending: None,
            first_paint: None,
            dragging: false,
            line_drag: None,
            width_cache: std::collections::HashMap::new(),
            width_cache_version: 0,
            text_rect: None,
            bar_rect: None,
            md_rect: None,
            md_painted: Vec::new(),
            md_links: Vec::new(),
            md_hits: Vec::new(),
            md_marks: Vec::new(),
            md_bar: None,
            md_bar_rows: Vec::new(),
            md_bar_press: None,
            md_ask_focus: false,
            bar_tip: None,
            cell: egui::Vec2::ZERO,
            scroll_marks: Default::default(),
            hl: Default::default(),
            block: None,
            block_drag: false,
            extra: Vec::new(),
            extra_goals: Vec::new(),
            extra_version: 0,
            alt_prev: None,
            a11y_last: None,
            wrap_column: None,
            folds: Vec::new(),
            folds_version: 0,
            indent_unit: None,
            guides: 0,
            painted: Vec::new(),
            preedit: Default::default(),
            ime_rect: None,
            text_focused: false,
        }
    }
}

/// The highlighting checkpoints being found for a document (`VerilumeApp::hl_tick` starts it).
pub struct HlJob {
    pub version: u64,
    pub lang: crate::view::highlight::Lang,
    pub data: std::sync::Arc<std::sync::Mutex<std::sync::Arc<crate::view::hl_rows::HlIndex>>>,
    pub cancel: verilume::jobs::CancelToken,
}

/// Why a document is read-only: the fact the status bar's READ-ONLY field stands for, kept in one
/// place so the marker, its tip and the save guard describe the same boundary.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ReadOnlyReason {
    /// The rest of the file is still being unpacked; the copy cannot be edited yet.
    Growing,
    /// A merged log has no file of its own.
    Merged,
    /// A copy of a Parquet or Arrow file's rows; the original is never written back.
    ColumnarCopy,
    /// An unpacked, standard-input or downloaded temporary copy.
    TemporaryCopy,
    /// A file on a server or URL; nothing is written back to it.
    Remote,
    /// The file itself carries a read-only mark on disk.
    DiskReadOnly,
    /// Read-only by the person's choice.
    Chosen,
}

impl ReadOnlyReason {
    /// Whether the READ-ONLY field is a fact rather than a switch: a merged log has no file to
    /// write and a copy still being unpacked cannot be edited yet.
    pub fn locked(self) -> bool {
        matches!(self, Self::Growing | Self::Merged)
    }
}

pub struct Document {
    pub id: u64,
    pub path: Option<PathBuf>,
    pub title: String,
    pub buf: TextBuf,
    /// What the file was when this text was read from it: the unedited pieces are offsets into
    /// those bytes, so a write over the file is checked against this (see [`FileStamp`]).
    pub opened: FileStamp,
    pub line_ending: LineEnding,
    pub eol_on_save: Option<LineEnding>,
    /// With a conversion to LF or CRLF, a CR without LF after it becomes a line break too.
    pub eol_lone_cr: bool,
    pub looks_binary: bool,
    /// How the opening bytes were classified, with the evidence that decided it.
    pub class: verilume::encoding::FileClass,
    /// Byte runs the file holds that make no character in the encoding it is read as, counted when
    /// the text was installed over the first 128 KB (over the whole of a smaller file), and left
    /// empty when everything decoded. A sniff can pick an encoding the bytes do not fit, and the
    /// only sign of that is the marks in the text; this is the same sign in a number, which is what
    /// lets the status bar say so beside the name of the encoding and point at the menu that
    /// changes it. Reopening, reloading and saving install new text, and each one counts again.
    pub undecoded: Option<u64>,
    pub read_only: bool,
    pub hex: bool,
    pub undo: Vec<UndoGroup>,
    pub redo: Vec<UndoGroup>,
    pub version: u64,
    pub saved_version: u64,
    /// Identifies the current content; undoing back to the saved state clears "modified".
    content_state: u64,
    saved_content_state: u64,
    next_content_state: u64,
    pub view: ViewState,
    pub state: DocState,
    pub banner: Option<Banner>,
    pub index_cancel: CancelToken,
    pub watch_cancel: CancelToken,
    pub opened_at: Instant,
    pub open_elapsed: Option<Duration>,
    pub follow: bool,
    pub results: Option<super::search_panel::SearchResults>,
    pub filter: Option<super::filter_panel::FilterResults>,
    pub find_job: Option<super::search_panel::FindJob>,
    /// The find bar's count of the pattern's matches.
    pub match_count: Option<super::match_count::MatchCount>,
    /// The match Find next / previous selected last.
    pub last_found: Option<(u64, u64)>,
    /// The block the find bar is confined to while its `Sel` toggle stands, remembered because the
    /// step keys select the match they found and would otherwise narrow it to that one match.
    pub(crate) search_scope: Option<std::ops::Range<u64>>,
    /// Set by the find bar's own write (Replace current), which leaves the caret where the search
    /// went on from rather than where the person pointed: the block stands over it.
    pub(crate) scope_kept: bool,
    pub save_job: Option<super::ops::SaveJob>,
    pub close_after_save: bool,
    pub reload_prefix: Option<Vec<u64>>,
    /// A reload is on its way (follow switching to chunked reads, a rotation).
    pub reloading: bool,
    /// After the reload, put the caret at the end (a rotated log).
    pub reload_to_end: bool,
    /// How often the followed file was rotated.
    pub rotations: u32,
    /// The banner to show once the reload is done.
    pub banner_after_reload: Option<Banner>,
    /// Bookmarked line starts (sorted byte offsets).
    pub bookmarks: Vec<u64>,
    /// Notes on bookmarks, by their line starts (only bookmarked lines have one).
    pub bookmark_notes: BTreeMap<u64, String>,
    /// Offsets of the differences found by File → Compare (marked on the scrollbar).
    pub diff_marks: Vec<u64>,
    /// The compressed file this document is an unpacked copy of (`path` is the temporary copy).
    pub unpacked_from: Option<PathBuf>,
    /// `unpacked_from` is a Parquet or Arrow file, and this a copy of its rows.
    pub columnar: Option<verilume::columnar::Kind>,
    /// Some columns of it, or it as JSON Lines (opened from File → Parquet / Arrow file info…):
    /// not reopened by the session, and its choices are not remembered under the file's name.
    pub columnar_part: bool,
    /// The file's bytes as they are on disk, for a byte comparison: an archive, a compressed
    /// or a Parquet file is not unpacked. Not reopened by the session either.
    pub raw: bool,
    /// The file of the archive `unpacked_from` this is a copy of.
    pub member: Option<String>,
    /// `path` is a temporary copy (unpacked archive, standard input): Save means Save As, and
    /// the copy is deleted when the tab closes.
    pub temporary: bool,
    /// A file on an SSH server read in place: searches run there with grep.
    pub remote_ssh: Option<verilume::remote::SshFile>,
    /// The address of a remote file read in place or downloaded whole (its offsets are the
    /// remote file's): what an investigation case points to.
    pub remote_addr: Option<String>,
    /// Progress and cancellation of the open job (shown while a compressed file is unpacked).
    pub unpacking: Option<(verilume::jobs::Progress, CancelToken)>,
    /// The rest of an unpacked copy that is open already is still being unpacked.
    pub growing: Option<(verilume::jobs::Progress, CancelToken)>,
    /// Character count of the selection, cached.
    sel_chars: std::cell::Cell<Option<(SelKey, Option<u64>)>>,
    /// Second pane of a split view (shares caret and selection, scrolls independently).
    pub split: Option<PaneView>,
    pub active_pane: u8,
    /// Syntax highlighting override (None = from the file extension).
    pub lang: Option<crate::view::highlight::Lang>,
    /// Format guessed from the first lines, for files whose extension says nothing.
    pub sniffed_lang: crate::view::highlight::Lang,
    /// The file labels of a merged log (File → Merge logs by time), painted in their colours.
    pub merged: Option<super::merge_logs::MergeTags>,
    /// Time histogram (Search → Time histogram).
    pub timeline: Option<super::timeline::TimelineResults>,
    pub gaps: Option<super::gaps_panel::GapsResults>,
    pub patterns: Option<super::patterns_window::PatternsResults>,
    /// Web log report (Search → Web log report…).
    pub log_report: Option<super::log_report::ReportResults>,
    /// View → Alerts on new lines: the patterns and what matched.
    pub alerts: Option<super::alerts::Alerts>,
    /// File → SQL dump tables: the tables of the dump.
    pub sql_dump: Option<super::sql_dump::DumpResults>,
    /// Where the records of a CSV shown as a table start (quoted fields may hold line breaks).
    pub records: Option<crate::view::table_view::RecordsJob>,
    /// Highlighting checkpoints of a large document (see `HlIndex`).
    pub hl_index: Option<HlJob>,
    pub problems: Option<super::problems_panel::ProblemsResults>,
    pub chart: Option<super::column_chart::ChartResults>,
    pub json_check: Option<super::json_validate::JsonCheckResults>,
    pub json_diff: Option<super::json_diff_panel::JsonDiffResults>,
    /// Outline for View → JSON structure.
    pub json: Option<super::json_panel::JsonTree>,
    /// The blocks of the document, read for View → Markdown preview (see [`super::md_panel`]).
    pub md: Option<super::md_panel::MdResults>,
    /// How a Markdown file is shown: as its text, as the document it describes, or both beside each
    /// other at one place in the file.
    pub md_mode: super::md_panel::MdMode,
    /// Pinned tabs stay first and are not closed by "Close other tabs".
    pub pinned: bool,
    /// A session's filter, run once the document has opened.
    pub pending_filter: Option<super::sessions::SavedFilter>,
    /// Shown as a table (CSV / TSV); on by default for .csv and .tsv files.
    pub table: bool,
    pub table_state: crate::view::table_view::TableState,
    /// Position to restore once the file has opened (session restore, diff jumps).
    pub restore: Option<Restore>,
    /// What was remembered for the file, put back once it has opened.
    pub pending_opts: Option<super::extras::FileOpts>,
    /// The JSON path at the caret (status bar).
    pub json_crumb: Option<super::json_crumb::JsonCrumb>,
    /// View → Link scrolling: the tab that follows this one.
    pub link: Option<super::time_link::Link>,
    /// The line Go to this time in all tabs moved to (with the version it is for).
    pub time_mark: Option<(u64, u64)>,
    /// The encoding chosen with File → Reopen with encoding (`None`: detected).
    pub forced_enc: Option<verilume::encoding::Encoding>,
    /// Read-only because of the file (its attribute, an unpacked copy), not by choice.
    pub file_read_only: bool,
    last_indexed: u64,
}

#[derive(Clone, Debug, Default)]
pub struct Restore {
    pub caret: u64,
    pub top: u64,
    pub wrap: bool,
    pub bookmarks: Vec<u64>,
    /// Notes on the bookmarks: line start and text.
    pub notes: Vec<(u64, String)>,
    pub line: Option<u64>,
    /// Go to the end (follow mode from the command line).
    pub end: bool,
    /// Select this range (a match from Find in files).
    pub select: Option<(u64, u64)>,
    /// Run this filter (a session's).
    pub filter: Option<super::sessions::SavedFilter>,
}

/// What a document's file was when its text was read from it: a file with other bytes there is not
/// the one the unedited pieces are offsets into, so both a write and a re-attach are checked
/// against this. Length and change time alone miss an edit that kept them, which is what
/// [`verilume::witness`] is for.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FileStamp {
    witness: Witness,
}

impl FileStamp {
    pub fn of(source: &Source) -> FileStamp {
        FileStamp {
            witness: Witness::of(source),
        }
    }

    /// Whether `source` is the file as it was when this stamp was taken.
    pub fn matches(&self, source: &Source) -> bool {
        self.witness == Witness::of(source)
    }

    /// How the file `path` names is no longer the stamped file, or `None` when it is, when it is
    /// gone, or when the stamp came from a source with no file behind it.
    pub fn stale(&self, path: &std::path::Path) -> Option<Stale> {
        self.witness.stale(path)
    }

    /// Whether the file `path` names still holds the bytes this stamp was taken of.
    pub fn intact(&self, path: &std::path::Path) -> bool {
        self.witness.intact(path)
    }

    /// Which file this was taken of, as volume and number, or `None` when the file could not be
    /// asked, as for a document with no file behind it.
    pub fn file_id(&self) -> Option<(u64, u64)> {
        self.witness.file_id()
    }
}

/// Scroll state of the secondary split pane.
#[derive(Clone, Debug, Default)]
pub struct PaneView {
    pub top: u64,
    pub scroll_x: f32,
    pub wheel_rem: f32,
    pub rows_on_screen: usize,
    pub text_cols: usize,
    pub text_rect: Option<egui::Rect>,
    /// The pane's own scroll bar, so that painting it leaves the primary view's place kept.
    pub bar_rect: Option<egui::Rect>,
    pub bar_tip: Option<String>,
}

impl PaneView {
    /// Exchanges the scroll state with the document's primary view state.
    pub fn swap_with(&mut self, v: &mut ViewState) {
        std::mem::swap(&mut self.top, &mut v.top);
        std::mem::swap(&mut self.scroll_x, &mut v.scroll_x);
        std::mem::swap(&mut self.wheel_rem, &mut v.wheel_rem);
        std::mem::swap(&mut self.rows_on_screen, &mut v.rows_on_screen);
        std::mem::swap(&mut self.text_cols, &mut v.text_cols);
        std::mem::swap(&mut self.text_rect, &mut v.text_rect);
        std::mem::swap(&mut self.bar_rect, &mut v.bar_rect);
        std::mem::swap(&mut self.bar_tip, &mut v.bar_tip);
    }
}

/// .csv and .tsv files open as a table.
pub fn table_by_default(path: &std::path::Path) -> bool {
    matches!(
        crate::view::highlight::Lang::from_path(Some(path)),
        crate::view::highlight::Lang::Csv(_)
    )
}

/// An offset of the text before `range` (of `removed` bytes) moved to the text after it, which is
/// how bookmarks keep their lines and the search window keep its ends across an edit.
fn shift_over(range: &std::ops::Range<u64>, removed: u64, inserted: u64, b: u64) -> u64 {
    if b >= range.end && (b > range.start || removed > 0) {
        b - removed + inserted
    } else if b > range.start {
        range.start
    } else {
        b
    }
}

impl Document {
    /// Whether this tab shows the file `path` names - by the words of the name it was opened under,
    /// or by the volume and number those words reached. A volume that ignores the case of letters, a
    /// name in Apple's decomposed spelling and a symlink each give one file several names, and two
    /// tabs of one file let a save from either overwrite text the other never loaded. `here` is the
    /// identity of `path`, asked once for a lookup over every tab, and `None` when nothing is behind
    /// the name.
    pub fn shows(&self, path: &std::path::Path, here: Option<(u64, u64)>) -> bool {
        let Some(own) = self.path.as_deref() else {
            return false;
        };
        super::same_path(own, path)
            || matches!((self.opened.file_id(), here), (Some(a), Some(b)) if a == b)
    }

    /// Shows the file in the hex view, now or once it has opened (over what was remembered for
    /// it).
    pub fn show_hex(&mut self) {
        self.hex = true;
        if let Some(o) = self.pending_opts.as_mut() {
            o.hex = true;
        }
        self.view.scroll_to_caret = true;
    }

    /// Puts back what was remembered for the file, once it has opened.
    pub fn apply_opts(&mut self, o: super::extras::FileOpts) {
        self.forced_enc = o.enc;
        self.lang = o.lang;
        self.table = o.table;
        self.hex = o.hex;
        self.read_only |= o.read_only;
        self.view.wrap = o.wrap;
        self.table_state.pending = o.layout;
        if o.follow && !self.follow {
            self.follow = true;
            let len = self.buf.len();
            self.set_caret(len, false);
            if let Some(r) = self
                .restore
                .as_mut()
                .filter(|r| r.line.is_none() && r.select.is_none())
            {
                r.end = true;
            }
        }
    }

    pub fn loading(id: u64, path: PathBuf) -> Document {
        let title = path
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_else(|| file::display_path(&path));
        let table = table_by_default(&path);
        let src = Arc::new(Source::empty());
        let idx = LineIndex::new(0);
        Document {
            id,
            path: Some(path),
            title,
            buf: TextBuf::new(src.clone(), idx, verilume::encoding::Codec::utf8()),
            opened: FileStamp::of(&src),
            line_ending: LineEnding::Unknown,
            eol_on_save: None,
            eol_lone_cr: false,
            looks_binary: false,
            class: verilume::encoding::FileClass::Text,
            undecoded: None,
            read_only: false,
            hex: false,
            undo: Vec::new(),
            redo: Vec::new(),
            version: 0,
            saved_version: 0,
            content_state: 0,
            saved_content_state: 0,
            next_content_state: 1,
            view: ViewState::default(),
            state: DocState::Loading,
            banner: None,
            index_cancel: CancelToken::new(),
            watch_cancel: CancelToken::new(),
            opened_at: Instant::now(),
            open_elapsed: None,
            follow: false,
            results: None,
            filter: None,
            find_job: None,
            match_count: None,
            last_found: None,
            search_scope: None,
            scope_kept: false,
            save_job: None,
            close_after_save: false,
            reload_prefix: None,
            reloading: false,
            reload_to_end: false,
            rotations: 0,
            banner_after_reload: None,
            bookmarks: Vec::new(),
            bookmark_notes: BTreeMap::new(),
            diff_marks: Vec::new(),
            unpacked_from: None,
            columnar: None,
            columnar_part: false,
            raw: false,
            member: None,
            temporary: false,
            remote_ssh: None,
            remote_addr: None,
            unpacking: None,
            growing: None,
            sel_chars: std::cell::Cell::new(None),
            split: None,
            active_pane: 0,
            lang: None,
            sniffed_lang: crate::view::highlight::Lang::Plain,
            merged: None,
            timeline: None,
            gaps: None,
            patterns: None,
            log_report: None,
            alerts: None,
            sql_dump: None,
            records: None,
            hl_index: None,
            problems: None,
            chart: None,
            json_check: None,
            json_diff: None,
            json: None,
            md: None,
            md_mode: super::md_panel::MdMode::default(),
            pinned: false,
            pending_filter: None,
            table,
            table_state: Default::default(),
            restore: None,
            pending_opts: None,
            link: None,
            time_mark: None,
            json_crumb: None,
            forced_enc: None,
            file_read_only: false,
            last_indexed: 0,
        }
    }

    pub fn untitled(id: u64, n: usize) -> Document {
        let mut d = Document::loading(id, PathBuf::new());
        d.path = None;
        d.title = super::i18n::trf("Untitled-{n}", &[("n", &n.to_string())]);
        d.state = DocState::Ready;
        d
    }

    /// Installs a freshly opened source (initial open, reload or after save).
    /// Puts back unsaved edits from a recovery journal: the document is modified, with no undo.
    pub fn restore_edits(&mut self, buf: TextBuf) {
        self.buf = buf;
        self.undo.clear();
        self.redo.clear();
        self.version += 1;
        self.content_state = self.next_content_state;
        self.next_content_state += 1;
        self.view.caret = self.view.caret.min(self.buf.len());
        self.view.anchor = self.view.caret;
    }

    pub fn install(
        &mut self,
        source: Arc<Source>,
        det: Detected,
        prefix: Option<Vec<u64>>,
        waker: Waker,
    ) {
        // The old text is gone, so nothing a worker was finding in it can be answered from it
        // anymore. Stopping the workers here also hands back the snapshot they held, which is the
        // block cache and the mapping of a file that is no longer shown. The token for counting the
        // new text comes after that: stopping the workers stops the indexer as well, so the token
        // taken before it inherits a cancellation the indexer never comes back from, and every
        // file opened keeps estimated line numbers for the life of the tab.
        self.cancel_text_jobs();
        self.index_cancel = CancelToken::new();
        source.set_waker(waker.clone());
        // A count saved by an earlier run answers line numbers before a byte of the file is
        // counted; the prefix of an unchanged reload takes precedence over it, and a cache the
        // witness cannot vouch for is refused, not trusted.
        let cached = prefix.or_else(|| index_cache::restore(&source, det.codec));
        let index = match cached {
            Some(p) => LineIndex::with_prefix(source.len(), p),
            None => {
                let index = LineIndex::new(source.len());
                // Witnessed now, before the indexer has read anything: a file rewritten while it
                // is being counted then voids the answer instead of certifying it.
                if let (Some(dir), true) = (index_cache::folder(), source.path().is_some()) {
                    if !source.is_remote() && index_cache::worth(source.len()) {
                        index.remember(dir, Witness::of(&source));
                    }
                }
                index
            }
        };
        // A remote file read in parts is not indexed: that would download all of it. Line
        // numbers past the prefix it came with are estimates.
        if !index.is_done() && !source.is_remote() {
            index::spawn_indexer(
                source.clone(),
                det.codec,
                index.clone(),
                self.index_cancel.clone(),
                waker,
            );
        }
        self.buf = TextBuf::new(source, index, det.codec);
        self.opened = FileStamp::of(&self.buf.source);
        self.line_ending = det.line_ending;
        self.looks_binary = det.looks_binary;
        self.class = det.class;
        if det.looks_binary && self.banner.is_none() {
            self.banner = Some(Banner::Binary);
        }
        self.undo.clear();
        self.redo.clear();
        self.version += 1;
        self.saved_version = self.version;
        self.content_state = self.next_content_state;
        self.saved_content_state = self.content_state;
        self.next_content_state += 1;
        self.last_indexed = 0;
        let min = self.min_caret();
        self.view.caret = self.view.caret.clamp(min, self.buf.len());
        self.view.anchor = self.view.caret;
        self.view.top = self.view.top.min(self.buf.len());
        let head = self
            .buf
            .read(0..self.buf.len().min(16 * 1024))
            .map(|b| self.buf.codec.decode_lossy(&b))
            .unwrap_or_default();
        self.sniffed_lang = crate::view::highlight::Lang::sniff(&head);
        // A wrong encoding shows in the first kilobytes of a file, so this does not need to read far
        // to catch it; a remote file is left alone because reading it costs a round trip. Counted on
        // the same install that picks the encoding, so reopening with another one answers again.
        self.undecoded = if self.buf.source.is_remote() {
            None
        } else {
            self.buf
                .read(0..self.buf.len().min(128 * 1024))
                .map(|b| self.buf.codec.undecoded(&b))
                .filter(|n| *n > 0)
        };
        self.state = DocState::Ready;
    }

    /// The swaps of the undo and redo steps, for a save to carry them over; `None` without any.
    pub fn history(&self) -> Option<History> {
        let swaps = |g: &[UndoGroup]| g.iter().map(|g| g.swaps.clone()).collect::<Vec<_>>();
        (!self.undo.is_empty() || !self.redo.is_empty()).then(|| History {
            undo: swaps(&self.undo),
            redo: swaps(&self.redo),
        })
    }

    /// [`Self::install`] of the file this document was just saved to as it is, with the undo
    /// history kept: undoing past the save brings the text from before it back.
    pub fn install_saved(
        &mut self,
        source: Arc<Source>,
        mut det: Detected,
        prefix: Option<Vec<u64>>,
        rebased: Rebased,
        waker: Waker,
    ) {
        if source.len() != rebased.len {
            // Another program wrote to it already: the steps are not for this text.
            self.install(source, det, prefix, waker);
            return;
        }
        // The steps' text is read as before: a file saved empty tells nothing about it.
        det.codec = self.buf.codec;
        if det.line_ending == LineEnding::Unknown {
            det.line_ending = self.line_ending;
        }
        let (mut undo, mut redo) = (
            std::mem::take(&mut self.undo),
            std::mem::take(&mut self.redo),
        );
        let (state, lang) = (self.content_state, self.sniffed_lang);
        self.install(source, det, prefix, waker);
        if self.buf.is_empty() {
            self.sniffed_lang = lang;
        }
        self.content_state = state;
        self.saved_content_state = state;
        let history = self.buf.adopt(rebased);
        let keep = |groups: &mut Vec<UndoGroup>, swaps: Vec<Vec<Swap>>| {
            // The oldest ones may have been left out.
            groups.drain(..groups.len() - swaps.len());
            for (g, s) in groups.iter_mut().zip(swaps) {
                g.swaps = s;
            }
        };
        keep(&mut undo, history.undo);
        keep(&mut redo, history.redo);
        if let Some(last) = undo.last_mut() {
            // Typing on is a step of its own, so that Undo stops at the saved text.
            last.kind = EditKind::Other;
        }
        (self.undo, self.redo) = (undo, redo);
    }

    /// The format highlighting uses when none was chosen: from the extension, otherwise from
    /// the content.
    pub fn auto_lang(&self) -> crate::view::highlight::Lang {
        match crate::view::highlight::Lang::from_path(self.path.as_deref()) {
            crate::view::highlight::Lang::Plain => self.sniffed_lang,
            l => l,
        }
    }

    /// The format the document is highlighted as.
    /// The highlighting checkpoints for `lang`, when they belong to this version.
    pub fn hl_index(
        &self,
        lang: crate::view::highlight::Lang,
    ) -> Option<std::sync::Arc<crate::view::hl_rows::HlIndex>> {
        let j = self.hl_index.as_ref()?;
        (j.version == self.version && j.lang == lang).then(|| j.data.lock().unwrap().clone())
    }

    pub fn effective_lang(&self) -> crate::view::highlight::Lang {
        self.lang.unwrap_or_else(|| self.auto_lang())
    }

    pub fn is_modified(&self) -> bool {
        self.content_state != self.saved_content_state
    }

    /// Whether closing the document loses something. An untitled one whose text was all deleted
    /// is modified, but there is nothing in it to save.
    pub fn has_unsaved(&self) -> bool {
        self.is_modified() && !(self.path.is_none() && self.buf.is_empty())
    }

    pub fn is_ready(&self) -> bool {
        self.state == DocState::Ready
    }

    pub fn editable(&self) -> bool {
        self.is_ready() && !self.read_only && !self.hex && self.save_job.is_none()
    }

    /// Why this document is read-only, when it is. Derived from the document's own flags so the
    /// status bar, the dialogs and the save guard never disagree about the boundary.
    pub fn read_only_reason(&self) -> Option<ReadOnlyReason> {
        if !self.read_only {
            return None;
        }
        if self.growing.is_some() {
            return Some(ReadOnlyReason::Growing);
        }
        if self.merged.is_some() {
            return Some(ReadOnlyReason::Merged);
        }
        if self.remote_ssh.is_some() || self.remote_addr.is_some() {
            return Some(ReadOnlyReason::Remote);
        }
        if self.columnar.is_some() && self.temporary {
            return Some(ReadOnlyReason::ColumnarCopy);
        }
        if self.temporary {
            return Some(ReadOnlyReason::TemporaryCopy);
        }
        if self.file_read_only {
            return Some(ReadOnlyReason::DiskReadOnly);
        }
        Some(ReadOnlyReason::Chosen)
    }

    /// Whether the hex view may write bytes: the same grounds as [`Self::editable`] without the
    /// `!hex`, which is the one thing a document opened as hex is.
    pub fn hex_editable(&self) -> bool {
        self.is_ready() && !self.read_only && self.save_job.is_none()
    }

    /// Cancels every background job that finds something in the text the document holds — the
    /// work a document that got other text has no answer left for. Each of them holds a snapshot of
    /// the source as well, which is the block cache and the mapping of a file nobody shows anymore.
    /// The unpacking and the growing are not here: they write the text a document is opened to, so
    /// an open must not stop them (see [Document::cancel_jobs]).
    pub fn cancel_text_jobs(&mut self) {
        self.index_cancel.cancel();
        if let Some(r) = &self.results {
            r.cancel.cancel();
        }
        if let Some(r) = &self.filter {
            r.cancel.cancel();
        }
        if let Some(t) = &self.timeline {
            t.cancel.cancel();
        }
        if let Some(g) = &self.gaps {
            g.cancel.cancel();
        }
        if let Some(m) = &self.md {
            m.cancel.cancel();
        }
        if let Some(p) = &self.patterns {
            p.cancel.cancel();
        }
        if let Some(r) = &self.log_report {
            r.cancel.cancel();
        }
        if let Some(r) = &self.sql_dump {
            r.cancel.cancel();
        }
        if let Some(r) = &self.records {
            r.cancel.cancel();
        }
        if let Some(h) = &self.hl_index {
            h.cancel.cancel();
        }
        if let Some(p) = &self.problems {
            p.cancel.cancel();
        }
        if let Some(c) = &self.chart {
            c.cancel.cancel();
        }
        if let Some(j) = &self.json_check {
            j.cancel.cancel();
        }
        if let Some(c) = &self.match_count {
            c.cancel.cancel();
        }
        if let Some(j) = &self.json_diff {
            j.cancel.cancel();
        }
        if let Some(j) = self.find_job.take() {
            j.cancel.cancel();
        }
    }

    /// The jobs of the text and the workers unpacking the file this document was opened to. A
    /// document that loses its file has to stop those too; one that merely gets other text does not,
    /// because the unpacking is what writes the text it is waiting for.
    pub fn cancel_jobs(&mut self) {
        self.cancel_text_jobs();
        if let Some((_, c)) = &self.unpacking {
            c.cancel();
        }
        if let Some((_, c)) = &self.growing {
            c.cancel();
        }
    }

    /// Re-attaches the buffer (keeping all edits) to the reopened file, when it is still the
    /// file as it was opened (`opened`): the unedited text is offsets into it, and over a file
    /// that changed since (another program wrote it) they would show, and later save, other
    /// bytes. Returns whether it did; otherwise the document is left as it is.
    pub fn rebind(&mut self, source: Arc<Source>, opened: FileStamp, waker: Waker) -> bool {
        if !opened.matches(&source) {
            return false;
        }
        self.index_cancel = CancelToken::new();
        source.set_waker(waker.clone());
        let index = LineIndex::new(source.len());
        if !source.is_remote() {
            index::spawn_indexer(
                source.clone(),
                self.buf.codec,
                index.clone(),
                self.index_cancel.clone(),
                waker,
            );
        }
        self.buf = self.buf.with_source(source, index);
        self.opened = FileStamp::of(&self.buf.source);
        self.last_indexed = 0;
        self.state = DocState::Ready;
        true
    }

    pub fn min_caret(&self) -> u64 {
        (self.buf.codec.bom_len as u64).min(self.buf.len())
    }

    pub fn selection(&self) -> (u64, u64) {
        let (a, b) = (self.view.anchor, self.view.caret);
        (a.min(b), a.max(b))
    }

    pub fn has_selection(&self) -> bool {
        self.view.anchor != self.view.caret
    }

    /// The text a tool over whole lines works on: the selection when there is one, and the whole
    /// document from its first writable line when the caret sits on nothing. Line tools such as the
    /// column sort and the prefix and suffix pass read and write this, so the lines their
    /// dialogs show are the lines their buttons change.
    pub fn selection_or_all(&self) -> std::ops::Range<u64> {
        let (s, e) = self.selection();
        if s == e {
            self.min_caret()..self.buf.len()
        } else {
            s..e
        }
    }

    /// The block a search is confined to while the find bar's `Sel` toggle stands: the region that
    /// was selected when it was set, and not whatever the caret sits on now — the step keys select
    /// the match they found, which would otherwise narrow the block to that single match. A click
    /// outside a match moves it to the new selection, collapsing the selection lets go of it, and
    /// the toggle going off drops it.
    pub fn scope_for(&mut self, in_selection: bool) -> Option<std::ops::Range<u64>> {
        if !in_selection {
            self.search_scope = None;
            return None;
        }
        let kept = std::mem::take(&mut self.scope_kept);
        let sel = self.selection();
        if kept || self.last_found == Some(sel) {
            return self.search_scope.clone();
        }
        if sel.0 == sel.1 {
            self.search_scope = None;
            return None;
        }
        self.search_scope = Some(sel.0..sel.1);
        self.search_scope.clone()
    }

    /// Tells the find bar that the caret it is about to leave is its own doing, so that the block its
    /// `Sel` toggle stands on is not read as a place the person pointed at instead.
    pub fn keep_scope(&mut self) {
        self.scope_kept = true;
    }

    /// The range a search of this document covers: the block while `Sel` stands on one, the whole
    /// text otherwise. Read-only, so a count running in the background can be checked against it
    /// every frame; `scope_for` is what settles the block when a search actually runs.
    pub fn scope_range(&self, in_selection: bool) -> std::ops::Range<u64> {
        match (in_selection, self.search_scope.as_ref()) {
            (true, Some(w)) => w.clone(),
            _ => 0..self.buf.len(),
        }
    }

    /// Moves the end of the block by the bytes a batch replace added to the text inside it. A batch
    /// records no per-edit shifts, so the net change of the buffer is all there is to go by, and it
    /// is enough: the replaced text is the block itself, so its beginning stands where it was.
    pub fn scope_grew(&mut self, delta: i64) {
        if let Some(w) = self.search_scope.as_mut() {
            w.end = (w.end as i64 + delta).clamp(w.start as i64, self.buf.len() as i64) as u64;
        }
    }

    /// The block, with its ends back inside the text.
    fn clamp_search_scope(&mut self) {
        let len = self.buf.len();
        if let Some(w) = self.search_scope.as_mut() {
            w.start = w.start.min(len);
            w.end = w.end.clamp(w.start, len);
        }
    }

    /// Keeps the search window on the same text across an edit of `range`, as `shift_bookmarks`
    /// does for the marks.
    fn shift_search_scope(&mut self, range: &std::ops::Range<u64>, removed: u64, inserted: u64) {
        let Some(w) = self.search_scope.as_mut() else {
            return;
        };
        let (start, end) = (w.start, w.end);
        w.start = shift_over(range, removed, inserted, start);
        w.end = shift_over(range, removed, inserted, end).max(w.start);
    }

    /// An offset moved into the text and onto a character boundary.
    pub fn fit_caret(&self, off: u64) -> u64 {
        let off = off.clamp(self.min_caret(), self.buf.len());
        self.buf.snap_char(off).max(self.min_caret())
    }

    pub fn set_caret(&mut self, off: u64, extend: bool) {
        let off = self.fit_caret(off);
        self.view.caret = off;
        if !extend {
            self.view.anchor = off;
        }
        self.view.scroll_to_caret = true;
    }

    pub fn select(&mut self, start: u64, end: u64) {
        self.view.anchor = self.fit_caret(start);
        self.view.caret = self.fit_caret(end);
        self.view.scroll_to_caret = true;
        self.view.desired_cell = None;
    }

    /// Called every frame: lets line counts catch up with the background indexer.
    pub fn tick(&mut self) -> bool {
        if self.is_ready()
            && (self.buf.index.failed() || self.buf.source.has_io_error())
            && self.banner.is_none()
        {
            self.banner = Some(Banner::Error(super::i18n::tr("Reading the file failed (was it removed, truncated or is the drive unavailable?). Display may be incomplete.").into()));
        }
        let idx = self.buf.index.indexed_bytes();
        let mut changed = false;
        if idx != self.last_indexed {
            self.last_indexed = idx;
            if self.buf.has_inexact() {
                changed |= self.buf.refresh_counts(512);
            }
        }
        changed
    }

    // ------------------------------------------------------------------------------------------
    // Editing.

    fn push_undo(
        &mut self,
        swaps: Vec<Swap>,
        sel_before: (u64, u64),
        sel_after: (u64, u64),
        kind: EditKind,
    ) {
        self.redo.clear();
        let now = Instant::now();
        let state_before = self.content_state;
        self.content_state = self.next_content_state;
        self.next_content_state += 1;
        if let Some(last) = self.undo.last_mut() {
            let coalesce = kind != EditKind::Other
                && last.kind == kind
                && now.duration_since(last.at) < Duration::from_millis(1500)
                && last.sel_after == sel_before;
            if coalesce {
                last.swaps.extend(swaps);
                last.sel_after = sel_after;
                last.at = now;
                last.state_after = self.content_state;
                return;
            }
        }
        self.undo.push(UndoGroup {
            swaps,
            sel_before,
            sel_after,
            kind,
            at: now,
            state_before,
            state_after: self.content_state,
            edits: Vec::new(),
        });
        if self.undo.len() > 10_000 {
            // A block, not one group: dropping the oldest edit on every keystroke would shift the
            // whole history each time, and the history is ten thousand groups deep.
            self.undo.drain(..5_000);
        }
    }

    /// Replaces `range` with `bytes` (already encoded) and moves the caret after the insertion.
    pub fn edit(&mut self, range: std::ops::Range<u64>, bytes: &[u8], kind: EditKind) {
        if !self.editable() {
            return;
        }
        let sel_before = (self.view.anchor, self.view.caret);
        let swap = self.buf.replace(range.clone(), bytes);
        self.shift_bookmarks(range.clone(), bytes.len() as u64);
        self.shift_search_scope(&range, range.end - range.start, bytes.len() as u64);
        let caret = range.start.min(self.buf.len()) + bytes.len() as u64;
        self.version += 1;
        self.view.anchor = caret;
        self.view.caret = caret;
        self.view.desired_cell = None;
        self.view.scroll_to_caret = true;
        self.push_undo(vec![swap], sel_before, (caret, caret), kind);
        if let Some(g) = self.undo.last_mut() {
            g.edits
                .push((range.start, range.end - range.start, bytes.len() as u64));
        }
    }

    /// Writes over the bytes at `range`, which is the hex view's own way of changing a file and the
    /// only caller: it refuses anything the text commands go through, so that a binary never takes
    /// an edit meant for the character it looks like. Nothing here lengthens the file — a slip of a
    /// key cannot shift a byte of what follows it — and each byte stands as its own undo step, so
    /// walking back a run of them stops where the person stopped rather than a word earlier. The
    /// caret is left after what was written, which is the byte column moving along, and not at the
    /// place a text insertion would put it.
    pub fn write_hex(&mut self, range: std::ops::Range<u64>, bytes: &[u8]) -> bool {
        if !self.is_ready() || self.read_only || self.save_job.is_some() {
            return false;
        }
        let (start, end) = (range.start, range.end);
        if end < start || end > self.buf.len() || end - start != bytes.len() as u64 {
            return false;
        }
        let sel_before = (self.view.anchor, self.view.caret);
        let swap = self.buf.replace(start..end, bytes);
        self.version += 1;
        // The file is no longer the folder's, so the caret sits where the writing left off. A byte
        // of a binary is not a character, and undo reads the position back through the text rules,
        // which can settle it on the nearest whole one; the number it lands on is still the one the
        // row shows.
        let after = end.min(self.buf.len().saturating_sub(1));
        self.view.anchor = after;
        self.view.caret = after;
        self.view.desired_cell = None;
        self.view.scroll_to_caret = true;
        self.push_undo(vec![swap], sel_before, (after, after), EditKind::Other);
        true
    }

    /// Records an externally built swap (batch replace, duplicate line) as one undo step.
    pub fn record(&mut self, swap: Swap, sel_after: (u64, u64)) {
        let sel_before = (self.view.anchor, self.view.caret);
        self.clamp_bookmarks();
        self.clamp_search_scope();
        self.version += 1;
        // A selection given from before a batch edit may now be past the end or inside a
        // character (a replacement of another length before it).
        let sel_after = (self.fit_caret(sel_after.0), self.fit_caret(sel_after.1));
        self.view.anchor = sel_after.0;
        self.view.caret = sel_after.1;
        self.view.scroll_to_caret = true;
        self.push_undo(vec![swap], sel_before, sel_after, EditKind::Other);
    }

    pub fn insert_text(&mut self, text: &str) {
        let (s, e) = self.selection();
        let bytes = self.buf.codec.encode(text);
        let kind = if text.chars().count() <= 2 && !text.contains('\n') {
            EditKind::Typing
        } else {
            EditKind::Other
        };
        self.edit(s..e, &bytes, kind);
    }

    pub fn delete_selection(&mut self) -> bool {
        let (s, e) = self.selection();
        if s == e {
            return false;
        }
        self.edit(s..e, &[], EditKind::Other);
        true
    }

    /// `off` moved off the middle of a CRLF pair: past it going right, before it going left.
    pub fn off_crlf(&self, off: u64, right: bool) -> u64 {
        let cr = self.buf.codec.cr_unit().len() as u64;
        let nl = self.buf.codec.nl_unit().len() as u64;
        if off < cr || off + nl > self.buf.len() {
            return off;
        }
        match self.crlf_before(off + nl) {
            Some(n) if n == cr + nl && right => off + nl,
            Some(n) if n == cr + nl => off - cr,
            _ => off,
        }
    }

    /// Length of a CRLF pair ending at `off`, if any.
    pub fn crlf_before(&self, off: u64) -> Option<u64> {
        let codec = self.buf.codec;
        let cr = codec.cr_unit();
        let nl = codec.nl_unit();
        let n = (cr.len() + nl.len()) as u64;
        if off < n || codec.nl != verilume::encoding::NlByte::Lf {
            return None;
        }
        let b = self.buf.read(off - n..off)?;
        (b.starts_with(cr) && b[cr.len()..] == *nl).then_some(n)
    }

    pub fn backspace(&mut self) {
        if self.delete_selection() {
            return;
        }
        let c = self.view.caret;
        if c <= self.min_caret() {
            return;
        }
        let start = match self.crlf_before(c) {
            Some(n) => c - n,
            None => self.buf.prev_char(c),
        };
        self.edit(start.max(self.min_caret())..c, &[], EditKind::Delete);
    }

    pub fn delete_forward(&mut self) {
        if self.delete_selection() {
            return;
        }
        let c = self.view.caret;
        if c >= self.buf.len() {
            return;
        }
        let mut end = self.buf.next_char(c);
        let cr = self.buf.codec.cr_unit().len() as u64;
        let nl = self.buf.codec.nl_unit().len() as u64;
        if let Some(n) = self.crlf_before((c + cr + nl).min(self.buf.len())) {
            if c + n == (c + cr + nl).min(self.buf.len()) {
                end = c + n;
            }
        }
        let sel = (self.view.anchor, self.view.caret);
        let swap = self.buf.replace(c..end, &[]);
        self.version += 1;
        self.view.scroll_to_caret = true;
        self.push_undo(vec![swap], sel, sel, EditKind::Delete);
    }

    /// Keeps bookmarks on their lines across an edit of `range` replaced by `inserted` bytes.
    fn shift_bookmarks(&mut self, range: std::ops::Range<u64>, inserted: u64) {
        if self.bookmarks.is_empty() {
            return;
        }
        let removed = range.end - range.start;
        let shift = |b: u64| shift_over(&range, removed, inserted, b);
        for b in &mut self.bookmarks {
            *b = shift(*b);
        }
        self.bookmarks.dedup();
        if !self.bookmark_notes.is_empty() {
            // Two notes whose lines became one are both kept.
            let mut notes = BTreeMap::new();
            for (b, n) in std::mem::take(&mut self.bookmark_notes) {
                notes
                    .entry(shift(b))
                    .and_modify(|x: &mut String| {
                        x.push_str("; ");
                        x.push_str(&n);
                    })
                    .or_insert(n);
            }
            self.bookmark_notes = notes;
        }
    }

    /// Drops bookmarks that no longer fit (after batch edits or undo/redo).
    fn clamp_bookmarks(&mut self) {
        let len = self.buf.len();
        self.bookmarks.retain(|&b| b <= len);
        self.bookmark_notes.retain(|&b, _| b <= len);
    }

    /// Bookmarks and their notes, as restored from a session (those past the end are dropped).
    pub fn set_bookmarks(&mut self, bookmarks: Vec<u64>, notes: Vec<(u64, String)>) {
        let len = self.buf.len();
        self.bookmarks = bookmarks.into_iter().filter(|&b| b <= len).collect();
        self.bookmarks.sort_unstable();
        self.bookmarks.dedup();
        self.bookmark_notes = notes
            .into_iter()
            .filter(|(b, n)| !n.is_empty() && self.bookmarks.binary_search(b).is_ok())
            .collect();
    }

    /// The notes on bookmarks, in line order.
    pub fn notes_list(&self) -> Vec<(u64, String)> {
        self.bookmark_notes
            .iter()
            .map(|(b, n)| (*b, n.clone()))
            .collect()
    }

    /// Removes all bookmarks and their notes.
    pub fn clear_bookmarks(&mut self) {
        self.bookmarks.clear();
        self.bookmark_notes.clear();
    }

    /// Puts a note on the bookmark at line start `ls`, bookmarking the line when it is not; an
    /// empty note takes the note away and keeps the bookmark.
    pub fn set_bookmark_note(&mut self, ls: u64, note: &str) {
        if let Err(i) = self.bookmarks.binary_search(&ls) {
            self.bookmarks.insert(i, ls);
        }
        // Kept as typed (a space typed last stays); a note of only spaces is none.
        if note.trim().is_empty() {
            self.bookmark_notes.remove(&ls);
        } else {
            self.bookmark_notes.insert(ls, note.to_string());
        }
    }

    /// The start of the caret's line (for a note on it).
    pub fn caret_line_start(&self) -> Option<u64> {
        self.line_bounds(self.view.caret, LINE_CMD_LIMIT)
            .map(|b| b.0)
    }

    /// Adds or removes the bookmark of the line holding `off`, which is what a click on the gutter does.
    pub fn toggle_bookmark_at(&mut self, off: u64) {
        let Some((ls, _, _)) = self.line_bounds(off, LINE_CMD_LIMIT) else {
            return;
        };
        match self.bookmarks.binary_search(&ls) {
            Ok(i) => {
                self.bookmarks.remove(i);
                self.bookmark_notes.remove(&ls);
            }
            Err(i) => self.bookmarks.insert(i, ls),
        }
    }

    /// Moves to the next (or previous) bookmark, wrapping around.
    /// Goes to the next (or previous) difference of a comparison, around the ends; returns its
    /// number and the count.
    pub fn goto_diff(&mut self, forward: bool) -> Option<(usize, usize)> {
        let n = self.diff_marks.len();
        if n == 0 {
            return None;
        }
        let here = self
            .line_bounds(self.view.caret, 64 * 1024)
            .map(|b| b.0)
            .unwrap_or(self.view.caret);
        let i = if forward {
            self.diff_marks.iter().position(|&o| o > here).unwrap_or(0)
        } else {
            self.diff_marks
                .iter()
                .rposition(|&o| o < here)
                .unwrap_or(n - 1)
        };
        let len = self.buf.len();
        self.set_caret(self.diff_marks[i].min(len).max(self.min_caret()), false);
        self.view.center();
        Some((i + 1, n))
    }

    pub fn goto_bookmark(&mut self, forward: bool) {
        if self.bookmarks.is_empty() {
            return;
        }
        let c = self.view.caret;
        let line_start = self
            .line_bounds(c, LINE_CMD_LIMIT)
            .map(|b| b.0)
            .unwrap_or(c);
        let target = if forward {
            self.bookmarks
                .iter()
                .copied()
                .find(|&b| b > line_start)
                .unwrap_or(self.bookmarks[0])
        } else {
            self.bookmarks
                .iter()
                .rev()
                .copied()
                .find(|&b| b < line_start)
                .unwrap_or(*self.bookmarks.last().unwrap())
        };
        self.set_caret(target, false);
        self.view.center();
    }

    pub fn undo(&mut self) {
        // Not while a save runs: the saved file replaces the buffer when it ends.
        if !self.is_ready() || self.save_job.is_some() {
            return;
        }
        if let Some(mut g) = self.undo.pop() {
            for s in g.swaps.iter_mut().rev() {
                self.buf.step(s, false);
            }
            for &(at, removed, inserted) in g.edits.iter().rev() {
                let back = at..at + inserted;
                self.shift_bookmarks(back.clone(), removed);
                self.shift_search_scope(&back, inserted, removed);
            }
            self.version += 1;
            self.view.anchor = self.fit_caret(g.sel_before.0);
            self.view.caret = self.fit_caret(g.sel_before.1);
            self.view.scroll_to_caret = true;
            self.content_state = g.state_before;
            self.redo.push(g);
            self.clamp_bookmarks();
            self.clamp_search_scope();
        }
    }

    pub fn redo(&mut self) {
        if !self.is_ready() || self.save_job.is_some() {
            return;
        }
        if let Some(mut g) = self.redo.pop() {
            for s in &mut g.swaps {
                self.buf.step(s, true);
            }
            for &(at, removed, inserted) in &g.edits {
                let fwd = at..at + removed;
                self.shift_bookmarks(fwd.clone(), inserted);
                self.shift_search_scope(&fwd, removed, inserted);
            }
            self.version += 1;
            self.view.anchor = self.fit_caret(g.sel_after.0);
            self.view.caret = self.fit_caret(g.sel_after.1);
            self.view.scroll_to_caret = true;
            self.content_state = g.state_after;
            self.undo.push(g);
            self.clamp_bookmarks();
            self.clamp_search_scope();
        }
    }

    /// Joins the last `n` undo steps into one, which is how a macro that ran a dozen operations
    /// comes back with a single Ctrl+Z rather than a dozen of them. The edits keep their order, so
    /// the joined step restores each state in turn, and it carries no per-edit shifts: bookmarks
    /// stay inside the text as they do over a batch replace, and the caret is the one the last step
    /// left. Doing it to one step, or to more steps than the file has, changes nothing.
    pub fn merge_undo(&mut self, n: usize) {
        if n < 2 || self.undo.len() < n {
            return;
        }
        let mut groups: Vec<UndoGroup> = self.undo.split_off(self.undo.len() - n);
        let mut merged = groups.remove(0);
        merged.kind = EditKind::Other;
        merged.at = Instant::now();
        merged.edits.clear();
        for g in groups {
            merged.swaps.extend(g.swaps);
            merged.sel_after = g.sel_after;
            merged.state_after = g.state_after;
        }
        self.clamp_bookmarks();
        self.undo.push(merged);
    }

    /// The word at the caret for decoding: the run of characters around it up to white space,
    /// quotes and angle brackets. `None` when there is none.
    pub fn token_at_caret(&self) -> Option<std::ops::Range<u64>> {
        let caret = self.view.caret;
        let (start, end, _) = self.line_bounds(caret, 64 * 1024)?;
        let bytes = self.buf.read(start..end)?;
        let text = self.buf.codec.decode_lossy(&bytes);
        if self.buf.codec.encode(&text) != *bytes {
            return None;
        }
        let at = self
            .buf
            .codec
            .decode_lossy(&bytes[..((caret.max(start) - start) as usize).min(bytes.len())])
            .len();
        let stop = |c: char| c.is_whitespace() || "\"'<>`".contains(c);
        let lo = text[..at]
            .rfind(stop)
            .map(|i| i + text[i..].chars().next().map_or(1, char::len_utf8))
            .unwrap_or(0);
        let hi = text[at..].find(stop).map(|i| at + i).unwrap_or(text.len());
        if lo >= hi {
            return None;
        }
        let enc = |s: &str| self.buf.codec.encode(s).len() as u64;
        Some(start + enc(&text[..lo])..start + enc(&text[..hi]))
    }

    /// Bounds of the real line containing `off`: (start, content_end, next_line_start).
    /// Scans at most `limit` bytes in each direction.
    pub fn line_bounds(&self, off: u64, limit: u64) -> Option<(u64, u64, u64)> {
        let codec = self.buf.codec;
        let unit = codec.unit() as u64;
        let len = self.buf.len();
        let lo = off.saturating_sub(limit);
        let lo = lo - lo % unit;
        let before = self.buf.read(lo..off)?;
        let start = match codec.rfind_nl(&before, lo) {
            Some(i) => lo + i as u64 + unit,
            // The first line starts after a byte order mark: it is not text, and a line
            // command (delete, duplicate, comment) must not take it along.
            None if lo == 0 => self.min_caret().min(off),
            None => return None,
        };
        let hi = (off + limit).min(len);
        let after = self.buf.read(off..hi)?;
        let (ce, next) = match codec.find_nl(&after, off) {
            Some(i) => {
                let nl = off + i as u64;
                let cr = codec.cr_unit();
                let mut ce = nl;
                if codec.nl == verilume::encoding::NlByte::Lf
                    && i >= cr.len()
                    && &after[i - cr.len()..i] == cr
                {
                    ce -= cr.len() as u64;
                }
                (ce, nl + unit)
            }
            None if hi == len => (len, len),
            None => return None,
        };
        Some((start, ce, next))
    }

    /// Lines (and whether that count is exact), characters (for selections up to
    /// [`SEL_CHARS_MAX`]) and bytes of the selection. The character count is cached.
    pub fn selection_stats(&self) -> Option<(u64, bool, Option<u64>, u64)> {
        let (s, e) = self.selection();
        if s == e {
            return None;
        }
        let unit = self.buf.codec.unit() as u64;
        let (a, ea) = self.buf.line_of(s);
        // A selection that ends at a line start (a triple click) does not count that line.
        let (b, eb) = self.buf.line_of(e.saturating_sub(unit).max(s));
        let key = (s, e, self.version);
        let chars = match self.sel_chars.get() {
            Some((k, n)) if k == key => n,
            _ => {
                let n = (e - s <= SEL_CHARS_MAX)
                    .then(|| {
                        self.buf
                            .read(s..e)
                            .map(|bytes| self.buf.codec.decode_lossy(&bytes).chars().count() as u64)
                    })
                    .flatten();
                if n.is_some() {
                    self.sel_chars.set(Some((key, n)));
                }
                n
            }
        };
        Some((b - a + 1, ea && eb, chars, e - s))
    }

    /// Milliseconds between the timestamps of the first and the last selected line, when the
    /// selection spans lines that both start with a time.
    pub fn selection_time_delta(&self) -> Option<i64> {
        let (s, e) = self.selection();
        let e = e.saturating_sub(self.buf.codec.unit() as u64).max(s);
        let a = self.line_bounds(s, 64 * 1024)?.0;
        let b = self.line_bounds(e, 64 * 1024)?.0;
        if a == b {
            return None;
        }
        let (x, y) = (
            verilume::timestamp::stamp_at(&self.buf, a)?,
            verilume::timestamp::stamp_at(&self.buf, b)?,
        );
        (x.has_date == y.has_date).then_some(y.ms - x.ms)
    }

    /// Selects the whole line containing `off` including its line break (triple click).
    pub fn select_line(&mut self, off: u64) {
        if let Some((ls, next)) = self.line_range(off) {
            self.select(ls, next);
            self.view.scroll_to_caret = false;
        }
    }

    /// The line holding `off`, from its start to the next line's start (or the end of the text).
    pub fn line_range(&self, off: u64) -> Option<(u64, u64)> {
        let (ls, _ce, next) = self.line_bounds(off, LINE_CMD_LIMIT)?;
        Some((ls.max(self.min_caret()), next))
    }

    pub fn duplicate_line(&mut self) {
        if !self.editable() {
            return;
        }
        let (s, e) = self.selection();
        if s != e {
            let pieces = self.buf.copy_pieces(s..e);
            let swap = self.buf.insert_pieces(e, pieces);
            self.record(swap, (e, e + (e - s)));
            return;
        }
        let Some((ls, _ce, next)) = self.line_bounds(self.view.caret, LINE_CMD_LIMIT) else {
            self.banner = Some(Banner::Info(
                super::i18n::tr("Line is too long to duplicate").into(),
            ));
            return;
        };
        let caret = self.view.caret;
        let len = self.buf.len();
        if next == len && !self.ends_with_nl() {
            // Last line without newline: insert "\n" + line.
            let nl = self.buf.codec.line_break(self.line_ending);
            let mut pieces = self.buf.copy_pieces(ls..len);
            let sel = (self.view.anchor, self.view.caret);
            let s1 = self.buf.replace(len..len, &nl);
            let at = self.buf.len();
            let s2 = self.buf.insert_pieces(at, std::mem::take(&mut pieces));
            self.version += 1;
            let nc = caret + (len - ls) + nl.len() as u64;
            self.view.anchor = nc;
            self.view.caret = nc;
            self.push_undo(vec![s1, s2], sel, (nc, nc), EditKind::Other);
        } else {
            let pieces = self.buf.copy_pieces(ls..next);
            let swap = self.buf.insert_pieces(next, pieces);
            let nc = caret + (next - ls);
            self.record(swap, (nc, nc));
        }
    }

    /// The line's own leading spaces and tabs within `from..to`, the same 256-byte cap the
    /// auto-indent of a new line takes; unlike `indent_of_line` it does not stop at the caret.
    fn leading_indent(&self, from: u64, to: u64) -> Vec<u8> {
        let Some(b) = self.buf.read(from..to.min(from + 256)) else {
            return Vec::new();
        };
        let codec = self.buf.codec;
        let mut out = Vec::new();
        let mut i = 0;
        while i < b.len() {
            let (c, l) = codec.decode_char(&b[i..]);
            if c != ' ' && c != '\t' {
                break;
            }
            out.extend_from_slice(&b[i..i + l]);
            i += l;
        }
        out
    }

    /// An empty line carrying the caret line's own indent, inserted above or below it with the
    /// caret left on the new line.
    pub fn insert_line(&mut self, above: bool) {
        if !self.editable() {
            return;
        }
        let Some((ls, _ce, next)) = self.line_bounds(self.view.caret, LINE_CMD_LIMIT) else {
            self.banner = Some(Banner::Info(
                super::i18n::tr("Line is too long to insert a line beside it").into(),
            ));
            return;
        };
        let br = self.buf.codec.line_break(self.line_ending);
        let ind = self.leading_indent(ls, next);
        let (at, bytes, caret) = if above {
            (ls, [ind.as_slice(), &br].concat(), ls + ind.len() as u64)
        } else if next == self.buf.len() && !self.ends_with_nl() {
            // A bare last line needs its own break before a line can follow it.
            let len = self.buf.len();
            (
                len,
                [br.as_slice(), ind.as_slice()].concat(),
                len + br.len() as u64 + ind.len() as u64,
            )
        } else {
            (
                next,
                [ind.as_slice(), &br].concat(),
                next + ind.len() as u64,
            )
        };
        self.edit(at..at, &bytes, EditKind::Other);
        self.set_caret(caret, false);
    }

    fn ends_with_nl(&self) -> bool {
        let len = self.buf.len();
        let u = self.buf.codec.nl_unit();
        len >= u.len() as u64
            && self
                .buf
                .read(len - u.len() as u64..len)
                .is_some_and(|b| *b == *u)
    }

    pub fn delete_line(&mut self) {
        if !self.editable() {
            return;
        }
        let Some((ls, _ce, next)) = self.line_bounds(self.view.caret, LINE_CMD_LIMIT) else {
            self.banner = Some(Banner::Info(
                super::i18n::tr("Line is too long to delete with this command; select it instead")
                    .into(),
            ));
            return;
        };
        self.delete_lines(ls..next);
    }

    /// The whole lines the selection (or the column block) touches, or the caret's line. `None`:
    /// the first or the last of them is too long for line commands.
    pub fn selected_lines(&self) -> Option<std::ops::Range<u64>> {
        let (s, e) = match self.view.block {
            Some(b) => b.span(),
            None => self.selection(),
        };
        let first = self.line_range(s)?;
        let last = self.line_range(e)?;
        // A selection up to the start of a line does not touch that line.
        let end = if self.view.block.is_none() && s < e && last.0 == e {
            e
        } else {
            last.1
        };
        Some(first.0..end)
    }

    /// Puts a copy of whole lines after them, the caret at its start.
    pub fn duplicate_lines(&mut self, lines: std::ops::Range<u64>) {
        let Some(mut bytes) = self.buf.read(lines.clone()).map(|b| b.into_owned()) else {
            return;
        };
        let mut start = lines.end;
        if lines.end == self.buf.len() && !self.ends_with_nl() {
            let br = self.buf.codec.line_break(self.line_ending);
            start += br.len() as u64;
            bytes.splice(0..0, br);
        }
        self.edit(lines.end..lines.end, &bytes, EditKind::Other);
        self.set_caret(start, false);
    }

    /// Deletes whole lines, `lines` from the start of the first to the start of the next.
    pub fn delete_lines(&mut self, lines: std::ops::Range<u64>) {
        if !self.editable() {
            return;
        }
        let (ls, next) = (lines.start, lines.end);
        let start = if next == self.buf.len() && ls > self.min_caret() && !self.ends_with_nl() {
            // Last line: also remove the preceding line break.
            self.crlf_before(ls)
                .map(|n| ls - n)
                .unwrap_or(ls.saturating_sub(self.buf.codec.unit() as u64))
        } else {
            ls
        };
        self.edit(start..next, &[], EditKind::Other);
        let c = self.view.caret.min(self.buf.len());
        self.set_caret(c, false);
    }

    fn move_line_too_long(&mut self) {
        self.banner = Some(Banner::Info(
            super::i18n::tr("Line is too long to move with this command").into(),
        ));
    }

    /// Edit → Move line up / down: swaps the whole lines the touch stands on — the selection's, the
    /// block's, or the caret's line — with the neighbouring line above or below, as one undo step.
    /// The caret travels with its lines, and the first or the last line of the file stays put, there
    /// being no other side to swap with. Moving the file's last line up when it has no line break of
    /// its own is the one swap that needs a break written, because the line it passes over would
    /// otherwise end up glued behind it.
    pub fn move_lines(&mut self, up: bool) {
        if !self.editable() {
            return;
        }
        let Some(lines) = self.selected_lines() else {
            self.move_line_too_long();
            return;
        };
        let (s, e) = (lines.start, lines.end);
        let unit = self.buf.codec.unit() as u64;
        let sel_before = (self.view.anchor, self.view.caret);
        if up {
            if s <= self.min_caret() {
                return;
            }
            let prev = self.line_bounds(s - unit, LINE_CMD_LIMIT);
            let Some((ps, _, _)) = prev else {
                self.move_line_too_long();
                return;
            };
            let block = self.buf.copy_pieces(s..e);
            let blen = e - s;
            let mut swaps = Vec::new();
            let glued = e == self.buf.len() && !self.ends_with_nl();
            swaps.push(self.buf.insert_pieces(ps, block));
            let mut grown = blen;
            if glued {
                let br = self.buf.codec.line_break(self.line_ending);
                let nb = br.len() as u64;
                swaps.push(self.buf.replace((ps + blen)..(ps + blen), &br));
                grown += nb;
            }
            // The original lines, shifted past the copy, and the break that ended the line above
            // them when the copy needs one of its own.
            let cut = if glued {
                let br_before = self
                    .crlf_before(s)
                    .unwrap_or(unit)
                    .min(s - self.min_caret());
                (s - br_before + grown)..(e + grown)
            } else {
                (s + grown)..(e + grown)
            };
            swaps.push(self.buf.replace(cut, &[]));
            self.version += 1;
            let delta = ps as i64 - s as i64;
            self.view.block = None;
            self.view.anchor = (sel_before.0 as i64 + delta) as u64;
            self.view.caret = (sel_before.1 as i64 + delta) as u64;
            self.view.desired_cell = None;
            self.view.scroll_to_caret = true;
            self.clamp_bookmarks();
            self.clamp_search_scope();
            self.push_undo(
                swaps,
                sel_before,
                (self.view.anchor, self.view.caret),
                EditKind::Other,
            );
        } else {
            if e >= self.buf.len() {
                return;
            }
            let Some((_, _, nx)) = self.line_bounds(e, LINE_CMD_LIMIT) else {
                self.move_line_too_long();
                return;
            };
            let glued_below = nx == self.buf.len() && !self.ends_with_nl();
            let (swaps, delta) = if glued_below {
                // The line below ends the file without a break: the break that separated the two
                // travels down with them, and the moved lines end the file bare as its last line did.
                if nx - s > LINE_CMD_LIMIT {
                    self.move_line_too_long();
                    return;
                }
                let (Some(a), Some(b)) = (
                    self.buf.read(s..e).map(|x| x.into_owned()),
                    self.buf.read(e..nx).map(|x| x.into_owned()),
                ) else {
                    return;
                };
                let bl = self.crlf_before(e).unwrap_or(unit);
                let br = self.buf.codec.line_break(self.line_ending);
                let nb = br.len() as u64;
                let mut out = b;
                out.extend_from_slice(&br);
                out.extend_from_slice(&a[..(a.len() as u64 - bl) as usize]);
                (
                    vec![self.buf.replace(s..nx, &out)],
                    (nx - e) as i64 + nb as i64 - bl as i64,
                )
            } else {
                let block = self.buf.copy_pieces(s..e);
                let s1 = self.buf.insert_pieces(nx, block);
                let s2 = self.buf.replace(s..e, &[]);
                (vec![s1, s2], (nx - e) as i64)
            };
            self.version += 1;
            self.view.block = None;
            self.view.anchor = (sel_before.0 as i64 + delta) as u64;
            self.view.caret = (sel_before.1 as i64 + delta) as u64;
            self.view.desired_cell = None;
            self.view.scroll_to_caret = true;
            self.clamp_bookmarks();
            self.clamp_search_scope();
            self.push_undo(
                swaps,
                sel_before,
                (self.view.anchor, self.view.caret),
                EditKind::Other,
            );
        }
    }

    /// Edit → Toggle comment: the selected lines (or the caret's) commented out with `c`, or
    /// uncommented when they all are, as one undo step. Selected lines stay selected; a caret
    /// keeps its place in the text.
    pub fn toggle_comment(
        &mut self,
        c: crate::view::highlight::Comment,
    ) -> Result<(), &'static str> {
        if !self.editable() {
            return Err("The document is read-only (Edit → Read-only).");
        }
        let (s, e) = self.selection();
        // A selection ending at the start of a line leaves that line out.
        let last = if e > s {
            self.buf.prev_char(e).max(s)
        } else {
            e
        };
        let too_long = "Line is too long to comment with this command";
        let (ls, _, _) = self.line_bounds(s, LINE_CMD_LIMIT).ok_or(too_long)?;
        let (_, end, _) = self.line_bounds(last, LINE_CMD_LIMIT).ok_or(too_long)?;
        if end - ls > LINE_CMD_LIMIT {
            return Err("Select less text to comment it out (up to 8 MB).");
        }
        let codec = self.buf.codec;
        let bytes = self.buf.read(ls..end).ok_or("Could not read the text.")?;
        let text = codec.decode_lossy(&bytes);
        if codec.encode(&text) != *bytes {
            return Err("The lines contain bytes that are not valid in this encoding; commenting them would change them.");
        }
        let (new, changes) = crate::view::highlight::toggle_comment(&text, c);
        let out = codec.encode(&new);
        let caret = self.view.caret;
        self.edit(ls..end, &out, EditKind::Other);
        let new_end = ls + out.len() as u64;
        if s != e {
            self.select(ls, new_end);
            return Ok(());
        }
        // One line: the caret moves with the text after the change.
        let caret = match changes.first() {
            Some(&(at, removed, inserted)) => {
                let at_off = ls + codec.encode(&text[..at]).len() as u64;
                let rem = codec.encode(&text[at..at + removed]).len() as u64;
                let ins = codec.encode(&new[at..at + inserted]).len() as u64;
                if caret >= at_off + rem {
                    caret - rem + ins
                } else if caret > at_off {
                    at_off
                } else {
                    caret
                }
            }
            None => caret,
        };
        self.set_caret(caret.min(new_end), false);
        Ok(())
    }

    /// Edit → Insert date/time on every line the selection touches: `text` written at the start of
    /// each of them, or at its end with `at_end`, as one undo step. Lines with nothing but spaces on
    /// them are left as they are when `skip_empty` says so. The count returned is of the lines the
    /// text went into; the block stays selected, which is where the stamping can be seen.
    pub fn stamp_lines(
        &mut self,
        text: &str,
        at_end: bool,
        skip_empty: bool,
    ) -> Result<usize, &'static str> {
        if !self.editable() {
            return Err("The document is read-only (Edit → Read-only).");
        }
        let (s, e) = self.selection();
        // A selection ending at the start of a line leaves that line out.
        let last = if e > s {
            self.buf.prev_char(e).max(s)
        } else {
            e
        };
        let too_many = "Select less text to stamp (up to 8 MB).";
        let (ls, _, _) = self.line_bounds(s, LINE_CMD_LIMIT).ok_or(too_many)?;
        let (_, end, _) = self.line_bounds(last, LINE_CMD_LIMIT).ok_or(too_many)?;
        if end - ls > LINE_CMD_LIMIT {
            return Err(too_many);
        }
        let codec = self.buf.codec;
        let bytes = self.buf.read(ls..end).ok_or("Could not read the text.")?;
        let body = codec.decode_lossy(&bytes);
        if codec.encode(&body) != *bytes {
            return Err("The lines hold bytes that are not valid in this encoding; writing into them would change them.");
        }
        let mut out = String::with_capacity(body.len() + text.len() * 16);
        let mut stamped = 0usize;
        let mut rest: &str = &body;
        while !rest.is_empty() {
            // The line and what follows it, cut at the break; the break is put back unchanged so a
            // file keeps the line endings it came with.
            let cut = rest.find('\n').map(|i| i + 1).unwrap_or(rest.len());
            let (line, tail) = rest.split_at(cut);
            let (content, term) = match line.strip_suffix('\n') {
                Some(l) => match l.strip_suffix('\r') {
                    Some(c) => (&l[..c.len()], "\r\n"),
                    None => (l, "\n"),
                },
                None => (line, ""),
            };
            if skip_empty && content.trim().is_empty() {
                out.push_str(line);
            } else if at_end {
                out.push_str(content);
                out.push_str(text);
                out.push_str(term);
                stamped += 1;
            } else {
                out.push_str(text);
                out.push_str(content);
                out.push_str(term);
                stamped += 1;
            }
            rest = tail;
        }
        if stamped == 0 {
            return Err("Nothing to stamp: every line the selection touches is empty.");
        }
        let enc = codec.encode(&out);
        self.edit(ls..end, &enc, EditKind::Other);
        let new_end = ls + enc.len() as u64;
        self.select(ls, new_end);
        Ok(stamped)
    }

    /// Edit → Bookmarks → Copy bookmarked lines and Extract bookmarked lines: the text of the lines
    /// the bookmarks sit on, each with the break it came with, in the order the file has them, beside
    /// the count of the lines it holds. Only the marked lines are read, so a big file costs its
    /// bookmarks and not its size. A line whose bytes the document's encoding cannot make back is
    /// refused rather than sent on changed, because what comes back goes to the clipboard or into a
    /// file of its own.
    pub fn bookmark_lines_text(&self, marks: &[u64]) -> Result<(String, usize), &'static str> {
        if marks.is_empty() {
            return Err("No line of this file carries a bookmark.");
        }
        let codec = self.buf.codec;
        let mut out = String::new();
        let mut taken = 0usize;
        let mut last = None;
        for &b in marks {
            let Some((ls, _, next)) = self.line_bounds(b, LINE_CMD_LIMIT) else {
                return Err("Line is too long to copy with this command");
            };
            // Two bookmarks on one line copy that line once.
            if last == Some(ls) {
                continue;
            }
            last = Some(ls);
            let raw = self.buf.read(ls..next).ok_or("Could not read the text.")?;
            let text = codec.decode_lossy(&raw);
            if codec.encode(&text) != *raw {
                return Err("The bookmarked lines hold bytes that are not valid in this encoding; copying them would change them.");
            }
            out.push_str(&text);
            taken += 1;
        }
        Ok((out, taken))
    }

    /// Edit → Bookmarks → Delete bookmarked lines (`drop_marked`) and Delete lines without a bookmark
    /// (the other way round): the lines that go are cut as one batch, so a single Ctrl+Z brings the
    /// file back whole, and the bookmarks and their notes move onto the lines that stay. The count is
    /// the lines that were bookmarked, which is what each of the two commands speaks about.
    /// `limit` is the setting of File → Save options, which says how many separate edits the undo
    /// stack is worth holding; the document does not know it, since the setting belongs to the app.
    pub fn drop_marked_lines(
        &mut self,
        marks: &[u64],
        drop_marked: bool,
        limit: usize,
    ) -> Result<usize, &'static str> {
        if !self.editable() {
            return Err("The document is read-only (Edit → Read-only).");
        }
        if marks.is_empty() {
            return Err("No line of this file carries a bookmark.");
        }
        let len = self.buf.len();
        // What stands before the first line (a byte-order mark) is not a line and stays where it is.
        let bom = self.buf.codec.bom_len as u64;
        // The lines the bookmarks sit on, each with its break, joined where they touch.
        let mut marked: Vec<std::ops::Range<u64>> = Vec::new();
        for &b in marks {
            let Some((ls, _, next)) = self.line_bounds(b, LINE_CMD_LIMIT) else {
                return Err("Line is too long to delete with this command; select it instead");
            };
            match marked.last_mut() {
                Some(last) if last.end >= ls => last.end = last.end.max(next),
                _ => marked.push(ls..next),
            }
        }
        let mut gone: Vec<std::ops::Range<u64>> = Vec::new();
        if drop_marked {
            gone = marked.clone();
        } else {
            let mut pos = bom;
            for m in &marked {
                if m.start > pos {
                    gone.push(pos..m.start);
                }
                pos = pos.max(m.end);
            }
            if pos < len {
                gone.push(pos..len);
            }
        }
        if gone.len() > limit {
            return Err("Too many separate lines to delete at once.");
        }
        let count = marked.len();
        let notes = std::mem::take(&mut self.bookmark_notes);
        let edits: Vec<(std::ops::Range<u64>, Vec<u8>)> =
            gone.into_iter().map(|r| (r, Vec::new())).collect();
        let batch = self.buf.snapshot().build_batch(&edits);
        let (s, _) = self.selection();
        let swap = self.buf.apply_batch(batch);
        self.record(swap, (s, s));
        let new_len = self.buf.len();
        self.set_caret(s.min(new_len), false);
        if drop_marked {
            self.bookmarks.clear();
        } else {
            // The lines that stayed are the marked ones, in order, from where the mark of the file
            // ends; their bookmarks and notes move with them.
            let mut at = bom;
            let mut kept = Vec::with_capacity(marked.len());
            let mut kept_notes = Vec::new();
            for m in &marked {
                kept.push(at);
                if let Some(n) = notes.get(&m.start) {
                    kept_notes.push((at, n.clone()));
                }
                at += m.end - m.start;
            }
            self.bookmarks = kept;
            self.bookmark_notes = kept_notes.into_iter().collect();
        }
        Ok(count)
    }

    /// The start of the line after the one at `start`, scanning at most `limit` bytes; `None` when
    /// the line break lies beyond that limit.
    fn line_after(&self, start: u64, limit: u64) -> Option<u64> {
        const WINDOW: u64 = 4 * 1024;
        let codec = self.buf.codec;
        let unit = codec.unit() as u64;
        let len = self.buf.len();
        let hi = start.saturating_add(limit).min(len);
        let mut pos = start;
        while pos < hi {
            let end = (pos + WINDOW).min(hi);
            let bytes = self.buf.read(pos..end)?;
            if let Some(i) = codec.find_nl(&bytes, pos) {
                return Some(pos + i as u64 + unit);
            }
            pos = end;
        }
        (hi == len).then_some(len)
    }

    /// The bookmarks of the lines the selection touches, flipped: Ctrl+F2 on a block marks the block,
    /// as it does in UltraEdit and EmEditor, because the lines of interest are marked as a run and not
    /// one at a time. The count is the lines that gained a mark.
    pub fn toggle_marked_lines(&mut self) -> Result<usize, &'static str> {
        let too_long = "Line is too long to bookmark with this command";
        let Some(lines) = self.selected_lines() else {
            return Err(too_long);
        };
        // The starts of the touched lines, gathered before anything changes, so that a refusal leaves
        // the marks as they stood.
        let mut starts: Vec<u64> = Vec::new();
        let mut pos = lines.start;
        while pos < lines.end {
            let Some(next) = self.line_after(pos, LINE_CMD_LIMIT) else {
                return Err(too_long);
            };
            starts.push(pos);
            pos = next;
            // Walking a whole huge file line by line, and remembering a mark for each of its lines, is
            // the work that would hang the window; the count is known no cheaper than by walking.
            if starts.len() > MARK_LIMIT {
                return Err("Too many lines to bookmark at once.");
            }
        }
        let taken = std::mem::take(&mut self.bookmarks);
        let mut kept: Vec<u64> = Vec::with_capacity(taken.len() + starts.len());
        let mut added = 0usize;
        // The block flips and the rest of the file stays, which is the symmetric difference of two
        // lists the file already holds in order.
        let mut i = 0usize;
        let mut j = 0usize;
        while i < taken.len() || j < starts.len() {
            let in_block = j < starts.len() && (i >= taken.len() || starts[j] <= taken[i]);
            if in_block {
                if i < taken.len() && taken[i] == starts[j] {
                    self.bookmark_notes.remove(&starts[j]);
                    i += 1;
                } else {
                    kept.push(starts[j]);
                    added += 1;
                }
                j += 1;
            } else {
                kept.push(taken[i]);
                i += 1;
            }
        }
        self.bookmarks = kept;
        Ok(added)
    }

    /// Leading whitespace of the line containing `off` (for auto-indent).
    pub fn indent_of_line(&self, off: u64) -> Vec<u8> {
        let Ok(seg) = rows::seg_containing(&self.buf, off) else {
            return Vec::new();
        };
        if !seg.line_start {
            return Vec::new();
        }
        let end = off.min(seg.content_end).min(seg.start + 256);
        let Some(b) = self.buf.read(seg.start..end) else {
            return Vec::new();
        };
        let codec = self.buf.codec;
        let mut out = Vec::new();
        let mut i = 0;
        while i < b.len() {
            let (c, l) = codec.decode_char(&b[i..]);
            if c == ' ' || c == '\t' {
                out.extend_from_slice(&b[i..i + l]);
                i += l;
            } else {
                break;
            }
        }
        out
    }

    pub fn newline(&mut self) {
        let mut bytes = self.buf.codec.line_break(self.line_ending);
        bytes.extend(self.indent_of_line(self.view.caret));
        let (s, e) = self.selection();
        self.edit(s..e, &bytes, EditKind::Other);
    }

    /// Selection text for the clipboard if it is small enough to copy synchronously.
    pub fn selection_text(&self, max: u64) -> Option<Result<String, u64>> {
        let (s, e) = self.selection();
        if s == e {
            return None;
        }
        if e - s > max {
            return Some(Err(e - s));
        }
        let b = self.buf.read(s..e)?;
        Some(Ok(self.buf.codec.decode_lossy(&b)))
    }

    /// Goes to 1-based `line`; estimated positions are refined once the index catches up.
    pub fn goto_line(&mut self, line: u64) {
        let target = line.max(1) - 1;
        let (off, exact) = match self.buf.line_start(target) {
            Some(x) => x,
            None => {
                let (n, _) = self.buf.line_count();
                self.buf
                    .line_start(n.saturating_sub(1))
                    .unwrap_or((self.buf.len(), false))
            }
        };
        let off = if exact {
            off
        } else {
            rows::seg_start(&self.buf, off).unwrap_or(off)
        };
        let off = off.max(self.min_caret());
        self.set_caret(off, false);
        self.view.center();
        self.view.pending_goto_line = if exact { None } else { Some((target, off)) };
    }

    /// Refines an estimated go-to once the index covers the requested line.
    pub fn refine_goto(&mut self) {
        if let Some((target, off)) = self.view.pending_goto_line {
            if self.view.caret != off || self.has_selection() {
                self.view.pending_goto_line = None;
                return;
            }
            if let Some((o, true)) = self.buf.line_start(target) {
                let o = o.max(self.min_caret());
                self.set_caret(o, false);
                self.view.center_caret = true;
                self.view.pending_goto_line = None;
            }
        }
    }

    pub fn goto_offset(&mut self, off: u64) {
        let off = self.buf.snap_char(off.min(self.buf.len()));
        self.set_caret(off, false);
        self.view.center();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_file_stamp_tells_a_rewritten_file_apart() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("t.txt");
        std::fs::write(&path, "hello world").unwrap();
        let open = || Source::open(&path, verilume::file::OpenMode::Auto).unwrap();
        let stamp = FileStamp::of(&open());
        assert!(stamp.matches(&open()));
        // As long, other bytes, written later.
        let then = std::fs::metadata(&path).unwrap().modified().unwrap();
        std::fs::write(&path, "jello world").unwrap();
        let f = std::fs::File::options().write(true).open(&path).unwrap();
        f.set_modified(then + Duration::from_secs(10)).unwrap();
        drop(f);
        assert!(!stamp.matches(&open()));
        std::fs::write(&path, "hello world!").unwrap();
        assert!(!stamp.matches(&open()));
    }

    /// The case a length and a change time cannot see, which is what the stamp holds a witness for:
    /// the same number of bytes written over the file with its time put back. A re-attach here would
    /// point the unedited text at another program's bytes.
    #[test]
    fn a_file_stamp_sees_an_edit_that_kept_the_length_and_the_time() {
        use std::io::{Seek, SeekFrom, Write};
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("fixed.txt");
        std::fs::write(&path, "hello world").unwrap();
        let open = || Source::open(&path, verilume::file::OpenMode::Auto).unwrap();
        let stamp = FileStamp::of(&open());
        let then = std::fs::metadata(&path).unwrap().modified().unwrap();
        let mut f = std::fs::File::options().write(true).open(&path).unwrap();
        f.seek(SeekFrom::Start(6)).unwrap();
        f.write_all(b"WORLD").unwrap();
        f.sync_all().unwrap();
        drop(f);
        let f = std::fs::File::options().write(true).open(&path).unwrap();
        f.set_modified(then).unwrap();
        drop(f);
        let m = std::fs::metadata(&path).unwrap();
        assert_eq!((m.len(), m.modified().unwrap()), (11, then));
        assert!(!stamp.matches(&open()), "only the windows noticed");
        assert_eq!(stamp.stale(&path), Some(Stale::Rewritten));
        assert!(!stamp.intact(&path));
    }

    /// The name a system hands back is not always the name that was asked with: a link, a volume
    /// that ignores the case of letters, and Apple's decomposed spelling each give one file several
    /// of them. Two tabs of one file are not a nuisance only - a save from either overwrites bytes
    /// the other never read.
    #[test]
    fn a_tab_recognizes_its_file_under_another_name() {
        let (dir, d) = doc(b"hello");
        let own = d.path.clone().unwrap();
        assert!(d.shows(&own, verilume::file::file_id(&own)));
        // Another file, written the same: neither the words nor the numbers agree.
        let other = dir.path().join("other.txt");
        std::fs::write(&other, "hello").unwrap();
        assert!(!d.shows(&other, verilume::file::file_id(&other)));
        // The one file through a link: the words differ, the file does not, which is the whole
        // point of asking the volume and number as well.
        #[cfg(unix)]
        {
            let link = dir.path().join("alias.txt");
            std::os::unix::fs::symlink(&own, &link).unwrap();
            assert!(
                !crate::app::same_path(&own, &link),
                "the lexical answer was supposed to miss"
            );
            assert!(d.shows(&link, verilume::file::file_id(&link)));
        }
        // A name with nothing behind it, as a save target that was never written: the words answer.
        let gone = dir.path().join("gone.txt");
        assert!(!d.shows(&gone, None));
        // An untitled tab shows no file at all.
        let mut blank = Document::loading(2, PathBuf::new());
        blank.path = None;
        assert!(!blank.shows(&own, verilume::file::file_id(&own)));
    }

    fn doc(bytes: &[u8]) -> (tempfile::TempDir, Document) {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("t.txt");
        std::fs::write(&path, bytes).unwrap();
        let src = Arc::new(Source::open(&path, verilume::file::OpenMode::Auto).unwrap());
        let det = verilume::encoding::detect(&src.read(0..src.len()).unwrap(), true);
        let mut d = Document::loading(1, path);
        d.install(src, det, None, verilume::jobs::noop_waker());
        (dir, d)
    }

    fn bytes(d: &Document) -> Vec<u8> {
        d.buf.read(0..d.buf.len()).unwrap().to_vec()
    }

    /// The number the status bar prints beside the name of the encoding is counted by the install that
    /// picks the encoding, so a file shown under a code page it is not in reports the sequences that
    /// do not decode, and the same file reopened under the right one has nothing left to report.
    #[test]
    fn a_wrong_encoding_installed_counts_what_does_not_decode() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("gbk.txt");
        // "中文" in GBK, with a line ending so nothing is cut in half.
        std::fs::write(&path, [0xD6u8, 0xD0, 0xCE, 0xC4, b'\n']).unwrap();
        let src = Arc::new(Source::open(&path, verilume::file::OpenMode::Auto).unwrap());
        let head = src.read(0..src.len()).unwrap().to_vec();
        let as_utf8 = Detected {
            codec: verilume::encoding::Codec::utf8(),
            line_ending: LineEnding::Lf,
            looks_binary: false,
            class: verilume::encoding::FileClass::Text,
        };
        let mut d = Document::loading(1, path.clone());
        d.install(src.clone(), as_utf8, None, verilume::jobs::noop_waker());
        assert_eq!(
            d.undecoded,
            Some(4),
            "a file read as UTF-8 while it is in GBK has to say so"
        );
        let mut right = Document::loading(2, path);
        right.install(
            src,
            verilume::encoding::detect(&head, true),
            None,
            verilume::jobs::noop_waker(),
        );
        assert_eq!(
            right.undecoded, None,
            "the encoding the file is really in has nothing to report"
        );
    }

    /// What the count of a file opened from disk has to end in: `install` stops the workers that
    /// were finding things in the text it replaces, and the token for the new count has to be taken
    /// after that. A token taken before inherits the cancellation the old workers got, which the new
    /// indexer answers by finishing nothing at all — no failure, no done — so the tab shows estimated
    /// line numbers for as long as it is open.
    #[test]
    fn installing_a_file_indexes_it_to_the_end() {
        let mut text = Vec::new();
        for _ in 0..5_000 {
            text.extend_from_slice(&[b'x'; 60]);
            text.push(b'\n');
        }
        let (_t, d) = doc(&text);
        let until = Instant::now() + Duration::from_secs(20);
        while !d.buf.index.is_done() && Instant::now() < until {
            std::thread::sleep(Duration::from_millis(20));
        }
        assert!(
            !d.buf.index.failed() && d.buf.index.is_done(),
            "the count of an opened file never finished: {} of {} bytes indexed",
            d.buf.index.indexed_bytes(),
            d.buf.index.len()
        );
        assert_eq!(
            d.buf.index.total_lines(),
            Some(5_001),
            "the finished count answers the line numbers"
        );
    }

    /// Notes stay on their bookmarks' lines through edits, undo and redo; two lines joined keep
    /// both notes.
    #[test]
    fn bookmark_notes_follow_their_lines() {
        let (_t, mut d) = doc(b"one\ntwo\nthree\n");
        let notes = |d: &Document| (d.bookmarks.clone(), d.notes_list());
        let start = (vec![4, 8], vec![(4, "b".to_string()), (8, "c".to_string())]);
        d.set_bookmarks(
            vec![8, 4, 99],
            vec![(4, "b".into()), (8, "c".into()), (0, "x".into())],
        );
        assert_eq!(
            notes(&d),
            start,
            "past the end and unbookmarked notes are dropped"
        );
        d.set_caret(0, false);
        d.insert_text("zero\n");
        assert_eq!(d.bookmarks, [9, 13]);
        assert_eq!(d.bookmark_notes.get(&13).map(String::as_str), Some("c"));
        d.undo();
        assert_eq!(notes(&d), start);
        d.redo();
        assert_eq!(d.bookmarks, [9, 13]);
        // Deleting "two\n" puts both bookmarks on one line.
        d.select(9, 13);
        d.insert_text("");
        assert_eq!(notes(&d), (vec![9], vec![(9, "b; c".to_string())]));
        d.set_bookmark_note(9, "  ");
        assert!(d.bookmark_notes.is_empty() && d.bookmarks == [9]);
        d.set_bookmark_note(0, "start ");
        assert_eq!(notes(&d), (vec![0, 9], vec![(0, "start ".to_string())]));
        d.set_caret(2, false);
        d.toggle_marked_lines().unwrap();
        assert_eq!(
            notes(&d),
            (vec![9], vec![]),
            "a removed bookmark takes its note"
        );
    }

    /// The bookmark line commands: the marked lines in the file's order, the cut made each way round
    /// as one undo step, the marks riding onto the lines that stay, and a block getting its marks with
    /// one press.
    #[test]
    fn bookmark_lines_are_copied_cut_and_marked_as_a_block() {
        let (_t, mut d) = doc(b"alpha\nbravo\ncharlie\ndelta\n");
        // Two marks on one line, and a note, on top of the line starts.
        d.set_bookmarks(vec![13, 12, 0], vec![(12, "third".into())]);
        let m = d.bookmarks.clone();
        let (text, n) = d.bookmark_lines_text(&m).unwrap();
        assert_eq!(
            (text.as_str(), n),
            ("alpha\ncharlie\n", 2),
            "each marked line once, in the order the file has them"
        );
        d.clear_bookmarks();
        assert_eq!(
            d.bookmark_lines_text(&d.bookmarks.clone()),
            Err("No line of this file carries a bookmark.")
        );
        d.set_bookmarks(vec![12, 0], vec![(12, "third".into())]);
        // The marked lines go, and one Ctrl+Z brings the file back whole.
        let m = d.bookmarks.clone();
        assert_eq!(
            d.drop_marked_lines(&m, true, crate::app::ops::UNDO_THRESHOLD),
            Ok(2)
        );
        assert_eq!(bytes(&d), b"bravo\ndelta\n");
        assert!(d.bookmarks.is_empty() && d.bookmark_notes.is_empty());
        d.undo();
        assert_eq!(bytes(&d), b"alpha\nbravo\ncharlie\ndelta\n");
        // The other way round keeps them, with the marks and the note moved onto what stayed — here
        // onto lines that do not begin at the head of the file, so the offset of each is worth checking.
        d.set_bookmarks(vec![20, 6], vec![(20, "last".into())]);
        let m = d.bookmarks.clone();
        assert_eq!(
            d.drop_marked_lines(&m, false, crate::app::ops::UNDO_THRESHOLD),
            Ok(2)
        );
        assert_eq!(bytes(&d), b"bravo\ndelta\n");
        assert_eq!(d.bookmarks, [0, 6]);
        assert_eq!(d.bookmark_notes.get(&6).map(String::as_str), Some("last"));
        // A read-only document refuses the cut.
        d.read_only = true;
        let m = d.bookmarks.clone();
        assert_eq!(
            d.drop_marked_lines(&m, true, crate::app::ops::UNDO_THRESHOLD),
            Err("The document is read-only (Edit → Read-only).")
        );
        d.read_only = false;
        // The limit is the setting's own number rather than a constant. Two marked lines that touch
        // are one run, so a file whose marks are apart is the one that tests it: under a limit of
        // one the cut is refused with the file and the marks left whole, and under two it goes as a
        // single undoable step.
        let (_t2, mut f) = doc(b"one\ntwo\nthree\nfour\n");
        f.set_bookmarks(vec![4, 14], Vec::new());
        let m = f.bookmarks.clone();
        assert_eq!(
            f.drop_marked_lines(&m, true, 1),
            Err("Too many separate lines to delete at once.")
        );
        assert_eq!(bytes(&f), b"one\ntwo\nthree\nfour\n");
        assert_eq!(f.bookmarks, [4, 14]);
        assert_eq!(f.drop_marked_lines(&m, true, 2), Ok(2));
        assert_eq!(bytes(&f), b"one\nthree\n");
        f.undo();
        assert_eq!(bytes(&f), b"one\ntwo\nthree\nfour\n");
        // Over a block, one press marks every line it touches, and the same press takes them back.
        let (_t, mut e) = doc(b"one\ntwo\nthree\n");
        e.select(0, 7);
        assert_eq!(e.toggle_marked_lines(), Ok(2));
        assert_eq!(e.bookmarks, [0, 4]);
        e.select(2, 9);
        assert_eq!(e.toggle_marked_lines(), Ok(1));
        assert_eq!(
            e.bookmarks,
            [8],
            "the block flips, the mark of the file stays out of it"
        );
        e.set_caret(10, false);
        assert_eq!(e.toggle_marked_lines(), Ok(0));
        assert!(e.bookmarks.is_empty(), "a caret marks only its own line");
    }

    /// A delimiter chosen on the CSV toolbar while the file loads waits for the dialect to be
    /// guessed, instead of leaving the header and the rest unguessed.
    #[test]
    fn a_delimiter_chosen_while_loading_waits_for_the_guess() {
        use crate::view::table_view::{guess_dialect, use_delim};
        let (_t, mut d) = doc(b"name,city\nann,Riga\nbob,Oslo\n");
        d.state = DocState::Loading;
        use_delim(&mut d, b';');
        assert_eq!(d.table_state.dialect, None);
        assert_eq!(d.table_state.want_delim, Some(b';'));
        d.state = DocState::Ready;
        guess_dialect(&mut d);
        assert_eq!(d.table_state.dialect.map(|x| x.delim), Some(b';'));
        assert_eq!(d.table_state.want_delim, None);
    }

    /// The reason a tab is read-only names the boundary a person is looking at: a copy of a
    /// columnar file is not the person's choice, and the status field cannot turn it off while the
    /// copy is still being read or when a merged log has no file at all.
    #[test]
    fn a_read_only_tab_says_which_boundary_it_is() {
        let (_t, mut d) = doc(b"one\n");
        assert_eq!(d.read_only_reason(), None);
        d.read_only = true;
        assert_eq!(d.read_only_reason(), Some(ReadOnlyReason::Chosen));
        assert!(!ReadOnlyReason::Chosen.locked());
        d.temporary = true;
        assert_eq!(d.read_only_reason(), Some(ReadOnlyReason::TemporaryCopy));
        d.columnar = Some(verilume::columnar::Kind::Parquet);
        assert_eq!(d.read_only_reason(), Some(ReadOnlyReason::ColumnarCopy));
        d.unpacked_from = Some(PathBuf::from("sales.parquet"));
        assert_eq!(d.read_only_reason(), Some(ReadOnlyReason::ColumnarCopy));
        d.temporary = false;
        assert_eq!(d.read_only_reason(), Some(ReadOnlyReason::Chosen));
        d.temporary = true;
        d.columnar = None;
        d.file_read_only = true;
        d.remote_addr = Some("https://example.test/a".into());
        assert_eq!(d.read_only_reason(), Some(ReadOnlyReason::Remote));
        d.remote_addr = None;
        assert_eq!(d.read_only_reason(), Some(ReadOnlyReason::TemporaryCopy));
        d.temporary = false;
        assert_eq!(d.read_only_reason(), Some(ReadOnlyReason::DiskReadOnly));
        d.file_read_only = false;
        d.merged = Some(super::super::merge_logs::MergeTags {
            labels: Vec::new(),
            matchers: Vec::new(),
        });
        assert_eq!(d.read_only_reason(), Some(ReadOnlyReason::Merged));
        assert!(ReadOnlyReason::Merged.locked());
        d.merged = None;
        d.growing = Some((
            verilume::jobs::Progress::new(10),
            verilume::jobs::CancelToken::new(),
        ));
        assert_eq!(d.read_only_reason(), Some(ReadOnlyReason::Growing));
        assert!(ReadOnlyReason::Growing.locked());
    }

    /// The byte order mark is not part of line 1: line commands leave it where it is.
    #[test]
    fn line_commands_keep_the_byte_order_mark() {
        let (_t, mut d) = doc(b"\xEF\xBB\xBFa\nb\n");
        assert_eq!(d.min_caret(), 3);
        d.set_caret(3, false);
        d.duplicate_line();
        assert_eq!(bytes(&d), b"\xEF\xBB\xBFa\na\nb\n");
        d.undo();
        d.set_caret(3, false);
        d.delete_line();
        assert_eq!(bytes(&d), b"\xEF\xBB\xBFb\n");
        d.undo();
        assert_eq!(bytes(&d), b"\xEF\xBB\xBFa\nb\n");
    }
}
