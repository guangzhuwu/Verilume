//! When each part of launch happened, measured from one origin so a gate can budget each part.
//!
//! The application already reports one launch number (`startup_first_frame_ms`) and one paint
//! number (`first_paint_ms`), so a slower stage can only be found by hand inside a total. The
//! clock keeps two numbers for each stage of one launch: how long the process had been running when
//! it was reached, and what the stage's own work cost. Both belong to a budget in
//! `bench/gate/thresholds.json` — the first is the wait a person counts, the second is where it went.

use std::time::{Duration, Instant};

/// A point in the launch path, in the order a person waiting for the window experiences them.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum Stage {
    /// The window exists, which is when eframe hands the app its creation callback.
    WindowCreated,
    /// The settings that decide what the window looks like have been read.
    SettingsLoaded,
    /// The application's own fonts are in the context, so glyphs are final.
    FontsApplied,
    /// The file named on the command line or reopened from the last session has been asked for.
    LaunchTargets,
    /// The first frame's layout is back with the platform, which is where the app already measures
    /// its launch total.
    FirstFrame,
    /// A frame carried the document's own text, so the person waiting can read something.
    FirstPaint,
}

impl Stage {
    /// Every stage, in the order they are reached. `reported` walks this, so a run lists a launch's
    /// stages the way they happened rather than in the order marks arrived.
    pub const ALL: &'static [Stage] = &[
        Stage::WindowCreated,
        Stage::SettingsLoaded,
        Stage::FontsApplied,
        Stage::LaunchTargets,
        Stage::FirstFrame,
        Stage::FirstPaint,
    ];

    /// The key this stage is budgeted under. `first_paint_ms` is deliberately not reused: that key
    /// measures a document opening to painting, and a second meaning for a budgeted number would
    /// silently move the budget it carries.
    pub fn key(self) -> &'static str {
        match self {
            Stage::WindowCreated => "startup_window_created_ms",
            Stage::SettingsLoaded => "startup_settings_loaded_ms",
            Stage::FontsApplied => "startup_fonts_applied_ms",
            Stage::LaunchTargets => "startup_targets_dispatched_ms",
            Stage::FirstFrame => "startup_first_frame_ms",
            Stage::FirstPaint => "startup_first_paint_ms",
        }
    }

    /// The time this stage's own work took, under its own key. Every stage has one except the first
    /// reached, whose cost is its distance from the origin and would be the same number twice.
    pub fn cost_key(self) -> &'static str {
        match self {
            Stage::WindowCreated => "startup_window_created_cost_ms",
            Stage::SettingsLoaded => "startup_settings_loaded_cost_ms",
            Stage::FontsApplied => "startup_fonts_applied_cost_ms",
            Stage::LaunchTargets => "startup_targets_dispatched_cost_ms",
            Stage::FirstFrame => "startup_first_frame_cost_ms",
            Stage::FirstPaint => "startup_first_paint_cost_ms",
        }
    }

    fn index(self) -> usize {
        match self {
            Stage::WindowCreated => 0,
            Stage::SettingsLoaded => 1,
            Stage::FontsApplied => 2,
            Stage::LaunchTargets => 3,
            Stage::FirstFrame => 4,
            Stage::FirstPaint => 5,
        }
    }
}

/// Elapsed time from one origin to each stage reached, each recorded once.
pub struct Clock {
    origin: Instant,
    marks: [Option<Duration>; Stage::ALL.len()],
}

impl Clock {
    /// A clock reading from the moment the process started, which the app already keeps.
    pub fn new(origin: Instant) -> Self {
        Self {
            origin,
            marks: [None; Stage::ALL.len()],
        }
    }

    /// Record the stage as of now, unless it was already reached.
    pub fn mark(&mut self, stage: Stage) {
        let elapsed = self.origin.elapsed();
        self.set(stage, elapsed);
    }

    pub fn elapsed(&self, stage: Stage) -> Option<Duration> {
        self.marks[stage.index()]
    }

    /// The stages this launch reached, as milliseconds under their budget keys. A stage that was
    /// never marked is missing from the list rather than reported as zero, because a zero would be
    /// read as an instant launch and pass every budget.
    pub fn reported(&self) -> Vec<(&'static str, f64)> {
        Stage::ALL
            .iter()
            .filter_map(|s| self.elapsed(*s).map(|d| (s.key(), d.as_secs_f64() * 1e3)))
            .collect()
    }

    /// What each stage's own work cost, from the previous stage this launch did reach. The
    /// distances answer "how long until the window was up"; these answer "where that time went".
    /// A few hundred milliseconds added to a launch whose first second belongs to the platform is
    /// a rounding error as a share of the total and a large one as a cost, and only the second
    /// question is worth a budget. A stage that arrived before the one it follows — which a mark in
    /// the wrong order would cause — is left out rather than reported as a negative number, and the
    /// stages after it measure from the furthest mark already reached.
    pub fn costs(&self) -> Vec<(&'static str, f64)> {
        let mut out = Vec::new();
        let mut before: Option<Duration> = None;
        for stage in Stage::ALL {
            let Some(at) = self.elapsed(*stage) else {
                continue;
            };
            if let Some(from) = before {
                if let Some(spent) = at.checked_sub(from) {
                    out.push((stage.cost_key(), spent.as_secs_f64() * 1e3));
                }
            }
            if before.is_none_or(|from| at > from) {
                before = Some(at);
            }
        }
        out
    }

    /// A mark is taken once and kept: the frame path runs every frame, and a stage whose value
    /// moves as the app keeps running is not a measurement of the wait.
    fn set(&mut self, stage: Stage, elapsed: Duration) {
        let at = &mut self.marks[stage.index()];
        if at.is_none() {
            *at = Some(elapsed);
        }
    }

    #[cfg(test)]
    pub(crate) fn mark_at(&mut self, stage: Stage, elapsed: Duration) {
        self.set(stage, elapsed);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ms(v: f64) -> Duration {
        Duration::from_micros((v * 1_000.0) as u64)
    }

    /// The origin is a moment in the past, so a mark is a real elapsed value rather than a
    /// constructed number; `mark_at` is what a test seeds when it needs exact distances.
    fn clock() -> Clock {
        Clock::new(Instant::now() - ms(50.0))
    }

    #[test]
    fn the_stage_table_and_the_slots_agree() {
        // `index` is written out beside `ALL` rather than derived from it, so this catches a stage
        // added to one list and not the other.
        assert_eq!(Stage::ALL.len(), 6);
        let mut seen = Stage::ALL.iter().map(|s| s.index()).collect::<Vec<_>>();
        seen.sort_unstable();
        let expect: Vec<usize> = (0..Stage::ALL.len()).collect();
        assert_eq!(seen, expect);
    }

    #[test]
    fn a_stage_is_not_measured_by_subtracting_another() {
        let mut c = clock();
        c.mark_at(Stage::FontsApplied, ms(9.0));
        c.mark_at(Stage::FirstFrame, ms(14.0));
        let mut alone = clock();
        alone.mark_at(Stage::FirstFrame, ms(14.0));
        // The later stage carries the same number whether or not an earlier one was reached, since
        // each value is a distance from the process start. A clock reporting "time since the
        // previous mark" would agree here only by the luck of the order the marks arrived in.
        assert_eq!(
            c.elapsed(Stage::FirstFrame),
            alone.elapsed(Stage::FirstFrame)
        );
        assert_eq!(c.elapsed(Stage::FirstFrame), Some(ms(14.0)));
        assert_eq!(alone.elapsed(Stage::FontsApplied), None);
    }

    #[test]
    fn a_stage_that_never_happened_is_absent_not_zero() {
        let mut c = clock();
        c.mark_at(Stage::WindowCreated, ms(3.0));
        assert_eq!(c.elapsed(Stage::SettingsLoaded), None);
        let reported = c.reported();
        assert_eq!(reported.len(), 1);
        assert_eq!(reported[0].0, Stage::WindowCreated.key());
        assert_eq!(reported[0].1, 3.0);
        assert!(c.elapsed(Stage::WindowCreated).unwrap() > Duration::ZERO);
    }

    #[test]
    fn the_first_mark_is_the_one_that_counts() {
        // `update` runs every frame, so the call that records the first frame arrives again and
        // again; a stage that keeps moving would make a budget impossible to breach.
        let mut c = clock();
        c.mark(Stage::FirstFrame);
        let taken = c.elapsed(Stage::FirstFrame);
        std::thread::sleep(ms(2.0));
        c.mark(Stage::FirstFrame);
        assert_eq!(c.elapsed(Stage::FirstFrame), taken);
    }

    #[test]
    fn a_launch_reports_stages_in_the_order_they_are_reached() {
        let mut c = clock();
        for (i, stage) in [
            Stage::WindowCreated,
            Stage::SettingsLoaded,
            Stage::FontsApplied,
            Stage::LaunchTargets,
            Stage::FirstFrame,
            Stage::FirstPaint,
        ]
        .iter()
        .enumerate()
        {
            c.mark_at(*stage, ms(2.0 + i as f64 * 3.0));
        }
        let reported = c.reported();
        assert_eq!(reported.len(), Stage::ALL.len());
        for pair in reported.windows(2) {
            assert!(pair[0].1 <= pair[1].1, "{pair:?} out of order");
        }
        let paint = c.elapsed(Stage::FirstPaint).unwrap();
        for stage in Stage::ALL {
            assert!(
                c.elapsed(*stage).unwrap() <= paint,
                "{stage:?} after first paint"
            );
        }
    }

    #[test]
    fn a_clock_started_now_has_measurable_time_to_spend() {
        // The app hands the clock the instant the process began, which is always in the past by the
        // time a window exists. A negative elapsed would surface as a missing stage, not a number.
        let mut c = Clock::new(Instant::now());
        c.mark(Stage::WindowCreated);
        assert!(c.elapsed(Stage::WindowCreated).is_some());
    }

    #[test]
    fn each_stage_names_the_key_the_gate_budgets() {
        let keys: Vec<&str> = Stage::ALL.iter().map(|s| s.key()).collect();
        for key in &keys {
            assert!(key.starts_with("startup_"), "{key}");
            assert!(key.ends_with("_ms"), "{key}");
            assert_eq!(key.to_lowercase(), *key, "{key}");
        }
        let mut unique = keys.clone();
        unique.sort_unstable();
        unique.dedup();
        assert_eq!(unique.len(), keys.len(), "two stages share a budget key");
    }

    #[test]
    fn a_cost_key_beside_the_distance_it_explains() {
        let mut keys: Vec<&str> = Stage::ALL.iter().map(|s| s.key()).collect();
        let distances = keys.len();
        keys.extend(Stage::ALL.iter().map(|s| s.cost_key()));
        for s in Stage::ALL {
            let stem = s.key().strip_suffix("_ms").unwrap();
            assert!(
                s.cost_key().starts_with(stem) && s.cost_key().ends_with("_cost_ms"),
                "{} beside {}",
                s.key(),
                s.cost_key()
            );
        }
        keys.sort_unstable();
        keys.dedup();
        assert_eq!(
            keys.len(),
            distances * 2,
            "a cost shares a key with a distance"
        );
    }

    #[test]
    fn a_cost_is_the_distance_between_two_reached_stages() {
        let mut c = clock();
        c.mark_at(Stage::WindowCreated, ms(4.0));
        c.mark_at(Stage::FontsApplied, ms(9.0));
        c.mark_at(Stage::FirstFrame, ms(20.0));
        // The window's own cost is its distance from the origin, so it is reported once, as that
        // distance, rather than as the same number under a second key.
        assert_eq!(
            c.costs(),
            vec![
                (Stage::FontsApplied.cost_key(), 5.0),
                (Stage::FirstFrame.cost_key(), 11.0),
            ]
        );
    }

    #[test]
    fn a_cost_spans_the_stage_this_launch_never_reached() {
        let mut with = clock();
        with.mark_at(Stage::WindowCreated, ms(4.0));
        with.mark_at(Stage::SettingsLoaded, ms(6.0));
        with.mark_at(Stage::FontsApplied, ms(8.0));
        let mut without = clock();
        without.mark_at(Stage::WindowCreated, ms(4.0));
        without.mark_at(Stage::FontsApplied, ms(8.0));
        assert_eq!(
            with.costs(),
            vec![
                (Stage::SettingsLoaded.cost_key(), 2.0),
                (Stage::FontsApplied.cost_key(), 2.0),
            ]
        );
        // A gated window run reads no settings file at all. The work it did do between the window
        // and the glyphs is still one number, so the absent stage joins its neighbours rather than
        // vanishing the measurement with it.
        assert_eq!(without.costs(), vec![(Stage::FontsApplied.cost_key(), 4.0)]);
    }

    #[test]
    fn a_stage_marked_out_of_order_cannot_cost_less_than_nothing() {
        let mut c = clock();
        c.mark_at(Stage::FontsApplied, ms(9.0));
        c.mark_at(Stage::WindowCreated, ms(12.0));
        c.mark_at(Stage::FirstFrame, ms(20.0));
        // Walking the causal order, the fonts mark landed before the window it follows, so the pair
        // has no honest cost to report. The next stage measures from the furthest mark reached,
        // which is why its number is 8 ms rather than the 11 ms a naive subtraction would print.
        assert_eq!(c.costs(), vec![(Stage::FirstFrame.cost_key(), 8.0)]);
    }
}
