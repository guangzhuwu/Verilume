//! JSON findings as JSON records: the single wording the command line writes for `schema --json`,
//! `shapediff --json` and `keydiff --json`, and the window exports, so the two cannot disagree.

use std::path::Path;

use serde_json::{json, Value};

use crate::file::display_path;
use crate::json_fields::{Drift, Fields, ShapeDiff};
use crate::keydiff::{Finding, Stats, Status};
use crate::near_dup;

/// One `schema --json` record: what the file's fields disagree about, cut to `top` findings of
/// each kind.
pub fn schema_record(path: &Path, fields: &Fields, drift: &Drift, top: usize) -> Value {
    json!({
        "file": display_path(path),
        "records": fields.records,
        "fields": fields.stats.len(),
        "skipped": fields.skipped,
        "capped": fields.capped,
        "missing": drift.missing.iter().take(top).map(|(p, seen)| json!({
            "path": p, "records": seen })).collect::<Vec<_>>(),
        "mixed": drift.mixed.iter().take(top).map(|(p, t)| json!({
            "path": p, "types": t })).collect::<Vec<_>>(),
        "clashes": drift.clashes.iter().take(top).map(|(a, b, e)| json!({
            "a": a, "b": b, "edits": e })).collect::<Vec<_>>(),
        "findings": drift.findings(),
    })
}

/// One `shapediff --json` record: how the second file's shape differs from the first's, cut to `top`
/// findings of each kind.
pub fn shapediff_record(
    first: &Path,
    second: &Path,
    before: &Fields,
    after: &Fields,
    diff: &ShapeDiff,
    top: usize,
) -> Value {
    json!({
        "first": display_path(first), "second": display_path(second),
        "records": {"first": before.records, "second": after.records},
        "fields": {"first": before.stats.len(), "second": after.stats.len()},
        "dropped": diff.dropped.iter().take(top).map(|(p, (s, r))| json!({
            "path": p, "seen": s, "records": r })).collect::<Vec<_>>(),
        "added": diff.added.iter().take(top).map(|(p, (s, r))| json!({
            "path": p, "seen": s, "records": r })).collect::<Vec<_>>(),
        "kinds": diff.kinds.iter().take(top).map(|(p, x, y)| json!({
            "path": p, "from": x, "to": y })).collect::<Vec<_>>(),
        "optional": diff.optional.iter().take(top).map(|(p, x, y)| json!({
            "path": p, "from": [x.0, x.1], "to": [y.0, y.1] })).collect::<Vec<_>>(),
        "findings": diff.findings(),
    })
}

/// One `keydiff --json` finding: the key, what each field did, and the patch that says the same
/// thing the way `repair --merge-patch` reads it.
pub fn keydiff_finding_record(f: &Finding) -> Value {
    let value =
        |v: &str| serde_json::from_str::<Value>(v).unwrap_or_else(|_| Value::String(v.to_string()));
    let changes = f
        .fields
        .iter()
        .map(|(name, was, now)| {
            let op = match (was.is_empty(), now.is_empty()) {
                (true, false) => "added",
                (false, true) => "dropped",
                _ => "changed",
            };
            let mut c = json!({"field": name, "op": op});
            if op != "added" {
                c["from"] = value(was);
            }
            if op != "dropped" {
                c["to"] = value(now);
            }
            c
        })
        .collect::<Vec<_>>();
    json!({
        "status": f.status.as_str(),
        "key": serde_json::from_str(&f.key).unwrap_or_else(|_| Value::String(f.key.clone())),
        "changes": changes,
        "patch": match f.status {
            Status::Changed => Value::String(f.merge_patch()),
            _ => Value::Null,
        },
    })
}

/// One `keydiff --json` finding in a batch: the same record naming both files, so a stream of
/// several comparisons reads without guessing which pair each finding came from.
pub fn keydiff_batch_finding_record(first: &Path, second: &Path, f: &Finding) -> Value {
    let mut rec = keydiff_finding_record(f);
    rec["first"] = json!(display_path(first));
    rec["second"] = json!(display_path(second));
    rec
}

/// The closing `keydiff --json` record: what the comparison counted and how many records held by
/// more than one key were matched in step.
pub fn keydiff_total_record(
    first: &Path,
    second: &Path,
    key: &[String],
    stats: &Stats,
    patched: Option<usize>,
) -> Value {
    let pairs = |a: u64, b: u64| json!({"before": a, "after": b});
    json!({
        "status": "total",
        "first": display_path(first),
        "second": display_path(second),
        "keyed_on": key,
        "records": pairs(stats.records_before, stats.records_after),
        "same": stats.same,
        "changed": stats.changed,
        "field_changes": stats.field_changes,
        "removed": stats.removed,
        "added": stats.added,
        "keys_repeated": pairs(stats.dup_before, stats.dup_after),
        "not_records": pairs(stats.unparsed_before, stats.unparsed_after),
        "without_key": pairs(stats.keyless_before, stats.keyless_after),
        "gained_nulls": stats.gained_nulls,
        "patched": patched,
        "findings": stats.findings(),
    })
}

/// One `eval-check --json` match: the eval record and the earlier or training record it repeats.
pub fn eval_check_finding_record(
    eval: &Path,
    against: Option<&Path>,
    finding: &near_dup::Finding,
) -> Value {
    json!({
        "status": if against.is_some() { "leak" } else { "duplicate" },
        "eval": display_path(eval),
        "eval_line": finding.left,
        "eval_at": finding.left_at,
        "against": against.map(display_path),
        "match_line": finding.right,
        "match_at": finding.right_at,
        "similarity": finding.similarity,
    })
}

/// The closing `eval-check --json` record: what the run read, on which settings, and what matched.
pub fn eval_check_total_record(
    eval: &Path,
    against: Option<&Path>,
    opts: &near_dup::Options,
    report: &near_dup::Report,
) -> Value {
    let read = |s: &near_dup::ReadStats| {
        json!({
            "records": s.records,
            "used": s.used,
            "missing": s.missing,
            "bad": s.bad,
        })
    };
    json!({
        "status": "total",
        "eval": display_path(eval),
        "against": against.map(display_path),
        "field": opts.field,
        "threshold": opts.threshold,
        "records": {
            "eval": read(&report.scanned),
            "against": report.corpus.as_ref().map(read),
        },
        "matches": report.findings.len(),
        "capped": report.capped,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keydiff_finding_narration_matches_the_repair_merge_patch() {
        let f = Finding {
            status: Status::Changed,
            key: "{\"id\":1}".into(),
            fields: vec![
                ("answer".into(), "5".into(), "6".into()),
                ("note".into(), "\"x\"".into(), String::new()),
                ("src".into(), String::new(), "\"exam\"".into()),
            ],
        };
        let v = keydiff_finding_record(&f);
        assert_eq!(v["status"], "changed");
        assert_eq!(
            v["changes"],
            json!([
                {"field": "answer", "op": "changed", "from": 5, "to": 6},
                {"field": "note", "op": "dropped", "from": "x"},
                {"field": "src", "op": "added", "to": "exam"},
            ])
        );
        assert_eq!(v["patch"], f.merge_patch());
        let removed = Finding {
            status: Status::Removed,
            key: "{\"id\":2}".into(),
            fields: Vec::new(),
        };
        let r = keydiff_finding_record(&removed);
        assert_eq!(r["patch"], Value::Null);
        assert_eq!(r["changes"], json!([]));
    }

    #[test]
    fn keydiff_total_keeps_the_key_fields_as_an_array() {
        let stats = Stats {
            records_before: 3,
            records_after: 2,
            same: 1,
            removed: 1,
            ..Stats::default()
        };
        let key = vec!["id".to_string(), "kind".to_string()];
        let v = keydiff_total_record(
            Path::new("a.jsonl"),
            Path::new("b.jsonl"),
            &key,
            &stats,
            None,
        );
        assert_eq!(v["keyed_on"], json!(["id", "kind"]));
        assert_eq!(v["patched"], Value::Null);
        assert_eq!(v["records"], json!({"before": 3, "after": 2}));
        assert_eq!(v["findings"], 1);
    }
}
