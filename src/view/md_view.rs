//! The rendered view of a Markdown file: the document its text describes rather than the lines that
//! write it. Only the lines on screen are read and set, which is what lets a file of any size paint in
//! the time a short one does. The pane keeps its place by byte offset like every other view of a
//! document, so in the split view the source and the rendering answer to one position in the file:
//! scrolling either leaves the other looking at the same part of it.

use std::collections::HashMap;

use egui::{
    epaint, pos2, text, Align2, Color32, CursorIcon, EventFilter, FontFamily, FontId, Rect,
    Response, Sense, Stroke, Ui,
};

use verilume::filter::line_start_at;
use verilume::lines::LineReader;
use verilume::markdown::{self, Blocks, Kind, SpanKind, Styles};
use verilume::text::TextBuf;

use crate::app::document::Document;
use crate::app::i18n::{tr, trf};

/// Space between the pane's edge and its text, and the strip its scroll bar keeps.
const PAD: f32 = 18.0;
const BAR: f32 = 13.0;
/// Most lines one frame reads and sets. A pane holds fewer than this, so the cap only bites a document
/// whose every line is a block of its own, which is what keeps a frame's work bounded.
const LINES_MAX: usize = 200;
/// Most characters of a cell whose width a table's columns are measured on.
const MEASURE_MAX: usize = 120;

/// The pane's colours, from the theme it is drawn in. A rendering adds one colour of its own to the
/// text it comes from: links, since nothing in the file's own text says where one stands.
struct Look {
    bg: Color32,
    fg: Color32,
    /// List markers, quotations and the pane's own notes, which are said quietly.
    dim: Color32,
    /// Rules, table lines and a quotation's bar.
    rule: Color32,
    /// Behind the lines of a fence.
    code_bg: Color32,
    link: Color32,
    /// Behind the words the document has chosen, which is the same tint the source pane gives them.
    sel: Color32,
}

impl Look {
    fn new(v: &egui::Visuals) -> Look {
        let (fg, bg) = (v.text_color(), v.panel_fill);
        Look {
            bg,
            fg,
            dim: mix(fg, bg, if v.dark_mode { 0.35 } else { 0.45 }),
            rule: mix(fg, bg, 0.55),
            code_bg: v.code_bg_color,
            link: v.hyperlink_color,
            sel: v.selection.bg_fill,
        }
    }
}

fn mix(a: Color32, b: Color32, t: f32) -> Color32 {
    let ch = |x: u8, y: u8| (x as f32 + (y as f32 - x as f32) * t).round() as u8;
    Color32::from_rgb(ch(a.r(), b.r()), ch(a.g(), b.g()), ch(a.b(), b.b()))
}

/// One line of the file as the pane sees it, with the block it belongs to.
struct Line {
    /// Where it begins in the file, which is what a click answers with and what the source pane calls
    /// the same place.
    start: u64,
    /// Its bytes, the line break left off.
    len: u64,
    text: String,
    kind: Kind,
    /// The line a block began on: only there do its space above and its marker or hashes belong.
    head: bool,
    /// The block's index among the seams, which is how a row finds the table its columns are shared on.
    seam: usize,
}

/// A line's words as they stand on the page: its markup taken off, with what was taken and what hangs
/// beside the words instead of standing among them.
struct Shown<'a> {
    /// Bytes of the file that come before `body`, which a click has to add back.
    skip: u64,
    body: &'a str,
    /// A bullet, an item's number or a task's box.
    mark: Option<String>,
}

impl Line {
    fn shown(&self) -> Shown<'_> {
        if !self.head {
            // A block's second line keeps what it wrote: a `#` there is a character, not a heading.
            return Shown {
                skip: 0,
                body: &self.text,
                mark: None,
            };
        }
        let t = self.text.trim_start();
        let at = |body: &str| (body.as_ptr() as usize - self.text.as_ptr() as usize) as u64;
        match self.kind {
            Kind::Heading(_) => match markdown::heading(t) {
                Some((_, title)) => Shown {
                    skip: at(title),
                    body: title,
                    mark: None,
                },
                None => Shown {
                    skip: at(t),
                    body: t,
                    mark: None,
                },
            },
            Kind::Quote => match t.strip_prefix('>') {
                Some(rest) => {
                    let body = rest.trim_start();
                    Shown {
                        skip: at(body),
                        body,
                        mark: None,
                    }
                }
                None => Shown {
                    skip: at(t),
                    body: t,
                    mark: None,
                },
            },
            Kind::Item(_, numbered) => {
                let (marker, rest) = split_marker(t);
                // A task's box hangs in the indent like the bullet it stands in place of, and its words
                // follow the box rather than starting under it.
                let (mark, body) = match task_box(rest) {
                    Some(b) => {
                        let after = &rest[rest.find(']').unwrap_or(0) + 1..];
                        (b.to_string(), after.trim_start())
                    }
                    None if numbered => (marker.to_string(), rest.trim_start()),
                    None => ('\u{2022}'.to_string(), rest.trim_start()),
                };
                Shown {
                    skip: at(body),
                    body,
                    mark: Some(mark),
                }
            }
            _ => Shown {
                skip: 0,
                body: &self.text,
                mark: None,
            },
        }
    }
}

/// A list item's marker and what follows it. An ordered item keeps its own number, which is how a reader
/// knows which item they are on; a bullet is painted as one rather than as the character wrote it.
fn split_marker(t: &str) -> (&str, &str) {
    if let Some(n) = t.find(['.', ')']) {
        if (1..=3).contains(&n) && t[..n].bytes().all(|b| b.is_ascii_digit()) {
            return (&t[..n], &t[n + 1..]);
        }
    }
    ("", t.get(1..).unwrap_or(t))
}

/// The box a task item is written with, the one thing in a Markdown line that reads better as a glyph
/// than as its own two characters.
fn task_box(rest: &str) -> Option<char> {
    let inner = rest.trim_start().strip_prefix('[')?;
    let (mark, _) = inner.split_once(']')?;
    match mark.trim() {
        "" => Some('\u{2610}'),
        "x" | "X" => Some('\u{2611}'),
        _ => None,
    }
}

/// How a line of a block is set.
struct Face {
    font: FontId,
    color: Color32,
    /// Space above a block's first line, so two paragraphs stand further apart than two lines of one.
    gap: f32,
    indent: f32,
    bold: bool,
    italic: bool,
    bg: Option<Color32>,
    /// How a code block's background is rounded: only its first line's top and its last line's bottom,
    /// so the lines between read as one framed block rather than a stack of tiles.
    round: epaint::CornerRadiusF32,
}

/// Where one run of a laid-out line stands: the character it starts on among the words the galley
/// holds, the bytes of the line its words were written across, and what those left out.
#[derive(Clone, Copy)]
struct Placed {
    chars: usize,
    at: usize,
    end: usize,
    marks: markdown::Marks,
}

/// A run of text on the page and the place its words were written, so that pointing at a word means
/// the same as pointing at it in the source. The line's bytes are kept beside it because a click is
/// answered a character at a time, and the markup between the runs is only in the bytes.
struct Hit<'a> {
    rect: Rect,
    galley: std::sync::Arc<epaint::Galley>,
    /// Where the words were laid out, which is not the left of `rect`: that reaches into the
    /// margin to catch a pointer, and a click measured from it lands characters away.
    origin: egui::Pos2,
    src: &'a str,
    start: u64,
    placed: Vec<Placed>,
}

/// Where each run of a line's words comes to stand once the markup has been read off them.
fn placement(runs: &[markdown::Run]) -> Vec<Placed> {
    let mut chars = 0;
    runs.iter()
        .map(|r| {
            let p = Placed {
                chars,
                at: r.at,
                end: r.end,
                marks: r.marks(),
            };
            chars += r.span.text().chars().count();
            p
        })
        .collect()
}

/// The byte of `src` a pointer on the `chars`-th character of a line answers with, which is the
/// character's own run and as many of its words as stand before the pointer.
fn caret_byte(src: &str, placed: &[Placed], chars: usize) -> Option<usize> {
    let k = placed
        .partition_point(|p| p.chars <= chars)
        .saturating_sub(1);
    let p = placed.get(k)?;
    let within = chars - p.chars;
    Some(p.at + markdown::shown_byte(&src[p.at..p.end], within, p.marks))
}

/// The document's place: the bytes its chosen words cover, which the rendering tints the way the
/// source does. A find answers with a selection, which is how a search reaches a file read as text
/// rather than as the markup that wrote it.
struct Sel {
    from: u64,
    to: u64,
}

/// The characters of a laid-out group that a selection covers, counted among the words it set
/// rather than the bytes it was written across. Markup takes no characters: a selection reaching
/// into the stars of `**bold**` marks only the word between them, and one covering nothing but
/// stars marks nothing at all.
fn shown_span(src: &str, p: &Placed, start: u64, sel: &Sel) -> Option<(usize, usize)> {
    let (a, b) = (start + p.at as u64, start + p.end as u64);
    let (lo, hi) = (sel.from.max(a), sel.to.min(b));
    if lo >= hi {
        return None;
    }
    let words = &src[p.at..p.end];
    let from = markdown::shown_char(words, (lo - a) as usize, p.marks);
    let to = markdown::shown_char(words, (hi - a) as usize, p.marks);
    (from < to).then(|| (p.chars + from, p.chars + to))
}

/// The selection behind the words of a line: a rectangle per line its words broke over, so a mark
/// follows the text across a wrap and sits under them rather than over the page beside them.
#[allow(clippy::too_many_arguments)]
fn paint_sel(
    ui: &Ui,
    galley: &epaint::Galley,
    origin: egui::Pos2,
    src: &str,
    placed: &[Placed],
    start: u64,
    sel: &Sel,
    look: &Look,
    marks: &mut Vec<(Rect, u64, u64)>,
) {
    for p in placed {
        let Some((from, to)) = shown_span(src, p, start, sel) else {
            continue;
        };
        // The bytes a mark hides are the selection's own, which is what a test reads them for.
        let (a, b) = (
            sel.from.max(start + p.at as u64),
            sel.to.min(start + p.end as u64),
        );
        for rect in span_rects(galley, origin, from, to) {
            ui.painter().rect_filled(rect, 0.0, look.sel);
            marks.push((rect, a, b));
        }
    }
}

/// Where the pane's notice about itself goes: a file with nothing to render says so in the middle of it,
/// and one that is only part rendered says so in its corner, where it does not stand over the document.
enum At {
    Middle,
    Corner,
}

/// The rendered pane. `split` says the source stands beside it, in which case the pane follows that
/// one's place in the file and takes no wheel, key or pointer of its own. `actions` collects what
/// the pane asks the document for, which is the same list the source's keys are answered through.
pub fn show(
    ui: &mut Ui,
    doc: &mut Document,
    split: bool,
    font_size: f32,
    actions: &mut Vec<super::text_view::ViewAction>,
) {
    let look = Look::new(ui.visuals());
    let full = ui.available_rect_before_wrap();
    ui.set_clip_rect(full);
    ui.painter().rect_filled(full, 0.0, look.bg);
    let area = Rect::from_min_max(full.min, pos2(full.right() - BAR, full.bottom()));
    doc.view.md_rect = Some(area);
    if !doc.is_ready() {
        return;
    }
    let id = ui.id().with(("mdview", doc.id));
    let resp = ui.interact(full, id, Sense::click_and_drag());
    if !split {
        ui.memory_mut(|mem| {
            mem.set_focus_lock_filter(
                id,
                EventFilter {
                    tab: true,
                    horizontal_arrows: true,
                    vertical_arrows: true,
                    escape: false,
                },
            )
        });
        // A press out on the strip is answered with the strip over the pane, and egui takes the
        // pane's keyboard back at the end of that frame, so it is asked for again on the next —
        // unless something else has since been clicked and holds it.
        if std::mem::take(&mut doc.view.md_ask_focus)
            && !ui.memory(|m| m.focused().is_some_and(|f| f != id))
        {
            resp.request_focus();
        }
        if resp.clicked() || resp.drag_started() {
            resp.request_focus();
            doc.view.md_ask_focus = true;
        }
        // Escape reaches the find from here too: egui takes the pane's focus away at the frame's
        // start, before it is drawn, so a pane that has just lost it is where the key was pressed.
        if (resp.has_focus() || resp.lost_focus())
            && !doc.has_selection()
            && ui.input(|i| i.key_pressed(egui::Key::Escape))
        {
            actions.push(super::text_view::ViewAction::Escape);
        }
        if resp.hovered() {
            ui.ctx().set_cursor_icon(CursorIcon::Text);
        }
    }

    // A jump made outside the pane — Go to line, a find, a bookmark — is answered here, because the
    // text view that usually follows the caret is not drawn while a rendering is.
    let follow = !split && std::mem::take(&mut doc.view.scroll_to_caret);

    let (blocks, code, loading, error, frac) = match &doc.md {
        Some(r) => {
            let m = r.data.lock().unwrap();
            (
                m.blocks.clone(),
                m.code.clone(),
                !m.done,
                m.error.clone(),
                r.progress.fraction(),
            )
        }
        None => (Default::default(), Default::default(), false, None, 0.0),
    };
    // The document has words the blocks were not read for, which is true between a keystroke and the
    // pass that follows it. The rendering keeps showing the document as it was and says so.
    let stale = doc.md.as_ref().is_some_and(|r| r.version != doc.version);

    let zoom = ui.ctx().zoom_factor();
    let prop = FontId::new(
        font_size / zoom,
        FontFamily::Name(crate::app::fonts::MD_TEXT.into()),
    );
    let mono = FontId::monospace(font_size / zoom);
    let row_h = ui.ctx().fonts_mut(|f| f.row_height(&prop)).max(1.0);
    // A table's columns are measured in the file's own words, of which a square-script letter takes the
    // width of two Latin ones.
    let cell_w = ui.ctx().fonts_mut(|f| f.glyph_width(&prop, 'm')).max(1.0);

    let mut lines = gather(&doc.buf, &blocks, doc.view.top);
    if follow && !lines.is_empty() {
        let caret = doc.view.caret;
        let shown_to = lines.last().map_or(0, |l| l.start + l.len);
        if !(doc.view.top..shown_to).contains(&caret) {
            if let Some(at) = line_start_at(&doc.buf, caret) {
                doc.view.top = at;
                lines = gather(&doc.buf, &blocks, at);
            }
        }
    }
    if lines.is_empty() && doc.view.top > 0 {
        // A page or a bar press can leave the pane past the last line it has words on, where it
        // draws nothing and reads as an empty document. It stands back at its last known block.
        if let Some(at) = blocks
            .seams
            .last()
            .map(|s| s.start)
            .filter(|at| *at < doc.view.top)
        {
            doc.view.top = at;
            lines = gather(&doc.buf, &blocks, at);
        }
    }
    if lines.is_empty() {
        doc.view.md_painted.clear();
        doc.view.md_links.clear();
        doc.view.md_hits.clear();
        doc.view.md_marks.clear();
        doc.view.md_bar = None;
        doc.view.md_bar_rows.clear();
        doc.view.md_bar_press = None;
        note(
            ui,
            area,
            &look,
            &prop,
            &blocks,
            loading,
            &error,
            frac,
            stale,
            At::Middle,
        );
        return;
    }

    let mut y = area.top() + PAD * 0.4;
    // The document's place, when it has chosen words. Reading it before the frame paints keeps
    // every mark on the bytes the pane answers a click with. A find leaves its current match
    // chosen, which is what makes a search show in a file read as text rather than as markup.
    let place = doc.has_selection().then(|| {
        let (from, to) = doc.selection();
        Sel { from, to }
    });
    let sel = place.as_ref();
    let mut hits = Vec::new();
    let mut links: Vec<(Rect, String)> = Vec::new();
    let mut marks: Vec<(Rect, u64, u64)> = Vec::new();
    let mut painted: Vec<(String, &'static str)> = Vec::new();
    // A document is read in a column, not across the whole pane: past a measure the eye loses the line
    // it is on, so the words stop at a comfortable width while the pane's own furniture spans it.
    let content_right = (area.right() - PAD).min(area.left() + PAD + 900.0);
    for (i, line) in lines.iter().enumerate() {
        let mut f = face(line, &prop, &mono, row_h, &look);
        if line.head {
            y += f.gap;
        }
        if y > area.bottom() {
            break;
        }
        let x = (area.left() + PAD + f.indent).min(area.right() - 24.0);
        let right = content_right.max(x + 24.0);
        if matches!(line.kind, Kind::Code) {
            // One frame around the whole fence: rounded only where the block begins and ends.
            let last = lines.get(i + 1).is_none_or(|n| n.seam != line.seam);
            let top = if line.head { 4.0 } else { 0.0 };
            let bot = if last { 4.0 } else { 0.0 };
            f.round = epaint::CornerRadiusF32 {
                nw: top,
                ne: top,
                sw: bot,
                se: bot,
            };
        }
        let h = match line.kind {
            Kind::Rule => {
                ui.painter()
                    .hline(x..=right, y + row_h * 0.4, Stroke::new(1.0, look.rule));
                row_h
            }
            Kind::Head | Kind::Row => paint_cells(
                ui,
                line,
                &f,
                x,
                y,
                right,
                cell_w,
                blocks.table_of(line.seam),
                &look,
                &blocks.defs,
                sel,
                &mut hits,
                &mut links,
                &mut marks,
            ),
            _ => paint_words(
                ui,
                line,
                &f,
                x,
                y,
                right,
                &code,
                &look,
                &blocks.defs,
                sel,
                &mut hits,
                &mut links,
                &mut marks,
            ),
        };
        if matches!(line.kind, Kind::Quote) {
            ui.painter().vline(
                area.left() + PAD * 0.5,
                y..=y + h,
                Stroke::new(2.0, look.rule),
            );
        }
        // A first- or second-level heading is underlined with a hairline and stands clear of what
        // follows, which is how a document marks its parts rather than just enlarging its words.
        if line.head && matches!(line.kind, Kind::Heading(1) | Kind::Heading(2)) {
            ui.painter()
                .hline(x..=right, y + h + row_h * 0.28, Stroke::new(1.0, look.rule));
            y += row_h * 0.4;
        }
        if painted.len() < 32 && line.head {
            let body = line.shown().body.trim().to_string();
            painted.push((body, kind_name(line.kind)));
        }
        y += h + 1.0;
    }
    doc.view.md_painted = painted;
    doc.view.md_links = links;
    doc.view.md_hits = hits.iter().map(|h| (h.rect, h.start)).collect();
    doc.view.md_marks = marks;

    if !split {
        bar(ui, doc, &resp, area, &blocks, &lines, &look);
        scroll(ui, &resp, doc, row_h);
        // Cloned: the frame acts on the answer, and `press` needs the document it came from.
        let hit = resp
            .hover_pos()
            .and_then(|p| link_at(&doc.view.md_links, p).cloned());
        match hit {
            Some((rect, url)) => {
                // The hand says the words lead somewhere and the notice says where, which is what a
                // person reads before a file of theirs sends them off to another program.
                ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
                let id = ui.id().with(("mdlink", url.as_str()));
                ui.interact(rect, id, Sense::hover())
                    .on_hover_text(url.as_str());
                if resp.clicked() {
                    ui.ctx().open_url(egui::OpenUrl::new_tab(url));
                }
            }
            // Anything else it stands on is the document's own words, where a click puts the caret.
            None => press(doc, &resp, &hits),
        }
    }
    if loading || error.is_some() || stale || blocks.capped {
        note(
            ui,
            area,
            &look,
            &prop,
            &blocks,
            loading,
            &error,
            frac,
            stale,
            At::Corner,
        );
    }
}

/// The lines from `top` on, each with the block it belongs to, which is where its style comes from.
/// Blank lines are left out: the space between two blocks belongs to the blocks, not to an empty line.
fn gather(buf: &TextBuf, blocks: &Blocks, top: u64) -> Vec<Line> {
    let mut out = Vec::new();
    let codec = buf.codec;
    let mut lines = LineReader::at(buf, top);
    // An index into the blocks rather than a copy of them: a file can hold a million, and a pane reads
    // the handful it is drawing.
    let mut bi = blocks.at(top).unwrap_or(0);
    while let Ok(Some((off, raw))) = lines.next() {
        while bi + 1 < blocks.seams.len() && blocks.seams[bi].end < off {
            bi += 1;
        }
        let seam = blocks.seams.get(bi).copied();
        // A line no block claims — a fence's own marks, a table's line of dashes, a setext
        // underline, a reference definition — is the document's framing and paints nothing.
        if seam.is_some_and(|s| off < s.start || off > s.end) {
            continue;
        }
        let kind = seam.map_or(Kind::Para, |s| s.kind);
        let text = codec.decode_lossy(raw);
        if text.trim().is_empty() && !matches!(kind, Kind::Code) {
            continue;
        }
        out.push(Line {
            start: off,
            len: raw.len() as u64,
            head: seam.is_some_and(|s| s.start == off),
            kind,
            text,
            seam: bi,
        });
        if out.len() >= LINES_MAX {
            break;
        }
    }
    out
}

/// How a line is set, from the block it is part of.
fn face(line: &Line, prop: &FontId, mono: &FontId, row_h: f32, look: &Look) -> Face {
    let base = prop.size;
    let mut f = Face {
        font: prop.clone(),
        color: look.fg,
        gap: row_h * 0.3,
        indent: 0.0,
        bold: false,
        italic: false,
        bg: None,
        round: epaint::CornerRadiusF32::ZERO,
    };
    match line.kind {
        Kind::Heading(level) => {
            let n = usize::from(level.clamp(1, 6)) - 1;
            // Six sizes carry a heading's level, the largest holding least of the screen.
            f.font = FontId::new(
                base * [1.7, 1.45, 1.28, 1.15, 1.06, 1.0][n],
                prop.family.clone(),
            );
            f.gap = row_h * [1.6, 1.3, 1.1, 0.9, 0.8, 0.7][n];
            f.bold = true;
        }
        Kind::Item(depth, _) => {
            // The marker hangs in the indent, so the words of items at one depth start in one column.
            f.indent = base * (0.9 + 0.9 * f32::from(depth.min(8)));
            f.gap = row_h * 0.15;
        }
        Kind::Head => {
            f.bold = true;
            f.gap = row_h * 0.4;
        }
        Kind::Row => f.gap = 0.0,
        Kind::Quote => {
            f.indent = base * 0.9;
            // A quotation is the document's own words, set a shade quieter beside its bar rather than
            // slanted: italics are for emphasis the writer chose, not for every quoted line.
            f.color = mix(look.fg, look.bg, 0.2);
            f.gap = 0.0;
        }
        Kind::Code => {
            f.font = mono.clone();
            f.bg = Some(look.code_bg);
            f.indent = 6.0;
            f.gap = 0.0;
        }
        Kind::Rule => f.gap = row_h * 0.5,
        Kind::Para => {}
    }
    f
}

/// The words of a line appended to the job it is set in, with their markup read off. A link's
/// characters are noted by where they stand in the job, and that is what its place on the screen
/// is found from once the words are laid out. The runs come back with where their words were
/// written, which is what a click on them is answered with.
#[allow(clippy::too_many_arguments)]
fn append_spans(
    job: &mut text::LayoutJob,
    body: &str,
    defs: &HashMap<String, String>,
    f: &Face,
    look: &Look,
    mono: bool,
    runs: &mut Vec<(usize, usize, String)>,
    chips: &mut Vec<(usize, usize)>,
) -> Vec<Placed> {
    let spans = markdown::inline_runs_with(body, defs);
    let placed = placement(&spans);
    for (i, run) in spans.iter().enumerate() {
        let span = &run.span;
        let words = span.text();
        let start = placed[i].chars;
        let end = placed
            .get(i + 1)
            .map_or(start + words.chars().count(), |p| p.chars);
        let url = match &span.kind {
            SpanKind::Link(url) | SpanKind::Image(url) => Some(url),
            _ => None,
        };
        if let Some(url) = url {
            runs.push((start, end, url.clone()));
        }
        if span.kind == SpanKind::Code {
            chips.push((start, end));
        }
        let font_id = weighted(
            f.font.size,
            mono && span.kind == SpanKind::Code,
            f.bold || span.style.has(Styles::STRONG),
            f.italic || span.style.has(Styles::EM),
        );
        job.append(
            words,
            0.0,
            text::TextFormat {
                font_id,
                color: if url.is_some() { look.link } else { f.color },
                underline: if url.is_some() {
                    Stroke::new(0.6, look.link)
                } else {
                    Stroke::NONE
                },
                strikethrough: if span.style.has(Styles::STRIKE) {
                    Stroke::new(0.6, f.color)
                } else {
                    Stroke::NONE
                },
                ..Default::default()
            },
        );
    }
    placed
}

/// Where the characters `from..to` of a laid-out line stand, in the coordinates it was painted
/// at: one rectangle per line it broke over, so a link that wraps can be clicked on either, and
/// the blank end of a line stays what it is — the paragraph below it.
fn span_rects(galley: &epaint::Galley, at: egui::Pos2, from: usize, to: usize) -> Vec<Rect> {
    let mut out = Vec::new();
    let mut before = 0usize;
    for row in &galley.rows {
        let end = before + row.glyphs.len();
        if !row.glyphs.is_empty() && from < end && to > before {
            let r = row.rect().translate(at.to_vec2());
            let a = r.min.x + row.glyphs[from.max(before) - before].pos.x;
            // The run's last character ends where the next one starts, or where the line does.
            let b = row
                .glyphs
                .get(to.min(end) - before)
                .map_or(r.max.x, |g| r.min.x + g.pos.x);
            out.push(Rect::from_min_max(
                pos2(a, r.min.y),
                pos2(b.max(a + 1.0), r.max.y),
            ));
        }
        before = end;
    }
    out
}

/// The chip behind an inline code span: a quiet rounded tile the width of its words, which is how a
/// reader tells a word the file wrote as code from the prose around it.
fn paint_chips(
    ui: &Ui,
    galley: &epaint::Galley,
    at: egui::Pos2,
    chips: &[(usize, usize)],
    look: &Look,
) {
    for (from, to) in chips {
        for rect in span_rects(galley, at, *from, *to) {
            let chip = Rect::from_min_max(
                pos2(rect.min.x - 2.0, rect.min.y - 1.0),
                pos2(rect.max.x + 2.0, rect.max.y + 1.0),
            );
            ui.painter()
                .rect_filled(chip, 3.0, mix(look.bg, look.fg, 0.16));
        }
    }
}

/// The link a pointer stands on, and which part. Only an address the system can show as a page
/// answers: a rendered file is words a person wrote, not a program that may start one, so
/// `javascript:` and the rest are painted as a link and left as ordinary words to a click,
/// which puts the caret where the pointer is.
pub(crate) fn link_at(links: &[(Rect, String)], pos: egui::Pos2) -> Option<&(Rect, String)> {
    links
        .iter()
        .find(|(rect, url)| rect.contains(pos) && openable(url))
}

/// Whether clicking an address may hand it to another program.
fn openable(url: &str) -> bool {
    let lower = url.to_ascii_lowercase();
    lower.starts_with("http://") || lower.starts_with("https://") || lower.starts_with("mailto:")
}

/// A fence's line coloured by the spans the worker read for it, the gaps between them left the text's
/// own colour; a line the worker has not coloured yet paints plain.
fn paint_code(
    job: &mut text::LayoutJob,
    body: &str,
    f: &Face,
    code: &[crate::app::md_panel::CodeBlock],
    at: u64,
    dark: bool,
) {
    let spans = code
        .iter()
        .find(|b| b.start <= at && at <= b.end)
        .and_then(|b| b.lines.iter().find(|l| l.at == at))
        .map(|l| l.spans.as_slice())
        .unwrap_or(&[]);
    if spans.is_empty() {
        job.append(body, 0.0, fmt(f.font.clone(), f.color));
        return;
    }
    let mut cur = 0;
    for (a, b, k) in spans {
        let a = (*a).min(body.len());
        let b = (*b).min(body.len());
        if a > cur {
            job.append(
                body.get(cur..a).unwrap_or(""),
                0.0,
                fmt(f.font.clone(), f.color),
            );
        }
        if b > a {
            job.append(
                body.get(a..b).unwrap_or(""),
                0.0,
                fmt(f.font.clone(), crate::view::highlight::color(*k, dark)),
            );
        }
        cur = cur.max(b);
    }
    if cur < body.len() {
        job.append(
            body.get(cur..).unwrap_or(""),
            0.0,
            fmt(f.font.clone(), f.color),
        );
    }
}

/// A line of running text, a heading, a quotation, a list item or a fence.
#[allow(clippy::too_many_arguments)]
fn paint_words<'a>(
    ui: &mut Ui,
    line: &'a Line,
    f: &Face,
    x: f32,
    y: f32,
    right: f32,
    code: &[crate::app::md_panel::CodeBlock],
    look: &Look,
    defs: &HashMap<String, String>,
    sel: Option<&Sel>,
    hits: &mut Vec<Hit<'a>>,
    links: &mut Vec<(Rect, String)>,
    marks: &mut Vec<(Rect, u64, u64)>,
) -> f32 {
    let shown = line.shown();
    if shown.body.is_empty() {
        return f.font.size * 0.6;
    }
    let mut job = text::LayoutJob {
        wrap: text::TextWrapping::wrap_at_width((right - x).max(24.0)),
        ..Default::default()
    };
    // A fence's lines are coloured by the spans the worker read for them; a block's continuations are
    // the file's own characters; only the line that begins a block of words is read for the markup in it.
    let mut runs: Vec<(usize, usize, String)> = Vec::new();
    let mut chips: Vec<(usize, usize)> = Vec::new();
    let placed = if matches!(line.kind, Kind::Code) {
        paint_code(
            &mut job,
            shown.body,
            f,
            code,
            line.start,
            ui.visuals().dark_mode,
        );
        vec![Placed {
            chars: 0,
            at: 0,
            end: shown.body.len(),
            marks: markdown::Marks::None,
        }]
    } else if !line.head {
        let plain = weighted(f.font.size, false, f.bold, f.italic);
        job.append(shown.body, 0.0, fmt(plain, f.color));
        vec![Placed {
            chars: 0,
            at: 0,
            end: shown.body.len(),
            marks: markdown::Marks::None,
        }]
    } else {
        append_spans(
            &mut job, shown.body, defs, f, look, true, &mut runs, &mut chips,
        )
    };
    let galley = ui.ctx().fonts_mut(|fonts| fonts.layout_job(job));
    let h = galley.size().y;
    for (from, to, url) in &runs {
        for rect in span_rects(&galley, pos2(x, y), *from, *to) {
            links.push((rect, url.clone()));
        }
    }
    if let Some(bg) = f.bg {
        ui.painter().rect_filled(
            Rect::from_min_max(pos2(x - 6.0, y - 2.0), pos2(right, y + h + 2.0)),
            f.round,
            bg,
        );
    }
    paint_chips(ui, &galley, pos2(x, y), &chips, look);
    if let Some(mark) = shown.mark {
        ui.painter().text(
            pos2(x - 0.35 * f.font.size, y),
            Align2::RIGHT_TOP,
            mark,
            f.font.clone(),
            look.dim,
        );
    }
    // The document's own choice, set behind its words: what a find leaves lit when the file is read
    // as text instead of as the markup that wrote it.
    let start = line.start + shown.skip;
    if let Some(sel) = sel {
        paint_sel(
            ui,
            &galley,
            pos2(x, y),
            shown.body,
            &placed,
            start,
            sel,
            look,
            marks,
        );
    }
    let painted = galley.clone();
    ui.painter().galley(pos2(x, y), galley, look.fg);
    hits.push(Hit {
        rect: Rect::from_min_max(pos2(x - 8.0, y), pos2(right, y + h)),
        galley: painted,
        origin: pos2(x, y),
        src: shown.body,
        start,
        placed,
    });
    h
}

/// A table row: its cells at the widths the whole table shares, which is what makes a row read as part
/// of a table rather than as a line with bars in it, and at the alignment its column's dashes asked
/// for. Each cell is registered where it stands, so a click in a column puts the caret on the words in
/// it as it does in a paragraph.
#[allow(clippy::too_many_arguments)]
fn paint_cells<'a>(
    ui: &mut Ui,
    line: &'a Line,
    f: &Face,
    x: f32,
    y: f32,
    right: f32,
    cell_w: f32,
    table: Option<&markdown::Table>,
    look: &Look,
    defs: &HashMap<String, String>,
    sel: Option<&Sel>,
    hits: &mut Vec<Hit<'a>>,
    links: &mut Vec<(Rect, String)>,
    marks: &mut Vec<(Rect, u64, u64)>,
) -> f32 {
    let shown = line.shown();
    let row = cells(shown.body);
    let inset = PAD * 0.3;
    let mut at = x;
    let mut h = ui.ctx().fonts_mut(|fonts| fonts.row_height(&f.font));
    for (i, (off, cell)) in row.iter().enumerate() {
        // The column's width is the table's, shared by every row; a row painted before the table was
        // measured falls back to its own words.
        let w = table
            .and_then(|t| t.widths.get(i).copied())
            .unwrap_or_else(|| weight(&display(cell, defs)));
        let col_w = (w * cell_w + PAD).clamp(40.0, 360.0);
        let to = (at + col_w).min(right);
        if at >= right {
            break;
        }
        let mut job = text::LayoutJob {
            wrap: text::TextWrapping::wrap_at_width((to - at - inset * 2.0).max(24.0)),
            ..Default::default()
        };
        let mut runs: Vec<(usize, usize, String)> = Vec::new();
        let mut chips: Vec<(usize, usize)> = Vec::new();
        let placed = append_spans(&mut job, cell, defs, f, look, false, &mut runs, &mut chips);
        let galley = ui.ctx().fonts_mut(|fonts| fonts.layout_job(job));
        let text_w = galley.size().x;
        let align = table
            .and_then(|t| t.aligns.get(i).copied())
            .unwrap_or(markdown::Align::Left);
        let tx = match align {
            markdown::Align::Left => at + inset,
            markdown::Align::Center => at + (col_w - text_w) * 0.5,
            markdown::Align::Right => to - inset - text_w,
        }
        .max(at + inset);
        for (from, to, url) in &runs {
            for rect in span_rects(&galley, pos2(tx, y), *from, *to) {
                links.push((rect, url.clone()));
            }
        }
        let ch = galley.size().y;
        h = h.max(ch);
        let start = line.start + shown.skip + *off as u64;
        if let Some(sel) = sel {
            paint_sel(
                ui,
                &galley,
                pos2(tx, y),
                cell,
                &placed,
                start,
                sel,
                look,
                marks,
            );
        }
        paint_chips(ui, &galley, pos2(tx, y), &chips, look);
        let painted = galley.clone();
        ui.painter().galley(pos2(tx, y), galley, look.fg);
        // The column's own words take the pointer, answering with the byte of the row they were
        // written at. Its rect stops at the text's height, so a row of one line claims no more.
        hits.push(Hit {
            rect: Rect::from_min_max(pos2(at, y), pos2(to, y + ch)),
            galley: painted,
            origin: pos2(tx, y),
            src: cell,
            start,
            placed,
        });
        if i + 1 < row.len() {
            ui.painter().vline(
                to + PAD * 0.3,
                y..=y + h,
                Stroke::new(1.0, mix(look.rule, look.bg, 0.5)),
            );
        }
        at = to + PAD * 0.6;
    }
    // A light line under every row keeps the grid legible; the head's is darker, saying where its
    // columns' names stop being its rows.
    let under = if matches!(line.kind, Kind::Head) {
        look.rule
    } else {
        mix(look.rule, look.bg, 0.6)
    };
    ui.painter()
        .hline(x..=at.max(x), y + h + 2.0, Stroke::new(1.0, under));
    h
}

/// A row's cells with the byte each of them starts at in the row: its outer bars and their padding
/// left off. The byte is what a click answers with, so pointing at a cell means the words written
/// there rather than the bars and spaces around them.
fn cells(line: &str) -> Vec<(usize, &str)> {
    let t = line.trim();
    // `t` stands this far into the row, and an outer bar stands at its front.
    let lead = line.len() - line.trim_start().len();
    let (bars, inner) = match t.strip_prefix('|') {
        Some(rest) => (1, rest),
        None => (0, t),
    };
    let inner = inner.strip_suffix('|').unwrap_or(inner);
    let mut out = Vec::new();
    let mut at = 0;
    for part in inner.split('|') {
        let cell = part.trim();
        let pad = part.len() - part.trim_start().len();
        out.push((lead + bars + at + pad, cell));
        at += part.len() + 1;
    }
    out
}

/// A cell's words without the markup that styles them, which is what its column is measured on.
fn display(cell: &str, defs: &HashMap<String, String>) -> String {
    let mut out = String::with_capacity(cell.len());
    for run in markdown::inline_runs_with(cell, defs) {
        out.push_str(run.span.text());
    }
    out
}

/// How many widths a cell's words take, a letter of a square script counting as two: measuring every
/// glyph of every visible row would spend a frame on a table whose columns never change.
fn weight(cell: &str) -> f32 {
    cell.chars()
        .take(MEASURE_MAX)
        .map(|c| if markdown::is_fullwidth(c) { 2.0 } else { 1.0 })
        .sum()
}

/// The pane's own scroll bar. Its thumb stands where the pane's text stands in the file and is as tall
/// as the part of the file the pane holds, and a press lands on a block rather than in the middle one.
/// The marks the file carries are painted on it too, so a search lights a rendering as it does
/// the lines it was read from, and a press out on the track answers to the mark nearest it rather
/// than to the bytes between two marks, which is how the source pane's bar has always answered.
fn bar(
    ui: &mut Ui,
    doc: &mut Document,
    resp: &Response,
    area: Rect,
    blocks: &Blocks,
    lines: &[Line],
    look: &Look,
) {
    let track = Rect::from_min_max(
        pos2(area.right() + 2.0, area.top() + 4.0),
        pos2(area.right() + BAR - 1.0, area.bottom() - 4.0),
    );
    let len = doc.buf.len().max(1) as f32;
    let top = doc.view.top.min(doc.buf.len());
    let bottom = lines
        .last()
        .map_or(top + 1, |l| (l.start + l.len).max(top + 1));
    let span = track.height().max(1.0);
    let h = (span * (bottom - top) as f32 / len).clamp(span.min(28.0), span);
    let y0 = track.top() + (span - h) * (top as f32 / len);
    ui.painter()
        .rect_filled(track, 2.0, mix(look.bg, look.fg, 0.05));
    let thumb = Rect::from_min_max(pos2(track.left(), y0), pos2(track.right(), y0 + h));
    let over = ui.rect_contains_pointer(track);
    ui.painter().rect_filled(
        thumb,
        2.0,
        mix(look.bg, look.fg, if over { 0.45 } else { 0.3 }),
    );
    // The file's own marks on the strip: a search lights a rendering the way it lights the lines it
    // was read from, because both bars place the file's bytes along their length in one step.
    let rows = crate::view::text_view::paint_marks(
        &ui.painter_at(track),
        doc,
        track,
        ui.visuals().dark_mode,
    );
    doc.view.md_bar = Some(track);
    doc.view.md_bar_rows = rows;
    let r = ui.interact(
        track,
        ui.id().with(("mdbar", doc.id)),
        Sense::click_and_drag(),
    );
    let id = r.id;
    let pointer = r.interact_pointer_pos().map(|p| p.y);
    let mark = pointer.and_then(|y| doc.view.scroll_marks.mark_at(track, y));
    let bytes = doc.buf.len().max(1) as f64;
    let to = super::scrollbar::thumb_drag(
        ui,
        &r,
        pointer,
        (track.top(), span),
        (y0, h),
        top as f64 / bytes,
        mark.map(|off| off as f64 / bytes),
    );
    if let Some(f) = to {
        let at = (f * bytes) as u64;
        let seam = blocks
            .at(at)
            .and_then(|i| blocks.seams.get(i))
            .map_or(at, |s| s.start);
        // The press's own three answers, kept for the step that judges them: where the pixels alone
        // pointed, what the row near them was marked with, and where the pane therefore went.
        let pixel = pointer.map_or(top, |y| {
            (((y - track.top()) / span).clamp(0.0, 1.0) as f64 * bytes) as u64
        });
        doc.view.md_bar_press = Some((pixel, mark, seam));
        doc.view.md_ask_focus = true;
        doc.view.top = seam;
        resp.request_focus();
    }
    crate::view::text_view::bar_speech(ui, doc, &r, id, track, 0, bytes as u64);
}

/// Wheel and keys move the pane by the file's own lines — the unit both panes of a split document share,
/// which is what keeps a source and its rendering at one place in the file.
fn scroll(ui: &mut Ui, resp: &Response, doc: &mut Document, row_h: f32) {
    if !resp.has_focus() && !resp.hovered() {
        return;
    }
    let delta = ui.input(|i| i.smooth_scroll_delta().y);
    if delta != 0.0 {
        let rows = -delta / row_h + doc.view.wheel_rem;
        let n = rows.trunc() as i64;
        doc.view.wheel_rem = rows - n as f32;
        if n != 0 {
            doc.view.top = step(&doc.buf, doc.view.top, n);
        }
    }
    let page = (resp.rect.height() / row_h).floor().max(4.0) as i64;
    let (arrows, pages, home, end) = ui.input(|i| {
        use egui::Key::{
            ArrowDown as Down, ArrowUp as Up, End as EndKey, Home as HomeKey, PageDown as Next,
            PageUp as Prev,
        };
        (
            i.key_pressed(Down) as i64 - i.key_pressed(Up) as i64,
            i.key_pressed(Next) as i64 - i.key_pressed(Prev) as i64,
            i.key_pressed(HomeKey),
            i.key_pressed(EndKey),
        )
    });
    if arrows != 0 {
        doc.view.top = step(&doc.buf, doc.view.top, arrows);
    }
    if pages != 0 {
        doc.view.top = step(&doc.buf, doc.view.top, pages * page);
    }
    if home {
        doc.view.top = 0;
    }
    if end {
        doc.view.top = step(&doc.buf, doc.buf.len(), -page);
    }
}

/// The start of the line `n` lines from the one at `off`. Going back reads a chunk at a time, so a jump
/// up a huge file costs a read rather than a pass over it.
fn step(buf: &TextBuf, off: u64, n: i64) -> u64 {
    if n >= 0 {
        let mut at = off;
        let mut lines = LineReader::at(buf, off);
        for _ in 0..=n {
            match lines.next() {
                Ok(Some((o, _))) => at = o,
                _ => break,
            }
        }
        at
    } else {
        // `line_start_at` answers with the line an offset stands in, so an offset already at a
        // line's start answers with itself: step back one unit first, or the pane never climbs.
        let unit = buf.codec.unit() as u64;
        let mut at = off;
        for _ in 0..(-n) {
            let next = line_start_at(buf, at.saturating_sub(unit)).unwrap_or(0);
            if next == at {
                break;
            }
            at = next;
        }
        at
    }
}

/// Where a pointer on the page stands in the file: the byte of the words it covers, which is the
/// place the source pane would have put the caret at in the same spot on screen. Nothing answers
/// where the pointer fell between the lines the pane laid out.
fn caret_at(hits: &[Hit], pos: egui::Pos2) -> Option<u64> {
    let hit = hits.iter().find(|h| h.rect.contains(pos))?;
    // The galley holds the line's words without its markup, so the character nearest the pointer is
    // walked back through the run it belongs to, and the run's bytes are what the file holds.
    let chars = hit.galley.cursor_from_pos(pos - hit.origin).index.0;
    let byte = caret_byte(hit.src, &hit.placed, chars).unwrap_or(0);
    Some(hit.start + byte as u64)
}

/// A click puts the caret on the word it landed on, which is the byte the source pane would have put it
/// at in the same place on screen.
fn press(doc: &mut Document, resp: &Response, hits: &[Hit]) {
    if !resp.clicked() {
        return;
    }
    let Some(at) = resp.hover_pos().and_then(|p| caret_at(hits, p)) else {
        return;
    };
    doc.set_caret(at, false);
}

/// What the pane says about itself when it has nothing to show, or has less than the whole file: that it
/// is still reading and how far the reading got, that the document has moved on since it was read, that
/// the file holds more blocks than are tracked, or that the reading stopped with an error.
#[allow(clippy::too_many_arguments)]
fn note(
    ui: &mut Ui,
    area: Rect,
    look: &Look,
    prop: &FontId,
    blocks: &Blocks,
    loading: bool,
    error: &Option<String>,
    frac: f32,
    stale: bool,
    at: At,
) {
    let middle = matches!(at, At::Middle);
    let (what, color) = match error {
        Some(e) => (e.clone(), Color32::RED),
        None if loading => (
            trf(
                "{p}% of the file read, {n} blocks so far",
                &[
                    ("p", &format!("{:.0}", frac * 100.0)),
                    ("n", &blocks.seams.len().to_string()),
                ],
            ),
            look.dim,
        ),
        None if middle => (tr("Nothing to render in this file.").to_string(), look.dim),
        None if blocks.capped => (
            trf(
                "Only the first {n} blocks are tracked; the rest of the file is shown as text.",
                &[("n", &markdown::BLOCKS_MAX.to_string())],
            ),
            look.dim,
        ),
        None if stale => (
            tr("Showing the document as it was before the last change.").to_string(),
            look.dim,
        ),
        None => return,
    };
    let (pos, align) = if middle {
        (pos2(area.left() + PAD, area.top() + PAD), Align2::LEFT_TOP)
    } else {
        (
            pos2(area.right() - PAD, area.bottom() - 6.0),
            Align2::RIGHT_BOTTOM,
        )
    };
    let font = if middle {
        prop.clone()
    } else {
        FontId::proportional(prop.size * 0.85)
    };
    ui.painter().text(pos, align, what, font, color);
}

/// The face a run is set in: its size from the line, its weight from whether it is strong or
/// emphasized. Code keeps the monospace face; everything else picks the bundled proportional weight,
/// so a bold or italic word is drawn by a face of that weight rather than a stroke laid over another.
fn weighted(size: f32, mono: bool, strong: bool, em: bool) -> FontId {
    if mono {
        return FontId::new(size, FontFamily::Monospace);
    }
    let family = match (strong, em) {
        (true, true) => crate::app::fonts::MD_STRONG_EM,
        (true, false) => crate::app::fonts::MD_STRONG,
        (false, true) => crate::app::fonts::MD_EM,
        (false, false) => crate::app::fonts::MD_TEXT,
    };
    FontId::new(size, FontFamily::Name(family.into()))
}

fn fmt(font_id: FontId, color: Color32) -> text::TextFormat {
    text::TextFormat {
        font_id,
        color,
        ..Default::default()
    }
}

/// What a block was read as, which is the record a frame leaves behind for the tests to read: a file that
/// comes out as `heading` and `code` was rendered as a document rather than painted as lines.
fn kind_name(k: Kind) -> &'static str {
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

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;
    use std::sync::Arc;
    use verilume::encoding::Codec;
    use verilume::file::{OpenMode, Source};
    use verilume::index;

    fn line(start: u64, text: &str, kind: Kind, head: bool) -> Line {
        Line {
            start,
            len: text.len() as u64,
            text: text.to_string(),
            kind,
            head,
            seam: 0,
        }
    }

    /// The wheel climbs as it descends: from a line's own start, one row up is the line before it,
    /// not the line it already stands on.
    #[test]
    fn a_step_up_from_a_lines_start_lands_on_the_line_before_it() {
        let mut f = tempfile::NamedTempFile::new().unwrap();
        f.write_all(b"one\ntwo\nthree\n").unwrap();
        f.flush().unwrap();
        let src = Arc::new(Source::open(f.path(), OpenMode::Auto).unwrap());
        let codec = Codec::utf8();
        let idx = index::build_blocking(&src, codec);
        let mut buf = TextBuf::new(src, idx, codec);
        buf.blocking = true;
        assert_eq!(step(&buf, 8, -1), 4, "one row up from three");
        assert_eq!(step(&buf, 4, -1), 0, "one row up from two");
        assert_eq!(step(&buf, 0, -1), 0, "the first line has nothing above it");
        assert_eq!(step(&buf, 8, -3), 0, "a climb past the top stops at it");
        assert_eq!(step(&buf, 0, 2), 8, "and the way down still walks lines");
    }

    /// The document's own framing — a fence's marks, a table's dashes, a setext underline — belongs
    /// to no block and paints nothing, while the words it frames still paint.
    #[test]
    fn the_framing_a_scan_left_out_of_its_blocks_paints_nothing() {
        let md = "Title\n=====\n\n```sh\nls -l\n```\n\n| a | b |\n| --- | ---: |\n| 1 | 2 |\n";
        let mut f = tempfile::NamedTempFile::new().unwrap();
        f.write_all(md.as_bytes()).unwrap();
        f.flush().unwrap();
        let src = Arc::new(Source::open(f.path(), OpenMode::Auto).unwrap());
        let codec = Codec::utf8();
        let idx = index::build_blocking(&src, codec);
        let mut buf = TextBuf::new(src, idx, codec);
        buf.blocking = true;
        let blocks = markdown::parse(md);
        let lines = gather(&buf, &blocks, 0);
        let texts: Vec<&str> = lines.iter().map(|l| l.text.as_str()).collect();
        assert!(texts.contains(&"ls -l"), "the code's own words still paint");
        assert!(texts.contains(&"Title"), "a setext heading still paints");
        assert!(texts.contains(&"| 1 | 2 |"), "the table's rows still paint");
        for t in &texts {
            assert!(!t.contains("```"), "a fence's marks painted: {t}");
            assert!(!t.contains("---"), "framing dashes painted: {t}");
            assert!(!t.contains("====="), "a setext underline painted: {t}");
        }
    }

    #[test]
    fn a_headings_words_are_the_ones_after_its_hashes() {
        let h = line(0, "## Title here", Kind::Heading(2), true);
        let s = h.shown();
        assert_eq!(s.body, "Title here");
        // A click on the title's first word means the byte that word is written at, hashes counted.
        assert_eq!(h.start + s.skip, 3);
        assert_eq!(s.mark, None);
        // Only the line a block began on loses its markup; the next line keeps what it wrote.
        let mid = line(14, "  ## not a heading", Kind::Heading(2), false);
        assert_eq!(mid.shown().body, "  ## not a heading");
        assert_eq!(mid.shown().skip, 0);
    }

    /// The rendering holds a line's words without its markup, so a character of it is not the same
    /// place in the file: each word's byte is walked out of the bytes it was written across.
    #[test]
    fn a_click_on_a_rendered_word_lands_on_the_byte_that_word_stands_at() {
        let line = "Some **bold** and *italic* and `code` plus a [link](https://example.com).";
        let placed = placement(&markdown::inline_runs(line));
        let at = |chars: usize| caret_byte(line, &placed, chars);
        assert_eq!(at(0), Some(0), "the line's first character");
        assert_eq!(at(5), line.find("bold"), "a word between a pair of stars");
        assert_eq!(at(14), line.find("italic"), "a word inside one star");
        assert_eq!(at(25), line.find("code"), "a word inside backticks");
        assert_eq!(at(37), line.find("link]"), "a link's own label");
        let stop = line.find("com).").unwrap() + 4;
        assert_eq!(
            at(41),
            Some(stop),
            "the stop the link's bracket left behind"
        );
        assert_eq!(at(42), Some(stop + 1), "a click past the last word");
        assert_eq!(at(99), Some(stop + 1), "and one further past it still");
    }

    /// What a run left out of its bytes is decided by the run rather than guessed at the words: a
    /// code span shows the backslash it wrote, an escape shows its mark without the backslash
    /// before it, a label shows its word without the stars around it, and a picture shows the words
    /// it was written with at the bytes they were marked across.
    #[test]
    fn a_run_leaves_out_only_the_markup_it_was_written_with() {
        let code = "`a\\b`";
        let placed = placement(&markdown::inline_runs(code));
        assert_eq!(
            caret_byte(code, &placed, 2),
            code.find('b'),
            "a code span keeps its own \\"
        );

        let esc = r"escaped \* star";
        let placed = placement(&markdown::inline_runs(esc));
        assert_eq!(
            caret_byte(esc, &placed, 8),
            esc.find("\\*").map(|n| n + 1),
            "the star shows where the backslash does not"
        );

        let label = "[**go**](/u)";
        let placed = placement(&markdown::inline_runs(label));
        assert_eq!(
            caret_byte(label, &placed, 0),
            label.find("go"),
            "a label's stars"
        );

        // A picture leaves its words at the bytes they were marked across, so a click on the first
        // of them means the byte it was written at, and the word it sits before stays after them.
        let pic = "a ![x.png](/i) b";
        let placed = placement(&markdown::inline_runs(pic));
        assert_eq!(
            caret_byte(pic, &placed, 2),
            pic.find("x.png"),
            "the words a picture was written with"
        );
        assert_eq!(
            caret_byte(pic, &placed, 8),
            pic.find('b'),
            "the word a picture sits before"
        );

        // Marks with no pair are the file's own text, so a click on them answers their byte.
        let bare = placement(&markdown::inline_runs("**"));
        assert_eq!(caret_byte("**", &bare, 0), Some(0));
        assert_eq!(caret_byte("**", &bare, 1), Some(1));
    }

    #[test]
    fn a_list_item_keeps_its_number_and_hangs_its_bullet_beside_the_words() {
        let one = line(0, "- one", Kind::Item(0, false), true);
        assert_eq!(one.shown().body, "one");
        assert_eq!(one.shown().mark.as_deref(), Some("\u{2022}"));
        assert_eq!(one.start + one.shown().skip, 2);

        let ten = line(0, "10. ten", Kind::Item(0, true), true);
        assert_eq!(ten.shown().body, "ten");
        assert_eq!(ten.shown().mark.as_deref(), Some("10"));
        assert_eq!(ten.start + ten.shown().skip, 4);

        let deep = line(0, "  - two", Kind::Item(1, false), true);
        assert_eq!(deep.shown().body, "two");

        let task = line(0, "- [x] done", Kind::Item(0, false), true);
        assert_eq!(task.shown().body, "done");
        assert_eq!(task.shown().mark.as_deref(), Some("\u{2611}"));
        // The box is not part of the words: a click on them means the byte they stand at.
        assert_eq!(task.start + task.shown().skip, 6);

        let todo = line(0, "1) open", Kind::Item(0, true), true);
        assert_eq!(todo.shown().body, "open");
        assert_eq!(todo.shown().mark.as_deref(), Some("1"));
    }

    #[test]
    fn a_quotations_mark_comes_off_and_a_fences_line_stays_as_written() {
        let q = line(0, ">  said", Kind::Quote, true);
        assert_eq!(q.shown().body, "said");
        assert_eq!(q.start + q.shown().skip, 3);

        let c = line(0, "    let x = 1;", Kind::Code, false);
        assert_eq!(c.shown().body, "    let x = 1;");
        assert_eq!(c.shown().skip, 0);

        // A line of a paragraph in the middle of the block is the file's own, leading spaces and all.
        let p = line(0, "  still the same paragraph", Kind::Para, false);
        assert_eq!(p.shown().body, "  still the same paragraph");
    }

    #[test]
    fn a_table_row_is_its_cells_at_the_bytes_they_stood_at() {
        // Each cell comes with the byte of the row it was written at, which is what a click in a
        // column answers with: the bars and the padding around the words are not part of them.
        assert_eq!(cells("| a | b |"), vec![(2, "a"), (6, "b")]);
        assert_eq!(cells("|  spaced  | x |"), vec![(3, "spaced"), (13, "x")]);
        // Most tables are typed without the outer bars and still have the same cells.
        assert_eq!(cells("a | b"), vec![(0, "a"), (4, "b")]);
        assert_eq!(cells(""), vec![(0, "")]);
        // Indentation and markup move the words about the row without taking them off their bytes.
        assert_eq!(cells("  | a |"), vec![(4, "a")]);
        assert_eq!(cells("| **bold** | x |"), vec![(2, "**bold**"), (13, "x")]);
    }

    /// A click in a table's column is answered by the words it covers, as a paragraph's is. The
    /// row is set at a real width, because the answer comes from the laid-out galley.
    #[test]
    fn a_click_in_a_tables_column_lands_on_the_words_it_covers() {
        let ctx = egui::Context::default();
        let mut frame = ctx.run_ui(egui::RawInput::default(), |_| {});
        frame.textures_delta.clear();
        let look = Look::new(&egui::Visuals::dark());
        let f = Face {
            font: FontId::proportional(14.0),
            color: look.fg,
            gap: 0.0,
            indent: 0.0,
            bold: false,
            italic: false,
            bg: None,
            round: epaint::CornerRadiusF32::ZERO,
        };
        crate::app::fonts::apply_font(&ctx, None).unwrap();
        // "| Name | 12 |": one row whose two columns' words stand at its bytes 2 and 9.
        let row = line(0, "| Name | 12 |", Kind::Row, true);
        ctx.run_ui(egui::RawInput::default(), |ui| {
            let mut hits = Vec::new();
            let mut links = Vec::new();
            let mut marks = Vec::new();
            paint_cells(
                ui,
                &row,
                &f,
                10.0,
                20.0,
                400.0,
                60.0,
                None,
                &look,
                &HashMap::new(),
                None,
                &mut hits,
                &mut links,
                &mut marks,
            );
            assert_eq!(
                hits.len(),
                2,
                "the row set no cells a pointer could land on"
            );
            for (i, want) in [2u64, 9].into_iter().enumerate() {
                let o = hits[i].origin;
                let on = pos2(o.x + 1.0, o.y + 1.0);
                assert_eq!(caret_at(&hits, on), Some(want), "column {i}");
            }
            // A row of one line claims no more than the line it set: below it there is nothing.
            let under = pos2(hits[0].rect.center().x, hits[0].rect.max.y + 6.0);
            assert_eq!(
                caret_at(&hits, under),
                None,
                "the row reached past its words"
            );
        })
        .textures_delta
        .clear();
    }

    #[test]
    fn a_tables_columns_are_measured_on_its_words_not_its_markup() {
        let defs = HashMap::new();
        assert_eq!(display("**bold**", &defs), "bold");
        assert_eq!(display("`x`", &defs), "x");
        assert_eq!(display("[label](https://x.example)", &defs), "label");
        assert_eq!(weight(&display("**bold**", &defs)), 4.0);
        // A square script's letters hold the width of two Latin ones, so a row of either lines up.
        assert_eq!(weight("日本語"), 6.0);
        assert_eq!(weight("ab"), 2.0);
        assert!(weight(&"x".repeat(MEASURE_MAX + 400)) <= MEASURE_MAX as f32);
    }

    #[test]
    fn an_inline_code_span_is_given_a_chip_over_its_words_alone() {
        let look = Look::new(&egui::Visuals::dark());
        let f = Face {
            font: FontId::proportional(14.0),
            color: look.fg,
            gap: 0.0,
            indent: 0.0,
            bold: false,
            italic: false,
            bg: None,
            round: epaint::CornerRadiusF32::ZERO,
        };
        let mut job = text::LayoutJob::default();
        let mut runs = Vec::new();
        let mut chips = Vec::new();
        append_spans(
            &mut job,
            "a `code` b",
            &HashMap::new(),
            &f,
            &look,
            true,
            &mut runs,
            &mut chips,
        );
        // "a " takes two characters and "code" four: the chip covers the code's words, not the prose.
        assert_eq!(chips, vec![(2, 6)], "the code span set no chip of its own");
        assert!(runs.is_empty(), "code is not a link");
    }

    #[test]
    fn a_block_kind_is_named_for_the_record_a_frame_leaves_behind() {
        assert_eq!(kind_name(Kind::Heading(2)), "heading");
        assert_eq!(kind_name(Kind::Item(0, true)), "item");
        assert_eq!(kind_name(Kind::Head), "head");
        assert_eq!(kind_name(Kind::Row), "row");
        assert_eq!(kind_name(Kind::Quote), "quote");
        assert_eq!(kind_name(Kind::Code), "code");
        assert_eq!(kind_name(Kind::Rule), "rule");
        assert_eq!(kind_name(Kind::Para), "para");
    }

    /// A line set as the pane sets it: the job its words are laid out from, with the characters
    /// each run was put across beside it.
    fn laid_out(body: &str, width: f32) -> (text::LayoutJob, Vec<(usize, usize, String)>) {
        let look = Look::new(&egui::Visuals::dark());
        let f = Face {
            font: FontId::proportional(14.0),
            color: look.fg,
            gap: 0.0,
            indent: 0.0,
            bold: false,
            italic: false,
            bg: None,
            round: epaint::CornerRadiusF32::ZERO,
        };
        let mut job = text::LayoutJob {
            wrap: text::TextWrapping::wrap_at_width(width),
            ..Default::default()
        };
        let mut runs = Vec::new();
        let mut chips = Vec::new();
        append_spans(
            &mut job,
            body,
            &HashMap::new(),
            &f,
            &look,
            true,
            &mut runs,
            &mut chips,
        );
        (job, runs)
    }

    /// A line set as the pane sets it, answered with the places its links were put. Kept out of the
    /// pane because the answer comes from a laid-out galley, which a frame has and a test of one
    /// piece of arithmetic does not need.
    fn set(body: &str, width: f32) -> Vec<(Rect, String)> {
        let ctx = egui::Context::default();
        crate::app::fonts::apply_font(&ctx, None).unwrap();
        // The fonts a line is measured with exist only after a frame has been run, so an empty one
        // is run first. It hands over the atlas of the fonts it made; nothing here draws it, so
        // its deltas are put away on purpose, as egui asks before one is dropped.
        let mut frame = ctx.run_ui(egui::RawInput::default(), |_| {});
        frame.textures_delta.clear();
        let (job, runs) = laid_out(body, width);
        let galley = ctx.fonts_mut(|fonts| fonts.layout_job(job));
        let mut out = Vec::new();
        for (from, to, url) in &runs {
            for rect in span_rects(&galley, pos2(10.0, 20.0), *from, *to) {
                out.push((rect, url.clone()));
            }
        }
        out
    }

    #[test]
    fn a_links_rectangle_covers_its_words_and_nothing_beside_them() {
        let links = set(
            "Read the [manual](https://verilume.example/doc) first.",
            400.0,
        );
        assert_eq!(links.len(), 1, "{links:?}");
        let (rect, url) = &links[0];
        assert_eq!(url, "https://verilume.example/doc");
        assert!(rect.width() > 10.0 && rect.height() > 5.0, "{rect:?}");
        // The words before it are not part of it, nor is the pane's own margin.
        assert!(rect.min.x > 10.0, "{rect:?}");
        assert_eq!(
            link_at(links.as_slice(), rect.center()).map(|(_, u)| u.as_str()),
            Some("https://verilume.example/doc")
        );
        assert!(link_at(&links, pos2(rect.min.x - 2.0, rect.center().y)).is_none());
        assert!(link_at(&links, pos2(rect.center().x, rect.min.y - 2.0)).is_none());
    }

    #[test]
    fn only_an_address_the_system_can_show_as_a_document_answers_a_click() {
        // A rendered file is words somebody wrote, not a program, so an address that would run
        // one is painted as a link and left to the caret when it is clicked.
        for bad in [
            "javascript:alert(1)",
            "data:text/html,x",
            "file:///etc/passwd",
            "#section-two",
            "../elsewhere/doc.html",
            "",
        ] {
            assert!(!openable(bad), "{bad} would reach the system");
        }
        for good in [
            "http://x.example",
            "https://x.example",
            "mailto:me@x.example",
            "HTTPS://X.EXAMPLE/A",
        ] {
            assert!(openable(good), "{good} is a document the system shows");
        }
        // The same refusal holds for the words as they were actually set, not only as a string.
        let links = set("A [trap](javascript:alert(1)) inside the words.", 400.0);
        assert_eq!(links.len(), 1, "{links:?}");
        assert!(link_at(&links, links[0].0.center()).is_none());
    }

    #[test]
    fn a_bare_email_address_is_clickable_where_it_stands_in_the_line() {
        let links = set("Write to ops@verilume.example today.", 400.0);
        assert_eq!(links.len(), 1, "{links:?}");
        let (rect, url) = &links[0];
        assert_eq!(url, "mailto:ops@verilume.example");
        assert_eq!(
            link_at(&links, rect.center()).map(|(_, u)| u.as_str()),
            Some("mailto:ops@verilume.example")
        );
        // The word before the address is not part of its rectangle.
        assert!(link_at(&links, pos2(rect.min.x - 2.0, rect.center().y)).is_none());
    }

    /// An address the file wrote without its scheme opens the page it names all the same, and the
    /// rectangle it is clickable across holds the address alone, not the word standing before it.
    #[test]
    fn a_bare_www_address_is_clickable_over_the_scheme_it_lacks() {
        let links = set("Get it from www.verilume.example/dl today.", 400.0);
        assert_eq!(links.len(), 1, "{links:?}");
        let (rect, url) = &links[0];
        assert_eq!(url, "https://www.verilume.example/dl");
        assert!(openable(url), "{url} is a page the system shows");
        assert_eq!(
            link_at(&links, rect.center()).map(|(_, u)| u.as_str()),
            Some(url.as_str())
        );
        assert!(link_at(&links, pos2(rect.min.x - 2.0, rect.center().y)).is_none());
    }

    /// What the pane is asked to strike is the only part of the line that carries a stroke, so a
    /// reader sees which words the file wrote off without the marks themselves coming back.
    #[test]
    fn a_struck_run_carries_the_line_and_the_rest_of_the_line_does_not() {
        let (job, _) = laid_out("the ~~old width~~ and the ~single~ new", 400.0);
        let stroke = |s: &text::LayoutSection| s.format.strikethrough.width > 0.0;
        let words = |s: &text::LayoutSection| &job.text[s.byte_range.start.0..s.byte_range.end.0];
        let struck: Vec<&str> = job
            .sections
            .iter()
            .filter(|s| stroke(s))
            .map(words)
            .collect();
        assert_eq!(struck, ["old width"], "{job:?}");
        let shown: String = job.sections.iter().flat_map(|s| words(s).chars()).collect();
        assert_eq!(shown, "the old width and the ~single~ new");
    }

    #[test]
    fn a_link_broken_over_two_lines_is_clickable_on_both_and_not_in_the_blank_end() {
        let links = set(
            "lead in [a long label that will not fit a narrow pane](https://x.example/a) tail",
            120.0,
        );
        assert!(links.len() > 1, "its words never wrapped: {links:?}");
        for (rect, url) in &links {
            assert_eq!(url, "https://x.example/a");
            assert_eq!(
                link_at(&links, rect.center()).map(|(_, u)| u.as_str()),
                Some("https://x.example/a"),
                "{rect:?} is not clickable where it was set"
            );
        }
        // The empty end of a line belongs to the line, not to the link that stopped there.
        let first = links[0].0;
        assert!(
            link_at(&links, pos2(first.max.x + 40.0, first.center().y)).is_none(),
            "{links:?}"
        );
    }

    /// A find leaves its match chosen, and the page tints those bytes among the words they stand
    /// for. What the markup wrote takes no mark, since none of it stands on the page.
    #[test]
    fn a_selection_marks_the_words_it_covers_and_leaves_their_markup_alone() {
        let line = "Some **bold** word";
        let placed = placement(&markdown::inline_runs(line));
        let spans = |from: u64, to: u64| {
            let sel = Sel { from, to };
            placed
                .iter()
                .filter_map(|p| shown_span(line, p, 0, &sel))
                .collect::<Vec<_>>()
        };
        // The line's every word, character for character, with the stars between them passed over.
        assert_eq!(spans(0, 18), vec![(0, 5), (5, 9), (9, 14)]);
        // Stars the reader cannot see are nothing to mark: a find of markup alone lights no word.
        assert_eq!(spans(5, 7), Vec::<(usize, usize)>::new(), "only the stars");
        // A match reaching into the markup from a word is answered by the part of each that shows.
        assert_eq!(
            spans(4, 8),
            vec![(4, 5), (5, 6)],
            "the tail of one, the head of the next"
        );
        // Past the line's bytes, and before them, the page has nothing of its own to tint.
        assert_eq!(spans(20, 30), Vec::<(usize, usize)>::new());
        assert_eq!(
            spans(0, 0),
            Vec::<(usize, usize)>::new(),
            "a caret is no choice"
        );

        // An escape shows its mark and hides its backslash, which is a byte a selection may cover
        // while showing nothing of it on the page.
        let esc = r"esc \* x";
        let placed = placement(&markdown::inline_runs(esc));
        let sel = Sel { from: 4, to: 5 };
        let only = placed
            .iter()
            .filter_map(|p| shown_span(esc, p, 0, &sel))
            .collect::<Vec<_>>();
        assert_eq!(
            only,
            Vec::<(usize, usize)>::new(),
            "a find of one backslash"
        );
        let sel = Sel { from: 4, to: 6 };
        let star = placed
            .iter()
            .filter_map(|p| shown_span(esc, p, 0, &sel))
            .collect::<Vec<_>>();
        assert_eq!(star, vec![(4, 5)], "the star the backslash hid");
    }

    /// The marks are set behind the words they cover, at the place the line was laid out, so a
    /// selection a find left lit is on the page rather than somewhere the page does not show.
    #[test]
    fn a_selection_is_tinted_behind_the_words_a_line_was_laid_out_at() {
        let ctx = egui::Context::default();
        let mut frame = ctx.run_ui(egui::RawInput::default(), |_| {});
        frame.textures_delta.clear();
        let look = Look::new(&egui::Visuals::dark());
        let f = Face {
            font: FontId::proportional(14.0),
            color: look.fg,
            gap: 0.0,
            indent: 0.0,
            bold: false,
            italic: false,
            bg: None,
            round: epaint::CornerRadiusF32::ZERO,
        };
        crate::app::fonts::apply_font(&ctx, None).unwrap();
        let para = line(0, "Some **bold** word", Kind::Para, true);
        let sel = Sel { from: 7, to: 11 };
        ctx.run_ui(egui::RawInput::default(), |ui| {
            let mut hits = Vec::new();
            let mut links = Vec::new();
            let mut none = Vec::new();
            paint_words(
                ui,
                &para,
                &f,
                10.0,
                20.0,
                400.0,
                &[],
                &look,
                &HashMap::new(),
                None,
                &mut hits,
                &mut links,
                &mut none,
            );
            assert!(
                none.is_empty(),
                "words with nothing chosen came tinted: {none:?}"
            );
            let on = hits[0].rect;
            let mut marks = Vec::new();
            paint_words(
                ui,
                &para,
                &f,
                10.0,
                20.0,
                400.0,
                &[],
                &look,
                &HashMap::new(),
                Some(&sel),
                &mut hits,
                &mut links,
                &mut marks,
            );
            assert_eq!(marks.len(), 1, "the chosen word set no mark: {marks:?}");
            let (rect, from, to) = marks[0];
            assert_eq!(
                (from, to),
                (7, 11),
                "the mark is not on the bytes a find chose"
            );
            assert!(
                on.contains(rect.min) && on.contains(rect.max),
                "the mark left the line it was set on: {rect:?} in {on:?}"
            );
            // The tint stands where the word does: its first character answers with the byte it was
            // written at, the markup around it having taken no room on the page.
            let head = pos2(rect.min.x + 1.0, rect.center().y);
            assert_eq!(
                caret_at(&hits, head),
                Some(7),
                "the tint stands off the word it was meant for"
            );
        })
        .textures_delta
        .clear();
    }
}
