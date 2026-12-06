use std::{env, fs};

use rustydream_ir::mir::Operation;

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let input = env::args()
        .nth(1)
        .ok_or("usage: find_mir_opcode <OpenDream.json> <hex-opcode>")?;
    let opcode = u8::from_str_radix(
        env::args()
            .nth(2)
            .ok_or("missing opcode")?
            .trim_start_matches("0x"),
        16,
    )?;
    let module = rustydream_compiler_opendream::translate_mir_slice(&fs::read(input)?)?;
    for procedure in &module.procedures {
        for block in &procedure.blocks {
            for instruction in &block.instructions {
                if matches!(instruction.operation, Operation::OpenDream { opcode: found, .. } if found == opcode)
                {
                    println!(
                        "proc={} name={} block={:?} result={:?} operation={:?}",
                        procedure.id,
                        procedure.name,
                        block.id,
                        instruction.result,
                        instruction.operation
                    );
                    for prior in &block.instructions {
                        println!("  {:?} = {:?}", prior.result, prior.operation);
                        if std::ptr::eq(prior, instruction) {
                            break;
                        }
                    }
                    return Ok(());
                }
            }
        }
    }
    Ok(())
}
