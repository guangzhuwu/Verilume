//! Background tasks that are not tied to a document's save slot (exports, splitting, column
//! statistics): each shows a progress bar with Cancel in the status bar, and a notice when done.

use std::fs::File;
use std::io::{self, BufWriter, Write};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};
use verilume::decompress::{guarded, Packer, SpaceGuard};

use verilume::jobs::{self, CancelToken, Progress};
use verilume::save;

use super::{Msg, VerilumeApp};
use crate::menus;

pub struct Task {
    pub id: u64,
    pub label: String,
    pub progress: Progress,
    pub cancel: CancelToken,
}

pub enum TaskOutcome {
    /// Finished; the message is shown as a notice, with an "Open" link when a file was written.
    Done {
        message: String,
        open: Option<PathBuf>,
    },
    Cancelled,
    Failed(String),
    /// Column statistics (document title, figures) for the stats window.
    Stats(Box<(String, verilume::csv::ColumnStats)>),
    /// Logs merged into a temporary file, to open as a document.
    Merged(Box<super::merge_logs::MergedLogs>),
    /// Rows per value of a column (document title, groups) for the groups window.
    Groups(Box<(String, verilume::csv::Groups)>),
    /// A temporary CSV (converted JSON Lines, filtered rows) to open read-only as a table.
    TempTable(Box<TempTable>),
    /// A temporary text file (the lines or matches of Find All) to open as a document to edit.
    TempText(Box<TempTable>),
    /// The fields of JSON records (document title, fields) for the fields window.
    JsonFields(Box<(String, verilume::json_fields::Fields)>),
    /// The fields of another JSON file, to compare the fields window's reading against.
    ShapeAgainst(Box<(String, verilume::json_fields::Fields)>),
    /// One run of the JSON findings window, or why it could not run.
    JsonFindings(Box<Result<super::json_findings_window::Run, String>>),
    /// Where a patch's hunks go, to apply to the document.
    Patch(Box<super::extras::PatchDone>),
    /// A remote file or web address downloaded into a temporary copy, to open.
    Remote(Box<super::remote::RemoteDone>),
    /// A command run on the text (Edit → Run command).
    Command(Box<super::run_command::CommandOutput>),
    /// A batch repair of the document's file: what it changed, and where its undo went.
    Repair(Box<super::repair_window::Run>),
    /// A walk of a campaign's ledgers: what its records files say now, and what patches were cut.
    Reconcile(Box<super::reconcile::Walk>),
    /// The changes a folder of ledgers recorded, one field of one record per row.
    Ledger(Box<super::ledger_window::Read>),
    /// A campaign run over every file of its ledgers: what it did to each one, file by file.
    CampaignWritten(Box<super::reconcile::Written>),
    /// The counted files of a folder the Replace in files window was shown, or why it has none.
    SweepFound(Box<super::replace_in_files::Found>),
    /// What a folder sweep wrote, including the run that was stopped before it finished.
    SweepWritten(Box<super::replace_in_files::Swept>),
    /// What two folders turned out not to agree about.
    Folders(Box<super::folder_compare::Done>),
    /// Which names of one folder turned out to hold the same bytes.
    Dupes(Box<super::duplicates::Done>),
    /// A paste of files and folders into a folder: what it did, and which tabs and listings the
    /// side bar still owes their new places.
    FileJob(Box<super::file_ops::FileJob>),
    /// A zip archive the side bar's Compress wrote, and the notice saying how large it is.
    Compressed {
        archive: PathBuf,
        message: String,
    },
    /// A batch of names written to a folder by Rename All or by its undo: which names the folder
    /// took, which one it refused, and which tabs the run closed on the way.
    Renamed(Box<super::rename_all::Renaming>),
    /// The rows a workspace manifest turned into, or the fresh manifest the window just wrote.
    Workspace(Box<super::workspace_window::Loaded>),
    /// What an audit of the whole manifest, or of the chosen rows, came back with.
    WorkspaceAudit(Box<super::workspace_audit::Audited>),
    /// What searching the manifest's own files came back with, grouped by file.
    WorkspaceSearch(Box<super::workspace_search::Found>),
    /// One workshop scan, preview or apply run, or why it could not run.
    Workshop(Box<super::repair_workshop::Done>),
}

pub struct TempTable {
    pub path: PathBuf,
    pub title: String,
    pub message: String,
}

/// A short message in the status bar that disappears after a while.
pub struct Notice {
    pub text: String,
    pub open: Option<PathBuf>,
    pub at: Instant,
}

pub const NOTICE_TIME: Duration = Duration::from_secs(12);

/// The least width a notice's text is cut to in the status bar.
const MIN_NOTICE: f32 = 48.0;

/// Streams into a temp file next to `target` and moves it into place when `write` succeeds;
/// a `.gz`, `.zst`, `.xz` or `.bz2` target is compressed on the way. `write` returns the notice
/// text, or `None` when it was cancelled.
///
/// The writer is a [`SpaceGuard`], so an export of a table larger than the volume stops part way
/// with the room it left named, instead of filling the disk and taking the machine's own work with
/// it. The half file goes with the run.
pub fn write_via_temp(
    target: &Path,
    write: impl FnOnce(&mut Packer<SpaceGuard<BufWriter<&File>>>) -> io::Result<Option<String>>,
) -> TaskOutcome {
    let temp = save::temp_path_for(target);
    let file = match save::create_temp(&temp, target) {
        Ok(f) => f,
        Err(e) => return TaskOutcome::Failed(save::describe(&e, target)),
    };
    let kind = verilume::decompress::target_kind(target);
    let r = (|| {
        let mut w = Packer::new(
            guarded(&temp, BufWriter::with_capacity(8 << 20, &file)),
            kind,
        )?;
        let r = write(&mut w)?;
        // The end of the compressed stream must be written before the data is synced.
        let mut w = w.finish()?;
        w.flush()?;
        drop(w);
        // The bytes have to be on the disk before the name moves over the file they belong to.
        file.sync_all()?;
        Ok(r)
    })();
    drop(file);
    match r {
        Ok(Some(mut message)) => match save::finalize(&temp, target, false) {
            Ok(()) => {
                if let (Some(_), Ok(m)) = (kind, std::fs::metadata(target)) {
                    message.push(' ');
                    message.push_str(&super::i18n::trf(
                        "Compressed to {size}.",
                        &[("size", &verilume::jobs::human_bytes(m.len()))],
                    ));
                }
                TaskOutcome::Done {
                    message,
                    open: Some(target.to_path_buf()),
                }
            }
            Err(e) => TaskOutcome::Failed(e),
        },
        Ok(None) => {
            let _ = std::fs::remove_file(&temp);
            TaskOutcome::Cancelled
        }
        Err(e) => {
            let _ = std::fs::remove_file(&temp);
            TaskOutcome::Failed(save::describe(&e, target))
        }
    }
}

impl VerilumeApp {
    /// Runs `f` on a worker with its own progress and cancel button in the status bar, and says which
    /// task it is: a window that disabled its buttons for the run needs the id to know that the run it
    /// is waiting on is the one that ended, rather than some other one that finished first.
    pub(crate) fn spawn_task(
        &mut self,
        label: String,
        f: impl FnOnce(&Progress, &CancelToken) -> TaskOutcome + Send + 'static,
    ) -> u64 {
        self.next_task += 1;
        let id = self.next_task;
        let waker = self.waker.clone();
        let progress = Progress::default().with_waker(waker.clone());
        let cancel = CancelToken::new();
        let named = label.clone();
        self.tasks.push(Task {
            id,
            label,
            progress: progress.clone(),
            cancel: cancel.clone(),
        });
        let tx = self.tx.clone();
        jobs::spawn("task", move || {
            // A job that dies with a panic still has to answer. The status bar keeps its row until the
            // task reports, and the window that disabled its buttons waits on a thread that no longer
            // exists; an outcome saying so runs the cleanup a plain failure already runs.
            let outcome = match jobs::catch("task", || f(&progress, &cancel)) {
                Ok(outcome) => outcome,
                Err(msg) => TaskOutcome::Failed(super::i18n::trf(
                    "{task}: the job stopped with an error: {msg}",
                    &[("task", &named), ("msg", &msg)],
                )),
            };
            let _ = tx.send(Msg::TaskDone { id, outcome });
            waker();
        });
        id
    }

    pub(super) fn on_task_done(&mut self, id: u64, outcome: TaskOutcome) {
        let label = self
            .tasks
            .iter()
            .find(|t| t.id == id)
            .map(|t| t.label.clone())
            .unwrap_or_default();
        self.tasks.retain(|t| t.id != id);
        let cancelled_repair = self.repair.task == Some(id);
        let cancelled_workshop = self.workshop.task == Some(id);
        // A run that ended without an answer of its own still ended. Each of the windows below waits on
        // a worker the status bar can cancel, and a window that disabled its buttons for a run that was
        // cancelled would stay disabled with nothing left to enable it.
        if self.repair.task == Some(id) {
            self.repair.busy = None;
            self.repair.saving = false;
            self.repair.task = None;
        }
        if self.recon.task == Some(id) {
            self.recon.busy = false;
            self.recon.task = None;
        }
        if self.ledger.task == Some(id) {
            self.ledger.busy = false;
            self.ledger.task = None;
        }
        if self.repl.task == Some(id) {
            self.repl.busy = super::replace_in_files::Busy::Idle;
            self.repl.task = None;
        }
        if self.cmp.task == Some(id) {
            self.cmp.busy = false;
            self.cmp.task = None;
        }
        if self.dupes.task == Some(id) {
            self.dupes.busy = false;
            self.dupes.task = None;
        }
        if self.json_findings.task == Some(id) {
            self.json_findings.busy = false;
            self.json_findings.task = None;
        }
        if self.json_check.task == Some(id) {
            self.json_check.task = None;
        }
        if self.problems.task == Some(id) {
            self.problems.task = None;
        }
        if self.ws_win.task == Some(id) {
            self.ws_win.busy = false;
            self.ws_win.task = None;
            self.ws_win.search.running = false;
        }
        if self.print.task == Some(id) {
            self.print.busy = false;
            self.print.task = None;
        }
        if self.ren.task == Some(id) {
            self.ren.busy = None;
            self.ren.task = None;
        }
        if self.workshop.task == Some(id) {
            self.workshop.busy = None;
            self.workshop.saving = false;
            self.workshop.task = None;
        }
        if self.file_ops.busy == Some(id) {
            self.file_ops.busy = None;
        }
        match outcome {
            TaskOutcome::Done { message, open } => self.notify(message, open),
            TaskOutcome::Cancelled => {
                if cancelled_workshop || cancelled_repair {
                    let words = super::i18n::tr("Cancelled. The file on disk was not modified.")
                        .to_string();
                    if cancelled_workshop {
                        self.workshop.note = words.clone();
                    }
                    if cancelled_repair {
                        self.repair.note = words.clone();
                    }
                }
                self.notify(
                    super::i18n::trf("{task}: cancelled.", &[("task", &label)]),
                    None,
                )
            }
            TaskOutcome::Failed(e) => self.error = Some(e),
            TaskOutcome::Stats(s) => self.csv.stats = Some(*s),
            TaskOutcome::Merged(m) => self.on_merged(*m),
            TaskOutcome::TempTable(t) => self.open_temp_table(*t),
            TaskOutcome::TempText(t) => self.open_temp_text(*t),
            TaskOutcome::Command(o) => self.on_command_output(*o),
            TaskOutcome::Groups(g) => self.csv.groups = Some(*g),
            TaskOutcome::JsonFields(f) => self.on_json_fields(*f),
            TaskOutcome::ShapeAgainst(f) => self.on_shape_against(*f),
            TaskOutcome::JsonFindings(r) => self.on_json_findings_done(*r),
            TaskOutcome::Patch(p) => self.on_patch_done(*p),
            TaskOutcome::Remote(r) => self.open_remote_done(*r),
            TaskOutcome::Repair(r) => self.on_repair_done(*r),
            TaskOutcome::Reconcile(w) => self.on_reconcile_done(*w),
            TaskOutcome::Ledger(r) => self.on_ledger_done(*r),
            TaskOutcome::CampaignWritten(w) => self.on_campaign_written(*w),
            TaskOutcome::FileJob(j) => self.on_file_job(*j),
            TaskOutcome::Compressed { archive, message } => {
                if let Some(parent) = archive.parent() {
                    self.reread(parent);
                }
                self.notify(message, Some(archive));
            }
            TaskOutcome::Renamed(r) => self.on_renamed(*r),
            TaskOutcome::SweepFound(f) => self.on_sweep_found(*f),
            TaskOutcome::SweepWritten(s) => self.on_sweep_written(*s),
            TaskOutcome::Folders(d) => self.on_folders_done(*d),
            TaskOutcome::Dupes(d) => self.on_dupes_done(*d),
            TaskOutcome::Workspace(l) => self.on_workspace_done(*l),
            TaskOutcome::WorkspaceAudit(a) => self.on_audit_done(*a),
            TaskOutcome::WorkspaceSearch(f) => self.on_search_done(*f),
            TaskOutcome::Workshop(d) => self.on_workshop_done(*d),
        }
    }

    /// Opens a temporary CSV as a read-only table (deleted when its tab closes).
    fn open_temp_table(&mut self, t: TempTable) {
        self.open_path(t.path);
        if let Some(d) = self.docs.get_mut(self.active) {
            d.title = t.title;
            d.temporary = true;
            d.read_only = true;
            d.table = true;
        }
        self.notify(t.message, None);
    }

    /// Opens a temporary text file as a document to edit: Save means Save As, and the file is
    /// deleted when its tab closes.
    fn open_temp_text(&mut self, t: TempTable) {
        self.open_path(t.path);
        if let Some(d) = self.docs.get_mut(self.active) {
            d.title = t.title;
            d.temporary = true;
        }
        self.notify(t.message, None);
    }

    /// Runs `write` as a task into a new temporary file called `name`, then opens that file as
    /// a document titled `title` (see `open_temp_text`). `write` gives the notice to show at
    /// the end, or `None` when it was cancelled.
    pub(crate) fn spawn_new_tab(
        &mut self,
        label: String,
        name: &str,
        title: String,
        write: impl FnOnce(
                &mut SpaceGuard<BufWriter<File>>,
                &Progress,
                &CancelToken,
            ) -> io::Result<Option<String>>
            + Send
            + 'static,
    ) {
        let target = verilume::decompress::temp_file(name);
        self.spawn_task(label, move |progress, cancel| {
            let r = (|| {
                if let Some(dir) = target.parent() {
                    std::fs::create_dir_all(dir)?;
                }
                let mut w = verilume::decompress::create_guarded(&target, 8 << 20)?;
                let message = write(&mut w, progress, cancel)?;
                w.flush()?;
                Ok::<_, io::Error>(message)
            })();
            match r {
                Ok(Some(message)) => TaskOutcome::TempText(Box::new(TempTable {
                    path: target,
                    title,
                    message,
                })),
                Ok(None) => {
                    verilume::decompress::remove_temp(&target);
                    TaskOutcome::Cancelled
                }
                Err(e) => {
                    verilume::decompress::remove_temp(&target);
                    TaskOutcome::Failed(e.to_string())
                }
            }
        });
    }

    pub(crate) fn notify(&mut self, text: String, open: Option<PathBuf>) {
        self.announcement = Some(text.clone());
        self.notice = Some(Notice {
            text,
            open,
            at: Instant::now(),
        });
    }

    /// Progress bars of running tasks and the latest notice (right-to-left status bar layout).
    pub(super) fn tasks_status(&mut self, ui: &mut egui::Ui) {
        for t in &self.tasks {
            if ui.small_button(super::i18n::tr("Cancel")).clicked() {
                t.cancel.cancel();
            }
            let f = t.progress.fraction();
            ui.add(egui::ProgressBar::new(f).desired_width(160.0).text(format!(
                "{} {:.0}%",
                t.label,
                f * 100.0
            )));
            ui.separator();
        }
        let mut open = None;
        let mut reveal = None;
        let mut clear = false;
        if let Some(n) = &self.notice {
            if n.at.elapsed() > NOTICE_TIME {
                clear = true;
            } else {
                if ui.small_button("×").clicked() {
                    clear = true;
                }
                // Only the room the fields after it leave (measured last frame): a long notice
                // pushed them over the line and column on the left. Cut, it shows whole on hover.
                let gap = ui.spacing().item_spacing.x;
                let fields_w = self.status_seen.fields_w;
                let room = |ui: &egui::Ui| ui.available_width() - fields_w - 2.0 * gap;
                if let Some(p) = &n.open {
                    let labels = ["Show in folder", "Open"].map(super::i18n::tr);
                    let buttons_w: f32 = labels
                        .iter()
                        .map(|l| {
                            let font = egui::TextStyle::Body.resolve(ui.style());
                            let g = ui.painter().layout_no_wrap(
                                l.to_string(),
                                font,
                                egui::Color32::WHITE,
                            );
                            g.size().x + 2.0 * ui.spacing().button_padding.x + gap
                        })
                        .sum();
                    let (mut show, mut file) = (false, false);
                    if room(ui) >= buttons_w + MIN_NOTICE {
                        show = ui.small_button(labels[0]).clicked();
                        file = ui.small_button(labels[1]).clicked();
                    } else {
                        // A small window: the buttons, and the whole text, in a menu.
                        let more = egui::Button::new(format!("{}…", labels[1])).small();
                        menus::custom_button(ui, more, |ui| {
                            ui.set_max_width(320.0);
                            ui.label(&n.text);
                            ui.separator();
                            show = ui.button(labels[0]).clicked();
                            file = ui.button(labels[1]).clicked();
                        });
                    }
                    if show {
                        reveal = Some(p.clone());
                    }
                    if file {
                        open = Some(p.clone());
                        clear = true;
                    }
                }
                let text = egui::RichText::new(&n.text).color(super::theme::ok_text(ui));
                let room = room(ui);
                if room >= MIN_NOTICE {
                    ui.allocate_ui(egui::vec2(room, ui.available_height()), |ui| {
                        ui.add(egui::Label::new(text).truncate());
                    });
                } else if n.open.is_none() {
                    ui.label(egui::RichText::new("…").color(super::theme::ok_text(ui)))
                        .on_hover_text(&n.text);
                }
                ui.separator();
                ui.ctx().request_repaint_after(Duration::from_millis(500));
            }
        }
        if clear {
            self.notice = None;
        }
        if let Some(p) = reveal {
            self.shell_file(&p, super::shell::ShellAction::Reveal);
        }
        // A spreadsheet opens in the spreadsheet app and a printed sheet in the viewer, because
        // both are documents this one is not: text of their own opened as text reads as garbage.
        if let Some(p) = open {
            if p.extension()
                .is_some_and(|e| e.eq_ignore_ascii_case("xlsx") || e.eq_ignore_ascii_case("pdf"))
            {
                self.shell_file(&p, super::shell::ShellAction::Default);
            } else {
                self.open_path(p);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::test_space::{dir_read, with_free};

    /// The writer every export goes through is the guarded one, so a table larger than the volume
    /// stops part way, says what was left, and leaves neither a half file nor the temp beside it.
    #[test]
    fn an_export_stops_before_it_takes_the_volume() {
        let dir = tempfile::tempdir().unwrap();
        let target = dir.path().join("export.csv");
        let line = b"2024-05-01 10:00:00 INFO worker 7 heartbeat ok queue 12 latency 3ms\n";
        let out = with_free(1, || {
            write_via_temp(&target, |w| {
                for _ in 0..300_000 {
                    std::io::Write::write_all(w, line)?;
                }
                Ok(Some("wrote the table".into()))
            })
        });
        match out {
            TaskOutcome::Failed(said) => {
                assert!(said.contains("free after"), "{said}");
                assert!(said.contains("Free some space"), "{said}");
            }
            _ => panic!("13 MB reached a volume with a byte free"),
        }
        assert!(!target.exists(), "the half export stayed at the target");
        assert!(
            dir_read(dir.path()).is_empty(),
            "the temp the run made stayed behind: {:?}",
            dir_read(dir.path())
        );
    }

    /// The same writer with the room to spare writes the whole export, once, in order: a guard is
    /// not a refusal to export.
    #[test]
    fn an_export_with_room_writes_whole() {
        let dir = tempfile::tempdir().unwrap();
        let target = dir.path().join("whole.csv");
        let out = with_free(1 << 40, || {
            write_via_temp(&target, |w| {
                std::io::Write::write_all(w, b"a,b\n1,2\n")?;
                Ok(Some("wrote two rows".into()))
            })
        });
        match out {
            TaskOutcome::Done { message, open } => {
                assert_eq!(message, "wrote two rows");
                assert_eq!(open.as_deref(), Some(target.as_path()));
            }
            _ => panic!("a five byte export on a volume with a terabyte left was refused"),
        }
        assert_eq!(std::fs::read(&target).unwrap(), b"a,b\n1,2\n");
    }

    /// Every file the program creates for itself is opened through the guard, so a run whose output
    /// turns out to be larger than the volume stops with the room named, not the disk filled.
    /// The three ways a file is brought into being are checked for across all of `src`, and a file
    /// only gets past one of them by name, with what it writes said beside it in the list.
    #[test]
    fn a_file_the_program_creates_is_never_opened_without_the_guard() {
        // Built from pieces so that the file stating the rule is not itself a match.
        let needles = [
            ["create_new", "(true)"].concat(),
            ["File::create", "("].concat(),
            [".create", "(true)"].concat(),
        ];
        // Three kinds of file are named out, each for a reason that holds without the guard.
        //
        // The two constructors of the guard itself, and the one temp file that save writes through
        // a guard it wraps itself. `create_temp` hands its handle back plainly so it can be moved or
        // poured into a buffer; every caller that writes through one wraps it, and that is a rule of
        // its own below, so the exemption here reaches only the constructor that earns it.
        //
        // Files a person's notes make, and files whose whole body is a name or a token: a case's
        // JSON, a session record, a journal, the locks and markers beside them. All kilobytes,
        // under the 8 MB at which a guard first asks the volume, and wanted before a document
        // could be opened at all. `write_private` and `keys.rs` must also set their mode as they
        // create, which is why they open the file themselves. The repair ledger grows a round
        // at a time and is wrapped in a guard from the byte it appends; the line-fix journal does the
        // same on every append.
        //
        // The test harness: the fixtures a step asks for, and `gen-testfiles`, whose entire use is
        // to fill a volume a developer named. The window benchmark's over-long-line probe is the
        // same kind: a fixed 32 MiB temp file it removes when the step ends or the run drops.
        let exempt = [
            ("src/decompress.rs", "create_new"),
            ("src/decompress.rs", "File::create"),
            ("src/save.rs", "create_new"),
            ("src/case.rs", "File::create"),
            ("src/instance.rs", ".create"),
            ("src/repair.rs", ".create"),
            ("src/fix_journal.rs", ".create"),
            ("src/ai/keys.rs", "create_new"),
            ("src/ai/privacy.rs", ".create"),
            ("src/app/file_ops.rs", "create_new"),
            ("src/app/extras.rs", "File::create"),
            ("src/app/recovery.rs", ".create"),
            ("src/app/recovery.rs", "File::create"),
            ("src/self_test.rs", "File::create"),
            ("src/self_test/demos.rs", "File::create"),
            ("src/bin/gen_testfiles.rs", "File::create"),
            ("src/bench_ui.rs", "File::create"),
        ];
        for (rel, text) in sources_under("src") {
            // A file of tests, with no test module of its own to cut at.
            if rel.ends_with("compat_tests.rs") {
                continue;
            }
            let head = production_before_tests(&text);
            for needle in &needles {
                if !head.contains(needle.as_str()) {
                    continue;
                }
                assert!(
                    exempt
                        .iter()
                        .any(|(f, part)| *f == rel && needle.contains(part)),
                    "{rel} creates a file it writes without verilume::decompress's guard"
                );
            }
        }
    }

    /// A temp file is the one write this program cannot warn about in advance: the save has to
    /// reach the size of the document before it can be moved into place. `create_temp` hands its
    /// handle back plainly, so every caller that puts one behind a writer wraps it first, and a
    /// caller that forgot would sit behind the exemption the constructor earned above.
    #[test]
    fn a_temp_handed_back_is_wrapped_before_anything_writes_it() {
        // Built from pieces so that the file stating the rule is not itself a match.
        let call = ["create", "_temp("].concat();
        // The handle leaves the constructor plain, so it is a statement or two from the buffer it
        // is poured into; a caller that kept it longer than that has something else in mind.
        const REACH: usize = 10;
        for (rel, text) in sources_under("src") {
            // The constructor is where the file is brought into being, and it watches nothing.
            if rel.ends_with("compat_tests.rs") || rel.ends_with("src/save.rs") {
                continue;
            }
            let head = production_before_tests(&text);
            for (n, line) in head.lines().enumerate() {
                if !line.contains(call.as_str()) {
                    continue;
                }
                let mut reached = head.lines().skip(n + 1).take(REACH);
                assert!(
                    reached.any(wrapped),
                    "{rel}:{} writes a temp file the volume is never asked about",
                    n + 1
                );
            }
        }
    }

    /// A file moved over the one a person opened is only their file once its bytes are on the
    /// disk: after a crash a name whose data never landed reads as the save having happened. The
    /// runs that write through a save sync before they move, and a caller that keeps its own
    /// handle can forget to, so each function that brings such a file and moves it is read for it.
    #[test]
    fn a_file_moved_into_place_is_synced_before_it_moves() {
        // Built from pieces so that the file stating the rule is not itself a match.
        let call = ["create", "_temp("].concat();
        let over = ["final", "ize("].concat();
        // Either the sync itself or this crate's own writer-ending helper that runs it.
        let synced = [["sync", "_all"].concat(), ["sync", "_temp("].concat()];
        for (rel, text) in sources_under("src") {
            // The constructor takes the handle no further, and `finalize` is where the move lives.
            if rel.ends_with("compat_tests.rs") || rel.ends_with("src/save.rs") {
                continue;
            }
            let head = production_before_tests(&text);
            // A unit here is one `fn` to the next, which is coarse on purpose: the writing a save
            // does sits in a closure inside the function that moves the file.
            let mut units: Vec<(usize, String)> = Vec::new();
            for (n, line) in head.lines().enumerate() {
                if opens_unit(line) || units.is_empty() {
                    units.push((n + 1, String::new()));
                }
                if let Some((_, body)) = units.last_mut() {
                    body.push_str(line);
                    body.push('\n');
                }
            }
            for (line, body) in &units {
                if body.contains(call.as_str()) && body.contains(over.as_str()) {
                    assert!(
                        synced.iter().any(|s| body.contains(s.as_str())),
                        "{rel}:{line} moves a file over the person's own without syncing it"
                    );
                }
            }
        }
    }

    /// Whether a line opens a function body, which is the unit the sync above is read in. The
    /// qualifiers that stand in front of `fn` are listed rather than parsed, since a line with one
    /// of them in the middle of it is a call and not a definition.
    fn opens_unit(line: &str) -> bool {
        const OPENERS: [&str; 7] = [
            "fn ",
            "pub fn ",
            "pub(crate) fn ",
            "pub(super) fn ",
            "pub async fn ",
            "async fn ",
            "const fn ",
        ];
        let t = line.trim_start();
        OPENERS.iter().any(|o| t.starts_with(o))
    }

    /// Whether a line puts its writer inside a guard, counting only the wrapper that takes a
    /// writer the caller opened: the constructors of the guard name the file instead.
    fn wrapped(line: &str) -> bool {
        // Built from pieces, as above.
        let wrap = ["guard", "ed("].concat();
        line.match_indices(wrap.as_str()).any(|(i, _)| {
            !line[..i]
                .chars()
                .next_back()
                .is_some_and(|c| c.is_alphanumeric() || c == '_')
        })
    }

    /// Every `*.rs` below a folder of the crate, as `src/…` and its text, sorted by path.
    fn sources_under(rel: &str) -> Vec<(String, String)> {
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
        let mut out = Vec::new();
        let mut todo = vec![root.join(rel)];
        while let Some(dir) = todo.pop() {
            let Ok(entries) = std::fs::read_dir(&dir) else {
                continue;
            };
            for e in entries.flatten() {
                let p = e.path();
                if p.is_dir() {
                    todo.push(p);
                    continue;
                }
                if p.extension().and_then(|x| x.to_str()) != Some("rs") {
                    continue;
                }
                let Ok(name) = p.strip_prefix(root) else {
                    continue;
                };
                out.push((
                    name.display().to_string().replace('\\', "/"),
                    std::fs::read_to_string(&p).unwrap_or_default(),
                ));
            }
        }
        out.sort();
        out
    }

    /// What a module writes in anger: the file up to the attribute that opens a test module, past
    /// which a module may create whatever it likes. An attribute over a single helper is not
    /// that line, because the code the app runs goes on after it.
    fn production_before_tests(text: &str) -> String {
        let lines: Vec<&str> = text.lines().collect();
        let mut head = String::new();
        for (i, l) in lines.iter().enumerate() {
            if names_test(l) && opens_a_test_module(&lines[i + 1..]) {
                break;
            }
            head.push_str(l);
            head.push('\n');
        }
        head
    }

    /// Whether the first line with anything on it begins a module of its own.
    fn opens_a_test_module(after: &[&str]) -> bool {
        after
            .iter()
            .find(|l| !l.trim().is_empty())
            .is_some_and(|l| l.trim_start().starts_with("mod ") && l.trim_end().ends_with('{'))
    }

    /// Whether an attribute is about tests, including the qualified spellings a module behind a
    /// feature uses: `#[cfg(all(test, feature = "parquet"))]` opens a test module too.
    fn names_test(line: &str) -> bool {
        let l = line.trim();
        l.starts_with("#[cfg(")
            && l[6..]
                .split(|c: char| !c.is_alphanumeric())
                .any(|w| w == "test")
    }
}
