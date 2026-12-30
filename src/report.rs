//! One report shape for the repair, reconcile and audit runs: the same answer as Markdown for a
//! person and as JSON for a script. Paths, counts and statuses are structured rather than pasted
//! into one sentence, and every value that comes from a file or an engine refusal is redacted
//! before it reaches either form.

use std::fmt::Write as _;
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use serde_json::{json, Map, Value};

use crate::case;
use crate::limits::Skips;
use crate::redact::Scrub;

/// What every JSON report says it is, so a reader can tell it from a case or an audit record.
pub const KIND: &str = "verilume.report";
/// The report format version.
pub const VERSION: u64 = 1;

/// How one row of a report stands. The four words are the vocabulary both forms share, and a
/// refused or cancelled row is never counted as done.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Status {
    Ok,
    Findings,
    Refused,
    Cancelled,
}

impl Status {
    pub fn word(self) -> &'static str {
        match self {
            Status::Ok => "ok",
            Status::Findings => "findings",
            Status::Refused => "refused",
            Status::Cancelled => "cancelled",
        }
    }
}

/// How many rows of each status a report holds.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Summary {
    pub ok: u64,
    pub findings: u64,
    pub refused: u64,
    pub cancelled: u64,
}

impl Summary {
    pub fn total(&self) -> u64 {
        self.ok + self.findings + self.refused + self.cancelled
    }

    fn add(&mut self, status: Status) {
        match status {
            Status::Ok => self.ok += 1,
            Status::Findings => self.findings += 1,
            Status::Refused => self.refused += 1,
            Status::Cancelled => self.cancelled += 1,
        }
    }
}

/// Where a report row's answer was read from: the ledger file and the entry's line within it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Source {
    pub ledger: String,
    pub line: u64,
}

/// One file, record set or audit subject the report speaks about.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Row {
    /// The file the row is about, as a real readable path where the run had one.
    pub path: String,
    pub status: Status,
    /// What the run said about this row, in its own words.
    pub reason: String,
    /// Patch files or ledgers the row's answer came from, when it named any.
    pub inputs: Vec<String>,
    /// What a repair wrote, what it found already in place, and what it left unprocessed.
    pub changed: Option<u64>,
    pub already: Option<u64>,
    pub not_taken: Option<u64>,
    /// Whether a verification ran and whether the file agreed with it.
    pub verified: Option<bool>,
    /// The ledger entry this row was read from, when it came from one.
    pub source: Option<Source>,
}

impl Row {
    pub fn new(path: impl Into<String>, status: Status, reason: impl Into<String>) -> Row {
        Row {
            path: path.into(),
            status,
            reason: reason.into(),
            inputs: Vec::new(),
            changed: None,
            already: None,
            not_taken: None,
            verified: None,
            source: None,
        }
    }

    pub fn with_inputs(mut self, inputs: Vec<String>) -> Row {
        self.inputs = inputs;
        self
    }

    pub fn with_counts(mut self, changed: u64, already: u64, not_taken: u64) -> Row {
        self.changed = Some(changed);
        self.already = Some(already);
        self.not_taken = Some(not_taken);
        self
    }

    pub fn with_verified(mut self, ok: bool) -> Row {
        self.verified = Some(ok);
        self
    }

    pub fn with_source(mut self, ledger: impl Into<String>, line: u64) -> Row {
        self.source = Some(Source {
            ledger: ledger.into(),
            line,
        });
        self
    }
}

/// A report of one run: its tool and version, when it was made, what each row came to, and the
/// remarks that belong to the run as a whole.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Report {
    pub tool: &'static str,
    pub version: String,
    pub generated: u64,
    pub summary: Summary,
    pub rows: Vec<Row>,
    pub notices: Vec<String>,
    /// Work left out because a stage's own limit was exceeded, each under its stage's name.
    pub skips: Skips,
}

impl Report {
    pub fn new(tool: &'static str, version: impl Into<String>, generated: u64) -> Report {
        Report {
            tool,
            version: version.into(),
            generated,
            summary: Summary::default(),
            rows: Vec::new(),
            notices: Vec::new(),
            skips: Skips::new(),
        }
    }

    /// Adds a row and counts it under its own status, never under a more complete one.
    pub fn push(&mut self, row: Row) {
        self.summary.add(row.status);
        self.rows.push(row);
    }

    pub fn notice(&mut self, words: impl Into<String>) {
        self.notices.push(words.into());
    }

    /// Records what stages skipped over their limits, keeping each stage's own name.
    pub fn add_skips(&mut self, skips: &Skips) {
        self.skips.extend(skips);
    }

    /// The report as Markdown, with every value read from the run redacted first.
    pub fn markdown(&self) -> String {
        let mut scrub = Scrub::new();
        let mut out = String::new();
        let _ = writeln!(out, "# Verilume report\n");
        let _ = writeln!(out, "- tool: {} {}", self.tool, self.version);
        let _ = writeln!(out, "- generated: {}", generated_text(self.generated));
        let _ = writeln!(
            out,
            "- summary: {} ok, {} findings, {} refused, {} cancelled",
            self.summary.ok, self.summary.findings, self.summary.refused, self.summary.cancelled
        );
        let sourced = self.rows.iter().any(|r| r.source.is_some());
        if sourced {
            let _ = writeln!(
                out,
                "\n| status | path | ledger | entry line | changed | already | not taken | \
                 verified | reason | inputs |"
            );
            let _ = writeln!(
                out,
                "| --- | --- | --- | ---: | ---: | ---: | ---: | --- | --- | --- |"
            );
        } else {
            let _ = writeln!(
                out,
                "\n| status | path | changed | already | not taken | verified | reason | inputs |"
            );
            let _ = writeln!(out, "| --- | --- | ---: | ---: | ---: | --- | --- | --- |");
        }
        for r in &self.rows {
            let path = cell(&scrub.text(&r.path));
            let reason = cell(&scrub.text(&r.reason));
            let inputs = if r.inputs.is_empty() {
                "—".to_string()
            } else {
                let joined = r
                    .inputs
                    .iter()
                    .map(|i| scrub.text(i))
                    .collect::<Vec<String>>()
                    .join(", ");
                cell(&joined)
            };
            if let Some(src) = &r.source {
                let ledger = cell(&scrub.text(&src.ledger));
                let _ = writeln!(
                    out,
                    "| {} | {path} | {ledger} | {} | {} | {} | {} | {} | {reason} | {inputs} |",
                    r.status.word(),
                    src.line,
                    count_text(r.changed),
                    count_text(r.already),
                    count_text(r.not_taken),
                    verified_text(r.verified)
                );
            } else {
                let _ = writeln!(
                    out,
                    "| {} | {path} | {} | {} | {} | {} | {reason} | {inputs} |",
                    r.status.word(),
                    count_text(r.changed),
                    count_text(r.already),
                    count_text(r.not_taken),
                    verified_text(r.verified)
                );
            }
        }
        if !self.notices.is_empty() {
            let _ = writeln!(out, "\n## Notices\n");
            for n in &self.notices {
                let text = scrub.text(n);
                let mut lines = 0usize;
                for line in text.lines() {
                    let _ = writeln!(out, "- {}", cell(line));
                    lines += 1;
                }
                if lines == 0 {
                    let _ = writeln!(out, "- ");
                }
            }
        }
        if !self.skips.is_empty() {
            let _ = writeln!(
                out,
                "\n## Skipped over limit\n\n{} skipped over limit; largest byte limit {}\n",
                self.skips.total(),
                self.skips.limit_bytes()
            );
            for hit in self.skips.hits() {
                let _ = writeln!(out, "- {}", scrub.text(&hit.describe()));
            }
        }
        out
    }

    /// The report as JSON, with every value read from the run redacted first.
    pub fn json(&self) -> Value {
        let mut scrub = Scrub::new();
        let rows: Vec<Value> = self
            .rows
            .iter()
            .map(|r| {
                let mut row = Map::new();
                row.insert("path".into(), json!(scrub.text(&r.path)));
                row.insert("status".into(), json!(r.status.word()));
                row.insert("reason".into(), json!(scrub.text(&r.reason)));
                if !r.inputs.is_empty() {
                    let inputs: Vec<Value> =
                        r.inputs.iter().map(|i| json!(scrub.text(i))).collect();
                    row.insert("inputs".into(), Value::Array(inputs));
                }
                if let Some(n) = r.changed {
                    row.insert("changed".into(), json!(n));
                }
                if let Some(n) = r.already {
                    row.insert("already".into(), json!(n));
                }
                if let Some(n) = r.not_taken {
                    row.insert("not_taken".into(), json!(n));
                }
                if let Some(ok) = r.verified {
                    row.insert("verified".into(), json!(ok));
                }
                if let Some(src) = &r.source {
                    row.insert("ledger".into(), json!(scrub.text(&src.ledger)));
                    row.insert("entry_line".into(), json!(src.line));
                }
                Value::Object(row)
            })
            .collect();
        let notices: Vec<Value> = self.notices.iter().map(|n| json!(scrub.text(n))).collect();
        let mut out = Map::new();
        out.insert("kind".into(), json!(KIND));
        out.insert("version".into(), json!(VERSION));
        out.insert("tool".into(), json!(self.tool));
        out.insert("tool_version".into(), json!(self.version));
        out.insert("generated".into(), json!(self.generated));
        out.insert("generated_at".into(), json!(generated_text(self.generated)));
        out.insert(
            "summary".into(),
            json!({
                "ok": self.summary.ok,
                "findings": self.summary.findings,
                "refused": self.summary.refused,
                "cancelled": self.summary.cancelled,
            }),
        );
        out.insert("rows".into(), Value::Array(rows));
        out.insert("notices".into(), Value::Array(notices));
        out.insert("skipped_over_limit".into(), json!(self.skips.total()));
        out.insert("limit_bytes".into(), json!(self.skips.limit_bytes()));
        out.insert("skips".into(), self.skips.json());
        Value::Object(out)
    }
}

/// The two files a chosen name stands for. A JSON name names the JSON half; any other name names
/// the Markdown half, with its extension replaced when it does not end in `.md`.
pub fn pair_paths(chosen: &Path) -> (PathBuf, PathBuf) {
    let is_json = chosen
        .extension()
        .is_some_and(|e| e.eq_ignore_ascii_case("json"));
    let is_md = chosen
        .extension()
        .is_some_and(|e| e.eq_ignore_ascii_case("md"));
    let md = if is_json {
        chosen.with_extension("md")
    } else if is_md {
        chosen.to_path_buf()
    } else {
        chosen.with_extension("md")
    };
    let json = md.with_extension("json");
    (md, json)
}

fn count_text(n: Option<u64>) -> String {
    n.map(|v| v.to_string()).unwrap_or_else(|| "—".into())
}

fn verified_text(ok: Option<bool>) -> &'static str {
    match ok {
        Some(true) => "yes",
        Some(false) => "no",
        None => "—",
    }
}

fn cell(text: &str) -> String {
    text.replace('|', "\\|").replace(['\n', '\r', '\t'], " ")
}

/// The current time in seconds since the Unix epoch, which is what `generated` holds.
pub fn now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

pub(crate) fn generated_text(generated: u64) -> String {
    let at = UNIX_EPOCH
        .checked_add(Duration::from_secs(generated))
        .unwrap_or(UNIX_EPOCH);
    case::utc_text(at)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn scratch(tool: &'static str, version: &str, generated: u64) -> Report {
        Report::new(tool, version, generated)
    }

    #[test]
    fn report_json_keeps_unexecuted_as_unexecuted() {
        let mut r = scratch("verilume", "0.27.0", 1_766_614_800);
        r.push(Row::new("done.log", Status::Ok, "two records repaired").with_counts(2, 1, 0));
        r.push(Row::new("held.log", Status::Refused, "protected field"));
        r.push(Row::new(
            "cut.log",
            Status::Cancelled,
            "stopped before this file",
        ));
        r.notice("one file was not reached");
        let j = r.json();
        assert_eq!(j["kind"], KIND);
        assert_eq!(j["version"], VERSION);
        assert_eq!(j["tool"], "verilume");
        assert_eq!(j["tool_version"], "0.27.0");
        assert_eq!(j["generated"], 1_766_614_800u64);
        assert_eq!(j["summary"]["ok"], 1);
        assert_eq!(j["summary"]["findings"], 0);
        assert_eq!(j["summary"]["refused"], 1);
        assert_eq!(j["summary"]["cancelled"], 1);
        let rows = j["rows"].as_array().expect("rows array");
        assert_eq!(rows.len(), 3);
        let held = rows
            .iter()
            .find(|row| row["path"] == "held.log")
            .expect("refused row");
        assert_eq!(held["status"], "refused");
        assert_eq!(held["reason"], "protected field");
        let cut = rows
            .iter()
            .find(|row| row["path"] == "cut.log")
            .expect("cancelled row");
        assert_eq!(cut["status"], "cancelled");
        let done = rows
            .iter()
            .find(|row| row["path"] == "done.log")
            .expect("done row");
        assert_eq!(done["status"], "ok");
        assert_eq!(done["changed"], 2);
        assert_eq!(done["already"], 1);
        assert_eq!(done["not_taken"], 0);
        assert_eq!(r.summary.ok, 1);
        assert_eq!(r.summary.refused, 1);
        assert_eq!(r.summary.cancelled, 1);
    }

    #[test]
    fn report_skips_are_a_named_section_with_counts_and_limits() {
        let mut r = scratch("verilume", "0.27.0", 1_766_614_800);
        let mut s = Skips::new();
        s.record(
            "filter.field",
            2,
            "records",
            "FIELD_LINE_MAX",
            4 << 20,
            "bytes",
        );
        s.record(
            "csv.distinct",
            5,
            "values",
            "DISTINCT_MAX",
            100_000,
            "values",
        );
        r.add_skips(&s);
        let md = r.markdown();
        assert!(md.contains("## Skipped over limit"), "{md}");
        assert!(
            md.contains("7 skipped over limit; largest byte limit 4194304"),
            "{md}"
        );
        assert!(
            md.contains("filter.field: 2 records skipped over FIELD_LINE_MAX = 4194304 bytes"),
            "{md}"
        );
        assert!(
            md.contains("csv.distinct: 5 values skipped over DISTINCT_MAX = 100000 values"),
            "{md}"
        );
        let j = r.json();
        assert_eq!(j["skipped_over_limit"], 7);
        assert_eq!(j["limit_bytes"], 4 << 20);
        let hits = j["skips"].as_array().expect("skips array");
        assert_eq!(hits.len(), 2);
        assert_eq!(hits[0]["stage"], "filter.field");
        assert_eq!(hits[0]["limit_name"], "FIELD_LINE_MAX");
        assert_eq!(hits[1]["stage"], "csv.distinct");
        assert_eq!(hits[1]["limit"], 100_000);
        let clean = scratch("verilume", "0.27.0", 1);
        assert_eq!(clean.json()["skipped_over_limit"], 0);
        assert_eq!(clean.json()["limit_bytes"], 0);
        assert!(!clean.markdown().contains("Skipped over limit"));
    }

    #[test]
    fn report_markdown_rows_match_the_column_count() {
        let mut r = scratch("verilume", "0.27.0", 1_766_614_800);
        r.push(Row::new("a.log", Status::Ok, "changed").with_counts(1, 0, 0));
        let md = r.markdown();
        let table: Vec<&str> = md.lines().filter(|l| l.starts_with('|')).collect();
        assert_eq!(table.len(), 3, "{md}");
        let cells = |line: &str| line.split('|').count();
        assert_eq!(cells(table[0]), cells(table[1]), "{md}");
        assert_eq!(cells(table[0]), cells(table[2]), "{md}");
    }

    #[test]
    fn report_markdown_redacts_secrets() {
        let token = format!("ghp_{}", "A".repeat(36));
        let secret = "s3cr3t-value";
        let mut r = scratch("verilume", "0.27.0", 1_766_614_800);
        r.push(
            Row::new("a.log", Status::Refused, format!("failed with {token}"))
                .with_inputs(vec!["https://example.test/patch?token=hidden-param".into()]),
        );
        r.push(Row::new(
            "b.log",
            Status::Findings,
            format!("Authorization: Bearer {secret}"),
        ));
        r.notice(format!("retry key {token}"));
        let md = r.markdown();
        assert!(md.contains("# Verilume report"), "{md:?}");
        assert!(md.contains("0.27.0"), "{md:?}");
        assert!(md.contains("a.log"), "{md:?}");
        assert!(md.contains("refused"), "{md:?}");
        assert!(!md.contains(&token), "the token leaked: {md:?}");
        assert!(!md.contains(secret), "the bearer leaked: {md:?}");
        assert!(
            !md.contains("hidden-param"),
            "the url secret leaked: {md:?}"
        );
        assert!(md.contains("<token-"), "no token label: {md:?}");
        let j = r.json();
        let text = j.to_string();
        assert!(!text.contains(&token), "the token leaked in json: {text:?}");
        assert!(
            !text.contains(secret),
            "the bearer leaked in json: {text:?}"
        );
        assert!(
            !text.contains("hidden-param"),
            "the url secret leaked in json: {text:?}"
        );
    }
}
