//! Commands: everything the menus, the keyboard shortcuts and the command palette (Ctrl+Shift+P)
//! can do, in one list with stable ids, labels and default shortcuts. Shortcuts can be changed
//! in Help → Keyboard shortcuts and are kept in the session state.

use std::cell::RefCell;
use std::collections::HashMap;

use egui::{Key, KeyboardShortcut, Modifiers};

use verilume::encoding::{Encoding, LineEnding};
use verilume::file;
use verilume::textops::Op;

use super::i18n::{tr, trf};
use super::{text_menu, toggle_split, GotoDialog, GotoMode, VerilumeApp};
use crate::menus;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Cmd {
    New,
    Open,
    OpenHex,
    OpenFolder,
    OpenRemote,
    OpenLogSource,
    CloseFolder,
    Save,
    SaveAs,
    CloseTab,
    CloseOthers,
    /// Alt+Shift+T: the last file whose tab was closed, back from the stack.
    ReopenClosedTab,
    PinTab,
    NextTab,
    PrevTab,
    NextTabBar,
    PrevTabBar,
    /// Ctrl+1 … Ctrl+9.
    GotoTab(u8),
    Exit,
    /// File → Print…: the sheet, cut on a worker into a file or a print queue.
    Print,
    ExportLines,
    SaveSelection,
    ShareSafely,
    SplitFile,
    Compare,
    CompareTexts,
    CompareBytes,
    CompareFolders,
    FindDuplicates,
    /// File → Workspace / Corpus manifest…: opens the window that reads one manifest and lists every
    /// name it holds, with the word that says how the folder stands now.
    WorkspaceOpen,
    /// File → Workspace / Corpus refresh manifest: updates the manifest in place from the
    /// folder it names and lists only the paths that moved. The rewrite goes through the same
    /// temp file the CLI uses, so an interrupted refresh leaves the previous manifest usable.
    WorkspaceRefresh,
    /// File → Workspace / Corpus diff with another manifest: compares the manifest with a second
    /// one and lists only the paths that moved. Neither file is opened for writing, so the pair
    /// stays exactly as it was on disk.
    WorkspaceDiff,
    RenameAll,
    UndoRename,
    CompareSideBySide,
    Properties,
    ColumnarInfo,
    CompareSaved,
    CompareBackup,
    ApplyPatch,
    RepairRecords,
    RepairWorkshop,
    VerifyFile,
    ReconcileCampaign,
    LedgerBrowser,
    PatchProposals,
    /// Saves the current workspace audit as the shared Markdown and JSON report pair.
    ExportAuditReport,
    ColumnEditor,
    PasteHistory,
    Registers,
    CopyMarkdown,
    CopyHtml,
    RevealFile,
    OpenTerminal,
    OpenWithDefault,
    MergeLogs,
    JoinTables,
    CompareJson,
    ArrayToLines,
    LinesToArray,
    LogfmtTable,
    LogFormats,
    SqlDump,
    SqliteBrowse,
    Undo,
    Redo,
    SelectAll,
    AddNextOccurrence,
    SelectAllOccurrences,
    AddCursorAbove,
    AddCursorBelow,
    SplitIntoLines,
    DuplicateLine,
    /// Edit → Move line up: the lines the touch stands on swap with the one above, as one undo
    /// step.
    MoveLineUp,
    /// Edit → Move line down: the same swap with the line below.
    MoveLineDown,
    /// Edit → Insert line above: an empty line with the line's own indent, as Ctrl+Shift+Enter
    /// puts it in VS Code.
    InsertLineAbove,
    /// Edit → Insert line below: the same with the line, under Ctrl+Enter.
    InsertLineBelow,
    DeleteLine,
    ToggleComment,
    /// Edit → Complete word: the rest of the word at the caret, from the words the file holds.
    Complete,
    /// Edit → Insert date/time…: the clock written in a format of the person's own.
    InsertTime,
    /// Edit → Hash of selection…: the SHA-2 digests of the selected bytes, the answer to a
    /// checksum someone has just read out.
    HashSelection,
    /// Edit → Text → Sort by column…: the order taken from one field of each line rather than from
    /// its first byte, which is `sort -k` for the file on screen.
    SortColumn,
    /// Edit → Text → Prefix and suffix…: the same text at the start and the end of the lines, on
    /// every nth of them, which is what quotes a column and indents a listing.
    AffixLines,
    CopyFileLine,
    ToggleBookmark,
    NextBookmark,
    PrevBookmark,
    ClearBookmarks,
    NoteOnLine,
    Bookmarks,
    ExportBookmarks,
    /// Edit → Bookmarks → Copy bookmarked lines: the marked lines themselves, in the order the file
    /// has them, which is how the shortlist of a log gets into a ticket without a rewrite.
    CopyBookmarkLines,
    /// Edit → Bookmarks → Extract bookmarked lines to a new document: the marks as a file of their
    /// own, with the one being marked left as it was.
    ExtractBookmarkLines,
    /// Edit → Bookmarks → Delete bookmarked lines, and Delete lines without a bookmark: the same
    /// cut made the other way round, for the case where the marks are what is kept.
    DeleteBookmarkLines,
    DeleteUnbookmarkedLines,
    AddToCase,
    Case,
    ReadOnly,
    Find,
    Replace,
    FindNext,
    FindPrev,
    FindAll,
    /// Search → Replace all in every tab: the panel's Replace All asked of every tab at once,
    /// each tab its own undo step, the way a macro plays on every tab.
    ReplaceEveryTab,
    Filter,
    FilterWithin,
    FindInFiles,
    /// Search → Find in open tabs: the panel's query asked of every tab that names a file,
    /// unsaved edits included, with no folder walk.
    FindOpenTabs,
    ReplaceInFiles,
    /// Search → Replace with a list of pairs…: the lines of a list are the searches and their
    /// replacements at once, the same list `verilume-cli replace --pairs` takes.
    ReplacePairs,
    NextLevel,
    PrevLevel,
    NextDiff,
    OnlyIn,
    PrevDiff,
    NextResult,
    PrevResult,
    NavBack,
    NavForward,
    FollowId,
    IdPatterns,
    GotoFile,
    GotoSymbol,
    GotoLine,
    GotoOffset,
    GotoTime,
    Timeline,
    TimeGaps,
    Patterns,
    CompareLogs,
    Traces,
    LogReport,
    Alerts,
    CheckJson,
    MatchBracket,
    WordWrap,
    HexView,
    TableView,
    JsonStructure,
    MarkdownSource,
    MarkdownPreview,
    MarkdownSplit,
    LogFields,
    JsonFields,
    JsonFindings,
    CheckRows,
    JsonlTable,
    Follow,
    SplitView,
    FileWorkspace,
    Syntax,
    ShowWhitespace,
    ShowBreaks,
    /// View → ANSI colours: an escape sequence colours the text it covers instead of
    /// standing in it as its own placeholder.
    AnsiColours,
    DarkTheme,
    /// Follow the system's dark or light mode.
    SystemTheme,
    Highlights,
    LevelBar,
    ZoomIn,
    ZoomOut,
    ZoomReset,
    PerfOverlay,
    Font,
    Palette,
    Shortcuts,
    ExportSettings,
    ImportSettings,
    Portable,
    UnpackDir,
    CheckUpdates,
    About,
    CopyDiagnostics,
    Text(Op),
    Fullscreen,
    Zen,
    LineNumbers,
    ColumnRuler,
    ReadingOrder,
    Toolbar,
    FindBar,
    CsvBar,
    Cut,
    Copy,
    Paste,
    TimeAllTabs,
    JsonCrumb,
    /// The open folder's tree on the left.
    Sidebar,
    Fold,
    Unfold,
    FoldAll1,
    FoldAll2,
    UnfoldAll,
    RunCommand,
    /// Edit → Macros: gathers the text commands run from here (F9), or stops gathering them.
    MacroRecord,
    /// Edit → Macros: runs the steps gathered, once for each play counted in the submenu (F10).
    MacroPlay,
    /// Edit → Macros: runs the steps gathered on every tab that takes them, as one undo step each.
    MacroPlayAll,
    Theme(super::theme::Theme),
    CodeTheme(super::theme::CodeTheme),
    ColourBlind,
    /// Interface scale, per cent.
    Scale(u16),
    /// AI → Ask Verilume.
    AskAi,
    AiSettings,
    AiExplain,
    AiReport,
}

const fn key(m: Modifiers, k: Key) -> Option<KeyboardShortcut> {
    Some(KeyboardShortcut::new(m, k))
}

const CTRL: Modifiers = Modifiers::COMMAND;
const CTRL_SHIFT: Modifiers = Modifiers {
    alt: false,
    ctrl: false,
    shift: true,
    mac_cmd: false,
    command: true,
};
const CTRL_SHIFT_RAW: Modifiers = Modifiers {
    alt: false,
    ctrl: true,
    shift: true,
    mac_cmd: false,
    command: false,
};
const ALT_SHIFT: Modifiers = Modifiers {
    alt: true,
    ctrl: false,
    shift: true,
    mac_cmd: false,
    command: false,
};
const CTRL_ALT: Modifiers = Modifiers {
    alt: true,
    ctrl: false,
    shift: false,
    mac_cmd: false,
    command: true,
};
const CTRL_ALT_SHIFT: Modifiers = Modifiers {
    alt: true,
    ctrl: false,
    shift: true,
    mac_cmd: false,
    command: true,
};

impl Cmd {
    /// The multiple-cursor commands, as the menus list them.
    pub const CURSORS: [Cmd; 5] = [
        Cmd::AddNextOccurrence,
        Cmd::SelectAllOccurrences,
        Cmd::AddCursorAbove,
        Cmd::AddCursorBelow,
        Cmd::SplitIntoLines,
    ];

    /// The bookmark and folding commands, as the menus list them.
    pub const BOOKMARKS: [Cmd; 12] = [
        Cmd::ToggleBookmark,
        Cmd::NoteOnLine,
        Cmd::NextBookmark,
        Cmd::PrevBookmark,
        Cmd::Bookmarks,
        Cmd::CopyBookmarkLines,
        Cmd::ExtractBookmarkLines,
        Cmd::DeleteBookmarkLines,
        Cmd::DeleteUnbookmarkedLines,
        Cmd::ExportBookmarks,
        Cmd::ClearBookmarks,
        Cmd::AddToCase,
    ];
    pub const FOLDING: [Cmd; 5] = [
        Cmd::Fold,
        Cmd::Unfold,
        Cmd::FoldAll1,
        Cmd::FoldAll2,
        Cmd::UnfoldAll,
    ];

    pub const ALL: [Cmd; 200] = [
        Cmd::New,
        Cmd::Open,
        Cmd::OpenHex,
        Cmd::OpenFolder,
        Cmd::OpenRemote,
        Cmd::OpenLogSource,
        Cmd::CloseFolder,
        Cmd::Save,
        Cmd::SaveAs,
        Cmd::CloseTab,
        Cmd::CloseOthers,
        Cmd::ReopenClosedTab,
        Cmd::PinTab,
        Cmd::NextTab,
        Cmd::PrevTab,
        Cmd::NextTabBar,
        Cmd::PrevTabBar,
        Cmd::Exit,
        Cmd::Print,
        Cmd::ExportLines,
        Cmd::SaveSelection,
        Cmd::ShareSafely,
        Cmd::SplitFile,
        Cmd::Compare,
        Cmd::CompareTexts,
        Cmd::CompareBytes,
        Cmd::CompareFolders,
        Cmd::FindDuplicates,
        Cmd::WorkspaceOpen,
        Cmd::WorkspaceRefresh,
        Cmd::WorkspaceDiff,
        Cmd::RenameAll,
        Cmd::UndoRename,
        Cmd::CompareSideBySide,
        Cmd::Properties,
        Cmd::ColumnarInfo,
        Cmd::CompareSaved,
        Cmd::CompareBackup,
        Cmd::ApplyPatch,
        Cmd::RepairRecords,
        Cmd::RepairWorkshop,
        Cmd::VerifyFile,
        Cmd::ReconcileCampaign,
        Cmd::LedgerBrowser,
        Cmd::PatchProposals,
        Cmd::ExportAuditReport,
        Cmd::ColumnEditor,
        Cmd::PasteHistory,
        Cmd::Registers,
        Cmd::CopyMarkdown,
        Cmd::CopyHtml,
        Cmd::RevealFile,
        Cmd::OpenTerminal,
        Cmd::OpenWithDefault,
        Cmd::MergeLogs,
        Cmd::JoinTables,
        Cmd::CompareJson,
        Cmd::ArrayToLines,
        Cmd::LinesToArray,
        Cmd::LogfmtTable,
        Cmd::LogFormats,
        Cmd::SqlDump,
        Cmd::SqliteBrowse,
        Cmd::Undo,
        Cmd::Redo,
        Cmd::SelectAll,
        Cmd::AddNextOccurrence,
        Cmd::SelectAllOccurrences,
        Cmd::AddCursorAbove,
        Cmd::AddCursorBelow,
        Cmd::SplitIntoLines,
        Cmd::DuplicateLine,
        Cmd::MoveLineUp,
        Cmd::MoveLineDown,
        Cmd::InsertLineAbove,
        Cmd::InsertLineBelow,
        Cmd::DeleteLine,
        Cmd::ToggleComment,
        Cmd::Complete,
        Cmd::InsertTime,
        Cmd::HashSelection,
        Cmd::SortColumn,
        Cmd::AffixLines,
        Cmd::CopyFileLine,
        Cmd::ToggleBookmark,
        Cmd::NextBookmark,
        Cmd::PrevBookmark,
        Cmd::ClearBookmarks,
        Cmd::NoteOnLine,
        Cmd::Bookmarks,
        Cmd::ExportBookmarks,
        Cmd::CopyBookmarkLines,
        Cmd::ExtractBookmarkLines,
        Cmd::DeleteBookmarkLines,
        Cmd::DeleteUnbookmarkedLines,
        Cmd::AddToCase,
        Cmd::Case,
        Cmd::ReadOnly,
        Cmd::Find,
        Cmd::Replace,
        Cmd::FindNext,
        Cmd::FindPrev,
        Cmd::FindAll,
        Cmd::Filter,
        Cmd::FilterWithin,
        Cmd::FindInFiles,
        Cmd::FindOpenTabs,
        Cmd::ReplaceInFiles,
        Cmd::ReplacePairs,
        Cmd::ReplaceEveryTab,
        Cmd::NextLevel,
        Cmd::PrevLevel,
        Cmd::NextDiff,
        Cmd::OnlyIn,
        Cmd::PrevDiff,
        Cmd::NextResult,
        Cmd::PrevResult,
        Cmd::NavBack,
        Cmd::NavForward,
        Cmd::FollowId,
        Cmd::IdPatterns,
        Cmd::GotoFile,
        Cmd::GotoSymbol,
        Cmd::GotoLine,
        Cmd::GotoOffset,
        Cmd::GotoTime,
        Cmd::Timeline,
        Cmd::TimeGaps,
        Cmd::Patterns,
        Cmd::CompareLogs,
        Cmd::Traces,
        Cmd::LogReport,
        Cmd::Alerts,
        Cmd::CheckJson,
        Cmd::MatchBracket,
        Cmd::WordWrap,
        Cmd::HexView,
        Cmd::TableView,
        Cmd::JsonStructure,
        Cmd::MarkdownSource,
        Cmd::MarkdownPreview,
        Cmd::MarkdownSplit,
        Cmd::LogFields,
        Cmd::JsonFields,
        Cmd::JsonFindings,
        Cmd::CheckRows,
        Cmd::JsonlTable,
        Cmd::Follow,
        Cmd::SplitView,
        Cmd::FileWorkspace,
        Cmd::Syntax,
        Cmd::ShowWhitespace,
        Cmd::ShowBreaks,
        Cmd::AnsiColours,
        Cmd::DarkTheme,
        Cmd::SystemTheme,
        Cmd::ColourBlind,
        Cmd::Fullscreen,
        Cmd::Zen,
        Cmd::LineNumbers,
        Cmd::ColumnRuler,
        Cmd::ReadingOrder,
        Cmd::Toolbar,
        Cmd::FindBar,
        Cmd::CsvBar,
        Cmd::Cut,
        Cmd::Copy,
        Cmd::Paste,
        Cmd::TimeAllTabs,
        Cmd::JsonCrumb,
        Cmd::Sidebar,
        Cmd::Fold,
        Cmd::Unfold,
        Cmd::FoldAll1,
        Cmd::FoldAll2,
        Cmd::UnfoldAll,
        Cmd::RunCommand,
        Cmd::MacroRecord,
        Cmd::MacroPlay,
        Cmd::MacroPlayAll,
        Cmd::Highlights,
        Cmd::LevelBar,
        Cmd::ZoomIn,
        Cmd::ZoomOut,
        Cmd::ZoomReset,
        Cmd::PerfOverlay,
        Cmd::Font,
        Cmd::Palette,
        Cmd::Shortcuts,
        Cmd::ExportSettings,
        Cmd::ImportSettings,
        Cmd::Portable,
        Cmd::UnpackDir,
        Cmd::CheckUpdates,
        Cmd::About,
        Cmd::CopyDiagnostics,
        Cmd::AskAi,
        Cmd::AiSettings,
        Cmd::AiExplain,
        Cmd::AiReport,
    ];

    /// Every command, the text operations included.
    pub fn all() -> impl Iterator<Item = Cmd> {
        Cmd::ALL
            .into_iter()
            .chain(Op::ALL.into_iter().map(Cmd::Text))
            .chain((1..=9).map(Cmd::GotoTab))
            .chain(super::theme::Theme::ALL.into_iter().map(Cmd::Theme))
            .chain(super::theme::CodeTheme::ALL.into_iter().map(Cmd::CodeTheme))
            .chain(super::theme::SCALES.into_iter().map(Cmd::Scale))
    }

    /// Stable name for the saved key bindings.
    pub fn id(self) -> String {
        let s = match self {
            Cmd::Text(op) => return format!("text.{op:?}").to_lowercase(),
            Cmd::GotoTab(n) => return format!("goto_tab.{n}"),
            Cmd::Theme(t) => return format!("theme.{}", t.id()),
            Cmd::CodeTheme(t) => return format!("code_theme.{}", t.id()),
            Cmd::Scale(s) => return format!("scale.{s}"),
            other => format!("{other:?}"),
        };
        // CamelCase → snake_case.
        let mut out = String::new();
        for (i, c) in s.chars().enumerate() {
            if c.is_uppercase() && i > 0 {
                out.push('_');
            }
            out.push(c.to_ascii_lowercase());
        }
        out
    }

    pub fn from_id(id: &str) -> Option<Cmd> {
        Cmd::all().find(|c| c.id() == id)
    }

    /// English label (translate with `tr`).
    pub fn label(self) -> &'static str {
        match self {
            Cmd::New => "New",
            Cmd::Open => "Open…",
            Cmd::OpenHex => "Open in hex view…",
            Cmd::OpenFolder => "Open folder…",
            Cmd::OpenRemote => "Open remote file or URL…",
            Cmd::OpenLogSource => "Open container or service log…",
            Cmd::CloseFolder => "Close folder",
            Cmd::Sidebar => "Side bar",
            Cmd::Save => "Save",
            Cmd::SaveAs => "Save As…",
            Cmd::CloseTab => "Close tab",
            Cmd::CloseOthers => "Close other tabs",
            Cmd::ReopenClosedTab => "Reopen closed tab",
            Cmd::PinTab => "Pin / unpin tab",
            Cmd::NextTab => "Next tab",
            Cmd::PrevTab => "Previous tab",
            Cmd::NextTabBar => "Next tab in the bar",
            Cmd::PrevTabBar => "Previous tab in the bar",
            Cmd::GotoTab(n) => [
                "Tab 1", "Tab 2", "Tab 3", "Tab 4", "Tab 5", "Tab 6", "Tab 7", "Tab 8", "Last tab",
            ][(n.clamp(1, 9) - 1) as usize],
            Cmd::Exit => "Exit",
            Cmd::Print => "Print…",
            Cmd::ExportLines => "Export lines…",
            Cmd::SaveSelection => "Save selection as…",
            Cmd::ShareSafely => "Share safely…",
            Cmd::SplitFile => "Split file…",
            Cmd::Compare => "Compare with…",
            Cmd::CompareTexts => "Compare two texts…",
            Cmd::CompareBytes => "Compare binary files…",
            Cmd::CompareFolders => "Compare folders…",
            Cmd::FindDuplicates => "Find duplicate files…",
            Cmd::WorkspaceOpen => "Workspace / Corpus manifest…",
            Cmd::WorkspaceRefresh => "Refresh workspace manifest",
            Cmd::WorkspaceDiff => "Diff workspace manifest",
            Cmd::RenameAll => "Rename files…",
            Cmd::UndoRename => "Undo the last rename",
            Cmd::CompareSideBySide => "Compare side by side",
            Cmd::Properties => "Properties…",
            Cmd::ColumnarInfo => "Parquet / Arrow file info…",
            Cmd::CompareSaved => "Compare with the saved file",
            Cmd::CompareBackup => "Compare with the backup (.bak)",
            Cmd::ApplyPatch => "Apply patch…",
            Cmd::RepairRecords => "Repair records from a patch file…",
            Cmd::RepairWorkshop => "JSON/CSV repair workshop…",
            Cmd::VerifyFile => "Verify file…",
            Cmd::ReconcileCampaign => "Reconcile a campaign against its ledgers…",
            Cmd::LedgerBrowser => "Ledger browser…",
            Cmd::PatchProposals => "Patch proposals…",
            Cmd::ExportAuditReport => "Export audit report…",
            Cmd::ColumnEditor => "Column editor…",
            Cmd::PasteHistory => "Paste from history…",
            Cmd::Registers => "Registers…",
            Cmd::CopyMarkdown => "Copy as Markdown",
            Cmd::CopyHtml => "Copy as HTML",
            Cmd::RevealFile => "Show in folder",
            Cmd::OpenTerminal => "Open terminal here",
            Cmd::OpenWithDefault => "Open with the default app",
            Cmd::MergeLogs => "Merge logs by time…",
            Cmd::JoinTables => "Join tables…",
            Cmd::CompareJson => "Compare JSON with…",
            Cmd::ArrayToLines => "JSON array → JSON Lines…",
            Cmd::LinesToArray => "JSON Lines → JSON array…",
            Cmd::LogfmtTable => "Open log as table",
            Cmd::LogFormats => "Log formats…",
            Cmd::SqlDump => "SQL dump tables…",
            Cmd::SqliteBrowse => "SQLite database…",
            Cmd::Undo => "Undo",
            Cmd::Redo => "Redo",
            Cmd::SelectAll => "Select all",
            Cmd::AddNextOccurrence => "Add next occurrence (another cursor)",
            Cmd::SelectAllOccurrences => "Select all occurrences (a cursor at each)",
            Cmd::AddCursorAbove => "Add a cursor on the line above",
            Cmd::AddCursorBelow => "Add a cursor on the line below",
            Cmd::SplitIntoLines => "Split the selection into lines (a cursor on each)",
            Cmd::DuplicateLine => "Duplicate line",
            Cmd::MoveLineUp => "Move line up",
            Cmd::MoveLineDown => "Move line down",
            Cmd::InsertLineAbove => "Insert line above",
            Cmd::InsertLineBelow => "Insert line below",
            Cmd::DeleteLine => "Delete line",
            Cmd::ToggleComment => "Toggle comment",
            Cmd::Complete => "Complete word",
            Cmd::InsertTime => "Insert date/time…",
            Cmd::HashSelection => "Hash of selection…",
            Cmd::SortColumn => "Sort by column…",
            Cmd::AffixLines => "Prefix and suffix…",
            Cmd::CopyFileLine => "Copy file:line",
            Cmd::ToggleBookmark => "Toggle bookmark",
            Cmd::NextBookmark => "Next bookmark",
            Cmd::PrevBookmark => "Previous bookmark",
            Cmd::ClearBookmarks => "Clear bookmarks",
            Cmd::NoteOnLine => "Note on this line…",
            Cmd::Bookmarks => "Bookmarks…",
            Cmd::ExportBookmarks => "Save bookmarks as Markdown…",
            Cmd::CopyBookmarkLines => "Copy bookmarked lines",
            Cmd::ExtractBookmarkLines => "Extract bookmarked lines to a new document",
            Cmd::DeleteBookmarkLines => "Delete bookmarked lines",
            Cmd::DeleteUnbookmarkedLines => "Delete lines without a bookmark",
            Cmd::AddToCase => "Add line to case",
            Cmd::Case => "Investigation case…",
            Cmd::ReadOnly => "Read-only",
            Cmd::Find => "Find…",
            Cmd::Replace => "Replace…",
            Cmd::FindNext => "Find next",
            Cmd::FindPrev => "Find previous",
            Cmd::FindAll => "Find all",
            Cmd::Filter => "Filter lines",
            Cmd::FilterWithin => "Narrow the filter by the search text",
            Cmd::FindInFiles => "Find in files…",
            Cmd::FindOpenTabs => "Find in open tabs",
            Cmd::ReplaceInFiles => "Replace in files…",
            Cmd::ReplacePairs => "Replace with a list of pairs…",
            Cmd::ReplaceEveryTab => "Replace all in every tab",
            Cmd::NextLevel => "Next error line",
            Cmd::PrevLevel => "Previous error line",
            Cmd::NextDiff => "Next difference",
            Cmd::OnlyIn => "Lines only in this file…",
            Cmd::PrevDiff => "Previous difference",
            Cmd::NextResult => "Next entry of the list",
            Cmd::PrevResult => "Previous entry of the list",
            Cmd::NavBack => "Back",
            Cmd::NavForward => "Forward",
            Cmd::FollowId => "Follow id at caret",
            Cmd::IdPatterns => "Id patterns…",
            Cmd::GotoFile => "Go to file…",
            Cmd::GotoSymbol => "Go to symbol…",
            Cmd::GotoLine => "Go to line…",
            Cmd::GotoOffset => "Go to byte offset…",
            Cmd::GotoTime => "Go to time…",
            Cmd::TimeAllTabs => "Go to this time in all tabs",
            Cmd::JsonCrumb => "JSON path in the status bar",
            Cmd::Fold => "Fold",
            Cmd::Unfold => "Unfold",
            Cmd::FoldAll1 => "Fold all at level 1",
            Cmd::FoldAll2 => "Fold all at level 2",
            Cmd::UnfoldAll => "Unfold all",
            Cmd::RunCommand => "Run command on selection…",
            Cmd::MacroRecord => "Record macro",
            Cmd::MacroPlay => "Play macro",
            Cmd::MacroPlayAll => "Play on every tab",
            Cmd::Timeline => "Time histogram",
            Cmd::TimeGaps => "Find time gaps…",
            Cmd::Patterns => "Message patterns…",
            Cmd::CompareLogs => "Compare logs (before / after)…",
            Cmd::Traces => "Trace waterfall…",
            Cmd::LogReport => "Web log report…",
            Cmd::Alerts => "Alerts on new lines…",
            Cmd::CheckJson => "Check JSON",
            Cmd::MatchBracket => "Go to matching bracket",
            Cmd::WordWrap => "Word wrap",
            Cmd::HexView => "Hex view",
            Cmd::TableView => "Table view (CSV / TSV)",
            Cmd::JsonStructure => "Structure (JSON / XML)",
            Cmd::MarkdownSource => "Markdown source",
            Cmd::MarkdownPreview => "Markdown preview",
            Cmd::MarkdownSplit => "Markdown preview beside the text",
            Cmd::LogFields => "Log fields",
            Cmd::JsonFields => "JSON fields…",
            Cmd::JsonFindings => "JSON findings…",
            Cmd::CheckRows => "Check table rows…",
            Cmd::JsonlTable => "Open JSON Lines as table",
            Cmd::Follow => "Follow (tail) file changes",
            Cmd::SplitView => "Split view",
            Cmd::FileWorkspace => "File workspace",
            Cmd::Syntax => "Syntax highlighting",
            Cmd::ShowWhitespace => "Show spaces and tabs",
            Cmd::ShowBreaks => "Show line breaks and end of file",
            Cmd::AnsiColours => "ANSI colours",
            Cmd::DarkTheme => "Dark theme",
            Cmd::SystemTheme => "Same as the system",
            Cmd::Highlights => "Highlights…",
            Cmd::LevelBar => "Log level bar",
            Cmd::Fullscreen => "Full screen",
            Cmd::Zen => "Zen mode",
            Cmd::LineNumbers => "Line numbers",
            Cmd::ColumnRuler => "Column ruler",
            Cmd::ReadingOrder => "Right-to-left text in reading order",
            Cmd::Toolbar => "Toolbar",
            Cmd::FindBar => "Compact find bar",
            Cmd::CsvBar => "CSV toolbar",
            Cmd::Cut => "Cut",
            Cmd::Copy => "Copy",
            Cmd::Paste => "Paste",
            Cmd::ZoomIn => "Zoom in",
            Cmd::ZoomOut => "Zoom out",
            Cmd::ZoomReset => "Reset zoom",
            Cmd::PerfOverlay => "Performance overlay",
            Cmd::Font => "Font…",
            Cmd::Palette => "Command palette…",
            Cmd::Shortcuts => "Keyboard shortcuts",
            Cmd::ExportSettings => "Export settings…",
            Cmd::ImportSettings => "Import settings…",
            Cmd::Portable => "Portable mode…",
            Cmd::CheckUpdates => "Check for updates…",
            Cmd::About => "About Verilume",
            Cmd::CopyDiagnostics => "Copy diagnostics",
            Cmd::UnpackDir => "Unpacked copies folder…",
            Cmd::AskAi => "Ask Verilume…",
            Cmd::AiSettings => "AI settings…",
            Cmd::AiExplain => "Explain the selection",
            Cmd::AiReport => "Incident report from bookmarks",
            Cmd::Text(op) => op.name(),
            Cmd::Theme(t) => t.label(),
            Cmd::CodeTheme(t) => t.label(),
            Cmd::ColourBlind => "Colour-blind-safe colours",
            Cmd::Scale(s) => match s {
                100 => "Interface scale 100 %",
                125 => "Interface scale 125 %",
                150 => "Interface scale 150 %",
                175 => "Interface scale 175 %",
                _ => "Interface scale 200 %",
            },
        }
    }

    /// Menu the command lives in (shown in the palette).
    pub fn group(self) -> &'static str {
        match self {
            Cmd::New
            | Cmd::Open
            | Cmd::OpenHex
            | Cmd::OpenFolder
            | Cmd::OpenRemote
            | Cmd::OpenLogSource
            | Cmd::CloseFolder
            | Cmd::Save
            | Cmd::SaveAs
            | Cmd::CloseTab
            | Cmd::CloseOthers
            | Cmd::ReopenClosedTab
            | Cmd::PinTab
            | Cmd::NextTab
            | Cmd::PrevTab
            | Cmd::Exit
            | Cmd::Print
            | Cmd::ExportLines
            | Cmd::SaveSelection
            | Cmd::ShareSafely
            | Cmd::SplitFile
            | Cmd::Compare
            | Cmd::CompareTexts
            | Cmd::CompareBytes
            | Cmd::CompareFolders
            | Cmd::RenameAll
            | Cmd::UndoRename
            | Cmd::CompareSaved
            | Cmd::CompareBackup
            | Cmd::Properties
            | Cmd::ColumnarInfo
            | Cmd::RevealFile
            | Cmd::OpenTerminal
            | Cmd::OpenWithDefault
            | Cmd::MergeLogs
            | Cmd::JoinTables
            | Cmd::CompareJson
            | Cmd::ArrayToLines
            | Cmd::LinesToArray
            | Cmd::LogfmtTable
            | Cmd::LogFormats
            | Cmd::SqlDump
            | Cmd::SqliteBrowse
            | Cmd::Case => "File",
            // The commands that answer a question about a corpus and can write its records back:
            // one place to find them, because a campaign asks them in this order.
            Cmd::FindDuplicates
            | Cmd::WorkspaceOpen
            | Cmd::WorkspaceRefresh
            | Cmd::WorkspaceDiff
            | Cmd::ApplyPatch
            | Cmd::RepairRecords
            | Cmd::RepairWorkshop
            | Cmd::VerifyFile
            | Cmd::ReconcileCampaign
            | Cmd::LedgerBrowser
            | Cmd::PatchProposals
            | Cmd::ExportAuditReport => "Audit & Repair",
            Cmd::Undo
            | Cmd::Redo
            | Cmd::Cut
            | Cmd::Copy
            | Cmd::Paste
            | Cmd::SelectAll
            | Cmd::AddNextOccurrence
            | Cmd::SelectAllOccurrences
            | Cmd::AddCursorAbove
            | Cmd::AddCursorBelow
            | Cmd::SplitIntoLines
            | Cmd::DuplicateLine
            | Cmd::MoveLineUp
            | Cmd::MoveLineDown
            | Cmd::InsertLineAbove
            | Cmd::InsertLineBelow
            | Cmd::DeleteLine
            | Cmd::ToggleComment
            | Cmd::CopyFileLine
            | Cmd::ToggleBookmark
            | Cmd::NextBookmark
            | Cmd::PrevBookmark
            | Cmd::ClearBookmarks
            | Cmd::NoteOnLine
            | Cmd::Bookmarks
            | Cmd::ExportBookmarks
            | Cmd::CopyBookmarkLines
            | Cmd::ExtractBookmarkLines
            | Cmd::DeleteBookmarkLines
            | Cmd::DeleteUnbookmarkedLines
            | Cmd::AddToCase
            | Cmd::ColumnEditor
            | Cmd::PasteHistory
            | Cmd::Registers
            | Cmd::CopyMarkdown
            | Cmd::CopyHtml
            | Cmd::ReadOnly
            | Cmd::RunCommand
            | Cmd::MacroRecord
            | Cmd::MacroPlay
            | Cmd::MacroPlayAll
            | Cmd::Complete
            | Cmd::InsertTime
            | Cmd::HashSelection
            | Cmd::SortColumn
            | Cmd::AffixLines
            | Cmd::Text(_) => "Edit",
            Cmd::Find
            | Cmd::Replace
            | Cmd::FindNext
            | Cmd::FindPrev
            | Cmd::FindAll
            | Cmd::Filter
            | Cmd::FilterWithin
            | Cmd::FindInFiles
            | Cmd::ReplaceInFiles
            | Cmd::ReplacePairs
            | Cmd::ReplaceEveryTab
            | Cmd::FindOpenTabs
            | Cmd::NextLevel
            | Cmd::PrevLevel
            | Cmd::FollowId
            | Cmd::IdPatterns
            | Cmd::NavBack
            | Cmd::NavForward
            | Cmd::NextResult
            | Cmd::PrevResult
            | Cmd::NextDiff
            | Cmd::PrevDiff
            | Cmd::OnlyIn
            | Cmd::GotoFile
            | Cmd::GotoSymbol
            | Cmd::GotoLine
            | Cmd::GotoOffset
            | Cmd::GotoTime
            | Cmd::TimeAllTabs
            | Cmd::Timeline
            | Cmd::TimeGaps
            | Cmd::Patterns
            | Cmd::CompareLogs
            | Cmd::Traces
            | Cmd::LogReport
            | Cmd::CheckJson
            | Cmd::MatchBracket => "Search",
            Cmd::Palette
            | Cmd::Shortcuts
            | Cmd::ExportSettings
            | Cmd::ImportSettings
            | Cmd::Portable
            | Cmd::UnpackDir
            | Cmd::CheckUpdates
            | Cmd::PerfOverlay
            | Cmd::About
            | Cmd::CopyDiagnostics => "Help",
            Cmd::AskAi | Cmd::AiSettings | Cmd::AiExplain | Cmd::AiReport => "AI",
            _ => "View",
        }
    }

    pub fn default_key(self) -> Option<KeyboardShortcut> {
        match self {
            Cmd::New => key(CTRL, Key::N),
            Cmd::Open => key(CTRL, Key::O),
            Cmd::OpenFolder => key(CTRL_SHIFT, Key::O),
            Cmd::OpenRemote => key(CTRL_SHIFT, Key::U),
            Cmd::Sidebar => key(CTRL_SHIFT, Key::E),
            Cmd::Save => key(CTRL, Key::S),
            Cmd::SaveAs => key(CTRL_SHIFT, Key::S),
            Cmd::CloseTab => key(CTRL, Key::W),
            // Ctrl+Shift+T is the time jump here, so the reopen takes the Alt hand as well.
            Cmd::ReopenClosedTab => key(
                Modifiers {
                    alt: true,
                    shift: true,
                    ..Modifiers::NONE
                },
                Key::T,
            ),
            Cmd::NextTab => key(Modifiers::CTRL, Key::Tab),
            Cmd::PrevTab => key(CTRL_SHIFT_RAW, Key::Tab),
            Cmd::Undo => key(CTRL, Key::Z),
            Cmd::Redo => key(CTRL, Key::Y),
            Cmd::Cut => key(CTRL, Key::X),
            Cmd::Copy => key(CTRL, Key::C),
            Cmd::Paste => key(CTRL, Key::V),
            Cmd::SelectAll => key(CTRL, Key::A),
            Cmd::AddNextOccurrence => key(CTRL, Key::D),
            Cmd::SelectAllOccurrences => key(Modifiers::ALT, Key::F3),
            Cmd::AddCursorAbove => key(CTRL_ALT, Key::ArrowUp),
            Cmd::AddCursorBelow => key(CTRL_ALT, Key::ArrowDown),
            Cmd::SplitIntoLines => key(ALT_SHIFT, Key::I),
            Cmd::DuplicateLine => key(CTRL_SHIFT, Key::D),
            // Alt+arrows, the line-move keys of VS Code and EmEditor; on macOS this is Option,
            // and the arrows are free there because navigation took the left and right ones.
            Cmd::MoveLineUp => key(Modifiers::ALT, Key::ArrowUp),
            Cmd::MoveLineDown => key(Modifiers::ALT, Key::ArrowDown),
            // The VS Code pair: Ctrl+Enter puts a line below, Ctrl+Shift+Enter above. The text
            // view's own Enter never takes them; the dispatcher consumes the shortcut first.
            Cmd::InsertLineAbove => key(CTRL_SHIFT, Key::Enter),
            Cmd::InsertLineBelow => key(CTRL, Key::Enter),
            Cmd::DeleteLine => key(CTRL_SHIFT, Key::K),
            Cmd::ToggleComment => key(CTRL, Key::Slash),
            // Ctrl+Space, the key UltraEdit and EmEditor give the completion popup.
            Cmd::Complete => key(CTRL, Key::Space),
            Cmd::InsertTime => key(CTRL_SHIFT, Key::M),
            Cmd::CopyFileLine => key(CTRL_SHIFT, Key::C),
            Cmd::ToggleBookmark => key(CTRL, Key::F2),
            Cmd::NextBookmark => key(Modifiers::NONE, Key::F2),
            Cmd::PrevBookmark => key(Modifiers::SHIFT, Key::F2),
            Cmd::NoteOnLine => key(CTRL_SHIFT, Key::F2),
            Cmd::AddToCase => key(CTRL_ALT, Key::F2),
            Cmd::Find => key(CTRL, Key::F),
            Cmd::Replace => key(CTRL, Key::H),
            Cmd::FindNext => key(Modifiers::NONE, Key::F3),
            Cmd::FindPrev => key(Modifiers::SHIFT, Key::F3),
            Cmd::Filter => key(CTRL_SHIFT, Key::F),
            Cmd::FindInFiles => key(CTRL_ALT, Key::F),
            Cmd::ReplaceInFiles => key(CTRL_ALT, Key::H),
            Cmd::CompareFolders => key(CTRL_ALT, Key::D),
            Cmd::FindDuplicates => key(CTRL_ALT, Key::U),
            Cmd::RenameAll => key(CTRL_ALT, Key::R),
            Cmd::NextLevel => key(Modifiers::NONE, Key::F8),
            Cmd::PrevLevel => key(Modifiers::SHIFT, Key::F8),
            Cmd::FollowId => key(CTRL_SHIFT, Key::I),
            Cmd::Properties => key(CTRL, Key::I),
            Cmd::PasteHistory => key(CTRL_SHIFT, Key::V),
            Cmd::Registers => key(CTRL_ALT, Key::V),
            Cmd::NextDiff => key(Modifiers::NONE, Key::F7),
            Cmd::Fullscreen => key(Modifiers::NONE, Key::F11),
            Cmd::Zen => key(CTRL_SHIFT, Key::F11),
            Cmd::PrevDiff => key(Modifiers::SHIFT, Key::F7),
            Cmd::NextResult => key(Modifiers::NONE, Key::F4),
            Cmd::PrevResult => key(Modifiers::SHIFT, Key::F4),
            Cmd::NextTabBar => key(CTRL, Key::PageDown),
            Cmd::PrevTabBar => key(CTRL, Key::PageUp),
            Cmd::GotoTab(n) => key(
                CTRL,
                [
                    Key::Num1,
                    Key::Num2,
                    Key::Num3,
                    Key::Num4,
                    Key::Num5,
                    Key::Num6,
                    Key::Num7,
                    Key::Num8,
                    Key::Num9,
                ][(n.clamp(1, 9) - 1) as usize],
            ),
            Cmd::NavBack => key(Modifiers::ALT, Key::ArrowLeft),
            Cmd::NavForward => key(Modifiers::ALT, Key::ArrowRight),
            // The print sheet takes the third hand: Ctrl+P, Ctrl+Shift+P and Ctrl+Alt+P are the
            // goto, the palette and the preview here, and none of them gives way.
            Cmd::Print => key(CTRL_ALT_SHIFT, Key::P),
            Cmd::GotoFile => key(CTRL, Key::P),
            Cmd::GotoSymbol => key(CTRL, Key::R),
            Cmd::GotoLine => key(CTRL, Key::G),
            Cmd::GotoOffset => key(CTRL_SHIFT, Key::G),
            Cmd::GotoTime => key(CTRL_SHIFT, Key::T),
            Cmd::TimeAllTabs => key(CTRL_ALT, Key::T),
            Cmd::Fold => key(CTRL_SHIFT, Key::OpenCurlyBracket),
            Cmd::RunCommand => key(CTRL_SHIFT, Key::R),
            // The recorder's keys, as in the editors this feature comes from.
            Cmd::MacroRecord => key(Modifiers::NONE, Key::F9),
            Cmd::MacroPlay => key(Modifiers::NONE, Key::F10),
            Cmd::Unfold => key(CTRL_SHIFT, Key::CloseCurlyBracket),
            Cmd::Timeline => key(CTRL_SHIFT, Key::H),
            Cmd::MatchBracket => key(CTRL, Key::CloseBracket),
            Cmd::WordWrap => key(Modifiers::ALT, Key::Z),
            Cmd::TableView => key(CTRL, Key::T),
            Cmd::JsonStructure => key(CTRL_SHIFT, Key::J),
            Cmd::MarkdownPreview => key(CTRL_ALT, Key::P),
            Cmd::MarkdownSplit => key(CTRL_ALT, Key::M),
            Cmd::LogFields => key(CTRL_SHIFT, Key::L),
            Cmd::SplitView => key(CTRL, Key::Backslash),
            Cmd::FileWorkspace => key(CTRL_ALT, Key::E),
            Cmd::ZoomIn => key(CTRL, Key::Equals),
            Cmd::ZoomOut => key(CTRL, Key::Minus),
            Cmd::ZoomReset => key(CTRL, Key::Num0),
            Cmd::PerfOverlay => key(Modifiers::NONE, Key::F12),
            Cmd::Palette => key(CTRL_SHIFT, Key::P),
            Cmd::AskAi => key(CTRL, Key::K),
            _ => None,
        }
    }

    /// A key the command answers however its keymap is set. Two commands have one, and only because
    /// the habit is wider than any one editor: Ctrl+= and Ctrl+- size the text in browsers, in
    /// Photoshop and here, while IDEA puts its font keys on Alt+Shift+. and Alt+Shift+,. A borrowed
    /// map may move a command's own key, but taking one of these away would cost a person a reflex
    /// they never chose.
    pub fn also_key(self) -> Option<KeyboardShortcut> {
        match self {
            Cmd::ZoomIn => key(CTRL, Key::Equals),
            Cmd::ZoomOut => key(CTRL, Key::Minus),
            _ => None,
        }
    }

    /// Editing keys the text view handles itself; they are listed but cannot be rebound.
    pub fn fixed_key(self) -> bool {
        matches!(
            self,
            Cmd::Undo
                | Cmd::Redo
                | Cmd::Cut
                | Cmd::Copy
                | Cmd::Paste
                | Cmd::SelectAll
                | Cmd::DeleteLine
        )
    }

    /// Commands whose key belongs to the open document's text, caret, marks or folds. While the
    /// side bar holds the keyboard, the same chord must not reach the file behind it.
    pub fn document_key(self) -> bool {
        matches!(
            self,
            Cmd::AddNextOccurrence
                | Cmd::SelectAllOccurrences
                | Cmd::AddCursorAbove
                | Cmd::AddCursorBelow
                | Cmd::SplitIntoLines
                | Cmd::DuplicateLine
                | Cmd::MoveLineUp
                | Cmd::MoveLineDown
                | Cmd::InsertLineAbove
                | Cmd::InsertLineBelow
                | Cmd::ToggleComment
                | Cmd::Complete
                | Cmd::InsertTime
                | Cmd::HashSelection
                | Cmd::CopyFileLine
                | Cmd::ToggleBookmark
                | Cmd::NextBookmark
                | Cmd::PrevBookmark
                | Cmd::NoteOnLine
                | Cmd::AddToCase
                | Cmd::Case
                | Cmd::CopyBookmarkLines
                | Cmd::ExtractBookmarkLines
                | Cmd::DeleteBookmarkLines
                | Cmd::DeleteUnbookmarkedLines
                | Cmd::FindNext
                | Cmd::FindPrev
                | Cmd::NextLevel
                | Cmd::PrevLevel
                | Cmd::NextDiff
                | Cmd::PrevDiff
                | Cmd::NextResult
                | Cmd::PrevResult
                | Cmd::FollowId
                | Cmd::Fold
                | Cmd::Unfold
                | Cmd::FoldAll1
                | Cmd::FoldAll2
                | Cmd::UnfoldAll
                | Cmd::MatchBracket
                | Cmd::PasteHistory
        )
    }
}

/// Key bindings: the defaults with the user's changes on top.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Keymap {
    /// Changed bindings; `None` removes the default.
    pub changed: HashMap<Cmd, Option<KeyboardShortcut>>,
    /// Keys that play a macro kept under a name (Edit → Macros), by that name. The commands are
    /// matched before these, so a key a command waits for never plays a macro.
    pub macros: HashMap<String, KeyboardShortcut>,
}

impl Keymap {
    pub fn get(&self, c: Cmd) -> Option<KeyboardShortcut> {
        if c.fixed_key() {
            return c.default_key();
        }
        match self.changed.get(&c) {
            Some(k) => *k,
            None => c.default_key(),
        }
    }

    /// The bindings in matching order: more modifiers first, because egui matches a shortcut
    /// even when extra Shift is held.
    pub fn bound(&self) -> Vec<(Cmd, KeyboardShortcut)> {
        let mut v: Vec<(Cmd, KeyboardShortcut)> = Cmd::all()
            .filter(|c| !c.fixed_key())
            .filter_map(|c| Some((c, self.get(c)?)))
            .collect();
        // Count each modifier axis on its own rather than Ctrl-or-Command as one. egui answers a
        // chord that names only Command when the press also carried Control, but not the other way
        // round, so the chord naming both is the more specific of the pair and must be tried first
        // or the plain one steals it. The IntelliJ keys on macOS put two commands on exactly that
        // pair: select-all-occurrences on Command-Control-G and add-next-occurrence on Control-G.
        let n = |m: Modifiers| m.shift as u8 + m.alt as u8 + m.ctrl as u8 + m.command as u8;
        v.sort_by_key(|(_, k)| std::cmp::Reverse(n(k.modifiers)));
        v
    }

    /// The command that `k` is bound to, if any.
    pub fn owner(&self, k: KeyboardShortcut) -> Option<Cmd> {
        Cmd::all().find(|&c| self.get(c) == Some(k))
    }

    /// The macro that `k` plays, if any.
    pub fn macro_owner(&self, k: KeyboardShortcut) -> Option<String> {
        self.macros
            .iter()
            .find(|(_, v)| **v == k)
            .map(|(n, _)| n.clone())
    }

    /// The keys of the kept macros, by name, which is the order the shortcuts window lists them in.
    pub fn macro_bindings(&self) -> Vec<(String, KeyboardShortcut)> {
        let mut v: Vec<(String, KeyboardShortcut)> =
            self.macros.iter().map(|(n, k)| (n.clone(), *k)).collect();
        v.sort_by(|a, b| a.0.cmp(&b.0));
        v
    }

    /// Takes `k` away from the macro that had it, which is what binding the key to a command does.
    pub fn drop_macro_key(&mut self, k: KeyboardShortcut) {
        if let Some(name) = self.macro_owner(k) {
            self.macros.remove(&name);
        }
    }
}

pub fn key_text(k: KeyboardShortcut) -> String {
    key_text_on(k, cfg!(target_os = "macos"))
}

/// A chord in the words a person reads next to the keyboard. egui ends a shortcut with the name it
/// files the key under, so `Shift+Cmd+CloseBracket` - right for a log, useless on screen, because no
/// keycap says CloseBracket. IntelliJ writes `Shift+Cmd+]`, and so does this.
pub fn key_text_on(k: KeyboardShortcut, on_mac: bool) -> String {
    let names = &egui::ModifierNames::NAMES;
    let mut out = names.format(&k.modifiers, on_mac);
    if !out.is_empty() {
        out.push_str(names.concat);
    }
    out.push_str(keycap(k.logical_key));
    out
}

/// The character on the keycap, which is what egui's `symbol_or_name` gives for brackets, slashes and
/// punctuation. Its arrows come back as ⏶ ⏵ ⏷ ⏴, glyphs the fonts egui ships do not carry, so those
/// keep the word.
fn keycap(key: Key) -> &'static str {
    match key {
        Key::ArrowUp => "Up",
        Key::ArrowDown => "Down",
        Key::ArrowLeft => "Left",
        Key::ArrowRight => "Right",
        other => other.symbol_or_name(),
    }
}

/// The key pressed this frame, with the modifiers it came with, and an empty queue after it, so
/// that a capture takes the key once and the widgets of the frame do not see it too.
pub(crate) fn pressed_key(
    ctx: &egui::Context,
    clips: &mut super::clip_keys::ClipKeys,
) -> Option<(Key, Modifiers)> {
    clips.captured(ctx)
}

/// The modifiers a binding is kept with: the command key of the platform counts as Ctrl, and the
/// Control key itself is not carried over, so that a settings file means the same on a Mac and a
/// Windows machine.
pub(crate) fn capture_modifiers(m: Modifiers) -> Modifiers {
    Modifiers {
        alt: m.alt,
        shift: m.shift,
        command: m.command || m.ctrl,
        ctrl: false,
        mac_cmd: false,
    }
}

/// Serialised binding: "ctrl+shift+F" style, as egui names keys. "ctrl" is the command key
/// (Ctrl, or Cmd on a Mac); "rawctrl" is the Control key itself (Ctrl+Tab), and both appear on a
/// chord that holds the two, which is how Cmd+Ctrl+G on a Mac comes back.
pub fn key_to_string(k: Option<KeyboardShortcut>) -> String {
    let Some(k) = k else { return "none".into() };
    let m = k.modifiers;
    let mut s = String::new();
    for (on, name) in [
        (m.command, "ctrl+"),
        (m.ctrl, "rawctrl+"),
        (m.alt, "alt+"),
        (m.shift, "shift+"),
    ] {
        if on {
            s.push_str(name);
        }
    }
    s.push_str(k.logical_key.name());
    s
}

pub fn key_from_string(s: &str) -> Option<Option<KeyboardShortcut>> {
    if s == "none" {
        return Some(None);
    }
    let mut m = Modifiers::NONE;
    let mut rest = s;
    loop {
        if let Some(r) = rest.strip_prefix("ctrl+") {
            m.command = true;
            rest = r;
        } else if let Some(r) = rest.strip_prefix("rawctrl+") {
            m.ctrl = true;
            rest = r;
        } else if let Some(r) = rest.strip_prefix("alt+") {
            m.alt = true;
            rest = r;
        } else if let Some(r) = rest.strip_prefix("shift+") {
            m.shift = true;
            rest = r;
        } else {
            break;
        }
    }
    Some(Some(KeyboardShortcut::new(m, Key::from_name(rest)?)))
}

/// The command palette's state.
#[derive(Default)]
pub struct Palette {
    pub query: String,
    pub selected: usize,
    focus: bool,
}

/// Help → Keyboard shortcuts: which command waits for a new key.
#[derive(Default)]
pub struct ShortcutsUi {
    pub open: bool,
    pub capturing: Option<Cmd>,
    pub filter: String,
    pub conflict: Option<String>,
    /// What switching a keymap did, cleared when the window closes.
    pub keymap_note: Option<String>,
    /// Why a keymap file was not used, worded from the problems the file layer returned.
    pub keymap_error: Option<String>,
    /// The keymap files on disk, with the label each one asked for. Rescanned while the window is
    /// open, because a person may drop a file in from a terminal, and a folder read every frame is
    /// not something a window should do.
    pub keymap_files: Vec<(String, String)>,
    /// When the files were last read, in the clock the window draws on.
    pub keymap_files_at: f64,
}

/// Keys that are not commands, for the shortcuts window.
const OTHER_KEYS: &[(&str, &str)] = &[
    (
        "Ctrl+←/→, Ctrl+Backspace/Delete",
        "Word movement / delete word",
    ),
    (
        "Home / End, Ctrl+Home / Ctrl+End",
        "Line start (smart) / end, document start / end",
    ),
    ("Ctrl+wheel", "Zoom"),
    ("Double / triple click", "Select word / line"),
    ("Alt+drag", "Column (block) selection"),
    ("Ctrl+click, Alt+click", "Add a cursor"),
    ("Ctrl+drag", "Add a selection"),
    ("Esc", "Back to one cursor"),
    ("Up / Down in the find field", "Search history"),
];

/// Why a borrowed keymap leaves one of its product's own actions unbound, in the words the
/// shortcuts window prints next to it. The action keeps the name the other product gives it; the
/// reason is ours.
fn keymap_why(why: &str) -> &'static str {
    match why {
        "fixed" => tr("The keys of this action cannot be changed"),
        "taken" => tr("A mouse or typing gesture already holds this key"),
        "gesture" => tr("This is a gesture, not a key chord"),
        "same" => tr("Verilume puts these keys to another use"),
        _ => tr("Verilume has no command for this action"),
    }
}

/// Why a line of an imported keymap was not taken. The file says a command and a key; the keymap
/// says which of the two Verilume cannot use, and the window has to say it back in the same words
/// each time, because a person reads the list to find the one line to fix.
fn keymap_refusal(why: &str) -> &'static str {
    match why {
        "none" => tr("is not a command Verilume has"),
        "fixed" => tr("has keys that cannot be changed"),
        "taken" => tr("wants a key another command already answers"),
        _ => tr("does not name a key"),
    }
}

/// The lines a keymap file asked for that this editor would not take, one under the other.
fn keymap_refusals(rejected: &[(String, &'static str)]) -> String {
    let mut out = tr("These lines of the file were refused:").to_string();
    for (cmd, why) in rejected {
        out.push_str(&format!("\n{cmd} — {}", keymap_refusal(why)));
    }
    out
}

/// What is wrong with a keymap file, one line per problem. A hand-written file usually has one
/// mistake, and the person needs the sentence rather than a dialog that says it failed.
fn keymap_problems(problems: &[super::keymap_file::Problem]) -> String {
    use super::keymap_file::Problem as P;
    let mut out = String::new();
    for p in problems {
        let said = match p {
            P::TooBig(bytes) => {
                let size = verilume::jobs::human_bytes(*bytes);
                trf(
                    "{size} is too big to be a keymap. Pick the file Verilume exported.",
                    &[("size", size.as_str())],
                )
            }
            P::Json(e) => trf(
                "It is not a keymap file: {error}.",
                &[("error", e.as_str())],
            ),
            P::NoName => tr("It does not say what the keymap is called.").to_string(),
            P::UnknownParent(parent) => trf(
                "It asks to build on “{name}”, which is not a keymap Verilume has.",
                &[("name", parent.as_str())],
            ),
            P::Twice(cmd) => trf("“{cmd}” is given twice.", &[("cmd", cmd.as_str())]),
            P::UnknownCmd(cmd) => trf("“{cmd}” is not a command.", &[("cmd", cmd.as_str())]),
            P::Unreadable(cmd, chord) => trf(
                "“{chord}”, said of “{cmd}”, is not a key.",
                &[("chord", chord.as_str()), ("cmd", cmd.as_str())],
            ),
            P::Empty => tr("It changes no keys.").to_string(),
        };
        if !out.is_empty() {
            out.push('\n');
        }
        out.push_str(&said);
    }
    out
}

/// True if every word of `query` occurs in `text` (case-insensitive).
fn matches(query: &str, text: &str) -> bool {
    let t = text.to_lowercase();
    query
        .to_lowercase()
        .split_whitespace()
        .all(|w| t.contains(w))
}

/// Whether the palette lists this command for this query. The words a command answers to are its
/// label in the language being shown, its English label, and its group, so a person who knows the
/// English name finds it in a Chinese interface, and a person searching for the group finds the
/// commands kept together in it.
pub(crate) fn palette_matches(query: &str, cmd: Cmd) -> bool {
    matches(
        query,
        &format!("{} {} {}", tr(cmd.label()), cmd.label(), tr(cmd.group())),
    )
}

pub(super) fn text_field_focused(ctx: &egui::Context) -> bool {
    ctx.memory(|m| m.focused())
        .is_some_and(|id| egui::TextEdit::load_state(ctx, id).is_some())
}

impl VerilumeApp {
    /// Whether the side bar is the view the keyboard acts on now.
    fn sidebar_owns_keyboard(&self, ctx: &egui::Context) -> bool {
        self.folder.key_focus
            && self.folder.visible
            && self.folder.root.is_some()
            && !text_field_focused(ctx)
    }

    /// What a side bar command acts on: the chosen rows other than the root itself.
    fn sidebar_chosen(&self) -> Vec<std::path::PathBuf> {
        let root = self.folder.root.clone();
        let chosen: Vec<std::path::PathBuf> = self
            .folder
            .selected
            .iter()
            .filter(|p| root.as_deref().is_none_or(|r| !super::same_path(p, r)))
            .cloned()
            .collect();
        chosen
    }

    pub(crate) fn run(&mut self, ctx: &egui::Context, cmd: Cmd) {
        fn doc(app: &mut VerilumeApp) -> Option<&mut super::document::Document> {
            let i = app.active;
            app.docs.get_mut(i)
        }
        // The recorder sits at the one door every command comes through — menu, palette, tool bar,
        // key — so a step is gathered however the person reached it.
        if self.macro_ui.on && !self.macro_ui.gather(cmd) {
            self.macro_ui.on = false;
            self.notify(
                trf(
                    "A macro gathers at most {count} steps, so the recording stopped.",
                    &[("count", &super::macros::MAX_STEPS.to_string())],
                )
                .to_string(),
                None,
            );
        }
        // Edit-menu clipboard and selection commands follow the view that holds the keyboard;
        // the editor behind a focused side bar must not take them.
        if self.sidebar_owns_keyboard(ctx) {
            let busy = self.file_ops.busy.is_some() || self.file_ops.trashing > 0;
            match cmd {
                Cmd::Cut | Cmd::Copy => {
                    let chosen = self.sidebar_chosen();
                    if !busy && !chosen.is_empty() {
                        self.set_clip(chosen, cmd == Cmd::Cut);
                    }
                    return;
                }
                Cmd::Paste => {
                    if self.file_ops.trashing == 0 {
                        if let Some(dir) = self.sidebar_dir() {
                            self.paste_files(dir);
                        }
                    }
                    return;
                }
                Cmd::SelectAll => {
                    self.folder.select_all();
                    return;
                }
                Cmd::Undo | Cmd::Redo => return,
                _ => {}
            }
        }
        let active = self.active;
        match cmd {
            Cmd::New => {
                self.new_doc();
                self.show_editor();
            }
            Cmd::Open => self.open_dialog(),
            Cmd::OpenHex => self.open_hex_dialog(),
            Cmd::OpenFolder => self.open_folder_dialog(),
            Cmd::OpenRemote => self.open_remote_dialog(),
            Cmd::OpenLogSource => self.open_log_sources(),
            Cmd::CloseFolder => self.close_folder(),
            Cmd::Sidebar => self.toggle_sidebar(),
            Cmd::Save => self.save(false),
            Cmd::SaveAs => self.save(true),
            Cmd::CloseTab => {
                if let Some(id) = self.docs.get(active).map(|d| d.id) {
                    self.close_tab(id, false);
                }
            }
            Cmd::NextTab => self.switch_tab(true),
            Cmd::PrevTab => self.switch_tab(false),
            Cmd::CloseOthers => {
                if let Some(id) = self.docs.get(active).map(|d| d.id) {
                    self.close_others(id);
                }
            }
            Cmd::ReopenClosedTab => self.reopen_closed(),
            Cmd::PinTab => {
                if let Some(id) = self.docs.get(active).map(|d| d.id) {
                    self.toggle_pin(id);
                }
            }
            Cmd::Exit => ctx.send_viewport_cmd(egui::ViewportCommand::Close),
            Cmd::Print => self.open_print(),
            Cmd::ExportLines => self.open_export_lines(),
            Cmd::SaveSelection => self.save_selection_as(),
            Cmd::ShareSafely => self.open_share(),
            Cmd::SplitFile => self.open_split(),
            Cmd::Compare => self.compare_dialog(),
            Cmd::CompareTexts => {
                self.compare_texts.bytes = false;
                self.compare_texts.open = true;
            }
            Cmd::CompareBytes => self.compare_bytes_dialog(),
            Cmd::CompareFolders => self.open_folder_compare(),
            Cmd::FindDuplicates => self.open_duplicates(),
            Cmd::WorkspaceOpen => self.open_workspace_window(),
            Cmd::WorkspaceRefresh => self.workspace_refresh(),
            Cmd::WorkspaceDiff => self.workspace_diff_against(),
            Cmd::RenameAll => {
                let chosen = self.folder.selected.clone();
                self.open_rename_all(chosen);
            }
            Cmd::UndoRename => self.undo_rename_all(),
            Cmd::CompareSaved => self.start_diff_with(super::extras::DiffOther::Saved),
            Cmd::ApplyPatch => self.apply_patch_dialog(),
            Cmd::RepairRecords => self.repair_records(),
            Cmd::RepairWorkshop => self.open_repair_workshop(),
            Cmd::VerifyFile => self.verify_file(),
            Cmd::ReconcileCampaign => self.reconcile_campaign(),
            Cmd::LedgerBrowser => self.browse_ledgers(),
            Cmd::PatchProposals => self.open_proposals(),
            Cmd::ExportAuditReport => self.export_audit_report(),
            Cmd::ColumnEditor => self.open_column_editor(),
            Cmd::PasteHistory => self.open_paste_history(),
            Cmd::Registers => self.open_registers(),
            Cmd::CopyMarkdown => self.copy_as(ctx, super::copy_as::CopyAs::Markdown),
            Cmd::CopyHtml => self.copy_as(ctx, super::copy_as::CopyAs::Html),
            Cmd::RevealFile | Cmd::OpenTerminal | Cmd::OpenWithDefault => {
                let action = match cmd {
                    Cmd::RevealFile => super::shell::ShellAction::Reveal,
                    Cmd::OpenTerminal => super::shell::ShellAction::Terminal,
                    _ => super::shell::ShellAction::Default,
                };
                if let Some(id) = self.docs.get(self.active).map(|d| d.id) {
                    self.shell_doc(id, action);
                }
            }
            Cmd::Properties => self.open_properties(),
            Cmd::ColumnarInfo => self.open_columnar_info(),
            Cmd::AskAi => self.open_ask(),
            Cmd::AiSettings => self.open_ai_settings(),
            Cmd::AiExplain => self.ai_explain(),
            Cmd::AiReport => self.ai_report(),
            Cmd::CompareBackup => {
                if let Some(p) = self.docs.get(self.active).and_then(|d| d.path.as_deref()) {
                    let bak = verilume::save::backup_path_for(p);
                    self.start_diff_with(super::extras::DiffOther::Backup(bak));
                }
            }
            Cmd::MergeLogs => self.open_merge(),
            Cmd::JoinTables => self.open_join(),
            Cmd::CompareJson => self.compare_json_dialog(),
            Cmd::ArrayToLines => self.array_to_lines(),
            Cmd::LinesToArray => self.lines_to_array(),
            Cmd::LogfmtTable => self.open_log_table(),
            Cmd::LogFormats => self.log_formats.open = true,
            Cmd::SqlDump => self.open_sql_dump(),
            Cmd::SqliteBrowse => self.open_sqlite_browse(),
            Cmd::Undo => doc(self).into_iter().for_each(|d| d.undo()),
            Cmd::Redo => doc(self).into_iter().for_each(|d| d.redo()),
            // As Ctrl+X / C / V: the view with the focus gets the event in the next frame.
            Cmd::Cut => ctx.send_viewport_cmd(egui::ViewportCommand::RequestCut),
            Cmd::Copy => ctx.send_viewport_cmd(egui::ViewportCommand::RequestCopy),
            Cmd::Paste => ctx.send_viewport_cmd(egui::ViewportCommand::RequestPaste),
            Cmd::SelectAll => {
                if let Some(d) = doc(self) {
                    d.view.anchor = d.min_caret();
                    d.view.caret = d.buf.len();
                }
            }
            Cmd::AddNextOccurrence => self.add_next_occurrence(),
            Cmd::SelectAllOccurrences => self.select_all_occurrences(),
            Cmd::AddCursorAbove => self.add_cursor_line(true),
            Cmd::AddCursorBelow => self.add_cursor_line(false),
            Cmd::SplitIntoLines => self.split_into_lines(),
            Cmd::DuplicateLine => doc(self).into_iter().for_each(|d| d.duplicate_line()),
            Cmd::MoveLineUp => doc(self).into_iter().for_each(|d| d.move_lines(true)),
            Cmd::MoveLineDown => doc(self).into_iter().for_each(|d| d.move_lines(false)),
            Cmd::InsertLineAbove => doc(self).into_iter().for_each(|d| d.insert_line(true)),
            Cmd::InsertLineBelow => doc(self).into_iter().for_each(|d| d.insert_line(false)),
            Cmd::DeleteLine => doc(self).into_iter().for_each(|d| d.delete_line()),
            Cmd::ToggleComment => {
                let done =
                    doc(self).map(|d| d.effective_lang().comment().map(|c| d.toggle_comment(c)));
                match done {
                    Some(None) => {
                        self.notify(tr("This kind of file has no comments.").into(), None)
                    }
                    Some(Some(Err(e))) => self.error = Some(tr(e).into()),
                    _ => {}
                }
            }
            Cmd::CopyFileLine => self.copy_file_line(ctx),
            Cmd::Complete => self.open_complete(),
            Cmd::InsertTime => self.open_insert_time(),
            Cmd::HashSelection => self.open_hash(),
            Cmd::SortColumn => self.open_sort_column(),
            Cmd::AffixLines => self.open_affix_lines(),
            // Over a block, the mark lands on every line the selection touches.
            Cmd::ToggleBookmark => self.toggle_bookmark_lines(),
            Cmd::NextBookmark => doc(self).into_iter().for_each(|d| d.goto_bookmark(true)),
            Cmd::PrevBookmark => doc(self).into_iter().for_each(|d| d.goto_bookmark(false)),
            Cmd::ClearBookmarks => doc(self).into_iter().for_each(|d| d.clear_bookmarks()),
            Cmd::NoteOnLine => self.note_on_line(),
            Cmd::Bookmarks => self.bookmarks.open = true,
            Cmd::ExportBookmarks => self.save_bookmarks_markdown(),
            Cmd::CopyBookmarkLines => self.copy_bookmark_lines(),
            Cmd::ExtractBookmarkLines => self.extract_bookmark_lines(),
            Cmd::DeleteBookmarkLines => self.drop_bookmark_lines(true),
            Cmd::DeleteUnbookmarkedLines => self.drop_bookmark_lines(false),
            Cmd::AddToCase => {
                self.add_line_to_case();
            }
            Cmd::Case => self.open_case_window(),
            Cmd::ReadOnly => {
                doc(self)
                    .into_iter()
                    .for_each(|d| d.read_only = !d.read_only);
                self.persist_state();
            }
            Cmd::Find => self.open_search(false),
            Cmd::Replace => self.open_search(true),
            Cmd::FindNext => self.find_next(true),
            Cmd::FindPrev => self.find_next(false),
            Cmd::FindAll => {
                self.open_search(false);
                self.find_all();
            }
            Cmd::Filter => {
                self.open_search(false);
                self.start_filter();
            }
            Cmd::FilterWithin => self.filter_within(),
            Cmd::FindInFiles => self.open_find_in_files(),
            Cmd::FindOpenTabs => self.find_open_tabs(),
            Cmd::ReplaceInFiles => self.open_replace_in_files(),
            Cmd::ReplacePairs => self.open_pairs_win(),
            Cmd::ReplaceEveryTab => self.replace_every_tab(),
            Cmd::NextLevel => self.next_level(true),
            Cmd::PrevLevel => self.next_level(false),
            Cmd::NextDiff => self.step_diff(true),
            Cmd::OnlyIn => self.open_only_in(),
            Cmd::PrevDiff => self.step_diff(false),
            Cmd::NextResult => self.step_result(true),
            Cmd::PrevResult => self.step_result(false),
            Cmd::NextTabBar => self.step_tab_bar(true),
            Cmd::PrevTabBar => self.step_tab_bar(false),
            Cmd::GotoTab(n) => self.goto_tab(n),
            Cmd::NavBack => self.nav_back(),
            Cmd::NavForward => self.nav_forward(),
            Cmd::FollowId => self.follow_id_at_caret(),
            Cmd::IdPatterns => self.open_id_patterns(),
            Cmd::GotoFile => self.open_quick_open(),
            Cmd::GotoSymbol => self.open_symbols(),
            Cmd::GotoLine => {
                self.folder.key_focus = false;
                self.goto = GotoDialog::new(GotoMode::Line);
            }
            Cmd::GotoOffset => {
                self.folder.key_focus = false;
                self.goto = GotoDialog::new(GotoMode::Offset);
            }
            Cmd::GotoTime => {
                self.folder.key_focus = false;
                self.goto = GotoDialog::new(GotoMode::Time);
            }
            Cmd::TimeAllTabs => self.time_all_tabs(),
            Cmd::Fold => self.fold_at_caret(),
            Cmd::Unfold => self.unfold_at_caret(),
            Cmd::FoldAll1 => self.fold_all(1),
            Cmd::FoldAll2 => self.fold_all(2),
            Cmd::UnfoldAll => self.unfold_all(),
            Cmd::RunCommand => self.open_run_command(),
            Cmd::JsonCrumb => {
                self.settings.json_crumb = !self.settings.json_crumb;
                self.persist_state();
            }
            Cmd::MatchBracket => self.goto_matching_bracket(),
            Cmd::TimeGaps => self.open_gaps(),
            Cmd::Patterns => self.open_patterns(),
            Cmd::CompareLogs => self.open_compare_logs(),
            Cmd::Traces => self.open_traces(),
            Cmd::LogReport => self.open_log_report(),
            Cmd::Alerts => self.open_alerts(),
            Cmd::CheckJson => self.check_json(None),
            Cmd::Timeline => {
                if self.is_on(Cmd::Timeline) {
                    self.timeline.open = false;
                } else {
                    self.open_timeline();
                }
            }
            Cmd::WordWrap => {
                doc(self).into_iter().for_each(|d| {
                    d.view.wrap = !d.view.wrap;
                    d.view.scroll_to_caret = true;
                });
                self.persist_state();
            }
            Cmd::HexView => {
                doc(self).into_iter().for_each(|d| {
                    d.hex = !d.hex;
                    d.view.scroll_to_caret = true;
                });
                self.persist_state();
            }
            Cmd::TableView => {
                doc(self).into_iter().for_each(|d| {
                    d.table = !d.table;
                    d.view.scroll_to_caret = true;
                });
                self.persist_state();
            }
            Cmd::JsonStructure => self.toggle_json_panel(),
            Cmd::MarkdownSource => self.set_md_mode(super::md_panel::MdMode::Off),
            Cmd::MarkdownPreview => self.toggle_md(false),
            Cmd::MarkdownSplit => self.toggle_md(true),
            Cmd::LogFields => self.fields.open = !self.fields.open,
            Cmd::JsonFields => self.start_json_fields(),
            Cmd::JsonFindings => self.start_json_findings(),
            Cmd::CheckRows => self.check_rows(),
            Cmd::JsonlTable => self.open_jsonl_table(),
            Cmd::Follow => {
                doc(self).into_iter().for_each(|d| d.follow = !d.follow);
                self.persist_state();
            }
            Cmd::SplitView => doc(self).into_iter().for_each(toggle_split),
            Cmd::FileWorkspace => self.toggle_workspace(),
            Cmd::CompareSideBySide => {
                self.side_by_side = !self.side_by_side;
                if self.side_by_side && self.diff.is_none() {
                    self.notify(
                        tr("Compare the file with another first (File → Comparison → Compare with…).")
                            .into(),
                        None,
                    );
                }
            }
            Cmd::Syntax => self.settings.syntax = !self.settings.syntax,
            Cmd::ShowWhitespace => {
                let on = if self.code_shown() {
                    &mut self.settings.show_ws_code
                } else {
                    &mut self.settings.show_ws
                };
                *on = !*on;
                self.persist_state();
            }
            Cmd::ShowBreaks => {
                self.settings.show_breaks = !self.settings.show_breaks;
                self.persist_state();
            }
            Cmd::AnsiColours => {
                self.settings.ansi_colors = !self.settings.ansi_colors;
                self.persist_state();
            }
            Cmd::DarkTheme => {
                self.settings.theme = self.settings.theme.flipped();
                self.settings.theme_system = false;
                self.apply_look(ctx);
                self.persist_state();
            }
            Cmd::SystemTheme => {
                self.settings.theme_system = true;
                self.apply_look(ctx);
                self.settings.theme = super::theme::shown(ctx);
                self.persist_state();
            }
            Cmd::Theme(t) => {
                self.settings.theme = t;
                self.settings.theme_system = false;
                self.apply_look(ctx);
                self.persist_state();
            }
            Cmd::CodeTheme(t) => {
                self.settings.code_theme = t;
                self.apply_look(ctx);
                self.persist_state();
            }
            Cmd::Fullscreen => {
                ctx.send_viewport_cmd(egui::ViewportCommand::Fullscreen(!self.fullscreen))
            }
            Cmd::Zen => {
                self.settings.zen = !self.settings.zen;
                if self.settings.zen {
                    ctx.data_mut(|d| {
                        d.insert_temp(egui::Id::new("zen-hint"), std::time::Instant::now())
                    });
                }
            }
            Cmd::LineNumbers => {
                self.settings.show_gutter = !self.settings.show_gutter;
                self.persist_state();
            }
            Cmd::ColumnRuler => {
                self.settings.column_ruler = !self.settings.column_ruler;
                self.persist_state();
            }
            Cmd::ReadingOrder => {
                self.settings.bidi = !self.settings.bidi;
                verilume::text::bidi::set_enabled(self.settings.bidi);
                self.persist_state();
            }
            Cmd::Toolbar => {
                self.settings.toolbar = !self.settings.toolbar;
                self.persist_state();
            }
            Cmd::FindBar => {
                self.settings.find_bar = !self.settings.find_bar;
                // The field of the new layout takes the focus, if the search is open.
                self.search.focus_find = self.search.open;
                self.persist_state();
            }
            Cmd::CsvBar => {
                self.settings.csv_bar = !self.settings.csv_bar;
                self.persist_state();
            }
            Cmd::ColourBlind => {
                self.settings.cvd = !self.settings.cvd;
                self.apply_look(ctx);
                self.persist_state();
            }
            Cmd::Scale(s) => {
                self.settings.scale = s;
                self.apply_look(ctx);
                self.persist_state();
            }
            Cmd::Highlights => self.marks.open = true,
            Cmd::LevelBar => {
                self.settings.level_bar = !self.settings.level_bar;
                self.persist_state();
            }
            Cmd::ZoomIn => self.settings.font_size = (self.settings.font_size + 1.0).min(72.0),
            Cmd::ZoomOut => self.settings.font_size = (self.settings.font_size - 1.0).max(6.0),
            Cmd::ZoomReset => self.settings.font_size = 14.0,
            Cmd::PerfOverlay => self.settings.show_perf = !self.settings.show_perf,
            Cmd::Font => self.fonts.open = true,
            Cmd::Palette => {
                self.folder.key_focus = false;
                self.palette = Some(Palette {
                    focus: true,
                    ..Default::default()
                })
            }
            Cmd::Shortcuts => self.shortcuts_ui.open = true,
            Cmd::ExportSettings => self.export_settings(),
            Cmd::ImportSettings => self.import_settings(ctx),
            Cmd::Portable => self.portable.open = true,
            Cmd::CheckUpdates => self.check_for_updates(true),
            Cmd::About => self.show_about = true,
            Cmd::CopyDiagnostics => self.copy_diagnostics(ctx),
            Cmd::UnpackDir => self.unpack_dir_open = true,
            Cmd::MacroRecord => self.toggle_recording(),
            Cmd::MacroPlay => self.play_draft(ctx),
            Cmd::MacroPlayAll => self.play_all_tabs(ctx),
            Cmd::Text(op) => self.text_op(op),
        }
    }

    /// The active tab shows code (in colour): whitespace is shown or not apart from other text.
    pub(crate) fn code_shown(&self) -> bool {
        self.settings.syntax
            && self
                .docs
                .get(self.active)
                .is_some_and(|d| d.effective_lang().is_code())
    }

    /// Whether a toggle command is on (for menu check marks).
    pub(crate) fn is_on(&self, cmd: Cmd) -> bool {
        let d = self.docs.get(self.active);
        match cmd {
            Cmd::ReadOnly => d.is_some_and(|d| d.read_only),
            Cmd::WordWrap => d.is_some_and(|d| d.view.wrap),
            Cmd::HexView => d.is_some_and(|d| d.hex),
            Cmd::TableView => d.is_some_and(|d| d.table),
            Cmd::JsonStructure => self.json_open,
            Cmd::MarkdownSource => d.is_some_and(|d| d.md_mode == super::md_panel::MdMode::Off),
            Cmd::MarkdownPreview => {
                d.is_some_and(|d| d.md_mode == super::md_panel::MdMode::Rendered)
            }
            Cmd::MarkdownSplit => d.is_some_and(|d| d.md_mode == super::md_panel::MdMode::Split),
            Cmd::LogFields => self.fields.open,
            Cmd::Follow => d.is_some_and(|d| d.follow),
            Cmd::SplitView => d.is_some_and(|d| d.split.is_some()),
            Cmd::FileWorkspace => self.file_ws.visible,
            Cmd::CompareSideBySide => self.side_by_side,
            Cmd::Syntax => self.settings.syntax,
            Cmd::ShowWhitespace => {
                if self.code_shown() {
                    self.settings.show_ws_code
                } else {
                    self.settings.show_ws
                }
            }
            Cmd::ShowBreaks => self.settings.show_breaks,
            Cmd::AnsiColours => self.settings.ansi_colors,
            Cmd::DarkTheme => self.settings.theme.is_dark(),
            Cmd::SystemTheme => self.settings.theme_system,
            Cmd::Theme(t) => !self.settings.theme_system && self.settings.theme == t,
            Cmd::CodeTheme(t) => self.settings.code_theme == t,
            Cmd::ColourBlind => self.settings.cvd,
            Cmd::Fullscreen => self.fullscreen,
            Cmd::Zen => self.settings.zen,
            Cmd::JsonCrumb => self.settings.json_crumb,
            Cmd::Sidebar => self.folder.visible && self.folder.root.is_some(),
            Cmd::LineNumbers => self.settings.show_gutter,
            Cmd::ColumnRuler => self.settings.column_ruler,
            Cmd::ReadingOrder => self.settings.bidi,
            Cmd::Toolbar => self.settings.toolbar,
            Cmd::FindBar => self.settings.find_bar,
            Cmd::CsvBar => self.settings.csv_bar,
            Cmd::Scale(s) => self.settings.scale == s,
            Cmd::PerfOverlay => self.settings.show_perf,
            Cmd::LevelBar => self.settings.level_bar,
            Cmd::Timeline => self.timeline.open && d.is_some_and(|d| d.timeline.is_some()),
            _ => false,
        }
    }

    /// View → Wrap at and Ruler at column.
    fn wrap_menu(&mut self, ui: &mut egui::Ui) {
        let before = (self.settings.wrap_column, self.settings.ruler);
        menus::button(ui, tr("Wrap at"), |ui| {
            let s = &mut self.settings;
            if ui
                .radio(s.wrap_column.is_none(), tr("Window width"))
                .clicked()
            {
                s.wrap_column = None;
            }
            for c in [80, 120, 160] {
                if ui
                    .radio(
                        s.wrap_column == Some(c),
                        trf("Column {n}", &[("n", &c.to_string())]),
                    )
                    .clicked()
                {
                    s.wrap_column = Some(c);
                }
            }
            ui.horizontal(|ui| {
                let custom = s.wrap_column.is_some_and(|c| ![80, 120, 160].contains(&c));
                let mut col = s.wrap_column.unwrap_or(100);
                if ui.radio(custom, tr("Column")).clicked() && !custom {
                    s.wrap_column = Some(100);
                }
                if ui
                    .add(egui::DragValue::new(&mut col).range(super::WRAP_MIN..=4000))
                    .changed()
                {
                    s.wrap_column = Some(col);
                }
            });
        });
        ui.horizontal(|ui| {
            let s = &mut self.settings;
            let mut on = s.ruler.is_some();
            if ui.checkbox(&mut on, tr("Ruler at column")).changed() {
                s.ruler = on.then_some(s.ruler.unwrap_or(80));
            }
            let mut col = s.ruler.unwrap_or(80);
            if ui
                .add_enabled(on, egui::DragValue::new(&mut col).range(1..=4000))
                .changed()
            {
                s.ruler = Some(col);
            }
        });
        if (self.settings.wrap_column, self.settings.ruler) != before {
            // Choosing where to wrap means wrapping.
            if self.settings.wrap_column != before.0 {
                if let Some(d) = self.docs.get_mut(self.active) {
                    d.view.wrap = true;
                }
            }
            self.persist_state();
        }
    }

    fn is_toggle(cmd: Cmd) -> bool {
        matches!(
            cmd,
            Cmd::ReadOnly
                | Cmd::WordWrap
                | Cmd::HexView
                | Cmd::TableView
                | Cmd::JsonStructure
                | Cmd::MarkdownSource
                | Cmd::MarkdownPreview
                | Cmd::MarkdownSplit
                | Cmd::LogFields
                | Cmd::Follow
                | Cmd::SplitView
                | Cmd::FileWorkspace
                | Cmd::CompareSideBySide
                | Cmd::Syntax
                | Cmd::ShowWhitespace
                | Cmd::ShowBreaks
                | Cmd::AnsiColours
                | Cmd::DarkTheme
                | Cmd::SystemTheme
                | Cmd::ColourBlind
                | Cmd::Fullscreen
                | Cmd::Zen
                | Cmd::LineNumbers
                | Cmd::ColumnRuler
                | Cmd::ReadingOrder
                | Cmd::Toolbar
                | Cmd::FindBar
                | Cmd::CsvBar
                | Cmd::JsonCrumb
                | Cmd::Sidebar
                | Cmd::Theme(_)
                | Cmd::CodeTheme(_)
                | Cmd::Scale(_)
                | Cmd::PerfOverlay
                | Cmd::LevelBar
                | Cmd::Timeline
        )
    }

    pub(super) fn enabled(&self, ctx: &egui::Context, cmd: Cmd) -> bool {
        let d = self.docs.get(self.active);
        let side = self.sidebar_owns_keyboard(ctx);
        match cmd {
            Cmd::Undo => !side && d.is_some_and(|d| !d.undo.is_empty()),
            Cmd::CloseFolder => self.folder.root.is_some(),
            // The batch a run wrote can be put back until it is put back, whenever the person
            // notices.
            Cmd::UndoRename => !self.ren.last.is_empty(),
            Cmd::NavBack => !self.nav.back.is_empty(),
            Cmd::ReopenClosedTab => !self.closed.is_empty(),
            Cmd::NextDiff | Cmd::PrevDiff => self.diff.is_some() || self.bin_compare.is_some(),
            Cmd::CompareSaved => {
                d.is_some_and(|d| d.path.is_some() && d.is_ready() && d.is_modified())
            }
            Cmd::CompareBackup => d
                .and_then(|d| d.path.as_deref())
                .is_some_and(|p| verilume::save::backup_path_for(p).exists()),
            Cmd::ApplyPatch => d.is_some_and(|d| d.is_ready() && d.editable()),
            Cmd::RepairRecords | Cmd::VerifyFile => {
                d.is_some_and(|d| d.is_ready() && d.path.is_some() && !d.temporary)
            }
            Cmd::ExportAuditReport => self.ws_win.audit.is_some() && !self.ws_win.busy,
            Cmd::ColumnEditor => d.is_some_and(|d| d.is_ready() && d.editable() && !d.view.wrap),
            Cmd::RevealFile | Cmd::OpenTerminal | Cmd::OpenWithDefault => {
                d.is_some_and(|d| d.path.is_some())
            }
            Cmd::PasteHistory => !self.clips.items.is_empty(),
            Cmd::Registers => d.is_some_and(|d| d.is_ready()),
            Cmd::CopyMarkdown | Cmd::CopyHtml => d.is_some_and(|d| d.has_selection()),
            // The dialog wants a selection but says so with a banner; greying the row out before
            // the person knows what it does teaches less than the refusal line does.
            Cmd::HashSelection => d.is_some_and(|d| d.is_ready()),
            Cmd::Properties => d.is_some_and(|d| d.is_ready()),
            Cmd::ColumnarInfo => d.is_some_and(|d| d.columnar.is_some()),
            Cmd::Fold => self.foldable(),
            Cmd::RunCommand => d.is_some_and(|d| d.is_ready()),
            Cmd::Print => d.is_some_and(|d| d.is_ready()),
            // A copy still being unpacked stays read-only.
            Cmd::ReadOnly => d.is_none_or(|d| d.growing.is_none()),
            Cmd::FoldAll1 | Cmd::FoldAll2 => {
                self.foldable()
                    && d.is_some_and(|d| d.effective_lang() == crate::view::highlight::Lang::Json)
            }
            Cmd::Unfold | Cmd::UnfoldAll => d.is_some_and(|d| !d.view.folds.is_empty()),
            Cmd::CheckRows => d.is_some_and(|d| d.table),
            // The preview is for a file written in Markdown. Once it is on the row stays live
            // whatever the file turned out to be: a view the person cannot leave is a trap.
            Cmd::MarkdownSource | Cmd::MarkdownPreview | Cmd::MarkdownSplit => d.is_some_and(|d| {
                d.is_ready()
                    && (super::md_panel::is_markdown(d)
                        || d.md_mode != super::md_panel::MdMode::Off)
            }),
            Cmd::NavForward => !self.nav.forward.is_empty(),
            Cmd::Redo => !side && d.is_some_and(|d| !d.redo.is_empty()),
            Cmd::ClearBookmarks
            | Cmd::ExportBookmarks
            | Cmd::CopyBookmarkLines
            | Cmd::ExtractBookmarkLines => d.is_some_and(|d| !d.bookmarks.is_empty()),
            // Cutting lines wants a file that takes the cut; the mark itself is put on a read-only
            // log too, which is what the reading of one is for.
            Cmd::DeleteBookmarkLines | Cmd::DeleteUnbookmarkedLines => {
                d.is_some_and(|d| d.editable() && !d.bookmarks.is_empty())
            }
            Cmd::NoteOnLine => d.is_some_and(|d| d.is_ready()),
            Cmd::AddToCase => {
                d.is_some_and(|d| d.is_ready() && super::case_window::origin(d).is_some())
            }
            // A completion can only be written back into a file that takes edits. Whether the caret
            // actually stands in a word is found when the key is pressed, which says so when it
            // does not — a menu row that greyed out with every letter would only flicker.
            Cmd::Text(_) | Cmd::ToggleComment | Cmd::Complete | Cmd::InsertTime => {
                d.is_some_and(|d| d.editable())
            }
            // The dialog only writes, so a document that takes no edit has nothing to ask it for.
            Cmd::SortColumn | Cmd::AffixLines | Cmd::ReplacePairs => {
                d.is_some_and(|d| d.editable())
            }
            // The words to replace come from the panel and the second tab from the person; until
            // both stand there is nothing for the command to do but grey itself out.
            Cmd::ReplaceEveryTab => {
                !self.search.query.pattern.is_empty()
                    && self
                        .docs
                        .iter()
                        .filter(|d| d.editable() && d.is_ready())
                        .count()
                        >= 2
            }
            // Stopping a recording is always within reach; starting one wants a file to change, and
            // a play already in progress holds the document.
            Cmd::MacroRecord => {
                self.macro_ui.on
                    || (!self.macro_ui.playing() && d.is_some_and(|d| d.is_ready() && !d.read_only))
            }
            Cmd::MacroPlay => {
                !self.macro_ui.on && !self.macro_ui.playing() && !self.macro_ui.draft.is_empty()
            }
            // The run wants a second file to work on: one tab is what plain play already does, and
            // a tab that is read-only, opened as hex or still loading takes no play at all.
            Cmd::MacroPlayAll => {
                !self.macro_ui.on
                    && !self.macro_ui.playing()
                    && !self.macro_ui.draft.is_empty()
                    && self.docs.iter().filter(|d| d.editable()).count() > 1
            }
            // The side bar's clipboard commands follow its chosen files, not the editor.
            Cmd::Cut | Cmd::Copy if side => {
                !self.sidebar_chosen().is_empty()
                    && self.file_ops.busy.is_none()
                    && self.file_ops.trashing == 0
            }
            Cmd::Paste if side => self.file_ops.clip.is_some() && self.file_ops.trashing == 0,
            _ => true,
        }
    }

    /// Where a keyboard paste or new folder goes: the chosen folder, the folder holding one chosen
    /// file, the shared parent of a multi-file choice, or the open root folder otherwise.
    fn sidebar_dir(&self) -> Option<std::path::PathBuf> {
        let root = self.folder.root.clone()?;
        let chosen: Vec<&std::path::PathBuf> = self
            .folder
            .selected
            .iter()
            .filter(|p| !super::same_path(p.as_path(), root.as_path()))
            .collect();
        if chosen.is_empty() {
            return Some(root);
        }
        if chosen.len() == 1 {
            let p = chosen[0];
            return if p.is_dir() {
                Some(p.clone())
            } else {
                Some(p.parent().map_or(root, |par| par.to_path_buf()))
            };
        }
        let mut parents = chosen.iter().filter_map(|p| p.parent());
        let first = parents.next();
        if let Some(par) = first {
            if chosen
                .iter()
                .filter_map(|p| p.parent())
                .all(|q| super::same_path(q, par))
            {
                return Some(par.to_path_buf());
            }
        }
        Some(root)
    }

    /// Keys that act on the side bar's selection while the side bar has focus (no text field).
    fn sidebar_shortcuts(&mut self, ctx: &egui::Context) {
        self.sidebar_tree_keys(ctx);
        let Some(act) = super::side_keys::pressed(ctx, &mut self.clip_keys) else {
            return;
        };
        let busy = self.file_ops.busy.is_some() || self.file_ops.trashing > 0;
        let trashing = self.file_ops.trashing > 0;
        let chosen = self.sidebar_chosen();
        use super::side_keys::SideAct;
        match act {
            SideAct::Open => {
                if let [p] = chosen.as_slice() {
                    if p.is_dir() {
                        let open = !self.folder.expanded.contains(p);
                        self.set_folder_open(p.clone(), open);
                    } else {
                        self.open_path(p.clone());
                    }
                }
            }
            SideAct::Cut => {
                if !busy && !chosen.is_empty() {
                    self.set_clip(chosen, true);
                }
            }
            SideAct::Copy => {
                if !busy && !chosen.is_empty() {
                    self.set_clip(chosen, false);
                }
            }
            SideAct::Paste => {
                if !trashing {
                    if let Some(dir) = self.sidebar_dir() {
                        self.paste_files(dir);
                    }
                }
            }
            SideAct::MoveHere => {
                if !trashing {
                    if let Some(dir) = self.sidebar_dir() {
                        self.move_clip_here(dir);
                    }
                }
            }
            SideAct::Duplicate => {
                if !trashing && !chosen.is_empty() {
                    self.duplicate(chosen);
                }
            }
            SideAct::Trash => {
                if !chosen.is_empty() {
                    self.ask_trash(chosen);
                }
            }
            SideAct::Rename => {
                if chosen.len() > 1 {
                    self.open_rename_all(chosen);
                } else if let [p] = chosen.as_slice() {
                    self.ask_name(super::file_ops::NameKind::Rename, p.clone());
                }
            }
            SideAct::Move => {
                if !busy && !chosen.is_empty() {
                    self.move_dialog(chosen);
                }
            }
            SideAct::NewFolder => {
                if let Some(dir) = self.sidebar_dir() {
                    self.ask_name(super::file_ops::NameKind::NewFolder, dir);
                }
            }
            SideAct::NewFolderWith => {
                if !busy && !chosen.is_empty() {
                    self.ask_new_folder_with(chosen);
                }
            }
            SideAct::GetInfo => {
                if let [p] = chosen.as_slice() {
                    self.ask_info(p.clone());
                }
            }
            SideAct::SelectAll => self.folder.select_all(),
        }
    }

    /// Plain arrows, Home/End and PageUp/PageDown move through the side bar's rows while it has
    /// focus; Shift extends the choice from the anchor. Any other modifier belongs to the editor
    /// or the global commands, so those keys are left untouched.
    fn sidebar_tree_keys(&mut self, ctx: &egui::Context) {
        let held = ctx.input(|i| i.modifiers);
        if held.alt || held.ctrl || held.command || held.mac_cmd {
            return;
        }
        let shift = held.shift;
        let mods = if shift {
            Modifiers::SHIFT
        } else {
            Modifiers::NONE
        };
        for key in [
            Key::ArrowDown,
            Key::ArrowUp,
            Key::ArrowLeft,
            Key::ArrowRight,
            Key::Home,
            Key::End,
            Key::PageDown,
            Key::PageUp,
        ] {
            if ctx.input_mut(|i| i.consume_key(mods, key)) {
                self.folder_nav(key, shift);
                return;
            }
        }
    }

    /// Keyboard shortcuts of all commands (when no dialog is open).
    pub(super) fn shortcuts(&mut self, ctx: &egui::Context) {
        self.clip_keys.begin_frame(ctx);
        // The side bar comes first: its keys act on the files chosen there, and a text field that
        // holds the keyboard keeps every key for itself.
        let text_focused = text_field_focused(ctx);
        let sidebar_keys = self.sidebar_owns_keyboard(ctx) && !ctx.any_popup_open();
        if sidebar_keys {
            self.sidebar_shortcuts(ctx);
        }
        // The workspace's panes answer their own keys; the document behind them keeps still.
        let ws_keys = !sidebar_keys && self.workspace_owns_keyboard(ctx);
        for (cmd, k) in self.keymap.bound() {
            // The side bar's keys belong to its files, not to the document behind it.
            if sidebar_keys && cmd.document_key() {
                continue;
            }
            if ws_keys && (cmd.document_key() || cmd == Cmd::SelectAll) {
                continue;
            }
            // Alt+arrows move by words in a text field.
            if matches!(cmd, Cmd::NavBack | Cmd::NavForward) && text_focused {
                continue;
            }
            // Shift+Alt+arrows grow a column block (egui would match them to Alt+arrows).
            if matches!(
                cmd,
                Cmd::NavBack | Cmd::NavForward | Cmd::MoveLineUp | Cmd::MoveLineDown
            ) && ctx.input(|i| i.modifiers.shift)
            {
                continue;
            }
            // egui matches a shortcut with Shift held too: Ctrl+K must leave Ctrl+Shift+K to
            // the text view's Delete line (the keys the text view handles itself).
            if !k.modifiers.shift
                && ctx.input(|i| i.modifiers.shift)
                && Cmd::ALL.iter().filter(|c| c.fixed_key()).any(|c| {
                    c.default_key()
                        .is_some_and(|f| f.logical_key == k.logical_key && f.modifiers.shift)
                })
            {
                continue;
            }
            let hit = self
                .clip_keys
                .take_shortcut(ctx, k.logical_key, k.modifiers, || {
                    ctx.input_mut(|i| {
                        let mut also = i.consume_shortcut(&k);
                        // A key the command answers beyond its keymap chord, which is how Ctrl+=
                        // still sizes the text after a borrowed map moves Zoom in to IDEA's key.
                        if !also {
                            if let Some(a) = cmd.also_key().filter(|a| *a != k) {
                                also = i.consume_shortcut(&a);
                            }
                        }
                        also || (cmd == Cmd::ZoomIn
                            && k == Cmd::ZoomIn.default_key().unwrap()
                            && i.consume_shortcut(&KeyboardShortcut::new(CTRL, Key::Plus)))
                    })
                });
            if hit {
                self.run(ctx, cmd);
            }
        }
        self.macro_shortcuts(ctx);
    }

    /// A menu entry for `cmd` with its shortcut; returns the command when clicked.
    fn item(&self, ui: &mut egui::Ui, cmd: Cmd) -> Option<Cmd> {
        let label = tr(cmd.label());
        let enabled = self.enabled(ui.ctx(), cmd);
        let clicked = if VerilumeApp::is_toggle(cmd) {
            let mut on = self.is_on(cmd);
            let text = match self.keymap.get(cmd) {
                Some(k) => format!("{label}\t{}", key_text(k)),
                None => label.to_string(),
            };
            ui.add_enabled(enabled, egui::Checkbox::new(&mut on, text))
                .clicked()
        } else {
            let mut b = egui::Button::new(label);
            if let Some(k) = self.keymap.get(cmd) {
                b = b.shortcut_text(key_text(k));
            }
            ui.add_enabled(enabled, b).clicked()
        };
        clicked.then_some(cmd)
    }

    pub(super) fn menu_bar(&mut self, ui: &mut egui::Ui) {
        /// The height a menu hanging off the bar can have: from the bottom of the bar to the
        /// bottom of the window, less the frame drawn around a menu. egui does not cut a menu
        /// longer than this: it pulls it up to the top of the window, so the first rows land on
        /// the bar and the last rows fall past the bottom. Measured before the cap, in a 560 px
        /// window whose bar ended at 20, the File menu ran from y 7 to y 1165. Capped to this
        /// room, the body keeps its place and the rows past it are one wheel away.
        fn menu_room(ctx: &egui::Context, bar: Option<egui::Rect>) -> f32 {
            let under = bar
                .filter(|r| r.is_positive())
                .map_or(ctx.content_rect().top(), |r| r.bottom());
            (ctx.content_rect().bottom() - under - 24.0).max(160.0)
        }

        /// A top-level menu whose rows scroll at the room the window has left for them. The rows
        /// past that room are one wheel away instead of behind the bar or off the screen.
        ///
        /// The scroll area is left out of the frame the menu is measured in, which is the frame it
        /// opens in: an area keeps the height its content asked for, and a scroll area asks for the
        /// height the area already had, so a menu born in the 400 px an unnamed area is given
        /// would stay 400 px however much room the window has. Measured without one the rows ask
        /// for their own height, and the scroll only governs the frames that are drawn.
        fn top_menu(ui: &mut egui::Ui, room: f32, title: &str, add: impl FnOnce(&mut egui::Ui)) {
            ui.menu_button(title, |ui| {
                crate::menus::compact(ui);
                // The child of a scroll area keeps the menu's own layout, so the rows are as wide
                // as the widest of them, which is what a menu looks like without one.
                if ui.is_sizing_pass() {
                    add(ui);
                } else {
                    egui::ScrollArea::vertical()
                        .id_salt("rows")
                        .max_height(room)
                        .show(ui, add);
                }
            });
        }

        /// A row of a menu that opens a group of its own, recorded by its English key so the suite
        /// can open it by name. The rows are the ones this frame drew, wherever they landed. The
        /// group scrolls on its own, because a group is where the lists that have no fixed length
        /// live (recent files, saved patterns) and a group whose tail cannot be reached is a group
        /// whose last entries do not exist.
        fn group(
            groups: &RefCell<Vec<text_menu::Entry>>,
            ui: &mut egui::Ui,
            title: &'static str,
            add: impl FnOnce(&mut egui::Ui),
        ) {
            let enabled = ui.is_enabled();
            let r = menus::button(ui, tr(title), add).response;
            groups.borrow_mut().push(text_menu::Entry {
                label: title,
                rect: r.rect,
                enabled,
            });
        }

        // Which room the bar leaves is only known once its rows are laid out, so a menu is
        // capped to the frame before. Nothing opens on the frame a bar is first drawn.
        let bar_rect = egui::Id::new("menu-bar-rect");
        let room = menu_room(ui.ctx(), ui.ctx().data(|d| d.get_temp(bar_rect)));
        let mut run = None;
        // Kept out of `self` while the bar draws so its rows can still reach the app, and shared
        // rather than borrowed so a group nested in one can record itself too.
        let groups = RefCell::new(std::mem::take(&mut self.menu_groups));
        egui::MenuBar::new().ui(ui, |ui| {
            top_menu(ui, room, tr("File"), |ui| {
                for c in [Cmd::New, Cmd::Open] {
                    run = run.or(self.item(ui, c));
                }
                // Everything that opens something which is not a plain file on disk.
                group(&groups, ui, "Open in another way", |ui| {
                    for c in [Cmd::OpenHex, Cmd::OpenFolder, Cmd::OpenRemote, Cmd::OpenLogSource] {
                        run = run.or(self.item(ui, c));
                    }
                });
                for c in [Cmd::CloseFolder, Cmd::Save, Cmd::SaveAs] {
                    run = run.or(self.item(ui, c));
                }
                group(&groups, ui, "Save options", |ui| {
                    ui.checkbox(
                        &mut self.settings.backup_on_save,
                        tr("Keep backup (.bak) on save"),
                    );
                    // The number Replace All, the pair list and Delete lines measure against, kept
                    // with the other choices about how a write happens. It takes effect on the next
                    // run; a tab already walking the file ends under the number it started with.
                    ui.horizontal(|ui| {
                        ui.label(tr("Replacements kept undoable"));
                        let mut n = self.settings.undo_threshold as u64;
                        if ui
                            .add(
                                egui::DragValue::new(&mut n)
                                    .range(super::ops::UNDO_LIMIT_MIN as u64
                                        ..=super::ops::UNDO_LIMIT_MAX as u64)
                                    .speed(1_000),
                            )
                            .on_hover_text(tr("Up to this many replacements, Replace All and Delete lines change the document in memory, and one Ctrl+Z brings it back. Past it the write goes to a new file on disk, which undo cannot reach. Lower it to keep the undo stack small on a machine that is short of memory; raise it to keep a big correction undoable."))
                            .changed()
                        {
                            self.settings.undo_threshold = n as usize;
                            self.persist_state();
                        }
                    });
                    if ui.checkbox(&mut self.recovery.enabled, tr("Keep a recovery journal of unsaved edits")).on_hover_text(tr("After a crash or a power cut, the next start offers to put the edits back")).changed() {
                        self.persist_state();
                    }
                    if ui.checkbox(&mut self.settings.index_cache, tr("Remember line counts of big files")).on_hover_text(tr("Opens such a file with its line numbers at once instead of counting them again. The counts are kept in the settings folder and hold none of the text.")).changed() {
                        let on = self.settings.index_cache;
                        super::extras::use_index_cache(self, on);
                    }
                    if let Some(d) = self.docs.get_mut(self.active) {
                        group(&groups, ui, "Line endings on save", |ui| {
                            ui.radio_value(&mut d.eol_on_save, None, tr("Keep as is"));
                            ui.radio_value(&mut d.eol_on_save, Some(LineEnding::Lf), tr("Convert to LF"));
                            ui.radio_value(&mut d.eol_on_save, Some(LineEnding::CrLf), tr("Convert to CRLF"));
                            ui.radio_value(&mut d.eol_on_save, Some(LineEnding::Cr), tr("Convert to CR"));
                            if super::status_bar::lone_cr_applies(d) {
                                ui.separator();
                                let can = matches!(d.eol_on_save, Some(LineEnding::Lf | LineEnding::CrLf));
                                ui.add_enabled(can, egui::Checkbox::new(&mut d.eol_lone_cr, tr("Lone CR characters become line breaks too"))).on_hover_text(tr("Otherwise a CR not followed by LF (shown as ←) stays as it is"));
                            }
                        });
                    }
                });
                group(&groups, ui, "Save with encoding", |ui| {
                    for (enc, bom, label) in [
                        (Encoding::Utf8, false, "UTF-8"),
                        (Encoding::Utf8, true, "UTF-8 with BOM"),
                        (Encoding::Utf16Le, true, "UTF-16 LE"),
                        (Encoding::Utf16Be, true, "UTF-16 BE"),
                    ] {
                        if ui.button(tr(label)).clicked() {
                            self.save_with(true, Some((enc, bom)));
                            ui.close();
                        }
                    }
                    // The legacy pages a file can also be reopened as, in the same order, so that
                    // reading a Shift-JIS log and writing it back are two buttons apart. Names are
                    // proper nouns and are not translated.
                    ui.separator();
                    for enc in Encoding::ALL.iter().copied().filter(|e| !e.is_unicode()) {
                        if ui.button(enc.name()).clicked() {
                            self.save_with(true, Some((enc, false)));
                            ui.close();
                        }
                    }
                });
                group(&groups, ui, "Reopen with encoding", |ui| {
                    let forced = self.docs.get(self.active).and_then(|d| d.forced_enc);
                    let auto = ui.add_enabled(forced.is_some(), egui::Button::new(tr("Auto-detect (forget)")));
                    if auto.on_hover_text(tr("Detect the encoding again and stop remembering the one chosen for this file")).clicked() {
                        self.reopen_with(None);
                    }
                    ui.separator();
                    for enc in Encoding::ALL {
                        if ui.radio(forced == Some(enc), enc.name()).clicked() {
                            self.reopen_with(Some(enc));
                        }
                    }
                });
                group(&groups, ui, "Sessions", |ui| self.sessions_menu(ui));
                run = run.or(self.item(ui, Cmd::Case));
                let recent = self.recent.clone();
                ui.add_enabled_ui(!recent.is_empty(), |ui| {
                    group(&groups, ui, "Open recent", |ui| {
                        for p in recent {
                            if ui.button(file::display_path(&p)).clicked() {
                                self.open_path(p);
                            }
                        }
                        ui.separator();
                        if ui.button(tr("Clear list")).clicked() {
                            self.recent.clear();
                            self.persist_state();
                        }
                    });
                });
                ui.separator();
                group(&groups, ui, "Export", |ui| {
                    for c in [
                        Cmd::Print,
                        Cmd::ExportLines,
                        Cmd::SaveSelection,
                        Cmd::ShareSafely,
                        Cmd::SplitFile,
                    ] {
                        run = run.or(self.item(ui, c));
                    }
                    let table = self.docs.get(self.active).is_some_and(|d| d.table && d.is_ready() && d.table_state.dialect.is_some());
                    ui.add_enabled_ui(table, |ui| {
                        group(&groups, ui, "Export table as", |ui| {
                            for format in verilume::table_export::Format::ALL {
                                if ui.button(format!("{}…", tr(format.name()))).clicked() {
                                    ui.close();
                                    self.export_table(None, format);
                                }
                            }
                        });
                    });
                });
                group(&groups, ui, "Comparison", |ui| {
                    for c in [
                        Cmd::Compare,
                        Cmd::CompareTexts,
                        Cmd::CompareBytes,
                        Cmd::CompareFolders,
                        Cmd::CompareSaved,
                        Cmd::CompareBackup,
                        Cmd::CompareJson,
                    ] {
                        run = run.or(self.item(ui, c));
                    }
                    // The other open files, to compare with in one click.
                    let others: Vec<(String, std::path::PathBuf)> = self
                        .docs
                        .iter()
                        .enumerate()
                        .filter(|(i, d)| *i != self.active && d.is_ready() && !d.temporary)
                        .filter_map(|(_, d)| Some((d.title.clone(), d.path.clone()?)))
                        .collect();
                    let can = self.docs.get(self.active).is_some_and(|d| d.is_ready());
                    ui.add_enabled_ui(can && !others.is_empty(), |ui| {
                        group(&groups, ui, "Compare with tab", |ui| {
                            for (title, path) in others {
                                if ui.button(title).clicked() {
                                    self.start_diff(path);
                                    ui.close();
                                }
                            }
                        });
                    });
                });
                group(&groups, ui, "Audit & Repair", |ui| {
                    for c in [
                        Cmd::RepairRecords,
                        Cmd::RepairWorkshop,
                        Cmd::VerifyFile,
                        Cmd::ApplyPatch,
                        Cmd::ReconcileCampaign,
                        Cmd::LedgerBrowser,
                        Cmd::PatchProposals,
                        Cmd::ExportAuditReport,
                        Cmd::FindDuplicates,
                        Cmd::WorkspaceOpen,
                        Cmd::WorkspaceRefresh,
                        Cmd::WorkspaceDiff,
                    ] {
                        run = run.or(self.item(ui, c));
                    }
                });
                group(&groups, ui, "Convert data", |ui| {
                    for c in [
                        Cmd::MergeLogs,
                        Cmd::JoinTables,
                        Cmd::ArrayToLines,
                        Cmd::LinesToArray,
                        Cmd::LogfmtTable,
                        Cmd::LogFormats,
                        Cmd::SqlDump,
                        Cmd::SqliteBrowse,
                    ] {
                        run = run.or(self.item(ui, c));
                    }
                });
                group(&groups, ui, "File in the system", |ui| {
                    for c in [
                        Cmd::RevealFile,
                        Cmd::OpenTerminal,
                        Cmd::OpenWithDefault,
                        Cmd::RenameAll,
                        Cmd::UndoRename,
                    ] {
                        run = run.or(self.item(ui, c));
                    }
                });
                for c in [Cmd::Properties, Cmd::ColumnarInfo] {
                    run = run.or(self.item(ui, c));
                }
                ui.separator();
                for c in [
                    Cmd::CloseTab,
                    Cmd::CloseOthers,
                    Cmd::ReopenClosedTab,
                    Cmd::PinTab,
                    Cmd::Exit,
                ] {
                    run = run.or(self.item(ui, c));
                }
            });
            top_menu(ui, room, tr("Edit"), |ui| {
                for c in [Cmd::Undo, Cmd::Redo] {
                    run = run.or(self.item(ui, c));
                }
                ui.separator();
                for c in [Cmd::Cut, Cmd::Copy, Cmd::Paste] {
                    run = run.or(self.item(ui, c));
                }
                ui.separator();
                for c in [
                    Cmd::SelectAll,
                    Cmd::DuplicateLine,
                    Cmd::MoveLineUp,
                    Cmd::MoveLineDown,
                    Cmd::InsertLineAbove,
                    Cmd::InsertLineBelow,
                    Cmd::DeleteLine,
                    Cmd::ToggleComment,
                    Cmd::Complete,
                    Cmd::InsertTime,
                    Cmd::HashSelection,
                    Cmd::CopyFileLine,
                ] {
                    run = run.or(self.item(ui, c));
                }
                group(&groups, ui, "Multiple cursors", |ui| {
                    for c in Cmd::CURSORS {
                        run = run.or(self.item(ui, c));
                    }
                });
                group(&groups, ui, "Copy as", |ui| {
                    for c in [Cmd::CopyMarkdown, Cmd::CopyHtml] {
                        run = run.or(self.item(ui, c));
                    }
                });
                run = run.or(self.item(ui, Cmd::RunCommand));
                group(&groups, ui, "Macros", |ui| self.macros_menu(ui));
                self.tools_menu(ui);
                self.text_menu(ui);
                run = run.or(self.item(ui, Cmd::ColumnEditor));
                run = run.or(self.item(ui, Cmd::PasteHistory));
                run = run.or(self.item(ui, Cmd::Registers));
                ui.separator();
                for c in Cmd::BOOKMARKS {
                    run = run.or(self.item(ui, c));
                }
                ui.separator();
                run = run.or(self.item(ui, Cmd::ReadOnly));
            });
            top_menu(ui, room, tr("Search"), |ui| {
                for c in [Cmd::Find, Cmd::Replace, Cmd::FindNext, Cmd::FindPrev, Cmd::FindAll, Cmd::Filter, Cmd::FilterWithin, Cmd::NextResult, Cmd::PrevResult, Cmd::FindInFiles, Cmd::FindOpenTabs, Cmd::ReplaceInFiles, Cmd::ReplacePairs, Cmd::ReplaceEveryTab, Cmd::NextLevel, Cmd::PrevLevel, Cmd::FollowId, Cmd::IdPatterns] {
                    run = run.or(self.item(ui, c));
                }
                ui.separator();
                for c in [Cmd::NextDiff, Cmd::PrevDiff, Cmd::OnlyIn, Cmd::NavBack, Cmd::NavForward, Cmd::GotoFile, Cmd::GotoSymbol, Cmd::GotoLine, Cmd::GotoOffset, Cmd::GotoTime, Cmd::TimeAllTabs, Cmd::MatchBracket, Cmd::Timeline, Cmd::TimeGaps, Cmd::Patterns, Cmd::CompareLogs, Cmd::Traces, Cmd::LogReport, Cmd::CheckJson] {
                    run = run.or(self.item(ui, c));
                }
            });
            top_menu(ui, room, tr("View"), |ui| {
                run = run.or(self.item(ui, Cmd::Sidebar));
                ui.separator();
                run = run.or(self.item(ui, Cmd::WordWrap));
                self.wrap_menu(ui);
                group(&groups, ui, "Marks", |ui| {
                    for c in [Cmd::ShowWhitespace, Cmd::ShowBreaks, Cmd::ReadingOrder] {
                        run = run.or(self.item(ui, c));
                    }
                    run = run.or(self.item(ui, Cmd::Highlights));
                });
                group(&groups, ui, "View mode", |ui| {
                    for c in [
                        Cmd::HexView,
                        Cmd::TableView,
                        Cmd::CheckRows,
                        Cmd::JsonStructure,
                        Cmd::MarkdownSource,
                        Cmd::MarkdownPreview,
                        Cmd::MarkdownSplit,
                        Cmd::JsonFields,
                        Cmd::JsonFindings,
                        Cmd::LogFields,
                        Cmd::JsonlTable,
                    ] {
                        run = run.or(self.item(ui, c));
                    }
                    group(&groups, ui, "Folding", |ui| {
                        for c in Cmd::FOLDING {
                            run = run.or(self.item(ui, c));
                        }
                    });
                });
                group(&groups, ui, "Window", |ui| {
                    for c in [Cmd::SplitView, Cmd::CompareSideBySide, Cmd::FileWorkspace] {
                        run = run.or(self.item(ui, c));
                    }
                    self.link_menu(ui);
                    ui.separator();
                    for c in [Cmd::Fullscreen, Cmd::Zen] {
                        run = run.or(self.item(ui, c));
                    }
                });
                group(&groups, ui, "Follow file", |ui| {
                    run = run.or(self.item(ui, Cmd::Follow));
                    run = run.or(self.item(ui, Cmd::Alerts));
                });
                group(&groups, ui, "Toolbars", |ui| {
                    for c in [
                        Cmd::Toolbar,
                        Cmd::FindBar,
                        Cmd::CsvBar,
                        Cmd::LevelBar,
                        Cmd::JsonCrumb,
                    ] {
                        run = run.or(self.item(ui, c));
                    }
                });
                group(&groups, ui, "Text size", |ui| {
                    for c in [Cmd::ZoomIn, Cmd::ZoomOut, Cmd::ZoomReset] {
                        run = run.or(self.item(ui, c));
                    }
                });
                group(&groups, ui, "Appearance", |ui| {
                    for c in [Cmd::Syntax, Cmd::AnsiColours] {
                        run = run.or(self.item(ui, c));
                    }
                    let mut lang_changed = false;
                    if let Some(d) = self.docs.get_mut(self.active) {
                        let auto = d.auto_lang();
                        group(&groups, ui, "Highlight as", |ui| {
                            if ui.radio(d.lang.is_none(), trf("Auto ({lang})", &[("lang", auto.name())])).clicked() {
                                d.lang = None;
                                lang_changed = true;
                            }
                            for l in crate::view::highlight::Lang::ALL {
                                // Data and log formats, then programming languages.
                                if l == crate::view::highlight::Lang::C {
                                    ui.separator();
                                }
                                if ui.radio(d.lang == Some(l), l.name()).clicked() {
                                    d.lang = Some(l);
                                    lang_changed = true;
                                }
                            }
                        });
                    }
                    if lang_changed {
                        self.persist_state();
                    }
                    group(&groups, ui, "Theme", |ui| {
                        if ui.radio(self.settings.theme_system, tr(Cmd::SystemTheme.label())).clicked() {
                            run = Some(Cmd::SystemTheme);
                        }
                        for t in super::theme::Theme::ALL {
                            if ui.radio(!self.settings.theme_system && self.settings.theme == t, tr(t.label())).clicked() {
                                run = Some(Cmd::Theme(t));
                            }
                        }
                        ui.separator();
                        run = run.or(self.item(ui, Cmd::DarkTheme));
                        run = run.or(self.item(ui, Cmd::ColourBlind));
                        ui.separator();
                        group(&groups, ui, "Code colours", |ui| {
                            for t in super::theme::CodeTheme::ALL {
                                if ui.radio(self.settings.code_theme == t, tr(t.label())).clicked() {
                                    run = Some(Cmd::CodeTheme(t));
                                }
                            }
                        });
                    });
                    group(&groups, ui, "Interface scale", |ui| {
                        for s in super::theme::SCALES {
                            if ui.radio(self.settings.scale == s, format!("{s} %")).on_hover_text(tr("Menus and dialogs; the text has its own size (Ctrl+wheel)")).clicked() {
                                run = Some(Cmd::Scale(s));
                            }
                        }
                    });
                    self.language_menu(ui);
                    run = run.or(self.item(ui, Cmd::Font));
                });
                ui.separator();
                for c in [Cmd::LineNumbers, Cmd::ColumnRuler] {
                    run = run.or(self.item(ui, c));
                }
            });
            top_menu(ui, room, tr("AI"), |ui| {
                for c in [Cmd::AskAi, Cmd::AiExplain, Cmd::AiReport] {
                    run = run.or(self.item(ui, c));
                }
                ui.separator();
                run = run.or(self.item(ui, Cmd::AiSettings));
            });
            top_menu(ui, room, tr("Help"), |ui| {
                for c in [Cmd::Palette, Cmd::Shortcuts] {
                    run = run.or(self.item(ui, c));
                }
                ui.separator();
                for c in [Cmd::ExportSettings, Cmd::ImportSettings, Cmd::Portable, Cmd::UnpackDir] {
                    run = run.or(self.item(ui, c));
                }
                ui.separator();
                run = run.or(self.item(ui, Cmd::CheckUpdates));
                if ui.checkbox(&mut self.update.auto, tr("Check for updates automatically")).changed() {
                    self.update.asked = true;
                    self.persist_state();
                }
                ui.menu_button(tr("Update channel"), |ui| {
                    use verilume::update::Channel;
                    for (channel, label) in [
                        (Channel::Stable, tr("Stable")),
                        (Channel::Candidate, tr("Candidate")),
                    ] {
                        if ui.radio(self.update.channel == channel, label).clicked()
                            && self.update.channel != channel
                        {
                            self.update.channel = channel;
                            self.persist_state();
                        }
                    }
                });
                ui.separator();
                // The frame-rate and frame-time overlay: a thing to turn on when something is slow.
                run = run.or(self.item(ui, Cmd::PerfOverlay));
                run = run.or(self.item(ui, Cmd::CopyDiagnostics));
                run = run.or(self.item(ui, Cmd::About));
            });
            // The Markdown views sit on the right of the bar itself, so they are there on a
            // window whose toolbar is put away; the toolbar keeps its own when it is shown.
            if !self.settings.toolbar && self.md_modes_shown() {
                let need = super::toolbar::md_modes_width(ui);
                if ui.available_width() >= need {
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        ui.allocate_ui_with_layout(
                            egui::vec2(need, ui.available_height()),
                            egui::Layout::left_to_right(egui::Align::Center),
                            |ui| self.md_modes(ui, &mut run),
                        );
                    });
                } else {
                    self.md_modes_compact(ui, &mut run);
                }
            }
        });
        self.menu_groups = groups.into_inner();
        ui.ctx()
            .data_mut(|d| d.insert_temp(bar_rect, ui.min_rect()));
        if let Some(c) = run {
            let ctx = ui.ctx().clone();
            self.run(&ctx, c);
        }
    }

    /// The command palette: type to find any command, Enter runs it.
    pub(super) fn palette_window(&mut self, ctx: &egui::Context) {
        let Some(p) = &mut self.palette else { return };
        let found: Vec<Cmd> = Cmd::all()
            .filter(|&c| palette_matches(&p.query, c))
            .collect();
        p.selected = p.selected.min(found.len().saturating_sub(1));
        let (up, down, enter, esc) = ctx.input_mut(|i| {
            (
                i.consume_key(Modifiers::NONE, Key::ArrowUp),
                i.consume_key(Modifiers::NONE, Key::ArrowDown),
                i.consume_key(Modifiers::NONE, Key::Enter),
                i.consume_key(Modifiers::NONE, Key::Escape),
            )
        });
        if up {
            p.selected = p.selected.saturating_sub(1);
        }
        if down && p.selected + 1 < found.len() {
            p.selected += 1;
        }
        let mut chosen = enter.then(|| found.get(p.selected).copied()).flatten();
        let keymap = &self.keymap;
        let enabled: Vec<bool> = found.iter().map(|&c| self.enabled(ctx, c)).collect();
        let p = self.palette.as_mut().unwrap();
        let close = esc;
        egui::Window::new("palette")
            .title_bar(false)
            .anchor(egui::Align2::CENTER_TOP, egui::vec2(0.0, 60.0))
            .fixed_size(egui::vec2(520.0, 0.0))
            .show(ctx, |ui| {
                let r = ui.add(
                    egui::TextEdit::singleline(&mut p.query)
                        .hint_text(tr("Type a command"))
                        .desired_width(f32::INFINITY),
                );
                if p.focus {
                    r.request_focus();
                    p.focus = false;
                }
                if r.changed() {
                    p.selected = 0;
                }
                ui.separator();
                egui::ScrollArea::vertical()
                    .max_height(360.0)
                    .show(ui, |ui| {
                        for (i, &c) in found.iter().enumerate() {
                            let text = format!("{}: {}", tr(c.group()), tr(c.label()));
                            let mut b = egui::Button::new(text)
                                .selected(i == p.selected)
                                .frame(i == p.selected);
                            if let Some(k) = keymap.get(c) {
                                b = b.shortcut_text(key_text(k));
                            }
                            let r = ui.add_enabled(
                                enabled[i],
                                b.min_size(egui::vec2(ui.available_width(), 0.0)),
                            );
                            if i == p.selected {
                                r.scroll_to_me(None);
                            }
                            if r.clicked() {
                                chosen = Some(c);
                            }
                        }
                        if found.is_empty() {
                            ui.weak(tr("No command matches."));
                        }
                    });
            });
        if let Some(c) = chosen.filter(|&c| self.enabled(ctx, c)) {
            self.palette = None;
            self.run(ctx, c);
        } else if close {
            self.palette = None;
        }
    }

    /// Help → Keyboard shortcuts: every command with its key; click one to change it.
    pub(super) fn shortcuts_window(&mut self, ctx: &egui::Context) {
        if !self.shortcuts_ui.open {
            return;
        }
        // A key pressed while capturing becomes the new binding.
        if let Some(cmd) = self.shortcuts_ui.capturing {
            if let Some((k, m)) = pressed_key(ctx, &mut self.clip_keys) {
                if k == Key::Escape && m.is_none() {
                    self.shortcuts_ui.capturing = None;
                } else {
                    let new = KeyboardShortcut::new(capture_modifiers(m), k);
                    match self.keymap.owner(new).filter(|&o| o != cmd) {
                        Some(o) if o.fixed_key() => {
                            self.shortcuts_ui.conflict = Some(trf(
                                "{key} is used by “{cmd}”, which cannot be changed.",
                                &[("key", &key_text(new)), ("cmd", tr(o.label()))],
                            ));
                        }
                        other => {
                            if let Some(o) = other {
                                self.keymap.changed.insert(o, None);
                                self.shortcuts_ui.conflict = Some(trf(
                                    "{key} was moved from “{cmd}”.",
                                    &[("key", &key_text(new)), ("cmd", tr(o.label()))],
                                ));
                            } else {
                                self.shortcuts_ui.conflict = None;
                            }
                            self.keymap.changed.insert(cmd, Some(new));
                            self.keymap.drop_macro_key(new);
                            self.shortcuts_ui.capturing = None;
                            self.persist_state();
                        }
                    }
                }
            }
        }
        let mut open = true;
        let mut reset_all = false;
        // The keymap a person can switch to, read off the bindings rather than stored: a binding
        // changed by hand is shown as custom, because the borrowed set it came from is no longer
        // true.
        let shown = super::keymaps::matching(&self.keymap)
            .map(|p| p.id)
            .unwrap_or("custom");
        let mut picked = shown.to_string();
        // A once-a-second look at the folder, so a file dropped in from a terminal appears without
        // the window reading the disk on every frame it draws.
        let now = ctx.input(|i| i.time);
        if now - self.shortcuts_ui.keymap_files_at > 1.0 {
            self.shortcuts_ui.keymap_files = super::keymap_file::labels();
            self.shortcuts_ui.keymap_files_at = now;
        }
        let mut import = false;
        let mut export = false;
        egui::Window::new(tr("Keyboard shortcuts")).open(&mut open).default_size([560.0, 520.0]).show(ctx, |ui| {
            ui.horizontal(|ui| {
                ui.add(
                    egui::TextEdit::singleline(&mut self.shortcuts_ui.filter)
                        .hint_text(tr("Filter"))
                        .desired_width(160.0),
                );
                ui.label(tr("Keymap"));
                egui::ComboBox::from_id_salt("keymap")
                    .selected_text(if shown == "custom" {
                        tr("Custom")
                    } else {
                        super::keymaps::profile(&picked).name
                    })
                    .show_ui(ui, |ui| {
                        for p in super::keymaps::PROFILES {
                            ui.selectable_value(&mut picked, p.id.to_string(), p.name);
                        }
                        if !self.shortcuts_ui.keymap_files.is_empty() {
                            ui.separator();
                        }
                        for (path, name) in self.shortcuts_ui.keymap_files.iter() {
                            ui.selectable_value(&mut picked, path.clone(), name);
                        }
                    });
                if ui
                    .button(tr("Import…"))
                    .on_hover_text(tr(
                        "Use a keymap file, and keep it in Verilume's keymaps folder",
                    ))
                    .clicked()
                {
                    import = true;
                }
                if ui
                    .button(tr("Export…"))
                    .on_hover_text(tr(
                        "Write the keys this editor answers right now as a file",
                    ))
                    .clicked()
                {
                    export = true;
                }
                if ui.button(tr("Reset all")).clicked() {
                    reset_all = true;
                }
            });
            ui.weak(tr("Click a shortcut, then press the new keys (Esc cancels). Editing keys of the text are fixed."));
            if let Some(c) = &self.shortcuts_ui.conflict {
                ui.colored_label(super::theme::warn_text(ui), c);
            }
            if let Some(e) = &self.shortcuts_ui.keymap_error {
                ui.colored_label(super::theme::warn_text(ui), e);
            }
            if let Some(n) = &self.shortcuts_ui.keymap_note {
                ui.colored_label(super::theme::ok_text(ui), n);
            }
            ui.separator();
            egui::ScrollArea::vertical().show(ui, |ui| {
                egui::Grid::new("keys").num_columns(3).striped(true).show(ui, |ui| {
                    let list: Vec<Cmd> = Cmd::all().filter(|&c| matches(&self.shortcuts_ui.filter, &format!("{} {}", tr(c.label()), c.label()))).collect();
                    for c in list {
                        ui.label(format!("{}: {}", tr(c.group()), tr(c.label())));
                        let current = self.keymap.get(c).map(key_text).unwrap_or_else(|| "—".into());
                        if c.fixed_key() {
                            ui.monospace(current);
                            ui.label("");
                        } else {
                            let capturing = self.shortcuts_ui.capturing == Some(c);
                            let text = if capturing { tr("press keys…").to_string() } else { current };
                            let mut row = ui.add(
                                egui::Button::new(egui::RichText::new(text).monospace())
                                    .selected(capturing),
                            );
                            let borrowed = super::keymaps::matching(&self.keymap)
                                .and_then(|p| p.binds.iter().find(|b| b.cmd == c.id()));
                            let tip = match borrowed {
                                // A borrowed keymap is worth reading at the key it came from, which
                                // is the name a person searches for in the other editor's own docs.
                                Some(b) if !b.idea.is_empty() => Some(format!(
                                    "{} “{}”",
                                    tr("In IntelliJ IDEA this is"),
                                    b.idea
                                )),
                                // A line with no action to name is one Verilume moved rather than
                                // borrowed, and the old chord is the thing a switcher is looking
                                // for.
                                Some(_) => c.default_key().map(|k| {
                                    trf(
                                        "Verilume moved this off {key}.",
                                        &[("key", &key_text(k))],
                                    )
                                }),
                                None => None,
                            };
                            if let Some(tip) = tip {
                                row = row.on_hover_text(tip);
                            }
                            if row.clicked() {
                                self.shortcuts_ui.capturing = Some(c);
                                self.macro_ui.binding = None;
                            }
                            ui.horizontal(|ui| {
                                if self.keymap.get(c).is_some() && ui.small_button("×").on_hover_text(tr("Remove the shortcut")).clicked() {
                                    self.keymap.changed.insert(c, None);
                                    self.persist_state();
                                }
                                if self.keymap.changed.contains_key(&c) && ui.small_button("↺").on_hover_text(tr("Default")).clicked() {
                                    self.keymap.changed.remove(&c);
                                    self.persist_state();
                                }
                            });
                        }
                        ui.end_row();
                    }
                    for (name, k) in self.keymap.macro_bindings() {
                        let text = key_text(k);
                        if !matches(&self.shortcuts_ui.filter, &format!("{name} {text}")) {
                            continue;
                        }
                        ui.label(format!("{}: {}", tr("Kept macros"), name));
                        let capturing = self.macro_ui.binding.as_deref() == Some(name.as_str());
                        let shown = if capturing { tr("press keys…").to_string() } else { text };
                        if ui.add(egui::Button::new(egui::RichText::new(shown).monospace()).selected(capturing)).clicked() {
                            self.macro_ui.binding = Some(name.clone());
                            self.shortcuts_ui.capturing = None;
                        }
                        ui.horizontal(|ui| {
                            if ui.small_button("×").on_hover_text(tr("Remove the shortcut")).clicked() {
                                self.keymap.macros.remove(&name);
                                self.macro_ui.binding = None;
                                self.persist_state();
                            }
                        });
                        ui.end_row();
                    }
                    for (k, v) in OTHER_KEYS {
                        ui.label(tr(v));
                        ui.monospace(*k);
                        ui.label("");
                        ui.end_row();
                    }
                    // The other half of a borrowed keymap: the actions the product it comes from
                    // puts on a key and Verilume has no answer to, named instead of left to be
                    // discovered.
                    if let Some(p) = super::keymaps::matching(&self.keymap) {
                        if !p.skips.is_empty() {
                            ui.separator();
                            egui::CollapsingHeader::new(tr("Keys this editor does not have"))
                                .show(ui, |ui| {
                                    for s in p.skips {
                                        ui.label(format!("{} — {}", s.action, keymap_why(s.why)));
                                    }
                                });
                        }
                    }
                });
            });
        });
        if reset_all {
            self.shortcuts_ui.keymap_error = None;
            self.keymap.changed.clear();
            // A reset is about keys, and the recordings are the person's own work, so the button
            // that says Reset all does not get to delete a macro library. A macro whose key a restored
            // command now answers could never play again, because commands are matched first, and
            // those - only those - are what the reset removes, and are counted in the note.
            let taken: std::collections::HashSet<egui::KeyboardShortcut> =
                self.keymap.bound().into_iter().map(|(_, k)| k).collect();
            let gone: Vec<String> = self
                .keymap
                .macros
                .iter()
                .filter(|(_, k)| taken.contains(k))
                .map(|(n, _)| n.clone())
                .collect();
            for name in &gone {
                self.keymap.macros.remove(name);
            }
            self.macro_ui.binding = None;
            self.shortcuts_ui.conflict = None;
            self.shortcuts_ui.keymap_note = if gone.is_empty() {
                None
            } else {
                Some(trf(
                    "Removed {count} kept macros whose key a command took back.",
                    &[("count", &gone.len().to_string())],
                ))
            };
            self.persist_state();
        }
        if picked != shown {
            let file = std::path::Path::new(&picked);
            let is_file = file
                .extension()
                .is_some_and(|e| e.eq_ignore_ascii_case("json"));
            if is_file {
                match super::keymap_file::read_file(file) {
                    Ok(doc) => self.use_keymap(&doc),
                    Err(problems) => {
                        self.shortcuts_ui.keymap_note = None;
                        self.shortcuts_ui.keymap_error = Some(keymap_problems(&problems));
                    }
                }
            } else {
                let p = super::keymaps::profile(&picked);
                let (map, rep) = super::keymaps::apply(&self.keymap, p);
                let bound = rep.mapped.to_string();
                let lost = rep.displaced.len().to_string();
                let said = p.skips.len().to_string();
                let note = if p.binds.is_empty() {
                    tr("Verilume's own keys are back.").to_string()
                } else {
                    trf(
                    "{name}: {bound} keys bound, {lost} Verilume shortcuts lost their key, {unmapped} actions of {name} have no Verilume command.",
                    &[
                        ("name", p.name),
                        ("bound", &bound),
                        ("lost", &lost),
                        ("unmapped", &said),
                    ],
                )
                };
                self.keymap = map;
                self.shortcuts_ui.capturing = None;
                self.shortcuts_ui.conflict = None;
                self.shortcuts_ui.keymap_error = None;
                self.shortcuts_ui.keymap_note = Some(note);
                self.persist_state();
            }
        }
        if import {
            self.import_keymap();
        }
        if export {
            self.export_keymap();
        }
        if !open {
            self.shortcuts_ui = ShortcutsUi::default();
        }
    }
    /// Answer the keys of a keymap file. The file's own parent line is what the rest of the map
    /// comes from, so switching from one borrowed set to another cannot leave a command holding a
    /// key neither of them asked for.
    pub(crate) fn use_keymap(&mut self, doc: &super::keymap_file::Doc) {
        let (map, rep) =
            super::keymap_file::apply_file(&self.keymap, doc, cfg!(target_os = "macos"));
        let bound = rep.mapped.to_string();
        let lost = rep.displaced.len().to_string();
        self.keymap = map;
        self.shortcuts_ui.capturing = None;
        self.shortcuts_ui.conflict = None;
        self.shortcuts_ui.keymap_error =
            (!rep.rejected.is_empty()).then(|| keymap_refusals(&rep.rejected));
        self.shortcuts_ui.keymap_note = Some(trf(
            "{name}: {bound} keys bound, {lost} Verilume shortcuts lost their key.",
            &[
                ("name", doc.name.as_str()),
                ("bound", &bound),
                ("lost", &lost),
            ],
        ));
        self.persist_state();
    }

    /// Import a keymap a person was given: check it, keep a copy where Verilume looks for them, and
    /// answer its keys. A file that fails to read is reported and left alone — the editor keeps the
    /// keys it had, because half a keymap is worse than the one already in use.
    fn import_keymap(&mut self) {
        let Some(path) = super::native_dialog::file()
            .set_title(tr("Import a keymap"))
            .add_filter("Verilume keymap", &["json"])
            .pick_file()
        else {
            return;
        };
        let doc = match super::keymap_file::read_file(&path) {
            Ok(d) => d,
            Err(problems) => {
                self.shortcuts_ui.keymap_note = None;
                self.shortcuts_ui.keymap_error = Some(keymap_problems(&problems));
                return;
            }
        };
        let kept = super::keymap_file::write(&doc).is_some();
        // The folder holds a new file, so the list is read again on the next frame.
        self.shortcuts_ui.keymap_files_at = 0.0;
        self.use_keymap(&doc);
        if !kept {
            self.shortcuts_ui.keymap_error = Some(tr(
                "The keys are in use, but the copy could not be kept in Verilume's keymaps folder.",
            ).to_string());
        }
    }

    /// Export the keys this editor answers right now, as the same format a file is imported from,
    /// so a person's own changes travel between machines and to another person.
    fn export_keymap(&mut self) {
        let name = super::keymaps::matching(&self.keymap)
            .map(|p| p.name)
            .unwrap_or_else(|| tr("Custom"));
        let doc = super::keymap_file::Doc::current(name, &self.keymap, cfg!(target_os = "macos"));
        if doc.keys.is_empty() {
            self.shortcuts_ui.keymap_note = None;
            self.shortcuts_ui.keymap_error = Some(
                tr("Nothing to write: these are already the keys of Verilume itself.").to_string(),
            );
            return;
        }
        let Some(path) = super::native_dialog::file()
            .set_title(tr("Export the keymap"))
            .set_file_name(format!("{}.json", super::keymap_file::slug(name)))
            .add_filter("Verilume keymap", &["json"])
            .save_file()
        else {
            return;
        };
        match std::fs::write(&path, doc.text()) {
            Ok(()) => self.notify(
                trf(
                    "The keymap was written to {file}.",
                    &[("file", &path.display().to_string())],
                ),
                Some(path),
            ),
            Err(e) => {
                self.shortcuts_ui.keymap_error = Some(trf(
                    "The keymap could not be written: {error}.",
                    &[("error", &e.to_string())],
                ));
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The bar's own menu and the recent-files group inside it scroll separately: the group must
    /// reach its last row while the parent keeps the row that opened it on screen, which is only
    /// true if the group carries its own scroll and the parent's offset does not move with it.
    #[test]
    fn file_menu_and_recent_files_scroll_independently() {
        use crate::menus::tests::TestPanel;
        use egui::{pos2, vec2, Event};

        let mut app = crate::app::test_app();
        app.recent = (0..15).map(|i| format!("recent-{i}.log").into()).collect();
        let mut panel = TestPanel::new(vec2(900.0, 300.0), |ui| app.menu_bar(ui));
        let open = panel.open(tr("File"));
        let new = panel.label(&open, tr("New")).unwrap();
        assert!(panel.label(&open, tr("Exit")).is_none());
        let recent = panel.label(&open, tr("Open recent")).unwrap();
        panel.frame(vec![Event::PointerMoved(recent.center())]);
        panel.frame(vec![]);
        let child = panel.frame(vec![]);
        let first = panel.label(&child, "recent-0.log").unwrap();
        assert!(panel.label(&child, tr("Clear list")).is_none());
        let child_bottom = panel.scroll_down(first.center());
        assert!(panel.label(&child_bottom, "recent-0.log").is_none());
        assert!(panel.label(&child_bottom, tr("Clear list")).is_some());
        assert_eq!(panel.label(&child_bottom, tr("Open recent")), Some(recent));

        let bottom = panel.scroll_down(pos2(new.center().x, 100.0));
        assert!(panel.label(&bottom, tr("New")).is_none());
        let exit = panel.label(&bottom, tr("Exit")).unwrap().center();
        let clicked = panel.click(exit);
        assert!(clicked.viewport_output[&egui::ViewportId::ROOT]
            .commands
            .iter()
            .any(|c| matches!(c, egui::ViewportCommand::Close)));
        assert!(!panel.is_open());
    }

    #[test]
    fn ids_are_unique_and_round_trip() {
        let ids: Vec<String> = Cmd::all().map(Cmd::id).collect();
        let mut sorted = ids.clone();
        sorted.sort();
        sorted.dedup();
        assert_eq!(sorted.len(), ids.len());
        assert_eq!(Cmd::GotoOffset.id(), "goto_offset");
        assert_eq!(
            Cmd::from_id("text.jsonpretty"),
            Some(Cmd::Text(Op::JsonPretty))
        );
    }

    #[test]
    fn default_keys_do_not_clash_and_serialise() {
        let mut seen = HashMap::new();
        for c in Cmd::all() {
            if let Some(k) = c.default_key() {
                assert!(
                    seen.insert(k, c).is_none(),
                    "{c:?} clashes with {:?}",
                    seen[&k]
                );
                assert_eq!(
                    key_from_string(&key_to_string(Some(k))),
                    Some(Some(k)),
                    "{c:?}"
                );
            }
        }
        assert_eq!(key_from_string("none"), Some(None));
    }

    #[test]
    fn a_command_and_control_chord_keeps_both_keys() {
        // IDEA puts two macOS actions on Cmd+Ctrl plus a letter, and the window will record that
        // chord. Written back as plain Cmd, the session file would quietly reload a different
        // binding than the one shown on screen.
        let k = KeyboardShortcut::new(Modifiers::COMMAND | Modifiers::CTRL, egui::Key::G);
        let text = key_to_string(Some(k));
        assert_eq!(text, "ctrl+rawctrl+G", "{text}");
        assert_eq!(key_from_string(&text), Some(Some(k)), "{text}");
        // The chords that were already writable are written the same way as before.
        assert_eq!(
            key_to_string(Some(KeyboardShortcut::new(
                Modifiers::COMMAND,
                egui::Key::G
            ))),
            "ctrl+G"
        );
        assert_eq!(
            key_to_string(Some(KeyboardShortcut::new(Modifiers::CTRL, egui::Key::G))),
            "rawctrl+G"
        );
    }

    #[test]
    fn shift_variants_are_matched_first() {
        let b = Keymap::default().bound();
        let pos = |c| b.iter().position(|x| x.0 == c).unwrap();
        assert!(pos(Cmd::SaveAs) < pos(Cmd::Save));
        assert!(pos(Cmd::FindPrev) < pos(Cmd::FindNext));
        assert!(pos(Cmd::Filter) < pos(Cmd::Find));
    }

    /// The shortcuts window, the toolbar, the status bar and the command palette all print a chord
    /// with this, and each of them ran out of room on a name no keycap carries.
    #[test]
    fn a_shown_chord_names_the_key_on_the_keycap() {
        use egui::{Key, Modifiers};
        let k = |m: Modifiers, key: Key| key_text_on(KeyboardShortcut::new(m, key), true);
        let none = Modifiers::NONE;
        assert_eq!(
            k(Modifiers::SHIFT | Modifiers::COMMAND, Key::CloseBracket),
            "Shift+Cmd+]"
        );
        assert_eq!(k(Modifiers::CTRL, Key::OpenBracket), "Ctrl+[");
        assert_eq!(k(Modifiers::COMMAND, Key::Slash), "Cmd+/");
        assert_eq!(
            k(Modifiers::SHIFT | Modifiers::ALT, Key::Period),
            "Shift+Option+."
        );
        // Words stay words: the arrow glyphs egui prefers are not in its own fonts.
        assert_eq!(k(Modifiers::ALT, Key::ArrowRight), "Option+Right");
        assert_eq!(k(none, Key::F2), "F2");
        assert_eq!(k(none, Key::Escape), "Escape");
        // Off the Mac the same key reads with the modifier a person presses there.
        assert_eq!(
            key_text_on(
                KeyboardShortcut::new(Modifiers::CTRL | Modifiers::SHIFT, Key::Comma),
                false,
            ),
            "Ctrl+Shift+,"
        );
    }
}
