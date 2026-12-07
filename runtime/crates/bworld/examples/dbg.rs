use rustydream_bworld::{boot, world::World};
use std::sync::Arc;
fn main() {
    let a: Vec<String> = std::env::args().collect();
    let img = boot::load_image(std::path::Path::new(&a[1])).unwrap();
    let w = World::from_image(Arc::new(img));
    if a[2] == "flagcount" {
        let mut m = std::collections::BTreeMap::new();
        for p in &w.image.procs {
            *m.entry((p.flags_compact, p.is_verb, p.path.is_some())).or_insert(0u32) += 1;
        }
        println!("{m:?}");
        return;
    }
    if let Some(q) = a[2].strip_prefix("worldprocs:") {
        for (i, p) in w.image.world.global_procs.iter().enumerate() {
            let l = w.proc_label(*p);
            if l.contains(q) {
                println!("{i} {} {l}", p.0);
            }
        }
        return;
    }
    if let Some(q) = a[2].strip_prefix("type:") {
        for t in &w.image.types {
            let path = w.image.text(t.path);
            if path.contains(q) {
                println!("type {path}");
            }
        }
        return;
    }
    for (i, p) in w.image.procs.iter().enumerate() {
        let l = w.proc_label(rustydream_image::ProcId(i as u32));
        if l.contains(&a[2]) {
            println!("== {l} flags {:?} {:#x}", p.flags_extended, p.flags_compact);
            for (pc, ins) in p.code.iter().enumerate() {
                println!("{pc} {:#x} {:?}", ins.opcode, ins.operands);
            }
        }
    }
}
