//! Get Info: one read-only dialog with the basic facts about a single file or folder. Metadata is
//! read when the dialog opens, so the window thread never walks a folder to total its size.

use std::path::{Path, PathBuf};

use egui::Key;
use verilume::file::display_path;
use verilume::jobs::human_bytes;

use super::i18n::tr;

pub struct InfoDialog {
    name: String,
    kind: String,
    size: Option<String>,
    modified: Option<String>,
    location: PathBuf,
}

impl InfoDialog {
    pub fn read(path: &Path) -> Result<Self, String> {
        let md = std::fs::metadata(path).map_err(|e| super::friendly_io(&e, path))?;
        let name = path
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_else(|| display_path(path));
        let (kind, size) = if md.is_dir() {
            (tr("Folder").to_string(), None)
        } else {
            (tr("File").to_string(), Some(human_bytes(md.len())))
        };
        let modified = md.modified().ok().map(super::archive::date);
        let location = path
            .parent()
            .map(Path::to_path_buf)
            .unwrap_or_else(|| path.to_path_buf());
        Ok(InfoDialog {
            name,
            kind,
            size,
            modified,
            location,
        })
    }

    /// Draws the modal; returns true when it should close.
    pub fn show(&self, ctx: &egui::Context) -> bool {
        let mut close = false;
        egui::Modal::new(egui::Id::new("info-dialog")).show(ctx, |ui| {
            ui.set_width(420.0);
            ui.heading(tr("Get Info"));
            egui::Grid::new("info-grid")
                .num_columns(2)
                .spacing([12.0, 6.0])
                .show(ui, |ui| {
                    ui.label(tr("Name"));
                    ui.label(&self.name);
                    ui.end_row();
                    ui.label(tr("Kind"));
                    ui.label(&self.kind);
                    ui.end_row();
                    if let Some(size) = &self.size {
                        ui.label(tr("Size"));
                        ui.label(size);
                        ui.end_row();
                    }
                    if let Some(modified) = &self.modified {
                        ui.label(tr("Modified"));
                        ui.label(modified);
                        ui.end_row();
                    }
                    ui.label(tr("Location"));
                    let shown = display_path(&self.location);
                    ui.add(egui::Label::new(shown.as_str()).truncate())
                        .on_hover_text(shown);
                    ui.end_row();
                });
            ui.add_space(4.0);
            close = ui.button(tr("Close")).clicked() || ui.input(|i| i.key_pressed(Key::Escape));
        });
        close
    }
}
