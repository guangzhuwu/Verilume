use std::fs;

use verilume_repair::{repair, CancelFlag, Mode, Repair, RowStatus};

#[test]
fn engine_runs_with_only_a_cancellation_flag_in_scope() {
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("data.jsonl");
    fs::write(&file, "{\"a\":1,}\n{\"b\":2,}\n").unwrap();
    let config = Repair {
        inputs: vec![file.clone()],
        mode: Mode::Apply,
        ..Repair::default()
    };
    let report = repair(&config, &CancelFlag::new()).unwrap();
    assert_eq!(report.rows.len(), 1);
    assert_eq!(report.rows[0].status, RowStatus::Changed);
    assert_eq!(fs::read_to_string(&file).unwrap(), "{\"a\":1}\n{\"b\":2}\n");

    let untouched = dir.path().join("untouched.jsonl");
    fs::write(&untouched, "{\"a\":1,}\n").unwrap();
    let cancel = CancelFlag::new();
    cancel.cancel();
    let stopped = repair(
        &Repair {
            inputs: vec![untouched.clone()],
            mode: Mode::Apply,
            ..Repair::default()
        },
        &cancel,
    )
    .unwrap();
    assert!(stopped.cancelled());
    assert_eq!(stopped.rows[0].status, RowStatus::Cancelled);
    assert_eq!(fs::read_to_string(&untouched).unwrap(), "{\"a\":1,}\n");
}
