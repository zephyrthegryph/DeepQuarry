use std::{net::SocketAddr, path::PathBuf};

use anyhow::{Context, Result};
use clap::{Parser, Subcommand};
use rustydream_protocol::query::{
    DEFAULT_MAX_FRAME_LEN, TopicResponse, decode_frame, decode_topic_response, encode_topic_request,
};
use tokio::{
    io::{AsyncReadExt, AsyncWriteExt},
    net::TcpStream,
};

mod test_diff;

#[derive(Debug, Parser)]
#[command(name = "rustydream", version, about)]
struct Cli {
    #[command(subcommand)]
    command: Command,
}

#[derive(Debug, Subcommand)]
enum Command {
    /// Run the experimental DreamDaemon-compatible endpoint.
    Serve {
        #[arg(long, default_value = "127.0.0.1:7777")]
        bind: SocketAddr,
    },
    /// Send a stateless BYOND Topic query to a server.
    Query {
        address: SocketAddr,
        #[arg(default_value = "status")]
        topic: String,
    },
    /// Load a BYOND `.dmb` into a ProgramImage; print counts, optionally save it.
    ImageFromDmb {
        input: PathBuf,
        /// Write the binary image here.
        #[arg(long)]
        out: Option<PathBuf>,
        /// Print table counts and load time.
        #[arg(long)]
        stats: bool,
        /// Print the opcode histogram (count per opcode name, most used first).
        #[arg(long)]
        opcodes: bool,
        /// Re-link every proc to `.dmb` words and compare with the original code.
        #[arg(long)]
        verify: bool,
    },
    /// Load a program (a saved image or a `.dmb`) the way the boot path does and print what it holds.
    ImageInfo { input: PathBuf },
    /// Boot a game from a `.dmb` (or a saved `.img`) through the BYOND-instruction interpreter.
    BootImage {
        input: PathBuf,
        #[arg(long)]
        bind: Option<String>,
        #[arg(long)]
        exit_after_ready: bool,
        #[arg(long)]
        stage_timeout_seconds: Option<u64>,
        /// `world.params` as `a=b&c=d`.
        #[arg(long)]
        world_params: Option<String>,
    },
    /// Compare two programs (each a saved image or a `.dmb`) by what their ids stand for (ids and table order ignored).
    ImageDiff {
        a: PathBuf,
        b: PathBuf,
        /// How many differences to print per kind and category.
        #[arg(long, default_value_t = 10)]
        limit: usize,
    },
    /// Compare two `unit_tests.json` results (DreamDaemon first, the runtime second), test for test.
    /// Exits 1 when anything differs.
    TestDiff {
        dreamdaemon: PathBuf,
        runtime: PathBuf,
        /// Do not compare `duration_ds`.
        #[arg(long)]
        ignore_duration: bool,
    },
    /// Translate an existing OpenDream compiler JSON document to RustyDream IR.
    ImportOpenDreamJson { input: PathBuf, output: PathBuf },
    /// Decode and print verified MIR from an OpenDream compiler JSON document.
    DumpOpenDreamMir {
        input: PathBuf,
        /// Only print the procedure with this numeric OpenDream id.
        #[arg(long)]
        procedure: Option<u32>,
    },
    /// Verify, optimize, and report Cranelift coverage for OpenDream MIR.
    ReportOpenDreamNative { input: PathBuf },
    /// Decode and print one raw OpenDream bytecode stream.
    DecodeOpenDreamBytecode { input: PathBuf },
    /// Generate project-specific Bevy ECS component layers from OpenDream JSON.
    GenerateOpenDreamEcs { input: PathBuf, output: PathBuf },
    /// Execute the supported verified-MIR subset using the Bevy ECS backend.
    RunOpenDreamMirEcs { input: PathBuf, procedure: u32 },
    /// Allocate one OpenDream type and run its initializer/New chain without loading a map.
    ProbeOpenDreamConstructor {
        input: PathBuf,
        type_path: String,
        /// Invoke the type's Initialize(mapload) procedure after construction.
        #[arg(long)]
        initialize: bool,
    },
    /// Boot an OpenDream world and host it on the ECS world thread.
    BootOpenDreamEcs {
        input: PathBuf,
        /// Address exposed after world.New completes successfully.
        #[arg(long, default_value = "127.0.0.1:7777")]
        bind: SocketAddr,
        /// World-thread pump interval after the listener is published.
        #[arg(long, default_value_t = 100)]
        runtime_tick_milliseconds: u64,
        /// Validate startup and exit at READY without publishing a listener.
        #[arg(long)]
        exit_after_ready: bool,
        /// Maximum world-thread turns allowed during startup.
        #[arg(long, default_value_t = 2_000_000)]
        ticks: u64,
        #[arg(long, default_value_t = 16_777_216)]
        max_map_cells: usize,
        #[arg(long, default_value_t = 16_777_216)]
        max_map_entities: usize,
        /// Wall-clock bound for each import/lowering and boot phase.
        #[arg(long, default_value_t = 30)]
        stage_timeout_seconds: u64,
        /// Diagnostic only: return null from unported project DLL calls.
        #[arg(long)]
        probe_skip_missing_externals: bool,
        /// JSON object mapping validated 20-byte phase-one proof hex to ckey.
        #[arg(long)]
        identity_map: Option<PathBuf>,
        /// Compiler RSC archive supplying BYOND's client-visible resource IDs.
        #[arg(long)]
        resource_archive: Option<PathBuf>,
    },
    /// Execute one procedure from a serialized RustyDream IR program.
    RunIr {
        input: PathBuf,
        procedure: u32,
        #[arg(long, default_value_t = 100)]
        ticks: u64,
    },
}

#[tokio::main]
async fn main() -> Result<()> {
    tracing_subscriber::fmt()
        .with_env_filter(
            tracing_subscriber::EnvFilter::try_from_default_env()
                .unwrap_or_else(|_| "rustydream=info".into()),
        )
        .init();

    match Cli::parse().command {
        Command::Serve { bind } => rustydream_server::serve(bind).await,
        Command::Query { address, topic } => query(address, &topic).await,
        Command::ImageInfo { input } => {
            let started = std::time::Instant::now();
            let (image, source) = rustydream_image::open::open(&input).map_err(|e| anyhow::anyhow!("{e}"))?;
            println!(
                "{} ({:?}): {} types, {} procs, {} instructions, {} globals, {} resources, {} instances, {} strings, loaded in {:.2}s",
                input.display(),
                source,
                image.types.len(),
                image.procs.len(),
                image.instruction_count(),
                image.globals.len(),
                image.resources.len(),
                image.instances.len(),
                image.strings.len(),
                started.elapsed().as_secs_f64()
            );
            Ok(())
        }
        Command::BootImage { input, bind, exit_after_ready, stage_timeout_seconds, world_params } => {
            let opts = rustydream_bworld::boot::BootOptions { input, bind, exit_after_ready, stage_timeout_seconds, world_params, max_tick: std::env::var("BWORLD_MAX_TICK").ok().and_then(|s| s.parse().ok()) };
            rustydream_bworld::boot::run(&opts).map_err(|e| anyhow::anyhow!("{e}"))
        }
        Command::ImageDiff { a, b, limit } => {
            let load = |path: &PathBuf| -> Result<rustydream_image::ProgramImage> {
                Ok(rustydream_image::open::open(path).map_err(|e| anyhow::anyhow!("{e}"))?.0)
            };
            let (image_a, image_b) = (load(&a)?, load(&b)?);
            let started = std::time::Instant::now();
            let report = rustydream_image::canon::diff(&image_a, &image_b, limit);
            print!("{report}");
            println!("compare_seconds {:.2}", started.elapsed().as_secs_f64());
            if report.total() != 0 {
                std::process::exit(1);
            }
            Ok(())
        }
        Command::TestDiff { dreamdaemon, runtime, ignore_duration } => {
            let load = |p: &PathBuf| -> Result<test_diff::Rows> {
                let text = std::fs::read_to_string(p).with_context(|| format!("read {}", p.display()))?;
                let doc: serde_json::Value = serde_json::from_str(&text).with_context(|| format!("parse {}", p.display()))?;
                test_diff::rows(&doc).map_err(|e| anyhow::anyhow!("{}: {e}", p.display()))
            };
            let report = test_diff::compare(&load(&dreamdaemon)?, &load(&runtime)?, ignore_duration);
            print!("{}", test_diff::render(&report));
            if report.differences() > 0 {
                std::process::exit(1);
            }
            Ok(())
        }
        Command::ImageFromDmb { input, out, stats, opcodes, verify } => {
            use rustydream_image::from_dmb as fd;
            let started = std::time::Instant::now();
            let loaded = fd::from_dmb_full(&input).map_err(|e| anyhow::anyhow!("{e}"))?;
            let load_time = started.elapsed();
            if stats {
                let s = fd::stats(&loaded.image);
                println!("load_seconds {:.2}", load_time.as_secs_f64());
                println!("types {}", s.types);
                println!("procs {}", s.procs);
                println!("instructions {}", s.instructions);
                println!("strings {}", s.strings);
                println!("globals {}", s.globals);
                println!("instances {}", s.instances);
                println!("map_cells {} (runs {})", s.map_cells, s.map_runs);
                println!("map_objects {}", s.map_objects);
                println!("resources {}", s.resources);
                println!(
                    "dmb_counts classes {} procs {} strings {} instances {} resources {} map_objects {}",
                    loaded.dmb.classes.len(),
                    loaded.dmb.procs.len(),
                    loaded.dmb.strings.len(),
                    loaded.dmb.instances.len(),
                    loaded.dmb.resources.len(),
                    loaded.dmb.map_objects.len()
                );
            }
            if opcodes {
                let rows = fd::opcode_histogram(&loaded.image, &loaded.layout);
                println!("distinct_opcodes {}", rows.len());
                for (op, name, count) in rows {
                    println!("{count:>10} {op:#06x} {name}");
                }
            }
            if verify {
                let started = std::time::Instant::now();
                let report = fd::verify_round_trip(&loaded).map_err(|e| anyhow::anyhow!("{e}"))?;
                println!(
                    "round_trip procs {} mismatches {} ({:.2}s)",
                    report.procs,
                    report.mismatches.len(),
                    started.elapsed().as_secs_f64()
                );
                for (p, at) in report.mismatches.iter().take(20) {
                    println!("  mismatch proc {p} first differing word {at}");
                }
                if !report.mismatches.is_empty() {
                    anyhow::bail!("round trip failed");
                }
            }
            if let Some(out) = out {
                let file = std::io::BufWriter::new(std::fs::File::create(&out)?);
                loaded.image.save(file)?;
            }
            Ok(())
        }
        Command::ImportOpenDreamJson { input, output } => {
            let json = std::fs::read(&input)?;
            let program = rustydream_compiler_opendream::translate_slice(&json)?;
            std::fs::write(output, serde_json::to_vec_pretty(&program)?)?;
            Ok(())
        }
        Command::DumpOpenDreamMir { input, procedure } => {
            let json = std::fs::read(&input)?;
            let module = rustydream_compiler_opendream::translate_mir_slice(&json)
                .map_err(|error| anyhow::anyhow!("cannot lower OpenDream MIR: {error}"))?;
            let mut found = false;
            for lowered in module.procedures {
                if procedure.is_none_or(|id| lowered.id == id) {
                    print!("{}", lowered.pretty());
                    found = true;
                }
            }
            anyhow::ensure!(
                procedure.is_none() || found,
                "procedure {} is not present in the OpenDream program",
                procedure.unwrap()
            );
            Ok(())
        }
        Command::ReportOpenDreamNative { input } => {
            let started = std::time::Instant::now();
            let json = std::fs::read(&input)?;
            let read_at = std::time::Instant::now();
            let mut module = rustydream_compiler_opendream::translate_mir_slice(&json)
                .map_err(|error| anyhow::anyhow!("cannot lower OpenDream MIR: {error}"))?;
            let lowered_at = std::time::Instant::now();
            rustydream_ir::mir::verify_module(&module)?;
            let procedure_count = module.procedures.len();
            let stats = rustydream_ir::optimize::optimize_module_in_place(&mut module);
            let optimized_at = std::time::Instant::now();
            let compiled = rustydream_jit::CompiledModule::compile_optimized(&module)?;
            let compiled_at = std::time::Instant::now();
            let native = compiled.stats();
            println!(
                "verified {procedure_count} procedures; folded {} constants and {} branches, inlined {} constant calls and {} pure leaves, simplified {} dead values, removed {} unreachable blocks; Cranelift compiled {} native procedures/regions ({:.2}%)",
                stats.constants_folded,
                stats.branches_folded,
                stats.constant_calls_inlined,
                stats.leaf_calls_inlined,
                stats.dead_values_simplified,
                stats.unreachable_blocks_removed,
                compiled.compiled_count(),
                if procedure_count == 0 {
                    0.0
                } else {
                    compiled.compiled_count() as f64 * 100.0 / procedure_count as f64
                },
            );
            println!("unsupported kinds: {:?}", native.unsupported_kinds);
            println!(
                "native shapes: {} full procedure dispatchers with {} directly lowered states, {} atomic, {} resumable CFG, {} deoptimizing regions ({} redundant singletons retained in MIR)",
                native.full_resumable_compiled,
                native.full_direct_states,
                native.atomic_compiled,
                native.resumable_compiled,
                native.regions_compiled,
                native.regions_skipped_unprofitable,
            );
            println!(
                "timings: read {:.3}s, lower+verify {:.3}s, optimize {:.3}s, Cranelift {:.3}s, total {:.3}s",
                read_at.duration_since(started).as_secs_f64(),
                lowered_at.duration_since(read_at).as_secs_f64(),
                optimized_at.duration_since(lowered_at).as_secs_f64(),
                compiled_at.duration_since(optimized_at).as_secs_f64(),
                compiled_at.duration_since(started).as_secs_f64(),
            );
            println!(
                "rejected: effects {}, CFG {}, exception edges {}, unsupported operations {}",
                native.rejected_effects,
                native.rejected_cfg,
                native.rejected_exceptions,
                native.rejected_operations,
            );
            Ok(())
        }
        Command::DecodeOpenDreamBytecode { input } => {
            for instruction in
                rustydream_compiler_opendream::decode_mir_bytecode(&std::fs::read(input)?)?
            {
                println!(
                    "{:04x}..{:04x} {:?}",
                    instruction.offset, instruction.end_offset, instruction.opcode
                );
            }
            Ok(())
        }
        Command::GenerateOpenDreamEcs { input, output } => {
            let json = std::fs::read(input)?;
            let program = rustydream_compiler_opendream::translate_slice(&json)?;
            let generated = rustydream_ecs::generate_sharded_type_layers(&program);
            if output.exists() {
                anyhow::ensure!(
                    output.is_dir() && std::fs::read_dir(&output)?.next().is_none(),
                    "generated ECS output directory must be empty: {}",
                    output.display()
                );
            } else {
                std::fs::create_dir_all(&output)?;
            }
            for (name, source) in &generated.files {
                std::fs::write(output.join(name), source)?;
            }
            println!(
                "generated {} physical ECS components for {} DM paths ({} introduced fields, {} default overrides, {} metadata-only paths, max depth {}, {} shards, {} bytes) into {}",
                generated.report.physical_components,
                generated.report.type_paths,
                generated.report.introduced_fields,
                generated.report.default_overrides,
                generated.report.metadata_only_types,
                generated.report.maximum_inheritance_depth,
                generated.report.shard_count,
                generated.report.generated_bytes,
                output.display()
            );
            Ok(())
        }
        Command::RunOpenDreamMirEcs { input, procedure } => {
            let json = std::fs::read(input)?;
            let module = rustydream_compiler_opendream::translate_mir_slice(&json)
                .map_err(|error| anyhow::anyhow!("cannot lower OpenDream MIR: {error}"))?;
            let mut vm = rustydream_ecs::EcsVm::new(module)?;
            let fiber = vm.spawn(procedure)?;
            vm.run_ready();
            println!("{:?}", vm.fiber_state(fiber).expect("spawned fiber exists"));
            Ok(())
        }
        Command::ProbeOpenDreamConstructor {
            input,
            type_path,
            initialize,
        } => probe_open_dream_constructor(&input, &type_path, initialize),
        Command::BootOpenDreamEcs {
            input,
            bind,
            runtime_tick_milliseconds,
            exit_after_ready,
            ticks,
            max_map_cells,
            max_map_entities,
            stage_timeout_seconds,
            probe_skip_missing_externals,
            identity_map,
            resource_archive,
        } => {
            boot_open_dream_ecs(
                &input,
                bind,
                runtime_tick_milliseconds,
                exit_after_ready,
                ticks,
                max_map_cells,
                max_map_entities,
                stage_timeout_seconds,
                probe_skip_missing_externals,
                identity_map.as_deref(),
                resource_archive.as_deref(),
            )
            .await
        }
        Command::RunIr {
            input,
            procedure,
            ticks,
        } => run_ir(&input, procedure, ticks),
    }
}

fn probe_open_dream_constructor(
    input: &std::path::Path,
    type_path: &str,
    initialize: bool,
) -> Result<()> {
    use rustydream_ecs::GeneratedRuntime;

    let started = std::time::Instant::now();
    let json = std::fs::read(input)?;
    let source_hash: [u8; 32] = {
        use sha2::Digest;
        sha2::Sha256::digest(&json).into()
    };
    let cache_path = input.with_extension("rdcache");
    let (program, module, analysis, lowering) = load_compiled_world_cache(&cache_path, source_hash)
        .ok_or_else(|| {
            anyhow::anyhow!(
                "compiled world cache {} is missing or stale",
                cache_path.display()
            )
        })?;
    let type_id = program
        .types
        .iter()
        .find(|ty| ty.path == type_path)
        .and_then(|ty| ty.id)
        .ok_or_else(|| anyhow::anyhow!("unknown or non-type OpenDream path {type_path}"))?;
    let runtime = rustydream_ecs::MetadataRuntime::from_program(&program)?;
    let initializer = runtime.initializer(type_id);
    let new_procedure = runtime.resolve_proc(type_id, "New", 0);
    let initialize_procedure = initialize
        .then(|| runtime.resolve_proc(type_id, "Initialize", 0))
        .flatten();
    let mut vm = rustydream_ecs::EcsVm::with_runtime_optimized_full_native_analysis_and_lowering(
        module, analysis, lowering, runtime,
    )?;
    let entity = vm.allocate(type_id)?;
    if let Some(procedure) = initializer {
        vm.invoke_with_source(procedure, entity, Vec::new())?;
    }
    if let Some(procedure) = new_procedure {
        vm.invoke_with_source(procedure, entity, Vec::new())?;
    }
    if let Some(procedure) = initialize_procedure {
        vm.invoke_with_source(procedure, entity, vec![rustydream_ecs::DmValue::Null])?;
    }
    println!(
        "PROBE_COMPLETE type_path={type_path:?} type_id={type_id} entity={entity:?} initializer={initializer:?} new={new_procedure:?} initialize={initialize_procedure:?} elapsed_ms={}",
        started.elapsed().as_millis()
    );
    Ok(())
}

async fn boot_open_dream_ecs(
    input: &std::path::Path,
    bind: SocketAddr,
    runtime_tick_milliseconds: u64,
    exit_after_ready: bool,
    ticks: u64,
    max_map_cells: usize,
    max_map_entities: usize,
    stage_timeout_seconds: u64,
    probe_skip_missing_externals: bool,
    identity_map: Option<&std::path::Path>,
    resource_archive: Option<&std::path::Path>,
) -> Result<()> {
    let started = std::time::Instant::now();
    eprintln!("BOOT_PROGRESS stage=Import path={}", input.display());
    let json = std::fs::read(input)?;
    let source_hash: [u8; 32] = {
        use sha2::Digest;
        sha2::Sha256::digest(&json).into()
    };
    let cache_path = input.with_extension("rdcache");
    if let Some((program, module, analysis, lowering)) =
        load_compiled_world_cache(&cache_path, source_hash)
    {
        eprintln!(
            "BOOT_PROGRESS stage=CacheHit path={} elapsed_ms={}",
            cache_path.display(),
            started.elapsed().as_millis()
        );
        return boot_loaded_open_dream_ecs(
            input,
            bind,
            runtime_tick_milliseconds,
            exit_after_ready,
            ticks,
            max_map_cells,
            max_map_entities,
            stage_timeout_seconds,
            probe_skip_missing_externals,
            identity_map,
            resource_archive,
            started,
            program,
            module,
            analysis,
            lowering,
        )
        .await;
    }
    let (sender, receiver) = std::sync::mpsc::sync_channel(1);
    std::thread::spawn(move || {
        let result = (|| {
            let program = rustydream_compiler_opendream::translate_slice(&json)
                .map_err(|error| anyhow::anyhow!("cannot import OpenDream program: {error}"))?;
            let module = rustydream_compiler_opendream::translate_mir_slice(&json)
                .map_err(|error| anyhow::anyhow!("cannot lower OpenDream MIR: {error}"))?;
            Ok::<_, anyhow::Error>((program, module))
        })();
        let _ = sender.send(result);
    });
    let (program, mut module) = receiver
        .recv_timeout(std::time::Duration::from_secs(stage_timeout_seconds))
        .map_err(|_| {
            anyhow::anyhow!("OpenDream import/lowering exceeded {stage_timeout_seconds}s")
        })??;
    rustydream_ir::optimize::optimize_module_in_place(&mut module);
    let analysis = rustydream_ir::analysis::analyze_module(&module);
    let lowering = rustydream_jit::CompiledModule::build_native_lowering_cache(&module)
        .map_err(|error| anyhow::anyhow!("cannot build native lowering cache: {error}"))?;
    if let Err(error) = store_compiled_world_cache(
        &cache_path,
        source_hash,
        &program,
        &module,
        &analysis,
        &lowering,
    ) {
        tracing::warn!(path = %cache_path.display(), %error, "could not persist compiled-world cache");
    }
    boot_loaded_open_dream_ecs(
        input,
        bind,
        runtime_tick_milliseconds,
        exit_after_ready,
        ticks,
        max_map_cells,
        max_map_entities,
        stage_timeout_seconds,
        probe_skip_missing_externals,
        identity_map,
        resource_archive,
        started,
        program,
        module,
        analysis,
        lowering,
    )
    .await
}

async fn boot_loaded_open_dream_ecs(
    input: &std::path::Path,
    bind: SocketAddr,
    runtime_tick_milliseconds: u64,
    exit_after_ready: bool,
    ticks: u64,
    max_map_cells: usize,
    max_map_entities: usize,
    stage_timeout_seconds: u64,
    probe_skip_missing_externals: bool,
    identity_map: Option<&std::path::Path>,
    resource_archive: Option<&std::path::Path>,
    started: std::time::Instant,
    program: rustydream_ir::Program,
    module: rustydream_ir::mir::Module,
    analysis: rustydream_ir::analysis::ModuleAnalysis,
    lowering: rustydream_jit::NativeLoweringCache,
) -> Result<()> {
    use rustydream_engine::boot::{BootOrchestrator, BootStatus};

    eprintln!(
        "BOOT_PROGRESS stage=Runtime elapsed_ms={}",
        started.elapsed().as_millis()
    );
    let project_root = input
        .parent()
        .ok_or_else(|| anyhow::anyhow!("OpenDream JSON has no project-root parent"))?;
    let capture_external_events = std::env::var_os("RUSTYDREAM_EXTERNAL_REPORT").is_some();
    let runtime = rustydream_ecs::MetadataRuntime::from_program(&program)
        .map_err(|error| anyhow::anyhow!("cannot build ECS metadata runtime: {error}"))?
        .with_external_event_capture(capture_external_events);
    // rust-g (in process), then the real verdigris binds.
    let runtime = rustydream_natives_rustg::install(runtime)
        .map_err(|error| anyhow::anyhow!("cannot register rust-g natives: {error}"))?;
    let runtime = rustydream_natives_verdigris::install(runtime)
        .map_err(|error| anyhow::anyhow!("cannot register the verdigris natives: {error}"))?
        .with_external_project_root(project_root)
        .map_err(|error| anyhow::anyhow!("cannot configure external natives: {error}"))?;
    let runtime = if probe_skip_missing_externals {
        tracing::warn!("diagnostic missing-external fallback enabled");
        runtime.with_missing_external_fallback()
    } else {
        runtime
    };
    let external_event_monitor = runtime.clone();
    let limits = rustydream_ecs::map_loader::MapLoadLimits {
        max_cells: max_map_cells,
        max_entities: max_map_entities,
    };
    let mut boot = BootOrchestrator::new(&program, &module, limits)
        .map_err(|error| anyhow::anyhow!("{error}"))?;
    let entrypoints = boot.entrypoints().clone();
    let native_tier_started = std::time::Instant::now();
    let mut vm = rustydream_ecs::EcsVm::with_runtime_optimized_full_native_analysis_and_lowering(
        module, analysis, lowering, runtime,
    )
    .map_err(|error| anyhow::anyhow!("cannot initialize ECS VM: {error}"))?;
    eprintln!(
        "BOOT_PROGRESS stage=NativeTierReady elapsed_ms={}",
        native_tier_started.elapsed().as_millis()
    );
    trim_process_working_set();
    let boot_profile = std::env::var_os("RUSTYDREAM_BOOT_PROFILE").is_some();
    vm.set_profile_interval(boot_profile.then_some(4_096));
    vm.set_profile_accumulate(boot_profile);
    vm.set_instruction_budget(100_000_000);
    vm.set_execution_timeout(Some(std::time::Duration::from_secs(
        stage_timeout_seconds.max(1),
    )));
    let mut lifecycle = rustydream_server::client_lifecycle::ClientLifecycle::default();
    let mut runtime = rustydream_engine::world_thread::EcsWorldThreadRuntime::new(&mut vm);
    let mut phase = boot.phase();
    let mut phase_started = std::time::Instant::now();
    let mut phase_instruction_counts = runtime.vm().lifetime_instruction_counts();
    eprintln!("BOOT_PROGRESS stage={phase:?} turn=0");

    for turn in 0..ticks {
        if phase_started.elapsed() > std::time::Duration::from_secs(stage_timeout_seconds) {
            let counts = runtime.vm().lifetime_instruction_counts();
            eprintln!(
                "BOOT_TIMEOUT_COUNTS stage={phase:?} elapsed_ms={} mir_instructions={} native_safepoints={}",
                phase_started.elapsed().as_millis(),
                counts.0.saturating_sub(phase_instruction_counts.0),
                counts.1.saturating_sub(phase_instruction_counts.1),
            );
            for fiber in runtime.vm().scheduler_fiber_diagnostics(8) {
                eprintln!("BOOT_TIMEOUT_FIBER {fiber}");
            }
            if boot_profile {
                let mut procedures = runtime.vm().execution_profile();
                procedures.sort_unstable_by_key(|row| std::cmp::Reverse(row.3));
                for (procedure, name, samples, invocations) in procedures.into_iter().take(20) {
                    eprintln!(
                        "BOOT_TIMEOUT_PROCEDURE procedure={procedure} name={name:?} samples={samples} invocations={invocations}"
                    );
                }
                let mut locations = runtime.vm().execution_location_profile();
                locations.sort_unstable_by_key(|row| std::cmp::Reverse(row.6));
                for (procedure, name, block, instruction, offset, operation, samples) in
                    locations.into_iter().take(20)
                {
                    eprintln!(
                        "BOOT_TIMEOUT_PROFILE procedure={procedure} name={name:?} block={block} instruction={instruction} offset={offset} samples={samples} operation={operation:?}"
                    );
                }
            }
            anyhow::bail!("boot phase {phase:?} exceeded {stage_timeout_seconds}s at turn {turn}");
        }
        match boot.pump(&mut runtime, &mut lifecycle) {
            BootStatus::Starting(_) => {}
            BootStatus::Ready { client_effects } => {
                let counts = runtime.vm().lifetime_instruction_counts();
                eprintln!(
                    "BOOT_PHASE_METRICS stage={phase:?} elapsed_ms={} mir_instructions={} native_safepoints={}",
                    phase_started.elapsed().as_millis(),
                    counts.0.saturating_sub(phase_instruction_counts.0),
                    counts.1.saturating_sub(phase_instruction_counts.1),
                );
                if boot_profile {
                    let mut locations = runtime.vm().execution_location_profile();
                    locations.sort_unstable_by_key(|row| std::cmp::Reverse(row.6));
                    for (procedure, name, block, instruction, offset, operation, samples) in
                        locations.into_iter().take(20)
                    {
                        eprintln!(
                            "BOOT_PROFILE procedure={procedure} name={name:?} block={block} instruction={instruction} offset={offset} samples={samples} operation={operation:?}"
                        );
                    }
                }
                runtime.vm_mut().start_world_time();
                // Boot benefits from coarse quanta, but a live world must
                // regularly return to the network pump even when one DM
                // subsystem remains perpetually runnable.
                // A 100-instruction quantum made large cooperative startup
                // work (notably lighting/overlay initialization) share CPU at
                // instruction-level granularity with tiny controller loops.
                // Fair queue rotation now prevents starvation, so use a
                // coarse quantum that amortizes frame/list dispatch while the
                // 75 ms wall slice remains the host responsiveness bound.
                // The per-instruction wall deadline is the primary
                // responsiveness bound. CHOMP exhausted 10k instructions in
                // a few milliseconds inside InitAtom, leaving most of the
                // host slice unused because a ready pass visits each fiber
                // once. Keep a coarse safety quantum and normally yield on
                // the measured wall deadline.
                runtime.vm_mut().set_scheduler_quantum(1_000_000);
                runtime
                    .vm_mut()
                    .set_scheduler_tick_duration(std::time::Duration::from_millis(
                        runtime_tick_milliseconds,
                    ));
                // CHOMP performs substantial cooperative initialization after
                // world/New returns. A 10 ms slice at a 100 ms host cadence
                // artificially limited that work to ~10% duty cycle and made
                // Mapping alone take over a minute. The network listener runs
                // independently; a bounded 75 ms world slice remains below
                // the host cadence while allowing startup to use the CPU.
                runtime
                    .vm_mut()
                    .set_scheduler_wall_slice(std::time::Duration::from_millis(75));
                // The phase timeout protects bounded boot diagnostics; it is
                // not a DM execution limit. Long-lived subsystem fibers may
                // legitimately survive and resume for the life of the world.
                runtime.vm_mut().set_execution_timeout(None);
                if let Some(interval) = std::env::var_os("RUSTYDREAM_LIVE_PROGRESS_INTERVAL")
                    .and_then(|value| value.to_str()?.parse::<usize>().ok())
                    .filter(|interval| *interval > 0)
                {
                    runtime.vm_mut().set_progress_interval(Some(interval));
                }
                for error in runtime.vm_mut().drain_runtime_errors() {
                    tracing::warn!(%error, "DM runtime error during boot");
                }
                for error in runtime.vm_mut().drain_background_failures() {
                    tracing::warn!(%error, "background DM fiber failed during boot");
                }
                let ticker_global = program
                    .globals
                    .iter()
                    .find(|global| global.name == "SSticker")
                    .and_then(|global| global.id);
                let master_global = program
                    .globals
                    .iter()
                    .find(|global| global.name == "Master")
                    .and_then(|global| global.id);
                let init_stage_completed_global = program
                    .globals
                    .iter()
                    .find(|global| global.name == "init_stage_completed")
                    .and_then(|global| global.id);
                if let Some(master_id) = master_global {
                    let master = runtime.vm().load_global(master_id)?;
                    if let rustydream_ecs::DmValue::Entity(entity) = master {
                        let subsystems = runtime.vm().load_field(entity, "subsystems")?;
                        let subsystem_count = match &subsystems {
                            rustydream_ecs::DmValue::List(list)
                            | rustydream_ecs::DmValue::AssociativeList(list) => list.len(),
                            _ => 0,
                        };
                        let initialized_subsystems = match &subsystems {
                            rustydream_ecs::DmValue::List(list)
                            | rustydream_ecs::DmValue::AssociativeList(list) => list
                                .values()
                                .into_iter()
                                .filter_map(|value| match value {
                                    rustydream_ecs::DmValue::Entity(entity) => Some(entity),
                                    _ => None,
                                })
                                .filter(|subsystem| {
                                    runtime
                                        .vm()
                                        .load_field(*subsystem, "initialized")
                                        .is_ok_and(|value| value.truthy())
                                })
                                .count(),
                            _ => 0,
                        };
                        let init_stage = program
                            .types
                            .iter()
                            .find(|ty| ty.path == "/datum/controller/master")
                            .and_then(|ty| ty.global_variables.get("init_stage_completed"))
                            .and_then(|id| runtime.vm().load_global(*id).ok())
                            .unwrap_or(rustydream_ecs::DmValue::Null);
                        eprintln!(
                            "MASTER_STATE entity={entity:?} subsystems={subsystem_count} initialized={initialized_subsystems} init_stage={init_stage:?} iteration={:?} runlevel={:?} processing={:?}",
                            runtime.vm().load_field(entity, "iteration")?,
                            runtime.vm().load_field(entity, "current_runlevel")?,
                            runtime.vm().load_field(entity, "processing")?,
                        );
                        for fiber in runtime.vm().scheduler_fiber_diagnostics(8) {
                            eprintln!("SCHEDULER_STATE {fiber}");
                        }
                    } else {
                        eprintln!("MASTER_STATE value={master:?}");
                    }
                }
                println!(
                    "READY turns={} world_type={} global_init={:?} world_init={:?} world_new={:?} entities={} elapsed_ms={}",
                    turn + 1,
                    entrypoints.world_type,
                    entrypoints.global_initializer,
                    entrypoints.world_initializer,
                    entrypoints.world_new,
                    runtime.vm().world().entities().len(),
                    started.elapsed().as_millis()
                );
                if exit_after_ready {
                    return Ok(());
                }
                let client_entrypoints =
                    rustydream_engine::live_server::ClientRuntimeEntrypoints::resolve(&program)
                        .map_err(|error| anyhow::anyhow!("cannot configure live world: {error}"))?;
                let mut live_world = if let Some(path) = identity_map {
                    rustydream_engine::live_server::LiveWorldCoordinator::with_lifecycle_and_identity_provider(
                        client_entrypoints,
                        lifecycle,
                        std::sync::Arc::new(load_identity_map(path)?),
                    )?
                } else if bind.ip().is_loopback() {
                    rustydream_engine::live_server::LiveWorldCoordinator::with_lifecycle_and_identity_provider(
                        client_entrypoints,
                        lifecycle,
                        std::sync::Arc::new(LocalLoopbackIdentityProvider),
                    )?
                } else {
                    rustydream_engine::live_server::LiveWorldCoordinator::with_lifecycle(
                        client_entrypoints,
                        lifecycle,
                    )?
                };
                let initial = live_world.publish_boot_ready(&mut runtime, client_effects);
                report_live_progress(&rustydream_engine::live_server::LiveWorldProgress {
                    bridge: initial,
                    network_errors: Vec::new(),
                    background_failures: Vec::new(),
                    runtime_errors: Vec::new(),
                });
                drop(boot);
                trim_process_working_set();
                let mut resource_paths = program.resources.clone();
                // The initialization table is the compiler resource manifest,
                // plus the separately-declared interface. Other resource-like
                // strings are runtime load_rsc candidates and must not change
                // phase-two's startup resource count.
                if let Some(interface) = program.interface.as_ref()
                    && !resource_paths
                        .iter()
                        .any(|path| path.replace('\\', "/") == interface.replace('\\', "/"))
                {
                    resource_paths.push(interface.clone());
                }
                let resource_catalog =
                    rustydream_server::RuntimeResourceCatalog::from_project_with_rsc(
                        project_root,
                        resource_paths,
                        resource_archive,
                    )?;
                let result = run_booted_ecs_world(
                    bind,
                    resource_catalog,
                    project_root,
                    program.interface.as_deref(),
                    runtime_tick_milliseconds,
                    stage_timeout_seconds,
                    &mut runtime,
                    &mut live_world,
                    master_global,
                    ticker_global,
                    init_stage_completed_global,
                    boot_profile,
                )
                .await;
                if std::env::var_os("RUSTYDREAM_EXTERNAL_REPORT").is_some() {
                    report_external_calls(&external_event_monitor);
                }
                return result;
            }
            BootStatus::Failed(error) => return Err(anyhow::anyhow!("{error}")),
        }
        if boot.phase() != phase {
            let counts = runtime.vm().lifetime_instruction_counts();
            eprintln!(
                "BOOT_PHASE_METRICS stage={phase:?} elapsed_ms={} mir_instructions={} native_safepoints={}",
                phase_started.elapsed().as_millis(),
                counts.0.saturating_sub(phase_instruction_counts.0),
                counts.1.saturating_sub(phase_instruction_counts.1),
            );
            if boot_profile {
                for (operation, requests) in runtime
                    .vm()
                    .native_host_request_profile()
                    .into_iter()
                    .take(20)
                {
                    eprintln!(
                        "BOOT_NATIVE_HOST_PROFILE stage={phase:?} operation={operation:?} requests={requests}"
                    );
                }
                for (intrinsic, calls) in
                    runtime.vm().native_intrinsic_profile().into_iter().take(20)
                {
                    eprintln!(
                        "BOOT_NATIVE_INTRINSIC_PROFILE stage={phase:?} intrinsic={intrinsic} calls={calls}"
                    );
                }
                for (procedure, name, block, instruction, offset, operation, samples) in runtime
                    .vm()
                    .execution_location_profile()
                    .into_iter()
                    .take(20)
                {
                    eprintln!(
                        "BOOT_MIR_PROFILE stage={phase:?} procedure={procedure} name={name:?} block={block} instruction={instruction} offset={offset} samples={samples} operation={operation:?}"
                    );
                }
            }
            phase = boot.phase();
            phase_started = std::time::Instant::now();
            phase_instruction_counts = counts;
            eprintln!("BOOT_PROGRESS stage={phase:?} turn={}", turn + 1);
        }
    }
    anyhow::bail!(
        "boot did not finish within {ticks} turns; current phase: {:?}",
        boot.phase()
    )
}

fn report_external_calls(runtime: &rustydream_ecs::MetadataRuntime) {
    let mut calls = std::collections::BTreeMap::<(String, String, bool), usize>::new();
    for event in runtime.external_call_events() {
        *calls
            .entry((event.library, event.symbol, event.used_fallback))
            .or_default() += 1;
    }
    for ((library, symbol, fallback), count) in calls {
        eprintln!(
            "EXTERNAL_CALL library={library:?} symbol={symbol:?} count={count} fallback={fallback}"
        );
    }
}

const COMPILED_WORLD_CACHE_MAGIC: &[u8; 16] = b"RUSTYDREAM-RDC12";
const MAX_COMPILED_WORLD_CACHE_BYTES: usize = 2 * 1024 * 1024 * 1024;

fn compiled_world_cache_key(source_hash: [u8; 32]) -> [u8; 32] {
    compiled_world_cache_key_from(
        source_hash,
        rustydream_ir::SCHEMA_VERSION,
        "native-runtime-abi-7",
        &format!("{}-{}", std::env::consts::ARCH, std::env::consts::OS),
        option_env!("CARGO_CFG_TARGET_FEATURE").unwrap_or(""),
        "cranelift-0.116",
        env!("RUSTYDREAM_BUILD_IDENTITY"),
    )
}

fn compiled_world_cache_key_from(
    source_hash: [u8; 32],
    schema: u32,
    runtime_abi: &str,
    target: &str,
    cpu_features: &str,
    cranelift: &str,
    build: &str,
) -> [u8; 32] {
    use sha2::Digest;
    let mut hash = sha2::Sha256::new();
    hash.update(source_hash);
    hash.update(schema.to_le_bytes());
    for component in [runtime_abi, target, cpu_features, cranelift, build] {
        hash.update((component.len() as u64).to_le_bytes());
        hash.update(component.as_bytes());
    }
    hash.finalize().into()
}

fn load_compiled_world_cache(
    path: &std::path::Path,
    source_hash: [u8; 32],
) -> Option<(
    rustydream_ir::Program,
    rustydream_ir::mir::Module,
    rustydream_ir::analysis::ModuleAnalysis,
    rustydream_jit::NativeLoweringCache,
)> {
    let metadata = std::fs::metadata(path).ok()?;
    if metadata.len() > MAX_COMPILED_WORLD_CACHE_BYTES as u64 {
        return None;
    }
    let bytes = std::fs::read(path).ok()?;
    let cache_key = compiled_world_cache_key(source_hash);
    let header_length = COMPILED_WORLD_CACHE_MAGIC.len() + cache_key.len() + 32;
    if bytes.len() <= header_length + 24
        || &bytes[..COMPILED_WORLD_CACHE_MAGIC.len()] != COMPILED_WORLD_CACHE_MAGIC
        || bytes[COMPILED_WORLD_CACHE_MAGIC.len()..COMPILED_WORLD_CACHE_MAGIC.len() + 32]
            != cache_key
    {
        return None;
    }
    use sha2::Digest;
    let checksum_start = COMPILED_WORLD_CACHE_MAGIC.len() + 32;
    if sha2::Sha256::digest(bytes.get(header_length..)?).as_slice()
        != bytes.get(checksum_start..checksum_start + 32)?
    {
        return None;
    }
    let lengths = bytes.get(header_length..header_length + 24)?;
    let program_length = u64::from_le_bytes(lengths[..8].try_into().ok()?) as usize;
    let module_length = u64::from_le_bytes(lengths[8..16].try_into().ok()?) as usize;
    let analysis_length = u64::from_le_bytes(lengths[16..].try_into().ok()?) as usize;
    let program_start = header_length + 24;
    let module_start = program_start.checked_add(program_length)?;
    let analysis_start = module_start.checked_add(module_length)?;
    let lowering_start = analysis_start.checked_add(analysis_length)?;
    let program = serde_json::from_slice(bytes.get(program_start..module_start)?).ok()?;
    let module = bincode::deserialize(bytes.get(module_start..analysis_start)?).ok()?;
    let analysis = bincode::deserialize(bytes.get(analysis_start..lowering_start)?).ok()?;
    let lowering = bincode::deserialize(bytes.get(lowering_start..)?).ok()?;
    Some((program, module, analysis, lowering))
}

fn store_compiled_world_cache(
    path: &std::path::Path,
    source_hash: [u8; 32],
    program: &rustydream_ir::Program,
    module: &rustydream_ir::mir::Module,
    analysis: &rustydream_ir::analysis::ModuleAnalysis,
    lowering: &rustydream_jit::NativeLoweringCache,
) -> Result<()> {
    // Program retains a small amount of arbitrary JSON metadata and therefore
    // needs a self-describing encoding. Verified MIR contains only concrete
    // serde data and benefits substantially from bincode.
    let program_payload = serde_json::to_vec(program)?;
    let module_payload = bincode::serialize(module)?;
    let analysis_payload = bincode::serialize(analysis)?;
    let lowering_payload = bincode::serialize(lowering)?;
    let mut payload = Vec::with_capacity(
        24 + program_payload.len()
            + module_payload.len()
            + analysis_payload.len()
            + lowering_payload.len(),
    );
    payload.extend_from_slice(&(program_payload.len() as u64).to_le_bytes());
    payload.extend_from_slice(&(module_payload.len() as u64).to_le_bytes());
    payload.extend_from_slice(&(analysis_payload.len() as u64).to_le_bytes());
    payload.extend_from_slice(&program_payload);
    payload.extend_from_slice(&module_payload);
    payload.extend_from_slice(&analysis_payload);
    payload.extend_from_slice(&lowering_payload);
    use sha2::Digest;
    let checksum = sha2::Sha256::digest(&payload);
    let cache_key = compiled_world_cache_key(source_hash);
    let mut bytes = Vec::with_capacity(
        COMPILED_WORLD_CACHE_MAGIC.len() + cache_key.len() + checksum.len() + payload.len(),
    );
    bytes.extend_from_slice(COMPILED_WORLD_CACHE_MAGIC);
    bytes.extend_from_slice(&cache_key);
    bytes.extend_from_slice(&checksum);
    bytes.extend_from_slice(&payload);
    let temporary = path.with_extension(format!("rdcache.{}.tmp", std::process::id()));
    std::fs::write(&temporary, bytes)?;
    replace_cache_file(&temporary, path)?;
    Ok(())
}

#[cfg(windows)]
fn replace_cache_file(temporary: &std::path::Path, path: &std::path::Path) -> std::io::Result<()> {
    use std::os::windows::ffi::OsStrExt;
    let temporary = temporary
        .as_os_str()
        .encode_wide()
        .chain(Some(0))
        .collect::<Vec<_>>();
    let path = path
        .as_os_str()
        .encode_wide()
        .chain(Some(0))
        .collect::<Vec<_>>();
    let flags = windows_sys::Win32::Storage::FileSystem::MOVEFILE_REPLACE_EXISTING
        | windows_sys::Win32::Storage::FileSystem::MOVEFILE_WRITE_THROUGH;
    // Concurrent boot probes may briefly have the old cache open while this
    // process publishes the replacement. Windows refuses the atomic replace
    // in that interval, unlike Unix rename semantics, so retry only the two
    // transient sharing errors with a tight bound.
    for attempt in 0..20 {
        if unsafe {
            windows_sys::Win32::Storage::FileSystem::MoveFileExW(
                temporary.as_ptr(),
                path.as_ptr(),
                flags,
            )
        } != 0
        {
            return Ok(());
        }
        let error = std::io::Error::last_os_error();
        let transient = matches!(error.raw_os_error(), Some(5 | 32));
        if !transient || attempt == 19 {
            return Err(error);
        }
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
    unreachable!("bounded cache replace loop always returns")
}

#[cfg(not(windows))]
fn replace_cache_file(temporary: &std::path::Path, path: &std::path::Path) -> std::io::Result<()> {
    std::fs::rename(temporary, path)
}

async fn run_booted_ecs_world(
    bind: SocketAddr,
    resources: rustydream_server::RuntimeResourceCatalog,
    project_root: &std::path::Path,
    interface: Option<&str>,
    runtime_tick_milliseconds: u64,
    shutdown_timeout_seconds: u64,
    runtime: &mut rustydream_engine::world_thread::EcsWorldThreadRuntime<'_>,
    live_world: &mut rustydream_engine::live_server::LiveWorldCoordinator,
    master_global: Option<u32>,
    ticker_global: Option<u32>,
    init_stage_completed_global: Option<u32>,
    boot_profile: bool,
) -> Result<()> {
    anyhow::ensure!(
        runtime_tick_milliseconds > 0,
        "runtime tick interval must be greater than zero"
    );
    let [world_x, world_y, world_z] = runtime.vm().world_dimensions();
    let world_dimensions = [
        u16::try_from(world_x).map_err(|_| {
            anyhow::anyhow!("world X extent {world_x} exceeds BYOND 516 wire range")
        })?,
        u16::try_from(world_y).map_err(|_| {
            anyhow::anyhow!("world Y extent {world_y} exceeds BYOND 516 wire range")
        })?,
        u16::try_from(world_z).map_err(|_| {
            anyhow::anyhow!("world Z extent {world_z} exceeds BYOND 516 wire range")
        })?,
    ];
    let topology_started = std::time::Instant::now();
    let topology = runtime.vm().world_map_topology()?;
    let topology_ms = topology_started.elapsed().as_millis();
    anyhow::ensure!(
        topology.dimensions == [world_x, world_y, world_z],
        "world topology dimensions changed during publication"
    );
    let mut world_layout = rustydream_server::RuntimeWorldLayout::from_area_entities(
        world_dimensions,
        &topology.area_entities,
    )?;
    world_layout.world_name = project_root
        .file_name()
        .and_then(|name| name.to_str())
        .unwrap_or("RustyDream")
        .to_owned();
    if let Some(world) = runtime.vm().world_entity() {
        if let Ok(rustydream_ecs::DmValue::String(name)) = runtime.vm().load_field(world, "name")
            && !name.is_empty()
        {
            world_layout.world_name = name;
        }
        if let Ok(rustydream_ecs::DmValue::String(status)) =
            runtime.vm().load_field(world, "status")
        {
            world_layout.status = status;
        }
        if let Ok(rustydream_ecs::DmValue::Number(icon_size)) =
            runtime.vm().load_field(world, "icon_size")
            && icon_size.is_finite()
            && icon_size >= 1.0
            && icon_size <= f64::from(u16::MAX)
        {
            let icon_size = icon_size as u16;
            world_layout.icon_dimensions = [icon_size, icon_size];
        }
        if let Ok(rustydream_ecs::DmValue::Number(fps)) = runtime.vm().load_field(world, "fps")
            && fps.is_finite()
            && fps > 0.0
        {
            world_layout.tick_interval_ms =
                (1000.0 / fps).round().clamp(1.0, f64::from(u16::MAX)) as u16;
        }
        match runtime.vm().load_field(world, "view") {
            Ok(rustydream_ecs::DmValue::Number(radius))
                if radius.is_finite() && radius >= 0.0 && radius < 32767.0 =>
            {
                let span = (radius as u16).saturating_mul(2).saturating_add(1);
                world_layout.view_size = [span, span];
            }
            Ok(rustydream_ecs::DmValue::String(view)) => {
                let mut dimensions = view.split('x');
                if let (Some(width), Some(height), None) =
                    (dimensions.next(), dimensions.next(), dimensions.next())
                    && let (Ok(width), Ok(height)) =
                        (width.trim().parse::<u16>(), height.trim().parse::<u16>())
                    && width != 0
                    && height != 0
                {
                    world_layout.view_size = [width, height];
                }
            }
            _ => {}
        }
    }
    println!(
        "WORLD_IDENTITY name={:?} status={:?} instance=0x{:08x}",
        world_layout.world_name,
        world_layout.status,
        rustydream_server::runtime_world_instance_word_for_diagnostics(&world_layout.world_name)
    );
    if let Some(interface) = interface {
        let relative = std::path::Path::new(interface);
        anyhow::ensure!(
            !relative.is_absolute()
                && !relative.components().any(|component| matches!(
                    component,
                    std::path::Component::ParentDir
                        | std::path::Component::RootDir
                        | std::path::Component::Prefix(_)
                )),
            "world interface escapes project: {interface}"
        );
        let interface_path = project_root.join(relative);
        world_layout.interface_definition = std::fs::read(&interface_path)
            .with_context(|| format!("cannot read world interface {}", interface_path.display()))?;
    }
    let layout_ms = topology_started.elapsed().as_millis() - topology_ms;
    let area_snapshot_started = std::time::Instant::now();
    let mut area_appearance_by_entity = std::collections::BTreeMap::new();
    for &entity in &topology.area_entities {
        if area_appearance_by_entity.contains_key(&entity) {
            continue;
        }
        let appearance = runtime.vm().atom_appearance_snapshot_bits(entity)?;
        area_appearance_by_entity.insert(
            entity,
            runtime_appearance(appearance, rustydream_server::RuntimeAppearanceKind::Area),
        );
    }
    let area_snapshot_ms = area_snapshot_started.elapsed().as_millis();
    let area_install_started = std::time::Instant::now();
    world_layout.install_area_appearances(&topology.area_entities, &area_appearance_by_entity)?;
    let area_install_ms = area_install_started.elapsed().as_millis();
    let turf_started = std::time::Instant::now();
    let mut default_turf_appearances =
        std::collections::BTreeMap::<u32, rustydream_server::RuntimeAppearance>::new();
    let mut default_turf_hits = 0usize;
    world_layout.install_turf_appearances(topology.turf_entities.iter().map(|&entity| {
        let default_type = runtime.vm().atom_appearance_default_type(entity)?;
        if let Some(type_id) = default_type
            && let Some(appearance) = default_turf_appearances.get(&type_id)
        {
            default_turf_hits += 1;
            return Ok(appearance.clone());
        }
        let appearance = runtime_appearance(
            runtime.vm().atom_appearance_snapshot_bits(entity)?,
            rustydream_server::RuntimeAppearanceKind::Turf,
        );
        if let Some(type_id) = default_type {
            default_turf_appearances.insert(type_id, appearance.clone());
        }
        Ok::<_, anyhow::Error>(appearance)
    }))?;
    println!(
        "WORLD_PUBLICATION cells={} distinct_areas={} appearances={} snapshot_ms={} topology_ms={} layout_ms={} area_snapshot_ms={} area_install_ms={} turf_ms={} default_turf_hits={}",
        world_layout.area_instances.len(),
        world_layout.area_appearances.len(),
        world_layout.appearances.len(),
        topology_started.elapsed().as_millis(),
        topology_ms,
        layout_ms,
        area_snapshot_ms,
        area_install_ms,
        turf_started.elapsed().as_millis(),
        default_turf_hits
    );
    if let Some((registration, id, path)) = resources.first_dmi_registration() {
        println!("WORLD_RESOURCE first_dmi_registration={registration} id={id:#010x} path={path}");
    }
    let listener =
        rustydream_server::runtime_listener::RuntimeListener::bind_with_resources_and_layout(
            bind,
            resources,
            world_layout,
        )
        .await?;
    let local_addr = listener.local_addr();
    let (events_tx, events_rx) = std::sync::mpsc::channel();
    let (shutdown_tx, shutdown_rx) = tokio::sync::watch::channel(false);
    let metrics = std::sync::Arc::new(rustydream_server::ServerConnectionMetrics::default());
    let mut server_task =
        tokio::spawn(listener.run(events_tx, shutdown_rx, std::sync::Arc::clone(&metrics)));
    let runtime_tick_period = std::time::Duration::from_millis(runtime_tick_milliseconds);
    let mut next_runtime_tick = tokio::time::Instant::now();
    println!(
        "LISTENING bind={local_addr} identity={}",
        if bind.ip().is_loopback() {
            "local-token"
        } else {
            "external-required"
        }
    );
    let mut scheduler_diagnostic_at = std::time::Instant::now() + std::time::Duration::from_secs(5);
    let mut execution_profile = std::collections::BTreeMap::<u32, (String, u64, u64)>::new();
    let mut location_profile =
        std::collections::BTreeMap::<(u32, usize, usize), (String, u32, String, u64)>::new();
    let exit_after_runtime_ticks = std::env::var("RUSTYDREAM_EXIT_AFTER_RUNTIME_TICKS")
        .ok()
        .and_then(|value| value.parse::<u64>().ok())
        .filter(|value| *value > 0);
    let exit_after_initialization_ticks =
        std::env::var("RUSTYDREAM_EXIT_AFTER_INITIALIZATION_TICKS")
            .ok()
            .and_then(|value| value.parse::<u64>().ok())
            .filter(|value| *value > 0);
    let working_set_trim_interval = std::env::var("RUSTYDREAM_WORKING_SET_TRIM_INTERVAL")
        .ok()
        .and_then(|value| value.parse::<u64>().ok())
        .unwrap_or(500);
    let working_set_trim_threshold_bytes =
        std::env::var("RUSTYDREAM_WORKING_SET_TRIM_THRESHOLD_MIB")
            .ok()
            .and_then(|value| value.parse::<usize>().ok())
            .unwrap_or(1536)
            .saturating_mul(1024 * 1024);
    let fast_forward_initialization = std::env::var("RUSTYDREAM_FAST_FORWARD_INITIALIZATION")
        .ok()
        .map(|value| !matches!(value.as_str(), "0" | "false" | "FALSE" | "no" | "NO"))
        .unwrap_or(true);
    let mut initialization_fast_forward_active = false;
    let mut initialization_completed_at = None;
    let runtime_started = std::time::Instant::now();
    let runtime_start_counts = runtime.vm().lifetime_instruction_counts();
    let mut runtime_ticks = 0_u64;
    let mut runtime_host_slices = 0_u64;
    let mut working_set_trimmer =
        AdaptiveWorkingSetTrimmer::new(working_set_trim_threshold_bytes, working_set_trim_interval);
    let initialization_slice_milliseconds = std::env::var("RUSTYDREAM_FAST_FORWARD_SLICE_MS")
        .ok()
        .and_then(|value| value.parse::<u64>().ok())
        .unwrap_or(5)
        .max(1);
    let runtime_fiber_diagnostics = std::env::var("RUSTYDREAM_RUNTIME_FIBER_DIAGNOSTICS")
        .ok()
        .is_some_and(|value| !matches!(value.as_str(), "0" | "false" | "FALSE" | "no" | "NO"));

    loop {
        let runtime_tick = tokio::time::sleep_until(next_runtime_tick);
        tokio::pin!(runtime_tick);
        tokio::select! {
            _ = &mut runtime_tick => {
                // Let DM's own tick-budget checks run before the host safety
                // deadline. CHOMP pauses subsystems at 80% tick usage; a 75%
                // host preemption repeatedly suspended the instruction just
                // before MC_TICK_CHECK, reset tick_usage on the next host tick,
                // and allowed GC HandleQueue to monopolize the master until
                // its failsafe restarted it. Networking is handled by the
                // independent listener, while this deadline remains the bound
                // for genuinely non-cooperative DM code.
                let active_clients = metrics.snapshot().0;
                let fast_forward_slice = initialization_fast_forward_active
                    && active_clients == 0;
                runtime.vm_mut().set_scheduler_wall_slice(
                    std::time::Duration::from_millis(if fast_forward_slice {
                        // Fast-forward runs back-to-back with no host-cadence
                        // sleep. A short host slice preserves responsiveness;
                        // exhausting it does not itself commit a DM tick.
                        // Cooperative completion/sleep or one accumulated DM
                        // tick of CPU is the logical-time boundary.
                        initialization_slice_milliseconds
                    } else if active_clients == 0 {
                        runtime_tick_milliseconds
                            .saturating_mul(95)
                            .checked_div(100)
                            .unwrap_or(1)
                            .max(1)
                    } else {
                        runtime_tick_milliseconds
                            .saturating_mul(90)
                            .checked_div(100)
                            .unwrap_or(1)
                            .max(1)
                    }),
                );
                let scheduler_tick_before = runtime.vm().scheduler_tick();
                report_live_progress(&live_world.pump(runtime, &events_rx));
                runtime_host_slices = runtime_host_slices.saturating_add(1);
                let committed_ticks = runtime
                    .vm()
                    .scheduler_tick()
                    .saturating_sub(scheduler_tick_before);
                runtime_ticks = runtime_ticks.saturating_add(committed_ticks);
                if committed_ticks != 0 && runtime_ticks % 100 == 0 {
                    let handles = runtime.vm().native_handle_counts();
                    let entity_diagnostics = runtime.vm().entity_diagnostics();
                    let init_stage = init_stage_completed_global
                        .and_then(|global| runtime.vm().load_global(global).ok());
                    let master_state = master_global
                        .and_then(|global| runtime.vm().load_global(global).ok())
                        .and_then(|value| match value {
                            rustydream_ecs::DmValue::Entity(entity) => Some(entity),
                            _ => None,
                        })
                        .map(|entity| {
                            let current = runtime
                                .vm()
                                .load_field(entity, "current_initializing_subsystem")
                                .ok();
                            let current_name = current.as_ref().and_then(|value| match value {
                                rustydream_ecs::DmValue::Entity(entity) => {
                                    runtime.vm().load_field(*entity, "name").ok()
                                }
                                _ => None,
                            });
                            (
                                runtime.vm().load_field(entity, "iteration").ok(),
                                runtime.vm().load_field(entity, "current_runlevel").ok(),
                                runtime.vm().load_field(entity, "processing").ok(),
                                current,
                                current_name,
                            )
                        });
                    eprintln!(
                        "RUNTIME_PROGRESS ticks={runtime_ticks} scheduler_tick={} world_time={} entity_slots={} entity_diagnostics={entity_diagnostics:?} native_list_handles={} native_value_handles={} init_stage={init_stage:?} master_state={master_state:?}",
                        runtime.vm().scheduler_tick(),
                        runtime.vm().world_time(),
                        runtime.vm().entity_count(),
                        handles.0,
                        handles.1,
                    );
                    if runtime_fiber_diagnostics {
                        for fiber in runtime.vm().scheduler_fiber_diagnostics(8) {
                            eprintln!("RUNTIME_PROGRESS_FIBER {fiber}");
                        }
                    }
                    if runtime_ticks % 500 == 0 {
                        eprintln!(
                            "RUNTIME_PROGRESS_TYPES {:?}",
                            runtime.vm().largest_entity_type_populations(20)
                        );
                    }
                }
                if working_set_trimmer.should_sample(runtime_ticks) {
                    if let Some(bytes) = process_working_set_bytes() {
                        if working_set_trimmer.observe(runtime_ticks, bytes) {
                            trim_process_working_set();
                            working_set_trimmer.trimmed(
                                runtime_ticks,
                                process_working_set_bytes().unwrap_or(bytes),
                            );
                        }
                    }
                }
                let initialization_complete = init_stage_completed_global
                    .and_then(|global| runtime.vm().load_global(global).ok())
                    .is_some_and(|value| matches!(value, rustydream_ecs::DmValue::Number(stage) if stage >= 4.0));
                if initialization_complete && initialization_completed_at.is_none() {
                    initialization_completed_at = Some(runtime_ticks);
                    println!(
                        "INITIALIZATION_COMPLETE ticks={runtime_ticks} host_slices={runtime_host_slices} scheduler_tick={} world_time={} elapsed_ms={}",
                        runtime.vm().scheduler_tick(),
                        runtime.vm().world_time(),
                        runtime_started.elapsed().as_millis(),
                    );
                }
                let fast_forward_now = fast_forward_initialization
                    && active_clients == 0
                    && !initialization_complete;
                next_runtime_tick = next_tick_deadline(
                    next_runtime_tick,
                    tokio::time::Instant::now(),
                    runtime_tick_period,
                    fast_forward_now,
                    initialization_fast_forward_active,
                );
                initialization_fast_forward_active = fast_forward_now;
                if boot_profile {
                    for (id, name, samples, invocations) in runtime.vm().execution_profile() {
                        let row = execution_profile.entry(id).or_insert((name, 0, 0));
                        // The VM retains cumulative counters while boot
                        // profiling is enabled. Mirror its latest snapshot;
                        // summing snapshots would count every earlier sample
                        // once per host tick.
                        row.1 = samples;
                        row.2 = invocations;
                    }
                    for (id, name, block, instruction, offset, operation, samples) in
                        runtime.vm().execution_location_profile()
                    {
                        let row = location_profile
                            .entry((id, block, instruction))
                            .or_insert((name, offset, operation, 0));
                        row.3 = samples;
                    }
                }
                if std::time::Instant::now() >= scheduler_diagnostic_at {
                    let fibers = runtime.vm().scheduler_fiber_diagnostics(8);
                    if !fibers.is_empty() {
                        tracing::info!(tick = runtime.vm().scheduler_tick(), fibers = ?fibers, "DM scheduler active");
                    }
                    let master_entity = master_global
                        .and_then(|id| runtime.vm().load_global(id).ok())
                        .and_then(|value| match value {
                            rustydream_ecs::DmValue::Entity(entity) => Some(entity),
                            _ => None,
                        });
                    if let Some(master) = master_entity {
                        let queue_head = runtime.vm().load_field(master, "queue_head");
                        let queue_head_name = queue_head
                            .as_ref()
                            .ok()
                            .and_then(|value| match value {
                                rustydream_ecs::DmValue::Entity(entity) => runtime
                                    .vm()
                                    .load_field(*entity, "name")
                                    .ok(),
                                _ => None,
                            });
                        let current_initializing_subsystem = runtime
                            .vm()
                            .load_field(master, "current_initializing_subsystem");
                        let current_initializing_subsystem_name = current_initializing_subsystem
                            .as_ref()
                            .ok()
                            .and_then(|value| match value {
                                rustydream_ecs::DmValue::Entity(entity) => runtime
                                    .vm()
                                    .load_field(*entity, "name")
                                    .ok(),
                                _ => None,
                            });
                        let subsystem_activity = runtime
                            .vm()
                            .load_field(master, "subsystems")
                            .ok()
                            .and_then(|value| match value {
                                rustydream_ecs::DmValue::List(list) => Some(
                                    list.values()
                                        .into_iter()
                                        .filter_map(|value| match value {
                                            rustydream_ecs::DmValue::Entity(entity) => Some(entity),
                                            _ => None,
                                        })
                                        .filter_map(|entity| {
                                            let fired = match runtime
                                                .vm()
                                                .load_field(entity, "times_fired")
                                                .ok()?
                                            {
                                                rustydream_ecs::DmValue::Number(value) => value,
                                                _ => return None,
                                            };
                                            (fired > 0.0).then(|| {
                                                let name = runtime
                                                    .vm()
                                                    .load_field(entity, "name")
                                                    .unwrap_or(rustydream_ecs::DmValue::Null);
                                                (name, fired)
                                            })
                                        })
                                        .collect::<Vec<_>>(),
                                ),
                                _ => None,
                            });
                        tracing::info!(
                            entity = ?master,
                            tick = runtime.vm().scheduler_tick(),
                            world_time = runtime.vm().world_time(),
                            iteration = ?runtime.vm().load_field(master, "iteration"),
                            runlevel = ?runtime.vm().load_field(master, "current_runlevel"),
                            init_stage_completed = ?init_stage_completed_global
                                .and_then(|id| runtime.vm().load_global(id).ok()),
                            current_initializing_subsystem = ?current_initializing_subsystem,
                            current_initializing_subsystem_name = ?current_initializing_subsystem_name,
                            queue_head = ?queue_head,
                            queue_head_name = ?queue_head_name,
                            queue_tail = ?runtime.vm().load_field(master, "queue_tail"),
                            subsystem_activity = ?subsystem_activity,
                            "DM master state"
                        );
                    }
                    let ticker_entity = ticker_global
                        .and_then(|id| runtime.vm().load_global(id).ok())
                        .and_then(|value| match value {
                            rustydream_ecs::DmValue::Entity(entity) => Some(entity),
                            _ => None,
                        });
                    if let Some(ticker) = ticker_entity {
                        let master_contains_ticker = master_entity
                            .and_then(|master| runtime.vm().load_field(master, "subsystems").ok())
                            .is_some_and(|value| match value {
                                rustydream_ecs::DmValue::List(list) => list
                                    .contains(&rustydream_ecs::DmValue::Entity(ticker)),
                                _ => false,
                            });
                        tracing::info!(
                            entity = ?ticker,
                            tick = runtime.vm().scheduler_tick(),
                            world_time = runtime.vm().world_time(),
                            current_state = ?runtime.vm().load_field(ticker, "current_state"),
                            force_ending = ?runtime.vm().load_field(ticker, "force_ending"),
                            initialized = ?runtime.vm().load_field(ticker, "initialized"),
                            init_stage = ?runtime.vm().load_field(ticker, "init_stage"),
                            flags = ?runtime.vm().load_field(ticker, "flags"),
                            priority = ?runtime.vm().load_field(ticker, "priority"),
                            can_fire = ?runtime.vm().load_field(ticker, "can_fire"),
                            next_fire = ?runtime.vm().load_field(ticker, "next_fire"),
                            wait = ?runtime.vm().load_field(ticker, "wait"),
                            runlevels = ?runtime.vm().load_field(ticker, "runlevels"),
                            last_fire = ?runtime.vm().load_field(ticker, "last_fire"),
                            state = ?runtime.vm().load_field(ticker, "state"),
                            times_fired = ?runtime.vm().load_field(ticker, "times_fired"),
                            queued_time = ?runtime.vm().load_field(ticker, "queued_time"),
                            queue_next = ?runtime.vm().load_field(ticker, "queue_next"),
                            queue_prev = ?runtime.vm().load_field(ticker, "queue_prev"),
                            master_contains_ticker,
                            "DM ticker state"
                        );
                    }
                    if boot_profile {
                        let mut rows: Vec<_> = execution_profile
                            .iter()
                            .map(|(&id, (name, samples, invocations))| {
                                (id, name.as_str(), *samples, *invocations)
                            })
                            .collect();
                        rows.sort_unstable_by_key(|row| std::cmp::Reverse(row.2));
                        for (id, name, samples, invocations) in rows.into_iter().take(20) {
                            tracing::info!(
                                procedure = id,
                                name,
                                samples,
                                invocations,
                                "cumulative DM execution profile"
                            );
                        }
                        let mut locations: Vec<_> = location_profile
                            .iter()
                            .map(|(&(id, block, instruction), (name, offset, operation, samples))| {
                                (id, block, instruction, name.as_str(), *offset, operation.as_str(), *samples)
                            })
                            .collect();
                        locations.sort_unstable_by_key(|row| std::cmp::Reverse(row.6));
                        for (id, block, instruction, name, offset, operation, samples) in
                            locations.into_iter().take(20)
                        {
                            tracing::info!(
                                procedure = id,
                                name,
                                block,
                                instruction,
                                bytecode_offset = offset,
                                operation,
                                samples,
                                "cumulative MIR location profile"
                            );
                        }
                    }
                    scheduler_diagnostic_at = std::time::Instant::now()
                        + std::time::Duration::from_secs(5);
                }
                if server_task.is_finished() {
                    break;
                }
                let steady_state_complete = exit_after_initialization_ticks.is_some_and(|ticks| {
                    initialization_completed_at
                        .is_some_and(|completed| runtime_ticks >= completed.saturating_add(ticks))
                });
                if exit_after_runtime_ticks.is_some_and(|limit| runtime_ticks >= limit)
                    || steady_state_complete
                {
                    let counts = runtime.vm().lifetime_instruction_counts();
                    let handles = runtime.vm().native_handle_counts();
                    if boot_profile {
                        for (operation, requests) in runtime
                            .vm()
                            .native_host_request_profile()
                            .into_iter()
                            .take(30)
                        {
                            eprintln!(
                                "NATIVE_HOST_PROFILE operation={operation:?} requests={requests}"
                            );
                        }
                    }
                    let init_stage = init_stage_completed_global
                        .and_then(|global| runtime.vm().load_global(global).ok());
                    let master = master_global
                        .and_then(|global| runtime.vm().load_global(global).ok())
                        .and_then(|value| match value {
                            rustydream_ecs::DmValue::Entity(entity) => Some(entity),
                            _ => None,
                        });
                    let master_state = master.map(|entity| {
                        (
                            runtime.vm().load_field(entity, "iteration").ok(),
                            runtime.vm().load_field(entity, "current_runlevel").ok(),
                            runtime.vm().load_field(entity, "processing").ok(),
                        )
                    });
                    println!(
                        "RUNTIME_TICKS_COMPLETE ticks={runtime_ticks} host_slices={runtime_host_slices} scheduler_tick={} world_time={} elapsed_ms={} mir_instructions={} native_safepoints={} entities={} native_list_handles={} native_value_handles={} init_stage={init_stage:?} master_state={master_state:?}",
                        runtime.vm().scheduler_tick(),
                        runtime.vm().world_time(),
                        runtime_started.elapsed().as_millis(),
                        counts.0.saturating_sub(runtime_start_counts.0),
                        counts.1.saturating_sub(runtime_start_counts.1),
                        runtime.vm().entity_count(),
                        handles.0,
                        handles.1,
                    );
                    break;
                }
            }
            signal = tokio::signal::ctrl_c() => {
                signal?;
                break;
            }
        }
    }

    let _ = shutdown_tx.send(true);
    let server_result = tokio::time::timeout(
        std::time::Duration::from_secs(shutdown_timeout_seconds.max(1)),
        &mut server_task,
    )
    .await;
    let server_error = match server_result {
        Ok(Ok(Ok(()))) => None,
        Ok(Ok(Err(error))) => Some(error),
        Ok(Err(error)) => Some(anyhow::anyhow!("runtime listener task failed: {error}")),
        Err(_) => {
            server_task.abort();
            let _ = server_task.await;
            Some(anyhow::anyhow!(
                "runtime listener did not stop within {}s",
                shutdown_timeout_seconds.max(1)
            ))
        }
    };

    // The listener has joined all connection tasks, so this final pump consumes
    // every disconnect notification before lifecycle shutdown catches any
    // authenticated sessions that did not reach the wire-ready boundary.
    report_live_progress(&live_world.pump(runtime, &events_rx));
    let shutdown = live_world.begin_shutdown(runtime);
    report_live_progress(&rustydream_engine::live_server::LiveWorldProgress {
        bridge: shutdown,
        network_errors: Vec::new(),
        background_failures: Vec::new(),
        runtime_errors: Vec::new(),
    });
    let deadline =
        std::time::Instant::now() + std::time::Duration::from_secs(shutdown_timeout_seconds.max(1));
    while !live_world.is_idle() && std::time::Instant::now() < deadline {
        report_live_progress(&live_world.pump(runtime, &events_rx));
        tokio::task::yield_now().await;
    }
    anyhow::ensure!(
        live_world.is_idle(),
        "world-thread client work did not drain before shutdown"
    );
    runtime
        .vm_mut()
        .flush_savefiles()
        .map_err(|error| anyhow::anyhow!("cannot flush savefiles during shutdown: {error}"))?;
    let (active, started, completed) = metrics.snapshot();
    println!(
        "STOPPED bind={local_addr} connections_started={started} connections_completed={completed} active={active}"
    );
    if let Some(error) = server_error {
        return Err(error);
    }
    Ok(())
}

fn runtime_appearance(
    appearance: rustydream_ecs::AtomAppearanceSnapshot,
    kind: rustydream_server::RuntimeAppearanceKind,
) -> rustydream_server::RuntimeAppearance {
    rustydream_server::RuntimeAppearance {
        id: 0,
        kind,
        text: None,
        name: appearance.name,
        description: appearance.description,
        icon: appearance.icon,
        icon_state: appearance.icon_state,
        direction: appearance.direction,
        opacity: appearance.opacity,
        density: appearance.density,
        luminosity: appearance.luminosity,
        layer_bits: appearance.layer_bits,
        plane: appearance.plane,
        invisibility: appearance.invisibility,
        pixel_x: appearance.pixel_x,
        pixel_y: appearance.pixel_y,
        pixel_w: appearance.pixel_w,
        pixel_z: appearance.pixel_z,
        alpha: appearance.alpha,
        color: appearance.color,
        blend_mode: appearance.blend_mode,
        appearance_flags: appearance.appearance_flags,
        client: false,
        screen_loc: None,
        verbs: Vec::new(),
    }
}

fn report_live_progress(progress: &rustydream_engine::live_server::LiveWorldProgress) {
    for work in &progress.bridge.completed {
        tracing::info!(work = ?work, "world-thread client work completed");
    }
    for failure in &progress.bridge.failures {
        tracing::warn!(work = ?failure.work, message = %failure.message, "world-thread client work failed");
    }
    for error in &progress.network_errors {
        tracing::warn!(%error, "network lifecycle event failed");
    }
    for error in &progress.background_failures {
        tracing::warn!(%error, "background DM fiber failed");
    }
    for error in &progress.runtime_errors {
        tracing::warn!(%error, "DM runtime error");
    }
}

struct ConfiguredIdentityMap {
    proofs: std::collections::BTreeMap<[u8; 20], String>,
}

/// Development-only identity mapping selected exclusively for loopback
/// listeners. The persistent client token makes reconnects stable without
/// claiming that RustyDream has authenticated a BYOND account name.
struct LocalLoopbackIdentityProvider;

impl rustydream_engine::live_server::ClientIdentityProvider for LocalLoopbackIdentityProvider {
    fn resolve_ckey(
        &self,
        identity: &rustydream_protocol::initialization::ClientPhaseOneForm5161687,
    ) -> Result<Option<String>, String> {
        use rustydream_protocol::initialization::ClientPhaseOneForm5161687;
        let token = match identity {
            ClientPhaseOneForm5161687::NonGuest(common)
            | ClientPhaseOneForm5161687::GuestExtended { common, .. } => {
                common.persistent_client_token
            }
        };
        let mut ckey = String::from("local");
        for byte in &token[..8] {
            use std::fmt::Write as _;
            write!(&mut ckey, "{byte:02x}").expect("writing to String cannot fail");
        }
        Ok(Some(ckey))
    }
}

impl rustydream_engine::live_server::ClientIdentityProvider for ConfiguredIdentityMap {
    fn resolve_ckey(
        &self,
        identity: &rustydream_protocol::initialization::ClientPhaseOneForm5161687,
    ) -> Result<Option<String>, String> {
        let Some(request) = identity.opaque_verification_request() else {
            return Ok(None);
        };
        let resolved = self
            .proofs
            .get(&request.service_proof.into_packet_bytes())
            .cloned();
        tracing::info!(
            matched = resolved.is_some(),
            "phase-one identity proof resolved"
        );
        Ok(resolved)
    }
}

fn load_identity_map(path: &std::path::Path) -> Result<ConfiguredIdentityMap> {
    let configured: std::collections::BTreeMap<String, String> =
        serde_json::from_slice(&std::fs::read(path)?)?;
    let mut proofs = std::collections::BTreeMap::new();
    for (encoded, ckey) in configured {
        anyhow::ensure!(
            !ckey.trim().is_empty(),
            "identity map contains an empty ckey"
        );
        let bytes = hex::decode(&encoded)
            .map_err(|error| anyhow::anyhow!("invalid identity proof {encoded:?}: {error}"))?;
        let proof: [u8; 20] = bytes.try_into().map_err(|bytes: Vec<u8>| {
            anyhow::anyhow!(
                "identity proof {encoded:?} is {} bytes; expected 20",
                bytes.len()
            )
        })?;
        anyhow::ensure!(
            proofs.insert(proof, ckey).is_none(),
            "identity map contains duplicate proof bytes"
        );
    }
    Ok(ConfiguredIdentityMap { proofs })
}

fn run_ir(input: &std::path::Path, procedure: u32, ticks: u64) -> Result<()> {
    let program: rustydream_ir::Program = serde_json::from_slice(&std::fs::read(input)?)?;
    let mut vm = rustydream_vm::Vm::try_new(program)
        .map_err(|error| anyhow::anyhow!("invalid IR program: {error:?}"))?;
    let fiber = vm
        .spawn(procedure, Vec::new())
        .map_err(|error| anyhow::anyhow!("cannot spawn procedure: {error:?}"))?;
    for _ in 0..ticks {
        vm.step_tick();
        match &vm.fiber(fiber).expect("spawned fiber exists").state {
            rustydream_vm::FiberState::Ready | rustydream_vm::FiberState::Sleeping { .. } => {}
            state => {
                println!("{state:?}");
                return Ok(());
            }
        }
    }
    println!("{:?}", vm.fiber(fiber).expect("spawned fiber exists").state);
    Ok(())
}

async fn query(address: SocketAddr, topic: &str) -> Result<()> {
    let mut stream = TcpStream::connect(address).await?;
    stream.write_all(&encode_topic_request(topic)?).await?;

    let mut header = [0_u8; 4];
    stream.read_exact(&mut header).await?;
    let declared = u16::from_be_bytes([header[2], header[3]]) as usize;
    anyhow::ensure!(declared <= DEFAULT_MAX_FRAME_LEN, "response is too large");
    let mut packet = Vec::with_capacity(4 + declared);
    packet.extend_from_slice(&header);
    packet.resize(4 + declared, 0);
    stream.read_exact(&mut packet[4..]).await?;

    let (frame, _) = decode_frame(&packet, DEFAULT_MAX_FRAME_LEN)?;
    match decode_topic_response(frame)? {
        TopicResponse::Text(text) => println!("{text}"),
        TopicResponse::Number(number) => println!("{number}"),
        TopicResponse::Unknown { type_tag, bytes } => {
            println!("unknown response type {type_tag:#04x}: {bytes:02x?}")
        }
    }
    Ok(())
}

fn next_tick_deadline(
    previous: tokio::time::Instant,
    now: tokio::time::Instant,
    period: std::time::Duration,
    fast_forward: bool,
    was_fast_forwarding: bool,
) -> tokio::time::Instant {
    if fast_forward {
        return now;
    }
    if was_fast_forwarding {
        return now + period;
    }
    let scheduled = previous + period;
    scheduled.max(now)
}

#[derive(Debug)]
struct AdaptiveWorkingSetTrimmer {
    high_watermark: usize,
    growth_trigger: usize,
    min_interval: u64,
    max_interval: u64,
    interval: u64,
    next_sample: u64,
    last_bytes: Option<usize>,
    last_trim_tick: u64,
}

impl AdaptiveWorkingSetTrimmer {
    fn new(high_watermark: usize, configured_interval: u64) -> Self {
        let high_watermark = if configured_interval == 0 {
            0
        } else {
            high_watermark
        };
        let max_interval = configured_interval.max(1);
        let min_interval = max_interval.min(32);
        Self {
            high_watermark,
            growth_trigger: 128 * 1024 * 1024,
            min_interval,
            max_interval,
            interval: min_interval,
            next_sample: min_interval,
            last_bytes: None,
            last_trim_tick: 0,
        }
    }

    fn should_sample(&self, tick: u64) -> bool {
        self.high_watermark > 0 && tick >= self.next_sample
    }

    fn observe(&mut self, tick: u64, bytes: usize) -> bool {
        let growth = self
            .last_bytes
            .map_or(0, |previous| bytes.saturating_sub(previous));
        self.last_bytes = Some(bytes);
        self.next_sample = tick.saturating_add(self.min_interval);
        bytes >= self.high_watermark
            && (growth >= self.growth_trigger
                || tick.saturating_sub(self.last_trim_tick) >= self.interval)
    }

    fn trimmed(&mut self, tick: u64, bytes_after: usize) {
        let bytes_before = self.last_bytes.unwrap_or(bytes_after);
        let reclaimed = bytes_before.saturating_sub(bytes_after);
        self.last_bytes = Some(bytes_after);
        self.last_trim_tick = tick;
        self.interval = if reclaimed >= self.growth_trigger / 2 {
            self.min_interval
        } else {
            self.interval.saturating_mul(2).min(self.max_interval)
        };
        self.next_sample = tick.saturating_add(self.min_interval);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn compiled_world_cache_round_trips_and_rejects_a_different_version_or_source_hash() {
        let path = std::env::temp_dir().join(format!(
            "rustydream-compiled-world-cache-{}.rdcache",
            std::process::id()
        ));
        let _ = std::fs::remove_file(&path);
        let program = rustydream_ir::Program::default();
        let module = rustydream_ir::mir::Module::default();
        let analysis = rustydream_ir::analysis::analyze_module(&module);
        let lowering =
            rustydream_jit::CompiledModule::build_native_lowering_cache(&module).unwrap();
        let hash = [7; 32];
        store_compiled_world_cache(&path, hash, &program, &module, &analysis, &lowering).unwrap();
        let (loaded_program, loaded_module, loaded_analysis, loaded_lowering) =
            load_compiled_world_cache(&path, hash).expect("cache should round trip");
        assert_eq!(loaded_program, program);
        assert_eq!(loaded_module, module);
        assert_eq!(loaded_analysis, analysis);
        rustydream_jit::CompiledModule::compile_optimized_full_only_with_analysis_and_lowering(
            &loaded_module,
            &loaded_analysis,
            &loaded_lowering,
        )
        .unwrap();
        assert!(load_compiled_world_cache(&path, [8; 32]).is_none());

        let mut corrupt = std::fs::read(&path).unwrap();
        let last = corrupt.len() - 1;
        corrupt[last] ^= 0x80;
        std::fs::write(&path, &corrupt).unwrap();
        assert!(load_compiled_world_cache(&path, hash).is_none());
        store_compiled_world_cache(&path, hash, &program, &module, &analysis, &lowering).unwrap();

        let mut stale_version = std::fs::read(&path).unwrap();
        stale_version[COMPILED_WORLD_CACHE_MAGIC.len() - 1] = b'1';
        std::fs::write(&path, stale_version).unwrap();
        assert!(load_compiled_world_cache(&path, hash).is_none());
        std::fs::remove_file(path).unwrap();
    }

    #[test]
    fn compiled_world_cache_identity_changes_for_every_native_compatibility_axis() {
        let base = ([1; 32], 1, "abi", "target", "cpu", "clif", "build");
        let key =
            compiled_world_cache_key_from(base.0, base.1, base.2, base.3, base.4, base.5, base.6);
        let variants = [
            compiled_world_cache_key_from([2; 32], base.1, base.2, base.3, base.4, base.5, base.6),
            compiled_world_cache_key_from(base.0, 2, base.2, base.3, base.4, base.5, base.6),
            compiled_world_cache_key_from(base.0, base.1, "abi2", base.3, base.4, base.5, base.6),
            compiled_world_cache_key_from(
                base.0, base.1, base.2, "target2", base.4, base.5, base.6,
            ),
            compiled_world_cache_key_from(base.0, base.1, base.2, base.3, "cpu2", base.5, base.6),
            compiled_world_cache_key_from(base.0, base.1, base.2, base.3, base.4, "clif2", base.6),
            compiled_world_cache_key_from(base.0, base.1, base.2, base.3, base.4, base.5, "build2"),
        ];
        assert!(variants.into_iter().all(|variant| variant != key));
    }

    #[test]
    fn initialization_fast_forward_has_no_timer_quantization() {
        let now = tokio::time::Instant::now();
        let period = std::time::Duration::from_millis(100);
        assert_eq!(next_tick_deadline(now, now, period, true, false), now);
        assert_eq!(
            next_tick_deadline(now, now, period, false, true),
            now + period
        );
    }

    #[test]
    fn working_set_trimming_reacts_to_growth_and_backs_off_when_ineffective() {
        let mib = 1024 * 1024;
        let mut trimmer = AdaptiveWorkingSetTrimmer::new(1024 * mib, 500);
        assert!(trimmer.observe(32, 1100 * mib));
        trimmer.trimmed(32, 1090 * mib);
        assert!(trimmer.observe(64, 1250 * mib));
        trimmer.trimmed(64, 1240 * mib);
        assert_eq!(trimmer.interval, 128);
        assert!(!trimmer.observe(96, 1245 * mib));
        assert!(!trimmer.observe(128, 1245 * mib));
        assert!(trimmer.observe(192, 1245 * mib));
    }
}
#[cfg(windows)]
fn process_working_set_bytes() -> Option<usize> {
    let mut counters = windows_sys::Win32::System::ProcessStatus::PROCESS_MEMORY_COUNTERS {
        cb: std::mem::size_of::<windows_sys::Win32::System::ProcessStatus::PROCESS_MEMORY_COUNTERS>(
        ) as u32,
        PageFaultCount: 0,
        PeakWorkingSetSize: 0,
        WorkingSetSize: 0,
        QuotaPeakPagedPoolUsage: 0,
        QuotaPagedPoolUsage: 0,
        QuotaPeakNonPagedPoolUsage: 0,
        QuotaNonPagedPoolUsage: 0,
        PagefileUsage: 0,
        PeakPagefileUsage: 0,
    };
    let ok = unsafe {
        windows_sys::Win32::System::ProcessStatus::GetProcessMemoryInfo(
            windows_sys::Win32::System::Threading::GetCurrentProcess(),
            &mut counters,
            std::mem::size_of_val(&counters) as u32,
        )
    };
    (ok != 0).then_some(counters.WorkingSetSize)
}

#[cfg(not(windows))]
fn process_working_set_bytes() -> Option<usize> {
    None
}

#[cfg(windows)]
fn trim_process_working_set() {
    // Passing SIZE_T(-1) for both bounds asks Windows to remove as many cold
    // pages as possible without changing the process's future working-set
    // limits. Cranelift compilation creates substantial short-lived state;
    // retaining those freed pages as resident memory competes with the live
    // ECS world even though the allocator no longer uses them.
    unsafe {
        let process = windows_sys::Win32::System::Threading::GetCurrentProcess();
        let _ = windows_sys::Win32::System::Threading::SetProcessWorkingSetSize(
            process,
            usize::MAX,
            usize::MAX,
        );
    }
}

#[cfg(not(windows))]
fn trim_process_working_set() {}
