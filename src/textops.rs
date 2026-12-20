//! Text operations on a selection: sorting and de-duplicating lines, changing case, trimming,
//! converting indentation, and re-formatting JSON. They work on decoded text and keep the
//! text's own line breaks; the caller applies the result as one undoable edit, or, for a
//! document of any size, [`text_op_to`] streams it to a file.

use std::collections::HashSet;
use std::io::{self, Write};
use std::ops::Range;

use crate::encoding::Codec;
use crate::jobs::{CancelToken, Progress};
use crate::text::TextBuf;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Op {
    SortAsc,
    SortDesc,
    /// By the number at the start of each line (lines without one go last, in order).
    SortNumeric,
    /// By the count of characters in each line, the shortest first, the way EmEditor's sort dialog
    /// offers length and the sort extensions of VS Code came to be its most installed key.
    SortLenAsc,
    /// The same key flipped, the longest line first.
    SortLenDesc,
    Reverse,
    /// Removes repeated lines, keeping the first of each.
    Unique,
    Upper,
    Lower,
    /// Each word's first letter upper and the rest lower, the title casing Multi-Rename offers.
    TitleCase,
    /// Upper goes lower and lower goes upper, the letter by letter swap of UltraEdit's Convert.
    ToggleCase,
    /// Renumber the first number of each line as a rising series from the first line's own:
    /// the column editor's increment of EmEditor and UltraEdit, one pass over the text.
    FillNumbers,
    /// Lines that hold nothing, or only spaces and tabs: UltraEdit's Delete Blank Lines.
    DropBlankLines,
    /// All lines at once into one, a single space standing where each break was: the merge of
    /// Notepad++ and UltraEdit that unwraps the paragraph a PDF paste broke every 80 characters.
    MergeLines,
    TrimTrailing,
    /// ANSI escape sequences: the colour a log was written with, and the junk it leaves as text.
    StripAnsi,
    TabsToSpaces,
    /// Leading spaces only (indentation).
    SpacesToTabs,
    JsonPretty,
    JsonMinify,
    /// Each line once with how many times it occurs, most frequent first (opens a new table).
    CountDuplicates,
    /// Each word once with how many times it occurs, most frequent first (opens a new table).
    CountWords,
    B64Decode,
    B64Encode,
    UrlDecode,
    UrlEncode,
    HexDecode,
    HexEncode,
    HtmlUnescape,
    HtmlEscape,
    JsonUnescape,
    JsonEscape,
}

impl Op {
    pub const ALL: [Op; 32] = [
        Op::SortAsc,
        Op::SortDesc,
        Op::SortNumeric,
        Op::SortLenAsc,
        Op::SortLenDesc,
        Op::Reverse,
        Op::Unique,
        Op::CountDuplicates,
        Op::CountWords,
        Op::Upper,
        Op::Lower,
        Op::TitleCase,
        Op::ToggleCase,
        Op::FillNumbers,
        Op::DropBlankLines,
        Op::MergeLines,
        Op::TrimTrailing,
        Op::StripAnsi,
        Op::TabsToSpaces,
        Op::SpacesToTabs,
        Op::JsonPretty,
        Op::JsonMinify,
        Op::B64Decode,
        Op::B64Encode,
        Op::UrlDecode,
        Op::UrlEncode,
        Op::HexDecode,
        Op::HexEncode,
        Op::HtmlUnescape,
        Op::HtmlEscape,
        Op::JsonUnescape,
        Op::JsonEscape,
    ];

    pub fn name(self) -> &'static str {
        match self {
            Op::SortAsc => "Sort lines A → Z",
            Op::SortDesc => "Sort lines Z → A",
            Op::SortNumeric => "Sort lines by number",
            Op::SortLenAsc => "Sort lines short → long",
            Op::SortLenDesc => "Sort lines long → short",
            Op::Reverse => "Reverse line order",
            Op::Unique => "Remove duplicate lines",
            Op::CountDuplicates => "Count duplicate lines…",
            Op::CountWords => "Count words…",
            Op::Upper => "UPPERCASE",
            Op::Lower => "lowercase",
            Op::TitleCase => "Capitalise words",
            Op::ToggleCase => "Toggle case",
            Op::FillNumbers => "Renumber lines 1, 2, 3…",
            Op::DropBlankLines => "Remove blank lines",
            Op::MergeLines => "Merge lines",
            Op::TrimTrailing => "Trim trailing whitespace",
            Op::StripAnsi => "Strip ANSI escapes",
            Op::TabsToSpaces => "Tabs to spaces",
            Op::SpacesToTabs => "Indentation spaces to tabs",
            Op::JsonPretty => "Format JSON (pretty)",
            Op::JsonMinify => "Minify JSON",
            Op::B64Decode => "Base64 decode",
            Op::B64Encode => "Base64 encode",
            Op::UrlDecode => "URL decode",
            Op::UrlEncode => "URL encode",
            Op::HexDecode => "Hex decode",
            Op::HexEncode => "Hex encode",
            Op::HtmlUnescape => "HTML unescape",
            Op::HtmlEscape => "HTML escape",
            Op::JsonUnescape => "JSON string unescape",
            Op::JsonEscape => "JSON string escape",
        }
    }

    /// Decoding or encoding (Base64, URL, hex, HTML, JSON strings): with nothing selected,
    /// they work on the word at the caret.
    pub fn is_codec_op(self) -> bool {
        matches!(
            self,
            Op::B64Decode
                | Op::B64Encode
                | Op::UrlDecode
                | Op::UrlEncode
                | Op::HexDecode
                | Op::HexEncode
                | Op::HtmlUnescape
                | Op::HtmlEscape
                | Op::JsonUnescape
                | Op::JsonEscape
        )
    }

    /// Operations that work line by line (separators between groups in menus).
    pub fn is_line_op(self) -> bool {
        matches!(
            self,
            Op::SortAsc
                | Op::SortDesc
                | Op::SortNumeric
                | Op::SortLenAsc
                | Op::SortLenDesc
                | Op::Reverse
                | Op::Unique
                | Op::CountDuplicates
                | Op::CountWords
                | Op::FillNumbers
                | Op::DropBlankLines
                | Op::MergeLines
        )
    }
}

/// Lines of `text` without their breaks, the break used, and whether the text ended with one.
fn split_lines(text: &str) -> (Vec<&str>, &'static str, bool) {
    let eol = if text.contains("\r\n") {
        "\r\n"
    } else if text.contains('\n') {
        "\n"
    } else if text.contains('\r') {
        "\r"
    } else {
        "\n"
    };
    let body = text.strip_suffix(eol);
    let trailing = body.is_some();
    let body = body.unwrap_or(text);
    let lines = if eol == "\r\n" {
        body.split("\r\n").collect()
    } else {
        body.split(eol).collect()
    };
    (lines, eol, trailing)
}

fn join(lines: &[impl AsRef<str>], eol: &str, trailing: bool) -> String {
    let mut out = lines
        .iter()
        .map(|l| l.as_ref())
        .collect::<Vec<_>>()
        .join(eol);
    if trailing {
        out.push_str(eol);
    }
    out
}

fn leading_number(s: &str) -> Option<f64> {
    let t = s.trim_start();
    let end = t
        .char_indices()
        .find(|&(i, c)| !(c.is_ascii_digit() || c == '.' || (i == 0 && (c == '-' || c == '+'))))
        .map(|x| x.0)
        .unwrap_or(t.len());
    t[..end].parse().ok()
}

/// The byte offsets of the first run of ASCII digits in a line, the number FillNumbers writes.
fn first_digits(line: &str) -> Option<(usize, usize)> {
    let s = line.find(|c: char| c.is_ascii_digit())?;
    let e = line[s..]
        .find(|c: char| !c.is_ascii_digit())
        .map_or(line.len(), |k| s + k);
    Some((s, e))
}

/// One line of `Op::FillNumbers`: its first number becomes the series value, and a number the
/// line padded with zeroes keeps the width the list was written with. A line without a number
/// — or with one too long to count — is left as it is, and a leading sign is not part of it.
fn fill_number(line: &str, next: &mut Option<i64>) -> String {
    let Some((s, e)) = first_digits(line) else {
        return line.to_string();
    };
    let run = &line[s..e];
    let Ok(value) = run.parse::<i64>() else {
        return line.to_string();
    };
    let value = next.unwrap_or(value);
    *next = Some(value.saturating_add(1));
    let text = value.to_string();
    let mut out = String::with_capacity(line.len() + text.len());
    out.push_str(&line[..s]);
    if run.starts_with('0') && run.len() > text.len() {
        out.extend(std::iter::repeat_n('0', run.len() - text.len()));
    }
    out.push_str(&text);
    out.push_str(&line[e..]);
    out
}

/// `Op::FillNumbers` over a piece of text. The series value lives in `next` so a file processed
/// a window at a time keeps counting where the last window stopped.
fn fill_lines(text: &str, next: &mut Option<i64>) -> String {
    let (lines, eol, trailing) = split_lines(text);
    let v: Vec<String> = lines.iter().map(|l| fill_number(l, next)).collect();
    join(&v, eol, trailing)
}

/// `Op::MergeLines` over a piece of text. The space before every line but the first is what
/// stands for the break, so `first` carries across windows whether any line came before.
fn merge_lines(text: &str, first: &mut bool) -> String {
    let (lines, ..) = split_lines(text);
    let mut out = String::with_capacity(text.len());
    for l in lines {
        if !*first {
            out.push(' ');
        }
        out.push_str(l);
        *first = false;
    }
    out
}

pub fn apply(op: Op, text: &str, tab_width: usize) -> Result<String, String> {
    let (lines, eol, trailing) = split_lines(text);
    Ok(match op {
        Op::SortAsc | Op::SortDesc => {
            let mut v = lines;
            v.sort();
            if op == Op::SortDesc {
                v.reverse();
            }
            join(&v, eol, trailing)
        }
        Op::SortNumeric => {
            let mut v: Vec<(Option<f64>, &str)> =
                lines.into_iter().map(|l| (leading_number(l), l)).collect();
            v.sort_by(|a, b| match (a.0, b.0) {
                (Some(x), Some(y)) => x.total_cmp(&y),
                (Some(_), None) => std::cmp::Ordering::Less,
                (None, Some(_)) => std::cmp::Ordering::Greater,
                (None, None) => std::cmp::Ordering::Equal,
            });
            join(
                &v.into_iter().map(|x| x.1).collect::<Vec<_>>(),
                eol,
                trailing,
            )
        }
        Op::SortLenAsc | Op::SortLenDesc => {
            // The sorting engine's own comparison with its length key, so that a selection here and
            // a file of any size on disk order the very same lines the same way.
            sort_lines_by(
                text,
                &crate::extsort::SortSpec {
                    length: true,
                    reverse: op == Op::SortLenDesc,
                    ..Default::default()
                },
            )
        }
        Op::Reverse => {
            let mut v = lines;
            v.reverse();
            join(&v, eol, trailing)
        }
        Op::Unique => {
            let mut seen = HashSet::new();
            let v: Vec<&str> = lines.into_iter().filter(|l| seen.insert(*l)).collect();
            join(&v, eol, trailing)
        }
        Op::CountDuplicates => {
            let mut counts: Vec<(&str, usize)> = Vec::new();
            let mut at: std::collections::HashMap<&str, usize> = std::collections::HashMap::new();
            for l in lines {
                match at.get(l) {
                    Some(&i) => counts[i].1 += 1,
                    None => {
                        at.insert(l, counts.len());
                        counts.push((l, 1));
                    }
                }
            }
            counts.sort_by_key(|c| std::cmp::Reverse(c.1));
            join(
                &counts
                    .iter()
                    .map(|(l, n)| format!("{n}\t{l}"))
                    .collect::<Vec<_>>(),
                eol,
                trailing,
            )
        }
        Op::CountWords => {
            let mut counts: Vec<(String, usize)> = Vec::new();
            let mut at: std::collections::HashMap<String, usize> = std::collections::HashMap::new();
            for w in words_of(text) {
                match at.get(&w) {
                    Some(&i) => counts[i].1 += 1,
                    None => {
                        at.insert(w.clone(), counts.len());
                        counts.push((w, 1));
                    }
                }
            }
            counts.sort_by_key(|c| std::cmp::Reverse(c.1));
            join(
                &counts
                    .iter()
                    .map(|(w, n)| format!("{n}\t{w}"))
                    .collect::<Vec<_>>(),
                eol,
                trailing,
            )
        }
        Op::Upper => text.to_uppercase(),
        Op::Lower => text.to_lowercase(),
        Op::TitleCase => crate::rename::Case::Title.apply(text),
        Op::ToggleCase => {
            let mut out = String::with_capacity(text.len());
            for c in text.chars() {
                if c.is_uppercase() {
                    out.extend(c.to_lowercase());
                } else {
                    out.extend(c.to_uppercase());
                }
            }
            out
        }
        Op::FillNumbers => fill_lines(text, &mut None),
        Op::DropBlankLines => {
            let v: Vec<&str> = lines
                .iter()
                .filter(|l| !l.trim().is_empty())
                .copied()
                .collect();
            // Nothing is left of an all-blank text, break and all; window by window the same.
            if v.is_empty() {
                String::new()
            } else {
                join(&v, eol, trailing)
            }
        }
        Op::MergeLines => {
            // One space for every break, and no break left at the end: the text becomes a line.
            lines.join(" ")
        }
        Op::TrimTrailing => join(
            &lines
                .iter()
                .map(|l| l.trim_end_matches([' ', '\t']))
                .collect::<Vec<_>>(),
            eol,
            trailing,
        ),
        Op::StripAnsi => join(
            &lines
                .iter()
                .map(|l| crate::ansi::strip(l))
                .collect::<Vec<_>>(),
            eol,
            trailing,
        ),
        Op::TabsToSpaces => {
            let v: Vec<String> = lines
                .iter()
                .map(|l| {
                    let mut out = String::with_capacity(l.len());
                    let mut col = 0;
                    for c in l.chars() {
                        if c == '\t' {
                            let n = tab_width - col % tab_width;
                            out.extend(std::iter::repeat_n(' ', n));
                            col += n;
                        } else {
                            out.push(c);
                            col += 1;
                        }
                    }
                    out
                })
                .collect();
            join(&v, eol, trailing)
        }
        Op::SpacesToTabs => {
            let v: Vec<String> = lines
                .iter()
                .map(|l| {
                    let indent = l.len() - l.trim_start_matches(' ').len();
                    format!(
                        "{}{}{}",
                        "\t".repeat(indent / tab_width),
                        " ".repeat(indent % tab_width),
                        &l[indent..]
                    )
                })
                .collect();
            join(&v, eol, trailing)
        }
        Op::JsonPretty => json_format(text, Some("  "), eol)?,
        Op::JsonMinify => json_format(text, None, eol)?,
        _ => String::from_utf8(codec_apply(op, text)?)
            .map_err(|_| "The result is not text.".to_string())?,
    })
}

/// Words in `text`, lowercased so that `And` and `and` answer as one word: runs of letters and
/// digits that may carry an apostrophe or a hyphen between them and a comma between digits, the
/// way a word processor counts `don't`, `state-of-the-art` and `10,000` as one word each.
pub fn words_of(text: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut word = String::new();
    let mut prev: Option<char> = None;
    let mut chars = text.chars().peekable();
    while let Some(c) = chars.next() {
        if c.is_alphanumeric() {
            word.push(c);
            prev = Some(c);
            continue;
        }
        let joins = match c {
            '\'' | '-' => {
                !word.is_empty()
                    && prev.is_some_and(|p| p.is_alphanumeric())
                    && chars.peek().is_some_and(|n| n.is_alphanumeric())
            }
            ',' => {
                prev.is_some_and(|p| p.is_ascii_digit())
                    && chars.peek().is_some_and(|n| n.is_ascii_digit())
            }
            _ => false,
        };
        if joins {
            word.push(c);
            prev = Some(c);
            continue;
        }
        if !word.is_empty() {
            out.push(std::mem::take(&mut word).to_lowercase());
        }
        prev = Some(c);
    }
    // A joiner is taken into a word only when a letter followed it, so whatever is left over
    // here already ends in a letter or a digit and needs no trimming of its own.
    if !word.is_empty() {
        out.push(word.to_lowercase());
    }
    out
}

/// Lines of `text` in the order `spec` gives them, with its own line breaks kept. The comparison is
/// the sorting engine's own, so a selection ordered in the window takes the same shape as the same
/// lines ordered through temporary runs, and the column rules live in one place.
pub fn sort_lines_by(text: &str, spec: &crate::extsort::SortSpec) -> String {
    let (lines, eol, trailing) = split_lines(text);
    let mut v = lines;
    v.sort_by(|a, b| crate::extsort::compare_lines(spec, a, b));
    if spec.mode == crate::extsort::SortMode::Unique {
        let mut kept: Vec<&str> = Vec::with_capacity(v.len());
        for l in v {
            if !kept
                .last()
                .is_some_and(|p| crate::extsort::same_key_lines(spec, p, l))
            {
                kept.push(l);
            }
        }
        v = kept;
    }
    join(&v, eol, trailing)
}

/// What a dialog collects for the lines it is about to dress: the text at the start and the end
/// of the lines it touches, and which lines those are. `before` and `after` are the characters
/// themselves, not an escape naming them — the dialog has already turned `\n` and `\t` into what
/// they stand for — so putting quotes around the fields of a listing and dropping a separator line
/// between records are the same edit.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct AffixSpec {
    /// Written at the start of each line the pass touches.
    pub before: String,
    /// Written at the end of each line the pass touches.
    pub after: String,
    /// Touches every nth line; below 2, all of them.
    pub every: u32,
    /// The first line touched, counted from 1.
    pub start: u32,
}

impl AffixSpec {
    /// Whether the line numbered `n` gets its affixes. Counting from 1 is what a person reading the
    /// file does, and a `start` past the first line is how a header stays alone.
    fn touches(&self, n: u64) -> bool {
        let first = self.start.max(1) as u64;
        let every = self.every.max(1) as u64;
        n >= first && (n - first).is_multiple_of(every)
    }
}

/// `text` with `spec`'s affixes added to its own lines, whose breaks it keeps. It is the prefix and
/// the suffix of EditPad Pro's Block menu and the string UltraEdit inserts every nth line, in one
/// pass over text that is already decoded.
pub fn affix_lines(text: &str, spec: &AffixSpec) -> String {
    let mut seen = 0;
    affix_window(text, spec, &mut seen)
}

/// `affix_lines` over a piece of a larger text. The lines passed so far are counted in `seen`, which
/// is what keeps the rhythm of `every` and `start` across the pieces a document is read in.
fn affix_window(text: &str, spec: &AffixSpec, seen: &mut u64) -> String {
    if text.is_empty() {
        return String::new();
    }
    let (lines, eol, trailing) = split_lines(text);
    let last = lines.len();
    let mut out = String::with_capacity(text.len());
    for (i, l) in lines.iter().enumerate() {
        *seen += 1;
        if spec.touches(*seen) {
            out.push_str(&spec.before);
            out.push_str(l);
            out.push_str(&spec.after);
        } else {
            out.push_str(l);
        }
        if i + 1 < last || trailing {
            out.push_str(eol);
        }
    }
    out
}

/// A decoding or encoding of `text`: the bytes it gives (decoded bytes need not be text).
pub fn codec_apply(op: Op, text: &str) -> Result<Vec<u8>, String> {
    use crate::codec;
    Ok(match op {
        Op::B64Decode => codec::b64_decode(text.trim())?,
        Op::B64Encode => codec::b64_encode(text.as_bytes()).into_bytes(),
        Op::UrlDecode => codec::url_decode(text.trim())?,
        Op::UrlEncode => codec::url_encode(text).into_bytes(),
        Op::HexDecode => codec::hex_decode(text)?,
        Op::HexEncode => codec::hex_encode(text.as_bytes()).into_bytes(),
        Op::HtmlUnescape => codec::html_unescape(text).into_bytes(),
        Op::HtmlEscape => codec::html_escape(text).into_bytes(),
        Op::JsonUnescape => codec::json_unescape(text)?.into_bytes(),
        Op::JsonEscape => codec::json_escape(text).into_bytes(),
        _ => return Err("not a decoding".into()),
    })
}

/// Re-formats JSON token by token: key order, numbers and string escapes stay exactly as
/// written. Several top-level values (JSON Lines) stay on separate lines. With `indent` the
/// output is indented, otherwise all insignificant whitespace is removed.
pub fn json_format(text: &str, indent: Option<&str>, eol: &str) -> Result<String, String> {
    let mut out = String::with_capacity(text.len() + text.len() / 2);
    let mut f = JsonFormatter::new(indent, eol);
    f.feed(text, &mut out)?;
    f.finish(&mut out)?;
    Ok(out)
}

/// [`json_format`] a piece at a time: what it has seen is carried from one piece to the next.
pub struct JsonFormatter<'a> {
    indent: Option<&'a str>,
    eol: &'a str,
    stack: Vec<char>,
    in_str: bool,
    escaped: bool,
    /// A line break (and indentation) is due before the next token.
    pending: bool,
    /// The last token was an opening bracket (so a closing one makes `{}` / `[]`).
    after_open: bool,
    /// A line break between top-level values.
    top_break: bool,
    started: bool,
    line: usize,
    /// The last two characters seen (does the text end with a line break?).
    tail: String,
}

impl<'a> JsonFormatter<'a> {
    pub fn new(indent: Option<&'a str>, eol: &'a str) -> Self {
        JsonFormatter {
            indent,
            eol,
            stack: Vec::new(),
            in_str: false,
            escaped: false,
            pending: false,
            after_open: false,
            top_break: false,
            started: false,
            line: 1,
            tail: String::new(),
        }
    }

    fn newline(&self, out: &mut String, depth: usize) {
        if let Some(ind) = self.indent {
            out.push_str(self.eol);
            for _ in 0..depth {
                out.push_str(ind);
            }
        }
    }

    pub fn feed(&mut self, text: &str, out: &mut String) -> Result<(), String> {
        let last: Vec<char> = text.chars().rev().take(2).collect();
        if last.len() == 2 {
            self.tail = last.iter().rev().collect();
        } else {
            self.tail.extend(last.iter().rev());
            let skip = self.tail.chars().count().saturating_sub(2);
            self.tail = self.tail.chars().skip(skip).collect();
        }
        for c in text.chars() {
            if self.in_str {
                out.push(c);
                if self.escaped {
                    self.escaped = false;
                } else if c == '\\' {
                    self.escaped = true;
                } else if c == '"' {
                    self.in_str = false;
                } else if c == '\n' {
                    return Err(format!(
                        "Line break inside a JSON string (line {}).",
                        self.line
                    ));
                }
                continue;
            }
            if c.is_whitespace() {
                if c == '\n' {
                    self.line += 1;
                    if self.stack.is_empty() && self.started {
                        self.top_break = true;
                    }
                }
                continue;
            }
            let line = self.line;
            if matches!(c, '}' | ']') {
                let open = self
                    .stack
                    .pop()
                    .ok_or_else(|| format!("Unexpected “{c}” (line {line})."))?;
                if (open == '{') != (c == '}') {
                    return Err(format!("“{c}” does not close “{open}” (line {line})."));
                }
                if !self.after_open {
                    self.newline(out, self.stack.len());
                }
                out.push(c);
                self.pending = false;
                self.after_open = false;
                continue;
            }
            if self.stack.is_empty() && self.started && self.top_break {
                out.push_str(self.eol);
            }
            self.top_break = false;
            if self.pending {
                self.newline(out, self.stack.len());
                self.pending = false;
            }
            self.after_open = false;
            self.started = true;
            match c {
                '"' => {
                    self.in_str = true;
                    out.push(c);
                }
                '{' | '[' => {
                    out.push(c);
                    self.stack.push(c);
                    self.pending = true;
                    self.after_open = true;
                }
                ',' => {
                    if self.stack.is_empty() {
                        return Err(format!(
                            "Unexpected “,” outside an object or array (line {line})."
                        ));
                    }
                    out.push(c);
                    self.pending = true;
                }
                ':' => {
                    out.push(':');
                    if self.indent.is_some() {
                        out.push(' ');
                    }
                }
                _ => out.push(c),
            }
        }
        Ok(())
    }

    pub fn finish(self, out: &mut String) -> Result<(), String> {
        if self.in_str {
            return Err("A JSON string is not closed.".into());
        }
        if let Some(open) = self.stack.last() {
            return Err(format!("“{open}” is not closed."));
        }
        if self.tail.ends_with(self.eol) {
            out.push_str(self.eol);
        }
        Ok(())
    }
}

impl Op {
    /// Whether it can work through a document a piece at a time (sorting cannot).
    pub fn streams(self) -> bool {
        matches!(
            self,
            Op::Upper
                | Op::Lower
                | Op::TitleCase
                | Op::ToggleCase
                | Op::TrimTrailing
                | Op::FillNumbers
                | Op::DropBlankLines
                | Op::MergeLines
                | Op::TabsToSpaces
                | Op::SpacesToTabs
                | Op::JsonPretty
                | Op::JsonMinify
        )
    }
}

/// Bytes decoded, changed and written at a time (whole lines).
pub const WINDOW: u64 = 4 << 20;
/// The longest line trimming and indentation changes work on.
const LINE_MAX: u64 = 64 << 20;

fn copy_range(buf: &TextBuf, r: Range<u64>, out: &mut dyn Write) -> io::Result<u64> {
    let mut err = None;
    buf.for_each_chunk(r.clone(), |_, b| match out.write_all(b) {
        Ok(()) => true,
        Err(e) => {
            err = Some(e);
            false
        }
    })
    .ok_or_else(|| io::Error::other("Could not read the document"))?;
    match err {
        Some(e) => Err(e),
        None => Ok(r.end - r.start),
    }
}

/// The piece of `pos..end` a streaming pass reads: at most `window` bytes, cut after a line break
/// when `whole_lines` asks for it (a pass reading a line as a whole cannot start mid-line) and
/// otherwise after a character, grown until a cut exists. With the bytes come their length and
/// the text they hold. Bytes the document's own encoding would not give back are refused, because a
/// pass that wrote them again would have changed the file.
fn window_piece(
    buf: &TextBuf,
    codec: Codec,
    pos: u64,
    end: u64,
    whole_lines: bool,
    window: u64,
) -> io::Result<(Vec<u8>, usize, String)> {
    let bad = |e: String| io::Error::new(io::ErrorKind::InvalidData, e);
    let unit = codec.unit();
    let mut w = window;
    loop {
        let stop = (pos + w).min(end);
        let bytes = buf
            .read(pos..stop)
            .ok_or_else(|| io::Error::other("Could not read the document"))?;
        let cut = if stop == end {
            // The window holds the rest of the text, so there is nothing left to cut at.
            bytes.len()
        } else {
            match codec.rfind_nl(&bytes, pos) {
                Some(i) => i + unit,
                // Trimming and indentation look at a whole line.
                None if whole_lines => {
                    if w >= LINE_MAX {
                        return Err(bad(format!("A line is longer than {} MB.", LINE_MAX >> 20)));
                    }
                    0
                }
                None => {
                    let mut c = bytes.len() - bytes.len() % unit;
                    if codec.enc == crate::encoding::Encoding::Utf8 {
                        // Leave out the last character: it may go on past the window.
                        while c > 0 && bytes[c - 1] & 0xC0 == 0x80 {
                            c -= 1;
                        }
                        if c > 0 && bytes[c - 1] >= 0xC0 {
                            c -= 1;
                        }
                    } else if unit == 2 && c >= 2 {
                        let u = if codec.enc == crate::encoding::Encoding::Utf16Be {
                            u16::from_be_bytes([bytes[c - 2], bytes[c - 1]])
                        } else {
                            u16::from_le_bytes([bytes[c - 2], bytes[c - 1]])
                        };
                        if (0xD800..0xDC00).contains(&u) {
                            c -= 2;
                        }
                    }
                    c
                }
            }
        };
        if cut == 0 {
            w *= 2;
            continue;
        }
        let chunk = bytes[..cut].to_vec();
        let text = codec.decode_lossy(&chunk);
        if codec.encode(&text) != chunk {
            return Err(bad(format!(
                "The text contains bytes that are not valid {}; the operation would change them.",
                codec.enc.name()
            )));
        }
        return Ok((chunk, cut, text));
    }
}

/// Writes `buf` with `op` applied to `range` (the rest as it is) to `out`, whole lines at a
/// time, for documents of any size. Returns the bytes written, or `None` when cancelled.
pub fn text_op_to(
    buf: &TextBuf,
    range: Range<u64>,
    op: Op,
    tab_width: usize,
    out: &mut dyn Write,
    cancel: &CancelToken,
    progress: Option<&Progress>,
) -> io::Result<Option<u64>> {
    text_op_window(buf, range, op, tab_width, out, cancel, progress, WINDOW)
}

#[allow(clippy::too_many_arguments)]
fn text_op_window(
    buf: &TextBuf,
    range: Range<u64>,
    op: Op,
    tab_width: usize,
    out: &mut dyn Write,
    cancel: &CancelToken,
    progress: Option<&Progress>,
    window: u64,
) -> io::Result<Option<u64>> {
    if !op.streams() {
        return Err(io::Error::new(
            io::ErrorKind::Unsupported,
            "this operation needs all the lines at once",
        ));
    }
    let bad = |e: String| io::Error::new(io::ErrorKind::InvalidData, e);
    let codec = buf.codec;
    let range = range.start.min(buf.len())..range.end.min(buf.len());
    if let Some(p) = progress {
        p.set_total(buf.len());
    }
    let mut written = copy_range(buf, 0..range.start, out)?;
    let mut json: Option<JsonFormatter> = None;
    // The series value Renumber carries from window to window, and the reason it needs whole lines.
    let mut series: Option<i64> = None;
    // Whether the merged output has taken its first line yet, across windows.
    let mut merged_first = true;
    let whole_lines = matches!(
        op,
        Op::TrimTrailing
            | Op::TabsToSpaces
            | Op::SpacesToTabs
            | Op::FillNumbers
            | Op::DropBlankLines
            | Op::MergeLines
    );
    let mut text_out = String::new();
    let mut pos = range.start;
    let mut first = true;
    while pos < range.end {
        if cancel.is_cancelled() {
            return Ok(None);
        }
        // Whole lines (or whole characters, in a line longer than the window).
        let (_, cut, text) = window_piece(buf, codec, pos, range.end, whole_lines, window)?;
        if first {
            first = false;
            let eol = if text.contains("\r\n") {
                "\r\n"
            } else if text.contains('\n') || !text.contains('\r') {
                "\n"
            } else {
                "\r"
            };
            json = match op {
                Op::JsonPretty => Some(JsonFormatter::new(Some("  "), eol)),
                Op::JsonMinify => Some(JsonFormatter::new(None, eol)),
                _ => None,
            };
        }
        let changed = match &mut json {
            Some(f) => {
                text_out.clear();
                f.feed(&text, &mut text_out).map_err(bad)?;
                codec.encode(&text_out)
            }
            None if op == Op::FillNumbers => codec.encode(&fill_lines(&text, &mut series)),
            None if op == Op::MergeLines => codec.encode(&merge_lines(&text, &mut merged_first)),
            None => codec.encode(&apply(op, &text, tab_width).map_err(bad)?),
        };
        out.write_all(&changed)?;
        written += changed.len() as u64;
        pos += cut as u64;
        if let Some(p) = progress {
            p.set_done(pos);
        }
    }
    if let Some(f) = json {
        text_out.clear();
        f.finish(&mut text_out).map_err(bad)?;
        let b = codec.encode(&text_out);
        out.write_all(&b)?;
        written += b.len() as u64;
    }
    written += copy_range(buf, range.end..buf.len(), out)?;
    Ok(Some(written))
}

/// Writes `buf` with the affixes of `spec` on the lines of `range`, and the rest as it is, whatever
/// the size of the document. Returns the bytes written, or `None` when cancelled.
pub fn affix_to(
    buf: &TextBuf,
    range: Range<u64>,
    spec: &AffixSpec,
    out: &mut dyn Write,
    cancel: &CancelToken,
    progress: Option<&Progress>,
) -> io::Result<Option<u64>> {
    affix_stream(buf, range, spec, out, cancel, progress, WINDOW)
}

/// [`affix_to`] with the window it reads at a time, which a test narrows to a few bytes.
/// A line takes its affixes as a whole, so the pieces are cut at their breaks and the lines counted
/// in `seen` carry the rhythm of `spec` from one piece to the next.
fn affix_stream(
    buf: &TextBuf,
    range: Range<u64>,
    spec: &AffixSpec,
    out: &mut dyn Write,
    cancel: &CancelToken,
    progress: Option<&Progress>,
    window: u64,
) -> io::Result<Option<u64>> {
    let codec = buf.codec;
    let range = range.start.min(buf.len())..range.end.min(buf.len());
    if let Some(p) = progress {
        p.set_total(buf.len());
    }
    let mut written = copy_range(buf, 0..range.start, out)?;
    let mut seen = 0;
    let mut pos = range.start;
    while pos < range.end {
        if cancel.is_cancelled() {
            return Ok(None);
        }
        let (_, cut, text) = window_piece(buf, codec, pos, range.end, true, window)?;
        let changed = codec.encode(&affix_window(&text, spec, &mut seen));
        out.write_all(&changed)?;
        written += changed.len() as u64;
        pos += cut as u64;
        if let Some(p) = progress {
            p.set_done(pos);
        }
    }
    written += copy_range(buf, range.end..buf.len(), out)?;
    Ok(Some(written))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The affixes a dialog was told to write, on every line but the rhythm it was told.
    fn dressed(before: &str, after: &str, every: u32, start: u32) -> AffixSpec {
        AffixSpec {
            before: before.into(),
            after: after.into(),
            every,
            start,
        }
    }

    #[test]
    fn affixes_dress_the_lines_they_are_given() {
        let spec = dressed("\"", "\",", 1, 1);
        assert_eq!(affix_lines("a\nb\n", &spec), "\"a\",\n\"b\",\n");
        // The last line has no break of its own and is a line all the same.
        assert_eq!(affix_lines("a\nb", &spec), "\"a\",\n\"b\",");
        // CRLF text comes back with CRLF, and a file that has nothing has no lines to dress.
        assert_eq!(affix_lines("a\r\nb\r\n", &spec), "\"a\",\r\n\"b\",\r\n");
        assert_eq!(affix_lines("", &spec), "");
    }

    #[test]
    fn affixes_can_fall_on_every_nth_line() {
        // A break typed into the suffix is what inserts a line: UltraEdit's string every nth line.
        let spec = dressed("", "\n--", 2, 1);
        assert_eq!(affix_lines("a\nb\nc\nd\n", &spec), "a\n--\nb\nc\n--\nd\n");
        let from_two = dressed("* ", "", 3, 2);
        assert_eq!(
            affix_lines("1\n2\n3\n4\n5\n6\n7\n", &from_two),
            "1\n* 2\n3\n4\n* 5\n6\n7\n"
        );
        // A rhythm that never arrives (start past the text) changes nothing but is not an error.
        assert_eq!(affix_lines("a\nb\n", &dressed(">", "", 1, 9)), "a\nb\n");
    }

    #[test]
    fn the_rhythm_carries_across_pieces() {
        let spec = dressed("", ",", 2, 1);
        let mut seen = 0;
        let first = affix_window("a\nb\n", &spec, &mut seen);
        let second = affix_window("c\nd", &spec, &mut seen);
        assert_eq!(first + &second, "a,\nb\nc,\nd");
    }

    #[test]
    fn line_ops_keep_breaks() {
        assert_eq!(
            apply(Op::SortAsc, "b\r\na\r\nc\r\n", 4).unwrap(),
            "a\r\nb\r\nc\r\n"
        );
        assert_eq!(apply(Op::SortDesc, "b\na\nc", 4).unwrap(), "c\nb\na");
        assert_eq!(
            apply(Op::SortNumeric, "10 x\n9 y\nz\n-1 w\n", 4).unwrap(),
            "-1 w\n9 y\n10 x\nz\n"
        );
        assert_eq!(apply(Op::Reverse, "1\n2\n3\n", 4).unwrap(), "3\n2\n1\n");
        assert_eq!(
            apply(Op::Unique, "a\nb\na\nc\nb\n", 4).unwrap(),
            "a\nb\nc\n"
        );
        assert_eq!(apply(Op::TrimTrailing, "a  \nb\t\n", 4).unwrap(), "a\nb\n");
    }

    #[test]
    fn counting_words_holds_apostrophes_dashes_and_digit_commas() {
        assert_eq!(
            words_of("Don't state-of-the-art 10,000 ART art a - b 42, '' end."),
            [
                "don't",
                "state-of-the-art",
                "10,000",
                "art",
                "art",
                "a",
                "b",
                "42",
                "end"
            ]
        );
    }

    #[test]
    fn counting_words_orders_by_occurrences_most_first() {
        assert_eq!(apply(Op::CountWords, "a b a\n", 4).unwrap(), "2\ta\n1\tb\n");
        assert_eq!(
            apply(Op::CountWords, "Don't DON'T x", 4).unwrap(),
            "2\tdon't\n1\tx"
        );
        assert_eq!(apply(Op::CountWords, "!!!", 4).unwrap(), "");
    }

    #[test]
    fn merging_lines_leaves_one_space_where_the_break_was() {
        assert_eq!(apply(Op::MergeLines, "a\nb\nc\n", 4).unwrap(), "a b c");
        assert_eq!(apply(Op::MergeLines, "a\r\nb\r\nc", 4).unwrap(), "a b c");
        // The blank line stands as a line too: its break becomes a space like any other,
        // so nothing but the breaks change. The last break is only there to be taken.
        assert_eq!(apply(Op::MergeLines, "a\n\nb", 4).unwrap(), "a  b");
        assert_eq!(apply(Op::MergeLines, "", 4).unwrap(), "");
        assert_eq!(apply(Op::MergeLines, "only", 4).unwrap(), "only");
    }

    #[test]
    fn merging_streams_window_for_window_exactly_as_apply() {
        let src = "alpha\n\nbeta gamma\ndelta\nepsilon";
        let want = apply(Op::MergeLines, src, 4).unwrap();
        assert_eq!(want, "alpha  beta gamma delta epsilon");
        let (_f, b) = buf(src.as_bytes());
        // Windows a byte wide: every seam must carry the space it owes to the line before.
        for window in [1, 2, 5, 11, 4096] {
            let mut out = Vec::new();
            text_op_window(
                &b,
                0..b.len(),
                Op::MergeLines,
                4,
                &mut out,
                &CancelToken::new(),
                None,
                window,
            )
            .unwrap()
            .unwrap();
            assert_eq!(String::from_utf8(out).unwrap(), want, "window {window}");
        }
    }

    #[test]
    fn length_sorts_count_characters_and_settle_ties_on_the_line() {
        assert_eq!(
            apply(Op::SortLenAsc, "ccc\na\nbb", 4).unwrap(),
            "a\nbb\nccc"
        );
        assert_eq!(
            apply(Op::SortLenDesc, "ccc\na\nbb", 4).unwrap(),
            "ccc\nbb\na"
        );
        // Equal counts settle on the whole line, so a selection ordered in the window takes the
        // same shape as the same lines ordered through temporary runs, whichever way it came.
        assert_eq!(apply(Op::SortLenAsc, "bb\naa", 4).unwrap(), "aa\nbb");
        assert_eq!(apply(Op::SortLenDesc, "aa\nbb", 4).unwrap(), "bb\naa");
        // Characters and not bytes: three CJK stand at three against four letters' five bytes.
        assert_eq!(
            apply(Op::SortLenAsc, "日本語\nabcd", 4).unwrap(),
            "日本語\nabcd"
        );
        assert_eq!(
            apply(Op::SortLenAsc, "bb\r\na\r\n", 4).unwrap(),
            "a\r\nbb\r\n"
        );
    }

    #[test]
    fn strip_ansi_leaves_the_words_and_the_breaks() {
        assert_eq!(
            apply(Op::StripAnsi, "\x1b[31mfail\x1b[0m\r\n\x1b[1mok\r\n", 4).unwrap(),
            "fail\r\nok\r\n"
        );
        assert_eq!(apply(Op::StripAnsi, "plain\n", 4).unwrap(), "plain\n");
        assert_eq!(
            apply(Op::StripAnsi, "a\x1b]8;;u\x1b\\b\x1b]8;;\x07", 4).unwrap(),
            "ab"
        );
    }

    #[test]
    fn case_and_indentation() {
        assert_eq!(
            apply(Op::Upper, "straße привет", 4).unwrap(),
            "STRASSE ПРИВЕТ"
        );
        assert_eq!(apply(Op::Lower, "ÄB", 4).unwrap(), "äb");
        // Word bounds are every non-alphanumeric letter, the same rule Multi-Rename's Title uses.
        assert_eq!(
            apply(Op::TitleCase, "macOS hello-world 42x", 4).unwrap(),
            "Macos Hello-World 42x"
        );
        assert_eq!(apply(Op::TitleCase, "straße", 4).unwrap(), "Straße");
        // The swap is per letter: what was upper falls, everything else climbs.
        assert_eq!(
            apply(Op::ToggleCase, "Hello World", 4).unwrap(),
            "hELLO wORLD"
        );
        // The sharp s climbs to two letters and falls back as one pair.
        assert_eq!(apply(Op::ToggleCase, "ßx", 4).unwrap(), "SSX");
        assert_eq!(apply(Op::ToggleCase, "SS", 4).unwrap(), "ss");
        // Two swaps are the identity for ordinary text, which is why the menu row is safe to hit.
        assert_eq!(
            apply(
                Op::ToggleCase,
                &apply(Op::ToggleCase, "Hello World", 4).unwrap(),
                4
            )
            .unwrap(),
            "Hello World"
        );
        assert_eq!(
            apply(Op::TabsToSpaces, "\tx\n ab\tc", 4).unwrap(),
            "    x\n ab c"
        );
        assert_eq!(
            apply(Op::SpacesToTabs, "      x  y\n  z", 4).unwrap(),
            "\t  x  y\n  z"
        );
    }

    #[test]
    fn fill_numbers_follows_the_first_line() {
        // The series starts from the first line's own number and the words stay where they are.
        assert_eq!(
            apply(Op::FillNumbers, "task 1: a\ntask 1: b\ntask 1: c", 4).unwrap(),
            "task 1: a\ntask 2: b\ntask 3: c"
        );
        // A list padded with zeroes keeps the width it was written with.
        assert_eq!(
            apply(Op::FillNumbers, "001\n001\n010", 4).unwrap(),
            "001\n002\n003"
        );
        // Only lines carrying a number join the series.
        assert_eq!(
            apply(Op::FillNumbers, "x\n5\ny\n5", 4).unwrap(),
            "x\n5\ny\n6"
        );
        // A number too long to count is left out of the series rather than wrapped.
        assert_eq!(
            apply(Op::FillNumbers, "99999999999999999999\n5\n5", 4).unwrap(),
            "99999999999999999999\n5\n6"
        );
        assert_eq!(
            apply(Op::FillNumbers, "1\r\n1\r\n", 4).unwrap(),
            "1\r\n2\r\n"
        );
    }

    #[test]
    fn drop_blank_lines_leaves_the_text_lines() {
        // A line of spaces or tabs is blank too, the way UltraEdit takes the command; the
        // whitespace a real line leads with stays exactly where it is.
        assert_eq!(
            apply(Op::DropBlankLines, "a\n\n  \tb\n  \n", 4).unwrap(),
            "a\n  \tb\n"
        );
        // Nothing survives an all-blank text, and a CRLF file keeps its break and its bareness.
        assert_eq!(apply(Op::DropBlankLines, "\n \n\n", 4).unwrap(), "");
        assert_eq!(
            apply(Op::DropBlankLines, "a\r\n\r\nb", 4).unwrap(),
            "a\r\nb"
        );
        assert_eq!(apply(Op::DropBlankLines, "a\n\n", 4).unwrap(), "a\n");
    }

    fn buf(data: &[u8]) -> (tempfile::NamedTempFile, TextBuf) {
        use std::io::Write as _;
        let mut f = tempfile::NamedTempFile::new().unwrap();
        f.write_all(data).unwrap();
        f.flush().unwrap();
        let s = std::sync::Arc::new(
            crate::file::Source::open(f.path(), crate::file::OpenMode::Auto).unwrap(),
        );
        let det = crate::encoding::detect(data, true);
        (
            f,
            TextBuf::new(s.clone(), crate::index::LineIndex::new(s.len()), det.codec),
        )
    }

    #[test]
    fn streaming_matches_in_memory_at_any_window() {
        for text in [
            "Straße\tone  \n  two\tTWO \nпривет мир\t\n\n    four\nlast",
            "a\t \r\n    b  \r\nc",
        ] {
            let (_f, b) = buf(text.as_bytes());
            for op in [
                Op::Upper,
                Op::Lower,
                Op::TrimTrailing,
                Op::TabsToSpaces,
                Op::SpacesToTabs,
            ] {
                let want = apply(op, text, 4).unwrap();
                for window in [1, 3, 7, 16, 1000] {
                    let mut out = Vec::new();
                    text_op_window(
                        &b,
                        0..b.len(),
                        op,
                        4,
                        &mut out,
                        &CancelToken::new(),
                        None,
                        window,
                    )
                    .unwrap()
                    .unwrap();
                    assert_eq!(String::from_utf8(out).unwrap(), want, "{op:?} at {window}");
                }
            }
        }
        let text = "Straße\tone  \n  two\tTWO \nпривет мир\t\n\n    four\nlast";
        let (_f, b) = buf(text.as_bytes());
        // Only the range changes.
        let mut out = Vec::new();
        text_op_window(
            &b,
            8..13,
            Op::Upper,
            4,
            &mut out,
            &CancelToken::new(),
            None,
            2,
        )
        .unwrap()
        .unwrap();
        assert!(String::from_utf8(out)
            .unwrap()
            .starts_with("Straße\tONE  \n"));
        assert!(text_op_to(
            &b,
            0..b.len(),
            Op::SortAsc,
            4,
            &mut Vec::new(),
            &CancelToken::new(),
            None
        )
        .is_err());
    }

    #[test]
    fn renumbering_keeps_counting_across_windows() {
        let text = "task 1: a\ntask 1: b\nno number\ntask 1: d\n";
        let want = "task 1: a\ntask 2: b\nno number\ntask 3: d\n";
        assert_eq!(apply(Op::FillNumbers, text, 4).unwrap(), want);
        let (_f, b) = buf(text.as_bytes());
        for window in [1, 5, 11, 1000] {
            let mut out = Vec::new();
            text_op_window(
                &b,
                0..b.len(),
                Op::FillNumbers,
                4,
                &mut out,
                &CancelToken::new(),
                None,
                window,
            )
            .unwrap()
            .unwrap();
            assert_eq!(String::from_utf8(out).unwrap(), want, "at {window}");
        }
    }

    #[test]
    fn dropping_blanks_streams_whole_lines() {
        let text = "a\n\n  \nb\n";
        let (_f, b) = buf(text.as_bytes());
        for window in [1, 4, 1000] {
            let mut out = Vec::new();
            text_op_window(
                &b,
                0..b.len(),
                Op::DropBlankLines,
                4,
                &mut out,
                &CancelToken::new(),
                None,
                window,
            )
            .unwrap()
            .unwrap();
            assert_eq!(String::from_utf8(out).unwrap(), "a\nb\n", "at {window}");
        }
    }

    /// The point of the streaming writer: a document too large to hold at once comes out of it the
    /// way the same text comes out of the dialog's in-memory pass, window after window.
    #[test]
    fn affixes_stream_whole_lines_at_any_window() {
        for text in [
            "ann\nbob\ncid\nzed",
            "Straße\nzwei\n\nvier\n",
            "a\r\nb\r\n c \r\n",
        ] {
            let (_f, b) = buf(text.as_bytes());
            for spec in [
                dressed("\"", "\",", 1, 1),
                dressed("", "\n--", 2, 1),
                dressed("* ", "", 3, 2),
                dressed("", "", 1, 1),
            ] {
                let want = affix_lines(text, &spec);
                for window in [1, 4, 9, 1000] {
                    let mut out = Vec::new();
                    affix_stream(
                        &b,
                        0..b.len(),
                        &spec,
                        &mut out,
                        &CancelToken::new(),
                        None,
                        window,
                    )
                    .unwrap()
                    .unwrap();
                    assert_eq!(
                        String::from_utf8(out).unwrap(),
                        want,
                        "{spec:?} at {window}"
                    );
                }
            }
        }
    }

    /// Only the lines of the range are dressed, and the rhythm counts from its first line, which is
    /// what a selection that starts partway into a listing has to come out as.
    #[test]
    fn affixes_stream_only_the_range_and_count_within_it() {
        let text = "head\nalpha\nbeta\ngamma\ntail\n";
        let (_f, b) = buf(text.as_bytes());
        // Every second line of the selection, counting from its own second line, is "beta" alone.
        let spec = dressed("> ", " <", 2, 2);
        let want = "head\nalpha\n> beta <\ngamma\ntail\n";
        for window in [1, 5, 1000] {
            let mut out = Vec::new();
            affix_stream(
                &b,
                5..22,
                &spec,
                &mut out,
                &CancelToken::new(),
                None,
                window,
            )
            .unwrap()
            .unwrap();
            assert_eq!(String::from_utf8(out).unwrap(), want, "at {window}");
        }
    }

    #[test]
    fn json_streams_too() {
        let src =
            "{\"b\":1,\"a\":[1, 2.50,{}],\"s\":\"x, \\\"y\\\": [z]\",\"e\":[]}\n{\"n\": null}\n";
        let (_f, b) = buf(src.as_bytes());
        for (op, indent) in [(Op::JsonPretty, Some("  ")), (Op::JsonMinify, None)] {
            let want = json_format(src, indent, "\n").unwrap();
            for window in [1, 5, 13, 4096] {
                let mut out = Vec::new();
                text_op_window(
                    &b,
                    0..b.len(),
                    op,
                    4,
                    &mut out,
                    &CancelToken::new(),
                    None,
                    window,
                )
                .unwrap()
                .unwrap();
                assert_eq!(String::from_utf8(out).unwrap(), want, "{op:?} at {window}");
            }
        }
        let (_g, broken) = buf(b"{\"a\": [1}");
        assert!(text_op_to(
            &broken,
            0..broken.len(),
            Op::JsonMinify,
            4,
            &mut Vec::new(),
            &CancelToken::new(),
            None
        )
        .is_err());
    }

    #[test]
    fn json_pretty_and_minify() {
        let src = r#"{"b":1,"a":[1, 2.50,{}],"s":"x, \"y\": [z]","e":[]}"#;
        let pretty = json_format(src, Some("  "), "\n").unwrap();
        assert_eq!(pretty, "{\n  \"b\": 1,\n  \"a\": [\n    1,\n    2.50,\n    {}\n  ],\n  \"s\": \"x, \\\"y\\\": [z]\",\n  \"e\": []\n}");
        assert_eq!(
            json_format(&pretty, None, "\n").unwrap(),
            r#"{"b":1,"a":[1,2.50,{}],"s":"x, \"y\": [z]","e":[]}"#
        );
        // JSON Lines stay one value per line.
        assert_eq!(
            json_format("{\"a\": 1}\n{\"b\": [ 2 ]}\n", None, "\n").unwrap(),
            "{\"a\":1}\n{\"b\":[2]}\n"
        );
        assert!(json_format("{\"a\": [1}", None, "\n")
            .unwrap_err()
            .contains("does not close"));
        assert!(json_format("[1", None, "\n")
            .unwrap_err()
            .contains("not closed"));
    }

    #[test]
    fn a_sort_of_text_takes_the_engines_order() {
        use crate::extsort::{Key, SortSpec};
        let log = "ssh,9,denied\r\nftp,40,ok\r\nssh,7,timeout\r\n";
        let col = |f: usize| Key { field: f, sep: ',' };
        // The breaks are the text's own, with or without the last one, and the column decides.
        assert_eq!(
            sort_lines_by(
                log,
                &SortSpec {
                    key: Some(col(1)),
                    ..Default::default()
                }
            ),
            "ftp,40,ok\r\nssh,7,timeout\r\nssh,9,denied\r\n"
        );
        assert_eq!(
            sort_lines_by(
                log,
                &SortSpec {
                    key: Some(col(2)),
                    numeric: true,
                    ..Default::default()
                }
            ),
            "ssh,7,timeout\r\nssh,9,denied\r\nftp,40,ok\r\n"
        );
        // A line the column cannot be found in stands at the end, reversed or not, which is what the
        // engine says on disk; the same text with no final break keeps that shape.
        let ragged = "a,5\nb\nc,1\n";
        let by_size = SortSpec {
            key: Some(col(2)),
            ..Default::default()
        };
        assert_eq!(sort_lines_by(ragged, &by_size), "c,1\na,5\nb\n");
        assert_eq!(
            sort_lines_by(
                ragged,
                &SortSpec {
                    reverse: true,
                    ..by_size
                }
            ),
            "a,5\nc,1\nb\n"
        );
        assert_eq!(sort_lines_by("only\n", &SortSpec::default()), "only\n");
        assert_eq!(sort_lines_by("b\na", &SortSpec::default()), "a\nb");
    }
}
