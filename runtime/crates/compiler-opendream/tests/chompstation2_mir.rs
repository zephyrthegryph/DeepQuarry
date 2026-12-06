use std::env;
use std::fs;
use std::path::PathBuf;
use std::process::Command;

use rustydream_compiler_opendream::{translate_mir_slice, translate_slice};
use rustydream_ir::mir;

struct Cleanup {
    paths: Vec<PathBuf>,
}

impl Drop for Cleanup {
    fn drop(&mut self) {
        for path in &self.paths {
            let _ = fs::remove_file(path);
        }
    }
}

fn configured_path(variable: &str, fallback: &str) -> PathBuf {
    env::var_os(variable)
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from(fallback))
}

/// Compile the complete CHOMPStation2 project with OpenDream, then decode,
/// reconstruct, and verify every generated MIR procedure. This intentionally
/// stops before execution because CHOMP's native libraries are outside the MIR
/// compiler contract.
#[test]
#[ignore = "requires CHOMPStation2 and an OpenDream DMCompiler binary"]
fn chompstation2_compiles_to_verified_mir() {
    let project = configured_path("RUSTYDREAM_CHOMPSTATION2", r"E:\projects\CHOMPStation2");
    let compiler = configured_path(
        "RUSTYDREAM_DMCOMPILER",
        r"E:\projects\RustyDream\target\opendream-compiler-win-x64\DMCompiler_win-x64\DMCompiler.exe",
    );
    let entrypoint = project.join("deepquarry.dme");
    assert!(entrypoint.is_file(), "missing {}", entrypoint.display());
    assert!(compiler.is_file(), "missing {}", compiler.display());

    let stem = format!(".rustydream-mir-integration-{}", std::process::id());
    let wrapper = project.join(format!("{stem}.dme"));
    let output = project.join(format!("{stem}.json"));
    assert!(!wrapper.exists(), "temporary DME already exists");
    assert!(!output.exists(), "temporary compiler output already exists");
    let mut cleanup_paths = vec![wrapper.clone()];
    if env::var_os("RUSTYDREAM_KEEP_CHOMP_JSON").is_none() {
        cleanup_paths.push(output.clone());
    }
    let _cleanup = Cleanup {
        paths: cleanup_paths,
    };
    let source = fs::read_to_string(&entrypoint).unwrap();
    let compatible_source = source
        .lines()
        .map(|line| {
            if line == "#include \"code\\__odlint.dm\"" {
                return format!("{line}\n#pragma AmbiguousInOrder warning");
            }
            let Some(value) = line.strip_prefix("#define FILE_DIR ") else {
                return line.to_owned();
            };
            if value == "." || value.starts_with('"') {
                line.to_owned()
            } else {
                format!("#define FILE_DIR \"{value}\"")
            }
        })
        .collect::<Vec<_>>()
        .join("\n");
    // CHOMP intentionally relies on BYOND's ambiguous `in` precedence in a
    // handful of expressions. OpenDream defaults OD3204 to an error; retain
    // the compiled behavior while downgrading that diagnostic for this import
    // test rather than editing the external project.
    fs::write(&wrapper, format!("{compatible_source}\n")).unwrap();

    let result = Command::new(&compiler)
        .current_dir(&project)
        .arg(wrapper.file_name().unwrap())
        .arg("--suppress-unimplemented")
        .arg("--suppress-unsupported")
        .arg("--define=CIBUILDING")
        .output()
        .unwrap_or_else(|error| panic!("failed to start {}: {error}", compiler.display()));
    assert!(
        result.status.success(),
        "OpenDream failed with {:?}:\n{}\n{}",
        result.status.code(),
        String::from_utf8_lossy(&result.stdout),
        String::from_utf8_lossy(&result.stderr),
    );
    assert!(
        output.is_file(),
        "compiler did not create {}",
        output.display()
    );

    let json = fs::read(&output).unwrap();
    let program = translate_slice(&json).expect("CHOMPStation2 JSON should import");
    let generated = rustydream_ecs::generate_sharded_type_layers(&program);
    assert_eq!(generated.report.type_paths, program.types.len());
    assert!(generated.report.introduced_fields > 0);
    assert!(generated.report.physical_components < generated.report.type_paths);
    assert!(generated.files["mod.rs"].contains("pub fn spawn_type"));
    let generated_report = generated.report.clone();
    drop(generated);
    drop(program);
    let module = translate_mir_slice(&json).unwrap_or_else(|error| {
        panic!(
            "CHOMPStation2 OpenDream JSON did not lower to MIR: {error}\noutput: {}",
            output.display()
        )
    });
    mir::verify_module(&module).unwrap();

    let block_count: usize = module.procedures.iter().map(|proc| proc.blocks.len()).sum();
    let instruction_count: usize = module
        .procedures
        .iter()
        .flat_map(|proc| &proc.blocks)
        .map(|block| block.instructions.len())
        .sum();
    assert!(!module.procedures.is_empty());
    assert!(block_count >= module.procedures.len());
    eprintln!(
        "CHOMPStation2 ECS generated: {} physical components, {} fields, {} source bytes; MIR verified: {} procedures, {block_count} blocks, {instruction_count} instructions",
        generated_report.physical_components,
        generated_report.introduced_fields,
        generated_report.generated_bytes,
        module.procedures.len(),
    );
}
