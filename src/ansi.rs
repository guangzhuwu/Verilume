//! ANSI escape sequences read back: the colours a program writes into its output, and the text
//! each colour covers.
//!
//! A log copied out of a terminal, the output of a build, anything a program wrote while it was
//! coloured, is full of sequences like `ESC [ 3 1 m`. Read as text they are junk between the words;
//! read as the terminal reads them they are the reason the line was red. This module answers what a
//! line is made of: pieces of text with the style the sequences asked for, and the sequences
//! themselves marked apart so the interface can dim or drop them.
//!
//! Only sequences that say how text looks (SGR, `m`) change a style. Every other escape is still
//! recognised — a cursor movement, a screen clear, a hyperlink, a charset shift — because a log is
//! full of them and none of them is text. [`strip`] removes them all, which is what a file like
//! that needs before it reads as a file again.
//!
//! Colours answer as the terminal's own numbers, never as pixels: the interface turns them into a
//! colour for its theme, and a command-line answer keeps the same numbers.

use std::ops::Range;

/// The escape byte a sequence starts with.
pub const ESC: u8 = 0x1b;

/// A colour an escape sequence asked for.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Color {
    /// One of the terminal's sixteen: 0–7 the named eight, 8–15 their bright forms.
    Ansi(u8),
    /// One of the 256-colour palette (`38;5;n`), where 0–15 are the sixteen.
    Fixed(u8),
    /// Twenty-four-bit colour (`38;2;r;g;b`).
    Rgb(u8, u8, u8),
}

/// How a sequence asked the text to look. Attributes the interface cannot show (a blink) are
/// parsed and dropped, so the attributes that remain are the ones a window can honour.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct Style {
    pub fg: Option<Color>,
    pub bg: Option<Color>,
    pub bold: bool,
    pub faint: bool,
    pub italic: bool,
    pub underline: bool,
    pub strike: bool,
    /// Swap the two colours, as `7` asks.
    pub inverse: bool,
    /// Show nothing of the text, as `8` asks: it still takes its place.
    pub hidden: bool,
}

impl Style {
    /// The style after one sequence's parameters.
    pub fn sgr(&self, params: &[u16]) -> Style {
        let mut s = *self;
        let mut i = 0;
        while i < params.len() {
            let p = params[i];
            i += 1;
            match p {
                0 => s = Style::default(),
                1 => s.bold = true,
                2 => s.faint = true,
                3 => s.italic = true,
                4 => s.underline = true,
                // 5 and 6 blink, which no window animates, and 21 means different things in
                // different terminals; both are read and left alone rather than guessed at.
                7 => s.inverse = true,
                8 => s.hidden = true,
                9 => s.strike = true,
                22 => {
                    s.bold = false;
                    s.faint = false;
                }
                23 => s.italic = false,
                24 => s.underline = false,
                27 => s.inverse = false,
                28 => s.hidden = false,
                29 => s.strike = false,
                30..=37 => s.fg = Some(Color::Ansi((p - 30) as u8)),
                39 => s.fg = None,
                40..=47 => s.bg = Some(Color::Ansi((p - 40) as u8)),
                49 => s.bg = None,
                90..=97 => s.fg = Some(Color::Ansi((p - 90 + 8) as u8)),
                100..=107 => s.bg = Some(Color::Ansi((p - 100 + 8) as u8)),
                109 => s.bg = None,
                38 | 48 => {
                    let put = |s: &mut Style, c: Color| {
                        if p == 38 {
                            s.fg = Some(c);
                        } else {
                            s.bg = Some(c);
                        }
                    };
                    // `;5;n`, `;2;r;g;b`, and the same with colons, which every separator is to it.
                    // The numbers of the colour are taken here, so they are not read again as
                    // attributes — `38;5;208` is one colour, not a faint 208.
                    match params.get(i) {
                        Some(5) => match params.get(i + 1) {
                            Some(n) => {
                                put(&mut s, Color::Fixed(*n as u8));
                                i += 2;
                            }
                            None => break,
                        },
                        Some(2) => {
                            match (params.get(i + 1), params.get(i + 2), params.get(i + 3)) {
                                (Some(r), Some(g), Some(b)) => {
                                    put(&mut s, Color::Rgb(*r as u8, *g as u8, *b as u8));
                                    i += 4;
                                }
                                _ => break,
                            }
                        }
                        _ => {}
                    }
                }
                _ => {}
            }
        }
        s
    }
}

/// A piece of a line: text in one style, or the sequence that asked for it.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Piece {
    /// Bytes of the line this piece covers.
    pub at: Range<usize>,
    pub style: Style,
    /// Whether these bytes are the escape sequence itself rather than text it colours.
    pub code: bool,
}

/// Splits `text` into pieces, starting from style `st`, and answers with the style the last
/// sequence left. A piece covers every byte of the line exactly once, so a caller that only wants
/// the text colours can skip the ones marked as code.
///
/// Sequences are read per line: a colour a program set and never reset does not leave its line,
/// because anything that writes colour per line ends each one, and anything that does not is being
/// read for its text, not its screen.
pub fn pieces(text: &str, st: Style, out: &mut Vec<Piece>) -> Style {
    let b = text.as_bytes();
    let mut cur = st;
    let mut i = 0;
    let mut run = 0;
    while i < b.len() {
        if b[i] != ESC {
            i += 1;
            continue;
        }
        let Some((end, kind)) = sequence(text, i) else {
            // Not a sequence after all: an escape on its own is a control character like any
            // other, and stays in the text rather than swallowing what follows.
            i += 1;
            continue;
        };
        if i > run {
            out.push(Piece {
                at: run..i,
                style: cur,
                code: false,
            });
        }
        if let Some(params) = kind.sgr {
            cur = cur.sgr(&params);
        }
        out.push(Piece {
            at: i..end,
            style: cur,
            code: true,
        });
        i = end;
        run = end;
    }
    if run < text.len() {
        out.push(Piece {
            at: run..text.len(),
            style: cur,
            code: false,
        });
    }
    cur
}

/// What a sequence was: which parameters to apply, if it asked for a style at all.
struct Found {
    sgr: Option<Vec<u16>>,
}

/// Where the sequence at `at` ends and what it asked for, or `None` when the bytes there are not a
/// whole sequence. C1 controls (a CSI of one byte above 0x7F) are deliberately not read: the byte
/// that would be one is a letter in the encodings most files arrive in.
fn sequence(text: &str, at: usize) -> Option<(usize, Found)> {
    let b = text.as_bytes();
    let next = *b.get(at + 1)?;
    match next {
        b'[' => {
            let mut i = at + 2;
            let mut p = String::new();
            // Parameter bytes 0x30–0x3F, then intermediate ones 0x20–0x2F, then the final letter.
            while i < b.len() && (0x20..=0x3F).contains(&b[i]) {
                if b[i].is_ascii_digit() || b[i] == b';' || b[i] == b':' {
                    p.push(b[i] as char);
                }
                i += 1;
            }
            let final_ = *b.get(i)?;
            if !(0x40..=0x7E).contains(&final_) {
                return None;
            }
            let sgr = (final_ == b'm').then(|| sgr_params(&p));
            Some((i + 1, Found { sgr }))
        }
        // Operating-system command: terminated by BEL or by the string terminator, and long.
        b']' | b'P' | b'X' | b'^' | b'_' => string(text, at + 2),
        // Charset designators and the like: the byte after the escape picks the character set, and
        // a set name is printable ASCII — a byte above 0x7F there is the start of a letter in the
        // text, and reading past it would cut a character in half.
        0x28..=0x2F if b.get(at + 2).is_some_and(|c| (0x20..=0x7e).contains(c)) => {
            Some((at + 3, Found { sgr: None }))
        }
        // Single-character escapes: the Fe set and the escape commands that take one letter.
        0x40..=0x5E | 0x60..=0x7A => Some((at + 2, Found { sgr: None })),
        _ => None,
    }
}

/// Reads to the end of an OSC- or DCS-style sequence, which runs to a string terminator or a BEL.
fn string(text: &str, from: usize) -> Option<(usize, Found)> {
    let b = text.as_bytes();
    let mut i = from;
    while i < b.len() {
        if b[i] == 0x07 {
            return Some((i + 1, Found { sgr: None }));
        }
        if b[i] == ESC && b.get(i + 1).copied().unwrap_or(0) == b'\\' {
            return Some((i + 2, Found { sgr: None }));
        }
        i += 1;
    }
    None
}

/// The numbers of an SGR sequence, with an absent one read as 0 and colons for separators.
fn sgr_params(p: &str) -> Vec<u16> {
    p.split([';', ':'])
        .map(|n| n.parse().unwrap_or(0))
        .collect()
}

/// `text` with every escape sequence taken out, which is what a log from a terminal needs to read
/// as a file. An escape that is not the start of a whole sequence is left where it is.
pub fn strip(text: &str) -> std::borrow::Cow<'_, str> {
    if !has_escapes(text.as_bytes()) {
        return std::borrow::Cow::Borrowed(text);
    }
    let mut out = String::with_capacity(text.len());
    let b = text.as_bytes();
    let mut i = 0;
    let mut keep = 0;
    while i < b.len() {
        if b[i] != ESC {
            i += 1;
            continue;
        }
        let Some((end, _)) = sequence(text, i) else {
            i += 1;
            continue;
        };
        out.push_str(&text[keep..i]);
        keep = end;
        i = end;
    }
    if keep == 0 {
        return std::borrow::Cow::Borrowed(text);
    }
    out.push_str(&text[keep..]);
    std::borrow::Cow::Owned(out)
}

/// Whether anything here starts a sequence at all — cheap enough to ask before splitting a line.
pub fn has_escapes(bytes: &[u8]) -> bool {
    memchr::memchr(ESC, bytes).is_some()
}

/// The red, green and blue of a colour the way a terminal's dark background shows it.
pub fn rgb(color: Color, dark: bool) -> [u8; 3] {
    match color {
        Color::Ansi(i) => (if dark { ANSI_DARK } else { ANSI_LIGHT })[i as usize % 16],
        Color::Fixed(i) => fixed(i, dark),
        Color::Rgb(r, g, b) => [r, g, b],
    }
}

/// The sixteen colours: the standard eight dim enough to read on a light background, and the
/// bright eight as the saturated versions the bright line means.
const ANSI_DARK: [[u8; 3]; 16] = [
    [0, 0, 0],
    [205, 49, 49],
    [13, 188, 121],
    [229, 229, 16],
    [36, 114, 200],
    [188, 63, 188],
    [17, 168, 205],
    [229, 229, 229],
    [127, 127, 127],
    [241, 56, 56],
    [35, 211, 72],
    [245, 245, 17],
    [52, 150, 245],
    [247, 118, 247],
    [38, 209, 241],
    [255, 255, 255],
];

const ANSI_LIGHT: [[u8; 3]; 16] = [
    [102, 102, 102],
    [186, 18, 20],
    [24, 150, 44],
    [166, 112, 0],
    [0, 104, 207],
    [130, 44, 142],
    [0, 138, 155],
    [128, 128, 128],
    [98, 98, 98],
    [214, 42, 45],
    [0, 138, 25],
    [138, 94, 0],
    [0, 86, 204],
    [120, 0, 140],
    [0, 120, 140],
    [60, 60, 60],
];

/// The xterm palette: the sixteen, then a 6×6×6 cube, then twenty-four greys.
fn fixed(i: u8, dark: bool) -> [u8; 3] {
    const CUBE: [u8; 6] = [0, 95, 135, 175, 215, 255];
    match i {
        0..=15 => (if dark { ANSI_DARK } else { ANSI_LIGHT })[i as usize],
        16..=231 => {
            let n = i - 16;
            [
                CUBE[(n / 36) as usize],
                CUBE[(n / 6 % 6) as usize],
                CUBE[(n % 6) as usize],
            ]
        }
        _ => {
            let g = 8 + (i - 232) * 10;
            [g, g, g]
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ps(text: &str) -> Vec<Piece> {
        let mut v = Vec::new();
        pieces(text, Style::default(), &mut v);
        v
    }

    fn style_of(text: &str) -> Vec<(String, Style)> {
        ps(text)
            .into_iter()
            .filter(|p| !p.code)
            .map(|p| (text[p.at.clone()].to_string(), p.style))
            .collect()
    }

    fn fg(c: Color) -> Style {
        Style {
            fg: Some(c),
            ..Default::default()
        }
    }

    #[test]
    fn plain_text_is_one_piece() {
        assert_eq!(style_of("hello"), vec![("hello".into(), Style::default())]);
        assert!(ps("hello").iter().all(|p| !p.code));
    }

    #[test]
    fn a_colour_covers_the_text_after_it_to_the_reset() {
        let got = style_of("\x1b[31merror\x1b[0m ok");
        assert_eq!(
            got,
            vec![
                ("error".into(), fg(Color::Ansi(1))),
                (" ok".into(), Style::default()),
            ]
        );
    }

    #[test]
    fn colours_of_one_kind_replace_each_other_without_a_reset() {
        let got = style_of("\x1b[31mred\x1b[32mgreen");
        assert_eq!(
            got,
            vec![
                ("red".into(), fg(Color::Ansi(1))),
                ("green".into(), fg(Color::Ansi(2))),
            ]
        );
    }

    #[test]
    fn the_bright_range_colours_the_same_eight_higher() {
        assert_eq!(
            style_of("\x1b[91mx"),
            vec![("x".into(), fg(Color::Ansi(9)))]
        );
        assert_eq!(
            style_of("\x1b[100mx"),
            vec![(
                "x".into(),
                Style {
                    bg: Some(Color::Ansi(8)),
                    ..Default::default()
                }
            )]
        );
    }

    #[test]
    fn two_hundred_and_fifty_and_true_colour_take_their_numbers() {
        assert_eq!(
            style_of("\x1b[38;5;208mx"),
            vec![("x".into(), fg(Color::Fixed(208)))]
        );
        assert_eq!(
            style_of("\x1b[38;2;10;20;30mx"),
            vec![("x".into(), fg(Color::Rgb(10, 20, 30)))]
        );
        assert_eq!(
            style_of("\x1b[48;5;3mx"),
            vec![(
                "x".into(),
                Style {
                    bg: Some(Color::Fixed(3)),
                    ..Default::default()
                }
            )]
        );
    }

    #[test]
    fn colons_separate_the_same_way_semicolons_do() {
        assert_eq!(
            style_of("\x1b[38:5:196mx"),
            vec![("x".into(), fg(Color::Fixed(196)))]
        );
        assert_eq!(
            style_of("\x1b[38:2:1:2:3mx"),
            vec![("x".into(), fg(Color::Rgb(1, 2, 3)))]
        );
    }

    #[test]
    fn attributes_add_and_take_away() {
        let s = Style::default().sgr(&[1, 4, 9]);
        assert!(s.bold && s.underline && s.strike);
        let s = s.sgr(&[22, 24, 29]);
        assert!(!s.bold && !s.underline && !s.strike);
        let s = Style::default().sgr(&[7, 8, 3]);
        assert!(s.inverse && s.hidden && s.italic);
        assert!(Style::default().sgr(&[0, 1]).bold);
        assert_eq!(Style::default().sgr(&[0]).fg, None);
    }

    #[test]
    fn an_empty_or_unknown_parameter_changes_nothing_but_a_bare_esc_does_not_colour() {
        assert_eq!(style_of("\x1b[mx"), vec![("x".into(), Style::default())]);
        assert_eq!(style_of("\x1b[999mx"), vec![("x".into(), Style::default())]);
        // `38` with no colour after it is a broken sequence, not a licence to read the next words.
        assert_eq!(style_of("\x1b[38mx"), vec![("x".into(), Style::default())]);
    }

    #[test]
    fn other_csi_sequences_are_codes_and_leave_the_style_alone() {
        let line = "\x1b[2K\x1b[?25lone";
        let mut v = Vec::new();
        let st = pieces(line, Style::default(), &mut v);
        assert_eq!(st, Style::default());
        let codes: Vec<&str> = v
            .iter()
            .filter(|p| p.code)
            .map(|p| &line[p.at.clone()])
            .collect();
        assert_eq!(codes, vec!["\x1b[2K", "\x1b[?25l"]);
        assert_eq!(style_of(line), vec![("one".into(), Style::default())]);
    }

    #[test]
    fn a_hyperlink_is_a_code_that_hides_no_text() {
        let line = "\x1b]8;;https://example.com\x1b\\click\x1b]8;;\x07";
        let got = style_of(line);
        assert_eq!(got, vec![("click".into(), Style::default())]);
        let codes = ps(line).into_iter().filter(|p| p.code).count();
        assert_eq!(codes, 2);
    }

    #[test]
    fn charset_shifts_and_single_letter_escapes_are_codes() {
        assert_eq!(
            style_of("\x1b(Btext"),
            vec![("text".into(), Style::default())]
        );
        assert_eq!(
            style_of("\x1bMtext"),
            vec![("text".into(), Style::default())]
        );
    }

    #[test]
    fn a_designator_before_a_multibyte_letter_is_not_a_sequence() {
        // `ESC ( B` names a character set; `ESC ( é` is a stray escape and a letter. Reading the
        // é as part of the sequence would end it inside a character and tear the line apart.
        for line in ["a\u{1b}(\u{e9}b", "a\u{1b}.\u{1f600}"] {
            assert_eq!(strip(line), line, "nothing here is a sequence");
            assert_eq!(
                style_of(line),
                vec![(line.to_string(), Style::default())],
                "the escape stays in the text"
            );
        }
        assert_eq!(strip("a\u{1b}(B\u{e9}b"), "a\u{e9}b");
    }

    #[test]
    fn an_escape_that_leads_nowhere_stays_text() {
        // A lone ESC at the end, or one whose sequence is cut by the line break, is a control
        // character in the file. Dropping it would hide a byte the reader can search for.
        assert_eq!(
            style_of("ab\x1b"),
            vec![("ab\x1b".into(), Style::default())]
        );
        assert_eq!(
            style_of("ab\x1b[3"),
            vec![("ab\x1b[3".into(), Style::default())]
        );
        assert_eq!(
            style_of("a\x1b]8;;x"),
            vec![("a\x1b]8;;x".into(), Style::default())]
        );
        assert_eq!(style_of("a\x1b"), vec![("a\x1b".into(), Style::default())]);
    }

    #[test]
    fn style_carries_from_the_call_before_and_the_call_answers_with_the_style_after() {
        let mut v = Vec::new();
        let end = pieces("\x1b[33mfirst", Style::default(), &mut v);
        assert_eq!(end.fg, Some(Color::Ansi(3)));
        let mut v2 = Vec::new();
        let end2 = pieces("second", end, &mut v2);
        assert_eq!(
            style_of("second"),
            vec![("second".into(), Style::default())],
            "a fresh call starts clean"
        );
        assert_eq!(end2, end);
        assert_eq!(v2[0].style.fg, Some(Color::Ansi(3)));
    }

    #[test]
    fn pieces_cover_the_line_once_with_no_gap() {
        let line = "a\x1b[31mbb\x1b[?25l\x1b]8;;u\x1b\\c\x1bd\x1b[0m";
        let v = ps(line);
        let mut at = 0;
        for p in &v {
            assert_eq!(p.at.start, at, "gap before {:?}", &line[p.at.clone()]);
            assert!(p.at.end > p.at.start, "empty piece");
            at = p.at.end;
        }
        assert_eq!(at, line.len(), "the line is not covered to its end");
    }

    #[test]
    fn strip_takes_the_sequences_and_leaves_the_text() {
        assert_eq!(strip("\x1b[31mred\x1b[0m"), "red");
        assert_eq!(strip("a\x1b[2Kb"), "ab");
        assert_eq!(
            strip("\x1b]8;;https://x\x1b\\link\x1b]8;;\x07"),
            "link",
            "a hyperlink keeps the words it showed"
        );
        assert_eq!(strip("tab\there"), "tab\there");
    }

    #[test]
    fn strip_leaves_a_stray_escape_and_returns_the_same_text_when_there_is_nothing_to_do() {
        assert_eq!(strip("a\x1b"), "a\x1b");
        assert_eq!(strip("no codes here"), "no codes here");
        assert!(matches!(
            strip("no codes here"),
            std::borrow::Cow::Borrowed(_)
        ));
        assert!(matches!(strip("\x1b[31mred"), std::borrow::Cow::Owned(_)));
    }

    #[test]
    fn strip_works_on_multibyte_text_without_cutting_a_character() {
        let line = "红\x1b[31m红色\x1b[0m 🎨\u{1f600}";
        assert_eq!(strip(line), "红红色 🎨\u{1f600}");
        let v = ps(line);
        assert!(v
            .iter()
            .all(|p| line[p.at.clone()].chars().count() > 0 || p.code));
    }

    #[test]
    fn has_escapes_answers_before_anything_is_split() {
        assert!(has_escapes(b"a\x1b[0m"));
        assert!(!has_escapes(b"plain"));
        assert!(!has_escapes(b""));
    }

    #[test]
    fn the_palette_maps_the_sixteen_the_cube_and_the_greys() {
        assert_eq!(rgb(Color::Ansi(1), true), [205, 49, 49]);
        assert_eq!(rgb(Color::Ansi(1), false), [186, 18, 20]);
        assert_eq!(rgb(Color::Fixed(0), true), [0, 0, 0]);
        assert_eq!(rgb(Color::Fixed(196), true), [255, 0, 0]);
        assert_eq!(rgb(Color::Fixed(46), true), [0, 255, 0]);
        assert_eq!(rgb(Color::Fixed(232), true), [8, 8, 8]);
        assert_eq!(rgb(Color::Fixed(255), true), [238, 238, 238]);
        assert_eq!(rgb(Color::Rgb(1, 2, 3), true), [1, 2, 3]);
    }

    #[test]
    fn a_real_build_line_reads_as_pieces() {
        let line = "\x1b[0;32m✓\x1b[0m built \x1b[1msrc/app.rs\x1b[22m in \x1b[0;33m1.2s\x1b[0m\n";
        let got = style_of(line);
        assert_eq!(got[0].0, "✓");
        assert_eq!(got[0].1.fg, Some(Color::Ansi(2)));
        assert_eq!(got[2].0, "src/app.rs");
        assert!(got[2].1.bold);
        assert_eq!(got[4].0, "1.2s");
        assert_eq!(got[4].1.fg, Some(Color::Ansi(3)));
        assert_eq!(strip(line), "✓ built src/app.rs in 1.2s\n");
    }
}
