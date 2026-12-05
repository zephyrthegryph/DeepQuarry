#[path = "store_lifecycle.rs"]
mod lifecycle;
pub use lifecycle::EvictionReport;
#[path = "store_budget.rs"]
mod budget;
pub use budget::BudgetReport;
#[path = "store_candidates.rs"]
mod candidates;
#[path = "store_compaction.rs"]
mod compaction;
#[path = "group_activation.rs"]
mod group_activation;
#[path = "group_manifest.rs"]
mod group_manifest;
#[path = "store_groups.rs"]
mod groups;
use crate::segment::{encode, CacheError, Limits, Record, RecordKey, RecordView, Segment};
use fs2::FileExt;
use std::{
    collections::{BTreeMap, BTreeSet},
    fs::{self, OpenOptions},
    io::Write,
    path::{Path, PathBuf},
    sync::{
        atomic::{AtomicU64, Ordering},
        Arc, Mutex,
    },
};
static NEXT: AtomicU64 = AtomicU64::new(0);
/// The machine-wide cache root every compiler cache lives under, resolved once per call from configuration: `TOOLS_CACHE_ROOT`
/// (the build tooling's variable), else on Windows the conventional `E:/fluff-cache` when that directory exists. `None` means
/// "no machine root": each caller then uses its per-user default (a machine without an E: drive used to fail every daemon
/// cache open and publication lease unless `DMB_CACHE_DIR` was set).
pub fn machine_cache_root() -> Option<PathBuf> {
    if let Some(root) = std::env::var_os("TOOLS_CACHE_ROOT").filter(|root| !root.is_empty()) {
        return Some(PathBuf::from(root));
    }
    let conventional = Path::new("E:/fluff-cache");
    (cfg!(windows) && conventional.is_dir()).then(|| conventional.to_path_buf())
}
/// The per-user cache directory used when there is no machine root: `%LOCALAPPDATA%` on Windows, else `XDG_CACHE_HOME` or
/// `~/.cache`.
pub fn user_cache_dir() -> Option<PathBuf> {
    let from = |name: &str| std::env::var_os(name).filter(|value| !value.is_empty()).map(PathBuf::from);
    if cfg!(windows) {
        from("LOCALAPPDATA").or_else(|| from("USERPROFILE").map(|home| home.join(".cache")))
    } else {
        from("XDG_CACHE_HOME").or_else(|| from("HOME").map(|home| home.join(".cache")))
    }
}
static WRITE_OBSERVER: std::sync::OnceLock<fn(u64)> = std::sync::OnceLock::new();
/// Register the process-wide callback told how many bytes each newly published segment added (amortized budget passes run from it).
pub fn set_write_observer(observer: fn(u64)) {
    let _ = WRITE_OBSERVER.set(observer);
}
fn observe_write(bytes: u64) {
    if let Some(observer) = WRITE_OBSERVER.get() {
        observer(bytes);
    }
}
#[derive(Clone, Debug)]
pub struct RejectedSegment {
    pub path: PathBuf,
    pub reason: String,
}
pub struct Cache {
    pub(crate) root: PathBuf,
    pub(crate) limits: Limits,
}
pub struct CacheSnapshot {
    writer: Cache,
    pub(crate) segments: Vec<(PathBuf, Arc<Segment>)>,
    groups: Vec<(PathBuf, group_manifest::GroupManifest)>,
    rejected: Mutex<Vec<RejectedSegment>>,
    index: KeyIndex,
    superseded: Arc<BTreeSet<u128>>,
    rejection_generation: AtomicU64,
    revised_superseded: Mutex<(u64, Arc<BTreeSet<u128>>)>,
    used_keys: Mutex<BTreeSet<RecordKey>>,
    /// Ordinals (into `segments`) of segments that served a record in this snapshot's life; see `touch_used_segments`.
    pub(crate) used_segments: Mutex<BTreeSet<usize>>,
}
/// Which segments hold a key, without a per-record heap node: a record's key hash and its segment ordinal in two flat
/// arrays (12 bytes per record) sorted by hash then ordinal. A lookup binary-searches the hash and confirms each hit
/// against the segment itself, so a hash collision costs one extra probe and never a wrong answer. The map this
/// replaced (`BTreeMap<RecordKey, Vec<usize>>`) was about 70 bytes per record plus a heap vector per key.
struct KeyIndex {
    hashes: Vec<u64>,
    ordinals: Vec<u32>,
}
impl KeyIndex {
    fn hash(key: RecordKey) -> u64 {
        let content = (key.content as u64) ^ ((key.content >> 64) as u64);
        let tag = ((key.stage as u64) << 32) | key.version as u64;
        (content ^ tag.wrapping_mul(0x9E37_79B9_7F4A_7C15)).wrapping_mul(0xD6E8_FEB8_6659_FD93)
    }
    fn build(segments: &[(PathBuf, Arc<Segment>)]) -> Self {
        let total: usize = segments.iter().map(|(_, segment)| segment.record_count()).sum();
        let mut pairs: Vec<(u64, u32)> = Vec::with_capacity(total);
        for (ordinal, (_, segment)) in segments.iter().enumerate() {
            for key in segment.keys() {
                pairs.push((Self::hash(key), ordinal as u32));
            }
        }
        pairs.sort_unstable();
        let hashes = pairs.iter().map(|pair| pair.0).collect();
        let ordinals = pairs.iter().map(|pair| pair.1).collect();
        Self { hashes, ordinals }
    }
    /// Ordinals of the segments holding `key`, ascending.
    fn get(&self, key: RecordKey, segments: &[(PathBuf, Arc<Segment>)]) -> Vec<usize> {
        let hash = Self::hash(key);
        let start = self.hashes.partition_point(|candidate| *candidate < hash);
        let mut found = Vec::new();
        for at in start..self.hashes.len() {
            if self.hashes[at] != hash {
                break;
            }
            let ordinal = self.ordinals[at] as usize;
            if found.last() != Some(&ordinal) && segments[ordinal].1.contains(key) {
                found.push(ordinal);
            }
        }
        found
    }
}
#[derive(Debug)]
pub struct CompactResult {
    pub segment: Option<u128>,
    pub group: Option<u128>,
    pub segments: Vec<u128>,
    pub records: usize,
    pub deleted: usize,
    pub deferred_deletes: Vec<PathBuf>,
}
impl Cache {
    pub fn open(root: impl Into<PathBuf>, limits: Limits) -> Result<Self, CacheError> {
        let root = root.into();
        fs::create_dir_all(&root)?;
        Ok(Self { root, limits })
    }
    pub fn user_default(limits: Limits) -> Result<Self, CacheError> {
        Self::open(Self::default_root()?, limits)
    }
    /// Select the caller's cache namespace without opening or creating it.
    pub fn default_root() -> Result<PathBuf, CacheError> {
        if let Some(root) = std::env::var_os("DMB_CACHE_DIR") {
            if root.is_empty() {
                return Err(CacheError::Invalid("DMB_CACHE_DIR is empty".into()));
            }
            return Ok(PathBuf::from(root));
        }
        if let Some(machine) = machine_cache_root() {
            return Ok(machine.join("dmbd").join("cache"));
        }
        user_cache_dir()
            .map(|dir| dir.join("dmbd"))
            .ok_or_else(|| CacheError::Invalid("no cache directory: set DMB_CACHE_DIR or TOOLS_CACHE_ROOT".into()))
    }
    /// Check quota-aware available space before appending a segment. This never
    /// skips a record; shortages are explicit publication errors.
    pub fn check_population_space(&self, required: u64) -> Result<(), CacheError> {
        check_available_space(&self.root, required)
    }
    pub fn root(&self) -> &Path {
        &self.root
    }
    pub fn snapshot(&self) -> Result<CacheSnapshot, CacheError> {
        let mut paths = Vec::new();
        for item in fs::read_dir(&self.root)? {
            let item = item?;
            if item.file_type()?.is_file()
                && item.path().extension().is_some_and(|ext| ext == "seg")
            {
                paths.push(item.path());
            }
        }
        paths.sort();
        let mut segments = Vec::new();
        let mut rejected = Vec::new();
        let mut ids = BTreeSet::new();
        for path in paths {
            match Segment::open(&path, self.limits) {
                Ok(segment) => {
                    if path.file_stem().and_then(|s| s.to_str())
                        != Some(format!("{:032x}", segment.id()).as_str())
                        || !ids.insert(segment.id())
                    {
                        rejected.push(RejectedSegment {
                            path,
                            reason: "segment identity/name mismatch".into(),
                        });
                    } else {
                        segments.push((path, Arc::new(segment)));
                    }
                }
                Err(error) => rejected.push(RejectedSegment {
                    path,
                    reason: error.to_string(),
                }),
            }
        }
        let index = KeyIndex::build(&segments);
        let groups = self.read_groups(&mut rejected)?;
        let superseded = groups::superseded(&segments, &groups);
        Ok(CacheSnapshot {
            writer: Cache {
                root: self.root.clone(),
                limits: self.limits,
            },
            segments,
            groups,
            rejected: Mutex::new(rejected),
            index,
            superseded: Arc::new(superseded),
            rejection_generation: AtomicU64::new(0),
            revised_superseded: Mutex::new((0, Arc::new(BTreeSet::new()))),
            used_keys: Mutex::new(BTreeSet::new()),
            used_segments: Mutex::new(BTreeSet::new()),
        })
    }
    pub fn publish(&self, records: &[Record]) -> Result<u128, CacheError> {
        self.publish_superseding(records, &[])
    }
    fn publish_superseding(
        &self,
        records: &[Record],
        supersedes: &[u128],
    ) -> Result<u128, CacheError> {
        let (id, bytes) = encode(records, supersedes, self.limits)?;
        self.publish_bytes(id, &bytes, "seg")
    }
    fn publish_bytes(&self, id: u128, bytes: &[u8], extension: &str) -> Result<u128, CacheError> {
        let destination = self.root.join(format!("{id:032x}.{extension}"));
        if destination.exists() {
            if fs::read(&destination)? == bytes {
                return Ok(id);
            }
            return Err(CacheError::Invalid(
                "segment content identity collision".into(),
            ));
        }
        self.check_population_space(bytes.len() as u64)?;
        let nonce = NEXT.fetch_add(1, Ordering::Relaxed);
        let stamp = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_err(|e| CacheError::Invalid(e.to_string()))?
            .as_nanos();
        // A crash between this create and the rename below leaves the file behind; `evict_to_limits` reaps names of
        // this shape once they are older than `store_budget::ORPHAN_TMP_AGE`.
        let temporary = self.root.join(format!(
            ".{id:032x}-{}-{stamp}-{nonce}.tmp",
            std::process::id()
        ));
        let result = (|| {
            let mut file = OpenOptions::new()
                .write(true)
                .create_new(true)
                .open(&temporary)?;
            file.write_all(bytes)?;
            file.flush()?;
            drop(file);
            // On Windows rename never replaces an existing destination. A competing
            // identical publisher may win; compare exact bytes before accepting it.
            // `publish_staged_file` counts the bytes when its rename lands them (and nothing when an identical
            // segment already existed); counting here as well doubled every direct publish in the write accounting.
            self.publish_staged_file(id, &temporary, extension)
        })();
        let _ = fs::remove_file(&temporary);
        result
    }
    pub(crate) fn publish_staged_file(
        &self,
        id: u128,
        temporary: &Path,
        extension: &str,
    ) -> Result<u128, CacheError> {
        let destination = self.root.join(format!("{id:032x}.{extension}"));
        let same = || -> Result<bool, CacheError> {
            use std::io::Read;
            let mut a = fs::File::open(temporary)?;
            let mut b = fs::File::open(&destination)?;
            if a.metadata()?.len() != b.metadata()?.len() {
                return Ok(false);
            }
            let mut left = a.metadata()?.len();
            let mut ab = [0; 65536];
            let mut bb = [0; 65536];
            while left != 0 {
                let n = left.min(ab.len() as u64) as usize;
                a.read_exact(&mut ab[..n])?;
                b.read_exact(&mut bb[..n])?;
                if ab[..n] != bb[..n] {
                    return Ok(false);
                }
                left -= n as u64;
            }
            Ok(true)
        };
        if destination.exists() {
            return if same()? {
                Ok(id)
            } else {
                Err(CacheError::Invalid(
                    "segment content identity collision".into(),
                ))
            };
        }
        match fs::rename(temporary, &destination) {
            Ok(()) => {
                observe_write(fs::metadata(&destination).map(|meta| meta.len()).unwrap_or(0));
                Ok(id)
            }
            Err(error) if destination.exists() => {
                if same()? {
                    Ok(id)
                } else {
                    Err(CacheError::Io(error))
                }
            }
            Err(error) => Err(CacheError::Io(error)),
        }
    }
    /// `live` is an explicit caller-selected record roster. This
    /// neutral storage layer does not invent session or payload dependency rules.
    /// All retained payloads are bytechecked before a base may supersede inputs.
    pub fn compact(
        &self,
        live: &BTreeSet<RecordKey>,
        validate: impl Fn(RecordKey, &[u8], &[(u64, &[u8])]) -> Result<(), String>,
    ) -> Result<CompactResult, CacheError> {
        let _lock = self.compact_lock(false)?;
        self.compact_locked(live, &validate)
    }
    pub(crate) fn compact_lock(&self, wait: bool) -> Result<std::fs::File, CacheError> {
        let lock = OpenOptions::new()
            .create(true)
            .truncate(false)
            .read(true)
            .write(true)
            .open(self.root.join("compact.lock"))?;
        let result = if wait {
            lock.lock_exclusive()
        } else {
            lock.try_lock_exclusive()
        };
        match result {
            Ok(()) => Ok(lock),
            Err(error) if error.kind() == std::io::ErrorKind::WouldBlock => Err(CacheError::Busy),
            Err(error) => Err(error.into()),
        }
    }
    pub(crate) fn compact_locked(
        &self,
        live: &BTreeSet<RecordKey>,
        validate: &impl Fn(RecordKey, &[u8], &[(u64, &[u8])]) -> Result<(), String>,
    ) -> Result<CompactResult, CacheError> {
        self.compact_group(live, validate)
    }
}
impl CacheSnapshot {
    pub fn batch_spool(&self) -> Result<crate::BatchSpool, CacheError> {
        self.writer.batch_spool()
    }
    /// Append through the captured writer without mutating this mapped snapshot.
    /// Used only to flush bounded population queues when no callback was supplied.
    pub fn publish(&self, records: &[Record]) -> Result<u128, CacheError> {
        self.writer.publish(records)
    }

    /// Successful returned views only, including records whose consumer later
    /// rejects semantic replay. Missing/corrupt lookups never become roots.
    /// Storage is bounded by this snapshot's immutable indexed key inventory.
    pub fn record_used_keys(&self) -> BTreeSet<RecordKey> {
        self.used_keys
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .clone()
    }
    /// Current visible immutable key inventory for explicit inspection/compaction.
    /// Superseded or rejected segments contribute no keys.
    pub fn record_keys(&self) -> BTreeSet<RecordKey> {
        let superseded = self.current_superseded();
        self.segments
            .iter()
            .filter(|(_, segment)| !segment.is_rejected() && !superseded.contains(&segment.id()))
            .flat_map(|(_, segment)| segment.keys())
            .collect()
    }
    pub fn segment_count(&self) -> usize {
        self.segments
            .iter()
            .filter(|(_, s)| !s.is_rejected())
            .count()
    }
    pub fn mapped_bytes(&self) -> u64 {
        self.segments
            .iter()
            .map(|(_, segment)| segment.mapped_bytes() as u64)
            .sum()
    }
    pub fn rejected(&self) -> Vec<RejectedSegment> {
        self.rejected
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .clone()
    }
    /// A corrupt/unsupported record is a cache miss. Whole-segment rejection is
    /// visible in `rejected`; no pointer from that segment is admitted again.
    pub fn get<'a>(
        &'a self,
        key: RecordKey,
        validate: impl Fn(&[u8], &[(u64, &[u8])]) -> Result<(), String>,
    ) -> Option<RecordView<'a>> {
        self.get_candidate(key, |payload, symbols| {
            validate(payload, symbols).map(|()| true)
        })
    }
}

#[cfg(windows)]
fn check_available_space(root: &Path, required: u64) -> Result<(), CacheError> {
    use std::os::windows::ffi::OsStrExt;
    #[link(name = "kernel32")]
    extern "system" {
        fn GetDiskFreeSpaceExW(
            directory: *const u16,
            available: *mut u64,
            total: *mut u64,
            free: *mut u64,
        ) -> i32;
    }
    let mut path: Vec<u16> = root.as_os_str().encode_wide().collect();
    if path.contains(&0) {
        return Err(CacheError::Invalid("cache path contains NUL".into()));
    }
    path.push(0);
    let mut available = 0u64;
    // Microsoft GetDiskFreeSpaceExW documents quota-aware u64 available bytes.
    // The terminated path and output remain live for this synchronous call.
    if unsafe {
        GetDiskFreeSpaceExW(
            path.as_ptr(),
            &mut available,
            std::ptr::null_mut(),
            std::ptr::null_mut(),
        )
    } == 0
    {
        return Err(std::io::Error::last_os_error().into());
    }
    if available < required {
        return Err(CacheError::Invalid(format!(
            "cache population requires {required} bytes; only {available} available at {}",
            root.display()
        )));
    }
    Ok(())
}
#[cfg(not(windows))]
fn check_available_space(_root: &Path, _required: u64) -> Result<(), CacheError> {
    // Portable std exposes no quota-aware free-space API. Writes still propagate
    // StorageFull as errors; the Windows-supported population path checks above.
    Ok(())
}
