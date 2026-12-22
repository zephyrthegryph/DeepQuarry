//! Shared request execution; the CLI and future hosts use this exact pipeline.
use crate as dmbc;
use crate::request::{BuildCommand, BuildOutcome, BuildRequest, Command, CommandOutcome};
use std::{
    path::{Path, PathBuf},
    sync::Arc,
    time::Instant,
};
#[path = "runner_facts.rs"]
pub(crate) mod runner_facts;
#[path = "runner_report.rs"]
mod runner_report;
#[path = "runner_resources.rs"]
mod runner_resources;
use runner_resources::{OutputResourceSink, ResourceOutputs};
#[path = "runner_cache_records.rs"]
mod runner_cache_records;
#[path = "runner_configuration.rs"]
mod runner_configuration;
#[path = "runner_freshness.rs"]
mod runner_freshness;
#[path = "runner_generated_paths.rs"]
mod runner_generated_paths;
use runner_cache_records::publish_cache_records;
pub fn run(request: Command) -> Result<CommandOutcome, Box<dyn std::error::Error>> {
    match request {
        Command::Help => {
            dmbc::daemon_println!("dmbc compile [--no-daemon] [--no-cache] [--exact-inputs] [--verify] [--trace FILE] PROJECT [-DNAME[=VALUE]] [--workers N] [--engine-template PATH] [--bootstrap-catalog] [--progress] [--output-store PATH] [--warnings-as-errors] [--ignore-warning CODE[,CODE...]]");
            dmbc::daemon_println!(
                "dmbc stats [PROJECT] | explain PROCEDURE [PROJECT] | gc [PROJECT]"
            );
            dmbc::daemon_println!("compile publishes a new immutable output pair and installs PROJECT.dmb/.rsc; unsupported semantics fail before publication.");
            Ok(CommandOutcome::Completed)
        }
        Command::Gc { project } => {
            let project = std::fs::canonicalize(project)?;
            dmbc::daemon_println!(
                "{}",
                serde_json::to_string_pretty(&dmbc::cache_maintenance::run(&project)?)?
            );
            Ok(CommandOutcome::Completed)
        }
        Command::Stats { project } => inspect(project, None).map(|()| CommandOutcome::Completed),
        Command::Explain { project, target } => {
            inspect(project, Some(&target)).map(|()| CommandOutcome::Completed)
        }
        Command::Verify(arguments) => {
            dmbc::verification::run_cli(&arguments).map(|()| CommandOutcome::Completed)
        }
        Command::Build(request) => run_build_in_exiting_process(*request).map(CommandOutcome::Build),
    }
}
fn inspect(project: PathBuf, target: Option<&str>) -> Result<(), Box<dyn std::error::Error>> {
    let project = std::fs::canonicalize(project)?;
    dmbc::daemon_println!(
        "{}",
        serde_json::to_string_pretty(&dmbc::telemetry::inspect(&project, target)?)?
    );
    Ok(())
}
/// Progress line for one prior session record's validation attempt.
struct RecordTimer(u128, Instant);
impl Drop for RecordTimer {
    fn drop(&mut self) {
        dmbc::daemon_eprintln!(
            "native session record {:032x}: {:.3}s",
            self.0,
            self.1.elapsed().as_secs_f64()
        );
    }
}
pub fn run_build(request: BuildRequest) -> Result<BuildOutcome, Box<dyn std::error::Error>> {
    run_build_one_shot(request, HostTeardown::Free)
}
/// What the CLI runs for a build in its own process (`--no-daemon`, `--trace`): `run_build`, except that after a successful
/// build, once its cache writes are flushed, the host is left to the process exit instead of being freed. Freeing it walks
/// the whole program's state (1.5-1.8 s of a one-shot body edit, 2.5 s of a whole compile through the patch-capable host) only
/// for the exit to release the address space anyway. Tests and every in-process caller keep `run_build`, which frees it.
pub(crate) fn run_build_in_exiting_process(
    request: BuildRequest,
) -> Result<BuildOutcome, Box<dyn std::error::Error>> {
    run_build_one_shot(request, HostTeardown::LeaveToProcessExit)
}
#[derive(Clone, Copy, PartialEq, Eq)]
enum HostTeardown {
    Free,
    LeaveToProcessExit,
}
impl HostTeardown {
    /// Ends `host` after its build. Only a success is left to the exit: a failure's caller may still report or retry.
    fn finish(self, host: crate::runner_host::BuildHost, succeeded: bool) {
        if self == HostTeardown::LeaveToProcessExit && succeeded {
            // What a freed cache handle does on drop must still happen: mark the segments this build read as used.
            crate::runner_disk::touch_open_snapshots();
            std::mem::forget(host);
        }
    }
}
fn run_build_one_shot(
    request: BuildRequest,
    teardown: HostTeardown,
) -> Result<BuildOutcome, Box<dyn std::error::Error>> {
    // On by default (user decision, 2026-11-29: "Enable disk reuse"); `DMB_ONE_SHOT_PATCH_BASE=0` takes the plain one-shot
    // host, which never stores or restores a base.
    let enabled = one_shot_patch_base_enabled(std::env::var_os("DMB_ONE_SHOT_PATCH_BASE").as_deref());
    run_build_one_shot_switched(request, teardown, enabled)
}
/// The plain one-shot compile with the switch off (`DMB_ONE_SHOT_PATCH_BASE=0`), for the test.
#[cfg(test)]
pub(crate) fn run_build_plain_one_shot(request: BuildRequest) -> Result<BuildOutcome, Box<dyn std::error::Error>> {
    run_build_one_shot_switched(request, HostTeardown::Free, false)
}
fn run_build_one_shot_switched(
    request: BuildRequest,
    teardown: HostTeardown,
    enabled: bool,
) -> Result<BuildOutcome, Box<dyn std::error::Error>> {
    // A compile process the CLI started (every focused test run and post-push check) is recorded like a daemon's compile, so
    // `compile-stats.jsonl` covers the compiles people wait for; in-process callers (tests) are not.
    let record = (teardown == HostTeardown::LeaveToProcessExit && request.command == BuildCommand::Compile)
        .then(|| OneShotRecord::begin(&request));
    let (result, host) = if !enabled || !one_shot_keeps_patch_base(&request) {
        dmbc::compile_stats::begin();
        let mut host = crate::runner_host::BuildHost::one_shot();
        let result = run_build_with_host(request, &mut host);
        (result, host)
    } else {
        build_keeping_patch_base(request)
    };
    if let Some(record) = record {
        record.finish(&result);
    }
    teardown.finish(host, result.is_ok());
    result
}
/// The compile-stats record of a one-shot compile: started before the build, written once the base is stored (the process's
/// wall up to its exit work).
struct OneShotRecord {
    project: std::path::PathBuf,
    workers: usize,
    started: Instant,
}
impl OneShotRecord {
    fn begin(request: &BuildRequest) -> Self {
        let project = std::fs::canonicalize(&request.project).unwrap_or_else(|_| request.project.clone());
        OneShotRecord { project, workers: request.workers, started: Instant::now() }
    }
    fn finish(self, result: &Result<BuildOutcome, Box<dyn std::error::Error>>) {
        let variant = self.project.file_name().map_or_else(String::new, |name| name.to_string_lossy().into_owned());
        // No retained session in a new process; whether a stored base was restored and patched is the record's `path`.
        let session = dmbc::compile_stats::SessionState { hot: false, miss: Some("one-shot".to_string()), sessions: 0 };
        let record = dmbc::compile_stats::finish(
            &self.project,
            variant,
            self.workers,
            session,
            self.started.elapsed().as_secs_f64(),
            (None, None, None),
            result.as_ref().err().map(|error| error.to_string()),
            dmbc::compile_stats::Mode::OneShot,
            None,
        );
        dmbc::compile_stats::append(&dmbc::daemon::resident::state_dir(), &record);
        dmbc::daemon_eprintln!("{}", record.line());
    }
}
/// Whether a one-shot compile goes through the patch-capable host: unless `DMB_ONE_SHOT_PATCH_BASE` is `0`.
pub(crate) fn one_shot_patch_base_enabled(value: Option<&std::ffi::OsStr>) -> bool {
    value.is_none_or(|value| value != "0")
}
/// A one-shot compile through a session host of its own (the default one-shot path; the test calls it directly).
#[cfg(test)]
pub(crate) fn run_build_keeping_patch_base(request: BuildRequest) -> Result<BuildOutcome, Box<dyn std::error::Error>> {
    build_keeping_patch_base(request).0
}
fn build_keeping_patch_base(
    request: BuildRequest,
) -> (
    Result<BuildOutcome, Box<dyn std::error::Error>>,
    crate::runner_host::BuildHost,
) {
    // A one-shot compile (`--no-daemon`) with the disk cache builds through a session host of its own, for this one request:
    // the variant's stored patch base (`variant_spill`, the file a daemon writes before it drops a base) is restored and
    // admitted exactly as in a daemon, so a body edit patches instead of compiling whole, and the base this build leaves is
    // stored before the process exits, for the next process. Everything else of the session dies with the process.
    dmbc::compile_stats::begin();
    let mut host = crate::runner_host::BuildHost::one_shot_with_patch_base();
    let result = run_build_with_host(request, &mut host);
    dm_profile::request_mark("one_shot.built");
    // This host publishes its cache batch in place (`BuildHost::serves_later_requests`); a flush something else deferred
    // (a held batch, `lazy_disk_batch::PendingBatch`) must still reach the disk before the process exits, or a later
    // declaration edit relowers every body (66 s against 28 s).
    let _store_stage = dm_profile::stage("one_shot.base_store");
    let started = Instant::now();
    dmbc::cache_flush::wait_all();
    let flushed = started.elapsed().as_secs_f64();
    dm_profile::request_mark("one_shot.flushed");
    if result.is_ok() {
        let started = Instant::now();
        host.spill_patch_base_after_whole_compile(dmbc::compile_stats::taken_path());
        crate::composition::RetainedGeneration::wait_for_spills();
        dm_profile::request_mark("one_shot.base_stored");
        dmbc::daemon_eprintln!(
            "native one-shot: cache batch flushed in {flushed:.2}s, patch base stored in {:.2}s",
            started.elapsed().as_secs_f64()
        );
    }
    (result, host)
}
/// Whether an opted-in one-shot compile may use its patch base: not without the cache, not when it records or replays inputs
/// (verification captures compile whole by design), not with `DMB_VARIANT_SPILL=0`.
fn one_shot_keeps_patch_base(request: &BuildRequest) -> bool {
    request.command == BuildCommand::Compile
        && !request.no_cache
        && request.record_inputs.is_none()
        && request.replay_inputs.is_none()
        && crate::variant_spill::enabled()
}
pub fn run_build_with_host(
    request: BuildRequest,
    host: &mut crate::runner_host::BuildHost,
) -> Result<BuildOutcome, Box<dyn std::error::Error>> {
    let report = (request.command == BuildCommand::Compile).then(|| request.project.clone());
    dmbc::diagnostics::begin(request.warnings.clone());
    let result = runner_freshness::run(request, |request| run_build_attempt(request, host));
    match report {
        Some(project) => finish_report(&project, result),
        None => result,
    }
}
#[path = "runner_summary.rs"]
mod runner_summary;
use runner_summary::finish_report;
#[path = "runner_output_digest.rs"]
mod output_digest;
#[cfg(feature = "rd-native-compiler")]
#[path = "native_archive.rs"]
mod native_archive;

#[cfg(feature = "rd-native-compiler")]
pub(crate) struct NativeRevision {
    pub(crate) project: PathBuf,
    pub(crate) defines: std::collections::BTreeMap<String, String>,
    epoch: u64,
    inputs: dmbc::input_snapshot::InputSnapshot,
    source: rd_compiler::Revision,
    // One prior structural layout, compact and never recursively chained.
    alternate: Option<Box<NativeRevision>>,
    manifest: (PathBuf, [u8; 32]),
    archive: ([u8;32], [u8;32]),
    rows: usize,
    pub(crate) image: rd_compiler::ProjectPublication<()>,
}

fn run_build_attempt(
    request: BuildRequest,
    host: &mut crate::runner_host::BuildHost,
) -> Result<BuildOutcome, Box<dyn std::error::Error>> {
    let serves_later = host.serves_later_requests();
    let _build_profile = dm_profile::stage("build");
    // A retried attempt reports its own diagnostics; count only those.
    dmbc::diagnostics::begin(request.warnings.clone());
    let request_profile = dm_profile::stage("request.prepare");
    let BuildRequest {
        command,
        project,
        mut defines,
        workers,
        engine_template,
        mut bootstrap_catalog,
        progress_enabled,
        output_store,
        exact_inputs,
        no_cache,
        cache_root,
        record_inputs,
        replay_inputs,
        live_base,
        artifact_directory,
        no_daemon: _,
        trace_path,
        warnings: _,
        emit_image,
        native_bundle,
    } = request;
    if native_bundle && (emit_image.as_ref().is_none_or(|p| p.exists() || p.file_name().is_none())
        || record_inputs.is_some() || replay_inputs.is_some() || exact_inputs || live_base.is_some()) {
        return Err("--native-bundle requires a new directory and a non-replay compile".into());
    }
    let publishable_artifacts = command == BuildCommand::Compile;
    let project = std::fs::canonicalize(project)?;
    if record_inputs.is_some() && replay_inputs.is_some() {
        return Err("record and replay inputs are mutually exclusive".into());
    }
    let verification_capture = record_inputs.is_some() || replay_inputs.is_some();
    let live = live_base.as_deref().map(parse_live_base).transpose()?;
    if live.is_some() && (verification_capture || artifact_directory.is_some() || exact_inputs || emit_image.is_some()) {
        return Err("live reload requires an ordinary development compile".into());
    }
    let output_project = match &artifact_directory {
        Some(directory) => {
            std::fs::create_dir_all(directory)?;
            directory.join(project.file_name().ok_or("manifest filename missing")?)
        }
        None => project.clone(),
    };
    let total = Instant::now();
    dm_profile::request_marks_begin_if_idle();
    dm_profile::request_mark("runner.start");
    let mut build_lock = if command == BuildCommand::Compile {
        Some(dmbc::compile_driver::acquire_build_lock(&project)?)
    } else {
        None
    };
    if bootstrap_catalog && engine_template.is_none() {
        return Err("--bootstrap-catalog requires --engine-template".into());
    }
    // These are caller-supplied source defines. No target ABI is inferred by the
    // reusable frontend; supply DM_VERSION/DM_BUILD explicitly when needed.
    let embedded_engine = engine_template.is_none();
    if embedded_engine {
        bootstrap_catalog = true;
    }
    let now_ns = || {
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .expect("clock is after epoch")
            .as_nanos()
    };
    let input_provider = match (&record_inputs, &replay_inputs) {
        (Some(directory), _) => dmbc::frozen_inputs::Inputs::record(directory)?,
        (_, Some(directory)) => dmbc::frozen_inputs::Inputs::replay(directory)?,
        _ => dmbc::frozen_inputs::Inputs::Live,
    };
    // Stamps come from session validation's directory proofs once captured.
    let stamped_provider = dmbc::frozen_inputs::ProofStampedInputs::new(&input_provider)
        .with_final_sweep(cfg!(feature = "rd-native-compiler") && native_bundle);
    let generated_provider = dmbc::input_snapshot::GeneratedOutputInputs::new(
        &stamped_provider,
        runner_generated_paths::paths(
            &project,
            &output_project,
            command,
            output_store.as_deref(),
            artifact_directory.as_deref(),
            record_inputs.as_deref(),
            cache_root.as_deref(),
            trace_path.as_deref(),
        )?,
    );
    let generated_paths =
        dmbc::input_snapshot::SnapshotProvider::generated_outputs(&generated_provider)
            .expect("explicit generated output policy");
    let memo_cache = if !no_cache {
        match cache_root.clone().map_or_else(dm_cache::Cache::default_root, Ok) {
            Ok(root) => Some(Arc::new(dmbc::runner_disk::LazyDisk::new(root))),
            Err(error) => {
                dmbc::daemon_eprintln!("native cache unavailable: {error}; compiling fresh");
                None
            }
        }
    } else {
        None
    };
    if serves_later && cfg!(feature = "rd-native-compiler") && native_bundle {
        if let Some(root) = project.parent() {
            dmbc::daemon::checkout_revision(root);
        }
    }
    // Prepared inputs: the host's retained owner (a daemon session), else one for this request alone; an owner miss looks in
    // the stored prepared inputs before it reads the file (`PreparedSourceDisk`). Verification captures read every input.
    let prepared_disk = memo_cache
        .as_ref()
        .filter(|_| !verification_capture)
        .map(|cache| Arc::new(dmbc::input_snapshot::PreparedSourceDisk::new(Arc::clone(cache))));
    let prepared_sources = host.prepared_sources().or_else(|| {
        prepared_disk
            .is_some()
            .then(|| Arc::new(dmbc::input_snapshot::PreparedInputArtifacts::default()))
    });
    // Resolved front ends on disk: a request with no retained tree restores the stored one of its rows (`FrontendTreeDisk`).
    let tree_disk = memo_cache
        .as_ref()
        .filter(|_| !verification_capture)
        .map(|cache| Arc::new(dmbc::frontend_tree_disk::FrontendTreeDisk::new(Arc::clone(cache))));
    // Source-check memos of an earlier process (`source_checks::check_with_store`).
    let check_store = memo_cache
        .as_ref()
        .filter(|_| !verification_capture)
        .map(|cache| Arc::new(dmbc::stored_records::StoredRecords::new(Arc::clone(cache))));
    // Native revisions already retain the source plan. Recording a second
    // checkout-keyed copy and spilling it for the DMB frontend wastes memory
    // and filesystem traffic. Keep the verified input ledger in both paths.
    let legacy_preparation = !(cfg!(feature = "rd-native-compiler") && native_bundle);
    let inputs_capture = dmbc::input_snapshot::RecordingInputs::new(&generated_provider, now_ns())
        .with_exact_reuse(exact_inputs)
        .with_prepared_sources(prepared_sources.clone().filter(|_| legacy_preparation))
        .with_prepared_disk(prepared_disk.clone().filter(|_| legacy_preparation));
    drop(request_profile);
    dm_profile::detail_mark("request.prepare", total);
    let engine_input_profile = dm_profile::stage("engine_input");
    let engine_bytes = if embedded_engine {
        Some(include_bytes!("../../../fixtures/native_template.bin").to_vec())
    } else {
        // A compile accepts only the pinned template (checked below against the embedded copy), so where the caller keeps the
        // file says nothing about the build. Reading it through the capture recorded its PATH as a non-text input, and every
        // worktree keeps its own copy: a body edit compiled from another worktree was declined as "non-text input changed:
        // <template A> / <template B>" and took the full path. A live compile reads it unrecorded; recording and replay (which
        // must reproduce every read) keep the recorded read.
        let unrecorded = matches!(input_provider, dmbc::frozen_inputs::Inputs::Live);
        engine_template
            .as_ref()
            .map(|path| {
                if unrecorded {
                    std::fs::read(path).map_err(|error| format!("engine template {}: {error}", path.display()))
                } else {
                    inputs_capture
                        .read_binary(path)
                        .map_err(|error| format!("engine template {}: {error}", path.display()))
                }
            })
            .transpose()?
    };
    let engine_identity = engine_bytes
        .as_ref()
        .map_or(0, |bytes| xxhash_rust::xxh3::xxh3_128(bytes));
    drop(engine_input_profile);
    dm_profile::detail_mark("engine_input", total);
    let input_context_profile = dm_profile::stage("request.input_context");
    if engine_bytes.as_deref()
        != Some(include_bytes!("../../../fixtures/native_template.bin").as_slice())
    {
        return Err(dmbc::request_failure::RequestFailure::internal(
            "native unsupported: compile requires the pinned BYOND 516.1687 engine template",
        )
        .into());
    }
    // This driver supports the pinned 516.1687 ABI. The reusable frontend
    // still receives explicit configuration rather than inferring a target.
    dmbc::pinned_target::admit_defines(&mut defines)?;
    #[cfg(feature = "rd-native-compiler")]
    if native_bundle {
        // Preserve daemon admission, checkout proofs and atomic publication.
        // A rejected native request never falls through to the DMB linker.
        static CORE: std::sync::OnceLock<rd_compiler::Compiler> = std::sync::OnceLock::new();
        let compiler = CORE.get_or_init(Default::default);
        let directory = emit_image.as_ref().ok_or("missing bundle destination")?;
        // Consume the old proof while building the candidate. A failed or
        // retried request can never leave an edited image under the old proof.
        let retain = serves_later && !no_cache;
        // A revision owns both its proof and its image. Never apply a patch
        // against a sibling configuration, even when their declarations agree.
        let matches_variant = |p: &NativeRevision| p.project == project && p.defines == defines;
        let mut prior = None;
        if retain {
            if host.native_revision.as_deref().is_some_and(matches_variant) {
                prior = host.native_revision.take();
            } else {
                if let Some(index) = host.native_parked.iter().position(|p| matches_variant(p)) {
                    prior = host.native_parked.remove(index);
                    dmbc::daemon_eprintln!("rd-compiler: validating parked configuration");
                }
                if let Some(mut active) = host.native_revision.take() {
                    active.image.compact(Default::default());
                    host.native_parked.push_front(active);
                    // Production, unit tests and full-map tests, including the
                    // current build. Pressure may reclaim parked slots sooner.
                    host.native_parked.truncate(2);
                }
            }
        }
        // On a first switch share source preparation only. The new defines
        // must still plan directives and produce their own asset bindings.
        let mut seed = if retain && prior.is_none() {
            host.native_parked.front().filter(|p| p.project == project)
        } else { None };
        let mut inherited = None;
        let mut changed = std::collections::BTreeSet::new();
        let mut refresh_assets = false;
        if let Some(old) = prior.as_ref().or(seed) {
            // Batch stamps by parent directory, just as the live publication
            // gate does. Each build still receives an independent final sweep.
            stamped_provider.adopt(Some(Arc::new(
                dmbc::filesystem_proofs::BulkFileSystemProofs::capture_snapshot(&old.inputs)?,
            )));
            let (report, refreshed) = old.inputs.validate(&generated_provider, false, now_ns())?;
            let reusable = report.changed.iter().all(|path| {
                if !refreshed.files().any(|input| input.path == *path) {
                    return false;
                }
                if old.source.contains_source(path) && path.extension().is_some_and(|e| e.eq_ignore_ascii_case("dm")) {
                    changed.insert(path.clone());
                    return true;
                }
                // Only an already resolved resource can reuse the source plan.
                // Any change to a directory, lookup miss, or included file
                // invalidates the candidate rather than guessing its role.
                if !old.source.is_dependency(path) && old.image.capture().is_some_and(|capture|
                    capture.resources.inputs.iter().any(|r| r.disk_path == *path))
                {
                    refresh_assets = true;
                    return true;
                }
                false
            });
            if reusable {
                inherited = Some(refreshed);
            } else {
                prior = None;
                seed = None;
                changed.clear();
            }
        }
        dm_profile::detail_mark("rd.validate", total);
        let epoch = prior.as_ref().map_or(1, |old| old.epoch.saturating_add(1));
        let batch = dmbc::input_snapshot::NativeSourceBatch::new(&inputs_capture);
        let revision = compiler.index_validated(&project, &batch, &defines, workers,
            prior.as_ref().or(seed).map(|p| &p.source), epoch, changed)?;
        dmbc::daemon_eprintln!("rd-compiler: shared physical reads={} generation_reads={}", batch.shared(), batch.generated());
        dm_profile::detail_mark("rd.index", total);
        if std::env::var_os("DMB_TIMINGS_DETAIL").is_some() {
            dmbc::daemon_eprintln!("rd-compiler: process accumulators {}", dm_profile::take_accumulated());
        }
        dmbc::daemon_eprintln!("rd-compiler: indexing phases={:?} acquisition={:?} refresh_assets={refresh_assets}", revision.phases, revision.acquired);
        dmbc::daemon_eprintln!("rd-compiler: worker time lookup/read/prepare={:?}", revision.acquisition_work);
        for warning in &revision.warnings {
            dmbc::diagnostics::count_warning(None);
            dmbc::daemon_eprintln!("{}:{}: warning: {}", warning.path.display(), warning.line, warning.message);
        }
        if dmbc::diagnostics::tally().warnings_fail() {
            return Err("warnings prevented native publication".into());
        }
        let mut alternate = prior.as_mut().and_then(|old| old.alternate.take());
        let stage = directory.with_file_name(format!(".rdstage-{}-{}", std::process::id(), now_ns()));
        std::fs::create_dir(&stage)?;
        let result = (|| -> Result<_, Box<dyn std::error::Error>> {
            use sha2::{Digest, Sha256};
            let manifest = stage.join("program.rdpack");
            let linked = retain && !refresh_assets && std::env::var_os("DMB_INSTALL_LINK").is_none_or(|v| v != "0");
            let mut patch = prior.as_ref().filter(|_| linked).and_then(|old|
                old.image.packed_edits(compiler, &old.source, &revision));
            if linked && patch.is_none() {
                // A previous layout may match even after a series of body edits.
                // Revalidate its own asset and negative lookup receipts, including
                // dependencies which disappeared from the more recent layout.
                if let Some(other) = alternate.as_ref() {
                    if let Some(edits) = other.image.packed_edits(compiler, &other.source, &revision) {
                        if let Ok((report, refreshed)) = other.inputs.validate(&generated_provider, false, now_ns()) {
                            if report.changed.iter().all(|p| other.source.contains_source(p)
                                && p.extension().is_some_and(|e| e.eq_ignore_ascii_case("dm"))
                                && refreshed.files().any(|f| f.path == *p)) {
                                inherited = Some(refreshed);
                                std::mem::swap(&mut prior, &mut alternate);
                                patch = Some(edits);
                                dmbc::daemon_eprintln!("rd-compiler: restored validated declaration layout");
                            }
                        }
                    }
                }
            }
            let structural = linked && patch.is_none();
            let extension = structural.then(|| {
                let old = prior.as_ref()?;
                if revision.declarations() <= old.source.declarations() { return None; }
                let mut candidate = None;
                let mut count = 0;
                let base = rustydream_image::pages::PackedBase {
                    manifest: &old.manifest.0, digest: old.manifest.1, changed: &[],
                };
                let stats = rustydream_image::pages::extend_packed(&manifest, base, old.rows, |delta| {
                    candidate = old.image.extend_layout(compiler, &old.source, &revision, old.rows, delta);
                    count = delta.procs.len();
                    candidate.as_ref().map(|_| ()).ok_or_else(|| std::io::Error::other("requires schema link"))
                }).ok()?;
                let archive = native_archive::link_verified(
                    &old.manifest.0.with_file_name("program.rsc"), &stage.join("program.rsc"), old.archive.1
                ).ok()?;
                Some((stats, archive, candidate?, count))
            }).flatten();
            let overlay = patch.and_then(|edits| {
                let old = prior.as_ref()?;
                let changed = edits.rows();
                let base = rustydream_image::pages::PackedBase {
                    manifest: &old.manifest.0,
                    digest: old.manifest.1,
                    changed: &changed,
                };
                let (pages, archive) = std::thread::scope(|scope| {
                    let source = old.manifest.0.with_file_name("program.rsc");
                    let dest = stage.join("program.rsc");
                    let expected = old.archive.1;
                    let task = scope.spawn(move || native_archive::link_verified(&source, &dest, expected));
                    let pages = rustydream_image::pages::overlay_packed(&manifest, base, old.rows, |i, row| {
                        edits.patch(i, row)
                    });
                    (pages, task.join().unwrap())
                });
                match pages.and_then(|p| archive.map(|a| (p, a))) {
                    Ok(pair) => Some((pair, edits, changed.len())),
                    Err(e) => {
                        dmbc::daemon_eprintln!("rd-compiler: packed overlay miss: {e}");
                        None
                    }
                }
            });
            let (mut stats, archive, mut candidate, identity, archive_key, rows) =
                if let Some((stats, archive, candidate, added)) = extension {
                    let mut old = prior.take().unwrap();
                    let key = old.archive.0;
                    let rows = old.rows + added;
                    old.image.compact(Default::default());
                    alternate = Some(old);
                    dmbc::daemon_eprintln!(
                        "rd-compiler: epoch={epoch} relink=false changed={added} parsed={} independent=true",
                        revision.parsed
                    );
                    (stats, archive, candidate.with_validated_reader(&batch), None, key, rows)
                } else if let Some(((stats, archive), edits, count)) = overlay {
                    let mut old = prior.take().unwrap();
                    old.image.compact(edits);
                    dmbc::daemon_eprintln!(
                        "rd-compiler: epoch={epoch} relink=false changed={count} parsed={} packed=true",
                        revision.parsed
                    );
                    (
                        stats,
                        archive,
                        old.image.with_validated_reader(&batch),
                        None,
                        old.archive.0,
                        old.rows,
                    )
                } else {
                    if linked && prior.is_some() {
                        dmbc::publish::PairStore::discard_native_link(&stage.join("program.rsc"));
                        if manifest.exists() {
                            std::fs::remove_file(&manifest)?;
                        }
                        let pages = stage.join(".rdpages");
                        if pages.exists() {
                            std::fs::remove_dir_all(pages)?;
                        }
                    }
                    if structural {
                        alternate = prior.take();
                        if let Some(old) = &mut alternate {
                            old.image.compact(Default::default());
                        }
                    }
                    let mut previous = prior
                        .as_ref()
                        .filter(|p| p.image.current().is_some())
                        .map(|p| p.manifest.clone());
                    let mut candidate = match prior.take() {
                        Some(old) => old.image.with_validated_reader(&batch),
                        None => rd_compiler::ProjectPublication::new(&batch),
                    };
                    if refresh_assets {
                        candidate.invalidate_resources();
                    }
                    let sealed = alternate.as_ref()
                        .filter(|old| structural && old.source.same_resource_plan(&revision))
                        .and_then(|old| native_archive::link_verified(
                            &old.manifest.0.with_file_name("program.rsc"), &stage.join("program.rsc"), old.archive.1
                        ).ok().map(|archive| (old,archive)));
                    if let Some((old,_)) = sealed {
                        candidate.relink_stable(compiler, &revision, &old.source, &old.image, old.rows)?;
                        previous = Some(old.manifest.clone());
                        dmbc::daemon_eprintln!("rd-compiler: retained verified resource bindings across layout change");
                    } else {
                        candidate.publish(compiler, &revision)?;
                    }
                    dmbc::daemon_eprintln!("rd-compiler: shared physical assets={}", batch.shared_assets());
                    dm_profile::detail_mark("rd.publish", total);
                    let build = candidate.current().ok_or("missing native image")?;
                    if std::env::var_os("DMB_TIMINGS_DETAIL").is_some() {
                        dmbc::daemon_eprintln!(
                            "rd-compiler: resources/layout_ready={:?} image collect/layout/bind/link={:?}",
                            candidate.parallel_phases,
                            build.link_phases
                        );
                    }
                    let identity = candidate.image_identity().ok_or("missing native image")?;
                    let sibling = retain.then(|| native_archive::sibling(&identity)).flatten();
                    let publication = &candidate;
                    let archive_key = sealed.map_or_else(|| native_archive::key(publication), |(old,_)| old.archive.0);
                    let sealed = sealed.map(|(_,archive)| archive);
                    dmbc::daemon_eprintln!(
                        "rd-compiler: epoch={epoch} relink={} changed={} parsed={}",
                        candidate.relinked(),
                        candidate.changed().len(),
                        revision.parsed
                    );
                    let (_, execution, _) = host.execution(workers, None)?;
                    // Pages use the admitted worker pool while the request thread writes
                    // the independent archive. The scope joins even on a failed write.
                    let (stats, archive) = execution.run(|executor| {
                        let mut archive = None;
                        let base = sibling.as_ref().or(previous.as_ref()).map(|(path, digest)| {
                            rustydream_image::pages::PackedBase {
                                manifest: path,
                                digest: *digest,
                                changed: if sibling.is_some() { &[] } else { candidate.changed() },
                            }
                        });
                        let pages = rustydream_image::pages::save_packed_shared(
                            &manifest,
                            &build.image,
                            base,
                            retain && std::env::var_os("DMB_INSTALL_LINK").is_none_or(|v| v != "0"),
                            |jobs| {
                                executor.scope(|scope| {
                                    for job in jobs {
                                        scope.spawn(move |_| job.run());
                                    }
                                    archive = Some(if let Some(archive) = sealed { Ok(archive) } else { native_archive::publish(
                                        publication,
                                        archive_key,
                                        &stage.join("program.rsc"),
                                        retain,
                                    ) });
                                });
                            },
                        );
                        Ok::<_, std::io::Error>((
                            pages?,
                            archive.ok_or_else(|| std::io::Error::other("archive writer skipped"))??,
                        ))
                    })??;
                    let rows = build.image.procs.len();
                    (stats, archive, candidate, Some(identity), archive_key, rows)
                };
            dm_profile::detail_mark("rd.bundle", total);
            dmbc::daemon_eprintln!(
                "native bundle: pages={} reused={} image_bytes={} asset_bytes={}",
                stats.created + stats.reused,
                stats.reused,
                stats.bytes_written,
                archive.0
            );
            dmbc::daemon_eprintln!(
                "native procedure pages: encoded={} skipped={}",
                stats.built_proc_pages,
                stats.skipped_proc_pages
            );
            dmbc::daemon_eprintln!("native archive: linked={} digest_reused=false", archive.2);
            let manifest_digest = Sha256::digest(std::fs::read(manifest)?);
            let descriptor = serde_json::json!({
                "version": 1,
                "entry": project.file_name().and_then(|v| v.to_str()),
                "defines": &defines,
                "bootstrap": bootstrap_catalog,
                "image": format!("{:x}", manifest_digest),
                "archive": format!("{:x}", sha2::digest::Output::<Sha256>::from(archive.1)),
            });
            std::fs::write(stage.join("program.target.json"), serde_json::to_vec(&descriptor)?)?;
            let admitted = runner_freshness::admit_captured(
                &inputs_capture,
                inherited.as_ref(),
                &input_provider,
                generated_paths,
            )?;
            input_provider.finish()?;
            inputs_capture.finish_prepared()?;
            dmbc::daemon::control::begin_publication()?;
            if directory.exists() {
                return Err("native output already exists".into());
            }
            std::fs::rename(&stage, directory)?;
            stats.commit_recipes();
            if retain {
                if candidate.has_stable_slots() { candidate.compact(Default::default()); } else if let Some(id) = identity {
                    if std::env::var_os("DMB_INSTALL_LINK").is_none_or(|v| v != "0") {
                        if host.native_parked.is_empty()
                            && native_archive::remember_image(
                                id,
                                directory.join("program.rdpack"),
                                manifest_digest.into(),
                            )
                        {
                            candidate.release_archive();
                        } else {
                            candidate.compact(Default::default());
                        }
                    }
                }
                native_archive::remember(archive_key, directory.join("program.rsc"), archive.1);
            }
            Ok((admitted, manifest_digest, candidate, (archive_key, archive.1), rows))
        })();
        if result.is_err() {
            dmbc::publish::PairStore::discard_native_link(&stage.join("program.rsc"));
            let _ = std::fs::remove_dir_all(&stage);
        }
        let (admitted, manifest_digest, candidate, archive, rows) = result?;
        dmbc::daemon_eprintln!(
            "rd-compiler: {} files, {} procedures, {:.3}s",
            revision.files,
            rows,
            total.elapsed().as_secs_f64()
        );
        if retain {
            host.native_revision = Some(Box::new(NativeRevision {
                project,
                defines,
                epoch,
                inputs: admitted,
                source: revision,
                alternate,
                archive,
                rows,
                manifest: (directory.join("program.rdpack"), manifest_digest.into()),
                image: candidate.with_validated_reader(()),
            }));
        }
        return Ok(BuildOutcome::NativeBundle { directory: directory.clone() });
    }
    let mut session = None;
    let mut pair_store = None;
    // Request-owned leases outlive the borrowed capture sink and cold compiler.
    // They are released only after the final immutable pair is published.
    let resource_outputs = std::sync::Mutex::new(ResourceOutputs::default());
    let mut resource_prior = None;
    let mut prior_outputs = None;
    // Source files read by the latest recorded build; offered to the parallel
    // input pass as speculative candidates (see NativeInputs::prepare_with_hints).
    let mut recorded_source_paths: Vec<PathBuf> = Vec::new();
    let mut memo_policy = 0;
    let mut facts_policy = 0;
    drop(input_context_profile);
    dm_profile::detail_mark("input_context", total);
    let session_profile = dm_profile::stage("session_validation");
    if serves_later {
        if let Some(root) = project.parent() {
            let (revision, _) = dmbc::daemon::checkout_revision(root);
            if progress_enabled { dmbc::daemon_eprintln!("native checkout revision: {revision}"); }
        }
        dm_profile::request_mark("session.watch_synced");
    }
    // Daemon sessions retain artifacts; only they outlive the request and may publish the cache batch afterwards.
    let defer_cache_batch = host.serves_later_requests();
    let compiler = if !no_cache || host.retains_artifacts() {
        let compiler = dmbc::daemon::compiler_identity()?;
        let mut policy_bytes = b"native-lowering-policy-v1\0".to_vec();
        policy_bytes.extend_from_slice(env!("DM_LOWERING_POLICY").as_bytes());
        policy_bytes.extend_from_slice(&engine_identity.to_le_bytes());
        policy_bytes.push(u8::from(bootstrap_catalog));
        // DbgFile/DbgLine are emitted only under DEBUG, so a DEBUG flip must not reuse memoized code.
        policy_bytes.push(u8::from(defines.contains_key("DEBUG")));
        memo_policy = xxhash_rust::xxh3::xxh3_128(&policy_bytes);
        // Facts caches (classification, modifier facts) do not read the DEBUG flag: without that byte the game and the
        // test variant, and any other define set, claim the same artifacts.
        policy_bytes.pop();
        facts_policy = xxhash_rust::xxh3::xxh3_128(&policy_bytes);
        Some(compiler)
    } else {
        None
    };
    let mut shared_proofs = None;
    let mut rejected_contents: Vec<(PathBuf, Option<u128>)> = Vec::new();
    if command == BuildCommand::Compile && !no_cache {
        let compiler = compiler.expect("configured compiler identity");
        let configuration = runner_configuration::session(
            &project,
            &defines,
            compiler,
            engine_identity,
            bootstrap_catalog,
        )?;
        let configured = dmbc::session::Session::from_locked(
            configuration,
            build_lock.take().expect("compile lock held"),
        )?;
        let store = dmbc::publish::PairStore::open(
            output_store
                .clone()
                .map(Ok)
                .unwrap_or_else(|| dmbc::publish::default_store_path(&project))?,
        )?;
        // A session with a patch base serves a record of another image than that base describes only when the records
        // already tried found more than one file re-stamped (a worktree switch, a state that came back): one re-stamped file is
        // a hot edit, which the patch path takes from the base, so a record of another image is ruled out from its manifest
        // before its inputs are proven (about 0.13 s a record). The newest record, usually the base's own image, is proven
        // first and counts them (`Validation::restamped`).
        let base_image = host.patch_base_image_hash();
        let mut restamped = 0usize;
        // An image request needs the whole-program units, which a stored session hit does not have: no record answers it.
        for id in configured.latest(if verification_capture || emit_image.is_some() { 0 } else { 4 })? {
            let _record_timer = progress_enabled.then(|| RecordTimer(id, Instant::now()));
            let other_images = restamped > 1;
            if let Some(mut validated) = configured
                .validate_filesystem_shared(
                    id,
                    exact_inputs,
                    now_ns(),
                    generated_paths,
                    |record| {
                        if recorded_source_paths.is_empty() {
                            recorded_source_paths = record
                                .inputs
                                .file_paths()
                                .filter(|path| {
                                    path.extension().is_some_and(|extension| {
                                        extension.eq_ignore_ascii_case("dm")
                                    })
                                })
                                .map(Path::to_path_buf)
                                .collect();
                        }
                        if prior_outputs.is_none() {
                            prior_outputs = record
                                .outputs
                                .as_ref()
                                .map(|outputs| std::sync::Arc::new(outputs.clone()));
                        }
                        if resource_prior.is_none() {
                            if let Some(manifest) = &record.resource_manifest {
                                resource_prior =
                                    Some((Some(record.pair), std::sync::Arc::new(manifest.clone())));
                            }
                        }
                        other_images
                            || base_image.is_none_or(|base| {
                                store.recorded_dmb_hash(record.pair).is_none_or(|image| image == base)
                            })
                    },
                    &mut shared_proofs,
                    &mut rejected_contents,
                    &mut restamped,
                )?
            {
                let pair_verification_started = Instant::now();
                if let Ok(pair) = store.verify(validated.record().pair, exact_inputs) {
                    // The patch base describes the last image this session built. A stored record that serves another image
                    // (an edit was reverted, or an earlier state came back) must not be answered as a hit while that base
                    // stays behind: every later edit would be compared with the wrong build and fall off the patch path. Leave
                    // this record and let the patch path take the change; its result becomes the new base.
                    if let Some(base_image) =
                        host.patch_base_image_hash().filter(|base| *base != pair.dmb_hash && !other_images)
                    {
                        dmbc::daemon_eprintln!(
                            "native session hit skipped: stored image {:032x} differs from the patch base image {:032x}; patching from the base",
                            pair.dmb_hash,
                            base_image
                        );
                        // Every older record is for an image the base does not describe either; validating them is wasted time.
                        break;
                    }
                    let pair_verification_seconds =
                        pair_verification_started.elapsed().as_secs_f64();
                    let output_validation_started = Instant::now();
                    let (outputs_match, output_rehashes) = validated.refresh_outputs_at(
                        &output_project,
                        &dmbc::input_snapshot::FileSystemInputs,
                        exact_inputs,
                        now_ns(),
                    )?;
                    let output_seconds = output_validation_started.elapsed().as_secs_f64();
                    let admission_started = Instant::now();
                    let inputs = &validated.record().inputs;
                    let subset = if serves_later && !exact_inputs && std::env::var_os("DMB_INPUTS_VERIFY").is_none() {
                        project.parent().and_then(|root| inputs.publication_recheck(root))
                    } else { None };
                    let recheck = subset.as_ref().unwrap_or(inputs);
                    runner_freshness::admit_live(recheck, generated_paths)?;
                    if progress_enabled {
                        dmbc::daemon_eprintln!("native publication recheck: files={}/{} elapsed={:.3}s",
                            recheck.files().count(), inputs.files().count(), admission_started.elapsed().as_secs_f64());
                    }
                    dmbc::daemon::control::begin_publication()?;
                    if !outputs_match {
                        store.install_exact(
                            pair.id,
                            &output_project.with_extension("dmb"),
                            &output_project.with_extension("rsc"),
                            &output_project.with_extension("dmb-pair.json"),
                            exact_inputs,
                        )?;
                    }
                    runner_report::replay_warnings(&validated.record().warnings)?;
                    if progress_enabled {
                        let timing = &validated.timings;
                        dmbc::daemon_eprintln!("native session validation: record={:.3}s bulk_capture={:.3}s input_validate={:.3}s pair={:.3}s outputs={:.3}s proofs={:?}", timing.record_decode.as_secs_f64(), timing.bulk_capture.as_secs_f64(), timing.input_validate.as_secs_f64(), pair_verification_seconds, output_seconds, timing.proofs);
                    }
                    let rehashed = validated.validation.rehashed;
                    if validated.validation.rehashed > 0 || output_rehashes > 0 || !outputs_match {
                        let mut record = validated.into_record();
                        if !outputs_match {
                            let mut outputs = dmbc::input_snapshot::InputSnapshot::new(now_ns());
                            for extension in ["dmb", "rsc", "dmb-pair.json"] {
                                output_digest::capture_output_digest(
                                    &mut outputs,
                                    &output_project.with_extension(extension),
                                )?;
                            }
                            record.outputs = Some(outputs);
                        }
                        configured.store(record)?;
                    }
                    dmbc::compile_stats::note_hit();
                    dmbc::daemon_eprintln!(
                        "native session hit: total={:.3}s rehashed={} pair={}",
                        total.elapsed().as_secs_f64(),
                        rehashed,
                        pair.name()
                    );
                    // The client's build summary line, as a whole compile writes it (a one-shot client has no daemon record line).
                    dmbc::daemon_eprintln!(
                        "native compile: total={:.3}s session=hit rehashed={} DMB={} RSC={} pair={}",
                        total.elapsed().as_secs_f64(),
                        rehashed,
                        pair.dmb_bytes,
                        pair.rsc_bytes,
                        pair.name()
                    );
                    let _ = dmbc::telemetry::save(
                        &project,
                        "last-run",
                        &serde_json::json!({"session_hit":true,"seconds":total.elapsed().as_secs_f64(),"rehashed":rehashed,"pair":pair.name()}),
                    );
                    let store_path = std::fs::canonicalize(store.root_path())?;
                    return Ok(BuildOutcome::Published {
                        publication_proof: None,
                        pair,
                        store: store_path,
                        output_project,
                        session_hit: true,
                        seconds: total.elapsed().as_secs_f64(),
                    });
                }
            }
        }
        session = Some(configured);
        pair_store = Some(store);
    }
    if serves_later && dmbc::fs_watch::enabled() {
        let (hits, misses) = dmbc::fs_watch::counters();
        dmbc::daemon_eprintln!("native fs watch: directory proofs cached={hits} captured={misses}");
    }
    stamped_provider.adopt(shared_proofs.clone());
    drop(session_profile);
    dm_profile::detail_mark("session_validation", total);
    let engine_profile = dm_profile::stage("engine_capture");
    // An authenticated unchanged session needs no decoded engine or bootstrap
    // catalog. The key above pins exact engine bytes and this compiler/policy.
    let engine_capture = engine_bytes
        .map(|bytes| host.engine(project.clone(), defines.clone(), bootstrap_catalog, bytes))
        .transpose()?;
    if engine_capture.is_none() {
        host.clear_regions();
    }
    // The variant's stored patch base (`dmbc::variant_spill`): this cache root's spill directory and this project, defines
    // and compiler policy's file.
    let spill_target = (!no_cache && dmbc::variant_spill::enabled())
        .then(|| cache_root.clone().map_or_else(dm_cache::Cache::default_root, Ok).ok())
        .flatten()
        .map(|root| {
            (
                dmbc::variant_spill::directory(&root),
                dmbc::variant_spill::key(&project, &defines, memo_policy),
            )
        });
    let _cache_batch_attempt = memo_cache.as_ref().map(|cache| cache.batch_attempt());
    // The shared handle stays unopened until resident fallback or computed staging.
    let cache_snapshot = memo_cache.clone();
    let cache_publisher: Option<Arc<dmbc::lowering_memo::CachePublisher>> =
        memo_cache.as_ref().map(|cache| {
            let cache = Arc::clone(cache);
            Arc::new(move |records: Vec<dm_cache::Record>| cache.append_records(records))
                as Arc<dmbc::lowering_memo::CachePublisher>
        });
    // The variant's stored link session (`dmbc::link_session_store`), in the same directory and under the same variant key
    // as the stored patch base; read by a host without a link session of this policy, written when the session is dropped.
    let link_store_target = (!no_cache && !verification_capture)
        .then(|| cache_root.clone().map_or_else(dm_cache::Cache::default_root, Ok).ok())
        .flatten()
        .map(|root| {
            (
                dmbc::variant_spill::directory(&root),
                dmbc::variant_spill::key(&project, &defines, memo_policy),
            )
        });
    host.restore_link_session(memo_policy, link_store_target);
    let procedure_memo = host
        .procedure_memo(memo_policy, facts_policy, cache_snapshot.clone(), publishable_artifacts)
        .map(|memo| {
            let mut memo = memo.with_explanation_limit(131072).with_facts_policy(facts_policy);
            match &cache_publisher {
                Some(publisher) => memo.with_publisher(Arc::clone(publisher)),
                None => memo,
            }
        });
    let retention_status = host.retention_status();
    let expansion_memo = cache_snapshot.clone().map(|snapshot| {
        // Keep the engine and define-mode fences. A link/ABI or publication
        // change must not make every declaration a fresh parse.
        let mut fragments = env!("DM_FRAGMENT_POLICY").as_bytes().to_vec();
        fragments.extend_from_slice(&engine_identity.to_le_bytes());
        fragments.push(u8::from(bootstrap_catalog));
        fragments.push(u8::from(defines.contains_key("DEBUG")));
        let memo = dmbc::expansion_memo::DiskExpansionMemo::with_lazy_disk(
            xxhash_rust::xxh3::xxh3_128(&fragments), snapshot,
        );
        match &cache_publisher {
            Some(publisher) => memo.with_publisher(Arc::clone(publisher)),
            None => memo,
        }
    });
    let map_memo = host
        .map_memo(memo_policy, cache_snapshot.clone(), publishable_artifacts)
        .map(|memo| match &cache_publisher {
            Some(publisher) => memo.with_publisher(Arc::clone(publisher)),
            None => memo,
        });
    let seed = engine_capture
        .as_ref()
        .map(|capture| capture.frontend_seed());
    drop(engine_profile);
    dm_profile::detail_mark("engine_capture", total);
    let frontend_context_profile = dm_profile::stage("request.frontend_context");
    let progress = |event: dm_tree::frontend::FrontendProgress| {
        dmbc::daemon_eprintln!(
            "frontend {:?} {:?}: {:.3}s {}/{}",
            event.stage,
            event.kind,
            event.elapsed.as_secs_f64(),
            event.completed_items,
            event.total_items
        );
    };
    // One request-local execution boundary spans input capture, parsing, ABI,
    // lowering and linking. Its Drop joins workers before the CLI profiler ends.
    // The declaration sets of the variant's stored bases: the front end's predecessors when it has no tree of its own.
    let mut predecessor_hints = Vec::new();
    let generation = host.generation(memo_policy).map(|owner| {
        if let Some((directory, key)) = &spill_target {
            owner.attach_spill(directory.clone(), *key);
            predecessor_hints = owner.stored_declaration_sets();
        }
        owner.for_request(publishable_artifacts)
    });
    let resource_owner = if !verification_capture {
        host.resources()
    } else {
        None
    };
    let resource_configuration = crate::runner_host::resources::Configuration {
        policy: memo_policy,
        project: project.clone(),
        defines: defines.clone(),
        output: output_project.clone(),
        store: output_store.clone(),
        generated: generated_paths.clone(),
    };
    let mut native_archive = None;
    if let Some(hint) = resource_owner
        .as_ref()
        .and_then(|owner| owner.hint(&resource_configuration))
    {
        resource_prior = Some((hint.pair, std::sync::Arc::clone(&hint.manifest)));
        prior_outputs = hint.outputs.clone();
        native_archive = hint.native.clone();
    }
    let host_facts = host.host_facts();
    let query_db = host.retains_artifacts().then(|| std::sync::Arc::clone(host.query_db()));
    let (frontend_memo, execution, mut semantic_state) = host.execution(
        workers,
        expansion_memo
            .as_ref()
            .map(|memo| memo as &dyn dm_preprocess::regions::ExpansionMemo),
    )?;
    // One-shot compilation uses the same named declaration receipt issuer as
    // retained sessions. This owner lasts for this request only: disabling
    // caches must not change which semantic answers the compiler can prove.
    let mut request_semantic = dm_tree::frontend::RetainedSemanticTree::one_shot();
    let semantic_state = semantic_state
        .as_deref_mut()
        .unwrap_or(&mut request_semantic);
    semantic_state.attach_store(tree_disk.clone().map(|disk| disk as Arc<dyn dm_tree::frontend::StoredTrees>));
    if tree_disk.is_some() && !predecessor_hints.is_empty() {
        semantic_state.hint_predecessors(predecessor_hints);
    }
    let declaration_request = semantic_state.begin_declaration_request(publishable_artifacts);
    let execution_result = execution.run(|executor| -> Result<BuildOutcome, Box<dyn std::error::Error>> {
    dmbc::daemon::control::checkpoint()?;
    let input_preparation_seconds;
    let frontend_result = {
        let preparation_start = Instant::now();
        drop(frontend_context_profile);
        dm_profile::detail_mark("frontend_context", total);
        let input_profile = dm_profile::stage("input_scan");
        let mut hints = inputs_capture.previous_prepared_paths();
        if hints.is_empty() {
            hints = std::mem::take(&mut recorded_source_paths);
        }
        // A restored plan may contain thousands of nested includes fetched by
        // the ordered provider. Neither the manifest nor an evicted preparation
        // cache proves that the query database has ever seen their contents.
        let previous = semantic_state.previous_frontend(&project, &defines);
        if let Some(frontend) = &previous {
            hints.extend(frontend.plan.occurrences.iter()
                .filter(|file| !file.suppressed)
                .map(|file| file.path.as_ref().clone()));
        }
        if progress_enabled && !hints.is_empty() {
            dmbc::daemon_eprintln!("native input preparation hints: {} previously prepared paths", hints.len());
        }
        let inputs = match dmbc::native_inputs::NativeInputs::prepare_recorded(
            &project,
            &inputs_capture,
            executor,
            |canonical, manifest| {
                if previous.is_none() && hints.is_empty() {
                    if let Some(paths) = check_store.as_ref().and_then(|store|
                        dmbc::query_db::revision_disk::restore(store, canonical, &defines, manifest)) {
                        dmbc::daemon_eprintln!("native revision: restored {} input paths", paths.len());
                        return paths;
                    }
                }
                hints
            },
        ) {
            Ok(inputs) => Some(inputs),
            Err(dmbc::native_inputs::NativeInputError::RequiredSourceRead { .. }) => None,
            Err(dmbc::native_inputs::NativeInputError::InternalPreparation { message }) => {
                return Err(dmbc::request_failure::RequestFailure::internal(format!("native internal: {message}")).into())
            }
        };
        input_preparation_seconds = preparation_start.elapsed().as_secs_f64();
        drop(input_profile);
        dm_profile::detail_mark("input_scan", total);
        let source_context_profile = dm_profile::stage("request.source_context");
        if progress_enabled {
            dmbc::daemon_eprintln!(
                "native input preparation: {:.3}s {:?} {}",
                input_preparation_seconds,
                inputs.as_ref().map(|inputs| inputs.stats()),
                inputs_capture.preparation_report()
            );
        }
        let mut delta_valid = false;
        if let (Some(inputs), Some(query_db)) = (&inputs, &query_db) {
            let _timer = dm_profile::detail_timer("query_db.revise");
            let mut configuration = format!("{project:?}\0{defines:?}\0").into_bytes();
            configuration.extend_from_slice(&memo_policy.to_le_bytes());
            configuration.push(u8::from(bootstrap_catalog));
            match query_db.revise_checkout(project.parent().unwrap_or(std::path::Path::new("")), inputs.sources(), dm_query::hash_bytes(&configuration)) {
                Ok(revision) => {
                    dmbc::daemon_eprintln!("native query db: {revision:?}");
                    delta_valid = previous.as_ref().is_none_or(|frontend| {
                        frontend.plan.occurrences.iter().all(|file| {
                            file.suppressed || inputs.sources().get(file.path.as_path()).is_some()
                        })
                    });
                }
                Err(error) => dmbc::daemon_eprintln!("native query db: {error:?}"),
            }
        }
        let empty = dm_preprocess::regions::prepared_source::PreparedSources::default();
        let provider = match &inputs {
            Some(inputs) => {
                let provider = inputs.provider(&inputs_capture);
                match &query_db {
                    // The frontend asks the database which sources changed since its last plan.
                    Some(db) if delta_valid => provider.with_changes(&**db),
                    _ => provider,
                }
            }
            None => dm_preprocess::regions::prepared_source::PreparedSourceProvider::new(
                &empty,
                &inputs_capture,
            ),
        };
        let batch = |paths: &[std::path::PathBuf]| {
            // An unavailable speculative batch falls back to the ordinary
            // ordered provider. Never interpret a read error as an absent file.
            let started = std::time::Instant::now();
            let result = dmbc::native_inputs::NativeInputs::active_includes(&inputs_capture, executor, paths);
            if progress_enabled {
                dmbc::daemon_eprintln!("native active includes: files={} elapsed={:.3}s", paths.len(), started.elapsed().as_secs_f64());
            }
            result.unwrap_or_default()
        };
        let provider = if verification_capture { provider } else { provider.with_batches(&batch) };
        // Only requested captures enter the semantic model. Release unused
        // speculative preparations before maps, resources and lowering begin.
        drop(source_context_profile);
        dm_profile::detail_mark("source_context", total);
        let _frontend_profile = dm_profile::stage("frontend");
        dm_tree::frontend::build_with_executor_and_semantic_state(
            &project,
            &provider,
            &defines,
            dm_tree::frontend::FrontendConfig {
                workers,
                engine: seed,
                observer: progress_enabled.then_some(&progress),
            },
            frontend_memo
                .as_ref()
                .map(|memo| memo as &dyn dm_preprocess::regions::ExpansionMemo),
            executor,
            Some(&mut *semantic_state),
        )
    };
    dm_profile::detail_mark("frontend", total);
    let frontend_handoff_profile = dm_profile::stage("request.frontend_handoff");
    dmbc::daemon::control::checkpoint()?;
    let frontend = dm_tree::frontend::FrontendRevision::new(match frontend_result {
        Ok(frontend) => frontend,
        Err(mut diagnostics) => {
            dmbc::diagnostics::refine(&mut diagnostics);
            dmbc::diagnostics::write_diagnostics(&mut dmbc::daemon::stderr_writer(), &diagnostics)?;
            let kind = dmbc::diagnostics::failure_kind(diagnostics.iter().map(|diagnostic| diagnostic.kind));
            // Source errors are fully reported above and by the summary line.
            let message = if kind == dmbc::request_failure::FailureKind::Source { "" } else { "source analysis did not produce a complete declaration model" };
            let failure = dmbc::request_failure::RequestFailure {
                kind,
                message: message.into(),
            };
            return Err(failure.into());
        }
    });
    dm_profile::request_mark("frontend.revision");
    // The durable index seeds a newly created host. Retained hosts already
    // have the complete, authoritative include plan. Never make a warm edit
    // walk the tree to publish another speculative path list.
    if semantic_state.previous_frontend(&project, &defines).is_none() {
        if let Some(store) = &check_store {
            dmbc::query_db::revision_disk::stage(store, &project, &defines, &frontend);
        }
    }
    if serves_later {
        // The next request adopts this revision's unchanged include subtrees and regions.
        let _timer = dm_profile::detail_timer("frontend.remember");
        semantic_state.remember_frontend(&project, &defines, frontend.clone());
    }
    if progress_enabled {
        dmbc::daemon_eprintln!("native directive lookups: {}", crate::runner_host::memo_lookups_report());
    }
    {
        // DreamMaker rejects these; the native pipeline would accept them.
        let source_errors = dmbc::source_checks::check_with_store(&frontend, check_store.as_deref());
        if !source_errors.is_empty() {
            dmbc::diagnostics::write_diagnostics(&mut dmbc::daemon::stderr_writer(), &source_errors)?;
            dmbc::diagnostics::write_local_warnings(&mut dmbc::daemon::stderr_writer(), &frontend)?;
            return Err(dmbc::request_failure::RequestFailure::source("").into());
        }
        dm_profile::request_mark("frontend.source_checks");
        // Source inputs the retained output is compared with (`dmbc::retained_output`): the
        // program text outside bodies, positions and per-body digests of this frontend. Only the patchers read them (and the
        // patch base built from them at publication), so with the patchers off none is captured.
        let patch_shape = generation
            .as_ref()
            .filter(|_| !native_bundle && !verification_capture && dmbc::retained_output::patchers_enabled())
            .map(|_| Arc::new(dmbc::retained_output::SourceShape::capture(&frontend, executor)));
        dm_profile::request_mark("patch.source_shape");
        let mut frontend_report = runner_report::FrontendReport::capture(&frontend);
        frontend_report.capture_metadata(Some(&*semantic_state));
        let retained_engine = engine_capture
            .as_ref()
            .ok_or("compile requires captured engine")?;
        let bytes = &retained_engine.bytes;
        let engine = &retained_engine.snapshot;
        crate::runner_retained_census::emit_frontend(&frontend, Some(&*semantic_state),
            frontend_memo.as_ref().map(|memo| memo as &dyn dm_preprocess::regions::ExpansionMemo),
            prepared_sources.as_deref(),
        )?;
        crate::runner_retained_census::emit(Some(&*semantic_state))?;
        if progress_enabled {
            dmbc::daemon_eprintln!(
                "native captured facts started: {} types, {} members, {} bodies",
                frontend.snapshot.tree.types().len(),
                frontend.snapshot.tree.members().len(),
                frontend.bodies.len()
            );
        }
        let facts_started = Instant::now();
        drop(frontend_handoff_profile);
        dm_profile::detail_mark("frontend_handoff", total);
        let facts_profile = dm_profile::stage("captured_facts");
        let (host, scalar) = runner_facts::prepare_retained(&frontend, retained_engine, host_facts.as_deref())?;
        let defaults = dmbc::compile_driver::map_defaults(&scalar)?;
        drop(scalar);
        dmbc::heap_census::emit_if_enabled("captured_facts.ready", |census| {
            census.frontend(&frontend);
            host.census(census);
        })?;
        let facts_seconds = facts_started.elapsed().as_secs_f64();
        drop(facts_profile);
        dm_profile::detail_mark("captured_facts", total);
        let nontext_context_profile = dm_profile::stage("request.nontext_context");
        let nontext_started = Instant::now();
        drop(nontext_context_profile);
        let nontext_profile = dm_profile::stage("resources_maps");
        dmbc::daemon::control::checkpoint()?;
        if progress_enabled {
            dmbc::daemon_eprintln!("native resources and maps started");
        }
        let captured_engine = byond_dmb::dmb::Dmb::from_bytes(bytes)?;
        // Output storage is independent of compiler memo policy. Failure here
        // disables this memory optimization; publication still reports the
        // ordinary output error after all source/semantic diagnostics succeed.
        if pair_store.is_none() {
            if let Ok(path) = output_store
                .clone()
                .map(Ok)
                .unwrap_or_else(|| dmbc::publish::default_store_path(&project))
            {
                pair_store = dmbc::publish::PairStore::open(path).ok();
            }
        }
        let write_pages = |path: &std::path::Path, image: &rustydream_image::ProgramImage, bodies: Option<&dyn rustydream_image::pages::ProcedureSource>| {
            let page_root = (native_bundle && !no_cache && !verification_capture)
                .then(|| cache_root.clone().map_or_else(dm_cache::Cache::default_root, Ok).ok()).flatten();
            rustydream_image::pages::save_generated(path, image, page_root.as_deref(), bodies, emit_image.as_deref(), |jobs| {
                executor.scope(|scope| {
                    for job in jobs {
                        scope.spawn(move |_| job.run());
                    }
                });
            })
        };
        let resource_destination = output_project.with_extension("rsc");
        let resource_sink = pair_store.as_ref().map(|store| OutputResourceSink {
            store,
            exact: exact_inputs,
            destination: (!native_bundle).then_some(resource_destination.as_path()),
            outputs: &resource_outputs,
        });
        let roots = retained_engine
            .frontend_seed()
            .hierarchy
            .parents
            .iter()
            .map(|(id, _)| *id)
            .collect();
        let capture_observer = |measurement: dmbc::captured_non_text_driver::CaptureMeasurement| {
            if progress_enabled {
                dmbc::daemon_eprintln!(
                    "native nontext {:?}: {:.3}s success={}",
                    measurement.stage, measurement.seconds, measurement.succeeded
                );
            }
        };
        let admit_resources = |demand: &dm_resources::capture::ResourceDemand| {
            let Some((_prior_pair, manifest)) = resource_prior.as_ref() else {
                return Ok(None);
            };
            let Some(store) = pair_store.as_ref() else {
                return Ok(None);
            };
            let proof_started = std::time::Instant::now();
            let proof_profile = dm_profile::stage("resources.filesystem_proofs");
            // The directory proofs session validation captured at the start of this request already
            // cover the previous build's inputs, resource files included (paths outside them fall back
            // to live handling inside the proofs). Publication restats every captured input live, so
            // a file that moves between that capture and now still rebuilds.
            let raw_proofs = match &shared_proofs {
                Some(shared) => std::sync::Arc::clone(shared),
                None => std::sync::Arc::new(
                    manifest.filesystem_proofs().map_err(|error| error.to_string())?,
                ),
            };
            let proofs = dmbc::input_snapshot::GeneratedOutputInputs::new(&*raw_proofs, generated_paths.iter().cloned());
            drop(proof_profile);
            dmbc::daemon_eprintln!(
                "native resource FilesystemProofCapture: {:.3}s",
                proof_started.elapsed().as_secs_f64()
            );
            let observer = |measurement: dmbc::resource_manifest::ResourceValidationMeasurement| {
                dmbc::daemon_eprintln!(
                    "native resource {:?}: {:.3}s",
                    measurement.stage, measurement.seconds
                );
            };
            manifest
                .validate_observed(
                    memo_policy,
                    demand,
                    &proofs,
                    dmbc::resource_manifest::ObservedValidation {
                        exact: exact_inputs,
                        now: now_ns(),
                    },
                    |identity| {
                        match store.verify_resource_pinned(identity, exact_inputs) {
                            Ok(pin) => {
                                resource_outputs
                                    .lock()
                                    .unwrap_or_else(|error| error.into_inner())
                                    .pins
                                    .push(pin);
                                Ok(true)
                            }
                            Err(_) => Ok(false),
                        }
                    },
                    Some(&observer),
                )
                .map_err(|error| error.to_string())
        };
        let resource_journal_admission = std::sync::Mutex::new(None);
        let capture_resource_evidence = |demand: &dm_resources::capture::ResourceDemand,
            resources: &dm_resources::capture::CapturedResources, extra: &dmbc::assets::ExtraAssets| {
            let policy = dm_resources::encoding::byond516_raw_policy();
            let receipt = dmbc::resource_journal_coverage::admit_recorded_demand(
                &input_provider, demand, resources,
                dm_resources::capture::CaptureConfig { policy: &policy,
                    encoded: &extra.encoded_skins, additional: &extra.skins },
                dmbc::resource_journal_coverage::CoverageLimits {
                    candidate_reads: 262_144, source_payload_bytes: 512 * 1024 * 1024,
                },
            );
            *resource_journal_admission.lock().unwrap_or_else(|error| error.into_inner()) = Some(receipt);
        };
        let mut nontext =
            dmbc::captured_non_text_driver::capture_with_resource_reuse_on_executor_with_sink_and_evidence(
                &frontend,
                &inputs_capture,
                &inputs_capture,
                host,
                &captured_engine,
                &roots,
                &defaults,
                Some(&capture_observer),
                map_memo.as_ref(),
                Some(&admit_resources),
                executor,
                resource_sink
                    .as_ref()
                    .map(|sink| sink as &dyn dmbc::assets::ResourceArchiveSink),
                verification_capture.then_some(&capture_resource_evidence
                    as dmbc::captured_non_text_driver::ResourceCaptureEvidence<'_>),
            )?
            .into_prepared(&frontend)?;
        // The alias roster a retained output is stored with (a later patch tells a changed resource by it).
        let resource_roster = Arc::clone(&nontext.stage().resources().roster);
        // Only this one-shot request discards expansion execution inputs. No
        // revision issuance exists yet; shared revisions retain their full plan.
        let frontend = frontend.try_into_compile_only().unwrap_or_else(|full| full);
        // Nontext capture owns the resolver, captured resources/maps and defaults
        // it needs. These inputs are not borrowed by its returned bundle.
        drop(defaults);
        drop(roots);
        drop(captured_engine);
        let nontext_seconds = nontext_started.elapsed().as_secs_f64();
        drop(nontext_profile);
        dm_profile::detail_mark("resources_maps", total);
        let linking_inputs_started = Instant::now();
        let linking_inputs_profile = dm_profile::stage("linking_inputs");
        let mut links = retained_engine.link_overlay()?;
        // Base sections (`LinkInventory::close_section`): the link session diffs only a producer whose rows changed.
        links.inventory.close_section("engine");
        nontext.extend_inventory(&mut links.inventory)?;
        links.inventory.close_section("nontext");
        let artifacts = std::mem::take(&mut nontext.artifacts);
        let linking_inputs_seconds = linking_inputs_started.elapsed().as_secs_f64();
        drop(linking_inputs_profile);
        dm_profile::detail_mark("linking_inputs", total);
        let compilation_profile = dm_profile::stage("request.compilation");
        let compilation_started = Instant::now();
        if progress_enabled {
            dmbc::daemon_eprintln!("native compilation started");
        }
        let cold_observer = |measurement: dmbc::cold::ColdMeasurement| {
            dmbc::daemon_eprintln!(
                "native cold {:?}: {:.3}s success={:?}",
                measurement.stage,
                measurement.elapsed.as_secs_f64(),
                measurement.succeeded
            );
        };
        // One immutable captured host for this compile. Consumer read recording
        // remains outside this optimization, including on memo hits.
        dmbc::daemon::control::checkpoint()?;
        // Every input is captured now; prove freshness while compilation runs.
        let snapshot_memo = runner_freshness::SnapshotMemo::default();
        let early_admission = match snapshot_memo.get(&inputs_capture, nontext.retained_resource_inputs()) {
            Ok(inputs) => Some(runner_freshness::EarlyAdmission::start(inputs, &input_provider, generated_paths)),
            Err(error) => {
                dmbc::daemon_eprintln!("native early admission skipped: {error}");
                None
            }
        };
        dm_profile::request_mark("patch.early_admission_started");
        if generation.is_none() {
            dmbc::compile_stats::note_full("no retained generation (cold session)");
        }
        dm_profile::request_mark("patch.attempted");
        // An incremental output claims nothing it reused in the procedure memo;
        // publishing its request lease would replace (evict) every resident record.
        let incremental = std::cell::Cell::new(false);
        let reload_delta = std::cell::Cell::new(None);
        let mut native_candidate = None;
        let compile_result = { (|| {
            let values = dmbc::type_values::CapturedTypeValues::pinned(&frontend, engine)
                .map_err(dmbc::cold::ColdError::RuntimeTypeValues)?;
            let values = dmbc::resource_values::CapturedResourceValues::new(
                &values,
                &nontext.resolver,
                nontext.resource_search_context,
            );
            let compilation_resolver = dm_ir::MemoResolver::new(
                &nontext.resolver,
                std::env::var("DMB_RESOLVER_MEMO_ENTRIES")
                    .ok()
                    .and_then(|value| value.parse().ok())
                    // A full compile asks about 4.2M queries, 0.9M of them distinct. At the old 64k budget 88 % of the
                    // asks missed, and replaying cached procedures re-resolved their reads (41 CPU-s on a fresh
                    // session); 2M entries retain every distinct answer (about 80 MB for the request).
                    .unwrap_or(2_097_152),
            );
            // The retained output this request may build on incrementally.
            // An image request builds from the whole program's units, which a patch of the retained output does not hold.
            let retained = match (&generation, &patch_shape) {
                (Some(generation), Some(shape)) if emit_image.is_none() => snapshot_memo
                    .get(&inputs_capture, nontext.retained_resource_inputs())
                    .ok()
                    .map(|inputs| dmbc::retained_output::RetainedOutput {
                        generation,
                        shape,
                        inputs,
                        archive: nontext.archive_identity(),
                        resources: nontext.stage().resources(),
                    }),
                _ => None,
            };
            let prepared = dmbc::compile_driver::prepare_revision_observed_with_memo_on_executor(
                &frontend,
                &compilation_resolver,
                engine,
                bytes,
                links,
                &values,
                Some(nontext.resource_search_context),
                artifacts,
                Some(nontext.stage()),
                executor,
                progress_enabled.then_some(&cold_observer),
                procedure_memo.as_ref(),
                retained,
                if native_bundle { dmbc::cold::Backend::NativePages } else { dmbc::cold::Backend::Compatibility },
            )?;
            let mut prepared = match prepared {
                dmbc::cold::Prepared::Full(prepared) => prepared,
                dmbc::cold::Prepared::Incremental(_) if emit_image.is_some() => {
                    return Err(dmbc::cold::ColdError::InitializerInvariant(
                        "--emit-image needs a whole-program compile, but this request was patched from a retained output (an image request must not take the patch path)".into(),
                    ));
                }
                dmbc::cold::Prepared::Incremental(patched) => {
                    incremental.set(true);
                    dmbc::retained_output::note_applied(&project);
                    drop(compilation_resolver);
                    let (resolver, _stage, publication) = nontext.into_composition_parts();
                    let patched = *patched;
                    reload_delta.set(patched.reload_delta);
                    drop(resolver);
                    let explanations = runner_report::explanations(&frontend, None);
                    drop(frontend);
                    return Ok::<_, dmbc::cold::ColdError>((
                        Some(dmbc::cold::ColdOutput {
                            dmb: patched.dmb,
                            timings: Default::default(),
                            warnings: patched.warnings,
                            startup: None,
                        }),
                        publication,
                        explanations,
                        None,
                    ));
                }
            };
            dm_profile::request_mark("compilation.prepared");
            if progress_enabled {
                dmbc::daemon_eprintln!("native resolver memo: {:?}", compilation_resolver.stats());
            }
            let explanations = runner_report::explanations(&frontend, procedure_memo.as_ref());
            let owned_values = Arc::new(
                dmbc::resource_values::PreparedResourceValues::capture(&values, &prepared.domains())
                    .with_project_name(&project),
            );
            // Opt-in live request boundary: the memo is not a retained host
            // owner. Shared declaration payloads deduplicate against frontend;
            // private memo table backing remains explicitly unknown.
            dmbc::heap_census::emit_if_enabled("request_resolver_memo.before_drop", |census| {
                census.frontend(&frontend);
                census.resolver_memo(&compilation_resolver);
            }).map_err(|error| dmbc::cold::ColdError::InitializerInvariant(
                format!("request resolver memo census: {error}")))?;
            drop(compilation_resolver);
            let (resolver, output_stage, publication) = nontext.into_composition_parts();
            drop(resolver);

            let patch_records = patch_shape.as_ref().and_then(|_| prepared.take_patch_records()).map(|(records, warnings)| {
                (dmbc::retained_output::OutputBase::unit_digests(records), warnings, prepared.retained_statics())
            });
            if let Some(path) = &emit_image {
                // The runtime's image, straight from the pre-link units (no table assignment, no `.dmb`).
                let started = std::time::Instant::now();
                let (image, notes, bodies) = prepared
                    .prepare_image(bytes, owned_values.as_ref(), Some(&output_stage), Some(executor), native_bundle)
                    .map_err(|e| dmbc::cold::ColdError::InitializerInvariant(format!("program image: {e}")))?;
                let built = started.elapsed();
                if native_bundle {
                    if progress_enabled || dm_profile::detail_enabled() {
                        dmbc::daemon_eprintln!("native image: types={} procs={} elapsed={:.3}s",
                            image.types.len(), image.procs.len(), built.as_secs_f64());
                        for part in &notes {
                            dmbc::daemon_eprintln!("native image: {part}");
                        }
                    }
                    native_candidate = Some((image, bodies, prepared.into_image_warnings()));
                    return Ok((None, publication, explanations, None));
                }
                if path.extension().is_some_and(|ext| ext == "rdpack") {
                    let stats = write_pages(path, &image, None)
                        .map_err(|e| dmbc::cold::ColdError::InitializerInvariant(format!("native pages {}: {e}", path.display())))?;
                    dmbc::daemon_eprintln!("native image pages: created={} reused={} bytes_written={}", stats.created, stats.reused, stats.bytes_written);
                } else {
                    let file = std::fs::File::create(path).map_err(|e| {
                        dmbc::cold::ColdError::InitializerInvariant(format!("program image {}: {e}", path.display()))
                    })?;
                    let mut out = std::io::BufWriter::with_capacity(1 << 20, file);
                    image
                        .save(&mut out)
                        .and_then(|()| std::io::Write::flush(&mut out))
                        .map_err(|e| dmbc::cold::ColdError::InitializerInvariant(format!("program image {}: {e}", path.display())))?;
                }
                dmbc::daemon_eprintln!(
                    "program image: {} types, {} procs, {} instructions, built from units in {:.3}s, written in {:.3}s to {}",
                    image.types.len(),
                    image.procs.len(),
                    image.instruction_count(),
                    built.as_secs_f64(),
                    (started.elapsed() - built).as_secs_f64(),
                    path.display()
                );
                for part in &notes {
                    dmbc::daemon_eprintln!("program image: {part}");
                }
            }
            let composition = prepared.seal(
                &frontend,
                Arc::clone(bytes),
                owned_values,
                Some(Box::new(output_stage)),
            )?;
            dm_profile::request_mark("compilation.sealed");
            // The sealed composition retains exact output facts and no source owners.
            drop(frontend);
            dm_profile::request_mark("compilation.frontend_dropped");
            let output =
                composition.compose_with_generation(executor, progress_enabled.then_some(&cold_observer), generation.as_deref())?;
            Ok::<_, dmbc::cold::ColdError>((Some(output), publication, explanations, patch_records))
        })() };
        if progress_enabled && compile_result.is_err() {
            dmbc::daemon_eprintln!("native failed stages: input_preparation={:.3}s frontend={:.3}s captured_facts={:.3}s resources_maps={:.3}s linking_inputs={:.3}s compilation={:.3}s total={:.3}s",
                input_preparation_seconds, frontend_report.frontend_seconds, facts_seconds, nontext_seconds,
                linking_inputs_seconds, compilation_started.elapsed().as_secs_f64(),
                total.elapsed().as_secs_f64());
        }
        let built_on_retained = incremental.get();
        let (output, publication, explanations, patch_records) = match compile_result {
            Ok(output) => output,
            Err(dmbc::cold::ColdError::Lowering(diagnostics)) => {
                dmbc::diagnostics::write_lowering_diagnostics(
                    &mut dmbc::daemon::stderr_writer(),
                    &diagnostics,
                )?;
                let kind = dmbc::diagnostics::failure_kind(diagnostics.iter().map(|diagnostic| diagnostic.kind));
                // Source errors are fully reported above and by the summary line.
                let message = if kind == dmbc::request_failure::FailureKind::Source { "" } else { "native lowering did not produce a complete executable" };
                let failure = dmbc::request_failure::RequestFailure {
                    kind,
                    message: message.into(),
                };
                return Err(failure.into());
            }
            Err(dmbc::cold::ColdError::Composition(dmbc::composition::CompositionError::SourceError(diagnostic))) => return Err(dmbc::diagnostics::report_source_error(diagnostic)?.into()),
            Err(dmbc::cold::ColdError::InitializerInvariant(message)) => {
                return Err(dmbc::request_failure::RequestFailure::internal(format!("native internal: {message}")).into())
            }
            Err(dmbc::cold::ColdError::Initializer(message)) => {
                return Err(dmbc::request_failure::RequestFailure::internal(format!("native unsupported: {message}")).into())
            }
            Err(dmbc::cold::ColdError::RuntimeTypeValues(error)) => {
                return Err(dmbc::request_failure::RequestFailure::internal(format!("runtime type values: {error:?}")).into())
            }
            Err(dmbc::cold::ColdError::AbiPreparation(message))
                if dmbc::diagnostics::write_carried_source_error(&mut dmbc::daemon::stderr_writer(), &message)? =>
            {
                return Err(dmbc::request_failure::RequestFailure::source("").into())
            }
            Err(error) => return Err(dmbc::request_failure::RequestFailure::internal(format!("native compilation: {error:?}")).into()),
        };
        let compilation_seconds = compilation_started.elapsed().as_secs_f64();
        dmbc::heap_census::emit_if_enabled("publication.ready", |census| {
            if let Some(output) = &output { census.output_encoded("dmb.bytes", &output.dmb); }
            if let Some(generation) = &generation { census.composition_generation(generation); }
            if let dmbc::assets::ResourceArchive::Captured(archive) = &publication.archive {
                census.output_resources("rsc.bytes", archive);
            }
        })?;
        if progress_enabled {
            if let Some(totals) = runner_report::initializer_totals(procedure_memo.as_ref()) {
                dmbc::daemon_eprintln!("native initializer reuse: {totals}");
            }
            if let Some(totals) = runner_report::startup_totals(procedure_memo.as_ref()) {
                dmbc::daemon_eprintln!("native startup reuse: {totals}");
            }
            if let Some(totals) = runner_report::abi_totals(procedure_memo.as_ref()) {
                dmbc::daemon_eprintln!("native ABI reuse: {totals}");
            }
            if let Some(totals) = runner_report::initializer_fragment_totals(procedure_memo.as_ref()) {
                dmbc::daemon_eprintln!("native initializer fragment reuse: {totals}");
            }
        }
        drop(compilation_profile);
        dm_profile::detail_mark("compilation", total);
        let cache_flush_profile = dm_profile::stage("cache_flush");
        // First: the stored tree's encode outcome is reported with the change-set lines below.
        if let (Some(cache), Some(disk)) = (&memo_cache, &tree_disk) {
            publish_cache_records(cache, disk.take_pending());
        }
        if let (Some(cache), Some(memo)) = (&memo_cache, &procedure_memo) {
            let records = memo.take_pending();
            publish_cache_records(cache, records);
            use std::sync::atomic::Ordering::Relaxed;
            dmbc::daemon_eprintln!("native retention: policy={:032x} host={}", memo.policy, retention_status);
            dmbc::daemon_eprintln!("native lowering memo: disk_hits={} resident_hits={} resident_dropped={} retention={:?} recomputed={} unsupported_disk={} local_attempts={} local_hits={} local_worker_s={:.3} keyed_worker_s={:.3} local_declines=[{}]",
                memo.counts.disk_hits.load(Relaxed), memo.counts.resident_hits.load(Relaxed),
                memo.counts.resident_dropped.load(Relaxed), memo.resident_retention(),
                memo.counts.recomputed.load(Relaxed), memo.counts.unsupported_disk.load(Relaxed),
                memo.counts.local_attempts.load(Relaxed), memo.counts.local_hits.load(Relaxed),
                memo.counts.local_ns.load(Relaxed) as f64 / 1e9, memo.counts.keyed_ns.load(Relaxed) as f64 / 1e9,
                dmbc::lowering::local_decline_stats());
            match memo.dep_index() {
                Some(index) => dmbc::daemon_eprintln!("native dependency index: {}", index.summary()),
                None => dmbc::daemon_eprintln!("native dependency index: off"),
            }
            if let Some(db) = memo.query_db() {
                let started = std::time::Instant::now();
                let summary = db.answer_diff().summary();
                let (resolved, carried, _) = db.answer_counts();
                dmbc::daemon_eprintln!("native answer diff: {summary}, resolved={resolved} carried={carried} ({:.4}s)", started.elapsed().as_secs_f64());
                dmbc::daemon_eprintln!("native answer kinds (resolved/carried): {}", db.answer_kind_summary());
                let (held, reached) = db.reader_counts();
                dmbc::daemon_eprintln!("native answer readers: {held} leaves held, {reached} reached by a change since the daemon started");
            }
            dmbc::daemon_eprintln!("native accumulated: {}", dm_profile::take_accumulated());
            dmbc::daemon_eprintln!("native {}", dmbc::body_digest_report());
            dmbc::daemon_eprintln!("native {}", dmbc::input_snapshot::take_merge_report());
            for outcome in dm_tree::change_set::take_outcomes() {
                dmbc::daemon_eprintln!("native change set: {outcome}");
            }
            let errors = memo.staging_errors();
            if !errors.is_empty() {
                dmbc::daemon_eprintln!("cache population skipped: {}", errors.join("; "));
            }
        }
        if let (Some(cache), Some(store)) = (&memo_cache, &check_store) {
            publish_cache_records(cache, store.take_pending());
        }
        if let (Some(cache), Some(disk)) = (&memo_cache, &prepared_disk) {
            publish_cache_records(cache, disk.take_pending());
            let errors = disk.staging_errors();
            if !errors.is_empty() {
                dmbc::daemon_eprintln!("prepared input cache population skipped: {}", errors.join("; "));
            }
        }
        if let (Some(cache), Some(memo)) = (&memo_cache, &expansion_memo) {
            publish_cache_records(cache, memo.take_pending());
            let errors = memo.staging_errors();
            if !errors.is_empty() {
                dmbc::daemon_eprintln!("expansion cache population skipped: {}", errors.join("; "));
            }
        }
        if let (Some(cache), Some(memo)) = (&memo_cache, &map_memo) {
            publish_cache_records(cache, memo.take_pending());
            let errors = memo.staging_errors();
            if !errors.is_empty() {
                dmbc::daemon_eprintln!("map cache population skipped: {}", errors.join("; "));
            }
        }
        if let Some(cache) = &memo_cache {
            dmbc::heap_census::emit_if_enabled("cache_batch.staged", |census| census.cache_batch(cache))?;
        }
        drop(cache_flush_profile);
        dm_profile::detail_mark("cache_flush", total);
        // Both output formats publish the same validated frontend and lowering
        // work. Only the compatibility path owns a linked DMB generation.
        let publish_memos = || {
            declaration_request.publish_successful();
            dm_profile::request_mark("finalization.declarations_published");
            if let Some(generation) = generation.as_ref().filter(|_| !native_bundle) {
                generation.publish_successful();
                if !serves_later {
                    // A one-request host uses nothing of the generation after this but its patch slot (the base it stores
                    // before the process exits): the composition plan, the encoded image and the wire memo (about 0.2 GB)
                    // are freed before the cache batch is finished, where this host's private peak was.
                    generation.clear();
                }
            }
            dm_profile::request_mark("finalization.generation_published");
            if let Some(memo) = procedure_memo.as_ref() {
                if built_on_retained {
                    memo.publish_after_patch();
                } else {
                    memo.publish_successful(Some(executor));
                }
            }
            dm_profile::request_mark("finalization.procedure_memo_published");
            if let Some(memo) = &map_memo {
                memo.publish_successful();
            }
            dm_profile::request_mark("finalization.memo_published");
            // A daemon replies once the output is installed and publishes the cache batch in the background (`cache_flush`); a
            // one-shot compile exits when the request ends, so it publishes here.
            let cache_batch_stats = memo_cache.as_ref().map(|cache| {
                if defer_cache_batch {
                    if let Some(root) = cache.root().map(std::path::Path::to_path_buf) {
                        return match cache.take_batch() {
                            Ok(dmbc::runner_disk::TakenBatch::Spool(spool)) => {
                                dmbc::cache_flush::defer(root, "request batch", move || {
                                    spool.finish().map_err(|error| error.to_string()).map(|report| {
                                        format!(
                                            "segment {} records={} variants={}",
                                            report.segment.map_or_else(|| "none".to_owned(), |id| format!("{id:032x}")),
                                            report.records,
                                            report.variants
                                        )
                                    })
                                });
                                serde_json::json!({"segment":null,"committed_records":0,"committed_variants":0,
                                    "status":"deferred","scope":"one_request_completed_batch"})
                            }
                            Ok(dmbc::runner_disk::TakenBatch::Report(report)) => serde_json::json!({
                                "segment": report.segment.map(|id| format!("{id:032x}")),
                                "committed_records": report.records,
                                "committed_variants": report.variants,
                                "status": "completed",
                                "scope": "one_request_completed_batch",
                            }),
                            Err(error) => {
                                dmbc::daemon_eprintln!("native cache publication skipped: {error}");
                                serde_json::json!({"segment":null,"committed_records":0,
                                    "committed_variants":0,"status":"failed","error":error,
                                    "scope":"one_request_completed_batch"})
                            }
                        };
                    }
                }
                match cache.finish_batch() {
                Ok(report) => serde_json::json!({
                    "segment": report.segment.map(|id| format!("{id:032x}")),
                    "committed_records": report.records,
                    "committed_variants": report.variants,
                    "status": "completed",
                    "scope": "one_request_completed_batch",
                }),
                Err(error) => {
                    dmbc::daemon_eprintln!("native cache publication skipped: {error}");
                    serde_json::json!({"segment":null,"committed_records":0,
                        "committed_variants":0,"status":"failed","error":error,
                        "scope":"one_request_completed_batch"})
                }
                }
            });
            dm_profile::request_mark("finalization.cache_batch");
            cache_batch_stats
        };
        let capture_resource_manifest = |inputs: &dmbc::input_snapshot::InputSnapshot|
                -> Result<_, Box<dyn std::error::Error>> {
                let asset_paths = publication
                    .resource_catalog
                    .record()
                    .aliases
                    .iter()
                    .map(|alias| alias.disk_path.clone())
                    .collect();
                let resource_manifest = dmbc::resource_manifest::ResourceManifest::capture(
                    memo_policy,
                    &publication.resource_catalog,
                    inputs.select_files(&asset_paths)?,
                    publication.resource_archive_order.clone(),
                    publication.archive.identity(),
                )?;
                let resource_manifest = std::sync::Arc::new(resource_manifest);
                Ok(resource_manifest)
        };
        // Both publishers consume the same early sweep and recheck the
        // checkout after their last potentially expensive preparation step.
        let admit_output = || -> Result<_, Box<dyn std::error::Error>> {
            // Snapshot equality alone says nothing about edits during lowering.
            // Fence the checkout again, including generated outputs and dependencies
            // outside the analysis tree. A lost journal forces a complete admission.
            let early_inputs = early_admission.and_then(|early| {
                snapshot_memo
                    .get(&inputs_capture, publication.retained_resource_inputs.as_ref())
                    .ok()
                    .and_then(|current| early.finish(&current))
            });
            let early_admitted = early_inputs.is_some();
            let publication_inputs = match early_inputs {
                Some(inputs) => {
                    if serves_later || native_bundle {
                        let subset = if serves_later && !exact_inputs && std::env::var_os("DMB_INPUTS_VERIFY").is_none() {
                            project.parent().and_then(|root| inputs.publication_recheck(root))
                        } else { None };
                        let check = subset.as_ref().unwrap_or(&inputs);
                        runner_freshness::admit_live(check, generated_paths)?;
                        if progress_enabled {
                            dmbc::daemon_eprintln!("native early admission fence: files={}/{}", check.files().count(), inputs.files().count());
                        }
                    }
                    inputs
                }
                None => runner_freshness::admit_captured(&inputs_capture, publication.retained_resource_inputs.as_ref(), &input_provider, generated_paths)?,
            };
            Ok((publication_inputs, early_admitted))
        };
        let Some(output) = output else {
            let (image, bodies, warnings) = native_candidate.ok_or("missing native candidate")?;
            let directory = emit_image.as_ref().ok_or("missing native destination")?;
            dmbc::initializer_policy::warnings::write_warnings(&mut dmbc::daemon::stderr_writer(), &warnings)?;
            if dmbc::diagnostics::tally().warnings_fail() {
                return Err("warnings prevented native publication".into());
            }
            let archive = publication.archive.identity();
            let stage = directory.with_file_name(format!(".rdstage-{}-{}", std::process::id(),
                std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH)?.as_nanos()));
            std::fs::create_dir(&stage)?;
            let result = (|| -> Result<_, Box<dyn std::error::Error>> {
                let bodies = bodies.as_ref().ok_or("missing native symbolic program")?;
                dm_profile::request_mark("native.warnings");
                let mut stats = write_pages(&stage.join("program.rdpack"), &image, Some(bodies))?;
                dmbc::daemon_eprintln!("native procedure pages: encoded={} skipped={}", stats.built_proc_pages, stats.skipped_proc_pages);
                dm_profile::request_mark("native.pages");
                let destination = stage.join("program.rsc");
                let link = match &publication.archive {
                    dmbc::assets::ResourceArchive::Captured(bytes) => {
                        std::fs::write(destination, bytes.bytes())?;
                        None
                    },
                    dmbc::assets::ResourceArchive::Retained(id) => pair_store.as_ref()
                        .ok_or("missing native resource store")?
                        .export_native_archive(*id, &destination, exact_inputs)?,
                };
                // Bind both exported files to the target the host can admit.
                let digest = |name: &str| -> std::io::Result<String> {
                    use sha2::{Digest, Sha256};
                    let mut hash = Sha256::new();
                    std::io::copy(&mut std::fs::File::open(stage.join(name))?, &mut hash)?;
                    Ok(format!("{:x}", hash.finalize()))
                };
                let prior = native_archive.as_ref().filter(|(id, stamp, _)| {
                    !exact_inputs && !no_cache && *id == archive && link.as_ref() == Some(stamp)
                });
                let archive_digest = match prior {
                    Some((_,_,hash)) => hash.clone(),
                    None => digest("program.rsc")?,
                };
                dmbc::daemon_eprintln!("native archive: linked={} digest_reused={}",link.is_some(),prior.is_some());
                dm_profile::request_mark("native.archive");
                let descriptor = serde_json::json!({
                    "version": 1,
                    "entry": project.file_name().and_then(|v| v.to_str()),
                    "defines": &defines,
                    "bootstrap": bootstrap_catalog,
                    "image": digest("program.rdpack")?,
                    "archive": &archive_digest,
                });
                std::fs::write(stage.join("program.target.json"), serde_json::to_vec(&descriptor)?)?;
                dm_profile::request_mark("native.descriptor");
                let (inputs, early_admitted) = admit_output()?;
                dmbc::daemon_eprintln!("native bundle admission: early={early_admitted}");
                let hint = resource_owner.as_ref().map(|_| capture_resource_manifest(&inputs)).transpose()?;
                input_provider.finish()?;
                inputs_capture.finish_prepared()?;
                dm_profile::request_mark("native.admission");
                dmbc::daemon::control::begin_publication()?;
                if directory.exists() { return Err("native output already exists".into()); }
                std::fs::rename(&stage, directory)?;
                stats.commit_recipes();
                if let (Some(owner), Some(manifest)) = (&resource_owner, hint) {
                    owner.remember(resource_configuration, crate::runner_host::resources::Hint {
                        pair: None, manifest, outputs: None, native: link.map(|stamp| (archive,stamp,archive_digest)),
                    });
                }
                Ok(stats)
            })();
            if result.is_err() {
                dmbc::publish::PairStore::discard_native_link(&stage.join("program.rsc"));
                let _ = std::fs::remove_dir_all(&stage);
            }
            let stats = result?;
            dm_profile::request_mark("native.commit");
            drop((image,bodies));
            dm_profile::request_mark("native.release");
            publish_memos();
            dm_profile::request_mark("native.memos");
            dmbc::daemon_eprintln!("native bundle: pages={} reused={} image_bytes={} asset_bytes={} total={:.3}s",
                stats.created, stats.reused, stats.bytes_written, archive.bytes, total.elapsed().as_secs_f64());
            return Ok(BuildOutcome::NativeBundle { directory: directory.clone() });
        };
        let publication_started = Instant::now();
        let publication_profile = dm_profile::stage("publication");
        if progress_enabled {
            dmbc::daemon_eprintln!("native publication started");
        }
        let store_path = match output_store {
            Some(path) => path,
            None => dmbc::publish::default_store_path(&project)?,
        };
        let store = match pair_store.take() {
            Some(store) => store,
            None => dmbc::publish::PairStore::open(store_path)?,
        };
        let session_id = match &session {
            Some(session) => session.identity()?,
            None => xxhash_rust::xxh3::xxh3_128(project.to_string_lossy().as_bytes()),
        };
        let (publication_inputs, early_admitted) = admit_output()?;
        let live_admitted = early_admitted || !matches!(input_provider, dmbc::frozen_inputs::Inputs::Replay(_));
        dmbc::daemon_eprintln!("native publication admission: early={early_admitted} live={live_admitted}");
        input_provider.finish()?;
        inputs_capture.finish_prepared()?;
        dm_profile::request_mark("publication.inputs_admitted");
        dmbc::daemon::control::begin_publication()?;
        if let (Some((from, hash, size, id)), Some(delta)) = (live, live.and_then(|_| reload_delta.take())) {
            let archive = publication.archive.identity();
            if archive.hash == hash && archive.bytes == size && delta.len() >= 56
                && &delta[..8] == b"RDDIFF01" && delta[8..24] == from.to_le_bytes()
                && delta[24..40] == output.dmb.content_hash().to_le_bytes()
            {
                dmbc::initializer_policy::warnings::write_warnings(&mut dmbc::daemon::stderr_writer(), &output.warnings)?;
                let dir = project.parent().ok_or("missing project root")?.join(".dmbc");
                std::fs::create_dir_all(&dir)?;
                let tmp = dir.join(format!("live-{id}.tmp"));
                {
                    use std::io::Write;
                    let mut file = std::fs::File::create_new(&tmp)?;
                    file.write_all(&delta)?;
                    file.flush()?;
                }
                dmbc::daemon::control::checkpoint()?;
                std::fs::rename(tmp, dir.join(format!("live-{id}.delta")))?;
                // Advance the retained transaction only. A subsequent ordinary
                // compile still has to publish its own pair and session record.
                declaration_request.publish_successful();
                if let Some(generation) = &generation {
                    generation.publish_successful();
                }
                if let Some(memo) = procedure_memo.as_ref() {
                    memo.publish_after_patch();
                }
                if let Some(memo) = &map_memo {
                    memo.publish_successful();
                }
                dmbc::daemon_eprintln!("native live delta: {} bytes, {:.3}s, canonical publication skipped", delta.len(), total.elapsed().as_secs_f64());
                return Ok(BuildOutcome::LiveDelta);
            }
            reload_delta.set(Some(delta));
        }
        let pair = match &publication.archive {
            dmbc::assets::ResourceArchive::Captured(bytes) => {
                store.publish_images_exact(session_id, &output.dmb, bytes, exact_inputs)?
            }
            dmbc::assets::ResourceArchive::Retained(identity) => store
                .publish_encoded_with_resource_exact(
                    session_id,
                    &output.dmb,
                    *identity,
                    exact_inputs,
                )?,
        };
        dm_profile::request_mark("publication.pair_stored");
        // A whole-program build leaves its output for the next request to build on.
        if let (Some(generation), Some(shape), Some((digests, warnings, statics))) = (&generation, &patch_shape, patch_records) {
            match dmbc::retained_output::OutputBase::of_full_build(
                Arc::clone(shape),
                digests,
                statics,
                publication_inputs.clone(),
                publication.archive.identity(),
                resource_roster,
                warnings,
                procedure_memo.as_ref().and_then(|memo| memo.query_db()?.answers_version()),
                procedure_memo.as_ref().and_then(|memo| memo.query_db()?.answers_context()),
                procedure_memo.as_ref().and_then(|memo| Some(memo.query_db()?.mark_published())),
                procedure_memo.as_ref().and_then(|memo| memo.query_db()?.answer_facts()),
                output.dmb.content_hash(),
            ) {
                Some(base) => {
                    if !generation.install_patch_base(base) {
                        dmbc::daemon_eprintln!("native retained output: not installed (no link answers)");
                    }
                }
                None => dmbc::daemon_eprintln!("native retained output: not installed (duplicate units)"),
            }
            dm_profile::request_mark("publication.patch_base");
        }
        let ResourceOutputs { pins: _, prepared } = resource_outputs
            .into_inner()
            .unwrap_or_else(|error| error.into_inner());
        let installation = store.install_receipt_with_resource_proof(
            pair.id,
            &output_project.with_extension("dmb"),
            &output_project.with_extension("rsc"),
            &output_project.with_extension("dmb-pair.json"),
            exact_inputs,
            dmbc::publish::ResourceInstall {
                prepared,
                prior: prior_outputs
                    .as_ref()
                    .map(|outputs| dmbc::publish::PriorResourceProof::new(outputs, now_ns())),
            },
            Some(&output.dmb),
        )?;
        dm_profile::request_mark("publication.installed");
        // Optional accelerator only. The receiver checks both image digests.
        if let Some(bytes) = reload_delta.take() {
            let sidecar = output_project.with_extension("dmb-delta");
            if let Err(error) = std::fs::write(&sidecar, bytes) {
                dmbc::daemon_eprintln!("reload delta unavailable: {error}");
            }
        }
        let resource_journal_admission = resource_journal_admission.into_inner().unwrap_or_else(|error| error.into_inner());
        let publication_proof = verification_capture.then(|| crate::publication_proof::issue_with_resource_admission(&publication_inputs, &pair, &project, &defines, engine_identity, bootstrap_catalog, store.root_path(), resource_journal_admission)).transpose().map_err(|error| std::io::Error::other(format!("output pair {} was published, but native input proof issuance failed: {error}", pair.name())))?;
        if !verification_capture && (session.is_some() || resource_owner.is_some()) {
            let inputs = publication_inputs;
            // The record pairs the compiled snapshot with its output; a live
            // admission already proved it, so only replayed inputs sweep again.
            let unchanged = live_admitted || {
                let raw_publication_proofs = dmbc::filesystem_proofs::BulkFileSystemProofs::capture_snapshot(&inputs)?;
                let publication_proofs = dmbc::input_snapshot::GeneratedOutputInputs::new(&raw_publication_proofs, generated_paths.iter().cloned());
                inputs.restat(&publication_proofs)?.unchanged()
            };
            dm_profile::request_mark("publication.session_admitted");
            if unchanged {
                let mut outputs = dmbc::input_snapshot::InputSnapshot::new(now_ns());
                installation.record_outputs(&mut outputs)?;
                let resource_manifest = capture_resource_manifest(&inputs)?;
                if let Some(owner) = &resource_owner {
                    owner.remember(resource_configuration, crate::runner_host::resources::Hint {
                        pair: Some(pair.id), native: None, manifest: std::sync::Arc::clone(&resource_manifest), outputs: Some(std::sync::Arc::new(outputs.clone())),
                    });
                }
                dm_profile::request_mark("publication.resource_manifest");
                if let Some(session) = &session {
                    let stored = session.store(dmbc::session::Record { inputs, pair: pair.id,
                        outputs: Some(outputs), warnings: dmbc::initializer_policy::warnings::render(&output.warnings)?, resource_manifest: Some((*resource_manifest).clone()) })?;
                    // The next request validates this record first. A resident daemon decodes it now,
                    // beside the reply, so the request that follows finds it decoded.
                    if serves_later {
                        let records = session.records();
                        let _ = std::thread::Builder::new()
                            .name("dmbc-session-decode".into())
                            .spawn(move || {
                                let _ = records.prior(stored);
                            });
                    }
                }
            } else {
                dmbc::daemon_eprintln!("native session not saved: inputs changed during compilation");
            }
        }
        let publication_seconds = publication_started.elapsed().as_secs_f64();
        drop(publication_profile);
        dm_profile::detail_mark("publication", total);
        let _finalization_profile = dm_profile::stage("request.finalization");
        let store_path = std::fs::canonicalize(store.root_path())?;
        // Required compile, freshness, pair installation and session operations
        // succeeded. The sole cache segment is published only at this boundary.
        dmbc::daemon::control::checkpoint()?;
        dm_profile::request_mark("finalization.checkpoint");
        let cache_batch_stats = publish_memos();
        let memo_stats = procedure_memo.as_ref()
            .map(|memo| runner_report::memo_statistics(memo, &retention_status));
        let expansion_stats = expansion_memo.as_ref().map(|memo| {
            use std::sync::atomic::Ordering::Relaxed;
            serde_json::json!({"candidates":memo.candidates.load(Relaxed),"stored":memo.stored.load(Relaxed),"dropped":memo.dropped.load(Relaxed),"staged_records":memo.staged_records.load(Relaxed),"staging_failed":memo.staging_failed.load(Relaxed),"staging_wall_seconds":memo.staging_ns.load(Relaxed) as f64 / 1e9,"staging_errors":memo.staging_errors()})
        });
        let map_stats = map_memo.as_ref().map(|memo| {
            use std::sync::atomic::Ordering::Relaxed;
            serde_json::json!({"parse_hits":memo.counts.parse_hits.load(Relaxed),"geometry_hits":memo.counts.geometry_hits.load(Relaxed),"output_hits":memo.counts.output_hits.load(Relaxed),"unit_hits":memo.counts.unit_hits.load(Relaxed),"outputs_prepared":memo.counts.outputs_prepared.load(Relaxed),"parsed":memo.counts.parsed.load(Relaxed),"projected":memo.counts.projected.load(Relaxed),"disk_admitted":memo.counts.disk_admitted.load(Relaxed),"skipped_disk_budget":memo.counts.skipped_disk_budget.load(Relaxed),"staged_records":memo.counts.staged_records.load(Relaxed),"staging_failed":memo.counts.staging_failed.load(Relaxed),"staging_errors":memo.staging_errors()})
        });
        let declaration_stats = frontend_report.declaration_reuse;
        dmbc::daemon_eprintln!("native declaration reuse: {declaration_stats}");
        let stats = serde_json::json!({"project":project,"workers":workers,"session_hit":false,"seconds":total.elapsed().as_secs_f64(),"input_preparation_seconds":input_preparation_seconds,"frontend_seconds":frontend_report.frontend_seconds,"frontend_stage_wall_seconds":frontend_report.frontend_stage_wall_seconds,"declaration_reuse":declaration_stats,"nontext_seconds":nontext_seconds,"compilation_seconds":compilation_seconds,"publication_seconds":publication_seconds,"dmb_bytes":pair.dmb_bytes,"rsc_bytes":pair.rsc_bytes,"memo":memo_stats,"cache_batch":cache_batch_stats,"expansion_memo":expansion_stats,"map_memo":map_stats,"explanations":runner_report::explanations_value(&explanations)});
        let mut stats = stats;
        stats["metadata_resolution"] = frontend_report.metadata_resolution;
        dm_profile::request_mark("finalization.stats_built");
        if let Err(error) = dmbc::telemetry::save(&project, "stats", &stats) {
            dmbc::daemon_eprintln!("native telemetry skipped: {error}");
        }
        let _ = dmbc::telemetry::save(
            &project,
            "last-run",
            &serde_json::json!({"session_hit":false,"seconds":total.elapsed().as_secs_f64(),"pair":pair.name()}),
        );
        dm_profile::request_mark("finalization.telemetry_saved");
        dmbc::compile_stats::note_stages(&[
            ("input_preparation", input_preparation_seconds),
            ("frontend", frontend_report.frontend_seconds),
            ("captured_facts", facts_seconds),
            ("resources_maps", nontext_seconds),
            ("linking_inputs", linking_inputs_seconds),
            ("compilation", compilation_seconds),
            ("publication", publication_seconds),
        ]);
        dmbc::daemon_eprintln!("native stages: input_preparation={:.3}s frontend={:.3}s captured_facts={:.3}s resources_maps={:.3}s linking_inputs={:.3}s compilation={:.3}s publication={:.3}s",
            input_preparation_seconds, frontend_report.frontend_seconds, facts_seconds, nontext_seconds,
            linking_inputs_seconds, compilation_seconds, publication_seconds);
        dmbc::daemon_eprintln!("native compile: total={:.3}s ABI={:.3}s lowering={:.3}s initialization={:.3}s linking={:.3}s composition={:.3}s DMB={} RSC={} pair={}",
            total.elapsed().as_secs_f64(), output.timings.abi_preparation.as_secs_f64(),
            output.timings.lowering.as_secs_f64(), output.timings.initializers.as_secs_f64(),
            output.timings.symbolic_linking.as_secs_f64(), output.timings.composition.as_secs_f64(),
            pair.dmb_bytes, pair.rsc_bytes, pair.name());
        dmbc::initializer_policy::warnings::write_warnings(&mut dmbc::daemon::stderr_writer(), &output.warnings)?;
        dm_profile::request_mark("finalization.done");
        return Ok(BuildOutcome::Published {
            publication_proof,
            pair,
            store: store_path,
            output_project,
            session_hit: false,
            seconds: total.elapsed().as_secs_f64(),
        });
    }
    });
    dm_profile::request_mark("runner.execution_joined");
    drop(frontend_memo);
    host.prune_foreign_callable_index();
    dm_profile::request_mark("runner.host_pruned");
    execution_result?
}

// Only the development host consumes this result. Bind both images and the
// resource archive. Never turn a client-supplied id into a directory or path.
fn parse_live_base(value: &str) -> Result<(u128, u128, u64, &str), &'static str> {
    let mut fields = value.split(':');
    let bad = "invalid live reload base";
    let image = fields.next().ok_or(bad)?.parse().map_err(|_| bad)?;
    let archive = fields.next().ok_or(bad)?.parse().map_err(|_| bad)?;
    let size = fields.next().ok_or(bad)?.parse().map_err(|_| bad)?;
    let id = fields.next().ok_or(bad)?;
    if fields.next().is_some() || id.len() != 32 || !id.bytes().all(|b| b.is_ascii_hexdigit()) {
        return Err(bad);
    }
    Ok((image, archive, size, id))
}
