use std::{env, fs};

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let input = env::args()
        .nth(1)
        .ok_or("usage: dump_mir_proc <OpenDream.json> <procedure-id>")?;
    let selector = env::args().nth(2).ok_or("missing procedure id")?;
    let block_selector = env::args()
        .nth(3)
        .map(|value| value.parse::<u32>())
        .transpose()?;
    let json = fs::read(input)?;
    let procedure_id = if let Some(index) = selector.strip_prefix("global:") {
        let program = rustydream_compiler_opendream::translate_slice(&json)?;
        *program
            .global_procedures
            .get(index.parse::<usize>()?)
            .ok_or("global procedure index was not found")?
    } else {
        selector.parse::<u32>()?
    };
    let module = rustydream_compiler_opendream::translate_mir_slice(&json)?;
    let procedure = module
        .procedures
        .iter()
        .find(|procedure| procedure.id == procedure_id)
        .ok_or("procedure was not found")?;
    println!("procedure {} {:?}", procedure.id, procedure.name);
    for block in &procedure.blocks {
        if block_selector.is_some_and(|selected| block.id.0 != selected) {
            continue;
        }
        println!(
            "  block {:?} @{} params={:?}",
            block.id, block.bytecode_offset, block.parameters
        );
        for instruction in &block.instructions {
            println!("    {:?} = {:?}", instruction.result, instruction.operation);
        }
        println!("    -> {:?}", block.terminator);
    }
    Ok(())
}
