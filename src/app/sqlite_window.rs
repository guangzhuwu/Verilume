//! SQLite databases (File → SQLite database…): a database file read as SQLite stores it, which is
//! what [`verilume::sqlite`] does, so no SQLite is needed. What the header says, every table,
//! index, view and trigger with where its b-tree starts, and the first rows of a table. A click
//! shows an object's `CREATE` statement; a table's rows show in a grid, open as a table, or save
//! as CSV or JSON Lines.

use std::path::PathBuf;
use std::sync::Arc;

use verilume::jobs::{CancelToken, Progress};
use verilume::sqldump::{self, rows::Column};
use verilume::sqlite::{self, Db, Format, Info, Object, Value};

use super::filter_panel::{file_name, fmt_count};
use super::i18n::{tr, trf};
use super::tasks::{self, TaskOutcome};
use super::VerilumeApp;
use crate::menus;

/// Rows shown under the list when one is asked for.
pub const PREVIEW_ROWS: u64 = 100;

/// The first rows of a table, read in the moment they are asked for.
pub struct RowsPreview {
    pub table: String,
    pub columns: Vec<String>,
    pub rows: Vec<Vec<Value>>,
    /// The table holds rows beyond what is shown.
    pub more: bool,
}

#[derive(Default)]
pub struct SqliteUi {
    pub open: bool,
    /// The file the database below was read from.
    pub file: Option<PathBuf>,
    pub db: Option<Arc<Db>>,
    pub info: Option<Info>,
    /// An `Arc` so a frame can read the list while the same borrow changes the rest.
    pub objects: Arc<Vec<Object>>,
    /// The object whose row was clicked, whose statement is shown.
    pub chosen: Option<String>,
    pub filter: String,
    pub rows: Option<RowsPreview>,
    pub error: Option<String>,
}

enum Act {
    Pick,
    Reload,
    Choose(String),
    Rows(String),
    RowsTable(String),
    SaveRows(String, Format),
    ClearSql,
    CloseRows,
}

impl VerilumeApp {
    /// File → SQLite database…
    pub(crate) fn open_sqlite_browse(&mut self) {
        self.sqlite.open = true;
        let found = self
            .docs
            .get(self.active)
            .and_then(|d| d.path.clone().or_else(|| d.unpacked_from.clone()))
            .filter(|p| sqlite::is_sqlite(p));
        if found.is_some() && found == self.sqlite.file && self.sqlite.db.is_some() {
            return;
        }
        self.read_sqlite(found);
    }

    /// Reads `path` as a database and keeps what it says, or says why it cannot.
    pub(crate) fn read_sqlite(&mut self, path: Option<PathBuf>) {
        let s = &mut self.sqlite;
        s.file = path.clone();
        s.db = None;
        s.info = None;
        s.objects = Arc::new(Vec::new());
        s.chosen = None;
        s.rows = None;
        s.error = None;
        let Some(p) = path else {
            s.error = Some(tr("This tab's file is not a SQLite database.").into());
            return;
        };
        if !sqlite::is_sqlite(&p) {
            s.error = Some(trf(
                "{file} is not a SQLite database file.",
                &[("file", &file_name(&p))],
            ));
            return;
        }
        let db = match Db::open(&p) {
            Ok(db) => Arc::new(db),
            Err(e) => {
                s.error = Some(e.to_string());
                return;
            }
        };
        let info = db.info();
        match db.objects() {
            Ok(objects) => {
                s.db = Some(db);
                s.info = Some(info);
                s.objects = Arc::new(objects);
            }
            Err(e) => s.error = Some(e.to_string()),
        }
    }

    /// The rows of the table `name`, read on the spot into the pane under the list.
    pub(crate) fn preview_sqlite_rows(&mut self, name: String) {
        let Some(db) = self.sqlite.db.clone() else {
            return;
        };
        let Some(o) = db.find(&name).ok().flatten().filter(|o| o.browsable()) else {
            return;
        };
        let cancel = CancelToken::new();
        let mut rows: Vec<Vec<Value>> = Vec::new();
        let read = db.rows(o.root, Some(PREVIEW_ROWS + 1), &cancel, None, |row| {
            rows.push(row.values.clone());
            true
        });
        let more = match &read {
            Ok(Some(_)) => rows.len() as u64 > PREVIEW_ROWS,
            _ => false,
        };
        rows.truncate(PREVIEW_ROWS as usize);
        let widest = rows.iter().map(|r| r.len()).max().unwrap_or(0);
        let mut columns: Vec<String> = o.columns.iter().map(|c| c.name.clone()).collect();
        if columns.len() < widest {
            columns.extend((columns.len()..widest).map(|i| format!("column_{}", i + 1)));
        }
        if let Err(e) = read {
            self.sqlite.error = Some(e.to_string());
            self.sqlite.rows = None;
            return;
        }
        self.sqlite.rows = Some(RowsPreview {
            table: o.name,
            columns,
            rows,
            more,
        });
    }

    /// Writes the rows of the table `name` as CSV into a temporary file and opens it as a table.
    pub(crate) fn sqlite_rows_table(&mut self, name: String) {
        let Some((db, stem, o)) = self.sqlite_parts(&name) else {
            return;
        };
        let target = verilume::decompress::temp_file(&rows_file(&stem, &o.name, Format::Csv));
        let title = trf("{name} (rows)", &[("name", &o.name)]);
        let columns = o.columns;
        let root = o.root;
        self.spawn_task(
            tr("Writing the rows").into(),
            move |progress: &Progress, cancel: &CancelToken| -> TaskOutcome {
                let r = (|| {
                    if let Some(dir) = target.parent() {
                        std::fs::create_dir_all(dir)?;
                    }
                    let mut w = verilume::decompress::create_new_guarded(&target, 8 << 20)?;
                    let n = sqlite::write(
                        &db,
                        root,
                        &columns,
                        Format::Csv,
                        None,
                        &mut w,
                        cancel,
                        Some(progress),
                    )?;
                    std::io::Write::flush(&mut w)?;
                    Ok::<_, std::io::Error>(n)
                })();
                match r {
                    Ok(Some(n)) => TaskOutcome::TempTable(Box::new(tasks::TempTable {
                        path: target,
                        title,
                        message: trf("{n} rows", &[("n", &fmt_count(n))]),
                    })),
                    Ok(None) => {
                        verilume::decompress::remove_temp(&target);
                        TaskOutcome::Cancelled
                    }
                    Err(e) => {
                        verilume::decompress::remove_temp(&target);
                        TaskOutcome::Failed(e.to_string())
                    }
                }
            },
        );
    }

    /// Writes the rows of the table `name` to a CSV or JSON Lines file the user picks.
    pub(crate) fn save_sqlite_rows(&mut self, name: String, format: Format) {
        let Some((db, stem, o)) = self.sqlite_parts(&name) else {
            return;
        };
        let file = rows_file(&stem, &o.name, format);
        let Some(target) = self.pick_output_file(tr("Save the rows as"), &file) else {
            return;
        };
        self.write_sqlite_rows(db, o.root, o.columns, format, target);
    }

    /// The rows of one table, written to the file `target` that someone already chose.
    pub(crate) fn write_sqlite_rows(
        &mut self,
        db: Arc<Db>,
        root: u32,
        columns: Vec<Column>,
        format: Format,
        target: PathBuf,
    ) {
        self.spawn_task(
            tr("Writing the rows").into(),
            move |progress: &Progress, cancel: &CancelToken| -> TaskOutcome {
                tasks::write_via_temp(&target, |w| {
                    Ok(
                        sqlite::write(
                            &db,
                            root,
                            &columns,
                            format,
                            None,
                            w,
                            cancel,
                            Some(progress),
                        )?
                        .map(|n| {
                            trf(
                                "Saved {n} rows to {file}.",
                                &[("n", &fmt_count(n)), ("file", &file_name(&target))],
                            )
                        }),
                    )
                })
            },
        );
    }

    /// The database the window holds, its file's stem and the browsable object `name`.
    pub(crate) fn sqlite_parts(&self, name: &str) -> Option<(Arc<Db>, String, Object)> {
        let db = self.sqlite.db.clone()?;
        let stem = self
            .sqlite
            .file
            .as_deref()
            .and_then(|p| p.file_stem())
            .map(|s| s.to_string_lossy().into_owned())
            .unwrap_or_else(|| "database".into());
        let o = db.find(name).ok().flatten().filter(|o| o.browsable())?;
        Some((db, stem, o))
    }

    pub(super) fn sqlite_window(&mut self, ctx: &egui::Context) {
        if !self.sqlite.open {
            return;
        }
        let mut open = true;
        let mut act = None;
        let s = &mut self.sqlite;
        let name = s
            .file
            .as_deref()
            .map(file_name)
            .unwrap_or_else(|| "database".into());
        let info = s.info.as_ref().map(|i| i.text(&name));
        let objects = s.objects.clone();
        egui::Window::new(tr("SQLite database"))
            .open(&mut open)
            .default_size([720.0, 480.0])
            .resizable(true)
            .collapsible(false)
            .show(ctx, |ui| {
                if let Some(e) = &s.error {
                    ui.colored_label(ui.visuals().error_fg_color, e);
                }
                let Some(info) = &info else {
                    if ui.button(tr("Open a database file…")).clicked() {
                        act = Some(Act::Pick);
                    }
                    ui.weak(tr("This tab's file is not a SQLite database."));
                    return;
                };
                ui.colored_label(
                    super::theme::warn_text(ui),
                    trf(
                        "Read-only: this window parses the database pages; nothing is written back to {name}.",
                        &[("name", &name)],
                    ),
                );
                for line in info.lines() {
                    ui.weak(egui::RichText::new(line).monospace());
                }
                let font = egui::FontId::monospace(13.0);
                let needle = s.filter.trim().to_lowercase();
                let shown: Vec<&Object> = objects
                    .iter()
                    .filter(|o| needle.is_empty() || o.name.to_lowercase().contains(&needle))
                    .collect();
                ui.horizontal(|ui| {
                    ui.label(tr("Filter:"));
                    ui.add(egui::TextEdit::singleline(&mut s.filter).desired_width(160.0));
                    if ui.small_button(tr("Run again")).clicked() {
                        act = Some(Act::Reload);
                    }
                    ui.weak(trf("{n} objects", &[("n", &fmt_count(shown.len() as u64))]));
                });
                ui.add(
                    egui::Label::new(
                        egui::RichText::new(format!("{:<8} {:<38}", tr("Type"), tr("Name")))
                            .font(font.clone())
                            .weak(),
                    )
                    .extend(),
                );
                let row_h = ui.ctx().fonts_mut(|f| f.row_height(&font)) + 6.0;
                let n = shown.len();
                let list_h = if s.rows.is_some() || s.chosen.is_some() {
                    (ui.available_height() * 0.35).max(80.0)
                } else {
                    (ui.available_height() - 40.0).max(80.0)
                };
                let chosen = s.chosen.clone();
                egui::ScrollArea::both()
                    .id_salt("sqlite-objects")
                    .auto_shrink([false, false])
                    .max_height(list_h)
                    .show_rows(ui, row_h, n, |ui, range| {
                        for o in &shown[range.start.min(n)..range.end.min(n)] {
                            ui.horizontal(|ui| {
                                let text =
                                    format!("{:<8} {:<38} {}", o.kind, o.name, o.list_note());
                                let rich = egui::RichText::new(text).font(font.clone());
                                let resp = ui.add(
                                    egui::Button::selectable(
                                        chosen.as_deref() == Some(o.name.as_str()),
                                        rich,
                                    )
                                    .wrap_mode(egui::TextWrapMode::Extend),
                                );
                                let resp = resp.on_hover_text(tr(
                                    "Click: show its statement; right-click: its rows and more",
                                ));
                                if resp.clicked() {
                                    act = Some(Act::Choose(o.name.clone()));
                                }
                                menus::context(&resp, |ui| {
                                    let ready = o.browsable();
                                    if ui
                                        .add_enabled(ready, egui::Button::new(tr("Show its rows")))
                                        .clicked()
                                    {
                                        act = Some(Act::Rows(o.name.clone()));
                                        ui.close();
                                    }
                                    if ui
                                        .add_enabled(
                                            ready,
                                            egui::Button::new(tr("Open its rows as a table")),
                                        )
                                        .clicked()
                                    {
                                        act = Some(Act::RowsTable(o.name.clone()));
                                        ui.close();
                                    }
                                    if ui
                                        .add_enabled(
                                            ready,
                                            egui::Button::new(tr("Save its rows as CSV…")),
                                        )
                                        .clicked()
                                    {
                                        act = Some(Act::SaveRows(o.name.clone(), Format::Csv));
                                        ui.close();
                                    }
                                    if ui
                                        .add_enabled(
                                            ready,
                                            egui::Button::new(tr("Save its rows as JSON Lines…")),
                                        )
                                        .clicked()
                                    {
                                        act = Some(Act::SaveRows(o.name.clone(), Format::Jsonl));
                                        ui.close();
                                    }
                                    ui.separator();
                                    if ui.button(tr("Copy name")).clicked() {
                                        ui.ctx().copy_text(o.name.clone());
                                        ui.close();
                                    }
                                    if ui
                                        .button(tr("Copy"))
                                        .on_hover_text(tr("The statement that made it"))
                                        .clicked()
                                    {
                                        ui.ctx().copy_text(o.sql.clone());
                                        ui.close();
                                    }
                                });
                            });
                        }
                    });
                if let Some(name) = &s.chosen {
                    if let Some(o) = objects.iter().find(|o| &o.name == name) {
                        ui.separator();
                        ui.horizontal(|ui| {
                            ui.strong(format!("{} {}", o.kind, o.name));
                            ui.with_layout(
                                egui::Layout::right_to_left(egui::Align::Center),
                                |ui| {
                                    if ui.small_button("×").on_hover_text(tr("Close")).clicked() {
                                        act = Some(Act::ClearSql);
                                    }
                                },
                            );
                        });
                        if o.sql.is_empty() {
                            ui.weak(tr("The schema holds no statement for it."));
                        } else {
                            // Capped: a wide table's statement would otherwise push the rows pane,
                            // with its own buttons, past the bottom edge of the window.
                            egui::ScrollArea::vertical()
                                .id_salt("sqlite-statement")
                                .max_height(140.0)
                                .show(ui, |ui| {
                                    ui.add(
                                        egui::Label::new(
                                            egui::RichText::new(&o.sql)
                                                .font(egui::FontId::monospace(12.0)),
                                        )
                                        .selectable(true),
                                    );
                                });
                        }
                    }
                }
                if let Some(rv) = &s.rows {
                    ui.separator();
                    rows_pane(ui, rv, &mut act);
                }
            });
        self.sqlite.open = open;
        match act {
            Some(Act::Pick) => {
                let mut dlg = super::native_dialog::file().set_title(tr("SQLite database"));
                if let Some(dir) = self
                    .docs
                    .get(self.active)
                    .and_then(|d| d.path.as_ref())
                    .and_then(|p| p.parent())
                {
                    dlg = dlg.set_directory(dir);
                }
                if let Some(p) = dlg.pick_file() {
                    self.read_sqlite(Some(p));
                }
            }
            Some(Act::Reload) => {
                let path = self.sqlite.file.clone();
                self.read_sqlite(path);
            }
            Some(Act::Choose(name)) => self.sqlite.chosen = Some(name),
            Some(Act::Rows(name)) => self.preview_sqlite_rows(name),
            Some(Act::RowsTable(name)) => self.sqlite_rows_table(name),
            Some(Act::SaveRows(name, f)) => self.save_sqlite_rows(name, f),
            Some(Act::ClearSql) => self.sqlite.chosen = None,
            Some(Act::CloseRows) => self.sqlite.rows = None,
            None => {}
        }
    }
}

/// A file name for the rows of `table`.
fn rows_file(stem: &str, table: &str, format: Format) -> String {
    let name = sqldump::file_name(stem, table);
    let base = name.strip_suffix(".sql").unwrap_or(&name);
    match format {
        Format::Csv => format!("{base}.csv"),
        Format::Jsonl => format!("{base}.jsonl"),
    }
}

/// A value as the grid shows it: its first characters on one line.
fn cell_text(v: &Value) -> String {
    const MAX: usize = 60;
    let s = v.text();
    let mut out: String = s
        .chars()
        .take(MAX)
        .map(|ch| if ch.is_control() { ' ' } else { ch })
        .collect();
    if s.chars().nth(MAX).is_some() {
        out.push('…');
    }
    out
}

/// The first rows of a table under the list of objects.
fn rows_pane(ui: &mut egui::Ui, rv: &RowsPreview, act: &mut Option<Act>) {
    ui.horizontal(|ui| {
        ui.strong(trf("Rows of {table}", &[("table", &rv.table)]));
        let shown = if rv.more {
            trf("the first {n}", &[("n", &rv.rows.len().to_string())])
        } else {
            trf("{n} rows", &[("n", &fmt_count(rv.rows.len() as u64))])
        };
        ui.weak(shown);
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            if ui.small_button("×").on_hover_text(tr("Close")).clicked() {
                *act = Some(Act::CloseRows);
            }
            if ui
                .add(egui::Button::new(tr("JSON Lines…")).small())
                .on_hover_text(tr("Save its rows as JSON Lines…"))
                .clicked()
            {
                *act = Some(Act::SaveRows(rv.table.clone(), Format::Jsonl));
            }
            if ui
                .add(egui::Button::new(tr("CSV…")).small())
                .on_hover_text(tr("Save its rows as CSV…"))
                .clicked()
            {
                *act = Some(Act::SaveRows(rv.table.clone(), Format::Csv));
            }
            if ui
                .add(egui::Button::new(tr("Open as a table")).small())
                .on_hover_text(tr("Open its rows as a table"))
                .clicked()
            {
                *act = Some(Act::RowsTable(rv.table.clone()));
            }
        });
    });
    if rv.more {
        ui.colored_label(
            super::theme::warn_text(ui),
            trf(
                "Showing only the first {n} rows; the table has more. Open it as a table or save its rows to get all of them.",
                &[("n", &rv.rows.len().to_string())],
            ),
        );
    }
    if rv.rows.is_empty() {
        ui.weak(tr("The table has no rows."));
        return;
    }
    egui::ScrollArea::both()
        .id_salt("sqlite-rows")
        .auto_shrink([false, false])
        .show(ui, |ui| {
            egui::Grid::new("sqlite-rows-grid")
                .striped(true)
                .spacing([12.0, 2.0])
                .show(ui, |ui| {
                    for c in &rv.columns {
                        ui.strong(c);
                    }
                    ui.end_row();
                    for r in &rv.rows {
                        for v in r {
                            if v.is_null() {
                                ui.weak(egui::RichText::new("NULL").italics());
                            } else {
                                let text = cell_text(v);
                                let resp = ui.add(egui::Label::new(text).extend());
                                resp.on_hover_text(v.text());
                            }
                        }
                        ui.end_row();
                    }
                });
        });
}
