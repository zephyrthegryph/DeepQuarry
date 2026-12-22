//! Resolved front ends on disk (cache stage 14) and directive plans (stage 17), the `dm_tree::frontend::StoredTrees` of a
//! request.
//!
//! A request whose semantic state has no retained entry (a one-shot compile, a new daemon session) restores the stored
//! entry of its skeleton rows and engine seed instead of resolving the tree again; `RetainedSemanticTree::resolve` admits
//! it by the comparison a retained session makes (the same rows, ordered symbols and engine). A tree resolved without a
//! predecessor is encoded on a helper thread and staged with the request's cache batch (published only when the build
//! publishes). The same request takes the newest stored directive plan of its project as its previous plan and stores its
//! own plan the same way (`dm_preprocess::regions::encode_plan`). Off for verification captures and `--no-cache`.
//!
//! Each stored tree is also named by its declaration identity (a small alias record holding the tree's key), so a request
//! of another declaration set can restore it as its predecessor (`RetainedSemanticTree::hint_predecessors`: the tree of
//! a stored patch base, whose identity the base records).
use std::sync::{Arc, Mutex};

const TREE_STAGE: u32 = 14;
const PLAN_STAGE: u32 = 17;

pub struct FrontendTreeDisk {
    disk: Arc<crate::runner_disk::LazyDisk>,
    encodes: Mutex<Vec<std::thread::JoinHandle<Result<(), String>>>>,
}
impl FrontendTreeDisk {
    pub fn new(disk: Arc<crate::runner_disk::LazyDisk>) -> Self {
        Self { disk, encodes: Mutex::new(Vec::new()) }
    }
    fn record_key(key: u128) -> dm_cache::RecordKey {
        // A resolved tree embeds parser decisions as well as its wire schema.
        let mut hash = xxhash_rust::xxh3::Xxh3::new();
        hash.update(env!("DM_FRONTEND_POLICY").as_bytes());
        hash.update(&key.to_le_bytes());
        dm_cache::RecordKey { stage: TREE_STAGE, version: dm_tree::frontend::STORED_TREE_VERSION, content: hash.digest128() }
    }
    /// The alias record of the tree with declaration identity `identity`: its payload is the tree's own key.
    fn alias_key(identity: u128) -> dm_cache::RecordKey {
        let mut hash = xxhash_rust::xxh3::Xxh3::new();
        hash.update(b"dm-frontend-tree-by-identity-v1\0");
        hash.update(&identity.to_le_bytes());
        Self::record_key(hash.digest128())
    }
    /// A stage-17 key of `parts` under this compiler image. A plan is stored per image: the pass adopts what a plan says
    /// without interpreting it again, so a plan another planner made is never a base. `None` when the image cannot be
    /// identified (nothing is stored or read).
    fn plan_record(kind: &[u8], parts: &[u128]) -> Option<dm_cache::RecordKey> {
        let compiler = xxhash_rust::xxh3::xxh3_128(env!("DM_FRONTEND_POLICY").as_bytes());
        let mut hash = xxhash_rust::xxh3::Xxh3::new();
        hash.update(kind);
        hash.update(&compiler.to_le_bytes());
        for part in parts {
            hash.update(&part.to_le_bytes());
        }
        Some(dm_cache::RecordKey {
            stage: PLAN_STAGE,
            version: dm_preprocess::regions::STORED_PLAN_VERSION,
            content: hash.digest128(),
        })
    }
    /// The plan of the inputs `digest` names, for the project key `key`.
    fn plan_key(key: u128, digest: u128) -> Option<dm_cache::RecordKey> {
        Self::plan_record(b"dm-stored-plan-v1\0", &[key, digest])
    }
    /// The project's pointers: one 24-byte record (sequence, digest) per stored plan, so a lookup finds the newest plan
    /// without reading the plans (they accumulate under the project until the cache evicts them).
    fn pointer_key(key: u128) -> Option<dm_cache::RecordKey> {
        Self::plan_record(b"dm-stored-plan-pointer-v1\0", &[key])
    }
    /// Offer every candidate of `key` to `admit` until it accepts one; never waits for the previous request's background
    /// flush (the caller then works without the stored value). Returns how long the first candidate took to read.
    fn offer(&self, key: dm_cache::RecordKey, admit: &mut dyn FnMut(&[u8]) -> bool) -> Option<std::time::Duration> {
        let snapshot = self.disk.snapshot_without_waiting()?;
        let started = std::time::Instant::now();
        let first = std::cell::Cell::new(None);
        let admit = std::cell::RefCell::new(admit);
        snapshot.get_candidate(key, |bytes, _| {
            if first.get().is_none() {
                first.set(Some(started.elapsed()));
            }
            Ok((admit.borrow_mut())(bytes))
        });
        first.get()
    }
    /// Encode and stage on a helper thread at low priority while the request goes on: the record is packed into the spool
    /// there and freed, instead of being held until the request's cache flush.
    /// `records` makes the records to stage from the encoded payload.
    fn stage(
        &self,
        name: &str,
        stage: &'static str,
        encode: Box<dyn FnOnce() -> Option<Vec<u8>> + Send>,
        records: impl FnOnce(Vec<u8>) -> Vec<dm_cache::Record> + Send + 'static,
    ) {
        let disk = Arc::clone(&self.disk);
        let request = dm_profile::RequestContext::capture();
        let handle = std::thread::Builder::new().name(name.into()).spawn(move || {
            lower_current_thread();
            let _request = request.as_ref().and_then(|request| request.enter().ok());
            let _stage = _request.as_ref().map(|_| dm_profile::stage(stage));
            let Some(payload) = encode() else {
                return Ok(());
            };
            disk.append_records(records(payload))
        });
        if let Ok(handle) = handle {
            self.encodes.lock().unwrap_or_else(|error| error.into_inner()).push(handle);
        }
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
        if let Some(lookup) = self.offer(Self::record_key(key), admit) {
            dm_tree::change_set::record_outcome(format!(
                "frontend stored tree lookup (read and unpack): {:.3}s",
                lookup.as_secs_f64()
            ));
        }
    }
    fn load_by_identity(&self, identity: u128, admit: &mut dyn FnMut(&[u8]) -> bool) {
        let Some(snapshot) = self.disk.snapshot_without_waiting() else {
            return;
        };
        let keys = std::cell::RefCell::new(Vec::new());
        snapshot.get_candidate(Self::alias_key(identity), |bytes, _| {
            if let Ok(key) = <[u8; 16]>::try_from(bytes) {
                keys.borrow_mut().push(u128::from_le_bytes(key));
            }
            Ok(false)
        });
        let keys = keys.into_inner();
        if keys.is_empty() {
            dm_tree::change_set::record_outcome(format!("frontend stored tree of identity {identity:032x}: no alias"));
        }
        let mut admitted = false;
        for key in keys {
            self.load(key, &mut |bytes| {
                admitted = admit(bytes);
                admitted
            });
            if admitted {
                return;
            }
        }
    }
    /// The alias of `identity` names a tree record the snapshot still holds (the tree record is checked, not only the alias:
    /// the cache evicts segments, and an alias left over from an evicted tree must not stop the tree being stored again).
    /// A snapshot not yet readable (the previous request's flush still running) answers false: the tree is staged again.
    fn holds_identity(&self, identity: u128) -> bool {
        let Some(snapshot) = self.disk.snapshot_without_waiting() else {
            return false;
        };
        let keys = std::cell::RefCell::new(Vec::new());
        snapshot.get_candidate(Self::alias_key(identity), |bytes, _| {
            if let Ok(key) = <[u8; 16]>::try_from(bytes) {
                keys.borrow_mut().push(u128::from_le_bytes(key));
            }
            Ok(false)
        });
        keys.into_inner()
            .into_iter()
            .any(|key| snapshot.get_candidate(Self::record_key(key), |_, _| Ok(true)).is_some())
    }
    /// The production tree's record is about 100 MB; encoding it costs 0.6-0.85 s of CPU, off the request path. The alias
    /// record of the tree's identity is staged with it.
    fn store(&self, key: u128, identity: u128, encode: Box<dyn FnOnce() -> Option<Vec<u8>> + Send>) {
        self.stage("dmb-tree-encode", "frontend_tree.encode", encode, move |payload| {
            vec![
                dm_cache::Record { key: Self::record_key(key), symbols: Vec::new(), payload: payload.into() },
                dm_cache::Record {
                    key: Self::alias_key(identity),
                    symbols: Vec::new(),
                    payload: key.to_le_bytes().to_vec().into(),
                },
            ]
        });
    }
    /// Newest first: the pointers are read (24 bytes each), then each plan they name until `admit` accepts one.
    fn load_plan(&self, key: u128, admit: &mut dyn FnMut(&[u8]) -> bool) {
        let Some(pointer) = Self::pointer_key(key) else {
            return;
        };
        let mut pointers = Vec::new();
        self.offer(pointer, &mut |bytes| {
            if let (Ok(sequence), Ok(digest)) = (<[u8; 8]>::try_from(&bytes[..bytes.len().min(8)]), <[u8; 16]>::try_from(&bytes[bytes.len().min(8)..])) {
                pointers.push((u64::from_le_bytes(sequence), u128::from_le_bytes(digest)));
            }
            false
        });
        pointers.sort_by(|a, b| b.cmp(a));
        let mut tried = std::collections::BTreeSet::new();
        for (_, digest) in pointers {
            if !tried.insert(digest) {
                continue;
            }
            let Some(plan) = Self::plan_key(key, digest) else {
                return;
            };
            let mut admitted = false;
            self.offer(plan, &mut |bytes| {
                admitted = admit(bytes);
                admitted
            });
            if admitted {
                return;
            }
        }
    }
    /// The plan under its inputs' digest (read from the encoded header) and a pointer to it.
    fn store_plan(&self, key: u128, encode: Box<dyn FnOnce() -> Option<Vec<u8>> + Send>) {
        let (Some(pointer), Some(_)) = (Self::pointer_key(key), Self::plan_key(key, 0)) else {
            return;
        };
        self.stage("dmb-plan-encode", "frontend_plan.encode", encode, move |payload| {
            let Some((sequence, digest)) = dm_preprocess::regions::stored_plan_header(&payload) else {
                return Vec::new();
            };
            let Some(plan) = Self::plan_key(key, digest) else {
                return Vec::new();
            };
            let mut target = sequence.to_le_bytes().to_vec();
            target.extend_from_slice(&digest.to_le_bytes());
            vec![
                dm_cache::Record { key: plan, symbols: Vec::new(), payload: payload.into() },
                dm_cache::Record { key: pointer, symbols: Vec::new(), payload: target.into() },
            ]
        });
    }
}

/// THREAD_PRIORITY_LOWEST for the encode thread: it must not take time from the request's lowering workers.
#[cfg(windows)]
pub(crate) fn lower_current_thread() {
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
pub(crate) fn lower_current_thread() {}
