//! Scripted GUI benchmark (`verilume --bench-ui FILE [--report OUT]`): opens a file, measures time
//! to first paint, frame times while scrolling during background indexing, go-to latency before
//! and after indexing, and idle memory; the `cycles` scenario opens and closes the fixture a
//! committed number of times and judges the last round's post-close idle footprint against the
//! allowance over the first round's. Writes a plain-text report and exits.

use std::fmt::Write as _;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use verilume::jobs::human_bytes;
use verilume::text::rows;

use crate::app::VerilumeApp;

/// A scenario that judges its own numbers (the cycles run) sets this, and `main` turns it into
/// exit status 1: a footprint that grew across the cycle is a failed run, not a report to read.
pub static FAILED: AtomicBool = AtomicBool::new(false);

/// How many times a `cycles` run opens and closes the fixture. Committed here and as the
/// `cycle_rounds` rule in `bench/gate/thresholds.json`; a unit test ties the two.
pub const CYCLE_ROUNDS: usize = 6;

/// The allowance a `cycles` run grants its last round over the first round's post-close idle
/// footprint, in percent of that first figure. Also the `cycle_growth_pct` rule in
/// `bench/gate/thresholds.json`, tied to this constant by a test.
pub const CYCLE_GROWTH_ALLOWANCE_PCT: f64 = 10.0;

/// Bytes in the single over-long line probed after the scroll scenario: larger than the filter
/// line caps, so a layout or draw that scans a whole line on the UI thread shows up in
/// `long_line_max_ms` instead of passing as an ordinary frame.
pub const LONG_LINE_BYTES: usize = 32 * 1024 * 1024;

/// How many Page Down frames the over-long-line probe samples.
const LONG_LINE_STEPS: usize = 5;

/// Frames the probe waits for the over-long document to paint or finish indexing before it
/// records a failure figure and moves on.
const LONG_LINE_WAIT_FRAMES: usize = 1800;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Phase {
    Open,
    WaitFirstPaint,
    GotoBeforeIndex,
    ScrollWhileIndexing,
    WaitIndex,
    GotoAfterIndex,
    ScrollAfterIndex,
    Idle,
    Done,
    SearchStart,
    SearchWait,
    FindNext,
    EditInsert,
    SaveWait,
    CloseDuring,
    CycleOpen,
    CycleLoad,
    CycleSettle,
    CycleClose,
    CycleClosed,
    LongLineOpen,
    LongLineWaitPaint,
    LongLineWaitIndex,
    LongLineScroll,
    LongLineDone,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Scenario {
    Scroll,
    Search(String),
    Edit,
    View {
        hex: bool,
        wrap: bool,
    },
    /// Close the window while a Find All (`replace == false`) or an on-disk Replace All runs.
    CloseDuring {
        replace: bool,
    },
    /// Open and close the fixture `CYCLE_ROUNDS` times in one process; the last round's
    /// post-close idle footprint is judged against the allowance over the first round's.
    Cycles,
}

pub struct BenchUi {
    file: PathBuf,
    report: PathBuf,
    phase: Phase,
    n: usize,
    open_at: Option<Instant>,
    first_paint: Option<Duration>,
    open_worker: Option<Duration>,
    act: bool,
    goto_pre: Vec<f32>,
    goto_post: Vec<f32>,
    scroll_indexing: Vec<f32>,
    scroll_idle: Vec<f32>,
    rng: u64,
    log: String,
    idle_mem: Option<u64>,
    index_time: Option<Duration>,
    index_mem: usize,
    pub screenshot: Option<PathBuf>,
    /// Where to also write the run as JSON the benchmark gate reads (`--bench-json`); the report
    /// stays the readable one. Frame time and idle memory only exist here, so this is what lets a
    /// GUI regression block a merge.
    pub json: Option<PathBuf>,
    pub scenario: Scenario,
    t_phase: Option<Instant>,
    cycle_round: usize,
    cycle_size: Option<u64>,
    cycle_lines: Option<(u64, bool)>,
    cycle_open: Vec<u64>,
    cycle_closed: Vec<u64>,
    long_line_max: Option<f32>,
    main_doc: Option<u64>,
    probe_path: Option<PathBuf>,
    long_line_steps: usize,
}

/// The average, p99 and max of a set of frame times, as three named numbers.
fn frame_stats(mm: &mut Vec<(String, f64)>, key: &str, v: &[f32]) {
    if v.is_empty() {
        return;
    }
    let mut s = v.to_vec();
    s.sort_by(|a, b| a.partial_cmp(b).unwrap());
    let avg = s.iter().sum::<f32>() as f64 / s.len() as f64;
    let p99 = s[((s.len() as f32 * 0.99) as usize).min(s.len() - 1)] as f64;
    mm.push((format!("{key}_avg_ms"), avg));
    mm.push((format!("{key}_p99_ms"), p99));
    mm.push((format!("{key}_max_ms"), s[s.len() - 1] as f64));
}

fn stats(v: &[f32]) -> String {
    if v.is_empty() {
        return "n/a".into();
    }
    let mut s = v.to_vec();
    s.sort_by(|a, b| a.partial_cmp(b).unwrap());
    let avg = s.iter().sum::<f32>() / s.len() as f32;
    let p99 = s[((s.len() as f32 * 0.99) as usize).min(s.len() - 1)];
    format!(
        "n={} avg={:.2} ms p99={:.2} ms max={:.2} ms",
        s.len(),
        avg,
        p99,
        s[s.len() - 1]
    )
}

impl BenchUi {
    pub fn new(file: PathBuf, report: PathBuf) -> BenchUi {
        BenchUi {
            file,
            report,
            phase: Phase::Open,
            n: 0,
            open_at: None,
            first_paint: None,
            open_worker: None,
            act: false,
            goto_pre: Vec::new(),
            goto_post: Vec::new(),
            scroll_indexing: Vec::new(),
            scroll_idle: Vec::new(),
            rng: 0x1234_5678,
            log: String::new(),
            idle_mem: None,
            index_time: None,
            index_mem: 0,
            screenshot: None,
            json: None,
            scenario: Scenario::Scroll,
            t_phase: None,
            cycle_round: 1,
            cycle_size: None,
            cycle_lines: None,
            cycle_open: Vec::new(),
            cycle_closed: Vec::new(),
            long_line_max: None,
            main_doc: None,
            probe_path: None,
            long_line_steps: 0,
        }
    }

    fn rand(&mut self) -> u64 {
        self.rng ^= self.rng << 13;
        self.rng ^= self.rng >> 7;
        self.rng ^= self.rng << 17;
        self.rng
    }

    fn set(&mut self, p: Phase) {
        self.phase = p;
        self.n = 0;
    }

    pub fn before_frame(&mut self, app: &mut VerilumeApp, ctx: &egui::Context) {
        ctx.request_repaint();
        self.act = false;
        self.n += 1;
        match self.phase {
            Phase::Open => {
                self.open_at = Some(Instant::now());
                app.open_path(self.file.clone());
                self.set(Phase::WaitFirstPaint);
            }
            Phase::WaitFirstPaint => {
                if let Some(d) = app.active_doc() {
                    if let (Some(fp), Some(o)) = (d.view.first_paint, self.open_at) {
                        self.first_paint = Some(fp.duration_since(o));
                        self.open_worker = d.open_elapsed;
                        let next = match self.scenario {
                            Scenario::Scroll => Phase::GotoBeforeIndex,
                            Scenario::Search(_) => Phase::SearchStart,
                            Scenario::Edit => Phase::EditInsert,
                            Scenario::View { hex, wrap } => {
                                d.hex = hex;
                                d.view.wrap = wrap;
                                Phase::Idle
                            }
                            Scenario::CloseDuring { .. } => Phase::CloseDuring,
                            Scenario::Cycles => Phase::CycleLoad,
                        };
                        self.set(next);
                    }
                }
            }
            Phase::GotoBeforeIndex => {
                let r = self.rand();
                let Some(d) = app.active_doc() else { return };
                if d.buf.index.is_done() || self.n > 10 {
                    self.set(Phase::ScrollWhileIndexing);
                    return;
                }
                let (lines, _) = d.buf.line_count();
                d.goto_line(1 + r % lines.max(1));
                self.act = true;
            }
            Phase::ScrollWhileIndexing => {
                let Some(d) = app.active_doc() else { return };
                if d.buf.index.is_done() || self.n > 600 {
                    self.set(Phase::WaitIndex);
                    return;
                }
                page_down(d);
                self.act = true;
            }
            Phase::WaitIndex => {
                let Some(d) = app.active_doc() else { return };
                if d.buf.index.is_done() {
                    self.index_time = d.buf.index.finished_after();
                    self.index_mem = d.buf.index.memory_bytes();
                    self.set(Phase::GotoAfterIndex);
                }
            }
            Phase::GotoAfterIndex => {
                let r = self.rand();
                let Some(d) = app.active_doc() else { return };
                if self.n > 30 {
                    self.set(Phase::ScrollAfterIndex);
                    return;
                }
                let (lines, _) = d.buf.line_count();
                d.goto_line(1 + r % lines.max(1));
                self.act = true;
            }
            Phase::ScrollAfterIndex => {
                let Some(d) = app.active_doc() else { return };
                if self.n > 300 {
                    self.set(Phase::Idle);
                    return;
                }
                page_down(d);
                self.act = true;
            }
            Phase::Idle => {
                if self.n == 20 && self.screenshot.is_some() {
                    ctx.send_viewport_cmd(egui::ViewportCommand::Screenshot(
                        egui::UserData::default(),
                    ));
                }
                let shot = ctx.input(|i| {
                    i.raw.events.iter().find_map(|e| match e {
                        egui::Event::Screenshot { image, .. } => Some(image.clone()),
                        _ => None,
                    })
                });
                if let (Some(img), Some(path)) = (shot, self.screenshot.as_ref()) {
                    let rgba: Vec<u8> = img
                        .pixels
                        .iter()
                        .flat_map(|c| c.to_srgba_unmultiplied())
                        .collect();
                    let _ = write_png(path, img.size[0] as u32, img.size[1] as u32, &rgba);
                }
                if self.n > 60 {
                    self.idle_mem = verilume::sysinfo::private_bytes();
                    if self.scenario == Scenario::Scroll {
                        self.main_doc = app.docs.get(app.active).map(|d| d.id);
                        self.set(Phase::LongLineOpen);
                        return;
                    }
                    self.write_report(app);
                    self.set(Phase::Done);
                    ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                }
            }
            Phase::LongLineOpen => {
                let path = std::env::temp_dir().join(format!(
                    "verilume-bench-longline-{}.txt",
                    std::process::id()
                ));
                match write_long_line(&path, LONG_LINE_BYTES) {
                    Ok(()) => {
                        let path = std::fs::canonicalize(&path).unwrap_or(path);
                        self.probe_path = Some(path.clone());
                        app.open_path(path);
                        self.set(Phase::LongLineWaitPaint);
                    }
                    Err(e) => {
                        let _ =
                            writeln!(self.log, "over-long line probe could not be written: {e}");
                        self.long_line_max = Some(1_000_000.0);
                        self.set(Phase::LongLineDone);
                    }
                }
            }
            Phase::LongLineWaitPaint => {
                let painted = app.active_doc().is_some_and(|d| {
                    d.path.as_deref() == self.probe_path.as_deref() && d.view.first_paint.is_some()
                });
                if painted {
                    self.set(Phase::LongLineWaitIndex);
                } else if self.n > LONG_LINE_WAIT_FRAMES {
                    let _ = writeln!(self.log, "over-long line probe never painted");
                    self.long_line_max = Some(1_000_000.0);
                    self.set(Phase::LongLineDone);
                } else {
                    self.act = true;
                }
            }
            Phase::LongLineWaitIndex => {
                let indexed = app.active_doc().is_some_and(|d| {
                    d.path.as_deref() == self.probe_path.as_deref() && d.buf.index.is_done()
                });
                if indexed {
                    self.long_line_steps = 0;
                    self.set(Phase::LongLineScroll);
                } else if self.n > LONG_LINE_WAIT_FRAMES {
                    let _ = writeln!(self.log, "over-long line probe was never indexed");
                    self.long_line_max = Some(1_000_000.0);
                    self.set(Phase::LongLineDone);
                }
            }
            Phase::LongLineScroll => {
                if self.long_line_steps >= LONG_LINE_STEPS {
                    self.set(Phase::LongLineDone);
                    return;
                }
                let Some(d) = app.active_doc() else { return };
                page_down(d);
                self.long_line_steps += 1;
                self.act = true;
            }
            Phase::LongLineDone => {
                if let Some(path) = self.probe_path.take() {
                    let _ = std::fs::remove_file(path);
                }
                if let Some(id) = self.main_doc {
                    if let Some(i) = app.docs.iter().position(|d| d.id == id) {
                        app.active = i;
                    }
                }
                self.write_report(app);
                self.set(Phase::Done);
                ctx.send_viewport_cmd(egui::ViewportCommand::Close);
            }
            Phase::Done => {}
            Phase::CloseDuring => {
                let Scenario::CloseDuring { replace } = self.scenario.clone() else {
                    return;
                };
                if self.n == 1 {
                    // Rare enough that Find All is not capped early.
                    app.search.query.pattern = if replace {
                        "timeout".into()
                    } else {
                        "timeout connection".into()
                    };
                    app.search.query.case_sensitive = true;
                    if replace {
                        app.search.replace_with = "TIMEOUT!".into();
                        app.replace_all();
                    } else {
                        app.find_all();
                    }
                    return;
                }
                if replace && app.test_has_confirm() {
                    // "More than 50,000 matches" prompt: accept the on-disk replace.
                    let id = app.active_doc().map(|d| d.id).unwrap_or(0);
                    app.test_dismiss();
                    app.replace_on_disk(id, false);
                    return;
                }
                let progress = app.active_doc().map(|d| match (&d.save_job, &d.results) {
                    (Some(j), _) if j.label == "Replacing" => j.progress.fraction(),
                    (_, Some(r)) if !replace => r.progress.fraction(),
                    _ => 0.0,
                });
                if let Some(p) = progress {
                    if p > 0.05 {
                        let _ = writeln!(
                            self.log,
                            "closing at {:.0}% of the {}",
                            p * 100.0,
                            if replace { "replace" } else { "search" }
                        );
                        self.write_report(app);
                        self.set(Phase::Done);
                        ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                    }
                }
            }
            Phase::SearchStart => {
                let Scenario::Search(p) = self.scenario.clone() else {
                    return;
                };
                app.search.query.pattern = p;
                app.open_search(false);
                self.t_phase = Some(Instant::now());
                app.find_all();
                self.set(Phase::SearchWait);
            }
            Phase::SearchWait => {
                let Some(d) = app.active_doc() else { return };
                let Some(r) = &d.results else { return };
                let g = r.data.lock().unwrap();
                if g.done {
                    let n = g.matches.len();
                    drop(g);
                    let t = self.t_phase.map(|t| t.elapsed()).unwrap_or_default();
                    let mb = d.buf.len() as f64 / 1048576.0;
                    let _ = writeln!(
                        self.log,
                        "find all: {n} matches in {:.3} s ({:.0} MB/s, through the GUI job)",
                        t.as_secs_f64(),
                        mb / t.as_secs_f64().max(1e-9)
                    );
                    self.set(Phase::FindNext);
                }
            }
            Phase::FindNext => {
                if self.n <= 5 {
                    app.find_next(true);
                    self.act = true;
                } else {
                    let caret = app.active_doc().map(|d| d.view.caret).unwrap_or(0);
                    let _ = writeln!(self.log, "after 5x F3 caret at offset {caret}");
                    self.set(Phase::Idle);
                }
            }
            Phase::EditInsert => {
                let Some(d) = app.active_doc() else { return };
                let indexing = !d.buf.index.is_done();
                d.set_caret(d.min_caret(), false);
                d.insert_text("EDITED BY VERILUME BENCH\n");
                let _ = writeln!(
                    self.log,
                    "inserted text at start (index still running: {indexing}); saving"
                );
                self.t_phase = Some(Instant::now());
                app.save(false);
                self.set(Phase::SaveWait);
            }
            Phase::SaveWait => {
                let Some(d) = app.active_doc() else { return };
                if d.save_job.is_none() && d.is_ready() && !d.is_modified() {
                    let t = self.t_phase.map(|t| t.elapsed()).unwrap_or_default();
                    let head = d
                        .path
                        .as_ref()
                        .and_then(|p| std::fs::read(p).ok().map(|b| b[..b.len().min(24)].to_vec()));
                    let _ = writeln!(
                        self.log,
                        "save finished in {:.3} s; file now starts with {:?}; new size {}",
                        t.as_secs_f64(),
                        head.map(|h| String::from_utf8_lossy(&h).into_owned()),
                        d.buf.len()
                    );
                    self.set(Phase::Idle);
                } else if self.n > 20_000 {
                    let _ = writeln!(self.log, "save did not finish; state {:?}", d.state);
                    self.set(Phase::Idle);
                }
            }
            Phase::CycleOpen => {
                if self.n == 1 {
                    app.open_path(self.file.clone());
                    return;
                }
                let painted = app
                    .active_doc()
                    .is_some_and(|d| d.path.is_some() && d.view.first_paint.is_some());
                if painted {
                    self.set(Phase::CycleLoad);
                } else if self.n > 4_000 {
                    let _ = writeln!(
                        self.log,
                        "cycle verdict: FAIL round {} was not painted in 4000 frames",
                        self.cycle_round
                    );
                    FAILED.store(true, Ordering::Relaxed);
                    self.write_report(app);
                    self.set(Phase::Done);
                    ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                }
            }
            Phase::CycleLoad => {
                let Some(d) = app.active_doc() else { return };
                if d.buf.index.is_done() {
                    self.set(Phase::CycleSettle);
                } else if self.n > 20_000 {
                    let _ = writeln!(
                        self.log,
                        "cycle {}: index did not finish in 20000 frames; sampled anyway",
                        self.cycle_round
                    );
                    self.set(Phase::CycleSettle);
                }
            }
            Phase::CycleSettle => {
                if self.n <= 30 {
                    return;
                }
                let Some(d) = app.active_doc() else { return };
                if self.cycle_size.is_none() {
                    self.cycle_size = Some(d.buf.len());
                    self.cycle_lines = Some(d.buf.line_count());
                }
                match verilume::sysinfo::private_bytes() {
                    Some(m) => {
                        self.cycle_open.push(m);
                        let _ = writeln!(
                            self.log,
                            "cycle {}: open idle {}",
                            self.cycle_round,
                            human_bytes(m)
                        );
                    }
                    None => {
                        let _ = writeln!(
                            self.log,
                            "cycle {}: open idle n/a (no private-memory counter)",
                            self.cycle_round
                        );
                    }
                }
                self.set(Phase::CycleClose);
            }
            Phase::CycleClose => {
                if self.n == 1 {
                    let ids: Vec<u64> = app.docs.iter().map(|d| d.id).collect();
                    for id in ids {
                        app.close_tab(id, true);
                    }
                }
                self.set(Phase::CycleClosed);
            }
            Phase::CycleClosed => {
                if self.n <= 60 {
                    return;
                }
                match verilume::sysinfo::private_bytes() {
                    Some(m) => {
                        self.cycle_closed.push(m);
                        let _ = writeln!(
                            self.log,
                            "cycle {}: closed idle {}",
                            self.cycle_round,
                            human_bytes(m)
                        );
                    }
                    None => {
                        let _ = writeln!(
                            self.log,
                            "cycle {}: closed idle n/a (no private-memory counter)",
                            self.cycle_round
                        );
                    }
                }
                if self.cycle_round < CYCLE_ROUNDS {
                    self.cycle_round += 1;
                    self.set(Phase::CycleOpen);
                    return;
                }
                self.idle_mem = self.cycle_closed.last().copied();
                match self.cycle_verdict() {
                    Some((line, pass)) => {
                        let _ = writeln!(self.log, "{line}");
                        if !pass {
                            FAILED.store(true, Ordering::Relaxed);
                        }
                    }
                    None => {
                        let _ = writeln!(
                            self.log,
                            "cycle verdict: not measured (no private-memory counter)"
                        );
                    }
                }
                self.write_report(app);
                self.set(Phase::Done);
                ctx.send_viewport_cmd(egui::ViewportCommand::Close);
            }
        }
    }

    /// The cycles scenario's own verdict: the last round's post-close idle footprint against the
    /// allowance over the first round's. Returns the report line and whether the run passed, and
    /// `None` when the platform gave no counter to judge.
    fn cycle_verdict(&self) -> Option<(String, bool)> {
        let first = *self.cycle_closed.first()?;
        let last = *self.cycle_closed.last()?;
        let growth = last as f64 - first as f64;
        let pct = if first == 0 {
            0.0
        } else {
            growth * 100.0 / first as f64
        };
        let pass = self.cycle_closed.len() == CYCLE_ROUNDS && pct <= CYCLE_GROWTH_ALLOWANCE_PCT;
        let sign = if growth < 0.0 { "-" } else { "+" };
        let line = format!(
            "cycle verdict: {} after {} rounds: growth {}{} ({pct:+.1}%) against the {}% allowance \
             over the first round's closed idle {} (last round's closed idle {})",
            if pass { "PASS" } else { "FAIL" },
            self.cycle_closed.len(),
            sign,
            human_bytes(growth.abs() as u64),
            CYCLE_GROWTH_ALLOWANCE_PCT,
            human_bytes(first),
            human_bytes(last),
        );
        Some((line, pass))
    }

    pub fn after_frame(&mut self, app: &mut VerilumeApp, _ctx: &egui::Context, ms: f32) {
        if !self.act {
            return;
        }
        match self.phase {
            Phase::GotoBeforeIndex => self.goto_pre.push(ms),
            Phase::ScrollWhileIndexing => self.scroll_indexing.push(ms),
            Phase::GotoAfterIndex => self.goto_post.push(ms),
            Phase::ScrollAfterIndex => self.scroll_idle.push(ms),
            Phase::FindNext => self.goto_post.push(ms),
            Phase::LongLineWaitPaint => {
                let painted = app.active_doc().is_some_and(|d| {
                    d.path.as_deref() == self.probe_path.as_deref() && d.view.first_paint.is_some()
                });
                if painted {
                    self.record_long_line(ms);
                }
            }
            Phase::LongLineScroll => self.record_long_line(ms),
            _ => {}
        }
    }

    fn record_long_line(&mut self, ms: f32) {
        self.long_line_max = Some(self.long_line_max.map_or(ms, |m| m.max(ms)));
    }

    fn write_report(&mut self, app: &VerilumeApp) {
        // The cycles scenario ends with every document closed; the untitled tab that remains is
        // not the fixture the report describes.
        let d = app.docs.get(app.active).filter(|d| d.path.is_some());
        let mut s = String::new();
        let _ = writeln!(s, "Verilume GUI benchmark");
        let _ = writeln!(s, "file: {}", self.file.display());
        if let Some(d) = d {
            let _ = writeln!(
                s,
                "size: {} ({} bytes), backing: {}, encoding: {}",
                human_bytes(d.buf.len()),
                d.buf.len(),
                d.buf.source.kind_name(),
                d.buf.codec.enc.name()
            );
            let (lines, exact) = d.buf.line_count();
            let _ = writeln!(s, "lines: {}{}", if exact { "" } else { "~" }, lines);
        } else if let (Some(size), Some((lines, exact))) = (self.cycle_size, self.cycle_lines) {
            let _ = writeln!(s, "size: {} ({} bytes)", human_bytes(size), size);
            let _ = writeln!(s, "lines: {}{}", if exact { "" } else { "~" }, lines);
        }
        if let Some(f) = app.first_frame {
            let _ = writeln!(s, "startup -> first frame: {:.1} ms", f.as_secs_f64() * 1e3);
        }
        if let Some(o) = self.open_worker {
            let _ = writeln!(s, "open + detect (worker): {:.1} ms", o.as_secs_f64() * 1e3);
        }
        if let Some(fp) = self.first_paint {
            let _ = writeln!(
                s,
                "open request -> first screen of text: {:.1} ms",
                fp.as_secs_f64() * 1e3
            );
        }
        let _ = writeln!(
            s,
            "go-to line before indexing (frame time incl. jump+layout): {}",
            stats(&self.goto_pre)
        );
        let _ = writeln!(
            s,
            "page-down frames while indexing: {}",
            stats(&self.scroll_indexing)
        );
        if let Some(t) = self.index_time {
            let mb = d.map(|d| d.buf.len()).unwrap_or(0) as f64 / (1024.0 * 1024.0);
            let _ = writeln!(
                s,
                "background index: {:.2} s ({:.0} MB/s), index memory {}",
                t.as_secs_f64(),
                mb / t.as_secs_f64().max(1e-9),
                human_bytes(self.index_mem as u64)
            );
        }
        let _ = writeln!(
            s,
            "go-to line after indexing (frame time): {}",
            stats(&self.goto_post)
        );
        let _ = writeln!(
            s,
            "page-down frames after indexing: {}",
            stats(&self.scroll_idle)
        );
        if let Some(m) = self.idle_mem {
            let _ = writeln!(s, "idle private memory: {}", human_bytes(m));
        }
        if let Some(m) = self.long_line_max {
            let _ = writeln!(
                s,
                "over-long line ({} MiB, one line): worst frame {:.2} ms",
                LONG_LINE_BYTES / (1024 * 1024),
                m
            );
        }
        s.push_str(&self.log);
        let _ = std::fs::write(&self.report, s);
        if let Some(out) = &self.json {
            let mut mm: Vec<(String, f64)> = Vec::new();
            // Every launch stage this run reached, under the key the gate budgets it. The frame
            // is one of them: the clock marks it in the same frame it used to be pushed from.
            for (key, ms) in app.startup.reported() {
                mm.push((key.to_string(), ms));
            }
            // What each stage's own work cost, which is the number a change can add to without
            // moving the launch total enough for its ratio to notice.
            for (key, ms) in app.startup.costs() {
                mm.push((key.to_string(), ms));
            }
            if let Ok(len) = std::env::current_exe()
                .and_then(|p| p.metadata())
                .map(|m| m.len())
            {
                mm.extend(binary_size_metrics(len));
            }
            if let Some(fp) = self.first_paint {
                mm.push(("first_paint_ms".into(), fp.as_secs_f64() * 1e3));
            }
            frame_stats(&mut mm, "goto_before", &self.goto_pre);
            frame_stats(&mut mm, "scroll_indexing", &self.scroll_indexing);
            frame_stats(&mut mm, "goto_after", &self.goto_post);
            frame_stats(&mut mm, "scroll_idle", &self.scroll_idle);
            if let Some(t) = self.index_time {
                mm.push(("index_s".into(), t.as_secs_f64()));
                mm.push(("index_memory_bytes".into(), self.index_mem as f64));
            }
            if let Some(o) = self.open_worker {
                mm.push(("open_worker_ms".into(), o.as_secs_f64() * 1e3));
            }
            if let Some(m) = self.idle_mem {
                mm.push(("idle_bytes".into(), m as f64));
            }
            if let Some(m) = self.long_line_max {
                mm.push(("long_line_max_ms".into(), m as f64));
            }
            if let (Some(&first), Some(&last)) =
                (self.cycle_closed.first(), self.cycle_closed.last())
            {
                mm.push(("cycle_rounds".into(), self.cycle_closed.len() as f64));
                mm.push(("cycle_first_idle_bytes".into(), first as f64));
                mm.push(("cycle_last_idle_bytes".into(), last as f64));
                let pct = if first == 0 {
                    0.0
                } else {
                    (last as f64 - first as f64) * 100.0 / first as f64
                };
                mm.push(("cycle_growth_pct".into(), pct));
            }
            let size = d.map(|d| d.buf.len()).or(self.cycle_size).unwrap_or(0);
            let text =
                verilume::bench_report::run_json(&mm, &self.file.display().to_string(), size);
            let _ = std::fs::write(out, text);
        }
    }
}

/// Writes one line of `bytes` bytes to `path`, without a trailing newline.
fn write_long_line(path: &std::path::Path, bytes: usize) -> std::io::Result<()> {
    use std::io::Write as _;
    let mut f = std::fs::File::create(path)?;
    let chunk = [b'a'; 64 * 1024];
    let mut left = bytes;
    while left > 0 {
        let n = left.min(chunk.len());
        f.write_all(&chunk[..n])?;
        left -= n;
    }
    f.flush()
}

impl Drop for BenchUi {
    fn drop(&mut self) {
        if let Some(path) = self.probe_path.take() {
            let _ = std::fs::remove_file(path);
        }
    }
}

/// The size of the running `verilume` executable under the key the gate budgets. A build without
/// the optional Parquet stack also reports the key the light artifact's ceiling names.
fn binary_size_metrics(len: u64) -> Vec<(String, f64)> {
    let mut out = vec![(String::from("binary_bytes"), len as f64)];
    if cfg!(not(feature = "parquet")) {
        out.push((String::from("light_binary_bytes"), len as f64));
    }
    out
}

fn page_down(d: &mut crate::app::document::Document) {
    let wrap = crate::view::text_view::wrap_cols(&d.view);
    let n = d.view.rows_on_screen.max(1) as i64;
    if let Ok(top) = rows::row_at(&d.buf, d.view.top, wrap) {
        if let Ok(r) = crate::view::folds::step_rows(&d.buf, top, n, wrap, &d.view.folds) {
            d.view.top = r.start;
            d.view.caret = r.start.max(d.min_caret());
            d.view.anchor = d.view.caret;
        }
    }
}

/// Minimal PNG writer (stored deflate blocks) for benchmark screenshots.
pub fn write_png(path: &std::path::Path, w: u32, h: u32, rgba: &[u8]) -> std::io::Result<()> {
    fn crc32(data: &[u8]) -> u32 {
        let mut table = [0u32; 256];
        for (i, t) in table.iter_mut().enumerate() {
            let mut c = i as u32;
            for _ in 0..8 {
                c = if c & 1 != 0 {
                    0xEDB8_8320 ^ (c >> 1)
                } else {
                    c >> 1
                };
            }
            *t = c;
        }
        let mut c = 0xFFFF_FFFFu32;
        for &b in data {
            c = table[((c ^ b as u32) & 0xFF) as usize] ^ (c >> 8);
        }
        c ^ 0xFFFF_FFFF
    }
    let stride = w as usize * 4;
    let mut raw = Vec::with_capacity((stride + 1) * h as usize);
    for row in rgba.chunks(stride) {
        raw.push(0);
        raw.extend_from_slice(row);
    }
    let mut z = vec![0x78, 0x01];
    let chunks: Vec<&[u8]> = raw.chunks(65_535).collect();
    for (i, c) in chunks.iter().enumerate() {
        z.push((i + 1 == chunks.len()) as u8);
        let n = c.len() as u16;
        z.extend_from_slice(&n.to_le_bytes());
        z.extend_from_slice(&(!n).to_le_bytes());
        z.extend_from_slice(c);
    }
    let (mut a, mut b) = (1u32, 0u32);
    for &x in &raw {
        a = (a + x as u32) % 65_521;
        b = (b + a) % 65_521;
    }
    z.extend_from_slice(&((b << 16) | a).to_be_bytes());
    let mut out = vec![0x89u8, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A];
    let mut chunk = |ty: &[u8], data: &[u8]| {
        out.extend_from_slice(&(data.len() as u32).to_be_bytes());
        let mut td = ty.to_vec();
        td.extend_from_slice(data);
        out.extend_from_slice(&td);
        out.extend_from_slice(&crc32(&td).to_be_bytes());
    };
    let mut ihdr = Vec::new();
    ihdr.extend_from_slice(&w.to_be_bytes());
    ihdr.extend_from_slice(&h.to_be_bytes());
    ihdr.extend_from_slice(&[8, 6, 0, 0, 0]);
    chunk(b"IHDR", &ihdr);
    chunk(b"IDAT", &z);
    chunk(b"IEND", &[]);
    std::fs::write(path, out)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn with_closed(closed: &[u64]) -> BenchUi {
        let mut b = BenchUi::new(PathBuf::from("f"), PathBuf::from("r"));
        b.cycle_closed = closed.to_vec();
        b
    }

    #[test]
    fn a_cycle_that_returns_to_its_first_footprint_passes() {
        let mut closed = vec![100 * 1024 * 1024u64; CYCLE_ROUNDS];
        *closed.last_mut().unwrap() = 105 * 1024 * 1024;
        let (line, pass) = with_closed(&closed).cycle_verdict().expect("a verdict");
        assert!(pass, "{line}");
        assert!(line.starts_with("cycle verdict: PASS"), "{line}");
        assert!(line.contains("+5.0%"), "{line}");
    }

    #[test]
    fn a_footprint_that_grows_past_the_allowance_fails() {
        let mib = 1024 * 1024u64;
        let mut closed = vec![100 * mib; CYCLE_ROUNDS];
        let over = 100 * mib + (CYCLE_GROWTH_ALLOWANCE_PCT as u64 + 1) * mib;
        *closed.last_mut().unwrap() = over;
        let (line, pass) = with_closed(&closed).cycle_verdict().expect("a verdict");
        assert!(!pass, "{line}");
        assert!(line.starts_with("cycle verdict: FAIL"), "{line}");
        // The boundary itself is inside the allowance.
        *closed.last_mut().unwrap() = 100 * mib + CYCLE_GROWTH_ALLOWANCE_PCT as u64 * mib;
        let (line, pass) = with_closed(&closed).cycle_verdict().expect("a verdict");
        assert!(pass, "{line}");
    }

    #[test]
    fn an_incomplete_or_unmeasured_cycle_never_passes() {
        let short = vec![100 * 1024 * 1024u64; CYCLE_ROUNDS - 1];
        let (line, pass) = with_closed(&short).cycle_verdict().expect("a verdict");
        assert!(!pass, "{line}");
        assert!(line.starts_with("cycle verdict: FAIL"), "{line}");
        assert!(
            with_closed(&[]).cycle_verdict().is_none(),
            "no counter means no verdict, not a passing one"
        );
    }

    #[test]
    fn the_cycle_rules_name_the_committed_rounds_and_allowance() {
        let rules: serde_json::Value =
            serde_json::from_str(include_str!("../bench/gate/thresholds.json"))
                .expect("the budget file is json");
        assert_eq!(
            rules["cycle_rounds"]["min"].as_u64(),
            Some(CYCLE_ROUNDS as u64)
        );
        assert_eq!(
            rules["cycle_rounds"]["max"].as_u64(),
            Some(CYCLE_ROUNDS as u64)
        );
        assert_eq!(
            rules["cycle_growth_pct"]["max"].as_f64(),
            Some(CYCLE_GROWTH_ALLOWANCE_PCT)
        );
    }

    #[test]
    fn the_over_long_line_probe_stays_over_the_line_cap_and_budgeted() {
        let bytes = std::hint::black_box(LONG_LINE_BYTES);
        assert!(bytes > 16 * 1024 * 1024, "{bytes}");
        let rules: serde_json::Value =
            serde_json::from_str(include_str!("../bench/gate/thresholds.json"))
                .expect("the budget file is json");
        assert!(rules["long_line_max_ms"]["max"].as_f64().is_some());
    }

    #[test]
    fn the_binary_size_is_reported_under_the_key_the_gate_budgets() {
        let m = binary_size_metrics(41_000_000);
        assert!(
            m.contains(&(String::from("binary_bytes"), 41_000_000.0)),
            "{m:?}"
        );
        let light = m.iter().any(|(k, _)| k == "light_binary_bytes");
        assert_eq!(light, cfg!(not(feature = "parquet")), "{m:?}");
        let rules: serde_json::Value =
            serde_json::from_str(include_str!("../bench/gate/thresholds.json"))
                .expect("the budget file is json");
        assert!(rules["binary_bytes"]["max"].as_f64().is_some());
        assert!(rules["light_binary_bytes"]["max"].as_f64().is_some());
    }
}
