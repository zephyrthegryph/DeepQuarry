use super::{
    control,
    protocol::{self, Reply, Request},
    transport,
};
use std::{
    collections::{BTreeMap, VecDeque},
    io,
    path::PathBuf,
    sync::{
        atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering},
        Arc, Condvar, Mutex,
    },
    time::{Duration, Instant},
};
#[path = "admission_deadline.rs"]
mod admission_deadline;
use super::admission_limits;
#[path = "service_generation_admission.rs"]
mod generation_admission;
#[path = "service_request_threads.rs"]
mod request_threads;
#[path = "service_housekeeping.rs"]
mod housekeeping;
#[cfg(test)]
#[path = "service_queue_tests.rs"]
mod queue_tests;
#[path = "soft_memory.rs"]
mod soft_memory;
/// Hosts are retained per manifest and semantic configuration. Supersession also
/// requires the same logical destination. Different defines targeting one file
/// serialize through the existing output lease but do not cancel each other.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Ord, PartialOrd)]
enum RequestCommand {
    Compile,
}
impl From<crate::request::BuildCommand> for RequestCommand {
    fn from(command: crate::request::BuildCommand) -> Self {
        use crate::request::BuildCommand;
        match command {
            BuildCommand::Compile => Self::Compile,
        }
    }
}
/// What an engine template is, for keying sessions and requests: its bytes, not where a checkout keeps it. Every worktree has its
/// own copy of `native_template.bin`, and keying by path gave each worktree its own ~10 GB session of the same variant (reported
/// as `variant-mismatch` misses and, with two of them resident, `hard-memory-limit` evictions). An unreadable file falls back to
/// its path so a bad request still gets a session of its own and fails the same way it always did.
#[derive(Clone, Debug, Eq, PartialEq, Ord, PartialOrd)]
enum EngineIdentity {
    Content(u128),
    Path(PathBuf),
}
impl EngineIdentity {
    fn of(path: &std::path::Path) -> Self {
        match std::fs::read(path) {
            Ok(bytes) => Self::Content(xxhash_rust::xxh3::xxh3_128(&bytes)),
            Err(_) => Self::Path(path.to_path_buf()),
        }
    }
}
#[derive(Clone, Debug, Eq, PartialEq, Ord, PartialOrd)]
struct RequestKey {
    command: RequestCommand,
    defines: BTreeMap<String, String>,
    engine: Option<EngineIdentity>,
    bootstrap: bool,
    destination: PathBuf,
    image: Option<PathBuf>,
    native_bundle: bool,
    output_store: Option<PathBuf>,
    replay: Option<PathBuf>,
    record_inputs: Option<PathBuf>,
}
impl RequestKey {
    fn of(request: &crate::request::BuildRequest, manifest: &std::path::Path) -> Self {
        Self {
            command: request.command.into(),
            defines: request.defines.clone(),
            engine: request.engine_template.as_deref().map(EngineIdentity::of),
            bootstrap: request.bootstrap_catalog,
            image: request.emit_image.clone(),
            native_bundle: request.native_bundle,
            destination: request.artifact_directory.as_ref().map_or_else(
                || manifest.to_path_buf(),
                |directory| {
                    manifest
                        .file_name()
                        .map_or_else(|| manifest.to_path_buf(), |name| directory.join(name))
                },
            ),
            output_store: request.output_store.clone(),
            replay: request.replay_inputs.clone(),
            record_inputs: request.record_inputs.clone(),
        }
    }
}
struct LatestRequest {
    slot: Arc<Slot>,
    key: RequestKey,
    token: control::Cancellation,
}
impl LatestRequest {
    fn register(slot: &Arc<Slot>, key: RequestKey, token: control::Cancellation) -> Self {
        if let Some(previous) = slot
            .newest
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .insert(key.clone(), token.clone())
        {
            previous.cancel();
        }
        Self {
            slot: Arc::clone(slot),
            key,
            token,
        }
    }
}
impl Drop for LatestRequest {
    fn drop(&mut self) {
        let mut newest = self.slot.newest.lock().unwrap_or_else(|e| e.into_inner());
        if newest
            .get(&self.key)
            .is_some_and(|token| token.same_request(&self.token))
        {
            newest.remove(&self.key);
        }
    }
}
struct Slot {
    request_serial: Mutex<()>,
    host: Mutex<crate::runner_host::BuildHost>,
    newest: Mutex<BTreeMap<RequestKey, control::Cancellation>>,
    last: Mutex<Instant>,
    idle_tier: AtomicUsize,
}
/// A session is a project directory under one compiler (engine bytes, bootstrap): not a manifest file and not a define set.
/// Production, test and bench builds of one tree, and a worktree switch, are different inputs of the same session; the host keeps
/// each (project, defines) variant's own state (`BuildHost::engine`, `switch_variant`) and shares everything define-independent.
#[derive(Clone, Debug, Eq, PartialEq, Ord, PartialOrd)]
struct SessionKey {
    /// The project directory (the compile root); a manifest path is reduced to its directory.
    manifest: PathBuf,
    engine: Option<EngineIdentity>,
    bootstrap: bool,
}
impl SessionKey {
    fn of(
        manifest: PathBuf,
        config: Option<&crate::request::BuildRequest>,
    ) -> Self {
        Self {
            manifest: session_root(manifest),
            engine: config.and_then(|request| request.engine_template.as_deref()).map(EngineIdentity::of),
            bootstrap: config.is_some_and(|request| request.bootstrap_catalog),
        }
    }
}
/// The directory a manifest belongs to; anything that is not a `.dme` file path is already a directory.
fn session_root(manifest: PathBuf) -> PathBuf {
    let is_manifest = manifest
        .extension()
        .is_some_and(|extension| extension.eq_ignore_ascii_case("dme"));
    match manifest.parent() {
        Some(parent) if is_manifest && !parent.as_os_str().is_empty() => parent.to_path_buf(),
        _ => manifest,
    }
}
/// Why recent sessions disappeared (bounded, newest last), so the next compile of that session can say why it missed.
static EVICTIONS: Mutex<VecDeque<(SessionKey, String)>> = Mutex::new(VecDeque::new());
const EVICTION_LEDGER: usize = 64;
fn note_eviction(key: &SessionKey, why: &str) {
    let mut ledger = EVICTIONS.lock().unwrap_or_else(|e| e.into_inner());
    ledger.retain(|(old, _)| old != key);
    ledger.push_back((key.clone(), why.to_string()));
    while ledger.len() > EVICTION_LEDGER {
        ledger.pop_front();
    }
}
fn take_eviction(key: &SessionKey) -> Option<String> {
    let mut ledger = EVICTIONS.lock().unwrap_or_else(|e| e.into_inner());
    let at = ledger.iter().position(|(old, _)| old == key)?;
    ledger.remove(at).map(|(_, why)| why)
}
/// Release a whole idle session, storing its patch bases first (a base already stored is not written again): with several
/// compile roots one root's session is released for another's, and its next compile restores the base instead of compiling whole.
fn store_and_drop(key: &SessionKey, slot: Arc<Slot>) {
    let started = Instant::now();
    if let Ok(host) = slot.host.try_lock() {
        let emergency = soft_memory::adaptive_pressure(transport::private_bytes().unwrap_or(0))
            .is_some_and(|pressure| pressure.emergency);
        host.spill_for_admission(emergency);
    }
    let seconds = started.elapsed().as_secs_f64();
    if seconds >= 0.05 {
        super::emit_stderr(format_args!(
            "dmbd released session {}: stored its patch bases in {seconds:.2}s",
            key.manifest.display()
        ));
    }
    drop(slot);
}
/// Builds admitted by memory and still running (`Shared::await_memory`), daemon-wide.
static IN_FLIGHT: Mutex<soft_memory::InFlight> = Mutex::new(soft_memory::InFlight::EMPTY);
fn lock_in_flight() -> std::sync::MutexGuard<'static, soft_memory::InFlight> {
    IN_FLIGHT.lock().unwrap_or_else(|e| e.into_inner())
}
/// A build's place in `IN_FLIGHT`, released when the build ends (or its request fails before it starts).
pub(super) struct MemoryClaim(u64, Option<MachineClaim>);

// The existing InFlight accounts for growth within one process. Other
// versions subtract measured growth once per process (old markers reserve in full). The kernel
// releases a crashed owner's file lock even if its marker still exists.
struct MachineClaim { _lease: std::fs::File }
struct AdmissionGate {
    _serial: std::fs::File,
    dir: PathBuf,
    peers: usize,
    reserved: u64,
}
fn claim_baseline(id: &str) -> Option<(u32, u64, u64)> {
    let mut fields = id.split('-');
    let pid = fields.next()?.parse().ok()?;
    fields.next()?.parse::<u64>().ok()?;
    let private = fields.next()?.parse().ok()?;
    let resident = fields.next()?.parse().ok()?;
    fields.next().is_none().then_some((pid, private, resident))
}

fn outstanding_peer(total: u64, start: (u64, u64), now: Option<(u64, u64)>) -> u64 {
    // The admission budget uses the smaller of physical and commit headroom.
    // Only growth already charged to both may reduce the outstanding amount.
    let Some((p, r)) = now else { return total };
    total.saturating_sub(p.saturating_sub(start.0).min(r.saturating_sub(start.1)))
}

#[test]
fn peer_claims_deduct_growth_once_and_keep_unknown_or_paged_out_reserves() {
    assert_eq!(claim_baseline("12-1"), None);
    assert_eq!(claim_baseline("12-1-20-10"), Some((12, 20, 10)));
    assert_eq!(outstanding_peer(24, (20, 10), Some((34, 22))), 12);
    assert_eq!(outstanding_peer(24, (20, 10), Some((34, 9))), 24);
    assert_eq!(outstanding_peer(24, (20, 10), None), 24);
    assert_eq!(outstanding_peer(24, (20, 10), Some((50, 60))), 0);
}

impl AdmissionGate {
    fn open(dir: PathBuf) -> io::Result<Self> {
        std::fs::create_dir_all(&dir)?;
        let serial = std::fs::OpenOptions::new().read(true).write(true).create(true).truncate(false).open(dir.join("admission.lock"))?;
        serial.lock()?;
        let mut gate = Self { _serial: serial, dir, peers: 0, reserved: 0 };
        let mut peers = BTreeMap::<u32, (u64, u64, u64)>::new();
        for row in std::fs::read_dir(&gate.dir)? {
            let path = row?.path();
            let Some(name) = path.file_name().and_then(|n| n.to_str()) else { continue };
            let Some((id, size)) = name.split_once(".claim-") else { continue };
            let Ok(bytes) = size.parse::<u64>() else { continue };
            let file = std::fs::OpenOptions::new().write(true).open(&path)?;
            match file.try_lock() {
                Ok(()) => { drop(file); let _ = std::fs::remove_file(path); }
                Err(std::fs::TryLockError::WouldBlock) => {
                    if !id.starts_with(&format!("{}-", std::process::id())) {
                        gate.peers += 1;
                        // The suffix remains compatible with old readers. A legacy
                        // or malformed claim carries no credit for observed growth.
                        if let Some((pid, private, resident)) = claim_baseline(id) {
                            let row = peers.entry(pid).or_insert((0, private, resident));
                            row.0 = row.0.saturating_add(bytes);
                            row.1 = row.1.min(private);
                            row.2 = row.2.min(resident);
                        } else {
                            gate.reserved = gate.reserved.saturating_add(bytes);
                        }
                    }
                }
                Err(std::fs::TryLockError::Error(e)) => return Err(e),
            }
        }
        for (pid, (total, private, resident)) in peers {
            let left = outstanding_peer(total, (private, resident), transport::peer_memory(pid));
            gate.reserved = gate.reserved.saturating_add(left);
        }
        Ok(gate)
    }
    fn reserve(&self, id: u64, bytes: u64) -> io::Result<MachineClaim> {
        let pid = std::process::id();
        let baseline = transport::peer_memory(pid)
            .map(|(p, r)| format!("-{p}-{r}")).unwrap_or_default();
        let f = std::fs::File::create(self.dir.join(format!("{pid}-{id}{baseline}.claim-{bytes}")))?;
        f.lock()?;
        Ok(MachineClaim { _lease: f })
    }
}

#[test]
fn machine_reservation_survives_admission_unlock_and_releases_on_drop() {
    let dir = std::env::temp_dir().join(format!("dmb-reservation-{}", std::process::id()));
    let gate = AdmissionGate::open(dir.clone()).unwrap();
    let claim = gate.reserve(1, 123).unwrap();
    let foreign = std::fs::File::create(dir.join("0-1.claim-678")).unwrap();
    foreign.lock().unwrap();
    drop(gate);
    assert_eq!(AdmissionGate::open(dir.clone()).unwrap().reserved, 678);
    drop((foreign, claim));
    assert_eq!(AdmissionGate::open(dir.clone()).unwrap().reserved, 0);
    std::fs::remove_file(dir.join("admission.lock")).unwrap();
    std::fs::remove_dir(dir).unwrap();
}
impl Drop for MemoryClaim {
    fn drop(&mut self) {
        lock_in_flight().remove(self.0);
    }
}
const HOT_GROWTH_DEFAULT: u64 = 2_000_000_000;
const COLD_GROWTH_DEFAULT: u64 = 12_000_000_000;
/// A scheduling hint only. Walk a bounded set of literal siblings, including
/// inactive branches. Never discount unknown inputs, assets, macro expansion,
/// maps or a small manifest whose reachable source is large.
fn standalone_probe(path: &std::path::Path) -> bool {
    use std::io::Read;
    let mut left = 64 * 1024usize;
    let mut pending = vec![path.to_owned()];
    for _ in 0..8 {
        let Some(current) = pending.pop() else { return true };
        if !std::fs::symlink_metadata(&current)
            .is_ok_and(|m| m.is_file() && m.len() <= left as u64)
        {
            return false;
        }
        let Ok(file) = std::fs::File::open(&current) else { return false };
        let mut src = String::new();
        if file.take(left as u64 + 1).read_to_string(&mut src).is_err()
            || src.len() > left || src.contains(['\'', '\\'])
        {
            return false;
        }
        left -= src.len();
        for line in src.lines().map(str::trim) {
            if !line.contains('#') { continue; }
            let mut words = line.split_ascii_whitespace();
            match (words.next(), words.next(), words.next(), words.next()) {
                (Some("#include"), Some(arg), None, None) => {
                    let Some(name) = arg.strip_prefix('"').and_then(|x| x.strip_suffix('"')) else {
                        return false;
                    };
                    if pending.len() >= 8 || !name.ends_with(".dm")
                        || !name.bytes().all(|b| b.is_ascii_alphanumeric() || b"_-.".contains(&b))
                    {
                        return false;
                    }
                    pending.push(current.with_file_name(name));
                }
                (Some("#ifdef" | "#ifndef" | "#undef"), Some(_), None, None)
                | (Some("#endif" | "#else"), None, None, None) => {}
                (Some("#define"), Some(name), Some(value), None)
                    if !name.contains('(') && value.parse::<i32>().is_ok() => {}
                _ => return false,
            }
        }
    }
    pending.is_empty()
}
/// Memory predictions include the actual entry point, macro view and output
/// pipeline. Revision-specific destination paths must never fragment training.
#[derive(Clone, Debug, Eq, PartialEq, Ord, PartialOrd)]
struct GrowthKey {
    session: SessionKey,
    manifest: PathBuf,
    variant: u64,
    native: bool,
    hot: bool,
    frontend_only: bool,
}
impl GrowthKey {
    fn new(session: &SessionKey, manifest: &std::path::Path, hot: bool, request: Option<&crate::request::BuildRequest>) -> Self {
        use std::hash::{Hash, Hasher};
        let mut hash = std::collections::hash_map::DefaultHasher::new();
        if let Some(req) = request {
            (&req.defines, req.emit_image.is_some(), req.native_bundle, req.exact_inputs, req.no_cache).hash(&mut hash);
        }
        Self { session: session.clone(), manifest: manifest.to_owned(), variant: hash.finish(), native: request.is_some_and(|r| r.native_bundle), hot, frontend_only: false }
    }
}
static GROWTH: Mutex<BTreeMap<GrowthKey, u64>> = Mutex::new(BTreeMap::new());
// The adaptive retained budget measures *idle* state. A second checkout
// finishing just before its sibling must not be torn down to cover a
// transient publication peak. Bound the grace by one ordinary edit and
// the existing executor idle deadline. Pressure and explicit caps win.
fn defer_idle_trim(
    pressure: Option<soft_memory::Pressure>,
    excess: u64,
    running: usize,
    idle: Duration,
) -> bool {
    pressure.is_some_and(|p| !p.soft && !p.hard && !p.emergency)
        && excess <= HOT_GROWTH_DEFAULT
        && (running > 0 || idle < housekeeping::EXECUTOR_IDLE)
}

fn expected_growth(key: &GrowthKey) -> u64 {
    let learned = GROWTH.lock().unwrap_or_else(|e| e.into_inner()).get(key).copied();
    // A matching native frontend avoids the cold graph, but native
    // publication still needs substantially more room than a DMB patch.
    let initial = match (key.hot, key.native) {
        // The direct native compiler omits the legacy DMB graph. The
        // measured first station image peaks near 5.6 GB, with two
        // identical hosts sharing a peak under 7 GB. Reserve 8 GB per
        // independent request until a project-specific sample exists.
        #[cfg(feature = "rd-native-compiler")]
        (false, true) => 8_000_000_000,
        (false, _) => COLD_GROWTH_DEFAULT,
        #[cfg(feature = "rd-native-compiler")]
        (true, true) if !key.frontend_only => HOT_GROWTH_DEFAULT,
        (true, true) => 6_000_000_000,
        (true, false) => HOT_GROWTH_DEFAULT,
    };
    if key.native && key.hot {
        // A reclaimed downstream owner cannot use the resident edit estimate.
        // Even a near-zero sample can be allocator reuse rather than a tiny
        // working set. Keep a floor and additional headroom for new pages.
        let floor = if key.frontend_only { initial } else { HOT_GROWTH_DEFAULT };
        return learned.map_or(initial, |bytes| bytes.saturating_add(bytes / 3).max(floor));
    }
    learned.map_or(initial, |bytes| bytes.saturating_add(bytes / 7))
}
fn note_growth(key: GrowthKey, growth: u64) {
    let mut samples = GROWTH.lock().unwrap_or_else(|e| e.into_inner());
    if samples.len() >= 512 && !samples.contains_key(&key) {
        samples.pop_first();
    }
    if key.native && key.hot {
        let high = samples.entry(key).or_default();
        *high = (*high).max(growth);
    } else {
        samples.insert(key, growth);
    }
}
/// Samples the process's private bytes every 100 ms while a request runs and keeps the maximum.
struct PeakSampler {
    peak: Arc<AtomicU64>,
    stop: Arc<AtomicBool>,
    thread: Option<std::thread::JoinHandle<()>>,
}
impl PeakSampler {
    fn start() -> Self {
        let peak = Arc::new(AtomicU64::new(0));
        let stop = Arc::new(AtomicBool::new(false));
        let (peak_in, stop_in) = (Arc::clone(&peak), Arc::clone(&stop));
        let thread = std::thread::Builder::new()
            .name("dmbd-peak-sampler".into())
            .spawn(move || {
                while !stop_in.load(Ordering::Acquire) {
                    if let Some(bytes) = transport::private_bytes() {
                        peak_in.fetch_max(bytes, Ordering::AcqRel);
                    }
                    std::thread::park_timeout(Duration::from_millis(100));
                }
            })
            .ok();
        Self { peak, stop, thread }
    }
    fn stop_sampling(&mut self) {
        self.stop.store(true, Ordering::Release);
        if let Some(thread) = self.thread.take() {
            thread.thread().unpark();
            let _ = thread.join();
        }
    }
    fn finish(mut self) -> Option<u64> {
        self.stop_sampling();
        Some(self.peak.load(Ordering::Acquire)).filter(|bytes| *bytes > 0)
    }
}
impl Drop for PeakSampler {
    fn drop(&mut self) { self.stop_sampling(); }
}
impl Slot {
    fn lock_request_until(
        &self,
        deadline: &admission_deadline::AdmissionDeadline,
    ) -> io::Result<std::sync::MutexGuard<'_, ()>> {
        loop {
            control::checkpoint()?;
            let remaining = deadline.remaining(Instant::now())?;
            match self.request_serial.try_lock() {
                Ok(guard) => return Ok(guard),
                Err(std::sync::TryLockError::Poisoned(error)) => return Ok(error.into_inner()),
                Err(std::sync::TryLockError::WouldBlock) => {}
            }
            std::thread::sleep(Duration::from_millis(20).min(remaining));
        }
    }
    #[cfg(test)]
    fn lock_host(&self) -> io::Result<std::sync::MutexGuard<'_, crate::runner_host::BuildHost>> {
        self.lock_host_until(&admission_deadline::AdmissionDeadline::new(Instant::now()), &|_| {})
    }
    /// The session's host, waiting at most until `deadline` (and leaving at once when the request is cancelled). A host whose
    /// last holder panicked is poisoned and may be half-updated (a declaration request begun and never published): `reset`
    /// replaces it with an empty host before anyone reuses it, the way the build path resets the host after its own panic.
    fn lock_host_until(
        &self,
        deadline: &admission_deadline::AdmissionDeadline,
        reset: &dyn Fn(&mut crate::runner_host::BuildHost),
    ) -> io::Result<std::sync::MutexGuard<'_, crate::runner_host::BuildHost>> {
        loop {
            control::checkpoint()?;
            let remaining = deadline.remaining(Instant::now())?;
            match self.host.try_lock() {
                Ok(host) => return Ok(host),
                Err(std::sync::TryLockError::Poisoned(error)) => {
                    let mut host = error.into_inner();
                    reset(&mut host);
                    self.host.clear_poison();
                    super::emit_stderr(format_args!(
                        "dmbd session: the previous holder of this session panicked; retained session cleared before reuse"
                    ));
                    return Ok(host);
                }
                Err(std::sync::TryLockError::WouldBlock) => {}
            }
            std::thread::sleep(Duration::from_millis(20).min(remaining));
        }
    }
}
struct Shared {
    engines: Arc<crate::runner_host::EnginePayloads>,
    executors: Arc<crate::runner_host::ExecutorPools>,
    procedures: Arc<crate::symbolic::shared_procedure_code::SharedProcedureCode>,
    store: Arc<crate::shared_store::SharedStore>,
    compiler: u128,
    retiring: AtomicBool,
    slots: Mutex<BTreeMap<SessionKey, Arc<Slot>>>,
    running: Mutex<usize>,
    workers: Mutex<usize>,
    max_workers: usize,
    soft_private_bytes: u64,
    capacity: Condvar,
    waiters: Mutex<WorkerQueue>,
    connections: AtomicUsize,
    /// Requests that were sent `Accepted` and have not finished (queued on a project lock, memory or workers, building, or an
    /// analysis): a retiring daemon drains every one before it exits (`generation_admission::AcceptedRequest`).
    accepted: AtomicUsize,
}
impl Shared {
    /// Soft pressure: the machine is running short of available memory (adaptive budget), or this process passed its fixed soft limit.
    fn under_memory_pressure(&self, bytes: u64) -> bool {
        soft_memory::adaptive_pressure(bytes).map_or(bytes >= self.soft_private_bytes, |pressure| pressure.soft)
    }
    fn over_hard_ceiling(&self, bytes: u64) -> bool {
        soft_memory::adaptive_pressure(bytes)
            .map_or_else(|| bytes >= soft_memory::hard(self.soft_private_bytes).unwrap_or(u64::MAX), |pressure| pressure.hard)
    }
    /// True when available physical memory is below half the reserve: even the newest session may be degraded.
    fn memory_emergency(&self) -> bool {
        soft_memory::adaptive_pressure(transport::private_bytes().unwrap_or(0)).is_some_and(|pressure| pressure.emergency)
    }
    /// Admission by memory (adaptive budget only). A compile is expected to grow the process by `expected_growth` (what this
    /// session's last build of the same kind grew it, else a conservative default); it starts only while the machine would still
    /// have the reserve free afterwards, counting what the builds already running have not grown yet (`soft_memory::InFlight`:
    /// several compile roots build at once). When it would not: idle sessions of other projects are released least recently used
    /// first (never a session with a build running), then the request waits for running builds to finish: a second compile queues
    /// instead of pushing the machine into paging. Progress guarantee: with no build running and nothing left to release, the build
    /// is admitted anyway and the shortfall is logged, so a machine that is simply too small slows down instead of refusing every
    /// build. The claim returned is held until the build ends.
    fn await_memory(&self, prediction: &GrowthKey,
        deadline: &admission_deadline::AdmissionDeadline, mut before_release: impl FnMut()) -> io::Result<MemoryClaim> {
        deadline.remaining(Instant::now())?;
        // The daemon-wide budget applies to every mode: a build is admitted against what it is expected to add.
        let GrowthKey { session: key, manifest, .. } = prediction;
        let hot = prediction.hot;
        let mut need = expected_growth(prediction);
        // A small closed include tree has bounded source and no resource inputs.
        // A small *manifest* alone says nothing about the size of its tree.
        if !hot && need == COLD_GROWTH_DEFAULT && standalone_probe(manifest) {
            need = HOT_GROWTH_DEFAULT;
        }
        before_release();
        // Retention limits parked state. The admission gate accounts for
        // transient peak growth separately, including simultaneous requests.
        // Charging both here ejects siblings even when the build fits.
        let extra = if soft_memory::adaptive_reserve().is_none() {
            need.min(soft_memory::effective_retained_budget(transport::private_bytes().unwrap_or(0)) / 2)
        } else { 0 };
        self.enforce_retained_budget(Some(key), extra);
        let claim = |inflight: &mut soft_memory::InFlight, private: u64| MemoryClaim(inflight.insert(need, private), None);
        let Some(reserve) = soft_memory::adaptive_reserve() else {
            let private = transport::private_bytes().unwrap_or(0);
            return Ok(claim(&mut lock_in_flight(), private));
        };
        let started = Instant::now();
        let mut reported = Duration::ZERO;
        let mut tried_shedding = false;
        loop {
            deadline.remaining(Instant::now())?;
            let gate = AdmissionGate::open(super::resident::state_dir().join("reservations"))?;
            let private = transport::private_bytes().unwrap_or(0);
            let Some(available) = soft_memory::available() else { return Ok(claim(&mut lock_in_flight(), private)) };
            // The check and the claim happen under one lock: two requests arriving together cannot both count the same free memory.
            let mut inflight = lock_in_flight();
            let outstanding = inflight.outstanding(private).saturating_add(gate.reserved);
            let running = inflight.len() + gate.peers;
            let fits = soft_memory::admits(available, outstanding, need, reserve);
            if fits || (gate.peers == 0 && inflight.len() == 0 && tried_shedding) {
                let mut admitted = claim(&mut inflight, private);
                drop(inflight);
                admitted.1 = Some(gate.reserve(admitted.0, need)?);
                if !fits {
                    super::emit_stderr(format_args!("dmbd memory admission: sole build after shedding, available={available} need={need} reserve={reserve}"));
                }
                if started.elapsed() >= Duration::from_secs(1) {
                    super::emit_stderr(format_args!(
                        "dmbd memory admission: admitted {} {} build after {:.1}s ({:.1} GB available, {:.1} GB still expected by {} running, needs {:.1} GB above a {:.1} GB reserve)",
                        key.manifest.display(),
                        if hot { "hot" } else { "cold" },
                        started.elapsed().as_secs_f64(),
                        available as f64 / 1e9,
                        outstanding as f64 / 1e9,
                        running,
                        need as f64 / 1e9,
                        reserve as f64 / 1e9
                    ));
                }
                return Ok(admitted);
            }
            drop(inflight);
            drop(gate);
            control::checkpoint()?;
            // A queued request has no reservation yet. While other builds
            // are live, shed for their commitments only. Reconsider our own
            // peak once their temporary allocations have been released.
            let committed_free = available.saturating_sub(outstanding);
            if (running == 0 || committed_free < reserve)
                && soft_memory::admission_may_shed(committed_free, need, reserve, private, soft_memory::effective_retained_budget(private))
            {
                // A sibling can finish its first build while this admission
                // waits. Its graph did not exist when the request was queued.
                before_release();
                if self.shed_one_idle(key, available, need, reserve) {
                    continue;
                }
            }
            if running == 0 {
                tried_shedding = true;
                continue;
            }
            if started.elapsed() >= reported {
                reported += Duration::from_secs(30);
                super::emit_stderr(format_args!(
                    "dmbd memory admission: {} {} build waits for {running} running build(s) ({:.1} GB available, {:.1} GB still expected by them, needs {:.1} GB above a {:.1} GB reserve, waited {:.0}s)",
                    key.manifest.display(),
                    if hot { "hot" } else { "cold" },
                    available as f64 / 1e9,
                    outstanding as f64 / 1e9,
                    need as f64 / 1e9,
                    reserve as f64 / 1e9,
                    started.elapsed().as_secs_f64()
                ));
            }
            std::thread::sleep(Duration::from_millis(200).min(deadline.remaining(Instant::now())?));
        }
    }
    /// Release one parked configuration before sacrificing a checkout's
    /// active frontend and journal. Never hold the directory lock during I/O.
    fn trim_idle_variant(&self, keep: Option<&SessionKey>) -> bool {
        let victim = {
            let slots = self.slots.lock().unwrap_or_else(|e| e.into_inner());
            slots.iter()
                .filter(|(key, slot)| Some(*key) != keep && Arc::strong_count(slot) == 1
                    && slot.host.try_lock().is_ok_and(|host| host.stashed_variants() != 0))
                .min_by_key(|(_, slot)| *slot.last.lock().unwrap_or_else(|e| e.into_inner()))
                .map(|(key, slot)| (key.clone(), Arc::clone(slot)))
        };
        let Some((key, slot)) = victim else { return false };
        let Ok(mut host) = slot.host.try_lock() else { return false };
        if Arc::strong_count(&slot) != 2 || !host.release_cold_variant() { return false; }
        drop(host);
        let after = self.reclaim_allocator(transport::private_bytes());
        super::emit_stderr(format_args!(
            "dmbd admission: released parked variant project={} private-after={after:?}",
            key.manifest.display()
        ));
        true
    }

    /// Once admission would otherwise evict a whole checkout, release its
    /// downstream compiler state first. Never run tier 2 by itself here. It
    /// drops prepared files without returning significant private memory.
    fn trim_idle_compiler(&self, keep: &SessionKey) -> bool {
        let victim = {
            let slots = self.slots.lock().unwrap_or_else(|e| e.into_inner());
            slots.iter().filter(|(key, slot)| *key != keep
                && Arc::strong_count(slot) == 1
                && slot.idle_tier.load(Ordering::Acquire) < 3
                && slot.host.try_lock().is_ok_and(|h| {
                    #[cfg(feature = "rd-native-compiler")]
                    if h.native_revision.as_ref().is_some_and(|n| n.image.current().is_some()) {
                        return true;
                    }
                    h.semantic_state().is_some()
                }))
                .min_by_key(|(_, slot)| *slot.last.lock().unwrap_or_else(|e| e.into_inner()))
                .map(|(key, slot)| (key.clone(), Arc::clone(slot)))
        };
        let Some((key, slot)) = victim else { return false };
        let Ok(mut host) = slot.host.try_lock() else { return false };
        if Arc::strong_count(&slot) != 2 || slot.idle_tier.load(Ordering::Acquire) >= 3 {
            return false;
        }
        let before = transport::private_bytes();
        host.release_idle_compiler_artifacts();
        #[cfg(feature = "rd-native-compiler")]
        if let Some(native) = host.native_revision.as_mut() {
            native.image.release_bound_image();
        }
        slot.idle_tier.store(3, Ordering::Release);
        drop(host);
        // A second admission decision follows immediately. Return the pages
        // from the released image before that decision can evict its sources.
        let after = self.reclaim_allocator(transport::private_bytes());
        super::emit_stderr(format_args!(
            "dmbd admission: preserved frontend project={} private-before={before:?} private-after={after:?}",
            key.manifest.display()
        ));
        true
    }

    fn shed_one_idle(&self, keep: &SessionKey, available: u64, need: u64, reserve: u64) -> bool {
        if !soft_memory::adaptive_pressure(transport::private_bytes().unwrap_or(0))
            .is_some_and(|pressure| pressure.emergency) && (self.trim_idle_variant(Some(keep)) || self.trim_idle_compiler(keep)) {
            return true;
        }
        let victim = {
            let mut slots = self.slots.lock().unwrap_or_else(|e| e.into_inner());
            let key = slots
                .iter()
                .filter(|(other, slot)| *other != keep && Arc::strong_count(slot) == 1 && slot.host.try_lock().is_ok())
                .min_by_key(|(_, slot)| *slot.last.lock().unwrap_or_else(|e| e.into_inner()))
                .map(|(other, _)| other.clone());
            key.and_then(|key| slots.remove(&key).map(|slot| (key, slot)))
        };
        let Some((key, slot)) = victim else { return false };
        note_eviction(&key, "memory-pressure");
        let before = transport::private_bytes();
        store_and_drop(&key, slot);
        let after = self.reclaim_allocator(transport::private_bytes());
        super::emit_stderr(format_args!(
            "dmbd memory admission: released idle session {} for {} (available {:.1} GB, build needs {:.1} GB above a {:.1} GB reserve) private-before={before:?} private-after={after:?}",
            key.manifest.display(),
            keep.manifest.display(),
            available as f64 / 1e9,
            need as f64 / 1e9,
            reserve as f64 / 1e9
        ));
        true
    }
    /// The daemon-wide retained-memory budget (`soft_memory::effective_retained_budget`, default 16 GB, lowered to keep the
    /// machine's free-memory reserve): while the process holds more private
    /// memory than that and another idle session exists, release the least recently used idle session whole. The most recently used
    /// session and any session that is building are never released for the budget, so a lone session larger than the budget stays
    /// resident. `reserve` is memory a build about to be admitted will add. True when anything was released.
    fn enforce_retained_budget(&self, keep: Option<&SessionKey>, reserve: u64) -> bool {
        let mut released = false;
        loop {
            let Some(private) = transport::private_bytes() else { return released };
            let budget = soft_memory::effective_retained_budget(private);
            if private.saturating_add(reserve) <= budget {
                return released;
            }
            let pressure = soft_memory::adaptive_pressure(private);
            let excess = private.saturating_add(reserve).saturating_sub(budget);
            if pressure.is_some_and(|p| !p.soft) && excess <= HOT_GROWTH_DEFAULT {
                let running = lock_in_flight().len();
                let oldest = self.slots.lock().unwrap_or_else(|e| e.into_inner()).iter()
                    .filter(|(key, slot)| Some(*key) != keep && Arc::strong_count(slot) == 1)
                    .map(|(_, slot)| slot.last.lock().unwrap_or_else(|e| e.into_inner()).elapsed())
                    .max().unwrap_or(Duration::ZERO);
                if defer_idle_trim(pressure, excess, running, oldest) {
                    return released;
                }
            }
            if !pressure.is_some_and(|pressure| pressure.emergency)
                && (self.trim_idle_variant(keep) || keep.is_some_and(|key| self.trim_idle_compiler(key))) {
                released = true;
                continue;
            }
            let victim = {
                let mut slots = self.slots.lock().unwrap_or_else(|e| e.into_inner());
                let sessions: Vec<(SessionKey, Instant, bool)> = slots
                    .iter()
                    .map(|(key, slot)| {
                        let idle = Arc::strong_count(slot) == 1 && slot.host.try_lock().is_ok();
                        // The session being admitted counts as the newest even before its use is recorded.
                        let last = if keep == Some(key) { Instant::now() } else { *slot.last.lock().unwrap_or_else(|e| e.into_inner()) };
                        (key.clone(), last, idle)
                    })
                    .collect();
                soft_memory::budget_victim(&sessions).and_then(|key| slots.remove(&key).map(|slot| (key, slot)))
            };
            let Some((key, slot)) = victim else { return released };
            note_eviction(&key, "memory-budget");
            store_and_drop(&key, slot);
            let after = self.reclaim_allocator(transport::private_bytes());
            released = true;
            super::emit_stderr(format_args!(
                "dmbd memory budget: released least recently used idle session {} (budget {:.1} GB, private-before={private} private-after={after:?}, reserved for admission {:.1} GB)",
                key.manifest.display(),
                budget as f64 / 1e9,
                reserve as f64 / 1e9
            ));
            if after.is_none_or(|bytes| bytes >= private) {
                // The release returned nothing (allocator slack): do not walk every remaining session on one sample.
                return released;
            }
        }
    }
    /// Return freed pages to the OS before any pressure decision. Freed-but-
    /// committed allocator pages (transient composition/encode peaks, exited
    /// worker heaps) count as private bytes yet hold no retained data, and an
    /// idle process never runs the allocator's delayed purge by itself.
    fn reclaim_allocator(&self, before: Option<u64>) -> Option<u64> {
        let started = Instant::now();
        let commit_before = dm_profile::allocator_commit_bytes();
        dm_profile::reclaim_unused_allocator_pages();
        let mut after = transport::private_bytes();
        let mut joined_workers = false;
        if after.is_some_and(|bytes| self.over_hard_ceiling(bytes)) {
            // Only above the hard ceiling: idle pool workers own thread heaps
            // that later builds reuse, so joining them abandons those pages.
            self.executors.trim(Instant::now(), true);
            dm_profile::reclaim_unused_allocator_pages();
            after = transport::private_bytes();
            joined_workers = true;
        }
        // A reclaim that freed nothing is the common case after every build and under pressure; logging each one
        // grew lifecycle.log to megabytes of identical lines. Log only reclaims that returned memory or joined workers.
        let freed = match (before, after) {
            (Some(before), Some(after)) => before.saturating_sub(after),
            _ => 0,
        };
        if joined_workers || freed >= RECLAIM_LOG_MIN_BYTES {
            super::emit_stderr(format_args!(
                "dmbd allocator reclaim private-before={before:?} private-after={after:?} freed={freed} mimalloc-commit-before={commit_before:?} mimalloc-commit-after={:?} joined-idle-workers={joined_workers} rust-requested-live={} seconds={:.6}",
                dm_profile::allocator_commit_bytes(),
                housekeeping::allocations::requested_live(),
                started.elapsed().as_secs_f64()
            ));
        }
        if std::env::var_os("DMB_DAEMON_ALLOCATOR_STATS").is_some() {
            dm_profile::print_allocator_stats();
        }
        if std::env::var_os("DMB_MEM_MARKS").is_some_and(|value| value != "0") {
            super::emit_stderr(format_args!("{}", self.store.report()));
        }
        housekeeping::allocations::dump_sites(&format!("after_request private={after:?}"));
        after
    }
    fn reset_host(&self, host: &mut crate::runner_host::BuildHost) {
        *host = crate::runner_host::BuildHost::with_daemon_owners(
            Arc::clone(&self.engines),
            Arc::clone(&self.executors),
            Arc::clone(&self.procedures),
            Arc::clone(&self.store),
        );
        // The replacement holds one handle; with no other session the released session's records have no user left.
        self.store.records.clear_if_held_by_at_most(1);
    }
    /// What the daemon holds for `key` right now: a usable retained session (hot) or the reason there is none.
    fn probe(&self, key: &SessionKey) -> crate::compile_stats::SessionState {
        let slots = self.slots.lock().unwrap_or_else(|e| e.into_inner());
        let sessions = slots.len();
        let miss = match slots.get(key) {
            Some(slot) => {
                let tier = slot.idle_tier.load(Ordering::Acquire);
                // A host busy with another request will have built by the time this one runs: count it as retained.
                let retained = match slot.host.try_lock() {
                    Ok(host) => host.retains_patch_base(),
                    Err(std::sync::TryLockError::Poisoned(_)) => false,
                    Err(std::sync::TryLockError::WouldBlock) => true,
                };
                if tier >= 3 {
                    Some(format!("degraded-tier-{tier}"))
                } else if !retained {
                    Some(take_eviction(key).map_or_else(|| "no-patch-base".to_string(), |why| format!("evicted:{why}")))
                } else {
                    None
                }
            }
            None => Some(match take_eviction(key) {
                Some(why) => format!("evicted:{why}"),
                None if slots.keys().any(|other| other.manifest == key.manifest) => "variant-mismatch".to_string(),
                None => "no-session".to_string(),
            }),
        };
        crate::compile_stats::SessionState { hot: miss.is_none(), miss, sessions }
    }
    fn slot(
        &self,
        path: PathBuf,
        config: Option<&crate::request::BuildRequest>,
    ) -> Arc<Slot> {
        self.slot_keyed(SessionKey::of(path, config))
    }
    fn slot_keyed(&self, key: SessionKey) -> Arc<Slot> {
        let mut slots = self.slots.lock().unwrap_or_else(|e| e.into_inner());
        let slot = slots
            .entry(key)
            .or_insert_with(|| {
                Arc::new(Slot {
                    request_serial: Mutex::new(()),
                    host: Mutex::new(crate::runner_host::BuildHost::with_daemon_owners(
                        Arc::clone(&self.engines),
                        Arc::clone(&self.executors),
                        Arc::clone(&self.procedures),
                        Arc::clone(&self.store),
                    )),
                    newest: Mutex::new(BTreeMap::new()),
                    last: Mutex::new(Instant::now()),
                    idle_tier: AtomicUsize::new(0),
                })
            })
            .clone();
        // A queued request pins the slot but has rebuilt nothing. Preserve
        // the tier for admission and cancellation. Only an admitted owner
        // holding the host lock can reset it.
        slot
    }
    #[cfg(test)]
    fn acquire(self: &Arc<Self>, workers: usize) -> io::Result<Permit> {
        self.acquire_until(
            workers,
            &admission_deadline::AdmissionDeadline::new(Instant::now()),
        )
    }
    #[cfg(test)]
    fn acquire_until(
        self: &Arc<Self>,
        workers: usize,
        deadline: &admission_deadline::AdmissionDeadline,
    ) -> io::Result<Permit> {
        self.acquire_until_observing(workers, deadline, transport::private_bytes)
    }
    fn acquire_until_observing(
        self: &Arc<Self>,
        workers: usize,
        deadline: &admission_deadline::AdmissionDeadline,
        private_bytes: impl Fn() -> Option<u64>,
    ) -> io::Result<Permit> {
        self.acquire_with_admission_until_observing(workers, deadline, false, private_bytes)
    }
    fn acquire_with_admission_until_observing(
        self: &Arc<Self>,
        workers: usize,
        deadline: &admission_deadline::AdmissionDeadline,
        accepted_before_retirement: bool,
        private_bytes: impl Fn() -> Option<u64>,
    ) -> io::Result<Permit> {
        let workers = workers.max(1);
        if workers > self.max_workers {
            return Err(io::Error::new(io::ErrorKind::InvalidInput, format!(
                "request needs {workers} workers but daemon DMB_DAEMON_MAX_WORKERS limit is {}; use --no-daemon for a larger pool", self.max_workers)));
        }
        let mut active = self.running.lock().unwrap_or_else(|e| e.into_inner());
        let ticket = self.waiters.lock().unwrap_or_else(|e| e.into_inner())
            .enqueue(workers, Instant::now());
        let _waiting = Waiting(self, ticket);
        let my_turn = || {
            let busy = *self.workers.lock().unwrap_or_else(|e| e.into_inner());
            self.waiters.lock().unwrap_or_else(|e| e.into_inner())
                .chosen(self.max_workers.saturating_sub(busy), Instant::now()) == Some(ticket)
        };
        let initial_private = private_bytes();
        if initial_private.is_none() {
            super::emit_stderr(format_args!(
                "dmbd memory admission probe unavailable; count-only admission"
            ));
        }
        // Soft throttle, not a hard private-memory ceiling: one admitted build
        // can grow past the limit. Preserve a single-build progress lane.
        while (*active >= 3
            || !my_turn()
            || *active > 0
                && private_bytes().is_some_and(|bytes| self.under_memory_pressure(bytes)))
            && (accepted_before_retirement || !self.retiring.load(Ordering::Acquire))
        {
            control::checkpoint()?;
            let remaining = deadline.remaining(Instant::now())?;
            active = self
                .capacity
                .wait_timeout(active, Duration::from_millis(100).min(remaining))
                .unwrap_or_else(|e| e.into_inner())
                .0;
        }
        control::checkpoint()?;
        deadline.remaining(Instant::now())?;
        if self.retiring.load(Ordering::Acquire) && !accepted_before_retirement {
            return Err(io::Error::other("daemon retiring"));
        }
        *active += 1;
        *self.workers.lock().unwrap_or_else(|e| e.into_inner()) += workers;
        Ok(Permit(Arc::clone(self), workers))
    }
    fn trim(&self) {
        let running = *self.running.lock().unwrap_or_else(|e| e.into_inner());
        let mut bytes = transport::private_bytes();
        let finished = BUILDS_FINISHED.load(Ordering::Acquire);
        let stale = finished != BUILDS_RECLAIMED.load(Ordering::Acquire);
        // Reclaim off the request path, only between builds; resample after.
        // Pressure alone re-collects at most every 30 s: retained memory that a
        // collect cannot return would otherwise be re-collected every second.
        let pressured_due = bytes.is_some_and(|bytes| self.under_memory_pressure(bytes))
            && PRESSURE_RECLAIMED
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .is_none_or(|at| at.elapsed() >= Duration::from_secs(30));
        if running == 0 && (stale || pressured_due) {
            *PRESSURE_RECLAIMED.lock().unwrap_or_else(|e| e.into_inner()) = Some(Instant::now());
            BUILDS_RECLAIMED.store(finished, Ordering::Release);
            bytes = self.reclaim_allocator(bytes);
        }
        // A retiring daemon holds session memory for nobody: free every idle session now, then return the pages.
        if self.retiring.load(Ordering::Acquire) && self.release_for_retire() {
            bytes = self.reclaim_allocator(transport::private_bytes());
        }
        // Diagnostic (feature `allocation-sites` only): 20 s after a build, release the idle session and dump what the
        // daemon still holds with no session, to attribute that residual.
        #[cfg(feature = "allocation-sites")]
        if running == 0
            && std::env::var_os("DMB_ALLOC_SITES_RELEASE").is_some()
            && BUILDS_FINISHED.load(Ordering::Acquire) > 0
            && !DIAG_RELEASED.swap(true, Ordering::AcqRel)
        {
            std::thread::sleep(Duration::from_secs(20));
            let upto = std::env::var("DMB_ALLOC_SITES_RELEASE").ok().and_then(|text| text.parse::<usize>().ok());
            if match upto {
                Some(tier) if (2..housekeeping::SESSION_RELEASE).contains(&tier) => self.diag_release_tiers(tier),
                Some(0) => false,
                _ => self.release_for_retire(),
            } {
                bytes = self.reclaim_allocator(transport::private_bytes());
            }
        }
        if self.enforce_retained_budget(None, 0) {
            bytes = transport::private_bytes();
        }
        let hard = bytes.is_some_and(|bytes| self.over_hard_ceiling(bytes));
        // A running build's transient peak is not retained state: only the
        // hard ceiling may act during one.
        let soft = hard
            || running == 0 && bytes.is_some_and(|bytes| self.under_memory_pressure(bytes));
        self.housekeep(Instant::now(), soft, hard);
        // Host releases above have finished; no slot/host lock is held here.
        self.engines.prune_idle();
        self.executors.trim(Instant::now(), hard);
    }
}
const RECLAIM_LOG_MIN_BYTES: u64 = 64 << 20;
static PRESSURE_RECLAIMED: Mutex<Option<Instant>> = Mutex::new(None);
#[cfg(feature = "allocation-sites")]
static DIAG_RELEASED: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
static BUILDS_FINISHED: AtomicU64 = AtomicU64::new(0);
static BUILDS_RECLAIMED: AtomicU64 = AtomicU64::new(0);
// The checkout lock has serialized competing requests for one root before
// they reach this queue. Short requests may fill gaps, but after one second
// the oldest request reserves the next available capacity even if it is large.
#[derive(Default)]
struct WorkerQueue {
    next: u64,
    pending: std::collections::VecDeque<(u64, usize, Instant)>,
}
impl WorkerQueue {
    fn enqueue(&mut self, workers: usize, now: Instant) -> u64 {
        self.next += 1;
        self.pending.push_back((self.next, workers, now));
        self.next
    }
    fn chosen(&self, free: usize, now: Instant) -> Option<u64> {
        let &(first, needed, since) = self.pending.front()?;
        if now.saturating_duration_since(since) >= Duration::from_secs(1) {
            return (needed <= free).then_some(first);
        }
        self.pending.iter().filter(|(_, n, _)| *n <= free)
            .min_by_key(|(id, n, _)| (*n > 2, *id)).map(|entry| entry.0)
    }
}
struct Waiting<'a>(&'a Shared, u64);
impl Drop for Waiting<'_> {
    fn drop(&mut self) {
        self.0.waiters.lock().unwrap_or_else(|e| e.into_inner())
            .pending.retain(|(id, _, _)| *id != self.1);
        self.0.capacity.notify_all();
    }
}

#[test]
fn capacity_fills_gaps_then_protects_an_aging_checkout() {
    let mut q = WorkerQueue::default();
    let now = Instant::now();
    let first = q.enqueue(8, now);
    let short = q.enqueue(2, now);
    q.enqueue(1, now);
    assert_eq!(q.chosen(8, now), Some(short));
    assert_eq!(q.chosen(2, now), Some(short));
    let later = now + Duration::from_secs(1);
    assert_eq!(q.chosen(7, later), None);
    assert_eq!(q.chosen(8, later), Some(first));
}

struct Permit(Arc<Shared>, usize);
impl Drop for Permit {
    fn drop(&mut self) {
        let mut running = self.0.running.lock().unwrap_or_else(|e| e.into_inner());
        *running -= 1;
        BUILDS_FINISHED.fetch_add(1, Ordering::AcqRel);
        super::resident::touch();
        *self.0.workers.lock().unwrap_or_else(|e| e.into_inner()) -= self.1;
        drop(running);
        self.0.capacity.notify_all();
    }
}
/// Stores the patch base of every idle session when the daemon's serve loop ends.
struct SpillOnExit(Arc<Shared>);
impl Drop for SpillOnExit {
    fn drop(&mut self) {
        // Retire, idle exit and supersession all end here: no cache batch is left unpublished.
        crate::cache_flush::wait_all();
        let slots: Vec<(SessionKey, Arc<Slot>)> = self
            .0
            .slots
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .iter()
            .map(|(key, slot)| (key.clone(), Arc::clone(slot)))
            .collect();
        for (key, slot) in slots {
            // A host that is building has nothing to store yet, and the exit conditions admit no running build.
            let Ok(host) = slot.host.try_lock() else { continue };
            let started = Instant::now();
            host.spill_patch_bases();
            super::emit_stderr(format_args!(
                "dmbd exit: stored the patch bases of project={} in {:.2}s",
                key.manifest.display(),
                started.elapsed().as_secs_f64()
            ));
        }
    }
}
/// Synchronize the last completion with the exit check. The connection
/// count must not reach zero while the listener sees the old idle time.
struct CompletionClock(Arc<Mutex<Instant>>);
impl Drop for CompletionClock {
    fn drop(&mut self) {
        *self.0.lock().unwrap_or_else(|e| e.into_inner()) = Instant::now();
    }
}
struct Connection(Arc<Shared>);
impl Drop for Connection {
    fn drop(&mut self) {
        self.0.connections.fetch_sub(1, Ordering::AcqRel);
    }
}
pub(super) fn serve() -> io::Result<()> {
    // Registers this daemon. Registration never retires another daemon: each compiler version has its own.
    let mut registration = super::resident::register();
    let max_workers = admission_limits::max_workers()?;
    let soft_private_bytes = soft_memory::startup()?;
    match soft_memory::enable_adaptive()? {
        Some(reserve) => super::emit_stderr(format_args!(
            "dmbd adaptive memory budget: reserve={reserve} soft-margin={} ceiling={} (explicit limits and DMB_DAEMON_ADAPTIVE=0 turn it off)",
            soft_memory::SOFT_MARGIN,
            soft_memory::ADAPTIVE_CEILING
        )),
        None => super::emit_stderr(format_args!("dmbd fixed memory budget (adaptive budget off or unavailable)")),
    }
    super::emit_stderr(format_args!(
        "dmbd start pid={} max-builds=3 max-workers={} soft-private-limit={soft_private_bytes} hard-private-limit={}",
        std::process::id(),
        max_workers,
        soft_memory::hard(soft_private_bytes)?
    ));
    crate::fs_watch::enable();
    if let Err(error) = super::cache_gc::spawn() {
        eprintln!("dmbd cache budget: could not start: {error}");
    }
    let compiler = super::compiler_identity()?;
    let mut listeners = super::generation_listeners::Listeners::new(compiler)?;
    let store: Arc<crate::shared_store::SharedStore> = Arc::new(Default::default());
    // Every artifact owner created from here on shares its core with the other sessions (`shared_store.rs`).
    crate::shared_store::activate(&store);
    let shared = Arc::new(Shared {
        engines: Arc::new(Default::default()),
        executors: Arc::new(Default::default()),
        procedures: Arc::new(Default::default()),
        store,
        compiler,
        retiring: AtomicBool::new(false),
        slots: Mutex::new(BTreeMap::new()),
        running: Mutex::new(0),
        workers: Mutex::new(0),
        max_workers,
        soft_private_bytes,
        capacity: Condvar::new(),
        waiters: Mutex::default(),
        connections: AtomicUsize::new(0),
        accepted: AtomicUsize::new(0),
    });
    // Whatever way the daemon leaves (retired while idle, superseded, idle limit), the session it takes away is stored first: the
    // daemon that replaces it patches from the stored patch base instead of compiling the whole program.
    let _spill_on_exit = SpillOnExit(Arc::clone(&shared));
    let _ = HOSTED.set(Arc::clone(&shared));
    let activity = Arc::new(Mutex::new(Instant::now()));
    // Housekeeping (allocator reclaim, tier releases that can take tens of
    // seconds) runs on its own thread so it can never stall request acceptance.
    {
        let owner = Arc::clone(&shared);
        std::thread::Builder::new()
            .name("dmbd-housekeeping".into())
            .stack_size(dm_exec::COMPILER_STACK_BYTES)
            .spawn(move || {
                let mut housekeeping = housekeeping::Deadline::new(Instant::now());
                loop {
                    if housekeeping.due(Instant::now()) {
                        owner.trim();
                    }
                    std::thread::sleep(Duration::from_millis(50));
                }
            })?;
    }
    let mut beat = Instant::now();
    let mut peers_checked = Instant::now();
    let mut retiring_since: Option<Instant> = None;
    let mut beat_retiring = false;
    let mut superseded_exit = false;
    let mut check_superseded = Instant::now();
    loop {
        let retiring = shared.retiring.load(Ordering::Acquire);
        let incoming = listeners.poll(retiring, Instant::now())?;
        if retiring && retiring_since.is_none() {
            retiring_since = Some(Instant::now());
        }
        // One latest compiler: when `current` moves past this version the daemon drains and exits (checked every second).
        if !superseded_exit && check_superseded.elapsed() >= Duration::from_secs(1) {
            check_superseded = Instant::now();
            if super::resident::superseded(super::resident::provenance_of_self()) {
                superseded_exit = true;
                super::emit_stderr(format_args!(
                    "dmbd retiring: a newer compiler version is current; finishing in-flight builds, refusing new ones, then exiting"
                ));
                shared.retire();
            }
        }
        if superseded_exit
            && incoming.is_none()
            && *shared.running.lock().unwrap_or_else(|e| e.into_inner()) == 0
            && shared.connections.load(Ordering::Acquire) == 0
        {
            super::emit_stderr(format_args!("dmbd exiting pid={}: superseded and idle", std::process::id()));
            return Ok(());
        }
        if beat.elapsed() >= Duration::from_secs(5) || retiring != beat_retiring {
            beat_retiring = retiring;
            beat = Instant::now();
            let busy = *shared.running.lock().unwrap_or_else(|e| e.into_inner()) > 0
                || shared.connections.load(Ordering::Acquire) > 0;
            // A current daemon also reaps idle superseded daemons of older builds that lack the immediate self-exit above.
            if !retiring && peers_checked.elapsed() >= Duration::from_secs(30) {
                peers_checked = Instant::now();
                let _ = super::resident::retire_superseded_peers();
            }
            if let Some(registration) = registration.as_mut() {
                if registration.beat(busy, retiring) && !retiring {
                    super::emit_stderr(format_args!(
                        "dmbd retiring: a newer daemon asked for it (machine-wide resident cap); draining running builds"
                    ));
                    shared.retire();
                }
            }
        }
        if shared.root_gone_exit_ready(incoming.is_some()) {
            super::emit_stderr(format_args!(
                "dmbd exiting: every retained project root no longer exists pid={}",
                std::process::id()
            ));
            return Ok(());
        }
        if let Some(why) = retiring_since.and_then(|since| shared.retire_exit_due(incoming.is_some(), since.elapsed())) {
            super::emit_stderr(format_args!(
                "dmbd exiting pid={}: {why} (open connections: {})",
                std::process::id(),
                shared.connections.load(Ordering::Acquire)
            ));
            return Ok(());
        }
        let clock = activity.lock().unwrap_or_else(|e| e.into_inner());
        if shared.exit_ready(incoming.is_some(), clock.elapsed()) {
            super::emit_stderr(format_args!(
                "dmbd exiting pid={} retiring={} idle-seconds={}",
                std::process::id(),
                shared.retiring.load(Ordering::Acquire),
                clock.elapsed().as_secs()
            ));
            return Ok(());
        }
        drop(clock);
        match incoming {
            Some(incoming) => {
                let stream = incoming.stream;
                let discovery = incoming.discovery;
                *activity.lock().unwrap_or_else(|e| e.into_inner()) = Instant::now();
                super::resident::touch();
                if shared.connections.fetch_add(1, Ordering::AcqRel) >= 16 {
                    shared.connections.fetch_sub(1, Ordering::AcqRel);
                    let mut stream = stream;
                    let _ = protocol::send(
                        &mut stream,
                        &Reply::Rejected(crate::request_failure::RequestFailure::infrastructure(
                            "daemon connection queue is full",
                        )),
                    );
                    continue;
                }
                let shared = Arc::clone(&shared);
                let last_activity = Arc::clone(&activity);
                request_threads::run(move || {
                    let _connection = Connection(Arc::clone(&shared));
                    // Reverse drop order also covers failed requests and unwinding.
                    let _completion = CompletionClock(last_activity);
                    if let Err(error) = handle(stream, &shared, discovery) {
                        super::emit_stderr(format_args!("daemon request: {error}"));
                    }
                })?;
            }
            None => std::thread::sleep(Duration::from_millis(5)),
        }
    }
}
/// Analyze may launch another analyze command. Never wait for a permit
/// held by a caller on that chain. Reject before acknowledging the request.
pub(super) fn admit_analysis(need: u64) -> io::Result<Option<MemoryClaim>> {
    let gate = AdmissionGate::open(super::resident::state_dir().join("reservations"))?;
    let Some(available) = available_memory() else { return Ok(None) };
    let private = transport::private_bytes().unwrap_or(0);
    let mut inflight = lock_in_flight();
    let promised = inflight.outstanding(private).saturating_add(gate.reserved);
    let free = available.saturating_sub(promised);
    if free < need {
        return Err(io::Error::other(format!(
            "{:.1} GiB available after {:.1} GiB reserved; analysis needs {:.1} GiB",
            free as f64 / 1073741824., promised as f64 / 1073741824., need as f64 / 1073741824.
        )));
    }
    let mut claim = MemoryClaim(inflight.insert(need, private), None);
    drop(inflight);
    claim.1 = Some(gate.reserve(claim.0, need)?);
    Ok(Some(claim))
}
/// RAM free on the machine now (`super::analysis` admission), when the platform reports it.
pub(super) fn available_memory() -> Option<u64> {
    soft_memory::available()
}
fn handle(mut stream: transport::Stream, shared: &Arc<Shared>, discovery: bool) -> io::Result<()> {
    transport::set_timeout(&mut stream, Duration::from_secs(20))?;
    let Request::Hello { version, compiler } = protocol::receive(&mut stream)? else {
        return Err(io::Error::other("daemon handshake required"));
    };
    protocol::send(
        &mut stream,
        &Reply::Hello {
            version: protocol::VERSION,
            compiler: shared.compiler,
            retiring: shared.retiring.load(Ordering::Acquire),
        },
    )?;
    match protocol::receive(&mut stream)? {
        Request::Retire => {
            super::emit_stderr(format_args!("dmbd retiring: draining running builds"));
            shared.retire();
            protocol::send(&mut stream, &Reply::Retiring)
        }
        Request::Analyze(request) => {
            super::crash_trace::note_request(&format!("analyze {}", request.argv.get(1).map(String::as_str).unwrap_or("")));
            if discovery
                || version != protocol::VERSION
                || compiler != shared.compiler
                || shared.retiring.load(Ordering::Acquire)
            {
                return protocol::send(
                    &mut stream,
                    &Reply::Rejected(crate::request_failure::RequestFailure::infrastructure(
                        "analysis requires this compiler generation's endpoint, not retiring",
                    )),
                );
            }
            let _accepted = match shared.accept_request() {
                Ok(accepted) => accepted,
                Err(error) => {
                    return protocol::send(
                        &mut stream,
                        &Reply::Rejected(crate::request_failure::RequestFailure::from_error(&error)),
                    );
                }
            };
            transport::set_timeout(&mut stream, transport::BUILD_DEADLINE)?;
            super::analysis::serve(&mut stream, request)
        }
        Request::Build(request) => {
            dm_profile::request_marks_begin();
            // Steps before the request's output binding exists, emitted to the client once it does (`daemon.accepted_sent`).
            let received = Instant::now();
            let mut early: Vec<(&'static str, f64)> = Vec::new();
            crate::cache_maintenance::begin_request();
            // A death during this build is quoted from here by the next daemon start of this namespace.
            super::crash_trace::note_request(&format!("build project={}", request.project.display()));
            early.push(("daemon.request_noted", received.elapsed().as_secs_f64()));
            if discovery {
                return protocol::send(
                    &mut stream,
                    &Reply::Rejected(crate::request_failure::RequestFailure::invalid_request(
                        "builds require the compiler-generation endpoint",
                    )),
                );
            }
            if version != protocol::VERSION
                || compiler != shared.compiler
                || shared.retiring.load(Ordering::Acquire)
            {
                return protocol::send(
                    &mut stream,
                    &Reply::Rejected(crate::request_failure::RequestFailure::infrastructure(
                        "daemon version differs or is retiring",
                    )),
                );
            }
            if let Err(error) = super::build_admission::validate(&request) {
                return protocol::send(&mut stream, &Reply::Rejected(error));
            }
            if request.trace_path.is_some() {
                return protocol::send(
                    &mut stream,
                    &Reply::Rejected(crate::request_failure::RequestFailure::infrastructure(
                        "profiled requests require local process certification",
                    )),
                );
            }
            transport::set_timeout(&mut stream, transport::BUILD_DEADLINE)?;
            let path = std::fs::canonicalize(&request.project)?;
            early.push(("daemon.project_canonical", received.elapsed().as_secs_f64()));
            let accepted = match shared.accept_request() {
                Ok(accepted) => accepted,
                Err(error) => {
                    return protocol::send(
                        &mut stream,
                        &Reply::Rejected(crate::request_failure::RequestFailure::from_error(&error)),
                    );
                }
            };
            early.push(("daemon.request_accepted", received.elapsed().as_secs_f64()));
            let key = RequestKey::of(&request, &path);
            let session_key = SessionKey::of(path.clone(), Some(&request));
            let session_state = shared.probe(&session_key);
            early.push(("daemon.session_probed", received.elapsed().as_secs_f64()));
            // Recording must actually read every input. A retained parse can
            // bypass the recording provider and leave a hole in the journal.
            let isolated = request.record_inputs.is_some() || request.replay_inputs.is_some();
            let stats_context = (
                request.command == crate::request::BuildCommand::Compile,
                path.clone(),
                path.file_name().map_or_else(String::new, |name| name.to_string_lossy().into_owned()),
                request.workers,
            );
            let slot = shared.slot(path, Some(&request));
            let token = control::Cancellation::default();
            let _latest = LatestRequest::register(&slot, key, token.clone());
            early.push(("daemon.slot_registered", received.elapsed().as_secs_f64()));
            protocol::send(&mut stream, &Reply::Accepted)?;
            early.push(("daemon.accepted_sent", received.elapsed().as_secs_f64()));
            let stream = Arc::new(Mutex::new(stream));
            let _output = super::output_binding(Arc::clone(&stream), token.clone());
            // A client that dies mid-request (queued or building) cancels it instead of holding the slot until the deadline.
            let client_watch = super::watch_client(Arc::clone(&stream), token.clone(), format!("build {}", session_key.manifest.display()));
            if dm_profile::detail_enabled() {
                for (label, seconds) in early {
                    super::emit_stderr(format_args!("detail rmark {label}: {seconds:.3}s"));
                }
            }
            let _binding = control::bind(token);
            let admission = admission_deadline::AdmissionDeadline::new(Instant::now());
            let _serial = match slot.lock_request_until(&admission) {
                Ok(serial) => serial,
                Err(error) => {
                    return protocol::send(
                        &mut *stream.lock().unwrap_or_else(|e| e.into_inner()),
                        &Reply::Rejected(crate::request_failure::RequestFailure::from_error(
                            &error,
                        )),
                    )
                }
            };
            dm_profile::request_mark("daemon.request_serial");
            // The previous request may have finished or been evicted during the wait.
            // The source host may be evicted before this build gets its memory.
            // Hold one matching sibling's graph lease and immutable engine through this request.
            // No host lock, checkout data, worker pool or session slot is retained.
            let mut effective = request.defines.clone();
            let native_reuse = request.native_bundle && !request.no_cache && !isolated
                && crate::pinned_target::admit_defines(&mut effective).is_ok();
            // An idle release may already own the mutex. Contention is
            // not evidence of a cold frontend. Finish the probe before
            // reserving memory or workers, never holding the host across
            // the global admission lock.
            let (native_retained, variant_switch) = if native_reuse {
                let host = match slot.lock_host_until(&admission, &|host| shared.reset_host(host)) {
                    Ok(host) => host,
                    Err(error) => return protocol::send(
                        &mut *stream.lock().unwrap_or_else(|e| e.into_inner()),
                        &Reply::Rejected(crate::request_failure::RequestFailure::from_error(&error)),
                    ),
                };
                #[cfg(feature = "rd-native-compiler")]
                let state = {
                    let mut revisions = host.native_revision.iter().chain(&host.native_parked)
                        .filter(|old| old.project == stats_context.1).peekable();
                    let retained = revisions.peek().is_some();
                    let ready = revisions.any(|old| old.defines == effective);
                    (retained, retained && !ready)
                };
                #[cfg(not(feature = "rd-native-compiler"))]
                let state = (host.semantic_state().is_some_and(|state| {
                    state.previous_frontend(&stats_context.1, &effective).is_some()
                }), false);
                state
            } else { (false, false) };
            dm_profile::request_mark("daemon.retention_probed");
            let mut handoff = None;
            let protect_graph = || {
                if !native_reuse || native_retained || handoff.is_some() || shared.memory_emergency() {
                    return;
                }
                let slots = shared.slots.lock().unwrap_or_else(|e| e.into_inner());
                handoff = slots.iter().filter_map(|(other, sibling)| {
                    if other == &session_key || other.engine != session_key.engine
                        || other.bootstrap != session_key.bootstrap { return None; }
                    let project = other.manifest.join(stats_context.1.file_name()?);
                    let host = sibling.host.try_lock().ok()?;
                    let state = host.semantic_state()?;
                    state.previous_frontend(&project, &effective)?;
                    Some((*sibling.last.lock().unwrap_or_else(|e| e.into_inner()), host.graph_handoff()?))
                }).max_by_key(|(when, _)| *when);
                drop(slots);
                if handoff.is_some() && request.progress_enabled {
                    super::emit_stderr(format_args!("dmbd memory admission: sibling declaration lease"));
                }
            };
            let session_state_hot = native_retained || (!isolated && request.emit_image.is_none()
                && shared.probe(&session_key).hot);
            if native_retained && request.progress_enabled {
                super::emit_stderr(format_args!("dmbd memory admission: retained native frontend"));
            }
            let mut prediction = GrowthKey::new(&session_key, &stats_context.1, session_state_hot, Some(&request));
            // The native driver retains source receipts by project across
            // define changes. Budget a relink, never a body edit. The growth
            // key separates these samples from cold builds and exact edits.
            prediction.frontend_only = native_retained
                && (variant_switch || slot.idle_tier.load(Ordering::Acquire) >= 3);
            if native_retained && request.progress_enabled {
                super::emit_stderr(format_args!("dmbd native prediction: variant_switch={variant_switch} frontend_only={} bytes={}",
                    prediction.frontend_only, expected_growth(&prediction)));
            }
            let _memory = match shared.await_memory(&prediction, &admission, protect_graph) {
                Ok(claim) => claim,
                Err(error) => {
                    return protocol::send(
                        &mut *stream.lock().unwrap_or_else(|e| e.into_inner()),
                        &Reply::Rejected(crate::request_failure::RequestFailure::from_error(&error)),
                    );
                }
            };
            dm_profile::request_mark("daemon.memory_admitted");
            let _permit = match shared.acquire_accepted_until(&accepted, request.workers, &admission) {
                Ok(permit) => permit,
                Err(error) => {
                    return protocol::send(
                        &mut *stream.lock().unwrap_or_else(|e| e.into_inner()),
                        &Reply::Rejected(crate::request_failure::RequestFailure::from_error(
                            &error,
                        )),
                    )
                }
            };
            dm_profile::request_mark("daemon.workers_admitted");
            let mut host = match slot.lock_host_until(&admission, &|host| shared.reset_host(host)) {
                Ok(host) => host,
                Err(error) => {
                    return protocol::send(
                        &mut *stream.lock().unwrap_or_else(|e| e.into_inner()),
                        &Reply::Rejected(crate::request_failure::RequestFailure::from_error(
                            &error,
                        )),
                    )
                }
            };
            slot.idle_tier.store(0, Ordering::Release);
            dm_profile::request_mark("daemon.admitted");
            crate::compile_stats::begin();
            let sample_epoch = lock_in_flight().exclusive_epoch(_memory.0);
            let private_before = transport::private_bytes();
            let build_started = Instant::now();
            let sampler = PeakSampler::start();
            let outcome = std::panic::catch_unwind(std::panic::AssertUnwindSafe(
                || -> Result<crate::request::BuildOutcome, Box<dyn std::error::Error>> {
                    control::checkpoint()?;
                    if isolated {
                        let mut clean = crate::runner_host::BuildHost::one_shot();
                        return crate::request_runner::run_build_with_host(request, &mut clean);
                    }
                    crate::request_runner::run_build_with_host(request, &mut host)
                },
            ));
            *slot.last.lock().unwrap_or_else(|e| e.into_inner()) = Instant::now();
            // Read before `compile_stats::finish` takes the notes: whether this build was a whole compile (its base is stored
            // after the reply).
            let taken = crate::compile_stats::taken_path();
            let private_after = transport::private_bytes();
            let peak = sampler.finish().max(private_before).max(private_after);
            // A macro switch can perform a full compile inside a warm host.
            // Never use it (or a cache hit) to train the cost of a body edit.
            if let (Some(epoch), Some(before), Some(peak)) = (sample_epoch, private_before, peak) {
                use crate::compile_stats::PathTaken;
                let representative = if native_retained {
                    // Native page publication reports Full even for a one-page edit.
                    matches!(taken, Some(PathTaken::Full))
                } else {
                    matches!((session_state_hot, taken),
                        (true, Some(PathTaken::Patch)) | (false, Some(PathTaken::Full)))
                };
                if representative && matches!(&outcome, Ok(Ok(_)))
                    && lock_in_flight().exclusive_epoch(_memory.0) == Some(epoch)
                {
                    note_growth(prediction, peak.saturating_sub(before));
                }
            }
            if stats_context.0 {
                let error = match &outcome {
                    Ok(Ok(_)) => None,
                    Ok(Err(error)) => Some(error.to_string()),
                    Err(_) => Some("internal compiler panic".to_string()),
                };
                let record = crate::compile_stats::finish(
                    &stats_context.1,
                    stats_context.2,
                    stats_context.3,
                    session_state,
                    build_started.elapsed().as_secs_f64(),
                    (private_before, private_after, peak),
                    error,
                    crate::compile_stats::Mode::Daemon,
                    Some(build_started.saturating_duration_since(received).as_secs_f64()),
                );
                crate::compile_stats::append(&super::resident::state_dir(), &record);
                // The daemon's own stderr is the lifecycle log; the client sees the same line in its build output.
                eprintln!("dmbd {}", record.line());
                crate::daemon_eprintln!("{}", record.line());
            }
            let reply = match outcome {
                Ok(Ok(outcome)) => Reply::Completed(outcome),
                Ok(Err(error)) => Reply::Rejected(
                    crate::request_failure::RequestFailure::from_error(error.as_ref()),
                ),
                Err(_) => {
                    shared.reset_host(&mut host);
                    Reply::Rejected(crate::request_failure::RequestFailure::internal(
                        "internal compiler panic; retained session cleared",
                    ))
                }
            };
            dm_profile::request_mark("daemon.build_returned");
            // The timer totals reach the client before its reply (nothing written after it does).
            dm_profile::detail_summary();
            // The client exits on its reply: stop watching it first, so its departure does not read as a disconnect.
            drop(client_watch);
            let result = super::reply_and_detach(&stream, &reply, _output);
            dm_profile::request_marks_end("daemon.replied");
            // The client has its reply. A build of new program text leaves its patch base on disk now, not only when the session
            // is dropped, so a later daemon (after a crash, a kill or a reboot) or a one-shot compile finds it. Only the
            // in-memory base is written (no project input is read), and a body-only build writes nothing.
            if result.is_ok() && matches!(reply, Reply::Completed(_)) {
                let started = Instant::now();
                host.spill_patch_base_after_whole_compile(taken);
                let seconds = started.elapsed().as_secs_f64();
                if seconds >= 0.05 {
                    super::emit_stderr(format_args!("dmbd stored the patch base after the reply in {seconds:.2}s"));
                }
            }
            result
        }
        _ => Err(io::Error::other(
            "build or retirement required after handshake",
        )),
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[path = "panic_reset_tests.rs"]
    mod panic_reset;
    #[path = "pressure_tests.rs"]
    mod pressure;
    #[path = "six_session_contract_tests.rs"]
    mod six_session_contract;
    #[test]
    fn small_closed_include_tree_has_a_bounded_growth_hint() {
        let dir = std::env::temp_dir().join(format!("dmbc-small-tree-{}", std::process::id()));
        std::fs::create_dir(&dir).unwrap();
        let project = dir.join("app.dme");
        let child = dir.join("child.dm");
        std::fs::write(&project, "#include \"child.dm\"\n").unwrap();
        assert!(!standalone_probe(&project));
        std::fs::write(&child, "#ifdef TEST\n#define N 7\n#endif\n/proc/p()\n    return N\n").unwrap();
        assert!(standalone_probe(&project));
        for unsupported in ["#include \"child.dm\"", "#include \"map.dmm\"", "var/a='a.dmi'", "#define MULT(x) x*x"] {
            std::fs::write(&child, unsupported).unwrap();
            assert!(!standalone_probe(&project));
        }
        std::fs::write(&child, vec![b' '; 65536]).unwrap();
        assert!(!standalone_probe(&project));
        std::fs::remove_dir_all(dir).unwrap();
    }
    fn shared() -> Arc<Shared> {
        Arc::new(Shared {
            engines: Arc::new(Default::default()),
            executors: Arc::new(Default::default()),
            procedures: Arc::new(Default::default()),
            store: Arc::new(Default::default()),
            compiler: 1,
            retiring: AtomicBool::new(false),
            slots: Mutex::new(BTreeMap::new()),
            running: Mutex::new(0),
            workers: Mutex::new(0),
            max_workers: 8,
            soft_private_bytes: soft_memory::DEFAULT,
            capacity: Condvar::new(),
            waiters: Mutex::default(),
            connections: AtomicUsize::new(0),
            accepted: AtomicUsize::new(0),
        })
    }
    #[test]
    fn discovery_cannot_admit_a_build_or_capture_its_missing_project() {
        let identity = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let endpoint = transport::Endpoint::generation(identity).unwrap();
        let listener = transport::listener(&endpoint).unwrap();
        let owner = shared();
        let server = std::thread::spawn(move || handle(listener.accept().unwrap(), &owner, true));
        let mut client = transport::connect(&endpoint).unwrap();
        transport::set_timeout(&mut client, Duration::from_secs(2)).unwrap();
        protocol::send(
            &mut client,
            &Request::Hello {
                version: protocol::VERSION,
                compiler: 1,
            },
        )
        .unwrap();
        assert!(matches!(
            protocol::receive::<Reply>(&mut client).unwrap(),
            Reply::Hello { compiler: 1, .. }
        ));
        let arguments = [
            "compile",
            "missing-discovery-fixture.dme",
            "--no-cache",
            "--workers",
            "1",
        ]
        .map(String::from);
        let crate::request::Command::Build(request) = crate::cli::parse(&arguments).unwrap() else {
            panic!("fixture compile request missing");
        };
        protocol::send(&mut client, &Request::Build(*request)).unwrap();
        let Reply::Rejected(failure) = protocol::receive::<Reply>(&mut client).unwrap() else {
            panic!("discovery must reject build before production");
        };
        assert_eq!(
            failure.kind,
            crate::request_failure::FailureKind::InvalidRequest
        );
        assert_eq!(
            failure.message,
            "builds require the compiler-generation endpoint"
        );
        server.join().unwrap().unwrap();
    }
    #[test]
    fn custom_memory_policy_is_shared_by_admission_and_trim() {
        let mut owner = shared();
        Arc::get_mut(&mut owner).unwrap().soft_private_bytes = 2_000_000_000;
        assert!(!owner.under_memory_pressure(1_999_999_999));
        assert!(owner.under_memory_pressure(2_000_000_000));
        assert!(owner.under_memory_pressure(2_000_000_001));
    }
    #[test]
    fn retiring_refuses_admission_and_permit_drops_exactly_once() {
        let shared = shared();
        let first = shared.acquire(2).unwrap();
        let second = shared.acquire(2).unwrap();
        let third = shared.acquire(2).unwrap();
        assert_eq!(*shared.running.lock().unwrap(), 3);
        shared.retiring.store(true, Ordering::Release);
        assert!(shared.acquire(2).is_err());
        drop((first, second, third));
        assert_eq!(*shared.running.lock().unwrap(), 0);
    }
    #[test]
    fn growth_is_scoped_to_variant_and_export_mode() {
        let args = ["compile","sample.dme"].map(String::from);
        let crate::request::Command::Build(mut request) = crate::cli::parse(&args).unwrap() else { panic!() };
        let path = PathBuf::from("E:/fixture/sample.dme");
        let key = SessionKey::of(path.clone(), Some(&request));
        let prediction = |req: &crate::request::BuildRequest| GrowthKey::new(&key, &path, false, Some(req));
        let ordinary = prediction(&request);
        request.defines.insert("CITESTING".into(), "1".into());
        let tests = prediction(&request);
        assert_ne!(ordinary, tests);
        request.native_bundle = true;
        request.emit_image = Some("first".into());
        let native = prediction(&request);
        assert_ne!(tests, native);
        request.emit_image = Some("second".into());
        assert_eq!(native, prediction(&request));
    }
    #[test]
    fn registration_preserves_frontend_only_tier_until_admission() {
        let server = shared();
        let path = PathBuf::from("E:/fixture/trimmed.dme");
        let slot = server.slot(path.clone(), None);
        slot.idle_tier.store(3, Ordering::Release);
        drop(slot);
        let queued = server.slot(path, None);
        assert_eq!(queued.idle_tier.load(Ordering::Acquire), 3);
    }
    #[test]
    fn native_growth_idle_grace_preserves_pressure_and_limits() {
        let healthy = Some(soft_memory::classify(32_000_000_000, 17_000_000_000, 12_000_000_000));
        let pressure = Some(soft_memory::classify(13_000_000_000, 17_000_000_000, 12_000_000_000));
        assert!(defer_idle_trim(healthy, 1, 0, Duration::ZERO));
        assert!(!defer_idle_trim(healthy, 1, 0, housekeeping::EXECUTOR_IDLE));
        assert!(defer_idle_trim(healthy, 1, 1, housekeeping::EXECUTOR_IDLE));
        assert!(!defer_idle_trim(healthy, HOT_GROWTH_DEFAULT + 1, 1, Duration::ZERO));
        assert!(!defer_idle_trim(None, 1, 1, Duration::ZERO));
        assert!(!defer_idle_trim(pressure, 1, 1, Duration::ZERO));
    }

    #[test]
    fn native_growth_is_bounded_and_isolated_from_shed_hosts() {
        let path = PathBuf::from("E:/fixture/growth-resident.dme");
        let key = SessionKey::of(path.clone(), None);
        let mut prediction = GrowthKey::new(&key, &path, true, None);
        prediction.native = true;
        note_growth(prediction.clone(), 0);
        assert_eq!(expected_growth(&prediction), HOT_GROWTH_DEFAULT);
        note_growth(prediction.clone(), 3_000_000_000);
        note_growth(prediction.clone(), 100);
        assert_eq!(expected_growth(&prediction), 4_000_000_000);
        prediction.frontend_only = true;
        assert_eq!(expected_growth(&prediction), 6_000_000_000);
    }
    #[test]
    fn request_time_is_not_idle_time() {
        let activity = Arc::new(Mutex::new(Instant::now() - Duration::from_secs(257)));
        let finished = Instant::now();
        drop(CompletionClock(activity.clone()));
        assert!(*activity.lock().unwrap() >= finished);
    }
    #[test]
    fn expired_request_cannot_reserve_memory() {
        let path = PathBuf::from("E:/fixture/expired.dme");
        let key = SessionKey::of(path.clone(), None);
        let deadline = admission_deadline::AdmissionDeadline::at(Instant::now());
        let err = shared().await_memory(&GrowthKey::new(&key, &path, false, None), &deadline, || {}).err().unwrap();
        assert_eq!(err.kind(), io::ErrorKind::Interrupted);
    }
    #[test]
    fn admission_reclaims_parked_variants_before_active_checkouts() {
        let shared = shared();
        let path = PathBuf::from("E:/fixture/parked.dme");
        let slot = shared.slot(path.clone(), None);
        let engine = include_bytes!("../../../../fixtures/native_template.bin");
        let mut host = slot.host.lock().unwrap();
        host.engine(path.clone(), BTreeMap::new(), true, engine.to_vec()).unwrap();
        let defines = BTreeMap::from([("CITESTING".to_owned(), "1".to_owned())]);
        let current = host.engine(path.clone(), defines.clone(), true, engine.to_vec()).unwrap();
        assert_eq!(host.stashed_variants(), 1);
        drop(host);
        assert!(!shared.trim_idle_variant(None));
        drop(slot);
        assert!(shared.trim_idle_variant(None));
        assert!(!shared.trim_idle_variant(None));
        let slot = shared.slot(path.clone(), None);
        let retained = slot.host.lock().unwrap().engine(path, defines, true, engine.to_vec()).unwrap();
        assert!(Arc::ptr_eq(&current, &retained));
    }
    #[test]
    fn admission_compacts_an_idle_frontend_once_and_skips_claimed_hosts() {
        let shared = shared();
        let path = PathBuf::from("E:/fixture/idle.dme");
        let key = SessionKey::of(path.clone(), None);
        let keep = SessionKey::of(PathBuf::from("E:/other/idle.dme"), None);
        let slot = shared.slot(path.clone(), None);
        let engine = include_bytes!("../../../../fixtures/native_template.bin");
        let original = slot.host.lock().unwrap()
            .engine(path.clone(), BTreeMap::new(), true, engine.to_vec()).unwrap();
        assert!(!shared.trim_idle_compiler(&keep));
        drop(slot);
        assert!(!shared.trim_idle_compiler(&key));
        assert!(shared.trim_idle_compiler(&keep));
        assert!(!shared.trim_idle_compiler(&keep));
        let slot = shared.slot(path.clone(), None);
        let retained = slot.host.lock().unwrap()
            .engine(path, BTreeMap::new(), true, engine.to_vec()).unwrap();
        assert!(Arc::ptr_eq(&original, &retained));
    }
    #[test]
    fn each_manifest_retains_one_host_and_idle_owner_can_be_evicted() {
        let shared = shared();
        let path = PathBuf::from("E:/fixture/one.dme");
        let first = shared.slot(path.clone(), None);
        let second = shared.slot(path.clone(), None);
        assert!(Arc::ptr_eq(&first, &second));
        *first.last.lock().unwrap() = Instant::now() - housekeeping::SESSION_IDLE - Duration::from_secs(1);
        shared.trim();
        assert_eq!(shared.slots.lock().unwrap().len(), 1);
        drop((first, second));
        shared.trim();
        assert!(shared.slots.lock().unwrap().is_empty());
    }
    #[test]
    fn worker_admission_is_exact_and_rejects_unsupported_request() {
        let shared = shared();
        assert!(shared.acquire(9).is_err());
        let permit = shared.acquire(8).unwrap();
        assert_eq!(*shared.workers.lock().unwrap(), 8);
        drop(permit);
        assert_eq!(*shared.workers.lock().unwrap(), 0);
        let zero = shared.acquire(0).unwrap();
        assert_eq!(*shared.workers.lock().unwrap(), 1);
        drop(zero);
    }
    #[test]
    fn configured_worker_limit_rejects_large_requests_and_bounds_combined_permits() {
        let mut shared = shared();
        Arc::get_mut(&mut shared).unwrap().max_workers = 2;
        let error = shared.acquire(3).err().unwrap();
        assert_eq!(error.kind(), io::ErrorKind::InvalidInput);
        assert!(error.to_string().contains("limit is 2"));
        let occupied = shared.acquire(2).unwrap();
        let deadline = admission_deadline::AdmissionDeadline::new(
            Instant::now() - Duration::from_millis(599_950),
        );
        let error = shared
            .acquire_until_observing(1, &deadline, || Some(0))
            .err()
            .unwrap();
        assert_eq!(error.kind(), io::ErrorKind::Interrupted);
        assert_eq!(*shared.workers.lock().unwrap(), 2);
        assert_eq!(*shared.running.lock().unwrap(), 1);
        drop(occupied);
        let first = shared.acquire(1).unwrap();
        let second = shared.acquire(1).unwrap();
        assert_eq!(*shared.workers.lock().unwrap(), 2);
        drop((first, second));
        assert_eq!(*shared.workers.lock().unwrap(), 0);
    }
    #[test]
    fn superseded_admission_does_not_wait_for_worker_capacity() {
        let shared = shared();
        let permit = shared.acquire(8).unwrap();
        let token = control::Cancellation::default();
        token.cancel();
        let _binding = control::bind(token);
        assert_eq!(
            shared.acquire(1).err().unwrap().kind(),
            io::ErrorKind::Interrupted
        );
        drop(permit);
    }
    #[test]
    fn supersession_is_configuration_scoped_and_old_completion_preserves_newest() {
        let shared = shared();
        let slot = shared.slot(PathBuf::from("E:/fixture/project.dme"), None);
        let key = RequestKey {
            command: RequestCommand::Compile,
            defines: BTreeMap::new(),
            engine: None,
            bootstrap: true,
            image: None,
            native_bundle: false,
            destination: PathBuf::from("E:/fixture/project.dme"),
            output_store: None,
            replay: None,
            record_inputs: None,
        };
        let first = control::Cancellation::default();
        let old = LatestRequest::register(&slot, key.clone(), first.clone());
        let mut different = key.clone();
        different.defines.insert("MODE".into(), "1".into());
        let other = control::Cancellation::default();
        let independent = LatestRequest::register(&slot, different, other.clone());
        assert!(!first.is_cancelled());
        let second = control::Cancellation::default();
        let latest = LatestRequest::register(&slot, key.clone(), second.clone());
        assert!(first.is_cancelled());
        assert!(!other.is_cancelled());
        drop(old);
        assert!(slot
            .newest
            .lock()
            .unwrap()
            .get(&key)
            .unwrap()
            .same_request(&second));
        drop((latest, independent));
        assert!(slot.newest.lock().unwrap().is_empty());
    }
    #[test]
    fn logical_key_ignores_execution_flags_but_preserves_destinations() {
        let args = vec!["compile".into(), "E:/fixture/project.dme".into()];
        let crate::request::Command::Build(request) = crate::cli::parse(&args).unwrap() else {
            panic!("build expected")
        };
        let mut changed = (*request).clone();
        let manifest = std::path::Path::new("E:/fixture/project.dme");
        let key = RequestKey::of(&request, manifest);
        changed.workers = 8;
        changed.progress_enabled = true;
        changed.no_cache = true;
        changed.exact_inputs = true;
        changed.trace_path = Some("trace.json".into());
        assert_eq!(key, RequestKey::of(&changed, manifest));
        changed.record_inputs = Some("E:/fixture/records".into());
        assert_ne!(key, RequestKey::of(&changed, manifest));
        changed.record_inputs = None;
        changed.artifact_directory = Some("E:/fixture/other".into());
        assert_ne!(key, RequestKey::of(&changed, manifest));
        changed.artifact_directory = None;
        changed.output_store = Some("E:/fixture/store".into());
        assert_ne!(key, RequestKey::of(&changed, manifest));
    }
    #[test]
    fn captured_input_destinations_preserve_independent_requests() {
        let shared = shared();
        let manifest = PathBuf::from("E:/fixture/project.dme");
        let slot = shared.slot(manifest.clone(), None);
        let args = vec!["compile".into(), manifest.to_string_lossy().into_owned()];
        let crate::request::Command::Build(mut request) = crate::cli::parse(&args).unwrap() else {
            panic!("build expected")
        };
        request.record_inputs = Some("E:/fixture/capture-a".into());
        let first = control::Cancellation::default();
        let old =
            LatestRequest::register(&slot, RequestKey::of(&request, &manifest), first.clone());
        request.record_inputs = Some("E:/fixture/capture-b".into());
        let second = control::Cancellation::default();
        let independent =
            LatestRequest::register(&slot, RequestKey::of(&request, &manifest), second.clone());
        assert!(!first.is_cancelled());
        let replacement = LatestRequest::register(
            &slot,
            RequestKey::of(&request, &manifest),
            control::Cancellation::default(),
        );
        assert!(second.is_cancelled());
        assert!(!first.is_cancelled());
        drop((old, independent, replacement));
        assert!(slot.newest.lock().unwrap().is_empty());
    }
    #[test]
    fn define_sets_retain_independent_hosts_and_cancelled_waiter_exits_immediately() {
        let shared = shared();
        let path = PathBuf::from("E:/fixture/project.dme");
        // Define sets are inputs of one session, not separate sessions: the manifest file name does not key it either.
        let plain = shared.slot(path.clone(), None);
        let alternate = shared.slot(path.with_file_name("project.test.dme"), None);
        assert!(Arc::ptr_eq(&plain, &alternate));
        let _busy = plain.host.lock().unwrap();
        let token = control::Cancellation::default();
        token.cancel();
        let _binding = control::bind(token);
        assert_eq!(
            plain.lock_host().err().unwrap().kind(),
            io::ErrorKind::Interrupted
        );
    }
    /// A panic while holding a session's host (a hosted analysis call has no catch_unwind of its own) leaves it poisoned and
    /// possibly half-updated: the next holder resets it before reuse instead of compiling against it.
    #[test]
    fn a_poisoned_session_is_reset_before_reuse() {
        let shared = shared();
        let slot = shared.slot(PathBuf::from("E:/fixture/poisoned.dme"), None);
        let holder = Arc::clone(&slot);
        let _ = std::thread::spawn(move || {
            let _host = holder.host.lock().unwrap();
            panic!("fixture: a hosted call panics with the host held");
        })
        .join();
        assert!(slot.host.is_poisoned());
        let reset = std::sync::atomic::AtomicUsize::new(0);
        let deadline = admission_deadline::AdmissionDeadline::new(Instant::now());
        drop(slot.lock_host_until(&deadline, &|host| {
            reset.fetch_add(1, Ordering::AcqRel);
            shared.reset_host(host);
        }).unwrap());
        assert_eq!(reset.load(Ordering::Acquire), 1);
        assert!(!slot.host.is_poisoned(), "the reset host is usable again");
        drop(slot.lock_host_until(&deadline, &|_| panic!("a healthy host is not reset")).unwrap());
    }
    /// Hosted analysis waits for its session with a deadline instead of a blocking lock.
    #[test]
    fn hosted_session_wait_gives_up_at_its_deadline() {
        let shared = shared();
        let slot = shared.slot(PathBuf::from("E:/fixture/busy.dme"), None);
        let _serial = slot.request_serial.lock().unwrap();
        let deadline = admission_deadline::AdmissionDeadline::at(Instant::now() + Duration::from_millis(100));
        let started = Instant::now();
        assert_eq!(slot.lock_request_until(&deadline).err().unwrap().kind(), io::ErrorKind::Interrupted);
        assert!(started.elapsed() < Duration::from_secs(2));
    }
    #[test]
    fn session_keys_use_the_project_directory_and_exact_engine_configuration() {
        let shared = shared();
        let path = PathBuf::from("E:/fixture/project.dme");
        let first = shared.slot(path.clone(), None);
        assert!(Arc::ptr_eq(&first, &shared.slot(PathBuf::from("E:/fixture"), None)));
        assert!(!Arc::ptr_eq(&first, &shared.slot(PathBuf::from("E:/other/project.dme"), None)));
        let args = vec!["compile".into(), path.to_string_lossy().into_owned()];
        let crate::request::Command::Build(mut request) = crate::cli::parse(&args).unwrap() else {
            panic!("build expected")
        };
        request.engine_template = Some("E:/fixture/engine.bin".into());
        let engine = shared.slot(path.clone(), Some(&request));
        assert!(!Arc::ptr_eq(&first, &engine));
        request.bootstrap_catalog = true;
        assert!(!Arc::ptr_eq(
            &engine,
            &shared.slot(path, Some(&request))
        ));
    }
    #[test]
    fn engine_templates_are_keyed_by_content_not_by_checkout_path() {
        let shared = shared();
        let directory = std::env::temp_dir().join(format!("dmbd-engine-key-{}", std::process::id()));
        std::fs::create_dir_all(directory.join("a")).unwrap();
        std::fs::create_dir_all(directory.join("b")).unwrap();
        let (a, b, other) = (directory.join("a/t.bin"), directory.join("b/t.bin"), directory.join("b/other.bin"));
        std::fs::write(&a, b"template").unwrap();
        std::fs::write(&b, b"template").unwrap();
        std::fs::write(&other, b"different").unwrap();
        let path = PathBuf::from("E:/fixture/project.dme");
        let args = vec!["compile".into(), path.to_string_lossy().into_owned()];
        let crate::request::Command::Build(mut request) = crate::cli::parse(&args).unwrap() else {
            panic!("build expected")
        };
        request.engine_template = Some(a);
        let first = shared.slot(path.clone(), Some(&request));
        request.engine_template = Some(b);
        assert!(Arc::ptr_eq(&first, &shared.slot(path.clone(), Some(&request))));
        request.engine_template = Some(other);
        assert!(!Arc::ptr_eq(&first, &shared.slot(path, Some(&request))));
        let _ = std::fs::remove_dir_all(&directory);
    }
}

/// The daemon's shared state, for analysis requests that take their front end from a compile session (`hosted_frontend`).
static HOSTED: std::sync::OnceLock<Arc<Shared>> = std::sync::OnceLock::new();

/// A cold hosted front end takes every core when at least this much RAM is free (it peaks at a few GB above an edit's).
const COLD_WIDE_FREE_BYTES: u64 = 16 << 30;

/// `FRONTEND_TRACE=1` in an analysis request's environment: print the hosted front end's phases to its stderr.
fn frontend_trace() -> bool {
    matches!(hostio::var("FRONTEND_TRACE").as_deref(), Ok("1"))
}

/// Whether this process is the daemon (it serves hosted analysis requests).
pub(crate) fn hosting() -> bool {
    HOSTED.get().is_some()
}

/// How long a hosted analysis call waits for its session (behind a compile of the same root, or another analysis request).
const HOSTED_ADMISSION: Duration = Duration::from_secs(600);
impl Shared {
    /// The analysis session's request lock and host, with a deadline: these were blocking `lock()` calls, so an analysis request
    /// behind a cold compile waited with no way out. A poisoned host (a panic in an earlier hosted call) is reset before reuse.
    fn lock_hosted<'slot>(
        &self,
        slot: &'slot Slot,
        project: &std::path::Path,
    ) -> io::Result<(std::sync::MutexGuard<'slot, ()>, std::sync::MutexGuard<'slot, crate::runner_host::BuildHost>)> {
        let started = Instant::now();
        let deadline = admission_deadline::AdmissionDeadline::at(started + HOSTED_ADMISSION);
        let locked = slot
            .lock_request_until(&deadline)
            .and_then(|serial| Ok((serial, slot.lock_host_until(&deadline, &|host| self.reset_host(host))?)));
        match &locked {
            Err(error) => super::emit_stderr(format_args!(
                "dmbd analyze: gave up waiting for the session of {} after {:.1?}: {error}",
                project.display(),
                started.elapsed()
            )),
            Ok(_) if started.elapsed() >= Duration::from_secs(5) => super::emit_stderr(format_args!(
                "dmbd analyze: waited {:.1?} for the session of {}",
                started.elapsed(),
                project.display()
            )),
            Ok(_) => {}
        }
        locked
    }
}

/// The revision of the sources the analysis session of `dme` (an absolute path without `.` components) serves, brought up to date
/// through the watcher first (`WatchedSources::refresh`, which reads only the files an event named): two requests that see the
/// same token read the same texts. `None` outside a daemon.
pub(crate) fn hosted_sources_token(project: &std::path::Path) -> Option<u64> {
    let shared = HOSTED.get()?;
    let key = SessionKey { manifest: session_root(project.to_path_buf()), engine: None, bootstrap: true };
    let slot = shared.slot_keyed(key);
    let (_serial, host) = shared.lock_hosted(&slot, project).ok()?;
    let sources = host.watched_sources();
    drop(host);
    sources.refresh(project.parent().unwrap_or(std::path::Path::new(".")));
    Some(sources.token())
}

/// What changed in the analysis session of `dme` under `defines` from front end revision `base` to the one it remembers
/// (`RetainedSemanticTree::changes_since`): `None` outside a daemon, or when the chain of deltas does not reach back to `base`.
pub(crate) fn hosted_changes_since(
    dme: &std::path::Path,
    defines: &BTreeMap<String, String>,
    base: u64,
) -> Option<dm_tree::frontend::FrontendDelta> {
    let shared = HOSTED.get()?;
    let project = if dme.is_absolute() { dme.to_path_buf() } else { hostio::current_dir().ok()?.join(dme) };
    let project: std::path::PathBuf = project.components().filter(|c| !matches!(c, std::path::Component::CurDir)).collect();
    let key = SessionKey { manifest: session_root(project.clone()), engine: None, bootstrap: true };
    let slot = shared.slot_keyed(key);
    let (_serial, host) = shared.lock_hosted(&slot, &project).ok()?;
    let state = host.semantic_state()?;
    state.previous_frontend(&project, defines)?;
    state.changes_since(base)
}

/// The front end of `dme` under `defines`, from the retained session compiles of that root use (`Slot::host`): the session keeps
/// the analysis define set as one more variant, so an analysis request after a body edit adopts the previous revision's unchanged
/// include subtrees and regions and splices the declarations instead of building the front end from scratch. `None` outside a
/// daemon (the client and CI build it cold).
pub(crate) fn hosted_frontend(
    dme: &std::path::Path,
    defines: &BTreeMap<String, String>,
) -> Option<Result<dm_tree::frontend::FrontendRevision, String>> {
    let shared = HOSTED.get()?;
    // `ANALYZE_HOSTED_FRONTEND=0` builds it cold in the daemon too (a control for equivalence proofs).
    if matches!(hostio::var("ANALYZE_HOSTED_FRONTEND").as_deref(), Ok("0")) {
        return None;
    }
    Some((|| {
        let started = Instant::now();
        // The path as the caller spells it, made absolute (not `canonicalize`: its `\\?\` prefix is not the spelling compiles key
        // their session by, nor the one the cold path reports files under).
        let project = if dme.is_absolute() {
            dme.to_path_buf()
        } else {
            hostio::current_dir().map(|cwd| cwd.join(dme)).unwrap_or_else(|_| dme.to_path_buf())
        };
        // `./fluffstation.dme` and `fluffstation.dme` are one variant: drop `.` components.
        let project: std::path::PathBuf =
            project.components().filter(|c| !matches!(c, std::path::Component::CurDir)).collect();
        super::emit_stderr(format_args!("dmbd analyze: front end for {} (asked as {})", project.display(), dme.display()));
        // analyze-core's model is built against the engine's bootstrap catalog (`analysis_parity::build_frontend_with`), which a compile
        // does not admit, so analysis keeps a session of its own for the root (a bootstrap session key): asking the compile's
        // session for it would replace that session's engine and drop its patch base.
        let key = SessionKey { manifest: session_root(project.clone()), engine: None, bootstrap: true };
        let slot = shared.slot_keyed(key);
        let (_serial, mut host) = shared.lock_hosted(&slot, &project).map_err(|error| error.to_string())?;
        let waited = started.elapsed();
        let engine = host
            .engine(project.clone(), defines.clone(), true, include_bytes!("../../../../fixtures/native_template.bin").to_vec())?;
        // The sources, brought up to date through the watcher: only the files an event named are read again.
        let sources = host.watched_sources();
        let refresh = sources.refresh(project.parent().unwrap_or(std::path::Path::new(".")));
        // A first request reads the manifest's files in parallel before the (serial) planner asks for them one by one.
        let prefetch_started = Instant::now();
        let prefetched = sources.prefetch_manifest(&project);
        let prefetch = prefetch_started.elapsed();
        let trace_refresh = |outcome: &str| {
            if frontend_trace() {
                hostio::out(
                    false,
                    format_args!(
                        "dmbd analyze: sources {} files={} checked={} changed={} in {:.3}s (sync {:.3}s), prefetched {prefetched} in {:.3}s; {outcome}",
                        refresh.mode,
                        refresh.files,
                        refresh.checked,
                        refresh.changed,
                        refresh.elapsed.as_secs_f64(),
                        refresh.sync.as_secs_f64(),
                        prefetch.as_secs_f64()
                    ),
                    true,
                );
            }
        };
        // Nothing changed since the remembered front end was built from these sources: it is this request's front end (it is a
        // function of the source texts, the defines and the engine, all three the same).
        let token = sources.token();
        if let Some(previous) = host.semantic_state().and_then(|state| state.previous_frontend(&project, defines)) {
            if previous.plan.input_revision == Some(token) {
                trace_refresh("unchanged, the remembered front end is reused");
                return Ok(previous);
            }
        }
        trace_refresh("building");
        let cores = std::thread::available_parallelism().map(|n| n.get()).unwrap_or(4);
        let workers = cores.min(shared.max_workers.max(1));
        // A cold front end (nothing remembered for this define set) parses every declaration chunk and expands every region:
        // it takes every core when the machine has the memory to spare, on an executor of its own (the daemon's shared pool
        // holds at most `DMB_DAEMON_MAX_WORKERS` threads for every request together). An edit uses the shared pool.
        let cold = host.semantic_state().and_then(|state| state.previous_frontend(&project, defines)).is_none();
        let wide = (cold && cores > workers && available_memory().is_some_and(|free| free >= COLD_WIDE_FREE_BYTES))
            .then(|| dm_exec::BuildExecutor::new(cores).ok())
            .flatten();
        let (memo, execution, semantic) = host.execution(workers, None).map_err(|e| e.to_string())?;
        let workers = wide.as_ref().map_or(workers, |executor| executor.workers());
        let mut one_shot = dm_tree::frontend::RetainedSemanticTree::one_shot();
        let retained = semantic.is_some();
        let semantic = match semantic {
            Some(state) => state,
            None => &mut one_shot,
        };
        let declarations = semantic.begin_declaration_request(retained);
        let build = |executor: &dm_exec::BuildExecutor, semantic: &mut dm_tree::frontend::RetainedSemanticTree| {
            dm_tree::frontend::build_with_executor_and_semantic_state(
                &project,
                &sources.provider(),
                defines,
                dm_tree::frontend::FrontendConfig { workers, engine: Some(engine.frontend_seed()), observer: None },
                memo.as_ref().map(|memo| memo as &dyn dm_preprocess::regions::ExpansionMemo),
                executor,
                Some(semantic),
            )
        };
        let built = match &wide {
            Some(executor) => build(executor, &mut *semantic),
            None => execution.run(|executor| build(executor, &mut *semantic)).map_err(|e| format!("{e:?}"))?,
        }
            .map_err(|d| format!("front end failed: {} diagnostic(s), first: {:?}", d.len(), d.first().map(|x| &x.message)))?;
        let revision = dm_tree::frontend::FrontendRevision::new(built);
        if retained {
            declarations.publish_successful();
            semantic.remember_frontend(&project, defines, revision.clone());
        }
        super::emit_stderr(format_args!(
            "dmbd analyze: front end from the retained session of {} in {:.1?} (waited {:.1?} for the session, retained={retained})",
            project.display(),
            started.elapsed(),
            waited
        ));
        // The front end's own record of this request (plan reuse, expansion reuse, every phase's wall time), into the analysis
        // request's stderr with `FRONTEND_TRACE=1`; drained either way so it does not pile up into the next compile's report.
        let outcomes = dm_tree::change_set::take_outcomes();
        if frontend_trace() {
            hostio::out(
                false,
                format_args!(
                    "dmbd analyze: front end {:.3}s (waited {:.3}s for the session, retained={retained}, workers={workers})",
                    started.elapsed().as_secs_f64(),
                    waited.as_secs_f64()
                ),
                true,
            );
            for outcome in outcomes {
                hostio::out(false, format_args!("dmbd analyze: {outcome}"), true);
            }
        }
        Ok(revision)
    })()
    .inspect_err(|error| super::emit_stderr(format_args!("dmbd analyze: the retained session gave no front end: {error}"))))
}

