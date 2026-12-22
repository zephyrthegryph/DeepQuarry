//! Coalesce overlapping source reads by verified filesystem identity. Each
//! checkout records its own paths and independently restats them on publication.
//! A registry entry is weak: an idle daemon cannot revive an old file number.
use super::*;
use dm_preprocess::{
    regions::prepared_source::{shared_prepared, PreparedSource},
    SourceProvider,
};
use std::{
    collections::HashMap,
    sync::{
        atomic::{AtomicUsize, Ordering},
        Arc, LazyLock, Weak,
    },
};
type Identity = (u128, u128, u64);
type Read = OnceLock<Option<(u128, Arc<PreparedSource>)>>;
type Asset = OnceLock<Option<(u128, dm_resources::SharedBytes)>>;
static ASSETS: LazyLock<Mutex<HashMap<Identity, Weak<Asset>>>> = LazyLock::new(Default::default);
static ACTIVE: LazyLock<Mutex<HashMap<Identity, Weak<Read>>>> = LazyLock::new(Default::default);

pub struct NativeSourceBatch<'a, P> {
    capture: &'a RecordingInputs<P>,
    directories: OnceLock<crate::filesystem_proofs::BulkFileSystemProofs>,
    readers: Mutex<Vec<Arc<Read>>>,
    asset_proofs: OnceLock<crate::filesystem_proofs::BulkFileSystemProofs>,
    asset_readers: Mutex<Vec<Arc<Asset>>>,
    shared_assets: AtomicUsize,
    generated: AtomicUsize,
    shared: AtomicUsize,
}
impl<'a, P> NativeSourceBatch<'a, P> {
    pub fn new(capture: &'a RecordingInputs<P>) -> Self {
        Self {
            capture,
            directories: OnceLock::new(),
            readers: Mutex::default(),
            asset_proofs: OnceLock::new(),
            asset_readers: Mutex::default(),
            shared_assets: AtomicUsize::new(0),
            generated: AtomicUsize::new(0),
            shared: AtomicUsize::new(0),
        }
    }
    pub fn shared_assets(&self) -> usize {
        self.shared_assets.load(Ordering::Relaxed)
    }
    pub fn generated(&self) -> usize { self.generated.load(Ordering::Relaxed) }
    pub fn shared(&self) -> usize {
        self.shared.load(Ordering::Relaxed)
    }
}
impl<P: SnapshotProvider> SourceProvider for NativeSourceBatch<'_, P> {
    fn read(&self, path: &Path) -> Result<String, String> {
        self.capture.read(path)
    }
    fn retained_nontext(
        &self,
        path: &Path,
        prior: Option<&dm_preprocess::RetainedText>,
    ) -> Result<Option<dm_preprocess::RetainedText>, String> {
        self.capture.retained_nontext(path, prior)
    }
    fn prefetch_sources(&self, paths: &[PathBuf]) {
        if paths.len() < 128 {
            return;
        }
        self.directories.get_or_init(|| {
            ACTIVE.lock().unwrap().retain(|_, r| r.strong_count() > 0);
            crate::filesystem_proofs::BulkFileSystemProofs::capture(
                paths.iter().cloned(),
                std::iter::empty(),
            )
        });
    }
    fn prepared_source(&self, path: &Path) -> Option<Arc<PreparedSource>> {
        let stamp = match self.directories.get() {
            Some(dirs) => dirs.stamp(path).ok()?,
            // A one-file edit never meets the bulk prefetch threshold.
            None => self.capture.provider.stamp(path).ok()?,
        };
        let identity = (stamp.file_id?, stamp.modified_ns, stamp.size);
        let slot = {
            let mut registry = ACTIVE.lock().unwrap();
            let weak = registry.entry(identity).or_default();
            weak.upgrade().unwrap_or_else(|| {
                let slot = Arc::new(Read::new());
                *weak = Arc::downgrade(&slot);
                slot
            })
        };
        let mut fetched = false;
        let (digest, prepared) = slot
            .get_or_init(|| {
                fetched = true;
                let (actual, bytes, digest) =
                    match analysis_sources::consume(path, &stamp) {
                        Some(input) => {
                            self.generated.fetch_add(1, Ordering::Relaxed);
                            input
                        }
                        None => self.capture.provider.read_verified(path).ok()?,
                    }.into_parts();
                if actual != stamp || bytes.len() as u64 != stamp.size {
                    return None;
                }
                Some((digest, shared_prepared(decode_owned_source(bytes).into())))
            })
            .as_ref()?;
        self.capture
            .locked()
            .ok()?
            .record_verified_digest(path, stamp, *digest)
            .ok()?;
        if !fetched {
            self.shared.fetch_add(1, Ordering::Relaxed);
        }
        let result = Arc::clone(prepared);
        self.readers.lock().unwrap().push(slot);
        Some(result)
    }
}

impl<P: SnapshotProvider> dm_resources::capture::CaptureProvider for NativeSourceBatch<'_, P> {
    fn prepare_candidates(&self, paths: &[PathBuf]) {
        if paths.len() >= 128 {
            self.asset_proofs.get_or_init(|| {
                ASSETS.lock().unwrap().retain(|_, r| r.strong_count() > 0);
                crate::filesystem_proofs::BulkFileSystemProofs::capture(
                    paths.iter().cloned(),
                    std::iter::empty(),
                )
            });
        }
    }

    fn read_candidate(&self, path: &Path) -> io::Result<Option<dm_resources::SharedBytes>> {
        let Some(stamp) = self.asset_proofs.get().and_then(|p| p.stamp(path).ok()) else {
            return self.capture.read_candidate(path);
        };
        let Some(id) = stamp.file_id else {
            return self.capture.read_candidate(path);
        };
        let key = (id, stamp.modified_ns, stamp.size);
        let cell = {
            let mut registry = ASSETS.lock().unwrap();
            let weak = registry.entry(key).or_default();
            weak.upgrade().unwrap_or_else(|| {
                let cell = Arc::new(Asset::new());
                *weak = Arc::downgrade(&cell);
                cell
            })
        };
        self.capture.record_search_folder(
            path.parent()
                .ok_or_else(|| invalid("resource has no parent"))?,
        )?;
        let mut fetched = false;
        let Some((digest, bytes)) = cell
            .get_or_init(|| {
                fetched = true;
                let (actual, bytes, digest) =
                    self.capture.provider.read_verified(path).ok()?.into_parts();
                if actual != stamp || bytes.len() as u64 != stamp.size {
                    return None;
                }
                Some((digest, bytes.into()))
            })
            .as_ref()
        else {
            // A concurrent replacement, negative or error requires its own
            // checkout's normal read, including the original error semantics.
            return self.capture.read_candidate(path);
        };
        self.capture
            .locked()?
            .record_verified_digest(path, stamp, *digest)?;
        if !fetched {
            self.shared_assets.fetch_add(1, Ordering::Relaxed);
        }
        let result = bytes.clone();
        self.asset_readers.lock().unwrap().push(cell);
        Ok(Some(result))
    }
}
