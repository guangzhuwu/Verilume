//! View → JSON fields…: every key path of a JSON Lines file (or of a JSON array's items) with its
//! types, counts, the records that hold it, nulls, number range and examples, like column
//! statistics for nested JSON; it says where the records do not agree about their shape, measures
//! that shape against another JSON file's, and copies the reading as a JSON Schema sketch or saves
//! it as CSV.

use std::path::PathBuf;

use verilume::jobs::{CancelToken, Progress};
use verilume::json_fields::{self, Drift, Fields, ShapeDiff};

use super::filter_panel::{file_name, fmt_count};
use super::i18n::{tr, trf};
use super::tasks::{self, TaskOutcome};
use super::VerilumeApp;

/// One reading of one document, with the shape check answered over it.
pub struct Reading {
    pub title: String,
    pub fields: Fields,
    pub drift: Drift,
    /// The paths the check named, in order, which is what **Show only those** keeps.
    pub named: Vec<String>,
}

/// The window's reading measured against another file's census, which is what a repaired file is
/// checked with: the fields it lost, the ones it grew, the kinds that moved.
pub struct Compare {
    pub other: String,
    pub diff: ShapeDiff,
    pub records: (u64, u64),
}

#[derive(Default)]
pub struct JsonFieldsUi {
    /// The window's reading; the window closes with it.
    pub read: Option<Reading>,
    pub filter: String,
    /// Only the fields the records do not agree about.
    pub only_drift: bool,
    /// The reading's shape against another file's, kept until the reading changes.
    pub compare: Option<Compare>,
}

fn show(x: f64) -> String {
    if x.fract() == 0.0 && x.abs() < 1e15 {
        format!("{}", x as i64)
    } else {
        format!("{x:.3}")
    }
}

impl VerilumeApp {
    pub(crate) fn start_json_fields(&mut self) {
        let Some(d) = self.docs.get(self.active).filter(|d| d.is_ready()) else {
            return;
        };
        let (snap, title) = (d.buf.snapshot(), d.title.clone());
        self.spawn_task(tr("Reading the JSON fields").into(), move |progress: &Progress, cancel: &CancelToken| match json_fields::field_stats(&snap, cancel, Some(progress)) {
            Ok(Some(f)) if f.records > 0 => TaskOutcome::JsonFields(Box::new((title, f))),
            Ok(Some(_)) => TaskOutcome::Failed(tr("No JSON objects found: one per line (JSON Lines), or the items of a JSON array.").into()),
            Ok(None) => TaskOutcome::Cancelled,
            Err(e) => TaskOutcome::Failed(e),
        });
    }

    /// The reading lands with its shape check answered, so the window cannot show a verdict taken
    /// from the file it read before, and the new list starts unfiltered.
    pub(super) fn on_json_fields(&mut self, (title, fields): (String, Fields)) {
        let drift = fields.drift();
        let named = drift.named();
        self.json_fields.read = Some(Reading {
            title,
            fields,
            drift,
            named,
        });
        self.json_fields.only_drift = false;
        self.json_fields.filter.clear();
        self.json_fields.compare = None;
    }

    /// Censuses another JSON file and measures the window's reading against it, so the round's
    /// output can be checked against what it was written from without leaving the window.
    pub(crate) fn start_shape_compare(&mut self) {
        if self.json_fields.read.is_none() {
            return;
        }
        let mut dlg = super::native_dialog::file()
            .set_title(tr("Compare shapes with…"))
            .add_filter(
                "JSON",
                &["json", "jsonl", "ndjson", "gz", "zst", "xz", "bz2"],
            );
        if let Some(dir) = self
            .docs
            .get(self.active)
            .and_then(|d| d.path.as_ref())
            .and_then(|p| p.parent())
        {
            dlg = dlg.set_directory(verilume::file::display_path(dir));
        }
        let Some(path) = dlg.pick_file() else {
            return;
        };
        self.shape_compare_with(path);
    }

    /// Censuses the JSON file at `path` and measures the window's reading against it; the dialog is
    /// `start_shape_compare`, and a task lands the answer in `on_shape_against`.
    pub(crate) fn shape_compare_with(&mut self, path: PathBuf) {
        if self.json_fields.read.is_none() {
            return;
        }
        let (other, name) = (path.clone(), file_name(&path));
        self.json_fields.compare = None;
        self.spawn_task(tr("Comparing the shapes").into(), move |progress: &Progress, cancel: &CancelToken| {
            let read = (|| -> Result<Option<Fields>, String> {
                let buf = super::json_diff_panel::open_text(&other)?;
                json_fields::field_stats(&buf, cancel, Some(progress))
            })();
            match read {
                Ok(Some(f)) if f.records > 0 => TaskOutcome::ShapeAgainst(Box::new((name, f))),
                Ok(Some(_)) => TaskOutcome::Failed(tr("No JSON objects found: one per line (JSON Lines), or the items of a JSON array.").into()),
                Ok(None) => TaskOutcome::Cancelled,
                Err(e) => TaskOutcome::Failed(e),
            }
        });
    }

    pub(super) fn on_shape_against(&mut self, (other, fields): (String, Fields)) {
        let Some(r) = self.json_fields.read.as_ref() else {
            return;
        };
        let (diff, records) = (
            r.fields.shape_diff(&fields),
            (r.fields.records, fields.records),
        );
        self.json_fields.compare = Some(Compare {
            other,
            diff,
            records,
        });
    }

    pub(super) fn json_fields_window(&mut self, ctx: &egui::Context) {
        let Some(r) = self.json_fields.read.as_ref() else {
            return;
        };
        let mut open = true;
        let (mut copy, mut export, mut against) = (false, false, false);
        let filter = &mut self.json_fields.filter;
        let only = &mut self.json_fields.only_drift;
        let compare = &self.json_fields.compare;
        let (f, title) = (&r.fields, r.title.as_str());
        egui::Window::new(tr("JSON fields"))
            .open(&mut open)
            .default_size([900.0, 480.0])
            .resizable(true)
            .show(ctx, |ui| {
                ui.horizontal(|ui| {
                    ui.weak(title);
                    ui.strong(trf(
                        "{n} records, {paths} fields",
                        &[
                            ("n", &fmt_count(f.records)),
                            ("paths", &fmt_count(f.stats.len() as u64)),
                        ],
                    ));
                    if f.skipped > 0 {
                        ui.weak(trf(
                            "({n} lines that are not JSON objects left out)",
                            &[("n", &fmt_count(f.skipped))],
                        ));
                    }
                    if f.capped {
                        ui.colored_label(
                            ui.visuals().warn_fg_color,
                            trf(
                                "Only the first {n} fields are listed.",
                                &[("n", &fmt_count(json_fields::PATHS_MAX as u64))],
                            ),
                        );
                    }
                });
                // The shape check is the part a person acts on: the fields a patch would have to
                // invent, the one that changed kind, and the two names read as one misspelling.
                if r.drift.findings() > 0 {
                    ui.horizontal(|ui| {
                        ui.colored_label(
                            ui.visuals().warn_fg_color,
                            trf(
                                "{n} fields the records do not agree on",
                                &[("n", &fmt_count(r.drift.findings() as u64))],
                            ),
                        );
                        if !r.named.is_empty() {
                            let worst: Vec<&str> = r
                                .drift
                                .missing
                                .iter()
                                .take(3)
                                .map(|(p, _)| p.as_str())
                                .collect();
                            ui.weak(worst.join(", "));
                        }
                        ui.checkbox(only, tr("Show only those"));
                    });
                }
                ui.horizontal(|ui| {
                    against = ui.button(tr("Compare shapes with…")).clicked();
                    if let Some(c) = compare.as_ref() {
                        let n = c.diff.findings() as u64;
                        if n == 0 {
                            ui.weak(trf(
                                "shapes agree with {file}",
                                &[("file", &c.other.clone())],
                            ));
                        } else {
                            ui.colored_label(
                                ui.visuals().warn_fg_color,
                                trf(
                                    "{n} shape differences against {file}",
                                    &[("n", &fmt_count(n)), ("file", &c.other.clone())],
                                ),
                            );
                        }
                        if c.records.0 != c.records.1 {
                            ui.weak(trf(
                                "{a} → {b} records",
                                &[
                                    ("a", &fmt_count(c.records.0)),
                                    ("b", &fmt_count(c.records.1)),
                                ],
                            ));
                        }
                    }
                });
                // The four ways a corpus changes shape, each with the records that held the field:
                // losing one from every record reads apart from losing one that was already rare.
                if let Some(c) = compare.as_ref() {
                    let group = |ui: &mut egui::Ui, what: &'static str, items: Vec<String>| {
                        if items.is_empty() {
                            return;
                        }
                        let shown = items.len().min(6);
                        ui.horizontal(|ui| {
                            ui.weak(what);
                            ui.label(egui::RichText::new(items[..shown].join(", ")).monospace());
                            if items.len() > shown {
                                ui.weak(format!("(+{})", items.len() - shown));
                            }
                        });
                    };
                    group(
                        ui,
                        tr("fields the other file lost"),
                        c.diff
                            .dropped
                            .iter()
                            .map(|(p, (s, r))| format!("{p} ({s} of {r})"))
                            .collect(),
                    );
                    group(
                        ui,
                        tr("fields the other file grew"),
                        c.diff
                            .added
                            .iter()
                            .map(|(p, (s, r))| format!("{p} ({s} of {r})"))
                            .collect(),
                    );
                    group(
                        ui,
                        tr("kinds that changed"),
                        c.diff
                            .kinds
                            .iter()
                            .map(|(p, a, b)| format!("{p}: {a} → {b}"))
                            .collect(),
                    );
                    group(
                        ui,
                        tr("not in every record there"),
                        c.diff
                            .optional
                            .iter()
                            .map(|(p, (a, b), (c2, d))| format!("{p}: {a} of {b} → {c2} of {d}"))
                            .collect(),
                    );
                }
                ui.horizontal(|ui| {
                    ui.add(
                        egui::TextEdit::singleline(filter)
                            .hint_text(tr("Filter the fields"))
                            .desired_width(220.0),
                    );
                    copy = ui.button(tr("Copy as JSON Schema")).clicked();
                    export = ui.button(tr("Export CSV…")).clicked();
                });
                ui.separator();
                let rows: Vec<&json_fields::FieldStat> = f
                    .stats
                    .iter()
                    .filter(|s| {
                        (filter.is_empty()
                            || s.path.to_lowercase().contains(&filter.to_lowercase()))
                            && (!*only || r.named.binary_search(&s.path).is_ok())
                    })
                    .collect();
                let widths = [240.0, 140.0, 80.0, 80.0, 60.0, 80.0, 80.0, 80.0, 60.0];
                let heads = [
                    tr("Field"),
                    tr("Types"),
                    tr("Count"),
                    tr("Records"),
                    tr("Nulls"),
                    tr("Min"),
                    tr("Max"),
                    tr("Mean"),
                    tr("Distinct"),
                    tr("Examples"),
                ];
                let row_h = 20.0;
                ui.horizontal(|ui| {
                    for (i, h) in heads.iter().enumerate() {
                        if let Some(&w) = widths.get(i) {
                            ui.add_sized(
                                [w, row_h],
                                egui::Label::new(egui::RichText::new(*h).strong()).truncate(),
                            );
                        } else {
                            ui.label(egui::RichText::new(*h).strong());
                        }
                    }
                });
                egui::ScrollArea::both()
                    .auto_shrink([false, false])
                    .show_rows(ui, row_h, rows.len(), |ui, range| {
                        for s in &rows[range] {
                            ui.horizontal(|ui| {
                                let distinct = if s.many {
                                    format!("{}+", s.distinct.len())
                                } else {
                                    s.distinct.len().to_string()
                                };
                                let cells = [
                                    s.path.clone(),
                                    s.type_names(),
                                    fmt_count(s.count),
                                    fmt_count(s.seen),
                                    fmt_count(s.types[5]),
                                    s.min.map(show).unwrap_or_default(),
                                    s.max.map(show).unwrap_or_default(),
                                    s.mean().map(show).unwrap_or_default(),
                                    distinct,
                                ];
                                for (cell, w) in cells.iter().zip(widths) {
                                    ui.add_sized(
                                        [w, row_h],
                                        egui::Label::new(egui::RichText::new(cell).monospace())
                                            .truncate(),
                                    );
                                }
                                ui.label(egui::RichText::new(s.examples.join(" | ")).weak());
                            });
                        }
                    });
            });
        let schema = copy.then(|| json_fields::fields_to_schema(f));
        let export = export.then(|| (format!("{title}.fields.csv"), f.clone()));
        if let Some(schema) = schema {
            ctx.copy_text(schema);
            self.notify(tr("Copied the JSON Schema sketch.").into(), None);
        }
        if let Some((name, fields)) = export {
            if let Some(target) = self.pick_output_file(tr("Export CSV"), &name) {
                self.spawn_task(
                    tr("Saving").into(),
                    move |_: &Progress, _: &CancelToken| -> TaskOutcome {
                        tasks::write_via_temp(&target, |w| {
                            json_fields::fields_to_csv(&fields, w)?;
                            Ok(Some(trf(
                                "Saved {n} fields to {file}.",
                                &[
                                    ("n", &fmt_count(fields.stats.len() as u64)),
                                    ("file", &file_name(&target)),
                                ],
                            )))
                        })
                    },
                );
            }
        }
        if !open {
            self.json_fields.read = None;
            self.json_fields.only_drift = false;
            self.json_fields.compare = None;
        }
        if against {
            self.start_shape_compare();
        }
    }
}
