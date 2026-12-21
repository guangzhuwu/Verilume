//! Printing: the page a file of any size is cut into, and the shapes a page is written in.
//!
//! Nothing here holds a document. A file is read a line at a time, each line broken into the rows
//! of text it makes across the columns the paper holds, and the rows are handed out in pages of the
//! height the paper holds. What comes out is then written in whatever shape was asked for: plain
//! text with a form feed between the pages, which is what a spooler cuts sheets on, or one HTML
//! file whose `@page` rule tells the browser — and the printer behind it — where to cut.
//!
//! The widths are the editor's own: [`rows::char_cells`] decides that a Chinese character takes the
//! two places it is drawn in and a combining mark none, so a page printed at 120 columns holds the
//! same text the window shows at 120 columns.

use std::io::{self, Write};

use crate::jobs::{CancelToken, Progress};
use crate::lines::LineReader;
use crate::text::rows;
use crate::text::TextBuf;

/// A sheet of paper, in tenths of a millimetre, so that a margin divides without rounding.
#[derive(Clone, Copy, Debug)]
pub struct Paper {
    pub name: &'static str,
    pub w: u32,
    pub h: u32,
}

/// The sheets a printer is asked for.
pub const PAPERS: &[Paper] = &[
    Paper {
        name: "A3",
        w: 2970,
        h: 4200,
    },
    Paper {
        name: "A4",
        w: 2100,
        h: 2970,
    },
    Paper {
        name: "A5",
        w: 1480,
        h: 2100,
    },
    Paper {
        name: "LETTER",
        w: 2159,
        h: 2794,
    },
    Paper {
        name: "LEGAL",
        w: 2159,
        h: 3556,
    },
    Paper {
        name: "TABLOID",
        w: 2794,
        h: 4318,
    },
];

/// The sheet called `name`, in either case, with the `US-` and `_` spellings a driver's list uses
/// forgiven.
pub fn paper(name: &str) -> Option<&'static Paper> {
    let want = name.trim().replace('_', "-").to_ascii_uppercase();
    let want = want.strip_prefix("US-").unwrap_or(&want);
    PAPERS.iter().find(|p| p.name == want)
}

/// How a sheet is used rather than what it measures: which paper, which way up, how much of it is
/// left empty, and how large the type is. The HTML has to say all four out loud so that the browser
/// cuts its pages where this module does.
#[derive(Clone, Copy, Debug)]
pub struct Sheet<'a> {
    pub paper: &'a Paper,
    pub landscape: bool,
    pub margin: f64,
    pub size: f64,
}

impl Sheet<'_> {
    /// The columns and rows of text the sheet holds once `bands` lines are given up to a header and
    /// a footer.
    pub fn fit(&self, bands: usize) -> (usize, usize) {
        fit(self.paper, self.landscape, self.margin, self.size, bands)
    }
}

/// How far a fixed-width glyph advances: 0.6 em, a point being 1/72 of an inch of 25.4 millimetres.
fn char_mm(size: f64) -> f64 {
    size * 0.6 * 25.4 / 72.0
}

/// How tall a line is: the leading rather than the glyph, so that 1.4 em leaves a row's
/// descenders room under the next row's ascenders.
fn line_mm(size: f64) -> f64 {
    size * 1.4 * 25.4 / 72.0
}

/// The lines a header or a footer costs, counting the blank line that separates it from the text.
pub fn reserved(header: Option<&str>, footer: Option<&str>) -> usize {
    2 * usize::from(header.is_some_and(|s| !s.is_empty()))
        + 2 * usize::from(footer.is_some_and(|s| !s.is_empty()))
}

/// The columns and rows of text a sheet holds at `size` points, `margin` millimetres of it left
/// empty and `bands` lines given up to the header and the footer.
pub fn fit(p: &Paper, landscape: bool, margin: f64, size: f64, bands: usize) -> (usize, usize) {
    fit_mm(p, landscape, margin, char_mm(size), line_mm(size), bands)
}

/// The same with the measures a real face gives: how far one place advances and how tall one row
/// stands, both in millimetres. A font whose Chinese characters are not twice its letters wide, or
/// whose type is not 0.6 em, gets a page that says so rather than one that cuts the text off.
pub fn fit_mm(
    p: &Paper,
    landscape: bool,
    margin: f64,
    cell: f64,
    row: f64,
    bands: usize,
) -> (usize, usize) {
    let (w, h) = if landscape { (p.h, p.w) } else { (p.w, p.h) };
    let across = w as f64 / 10.0 - 2.0 * margin;
    let down = h as f64 / 10.0 - 2.0 * margin;
    let cols = (across / cell.max(0.01)).floor().max(1.0) as usize;
    let rows = (down / row.max(0.01)).floor() as usize;
    (cols, rows.saturating_sub(bands).max(1))
}

/// How a page is filled: how far the text goes across and down, what the bands say, and what
/// becomes of a line longer than the page.
#[derive(Clone, Debug)]
pub struct Layout {
    /// Places across the page, the line-number column included.
    pub cols: usize,
    /// Lines of text down the page, once the bands have taken theirs.
    pub rows: usize,
    /// How many places the line numbers take, or 0 to print none.
    pub gutter: usize,
    pub header: Option<String>,
    pub footer: Option<String>,
    /// Whether a line wider than the page continues below, rather than being cut off.
    pub wrap: bool,
    /// Where the tab stops are, in cells, as the editor counts them.
    pub tab: usize,
}

impl Default for Layout {
    fn default() -> Self {
        Layout {
            cols: 80,
            rows: 50,
            gutter: 0,
            header: None,
            footer: None,
            wrap: true,
            tab: rows::TAB_WIDTH,
        }
    }
}

/// The places a file's line numbers need: as many as its longest number, and never fewer than three
/// so that a short file still has a column rather than a ragged edge.
pub fn gutter(lines: u64) -> usize {
    lines.to_string().len().max(3)
}

/// What a band may ask for, which is everything the page cannot know on its own.
#[derive(Clone, Debug, Default)]
pub struct Vars {
    /// The file being printed, as the caller spelled it.
    pub file: String,
    /// Today, as the user's own format for a date.
    pub date: String,
    /// Now, to the minute.
    pub time: String,
}

/// One page as it is handed over: which page it is, the file's first line on it, and its lines,
/// bands included.
#[derive(Clone, Debug)]
pub struct Page {
    pub number: usize,
    pub first: u64,
    pub lines: Vec<String>,
}

/// How the pages of one file come about: the layout, the bands' words, and which pages are wanted.
#[derive(Clone, Copy, Debug)]
pub struct Job<'a> {
    pub lay: &'a Layout,
    pub v: &'a Vars,
    /// The first page to hand over, counting from 1.
    pub from: usize,
    /// The last one, or `None` for the end of the file.
    pub to: Option<usize>,
    /// How many pages the file makes, once it has been measured: `{pages}` wants it, and without it
    /// the name prints as a question rather than as a wrong number.
    pub pages: Option<usize>,
}

/// The rows one line of the file makes across the page: tabs spread to the next stop, a control
/// character becomes the space it looks like, and a line wider than the page either continues or
/// stops at the edge. `rows_of` and `measure` both use this, which is what makes the count the
/// measurement gives agree with the text the page is written from.
fn rows_of(text: &str, lay: &Layout, number: u64, out: &mut Vec<String>) {
    let prefix = if lay.gutter == 0 {
        String::new()
    } else {
        let width = lay.gutter;
        format!("{number:>width$} ")
    };
    let room = lay.cols.saturating_sub(cells(&prefix)).max(1);
    let mut row = String::new();
    let mut used = 0usize;
    let stop = lay.tab.max(1);
    let flush = |row: &mut String, out: &mut Vec<String>| {
        let mut line = prefix.clone();
        line.push_str(&std::mem::take(row));
        out.push(line);
    };
    for ch in text.chars() {
        let control = (ch as u32) < 0x20 || (0x7f..=0x9f).contains(&(ch as u32));
        let width = if ch == '\t' {
            stop - used % stop
        } else if control {
            1
        } else {
            rows::char_cells(ch) as usize
        };
        if width == 0 {
            continue;
        }
        if used + width > room {
            if used == 0 {
                // A glyph wider than the page still gets a row of its own rather than vanishing.
                row.push(if control { ' ' } else { ch });
                used += width;
                continue;
            }
            flush(&mut row, out);
            used = 0;
            if !lay.wrap {
                return;
            }
        }
        if ch == '\t' {
            for _ in 0..width {
                row.push(' ');
            }
        } else if control {
            row.push(' ');
        } else {
            row.push(ch);
        }
        used += width;
        if used >= room {
            flush(&mut row, out);
            if !lay.wrap {
                return;
            }
            used = 0;
        }
    }
    if !row.is_empty() || out.is_empty() {
        flush(&mut row, out);
    }
}

/// How many places a string takes on the page, which is what the editor draws it in: two for a
/// Chinese character, none for a combining mark.
fn cells(s: &str) -> usize {
    s.chars().map(|c| rows::char_cells(c) as usize).sum()
}

/// `{file}`, `{page}`, `{pages}`, `{date}` and `{time}` are answered, and nothing else is touched:
/// a name the caller did not mean is left as it was spelled, because a header full of braces is
/// easier to fix than one silently emptied.
///
/// A tab divides the text into what goes at the left, the centre and the right of the line, the
/// way a band carries a file name, a title and a page number without anyone counting spaces.
pub fn band(text: &str, v: &Vars, page: usize, pages: Option<usize>, cols: usize) -> String {
    let parts: Vec<String> = text
        .split('\t')
        .map(|part| {
            part.replace("{file}", &v.file)
                .replace("{page}", &page.to_string())
                .replace(
                    "{pages}",
                    &pages.map(|n| n.to_string()).unwrap_or_else(|| "?".into()),
                )
                .replace("{date}", &v.date)
                .replace("{time}", &v.time)
        })
        .collect();
    let left = parts.first().cloned().unwrap_or_default();
    if parts.len() == 1 {
        return cut(&left, cols);
    }
    // Two parts stand at the left edge and the right one; a third is the centre between them.
    let middle = parts[1..parts.len() - 1].join("\t");
    let right = parts.last().cloned().unwrap_or_default();
    // The right-hand words are the page number, the part a reader cannot do without, so the left
    // gives up its last places rather than pushing it off the sheet.
    let room = if right.is_empty() {
        cols
    } else {
        cols.saturating_sub(cells(&right) + 1)
    };
    let mut line = cut(&left, room);
    let mut used = cells(&line);
    if !middle.is_empty() {
        let at = cols.saturating_sub(cells(&middle)) / 2;
        used = fill(&mut line, used, at, &middle, cols);
    }
    if !right.is_empty() {
        let at = cols.saturating_sub(cells(&right));
        fill(&mut line, used, at, &right, cols);
    }
    cut(&line, cols)
}

/// Place `text` so that it starts at column `at`, padding with spaces, and say where the line then
/// stands.
fn fill(line: &mut String, used: usize, at: usize, text: &str, cols: usize) -> usize {
    for _ in used..at.min(cols) {
        line.push(' ');
    }
    let room = cols.saturating_sub(cells(line));
    let keep = cut(text, room);
    line.push_str(&keep);
    used.max(at) + cells(&keep)
}

/// The front of `s` that fits `cols` places on the page. A band wider than the paper would push the
/// text below it onto a sheet of its own, so it is cut rather than wrapped.
fn cut(s: &str, cols: usize) -> String {
    let mut taken = String::new();
    let mut used = 0usize;
    for c in s.chars() {
        let w = rows::char_cells(c) as usize;
        if used + w > cols {
            break;
        }
        taken.push(c);
        used += w;
    }
    taken
}

/// How many pages and lines a file makes, without keeping either: the pass `{pages}` and the width
/// of a line-number column both need before the text can be written.
pub fn measure(
    buf: &TextBuf,
    lay: &Layout,
    cancel: &CancelToken,
    progress: &Progress,
) -> io::Result<(usize, u64)> {
    let mut pages = 0usize;
    let mut used = 0usize;
    let mut lines = 0u64;
    let mut made: Vec<String> = Vec::new();
    let total = buf.len().max(1);
    progress.set_total(total);
    let mut text = LineReader::new(buf);
    while let Some((start, bytes)) = text.next().map_err(io::Error::other)? {
        if cancel.is_cancelled() {
            return Err(io::Error::new(io::ErrorKind::Interrupted, "cancelled"));
        }
        lines += 1;
        progress.set_done(start.min(total));
        made.clear();
        rows_of(&buf.codec.decode_lossy(bytes), lay, lines, &mut made);
        used += made.len();
        while used >= lay.rows {
            used -= lay.rows;
            pages += 1;
        }
    }
    if pages == 0 || used > 0 {
        pages += 1;
    }
    Ok((pages, lines))
}

/// The pages of `buf`, handed to `put` one at a time, and how many there were in all. Pages outside
/// the range are laid out and not given back: knowing where a page ends is what knowing which page
/// a line stands on means.
pub fn run(
    buf: &TextBuf,
    job: &Job,
    cancel: &CancelToken,
    progress: &Progress,
    mut put: impl FnMut(&Page) -> io::Result<()>,
) -> io::Result<usize> {
    let lay = job.lay;
    let head = lay.header.clone().filter(|s| !s.is_empty());
    let foot = lay.footer.clone().filter(|s| !s.is_empty());
    let mut page = Page {
        number: 1,
        first: 1,
        lines: Vec::with_capacity(lay.rows),
    };
    let mut made: Vec<String> = Vec::new();
    let mut text = LineReader::new(buf);
    let mut number = 0u64;
    let mut pages = 0usize;
    let total = buf.len().max(1);
    progress.set_total(total);
    while let Some((start, bytes)) = text.next().map_err(io::Error::other)? {
        if cancel.is_cancelled() {
            return Err(io::Error::new(io::ErrorKind::Interrupted, "cancelled"));
        }
        number += 1;
        progress.set_done(start.min(total));
        made.clear();
        rows_of(&buf.codec.decode_lossy(bytes), lay, number, &mut made);
        for row in made.drain(..) {
            if page.lines.is_empty() {
                page.first = number;
            }
            page.lines.push(row);
            if page.lines.len() >= lay.rows {
                let done = take(&mut page, job, &head, &foot, lay);
                put(&done)?;
                pages += 1;
                page.number += 1;
            }
        }
    }
    if !page.lines.is_empty() || pages == 0 && number == 0 {
        let done = take(&mut page, job, &head, &foot, lay);
        put(&done)?;
        pages += 1;
    }
    progress.set_done(total);
    Ok(pages)
}

/// Finish one page with its bands and reset it for the next, giving back an empty one when the
/// range does not include this page.
fn take(
    page: &mut Page,
    job: &Job,
    head: &Option<String>,
    foot: &Option<String>,
    lay: &Layout,
) -> Page {
    let body = std::mem::take(&mut page.lines);
    let wanted = page.number >= job.from.max(1) && job.to.is_none_or(|t| page.number <= t);
    let mut lines: Vec<String> = Vec::with_capacity(body.len() + 4);
    if wanted {
        if head.is_some() {
            lines.push(band(
                head.as_deref().unwrap_or_default(),
                job.v,
                page.number,
                job.pages,
                lay.cols,
            ));
            lines.push(String::new());
        }
        lines.extend(body);
        if foot.is_some() {
            lines.push(String::new());
            lines.push(band(
                foot.as_deref().unwrap_or_default(),
                job.v,
                page.number,
                job.pages,
                lay.cols,
            ));
        }
    }
    let done = Page {
        number: page.number,
        first: page.first,
        lines,
    };
    page.lines = Vec::with_capacity(lay.rows);
    done
}

/// The pages as plain text, one form feed between them: the shape `lpr` and `enscript` have always
/// written, so it goes straight to a queue.
pub fn write_text<W: Write + ?Sized>(
    buf: &TextBuf,
    job: &Job,
    cancel: &CancelToken,
    progress: &Progress,
    w: &mut W,
) -> io::Result<usize> {
    let mut first = true;
    run(buf, job, cancel, progress, |p| {
        if p.lines.is_empty() {
            return Ok(());
        }
        if !first {
            w.write_all(b"\x0c")?;
        }
        first = false;
        for line in &p.lines {
            writeln!(w, "{line}")?;
        }
        Ok(())
    })
}

/// The pages as one HTML document that says where its own sheets end, so that opening it and
/// printing is the same job a driver does — with the text's characters rather than a font's glyphs,
/// which is what lets Chinese arrive as Chinese.
pub fn write_html<W: Write + ?Sized>(
    buf: &TextBuf,
    job: &Job,
    cancel: &CancelToken,
    progress: &Progress,
    sheet: &Sheet,
    w: &mut W,
) -> io::Result<usize> {
    let orient = if sheet.landscape {
        "landscape"
    } else {
        "portrait"
    };
    write!(
        w,
        "<!doctype html>\n<html>\n<head>\n<meta charset=\"utf-8\">\n\
         <title>{title}</title>\n<style>\n\
         @page {{ size: {name} {orient}; margin: {margin}mm; }}\n\
         body {{ margin: 0; font: {pt}pt/1.4 ui-monospace, Menlo, Consolas, monospace; }}\n\
         .page {{ break-after: page; }}\n\
         p {{ margin: 0; white-space: pre-wrap; overflow-wrap: anywhere; }}\n\
         </style>\n</head>\n<body>\n",
        title = escape(&job.v.file),
        name = sheet.paper.name,
        margin = sheet.margin,
        pt = sheet.size,
    )?;
    let n = run(buf, job, cancel, progress, |p| {
        if p.lines.is_empty() {
            return Ok(());
        }
        w.write_all(b"<div class=\"page\">\n")?;
        for line in &p.lines {
            // An empty row still costs a row on paper, which a paragraph holding nothing does not.
            let body = if line.is_empty() {
                "&#160;".to_string()
            } else {
                escape(line)
            };
            writeln!(w, "<p>{body}</p>")?;
        }
        w.write_all(b"</div>\n")?;
        Ok(())
    })?;
    w.write_all(b"</body>\n</html>\n")?;
    Ok(n)
}

/// The three characters that would otherwise end the text and start a tag.
fn escape(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for c in s.chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            c => out.push(c),
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::encoding::Codec;
    use crate::file::{OpenMode, Source};
    use std::sync::Arc;

    #[test]
    fn the_sheets_are_named_and_found() {
        assert_eq!(paper("a4").unwrap().name, "A4");
        assert_eq!(paper(" US-Letter ").unwrap().name, "LETTER");
        assert_eq!(paper("legal").unwrap().h, 3556);
        assert!(paper("FOOLSCAP").is_none());
    }

    #[test]
    fn a_page_holds_the_rows_the_sheet_and_the_type_ask_for() {
        // 210mm across A4 less 20mm either side, at 10 points and 0.6em of advance: the eighty
        // columns a printed log has had since line printers.
        let (cols, rows) = fit(paper("A4").unwrap(), false, 20.0, 10.0, 0);
        assert!((78..=84).contains(&cols));
        assert!((50..=58).contains(&rows));
        // Bands take their lines off the text, and turning the sheet the other way adds columns.
        let (_, given) = fit(paper("A4").unwrap(), false, 20.0, 10.0, 4);
        assert_eq!(given + 4, rows);
        let (wide, _) = fit(paper("A4").unwrap(), true, 20.0, 10.0, 0);
        assert!(wide > cols);
        // A sheet that says how it is used measures the same as the four words spelled out.
        let sheet = Sheet {
            paper: paper("A4").unwrap(),
            landscape: false,
            margin: 20.0,
            size: 10.0,
        };
        assert_eq!(sheet.fit(0), (cols, rows));
        // A face that advances further, or stands taller, takes places off the page.
        let (few, short) = fit_mm(paper("A4").unwrap(), false, 20.0, 2.6, 6.0, 0);
        assert!(few < cols && short < rows, "{few}x{short} vs {cols}x{rows}");
        // The words spelled out are the same page the type-alone arithmetic gives.
        let exact = fit_mm(
            paper("A4").unwrap(),
            false,
            20.0,
            char_mm(10.0),
            line_mm(10.0),
            0,
        );
        assert_eq!(exact, (cols, rows));
        // A sheet with no room left still prints one character at a time rather than nothing.
        let (c, r) = fit(paper("A5").unwrap(), false, 200.0, 10.0, 90);
        assert_eq!((c, r), (1, 1));
    }

    #[test]
    fn a_band_answers_what_it_knows_and_leaves_the_rest() {
        let v = Vars {
            file: "app.log".into(),
            date: "2026-12-22".into(),
            time: "03:40".into(),
        };
        assert_eq!(
            band("{file} - page {page} of {pages}", &v, 3, Some(9), 80),
            "app.log - page 3 of 9"
        );
        assert_eq!(band("{nonsense}", &v, 1, None, 80), "{nonsense}");
        // Measured or not: {pages} is a question rather than a wrong answer.
        assert_eq!(band("of {pages}", &v, 1, None, 80), "of ?");
        assert_eq!(band("of {pages}", &v, 1, Some(4), 80), "of 4");
        // A date and a time are words the caller brought.
        assert_eq!(band("{date} {time}", &v, 1, None, 80), "2026-12-22 03:40");
    }

    #[test]
    fn a_band_places_what_the_tabs_divide() {
        let v = Vars::default();
        let line = band("left\tmid\tright", &v, 1, None, 21);
        assert_eq!(line.chars().count(), 21);
        assert!(line.starts_with("left"), "{line}");
        assert!(line.ends_with("right"), "{line}");
        assert!(line.contains("mid"), "{line}");
        // Two parts: the second goes to the right edge.
        let two = band("a\tb", &v, 1, None, 11);
        assert_eq!(two, "a         b");
        // A band longer than the page is cut rather than wrapped onto the text.
        assert_eq!(band("0123456789abc", &v, 1, None, 5), "01234");
        // A page too narrow for both keeps the number, which a reader cannot do without.
        assert_eq!(band("abcdefgh\t9", &v, 1, None, 6), "abcd 9");
        // Cutting counts the places a glyph is drawn in, so a Chinese name does not overflow: the
        // third character would need a sixth place the page does not have.
        assert_eq!(band("中文报告标题", &v, 1, None, 5), "中文");
        let wide = band("标题\t页", &v, 1, None, 9);
        assert_eq!(cells(&wide), 9);
        assert!(wide.ends_with("页"), "{wide}");
    }

    #[test]
    fn a_band_costs_the_text_two_lines_each() {
        assert_eq!(reserved(None, None), 0);
        assert_eq!(reserved(Some(""), None), 0);
        assert_eq!(reserved(Some("h"), None), 2);
        assert_eq!(reserved(Some("h"), Some("f")), 4);
        // The line-number column is as wide as the longest number, and never narrower than three.
        assert_eq!(gutter(9), 3);
        assert_eq!(gutter(120), 3);
        assert_eq!(gutter(1000), 4);
    }

    #[test]
    fn a_long_line_continues_or_stops_at_the_edge() {
        let lay = Layout {
            cols: 4,
            ..Default::default()
        };
        let mut kept = Vec::new();
        rows_of("abcdefghij", &lay, 1, &mut kept);
        assert_eq!(kept, ["abcd", "efgh", "ij"]);
        kept.clear();
        let clip = Layout {
            wrap: false,
            ..lay.clone()
        };
        rows_of("abcdefghij", &clip, 1, &mut kept);
        assert_eq!(kept, ["abcd"]);
        // A tab reaches the next stop and a wide character takes both places it is drawn in.
        kept.clear();
        rows_of(
            "a\tb",
            &Layout {
                cols: 8,
                ..Default::default()
            },
            1,
            &mut kept,
        );
        assert_eq!(kept, ["a   b"]);
        kept.clear();
        rows_of("中文x", &lay, 1, &mut kept);
        assert_eq!(kept, ["中文", "x"]);
        // An empty line is still a row of the page.
        kept.clear();
        rows_of("", &lay, 1, &mut kept);
        assert_eq!(kept, [""]);
    }

    #[test]
    fn a_line_number_costs_the_width_the_file_needs() {
        let lay = Layout {
            cols: 12,
            gutter: gutter(120),
            ..Default::default()
        };
        let mut kept = Vec::new();
        rows_of("ab", &lay, 7, &mut kept);
        assert_eq!(kept, ["  7 ab"]);
        // The number shares the page's width, so a narrow page holds fewer characters per row.
        let narrow = Layout {
            cols: 5,
            gutter: 3,
            ..Default::default()
        };
        kept.clear();
        rows_of("abcd", &narrow, 1, &mut kept);
        assert_eq!(kept, ["  1 a", "  1 b", "  1 c", "  1 d"]);
    }

    #[test]
    fn a_control_character_prints_as_the_space_it_looks_like() {
        let lay = Layout {
            cols: 8,
            ..Default::default()
        };
        let mut kept = Vec::new();
        rows_of("a\u{1}b", &lay, 1, &mut kept);
        assert_eq!(kept, ["a b"]);
    }

    #[test]
    fn pages_are_cut_at_the_row_count_and_all_the_lines_arrive() {
        let (_f, buf) = buf_with(b"1\n2\n3\n4\n5\n");
        let lay = Layout {
            cols: 20,
            rows: 2,
            ..Default::default()
        };
        let job = Job {
            lay: &lay,
            v: &Vars::default(),
            from: 1,
            to: None,
            pages: None,
        };
        let mut pages: Vec<Vec<String>> = Vec::new();
        let n = run(&buf, &job, &CancelToken::new(), &Progress::default(), |p| {
            pages.push(p.lines.clone());
            Ok(())
        })
        .unwrap();
        assert_eq!((n, pages.len()), (3, 3));
        assert_eq!(pages[0], ["1", "2"]);
        assert_eq!(pages[1], ["3", "4"]);
        assert_eq!(pages[2], ["5"]);
        // The measurement agrees, which is what makes a footer's {pages} true.
        let (m, lines) = measure(&buf, &lay, &CancelToken::new(), &Progress::default()).unwrap();
        assert_eq!((m, lines), (3, 5));
    }

    #[test]
    fn the_bands_are_written_on_every_page_and_the_range_keeps_which_ones() {
        let (_f, buf) = buf_with(b"a\nb\nc\nd\n");
        let v = Vars {
            file: "p.txt".into(),
            ..Default::default()
        };
        let lay = Layout {
            cols: 10,
            rows: 2,
            header: Some("{file} {page}".into()),
            footer: Some("- {page} -".into()),
            ..Default::default()
        };
        let job = Job {
            lay: &lay,
            v: &v,
            from: 2,
            to: None,
            pages: Some(2),
        };
        let mut pages: Vec<Page> = Vec::new();
        let n = run(&buf, &job, &CancelToken::new(), &Progress::default(), |p| {
            if !p.lines.is_empty() {
                pages.push(p.clone());
            }
            Ok(())
        })
        .unwrap();
        assert_eq!((n, pages.len()), (2, 1));
        assert_eq!(pages[0].number, 2);
        assert_eq!(pages[0].first, 3);
        assert_eq!(pages[0].lines, ["p.txt 2", "", "c", "d", "", "- 2 -"]);
    }

    #[test]
    fn a_wrapped_line_uses_the_rows_it_costs_in_both_passes() {
        let (_f, buf) = buf_with(b"aaaaaaaaaa\nbbbbbbbbbb\n");
        let lay = Layout {
            cols: 4,
            rows: 2,
            ..Default::default()
        };
        let job = Job {
            lay: &lay,
            v: &Vars::default(),
            from: 1,
            to: None,
            pages: None,
        };
        let mut pages: Vec<Vec<String>> = Vec::new();
        let n = run(&buf, &job, &CancelToken::new(), &Progress::default(), |p| {
            pages.push(p.lines.clone());
            Ok(())
        })
        .unwrap();
        let (m, _) = measure(&buf, &lay, &CancelToken::new(), &Progress::default()).unwrap();
        // Ten characters at four a row: three rows a line, six rows, three pages of two.
        assert_eq!((n, m, pages.len()), (3, 3, 3));
        assert_eq!(pages[0], ["aaaa", "aaaa"]);
        assert_eq!(pages[1], ["aa", "bbbb"]);
    }

    #[test]
    fn text_pages_are_separated_by_a_form_feed() {
        let (_f, buf) = buf_with(b"1\n2\n3\n");
        let lay = Layout {
            cols: 8,
            rows: 2,
            ..Default::default()
        };
        let job = Job {
            lay: &lay,
            v: &Vars::default(),
            from: 1,
            to: None,
            pages: None,
        };
        let mut out = Vec::new();
        let n = write_text(
            &buf,
            &job,
            &CancelToken::new(),
            &Progress::default(),
            &mut out,
        )
        .unwrap();
        assert_eq!(n, 2);
        assert_eq!(String::from_utf8(out).unwrap(), "1\n2\n\x0c3\n");
    }

    #[test]
    fn an_html_sheet_says_where_it_ends_and_escapes_what_needs_it() {
        let (_f, buf) = buf_with("a<b>&c\n中文\n".as_bytes());
        let lay = Layout {
            cols: 40,
            rows: 8,
            ..Default::default()
        };
        let job = Job {
            lay: &lay,
            v: &Vars::default(),
            from: 1,
            to: None,
            pages: None,
        };
        let mut out = Vec::new();
        let sheet = Sheet {
            paper: paper("A4").unwrap(),
            landscape: false,
            margin: 20.0,
            size: 10.0,
        };
        write_html(
            &buf,
            &job,
            &CancelToken::new(),
            &Progress::default(),
            &sheet,
            &mut out,
        )
        .unwrap();
        let text = String::from_utf8(out).unwrap();
        assert!(text.contains("size: A4 portrait"), "{text}");
        assert!(text.contains("margin: 20mm"), "{text}");
        assert!(text.contains("a&lt;b&gt;&amp;c"), "{text}");
        assert!(text.contains("中文"), "{text}");
        assert_eq!(text.matches("<div class=\"page\">").count(), 1);
    }

    #[test]
    fn an_empty_file_is_one_page_of_nothing_in_both_passes() {
        let (_f, buf) = buf_with(b"");
        let lay = Layout::default();
        let job = Job {
            lay: &lay,
            v: &Vars::default(),
            from: 1,
            to: None,
            pages: None,
        };
        let mut pages = 0;
        let n = run(&buf, &job, &CancelToken::new(), &Progress::default(), |p| {
            pages += 1;
            assert_eq!(p.number, 1);
            Ok(())
        })
        .unwrap();
        let (m, lines) = measure(&buf, &lay, &CancelToken::new(), &Progress::default()).unwrap();
        assert_eq!((n, pages, m, lines), (1, 1, 1, 0));
    }

    #[test]
    fn a_range_beyond_the_end_prints_nothing_rather_than_the_last_page() {
        let (_f, buf) = buf_with(b"1\n2\n3\n");
        let lay = Layout {
            cols: 8,
            rows: 2,
            ..Default::default()
        };
        let job = Job {
            lay: &lay,
            v: &Vars::default(),
            from: 9,
            to: None,
            pages: Some(2),
        };
        let mut out = Vec::new();
        let n = write_text(
            &buf,
            &job,
            &CancelToken::new(),
            &Progress::default(),
            &mut out,
        )
        .unwrap();
        assert_eq!(n, 2);
        assert!(out.is_empty(), "{out:?}");
    }

    /// A file as the editor opens one: no window, and reads that wait rather than answer `Pending`.
    fn buf_with(data: &[u8]) -> (tempfile::NamedTempFile, TextBuf) {
        let mut f = tempfile::NamedTempFile::new().unwrap();
        f.write_all(data).unwrap();
        f.flush().unwrap();
        let src = Arc::new(Source::open(f.path(), OpenMode::Auto).unwrap());
        let idx = crate::index::build_blocking(&src, Codec::utf8());
        let mut t = TextBuf::new(src, idx, Codec::utf8());
        t.blocking = true;
        (f, t)
    }
}
