use crate::limits::{attach_json, Skips};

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
            format!("{stage}: {skipped} {unit} skipped over {limit_name} = {limit} {limit_unit}")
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
