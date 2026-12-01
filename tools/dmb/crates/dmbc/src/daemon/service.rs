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
#[path = "admission_limits.rs"]
mod admission_limits;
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
    Analyze,
    AnalyzeBodies,
    AnalyzeResolved,
    PrepareQuery,
    Compile,
}
impl From<crate::request::BuildCommand> for RequestCommand {
    fn from(command: crate::request::BuildCommand) -> Self {
        use crate::request::BuildCommand;
        match command {
            BuildCommand::Analyze => Self::Analyze,
            BuildCommand::AnalyzeBodies => Self::AnalyzeBodies,
            BuildCommand::AnalyzeResolved => Self::AnalyzeResolved,
            BuildCommand::PrepareQuery => Self::PrepareQuery,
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
        host.spill_patch_bases();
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
struct MemoryClaim(u64);
impl Drop for MemoryClaim {
    fn drop(&mut self) {
        lock_in_flight().remove(self.0);
    }
}
const HOT_GROWTH_DEFAULT: u64 = 2_000_000_000;
const COLD_GROWTH_DEFAULT: u64 = 12_000_000_000;
/// What the last build of each (project, hot or cold) grew the process by, so admission asks for what a build really needs.
static GROWTH: Mutex<BTreeMap<(PathBuf, bool), u64>> = Mutex::new(BTreeMap::new());
fn expected_growth(key: &SessionKey, hot: bool) -> u64 {
    let learned = GROWTH.lock().unwrap_or_else(|e| e.into_inner()).get(&(key.manifest.clone(), hot)).copied();
    // 15% over the last observation: growth varies a little build to build.
    learned.map_or(if hot { HOT_GROWTH_DEFAULT } else { COLD_GROWTH_DEFAULT }, |bytes| bytes + bytes / 7)
}
fn note_growth(key: &SessionKey, hot: bool, growth: u64) {
    GROWTH.lock().unwrap_or_else(|e| e.into_inner()).insert((key.manifest.clone(), hot), growth);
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
                    std::thread::sleep(Duration::from_millis(100));
                }
            })
            .ok();
        Self { peak, stop, thread }
    }
    fn finish(mut self) -> Option<u64> {
        self.stop.store(true, Ordering::Release);
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
        Some(self.peak.load(Ordering::Acquire)).filter(|bytes| *bytes > 0)
    }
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
    fn await_memory(&self, key: &SessionKey, hot: bool) -> io::Result<MemoryClaim> {
        // The daemon-wide budget applies to every mode: a build is admitted against what it is expected to add.
        self.enforce_retained_budget(Some(key), expected_growth(key, hot).min(soft_memory::effective_retained_budget(transport::private_bytes().unwrap_or(0)) / 2));
        let need = expected_growth(key, hot);
        let claim = |inflight: &mut soft_memory::InFlight, private: u64| MemoryClaim(inflight.insert(need, private));
        let Some(reserve) = soft_memory::adaptive_reserve() else {
            let private = transport::private_bytes().unwrap_or(0);
            return Ok(claim(&mut lock_in_flight(), private));
        };
        let started = Instant::now();
        let mut reported = Duration::ZERO;
        loop {
            let private = transport::private_bytes().unwrap_or(0);
            let Some(available) = soft_memory::available() else { return Ok(claim(&mut lock_in_flight(), private)) };
            // The check and the claim happen under one lock: two requests arriving together cannot both count the same free memory.
            let mut inflight = lock_in_flight();
            let outstanding = inflight.outstanding(private);
            if soft_memory::admits(available, outstanding, need, reserve) {
                if started.elapsed() >= Duration::from_secs(1) {
                    super::emit_stderr(format_args!(
                        "dmbd memory admission: admitted {} {} build after {:.1}s ({:.1} GB available, {:.1} GB still expected by {} running, needs {:.1} GB above a {:.1} GB reserve)",
                        key.manifest.display(),
                        if hot { "hot" } else { "cold" },
                        started.elapsed().as_secs_f64(),
                        available as f64 / 1e9,
                        outstanding as f64 / 1e9,
                        inflight.len(),
                        need as f64 / 1e9,
                        reserve as f64 / 1e9
                    ));
                }
                return Ok(claim(&mut inflight, private));
            }
            let running = inflight.len();
            drop(inflight);
            control::checkpoint()?;
            if soft_memory::admission_may_shed(available.saturating_sub(outstanding), need, reserve, private, soft_memory::effective_retained_budget(private))
                && self.shed_one_idle(key, available, need, reserve)
            {
                continue;
            }
            if running == 0 {
                super::emit_stderr(format_args!(
                    "dmbd memory admission: admitting {} {} build with {:.1} GB available, needs {:.1} GB above a {:.1} GB reserve (nothing left to release, no build running, waited {:.0}s)",
                    key.manifest.display(),
                    if hot { "hot" } else { "cold" },
                    available as f64 / 1e9,
                    need as f64 / 1e9,
                    reserve as f64 / 1e9,
                    started.elapsed().as_secs_f64()
                ));
                return Ok(claim(&mut lock_in_flight(), private));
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
            std::thread::sleep(Duration::from_millis(200));
        }
    }
    /// Release the least recently used idle session of another project. False when there is none to release.
    fn shed_one_idle(&self, keep: &SessionKey, available: u64, need: u64, reserve: u64) -> bool {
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
        slot.idle_tier.store(0, Ordering::Release);
        slot
    }
    #[cfg(test)]
    fn acquire(self: &Arc<Self>, workers: usize) -> io::Result<Permit> {
        self.acquire_until(
            workers,
            &admission_deadline::AdmissionDeadline::new(Instant::now()),
        )
    }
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
        let initial_private = private_bytes();
        if initial_private.is_none() {
            super::emit_stderr(format_args!(
                "dmbd memory admission probe unavailable; count-only admission"
            ));
        }
        // Soft throttle, not a hard private-memory ceiling: one admitted build
        // can grow past the limit. Preserve a single-build progress lane.
        while (*active >= 3
            || *self.workers.lock().unwrap_or_else(|e| e.into_inner()) + workers > self.max_workers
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
        connections: AtomicUsize::new(0),
        accepted: AtomicUsize::new(0),
    });
    // Whatever way the daemon leaves (retired while idle, superseded, idle limit), the session it takes away is stored first: the
    // daemon that replaces it patches from the stored patch base instead of compiling the whole program.
    let _spill_on_exit = SpillOnExit(Arc::clone(&shared));
    let _ = HOSTED.set(Arc::clone(&shared));
    let mut activity = Instant::now();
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
        if shared.exit_ready(incoming.is_some(), activity.elapsed()) {
            super::emit_stderr(format_args!(
                "dmbd exiting pid={} retiring={} idle-seconds={}",
                std::process::id(),
                shared.retiring.load(Ordering::Acquire),
                activity.elapsed().as_secs()
            ));
            return Ok(());
        }
        match incoming {
            Some(incoming) => {
                let stream = incoming.stream;
                let discovery = incoming.discovery;
                activity = Instant::now();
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
                request_threads::run(move || {
                    let _connection = Connection(Arc::clone(&shared));
                    if let Err(error) = handle(stream, &shared, discovery) {
                        super::emit_stderr(format_args!("daemon request: {error}"));
                    }
                })?;
            }
            None => std::thread::sleep(Duration::from_millis(5)),
        }
    }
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
        Request::Query(request) => {
            if discovery {
                return protocol::send(
                    &mut stream,
                    &Reply::Rejected(crate::request_failure::RequestFailure::invalid_request(
                        "queries require the compiler-generation endpoint",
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
                        "daemon query generation differs or is retiring",
                    )),
                );
            }
            let result = (|| -> io::Result<super::query::QueryReply> {
                request.validate()?;
                let deadline = Instant::now() + request.timeout()?;
                let admission = admission_deadline::AdmissionDeadline::at(deadline);
                transport::set_timeout(&mut stream, admission.remaining(Instant::now())?)?;
                let _binding =
                    control::bind_with_deadline(control::Cancellation::default(), deadline);
                control::checkpoint()?;
                if !request.project.is_absolute()
                    || request
                        .engine_template
                        .as_ref()
                        .is_some_and(|path| !path.is_absolute())
                {
                    return Err(io::Error::new(
                        io::ErrorKind::InvalidInput,
                        "daemon query paths must be caller-resolved absolute paths",
                    ));
                }
                let key = SessionKey {
                    manifest: session_root(std::fs::canonicalize(&request.project)?),
                    engine: request.engine_template.as_deref().map(EngineIdentity::of),
                    bootstrap: request.bootstrap_catalog,
                };
                let slot = shared
                    .slots
                    .lock()
                    .unwrap_or_else(|error| error.into_inner())
                    .get(&key)
                    .cloned()
                    .ok_or_else(|| {
                        io::Error::new(io::ErrorKind::NotFound, "query session has not been built")
                    })?;
                // Lazy executable/body queries obey the same global worker budget.
                // Acquire before the host lock, matching ordinary build admission.
                let executable = request.source_queries.iter().any(|query| {
                    matches!(
                        query,
                        super::query::SourceQuery::SelectedReferences { .. }
                            | super::query::SourceQuery::BodyModel { .. }
                    )
                });
                let _permit = if executable {
                    Some(shared.acquire_until(1, &admission)?)
                } else {
                    None
                };
                let host = slot.host.try_lock().map_err(|_| {
                    io::Error::new(
                        io::ErrorKind::WouldBlock,
                        "query session is building; retry after completion",
                    )
                })?;
                if !host.serves_variant(&request.project, &request.defines) {
                    return Err(io::Error::new(
                        io::ErrorKind::NotFound,
                        "query session holds another define set or manifest as its active variant; build this one first",
                    ));
                }
                let tree = host.query_tree().ok_or_else(|| {
                    io::Error::new(
                        io::ErrorKind::NotFound,
                        "query semantic snapshot unavailable or evicted",
                    )
                })?;
                let state = host.query_state();
                let state = state.lock().unwrap_or_else(|error| error.into_inner());
                let reply = super::query::evaluate_snapshot(&request, tree, &state)?;
                control::checkpoint()?;
                Ok(reply)
            })();
            match result {
                Ok(reply) => protocol::send(&mut stream, &Reply::Query(reply)),
                Err(error) => protocol::send(
                    &mut stream,
                    &Reply::Rejected(if error.kind() == io::ErrorKind::InvalidInput {
                        crate::request_failure::RequestFailure::invalid_request(error.to_string())
                    } else {
                        crate::request_failure::RequestFailure::from_error(&error)
                    }),
                ),
            }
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
            let session_state_hot = session_state.hot;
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
            let _memory = match shared.await_memory(&session_key, session_state_hot) {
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
            let private_before = transport::private_bytes();
            let build_started = Instant::now();
            let sampler = PeakSampler::start();
            let outcome = std::panic::catch_unwind(std::panic::AssertUnwindSafe(
                || -> Result<crate::request::BuildOutcome, Box<dyn std::error::Error>> {
                    control::checkpoint()?;
                    crate::request_runner::run_build_with_host(request, &mut host)
                },
            ));
            *slot.last.lock().unwrap_or_else(|e| e.into_inner()) = Instant::now();
            // Read before `compile_stats::finish` takes the notes: whether this build was a whole compile (its base is stored
            // after the reply).
            let taken = crate::compile_stats::taken_path();
            let private_after = transport::private_bytes();
            let peak = sampler.finish().max(private_before).max(private_after);
            if let (Some(before), Some(peak)) = (private_before, peak) {
                note_growth(&session_key, session_state_hot, peak.saturating_sub(before));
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
    fn executable_and_declaration_exports_do_not_supersede_each_other() {
        let args = vec!["analyze".into(), "E:/fixture/project.dme".into()];
        let crate::request::Command::Build(request) = crate::cli::parse(&args).unwrap() else {
            panic!("build expected")
        };
        let manifest = std::path::Path::new("E:/fixture/project.dme");
        let key = RequestKey::of(&request, manifest);
        let mut executable = *request;
        executable.command = crate::request::BuildCommand::AnalyzeBodies;
        assert_ne!(key, RequestKey::of(&executable, manifest));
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

/// `DQ_FRONTEND_TRACE=1` in an analysis request's environment: print the hosted front end's phases to its stderr.
fn frontend_trace() -> bool {
    matches!(dq_hostio::var("DQ_FRONTEND_TRACE").as_deref(), Ok("1"))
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
    let project = if dme.is_absolute() { dme.to_path_buf() } else { dq_hostio::current_dir().ok()?.join(dme) };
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
    // `DQ_ANALYZE_HOSTED_FRONTEND=0` builds it cold in the daemon too (a control for equivalence proofs).
    if matches!(dq_hostio::var("DQ_ANALYZE_HOSTED_FRONTEND").as_deref(), Ok("0")) {
        return None;
    }
    Some((|| {
        let started = Instant::now();
        // The path as the caller spells it, made absolute (not `canonicalize`: its `\\?\` prefix is not the spelling compiles key
        // their session by, nor the one the cold path reports files under).
        let project = if dme.is_absolute() {
            dme.to_path_buf()
        } else {
            dq_hostio::current_dir().map(|cwd| cwd.join(dme)).unwrap_or_else(|_| dme.to_path_buf())
        };
        // `./deepquarry.dme` and `deepquarry.dme` are one variant: drop `.` components.
        let project: std::path::PathBuf =
            project.components().filter(|c| !matches!(c, std::path::Component::CurDir)).collect();
        super::emit_stderr(format_args!("dmbd analyze: front end for {} (asked as {})", project.display(), dme.display()));
        // dq-analyze's model is built against the engine's bootstrap catalog (`analysis_parity::build_frontend_with`), which a compile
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
                dq_hostio::out(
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
        // request's stderr with `DQ_FRONTEND_TRACE=1`; drained either way so it does not pile up into the next compile's report.
        let outcomes = dm_tree::change_set::take_outcomes();
        if frontend_trace() {
            dq_hostio::out(
                false,
                format_args!(
                    "dmbd analyze: front end {:.3}s (waited {:.3}s for the session, retained={retained}, workers={workers})",
                    started.elapsed().as_secs_f64(),
                    waited.as_secs_f64()
                ),
                true,
            );
            for outcome in outcomes {
                dq_hostio::out(false, format_args!("dmbd analyze: {outcome}"), true);
            }
        }
        Ok(revision)
    })()
    .inspect_err(|error| super::emit_stderr(format_args!("dmbd analyze: the retained session gave no front end: {error}"))))
}

