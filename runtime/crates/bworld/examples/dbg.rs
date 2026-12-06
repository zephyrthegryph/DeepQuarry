use rustydream_image::*;
fn main() {
    let img = from_dmb::from_dmb(std::path::Path::new(&std::env::args().nth(1).unwrap())).unwrap();
    let mut shown = 0;
    let mut shapes: std::collections::BTreeMap<String, u32> = Default::default();
    for inst in img.instances.iter() {
        let Some(p) = inst.init else { continue };
        let code = &img.procs[p.index()].code;
        for i in code { if i.opcode == 0x34 { if let Some(Operand::Var(v)) = i.operands.first() { let k = format!("{:?}", match v { VarRef::SetCache(a,b) => format!("SetCache({}, {})", match **a { VarRef::Src=>"Src".into(), ref o=>format!("{:?}",o)}, match **b { VarRef::Field(_)=>"Field".to_string(), ref o=>format!("{:?}",o)}), o => format!("{:?}", o) }); *shapes.entry(k).or_default() += 1; } } }
        if code.iter().any(|i| matches!(i.opcode, 0x33|0xc8)) && shown < 3 { shown += 1; for i in code { println!("  {:#x} {:?}", i.opcode, i.operands); } println!("--"); }
    }
    println!("{shapes:#?}");
}
