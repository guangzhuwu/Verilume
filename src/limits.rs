//! Limits that leave work out say so: what was skipped, under which limit, and how much.

use serde_json::{json, Value};

/// One stage's count of records left out because they exceeded a limit.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LimitHit {
    /// The stage's own name, so two stages in one run do not merge into one number.
    pub stage: &'static str,
    pub skipped: u64,
    pub skipped_unit: &'static str,
    pub limit_name: &'static str,
    pub limit: u64,
    pub limit_unit: &'static str,
}

impl LimitHit {
    /// The line a person reads: what was skipped, under which limit and how large that limit is.
    pub fn describe(&self) -> String {
        format!(
            "{}: {} {} skipped over {} = {} {}",
            self.stage,
            self.skipped,
            self.skipped_unit,
            self.limit_name,
            self.limit,
            self.limit_unit
        )
    }

    pub fn json(&self) -> Value {
        json!({
            "stage": self.stage,
            "skipped": self.skipped,
            "skipped_unit": self.skipped_unit,
            "limit_name": self.limit_name,
            "limit": self.limit,
            "limit_unit": self.limit_unit,
        })
    }
}

/// The skips one run or one stage reports, each under its own stage name.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Skips {
    hits: Vec<LimitHit>,
}

impl Skips {
    pub fn new() -> Skips {
        Skips::default()
    }

    /// Records a skip when there was one; zero skips leave no entry.
    #[allow(clippy::too_many_arguments)]
    pub fn record(
        &mut self,
        stage: &'static str,
        skipped: u64,
        skipped_unit: &'static str,
        limit_name: &'static str,
        limit: u64,
        limit_unit: &'static str,
    ) {
        if skipped == 0 {
            return;
        }
        self.hits.push(LimitHit {
            stage,
            skipped,
            skipped_unit,
            limit_name,
            limit,
            limit_unit,
        });
    }

    pub fn extend(&mut self, other: &Skips) {
        self.hits.extend(other.hits.iter().cloned());
    }

    pub fn hits(&self) -> &[LimitHit] {
        &self.hits
    }

    pub fn is_empty(&self) -> bool {
        self.hits.is_empty()
    }

    /// Every skipped record, summed over the stages.
    pub fn total(&self) -> u64 {
        self.hits.iter().map(|h| h.skipped).sum()
    }

    /// The largest byte limit that skipped work, or 0 when no byte limit applied.
    pub fn limit_bytes(&self) -> u64 {
        self.hits
            .iter()
            .filter(|h| h.limit_unit == "bytes")
            .map(|h| h.limit)
            .max()
            .unwrap_or(0)
    }

    pub fn lines(&self) -> Vec<String> {
        self.hits.iter().map(LimitHit::describe).collect()
    }

    /// One sentence naming every stage's skip, or `None` when nothing was skipped.
    pub fn notice(&self) -> Option<String> {
        if self.is_empty() {
            return None;
        }
        Some(format!("skipped over limit: {}", self.lines().join("; ")))
    }

    pub fn json(&self) -> Value {
        Value::Array(self.hits.iter().map(LimitHit::json).collect())
    }
}

/// Adds the skip total, largest byte limit and per-stage list to a JSON record, always present so
/// a caller can refuse a short result without guessing whether the keys were omitted.
pub fn attach_json(record: &mut Value, skips: &Skips) {
    if let Some(obj) = record.as_object_mut() {
        obj.insert("skipped_over_limit".into(), json!(skips.total()));
        obj.insert("limit_bytes".into(), json!(skips.limit_bytes()));
        obj.insert("skips".into(), skips.json());
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_skip_names_its_stage_count_and_limit() {
        let mut s = Skips::new();
        s.record(
            "filter.field",
            2,
            "lines",
            "FIELD_LINE_MAX",
            4 << 20,
            "bytes",
        );
        s.record(
            "filter.term",
            0,
            "lines",
            "TERM_LINE_MAX",
            16 << 20,
            "bytes",
        );
        assert_eq!(s.hits().len(), 1, "zero skips are not an entry");
        assert_eq!(s.total(), 2);
        assert_eq!(s.limit_bytes(), 4 << 20);
        let notice = s.notice().unwrap();
        assert!(notice.contains("filter.field"), "{notice}");
        assert!(notice.contains("2 lines"), "{notice}");
        assert!(
            notice.contains("FIELD_LINE_MAX = 4194304 bytes"),
            "{notice}"
        );
        let j = s.json();
        assert_eq!(j[0]["stage"], "filter.field");
        assert_eq!(j[0]["skipped"], 2);
        assert_eq!(j[0]["limit"], 4 << 20);
        assert_eq!(j[0]["limit_name"], "FIELD_LINE_MAX");
    }

    #[test]
    fn two_stages_keep_their_own_names() {
        let mut a = Skips::new();
        a.record("filter.field", 1, "lines", "FIELD_LINE_MAX", 10, "bytes");
        let mut b = Skips::new();
        b.record("filter.term", 3, "lines", "TERM_LINE_MAX", 20, "bytes");
        a.extend(&b);
        let lines = a.lines();
        assert_eq!(lines.len(), 2);
        assert!(lines[0].starts_with("filter.field:"), "{lines:?}");
        assert!(lines[1].starts_with("filter.term:"), "{lines:?}");
        assert_eq!(a.limit_bytes(), 20);
    }
    #[test]
    fn every_limited_stage_reports_its_count_and_limit() {
        use crate::*;
        let mut all = Skips::new();
        all.extend(
            &chat_check::ChatChecked {
                skipped_problems: 11,
                ..Default::default()
            }
            .skips(),
        );
        all.extend(
            &json_check::JsonChecked {
                skipped_problems: 12,
                ..Default::default()
            }
            .skips(),
        );
        all.extend(
            &csv_check::Checked {
                huge: 1,
                skipped_problems: 2,
                ..Default::default()
            }
            .skips(),
        );
        all.extend(
            &csv_fix::FixReport {
                skipped_problems: 3,
                ..Default::default()
            }
            .skips(),
        );
        all.extend(
            &json_fix::FixReport {
                skipped_problems: 4,
                ..Default::default()
            }
            .skips(),
        );
        all.extend(
            &csv::ColumnStats {
                skipped_values: 5,
                ..Default::default()
            }
            .skips(),
        );
        all.extend(
            &csv::Groups {
                skipped_rows: 6,
                ..Default::default()
            }
            .skips(),
        );
        all.extend(
            &csv_chart::ColumnChart {
                kind: csv_chart::ChartKind::Text,
                bars: Vec::new(),
                values: 0,
                other: 0,
                capped: 7,
            }
            .skips(),
        );
        let mut pivot = csv_pivot::Pivot::default();
        pivot.left_out_rows = 8;
        pivot.left_out_cols = 9;
        all.extend(&pivot.skips());
        all.extend(
            &duplicates::Report {
                skipped_files: 10,
                skipped_groups: 11,
                too_deep: 12,
                ..Default::default()
            }
            .skips(),
        );
        all.extend(
            &folder_diff::Report {
                skipped_rows: 13,
                too_deep: 14,
                ..Default::default()
            }
            .skips(),
        );
        all.extend(
            &extract::Tally {
                other: 15,
                ..Default::default()
            }
            .skips(),
        );
        all.extend(
            &fields::ValueCounts {
                other: 16,
                ..Default::default()
            }
            .skips(),
        );
        all.extend(
            &find_files::Listing {
                files: Vec::new(),
                excluded: Vec::new(),
                capped: true,
                skipped: 17,
            }
            .skips(),
        );
        all.extend(
            &gaps::Gaps {
                skipped_gaps: 18,
                skipped_bursts: 19,
                ..Default::default()
            }
            .skips(),
        );
        all.extend(
            &json_fields::Fields {
                skipped_paths: 20,
                ..Default::default()
            }
            .skips(),
        );
        let mut logged = log_compare::Stats::default();
        logged.other = 21;
        all.extend(&logged.skips());
        all.extend(
            &logformat::Report {
                other_urls: 22,
                skipped_slow: 23,
                ..Default::default()
            }
            .skips(),
        );
        all.extend(
            &markdown::Blocks {
                skipped: 24,
                ..Default::default()
            }
            .skips(),
        );
        all.extend(
            &near_dup::Report {
                scanned: Default::default(),
                corpus: None,
                findings: Vec::new(),
                capped: true,
                skipped_findings: 25,
            }
            .skips(),
        );
        all.extend(
            &patterns::Patterns {
                other: 26,
                ..Default::default()
            }
            .skips(),
        );
        all.extend(
            &table_export::Exported {
                skipped_rows: 27,
                skipped_cols: 28,
                ..Default::default()
            }
            .skips(),
        );
        all.extend(
            &trace::Traces {
                dropped: 29,
                ..Default::default()
            }
            .skips(),
        );

        let expected = [
            (
                "chat_check.problems",
                11,
                "problems",
                "PROBLEMS_MAX",
                10_000,
                "problems",
            ),
            (
                "json_check.problems",
                12,
                "problems",
                "PROBLEMS_MAX",
                10_000,
                "problems",
            ),
            (
                "csv_check.record",
                1,
                "records",
                "RECORD_MAX",
                65_536,
                "bytes",
            ),
            (
                "csv_check.problems",
                2,
                "problems",
                "PROBLEMS_MAX",
                1_000_000,
                "problems",
            ),
            (
                "csv_fix.problems",
                3,
                "records",
                "PROBLEMS_MAX",
                10_000,
                "problems",
            ),
            (
                "json_fix.problems",
                4,
                "lines",
                "PROBLEMS_MAX",
                10_000,
                "problems",
            ),
            (
                "csv.distinct",
                5,
                "values",
                "DISTINCT_MAX",
                100_000,
                "values",
            ),
            ("csv.groups", 6, "rows", "GROUPS_MAX", 1_000_000, "groups"),
            ("csv_chart.texts", 7, "rows", "TEXTS_MAX", 100_000, "texts"),
            (
                "csv_pivot.rows",
                8,
                "rows",
                "PIVOT_ROWS_MAX",
                100_000,
                "rows",
            ),
            (
                "csv_pivot.cols",
                9,
                "rows",
                "PIVOT_COLS_MAX",
                1_000,
                "columns",
            ),
            (
                "duplicates.files",
                10,
                "files",
                "MAX_FILES",
                1_000_000,
                "files",
            ),
            (
                "duplicates.groups",
                11,
                "groups",
                "MAX_GROUPS",
                50_000,
                "groups",
            ),
            ("duplicates.depth", 12, "folders", "MAX_DEPTH", 64, "levels"),
            ("folder_diff.rows", 13, "rows", "MAX_ROWS", 100_000, "rows"),
            (
                "folder_diff.depth",
                14,
                "folders",
                "MAX_DEPTH",
                64,
                "levels",
            ),
            (
                "extract.values",
                15,
                "matches",
                "VALUES_MAX",
                100_000,
                "values",
            ),
            (
                "fields.values",
                16,
                "lines",
                "VALUES_MAX",
                100_000,
                "values",
            ),
            (
                "find_files.files",
                17,
                "files",
                "MAX_FILES",
                100_000,
                "files",
            ),
            ("gaps.gaps", 18, "gaps", "GAPS_MAX", 1_000_000, "gaps"),
            ("gaps.bursts", 19, "bursts", "BURSTS_MAX", 100_000, "bursts"),
            (
                "json_fields.paths",
                20,
                "paths",
                "PATHS_MAX",
                10_000,
                "paths",
            ),
            (
                "log_compare.templates",
                21,
                "lines",
                "TEMPLATES_MAX",
                200_000,
                "templates",
            ),
            (
                "logformat.urls",
                22,
                "requests",
                "URLS_MAX",
                100_000,
                "urls",
            ),
            (
                "logformat.slow",
                23,
                "requests",
                "SLOW_MAX",
                1_000,
                "slow_entries",
            ),
            (
                "markdown.blocks",
                24,
                "blocks",
                "BLOCKS_MAX",
                1_000_000,
                "blocks",
            ),
            (
                "near_dup.findings",
                25,
                "records",
                "FINDINGS_MAX",
                10_000,
                "findings",
            ),
            (
                "patterns.templates",
                26,
                "lines",
                "TEMPLATES_MAX",
                200_000,
                "templates",
            ),
            (
                "table_export.xlsx_rows",
                27,
                "rows",
                "XLSX_MAX_ROWS",
                1_048_576,
                "rows",
            ),
            (
                "table_export.xlsx_cols",
                28,
                "values",
                "XLSX_MAX_COLS",
                16_384,
                "columns",
            ),
            ("trace.spans", 29, "spans", "SPANS_MAX", 4_000_000, "spans"),
        ];
        assert_eq!(all.hits().len(), expected.len());
        for (stage, skipped, unit, limit_name, limit, limit_unit) in expected {
            let hit = all
                .hits()
                .iter()
                .find(|h| h.stage == stage)
                .unwrap_or_else(|| panic!("missing stage {stage}"));
            assert_eq!(
                (
                    hit.skipped,
                    hit.skipped_unit,
                    hit.limit_name,
                    hit.limit,
                    hit.limit_unit
                ),
                (skipped, unit, limit_name, limit, limit_unit),
                "stage {stage}"
            );
            assert_eq!(
                hit.describe(),
                format!(
                    "{stage}: {skipped} {unit} skipped over {limit_name} = {limit} {limit_unit}"
                )
            );
        }
        let mut record = serde_json::json!({"ok": true});
        attach_json(&mut record, &all);
        assert_eq!(record["skipped_over_limit"], all.total());
        assert_eq!(record["limit_bytes"], 65_536);
        assert_eq!(record["skips"].as_array().unwrap().len(), expected.len());
        let clean = serde_json::json!({});
        let mut clean = clean;
        attach_json(&mut clean, &Skips::new());
        assert_eq!(clean["skipped_over_limit"], 0);
        assert_eq!(clean["limit_bytes"], 0);
        assert_eq!(clean["skips"], serde_json::json!([]));
    }

    #[test]
    fn workspace_audit_report_carries_its_skips() {
        use crate::workspace::{audit_report, AuditRun};
        let mut skips = Skips::new();
        skips.record(
            "csv_check.problems",
            7,
            "problems",
            "PROBLEMS_MAX",
            1_000_000,
            "problems",
        );
        let run = AuditRun {
            root: std::path::PathBuf::from("/tmp"),
            rows: Vec::new(),
            counts: Default::default(),
            over_limit: false,
            truncated: false,
            cancelled: false,
            ledgers: Vec::new(),
            schema: false,
            shape: None,
            chat: false,
            skips,
        };
        let report = audit_report(&run, "test", None);
        assert!(report
            .notices
            .iter()
            .any(|n| n.contains("skipped over limit")));
        let md = report.markdown();
        assert!(md.contains("## Skipped over limit"), "{md}");
        assert!(md.contains("csv_check.problems: 7 problems"), "{md}");
        let j = report.json();
        assert_eq!(j["skipped_over_limit"], 7);
        assert_eq!(j["skips"][0]["stage"], "csv_check.problems");
    }
}
