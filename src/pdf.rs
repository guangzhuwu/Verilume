//! PDF printing: the page `print` cuts, written as a document that carries its own letters.
//!
//! A text sheet needs a spooler and an HTML sheet needs a browser, so how a printed log looks
//! depends on the machine it arrives on. A PDF carries the face it was set in instead: the font is
//! read from disk, cut down to the glyphs the file actually uses, and embedded, which is what lets
//! Chinese arrive as Chinese on a machine that has no Chinese font at all.
//!
//! The grid stays the editor's own. `print` decides the columns and the rows, `rows::char_cells`
//! decides that a Chinese character takes two places and a combining mark none, and this module
//! drops every glyph on the intersection it belongs to — one `TJ` array per row, corrected by the
//! adjustments the face's own advances need. The text can therefore be lifted out of the result and
//! searched in it: a PDF one cannot copy is not a deliverable, so a `/ToUnicode` map goes in beside
//! every embedded face rather than being left as an optimisation.

use std::collections::{BTreeMap, HashMap};
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::sync::Arc;

use flate2::write::ZlibEncoder;
use flate2::Compression;

use crate::jobs::{CancelToken, Progress};
use crate::print::{Job, Page, Sheet};
use crate::text::rows;
use crate::text::TextBuf;

/// A millimetre, in the points PDF measures a page in.
fn pt(mm: f64) -> f64 {
    mm * 72.0 / 25.4
}

/// A table's four ASCII letters as the tag the directory stores.
fn tag(t: &[u8; 4]) -> u32 {
    u32::from_be_bytes(*t)
}

fn u16_at(b: &[u8], at: usize) -> Option<u16> {
    Some(u16::from_be_bytes(b.get(at..at + 2)?.try_into().ok()?))
}

fn i16_at(b: &[u8], at: usize) -> Option<i16> {
    Some(i16::from_be_bytes(b.get(at..at + 2)?.try_into().ok()?))
}

fn u32_at(b: &[u8], at: usize) -> Option<u32> {
    Some(u32::from_be_bytes(b.get(at..at + 4)?.try_into().ok()?))
}

/// How deep a composite glyph may be nested before the subset gives up following it. A font with a
/// component cycle would otherwise be walked forever, and nothing real is anywhere near this deep.
const DEPTH: usize = 8;

/// A range of a table's bytes: where it starts and how long it is.
type Range = (usize, usize);

/// What a printed row costs the page, in points: where the grid starts, how far one place and one
/// row reach, and how far a row's top sits above the baseline its glyphs are drawn on.
struct Grid {
    /// The size the type is set at, in points.
    size: f64,
    /// The left edge of the text, which is the paper's margin.
    left: f64,
    /// The height of the sheet; a row's baseline is counted down from here.
    top: f64,
    /// One place of the grid, half a wide character.
    cell: f64,
    /// One row of text.
    lead: f64,
    /// From the top of a row down to where its letters sit.
    drop: f64,
    /// Whether the columns had to be tightened to the paper, which is where crowded letters come
    /// from and why the command says so on its way out.
    tight: bool,
}

impl Grid {
    /// The grid a sheet and a face agree on. The face says how far its letters advance; the sheet
    /// says how many places the engine laid out, and a face wider than that is squeezed to the page
    /// rather than run off the edge of it.
    fn of(sheet: &Sheet, job: &Job, face: &Face) -> Grid {
        let (w, h) = page_mm(sheet);
        let margin = pt(sheet.margin);
        let (cell_mm, row_mm) = face.metrics(sheet.size);
        let across = pt(w) - 2.0 * margin;
        let cols = job.lay.cols.max(1);
        let size = sheet.size;
        let room = across / cols as f64;
        Grid {
            size,
            left: margin,
            top: pt(h) - margin,
            cell: pt(cell_mm).min(room).max(0.1),
            tight: pt(cell_mm) > room,
            lead: pt(row_mm),
            drop: (pt(row_mm) - size).max(0.0) / 2.0 + face.ascent_em() * size,
        }
    }

    /// The baseline of row `i`, counted down from the top of the text.
    fn baseline(&self, i: usize) -> f64 {
        self.top - self.lead * i as f64 - self.drop
    }
}

/// The sheet as it lies in the printer, in millimetres, turned the way it is used.
fn page_mm(sheet: &Sheet) -> (f64, f64) {
    let (a, b) = if sheet.landscape {
        (f64::from(sheet.paper.h), f64::from(sheet.paper.w))
    } else {
        (f64::from(sheet.paper.w), f64::from(sheet.paper.h))
    };
    (a / 10.0, b / 10.0)
}

/// What one document cost: how many pages there were, and how many characters the face had no
/// letter for — those are drawn as a box, so a reader can see the gap the font left.
#[derive(Clone, Copy, Debug)]
pub struct Report {
    pub pages: usize,
    pub missing: usize,
    /// The page gave the type less room per place than the face asks for, which is what crowds the
    /// letters together. `--cols` beyond the paper is the usual cause, and the count is honest
    /// the sheet it wrote rather than about the one the face would have chosen.
    pub tight: bool,
}

/// A face as this module needs it: the file it came from, the handful of tables a TrueType outline
/// lives in, and the two measures a printed grid stands on.
///
/// Everything but the character map is read here rather than through a font library because the
/// subset has to copy the table bytes one by one: a library hiding the `glyf` offsets cannot hand
/// over the glyph data a PDF embeds unchanged, and keeping the original glyph identifiers is what
/// stops a composite character from needing to be pointed at a new number.
pub struct Face {
    /// The whole font file, shared so that a face can outlive the read that found it.
    data: Arc<[u8]>,
    /// Which face of a `.ttc` collection this one is.
    index: u32,
    units_per_em: u32,
    ascender: i32,
    descender: i32,
    /// The box every outline in the face was drawn inside, from `head`, in font units.
    bbox: [i32; 4],
    /// How far a letter reaches across the box it was drawn in, which stands in for a Chinese
    /// character's width in a face that has none.
    extent: u32,
    /// The advance of every glyph, in font units, read out of `hmtx`.
    advances: Vec<u32>,
    /// Where every glyph's outline starts inside `glyf`; two of a kind mean no outline at all.
    loca: Vec<u32>,
    glyf: Range,
    head: Range,
    hhea: Range,
    maxp: Range,
    /// One place of the grid, in font units.
    cell: u32,
}

impl std::fmt::Debug for Face {
    /// A face speaks for itself by its measures; its bytes run to megabytes and say nothing.
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Face")
            .field("face", &self.index)
            .field("units_per_em", &self.units_per_em)
            .field("glyphs", &self.advances.len())
            .field("bytes", &self.data.len())
            .field("cell", &self.cell)
            .finish()
    }
}

impl Face {
    /// Reads a TrueType face from a `.ttf` or `.ttc` file. The error explains what is wrong.
    pub fn load(path: &Path) -> io::Result<Face> {
        Face::read(path, 0)
    }

    /// Which face of the file, so that a collection can be searched one face at a time.
    fn read(path: &Path, index: u32) -> io::Result<Face> {
        let bytes = std::fs::read(path)?;
        Face::build(Arc::from(bytes.into_boxed_slice()), index, path)
    }

    /// Every face the file holds, which is how a collection is asked whether it carries Chinese.
    fn faces(path: &Path) -> Vec<Face> {
        let Ok(bytes) = std::fs::read(path) else {
            return Vec::new();
        };
        let data = Arc::from(bytes.into_boxed_slice());
        let count = if u32_at(&data, 0) == Some(tag(b"ttcf")) {
            u32_at(&data, 8).unwrap_or(0).min(16)
        } else {
            1
        };
        (0..count)
            .filter_map(|i| Face::build(Arc::clone(&data), i, path).ok())
            .collect()
    }

    fn build(data: Arc<[u8]>, index: u32, name: &Path) -> io::Result<Face> {
        let bad = |why: String| io::Error::other(format!("{}: {why}", name.display()));
        if data.len() < 16 {
            return Err(bad("the file is too short to hold a font header".into()));
        }
        let sig = u32_at(&data, 0).unwrap_or(0);
        let base = if sig == tag(b"ttcf") {
            let count = u32_at(&data, 8).unwrap_or(0);
            if index >= count {
                return Err(bad(format!(
                    "the collection holds {count} faces, and face {index} was asked for"
                )));
            }
            let at = usize::try_from(u32_at(&data, 12 + 4 * index as usize).unwrap_or(0))
                .map_err(|_| bad("the collection's face table is broken".into()))?;
            if at + 12 > data.len() {
                return Err(bad(
                    "the face's directory is past the end of the file".into()
                ));
            }
            at
        } else if sig == tag(b"OTTO") {
            // CFF outlines would need a CIDFontType2's replacement and a charstring interpreter.
            return Err(bad(
                "the outlines are CFF, and a PDF embedded here carries TrueType ones".into(),
            ));
        } else if sig != tag(b"\0\x01\0\0") && sig != tag(b"true") {
            return Err(bad(format!(
                "the signature {sig:08x} is not a TrueType font"
            )));
        } else {
            0
        };
        let n = usize::from(
            u16_at(&data, base + 4)
                .ok_or_else(|| bad("the table directory has no count".into()))?,
        );
        if n == 0 || base + 12 + 16 * n > data.len() {
            return Err(bad(format!(
                "its directory claims {n} tables and the file has room for fewer"
            )));
        }
        let mut tables: Vec<(u32, usize, usize)> = Vec::with_capacity(n);
        for i in 0..n {
            let at = base + 12 + 16 * i;
            let t = u32_at(&data, at).unwrap_or(0);
            let off = u32_at(&data, at + 8).unwrap_or(0) as usize;
            let len = u32_at(&data, at + 12).unwrap_or(0) as usize;
            if len == 0 || off + len > data.len() || off < base {
                return Err(bad(format!(
                    "the table `{}` points outside the file",
                    ascii_tag(t)
                )));
            }
            tables.push((t, off, len));
        }
        let need = |t: [u8; 4], whole: usize| -> io::Result<Range> {
            let key = tag(&t);
            let (_, off, len) = tables
                .iter()
                .copied()
                .find(|(k, _, _)| *k == key)
                .ok_or_else(|| bad(format!("the face has no `{}` table", ascii_tag(key))))?;
            if len < whole {
                return Err(bad(format!(
                    "the `{}` table is {len} bytes, which is not a whole one",
                    ascii_tag(key)
                )));
            }
            Ok((off, len))
        };
        // Without `glyf` there is nothing to embed. An `.otf` with PostScript curves reaches this
        // point and is refused by name, which is a better message than one about a missing table.
        let glyf = need(*b"glyf", 12)?;
        let head = need(*b"head", 54)?;
        let hhea = need(*b"hhea", 36)?;
        let maxp = need(*b"maxp", 6)?;
        let hmtx = need(*b"hmtx", 4)?;
        if need(*b"cmap", 4).is_err() {
            return Err(bad(
                "the face has no character map, so no text could be looked up in it".into(),
            ));
        }
        let hb = &data[head.0..head.0 + head.1];
        let units_per_em = u32::from(u16_at(hb, 18).unwrap_or(1000)).max(16);
        let long = i16_at(hb, 50).unwrap_or(0) != 0;
        let x_min = i32::from(i16_at(hb, 36).unwrap_or(0));
        let bbox = [
            x_min,
            i32::from(i16_at(hb, 38).unwrap_or(0)),
            i32::from(i16_at(hb, 40).unwrap_or(0)),
            i32::from(i16_at(hb, 42).unwrap_or(0)),
        ];
        let extent = (bbox[2] - bbox[0]).max(0) as u32;
        let hh = &data[hhea.0..hhea.0 + hhea.1];
        let (ascender, descender) = (
            i32::from(i16_at(hh, 4).unwrap_or(800)),
            i32::from(i16_at(hh, 6).unwrap_or(-200)),
        );
        let num = u32::from(u16_at(&data[maxp.0..maxp.0 + maxp.1], 4).unwrap_or(1)).max(1);
        let metrics = usize::from(u16_at(hh, 34).unwrap_or(1)).clamp(1, num as usize);
        let hm = &data[hmtx.0..hmtx.0 + hmtx.1];
        let advances: Vec<u32> = (0..num)
            .map(|g| {
                let i = usize::min(g as usize, metrics - 1);
                u32::from(u16_at(hm, i * 4).unwrap_or(600))
            })
            .collect();
        // `loca` holds one entry more than there are glyphs, the extra one being where the last
        // outline ends. Offsets are clamped to the table so that a corrupt font cannot panic here.
        let loca_at = need(*b"loca", 2)?;
        let lm = &data[loca_at.0..loca_at.0 + loca_at.1];
        let loca: Vec<u32> = (0..=num)
            .map(|i| {
                let v = if long {
                    u32_at(lm, i as usize * 4).unwrap_or(0)
                } else {
                    u32::from(u16_at(lm, i as usize * 2).unwrap_or(0)) * 2
                };
                v.min(glyf.1 as u32)
            })
            .collect();
        let mut face = Face {
            data,
            index,
            units_per_em,
            ascender,
            descender,
            bbox,
            extent,
            advances,
            loca,
            glyf,
            head,
            hhea,
            maxp,
            cell: 0,
        };
        face.cell = face.measured_cell();
        Ok(face)
    }

    fn bytes_of(&self, r: Range) -> &[u8] {
        let start = r.0.min(self.data.len());
        let end = (r.0 + r.1).min(self.data.len());
        &self.data[start..end]
    }

    /// Where a glyph's outline is, or `None` when it has none.
    fn slice(&self, gid: usize) -> Option<Range> {
        let start = usize::try_from(*self.loca.get(gid)?).unwrap_or(usize::MAX);
        let end = usize::try_from(*self.loca.get(gid + 1)?).unwrap_or(usize::MAX);
        if start >= end || end > self.glyf.1 {
            return None;
        }
        Some((self.glyf.0 + start, self.glyf.0 + end))
    }

    /// Whether this face has a glyph for the character. A character the map sends to `.notdef` does
    /// not count as having one, because nothing would be drawn for it.
    pub fn has(&self, ch: char) -> bool {
        self.gid(ch).is_some()
    }

    fn gid(&self, ch: char) -> Option<u16> {
        use skrifa::MetadataProvider;
        let font = skrifa::FontRef::from_index(&self.data, self.index).ok()?;
        // A face may name a glyph beyond 65535, which an Identity-H two-byte code cannot carry; a
        // character mapped to `.notdef` counts as not mapped, as nothing would be drawn for it.
        let raw = u32::from(font.charmap().map(ch)?);
        u16::try_from(raw).ok().filter(|g| *g != 0)
    }

    /// Whether the face draws every letter the same width, which is what lets a row of text sit
    /// on the columns the engine counted. A serif Roman is not, and a sheet set in one spaces its
    /// places wide enough for the broadest letter it has.
    pub fn monospaced(&self) -> bool {
        match (self.gid('i'), self.gid('M')) {
            (Some(a), Some(b)) => self.advances[usize::from(a)] == self.advances[usize::from(b)],
            _ => false,
        }
    }

    /// One em, as the face measures it: how far above the baseline a capital reaches.
    fn ascent_em(&self) -> f64 {
        f64::from(self.ascender) / f64::from(self.units_per_em)
    }

    /// How wide the face says one place of the grid is, in font units: the wider of its broadest
    /// letter and half a Chinese character. A place is half a wide one by definition, and a letter
    /// has to be given the room it actually takes or the next one is drawn on top of it.
    fn measured_cell(&self) -> u32 {
        // The broadest letter, not the narrowest. A monospaced face answers alike either way, and
        // a serif one — Songti's Roman is not a grid — would overlap its capitals on the narrowest.
        let ascii = ['M', 'W', 'm', 'w', '@', 'x', 'A', '0']
            .iter()
            .filter_map(|c| self.gid(*c))
            .map(|g| self.advances[usize::from(g)])
            .max()
            .unwrap_or(0);
        let wide = match self.gid('中') {
            Some(g) => self.advances[usize::from(g)] / 2,
            // No Chinese in the face: the widest thing it does draw bounds what a wide character
            // could be, and half of it is a place.
            None => self.extent / 2,
        };
        let cell = ascii.max(wide);
        if cell == 0 {
            // Nothing to measure by: fall back to the 0.6 em every terminal and every line printer
            // has used, which is what `print::fit` assumes when no face is given.
            self.units_per_em * 6 / 10
        } else {
            cell
        }
    }

    /// Millimetres one cell (half a wide character) advances and one row stands, at `size` points.
    ///
    /// The row is the leading a printed page is cut at, 1.4 em, and not the face's own ascent plus
    /// descent. That is deliberate: a PDF of a file then breaks pages on the same line the text and
    /// HTML sheets do, so that `{page}` and `{pages}` mean one thing in all three, which is the
    /// one promise a print command has to keep across its shapes.
    pub fn metrics(&self, size: f64) -> (f64, f64) {
        let em = size * 25.4 / 72.0;
        let cell = f64::from(self.cell) / f64::from(self.units_per_em) * em;
        (cell, size * 1.4 * 25.4 / 72.0)
    }

    /// The glyphs a subset has to carry: those the text used, and everything they are built from.
    fn closure(&self, direct: &[u16]) -> Vec<bool> {
        let mut keep = vec![false; self.advances.len().max(1)];
        keep[0] = true;
        for g in direct {
            self.close(usize::from(*g), DEPTH, &mut keep);
        }
        keep
    }

    fn close(&self, gid: usize, depth: usize, keep: &mut [bool]) {
        if gid >= keep.len() || keep[gid] {
            return;
        }
        keep[gid] = true;
        if depth == 0 {
            return;
        }
        for c in self.components(gid) {
            self.close(usize::from(c), depth - 1, keep);
        }
    }

    /// The glyph identifiers a composite outline is assembled from. The flags say how wide the
    /// arguments are and whether another component follows; only their sizes matter here, because
    /// the transformation they carry is copied along with the bytes.
    fn components(&self, gid: usize) -> Vec<u16> {
        let mut out = Vec::new();
        let Some(at) = self.slice(gid) else {
            return out;
        };
        let g = &self.data[at.0..at.1];
        if g.len() < 12 || i16_at(g, 0).unwrap_or(0) >= 0 {
            return out;
        }
        let mut at = 10usize;
        while out.len() < 512 {
            let (Some(flags), Some(next)) = (u16_at(g, at), u16_at(g, at + 2)) else {
                break;
            };
            out.push(next);
            let mut after = at + 4;
            after += if flags & 0x0001 != 0 { 4 } else { 2 };
            if flags & 0x0008 != 0 {
                after += 2;
            } else if flags & 0x0040 != 0 {
                after += 4;
            } else if flags & 0x0080 != 0 {
                after += 8;
            }
            if flags & 0x0020 == 0 {
                break;
            }
            if after <= at {
                break;
            }
            at = after;
        }
        out
    }

    /// The face cut down to the glyphs the document uses, as a whole TrueType file.
    ///
    /// Original glyph identifiers are kept, so a composite still points at the parts it needs; no
    /// reference has to be rewritten; what is paid for that is a `loca` and an `hmtx` running up to
    /// the highest used number, which deflates to almost nothing. `cvt`, `prep` and `fpgm` — the
    /// hinting programs — are left out: a printed page has no pixels to hint, and the instructions
    /// that refer to them are dropped with them.
    fn subset(&self, direct: &[u16]) -> Vec<u8> {
        let keep = self.closure(direct);
        let count = keep.iter().rposition(|k| *k).unwrap_or(0) + 1;
        let mut glyf = Vec::new();
        let mut loca = vec![0u32; count + 1];
        for g in 0..count {
            loca[g] = glyf.len() as u32;
            if !keep[g] {
                continue;
            }
            if let Some(at) = self.slice(g) {
                glyf.extend_from_slice(&self.data[at.0..at.1]);
                // Outlines start on a long boundary in every font, and staying aligned is what lets
                // the offsets above be read as they are written.
                while glyf.len() % 4 != 0 {
                    glyf.push(0);
                }
            }
        }
        loca[count] = glyf.len() as u32;
        let mut loca_bytes = Vec::with_capacity(loca.len() * 4);
        for o in &loca {
            loca_bytes.extend_from_slice(&o.to_be_bytes());
        }
        let mut hmtx = Vec::with_capacity(count * 4);
        for adv in self.advances.iter().take(count) {
            hmtx.extend_from_slice(&(*adv as u16).to_be_bytes());
            // The bearings go: the grid places every glyph itself, so a side bearing that disagreed
            // with it would only make the columns drift.
            hmtx.extend_from_slice(&0u16.to_be_bytes());
        }
        let mut head = self.bytes_of(self.head).to_vec();
        if head.len() < 54 {
            head.resize(54, 0);
        }
        // The check adjustment sums the whole font, which a reader never verifies, and this
        // module cannot finish before the file exists. It is left at zero, on purpose, rather than
        // carrying a number that would be wrong for the subset it describes.
        head[8..12].copy_from_slice(&0u32.to_be_bytes());
        head[50..52].copy_from_slice(&1i16.to_be_bytes());
        let mut hhea = self.bytes_of(self.hhea).to_vec();
        if hhea.len() < 36 {
            hhea.resize(36, 0);
        }
        hhea[34..36].copy_from_slice(&(count as u16).to_be_bytes());
        // `maxp` says how the font is built as much as how large it is. A face whose own `maxp` is
        // the short version 0.5 has no per-glyph maxima to copy, so those fields are left at zero.
        let src = self.bytes_of(self.maxp);
        let mut maxp = vec![0u8; 32];
        if src.len() >= 32 && u32_at(src, 0).unwrap_or(0) >= 0x0001_0000 {
            maxp.copy_from_slice(&src[..32]);
        }
        maxp[..4].copy_from_slice(&0x0001_0000u32.to_be_bytes());
        maxp[4..6].copy_from_slice(&(count as u16).to_be_bytes());
        let tables: [(&[u8; 4], &Vec<u8>); 6] = [
            (b"glyf", &glyf),
            (b"head", &head),
            (b"hhea", &hhea),
            (b"hmtx", &hmtx),
            (b"loca", &loca_bytes),
            (b"maxp", &maxp),
        ];
        let n = tables.len();
        let mut out = Vec::new();
        out.extend_from_slice(&0x0001_0000u32.to_be_bytes());
        out.extend_from_slice(&(n as u16).to_be_bytes());
        out.extend_from_slice(&64u16.to_be_bytes());
        out.extend_from_slice(&2u16.to_be_bytes());
        out.extend_from_slice(&((16 * n - 64) as u16).to_be_bytes());
        let mut at = 12 + 16 * n;
        let mut placed = Vec::with_capacity(n);
        for t in tables.iter() {
            at = (at + 3) & !3;
            placed.push((tag(t.0), at, t.1));
            at += t.1.len() + (4 - t.1.len() % 4) % 4;
        }
        for (t, off, b) in &placed {
            out.extend_from_slice(&t.to_be_bytes());
            out.extend_from_slice(&checksum(b).to_be_bytes());
            out.extend_from_slice(&(*off as u32).to_be_bytes());
            out.extend_from_slice(&(b.len() as u32).to_be_bytes());
        }
        for (at, b) in placed.iter().map(|&(_, a, b)| (a, b)) {
            while out.len() < at {
                out.push(0);
            }
            out.extend_from_slice(b);
        }
        out
    }
}

/// A table tag as the person reading the error knows it.
fn ascii_tag(t: u32) -> String {
    let b = t.to_be_bytes();
    b.iter()
        .map(|&c| {
            if u32::from(c) >= 0x20 && u32::from(c) < 0x7f {
                c as char
            } else {
                '?'
            }
        })
        .collect()
}

/// The checksum a TrueType directory entry carries: the table's bytes read as long words.
fn checksum(b: &[u8]) -> u32 {
    let mut sum = 0u32;
    for w in b.chunks_exact(4) {
        sum = sum.wrapping_add(u32::from_be_bytes(w.try_into().unwrap_or([0; 4])));
    }
    let rest = b.chunks_exact(4).remainder();
    let mut last = [0u8; 4];
    last[..rest.len()].copy_from_slice(rest);
    sum.wrapping_add(u32::from_be_bytes(last))
}

/// The font files a system is known to keep its faces in, best guess first: the ones with Chinese
/// in them before the ones without, because a log printed for a Chinese reader is the reason this
/// command exists.
const CANDIDATES: &[&str] = &[
    // A monospaced face with Chinese in it is the sheet a log wants; systems rarely ship one, so
    // the list continues with the proportional faces that at least print the characters.
    "/usr/share/fonts/opentype/noto/NotoSansMonoCJKsc-Regular.otf",
    "/usr/share/fonts/truetype/arphic/uming.ttc",
    "/System/Library/Fonts/Supplemental/Songti.ttc",
    "/System/Library/Fonts/STHeiti Light.ttc",
    "/System/Library/Fonts/Supplemental/Arial Unicode.ttf",
    "/usr/share/fonts/opentype/noto/NotoSansCJK-Regular.ttc",
    "/usr/share/fonts/truetype/wqy/wqy-zenhei.ttc",
    "C:\\Windows\\Fonts\\simsun.ttc",
    "C:\\Windows\\Fonts\\msyh.ttc",
    "C:\\Windows\\Fonts\\simhei.ttf",
    "/System/Library/Fonts/Menlo.ttc",
    "/usr/share/fonts/truetype/dejavu/DejaVuSansMono.ttf",
    "C:\\Windows\\Fonts\\consola.ttf",
];

/// The first installed font file that prints a grid — a face whose letters are all one width and
/// that has Chinese in it — else one with Chinese, else a monospaced one, else anything readable.
///
/// Faces are opened rather than merely looked for: a file can exist and still be a CFF collection,
/// which this module cannot embed, and finding that out here saves a reader finding it out at the
/// end of a long print job.
pub fn system_font() -> Option<PathBuf> {
    let mut cjk = None;
    let mut mono = None;
    let mut any = None;
    for name in CANDIDATES {
        let path = PathBuf::from(name);
        for face in Face::faces(&path) {
            if face.gid('A').is_none() {
                continue;
            }
            if any.is_none() {
                any = Some(path.clone());
            }
            let wide = face.has('中');
            if wide && face.monospaced() {
                return Some(path.clone());
            }
            if wide {
                if cjk.is_none() {
                    cjk = Some(path.clone());
                }
            } else if mono.is_none() && face.monospaced() {
                mono = Some(path.clone());
            }
        }
    }
    cjk.or(mono).or(any)
}

/// The document as it is built: buffered whole, because the cross-reference table needs the byte
/// offset every object starts at and a caller's `&mut W` cannot go back for them. A PDF of a text
/// file is a few per cent of its source, so holding it costs less than seeking would.
struct Book {
    bytes: Vec<u8>,
    at: Vec<u64>,
}

impl Book {
    /// A document begins the way every PDF does, with its version and a comment whose bytes all sit
    /// above 127, which is what tells a transport the file is binary. The header is part of the
    /// byte count, so it goes in before the first object rather than in front of them afterwards.
    fn new(last: usize) -> Book {
        let mut bytes = Vec::with_capacity(1 << 16);
        bytes.extend_from_slice(b"%PDF-1.7\n%");
        bytes.extend_from_slice(&[0xE2, 0xE3, 0xCF, 0xD3, b'\n']);
        Book {
            bytes,
            at: vec![0; last + 1],
        }
    }

    fn object(&mut self, n: usize, body: &str) {
        self.at[n] = self.bytes.len() as u64;
        let _ = write!(self.bytes, "{n} 0 obj\n{body}\nendobj\n");
    }

    /// A dictionary and the bytes under it. `/Length` counts the stream alone: the line feed before
    /// `endstream` belongs to the file's syntax, and readers are told to ignore one there.
    fn stream(&mut self, n: usize, dict: &str, data: &[u8]) {
        self.at[n] = self.bytes.len() as u64;
        let _ = write!(
            self.bytes,
            "{n} 0 obj\n<< {dict}/Length {} >>\nstream\n",
            data.len()
        );
        self.bytes.extend_from_slice(data);
        self.bytes.extend_from_slice(b"\nendstream\nendobj\n");
    }

    fn cross_reference(&mut self, root: usize, info: usize) {
        let start = self.bytes.len();
        let size = self.at.len();
        let _ = write!(self.bytes, "xref\n0 {size}\n0000000000 65535 f \n");
        for n in 1..size {
            let _ = writeln!(self.bytes, "{:010} 00000 n ", self.at[n]);
        }
        let _ = write!(
            self.bytes,
            "trailer\n<< /Size {size} /Root {root} 0 R /Info {info} 0 R >>\n\
             startxref\n{start}\n%%EOF\n"
        );
    }
}

/// A number as PDF wants it: three places at most, and no trailing zeros left standing.
fn num(v: f64) -> String {
    let t = format!("{v:.3}");
    let t = t.trim_end_matches('0').trim_end_matches('.');
    if t.is_empty() || t == "-" || t == "-0" {
        "0".to_string()
    } else {
        t.to_string()
    }
}

/// One glyph, as a pair of bytes in a literal string: the identifier big-endian, which is what
/// `/Identity-H` says a two-byte code means. Bytes that would end the string are escaped, and so is
/// anything a reader's line handling might otherwise eat.
fn push_glyph(out: &mut Vec<u8>, gid: u16) {
    out.extend_from_slice(b" (");
    for b in gid.to_be_bytes() {
        match b {
            b'(' => out.extend_from_slice(b"\\("),
            b')' => out.extend_from_slice(b"\\)"),
            b'\\' => out.extend_from_slice(b"\\\\"),
            0x20..=0x7e => out.push(b),
            _ => {
                let _ = write!(out, "\\{b:03o}");
            }
        }
    }
    out.push(b')');
}

/// A PDF string holding text a reader may print in any language: UTF-16 behind its byte-order mark,
/// which is how the document's own title is stored.
fn text_string(s: &str) -> String {
    let mut hex = String::from("<FEFF");
    for unit in s.encode_utf16() {
        hex.push_str(&format!("{unit:04X}"));
    }
    hex.push('>');
    hex
}

/// The zlib form of deflate, which is what `/FlateDecode` reads. A raw deflate stream is the
/// same compression minus its header and check, and a reader meets it with "incorrect header check"
/// and hands back the page's bytes unfiltered, which is a blank page dressed as a printed one.
fn zip(raw: &[u8]) -> io::Result<Vec<u8>> {
    let mut enc = ZlibEncoder::new(Vec::new(), Compression::default());
    enc.write_all(raw)?;
    enc.finish()
}

/// One page's content: a text object per row of the grid, so that the letters land where the engine
/// counted them rather than where the face's own widths would have put them.
///
/// No row carries a position correction, because the font's `/W` widths already say that one glyph
/// is one place and a wide one is two. That is deliberate: a `TJ` number, however small, tells a
/// text extractor that a word ended there, and a log lifted out of the sheet came back as
/// `l og l i ne` while it was being paid for.
fn content(page: &Page, gid: &HashMap<char, Option<u16>>, grid: &Grid) -> Vec<u8> {
    let mut out = Vec::new();
    let mut boxes: Vec<String> = Vec::new();
    out.extend_from_slice(b"q\n");
    for (i, line) in page.lines.iter().enumerate() {
        if line.is_empty() {
            // An empty row costs the page its height and draws nothing, as `write_html` gives it a
            // paragraph holding a single space.
            continue;
        }
        let y = grid.baseline(i);
        let _ = write!(
            out,
            "BT /F1 {} Tf 1 0 0 1 {} {} Tm [",
            num(grid.size),
            num(grid.left),
            num(y)
        );
        let mut col = 0usize;
        for ch in line.chars() {
            let cells = usize::try_from(rows::char_cells(ch).max(1)).unwrap_or(1);
            match gid.get(&ch).copied().flatten() {
                Some(glyph) => push_glyph(&mut out, glyph),
                None => {
                    // The shape is not in the face, so the place it was given is marked with a box
                    // and the count of them is reported: a silent gap reads as a clean page. The
                    // box is a path, and a path cannot be drawn inside a text object, so they are
                    // collected and stroked once the rows are written.
                    boxes.push(format!(
                        "{} {} {} {} re",
                        num(grid.left + col as f64 * grid.cell),
                        num(y - grid.size * 0.72),
                        num(cells as f64 * grid.cell),
                        num(grid.size * 0.72)
                    ));
                }
            }
            col += cells;
        }
        out.extend_from_slice(b" ] TJ ET\n");
    }
    if !boxes.is_empty() {
        let _ = write!(out, "0.6 w\n{}\nS\n", boxes.join("\n"));
    }
    out.extend_from_slice(b"Q\n");
    out
}

/// The `/W` array: which glyph numbers advance how far, in thousandths of an em. Runs of the same
/// width — which is the whole grid, so nearly every glyph — are given as a range.
///
/// The width is the place on the grid and not the advance the outline carries. A face whose letters
/// are narrower than half its Chinese characters would otherwise drift a third of a place per row,
/// and the correction for that drift is what a text extractor reads as the end of a word. Declaring
/// the grid instead costs a little letter-spacing on such a face and keeps the page exact.
fn widths(keep: &[bool], cells: &HashMap<u16, usize>, cell_em: i64) -> String {
    let wide = |g: usize| -> i64 {
        let places = cells.get(&(g as u16)).copied().unwrap_or(1);
        cell_em.saturating_mul(places.max(1) as i64)
    };
    let mut out = String::new();
    let mut g = 1usize;
    while g < keep.len() {
        if !keep[g] {
            g += 1;
            continue;
        }
        let w = wide(g);
        let mut end = g;
        while end + 1 < keep.len() && keep[end + 1] {
            if wide(end + 1) != w {
                break;
            }
            end += 1;
        }
        if end > g {
            out.push_str(&format!("{g} {end} {w} "));
        } else {
            out.push_str(&format!("{g} [{w}] "));
        }
        g = end + 1;
    }
    out
}

/// The `/ToUnicode` map, which is what lets text be copied out of the page and searched in it.
/// A face is looked up one way only, so the pairs are turned around here.
fn to_unicode(back: &BTreeMap<u16, char>) -> Vec<u8> {
    let mut out = Vec::new();
    out.extend_from_slice(
        b"/CIDInit /ProcSet findresource begin\n12 dict begin\nbegincmap\n\
          /CIDSystemInfo << /Registry (Adobe) /Ordering (UCS) /Supplement 0 >> def\n\
          /CMapName /Adobe-Identity-UCS def\n/CMapType 2 def\n\
          1 begincodespacerange\n<0000> <FFFF>\nendcodespacerange\n",
    );
    let mut block: Vec<String> = Vec::new();
    for (g, ch) in back {
        let mut scratch = [0u16; 2];
        let uni: String = ch
            .encode_utf16(&mut scratch)
            .iter()
            .map(|u| format!("{u:04X}"))
            .collect();
        block.push(format!("<{g:04X}> <{uni}>"));
        if block.len() == 100 {
            flush_bfchar(&mut out, &mut block);
        }
    }
    if !block.is_empty() {
        flush_bfchar(&mut out, &mut block);
    }
    out.extend_from_slice(b"endcmap\nCMapName currentdict /CMap defineresource pop\nend\nend\n");
    out
}

/// A `bfchar` block, capped at the hundred pairs one CMap command is allowed to carry.
fn flush_bfchar(out: &mut Vec<u8>, block: &mut Vec<String>) {
    let _ = write!(
        out,
        "{} beginbfchar\n{}\nendbfchar\n",
        block.len(),
        block.join("\n")
    );
    block.clear();
}

/// Writes `buf` as a PDF of the pages `print::run` cuts. `missing` counts the characters the face
/// has no glyph for; they print as a box, never silently vanish.
pub fn write<W: Write + ?Sized>(
    out: &mut W,
    buf: &TextBuf,
    job: &Job,
    sheet: &Sheet,
    face: &Face,
    cancel: &CancelToken,
    progress: &Progress,
) -> io::Result<Report> {
    let mut pages: Vec<Page> = Vec::new();
    crate::print::run(buf, job, cancel, progress, |p| {
        if !p.lines.is_empty() {
            pages.push(p.clone());
        }
        Ok(())
    })?;
    if pages.is_empty() {
        // An empty file, or a range holding none of it: a sheet is still owed, because a PDF with
        // no pages at all is an error rather than a blank.
        pages.push(Page {
            number: 1,
            first: 1,
            lines: Vec::new(),
        });
    }
    let mut gid: HashMap<char, Option<u16>> = HashMap::new();
    let mut missing = 0usize;
    for page in &pages {
        for line in &page.lines {
            for ch in line.chars() {
                let hit = gid.entry(ch).or_insert_with(|| face.gid(ch));
                if hit.is_none() {
                    missing += 1;
                }
            }
        }
    }
    let used: Vec<u16> = gid.values().copied().flatten().collect();
    // How many places each glyph is owed, which is what its declared width is made of. A glyph that
    // stands for both a letter and a wide character takes the wider of the two.
    let mut cells: HashMap<u16, usize> = HashMap::new();
    for (ch, g) in &gid {
        if let Some(g) = g {
            let places = usize::try_from(rows::char_cells(*ch).max(1)).unwrap_or(1);
            let held = cells.entry(*g).or_insert(1);
            *held = (*held).max(places);
        }
    }
    let keep = face.closure(&used);
    let subset = face.subset(&used);
    let grid = Grid::of(sheet, job, face);
    let mut streams = Vec::with_capacity(pages.len());
    for page in &pages {
        streams.push(zip(&content(page, &gid, &grid))?);
    }
    let mut back: BTreeMap<u16, char> = BTreeMap::new();
    for (ch, g) in &gid {
        if let Some(g) = g {
            back.entry(*g).or_insert(*ch);
        }
    }

    let n = pages.len();
    let first_page = 3;
    let first_stream = first_page + n;
    let font = first_stream + n;
    let (cid, desc, file, touser, info) = (font + 1, font + 2, font + 3, font + 4, font + 5);
    let mut book = Book::new(info);
    let base = "Verilume+Face";
    book.object(1, "<< /Type /Catalog /Pages 2 0 R >>");
    let kids: Vec<String> = (0..n).map(|i| format!("{} 0 R", first_page + i)).collect();
    book.object(
        2,
        &format!("<< /Type /Pages /Count {n} /Kids [{}] >>", kids.join(" ")),
    );
    let (w, h) = page_mm(sheet);
    for i in 0..n {
        book.object(
            first_page + i,
            &format!(
                "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 {} {}] \
                 /Resources << /Font << /F1 {font} 0 R >> >> /Contents {} 0 R >>",
                num(pt(w)),
                num(pt(h)),
                first_stream + i
            ),
        );
    }
    for (i, s) in streams.iter().enumerate() {
        book.stream(first_stream + i, "/Filter /FlateDecode", s);
    }
    book.object(
        font,
        &format!(
            "<< /Type /Font /Subtype /Type0 /BaseFont /{base} /Encoding /Identity-H \
             /DescendantFonts [{cid} 0 R] /ToUnicode {touser} 0 R >>"
        ),
    );
    // One place of the grid, counted the way a font counts: in thousandths of the em it is set at.
    let cell_em = (grid.cell * 1000.0 / grid.size).round().max(1.0) as i64;
    book.object(
        cid,
        &format!(
            "<< /Type /Font /Subtype /CIDFontType2 /BaseFont /{base} \
             /CIDSystemInfo << /Registry (Adobe) /Ordering (Identity) /Supplement 0 >> \
             /FontDescriptor {desc} 0 R /CIDToGIDMap /Identity /DW {cell_em} /W [{}] >>",
            widths(&keep, &cells, cell_em)
        ),
    );
    let per_em = 1000.0 / f64::from(face.units_per_em);
    let box_of = |v: i32| (f64::from(v) * per_em).round() as i64;
    book.object(
        desc,
        &format!(
            "<< /Type /FontDescriptor /FontName /{base} /Flags 4 /FontBBox [{} {} {} {}] \
             /ItalicAngle 0 /Ascent {} /Descent {} /CapHeight {} /StemV 88 \
             /FontFile2 {file} 0 R >>",
            box_of(face.bbox[0]),
            box_of(face.bbox[1]),
            box_of(face.bbox[2]),
            box_of(face.bbox[3]),
            box_of(face.ascender),
            box_of(face.descender),
            (f64::from(face.ascender) * per_em * 0.72).round() as i64,
        ),
    );
    book.stream(
        file,
        &format!("/Filter /FlateDecode /Length1 {} ", subset.len()),
        &zip(&subset)?,
    );
    book.stream(touser, "", &to_unicode(&back));
    book.object(
        info,
        &format!(
            "<< /Title {} /Producer (Verilume) /Creator (Verilume print) >>",
            text_string(&job.v.file)
        ),
    );
    book.cross_reference(1, info);
    out.write_all(&book.bytes)?;
    out.flush()?;
    Ok(Report {
        pages: n,
        missing,
        tight: grid.tight,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::encoding::Codec;
    use crate::file::{OpenMode, Source};
    use crate::print::{gutter, paper, Layout, Vars};
    use std::io::Read;
    use std::sync::Arc;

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

    /// The glyph a character is drawn by in the face built below, which is how the tests know what
    /// they are looking at when they read a page back.
    fn gid_of(ch: char) -> u16 {
        match ch {
            '\u{20}'..='\u{7e}' => ch as u16 - 29,
            '中' => 2,
            _ => 0,
        }
    }

    /// One closed outline. Its shape is a monotone spike, not a square: what a test needs from
    /// a glyph is bytes that parse, and a negative delta would need a wider coordinate.
    fn square() -> Vec<u8> {
        let mut g = Vec::new();
        g.extend_from_slice(&1i16.to_be_bytes());
        for v in [100i16, 100, 200, 300] {
            g.extend_from_slice(&v.to_be_bytes());
        }
        g.extend_from_slice(&3u16.to_be_bytes());
        g.extend_from_slice(&0u16.to_be_bytes());
        for _ in 0..4 {
            g.push(0x01 | 0x02 | 0x08 | 0x10);
        }
        for d in [100i16, 100, 0, 0] {
            g.push(d as u8);
        }
        for d in [100i16, 0, 200, 0] {
            g.push(d as u8);
        }
        g
    }

    /// A glyph assembled from two others, as an accented letter or a Chinese character usually is.
    /// Neither part is named by any character of the test text, which is the point: a subset that
    /// forgets them draws a letter with its pieces missing.
    fn composite(a: u16, b: u16) -> Vec<u8> {
        let mut g = Vec::new();
        g.extend_from_slice(&(-1i16).to_be_bytes());
        for v in [0i16, 0, 200, 300] {
            g.extend_from_slice(&v.to_be_bytes());
        }
        g.extend_from_slice(&(0x0001u16 | 0x0002 | 0x0020).to_be_bytes());
        g.extend_from_slice(&a.to_be_bytes());
        g.extend_from_slice(&0i16.to_be_bytes());
        g.extend_from_slice(&0i16.to_be_bytes());
        g.extend_from_slice(&(0x0001u16 | 0x0002).to_be_bytes());
        g.extend_from_slice(&b.to_be_bytes());
        g.extend_from_slice(&100i16.to_be_bytes());
        g.extend_from_slice(&0i16.to_be_bytes());
        g
    }

    /// The character map, in the format 4 subtable a face that stops at the BMP ships: three
    /// segments, each of which moves a range of code points onto a range of glyph numbers.
    fn cmap() -> Vec<u8> {
        let han = '中' as u16;
        let segs: [(u16, u16, i16); 3] = [
            (0x20, 0x7e, 3 - 0x20),
            (han, han, 2 - han as i16),
            (0xffff, 0xffff, 1),
        ];
        let n = segs.len();
        let x2 = (2 * n) as u16;
        let depth = usize::BITS - 1 - n.leading_zeros();
        let range = 2 * (1u16 << depth);
        let mut sub = Vec::new();
        sub.extend_from_slice(&4u16.to_be_bytes());
        sub.extend_from_slice(&((16 + 4 * x2 as usize) as u16).to_be_bytes());
        sub.extend_from_slice(&0u16.to_be_bytes());
        sub.extend_from_slice(&x2.to_be_bytes());
        sub.extend_from_slice(&range.to_be_bytes());
        sub.extend_from_slice(&(depth as u16).to_be_bytes());
        sub.extend_from_slice(&(x2 - range).to_be_bytes());
        for (_, e, _) in segs.iter() {
            sub.extend_from_slice(&e.to_be_bytes());
        }
        sub.extend_from_slice(&0u16.to_be_bytes());
        for (s, _, _) in segs.iter() {
            sub.extend_from_slice(&s.to_be_bytes());
        }
        for (_, _, d) in segs.iter() {
            sub.extend_from_slice(&d.to_be_bytes());
        }
        for _ in segs.iter() {
            sub.extend_from_slice(&0u16.to_be_bytes());
        }
        let mut b = Vec::new();
        b.extend_from_slice(&0u16.to_be_bytes());
        b.extend_from_slice(&1u16.to_be_bytes());
        b.extend_from_slice(&3u16.to_be_bytes());
        b.extend_from_slice(&1u16.to_be_bytes());
        b.extend_from_slice(&12u32.to_be_bytes());
        b.extend_from_slice(&sub);
        b
    }

    /// A whole font, written out by hand: a hundred glyphs at a thousand units to the em, sixty
    /// hundredths of an em apiece, one of which is a Chinese character a full em wide.
    ///
    /// This is how the parser and the subset get tested. A test that borrowed a system font and
    /// skipped when absent would prove nothing about the machine the file is opened on later,
    /// and nothing about a face whose tables are in an order nobody expected.
    fn synthetic_ttf() -> Vec<u8> {
        let mut glyphs: Vec<Vec<u8>> = (0..100).map(|_| square()).collect();
        glyphs[0] = Vec::new();
        glyphs[91] = composite(96, 97);
        let mut glyf = Vec::new();
        let mut loca = Vec::new();
        for g in &glyphs {
            loca.push(glyf.len() as u32);
            glyf.extend_from_slice(g);
        }
        loca.push(glyf.len() as u32);
        let mut loca_bytes = Vec::new();
        for o in loca {
            loca_bytes.extend_from_slice(&o.to_be_bytes());
        }
        let mut hmtx = Vec::new();
        for g in 0..100u16 {
            let a: u16 = if g == 2 { 1000 } else { 600 };
            hmtx.extend_from_slice(&a.to_be_bytes());
            hmtx.extend_from_slice(&0u16.to_be_bytes());
        }
        let mut head = vec![0u8; 54];
        head[..4].copy_from_slice(&0x0001_0000u32.to_be_bytes());
        head[4..8].copy_from_slice(&0x0001_0000u32.to_be_bytes());
        head[12..16].copy_from_slice(&0x5F0F_3CF5u32.to_be_bytes());
        head[18..20].copy_from_slice(&1000u16.to_be_bytes());
        for (at, v) in [(36usize, 0i16), (38, 0), (40, 700), (42, 800)] {
            head[at..at + 2].copy_from_slice(&v.to_be_bytes());
        }
        head[50..52].copy_from_slice(&1i16.to_be_bytes());
        let mut hhea = vec![0u8; 36];
        hhea[..4].copy_from_slice(&0x0001_0000u32.to_be_bytes());
        hhea[4..6].copy_from_slice(&800i16.to_be_bytes());
        hhea[6..8].copy_from_slice(&(-200i16).to_be_bytes());
        hhea[10..12].copy_from_slice(&600u16.to_be_bytes());
        hhea[18..20].copy_from_slice(&1i16.to_be_bytes());
        hhea[34..36].copy_from_slice(&100u16.to_be_bytes());
        let mut maxp = vec![0u8; 32];
        maxp[..4].copy_from_slice(&0x0001_0000u32.to_be_bytes());
        maxp[4..6].copy_from_slice(&100u16.to_be_bytes());
        maxp[6..8].copy_from_slice(&4u16.to_be_bytes());
        maxp[8..10].copy_from_slice(&1u16.to_be_bytes());
        maxp[10..12].copy_from_slice(&4u16.to_be_bytes());
        maxp[12..14].copy_from_slice(&1u16.to_be_bytes());
        maxp[26..28].copy_from_slice(&2u16.to_be_bytes());
        maxp[28..30].copy_from_slice(&8u16.to_be_bytes());
        sfnt(&[
            (b"cmap", &cmap()),
            (b"glyf", &glyf),
            (b"head", &head),
            (b"hhea", &hhea),
            (b"hmtx", &hmtx),
            (b"loca", &loca_bytes),
            (b"maxp", &maxp),
        ])
    }

    /// A font file out of tables, with the directory a reader looks its numbers up in.
    fn sfnt(tables: &[(&[u8; 4], &[u8])]) -> Vec<u8> {
        let n = tables.len();
        let depth = usize::BITS - 1 - n.leading_zeros();
        let range = 16 * (1usize << depth);
        let mut out = Vec::new();
        out.extend_from_slice(&0x0001_0000u32.to_be_bytes());
        out.extend_from_slice(&(n as u16).to_be_bytes());
        out.extend_from_slice(&(range as u16).to_be_bytes());
        out.extend_from_slice(&(depth as u16).to_be_bytes());
        out.extend_from_slice(&((16 * n - range) as u16).to_be_bytes());
        let mut at = 12 + 16 * n;
        let mut places = Vec::new();
        for (_, b) in tables {
            places.push(at);
            at += b.len() + (4 - b.len() % 4) % 4;
        }
        for ((t, b), p) in tables.iter().zip(&places) {
            out.extend_from_slice(&tag(t).to_be_bytes());
            out.extend_from_slice(&checksum(b).to_be_bytes());
            out.extend_from_slice(&(*p as u32).to_be_bytes());
            out.extend_from_slice(&(b.len() as u32).to_be_bytes());
        }
        for ((_, b), p) in tables.iter().zip(&places) {
            while out.len() < *p {
                out.push(0);
            }
            out.extend_from_slice(b);
            while out.len() % 4 != 0 {
                out.push(0);
            }
        }
        out
    }

    /// The face the page is set in, as a file the editor could open.
    fn synthetic() -> (tempfile::NamedTempFile, Face) {
        let f = tempfile::NamedTempFile::new().unwrap();
        std::fs::write(f.path(), synthetic_ttf()).unwrap();
        let face = Face::load(f.path()).expect("the hand-written face reads back");
        (f, face)
    }

    /// A sheet as `print --pdf` would be handed it: A4, twenty millimetres empty at the edge, type
    /// at ten points.
    fn sheet() -> Sheet<'static> {
        Sheet {
            paper: paper("A4").unwrap(),
            landscape: false,
            margin: 20.0,
            size: 10.0,
        }
    }

    /// The whole file, printed.
    fn job<'a>(lay: &'a Layout, v: &'a Vars) -> Job<'a> {
        Job {
            lay,
            v,
            from: 1,
            to: None,
            pages: None,
        }
    }

    /// A document, and the report that says what printing it cost.
    fn render(buf: &TextBuf, lay: &Layout, face: &Face) -> (Report, Vec<u8>) {
        let v = Vars::default();
        let j = job(lay, &v);
        let mut out = Vec::new();
        let rep = write(
            &mut out,
            buf,
            &j,
            &sheet(),
            face,
            &CancelToken::new(),
            &Progress::default(),
        )
        .unwrap();
        (rep, out)
    }

    /// The pages as `print::run` cuts them, which is what a test compares a rendered row against.
    fn laid_out(buf: &TextBuf, lay: &Layout, v: &Vars) -> Vec<Page> {
        let j = job(lay, v);
        let mut pages = Vec::new();
        crate::print::run(buf, &j, &CancelToken::new(), &Progress::default(), |p| {
            if !p.lines.is_empty() {
                pages.push(p.clone());
            }
            Ok(())
        })
        .unwrap();
        pages
    }

    fn find(hay: &[u8], needle: &[u8]) -> Option<usize> {
        if needle.is_empty() || hay.len() < needle.len() {
            return None;
        }
        hay.windows(needle.len()).position(|w| w == needle)
    }

    /// An object's bytes, from its number. Every object starts on a line of its own, which is what
    /// stops a search for `1 0 obj` from landing inside `11 0 obj`.
    fn object(pdf: &[u8], n: usize) -> Vec<u8> {
        let head = format!("\n{n} 0 obj\n");
        let start = find(pdf, head.as_bytes()).unwrap_or_else(|| panic!("object {n} is missing"));
        let end = find(&pdf[start..], b"endobj").unwrap() + start;
        pdf[start..end].to_vec()
    }

    /// The object a reference mentions, read out of the file.
    fn referred(pdf: &[u8], at: usize) -> usize {
        let mut n = 0usize;
        let mut i = at;
        while let Some(d @ b'0'..=b'9') = pdf.get(i) {
            n = n * 10 + usize::from(d - b'0');
            i += 1;
        }
        n
    }

    fn reference(pdf: &[u8], marker: &[u8]) -> usize {
        let at =
            find(pdf, marker).unwrap_or_else(|| panic!("no {}", String::from_utf8_lossy(marker)));
        referred(pdf, at + marker.len())
    }

    /// What is under a `stream`, taken back apart when the dictionary says it was deflated.
    fn stream(pdf: &[u8], n: usize) -> Vec<u8> {
        let body = object(pdf, n);
        let at = find(&body, b"stream\n").expect("the object holds a stream");
        let head = &body[..at];
        let end = find(&body[at..], b"\nendstream").expect("the stream ends") + at;
        let raw = body[at + 7..end].to_vec();
        if find(head, b"FlateDecode").is_some() {
            let mut out = Vec::new();
            flate2::read::ZlibDecoder::new(&raw[..])
                .read_to_end(&mut out)
                .expect("the stream deflates");
            out
        } else {
            raw
        }
    }

    /// The cross-reference table as the promises it makes: which object, at what byte.
    fn cross_reference(pdf: &[u8]) -> Vec<(usize, u64)> {
        let at = find(pdf, b"xref\n").expect("a cross-reference table") + 5;
        let line = find(&pdf[at..], b"\n").unwrap() + at;
        let size: usize = std::str::from_utf8(&pdf[at..line])
            .unwrap()
            .split_whitespace()
            .last()
            .unwrap()
            .parse()
            .unwrap();
        let mut out = Vec::with_capacity(size);
        // The first entry is the head of the free list and stands for object zero, which does not
        // exist; the rest are counted from one, as the file numbers them.
        let mut p = line + 1 + 20;
        for n in 1..size {
            assert_eq!(&pdf[p + 17..p + 18], b"n", "entry {n} is marked free");
            out.push((
                n,
                std::str::from_utf8(&pdf[p..p + 10])
                    .unwrap()
                    .parse()
                    .unwrap(),
            ));
            p += 20;
        }
        out
    }

    /// A font's table directory, for looking at what a subset kept.
    fn directory(b: &[u8]) -> Vec<(String, usize, usize)> {
        let n = usize::from(u16_at(b, 4).expect("a table count"));
        (0..n)
            .map(|i| {
                let at = 12 + 16 * i;
                (
                    ascii_tag(u32_at(b, at).unwrap()),
                    u32_at(b, at + 8).unwrap() as usize,
                    u32_at(b, at + 12).unwrap() as usize,
                )
            })
            .collect()
    }

    fn table(b: &[u8], want: &str) -> (usize, usize) {
        directory(b)
            .into_iter()
            .find(|(t, _, _)| t == want)
            .map(|(_, at, len)| (at, len))
            .unwrap_or_else(|| panic!("no {want} table in the subset"))
    }

    /// How long one glyph's outline is, which is how a test sees whether the subset kept it.
    fn glyph_len(b: &[u8], gid: usize) -> usize {
        let long = i16_at(b, table(b, "head").0 + 50).unwrap_or(0) != 0;
        let at = table(b, "loca").0;
        let read = |i: usize| -> usize {
            if long {
                u32_at(b, at + i * 4).unwrap() as usize
            } else {
                usize::from(u16_at(b, at + i * 2).unwrap()) * 2
            }
        };
        read(gid + 1) - read(gid)
    }

    /// The face read backwards. A document's own map would be circular evidence: a test has to know
    /// what a glyph means from the font it was written from.
    fn back_map(face: &Face) -> BTreeMap<u16, char> {
        let mut m = BTreeMap::new();
        let ascii = (0x20u8..=0x7e).map(|b| b as char);
        for ch in ascii.chain(std::iter::once('中')) {
            if let Some(g) = face.gid(ch) {
                m.entry(g).or_insert(ch);
            }
        }
        m
    }

    /// One byte of a literal string, taking the escapes apart: the pairs a glyph became, and
    /// nothing else.
    fn decode(array: &[u8], back: &BTreeMap<u16, char>) -> String {
        let mut row = String::new();
        let mut i = 0;
        while i < array.len() {
            if array[i] != b'(' {
                i += 1;
                continue;
            }
            i += 1;
            let mut bytes: Vec<u8> = Vec::new();
            while i < array.len() && array[i] != b')' {
                if array[i] != b'\\' {
                    bytes.push(array[i]);
                    i += 1;
                    continue;
                }
                i += 1;
                let c = array[i];
                if c.is_ascii_digit() {
                    let mut v = 0u32;
                    for _ in 0..3 {
                        if matches!(array.get(i), Some(d) if d.is_ascii_digit()) {
                            v = v * 8 + u32::from(array[i] - b'0');
                            i += 1;
                        }
                    }
                    bytes.push(v as u8);
                } else {
                    bytes.push(c);
                    i += 1;
                }
            }
            i += 1;
            for p in bytes.chunks_exact(2) {
                let g = u16::from_be_bytes([p[0], p[1]]);
                row.push(*back.get(&g).unwrap_or(&'?'));
            }
        }
        row
    }

    /// The rows of a page, as the document holds them: one `TJ` array each, in order.
    ///
    /// A literal string is stepped over whole rather than the array split at `]`, because a glyph's
    /// bytes can be `]` alone: the letter 'x' of the hand written face is `(\0])`, and a split
    /// there loses the letter and lets the rest of the row leak into the next one.
    fn printed(body: &[u8], back: &BTreeMap<u16, char>) -> Vec<String> {
        let mut out = Vec::new();
        let mut i = 0;
        while i < body.len() {
            if body[i] != b'[' {
                i += 1;
                continue;
            }
            let open = i;
            i += 1;
            while i < body.len() && body[i] != b']' {
                if body[i] == b'(' {
                    i += 1;
                    while i < body.len() && body[i] != b')' {
                        i += if body[i] == b'\\' { 2 } else { 1 };
                    }
                    if i < body.len() {
                        i += 1;
                    }
                } else {
                    i += 1;
                }
            }
            out.push(decode(&body[open..i], back));
            i += 1;
        }
        out
    }

    /// A font this machine actually has, for the tests that can only be believed on a real face.
    fn real_face() -> Option<(PathBuf, Face)> {
        for name in CANDIDATES {
            let path = PathBuf::from(name);
            if let Some(face) = Face::faces(&path).into_iter().next() {
                return Some((path, face));
            }
        }
        None
    }

    #[test]
    fn the_hand_written_face_answers_the_questions_the_page_asks_it() {
        let (_f, face) = synthetic();
        assert_eq!(face.units_per_em, 1000);
        assert!(face.has('A') && face.has('中') && face.has(' '));
        assert!(!face.has('\u{1d5a1}'), "the face stops at the BMP");
        // A place is the wider of a letter at 0.6 em and half a Chinese character at 1 em.
        assert_eq!(face.cell, 600);
        let (cell, row) = face.metrics(10.0);
        let em = 10.0 * 25.4 / 72.0;
        assert!((cell - 0.6 * em).abs() < 1e-9, "{cell} against {em}");
        assert!((row - 1.4 * em).abs() < 1e-9, "{row}");
        assert_eq!(face.advances[usize::from(gid_of('A'))], 600);
        assert_eq!(face.advances[usize::from(gid_of('中'))], 1000);
    }

    #[test]
    fn a_face_that_is_not_true_type_is_refused_by_name_and_not_by_a_panic() {
        let f = tempfile::NamedTempFile::new().unwrap();
        std::fs::write(f.path(), b"not a font at all, not even close to one").unwrap();
        let e = Face::load(f.path()).expect_err("junk is not a face");
        assert!(e.to_string().contains("signature"), "{e}");
        // An OpenType face with PostScript curves has the right header and no outlines to embed.
        let mut otf = synthetic_ttf();
        otf[..4].copy_from_slice(b"OTTO");
        std::fs::write(f.path(), &otf).unwrap();
        let e = Face::load(f.path()).expect_err("CFF is not embeddable here");
        assert!(e.to_string().contains("CFF"), "{e}");
        let g = tempfile::NamedTempFile::new().unwrap();
        std::fs::write(g.path(), b"\0\x01\0\0").unwrap();
        assert!(Face::load(g.path()).is_err(), "a header is not a font");
    }

    #[test]
    fn a_pdf_begins_with_a_header_and_points_at_every_object_it_promised() {
        let (_f, buf) = buf_with(b"first\nsecond\n");
        let (_ff, face) = synthetic();
        let lay = Layout {
            cols: 40,
            rows: 8,
            ..Default::default()
        };
        let (rep, pdf) = render(&buf, &lay, &face);
        assert!(pdf.starts_with(b"%PDF-1."), "the header comes first");
        assert!(
            String::from_utf8_lossy(&pdf).trim_end().ends_with("%%EOF"),
            "the file ends where a reader stops"
        );
        let entries = cross_reference(&pdf);
        // One page is a catalog, a page tree, the page, its content, the font and its two parts,
        // the file of outlines, the map back to text, and the document's own description.
        assert_eq!(entries.len(), rep.pages * 2 + 8, "one per object");
        // The classic mistake is an offset that is one byte shy of the object it names.
        for (n, at) in &entries {
            let want = format!("{n} 0 obj");
            let start = usize::try_from(*at).unwrap();
            assert!(
                pdf.get(start..start + want.len())
                    .is_some_and(|b| b == want.as_bytes()),
                "object {n} is not where {at} says it is: {:?}",
                String::from_utf8_lossy(&pdf[start..(start + 12).min(pdf.len())])
            );
        }
        let startxref = find(&pdf, b"startxref\n").unwrap();
        let claimed: u64 = std::str::from_utf8(&pdf[startxref + 10..])
            .unwrap()
            .split_whitespace()
            .next()
            .unwrap()
            .parse()
            .unwrap();
        assert!(pdf[usize::try_from(claimed).unwrap()..].starts_with(b"xref\n"));
    }

    #[test]
    fn every_page_of_the_document_is_counted_once_and_agrees_with_the_text_sheet() {
        let (_f, buf) = buf_with(b"1\n2\n3\n4\n5\n");
        let (_ff, face) = synthetic();
        let lay = Layout {
            cols: 20,
            rows: 2,
            ..Default::default()
        };
        let (rep, pdf) = render(&buf, &lay, &face);
        assert_eq!(rep.pages, 3);
        // The catalog says where the page tree is, and the tree says how many leaves it has.
        let pages = reference(&pdf, b"/Pages ");
        let dict = String::from_utf8_lossy(&object(&pdf, pages)).to_string();
        let at = find(dict.as_bytes(), b"/Count ").unwrap() + 7;
        assert_eq!(referred(dict.as_bytes(), at), 3, "{dict}");
        let counted = find_all(&pdf, b"/Type /Page ");
        assert_eq!(counted, 3, "the kid count and the page objects agree");
        assert_eq!(counted, rep.pages);
        // The text sheet, counted the way a spooler would: form feeds, plus the sheet they divide.
        let v = Vars::default();
        let j = job(&lay, &v);
        let mut text = Vec::new();
        let n = crate::print::write_text(
            &buf,
            &j,
            &CancelToken::new(),
            &Progress::default(),
            &mut text,
        )
        .unwrap();
        let feeds = text.iter().filter(|&&c| c == 0x0c).count();
        assert_eq!((n, feeds + 1), (rep.pages, rep.pages));
        // And the pass that measures the file before it is printed says the same number.
        let (m, lines) =
            crate::print::measure(&buf, &lay, &CancelToken::new(), &Progress::default()).unwrap();
        assert_eq!((m, lines), (rep.pages, 5));
    }

    /// How often `needle` appears, which is how a test counts objects without a parser of its own.
    fn find_all(hay: &[u8], needle: &[u8]) -> usize {
        if needle.is_empty() || hay.len() < needle.len() {
            return 0;
        }
        (0..=hay.len() - needle.len())
            .filter(|&i| &hay[i..i + needle.len()] == needle)
            .count()
    }

    #[test]
    fn the_embedded_face_is_a_true_type_font_carrying_every_glyph_the_page_needs() {
        // The composite letter makes this test worth having: '}' and '~' draw it and neither
        // appears in the text, so only the closure over component references can put them in.
        let (_f, buf) = buf_with("A x \u{4e2d}\n".as_bytes());
        let (_ff, face) = synthetic();
        let lay = Layout {
            cols: 40,
            rows: 8,
            ..Default::default()
        };
        let (_, pdf) = render(&buf, &lay, &face);
        let file = reference(&pdf, b"/FontFile2 ");
        let desc = object(&pdf, file);
        assert!(
            String::from_utf8_lossy(&desc).contains("/Length1 "),
            "a reader needs the size before it inflates"
        );
        let raw = stream(&pdf, file);
        assert!(
            raw.starts_with(b"\0\x01\0\0"),
            "the face is TrueType, not CFF"
        );
        assert_eq!(directory(&raw).len(), 6);
        for want in ["glyf", "loca", "head", "hhea", "maxp", "hmtx"] {
            assert!(table(&raw, want).1 > 0, "{want} is missing from the subset");
        }
        let (at, _) = table(&raw, "maxp");
        let num = usize::from(u16_at(&raw, at + 4).unwrap());
        // The letter used is 91, its parts are 96 and 97, and a subset that keeps the numbers it
        // found has to run one past the largest of them.
        assert_eq!(num, 98, "the subset runs to the highest glyph it kept");
        assert!(num > usize::from(gid_of('A')) && num > usize::from(gid_of('中')));
        let (_, len) = table(&raw, "loca");
        assert_eq!(len, 4 * (num + 1), "one offset more than there are glyphs");
        assert_eq!(i16_at(&raw, table(&raw, "head").0 + 50).unwrap(), 1);
        assert_eq!(u32_at(&raw, table(&raw, "head").0 + 8).unwrap(), 0);
        // What the text used, and what it is built from, are in. Anything else is not.
        assert!(glyph_len(&raw, usize::from(gid_of('A'))) > 0);
        assert!(glyph_len(&raw, 96) > 0 && glyph_len(&raw, 97) > 0);
        assert_eq!(
            glyph_len(&raw, usize::from(gid_of('q'))),
            0,
            "no character asked"
        );
        assert_eq!(glyph_len(&raw, 0), 0, ".notdef is not copied");
        let (at, _) = table(&raw, "hmtx");
        assert_eq!(
            u16_at(&raw, at + 8).unwrap(),
            1000,
            "the Chinese glyph keeps its width"
        );
        assert_eq!(u16_at(&raw, at + 4).unwrap(), 600);
    }

    #[test]
    fn a_composite_glyph_carries_the_parts_it_is_built_from() {
        let (_ff, face) = synthetic();
        let keep = face.closure(&[gid_of('x')]);
        assert!(keep[usize::from(gid_of('x'))]);
        assert!(
            keep[96] && keep[97],
            "the parts of a composite are needed too"
        );
        assert!(keep[0], ".notdef travels with every face");
        assert!(!keep[84], "a glyph nothing reached is left behind");
        // A face that points at itself cannot be walked forever.
        let cyclic = face.components(usize::from(gid_of('x')));
        assert_eq!(cyclic, vec![96, 97]);
    }

    #[test]
    fn the_tounicode_map_hands_a_reader_the_characters_back() {
        let (_f, buf) = buf_with("\u{4e2d}\u{56fd} \u{4e2d}\n".as_bytes());
        let (_ff, face) = synthetic();
        let lay = Layout {
            cols: 40,
            rows: 8,
            ..Default::default()
        };
        let (rep, pdf) = render(&buf, &lay, &face);
        assert_eq!(rep.missing, 1, "only the character the face lacks");
        let touser = reference(&pdf, b"/ToUnicode ");
        let map = String::from_utf8_lossy(&stream(&pdf, touser)).to_string();
        assert!(map.contains("begincmap"), "{map}");
        assert!(map.contains("beginbfchar") && map.contains("endbfchar"));
        assert!(map.contains("<4E2D>"), "the Han character is in the map");
        assert!(map.contains("<0000> <FFFF>"), "the code space is declared");
        // The document also says what it is, which is what a file manager shows.
        let info = reference(&pdf, b"/Info ");
        let meta = String::from_utf8_lossy(&object(&pdf, info)).to_string();
        assert!(meta.contains("/Producer (Verilume)"), "{meta}");
    }

    #[test]
    fn a_chinese_row_comes_back_as_the_row_the_engine_laid_out() {
        let (_f, buf) = buf_with("\u{4e2d}\u{56fd} report\nA x 12\n".as_bytes());
        let (_ff, face) = synthetic();
        let lay = Layout {
            cols: 40,
            rows: 8,
            ..Default::default()
        };
        let (_, pdf) = render(&buf, &lay, &face);
        // Page objects come before their content, so the first `/Contents` is the first sheet.
        let body = stream(&pdf, reference(&pdf, b"/Contents "));
        let rows = printed(&body, &back_map(&face));
        let v = Vars::default();
        let want: Vec<String> = laid_out(&buf, &lay, &v)
            .swap_remove(0)
            .lines
            .into_iter()
            .filter(|l| !l.is_empty())
            .collect();
        assert_eq!(rows.len(), want.len(), "{rows:?} against {want:?}");
        assert_eq!(rows[1], want[1], "an ASCII row round-trips");
        // The second character of the first row is one the face has no glyph for, so it is drawn as
        // a box rather than as a letter: everything the face can draw has to have survived.
        let kept: String = want[0].chars().filter(|c| face.gid(*c).is_some()).collect();
        assert_eq!(rows[0], kept, "CJK is not silently turned into a box");
        assert!(rows[0].contains('中'), "{:?}", rows[0]);
        assert!(
            !kept.contains('国'),
            "the sample needs the gap to prove anything"
        );
    }

    #[test]
    fn the_header_and_the_footer_are_rows_of_the_page_too() {
        let (_f, buf) = buf_with(b"a\nb\nc\n");
        let (_ff, face) = synthetic();
        let lay = Layout {
            cols: 24,
            rows: 2,
            gutter: gutter(3),
            header: Some("{file}\tno \u{4e2d}".into()),
            footer: Some("page {page}".into()),
            ..Default::default()
        };
        let v = Vars {
            file: "log.txt".into(),
            ..Default::default()
        };
        let (rep, pdf) = render_with(&buf, &lay, &face, &v);
        assert_eq!(rep.pages, 2);
        let pages = laid_out(&buf, &lay, &v);
        let body = stream(&pdf, reference(&pdf, b"/Contents "));
        let rows = printed(&body, &back_map(&face));
        assert_eq!(rows[0], pages[0].lines[0], "the band is printed");
        assert!(rows[0].contains("log.txt"), "{:?}", rows[0]);
        let last = pages[0].lines.iter().rev().find(|l| !l.is_empty()).unwrap();
        assert_eq!(rows.last().unwrap(), last, "and so is the page number");
        // The gutter's line numbers are ordinary cells, so they are in the row as laid out.
        assert!(rows[1].starts_with("  1 a"), "{:?}", rows[1]);
    }

    /// A document written with the words the bands ask for, which `render` keeps plain.
    fn render_with(buf: &TextBuf, lay: &Layout, face: &Face, v: &Vars) -> (Report, Vec<u8>) {
        let j = job(lay, v);
        let mut out = Vec::new();
        let rep = write(
            &mut out,
            buf,
            &j,
            &sheet(),
            face,
            &CancelToken::new(),
            &Progress::default(),
        )
        .unwrap();
        (rep, out)
    }

    #[test]
    fn a_character_the_face_lacks_costs_a_box_and_a_count_not_a_panic() {
        let (_f, buf) = buf_with("A \u{1d5a1}b \u{1d5a1}\n".as_bytes());
        let (_ff, face) = synthetic();
        let lay = Layout {
            cols: 40,
            rows: 8,
            ..Default::default()
        };
        let (rep, pdf) = render(&buf, &lay, &face);
        assert_eq!(rep.missing, 2, "both of them, and neither silently");
        assert_eq!(rep.pages, 1);
        let body = stream(&pdf, reference(&pdf, b"/Contents "));
        let text = String::from_utf8_lossy(&body).to_string();
        assert_eq!(find_all(body.as_slice(), b" re"), 2, "{text}");
        assert!(text.contains("0.6 w"), "the boxes are stroked");
        // A missing glyph is not put in the font's map, because it is not in the font at all.
        let map =
            String::from_utf8_lossy(&stream(&pdf, reference(&pdf, b"/ToUnicode "))).to_string();
        assert!(!map.contains(&format!("<{:04X}>", 0x1d5a1)), "{map}");
        let rows = printed(&body, &back_map(&face));
        // The space before the second box is a letter the face has, so it prints; the box is not
        // a glyph at all and leaves nothing for a reader to copy out.
        assert_eq!(rows[0], "A b ", "the letters around it still arrive");
    }

    #[test]
    fn an_empty_file_is_still_a_sheet_a_reader_can_open() {
        let (_f, buf) = buf_with(b"");
        let (_ff, face) = synthetic();
        let lay = Layout::default();
        let (rep, pdf) = render(&buf, &lay, &face);
        assert_eq!((rep.pages, rep.missing), (1, 0));
        assert!(pdf.starts_with(b"%PDF-1.7"));
        assert_eq!(find_all(&pdf, b"/Type /Page "), 1);
        assert_eq!(
            cross_reference(&pdf).len(),
            10,
            "ten objects, and no eleventh"
        );
        let body = stream(&pdf, reference(&pdf, b"/Contents "));
        assert_eq!(String::from_utf8_lossy(&body).trim(), "q\nQ");
        let page = object(&pdf, 3);
        assert!(
            String::from_utf8_lossy(&page).contains("/MediaBox [0 0 595.276 841.89]"),
            "{page:?}"
        );
    }

    #[test]
    fn a_page_is_placed_by_the_sheet_it_was_given() {
        let (_f, buf) = buf_with(b"wide\n");
        let (_ff, face) = synthetic();
        let lay = Layout {
            cols: 40,
            rows: 8,
            ..Default::default()
        };
        let v = Vars::default();
        let j = job(&lay, &v);
        let turn = Sheet {
            landscape: true,
            ..sheet()
        };
        let mut out = Vec::new();
        write(
            &mut out,
            &buf,
            &j,
            &turn,
            &face,
            &CancelToken::new(),
            &Progress::default(),
        )
        .unwrap();
        let page = String::from_utf8_lossy(&object(&out, 3)).to_string();
        assert!(
            page.contains("/MediaBox [0 0 841.89 595.276]"),
            "the sheet turned the other way: {page}"
        );
        // A row stands on a baseline that leaves its descender inside the margin it was given.
        let body = stream(&out, reference(&out, b"/Contents "));
        let at = find(&body, b"Tm [").expect("a text matrix");
        let before = String::from_utf8_lossy(&body[..at]).to_string();
        let y: f64 = before
            .split_whitespace()
            .next_back()
            .expect("a baseline")
            .parse()
            .unwrap();
        let top = 595.276 - 56.693;
        assert!(y < top, "the first baseline is below the margin: {y}");
        assert!(
            y > top - 14.0,
            "and within one row of it, so nothing is clipped: {y}"
        );
    }

    #[test]
    fn numbers_are_written_as_a_reader_of_the_file_would_type_them() {
        assert_eq!(num(12.0), "12");
        assert_eq!(num(12.5), "12.5");
        assert_eq!(num(0.0), "0");
        assert_eq!(num(-0.0004), "0", "a negative zero is not a coordinate");
        assert_eq!(num(-12.3456), "-12.346");
        assert_eq!(num(1.0 / 3.0), "0.333");
    }

    #[test]
    fn a_real_face_on_this_machine_sets_type_within_the_room_a_line_has() {
        let Some((name, face)) = real_face() else {
            eprintln!("no TrueType font installed, so there is nothing to measure");
            return;
        };
        let (cell, row) = face.metrics(10.0);
        let em = 10.0 * 25.4 / 72.0;
        let sheet = sheet();
        let (want_cols, want_rows) = sheet.fit(0);
        let (cols, rows) = crate::print::fit_mm(sheet.paper, false, 20.0, cell, row, 0);
        assert!(
            cell / em > 0.3 && cell / em < 1.05,
            "{}: a place of {} is {} em, which no printed grid is set at",
            name.display(),
            cell,
            cell / em
        );
        // The promise the grid rests on, stated against the face itself rather than a range: no
        // letter is wider than the room it is given, or the next one is drawn across it. A serif
        // Roman capital is nearly a whole em, which is why a page of Songti holds fewer places than
        // a page of Menlo at the same size, and says so instead of crowding.
        for ch in "MWmx@A0中".chars() {
            let Some(g) = face.gid(ch) else { continue };
            let adv = f64::from(face.advances[usize::from(g)]) / f64::from(face.units_per_em);
            let places = f64::from(rows::char_cells(ch).max(1));
            assert!(
                adv / places <= cell / em + 1e-9,
                "{}: {} takes {adv} em and a place is {}",
                name.display(),
                ch,
                cell / em
            );
        }
        assert!(
            (row - 1.4 * em).abs() < 1e-9,
            "{}: a row stands {} mm, not 1.4 em",
            name.display(),
            row
        );
        assert!(face.has('A'), "{}: no Latin at all", name.display());
        if face.monospaced() && (cell / em - 0.6).abs() < 0.05 {
            // A face that is what `print::fit` assumes gives the page it would have given anyway.
            assert!(
                (cols as i64 - want_cols as i64).abs() <= 3,
                "{}: {} places against the {} a 0.6 em sheet found",
                name.display(),
                cols,
                want_cols
            );
            assert!(
                (rows as i64 - want_rows as i64).abs() <= 1,
                "{}: {} rows against {}",
                name.display(),
                rows,
                want_rows
            );
        } else {
            assert!(cols > 20 && rows > 20, "{}: {cols}x{rows}", name.display());
        }
    }

    #[test]
    fn a_real_face_prints_a_document_a_reader_can_open() {
        let Some((name, face)) = real_face() else {
            eprintln!("no TrueType font installed, so there is nothing to print");
            return;
        };
        let text = "header 1\u{4e2d}\n".to_string();
        let (_f, buf) = buf_with(text.as_bytes());
        // The columns the face itself asks for, which is what the command passes when no `--cols`
        // overrides it: a sheet tighter than the type is the one case where letters may crowd.
        let (cell, row) = face.metrics(sheet().size);
        let (cols, rows) = crate::print::fit_mm(sheet().paper, false, 20.0, cell, row, 0);
        let lay = Layout {
            cols,
            rows,
            ..Default::default()
        };
        let (rep, pdf) = render(&buf, &lay, &face);
        let gaps = usize::from(!face.has('中'));
        assert_eq!((rep.pages, rep.missing), (1, gaps), "{}", name.display());
        assert!(!rep.tight, "{} crowded {cols} places", name.display());
        assert_eq!(cross_reference(&pdf).len(), rep.pages * 2 + 8);
        for (n, at) in cross_reference(&pdf) {
            let start = usize::try_from(at).unwrap();
            assert!(
                pdf[start..].starts_with(format!("{n} 0 obj").as_bytes()),
                "{n} is misplaced by {}",
                pdf[start]
            );
        }
        let raw = stream(&pdf, reference(&pdf, b"/FontFile2 "));
        assert!(raw.starts_with(b"\0\x01\0\0"), "{}", name.display());
        let rows = printed(
            &stream(&pdf, reference(&pdf, b"/Contents ")),
            &back_map(&face),
        );
        if face.has('中') {
            assert!(
                rows.iter().any(|r| r.contains('中')),
                "the Chinese came back as: {rows:?}"
            );
        }
    }

    #[test]
    fn a_collection_is_read_face_by_face() {
        let Some((name, _)) = real_face() else {
            eprintln!("no font installed to open as a collection");
            return;
        };
        let faces = Face::faces(&name);
        assert!(!faces.is_empty(), "{} opened as nothing", name.display());
        assert!(Face::read(&name, 0).is_ok(), "{}", name.display());
        // A collection answers for the faces it holds and says so for the ones it does not.
        let head = std::fs::read(&name).unwrap();
        if u32_at(&head, 0) == Some(tag(b"ttcf")) {
            let e = Face::read(&name, 1000).expect_err("a face the collection does not have");
            assert!(e.to_string().contains("faces"), "{e}");
        }
    }

    /// Two pages of a real font, mixed scripts, with the bands on: written out so that `qpdf`,
    /// `pdftotext` and Ghostscript can say whether the document is what it claims to be. Run with
    /// `cargo test --lib pdf:: -- --ignored`, and delete `data/tmp/pdf-smoke.pdf` afterwards.
    #[test]
    #[ignore]
    fn a_two_page_pdf_of_a_real_face_is_written_for_the_outside_tools_to_judge() {
        let path = system_font().expect("a font with Chinese in it, or a monospaced one");
        let face = Face::load(&path).unwrap();
        let mut text = String::new();
        for i in 1..=20 {
            text.push_str(&format!(
                "row {i:02}: \u{4e2d}\u{6587}\u{62a5}\u{544a} \u{7b2c}{i}\u{9875} log line\n"
            ));
        }
        let (_f, buf) = buf_with(text.as_bytes());
        // Columns the face's own width gives, rows cut short so the sample is two pages of it: the
        // point of the file is that the outside tools judge a sheet as wide as its type, not one
        // tightened until the letters lay on top of each other.
        let (cell, row) = face.metrics(sheet().size);
        let (cols, _) = crate::print::fit_mm(sheet().paper, false, 20.0, cell, row, 4);
        let lay = Layout {
            cols,
            rows: 12,
            gutter: gutter(30),
            header: Some("{file}\t\u{4e2d}\u{6587}\t{date}".into()),
            footer: Some("page {page} of {pages}".into()),
            ..Default::default()
        };
        let v = Vars {
            file: "smoke.txt".into(),
            date: "2026-12-22".into(),
            time: "04:10".into(),
        };
        let (m, _) =
            crate::print::measure(&buf, &lay, &CancelToken::new(), &Progress::default()).unwrap();
        let mut j = job(&lay, &v);
        j.pages = Some(m);
        let mut out = Vec::new();
        let rep = write(
            &mut out,
            &buf,
            &j,
            &sheet(),
            &face,
            &CancelToken::new(),
            &Progress::default(),
        )
        .unwrap();
        std::fs::create_dir_all("data/tmp").unwrap();
        std::fs::write("data/tmp/pdf-smoke.pdf", &out).unwrap();
        eprintln!(
            "{}: {} pages, {} missing, {} bytes",
            path.display(),
            rep.pages,
            rep.missing,
            out.len()
        );
        assert_eq!(rep.pages, m);
        assert_eq!(rep.pages, 2, "twelve rows less the bands take two sheets");
        assert_eq!(rep.missing, 0, "the chosen face carries the sample");
        assert!(!rep.tight, "{} crowded {cols} places", path.display());
    }
}
