//! View → JSON findings…: the findings of JSON parse, schema drift, shape difference, key
//! difference and evaluation near-duplicates in one filterable list. A click opens the file and
//! line a finding names, and each check exports the same JSON lines as the command line's
//! `--json`.

use std::io::{self, Write as _};
use std::path::{Path, PathBuf};

use egui::FontId;
use serde_json::Value;

use verilume::file::display_path;
use verilume::jobs::{CancelToken, Progress};
use verilume::json_check;
use verilume::json_fields::{self, ShapeDiff};
use verilume::json_findings;
use verilume::keydiff::{self, Status};
use verilume::near_dup;
use verilume::text::TextBuf;

use super::filter_panel::{file_name, fmt_count};
use super::i18n::{tr, trf};
use super::tasks::{self, TaskOutcome};
use super::VerilumeApp;

/// The CLI's default `--top`, so an export of a check agrees with the same command without options.
pub(crate) const TOP: usize = 10;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Parse,
    Schema,
    Shape,
    Key,
    Eval,
}

impl Kind {
    pub const ALL: [Kind; 5] = [
        Kind::Parse,
        Kind::Schema,
        Kind::Shape,
        Kind::Key,
        Kind::Eval,
    ];

    fn label(self) -> &'static str {
        match self {
            Kind::Parse => tr("Parse"),
            Kind::Schema => tr("Schema"),
            Kind::Shape => tr("Shape"),
            Kind::Key => tr("Key"),
            Kind::Eval => tr("Duplicates"),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Export {
    Schema,
    Shape,
    Key,
    Eval,
}

impl Export {
    pub(crate) fn key(self) -> &'static str {
        match self {
            Export::Schema => "schema",
            Export::Shape => "shapediff",
            Export::Key => "keydiff",
            Export::Eval => "eval",
        }
    }
}

/// One row of the window: what kind of finding it is, the file and line it belongs to, and what
/// the checker said.
#[derive(Debug)]
pub struct Finding {
    pub kind: Kind,
    pub file: PathBuf,
    /// 1-based line when the finding names one; a schema, shape or key finding names its file.
    pub line: Option<u64>,
    pub detail: String,
}

/// One run of the checks over a file and, when chosen, a second one.
pub struct Run {
    pub findings: Vec<Finding>,
    pub notes: Vec<String>,
    pub schema_json: Option<Value>,
    pub shape_json: Option<Value>,
    pub key_json: Vec<Value>,
    pub eval_json: Vec<Value>,
    pub near: near_dup::Options,
}

pub struct JsonFindingsUi {
    pub open: bool,
    pub first: Option<PathBuf>,
    pub second: Option<PathBuf>,
    pub keys: String,
    pub field: String,
    pub threshold: String,
    pub filter: String,
    pub kind: Option<Kind>,
    pub run: Option<Run>,
    pub busy: bool,
    pub task: Option<u64>,
    pub error: Option<String>,
}

impl Default for JsonFindingsUi {
    fn default() -> Self {
        Self {
            open: false,
            first: None,
            second: None,
            keys: verilume::repair::DEFAULT_KEY.to_string(),
            field: String::new(),
            threshold: near_dup::DEFAULT_THRESHOLD.to_string(),
            filter: String::new(),
            kind: None,
            run: None,
            busy: false,
            task: None,
            error: None,
        }
    }
}

enum Action {
    PickFirst,
    PickSecond,
    ClearFirst,
    ClearSecond,
    Check,
    Export(Export),
    Clean,
    CleanTrain,
    Open(usize),
}

/// Whether the file reads as JSON Lines: by its name (also behind a compression suffix), or its
/// first lines, the same way Search → Check JSON decides.
fn looks_like_lines(path: &Path, buf: &TextBuf) -> bool {
    let t = file_name(path).to_ascii_lowercase();
    let t = t
        .strip_suffix(".gz")
        .or_else(|| t.strip_suffix(".zst"))
        .or_else(|| t.strip_suffix(".xz"))
        .or_else(|| t.strip_suffix(".bz2"))
        .unwrap_or(&t);
    if t.ends_with(".jsonl") || t.ends_with(".ndjson") {
        return true;
    }
    let end = buf.len().min(64 * 1024);
    let Some(b) = buf.read(0..end) else {
        return false;
    };
    let lines: Vec<&[u8]> = b
        .split(|&c| c == b'\n')
        .map(|l| l.trim_ascii())
        .filter(|l| !l.is_empty())
        .take(3)
        .collect();
    lines.len() > 1
        && lines
            .iter()
            .all(|l| l.first() == Some(&b'{') && l.last() == Some(&b'}'))
}

fn schema_findings(
    file: &Path,
    fields: &json_fields::Fields,
    drift: &json_fields::Drift,
) -> Vec<Finding> {
    let mut out = Vec::new();
    let mut push = |detail: String| {
        out.push(Finding {
            kind: Kind::Schema,
            file: file.to_path_buf(),
            line: None,
            detail,
        });
    };
    for (path, seen) in &drift.missing {
        push(format!(
            "schema: not in every record: {path} ({seen} of {})",
            fields.records
        ));
    }
    for (path, types) in &drift.mixed {
        push(format!(
            "schema: more than one kind of value: {path} ({types})"
        ));
    }
    for (a, b, edits) in &drift.clashes {
        push(format!(
            "schema: names that read as each other misspelled: {a}, {b} ({edits} edits)"
        ));
    }
    out
}

fn shape_findings(first: &Path, second: &Path, diff: &ShapeDiff) -> Vec<Finding> {
    let mut out = Vec::new();
    let mut push = |file: &Path, detail: String| {
        out.push(Finding {
            kind: Kind::Shape,
            file: file.to_path_buf(),
            line: None,
            detail,
        });
    };
    for (path, (seen, records)) in &diff.dropped {
        push(
            first,
            format!("shape: only in the first file: {path} ({seen} of {records})"),
        );
    }
    for (path, (seen, records)) in &diff.added {
        push(
            second,
            format!("shape: only in the second file: {path} ({seen} of {records})"),
        );
    }
    for (path, was, now) in &diff.kinds {
        push(
            second,
            format!("shape: kind changed: {path}: {was} -> {now}"),
        );
    }
    for (path, x, y) in &diff.optional {
        push(
            second,
            format!(
                "shape: held by every record in one file only: {path}: {} of {}, {} of {}",
                x.0, x.1, y.0, y.1
            ),
        );
    }
    out
}

fn key_finding(first: &Path, second: &Path, f: &keydiff::Finding) -> Finding {
    let file = match f.status {
        Status::Removed => first,
        _ => second,
    };
    let value = |v: &str| {
        if v.is_empty() {
            "(none)".to_string()
        } else {
            v.to_string()
        }
    };
    let fields = f
        .fields
        .iter()
        .map(|(name, was, now)| format!("{name}: {} -> {}", value(was), value(now)))
        .collect::<Vec<_>>()
        .join("; ");
    let head = format!("key: {}  {}", f.status.as_str(), f.key);
    let detail = if fields.is_empty() {
        head
    } else {
        format!("{head}  {fields}")
    };
    Finding {
        kind: Kind::Key,
        file: file.to_path_buf(),
        line: None,
        detail,
    }
}

/// The findings the chips and the text filter leave, as indices into the run's list.
pub(crate) fn shown_findings(run: &Run, kind: Option<Kind>, filter: &str) -> Vec<usize> {
    let needle = filter.to_lowercase();
    run.findings
        .iter()
        .enumerate()
        .filter(|(_, f)| {
            kind.is_none_or(|k| k == f.kind)
                && (needle.is_empty()
                    || f.detail.to_lowercase().contains(&needle)
                    || file_name(&f.file).to_lowercase().contains(&needle))
        })
        .map(|(i, _)| i)
        .collect()
}

/// Runs every JSON finding check over the first file and, when given, the pair checks against the
/// second. `Ok(None)` means the run was cancelled.
pub(crate) fn check_json_findings(
    first: &Path,
    second: Option<&Path>,
    keys: &[String],
    near: &near_dup::Options,
    progress: &Progress,
    cancel: &CancelToken,
) -> Result<Option<Run>, String> {
    let buf = super::json_diff_panel::open_text(first)?;
    let mut findings = Vec::new();
    let mut notes = Vec::new();
    progress.set_done(0);
    let lines_file = looks_like_lines(first, &buf);
    let checked = if lines_file {
        let out = json_check::check_lines(&buf, cancel, Some(progress), |p| {
            findings.push(Finding {
                kind: Kind::Parse,
                file: first.to_path_buf(),
                line: Some(buf.line_of(p.at).0 + 1),
                detail: format!("parse: {}", p.message),
            });
        })
        .map_err(|e| e.to_string())?;
        let Some(c) = out else {
            return Ok(None);
        };
        c
    } else {
        let Some(c) = json_check::check_document(&buf, cancel, Some(progress)) else {
            return Ok(None);
        };
        for p in &c.problems {
            findings.push(Finding {
                kind: Kind::Parse,
                file: first.to_path_buf(),
                line: Some(buf.line_of(p.at).0 + 1),
                detail: format!("parse: {}", p.message),
            });
        }
        c
    };
    if checked.capped {
        notes.push(format!(
            "parse: only the first {} problems are listed",
            json_check::PROBLEMS_MAX
        ));
    }

    progress.set_done(0);
    let Some(fields) =
        json_fields::field_stats(&buf, cancel, Some(progress)).map_err(|e| e.to_string())?
    else {
        return Ok(None);
    };
    let mut schema_json = None;
    if fields.skipped > 0 {
        notes.push(format!(
            "schema: {} line(s) that are not JSON objects were left out",
            fields.skipped
        ));
    }
    if fields.capped {
        notes.push(format!(
            "schema: only the first {} fields are listed",
            json_fields::PATHS_MAX
        ));
    }
    if fields.records == 0 {
        notes.push("schema: no JSON records".into());
    } else {
        let drift = fields.drift();
        findings.extend(schema_findings(first, &fields, &drift));
        schema_json = Some(json_findings::schema_record(first, &fields, &drift, TOP));
    }

    let second_buf = match second {
        Some(path) => Some(super::json_diff_panel::open_text(path)?),
        None => None,
    };
    let (mut shape_json, mut key_json) = (None, Vec::new());
    if let (Some(second_path), Some(buf2)) = (second, second_buf.as_ref()) {
        progress.set_done(0);
        let Some(after) =
            json_fields::field_stats(buf2, cancel, Some(progress)).map_err(|e| e.to_string())?
        else {
            return Ok(None);
        };
        if fields.records > 0 && after.records > 0 {
            let diff = fields.shape_diff(&after);
            findings.extend(shape_findings(first, second_path, &diff));
            shape_json = Some(json_findings::shapediff_record(
                first,
                second_path,
                &fields,
                &after,
                &diff,
                TOP,
            ));
        } else if after.records == 0 {
            notes.push("shape: the second file has no JSON records".into());
        } else {
            notes.push("shape: the first file has no JSON records".into());
        }
        if fields.records + after.records == 0 {
            notes.push("keydiff: neither file holds a JSON record".into());
        } else {
            let mut records = Vec::new();
            let out =
                keydiff::compare(&buf, buf2, (first, second_path), keys, false, cancel, |f| {
                    records.push(json_findings::keydiff_finding_record(&f));
                    findings.push(key_finding(first, second_path, &f));
                })?;
            let Some(stats) = out else {
                return Ok(None);
            };
            let repeated = stats.dup_before + stats.dup_after;
            if repeated > 0 {
                notes.push(format!(
                    "keydiff: {repeated} key(s) held by more than one record"
                ));
            }
            let unparsed = stats.unparsed_before + stats.unparsed_after;
            if unparsed > 0 {
                notes.push(format!(
                    "keydiff: {unparsed} line(s) read as no JSON object"
                ));
            }
            let keyless = stats.keyless_before + stats.keyless_after;
            if keyless > 0 {
                notes.push(format!(
                    "keydiff: {keyless} record(s) without a value for the key"
                ));
            }
            if stats.gained_nulls > 0 {
                notes.push(format!(
                    "keydiff: {} field(s) a record grew whose value is null",
                    stats.gained_nulls
                ));
            }
            records.push(json_findings::keydiff_total_record(
                first,
                second_path,
                keys,
                &stats,
                None,
            ));
            key_json = records;
        }
    }

    let mut eval_json = Vec::new();
    if !lines_file {
        notes.push("eval: not JSON Lines".into());
    } else {
        progress.set_done(0);
        let report = match second_buf.as_ref() {
            Some(buf2) => near_dup::check_against(&buf, buf2, near, cancel, Some(progress)),
            None => near_dup::check_within(&buf, near, cancel, Some(progress)),
        }
        .map_err(|e| e.to_string())?;
        let Some(report) = report else {
            return Ok(None);
        };
        let corpus_empty = report.corpus.as_ref().is_some_and(|c| c.used == 0);
        if report.scanned.records == 0 {
            notes.push("eval: no JSON Lines records".into());
        } else if report.scanned.used == 0 {
            notes.push("eval: no record held text to compare; set Text field".into());
        } else if corpus_empty {
            let has_records = report.corpus.as_ref().is_some_and(|c| c.records > 0);
            if has_records {
                notes.push("eval: the second file held no text to compare".into());
            } else {
                notes.push("eval: the second file has no JSON Lines records".into());
            }
        } else {
            for f in &report.findings {
                let detail = match second {
                    Some(second_path) => format!(
                        "leak: also in {} line {} (similarity {:.2})",
                        file_name(second_path),
                        f.right,
                        f.similarity
                    ),
                    None => format!(
                        "duplicate: repeats line {} (similarity {:.2})",
                        f.right, f.similarity
                    ),
                };
                findings.push(Finding {
                    kind: Kind::Eval,
                    file: first.to_path_buf(),
                    line: Some(f.left),
                    detail,
                });
                eval_json.push(json_findings::eval_check_finding_record(first, second, f));
            }
            if report.scanned.missing > 0 {
                notes.push(format!(
                    "eval: {} record(s) had no text to compare",
                    report.scanned.missing
                ));
            }
            if report.scanned.bad > 0 {
                notes.push(format!(
                    "eval: {} line(s) read as no JSON",
                    report.scanned.bad
                ));
            }
            if let Some(c) = report.corpus.as_ref() {
                if c.missing > 0 {
                    notes.push(format!(
                        "eval: second file: {} record(s) had no text to compare",
                        c.missing
                    ));
                }
                if c.bad > 0 {
                    notes.push(format!(
                        "eval: second file: {} line(s) read as no JSON",
                        c.bad
                    ));
                }
            }
            if report.capped {
                notes.push(format!(
                    "eval: only the first {} pairs are listed",
                    near_dup::FINDINGS_MAX
                ));
            }
            eval_json.push(json_findings::eval_check_total_record(
                first, second, near, &report,
            ));
        }
    }

    Ok(Some(Run {
        findings,
        notes,
        schema_json,
        shape_json,
        key_json,
        eval_json,
        near: near.clone(),
    }))
}

impl VerilumeApp {
    /// View → JSON findings…: opens the window on the active file when it is a saved JSON file.
    pub(crate) fn start_json_findings(&mut self) {
        if let Some(p) = self
            .docs
            .get(self.active)
            .filter(|d| d.is_ready())
            .and_then(|d| d.path.clone())
        {
            self.json_findings.first = Some(p);
            self.json_findings.second = None;
        }
        self.json_findings.open = true;
        if self.json_findings.first.is_some() {
            self.check_json_findings();
        }
    }

    pub(crate) fn check_json_findings(&mut self) {
        if self.json_findings.busy {
            return;
        }
        let Some(first) = self.json_findings.first.clone() else {
            self.json_findings.error = Some(tr("No JSON file chosen.").into());
            return;
        };
        let second = self.json_findings.second.clone();
        let keys: Vec<String> = self
            .json_findings
            .keys
            .split(',')
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(str::to_string)
            .collect();
        if second.is_some() && keys.is_empty() {
            self.json_findings.error = Some(tr("Key fields are empty.").into());
            return;
        }
        let threshold = match self.json_findings.threshold.trim().parse::<f64>() {
            Ok(v) if v.is_finite() && (0.0..=1.0).contains(&v) => v,
            _ => {
                self.json_findings.error = Some(tr("Similarity must be between 0 and 1.").into());
                return;
            }
        };
        let field = self.json_findings.field.trim();
        let near = near_dup::Options {
            field: (!field.is_empty()).then(|| field.to_string()),
            threshold,
        };
        self.json_findings.error = None;
        self.json_findings.run = None;
        self.json_findings.busy = true;
        let id = self.spawn_task(
            tr("Checking JSON findings").into(),
            move |progress: &Progress, cancel: &CancelToken| match check_json_findings(
                &first,
                second.as_deref(),
                &keys,
                &near,
                progress,
                cancel,
            ) {
                Ok(Some(run)) => TaskOutcome::JsonFindings(Box::new(Ok(run))),
                Ok(None) => TaskOutcome::Cancelled,
                Err(e) => TaskOutcome::JsonFindings(Box::new(Err(e))),
            },
        );
        self.json_findings.task = Some(id);
    }

    pub(super) fn on_json_findings_done(&mut self, result: Result<Run, String>) {
        match result {
            Ok(run) => {
                self.json_findings.run = Some(run);
                self.json_findings.filter.clear();
                self.json_findings.kind = None;
            }
            Err(e) => self.json_findings.error = Some(e),
        }
    }

    /// Opens the file a finding names, at its line when the finding has one.
    pub(crate) fn open_json_findings_row(&mut self, at: usize) {
        let Some((file, line)) = self
            .json_findings
            .run
            .as_ref()
            .and_then(|r| r.findings.get(at))
            .map(|f| (f.file.clone(), f.line))
        else {
            return;
        };
        self.open_path_at(file, line);
    }

    fn json_findings_lines(&self, kind: Export) -> Option<Vec<Value>> {
        let run = self.json_findings.run.as_ref()?;
        let lines: &[Value] = match kind {
            Export::Schema => std::slice::from_ref(run.schema_json.as_ref()?),
            Export::Shape => std::slice::from_ref(run.shape_json.as_ref()?),
            Export::Key => &run.key_json,
            Export::Eval => &run.eval_json,
        };
        if lines.is_empty() {
            None
        } else {
            Some(lines.to_vec())
        }
    }

    fn pick_json_findings_file(&mut self, start: Option<&Path>) -> Option<PathBuf> {
        let mut dlg = super::native_dialog::file()
            .set_title(tr("Choose file…"))
            .add_filter(
                "JSON",
                &["json", "jsonl", "ndjson", "gz", "zst", "xz", "bz2"],
            );
        let dir = start.and_then(Path::parent).or_else(|| {
            self.docs
                .get(self.active)
                .and_then(|d| d.path.as_ref())
                .and_then(|p| p.parent())
        });
        if let Some(dir) = dir {
            dlg = dlg.set_directory(display_path(dir));
        }
        dlg.pick_file()
    }

    pub(crate) fn export_json_findings(&mut self, kind: Export) {
        if self.json_findings.busy {
            return;
        }
        let Some(lines) = self.json_findings_lines(kind) else {
            return;
        };
        let title = match kind {
            Export::Schema => tr("Export schema JSON…"),
            Export::Shape => tr("Export shapediff JSON…"),
            Export::Key => tr("Export keydiff JSON…"),
            Export::Eval => tr("Export eval JSON…"),
        };
        let name = format!("{}.jsonl", kind.key());
        let Some(target) = self.pick_output_file(title, &name) else {
            return;
        };
        self.write_json_findings(target, lines);
    }

    /// The same export at a path the caller names, which is how a test reaches the writer without
    /// the operating system's save dialog.
    pub(crate) fn export_json_findings_to(&mut self, target: PathBuf, kind: Export) {
        if self.json_findings.busy {
            return;
        }
        let Some(lines) = self.json_findings_lines(kind) else {
            return;
        };
        self.write_json_findings(target, lines);
    }

    /// Writes the evaluation file without its matches at a path the caller names, which is how a
    /// test reaches the writer without the operating system's save dialog.
    pub(crate) fn clean_eval_to(&mut self, target: PathBuf) {
        self.clean_copy_to(target, false);
    }

    /// Writes the training file without the records that appear in the evaluation file at a path
    /// the caller names, which is how a test reaches the writer without the save dialog.
    pub(crate) fn clean_train_to(&mut self, target: PathBuf) {
        self.clean_copy_to(target, true);
    }

    fn clean_copy_to(&mut self, target: PathBuf, train_copy: bool) {
        if self.json_findings.busy {
            return;
        }
        let Some(run) = self.json_findings.run.as_ref() else {
            return;
        };
        if run.eval_json.is_empty() {
            return;
        }
        let Some(first) = self.json_findings.first.clone() else {
            return;
        };
        let second = self.json_findings.second.clone();
        if train_copy && second.is_none() {
            return;
        }
        if super::same_path(&first, &target)
            || second
                .as_deref()
                .is_some_and(|p| super::same_path(p, &target))
        {
            self.json_findings.error = Some(
                tr("The clean copy would overwrite a file it was read from. Choose another file.")
                    .into(),
            );
            return;
        }
        let near = run.near.clone();
        self.json_findings.error = None;
        self.json_findings.busy = true;
        let id = self.spawn_task(
            tr("Saving").into(),
            move |progress: &Progress, cancel: &CancelToken| {
                tasks::write_via_temp(&target, |w| {
                    let buf =
                        super::json_diff_panel::open_text(&first).map_err(io::Error::other)?;
                    let cleaned = if train_copy {
                        let Some(train) = second.as_deref() else {
                            return Ok(None);
                        };
                        let train_buf =
                            super::json_diff_panel::open_text(train).map_err(io::Error::other)?;
                        near_dup::clean_train(&buf, &train_buf, w, &near, cancel, Some(progress))
                    } else {
                        match second.as_deref() {
                            Some(train) => {
                                let train_buf = super::json_diff_panel::open_text(train)
                                    .map_err(io::Error::other)?;
                                near_dup::clean_against(
                                    &buf,
                                    &train_buf,
                                    w,
                                    &near,
                                    cancel,
                                    Some(progress),
                                )
                            }
                            None => near_dup::clean_within(&buf, w, &near, cancel, Some(progress)),
                        }
                    }
                    .map_err(io::Error::other)?;
                    let Some(cleaned) = cleaned else {
                        return Ok(None);
                    };
                    let msg = if train_copy {
                        trf(
                            "Clean training copy written to {file}: {kept} lines kept, \
                             {dropped} records dropped.",
                            &[
                                ("file", &file_name(&target)),
                                ("kept", &fmt_count(cleaned.kept)),
                                ("dropped", &fmt_count(cleaned.dropped)),
                            ],
                        )
                    } else {
                        trf(
                            "Clean copy written to {file}: {kept} lines kept, \
                             {dropped} records dropped.",
                            &[
                                ("file", &file_name(&target)),
                                ("kept", &fmt_count(cleaned.kept)),
                                ("dropped", &fmt_count(cleaned.dropped)),
                            ],
                        )
                    };
                    Ok(Some(msg))
                })
            },
        );
        self.json_findings.task = Some(id);
    }

    fn clean_eval(&mut self) {
        let name = self
            .json_findings
            .first
            .as_ref()
            .and_then(|p| p.file_name())
            .and_then(|n| n.to_str())
            .map(|n| format!("clean-{n}"))
            .unwrap_or_else(|| "clean.jsonl".to_string());
        let Some(target) = self.pick_output_file(tr("Save clean copy…"), &name) else {
            return;
        };
        self.clean_eval_to(target);
    }

    fn clean_train(&mut self) {
        let name = self
            .json_findings
            .second
            .as_ref()
            .and_then(|p| p.file_name())
            .and_then(|n| n.to_str())
            .map(|n| format!("clean-train-{n}"))
            .unwrap_or_else(|| "clean-train.jsonl".to_string());
        let Some(target) = self.pick_output_file(tr("Save clean training copy…"), &name) else {
            return;
        };
        self.clean_train_to(target);
    }

    fn write_json_findings(&mut self, target: PathBuf, lines: Vec<Value>) {
        self.json_findings.busy = true;
        let id = self.spawn_task(tr("Saving").into(), move |_: &Progress, _: &CancelToken| {
            tasks::write_via_temp(&target, |w| {
                for v in &lines {
                    writeln!(w, "{v}")?;
                }
                Ok(Some(trf(
                    "JSON findings written to {file}.",
                    &[("file", &file_name(&target))],
                )))
            })
        });
        self.json_findings.task = Some(id);
    }

    pub(super) fn json_findings_window(&mut self, ctx: &egui::Context) {
        if !self.json_findings.open {
            return;
        }
        let font = FontId::monospace(self.settings.font_size.min(14.0));
        let mut actions: Vec<Action> = Vec::new();
        {
            let JsonFindingsUi {
                open,
                first,
                second,
                keys,
                field,
                threshold,
                filter,
                kind,
                run,
                busy,
                error,
                ..
            } = &mut self.json_findings;
            egui::Window::new(tr("JSON findings"))
                .open(open)
                .default_size([980.0, 560.0])
                .resizable(true)
                .show(ctx, |ui| {
                    ui.horizontal(|ui| {
                        ui.label(tr("File"));
                        if let Some(p) = first.as_ref() {
                            ui.strong(file_name(p));
                            ui.weak(display_path(p));
                        } else {
                            ui.weak(tr("No JSON file chosen."));
                        }
                        if ui
                            .add_enabled(!*busy, egui::Button::new(tr("Choose file…")))
                            .clicked()
                        {
                            actions.push(Action::PickFirst);
                        }
                        if first.is_some()
                            && ui
                                .add_enabled(!*busy, egui::Button::new(tr("Clear")))
                                .clicked()
                        {
                            actions.push(Action::ClearFirst);
                        }
                    });
                    ui.horizontal(|ui| {
                        ui.label(tr("Compare with…"));
                        if let Some(p) = second.as_ref() {
                            ui.strong(file_name(p));
                            ui.weak(display_path(p));
                            if ui
                                .add_enabled(!*busy, egui::Button::new(tr("Clear")))
                                .clicked()
                            {
                                actions.push(Action::ClearSecond);
                            }
                        } else {
                            ui.weak(tr("None"));
                            if ui
                                .add_enabled(!*busy, egui::Button::new(tr("Choose file…")))
                                .clicked()
                            {
                                actions.push(Action::PickSecond);
                            }
                        }
                        ui.separator();
                        ui.label(tr("Key fields"));
                        ui.add_enabled(
                            !*busy,
                            egui::TextEdit::singleline(keys).desired_width(120.0),
                        );
                    });
                    ui.horizontal(|ui| {
                        ui.label(tr("Text field"));
                        ui.add_enabled(
                            !*busy,
                            egui::TextEdit::singleline(field).desired_width(120.0),
                        )
                        .on_hover_text(tr(
                            "The field each record is compared by. Empty reads messages, \
                             conversations, prompt/completion or common fields such as text, \
                             question or input.",
                        ));
                        ui.label(tr("Similarity"));
                        ui.add_enabled(
                            !*busy,
                            egui::TextEdit::singleline(threshold).desired_width(60.0),
                        )
                        .on_hover_text(tr(
                            "Report pairs at or above this similarity, between 0 and 1.",
                        ));
                    });
                    ui.horizontal(|ui| {
                        if ui
                            .add_enabled(!*busy && first.is_some(), egui::Button::new(tr("Check")))
                            .clicked()
                        {
                            actions.push(Action::Check);
                        }
                        if *busy {
                            ui.spinner();
                        }
                        if let Some(e) = error.as_ref() {
                            ui.colored_label(ui.visuals().error_fg_color, e);
                        }
                    });
                    ui.horizontal(|ui| {
                        let schema = run.as_ref().is_some_and(|r| r.schema_json.is_some());
                        let shape = run.as_ref().is_some_and(|r| r.shape_json.is_some());
                        let key = run.as_ref().is_some_and(|r| !r.key_json.is_empty());
                        let eval = run.as_ref().is_some_and(|r| !r.eval_json.is_empty());
                        if ui
                            .add_enabled(
                                !*busy && schema,
                                egui::Button::new(tr("Export schema JSON…")),
                            )
                            .clicked()
                        {
                            actions.push(Action::Export(Export::Schema));
                        }
                        if ui
                            .add_enabled(
                                !*busy && shape,
                                egui::Button::new(tr("Export shapediff JSON…")),
                            )
                            .clicked()
                        {
                            actions.push(Action::Export(Export::Shape));
                        }
                        if ui
                            .add_enabled(
                                !*busy && key,
                                egui::Button::new(tr("Export keydiff JSON…")),
                            )
                            .clicked()
                        {
                            actions.push(Action::Export(Export::Key));
                        }
                        let eval_btn = egui::Button::new(tr("Export eval JSON…"));
                        if ui.add_enabled(!*busy && eval, eval_btn).clicked() {
                            actions.push(Action::Export(Export::Eval));
                        }
                        let clean_btn = egui::Button::new(tr("Save clean copy…"));
                        if ui.add_enabled(!*busy && eval, clean_btn).clicked() {
                            actions.push(Action::Clean);
                        }
                        let clean_train_btn = egui::Button::new(tr("Save clean training copy…"));
                        if ui
                            .add_enabled(!*busy && eval && second.is_some(), clean_train_btn)
                            .clicked()
                        {
                            actions.push(Action::CleanTrain);
                        }
                    });
                    if let Some(r) = run.as_ref() {
                        ui.separator();
                        ui.horizontal(|ui| {
                            ui.strong(trf(
                                "{n} findings",
                                &[("n", &fmt_count(r.findings.len() as u64))],
                            ));
                            ui.add(
                                egui::TextEdit::singleline(filter)
                                    .hint_text(tr("Filter findings"))
                                    .desired_width(220.0),
                            );
                        });
                        ui.horizontal(|ui| {
                            let all =
                                format!("{} {}", tr("All"), fmt_count(r.findings.len() as u64));
                            if ui.selectable_label(kind.is_none(), all).clicked() {
                                *kind = None;
                            }
                            for k in Kind::ALL {
                                let n = r.findings.iter().filter(|f| f.kind == k).count();
                                if n == 0 {
                                    continue;
                                }
                                let label = format!("{} {}", k.label(), fmt_count(n as u64));
                                if ui.selectable_label(*kind == Some(k), label).clicked() {
                                    *kind = Some(k);
                                }
                            }
                        });
                        for note in &r.notes {
                            ui.weak(note);
                        }
                        let shown = shown_findings(r, *kind, filter);
                        if shown.is_empty() {
                            ui.weak(tr("No findings."));
                        }
                        let row_h = ui.ctx().fonts_mut(|f| f.row_height(&font)) + 4.0;
                        egui::ScrollArea::both()
                            .auto_shrink([false, false])
                            .show_rows(ui, row_h, shown.len(), |ui, range| {
                                let lo = range.start.min(shown.len());
                                let hi = range.end.min(shown.len());
                                for &i in &shown[lo..hi] {
                                    let f = &r.findings[i];
                                    let place = match f.line {
                                        Some(n) => format!("{}:{}", file_name(&f.file), n),
                                        None => file_name(&f.file),
                                    };
                                    let text =
                                        format!("[{}] {}  {}", f.kind.label(), place, f.detail);
                                    if ui
                                        .selectable_label(
                                            false,
                                            egui::RichText::new(text).font(font.clone()),
                                        )
                                        .on_hover_text(display_path(&f.file))
                                        .clicked()
                                    {
                                        actions.push(Action::Open(i));
                                    }
                                }
                            });
                    }
                });
        }
        for action in actions {
            match action {
                Action::PickFirst => {
                    let start = self.json_findings.first.clone();
                    if let Some(p) = self.pick_json_findings_file(start.as_deref()) {
                        self.json_findings.first = Some(p);
                        self.json_findings.second = None;
                        self.check_json_findings();
                    }
                }
                Action::PickSecond => {
                    if self.json_findings.first.is_none() {
                        self.json_findings.error = Some(tr("No JSON file chosen.").into());
                        continue;
                    }
                    let start = self
                        .json_findings
                        .second
                        .clone()
                        .or_else(|| self.json_findings.first.clone());
                    if let Some(p) = self.pick_json_findings_file(start.as_deref()) {
                        self.json_findings.second = Some(p);
                        self.check_json_findings();
                    }
                }
                Action::ClearFirst => {
                    self.json_findings.first = None;
                    self.json_findings.second = None;
                    self.json_findings.run = None;
                    self.json_findings.error = None;
                }
                Action::ClearSecond => {
                    self.json_findings.second = None;
                    if self.json_findings.first.is_some() {
                        self.check_json_findings();
                    }
                }
                Action::Check => self.check_json_findings(),
                Action::Export(kind) => self.export_json_findings(kind),
                Action::Clean => self.clean_eval(),
                Action::CleanTrain => self.clean_train(),
                Action::Open(i) => self.open_json_findings_row(i),
            }
        }
    }
}
