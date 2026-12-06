//! `boot-image`: load a `.dmb` (or a saved image), build the world, report each stage.

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::Instant;

use rustydream_bvm::ops::{Class, ROWS};
use rustydream_image::{Const, Operand, ProgramImage, StrId, TypeId, VarRef, from_dmb};

use crate::world::World;

#[derive(Clone, Debug, Default)]
pub struct BootOptions {
    pub input: PathBuf,
    pub bind: Option<String>,
    pub exit_after_ready: bool,
    pub stage_timeout_seconds: Option<u64>,
    /// `world.params` as given (`a=b&c=d`).
    pub world_params: Option<String>,
}

/// Parse `a=b&c=d` into pairs (percent-decoding is the interpreter lane's `params2list`).
pub fn parse_world_params(text: &str) -> Vec<(String, String)> {
    text.split('&')
        .filter(|p| !p.is_empty())
        .map(|p| match p.split_once('=') {
            Some((k, v)) => (k.to_string(), v.to_string()),
            None => (p.to_string(), String::new()),
        })
        .collect()
}

fn stage(name: &str, started: Instant, detail: &str) {
    eprintln!("[boot-image] {name} done in {:.2}s: {detail}", started.elapsed().as_secs_f64());
}

pub fn load_image(path: &std::path::Path) -> Result<ProgramImage, String> {
    let is_image = path.extension().is_some_and(|e| e == "img");
    if is_image {
        let file = std::fs::File::open(path).map_err(|e| e.to_string())?;
        ProgramImage::load(std::io::BufReader::new(file)).map_err(|e| e.to_string())
    } else {
        from_dmb::from_dmb(path).map_err(|e| e.to_string())
    }
}

/// xorshift for a reproducible sample.
struct Rng(u64);
impl Rng {
    fn next(&mut self) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0
    }
}

/// The default `name` gives `ty`, found by walking the chain without the table.
fn chain_default(image: &ProgramImage, ty: TypeId, name: StrId) -> Option<Const> {
    let mut cur = Some(ty);
    while let Some(t) = cur {
        let d = &image.types[t.index()];
        if let Some((_, c)) = d.var_defaults.iter().rev().find(|e| e.0 == name) {
            return Some(*c);
        }
        if let Some((_, c)) = d.builtin_overrides.iter().rev().find(|e| e.0 == name) {
            return Some(*c);
        }
        if let Some(v) = d.var_decls.iter().find(|v| v.name == name && v.flags & 1 == 0) {
            return Some(v.default);
        }
        cur = d.parent;
    }
    None
}

/// Stage 1 checks. Returns the number of failures.
pub fn check_types(world: &World, samples: usize) -> usize {
    let image = &world.image;
    let mut failures = 0;
    if world.types.types.len() != image.types.len() {
        eprintln!("[boot-image] stage1 FAIL: {} types resolved of {}", world.types.types.len(), image.types.len());
        failures += 1;
    }
    let mut missing = 0;
    for t in &image.types {
        if world.types.by_path(&image.text(t.path)).is_none() {
            missing += 1;
        }
    }
    if missing > 0 {
        eprintln!("[boot-image] stage1 FAIL: {missing} type paths not found by path");
        failures += 1;
    }
    let r = &world.types.report;
    if !r.bad_parents.is_empty() || !r.cycles.is_empty() {
        eprintln!("[boot-image] stage1 FAIL: {} bad parents, {} cycles", r.bad_parents.len(), r.cycles.len());
        failures += 1;
    }
    let mut rng = Rng(0x9e37_79b9_7f4a_7c15);
    let mut compared = 0usize;
    for _ in 0..samples {
        let t = TypeId((rng.next() % image.types.len() as u64) as u32);
        let table = &world.types.info(t).vars;
        if table.is_empty() {
            continue;
        }
        let (name, got) = table[(rng.next() % table.len() as u64) as usize];
        // Builtin names from dedicated fields have no chain record to compare with.
        let Some(want) = chain_default(image, t, name) else { continue };
        compared += 1;
        if want != got {
            failures += 1;
            if failures < 10 {
                eprintln!(
                    "[boot-image] stage1 FAIL: {} var {}: table {:?} chain {:?}",
                    image.text(image.types[t.index()].path),
                    world.names.text(name),
                    got,
                    want
                );
            }
        }
    }
    eprintln!("[boot-image] stage1 sampled {samples} (type, var) pairs, {compared} compared with the chain walk, {failures} failures");
    failures
}

pub struct Census {
    /// `(opcode name, class, call sites)`, most used first.
    pub opcodes: Vec<(&'static str, Class, u64)>,
    /// Methods called by name on a receiver that no type or global proc defines.
    pub undefined_methods: Vec<(String, u64)>,
}

/// Count the instructions the interpreter and host must implement.
pub fn census(world: &World) -> Census {
    let image = &world.image;
    let mut by_op: HashMap<u32, u64> = HashMap::new();
    let mut dynamic: HashMap<StrId, u64> = HashMap::new();
    fn walk(v: &VarRef, dynamic: &mut HashMap<StrId, u64>) {
        match v {
            VarRef::DynamicProc(n) | VarRef::DynamicVerb(n) => *dynamic.entry(*n).or_insert(0) += 1,
            VarRef::SetCache(a, b) => {
                walk(a, dynamic);
                walk(b, dynamic);
            }
            VarRef::Initial(a) | VarRef::IsSaved(a) => walk(a, dynamic),
            _ => {}
        }
    }
    for p in &image.procs {
        for insn in &p.code {
            *by_op.entry(insn.opcode).or_insert(0) += 1;
            for o in &insn.operands {
                if let Operand::Var(v) = o {
                    walk(v, &mut dynamic);
                }
            }
        }
    }
    let mut defined: std::collections::HashSet<StrId> = std::collections::HashSet::new();
    for t in &world.types.types {
        for (n, _) in t.procs.iter() {
            defined.insert(*n);
        }
    }
    for p in &image.world.global_procs {
        if let Some(n) = image.procs[p.index()].name {
            defined.insert(n);
        }
    }
    let mut opcodes: Vec<_> = ROWS
        .iter()
        .filter_map(|r| by_op.get(&r.opcode).map(|c| (r.name, r.class, *c)))
        .collect();
    opcodes.sort_by(|a, b| b.2.cmp(&a.2));
    let mut undefined_methods: Vec<(String, u64)> = dynamic
        .into_iter()
        .filter(|(n, _)| !defined.contains(n))
        .map(|(n, c)| (world.names.text(n), c))
        .collect();
    undefined_methods.sort_by(|a, b| b.1.cmp(&a.1).then(a.0.cmp(&b.0)));
    Census { opcodes, undefined_methods }
}

/// Run the stages the world side has so far. Returns an error when a check fails.
pub fn run(opts: &BootOptions) -> Result<(), String> {
    let total = Instant::now();
    let t = Instant::now();
    let image = Arc::new(load_image(&opts.input)?);
    stage(
        "load",
        t,
        &format!(
            "{} types, {} procs, {} instructions, {} globals, {} instances",
            image.types.len(),
            image.procs.len(),
            image.instruction_count(),
            image.globals.len(),
            image.instances.len()
        ),
    );
    if let Some(params) = &opts.world_params {
        eprintln!("[boot-image] world params: {:?}", parse_world_params(params));
    }

    // Stages 1 and 2.
    let t = Instant::now();
    let mut world = World::from_image(image.clone());
    let r = &world.types.report;
    stage(
        "types",
        t,
        &format!(
            "{} types ({} roots, max depth {}), {} variable entries, {} own procs/verbs, {} hidden defaults, {} static decls, {} types with an initializer",
            r.types, r.roots, r.max_depth, r.total_var_entries, r.total_own_procs, r.hidden_defaults, r.static_decls, r.types_with_initializer
        ),
    );
    let failures = check_types(&world, 20_000);

    let t = Instant::now();
    let order = world.global_init_order();
    let pending: std::collections::HashSet<_> = world.globals_pending.iter().copied().collect();
    let assigned: std::collections::HashSet<_> = order.iter().map(|e| e.0).collect();
    let unassigned = pending.iter().filter(|g| !assigned.contains(g)).count();
    stage(
        "globals",
        t,
        &format!(
            "{} globals, {} with a constant value, {} built by the initializer, global initializer assigns {} distinct globals ({} pending ones never assigned)",
            image.globals.len(),
            image.globals.len() - pending.len(),
            pending.len(),
            order.len(),
            unassigned
        ),
    );
    for (i, (g, at)) in order.iter().enumerate().take(5) {
        let name = world.names.text(image.globals[g.index()].name);
        let line = at.map(|(f, l)| format!("{}:{}", world.names.text(f), l)).unwrap_or_default();
        eprintln!("[boot-image]   init #{i}: global {} ({name}) {line}", g.0);
    }

    // Stage 3.
    let t = Instant::now();
    let report = world.instantiate_map();
    stage(
        "map",
        t,
        &format!(
            "{:?} = {} cells, {} areas, {} objects now in the world; placements with overrides {}",
            report.dimensions, report.cells, report.areas, report.objects_total_after, report.placements_with_init
        ),
    );
    let mut map_failed = 0;
    for z in 0..report.turfs_per_z.len() {
        let placed = report.objects_per_z[z] + report.mobs_per_z[z];
        let ok = placed == report.image_objects_per_z[z];
        if !ok {
            map_failed += 1;
        }
        eprintln!(
            "[boot-image]   z={}: {} turfs, {} objs + {} mobs placed, image lists {} {}",
            z + 1,
            report.turfs_per_z[z],
            report.objects_per_z[z],
            report.mobs_per_z[z],
            report.image_objects_per_z[z],
            if ok { "ok" } else { "MISMATCH" }
        );
    }
    if !world.gaps.is_empty() {
        eprintln!("[boot-image] gaps hit while building the world (named, counted):");
        for (g, n) in &world.gaps {
            eprintln!("[boot-image]   {n:>8} x {}", world.gap_text(g));
        }
    }

    // Census for stage 4/5.
    let t = Instant::now();
    let c = census(&world);
    let host_ops: u64 = c.opcodes.iter().filter(|o| o.1 == Class::Host).map(|o| o.2).sum();
    stage(
        "census",
        t,
        &format!("{} distinct opcodes ({} host-class call sites), {} method names called that no proc defines", c.opcodes.len(), host_ops, c.undefined_methods.len()),
    );
    eprintln!("[boot-image] host-class opcodes by call sites:");
    for (name, class, n) in c.opcodes.iter().filter(|o| o.1 == Class::Host).take(40) {
        let _ = class;
        eprintln!("[boot-image]   {n:>9} {name}");
    }
    eprintln!("[boot-image] undefined method names by call sites:");
    for (name, n) in c.undefined_methods.iter().take(40) {
        eprintln!("[boot-image]   {n:>9} {name}");
    }

    eprintln!(
        "[boot-image] stages 4-5 (host + boot sequence): not run, the bvm interpreter has not landed (see runtime/docs/STATUS.md)"
    );
    eprintln!("[boot-image] total {:.2}s", total.elapsed().as_secs_f64());
    if failures > 0 || map_failed > 0 {
        return Err(format!("{failures} type check failures, {map_failed} map count mismatches"));
    }
    Ok(())
}
