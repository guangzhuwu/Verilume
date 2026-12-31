//! View → Font…: the monospace font of the text, chosen from the fonts installed on the system
//! or any font file. The built-in font stays as the fallback for characters the chosen font
//! lacks.
//!
//! The built-in fonts have no Arabic, Hindi, Thai, Korean… When the text, or a file name the
//! interface shows, has a character no loaded font has, a system font that has it is looked for
//! on a worker and added behind the others, so the startup reads no big font files.

use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, OnceLock};

use skrifa::instance::{LocationRef, Size};
use skrifa::MetadataProvider;

use super::i18n::{tr, trf};
use super::VerilumeApp;

#[derive(Default)]
pub struct FontsUi {
    pub open: bool,
    /// Monospace fonts found on the system (name, file), scanned when the window opens.
    found: Option<Vec<(String, PathBuf)>>,
    pub error: Option<String>,
    /// The chosen font is not monospaced.
    pub proportional: bool,
}

/// Font files whose names say they are monospaced.
const MONO_HINTS: &[&str] = &[
    "mono",
    "code",
    "consol",
    "hack",
    "iosevka",
    "inconsolata",
    "menlo",
    "monaco",
    "courier",
    "fixed",
    "terminal",
];
/// Exact names of monospaced fonts that ship with Windows.
const WINDOWS_MONO: &[(&str, &str)] = &[
    ("consola.ttf", "Consolas"),
    ("cour.ttf", "Courier New"),
    ("lucon.ttf", "Lucida Console"),
];
/// Styles other than regular.
const STYLES: &[&str] = &[
    "bold",
    "italic",
    "oblique",
    "light",
    "thin",
    "black",
    "medium",
    "semibold",
    "heavy",
    "extra",
    "condensed",
    "nerd",
    "propo",
];

fn font_dirs() -> Vec<(PathBuf, usize)> {
    let env = |k: &str| std::env::var_os(k).map(PathBuf::from);
    let mut v = Vec::new();
    if cfg!(windows) {
        v.extend(env("WINDIR").map(|w| (w.join("Fonts"), 0)));
        v.extend(
            env("LOCALAPPDATA").map(|l| (l.join("Microsoft").join("Windows").join("Fonts"), 0)),
        );
    } else if cfg!(target_os = "macos") {
        v.push((PathBuf::from("/System/Library/Fonts"), 1));
        v.push((PathBuf::from("/Library/Fonts"), 1));
        v.extend(env("HOME").map(|h| (h.join("Library").join("Fonts"), 1)));
    } else {
        v.push((PathBuf::from("/usr/share/fonts"), 4));
        v.push((PathBuf::from("/usr/local/share/fonts"), 4));
        v.extend(env("HOME").map(|h| (h.join(".local").join("share").join("fonts"), 4)));
        v.extend(env("HOME").map(|h| (h.join(".fonts"), 4)));
    }
    v
}

/// "JetBrainsMono-Regular" → "JetBrains Mono".
fn display_name(stem: &str) -> String {
    let base = stem
        .trim_end_matches("-Regular")
        .trim_end_matches("_Regular")
        .trim_end_matches("-R")
        .replace(['-', '_'], " ");
    let mut out = String::new();
    let chars: Vec<char> = base.chars().collect();
    for (i, &c) in chars.iter().enumerate() {
        if i > 0 && c.is_uppercase() && chars[i - 1].is_lowercase() {
            out.push(' ');
        }
        out.push(c);
    }
    out
}

/// The regular monospace fonts in the usual font folders.
pub fn system_fonts() -> Vec<(String, PathBuf)> {
    fn walk(dir: &Path, depth: usize, out: &mut Vec<(String, PathBuf)>) {
        let Ok(rd) = std::fs::read_dir(dir) else {
            return;
        };
        for e in rd.flatten() {
            let p = e.path();
            if p.is_dir() {
                if depth > 0 {
                    walk(&p, depth - 1, out);
                }
                continue;
            }
            let file = p
                .file_name()
                .map(|n| n.to_string_lossy().to_lowercase())
                .unwrap_or_default();
            if !(file.ends_with(".ttf") || file.ends_with(".otf") || file.ends_with(".ttc")) {
                continue;
            }
            if let Some((_, name)) = WINDOWS_MONO.iter().find(|(f, _)| *f == file) {
                out.push((name.to_string(), p));
                continue;
            }
            let stem = p
                .file_stem()
                .map(|s| s.to_string_lossy().into_owned())
                .unwrap_or_default();
            let low = stem.to_lowercase();
            if MONO_HINTS.iter().any(|h| low.contains(h)) && !STYLES.iter().any(|s| low.contains(s))
            {
                out.push((display_name(&stem), p));
            }
        }
    }
    let mut out = Vec::new();
    for (dir, depth) in font_dirs() {
        walk(&dir, depth, &mut out);
    }
    out.sort_by_key(|a| a.0.to_lowercase());
    out.dedup_by(|a, b| a.0 == b.0);
    out
}

/// Checks that egui can use the font (it panics on files it cannot parse) and whether it is
/// monospaced.
pub fn check_font(bytes: &[u8]) -> Result<bool, String> {
    let font = skrifa::FontRef::from_index(bytes, 0)
        .map_err(|e| trf("Not a usable font file: {e}", &[("e", &e.to_string())]))?;
    let charmap = font.charmap();
    let (Some(i), Some(m)) = (charmap.map('i'), charmap.map('M')) else {
        return Err(tr("The font has no Latin letters.").into());
    };
    let metrics = font.glyph_metrics(Size::unscaled(), LocationRef::default());
    Ok(metrics.advance_width(i) == metrics.advance_width(m))
}

/// Fonts with Chinese characters that come with the system, best first. The thin one of a system
/// is last: at interface sizes it reads as a smudge.
const CJK_FONTS: &[&str] = &[
    "msyh.ttc",
    "msyh.ttf",
    "Deng.ttf",
    "simhei.ttf",
    "simsun.ttc",
    "/System/Library/Fonts/PingFang.ttc",
    "/System/Library/Fonts/Hiragino Sans GB.ttc",
    "/System/Library/Fonts/STHeiti Medium.ttc",
    "/System/Library/Fonts/STHeiti Light.ttc",
    "/usr/share/fonts/opentype/noto/NotoSansCJK-Regular.ttc",
    "/usr/share/fonts/noto-cjk/NotoSansCJK-Regular.ttc",
    "/usr/share/fonts/google-noto-cjk/NotoSansCJK-Regular.ttc",
    "/usr/share/fonts/truetype/wqy/wqy-microhei.ttc",
    "/usr/share/fonts/wenquanyi/wqy-microhei/wqy-microhei.ttc",
    "/usr/share/fonts/truetype/droid/DroidSansFallbackFull.ttf",
];

/// System fonts with the characters of other scripts, in the order they are tried: names in
/// the Windows font folder, or macOS and Linux paths. The fonts in the usual font folders come
/// after them.
const FALLBACK_FONTS: &[&str] = &[
    // Latin beyond the built-in fonts (Vietnamese), Greek, Cyrillic, Arabic, Hebrew, Georgian,
    // Armenian.
    "segoeui.ttf",
    // Devanagari, Bengali, Tamil, Telugu, Gujarati, Gurmukhi, Kannada, Malayalam, Odia, Sinhala.
    "Nirmala.ttc",
    // Thai, Lao, Khmer.
    "LeelawUI.ttf",
    // Symbols, braille, mathematical letters, circled numbers.
    "seguisym.ttf",
    // Chinese, Korean, Japanese.
    "msyh.ttc",
    "simsun.ttc",
    "malgun.ttf",
    "YuGothR.ttc",
    "msgothic.ttc",
    // Ethiopic and N'Ko, Cherokee and Canadian syllabics, Tibetan, Mongolian, Myanmar, Thaana,
    // Syriac and historic scripts, Yi, Tai Le, New Tai Lue, Phags-pa, Javanese.
    "ebrima.ttf",
    "gadugi.ttf",
    "himalaya.ttf",
    "monbaiti.ttf",
    "mmrtext.ttf",
    "mvboli.ttf",
    "seguihis.ttf",
    "msyi.ttf",
    "taile.ttf",
    "ntailu.ttf",
    "phagspa.ttf",
    "javatext.ttf",
    "arial.ttf",
    "sylfaen.ttf",
    "/System/Library/Fonts/PingFang.ttc",
    "/System/Library/Fonts/Hiragino Sans GB.ttc",
    "/System/Library/Fonts/STHeiti Medium.ttc",
    "/System/Library/Fonts/STHeiti Light.ttc",
    "/System/Library/Fonts/AppleSDGothicNeo.ttc",
    // Wide and soft at interface sizes, so after the screen fonts of the same scripts; still the
    // one with the widest coverage on a Mac that has nothing else.
    "/System/Library/Fonts/Supplemental/Arial Unicode.ttf",
    "/usr/share/fonts/opentype/noto/NotoSansCJK-Regular.ttc",
    "/usr/share/fonts/noto-cjk/NotoSansCJK-Regular.ttc",
    "/usr/share/fonts/google-noto-cjk/NotoSansCJK-Regular.ttc",
];

/// Fonts tried first for Japanese text (kana in sight), so its kanji take Japanese shapes.
const JAPANESE_FONTS: &[&str] = &[
    "YuGothR.ttc",
    "msgothic.ttc",
    "/System/Library/Fonts/ヒラギノ角ゴシック W3.ttc",
];

/// System fonts added so far for characters the other fonts lack, in the order they are tried.
static FALLBACKS: Mutex<Vec<(PathBuf, Arc<egui::FontData>)>> = Mutex::new(Vec::new());
/// A fallback was added since the fonts were last applied.
static FALLBACKS_CHANGED: AtomicBool = AtomicBool::new(false);

struct Lookup {
    /// Characters waiting for the worker.
    queue: Vec<char>,
    /// Characters asked for already (found or not).
    asked: Option<HashSet<char>>,
    /// Characters no system font had.
    misses: usize,
    running: bool,
}

static LOOKUP: Mutex<Lookup> = Mutex::new(Lookup {
    queue: Vec::new(),
    asked: None,
    misses: 0,
    running: false,
});

fn font_path(name: &str) -> Option<PathBuf> {
    if name.starts_with('/') {
        return Some(PathBuf::from(name));
    }
    std::env::var_os("WINDIR").map(|w| PathBuf::from(w).join("Fonts").join(name))
}

/// Reads the font at `path` if egui can use it (it stops on a font it cannot read) and it has
/// `ch`.
fn read_font_with(path: &Path, ch: char) -> Option<Vec<u8>> {
    let bytes = std::fs::read(path).ok()?;
    skrifa::FontRef::from_index(&bytes, 0)
        .ok()?
        .charmap()
        .map(ch)?;
    Some(bytes)
}

/// True if one of the fallbacks added so far has `ch`.
fn fallbacks_have(ch: char) -> bool {
    FALLBACKS.lock().unwrap().iter().any(|(_, d)| {
        skrifa::FontRef::from_index(&d.font[..], d.index)
            .is_ok_and(|f| f.charmap().map(ch).is_some())
    })
}

/// How tall the ink of a Chinese, Japanese or Korean character is set against the capitals of the
/// interface font. A square script fills its em, so at the point size Latin is set at it draws
/// beside caps as a step larger: Hiragino Sans GB's 中 is 0.91 em of ink against Ubuntu Light's
/// 0.69 em capitals. A little over one cap height is where the two read as the same size.
const SQUARE_INK_VS_CAP: f32 = 1.1;

/// The vertical shape of a face, in ems, which is what a fallback is matched to the interface
/// font by. Read from the font file itself, so every font on every system gets its own numbers.
#[derive(Clone, Copy)]
struct Vertical {
    /// The line box the face asks for: ascent, descent and line gap.
    row: f32,
    /// The baseline below the top of that box.
    ascent: f32,
    /// The height of a capital's ink.
    cap: f32,
    /// How far above the baseline a capital's ink is centred.
    cap_center: f32,
    /// The height of an ideograph's ink; 0.0 when the face has no ideographs.
    square: f32,
    /// How far above the baseline that ideograph's ink is centred.
    square_center: f32,
}

impl Vertical {
    /// Measures the face at `index` of a font file. None when it cannot be read as one.
    fn read(bytes: &[u8], index: u32) -> Option<Self> {
        let face = skrifa::FontRef::from_index(bytes, index).ok()?;
        let metrics = face.metrics(Size::unscaled(), LocationRef::default());
        let upem = metrics.units_per_em.max(1) as f32;
        let glyphs = face.glyph_metrics(Size::unscaled(), LocationRef::default());
        let charmap = face.charmap();
        // What a character really draws, as opposed to what the box claims for it: its ink height
        // and how high its centre sits above the baseline.
        let ink = |c: char| {
            let id = charmap.map(c)?;
            glyphs
                .bounds(id)
                .map(|b| ((b.y_max - b.y_min) / upem, 0.5 * (b.y_max + b.y_min) / upem))
        };
        let h_ink = ink('H');
        // Faces without a cap height (Arial Unicode leaves it at zero) are measured by a capital.
        let cap = metrics
            .cap_height
            .filter(|c| *c > 0.0)
            .map(|c| c / upem)
            .or_else(|| h_ink.map(|(height, _)| height))
            .unwrap_or(0.7)
            .max(0.1);
        let cap_center = h_ink.map(|(_, center)| center).unwrap_or(cap / 2.0);
        let (square, square_center) = ['中', '日', '文', '한']
            .iter()
            .filter_map(|c| ink(*c))
            .fold((0.0, 0.0), |best, (height, center)| {
                if height > best.0 {
                    (height, center)
                } else {
                    best
                }
            });
        Some(Self {
            row: (metrics.ascent - metrics.descent + metrics.leading) / upem,
            ascent: metrics.ascent / upem,
            cap,
            cap_center,
            square,
            square_center,
        })
    }

    /// The face the interface is set in, which every fallback is matched to. Read once.
    fn interface() -> Option<Self> {
        static MEASURED: OnceLock<Option<Vertical>> = OnceLock::new();
        *MEASURED.get_or_init(|| {
            let builtin = egui::FontDefinitions::default();
            let data = builtin.font_data.get("Ubuntu-Light")?;
            Vertical::read(&data.font, data.index)
        })
    }
}

/// The tweak that sets a fallback face on the same line as the interface font and gives its
/// ideographs the same size: egui centres each face's own line box in the row
/// (`epaint`'s `galley_from_rows`), so a face asking for more room than its ink needs — Hiragino
/// Sans GB wants 1.5 em, half of it line gap — lifts its characters above the Latin beside them.
/// Shrinking the box cannot answer that (the baseline is near its middle), so the offset does,
/// with the scale taking care of the size.
fn mix(face: Vertical, reference: Vertical) -> egui::FontTweak {
    let mut tweak = egui::FontTweak::default();
    if face.square > 0.0 {
        tweak.scale = (reference.cap * SQUARE_INK_VS_CAP / face.square).clamp(0.6, 1.0);
    }
    let mut shift =
        reference.ascent - tweak.scale * (face.ascent - 0.5 * face.row) - 0.5 * reference.row;
    if face.square > 0.0 {
        // Lining up the baselines is not enough: faces put their ideographs at different heights
        // above it, so centre the ink of the square script on the ink of the Latin capitals.
        shift += face.square_center * tweak.scale - reference.cap_center;
    }
    tweak.y_offset_factor = shift / tweak.scale;
    tweak
}

/// Adds the font at `path` as a fallback (first: before the others) if it has `ch`.
fn add_fallback(path: &Path, ch: char, first: bool) -> bool {
    let Some(bytes) = read_font_with(path, ch) else {
        return false;
    };
    let mut v = FALLBACKS.lock().unwrap();
    if !v.iter().any(|(p, _)| p == path) {
        let data = egui::FontData::from_owned(bytes);
        let mixed = match (
            Vertical::interface(),
            Vertical::read(&data.font, data.index),
        ) {
            (Some(reference), Some(face)) => data.tweak(mix(face, reference)),
            _ => data,
        };
        let entry = (path.to_path_buf(), Arc::new(mixed));
        if first {
            v.insert(0, entry);
        } else {
            v.push(entry);
        }
    }
    true
}

/// Characters worth a look for a font: not ASCII, not invisible, not private-use ones (their
/// meaning depends on the font).
fn wanted(c: char) -> bool {
    !c.is_ascii()
        && !c.is_whitespace()
        && !c.is_control()
        && verilume::text::rows::char_cells(c) > 0
        && !matches!(c as u32, 0xE000..=0xF8FF | 0xFFF0..=0xFFFF | 0xF0000..=0x10FFFF)
}

fn is_kana(c: char) -> bool {
    matches!(c as u32, 0x3040..=0x30FF | 0x31F0..=0x31FF | 0xFF66..=0xFF9F)
}

/// Looks for system fonts with the characters of `text` that `font` shows as the replacement
/// glyph. Cheap when there are none; the looking is done on a worker, and the fonts found are
/// applied on a later frame (see [`refresh`]).
pub fn note_missing(ctx: &egui::Context, font: &egui::FontId, text: &str) {
    if text.is_ascii() {
        return;
    }
    // egui's `has_glyph` says no for every character of the font with the replacement glyph;
    // a missing character is one with no width.
    let missing: Vec<char> = ctx.fonts_mut(|f| {
        text.chars()
            .filter(|&c| wanted(c) && f.glyph_width(font, c) == 0.0)
            .collect()
    });
    if missing.is_empty() {
        return;
    }
    let mut l = LOOKUP.lock().unwrap();
    let asked = l.asked.get_or_insert_with(HashSet::new);
    let new: Vec<char> = missing.into_iter().filter(|&c| asked.insert(c)).collect();
    if new.is_empty() {
        return;
    }
    l.queue.extend(new);
    if !l.running {
        l.running = true;
        let ctx = ctx.clone();
        std::thread::spawn(move || find_fallbacks(&ctx));
    }
}

/// Interface text: file names in the tabs, paths, listings of files and archive members, which
/// are drawn with the body font and, unlike the text of a file, are not scanned by the view
/// that shows them. A name in a script the built-in fonts lack was a row of boxes until some
/// text in the file happened to ask for those characters.
pub fn note_ui(ui: &egui::Ui, text: &str) {
    let font = egui::TextStyle::Body.resolve(ui.style());
    note_missing(ui.ctx(), &font, text);
}

/// The worker of [`note_missing`]: for each character asked for, the first font that has it,
/// trying the list above and then the fonts in the font folders.
fn find_fallbacks(ctx: &egui::Context) {
    // Fonts are checked mapped, so a big one is read only once it is chosen.
    let mut maps: std::collections::HashMap<PathBuf, Option<memmap2::Mmap>> = Default::default();
    let mut scanned: Option<Vec<PathBuf>> = None;
    loop {
        let (batch, give_up) = {
            let mut l = LOOKUP.lock().unwrap();
            if l.queue.is_empty() {
                l.running = false;
                return;
            }
            (std::mem::take(&mut l.queue), l.misses > 200)
        };
        let japanese = batch.iter().any(|&c| is_kana(c));
        let mut added = false;
        for ch in batch {
            if fallbacks_have(ch) {
                continue;
            }
            let listed: Vec<PathBuf> = JAPANESE_FONTS
                .iter()
                .filter(|_| japanese)
                .chain(FALLBACK_FONTS)
                .filter_map(|n| font_path(n))
                .collect();
            let others = if give_up {
                &[][..]
            } else {
                scanned.get_or_insert_with(folder_fonts).as_slice()
            };
            let has = |p: &PathBuf, maps: &mut std::collections::HashMap<PathBuf, Option<memmap2::Mmap>>| {
                let map = maps.entry(p.clone()).or_insert_with(|| {
                    let file = std::fs::File::open(p).ok()?;
                    // SAFETY: font files are only read; one changed meanwhile is checked again
                    // when it is read in full.
                    unsafe { memmap2::Mmap::map(&file) }.ok()
                });
                map.as_deref().and_then(|b| skrifa::FontRef::from_index(b, 0).ok()).is_some_and(|f| f.charmap().map(ch).is_some())
            };
            match listed.iter().chain(others).find(|p| has(p, &mut maps)) {
                Some(p) => added |= add_fallback(p, ch, false),
                None => LOOKUP.lock().unwrap().misses += 1,
            }
        }
        if added {
            FALLBACKS_CHANGED.store(true, Ordering::Release);
            ctx.request_repaint();
        }
    }
}

/// The regular fonts in the usual font folders, Noto first.
fn folder_fonts() -> Vec<PathBuf> {
    fn walk(dir: &Path, depth: usize, out: &mut Vec<PathBuf>) {
        let Ok(rd) = std::fs::read_dir(dir) else {
            return;
        };
        for e in rd.flatten() {
            let p = e.path();
            if p.is_dir() {
                if depth > 0 {
                    walk(&p, depth - 1, out);
                }
                continue;
            }
            let file = p
                .file_name()
                .map(|n| n.to_string_lossy().to_lowercase())
                .unwrap_or_default();
            let stem = file.rsplit_once('.').map_or(file.as_str(), |s| s.0);
            if (file.ends_with(".ttf") || file.ends_with(".otf") || file.ends_with(".ttc"))
                && !STYLES.iter().any(|s| stem.contains(s))
            {
                out.push(p);
            }
        }
    }
    let mut out = Vec::new();
    for (dir, depth) in font_dirs() {
        walk(&dir, depth, &mut out);
    }
    out.sort_by_key(|p| {
        (
            !p.to_string_lossy().to_lowercase().contains("noto"),
            p.clone(),
        )
    });
    out
}

/// The fallbacks found since the last frame are applied (with the text's font at `path`).
pub fn refresh(ctx: &egui::Context, path: Option<&Path>) {
    if FALLBACKS_CHANGED.swap(false, Ordering::AcqRel) {
        // A text font that went missing meanwhile gives way to the built-in one.
        if apply_font(ctx, path).is_err() {
            let _ = apply_font(ctx, None);
        }
        ctx.request_repaint();
    }
}

/// The proportional faces a rendered Markdown document is set in: a text face with a real bold and
/// italic of its own, so a heading or an emphasized word is drawn with the weight it asks for rather
/// than a second stroke laid beside the first. Bundled under the OFL so the rendering reads the same
/// on every machine, whatever fonts that machine happens to have.
const MD_FACES: &[(&str, &[u8])] = &[
    (
        "md-regular",
        include_bytes!("../../assets/fonts/PT_Sans-Web-Regular.ttf"),
    ),
    (
        "md-bold",
        include_bytes!("../../assets/fonts/PT_Sans-Web-Bold.ttf"),
    ),
    (
        "md-italic",
        include_bytes!("../../assets/fonts/PT_Sans-Web-Italic.ttf"),
    ),
    (
        "md-bold-italic",
        include_bytes!("../../assets/fonts/PT_Sans-Web-BoldItalic.ttf"),
    ),
];

/// The named families a rendered line picks its weight from: plain, strong, emphasized, and both.
pub const MD_TEXT: &str = "md-text";
pub const MD_STRONG: &str = "md-strong";
pub const MD_EM: &str = "md-em";
pub const MD_STRONG_EM: &str = "md-strong-em";

/// Registers the bundled faces and the families that lead with them. Each family keeps the interface
/// font's own fallback chain behind its face, so a script the text face lacks — Chinese, say — still
/// draws, in a bold run as in a plain one.
fn add_markdown_faces(defs: &mut egui::FontDefinitions) {
    for (name, bytes) in MD_FACES {
        defs.font_data
            .insert((*name).into(), Arc::new(egui::FontData::from_static(bytes)));
    }
    let tail = defs
        .families
        .get(&egui::FontFamily::Proportional)
        .cloned()
        .unwrap_or_default();
    for (family, face) in [
        (MD_TEXT, "md-regular"),
        (MD_STRONG, "md-bold"),
        (MD_EM, "md-italic"),
        (MD_STRONG_EM, "md-bold-italic"),
    ] {
        let mut list = vec![face.to_string()];
        list.extend(tail.iter().cloned());
        defs.families
            .insert(egui::FontFamily::Name(family.into()), list);
    }
}

/// Installs the font at `path` as the first monospace font (none: the built-in one only), and
/// behind the others the system fonts found for other scripts; in Chinese one with its
/// characters comes first of those. Returns whether the font is monospaced.
pub fn apply_font(ctx: &egui::Context, path: Option<&Path>) -> Result<bool, String> {
    let mut defs = egui::FontDefinitions::default();
    // The built-in interface font (Ubuntu Light) has no arrows, so the → of "Help → Check for
    // updates…" and other texts showed as a box; the built-in Hack has them.
    defs.families
        .entry(egui::FontFamily::Proportional)
        .or_default()
        .push("Hack".into());
    super::toolbar::icons::regular::add_to_fonts(&mut defs);
    let mut mono = true;
    if let Some(p) = path {
        let bytes = std::fs::read(p).map_err(|e| super::friendly_io(&e, p))?;
        mono = check_font(&bytes)?;
        defs.font_data.insert(
            "user-mono".into(),
            Arc::new(egui::FontData::from_owned(bytes)),
        );
        defs.families
            .entry(egui::FontFamily::Monospace)
            .or_default()
            .insert(0, "user-mono".into());
    }
    let lang = super::i18n::lang();
    if lang.is_chinese() {
        // Microsoft JhengHei draws Traditional characters the Taiwan way, so in Traditional
        // Chinese it goes first even when another Chinese font is loaded already.
        let jhenghei = if lang == super::i18n::Lang::ZhTw {
            ["msjh.ttc", "msjh.ttf"]
                .iter()
                .filter_map(|f| font_path(f))
                .find(|p| p.is_file())
        } else {
            None
        };
        // The menus need it at once.
        let mut v = FALLBACKS.lock().unwrap();
        match v.iter().position(|(p, _)| match &jhenghei {
            Some(j) => p == j,
            None => CJK_FONTS
                .iter()
                .any(|f| font_path(f).as_deref() == Some(p.as_path())),
        }) {
            Some(i) => {
                let cjk = v.remove(i);
                v.insert(0, cjk);
            }
            None => {
                drop(v);
                let _ = jhenghei
                    .into_iter()
                    .chain(CJK_FONTS.iter().filter_map(|f| font_path(f)))
                    .any(|p| add_fallback(&p, '中', true));
            }
        }
    }
    for (i, (_, data)) in FALLBACKS.lock().unwrap().iter().enumerate() {
        let name = format!("fallback-{i}");
        defs.font_data.insert(name.clone(), data.clone());
        for family in [egui::FontFamily::Proportional, egui::FontFamily::Monospace] {
            defs.families.entry(family).or_default().push(name.clone());
        }
    }
    add_markdown_faces(&mut defs);
    ctx.set_fonts(defs);
    Ok(mono)
}

impl VerilumeApp {
    /// Looks for system fonts for the characters of the names the window is built around: the
    /// tabs and the path take theirs from the documents, the recent menu from the recent list.
    /// The long listings (folder tree, quick open, search results, archive members) are scanned
    /// where they are drawn, a screenful at a time, through [`note_ui`].
    pub(crate) fn note_names(&self, ctx: &egui::Context) {
        let font = egui::TextStyle::Body.resolve(&ctx.style_of(ctx.theme()));
        for d in &self.docs {
            note_missing(ctx, &font, &d.title);
            for p in [d.path.as_deref(), d.unpacked_from.as_deref()]
                .into_iter()
                .flatten()
            {
                note_missing(ctx, &font, &verilume::file::display_path(p));
            }
        }
        for p in &self.recent {
            note_missing(ctx, &font, &verilume::file::display_path(p));
        }
    }

    /// Uses `path` for the text, or the built-in font; keeps the choice on success.
    pub(crate) fn set_font(&mut self, ctx: &egui::Context, path: Option<PathBuf>) {
        match apply_font(ctx, path.as_deref()) {
            Ok(mono) => {
                self.settings.font_path = path;
                self.fonts.error = None;
                self.fonts.proportional = !mono;
                self.persist_state();
            }
            Err(e) => self.fonts.error = Some(e),
        }
    }

    /// Self-test: [`Self::set_font`] without a frame at hand.
    pub(crate) fn test_set_font(&mut self, path: Option<PathBuf>) {
        if let Some(ctx) = self.ctx_clone() {
            self.set_font(&ctx, path);
        }
    }

    pub(super) fn fonts_window(&mut self, ctx: &egui::Context) {
        if !self.fonts.open {
            self.fonts.found = None;
            return;
        }
        let found = self.fonts.found.get_or_insert_with(system_fonts).clone();
        let current = self.settings.font_path.clone();
        let mut choose: Option<Option<PathBuf>> = None;
        let mut open = true;
        egui::Window::new(tr("Font"))
            .open(&mut open)
            .default_size([420.0, 460.0])
            .show(ctx, |ui| {
                ui.label(tr(
                    "Font of the text (monospaced fonts keep columns aligned):",
                ));
                egui::ScrollArea::vertical()
                    .max_height(260.0)
                    .show(ui, |ui| {
                        if ui.radio(current.is_none(), tr("Built-in (Hack)")).clicked() {
                            choose = Some(None);
                        }
                        for (name, p) in &found {
                            let on = current.as_deref() == Some(p.as_path());
                            if ui
                                .radio(on, name)
                                .on_hover_text(verilume::file::display_path(p))
                                .clicked()
                            {
                                choose = Some(Some(p.clone()));
                            }
                        }
                        if let Some(p) = current
                            .as_ref()
                            .filter(|p| !found.iter().any(|f| &f.1 == *p))
                        {
                            let _ = ui.radio(true, verilume::file::display_path(p));
                        }
                    });
                if ui.button(tr("Other font file…")).clicked() {
                    if let Some(p) = crate::app::native_dialog::file()
                        .set_title(tr("Font"))
                        .add_filter(tr("Fonts"), &["ttf", "otf", "ttc"])
                        .pick_file()
                    {
                        choose = Some(Some(p));
                    }
                }
                if let Some(e) = &self.fonts.error {
                    ui.colored_label(ui.visuals().error_fg_color, e);
                } else if self.fonts.proportional {
                    ui.colored_label(
                        super::theme::warn_text(ui),
                        tr("This font is not monospaced, so columns will not line up."),
                    );
                }
                ui.separator();
                ui.label(
                    egui::RichText::new(
                        "0O 1lI| {}[] => != ~ -- ...\nThe quick brown fox · Привет · O'zbekcha",
                    )
                    .monospace()
                    .size(self.settings.font_size),
                );
            });
        if let Some(p) = choose {
            self.set_font(ctx, p);
        }
        if !open {
            self.fonts.open = false;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names() {
        assert_eq!(display_name("JetBrainsMono-Regular"), "Jet Brains Mono");
        assert_eq!(display_name("DejaVuSansMono"), "Deja Vu Sans Mono");
        assert_eq!(display_name("Hack-Regular"), "Hack");
    }

    #[test]
    fn which_characters_are_looked_for() {
        assert!(wanted('ส') && wanted('中') && wanted('ệ'));
        // ASCII, spaces, accents (drawn on their letter), private-use icons.
        assert!(!wanted('a') && !wanted('\u{3000}') && !wanted('\u{301}') && !wanted('\u{E0A0}'));
        assert!(is_kana('こ') && is_kana('ｶ') && !is_kana('中'));
    }

    /// The screen fonts of a script come first: at interface sizes a wide one (Arial Unicode)
    /// reads soft and a thin one (STHeiti Light) reads as a smudge.
    #[test]
    fn cjk_fonts_are_ordered_for_the_screen() {
        let order = |list: &[&str]| {
            [
                "Hiragino Sans GB",
                "STHeiti Medium",
                "STHeiti Light",
                "Arial Unicode",
            ]
            .iter()
            .filter_map(|n| list.iter().position(|f| f.contains(n)))
            .collect::<Vec<usize>>()
        };
        for list in [CJK_FONTS, FALLBACK_FONTS] {
            let got = order(list);
            let mut want = got.clone();
            want.sort_unstable();
            assert_eq!(got, want, "screen font first, thin face last: {list:?}");
        }
    }

    #[test]
    fn checks_fonts() {
        assert!(check_font(b"definitely not a font").is_err());
        let builtin = egui::FontDefinitions::default();
        assert_eq!(check_font(&builtin.font_data["Hack"].font), Ok(true));
        assert_eq!(
            check_font(&builtin.font_data["Ubuntu-Light"].font),
            Ok(false)
        );
    }

    #[test]
    fn interface_font_has_arrows() {
        let ctx = egui::Context::default();
        let width = |ctx: &egui::Context| {
            ctx.run_ui(Default::default(), |_| {})
                .textures_delta
                .clear();
            ctx.fonts_mut(|f| f.glyph_width(&egui::FontId::proportional(14.0), '→'))
        };
        assert_eq!(
            width(&ctx),
            0.0,
            "egui's own interface font got arrows; the Hack fallback can go"
        );
        apply_font(&ctx, None).unwrap();
        assert!(width(&ctx) > 0.0);
    }

    /// The rendered document asks for a weight by name, and each name leads with a face of its own:
    /// a bold word is wider than the plain one beside it because a heavier face drew it, not because
    /// a second stroke was laid over the first.
    #[test]
    fn markdown_faces_carry_their_own_weights() {
        let ctx = egui::Context::default();
        apply_font(&ctx, None).unwrap();
        ctx.run_ui(Default::default(), |_| {})
            .textures_delta
            .clear();
        let width = |family: &str, c: char| {
            ctx.fonts_mut(|f| {
                f.glyph_width(
                    &egui::FontId::new(14.0, egui::FontFamily::Name(family.into())),
                    c,
                )
            })
        };
        for family in [MD_TEXT, MD_STRONG, MD_EM, MD_STRONG_EM] {
            assert!(width(family, 'm') > 0.0, "{family} is bound to no face");
        }
        assert!(
            width(MD_STRONG, 'W') > width(MD_TEXT, 'W'),
            "the bold face is no heavier than the plain one"
        );
        assert!(
            width(MD_STRONG_EM, 'W') > width(MD_EM, 'W'),
            "bold italic is no heavier than italic"
        );
    }

    /// A bold run keeps the interface's fallback chain behind its face, so a script the bundled text
    /// face lacks still draws rather than turning to boxes the moment a word is emphasized.
    #[test]
    fn a_bold_run_still_draws_a_script_the_text_face_lacks() {
        if !CJK_FONTS
            .iter()
            .filter_map(|f| font_path(f))
            .any(|p| add_fallback(&p, '中', true))
        {
            eprintln!("no system font with Chinese on this machine");
            return;
        }
        let ctx = egui::Context::default();
        apply_font(&ctx, None).unwrap();
        ctx.run_ui(Default::default(), |_| {})
            .textures_delta
            .clear();
        let width = ctx.fonts_mut(|f| {
            f.glyph_width(
                &egui::FontId::new(14.0, egui::FontFamily::Name(MD_STRONG.into())),
                '中',
            )
        });
        assert!(width > 0.0, "a bold Chinese character drew as a box");
    }

    /// The tabs, the path and the recent menu draw names with the body font, and only the text of
    /// a file used to ask for a system font: `季度报告.txt` around ASCII content stayed boxes.
    #[test]
    fn a_file_name_in_another_script_gets_a_font() {
        let ctx = egui::Context::default();
        apply_font(&ctx, None).unwrap();
        let drawn = |ctx: &egui::Context| {
            ctx.run_ui(Default::default(), |_| {})
                .textures_delta
                .clear();
            ctx.fonts_mut(|f| f.glyph_width(&egui::FontId::proportional(14.0), '季'))
        };
        if !FALLBACKS.lock().unwrap().is_empty() {
            // Some other test already had a system font looked for; the list is one per process.
            return;
        }
        assert_eq!(drawn(&ctx), 0.0, "the built-in fonts have no Chinese");
        note_missing(&ctx, &egui::FontId::proportional(14.0), "季度报告.txt");
        let asked = LOOKUP.lock().unwrap().asked.clone().unwrap_or_default();
        assert!(
            asked.contains(&'季') && asked.contains(&'度'),
            "the characters of the name were not looked for"
        );
        for _ in 0..400 {
            refresh(&ctx, None);
            if drawn(&ctx) > 0.0 {
                // And a screen face at that: a thin one (STHeiti Light) reads as a smudge and a
                // wide one (Arial Unicode) as a blur at interface sizes.
                let face = FALLBACKS
                    .lock()
                    .unwrap()
                    .first()
                    .map(|(p, _)| p.to_string_lossy().into_owned())
                    .unwrap_or_default();
                assert!(
                    !face.contains("Light") && !face.contains("Arial Unicode"),
                    "the font chosen for the name is {face}"
                );
                return;
            }
            let idle = {
                let l = LOOKUP.lock().unwrap();
                !l.running && l.queue.is_empty()
            };
            if idle {
                // Nothing to hand over when the machine has no font with these characters.
                eprintln!("no system font with Chinese on this machine");
                return;
            }
            std::thread::sleep(std::time::Duration::from_millis(50));
        }
        panic!("the worker did not finish");
    }

    /// The Chinese of a file name used to draw a step larger than the Latin next to it, and above
    /// its line: a tab bar and a folder tree with both read as set on a slant.
    #[test]
    fn square_script_lands_on_the_line_of_the_latin() {
        let ctx = egui::Context::default();
        // Finding a face for Chinese normally follows a name that needs one; it is asked for here
        // so that the measuring is the same whatever the interface language of the test run is.
        if !CJK_FONTS
            .iter()
            .filter_map(|f| font_path(f))
            .any(|p| add_fallback(&p, '中', true))
        {
            // Nothing to line up on a machine without a font holding these characters.
            eprintln!("no system font with Chinese on this machine");
            return;
        }
        apply_font(&ctx, None).unwrap();
        let mixed = FALLBACKS
            .lock()
            .unwrap()
            .iter()
            .find(|(_, d)| {
                skrifa::FontRef::from_index(&d.font[..], d.index)
                    .is_ok_and(|f| f.charmap().map('中').is_some())
            })
            .map(|(p, d)| (p.clone(), d.clone()));
        let (file, data) = mixed.expect("a face with 中 was added above");
        let reference = Vertical::interface().expect("egui ships an interface font");
        let face = Vertical::read(&data.font, data.index).unwrap();
        assert!(
            face.square > 0.0,
            "{file:?} has 中 but its ink could not be measured"
        );
        let size = 13.0;
        assert!(
            data.tweak.scale < 1.0,
            "the ideographs are still set at their full em: {}",
            data.tweak.scale
        );
        assert!(
            (face.square * data.tweak.scale - reference.cap * SQUARE_INK_VS_CAP).abs() < 0.02,
            "the ideograph ink is {} em, the capitals {}",
            face.square * data.tweak.scale,
            reference.cap
        );
        // Set together in one line, as a tab title has them: what is drawn sits on the Latin line,
        // measured on the quad the tessellator paints (which carries the ink and its bleed).
        ctx.run_ui(Default::default(), |_| {})
            .textures_delta
            .clear();
        let centre = |c: char| {
            ctx.fonts_mut(|f| {
                let galley = f.layout(
                    "中H".into(),
                    egui::FontId::proportional(size),
                    egui::Color32::WHITE,
                    1e9,
                );
                galley
                    .rows
                    .iter()
                    .flat_map(|r| r.glyphs.iter())
                    .find(|g| g.chr == c)
                    .map(|g| g.pos.y + g.uv_rect.offset.y + g.uv_rect.size.y / 2.0)
            })
        };
        let (ideograph, capital) = (centre('中').unwrap(), centre('H').unwrap());
        assert!(
            (ideograph - capital).abs() <= 1.0,
            "{file:?} draws 中 centred {} px off the Latin it stands next to",
            ideograph - capital
        );
    }
}
