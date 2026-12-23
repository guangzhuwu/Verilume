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
        let mut judged = false;
        if let Some(max) = rule.get("max").and_then(|x| x.as_f64()) {
            judged = true;
            if *now > max {
                out.push(format!("{name}: {} over the {} limit", num(*now), num(max)));
            }
        }
        if let Some(min) = rule.get("min").and_then(|x| x.as_f64()) {
            judged = true;
            if *now < min {
                out.push(format!(
                    "{name}: {} under the {} floor",
                    num(*now),
                    num(min)
                ));
            }
        }
        if let Some(ratio) = rule.get("ratio").and_then(|x| x.as_f64()) {
            judged = true;
            let worse = match rule.get("kind").and_then(|k| k.as_str()) {
                Some("throughput") => *now < was * ratio,
                Some("latency") | Some("memory") => *now > was * ratio,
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
                    num(*was),
                    num(*now),
                    num(ratio)
                ));
            }
        }
        if !judged {
            out.push(format!("{name}: the budget for it names no rule"));
        }
    }
    for name in cur.keys().filter(|n| !map.contains_key(*n)) {
        out.push(format!(
            "no budget for {name}: add a rule to the thresholds file"
        ));
    }
    out.sort();
    out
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
