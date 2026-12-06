use rustydream_ecs::{EcsVm, MetadataRuntime};

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let input = std::env::args_os()
        .nth(1)
        .ok_or("usage: global_init <OpenDream.json>")?;
    let started = std::time::Instant::now();
    let json = std::fs::read(input)?;
    let program = rustydream_compiler_opendream::translate_slice(&json)?;
    let module = rustydream_compiler_opendream::translate_mir_slice(&json)?;
    eprintln!(
        "GLOBAL_INIT_PROGRESS imported_ms={}",
        started.elapsed().as_millis()
    );
    let procedure = module
        .global_init_procedure()
        .ok_or("OpenDream document has no global initializer")?
        .id;
    let runtime = MetadataRuntime::from_program(&program)?;
    let mut vm = EcsVm::with_runtime(module, runtime)?;
    let world_type = program
        .types
        .iter()
        .find(|ty| ty.path == "/world")
        .and_then(|ty| ty.id)
        .ok_or("OpenDream document has no /world type")?;
    vm.allocate(world_type)?;
    let result = vm.invoke(procedure, Vec::new())?;
    println!(
        "GLOBAL_INIT_READY procedure={procedure} entities={} elapsed_ms={} result={result:?}",
        vm.world().entities().len(),
        started.elapsed().as_millis()
    );
    Ok(())
}
