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
    // `clientscript`: the world's client.script text and script files (what DreamDaemon's `0x008d` and `0x00af` carry).
    if a[2] == "clientscript" {
        println!("script {:?}", w.image.world.client_script.map(|s| w.image.text(s)));
        for r in &w.image.world.client_script_files {
            let def = &w.image.resources[r.index()];
            println!("file id={:#010x} kind={} path={:?}", def.id, def.kind, def.path.map(|p| w.image.text(p)));
        }
        if let Some(r) = w.image.world.skin {
            let def = &w.image.resources[r.index()];
            println!("skin id={:#010x} kind={} path={:?}", def.id, def.kind, def.path.map(|p| w.image.text(p)));
        }
        println!("hub {:?}", w.image.world.hub.map(|s| w.image.text(s)));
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
    // `vars:<path>`: a type's own compiled defaults in image order (initial values, builtin overrides) and its initializer.
    if let Some(q) = a[2].strip_prefix("vars:") {
        for t in &w.image.types {
            if w.image.text(t.path) != q {
                continue;
            }
            for (n, v) in &t.var_defaults {
                println!("default {} = {:?}", w.image.text(*n), v);
            }
            for (n, v) in &t.builtin_overrides {
                println!("override {} = {:?}", w.image.text(*n), v);
            }
            println!("initializer {:?}", t.initializer.map(|p| w.proc_label(p)));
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
