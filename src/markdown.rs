//! Markdown read as blocks instead of as lines: where a heading starts, how far a fence runs, which
//! lines are one list item and which are one row of a table. The pass keeps byte ranges rather than
//! text, because the file may be ten gigabytes and the reader paints only the blocks in view — the
//! words inside a block are gathered when it is drawn, which is what lets a file that size open as
//! quickly as an empty one.

use std::borrow::Cow;
use std::io;

use crate::encoding::Codec;
use crate::jobs::{CancelToken, Progress, Throttle};
use crate::limits::Skips;
use crate::lines::LineReader;
use crate::text::TextBuf;

/// Most blocks tracked in one file. Past this the pass stops where it had got to, which the reader
/// says out loud rather than drawing a pane that lies about the end of the file.
pub const BLOCKS_MAX: usize = 1_000_000;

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

/// The blocks of a file, in the order they were read, none of them overlapping another.
#[derive(Clone, Debug, Default)]
pub struct Blocks {
    pub seams: Vec<Seam>,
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
            } else {
                self.seam(start, end, Kind::Row);
            }
        } else if t.starts_with('>') {
            self.continue_or(start, end, Kind::Quote);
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
        if self.out.seams.len() < BLOCKS_MAX {
            self.out.seams.push(s);
        } else {
            self.out.capped = true;
            self.out.skipped += 1;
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

/// A run of text between markup: the words of a block, one style across all of them.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Span {
    Text(String),
    Strong(String),
    /// Words set in italics, with `*one star*` or `_one underscore_`.
    Em(String),
    /// Words struck through with `~~two tildes~~`, which is what a file writes for text that no
    /// longer holds. A pair with no closing half is the file's own punctuation and stays plain.
    Strike(String),
    Code(String),
    /// Label and URL.
    Link(String, String),
}

impl Span {
    /// The words a span shows, whatever else it is styled as.
    pub fn text(&self) -> &str {
        match self {
            Span::Text(s)
            | Span::Strong(s)
            | Span::Em(s)
            | Span::Strike(s)
            | Span::Code(s)
            | Span::Link(s, _) => s,
        }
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
        match &self.span {
            Span::Code(_) => Marks::None,
            Span::Link(_, _) => Marks::Label,
            _ => Marks::Escape,
        }
    }
}

/// A line of text into its spans, which is what the reader paints with: `**bold**`, `*italic*`,
/// `~~struck~~`, `` `code` ``, `[label](url)`, `<url>`, bare URLs and `www.` addresses and the
/// email addresses written on their own, and `\*` for a file's own punctuation.
pub fn inline(s: &str) -> Vec<Span> {
    inline_runs(s).into_iter().map(|r| r.span).collect()
}

/// A line of text into its runs, each with the bytes of the line its words were written across. A
/// picture has no picture to show, so it leaves the words it was written with standing over its own
/// bytes, and a run's bytes hold none of the markup around it.
pub fn inline_runs(s: &str) -> Vec<Run> {
    let mut out = Vec::new();
    let mut text = String::new();
    let mut from: Option<usize> = None;
    let mut strong = false;
    let mut em = false;
    let flush = |text: &mut String,
                 out: &mut Vec<Run>,
                 from: &mut Option<usize>,
                 end: usize,
                 strong: bool,
                 em: bool| {
        if text.is_empty() {
            return;
        }
        let t = std::mem::take(text);
        let at = from.take().unwrap_or(end);
        out.push(Run {
            at,
            end,
            span: if strong {
                Span::Strong(t)
            } else if em {
                Span::Em(t)
            } else {
                Span::Text(t)
            },
        });
    };
    let mut i = 0;
    while i < s.len() {
        let rest = &s[i..];
        let before = s.get(..i).and_then(|b| b.chars().next_back());
        if let Some(c) = rest
            .strip_prefix('\\')
            .and_then(|r| r.chars().next())
            .filter(char::is_ascii_punctuation)
        {
            text.push(c);
            from.get_or_insert(i);
            i += 2;
        } else if rest.starts_with("**") {
            flush(&mut text, &mut out, &mut from, i, strong, em);
            strong = !strong;
            i += 2;
        } else if let Some(len) = rest
            .strip_prefix("~~")
            .and_then(|r| r.find("~~"))
            .filter(|len| *len > 0)
        {
            // The words a pair of tildes holds are read as they were written and then struck, so
            // `~~**gone**~~` shows one struck word rather than a line of stars. A link and a span
            // of code keep what they are: a click and a font of fixed width matter more here than
            // the line drawn through them.
            flush(&mut text, &mut out, &mut from, i, strong, em);
            let words = &s[i + 2..i + 2 + len];
            for mut run in inline_runs(words) {
                run.at += i + 2;
                run.end += i + 2;
                run.span = match run.span {
                    Span::Text(t) | Span::Strong(t) | Span::Em(t) => Span::Strike(t),
                    other => other,
                };
                out.push(run);
            }
            i += len + 4;
        } else if let Some(end) = rest.strip_prefix('`').and_then(|r| r.find('`')) {
            flush(&mut text, &mut out, &mut from, i, strong, em);
            out.push(Run {
                at: i + 1,
                end: i + 1 + end,
                span: Span::Code(rest[1..1 + end].to_string()),
            });
            i += end + 2;
        } else if let Some((label, url, len)) = rest.strip_prefix('!').and_then(link_at) {
            // A pane of text has no picture to show, so the image is left by the words it was
            // written with, under the address the picture stands at. Words written for no image
            // are nothing to show, so its address is read out in their place instead.
            flush(&mut text, &mut out, &mut from, i, strong, em);
            let words = i + 2;
            // The address is the first thing written inside the parentheses, which is where it
            // still stands when a title was written after it.
            let address = i + label.len() + 4;
            let (at, end, shown) = if label.is_empty() {
                (address, address + url.len(), url.to_string())
            } else {
                (
                    words,
                    words + label.len(),
                    label.replace("**", "").replace('`', ""),
                )
            };
            out.push(Run {
                at,
                end,
                span: Span::Link(shown, url.to_string()),
            });
            i += 1 + len;
        } else if let Some((label, url, len)) = link_at(rest) {
            flush(&mut text, &mut out, &mut from, i, strong, em);
            out.push(Run {
                at: i + 1,
                end: i + 1 + label.len(),
                span: Span::Link(label.replace("**", "").replace('`', ""), url.to_string()),
            });
            i += len;
        } else if let Some((shown, url, end)) = rest.strip_prefix('<').and_then(angle_link) {
            flush(&mut text, &mut out, &mut from, i, strong, em);
            out.push(Run {
                at: i + 1,
                end: i + 1 + end,
                span: Span::Link(shown, url),
            });
            i += end + 2;
        } else if rest.starts_with("https://") || rest.starts_with("http://") {
            let end = rest
                .find(|c: char| c.is_whitespace() || matches!(c, ')' | '>' | '<'))
                .unwrap_or(rest.len());
            let url = rest[..end].trim_end_matches(['.', ',', ';', ':', '!', '?']);
            flush(&mut text, &mut out, &mut from, i, strong, em);
            out.push(Run {
                at: i,
                end: i + url.len(),
                span: Span::Link(url.to_string(), url.to_string()),
            });
            i += url.len();
        } else if let Some(len) = www_at(rest).filter(|_| !before.is_some_and(in_word)) {
            // An address written without its scheme is how a file lists a download page, so it is a
            // link as well: the words keep the `www.` the author wrote and the click takes the
            // `https://` a browser needs. A name standing hard against a letter or inside brackets
            // is the file talking about an address rather than pointing at one, so it stays put.
            flush(&mut text, &mut out, &mut from, i, strong, em);
            let words = &rest[..len];
            let url = format!("https://{words}");
            out.push(Run {
                at: i,
                end: i + len,
                span: Span::Link(words.to_string(), url),
            });
            i += len;
        } else if let Some((mail, len)) = rest.strip_prefix("mailto:").and_then(email_at) {
            flush(&mut text, &mut out, &mut from, i, strong, em);
            let url = format!("mailto:{mail}");
            out.push(Run {
                at: i,
                end: i + 7 + len,
                span: Span::Link(url.clone(), url),
            });
            i += 7 + len;
        } else if let Some((mail, len)) = email_at(rest) {
            flush(&mut text, &mut out, &mut from, i, strong, em);
            out.push(Run {
                at: i,
                end: i + len,
                span: Span::Link(mail.to_string(), format!("mailto:{mail}")),
            });
            i += len;
        } else if emphasis(rest, before, !em) {
            flush(&mut text, &mut out, &mut from, i, strong, em);
            em = !em;
            i += 1;
        } else {
            let c = rest.chars().next().unwrap_or(' ');
            text.push(c);
            from.get_or_insert(i);
            i += c.len_utf8();
        }
    }
    flush(&mut text, &mut out, &mut from, s.len(), strong, em);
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

/// Whether the run starts on a marker that opens or shuts italics. An underscore in the middle of a
/// word is the word's own, which is why `snake_case` survives untouched; a star is keener, since
/// nothing but markup writes one inside a word. An opening marker has to hold on to the word it
/// starts and an unpaired marker is left as text, so a line about `2 * 3 * 4` keeps its arithmetic.
fn emphasis(rest: &str, before: Option<char>, opening: bool) -> bool {
    let m = match rest.as_bytes().first() {
        Some(b'*') => '*',
        Some(b'_') => '_',
        _ => return false,
    };
    let after = &rest[1..];
    if opening {
        (m == '*' || !before.is_some_and(|c| c.is_alphanumeric()))
            && !after.starts_with(m)
            && !after.starts_with(' ')
            && after.contains(m)
    } else {
        let next = after.chars().next();
        before.is_some_and(|c| !c.is_whitespace() && c != m)
            && (m == '*' || !next.is_some_and(|c| c.is_alphanumeric()))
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

    #[test]
    fn inline_marks_the_words_a_reader_sets_apart() {
        assert_eq!(
            inline("see **bold** and *italic* and `x` now"),
            [
                Span::Text("see ".into()),
                Span::Strong("bold".into()),
                Span::Text(" and ".into()),
                Span::Em("italic".into()),
                Span::Text(" and ".into()),
                Span::Code("x".into()),
                Span::Text(" now".into()),
            ]
        );
        assert_eq!(
            inline("<https://a.example> and https://b.example/x, done"),
            [
                Span::Link("https://a.example".into(), "https://a.example".into()),
                Span::Text(" and ".into()),
                Span::Link("https://b.example/x".into(), "https://b.example/x".into()),
                Span::Text(", done".into()),
            ]
        );
        // An escape is the file's own character, an image keeps the words written for it, a name
        // spelled with underscores stays a name, and arithmetic that pairs stars is left alone.
        assert_eq!(inline(r"\*literal\*"), [Span::Text("*literal*".into())]);
        assert_eq!(
            inline("![alt](/x.png)tail"),
            [
                Span::Link("alt".into(), "/x.png".into()),
                Span::Text("tail".into()),
            ]
        );
        // A picture nobody wrote words for is read out by the address it stands at.
        assert_eq!(
            inline("a ![](https://x/y.png) b"),
            [
                Span::Text("a ".into()),
                Span::Link("https://x/y.png".into(), "https://x/y.png".into()),
                Span::Text(" b".into()),
            ]
        );
        assert_eq!(
            inline("parse_notes(x) and _set_ up"),
            [
                Span::Text("parse_notes(x) and ".into()),
                Span::Em("set".into()),
                Span::Text(" up".into()),
            ]
        );
        assert_eq!(inline("2 * 3 * 4"), [Span::Text("2 * 3 * 4".into())]);
        assert_eq!(
            inline("snake_case_name"),
            [Span::Text("snake_case_name".into())]
        );
        assert_eq!(
            inline("*one* and *two*"),
            [
                Span::Em("one".into()),
                Span::Text(" and ".into()),
                Span::Em("two".into()),
            ]
        );
    }

    #[test]
    fn an_email_address_is_a_link_to_its_own_mailbox() {
        assert_eq!(
            inline("write to <ops@verilume.example> now"),
            [
                Span::Text("write to ".into()),
                Span::Link(
                    "ops@verilume.example".into(),
                    "mailto:ops@verilume.example".into()
                ),
                Span::Text(" now".into()),
            ]
        );
        assert_eq!(
            inline("reach press@verilume.example, or mailto:desk@verilume.example."),
            [
                Span::Text("reach ".into()),
                Span::Link(
                    "press@verilume.example".into(),
                    "mailto:press@verilume.example".into()
                ),
                Span::Text(", or ".into()),
                Span::Link(
                    "mailto:desk@verilume.example".into(),
                    "mailto:desk@verilume.example".into()
                ),
                Span::Text(".".into()),
            ]
        );
        assert_eq!(
            inline("<mailto:desk@verilume.example> and <https://x.example/a>"),
            [
                Span::Link(
                    "mailto:desk@verilume.example".into(),
                    "mailto:desk@verilume.example".into()
                ),
                Span::Text(" and ".into()),
                Span::Link("https://x.example/a".into(), "https://x.example/a".into()),
            ]
        );
        // An address written inside a URL is the URL's own, not a mailbox of its own.
        assert_eq!(
            inline("https://user@host.example/x"),
            [Span::Link(
                "https://user@host.example/x".into(),
                "https://user@host.example/x".into()
            )]
        );
        // What is not an address stays words: no host dot, an empty name, an underscore in the
        // host, a host label opening on a hyphen, and a last label that names nothing.
        for plain in [
            "foo@bar",
            "<@verilume.example>",
            "foo@big_text.example",
            "foo@-verilume.example",
            "foo@verilume.e1",
        ] {
            assert_eq!(inline(plain), [Span::Text(plain.into())], "{plain}");
        }
    }

    #[test]
    fn a_bare_www_address_links_over_https() {
        assert_eq!(
            inline("get it from www.verilume.example now"),
            [
                Span::Text("get it from ".into()),
                Span::Link(
                    "www.verilume.example".into(),
                    "https://www.verilume.example".into()
                ),
                Span::Text(" now".into()),
            ]
        );
        // The words keep the `www.` the author wrote and the click takes the `https://` a browser
        // needs. A path, a query and a fragment belong to the address, and the full stop that ends
        // the sentence does not.
        assert_eq!(
            inline("see www.verilume.example/dl?to=1#zip, then www.x.example:8080/a."),
            [
                Span::Text("see ".into()),
                Span::Link(
                    "www.verilume.example/dl?to=1#zip".into(),
                    "https://www.verilume.example/dl?to=1#zip".into()
                ),
                Span::Text(", then ".into()),
                Span::Link(
                    "www.x.example:8080/a".into(),
                    "https://www.x.example:8080/a".into(),
                ),
                Span::Text(".".into()),
            ]
        );
        // What is not an address of its own stays words: a name hung off a longer one, a host with
        // nothing to name it, one written inside brackets, and a path that merely reads like both.
        for plain in [
            "xwww.verilume.example",
            "<www.verilume.example>",
            "www.example",
            "www.",
            "src/www/index.html",
        ] {
            assert_eq!(inline(plain), [Span::Text(plain.into())], "{plain}");
        }
    }

    #[test]
    fn words_held_by_a_pair_of_tildes_are_struck() {
        assert_eq!(
            inline("the ~~old width~~ and ~~**gone**~~ stay"),
            [
                Span::Text("the ".into()),
                Span::Strike("old width".into()),
                Span::Text(" and ".into()),
                Span::Strike("gone".into()),
                Span::Text(" stay".into()),
            ]
        );
        // A link and a span of code inside the pair are kept as they are, and only the words about
        // them are struck: a word a click reaches is worth more to a reader than the line drawn
        // through it.
        assert_eq!(
            inline("~~see [the notes](/n) in `src/x.rs`~~"),
            [
                Span::Strike("see ".into()),
                Span::Link("the notes".into(), "/n".into()),
                Span::Strike(" in ".into()),
                Span::Code("src/x.rs".into()),
            ]
        );
        // Nothing is struck without the half that shuts the pair, so a file writing its own tildes
        // — a home path, a run of them, one pair with no end — keeps every character it wrote.
        for plain in ["no ~~pair here", "~/dev and ~one", "~~~", "~~", "a~~b"] {
            assert_eq!(inline(plain), [Span::Text(plain.into())], "{plain}");
        }
        // An empty pair holds no word to strike, so the tildes are the file's own.
        assert_eq!(inline("x ~~~~ y"), [Span::Text("x ~~~~ y".into())]);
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
