//! Dev tool: disassemble every proc of a .dmb whose path contains a filter.
use byond_dmb::bytecode::{decode, Operand};
use byond_dmb::dmb::Dmb;
use byond_dmb::operands::Variable;

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let data = std::fs::read(&args[1]).unwrap();
    let filter = args.get(2).cloned().unwrap_or_default();
    let dmb = Dmb::from_bytes(&data).unwrap();
    let s = |id: u32| -> String {
        dmb.string(id).map(|b| String::from_utf8_lossy(b).into_owned()).unwrap_or(format!("<s{id}>"))
    };
    for (i, p) in dmb.procs.iter().enumerate() {
        let name = format!("{} {}", s(p.strings[0]), s(p.strings[1]));
        if !name.contains(&filter) { continue; }
        let Some(code) = dmb.proc_code_words(i) else { continue };
        if args.get(3).is_none() { println!("== proc {i} {name} locals/args {:?}", p.code_locals_args); }
        let Ok(insns) = decode(code) else { println!("decode error"); continue };
        if let Some(want) = args.get(3) {
            let lines: Vec<String> = insns.iter().map(|ins| {
                let ops = ins.typed_operands().map(|v| v.iter().map(|o| match o {
                    Operand::Word(w) => format!("{w}"),
                    Operand::Value(v) => format!("V(tag={:#x},d={})", v.tag(), v.data_word),
                    Operand::Variable(v) => fmt_var(&v, &s),
                    o => format!("{o:?}"),
                }).collect::<Vec<_>>().join(" ")).unwrap_or_default();
                format!("{:5} {:<14} {}", ins.offset, ins.name, ops)
            }).collect();
            for (k, ins) in insns.iter().enumerate() {
                if ins.name == want.as_str() {
                    let lo = k.saturating_sub(6);
                    let hi = (k + 4).min(lines.len());
                    println!("-- {name}");
                    for l in &lines[lo..hi] { println!("{l}"); }
                }
            }
            continue;
        }
        for ins in insns {
            let ops = ins.typed_operands().map(|v| v.iter().map(|o| match o {
                Operand::Word(w) => format!("{w}"),
                Operand::Value(v) => format!("V(tag={:#x},d={},x={:?})", v.tag(), v.data_word, v.extra_word.map(f32::from_bits_u32)),
                Operand::Variable(v) => fmt_var(&v, &s),
                o => format!("{o:?}"),
            }).collect::<Vec<_>>().join(" ")).unwrap_or_else(|e| format!("{e:?}"));
            println!("{:5} {:<14} {}", ins.offset, ins.name, ops);
        }
    }
}
trait F { fn from_bits_u32(b: u32) -> f32; }
impl F for f32 { fn from_bits_u32(b: u32) -> f32 { f32::from_bits(b) } }
fn fmt_var(v: &Variable, s: &dyn Fn(u32) -> String) -> String {
    match v {
        Variable::Field(id) => format!("field({})", s(*id)),
        other => format!("{other:?}"),
    }
}
