//! The machine-readable half of a benchmark run: the numbers, and the verdict against a budget.
//!
//! A benchmark that only prints sentences cannot block a merge. This turns a run into JSON
//! (`verilume-bench --json`, `verilume --bench-ui --bench-json`) and compares two runs against a
//! committed budget, so a slowdown says which number moved, by how much, and against what -- and
//! a run that stops producing a number the budget judges is caught as loudly as a slow one.

use std::collections::BTreeMap;

use serde_json::Value;

/// A number without the tail a whole one gets printed with: `400`, not `400.0`.
fn num(v: f64) -> String {
    let t = format!("{v:.3}");
    t.trim_end_matches('0').trim_end_matches('.').to_string()
}

fn numbers(v: &Value) -> BTreeMap<String, f64> {
    let mut out = BTreeMap::new();
    if let Some(obj) = v.get("metrics").and_then(|m| m.as_object()) {
        for (k, n) in obj {
            if let Some(f) = n.as_f64() {
                out.insert(k.clone(), f);
            }
        }
    }
    out
}

/// The numbers of one run as JSON: what was measured, how big the file was, and the numbers.
/// Non-finite values are left out, because a report the gate cannot parse is a report nobody reads.
pub fn run_json(items: &[(String, f64)], file: &str, size: u64) -> String {
    let mut m = serde_json::Map::new();
    for (k, v) in items {
        if v.is_finite() {
            m.insert(k.clone(), serde_json::json!(v));
        }
    }
    let body = serde_json::json!({
        "file": file,
        "size": size,
        "version": env!("CARGO_PKG_VERSION"),
        "platform": format!("{}-{}", std::env::consts::OS, std::env::consts::ARCH),
        "metrics": Value::Object(m),
    });
    serde_json::to_string_pretty(&body).unwrap_or_else(|_| String::from("{}"))
}

/// The middle of several runs of the same thing, as a report in the same shape. On a shared runner
/// one run is a coin flip: the worst of three blames the code for a noisy neighbour, and the best
/// hides a real slowdown. The middle is the machine's habit.
pub fn median(runs: &[Value]) -> Value {
    let mut seen: BTreeMap<String, Vec<f64>> = BTreeMap::new();
    for r in runs {
        for (k, v) in numbers(r) {
            seen.entry(k).or_default().push(v);
        }
    }
    let mut m = serde_json::Map::new();
    for (k, mut v) in seen {
        v.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
        let mid = v.len() / 2;
        let n = if v.len() % 2 == 1 {
            v[mid]
        } else {
            (v[mid - 1] + v[mid]) / 2.0
        };
        m.insert(k, serde_json::json!(n));
    }
    let first = runs.first();
    serde_json::json!({
        "file": first.and_then(|r| r.get("file")).cloned().unwrap_or(Value::Null),
        "size": first.and_then(|r| r.get("size")).cloned().unwrap_or(Value::Null),
        "version": first.and_then(|r| r.get("version")).cloned().unwrap_or(Value::Null),
        "platform": first.and_then(|r| r.get("platform")).cloned().unwrap_or(Value::Null),
        "runs": runs.len(),
        "metrics": Value::Object(m),
    })
}

/// The machine one document says it was measured on, spelled as [`run_json`] stamps it:
/// `{os}-{arch}` from `std::env::consts`, e.g. `macos-aarch64`. `None` when it does not say.
pub fn platform_of(doc: &Value) -> Option<String> {
    doc.get("platform")
        .and_then(Value::as_str)
        .map(String::from)
}

/// The stamp a set of runs agrees on, or `None` when they disagree or any of them does not say.
/// A median of numbers from two machines is a number from neither, so a baseline may only be built
/// from runs that came from one class. The file name of a baseline is a person's claim about a
/// machine; this is the machine's own answer.
pub fn agreed_platform(runs: &[Value]) -> Option<String> {
    agreed(runs, platform_of)
}

/// The file one document says it measured, spelled as [`run_json`] writes it. `None` when it does not
/// say, which makes the numbers a report about an unnamed input.
pub fn fixture_of(doc: &Value) -> Option<String> {
    doc.get("file").and_then(Value::as_str).map(String::from)
}

/// The file a set of runs agrees on, or `None` when they differ or any is silent. A median of a 1 GB
/// scan and a 10 GB scan is a throughput figure for a file nobody measured, and a baseline written
/// from it would promise the wrong thing to the next run.
pub fn agreed_fixture(runs: &[Value]) -> Option<String> {
    agreed(runs, fixture_of)
}

/// The one value every document shares for a field, or `None` when any document differs or stays
/// silent. Both identity questions a gate asks — which machine, which file — are this shape.
fn agreed(runs: &[Value], of: fn(&Value) -> Option<String>) -> Option<String> {
    let first = of(runs.first()?)?;
    let agrees = runs
        .iter()
        .all(|r| of(r).as_deref() == Some(first.as_str()));
    agrees.then_some(first)
}

/// How one set of numbers moved against another, biggest movement first. `--record` prints this
/// before it overwrites a baseline, so widening a promise is a line in the commit rather than a
/// number a reviewer has to subtract. A metric that appeared or went away is movement too, and the
/// loudest kind: `gone` means the next gate will fail on it.
pub fn delta(old: &Value, new: &Value) -> Vec<String> {
    let (a, b) = (numbers(old), numbers(new));
    let mut moved: Vec<(f64, String)> = Vec::new();
    for name in a
        .keys()
        .chain(b.keys())
        .collect::<std::collections::BTreeSet<_>>()
    {
        let (was, now) = (a.get(name), b.get(name));
        let line = match (was, now) {
            (Some(w), Some(n)) => {
                // A baseline of zero has no percentage to move by, and "+inf%" is not a fact a
                // reader can use, so growth out of zero gets its own words and sorts with changes.
                if *w == 0.0 && *n != 0.0 {
                    (
                        f64::MAX,
                        format!("{name}: {} -> {} (from zero)", num(*w), num(*n)),
                    )
                } else {
                    let ratio = if *w == 0.0 { 1.0 } else { n / w };
                    let pct = (ratio - 1.0) * 100.0;
                    (
                        (ratio - 1.0).abs(),
                        format!("{name}: {} -> {} ({pct:+.1}%)", num(*w), num(*n)),
                    )
                }
            }
            (Some(w), None) => (f64::MAX, format!("{name}: gone (was {})", num(*w))),
            (None, Some(n)) => (f64::MAX, format!("{name}: new at {}", num(*n))),
            (None, None) => continue,
        };
        moved.push(line);
    }
    // Biggest movement first, so the line that matters is the first one a skimming reader sees. A
    // metric that appeared or vanished sorts with the changes, not among the stable ones.
    moved.sort_by(|x, y| {
        y.0.partial_cmp(&x.0)
            .unwrap_or(std::cmp::Ordering::Equal)
            .then_with(|| x.1.cmp(&y.1))
    });
    moved.into_iter().map(|(_, line)| line).collect()
}

/// Why this run does not hold the budget, one line per problem, sorted by metric. Empty means it
/// holds. `rules` maps a metric to `{ "kind": "latency" | "throughput" | "memory", "ratio": n }` or
/// to an absolute `{ "max": n }` / `{ "min": n }`. A judged metric that stops being reported, and a
/// reported metric nobody gave a rule to, are problems too: both hide a regression by disappearing.
pub fn check(baseline: &Value, current: &Value, rules: &Value) -> Vec<String> {
    let base = numbers(baseline);
    let cur = numbers(current);
    let Some(map) = rules.as_object() else {
        return vec![format!("the budget file holds no rules: {rules}")];
    };
    let mut out = Vec::new();
    for (name, was) in &base {
        let Some(rule) = map.get(name) else { continue };
        let Some(now) = cur.get(name) else {
            out.push(format!("{name} is no longer reported (was {})", num(*was)));
            continue;
        };
        judge(name, Some(*was), *now, rule, &mut out);
    }
    for name in cur.keys().filter(|n| !map.contains_key(*n)) {
        out.push(format!(
            "no budget for {name}: add a rule to the thresholds file"
        ));
    }
    // An absolute limit is the product's promise and needs no history behind it: a metric the
    // baseline has never named is still held to its ceiling or floor the first time a build reports
    // it. A ratio without a baseline has nothing to move against, so it passes once and waits.
    for (name, now) in &cur {
        if base.contains_key(name) {
            continue;
        }
        let Some(rule) = map.get(name) else { continue };
        if rule.get("max").is_some() || rule.get("min").is_some() {
            judge(name, None, *now, rule, &mut out);
        }
    }
    out.sort();
    out
}

/// One metric judged by its rule: the absolute limits hold for any run, the ratio only when a
/// baseline names the metric. Pushes what failed into `out`; nothing means it holds.
fn judge(name: &str, was: Option<f64>, now: f64, rule: &Value, out: &mut Vec<String>) {
    let mut judged = false;
    if let Some(max) = rule.get("max").and_then(|x| x.as_f64()) {
        judged = true;
        if now > max {
            out.push(format!("{name}: {} over the {} limit", num(now), num(max)));
        }
    }
    if let Some(min) = rule.get("min").and_then(|x| x.as_f64()) {
        judged = true;
        if now < min {
            out.push(format!("{name}: {} under the {} floor", num(now), num(min)));
        }
    }
    if let (Some(was), Some(ratio)) = (was, rule.get("ratio").and_then(|x| x.as_f64())) {
        judged = true;
        let worse = match rule.get("kind").and_then(|k| k.as_str()) {
            Some("throughput") => now < was * ratio,
            Some("latency") | Some("memory") => now > was * ratio,
            _ => {
                out.push(format!(
                    "{name}: the budget calls it {:?}",
                    rule.get("kind")
                ));
                false
            }
        };
        if worse {
            let word = if ratio < 1.0 { "below" } else { "over" };
            out.push(format!(
                "{name}: {} -> {} ({word} the {}x budget)",
                num(was),
                num(now),
                num(ratio)
            ));
        }
    }
    if !judged {
        out.push(format!("{name}: the budget for it names no rule"));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn metrics(pairs: &[(&str, f64)]) -> Value {
        let mut m = serde_json::Map::new();
        for (k, v) in pairs {
            m.insert((*k).into(), json!(v));
        }
        json!({ "metrics": Value::Object(m) })
    }

    #[test]
    fn the_bench_report_is_a_json_object_of_numbers() {
        let items = vec![
            ("open_ms".to_string(), 1.5),
            ("search_literal_mb_s".to_string(), 900.0),
        ];
        let text = run_json(&items, "random-lines-1g.txt", 1 << 30);
        let v: Value = serde_json::from_str(&text).expect("the report is json");
        assert_eq!(v["file"], json!("random-lines-1g.txt"), "{text}");
        assert_eq!(v["size"], json!(1u64 << 30), "{text}");
        assert_eq!(v["metrics"]["open_ms"], json!(1.5), "{text}");
        assert_eq!(v["metrics"]["search_literal_mb_s"], json!(900.0), "{text}");
        assert!(v["version"].is_string(), "{text}");
        assert!(v["platform"].is_string(), "{text}");
    }

    #[test]
    fn the_document_names_the_machine_that_measured_it() {
        // The cross-machine guard rests on this spelling matching what `run_json` writes; if one of
        // the two changes, the other says so in a failing test rather than in a review.
        let text = run_json(&[("open_ms".to_string(), 1.5)], "f.txt", 10);
        let doc: Value = serde_json::from_str(&text).unwrap();
        let stamped = format!("{}-{}", std::env::consts::OS, std::env::consts::ARCH);
        assert_eq!(
            platform_of(&doc).as_deref(),
            Some(stamped.as_str()),
            "{text}"
        );
        assert_eq!(
            agreed_platform(std::slice::from_ref(&doc)).as_deref(),
            Some(stamped.as_str())
        );
    }

    #[test]
    fn runs_from_two_machines_agree_on_no_platform() {
        let mine = json!({ "platform": "macos-aarch64", "metrics": { "open_ms": 1.0 } });
        let other = json!({ "platform": "linux-x86_64", "metrics": { "open_ms": 1.0 } });
        assert_eq!(
            agreed_platform(&[mine.clone(), mine.clone()]).as_deref(),
            Some("macos-aarch64")
        );
        assert_eq!(agreed_platform(&[mine, other]), None);
        assert_eq!(agreed_platform(&[]), None, "no run agrees on nothing");
    }

    #[test]
    fn the_document_names_the_file_it_measured() {
        // The same argument as the machine stamp: the refusal reads a field `run_json` writes, so a
        // change to either spelling fails a test instead of quietly comparing different inputs.
        let text = run_json(&[("open_ms".to_string(), 1.5)], "random-lines-1g.txt", 10);
        let doc: Value = serde_json::from_str(&text).unwrap();
        assert_eq!(
            fixture_of(&doc).as_deref(),
            Some("random-lines-1g.txt"),
            "{text}"
        );
        assert_eq!(
            agreed_fixture(std::slice::from_ref(&doc)).as_deref(),
            Some("random-lines-1g.txt")
        );
    }

    #[test]
    fn runs_over_two_files_agree_on_no_fixture() {
        let jsonl = json!({ "file": "jsonl-1g.jsonl", "metrics": { "index_mb_s": 4000.0 } });
        let plain = json!({ "file": "random-lines-1g.txt", "metrics": { "index_mb_s": 9000.0 } });
        assert_eq!(
            agreed_fixture(&[jsonl.clone(), jsonl.clone()]).as_deref(),
            Some("jsonl-1g.jsonl")
        );
        assert_eq!(agreed_fixture(&[jsonl, plain.clone()]), None);
        assert_eq!(agreed_fixture(&[]), None, "no run agrees on nothing");
        assert_eq!(
            fixture_of(&json!({ "metrics": {} })),
            None,
            "a document that does not name its file measures an unnamed input"
        );
    }

    #[test]
    fn a_document_that_does_not_name_its_machine_has_no_platform() {
        // Hand-written and older documents are the case: refusing to judge is the only safe answer,
        // because a silent pass would be a gate reading a number it cannot attribute.
        let doc = json!({ "metrics": { "open_ms": 1.0 } });
        assert_eq!(platform_of(&doc), None);
        assert_eq!(agreed_platform(&[doc.clone(), doc]), None);
    }

    #[test]
    fn a_record_shows_which_promise_moved() {
        let old = metrics(&[("open_ms", 100.0), ("idle_bytes", 10.0)]);
        let new = metrics(&[("open_ms", 150.0), ("idle_bytes", 10.0), ("copy_mb_s", 5.0)]);
        let out = delta(&old, &new);
        assert_eq!(out.len(), 3, "{out:?}");
        assert_eq!(out[0], "copy_mb_s: new at 5", "{out:?}");
        assert_eq!(out[1], "open_ms: 100 -> 150 (+50.0%)", "{out:?}");
        assert_eq!(out[2], "idle_bytes: 10 -> 10 (+0.0%)", "{out:?}");
    }

    #[test]
    fn letting_go_of_a_metric_shows_as_gone() {
        // The number a later gate will fail on, printed while the promise is being rewritten.
        let out = delta(
            &metrics(&[("index_lines", 9069553.0)]),
            &metrics(&[("index_mb_s", 1.0)]),
        );
        assert_eq!(out[0], "index_lines: gone (was 9069553)", "{out:?}");
        assert_eq!(out[1], "index_mb_s: new at 1", "{out:?}");
    }

    #[test]
    fn a_zero_baseline_is_not_a_division() {
        let out = delta(&metrics(&[("a", 0.0)]), &metrics(&[("a", 0.0)]));
        assert_eq!(out, vec![String::from("a: 0 -> 0 (+0.0%)")], "{out:?}");
        let out = delta(&metrics(&[("a", 0.0)]), &metrics(&[("a", 5.0)]));
        assert_eq!(out.len(), 1, "{out:?}");
        assert_eq!(out[0], "a: 0 -> 5 (from zero)", "{out:?}");
        // A metric that grew out of zero sorts with the ones that moved, above a stable number.
        let out = delta(
            &metrics(&[("a", 0.0), ("b", 10.0)]),
            &metrics(&[("a", 5.0), ("b", 10.0)]),
        );
        assert_eq!(out[0], "a: 0 -> 5 (from zero)", "{out:?}");
        assert_eq!(out[1], "b: 10 -> 10 (+0.0%)", "{out:?}");
    }

    #[test]
    fn a_slowdown_past_the_budget_is_reported() {
        let base = metrics(&[("first_paint_ms", 400.0)]);
        let cur = metrics(&[("first_paint_ms", 900.0)]);
        let rules = json!({ "first_paint_ms": { "kind": "latency", "ratio": 1.35 } });
        let out = check(&base, &cur, &rules);
        assert_eq!(out.len(), 1, "{out:?}");
        assert!(out[0].contains("first_paint_ms"), "{out:?}");
        assert!(out[0].contains("400"), "{out:?}");
        assert!(out[0].contains("900"), "{out:?}");
        assert!(out[0].contains("1.35"), "{out:?}");
    }

    #[test]
    fn a_wobble_within_the_budget_passes() {
        let base = metrics(&[("first_paint_ms", 400.0), ("idle_bytes", 300_000_000.0)]);
        let cur = metrics(&[("first_paint_ms", 430.0), ("idle_bytes", 310_000_000.0)]);
        let rules = json!({
            "first_paint_ms": { "kind": "latency", "ratio": 1.35 },
            "idle_bytes": { "kind": "memory", "ratio": 1.25 },
        });
        assert_eq!(check(&base, &cur, &rules), Vec::<String>::new());
    }

    #[test]
    fn a_faster_run_is_not_a_regression() {
        let base = metrics(&[("index_mb_s", 300.0)]);
        let cur = metrics(&[("index_mb_s", 640.0)]);
        let rules = json!({ "index_mb_s": { "kind": "throughput", "ratio": 0.75 } });
        assert_eq!(check(&base, &cur, &rules), Vec::<String>::new());
    }

    #[test]
    fn a_throughput_drop_past_the_budget_is_reported() {
        let base = metrics(&[("index_mb_s", 300.0)]);
        let cur = metrics(&[("index_mb_s", 200.0)]);
        let rules = json!({ "index_mb_s": { "kind": "throughput", "ratio": 0.75 } });
        let out = check(&base, &cur, &rules);
        assert_eq!(out.len(), 1, "{out:?}");
        assert!(out[0].contains("index_mb_s"), "{out:?}");
        assert!(out[0].contains("300"), "{out:?}");
        assert!(out[0].contains("200"), "{out:?}");
    }

    #[test]
    fn a_memory_growth_past_the_budget_is_reported() {
        let base = metrics(&[("replace_peak_bytes", 400_000_000.0)]);
        let cur = metrics(&[("replace_peak_bytes", 900_000_000.0)]);
        let rules = json!({ "replace_peak_bytes": { "kind": "memory", "ratio": 1.25 } });
        let out = check(&base, &cur, &rules);
        assert_eq!(out.len(), 1, "{out:?}");
        assert!(out[0].contains("replace_peak_bytes"), "{out:?}");
    }

    #[test]
    fn an_absolute_limit_beats_the_budget() {
        // A fast machine's baseline is no licence to paint late: the ceiling is the product's.
        let base = metrics(&[("first_paint_ms", 60.0)]);
        let cur = metrics(&[("first_paint_ms", 70.0)]);
        let rules = json!({ "first_paint_ms": { "max": 65 } });
        let out = check(&base, &cur, &rules);
        assert_eq!(out.len(), 1, "{out:?}");
        assert!(out[0].contains("65"), "{out:?}");
    }

    #[test]
    fn an_absolute_limit_does_not_switch_the_budget_off() {
        // The ceiling is the product's promise and the budget is this machine's own history; a run
        // can break one while sitting inside the other, and both readings have to survive.
        let base = metrics(&[("first_paint_ms", 100.0)]);
        let cur = metrics(&[("first_paint_ms", 200.0)]);
        let rules = json!({ "first_paint_ms": { "kind": "latency", "ratio": 1.35, "max": 5000 } });
        let out = check(&base, &cur, &rules);
        assert_eq!(out.len(), 1, "{out:?}");
        assert!(out[0].contains("1.35"), "{out:?}");
        let cur = metrics(&[("first_paint_ms", 6000.0)]);
        let out = check(&base, &cur, &rules);
        assert_eq!(out.len(), 2, "{out:?}");
        assert!(out.iter().any(|l| l.contains("5000")), "{out:?}");
        assert!(out.iter().any(|l| l.contains("1.35")), "{out:?}");
    }

    #[test]
    fn a_metric_with_no_rule_stops_the_gate() {
        let base = metrics(&[("save_ms", 10.0)]);
        let cur = metrics(&[("save_ms", 10.0)]);
        let out = check(&base, &cur, &json!({}));
        assert_eq!(out.len(), 1, "{out:?}");
        assert!(out[0].contains("no budget"), "{out:?}");
        assert!(out[0].contains("save_ms"), "{out:?}");
    }

    #[test]
    fn a_number_that_left_the_report_stops_the_gate() {
        let base = metrics(&[("search_regex_mb_s", 500.0)]);
        let cur = metrics(&[("first_paint_ms", 100.0)]);
        let rules = json!({
            "search_regex_mb_s": { "kind": "throughput", "ratio": 0.75 },
            "first_paint_ms": { "kind": "latency", "ratio": 1.35 },
        });
        let out = check(&base, &cur, &rules);
        assert_eq!(out.len(), 1, "{out:?}");
        assert!(out[0].contains("search_regex_mb_s"), "{out:?}");
        assert!(out[0].contains("no longer reported"), "{out:?}");
    }

    #[test]
    fn a_number_the_baseline_lacks_is_judged_when_it_grows() {
        // New metrics have no baseline yet, so they pass once; the next committed baseline
        // judges them.
        let base = metrics(&[("first_paint_ms", 100.0)]);
        let cur = metrics(&[("first_paint_ms", 100.0), ("copy_mb_s", 10.0)]);
        let rules = json!({
            "first_paint_ms": { "kind": "latency", "ratio": 1.35 },
            "copy_mb_s": { "kind": "throughput", "ratio": 0.75 },
        });
        assert_eq!(check(&base, &cur, &rules), Vec::<String>::new());
    }

    #[test]
    fn an_absolute_limit_holds_a_metric_the_baseline_never_saw() {
        // The light artifact's ceiling needs no history: a build without the optional stack reports
        // its own key, and the absolute limit judges it the first time.
        let base = metrics(&[("binary_bytes", 41_000_000.0)]);
        let rules = json!({
            "binary_bytes": { "kind": "memory", "ratio": 1.05, "max": 45_000_000 },
            "light_binary_bytes": { "max": 33_000_000 },
        });
        let cur = metrics(&[
            ("binary_bytes", 30_000_000.0),
            ("light_binary_bytes", 34_000_000.0),
        ]);
        let out = check(&base, &cur, &rules);
        assert_eq!(out.len(), 1, "{out:?}");
        assert!(out[0].contains("light_binary_bytes"), "{out:?}");
        assert!(out[0].contains("33000000"), "{out:?}");
        let cur = metrics(&[
            ("binary_bytes", 30_000_000.0),
            ("light_binary_bytes", 31_000_000.0),
        ]);
        assert_eq!(check(&base, &cur, &rules), Vec::<String>::new());
    }

    /// The hole the documentation must not promise past: a number nobody wrote a rule for, and which
    /// the baseline has never seen either, still has to stop the gate. Otherwise adding a metric is a
    /// way to grow the report while keeping its cost outside every budget.
    #[test]
    fn a_new_metric_with_no_rule_stops_the_gate() {
        let base = metrics(&[("first_paint_ms", 100.0)]);
        let cur = metrics(&[("first_paint_ms", 100.0), ("copy_mb_s", 10.0)]);
        let rules = json!({ "first_paint_ms": { "kind": "latency", "ratio": 1.35 } });
        let out = check(&base, &cur, &rules);
        assert_eq!(out.len(), 1, "{out:?}");
        assert!(out[0].contains("no budget"), "{out:?}");
        assert!(out[0].contains("copy_mb_s"), "{out:?}");
    }

    #[test]
    fn several_runs_of_the_same_metric_take_the_middle_one() {
        let runs = [
            metrics(&[("index_mb_s", 10.0)]),
            metrics(&[("index_mb_s", 30.0)]),
            metrics(&[("index_mb_s", 20.0)]),
        ];
        let m = median(&runs);
        assert_eq!(m["metrics"]["index_mb_s"], json!(20.0), "{m}");
        assert_eq!(m["runs"], json!(3), "{m}");
    }

    #[test]
    fn an_even_number_of_runs_averages_the_middle_two() {
        let runs = [
            metrics(&[("open_ms", 10.0)]),
            metrics(&[("open_ms", 20.0)]),
            metrics(&[("open_ms", 30.0)]),
            metrics(&[("open_ms", 40.0)]),
        ];
        assert_eq!(median(&runs)["metrics"]["open_ms"], json!(25.0));
        let two = [metrics(&[("open_ms", 10.0)]), metrics(&[("open_ms", 30.0)])];
        assert_eq!(median(&two)["metrics"]["open_ms"], json!(20.0));
    }

    #[test]
    fn a_metric_missing_from_some_runs_is_still_judged() {
        // A run that died mid-way must not erase the metric from the verdict.
        let runs = [
            metrics(&[("idle_bytes", 100.0), ("replace_s", 5.0)]),
            metrics(&[("idle_bytes", 120.0)]),
            metrics(&[("idle_bytes", 110.0), ("replace_s", 7.0)]),
        ];
        let m = median(&runs);
        assert_eq!(m["metrics"]["idle_bytes"], json!(110.0), "{m}");
        assert_eq!(m["metrics"]["replace_s"], json!(6.0), "{m}");
    }

    #[test]
    fn no_runs_is_an_empty_report() {
        let m = median(&[]);
        assert_eq!(m["metrics"], json!({}), "{m}");
        assert_eq!(m["runs"], json!(0), "{m}");
    }
}
