//! Process-local artifact ownership for the shared request pipeline.
//! Immutable source contributions and observed artifacts survive across requests;
//! current source issuance, dense table projections and publication stay request-local.
use std::{collections::BTreeMap, path::PathBuf, sync::Arc};

#[path = "runner_disk.rs"]
pub mod disk;
#[path = "runner_engine_payload.rs"]
mod engine_payload;
#[path = "runner_host_idle.rs"]
mod idle;
#[path = "runner_host_idle_census.rs"]
mod idle_census;
#[path = "runner_host_initializers.rs"]
mod initializers;
#[path = "runner_host_memo.rs"]
mod memo;
#[path = "runner_host_resources.rs"]
pub(crate) mod resources;
pub(crate) use engine_payload::{EnginePayload, EnginePayloads};
pub(crate) use memo::SharedRecords;
#[path = "runner_executor_pool.rs"]
mod executor_pool;
pub(crate) use executor_pool::ExecutorPools;

type ProcedureValues = Arc<crate::lowering_memo::RetainedProcedures>;
type HostParts<'a> = (
    Option<memo::MemoView<'a>>,
    HostExecution<'a>,
    Option<&'a mut dm_tree::frontend::RetainedSemanticTree>,
);

fn next_session_id() -> u64 {
    static NEXT: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(1);
    NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed)
}

/// One semantic session's retained artifacts and bounded executor. A long-lived
/// caller reuses this owner across requests without retaining a publication lease.
pub struct BuildHost {
    #[cfg(feature = "rd-native-compiler")]
    pub(crate) native_revision: Option<Box<crate::request_runner::NativeRevision>>,
    #[cfg(feature = "rd-native-compiler")]
    pub(crate) native_parked: std::collections::VecDeque<Box<crate::request_runner::NativeRevision>>,
    // Diagnostic lifecycle markers, never semantic cache admission or output identity.
    session_id: u64,
    /// Serves one request (an opted-in one-shot compile): its memo keeps lowered units on disk only.
    request_local_memo: bool,
    engine_generation: u64,
    rich_generation: u64,
    procedure_generation: u64,
    procedure_policy_replacements: u64,
    prepared_sources: Option<Arc<crate::input_snapshot::PreparedInputArtifacts>>,
    shared_engines: Option<Arc<EnginePayloads>>,
    shared_executors: Option<Arc<ExecutorPools>>,
    shared_procedure_code: Option<Arc<crate::symbolic::shared_procedure_code::SharedProcedureCode>>,
    shared_store: Option<Arc<crate::shared_store::SharedStore>>,
    engine: Option<Arc<RetainedEngine>>,
    memo: Option<memo::ResidentMemo>,
    executor: Option<dm_exec::BuildExecutor>,
    procedures: Option<(u128, ProcedureValues)>,
    semantic: Option<dm_tree::frontend::RetainedSemanticTree>,
    maps: Option<(u128, Arc<crate::map_memo::RetainedMaps>)>,
    initializers: Option<(u128, Arc<crate::initializer_policy::InitializerArtifacts>)>,
    startup: Option<(u128, Arc<crate::startup::StartupArtifacts>)>,
    abi: Option<(u128, Arc<crate::driver_facts::AbiArtifacts>)>,
    initializer_fragments: Option<(u128, Arc<crate::initializer_lowering::InitializerFragments>)>,
    initializer_assemblies: Option<(
        u128,
        Arc<crate::initializer_lowering::InitializerAssemblies>,
    )>,
    class_projections: Option<(u128, Arc<crate::class_projection::ClassProjections>)>,
    required_types: Option<(u128, Arc<crate::required_types::RequiredTypeArtifacts>)>,
    link_bindings: Option<(u128, Arc<dm_link::RetainedBindings>)>,
    stages: Option<(u128, Arc<crate::stage_reuse::StageProducts>)>,
    generation: Option<(u128, Arc<crate::composition::RetainedGeneration>)>,
    host_facts: Option<Arc<crate::request_runner::runner_facts::RetainedHostFacts>>,
    resources: Option<Arc<resources::Resources>>,
    symbolic: Option<(
        u128,
        Arc<crate::lowering::symbolic_input::SessionSymbolicMemo>,
    )>,
    /// The define-dependent state of every other (project, defines) variant this session has built, kept so switching back to
    /// a variant resumes its patch base instead of a full compile. Define-independent owners (engine payload, executors, the
    /// directive/expansion/fragment memo, prepared sources) are shared by all variants and never stashed.
    variants: std::collections::BTreeMap<EngineConfiguration, VariantState>,
    /// The active variant's stored link session file (`link_session_store`): its directory and variant key, set by each
    /// request with the disk tier (`restore_link_session`) and written when the session is dropped (`spill_patch_bases`).
    link_store: Option<(std::path::PathBuf, u128)>,
    /// The background writes of the link session (`store_link_session_in_background`).
    link_writer: Arc<LinkWriter>,
    /// The session's query database (doc/incremental_core.md). Shared by every variant: a variant
    /// is another value of the `project` input.
    query_db: Arc<crate::query_db::QueryDb>,
    /// The source texts a hosted analysis request reads (`daemon::hosted_frontend`), revalidated through the watcher. Define
    /// independent, so shared by every variant.
    watched_sources: Arc<crate::watched_sources::WatchedSources>,
}

/// Everything `BuildHost::engine` used to discard when only the project path or the defines changed.
const MAX_STASHED_VARIANTS: usize = 3;
/// Threads a store of a patch base may use for its footprints (the machine is also a desktop).
const SPILL_WORKERS: usize = 2;

struct VariantState {
    parked_at: std::time::Instant,
    engine: Arc<RetainedEngine>,
    procedures: Option<(u128, ProcedureValues)>,
    semantic: Option<dm_tree::frontend::RetainedSemanticTree>,
    maps: Option<(u128, Arc<crate::map_memo::RetainedMaps>)>,
    initializers: Option<(u128, Arc<crate::initializer_policy::InitializerArtifacts>)>,
    startup: Option<(u128, Arc<crate::startup::StartupArtifacts>)>,
    abi: Option<(u128, Arc<crate::driver_facts::AbiArtifacts>)>,
    initializer_fragments: Option<(u128, Arc<crate::initializer_lowering::InitializerFragments>)>,
    initializer_assemblies: Option<(u128, Arc<crate::initializer_lowering::InitializerAssemblies>)>,
    class_projections: Option<(u128, Arc<crate::class_projection::ClassProjections>)>,
    required_types: Option<(u128, Arc<crate::required_types::RequiredTypeArtifacts>)>,
    link_bindings: Option<(u128, Arc<dm_link::RetainedBindings>)>,
    stages: Option<(u128, Arc<crate::stage_reuse::StageProducts>)>,
    generation: Option<(u128, Arc<crate::composition::RetainedGeneration>)>,
    host_facts: Option<Arc<crate::request_runner::runner_facts::RetainedHostFacts>>,
    resources: Option<Arc<resources::Resources>>,
    symbolic: Option<(u128, Arc<crate::lowering::symbolic_input::SessionSymbolicMemo>)>,
}

#[derive(Clone, Eq, Ord, PartialEq, PartialOrd)]
struct EngineConfiguration {
    project: PathBuf,
    defines: BTreeMap<String, String>,
    bootstrap_catalog: bool,
    schema: u128,
}

pub(crate) struct RetainedEngine {
    configuration: EngineConfiguration,
    payload: Arc<engine_payload::EnginePayload>,
}
impl RetainedEngine {
    pub(crate) fn abi_engine_owner(&self) -> Arc<EnginePayload> {
        Arc::clone(&self.payload)
    }
}
impl std::ops::Deref for RetainedEngine {
    type Target = engine_payload::EnginePayload;
    fn deref(&self) -> &Self::Target {
        &self.payload
    }
}

impl Default for BuildHost {
    fn default() -> Self {
        Self {
            #[cfg(feature = "rd-native-compiler")]
            native_revision: None,
            #[cfg(feature = "rd-native-compiler")]
            native_parked: Default::default(),
            session_id: next_session_id(),
            request_local_memo: false,
            query_db: Default::default(),
            watched_sources: Default::default(),
            engine_generation: 0,
            rich_generation: 0,
            procedure_generation: 0,
            procedure_policy_replacements: 0,
            prepared_sources: Some(Arc::new(
                crate::input_snapshot::PreparedInputArtifacts::default(),
            )),
            shared_engines: None,
            shared_executors: None,
            shared_procedure_code: None,
            shared_store: None,
            engine: None,
            executor: None,
            procedures: None,
            memo: Some(memo::ResidentMemo::default()),
            semantic: Some(dm_tree::frontend::RetainedSemanticTree::new()),
            maps: None,
            symbolic: None,
            variants: Default::default(),
            link_store: None,
            link_writer: Default::default(),
            initializers: None,
            startup: None,
            abi: None,
            initializer_fragments: None,
            initializer_assemblies: None,
            class_projections: None,
            required_types: None,
            link_bindings: None,
            stages: None,
            generation: None,
            host_facts: None,
            resources: None,
        }
    }
}
impl BuildHost {
    pub(crate) fn resources(&mut self) -> Option<Arc<resources::Resources>> {
        self.memo.as_ref()?;
        Some(Arc::clone(
            self.resources
                .get_or_insert_with(|| Arc::new(Default::default())),
        ))
    }
    pub(crate) fn retention_status(&self) -> serde_json::Value {
        serde_json::json!({
            "scope": "process_local_diagnostic_only",
            "session": self.session_id,
            "engine_generation": self.engine_generation,
            "rich_generation": self.rich_generation,
            "procedure_generation": self.procedure_generation,
            "procedure_policy_replacements": self.procedure_policy_replacements,
            "enabled": self.retains_artifacts(),
        })
    }
    pub(crate) fn host_facts(
        &mut self,
    ) -> Option<Arc<crate::request_runner::runner_facts::RetainedHostFacts>> {
        self.memo.as_ref()?;
        Some(Arc::clone(
            self.host_facts
                .get_or_insert_with(|| Arc::new(Default::default())),
        ))
    }
    pub fn host_facts_retention_census(&self) -> Option<crate::heap_census::HeapCensusReport> {
        self.host_facts.as_ref().map(|facts| facts.census())
    }
    pub fn prepared_source_retention_census(&self) -> Option<crate::heap_census::HeapCensusReport> {
        self.prepared_sources
            .as_deref()
            .map(crate::heap_census::prepared_input_census)
    }
    pub(crate) fn generation(
        &mut self,
        policy: u128,
    ) -> Option<Arc<crate::composition::RetainedGeneration>> {
        self.memo.as_ref()?;
        if self
            .generation
            .as_ref()
            .is_none_or(|(previous, _)| *previous != policy)
        {
            self.generation = Some((policy, Arc::new(Default::default())));
        }
        Some(Arc::clone(&self.generation.as_ref().unwrap().1))
    }
    /// Diagnostic only: current model/encoded backing, not process-private memory.
    pub fn generation_retention_census(&self) -> Option<crate::heap_census::HeapCensusReport> {
        self.generation.as_ref().map(|(_, generation)| {
            let mut census = crate::heap_census::HeapCensus::new("retained.generation");
            census.composition_generation(generation);
            census.finish()
        })
    }
    /// Keep the lookup owner and its graph claim together. The housekeeping
    /// pass may otherwise prune the engine while the new host waits for RAM,
    /// leaving the leased declarations in an unreachable store.
    pub(crate) fn graph_handoff(&self) -> Option<impl Send + Sync + use<>> {
        let graph = self.semantic.as_ref()?.graph_handoff()?;
        let owner = self.engine.as_ref()?.abi_engine_owner();
        Some((owner, graph))
    }
    pub(crate) fn semantic_state(&self) -> Option<&dm_tree::frontend::RetainedSemanticTree> {
        self.semantic.as_ref()
    }
    pub(crate) fn watched_sources(&self) -> Arc<crate::watched_sources::WatchedSources> {
        Arc::clone(&self.watched_sources)
    }
    pub(crate) fn prepared_sources(
        &self,
    ) -> Option<Arc<crate::input_snapshot::PreparedInputArtifacts>> {
        self.prepared_sources.clone()
    }

    pub(crate) fn with_daemon_owners(
        engines: Arc<EnginePayloads>,
        executors: Arc<ExecutorPools>,
        procedures: Arc<crate::symbolic::shared_procedure_code::SharedProcedureCode>,
        store: Arc<crate::shared_store::SharedStore>,
    ) -> Self {
        let mut host = Self::with_shared_engines(engines);
        host.shared_executors = Some(executors);
        host.shared_procedure_code = Some(procedures);
        if crate::shared_store::records_shared() {
            host.memo = Some(memo::ResidentMemo::sharing(&store.records));
            host.shared_store = Some(store);
        }
        host
    }
    pub(crate) fn with_shared_engines(shared_engines: Arc<EnginePayloads>) -> Self {
        Self {
            shared_engines: Some(shared_engines),
            ..Self::default()
        }
    }
    /// A one-shot compile that restores and leaves the variant's patch base (`request_runner::run_build_keeping_patch_base`):
    /// the memo and generation a patch needs, but none of the owners that only serve a later request of the same process
    /// (prepared inputs, the retained semantic tree), so a whole compile reads and holds what the plain one-shot host does.
    pub fn one_shot_with_patch_base() -> Self {
        Self {
            prepared_sources: None,
            semantic: None,
            request_local_memo: true,
            ..Self::default()
        }
    }
    /// CLI adapter: no resident candidates or memo-record construction without disk.
    pub fn one_shot() -> Self {
        Self {
            #[cfg(feature = "rd-native-compiler")]
            native_revision: None,
            #[cfg(feature = "rd-native-compiler")]
            native_parked: Default::default(),
            session_id: next_session_id(),
            request_local_memo: false,
            query_db: Default::default(),
            watched_sources: Default::default(),
            engine_generation: 0,
            rich_generation: 0,
            procedure_generation: 0,
            procedure_policy_replacements: 0,
            prepared_sources: None,
            shared_engines: None,
            shared_executors: None,
            shared_procedure_code: None,
            shared_store: None,
            engine: None,
            executor: None,
            procedures: None,
            memo: None,
            semantic: None,
            maps: None,
            symbolic: None,
            variants: Default::default(),
            link_store: None,
            link_writer: Default::default(),
            initializers: None,
            startup: None,
            abi: None,
            initializer_fragments: None,
            initializer_assemblies: None,
            class_projections: None,
            required_types: None,
            link_bindings: None,
            stages: None,
            generation: None,
            host_facts: None,
            resources: None,
        }
    }

    /// Explicit diagnostic traversal of the full symbolic store. Shared backing is
    /// counted once; opaque allocator/index overhead remains identified as unknown.
    /// This is not process-private memory and is not run on the lookup hot path.
    pub fn symbolic_retention_stats(&self) -> Option<crate::lowering::SymbolicRetentionStats> {
        self.symbolic
            .as_ref()
            .map(|(_, store)| store.retention_stats())
    }

    /// Explicit diagnostic traversal of exact retained expansion-input owners.
    pub fn expansion_input_retention_census(&self) -> Option<crate::heap_census::HeapCensusReport> {
        self.memo.as_ref().map(memo::ResidentMemo::input_census)
    }

    /// Constant-time retained declaration counters. Unknown payload ownership is
    /// reported explicitly rather than presented as measured retained bytes.
    pub fn declaration_retention_stats(
        &self,
    ) -> Option<dm_tree::frontend::DeclarationRetentionStats> {
        self.semantic
            .as_ref()
            .map(|state| state.declaration_retention_stats())
    }

    /// Constant-time diagnostic counters for structural metadata resolution.
    /// These exclude the separate unchanged-roster path and admit no artifacts.
    pub fn metadata_resolution_stats(
        &self,
    ) -> Option<dm_tree::owner_metadata::MetadataResolutionStats> {
        self.semantic
            .as_ref()
            .map(|state| state.metadata_resolution_stats())
    }

    /// Explicit diagnostic traversal; never performed during artifact lookup.
    pub fn declaration_retention_census(&self) -> Option<crate::heap_census::HeapCensusReport> {
        self.semantic
            .as_ref()
            .map(crate::heap_census::retained_declaration_census)
    }

    /// Explicit diagnostic traversal; never part of compilation or admission.
    pub fn initializer_assembly_retention_census(
        &self,
    ) -> Option<crate::heap_census::HeapCensusReport> {
        self.initializer_assemblies
            .as_ref()
            .map(|(_, store)| crate::heap_census::initializer_assembly_census(store))
    }

    /// Explicit diagnostic owner traversal, outside artifact admission.
    pub fn owner_projection_retention_census(
        &self,
    ) -> Option<crate::heap_census::HeapCensusReport> {
        self.class_projections
            .as_ref()
            .map(|(_, store)| crate::heap_census::owner_projection_census(store))
    }

    /// Startup syntax hits of this host's retained startup store, over its life.
    #[cfg(test)]
    pub(crate) fn startup_hits(&self) -> u64 {
        self.startup.as_ref().map_or(0, |(_, startup)| startup.lifetime_hits())
    }
    /// Existing memo policy pins compiler/schema; engine() separately admits
    /// exact project/defines/bootstrap/engine bytes and clears this state on change.
    /// Moving the disk cache does not invalidate resident semantic values.

    pub(crate) fn query_db(&self) -> &Arc<crate::query_db::QueryDb> {
        &self.query_db
    }
    pub(crate) fn retains_artifacts(&self) -> bool {
        self.memo.is_some()
    }
    /// True when a later request of this host may reuse what this one leaves: a session host, not the one-request host of
    /// an opted-in one-shot compile (`one_shot_with_patch_base`). Only such a host captures the query owners (the
    /// request's resolver, ABI units and startup facts, about 1 GB through composition on the production tree), arms the
    /// file watcher, decodes the stored session record for the next request, and defers its cache batch to a background
    /// flush; the one-request host frees them where the plain one-shot host does and publishes its batch in place.
    pub(crate) fn serves_later_requests(&self) -> bool {
        self.retains_artifacts() && !self.request_local_memo
    }
    /// True when the next edit can take the body-patch path: a retained generation with an installed patch base.
    /// A session that only answered an unchanged-input hit retains artifacts but no patch base.
    pub(crate) fn retains_patch_base(&self) -> bool {
        self.generation.as_ref().is_some_and(|(_, generation)| generation.has_patch_base())
    }
    /// The image the retained patch base describes (None without one): a stored-record hit that would serve a different
    /// image must not leave the base behind (see `request_runner`).
    pub(crate) fn patch_base_image_hash(&self) -> Option<u128> {
        self.generation.as_ref().and_then(|(_, generation)| generation.patch_base_image_hash())
    }
    /// Retain map answers across requests; disk snapshots remain request-local.
    pub(crate) fn map_memo(
        &mut self,
        policy: u128,
        disk: Option<Arc<disk::LazyDisk>>,
        publishable: bool,
    ) -> Option<crate::map_memo::MapMemo> {
        if self.memo.is_none() {
            // The one-shot facade uses the same parse/geometry/output leases,
            // but the owner belongs only to this request. Disk is transport only.
            return Some(crate::map_memo::MapMemo::with_resident_for_request(
                policy,
                Arc::new(crate::map_memo::RetainedMaps::current_revision()),
                disk,
                publishable,
            ));
        }
        if self
            .maps
            .as_ref()
            .is_none_or(|(previous, _)| *previous != policy)
        {
            self.maps = Some((
                policy,
                Arc::new(crate::map_memo::RetainedMaps::current_revision()),
            ));
        }
        Some(crate::map_memo::MapMemo::with_resident_for_request(
            policy,
            Arc::clone(&self.maps.as_ref().unwrap().1),
            disk,
            publishable,
        ))
    }
    /// Before the request's memo (`procedure_memo`): when this host has no link session of `policy` yet, take the
    /// variant's stored one (`link_session_store`), so the first request applies a delta to it instead of adding every
    /// contributor's rows. Any stored session is a sound previous state (the delta accounts for every contributor); a
    /// missing, foreign or damaged file leaves the host as it was. A one-request host keeps no link session.
    pub(crate) fn restore_link_session(&mut self, policy: u128, target: Option<(std::path::PathBuf, u128)>) {
        // A request has arrived: a background write of the link session gives up (`store_link_session_in_background`).
        self.link_writer.requests.fetch_add(1, std::sync::atomic::Ordering::AcqRel);
        self.link_store = target.clone();
        if self.memo.is_none() || self.request_local_memo {
            return;
        }
        if self.link_bindings.as_ref().is_some_and(|(previous, _)| *previous == policy) {
            return;
        }
        let Some((directory, key)) = target else {
            return;
        };
        // Read on a thread of its own: the request's front end, lowering and the rest run meanwhile, and the link joins it
        // when it first uses the session (`RetainedBindings::restoring`).
        let writer = Arc::clone(&self.link_writer);
        let reading = std::thread::Builder::new().name("dmbc-link-restore".into()).spawn(move || {
            let started = std::time::Instant::now();
            match crate::link_session_store::read(&directory, key) {
                Ok(session) => {
                    // No request owns this thread: the line goes to the daemon's log.
                    crate::daemon_eprintln!(
                        "native link session: restored {} contributors in {:.2}s",
                        session.contributor_count(),
                        started.elapsed().as_secs_f64()
                    );
                    // The file holds this very state: nothing to write until a request changes it.
                    *writer.stored.lock().unwrap_or_else(|e| e.into_inner()) = Some((key, session.generation));
                    Some(session)
                }
                Err(error) => {
                    crate::daemon_eprintln!("native link session: none restored ({error})");
                    None
                }
            }
        });
        match reading {
            Ok(reading) => {
                self.link_bindings = Some((policy, Arc::new(dm_link::RetainedBindings::restoring(reading))));
            }
            Err(error) => crate::daemon_eprintln!("native link session: none restored ({error})"),
        }
    }
    /// The link session to store and where, unless this host already stored this very state.
    fn link_session_to_store(&self) -> Option<(std::path::PathBuf, u128, dm_link::session::LinkSession)> {
        let (Some((directory, key)), Some((_, bindings))) = (self.link_store.as_ref(), self.link_bindings.as_ref()) else {
            return None;
        };
        let session = bindings.session_snapshot()?;
        let stored = *self.link_writer.stored.lock().unwrap_or_else(|e| e.into_inner());
        (stored != Some((*key, session.generation))).then(|| (directory.clone(), *key, session))
    }
    /// After the daemon has been idle a while (the housekeeping pass's first idle tier, 30 s, or sooner under memory
    /// pressure): store the active variant's link session in the background, from a snapshot (shard and source handles), so a
    /// daemon that never drops its session cleanly (killed, rebooted, replaced, or degraded under pressure, whose tiers drop
    /// the session unstored) still leaves a recent one. The write is a deferred flush (`cache_flush::defer`, on a
    /// low-priority thread): the daemon's exit and its cache budget pass wait for it, and no request does (it is keyed by the
    /// variant-spill directory, which no request's cache waits on). It gives up, leaving the previous file, as soon as a
    /// request arrives (`restore_link_session` counts it); the file is replaced atomically. Nothing is written when the
    /// session is the one this host stored last.
    pub(crate) fn store_link_session_in_background(&self) {
        let Some((directory, key, session)) = self.link_session_to_store() else {
            return;
        };
        // Each idle tier asks again: one write at a time (a later tier finds this one in flight).
        if crate::cache_flush::in_flight(&directory) {
            return;
        }
        let writer = Arc::clone(&self.link_writer);
        let since = writer.requests.load(std::sync::atomic::Ordering::Acquire);
        crate::cache_flush::defer(directory.clone(), "link session", move || {
            crate::frontend_tree_disk::lower_current_thread();
            let stop = || writer.requests.load(std::sync::atomic::Ordering::Acquire) != since;
            let written = crate::link_session_store::write(&directory, key, &session, &stop)
                .map_err(|error| format!("link session not stored after idle: {error}"))?;
            *writer.stored.lock().unwrap_or_else(|e| e.into_inner()) = Some((key, session.generation));
            let evicted = crate::variant_spill::evict(&directory, None);
            Ok(format!(
                "link session stored after idle: {} keys, {} contributors, {:.1} MB{}{}",
                written.keys,
                written.contributors,
                written.bytes as f64 / 1e6,
                if evicted.is_empty() { "" } else { "; " },
                evicted
            ))
        });
    }
    /// Store the active variant's link session (`link_session_store`), before the session would be dropped.
    fn store_link_session(&self) {
        let Some((directory, key, session)) = self.link_session_to_store() else {
            return;
        };
        let (directory, key) = (&directory, &key);
        let message = match crate::link_session_store::write(directory, *key, &session, &|| false) {
            Ok(written) => {
                *self.link_writer.stored.lock().unwrap_or_else(|e| e.into_inner()) = Some((*key, session.generation));
                let evicted = crate::variant_spill::evict(directory, None);
                format!(
                    "stored {} keys, {} contributors, {:.1} MB in {:.2}s{}{}",
                    written.keys,
                    written.contributors,
                    written.bytes as f64 / 1e6,
                    written.seconds,
                    if evicted.is_empty() { "" } else { "; " },
                    evicted
                )
            }
            Err(error) => format!("not stored: {error}"),
        };
        crate::daemon_eprintln!("native link session: {message}");
    }
    /// `facts_policy` keys the caches whose content does not depend on `DEBUG` (`ProcedureMemo::facts_policy`): the
    /// initializer transport, whose lowered code always carries debug ops (stripped at link without `DEBUG`).
    pub(crate) fn procedure_memo(
        &mut self,
        policy: u128,
        facts_policy: u128,
        disk: Option<Arc<disk::LazyDisk>>,
        publishable: bool,
    ) -> Option<crate::lowering_memo::ProcedureMemo> {
        if self.memo.is_none() {
            return Some(initializers::one_shot(
                policy,
                facts_policy,
                disk,
                publishable,
                self.engine.as_ref(),
            ));
        }
        if self
            .procedures
            .as_ref()
            .is_none_or(|(previous, _)| *previous != policy)
        {
            self.procedure_generation = self.procedure_generation.saturating_add(1);
            if self.procedures.is_some() {
                self.procedure_policy_replacements =
                    self.procedure_policy_replacements.saturating_add(1);
            }
            self.procedures = Some((
                policy,
                Arc::new(crate::lowering_memo::RetainedProcedures::default()),
            ));
        }
        if self
            .symbolic
            .as_ref()
            .is_none_or(|(previous, _)| *previous != policy)
        {
            let symbolic = self.shared_procedure_code.as_ref().map_or_else(
                crate::lowering::symbolic_input::SessionSymbolicMemo::current_revision,
                |owner| {
                    crate::lowering::symbolic_input::SessionSymbolicMemo::with_shared_code(owner)
                },
            );
            self.symbolic = Some((policy, Arc::new(symbolic.with_query_db(&self.query_db))));
        }
        if self
            .initializers
            .as_ref()
            .is_none_or(|(previous, _)| *previous != policy)
        {
            self.initializers = Some((
                policy,
                Arc::new(
                    crate::initializer_policy::InitializerArtifacts::default()
                        .with_query_db(&self.query_db),
                ),
            ));
        }
        // One dependency index per request, shared by lowering, ABI and initializer replays.
        let dep_index = disk
            .as_ref()
            .filter(|_| crate::dep_index::enabled())
            .map(|disk| Arc::new(crate::dep_index::DepIndex::new(Arc::clone(disk), policy)));
        let abi_disk = disk.clone();
        // One transport per request for both initializer stores, as the one-shot facade builds it.
        let initializer_disk = disk.clone().map(|disk| {
            crate::initializer_lowering::disk::Transport::new(
                disk,
                self.engine.as_ref().map(|engine| engine.abi_engine_owner()),
                facts_policy,
                publishable,
                dep_index.clone(),
            )
        });
        let mut memo = crate::lowering_memo::ProcedureMemo::with_resident_for_request(
            policy,
            Arc::clone(&self.procedures.as_ref().unwrap().1),
            disk,
            publishable,
        );
        if self.request_local_memo {
            memo.set_disk_only();
        }
        memo.share_dep_index(dep_index.clone());
        if self.request_local_memo {
            // A host that serves one request keeps no symbolic units for a later one: it proves its answers through the
            // session's table, as the one-shot facade does through its own (`runner_host_initializers::one_shot`). Building
            // the symbolic units added 4.4 s CPU to procedure lowering, about 12 s per whole compile in all, and 1.8 GB of
            // peak private (traced, 2026-11-28).
            memo.answers = Some(Arc::clone(&self.query_db));
        } else {
            memo.symbolic = Some(self.symbolic.as_ref().unwrap().1.for_request(publishable));
        }
        memo.initializers = Some(
            self.initializers
                .as_ref()
                .unwrap()
                .1
                .for_request(publishable),
        );
        if self
            .startup
            .as_ref()
            .is_none_or(|(previous, _)| *previous != policy)
        {
            self.startup = Some((policy, Arc::new(Default::default())));
        }
        memo.startup = Some(self.startup.as_ref().unwrap().1.for_request(publishable));
        if self
            .abi
            .as_ref()
            .is_none_or(|(previous, _)| *previous != policy)
        {
            let artifacts = self.engine.as_ref().map_or_else(
                crate::driver_facts::AbiArtifacts::default,
                |engine| {
                    crate::driver_facts::AbiArtifacts::with_engine_owner(engine.abi_engine_owner())
                },
            );
            self.abi = Some((policy, Arc::new(artifacts.with_query_db(&self.query_db))));
        }
        memo.abi = Some(Arc::clone(&self.abi.as_ref().unwrap().1));
        // The retained ABI store reads and stages per-unit rows through this request's disk snapshot, so a
        // fresh session (restart, eviction, another worktree) does not recompute every unit's ABI.
        if let (Some(disk), Some(abi)) = (abi_disk, &memo.abi) {
            memo.abi_disk = abi.attach_disk(disk, policy, dep_index);
        }
        if self
            .initializer_fragments
            .as_ref()
            .is_none_or(|(previous, _)| *previous != policy)
        {
            self.initializer_fragments = Some((policy, Arc::new(Default::default())));
        }
        memo.initializer_fragments = Some(
            self.initializer_fragments
                .as_ref()
                .unwrap()
                .1
                .for_request_with_disk(publishable, initializer_disk.clone()),
        );
        if self
            .initializer_assemblies
            .as_ref()
            .is_none_or(|(previous, _)| *previous != policy)
        {
            self.initializer_assemblies = Some((policy, Arc::new(Default::default())));
        }
        memo.initializer_assemblies = Some(
            self.initializer_assemblies
                .as_ref()
                .unwrap()
                .1
                .for_request_with_disk(publishable, initializer_disk),
        );
        if self
            .class_projections
            .as_ref()
            .is_none_or(|(previous, _)| *previous != policy)
        {
            self.class_projections = Some((policy, Arc::new(Default::default())));
        }
        memo.class_projections = Some(Arc::new(
            self.class_projections
                .as_ref()
                .unwrap()
                .1
                .with_request(publishable)
                .with_answers(Some(Arc::clone(&self.query_db))),
        ));
        if self
            .required_types
            .as_ref()
            .is_none_or(|(previous, _)| *previous != policy)
        {
            self.required_types = Some((policy, Arc::new(Default::default())));
        }
        memo.required_types = Some(
            self.required_types
                .as_ref()
                .unwrap()
                .1
                .for_request(publishable),
        );
        if self
            .link_bindings
            .as_ref()
            .is_none_or(|(previous, _)| *previous != policy)
        {
            self.link_bindings = Some((policy, Arc::new(Default::default())));
        }
        memo.link_bindings = Some(self.link_bindings.as_ref().unwrap().1.for_request(publishable));
        if self
            .stages
            .as_ref()
            .is_none_or(|(previous, _)| *previous != policy)
        {
            self.stages = Some((policy, Arc::new(Default::default())));
        }
        memo.stages = Some(self.stages.as_ref().unwrap().1.for_request(publishable));
        if self.request_local_memo {
            // Resident-only stores (no disk tier) serve a later request of the same host and nothing in this one: a
            // one-request host goes without them, as the plain one-shot facade does (`initializers::one_shot`), instead of
            // holding every class projection, required-type roster, link binding and stage result to the end of the build.
            memo.class_projections = None;
            memo.required_types = None;
            memo.link_bindings = None;
            memo.stages = None;
            self.class_projections = None;
            self.required_types = None;
            self.link_bindings = None;
            self.stages = None;
        }
        Some(memo)
    }

    pub(crate) fn prune_foreign_callable_index(&self) {
        if let Some((_, startup)) = &self.startup {
            startup.retain_callable_tree(
                self.semantic
                    .as_ref()
                    .and_then(|state| state.snapshot_tree()),
            );
        }
    }
    /// A fresh session memo: its own expansion admissions over the daemon-wide records (kept for other sessions).
    fn reset_memo(&mut self) {
        if let Some(memo) = self.memo.take() {
            self.memo = Some(memo.released());
        }
    }
    pub(crate) fn clear_regions(&mut self) {
        if let Some((_, startup)) = &self.startup {
            startup.clear_callable_index();
        }
        self.reset_memo();
        if self.semantic.is_some() {
            self.semantic = Some(dm_tree::frontend::RetainedSemanticTree::new());
        }
    }

    #[cfg(test)]
    pub(crate) fn expansion_memo<'a>(
        &'a self,
        disk: Option<&'a dyn dm_preprocess::regions::ExpansionMemo>,
    ) -> Option<impl dm_preprocess::regions::ExpansionMemo + 'a> {
        match &self.memo {
            Some(resident) => Some(resident.with_disk(disk)),
            None => disk.map(memo::MemoView::disk_only),
        }
    }

    pub(crate) fn execution<'a>(
        &'a mut self,
        workers: usize,
        disk: Option<&'a dyn dm_preprocess::regions::ExpansionMemo>,
    ) -> Result<HostParts<'a>, Box<dyn std::error::Error>> {
        let execution = if let Some(shared) = &self.shared_executors {
            HostExecution::Leased(shared.checkout(workers)?)
        } else if self.memo.is_some() {
            if self
                .executor
                .as_ref()
                .is_some_and(|pool| pool.workers() != workers.max(1))
            {
                drop(self.executor.take());
            }
            if self.executor.is_none() {
                self.executor = Some(dm_exec::BuildExecutor::new_unbound(workers)?);
            }
            HostExecution::Retained(self.executor.as_mut().expect("retained pool"))
        } else {
            HostExecution::OneShot(dm_exec::BuildExecutor::new(workers)?)
        };
        // A one-request host keeps no expansion inputs for a later request: it reads the disk records as the plain
        // one-shot host does (the resident admissions held about 0.2 GB through the build).
        let memo = match &self.memo {
            Some(resident) if !self.request_local_memo => Some(resident.with_disk(disk)),
            _ => disk.map(memo::MemoView::disk_only),
        };
        Ok((memo, execution, self.semantic.as_mut()))
    }

    /// Leave the current variant (stash its define-dependent state) and enter `configuration` (restore it, or start it empty on the
    /// shared engine payload). Never touches the define-independent owners.
    fn switch_variant(&mut self, configuration: EngineConfiguration) -> Arc<RetainedEngine> {
        let leaving = self.engine.take().expect("a retained engine is being left");
        let semantic_enabled = self.semantic.is_some();
        let stash = VariantState {
            parked_at: std::time::Instant::now(),
            engine: Arc::clone(&leaving),
            procedures: self.procedures.take(),
            semantic: self.semantic.take(),
            maps: self.maps.take(),
            initializers: self.initializers.take(),
            startup: self.startup.take(),
            abi: self.abi.take(),
            initializer_fragments: self.initializer_fragments.take(),
            initializer_assemblies: self.initializer_assemblies.take(),
            class_projections: self.class_projections.take(),
            required_types: self.required_types.take(),
            link_bindings: self.link_bindings.take(),
            stages: self.stages.take(),
            generation: self.generation.take(),
            host_facts: self.host_facts.take(),
            resources: self.resources.take(),
            symbolic: self.symbolic.take(),
        };
        self.variants.insert(leaving.configuration.clone(), stash);
        // A bounded number of variants stay: the session is "this tree under a few define sets" (production, test, bench).
        // The variant being entered leaves the stash below, so it is never the one dropped here.
        while self.variants.len() > MAX_STASHED_VARIANTS + usize::from(self.variants.contains_key(&configuration)) {
            if !self.release_oldest_variant(Some(&configuration)) {
                break;
            }
        }
        let retained = if let Some(state) = self.variants.remove(&configuration) {
            let engine = Arc::clone(&state.engine);
            self.procedures = state.procedures;
            self.semantic = state.semantic;
            self.maps = state.maps;
            self.initializers = state.initializers;
            self.startup = state.startup;
            self.abi = state.abi;
            self.initializer_fragments = state.initializer_fragments;
            self.initializer_assemblies = state.initializer_assemblies;
            self.class_projections = state.class_projections;
            self.required_types = state.required_types;
            self.link_bindings = state.link_bindings;
            self.stages = state.stages;
            self.generation = state.generation;
            self.host_facts = state.host_facts;
            self.resources = state.resources;
            self.symbolic = state.symbolic;
            engine
        } else {
            let retained = Arc::new(RetainedEngine {
                configuration,
                payload: Arc::clone(&leaving.payload),
            });
            if semantic_enabled {
                // Not seeded from the left variant's frontend: measured, that adopted 4660 subtrees of the test world
                // but cost more (rebased environments, +0.14 GB; frontend 7.4 s against 6.0 s) than the disk expansion
                // memo already saves (doc/incremental_core.md, step 5).
                self.semantic = Some(dm_tree::frontend::RetainedSemanticTree::with_shared_normalized(Arc::clone(
                    &retained.payload.normalized,
                )));
            }
            retained
        };
        self.engine_generation = self.engine_generation.saturating_add(1);
        self.rich_generation = self.rich_generation.saturating_add(1);
        self.engine = Some(Arc::clone(&retained));
        retained
    }
    /// Spill the least recently parked variant, keeping the current edit resident.
    pub(crate) fn release_cold_variant(&mut self) -> bool {
        #[cfg(feature = "rd-native-compiler")]
        if self.native_parked.pop_back().is_some() {
            return true;
        }
        self.release_oldest_variant(None)
    }

    fn release_oldest_variant(&mut self, except: Option<&EngineConfiguration>) -> bool {
        let Some(key) = self.variants.iter()
            .filter(|(key, _)| Some(*key) != except)
            .min_by_key(|(_, state)| state.parked_at)
            .map(|(key, _)| key.clone()) else { return false };
        let state = self.variants.remove(&key).expect("chosen stashed variant");
        Self::spill_generation(state.generation.as_ref());
        true
    }

    pub(crate) fn stashed_variants(&self) -> usize {
        let count = self.variants.len();
        #[cfg(feature = "rd-native-compiler")]
        let count = count + self.native_parked.len();
        count
    }
    /// Drop every stashed variant (their state is recomputable, and each one's patch base is stored first so the next
    /// compile of that variant patches). Returns how many were dropped.
    pub(crate) fn release_stashed_variants(&mut self) -> usize {
        self.spill_stashed_patch_bases();
        let dropped = self.stashed_variants();
        #[cfg(feature = "rd-native-compiler")]
        self.native_parked.clear();
        self.variants.clear();
        dropped
    }
    /// Store one generation's patch base (`variant_spill`), for a state about to be dropped.
    fn spill_generation(generation: Option<&(u128, Arc<crate::composition::RetainedGeneration>)>) {
        if let Some((_, generation)) = generation {
            generation.spill_patch_base(SPILL_WORKERS);
        }
    }
    fn spill_stashed_patch_bases(&self) {
        for state in self.variants.values() {
            Self::spill_generation(state.generation.as_ref());
        }
    }
    /// After a successful build: when it was a whole-program compile (not a hit or a patch), store the active variant's patch
    /// base (`RetainedGeneration::spill_patch_base_after_whole_compile`).
    pub(crate) fn spill_patch_base_after_whole_compile(&self, taken: Option<crate::compile_stats::PathTaken>) {
        if matches!(
            taken,
            Some(crate::compile_stats::PathTaken::Hit | crate::compile_stats::PathTaken::Patch)
        ) {
            return;
        }
        if let Some((_, generation)) = self.generation.as_ref() {
            generation.spill_patch_base_after_whole_compile(SPILL_WORKERS);
        }
    }
    /// An incoming build needs this session's space. The optional link cache
    /// can be written from the same bounded snapshot used by idle housekeeping.
    /// Do not retain even that snapshot in a memory emergency.
    pub(crate) fn spill_for_admission(&self, emergency: bool) {
        if !emergency {
            self.store_link_session_in_background();
        }
        Self::spill_generation(self.generation.as_ref());
        self.spill_stashed_patch_bases();
    }
    /// Store the patch base of the active variant and of every stashed one, before the session or its compiler artifacts
    /// are released. A base already stored is not written again.
    pub(crate) fn spill_patch_bases(&self) {
        self.store_link_session();
        Self::spill_generation(self.generation.as_ref());
        self.spill_stashed_patch_bases();
    }

    pub(crate) fn engine(
        &mut self,
        project: PathBuf,
        defines: BTreeMap<String, String>,
        bootstrap_catalog: bool,
        bytes: Vec<u8>,
    ) -> Result<Arc<RetainedEngine>, String> {
        let configuration = EngineConfiguration {
            project,
            defines,
            bootstrap_catalog,
            schema: 1,
        };
        if let Some(retained) = &self.engine {
            // A digest is never sufficient admission for this retained owner.
            if retained.configuration == configuration && retained.bytes.as_ref() == bytes {
                return Ok(Arc::clone(retained));
            }
            // Same engine bytes, bootstrap and schema, a different project path or define set: this is a variant switch, not a
            // new compiler. The define-independent owners stay; the define-dependent state of the variant being left is kept
            // under its configuration, and the target variant's own state (patch base included) is brought back if this
            // session has built it before.
            if retained.bytes.as_ref() == bytes
                && retained.configuration.bootstrap_catalog == configuration.bootstrap_catalog
                && retained.configuration.schema == configuration.schema
            {
                return Ok(self.switch_variant(configuration));
            }
        }
        self.variants.clear();
        let payload = if let Some(shared) = &self.shared_engines {
            shared.capture(
                bytes,
                configuration.schema,
                bootstrap_catalog,
                crate::daemon::compiler_identity().map_err(|error| error.to_string())?,
            )?
        } else {
            engine_payload::EnginePayload::capture(
                bytes,
                configuration.schema,
                bootstrap_catalog,
                0,
            )?
        };
        let retained = Arc::new(RetainedEngine {
            configuration,
            payload,
        });
        self.reset_memo();
        self.engine_generation = self.engine_generation.saturating_add(1);
        self.rich_generation = self.rich_generation.saturating_add(1);
        self.procedures = None;
        self.symbolic = None;
        self.initializers = None;
        self.startup = None;
        self.abi = None;
        self.initializer_fragments = None;
        self.initializer_assemblies = None;
        self.class_projections = None;
        self.required_types = None;
        self.link_bindings = None;
        self.stages = None;
        self.generation = None;
        self.host_facts = None;
        self.resources = None;
        self.maps = None;
        if self.semantic.is_some() {
            self.semantic = Some(
                dm_tree::frontend::RetainedSemanticTree::with_shared_normalized(Arc::clone(
                    &retained.payload.normalized,
                )),
            );
        }
        self.engine = Some(Arc::clone(&retained));
        Ok(retained)
    }
}

pub(crate) enum HostExecution<'a> {
    Leased(executor_pool::ExecutorLease),
    OneShot(dm_exec::BuildExecutor),
    Retained(&'a mut dm_exec::BuildExecutor),
}
impl HostExecution<'_> {
    pub(crate) fn run<R>(
        self,
        operation: impl FnOnce(&dm_exec::BuildExecutor) -> R,
    ) -> Result<R, dm_exec::RequestError> {
        let control = crate::daemon::control::WorkerContext::capture();
        let enter = || -> Result<_, String> { Ok(control.as_ref().map(|context| context.enter())) };
        match self {
            Self::Leased(mut lease) => {
                let request = dm_profile::RequestContext::capture();
                lease
                    .executor()
                    .with_request_context(request.as_ref(), enter, operation)
            }
            Self::OneShot(mut executor) => executor.with_request_context(None, enter, operation),
            Self::Retained(executor) => {
                let request = dm_profile::RequestContext::capture();
                executor.with_request_context(request.as_ref(), enter, operation)
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Mutex;
    fn capture(host: &mut BuildHost, defines: BTreeMap<String, String>) -> Arc<RetainedEngine> {
        host.engine(
            PathBuf::from("E:/fixture/world.dme"),
            defines,
            true,
            include_bytes!("../../../fixtures/native_template.bin").to_vec(),
        )
        .unwrap()
    }
    #[test]
    fn daemon_hosts_share_engine_payload_but_keep_configuration_and_state_separate() {
        let shared = Arc::new(EnginePayloads::default());
        let mut a = BuildHost::with_shared_engines(Arc::clone(&shared));
        let mut b = BuildHost::with_shared_engines(shared);
        let first = capture(&mut a, BTreeMap::new());
        let second = b
            .engine(
                PathBuf::from("E:/fixture/other-worktree/world.dme"),
                BTreeMap::from([("LOCAL_DEFINE".into(), "1".into())]),
                true,
                include_bytes!("../../../fixtures/native_template.bin").to_vec(),
            )
            .unwrap();
        assert!(!Arc::ptr_eq(&first, &second));
        assert!(Arc::ptr_eq(&first.payload, &second.payload));
        assert_ne!(first.configuration.project, second.configuration.project);
        let a_memo = a.procedure_memo(1, 1, None, true).unwrap();
        let b_memo = b.procedure_memo(1, 1, None, true).unwrap();
        assert!(!Arc::ptr_eq(&a_memo.values, &b_memo.values));
    }
    #[test]
    fn pressure_spills_one_old_variant_and_preserves_the_active_and_recent_variants() {
        let mut host = BuildHost::with_shared_engines(Arc::new(EnginePayloads::default()));
        let defines = |name: &str| BTreeMap::from([(name.to_string(), "1".to_string())]);
        let old = capture(&mut host, defines("Z_OLD"));
        let recent = capture(&mut host, defines("A_RECENT"));
        let current = capture(&mut host, defines("LIVE"));
        host.variants.get_mut(&old.configuration).unwrap().parked_at -= std::time::Duration::from_secs(1);
        assert!(host.release_cold_variant());
        assert_eq!(host.stashed_variants(), 1);
        assert!(Arc::ptr_eq(&current, &capture(&mut host, defines("LIVE"))));
        assert!(Arc::ptr_eq(&recent, &capture(&mut host, defines("A_RECENT"))));
        assert!(!Arc::ptr_eq(&old, &capture(&mut host, defines("Z_OLD"))));
    }

    #[test]
    fn a_variant_switch_keeps_each_variants_state_and_shares_the_engine_payload() {
        let mut host = BuildHost::with_shared_engines(Arc::new(EnginePayloads::default()));
        let testing = || BTreeMap::from([("CITESTING".to_string(), "1".to_string())]);
        let production = capture(&mut host, BTreeMap::new());
        let maps = |policy| Some((policy, Arc::new(crate::map_memo::RetainedMaps::current_revision())));
        host.maps = maps(7);
        // The test define set is another variant of the same session: its own empty state, the same engine payload.
        let test = capture(&mut host, testing());
        assert!(!Arc::ptr_eq(&production, &test));
        assert!(Arc::ptr_eq(&production.payload, &test.payload));
        assert!(host.maps.is_none(), "a new variant starts with no define-dependent state");
        assert!(host.semantic.is_some());
        host.maps = maps(9);
        // Switching back resumes production's state (its patch base lives there), not a fresh one.
        let back = capture(&mut host, BTreeMap::new());
        assert!(Arc::ptr_eq(&back, &production));
        assert_eq!(host.maps.as_ref().map(|(policy, _)| *policy), Some(7));
        let again = capture(&mut host, testing());
        assert!(Arc::ptr_eq(&again, &test));
        assert_eq!(host.maps.as_ref().map(|(policy, _)| *policy), Some(9));
        // Stashed variants are recomputable and go first under pressure.
        assert_eq!(host.release_stashed_variants(), 1);
        let cold = capture(&mut host, BTreeMap::new());
        assert!(!Arc::ptr_eq(&cold, &production));
        assert!(host.maps.is_none());
    }
    fn worker_ids(
        executor: &dm_exec::BuildExecutor,
    ) -> std::collections::HashSet<std::thread::ThreadId> {
        let barrier = std::sync::Barrier::new(executor.workers());
        let ids = Mutex::new(std::collections::HashSet::new());
        executor.scope(|scope| {
            for _ in 0..executor.workers() {
                let barrier = &barrier;
                let ids = &ids;
                scope.spawn(move |_| {
                    ids.lock().unwrap().insert(std::thread::current().id());
                    barrier.wait();
                });
            }
        });
        ids.into_inner().unwrap()
    }
    #[test]
    fn six_daemon_hosts_share_one_returned_pool_without_retaining_host_pools() {
        let engines = Arc::new(EnginePayloads::default());
        let pools = Arc::new(ExecutorPools::default());
        let mut hosts = (0..6)
            .map(|_| {
                BuildHost::with_daemon_owners(
                    Arc::clone(&engines),
                    Arc::clone(&pools),
                    Arc::new(Default::default()),
                    Arc::new(Default::default()),
                )
            })
            .collect::<Vec<_>>();
        let mut prior = None;
        for host in &mut hosts {
            let (_, execution, _) = host.execution(2, None).unwrap();
            let ids = execution.run(worker_ids).unwrap();
            if let Some(prior) = &prior {
                assert_eq!(prior, &ids);
            }
            prior = Some(ids);
            assert!(host.executor.is_none());
            assert_eq!(pools.physical_workers(), 2);
        }
        pools.trim(std::time::Instant::now(), true);
        assert_eq!(pools.physical_workers(), 0);
    }
    #[test]
    fn procedure_facades_share_only_values_and_policy_change_replaces_store() {
        let mut host = BuildHost::default();
        let first = host.procedure_memo(1, 1, None, true).unwrap();
        first
            .counts
            .resident_hits
            .store(7, std::sync::atomic::Ordering::Relaxed);
        let second = host.procedure_memo(1, 1, None, true).unwrap();
        assert!(Arc::ptr_eq(&first.values, &second.values));
        assert_eq!(
            second
                .counts
                .resident_hits
                .load(std::sync::atomic::Ordering::Relaxed),
            0
        );
        let changed = host.procedure_memo(2, 2, None, true).unwrap();
        assert!(!Arc::ptr_eq(&first.values, &changed.values));
        let mut one_shot = BuildHost::one_shot();
        let request = one_shot.procedure_memo(1, 1, None, true).unwrap();
        assert!(request.initializer_fragments.is_some());
        assert!(request.initializer_assemblies.is_some());
        assert!(one_shot.procedures.is_none());
        assert!(one_shot.initializer_fragments.is_none());
    }
    #[test]
    fn retained_requests_reuse_physical_workers_and_count_switch_replaces_them() {
        let mut host = BuildHost::default();
        assert!(host.executor.is_none());
        let (_, execution, _) = host.execution(2, None).unwrap();
        let first = execution.run(worker_ids).unwrap();
        assert_eq!(first.len(), 2);
        let (_, execution, _) = host.execution(2, None).unwrap();
        let second = execution.run(worker_ids).unwrap();
        assert_eq!(first, second);
        let (_, execution, _) = host.execution(1, None).unwrap();
        let changed = execution.run(worker_ids).unwrap();
        assert_eq!(changed.len(), 1);
        assert!(first.is_disjoint(&changed));
    }
    #[test]
    fn retained_request_panic_unbinds_before_next_request() {
        let mut host = BuildHost::default();
        let failure = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            let (_, execution, _) = host.execution(1, None).unwrap();
            let _ = execution.run(|executor| {
                executor.scope(|scope| scope.spawn(|_| panic!("scoped request failure")))
            });
        }));
        assert!(failure.is_err());
        let (_, execution, _) = host.execution(1, None).unwrap();
        assert_eq!(execution.run(worker_ids).unwrap().len(), 1);
    }
    #[test]
    fn one_shot_without_disk_has_no_expansion_memo_or_retained_procedure_owner() {
        let mut host = BuildHost::one_shot();
        assert!(host.expansion_memo(None).is_none());
        let no_engine = host.procedure_memo(1, 1, None, true).unwrap();
        assert!(no_engine.abi.as_ref().unwrap().engine_owner().is_none());
        let engine = capture(&mut host, BTreeMap::new());
        let request = host.procedure_memo(1, 1, None, true).unwrap();
        let abi = request.abi.as_ref().unwrap();
        assert!(Arc::ptr_eq(
            abi.engine_owner().unwrap(),
            &engine.abi_engine_owner(),
        ));
        let next_request = host.procedure_memo(1, 1, None, true).unwrap();
        assert!(!Arc::ptr_eq(abi, next_request.abi.as_ref().unwrap()));
        assert!(Arc::ptr_eq(
            abi.engine_owner().unwrap(),
            next_request.abi.as_ref().unwrap().engine_owner().unwrap(),
        ));
        assert!(host.abi.is_none(), "one-shot ABI owner belongs to the request");
        assert!(request.initializer_fragments.is_some());
        assert!(request.initializer_assemblies.is_some());
        assert!(host.procedures.is_none());
        assert!(host.expansion_memo(None).is_none());
        host.clear_regions();
        assert!(host.expansion_memo(None).is_none());
        assert!(BuildHost::default().expansion_memo(None).is_some());
    }
    #[test]
    fn maps_retain_one_policy_owner_without_retaining_request_disk_snapshots() {
        let mut host = BuildHost::default();
        capture(&mut host, BTreeMap::new());
        assert!(host.map_memo(1, None, true).is_some());
        let first = Arc::clone(&host.maps.as_ref().unwrap().1);
        assert!(host.map_memo(1, None, true).is_some());
        assert!(Arc::ptr_eq(&first, &host.maps.as_ref().unwrap().1));
        assert!(host.map_memo(2, None, true).is_some());
        assert!(!Arc::ptr_eq(&first, &host.maps.as_ref().unwrap().1));
        capture(&mut host, BTreeMap::from([("MODE".into(), "1".into())]));
        assert!(host.maps.is_none());
        let mut one_shot = BuildHost::one_shot();
        assert!(one_shot.map_memo(1, None, true).is_some());
        assert!(one_shot.maps.is_none(), "map ownership is request-local");
    }
    #[test]
    fn map_analysis_does_not_supersede_pending_build_publication() {
        let mut host = BuildHost::default();
        let build = host.map_memo(1, None, true).unwrap();
        let analysis = host.map_memo(1, None, false).unwrap();
        assert!(!analysis.publish_successful());
        assert!(build.publish_successful());
        assert!(!build.publish_successful());
    }
    #[test]
    fn exact_configuration_reuses_owner_and_request_overlay_is_independent() {
        let mut host = BuildHost::default();
        let first = capture(&mut host, BTreeMap::new());
        assert!(first.links.lock().unwrap().is_none());
        let mut overlay = first.link_overlay().unwrap();
        let expected_entries = overlay.inventory.entries.len();
        let expected_references = overlay.references.references.len();
        assert!(expected_entries > 0);
        overlay.inventory.entries.clear();
        overlay.references.references.clear();
        let second = capture(&mut host, BTreeMap::new());
        assert!(Arc::ptr_eq(&first, &second));
        assert!(std::ptr::eq(first.frontend_seed(), second.frontend_seed()));
        assert_eq!(second.frontend_seed().identity, second.snapshot.identity());
        let independent = second.link_overlay().unwrap();
        assert_eq!(independent.inventory.entries.len(), expected_entries);
        assert_eq!(independent.references.references.len(), expected_references);
        let changed = capture(
            &mut host,
            BTreeMap::from([("CITESTING".into(), "1".into())]),
        );
        assert!(!Arc::ptr_eq(&first, &changed));
    }
    #[test]
    fn invalid_changed_engine_does_not_replace_authenticated_owner() {
        let mut host = BuildHost::default();
        let first = capture(&mut host, BTreeMap::new());
        assert!(host
            .engine(
                PathBuf::from("E:/fixture/world.dme"),
                BTreeMap::new(),
                true,
                vec![0]
            )
            .is_err());
        let again = capture(&mut host, BTreeMap::new());
        assert!(Arc::ptr_eq(&first, &again));
    }
    #[test]
    fn generation_is_session_local_policy_scoped_and_reset_by_exact_engine_change() {
        let mut host = BuildHost::default();
        capture(&mut host, BTreeMap::new());
        let first = host.generation(1).unwrap();
        assert!(Arc::ptr_eq(&first, &host.generation(1).unwrap()));
        let changed_policy = host.generation(2).unwrap();
        assert!(!Arc::ptr_eq(&first, &changed_policy));
        capture(
            &mut host,
            BTreeMap::from([("CITESTING".into(), "1".into())]),
        );
        assert!(!Arc::ptr_eq(&changed_policy, &host.generation(2).unwrap()));
        assert!(BuildHost::one_shot().generation(1).is_none());
    }
}

#[cfg(test)]
#[path = "runner_host_callable_tests.rs"]
mod callable_tests;

#[cfg(test)]
#[path = "runner_host_callable_failure_tests.rs"]
mod callable_failure_tests;
/// Diagnostic split of this process's directive memo lookups since the last call.
pub(crate) fn memo_lookups_report() -> String {
    memo::DIRECTIVE_LOOKUPS.report()
}

/// The background writes of a host's link session (`BuildHost::store_link_session_in_background`).
#[derive(Default)]
pub(crate) struct LinkWriter {
    /// Requests this host has started: a write in flight gives up when the count moves.
    requests: std::sync::atomic::AtomicU64,
    /// The variant key and session generation this host last stored (nothing is written twice).
    stored: std::sync::Mutex<Option<(u128, u64)>>,
}
