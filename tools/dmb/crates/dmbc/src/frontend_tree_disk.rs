//! Resolved front ends on disk (cache stage 14), the `dm_tree::frontend::StoredTrees` of a request.
//!
//! A request whose semantic state has no retained entry (a one-shot compile, a new daemon session) restores the stored
//! entry of its skeleton rows and engine seed instead of resolving the tree again; `RetainedSemanticTree::resolve` admits
//! it by the comparison a retained session makes (the same rows, ordered symbols and engine). A tree resolved without a
//! predecessor is encoded on a helper thread and staged with the request's cache batch (published only when the build
//! publishes). Off for verification captures and `--no-cache`.
use std::sync::{Arc, Mutex};

const TREE_STAGE: u32 = 14;

pub struct FrontendTreeDisk {
    disk: Arc<crate::runner_disk::LazyDisk>,
    encodes: Mutex<Vec<std::thread::JoinHandle<Result<(), String>>>>,
}
impl FrontendTreeDisk {
    pub fn new(disk: Arc<crate::runner_disk::LazyDisk>) -> Self {
        Self { disk, encodes: Mutex::new(Vec::new()) }
    }
    fn record_key(key: u128) -> dm_cache::RecordKey {
        dm_cache::RecordKey { stage: TREE_STAGE, version: dm_tree::frontend::STORED_TREE_VERSION, content: key }
    }
    /// Waits for the encodes still running (each stages its record into the request's batch itself). Nothing is left
    /// pending here; the result keeps the shape of the other stores' `take_pending`.
    pub fn take_pending(&self) -> Vec<dm_cache::Record> {
        let encodes = std::mem::take(&mut *self.encodes.lock().unwrap_or_else(|error| error.into_inner()));
        for handle in encodes {
            match handle.join() {
                Ok(Ok(())) => {}
                Ok(Err(error)) => crate::daemon_eprintln!("frontend stored tree staging skipped: {error}"),
                Err(_) => crate::daemon_eprintln!("frontend stored tree staging skipped: the encode panicked"),
            }
        }
        Vec::new()
    }
}
impl dm_tree::frontend::StoredTrees for FrontendTreeDisk {
    fn load(&self, key: u128, admit: &mut dyn FnMut(&[u8]) -> bool) {
        // Never wait for the previous request's background flush: the tree is resolved instead.
        let Some(snapshot) = self.disk.snapshot_without_waiting() else {
            return;
        };
        let started = std::time::Instant::now();
        let first = std::cell::Cell::new(None);
        let admit = std::cell::RefCell::new(admit);
        snapshot.get_candidate(Self::record_key(key), |bytes, _| {
            if first.get().is_none() {
                first.set(Some(started.elapsed()));
            }
            Ok((admit.borrow_mut())(bytes))
        });
        if let Some(lookup) = first.get() {
            dm_tree::change_set::record_outcome(format!(
                "frontend stored tree lookup (read and unpack): {:.3}s",
                lookup.as_secs_f64()
            ));
        }
    }
    /// Encodes and stages on a helper thread at low priority, while the request goes on: the record (130 MB for the
    /// production tree) is packed into the spool there and freed, instead of being held until the request's cache flush.
    fn store(&self, key: u128, encode: Box<dyn FnOnce() -> Option<Vec<u8>> + Send>) {
        let disk = Arc::clone(&self.disk);
        let request = dm_profile::RequestContext::capture();
        let handle = std::thread::Builder::new().name("dmb-tree-encode".into()).spawn(move || {
            lower_current_thread();
            let _request = request.as_ref().and_then(|request| request.enter().ok());
            let _stage = _request.as_ref().map(|_| dm_profile::stage("frontend_tree.encode"));
            let Some(payload) = encode() else {
                return Ok(());
            };
            let record = dm_cache::Record { key: Self::record_key(key), symbols: Vec::new(), payload: payload.into() };
            disk.append_records(vec![record])
        });
        if let Ok(handle) = handle {
            self.encodes.lock().unwrap_or_else(|error| error.into_inner()).push(handle);
        }
    }
}

/// THREAD_PRIORITY_LOWEST for the encode thread: it must not take time from the request's lowering workers.
#[cfg(windows)]
fn lower_current_thread() {
    use std::ffi::c_void;
    #[link(name = "kernel32")]
    extern "system" {
        fn GetCurrentThread() -> *mut c_void;
        fn SetThreadPriority(thread: *mut c_void, priority: i32) -> i32;
    }
    // SAFETY: the pseudo handle of the calling thread; a failure leaves the default priority.
    unsafe {
        SetThreadPriority(GetCurrentThread(), -2);
    }
}
#[cfg(not(windows))]
fn lower_current_thread() {}
