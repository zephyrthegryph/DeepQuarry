//! `boot-image`: load a `.dmb` (or a saved image), build the world, report each stage.

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::{Duration, Instant};

use rustydream_bvm::ops::{Class, ROWS};
use rustydream_image::{Const, Operand, ProgramImage, StrId, TypeId, VarRef};
use rustydream_bvm as _;

use crate::run::Runner;
use crate::world::World;

#[derive(Clone, Debug, Default)]
pub struct BootOptions {
    pub input: PathBuf,
    pub bind: Option<String>,
    pub exit_after_ready: bool,
    pub stage_timeout_seconds: Option<u64>,
    /// Stop when the world clock passes this tick (`BWORLD_MAX_TICK`): a diagnostic run ends where it has its answer.
    pub max_tick: Option<f32>,
    /// `world.params` as given (`a=b&c=d`).
    pub world_params: Option<String>,
}

/// The longest any boot run may take, in real seconds, when none is given and as the ceiling of one that is.
pub const DEFAULT_CAP_SECONDS: u64 = 600;
/// How long past the cap the guard thread waits for the scheduler before it ends the process.
const GUARD_GRACE_SECONDS: u64 = 20;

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

/// Load a saved image or a `.dmb` (decided by the file's magic, not its extension).
pub fn load_image(path: &std::path::Path) -> Result<ProgramImage, String> {
    rustydream_image::open::open(path).map(|(image, _)| image).map_err(|e| e.to_string())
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
    let sampler = crate::pcsample::from_env();
    let r = run_inner(opts);
    if let Some(s) = sampler {
        s.finish();
    }
    r
}

fn run_inner(opts: &BootOptions) -> Result<(), String> {
    let _ = crate::run::epoch(); // the `[N s]` stamps of the world.log echo count from here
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
    let globals_pending = image.globals.iter().filter(|g| matches!(g.default, Const::Hidden(_))).count();

    let t = Instant::now();
    let order = world.global_init_order();
    let pending: std::collections::HashSet<_> = image.globals.iter().enumerate().filter(|(_, g)| matches!(g.default, Const::Hidden(_))).map(|(i, _)| rustydream_image::GlobalId(i as u32)).collect();
    let _ = globals_pending;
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

    // Stages 3 to 5: global initializers, the map, world/New(), through the interpreter.
    // A named .rsc that does not exist is an error, not a world without resource bytes: every icon would then fail later as "has no
    // bytes" (an MSYS path such as /e/... reaches this process unconverted when MSYS_NO_PATHCONV=1 is set; pass a Windows path).
    if let Some(p) = std::env::var_os("BWORLD_RSC").map(std::path::PathBuf::from).filter(|p| !p.exists()) {
        return Err(format!("BWORLD_RSC {}: no such file", p.display()));
    }
    world.rsc_path = Some(std::env::var_os("BWORLD_RSC").map(std::path::PathBuf::from).unwrap_or_else(|| opts.input.with_extension("rsc")));
    world.params = opts.world_params.as_deref().map(parse_world_params).unwrap_or_default();
    let t = Instant::now();
    let mut vm = rustydream_bvm::Vm::new(image.clone());
    stage("interpreter", t, "string index and global table built");
    let t = Instant::now();
    let replaced = vm.install_replacements(rustydream_game_fast::REPLACEMENTS, rustydream_game_fast::LOCK);
    for line in replaced.stale.iter().chain(replaced.refused.iter()) {
        eprintln!("[boot-image] {line}");
    }
    stage("replacements", t, &replaced.summary());
    // The gate (runtime/docs/replacements.md, "The lock"): a production image with a stale or refused replacement does not boot.
    // The lock holds each build's bodies, so a production stale entry means a DM edit reached a replaced body and nobody brought
    // the Rust and the lock in line (`replacements <test .dmb> <production .dmb> --update`); booting on would silently run the DM
    // where the server is meant to run the Rust. A unit-test image only reports it (a lane mid-edit still runs its tests).
    // `BWORLD_REPLACE=0` (or a selection without the stale entry) boots anyway.
    if rustydream_bvm::replace::build_variant(&image) == "production" && !(replaced.stale.is_empty() && replaced.refused.is_empty()) {
        return Err(format!(
            "replacements: a production image with {} stale and {} refused replacement(s) (lines above); run `replacements <test .dmb> <production .dmb> --check`, bring the Rust in line and `--update` the lock, or boot with BWORLD_REPLACE=0",
            replaced.stale.len(),
            replaced.refused.len()
        ));
    }
    let mut runner = Runner::new(vm, world);
    // `BWORLD_PORT=<port>`: DreamDaemon's port argument, opened before world/New (`net.rs`; 0 is any free port, 1337 is refused).
    if let Ok(port) = std::env::var("BWORLD_PORT") {
        let Ok(port) = port.trim().parse::<u16>() else { return Err(format!("BWORLD_PORT {port:?} is not a port number")) };
        if crate::net::open_port(&mut runner.world, &rustydream_bvm::Value::Num(f32::from(port))) == 0.0 {
            return Err(format!("BWORLD_PORT {port}: the port could not be opened"));
        }
    }
    // Every run is capped (user order 2026-12-06): no explicit cap means DEFAULT_CAP_SECONDS. The deadline is checked between slices;
    // a guard thread ends the process if one slice never comes back (a host call or nested call that does not return).
    let cap = opts.stage_timeout_seconds.unwrap_or(DEFAULT_CAP_SECONDS).min(DEFAULT_CAP_SECONDS);
    if opts.stage_timeout_seconds.is_none() {
        eprintln!("[boot-image] no cap given: capped at {DEFAULT_CAP_SECONDS} s (BWORLD_TIMEOUT sets a shorter one)");
    }
    let started_at = total;
    let _ = crate::run::epoch();
    // `BWORLD_STALL_SECONDS` (default 30): a slice that runs longer prints where it is (the interpreter's stack at its next
    // instruction, or the host built-in it is inside); again every further stall period of the same slice.
    let stall = std::env::var("BWORLD_STALL_SECONDS").ok().and_then(|s| s.parse::<u64>().ok()).unwrap_or(30).max(1);
    std::thread::spawn(move || {
        use std::sync::atomic::Ordering::Relaxed;
        let mut reported: (u64, u64) = (0, 0);
        loop {
            std::thread::sleep(Duration::from_secs(1));
            let began = crate::run::SLICE_STARTED_MS.load(Relaxed);
            if began != 0 {
                let ran = (crate::run::epoch().elapsed().as_millis() as u64).saturating_sub(began - 1) / 1000;
                let period = ran / stall;
                if period > 0 && (began, period) != reported {
                    reported = (began, period);
                    let op = rustydream_bvm::CURRENT_OP.load(Relaxed);
                    eprintln!(
                        "[bvm-stall] one slice has run {ran} s without returning to the scheduler; last opcode started {op:#x} {}",
                        rustydream_bvm::ops::lookup(op).map_or("?", |r| r.name)
                    );
                    rustydream_bvm::DUMP_REQUEST.store(true, Relaxed);
                }
            }
            if started_at.elapsed() >= Duration::from_secs(cap + GUARD_GRACE_SECONDS) {
                eprintln!(
                    "[boot-image] HARD CAP: the run passed its {cap} s cap by {GUARD_GRACE_SECONDS} s without returning to the scheduler (a slice that never ends); ending the process after {:.0} s",
                    started_at.elapsed().as_secs_f64()
                );
                std::process::exit(3);
            }
        }
    });
    let timeout = Some(Duration::from_secs(cap).saturating_sub(total.elapsed()));
    let outcome = runner.boot(timeout, opts.max_tick, opts.exit_after_ready, |line| eprintln!("[boot-image] {line}"));
    crate::infercheck::finish();
    if outcome.timed_out {
        eprintln!("[boot-image] CUT: the run reached its {cap} s cap at tick {}", outcome.ticks);
    }
    // A world with an open port keeps serving after its queue empties, in real time, until the cap.
    if !outcome.timed_out && runner.world.net.is_some() {
        let deadline = total + Duration::from_secs(cap);
        let address = runner.world.net.as_ref().map(|n| n.address.to_string()).unwrap_or_default();
        eprintln!("[net] serving on {address} until the {cap} s cap");
        let ticks = runner.serve(deadline, |_| false);
        eprintln!("[net] served {ticks} ticks; the clock reads {}", runner.now);
    }
    runner.dump_stack_window("zz-end");
    let mut map_failed = 0;
    if let Some(report) = &outcome.map {
        stage(
            "map",
            Instant::now() - Duration::from_secs_f64(outcome.map_seconds),
            &format!(
                "{:?} = {} cells, {} areas, {} objects now in the world; {} placements with overrides, {} failed procs",
                report.dimensions, report.cells, report.areas, report.objects_total_after, report.placements_with_init, report.proc_errors
            ),
        );
        if let Some(e) = &report.first_error {
            eprintln!("[boot-image]   first map proc failure: {e}");
        }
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
    }
    runner.world.ext_report("end");
    let world = &runner.world;
    eprintln!("[boot-image] turfs replaced in place by `new /turf/x(T)`: {}", world.turfs_replaced);
    let mut by_count: Vec<(&String, &u64)> = world.gaps.iter().collect();
    by_count.sort_by(|a, b| b.1.cmp(a.1).then(a.0.cmp(b.0)));
    eprintln!("[boot-image] world gaps and notes (named, counted), {} distinct:", by_count.len());
    for (g, n) in by_count.iter().take(40) {
        eprintln!("[boot-image]   {n:>9} x {g}");
    }
    let sites = runner.error_sites();
    eprintln!("[boot-image] runtime error sites (every distinct failure of the boot, proc pc <- caller: message), {} distinct:", sites.len());
    for (n, p, pc, c, m) in sites.iter().take(80) {
        eprintln!("[boot-image]   {n:>7} x {p} pc {pc} <- {c}: {}", m.lines().next().unwrap_or(""));
    }
    {
        let image = &runner.world.image;
        let label = |p: rustydream_image::ProcId| runner.world.proc_label(p);
        match &runner.vm.errors_at_census {
            Some(at) => crate::census::print(
                "before the first test (the cut: first call of BVM_CENSUS_AT, default unit_test_boot_gate)",
                &crate::census::group(image, at, &runner.vm.errors_caught, label),
            ),
            None => eprintln!("[census] the census cut (BVM_CENSUS_AT) was never called: no pre-test table"),
        }
        crate::census::print("whole run", &crate::census::group(image, &runner.vm.counters.errors, &runner.vm.errors_caught, label));
        let ic = runner.vm.counters.field_ic;
        eprintln!(
            "[boot-image] field cache (whole run): reads {} hit, {} miss, {} by name; writes {} hit, {} miss, {} by name; {} evictions",
            ic[0], ic[1], ic[2], ic[3], ic[4], ic[5], runner.vm.counters.field_ic_evictions
        );
        let rw = runner.vm.counters.rc_work;
        eprintln!("[boot-image] reclaim: {} passes ({} batched), {} values decided, {} kept entries looked at", rw[0], rw[1], rw[2], rw[3]);
        eprintln!("[boot-image] object storage: {}", runner.world.storage_report());
        // Generated bodies (`runtime/docs/aot.md`): frames entered, and what they handed back to the interpreter.
        if runner.vm.aot_entered() > 0 {
            let rows = runner.vm.aot_handbacks();
            let (d, f) = rows.iter().fold((0, 0), |a, r| (a.0 + r.1, a.1 + r.2));
            eprintln!("[boot-image] aot: {} frames entered a generated body; {d} number checks failed, {f} instructions through the fallback", runner.vm.aot_entered());
            for l in runner.vm.aot_transitions().lines() {
                eprintln!("[boot-image] aot transitions {l}");
            }
            // The top 25; every row under BWORLD_AOT_TRACE (the list to widen a proc set by).
            let shown = if std::env::var_os("BWORLD_AOT_TRACE").is_some() { usize::MAX } else { 25 };
            for (p, n) in runner.vm.aot_crossings().iter().take(shown) {
                eprintln!("[boot-image] aot crossing {n} {}", label(*p));
            }
            for (p, d, f) in rows.iter().take(15) {
                let path = image.procs[p.index()].path.map(|s| String::from_utf8_lossy(image.string(s)).into_owned()).unwrap_or_default();
                eprintln!("[boot-image]   aot handback {path}: {d} failed checks, {f} fallback instructions");
            }
        }
        // The replacement table's rows (`runtime/docs/replacements.md`): calls, time (BVM_PROFILE=1), pure verifies.
        let fallbacks = runner.vm.replacement_fallbacks();
        for (name, proc, calls, ns, verified) in runner.vm.replacement_profile() {
            let fell = fallbacks.iter().find(|f| f.0 == name).map_or(0, |f| f.1);
            eprintln!("[boot-image] replacement {name} ({proc}): {calls} calls, {fell} fell through to the DM, {:.1} ms (BVM_PROFILE), {verified} verified", ns as f64 / 1e6);
        }
        for line in rustydream_game_fast::report() {
            eprintln!("[boot-image] {line}");
        }
        if runner.vm.replacement_verify_failures() > 0 {
            eprintln!("[boot-image] replacement verify FAILED {} times (`[replace-verify]` lines)", runner.vm.replacement_verify_failures());
        }
    }
    eprintln!("[boot-image] interpreter: opcodes not implemented (count):");
    for (op, name, n) in runner.unimplemented_opcodes().iter().take(30) {
        eprintln!("[boot-image]   {n:>9} x {op:#x} {name}");
    }
    eprintln!("[boot-image] host built-in opcode calls (count):");
    for (op, name, n) in runner.host_builtin_calls().iter().take(30) {
        eprintln!("[boot-image]   {n:>9} x {op:#x} {name}");
    }
    if let Some(f) = &outcome.global_init {
        eprintln!("[boot-image] instructions around the global initializer failure (pc {}):", f.pc);
        for l in runner.window(f, 12) {
            eprintln!("[boot-image]   {l}");
        }
    }
    for (i, f) in runner.failures.iter().enumerate().take(10) {
        eprintln!(
            "[boot-image] fiber failure #{i} at tick {}: {} (pc {}): {}{}",
            f.when_tick,
            f.proc_label,
            f.pc,
            f.message,
            f.unimplemented_opcode.map(|o| format!(" [opcode {o:#x}]")).unwrap_or_default()
        );
    }
    eprintln!(
        "[boot-image] boot: global init {}, world/New {}, ticks {}, fibers finished {}, still queued {}, timed out {}, suspended at peak {} (deepest {} frames)",
        if outcome.global_init.is_none() { "ok" } else { "FAILED" },
        match (outcome.world_new_started, outcome.world_new_returned, &outcome.world_new_failure) {
            (false, _, _) => "not started".to_string(),
            (_, true, _) => "returned".to_string(),
            (_, _, Some(f)) => format!("FAILED in {} (pc {}): {}", f.proc_label, f.pc, f.message),
            _ => "still running".to_string(),
        },
        outcome.ticks,
        runner.fibers_run,
        runner.live_fibers(),
        outcome.timed_out,
        runner.suspended_peak().0,
        runner.suspended_peak().1
    );

    // Census for stage 4/5.
    let t = Instant::now();
    let c = census(&runner.world);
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

    if runner.vm.profile {
        let mut v: Vec<(usize, u64, u64)> = runner.vm.counters.op_nanos.iter().enumerate().filter(|(_, e)| e.1 > 0).map(|(i, e)| (i, e.0 * 64, e.1)).collect();
        v.sort_by(|a, b| b.1.cmp(&a.1));
        eprintln!("[boot-image] opcode time (sampled, estimated total ms):");
        for (op, ns, n) in v.iter().take(15) {
            eprintln!("[boot-image]   {:>8} ms {:>9} runs {:#x} {}", ns / 1_000_000, runner.vm.counters.executed[*op], op, rustydream_bvm::ops::lookup(*op as u32).map_or("?", |r| r.name));
            let _ = n;
        }
    }
    // aot-5: every (proc, decoded form, opcode) with its count, for ranking the forms a body set runs (`BVM_PROFILE_OPS=<file>`:
    // `count tag opcode opname proc` a line).
    if let (true, Ok(path)) = (runner.vm.profile, std::env::var("BVM_PROFILE_OPS")) {
        let mut v: Vec<(&(u32, u8, u16), &u64)> = runner.vm.counters.proc_ops.iter().collect();
        v.sort_by(|a, b| b.1.cmp(a.1));
        let mut out = String::new();
        for ((p, tag, op), n) in v {
            let name = rustydream_bvm::ops::lookup(*op as u32).map_or("?", |r| r.name);
            out.push_str(&format!("{n} {tag} {op:#x} {name} {}\n", runner.world.proc_label(rustydream_image::ProcId(*p))));
        }
        match std::fs::write(&path, out) {
            Ok(()) => eprintln!("[boot-image] per-proc op counts written to {path}"),
            Err(e) => eprintln!("[boot-image] per-proc op counts: cannot write {path}: {e}"),
        }
    }
    if runner.vm.profile {
        let mut v: Vec<(u32, u64)> = runner.vm.counters.proc_nanos.iter().map(|(p, n)| (*p, *n * 64)).collect();
        v.sort_by(|a, b| b.1.cmp(&a.1));
        eprintln!("[boot-image] proc self time (sampled, estimated ms):");
        for (p, ns) in v.iter().take(40) {
            eprintln!("[boot-image]   {:>8} ms {}", ns / 1_000_000, runner.world.proc_label(rustydream_image::ProcId(*p)));
        }
    }
    eprintln!("[boot-image] refcount(): {} answered from the heap cache, {} heap walks", runner.vm.refcount_stats.0, runner.vm.refcount_stats.1);
    let mut nested: Vec<(u32, u64)> = runner.vm.nested_sleeps.iter().map(|(p, n)| (*p, *n)).collect();
    nested.sort_by(|a, b| b.1.cmp(&a.1));
    for (p, n) in nested.iter().take(10) {
        eprintln!("[boot-image] nested call slept (detached to the scheduler) {n} x: {}", runner.world.proc_label(rustydream_image::ProcId(*p)));
    }
    // Instructions are counted only by the profiling loop (`BVM_PROFILE=1`): the plain loop counts nothing per instruction.
    if runner.vm.profile {
        let executed: u64 = runner.vm.counters.executed.iter().sum();
        eprintln!("[boot-image] instructions run: {executed} ({:.1} M/s over the whole boot)", executed as f64 / 1e6 / total.elapsed().as_secs_f64());
    } else {
        eprintln!("[boot-image] instructions run: not counted (BVM_PROFILE=1 counts them)");
    }
    eprintln!("[boot-image] total {:.2}s", total.elapsed().as_secs_f64());
    if failures > 0 || map_failed > 0 {
        return Err(format!("{failures} type check failures, {map_failed} map count mismatches"));
    }
    Ok(())
}
