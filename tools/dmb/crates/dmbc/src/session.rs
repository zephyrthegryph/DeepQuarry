//! Configured one-worktree sessions. Immutable records are disposable hints;
//! input validation is mandatory before their output/memo IDs may be reused.
use crate::input_snapshot::{InputSnapshot, SnapshotProvider, Validation};
use dm_preprocess::regions::canonical_path;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::fs::{self, File, OpenOptions};
use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};
use std::sync::Arc;

// Schema 5 appends a rejection-only index inside the content ID. Older
// immutable records remain on disk and are rejected as disposable cache hints.
const SCHEMA: u32 = 5;
const MAX_RECORD_BYTES: u64 = 32 * 1024 * 1024;

// A first failed candidate identifies files whose current bytes are known.
// Reject other candidates before decoding tens of thousands of paths. A
// collision here can only lose a cache hit. This is never a reuse proof.
const INDEX_ROW: usize = 32;
fn file_key(path: &Path) -> u128 {
    xxhash_rust::xxh3::xxh3_128(path.as_os_str().as_encoded_bytes())
}

fn append_rejection_index(bytes: &mut Vec<u8>, inputs: &InputSnapshot) {
    let mut rows: Vec<_> = inputs.files().map(|file| (file_key(&file.path), file.content)).collect();
    rows.sort_unstable();
    // Keep large records admissible even if there is no room for the index.
    if rows.len() > (MAX_RECORD_BYTES as usize).saturating_sub(bytes.len() + 4) / INDEX_ROW {
        rows.clear();
    }
    for (key, digest) in &rows {
        bytes.extend_from_slice(&key.to_le_bytes());
        bytes.extend_from_slice(&digest.to_le_bytes());
    }
    bytes.extend_from_slice(&(rows.len() as u32).to_le_bytes());
}

fn split_index(bytes: &[u8]) -> Option<(&[u8], &[u8])> {
    let (body, count) = bytes.split_last_chunk::<4>()?;
    let len = (u32::from_le_bytes(*count) as usize).checked_mul(INDEX_ROW)?;
    Some(body.split_at(body.len().checked_sub(len)?))
}

fn rules_out(index: &[u8], rejected: &[(PathBuf, Option<u128>)]) -> bool {
    rejected.iter().any(|(path, current)| {
        let key = file_key(path).to_le_bytes();
        let mut low = 0;
        let mut high = index.len() / INDEX_ROW;
        while low < high {
            let mid = low + (high - low) / 2;
            let row = &index[mid * INDEX_ROW..][..INDEX_ROW];
            match row[..16].iter().rev().cmp(key.iter().rev()) {
                std::cmp::Ordering::Less => low = mid + 1,
                std::cmp::Ordering::Greater => high = mid,
                std::cmp::Ordering::Equal => return current.is_none_or(|now| row[16..] != now.to_le_bytes()),
            }
        }
        false
    })
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct Configuration {
    pub worktree: PathBuf,
    pub manifest: PathBuf,
    pub defines: BTreeMap<String, String>,
    pub compiler: u128,
    pub engine: u128,
    /// Includes interpretation schema, intrinsic/macro/pure-call policy pins.
    pub policy: u128,
}

impl Configuration {
    pub fn new(
        worktree: &Path,
        manifest: &Path,
        defines: BTreeMap<String, String>,
        compiler: u128,
        engine: u128,
        policy: u128,
    ) -> io::Result<Self> {
        let worktree = canonical_path(worktree);
        let manifest = canonical_path(manifest);
        if !worktree.is_absolute() || !manifest.is_absolute() || !manifest.starts_with(&worktree) {
            return Err(invalid(
                "session manifest must be absolute and inside its worktree",
            ));
        }
        Ok(Self {
            worktree,
            manifest,
            defines,
            compiler,
            engine,
            policy,
        })
    }
    pub fn identity(&self) -> io::Result<u128> {
        let bytes = serde_json::to_vec(&(SCHEMA, self)).map_err(invalid)?;
        Ok(xxhash_rust::xxh3::xxh3_128(&bytes))
    }
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct Record {
    /// Successful diagnostics bound to this exact compiler/configuration/input record.
    pub warnings: Vec<String>,
    pub inputs: InputSnapshot,
    /// Content identity of the immutable published DMB/RSC pair. Acquisition
    /// still authenticates that pair through PairStore (fully in exact mode).
    pub pair: u128,
    /// Exact hashes of conventional output bytes after verified copy/link.
    /// None means repair/materialize even when the immutable pair is reusable.
    pub outputs: Option<InputSnapshot>,
    #[serde(default)]
    pub resource_manifest: Option<crate::resource_manifest::ResourceManifest>,
}

#[derive(Serialize, Deserialize)]
struct Envelope {
    schema: u32,
    configuration: Configuration,
    record: Record,
}

/// Immutable configured record namespace, independent of a build lease.
/// Keeping this owner alive never blocks another request for the worktree.
/// Its records remain hints: every reuse still requires current input proofs.
pub struct SessionRecords {
    configuration: Configuration,
    directory: PathBuf,
}

/// Request-held manifest lease. It lives through capture and output installation,
/// while the shared configured record namespace may survive this request.
pub struct Session {
    records: Arc<SessionRecords>,
    _lease: BuildLease,
}
struct BuildLease {
    _build_lock: crate::compile_driver::BuildLock,
}
impl std::ops::Deref for Session {
    type Target = SessionRecords;
    fn deref(&self) -> &Self::Target {
        &self.records
    }
}

/// Request measurements only; absent from immutable session serialization.
#[derive(Clone, Copy, Debug, Default)]
pub struct ValidationTimings {
    pub record_decode: std::time::Duration,
    pub bulk_capture: std::time::Duration,
    pub input_validate: std::time::Duration,
    pub proofs: crate::filesystem_proofs::ProofCounts,
}
pub struct ValidatedRecord {
    record: Record,
    pub validation: Validation,
    pub timings: ValidationTimings,
}
impl ValidatedRecord {
    pub fn record(&self) -> &Record {
        &self.record
    }
    /// Authenticate the pair with PairStore::verify separately before calling
    /// this. A false result requires conventional-path repair, not recompilation.
    pub fn outputs_match(
        &self,
        provider: &impl SnapshotProvider,
        exact: bool,
        now_ns: u128,
    ) -> io::Result<bool> {
        match &self.record.outputs {
            Some(outputs) => Ok(outputs.validate(provider, exact, now_ns)?.0.unchanged()),
            None => Ok(false),
        }
    }
    pub fn refresh_outputs(
        &mut self,
        provider: &impl SnapshotProvider,
        exact: bool,
        now_ns: u128,
    ) -> io::Result<(bool, usize)> {
        let Some(outputs) = &self.record.outputs else {
            return Ok((false, 0));
        };
        let (validation, refreshed) = outputs.validate(provider, exact, now_ns)?;
        if validation.unchanged() {
            self.record.outputs = Some(refreshed);
        }
        Ok((validation.unchanged(), validation.rehashed))
    }
    pub fn into_record(self) -> Record {
        self.record
    }
    /// A reusable pair does not prove this request's conventional destination.
    pub fn refresh_outputs_at(
        &mut self,
        output_project: &Path,
        provider: &impl SnapshotProvider,
        exact: bool,
        now_ns: u128,
    ) -> io::Result<(bool, usize)> {
        let Some(outputs) = &self.record.outputs else {
            return Ok((false, 0));
        };
        let expected = ["dmb", "rsc", "dmb-pair.json"]
            .map(|extension| canonical_path(&output_project.with_extension(extension)));
        if outputs.files().count() != 3
            || outputs.proof_paths().count() != 3
            || !outputs.folders().is_empty()
            || !expected
                .iter()
                .all(|path| outputs.files().any(|file| &file.path == path))
        {
            return Ok((false, 0));
        }
        self.refresh_outputs(provider, exact, now_ns)
    }
}

impl Session {
    /// Acquire before capture; keep this guard across lowering and publication.
    /// CLI must transfer its existing lock rather than reacquire it.
    pub fn acquire(configuration: Configuration) -> io::Result<Self> {
        let lock = crate::compile_driver::acquire_build_lock(&configuration.manifest)?;
        Self::from_locked(configuration, lock)
    }

    /// Preserve the already-held manifest lock across configuration admission.
    pub fn from_locked(configuration: Configuration, build_lock: crate::compile_driver::BuildLock) -> io::Result<Self> {
        Ok(Self {
            records: Arc::new(SessionRecords::open(configuration)?),
            _lease: BuildLease {
                _build_lock: build_lock,
            },
        })
    }

    /// Publish only after the output pair has committed. No mutable head is
    /// needed: callers retain returned IDs in their session/build state.
    pub fn store(&self, record: Record) -> io::Result<u128> {
        record.inputs.check_structure()?;
        if !record.inputs.contains_file(&self.configuration.manifest) {
            return Err(invalid("session snapshot omits its required manifest"));
        }
        if let Some(outputs) = &record.outputs {
            outputs.check_structure()?;
        }
        let envelope = Envelope {
            schema: SCHEMA,
            configuration: self.configuration.clone(),
            record,
        };
        let mut bytes = dm_wire::encode(SCHEMA, &envelope).map_err(invalid)?;
        append_rejection_index(&mut bytes, &envelope.record.inputs);
        if bytes.len() as u64 > MAX_RECORD_BYTES {
            return Err(invalid("session record exceeds budget"));
        }
        let id = xxhash_rust::xxh3::xxh3_128(&bytes);
        remember_watch_mark(id, envelope.record.inputs.watch_mark());
        let destination = self.directory.join(format!("{id:032x}.bin"));
        if destination.exists() {
            if self.read_bytes(&destination)? != bytes {
                return Err(invalid("session content ID collision"));
            }
            // The same record again is still the newest one (`latest` lists it first).
            self.order_newest(&destination);
            return Ok(id);
        }
        let temporary = self
            .directory
            .join(format!("{id:032x}.{}.temporary", std::process::id()));
        let result = (|| {
            let mut file = OpenOptions::new()
                .write(true)
                .create_new(true)
                .open(&temporary)?;
            file.write_all(&bytes)?;
            drop(file);
            fs::rename(&temporary, &destination)
        })();
        if result.is_err() {
            let _ = fs::remove_file(&temporary);
        }
        result?;
        self.order_newest(&destination);
        self.trim_directory(RETAINED_RECORDS, id);
        Ok(id)
    }

    /// Make `record` strictly the newest record of the namespace by modification time, the order `latest` and
    /// `trim_directory` read. Two records written within one timestamp tick (or a rename that kept an older stamp) tied,
    /// and the tie fell to the content hash: `latest` could list an older record first and `trim_directory` could keep an
    /// older one over a newer. Best effort: a stamp that cannot be set leaves the order as the filesystem gives it.
    fn order_newest(&self, record: &std::path::Path) {
        let Ok(own) = fs::metadata(record).and_then(|metadata| metadata.modified()) else { return };
        let newest_other = fs::read_dir(&self.directory)
            .into_iter()
            .flatten()
            .flatten()
            .filter(|entry| {
                let name = entry.file_name();
                let name = name.to_string_lossy();
                name.len() == 36 && name.ends_with(".bin") && entry.path() != record
            })
            .filter_map(|entry| entry.metadata().ok()?.modified().ok())
            .max();
        let Some(newest_other) = newest_other.filter(|other| *other >= own) else { return };
        let stamp = newest_other + std::time::Duration::from_micros(1);
        if let Ok(file) = OpenOptions::new().write(true).open(record) {
            let _ = file.set_modified(stamp);
        }
    }

    /// Keep only the newest `keep` records of this namespace (never `protect`, the one just written) and drop abandoned
    /// `.temporary` files. Callers recover at most four records, but nothing ever deleted the rest: 155
    /// namespaces held 13 GB. Best effort: a record another process holds open simply stays until the next write.
    fn trim_directory(&self, keep: usize, protect: u128) {
        let Ok(entries) = fs::read_dir(&self.directory) else { return };
        let mut records: Vec<(std::time::SystemTime, std::path::PathBuf)> = Vec::new();
        for entry in entries.flatten() {
            let path = entry.path();
            let Ok(metadata) = entry.metadata() else { continue };
            let modified = metadata.modified().unwrap_or(std::time::UNIX_EPOCH);
            let name = entry.file_name();
            let Some(name) = name.to_str() else { continue };
            if name.ends_with(".temporary") {
                if modified.elapsed().is_ok_and(|age| age > std::time::Duration::from_secs(3600)) {
                    let _ = fs::remove_file(&path);
                }
            } else if name.len() == 36 && name.ends_with(".bin") && name != format!("{protect:032x}.bin") {
                records.push((modified, path));
            }
        }
        records.sort_by(|a, b| b.0.cmp(&a.0));
        for (_, path) in records.into_iter().skip(keep.saturating_sub(1)) {
            let _ = fs::remove_file(path);
        }
    }

    pub fn records(&self) -> Arc<SessionRecords> {
        Arc::clone(&self.records)
    }

    /// Release only the request lease, retaining the same immutable namespace.
    pub fn into_records(self) -> Arc<SessionRecords> {
        self.records
    }
}
/// Records kept per input-session namespace (the newest; `latest` recovers at most four of them).
const RETAINED_RECORDS: usize = 8;

impl SessionRecords {
    pub fn open(configuration: Configuration) -> io::Result<Self> {
        let checked = Configuration::new(
            &configuration.worktree,
            &configuration.manifest,
            configuration.defines.clone(),
            configuration.compiler,
            configuration.engine,
            configuration.policy,
        )?;
        if checked != configuration {
            return Err(invalid("session configuration is not canonical"));
        }
        let directory = configuration
            .manifest
            .parent()
            .ok_or_else(|| invalid("manifest parent missing"))?
            .join(".dmbc")
            .join("input-sessions")
            .join(format!("{:032x}", configuration.identity()?));
        fs::create_dir_all(&directory)?;
        Ok(Self {
            configuration,
            directory,
        })
    }

    /// Start a new request over this namespace using the ordinary manifest lock.
    /// No resident compiler or daemon is activated by retaining this owner.
    pub fn begin_request(self: &Arc<Self>) -> io::Result<Session> {
        let build_lock = crate::compile_driver::acquire_build_lock(&self.configuration.manifest)?;
        Ok(Session {
            records: Arc::clone(self),
            _lease: BuildLease {
                _build_lock: build_lock,
            },
        })
    }

    pub fn identity(&self) -> io::Result<u128> {
        self.configuration.identity()
    }

    /// Recover a bounded set of prior immutable records. Modification time is
    /// only a discovery ranking hint, never an input/content validation proof.
    /// Corrupt newest records do not mask older candidates.
    pub fn latest(&self, limit: usize) -> io::Result<Vec<u128>> {
        let limit = limit.min(32);
        let mut candidates = std::collections::BTreeSet::new();
        for entry in fs::read_dir(&self.directory)? {
            let entry = entry?;
            if !entry.file_type()?.is_file() {
                continue;
            }
            let name = entry.file_name();
            let Some(name) = name.to_str().and_then(|name| name.strip_suffix(".bin")) else {
                continue;
            };
            if name.len() != 32 {
                continue;
            }
            let Ok(id) = u128::from_str_radix(name, 16) else {
                continue;
            };
            let modified = entry.metadata()?.modified()?;
            candidates.insert((modified, id));
            if candidates.len() > limit {
                candidates.pop_first();
            }
        }
        Ok(candidates.into_iter().rev().map(|(_, id)| id).collect())
    }

    /// Authenticate record/configuration only and issue private structural
    /// receipts for its decoded snapshots. Subsequent validation reuses only
    /// these structural checks; it still checks all current file/folder facts.
    /// This does NOT authorize output or memo reuse by itself.
    pub fn prior(&self, id: u128) -> io::Result<Option<Record>> {
        self.prior_candidate(id, &[])
    }
    fn prior_candidate(&self, id: u128, rejected: &[(PathBuf, Option<u128>)]) -> io::Result<Option<Record>> {
        // Records are immutable and named by their content hash: a decoded
        // record stays valid while its file exists, so the daemon decodes each
        // recent record once instead of on every request. The decode runs in a
        // shared cell, so a request that arrives while the background decode of
        // the record the previous request stored is still running waits for it
        // instead of decoding the same bytes again.
        type Decoded = Result<Option<Record>, (io::ErrorKind, String)>;
        type Cell = Arc<std::sync::OnceLock<Decoded>>;
        static DECODED: std::sync::OnceLock<std::sync::Mutex<Vec<(u128, Vec<u8>, Cell)>>> =
            std::sync::OnceLock::new();
        let decoded = DECODED.get_or_init(Default::default);
        let path = self.directory.join(format!("{id:032x}.bin"));
        if !path.is_file() {
            return self.prior_uncached(&path, id, None);
        }
        let configuration = dm_wire::encode(SCHEMA, &self.configuration).unwrap_or_default();
        let (cell, fresh) = {
            let mut entries = decoded.lock().unwrap_or_else(|e| e.into_inner());
            match entries
                .iter()
                .find(|(cached, config, _)| *cached == id && *config == configuration)
            {
                Some((_, _, cell)) => (Arc::clone(cell), false),
                None => {
                    if entries.len() >= 8 {
                        entries.remove(0);
                    }
                    let cell = Cell::default();
                    entries.push((id, configuration, Arc::clone(&cell)));
                    (cell, true)
                }
            }
        };
        // Keep a request-local rejection out of the shared decode cell.
        let preloaded = if fresh && !rejected.is_empty() && !skip_verify() {
            match self.read_bytes(&path) {
                Ok(bytes) => {
                    if split_index(&bytes).is_some_and(|(_, index)| rules_out(index, rejected)) {
                        decoded.lock().unwrap_or_else(|e| e.into_inner())
                            .retain(|(_, _, held)| !Arc::ptr_eq(held, &cell));
                        dm_profile::request_mark("session.record_skipped");
                        return Ok(None);
                    }
                    Some(bytes)
                }
                Err(_) => None, // Delegate absence and permission handling to prior_uncached.
            }
        } else {
            None
        };
        let result = cell.get_or_init(|| {
            self.prior_uncached(&path, id, preloaded)
                .map_err(|error| (error.kind(), error.to_string()))
        });
        match result {
            Ok(Some(record)) => {
                let record = record.clone();
                // The decoded inputs are the stored ones, so they are current where those were.
                record.inputs.adopt_watch_mark(watch_mark_of(id));
                Ok(Some(record))
            }
            other => {
                // Absence and failure are never cached: a later record file or a
                // transient error must be decoded afresh.
                decoded
                    .lock()
                    .unwrap_or_else(|e| e.into_inner())
                    .retain(|(_, _, held)| !Arc::ptr_eq(held, &cell));
                match other {
                    Ok(_) => Ok(None),
                    Err((kind, message)) => Err(io::Error::new(*kind, message.clone())),
                }
            }
        }
    }
    fn prior_uncached(&self, path: &std::path::Path, id: u128, preloaded: Option<Vec<u8>>) -> io::Result<Option<Record>> {
        let path = path.to_path_buf();
        let bytes = match preloaded.map_or_else(|| self.read_bytes(&path), Ok) {
            Ok(bytes) => bytes,
            Err(error)
                if matches!(
                    error.kind(),
                    io::ErrorKind::NotFound | io::ErrorKind::InvalidData
                ) =>
            {
                return Ok(None)
            }
            Err(error) => return Err(error),
        };
        if xxhash_rust::xxh3::xxh3_128(&bytes) != id {
            return Ok(None);
        }
        let Some((payload, _)) = split_index(&bytes) else { return Ok(None) };
        let envelope: Envelope = match dm_wire::decode(SCHEMA, payload, MAX_RECORD_BYTES as usize) {
            Ok(value) => value,
            Err(_) => return Ok(None),
        };
        if envelope.schema != SCHEMA
            || envelope.configuration != self.configuration
            || envelope.record.inputs.check_structure().is_err()
            || !envelope
                .record
                .inputs
                .contains_file(&self.configuration.manifest)
        {
            return Ok(None);
        }
        if envelope
            .record
            .outputs
            .as_ref()
            .is_some_and(|outputs| outputs.check_structure().is_err())
        {
            return Ok(None);
        }
        Ok(Some(envelope.record))
    }

    /// A stale whole-input record is a cold-build miss. Permission failures
    /// remain errors; they are never interpreted as absence.
    pub fn validate(
        &self,
        id: u128,
        provider: &impl SnapshotProvider,
        exact: bool,
        now_ns: u128,
    ) -> io::Result<Option<ValidatedRecord>> {
        let started = std::time::Instant::now();
        let Some(mut record) = self.prior(id)? else {
            return Ok(None);
        };
        let mut timings = ValidationTimings {
            record_decode: started.elapsed(),
            ..ValidationTimings::default()
        };
        let started = std::time::Instant::now();
        let validated = record.inputs.validate_for_reuse(provider, exact, now_ns)?;
        timings.input_validate = started.elapsed();
        let Some((validation, inputs)) = validated else {
            return Ok(None);
        };
        record.inputs = inputs;
        Ok(Some(ValidatedRecord {
            record,
            validation,
            timings,
        }))
    }

    fn read_bytes(&self, path: &Path) -> io::Result<Vec<u8>> {
        let mut file = File::open(path)?;
        if file.metadata()?.len() > MAX_RECORD_BYTES {
            return Err(invalid("session record exceeds budget"));
        }
        let mut bytes = Vec::new();
        Read::by_ref(&mut file)
            .take(MAX_RECORD_BYTES + 1)
            .read_to_end(&mut bytes)?;
        if bytes.len() as u64 > MAX_RECORD_BYTES {
            return Err(invalid("session record exceeds budget"));
        }
        Ok(bytes)
    }
    pub fn validate_filesystem(
        &self,
        id: u128,
        exact: bool,
        now_ns: u128,
    ) -> io::Result<Option<ValidatedRecord>> {
        self.validate_filesystem_observed(id, exact, now_ns, |_| {})
    }
    /// Inspect an authenticated receipt without reading/deserializing it twice.
    /// Observation does not authorize reuse; the whole input proof still follows.
    pub fn validate_filesystem_observed(
        &self,
        id: u128,
        exact: bool,
        now_ns: u128,
        observer: impl FnOnce(&Record),
    ) -> io::Result<Option<ValidatedRecord>> {
        self.validate_filesystem_observed_with_generated_outputs(
            id,
            exact,
            now_ns,
            &std::collections::BTreeSet::new(),
            observer,
        )
    }
    pub fn validate_filesystem_observed_with_generated_outputs(
        &self,
        id: u128,
        exact: bool,
        now_ns: u128,
        generated_outputs: &std::collections::BTreeSet<std::path::PathBuf>,
        observer: impl FnOnce(&Record),
    ) -> io::Result<Option<ValidatedRecord>> {
        self.validate_filesystem_shared(
            id,
            exact,
            now_ns,
            generated_outputs,
            |record| {
                observer(record);
                true
            },
            &mut None,
            &mut Vec::new(),
            &mut 0,
        )
    }
    /// As above, sharing one directory-proof capture across the records of a
    /// request: the first record's capture answers later records (paths outside
    /// it fall back to ordinary per-file handling), so the session's recent
    /// records cost one directory sweep instead of one each.
    pub fn validate_filesystem_shared(
        &self,
        id: u128,
        exact: bool,
        now_ns: u128,
        generated_outputs: &std::collections::BTreeSet<std::path::PathBuf>,
        // Sees the decoded record first; false leaves it unvalidated (`Ok(None)`): the caller knows it cannot be served.
        observer: impl FnOnce(&Record) -> bool,
        shared: &mut Option<std::sync::Arc<crate::filesystem_proofs::BulkFileSystemProofs>>,
        // Files an earlier record of this request found changed, with their content on disk now (`None`: the file is gone).
        rejected: &mut Vec<(PathBuf, Option<u128>)>,
        // The most files any rejected record found re-stamped (`Validation::restamped`).
        restamped: &mut usize,
    ) -> io::Result<Option<ValidatedRecord>> {
        let started = std::time::Instant::now();
        let Some(mut record) = self.prior_candidate(id, rejected)? else {
            return Ok(None);
        };
        let mut timings = ValidationTimings {
            record_decode: started.elapsed(),
            ..ValidationTimings::default()
        };
        let wanted = observer(&record);
        dm_profile::request_mark("session.record_loaded");
        if !wanted {
            return Ok(None);
        }
        #[cfg(test)]
        RECORDS_PROVEN.with(|proven| proven.set(proven.get() + 1));
        // An earlier record of this request was rejected because a file's content differs from the disk, and its proof read
        // that file's content on disk now. A record that recorded that file with any other content (or recorded a file that is
        // gone) differs from the disk there too, so its whole input proof (a stamp pass over every input, about 0.1 s) cannot
        // succeed: skip it. On a hot edit that is every older record, each recorded with an earlier text of the edited file.
        // Only a record of the disk's content (a revert to it) still gets its full proof. `DMB_SESSION_SKIP_VERIFY=1` proves
        // a skipped record anyway and reports a skip the proof would have served.
        let differs = rejected.iter().find(|(path, current)| {
            record
                .inputs
                .recorded_content(path)
                .is_some_and(|recorded| Some(recorded) != *current)
        });
        if let Some((path, _)) = differs {
            dm_profile::request_mark("session.record_skipped");
            if !skip_verify() {
                return Ok(None);
            }
            crate::daemon_eprintln!(
                "native session skip verify: record {id:032x} skipped on {}; proving it anyway",
                path.display()
            );
        }
        let skipped = differs.is_some();
        let started = std::time::Instant::now();
        let proofs = match shared {
            Some(proofs) => std::sync::Arc::clone(proofs),
            None => {
                let proofs = std::sync::Arc::new(
                    crate::filesystem_proofs::BulkFileSystemProofs::capture_snapshot(
                        &record.inputs,
                    )?,
                );
                *shared = Some(std::sync::Arc::clone(&proofs));
                proofs
            }
        };
        let proofs = proofs.as_ref();
        timings.bulk_capture = started.elapsed();
        dm_profile::request_mark("session.proofs_captured");
        let started = std::time::Instant::now();
        let generated = crate::input_snapshot::GeneratedOutputInputs::new(
            proofs,
            generated_outputs.iter().cloned(),
        );
        let (validation, inputs) = record
            .inputs
            .validate_for_reuse_reporting(&generated, exact, now_ns)?;
        timings.input_validate = started.elapsed();
        dm_profile::request_mark("session.inputs_validated");
        timings.proofs = proofs.counts();
        if !validation.unchanged() {
            *restamped = (*restamped).max(validation.restamped);
            for path in &validation.changed {
                // A changed file input: `inputs` holds the content it read on disk, or nothing when the file is gone.
                if record.inputs.recorded_content(path).is_some() {
                    rejected.push((path.clone(), inputs.recorded_content(path)));
                }
            }
            return Ok(None);
        }
        if skipped {
            crate::daemon_eprintln!(
                "native session skip verify: MISMATCH record {id:032x} was skipped but its inputs are unchanged"
            );
        }
        record.inputs = inputs;
        Ok(Some(ValidatedRecord {
            record,
            validation,
            timings,
        }))
    }
}

/// `DMB_SESSION_SKIP_VERIFY=1`: a record ruled out by a changed file's content is proven anyway, and a skip its proof would have
/// served is reported (`validate_filesystem_shared`).
fn skip_verify() -> bool {
    static VERIFY: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *VERIFY.get_or_init(|| std::env::var_os("DMB_SESSION_SKIP_VERIFY").is_some_and(|value| value == "1"))
}

#[cfg(test)]
thread_local! {
    /// Records whose inputs this thread proved (`validate_filesystem_shared`), for tests.
    pub(crate) static RECORDS_PROVEN: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

fn invalid(error: impl std::fmt::Display) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, error.to_string())
}

/// Watcher marks of the records this process stored, by record id (content hash): the wire drops a snapshot's mark, and a
/// record is decoded again by the next request. Only a few recent records are ever validated.
static WATCH_MARKS: std::sync::Mutex<Vec<(u128, Option<crate::fs_watch::WatchToken>)>> = std::sync::Mutex::new(Vec::new());
fn remember_watch_mark(id: u128, mark: Option<crate::fs_watch::WatchToken>) {
    let mut marks = WATCH_MARKS.lock().unwrap_or_else(|e| e.into_inner());
    marks.retain(|(held, _)| *held != id);
    if marks.len() >= 16 {
        marks.remove(0);
    }
    marks.push((id, mark));
}
fn watch_mark_of(id: u128) -> Option<crate::fs_watch::WatchToken> {
    WATCH_MARKS
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .iter()
        .find(|(held, _)| *held == id)
        .and_then(|(_, mark)| *mark)
}

#[cfg(test)]
#[path = "session_output_tests.rs"]
mod output_tests;

#[cfg(test)]
mod tests {
    use super::*;
    use crate::input_snapshot::{FolderListing, Stamp};
    struct Host {
        bytes: Vec<u8>,
    }
    impl SnapshotProvider for Host {
        fn stamp(&self, _: &Path) -> io::Result<Stamp> {
            Ok(Stamp {
                size: self.bytes.len() as u64,
                modified_ns: 1,
                file_id: Some(1),
            })
        }
        fn read(&self, path: &Path) -> io::Result<(Stamp, Vec<u8>)> {
            Ok((self.stamp(path)?, self.bytes.clone()))
        }
        fn list(&self, _: &Path) -> io::Result<FolderListing> {
            Ok(FolderListing::Missing)
        }
    }
    struct Temporary(PathBuf);
    impl Drop for Temporary {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }
    #[test]
    fn rejection_index_only_rules_out_recorded_mismatches() {
        let host = Host { bytes: b"source".to_vec() };
        let mut inputs = InputSnapshot::new(10_000_000_000);
        for i in 0..40 {
            let path = std::env::temp_dir().join(format!("source-{i}.dm"));
            inputs.record_file(&path, host.stamp(&path).unwrap(), &host.bytes).unwrap();
        }
        let mut bytes = b"payload".to_vec();
        append_rejection_index(&mut bytes, &inputs);
        let (payload, index) = split_index(&bytes).unwrap();
        assert_eq!(payload, b"payload");
        for file in inputs.files() {
            assert!(!rules_out(index, &[(file.path.clone(), Some(file.content))]));
            assert!(rules_out(index, &[(file.path.clone(), Some(file.content ^ 1))]));
            assert!(rules_out(index, &[(file.path.clone(), None)]));
        }
        assert!(!rules_out(index, &[(PathBuf::from("unrecorded.dm"), None)]));
        assert!(split_index(&[255; 4]).is_none());
        assert!(split_index(&[0; 3]).is_none());
    }

    #[test]
    fn immutable_session_reuse_validates_inputs_and_rejects_corruption() {
        let unique = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let temp = Temporary(
            std::env::temp_dir().join(format!("dmbc-session-{}-{unique}", std::process::id())),
        );
        fs::create_dir_all(&temp.0).unwrap();
        let manifest = temp.0.join("project.dme");
        let configuration =
            Configuration::new(&temp.0, &manifest, BTreeMap::new(), 1, 2, 3).unwrap();
        let session = Session::acquire(configuration).unwrap();
        let host = Host {
            bytes: b"source".to_vec(),
        };
        let mut inputs = InputSnapshot::new(10_000_000_000);
        inputs
            .record_file(&manifest, host.stamp(&manifest).unwrap(), &host.bytes)
            .unwrap();
        let id = session
            .store(Record {
                warnings: vec!["project.dm:2:warning (list_double_init): value: list doubly initialized\n".into()],
                inputs,
                pair: 7,
                outputs: None,
                resource_manifest: None,
            })
            .unwrap();
        let valid = session
            .validate(id, &host, true, 20_000_000_000)
            .unwrap()
            .unwrap();
        assert_eq!(valid.record.warnings, ["project.dm:2:warning (list_double_init): value: list doubly initialized\n"]);
        assert_eq!(valid.record().pair, 7);
        assert!(!valid.outputs_match(&host, true, 20_000_000_000).unwrap());
        let changed = Host {
            bytes: b"edited".to_vec(),
        };
        assert!(session
            .validate(id, &changed, true, 20_000_000_000)
            .unwrap()
            .is_none());
        // A decoded record is cached by its content ID for the daemon's lifetime, so corruption is
        // proven on a record that has not been decoded yet.
        let mut inputs = InputSnapshot::new(10_000_000_000);
        inputs
            .record_file(&manifest, host.stamp(&manifest).unwrap(), &host.bytes)
            .unwrap();
        let fresh = session
            .store(Record {
                warnings: Vec::new(),
                inputs,
                pair: 8,
                outputs: None,
                resource_manifest: None,
            })
            .unwrap();
        assert_ne!(fresh, id);
        fs::write(session.directory.join(format!("{fresh:032x}.bin")), b"broken").unwrap();
        assert!(session
            .validate(fresh, &host, true, 20_000_000_000)
            .unwrap()
            .is_none());
        drop(session);
    }
    /// Records written within one timestamp tick tied on modification time and `latest` broke the tie by content hash, so
    /// the record just written was not always listed first (the trim test failed about 1 run in 10). Every store, and a
    /// store of a record already held, now makes its record strictly the newest.
    #[test]
    fn the_record_stored_last_is_listed_first_even_within_one_timestamp_tick() {
        let unique = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let temp = Temporary(std::env::temp_dir().join(format!(
            "dmbc-order-session-{}-{unique}",
            std::process::id()
        )));
        fs::create_dir_all(&temp.0).unwrap();
        let manifest = temp.0.join("project.dme");
        let configuration =
            Configuration::new(&temp.0, &manifest, BTreeMap::new(), 1, 2, 3).unwrap();
        let request = Session::acquire(configuration).unwrap();
        let host = Host {
            bytes: b"source".to_vec(),
        };
        let store = |pair: u128| {
            let mut inputs = InputSnapshot::new(10_000_000_000);
            inputs
                .record_file(&manifest, host.stamp(&manifest).unwrap(), &host.bytes)
                .unwrap();
            request
                .store(Record { warnings: Vec::new(), inputs, pair, outputs: None, resource_manifest: None })
                .unwrap()
        };
        let first = store(1);
        store(2);
        // Every record in the namespace carries the same stamp, as records written within one tick do, and it is ahead of
        // the clock (a stamp the next write cannot pass by itself).
        let stamp = std::time::SystemTime::now() + std::time::Duration::from_secs(60);
        for entry in fs::read_dir(&request.records().directory).unwrap().flatten() {
            if entry.file_name().to_string_lossy().ends_with(".bin") {
                OpenOptions::new().write(true).open(entry.path()).unwrap().set_modified(stamp).unwrap();
            }
        }
        let third = store(3);
        assert_eq!(request.records().latest(1).unwrap(), vec![third], "the record stored last is the newest");
        // Storing a record the namespace already holds makes it the newest again.
        assert_eq!(store(1), first);
        assert_eq!(request.records().latest(1).unwrap(), vec![first], "a record stored again is the newest");
    }
    #[test]
    fn a_namespace_keeps_only_its_newest_records_and_never_the_one_just_written() {
        let unique = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let temp = Temporary(std::env::temp_dir().join(format!(
            "dmbc-trim-session-{}-{unique}",
            std::process::id()
        )));
        fs::create_dir_all(&temp.0).unwrap();
        let manifest = temp.0.join("project.dme");
        let configuration =
            Configuration::new(&temp.0, &manifest, BTreeMap::new(), 1, 2, 3).unwrap();
        let request = Session::acquire(configuration).unwrap();
        let host = Host {
            bytes: b"source".to_vec(),
        };
        let mut last = 0;
        for pair in 0..(RETAINED_RECORDS as u128 + 6) {
            let mut inputs = InputSnapshot::new(10_000_000_000);
            inputs
                .record_file(&manifest, host.stamp(&manifest).unwrap(), &host.bytes)
                .unwrap();
            last = request
                .store(Record {
                    warnings: Vec::new(),
                    inputs,
                    pair,
                    outputs: None,
                    resource_manifest: None,
                })
                .unwrap();
        }
        let namespace = request.records();
        let kept = fs::read_dir(&namespace.directory)
            .unwrap()
            .flatten()
            .filter(|entry| entry.file_name().to_string_lossy().ends_with(".bin"))
            .count();
        assert!(kept <= RETAINED_RECORDS, "{kept} records kept");
        assert!(namespace.directory.join(format!("{last:032x}.bin")).exists());
        assert_eq!(namespace.latest(4).unwrap().first(), Some(&last));
    }
    #[test]
    fn retained_namespace_releases_request_lock_and_reuses_exact_records() {
        use fs2::FileExt;
        let unique = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let temp = Temporary(std::env::temp_dir().join(format!(
            "dmbc-retained-session-{}-{unique}",
            std::process::id()
        )));
        fs::create_dir_all(&temp.0).unwrap();
        let manifest = temp.0.join("project.dme");
        let configuration =
            Configuration::new(&temp.0, &manifest, BTreeMap::new(), 1, 2, 3).unwrap();
        let request = Session::acquire(configuration.clone()).unwrap();
        let retained = request.records();
        let host = Host {
            bytes: b"source".to_vec(),
        };
        let mut inputs = InputSnapshot::new(10_000_000_000);
        inputs
            .record_file(&manifest, host.stamp(&manifest).unwrap(), &host.bytes)
            .unwrap();
        let id = request
            .store(Record {
                warnings: Vec::new(),
                inputs,
                pair: 7,
                outputs: None,
                resource_manifest: None,
            })
            .unwrap();
        let lock = OpenOptions::new()
            .read(true)
            .write(true)
            .open(temp.0.join(".dmbc/build.lock"))
            .unwrap();
        assert!(
            lock.try_lock_exclusive().is_err(),
            "request must retain its manifest lease"
        );
        let namespace = request.into_records();
        assert!(Arc::ptr_eq(&retained, &namespace));
        lock.try_lock_exclusive().unwrap();
        FileExt::unlock(&lock).unwrap();
        assert_eq!(
            namespace.identity().unwrap(),
            configuration.identity().unwrap()
        );
        let next = namespace.begin_request().unwrap();
        assert!(Arc::ptr_eq(&next.records(), &namespace));
        assert!(lock.try_lock_exclusive().is_err());
        assert_eq!(
            next.validate(id, &host, true, 20_000_000_000)
                .unwrap()
                .unwrap()
                .record()
                .pair,
            7
        );
        drop(next);
        lock.try_lock_exclusive().unwrap();
        FileExt::unlock(&lock).unwrap();
    }
    #[test]
    fn configured_record_owner_never_acquires_a_build_lease() {
        use fs2::FileExt;
        let unique = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let temp = Temporary(
            std::env::temp_dir().join(format!("dmbc-record-owner-{}-{unique}", std::process::id())),
        );
        fs::create_dir_all(&temp.0).unwrap();
        let manifest = temp.0.join("project.dme");
        let owner = Arc::new(
            SessionRecords::open(
                Configuration::new(&temp.0, &manifest, BTreeMap::new(), 1, 2, 3).unwrap(),
            )
            .unwrap(),
        );
        assert!(!temp.0.join(".dmbc/build.lock").exists());
        let request = owner.begin_request().unwrap();
        drop(request);
        let lock = OpenOptions::new()
            .read(true)
            .write(true)
            .open(temp.0.join(".dmbc/build.lock"))
            .unwrap();
        lock.try_lock_exclusive().unwrap();
        FileExt::unlock(&lock).unwrap();
        assert!(owner.latest(4).unwrap().is_empty());
    }
    #[test]
    fn configured_session_identity_includes_defines_and_compiler_engine() {
        let root = std::env::current_dir().unwrap();
        let first =
            Configuration::new(&root, &root.join("project.dme"), BTreeMap::new(), 1, 2, 3).unwrap();
        let mut changed = first.clone();
        changed.defines.insert("TEST".into(), "0".into());
        assert_ne!(first.identity().unwrap(), changed.identity().unwrap());
        changed = first.clone();
        changed.engine = 4;
        assert_ne!(first.identity().unwrap(), changed.identity().unwrap());
        changed = first.clone();
        changed.compiler = 4;
        assert_ne!(first.identity().unwrap(), changed.identity().unwrap());
        assert!(Configuration::new(
            &root,
            &root.parent().unwrap().join("else.dme"),
            BTreeMap::new(),
            1,
            2,
            3
        )
        .is_err());
    }
}
