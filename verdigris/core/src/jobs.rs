//! The jobs registry (`rust_core.md` §10): named long-running work
//! (station layout, generation planners, path-search batches) with submit,
//! poll, progress, cancel and results.
//!
//! - Jobs run on their own small pool, never on the frame pool, and yield to
//!   frames: a job calls [`JobCtx::checkpoint`] between steps, which parks
//!   while the owner has flagged a frame as running
//!   ([`JobRegistry::set_frame_busy`]) and reports cancellation.
//! - Every job has a generation tag (its [`JobId`], never reused). A job
//!   submitted with a `key` supersedes (cancels) the previous job with that
//!   key, and a cancelled job's result is dropped when it arrives.
//! - Results are kept until DM takes or finishes them. Completed ids queue
//!   up for [`drain_completed`](JobRegistry::drain_completed), the hook for
//!   the outbox; DM can also just [`poll`](JobRegistry::poll).
//!
//! Core has no statics: the DLL owns one registry (vg-ffi `jobs`).

use std::any::Any;
use std::collections::HashMap;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};

use crate::metrics::{MS_BUCKETS, MetricsRegistry};

/// [`set_synchronous`].
static SYNCHRONOUS: AtomicBool = AtomicBool::new(false);

/// Reproducible runs (a host's state digest): every [`JobRegistry::submit`] waits for its job to finish, so DM sees the same
/// job states at the same points of its code on every run. Off by default (jobs never block their submitter).
pub fn set_synchronous(on: bool) {
    SYNCHRONOUS.store(on, Ordering::Relaxed);
}

/// A job's generation tag. Never reused within a registry.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct JobId(pub u64);

/// What [`JobRegistry::poll`] reports.
#[derive(Clone, Debug, PartialEq)]
pub enum JobStatus {
    /// Queued or running; progress in `0.0..=1.0` as last reported.
    Pending {
        progress: f32,
    },
    Ready,
    Failed(String),
    Cancelled,
    /// Never submitted, or already finished.
    Unknown,
}

/// Returned by [`JobCtx::checkpoint`] once the job is cancelled.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Cancelled;

impl std::fmt::Display for Cancelled {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("job cancelled")
    }
}

impl std::error::Error for Cancelled {}

/// What a running job sees.
pub struct JobCtx {
    id: JobId,
    cancel: Arc<AtomicBool>,
    progress: Arc<AtomicU32>,
    frame_busy: Arc<AtomicBool>,
}

/// Longest a checkpoint parks for a busy frame before letting the job run
/// anyway, so a stuck frame flag cannot starve jobs forever.
const MAX_YIELD: Duration = Duration::from_millis(250);

impl JobCtx {
    #[must_use]
    pub const fn id(&self) -> JobId {
        self.id
    }

    #[must_use]
    pub fn is_cancelled(&self) -> bool {
        self.cancel.load(Ordering::Relaxed)
    }

    /// Reports progress in `0.0..=1.0`.
    pub fn set_progress(&self, p: f32) {
        self.progress
            .store(p.clamp(0.0, 1.0).to_bits(), Ordering::Relaxed);
    }

    /// Call between steps. Parks while a frame is running (jobs sit below
    /// frame tasks in priority), then returns `Err(Cancelled)` if the job
    /// was cancelled or superseded.
    ///
    /// # Errors
    /// If the job was cancelled.
    pub fn checkpoint(&self) -> Result<(), Cancelled> {
        let start = Instant::now();
        while self.frame_busy.load(Ordering::Relaxed)
            && !self.is_cancelled()
            && start.elapsed() < MAX_YIELD
        {
            std::thread::sleep(Duration::from_micros(200));
        }
        if self.is_cancelled() {
            Err(Cancelled)
        } else {
            Ok(())
        }
    }
}

enum State {
    Pending,
    Ready(Box<dyn Any + Send>),
    Failed(String),
    Cancelled,
}

struct Entry {
    name: String,
    key: Option<String>,
    state: State,
    cancel: Arc<AtomicBool>,
    progress: Arc<AtomicU32>,
}

#[derive(Default)]
struct Inner {
    next: u64,
    jobs: HashMap<u64, Entry>,
    by_key: HashMap<String, u64>,
    completed: Vec<JobId>,
}

/// One row of [`JobRegistry::list`].
#[derive(Clone, Debug, PartialEq)]
pub struct JobInfo {
    pub id: JobId,
    pub name: String,
    pub status: JobStatus,
}

/// Submit, poll, cancel and collect long jobs.
pub struct JobRegistry {
    pool: Mutex<crate::pool::Pool>,
    inner: Arc<Mutex<Inner>>,
    frame_busy: Arc<AtomicBool>,
    metrics: Option<Arc<MetricsRegistry>>,
}

fn lock(inner: &Mutex<Inner>) -> MutexGuard<'_, Inner> {
    inner.lock().unwrap_or_else(PoisonError::into_inner)
}

impl JobRegistry {
    /// Stops the job threads once running jobs finish, and joins them.
    /// Later submissions never run.
    pub fn shutdown(&self) {
        self.pool
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .shutdown();
    }

    /// Forgets every job of the round that is ending (a soft reboot keeps the
    /// library, and so this registry, loaded): running jobs are cancelled,
    /// and the job table, the key table and the completed queue are cleared,
    /// so the next round sees none of the last one's ids, results or keys.
    /// Ids keep counting up and are never reused; a cancelled job that is
    /// still running finds its entry gone and drops its result.
    pub fn reset(&self) {
        let mut inner = lock(&self.inner);
        for entry in inner.jobs.values() {
            entry.cancel.store(true, Ordering::Relaxed);
        }
        inner.jobs.clear();
        inner.by_key.clear();
        inner.completed.clear();
    }

    /// Starts fresh job threads after [`JobRegistry::shutdown`] (a soft reboot
    /// keeps the library loaded and shuts it down from `world/Del()`). Jobs
    /// from before the shutdown stay as they were ([`JobRegistry::reset`]
    /// forgets them). A no-op while running.
    ///
    /// # Errors
    /// If the new pool cannot be created.
    pub fn restart(&self, threads: usize) -> Result<(), rayon::ThreadPoolBuildError> {
        let mut pool = self
            .pool
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        if !pool.is_running() {
            *pool = crate::pool::Pool::new(threads, "vg-job")?;
        }
        Ok(())
    }

    /// A registry with `threads` job threads (named `vg-job-N`).
    ///
    /// # Errors
    /// If the pool cannot be created.
    pub fn new(threads: usize) -> Result<Self, rayon::ThreadPoolBuildError> {
        let pool = crate::pool::Pool::new(threads, "vg-job")?;
        Ok(Self {
            pool: Mutex::new(pool),
            inner: Arc::new(Mutex::new(Inner {
                next: 1,
                ..Inner::default()
            })),
            frame_busy: Arc::new(AtomicBool::new(false)),
            metrics: None,
        })
    }

    /// Records `jobs.<name>.{submitted,completed,failed,cancelled}` counters
    /// and a `jobs.<name>.ms` histogram into `metrics`.
    #[must_use]
    pub fn with_metrics(mut self, metrics: Arc<MetricsRegistry>) -> Self {
        self.metrics = Some(metrics);
        self
    }

    /// Flags whether a frame is running; checkpoints park while it is.
    pub fn set_frame_busy(&self, busy: bool) {
        self.frame_busy.store(busy, Ordering::Relaxed);
    }

    /// Starts `work` as job `name` ([`set_synchronous`]: and waits for it to finish). With a `key`, cancels the previous job
    /// submitted under the same key (its result will be dropped).
    pub fn submit<T, F>(&self, name: &str, key: Option<&str>, work: F) -> JobId
    where
        T: Any + Send,
        F: FnOnce(&JobCtx) -> Result<T, String> + Send + 'static,
    {
        let cancel = Arc::new(AtomicBool::new(false));
        let progress = Arc::new(AtomicU32::new(0));
        let running = self
            .pool
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .is_running();
        let id = {
            let mut inner = lock(&self.inner);
            let id = JobId(inner.next);
            inner.next += 1;
            if let Some(key) = key {
                if let Some(old) = inner.by_key.insert(key.to_owned(), id.0) {
                    if let Some(old) = inner.jobs.get(&old) {
                        old.cancel.store(true, Ordering::Relaxed);
                    }
                }
            }
            inner.jobs.insert(
                id.0,
                Entry {
                    name: name.to_owned(),
                    key: key.map(str::to_owned),
                    state: if running {
                        State::Pending
                    } else {
                        State::Failed("job pool is shut down".to_owned())
                    },
                    cancel: Arc::clone(&cancel),
                    progress: Arc::clone(&progress),
                },
            );
            if !running {
                // Nothing would ever run it: report the failure now instead of pending forever.
                inner.completed.push(id);
            }
            id
        };
        let metric = |what: &str| {
            self.metrics
                .as_ref()
                .map(|m| m.counter(&format!("jobs.{name}.{what}")))
        };
        if let Some(c) = metric("submitted") {
            c.inc();
        }
        if !running {
            if let Some(c) = metric("failed") {
                c.inc();
            }
            return id;
        }
        let done = [metric("completed"), metric("failed"), metric("cancelled")];
        let timing = self
            .metrics
            .as_ref()
            .map(|m| m.histogram(&format!("jobs.{name}.ms"), MS_BUCKETS));
        let ctx = JobCtx {
            id,
            cancel,
            progress,
            frame_busy: Arc::clone(&self.frame_busy),
        };
        let inner = Arc::clone(&self.inner);
        let pool = self
            .pool
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        pool.spawn(move || {
            let start = Instant::now();
            let state = if ctx.is_cancelled() {
                State::Cancelled
            } else {
                match catch_unwind(AssertUnwindSafe(|| work(&ctx))) {
                    _ if ctx.is_cancelled() => State::Cancelled,
                    Ok(Ok(value)) => State::Ready(Box::new(value)),
                    Ok(Err(error)) => State::Failed(error),
                    Err(payload) => State::Failed(
                        payload
                            .downcast_ref::<&str>()
                            .map(ToString::to_string)
                            .or_else(|| payload.downcast_ref::<String>().cloned())
                            .map_or_else(
                                || "job panicked".to_owned(),
                                |m| format!("job panicked: {m}"),
                            ),
                    ),
                }
            };
            if let Some(h) = &timing {
                h.observe(start.elapsed().as_secs_f64() * 1000.0);
            }
            let slot = match state {
                State::Ready(_) => 0,
                State::Failed(_) => 1,
                _ => 2,
            };
            if let Some(c) = &done[slot] {
                c.inc();
            }
            ctx.set_progress(1.0);
            let mut inner = lock(&inner);
            if let Some(entry) = inner.jobs.get_mut(&ctx.id.0) {
                // Rollback can reuse an ID while a discarded worker is finishing.
                if !Arc::ptr_eq(&entry.cancel, &ctx.cancel) {
                    return;
                }
                entry.state = state;
                inner.completed.push(ctx.id);
            }
        });
        drop(pool);
        // A reproducible run (`set_synchronous`): the job has finished before its submitter goes on, so every poll, progress read
        // and completion sweep answers the same whatever the threads' timing.
        if SYNCHRONOUS.load(Ordering::Relaxed) {
            while matches!(self.poll(id), JobStatus::Pending { .. }) {
                std::thread::yield_now();
            }
        }
        id
    }

    /// A job's status. Does not consume anything.
    #[must_use]
    pub fn poll(&self, id: JobId) -> JobStatus {
        let inner = lock(&self.inner);
        inner.jobs.get(&id.0).map_or(JobStatus::Unknown, status_of)
    }

    /// Runs `f` on a ready job's result, if it is ready and of type `T`.
    pub fn with_result<T: Any, R>(&self, id: JobId, f: impl FnOnce(&T) -> R) -> Option<R> {
        let inner = lock(&self.inner);
        match &inner.jobs.get(&id.0)?.state {
            State::Ready(value) => value.downcast_ref::<T>().map(f),
            _ => None,
        }
    }

    /// Removes a ready job and returns its result, if it is of type `T`.
    pub fn take_result<T: Any>(&self, id: JobId) -> Option<T> {
        let mut inner = lock(&self.inner);
        if !matches!(inner.jobs.get(&id.0)?.state, State::Ready(ref v) if v.is::<T>()) {
            return None;
        }
        let entry = remove(&mut inner, id)?;
        match entry.state {
            State::Ready(v) => v.downcast().ok().map(|b| *b),
            _ => None,
        }
    }

    /// Asks a job to stop; its result, if any, is dropped. Returns whether
    /// the job was still pending.
    pub fn cancel(&self, id: JobId) -> bool {
        let mut inner = lock(&self.inner);
        let Some(entry) = inner.jobs.get_mut(&id.0) else {
            return false;
        };
        entry.cancel.store(true, Ordering::Relaxed);
        if matches!(entry.state, State::Pending) {
            true
        } else {
            entry.state = State::Cancelled;
            false
        }
    }

    /// Forgets a job: cancels it if pending and drops its result. Returns
    /// whether it existed.
    pub fn finish(&self, id: JobId) -> bool {
        let mut inner = lock(&self.inner);
        let Some(entry) = remove(&mut inner, id) else {
            return false;
        };
        entry.cancel.store(true, Ordering::Relaxed);
        true
    }

    /// A polling consumer has already seen this completion. Retire only its
    /// notification, leaving the completion order for sweep consumers intact.
    pub fn finish_polled(&self, id: JobId) -> bool {
        let mut inner = lock(&self.inner);
        let Some(entry) = remove(&mut inner, id) else {
            return false;
        };
        entry.cancel.store(true, Ordering::Relaxed);
        inner.completed.retain(|other| *other != id);
        true
    }

    /// Ids of jobs that finished (ready, failed or cancelled) since the last
    /// call, in completion order.
    pub fn drain_completed(&self) -> Vec<JobId> {
        std::mem::take(&mut lock(&self.inner).completed)
    }

    /// Every known job, by id.
    #[must_use]
    pub fn list(&self) -> Vec<JobInfo> {
        let inner = lock(&self.inner);
        let mut rows: Vec<_> = inner
            .jobs
            .iter()
            .map(|(id, e)| JobInfo {
                id: JobId(*id),
                name: e.name.clone(),
                status: status_of(e),
            })
            .collect();
        rows.sort_by_key(|r| r.id);
        rows
    }

    /// Pending jobs.
    #[must_use]
    pub fn pending(&self) -> usize {
        lock(&self.inner)
            .jobs
            .values()
            .filter(|e| matches!(e.state, State::Pending))
            .count()
    }
}

#[cfg(feature = "serde")]
#[derive(serde::Serialize, serde::Deserialize)]
pub struct JobImage {
    next: u64,
    completed: Vec<u64>,
    by_key: HashMap<String, u64>,
    rows: Vec<(u64, String, Option<String>, bool, u32, SavedResult)>,
}

#[cfg(feature = "serde")]
#[derive(serde::Serialize, serde::Deserialize)]
enum SavedResult {
    Ready(Vec<u8>),
    Failed(String),
    Cancelled,
}

#[cfg(feature = "serde")]
impl JobRegistry {
    /// The producer finishes off-thread before the boundary. Never serialize
    /// closures, run a job twice or consume a completion to inspect it.
    pub fn checkpoint_queue<T: Any>(&self, encode: impl Fn(&T) -> Result<Vec<u8>, String>) -> Result<JobImage, String> {
        let start = std::time::Instant::now();
        loop {
            let inner = lock(&self.inner);
            if inner.jobs.values().any(|entry| matches!(entry.state, State::Pending)) {
                drop(inner);
                if start.elapsed().as_secs() >= 30 { return Err("native job did not reach the save boundary".into()); }
                std::thread::sleep(std::time::Duration::from_millis(1));
                continue;
            }
            let mut rows = Vec::new();
            for (&id, job) in &inner.jobs {
                let result = match &job.state {
                    State::Ready(value) => SavedResult::Ready(encode(value.downcast_ref::<T>().ok_or("unknown job codec")?)?),
                    State::Failed(message) => SavedResult::Failed(message.clone()),
                    State::Cancelled => SavedResult::Cancelled,
                    State::Pending => unreachable!(),
                };
                rows.push((id, job.name.clone(), job.key.clone(), job.cancel.load(Ordering::Relaxed),
                    job.progress.load(Ordering::Relaxed), result));
            }
            rows.sort_by_key(|row| row.0);
            return Ok(JobImage { next: inner.next, completed: inner.completed.iter().map(|id| id.0).collect(),
                by_key: inner.by_key.clone(), rows });
        }
    }

    pub fn restore_queue<T: Any + Send>(&self, saved: JobImage, decode: impl Fn(&[u8]) -> Result<T, String>) -> Result<(), String> {
        let mut jobs = HashMap::new();
        for (id, name, key, cancelled, progress, result) in saved.rows {
            let state = match result {
                SavedResult::Ready(data) => State::Ready(Box::new(decode(&data)?)),
                SavedResult::Failed(message) => State::Failed(message),
                SavedResult::Cancelled => State::Cancelled,
            };
            if id >= saved.next || jobs.insert(id, Entry { name, key, state,
                cancel: Arc::new(AtomicBool::new(cancelled)), progress: Arc::new(AtomicU32::new(progress)) }).is_some() {
                return Err("invalid native job identity".into());
            }
        }
        let mut inner = lock(&self.inner);
        for entry in inner.jobs.values() {
            entry.cancel.store(true, Ordering::Relaxed);
        }
        *inner = Inner { next: saved.next, jobs, by_key: saved.by_key, completed: saved.completed.into_iter().map(JobId).collect() };
        Ok(())
    }
}

fn remove(inner: &mut Inner, id: JobId) -> Option<Entry> {
    let entry = inner.jobs.remove(&id.0)?;
    if let Some(key) = &entry.key {
        if inner.by_key.get(key) == Some(&id.0) {
            inner.by_key.remove(key);
        }
    }
    Some(entry)
}

fn status_of(e: &Entry) -> JobStatus {
    match &e.state {
        State::Pending if e.cancel.load(Ordering::Relaxed) => JobStatus::Cancelled,
        State::Pending => JobStatus::Pending {
            progress: f32::from_bits(e.progress.load(Ordering::Relaxed)),
        },
        State::Ready(_) => JobStatus::Ready,
        State::Failed(error) => JobStatus::Failed(error.clone()),
        State::Cancelled => JobStatus::Cancelled,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::mpsc;

    fn wait(reg: &JobRegistry, id: JobId) -> JobStatus {
        let start = Instant::now();
        loop {
            let s = reg.poll(id);
            if !matches!(s, JobStatus::Pending { .. }) || start.elapsed() > Duration::from_secs(10)
            {
                return s;
            }
            std::thread::yield_now();
        }
    }

    #[test]
    fn restart_after_shutdown_runs_jobs_again() {
        let reg = JobRegistry::new(1).unwrap();
        reg.shutdown();
        let lost = reg.submit("lost", None, |_| Ok(1u32));
        assert!(
            matches!(reg.poll(lost), JobStatus::Failed(_)),
            "a submit while shut down fails instead of waiting forever"
        );
        reg.restart(1).unwrap();
        let id = reg.submit("after", None, |_| Ok(2u32));
        assert_eq!(
            wait(&reg, id),
            JobStatus::Ready,
            "a restarted pool runs jobs"
        );
        reg.shutdown();
    }

    #[test]
    fn reset_forgets_the_last_round_and_keeps_counting() {
        let reg = JobRegistry::new(1).unwrap();
        let (tx, rx) = mpsc::channel::<()>();
        let (started, ready) = mpsc::channel();
        let running = reg.submit("slow", Some("k"), move |ctx| {
            started.send(()).unwrap();
            rx.recv().unwrap();
            ctx.checkpoint().map_err(|e| e.to_string())?;
            Ok(1u8)
        });
        ready.recv_timeout(std::time::Duration::from_secs(5)).unwrap();
        let done = reg.submit("done", None, |_| Ok(2u8));
        // The single job thread is busy with `slow`, so `done` is still queued behind it.
        reg.reset();
        assert_eq!(reg.poll(running), JobStatus::Unknown);
        assert_eq!(reg.poll(done), JobStatus::Unknown);
        assert!(reg.list().is_empty());
        assert!(reg.drain_completed().is_empty());
        tx.send(()).unwrap();
        let next = reg.submit("next", Some("k"), |_| Ok(3u8));
        assert!(next > done, "ids are never reused");
        assert_eq!(wait(&reg, next), JobStatus::Ready);
        let start = Instant::now();
        while reg.drain_completed() != vec![next] {
            assert!(
                start.elapsed() < Duration::from_secs(10),
                "a job from the last round completed into this one"
            );
            std::thread::yield_now();
        }
        reg.shutdown();
    }

    #[test]
    fn polling_one_station_preserves_other_completions() {
        let reg = JobRegistry::new(2).unwrap();
        let a = reg.submit("port", None, |_| Ok(1u32));
        let b = reg.submit("port", None, |_| Ok(2u32));
        assert_eq!(wait(&reg, a), JobStatus::Ready);
        assert_eq!(wait(&reg, b), JobStatus::Ready);
        assert!(reg.finish_polled(a));
        assert!(!reg.finish_polled(a));
        assert_eq!(reg.drain_completed(), vec![b]);
        assert_eq!(reg.take_result::<u32>(b), Some(2));
        reg.shutdown();
    }

    #[cfg(feature = "serde")]
    #[test]
    fn rollback_discards_late_completion_for_reused_id() {
        let reg = JobRegistry::new(1).unwrap();
        let saved = reg.checkpoint_queue::<Vec<u8>>(|data| Ok(data.clone())).unwrap();
        let (started, ready) = mpsc::channel();
        let (resume, paused) = mpsc::channel();
        let old = reg.submit("old", None, move |_| {
            started.send(()).unwrap();
            paused.recv().unwrap();
            Ok(1u8)
        });
        ready.recv_timeout(std::time::Duration::from_secs(5)).unwrap();
        reg.restore_queue::<Vec<u8>>(saved, |bytes| Ok(bytes.to_vec())).unwrap();
        let new = reg.submit("new", None, |_| Ok(2u8));
        assert_eq!(old, new);
        resume.send(()).unwrap();
        reg.shutdown();
        assert_eq!(reg.drain_completed(), vec![new]);
        assert_eq!(reg.take_result::<u8>(new), Some(2));
    }

    #[cfg(feature = "serde")]
    #[test]
    fn checkpoint_preserves_pending_completion_once() {
        let reg = JobRegistry::new(1).unwrap();
        let id = reg.submit("layout", None, |_| Ok(vec![2u8, 7]));
        let saved = reg.checkpoint_queue::<Vec<u8>>(|data| Ok(data.clone())).unwrap();
        reg.restore_queue::<Vec<u8>>(saved, |bytes| Ok(bytes.to_vec())).unwrap();
        assert_eq!(reg.drain_completed(), vec![id]);
        assert!(reg.drain_completed().is_empty());
        assert_eq!(reg.take_result::<Vec<u8>>(id), Some(vec![2, 7]));
        assert_ne!(reg.submit("layout", None, |_| Ok(0u8)), id);
        reg.shutdown();
    }

    #[test]
    fn submit_poll_take() {
        let metrics = Arc::new(MetricsRegistry::new());
        let reg = JobRegistry::new(2)
            .unwrap()
            .with_metrics(Arc::clone(&metrics));
        let id = reg.submit("sum", None, |ctx| {
            ctx.set_progress(0.5);
            ctx.checkpoint().map_err(|e| e.to_string())?;
            Ok((1..=10u32).sum::<u32>())
        });
        assert_eq!(wait(&reg, id), JobStatus::Ready);
        assert_eq!(reg.with_result(id, |v: &u32| *v), Some(55));
        assert_eq!(reg.take_result::<String>(id), None, "wrong type keeps it");
        assert_eq!(reg.take_result::<u32>(id), Some(55));
        assert_eq!(reg.poll(id), JobStatus::Unknown);
        assert_eq!(reg.drain_completed(), vec![id]);
        assert_eq!(metrics.counter("jobs.sum.completed").get(), 1);
    }

    #[test]
    fn failures_and_panics_are_reported() {
        let reg = JobRegistry::new(1).unwrap();
        let a = reg.submit::<(), _>("bad", None, |_| Err("nope".into()));
        let b = reg.submit::<(), _>("boom", None, |_| panic!("kaboom"));
        assert_eq!(wait(&reg, a), JobStatus::Failed("nope".into()));
        assert_eq!(
            wait(&reg, b),
            JobStatus::Failed("job panicked: kaboom".into())
        );
    }

    #[test]
    fn cancel_and_supersede_drop_results() {
        let reg = JobRegistry::new(2).unwrap();
        let (tx, rx) = mpsc::channel::<()>();
        let (started, ready) = mpsc::channel();
        let first = reg.submit("plan", Some("station"), move |ctx| {
            started.send(()).unwrap();
            rx.recv().unwrap();
            ctx.checkpoint().map_err(|e| e.to_string())?;
            Ok(1u8)
        });
        ready.recv_timeout(Duration::from_secs(5)).unwrap();
        let second = reg.submit("plan", Some("station"), |_| Ok(2u8));
        assert_eq!(reg.poll(first), JobStatus::Cancelled);
        tx.send(()).unwrap();
        assert_eq!(wait(&reg, second), JobStatus::Ready);
        let start = Instant::now();
        while !reg.drain_completed().contains(&first) {
            assert!(start.elapsed() < Duration::from_secs(10));
            std::thread::yield_now();
        }
        assert_eq!(reg.poll(first), JobStatus::Cancelled);
        assert_eq!(reg.with_result(first, |v: &u8| *v), None);
        assert!(reg.finish(first));
        assert!(!reg.finish(first));
    }

    #[test]
    fn checkpoint_yields_to_frames() {
        let reg = JobRegistry::new(1).unwrap();
        reg.set_frame_busy(true);
        let id = reg.submit("wait", None, |ctx| {
            ctx.checkpoint().map_err(|e| e.to_string())?;
            Ok(())
        });
        std::thread::sleep(Duration::from_millis(30));
        assert!(
            matches!(reg.poll(id), JobStatus::Pending { .. }),
            "a job must not pass a checkpoint while a frame runs"
        );
        reg.set_frame_busy(false);
        assert_eq!(wait(&reg, id), JobStatus::Ready);
    }
}
