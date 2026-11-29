//! Small keyed records a request reads from the disk cache and stages with its own batch (published only when the build
//! publishes): process-local memos that a new process would otherwise rebuild from nothing (`source_checks`).
use std::sync::{Arc, Mutex};

pub struct StoredRecords {
    disk: Arc<crate::runner_disk::LazyDisk>,
    pending: Mutex<Vec<dm_cache::Record>>,
}
impl StoredRecords {
    pub fn new(disk: Arc<crate::runner_disk::LazyDisk>) -> Self {
        Self { disk, pending: Mutex::new(Vec::new()) }
    }
    /// The newest stored record of `key` that `admit` accepts. Never waits for the previous request's background flush (the
    /// memo is then rebuilt, as without a record).
    pub fn get<T>(&self, key: dm_cache::RecordKey, admit: impl Fn(&[u8]) -> Option<T>) -> Option<T> {
        let snapshot = self.disk.snapshot_without_waiting()?;
        let found = std::cell::RefCell::new(None);
        snapshot.get_candidate(key, |bytes, _| {
            let value = admit(bytes);
            let accepted = value.is_some();
            *found.borrow_mut() = value;
            Ok(accepted)
        })?;
        found.into_inner()
    }
    pub fn put(&self, key: dm_cache::RecordKey, payload: Vec<u8>) {
        self.pending
            .lock()
            .unwrap_or_else(|error| error.into_inner())
            .push(dm_cache::Record { key, symbols: Vec::new(), payload: payload.into() });
    }
    pub fn take_pending(&self) -> Vec<dm_cache::Record> {
        std::mem::take(&mut *self.pending.lock().unwrap_or_else(|error| error.into_inner()))
    }
}
