//! Request-local disk access. Resident acceptance does not open or scan the cache.
#[path = "lazy_disk_batch.rs"]
mod batch;
pub use batch::{PendingBatch, TakenBatch};
use std::{
    path::PathBuf,
    sync::{Arc, Mutex, OnceLock},
};

pub struct LazyDisk {
    root: Option<PathBuf>,
    batch: Mutex<batch::State>,
    writer: OnceLock<Result<Arc<dm_cache::Cache>, String>>,
    snapshot: OnceLock<Option<Arc<dm_cache::CacheSnapshot>>>,
}
/// A segment that served a record is touched (at most hourly) when the request that used it ends, so the cache directory's
/// modification times mean "last used" and the daemon's size budget (`daemon::cache_gc`) evicts what nothing has used lately.
const TOUCH_INTERVAL: std::time::Duration = std::time::Duration::from_secs(3600);
/// Every snapshot a handle opened in this process and still alive, for a process that leaves its state to the exit
/// (`touch_open_snapshots`). Dropped handles touched theirs already; their entries no longer upgrade and are pruned.
static OPENED: Mutex<Vec<std::sync::Weak<dm_cache::CacheSnapshot>>> = Mutex::new(Vec::new());
/// Touch the used segments of every snapshot still open, as dropping its handles would: for a process that exits without
/// freeing them (`request_runner::run_build_in_exiting_process`).
pub fn touch_open_snapshots() {
    let opened: Vec<_> = OPENED
        .lock()
        .unwrap_or_else(|error| error.into_inner())
        .iter()
        .filter_map(std::sync::Weak::upgrade)
        .collect();
    for snapshot in opened {
        snapshot.touch_used_segments(std::time::SystemTime::now(), TOUCH_INTERVAL);
    }
}
impl Drop for LazyDisk {
    fn drop(&mut self) {
        if let Some(Some(snapshot)) = self.snapshot.get() {
            snapshot.touch_used_segments(std::time::SystemTime::now(), TOUCH_INTERVAL);
        }
    }
}
impl LazyDisk {
    #[cfg(test)]
    pub(crate) fn is_opened(&self) -> bool {
        self.writer.get().is_some()
    }
    pub fn new(root: PathBuf) -> Self {
        Self {
            root: Some(root),
            batch: Mutex::new(batch::State::Dormant),
            writer: OnceLock::new(),
            snapshot: OnceLock::new(),
        }
    }
    /// The cache root this handle writes (a captured snapshot has none).
    pub fn root(&self) -> Option<&std::path::Path> {
        self.root.as_deref()
    }
    pub fn from_snapshot(snapshot: Arc<dm_cache::CacheSnapshot>) -> Self {
        Self {
            root: None,
            batch: Mutex::new(batch::State::Dormant),
            writer: OnceLock::new(),
            snapshot: OnceLock::from(Some(snapshot)),
        }
    }
    pub fn writer(&self) -> Result<&Arc<dm_cache::Cache>, &str> {
        self.writer
            .get_or_init(|| {
                let root = self
                    .root
                    .as_ref()
                    .ok_or("captured snapshot has no independent writer")?;
                // The previous request of this root may still be publishing its batch in the background.
                crate::cache_flush::wait(root);
                dm_cache::Cache::open(root.clone(), dm_cache::Limits::default())
                    .map(Arc::new)
                    .map_err(|error| error.to_string())
            })
            .as_ref()
            .map_err(String::as_str)
    }
    pub fn snapshot(&self) -> Option<&Arc<dm_cache::CacheSnapshot>> {
        self.snapshot
            .get_or_init(|| {
                // Only complete, atomically published .seg files are
                // visible to Cache::snapshot. A request can miss pending
                // records and compute them again. It must never join a
                // previous build's writer to read immutable records.
                let _timer = dm_profile::detail_timer("cache.open_committed");
                let result = self.root.as_ref()
                    .ok_or_else(|| "snapshot without a cache root".to_string())
                    .and_then(|root| dm_cache::Cache::open(root.clone(), dm_cache::Limits::default())
                        .and_then(|cache| cache.snapshot()).map_err(|error| error.to_string()));
                match result {
                    Ok(snapshot) => {
                        let snapshot = Arc::new(snapshot);
                        let mut opened = OPENED.lock().unwrap_or_else(|error| error.into_inner());
                        opened.retain(|held| held.strong_count() > 0);
                        opened.push(Arc::downgrade(&snapshot));
                        Some(snapshot)
                    }
                    Err(error) => {
                        crate::daemon_eprintln!(
                            "native cache unavailable: {error}; compiling fresh"
                        );
                        None
                    }
                }
            })
            .as_ref()
    }
    /// Cheap optional lookups can decline even the scan of committed
    /// segments during a flush. A later mandatory lookup is still free to
    /// open a snapshot without waiting for the writer.
    pub fn snapshot_without_waiting(&self) -> Option<&Arc<dm_cache::CacheSnapshot>> {
        if self.snapshot.get().is_none()
            && self.writer.get().is_none()
            && self.root.as_deref().is_some_and(crate::cache_flush::in_flight)
        {
            return None;
        }
        self.snapshot()
    }
    /// Observing used keys must never trigger a scan on a resident-only request.
    pub fn loaded_snapshot(&self) -> Option<&Arc<dm_cache::CacheSnapshot>> {
        self.snapshot.get().and_then(Option::as_ref)
    }
    pub fn publish(&self, records: &[dm_cache::Record]) -> Result<u128, dm_cache::CacheError> {
        if self.root.is_none() {
            return self
                .loaded_snapshot()
                .expect("captured snapshot")
                .publish(records);
        }
        self.writer()
            .map_err(|error| dm_cache::CacheError::Invalid(error.into()))?
            .publish(records)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    struct Temporary(PathBuf);
    impl Temporary {
        fn new() -> Self {
            let unique = std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos();
            Self(
                crate::test_scratch::root()
                    .join(format!("lazy-disk-{}-{unique}", std::process::id())),
            )
        }
    }
    impl Drop for Temporary {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }
    #[test]
    fn unopened_handle_and_writer_only_append_do_not_scan() {
        let directory = Temporary::new();
        let disk = LazyDisk::new(directory.0.clone());
        assert!(!disk.is_opened());
        assert!(!directory.0.exists());
        assert!(disk.loaded_snapshot().is_none());
        let record = dm_cache::Record {
            key: dm_cache::RecordKey {
                stage: 1,
                version: 1,
                content: 7,
            },
            symbols: Vec::new(),
            payload: Arc::from(&b"computed"[..]),
        };
        disk.publish(&[record.clone()]).unwrap();
        assert!(disk.is_opened());
        assert!(disk.loaded_snapshot().is_none());
        let first = disk.snapshot().unwrap();
        let second = disk.snapshot().unwrap();
        assert!(Arc::ptr_eq(first, second));
        assert_eq!(
            first.get(record.key, |_, _| Ok(())).unwrap().payload,
            record.payload.as_ref()
        );
    }
    #[test]
    fn committed_reads_progress_while_the_writer_is_blocked() {
        let directory = Temporary::new();
        let root = directory.0.clone();
        let key = dm_cache::RecordKey { stage: 2, version: 1, content: 42 };
        LazyDisk::new(root.clone()).publish(&[dm_cache::Record {
            key, symbols: Vec::new(), payload: Arc::from(&b"ready"[..]),
        }]).unwrap();
        let (release, gate) = std::sync::mpsc::channel::<()>();
        crate::cache_flush::defer(root.clone(), "blocked", move || {
            let _ = gate.recv();
            Ok("held".into())
        });
        let (tx, rx) = std::sync::mpsc::channel();
        let reader_root = root.clone();
        let reader = std::thread::spawn(move || {
            let disk = LazyDisk::new(reader_root);
            let found = disk.snapshot().unwrap().get(key, |_, _| Ok(())).unwrap();
            tx.send((found.payload.to_vec(), disk.is_opened())).unwrap();
        });
        let read = rx.recv_timeout(std::time::Duration::from_secs(5));
        release.send(()).unwrap();
        crate::cache_flush::wait(&root);
        reader.join().unwrap();
        assert_eq!(read.unwrap(), (b"ready".to_vec(), false));
    }
    #[test]
    fn opening_the_cache_waits_for_the_previous_requests_background_flush() {
        let directory = Temporary::new();
        let root = directory.0.clone();
        let (release, gate) = std::sync::mpsc::channel::<()>();
        let finished = Arc::new(std::sync::atomic::AtomicBool::new(false));
        let flushed = Arc::clone(&finished);
        crate::cache_flush::defer(root.clone(), "test", move || {
            let _ = gate.recv();
            flushed.store(true, std::sync::atomic::Ordering::SeqCst);
            Ok("held".into())
        });
        // The next request of the same root opens its cache on another thread: it must not get past the flush.
        let (opened, opened_rx) = std::sync::mpsc::channel::<bool>();
        let seen = Arc::clone(&finished);
        let next_root = root.clone();
        std::thread::spawn(move || {
            let disk = LazyDisk::new(next_root);
            let ok = disk.writer().is_ok();
            let _ = opened.send(ok && seen.load(std::sync::atomic::Ordering::SeqCst));
        });
        assert!(opened_rx.recv_timeout(std::time::Duration::from_millis(300)).is_err(), "the cache opened during the flush");
        release.send(()).unwrap();
        assert!(opened_rx.recv_timeout(std::time::Duration::from_secs(10)).unwrap(), "opened before the flush finished");
    }
    /// A process that leaves its handles to the exit (`run_build_in_exiting_process`) still marks the segments it read.
    #[test]
    fn a_handle_left_to_the_process_exit_still_touches_what_it_read() {
        let directory = Temporary::new();
        let record = dm_cache::Record {
            key: dm_cache::RecordKey { stage: 1, version: 1, content: 11 },
            symbols: Vec::new(),
            payload: Arc::from(&b"read later"[..]),
        };
        LazyDisk::new(directory.0.clone()).publish(&[record.clone()]).unwrap();
        fn files(root: &std::path::Path, out: &mut Vec<PathBuf>) {
            for entry in std::fs::read_dir(root).unwrap().flatten() {
                let path = entry.path();
                if path.is_dir() {
                    files(&path, out);
                } else {
                    out.push(path);
                }
            }
        }
        let mut all = Vec::new();
        files(&directory.0, &mut all);
        let old = std::time::SystemTime::now() - std::time::Duration::from_secs(4 * 3600);
        for path in &all {
            std::fs::OpenOptions::new().write(true).open(path).unwrap().set_modified(old).unwrap();
        }
        let recent = |all: &[PathBuf]| {
            all.iter().any(|path| {
                std::fs::metadata(path).unwrap().modified().unwrap() > old + std::time::Duration::from_secs(3600)
            })
        };
        let disk = LazyDisk::new(directory.0.clone());
        assert_eq!(
            disk.snapshot().unwrap().get(record.key, |_, _| Ok(())).unwrap().payload,
            record.payload.as_ref()
        );
        std::mem::forget(disk);
        assert!(!recent(&all), "nothing touched before the exit hook");
        touch_open_snapshots();
        assert!(recent(&all), "the segment that served the record was not touched");
    }
    /// An optional reader (`PreparedSourceDisk`) never waits for the previous request's flush; once it has finished, it opens.
    #[test]
    fn a_reader_that_must_not_wait_skips_the_cache_while_its_flush_is_in_flight() {
        let directory = Temporary::new();
        let root = directory.0.clone();
        let (release, gate) = std::sync::mpsc::channel::<()>();
        crate::cache_flush::defer(root.clone(), "test", move || {
            let _ = gate.recv();
            Ok("held".into())
        });
        let disk = LazyDisk::new(root.clone());
        assert!(disk.snapshot_without_waiting().is_none(), "opened while the flush was in flight");
        release.send(()).unwrap();
        crate::cache_flush::wait(&root);
        assert!(disk.snapshot_without_waiting().is_some());
    }
    /// A request stages its batch while the previous request's batch of the root is still being published (a daemon's first
    /// edit after a whole compile): nothing waits for that flush, and the deferred publication of the held records lands after
    /// it, readable by the next request.
    #[test]
    fn a_batch_staged_during_the_previous_flush_does_not_wait_and_is_published_after_it() {
        let directory = Temporary::new();
        let root = directory.0.clone();
        let (release, gate) = std::sync::mpsc::channel::<()>();
        crate::cache_flush::defer(root.clone(), "test", move || {
            let _ = gate.recv();
            Ok("held".into())
        });
        let record = dm_cache::Record {
            key: dm_cache::RecordKey { stage: 1, version: 1, content: 21 },
            symbols: Vec::new(),
            payload: Arc::from(&b"staged during a flush"[..]),
        };
        let (done, done_rx) = std::sync::mpsc::channel();
        let staged_root = root.clone();
        let staged = record.clone();
        std::thread::spawn(move || {
            let disk = LazyDisk::new(staged_root.clone());
            let attempt = disk.batch_attempt();
            disk.append_records(vec![staged]).unwrap();
            let taken = disk.take_batch().unwrap();
            drop(attempt);
            let _ = done.send(taken);
        });
        let taken = done_rx.recv_timeout(std::time::Duration::from_secs(5)).expect("staging waited for the flush");
        let batch = match taken {
            batch::TakenBatch::Spool(batch @ batch::PendingBatch::Records { .. }) => batch,
            batch::TakenBatch::Spool(batch::PendingBatch::Spool(_)) => panic!("the cache was opened during the flush"),
            batch::TakenBatch::Report(_) => panic!("the staged record was dropped"),
        };
        // Published as a deferred flush after the one in flight.
        crate::cache_flush::defer(root.clone(), "test", move || batch.finish().map(|report| format!("{report:?}")));
        release.send(()).unwrap();
        crate::cache_flush::wait(&root);
        let next = LazyDisk::new(root);
        assert_eq!(next.snapshot().unwrap().get(record.key, |_, _| Ok(())).unwrap().payload, record.payload.as_ref());
    }
    /// A one-shot caller that finishes its batch itself publishes the held records too (after the flush).
    #[test]
    fn a_held_batch_finished_in_place_is_published_after_the_flush() {
        let directory = Temporary::new();
        let root = directory.0.clone();
        let (release, gate) = std::sync::mpsc::channel::<()>();
        crate::cache_flush::defer(root.clone(), "test", move || {
            let _ = gate.recv();
            Ok("held".into())
        });
        let record = dm_cache::Record {
            key: dm_cache::RecordKey { stage: 1, version: 1, content: 22 },
            symbols: Vec::new(),
            payload: Arc::from(&b"finished in place"[..]),
        };
        let disk = LazyDisk::new(root.clone());
        let attempt = disk.batch_attempt();
        disk.append_records(vec![record.clone()]).unwrap();
        assert!(!disk.is_opened(), "staging opened the cache during the flush");
        let releaser = std::thread::spawn(move || {
            std::thread::sleep(std::time::Duration::from_millis(100));
            release.send(()).unwrap();
        });
        let report = disk.finish_batch().unwrap();
        drop(attempt);
        releaser.join().unwrap();
        assert_eq!(report.records, 1);
        assert_eq!(
            LazyDisk::new(root).snapshot().unwrap().get(record.key, |_, _| Ok(())).unwrap().payload,
            record.payload.as_ref()
        );
    }
    #[test]
    fn failed_open_is_attempted_once_and_next_request_can_retry() {
        let directory = Temporary::new();
        std::fs::create_dir_all(&directory.0).unwrap();
        let root = directory.0.join("cache");
        std::fs::write(&root, b"not a directory").unwrap();
        let disk = LazyDisk::new(root.clone());
        assert!(disk.snapshot().is_none());
        std::fs::remove_file(&root).unwrap();
        assert!(disk.snapshot().is_none());
        assert!(!root.exists());
        assert!(LazyDisk::new(root).snapshot().is_some());
    }
}
