//! Markdown read as blocks instead of as lines: where a heading starts, how far a fence runs, which
//! lines are one list item and which are one row of a table. The pass keeps byte ranges rather than
//! text, because the file may be ten gigabytes and the reader paints only the blocks in view — the
//! words inside a block are gathered when it is drawn, which is what lets a file that size open as
//! quickly as an empty one.

use std::borrow::Cow;
use std::collections::HashMap;
use std::io;

use crate::encoding::Codec;
use crate::jobs::{CancelToken, Progress, Throttle};
use crate::limits::Skips;
use crate::lines::LineReader;
use crate::text::TextBuf;

/// Most blocks tracked in one file. Past this the pass stops where it had got to, which the reader
/// says out loud rather than drawing a pane that lies about the end of the file.
pub const BLOCKS_MAX: usize = 1_000_000;

/// Most rows of one table whose words are measured for its shared columns: a long table is set on a
/// bounded sample of its rows rather than a pass over every cell of it.
const TABLE_SAMPLE: usize = 64;
/// Most characters of a cell whose width a table's column is measured on.
const MEASURE_MAX: usize = 120;

/// What a block is, kept to what the reader needs in order to choose a style. The title of a heading,
/// the number of an item and the language of a fence all stay in the file, where a block that is on
/// screen can be read again for the cost of one line.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    /// A heading, at its level: one `#` is 1 and six of them are 6.
    Heading(u8),
    /// A list item: how far it is indented, and whether it was written with a number.
    Item(u8, bool),
    /// The row a table's line of dashes stands under, which is the row the table is read by.
    Head,
    /// A row of a table, other than its header.
    Row,
    /// Running text, which may be several lines of it.
    Para,
    /// A line written after `>`, which keeps its `>` for the reader to take off.
    Quote,
    /// The lines between a pair of fences, the fences themselves left out.
    Code,
    /// A line of nothing but `---`, `***` or `___`.
    Rule,
}

/// One block: the bytes it covers and what it is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Seam {
    /// Start of the block's first line, and the end of its last one, its newline excluded.
    pub start: u64,
    pub end: u64,
    pub kind: Kind,
}

impl Seam {
    /// The block's own text, cut out of the file it came from.
    pub fn text<'a>(&self, file: &'a str) -> &'a str {
        file.get(self.start as usize..self.end as usize)
            .unwrap_or("")
    }
}

/// Where a column's words sit in it, from the `:` marks on the table's line of dashes.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Align {
    #[default]
    Left,
    Center,
    Right,
}

/// A table's columns as every row shares them: the width each is measured on (in letter widths, a
/// square-script letter counting two) and where its words sit. Measured once on the worker so a row
/// painted at the top of the pane lines up with a row painted at the bottom, rather than each row
/// guessing its own columns from the words it happens to hold.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Table {
    /// The seam of the table's first row, and of its last.
    pub first: usize,
    pub last: usize,
    pub widths: Vec<f32>,
    pub aligns: Vec<Align>,
}

/// The blocks of a file, in the order they were read, none of them overlapping another.
#[derive(Clone, Debug, Default)]
pub struct Blocks {
    pub seams: Vec<Seam>,
    /// The shared columns of each table, in the order their first rows were read.
    pub tables: Vec<Table>,
    /// The addresses the file's link reference definitions name, under their normalized labels.
    /// The definition lines themselves are no block, so they paint nothing.
    pub defs: HashMap<String, String>,
    /// Whether the file held more blocks than [`BLOCKS_MAX`].
    pub capped: bool,
    /// Blocks beyond [`BLOCKS_MAX`] that were not kept.
    pub skipped: u64,
}

impl Blocks {
    /// Blocks left out under the block limit, named with that limit.
    pub fn skips(&self) -> Skips {
        let mut s = Skips::new();
        s.record(
            "markdown.blocks",
            self.skipped,
            "blocks",
            "BLOCKS_MAX",
            BLOCKS_MAX as u64,
            "blocks",
        );
        s
    }

    /// The block a byte offset falls in, or the one that follows it: a scroll position always has
    /// something to answer with, even in the blank run between two blocks, which is what lets the
    /// rendered pane follow the source pane line for line.
    pub fn at(&self, off: u64) -> Option<usize> {
        let i = self.seams.partition_point(|s| s.start <= off);
        if i > 0 && self.seams[i - 1].end >= off {
            Some(i - 1)
        } else {
            (i < self.seams.len()).then_some(i)
        }
    }

    /// The shared columns of the table a row seam belongs to, if it is part of one.
    pub fn table_of(&self, seam: usize) -> Option<&Table> {
        let i = self.tables.partition_point(|t| t.first <= seam);
        let t = self.tables.get(i.checked_sub(1)?)?;
        (seam <= t.last).then_some(t)
    }
}

/// The fence a pass stands inside of: the mark it was opened with, how many of them, and where its
/// lines begin. A start of `u64::MAX` is the fence's own line, which is the frame rather than the
/// picture, so the content begins at the line after it.
#[derive(Clone, Copy, Debug)]
struct Opened {
    mark: u8,
    marks: usize,
    from: u64,
}

/// The pass caught up to one line at a time, which is the same work whether the caller holds a
/// release note in a string or a file of a hundred gigabytes read a line at a time.
#[derive(Clone, Debug, Default)]
pub struct Stitch {
    out: Blocks,
    /// The end of the line read before this one, which is where a fence whose closer just arrived
    /// stops: its closing marks are the frame rather than the picture.
    prev: u64,
    /// The fence the pass is standing inside of, until the line that shuts it arrives.
    fence: Option<Opened>,
    /// The block the last line belonged to, when another line of it would be the same block: text
    /// that wraps is one paragraph rather than two.
    open: Option<Seam>,
    /// The table whose rows are still arriving, until a line that is not a row ends it.
    table: Option<Table>,
    /// Rows of the current table whose words have been measured, capped so a long table costs a
    /// bounded sample rather than a pass over every cell.
    table_rows: usize,
}

impl Stitch {
    pub fn new() -> Self {
        Self::default()
    }

    /// Reads one line. `start` is where it begins in the file, `text` its head short enough to
    /// classify and without its newline, and `content` how many bytes of the file that text is.
    pub fn line_at(&mut self, start: u64, text: &str, content: u64) {
        let end = start + content;
        // Inside a fence nothing is markup until the line that shuts it arrives, which is the same
        // marks the fence was opened with and at least as many of them, alone on its line.
        if let Some(mut opened) = self.fence.take() {
            if opened.from == u64::MAX {
                opened.from = start;
            }
            if fence_shut(opened.mark, opened.marks, text) {
                if self.prev > opened.from {
                    self.push(Seam {
                        start: opened.from,
                        end: self.prev,
                        kind: Kind::Code,
                    });
                }
            } else {
                self.fence = Some(opened);
            }
            self.prev = end;
            return;
        }
        let t = text.trim();
        if t.is_empty() {
            self.close();
            self.flush_table();
        } else if let Some((mark, marks)) = fence_open(t) {
            self.close();
            self.fence = Some(Opened {
                mark,
                marks,
                from: u64::MAX,
            });
        } else if let Some((level, _)) = heading(t) {
            self.close();
            self.seam(start, end, Kind::Heading(level));
        } else if let (Some(level), Some(mut s)) =
            (setext(t), self.open.filter(|s| s.kind == Kind::Para))
        {
            // The underline is the heading's frame rather than the picture, so it is no seam;
            // after a blank line the same marks fall through to the rule branch below.
            self.open = None;
            s.kind = Kind::Heading(level);
            self.push(s);
        } else if rule(t) {
            self.close();
            self.seam(start, end, Kind::Rule);
        } else if t.starts_with("- ") || t.starts_with("* ") || t.starts_with("+ ") {
            self.continue_or(start, end, Kind::Item(indent(text), false));
        } else if t.split_once(". ").is_some_and(|(n, _)| {
            (1..=3).contains(&n.len()) && n.bytes().all(|b| b.is_ascii_digit())
        }) {
            self.continue_or(start, end, Kind::Item(indent(text), true));
        } else if t.starts_with('|') {
            self.close();
            if is_separator(t) {
                // The dashes tell the row before them that it is the head of the table.
                if let Some(s) = self.out.seams.last_mut().filter(|s| s.kind == Kind::Row) {
                    s.kind = Kind::Head;
                }
                self.table_aligns(t);
            } else {
                let idx = self.out.seams.len();
                self.seam(start, end, Kind::Row);
                if self.out.seams.len() > idx {
                    self.table_row(idx, t);
                }
            }
        } else if t.starts_with('>') {
            self.continue_or(start, end, Kind::Quote);
        } else if let Some((label, url)) = reference_def(t).filter(|_| self.open.is_none()) {
            // A definition names an address for the references that call on it and paints
            // nothing itself. Inside a paragraph the same words are the paragraph's own text.
            if self.out.defs.len() < BLOCKS_MAX {
                self.out.defs.entry(label).or_insert(url);
            }
        } else if let Some(kind) = self.carried(text) {
            // Indented text under a list item is the item's own continuation rather than a paragraph.
            self.continue_or(start, end, kind);
        } else {
            self.continue_or(start, end, Kind::Para);
        }
        self.prev = end;
    }

    /// Ends the pass, which shuts a fence the file never did.
    pub fn finish(mut self) -> Blocks {
        self.close();
        // A fence the file never shut holds the rest of it, and one whose line was the last is a
        // frame around nothing, which is no block at all.
        let from = self
            .fence
            .take()
            .filter(|o| o.from != u64::MAX)
            .map(|o| o.from)
            .filter(|from| self.prev > *from);
        if let Some(from) = from {
            self.push(Seam {
                start: from,
                end: self.prev,
                kind: Kind::Code,
            });
        }
        self.flush_table();
        self.out
    }

    fn close(&mut self) {
        if let Some(s) = self.open.take() {
            self.push(s);
        }
    }

    /// A line of the kind the block before it is still of joins that block; anything else opens one.
    fn continue_or(&mut self, start: u64, end: u64, kind: Kind) {
        match self.open.take() {
            Some(mut s) if s.kind == kind => {
                s.end = end;
                self.open = Some(s);
            }
            Some(s) => {
                self.push(s);
                self.open = Some(Seam { start, end, kind });
            }
            None => self.open = Some(Seam { start, end, kind }),
        }
    }

    /// The block this line belongs to rather than starting, which is only a list item that carries on.
    fn carried(&self, text: &str) -> Option<Kind> {
        self.open
            .filter(|s| matches!(s.kind, Kind::Item(..)) && indent(text) > 0)
            .map(|s| s.kind)
    }

    fn seam(&mut self, start: u64, end: u64, kind: Kind) {
        self.push(Seam { start, end, kind });
    }

    fn push(&mut self, s: Seam) {
        if !matches!(s.kind, Kind::Row | Kind::Head) {
            self.flush_table();
        }
        if self.out.seams.len() < BLOCKS_MAX {
            self.out.seams.push(s);
        } else {
            self.out.capped = true;
            self.out.skipped += 1;
        }
    }

    /// A row's words measured into the table's shared columns, so every row is set on the same widths.
    fn table_row(&mut self, idx: usize, t: &str) {
        let cells = table_cells(t);
        let tb = self.table.get_or_insert_with(|| Table {
            first: idx,
            last: idx,
            widths: Vec::new(),
            aligns: Vec::new(),
        });
        tb.last = idx;
        let measure = self.table_rows < TABLE_SAMPLE;
        if measure {
            self.table_rows += 1;
        }
        for (c, cell) in cells.iter().enumerate() {
            if tb.widths.len() <= c {
                tb.widths.push(0.0);
                tb.aligns.push(Align::Left);
            }
            if measure {
                tb.widths[c] = tb.widths[c].max(cell_width(cell));
            }
        }
    }

    /// The `:` marks on a table's line of dashes, telling each column where its words sit.
    fn table_aligns(&mut self, t: &str) {
        if let Some(tb) = self.table.as_mut() {
            for (c, a) in sep_aligns(t).into_iter().enumerate() {
                if tb.aligns.len() <= c {
                    tb.aligns.push(Align::Left);
                    tb.widths.push(0.0);
                }
                tb.aligns[c] = a;
            }
        }
    }

    fn flush_table(&mut self) {
        self.table_rows = 0;
        if let Some(tb) = self.table.take() {
            if !tb.widths.is_empty() {
                self.out.tables.push(tb);
            }
        }
    }
}

/// How far a line is indented, counted the way list nesting has always been counted here: two columns
/// of the file are one level of the list.
fn indent(line: &str) -> u8 {
    ((line.len() - line.trim_start().len()) / 2).min(u8::MAX as usize) as u8
}

/// The level and title of a heading line, its hashes already counted.
pub fn heading(line: &str) -> Option<(u8, &str)> {
    let level = line.bytes().take_while(|&b| b == b'#').count();
    let title = line.get(level..)?.strip_prefix(' ')?;
    (1..=6)
        .contains(&level)
        .then(|| (level as u8, title.trim().trim_end_matches('#').trim()))
}

/// The mark a line of fence marks opens a block with, and how many of them, which is what the
/// line that shuts it answers to. Tildes open a fence as backticks do, since a file written without
/// a Markdown editor uses whichever of the two its words already need. The words after the marks
/// name a language for the file's own reader and are no part of the block.
pub(crate) fn fence_open(t: &str) -> Option<(u8, usize)> {
    let mark = *t
        .as_bytes()
        .first()
        .filter(|b| **b == b'`' || **b == b'~')?;
    let marks = t.bytes().take_while(|b| *b == mark).count();
    (marks >= 3).then_some((mark, marks))
}

/// Whether a line shuts a fence opened with that mark: at least as many of it, alone on the line.
/// Backticks cannot shut a fence of tildes, and a shorter run cannot shut a longer one, since the
/// marks are the frame and a frame of another make is a different frame.
pub(crate) fn fence_shut(mark: u8, marks: usize, t: &str) -> bool {
    let line = t.trim();
    line.len() >= marks && line.bytes().all(|b| b == mark)
}

/// A line that is nothing but three or more of one of the marks a rule is written with, spaces left
/// between them, which is how a file divides one part of itself from the next. A longer run is the
/// same thing as three, so a plain-text file's line of forty dashes is the division it meant.
pub(crate) fn rule(t: &str) -> bool {
    let mut mark: Option<u8> = None;
    let mut marks = 0;
    for b in t.bytes() {
        if b == b' ' || b == b'\t' {
            continue;
        }
        if !matches!(b, b'-' | b'*' | b'_') || mark.is_some_and(|m| m != b) {
            return false;
        }
        mark = Some(b);
        marks += 1;
    }
    marks >= 3
}

/// A table's line of dashes: cells of `-`, `:` and spaces, which is what tells a header row from the
/// first row of a table that was written without one.
fn is_separator(t: &str) -> bool {
    let cells: Vec<&str> = t.trim_matches('|').split('|').map(str::trim).collect();
    cells
        .iter()
        .all(|c| !c.is_empty() && c.chars().all(|ch| matches!(ch, '-' | ':' | ' ')))
}

/// A row's cells as their trimmed words, the outer bars left off, for measuring a column's width.
fn table_cells(t: &str) -> Vec<&str> {
    let t = t.trim();
    let inner = t.strip_prefix('|').unwrap_or(t);
    let inner = inner.strip_suffix('|').unwrap_or(inner);
    inner.split('|').map(str::trim).collect()
}

/// How many letter widths a cell's words take, its markup left off and a square-script letter counting
/// two, capped so one long cell does not spend the measure.
fn cell_width(cell: &str) -> f32 {
    let mut w = 0.0;
    for run in inline_runs(cell) {
        for c in run.span.text().chars().take(MEASURE_MAX) {
            w += if is_fullwidth(c) { 2.0 } else { 1.0 };
        }
    }
    w
}

/// Where each column's words sit, from the `:` marks on the table's line of dashes.
fn sep_aligns(t: &str) -> Vec<Align> {
    table_cells(t)
        .iter()
        .map(|c| match (c.starts_with(':'), c.ends_with(':')) {
            (true, true) => Align::Center,
            (false, true) => Align::Right,
            _ => Align::Left,
        })
        .collect()
}

/// A letter of a script whose glyphs are as wide as they are tall, which is what a table's columns have
/// to allow for so that a row of them lines up with a row of Latin ones.
pub fn is_fullwidth(c: char) -> bool {
    let u = c as u32;
    (0x1100..=0x115F).contains(&u)
        || (0x2E80..=0xA4CF).contains(&u)
        || (0xAC00..=0xD7A3).contains(&u)
        || (0xF900..=0xFAFF).contains(&u)
        || (0xFE30..=0xFE6F).contains(&u)
        || (0xFF00..=0xFF60).contains(&u)
        || (0xFFE0..=0xFFE6).contains(&u)
        || (0x1F300..=0x1F64F).contains(&u)
        || (0x20000..=0x3FFFD).contains(&u)
}

/// A line of only `=` or only `-`, and the heading level it underlines a paragraph with. Whether
/// there is a paragraph to underline is the caller's question: after a blank line the same marks
/// are a rule.
fn setext(t: &str) -> Option<u8> {
    let b = *t.as_bytes().first()?;
    if !matches!(b, b'=' | b'-') || !t.bytes().all(|x| x == b) {
        return None;
    }
    Some(if b == b'=' { 1 } else { 2 })
}

/// A link reference definition: `[label]:` and the address it names, a title after it left in the
/// file. The label becomes the key references call on, and the first definition of a label wins.
fn reference_def(t: &str) -> Option<(String, String)> {
    let rest = t.strip_prefix('[')?;
    let close = rest.find(']')?;
    let label = &rest[..close];
    if label.is_empty() || label.contains('[') {
        return None;
    }
    let mut dest = rest[close + 1..].strip_prefix(':')?.trim();
    if let Some(angled) = dest.strip_prefix('<') {
        dest = angled.get(..angled.find('>')?)?;
    } else {
        dest = dest.split_whitespace().next()?;
    }
    (!dest.is_empty()).then(|| (norm_label(label), dest.to_string()))
}

/// The key a reference label is kept under: its inner whitespace folded to one space and its
/// letters caseless, so `[Foo Bar]` and `[foo  bar]` call on the same address.
fn norm_label(label: &str) -> String {
    label
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .to_lowercase()
}

/// The blocks of a whole string, for the callers that already hold their text.
pub fn parse(md: &str) -> Blocks {
    let mut st = Stitch::new();
    let mut off = 0u64;
    for line in md.split_inclusive('\n') {
        let text = line.strip_suffix('\n').unwrap_or(line);
        let text = text.strip_suffix('\r').unwrap_or(text);
        st.line_at(off, text, text.len() as u64);
        off += line.len() as u64;
    }
    st.finish()
}

/// Finds the blocks of a file in one pass, `partial` getting what was found so far now and then.
/// Returns `None` when cancelled. Only the head of each line is decoded, since nothing that decides
/// a block lives past its first few characters, which is what keeps a file of any size scanning at
/// the speed of the reads.
pub fn scan(
    buf: &TextBuf,
    cancel: &CancelToken,
    progress: Option<&Progress>,
    mut partial: impl FnMut(&Blocks),
) -> io::Result<Option<Blocks>> {
    if let Some(p) = progress {
        p.set_total(buf.len());
    }
    let codec = buf.codec;
    let mut st = Stitch::new();
    let mut lines = LineReader::new(buf);
    let mut throttle = Throttle::new(std::time::Duration::from_millis(250));
    let mut n = 0u32;
    while let Some((off, line)) = lines.next()? {
        // The reader hands back a line without its newline, so its text is exactly the bytes it
        // reports and the block ranges the pass gives out stay the file's own.
        {
            let head = head(codec, line);
            st.line_at(off, &head, line.len() as u64);
        }
        n += 1;
        if n.is_multiple_of(4096) {
            if cancel.is_cancelled() {
                return Ok(None);
            }
            if let Some(p) = progress {
                p.set_done(lines.taken());
            }
            if throttle.ready() {
                partial(&st.out);
            }
        }
    }
    let out = st.finish();
    partial(&out);
    Ok(Some(out))
}

/// The head of a line, decoded: enough of it to tell one kind of block from another. A whole file is
/// never held in memory here, so a line longer than this is read as far as markup can matter.
fn head(codec: Codec, line: &[u8]) -> Cow<'_, str> {
    let n = line.len().min(240);
    if codec.unit() == 1 {
        String::from_utf8_lossy(&line[..n])
    } else {
        let n = n - n % codec.unit();
        Cow::Owned(codec.decode_lossy(&line[..n]))
    }
}

/// The styles a run of words carries at once: bold inside italic inside a strike is one run with
/// three flags rather than three wrappers, so nothing a style covers loses what it already was.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Styles(u8);

impl Styles {
    pub const STRONG: u8 = 1;
    pub const EM: u8 = 2;
    pub const STRIKE: u8 = 4;

    /// Whether the run carries one style, whatever else it carries with it.
    pub fn has(self, bit: u8) -> bool {
        self.0 & bit != 0
    }
}

/// What a run of words is besides the styles it carries.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SpanKind {
    Text,
    Code,
    /// The address a click hands over.
    Link(String),
    /// The source a picture stands at; the words shown are the ones written for it.
    Image(String),
    /// A line's own end, written as a backslash or two spaces: no words, a new visual line.
    Break,
}

/// A run of text between markup: its words, the styles they carry and what they are.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Span {
    pub words: String,
    pub style: Styles,
    pub kind: SpanKind,
}

impl Span {
    /// The words a span shows, whatever else it is styled as.
    pub fn text(&self) -> &str {
        &self.words
    }
}

/// What a run of words left out of the bytes it was written across, which decides how far a
/// character of the words stands from the same place in the file.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Marks {
    /// Nothing: the words are the bytes, as in a code span's contents or a fence's line.
    None,
    /// An escape's backslash, which holds the mark after it down as punctuation.
    Escape,
    /// An escape, and the `**` and backticks a link label's own words are set off with.
    Label,
}

/// A span with the bytes of the line its words stand across. The view needs the place as much as
/// the words: a click arrives as a character of the rendering, and it has to answer with a byte
/// of the file rather than a character of the words the markup left out.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Run {
    pub at: usize,
    pub end: usize,
    pub span: Span,
}

impl Run {
    /// What this run left out between `at` and `end`.
    pub fn marks(&self) -> Marks {
        match &self.span.kind {
            SpanKind::Code | SpanKind::Break => Marks::None,
            SpanKind::Link(_) | SpanKind::Image(_) => Marks::Label,
            SpanKind::Text => Marks::Escape,
        }
    }
}

/// A line of text into its spans, which is what the reader paints with: `**bold**`, `*italic*`,
/// `~~struck~~`, `` `code` ``, `[label](url)`, `<url>`, bare URLs and `www.` addresses and the
/// email addresses written on their own, and `\*` for a file's own punctuation.
pub fn inline(s: &str) -> Vec<Span> {
    inline_runs(s).into_iter().map(|r| r.span).collect()
}

/// A line of text into its runs, each with the bytes of the line its words were written across.
/// Styles nest: a word may be bold inside italic inside a strike, and a link or a span of code
/// keeps what it is while carrying the styles around it. Markup with no pair is the file's own
/// punctuation and stays as text.
pub fn inline_runs(s: &str) -> Vec<Run> {
    inline_runs_with(s, &HashMap::new())
}

/// The same read with the file's link reference definitions at hand, so `[text][label]`,
/// `[label][]` and a bare `[label]` resolve to the address their definition named.
pub fn inline_runs_with(s: &str, defs: &HashMap<String, String>) -> Vec<Run> {
    let mut toks = tokenize(s, defs);
    let events = pair_delimiters(&mut toks);
    emit(s, &toks, events)
}

/// A piece of a line as first read: plain words with their escapes still written, a run of marks
/// awaiting a pair, or a run already read whole.
enum Tok {
    Text(usize, usize),
    Delim(Delim),
    Atom(Run),
}

/// A run of `*`, `_` or `~` and what it may do. The pairing takes shares off its two ends as
/// halves are found for it: an opener gives its rightmost marks, a closer its leftmost, and what
/// is left of a half-taken run stands as the file's own text.
struct Delim {
    at: usize,
    ch: u8,
    orig: usize,
    used_left: usize,
    used_right: usize,
    can_open: bool,
    can_close: bool,
}

impl Delim {
    fn left(&self) -> usize {
        self.orig - self.used_left - self.used_right
    }
}

/// The line read into pieces, left to right, before any pair is known.
fn tokenize(s: &str, defs: &HashMap<String, String>) -> Vec<Tok> {
    let mut toks = Vec::new();
    let mut from: Option<usize> = None;
    let mut i = 0;
    while i < s.len() {
        let rest = &s[i..];
        let before = s[..i].chars().next_back();
        let b = rest.as_bytes()[0];
        if b == b'\\' {
            match rest[1..].chars().next() {
                Some(c) if c.is_ascii_punctuation() => {
                    from.get_or_insert(i);
                    i += 2;
                    continue;
                }
                None => {
                    flush_text(&mut toks, &mut from, i);
                    toks.push(Tok::Atom(break_run(i, i + 1)));
                    i += 1;
                    continue;
                }
                _ => {}
            }
        }
        if b == b'`' {
            let n = run_len(rest, b'`');
            if let Some(close) = code_close(s, i + n, n) {
                flush_text(&mut toks, &mut from, i);
                let (at, end) = code_edges(i + n, close, &s[i + n..close]);
                toks.push(Tok::Atom(Run {
                    at,
                    end,
                    span: Span {
                        words: s[at..end].to_string(),
                        style: Styles(0),
                        kind: SpanKind::Code,
                    },
                }));
                i = close + n;
                continue;
            }
            from.get_or_insert(i);
            i += n;
            continue;
        }
        if matches!(b, b'*' | b'_' | b'~') {
            let n = run_len(rest, b);
            let after = s[i + n..].chars().next();
            let (can_open, can_close) = flanking(b, before, after);
            flush_text(&mut toks, &mut from, i);
            toks.push(Tok::Delim(Delim {
                at: i,
                ch: b,
                orig: n,
                used_left: 0,
                used_right: 0,
                can_open,
                can_close,
            }));
            i += n;
            continue;
        }
        if b == b' ' && rest.len() >= 2 && rest.bytes().all(|x| x == b' ') {
            flush_text(&mut toks, &mut from, i);
            toks.push(Tok::Atom(break_run(i, s.len())));
            break;
        }
        if let Some((run, next)) = atom_at(s, i, before, defs) {
            flush_text(&mut toks, &mut from, i);
            toks.push(Tok::Atom(run));
            i = next;
            continue;
        }
        let c = rest.chars().next().unwrap_or(' ');
        from.get_or_insert(i);
        i += c.len_utf8();
    }
    flush_text(&mut toks, &mut from, s.len());
    toks
}

fn flush_text(toks: &mut Vec<Tok>, from: &mut Option<usize>, end: usize) {
    if let Some(at) = from.take() {
        if at < end {
            toks.push(Tok::Text(at, end));
        }
    }
}

fn break_run(at: usize, end: usize) -> Run {
    Run {
        at,
        end,
        span: Span {
            words: String::new(),
            style: Styles(0),
            kind: SpanKind::Break,
        },
    }
}

fn run_len(s: &str, b: u8) -> usize {
    s.bytes().take_while(|&x| x == b).count()
}

/// Where a run of backticks is shut by a run of the same length, which is what lets a span of
/// code hold backticks of its own.
fn code_close(s: &str, from: usize, n: usize) -> Option<usize> {
    let b = s.as_bytes();
    let mut j = from;
    while j < b.len() {
        if b[j] == b'`' {
            let m = run_len(&s[j..], b'`');
            if m == n {
                return Some(j);
            }
            j += m;
        } else {
            j += 1;
        }
    }
    None
}

/// A code span's bytes with one space taken off each end when both ends wrote one and the span
/// is not nothing but spaces, so a span may show a backtick with the room around it.
fn code_edges(mut at: usize, mut end: usize, inner: &str) -> (usize, usize) {
    if inner.len() >= 2
        && inner.starts_with(' ')
        && inner.ends_with(' ')
        && inner.bytes().any(|b| b != b' ')
    {
        at += 1;
        end -= 1;
    }
    (at, end)
}

/// A link, image or address at `i`, read whole: the run it shows and the byte just past what it
/// was written across.
fn atom_at(
    s: &str,
    i: usize,
    before: Option<char>,
    defs: &HashMap<String, String>,
) -> Option<(Run, usize)> {
    let rest = &s[i..];
    if let Some((label, url, len)) = rest.strip_prefix('!').and_then(link_at) {
        // A picture keeps the words written for it over their own bytes; words written for no
        // image are nothing to show, so its address is read out in their place instead.
        let words = i + 2;
        let address = i + label.len() + 4;
        let (at, end, shown) = if label.is_empty() {
            (address, address + url.len(), url.to_string())
        } else {
            (words, words + label.len(), label_words(label))
        };
        return Some((
            Run {
                at,
                end,
                span: Span {
                    words: shown,
                    style: Styles(0),
                    kind: SpanKind::Image(url.to_string()),
                },
            },
            i + 1 + len,
        ));
    }
    if let Some((label, url, len)) = link_at(rest) {
        return Some((
            Run {
                at: i + 1,
                end: i + 1 + label.len(),
                span: Span {
                    words: label_words(label),
                    style: Styles(0),
                    kind: SpanKind::Link(url.to_string()),
                },
            },
            i + len,
        ));
    }
    if let Some((run, next)) = reference_at(s, i, defs) {
        return Some((run, next));
    }
    if let Some((shown, url, end)) = rest.strip_prefix('<').and_then(angle_link) {
        return Some((link_run(i + 1, i + 1 + end, &shown, &url), i + end + 2));
    }
    if rest.starts_with("https://") || rest.starts_with("http://") {
        let end = rest
            .find(|c: char| c.is_whitespace() || matches!(c, ')' | '>' | '<'))
            .unwrap_or(rest.len());
        let url = rest[..end].trim_end_matches(['.', ',', ';', ':', '!', '?']);
        return Some((link_run(i, i + url.len(), url, url), i + url.len()));
    }
    if let Some(len) = www_at(rest).filter(|_| !before.is_some_and(in_word)) {
        // An address written without its scheme keeps the `www.` the author wrote and the click
        // takes the `https://` a browser needs. A name standing hard against a letter is the file
        // talking about an address rather than pointing at one, so it stays put.
        let words = &rest[..len];
        return Some((
            link_run(i, i + len, words, &format!("https://{words}")),
            i + len,
        ));
    }
    if let Some((mail, len)) = rest.strip_prefix("mailto:").and_then(email_at) {
        let url = format!("mailto:{mail}");
        return Some((link_run(i, i + 7 + len, &url, &url), i + 7 + len));
    }
    if let Some((mail, len)) = email_at(rest) {
        return Some((
            link_run(i, i + len, mail, &format!("mailto:{mail}")),
            i + len,
        ));
    }
    None
}

fn link_run(at: usize, end: usize, words: &str, url: &str) -> Run {
    Run {
        at,
        end,
        span: Span {
            words: words.to_string(),
            style: Styles(0),
            kind: SpanKind::Link(url.to_string()),
        },
    }
}

/// A link label's words without the marks its own emphasis was written with, which is what the
/// label's byte accounting knows how to skip.
fn label_words(label: &str) -> String {
    label.replace("**", "").replace('`', "")
}

/// A reference link at `i`, its label looked up among the definitions the scan collected: full
/// `[text][label]`, collapsed `[label][]` and shortcut `[label]` all call on the same keys. The
/// words shown keep the bytes of the first bracket pair; a shortcut with no definition is the
/// file's own brackets and stays as text.
fn reference_at(s: &str, i: usize, defs: &HashMap<String, String>) -> Option<(Run, usize)> {
    let rest = &s[i..];
    let close = rest.strip_prefix('[')?.find(']')? + 1;
    let text = &rest[1..close];
    if text.is_empty() || text.contains('[') {
        return None;
    }
    let mut key = text;
    let mut len = close + 1;
    if let Some(tail) = rest[close + 1..].strip_prefix('[') {
        if let Some(end) = tail.find(']') {
            let label = &tail[..end];
            if !label.contains('[') {
                key = if label.is_empty() { text } else { label };
                len = close + end + 3;
            }
        }
    }
    let url = defs.get(&norm_label(key))?;
    Some((
        Run {
            at: i + 1,
            end: i + 1 + text.len(),
            span: Span {
                words: label_words(text),
                style: Styles(0),
                kind: SpanKind::Link(url.clone()),
            },
        },
        i + len,
    ))
}

/// Whether a run of marks may open or shut a style, by what stands on its two sides (CommonMark's
/// flanking rules). A star is keener than an underscore or a tilde: nothing but markup writes one
/// inside a word, so `snake_case` and `a~~b` stay the file's own.
fn flanking(ch: u8, before: Option<char>, after: Option<char>) -> (bool, bool) {
    let before = before.unwrap_or('\n');
    let after = after.unwrap_or('\n');
    let (wb, wa) = (before.is_whitespace(), after.is_whitespace());
    let (pb, pa) = (punct(before), punct(after));
    let left = !wa && (!pa || wb || pb);
    let right = !wb && (!pb || wa || pa);
    if ch == b'*' {
        (left, right)
    } else {
        (left && (!right || pb), right && (!left || pa))
    }
}

/// Whether a character reads as punctuation to the flanking rules: ASCII's own and the marks the
/// square scripts write, so emphasis around a CJK word is read as it was meant.
fn punct(c: char) -> bool {
    c.is_ascii_punctuation()
        || matches!(c,
            '\u{2000}'..='\u{206F}'
                | '\u{3000}'..='\u{303F}'
                | '\u{FE10}'..='\u{FE1F}'
                | '\u{FE30}'..='\u{FE4F}'
                | '\u{FF01}'..='\u{FF0F}'
                | '\u{FF1A}'..='\u{FF20}'
                | '\u{FF3B}'..='\u{FF40}'
                | '\u{FF5B}'..='\u{FF65}')
}

/// Pair the marks that open and shut styles, nearest first, and say where each style comes on and
/// goes off. The rule of three keeps a run that could do both from pairing across an odd third.
fn pair_delimiters(toks: &mut [Tok]) -> Vec<(usize, u8, bool)> {
    let mut events = Vec::new();
    let mut stack: Vec<usize> = Vec::new();
    let mut bottom: std::collections::HashMap<(u8, usize, bool), usize> = Default::default();
    let mut ci = 0;
    while ci < toks.len() {
        let Tok::Delim(c) = &toks[ci] else {
            ci += 1;
            continue;
        };
        let (ch, orig, can_open, can_close, left, at) =
            (c.ch, c.orig, c.can_open, c.can_close, c.left(), c.at);
        if !can_close || left == 0 {
            if can_open && left > 0 {
                stack.push(ci);
            }
            ci += 1;
            continue;
        }
        let key = (ch, orig % 3, can_open);
        let floor = bottom.get(&key).copied().unwrap_or(0);
        let mut found = None;
        for sp in (floor..stack.len()).rev() {
            let oi = stack[sp];
            let Tok::Delim(o) = &toks[oi] else { continue };
            if o.ch != ch || o.left() == 0 {
                continue;
            }
            if ch == b'~' {
                if o.left() < 2 || left < 2 {
                    continue;
                }
            } else if (o.can_close || can_open)
                && (o.orig + orig) % 3 == 0
                && !(o.orig % 3 == 0 && orig % 3 == 0)
            {
                continue;
            }
            found = Some((sp, oi, o.left(), o.at, o.orig));
            break;
        }
        let Some((sp, oi, o_left, o_at, o_orig)) = found else {
            if can_open {
                stack.push(ci);
            } else {
                bottom.insert(key, stack.len());
            }
            ci += 1;
            continue;
        };
        let take = if ch == b'~' || (o_left >= 2 && left >= 2) {
            2
        } else {
            1
        };
        let bit = match ch {
            b'~' => Styles::STRIKE,
            _ if take == 2 => Styles::STRONG,
            _ => Styles::EM,
        };
        let o_used = match &mut toks[oi] {
            Tok::Delim(o) => {
                o.used_right += take;
                o.used_right
            }
            _ => unreachable!(),
        };
        if let Tok::Delim(c) = &mut toks[ci] {
            c.used_left += take;
        }
        events.push((o_at + o_orig - o_used, bit, true));
        events.push((at, bit, false));
        stack.truncate(sp);
        if o_left - take > 0 {
            stack.push(oi);
        }
        if left - take == 0 {
            ci += 1;
        }
    }
    events
}

/// Lay the reads out as runs: walk the pieces in order, keeping a depth for each style so nested
/// pairs of the same style come off one at a time, and give every piece the styles open at its
/// byte. Words are gathered here, each over the bytes it was written across.
fn emit(s: &str, toks: &[Tok], mut events: Vec<(usize, u8, bool)>) -> Vec<Run> {
    events.sort_by_key(|&(at, _, _)| at);
    let mut ei = 0;
    let mut depth = [0i32; 3];
    let mut out = Vec::new();
    let mut apply = |at: usize, depth: &mut [i32; 3]| {
        while ei < events.len() && events[ei].0 <= at {
            let (_, bit, on) = events[ei];
            depth[bit.trailing_zeros() as usize] += if on { 1 } else { -1 };
            ei += 1;
        }
    };
    let style = |depth: &[i32; 3]| {
        let mut bits = 0;
        for (k, &d) in depth.iter().enumerate() {
            if d > 0 {
                bits |= 1 << k;
            }
        }
        Styles(bits)
    };
    // Plain pieces that touch and carry the same styles are one run: a mark left as the file's
    // own text does not break the words around it into separate reads.
    let push = |out: &mut Vec<Run>, run: Run| {
        if let Some(last) = out.last_mut() {
            if last.span.kind == SpanKind::Text
                && run.span.kind == SpanKind::Text
                && last.span.style == run.span.style
                && last.end == run.at
            {
                last.end = run.end;
                last.span.words.push_str(&run.span.words);
                return;
            }
        }
        out.push(run);
    };
    for tok in toks {
        match tok {
            Tok::Text(at, end) => {
                apply(*at, &mut depth);
                push(
                    &mut out,
                    Run {
                        at: *at,
                        end: *end,
                        span: Span {
                            words: unescape(&s[*at..*end]),
                            style: style(&depth),
                            kind: SpanKind::Text,
                        },
                    },
                );
            }
            Tok::Atom(run) => {
                apply(run.at, &mut depth);
                let mut run = run.clone();
                run.span.style = Styles(run.span.style.0 | style(&depth).0);
                push(&mut out, run);
            }
            Tok::Delim(d) => {
                apply(d.at, &mut depth);
                let at = d.at + d.used_left;
                let end = d.at + d.orig - d.used_right;
                if at < end {
                    push(
                        &mut out,
                        Run {
                            at,
                            end,
                            span: Span {
                                words: s[at..end].to_string(),
                                style: style(&depth),
                                kind: SpanKind::Text,
                            },
                        },
                    );
                }
                apply(end, &mut depth);
            }
        }
    }
    out
}

/// The words of a plain piece with its escapes read: a backslash before punctuation shows the
/// punctuation and hides itself, and any other backslash is the file's own.
fn unescape(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut rest = s;
    while let Some(c) = rest.chars().next() {
        if c == '\\' {
            if let Some(p) = rest[1..].chars().next().filter(char::is_ascii_punctuation) {
                out.push(p);
                rest = &rest[2..];
                continue;
            }
        }
        out.push(c);
        rest = &rest[c.len_utf8()..];
    }
    out
}

/// The byte the `want`-th character a run shows stands at, and for a count past its last word the
/// byte just after it. A run's characters and its bytes part ways at what the parser left out, so a
/// click on the sixth word of a paragraph is not the sixth byte of the paragraph, and an escape's
/// first character is not the byte its backslash was written at.
pub fn shown_byte(s: &str, want: usize, marks: Marks) -> usize {
    let mut at = 0;
    let mut seen = 0;
    while at < s.len() {
        at += match marks {
            Marks::None => 0,
            Marks::Escape => escaped(&s[at..]),
            Marks::Label => escaped(&s[at..]).max(marker(&s[at..])),
        };
        if at >= s.len() {
            break;
        }
        if seen == want {
            return at;
        }
        let c = s[at..].chars().next().unwrap_or(' ');
        seen += 1;
        at += c.len_utf8();
    }
    at
}

/// The number of characters a run shows before its `want`-th byte, which is the reading of
/// [`shown_byte`] a mark needs: a search gives the file's bytes, and the words a run laid out are
/// painted over characters, so a mark means asking where a byte stands among them.
pub fn shown_char(s: &str, want: usize, marks: Marks) -> usize {
    let mut at = 0;
    let mut seen = 0;
    while at < s.len() {
        at += match marks {
            Marks::None => 0,
            Marks::Escape => escaped(&s[at..]),
            Marks::Label => escaped(&s[at..]).max(marker(&s[at..])),
        };
        if at >= s.len() {
            break;
        }
        if at >= want {
            return seen;
        }
        let c = s[at..].chars().next().unwrap_or(' ');
        seen += 1;
        at += c.len_utf8();
    }
    seen
}

/// The bytes a hidden marker stands at the front of `s` with, of the kind that shows its mark and
/// drops its backslash.
fn escaped(s: &str) -> usize {
    match s.strip_prefix('\\').and_then(|r| r.chars().next()) {
        Some(c) if c.is_ascii_punctuation() => 1,
        _ => 0,
    }
}

/// The bytes a link label's markup stands at the front of `s` with, which the label shows none of.
fn marker(s: &str) -> usize {
    if s.starts_with("**") {
        2
    } else if s.starts_with('`') {
        1
    } else {
        0
    }
}

/// A `[label](url)` link at the start of `s`: its label, URL and length.
fn link_at(s: &str) -> Option<(&str, &str, usize)> {
    let close = s.strip_prefix('[')?.find(']')? + 1;
    let url_len = s[close..].strip_prefix("](")?.find(')')?;
    let url = s[close + 2..close + 2 + url_len]
        .split_whitespace()
        .next()?;
    Some((&s[1..close], url, close + 2 + url_len + 1))
}

/// A link written inside a pair of angle brackets, the `<` already taken off: the words it shows,
/// the address a click hands over, and how many bytes stand before the closing bracket. An email
/// in brackets shows its own words and opens a letter to them under `mailto:`.
pub(crate) fn angle_link(s: &str) -> Option<(String, String, usize)> {
    let end = s.find('>')?;
    let inner = &s[..end];
    if inner.contains(char::is_whitespace) {
        return None;
    }
    if inner.starts_with("http://") || inner.starts_with("https://") {
        return Some((inner.to_string(), inner.to_string(), end));
    }
    if let Some((_, len)) = inner.strip_prefix("mailto:").and_then(email_at) {
        if 7 + len == inner.len() {
            return Some((inner.to_string(), inner.to_string(), end));
        }
    }
    let (mail, len) = email_at(inner)?;
    if len != inner.len() {
        return None;
    }
    Some((mail.to_string(), format!("mailto:{mail}"), end))
}

/// A host name at the start of `s`: the bytes it holds and how many they are. Its labels are
/// written in letters, digits and inner hyphens, and its last label reads as a name of two or more
/// characters rather than as a number, which is what leaves `foo@bar` and `2 * 3.14` as the file
/// wrote them. A full stop that ends the sentence stands after the host instead of inside it, and
/// the read is capped at what a host may hold, so a long run of letters is passed over once.
pub(crate) fn host_at(s: &str) -> Option<(&str, usize)> {
    let mut n = s
        .bytes()
        .take(253)
        .take_while(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'-'))
        .count();
    while s[..n].ends_with('.') {
        n -= 1;
    }
    let domain = &s[..n];
    let labels = domain.contains('.')
        && domain
            .split('.')
            .all(|l| !l.is_empty() && !l.starts_with('-') && !l.ends_with('-'));
    let named = domain.rsplit('.').next().is_some_and(|t| {
        t.len() >= 2 && (t.bytes().all(|b| b.is_ascii_alphabetic()) || t.starts_with("xn--"))
    });
    (labels && named).then_some((domain, n))
}

/// An email address at the start of `s`: the name before `@` and, after it, a host read by the same
/// rule a web address is. The name starts on a letter or digit and does not end on a full stop, so
/// a word that merely brushes past an address stays as it was written.
pub(crate) fn email_at(s: &str) -> Option<(&str, usize)> {
    if !s.bytes().next().is_some_and(|b| b.is_ascii_alphanumeric()) {
        return None;
    }
    let local = s
        .bytes()
        .take(64)
        .take_while(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'_' | b'+' | b'-'))
        .count();
    if s[..local].ends_with('.') || !s[local..].starts_with('@') {
        return None;
    }
    let (_, host) = host_at(&s[local + 1..])?;
    Some((&s[..local + 1 + host], local + 1 + host))
}

/// A bare address at the start of `s` written without its scheme, as `www.example.com/download`,
/// and how many bytes it holds. The host is what carries the link, and whatever stands hard against
/// it after — a path, a query, a fragment — belongs to the address. A bracket or a quote ends it,
/// and so does the mark that ends the sentence.
pub(crate) fn www_at(s: &str) -> Option<usize> {
    let rest = s.strip_prefix("www.")?;
    let host = host_at(rest)?.1;
    let tail = rest[host..]
        .bytes()
        .take_while(|b| {
            !b.is_ascii_whitespace()
                && !matches!(b, b'(' | b')' | b'[' | b']' | b'<' | b'>' | b'"' | b'\'')
        })
        .count();
    let words = 4 + host + tail;
    Some(
        s[..words]
            .trim_end_matches(['.', ',', ';', ':', '!', '?'])
            .len(),
    )
}

/// Whether the character standing before a candidate address is one the address was written out
/// of, which is what keeps `xwww.example.com` and a name in brackets from becoming a link.
pub(crate) fn in_word(c: char) -> bool {
    c.is_ascii_alphanumeric()
        || matches!(c, '.' | '_' | '~' | '%' | '@' | '+' | '/' | '=' | '-' | '<')
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::encoding::{Encoding, NlByte};
    use crate::file::{OpenMode, Source};
    use crate::index;
    use std::io::Write;
    use std::sync::Arc;

    /// The name a block's kind is called by in an assertion, so a test can say what it found without
    /// spelling the shape of the enum each time.
    fn name(k: Kind) -> &'static str {
        match k {
            Kind::Heading(_) => "heading",
            Kind::Item(..) => "item",
            Kind::Head => "head",
            Kind::Row => "row",
            Kind::Para => "para",
            Kind::Quote => "quote",
            Kind::Code => "code",
            Kind::Rule => "rule",
        }
    }

    /// The blocks of a string, each one its kind and the text it covers, which is the pair every
    /// later assertion reads: a block that knows its bytes and what it is.
    fn kinds(md: &str) -> Vec<(&'static str, String)> {
        parse(md)
            .seams
            .iter()
            .map(|s| (name(s.kind), s.text(md).to_string()))
            .collect()
    }

    /// The same pair read out of a file's bytes, which is the only way to compare what the file path
    /// found with what the string path found when the file is not one byte a character.
    fn shape(b: &Blocks, data: &[u8], codec: Codec) -> Vec<(&'static str, String)> {
        b.seams
            .iter()
            .map(|s| {
                (
                    name(s.kind),
                    codec.decode_lossy(&data[s.start as usize..s.end as usize]),
                )
            })
            .collect()
    }

    fn scan_of(data: &[u8], codec: Codec) -> Blocks {
        let mut f = tempfile::NamedTempFile::new().unwrap();
        f.write_all(data).unwrap();
        f.flush().unwrap();
        let src = Arc::new(Source::open(f.path(), OpenMode::Auto).unwrap());
        let idx = index::build_blocking(&src, codec);
        let mut t = TextBuf::new(src, idx, codec);
        t.blocking = true;
        scan(&t, &CancelToken::new(), None, |_| {})
            .unwrap()
            .unwrap()
    }

    #[test]
    fn a_heading_is_its_level_and_a_hash_inside_a_fence_is_only_a_line() {
        assert_eq!(heading("## Setup").map(|(l, _)| l), Some(2));
        assert_eq!(heading("####### seven"), None);
        assert_eq!(heading("no hashes"), None);
        let md = "# Title\n\n```\n# not a heading\n```\n\n## Second\n";
        assert_eq!(
            kinds(md),
            [
                ("heading", "# Title".to_string()),
                ("code", "# not a heading".to_string()),
                ("heading", "## Second".to_string()),
            ]
        );
    }

    /// Text that wraps is one block, and the blank line is the only thing that ends it: the reader
    /// gives a paragraph one block of its own, so splitting a wrapped one would paint two.
    #[test]
    fn running_lines_are_one_block_until_a_blank_line_ends_them() {
        let md = "one line\nits next line\n\nsecond para\n";
        assert_eq!(
            kinds(md),
            [
                ("para", "one line\nits next line".to_string()),
                ("para", "second para".to_string()),
            ]
        );
    }

    /// A line of only `=` or `-` under a paragraph is its underline: the paragraph becomes a
    /// heading and the underline paints nothing. After a blank line the same dashes are a rule.
    #[test]
    fn an_underline_makes_the_paragraph_above_it_a_heading() {
        let md = "Title\n===\n\none\ntwo\n---\n\n---\n";
        let b = parse(md);
        assert_eq!(
            kinds(md),
            [
                ("heading", "Title".to_string()),
                ("heading", "one\ntwo".to_string()),
                ("rule", "---".to_string()),
            ]
        );
        assert_eq!(b.seams[0].kind, Kind::Heading(1));
        assert_eq!(b.seams[1].kind, Kind::Heading(2));
        // A single dash underlines as well as three, and a mixed line underlines nothing.
        assert_eq!(kinds("t\n-\n"), [("heading", "t".to_string())]);
        assert_eq!(kinds("t\n=-=\n"), [("para", "t\n=-=".to_string())]);
    }

    /// A definition names an address for the references that call on it and is no block itself.
    /// Full, collapsed and shortcut references resolve forward, and brackets with no definition
    /// stay the file's own punctuation.
    #[test]
    fn a_reference_definition_names_an_address_and_paints_nothing() {
        let md = "see [guide]\n\n[guide]: https://example.com/g\n\
                  [Ref]: <https://example.com/r> \"T\"\n";
        let b = parse(md);
        assert_eq!(kinds(md), [("para", "see [guide]".to_string())]);
        assert_eq!(b.defs.len(), 2);
        let spans: Vec<Span> = inline_runs_with("see [guide]", &b.defs)
            .into_iter()
            .map(|r| r.span)
            .collect();
        assert_eq!(
            spans,
            [plain("see "), link("guide", "https://example.com/g")]
        );
        // The words keep the bytes of the first bracket pair, whichever form called on them.
        let line = "[text][ref] and [ref][] and [ref]";
        let runs = inline_runs_with(line, &b.defs);
        assert_eq!(runs[0].at, 1);
        assert_eq!(runs[0].end, 5);
        assert_eq!(
            runs.iter().map(|r| r.span.clone()).collect::<Vec<_>>(),
            [
                link("text", "https://example.com/r"),
                plain(" and "),
                link("ref", "https://example.com/r"),
                plain(" and "),
                link("ref", "https://example.com/r"),
            ]
        );
        // Labels call caseless with their whitespace folded, and no definition means plain brackets.
        let mut defs = HashMap::new();
        defs.insert("foo bar".to_string(), "https://example.com/f".to_string());
        assert_eq!(
            inline_runs_with("[Foo  Bar]", &defs)[0].span,
            link("Foo  Bar", "https://example.com/f")
        );
        assert_eq!(inline_runs_with("a [b] c", &defs)[0].span, plain("a [b] c"));
        // The first definition of a label wins, and inside a paragraph the words are the
        // paragraph's own text rather than a definition.
        let b = parse("[x]: https://one.example\n[x]: https://two.example\n");
        assert_eq!(
            b.defs.get("x").map(String::as_str),
            Some("https://one.example")
        );
        let md = "para\n[x]: https://one.example\n";
        let b = parse(md);
        assert!(b.defs.is_empty());
        assert_eq!(kinds(md), [("para", md.trim_end().to_string())]);
    }

    /// Indent is the list's depth, a number is kept for the reader to print, and a wrapped line
    /// belongs to its item rather than becoming a paragraph of its own.
    #[test]
    fn a_list_item_knows_its_depth_and_whether_it_was_numbered() {
        let md = "- top\n  - nested\n    wrapped under nested\n1. first\n";
        let b = parse(md);
        let got: Vec<(u8, bool)> = b
            .seams
            .iter()
            .map(|s| match s.kind {
                Kind::Item(d, n) => (d, n),
                _ => (9, false),
            })
            .collect();
        assert_eq!(got, [(0, false), (1, false), (0, true)], "three items");
        assert_eq!(b.seams[1].text(md), "  - nested\n    wrapped under nested");
    }

    /// The line of dashes is not a row of the table; it is what tells the row above it that it is the
    /// header, which is the only reason a reader can set it in bold later.
    #[test]
    fn a_table_row_of_dashes_marks_the_row_above_it_the_header() {
        let md = "| a | b |\n| --- | --- |\n| 1 | 2 |\n";
        assert_eq!(
            kinds(md),
            [
                ("head", "| a | b |".to_string()),
                ("row", "| 1 | 2 |".to_string()),
            ]
        );
        // Without the dashes every line is a row and none of them claims to be a header.
        let md = "| a | b |\n| 1 | 2 |\n";
        assert_eq!(
            kinds(md).iter().map(|x| x.0).collect::<Vec<_>>(),
            ["row", "row"]
        );
    }

    /// Every row of a table is set on one shared measure: a wide cell in a late row widens the column
    /// for the header too, and the dashes' colons tell each column where its words sit.
    #[test]
    fn a_tables_columns_are_shared_by_every_row_and_aligned_by_its_dashes() {
        let md = "| a | b |\n| :--- | ---: |\n| 1 | a much wider cell |\n";
        let b = parse(md);
        let head = b.seams.iter().position(|s| s.kind == Kind::Head).unwrap();
        let row = b.seams.iter().position(|s| s.kind == Kind::Row).unwrap();
        let t = b.table_of(head).expect("the header belongs to a table");
        assert_eq!(
            b.table_of(row).unwrap().first,
            t.first,
            "the rows do not share one table"
        );
        assert_eq!(t.aligns, [Align::Left, Align::Right]);
        assert!(
            t.widths[1] >= "a much wider cell".chars().count() as f32,
            "the wide cell did not widen its column: {:?}",
            t.widths
        );
        assert!(t.widths[1] > t.widths[0]);
    }

    /// A blank line ends one table and starts another, so two tables do not share their columns.
    #[test]
    fn a_blank_line_parts_two_tables() {
        let md = "| a |\n| --- |\n| 1 |\n\n| longer header | b |\n| --- | --- |\n| 2 | 3 |\n";
        let b = parse(md);
        assert_eq!(
            b.tables.len(),
            2,
            "the two tables were not parted: {:?}",
            b.tables
        );
        assert!(b.tables[1].widths[0] > b.tables[0].widths[0]);
    }

    /// A fence's block is its content: the reader paints the lines between the marks in a font of
    /// their own, and the marks are the frame rather than the picture.
    #[test]
    fn a_fence_holds_its_lines_and_an_unclosed_one_holds_the_rest() {
        let md = "```rust\nfn a() {}\nfn b() {}\n```\nafter\n";
        assert_eq!(
            kinds(md),
            [
                ("code", "fn a() {}\nfn b() {}".to_string()),
                ("para", "after".to_string()),
            ]
        );
        let md = "before\n```\nnever shut\n";
        assert_eq!(
            kinds(md).last().cloned().unwrap(),
            ("code", "never shut".to_string())
        );
    }

    /// Tildes open a fence as backticks do and shut on their own marks: the same mark, at least as
    /// many of it, alone on the line. A fence of one mark runs through the other, and two marks are
    /// a line of the file's own text rather than the frame of a block.
    #[test]
    fn a_fence_of_tildes_shuts_on_its_own_marks() {
        let md = "~~~sh\nlet a = 1\n```\n~~~\nafter\n";
        assert_eq!(
            kinds(md),
            [
                ("code", "let a = 1\n```".to_string()),
                ("para", "after".to_string()),
            ]
        );
        let md = "````\n~~~\n```` shut\n````\ndone\n";
        assert_eq!(
            kinds(md),
            [
                ("code", "~~~\n```` shut".to_string()),
                ("para", "done".to_string()),
            ]
        );
        let md = "~~\nplain\n";
        assert_eq!(kinds(md), [("para", "~~\nplain".to_string())]);
    }

    #[test]
    fn a_rule_and_a_quote_are_blocks_of_their_own() {
        let md = "> spoken\n\n---\n\nplain\n";
        assert_eq!(
            kinds(md),
            [
                ("quote", "> spoken".to_string()),
                ("rule", "---".to_string()),
                ("para", "plain".to_string()),
            ]
        );
    }

    /// Three of a mark make the division and so do forty, with or without the spaces between them,
    /// which is what a plain-text file's line of dashes is written for. A shorter run, a line that
    /// holds a word, and a run of two marks mixed together stay words of the file's own.
    #[test]
    fn a_line_of_marks_divides_the_document_whatever_its_length() {
        let md = "a\n\n----\n\n*  *  *\n\n___\n\n- - -\n\n--\n\n-+-\n\n--- a\n\n== =\n";
        let got: Vec<&str> = kinds(md).iter().map(|(k, _)| *k).collect();
        assert_eq!(
            got,
            ["para", "rule", "rule", "rule", "rule", "para", "para", "para", "para",]
        );
    }

    fn plain(words: &str) -> Span {
        Span {
            words: words.into(),
            style: Styles(0),
            kind: SpanKind::Text,
        }
    }

    fn styled(words: &str, bits: u8) -> Span {
        Span {
            words: words.into(),
            style: Styles(bits),
            kind: SpanKind::Text,
        }
    }

    fn link(words: &str, url: &str) -> Span {
        Span {
            words: words.into(),
            style: Styles(0),
            kind: SpanKind::Link(url.into()),
        }
    }

    fn code(words: &str) -> Span {
        Span {
            words: words.into(),
            style: Styles(0),
            kind: SpanKind::Code,
        }
    }

    fn image(words: &str, src: &str) -> Span {
        Span {
            words: words.into(),
            style: Styles(0),
            kind: SpanKind::Image(src.into()),
        }
    }

    fn struck(mut span: Span) -> Span {
        span.style = Styles(span.style.0 | Styles::STRIKE);
        span
    }

    #[test]
    fn inline_marks_the_words_a_reader_sets_apart() {
        assert_eq!(
            inline("see **bold** and *italic* and `x` now"),
            [
                plain("see "),
                styled("bold", Styles::STRONG),
                plain(" and "),
                styled("italic", Styles::EM),
                plain(" and "),
                code("x"),
                plain(" now"),
            ]
        );
        assert_eq!(
            inline("<https://a.example> and https://b.example/x, done"),
            [
                link("https://a.example", "https://a.example"),
                plain(" and "),
                link("https://b.example/x", "https://b.example/x"),
                plain(", done"),
            ]
        );
        // An escape is the file's own character, an image keeps the words written for it, a name
        // spelled with underscores stays a name, and arithmetic that pairs stars is left alone.
        assert_eq!(inline(r"\*literal\*"), [plain("*literal*")]);
        assert_eq!(
            inline("![alt](/x.png)tail"),
            [image("alt", "/x.png"), plain("tail")]
        );
        // A picture nobody wrote words for is read out by the address it stands at.
        assert_eq!(
            inline("a ![](https://x/y.png) b"),
            [
                plain("a "),
                image("https://x/y.png", "https://x/y.png"),
                plain(" b"),
            ]
        );
        assert_eq!(
            inline("parse_notes(x) and _set_ up"),
            [
                plain("parse_notes(x) and "),
                styled("set", Styles::EM),
                plain(" up"),
            ]
        );
        assert_eq!(inline("2 * 3 * 4"), [plain("2 * 3 * 4")]);
        assert_eq!(inline("snake_case_name"), [plain("snake_case_name")]);
        assert_eq!(
            inline("*one* and *two*"),
            [
                styled("one", Styles::EM),
                plain(" and "),
                styled("two", Styles::EM),
            ]
        );
    }

    /// Styles nest: a word carries every pair it stands inside, and a pair that only half-matches
    /// leaves the rest of its marks as the file's own text (CommonMark's flanking and rule of three).
    #[test]
    fn styles_nest_and_odd_marks_stay_the_files_own() {
        assert_eq!(
            inline("*italic **and bold** text*"),
            [
                styled("italic ", Styles::EM),
                styled("and bold", Styles::EM | Styles::STRONG),
                styled(" text", Styles::EM),
            ]
        );
        assert_eq!(
            inline("**foo *bar* baz**"),
            [
                styled("foo ", Styles::STRONG),
                styled("bar", Styles::STRONG | Styles::EM),
                styled(" baz", Styles::STRONG),
            ]
        );
        assert_eq!(
            inline("***foo***"),
            [styled("foo", Styles::STRONG | Styles::EM)]
        );
        assert_eq!(
            inline("foo***bar***baz"),
            [
                plain("foo"),
                styled("bar", Styles::STRONG | Styles::EM),
                plain("baz"),
            ]
        );
        assert_eq!(
            inline("*foo **bar***"),
            [
                styled("foo ", Styles::EM),
                styled("bar", Styles::EM | Styles::STRONG),
            ]
        );
        // The rule of three: the two stars cannot pair across the one, so they stay written.
        assert_eq!(inline("*foo**bar*"), [styled("foo**bar", Styles::EM)]);
        // A star pairs inside a word; an underscore and a tilde do not.
        assert_eq!(
            inline("foo*bar*"),
            [plain("foo"), styled("bar", Styles::EM)]
        );
        assert_eq!(inline("foo_bar_"), [plain("foo_bar_")]);
        assert_eq!(inline("a~~b~~c"), [plain("a~~b~~c")]);
        // A mark with nothing after it or before it opens or shuts nothing.
        assert_eq!(inline("a * foo bar*"), [plain("a * foo bar*")]);
        assert_eq!(inline("*foo bar *"), [plain("*foo bar *")]);
        // An opener only half taken leaves its other mark standing as text.
        assert_eq!(inline("**foo*"), [plain("*"), styled("foo", Styles::EM)]);
    }

    #[test]
    fn an_email_address_is_a_link_to_its_own_mailbox() {
        assert_eq!(
            inline("write to <ops@verilume.example> now"),
            [
                plain("write to "),
                link("ops@verilume.example", "mailto:ops@verilume.example"),
                plain(" now"),
            ]
        );
        assert_eq!(
            inline("reach press@verilume.example, or mailto:desk@verilume.example."),
            [
                plain("reach "),
                link("press@verilume.example", "mailto:press@verilume.example"),
                plain(", or "),
                link(
                    "mailto:desk@verilume.example",
                    "mailto:desk@verilume.example"
                ),
                plain("."),
            ]
        );
        assert_eq!(
            inline("<mailto:desk@verilume.example> and <https://x.example/a>"),
            [
                link(
                    "mailto:desk@verilume.example",
                    "mailto:desk@verilume.example"
                ),
                plain(" and "),
                link("https://x.example/a", "https://x.example/a"),
            ]
        );
        // An address written inside a URL is the URL's own, not a mailbox of its own.
        assert_eq!(
            inline("https://user@host.example/x"),
            [link(
                "https://user@host.example/x",
                "https://user@host.example/x"
            )]
        );
        // What is not an address stays words: no host dot, an empty name, an underscore in the
        // host, a host label opening on a hyphen, and a last label that names nothing.
        for plain_text in [
            "foo@bar",
            "<@verilume.example>",
            "foo@big_text.example",
            "foo@-verilume.example",
            "foo@verilume.e1",
        ] {
            assert_eq!(inline(plain_text), [plain(plain_text)], "{plain_text}");
        }
    }

    #[test]
    fn a_bare_www_address_links_over_https() {
        assert_eq!(
            inline("get it from www.verilume.example now"),
            [
                plain("get it from "),
                link("www.verilume.example", "https://www.verilume.example"),
                plain(" now"),
            ]
        );
        // The words keep the `www.` the author wrote and the click takes the `https://` a browser
        // needs. A path, a query and a fragment belong to the address, and the full stop that ends
        // the sentence does not.
        assert_eq!(
            inline("see www.verilume.example/dl?to=1#zip, then www.x.example:8080/a."),
            [
                plain("see "),
                link(
                    "www.verilume.example/dl?to=1#zip",
                    "https://www.verilume.example/dl?to=1#zip"
                ),
                plain(", then "),
                link("www.x.example:8080/a", "https://www.x.example:8080/a"),
                plain("."),
            ]
        );
        // What is not an address of its own stays words: a name hung off a longer one, a host with
        // nothing to name it, one written inside brackets, and a path that merely reads like both.
        for plain_text in [
            "xwww.verilume.example",
            "<www.verilume.example>",
            "www.example",
            "www.",
            "src/www/index.html",
        ] {
            assert_eq!(inline(plain_text), [plain(plain_text)], "{plain_text}");
        }
    }

    #[test]
    fn words_held_by_a_pair_of_tildes_are_struck() {
        assert_eq!(
            inline("the ~~old width~~ and ~~**gone**~~ stay"),
            [
                plain("the "),
                styled("old width", Styles::STRIKE),
                plain(" and "),
                styled("gone", Styles::STRIKE | Styles::STRONG),
                plain(" stay"),
            ]
        );
        // A link and a span of code inside the pair keep what they are and carry the strike with
        // them: a word a click reaches is still a word a click reaches, struck.
        assert_eq!(
            inline("~~see [the notes](/n) in `src/x.rs`~~"),
            [
                styled("see ", Styles::STRIKE),
                struck(link("the notes", "/n")),
                styled(" in ", Styles::STRIKE),
                struck(code("src/x.rs")),
            ]
        );
        // Nothing is struck without the half that shuts the pair, so a file writing its own tildes
        // — a home path, a run of them, one pair with no end — keeps every character it wrote.
        for plain_text in ["no ~~pair here", "~/dev and ~one", "~~~", "~~", "a~~b"] {
            assert_eq!(inline(plain_text), [plain(plain_text)], "{plain_text}");
        }
        // An empty pair holds no word to strike, so the tildes are the file's own.
        assert_eq!(inline("x ~~~~ y"), [plain("x ~~~~ y")]);
    }

    /// A span of code is shut by a run of backticks of the same length as the one that opened it,
    /// so it may hold backticks of its own; one space is taken off each end when both ends wrote
    /// one and the span is not nothing but spaces.
    #[test]
    fn a_code_span_may_hold_backticks_of_its_own() {
        assert_eq!(inline("``a ` b``"), [code("a ` b")]);
        assert_eq!(inline("`` a ` b ``"), [code("a ` b")]);
        assert_eq!(inline("`a``b`"), [code("a``b")]);
        assert_eq!(inline("`` ``"), [code(" ")]);
        // A fence with no half of its own length is the file's own text.
        assert_eq!(inline("``a`"), [plain("``a`")]);
        assert_eq!(inline("a `` b"), [plain("a `` b")]);
        // The bytes a stripped span stands at leave the stripped spaces out, so its words still
        // answer with the bytes they were written at.
        let runs = inline_runs("`` a ` b ``");
        assert_eq!((runs[0].at, runs[0].end), (3, 8));
        assert_eq!(runs[0].span.text(), "a ` b");
    }

    /// A line ends its own visual line with a backslash or two spaces at its end; the break shows
    /// no words and stands over the bytes that wrote it.
    #[test]
    fn a_line_may_end_its_own_visual_line() {
        let runs = inline_runs("one  ");
        let last = runs.last().unwrap();
        assert_eq!(last.span.kind, SpanKind::Break);
        assert_eq!((last.at, last.end), (3, 5));
        assert_eq!(last.span.text(), "");
        let runs = inline_runs("one\\");
        let last = runs.last().unwrap();
        assert_eq!(last.span.kind, SpanKind::Break);
        assert_eq!((last.at, last.end), (3, 4));
        // One trailing space is the file's own, and a backslash before punctuation is an escape.
        assert_eq!(inline("one "), [plain("one ")]);
        assert_eq!(inline("a\\*b"), [plain("a*b")]);
        assert_eq!(inline("a \\ b"), [plain("a \\ b")]);
    }

    /// The bytes a run was read from hold its words and, between them, only the markup the run
    /// says it left out, so walking its own characters over them lands each one on the character
    /// it shows.
    #[test]
    fn a_run_stands_at_the_bytes_its_words_were_read_from() {
        let lines = [
            "see **bold** and *italic* and `x` now",
            "<https://a.example> and https://b.example/x, done",
            r"\*literal\* and a [**label** with `code`](/u) tail",
            "a ![alt](/x.png) b and c",
            "![](https://x/y.png) and a bare ![](b.png) tail",
            r#"a ![](/x.png "the title") and ![alt](/y.png "another") b"#,
            "2 * 3 * 4 and snake_case_name and _em_",
            "a lone \\ backslash and `a\\b` stay put",
            "write <ops@verilume.example> or press@verilume.example, \
             or mailto:desk@verilume.example.",
            "the ~~old width~~ and ~~**gone**~~ and ~~no [pair](/u) in `src/x.rs`~~ stay",
            "get www.verilume.example/dl?to=1#zip and see [a](/b) and www.example plain",
            "*italic **and bold** text* and ~~gone **bold** gone~~ and ***foo***",
            "`` a ` b `` and `x` and ``a``b``",
        ];
        for s in lines {
            let runs = inline_runs(s);
            assert!(!runs.is_empty(), "{s:?} leaves nothing to stand on");
            let mut after = 0;
            for r in &runs {
                assert!(r.at <= r.end && r.at >= after, "{s:?} overlaps");
                after = r.end;
                let slice = &s[r.at..r.end];
                let words = r.span.text();
                let n = words.chars().count();
                for k in 0..n {
                    let at = shown_byte(slice, k, r.marks());
                    let got = slice[at..].chars().next();
                    assert_eq!(got, words.chars().nth(k), "{k} of {words:?} in {s:?}");
                    // The way back is the walk a mark takes: a byte answers with its character.
                    assert_eq!(shown_char(slice, at, r.marks()), k, "{k} of {words:?}");
                }
                assert_eq!(
                    shown_byte(slice, n, r.marks()),
                    slice.len(),
                    "{words:?} of {s:?}"
                );
                assert_eq!(
                    shown_char(slice, slice.len(), r.marks()),
                    n,
                    "{words:?} of {s:?}"
                );
            }
            assert!(after <= s.len(), "{s:?} reaches past the line");
        }
        // Where a run begins and ends is the file's own counting, the markup between left out.
        assert_eq!(
            inline_runs("**bold** and [a link](/u)")
                .iter()
                .map(|r| (r.at, r.end))
                .collect::<Vec<_>>(),
            [(2, 6), (8, 13), (14, 20)]
        );
        // A picture with no words of its own is read out by its address, which is the first thing
        // written in the parentheses and stays put when a title is written after it.
        assert_eq!(
            inline_runs("![](/x.png \"a title\")")
                .iter()
                .map(|r| (r.at, r.end, r.span.text().to_string()))
                .collect::<Vec<_>>(),
            [(4, 10, "/x.png".to_string())]
        );
    }

    /// The way a mark comes: a byte in the middle of the markup answers with the character that
    /// markup stands at, and a byte past a run's last word answers with all of its words, which is
    /// what leaves nothing painted over.
    #[test]
    fn a_byte_inside_the_markup_answers_with_the_character_it_hid() {
        // `\*x\*` shows three characters and hides two bytes of their own.
        let s = r"\*x\*";
        assert_eq!(shown_char(s, 0, Marks::Escape), 0);
        assert_eq!(shown_char(s, 2, Marks::Escape), 1);
        assert_eq!(shown_char(s, 3, Marks::Escape), 2);
        assert_eq!(shown_char(s, 5, Marks::Escape), 3);
        // A plain word counts its characters, and a byte it never held gives them all.
        assert_eq!(shown_char("bold", 2, Marks::None), 2);
        assert_eq!(shown_char("bold", 9, Marks::None), 4);
    }

    /// The ranges are the file's bytes, so a block is read back out of the file instead of the pass
    /// keeping a copy of anything, and no two of them overlap.
    #[test]
    fn the_ranges_read_back_the_text_they_came_from() {
        let md = "# T\n\ntext\n- one\n\n```\ncode\n```\n";
        let b = parse(md);
        let joined: String = b
            .seams
            .iter()
            .map(|s| format!("[{}]", s.text(md)))
            .collect();
        assert_eq!(joined, "[# T][text][- one][code]");
        for w in b.seams.windows(2) {
            assert!(w[0].end <= w[1].start, "two blocks cover the same bytes");
        }
    }

    /// The file path is the same pass as the string path: the blocks it hands out are the file's own
    /// bytes, and a file written two bytes a character finds the same blocks in the same order, which
    /// is what lets the reader cut a block out of the file instead of out of a copy of it.
    #[test]
    fn a_file_scans_to_the_same_blocks_as_the_same_text_in_a_string() {
        let md = "# T\n\n| a | b |\n| --- | --- |\n| 1 | 2 |\n\n- x\n  wrapped\n\n```\nc\n```\n";
        let want = shape(&parse(md), md.as_bytes(), Codec::utf8());
        let got = shape(
            &scan_of(md.as_bytes(), Codec::utf8()),
            md.as_bytes(),
            Codec::utf8(),
        );
        assert_eq!(got, want);
        let mut wide = Vec::new();
        for u in md.encode_utf16() {
            wide.extend(u.to_le_bytes());
        }
        let codec = Codec::new(Encoding::Utf16Le, NlByte::Lf, 0);
        let got = shape(&scan_of(&wide, codec), &wide, codec);
        assert_eq!(got, want);
    }

    #[test]
    fn the_index_answers_where_a_pane_starts_and_where_a_line_lands() {
        let md = "para one\n\n# Head\n\nlast\n";
        let b = parse(md);
        assert_eq!(b.at(0), Some(0));
        // The blank run between blocks answers the block after it, so a scroll position always has
        // something to show.
        assert_eq!(b.at(9), Some(1));
        assert_eq!(b.at(b.seams[2].start), Some(2));
        assert_eq!(b.at(10_000), None);
        assert_eq!(parse("").seams.len(), 0);
    }
}
