//! Crash reclamation uses an exclusive OS lifetime capability, never PID or age.
//! Registry records have no ownership edges and are authored atomically with
//! temporary protection roots. Unregistered historical protection is untouched.
use super::*;
use std::sync::{atomic::AtomicU64, Arc, Mutex, OnceLock, Weak};
const NAMESPACE: &str = "protection-lifetimes-v1";
const CURSOR: redb::TableDefinition<&str, &str> =
    redb::TableDefinition::new("protection_registry_cursor_v1");
static NEXT: AtomicU64 = AtomicU64::new(1);
type Reservation = dm_work::retained_memory::AllocationReservation;
struct WeakLifetime {
    owner: Weak<ProtectionLifetime>,
    _lease: Reservation,
}
struct CachedLifetime {
    path: PathBuf,
    _owner: Arc<ProtectionLifetime>,
    _lease: Reservation,
}
#[derive(Default)]
struct Lifetimes {
    weak: BTreeMap<PathBuf, WeakLifetime>,
    recent: std::collections::VecDeque<CachedLifetime>,
}
static LIVE: OnceLock<Mutex<Lifetimes>> = OnceLock::new();
fn lifetime_account() -> Arc<dm_work::retained_memory::AllocationAccount> {
    static ACCOUNT: OnceLock<Arc<dm_work::retained_memory::AllocationAccount>> = OnceLock::new();
    ACCOUNT.get_or_init(|| Arc::new(Default::default())).clone()
}
impl Lifetimes {
    fn cache(&mut self, path: &PathBuf, owner: &Arc<ProtectionLifetime>) -> bool {
        if let Some(index) = self.recent.iter().position(|row| row.path == *path) {
            let entry = self.recent.remove(index).unwrap();
            self.recent.push_back(entry);
            return true;
        }
        let charge = path
            .as_os_str()
            .len()
            .saturating_mul(4)
            .saturating_add(std::mem::size_of::<CachedLifetime>() + 128);
        let Some(lease) = lifetime_account().try_reserve(charge, 1024 * 1024) else {
            return false;
        };
        if self.recent.len() == 64 {
            self.recent.pop_front();
        }
        self.recent.push_back(CachedLifetime {
            path: path.clone(),
            _owner: owner.clone(),
            _lease: lease,
        });
        true
    }
}
struct MaintenanceClock {
    last:Instant, phase:usize, steps:u64, declines:u64, candidates:u64, reclaimed:u64,
}
impl Default for MaintenanceClock {fn default()->Self{Self{last:Instant::now(),phase:0,steps:0,declines:0,candidates:0,reclaimed:0}}}
pub(super) struct ProtectionLifetime {
    token: String,
    path: PathBuf,
    _lock: Lock,
    _lease: Reservation,
    recovered: OnceLock<()>,
    maintenance:Mutex<MaintenanceClock>,
}
impl std::fmt::Debug for ProtectionLifetime {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ProtectionLifetime")
            .field("token", &self.token)
            .finish_non_exhaustive()
    }
}
pub(super) struct ProtectionRegistration {
    pub change: Change,
    pub absent: ReadWitness,
    pub issued: ReadWitness,
    pub scratch: Arc<dm_work::retained_memory::AllocationReservation>,
}
#[derive(serde::Serialize, serde::Deserialize)]
struct Registration {
    token: String,
    root: Key,
}
fn lock_path(store: &Store, token: &str) -> PathBuf {
    store
        .path
        .with_extension("lifetimes")
        .join(format!("{token}.lock"))
}
fn valid_root(root: &Key) -> bool {
    root.namespace == "producer-stage-roots-v1"
        || (root.namespace == root_ownership::PIN_NAMESPACE && root.name.starts_with("pin:"))
}
impl ProtectionLifetime {
    pub(super) fn for_store(store: &Store) -> io::Result<Arc<Self>> {
        let mut live = LIVE
            .get_or_init(|| Mutex::new(Lifetimes::default()))
            .lock()
            .map_err(|_| invalid_data("protection lifetime registry poisoned"))?;
        live.weak.retain(|_, row| row.owner.strong_count() != 0);
        if let Some(row) = live
            .weak
            .get(&store.path)
            .and_then(|row| row.owner.upgrade())
        {
            let admitted = live.cache(&store.path, &row);
            drop(live);
            row.recover(store, admitted);
            return Ok(row);
        }
        let serial = NEXT
            .fetch_update(Ordering::Relaxed, Ordering::Relaxed, |n| n.checked_add(1))
            .map_err(|_| invalid_data("protection token exhausted"))?;
        let time = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_err(error)?
            .as_nanos();
        let token = format!(
            "{:x}",
            Sha256::digest(
                format!(
                    "{}:{time}:{serial}:{}",
                    std::process::id(),
                    store.database_path().display()
                )
                .as_bytes()
            )
        );
        let path = lock_path(store, &token);
        fs::create_dir_all(
            path.parent()
                .ok_or_else(|| invalid_data("protection lock parent"))?,
        )?;
        // Never reuse a lifetime lock file: a collector holds the original inode.
        let file = OpenOptions::new()
            .create_new(true)
            .read(true)
            .write(true)
            .open(&path)?;
        file.try_lock_exclusive()?;
        // Mandatory runtime bookkeeping remains valid under pressure; only
        // optional process retention is admission-gated and capped at64 Stores.
        let account = lifetime_account();
        let lease = account.reserve(
            path.as_os_str().len().saturating_mul(4)
                + token.capacity()
                + std::mem::size_of::<Self>()
                + 512,
        );
        let weak_lease = account.reserve(store.path.as_os_str().len().saturating_mul(4) + 512);
        let lifetime = Arc::new(Self {
            token,
            path,
            _lock: Lock(file),
            _lease: lease,
            recovered: OnceLock::new(),
            maintenance:Mutex::new(MaintenanceClock::default()),
        });
        live.weak.insert(
            store.path.clone(),
            WeakLifetime {
                owner: Arc::downgrade(&lifetime),
                _lease: weak_lease,
            },
        );
        let admitted = live.cache(&store.path, &lifetime);
        drop(live);
        lifetime.recover(store, admitted);
        Ok(lifetime)
    }
    fn recover(&self, store: &Store, admitted: bool) {
        if !admitted {
            return;
        }
        // No LIVE mutex is held across Store IO. Concurrent users wait for this
        // bounded first recovery before publishing their temporary protection.
        // The collector calls only core Store transactions, never for_store.
        self.recovered.get_or_init(||{
            let started=Instant::now();
            let result=store.reclaim_abandoned_protection(32,256*1024,None);
            if let Err(error)=&result{eprintln!("DM_STORE abandoned protection recovery retained old roots: {}: {error}",store.database_path().display());}
            if result.is_ok(){if let Err(error)=store.automatic_maintenance(None){eprintln!("DM_STORE automatic cache maintenance retained remaining roots: {}: {error}",store.database_path().display());}}
            if std::env::var_os("DM_BUILD_TRACE").is_some(){eprintln!("DM_BUILD_TRACE protection startup recovery: {} elapsed={:.3}s result={result:?}",store.database_path().display(),started.elapsed().as_secs_f64());}
        });
        // LIVE is never held here. The try-lock makes maintenance cooperative:
        // concurrent producers keep their original access path, with no wait.
        let Ok(mut clock)=self.maintenance.try_lock()else{return;};
        if clock.last.elapsed()<Duration::from_secs(5){return;}
        clock.last=Instant::now();let phase=clock.phase;clock.phase=(phase+1)%4;
        clock.steps=clock.steps.saturating_add(1);
        let started=Instant::now();
        let result=store.cooperative_maintenance_step(phase,started+Duration::from_millis(100),None);
        match &result{
            Ok(stats)=>{clock.candidates=clock.candidates.saturating_add(stats.candidates as u64);clock.reclaimed=clock.reclaimed.saturating_add(stats.reclaimed as u64);if stats.declined{clock.declines=clock.declines.saturating_add(1);}},
            Err(error)=>{clock.declines=clock.declines.saturating_add(1);eprintln!("DM_STORE cooperative maintenance retained remaining roots: {} phase={phase}: {error}",store.database_path().display());}
        }
        if std::env::var_os("DM_BUILD_TRACE").is_some(){eprintln!("DM_BUILD_TRACE cooperative maintenance: {} phase={phase} elapsed={:.3}s steps={} declines={} candidates={} reclaimed={} result={result:?}",store.database_path().display(),started.elapsed().as_secs_f64(),clock.steps,clock.declines,clock.candidates,clock.reclaimed);}
    }
    pub(super) fn retained_bytes(&self) -> usize {
        std::mem::size_of::<Self>() + self.token.capacity() + self.path.as_os_str().len() * 4 + 256
    }
    pub(super) fn registrations(&self, roots: &[Key]) -> io::Result<Vec<ProtectionRegistration>> {
        if roots.len() > 1024 {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                "protection registration window",
            ));
        }
        let peak = roots
            .iter()
            .try_fold(0usize, |sum, root| {
                sum.checked_add(
                    root.namespace
                        .len()
                        .checked_add(root.name.len())?
                        .checked_add(self.token.len())?
                        .checked_mul(8)?
                        .checked_add(2048)?,
                )
            })
            .ok_or_else(|| invalid_data("protection metadata overflow"))?;
        if peak > 2 * 1024 * 1024 {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                "protection registration workspace bound",
            ));
        }
        let account = Arc::new(dm_work::retained_memory::AllocationAccount::default());
        let scratch = Arc::new(account.try_reserve(peak, 2 * 1024 * 1024).ok_or_else(|| {
            io::Error::new(
                io::ErrorKind::Unsupported,
                "protection registration pressure",
            )
        })?);
        let mut rows = Vec::with_capacity(roots.len());
        let mut bytes = 0usize;
        for root in roots {
            if !valid_root(root) {
                return Err(invalid_data("protection registration root policy"));
            }
            root.encode()?;
            let payload = serde_json::to_vec(&Registration {
                token: self.token.clone(),
                root: root.clone(),
            })
            .map_err(error)?;
            bytes = bytes
                .checked_add(payload.len() * 4 + 512)
                .ok_or_else(|| invalid_data("protection registration overflow"))?;
            if bytes > 1024 * 1024 {
                return Err(io::Error::new(
                    io::ErrorKind::InvalidInput,
                    "protection registration metadata bound",
                ));
            }
            let key = Key::new(
                NAMESPACE,
                format!(
                    "{}:{:x}",
                    self.token,
                    Sha256::digest(root.encode()?.as_bytes())
                ),
            );
            let issued = ReadWitness {
                key: key.clone(),
                value_digest: Some(format!("{:x}", Sha256::digest(&payload))),
            };
            rows.push(ProtectionRegistration {
                absent: ReadWitness {
                    key: key.clone(),
                    value_digest: None,
                },
                issued,
                scratch: scratch.clone(),
                change: Change::Put(key, payload),
            });
        }
        Ok(rows)
    }
}
#[derive(Debug, Default)]
pub struct ProtectionReclamationStats {
    pub scanned: usize,
    /// Selected rows whose exact reclamation checks ran in this step.
    pub processed: usize,
    /// Selected rows postponed by the cooperative deadline.
    pub deferred: usize,
    pub live: usize,
    pub reclaimed: usize,
    pub conflicts: usize,
    pub blocked: usize,
    pub complete_pass: bool,
}
impl Store {
    /// Bounded explicit startup/maintenance work. Missing lock files and all lock
    /// errors fail closed; the collector never creates/replaces token files.
    pub fn reclaim_abandoned_protection(
        &self,
        max_rows: usize,
        max_bytes: usize,
        cancel: Option<&AtomicBool>,
    ) -> io::Result<ProtectionReclamationStats> {
        self.reclaim_abandoned_protection_until(max_rows,max_bytes,cancel,None)
    }
    pub(super) fn reclaim_abandoned_protection_until(&self,max_rows:usize,max_bytes:usize,cancel:Option<&AtomicBool>,deadline:Option<Instant>)->io::Result<ProtectionReclamationStats>{
        if max_rows == 0 || max_rows > 128 || max_bytes == 0 || max_bytes > 1024 * 1024 {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                "protection collection budget",
            ));
        }
        let account = Arc::new(dm_work::retained_memory::AllocationAccount::default());
        let _scratch = account
            .try_reserve(
                max_bytes.saturating_mul(4).saturating_add(128 * 4096),
                8 * 1024 * 1024,
            )
            .ok_or_else(|| {
                io::Error::new(io::ErrorKind::Unsupported, "protection collection pressure")
            })?;
        let prefix = format!(
            "{{\"namespace\":{},\"name\":",
            serde_json::to_string(NAMESPACE).map_err(error)?
        );
        let upper = format!("{prefix}~");
        let (keys, complete) = self.session.transaction(self, cancel, |tx| {
            let mut cursor = tx.open_table(CURSOR).map_err(error)?;
            let old = cursor
                .get("cursor")
                .map_err(error)?
                .map(|v| v.value().to_owned());
            let heads = tx.open_table(HEADS).map_err(error)?;
            let mut keys = Vec::new();
            let mut bytes = 0usize;
            let mut complete = true;
            let mut last = None;
            for row in heads
                .range(old.as_deref().unwrap_or(&prefix)..upper.as_str())
                .map_err(error)?
            {
                if !keys.is_empty() && deadline.is_some_and(|end|Instant::now()>=end){complete=false;break;}
                let (key, head) = row.map_err(error)?;
                if old.as_deref() == Some(key.value()) {
                    continue;
                }
                let cost = immutable_records::decode_head(head.value())?
                    .1
                    .saturating_add(key.value().len())
                    .saturating_add(512);
                if keys.len() == max_rows || cost > max_bytes.saturating_sub(bytes) {
                    if keys.is_empty() {
                        return Err(invalid_data("protection record exceeds collection bound"));
                    }
                    complete = false;
                    break;
                }
                let parsed: Key = serde_json::from_str(key.value()).map_err(error)?;
                if parsed.namespace != NAMESPACE {
                    return Err(invalid_data("protection namespace index"));
                }
                keys.push(parsed);
                bytes += cost;
                last = Some(key.value().to_owned());
            }
            drop(heads);
            let next = if complete { None } else { last.or_else(|| old.clone()) };
            let changed = next != old;
            if changed {
                if let Some(next) = &next {
                    cursor.insert("cursor", next.as_str()).map_err(error)?;
                } else {
                    cursor.remove("cursor").map_err(error)?;
                }
            }
            drop(cursor);
            Ok((if changed { Commit::Applied } else { Commit::Conflict },
                (keys, complete), next.as_ref().map_or(128, |value| value.len() + 128)))
        })?;
        let batch = self.read_many_bounded(&keys, 64 * 1024, max_bytes, cancel)?;
        let mut stats = ProtectionReclamationStats {
            scanned: keys.len(),
            complete_pass: complete,
            ..Default::default()
        };
        for ((key, raw), observed) in keys.iter().zip(batch.values).zip(batch.witnesses) {
            // Selection already advances the exact cursor. Unprocessed rows
            // remain protected and are reconsidered on its next complete pass.
            // Once selected and admitted, check at least one row even if IO consumed
            // the deadline. One bounded read/commit can overrun the time target.
            if stats.processed != 0 && deadline.is_some_and(|end|Instant::now()>=end){stats.complete_pass=false;stats.deferred=keys.len().saturating_sub(stats.processed);break;}
            stats.processed += 1;
            let Some(raw) = raw else { continue };
            let row: Registration = serde_json::from_slice(&raw).map_err(error)?;
            if row.token.len() != 64
                || !row.token.bytes().all(|c| c.is_ascii_hexdigit())
                || !valid_root(&row.root)
                || key.name
                    != format!(
                        "{}:{:x}",
                        row.token,
                        Sha256::digest(row.root.encode()?.as_bytes())
                    )
            {
                return Err(invalid_data("protection registration identity"));
            }
            let file = match OpenOptions::new()
                .read(true)
                .write(true)
                .open(lock_path(self, &row.token))
            {
                Ok(file) => file,
                Err(_) => {
                    stats.blocked += 1;
                    continue;
                }
            };
            if file.try_lock_exclusive().is_err() {
                stats.live += 1;
                continue;
            }
            let _exclusive = Lock(file);
            let mut roots =
                self.witness_many(std::slice::from_ref(&row.root), 64 * 1024, cancel)?;
            let root = roots
                .pop()
                .ok_or_else(|| invalid_data("protection root witness missing"))?;
            let mut changes = vec![Change::Delete(key.clone())];
            if root.value_digest.is_some() {
                changes.push(Change::Delete(root.key.clone()));
            }
            match self.commit(&[observed, root], &changes, cancel) {
                Ok(Commit::Applied) => stats.reclaimed += 1,
                Ok(Commit::Conflict) => stats.conflicts += 1,
                Err(e) if e.kind() == io::ErrorKind::WouldBlock => stats.blocked += 1,
                Err(e) => return Err(e),
            }
        }
        if std::env::var_os("DM_BUILD_TRACE").is_some() {
            eprintln!("DM_BUILD_TRACE abandoned protection: {stats:?}");
        }
        Ok(stats)
    }
}
