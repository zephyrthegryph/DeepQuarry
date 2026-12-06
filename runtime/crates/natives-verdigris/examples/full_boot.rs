use rustydream_ecs::map_loader::{
    DmContents, MapLoadLimits, MapObjectKind, instantiate_program_maps,
};
use rustydream_ecs::{DmValue, EcsVm, FiberState, MetadataRuntime, MirFiber};

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let input = std::env::args_os()
        .nth(1)
        .ok_or("usage: full_boot <OpenDream.json>")?;
    let project_root = std::path::Path::new(&input)
        .parent()
        .ok_or("OpenDream JSON has no project-root parent")?;
    let skip_missing_externals =
        std::env::var_os("RUSTYDREAM_FULL_BOOT_PROBE_SKIP_MISSING_EXTERNALS").is_some();
    let json = std::fs::read(&input)?;
    let program = rustydream_compiler_opendream::translate_slice(&json)?;
    let module = rustydream_compiler_opendream::translate_mir_slice(&json)?;
    let global_init = module.global_init_procedure().map(|procedure| procedure.id);
    // rust_g and the remaining startup natives, then the real verdigris binds.
    let runtime = rustydream_ecs::auxmos::install_auxmos_startup_natives(
        MetadataRuntime::from_program(&program)?,
    )?;
    let runtime = rustydream_natives_verdigris::install(runtime)?
        .with_external_project_root(project_root)?;
    let runtime = if skip_missing_externals {
        runtime.with_missing_external_fallback()
    } else {
        runtime
    };
    let runtime_observer = runtime.clone();
    let mut vm = EcsVm::with_runtime(module, runtime)?;
    // Keep the default run short enough to be useful as a profiling/regression
    // gate. Deliberate completion runs can opt into a larger bound without
    // making an accidental invocation consume an hour.
    let timeout_seconds = std::env::var("RUSTYDREAM_FULL_BOOT_TIMEOUT_SECS")
        .ok()
        .and_then(|value| value.parse().ok())
        .unwrap_or(20);
    let boot_started = std::time::Instant::now();
    let boot_deadline = boot_started + std::time::Duration::from_secs(timeout_seconds);
    vm.set_instruction_budget(100_000_000);
    vm.set_execution_timeout(Some(std::time::Duration::from_secs(timeout_seconds)));
    let progress_interval = std::env::var("RUSTYDREAM_FULL_BOOT_PROGRESS_INTERVAL")
        .ok()
        .and_then(|value| value.parse().ok())
        .unwrap_or(5_000_000);
    vm.set_progress_interval(Some(progress_interval));
    let profile = std::env::var_os("RUSTYDREAM_FULL_BOOT_PROFILE").is_some();
    vm.set_profile_interval(profile.then_some(4_096));
    let world_type = program
        .types
        .iter()
        .find(|ty| ty.path == "/world")
        .and_then(|ty| ty.id)
        .ok_or("missing /world")?;
    let world_entity = vm.allocate(world_type)?;
    if let Some(initializer) = program
        .types
        .iter()
        .find(|ty| ty.id == Some(world_type))
        .and_then(|ty| ty.init_procedure)
    {
        vm.invoke_with_source(initializer, world_entity, Vec::new())?;
    }
    if let Some(global) = global_init {
        let result = vm.invoke(global, Vec::new());
        if profile {
            for (id, name, samples, invocations) in vm.execution_profile().into_iter().take(20) {
                eprintln!(
                    "ECS_EXEC_PROFILE procedure={id} name={name:?} samples={samples} invocations={invocations}"
                );
            }
        }
        result?;
    }
    eprintln!(
        "FULL_BOOT_WORLD_DEFAULTS mob={:?} turf={:?} area={:?}",
        vm.load_field(world_entity, "mob")?,
        vm.load_field(world_entity, "turf")?,
        vm.load_field(world_entity, "area")?,
    );
    if profile {
        let trim_probe = vm.invoke(434, vec![DmValue::String("  1  ".into())]);
        eprintln!("FULL_BOOT_TRIM_PROBE result={trim_probe:?}");
        let admin_probe = vm.invoke(1037, Vec::new());
        eprintln!("FULL_BOOT_ADMIN_CALL_PROBE result={admin_probe:?}");
        dump_config_probe(&vm, &program);
        for global in program
            .globals
            .iter()
            .filter(|global| global.name == "SStimer")
        {
            if let Some(id) = global.id {
                let value = vm.load_global(id)?;
                let bucket_list = match &value {
                    rustydream_ecs::DmValue::Entity(entity) => {
                        vm.load_field(*entity, "bucket_list")?
                    }
                    _ => rustydream_ecs::DmValue::Null,
                };
                let bucket_len = match &bucket_list {
                    DmValue::List(list) | DmValue::AssociativeList(list) => list.len(),
                    _ => 0,
                };
                eprintln!("FULL_BOOT_SSTIMER global={id} value={value:?} bucket_len={bucket_len}");
            }
        }
    }
    eprintln!(
        "FULL_BOOT_GLOBALS_READY elapsed_ms={}",
        boot_started.elapsed().as_millis()
    );
    let started = std::time::Instant::now();
    let report = instantiate_program_maps(
        &mut vm,
        &program,
        MapLoadLimits {
            max_cells: 16_777_216,
            max_entities: 16_777_216,
        },
    )?;
    let constructors: Vec<_> = report
        .maps
        .into_iter()
        .flat_map(|map| map.constructors)
        .collect();
    eprintln!(
        "FULL_BOOT_MAP_READY entities={} constructors={} elapsed_ms={}",
        vm.world().entities().len(),
        constructors.len(),
        started.elapsed().as_millis()
    );
    let area_content_lengths: Vec<_> = vm
        .world_mut()
        .query::<(&MapObjectKind, &DmContents)>()
        .iter(vm.world())
        .filter_map(|(kind, contents)| (*kind == MapObjectKind::Area).then_some(contents.0.len()))
        .collect();
    eprintln!(
        "FULL_BOOT_AREA_CONTENTS areas={} empty={} turfs={} min={} max={}",
        area_content_lengths.len(),
        area_content_lengths
            .iter()
            .filter(|length| **length == 0)
            .count(),
        area_content_lengths.iter().sum::<usize>(),
        area_content_lengths.iter().copied().min().unwrap_or(0),
        area_content_lengths.iter().copied().max().unwrap_or(0),
    );
    for (index, constructor) in constructors.iter().enumerate() {
        if std::time::Instant::now() >= boot_deadline {
            return Err(format!(
                "full boot deadline exceeded after {index} constructors ({} ms)",
                boot_started.elapsed().as_millis()
            )
            .into());
        }
        for procedure in [constructor.initializer, constructor.new_procedure]
            .into_iter()
            .flatten()
        {
            if let Err(error) = vm.invoke_with_source(procedure, constructor.entity, Vec::new()) {
                let metadata = program
                    .procedures
                    .iter()
                    .find(|candidate| candidate.id == procedure);
                eprintln!(
                    "FULL_BOOT_CONSTRUCTOR_FAILURE index={index} entity={:?} type={} procedure={} metadata={metadata:?} error={error}",
                    constructor.entity, constructor.type_id, procedure
                );
                return Err(error.into());
            }
        }
        if index > 0 && index % 10_000 == 0 {
            eprintln!(
                "FULL_BOOT_CONSTRUCTORS completed={} elapsed_ms={}",
                index,
                started.elapsed().as_millis()
            );
        }
    }
    println!(
        "FULL_BOOT_CONSTRUCTORS_READY count={} entities={} missing_external_fallback={} elapsed_ms={}",
        constructors.len(),
        vm.world().entities().len(),
        skip_missing_externals,
        started.elapsed().as_millis()
    );
    if let Some(world_new) = resolve_proc(&program, world_type, "New") {
        if let Err(error) = vm.invoke_with_source(world_new, world_entity, Vec::new()) {
            for event in runtime_observer
                .output_events()
                .into_iter()
                .rev()
                .take(8)
                .rev()
            {
                let rendered = format!("{:?}", event.value);
                let rendered: String = rendered.chars().take(1_000).collect();
                eprintln!(
                    "FULL_BOOT_RECENT_OUTPUT target={:?} value={rendered}",
                    event.target
                );
            }
            if profile {
                dump_config_probe(&vm, &program);
                for (id, name, samples, invocations) in
                    vm.execution_profile()
                        .into_iter()
                        .filter(|(_, name, _, _)| {
                            matches!(
                                name.as_str(),
                                "Set"
                                    | "Get"
                                    | "ValidateAndSet"
                                    | "trim"
                                    | "trim_left"
                                    | "trim_right"
                                    | "text2ascii"
                            )
                        })
                {
                    eprintln!(
                        "FULL_BOOT_CONFIG_PROFILE procedure={id} name={name:?} samples={samples} invocations={invocations}"
                    );
                }
            }
            return Err(error.into());
        }
    }
    println!(
        "FULL_BOOT_WORLD_NEW_READY entities={} elapsed_ms={}",
        vm.world().entities().len(),
        boot_started.elapsed().as_millis()
    );
    if let Some(auxmos) = vm
        .world()
        .get_resource::<rustydream_ecs::auxmos::AuxmosState>()
    {
        println!(
            "FULL_BOOT_AUXMOS_READY initialized={} gases={} mixtures={} dimensions={:?}",
            auxmos.initialized,
            auxmos.gases.len(),
            auxmos.mixtures.len(),
            auxmos.world_dimensions
        );
    }
    let startup_ticks = std::env::var("RUSTYDREAM_FULL_BOOT_STARTUP_TICKS")
        .ok()
        .and_then(|value| value.parse::<usize>().ok())
        .unwrap_or(20);
    let mut startup_profile = std::collections::BTreeMap::<u32, (String, u64, u64)>::new();
    for tick in 0..startup_ticks {
        if std::time::Instant::now() >= boot_deadline {
            return Err(format!("full boot deadline exceeded before startup tick {tick}").into());
        }
        let tick_started = std::time::Instant::now();
        vm.run_ready();
        let tick_elapsed = tick_started.elapsed();
        if tick_elapsed >= std::time::Duration::from_millis(50)
            || std::env::var_os("RUSTYDREAM_FULL_BOOT_TRACE_TICKS").is_some()
        {
            eprintln!(
                "FULL_BOOT_TICK tick={tick} elapsed_ms={}",
                tick_elapsed.as_millis()
            );
        }
        if profile {
            for (id, name, samples, invocations) in vm.execution_profile() {
                let row = startup_profile.entry(id).or_insert((name, 0, 0));
                row.1 += samples;
                row.2 += invocations;
            }
        }
        if let Some(error) = vm.world().iter_entities().find_map(|entity| {
            entity
                .get::<MirFiber>()
                .and_then(|fiber| match &fiber.state {
                    FiberState::Failed(error) => Some(error.clone()),
                    _ => None,
                })
        }) {
            return Err(format!("startup fiber failed on tick {tick}: {error}").into());
        }
    }
    if std::env::var_os("RUSTYDREAM_FULL_BOOT_DUMP_OUTPUT").is_some() {
        for event in runtime_observer
            .output_events()
            .into_iter()
            .rev()
            .take(80)
            .rev()
        {
            let rendered = format!("{:?}", event.value);
            let rendered: String = rendered.chars().take(1_000).collect();
            eprintln!(
                "FULL_BOOT_RECENT_OUTPUT target={:?} value={rendered}",
                event.target
            );
        }
    }
    let (ready, complete, failed) = fiber_counts(&vm);
    if profile {
        let mut rows: Vec<_> = startup_profile
            .into_iter()
            .map(|(id, (name, samples, invocations))| (id, name, samples, invocations))
            .collect();
        rows.sort_unstable_by_key(|(_, _, samples, _)| std::cmp::Reverse(*samples));
        for (id, name, samples, invocations) in rows.into_iter().take(30) {
            eprintln!(
                "FULL_BOOT_STARTUP_PROFILE procedure={id} name={name:?} samples={samples} invocations={invocations}"
            );
        }
    }
    if std::env::var_os("RUSTYDREAM_FULL_BOOT_DUMP_FIBERS").is_some() {
        for entity in vm.world().iter_entities() {
            let Some(fiber) = entity.get::<MirFiber>() else {
                continue;
            };
            let name = program
                .procedures
                .iter()
                .find(|procedure| procedure.id == fiber.procedure)
                .map(|procedure| procedure.name.as_str())
                .unwrap_or("<unknown>");
            eprintln!(
                "FULL_BOOT_FIBER entity={:?} procedure={} name={name:?} state={:?}",
                entity.id(),
                fiber.procedure,
                fiber.state
            );
        }
    }
    println!(
        "FULL_BOOT_STARTUP_TICKS_READY ticks={} fibers_ready={} fibers_complete={} fibers_failed={} elapsed_ms={}",
        startup_ticks,
        ready,
        complete,
        failed,
        boot_started.elapsed().as_millis()
    );
    Ok(())
}

fn dump_config_probe(vm: &EcsVm, program: &rustydream_ir::Program) {
    let Some(config_global) = program
        .globals
        .iter()
        .find(|global| global.name == "config")
        .and_then(|global| global.id)
    else {
        return;
    };
    let Ok(config) = vm.load_global(config_global) else {
        return;
    };
    let DmValue::Entity(config_entity) = config else {
        eprintln!("FULL_BOOT_CONFIG_PROBE config={config:?}");
        return;
    };
    let Ok(entries) = vm.load_field(config_entity, "entries_by_type") else {
        return;
    };
    let count = match &entries {
        DmValue::List(list) | DmValue::AssociativeList(list) => list.len(),
        _ => 0,
    };
    eprintln!("FULL_BOOT_CONFIG_PROBE entries={count}");
    for path in [
        "/datum/config_entry/keyed_list/probabilities",
        "/datum/config_entry/flag/log_as_human_readable",
        "/datum/config_entry/flag/ban_legacy_system",
    ] {
        let type_id = program
            .types
            .iter()
            .find(|ty| ty.path == path)
            .and_then(|ty| ty.id);
        let entry =
            type_id.and_then(|type_id| vm.load_index(&entries, &DmValue::Type(type_id)).ok());
        let (name, value) = match entry {
            Some(DmValue::Entity(entity)) => (
                vm.load_field(entity, "name").ok(),
                vm.load_field(entity, "config_entry_value").ok(),
            ),
            _ => (None, None),
        };
        eprintln!(
            "FULL_BOOT_CONFIG_ENTRY path={path} type={type_id:?} name={name:?} value={value:?}"
        );
    }
}

fn fiber_counts(vm: &EcsVm) -> (usize, usize, usize) {
    vm.world()
        .iter_entities()
        .fold((0, 0, 0), |(ready, complete, failed), entity| match entity
            .get::<MirFiber>()
            .map(|fiber| &fiber.state)
        {
            Some(FiberState::Ready | FiberState::WaitingForInput(_)) => {
                (ready + 1, complete, failed)
            }
            Some(FiberState::Complete(_)) => (ready, complete + 1, failed),
            Some(FiberState::Failed(_)) => (ready, complete, failed + 1),
            None => (ready, complete, failed),
        })
}

fn resolve_proc(program: &rustydream_ir::Program, mut type_id: u32, name: &str) -> Option<u32> {
    loop {
        let ty = program.types.iter().find(|ty| ty.id == Some(type_id))?;
        if let Some(procedure) = ty
            .procedures
            .get(name)
            .and_then(|procedures| procedures.last())
        {
            return Some(*procedure);
        }
        type_id = ty.parent_id?;
    }
}
