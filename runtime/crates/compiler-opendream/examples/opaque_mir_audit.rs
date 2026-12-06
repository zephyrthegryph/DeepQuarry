use std::{collections::BTreeMap, env, fs};

use rustydream_compiler_opendream::opcodes::OpenDreamOpcode;
use rustydream_ir::mir::{Operation, Terminator};

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let input = env::args()
        .nth(1)
        .ok_or("usage: opaque_mir_audit <OpenDream.json>")?;
    let inspect = env::args().skip(2).collect::<Vec<_>>();
    let json = fs::read(input)?;
    let module = rustydream_compiler_opendream::translate_mir_slice(&json)?;
    if !inspect.is_empty() {
        let program = rustydream_compiler_opendream::translate_slice(&json)?;
        let mut resolved = Vec::new();
        for selector in inspect {
            if let Ok(id) = selector.parse::<u32>() {
                resolved.push(id);
                continue;
            }
            let (path, name) = selector
                .rsplit_once(':')
                .ok_or("procedure selector must be an id or /type/path:Proc")?;
            let ty = program
                .types
                .iter()
                .find(|ty| ty.path == path)
                .ok_or("unknown type path")?;
            resolved.extend(
                ty.procedures
                    .get(name)
                    .ok_or("unknown procedure name")?
                    .iter()
                    .copied(),
            );
        }
        for id in resolved {
            let procedure = module
                .procedures
                .iter()
                .find(|procedure| procedure.id == id)
                .ok_or("unknown procedure")?;
            println!("===== procedure {id} =====");
            if let Some(metadata) = program
                .procedures
                .iter()
                .find(|procedure| procedure.id == id)
            {
                let owner_type = metadata
                    .owning_type_id
                    .and_then(|owner| program.types.iter().find(|ty| ty.id == Some(owner)));
                println!(
                    "metadata owner={:?} init={:?} source={:?}",
                    owner_type.map(|ty| ty.path.as_str()),
                    owner_type.and_then(|ty| ty.init_procedure),
                    metadata.source
                );
            }
            let mut referenced_strings = std::collections::BTreeSet::new();
            let mut referenced_types = std::collections::BTreeSet::new();
            for block in &procedure.blocks {
                for instruction in &block.instructions {
                    if let Operation::OpenDream { operands, .. } = &instruction.operation {
                        for operand in operands {
                            match operand {
                                rustydream_ir::mir::OpenDreamOperand::Type(id) => {
                                    referenced_types.insert(*id);
                                }
                                rustydream_ir::mir::OpenDreamOperand::String(id) => {
                                    referenced_strings.insert(*id);
                                }
                                rustydream_ir::mir::OpenDreamOperand::Reference {
                                    kind: 12 | 13,
                                    payload: Some(id),
                                } => {
                                    referenced_strings.insert(*id);
                                }
                                _ => {}
                            }
                        }
                    }
                }
            }
            for type_id in referenced_types {
                println!(
                    "type[{type_id}]={:?}",
                    program
                        .types
                        .iter()
                        .find(|ty| ty.id == Some(type_id))
                        .map(|ty| ty.path.as_str())
                );
            }
            for string in referenced_strings {
                println!(
                    "string[{string}]={:?}",
                    module.strings.get(string as usize).map(String::as_str)
                );
            }
            print!("{}", procedure.pretty());
        }
        return Ok(());
    }
    let mut operations = BTreeMap::<u8, u64>::new();
    let mut branches = BTreeMap::<u8, u64>::new();
    for procedure in &module.procedures {
        for block in &procedure.blocks {
            for instruction in &block.instructions {
                if let Operation::OpenDream { opcode, .. } = instruction.operation {
                    *operations.entry(opcode).or_default() += 1;
                }
            }
            if let Terminator::OpenDreamBranch { opcode, .. } = block.terminator {
                *branches.entry(opcode).or_default() += 1;
            }
        }
    }
    print_ranked("opaque operations", operations);
    print_ranked("semantic CFG boundaries", branches);
    Ok(())
}

fn print_ranked(label: &str, counts: BTreeMap<u8, u64>) {
    println!("{label}:");
    let mut counts: Vec<_> = counts.into_iter().collect();
    counts.sort_by_key(|(_, count)| std::cmp::Reverse(*count));
    for (opcode, count) in counts {
        let name = OpenDreamOpcode::from_byte(opcode)
            .map(|opcode| format!("{opcode:?}"))
            .unwrap_or_else(|| format!("unknown_{opcode:#04x}"));
        println!("{count:>10}  {name}");
    }
}
