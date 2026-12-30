//! JSON findings as JSON records: the single wording the command line writes for `schema --json`,
//! `shapediff --json`, `keydiff --json` and `jsonl-fix --json`, and the window exports, so the
//! two cannot disagree.

use std::path::Path;

use serde_json::{json, Value};

use crate::csv_fix::FixReport as CsvFixReport;
use crate::file::display_path;
use crate::fix_journal::{QuarantineOutcome, UndoRow, UndoStatus};
use crate::json_fields::{Drift, Fields, ShapeDiff};
use crate::json_fix::{FixCounts, FixReport};
use crate::keydiff::{Finding, Stats, Status};
use crate::limits::{attach_json, Skips};
use crate::near_dup;
use crate::readback::NotConfirmed;

/// One `schema --json` record: what the file's fields disagree about, cut to `top` findings of
/// each kind.
pub fn schema_record(path: &Path, fields: &Fields, drift: &Drift, top: usize) -> Value {
    let mut rec = json!({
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
    });
    attach_json(&mut rec, &fields.skips());
    rec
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
    let mut rec = json!({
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
    });
    let mut skips = before.skips();
    skips.extend(&after.skips());
    attach_json(&mut rec, &skips);
    rec
}

/// The closing `schema --json` or `shapediff --json` batch record: the file counts and the
/// findings of the files that were read. The findings count is before `--top` cuts each record.
pub fn check_batch_total_record(
    files: usize,
    clean: u64,
    with_findings: u64,
    skipped: u64,
    failed: u64,
    findings: u64,
    skips: &Skips,
) -> Value {
    let mut rec = json!({
        "status": "total",
        "files": files,
        "clean": clean,
        "with_findings": with_findings,
        "skipped": skipped,
        "failed": failed,
        "findings": findings,
    });
    attach_json(&mut rec, skips);
    rec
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

/// The closing `keydiff --json` record: what the comparison counted, how many records a patch holds
/// and where it was written.
pub fn keydiff_total_record(
    first: &Path,
    second: &Path,
    key: &[String],
    stats: &Stats,
    patched: Option<usize>,
    patch_file: Option<&Path>,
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
        "patch_file": patch_file.map(display_path),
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
    let mut rec = json!({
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
    });
    attach_json(&mut rec, &report.skips());
    rec
}

/// What a JSON Lines syntax repair fixed, by kind, as one object.
fn fix_counts(f: &FixCounts) -> Value {
    json!({
        "trailing_comma": f.trailing_comma,
        "duplicate_comma": f.duplicate_comma,
        "trailing_semicolon": f.trailing_semicolon,
        "semicolon_separator": f.semicolon_separator,
        "leading_separator": f.leading_separator,
        "missing_comma": f.missing_comma,
        "missing_colon": f.missing_colon,
        "missing_bracket": f.missing_bracket,
        "equals_separator": f.equals_separator,
        "python_literal": f.python_literal,
        "js_literal": f.js_literal,
        "sql_literal": f.sql_literal,
        "ruby_literal": f.ruby_literal,
        "ruby_symbol": f.ruby_symbol,
        "non_finite": f.non_finite,
        "number_syntax": f.number_syntax,
        "single_quote": f.single_quote,
        "template_string": f.template_string,
        "string_prefix": f.string_prefix,
        "smart_quote": f.smart_quote,
        "full_width": f.full_width,
        "full_width_number": f.full_width_number,
        "unicode_space": f.unicode_space,
        "unescaped_quote": f.unescaped_quote,
        "comment": f.comment,
        "unwrapped": f.unwrapped,
        "unquoted_key": f.unquoted_key,
        "unquoted_value": f.unquoted_value,
        "control_char": f.control_char,
        "bad_escape": f.bad_escape,
        "bom": f.bom,
    })
}

/// One `jsonl-fix --json` record: what the repair found and did to one file, whether it wrote the
/// file (`in-place`), wrote a copy (`copy`) or only read it (`preview`). With `quarantine`, the
/// record also names the sidecar and how many invalid lines went there.
pub fn not_confirmed_json(items: &[NotConfirmed]) -> Vec<Value> {
    items
        .iter()
        .map(|t| {
            json!({
                "target": t.target,
                "status": t.status.as_str(),
                "expected": t.expected,
                "observed": t.observed,
                "reason": t.reason,
            })
        })
        .collect()
}

fn attach_proof(
    rec: &mut Value,
    confirmed: u64,
    unconfirmed: u64,
    drifted: u64,
    not_confirmed: &[NotConfirmed],
) {
    rec["confirmed"] = json!(confirmed);
    rec["unconfirmed"] = json!(unconfirmed);
    rec["drifted"] = json!(drifted);
    rec["not_confirmed"] = json!(not_confirmed_json(not_confirmed));
}

pub fn jsonl_fix_record(
    path: &Path,
    mode: &str,
    changed: bool,
    report: &FixReport,
    quarantine: Option<&Path>,
) -> Value {
    let mut rec = json!({
        "file": display_path(path),
        "mode": mode,
        "changed": changed,
        "lines": report.lines,
        "valid": report.valid,
        "repaired": report.repaired,
        "unrepaired": report.unrepaired,
        "fixes": fix_counts(&report.fixes),
        "problems": report.problems.iter().map(|p| json!({
            "line": p.line, "at": p.at, "message": p.message })).collect::<Vec<_>>(),
        "capped": report.capped,
    });
    attach_proof(
        &mut rec,
        report.confirmed,
        report.unconfirmed,
        report.drifted,
        &report.not_confirmed,
    );
    attach_json(&mut rec, &report.skips());
    if let Some(q) = quarantine {
        rec["quarantine"] = json!(display_path(q));
        rec["quarantined"] = json!(report.unrepaired);
    }
    rec
}

/// The closing `jsonl-fix --json` record of a batch: the file counts and the totals of the files
/// that were read.
pub fn jsonl_fix_total_record(
    files: usize,
    changed: u64,
    unchanged: u64,
    skipped: u64,
    failed: u64,
    totals: &FixReport,
) -> Value {
    let mut rec = json!({
        "status": "total",
        "files": files,
        "changed": changed,
        "unchanged": unchanged,
        "skipped": skipped,
        "failed": failed,
        "lines": totals.lines,
        "valid": totals.valid,
        "repaired": totals.repaired,
        "unrepaired": totals.unrepaired,
        "fixes": fix_counts(&totals.fixes),
    });
    attach_proof(
        &mut rec,
        totals.confirmed,
        totals.unconfirmed,
        totals.drifted,
        &totals.not_confirmed,
    );
    attach_json(&mut rec, &totals.skips());
    rec
}

fn csv_fix_counts(r: &CsvFixReport) -> Value {
    json!({
        "stray_quote": r.stray,
        "unclosed_quote": r.unclosed,
    })
}

/// One `csv-fix --json` record: what the repair found and did to one file. With `quarantine`, the
/// record also names the sidecar and how many records went there.
pub fn csv_fix_record(
    path: &Path,
    mode: &str,
    changed: bool,
    report: &CsvFixReport,
    quarantine: Option<&Path>,
) -> Value {
    let mut rec = json!({
        "file": display_path(path),
        "mode": mode,
        "changed": changed,
        "records": report.records,
        "repaired": report.repaired,
        "unrepaired": report.unrepaired,
        "fixes": csv_fix_counts(report),
        "problems": report.problems.iter().map(|p| json!({
            "line": p.line, "at": p.at, "got": p.got, "want": p.want })).collect::<Vec<_>>(),
        "capped": report.capped,
    });
    attach_proof(
        &mut rec,
        report.confirmed,
        report.unconfirmed,
        report.drifted,
        &report.not_confirmed,
    );
    attach_json(&mut rec, &report.skips());
    if let Some(q) = quarantine {
        rec["quarantine"] = json!(display_path(q));
        rec["quarantined"] = json!(report.unrepaired);
    }
    rec
}

/// The closing `csv-fix --json` record of a batch: the file counts and the totals of the files
/// that were read.
pub fn csv_fix_total_record(
    files: usize,
    changed: u64,
    unchanged: u64,
    skipped: u64,
    failed: u64,
    totals: &CsvFixReport,
) -> Value {
    let mut rec = json!({
        "status": "total",
        "files": files,
        "changed": changed,
        "unchanged": unchanged,
        "skipped": skipped,
        "failed": failed,
        "records": totals.records,
        "repaired": totals.repaired,
        "unrepaired": totals.unrepaired,
        "fixes": csv_fix_counts(totals),
    });
    attach_proof(
        &mut rec,
        totals.confirmed,
        totals.unconfirmed,
        totals.drifted,
        &totals.not_confirmed,
    );
    attach_json(&mut rec, &totals.skips());
    rec
}

fn undo_status_name(status: UndoStatus) -> &'static str {
    match status {
        UndoStatus::Restored => "restored",
        UndoStatus::AlreadyRestored => "already_restored",
        UndoStatus::WouldRestore => "would_restore",
        UndoStatus::Refused => "refused",
        UndoStatus::Blocked => "blocked",
    }
}

fn quarantine_outcome_name(outcome: &QuarantineOutcome) -> &'static str {
    match outcome {
        QuarantineOutcome::Removed => "removed",
        QuarantineOutcome::WouldRemove => "would_remove",
        QuarantineOutcome::AlreadyAbsent => "already_absent",
        QuarantineOutcome::KeptModified => "kept_modified",
        QuarantineOutcome::KeptError(_) => "kept_error",
        QuarantineOutcome::KeptTargetRefused => "kept_target_refused",
    }
}

/// One `--revert --json` record: one journal entry and whether it was restored, would be restored,
/// or was refused.
pub fn fix_journal_undo_record(row: &UndoRow) -> Value {
    let mut rec = json!({
        "file": row.file,
        "line": row.line,
        "ordinal": row.ordinal,
        "status": undo_status_name(row.status),
    });
    if let Some(reason) = &row.reason {
        rec["reason"] = json!(reason);
    }
    if let Some(q) = &row.quarantine {
        let mut sidecar = json!({
            "file": q.file,
            "outcome": quarantine_outcome_name(&q.outcome),
        });
        if let QuarantineOutcome::KeptError(e) = &q.outcome {
            sidecar["error"] = json!(e);
        }
        rec["quarantine"] = sidecar;
    }
    rec
}

/// Adds the journal path and whether this file's round was recorded, when a ledger was given.
pub fn with_fix_journal(mut rec: Value, journal: Option<&Path>, recorded: bool) -> Value {
    if let Some(journal) = journal {
        rec["journal"] = json!(display_path(journal));
        rec["recorded"] = json!(recorded);
    }
    rec
}

/// Adds the journal path and how many applied rounds were recorded to a batch total record.
pub fn with_fix_journal_total(mut rec: Value, journal: Option<&Path>, recorded: u64) -> Value {
    if let Some(journal) = journal {
        rec["journal"] = json!(display_path(journal));
        rec["recorded"] = json!(recorded);
    }
    rec
}

/// The closing `--revert --json` record: how many entries were restored, refused or already undone.
pub fn fix_journal_undo_total_record(
    files: usize,
    restored: u64,
    refused: u64,
    skipped: u64,
    dry_run: bool,
) -> Value {
    json!({
        "status": "total",
        "mode": "revert",
        "files": files,
        "restored": restored,
        "refused": refused,
        "skipped": skipped,
        "dry_run": dry_run,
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
            None,
        );
        assert_eq!(v["keyed_on"], json!(["id", "kind"]));
        assert_eq!(v["patched"], Value::Null);
        assert_eq!(v["patch_file"], Value::Null);
        assert_eq!(v["records"], json!({"before": 3, "after": 2}));
        assert_eq!(v["findings"], 1);
        let cut = keydiff_total_record(
            Path::new("a.jsonl"),
            Path::new("b.jsonl"),
            &key,
            &stats,
            Some(1),
            Some(Path::new("patches/a.patch.jsonl")),
        );
        assert_eq!(cut["patched"], 1);
        assert_eq!(cut["patch_file"], "patches/a.patch.jsonl");
    }
}
