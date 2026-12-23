//! Hex view: 16 bytes per row, trivially virtualized by row index, and edited a byte at a time.
//!
//! The selection is the bytes from `view.anchor` to `view.caret`, both included; Ctrl+C copies
//! them as hex pairs, and the keys write them back — two digits for a byte in the columns, the
//! character itself in the letters — each byte standing as its own undo step. Nothing lengthens the
//! file: a key changes the byte under the caret and no other, which is what makes it safe to hold a
//! window open on a file of any size and still mean one byte when a slip of a finger says more.
//!
//! In a byte comparison (File → Compare binary files…) the other file is beside the document,
//! scrolling with it, and the bytes that differ at the same offset are marked on both sides. The
//! keys are idle there, because the window is a read of two files rather than the keeping of one.

use std::fmt::Write as _;
use std::ops::Range;

use egui::{
    pos2, Align2, Color32, CursorIcon, Event, EventFilter, FontId, Key, Pos2, Rect, Sense, Ui,
};

use verilume::file::Source;

use crate::app::document::Document;
use crate::app::i18n::{tr, trf};
use crate::app::theme::{role, Tone};

const PER_ROW: u64 = 16;
const SCROLLBAR: f32 = 14.0;
/// Most bytes copied at once (three characters each as hex).
pub const COPY_MAX: u64 = 1024 * 1024;

/// The selected bytes, `lo..=hi`.
pub fn selected(doc: &Document) -> (u64, u64) {
    let (a, c) = (doc.view.anchor, doc.view.caret);
    (a.min(c), a.max(c))
}

/// `bytes` as hex pairs, 16 to a line, as `xxd -p` and hex editors paste them.
pub fn hex_lines(bytes: &[u8]) -> String {
    let mut s = String::with_capacity(bytes.len() * 3);
    for (i, b) in bytes.iter().enumerate() {
        if i > 0 {
            s.push(if i % PER_ROW as usize == 0 { '\n' } else { ' ' });
        }
        let _ = write!(s, "{b:02X}");
    }
    s
}

/// The selection as hex, or why it cannot be copied.
pub fn selection_hex(doc: &Document) -> Result<String, String> {
    let len = doc.buf.len();
    if len == 0 {
        return Ok(String::new());
    }
    let (lo, hi) = selected(doc);
    let hi = hi.min(len - 1);
    if hi - lo + 1 > COPY_MAX {
        return Err(tr("Select 1 MB or less to copy from the hex view.").into());
    }
    let bytes = doc
        .buf
        .read(lo..hi + 1)
        .ok_or_else(|| tr("The bytes are still loading; try again in a moment.").to_string())?;
    Ok(hex_lines(&bytes))
}

/// The other file of a byte comparison, shown beside the document.
pub struct Against<'a> {
    pub other: &'a Source,
    /// The differences, in order: marks on the scrollbar.
    pub ranges: &'a [Range<u64>],
    /// Over the two panes: the document's name and the other file's.
    pub names: [&'a str; 2],
}

/// Where a pane's columns are.
#[derive(Clone, Copy)]
struct Cols {
    left: f32,
    hex_x: f32,
    ascii_x: f32,
    /// The text column fits: two panes side by side may leave room only for the hex.
    ascii: bool,
}

/// Shows the view, with the other file of a byte comparison beside the document; returns a
/// notice for the status bar (a copy that was too big).
pub fn show(
    ui: &mut Ui,
    doc: &mut Document,
    font_size: f32,
    take_focus: bool,
    against: Option<Against>,
) -> Option<String> {
    let font = FontId::monospace(font_size / ui.ctx().zoom_factor());
    let (cw, rh) = ui
        .ctx()
        .fonts_mut(|f| (f.glyph_width(&font, 'M'), f.row_height(&font)));
    let full = ui.available_rect_before_wrap();
    let id = ui.id().with(("hexview", doc.id));
    let resp = ui.interact(full, id, Sense::click_and_drag());
    if take_focus && (resp.clicked() || ui.memory(|m| m.focused().is_none())) {
        resp.request_focus();
    }
    ui.memory_mut(|m| {
        m.set_focus_lock_filter(
            id,
            EventFilter {
                tab: true,
                horizontal_arrows: true,
                vertical_arrows: true,
                escape: false,
            },
        )
    });
    if resp.hovered() {
        ui.ctx().set_cursor_icon(CursorIcon::Text);
    }
    let len = doc.buf.len();
    let other_len = against.as_ref().map_or(0, |a| a.other.len());
    // Scrolling reaches the end of the longer file.
    let len_all = len.max(other_len);
    let total_rows = len_all.div_ceil(PER_ROW).max(1);
    let body = Rect::from_min_max(full.min, pos2(full.right() - SCROLLBAR, full.bottom()));
    let bar = Rect::from_min_max(pos2(body.right(), full.top()), full.max);
    // The panes: the document, and in a comparison the other file to its right, each under a
    // line with its name.
    let mid = body.center().x.round();
    let panes = match &against {
        None => vec![body],
        Some(_) => vec![
            Rect::from_min_max(body.min, pos2(mid - 2.0, body.bottom())),
            Rect::from_min_max(pos2(mid + 2.0, body.top()), body.max),
        ],
    };
    let head = if against.is_some() { rh + 4.0 } else { 0.0 };
    let text = Rect::from_min_max(pos2(body.left(), body.top() + head), body.max);
    let n = ((text.height() / rh).floor() as u64).max(1);
    let off_digits = if len_all > 0xFF_FFFF_FFFF { 16 } else { 10 };
    let cols: Vec<Cols> = panes
        .iter()
        .map(|p| {
            let hex_x = p.left() + 6.0 + (off_digits as f32 + 2.0) * cw;
            let ascii_x = hex_x + (PER_ROW as f32 * 3.0 + 2.0) * cw;
            Cols {
                left: p.left(),
                hex_x,
                ascii_x,
                ascii: against.is_none() || ascii_x + PER_ROW as f32 * cw <= p.right(),
            }
        })
        .collect();
    let last = len.saturating_sub(1);
    // A comparison is the one place the view shows bytes it will not write, and the menus and the
    // keys both have to say so.
    let comparing = against.is_some();
    // The byte under a point of the view, in either pane, and whether the point is over the letters
    // rather than the digits, which is what the keys mean from there on.
    let hit = |p: Pos2, top: u64| -> (u64, bool) {
        let c = cols
            .iter()
            .rev()
            .find(|c| p.x >= c.left)
            .copied()
            .unwrap_or(cols[0]);
        let row = top as i64 + ((p.y - text.top()) / rh).floor() as i64;
        let letters = c.ascii && p.x >= c.ascii_x;
        let col = if letters {
            ((p.x - c.ascii_x) / cw) as u64
        } else {
            ((p.x - c.hex_x) / (3.0 * cw)).max(0.0) as u64
        };
        (
            (row.max(0) as u64 * PER_ROW + col.min(PER_ROW - 1)).min(last),
            letters,
        )
    };

    // Input.
    let mut caret = doc.view.caret.min(last);
    let mut anchor = doc.view.anchor.min(last);
    let mut moved = false;
    let mut copy = false;
    let mut notice = None;
    if resp.hovered() {
        let d = ui.input(|i| i.smooth_scroll_delta()).y;
        if d != 0.0 {
            let rows = (-d / rh).round() as i64;
            doc.view.hex_top = (doc.view.hex_top as i64 + rows)
                .clamp(0, total_rows.saturating_sub(1) as i64)
                as u64;
        }
    }
    if resp.has_focus() {
        let mods = ui.input(|i| i.modifiers);
        for ev in ui.input(|i| i.events.clone()) {
            match ev {
                Event::Copy => copy = true,
                Event::Key {
                    key: Key::A,
                    pressed: true,
                    modifiers,
                    ..
                } if modifiers.command => {
                    anchor = 0;
                    caret = last;
                    moved = true;
                }
                // Undo and redo are keys the view carries itself rather than a command, the same way
                // the text view and the table view do, so nothing here would reach them otherwise.
                // Alt stays out of it, because that combination is a command of its own. A half
                // written byte cannot survive the step back: it is one byte that was written.
                Event::Key {
                    key,
                    pressed: true,
                    modifiers,
                    ..
                } if modifiers.command && !modifiers.alt && matches!(key, Key::Z | Key::Y) => {
                    if matches!(key, Key::Y) || modifiers.shift {
                        doc.redo();
                    } else {
                        doc.undo();
                    }
                    doc.view.hex_pending = None;
                    caret = doc.view.caret;
                    anchor = doc.view.anchor;
                    moved = true;
                }
                Event::Key {
                    key,
                    pressed: true,
                    modifiers,
                    ..
                } => {
                    let col = (caret % PER_ROW) as i64;
                    let delta: i64 = match key {
                        Key::ArrowLeft => -1,
                        Key::ArrowRight => 1,
                        Key::ArrowUp => -(PER_ROW as i64),
                        Key::ArrowDown => PER_ROW as i64,
                        Key::PageUp => -((n * PER_ROW) as i64),
                        Key::PageDown => (n * PER_ROW) as i64,
                        Key::Home if modifiers.command => i64::MIN / 2,
                        Key::End if modifiers.command => i64::MAX / 2,
                        Key::Home => -col,
                        Key::End => PER_ROW as i64 - 1 - col,
                        _ => 0,
                    };
                    if delta != 0 {
                        caret = (caret as i64).saturating_add(delta).clamp(0, last as i64) as u64;
                        if !modifiers.shift {
                            anchor = caret;
                        }
                        moved = true;
                    }
                }
                // The keys write bytes. Which byte, and what the character means, is the column the
                // caret was last put in: the digits take a byte two keys at a time, the letters take
                // it one character at a time.
                Event::Text(t) if !t.chars().all(|c| c.is_control()) => {
                    // A key held with a modifier is one of the shortcuts, not a value to write.
                    if mods.command || mods.ctrl || mods.alt {
                        continue;
                    }
                    let ch = match t.chars().next() {
                        Some(c) => c,
                        None => continue,
                    };
                    if let Some(s) = refused(doc, comparing) {
                        notice = Some(s.into());
                        continue;
                    }
                    // Plus and minus are the arithmetic a patch most wants: the count that was one
                    // short, the length that grew by one. They work in either column, they change the
                    // byte under the caret and leave the caret there, so a held key walks the value
                    // rather than the file. A digit waiting for its pair is kept, not thrown away for
                    // a bump the person may not finish.
                    if matches!(ch, '+' | '-') {
                        if doc.view.hex_pending.is_some() {
                            notice = Some(
                                tr("The digit typed is still waiting for the other half of its byte.")
                                    .to_string(),
                            );
                            continue;
                        }
                        bump_byte(doc, caret, if ch == '+' { 1 } else { -1 });
                        continue;
                    }
                    if doc.view.hex_ascii {
                        if ch as u32 > 0xFF {
                            notice = Some(tr(
                                "The letters write one byte, and that character needs more than one.",
                            )
                            .to_string());
                            continue;
                        }
                        if doc.write_hex(caret..caret + 1, &[ch as u8]) {
                            caret = caret.saturating_add(1).min(last);
                            anchor = caret;
                        }
                    } else {
                        let nib = match ch.to_digit(16) {
                            Some(v) => v as u8,
                            None => {
                                notice = Some(tr(
                                    "The digits want 0 to 9 and A to F: two of them make a byte.",
                                    )
                                    .to_string());
                                continue;
                            }
                        };
                        // A byte is two digits, so the first one waits on its own, shown with the
                        // other half missing, and nothing reaches the file until the pair is whole.
                        match doc.view.hex_pending.take() {
                            None => doc.view.hex_pending = Some((caret, nib << 4)),
                            Some((at, hi)) => {
                                if doc.write_hex(at..at + 1, &[hi | nib]) {
                                    caret = at.saturating_add(1).min(last);
                                    anchor = caret;
                                }
                            }
                        }
                    }
                }
                Event::Paste(s) => {
                    if let Some(msg) = refused(doc, comparing) {
                        notice = Some(msg.into());
                        continue;
                    }
                    doc.view.hex_pending = None;
                    let bytes = if doc.view.hex_ascii {
                        s.as_bytes().to_vec()
                    } else {
                        match hex_digits(&s) {
                            Some(v) => v,
                            None => {
                                notice = Some(tr(
                                    "Paste the bytes as hex digits, the way copying from here writes them.",
                                    )
                                    .to_string());
                                continue;
                            }
                        }
                    };
                    // Overwrite as far as the file reaches and no further: what does not fit is
                    // said so rather than quietly dropped.
                    let room = len.saturating_sub(caret) as usize;
                    let n = bytes.len().min(room);
                    if n == 0 {
                        notice = Some(
                            tr("The caret is at the end of the file, so nothing fits.").into(),
                        );
                        continue;
                    }
                    if doc.write_hex(caret..caret + n as u64, &bytes[..n]) {
                        caret = (caret + n as u64 - 1).min(last);
                        anchor = caret;
                    }
                    if n < bytes.len() {
                        notice = Some(tr(
                            "The file ends there, so the rest of what was pasted was not written.",
                            )
                            .to_string());
                    }
                }
                _ => {}
            }
        }
    }
    if len > 0 {
        let shift = ui.input(|i| i.modifiers.shift);
        if resp.drag_started() && !shift {
            if let Some(o) = ui.input(|i| i.pointer.press_origin()) {
                anchor = hit(o, doc.view.hex_top).0;
            }
        }
        if resp.clicked() || resp.dragged() {
            if let Some(p) = resp.interact_pointer_pos() {
                // Dragging past the top or bottom edge scrolls.
                if resp.dragged() && (p.y < text.top() || p.y > text.bottom()) {
                    let step = if p.y < text.top() { -1 } else { 1 };
                    doc.view.hex_top = (doc.view.hex_top as i64 + step)
                        .clamp(0, total_rows.saturating_sub(1) as i64)
                        as u64;
                    ui.ctx().request_repaint();
                }
                let y = p.y.clamp(text.top(), text.bottom() - 1.0);
                let (at, letters) = hit(pos2(p.x, y), doc.view.hex_top);
                caret = at;
                // The column the pointer went into is the column the keys mean from then on:
                // whoever clicks a letter expects the next keys to be letters.
                doc.view.hex_ascii = letters;
                if resp.clicked() && !shift {
                    anchor = caret;
                }
            }
        }
    }
    // A digit waiting for its other half belongs to the byte it was typed on, so a caret that has
    // gone elsewhere — a key, a click, a drag — drops it rather than writing a byte nowhere typed.
    // Waiting on the byte rather than on the frame is what keeps a digit typed in the same frame as
    // a repeated arrow key, which is how a held key arrives.
    if doc.view.hex_pending.is_some_and(|(at, _)| at != caret) {
        doc.view.hex_pending = None;
    }
    let mut copy_offset = false;
    super::context_menu::show(&resp, false, |ui| {
        if ui.button(tr("Copy as hex")).clicked() {
            copy = true;
            ui.close();
        }
        if ui.button(tr("Copy the offset")).clicked() {
            copy_offset = true;
            ui.close();
        }
        if ui.button(tr("Select all")).clicked() {
            anchor = 0;
            caret = last;
            doc.view.hex_pending = None;
            ui.close();
        }
        // The byte operations, offered only where the keys write, so that the menu never asks for
        // what the file refuses. A bump is the arithmetic a patch most wants — the count that was one
        // short, the length that grew — and a fill is the run of padding or the block to clear. The
        // fill says which byte it puts down, because the byte a person fills with is the one they
        // would have typed.
        if doc.hex_editable() && !comparing {
            for (label, delta) in [
                (tr("Add one to the byte"), 1i16),
                (tr("Take one off the byte"), -1),
            ] {
                if ui.button(label).clicked() {
                    if doc.view.hex_pending.is_some() {
                        notice = Some(
                            tr("The digit typed is still waiting for the other half of its byte.")
                                .to_string(),
                        );
                    } else {
                        bump_byte(doc, caret, delta);
                    }
                    ui.close();
                }
            }
            let value = doc.buf.read(caret..caret + 1).map(|b| b[0]);
            let byte = value.map(|v| format!("{v:02X}")).unwrap_or_default();
            let label = trf("Fill the selection with {byte}", &[("byte", &byte)]);
            let (lo, hi) = (anchor.min(caret), anchor.max(caret));
            if ui.add_enabled(hi > lo, egui::Button::new(label)).clicked() {
                match fill_of(value, hi - lo + 1) {
                    Ok((bytes, width)) => {
                        if doc.write_hex(lo..hi + 1, &bytes) {
                            doc.view.hex_pending = None;
                            caret = hi;
                            anchor = lo;
                            notice = Some(trf(
                                "Filled {count} bytes with {byte}",
                                &[
                                    ("count", &crate::app::filter_panel::fmt_count(width)),
                                    ("byte", &byte),
                                ],
                            ));
                        }
                    }
                    Err(why) => notice = Some(tr(why).to_string()),
                }
                ui.close();
            }
        }
    });
    if moved || doc.view.scroll_to_caret || doc.view.center_caret {
        let crow = caret / PER_ROW;
        if doc.view.center_caret {
            doc.view.hex_top = crow.saturating_sub(n / 2);
        } else if crow < doc.view.hex_top {
            doc.view.hex_top = crow;
        } else if crow >= doc.view.hex_top + n {
            doc.view.hex_top = crow + 1 - n;
        }
        doc.view.scroll_to_caret = false;
        doc.view.center_caret = false;
    }
    doc.view.caret = caret;
    doc.view.anchor = anchor;
    if copy && len > 0 {
        match selection_hex(doc) {
            Ok(s) => ui.ctx().copy_text(s),
            Err(e) => notice = Some(e),
        }
    }
    if copy_offset {
        ui.ctx().copy_text(format!("0x{caret:X}"));
    }

    // Paint.
    let painter = ui.painter_at(full);
    let v = ui.visuals().clone();
    painter.rect_filled(full, 0.0, v.extreme_bg_color);
    let start = doc.view.hex_top * PER_ROW;
    let end = start + n * PER_ROW;
    let mine = doc.buf.read(start..end.min(len));
    let theirs = match &against {
        Some(a) => a
            .other
            .get(start.min(other_len)..end.min(other_len), false)
            .map(Some),
        None => Some(None),
    };
    let (Some(bytes), Some(theirs)) = (mine, theirs) else {
        painter.text(
            text.center(),
            Align2::CENTER_CENTER,
            tr("Loading…"),
            FontId::proportional(16.0),
            v.weak_text_color(),
        );
        ui.ctx()
            .request_repaint_after(std::time::Duration::from_millis(30));
        return notice;
    };
    let rows = Rows {
        font: &font,
        cw,
        rh,
        top: text.top(),
        start,
        off_digits,
        sel: (anchor.min(caret), anchor.max(caret), caret),
        pending: doc.view.hex_pending,
    };
    let dark = v.dark_mode;
    let changed = [
        role(
            Color32::from_rgba_unmultiplied(230, 70, 70, if dark { 60 } else { 70 }),
            Tone::Bad,
            dark,
        ),
        role(
            Color32::from_rgba_unmultiplied(70, 190, 90, if dark { 60 } else { 75 }),
            Tone::Ok,
            dark,
        ),
    ];
    match &against {
        None => rows.paint(&painter, &v, cols[0], &bytes, None, changed[0]),
        Some(a) => {
            let theirs = theirs.as_deref().unwrap_or(&[]);
            for (i, pane) in panes.iter().enumerate() {
                let p = ui.painter_at(*pane);
                let (b, other) = if i == 0 {
                    (&bytes[..], theirs)
                } else {
                    (theirs, &bytes[..])
                };
                rows.paint(&p, &v, cols[i], b, Some(other), changed[i]);
                let size = verilume::jobs::human_bytes(if i == 0 { len } else { other_len });
                p.text(
                    pos2(pane.left() + 6.0, pane.top() + 2.0),
                    Align2::LEFT_TOP,
                    format!("{}  {}  ({size})", ["A", "B"][i], a.names[i]),
                    font.clone(),
                    v.strong_text_color(),
                );
            }
            let line = v.widgets.noninteractive.bg_stroke;
            painter.hline(body.x_range(), body.top() + head - 2.0, line);
            painter.vline(mid, body.y_range(), line);
        }
    }

    // Scrollbar, with a mark where each difference of a comparison is.
    painter.rect_filled(bar, 0.0, v.faint_bg_color);
    let track = bar.height();
    if let Some(a) = against.as_ref().filter(|a| !a.ranges.is_empty()) {
        let mark = role(
            if dark {
                Color32::from_rgb(220, 90, 90)
            } else {
                Color32::from_rgb(200, 50, 50)
            },
            Tone::Bad,
            dark,
        );
        let h = track.max(1.0) as u64;
        let per = len_all.max(1) as f64 / h as f64;
        for y in 0..h {
            let (lo, hi) = (
                (y as f64 * per) as u64,
                ((y + 1) as f64 * per).ceil() as u64,
            );
            let i = a.ranges.partition_point(|r| r.end <= lo);
            if a.ranges.get(i).is_some_and(|r| r.start < hi.max(lo + 1)) {
                let top = bar.top() + y as f32;
                painter.rect_filled(
                    Rect::from_min_max(
                        pos2(bar.left() + 2.0, top),
                        pos2(bar.right() - 2.0, top + 2.0),
                    ),
                    0.0,
                    mark,
                );
            }
        }
    }
    let thumb_h = (track * (n as f32 / total_rows as f32)).clamp(24.0_f32.min(track), track);
    let frac = doc.view.hex_top as f64 / total_rows.max(1) as f64;
    let ty = bar.top() + (track - thumb_h) * frac as f32;
    let r = ui.interact(bar, id.with("bar"), Sense::click_and_drag());
    painter.rect_filled(
        Rect::from_min_max(
            pos2(bar.left() + 2.0, ty),
            pos2(bar.right() - 2.0, ty + thumb_h),
        ),
        4.0,
        if r.hovered() {
            v.widgets.hovered.bg_fill
        } else {
            v.widgets.inactive.bg_fill
        },
    );
    let at = r.interact_pointer_pos().map(|p| p.y);
    let to =
        super::scrollbar::thumb_drag(ui, &r, at, (bar.top(), track), (ty, thumb_h), frac, None);
    if let Some(f) = to {
        doc.view.hex_top = (f * total_rows.saturating_sub(1) as f64) as u64;
    }
    notice
}

/// The byte one step along from `cur`, in the direction `delta`, wrapped at the ends the way a byte
/// wraps in hardware: a counter full of FF taking one more is 00, not FF forever.
fn bumped(cur: u8, delta: i16) -> u8 {
    (cur as i16 + delta).rem_euclid(256) as u8
}

/// Writes the byte at `at` one step along and leaves the caret on it, which is what lets a held key
/// walk a value instead of walking the file. False when the write is refused or the offset is past
/// the end, so the caller says nothing about a byte it did not change.
fn bump_byte(doc: &mut Document, at: u64, delta: i16) -> bool {
    let cur = match doc.buf.read(at..at + 1) {
        Some(b) => b[0],
        None => return false,
    };
    if doc.write_hex(at..at + 1, &[bumped(cur, delta)]) {
        doc.view.caret = at;
        doc.view.anchor = at;
        return true;
    }
    false
}

/// The bytes a fill of `width` bytes with `value` writes, or the reason it is refused. The width is
/// held to what a copy of hex is held to, because the undo of a fill keeps every byte it covered and
/// a fill of a whole huge file would ask for the file's size in memory before it wrote one of them.
fn fill_of(value: Option<u8>, width: u64) -> Result<(Vec<u8>, u64), &'static str> {
    let Some(v) = value else {
        return Err("The file is still loading, or is being saved; try again in a moment.");
    };
    if width > COPY_MAX {
        return Err("The fill writes at most 1 MB, so select a run of bytes within that.");
    }
    Ok((vec![v; width as usize], width))
}

/// Why the keys cannot write, if they cannot: a comparison is a read of two files set beside each
/// other, and a file the folder will not hand back is not ours to change. `None` says the byte goes
/// in, which is the answer the keys want.
fn refused(doc: &Document, comparing: bool) -> Option<&'static str> {
    if doc.hex_editable() && !comparing {
        return None;
    }
    Some(if comparing {
        tr("A comparison only reads the two files. Open one of them to change it.")
    } else if doc.read_only {
        tr("This file is read-only, so its bytes cannot be written.")
    } else {
        tr("The file is still loading, or is being saved; try again in a moment.")
    })
}

/// The bytes a run of hex text stands for, read back from the shape [`selection_hex`] gives it:
/// pairs of digits with the spaces and line ends between them, and a `0x` in front of a pair for
/// text that came from somewhere else. A token that is not hex is refused rather than guessed at,
/// because the bytes to write are the ones a person can check, not the ones a parser made of them.
fn hex_digits(s: &str) -> Option<Vec<u8>> {
    let mut digits = String::new();
    for tok in s.split_whitespace() {
        let t = tok
            .strip_prefix("0x")
            .or_else(|| tok.strip_prefix("0X"))
            .unwrap_or(tok);
        if t.is_empty() || !t.bytes().all(|b| b.is_ascii_hexdigit()) {
            return None;
        }
        digits.push_str(t);
    }
    if digits.is_empty() {
        return None;
    }
    let nib = |b: u8| (b as char).to_digit(16).unwrap_or(0) as u8;
    let d = digits.into_bytes();
    let mut out = Vec::with_capacity(d.len() / 2);
    // A digit left over at the end is half a byte, and half a byte is nothing to write.
    for pair in d.chunks(2) {
        if pair.len() < 2 {
            break;
        }
        out.push(nib(pair[0]) << 4 | nib(pair[1]));
    }
    Some(out)
}

/// What every pane's rows share.
struct Rows<'a> {
    font: &'a FontId,
    cw: f32,
    rh: f32,
    /// Where the first row is drawn, and its offset.
    top: f32,
    start: u64,
    off_digits: usize,
    /// The selection, `lo..=hi`, and the caret.
    sel: (u64, u64, u64),
    /// The digit waiting for its other half: the byte it belongs to and its high half.
    pending: Option<(u64, u8)>,
}

impl Rows<'_> {
    /// Paints `bytes`, the pane's file from `start` on. With `other`, the other file's bytes at
    /// the same offsets, the bytes that differ from them (or that it does not have) get the
    /// `changed` colour.
    fn paint(
        &self,
        painter: &egui::Painter,
        v: &egui::Visuals,
        c: Cols,
        bytes: &[u8],
        other: Option<&[u8]>,
        changed: Color32,
    ) {
        let (cw, rh) = (self.cw, self.rh);
        let (lo, hi, caret) = self.sel;
        let ranged = lo != hi;
        let sel_bg = v.selection.bg_fill;
        let caret_stroke = egui::Stroke::new(1.5, v.text_color());
        for (i, chunk) in bytes.chunks(PER_ROW as usize).enumerate() {
            let y = self.top + i as f32 * rh;
            let row_off = self.start + i as u64 * PER_ROW;
            painter.text(
                pos2(c.left + 6.0, y),
                Align2::LEFT_TOP,
                format!("{row_off:0w$X}", w = self.off_digits),
                self.font.clone(),
                v.weak_text_color(),
            );
            let mut hex = String::with_capacity(PER_ROW as usize * 3);
            let mut ascii = String::with_capacity(PER_ROW as usize);
            for (j, &b) in chunk.iter().enumerate() {
                let at = row_off + j as u64;
                let x = c.hex_x + j as f32 * 3.0 * cw;
                let ax = c.ascii_x + j as f32 * cw;
                let ascii_rect = Rect::from_min_max(pos2(ax, y), pos2(ax + cw, y + rh));
                let k = i * PER_ROW as usize + j;
                if other.is_some_and(|o| o.get(k) != Some(&b)) {
                    let pair =
                        Rect::from_min_max(pos2(x - 1.0, y), pos2(x + 2.0 * cw + 1.0, y + rh));
                    painter.rect_filled(pair, 2.0, changed);
                    if c.ascii {
                        painter.rect_filled(ascii_rect, 2.0, changed);
                    }
                }
                if (lo..=hi).contains(&at) {
                    // Selected neighbours join into one band across the gap between pairs.
                    let right = if ranged && at < hi && j + 1 < chunk.len() {
                        x + 3.0 * cw
                    } else {
                        x + 2.0 * cw + 1.0
                    };
                    let hex_rect = Rect::from_min_max(pos2(x - 1.0, y), pos2(right, y + rh));
                    painter.rect_filled(hex_rect, 2.0, sel_bg);
                    if c.ascii {
                        painter.rect_filled(ascii_rect, 2.0, sel_bg);
                    }
                    if ranged && at == caret {
                        let pair =
                            Rect::from_min_max(pos2(x - 1.0, y), pos2(x + 2.0 * cw + 1.0, y + rh));
                        painter.rect_stroke(pair, 2.0, caret_stroke, egui::StrokeKind::Inside);
                        if c.ascii {
                            painter.rect_stroke(
                                ascii_rect,
                                2.0,
                                caret_stroke,
                                egui::StrokeKind::Inside,
                            );
                        }
                    }
                }
                let _ = write!(hex, "{b:02X} ");
                ascii.push(if (0x20..0x7F).contains(&b) {
                    b as char
                } else {
                    '.'
                });
            }
            painter.text(
                pos2(c.hex_x, y),
                Align2::LEFT_TOP,
                hex,
                self.font.clone(),
                v.text_color(),
            );
            // A digit that waits for its other half stands in place of the pair, with the half it has
            // not been given yet: the byte is unfinished, and so is the number that says it.
            if let Some((at, hi)) = self.pending {
                if at >= row_off && at < row_off + chunk.len() as u64 {
                    let j = (at - row_off) as usize;
                    let x = c.hex_x + j as f32 * 3.0 * cw;
                    let pair =
                        Rect::from_min_max(pos2(x - 1.0, y), pos2(x + 2.0 * cw + 1.0, y + rh));
                    painter.rect_filled(pair, 2.0, v.selection.bg_fill);
                    painter.text(
                        pos2(x, y),
                        Align2::LEFT_TOP,
                        format!("{hi:01X}?"),
                        self.font.clone(),
                        v.strong_text_color(),
                    );
                }
            }
            if c.ascii {
                painter.text(
                    pos2(c.ascii_x, y),
                    Align2::LEFT_TOP,
                    ascii,
                    self.font.clone(),
                    v.text_color(),
                );
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hex_lines_break_after_sixteen_bytes() {
        assert_eq!(hex_lines(b""), "");
        assert_eq!(hex_lines(b"MZ\x90\x00"), "4D 5A 90 00");
        let s = hex_lines(&(0u8..20).collect::<Vec<_>>());
        assert_eq!(
            s,
            "00 01 02 03 04 05 06 07 08 09 0A 0B 0C 0D 0E 0F\n10 11 12 13"
        );
    }

    /// What the copy writes is what the paste reads back, which is the whole point of the pair.
    #[test]
    fn hex_text_round_trips_to_bytes() {
        assert_eq!(
            hex_digits("4D 5A 90 00"),
            Some(vec![0x4D, 0x5A, 0x90, 0x00])
        );
        assert_eq!(hex_digits("4d5a"), Some(vec![0x4D, 0x5A]));
        assert_eq!(hex_digits("0x4D 0x5A"), Some(vec![0x4D, 0x5A]));
        let sixteen = (0u8..16).map(|b| format!("{b:02X}")).collect::<Vec<_>>();
        let block = format!("{} 4D", sixteen.join(" "));
        let mut want: Vec<u8> = (0u8..16).collect();
        want.push(0x4D);
        assert_eq!(hex_digits(&block), Some(want));
    }

    /// A paste that is not bytes says so, and a digit with no partner is dropped rather than
    /// invented into a byte.
    #[test]
    fn hex_text_that_is_not_bytes_is_refused() {
        assert_eq!(hex_digits("4D ZZ"), None);
        assert_eq!(hex_digits(""), None);
        assert_eq!(hex_digits("   "), None);
        assert_eq!(hex_digits("0x"), None);
        // `x` on its own would otherwise read as the digit a person did not type.
        assert_eq!(hex_digits("4 x 5"), None);
        assert_eq!(hex_digits("4D 5"), Some(vec![0x4D]));
    }

    /// A byte steps over its own end the way the hardware does, which is what a counter written in a
    /// file means: full and one more is empty, not full again.
    #[test]
    fn a_byte_steps_over_its_end() {
        assert_eq!(bumped(0x03, 1), 0x04);
        assert_eq!(bumped(0xFF, 1), 0x00);
        assert_eq!(bumped(0x00, -1), 0xFF);
        assert_eq!(bumped(0x4D, -1), 0x4C);
        // The step is one however the value is reached, because the view asks for one at a time.
        assert_eq!(bumped(0x7F, 2), 0x81);
    }

    /// A fill is the caret's byte repeated over the width asked for, and a width no copy could carry
    /// is refused before one byte of it is built.
    #[test]
    fn a_fill_is_the_carets_byte_repeated() {
        let (bytes, width) = fill_of(Some(0xAB), 4).unwrap();
        assert_eq!(
            (bytes.as_slice(), width),
            (&[0xAB, 0xAB, 0xAB, 0xAB][..], 4)
        );
        assert_eq!(
            fill_of(None, 4),
            Err("The file is still loading, or is being saved; try again in a moment.")
        );
        assert!(fill_of(Some(0), COPY_MAX + 1).is_err());
        // The ceiling is the width a copy takes, so the two never disagree about a selection.
        assert!(fill_of(Some(0), COPY_MAX).is_ok());
    }
}
