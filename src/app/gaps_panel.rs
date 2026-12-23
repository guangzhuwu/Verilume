//! Time gaps (Search → Find time gaps…): a list under the text of the places where a log's next
//! timestamp is much later than the one before (or earlier: the clock jumped back), largest
//! first or in file order; click one to go there. The same scan finds their opposite, the storms
//! of lines coming faster than anyone can read them, and the panel lists those instead on request.
//! The status bar shows the time since the previous timestamped line for the caret's line.

use std::sync::{Arc, Mutex};
use std::time::Duration;

use verilume::gaps::{self, Gaps};
use verilume::jobs::{self, CancelToken, Progress};
use verilume::timestamp;

use super::filter_panel::fmt_count;
use super::i18n::{tr, trf};
use super::VerilumeApp;

/// Bytes looked back for the previous line with a timestamp.
const BACK: u64 = 64 * 1024;

/// What a cached list was made from: document, rows, largest first, and whether it listed storms.
type ListKey = (u64, usize, bool, bool);

#[derive(Default)]
pub struct GapsData {
    pub gaps: Gaps,
    pub done: bool,
    pub error: Option<String>,
}

/// The gaps of one document.
pub struct GapsResults {
    pub min_ms: i64,
    pub version: u64,
    /// This scan's own number, which outlives its address: see [`super::next_scan`].
    pub scan: u64,
    pub data: Arc<Mutex<GapsData>>,
    pub cancel: CancelToken,
    pub progress: Progress,
}

impl GapsResults {
    pub fn is_running(&self) -> bool {
        !self.data.lock().unwrap().done
    }
}

pub struct GapsUi {
    pub open: bool,
    /// The smallest gap listed, in seconds.
    pub min_secs: f64,
    pub largest_first: bool,
    /// The list's subject: the storms of lines instead of the silences between them. The same scan
    /// finds both, so switching needs no new pass over the file.
    pub storms: bool,
    /// List order: (document, rows, largest first, storms) and the indices. The self-test reads it
    /// to know what the panel actually listed.
    pub(crate) order: Option<(ListKey, Vec<u32>)>,
    /// Time since the previous timestamped line, for (document, version, line start).
    delta: Option<((u64, u64, u64), Option<i64>)>,
}

impl Default for GapsUi {
    fn default() -> Self {
        GapsUi {
            open: false,
            min_secs: 30.0,
            largest_first: true,
            storms: false,
            order: None,
            delta: None,
        }
    }
}

impl VerilumeApp {
    /// Shows the gaps panel, finding the gaps of the active document if needed.
    pub(crate) fn open_gaps(&mut self) {
        self.gaps.open = true;
        let min_ms = (self.gaps.min_secs * 1000.0) as i64;
        let fresh = self.docs.get(self.active).and_then(|d| {
            d.gaps
                .as_ref()
                .map(|g| g.version == d.version && g.min_ms == min_ms)
        });
        if fresh != Some(true) {
            self.start_gaps();
        }
    }

    pub(crate) fn start_gaps(&mut self) {
        let min_ms = ((self.gaps.min_secs * 1000.0) as i64).max(1);
        let Some(d) = self.docs.get_mut(self.active) else {
            return;
        };
        if !d.is_ready() {
            return;
        }
        if let Some(g) = d.gaps.take() {
            g.cancel.cancel();
        }
        let data = Arc::new(Mutex::new(GapsData::default()));
        let (cancel, progress) = (CancelToken::new(), Progress::new(d.buf.len()));
        d.gaps = Some(GapsResults {
            min_ms,
            version: d.version,
            scan: super::next_scan(),
            data: data.clone(),
            cancel: cancel.clone(),
            progress: progress.clone(),
        });
        let snap = d.buf.snapshot();
        let waker = self.waker.clone();
        jobs::spawn("gaps", move || {
            let partial = |g: &Gaps| {
                data.lock().unwrap().gaps = g.clone();
                waker();
            };
            let r = gaps::scan(&snap, min_ms, &cancel, Some(&progress), partial);
            let mut g = data.lock().unwrap();
            match r {
                Ok(Some(x)) => g.gaps = x,
                Ok(None) => {}
                Err(e) => g.error = Some(e.to_string()),
            }
            g.done = true;
            drop(g);
            waker();
        });
    }

    pub(super) fn gaps_panel(&mut self, ui: &mut egui::Ui) {
        let font = egui::FontId::monospace(self.settings.font_size.min(14.0));
        let (mut close, mut rerun, mut jump) = (false, false, None);
        let (mut secs, mut largest) = (self.gaps.min_secs, self.gaps.largest_first);
        let mut storms = self.gaps.storms;
        {
            let Some(d) = self.docs.get(self.active) else {
                return;
            };
            let Some(r) = &d.gaps else { return };
            let g = r.data.lock().unwrap();
            let stale = r.version != d.version;
            let n = if storms {
                g.gaps.bursts.len()
            } else {
                g.gaps.gaps.len()
            };
            ui.horizontal(|ui| {
                ui.strong(if storms {
                    trf("{n} bursts", &[("n", &fmt_count(n as u64))])
                } else {
                    trf("{n} time gaps", &[("n", &fmt_count(n as u64))])
                });
                // The two lists are the two halves of one scan, so this is a window on the work
                // already done rather than a new question asked of the file.
                ui.selectable_value(&mut storms, false, tr("Quiet"));
                ui.selectable_value(&mut storms, true, tr("Burst"));
                ui.label(tr("of at least"));
                ui.add_enabled(
                    !storms,
                    egui::DragValue::new(&mut secs)
                        .range(0.001..=86_400.0 * 30.0)
                        .speed(1.0)
                        .suffix(" s"),
                );
                ui.checkbox(&mut largest, tr("Largest first"));
                if if storms {
                    g.gaps.burst_capped
                } else {
                    g.gaps.capped
                } {
                    ui.label(trf(
                        "(list capped at {n})",
                        &[(
                            "n",
                            &fmt_count(if storms {
                                gaps::BURSTS_MAX as u64
                            } else {
                                gaps::GAPS_MAX as u64
                            }),
                        )],
                    ));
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
                        rerun = true;
                    }
                }
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if ui.small_button("×").clicked() {
                        close = true;
                    }
                });
            });
            if let Some(e) = &g.error {
                ui.colored_label(ui.visuals().error_fg_color, e);
            }
            if n == 0 {
                if g.done && g.gaps.stamped == 0 {
                    ui.weak(tr("No timestamps found at the start of the file's lines."));
                } else if g.done {
                    ui.weak(if storms {
                        tr("No storms of ten lines in a second.")
                    } else {
                        tr("No gaps that long.")
                    });
                }
            } else {
                let key = (d.id, n, largest, storms);
                if self.gaps.order.as_ref().map(|o| o.0) != Some(key) {
                    let mut idx: Vec<u32> = (0..n as u32).collect();
                    if largest {
                        if storms {
                            idx.sort_by_key(|&i| {
                                std::cmp::Reverse(g.gaps.bursts[i as usize].lines)
                            });
                        } else {
                            idx.sort_by_key(|&i| {
                                std::cmp::Reverse(g.gaps.gaps[i as usize].ms().abs())
                            });
                        }
                    }
                    self.gaps.order = Some((key, idx));
                }
                let order = &self.gaps.order.as_ref().expect("order").1;
                let row_h = ui.ctx().fonts_mut(|f| f.row_height(&font)) + 4.0;
                let dated = g.gaps.dated;
                egui::ScrollArea::vertical()
                    .auto_shrink([false, false])
                    .show_rows(ui, row_h, n, |ui, range| {
                        for &i in &order[range.start.min(n)..range.end.min(n)] {
                            let (text, at, back) = if storms {
                                let b = g.gaps.bursts[i as usize];
                                let (num, exact) = d.buf.line_of(b.start);
                                let from = timestamp::stamp_text_at(&d.buf, b.start)
                                    .unwrap_or_else(|| timestamp::format_key(b.from, dated, true));
                                (storm_row(b, &from, num, exact), b.start, false)
                            } else {
                                let gap = g.gaps.gaps[i as usize];
                                let (num, exact) = d.buf.line_of(gap.after);
                                let back = gap.ms() < 0;
                                (
                                    format!(
                                        "{:>18}   {} → {}   {}{}",
                                        timestamp::format_delta(gap.ms()),
                                        timestamp::format_key(gap.from, dated, true),
                                        timestamp::format_key(gap.to, dated, true),
                                        line_at(num, exact),
                                        if back {
                                            format!("  {}", tr("(clock went back)"))
                                        } else {
                                            String::new()
                                        },
                                    ),
                                    gap.after,
                                    back,
                                )
                            };
                            let mut rt = egui::RichText::new(text).font(font.clone());
                            if back {
                                rt = rt.color(super::theme::warn_text(ui));
                            }
                            if ui.selectable_label(false, rt).clicked() && !stale {
                                jump = Some(at);
                            }
                        }
                    });
            }
        }
        if let Some(off) = jump {
            if let Some(d) = self.docs.get_mut(self.active) {
                d.goto_offset(off);
            }
        }
        if close {
            self.gaps.open = false;
        }
        self.gaps.largest_first = largest;
        self.gaps.storms = storms;
        if secs != self.gaps.min_secs {
            self.gaps.min_secs = secs;
            rerun = true;
        }
        if rerun {
            self.start_gaps();
        }
    }

    /// Time from the previous line with a timestamp to the caret's line, for logs (cached).
    pub(crate) fn caret_time_delta(&mut self) -> Option<i64> {
        let d = self.docs.get(self.active)?;
        if !d.is_ready()
            || d.hex
            || d.table
            || d.effective_lang() != crate::view::highlight::Lang::Log
        {
            return None;
        }
        let (ls, _, _) = d.line_bounds(d.view.caret, BACK)?;
        let key = (d.id, d.version, ls);
        if let Some((k, v)) = self.gaps.delta {
            if k == key {
                return v;
            }
        }
        let v = prev_delta(&d.buf, ls);
        self.gaps.delta = Some((key, v));
        v
    }
}

/// Where a row of either list points in the file, with the tilde that says the number was counted
/// rather than read from an index.
fn line_at(line: u64, exact: bool) -> String {
    trf(
        "line {n}",
        &[(
            "n",
            &format!("{}{}", if exact { "" } else { "~" }, fmt_count(line + 1)),
        )],
    )
}

/// A storm's row: how many lines came at once, the time the storm opened with as the file writes
/// it, how long it took, and where in the file it stands. A storm is a stretch rather than a seam,
/// so it is read for its thickness and length, not for a pair of times a second apart.
fn storm_row(b: gaps::Burst, from: &str, line: u64, exact: bool) -> String {
    format!(
        "{:>18}   {}   {:>12}   {}",
        trf("{n} lines", &[("n", &fmt_count(b.lines as u64))]),
        from,
        timestamp::format_span(b.ms),
        line_at(line, exact),
    )
}

/// Milliseconds between the timestamp of the line at `ls` and that of the nearest line above it
/// with one (within [`BACK`] bytes).
fn prev_delta(buf: &verilume::text::TextBuf, ls: u64) -> Option<i64> {
    let here = timestamp::stamp_at(buf, ls)?;
    let codec = buf.codec;
    let unit = codec.unit() as u64;
    let lo = ls.saturating_sub(BACK);
    let lo = lo - lo % unit;
    let b = buf.read(lo..ls)?;
    // Line starts above `ls`, nearest first.
    let mut end = b.len().saturating_sub(unit as usize);
    loop {
        let start = match codec.rfind_nl(&b[..end], lo) {
            Some(i) => i + unit as usize,
            None if lo == 0 => 0,
            None => return None,
        };
        let line = &b[start..end];
        let text =
            codec.decode_lossy(&line[..line.len().min(640) - line.len().min(640) % unit as usize]);
        if let Some(prev) = timestamp::parse(&text) {
            if prev.has_date != here.has_date {
                return None;
            }
            let ms = if prev.tz.is_some() && here.tz.is_some() {
                here.utc_ms() - prev.utc_ms()
            } else {
                here.ms - prev.ms
            };
            return Some(ms);
        }
        if start == 0 {
            return None;
        }
        end = start - unit as usize;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::document::Document;

    /// A storm's row carries what a stretch says: how thick it was, the time as the file wrote it,
    /// how long it took, and where it stands. Not a pair of times a second apart, which is what a
    /// seam between two lines is read for.
    #[test]
    fn a_storm_row_reads_as_a_stretch_and_not_a_seam() {
        let b = gaps::Burst {
            start: 22,
            end: 400,
            from: 3_600_000,
            ms: 550,
            lines: 12,
        };
        let row = storm_row(b, "2024-05-01 10:00:00.000", 2, true);
        assert!(row.contains("12"), "{row}");
        assert!(row.contains("2024-05-01 10:00:00.000"), "{row}");
        assert!(row.contains("550 ms"), "{row}");
        assert!(!row.contains('~'), "a counted line number: {row}");
        assert!(storm_row(b, "10:00:00.000", 2, false).contains('~'));
    }

    /// Paints the panel once, which is what builds the list a person sees. The texture deltas are
    /// handed back and dropped, since the test reads no pixels.
    fn paint(app: &mut VerilumeApp) {
        let ctx = egui::Context::default();
        ctx.run_ui(Default::default(), |ctx| {
            egui::Window::new("gaps").show(ctx, |ui| app.gaps_panel(ui));
        })
        .textures_delta
        .clear();
    }

    /// The panel lists both halves of the one scan it was given. Two storms and two silences of the
    /// same count, sized so that each largest-first order is the other subject's reversed: only a
    /// list made for the subject on screen can come out right.
    #[test]
    fn the_panel_switches_between_the_two_halves_of_one_scan() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("storm.log");
        let at = |h: &str, n: u32, each: i64| -> String {
            (0..n)
                .map(|i| format!("2024-05-01 {h}:00.{:03} e{i}\n", i as i64 * each))
                .collect()
        };
        std::fs::write(
            &path,
            format!(
                "{}{}2024-05-01 10:05:00.000 last\n",
                at("10:00", 12, 80),
                at("10:04", 20, 15)
            ),
        )
        .unwrap();
        let mut app = crate::app::test_app();
        let o = crate::app::open_worker(&path, None, verilume::file::OpenMode::Auto).unwrap();
        let mut d = Document::loading(7, o.path.clone());
        d.install(o.source, o.detected, None, app.waker.clone());
        let g = verilume::gaps::scan(&d.buf, 30_000, &CancelToken::new(), None, |_| {})
            .unwrap()
            .unwrap();
        assert_eq!((g.bursts.len(), g.gaps.len()), (2, 2), "{g:?}");
        let g2 = g.clone();
        d.gaps = Some(GapsResults {
            min_ms: 30_000,
            version: d.version,
            scan: super::super::next_scan(),
            data: Arc::new(Mutex::new(GapsData {
                gaps: g,
                done: true,
                error: None,
            })),
            cancel: CancelToken::new(),
            progress: Progress::new(d.buf.len()),
        });
        app.docs.push(d);
        // The app opens with a document of its own, so the tab under the panel is the last one.
        app.active = app.docs.len() - 1;
        app.gaps.open = true;
        app.gaps.storms = true;
        paint(&mut app);
        let listed = app.gaps.order.clone().expect("no storms were listed");
        assert!(listed.0 .3, "the subject is part of the cache key");
        // "Largest first" sizes a storm by the lines that came at once: the twenty-line one leads.
        assert_eq!(listed.1, vec![1, 0], "{:?}", g2.bursts);
        // The other subject, the same frame: the cached order of the storms is no order of theirs.
        app.gaps.storms = false;
        paint(&mut app);
        let listed = app.gaps.order.clone().expect("no gaps were listed");
        assert!(!listed.0 .3, "the subject changed");
        // And the longest silence is the one before the storm, which leads this list instead.
        assert_eq!(listed.1, vec![0, 1], "{:?}", g2.gaps);
    }
}
