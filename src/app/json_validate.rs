//! Search → Check JSON: the document checked strictly in the background, as one JSON value or
//! as JSON Lines, with the problems listed under the text; click one to go there. A JSON Lines
//! file with problems can also be written out again with the usual syntax dirt repaired.

use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use verilume::chat_check;
use verilume::encoding::Encoding;
use verilume::jobs::{self, CancelToken, Progress, Throttle};
use verilume::json_check::{self, JsonChecked, JsonProblem};
use verilume::json_fix;

use super::filter_panel::{file_name, fmt_count};
use super::i18n::{tr, trf};
use super::tasks;
use super::VerilumeApp;

#[derive(Default)]
pub struct JsonCheckData {
    pub checked: JsonChecked,
    pub done: bool,
    pub error: Option<String>,
}

pub struct JsonCheckResults {
    /// Checked as JSON Lines.
    pub lines: bool,
    /// Each line was asked whether it can be read as a chat record.
    pub chat: bool,
    pub version: u64,
    pub data: Arc<Mutex<JsonCheckData>>,
    pub cancel: CancelToken,
    pub progress: Progress,
}

impl JsonCheckResults {
    pub fn is_running(&self) -> bool {
        !self.data.lock().unwrap().done
    }
}

#[derive(Default)]
pub struct JsonCheckUi {
    pub open: bool,
    /// The save task for a fixed copy, while one is running.
    pub task: Option<u64>,
}

/// Whether the document looks like JSON Lines (by its name, or its first lines).
fn looks_like_lines(d: &super::document::Document) -> bool {
    let t = d.title.to_ascii_lowercase();
    if t.ends_with(".jsonl") || t.ends_with(".ndjson") {
        return true;
    }
    let start = d.min_caret();
    let Some(b) = d.buf.read(start..(start + 64 * 1024).min(d.buf.len())) else {
        return false;
    };
    let lines: Vec<&[u8]> = b
        .split(|&c| c == b'\n')
        .map(|l| l.trim_ascii())
        .filter(|l| !l.is_empty())
        .take(3)
        .collect();
    lines.len() > 1
        && lines
            .iter()
            .all(|l| l.first() == Some(&b'{') && l.last() == Some(&b'}'))
}

impl VerilumeApp {
    /// Checks the active document (as JSON Lines when `lines`, otherwise as one value; `None`:
    /// as it looks).
    pub(crate) fn check_json(&mut self, lines: Option<bool>) {
        self.check_json_mode(lines, false);
    }

    /// Checks JSON syntax, or chat record shape when `chat` is asked for on JSON Lines.
    pub(crate) fn check_json_mode(&mut self, lines: Option<bool>, chat: bool) {
        let Some(d) = self.docs.get_mut(self.active).filter(|d| d.is_ready()) else {
            return;
        };
        if d.buf.codec.unit() != 1 {
            self.notify(tr("Checking JSON needs a UTF-8 file.").into(), None);
            return;
        }
        let lines = lines.unwrap_or_else(|| looks_like_lines(d));
        let chat = lines && chat;
        if let Some(r) = d.json_check.take() {
            r.cancel.cancel();
        }
        let data = Arc::new(Mutex::new(JsonCheckData::default()));
        let (cancel, progress) = (CancelToken::new(), Progress::new(d.buf.len()));
        d.json_check = Some(JsonCheckResults {
            lines,
            chat,
            version: d.version,
            data: data.clone(),
            cancel: cancel.clone(),
            progress: progress.clone(),
        });
        self.json_check.open = true;
        let snap = d.buf.snapshot();
        let waker = self.waker.clone();
        jobs::spawn("check-json", move || {
            let res = if lines && chat {
                let mut throttle = Throttle::new(Duration::from_millis(100));
                let mut batch = Vec::new();
                let r = chat_check::check_lines(&snap, &cancel, Some(&progress), |p| {
                    batch.push(JsonProblem {
                        at: p.at,
                        message: p.message.clone(),
                    });
                    if throttle.ready() {
                        data.lock().unwrap().checked.problems.append(&mut batch);
                        waker();
                    }
                });
                match r {
                    Ok(Some(c)) => {
                        let mut g = data.lock().unwrap();
                        g.checked.problems.append(&mut batch);
                        g.checked.lines = c.records;
                        g.checked.values = c.messages;
                        g.checked.capped = c.capped;
                        Ok(None)
                    }
                    Ok(None) => Ok(None),
                    Err(e) => Err(e.to_string()),
                }
            } else if lines {
                let mut throttle = Throttle::new(Duration::from_millis(100));
                let mut batch = Vec::new();
                let r = json_check::check_lines(&snap, &cancel, Some(&progress), |p| {
                    batch.push(p.clone());
                    if throttle.ready() {
                        data.lock().unwrap().checked.problems.append(&mut batch);
                        waker();
                    }
                });
                r.map_err(|e| e.to_string())
            } else {
                Ok(json_check::check_document(&snap, &cancel, Some(&progress)))
            };
            let mut g = data.lock().unwrap();
            match res {
                Ok(Some(c)) => g.checked = c,
                Ok(None) => {}
                Err(e) => g.error = Some(e),
            }
            g.done = true;
            drop(g);
            waker();
        });
    }

    /// Asks for a destination and saves a fixed copy of the checked JSON Lines document.
    pub(crate) fn save_fixed_jsonl_copy(&mut self) {
        if self.json_check.task.is_some() {
            return;
        }
        let name = self
            .docs
            .get(self.active)
            .and_then(|d| d.path.as_ref())
            .and_then(|p| p.file_name())
            .and_then(|n| n.to_str())
            .map(|n| format!("fixed-{n}"))
            .unwrap_or_else(|| "fixed.jsonl".to_string());
        let Some(target) = self.pick_output_file(tr("Save fixed copy…"), &name) else {
            return;
        };
        self.save_fixed_jsonl_copy_to(target);
    }

    /// Writes a fixed copy of the checked JSON Lines document at a path the caller names, which
    /// is how a test reaches the writer without the save dialog.
    pub(crate) fn save_fixed_jsonl_copy_to(&mut self, target: PathBuf) {
        if self.json_check.task.is_some() {
            return;
        }
        let Some(d) = self.docs.get(self.active) else {
            return;
        };
        let Some(r) = d.json_check.as_ref() else {
            return;
        };
        {
            let g = r.data.lock().unwrap();
            if !r.lines || !g.done || g.error.is_some() || r.version != d.version {
                return;
            }
        }
        if d.buf.codec.enc != Encoding::Utf8 {
            return;
        }
        if self.docs.iter().any(|other| {
            other
                .path
                .as_deref()
                .is_some_and(|p| super::same_path(p, &target))
        }) {
            self.error = Some(tr("That file is open in Verilume. Choose another file.").into());
            return;
        }
        let snap = d.buf.snapshot();
        let id = self.spawn_task(
            tr("Saving").into(),
            move |progress: &Progress, cancel: &CancelToken| {
                tasks::write_via_temp(&target, |w| {
                    let Some(report) = json_fix::fix_lines(
                        &snap,
                        w,
                        json_fix::FixOptions::default(),
                        cancel,
                        Some(progress),
                    )?
                    else {
                        return Ok(None);
                    };
                    Ok(Some(trf(
                        "Fixed copy written to {file}: {valid} already valid, {repaired} \
                         repaired, {unrepaired} unrepaired.",
                        &[
                            ("file", &file_name(&target)),
                            ("valid", &fmt_count(report.valid)),
                            ("repaired", &fmt_count(report.repaired)),
                            ("unrepaired", &fmt_count(report.unrepaired)),
                        ],
                    )))
                })
            },
        );
        self.json_check.task = Some(id);
    }

    pub(super) fn json_check_panel(&mut self, ui: &mut egui::Ui) {
        let font = egui::FontId::monospace(self.settings.font_size.min(14.0));
        let (mut close, mut jump, mut rerun, mut fixed) = (false, None, None, false);
        let save_busy = self.json_check.task.is_some();
        {
            let Some(d) = self.docs.get(self.active) else {
                return;
            };
            let Some(r) = &d.json_check else { return };
            let g = r.data.lock().unwrap();
            let n = g.checked.problems.len();
            let stale = r.version != d.version;
            ui.horizontal(|ui| {
                if g.done && n == 0 && g.error.is_none() {
                    if r.chat {
                        ui.colored_label(
                            super::theme::ok_text(ui),
                            trf(
                                "Valid chat records: {n} records",
                                &[("n", &fmt_count(g.checked.lines))],
                            ),
                        );
                    } else {
                        let what = if r.lines {
                            trf("{lines} lines", &[("lines", &fmt_count(g.checked.lines))])
                        } else {
                            trf("{n} values", &[("n", &fmt_count(g.checked.values))])
                        };
                        ui.colored_label(
                            super::theme::ok_text(ui),
                            trf("Valid JSON: {what}", &[("what", &what)]),
                        );
                    }
                } else if r.chat {
                    ui.strong(trf("{n} chat problems", &[("n", &fmt_count(n as u64))]));
                } else {
                    ui.strong(trf("{n} JSON problems", &[("n", &fmt_count(n as u64))]));
                    if !r.lines && n > 0 {
                        ui.weak(tr("(the check stops at the first problem of a document)"));
                    }
                }
                if g.checked.capped {
                    let max = if r.chat {
                        chat_check::PROBLEMS_MAX
                    } else {
                        json_check::PROBLEMS_MAX
                    };
                    ui.label(trf(
                        "(list capped at {n})",
                        &[("n", &fmt_count(max as u64))],
                    ));
                }
                let mut lines = r.lines;
                let mut chat = r.chat;
                ui.radio_value(&mut lines, false, tr("One document"));
                ui.radio_value(&mut lines, true, tr("JSON Lines"));
                if !lines {
                    chat = false;
                }
                ui.add_enabled(lines, egui::Checkbox::new(&mut chat, tr("Chat records")))
                    .on_hover_text(tr(
                        "Check each JSON Lines record as chat messages: roles, content, tool \
                     calls and prompt/completion.",
                    ));
                if lines != r.lines || chat != r.chat {
                    rerun = Some((lines, chat));
                }
                if !g.done {
                    let f = r.progress.fraction();
                    ui.add(
                        egui::ProgressBar::new(f)
                            .desired_width(140.0)
                            .text(format!("{:.0}%", f * 100.0)),
                    );
                    ui.ctx().request_repaint_after(Duration::from_millis(100));
                    if ui.small_button(tr("Cancel")).clicked() {
                        r.cancel.cancel();
                    }
                }
                if stale {
                    ui.colored_label(super::theme::warn_text(ui), tr("stale (document changed)"));
                    if ui.small_button(tr("Run again")).clicked() {
                        rerun = Some((r.lines, r.chat));
                    }
                }
                let can_fix = r.lines
                    && g.done
                    && !stale
                    && g.error.is_none()
                    && n > 0
                    && d.buf.codec.enc == Encoding::Utf8;
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if ui.small_button("×").clicked() {
                        close = true;
                    }
                    if can_fix {
                        let btn = egui::Button::new(tr("Save fixed copy…"));
                        if ui.add_enabled(!save_busy, btn).clicked() {
                            fixed = true;
                        }
                    }
                });
            });
            if let Some(e) = &g.error {
                ui.colored_label(ui.visuals().error_fg_color, e);
            }
            let row_h = ui.ctx().fonts_mut(|f| f.row_height(&font)) + 4.0;
            egui::ScrollArea::vertical()
                .auto_shrink([false, false])
                .show_rows(ui, row_h, n, |ui, range| {
                    for p in &g.checked.problems[range.start.min(n)..range.end.min(n)] {
                        let (line, exact) = d.buf.line_of(p.at);
                        let text = format!(
                            "{}  {}  {}",
                            trf(
                                "line {n}",
                                &[(
                                    "n",
                                    &format!(
                                        "{}{}",
                                        if exact { "" } else { "~" },
                                        fmt_count(line + 1)
                                    )
                                )]
                            ),
                            trf("byte {n}", &[("n", &fmt_count(p.at))]),
                            p.message
                        );
                        if ui
                            .selectable_label(false, egui::RichText::new(text).font(font.clone()))
                            .clicked()
                            && !stale
                        {
                            jump = Some(p.at);
                        }
                    }
                });
        }
        if let Some(off) = jump {
            if let Some(d) = self.docs.get_mut(self.active) {
                d.goto_offset(off);
            }
        }
        if close {
            self.json_check.open = false;
        }
        if fixed {
            self.save_fixed_jsonl_copy();
        }
        if let Some((lines, chat)) = rerun {
            self.check_json_mode(Some(lines), chat);
        }
    }
}
