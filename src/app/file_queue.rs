//! The copy/move queue: a paste enqueues a job instead of refusing while another runs. The queue
//! runs one job at a time on a worker, in order, and each job keeps its own progress, cancel,
//! pause, resume and retry. A landing refreshes the side bar and the workspace panes exactly as a
//! single paste did, then the next queued job starts.

use std::collections::VecDeque;
use std::path::PathBuf;
use std::sync::mpsc::{channel, Receiver, Sender};

use verilume::file::display_path;
use verilume::fsops::{Done, Undo};
use verilume::jobs::{self, CancelToken, Progress};
use verilume_repair::progress::Cancel;

use super::file_ops::{FileJob, Job};
use super::i18n::tr;
use super::VerilumeApp;

/// Where a job is in its life.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum JobState {
    Queued,
    Running,
    Paused,
    Done,
    Failed,
    Cancelled,
}

impl JobState {
    /// A settled job no longer holds the queue: the next one may run. A paused or failed job holds
    /// it until the person resumes, retries or cancels it.
    fn settled(self) -> bool {
        matches!(self, JobState::Done | JobState::Cancelled)
    }
}

/// The word beside a job in the queue panel.
fn state_label(state: JobState) -> &'static str {
    match state {
        JobState::Queued => tr("Queued"),
        JobState::Running => tr("Running"),
        JobState::Paused => tr("Paused"),
        JobState::Done => tr("Done"),
        JobState::Failed => tr("Failed"),
        JobState::Cancelled => tr("Cancelled"),
    }
}

/// What a queue panel button asked of a job, applied after the panel is drawn.
enum QueueAct {
    Cancel,
    Pause,
    Resume,
    Undo,
}

/// One copy/move job and everything the queue panel needs to show and control it.
pub struct QueueJob {
    pub id: u64,
    pub job: Job,
    pub dir: Option<PathBuf>,
    pub parents: Vec<PathBuf>,
    /// The tabs closed before the first run, by the path they had then.
    pub tabs: Vec<PathBuf>,
    pub clears_clip: bool,
    /// The whole plan, as (where it was, where it goes).
    pub pairs: Vec<(PathBuf, PathBuf)>,
    pub replace: bool,
    pub state: JobState,
    /// What every run of this job has finished so far, accumulated across pauses and retries.
    pub done: Done,
    pub failed: Option<(PathBuf, String)>,
    pub progress: Progress,
    pub cancel: CancelToken,
    pub pause: CancelToken,
    /// When set, this job winds a finished job back rather than carrying a plan forward.
    pub undo: Option<Undo>,
    /// A finished job that has already been undone, so the panel offers Undo only once.
    pub undone: bool,
    /// Whether this job hashes source and destination to check the copy landed whole.
    pub verify: bool,
}

impl QueueJob {
    /// The plan items not finished yet: a resume or retry runs these, never the finished ones.
    pub fn remaining(&self) -> Vec<(PathBuf, PathBuf)> {
        self.pairs
            .iter()
            .filter(|(f, _)| !self.done.pairs.iter().any(|(df, _)| df == f))
            .cloned()
            .collect()
    }

    /// The word over the job in the queue panel: Undo for a wind-back, else the transfer's verb.
    pub fn label(&self) -> &'static str {
        if self.undo.is_some() {
            tr("Undo")
        } else {
            self.job.label()
        }
    }
}

/// The jobs waiting, running and finished, in the order they were asked for.
pub struct FileQueue {
    pub jobs: VecDeque<QueueJob>,
    /// Whether the queue panel is showing; a new job opens it.
    pub open: bool,
    /// The jobs the panel painted last frame, for the self-test to read.
    pub drawn: Vec<u64>,
    /// Whether new jobs check their copies by hash; the panel's checkbox sets it.
    pub verify: bool,
    tx: Sender<QueueMsg>,
    rx: Receiver<QueueMsg>,
}

enum QueueMsg {
    Landed {
        id: u64,
        done: Done,
        failed: Option<(PathBuf, String)>,
    },
}

impl Default for FileQueue {
    fn default() -> Self {
        let (tx, rx) = channel();
        FileQueue {
            jobs: VecDeque::new(),
            open: false,
            drawn: Vec::new(),
            verify: false,
            tx,
            rx,
        }
    }
}

impl FileQueue {
    /// The job the queue is working on or holding: the first that has not settled.
    pub fn front(&self) -> Option<&QueueJob> {
        self.jobs.iter().find(|j| !j.state.settled())
    }

    pub fn get(&mut self, id: u64) -> Option<&mut QueueJob> {
        self.jobs.iter_mut().find(|j| j.id == id)
    }

    /// Whether a worker is running right now.
    pub fn running(&self) -> bool {
        self.jobs.iter().any(|j| j.state == JobState::Running)
    }

    fn push(&mut self, job: QueueJob) {
        self.jobs.push_back(job);
    }
}

/// The worker stops at this gate: a cancel ends the job, a pause holds it with the part already
/// finished, to resume on the remaining pairs. A transfer also asks between the chunks of one file,
/// so either button is answered while a large copy is still running; a file stopped inside keeps
/// nothing, so the resume writes that one again from the start rather than trusting a part of it.
struct Gate {
    cancel: CancelToken,
    pause: CancelToken,
}

impl Cancel for Gate {
    fn is_cancelled(&self) -> bool {
        self.cancel.is_cancelled() || self.pause.is_cancelled()
    }
}

/// Puts each copy a finished copy job made into the Trash, stopping between items like a transfer.
/// The pairs are (the copy, the copy): a wind-back names one place, not a from and a to.
fn trash_run(
    pairs: &[(PathBuf, PathBuf)],
    progress: &Progress,
    gate: &Gate,
) -> (Done, Option<(PathBuf, String)>) {
    let mut done = Done::default();
    progress.set_total(pairs.len() as u64);
    for (p, _) in pairs {
        if gate.is_cancelled() {
            done.cancelled = true;
            break;
        }
        let bytes = std::fs::metadata(p).map(|m| m.len()).unwrap_or(0);
        match jobs::catch("trash", || super::shell::move_to_trash(p)) {
            Ok(Ok(())) => {
                done.pairs.push((p.clone(), p.clone()));
                done.files += 1;
                done.bytes += bytes;
                progress.add(1);
            }
            Ok(Err(e)) => return (done, Some((p.clone(), e))),
            Err(msg) => {
                done.cancelled = true;
                return (done, Some((p.clone(), msg)));
            }
        }
    }
    (done, None)
}

impl VerilumeApp {
    /// Enqueue a planned job and start it if the queue is free.
    pub(crate) fn enqueue_file_job(&mut self, job: QueueJob) {
        self.file_queue.push(job);
        self.file_queue.open = true;
        self.pump_queue();
    }

    /// Start the front queued job when no worker is running and nothing holds the queue.
    pub(crate) fn pump_queue(&mut self) {
        if self.file_ops.busy.is_some() || self.file_queue.running() {
            return;
        }
        let Some(front) = self.file_queue.front() else {
            return;
        };
        if front.state != JobState::Queued {
            return;
        }
        let id = front.id;
        self.start_queue_job(id);
    }

    fn start_queue_job(&mut self, id: u64) {
        let Some(job) = self.file_queue.get(id) else {
            return;
        };
        job.state = JobState::Running;
        job.failed = None;
        let pairs = job.remaining();
        let action = job.job.action();
        let replace = job.replace;
        let verify = job.verify;
        let undo = job.undo.clone();
        let progress = job.progress.clone();
        let gate = Gate {
            cancel: job.cancel.clone(),
            pause: job.pause.clone(),
        };
        let tx = self.file_queue.tx.clone();
        let waker = self.waker.clone();
        self.file_ops.busy = Some(id);
        jobs::spawn("file-queue", move || {
            let (done, failed) = match undo {
                Some(Undo::Trash(_)) => trash_run(&pairs, &progress, &gate),
                _ => match jobs::catch("file-queue", || {
                    verilume::fsops::run_with_verify(
                        action, &pairs, replace, verify, &progress, &gate,
                    )
                }) {
                    Ok(Ok(d)) => (d, None),
                    Ok(Err(f)) => {
                        let e = super::friendly_io(&f.cause, &f.item);
                        (f.done, Some((f.item, e)))
                    }
                    Err(msg) => (
                        Done {
                            cancelled: true,
                            ..Done::default()
                        },
                        Some((PathBuf::new(), msg)),
                    ),
                },
            };
            let _ = tx.send(QueueMsg::Landed { id, done, failed });
            waker();
        });
    }

    /// Takes finished queue workers; each landing refreshes the window and starts the next job.
    pub(crate) fn queue_tick(&mut self) {
        while let Ok(QueueMsg::Landed { id, done, failed }) = self.file_queue.rx.try_recv() {
            self.on_queue_landed(id, done, failed);
        }
    }

    fn on_queue_landed(&mut self, id: u64, done: Done, failed: Option<(PathBuf, String)>) {
        let Some(job) = self.file_queue.get(id) else {
            return;
        };
        let mut total = job.done.clone();
        total.pairs.extend(done.pairs.iter().cloned());
        total.files += done.files;
        total.bytes += done.bytes;
        total.cancelled = done.cancelled;
        job.done = total;
        job.failed = failed.clone();
        let paused = job.pause.is_cancelled() && !job.cancel.is_cancelled();
        job.state = if job.cancel.is_cancelled() {
            JobState::Cancelled
        } else if paused {
            JobState::Paused
        } else if failed.is_some() {
            JobState::Failed
        } else {
            JobState::Done
        };
        let state = job.state;
        let j = FileJob {
            job: job.job,
            dir: job.dir.clone(),
            parents: job.parents.clone(),
            tabs: job.tabs.clone(),
            clears_clip: job.clears_clip,
            done: job.done.clone(),
            failed,
            undo: job.undo.is_some(),
        };
        self.file_ops.busy = None;
        self.refresh_after_file_job(&j);
        if state != JobState::Paused {
            self.announce_file_job(&j);
        }
        self.pump_queue();
    }

    /// Cancel a job: a running one stops between items; a waiting, paused or failed one is dropped.
    pub(crate) fn cancel_queue_job(&mut self, id: u64) {
        let Some(job) = self.file_queue.get(id) else {
            return;
        };
        job.cancel.cancel();
        if job.state != JobState::Running {
            job.state = JobState::Cancelled;
            self.pump_queue();
        }
    }

    /// Pause the running job: it stops between items and holds the queue with what it finished.
    pub(crate) fn pause_queue_job(&mut self, id: u64) {
        if let Some(job) = self.file_queue.get(id) {
            if job.state == JobState::Running {
                job.pause.cancel();
            }
        }
    }

    /// Resume a paused job, or retry a failed one, on the pairs it has not finished.
    pub(crate) fn resume_queue_job(&mut self, id: u64) {
        let front = self.file_queue.front().map(|j| j.id);
        if front != Some(id) {
            return;
        }
        let (kind, remaining) = {
            let Some(job) = self.file_queue.get(id) else {
                return;
            };
            if !matches!(job.state, JobState::Paused | JobState::Failed) {
                return;
            }
            (job.job, job.remaining())
        };
        if kind == Job::Move {
            let sources: Vec<PathBuf> = remaining.into_iter().map(|(f, _)| f).collect();
            let mut closed: Vec<(u64, PathBuf)> = Vec::new();
            for p in &sources {
                match self.tabs_under(p) {
                    Ok(t) => closed.extend(t),
                    Err(e) => {
                        self.error = Some(e);
                        return;
                    }
                }
            }
            let tabs: Vec<PathBuf> = closed.iter().map(|(_, p)| p.clone()).collect();
            for (cid, _) in &closed {
                self.close_tab(*cid, true);
            }
            if let Some(job) = self.file_queue.get(id) {
                job.tabs = tabs;
            }
        }
        if let Some(job) = self.file_queue.get(id) {
            job.cancel = CancelToken::new();
            job.pause = CancelToken::new();
            job.failed = None;
            job.state = JobState::Queued;
        }
        self.pump_queue();
    }

    /// Wind a finished job back as a new job in the queue: a copy's copies go to the Trash, a
    /// move's items go back where they were. Offered once per finished job, in the ledger spirit.
    pub(crate) fn enqueue_undo(&mut self, id: u64) {
        let Some(orig) = self.file_queue.get(id) else {
            return;
        };
        if orig.state != JobState::Done
            || orig.undone
            || orig.undo.is_some()
            || orig.done.pairs.is_empty()
        {
            return;
        }
        let plan = verilume::fsops::undo(orig.job.action(), &orig.done);
        let kind = orig.job;
        orig.undone = true;
        let pairs: Vec<(PathBuf, PathBuf)> = match &plan {
            Undo::MoveBack(v) => v.clone(),
            Undo::Trash(v) => v.iter().map(|p| (p.clone(), p.clone())).collect(),
        };
        let mut parents: Vec<PathBuf> = Vec::new();
        for (f, t) in &pairs {
            for p in [f, t] {
                if let Some(par) = p.parent() {
                    if !parents.iter().any(|q| super::same_path(q, par)) {
                        parents.push(par.to_path_buf());
                    }
                }
            }
        }
        // Moving items back closes the tabs showing them where they are now, to reopen where they
        // land; a copy's copies were never opened as documents, so the Trash wind-back closes none.
        let mut tabs: Vec<PathBuf> = Vec::new();
        if matches!(plan, Undo::MoveBack(_)) {
            let mut closed: Vec<(u64, PathBuf)> = Vec::new();
            for (f, _) in &pairs {
                match self.tabs_under(f) {
                    Ok(t) => closed.extend(t),
                    Err(e) => {
                        self.error = Some(e);
                        return;
                    }
                }
            }
            tabs = closed.iter().map(|(_, p)| p.clone()).collect();
            for (cid, _) in &closed {
                self.close_tab(*cid, true);
            }
        }
        self.next_task += 1;
        let new_id = self.next_task;
        let waker = self.waker.clone();
        self.enqueue_file_job(QueueJob {
            id: new_id,
            job: kind,
            dir: None,
            parents,
            tabs,
            clears_clip: false,
            pairs,
            replace: false,
            state: JobState::Queued,
            done: Done::default(),
            failed: None,
            progress: Progress::default().with_waker(waker),
            cancel: CancelToken::new(),
            pause: CancelToken::new(),
            undo: Some(plan),
            undone: false,
            verify: false,
        });
    }

    /// The queue panel: every job in order with its state, progress and controls. A new job opens
    /// it; the person may close it, clear the finished jobs, or pause, resume, retry or cancel one.
    pub(super) fn file_queue_window(&mut self, ctx: &egui::Context) {
        if !self.file_queue.open || self.file_queue.jobs.is_empty() {
            return;
        }
        let mut open = true;
        let mut acts: Vec<(u64, QueueAct)> = Vec::new();
        let mut drawn: Vec<u64> = Vec::new();
        let mut clear = false;
        let mut verify = self.file_queue.verify;
        egui::Window::new(tr("File queue"))
            .open(&mut open)
            .anchor(egui::Align2::RIGHT_BOTTOM, egui::vec2(-8.0, -36.0))
            .collapsible(false)
            .resizable(false)
            .default_width(380.0)
            .show(ctx, |ui| {
                ui.checkbox(&mut verify, tr("Verify copies"));
                ui.separator();
                for job in &self.file_queue.jobs {
                    drawn.push(job.id);
                    ui.horizontal(|ui| {
                        ui.strong(job.label());
                        ui.weak(state_label(job.state));
                    });
                    let target = job
                        .dir
                        .as_ref()
                        .or_else(|| job.pairs.first().map(|(f, _)| f))
                        .and_then(|p| p.parent())
                        .map(display_path);
                    if let Some(t) = target {
                        ui.weak(t);
                    }
                    if job.state == JobState::Running {
                        let f = job.progress.fraction();
                        ui.add(
                            egui::ProgressBar::new(f)
                                .desired_width(320.0)
                                .text(format!("{:.0}%", f * 100.0)),
                        );
                    }
                    if let Some((_, why)) = &job.failed {
                        ui.colored_label(ui.visuals().error_fg_color, why);
                    }
                    ui.horizontal(|ui| match job.state {
                        JobState::Running => {
                            if ui.small_button(tr("Pause")).clicked() {
                                acts.push((job.id, QueueAct::Pause));
                            }
                            if ui.small_button(tr("Cancel")).clicked() {
                                acts.push((job.id, QueueAct::Cancel));
                            }
                        }
                        JobState::Paused => {
                            if ui.small_button(tr("Resume")).clicked() {
                                acts.push((job.id, QueueAct::Resume));
                            }
                            if ui.small_button(tr("Cancel")).clicked() {
                                acts.push((job.id, QueueAct::Cancel));
                            }
                        }
                        JobState::Failed => {
                            if ui.small_button(tr("Retry")).clicked() {
                                acts.push((job.id, QueueAct::Resume));
                            }
                            if ui.small_button(tr("Cancel")).clicked() {
                                acts.push((job.id, QueueAct::Cancel));
                            }
                        }
                        JobState::Queued => {
                            if ui.small_button(tr("Cancel")).clicked() {
                                acts.push((job.id, QueueAct::Cancel));
                            }
                        }
                        JobState::Done => {
                            if !job.undone
                                && job.undo.is_none()
                                && !job.done.pairs.is_empty()
                                && ui.small_button(tr("Undo")).clicked()
                            {
                                acts.push((job.id, QueueAct::Undo));
                            }
                        }
                        JobState::Cancelled => {}
                    });
                    ui.separator();
                }
                if ui.button(tr("Clear finished")).clicked() {
                    clear = true;
                }
            });
        self.file_queue.open = open;
        self.file_queue.drawn = drawn;
        self.file_queue.verify = verify;
        if clear {
            self.file_queue.jobs.retain(|j| !j.state.settled());
        }
        for (id, act) in acts {
            match act {
                QueueAct::Cancel => self.cancel_queue_job(id),
                QueueAct::Pause => self.pause_queue_job(id),
                QueueAct::Resume => self.resume_queue_job(id),
                QueueAct::Undo => self.enqueue_undo(id),
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::file_ops::Job;
    use std::time::Duration;

    fn job(id: u64, pairs: Vec<(PathBuf, PathBuf)>) -> QueueJob {
        QueueJob {
            id,
            job: Job::Copy,
            dir: None,
            parents: Vec::new(),
            tabs: Vec::new(),
            clears_clip: false,
            pairs,
            replace: false,
            state: JobState::Queued,
            done: Done::default(),
            failed: None,
            progress: Progress::default(),
            cancel: CancelToken::new(),
            pause: CancelToken::new(),
            undo: None,
            undone: false,
            verify: false,
        }
    }

    fn pair(a: &str, b: &str) -> (PathBuf, PathBuf) {
        (PathBuf::from(a), PathBuf::from(b))
    }

    #[test]
    fn jobs_keep_the_order_they_were_asked_in() {
        let mut q = FileQueue::default();
        q.push(job(1, vec![pair("a", "b")]));
        q.push(job(2, vec![pair("c", "d")]));
        q.push(job(3, vec![pair("e", "f")]));
        let ids: Vec<u64> = q.jobs.iter().map(|j| j.id).collect();
        assert_eq!(ids, vec![1, 2, 3]);
        assert_eq!(q.front().map(|j| j.id), Some(1));
        assert!(!q.running());
    }

    #[test]
    fn the_front_is_the_first_job_not_settled() {
        let mut q = FileQueue::default();
        q.push(job(1, vec![pair("a", "b")]));
        q.push(job(2, vec![pair("c", "d")]));
        q.jobs[0].state = JobState::Done;
        assert_eq!(q.front().map(|j| j.id), Some(2));
        q.jobs[1].state = JobState::Paused;
        assert_eq!(q.front().map(|j| j.id), Some(2));
        q.jobs[1].state = JobState::Cancelled;
        assert!(q.front().is_none());
    }

    #[test]
    fn remaining_drops_the_pairs_already_finished() {
        let mut j = job(1, vec![pair("a", "b"), pair("c", "d"), pair("e", "f")]);
        j.done.pairs.push(pair("a", "b"));
        let left = j.remaining();
        assert_eq!(left, vec![pair("c", "d"), pair("e", "f")]);
        j.done.pairs.push(pair("c", "d"));
        j.done.pairs.push(pair("e", "f"));
        assert!(j.remaining().is_empty());
    }

    fn tmp(tag: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("verilume-q-{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    fn wait_landed(app: &mut VerilumeApp, id: u64) {
        for _ in 0..400 {
            app.queue_tick();
            if app.file_queue.get(id).map(|j| j.state) != Some(JobState::Running)
                && app.file_ops.busy.is_none()
            {
                return;
            }
            std::thread::sleep(Duration::from_millis(5));
        }
        panic!("job {id} never landed");
    }

    #[test]
    fn a_copy_runs_on_a_worker_and_lands_done() {
        let root = tmp("copy");
        let src = root.join("src");
        let dst = root.join("dst");
        std::fs::create_dir_all(&src).unwrap();
        std::fs::create_dir_all(&dst).unwrap();
        std::fs::write(src.join("a.txt"), "alpha\n").unwrap();
        let mut app = crate::app::test_app();
        let pairs = vec![(src.join("a.txt"), dst.join("a.txt"))];
        app.enqueue_file_job(job(1, pairs));
        assert_eq!(app.file_ops.busy, Some(1));
        assert_eq!(
            app.file_queue.get(1).map(|j| j.state),
            Some(JobState::Running)
        );
        wait_landed(&mut app, 1);
        assert_eq!(app.file_queue.get(1).map(|j| j.state), Some(JobState::Done));
        assert_eq!(
            std::fs::read_to_string(dst.join("a.txt")).unwrap(),
            "alpha\n"
        );
        assert!(src.join("a.txt").is_file());
        assert!(app.file_ops.busy.is_none());
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn a_second_job_queues_and_runs_after_the_first() {
        let root = tmp("order");
        let src = root.join("src");
        let dst = root.join("dst");
        std::fs::create_dir_all(&src).unwrap();
        std::fs::create_dir_all(&dst).unwrap();
        std::fs::write(src.join("a.txt"), "a\n").unwrap();
        std::fs::write(src.join("b.txt"), "b\n").unwrap();
        let mut app = crate::app::test_app();
        app.enqueue_file_job(job(1, vec![(src.join("a.txt"), dst.join("a.txt"))]));
        app.enqueue_file_job(job(2, vec![(src.join("b.txt"), dst.join("b.txt"))]));
        assert_eq!(
            app.file_queue.get(2).map(|j| j.state),
            Some(JobState::Queued)
        );
        wait_landed(&mut app, 1);
        assert_eq!(app.file_queue.get(1).map(|j| j.state), Some(JobState::Done));
        assert_eq!(app.file_queue.get(2).map(|j| j.state), Some(JobState::Done));
        assert!(dst.join("a.txt").is_file() && dst.join("b.txt").is_file());
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn a_cancelled_job_keeps_what_it_finished_and_frees_the_queue() {
        let root = tmp("cancel");
        let src = root.join("src");
        let dst = root.join("dst");
        std::fs::create_dir_all(&src).unwrap();
        std::fs::create_dir_all(&dst).unwrap();
        std::fs::write(src.join("a.txt"), "a\n").unwrap();
        let mut app = crate::app::test_app();
        app.enqueue_file_job(job(1, vec![(src.join("a.txt"), dst.join("a.txt"))]));
        app.cancel_queue_job(1);
        wait_landed(&mut app, 1);
        assert_eq!(
            app.file_queue.get(1).map(|j| j.state),
            Some(JobState::Cancelled)
        );
        assert!(app.file_ops.busy.is_none());
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn a_queued_job_can_be_cancelled_before_it_runs() {
        let root = tmp("cancel-queued");
        let src = root.join("src");
        let dst = root.join("dst");
        std::fs::create_dir_all(&src).unwrap();
        std::fs::create_dir_all(&dst).unwrap();
        std::fs::write(src.join("a.txt"), "a\n").unwrap();
        std::fs::write(src.join("b.txt"), "b\n").unwrap();
        let mut app = crate::app::test_app();
        app.enqueue_file_job(job(1, vec![(src.join("a.txt"), dst.join("a.txt"))]));
        app.enqueue_file_job(job(2, vec![(src.join("b.txt"), dst.join("b.txt"))]));
        app.cancel_queue_job(2);
        assert_eq!(
            app.file_queue.get(2).map(|j| j.state),
            Some(JobState::Cancelled)
        );
        wait_landed(&mut app, 1);
        assert!(dst.join("a.txt").is_file());
        assert!(!dst.join("b.txt").exists());
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn a_failed_job_retries_only_the_remaining_pairs() {
        let root = tmp("retry");
        let src = root.join("src");
        let dst = root.join("dst");
        std::fs::create_dir_all(&src).unwrap();
        std::fs::create_dir_all(&dst).unwrap();
        std::fs::write(src.join("a.txt"), "a\n").unwrap();
        std::fs::write(src.join("b.txt"), "b\n").unwrap();
        let mut app = crate::app::test_app();
        // The second pair points at a folder that is not there, so the run fails on it.
        let pairs = vec![
            (src.join("a.txt"), dst.join("a.txt")),
            (src.join("b.txt"), dst.join("missing").join("b.txt")),
        ];
        app.enqueue_file_job(job(1, pairs));
        wait_landed(&mut app, 1);
        assert_eq!(
            app.file_queue.get(1).map(|j| j.state),
            Some(JobState::Failed)
        );
        assert_eq!(app.file_queue.get(1).unwrap().done.pairs.len(), 1);
        std::fs::create_dir_all(dst.join("missing")).unwrap();
        app.resume_queue_job(1);
        wait_landed(&mut app, 1);
        assert_eq!(app.file_queue.get(1).map(|j| j.state), Some(JobState::Done));
        assert_eq!(app.file_queue.get(1).unwrap().done.pairs.len(), 2);
        assert!(dst.join("missing").join("b.txt").is_file());
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn a_paused_landing_holds_the_queue_with_what_it_finished() {
        let mut app = crate::app::test_app();
        let mut j = job(1, vec![pair("a", "b"), pair("c", "d")]);
        j.state = JobState::Running;
        app.file_queue.push(j);
        app.file_ops.busy = Some(1);
        app.pause_queue_job(1);
        assert!(app.file_queue.get(1).unwrap().pause.is_cancelled());
        let partial = Done {
            pairs: vec![pair("a", "b")],
            files: 1,
            bytes: 1,
            cancelled: true,
        };
        app.on_queue_landed(1, partial, None);
        assert_eq!(
            app.file_queue.get(1).map(|j| j.state),
            Some(JobState::Paused)
        );
        assert_eq!(app.file_queue.get(1).unwrap().done.pairs.len(), 1);
        assert!(app.file_ops.busy.is_none());
        // A paused job holds the front: the next job does not run past it.
        assert_eq!(app.file_queue.front().map(|j| j.id), Some(1));
    }

    #[test]
    fn a_landing_refreshes_a_workspace_pane() {
        let root = tmp("refresh");
        let src = root.join("src");
        let dst = root.join("dst");
        std::fs::create_dir_all(&src).unwrap();
        std::fs::create_dir_all(&dst).unwrap();
        std::fs::write(src.join("a.txt"), "a\n").unwrap();
        let mut app = crate::app::test_app();
        app.file_ws.visible = true;
        let waker = app.waker.clone();
        app.file_ws
            .pane(crate::app::file_workspace::Side::Right)
            .navigate(dst.clone(), &waker);
        let mut j = job(1, vec![(src.join("a.txt"), dst.join("a.txt"))]);
        j.dir = Some(dst.clone());
        j.parents = vec![src.clone(), dst.clone()];
        app.enqueue_file_job(j);
        wait_landed(&mut app, 1);
        for _ in 0..400 {
            app.workspace_tick();
            if app
                .file_ws
                .pane(crate::app::file_workspace::Side::Right)
                .shown()
                .iter()
                .any(|e| e.path == dst.join("a.txt"))
            {
                break;
            }
            std::thread::sleep(Duration::from_millis(5));
        }
        assert!(app
            .file_ws
            .pane(crate::app::file_workspace::Side::Right)
            .shown()
            .iter()
            .any(|e| e.path == dst.join("a.txt")));
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn a_move_landing_reopens_a_tab_where_its_file_went() {
        let root = tmp("move-tab");
        let src = root.join("src");
        let dst = root.join("dst");
        std::fs::create_dir_all(&src).unwrap();
        std::fs::create_dir_all(&dst).unwrap();
        let a = src.join("a.txt");
        std::fs::write(&a, "a\n").unwrap();
        let mut app = crate::app::test_app();
        app.open_path(a.clone());
        let mut j = job(1, vec![(a.clone(), dst.join("a.txt"))]);
        j.job = Job::Move;
        j.parents = vec![src.clone(), dst.clone()];
        j.tabs = vec![a.clone()];
        app.close_tab(app.docs[0].id, true);
        app.enqueue_file_job(j);
        wait_landed(&mut app, 1);
        assert!(!a.exists());
        assert!(dst.join("a.txt").is_file());
        // The source is gone, so any tab still showing a.txt must have reopened at its new place.
        assert!(app
            .docs
            .iter()
            .any(|d| d.path.as_deref().is_some_and(|p| p.ends_with("a.txt"))));
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn undoing_a_move_puts_each_item_back_where_it_was() {
        let root = tmp("undo-move");
        let src = root.join("src");
        let dst = root.join("dst");
        std::fs::create_dir_all(&src).unwrap();
        std::fs::create_dir_all(&dst).unwrap();
        let a = src.join("a.txt");
        std::fs::write(&a, "a\n").unwrap();
        let mut app = crate::app::test_app();
        let mut j = job(1, vec![(a.clone(), dst.join("a.txt"))]);
        j.job = Job::Move;
        j.parents = vec![src.clone(), dst.clone()];
        app.enqueue_file_job(j);
        app.next_task = 1;
        wait_landed(&mut app, 1);
        assert!(!a.exists() && dst.join("a.txt").is_file());
        app.enqueue_undo(1);
        let uid = app
            .file_queue
            .jobs
            .iter()
            .find(|j| j.undo.is_some())
            .unwrap()
            .id;
        wait_landed(&mut app, uid);
        assert_eq!(app.file_queue.get(uid).unwrap().state, JobState::Done);
        assert!(a.is_file() && !dst.join("a.txt").exists());
        assert!(app.file_queue.get(1).unwrap().undone);
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn undoing_a_copy_queues_the_copies_for_the_trash_once() {
        let mut app = crate::app::test_app();
        let from = PathBuf::from("/no/such/src/a.txt");
        let to = PathBuf::from("/no/such/dst/a.txt");
        let mut j = job(1, vec![(from.clone(), to.clone())]);
        j.state = JobState::Done;
        j.done.pairs = vec![(from, to.clone())];
        app.file_queue.push(j);
        app.next_task = 1;
        // Hold the queue so the Finder trash worker does not run in a unit test; we only check the
        // wind-back the queue built.
        app.file_ops.busy = Some(u64::MAX);
        app.enqueue_undo(1);
        let undo = app
            .file_queue
            .jobs
            .iter()
            .find(|j| j.undo.is_some())
            .unwrap();
        assert_eq!(undo.undo, Some(Undo::Trash(vec![to.clone()])));
        assert_eq!(undo.pairs, vec![(to.clone(), to)]);
        assert!(app.file_queue.get(1).unwrap().undone);
        let n = app.file_queue.jobs.len();
        app.enqueue_undo(1);
        assert_eq!(app.file_queue.jobs.len(), n);
    }

    #[test]
    fn the_verify_toggle_marks_new_jobs_and_a_verified_copy_lands() {
        let root = tmp("verify-toggle");
        let src = root.join("src");
        let dst = root.join("dst");
        std::fs::create_dir_all(&src).unwrap();
        std::fs::create_dir_all(&dst).unwrap();
        std::fs::write(src.join("a.txt"), "alpha\n").unwrap();
        let mut app = crate::app::test_app();
        assert!(!app.file_queue.verify);
        app.file_queue.verify = true;
        app.file_job(Job::Copy, Some(dst.clone()), vec![src.join("a.txt")], false);
        let id = app.file_queue.jobs.back().unwrap().id;
        assert!(app.file_queue.jobs.back().unwrap().verify);
        wait_landed(&mut app, id);
        assert_eq!(app.file_queue.get(id).unwrap().state, JobState::Done);
        assert_eq!(
            std::fs::read_to_string(dst.join("a.txt")).unwrap(),
            "alpha\n"
        );
        let _ = std::fs::remove_dir_all(&root);
    }
}
