//! Common captured orchestration over current semantic inputs and shared artifacts.
//! Admission is deliberately bounded by the production composer. A successful
//! return means every declaration was admitted, rather than a partial artifact.
use crate::{
    composition::CompositionError,
    lowering::{AbiPolicy, LoweringConfig, LoweringDiagnostic},
    symbolic::{IntegrationError, ReferenceBindings},
};
use dm_ir::Resolver;
use dm_link::LinkInventory;
use dm_tree::frontend::ColdFrontend;
use std::time::{Duration, Instant};
mod diagnostic_continuation;
mod initializer_factory;
mod prepared;
pub use prepared::{PreparedCold, PreparedComposition};

/// What the general path prepared: the whole program for composition, or an output it built
/// incrementally on the retained one (`crate::retained_output`).
pub enum Prepared {
    Full(PreparedCold),
    Incremental(Box<crate::retained_output::Patched>),
}
impl Prepared {
    /// The whole-program preparation; callers that offer no retained output always get it.
    pub fn into_full(self) -> Result<PreparedCold, ColdError> {
        match self {
            Self::Full(prepared) => Ok(prepared),
            Self::Incremental(_) => Err(ColdError::InitializerInvariant(
                "incremental output without a retained output".into(),
            )),
        }
    }
}

/// One answer table per request, shared by the ABI, initializer and lowering checks. The static
/// resolver versions every answer (declarations, procedure statics, engine catalogs).
pub(crate) fn begin_answers<R: Resolver>(
    memo: Option<&crate::lowering_memo::ProcedureMemo>,
    frontend: &ColdFrontend,
    resolver: &R,
    startup: &crate::startup::CapturedStartup<'_>,
) {
    if let Some(db) = memo.and_then(|memo| memo.query_db()) {
        match startup.resolver(frontend, resolver) {
            Ok(statics) => {
                let world = dm_ir::Resolver::answer_world(&statics);
                crate::daemon_eprintln!(
                    "native answer world: tree={:032x} world={:032x}",
                    frontend.snapshot.tree.declaration_identity(),
                    world.unwrap_or(0)
                );
                db.begin_answers(&frontend.snapshot.tree, world, &|query| statics.resolve(*query));
                // The inventory of procedure statics is the only part of the world a body edit moves.
                db.set_answer_core(dm_ir::Resolver::answer_world(statics.underlying).unwrap_or(0));
                db.set_answer_statics(statics.inventory_digest());
            }
            Err(_) => db.begin_answers(&frontend.snapshot.tree, None, &|query| {
                resolver.resolve(*query)
            }),
        }
    }
}

#[derive(Clone, Copy, Debug)]
pub enum ColdStage {
    StartupCapture,
    AbiPreparation,
    Initializers,
    InitializerClassification,
    InitializerCodegen,
    InitializerFragmentKeys,
    InitializerAssemblyKeys,
    InitializerGroupExecution,
    ProcedureLowering,
    RequiredTypeAdmission,
    SymbolicLinking,
    Composition,
}
pub type ColdMeasurement = crate::stage_measurements::Measurement<ColdStage>;
impl crate::stage_measurements::StageName for ColdStage {
    fn profile_name(self) -> &'static str {
        match self {
            Self::StartupCapture => "cold.startup_capture",
            Self::AbiPreparation => "cold.abi_preparation",
            Self::Initializers => "cold.initializers",
            Self::InitializerClassification => "initializer.classification",
            Self::InitializerCodegen => "initializer.codegen",
            Self::InitializerFragmentKeys => "initializer.fragment_keys",
            Self::InitializerAssemblyKeys => "initializer.assembly_keys",
            Self::InitializerGroupExecution => "initializer.group_execution",
            Self::ProcedureLowering => "cold.procedure_lowering",
            Self::RequiredTypeAdmission => "cold.required_type_admission",
            Self::SymbolicLinking => "cold.symbolic_linking",
            Self::Composition => "cold.composition",
        }
    }
}
pub type ColdObserver<'a> = crate::stage_measurements::Observer<'a, ColdStage>;
type StageMeasurement<'a> = crate::stage_measurements::Scope<'a, ColdStage>;

#[derive(Clone, Copy, Debug, Default)]
pub struct ColdTimings {
    pub abi_preparation: Duration,
    pub lowering: Duration,
    pub initializers: Duration,
    pub symbolic_linking: Duration,
    pub composition: Duration,
    pub total: Duration,
}

pub struct ColdOutput {
    pub dmb: byond_dmb::dmb::EncodedDmb,
    pub timings: ColdTimings,
    pub warnings: Vec<crate::initializer_policy::warnings::InitializerWarning>,
    /// Owned exact startup stage output, available to resident hosts.
    pub startup: Option<std::sync::Arc<crate::startup::StartupFacts>>,
}
#[derive(Debug)]
pub enum ColdError {
    EngineMismatch,
    AbiPreparation(String),
    Lowering(Vec<LoweringDiagnostic>),
    NonAuthoritativeAbi,
    Linking(IntegrationError),
    Composition(CompositionError),
    Initializer(String),
    InitializerInvariant(String),
    Projection(crate::class_projection::ProjectionError),
    RuntimeTypeValues(crate::class_projection::ProjectionError),
}
fn initializer_lowering_error(
    error: crate::initializer_diagnostics::InitializerLoweringError,
) -> ColdError {
    use crate::initializer_diagnostics::InitializerLoweringError as E;
    match error {
        E::Diagnostics(diagnostics) => ColdError::Lowering(diagnostics),
        E::Invariant(message) => ColdError::InitializerInvariant(message),
        E::Unsupported(message) => ColdError::Initializer(message),
    }
}
/// Captured declaration/initializer policy for the production class path.
/// Link inventory remains explicit; no observable table order is guessed here.
pub struct CapturedDeclarationInputs<'a> {
    pub initializers: &'a dyn crate::initializer_policy::CapturedInitializerEvaluator,
    pub type_values: &'a dyn crate::class_projection::TypeValuePolicy,
    pub resource_search_context: Option<u128>,
    /// Complete observable order of fresh source types; excludes retained,
    /// root and world entries. Discovery must capture this order explicitly.
    pub source_type_order: &'a [dm_ir::SymbolId],
    pub source_allocation_roster:
        Option<&'a std::sync::Arc<crate::type_creation_order::AllocationRoster>>,
}
/// The requested executable representation is independent of cache policy.
/// Native pages take symbolic inputs directly, with no DMB procedure images.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Backend {
    Compatibility,
    NativePages,
}

pub struct CapturedLinkInputs<'a> {
    /// Same pinned bytes used to seed the declaration model.
    pub engine_bytes: &'a [u8],
    pub engine: &'a crate::engine::EngineSnapshot,
    pub references: &'a ReferenceBindings,
    pub inventory: LinkInventory,
}
/// The caller captures source/resources and engine facts before this function.
/// No filesystem, durable item store or historical mutable bindings are read.
/// Resource encoding/publication are subsequent stages and excluded from these
/// timings; these are not end-to-end compiler benchmark figures.
/// One captured cold path for declarations, ordinary/helper procedures and
/// classified initializer artifacts. The same shared freezer/writer publishes
/// their exact table assignment together; unsupported facts fail the whole run.
pub fn compile_captured_classified_program<R: Resolver, P: AbiPolicy>(
    frontend: &ColdFrontend,
    resolver: &R,
    policy: &P,
    links: CapturedLinkInputs<'_>,
    declarations: CapturedDeclarationInputs<'_>,
    config: LoweringConfig,
) -> Result<ColdOutput, ColdError> {
    compile_captured_classified_with_stage(
        frontend,
        resolver,
        policy,
        links,
        declarations,
        config,
        Vec::new(),
        None,
    )
}

/// Production pinned ABI preparation and cold output in one coherent path.
/// Policy preparation consumes the captured resolver; no project maps or
/// mutable output tables are fabricated to decide inherited procedure ABI.
pub fn compile_captured_classified_with_pinned_abi<R: Resolver>(
    frontend: &ColdFrontend,
    resolver: &R,
    links: CapturedLinkInputs<'_>,
    declarations: CapturedDeclarationInputs<'_>,
    config: LoweringConfig,
    map_initializers: Vec<crate::initialization_artifact::InitializationArtifact>,
    non_text: Option<&dyn crate::composition::NonTextOutputStage>,
) -> Result<ColdOutput, ColdError> {
    compile_captured_classified_with_pinned_abi_observed(
        frontend,
        resolver,
        links,
        declarations,
        config,
        map_initializers,
        non_text,
        None,
    )
}

#[allow(clippy::too_many_arguments)]
pub fn compile_captured_classified_with_pinned_abi_observed<R: Resolver>(
    frontend: &ColdFrontend,
    resolver: &R,
    links: CapturedLinkInputs<'_>,
    declarations: CapturedDeclarationInputs<'_>,
    config: LoweringConfig,
    map_initializers: Vec<crate::initialization_artifact::InitializationArtifact>,
    non_text: Option<&dyn crate::composition::NonTextOutputStage>,
    observer: Option<&ColdObserver<'_>>,
) -> Result<ColdOutput, ColdError> {
    compile_captured_classified_with_pinned_abi_memo(
        frontend,
        resolver,
        links,
        declarations,
        config,
        map_initializers,
        non_text,
        observer,
        None,
    )
}

#[allow(clippy::too_many_arguments)]
pub fn compile_captured_classified_with_pinned_abi_memo<R: Resolver>(
    frontend: &ColdFrontend,
    resolver: &R,
    links: CapturedLinkInputs<'_>,
    declarations: CapturedDeclarationInputs<'_>,
    config: LoweringConfig,
    map_initializers: Vec<crate::initialization_artifact::InitializationArtifact>,
    non_text: Option<&dyn crate::composition::NonTextOutputStage>,
    observer: Option<&ColdObserver<'_>>,
    memo: Option<&crate::lowering_memo::ProcedureMemo>,
) -> Result<ColdOutput, ColdError> {
    let executor = dm_exec::BuildExecutor::new(config.workers)
        .map_err(|error| ColdError::AbiPreparation(error.to_string()))?;
    compile_captured_classified_with_pinned_abi_memo_revision(
        frontend,
        resolver,
        links,
        declarations,
        config,
        map_initializers,
        non_text,
        observer,
        memo,
        None,
        &executor,
    )
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn compile_captured_classified_with_pinned_abi_memo_revision<R: Resolver>(
    frontend: &ColdFrontend,
    resolver: &R,
    links: CapturedLinkInputs<'_>,
    declarations: CapturedDeclarationInputs<'_>,
    config: LoweringConfig,
    map_initializers: Vec<crate::initialization_artifact::InitializationArtifact>,
    non_text: Option<&dyn crate::composition::NonTextOutputStage>,
    observer: Option<&ColdObserver<'_>>,
    memo: Option<&crate::lowering_memo::ProcedureMemo>,
    revision: Option<&dm_tree::frontend::FrontendRevision>,
    executor: &dm_exec::BuildExecutor,
) -> Result<ColdOutput, ColdError> {
    let engine_bytes = links.engine_bytes;
    let types = declarations.type_values;
    prepare_captured_classified_with_pinned_abi_memo_revision(
        frontend,
        resolver,
        links,
        declarations,
        config,
        map_initializers,
        non_text,
        observer,
        memo,
        revision,
        executor,
        None,
        Backend::Compatibility,
    )?
    .into_full()?
    .compose_borrowed(engine_bytes, frontend, types, non_text, executor, observer)
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn prepare_captured_classified_with_pinned_abi_memo_revision<R: Resolver>(
    frontend: &ColdFrontend,
    resolver: &R,
    links: CapturedLinkInputs<'_>,
    declarations: CapturedDeclarationInputs<'_>,
    config: LoweringConfig,
    map_initializers: Vec<crate::initialization_artifact::InitializationArtifact>,
    non_text: Option<&dyn crate::composition::NonTextOutputStage>,
    observer: Option<&ColdObserver<'_>>,
    memo: Option<&crate::lowering_memo::ProcedureMemo>,
    revision: Option<&dm_tree::frontend::FrontendRevision>,
    executor: &dm_exec::BuildExecutor,
    retained: Option<crate::retained_output::RetainedOutput<'_>>,
    backend: Backend,
) -> Result<Prepared, ColdError> {
    let total = Instant::now();
    let measurement = StageMeasurement::new(observer, ColdStage::StartupCapture);
    let roster =
        crate::lowering::PreparedBodyRoster::issue(frontend).map_err(ColdError::Lowering)?;
    let bodies = dm_tree::frontend::BodyArena::new_typed(
        frontend,
        dm_codegen_byond::typed_statements_supported_for_capture,
    );
    let startup = crate::startup::capture_with_prepared_bodies(
        frontend,
        revision,
        &links.inventory.spellings,
        executor,
        &bodies,
        memo.and_then(|memo| memo.startup.as_deref()),
        &roster,
        // A request that may patch the retained output never reads the initializer plan unless it falls back to the
        // whole program (built there, below). With the patchers off no retained output is offered, and the whole program
        // is the only path: its plan is built when the initializer stage runs, as on a declined patch.
        if retained.is_some() || !crate::retained_output::patchers_enabled() {
            crate::startup::PlanMode::Deferred
        } else {
            crate::startup::PlanMode::Eager
        },
    )
    .map_err(|error| static_diagnostics::capture_error(frontend, &bodies, error))?;
    measurement.complete();
    dm_profile::request_mark("cold.startup_captured");
    begin_answers(memo, frontend, resolver, &startup);
    let measurement = StageMeasurement::new(observer, ColdStage::AbiPreparation);
    // Cold daemon: disk decoding needs only the text and declaration keys.
    // Overlap it with signature preparation. Admission below still checks all
    // inputs, the image hash, the answer world and resource observations.
    let prepare = || crate::driver_facts::prepare_pinned_source_abi_with_startup_on_executor_with_artifacts(
            frontend,
            links.engine,
            resolver,
            &startup,
            declarations.resource_search_context,
            executor,
            memo.and_then(|memo| memo.abi.as_deref()),
        )
        .map_err(|error| ColdError::AbiPreparation(error.to_string()));
    let prepared = if let Some(base) = retained.as_ref().filter(|r| r.generation.patch_base().is_none()) {
        let generation = base.generation;
        let text = base.shape.text_key();
        let declarations = frontend.snapshot.tree.declaration_identity();
        std::thread::scope(|scope| {
            let read = std::thread::Builder::new().name("patch-base-read".into()).stack_size(8 << 20)
                .spawn_scoped(scope, move || generation.restore_patch_base(text, declarations));
            let result = prepare();
            if let Ok(task) = read {
                if task.join().unwrap_or_else(|error| std::panic::resume_unwind(error)) {
                    crate::daemon_eprintln!("native incremental output: restored patch base alongside ABI preparation");
                }
            }
            result
        })?
    } else {
        prepare()?
    };
    dm_profile::request_mark("cold.abi_units_prepared");
    if !prepared.prepared.diagnostics.is_empty() {
        return Err(ColdError::Lowering(
            crate::driver_facts::abi_diagnostics(frontend, &prepared.prepared)
                .map_err(|error| ColdError::AbiPreparation(error.to_string()))?,
        ));
    }
    let policy = crate::driver_facts::FrozenPreparedPolicy::new_with_units(
        frontend,
        &prepared.prepared,
        std::sync::Arc::clone(startup.unit_members()),
    )
    .map_err(|error| ColdError::AbiPreparation(error.to_string()))?;
    measurement.complete();
    let abi_preparation = total.elapsed();
    dm_profile::request_mark("cold.abi_prepared");
    if let Some(retained) = retained {
        let generation = retained.generation;
        crate::daemon_eprintln!(
            "native incremental output: before admit {:.3}s (startup + ABI preparation)",
            abi_preparation.as_secs_f64()
        );
        match incremental_output(
            retained,
            frontend,
            resolver,
            &policy,
            &links,
            config,
            &startup,
            memo,
            executor,
            &bodies,
            &roster,
            &prepared.prepared,
            (declarations.initializers, declarations.resource_search_context),
        ) {
            Ok(patched) => return Ok(Prepared::Incremental(Box::new(patched))),
            Err(reason) => {
                let reason = crate::compile_stats::spell_symbols(&reason, frontend.snapshot.tree.symbols());
                crate::compile_stats::note_full(format!("incremental output declined: {reason}"));
                crate::daemon_eprintln!("native incremental output: declined, whole program: {reason}");
                generation.release_declined_restored_base();
                // The whole-program path builds the initializer plan the patch attempt deferred only if it runs the
                // initializer stage (a reused stage reads none of it).
                // The attempt consumed the parsed bodies it lowered; the whole-program path needs them all.
                let renewed = bodies.renew();
                crate::daemon_eprintln!("native body arena: renewed {renewed} slots after the declined patch");
            }
        }
    }
    let mut output = prepare_with_startup(
        frontend,
        resolver,
        &policy,
        links,
        declarations,
        config,
        map_initializers,
        non_text,
        &startup,
        observer,
        memo,
        executor,
        bodies,
        Some(&prepared.prepared),
        Some(&roster),
        backend,
    )?;
    output.query_abi = Some(std::sync::Arc::clone(prepared.prepared.units_owner()));
    output.timings.abi_preparation = abi_preparation;
    output.timings.total = total.elapsed();
    output.started = total;
    Ok(Prepared::Full(output))
}

/// The output built on the retained one (`crate::retained_output`): the declaration side of the
/// link inputs is unchanged, so only the bodies whose text or position changed are lowered (with
/// this request's startup, ABI policy and static resolver) and relinked into the retained image.
#[allow(clippy::too_many_arguments)]
fn incremental_output<'f, R: Resolver, P: AbiPolicy>(
    retained: crate::retained_output::RetainedOutput<'_>,
    frontend: &'f ColdFrontend,
    resolver: &R,
    policy: &P,
    links: &CapturedLinkInputs<'_>,
    config: LoweringConfig,
    startup: &crate::startup::CapturedStartup<'f>,
    memo: Option<&crate::lowering_memo::ProcedureMemo>,
    executor: &dm_exec::BuildExecutor,
    bodies: &dm_tree::frontend::BodyArena<'f>,
    roster: &crate::lowering::PreparedBodyRoster<'f>,
    prepared: &crate::driver_facts::PreparedSourceAbi,
    statics: (&dyn crate::initializer_policy::CapturedInitializerEvaluator, Option<u128>),
) -> Result<crate::retained_output::Patched, String> {
    // DMB_INCREMENTAL_OUTPUT=0 declines every patch, so the general path runs on the same edit: the patch-against-general
    // A/B of slice F and the link/composition verify runs (doc/incremental_core.md). A diagnostic; unset, nothing changes.
    if !crate::retained_output::patchers_enabled() {
        return Err("DMB_INCREMENTAL_OUTPUT=0".into());
    }
    let started = Instant::now();
    let db = memo.and_then(|memo| memo.query_db());
    startup.validate_for(frontend)?;
    let static_resolver = startup.resolver(frontend, resolver)?;
    let answer = |query: &dm_ir::ResolveQuery| static_resolver.resolve(*query);
    let request = db.map(|db| db.request_answers(&answer));
    let proof = match (db, request.as_ref()) {
        (Some(db), Some(request)) => Some(crate::retained_output::AnswerProof {
            db: &**db,
            request,
            workers: config.workers,
        }),
        _ => None,
    };
    let admit_started = Instant::now();
    let admitted = crate::retained_output::admit(
        &retained,
        frontend,
        db.and_then(|db| db.answers_version()),
        db.and_then(|db| db.answers_context()),
        proof,
    )?;
    dm_profile::request_mark("incremental.admitted");
    let admit_seconds = admit_started.elapsed().as_secs_f64();
    let symbols = startup.symbols();
    let source_bindings = roster
        .source_bindings(frontend)
        .ok_or("current prepared symbolic namespace absent")?;
    let complete = |unit: crate::lowering::CompletedInput| {
        unit.prepare(symbols.as_ref(), source_bindings, links.references, false)
    };
    let selected: Vec<_> = admitted
        .changed
        .iter()
        .map(|&index| &frontend.bodies[index])
        .collect();
    let batch = crate::lowering::lower_frontend_completed_input_on_execution(
        frontend,
        &static_resolver,
        policy,
        config,
        Some(startup),
        None,
        crate::lowering::LoweringExecution::new(executor, bodies)
            .with_prepared_roster(roster)
            .with_selected_bodies(&selected),
        true,
        &complete,
    );
    dm_profile::request_mark("incremental.lowered");
    if !batch.diagnostics.is_empty() {
        return Err(format!(
            "lowering reported {} diagnostics (first: {})",
            batch.diagnostics.len(),
            batch.diagnostics[0].message
        ));
    }
    if let Some((body, error)) = batch.completion_errors.into_iter().next() {
        return Err(format!(
            "completion error at {}:{}: {error:?}",
            body.source.semantic_path, body.source.line
        ));
    }
    if batch.units.len() != selected.len() {
        return Err(format!(
            "lowered {} units for {} changed bodies",
            batch.units.len(),
            selected.len()
        ));
    }
    let contributions: Vec<_> = batch.units.into_iter().map(|unit| unit.value).collect();
    let mut admitted = admitted;
    if let Some(db) = db {
        admitted.answered.settle(db);
    }
    let lower_seconds = admit_started.elapsed().as_secs_f64() - admit_seconds;
    // The static declarations of the lowered procedures, classified as the whole program does.
    let static_plan = {
        let (initializers, resource_search_context) = statics;
        let startup_evaluator = crate::startup::StartupEvaluator {
            resource_search_context,
            ordinary: initializers,
            resolver: &static_resolver,
            symbols: symbols.as_ref(),
        };
        let evaluator = crate::initializer_policy::EngineCapturedEvaluator {
            engine: links.engine,
            evaluator: &startup_evaluator,
        };
        let units: Vec<_> = contributions
            .iter()
            .map(|contribution| contribution.patch_record().record.identity())
            .collect();
        crate::retained_output::statics::plan(
            &units,
            &startup.facts(),
            admitted.base.statics.as_deref().filter(|_| {
                admitted.base.answers.is_some()
                    && admitted.base.answers == db.and_then(|db| db.answers_version())
                    && admitted.base.answers_context == db.and_then(|db| db.answers_context())
                    && admitted.base.archive == retained.archive
            }),
            &admitted.link.tables,
            &evaluator,
            symbols.as_ref(),
            frontend.plan.final_macros.contains_key("DEBUG"),
        )?
    };
    let patched = crate::retained_output::splice(
        retained,
        admitted,
        frontend,
        contributions,
        (
            std::sync::Arc::clone(prepared.units_owner()),
            startup.facts(),
        ),
        static_plan,
        executor,
    )?;
    crate::compile_stats::note_patch(patched.changed_bodies);
    crate::daemon_eprintln!(
        "native incremental output: changed_bodies={} shifted_initializers={} patched_rows={} {:.3}s (admit {:.3}s, lower {:.3}s)",
        patched.changed_bodies,
        patched.shifted_initializers,
        patched.patched_rows,
        started.elapsed().as_secs_f64(),
        admit_seconds,
        lower_seconds
    );
    Ok(patched)
}

/// Captured map initialization and non-text output share the declaration/body
/// freezer and final writer. Their semantic capture remains a prior stage.
#[allow(clippy::too_many_arguments)] // Explicit captured boundaries; no project snapshot bundle.
pub fn compile_captured_classified_with_stage<R: Resolver, P: AbiPolicy>(
    frontend: &ColdFrontend,
    resolver: &R,
    policy: &P,
    links: CapturedLinkInputs<'_>,
    declarations: CapturedDeclarationInputs<'_>,
    config: LoweringConfig,
    map_initializers: Vec<crate::initialization_artifact::InitializationArtifact>,
    non_text: Option<&dyn crate::composition::NonTextOutputStage>,
) -> Result<ColdOutput, ColdError> {
    let executor = dm_exec::BuildExecutor::new(config.workers)
        .map_err(|error| ColdError::AbiPreparation(error.to_string()))?;
    let bodies = dm_tree::frontend::BodyArena::new(frontend);
    let startup = crate::startup::capture_with_executor_and_bodies(
        frontend,
        &links.inventory.spellings,
        &executor,
        &bodies,
    )
    .map_err(|error| static_diagnostics::capture_error(frontend, &bodies, error))?;
    compile_with_startup(
        frontend,
        resolver,
        policy,
        links,
        declarations,
        config,
        map_initializers,
        non_text,
        &startup,
        None,
        None,
        &executor,
        bodies,
    )
}

#[allow(clippy::too_many_arguments)]
fn compile_with_startup<'frontend, R: Resolver, P: AbiPolicy>(
    frontend: &'frontend ColdFrontend,
    resolver: &R,
    policy: &P,
    links: CapturedLinkInputs<'_>,
    declarations: CapturedDeclarationInputs<'_>,
    config: LoweringConfig,
    map_initializers: Vec<crate::initialization_artifact::InitializationArtifact>,
    non_text: Option<&dyn crate::composition::NonTextOutputStage>,
    startup: &crate::startup::CapturedStartup<'frontend>,
    observer: Option<&ColdObserver<'_>>,
    memo: Option<&crate::lowering_memo::ProcedureMemo>,
    executor: &dm_exec::BuildExecutor,
    bodies: dm_tree::frontend::BodyArena<'frontend>,
) -> Result<ColdOutput, ColdError> {
    let engine_bytes = links.engine_bytes;
    let types = declarations.type_values;
    prepare_with_startup(
        frontend,
        resolver,
        policy,
        links,
        declarations,
        config,
        map_initializers,
        non_text,
        startup,
        observer,
        memo,
        executor,
        bodies,
        None,
        None,
        Backend::Compatibility,
    )?
    .compose_borrowed(engine_bytes, frontend, types, non_text, executor, observer)
}

#[allow(clippy::too_many_arguments)]
fn prepare_with_startup<'frontend, R: Resolver, P: AbiPolicy>(
    frontend: &'frontend ColdFrontend,
    resolver: &R,
    policy: &P,
    links: CapturedLinkInputs<'_>,
    declarations: CapturedDeclarationInputs<'_>,
    config: LoweringConfig,
    map_initializers: Vec<crate::initialization_artifact::InitializationArtifact>,
    non_text: Option<&dyn crate::composition::NonTextOutputStage>,
    startup: &crate::startup::CapturedStartup<'frontend>,
    observer: Option<&ColdObserver<'_>>,
    memo: Option<&crate::lowering_memo::ProcedureMemo>,
    executor: &dm_exec::BuildExecutor,
    bodies: dm_tree::frontend::BodyArena<'frontend>,
    prepared_abi: Option<&crate::driver_facts::PreparedSourceAbi>,
    prepared_roster: Option<&crate::lowering::PreparedBodyRoster<'frontend>>,
    backend: Backend,
) -> Result<PreparedCold, ColdError> {
    startup
        .validate_for(frontend)
        .map_err(ColdError::Initializer)?;
    let total = Instant::now();
    for artifact in &map_initializers {
        if !matches!(artifact.identity, dm_link::InitializerIdentity::Map { .. }) {
            return Err(ColdError::Initializer(
                "captured map artifacts cannot replace declaration initializers".into(),
            ));
        }
        artifact.validate().map_err(ColdError::Initializer)?;
    }
    let captured = frontend.engine.as_ref().ok_or(ColdError::EngineMismatch)?;
    if captured.identity != links.engine.identity()
        || !links
            .engine
            .matches_template(links.engine_bytes, links.engine.interpretation_schema())
    {
        return Err(ColdError::EngineMismatch);
    }
    let stage = Instant::now();
    let measurement = StageMeasurement::new(observer, ColdStage::Initializers);
    let detail_phase = dm_profile::detail_timer("init.static_resolver");
    let static_resolver = startup
        .resolver(frontend, resolver)
        .map_err(ColdError::Initializer)?;
    drop(detail_phase);
    let resolver = &static_resolver;
    // The initializer plan's symbol table is the capture's (`startup::build_plan`); the plan itself is read only when the
    // initializer stage runs, and built there when the capture deferred it.
    let symbols = std::sync::Arc::clone(startup.symbols());
    crate::heap_census::emit_if_enabled("startup.ready", |census| {
        census.frontend(frontend);
        census.startup(startup);
        census.body_arena(&bodies);
    })
    .map_err(|error| ColdError::InitializerInvariant(format!("heap census: {error}")))?;
    let startup_evaluator = crate::startup::StartupEvaluator {
        resource_search_context: declarations.resource_search_context,
        ordinary: declarations.initializers,
        resolver,
        symbols: symbols.as_ref(),
    };
    let evaluator = crate::initializer_policy::EngineCapturedEvaluator {
        engine: links.engine,
        evaluator: &startup_evaluator,
    };
    let parallel_factory = declarations
        .initializers
        .parallel_evaluator()
        .map(|ordinary| initializer_factory::StartupParallelFactory {
            ordinary,
            resolver,
            symbols: symbols.as_ref(),
            resource_search_context: declarations.resource_search_context,
        });
    let initializer_observer = |event: crate::initializer_lowering::InitializerMeasurement| {
        if let Some(observer) = observer {
            observer(ColdMeasurement {
                stage: match event.stage {
                    crate::initializer_lowering::InitializerStage::Classification => {
                        ColdStage::InitializerClassification
                    }
                    crate::initializer_lowering::InitializerStage::Codegen => {
                        ColdStage::InitializerCodegen
                    }
                    crate::initializer_lowering::InitializerStage::FragmentKeys => {
                        ColdStage::InitializerFragmentKeys
                    }
                    crate::initializer_lowering::InitializerStage::AssemblyKeys => {
                        ColdStage::InitializerAssemblyKeys
                    }
                    crate::initializer_lowering::InitializerStage::GroupExecution => {
                        ColdStage::InitializerGroupExecution
                    }
                },
                elapsed: event.elapsed,
                succeeded: event.succeeded,
            });
        }
    };
    // The initializer stage is one query: its inputs are the answer table's version, the
    // declaration inputs (expanded text outside bodies, every source position) and the stage's
    // configuration. Equal inputs reuse the retained output without running the stage.
    let detail_phase = dm_profile::detail_timer("init.stage_key");
    let initializer_stage = memo
        .and_then(|memo| Some((memo.stages.as_ref()?, memo)))
        .map(|(stages, memo)| {
            let mut key = xxhash_rust::xxh3::Xxh3::new();
            key.update(b"dm-initializer-stage-v1\0");
            key.update(&memo.policy.to_le_bytes());
            key.update(&links.engine.identity().to_le_bytes());
            key.update(&declarations.resource_search_context.unwrap_or(0).to_le_bytes());
            key.update(&[u8::from(declarations.resource_search_context.is_some())]);
            key.update(&crate::stage_reuse::declaration_text(frontend).to_le_bytes());
            // Initializer code links resources by content key, and the stage does not read them through the answer
            // table: a changed resource file must run the stage again (else it links a key the tables no longer bind).
            key.update(&non_text.and_then(|stage| stage.resource_contents()).unwrap_or(0).to_le_bytes());
            (stages, key.digest128())
        });
    drop(detail_phase);
    let detail_phase = dm_profile::detail_timer("init.stage_lookup");
    let reused = initializer_stage.and_then(|(stages, key)| {
        stages.initializers(key, memo.and_then(|memo| memo.query_db()?.answers_version()))
    });
    drop(detail_phase);
    // The retained products at this revision's positions (`stage_reuse::place`): moved by the front end's delta, or None
    // when a positional entry has no place (the stage runs).
    let reused = reused.and_then(|products| crate::stage_reuse::place(products, frontend, executor));
    // `DMB_INIT_VERIFY=1`: products whose positions were moved are compared with the stage run in full.
    let verify_placed = match &reused {
        Some((products, crate::stage_reuse::Placed::Moved { .. })) if init_verify() => Some(std::sync::Arc::clone(products)),
        _ => None,
    };
    let reused = if verify_placed.is_some() { None } else { reused.map(|(products, _)| products) };
    let (initializer_units, mut projection, mut warnings, pending_modified_defaults) = match reused
    {
        Some(products) => {
            dm_profile::request_mark("cold.initializers_reused");
            let _detail_phase = dm_profile::detail_timer("init.reused_carry");
            if let (Some(memo), Some((stages, _))) = (memo, initializer_stage) {
                // The retained output keeps its claims in the initializer stores.
                memo.carry_initializer_stage();
                stages.keep_initializers(std::sync::Arc::clone(&products));
            }
            (
                products.units.clone(),
                products.projection.clone(),
                products.warnings.clone(),
                Ok(products.modified_defaults.clone()),
            )
        }
        None => {
            startup
                .complete_plan()
                .map_err(|error| static_diagnostics::capture_error(frontend, &bodies, error))?;
            let plan = startup.plan();
            if verify_plan_symbols() && !std::sync::Arc::ptr_eq(&plan.symbols, &symbols) {
                return Err(ColdError::InitializerInvariant(
                    "the initializer plan's symbol table is not the capture's".into(),
                ));
            }
            let detail_phase = dm_profile::detail_timer("init.startup_allocation");
            let startup_allocation =
                crate::startup_allocation::StartupAllocationRoster::issue_current_with_artifacts(
                    plan,
                    declarations.source_type_order,
                    frontend,
                    memo.and_then(|memo| memo.startup.as_ref()),
                )
                .map_err(ColdError::InitializerInvariant)?;
            drop(detail_phase);
            let initialization = crate::initializer_lowering::lower_captured_on_executor_with_allocation(
                frontend,
                startup,
                &evaluator,
                resolver,
                declarations.resource_search_context,
                crate::initializer_lowering::InitializerExecution {
                    executor,
                    evaluator: parallel_factory.as_ref().map(|factory| {
                        crate::initializer_policy::ParallelEvaluator {
                            factory,
                            engine: Some(links.engine),
                        }
                    }),
                    observer: observer.map(|_| {
                        &initializer_observer as &crate::initializer_lowering::InitializerObserver<'_>
                    }),
                    memo,
                    classification: memo.and_then(|memo| {
                        memo.initializers.as_ref().map(|store| {
                            crate::initializer_policy::InitializerReuse {
                                store: store.as_ref(),
                                resolver,
                                policy: memo.facts_policy,
                                resource_search_context: declarations.resource_search_context,
                            }
                        })
                    }),
                },
                Some(&startup_allocation),
            )
            .map_err(|error| {
                diagnostic_continuation::collect(error, || {
                    // This is the ordinary current body producer with no memo,
                    // contribution preparation, linker, or publication callbacks.
                    let execution = crate::lowering::LoweringExecution::new(executor, &bodies);
                    let execution = match prepared_roster {
                        Some(roster) => execution.with_prepared_roster(roster),
                        None => execution,
                    };
                    crate::lowering::lower_frontend_with_statics_on_executor_and_bodies(
                        frontend, resolver, policy, config, startup, execution,
                    )
                    .diagnostics
                })
            })?;
            let detail_phase = dm_profile::detail_timer("init.class_projection");
            let mut projection = crate::class_projection::project_classified_with_artifacts(
                &frontend.snapshot,
                &frontend.emission_order,
                plan,
                &initialization.classified,
                &initialization.units,
                memo.and_then(|memo| memo.class_projections.as_deref()),
            )
            .map_err(ColdError::Projection)?;
            drop(detail_phase);
            startup_allocation
                .order_membership(&mut projection.shared_slot_order)
                .map_err(ColdError::InitializerInvariant)?;
            let detail_phase = dm_profile::detail_timer("init.bind_field_sources");
            projection
                .bind_field_sources(frontend, plan)
                .map_err(ColdError::Projection)?;
            drop(detail_phase);
            crate::heap_census::emit_if_enabled("initializer_ledger.ready", |census| {
                census.frontend(frontend);
                census.startup(startup);
                census.initializer_ledger(&initialization.classified);
                census.body_arena(&bodies);
                census.current_projection(&projection);
                census.current_initializer_units(&initialization.units);
                census.current_map_initializers(&map_initializers);
                if let Some(prepared) = prepared_abi {
                    census.prepared_source_abi(prepared);
                } else {
                    census.boundary_opaque_abi_policy();
                }
                if let Some(memo) = memo {
                    census.cold_retained_owners(memo);
                }
                if let Some(store) = memo.and_then(|memo| memo.initializers.as_ref()) {
                    if census.arc_object("initializer_classification.owner", store) {
                        census.initializer_artifacts(store);
                    }
                }
            })
            .map_err(|error| ColdError::InitializerInvariant(format!("heap census: {error}")))?;
            // Capture only stored descriptor defaults while their source ledger is live.
            // Keep failures deferred until the former seed stage so body diagnostics win
            // exactly as before; this capture performs no resolver/evaluator operations.
            let detail_phase = dm_profile::detail_timer("init.default_seeds_and_warnings");
            let pending_modified_defaults =
                crate::modified_initializers::default_seeds(frontend, plan, &initialization.classified);
            let mut warnings =
                crate::initializer_policy::warnings::capture(frontend, plan, &initialization.classified)
                    .map_err(initializer_lowering_error)?;
            warnings
                .extend(crate::callable_warnings::capture(frontend).map_err(initializer_lowering_error)?);
            drop(detail_phase);
            let detail_phase = dm_profile::detail_timer("init.release_classified");
            drop(initialization.classified);
            // Current output descriptors already own any syntax they require. The
            // semantic classification receipts and token roster survive this release.
            if let Some(store) = memo.and_then(|memo| memo.initializers.as_ref()) {
                store.release_runtime_syntax();
            }
            drop(detail_phase);
            if let (Some((stages, key)), Ok(defaults)) = (initializer_stage, &pending_modified_defaults) {
                let products = crate::stage_reuse::InitializerProducts {
                    key,
                    positions: crate::stage_reuse::Positions::capture(
                        frontend,
                        executor,
                        &initialization.units,
                        &warnings,
                        defaults,
                    ),
                    units: initialization.units.clone(),
                    projection: projection.clone(),
                    warnings: warnings.clone(),
                    modified_defaults: defaults.clone(),
                };
                if let Some(placed) = &verify_placed {
                    match crate::stage_reuse::positions_differ(placed, &products) {
                        None => crate::daemon_eprintln!(
                            "native init positions verify: moved products equal the stage run in full ({} units, {} warnings, {} default seeds)",
                            products.units.len(),
                            products.warnings.len(),
                            products.modified_defaults.len()
                        ),
                        Some(difference) => crate::daemon_eprintln!(
                            "native init positions verify: MISMATCH: {difference}"
                        ),
                    }
                }
                stages.keep_initializers(std::sync::Arc::new(products));
            }
            (initialization.units, projection, warnings, pending_modified_defaults)
        }
    };
    // Local warnings are per body; they follow the initializer and callable warnings.
    let initializer_warning_count = warnings.len();
    let detail_phase = dm_profile::detail_timer("init.local_warnings");
    warnings.extend(crate::local_warnings::capture(frontend).map_err(initializer_lowering_error)?);
    drop(detail_phase);
    measurement.complete();
    let initializers = stage.elapsed();
    dm_profile::request_mark("cold.initializers_done");
    let mut inventory = links.inventory;
    inventory.strip_debug_ops = !crate::debug_sources::defines_debug(frontend);
    let detail_phase = dm_profile::detail_timer("init.source_strings");
    crate::class_inventory::contribute_source_strings(frontend, &bodies, &mut inventory)
        .map_err(ColdError::Initializer)?;
    inventory.close_section("source_strings");
    drop(detail_phase);
    dm_profile::request_mark("cold.source_strings");
    let stage = Instant::now();
    let measurement = StageMeasurement::new(observer, ColdStage::ProcedureLowering);
    let pre_lowering_timer = dm_profile::detail_timer("cold.pre_lowering_setup");
    let owned_roster = if prepared_roster.is_none() {
        Some(crate::lowering::PreparedBodyRoster::issue(frontend).map_err(ColdError::Lowering)?)
    } else {
        None
    };
    let roster = prepared_roster
        .or(owned_roster.as_ref())
        .expect("current prepared body roster");
    let source_bindings = roster
        .source_bindings(frontend)
        .expect("current prepared symbolic namespace");
    let freeze_detail =
        std::env::var_os("DMB_PROFILE_FREEZE_DETAIL").is_some_and(|value| value == "1");
    drop(pre_lowering_timer);
    let lowering_stage_timer = dm_profile::detail_timer("cold.lowering_stage_call");
    let complete = |unit: crate::lowering::CompletedInput| {
        unit.prepare(
            symbols.as_ref(),
            source_bindings,
            links.references,
            freeze_detail,
        )
    };
    let rebase_kept = |unit: &mut dyn std::any::Any, body: &dm_tree::frontend::BodyOccurrence| {
        unit.downcast_mut::<crate::symbolic::PreparedContribution>()
            .is_some_and(|unit| unit.rebase_origin(body))
    };
    let batch = crate::lowering::lower_frontend_completed_input_on_execution(
        frontend,
        resolver,
        policy,
        config,
        Some(startup),
        memo,
        crate::lowering::LoweringExecution::new(executor, &bodies)
            .with_progress(observer.is_some())
            .with_prepared_roster(&roster)
            .with_disk_replay_bindings(crate::lowering::DiskReplayBindings {
                source: source_bindings,
                external: links.references,
            })
            .keeping_units()
            .rebasing_kept(&rebase_kept),
        true,
        &complete,
    );
    drop(lowering_stage_timer);
    // Completion has consumed all rich units; the prepared roster owns the
    // immutable current symbolic namespace until this request finishes.
    let lowering = stage.elapsed();
    if !batch.diagnostics.is_empty() {
        return Err(ColdError::Lowering(batch.diagnostics));
    }
    batch
        .identity_index()
        .map_err(|identity| ColdError::Linking(IntegrationError::DuplicateUnit(identity)))?;
    if let Some((_, error)) = batch.completion_errors.into_iter().next() {
        return Err(error);
    }
    let after_units_timer = dm_profile::detail_timer("lowering.after_units");
    // The completed units stay one vector, handed back to the session after linking (`lowering/symbolic_carry.rs`), so
    // the next request swaps in only the units that changed.
    if let Some((kept, dirty)) = batch.verify_kept.as_ref() {
        verify_kept_units(kept, dirty, &batch.units);
    }
    let units = batch.units;
    // Link's order of the units, held with them while every position names the same unit (`symbolic::UnitOrder`).
    let mut unit_order = batch
        .kept_order
        .and_then(|order| order.downcast::<crate::symbolic::UnitOrder>().ok());
    let contributions = || units.iter().map(|unit| &unit.value);
    // Body-edit patch base: Arc-only copies of each unit's link footprint inputs. Only a patcher reads it
    // (`request_runner` takes it with the patch source shape), so with the patchers off none is built.
    let patch_base = crate::retained_output::patchers_enabled()
        && backend == Backend::Compatibility;
    let patch_records: Vec<_> = if patch_base {
        contributions()
            .map(crate::symbolic::PreparedContribution::patch_record)
            .collect()
    } else {
        Vec::new()
    };
    crate::heap_census::emit_if_enabled("lowering.ready", |census| {
        census.frontend(frontend);
        census.startup(startup);
        census.prepared_units(&units);
    })
    .map_err(|error| ColdError::InitializerInvariant(format!("heap census: {error}")))?;
    let mut unit_warnings = Vec::with_capacity(if patch_base { units.len() } else { 0 });
    for contribution in contributions() {
        let current = contribution
            .current_warnings(frontend.snapshot.tree.symbols())
            .map_err(ColdError::InitializerInvariant)?;
        if patch_base {
            unit_warnings.push((contribution.identity(), current.clone()));
        }
        warnings.extend(current);
    }
    let patch_warnings = patch_base.then(|| {
        crate::retained_output::OutputWarnings::new(
            warnings[..initializer_warning_count].to_vec(),
            unit_warnings,
        )
    });
    let body_types: Vec<_> = contributions()
        .flat_map(|value| value.required_types().iter().copied())
        .collect();
    // Copied, not taken: the units are kept for the next request with their seeds.
    let body_seeds: Vec<_> = contributions()
        .flat_map(|value| value.modified_seeds().iter().cloned())
        .collect();
    // Consume the request-local parse owner before linking/composition.
    // Reusable startup facts never retain executable syntax.
    drop(bodies);
    drop(after_units_timer);
    measurement.complete();
    dm_profile::request_mark("cold.lowered");
    // Discover anonymous descriptors only from actual emitted operand sites.
    // Recursive descriptor initializers append to one request-local graph.
    let seeds = initializer_units
        .iter()
        .map(|unit| (unit.code.as_ref(), &unit.debug_origins))
        .chain(
            map_initializers
                .iter()
                .map(|unit| (unit.code.as_ref(), unit.debug_origins.as_ref())),
        );
    let modified_defaults = pending_modified_defaults.map_err(ColdError::Initializer)?;
    let modified = crate::modified_initializers::collect_owned_prepared_diagnosed(
        body_seeds,
        seeds,
        &modified_defaults,
        symbols.as_ref(),
        resolver,
        declarations.initializers.pure_calls(),
        memo.and_then(|memo| memo.initializer_fragments.as_deref()),
        memo.map(|memo| &memo.verification),
        Some(frontend),
    )
    .map_err(initializer_lowering_error)?;
    // Descriptor/debug facts are owned by modified; release their seed copies.
    drop(modified_defaults);
    crate::modified_output::contribute(&modified.descriptors, &mut inventory)
        .map_err(ColdError::Initializer)?;
    inventory.close_section("modified");
    dm_profile::request_mark("cold.modified_collected");
    let modified_stage = crate::modified_initializers::Stage {
        descriptors: &modified.descriptors,
        types: declarations.type_values,
        next: non_text,
    };
    let non_text = Some(&modified_stage as &dyn crate::composition::NonTextOutputStage);
    // Every anonymous initializer uses the same operand reachability pass and
    // freezer, including type operands used only inside descriptor field values.
    let initialization_artifacts: Vec<_> = map_initializers
        .into_iter()
        .chain(modified.artifacts)
        .collect();
    let measurement = StageMeasurement::new(observer, ColdStage::RequiredTypeAdmission);
    let non_text_types = non_text
        .map(|stage| stage.required_types())
        .unwrap_or_default();
    let admit_timer = dm_profile::detail_timer("required.admit");
    let (projection, source_type_order) = crate::required_types::admit_prepared_retained(
        projection,
        crate::required_types::PreparedInputs {
            source_order: declarations.source_type_order,
            source_allocation_roster: declarations.source_allocation_roster,
            body_type_requests: &body_types,
            initializers: &initializer_units,
            maps: &initialization_artifacts,
            inventory: &inventory,
            symbols: symbols.as_ref(),
            non_text_types: &non_text_types,
        },
        memo.and_then(|memo| memo.required_types.as_deref()),
    )
    .map_err(ColdError::Initializer)?;
    drop(admit_timer);
    let contribute_timer = dm_profile::detail_timer("required.class_inventory");
    drop(body_types);
    crate::class_inventory::contribute_retained(
        &projection,
        symbols.as_ref(),
        &source_type_order,
        declarations
            .source_allocation_roster
            .map_or(&[][..], |roster| roster.touches()),
        &mut inventory,
        memo.and_then(|memo| memo.required_types.as_deref()).map(|artifacts| artifacts.class_rows.as_ref()),
    )
    .map_err(ColdError::Initializer)?;
    inventory.close_section("classes");
    drop(contribute_timer);
    measurement.complete();
    dm_profile::request_mark("cold.required_types");
    let stage = Instant::now();
    let measurement = StageMeasurement::new(observer, ColdStage::SymbolicLinking);
    let initialization: Vec<crate::initialization_artifact::InitializationArtifact> =
        initializer_units
            .into_iter()
            .map(Into::into)
            .chain(initialization_artifacts)
            .collect();
    crate::class_inventory::bind_global_records(&projection, &mut inventory)
        .map_err(ColdError::Initializer)?;
    inventory.close_section("globals");
    // Composition's own strings (frames, classes, headers, configuration) are listed as link rows
    // (incremental_core.md section 11, E1).
    let engine_classes = crate::class_projection::string_demands::EngineClasses::of(links.engine_bytes)
        .map_err(ColdError::Initializer)?;
    let composition_strings = crate::class_projection::string_demands::CompositionStrings {
        declarations: Some(projection.procedure_declarations.as_ref()),
        classes: Some((
            &projection,
            engine_classes,
            declarations.type_values.world_name_default(),
        )),
    };
    let frozen = crate::symbolic::link_prepared_units_on_executor_with_bindings(
        &units,
        symbols.as_ref(),
        links.references,
        inventory,
        initialization,
        executor,
        memo.and_then(|memo| memo.link_bindings.as_deref()),
        Some(&composition_strings),
        &mut unit_order,
        backend,
    )
    .map_err(ColdError::Linking)?;
    if let Some(store) = memo.and_then(|memo| memo.symbolic.as_ref()) {
        store.return_units(
            units,
            unit_order.map(|order| order as std::sync::Arc<dyn std::any::Any + Send + Sync>),
        );
    }
    measurement.complete();
    dm_profile::request_mark("cold.linked");
    let symbolic_linking = stage.elapsed();
    crate::heap_census::emit_if_enabled("linking.ready", |census| {
        census.frontend(frontend);
        census.startup(startup);
        census.frozen(&frozen);
    })
    .map_err(|error| ColdError::InitializerInvariant(format!("heap census: {error}")))?;
    // The descriptor wrapper borrowed these fields through required-type admission.
    // No source/ABI/evaluator owner escapes the preparation stage.
    Ok(PreparedCold {
        warnings,
        frozen,
        projection,
        modified: modified.descriptors,
        symbols: std::sync::Arc::clone(&symbols),
        startup: Some(startup.facts()),
        query_abi: None,
        patch_records,
        patch_warnings,
        timings: ColdTimings {
            abi_preparation: Duration::ZERO,
            lowering,
            initializers,
            symbolic_linking,
            composition: Duration::ZERO,
            total: total.elapsed(),
        },
        started: total,
    })
}

#[cfg(test)]
#[path = "cold/tests.rs"]
mod tests;

#[cfg(test)]
#[path = "cold/prepared_tests.rs"]
mod prepared_tests;

#[cfg(test)]
#[path = "cold/ledger_release_tests.rs"]
mod ledger_release_tests;

#[path = "cold/static_diagnostics.rs"]
mod static_diagnostics;

/// `DMB_LOWERING_VERIFY=1` with kept units: every position was completed as well; each kept unit must equal the unit the
/// walk completed at its position.
fn verify_kept_units(
    kept: &[crate::lowering::CompletedUnit<crate::symbolic::PreparedContribution>],
    dirty: &[usize],
    walked: &[crate::lowering::CompletedUnit<crate::symbolic::PreparedContribution>],
) {
    let mut differ = 0usize;
    for (position, (kept, walked)) in kept.iter().zip(walked).enumerate() {
        if dirty.binary_search(&position).is_ok() {
            continue;
        }
        let same = kept.identity == walked.identity
            && kept.effective == walked.effective
            && kept.value.verification_equal(&walked.value);
        if !same {
            differ += 1;
            if differ <= 10 {
                crate::daemon_eprintln!(
                    "native lowering kept units verify: MISMATCH at {position}: {:?} kept, {:?} walked",
                    kept.identity,
                    walked.identity
                );
            }
        }
    }
    let lengths = kept.len().abs_diff(walked.len());
    crate::daemon_eprintln!(
        "native lowering kept units verify: {} positions compared ({} dirty skipped), {differ} differ, {lengths} length difference{}",
        kept.len().min(walked.len()) - dirty.len(),
        dirty.len(),
        if differ + lengths > 0 { " MISMATCH" } else { "" }
    );
}

/// `DMB_INIT_VERIFY=1` (also read by the classification and the method roster).
fn init_verify() -> bool {
    static VERIFY: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *VERIFY.get_or_init(|| std::env::var_os("DMB_INIT_VERIFY").is_some_and(|value| value == "1"))
}
/// `DMB_STARTUP_PLAN_VERIFY=1`: when the initializer stage runs, its plan's symbol table must be the capture's one, which
/// every stage after it reads in its place (a reused stage builds no plan).
fn verify_plan_symbols() -> bool {
    static ENABLED: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ENABLED.get_or_init(|| std::env::var_os("DMB_STARTUP_PLAN_VERIFY").is_some_and(|value| value == "1"))
}
