//! The format contract: every public file shape documented in FORMATS.md is read here from the
//! fixtures under tests/formats/ or produced by the command and library entry points. A change to
//! a field name, a version gate, an exit code or a report row fails this test beside the fixture
//! that shows the shape to a reader.

use std::fs;
use std::path::{Path, PathBuf};

use serde_json::{json, Value};

use verilume::ai::privacy::Privacy;
use verilume::case::{self, Case, Report as CaseReport, SourceState};
use verilume::headless;
use verilume::mcp;
use verilume::proposal;
use verilume::repair::{self, Refusal, Value as PatchValue, Watch};
use verilume::report::{self, Report, Row, Status};
use verilume::settings_file;
use verilume::workspace::{AuditStatus, Manifest};

const FORMATS: &str = include_str!("../FORMATS.md");
const MANIFEST_V1: &str = include_str!("formats/manifest-v1.workspace.jsonl");
const MANIFEST_V2: &str = include_str!("formats/manifest-v2.workspace.jsonl");
const MANIFEST_V3: &str = include_str!("formats/manifest-v3.workspace.jsonl");
const MANIFEST_V4: &str = include_str!("formats/manifest-v4.workspace.jsonl");
const PATCH: &str = include_str!("formats/patch.jsonl");
const PATCH_CONFLICT: &str = include_str!("formats/patch-conflict.jsonl");
const PATCH_COMPOSITE: &str = include_str!("formats/patch-composite.jsonl");
const MERGE_PATCH: &str = include_str!("formats/merge-patch.jsonl");
const LEDGER: &str = include_str!("formats/ledger.jsonl");
const LEDGER_ROUND2: &str = include_str!("formats/ledger-round2.jsonl");
const LINE_FIX_JOURNAL: &str = include_str!("formats/line-fix-journal.jsonl");
const REPORT_JSON: &str = include_str!("formats/report.json");
const REPORT_MD: &str = include_str!("formats/report.md");
const CASE_REPORT_JSON: &str = include_str!("formats/case-report.json");
const CASE_REPORT_MD: &str = include_str!("formats/case-report.md");
const MCP_HANDSHAKE: &str = include_str!("formats/mcp-handshake.jsonl");
const PROPOSAL: &str = include_str!("formats/proposal.json");
const PROPOSAL_APPLICATION: &str = include_str!("formats/proposal-application.json");

fn root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
}

fn put(dir: &Path, name: &str, bytes: impl AsRef<[u8]>) -> String {
    let path = dir.join(name);
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).unwrap();
    }
    fs::write(&path, bytes).unwrap();
    path.to_string_lossy().into_owned()
}

fn run(args: &[&str]) -> (i32, String, String) {
    let args: Vec<String> = args.iter().map(|s| s.to_string()).collect();
    let (mut out, mut err) = (Vec::new(), Vec::new());
    let code = headless::run(&args, &mut out, &mut err);
    (
        code,
        String::from_utf8(out).unwrap(),
        String::from_utf8(err).unwrap(),
    )
}

fn read_json(path: &Path) -> Value {
    serde_json::from_str(&fs::read_to_string(path).unwrap()).unwrap()
}

fn one_json(out: &str) -> Value {
    serde_json::from_str(out.trim()).unwrap_or_else(|e| panic!("not one JSON record: {e}: {out:?}"))
}

#[test]
fn manifest_versions_one_to_four_read_from_the_fixtures() {
    let d = tempfile::tempdir().unwrap();
    let v1 = PathBuf::from(put(d.path(), "v1.jsonl", MANIFEST_V1));
    let mut m = Manifest::open(&v1).unwrap();
    assert_eq!(m.header().format, "verilume-workspace");
    assert_eq!(m.header().version, 1);
    assert_eq!(m.header().root, "/data/corpus");
    assert_eq!(m.header().created, Some(1700000000));
    assert!(!m.header().follow_links);
    assert_eq!(m.root(), PathBuf::from("/data/corpus"));
    let first = m.next_entry().unwrap().unwrap();
    assert_eq!(first.path, "README.md");
    assert_eq!(
        (first.size, first.mtime, first.mtime_ns),
        (128, Some(1700000100), None)
    );
    let second = m.next_entry().unwrap().unwrap();
    assert_eq!(second.path, "data/clean.jsonl");
    assert_eq!((second.size, second.mtime), (64, Some(1700000200)));
    assert!(m.next_entry().unwrap().is_none());

    let v2 = PathBuf::from(put(d.path(), "v2.jsonl", MANIFEST_V2));
    let mut m = Manifest::open(&v2).unwrap();
    assert_eq!(m.header().version, 2);
    assert!(!m.header().follow_links);
    let first = m.next_entry().unwrap().unwrap();
    assert_eq!(
        first.mtime_ns,
        Some(1700000100123456789),
        "version 2 keeps the sub-second stamp"
    );

    let v3 = PathBuf::from(put(d.path(), "v3.jsonl", MANIFEST_V3));
    let mut m = Manifest::open(&v3).unwrap();
    assert_eq!(m.header().version, 3);
    assert!(m.header().follow_links);
    let first = m.next_entry().unwrap().unwrap();
    assert_eq!(
        first.mtime_ns,
        Some(1700000100123456789),
        "version 3 keeps version 2's sub-second stamp"
    );
    assert_eq!(m.next_entry().unwrap().unwrap().path, "data/clean.jsonl");
    assert!(m.next_entry().unwrap().is_none());

    // Version 4 is the form a walk cut by `--max` leaves: the trailer names the cut, and it is the
    // last record rather than a line the reader has to guess about.
    let v4 = PathBuf::from(put(d.path(), "v4.jsonl", MANIFEST_V4));
    let mut m = Manifest::open(&v4).unwrap();
    assert_eq!(m.header().version, 4);
    assert_eq!(m.next_entry().unwrap().unwrap().path, "README.md");
    assert_eq!(m.next_entry().unwrap().unwrap().path, "data/clean.jsonl");
    assert!(
        m.next_entry().unwrap().is_none(),
        "the trailer is not an entry"
    );
    assert_eq!(
        m.capped(),
        Some(2),
        "the cap is in the file, not in the run"
    );
    assert!(m.next_entry().unwrap().is_none(), "the end stays the end");

    let future = put(
        d.path(),
        "v5.jsonl",
        "{\"format\":\"verilume-workspace\",\"version\":5,\"root\":\"/data/corpus\"}\n",
    );
    let err = match Manifest::open(Path::new(&future)) {
        Ok(_) => panic!("a version 5 manifest must be refused"),
        Err(e) => e.to_string(),
    };
    assert!(err.contains("version 5 is not supported"), "{err}");
    assert!(err.contains("reads 1 to 4"), "{err}");
    let other = put(
        d.path(),
        "other.jsonl",
        "{\"format\":\"someone-else\",\"version\":2,\"root\":\"/data/corpus\"}\n",
    );
    let err = match Manifest::open(Path::new(&other)) {
        Ok(_) => panic!("another format must be refused"),
        Err(e) => e.to_string(),
    };
    assert!(err.contains("not a workspace manifest"), "{err}");
}

#[test]
fn patch_fixtures_merge_by_key_and_refuse_disagreement() {
    let d = tempfile::tempdir().unwrap();
    let patch = PathBuf::from(put(d.path(), "patch.jsonl", PATCH));
    let key = vec!["id".to_string()];
    let fixes = repair::load(&patch, &key).unwrap();
    assert_eq!(fixes.len(), 2, "two keys, one of them stated twice");
    let one = &fixes[0];
    assert_eq!(one.key, vec!["n1"]);
    assert_eq!(one.key_json, r#"{"id":1}"#);
    assert_eq!(
        one.fields,
        vec![
            ("answer".to_string(), PatchValue::Set(b"\"B\"".to_vec())),
            (
                "explanation".to_string(),
                PatchValue::Set(b"\"because B\"".to_vec())
            ),
        ]
    );
    assert_eq!(fixes[1].key, vec!["n2"]);
    assert_eq!(
        fixes[1].fields,
        vec![("answer".to_string(), PatchValue::Set(b"\"C\"".to_vec()))]
    );

    let conflict = PathBuf::from(put(d.path(), "conflict.jsonl", PATCH_CONFLICT));
    match repair::load(&conflict, &key).unwrap_err() {
        Refusal::Disagree(v) => {
            assert_eq!(v.len(), 1, "one unsettled field is one disagreement");
            assert_eq!(v[0].key_json, r#"{"id":1}"#);
            assert_eq!(v[0].field, "answer");
            assert_eq!(v[0].sides.len(), 2);
            assert_eq!(v[0].sides[0].value, "\"B\"");
            assert_eq!(v[0].sides[1].value, "\"C\"");
        }
        other => panic!("expected a disagreement, got {other:?}"),
    }

    let composite = PathBuf::from(put(d.path(), "composite.jsonl", PATCH_COMPOSITE));
    let fixes = repair::load(&composite, &["src".into(), "id".into()]).unwrap();
    assert_eq!(fixes[0].key, vec!["salpha", "n7"]);
    assert_eq!(fixes[0].key_json, r#"{"src":"alpha","id":7}"#);
    assert_eq!(
        fixes[0].fields,
        vec![("note".to_string(), PatchValue::Set(b"\"fixed\"".to_vec()))]
    );

    let merge = PathBuf::from(put(d.path(), "merge.jsonl", MERGE_PATCH));
    let plain = repair::load(&merge, &key).unwrap();
    assert_eq!(
        plain[0].fields[1],
        ("obsolete".to_string(), PatchValue::Set(b"null".to_vec())),
        "an ordinary patch writes the null as a value"
    );
    let removed = repair::load_removals(&merge, &key).unwrap();
    assert_eq!(
        removed[0].fields,
        vec![
            ("answer".to_string(), PatchValue::Set(b"\"B\"".to_vec())),
            ("obsolete".to_string(), PatchValue::Remove),
        ],
        "a merge patch reads null as a removal"
    );
}

#[test]
fn ledger_fixtures_walk_rounds_and_merge_oldest_to_newest() {
    let d = tempfile::tempdir().unwrap();
    let one = PathBuf::from(put(d.path(), "ledger.jsonl", LEDGER));
    let two = PathBuf::from(put(d.path(), "ledger-round2.jsonl", LEDGER_ROUND2));
    let watch = Watch {
        progress: None,
        cancel: None,
        ..Default::default()
    };
    let mut seen = Vec::new();
    let walked = repair::for_each_entry(&[one.clone(), two.clone()], &watch, |e| {
        seen.push(e.clone());
        true
    })
    .unwrap();
    assert_eq!(
        (walked.entries, walked.shown, walked.stopped),
        (3, 3, false)
    );
    assert!(walked.refused.is_empty(), "{:?}", walked.refused);
    assert_eq!(walked.key, vec!["id"]);
    assert_eq!(
        walked.files,
        vec![PathBuf::from("/data/corpus/records.jsonl")]
    );
    assert_eq!(
        (walked.first_at, walked.last_at),
        (Some(1700000000123), Some(1700000005000))
    );
    assert_eq!(
        seen.iter().map(|e| (e.round, e.line)).collect::<Vec<_>>(),
        vec![(0, 1), (0, 2), (1, 1)],
        "rounds are ordered by their earliest entry"
    );
    let first = &seen[0];
    assert_eq!(first.key, r#"{"id":1}"#);
    assert_eq!(
        first.file,
        Some(PathBuf::from("/data/corpus/records.jsonl"))
    );
    assert_eq!(
        first.changes[0],
        repair::LedgerChange {
            field: "answer".into(),
            before: Some("\"A\"".into()),
            after: Some("\"B\"".into()),
            added: false,
            gone: false,
            superseded_by: Some(repair::LedgerSource {
                round: 1,
                ledger: two.clone(),
                line: 1,
            }),
        }
    );
    assert_eq!(
        first.changes[1],
        repair::LedgerChange {
            field: "note".into(),
            before: Some("null".into()),
            after: Some("\"checked\"".into()),
            added: true,
            gone: false,
            superseded_by: None,
        }
    );
    let removed = &seen[1].changes[0];
    assert!(removed.gone && !removed.added);
    assert_eq!(removed.after.as_deref(), Some("\"!\""));
    assert_eq!(removed.before.as_deref(), Some("\"old\""));

    // A bounded reader keeps only what it was shown and says that it stopped early.
    let mut shown = 0;
    let cut = repair::for_each_entry(&[one.clone(), two.clone()], &watch, |_| {
        shown += 1;
        shown < 1
    })
    .unwrap();
    assert_eq!((cut.entries, cut.shown, cut.stopped), (3, 1, true));

    let out = d.path().join("merged.jsonl");
    let merged = repair::merge_ledgers(&[one.clone(), two.clone()], &out, false).unwrap();
    assert_eq!((merged.records, merged.changes, merged.folded), (2, 3, 1));
    assert_eq!(merged.key, vec!["id"]);
    assert_eq!(
        merged.target,
        Some(PathBuf::from("/data/corpus/records.jsonl"))
    );
    assert_eq!(
        merged.files,
        vec![PathBuf::from("/data/corpus/records.jsonl")]
    );
    assert_eq!(merged.from, vec![one.clone(), two.clone()]);
    assert_eq!(
        (merged.first_at, merged.last_at),
        (Some(1700000000123), Some(1700000005000))
    );
    let text = fs::read_to_string(&out).unwrap();
    let expected = concat!(
        "{\"at\":1700000000123,\"file\":\"/data/corpus/records.jsonl\",\"line\":1,",
        "\"key\":{\"id\":1},\"changes\":[",
        "{\"field\":\"answer\",\"before\":\"A\",\"after\":\"C\",\"added\":false,\"gone\":false},",
        "{\"field\":\"note\",\"before\":null,\"after\":\"checked\",",
        "\"added\":true,\"gone\":false}]}\n",
        "{\"at\":1700000001456,\"file\":\"/data/corpus/records.jsonl\",\"line\":2,",
        "\"key\":{\"id\":2},\"changes\":[",
        "{\"field\":\"obsolete\",\"before\":\"old\",\"after\":\"!\",",
        "\"added\":false,\"gone\":true}]}\n",
    );
    assert_eq!(text, expected);
}

#[test]
fn line_fix_journal_fixture_reads_fixes_undo_and_quarantine_entries() {
    use verilume::fix_journal::{
        self, Counts, Digest, Edit, Format, LoadedRecord, LoadedUndo, Quarantine,
    };

    let journal = fix_journal::parse(LINE_FIX_JOURNAL).unwrap();
    assert_eq!(journal.records.len(), 3);
    assert_eq!(journal.fix_count(), 2);
    assert_eq!(journal.undone(), std::collections::BTreeSet::from([1]));

    let LoadedRecord::Fix(first) = &journal.records[0] else {
        panic!("first journal record is not a fix");
    };
    assert_eq!((first.line, first.ordinal), (1, 1));
    assert_eq!(first.entry.at, 1_700_000_000_000);
    assert_eq!(first.entry.format, Format::Jsonl);
    assert_eq!(first.entry.file, "data/bad.jsonl");
    let before = b"{\"id\":1,}\n{\"id\":2,}\n";
    let after = b"{\"id\":1}\n{\"id\":2}\n";
    assert_eq!(first.entry.before, fix_journal::digest_bytes(before));
    assert_eq!(first.entry.after, fix_journal::digest_bytes(after));
    assert_eq!(
        first.entry.before,
        Digest {
            bytes: 20,
            sha256: "661c2d8d89f01407a71e8363b4a7f3769b06bdb47c75b07c269fc38dd4a53736".into(),
        }
    );
    assert_eq!(
        first.entry.counts,
        Counts {
            records: 2,
            repaired: 2,
            unrepaired: 0,
        }
    );
    assert_eq!(
        first.entry.edits,
        vec![
            Edit {
                at: 7,
                line: 1,
                before: b",".to_vec(),
                after: Vec::new(),
            },
            Edit {
                at: 17,
                line: 2,
                before: b",".to_vec(),
                after: Vec::new(),
            },
        ]
    );
    let sidecar = b"{\"line\":3,\"text\":\"{broken\"}\n";
    let quarantine = first.entry.quarantine.as_ref().unwrap();
    assert_eq!(
        quarantine,
        &Quarantine {
            file: "quarantine/bad.jsonl".into(),
            bytes: 28,
            sha256: "305b3bb062a49103b1c0578a058eea162c4b4465305090efe6d8978ea5dc9d89".into(),
        }
    );
    assert_eq!(quarantine.bytes as usize, sidecar.len());
    assert_eq!(quarantine.sha256, fix_journal::digest_bytes(sidecar).sha256);
    assert_eq!(
        fix_journal::apply_forward(before, &first.entry.edits).unwrap(),
        after
    );
    assert_eq!(
        fix_journal::apply_reverse(after, &first.entry.edits).unwrap(),
        before
    );

    let LoadedRecord::Fix(second) = &journal.records[1] else {
        panic!("second journal record is not a fix");
    };
    assert_eq!((second.line, second.ordinal), (2, 2));
    assert_eq!(second.entry.format, Format::Csv);
    assert_eq!(second.entry.file, "data/table.csv");
    let csv_before = b"a,b\n1,2\n";
    let csv_after = b"a,b\n1,\"2\"\n";
    assert_eq!(second.entry.before, fix_journal::digest_bytes(csv_before));
    assert_eq!(second.entry.after, fix_journal::digest_bytes(csv_after));
    assert_eq!(
        second.entry.edits,
        vec![Edit {
            at: 6,
            line: 2,
            before: b"2".to_vec(),
            after: b"\"2\"".to_vec(),
        }]
    );
    assert_eq!(second.entry.quarantine, None);
    assert_eq!(
        fix_journal::apply_forward(csv_before, &second.entry.edits).unwrap(),
        csv_after
    );
    assert_eq!(
        fix_journal::apply_reverse(csv_after, &second.entry.edits).unwrap(),
        csv_before
    );

    assert_eq!(
        journal.records[2],
        LoadedRecord::Undo(LoadedUndo {
            line: 3,
            at: 1_700_000_001_000,
            ordinal: 1,
        })
    );

    let lines: Vec<&str> = LINE_FIX_JOURNAL.lines().collect();
    assert_eq!(lines.len(), 3);
    assert_eq!(fix_journal::encode_fix(&first.entry).unwrap(), lines[0]);
    assert_eq!(fix_journal::encode_fix(&second.entry).unwrap(), lines[1]);
    assert_eq!(
        fix_journal::encode_undo(1_700_000_001_000, 1).unwrap(),
        lines[2]
    );
}

#[test]
fn line_fix_journal_rejects_malformed_and_absolute_path_entries() {
    let lines: Vec<&str> = LINE_FIX_JOURNAL.lines().collect();
    let first = lines[0];
    let err = verilume::fix_journal::parse(&format!("{first}\n{{broken\n")).unwrap_err();
    assert!(
        err.contains("line 2") && err.contains("invalid JSON"),
        "{err}"
    );
    let err = verilume::fix_journal::parse("\n").unwrap_err();
    assert!(
        err.starts_with("line 1: ") && err.contains("blank line"),
        "{err}"
    );

    let absolute = std::env::temp_dir()
        .join("data")
        .join("bad.jsonl")
        .to_string_lossy()
        .into_owned();
    let mut entry: Value = serde_json::from_str(first).unwrap();
    entry["file"] = json!(absolute.clone());
    let err = verilume::fix_journal::parse(&format!("{entry}\n")).unwrap_err();
    assert!(
        err.starts_with("line 1: ") && err.contains("must be relative"),
        "{err}"
    );
    let mut entry: Value = serde_json::from_str(first).unwrap();
    entry["quarantine"]["file"] = json!(absolute.clone());
    let err = verilume::fix_journal::parse(&format!("{entry}\n")).unwrap_err();
    assert!(
        err.starts_with("line 1: ") && err.contains("must be relative"),
        "{err}"
    );
    let mut entry: Value = serde_json::from_str(first).unwrap();
    entry["version"] = json!(2);
    let err = verilume::fix_journal::parse(&format!("{entry}\n")).unwrap_err();
    assert!(
        err.starts_with("line 1: ") && err.contains("unsupported journal version 2"),
        "{err}"
    );

    let d = tempfile::tempdir().unwrap();
    let target = d.path().join("data").join("bad.jsonl");
    fs::create_dir_all(target.parent().unwrap()).unwrap();
    let original = b"{\"id\":1,}\n{\"id\":2,}\n";
    fs::write(&target, original).unwrap();
    let malformed = put(d.path(), "malformed.jsonl", format!("{first}\n{{broken\n"));
    let malformed_before = fs::read(&malformed).unwrap();
    let (code, out, err) = run(&["csv-fix", "--revert", &malformed]);
    assert_eq!((code, out.as_str()), (2, ""), "{err}");
    assert!(
        err.contains("line 2") && err.contains("invalid JSON"),
        "{err}"
    );
    assert_eq!(fs::read(&target).unwrap(), original);
    assert_eq!(fs::read(&malformed).unwrap(), malformed_before);

    let mut entry: Value = serde_json::from_str(first).unwrap();
    entry["file"] = json!(absolute);
    let absolute_journal = put(d.path(), "absolute.jsonl", format!("{entry}\n"));
    let absolute_before = fs::read(&absolute_journal).unwrap();
    let (code, out, err) = run(&["csv-fix", "--revert", &absolute_journal]);
    assert_eq!((code, out.as_str()), (2, ""), "{err}");
    assert!(
        err.contains("line 1") && err.contains("must be relative"),
        "{err}"
    );
    assert_eq!(fs::read(&target).unwrap(), original);
    assert_eq!(fs::read(&absolute_journal).unwrap(), absolute_before);
}

#[test]
fn report_model_matches_both_fixtures() {
    let mut r = Report::new("verilume", "0.27.0", 1_766_614_800);
    r.notice("run: repair");
    r.notice("key fields: id");
    r.push(
        Row::new(
            "done.log",
            Status::Ok,
            "repaired 2 records; 1 already agreed",
        )
        .with_inputs(vec!["patch.jsonl".into()])
        .with_counts(2, 1, 0)
        .with_verified(true),
    );
    r.push(
        Row::new(
            "drift.log",
            Status::Findings,
            "the file does not hold 1 corrections: id=7 answer",
        )
        .with_inputs(vec!["patch.jsonl".into()])
        .with_counts(0, 0, 1)
        .with_verified(false),
    );
    r.push(
        Row::new("held.log", Status::Refused, "protected field answer")
            .with_inputs(vec!["protected.jsonl".into()]),
    );
    r.push(Row::new(
        "cut.log",
        Status::Cancelled,
        "stopped before this file",
    ));
    assert_eq!(r.summary.ok, 1);
    assert_eq!(r.summary.findings, 1);
    assert_eq!(r.summary.refused, 1);
    assert_eq!(r.summary.cancelled, 1);
    assert_eq!(r.summary.total(), 4);
    let fixture: Value = serde_json::from_str(REPORT_JSON).unwrap();
    assert_eq!(r.json(), fixture);
    assert_eq!(r.markdown(), REPORT_MD);
    assert_eq!(report::KIND, "verilume.report");
    assert_eq!(report::VERSION, 1);
    let (md, json_path) = report::pair_paths(Path::new("/tmp/example.json"));
    assert_eq!(md, Path::new("/tmp/example.md"));
    assert_eq!(json_path, Path::new("/tmp/example.json"));
    let (md, json_path) = report::pair_paths(Path::new("/tmp/audit"));
    assert_eq!(md, Path::new("/tmp/audit.md"));
    assert_eq!(json_path, Path::new("/tmp/audit.json"));
    let _ = Status::Ok.word();
}

#[test]
fn case_report_model_matches_both_fixtures_and_keeps_paths() {
    let input = r#"{
      "format": "verilume-case",
      "version": 1,
      "title": "Payment incident",
      "summary": "Payment timeouts after deploy.",
      "created": "2026-12-08T04:10:00Z",
      "updated": "2026-12-08T04:12:00Z",
      "sources": [
        {
          "id": 1,
          "path": "/data/logs/incident.log",
          "rel": "incident.log",
          "size": 85,
          "modified": "2026-12-08T04:00:00Z",
          "head_sha256": "15da9a3fd4422d5ae06cc21e0d7d9bc1a9841fec0ad8e0aa71b8e71d21354d19",
          "head_len": 85,
          "encoding": "UTF-8"
        },
        {
          "id": 2,
          "path": "/data/archive.zip",
          "rel": "archive.zip",
          "member": "archive/old.log",
          "unpacked": true,
          "size": 210,
          "modified": "2026-12-08T04:05:00Z",
          "head_sha256": "15da9a3fd4422d5ae06cc21e0d7d9bc1a9841fec0ad8e0aa71b8e71d21354d19",
          "head_len": 85,
          "encoding": "UTF-8"
        }
      ],
      "evidence": [
        {
          "source": 1,
          "start": 37,
          "end": 85,
          "line": 2,
          "line_exact": true,
          "sha256": "e03b75f3ed55db8dd022236d9b20ac89c8d232abaca399a1f5b48927a71b3e95",
          "text": "2026-12-08T09:01:02+05:00 ERROR pay timeout id=7",
          "time": "2026-12-08T09:01:02+05:00",
          "zone": "+05:00",
          "utc": "2026-12-08T04:01:02Z",
          "note": "Payment provider stopped responding.",
          "added": "2026-12-08T04:12:00Z"
        },
        {
          "source": 2,
          "start": 37,
          "end": 85,
          "line": 2,
          "line_exact": true,
          "sha256": "e03b75f3ed55db8dd022236d9b20ac89c8d232abaca399a1f5b48927a71b3e95",
          "text": "2026-12-08T09:01:02+05:00 ERROR pay timeout id=7",
          "time": "2026-12-08T09:01:02+05:00",
          "zone": "+05:00",
          "utc": "2026-12-08T04:01:02Z",
          "note": "Copy of the timeout kept in the archive.",
          "added": "2026-12-08T04:13:00Z"
        }
      ]
    }"#;
    let c = Case::parse(input).unwrap();
    let r = CaseReport {
        sources: vec![(1, SourceState::Same), (2, SourceState::NotChecked)],
        evidence: vec![case::EvidenceState::Ok, case::EvidenceState::Unchecked],
    };
    assert_eq!(case::REPORT_KIND, "verilume.case-report");
    assert_eq!(case::REPORT_VERSION, 1);
    let json = case::json_at(&c, Some(&r), 1_796_703_600);
    let fixture: Value = serde_json::from_str(CASE_REPORT_JSON).unwrap();
    assert_eq!(json, fixture);
    assert_eq!(
        case::markdown(&c, Some(&r), &|t| t.to_string()),
        CASE_REPORT_MD
    );
    assert_eq!(fixture["sources"][0]["rel"], "incident.log");
    assert_eq!(fixture["sources"][1]["member"], "archive/old.log");
    assert_eq!(fixture["sources"][1]["unpacked"], true);
    assert_eq!(fixture["evidence"][1]["path"], "/data/archive.zip");
    assert_eq!(fixture["evidence"][1]["rel"], "archive.zip");
    assert_eq!(fixture["evidence"][1]["member"], "archive/old.log");
}

#[test]
fn workspace_commands_print_the_documented_json_and_exit_codes() {
    let d = tempfile::tempdir().unwrap();
    let root = d.path().join("corpus");
    fs::create_dir_all(root.join("sub")).unwrap();
    fs::write(root.join("good.csv"), b"a,b\n1,2\n").unwrap();
    fs::write(root.join("bad.csv"), b"a,b\n1,\"2\"x\n").unwrap();
    fs::write(root.join("sub/ok.jsonl"), b"{\"a\":1}\n").unwrap();
    fs::write(root.join("gone.csv"), b"a,b\n1,2\n").unwrap();
    let index = d.path().join("corpus.jsonl");
    let (root_s, index_s) = (root.to_str().unwrap(), index.to_str().unwrap());

    let (code, out, err) = run(&["workspace", "index", root_s, "--out", index_s, "--json"]);
    assert_eq!(code, 0, "{err}");
    let got = one_json(&out);
    for key in [
        "index",
        "root",
        "files",
        "bytes",
        "excluded",
        "excluded_by_rule",
        "unreadable",
        "capped",
    ] {
        assert!(got.get(key).is_some(), "no {key} in {got}");
    }
    assert_eq!(got["index"], index_s);
    assert_eq!(got["files"], 4);
    assert_eq!(got["excluded"], 0);
    assert_eq!(got["capped"], false);

    // The file on disk is the version 4 header followed by one entry per file in walk order.
    let lines: Vec<Value> = fs::read_to_string(&index)
        .unwrap()
        .lines()
        .map(|l| serde_json::from_str(l).unwrap())
        .collect();
    assert_eq!(lines.len(), 5);
    assert_eq!(lines[0]["format"], "verilume-workspace");
    assert_eq!(lines[0]["version"], 4);
    assert_eq!(lines[0]["root"], got["root"]);
    assert!(lines[0].get("follow_links").is_none());
    let paths: Vec<&str> = lines[1..]
        .iter()
        .map(|e| e["path"].as_str().unwrap())
        .collect();
    assert_eq!(
        paths,
        vec!["bad.csv", "gone.csv", "good.csv", "sub/ok.jsonl"]
    );
    assert!(lines[1..].iter().all(|e| e.get("size").is_some()));

    let (code, out, err) = run(&["workspace", "stats", index_s, "--json"]);
    assert_eq!(code, 0, "{err}");
    let stats = one_json(&out);
    assert_eq!(stats["root"], got["root"]);
    assert_eq!(stats["files"], 4);
    assert!(stats["extensions"]
        .as_array()
        .unwrap()
        .iter()
        .any(|e| e["extension"] == "csv" && e["files"] == 3));

    // A removed file shows up in diff without writing, and diff exits 1 for a finding.
    fs::remove_file(root.join("gone.csv")).unwrap();
    let before = fs::read(&index).unwrap();
    let (code, out, err) = run(&["workspace", "diff", index_s, "--json"]);
    assert_eq!(code, 1, "{err}");
    let diff = one_json(&out);
    for key in [
        "command",
        "root",
        "added",
        "removed",
        "changed",
        "same",
        "missing",
        "unreadable",
        "over_limit",
        "findings",
        "capped",
        "truncated",
        "rows",
    ] {
        assert!(diff.get(key).is_some(), "no {key} in {diff}");
    }
    assert_eq!(diff["command"], "diff");
    assert_eq!(
        (diff["missing"].as_u64(), diff["same"].as_u64()),
        (Some(1), Some(3))
    );
    assert_eq!(diff["findings"], 1);
    assert!(diff["rows"]
        .as_array()
        .unwrap()
        .iter()
        .any(|r| r["path"] == "gone.csv" && r["status"] == "missing" && r["to"].is_null()));
    assert_eq!(fs::read(&index).unwrap(), before, "diff is read-only");

    fs::write(root.join("good.csv"), b"a,b\n1,22\n").unwrap();
    fs::write(root.join("new.txt"), b"three\n").unwrap();
    let (code, out, err) = run(&["workspace", "refresh", index_s, "--json"]);
    assert_eq!(code, 1, "{err}");
    let refreshed = one_json(&out);
    assert_eq!(refreshed["command"], "refresh");
    assert_eq!(refreshed["index"], index_s);
    assert_eq!(
        (
            refreshed["added"].as_u64(),
            refreshed["removed"].as_u64(),
            refreshed["changed"].as_u64(),
            refreshed["same"].as_u64(),
            refreshed["files"].as_u64(),
            refreshed["findings"].as_u64(),
        ),
        (Some(1), Some(1), Some(1), Some(2), Some(4), Some(3))
    );
    let row = |path: &str| {
        refreshed["rows"]
            .as_array()
            .unwrap()
            .iter()
            .find(|r| r["path"] == path)
            .unwrap_or_else(|| panic!("no row for {path}: {refreshed}"))
    };
    assert_eq!(row("new.txt")["status"], "added");
    assert!(row("new.txt")["from"].is_null());
    assert_eq!(row("gone.csv")["status"], "removed");
    assert!(row("gone.csv")["to"].is_null());
    assert_eq!(row("good.csv")["status"], "changed");

    let (code, out, err) = run(&["workspace", "diff", index_s, "--json"]);
    assert_eq!(code, 0, "{err}");
    assert_eq!(one_json(&out)["findings"], 0);

    let (code, out, err) = run(&["workspace", "audit", index_s, "--json"]);
    assert_eq!(code, 1, "{err}");
    let audit = one_json(&out);
    for key in [
        "command",
        "root",
        "ok",
        "findings",
        "changed",
        "missing",
        "unreadable",
        "skipped",
        "skipped_binary",
        "over_limit",
        "truncated",
        "cancelled",
        "ledgers",
        "schema",
        "shape",
        "rows",
    ] {
        assert!(audit.get(key).is_some(), "no {key} in {audit}");
    }
    assert_eq!(audit["ledgers"], json!([]));
    assert_eq!(audit["schema"], json!(false));
    assert!(audit["shape"].is_null());
    assert_eq!(audit["command"], "workspace audit");
    assert_eq!(audit["findings"], 1);
    assert_eq!(audit["ok"], 3);
    let rows = audit["rows"].as_array().unwrap();
    let bad = rows.iter().find(|r| r["path"] == "bad.csv").unwrap();
    assert_eq!(bad["status"], AuditStatus::Findings.word());
    assert!(bad["findings"].as_u64().unwrap() > 0);
    assert!(bad.get("error").is_none());
    assert!(bad.get("size").is_some() && bad.get("mtime_ns").is_some());
    for key in ["path", "status", "findings", "details"] {
        assert!(rows.iter().all(|r| r.get(key).is_some()), "row lacks {key}");
    }

    let report_md = d.path().join("audit.md");
    let (code, _, err) = run(&[
        "workspace",
        "audit",
        index_s,
        "--report",
        report_md.to_str().unwrap(),
    ]);
    assert_eq!(code, 1, "{err}");
    let md = fs::read_to_string(&report_md).unwrap();
    assert!(md.starts_with("# Verilume report\n"), "{md}");
    assert!(md.contains("| findings |"), "{md}");
    let rec = read_json(&d.path().join("audit.json"));
    assert_eq!(rec["kind"], report::KIND);
    assert_eq!(rec["version"], report::VERSION);
    assert_eq!(rec["summary"]["findings"], 1);
    assert!(rec["notices"].to_string().contains("scope: workspace"));

    let missing = d.path().join("missing.jsonl");
    let (code, out, err) = run(&["workspace", "audit", missing.to_str().unwrap(), "--json"]);
    assert_eq!(code, 2, "{err}");
    let failure = one_json(&out);
    assert!(failure["error"]
        .as_str()
        .unwrap()
        .contains("workspace audit"));
    let (code, out, err) = run(&["workspace", "audit", missing.to_str().unwrap()]);
    assert_eq!(code, 2);
    assert_eq!(out, "");
    assert!(err.contains("workspace audit"), "{err}");
}

#[test]
fn workspace_audit_checks_repair_ledgers_without_writing() {
    let d = tempfile::tempdir().unwrap();
    let root = d.path().join("corpus");
    fs::create_dir_all(&root).unwrap();
    let good = put(&root, "good.jsonl", "{\"id\":1,\"q\":\"new\"}\n");
    let bad = put(&root, "bad.jsonl", "{\"id\":1,\"q\":\"HACKED\"}\n");
    let index = d.path().join("corpus.jsonl");
    let (code, out, err) = run(&[
        "workspace",
        "index",
        root.to_str().unwrap(),
        "--out",
        index.to_str().unwrap(),
    ]);
    assert_eq!(code, 0, "{out} {err}");
    let ledger = d.path().join("campaign.jsonl");
    let entry = |file: &str| {
        json!({
            "at": 7,
            "file": verilume::file::display_path(Path::new(file)),
            "line": 1,
            "key": {"id": 1},
            "changes": [{
                "field": "q",
                "before": "old",
                "after": "new",
                "added": false,
            }],
        })
        .to_string()
    };
    fs::write(&ledger, format!("{}\n{}\n", entry(&good), entry(&bad))).unwrap();
    let before = fs::read(&bad).unwrap();
    let index_s = index.to_str().unwrap();
    let ledger_s = ledger.to_str().unwrap();
    let (code, out, err) = run(&[
        "workspace",
        "audit",
        index_s,
        "--ledger",
        ledger_s,
        "--json",
    ]);
    assert_eq!(code, 1, "{out} {err}");
    let rec = one_json(&out);
    assert_eq!(
        rec["ledgers"],
        json!([verilume::file::display_path(&ledger)])
    );
    let rows = rec["rows"].as_array().unwrap();
    let row = |name: &str| {
        rows.iter()
            .find(|r| r["path"] == name)
            .unwrap_or_else(|| panic!("no row for {name}: {rec}"))
    };
    assert_eq!(row("good.jsonl")["status"], AuditStatus::Ok.word());
    assert_eq!(row("good.jsonl")["ledger"]["says_otherwise"], 0);
    assert_eq!(row("bad.jsonl")["status"], AuditStatus::Findings.word());
    assert_eq!(row("bad.jsonl")["findings"], 1);
    assert_eq!(row("bad.jsonl")["ledger"]["says_otherwise"], 1);
    assert_eq!(row("bad.jsonl")["ledger"]["drift"][0]["field"], "q");
    assert_eq!(row("bad.jsonl")["ledger"]["drift"][0]["says"], "\"HACKED\"");
    assert_eq!(row("bad.jsonl")["ledger"]["drift"][0]["meant"], "\"new\"");
    assert_eq!(fs::read(&bad).unwrap(), before);

    let (code, out, err) = run(&["workspace", "audit", index_s, "--ledger", ledger_s]);
    assert_eq!(code, 1, "{out} {err}");
    assert!(out.contains("checked against repair ledgers:"), "{out}");
    let report = d.path().join("audit.md");
    let (code, _, err) = run(&[
        "workspace",
        "audit",
        index_s,
        "--ledger",
        ledger_s,
        "--report",
        report.to_str().unwrap(),
    ]);
    assert_eq!(code, 1, "{err}");
    let md = fs::read_to_string(&report).unwrap();
    assert!(md.contains("checked against repair ledgers:"), "{md}");
    let rec = read_json(&d.path().join("audit.json"));
    assert!(rec["notices"]
        .to_string()
        .contains("checked against repair ledgers:"));
}

#[test]
fn workspace_audit_checks_json_schema_and_shape_without_writing() {
    let d = tempfile::tempdir().unwrap();
    let root = d.path().join("corpus");
    fs::create_dir_all(&root).unwrap();
    let reference_text = concat!(
        "{\"id\":1,\"answer\":\"a\",\"score\":1}\n",
        "{\"id\":2,\"answer\":\"b\",\"score\":2}\n"
    );
    let clean = put(&root, "clean.jsonl", reference_text);
    let drift = put(
        &root,
        "drift.jsonl",
        concat!(
            "{\"id\":1,\"answer\":\"a\",\"score\":1,\"extra\":\"x\"}\n",
            "{\"id\":2,\"answe\":\"b\",\"score\":\"high\"}\n"
        ),
    );
    let renamed = put(
        &root,
        "renamed.jsonl",
        concat!(
            "{\"id\":1,\"answe\":\"a\",\"score\":\"high\"}\n",
            "{\"id\":2,\"answe\":\"b\",\"score\":2}\n"
        ),
    );
    let reference = put(d.path(), "reference.json", reference_text);
    let index = d.path().join("corpus.jsonl");
    let (code, out, err) = run(&[
        "workspace",
        "index",
        root.to_str().unwrap(),
        "--out",
        index.to_str().unwrap(),
    ]);
    assert_eq!(code, 0, "{out} {err}");
    let index_s = index.to_str().unwrap();
    let reference_s = reference.as_str();
    let before: Vec<Vec<u8>> = [&clean, &drift, &renamed]
        .iter()
        .map(|p| fs::read(p).unwrap())
        .collect();

    let (code, out, err) = run(&["workspace", "audit", index_s, "--json"]);
    assert_eq!(code, 0, "{out} {err}");
    let plain = one_json(&out);
    assert_eq!(plain["schema"], json!(false));
    assert!(plain["shape"].is_null());

    let (code, out, err) = run(&["workspace", "audit", index_s, "--schema", "--json"]);
    assert_eq!(code, 1, "{out} {err}");
    let schema = one_json(&out);
    assert_eq!(schema["schema"], json!(true));
    assert!(schema["shape"].is_null());
    let rows = schema["rows"].as_array().unwrap();
    let row = |rows: &[Value], name: &str| {
        rows.iter()
            .find(|r| r["path"] == name)
            .unwrap_or_else(|| panic!("no row for {name}"))
            .clone()
    };
    assert_eq!(row(rows, "clean.jsonl")["status"], AuditStatus::Ok.word());
    let drifted = row(rows, "drift.jsonl");
    assert_eq!(drifted["status"], AuditStatus::Findings.word());
    assert_eq!(drifted["findings"], 5);
    assert_eq!(
        drifted["details"],
        json!([
            "schema: not in every record: answer (1 of 2)",
            "schema: not in every record: extra (1 of 2)",
            "schema: not in every record: answe (1 of 2)",
            "schema: more than one kind of value: score (string | number)",
            "schema: names that read as each other misspelled: answer, answe (1 edits)",
        ])
    );

    let (code, out, err) = run(&[
        "workspace",
        "audit",
        index_s,
        "--shape",
        reference_s,
        "--json",
    ]);
    assert_eq!(code, 1, "{out} {err}");
    let shaped = one_json(&out);
    assert_eq!(shaped["schema"], json!(false));
    assert_eq!(
        shaped["shape"],
        json!(verilume::file::display_path(Path::new(reference_s)))
    );
    let rows = shaped["rows"].as_array().unwrap();
    assert_eq!(row(rows, "clean.jsonl")["status"], AuditStatus::Ok.word());
    let moved = row(rows, "renamed.jsonl");
    assert_eq!(moved["status"], AuditStatus::Findings.word());
    assert_eq!(moved["findings"], 3);
    assert_eq!(
        moved["details"],
        json!([
            "shape: only in the reference: answer (2 of 2)",
            "shape: only in this file: answe (2 of 2)",
            "shape: kind changed: score: number -> string | number",
        ])
    );

    let report_md = d.path().join("audit.md");
    let (code, out, err) = run(&[
        "workspace",
        "audit",
        index_s,
        "--schema",
        "--shape",
        reference_s,
        "--report",
        report_md.to_str().unwrap(),
    ]);
    assert_eq!(code, 1, "{out} {err}");
    assert!(out.contains("JSON schema findings were counted"), "{out}");
    assert!(out.contains("checked against JSON shape:"), "{out}");
    let md = fs::read_to_string(&report_md).unwrap();
    assert!(md.contains("JSON schema findings were counted"), "{md}");
    assert!(md.contains("JSON shapes checked against:"), "{md}");
    let rec = read_json(&d.path().join("audit.json"));
    let notices = rec["notices"].to_string();
    assert!(
        notices.contains("JSON schema findings were counted"),
        "{notices}"
    );
    assert!(
        notices.contains("JSON shapes checked against:"),
        "{notices}"
    );

    let (code, _, err) = run(&[
        "workspace",
        "audit",
        index_s,
        "--shape",
        reference_s,
        "--report",
        reference_s,
    ]);
    assert_eq!(code, 2);
    assert!(err.contains("--report would write over"), "{err}");
    let missing_shape = d.path().join("missing-shape.jsonl");
    let (code, out, err) = run(&[
        "workspace",
        "audit",
        index_s,
        "--shape",
        missing_shape.to_str().unwrap(),
        "--json",
    ]);
    assert_eq!(code, 2, "{out} {err}");
    assert!(one_json(&out)["error"]
        .as_str()
        .unwrap()
        .contains("workspace audit"));

    let after: Vec<Vec<u8>> = [&clean, &drift, &renamed]
        .iter()
        .map(|p| fs::read(p).unwrap())
        .collect();
    assert_eq!(after, before);
}

#[test]
fn repair_and_ledger_commands_keep_their_json_fields_and_append_rounds() {
    let d = tempfile::tempdir().unwrap();
    let rec = put(
        d.path(),
        "records.jsonl",
        "{\"id\":1,\"answer\":\"A\",\"note\":\"old\"}\n{\"id\":2,\"answer\":\"C\"}\n",
    );
    let patch = put(d.path(), "patch.jsonl", PATCH);
    let report_md = d.path().join("repair.md");
    let ledger = d.path().join("ledger.jsonl");
    let (code, out, err) = run(&["repair", &rec, "--patches", &patch, "--dry-run", "--json"]);
    assert_eq!(code, 0, "{err}");
    let dry = one_json(&out);
    assert_eq!(
        (dry["repaired"].as_u64(), dry["already"].as_u64()),
        (Some(1), Some(1))
    );
    assert_eq!(dry["dry_run"], true);
    assert!(fs::read_to_string(&rec)
        .unwrap()
        .contains("\"answer\":\"A\""));

    let (code, out, err) = run(&[
        "repair",
        &rec,
        "--patches",
        &patch,
        "--in-place",
        "--ledger",
        ledger.to_str().unwrap(),
        "--report",
        report_md.to_str().unwrap(),
        "--json",
    ]);
    assert_eq!(code, 0, "{err}");
    let applied = one_json(&out);
    for key in [
        "file",
        "key",
        "patches",
        "revert",
        "replay",
        "other_files",
        "records",
        "repaired",
        "already",
        "untouched",
        "repeated",
        "missing",
        "ambiguous",
        "protect",
        "write_only",
        "refused",
        "protected",
        "dry_run",
        "verified",
        "added_fields",
        "removed_fields",
        "ledger",
        "changes",
    ] {
        assert!(applied.get(key).is_some(), "no {key} in {applied}");
    }
    assert_eq!(
        (
            applied["records"].as_u64(),
            applied["repaired"].as_u64(),
            applied["already"].as_u64(),
            applied["verified"].as_bool(),
        ),
        (Some(2), Some(1), Some(1), Some(true))
    );
    assert_eq!(
        applied["added_fields"],
        json!([{ "field": "explanation", "records": 1 }])
    );
    assert_eq!(applied["removed_fields"], json!([]));
    let changes = applied["changes"].as_array().unwrap();
    assert_eq!(changes.len(), 1);
    assert_eq!(changes[0]["line"], 1);
    assert_eq!(changes[0]["key"], json!({ "id": 1 }));
    let field = |name: &str| {
        changes[0]["fields"]
            .as_array()
            .unwrap()
            .iter()
            .find(|f| f["field"] == name)
            .unwrap_or_else(|| panic!("no field {name}: {}", changes[0]))
    };
    assert_eq!(field("answer")["before"], "A");
    assert_eq!(field("answer")["after"], "B");
    assert_eq!(field("answer")["added"], false);
    assert_eq!(field("explanation")["before"], Value::Null);
    assert_eq!(field("explanation")["after"], "because B");
    assert_eq!(field("explanation")["added"], true);
    assert_eq!(
        fs::read_to_string(&rec).unwrap(),
        concat!(
            "{\"id\":1,\"answer\":\"B\",\"note\":\"old\",",
            "\"explanation\":\"because B\"}\n",
            "{\"id\":2,\"answer\":\"C\"}\n"
        )
    );

    let report = read_json(&d.path().join("repair.json"));
    assert_eq!(report["kind"], report::KIND);
    assert_eq!(report["summary"]["ok"], 1);
    assert_eq!(report["rows"][0]["verified"], true);
    assert!(report["notices"].to_string().contains("run: repair"));
    assert!(fs::read_to_string(&report_md)
        .unwrap()
        .contains("# Verilume report"));

    // The ledger is append-only: a second round adds a line and leaves the first one standing.
    let first_line = fs::read_to_string(&ledger).unwrap();
    assert_eq!(first_line.lines().count(), 1);
    let entry: Value = one_json(&first_line);
    for key in ["at", "file", "line", "key", "changes"] {
        assert!(entry.get(key).is_some(), "no {key} in {entry}");
    }
    assert_eq!(entry["file"], rec);
    assert_eq!(entry["line"], 1);
    assert_eq!(entry["key"], json!({ "id": 1 }));
    let answer = entry["changes"]
        .as_array()
        .unwrap()
        .iter()
        .find(|c| c["field"] == "answer")
        .unwrap();
    assert_eq!(
        (
            answer["before"].as_str(),
            answer["after"].as_str(),
            answer["added"].as_bool(),
            answer["gone"].as_bool(),
        ),
        (Some("A"), Some("B"), Some(false), Some(false))
    );
    let added = entry["changes"]
        .as_array()
        .unwrap()
        .iter()
        .find(|c| c["field"] == "explanation")
        .unwrap();
    assert_eq!(
        (
            added["before"].is_null(),
            added["after"].as_str(),
            added["added"].as_bool(),
            added["gone"].as_bool(),
        ),
        (true, Some("because B"), Some(true), Some(false))
    );

    let second_patch = put(d.path(), "patch2.jsonl", "{\"id\":2,\"answer\":\"D\"}\n");
    let (code, _, err) = run(&[
        "repair",
        &rec,
        "--patches",
        &second_patch,
        "--in-place",
        "--ledger",
        ledger.to_str().unwrap(),
    ]);
    assert_eq!(code, 0, "{err}");
    let lines = fs::read_to_string(&ledger).unwrap();
    assert_eq!(lines.lines().count(), 2);
    assert!(
        lines.starts_with(&first_line),
        "the first round stays byte for byte"
    );
    let second: Value = one_json(lines.lines().nth(1).unwrap());
    assert_eq!(second["key"], json!({ "id": 2 }));
    assert_eq!(second["changes"][0]["before"], "C");
    assert_eq!(second["changes"][0]["after"], "D");

    let (code, out, err) = run(&["ledger", ledger.to_str().unwrap(), "--json"]);
    assert_eq!(code, 0, "{err}");
    let audited = one_json(&out);
    for key in [
        "ledger",
        "entries",
        "records",
        "changes",
        "key",
        "file",
        "there",
        "files",
        "first_at",
        "last_at",
        "from_file_date",
        "repeated",
        "fields",
        "refused",
        "refused_more",
    ] {
        assert!(audited.get(key).is_some(), "no {key} in {audited}");
    }
    assert_eq!(
        (
            audited["entries"].as_u64(),
            audited["records"].as_u64(),
            audited["changes"].as_u64(),
            audited["there"].as_bool(),
        ),
        (Some(2), Some(2), Some(3), Some(true))
    );
    assert_eq!(audited["key"], json!(["id"]));
    assert_eq!(audited["file"], rec);
    assert_eq!(audited["files"], json!([rec]));
    assert_eq!(audited["refused"], json!([]));

    // Disagreement is a refusal with one record per unsettled field and exit code 2.
    let conflict = put(d.path(), "conflict.jsonl", PATCH_CONFLICT);
    let (code, out, err) = run(&[
        "repair",
        &rec,
        "--patches",
        &conflict,
        "--dry-run",
        "--json",
    ]);
    assert_eq!(code, 2, "{err}");
    let records: Vec<Value> = out.lines().map(one_json).collect();
    let apart = &records[0]["disagree"];
    assert_eq!(apart["key"], json!({ "id": 1 }));
    assert_eq!(apart["field"], "answer");
    assert_eq!(apart["said"].as_array().unwrap().len(), 2);
    assert_eq!(apart["said"][0]["value"], "\"B\"");
    assert_eq!(apart["said"][1]["value"], "\"C\"");
    assert!(records.last().unwrap()["error"]
        .as_str()
        .unwrap()
        .contains("disagree about 1 field of 1 record"));

    // Merging the two fixture rounds from the CLI reports the fold and writes a ledger that reads
    // back like any other.
    let l1 = put(d.path(), "l1.jsonl", LEDGER);
    let l2 = put(d.path(), "l2.jsonl", LEDGER_ROUND2);
    let merged_path = d.path().join("merged.jsonl");
    let (code, out, err) = run(&[
        "ledger",
        &l1,
        &l2,
        "--merge",
        "-o",
        merged_path.to_str().unwrap(),
        "--json",
    ]);
    assert_eq!(code, 0, "{err}");
    let merged = one_json(&out);
    for key in [
        "merged", "records", "changes", "folded", "key", "file", "there", "files", "first_at",
        "last_at", "from",
    ] {
        assert!(merged.get(key).is_some(), "no {key} in {merged}");
    }
    assert_eq!(
        (
            merged["records"].as_u64(),
            merged["changes"].as_u64(),
            merged["folded"].as_u64(),
            merged["there"].as_bool(),
        ),
        (Some(2), Some(3), Some(1), Some(false))
    );
    assert_eq!(merged["from"], json!([l1, l2]));
    assert_eq!(
        (merged["first_at"].as_u64(), merged["last_at"].as_u64()),
        (Some(1700000000123), Some(1700000005000))
    );
}

#[test]
fn proposal_fixture_lists_under_its_id_with_a_relative_target_and_composite_key() {
    let d = tempfile::tempdir().unwrap();
    let dir = d.path().join(".verilume").join("proposals");
    fs::create_dir_all(&dir).unwrap();
    let meta: Value = serde_json::from_str(PROPOSAL).unwrap();
    let id = meta["id"].as_str().unwrap();
    let patch = meta["patch"].as_str().unwrap();
    fs::write(dir.join(format!("{id}.proposal.json")), PROPOSAL).unwrap();
    fs::write(
        dir.join(patch),
        include_str!("formats/patch-composite.jsonl"),
    )
    .unwrap();
    let listing = proposal::list(d.path()).unwrap();
    assert!(listing.problems.is_empty(), "{:?}", listing.problems);
    assert_eq!(listing.proposals.len(), 1);
    assert_eq!(listing.counts.pending, 1);
    assert_eq!(listing.counts.applied, 0);
    assert_eq!(listing.counts.dismissed, 0);
    assert_eq!(listing.counts.undone, 0);
    let p = &listing.proposals[0];
    assert_eq!(p.kind, "verilume.proposal");
    assert_eq!(p.version, 1);
    assert_eq!(p.state, proposal::State::Pending);
    assert!(p.applied.is_none());
    assert_eq!(p.id, "p-20261208T090000Z");
    assert_eq!(p.target, "data/records.jsonl");
    assert!(!Path::new(&p.target).is_absolute());
    assert_eq!(p.key, vec!["src".to_string(), "id".to_string()]);
    assert_eq!(
        p.reason,
        "Restore the corrected answer for the two records."
    );
    assert_eq!(p.created, "2026-12-08T09:00:00Z");
    assert_eq!(p.rows, 1);
    assert_eq!(
        p.target_path(d.path()),
        d.path().join("data").join("records.jsonl")
    );
    assert_eq!(p.patch_path(d.path()), dir.join(patch));
}

#[test]
fn proposal_application_and_listing_cli_follow_the_lifecycle_contract() {
    let d = tempfile::tempdir().unwrap();
    let dir = d.path().join(".verilume").join("proposals");
    fs::create_dir_all(&dir).unwrap();
    let meta: Value = serde_json::from_str(PROPOSAL).unwrap();
    let id = meta["id"].as_str().unwrap();
    let patch = meta["patch"].as_str().unwrap();
    fs::write(dir.join(format!("{id}.proposal.json")), PROPOSAL).unwrap();
    fs::write(dir.join(patch), PATCH_COMPOSITE).unwrap();
    let target = d.path().join("data").join("records.jsonl");
    fs::create_dir_all(target.parent().unwrap()).unwrap();
    fs::write(&target, PATCH_COMPOSITE).unwrap();
    fs::write(dir.join(format!("{id}.applied.json")), PROPOSAL_APPLICATION).unwrap();

    let root_text = d.path().display().to_string();
    let (code, out, err) = run(&["proposal", "list", &root_text, "--json"]);
    assert_eq!(code, 0, "{out}{err}");
    let listed = one_json(&out);
    assert_eq!(listed["problems"], json!([]));
    assert_eq!(
        listed["counts"],
        json!({"pending": 0, "applied": 1, "dismissed": 0, "undone": 0})
    );
    let entry = &listed["proposals"][0];
    for field in [
        "id", "target", "key", "reason", "created", "patch", "rows", "state", "applied",
    ] {
        assert!(entry.get(field).is_some(), "{field} missing in {entry}");
    }
    assert_eq!(entry["state"], "applied");
    assert_eq!(
        entry["applied"],
        json!({
            "at": "2026-12-08T09:05:00Z",
            "ledger": "ledgers/2026-12-08-repair.jsonl",
            "undone": false,
        })
    );
    assert!(
        !entry["applied"]["ledger"]
            .as_str()
            .unwrap()
            .starts_with('/'),
        "the ledger path must stay relative"
    );

    fs::write(&target, "{\"src\":\"alpha\",\"id\":7,\"note\":\"old\"}\n").unwrap();
    let (code, out, err) = run(&["proposal", "list", &root_text, "--json"]);
    assert_eq!(code, 0, "{out}{err}");
    let undone = one_json(&out);
    assert_eq!(undone["proposals"][0]["state"], "pending");
    assert_eq!(undone["proposals"][0]["applied"]["undone"], true);
    assert_eq!(
        undone["proposals"][0]["applied"]["ledger"],
        "ledgers/2026-12-08-repair.jsonl"
    );
    assert_eq!(
        undone["counts"],
        json!({"pending": 1, "applied": 0, "dismissed": 0, "undone": 1})
    );

    proposal::dismiss(d.path(), id).unwrap();
    fs::write(dir.join("bad.proposal.json"), b"{}").unwrap();
    let (code, out, err) = run(&["proposal", "list", &root_text, "--json"]);
    assert_eq!(code, 1, "{out}{err}");
    let mixed = one_json(&out);
    assert_eq!(mixed["proposals"][0]["state"], "dismissed");
    assert_eq!(mixed["problems"].as_array().unwrap().len(), 1);
    assert_eq!(
        mixed["counts"],
        json!({"pending": 0, "applied": 0, "dismissed": 1, "undone": 0})
    );
    let (code, said, problems) = run(&["proposal", "list", &root_text]);
    assert_eq!(code, 1, "{said}{problems}");
    assert!(said.contains("1 dismissed"), "{said}");
    assert!(problems.contains("bad.proposal.json"), "{problems}");

    let missing = d.path().join("missing").display().to_string();
    let (code, out, err) = run(&["proposal", "list", &missing, "--json"]);
    assert_eq!(code, 2, "{out}{err}");
    assert!(one_json(&out).get("error").is_some(), "{out}");
    let target_text = target.display().to_string();
    let (code, _, _) = run(&["proposal", "list", &target_text]);
    assert_eq!(code, 2, "a file is not a root folder");
}

#[test]
fn mcp_fixture_walks_discover_tools_help_and_the_hidden_refusal() {
    let d = tempfile::tempdir().unwrap();
    let absent = d.path().join("no-settings.txt");
    let mut server = mcp::Server::new(vec![d.path().to_path_buf()], Some(&absent), false);
    let replies: Vec<Value> = MCP_HANDSHAKE
        .lines()
        .map(|line| {
            server
                .message(line)
                .unwrap_or_else(|| panic!("no reply to {line}"))
        })
        .collect();
    assert_eq!(replies.len(), 4);
    assert!(replies.iter().all(|r| r["jsonrpc"] == "2.0"));

    let discover = &replies[0]["result"];
    assert_eq!(discover["resultType"], "complete");
    assert_eq!(discover["supportedVersions"][0], "2026-07-28");
    assert!(discover["supportedVersions"]
        .as_array()
        .unwrap()
        .contains(&json!("2025-11-25")));
    assert!(discover["capabilities"]["tools"].is_object());
    assert!(discover["instructions"]
        .as_str()
        .unwrap()
        .contains("verilume_help"));
    assert_eq!(
        discover["_meta"]["io.modelcontextprotocol/serverInfo"]["name"],
        "verilume"
    );

    let tools = replies[1]["result"]["tools"].as_array().unwrap();
    let names: Vec<&str> = tools.iter().map(|t| t["name"].as_str().unwrap()).collect();
    for offered in [
        "verilume_stats",
        "verilume_filter",
        "verilume_csv",
        "verilume_help",
    ] {
        assert!(names.contains(&offered), "missing {offered}: {names:?}");
    }
    for hidden in [
        "verilume_replace",
        "verilume_repair",
        "verilume_ledger",
        "verilume_ask",
        "verilume_mcp",
    ] {
        assert!(!names.contains(&hidden), "{hidden} must not be offered");
    }
    for tool in tools {
        let name = tool["name"].as_str().unwrap();
        assert!(name.starts_with("verilume_"), "{name}");
        assert_eq!(tool["inputSchema"]["type"], "object", "{tool}");
        assert!(tool["title"]
            .as_str()
            .is_some_and(|t| t.starts_with("Verilume")));
        assert!(!tool["description"].as_str().unwrap().is_empty());
    }
    let stats = tools
        .iter()
        .find(|t| t["name"] == "verilume_stats")
        .unwrap();
    assert_eq!(stats["inputSchema"]["properties"]["args"]["type"], "array");
    assert_eq!(
        stats["inputSchema"]["properties"]["args"]["items"]["type"],
        "string"
    );
    let help = tools.iter().find(|t| t["name"] == "verilume_help").unwrap();
    assert_eq!(
        help["inputSchema"]["properties"]["command"]["type"],
        "string"
    );

    let helped = &replies[2]["result"];
    assert_eq!(helped["isError"], false);
    assert_eq!(
        helped["structuredContent"],
        json!({ "command": "workspace" })
    );
    assert_eq!(helped["content"][0]["type"], "text");
    assert!(helped["content"][0]["text"]
        .as_str()
        .unwrap()
        .contains("workspace index"));
    assert_eq!(helped["resultType"], "complete");

    let held = &replies[3]["result"];
    assert_eq!(held["isError"], true);
    assert!(held.get("structuredContent").is_none());
    assert!(held["content"][0]["text"]
        .as_str()
        .unwrap()
        .contains("not offered here"));

    let plan = mcp::plan(&[d.path().to_path_buf()], false, &Privacy::default());
    let server_plan = &plan["mcpServers"]["verilume"];
    assert!(server_plan["command"]
        .as_str()
        .is_some_and(|c| !c.is_empty()));
    let argv: Vec<&str> = server_plan["args"]
        .as_array()
        .unwrap()
        .iter()
        .map(|a| a.as_str().unwrap())
        .collect();
    assert_eq!(argv[0], "mcp");
    assert!(argv.contains(&"--root"));
    assert!(argv.contains(&"--limit"));
    assert!(!argv.contains(&"--allow-write"));
    let described = &plan["verilume"];
    assert_eq!(described["write"], "refused");
    assert_eq!(described["redact"], "on");
    assert_eq!(described["limit"], 16 * 1024);
    let not_offered: Vec<&str> = described["notOffered"]
        .as_array()
        .unwrap()
        .iter()
        .map(|n| n.as_str().unwrap())
        .collect();
    for hidden in [
        "replace", "print", "rename", "repair", "ledger", "case", "split", "sqldump", "ask", "mcp",
    ] {
        assert!(not_offered.contains(&hidden), "notOffered lacks {hidden}");
    }
    let offered: Vec<String> = described["tools"]
        .as_array()
        .unwrap()
        .iter()
        .map(|t| {
            t.as_str()
                .unwrap()
                .strip_prefix("verilume_")
                .unwrap_or("")
                .to_string()
        })
        .collect();
    for command in headless::commands() {
        if *command == "help" {
            continue;
        }
        if not_offered.contains(command) {
            assert!(!offered.iter().any(|o| o == command), "{command} offered");
        } else {
            assert!(
                offered.iter().any(|o| o == command),
                "{command} not offered"
            );
        }
    }
}

#[test]
fn legacy_settings_fixture_is_still_read_and_headers_are_documented() {
    let path = root().join("tests/compat/settings/v0.4.0.txt");
    let text = fs::read_to_string(&path).unwrap();
    assert!(
        text.starts_with("# BigText settings\n"),
        "{}",
        &text[..40.min(text.len())]
    );
    let saved = settings_file::saved_searches(&path).unwrap();
    let names: Vec<&str> = saved.iter().map(|s| s.name.as_str()).collect();
    assert_eq!(
        names,
        vec!["Timeouts / refused", "Not healthcheck", "Ошибки входа"]
    );
    assert!(saved[1].invert);
    assert_eq!(saved[1].column, Some(2));
    assert_eq!(settings_file::STATE_HEADER, "# Verilume session state");
    assert_eq!(settings_file::SETTINGS_HEADER, "# Verilume settings");
    let session = fs::read_to_string(root().join("tests/compat/session/v0.4.0.txt")).unwrap();
    assert!(session.starts_with("# BigText session\n"));
    assert!(session.lines().any(|l| l.starts_with("tab=")));
    assert!(session.lines().any(|l| l.starts_with("active=")));
}

#[test]
fn finding_commands_print_documented_json_and_exit_codes() {
    let d = tempfile::tempdir().unwrap();
    let rec = put(
        d.path(),
        "rec.jsonl",
        concat!(
            "{\"id\":1,\"answer\":\"a\",\"explanation\":\"e\",\"score\":1,",
            "\"user\":{\"name\":\"n\"}}\n",
            "{\"id\":2,\"answer\":\"b\",\"explaintion\":\"f\",\"score\":\"high\",",
            "\"user\":{\"name\":\"m\"}}\n",
            "{\"id\":3,\"answer\":\"c\",\"explanation\":\"g\",\"score\":3}\n",
        ),
    );
    let (code, out, err) = run(&["schema", &rec, "--json"]);
    assert_eq!(code, 1, "{err}");
    assert_eq!(
        one_json(&out),
        json!({
            "file": rec, "records": 3, "fields": 7, "skipped": 0, "capped": false,
            "missing": [
                {"path": "explaintion", "records": 1},
                {"path": "explanation", "records": 2},
                {"path": "user", "records": 2},
            ],
            "mixed": [{"path": "score", "types": "string | number"}],
            "clashes": [{"a": "explanation", "b": "explaintion", "edits": 2}],
            "findings": 5,
            "limit_bytes": 0, "skipped_over_limit": 0, "skips": [],
        })
    );
    let clean = put(
        d.path(),
        "clean.jsonl",
        "{\"id\":1,\"a\":1}\n{\"id\":2,\"a\":2}\n",
    );
    let (code, out, _) = run(&["schema", &clean, "--json"]);
    assert_eq!(code, 0);
    let v = one_json(&out);
    assert_eq!(
        (v["findings"].clone(), v["missing"].clone()),
        (json!(0), json!([]))
    );
    let log = put(d.path(), "app.log", "2024-05-01 10:00:00 INFO start\n");
    assert_eq!(run(&["schema", &log, "--json"]).0, 2);
    let (code, out, err) = run(&["schema", &clean, &rec, "--json"]);
    assert_eq!(code, 1, "{err}");
    let recs: Vec<Value> = out.lines().map(one_json).collect();
    assert_eq!(recs.len(), 3, "{out}");
    assert_eq!(recs[0]["findings"], 0);
    assert_eq!(
        recs[2],
        json!({
            "status": "total", "files": 2, "clean": 1, "with_findings": 1,
            "skipped": 0, "failed": 0, "findings": 5,
            "limit_bytes": 0, "skipped_over_limit": 0, "skips": [],
        })
    );

    let before = put(
        d.path(),
        "before.jsonl",
        concat!(
            "{\"id\":1,\"answer\":\"a\",\"score\":1,\"tags\":[\"x\"],",
            "\"user\":{\"name\":\"n\",\"age\":3}}\n",
            "{\"id\":2,\"answer\":\"b\",\"score\":2,\"tags\":[],",
            "\"user\":{\"name\":\"m\"}}\n",
            "{\"id\":3,\"answer\":\"c\",\"score\":3,\"tags\":[\"y\"],",
            "\"user\":{\"name\":\"k\"}}\n",
        ),
    );
    let after = put(
        d.path(),
        "after.jsonl",
        concat!(
            "{\"id\":1,\"score\":\"1\",\"tags\":[\"x\"],",
            "\"user\":{\"name\":\"n\"}}\n",
            "{\"id\":2,\"score\":2,\"user\":{\"name\":\"m\"}}\n",
            "{\"id\":3,\"score\":3,\"tags\":[\"y\"],",
            "\"user\":{\"name\":\"k\"},\"explaintion\":\"z\"}\n",
        ),
    );
    let (code, out, err) = run(&["shapediff", &before, &after, "--json"]);
    assert_eq!(code, 1, "{err}");
    assert_eq!(
        one_json(&out),
        json!({
            "first": before, "second": after,
            "records": {"first": 3, "second": 3},
            "fields": {"first": 8, "second": 7},
            "dropped": [
                {"path": "answer", "seen": 3, "records": 3},
                {"path": "user.age", "seen": 1, "records": 3},
            ],
            "added": [{"path": "explaintion", "seen": 1, "records": 3}],
            "kinds": [{"path": "score", "from": "number", "to": "string | number"}],
            "optional": [{"path": "tags", "from": [3, 3], "to": [2, 3]}],
            "findings": 5,
            "limit_bytes": 0, "skipped_over_limit": 0, "skips": [],
        })
    );
    let (code, out, err) = run(&["shapediff", &before, &before, "--json"]);
    assert_eq!(code, 0, "{err}");
    assert_eq!(one_json(&out)["findings"], 0);
    let (code, out, err) = run(&["shapediff", "--against", &before, &after, &before, "--json"]);
    assert_eq!(code, 1, "{err}");
    let recs: Vec<Value> = out.lines().map(one_json).collect();
    assert_eq!(recs.len(), 3, "{out}");
    assert_eq!(
        recs[2],
        json!({
            "status": "total", "files": 2, "clean": 1, "with_findings": 1,
            "skipped": 0, "failed": 0, "findings": 5,
            "limit_bytes": 0, "skipped_over_limit": 0, "skips": [],
        })
    );

    let a = put(
        d.path(),
        "a.jsonl",
        concat!(
            "{\"id\":1,\"answer\":5,\"note\":\"x\"}\n",
            "{\"id\":2,\"answer\":7}\n",
            "{\"id\":3}\n",
        ),
    );
    let b = put(
        d.path(),
        "b.jsonl",
        concat!(
            "{\"id\":1,\"answer\":6,\"src\":\"exam\"}\n",
            "{\"id\":2,\"answer\":7}\n",
            "{\"id\":3}\n",
        ),
    );
    let (code, out, err) = run(&["keydiff", &a, &b, "--json"]);
    assert_eq!(code, 1, "{err}");
    let recs: Vec<Value> = out.lines().map(one_json).collect();
    assert_eq!(recs.len(), 2, "{out}");
    assert_eq!(
        recs[0],
        json!({
            "status": "changed",
            "key": {"id": 1},
            "changes": [
                {"field": "answer", "op": "changed", "from": 5, "to": 6},
                {"field": "note", "op": "dropped", "from": "x"},
                {"field": "src", "op": "added", "to": "exam"},
            ],
            "patch": "{\"id\":1,\"answer\":6,\"note\":null,\"src\":\"exam\"}",
        })
    );
    let total = &recs[1];
    assert_eq!(total["status"], "total");
    assert_eq!(
        (total["first"].clone(), total["second"].clone()),
        (json!(a), json!(b))
    );
    assert_eq!(total["keyed_on"], json!(["id"]));
    assert_eq!(total["records"], json!({"before": 3, "after": 3}));
    assert_eq!(total["same"], 2);
    assert_eq!(total["changed"], 1);
    assert_eq!(total["field_changes"], 3);
    assert_eq!(total["removed"], 0);
    assert_eq!(total["added"], 0);
    assert_eq!(total["keys_repeated"], json!({"before": 0, "after": 0}));
    assert_eq!(total["not_records"], json!({"before": 0, "after": 0}));
    assert_eq!(total["without_key"], json!({"before": 0, "after": 0}));
    assert_eq!(total["gained_nulls"], 0);
    assert_eq!(total["patched"], Value::Null);
    assert_eq!(total["patch_file"], Value::Null);
    assert_eq!(total["findings"], 1);
    let patch = d.path().join("fix.jsonl");
    let patch_s = patch.to_string_lossy().into_owned();
    let (code, out, err) = run(&["keydiff", &a, &b, "--patch", &patch_s, "--json"]);
    assert_eq!(code, 1, "{err}");
    let recs: Vec<Value> = out.lines().map(one_json).collect();
    let total = recs.last().unwrap();
    assert_eq!(
        (total["patched"].clone(), total["patch_file"].clone()),
        (json!(1), json!(patch_s))
    );
    assert_eq!(
        fs::read_to_string(&patch).unwrap(),
        "{\"id\":1,\"answer\":6,\"note\":null,\"src\":\"exam\"}\n"
    );
    let (code, out, err) = run(&["keydiff", "--against", &a, &b, "--json"]);
    assert_eq!(code, 1, "{err}");
    let recs: Vec<Value> = out.lines().map(one_json).collect();
    assert_eq!(recs.len(), 3, "{out}");
    assert_eq!(
        (recs[0]["first"].clone(), recs[0]["second"].clone()),
        (json!(a), json!(b))
    );
    assert_eq!(recs[0]["status"], "changed");
    assert_eq!(recs[1]["status"], "total");
    assert_eq!(recs[1]["second"], json!(b));
    assert_eq!(
        recs[2],
        json!({
            "status": "total", "files": 1, "clean": 0, "with_findings": 1,
            "skipped": 0, "failed": 0, "findings": 1,
            "limit_bytes": 0, "skipped_over_limit": 0, "skips": [],
        })
    );

    let dirty = put(d.path(), "dirty.jsonl", "{'x': 1,}\n{\"ok\": 2}\n");
    let (code, out, err) = run(&["jsonl-fix", &dirty, "--dry-run", "--json"]);
    assert_eq!(code, 0, "{err}");
    let fixes = json!({
        "trailing_comma": 1, "duplicate_comma": 0, "trailing_semicolon": 0,
        "semicolon_separator": 0,
        "leading_separator": 0,
        "missing_comma": 0,
        "missing_colon": 0, "missing_bracket": 0, "equals_separator": 0,
        "python_literal": 0, "js_literal": 0, "sql_literal": 0, "ruby_literal": 0,
        "ruby_symbol": 0,
        "non_finite": 0,
        "number_syntax": 0,
        "single_quote": 1, "smart_quote": 0, "full_width": 0,
        "full_width_number": 0, "unicode_space": 0,
        "unescaped_quote": 0, "comment": 0,
        "template_string": 0, "string_prefix": 0,
        "unwrapped": 0, "unquoted_key": 0, "unquoted_value": 0, "control_char": 0,
        "bad_escape": 0, "bom": 0,
    });
    assert_eq!(
        one_json(&out),
        json!({
            "file": dirty, "mode": "preview", "changed": true, "lines": 2,
            "valid": 1, "repaired": 1, "unrepaired": 0, "fixes": fixes,
            "problems": [], "capped": false,
            "confirmed": 0, "drifted": 0, "not_confirmed": [], "unconfirmed": 0,
            "limit_bytes": 0, "skipped_over_limit": 0, "skips": [],
        })
    );
    let copy = d.path().join("copy.jsonl");
    let copy_s = copy.to_string_lossy().into_owned();
    let (code, out, err) = run(&["jsonl-fix", &dirty, "-o", &copy_s, "--json"]);
    assert_eq!(code, 0, "{err}");
    let v = one_json(&out);
    assert_eq!(
        (v["mode"].clone(), v["changed"].clone()),
        (json!("copy"), json!(true))
    );
    assert_eq!(fs::read(&dirty).unwrap(), b"{'x': 1,}\n{\"ok\": 2}\n");
    assert_eq!(fs::read(&copy).unwrap(), b"{\"x\": 1}\n{\"ok\": 2}\n");
    let quotes = put(d.path(), "quotes.jsonl", "{\"q\": \"say \"hi\"\"}\n");
    let (code, out, err) = run(&["jsonl-fix", &quotes, "--dry-run", "--json"]);
    assert_eq!(code, 0, "{err}");
    assert_eq!(one_json(&out)["fixes"]["unescaped_quote"], 2, "{out}");
    let commas = put(d.path(), "commas.jsonl", "{\"a\": 1 \"b\": 2}\n[1 2]\n");
    let (code, out, err) = run(&["jsonl-fix", &commas, "--dry-run", "--json"]);
    assert_eq!(code, 0, "{err}");
    assert_eq!(one_json(&out)["fixes"]["missing_comma"], 2, "{out}");
    let colons = put(d.path(), "colons.jsonl", "{\"a\" 1}\n");
    let (code, out, err) = run(&["jsonl-fix", &colons, "--dry-run", "--json"]);
    assert_eq!(code, 0, "{err}");
    assert_eq!(one_json(&out)["fixes"]["missing_colon"], 1, "{out}");
    let equals = put(d.path(), "equals.jsonl", "{a=1, b=>2}\n");
    let (code, out, err) = run(&["jsonl-fix", &equals, "--dry-run", "--json"]);
    assert_eq!(code, 0, "{err}");
    assert_eq!(one_json(&out)["fixes"]["equals_separator"], 2, "{out}");
    let date = put(d.path(), "date.jsonl", "{\"d\": 2024-01-01}\n");
    let (code, out, err) = run(&["jsonl-fix", &date, "--dry-run", "--json"]);
    assert_eq!(code, 0, "{err}");
    assert_eq!(one_json(&out)["fixes"]["unquoted_value"], 1, "{out}");
    let multiword = put(
        d.path(),
        "multiword.jsonl",
        "{\"msg\": hello world, \"by\": John Doe}\n",
    );
    let (code, out, err) = run(&["jsonl-fix", &multiword, "--dry-run", "--json"]);
    assert_eq!(code, 0, "{err}");
    assert_eq!(one_json(&out)["fixes"]["unquoted_value"], 2, "{out}");
    let apostrophe = put(
        d.path(),
        "apostrophe.jsonl",
        "{\"name\": O'Brien}\n{\"msg\": don't stop}\n",
    );
    let (code, out, err) = run(&["jsonl-fix", &apostrophe, "--dry-run", "--json"]);
    assert_eq!(code, 0, "{err}");
    assert_eq!(one_json(&out)["fixes"]["unquoted_value"], 2, "{out}");
    let multiword_keys = put(
        d.path(),
        "multiword_keys.jsonl",
        "{first name: John Doe, last name: Doe}\n",
    );
    let (code, out, err) = run(&["jsonl-fix", &multiword_keys, "--dry-run", "--json"]);
    assert_eq!(code, 0, "{err}");
    let v = one_json(&out);
    assert_eq!(v["fixes"]["unquoted_key"], 2, "{out}");
    assert_eq!(v["fixes"]["unquoted_value"], 2, "{out}");
    let paths = put(
        d.path(),
        "paths.jsonl",
        concat!(
            "{\"path\": /var/log/app.log}\n{\"win\": C:\\logs\\app.log}\n",
            "{\"unc\": //server/share/file.txt}\n",
        ),
    );
    let (code, out, err) = run(&["jsonl-fix", &paths, "--dry-run", "--json"]);
    assert_eq!(code, 0, "{err}");
    assert_eq!(one_json(&out)["fixes"]["unquoted_value"], 3, "{out}");
    let percents = put(
        d.path(),
        "percents.jsonl",
        concat!(
            "{\"cpu\": 50%}\n{\"change\": -3.5%}\n{\"discount\": 50% off}\n",
            "{\"space\": 50 %, \"phrase\": 10% per year}\n",
            "{\"tab\": 50\t% off}\n",
        ),
    );
    let (code, out, err) = run(&["jsonl-fix", &percents, "--dry-run", "--json"]);
    assert_eq!(code, 0, "{err}");
    assert_eq!(one_json(&out)["fixes"]["unquoted_value"], 6, "{out}");
    let host_ports = put(
        d.path(),
        "host_ports.jsonl",
        "{\"host\": localhost:8080}\n{\"db\": db.internal:5432}\n",
    );
    let (code, out, err) = run(&["jsonl-fix", &host_ports, "--dry-run", "--json"]);
    assert_eq!(code, 0, "{err}");
    assert_eq!(one_json(&out)["fixes"]["unquoted_value"], 2, "{out}");
    let endpoints = put(
        d.path(),
        "endpoints.jsonl",
        "{\"get\": api.example.com/v1/users}\n{\"health\": localhost:8080/health}\n",
    );
    let (code, out, err) = run(&["jsonl-fix", &endpoints, "--dry-run", "--json"]);
    assert_eq!(code, 0, "{err}");
    assert_eq!(one_json(&out)["fixes"]["unquoted_value"], 2, "{out}");
    let units = put(
        d.path(),
        "units.jsonl",
        concat!(
            "{\"latency\": 12ms}\n{\"size\": 1.5MB}\n",
            "{\"duration\": 5 minutes}\n{\"ago\": 2 days ago}\n",
            "{\"temp\": 30 °C}\n{\"rate\": 50 Mbps}\n",
        ),
    );
    let (code, out, err) = run(&["jsonl-fix", &units, "--dry-run", "--json"]);
    assert_eq!(code, 0, "{err}");
    assert_eq!(one_json(&out)["fixes"]["unquoted_value"], 6, "{out}");
    let shell = put(
        d.path(),
        "shell.jsonl",
        concat!(
            "{\"cmd\": kill -9 1234}\n{\"cmd\": git status --short}\n",
            "{\"cmd\": curl -s https://example.com}\n",
            "{\"cmd\": git checkout -- file.txt}\n",
            "{\"cmd\": echo a; echo b}\n",
            "{\"cmd\": echo \"hi there\", \"ok\": true}\n",
            "{\"cmd\": FOO=bar npm test}\n",
            "{\"cmd\": echo $(date)}\n",
            "{\"cmd\": echo ${HOME}/bin}\n",
            "{\"cmd\": diff <(sort a) <(sort b)}\n",
            "{\"cmd\": echo `date`}\n",
            "{\"cmd\": echo `date +%Y`}\n",
            "{\"cmd\": (cd /tmp && ls)}\n",
            "{\"cmd\": (cd /tmp && ls) | head -5}\n",
            "{\"cmd\": (cd /tmp) && ls -la}\n",
            "{\"cmd\": echo '$HOME'}\n",
            "{\"cmd\": find . -name '*.log'}\n",
            "{\"cmd\": ls *.log}\n",
            "{\"cmd\": cat file?.txt}\n",
            "{\"cmd\": pwd && (cd /tmp && ls)}\n",
            "{\"cmd\": cd /tmp; (ls -la)}\n",
            "{\"cmd\": x=$(date)}\n",
            "{\"cmd\": FOO='a b'}\n",
            "{\"cmd\": if [ -f a ]; then echo yes; fi}\n",
            "{\"cmd\": ls [ab]*.log}\n",
            "{\"cmd\": echo a; [ -f b ] && echo yes}\n",
            "{\"cmd\": true && echo ok}\n",
            "{\"cmd\": echo a\\;b}\n",
            "{\"cmd\": echo a\\ b}\n",
            "{\"cmd\": case $x in a) echo a;; b) echo b;; esac}\n",
            "{\"cmd\": case $f in *.log) echo 'log';; esac}\n",
            "{\"cmd\": find . -name '*.log' -exec rm {} \\;}\n",
            "{\"cmd\": xargs -I {} rm -f {}}\n",
            "{\"cmd\": function foo { echo hi; }}\n",
            "{\"cmd\": { echo a; echo b; } | cat}\n",
            "{\"cmd\": array=(a b c); echo \"${array[@]}\"}\n",
            "{\"cmd\": arr+=(more)}\n",
            "{\"cmd\": echo {a,b,c}}\n",
            "{\"cmd\": echo {1..5}}\n",
            "{\"cmd\": [[ $x == a* ]]}\n",
            "{\"cmd\": [[ $path =~ ^/usr/(bin|sbin) ]]}\n",
            "{\"cmd\": foo () { echo hi; }}\n",
            "{\"cmd\": foo() ( echo hi )}\n",
            "{\"cmd\": IFS=, read -ra parts <<< \"$line\"}\n",
            "{\"cmd\": export IFS=,}\n",
            "{\"cmd\": echo a,b}\n",
            "{\"cmd\": IFS=\" \" read -ra a b <<< \"$line\"}\n",
            "{\"cmd\": FOO=\"a b\"; echo \"$FOO\"}\n",
            "{\"cmd\": git log --pretty=format:'%h %s' -5}\n",
            "{\"cmd\": cmd --opt:'a b'}\n",
            "{\"cmd\": ((i++))}\n",
            "{\"cmd\": ((count++)) && echo ok}\n",
            "{\"cmd\": ! grep -q foo file}\n",
            "{\"cmd\": ! [ -f a ]}\n",
            "{\"cmd\": ! pwd}\n",
            "{\"cmd\": ! true}\n",
            "{\"cmd\": echo hi > out.txt}\n",
            "{\"cmd\": cat < in.txt}\n",
            "{\"cmd\": cut -d, -f1 file}\n",
            "{\"cmd\": awk -F, '{print $1}' file}\n",
            "{\"cmd\": cut -d: -f1 file}\n",
            "{\"cmd\": for ((i=0; i<10; i++)); do echo $i; done}\n",
            "{\"cmd\": for ((;;)); do break; done}\n",
            "{\"cmd\": for (( ; ; )); do echo x; break; done}\n",
            "{\"cmd\": . env.sh}\n",
            "{\"cmd\": while :; do sleep 1; done}\n",
            "{\"cmd\": : > out.txt}\n",
            "{\"cmd\": cd \"$(dirname \"$0\")\"}\n",
            "{\"cmd\": cd \"$(dirname \"$0\")\" && pwd}\n",
            "{\"cmd\": echo \"$(date \"+%Y-%m-%d\")\"}\n",
            "{\"cmd\": awk -F',' '{print $1}' file}\n",
            "{\"cmd\": grep -F'foo bar' file}\n",
            "{\"cmd\": a&&b}\n",
            "{\"cmd\": foo||bar}\n",
            "{\"cmd\": echo a&&echo b}\n",
            "{\"cmd\": true||false}\n",
            "{\"cmd\": echo 'it'\\''s'}\n",
            "{\"cmd\": echo 'can'\\''t stop'}\n",
            "{\"cmd\": for i in {1..5}; do echo $i; done}\n",
            "{\"cmd\": echo ${HOME}; echo x}\n",
            "{\"cmd\": echo foo\"bar\"}\n",
            "{\"cmd\": echo foo'bar'}\n",
            "{\"cmd\": echo $'it\\'s'}\n",
            "{\"cmd\": echo $'can\\'t stop'}\n",
            "{\"cmd\": grep -F $'it\\'s' file}\n",
            "{\"cmd\": printf '%s\\n' $'a\\tb'}\n",
            "{\"cmd\": echo $'it\\'s'; echo x}\n",
            "{\"cmd\": echo $(printf $'it\\'s')}\n",
            "{\"cmd\": echo \"$(printf $'it\\'s')\"}\n",
            "{\"cmd\": echo ${A:-$'it\\'s'}}\n",
            "{\"cmd\": echo {a,$'b\\'c'}}\n",
            "{\"cmd\": diff <(printf $'a\\tb') <(echo x)}\n",
            "{\"cmd\": git log --pretty=format:$'%h %s' -1}\n",
            "{\"cmd\": cmd --opt:$'a b'}\n",
            "{\"cmd\": echo foo:$'it\\'s'}\n",
            "{\"cmd\": cmd --opt: 'a b'}\n",
            "{\"cmd\": git log --pretty=format: '%h %s' -1}\n",
            "{\"cmd\": cmd --opt: $'a b'}\n",
            "{\"cmd\": echo --sep: 'x y'}\n",
            "{\"cmd\": awk -F: -v OFS=, '{print $1}' file}\n",
            "{\"cmd\": awk -F, -v OFS=: '{print $1}' file}\n",
            "{\"cmd\": awk -F: -v x=1 '{print $1}' file}\n",
            "{\"cmd\": cut -d: -f1 -f2 'a b'}\n",
            "{\"cmd\": ping -c 1 ::1}\n",
            "{\"cmd\": ping6 ::1}\n",
            "{\"cmd\": ping ::1}\n",
            "{\"cmd\": ssh ::1}\n",
            "{\"cmd\": nc -z ::1 22}\n",
            "{\"cmd\": echo 2001:db8::1}\n",
            "{\"cmd\": echo fe80::1}\n",
            "{\"cmd\": echo foo:bar}\n",
            "{\"cmd\": echo localhost:8080}\n",
            "{\"cmd\": echo status:ok}\n",
            "{\"cmd\": echo key: value}\n",
            "{\"cmd\": echo note: check logs}\n",
            "{\"cmd\": echo 12:34}\n",
            "{\"cmd\": echo user:pass}\n",
            "{\"cmd\": echo node:20}\n",
            "{\"cmd\": printf foo:bar}\n",
            "{\"cmd\": make target:dep}\n",
            "{\"cmd\": docker pull nginx:latest}\n",
            "{\"cmd\": git show HEAD:file.txt}\n",
            "{\"cmd\": docker tag app:latest myimage:v1}\n",
            "{\"cmd\": echo //server/share}\n",
            "{\"cmd\": cp //server/share/file /tmp/}\n",
            "{\"cmd\": //server/share}\n",
            "{\"cmd\": git log --}\n",
            "{\"cmd\": ls -- \"file\"}\n",
            "{\"cmd\": tar -- directory}\n",
            "{\"cmd\": ls --, \"ok\": true}\n",
        ),
    );
    let (code, out, err) = run(&["jsonl-fix", &shell, "--dry-run", "--json"]);
    assert_eq!(code, 0, "{err}");
    assert_eq!(one_json(&out)["fixes"]["unquoted_value"], 130, "{out}");
    let phrases = put(
        d.path(),
        "numeric_phrases.jsonl",
        concat!(
            "{\"msg\": 10 out of 10}\n",
            "{\"msg\": 2 slices of bread}\n",
            "{\"msg\": 3 retries remaining}\n",
            "{\"msg\": 1 in 10}\n",
            "{\"msg\": 3 times faster, \"ok\": true}\n",
            "{\"msg\": 10 out of 10 b: 2}\n",
        ),
    );
    let (code, out, err) = run(&["jsonl-fix", &phrases, "--dry-run", "--json"]);
    assert_eq!(code, 0, "{err}");
    let v = one_json(&out);
    assert_eq!(v["fixes"]["unquoted_value"], 6, "{out}");
    assert_eq!(v["fixes"]["missing_comma"], 1, "{out}");
    let measurements = put(
        d.path(),
        "measurements.jsonl",
        "{\"temp\": 30°C}\n{\"mass\": 10kg}\n{\"speed\": 60mph}\n{\"res\": 1920x1080}\n\
         {\"rate\": 60 km/h}\n{\"flow\": 5 m/s}\n{\"net\": 10 MB/s}\n",
    );
    let (code, out, err) = run(&["jsonl-fix", &measurements, "--dry-run", "--json"]);
    assert_eq!(code, 0, "{err}");
    assert_eq!(one_json(&out)["fixes"]["unquoted_value"], 7, "{out}");
    let currencies = put(
        d.path(),
        "currencies.jsonl",
        "{\"euro\": €20}\n{\"group\": $1,299.99}\n{\"code\": 100USD}\n",
    );
    let (code, out, err) = run(&["jsonl-fix", &currencies, "--dry-run", "--json"]);
    assert_eq!(code, 0, "{err}");
    assert_eq!(one_json(&out)["fixes"]["unquoted_value"], 3, "{out}");
    let phones = put(
        d.path(),
        "phones.jsonl",
        "{\"us\": +1-555-123-4567}\n{\"paren\": (555) 123-4567}\n{\"dash\": 555-123-4567}\n",
    );
    let (code, out, err) = run(&["jsonl-fix", &phones, "--dry-run", "--json"]);
    assert_eq!(code, 0, "{err}");
    assert_eq!(one_json(&out)["fixes"]["unquoted_value"], 3, "{out}");
    let statuses = put(
        d.path(),
        "statuses.jsonl",
        "{\"status\": 200 OK}\n{\"code\": 404 Not Found}\n",
    );
    let (code, out, err) = run(&["jsonl-fix", &statuses, "--dry-run", "--json"]);
    assert_eq!(code, 0, "{err}");
    assert_eq!(one_json(&out)["fixes"]["unquoted_value"], 2, "{out}");
    let ipv6 = put(
        d.path(),
        "ipv6.jsonl",
        "{\"addr\": [::1]:8080}\n{\"loop\": [::1]}\n",
    );
    let (code, out, err) = run(&["jsonl-fix", &ipv6, "--dry-run", "--json"]);
    assert_eq!(code, 0, "{err}");
    assert_eq!(one_json(&out)["fixes"]["unquoted_value"], 2, "{out}");
    let punctuation = put(
        d.path(),
        "punctuation.jsonl",
        "{\"msg\": done!}\n{\"q\": retry?}\n",
    );
    let (code, out, err) = run(&["jsonl-fix", &punctuation, "--dry-run", "--json"]);
    assert_eq!(code, 0, "{err}");
    assert_eq!(one_json(&out)["fixes"]["unquoted_value"], 2, "{out}");
    let queries = put(
        d.path(),
        "queries.jsonl",
        "{\"query\": a=b&c=d}\n{\"param\": page=2}\n",
    );
    let (code, out, err) = run(&["jsonl-fix", &queries, "--dry-run", "--json"]);
    assert_eq!(code, 0, "{err}");
    assert_eq!(one_json(&out)["fixes"]["unquoted_value"], 2, "{out}");
    let colons = put(
        d.path(),
        "colons.jsonl",
        "{\"msg\": ERROR: failed}\n{\"text\": note: check logs}\n",
    );
    let (code, out, err) = run(&["jsonl-fix", &colons, "--dry-run", "--json"]);
    assert_eq!(code, 0, "{err}");
    assert_eq!(one_json(&out)["fixes"]["unquoted_value"], 2, "{out}");
    let markers = put(
        d.path(),
        "markers.jsonl",
        "{\"lang\": C#}\n{\"path\": foo//bar}\n{\"note\": 1}#keep\n",
    );
    let (code, out, err) = run(&["jsonl-fix", &markers, "--dry-run", "--json"]);
    assert_eq!(code, 0, "{err}");
    assert_eq!(one_json(&out)["fixes"]["unquoted_value"], 2, "{out}");
    assert_eq!(one_json(&out)["fixes"]["comment"], 1, "{out}");
    let slashes = put(
        d.path(),
        "slashes.jsonl",
        "{\"ratio\": 1/2}\n{\"type\": text/plain}\n{\"ua\": Mozilla/5.0}\n",
    );
    let (code, out, err) = run(&["jsonl-fix", &slashes, "--dry-run", "--json"]);
    assert_eq!(code, 0, "{err}");
    assert_eq!(one_json(&out)["fixes"]["unquoted_value"], 3, "{out}");
    let agents = put(
        d.path(),
        "agents.jsonl",
        "{\"ua\": Mozilla/5.0 (X11; Linux x86_64) Firefox/120.0}\n",
    );
    let (code, out, err) = run(&["jsonl-fix", &agents, "--dry-run", "--json"]);
    assert_eq!(code, 0, "{err}");
    assert_eq!(one_json(&out)["fixes"]["unquoted_value"], 1, "{out}");
    let hashes = put(
        d.path(),
        "hashes.jsonl",
        "{\"tag\": #urgent}\n{\"todo\": [#todo]}\n{\"note\": 1} # keep comment\n",
    );
    let (code, out, err) = run(&["jsonl-fix", &hashes, "--dry-run", "--json"]);
    assert_eq!(code, 0, "{err}");
    assert_eq!(one_json(&out)["fixes"]["unquoted_value"], 2, "{out}");
    assert_eq!(one_json(&out)["fixes"]["comment"], 1, "{out}");
    let datetime = put(
        d.path(),
        "datetime.jsonl",
        concat!(
            "{\"d\": 2024-01-01 12:30}\n",
            "{\"d\": 01/02/2024}\n",
            "{\"time\": 12:30 PM}\n",
            "{\"time\": 9:00 a.m., \"ok\": true}\n",
            "{\"date\": 01/02/2024 3:45 PM}\n",
            "{\"d\": 01/02/2024 12:30}\n",
            "{\"t\": 12:30 UTC}\n",
            "{\"d\": 2 Jan 2024}\n",
            "{\"d\": Jan 2, 2024}\n",
            "{\"d\": 2 Jan 2024 12:30}\n",
            "{\"d\": 02.01.2024}\n",
            "{\"d\": 2024.01.02 12:30}\n",
        ),
    );
    let (code, out, err) = run(&["jsonl-fix", &datetime, "--dry-run", "--json"]);
    assert_eq!(code, 0, "{err}");
    assert_eq!(one_json(&out)["fixes"]["unquoted_value"], 12, "{out}");
    let addresses = put(
        d.path(),
        "addresses.jsonl",
        "{\"ip\": 192.168.1.1}\n{\"mac\": aa:bb:cc:dd:ee:ff}\n{\"v6\": fe80::1}\n",
    );
    let (code, out, err) = run(&["jsonl-fix", &addresses, "--dry-run", "--json"]);
    assert_eq!(code, 0, "{err}");
    assert_eq!(one_json(&out)["fixes"]["unquoted_value"], 3, "{out}");
    let urls = put(
        d.path(),
        "urls.jsonl",
        "{\"url\": https://example.com/a?b=1#f}\n{\"cdn\": //cdn.example.com/app.js}\n",
    );
    let (code, out, err) = run(&["jsonl-fix", &urls, "--dry-run", "--json"]);
    assert_eq!(code, 0, "{err}");
    assert_eq!(one_json(&out)["fixes"]["unquoted_value"], 2, "{out}");
    let ruby = put(d.path(), "ruby.jsonl", "{\"a\": nil}\n");
    let (code, out, err) = run(&["jsonl-fix", &ruby, "--dry-run", "--json"]);
    assert_eq!(code, 0, "{err}");
    let v = one_json(&out);
    assert_eq!(v["fixes"]["ruby_literal"], 1, "{out}");
    assert_eq!(v["fixes"]["unquoted_value"], 0, "{out}");
    let symbols = put(
        d.path(),
        "symbols.jsonl",
        "{\"a\": :ok}\n{\"b\": :\"in progress\"}\n",
    );
    let (code, out, err) = run(&["jsonl-fix", &symbols, "--dry-run", "--json"]);
    assert_eq!(code, 0, "{err}");
    let v = one_json(&out);
    assert_eq!(v["fixes"]["ruby_symbol"], 2, "{out}");
    assert_eq!(v["fixes"]["unquoted_value"], 0, "{out}");
    let bare_keys = put(d.path(), "bare_keys.jsonl", "{a 1, b 2}\n");
    let (code, out, err) = run(&["jsonl-fix", &bare_keys, "--dry-run", "--json"]);
    assert_eq!(code, 0, "{err}");
    assert_eq!(one_json(&out)["fixes"]["unquoted_key"], 2, "{out}");
    assert_eq!(one_json(&out)["fixes"]["missing_colon"], 2, "{out}");
    let semis = put(d.path(), "semis.jsonl", "{\"a\": 1};\n");
    let (code, out, err) = run(&["jsonl-fix", &semis, "--dry-run", "--json"]);
    assert_eq!(code, 0, "{err}");
    assert_eq!(one_json(&out)["fixes"]["trailing_semicolon"], 1, "{out}");
    let container_semis = put(
        d.path(),
        "container_semis.jsonl",
        "{\"a\": 1; \"b\": 2}\n[1; 2]\n",
    );
    let (code, out, err) = run(&["jsonl-fix", &container_semis, "--dry-run", "--json"]);
    assert_eq!(code, 0, "{err}");
    assert_eq!(one_json(&out)["fixes"]["semicolon_separator"], 2, "{out}");
    let missing_brackets = put(d.path(), "missing_brackets.jsonl", "{\"a\": [1, 2\n[3, 4\n");
    let (code, out, err) = run(&["jsonl-fix", &missing_brackets, "--dry-run", "--json"]);
    assert_eq!(code, 0, "{err}");
    assert_eq!(one_json(&out)["fixes"]["missing_bracket"], 3, "{out}");
    let leading_seps = put(d.path(), "leading_seps.jsonl", "{, \"a\": 1}\n[; 2]\n");
    let (code, out, err) = run(&["jsonl-fix", &leading_seps, "--dry-run", "--json"]);
    assert_eq!(code, 0, "{err}");
    assert_eq!(one_json(&out)["fixes"]["leading_separator"], 2, "{out}");
    let tcomma = put(d.path(), "trailingcomma.jsonl", "{\"a\": 1},\n");
    let (code, out, err) = run(&["jsonl-fix", &tcomma, "--dry-run", "--json"]);
    assert_eq!(code, 0, "{err}");
    assert_eq!(one_json(&out)["fixes"]["trailing_comma"], 1, "{out}");
    let numbers = put(d.path(), "numbers.jsonl", "{\"a\": +1}\n");
    let (code, out, err) = run(&["jsonl-fix", &numbers, "--dry-run", "--json"]);
    assert_eq!(code, 0, "{err}");
    assert_eq!(one_json(&out)["fixes"]["number_syntax"], 1, "{out}");
    let spaced_numbers = put(
        d.path(),
        "spaced_numbers.jsonl",
        "{\"a\": - 1, \"b\": + .5}\n{\"a\": - Infinity}\n",
    );
    let (code, out, err) = run(&["jsonl-fix", &spaced_numbers, "--dry-run", "--json"]);
    assert_eq!(code, 0, "{err}");
    let v = one_json(&out);
    assert_eq!(v["fixes"]["number_syntax"], 2, "{out}");
    assert_eq!(v["fixes"]["non_finite"], 1, "{out}");
    let leading = put(d.path(), "leadingzero.jsonl", "{\"id\": 007}\n");
    let (code, out, err) = run(&["jsonl-fix", &leading, "--dry-run", "--json"]);
    assert_eq!(code, 0, "{err}");
    assert_eq!(one_json(&out)["fixes"]["number_syntax"], 1, "{out}");
    let radix = put(d.path(), "radix.jsonl", "{\"a\": 0x1F}\n");
    let (code, out, err) = run(&["jsonl-fix", &radix, "--dry-run", "--json"]);
    assert_eq!(code, 0, "{err}");
    assert_eq!(one_json(&out)["fixes"]["number_syntax"], 1, "{out}");
    let separators = put(d.path(), "separators.jsonl", "{\"a\": 1_000}\n");
    let (code, out, err) = run(&["jsonl-fix", &separators, "--dry-run", "--json"]);
    assert_eq!(code, 0, "{err}");
    assert_eq!(one_json(&out)["fixes"]["number_syntax"], 1, "{out}");
    let signed_nan = put(d.path(), "signed_nan.jsonl", "{\"a\": +NaN}\n");
    let (code, out, err) = run(&["jsonl-fix", &signed_nan, "--dry-run", "--json"]);
    assert_eq!(code, 0, "{err}");
    assert_eq!(one_json(&out)["fixes"]["non_finite"], 1, "{out}");
    let tuples = put(d.path(), "tuples.jsonl", "{\"a\": (1, 2)}\n");
    let (code, out, err) = run(&["jsonl-fix", &tuples, "--dry-run", "--json"]);
    assert_eq!(code, 0, "{err}");
    assert_eq!(one_json(&out)["fixes"]["python_literal"], 1, "{out}");
    let hashes = put(d.path(), "hashes.jsonl", "{\"a\": 1} # note\n");
    let (code, out, err) = run(&["jsonl-fix", &hashes, "--dry-run", "--json"]);
    assert_eq!(code, 0, "{err}");
    assert_eq!(one_json(&out)["fixes"]["comment"], 1, "{out}");
    let emails = put(d.path(), "emails.jsonl", "{email: alice@example.com}\n");
    let (code, out, err) = run(&["jsonl-fix", &emails, "--dry-run", "--json"]);
    assert_eq!(code, 0, "{err}");
    assert_eq!(one_json(&out)["fixes"]["unquoted_value"], 1, "{out}");
    let template = put(d.path(), "template.jsonl", "{\"s\": `hi`}\n");
    let (code, out, err) = run(&["jsonl-fix", &template, "--dry-run", "--json"]);
    assert_eq!(code, 0, "{err}");
    assert_eq!(one_json(&out)["fixes"]["template_string"], 1, "{out}");
    let prefixes = put(d.path(), "prefixes.jsonl", "{\"s\": b\"hi\"}\n");
    let (code, out, err) = run(&["jsonl-fix", &prefixes, "--dry-run", "--json"]);
    assert_eq!(code, 0, "{err}");
    assert_eq!(one_json(&out)["fixes"]["string_prefix"], 1, "{out}");
    let apos = put(d.path(), "apostrophe.jsonl", "{'text': 'it's fine'}\n");
    let (code, out, err) = run(&["jsonl-fix", &apos, "--dry-run", "--json"]);
    assert_eq!(code, 0, "{err}");
    assert_eq!(one_json(&out)["fixes"]["unescaped_quote"], 1, "{out}");
    let uni = put(
        d.path(),
        "unicode-escapes.jsonl",
        "{\"a\": \"\\U0001F600\"}\n{\"b\": \"\\u{41}\"}\n",
    );
    let (code, out, err) = run(&["jsonl-fix", &uni, "--dry-run", "--json"]);
    assert_eq!(code, 0, "{err}");
    assert_eq!(one_json(&out)["fixes"]["bad_escape"], 2, "{out}");
    let bare = put(d.path(), "bare.jsonl", "{\"model\": gpt-4o}\n");
    let (code, out, err) = run(&["jsonl-fix", &bare, "--dry-run", "--json"]);
    assert_eq!(code, 0, "{err}");
    assert_eq!(one_json(&out)["fixes"]["unquoted_value"], 1, "{out}");
    let smart = put(d.path(), "smart.jsonl", "{“a”: “b”}\n");
    let (code, out, err) = run(&["jsonl-fix", &smart, "--dry-run", "--json"]);
    assert_eq!(code, 0, "{err}");
    let v = one_json(&out);
    assert_eq!(v["fixes"]["smart_quote"], 2, "{out}");
    assert_eq!(fs::read(&smart).unwrap(), "{“a”: “b”}\n".as_bytes());
    let full = put(
        d.path(),
        "fullwidth.jsonl",
        "｛\"a\"： 1， \"b\"： ［2， 3］｝\n",
    );
    let (code, out, err) = run(&["jsonl-fix", &full, "--dry-run", "--json"]);
    assert_eq!(code, 0, "{err}");
    assert_eq!(one_json(&out)["fixes"]["full_width"], 8, "{out}");
    let fwq = put(d.path(), "fullwidthquotes.jsonl", "{＂a＂: ＇b＇}\n");
    let (code, out, err) = run(&["jsonl-fix", &fwq, "--dry-run", "--json"]);
    assert_eq!(code, 0, "{err}");
    assert_eq!(one_json(&out)["fixes"]["full_width"], 2, "{out}");
    let fwnum = put(d.path(), "fullwidthnum.jsonl", "{\"n\": １２．５}\n");
    let (code, out, err) = run(&["jsonl-fix", &fwnum, "--dry-run", "--json"]);
    assert_eq!(code, 0, "{err}");
    assert_eq!(one_json(&out)["fixes"]["full_width_number"], 4, "{out}");
    let fweq = put(d.path(), "fullwidtheq.jsonl", "{\"a\" ＝ 1}\n");
    let (code, out, err) = run(&["jsonl-fix", &fweq, "--dry-run", "--json"]);
    assert_eq!(code, 0, "{err}");
    let v = one_json(&out);
    assert_eq!(v["fixes"]["full_width"], 1, "{out}");
    assert_eq!(v["fixes"]["equals_separator"], 1, "{out}");
    let fwsign = put(d.path(), "fullwidthsign.jsonl", "{\"n\": ＋inf}\n");
    let (code, out, err) = run(&["jsonl-fix", &fwsign, "--dry-run", "--json"]);
    assert_eq!(code, 0, "{err}");
    let v = one_json(&out);
    assert_eq!(v["fixes"]["non_finite"], 1, "{out}");
    assert_eq!(v["fixes"]["full_width_number"], 1, "{out}");
    let sqlcmt = put(
        d.path(),
        "sqlcomments.jsonl",
        "{\"a\": 1} -- note\n＃ top\n",
    );
    let (code, out, err) = run(&["jsonl-fix", &sqlcmt, "--dry-run", "--json"]);
    assert_eq!(code, 0, "{err}");
    let v = one_json(&out);
    assert_eq!(v["fixes"]["comment"], 2, "{out}");
    assert_eq!(v["fixes"]["full_width"], 1, "{out}");
    let numsfx = put(
        d.path(),
        "numsuffix.jsonl",
        "{\"a\": 1.5f, \"b\": 0xFFL, \"c\": 2u32, \"d\": 10UL}\n",
    );
    let (code, out, err) = run(&["jsonl-fix", &numsfx, "--dry-run", "--json"]);
    assert_eq!(code, 0, "{err}");
    assert_eq!(one_json(&out)["fixes"]["number_syntax"], 4, "{out}");
    let bomws = put(d.path(), "bomws.jsonl", "  \u{feff}{\"a\": 1}\n");
    let (code, out, err) = run(&["jsonl-fix", &bomws, "--dry-run", "--json"]);
    assert_eq!(code, 0, "{err}");
    assert_eq!(one_json(&out)["fixes"]["bom"], 1, "{out}");
    let dup = put(d.path(), "dup.jsonl", "{\"a\": 1,, \"b\": 2}\n");
    let (code, out, err) = run(&["jsonl-fix", &dup, "--dry-run", "--json"]);
    assert_eq!(code, 0, "{err}");
    assert_eq!(one_json(&out)["fixes"]["duplicate_comma"], 1, "{out}");
    let semi = put(d.path(), "semi.jsonl", "{\"a\": 1};;\n");
    let (code, out, err) = run(&["jsonl-fix", &semi, "--dry-run", "--json"]);
    assert_eq!(code, 0, "{err}");
    assert_eq!(one_json(&out)["fixes"]["trailing_semicolon"], 2, "{out}");
    let sql = put(d.path(), "sql.jsonl", "{\"a\": TRUE, \"b\": NULL}\n");
    let (code, out, err) = run(&["jsonl-fix", &sql, "--dry-run", "--json"]);
    assert_eq!(code, 0, "{err}");
    assert_eq!(one_json(&out)["fixes"]["sql_literal"], 2, "{out}");
    let unicode = put(d.path(), "unicode.jsonl", "{姓名: 张三}\n");
    let (code, out, err) = run(&["jsonl-fix", &unicode, "--dry-run", "--json"]);
    assert_eq!(code, 0, "{err}");
    let v = one_json(&out);
    assert_eq!(v["fixes"]["unquoted_key"], 1, "{out}");
    assert_eq!(v["fixes"]["unquoted_value"], 1, "{out}");
    let wspace = put(
        d.path(),
        "wspace.jsonl",
        "{\u{3000}\"a\":\u{00a0}1, \u{2009}\"b\":\u{202f}2}\n",
    );
    let (code, out, err) = run(&["jsonl-fix", &wspace, "--dry-run", "--json"]);
    assert_eq!(code, 0, "{err}");
    assert_eq!(one_json(&out)["fixes"]["unicode_space"], 4, "{out}");
    let wrapped = put(d.path(), "wrapped.jsonl", "\"{\\\"a\\\":1}\"\n");
    let (code, out, err) = run(&["jsonl-fix", &wrapped, "--unwrap", "--dry-run", "--json"]);
    assert_eq!(code, 0, "{err}");
    let v = one_json(&out);
    assert_eq!(v["fixes"]["unwrapped"], 1, "{out}");
    let inplace = put(d.path(), "inplace.jsonl", "{'y': 3,}\n");
    let (code, out, err) = run(&["jsonl-fix", &inplace, "--in-place", "--json"]);
    assert_eq!(code, 0, "{err}");
    let v = one_json(&out);
    assert_eq!(
        (v["mode"].clone(), v["changed"].clone()),
        (json!("in-place"), json!(true))
    );
    assert_eq!(fs::read(&inplace).unwrap(), b"{\"y\": 3}\n");
    let clean_fix = put(d.path(), "cleanfix.jsonl", "{\"ok\": 2}\n");
    let (code, out, err) = run(&["jsonl-fix", &dirty, &clean_fix, "--dry-run", "--json"]);
    assert_eq!(code, 0, "{err}");
    let recs: Vec<Value> = out.lines().map(one_json).collect();
    assert_eq!(recs.len(), 3, "{out}");
    assert_eq!(recs[0]["mode"], "preview");
    assert_eq!(recs[1]["changed"], false);
    assert_eq!(
        recs[2],
        json!({
            "status": "total", "files": 2, "changed": 1, "unchanged": 1,
            "skipped": 0, "failed": 0, "lines": 3, "valid": 2, "repaired": 1,
            "unrepaired": 0, "fixes": fixes,
            "confirmed": 0, "drifted": 0, "not_confirmed": [], "unconfirmed": 0,
            "limit_bytes": 0, "skipped_over_limit": 0, "skips": [],
        })
    );
    let qin = put(d.path(), "qin.jsonl", "{'x': 1,}\n{\"bad\": }\n");
    let qclean = d.path().join("qclean.jsonl");
    let qbad = d.path().join("qbad.jsonl");
    let qclean_s = qclean.to_string_lossy().into_owned();
    let qbad_s = qbad.to_string_lossy().into_owned();
    let (code, out, err) = run(&[
        "jsonl-fix",
        &qin,
        "-o",
        &qclean_s,
        "--quarantine",
        &qbad_s,
        "--json",
    ]);
    assert_eq!(code, 0, "{err}");
    let v = one_json(&out);
    assert_eq!(v["file"], qin);
    assert_eq!(v["mode"], "copy");
    assert_eq!(v["changed"], true);
    assert_eq!(
        (
            v["lines"].clone(),
            v["valid"].clone(),
            v["repaired"].clone(),
            v["unrepaired"].clone()
        ),
        (json!(2), json!(0), json!(1), json!(1))
    );
    assert_eq!(v["fixes"], fixes);
    assert_eq!(v["quarantine"], qbad_s);
    assert_eq!(v["quarantined"], 1);
    let problems = v["problems"].as_array().unwrap();
    assert_eq!(problems.len(), 1);
    assert_eq!(
        (problems[0]["line"].clone(), problems[0]["at"].clone()),
        (json!(2), json!(10))
    );
    assert!(!problems[0]["message"].as_str().unwrap().is_empty());
    assert_eq!(v["capped"], false);
    assert_eq!(fs::read(&qclean).unwrap(), b"{\"x\": 1}\n");
    let side: Vec<Value> = fs::read_to_string(&qbad)
        .unwrap()
        .lines()
        .map(one_json)
        .collect();
    assert_eq!(side.len(), 1);
    assert_eq!(
        (
            side[0]["line"].clone(),
            side[0]["at"].clone(),
            side[0]["text"].clone()
        ),
        (json!(2), json!(10), json!("{\"bad\": }"))
    );
    assert!(!side[0]["message"].as_str().unwrap().is_empty());
    let (code, out, err) = run(&["jsonl-fix", &qin, "--dry-run", "--quarantine", &qbad_s]);
    assert_eq!((code, out.as_str()), (2, ""), "{err}");
    assert!(!err.is_empty());
    let cqin = put(d.path(), "cqin.csv", "id,name\n1\n2,c\"d\n");
    let cqclean = d.path().join("cqclean.csv");
    let cqbad = d.path().join("cqbad.jsonl");
    let cqclean_s = cqclean.to_string_lossy().into_owned();
    let cqbad_s = cqbad.to_string_lossy().into_owned();
    let (code, out, err) = run(&[
        "csv-fix",
        &cqin,
        "-o",
        &cqclean_s,
        "--quarantine",
        &cqbad_s,
        "--json",
    ]);
    assert_eq!(code, 0, "{err}");
    let v = one_json(&out);
    assert_eq!(
        (
            v["file"].clone(),
            v["mode"].clone(),
            v["changed"].clone(),
            v["records"].clone(),
            v["repaired"].clone(),
            v["unrepaired"].clone()
        ),
        (
            json!(cqin),
            json!("copy"),
            json!(true),
            json!(3),
            json!(1),
            json!(1)
        )
    );
    assert_eq!(v["fixes"], json!({"stray_quote": 1, "unclosed_quote": 0}));
    assert_eq!(
        v["problems"],
        json!([{"line": 2, "at": 8, "got": 1, "want": 2}])
    );
    assert_eq!(v["quarantine"], cqbad_s);
    assert_eq!(v["quarantined"], 1);
    assert_eq!(v["capped"], false);
    assert_eq!(fs::read(&cqclean).unwrap(), b"id,name\n2,\"c\"\"d\"\n");
    let side: Vec<Value> = fs::read_to_string(&cqbad)
        .unwrap()
        .lines()
        .map(one_json)
        .collect();
    assert_eq!(side.len(), 1);
    assert_eq!(
        side[0],
        json!({
            "line": 2, "at": 8, "got": 1, "want": 2,
            "message": "1 fields instead of 2", "text": "1",
        })
    );
    let (code, out, err) = run(&["csv-fix", &cqin, "--dry-run", "--quarantine", &cqbad_s]);
    assert_eq!((code, out.as_str()), (2, ""), "{err}");
    assert!(!err.is_empty());
    let qbdir = d.path().join("qbatch");
    let qbdir_s = qbdir.to_string_lossy().into_owned();
    let qb1 = put(d.path(), "qb1.jsonl", "{\"bad\": }\n");
    let qb2 = put(d.path(), "qb2.jsonl", "{\"ok\": 1}\n");
    let (code, out, err) = run(&[
        "jsonl-fix",
        &qb1,
        &qb2,
        "--in-place",
        "--quarantine-dir",
        &qbdir_s,
        "--json",
    ]);
    assert_eq!(code, 0, "{out}{err}");
    let recs: Vec<Value> = out.lines().map(one_json).collect();
    assert_eq!(recs.len(), 3, "{out}");
    assert_eq!(recs[0]["changed"], true);
    assert_eq!(
        recs[0]["quarantine"],
        json!(qbdir.join("qb1.jsonl.bad.jsonl").to_string_lossy())
    );
    assert_eq!(recs[0]["quarantined"], 1);
    assert_eq!(recs[1]["changed"], false);
    assert_eq!(
        recs[1]["quarantine"],
        json!(qbdir.join("qb2.jsonl.bad.jsonl").to_string_lossy())
    );
    assert_eq!(recs[1]["quarantined"], 0);
    assert_eq!(recs[2]["status"], "total");
    assert_eq!(
        (
            recs[2]["files"].clone(),
            recs[2]["changed"].clone(),
            recs[2]["unchanged"].clone()
        ),
        (json!(2), json!(1), json!(1))
    );
    assert_eq!(fs::read(&qb1).unwrap(), b"");
    assert_eq!(fs::read(&qb2).unwrap(), b"{\"ok\": 1}\n");
    assert_eq!(fs::read(qbdir.join("qb2.jsonl.bad.jsonl")).unwrap(), b"");
    let cqbdir = d.path().join("cqbatch");
    let cqbdir_s = cqbdir.to_string_lossy().into_owned();
    let cqb1 = put(d.path(), "cqb1.csv", "id,name\n1\n2,c\"d\n");
    let cqb2 = put(d.path(), "cqb2.csv", "id,name\n1,2\n");
    let (code, out, err) = run(&[
        "csv-fix",
        &cqb1,
        &cqb2,
        "--in-place",
        "--quarantine-dir",
        &cqbdir_s,
        "--json",
    ]);
    assert_eq!(code, 0, "{out}{err}");
    let recs: Vec<Value> = out.lines().map(one_json).collect();
    assert_eq!(recs.len(), 3, "{out}");
    assert_eq!(recs[0]["changed"], true);
    assert_eq!(
        recs[0]["quarantine"],
        json!(cqbdir.join("cqb1.csv.bad.jsonl").to_string_lossy())
    );
    assert_eq!(recs[0]["quarantined"], 1);
    assert_eq!(
        recs[0]["problems"],
        json!([{"line": 2, "at": 8, "got": 1, "want": 2}])
    );
    assert_eq!(recs[1]["changed"], false);
    assert_eq!(recs[1]["quarantined"], 0);
    assert_eq!(recs[2]["status"], "total");
    assert_eq!(recs[2]["files"], 2);
    assert_eq!(fs::read(&cqb1).unwrap(), b"id,name\n2,\"c\"\"d\"\n");
    assert_eq!(fs::read(&cqb2).unwrap(), b"id,name\n1,2\n");
    assert_eq!(fs::read(cqbdir.join("cqb2.csv.bad.jsonl")).unwrap(), b"");
}

#[test]
fn evaluation_checks_print_documented_json_and_exit_codes() {
    let d = tempfile::tempdir().unwrap();
    let dup = put(
        d.path(),
        "eval.jsonl",
        concat!(
            "{\"question\":\"Capital of France?\",\"answer\":\"Paris\"}\n",
            "{\"question\":\"Capital of France?\",\"answer\":\"Lyon\"}\n",
            "{\"question\":\"Different topic entirely\",\"answer\":\"x\"}\n",
        ),
    );
    let clean = put(
        d.path(),
        "clean-eval.jsonl",
        "{\"question\":\"Different topic entirely\",\"answer\":\"x\"}\n",
    );
    let train = put(
        d.path(),
        "train.jsonl",
        "{\"question\":\"Capital of France?\",\"answer\":\"Paris\"}\n",
    );
    let (code, out, err) = run(&["eval-check", &dup, "--json"]);
    assert_eq!(code, 1, "{err}");
    let recs: Vec<Value> = out.lines().map(one_json).collect();
    assert_eq!(recs.len(), 2, "{out}");
    assert_eq!(
        recs[0],
        json!({
            "status": "duplicate", "eval": dup, "eval_line": 2, "eval_at": 51,
            "against": Value::Null, "match_line": 1, "match_at": 0, "similarity": 1.0,
        })
    );
    assert_eq!(
        recs[1],
        json!({
            "status": "total", "eval": dup, "against": Value::Null, "field": Value::Null,
            "threshold": 0.8,
            "records": {
                "eval": {"records": 3, "used": 3, "missing": 0, "bad": 0},
                "against": Value::Null,
            },
            "matches": 1, "capped": false,
            "limit_bytes": 0, "skipped_over_limit": 0, "skips": [],
        })
    );
    let (code, out, err) = run(&["eval-check", &dup, "--against", &train, "--json"]);
    assert_eq!(code, 1, "{err}");
    let recs: Vec<Value> = out.lines().map(one_json).collect();
    assert_eq!(recs.len(), 3, "{out}");
    assert_eq!(recs[0]["status"], "leak");
    assert_eq!(
        (recs[0]["eval_line"].clone(), recs[0]["match_line"].clone()),
        (json!(1), json!(1))
    );
    assert_eq!(recs[1]["status"], "leak");
    assert_eq!(
        (recs[1]["eval_line"].clone(), recs[1]["match_line"].clone()),
        (json!(2), json!(1))
    );
    assert_eq!(recs[2]["matches"], 2);
    assert_eq!(
        recs[2]["records"]["against"],
        json!({"records": 1, "used": 1, "missing": 0, "bad": 0})
    );
    let (code, out, err) = run(&["eval-check", &dup, &clean, "--json"]);
    assert_eq!(code, 1, "{err}");
    let recs: Vec<Value> = out.lines().map(one_json).collect();
    assert_eq!(recs.len(), 4, "{out}");
    assert_eq!(recs[0]["status"], "duplicate");
    assert_eq!(recs[1]["status"], "total");
    assert_eq!(
        (recs[1]["eval"].clone(), recs[1]["matches"].clone()),
        (json!(dup), json!(1))
    );
    assert_eq!(recs[2]["status"], "total");
    assert_eq!(
        (recs[2]["eval"].clone(), recs[2]["matches"].clone()),
        (json!(clean), json!(0))
    );
    assert_eq!(
        recs[3],
        json!({
            "status": "total", "files": 2, "clean": 1, "with_findings": 1,
            "skipped": 0, "failed": 0, "findings": 1,
            "limit_bytes": 0, "skipped_over_limit": 0, "skips": [],
        })
    );
}

#[test]
fn formats_document_names_every_fixture_and_the_contract_fields() {
    assert!(FORMATS.contains("# Verilume file formats"), "title missing");
    for fixture in [
        "manifest-v1.workspace.jsonl",
        "manifest-v2.workspace.jsonl",
        "manifest-v3.workspace.jsonl",
        "manifest-v4.workspace.jsonl",
        "patch.jsonl",
        "patch-conflict.jsonl",
        "patch-composite.jsonl",
        "merge-patch.jsonl",
        "ledger.jsonl",
        "ledger-round2.jsonl",
        "line-fix-journal.jsonl",
        "report.json",
        "report.md",
        "case-report.json",
        "case-report.md",
        "mcp-handshake.jsonl",
        "proposal.json",
        "proposal-application.json",
    ] {
        assert!(
            FORMATS.contains(fixture),
            "FORMATS.md does not name {fixture}"
        );
    }
    for word in [
        "verilume-workspace",
        "`format`",
        "`version`",
        "`root`",
        "`created`",
        "`path`",
        "`size`",
        "`mtime`",
        "`mtime_ns`",
        "`follow_links`",
        "`trailer`",
        "`capped`",
        "`--key`",
        "`--merge-patch`",
        "`--patches`",
        "`at`",
        "`file`",
        "`line`",
        "`key`",
        "`changes`",
        "`field`",
        "`before`",
        "`after`",
        "`added`",
        "`gone`",
        "`verilume.line-fix`",
        "`journal`",
        "`type`",
        "`edits`",
        "`quarantine`",
        "`entry`",
        "`sha256`",
        "`records`",
        "`repaired`",
        "`unrepaired`",
        "RFC 4648",
        "line N",
        "`verilume.report`",
        "`tool_version`",
        "`generated_at`",
        "`summary`",
        "`rows`",
        "`notices`",
        "`path`",
        "`status`",
        "`reason`",
        "`inputs`",
        "`changed`",
        "`already`",
        "`not_taken`",
        "`verified`",
        "`refused`",
        "`cancelled`",
        "`server/discover`",
        "`initialize`",
        "`tools/list`",
        "`tools/call`",
        "`_meta`",
        "io.modelcontextprotocol/protocolVersion",
        "io.modelcontextprotocol/clientCapabilities",
        "io.modelcontextprotocol/serverInfo",
        "`resultType`",
        "-32022",
        "`verilume_help`",
        "`--allow-write`",
        "`verilume.proposal`",
        "`verilume.proposal-application`",
        "`proposal.json`",
        "`proposal-application.json`",
        "`proposals`",
        "`problems`",
        "`counts`",
        "`state`",
        "`applied`",
        "`undone`",
        "`ledger`",
        "proposal list",
        "`# Verilume session state`",
        "`# Verilume session`",
        "`# BigText session state`",
        "`# BigText session`",
        "tests/formats",
        "tests/compat",
        "exit code",
        "Exit codes",
    ] {
        assert!(FORMATS.contains(word), "FORMATS.md does not mention {word}");
    }
    // The finding commands' records are named member by member in their own section.
    let start = FORMATS
        .find("### Finding commands")
        .expect("FORMATS.md has no Finding commands section");
    let end = FORMATS[start..]
        .find("### Evaluation checks")
        .map_or(FORMATS.len(), |i| start + i);
    let findings = &FORMATS[start..end];
    for word in [
        "`records`",
        "`fields`",
        "`skipped`",
        "`capped`",
        "`missing`",
        "`mixed`",
        "`clashes`",
        "`findings`",
        "`first`",
        "`second`",
        "`dropped`",
        "`added`",
        "`kinds`",
        "`optional`",
        "`status`",
        "`key`",
        "`changes`",
        "`op`",
        "`patch`",
        "`keyed_on`",
        "`same`",
        "`changed`",
        "`field_changes`",
        "`removed`",
        "`keys_repeated`",
        "`not_records`",
        "`without_key`",
        "`gained_nulls`",
        "`patched`",
        "`patch_file`",
        "`mode`",
        "`preview`",
        "`copy`",
        "`in-place`",
        "`valid`",
        "`repaired`",
        "`unrepaired`",
        "`fixes`",
        "`trailing_comma`",
        "`duplicate_comma`",
        "`trailing_semicolon`",
        "`semicolon_separator`",
        "`leading_separator`",
        "`missing_comma`",
        "`missing_colon`",
        "`missing_bracket`",
        "`equals_separator`",
        "`python_literal`",
        "`js_literal`",
        "`sql_literal`",
        "`ruby_literal`",
        "`ruby_symbol`",
        "`non_finite`",
        "`number_syntax`",
        "`single_quote`",
        "`template_string`",
        "`string_prefix`",
        "`smart_quote`",
        "`full_width`",
        "`full_width_number`",
        "`unicode_space`",
        "`unescaped_quote`",
        "`comment`",
        "`unwrapped`",
        "`unquoted_key`",
        "`unquoted_value`",
        "`control_char`",
        "`bad_escape`",
        "`bom`",
        "`problems`",
        "`quarantine`",
        "`quarantined`",
        "`--quarantine-dir DIR`",
        "`stray_quote`",
        "`unclosed_quote`",
        "`got`",
        "`want`",
        "`message`",
        "`text`",
        "`files`",
        "`clean`",
        "`with_findings`",
        "`failed`",
    ] {
        assert!(
            findings.contains(word),
            "FORMATS.md Finding commands does not mention {word}"
        );
    }
    // Every example file in the directory is documented somewhere.
    for e in fs::read_dir(root().join("tests/formats")).unwrap() {
        let name = e.unwrap().file_name().to_string_lossy().into_owned();
        if name == "README.md" || name == ".gitattributes" {
            continue;
        }
        assert!(
            FORMATS.contains(&name),
            "FORMATS.md does not mention {name}"
        );
    }
}

#[test]
fn new_journal_and_ledger_records_keep_attribution_and_proof() {
    let d = tempfile::tempdir().unwrap();
    let bad = put(d.path(), "bad.jsonl", b"{\"id\":1,}\n{\"id\":2,}\n");
    let journal = put(d.path(), "fix.jsonl", b"");
    let (code, out, err) = run(&[
        "jsonl-fix",
        &bad,
        "--in-place",
        "--ledger",
        &journal,
        "--actor",
        "batch-7",
    ]);
    assert_eq!(code, 0, "{out}{err}");
    let lines: Vec<Value> = fs::read_to_string(&journal)
        .unwrap()
        .lines()
        .map(|l| serde_json::from_str(l).unwrap())
        .collect();
    assert_eq!(lines.len(), 1);
    assert_eq!(lines[0]["origin"], "command line");
    assert_eq!(lines[0]["actor"], "batch-7");
    assert_eq!(lines[0]["confirmed"], true);
    let (code, out, err) = run(&["jsonl-fix", "--revert", &journal]);
    assert_eq!(code, 0, "{out}{err}");
    let lines: Vec<Value> = fs::read_to_string(&journal)
        .unwrap()
        .lines()
        .map(|l| serde_json::from_str(l).unwrap())
        .collect();
    assert_eq!(lines.len(), 2, "a revert appends an undo record");
    let undo = lines[1].as_object().unwrap();
    for absent in ["origin", "actor", "confirmed"] {
        assert!(
            !undo.contains_key(absent),
            "undo records stay unaffected: {undo:?}"
        );
    }
    assert_eq!(
        verilume::fix_journal::encode_undo(
            undo["at"].as_u64().unwrap(),
            undo["entry"].as_u64().unwrap(),
        )
        .unwrap(),
        serde_json::to_string(&Value::Object(undo.clone())).unwrap()
    );

    let rec = put(d.path(), "rec.jsonl", b"{\"id\":1,\"q\":\"a\"}\n");
    let patch = put(d.path(), "p.jsonl", b"{\"id\":1,\"q\":\"A\"}\n");
    let ledger = put(d.path(), "ledger.jsonl", b"");
    let (code, out, err) = run(&[
        "repair",
        &rec,
        "--patches",
        &patch,
        "--in-place",
        "--ledger",
        &ledger,
        "--actor",
        "campaign-a",
    ]);
    assert_eq!(code, 0, "{out}{err}");
    let entry: Value = serde_json::from_str(fs::read_to_string(&ledger).unwrap().trim()).unwrap();
    assert_eq!(entry["origin"], "command line");
    assert_eq!(entry["actor"], "campaign-a");
    assert_eq!(entry["confirmed"], true);
}

#[test]
fn old_journal_and_ledger_records_still_work_without_new_members() {
    use verilume::fix_journal;

    let d = tempfile::tempdir().unwrap();
    for entry in fix_journal::parse(LINE_FIX_JOURNAL).unwrap().records {
        if let fix_journal::LoadedRecord::Fix(fix) = entry {
            assert_eq!(fix.entry.origin, None);
            assert_eq!(fix.entry.actor, None);
            assert_eq!(fix.entry.confirmed, None);
        }
    }

    // A journal and ledger in the old shape (without origin, actor or confirmed) still revert,
    // replay, merge and list; one unknown member is ignored rather than refused.
    let target = put(d.path(), "rec.jsonl", b"{\"id\":1,\"q\":\"a\"}\n");
    let ledger = put(
        d.path(),
        "old-ledger.jsonl",
        format!(
            concat!(
                "{{\"at\":1700000000000,\"file\":{},\"line\":1,",
                "\"key\":{{\"id\":1}},\"changes\":[",
                "{{\"field\":\"q\",\"before\":\"a\",\"after\":\"A\",",
                "\"added\":false,\"gone\":false}}],\"x-extra\":true}}\n"
            ),
            json!(target)
        ),
    );
    let (code, out, err) = run(&["ledger-entries", &ledger, "--json"]);
    assert_eq!(code, 0, "{out}{err}");
    let first: Value = out
        .lines()
        .next()
        .map(|l| serde_json::from_str(l).unwrap())
        .unwrap();
    assert!(first["origin"].is_null(), "{first}");
    assert!(first["actor"].is_null(), "{first}");
    assert!(first["confirmed"].is_null(), "{first}");

    let merged = d.path().join("merged.jsonl");
    let (code, out, err) = run(&["ledger", &ledger, "--merge", "-o", merged.to_str().unwrap()]);
    assert_eq!(code, 0, "{out}{err}");
    let (code, out, err) = run(&["repair", &target, "--replay", &ledger, "--in-place"]);
    assert_eq!(code, 0, "{out}{err}");
    assert_eq!(fs::read(&target).unwrap(), b"{\"id\":1,\"q\":\"A\"}\n");
    let (code, out, err) = run(&["repair", &target, "--revert", &ledger, "--in-place"]);
    assert_eq!(code, 0, "{out}{err}");
    assert_eq!(fs::read(&target).unwrap(), b"{\"id\":1,\"q\":\"a\"}\n");

    let bad = put(d.path(), "bad.jsonl", b"{\"id\":1,}\n");
    let journal = put(d.path(), "old-journal.jsonl", b"");
    let (code, out, err) = run(&[
        "jsonl-fix",
        &bad,
        "--in-place",
        "--ledger",
        &journal,
        "--actor",
        "seed",
    ]);
    assert_eq!(code, 0, "{out}{err}");
    let mut fix: Value =
        serde_json::from_str(fs::read_to_string(&journal).unwrap().trim()).unwrap();
    fix.as_object_mut().unwrap().remove("origin");
    fix.as_object_mut().unwrap().remove("actor");
    fix.as_object_mut().unwrap().remove("confirmed");
    fix["x-extra"] = json!(17);
    fs::write(&journal, format!("{fix}\n")).unwrap();
    let (code, out, err) = run(&["jsonl-fix", "--revert", &journal]);
    assert_eq!(code, 0, "{out}{err}");
    assert_eq!(fs::read(&bad).unwrap(), b"{\"id\":1,}\n");
}
