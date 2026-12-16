//! The side bar's file and folder icons: the system's own, so that a tree of mixed kinds reads at
//! a glance the way it does in Finder. macOS answers [`Kind`]s through `NSWorkspace`; elsewhere
//! there is nothing to show and [`Icons::supported`] is false, which is also what sizes the tree's
//! icon column.
//!
//! Two things the window's rules ask for: an icon is read **once per kind** rather than per file,
//! because a folder of a hundred thousand files has a handful of kinds, and at most
//! [`Icons::PER_FRAME`] of them are read in a frame, because a lookup goes into the system's file
//! type database and a frame must not wait for a hundred of them. The rows that asked for an icon
//! that was not there yet are drawn again when it arrives.

use std::collections::{HashMap, VecDeque};
use std::path::{Path, PathBuf};

/// The icon a row asks for: every folder shares one, and so does every extension.
#[derive(Clone, Debug, Hash, PartialEq, Eq)]
pub enum Kind {
    Dir,
    /// The extension in lower case, empty for a name that has none.
    Ext(String),
}

/// The kind of a file or folder, by the same extension the tree sorts on.
pub fn kind(dir: bool, name: &str) -> Kind {
    match dir {
        true => Kind::Dir,
        false => Kind::Ext(super::folder_tree::ext(name).to_lowercase()),
    }
}

/// The side bar's icon column, in points: the square an icon is read for and drawn in. Zero where
/// the platform has no system icons, which then takes no room in the rows.
pub const BOX: f32 = if Icons::supported() { 18.0 } else { 0.0 };

#[derive(Default)]
pub struct Icons {
    /// The icon of each kind asked so far; none means the system has none for it, so it is not
    /// asked for again.
    tex: HashMap<Kind, Option<egui::TextureHandle>>,
    /// Kinds waiting for the next frame's share, in the order the rows asked for them.
    wait: VecDeque<(Kind, PathBuf)>,
    /// Names the textures, which egui wants one per image.
    next: u32,
}

impl Icons {
    /// Whether this platform gives out icons for its file kinds.
    pub const fn supported() -> bool {
        cfg!(target_os = "macos")
    }

    /// At most this many kinds are read in a frame.
    const PER_FRAME: usize = 4;

    /// The icon of `entry`'s kind, or nothing while it waits for its turn in the next frames.
    pub fn row(
        &mut self,
        ui: &egui::Ui,
        dir: bool,
        name: &str,
        path: &Path,
    ) -> Option<egui::TextureHandle> {
        if !Self::supported() {
            return None;
        }
        let k = kind(dir, name);
        if let Some(t) = self.tex.get(&k) {
            return t.clone();
        }
        // A kind is queued once; which of its files stands for it does not matter, they share it.
        if !self.wait.iter().any(|(w, _)| *w == k) {
            self.wait.push_back((k, path.to_path_buf()));
        }
        ui.ctx().request_repaint();
        None
    }

    /// Reads the icons the rows asked for, up to one frame's share, each sized for the square it
    /// will be drawn in so that nothing is blurred by scaling afterwards.
    pub fn pump(&mut self, ctx: &egui::Context, side: u32) {
        for _ in 0..Self::PER_FRAME {
            let Some((kind, path)) = self.wait.pop_front() else {
                return;
            };
            if self.tex.contains_key(&kind) {
                continue;
            }
            let image = system_icon(&path, side);
            self.next += 1;
            let tex = image.map(|img| {
                ctx.load_texture(
                    format!("file-icon-{}", self.next),
                    img,
                    egui::TextureOptions::LINEAR,
                )
            });
            self.tex.insert(kind, tex);
        }
        ctx.request_repaint();
    }
}

/// An empty `side` by `side` bitmap in the one pixel format egui wants: premultiplied RGBA, which
/// is what the system gives back for these arguments — a half transparent red comes back as the
/// bytes `128 0 0 128`, in that order.
///
/// The row length is left to the system, which pads it, so the caller asks the bitmap for it
/// instead of assuming four bytes per pixel.
#[cfg(target_os = "macos")]
fn bitmap(side: u32) -> Option<objc2::rc::Retained<objc2_app_kit::NSBitmapImageRep>> {
    use objc2::AnyThread;
    use objc2_app_kit::{NSBitmapImageRep, NSDeviceRGBColorSpace};

    // SAFETY: no planes are handed over, so the system allocates the buffer itself; the counts
    // are the ones of an ordinary 32 bit RGBA image, and the colour space a static string.
    unsafe {
        NSBitmapImageRep::initWithBitmapDataPlanes_pixelsWide_pixelsHigh_bitsPerSample_samplesPerPixel_hasAlpha_isPlanar_colorSpaceName_bytesPerRow_bitsPerPixel(
            NSBitmapImageRep::alloc(),
            std::ptr::null_mut(),
            side as _,
            side as _,
            8,
            4,
            true,
            false,
            NSDeviceRGBColorSpace,
            0,
            0,
        )
    }
}

/// The system's icon of `path`, as a square of `side` device pixels.
#[cfg(target_os = "macos")]
fn system_icon(path: &Path, side: u32) -> Option<egui::ColorImage> {
    use objc2_app_kit::{NSCompositingOperation, NSGraphicsContext, NSWorkspace};
    use objc2_foundation::{NSPoint, NSRect, NSSize, NSString};

    let file = NSString::from_str(&path.to_string_lossy());
    let image = NSWorkspace::sharedWorkspace().iconForFile(&file);
    // The icon is drawn into a bitmap of the size wanted instead of being taken from one of the
    // image's own representations, so that the system scales it the way Finder does and the
    // pixels come back in egui's format whatever the icon is made of inside.
    let rep = bitmap(side)?;
    let ctx = NSGraphicsContext::graphicsContextWithBitmapImageRep(&rep)?;
    NSGraphicsContext::saveGraphicsState_class();
    NSGraphicsContext::setCurrentContext(Some(&ctx));
    let square = NSRect::new(NSPoint::new(0.0, 0.0), NSSize::new(side as _, side as _));
    image.drawInRect_fromRect_operation_fraction(square, square, NSCompositingOperation::Copy, 1.0);
    NSGraphicsContext::restoreGraphicsState_class();

    let data = rep.bitmapData();
    let row = rep.bytesPerRow() as usize;
    let n = side as usize;
    if data.is_null() || row < n * 4 {
        return None;
    }
    let mut rgba = vec![0u8; n * n * 4];
    for y in 0..n {
        // SAFETY: the buffer holds `side` rows of `row` bytes, of which the first `n * 4` of each
        // are the pixels; `y` stays below `side`.
        let line = unsafe { std::slice::from_raw_parts(data.add((n - 1 - y) * row), n * 4) };
        // The bitmap is kept from its bottom left corner; egui reads pictures from the top.
        rgba[y * n * 4..][..n * 4].copy_from_slice(line);
    }
    Some(egui::ColorImage::from_rgba_premultiplied([n, n], &rgba))
}

/// There is nothing to ask on other platforms.
#[cfg(not(target_os = "macos"))]
fn system_icon(_path: &Path, _side: u32) -> Option<egui::ColorImage> {
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn kinds_of_names() {
        assert_eq!(kind(true, "src"), Kind::Dir);
        assert_eq!(kind(false, "app.LOG"), Kind::Ext("log".into()));
        assert_eq!(kind(false, "big.tar.gz"), Kind::Ext("gz".into()));
        // A dot that starts a name is not an extension, and neither is a trailing one.
        assert_eq!(kind(false, ".gitignore"), Kind::Ext(String::new()));
        assert_eq!(kind(false, "LICENSE"), Kind::Ext(String::new()));
        // Names that share a kind share an icon, whatever the case of the letters.
        assert_eq!(kind(false, "A.TXT"), kind(false, "b.txt"));
    }
}
