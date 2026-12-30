//! Public facade for running repairs and undoing a journal.
//!
//! Everything a library caller needs is here: one configuration type ([`Repair`]), one folder or
//! file-set entry point ([`repair`]), one journal undo entry point ([`undo`]), and the report
//! types they return. The engine's lower-level modules are private unless the crate is built with
//! its `internal` feature, which the Verilume application enables for its own use.

use std::path::{Path, PathBuf};

pub use crate::fix_journal::{
    Counts, QuarantineOutcome, QuarantineReport, UndoReport, UndoRow, UndoStatus,
};
pub use crate::json_fix::FixOptions;
pub use crate::limits::Skips;
pub use crate::progress::{Cancel, CancelFlag};
pub use crate::readback::ProofStatus;
pub use crate::repair_workshop::{CsvOverrides, Row, RowStatus, Totals, WorkshopReport};

/// Whether a run reports what it would change or writes the changes.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Mode {
    /// Check the inputs and report what would change without touching them.
    #[default]
    Preview,
    /// Write confirmed repairs to the inputs.
    Apply,
}

/// The inputs and choices for one repair run.
///
/// ```
/// use std::fs;
/// use verilume_repair::{repair, CancelFlag, Mode, Repair, RowStatus};
///
/// let dir = tempfile::tempdir().unwrap();
/// let file = dir.path().join("data.jsonl");
/// fs::write(&file, "{'a': 1,}\n{\"b\": 2}\n").unwrap();
/// let journal = dir.path().join("repair.journal.jsonl");
/// let run = Repair {
///     inputs: vec![file.clone()],
///     mode: Mode::Apply,
///     journal: Some(journal),
///     ..Repair::default()
/// };
/// let report = repair(&run, &CancelFlag::new()).unwrap();
/// assert_eq!(report.rows.len(), 1);
/// assert_eq!(report.rows[0].status, RowStatus::Changed);
/// assert_eq!(report.totals().repaired, 1);
/// assert_eq!(fs::read_to_string(&file).unwrap(), "{\"a\": 1}\n{\"b\": 2}\n");
/// ```
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Repair {
    /// Files, folders or glob patterns to scan.
    pub inputs: Vec<PathBuf>,
    /// Preview the plan or apply it.
    pub mode: Mode,
    /// Walk folders recursively.
    pub recursive: bool,
    /// Only scan names matching this wildcard pattern.
    pub names: Option<String>,
    /// Leave out names matching this wildcard pattern.
    pub except: Option<String>,
    /// Move damaged bytes here and restore them on undo.
    pub quarantine_dir: Option<PathBuf>,
    /// Append each applied repair to this journal so it can be undone.
    pub journal: Option<PathBuf>,
    /// Replace an existing quarantine sidecar instead of refusing it.
    pub force: bool,
    /// Keep a backup of each written file.
    pub backup: bool,
    /// JSON Lines repair choices.
    pub jsonl: FixOptions,
    /// CSV table detection overrides.
    pub csv: CsvOverrides,
}

/// Repairs JSON Lines and CSV inputs described by `config`.
///
/// The run still scans inputs when `mode` is [`Mode::Preview`], and returns one row per target.
/// Cancellation is cooperative through `cancel`.
///
/// ```
/// use std::fs;
/// use verilume_repair::{repair, CancelFlag, Mode, Repair, RowStatus};
///
/// let dir = tempfile::tempdir().unwrap();
/// let file = dir.path().join("data.jsonl");
/// fs::write(&file, "{'a': 1,}\n{\"b\": 2}\n").unwrap();
/// let report = repair(
///     &Repair {
///         inputs: vec![file.clone()],
///         mode: Mode::Preview,
///         ..Repair::default()
///     },
///     &CancelFlag::new(),
/// )
/// .unwrap();
/// assert!(report.preview);
/// assert_eq!(report.rows[0].status, RowStatus::WouldChange);
/// assert_eq!(fs::read_to_string(&file).unwrap(), "{'a': 1,}\n{\"b\": 2}\n");
/// ```
pub fn repair(config: &Repair, cancel: &dyn Cancel) -> Result<WorkshopReport, String> {
    let scan = crate::repair_workshop::ScanOptions {
        recursive: config.recursive,
        names: config.names.clone(),
        except: config.except.clone(),
        quarantine_dir: config.quarantine_dir.clone(),
        journal: config.journal.clone(),
    };
    let options = crate::repair_workshop::WorkshopOptions {
        jsonl: config.jsonl,
        csv: config.csv,
        quarantine_dir: config.quarantine_dir.clone(),
        journal: config.journal.clone(),
        force: config.force,
        backup: config.backup,
    };
    let discovery = crate::repair_workshop::discover(&config.inputs, &scan)?;
    match config.mode {
        Mode::Preview => {
            crate::repair_workshop::preview_workshop(&discovery, &options, cancel, None)
        }
        Mode::Apply => crate::repair_workshop::apply_workshop(&discovery, &options, cancel, None),
    }
}

/// Undoes the journal at `journal_path`, or previews the undo when `dry_run` is true.
///
/// ```
/// use std::fs;
/// use verilume_repair::{repair, undo, CancelFlag, Mode, Repair};
///
/// let dir = tempfile::tempdir().unwrap();
/// let file = dir.path().join("data.jsonl");
/// let original = "{'a': 1,}\n{\"b\": 2}\n";
/// fs::write(&file, original).unwrap();
/// let journal = dir.path().join("repair.journal.jsonl");
/// let report = repair(
///     &Repair {
///         inputs: vec![file.clone()],
///         mode: Mode::Apply,
///         journal: Some(journal.clone()),
///         ..Repair::default()
///     },
///     &CancelFlag::new(),
/// )
/// .unwrap();
/// assert_eq!(report.rows[0].status, verilume_repair::RowStatus::Changed);
/// let undone = undo(&journal, false).unwrap();
/// assert!(undone.ok());
/// assert_eq!(fs::read_to_string(&file).unwrap(), original);
/// ```
pub fn undo(journal_path: &Path, dry_run: bool) -> Result<UndoReport, String> {
    crate::fix_journal::undo_journal(journal_path, dry_run)
}
