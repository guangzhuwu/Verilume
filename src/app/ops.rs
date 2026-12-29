//! Save / Save As, streaming replace-all and the finalize protocol that swaps files on disk.
//!
//! Protocol: (1) a worker streams a snapshot to a temp file and fsyncs it; (2) the UI drops its
//! `Arc<Source>` and cancels jobs holding snapshots; (3) a finalize worker waits until the old
//! source is gone, atomically replaces the target, and reopens it. If anything fails the
//! original is reopened unchanged and the user's edits are re-attached to it.

use std::path::{Path, PathBuf};
use std::sync::{Arc, Weak};
use std::time::{Duration, Instant};

use verilume::csv::Dialect;
use verilume::encoding::{Encoding, LineEnding};
use verilume::file::{self, Source};
use verilume::index::LineIndex;
use verilume::jobs::{self, human_bytes, CancelToken, Progress};
use verilume::replace::{self, Collected, ReplaceStats, Template};
use verilume::save::{self, SaveError, Transform};
use verilume::search::Matcher;
use verilume::text::{Batch, Rebased};
use verilume::witness::Stale;

use super::document::{Banner, DocState, FileStamp};
use super::i18n::{tr, trf};
use super::{open_worker, same_path, Confirm, ConfirmAction, Msg, Opened, VerilumeApp};

/// Replacements up to the limit of File → Save options are applied as undoable piece-table edits.
/// This is the limit a first start uses and the one the setting goes back to.
pub const UNDO_THRESHOLD: usize = 50_000;
/// The narrowest limit the setting takes. Below it the on-disk path, which has no undo, starts on a
/// correction that any editor would keep undoable.
pub const UNDO_LIMIT_MIN: usize = 1_000;
/// The widest limit it takes. Past a million edits the undo stack is worth more memory than the
/// text it stands for, and a 50 GB file is opened to avoid exactly that.
pub const UNDO_LIMIT_MAX: usize = 1_000_000;
/// Deleted text a document keeps in memory after a save, so that undo can bring it back.
const UNDO_KEPT_MAX: u64 = 256 << 20;

pub struct SaveJob {
    pub cancel: CancelToken,
    pub progress: Progress,
    pub label: String,
}

/// A Replace preview being found: for one version of a document, with the search and the
/// replacement as they were when it started.
pub struct PreviewJob {
    seq: u64,
    doc: u64,
    version: u64,
    query: verilume::search::Query,
    with: String,
    /// Whether the row asked for the case of each match to be kept, which is part of the answer the
    /// preview shows, so a preview taken without it is stale once the box is ticked.
    keep: bool,
    cancel: CancelToken,
}

#[derive(Clone)]
pub enum WriteSpec {
    Identity,
    /// Line breaks converted; `true`: lone CRs become line breaks too.
    Eol(LineEnding, bool),
    Replace {
        matcher: Arc<Matcher>,
        template: Template,
        range: std::ops::Range<u64>,
    },
    DeleteColumns {
        dialect: Dialect,
        cols: Vec<usize>,
    },
    /// Saved in another encoding; with `eol`, line breaks converted as in `Eol`.
    Transcode {
        enc: Encoding,
        bom: bool,
        eol: Option<(LineEnding, bool)>,
    },
    Csv {
        dialect: Dialect,
        rewrite: verilume::csv::Rewrite,
    },
    /// Delete the lines a filter shows (or, with `keep`, all the others).
    Lines {
        sel: Arc<super::lines_edit::LineSel>,
        keep: bool,
    },
    /// A text operation over a range too large to change in memory.
    TextOp {
        op: verilume::textops::Op,
        range: std::ops::Range<u64>,
    },
    /// The affixes on the lines of a range too large to change in memory.
    Affix {
        spec: verilume::textops::AffixSpec,
        range: std::ops::Range<u64>,
    },
    /// A column filled from a line to the end of the file.
    ColumnEdit {
        from: u64,
        cells: (u32, u32),
        gen: verilume::column_edit::ColumnGen,
    },
    /// The lines sorted on disk.
    Sort {
        spec: verilume::extsort::SortSpec,
        eol: Vec<u8>,
    },
}

/// What a write to disk does, for its progress label and the message when it is done.
#[derive(Clone, PartialEq)]
pub enum WriteKind {
    Save,
    Replace,
    /// These columns (sorted) were deleted.
    DeleteColumns(Vec<usize>),
    /// Saved in another encoding.
    Transcode(Encoding),
    /// A CSV table was rewritten (sorted, columns moved).
    Csv(verilume::csv::Rewrite),
    /// Lines were deleted.
    Lines,
    TextOp(verilume::textops::Op),
    Affix,
    ColumnEdit,
    Sort,
}

impl WriteKind {
    /// What writing `spec` does, for its progress label, its notice and its question.
    fn of(spec: &WriteSpec) -> WriteKind {
        match spec {
            WriteSpec::Replace { .. } => WriteKind::Replace,
            WriteSpec::DeleteColumns { cols, .. } => WriteKind::DeleteColumns(cols.clone()),
            WriteSpec::Transcode { enc, .. } => WriteKind::Transcode(*enc),
            WriteSpec::Csv { rewrite, .. } => WriteKind::Csv(rewrite.clone()),
            WriteSpec::Lines { .. } => WriteKind::Lines,
            WriteSpec::TextOp { op, .. } => WriteKind::TextOp(*op),
            WriteSpec::Affix { .. } => WriteKind::Affix,
            WriteSpec::ColumnEdit { .. } => WriteKind::ColumnEdit,
            WriteSpec::Sort { .. } => WriteKind::Sort,
            WriteSpec::Identity | WriteSpec::Eol(..) => WriteKind::Save,
        }
    }

    /// The word for it in the progress bar and in the notice when it is done.
    pub fn label(&self) -> &'static str {
        match self {
            WriteKind::Save | WriteKind::Transcode(_) => "Saving",
            WriteKind::Replace => "Replacing",
            WriteKind::DeleteColumns(_) => "Deleting columns",
            WriteKind::Csv(_) => "Rewriting",
            WriteKind::Lines => "Deleting lines",
            WriteKind::TextOp(op) => op.name(),
            WriteKind::Affix => "Prefix and suffix",
            WriteKind::ColumnEdit => "Column editor",
            WriteKind::Sort => "Sorting",
        }
    }

    /// The button that writes anyway: a save is named for saving, and everything else for writing,
    /// which is what it is about to do to the file.
    pub fn anyway(&self) -> &'static str {
        match self {
            WriteKind::Save | WriteKind::Transcode(_) => "Save anyway",
            _ => "Write anyway",
        }
    }
}

/// A write waiting behind a question: everything the funnel needs to begin it, so that an answer
/// repeats the request instead of rebuilding one from a document that may have moved since.
#[derive(Clone)]
pub struct PendingWrite {
    pub doc: u64,
    pub target: PathBuf,
    pub spec: WriteSpec,
    pub backup: bool,
    /// Whether the free-space question still applies to it.
    pub space: bool,
}

impl PendingWrite {
    /// What the write does, which is what the button answering its question promises.
    pub(crate) fn kind(&self) -> WriteKind {
        WriteKind::of(&self.spec)
    }
}

pub struct TempWritten {
    pub doc: u64,
    pub temp: PathBuf,
    pub target: PathBuf,
    pub backup: bool,
    pub prefix: Option<Vec<u64>>,
    pub stats: ReplaceStats,
    pub kind: WriteKind,
    pub elapsed: Duration,
    /// The undo history for the file as saved; `None` when it does not outlive this write.
    pub history: Option<Rebased>,
}

pub struct Finalized {
    pub doc: u64,
    pub prefix: Option<Vec<u64>>,
    pub result: Result<Opened, (String, Result<Opened, String>)>,
    pub stats: ReplaceStats,
    pub kind: WriteKind,
    pub elapsed: Duration,
    /// The document's file as it was opened, which a failed save puts the edits back on.
    pub opened: FileStamp,
    pub history: Option<Rebased>,
}

/// What a save writes: the text as it is, with other line breaks, or in another encoding.
fn save_spec(d: &super::document::Document, encoding: Option<(Encoding, bool)>) -> WriteSpec {
    match (encoding, d.eol_on_save) {
        (Some((enc, bom)), eol) => WriteSpec::Transcode {
            enc,
            bom,
            eol: eol.map(|le| (le, d.eol_lone_cr)),
        },
        (None, Some(le)) => WriteSpec::Eol(le, d.eol_lone_cr),
        (None, None) => WriteSpec::Identity,
    }
}

/// How the file at `target` is no longer the one this document's text points into, or `None` when
/// it is that file — or when it is a file of its own, because writing over someone else's unrelated
/// file is the save dialog's question to ask, and a file that is gone is one saving brings back.
///
/// An unedited piece of the buffer is an offset into the opened file rather than a copy of it, so a
/// write here replaces bytes this process never read: see [`verilume::witness`].
fn stale_write(d: &super::document::Document, target: &Path) -> Option<Stale> {
    if !d.path.as_deref().is_some_and(|p| same_path(p, target)) {
        return None;
    }
    d.opened.stale(target)
}

/// What writing over `stale` costs, in the words of the question. The two that a length and a
/// change time could tell apart say so, because a log that grew is not the hazard a rewritten file
/// is, and the answer people want to hear with it is the one that keeps what grew.
pub(crate) fn stale_words(stale: Stale, file: &str) -> String {
    match stale {
        Stale::Replaced => trf("{file} is not the file that was opened here: something replaced it since. Writing this window's text there loses the file that is there now.", &[("file", file)]),
        Stale::Appended { by } => trf("{file} grew by {size} after it was opened, as a log being written does. Saving would drop what was appended; Reload reads it first.", &[("file", file), ("size", &human_bytes(by))]),
        Stale::Truncated { by } => trf("{file} lost {size} after it was opened (another program cut it). Saving replaces it with the text shown here.", &[("file", file), ("size", &human_bytes(by))]),
        Stale::Rewritten => trf("{file} changed on disk after it was opened (another program wrote to it). Saving replaces it with the text shown here, and what the other program wrote is lost.", &[("file", file)]),
    }
}

/// The on-every-tab replace that is waiting on its workers: the tabs still owed an answer, what
/// the answered ones replaced, and how many of them did anything.
#[derive(Default)]
pub struct ReplaceEvery {
    pub docs: Vec<u64>,
    pub hits: usize,
    pub tabs: usize,
}

impl VerilumeApp {
    pub(crate) fn save(&mut self, save_as: bool) {
        self.save_with(save_as, None);
    }

    /// Save, or Save As when `save_as`; with `encoding` (and whether to write a byte order
    /// mark) the document is re-encoded, always through the Save As dialog.
    pub(crate) fn save_with(&mut self, save_as: bool, encoding: Option<(Encoding, bool)>) {
        let Some(d) = self.docs.get(self.active) else {
            return;
        };
        if !d.is_ready() || d.save_job.is_some() {
            return;
        }
        let save_as = save_as || encoding.is_some();
        let target = match (&d.path, save_as) {
            // An unpacked copy lives in the temp folder: Save means Save As.
            (Some(p), false) if !d.temporary => p.clone(),
            _ => {
                let name = d
                    .unpacked_from
                    .as_deref()
                    .map(verilume::decompress::inner_name)
                    .unwrap_or_else(|| d.title.clone());
                let mut dlg = crate::app::native_dialog::file()
                    .set_title(super::i18n::tr("Save As"))
                    .set_file_name(name);
                if let Some(dir) = d
                    .unpacked_from
                    .as_ref()
                    .or(d.path.as_ref())
                    .and_then(|p| p.parent())
                {
                    dlg = dlg.set_directory(file::display_path(dir));
                }
                match dlg.save_file() {
                    Some(p) => p,
                    None => return,
                }
            }
        };
        let id = d.id;
        let spec = save_spec(d, encoding);
        let backup = self.settings.backup_on_save;
        self.start_write(id, target, spec, backup);
    }

    pub(crate) fn start_write(&mut self, id: u64, target: PathBuf, spec: WriteSpec, backup: bool) {
        self.start_write_checked(id, target, spec, backup, true);
    }

    /// [`Self::start_write`]; with `space`, a document that would not fit on the target's drive
    /// asks first.
    ///
    /// This is where every write asks whether the file is still the one the text points into — not
    /// only Save, because a replace on disk, a sort, a column fill and a CSV rewrite stream over the
    /// same file the buffer holds offsets in.
    pub(crate) fn start_write_checked(
        &mut self,
        id: u64,
        target: PathBuf,
        spec: WriteSpec,
        backup: bool,
        space: bool,
    ) {
        // A file marked read-only is left alone. Nothing else would ask: an atomic save writes a
        // new file and renames it, which the mark does not stop, and the new file comes out with
        // the same mark and different bytes.
        if save::read_only(&target) {
            let name = target
                .file_name()
                .map(|n| n.to_string_lossy().into_owned())
                .unwrap_or_else(|| target.display().to_string());
            self.error = Some(trf(
                "{file} is read-only on disk, so nothing was written. Clear its read-only mark first, or save it under another name.",
                &[("file", &name)],
            ));
            return;
        }
        let changed = self
            .docs
            .iter()
            .find(|d| d.id == id)
            .and_then(|d| Some((stale_write(d, &target)?, d.title.clone())));
        if let Some((stale, file)) = changed {
            self.confirm = Some(super::Confirm {
                title: tr("File changed on disk").into(),
                message: stale_words(stale, &file),
                action: super::ConfirmAction::WriteOverChanged {
                    write: Box::new(PendingWrite {
                        doc: id,
                        target,
                        spec,
                        backup,
                        space,
                    }),
                },
                checkbox: None,
            });
            return;
        }
        self.write_now(PendingWrite {
            doc: id,
            target,
            spec,
            backup,
            space,
        });
    }

    /// The write, for a request whose questions have been answered.
    pub(super) fn write_now(&mut self, p: PendingWrite) {
        let PendingWrite {
            doc: id,
            target,
            spec,
            backup,
            space: check,
        } = p;
        // A comparison holding the file (or its backup) open would hold up replacing it.
        let holds = self.diff.as_ref().is_some_and(|r| {
            let running = !r.data.lock().unwrap().done;
            (r.doc == id && (running || !matches!(r.other, super::extras::DiffOther::File(_))))
                || r.other.path().is_some_and(|p| same_path(p, &target))
        });
        if holds {
            if let Some(r) = self.diff.take() {
                r.cancel.cancel();
            }
        }
        let Some((busy, temporary)) = self.docs.iter().find(|d| d.id == id).map(|d| {
            let same = d.path.as_deref().is_some_and(|p| same_path(p, &target));
            (d.save_job.is_some(), d.temporary && same)
        }) else {
            return;
        };
        // One write at a time: a second one (Ctrl+S while a "replace on disk" question was
        // open) could end up on disk instead of the first.
        if busy {
            return;
        }
        // An unpacked copy, standard input or a remote file is a file in the temp folder that
        // goes with its tab: a result written there would be thrown away on close.
        if temporary {
            self.error = Some(tr("This is a temporary copy (unpacked, Parquet or Arrow rows, standard input or remote); nothing is written back to its source. Save it as a file first (File → Save As), then do this in that file.").into());
            return;
        }
        let Some(d) = self.docs.iter_mut().find(|d| d.id == id) else {
            return;
        };
        let same_file = d.path.as_deref().is_some_and(|p| same_path(p, &target));
        let prefix = match spec {
            WriteSpec::Identity if same_file => {
                Some(d.buf.index.prefix_checkpoints(d.buf.pristine_prefix()))
            }
            _ => None,
        };
        let kind = WriteKind::of(&spec);
        let cancel = CancelToken::new();
        let progress = Progress::new(d.buf.len());
        let label = kind.label();
        d.save_job = Some(SaveJob {
            cancel: cancel.clone(),
            progress: progress.clone(),
            label: super::i18n::tr(label).into(),
        });
        // Other writes change the text on disk: the steps are not for that.
        let history = matches!(spec, WriteSpec::Identity)
            .then(|| d.history())
            .flatten();
        let snap = d.buf.snapshot();
        let tx = self.tx.clone();
        let waker = self.waker.clone();
        jobs::spawn("save", move || {
            let t = Instant::now();
            if check {
                // About the document's size (twice that when it becomes UTF-16).
                let need = match &spec {
                    WriteSpec::Transcode { enc, .. } if enc.unit() == 2 => {
                        snap.len().saturating_mul(2)
                    }
                    _ => snap.len(),
                };
                let dir = target
                    .parent()
                    .map(std::path::Path::to_path_buf)
                    .unwrap_or_default();
                if let Some(free) = verilume::sysinfo::free_space(&dir) {
                    if need > free {
                        let resume = super::Resume::Write {
                            doc: id,
                            target,
                            spec,
                            backup,
                        };
                        let _ = tx.send(Msg::LowSpace(Box::new(super::LowSpace {
                            need,
                            free,
                            dir,
                            resume,
                        })));
                        waker();
                        return;
                    }
                }
            }
            let transform = match &spec {
                WriteSpec::Identity => Transform::Identity,
                WriteSpec::Eol(le, lone) => Transform::Eol(*le, *lone),
                WriteSpec::Replace {
                    matcher,
                    template,
                    range,
                } => Transform::Replace {
                    matcher,
                    template,
                    range: range.clone(),
                },
                WriteSpec::DeleteColumns { dialect, cols } => Transform::DeleteColumns {
                    dialect: *dialect,
                    cols,
                },
                WriteSpec::Transcode { enc, bom, eol } => Transform::Transcode {
                    enc: *enc,
                    bom: *bom,
                    eol: *eol,
                },
                WriteSpec::Csv { dialect, rewrite } => Transform::Csv {
                    dialect: *dialect,
                    rewrite,
                },
                WriteSpec::Lines { sel, keep } => Transform::Lines {
                    keep: &|l: &[u8]| sel.shows(l) == *keep,
                },
                WriteSpec::TextOp { op, range } => Transform::TextOp {
                    op: *op,
                    range: range.clone(),
                },
                WriteSpec::Affix { spec, range } => Transform::Affix {
                    spec,
                    range: range.clone(),
                },
                WriteSpec::ColumnEdit { from, cells, gen } => Transform::ColumnEdit {
                    from: *from,
                    cells: *cells,
                    gen,
                },
                WriteSpec::Sort { spec, eol } => Transform::Sort { spec: *spec, eol },
            };
            let r = save::write_temp(&snap, &target, transform, &cancel, &progress);
            let history = history
                .filter(|_| r.is_ok())
                .map(|h| snap.rebase_history(&h, UNDO_KEPT_MAX, &cancel));
            drop(snap);
            let msg = match r {
                Ok((temp, stats)) => Msg::TempWritten(Box::new(TempWritten {
                    doc: id,
                    temp,
                    target,
                    backup,
                    prefix,
                    stats,
                    kind,
                    elapsed: t.elapsed(),
                    history,
                })),
                Err(SaveError::Cancelled) => Msg::JobFailed { doc: id, msg: None },
                Err(SaveError::Io(e)) => Msg::JobFailed {
                    doc: id,
                    msg: Some(e),
                },
            };
            let _ = tx.send(msg);
            waker();
        });
    }

    pub(super) fn on_temp_written(&mut self, tw: TempWritten) {
        let waker = self.waker.clone();
        let tx = self.tx.clone();
        let Some(d) = self.docs.iter_mut().find(|d| d.id == tw.doc) else {
            let _ = std::fs::remove_file(&tw.temp);
            return;
        };
        // Release everything that maps the old file, keeping the edits for a failure rollback.
        d.cancel_jobs();
        d.watch_cancel.cancel();
        // What the unedited pieces point into, taken when the text was read rather than now: an
        // edit made in place since then is exactly what the rollback must not step on.
        let opened = d.opened;
        let weak: Weak<Source> = Arc::downgrade(&d.buf.source);
        d.buf = d
            .buf
            .with_source(Arc::new(Source::empty()), LineIndex::new(0));
        d.state = DocState::Finalizing(match tw.kind {
            WriteKind::Save | WriteKind::Transcode(_) => tr("Saving…").into(),
            WriteKind::Replace => tr("Replacing on disk…").into(),
            WriteKind::DeleteColumns(_) => tr("Deleting columns on disk…").into(),
            WriteKind::Csv(_) => tr("Rewriting on disk…").into(),
            WriteKind::Lines => tr("Deleting lines on disk…").into(),
            WriteKind::TextOp(op) => trf("{op} on disk…", &[("op", tr(op.name()))]),
            WriteKind::Affix => trf("{op} on disk…", &[("op", tr("Prefix and suffix"))]),
            WriteKind::ColumnEdit => tr("Filling the column on disk…").into(),
            WriteKind::Sort => tr("Sorting on disk…").into(),
        });
        let original = d.path.clone();
        jobs::spawn("finalize", move || {
            let deadline = Instant::now() + Duration::from_secs(10);
            while weak.strong_count() > 0 && Instant::now() < deadline {
                std::thread::sleep(Duration::from_millis(5));
            }
            let result = match save::finalize(&tw.temp, &tw.target, tw.backup) {
                Ok(()) => open_worker(
                    &tw.target,
                    match tw.kind {
                        WriteKind::Transcode(enc) => Some(enc),
                        _ => None,
                    },
                    verilume::file::OpenMode::Auto,
                )
                .map_err(|e| {
                    (
                        trf("Saved, but reopening failed: {e}", &[("e", &e)]),
                        Err(e),
                    )
                }),
                Err(e) => {
                    let reopened = match &original {
                        Some(p) => open_worker(p, None, verilume::file::OpenMode::Auto),
                        None => Err("no original file".into()),
                    };
                    Err((e, reopened))
                }
            };
            let _ = tx.send(Msg::Finalized(Box::new(Finalized {
                doc: tw.doc,
                prefix: tw.prefix,
                result,
                stats: tw.stats,
                kind: tw.kind,
                elapsed: tw.elapsed,
                opened,
                history: tw.history,
            })));
            waker();
        });
    }

    pub(super) fn on_finalized(&mut self, f: Finalized) {
        let waker = self.waker.clone();
        let mut close = None;
        let mut error = None;
        let mut notice = None;
        let mut saved = false;
        let Some(d) = self.docs.iter_mut().find(|d| d.id == f.doc) else {
            return;
        };
        d.save_job = None;
        match f.result {
            Ok(o) => {
                let target = o.path.clone();
                let same = d.path.as_deref().is_some_and(|p| same_path(p, &target));
                // Saved as a real file: the unpacked copy is not needed any more.
                if !same && d.temporary {
                    d.temporary = false;
                    d.unpacked_from = None;
                    // The saved file is the person's own, not a copy of rows or an archive member:
                    // the read-only boundary of the copy ends here.
                    d.columnar = None;
                    d.columnar_part = false;
                    d.file_read_only = false;
                    d.read_only = false;
                    if let Some(temp) = d.path.clone() {
                        jobs::spawn("remove-unpacked", move || {
                            verilume::decompress::remove_temp(&temp)
                        });
                    }
                }
                d.title = target
                    .file_name()
                    .map(|n| n.to_string_lossy().into_owned())
                    .unwrap_or_default();
                d.path = Some(target);
                let codec = d.buf.codec;
                let mut det = o.detected;
                // Keep the user's encoding choice rather than re-sniffing it.
                if !matches!(f.kind, WriteKind::Transcode(_)) {
                    det.codec.enc = codec.enc;
                }
                let prefix = if same { f.prefix } else { None };
                let undo_limited = f.history.as_ref().is_some_and(|h| h.limited);
                match f.history {
                    Some(h) => d.install_saved(o.source, det, prefix, h, waker.clone()),
                    None => d.install(o.source, det, prefix, waker.clone()),
                }
                saved = true;
                d.eol_on_save = None;
                d.eol_lone_cr = false;
                let secs = f.elapsed.as_secs_f64();
                // A save that took a moment needs no time; a long one (a huge file) shows it.
                let quick = secs < 1.0;
                // Characters the target encoding could not hold: the only result that warns.
                let lossy = matches!(f.kind, WriteKind::Transcode(_)) && f.stats.count > 0;
                let text = match &f.kind {
                    WriteKind::Replace => trf("Replaced {n} matches; wrote {size} in {secs}s.", &[("n", &f.stats.count.to_string()), ("size", &human_bytes(f.stats.bytes_out)), ("secs", &format!("{secs:.2}"))]),
                    WriteKind::DeleteColumns(cols) => {
                        d.table_state.columns_deleted(cols);
                        trf("Deleted {cols} from all {n} lines; wrote {size} in {secs}s.", &[("cols", &super::columns::count_label(cols.len())), ("n", &f.stats.count.to_string()), ("size", &human_bytes(f.stats.bytes_out)), ("secs", &format!("{secs:.2}"))])
                    }
                    WriteKind::Sort => trf("Sorted into {n} lines; wrote {size} in {secs}s.", &[("n", &f.stats.count.to_string()), ("size", &human_bytes(d.buf.len())), ("secs", &format!("{secs:.2}"))]),
                    WriteKind::ColumnEdit => trf("Filled the column on {n} lines in {secs}s.", &[("n", &f.stats.count.to_string()), ("secs", &format!("{secs:.2}"))]),
                    WriteKind::TextOp(op) => trf("{op}: wrote {size} in {secs}s.", &[("op", tr(op.name())), ("size", &human_bytes(f.stats.bytes_out)), ("secs", &format!("{secs:.2}"))]),
                    WriteKind::Affix => trf("{op}: wrote {size} in {secs}s.", &[("op", tr("Prefix and suffix")), ("size", &human_bytes(f.stats.bytes_out)), ("secs", &format!("{secs:.2}"))]),
                    WriteKind::Lines => trf("Kept {n} lines; wrote {size} in {secs}s.", &[("n", &f.stats.count.to_string()), ("size", &human_bytes(f.stats.bytes_out)), ("secs", &format!("{secs:.2}"))]),
                    WriteKind::Save if quick => trf("Saved {size}.", &[("size", &human_bytes(d.buf.len()))]),
                    WriteKind::Save => trf("Saved {size} in {secs}s.", &[("size", &human_bytes(d.buf.len())), ("secs", &format!("{secs:.2}"))]),
                    WriteKind::Csv(rw) => {
                        if matches!(rw, verilume::csv::Rewrite::Derive { .. }) {
                            d.table_state.keep_layout();
                        }
                        if let verilume::csv::Rewrite::Swap(a, b) = rw {
                            d.table_state.columns_swapped(*a, *b);
                        }
                        // A column's replace counts the cells it changed, not the lines it copied.
                        if matches!(rw, verilume::csv::Rewrite::ReplaceColumn { .. }) {
                            super::i18n::trf("Replaced in {n} cells; wrote {size} in {secs}s.", &[("n", &f.stats.count.to_string()), ("size", &human_bytes(f.stats.bytes_out)), ("secs", &format!("{secs:.2}"))])
                        } else {
                            super::i18n::trf("Rewrote all {n} lines; wrote {size} in {secs}s.", &[("n", &f.stats.count.to_string()), ("size", &human_bytes(f.stats.bytes_out)), ("secs", &format!("{secs:.2}"))])
                        }
                    }
                    // A Unicode target counts the unreadable bytes, written as U+FFFD; another
                    // counts the characters it lacks, written as '?' (see Transform::Transcode).
                    WriteKind::Transcode(enc) if lossy && enc.is_unicode() => super::i18n::trf(
                        "Saved as {enc} ({size}). The file had {n} unreadable characters; they were written as “�”.",
                        &[("enc", enc.name()), ("size", &human_bytes(f.stats.bytes_out)), ("n", &f.stats.count.to_string())],
                    ),
                    WriteKind::Transcode(enc) if lossy => super::i18n::trf(
                        "Saved as {enc} ({size}). {n} characters do not exist in {enc} and were written as “?”.",
                        &[("enc", enc.name()), ("size", &human_bytes(f.stats.bytes_out)), ("n", &f.stats.count.to_string())],
                    ),
                    WriteKind::Transcode(enc) if quick => super::i18n::trf("Saved as {enc} ({size}).", &[("enc", enc.name()), ("size", &human_bytes(f.stats.bytes_out))]),
                    WriteKind::Transcode(enc) => super::i18n::trf("Saved as {enc} ({size}) in {secs}s.", &[("enc", enc.name()), ("size", &human_bytes(f.stats.bytes_out)), ("secs", &format!("{secs:.2}"))]),
                };
                // What went fine goes to the status bar and fades; a loss stays over the text.
                d.banner = None;
                if lossy {
                    self.announcement = Some(text.clone());
                    d.banner = Some(Banner::Info(text));
                } else if undo_limited {
                    notice = Some(format!(
                        "{text} {}",
                        tr("The oldest undo steps were dropped: they need too much memory.")
                    ));
                } else {
                    notice = Some(text);
                }
                if d.close_after_save {
                    close = Some(d.id);
                }
                super::watch(d, self.tx.clone(), waker);
            }
            Err((msg, reopened)) => {
                // Only on the file as it was: if another program wrote to it meanwhile, the
                // unedited text would be other bytes. The document then fails as when the file
                // cannot be reopened, and its last journal stays (see `journal_tick`).
                let reattached = reopened.and_then(|o| {
                    if d.rebind(o.source, f.opened, waker.clone()) {
                        Ok(())
                    } else {
                        Err(tr("The file changed on disk.").to_string())
                    }
                });
                match reattached {
                    Ok(()) => {}
                    // Text that is all typed (an untitled document) needs no file: it stays
                    // editable, so the user can save it somewhere else.
                    Err(_) if d.buf.pieces().all(|p| p.buf == verilume::text::Buf::Add) => {
                        d.state = DocState::Ready;
                    }
                    Err(e) => d.state = DocState::Failed(format!("{msg}\n{e}")),
                }
                d.close_after_save = false;
                error = Some(msg);
                super::watch(d, self.tx.clone(), waker);
            }
        }
        if saved {
            self.journal_saved(f.doc);
        }
        if let Some(e) = error {
            self.error = Some(e);
        }
        if let Some(t) = notice {
            self.notify(t, None);
        }
        if let Some(id) = close {
            self.close_tab(id, true);
        }
    }

    pub(super) fn on_job_failed(&mut self, doc: u64, msg: Option<String>) {
        self.every_answered(doc, 0);
        self.pairs_disarmed(doc);
        if let Some(d) = self.docs.iter_mut().find(|d| d.id == doc) {
            // A write drops the tab's other jobs on its way to the disk swap, and each of them
            // answers with this. None of them is the write, whose own answer is still to come:
            // taking the save away here cleared the "Saving…" state while the file had not been
            // replaced, let an edit through onto text the swap had already dropped, and said
            // the disk was untouched a moment before something was written to it, and lost a
            // close that was waiting on the save.
            if !matches!(d.state, DocState::Finalizing(_)) {
                d.save_job = None;
                d.close_after_save = false;
                if msg.is_none() {
                    d.banner = Some(Banner::Info(
                        tr("Cancelled. The file on disk was not modified.").into(),
                    ));
                }
            }
        }
        if let Some(m) = msg {
            self.error = Some(m);
        }
    }

    // ------------------------------------------------------------------------------------------
    // Replace.

    /// What a replace over this tab needs, or nothing when the tab cannot take it: the matcher and
    /// the template as the search row currently reads, the range the block option set, and the
    /// tab's own number. Every replace starts here, so an option that row has one place to reach
    /// the engine from.
    fn replace_setup(&mut self) -> Option<(u64, Arc<Matcher>, Template, std::ops::Range<u64>)> {
        let d = self.docs.get_mut(self.active)?;
        if !d.is_ready() {
            return None;
        }
        if d.read_only {
            self.search.status = tr("Document is read-only").into();
            return None;
        }
        let m = match self.search.matcher(d.buf.codec) {
            Ok(m) => m,
            Err(e) => {
                self.search.status = e;
                return None;
            }
        };
        let tpl = Template::new(&self.search.replace_with, self.search.query.regex)
            .keeping_case(self.search.keep_case);
        let range = match d.scope_for(self.search.in_selection) {
            Some(w) => w,
            None => 0..d.buf.len(),
        };
        Some((d.id, m, tpl, range))
    }

    pub(super) fn replace_current(&mut self) {
        let Some((_, m, tpl, _)) = self.replace_setup() else {
            return;
        };
        let d = &mut self.docs[self.active];
        let (s, e) = d.selection();
        let is_match =
            s != e && verilume::search::matches_in_view(&d.buf, &m, s..e, 64).contains(&(s, e));
        if is_match && d.editable() {
            let snap = d.buf.snapshot();
            let bytes = tpl.expand(&snap, &m, s, e);
            drop(snap);
            d.edit(s..e, &bytes, super::document::EditKind::Other);
            // Stepping goes on from the caret the write left, which is the search's own doing and not
            // the person pointing somewhere new: a replace confined to a block stays in the block.
            d.keep_scope();
        }
        self.find_next(true);
    }

    pub(crate) fn replace_all(&mut self) {
        let Some((id, m, tpl, range)) = self.replace_setup() else {
            return;
        };
        self.replace_run(id, m, tpl, range);
    }

    /// The worker a Replace All runs on: the collect over one version of one document, and its two
    /// answers — an undoable batch of edits, or the on-disk rewrite that the confirm window then
    /// offers. Anything that has a matcher, a template and a range of bytes is the same run, so the
    /// list of pairs goes through here too. Whether a worker was asked is the answer, because a
    /// tab with a job on it takes no second one, and its window would wait for news that never
    /// arrives.
    pub(crate) fn replace_run(
        &mut self,
        id: u64,
        m: Arc<Matcher>,
        tpl: Template,
        range: std::ops::Range<u64>,
    ) -> bool {
        let Some(d) = self.docs.iter_mut().find(|d| d.id == id) else {
            return false;
        };
        if d.save_job.is_some() {
            return false;
        }
        let cancel = CancelToken::new();
        let progress = Progress::new(range.end - range.start);
        d.save_job = Some(SaveJob {
            cancel: cancel.clone(),
            progress: progress.clone(),
            label: tr("Counting matches").into(),
        });
        let snap = d.buf.snapshot();
        let version = d.version;
        // The limit is taken here rather than where the answer is read, so that the number the
        // confirm window quotes is the one this walk was measured against.
        let limit = self.settings.undo_threshold;
        let tx = self.tx.clone();
        let waker = self.waker.clone();
        jobs::spawn("replace-collect", move || {
            let msg = match replace::collect(
                &snap,
                &m,
                &tpl,
                range.clone(),
                limit,
                &cancel,
                Some(&progress),
            ) {
                Collected::Edits(edits) => {
                    let count = edits.len();
                    Msg::ReplaceBatch {
                        doc: id,
                        version,
                        batch: snap.build_batch(&edits),
                        count,
                    }
                }
                Collected::TooMany => Msg::ReplaceTooMany {
                    doc: id,
                    version,
                    matcher: m,
                    template: tpl,
                    range,
                    limit,
                },
                Collected::Cancelled => Msg::JobFailed { doc: id, msg: None },
            };
            let _ = tx.send(msg);
            waker();
        });
        true
    }

    /// Search → Replace all in every tab: the panel's pattern and replacement asked of every tab
    /// that takes edits, each through the same worker, guard and undo step that Replace All uses.
    /// The block of the Sel toggle belongs to the tab the person is standing on, so the run goes
    /// over every tab whole, which is what doing one cleanup to a dozen files at once means.
    pub(crate) fn replace_every_tab(&mut self) {
        if self.search.query.pattern.is_empty() {
            self.search.status = tr("Type what to find first.").into();
            return;
        }
        // Every matcher is compiled and every tab measured before a worker is asked, because a
        // pattern that cannot be read found on the third tab would leave the first two changed.
        let mut jobs = Vec::new();
        for i in 0..self.docs.len() {
            let d = &self.docs[i];
            if !d.editable() || !d.is_ready() || d.save_job.is_some() {
                continue;
            }
            match self.search.matcher(d.buf.codec) {
                Ok(m) => jobs.push((i, d.id, m)),
                Err(e) => {
                    self.search.status = e;
                    return;
                }
            }
        }
        if jobs.len() < 2 {
            self.notify(
                tr("Two tabs that take edits are needed to replace on every tab.").to_string(),
                None,
            );
            return;
        }
        self.replace_every = Some(ReplaceEvery {
            docs: jobs.iter().map(|(_, id, _)| *id).collect(),
            ..Default::default()
        });
        self.search.status = tr("Replacing on every tab…").into();
        let (with, regex, keep) = (
            self.search.replace_with.clone(),
            self.search.query.regex,
            self.search.keep_case,
        );
        for (i, id, m) in jobs {
            let len = self.docs[i].buf.len();
            let tpl = Template::new(&with, regex).keeping_case(keep);
            self.replace_run(id, m, tpl, 0..len);
        }
    }

    /// Takes one tab's answer to the on-every-tab run: the batch the tab gave, or nothing when the
    /// tab changed, was cancelled or went to the disk path on its own. The last answer closes the
    /// run with the count the tabs made between them.
    fn every_answered(&mut self, doc: u64, n: usize) {
        let Some(run) = &mut self.replace_every else {
            return;
        };
        let Some(pos) = run.docs.iter().position(|d| *d == doc) else {
            return;
        };
        run.docs.swap_remove(pos);
        run.hits += n;
        if n > 0 {
            run.tabs += 1;
        }
        if !run.docs.is_empty() {
            return;
        }
        let ReplaceEvery { hits, tabs, .. } = self.replace_every.take().unwrap_or_default();
        if hits == 0 {
            self.search.status = tr("No matches on any tab").into();
        } else {
            let msg = trf(
                "Replaced {n} matches on {m} tabs (Ctrl+Z on each tab takes its part back)",
                &[("n", &hits.to_string()), ("m", &tabs.to_string())],
            );
            self.notify(msg, None);
        }
    }

    pub(super) fn on_replace_batch(&mut self, doc: u64, version: u64, batch: Batch, count: usize) {
        let n = self.replace_batch(doc, version, batch, count);
        self.every_answered(doc, n);
        self.pairs_answered(doc, n);
    }

    /// The batch as it lands on its tab; the answer is the count the tab took, so the tab-wide run
    /// can add it up.
    fn replace_batch(&mut self, doc: u64, version: u64, batch: Batch, count: usize) -> usize {
        let Some(d) = self.docs.iter_mut().find(|d| d.id == doc) else {
            return 0;
        };
        d.save_job = None;
        if d.version != version || d.buf.add_len() != batch.add_len() {
            self.search.status = tr("Document changed during replace; nothing replaced").into();
            return 0;
        }
        if count == 0 {
            self.search.status = tr("No matches").into();
            return 0;
        }
        let (s, _) = d.selection();
        let before = d.buf.len();
        let swap = d.buf.apply_batch(batch);
        // A batch records no per-edit shifts, but a replace confined to the block put every one of
        // its matches inside it: the block keeps its start and its end moves by what they added.
        d.scope_grew(d.buf.len() as i64 - before as i64);
        d.record(swap, (s, s));
        // The caret a replace leaves behind is the search's own, not a place the person pointed at:
        // the block it was confined to stands, and stepping goes on inside it.
        d.keep_scope();
        self.search.status = trf(
            "Replaced {n} matches (undo with Ctrl+Z)",
            &[("n", &count.to_string())],
        );
        count
    }

    pub(super) fn on_replace_too_many(
        &mut self,
        doc: u64,
        version: u64,
        matcher: Arc<Matcher>,
        template: Template,
        range: std::ops::Range<u64>,
        limit: usize,
    ) {
        // The tab-wide count closes on this answer even though the tab's own work goes on through
        // the disk path, which keeps its own notice.
        self.every_answered(doc, 0);
        self.pairs_disarmed(doc);
        let Some(d) = self.docs.iter_mut().find(|d| d.id == doc) else {
            return;
        };
        d.save_job = None;
        if d.version != version {
            return;
        }
        if d.path.is_none() {
            self.error = Some(trf("More than {n} matches. Save the document to a file first; large replacements are streamed to disk.", &[("n", &limit.to_string())]));
            return;
        }
        self.pending_replace = Some(super::PendingReplace {
            doc,
            version,
            matcher,
            template,
            range,
        });
        self.confirm = Some(Confirm {
            title: tr("Replace All on disk").into(),
            message: format!(
                "{}{}",
                trf(
                    "More than {n} matches. Replace All will stream the result to a new file and atomically replace “{file}”. Undo will not be available.",
                    &[("n", &limit.to_string()), ("file", &d.title)]
                ),
                if d.is_modified() { tr(" Your unsaved edits are included.") } else { "" }
            ),
            action: ConfirmAction::ReplaceOnDisk { doc },
            checkbox: Some((tr("Keep a backup (.bak)").into(), true)),
        });
    }

    pub(crate) fn replace_on_disk(&mut self, doc: u64, backup: bool) {
        let Some(super::PendingReplace {
            doc: id,
            version,
            matcher,
            template,
            range,
        }) = self.pending_replace.take()
        else {
            return;
        };
        if id != doc {
            return;
        }
        let Some(d) = self.docs.iter().find(|d| d.id == doc) else {
            return;
        };
        // The range is offsets into the text as it was when the question was asked.
        if d.version != version {
            self.search.status = tr("Document changed during replace; nothing replaced").into();
            return;
        }
        let Some(path) = d.path.clone() else {
            return;
        };
        self.start_write(
            doc,
            path,
            WriteSpec::Replace {
                matcher,
                template,
                range,
            },
            backup,
        );
    }

    pub(super) fn replace_preview(&mut self) {
        let Some((id, m, tpl, range)) = self.replace_setup() else {
            return;
        };
        // One preview at a time: the one running (a slow regex over a huge file can take a
        // while) is not wanted any more.
        self.cancel_preview();
        self.preview_seq += 1;
        let d = &self.docs[self.active];
        let (snap, version, seq, cancel) = (
            d.buf.snapshot(),
            d.version,
            self.preview_seq,
            CancelToken::new(),
        );
        self.preview_job = Some(PreviewJob {
            seq,
            doc: id,
            version,
            query: self.search.query.clone(),
            with: self.search.replace_with.clone(),
            keep: self.search.keep_case,
            cancel: cancel.clone(),
        });
        let tx = self.tx.clone();
        let waker = self.waker.clone();
        jobs::spawn("replace-preview", move || {
            let items = replace::preview(&snap, &m, &tpl, range, 200, &cancel);
            if cancel.is_cancelled() {
                return;
            }
            let lines = items
                .iter()
                .map(|(off, _, _)| snap.line_of(*off).0 + 1)
                .collect();
            let _ = tx.send(Msg::Preview {
                doc: id,
                version,
                seq,
                items,
                lines,
            });
            waker();
        });
    }

    fn cancel_preview(&mut self) {
        if let Some(j) = self.preview_job.take() {
            j.cancel.cancel();
        }
    }

    /// Stops the preview running when it is no longer wanted: its document was closed or
    /// changed, or the search or the replacement or the case option was edited (every frame).
    pub(super) fn preview_tick(&mut self) {
        let Some(j) = &self.preview_job else {
            return;
        };
        let wanted = self
            .docs
            .iter()
            .any(|d| d.id == j.doc && d.version == j.version)
            && j.query == self.search.query
            && j.with == self.search.replace_with
            && j.keep == self.search.keep_case;
        if !wanted {
            self.cancel_preview();
        }
    }

    /// Shows a preview that is the latest one started, for its document as it still is; an
    /// older one arriving late is dropped.
    pub(super) fn on_preview(
        &mut self,
        doc: u64,
        version: u64,
        seq: u64,
        items: Vec<(u64, String, String)>,
        lines: Vec<u64>,
    ) {
        if self.preview_job.as_ref().map(|j| j.seq) != Some(seq) {
            return;
        }
        self.preview_job = None;
        if self
            .docs
            .iter()
            .any(|d| d.id == doc && d.version == version)
        {
            self.preview = Some((doc, items, lines));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A save in another encoding converts line breaks as the document's choices say, the
    /// lone-CR one included.
    #[test]
    fn save_in_another_encoding_keeps_the_line_break_choices() {
        let mut d = super::super::document::Document::loading(1, PathBuf::from("t.txt"));
        d.eol_on_save = Some(LineEnding::CrLf);
        d.eol_lone_cr = true;
        assert!(matches!(
            save_spec(&d, Some((Encoding::Utf16Le, true))),
            WriteSpec::Transcode {
                enc: Encoding::Utf16Le,
                bom: true,
                eol: Some((LineEnding::CrLf, true)),
            }
        ));
        assert!(matches!(
            save_spec(&d, None),
            WriteSpec::Eol(LineEnding::CrLf, true)
        ));
        d.eol_on_save = None;
        assert!(matches!(
            save_spec(&d, Some((Encoding::Utf8, false))),
            WriteSpec::Transcode { eol: None, .. }
        ));
    }

    use crate::app::document::{Document, EditKind};

    /// Saves "HELLO world" over a file of "hello world" where the final replace fails (the
    /// temporary file is gone), after `appended` was written to the file by another program.
    /// Gives the document's state, its text when it has one, and its typed bytes.
    fn failed_save(appended: &str) -> (DocState, Option<Vec<u8>>, Vec<u8>) {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("a.txt");
        std::fs::write(&path, "hello world\n").unwrap();
        let mut app = crate::app::test_app();
        let o = open_worker(&path, None, file::OpenMode::Auto).unwrap();
        let mut d = Document::loading(99, o.path.clone());
        d.install(o.source, o.detected, None, app.waker.clone());
        d.edit(0..5, b"HELLO", EditKind::Other);
        app.docs.push(d);
        if !appended.is_empty() {
            use std::io::Write;
            let mut f = std::fs::File::options().append(true).open(&path).unwrap();
            f.write_all(appended.as_bytes()).unwrap();
        }
        app.on_temp_written(TempWritten {
            doc: 99,
            temp: dir.path().join("gone.tmp"),
            target: path.clone(),
            backup: false,
            prefix: None,
            stats: ReplaceStats::default(),
            kind: WriteKind::Save,
            elapsed: Duration::ZERO,
            history: None,
        });
        let deadline = Instant::now() + Duration::from_secs(30);
        loop {
            app.poll_messages();
            let d = app.docs.iter().find(|d| d.id == 99).unwrap();
            if !matches!(d.state, DocState::Finalizing(_)) {
                break;
            }
            assert!(Instant::now() < deadline, "the save did not end");
            std::thread::sleep(Duration::from_millis(5));
        }
        let d = app.docs.iter().find(|d| d.id == 99).unwrap();
        let snap = d.buf.snapshot();
        let text = d
            .is_ready()
            .then(|| snap.read(0..snap.len()).unwrap().to_vec());
        let mut add = Vec::new();
        d.buf.copy_add_bytes(0, d.buf.add_len(), &mut add);
        (d.state.clone(), text, add)
    }

    /// Runs a started save to its end.
    fn finish_save(app: &mut VerilumeApp) {
        let deadline = Instant::now() + Duration::from_secs(30);
        while app.docs[app.active].save_job.is_some() {
            app.poll_messages();
            assert!(Instant::now() < deadline, "the save did not end");
            std::thread::sleep(Duration::from_millis(5));
        }
        assert!(app.error.is_none(), "{:?}", app.error);
    }

    /// Cut everything, save, undo: the text is back and the file on disk is not touched; redo
    /// goes back to what was saved. Typing right after a save is a step of its own.
    #[test]
    fn undo_goes_back_past_a_save() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("a.txt");
        std::fs::write(&path, "one\r\ntwo\r\n").unwrap();
        let mut app = crate::app::test_app();
        let o = open_worker(&path, None, verilume::file::OpenMode::Auto).unwrap();
        let mut d = Document::loading(98, path.clone());
        d.install(o.source, o.detected, None, app.waker.clone());
        app.docs.push(d);
        app.active = app.docs.len() - 1;
        let text = |app: &VerilumeApp| {
            let snap = app.docs[app.active].buf.snapshot();
            let t = snap.read(0..snap.len()).unwrap().to_vec();
            String::from_utf8(t).unwrap()
        };
        let i = app.active;

        app.docs[i].select(0, 10);
        app.docs[i].delete_selection();
        app.save(false);
        finish_save(&mut app);
        assert_eq!(std::fs::read(&path).unwrap(), b"");
        assert!(!app.docs[i].is_modified());

        app.docs[i].undo();
        assert_eq!(text(&app), "one\r\ntwo\r\n");
        assert!(app.docs[i].is_modified());
        assert_eq!(app.docs[i].line_ending, LineEnding::CrLf);
        assert_eq!(app.docs[i].selection(), (0, 10));
        assert_eq!(std::fs::read(&path).unwrap(), b"");
        app.docs[i].redo();
        assert_eq!(text(&app), "");
        assert!(!app.docs[i].is_modified());

        app.docs[i].insert_text("a");
        app.save(false);
        finish_save(&mut app);
        app.docs[i].insert_text("b");
        app.docs[i].undo();
        assert_eq!(text(&app), "a");
        assert!(!app.docs[i].is_modified());
        app.docs[i].undo();
        app.docs[i].undo();
        assert_eq!(text(&app), "one\r\ntwo\r\n");
        // The text back on disk.
        app.save(false);
        finish_save(&mut app);
        assert_eq!(std::fs::read(&path).unwrap(), b"one\r\ntwo\r\n");
    }

    #[test]
    fn a_failed_save_puts_the_edits_back_on_the_file_as_it_was() {
        let (state, text, _) = failed_save("");
        assert_eq!(state, DocState::Ready);
        assert_eq!(text.as_deref(), Some(&b"HELLO world\n"[..]));
    }

    /// The edits are offsets into the file as it was opened: over a file another program wrote
    /// to meanwhile they would show (and save) other bytes, so they are not put back on it.
    #[test]
    fn a_failed_save_does_not_put_the_edits_on_a_file_that_changed() {
        let (state, text, typed) = failed_save("written by another program\n");
        assert!(matches!(state, DocState::Failed(_)), "{state:?} {text:?}");
        // The typed text is still there, for the journal.
        assert_eq!(typed, b"HELLO");
    }

    /// The swap on disk drops the tab's background jobs, and each of them answers with the same
    /// message a cancelled save gives. Taking the save away at that moment left the tab looking
    /// idle while its file had not been replaced yet, open to an edit onto text the swap had
    /// already released, and with a close-after-save nobody was going to carry out.
    #[test]
    fn a_cancelled_side_job_leaves_a_saving_tab_saving() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("a.txt");
        std::fs::write(&path, "hello world\n").unwrap();
        let mut app = crate::app::test_app();
        let o = open_worker(&path, None, file::OpenMode::Auto).unwrap();
        let mut d = Document::loading(97, o.path.clone());
        d.install(o.source, o.detected, None, app.waker.clone());
        d.edit(0..5, b"HELLO", EditKind::Other);
        d.close_after_save = true;
        app.docs.push(d);
        app.active = app.docs.len() - 1;
        // Holding a window of the old file keeps the swap waiting for it, which is the moment this
        // is about: the write is done and the file is not yet replaced.
        let hold = app.docs[app.active].buf.snapshot();
        app.start_write(97, path.clone(), WriteSpec::Identity, false);
        let deadline = Instant::now() + Duration::from_secs(30);
        loop {
            app.poll_messages();
            let d = app.docs.iter().find(|x| x.id == 97).unwrap();
            if matches!(d.state, DocState::Finalizing(_)) {
                break;
            }
            assert!(Instant::now() < deadline, "the swap did not start");
            std::thread::sleep(Duration::from_millis(5));
        }
        app.on_job_failed(97, None);
        let d = app.docs.iter().find(|x| x.id == 97).unwrap();
        assert!(d.save_job.is_some(), "the stray cancel ended the save");
        assert!(
            d.close_after_save,
            "the close waiting on the save was dropped"
        );
        assert!(
            !matches!(d.banner, Some(Banner::Info(_))),
            "the tab said the disk was untouched mid-swap"
        );
        drop(hold);
        let deadline = Instant::now() + Duration::from_secs(30);
        while app.docs.iter().any(|x| x.id == 97) {
            app.poll_messages();
            assert!(Instant::now() < deadline, "the save did not end");
            std::thread::sleep(Duration::from_millis(5));
        }
        assert!(app.error.is_none(), "{:?}", app.error);
        assert_eq!(std::fs::read(&path).unwrap(), b"HELLO world\n");
    }

    /// A document on `path` with `edit` typed over it, in an app of its own.
    fn typed_doc(
        path: &std::path::Path,
        range: std::ops::Range<usize>,
        edit: &str,
    ) -> (u64, VerilumeApp) {
        let mut app = crate::app::test_app();
        let o = open_worker(path, None, file::OpenMode::Auto).unwrap();
        let mut d = Document::loading(5, o.path.clone());
        d.install(o.source, o.detected, None, app.waker.clone());
        d.edit(
            range.start as u64..range.end as u64,
            edit.as_bytes(),
            EditKind::Other,
        );
        let id = d.id;
        app.docs.push(d);
        (id, app)
    }

    /// Writes over the file at `path` in place, keeping both its length and its change time, which
    /// is how an edit hides from everything but the witnessed bytes: a record corrected in place, a
    /// copy of the same size, a `touch -r`.
    fn rewrite_in_place(path: &std::path::Path, off: u64, body: &[u8]) {
        use std::io::{Seek, SeekFrom, Write};
        let then = std::fs::metadata(path).unwrap().modified().unwrap();
        let mut f = std::fs::OpenOptions::new().write(true).open(path).unwrap();
        f.seek(SeekFrom::Start(off)).unwrap();
        f.write_all(body).unwrap();
        f.sync_all().unwrap();
        drop(f);
        let f = std::fs::OpenOptions::new().write(true).open(path).unwrap();
        f.set_modified(then).unwrap();
        drop(f);
        let m = std::fs::metadata(path).unwrap();
        assert_eq!(
            m.modified().unwrap(),
            then,
            "the edit left no trace in the time"
        );
    }

    /// Waits for the document's write to end.
    fn finish_write(app: &mut VerilumeApp, id: u64) {
        let deadline = Instant::now() + Duration::from_secs(30);
        loop {
            app.poll_messages();
            let d = app.docs.iter().find(|d| d.id == id).unwrap();
            if d.save_job.is_none() && d.is_ready() {
                return;
            }
            assert!(Instant::now() < deadline, "the save did not end");
            std::thread::sleep(Duration::from_millis(5));
        }
    }

    /// The gate in front of every write, on the case nothing else could see: the file was changed
    /// in place while both its length and its change time stayed. Cancelling leaves the other
    /// program's bytes; answering writes the window's text, which is the whole point of asking.
    #[test]
    fn a_write_over_a_quietly_rewritten_file_asks_first() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("quiet.txt");
        std::fs::write(&path, "hello world\n").unwrap();
        let (id, mut app) = typed_doc(&path, 0..5, "HELLO");
        rewrite_in_place(&path, 6, b"WORLD");
        // The document's own spelling of the file (an opened path is canonicalised, which on macOS
        // is not the string a temporary directory hands out).
        let target = app
            .docs
            .iter()
            .find(|d| d.id == id)
            .unwrap()
            .path
            .clone()
            .unwrap();
        app.start_write(id, target.clone(), WriteSpec::Identity, false);
        let c = app
            .confirm
            .take()
            .expect("a file changed in place is asked about, not written over");
        assert_eq!(c.title, tr("File changed on disk"));
        assert!(
            c.message.contains("changed on disk after it was opened"),
            "{}",
            c.message
        );
        assert!(
            matches!(c.action, super::ConfirmAction::WriteOverChanged { .. }),
            "the question carries its own write"
        );
        app.apply_confirm(&egui::Context::default(), 0, c);
        assert_eq!(
            std::fs::read_to_string(&target).unwrap(),
            "hello WORLD\n",
            "refusing touches nothing"
        );
        app.start_write(id, target.clone(), WriteSpec::Identity, false);
        let c = app.confirm.take().expect("asking again, the file is same");
        app.apply_confirm(&egui::Context::default(), 1, c);
        finish_write(&mut app, id);
        assert_eq!(std::fs::read_to_string(&target).unwrap(), "HELLO WORLD\n");
    }

    /// Once a copy of a columnar file's rows is saved as the person's own file, the read-only
    /// boundary of the copy is gone: the new tab edits and saves where it now lives.
    #[test]
    fn saving_a_copy_as_a_file_ends_its_read_only_boundary() {
        let dir = tempfile::tempdir().unwrap();
        let copy = dir.path().join("copy.tmp");
        let target = dir.path().join("sales.csv");
        std::fs::write(&copy, "id,city\n0,Tashkent\n").unwrap();
        let mut app = crate::app::test_app();
        let o = open_worker(&copy, None, file::OpenMode::Auto).unwrap();
        let mut d = Document::loading(97, o.path.clone());
        d.install(o.source, o.detected, None, app.waker.clone());
        d.temporary = true;
        d.read_only = true;
        d.columnar = Some(verilume::columnar::Kind::Parquet);
        d.columnar_part = true;
        d.unpacked_from = Some(dir.path().join("sales.parquet"));
        assert_eq!(
            d.read_only_reason(),
            Some(super::super::document::ReadOnlyReason::ColumnarCopy)
        );
        app.docs.push(d);
        app.active = app.docs.len() - 1;
        app.start_write(97, target.clone(), WriteSpec::Identity, false);
        finish_write(&mut app, 97);
        let d = app.docs.iter().find(|x| x.id == 97).unwrap();
        assert!(app.error.is_none(), "{:?}", app.error);
        assert_eq!(
            std::fs::read_to_string(&target).unwrap(),
            "id,city\n0,Tashkent\n"
        );
        assert!(!d.temporary);
        assert!(d.columnar.is_none());
        assert!(!d.columnar_part);
        assert!(!d.read_only);
        assert!(d.unpacked_from.is_none());
        assert_eq!(d.read_only_reason(), None);
    }

    /// An app whose document is "one two one" with Replace "one" → `with` filled in.
    fn preview_app(with: &str) -> VerilumeApp {
        let mut app = crate::app::test_app();
        let d = &mut app.docs[app.active];
        d.edit(0..0, b"one two one\n", EditKind::Other);
        app.search.query.pattern = "one".into();
        app.search.replace_with = with.into();
        app
    }

    fn preview_token(app: &VerilumeApp) -> CancelToken {
        app.preview_job.as_ref().unwrap().cancel.clone()
    }

    /// Polls for 200 ms, and until no preview is running.
    fn settle_previews(app: &mut VerilumeApp) {
        let start = Instant::now();
        while start.elapsed() < Duration::from_millis(200)
            || (app.preview_job.is_some() && start.elapsed() < Duration::from_secs(30))
        {
            app.poll_messages();
            std::thread::sleep(Duration::from_millis(5));
        }
    }

    #[test]
    fn a_new_replace_preview_cancels_the_running_one_and_drops_its_result() {
        let mut app = preview_app("1");
        app.replace_preview();
        let (first, first_seq) = (preview_token(&app), app.preview_seq);
        app.search.replace_with = "uno".into();
        app.replace_preview();
        assert!(first.is_cancelled());
        // What the first one found before it saw the cancel arrives late, after the second.
        let d = &app.docs[app.active];
        let late = Msg::Preview {
            doc: d.id,
            version: d.version,
            seq: first_seq,
            items: vec![(0, "one".into(), "1".into())],
            lines: vec![1],
        };
        settle_previews(&mut app);
        app.tx.send(late).unwrap();
        settle_previews(&mut app);
        let (_, items, _) = app.preview.as_ref().expect("no preview");
        let after: Vec<&str> = items.iter().map(|i| i.2.as_str()).collect();
        assert_eq!(after, ["uno", "uno"]);
    }

    #[test]
    fn a_running_replace_preview_stops_when_it_is_no_longer_wanted() {
        let mut app = preview_app("1");
        // The search changes.
        app.replace_preview();
        let token = preview_token(&app);
        app.search.query.pattern = "two".into();
        app.preview_tick();
        assert!(token.is_cancelled());
        // The replacement changes.
        app.replace_preview();
        let token = preview_token(&app);
        app.search.replace_with = "2".into();
        app.preview_tick();
        assert!(token.is_cancelled());
        // The document changes.
        app.replace_preview();
        let token = preview_token(&app);
        app.docs[app.active].edit(0..0, b"x", EditKind::Other);
        app.preview_tick();
        assert!(token.is_cancelled());
        // The document closes.
        app.replace_preview();
        let token = preview_token(&app);
        let doc = app.docs[app.active].id;
        app.close_tab(doc, true);
        app.preview_tick();
        assert!(token.is_cancelled());
        // None of them shows up.
        settle_previews(&mut app);
        assert!(app.preview.is_none());
    }

    /// Replace All on disk is asked about, then the document is edited (the find window is a
    /// window of its own, which the question does not cover): yes writes nothing, as the range
    /// points into the text as it was.
    #[test]
    fn replace_on_disk_writes_nothing_after_an_edit_under_its_question() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("a.txt");
        std::fs::write(&path, "one two one\n").unwrap();
        let ask = |edit: bool| {
            let mut app = preview_app("uno");
            let d = &mut app.docs[app.active];
            d.path = Some(path.clone());
            // The file on disk is the one the text points into, so the write answers the
            // question this test is not about (a stale file asks before it writes anything).
            let src = Source::open(&path, file::OpenMode::Auto).unwrap();
            d.opened = FileStamp::of(&src);
            let version = d.version;
            let limit = app.settings.undo_threshold;
            let (id, m, tpl, range) = app.replace_setup().unwrap();
            app.on_replace_too_many(id, version, m, tpl, range, limit);
            assert!(app.test_has_confirm());
            if edit {
                let d = &mut app.docs[app.active];
                d.edit(0..3, b"three", EditKind::Other);
            }
            app.replace_on_disk(id, false);
            app
        };
        // Without the edit the write starts.
        let app = ask(false);
        assert!(app.docs[app.active].save_job.is_some());
        let app = ask(true);
        assert!(app.docs[app.active].save_job.is_none());
        assert_eq!(
            app.search.status,
            tr("Document changed during replace; nothing replaced")
        );
    }

    fn input_rule_fixture(name: &str) -> Vec<u8> {
        let path = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("testdata/input-rules")
            .join(name);
        std::fs::read(&path).unwrap_or_else(|e| panic!("read {}: {e}", path.display()))
    }

    /// The byte runs of `bytes` that are not valid UTF-8, as half-open ranges.
    fn invalid_runs(bytes: &[u8]) -> Vec<std::ops::Range<usize>> {
        let mut runs = Vec::new();
        let mut at = 0usize;
        for chunk in bytes.utf8_chunks() {
            at += chunk.valid().len();
            if !chunk.invalid().is_empty() {
                let len = chunk.invalid().len();
                runs.push(at..at + len);
                at += len;
            }
        }
        runs
    }

    fn digest(bytes: &[u8]) -> String {
        use sha2::{Digest, Sha256};
        Sha256::digest(bytes)
            .iter()
            .map(|b| format!("{b:02x}"))
            .collect()
    }

    /// Whether the file holds a literal U+FFFD, the replacement character the view draws for
    /// bytes that make no character. The fixtures hold none, so any appearance is a write-side
    /// loss.
    fn has_replacement_character(bytes: &[u8]) -> bool {
        bytes.windows(3).any(|w| w == [0xEF, 0xBF, 0xBD])
    }

    /// Opens a copy of `name` from `testdata/input-rules/` in a fresh app.
    fn open_fixture_in_app(app: &mut VerilumeApp, name: &str) -> (tempfile::TempDir, PathBuf, u64) {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join(name);
        std::fs::write(&path, input_rule_fixture(name)).unwrap();
        let o = open_worker(&path, None, file::OpenMode::Auto).unwrap();
        let id = 50_000 + app.docs.len() as u64;
        let mut d = Document::loading(id, path.clone());
        d.install(o.source, o.detected, None, app.waker.clone());
        app.docs.push(d);
        app.active = app.docs.len() - 1;
        (dir, path, id)
    }

    /// A run of bytes in the fixture far from every invalid run: the ASCII word "valid" in the
    /// valid line that is farthest from them. Returns its range and the distance to the nearest
    /// invalid byte.
    fn edit_far_from_runs(
        bytes: &[u8],
        runs: &[std::ops::Range<usize>],
    ) -> (std::ops::Range<usize>, usize) {
        let needle = b"valid";
        let mut best: Option<(std::ops::Range<usize>, usize)> = None;
        let mut at = 0usize;
        while let Some(i) = bytes[at..].windows(needle.len()).position(|w| w == needle) {
            let start = at + i;
            let end = start + needle.len();
            let distance = runs
                .iter()
                .map(|r| {
                    if r.end <= start {
                        start - r.end
                    } else {
                        r.start.saturating_sub(end)
                    }
                })
                .min()
                .unwrap_or(usize::MAX);
            if best.as_ref().is_none_or(|(_, d)| distance > *d) {
                best = Some((start..end, distance));
            }
            at = end;
        }
        let found = best.expect("the fixture holds a valid word");
        assert!(
            found.1 >= 32,
            "no edit site far from the invalid runs: {}",
            found.1
        );
        found
    }

    fn disk_runs_unchanged(
        disk: &[u8],
        original: &[u8],
        runs: &[std::ops::Range<usize>],
        edit: &std::ops::Range<usize>,
        replacement_len: usize,
    ) {
        let shift = replacement_len as isize - (edit.end - edit.start) as isize;
        for run in runs {
            let moved = if run.start >= edit.end {
                ((run.start as isize) + shift) as usize
            } else {
                run.start
            };
            let expected = &original[run.clone()];
            let got = &disk[moved..moved + expected.len()];
            assert_eq!(
                digest(got),
                digest(expected),
                "the invalid run at {run:?} moved to {moved} and changed"
            );
        }
        assert!(
            !has_replacement_character(disk),
            "a U+FFFD reached the file"
        );
    }

    /// Undecodable byte runs survive editing elsewhere and saving byte-for-byte; undoing that
    /// save carries the same runs back over the next write, never as U+FFFD.
    #[test]
    fn undecodable_runs_survive_edits_saves_and_undo() {
        for name in ["invalid-start.txt", "invalid-middle.txt", "invalid-end.txt"] {
            let original = input_rule_fixture(name);
            let runs = invalid_runs(&original);
            assert!(!runs.is_empty(), "{name} has no invalid run");
            let (edit, distance) = edit_far_from_runs(&original, &runs);
            assert!(distance >= 32, "{name}: {distance}");
            let mut app = crate::app::test_app();
            let (_dir, path, _id) = open_fixture_in_app(&mut app, name);
            let replacement = b"EDITED LINE";
            app.docs[app.active].edit(
                edit.start as u64..edit.end as u64,
                replacement,
                EditKind::Other,
            );
            app.save(false);
            finish_save(&mut app);
            let disk = std::fs::read(&path).unwrap();
            assert!(
                disk.windows(replacement.len()).any(|w| w == replacement),
                "{name}: the edited text did not reach the file"
            );
            disk_runs_unchanged(&disk, &original, &runs, &edit, replacement.len());
            assert_eq!(
                disk.len(),
                original.len() - (edit.end - edit.start) + replacement.len()
            );

            // Undo the unrelated edit after the save and write again: the file returns to the
            // original bytes, invalid runs included.
            app.docs[app.active].undo();
            assert_eq!(
                app.docs[app.active]
                    .buf
                    .read(0..app.docs[app.active].buf.len())
                    .unwrap()
                    .to_vec(),
                original,
                "{name}: undo did not return the original text"
            );
            app.save(false);
            finish_save(&mut app);
            let back = std::fs::read(&path).unwrap();
            assert_eq!(back, original, "{name}: the reverted file differs");
            assert!(!has_replacement_character(&back), "{name}: U+FFFD on disk");
        }
    }

    fn wait_ready(app: &mut VerilumeApp, want_enc: Option<Encoding>) {
        let deadline = Instant::now() + Duration::from_secs(30);
        loop {
            app.poll_messages();
            let d = &app.docs[app.active];
            if d.is_ready() && !d.reloading && want_enc.is_none_or(|enc| d.buf.codec.enc == enc) {
                break;
            }
            assert!(Instant::now() < deadline, "the re-read did not end");
            std::thread::sleep(Duration::from_millis(5));
        }
    }

    /// Changing the encoding view re-reads the same file without writing it; editing far from
    /// the invalid runs and saving from that view still preserves their bytes and writes no
    /// U+FFFD. A reload then reads the same bytes back.
    #[test]
    fn encoding_view_change_and_reload_preserve_invalid_runs() {
        for name in ["invalid-start.txt", "invalid-middle.txt", "invalid-end.txt"] {
            let original = input_rule_fixture(name);
            let runs = invalid_runs(&original);
            let (edit, _) = edit_far_from_runs(&original, &runs);
            let mut app = crate::app::test_app();
            let (_dir, path, _id) = open_fixture_in_app(&mut app, name);
            let before = std::fs::read(&path).unwrap();

            // Changing the encoding view is a re-read: the file is not written.
            app.test_reopen_with(Some(Encoding::Latin1));
            wait_ready(&mut app, Some(Encoding::Latin1));
            assert_eq!(
                std::fs::read(&path).unwrap(),
                before,
                "{name}: view change wrote"
            );
            let viewed = app.docs[app.active]
                .buf
                .read(0..app.docs[app.active].buf.len())
                .unwrap()
                .to_vec();
            assert_eq!(
                viewed, original,
                "{name}: the view changed the bytes it holds"
            );
            assert!(!has_replacement_character(&std::fs::read(&path).unwrap()));

            // Editing and saving under that view keep the original bytes elsewhere.
            let replacement = b"EDITED IN LATIN1";
            app.docs[app.active].edit(
                edit.start as u64..edit.end as u64,
                replacement,
                EditKind::Other,
            );
            app.save(false);
            finish_save(&mut app);
            let saved = std::fs::read(&path).unwrap();
            disk_runs_unchanged(&saved, &original, &runs, &edit, replacement.len());

            // Reload reads the saved bytes back as they are.
            crate::app::reload(&mut app.docs[app.active], &app.tx, &app.waker, false);
            let deadline = Instant::now() + Duration::from_secs(30);
            loop {
                app.poll_messages();
                let d = &app.docs[app.active];
                if d.is_ready() && !d.reloading && d.buf.codec.enc == Encoding::Latin1 {
                    break;
                }
                assert!(Instant::now() < deadline, "{name}: reload did not end");
                std::thread::sleep(Duration::from_millis(5));
            }
            let reloaded = app.docs[app.active]
                .buf
                .read(0..app.docs[app.active].buf.len())
                .unwrap()
                .to_vec();
            assert_eq!(reloaded, saved, "{name}: reload changed the bytes");
            assert!(!has_replacement_character(&reloaded));
        }
    }
}
