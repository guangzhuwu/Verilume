//! Replacement: templates (`$1`, `${name}`, `\n`, `\t`, and `\u`, `\l`, `\U`, `\L`, `\E` for case,
//! or the case of the matched text kept), small batches as piece-table edits and the streaming
//! replace-all that writes a new file with bounded memory.

use std::borrow::Cow;
use std::io::{self, Write};
use std::ops::Range;

use crate::encoding::Codec;
use crate::jobs::{CancelToken, Progress};
use crate::search::{self, Matcher, SearchEnd};
use crate::text::TextBuf;
use regex_automata::util::captures::Captures;
use regex_automata::Input;

/// Replacement text with escape sequences resolved.
#[derive(Clone, Debug)]
pub struct Template {
    /// The replacement as it was typed, which [`Template::keeping_case`] reads again. A bound list
    /// has none of its own: its lines were scanned when the list was read.
    raw: String,
    /// A reference or a case marker means what Perl makes it mean: the search was a pattern.
    regex: bool,
    text: String,
    /// `$` references are interpolated (regex mode only).
    interpolate: bool,
    /// The replacement is written in the case shape of each match, where it typed no marker.
    preserve: bool,
    /// The replacement in pieces, which it is only when case markers were typed into it or a case
    /// was asked of it: either way the walk has to see the characters one at a time.
    pieces: Option<Vec<Piece>>,
    /// A bulk replace: the pieces each line of the list writes, with the group that says the line
    /// brought the match. The last of them is keyed on the whole match, so a match no line of the
    /// list answers is written back as the document has it.
    lines: Vec<(usize, Vec<Piece>)>,
}

/// The case shape a match shows, which a replacement asked to keep the case of its match follows.
/// The shape is read over the match rather than letter by letter against the replacement, because
/// that is what makes a name or an acronym come back shaped as the text it stood in: `THE` asks the
/// writing up, `The` asks its first letter up, `the` leaves it down. A match whose letters do not
/// fall into one of those — `macOS`, `iPhone` — has no shape to keep, and so does one with no
/// letters at all, which is why a prefix or an empty match is written exactly as it was typed.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum Shape {
    /// Nothing to keep.
    #[default]
    None,
    Upper,
    Lower,
    /// The first character up, every character after it down.
    Title,
}

impl Shape {
    /// The text as this shape asks for it. A shape of `None` lends the text back as it stands,
    /// which is what lets every caller hand the shape over without asking whether there was one.
    fn apply(self, text: &str) -> Cow<'_, str> {
        if self == Shape::None {
            return Cow::Borrowed(text);
        }
        let mut out = String::with_capacity(text.len());
        let mut began = false;
        for c in text.chars() {
            Self::push(&mut out, self, &mut began, c);
        }
        Cow::Owned(out)
    }

    /// Writes one character of a shaped replacement. A title shape asks its first character up and
    /// every character after it down, whether or not that first character has a case of its own, so
    /// a writing that begins with a digit or a quote comes out as the match it answers began: up at
    /// the front and down behind it.
    fn push(out: &mut String, shape: Shape, began: &mut bool, c: char) {
        match shape {
            Shape::None => out.push(c),
            Shape::Upper => out.extend(c.to_uppercase()),
            Shape::Lower => out.extend(c.to_lowercase()),
            Shape::Title => {
                if *began {
                    out.extend(c.to_lowercase());
                } else {
                    *began = true;
                    out.extend(c.to_uppercase());
                }
            }
        }
    }
}

/// The shape of the letters in a match, read until a letter disagrees with every
/// shape left standing.
fn shape_of(text: &str) -> Shape {
    let (mut all_up, mut all_low, mut titled) = (true, true, true);
    let mut cased = 0usize;
    for c in text.chars() {
        let (up, low) = (c.is_uppercase(), c.is_lowercase());
        if up == low {
            continue;
        }
        cased += 1;
        all_up &= up;
        all_low &= low;
        titled &= if cased == 1 { up } else { low };
        if !all_up && !all_low && !titled {
            return Shape::None;
        }
    }
    if cased == 0 {
        Shape::None
    } else if all_up {
        Shape::Upper
    } else if all_low {
        Shape::Lower
    } else {
        Shape::Title
    }
}

/// The case a replacement marker asks of the characters that follow it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum Case {
    #[default]
    Same,
    Upper,
    Lower,
}

/// A piece of a replacement that was typed with case markers in it.
#[derive(Clone, Debug)]
enum Piece {
    /// Text as it stands, its escapes resolved.
    Text(String),
    /// `$0`, `$1`, `$name`, `${name}`: what the group matched, or `raw`, the reference as written,
    /// where nothing matches it. A reference of nothing but digits is a group number.
    Group {
        index: Option<usize>,
        name: String,
        raw: String,
    },
    /// `\u` and `\l`: the case of the next character written, from whatever it comes.
    One(Case),
    /// `\U`, `\L` and `\E`: the case of every character after this point.
    Rest(Case),
}

/// The case still owed to the characters of a replacement. A marker for one character waits across
/// a reference that wrote nothing, so that it is the next character that is written which takes it.
#[derive(Clone, Copy, Debug, Default)]
struct Drift {
    one: Case,
    rest: Case,
    /// The shape of the match, for the characters no marker spoke of.
    shape: Shape,
    /// Whether a title shape has written the character it raises.
    began: bool,
}

impl Drift {
    fn push(&mut self, out: &mut String, c: char) {
        let owed = self.one != Case::Same;
        let case = if owed { self.one } else { self.rest };
        if owed {
            self.one = Case::Same;
        }
        match case {
            // A marker speaks of the character and the shape only speaks of the match, so where the
            // replacement was typed with a demand on it, that demand is what it holds to.
            Case::Same => Shape::push(out, self.shape, &mut self.began, c),
            Case::Upper => out.extend(c.to_uppercase()),
            Case::Lower => out.extend(c.to_lowercase()),
        }
        // A title shape is owed one character up, and a character a marker wrote has been written:
        // the marker takes that character, it does not move the shape's demand behind it.
        self.began |= case != Case::Same;
    }
}

/// The replacement the pieces give, in the shape `shape` asks of the characters it leaves free,
/// with `group` saying what a reference stands for.
fn render(
    pieces: &[Piece],
    shape: Shape,
    mut group: impl FnMut(Option<usize>, &str, &str) -> String,
) -> String {
    let mut out = String::new();
    let mut drift = Drift {
        shape,
        ..Default::default()
    };
    for p in pieces {
        match p {
            Piece::Text(s) => s.chars().for_each(|c| drift.push(&mut out, c)),
            Piece::Group { index, name, raw } => group(*index, name, raw)
                .chars()
                .for_each(|c| drift.push(&mut out, c)),
            Piece::One(c) => drift.one = *c,
            Piece::Rest(c) => drift.rest = *c,
        }
    }
    out
}

/// What a reference of a match writes: the text its group took, from the bytes the pattern was run
/// on, and nothing where the group did not take part.
fn group_text(caps: &Captures, hay: &[u8], index: Option<usize>, name: &str) -> String {
    let span = match index {
        Some(i) => caps.get_group(i),
        None => caps.get_group_by_name(name),
    };
    span.map(|sp| String::from_utf8_lossy(&hay[sp]).into_owned())
        .unwrap_or_default()
}

/// A replacement in pieces, and whether a case marker was typed into it. A single replacement needs
/// the pieces only where a marker was typed, because the interpolation the library already has is
/// cheaper where no case is owed; a line of a bulk-replace list needs them always, since it has a
/// group numbering of its own.
///
/// `\u` and `\l` change the next character, `\U` and `\L` everything to `\E`, and a `$` reference
/// is the longest run of `[0-9A-Za-z_]` after it, so `$1a` names the group `1a` rather than the
/// group `1` with an `a` after it; `${1}a` is how the second of those is written. With `markers`
/// off, which is a replacement asked of a plain-text search, the five letters stand for themselves
/// like any other escape, because `C:\Users` is a path and not a demand on the case.
fn scan(raw: &str, markers: bool) -> (Vec<Piece>, bool) {
    let b = raw.as_bytes();
    let mut pieces: Vec<Piece> = Vec::new();
    let mut lit = String::new();
    let mut marked = false;
    let mut i = 0usize;
    while i < b.len() {
        match b[i] {
            b'\\' => {
                let next = b.get(i + 1).copied();
                let known = matches!(next, Some(b'n' | b'r' | b't' | b'0' | b'\\'));
                i += 1;
                match next {
                    Some(b'n') => lit.push('\n'),
                    Some(b'r') => lit.push('\r'),
                    Some(b't') => lit.push('\t'),
                    Some(b'0') => lit.push('\0'),
                    Some(b'\\') => lit.push('\\'),
                    Some(m @ (b'u' | b'l' | b'U' | b'L' | b'E')) if markers => {
                        i += 1;
                        marked = true;
                        flush(&mut pieces, &mut lit);
                        pieces.push(match m {
                            b'u' => Piece::One(Case::Upper),
                            b'l' => Piece::One(Case::Lower),
                            b'U' => Piece::Rest(Case::Upper),
                            b'L' => Piece::Rest(Case::Lower),
                            _ => Piece::Rest(Case::Same),
                        });
                        continue;
                    }
                    _ => lit.push('\\'),
                }
                // The byte an escape named stands for itself, so it is stepped over. Anything else
                // keeps its backslash and is read again below, where a character of two bytes or
                // more is taken whole.
                if known {
                    i += 1;
                }
            }
            b'$' => {
                let j = i + 1;
                if b.get(j) == Some(&b'$') {
                    lit.push('$');
                    i = j + 1;
                    continue;
                }
                let (name, end) = if b.get(j) == Some(&b'{') {
                    match b[j + 1..].iter().position(|x| *x == b'}') {
                        Some(k) => (&raw[j + 1..j + 1 + k], j + 2 + k),
                        None => {
                            lit.push('$');
                            i = j;
                            continue;
                        }
                    }
                } else {
                    let k = raw[j..]
                        .bytes()
                        .take_while(|x| x.is_ascii_alphanumeric() || *x == b'_')
                        .count();
                    if k == 0 {
                        lit.push('$');
                        i = j;
                        continue;
                    }
                    (&raw[j..j + k], j + k)
                };
                flush(&mut pieces, &mut lit);
                let digits = !name.is_empty() && name.bytes().all(|x| x.is_ascii_digit());
                pieces.push(Piece::Group {
                    index: digits.then(|| name.parse::<usize>().unwrap_or(usize::MAX)),
                    name: if digits {
                        String::new()
                    } else {
                        name.to_string()
                    },
                    raw: raw[i..end].to_string(),
                });
                i = end;
            }
            _ => {
                // Both markers are ASCII bytes, so `i` only ever stops at the start of a character.
                let c = raw[i..].chars().next().expect("a character boundary");
                lit.push(c);
                i += c.len_utf8();
            }
        }
    }
    flush(&mut pieces, &mut lit);
    (pieces, marked)
}

/// The text a set of pieces stands for where no group answers a reference: the replacement with its
/// escapes resolved and its markers gone, which is what is written when the search gave no groups.
fn as_text(pieces: &[Piece]) -> String {
    render(pieces, Shape::None, |_, _, raw| raw.to_string())
}

/// The replacement as it was written, in the shape `shape` asks of the characters it left free.
///
/// The pieces are walked where there are any, because the text they render already holds what the
/// markers did: laying a shape over that would take a `\l` back and put a `\u` on the letter behind
/// it. Where there are none the text is the whole of the replacement, and the shape has all of it.
fn shaped_text(tpl: &Template, shape: Shape) -> Cow<'_, str> {
    match &tpl.pieces {
        Some(p) => Cow::Owned(render(p, shape, |_, _, raw| raw.to_string())),
        None => shape.apply(&tpl.text),
    }
}

/// The case shape of the bytes a match spans in `buf`. UTF-8 is read where it lies, since a
/// replacement asked to keep a case is already on the walk that reads the match, and anything else
/// is decoded, which is what an odd byte costs rather than what an odd byte is worth.
fn shape_at(buf: &TextBuf, codec: Codec, s: u64, e: u64) -> Shape {
    let Some(bytes) = buf.read(s..e) else {
        return Shape::None;
    };
    if codec.enc == crate::encoding::Encoding::Utf8 {
        return match std::str::from_utf8(&bytes) {
            Ok(text) => shape_of(text),
            Err(_) => shape_of(&String::from_utf8_lossy(&bytes)),
        };
    }
    shape_of(&codec.decode_lossy(&bytes))
}

/// Ends the run of text collected so far.
fn flush(pieces: &mut Vec<Piece>, lit: &mut String) {
    if !lit.is_empty() {
        pieces.push(Piece::Text(std::mem::take(lit)));
    }
}

/// Resolves `\n`, `\r`, `\t`, `\0` and `\\`; other backslash sequences are kept verbatim.
pub fn unescape(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut it = s.chars().peekable();
    while let Some(c) = it.next() {
        if c != '\\' {
            out.push(c);
            continue;
        }
        match it.peek().copied() {
            Some('n') => out.push('\n'),
            Some('r') => out.push('\r'),
            Some('t') => out.push('\t'),
            Some('0') => out.push('\0'),
            Some('\\') => out.push('\\'),
            _ => {
                out.push('\\');
                continue;
            }
        }
        it.next();
    }
    out
}

impl Template {
    /// Replacement text used exactly as written: no escapes, no `$` references (the command
    /// line's plain-text mode, where `C:\new` is a path, not a line break).
    pub fn verbatim(replacement: &str) -> Template {
        Template {
            raw: replacement.to_string(),
            regex: false,
            text: replacement.to_string(),
            interpolate: false,
            preserve: false,
            pieces: None,
            lines: Vec::new(),
        }
    }

    pub fn new(replacement: &str, regex_mode: bool) -> Template {
        let (pieces, marked) = scan(replacement, regex_mode);
        if !marked {
            let text = unescape(replacement);
            return Template {
                raw: replacement.to_string(),
                regex: regex_mode,
                interpolate: regex_mode && text.contains('$'),
                text,
                preserve: false,
                pieces: None,
                lines: Vec::new(),
            };
        }
        // Only a reference takes its text from the match, so a replacement without one is the same
        // for every match, case markers and all.
        let depends = pieces.iter().any(|x| matches!(x, Piece::Group { .. }));
        Template {
            raw: replacement.to_string(),
            regex: regex_mode,
            text: as_text(&pieces),
            interpolate: regex_mode && depends,
            preserve: false,
            pieces: Some(pieces),
            lines: Vec::new(),
        }
    }

    /// Asks the replacement to be written in the case shape of each match it lands on: what a
    /// case-insensitive sweep of a name or an acronym needs so that `THE`, `The` and `the` do not
    /// all come out alike. Taken `on` from the option a dialog holds, so that no caller
    /// has to branch.
    ///
    /// Only a replacement that reads a group has pieces to walk, and it already has them; the rest
    /// is shaped where its text is written. A template with no markers at all held nothing that
    /// depended on the match, so it was encoded once and never walked — asking for a case is what
    /// ends that.
    pub fn keeping_case(self, on: bool) -> Template {
        let mut tpl = self;
        if !on || tpl.preserve {
            return tpl;
        }
        tpl.preserve = true;
        if tpl.interpolate && tpl.pieces.is_none() {
            let (mut pieces, _) = scan(&tpl.raw, tpl.regex);
            if pieces.is_empty() {
                // An empty replacement still has a piece to say so, which is what keeps the walk
                // from reading it as a template with nothing to expand.
                pieces.push(Piece::Text(String::new()));
            }
            tpl.pieces = Some(pieces);
        }
        tpl
    }

    /// The pattern of a bulk replace, with the lines of the list waiting to be bound to it. Each
    /// line is wrapped in a named group of its own so that a match says which line brought it, and
    /// the group numbers that follows are a matter for the compiled pattern, which is what
    /// [`Pending::bind`] is handed.
    ///
    /// Lines are tried left to right at the byte they begin at, so two of them reaching for the
    /// same place are settled by the order they were written in. `whole` bounds each line as a word
    /// of its own, as a whole-word search of one pattern does. A line of a plain list finds text
    /// rather than a pattern, and its replacement is the text it was typed as, references and
    /// case marks included.
    pub fn pairs(lines: &[Pair], regex: bool, whole: bool) -> Result<Pending, String> {
        if lines.is_empty() {
            return Err(
                "no lines to replace: a list has text to find and text to put on each line".into(),
            );
        }
        let mut alts: Vec<String> = Vec::with_capacity(lines.len());
        let mut named: Vec<(String, Vec<Piece>)> = Vec::with_capacity(lines.len());
        for (n, p) in lines.iter().enumerate() {
            let num = n + 1;
            if p.find.is_empty() {
                return Err(format!("line {num} finds nothing, which is everywhere"));
            }
            let one = if regex {
                p.find.clone()
            } else {
                regex_syntax::escape(&p.find)
            };
            let alt = if whole { bounded(&one, &p.find) } else { one };
            let name = format!("__verilume{num}");
            alts.push(format!("(?P<{name}>{alt})"));
            let (mut pieces, _) = scan(&p.with, regex);
            if pieces.is_empty() {
                // A line that writes nothing still has a piece to say so, which is what tells the
                // empty replacement apart from a match no line of the list answers.
                pieces.push(Piece::Text(String::new()));
            }
            named.push((name, pieces));
        }
        Ok(Pending {
            pattern: alts.join("|"),
            lines: named,
            regex,
            preserve: false,
        })
    }

    /// Replacement bytes (in the document's encoding) for the match `s..e`.
    pub fn expand(&self, buf: &TextBuf, m: &Matcher, s: u64, e: u64) -> Vec<u8> {
        let mut out = Vec::new();
        Expander::new(self, m).expand_into(buf, s, e, &mut out);
        out
    }

    /// What a match is written from: the pieces of a single replacement, or, of a list, the pieces
    /// of the first line whose group took part. The last line of a bound list is keyed on the whole
    /// match, which took part whenever there was a match at all, so a match no line of the list
    /// answers is written back as it stands.
    fn body(&self, caps: &Captures) -> &[Piece] {
        if let Some(p) = &self.pieces {
            return p;
        }
        self.lines
            .iter()
            .find(|(w, _)| caps.get_group(*w).is_some())
            .map(|(_, p)| p.as_slice())
            .unwrap_or_default()
    }
}

/// One line of a bulk-replace list: the text or pattern to find, and what to write where the find
/// lands.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Pair {
    pub find: String,
    pub with: String,
}

/// A bulk replace with its pattern built and its groups not yet numbered. The numbering belongs to
/// the compiled pattern, since how many groups a line captures is a thing the parser answers better
/// than a count of brackets does.
#[derive(Clone, Debug)]
pub struct Pending {
    pattern: String,
    lines: Vec<(String, Vec<Piece>)>,
    regex: bool,
    preserve: bool,
}

impl Pending {
    /// What to search for: the lines of the list in one alternation, each wrapped in a group, which
    /// is asked of the engine as a regex with the word bounds already in it.
    pub fn pattern(&self) -> &str {
        &self.pattern
    }

    /// Asks every line of the list to be written in the case shape of the match it answered, as
    /// [`Template::keeping_case`] does of a single replacement. The lines were scanned when the
    /// list was read, so this only carries the ask to [`Pending::bind`].
    pub fn keeping_case(mut self, on: bool) -> Pending {
        self.preserve = self.preserve || on;
        self
    }

    /// The list as a template, its references moved out of each line's own numbering and into the
    /// numbering the compiled pattern gave its groups.
    pub fn bind(&self, m: &Matcher) -> Result<Template, String> {
        let re = m.regex().ok_or("a bulk replace is searched as a pattern")?;
        let names: Vec<Option<&str>> = re
            .group_info()
            .pattern_names(regex_automata::PatternID::ZERO)
            .collect();
        let at = |want: &str| names.iter().position(|n| *n == Some(want));
        let mut bound: Vec<(usize, Vec<Piece>)> = Vec::with_capacity(self.lines.len() + 1);
        for (i, (name, pieces)) in self.lines.iter().enumerate() {
            let w = at(name)
                .ok_or_else(|| format!("the group of line {} is not in the pattern", i + 1))?;
            // The line's own groups are the ones that opened after its wrapper and before the next,
            // which is all of them for the last line of the list.
            let next = self
                .lines
                .get(i + 1)
                .and_then(|(n, _)| at(n))
                .unwrap_or(names.len());
            let inner = next.saturating_sub(w + 1);
            bound.push((w, renumber(pieces, w, inner, self.regex)));
        }
        bound.push((
            0,
            vec![Piece::Group {
                index: Some(0),
                name: String::new(),
                raw: String::new(),
            }],
        ));
        Ok(Template {
            raw: String::new(),
            regex: self.regex,
            text: String::new(),
            interpolate: true,
            preserve: self.preserve,
            pieces: None,
            lines: bound,
        })
    }
}

/// The references of one line's replacement in the numbering of the whole list: the line's own
/// group `i` is the group `i` after the one that wrapped the line, and a reference past the groups
/// the line has asks for a group that is not there, which writes nothing, as an absent group always
/// does. `$0` is the whole match in either numbering. A line of a plain list is text, and text that
/// names a group is still that text.
fn renumber(pieces: &[Piece], wrapper: usize, inner: usize, regex: bool) -> Vec<Piece> {
    if !regex {
        return vec![Piece::Text(as_text(pieces))];
    }
    pieces
        .iter()
        .cloned()
        .map(|p| match p {
            Piece::Group {
                index: Some(i),
                name,
                raw,
            } if i > 0 => Piece::Group {
                index: Some(if i <= inner { wrapper + i } else { usize::MAX }),
                name,
                raw,
            },
            p => p,
        })
        .collect()
}

/// A pattern bounded as a word, in the shape a whole-word search takes: an ASCII pattern asks for
/// an ASCII boundary, which is what a word of letters, digits and underscores is, and any other
/// asks for the boundary the engine draws between the letters it knows and the rest.
fn bounded(one: &str, raw: &str) -> String {
    if raw.is_ascii() {
        format!(r"(?-u:\b)(?:{one})(?-u:\b)")
    } else {
        format!(r"\b(?:{one})\b")
    }
}

/// The lines of a bulk-replace list: what to find and what to put, apart by a tab, which is how two
/// columns come out of a spreadsheet, or by `=>` where a tab is a thing to type. A line that is
/// empty and one that begins with `#` are a gap and a comment, so a list can be headed; the text of
/// a pair is taken exactly as written, because a list that mends data is not served by spaces it
/// dropped.
pub fn pair_list(text: &str) -> Result<Vec<Pair>, String> {
    let mut out = Vec::new();
    for (n, line) in text.lines().enumerate() {
        let line = line.strip_prefix('\u{feff}').unwrap_or(line);
        if line.trim().is_empty() || line.trim_start().starts_with('#') {
            continue;
        }
        let (find, with) = match line.find('\t') {
            Some(k) => (&line[..k], &line[k + 1..]),
            None => match line.find("=>") {
                Some(k) => (&line[..k], &line[k + 2..]),
                None => {
                    return Err(format!(
                        "line {} has no tab or => between what to find and what to put",
                        n + 1
                    ))
                }
            },
        };
        out.push(Pair {
            find: find.to_string(),
            with: with.to_string(),
        });
    }
    if out.is_empty() {
        return Err("no pair to replace on any line of the list".into());
    }
    Ok(out)
}

/// Expands a [`Template`] for many matches of one search: a replacement that no match can change
/// is encoded once, and capture buffers are reused, so Replace All does no per-match encoding or
/// allocation beyond the output itself.
pub struct Expander<'a> {
    tpl: &'a Template,
    m: &'a Matcher,
    /// The encoded replacement when it does not depend on the match.
    fixed: Option<Vec<u8>>,
    caps: Option<Captures>,
    hay: Vec<u8>,
    interp: Vec<u8>,
}

impl<'a> Expander<'a> {
    pub fn new(tpl: &'a Template, m: &'a Matcher) -> Expander<'a> {
        let codec = m.codec();
        // A replacement no match can change is encoded once. Keeping the case of the match is a way
        // of changing with every one of them, so such a template is always walked.
        let fixed = (!tpl.interpolate && !tpl.preserve).then(|| codec.encode(&tpl.text));
        let caps = if tpl.interpolate {
            m.regex().map(|r| r.create_captures())
        } else {
            None
        };
        Expander {
            tpl,
            m,
            fixed,
            caps,
            hay: Vec::new(),
            interp: Vec::new(),
        }
    }

    /// The replacement when it is the same for every match.
    pub fn fixed(&self) -> Option<&[u8]> {
        self.fixed.as_deref()
    }

    /// Appends the replacement for the match `s..e` to `out`.
    pub fn expand_into(&mut self, buf: &TextBuf, s: u64, e: u64, out: &mut Vec<u8>) {
        if let Some(f) = &self.fixed {
            out.extend_from_slice(f);
            return;
        }
        let codec = self.m.codec();
        let shape = if self.tpl.preserve {
            shape_at(buf, codec, s, e)
        } else {
            Shape::None
        };
        let found = match self.caps.as_mut() {
            Some(caps) => search::captures_into(buf, self.m, s, e, caps, &mut self.hay).is_some(),
            None => false,
        };
        if !found {
            if !self.tpl.lines.is_empty() {
                // A list has no line to answer a match whose groups cannot be read, and the bytes
                // the document holds are the only answer that does not invent one.
                if let Some(b) = buf.read(s..e) {
                    out.extend_from_slice(&b);
                    return;
                }
            }
            // The replacement as written, in the shape of the match where one was asked for, which
            // is the whole of it where there is nothing to read out of the match.
            let want = shaped_text(self.tpl, shape);
            out.extend_from_slice(&codec.encode(&want));
            return;
        }
        let caps = self.caps.as_ref().expect("captures");
        if self.tpl.pieces.is_some() || !self.tpl.lines.is_empty() {
            // The case markers around a reference, the case shape of the match, and the line of a
            // list a match came from, all say what a group's text is written as, which is why this
            // walk is here rather than the library's own interpolation.
            let hay = &self.hay;
            let pieces = self.tpl.body(caps);
            let text = render(pieces, shape, |i, n, _| group_text(caps, hay, i, n));
            out.extend_from_slice(&codec.encode(&text));
            return;
        }
        if codec.enc == crate::encoding::Encoding::Utf8 {
            caps.interpolate_bytes_into(&self.hay, self.tpl.text.as_bytes(), out);
        } else {
            self.interp.clear();
            caps.interpolate_bytes_into(&self.hay, self.tpl.text.as_bytes(), &mut self.interp);
            out.extend_from_slice(&codec.encode(&String::from_utf8_lossy(&self.interp)));
        }
    }
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct ReplaceStats {
    pub count: u64,
    pub bytes_in: u64,
    pub bytes_out: u64,
}

/// Outcome of collecting replacements for in-memory application.
pub enum Collected {
    /// Few enough matches: apply as piece-table edits (undoable).
    Edits(Vec<(Range<u64>, Vec<u8>)>),
    /// More than `threshold` matches: use the streaming path.
    TooMany,
    Cancelled,
}

/// Collects up to `threshold` replacements in `range`.
pub fn collect(
    buf: &TextBuf,
    m: &Matcher,
    tpl: &Template,
    range: Range<u64>,
    threshold: usize,
    cancel: &CancelToken,
    progress: Option<&Progress>,
) -> Collected {
    let mut edits = Vec::new();
    let mut too_many = false;
    let mut exp = Expander::new(tpl, m);
    let end = search::search_forward(buf, m, range, cancel, progress, |s, e| {
        if edits.len() >= threshold {
            too_many = true;
            return false;
        }
        let mut rep = Vec::new();
        exp.expand_into(buf, s, e, &mut rep);
        edits.push((s..e, rep));
        true
    });
    match end {
        SearchEnd::Cancelled | SearchEnd::Unavailable => Collected::Cancelled,
        _ if too_many => Collected::TooMany,
        _ => Collected::Edits(edits),
    }
}

/// First `n` replacements as (offset, before, after) for preview.
pub fn preview(
    buf: &TextBuf,
    m: &Matcher,
    tpl: &Template,
    range: Range<u64>,
    n: usize,
    cancel: &CancelToken,
) -> Vec<(u64, String, String)> {
    let codec = buf.codec;
    let mut out = Vec::new();
    search::search_forward(buf, m, range, cancel, None, |s, e| {
        let before = buf
            .read(s..e.min(s + 200))
            .map(|b| codec.decode_lossy(&b))
            .unwrap_or_default();
        let after = codec.decode_lossy(&tpl.expand(buf, m, s, e));
        out.push((s, before, after));
        out.len() < n
    });
    out
}

/// Replaces every match inside `hay`, a slice the caller holds rather than a document, and
/// returns the new bytes with how many matches went.
///
/// A column of a table is changed this way: a cell's value arrives already decoded and unquoted,
/// so there is no [`TextBuf`] to search, and the cell is all the text there is. That makes its
/// edges its own — `\b`, `^` and `$` speak of the value rather than of the line around it — and
/// takes a match that consumes nothing at the slice's end, where the search of a range of a
/// document stops short of it because the byte after the range belongs to the next window. The end
/// of a value being the end of its text is how a column gains a suffix from `$` and an empty cell
/// gains a value; a `$1` is the cell's own group for the same reason.
///
/// `hay` is in the encoding `m` searches, which for a value already decoded is UTF-8.
pub fn replace_bytes(m: &Matcher, tpl: &Template, hay: &[u8]) -> (Vec<u8>, u64) {
    debug_assert_eq!(m.codec(), Codec::utf8(), "a cell is searched as text");
    // As in [`Expander`]: a replacement no match can change is encoded once, and one capture
    // buffer serves all of them. A replacement asked to keep the case of the match changes with
    // every one of them, so the encoded text is only good where no case was asked for.
    let fixed = (!tpl.preserve).then(|| m.codec().encode(&tpl.text));
    let mut caps = tpl
        .interpolate
        .then(|| m.regex().map(|r| r.create_captures()))
        .flatten();
    let mut out = Vec::with_capacity(hay.len());
    let mut pos = 0usize;
    let mut count = 0u64;
    let mut last_end = None;
    m.find_in(
        hay,
        0,
        0,
        hay.len() + 1,
        hay.len(),
        &mut last_end,
        &mut |s, e| {
            let (s, e) = (s as usize, e as usize);
            out.extend_from_slice(&hay[pos..s]);
            let shape = if tpl.preserve {
                shape_of(&String::from_utf8_lossy(&hay[s..e]))
            } else {
                Shape::None
            };
            if !expand_groups(m, tpl, hay, s..e, shape, &mut caps, &mut out) {
                match &fixed {
                    Some(b) => out.extend_from_slice(b),
                    None => out.extend_from_slice(shaped_text(tpl, shape).as_bytes()),
                }
            }
            pos = e;
            count += 1;
            true
        },
    );
    out.extend_from_slice(&hay[pos..]);
    (out, count)
}

/// Appends the group expansion of the match `at` in `hay` to `out` and says that it did, or says
/// that it did not, leaving the caller to write the replacement as written. Nothing to expand when
/// the template references no group, or when the pattern is not a regex to take groups from.
fn expand_groups(
    m: &Matcher,
    tpl: &Template,
    hay: &[u8],
    at: Range<usize>,
    shape: Shape,
    caps: &mut Option<Captures>,
    out: &mut Vec<u8>,
) -> bool {
    let (s, e) = (at.start, at.end);
    let Some((caps, re)) = caps.as_mut().zip(m.regex()) else {
        return false;
    };
    // The match is looked for again, anchored where the search put it, to have its groups; the
    // search of the slice itself gave the span, which is what is cut out of `hay`.
    re.search_captures(
        &Input::new(hay)
            .range(s..e)
            .anchored(regex_automata::Anchored::Yes),
        caps,
    );
    if !caps.is_match() {
        if !tpl.lines.is_empty() {
            // As on the document: a list writes back the text of a match it cannot read the groups
            // of, rather than the replacement of a line it did not reach.
            out.extend_from_slice(&hay[s..e]);
            return true;
        }
        return false;
    }
    let pieces = tpl.body(caps);
    if !pieces.is_empty() {
        let caps = &*caps;
        out.extend_from_slice(
            render(pieces, shape, |i, n, _| group_text(caps, hay, i, n)).as_bytes(),
        );
        return true;
    }
    caps.interpolate_bytes_into(hay, tpl.text.as_bytes(), out);
    true
}

/// Streams the whole document to `out`, replacing every match in `range`.
/// Returns `Ok(None)` if cancelled.
pub fn replace_all_to<W: Write>(
    buf: &TextBuf,
    m: &Matcher,
    tpl: &Template,
    range: Range<u64>,
    out: &mut W,
    cancel: &CancelToken,
    progress: Option<&Progress>,
) -> io::Result<Option<ReplaceStats>> {
    let mut stats = ReplaceStats {
        bytes_in: buf.len(),
        ..Default::default()
    };
    let mut pos = 0u64;
    let mut err: Option<io::Error> = None;
    let mut scratch = Vec::new();
    // Copies [from, to) to `out`, straight from the search window when it holds those bytes.
    let mut copy = |from: u64,
                    to: u64,
                    hay: &[u8],
                    base: u64,
                    out: &mut W,
                    stats: &mut ReplaceStats|
     -> io::Result<()> {
        if from >= to {
            return Ok(());
        }
        stats.bytes_out += to - from;
        if from >= base && to <= base + hay.len() as u64 {
            return out.write_all(&hay[(from - base) as usize..(to - base) as usize]);
        }
        const STEP: u64 = 4 * 1024 * 1024;
        let mut p = from;
        while p < to {
            let e = (p + STEP).min(to);
            let n = buf
                .read_to(p..e, &mut scratch)
                .ok_or_else(|| io::Error::other("could not read the document"))?;
            out.write_all(&scratch[..n])?;
            p = e;
        }
        Ok(())
    };
    let mut exp = Expander::new(tpl, m);
    let mut rep = Vec::new();
    let end = search::search_forward_ctx(buf, m, range, cancel, progress, |s, e, hay, base| {
        let r = copy(pos, s, hay, base, out, &mut stats).and_then(|_| {
            let rep: &[u8] = if exp.fixed().is_none() {
                rep.clear();
                exp.expand_into(buf, s, e, &mut rep);
                &rep
            } else {
                exp.fixed().unwrap_or_default()
            };
            stats.bytes_out += rep.len() as u64;
            out.write_all(rep)
        });
        if let Err(e) = r {
            err = Some(e);
            return false;
        }
        stats.count += 1;
        pos = e;
        true
    });
    if let Some(e) = err {
        return Err(e);
    }
    match end {
        SearchEnd::Cancelled => return Ok(None),
        SearchEnd::Unavailable => return Err(io::Error::other("could not read the document")),
        _ => {}
    }
    let len = buf.len();
    copy(pos, len, &[], 0, out, &mut stats)?;
    Ok(Some(stats))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::file::{OpenMode, Source};
    use crate::index;
    use crate::search::Query;
    use std::sync::Arc;

    fn buf_with(data: &[u8]) -> (tempfile::NamedTempFile, TextBuf) {
        buf_in(data, Codec::utf8())
    }

    fn buf_in(data: &[u8], codec: Codec) -> (tempfile::NamedTempFile, TextBuf) {
        let mut f = tempfile::NamedTempFile::new().unwrap();
        f.write_all(data).unwrap();
        f.flush().unwrap();
        let src = Arc::new(Source::open(f.path(), OpenMode::Auto).unwrap());
        let idx = index::build_blocking(&src, codec);
        let mut t = TextBuf::new(src, idx, codec);
        t.blocking = true;
        (f, t)
    }

    fn replaced(t: &TextBuf, pattern: &str, regex: bool, tpl: &Template, r: Range<u64>) -> Vec<u8> {
        let q = Query {
            pattern: pattern.into(),
            regex,
            case_sensitive: true,
            ..Default::default()
        };
        let m = Matcher::new(&q, t.codec).unwrap();
        let mut out = Vec::new();
        replace_all_to(t, &m, tpl, r, &mut out, &CancelToken::new(), None)
            .unwrap()
            .unwrap();
        out
    }

    /// The byte order mark is not text: `^` matches at the start of line 1, after it, and
    /// nothing is written in front of it.
    #[test]
    fn a_byte_order_mark_stays_in_front() {
        let codec = Codec::new(
            crate::encoding::Encoding::Utf8,
            crate::encoding::NlByte::Lf,
            3,
        );
        let (_f, t) = buf_in(b"\xEF\xBB\xBFid,x\nb\n", codec);
        let tpl = Template::new("> ", true);
        assert_eq!(
            replaced(&t, "^", true, &tpl, 0..t.len()),
            b"\xEF\xBB\xBF> id,x\n> b\n> "
        );
        let tpl = Template::new("ID,", true);
        assert_eq!(
            replaced(&t, "^id,", true, &tpl, 0..t.len()),
            b"\xEF\xBB\xBFID,x\nb\n"
        );
    }

    /// In a selection that ends at the start of a line, that line is not part of it.
    #[test]
    fn no_empty_match_at_the_end_of_a_selection() {
        let (_f, t) = buf_with(b"a\nb\nc\n");
        let tpl = Template::new("// ", true);
        assert_eq!(replaced(&t, "^", true, &tpl, 0..4), b"// a\n// b\nc\n");
    }

    /// A UTF-16 file with an odd number of bytes (cut off) is searched to its end instead of
    /// looping on the half code unit.
    #[test]
    fn an_odd_length_utf16_file_is_searched_to_the_end() {
        let codec = Codec::new(
            crate::encoding::Encoding::Utf16Le,
            crate::encoding::NlByte::Lf,
            2,
        );
        let (_f, t) = buf_in(b"\xFF\xFEa\x00b", codec);
        let q = Query {
            pattern: "z".into(),
            ..Default::default()
        };
        let m = Matcher::new(&q, codec).unwrap();
        let cancel = CancelToken::new();
        let watchdog = cancel.clone();
        std::thread::spawn(move || {
            std::thread::sleep(std::time::Duration::from_secs(10));
            watchdog.cancel();
        });
        let mut n = 0;
        let end = search::search_forward(&t, &m, 0..t.len(), &cancel, None, |_, _| {
            n += 1;
            true
        });
        assert_eq!((end, n), (SearchEnd::Completed, 0));
    }

    #[test]
    fn a_verbatim_replacement_keeps_backslashes_and_dollars() {
        let (_f, t) = buf_with(br"path C:\old here");
        let tpl = Template::verbatim(r"C:\new $1");
        assert_eq!(
            replaced(&t, r"C:\old", false, &tpl, 0..t.len()),
            br"path C:\new $1 here"
        );
    }

    fn run(data: &[u8], pattern: &str, regex: bool, rep: &str) -> String {
        let (_f, t) = buf_with(data);
        let q = Query {
            pattern: pattern.into(),
            regex,
            case_sensitive: true,
            ..Default::default()
        };
        let m = Matcher::new(&q, Codec::utf8()).unwrap();
        let tpl = Template::new(rep, regex);
        let mut out = Vec::new();
        replace_all_to(
            &t,
            &m,
            &tpl,
            0..t.len(),
            &mut out,
            &CancelToken::new(),
            None,
        )
        .unwrap()
        .unwrap();
        // The batch path must agree with the streaming path.
        if let Collected::Edits(edits) = collect(
            &t,
            &m,
            &tpl,
            0..t.len(),
            1_000_000,
            &CancelToken::new(),
            None,
        ) {
            let batch = t.build_batch(&edits);
            let mut t2 = t.clone();
            t2.apply_batch(batch);
            assert_eq!(t2.read(0..t2.len()).unwrap().as_ref(), out.as_slice());
        } else {
            panic!("expected edits");
        }
        String::from_utf8(out).unwrap()
    }

    #[test]
    fn literal_replace() {
        assert_eq!(run(b"a-b-c", "-", false, "+"), "a+b+c");
        assert_eq!(run(b"a-b-c", "-", false, "$1"), "a$1b$1c");
    }

    #[test]
    fn capture_groups() {
        assert_eq!(
            run(b"2026-10-24", r"(\d+)-(\d+)-(\d+)", true, "$3.$2.$1"),
            "24.10.2026"
        );
        assert_eq!(
            run(b"key=value", r"(?P<k>\w+)=(?P<v>\w+)", true, "${v}=${k}"),
            "value=key"
        );
    }

    /// One `Expander` reuses its capture buffers for every match: many matches of different
    /// lengths, in UTF-8 and in decoded encodings, must expand exactly as one at a time.
    #[test]
    fn expander_reuse_matches_single_expansion() {
        use crate::encoding::{Encoding, NlByte};
        let text: String = (0..300)
            .map(|i| format!("k{i}={} x{}\n", "v".repeat(i % 17), i * 7))
            .collect();
        let encodings = [
            (Encoding::Utf8, Codec::utf8()),
            (
                Encoding::Utf16Le,
                Codec::new(Encoding::Utf16Le, NlByte::Lf, 0),
            ),
            (
                Encoding::Windows1251,
                Codec::new(Encoding::Windows1251, NlByte::Lf, 0),
            ),
        ];
        for (enc, codec) in encodings {
            let data = codec.encode(&text);
            let mut f = tempfile::NamedTempFile::new().unwrap();
            f.write_all(&data).unwrap();
            f.flush().unwrap();
            let src = Arc::new(Source::open(f.path(), OpenMode::Auto).unwrap());
            let idx = index::build_blocking(&src, codec);
            let mut t = TextBuf::new(src, idx, codec);
            t.blocking = true;
            let q = Query {
                pattern: r"(\w+)=(v*) x(\d+)".into(),
                regex: true,
                case_sensitive: true,
                ..Default::default()
            };
            let m = Matcher::new(&q, codec).unwrap();
            for rep in ["[$3|$2|$1]", "fixed"] {
                let tpl = Template::new(rep, true);
                let mut exp = Expander::new(&tpl, &m);
                let mut n = 0;
                search::search_forward(&t, &m, 0..t.len(), &CancelToken::new(), None, |s, e| {
                    let mut out = Vec::new();
                    exp.expand_into(&t, s, e, &mut out);
                    assert_eq!(out, tpl.expand(&t, &m, s, e), "{enc:?} {rep}");
                    n += 1;
                    true
                });
                assert_eq!(n, 300, "{enc:?}");
            }
            let mut out = Vec::new();
            let tpl = Template::new("[$3|$2|$1]", true);
            replace_all_to(
                &t,
                &m,
                &tpl,
                0..t.len(),
                &mut out,
                &CancelToken::new(),
                None,
            )
            .unwrap()
            .unwrap();
            let expected: String = (0..300)
                .map(|i| format!("[{}|{}|k{i}]\n", i * 7, "v".repeat(i % 17)))
                .collect();
            assert_eq!(codec.decode_lossy(&out), expected, "{enc:?}");
        }
    }

    #[test]
    fn escapes() {
        assert_eq!(run(b"a,b,c", ",", false, "\\n"), "a\nb\nc");
        assert_eq!(run(b"a,b", ",", false, "\\t\\\\"), "a\t\\b");
    }

    #[test]
    fn empty_matches_grow_file() {
        assert_eq!(run(b"ab\ncd\n", "^", true, "> "), "> ab\n> cd\n> ");
        assert_eq!(run(b"abc", "x*", true, "-"), "-a-b-c-");
    }

    #[test]
    fn shrink_to_nothing() {
        assert_eq!(run(b"xxxx", "x", false, ""), "");
    }

    #[test]
    fn threshold_switches_to_streaming() {
        let (_f, t) = buf_with(&b"a ".repeat(1000));
        let q = Query {
            pattern: "a".into(),
            case_sensitive: true,
            ..Default::default()
        };
        let m = Matcher::new(&q, Codec::utf8()).unwrap();
        let tpl = Template::new("b", false);
        assert!(matches!(
            collect(&t, &m, &tpl, 0..t.len(), 10, &CancelToken::new(), None),
            Collected::TooMany
        ));
    }

    #[test]
    fn cancel_leaves_no_result() {
        let (_f, t) = buf_with(b"aaaa");
        let q = Query {
            pattern: "a".into(),
            case_sensitive: true,
            ..Default::default()
        };
        let m = Matcher::new(&q, Codec::utf8()).unwrap();
        let c = CancelToken::new();
        c.cancel();
        let mut out = Vec::new();
        assert!(
            replace_all_to(&t, &m, &Template::new("b", false), 0..4, &mut out, &c, None)
                .unwrap()
                .is_none()
        );
    }

    fn in_slice(data: &str, q: &Query, rep: &str) -> (String, u64) {
        let m = Matcher::new(q, Codec::utf8()).unwrap();
        let tpl = Template::new(rep, q.regex);
        let (out, n) = replace_bytes(&m, &tpl, data.as_bytes());
        (String::from_utf8(out).unwrap(), n)
    }

    fn pat(pattern: &str) -> Query {
        Query {
            pattern: pattern.into(),
            case_sensitive: true,
            ..Default::default()
        }
    }

    fn rex(pattern: &str) -> Query {
        Query {
            regex: true,
            ..pat(pattern)
        }
    }

    /// A slice is replaced in as the whole text there is: nothing outside it is read, and the
    /// count says how much of it went.
    #[test]
    fn replacing_a_slice_of_its_own() {
        assert_eq!(in_slice("banana", &pat("a"), "o"), ("bonono".into(), 3));
        assert_eq!(in_slice("xyz", &pat("q"), "o"), ("xyz".into(), 0));
        // Empty matches, which is how a column gets a prefix on every value.
        assert_eq!(in_slice("ab", &rex("^"), "> "), ("> ab".into(), 1));
        assert_eq!(in_slice("abc", &rex("x*"), "-"), ("-a-b-c-".into(), 4));
        // Case folds over the slice's own characters.
        let ci = Query {
            case_sensitive: false,
            ..pat("ok")
        };
        assert_eq!(in_slice("OK here ok", &ci, "no"), ("no here no".into(), 2));
    }

    /// `$1` of a cell is the cell's own group, and a match that would need a byte beyond the
    /// cell's edge — which is what a column has — is not a match here.
    #[test]
    fn a_slice_sees_only_its_own_edges() {
        assert_eq!(
            in_slice("foo-bar baz", &rex(r"(\w+)-(\w+)"), "$2 $1"),
            ("bar foo baz".into(), 1)
        );
        // `^` and `$` are the cell's edges, not the line's.
        assert_eq!(in_slice("42", &rex(r"^(\d+)$"), "[$1]"), ("[42]".into(), 1));
        assert_eq!(
            in_slice("x42", &rex(r"(\d+)$"), "[$1]"),
            ("x[42]".into(), 1)
        );
        // A whole word is a word the cell holds all of.
        let ww = Query {
            whole_word: true,
            ..pat("cat")
        };
        assert_eq!(in_slice("cat", &ww, "dog"), ("dog".into(), 1));
        assert_eq!(in_slice("catfish", &ww, "dog"), ("catfish".into(), 0));
        // A reference to a group a literal search cannot fill writes the text as written.
        let lit = Matcher::new(&pat("a"), Codec::utf8()).unwrap();
        let (out, n) = replace_bytes(&lit, &Template::new("[$1]", true), b"ba");
        assert_eq!((String::from_utf8(out).unwrap(), n), ("b[$1]".into(), 1));
    }

    /// The case markers of a replacement: `\u` and `\l` ask the next character written, from
    /// wherever it comes, to change its case, and `\U`, `\L` and `\E` ask it of all that follow.
    #[test]
    fn case_markers_shape_the_text() {
        // What a reference brought back is written in the case it was asked for.
        assert_eq!(
            in_slice("ab cd", &rex(r"([a-z]+)"), r"\u$1"),
            ("Ab Cd".into(), 2)
        );
        assert_eq!(
            in_slice("ab cd", &rex(r"([a-z]+)"), r"\U$1"),
            ("AB CD".into(), 2)
        );
        assert_eq!(
            in_slice("ab cd", &rex(r"([a-z]+)"), r"\U$1\E-"),
            ("AB- CD-".into(), 2)
        );
        // `\l` asks the one character after it and `\L` every character after it, which `\E` stops.
        assert_eq!(
            in_slice("AB CD", &rex(r"([A-Z]+)"), r"\l$1"),
            ("aB cD".into(), 2)
        );
        assert_eq!(
            in_slice("AB CD", &rex(r"([A-Z]+)"), r"\L$1\E."),
            ("ab. cd.".into(), 2)
        );
        // The text written around them, with nothing to match at all.
        assert_eq!(in_slice("x", &rex("x"), r"\uabc"), ("Abc".into(), 1));
        assert_eq!(in_slice("x", &rex("x"), r"\Uabc\Ede"), ("ABCde".into(), 1));
        assert_eq!(in_slice("abc", &rex("b"), r"\ufoo"), ("aFooc".into(), 1));
        // The escapes keep their own shape beside a marker, and a backslash that names nothing an
        // escape keeps the character after it, however many bytes that character is.
        assert_eq!(in_slice("x", &rex("x"), r"\u\\b"), ("\\b".into(), 1));
        assert_eq!(in_slice("x", &rex("x"), r"\u\0a"), ("\u{0}a".into(), 1));
        assert_eq!(in_slice("x", &rex("x"), r"\u\d"), ("\\d".into(), 1));
        assert_eq!(in_slice("x", &rex("x"), r"\u\éa"), ("\\éa".into(), 1));
        // A reference that brought nothing leaves the marker waiting for the next character, which
        // is the reason `$1` of a group that did not match does not eat the `\u` meant for `z`.
        assert_eq!(in_slice("b", &rex(r"(a)?b"), r"$1\uz"), ("Z".into(), 1));
        // A character with no case of its own is the character the marker was for, as in Perl.
        assert_eq!(in_slice("x", &rex("x"), r"\u$$z"), ("$z".into(), 1));
        assert_eq!(in_slice("x", &rex("x"), r"\t\uy"), ("\tY".into(), 1));
        // `${1}` is the reference `1` with the `a` after it, where `$1a` is the reference `1a`.
        assert_eq!(
            in_slice("ab", &rex(r"([a-z]+)"), r"\u${1}a"),
            ("Aba".into(), 1)
        );
        assert_eq!(in_slice("ab", &rex(r"([a-z]+)"), r"\U$1a"), ("".into(), 1));
        // The case a character has is not always one character, which `\U` on `ß` shows.
        assert_eq!(in_slice("ß", &rex(r"(ß)"), r"\U$1"), ("SS".into(), 1));
        // A letter typed after a reference belongs to its name, so braces and `\E` are what leave
        // the `ss` as an ending of its own.
        assert_eq!(
            in_slice("straße", &rex(r"(stra)ße"), r"\U${1}\Ess"),
            ("STRAss".into(), 1)
        );
    }

    /// The streaming path writes the same replacement as the slice of a column, in either encoding,
    /// because a reference comes back as text before it is written down again.
    #[test]
    fn case_markers_reach_the_document() {
        let (_f, t) = buf_with(b"alpha beta\n");
        let tpl = Template::new(r"\u$1!", true);
        assert_eq!(
            replaced(&t, r"([a-z]+)", true, &tpl, 0..t.len()),
            b"Alpha! Beta!\n"
        );
        let codec = Codec::new(
            crate::encoding::Encoding::Utf16Le,
            crate::encoding::NlByte::Lf,
            0,
        );
        let data: Vec<u8> = "alpha\n"
            .encode_utf16()
            .flat_map(|u| u.to_le_bytes())
            .collect();
        let (_f, t) = buf_in(&data, codec);
        let tpl = Template::new(r"\U$1\E-", true);
        let want: Vec<u8> = "ALPHA-\n"
            .encode_utf16()
            .flat_map(|u| u.to_le_bytes())
            .collect();
        assert_eq!(replaced(&t, r"([a-z]+)", true, &tpl, 0..t.len()), want);
    }

    /// A replacement asked of a plain-text search keeps the backslashes typed into it: the markers
    /// belong to the regex mode, and `C:\Users` is a folder rather than a demand on the case of
    /// what follows it.
    #[test]
    fn a_plain_search_leaves_the_markers_alone() {
        assert_eq!(
            in_slice("x", &pat("x"), r"C:\Users"),
            ("C:\\Users".into(), 1)
        );
        assert_eq!(in_slice("x", &pat("x"), r"\uabc"), ("\\uabc".into(), 1));
        assert_eq!(in_slice("x", &pat("x"), r"a\Eb"), ("a\\Eb".into(), 1));
        // The escapes that were always resolved stay resolved, marker letters or not.
        assert_eq!(in_slice("x", &pat("x"), r"a\nb\\c"), ("a\nb\\c".into(), 1));
        // A regex search is where the marker means what Perl makes it mean.
        assert_eq!(in_slice("x", &rex("x"), r"\uabc"), ("Abc".into(), 1));
    }

    /// The lines of a list applied to a slice in one pass, which is how a cell and a column are
    /// changed; a document takes the same template on the streaming path.
    fn in_pairs(data: &str, list: &[(&str, &str)], regex: bool, whole: bool) -> (String, u64) {
        let lines: Vec<Pair> = list
            .iter()
            .map(|(f, w)| Pair {
                find: (*f).into(),
                with: (*w).into(),
            })
            .collect();
        let pending = Template::pairs(&lines, regex, whole).unwrap();
        let q = Query {
            pattern: pending.pattern().to_string(),
            regex: true,
            case_sensitive: true,
            ..Default::default()
        };
        let m = Matcher::new(&q, Codec::utf8()).unwrap();
        let tpl = pending.bind(&m).unwrap();
        let (out, n) = replace_bytes(&m, &tpl, data.as_bytes());
        (String::from_utf8(out).unwrap(), n)
    }

    /// A bulk replace: every line of a list is looked for at every byte in one pass over the text,
    /// the line that begins earliest wins its place, and what a line wrote is not looked at again.
    #[test]
    fn a_pair_list_replaces_in_one_pass() {
        // Two columns, tab apart, which is how they come out of a spreadsheet.
        assert_eq!(
            in_pairs(
                "cat dog",
                &[("cat", "feline"), ("dog", "canine")],
                false,
                false
            ),
            ("feline canine".into(), 2)
        );
        // A line with nothing on its right deletes what it finds.
        assert_eq!(
            in_pairs("cat", &[("cat", "")], false, false),
            ("".into(), 1)
        );
        // One pass rather than a pass per line: the `a` a line wrote is not the `a` the next line
        // would replace again, which is what keeps a list of mends from cascading into each other.
        assert_eq!(
            in_pairs("ab", &[("ab", "a"), ("a", "b")], false, false),
            ("a".into(), 1)
        );
        // Where two lines begin at the same byte the one written first in the list speaks, and
        // where they begin at different bytes the earlier byte decides, however the list ran.
        assert_eq!(
            in_pairs("ab", &[("a", "A"), ("ab", "B")], false, false),
            ("Ab".into(), 1)
        );
        assert_eq!(
            in_pairs("ab", &[("ab", "B"), ("a", "A")], false, false),
            ("B".into(), 1)
        );
        assert_eq!(
            in_pairs("cat", &[("at", "AT"), ("cat", "kit")], false, false),
            ("kit".into(), 1)
        );
        // The finding side of a plain list is text, so a dot asks for a dot.
        assert_eq!(
            in_pairs("a.b aXb", &[("a.b", "X")], false, false),
            ("X aXb".into(), 1)
        );
        // A regex line gives its groups to its own replacement, numbered from the line rather than
        // from the whole list, so a later line's `$1` is that line's own first group.
        assert_eq!(
            in_pairs("2026-12", &[(r"(\d+)-(\d+)", "$2/$1")], true, false),
            ("12/2026".into(), 1)
        );
        assert_eq!(
            in_pairs(
                "ab x",
                &[(r"(a)(b)", "-$2$1-"), (r"(x)", "[$1]")],
                true,
                false
            ),
            ("-ba- [x]".into(), 2)
        );
        // A line that never matches is not in the way of the lines that do.
        assert_eq!(
            in_pairs(
                "a1 b22",
                &[("q", ""), (r"([a-z])(\d+)", "$2$1")],
                true,
                false
            ),
            ("1a 22b".into(), 2)
        );
        // A reference past the groups the line has writes nothing, as an absent group always does,
        // and a name belongs to the line that declared it.
        assert_eq!(
            in_pairs("ab", &[(r"([a-z])", "[$3]")], true, false),
            ("[][]".into(), 2)
        );
        assert_eq!(
            in_pairs("2026", &[(r"(?P<y>\d+)", "${y}AD")], true, false),
            ("2026AD".into(), 1)
        );
        // A case marker is asked of a line's replacement as of any other, and on a plain line it
        // stays the text it was typed as.
        assert_eq!(
            in_pairs("cat", &[("cat", r"\u$0!")], true, false),
            ("Cat!".into(), 1)
        );
        assert_eq!(
            in_pairs("cat", &[("cat", r"\U$0!")], true, false),
            ("CAT!".into(), 1)
        );
        assert_eq!(
            in_pairs("cat", &[("cat", r"\uC")], false, false),
            ("\\uC".into(), 1)
        );
        // Word bounds are each line's own, so a bounded line leaves a longer word alone.
        assert_eq!(
            in_pairs("cat cataract", &[("cat", "kit")], false, true),
            ("kit cataract".into(), 1)
        );
        assert_eq!(
            in_pairs("cat cataract", &[("cat", "kit")], false, false),
            ("kit kitaract".into(), 2)
        );
    }

    /// What a list refuses before anything is searched: a line that finds nothing would answer
    /// every byte of the text, a list of no lines has nothing to do, and a line that does not parse
    /// is the engine's own error to tell.
    #[test]
    fn a_pair_list_refuses_what_it_cannot_apply() {
        let one = |f: &str| {
            vec![Pair {
                find: f.into(),
                with: "x".into(),
            }]
        };
        assert!(Template::pairs(&[], false, false).is_err());
        assert!(Template::pairs(&one(""), false, false).is_err());
        let bad = Template::pairs(&one(r"(a"), true, false).unwrap();
        let q = Query {
            pattern: bad.pattern().to_string(),
            regex: true,
            ..Default::default()
        };
        assert!(Matcher::new(&q, Codec::utf8()).is_err());
    }

    /// A bulk list bounds a word the way a whole-word search does, on both sides of the rule: an
    /// ASCII term breaks before a letter the ASCII class does not know, and a term written with a
    /// letter outside ASCII is bounded by the letters the engine itself recognises. The first half
    /// is why the rule is said out loud where the switch is: a list that mends `caf` takes the
    /// start of `café` with it and leaves the accent behind.
    #[test]
    fn pairs_bound_words_like_a_whole_word_search() {
        let (out, n) = in_pairs(
            "caf café 数据库 数据",
            &[("caf", "C"), ("数据", "S")],
            false,
            true,
        );
        assert_eq!(n, 3, "{out}");
        assert_eq!(out, "C Cé 数据库 S");
    }

    /// The list as it is pasted or typed: two columns apart by a tab or by `=>`, the gaps and the
    /// comments skipped, and the text of a pair kept exactly as written.
    #[test]
    fn a_pair_list_is_read_line_by_line() {
        let got = pair_list("# names\n\ncat\tfeline\ndog => canine\n").unwrap();
        assert_eq!(got.len(), 2);
        assert_eq!(
            got[0],
            Pair {
                find: "cat".into(),
                with: "feline".into()
            }
        );
        // Spaces belong to the data, so a list that dropped them would write other text.
        assert_eq!(
            got[1],
            Pair {
                find: "dog ".into(),
                with: " canine".into()
            }
        );
        // A tab is the split wherever it is, and the first of either says where.
        assert_eq!(
            pair_list("a=>b\tc").unwrap(),
            vec![Pair {
                find: "a=>b".into(),
                with: "c".into()
            }]
        );
        assert_eq!(
            pair_list("a\tb\tc").unwrap(),
            vec![Pair {
                find: "a".into(),
                with: "b\tc".into()
            }]
        );
        // Windows line endings, and the mark some editors put at the start of a file.
        assert_eq!(pair_list("a\t1\r\nb\t2\r\n").unwrap().len(), 2);
        assert_eq!(pair_list("\u{feff}a\t1").unwrap()[0].find, "a");
        assert!(pair_list("nothing here\n").is_err());
        assert!(pair_list("").is_err());
        assert!(pair_list("# only a comment\n").is_err());
    }

    /// A list reaches the document as it reaches a cell, and the search's own flags reach it too:
    /// what a case-insensitive search finds, a line writes as the line says.
    #[test]
    fn a_pair_list_reaches_the_document() {
        let lines = vec![
            Pair {
                find: "cat".into(),
                with: "fox".into(),
            },
            Pair {
                find: "dog".into(),
                with: "owl".into(),
            },
        ];
        let pending = Template::pairs(&lines, false, false).unwrap();
        let pat = pending.pattern().to_string();
        let (_f, t) = buf_with(b"cat dog\ncat\n");
        let q = Query {
            pattern: pat.clone(),
            regex: true,
            ..Default::default()
        };
        let m = Matcher::new(&q, t.codec).unwrap();
        let tpl = pending.bind(&m).unwrap();
        assert_eq!(
            replaced(&t, &pat, true, &tpl, 0..t.len()),
            b"fox owl\nfox\n"
        );
        // A fold is the search's own, so it is asked of the matcher the list was bound to rather
        // than of the helper, which searches its pattern for case.
        let up = |case: bool| {
            let q = Query {
                pattern: pat.clone(),
                regex: true,
                case_sensitive: case,
                ..Default::default()
            };
            let (_f, buf) = buf_with(b"CAT Dog\n");
            let m = Matcher::new(&q, buf.codec).unwrap();
            let tpl = pending.bind(&m).unwrap();
            let mut out = Vec::new();
            replace_all_to(
                &buf,
                &m,
                &tpl,
                0..buf.len(),
                &mut out,
                &CancelToken::new(),
                None,
            )
            .unwrap()
            .unwrap();
            out
        };
        assert_eq!(up(false), b"fox owl\n".as_slice());
        assert_eq!(up(true), b"CAT Dog\n".as_slice());
    }

    /// A search that does not care about case, which is when a replacement can be asked for one
    /// writing and get three shapes back.
    fn ci(pattern: &str, regex: bool) -> Query {
        Query {
            pattern: pattern.into(),
            regex,
            case_sensitive: false,
            ..Default::default()
        }
    }

    /// A slice replaced with each match's own case kept, which is what the option asks
    /// the engine for.
    fn keeping(data: &str, q: &Query, rep: &str) -> (String, u64) {
        let m = Matcher::new(q, Codec::utf8()).unwrap();
        let tpl = Template::new(rep, q.regex).keeping_case(true);
        let (out, n) = replace_bytes(&m, &tpl, data.as_bytes());
        (String::from_utf8(out).unwrap(), n)
    }

    /// Three spellings of one word, each answered in its own shape, and a writing of no single
    /// shape, which has nothing to keep and so takes the replacement as it was typed.
    #[test]
    fn a_replacement_can_keep_the_case_of_the_match() {
        let cat = ci("cat", false);
        assert_eq!(
            keeping("THE cat sat", &cat, "dog"),
            ("THE dog sat".into(), 1)
        );
        assert_eq!(
            keeping("THE CAT SAT", &cat, "dog"),
            ("THE DOG SAT".into(), 1)
        );
        assert_eq!(
            keeping("The Cat Sat", &cat, "dog"),
            ("The Dog Sat".into(), 1)
        );
        assert_eq!(
            keeping("the cAt sat", &cat, "dog"),
            ("the dog sat".into(), 1)
        );
        // Several matches of one walk each keep their own shape, which is the whole point of the
        // option: a name swept through a file is written as the file wrote it each time.
        assert_eq!(
            keeping("Cat, cat and CAT", &cat, "dog"),
            ("Dog, dog and DOG".into(), 3)
        );
        // A title shape asks its first character up and every character after it down, so a
        // replacement that begins elsewhere than a letter is shaped as the match it answers was.
        assert_eq!(keeping("Cat", &cat, "1st dog"), ("1st dog".into(), 1));
        assert_eq!(keeping("CAT", &cat, "1st dog"), ("1ST DOG".into(), 1));
        // Case is a thing letters have, which is why a match of none leaves the writing alone, and
        // why a letterless replacement has nothing to shape.
        assert_eq!(keeping("CAT", &cat, "12"), ("12".into(), 1));
        assert_eq!(keeping("cat", &cat, ""), ("".into(), 1));
    }

    /// The shape is read over the letters the text actually has, and a writing is shaped by the
    /// alphabet's own rule, which is what lets `ß` come back as `SS` where the match
    /// was written up.
    #[test]
    fn a_kept_case_follows_the_alphabet_of_the_text() {
        let umlaut = ci("über", false);
        assert_eq!(keeping("ÜBER", &umlaut, "unter"), ("UNTER".into(), 1));
        assert_eq!(keeping("Über", &umlaut, "unter"), ("Unter".into(), 1));
        assert_eq!(keeping("über", &umlaut, "Unter"), ("unter".into(), 1));
        assert_eq!(keeping("ÜBER", &umlaut, "straße"), ("STRASSE".into(), 1));
        // A match whose own letters do not fall into one shape has nothing to keep, and the ß in
        // the middle of `STRAßE` is exactly that: a letter with no case of the run it stands in.
        assert_eq!(
            keeping("STRAßE", &ci("straße", false), "heiss"),
            ("heiss".into(), 1)
        );
    }

    /// A marker and the option both say what case to write, and they are not asked at the same
    /// level: a marker speaks of a character the replacement typed, and the shape only of the
    /// characters nothing was said about, which is what lets one replacement carry both. A
    /// plain-text search reads no markers, so this asked of one that does.
    #[test]
    fn a_case_marker_outranks_a_kept_case() {
        let cat = ci("cat", true);
        assert_eq!(keeping("CAT", &cat, r"\ldog"), ("dOG".into(), 1));
        assert_eq!(keeping("cat", &cat, r"\Udog"), ("DOG".into(), 1));
        assert_eq!(keeping("CAT", &cat, r"\Ldo\Eg"), ("doG".into(), 1));
        assert_eq!(keeping("Cat", &cat, r"\udog"), ("Dog".into(), 1));
        // The shape stops where the marker's say stops, and does not resume past the whole match,
        // so a writing that was typed to be read as it stands is left to be read that way.
        assert_eq!(keeping("CAT", &cat, r"\Ldog\E"), ("dog".into(), 1));
    }

    /// A reference brings text out of the match, and the shape that came from that same match says
    /// how it is written along with the rest, which is the part a library's own interpolation
    /// cannot do and the reason this walk exists.
    #[test]
    fn a_reference_of_a_kept_case_wears_the_shape_too() {
        let one = ci("(the) cat", true);
        assert_eq!(
            keeping("THE CAT SAT", &one, "$1 dog"),
            ("THE DOG SAT".into(), 1)
        );
        assert_eq!(
            keeping("The cat sat", &one, "$1 dog"),
            ("The dog sat".into(), 1)
        );
        // A marker still rules where it spoke, so a name taken up can sit beside a word left down.
        assert_eq!(
            keeping("THE cat", &one, r"\U$1\E dog"),
            ("THE dog".into(), 1)
        );
        // `$0` of a shaped writing is the match, which is what the shape was read from.
        assert_eq!(
            keeping("Cat", &ci("cat", true), "$0 dog"),
            ("Cat dog".into(), 1)
        );
    }

    /// A replacement that references nothing the match can answer is written as it was typed, in
    /// the shape of the match. A match of no text at all, which is what the start of a line is, has
    /// no shape to give it, so a prefix put in front of every line stands exactly
    /// as it was written.
    #[test]
    fn an_empty_match_has_no_case_to_pass_on() {
        let edge = ci("^", true);
        assert_eq!(keeping("cat\nDog", &edge, "x "), ("x cat\nx Dog".into(), 2));
        assert_eq!(
            keeping("cat\nDog", &edge, r"\Ux y"),
            ("X Ycat\nX YDog".into(), 2)
        );
        // A match of letters carries its shape over the rest of the writing, digits and marks
        // included, since it was the letters that decided the shape in the first place.
        assert_eq!(
            keeping("THE42!", &ci("[a-z0-9]{5}", true), "dog"),
            ("DOG!".into(), 1)
        );
        // A match of no letters at all has nothing to keep, which is why a run over digits alone
        // writes the replacement as it was typed.
        assert_eq!(
            keeping("cat 42", &ci("42", false), "dogs"),
            ("cat dogs".into(), 1)
        );
    }

    /// The two paths a Replace All can take — the stream that writes the file and the batch of
    /// edits a small run makes — both read the case through the document, so a kept case reaches
    /// the file the same way in both, whatever the encoding the file is in.
    #[test]
    fn a_kept_case_reaches_the_document() {
        let doc = |data: &[u8], codec: Codec, pattern: &str, rep: &str| -> String {
            let (_f, t) = buf_in(data, codec);
            let q = ci(pattern, false);
            let m = Matcher::new(&q, t.codec).unwrap();
            let tpl = Template::new(rep, false).keeping_case(true);
            let mut out = Vec::new();
            replace_all_to(
                &t,
                &m,
                &tpl,
                0..t.len(),
                &mut out,
                &CancelToken::new(),
                None,
            )
            .unwrap()
            .unwrap();
            if let Collected::Edits(edits) = collect(
                &t,
                &m,
                &tpl,
                0..t.len(),
                1_000_000,
                &CancelToken::new(),
                None,
            ) {
                let mut t2 = t.clone();
                let batch = t2.build_batch(&edits);
                t2.apply_batch(batch);
                assert_eq!(t2.read(0..t2.len()).unwrap().as_ref(), out.as_slice());
            } else {
                panic!("a small run is expected to answer with its edits");
            }
            codec.decode_lossy(&out)
        };
        assert_eq!(
            doc(b"THE cat\nThe cat\nthe cat\n", Codec::utf8(), "cat", "dog"),
            "THE dog\nThe dog\nthe dog\n"
        );
        // The shape came from the match, not from the pattern, so a word the file spells three ways
        // is mended by one run of one replacement.
        assert_eq!(
            doc(b"THE END\nThe End\n", Codec::utf8(), "end", "finish"),
            "THE FINISH\nThe Finish\n"
        );
        let u16 = Codec::new(
            crate::encoding::Encoding::Utf16Le,
            crate::encoding::NlByte::Lf,
            2,
        );
        let le: Vec<u8> = "THE cat\n"
            .encode_utf16()
            .flat_map(|u| u.to_le_bytes())
            .collect();
        assert_eq!(doc(&le, u16, "cat", "dog"), "THE dog\n");
    }

    /// A list of pairs keeps the shape of each line's own match, which is what a bulk mend of a
    /// name needs when the text has it in more than one case, and the writing of a pair stays
    /// otherwise as the list typed it.
    #[test]
    fn a_pair_list_keeps_the_case_of_each_line() {
        let lines = vec![
            Pair {
                find: "cat".into(),
                with: "fox".into(),
            },
            Pair {
                find: "dog".into(),
                with: "owl".into(),
            },
        ];
        let pending = Template::pairs(&lines, false, false)
            .unwrap()
            .keeping_case(true);
        let pat = pending.pattern().to_string();
        let q = ci(&pat, true);
        let m = Matcher::new(&q, Codec::utf8()).unwrap();
        let tpl = pending.bind(&m).unwrap();
        let (out, n) = replace_bytes(&m, &tpl, b"The CAT and a dog".as_slice());
        assert_eq!(
            (String::from_utf8(out).unwrap(), n),
            ("The FOX and a owl".into(), 2)
        );
        // The shape follows each match of the walk rather than the list as a whole, so one line of
        // it mends a name the file spells three ways.
        let (out, n) = replace_bytes(&m, &tpl, b"The CAT and a DOG".as_slice());
        assert_eq!(
            (String::from_utf8(out).unwrap(), n),
            ("The FOX and a OWL".into(), 2)
        );
        // Bound to a search that does care about case, the list finds what it was typed to find and
        // nothing else, which is where the shape came from in the first place.
        let (same, n) = replace_bytes(
            &Matcher::new(&pat_case(&pat), Codec::utf8()).unwrap(),
            &tpl,
            b"The CAT and a DOG".as_slice(),
        );
        assert_eq!(
            (String::from_utf8(same).unwrap(), n),
            ("The CAT and a DOG".into(), 0)
        );
    }

    /// The case-sensitive query of a pattern, for the one place a list is asked of a search that
    /// does care, beside the same list bound to one that does not.
    fn pat_case(pattern: &str) -> Query {
        Query {
            pattern: pattern.into(),
            regex: true,
            case_sensitive: true,
            ..Default::default()
        }
    }

    /// The plain-text mode the command line uses when no `-E` was given: the replacement is the
    /// text it was typed as, escapes and references included, and only its case comes
    /// from the match.
    #[test]
    fn a_verbatim_replacement_can_keep_a_case() {
        let m = Matcher::new(&ci("cat", false), Codec::utf8()).unwrap();
        let tpl = Template::verbatim(r"C:\new $1").keeping_case(true);
        let (out, n) = replace_bytes(&m, &tpl, b"THE CAT sat".as_slice());
        assert_eq!(
            (String::from_utf8(out).unwrap(), n),
            (r"THE C:\NEW $1 sat".into(), 1)
        );
        // A template that was never asked keeps every one of its bytes as it stands, which is what
        // lets the dialogs hand the flag over without branching.
        let plain = Template::verbatim(r"C:\new $1");
        let (out, _) = replace_bytes(&m, &plain.keeping_case(false), b"THE CAT sat".as_slice());
        assert_eq!(String::from_utf8(out).unwrap(), r"THE C:\new $1 sat");
    }
}
