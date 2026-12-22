//! One request spool shared by every semantic producer. Append never publishes.
use super::*;
pub(super) enum State {
    Dormant,
    /// Records held while the previous request's batch of this root is still being published in the background: opening the
    /// cache for a spool waits for that flush (seconds after a whole compile), and nothing in this request reads them.
    Buffered { records: Vec<dm_cache::Record>, bytes: usize },
    Open(dm_cache::BatchSpool),
    Failed(String),
    Finished,
}
/// Held records beyond this open the cache (waiting for the flush) and go to a spool.
const BUFFER_LIMIT: usize = 256 << 20;
/// A closed batch: nothing to publish, or the batch to publish.
pub enum TakenBatch {
    Report(dm_cache::BatchReport),
    Spool(PendingBatch),
}
/// A closed batch to publish: a spool, or records held while a flush was in flight (`State::Buffered`), published by opening
/// the cache then (a deferred flush runs after the previous flush of its root, so it no longer waits).
pub enum PendingBatch {
    Spool(dm_cache::BatchSpool),
    Records { root: std::path::PathBuf, records: Vec<dm_cache::Record> },
}
impl PendingBatch {
    pub fn finish(self) -> Result<dm_cache::BatchReport, String> {
        match self {
            Self::Spool(spool) => spool.finish().map_err(|error| error.to_string()),
            Self::Records { root, records } => {
                // Run as a deferred flush of `root` (after the previous one): waiting for flushes here would wait for itself.
                let cache = dm_cache::Cache::open(root, dm_cache::Limits::default()).map_err(|error| error.to_string())?;
                let mut spool = cache.batch_spool().map_err(|error| error.to_string())?;
                for record in records {
                    spool.append(record).map_err(|error| error.to_string())?;
                }
                spool.finish().map_err(|error| error.to_string())
            }
        }
    }
}
pub struct Attempt<'a>(&'a LazyDisk);
impl Drop for Attempt<'_> {
    fn drop(&mut self) {
        let mut state = self
            .0
            .batch
            .lock()
            .unwrap_or_else(|error| error.into_inner());
        if !matches!(*state, State::Finished) {
            // Failure/panic/cancellation invalidates escaped producer handles too.
            *state = State::Failed("cache request ended without completion".into());
        }
    }
}
impl LazyDisk {
    pub fn batch_attempt(&self) -> Attempt<'_> {
        Attempt(self)
    }

    pub fn append_records(&self, mut records: Vec<dm_cache::Record>) -> Result<(), String> {
        if records.is_empty() {
            return Ok(());
        }
        // Prepare bounded groups on the producer. Only the spool's ordered
        // validation and writes require the request lock. Keep large imports
        // streaming, and avoid allocating a vector for one-record producers.
        let single = if records.len() == 1 {
            records.pop().map(dm_cache::PreparedAppend::new)
        } else {
            None
        };
        let group = if records.len() > 1 && records.len() <= 4096
            && records.iter().map(|r| r.payload.len()).sum::<usize>() <= 512 * 1024
        {
            std::mem::take(&mut records).into_iter()
                .map(dm_cache::PreparedAppend::new).collect::<Vec<_>>()
        } else {
            Vec::new()
        };
        let prepared = single.into_iter().chain(group);
        let mut state = self
            .batch
            .lock()
            .map_err(|_| "cache batch lock poisoned".to_owned())?;
        let held = self
            .root
            .as_deref()
            .is_some_and(|root| self.writer.get().is_none() && crate::cache_flush::in_flight(root));
        if held && matches!(*state, State::Dormant) {
            *state = State::Buffered { records: Vec::new(), bytes: 0 };
        }
        if let State::Buffered { records: held, bytes } = &mut *state {
            records.extend(prepared.map(dm_cache::PreparedAppend::into_record));
            *bytes += records.iter().map(|record| record.payload.len()).sum::<usize>();
            held.extend(records);
            if *bytes <= BUFFER_LIMIT {
                return Ok(());
            }
            // Too much to hold: open the cache (waiting for the flush) and spool what is held.
            let records = std::mem::take(held);
            *state = State::Dormant;
            drop(state);
            self.writer().map_err(str::to_owned)?;
            return self.append_records(records);
        }
        if matches!(*state, State::Dormant) {
            let opened = if self.root.is_none() {
                self.loaded_snapshot()
                    .ok_or("captured cache snapshot missing")
                    .map_err(str::to_owned)
                    .and_then(|snapshot| snapshot.batch_spool().map_err(|error| error.to_string()))
            } else {
                self.writer()
                    .map_err(str::to_owned)
                    .and_then(|cache| cache.batch_spool().map_err(|error| error.to_string()))
            };
            *state = match opened {
                Ok(spool) => State::Open(spool),
                Err(error) => State::Failed(error),
            };
        }
        match &mut *state {
            State::Open(spool) => {
                let append = || {
                    for append in prepared {
                        spool.append_prepared(append)?;
                    }
                    records.into_iter().try_for_each(|record| spool.append(record))
                };
                if let Err(error) = append() {
                    let error = error.to_string();
                    // Drop failed private files immediately; future calls fail closed.
                    *state = State::Failed(error.clone());
                    return Err(error);
                }
                Ok(())
            }
            State::Failed(error) => Err(error.clone()),
            State::Finished => Err("cache batch already finished".into()),
            State::Dormant | State::Buffered { .. } => unreachable!(),
        }
    }
    /// Spool the held records now (opening the cache, so after the flush that was in flight): for a caller that publishes here.
    fn spool_held(&self) -> Result<(), String> {
        let held = {
            let mut state = self.batch.lock().map_err(|_| "cache batch lock poisoned".to_owned())?;
            match &mut *state {
                State::Buffered { records, .. } => {
                    let records = std::mem::take(records);
                    *state = State::Dormant;
                    records
                }
                _ => return Ok(()),
            }
        };
        if held.is_empty() {
            return Ok(());
        }
        // The writer opens past the flush; the records go to a spool as if appended now.
        self.writer().map_err(str::to_owned)?;
        self.append_records(held)
    }
    pub fn visit_batch_storage(&self, visitor: impl FnMut(dm_cache::BatchStorageView)) {
        let state = self.batch.lock().unwrap_or_else(|error| error.into_inner());
        if let State::Open(spool) = &*state {
            spool.visit_storage(visitor);
        }
    }
    /// As [`Self::finish_batch`] for a caller that publishes in the background: the batch is closed to producers here (so the
    /// request's own end cannot invalidate it) and the spool, whose publication is the expensive part, is handed back.
    pub fn take_batch(&self) -> Result<TakenBatch, String> {
        let mut state = self
            .batch
            .lock()
            .map_err(|_| "cache batch lock poisoned".to_owned())?;
        match std::mem::replace(&mut *state, State::Finished) {
            State::Dormant => Ok(TakenBatch::Report(dm_cache::BatchReport::default())),
            State::Buffered { records, .. } if records.is_empty() => Ok(TakenBatch::Report(dm_cache::BatchReport::default())),
            State::Buffered { records, .. } => match self.root.clone() {
                Some(root) => Ok(TakenBatch::Spool(PendingBatch::Records { root, records })),
                None => Err("held cache records without a root".into()),
            },
            State::Open(spool) => Ok(TakenBatch::Spool(PendingBatch::Spool(spool))),
            State::Failed(error) => Err(error),
            State::Finished => Err("cache batch already finished".into()),
        }
    }
    /// The request coordinator alone calls this after successful output publication.
    /// All producers must have joined; completion is terminal, including failure.
    pub fn finish_batch(&self) -> Result<dm_cache::BatchReport, String> {
        self.spool_held()?;
        let mut state = self
            .batch
            .lock()
            .map_err(|_| "cache batch lock poisoned".to_owned())?;
        match std::mem::replace(&mut *state, State::Finished) {
            State::Dormant | State::Buffered { .. } => Ok(dm_cache::BatchReport::default()),
            State::Open(spool) => spool.finish().map_err(|error| error.to_string()),
            State::Failed(error) => Err(error),
            State::Finished => Err("cache batch already finished".into()),
        }
    }
}
#[cfg(test)]
#[path = "lazy_disk_batch_tests.rs"]
mod tests;
