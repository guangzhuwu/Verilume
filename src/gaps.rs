//! Time gaps in a log: the places where the next line with a timestamp is much later than the
//! one before it (the service was down or quiet) or much earlier (the clock jumped back). The same
//! pass keeps their opposite, the bursts: runs of lines whose times sit a few milliseconds apart,
//! which is one storm of events rather than a list of them.

use std::io;

use crate::encoding::Codec;
use crate::jobs::{CancelToken, Progress, Throttle};
use crate::limits::Skips;
use crate::lines::LineReader;
use crate::text::TextBuf;
use crate::timestamp::{self, Clock, Stamp};

/// Most gaps listed.
pub const GAPS_MAX: usize = 1_000_000;

/// Timestamped lines that make a burst: events this thick are one storm, not a hundred rows.
pub const BURST_LINES: u32 = 10;

/// The window those lines must all fall in, in milliseconds. Ten lines in a second is ten events
/// a second, which is where a log stops being something a person reads line by line.
pub const BURST_MS: i64 = 1_000;

/// Most bursts listed. A burst is a stretch of the file rather than a seam between two lines, so a
/// file holds far fewer of them than of gaps and the cap is set to match.
pub const BURSTS_MAX: usize = 100_000;

/// A gap between two lines with timestamps.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Gap {
    /// Starts of the line before the gap and of the line after it.
    pub before: u64,
    pub after: u64,
    /// Time keys ([`timestamp::format_key`]) of the two lines.
    pub from: i64,
    pub to: i64,
}

impl Gap {
    /// The gap's length; negative when the clock jumped back.
    pub fn ms(&self) -> i64 {
        self.to - self.from
    }
}

/// A run of timestamped lines whose times sit [`BURST_MS`] apart or less.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Burst {
    /// Start of the run's first line and end of its last one.
    pub start: u64,
    pub end: u64,
    /// Time key of the run's first line, which is what the row's own time is read from.
    pub from: i64,
    /// Time between the first line and the last one, so a spread of nothing is zero.
    pub ms: i64,
    /// Lines with a timestamp in the run.
    pub lines: u32,
}

#[derive(Clone, Debug, Default)]
pub struct Gaps {
    /// In file order.
    pub gaps: Vec<Gap>,
    /// In file order, and none of them overlapping another.
    pub bursts: Vec<Burst>,
    pub capped: bool,
    /// Gaps beyond [`GAPS_MAX`] that were not listed.
    pub skipped_gaps: u64,
    /// Whether the bursts ran out of room, which the gaps did not.
    pub burst_capped: bool,
    /// Bursts beyond [`BURSTS_MAX`] that were not listed.
    pub skipped_bursts: u64,
    /// Whether the times have dates.
    pub dated: bool,
    /// Lines with a timestamp.
    pub stamped: u64,
}

impl Gaps {
    /// Gaps and bursts left out under their limits, each named with its limit.
    pub fn skips(&self) -> Skips {
        let mut s = Skips::new();
        s.record(
            "gaps.gaps",
            self.skipped_gaps,
            "gaps",
            "GAPS_MAX",
            GAPS_MAX as u64,
            "gaps",
        );
        s.record(
            "gaps.bursts",
            self.skipped_bursts,
            "bursts",
            "BURSTS_MAX",
            BURSTS_MAX as u64,
            "bursts",
        );
        s
    }
}

/// The burst being gathered: where its first line starts and what time it wore, where the last line
/// read so far ends and what time it wore, and how many timestamped lines it holds. A line with no
/// time of its own falls inside the span without being counted, since a stack trace is part of the
/// event above it.
#[derive(Clone, Copy)]
struct Run {
    start: u64,
    from: i64,
    end: u64,
    to: i64,
    lines: u32,
}

impl Run {
    /// A run of one line, which is what every line starts a run as until the next time is near it.
    fn new(off: u64, key: i64, line: &[u8]) -> Self {
        Run {
            start: off,
            from: key,
            end: off + line.len() as u64,
            to: key,
            lines: 1,
        }
    }
}

/// The timestamp a line opens with, if it has one. Also what the time split of [`crate::split`]
/// cuts on, so a line lands in the window the panel would have shown it in.
pub(crate) fn stamp(codec: Codec, line: &[u8]) -> Option<Stamp> {
    if codec.unit() == 1 {
        timestamp::parse_bytes(line)
    } else {
        let n = line.len().min(640);
        timestamp::parse(&codec.decode_lossy(&line[..n - n % codec.unit()]))
    }
}

/// Finds the gaps of at least `min_ms` (either way) between lines with timestamps, and the bursts
/// of [`BURST_LINES`] lines within [`BURST_MS`], in one pass. A single line whose time is far from
/// both neighbours (a time inside a message, misread as the line's) does not make a gap. `partial`
/// gets what was found so far now and then. Returns `None` when cancelled.
pub fn scan(
    buf: &TextBuf,
    min_ms: i64,
    cancel: &CancelToken,
    progress: Option<&Progress>,
    mut partial: impl FnMut(&Gaps),
) -> io::Result<Option<Gaps>> {
    let min_ms = min_ms.max(1);
    if let Some(p) = progress {
        p.set_total(buf.len());
    }
    let mut out = Gaps::default();
    let mut clock = Clock::default();
    let mut dated = None;
    // The last line taken as the time so far, and a gap waiting for the next line to confirm it
    // (with the clock as it was before the line after the gap).
    let mut prev: Option<(u64, i64)> = None;
    let mut pending: Option<(Gap, Clock)> = None;
    let mut run: Option<Run> = None;
    let mut lines = LineReader::new(buf);
    let mut throttle = Throttle::new(std::time::Duration::from_millis(250));
    let mut n = 0u32;
    let far = |a: i64, b: i64| (b - a).abs() >= min_ms;
    let push = |out: &mut Gaps, g: Gap| {
        if out.gaps.len() < GAPS_MAX {
            out.gaps.push(g);
        } else {
            out.capped = true;
            out.skipped_gaps += 1;
        }
    };
    // A run short of BURST_LINES is simply a few lines close together, which is what a working
    // service looks like, so it is dropped rather than listed.
    let push_run = |out: &mut Gaps, r: Run| {
        if r.lines < BURST_LINES {
            return;
        }
        if out.bursts.len() < BURSTS_MAX {
            out.bursts.push(Burst {
                start: r.start,
                end: r.end,
                from: r.from,
                ms: r.to - r.from,
                lines: r.lines,
            });
        } else {
            out.burst_capped = true;
            out.skipped_bursts += 1;
        }
    };
    while let Some((off, line)) = lines.next()? {
        if let Some(st) = stamp(buf.codec, line) {
            out.stamped += 1;
            let d = *dated.get_or_insert(st.has_date);
            let mut before = clock.clone();
            let mut key = clock.key(st, d);
            if let Some((g, pre)) = pending.take() {
                let mut alt = pre.clone();
                let alt_key = alt.key(st, d);
                if !far(g.from, alt_key) && far(g.to, key) {
                    // The line after the gap was an outlier: back to the line before it, and to
                    // the clock as it was then.
                    prev = Some((g.before, g.from));
                    clock = alt;
                    key = alt_key;
                    before = pre;
                } else {
                    push(&mut out, g);
                    prev = Some((g.after, g.to));
                }
            }
            match prev {
                Some((pl, pk)) if far(pk, key) => {
                    pending = Some((
                        Gap {
                            before: pl,
                            after: off,
                            from: pk,
                            to: key,
                        },
                        before,
                    ))
                }
                _ => prev = Some((off, key)),
            }
            // The run this line belongs to: the same one while its time stays within BURST_MS of
            // the first line, and a closed run with a fresh one otherwise. A time that went back
            // starts a fresh run as well, because the storm the lines fell in ended at the jump.
            let past = |r: Run| key < r.from || key - r.from > BURST_MS;
            run = Some(match run.take() {
                Some(r) if !past(r) => Run {
                    end: off + line.len() as u64,
                    to: key,
                    lines: r.lines + 1,
                    ..r
                },
                Some(r) => {
                    push_run(&mut out, r);
                    Run::new(off, key, line)
                }
                None => Run::new(off, key, line),
            });
        }
        n += 1;
        if n.is_multiple_of(4096) {
            if cancel.is_cancelled() {
                return Ok(None);
            }
            if let Some(p) = progress {
                p.set_done(lines.taken());
            }
            if throttle.ready() {
                out.dated = dated.unwrap_or(true);
                partial(&out);
            }
        }
    }
    if let Some((g, _)) = pending {
        push(&mut out, g);
    }
    if let Some(r) = run {
        push_run(&mut out, r);
    }
    out.dated = dated.unwrap_or(true);
    Ok(Some(out))
}

/// "30s", "5m", "1h", "500ms", "2d" or a number of seconds, in milliseconds.
pub fn parse_duration(s: &str) -> Option<i64> {
    // "1M" reads as a month as easily as a minute: minutes are m or min only.
    if s.trim().ends_with('M') {
        return None;
    }
    let t = s.trim().to_ascii_lowercase();
    let split = t
        .find(|c: char| !(c.is_ascii_digit() || c == '.'))
        .unwrap_or(t.len());
    let (num, unit) = t.split_at(split);
    let v: f64 = num.parse().ok()?;
    let mul = match unit.trim() {
        "" | "s" | "sec" => 1000.0,
        "ms" => 1.0,
        "m" | "min" => 60_000.0,
        "h" => 3_600_000.0,
        "d" => 86_400_000.0,
        _ => return None,
    };
    let ms = (v * mul).round() as i64;
    (ms > 0).then_some(ms)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::file::{OpenMode, Source};
    use crate::index;
    use std::io::Write;
    use std::sync::Arc;

    /// The scan of a file small enough to hold in one block, with both of its lists intact.
    fn scan_of(data: &str, min_ms: i64) -> Gaps {
        let mut f = tempfile::NamedTempFile::new().unwrap();
        f.write_all(data.as_bytes()).unwrap();
        f.flush().unwrap();
        let src = Arc::new(Source::open(f.path(), OpenMode::Auto).unwrap());
        let idx = index::build_blocking(&src, Codec::utf8());
        let mut t = TextBuf::new(src, idx, Codec::utf8());
        t.blocking = true;
        scan(&t, min_ms, &CancelToken::new(), None, |_| {})
            .unwrap()
            .unwrap()
    }

    /// The gaps of a file, each one its two lines and the time between them.
    fn gaps(data: &str, min_ms: i64) -> Vec<(String, String, i64)> {
        let g = scan_of(data, min_ms);
        let line = |off: u64| data[off as usize..].lines().next().unwrap().to_string();
        g.gaps
            .iter()
            .map(|x| (line(x.before), line(x.after), x.ms()))
            .collect()
    }

    /// The bursts of a file, each one the line it began on, its lines, and its spread. A threshold
    /// no log reaches keeps the gaps out of the way, so the answer is about the bursts alone.
    fn bursts(data: &str) -> Vec<(String, u32, i64)> {
        let g = scan_of(data, i64::MAX);
        let line = |off: u64| data[off as usize..].lines().next().unwrap().to_string();
        g.bursts
            .iter()
            .map(|x| (line(x.start), x.lines, x.ms))
            .collect()
    }

    /// A timestamped line `ms` after ten o'clock.
    fn at(ms: i64, tail: &str) -> String {
        let (m, s, f) = (ms / 60_000, ms / 1000 % 60, ms % 1000);
        format!("2024-05-01 10:{m:02}:{s:02}.{f:03} {tail}\n")
    }

    /// `n` lines `each` milliseconds apart, beginning `from` milliseconds after ten o'clock.
    fn storm(from: i64, n: u32, each: i64) -> String {
        (0..n)
            .map(|i| at(from + i as i64 * each, &format!("event {i}")))
            .collect()
    }

    /// Ten timestamped lines inside a second of one another are a storm; the same file read at two
    /// lines a second is a person working through a queue, which is not.
    #[test]
    fn a_storm_of_lines_is_one_burst_and_the_calm_stream_around_it_is_none() {
        let calm: String = (0..30)
            .map(|i| at(i as i64 * 2_000, &format!("tick {i}")))
            .collect();
        assert!(
            bursts(&calm).is_empty(),
            "half the rate of a storm is not one"
        );
        let log = format!("{}{}", calm, storm(60_000, 12, 20));
        assert_eq!(
            bursts(&log),
            [("2024-05-01 10:01:00.000 event 0".into(), 12, 220)]
        );
    }

    /// A storm ends where its times stop being thick: the line that leaves the window starts a new
    /// run, and so does one whose time went back, since the thing that wrote it restarted.
    #[test]
    fn a_burst_closes_where_the_time_leaves_the_window_or_jumps_back() {
        let log = format!(
            "{}{}{}",
            storm(0, 12, 50),
            at(5_000, "a line of its own after the pause"),
            storm(10_000, 20, 20)
        );
        let g = scan_of(&log, i64::MAX);
        assert_eq!(g.bursts.len(), 2, "the pause in the middle splits the file");
        let first = g.bursts[0];
        assert_eq!((first.lines, first.ms), (12, 550));
        let span = &log[first.start as usize..first.end as usize];
        assert!(span.starts_with("2024-05-01 10:00:00.000 event 0"));
        assert!(span.ends_with("2024-05-01 10:00:00.550 event 11"));
        assert!(!span.contains("own"), "the span stops at the storm");
        assert_eq!((g.bursts[1].lines, g.bursts[1].ms), (20, 380));
        // A time that went back closes the run rather than joining it.
        let back = format!("{}2024-05-01 09:00:00 late\n", storm(0, 12, 20));
        let g = scan_of(&back, i64::MAX);
        assert_eq!(g.bursts.len(), 1, "the earlier line is a run of its own");
        assert_eq!((g.bursts[0].lines, g.bursts[0].ms), (12, 220));
    }

    /// The stack trace under an event lies inside the storm's stretch of the file without being one
    /// of its events: a line with no time of its own is covered, never counted.
    #[test]
    fn a_trace_line_inside_a_storm_is_covered_but_not_counted() {
        let log = format!(
            "{}    ...called from the queue worker\n{}",
            storm(0, 6, 20),
            storm(200, 6, 20)
        );
        let g = scan_of(&log, i64::MAX);
        assert_eq!(g.bursts.len(), 1, "the trace does not split the storm");
        assert_eq!(g.bursts[0].lines, 12);
        assert_eq!(g.stamped, 12, "the trace line wears no time of its own");
        let first = g.bursts[0];
        assert!(
            log[first.start as usize..first.end as usize].contains("queue worker"),
            "but it lies inside the stretch the burst covers"
        );
    }

    #[test]
    fn finds_gaps_and_back_jumps() {
        let log = "2024-05-01 10:00:00 a\n2024-05-01 10:00:05 b\n  at trace\n2024-05-01 10:02:05 c\n2024-05-01 10:02:06 d\n2024-05-01 09:00:00 e\n2024-05-01 09:00:01 f\n";
        let g = gaps(log, 30_000);
        assert_eq!(
            g,
            [
                (
                    "2024-05-01 10:00:05 b".into(),
                    "2024-05-01 10:02:05 c".into(),
                    120_000
                ),
                (
                    "2024-05-01 10:02:06 d".into(),
                    "2024-05-01 09:00:00 e".into(),
                    -3_726_000
                ),
            ]
        );
        assert!(gaps(log, 10 * 3_600_000).is_empty());
    }

    #[test]
    fn a_single_odd_time_is_not_a_gap() {
        let log = "10:00:00 a\n10:00:01 b\n23:59:00 retry scheduled\n10:00:02 c\n10:01:00 d\n";
        assert_eq!(
            gaps(log, 30_000),
            [("10:00:02 c".into(), "10:01:00 d".into(), 58_000)]
        );
        // A gap right at the end is kept.
        assert_eq!(gaps("10:00:00 a\n10:05:00 b\n", 60_000).len(), 1);
    }

    #[test]
    fn durations() {
        assert_eq!(parse_duration("30s"), Some(30_000));
        assert_eq!(parse_duration("1.5m"), Some(90_000));
        assert_eq!(parse_duration("500ms"), Some(500));
        assert_eq!(parse_duration("2h"), Some(7_200_000));
        assert_eq!(parse_duration("45"), Some(45_000));
        assert_eq!(parse_duration("x"), None);
        assert_eq!(parse_duration("0s"), None);
        // Minutes are m or min; M could be a month.
        assert_eq!(parse_duration("5min"), Some(300_000));
        assert_eq!(parse_duration("5MIN"), Some(300_000));
        assert_eq!(parse_duration("1M"), None);
    }
}
