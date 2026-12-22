//! Source-local lexical owners; every hit revalidates its provider-issued file proof.
use super::*;
use dm_preprocess::regions::prepared_source::PreparedSource;
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};
/// A request owns these counters. Concurrent checkouts must never drain
/// each other's measurements. Timers sum elapsed time across workers.
#[derive(Default)]
pub(super) struct PreparationCounts {
    hits: AtomicU64,
    disk_hits: AtomicU64,
    misses: AtomicU64,
    called: AtomicU64,
    unchanged_no: AtomicU64,
    errors: AtomicU64,
    validate_ns: AtomicU64,
    read_ns: AtomicU64,
    prepare_ns: AtomicU64,
}
impl PreparationCounts {
    fn report(&self) -> String {
        let n = |c: &AtomicU64| c.load(Ordering::Relaxed);
        format!(
            "prepared inputs: hits={} disk_hits={} misses={} called={} unchanged_no={} errors={} validate_workers={:.3}s read_workers={:.3}s lexical_workers={:.3}s",
            n(&self.hits),
            n(&self.disk_hits),
            n(&self.misses),
            n(&self.called),
            n(&self.unchanged_no),
            n(&self.errors),
            n(&self.validate_ns) as f64 / 1e9,
            n(&self.read_ns) as f64 / 1e9,
            n(&self.prepare_ns) as f64 / 1e9
        )
    }
}
pub struct PreparedInputPayload {
    source: Arc<PreparedSource>,
    inputs: InputSnapshot,
}
struct NoSemanticReads;
impl dm_ir::Resolver for NoSemanticReads {
    fn resolve(&self, query: dm_ir::ResolveQuery) -> dm_ir::ResolvedMeaning {
        dm_ir::ResolvedMeaning::Unsupported(query)
    }
}
/// Prepared inputs on disk (cache stage 13): for each source a request read, its decoded text and the one-file input snapshot
/// that proved it, keyed by the file's canonical path and its stamp (size, modification time, file identity). An owner miss (a
/// new process, a session that never read the file) looks up the key of the file's current stamp and admits a stored entry
/// only after its snapshot validates exactly as an owner entry's does (`InputSnapshot::validate_for_reuse`, which re-hashes a
/// racy or identity-less entry); the text is then prepared again (a pure function of it) and the file is not read. A changed
/// file has another stamp, so another key: it is read, and its entry is stored for the next process. Off for verification
/// captures, which must observe every read.
pub struct PreparedSourceDisk {
    disk: Arc<crate::runner_disk::LazyDisk>,
    pending: std::sync::Mutex<dm_cache::PendingRecords>,
    errors: std::sync::Mutex<Vec<String>>,
}
const PREPARED_STAGE: u32 = 13;
/// 2: the record also holds the text's prepared layout (`PreparedSource::encode_layout`), so a hit does not prepare it again.
/// 3: the stored text is decoded with canonical line endings (`dm_preprocess::canonical_line_endings`). The record holds the
/// decoded text, not the file's bytes, and its snapshot proves only the bytes: a version-2 record of a CRLF checkout holds CRLF
/// text that today's decoding never yields, and a compiler that admitted it built the frontend over CRLF (a backslash-continued
/// string initializer then failed classification). Any change to what decoding yields for the same bytes bumps this.
/// 4: a prepared source is path-independent. Key by volume/file identity,
/// length and modification time. Rebind only the positive read, preserving
/// the original observation time for racy-stamp checks. Directives and
/// search folders still belong to each checkout.
const PREPARED_VERSION: u32 = 4;
impl PreparedSourceDisk {
    pub fn new(disk: Arc<crate::runner_disk::LazyDisk>) -> Self {
        Self {
            disk,
            pending: Default::default(),
            errors: Default::default(),
        }
    }
    fn key(stamp: &Stamp) -> Option<dm_cache::RecordKey> {
        // Without a file identity a stamp proves nothing (validation would re-read the file anyway).
        let file_id = stamp.file_id?;
        let mut bytes = Vec::with_capacity(40);
        bytes.extend_from_slice(&stamp.size.to_le_bytes());
        bytes.extend_from_slice(&stamp.modified_ns.to_le_bytes());
        bytes.extend_from_slice(&file_id.to_le_bytes());
        Some(dm_cache::RecordKey {
            stage: PREPARED_STAGE,
            version: PREPARED_VERSION,
            content: xxhash_rust::xxh3::xxh3_128(&bytes),
        })
    }
    fn encode(inputs: &InputSnapshot, source: &PreparedSource) -> Result<Vec<u8>, String> {
        let snapshot = serde_json::to_vec(inputs).map_err(|error| error.to_string())?;
        let layout = source.encode_layout().unwrap_or_default();
        let text = source.original().as_str();
        let mut bytes = Vec::with_capacity(8 + snapshot.len() + layout.len() + text.len());
        bytes.extend_from_slice(&u32::try_from(snapshot.len()).map_err(|_| "snapshot too large")?.to_le_bytes());
        bytes.extend_from_slice(&snapshot);
        bytes.extend_from_slice(&u32::try_from(layout.len()).map_err(|_| "layout too large")?.to_le_bytes());
        bytes.extend_from_slice(&layout);
        bytes.extend_from_slice(text.as_bytes());
        Ok(bytes)
    }
    /// `Err` only for bytes this version could not have written (the cache rejects the segment). The layout may be empty (no
    /// stored preparation: the text is prepared).
    fn decode(bytes: &[u8]) -> Result<(InputSnapshot, &[u8], &str), String> {
        let part = |at: usize| -> Result<(&[u8], usize), String> {
            let length = bytes
                .get(at..at + 4)
                .ok_or("prepared input record too short")?
                .try_into()
                .map(u32::from_le_bytes)
                .map_err(|_| "prepared input record header")? as usize;
            let end = at + 4 + length;
            Ok((bytes.get(at + 4..end).ok_or("prepared input record truncated")?, end))
        };
        let (snapshot, at) = part(0)?;
        let inputs: InputSnapshot = serde_json::from_slice(snapshot).map_err(|error| error.to_string())?;
        let (layout, at) = part(at)?;
        let text = std::str::from_utf8(&bytes[at..]).map_err(|error| error.to_string())?;
        Ok((inputs, layout, text))
    }
    /// The stored text of `path` and its refreshed one-file snapshot, when an entry of the file's current stamp holds.
    pub(super) fn admit(
        &self,
        path: &Path,
        provider: &impl SnapshotProvider,
        exact: bool,
        now: u128,
    ) -> io::Result<Option<(String, Vec<u8>, InputSnapshot)>> {
        let stamp = match provider.stamp(path) {
            Ok(stamp) => stamp,
            Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(None),
            Err(error) => return Err(error),
        };
        let Some(key) = Self::key(&stamp) else {
            return Ok(None);
        };
        // Never wait for the previous request's background flush (a daemon's first edit after a whole compile waited 9.7 s):
        // the file is read instead, as before this tier existed.
        let Some(snapshot) = self.disk.snapshot_without_waiting() else {
            return Ok(None);
        };
        let admitted = std::cell::RefCell::new(None);
        let failure = std::cell::RefCell::new(None);
        snapshot.get_candidate(key, |bytes, _| {
            let (inputs, layout, text) = Self::decode(bytes)?;
            // A key collision must not authorize different bytes. Keep all
            // negative reads, generated outputs and path-specific dependencies
            // out of this lookup. Nothing here can authorize an include.
            if inputs.files.len() != 1 || !inputs.folders.is_empty()
                || !inputs.negative_files.is_empty() || !inputs.generated_outputs.is_empty() {
                return Ok(false);
            }
            let Some((old_path, fact)) = inputs.files.iter().next() else { return Ok(false) };
            if fact.stamp != stamp || fact.path != *old_path {
                return Ok(false);
            }
            let inputs = if old_path == path {
                inputs
            } else {
                let mut local = InputSnapshot::new(inputs.scanned_ns);
                local.record_verified_digest(path, stamp.clone(), fact.content).map_err(|e| e.to_string())?;
                local
            };
            // Decoded text never holds a CRLF line break (`decode_owned_source`); a record that does was not decoded the way
            // this compiler decodes, so the file is read instead.
            if text.contains("\r\n") {
                return Ok(false);
            }
            match inputs.validate_for_reuse(provider, exact, now) {
                Ok(Some((_, refreshed))) => {
                    *admitted.borrow_mut() = Some((text.to_owned(), layout.to_vec(), refreshed));
                    Ok(true)
                }
                Ok(None) => Ok(false),
                Err(error) => {
                    *failure.borrow_mut() = Some(error);
                    Ok(false)
                }
            }
        });
        if let Some(error) = failure.into_inner() {
            return Err(error);
        }
        Ok(admitted.into_inner())
    }
    /// Stage the entry of a file this request read (published with the request's cache batch, `take_pending`).
    pub(super) fn store(&self, path: &Path, inputs: &InputSnapshot, source: &PreparedSource) {
        let Some(stamp) = inputs.files.get(path).map(|file| &file.stamp) else {
            return;
        };
        let Some(key) = Self::key(stamp) else {
            return;
        };
        let record = match Self::encode(inputs, source) {
            Ok(payload) => dm_cache::Record {
                key,
                symbols: Vec::new(),
                payload: payload.into(),
            },
            Err(error) => return self.record_error(format!("prepared input encoding failed: {error}")),
        };
        let ready = self
            .pending
            .lock()
            .unwrap_or_else(|error| error.into_inner())
            .push(record, 16 * 1024 * 1024);
        match ready {
            Ok(batches) => {
                for batch in batches {
                    if let Err(error) = self.disk.append_records(batch) {
                        self.record_error(format!("prepared input staging failed: {error}"));
                    }
                }
            }
            Err(error) => self.record_error(format!("prepared input staging failed: {error}")),
        }
    }
    fn record_error(&self, message: String) {
        let mut errors = self.errors.lock().unwrap_or_else(|error| error.into_inner());
        if errors.len() < 8 {
            errors.push(message);
        }
    }
    pub fn take_pending(&self) -> Vec<dm_cache::Record> {
        self.pending
            .lock()
            .unwrap_or_else(|error| error.into_inner())
            .take()
    }
    pub fn staging_errors(&self) -> Vec<String> {
        self.errors.lock().unwrap_or_else(|error| error.into_inner()).clone()
    }
}
/// Current source roster only. Store charges are not decoded heap estimates.
pub struct PreparedInputArtifacts {
    values: dm_session::ArtifactStore<PreparedInputPayload>,
}
impl PreparedInputArtifacts {
    pub fn visit_storage(
        &self,
        visit: impl FnMut(dm_session::ArtifactStorageView<'_, PreparedInputPayload>),
    ) {
        self.values.visit_storage(visit);
    }
}
impl PreparedInputPayload {
    pub fn source(&self) -> &Arc<PreparedSource> {
        &self.source
    }
    pub fn inputs(&self) -> &InputSnapshot {
        &self.inputs
    }
}
impl Default for PreparedInputArtifacts {
    fn default() -> Self {
        Self {
            values: dm_session::ArtifactStore::current_revision(),
        }
    }
}
impl<P: SnapshotProvider> RecordingInputs<P> {
    pub fn preparation_report(&self) -> String {
        self.preparation_counts.report()
    }
    pub fn with_prepared_sources(mut self, owner: Option<Arc<PreparedInputArtifacts>>) -> Self {
        self.prepared = owner;
        self
    }
    /// The stored prepared inputs an owner miss consults before reading the file (`PreparedSourceDisk`).
    pub fn with_prepared_disk(mut self, disk: Option<Arc<PreparedSourceDisk>>) -> Self {
        self.prepared_disk = disk;
        self
    }
    /// Paths prepared by the previous request on this retained owner (its
    /// current roster). Offered to the parallel input pass as speculative
    /// candidates so includes nested below the manifest are not prepared one at
    /// a time by the ordered directive pass. Non-UTF-8 keys are skipped; a
    /// missing or changed file is handled exactly like any other candidate.
    pub fn previous_prepared_paths(&self) -> Vec<std::path::PathBuf> {
        let Some(owner) = &self.prepared else {
            return Vec::new();
        };
        let mut paths = Vec::new();
        owner.values.visit_storage(|view| {
            if let dm_session::ArtifactStorageView::Entry { key, .. } = view {
                if let Ok(text) = std::str::from_utf8(key) {
                    paths.push(std::path::PathBuf::from(text));
                }
            }
        });
        paths
    }
    /// Prune only after the caller has completed successful input capture.
    pub fn finish_prepared(&self) -> io::Result<()> {
        if let Some(owner) = &self.prepared {
            let keys = self
                .prepared_keys
                .lock()
                .map_err(|_| invalid("prepared input roster poisoned"))?;
            owner
                .values
                .retain_current_keys(keys.iter().map(AsRef::as_ref));
        }
        Ok(())
    }
    pub(super) fn prepared_impl(&self, path: &Path) -> io::Result<Option<Arc<PreparedSource>>> {
        if self.prepared.is_none() { return Ok(None); }
        let path = canonical_path(path);
        if let Some(hit) = self.lookup_source(&path)? { return Ok(Some(hit)); }
        let bytes = self.read_source_bytes(&path)?;
        self.finish_source(&path, bytes).map(Some)
    }
    pub(crate) fn has_source_owner(&self) -> bool { self.prepared.is_some() }
    pub(crate) fn lookup_source(&self, canonical: &Path) -> io::Result<Option<Arc<PreparedSource>>> {
        let owner = self.prepared.as_ref().expect("prepared owner");
        let path = canonical.to_owned();
        let key: Arc<[u8]> = path.as_os_str().as_encoded_bytes().into();
        self.prepared_keys
            .lock()
            .map_err(|_| invalid("prepared input roster poisoned"))?
            .push(Arc::clone(&key));
        static NOW: dm_profile::Accumulator = dm_profile::Accumulator::new("prepared.snapshot_now");
        static VISIT: dm_profile::Accumulator = dm_profile::Accumulator::new("prepared.visit_validate");
        static MERGE: dm_profile::Accumulator = dm_profile::Accumulator::new("prepared.merge");
        static INSERT: dm_profile::Accumulator = dm_profile::Accumulator::new("prepared.insert");
        let now_timer = NOW.time();
        let now = self.scanned_ns();
        drop(now_timer);
        let mut proof = None;
        let mut error = None;
        let visit_timer = VISIT.time();
        let validate_started = std::time::Instant::now();
        let (hit, _) = owner
            .values
            .visit_explained(&key, &NoSemanticReads, &mut |payload| {
                self.preparation_counts.called.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                match payload
                    .inputs
                    .validate_for_reuse(&self.provider, self.exact_reuse, now)
                {
                    Ok(Some((_, refreshed))) => {
                        proof = Some(refreshed);
                        true
                    }
                    Ok(None) => {
                        self.preparation_counts.unchanged_no.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                        false
                    }
                    Err(e) => {
                        self.preparation_counts.errors.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                        error = Some(e);
                        false
                    }
                }
            });
        self.preparation_counts.validate_ns.fetch_add(
            validate_started.elapsed().as_nanos() as u64,
            std::sync::atomic::Ordering::Relaxed,
        );
        drop(visit_timer);
        if let Some(error) = error {
            return Err(error);
        }
        if let Some(hit) = hit {
            self.preparation_counts.hits.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
            let refreshed = proof.expect("admitted prepared input proof");
            // The structure check is memoized on the proof; doing it here keeps it out of the
            // shared snapshot lock, which every prepared input of the request takes.
            refreshed.check_structure()?;
            let merge_timer = MERGE.time();
            self.defer_merge(&refreshed)?;
            drop(merge_timer);
            let _insert_timer = INSERT.time();
            let source = Arc::clone(&hit.source);
            owner
                .values
                .insert_with(key, Vec::new(), 0, || PreparedInputPayload {
                    source: Arc::clone(&source),
                    inputs: refreshed,
                });
            return Ok(Some(source));
        }
        if let Some(disk) = &self.prepared_disk {
            let validate_started = std::time::Instant::now();
            let stored = disk.admit(&path, &self.provider, self.exact_reuse, now)?;
            self.preparation_counts.validate_ns.fetch_add(
                validate_started.elapsed().as_nanos() as u64,
                std::sync::atomic::Ordering::Relaxed,
            );
            if let Some((text, layout, refreshed)) = stored {
                self.preparation_counts.disk_hits.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                refreshed.check_structure()?;
                self.defer_merge(&refreshed)?;
                let prepare_started = std::time::Instant::now();
                let source = {
                    let _stage = dm_profile::stage("input_scan.lexical_prepare");
                    dm_preprocess::regions::prepared_source::shared_prepared_from_layout(text.into(), &layout)
                };
                self.preparation_counts.prepare_ns.fetch_add(
                    prepare_started.elapsed().as_nanos() as u64,
                    std::sync::atomic::Ordering::Relaxed,
                );
                owner
                    .values
                    .insert_with(key, Vec::new(), 0, || PreparedInputPayload {
                        source: Arc::clone(&source),
                        inputs: refreshed,
                    });
                return Ok(Some(source));
            }
        }
        Ok(None)
    }
    pub(crate) fn read_source_bytes(&self, path: &Path) -> io::Result<Vec<u8>> {
        self.preparation_counts.misses.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        let read_started = std::time::Instant::now();
        let bytes = {
            let _stage = dm_profile::stage("input_scan.source_read");
            self.read_recorded(&path)?
        };
        self.preparation_counts.read_ns.fetch_add(
            read_started.elapsed().as_nanos() as u64,
            std::sync::atomic::Ordering::Relaxed,
        );
        Ok(bytes)
    }
    pub(crate) fn finish_source(&self, canonical: &Path, bytes: Vec<u8>) -> io::Result<Arc<PreparedSource>> {
        let owner = self.prepared.as_ref().expect("prepared owner");
        let now = self.scanned_ns();
        let path = canonical.to_owned();
        let key: Arc<[u8]> = path.as_os_str().as_encoded_bytes().into();
        let prepare_started = std::time::Instant::now();
        let source = {
            let _stage = dm_profile::stage("input_scan.lexical_prepare");
            dm_preprocess::regions::prepared_source::shared_prepared(decode_owned_source(bytes).into())
        };
        self.preparation_counts.prepare_ns.fetch_add(
            prepare_started.elapsed().as_nanos() as u64,
            std::sync::atomic::Ordering::Relaxed,
        );
        let fact = self
            .locked()?
            .files
            .get(&path)
            .cloned()
            .ok_or_else(|| invalid("prepared input capture missing"))?;
        let mut inputs = InputSnapshot::new(now);
        inputs.files.insert(path.clone(), fact);
        if let Some(disk) = &self.prepared_disk {
            disk.store(&path, &inputs, &source);
        }
        owner
            .values
            .insert_with(key, Vec::new(), 0, || PreparedInputPayload {
                source: Arc::clone(&source),
                inputs,
            });
        Ok(source)
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    use dm_preprocess::SourceProvider;
    use std::cell::Cell;
    struct Files {
        bytes: Vec<u8>,
        reads: Cell<usize>,
    }
    impl SnapshotProvider for Files {
        fn stamp(&self, _: &Path) -> io::Result<Stamp> {
            Ok(Stamp {
                size: self.bytes.len() as u64,
                modified_ns: 1,
                file_id: Some(7),
            })
        }
        fn read(&self, path: &Path) -> io::Result<(Stamp, Vec<u8>)> {
            self.reads.set(self.reads.get() + 1);
            Ok((self.stamp(path)?, self.bytes.clone()))
        }
        fn list(&self, _: &Path) -> io::Result<FolderListing> {
            Ok(FolderListing::Missing)
        }
    }
    #[test]
    fn shares_lexical_owner_only_after_current_proof_and_exact_changes_reprepare() {
        let owner = Arc::new(PreparedInputArtifacts::default());
        let mut files = Files {
            bytes: b"/proc/a()\n\treturn 1\n".to_vec(),
            reads: Cell::new(0),
        };
        let path = Path::new("source.dm");
        let first_capture =
            RecordingInputs::new(&files, 10_000_000_000).with_prepared_sources(Some(owner.clone()));
        let first = first_capture.prepared_source(path).unwrap();
        let counts = first_capture.preparation_report();
        assert!(counts.contains("hits=0 disk_hits=0 misses=1 "));
        assert_eq!(first_capture.preparation_report(), counts);
        first_capture.finish_prepared().unwrap();
        let report = crate::heap_census::prepared_input_census(&owner);
        assert!(report.unique_known_capacity_bytes > 0);
        assert!(report.owners.iter().any(|owner| owner
            .unknown
            .iter()
            .any(|reason| reason.contains("line and directive array"))));
        drop(first_capture);
        let second_capture =
            RecordingInputs::new(&files, 20_000_000_000).with_prepared_sources(Some(owner.clone()));
        let second = second_capture.prepared_source(path).unwrap();
        assert!(second_capture.preparation_report().contains("hits=1 disk_hits=0 misses=0 "));
        assert!(Arc::ptr_eq(&first, &second));
        assert_eq!(files.reads.get(), 1);
        assert!(second_capture.snapshot().unwrap().contains_file(path));
        drop(second_capture);
        files.bytes = b"/proc/a()\n\treturn 2\n".to_vec();
        let changed = RecordingInputs::new(&files, 30_000_000_000)
            .with_exact_reuse(true)
            .with_prepared_sources(Some(owner));
        assert!(!Arc::ptr_eq(
            &first,
            &changed.prepared_source(path).unwrap()
        ));
        assert_eq!(files.reads.get(), 3);
    }
    /// The request that read a file stored its prepared input; a later request (a new process: a new owner, a new cache handle)
    /// admits it from disk without reading the file, and every change that must invalidate it does.
    #[test]
    fn a_new_owner_admits_the_stored_prepared_input_and_an_edit_reads_the_file_again() {
        let root = crate::test_scratch::dir("prepared-disk");
        let path = Path::new("source.dm");
        let mut files = Files {
            bytes: b"/proc/a()\n\treturn 1\n".to_vec(),
            reads: Cell::new(0),
        };
        // One request: a fresh owner and cache handle, the batch published as a request publishes it.
        let request_at = |path: &Path, files: &Files, now: u128, exact: bool| {
            let disk = Arc::new(crate::runner_disk::LazyDisk::new(root.clone()));
            let attempt = disk.batch_attempt();
            let store = Arc::new(PreparedSourceDisk::new(Arc::clone(&disk)));
            let capture = RecordingInputs::new(files, now)
                .with_exact_reuse(exact)
                .with_prepared_sources(Some(Arc::new(PreparedInputArtifacts::default())))
                .with_prepared_disk(Some(Arc::clone(&store)));
            let source = capture.prepared_source(path).unwrap();
            assert!(capture.snapshot().unwrap().contains_file(path));
            capture.finish_prepared().unwrap();
            disk.append_records(store.take_pending()).unwrap();
            disk.finish_batch().unwrap();
            drop(attempt);
            assert!(store.staging_errors().is_empty());
            source.original().as_str().to_owned()
        };
        let request = |files: &Files, now: u128, exact: bool| request_at(path, files, now, exact);
        assert_eq!(request(&files, 10_000_000_000, false), "/proc/a()\n\treturn 1\n");
        assert_eq!(files.reads.get(), 1);
        // Unchanged: answered from disk, nothing read.
        assert_eq!(request(&files, 20_000_000_000, false), "/proc/a()\n\treturn 1\n");
        assert_eq!(files.reads.get(), 1, "an unchanged file was read although its prepared input is stored");
        let alias = Path::new("sibling/source.dm");
        assert_eq!(request_at(alias,&files,22_000_000_000,false), "/proc/a()\n\treturn 1\n");
        assert_eq!(files.reads.get(), 1, "same physical file was read again through an alias");
        // Same stamp, other bytes, exact reuse: the stored snapshot is re-hashed and declined, the file is read.
        files.bytes = b"/proc/a()\n\treturn 2\n".to_vec();
        assert_eq!(request_at(alias, &files, 30_000_000_000, true), "/proc/a()\n\treturn 2\n");
        assert!(files.reads.get() >= 2);
        // An edit that changes the stamp (the size) is another key: read, stored, and admitted from disk next time.
        files.bytes = b"/proc/a()\n\treturn 300\n".to_vec();
        let before = files.reads.get();
        assert_eq!(request(&files, 40_000_000_000, false), "/proc/a()\n\treturn 300\n");
        assert_eq!(files.reads.get(), before + 1);
        assert_eq!(request(&files, 50_000_000_000, false), "/proc/a()\n\treturn 300\n");
        assert_eq!(files.reads.get(), before + 1);
    }
    /// A record holds the decoded text, and its snapshot proves only the file's bytes. A record whose text today's decoding
    /// never yields (CRLF line breaks: what a compiler before canonical line endings stored for a CRLF checkout, under the
    /// same stamp) is not admitted; the file is read and decoded again.
    #[test]
    fn a_stored_text_with_crlf_line_breaks_is_not_admitted() {
        let root = crate::test_scratch::dir("prepared-disk-crlf");
        let path = Path::new("source.dm");
        let crlf = "/datum/a\r\n\tvar/d = \"one \\\r\n\ttwo\"\r\n";
        let files = Files {
            bytes: crlf.as_bytes().to_vec(),
            reads: Cell::new(0),
        };
        // The earlier compiler's record: this file's own snapshot (same stamp, same bytes), the CRLF text.
        {
            let capture = RecordingInputs::new(&files, 10_000_000_000)
                .with_prepared_sources(Some(Arc::new(PreparedInputArtifacts::default())));
            capture.prepared_source(path).unwrap();
            let fact = capture.snapshot().unwrap().files.get(path).cloned().unwrap();
            let mut inputs = InputSnapshot::new(10_000_000_000);
            inputs.files.insert(path.to_path_buf(), fact);
            let disk = Arc::new(crate::runner_disk::LazyDisk::new(root.clone()));
            let attempt = disk.batch_attempt();
            let store = PreparedSourceDisk::new(Arc::clone(&disk));
            store.store(path, &inputs, &PreparedSource::from_text(crlf.to_owned().into()));
            disk.append_records(store.take_pending()).unwrap();
            disk.finish_batch().unwrap();
            drop(attempt);
        }
        let reads = files.reads.get();
        let disk = Arc::new(crate::runner_disk::LazyDisk::new(root.clone()));
        let store = Arc::new(PreparedSourceDisk::new(Arc::clone(&disk)));
        let capture = RecordingInputs::new(&files, 20_000_000_000)
            .with_prepared_sources(Some(Arc::new(PreparedInputArtifacts::default())))
            .with_prepared_disk(Some(Arc::clone(&store)));
        let source = capture.prepared_source(path).unwrap();
        assert_eq!(source.original().as_str(), crlf.replace("\r\n", "\n"), "the text is decoded, not the stored CRLF text");
        assert_eq!(files.reads.get(), reads + 1, "the stored CRLF text was admitted instead of reading the file");
    }
    #[test]
    fn one_shot_has_no_preparation_owner() {
        let files = Files {
            bytes: b"x".to_vec(),
            reads: Cell::new(0),
        };
        let capture = RecordingInputs::new(&files, 10_000_000_000);
        assert!(capture.prepared_source(Path::new("x.dm")).is_none());
        assert_eq!(files.reads.get(), 0);
    }
}
