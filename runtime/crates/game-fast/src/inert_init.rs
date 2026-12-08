//! The map load's inert init path in Rust (`runtime/docs/inert_init.md`): `InitAtomInert()` and the per-atom procs under it,
//! each a replacement of its own DM proc. A type's plan bits say which atoms reach `InitAtomInert()` (`CTOR_INERT`,
//! `code/defines/engine/ctor_plan.dm`); these replacements follow each body step by step and leave nothing out:
//!
//! - every branch the boot's atoms take (an inert turf on the map: no contents, no hook on its area, no starlight) runs here;
//! - every other branch calls the same DM the body calls (a setup row, `engine_holder_init()`, `refresh_mark()`, the location's
//!   notice, `materialize()`, ...), so a hook, a config value or a type that does more still runs its DM;
//! - a case a body cannot reach the end of without running DM first (boot phase timers on, a turf with contents, a name-prefix
//!   setup row, a turf made in play) runs the whole body as DM ([`Native::fall_through`]) before anything is written, counted by
//!   reason ([`report`]).
//!
//! Nothing is keyed on a type: the same code runs for every inert type, and per-instance work (`space_appearance()`'s edge and
//! dust sprite from x, y, z) is its own replacement, reached through the setup row that names it. `BWORLD_REPLACE=0` (or a
//! selection without these names) runs the DM; `tools/digest_pair.sh` compares the two worlds.

use std::cell::RefCell;
use std::collections::HashMap;

use rustydream_bvm::replace::{Args, CallKey, FieldDecl, FieldKey, GlobalKey, Kind, Native, ProcKey, Replacement, TypeKey};
use rustydream_bvm::{Trap, Value};

// ---- counters (the boot report prints them) ----

#[derive(Default)]
struct Stats {
    /// replacement -> calls run in Rust to the end.
    native: HashMap<&'static str, u64>,
    /// (replacement, reason) -> calls run as DM.
    fallback: HashMap<(&'static str, &'static str), u64>,
    /// type path -> atoms InitAtomInert() took in Rust.
    by_type: HashMap<String, u64>,
}

thread_local! {
    static STATS: RefCell<Stats> = RefCell::new(Stats::default());
    static TYPE_NAMES: RefCell<HashMap<u32, String>> = RefCell::new(HashMap::new());
}

pub(crate) fn native(name: &'static str) {
    STATS.with(|s| *s.borrow_mut().native.entry(name).or_insert(0) += 1);
}

pub(crate) fn fell(n: &mut Native<'_>, src: &Value, usr: &Value, a: &Args, why: &'static str) -> Result<Value, Trap> {
    let name = n.name;
    STATS.with(|s| *s.borrow_mut().fallback.entry((name, why)).or_insert(0) += 1);
    n.fall_through(src, usr, a)
}

/// The report lines: per replacement, calls run in Rust and calls run as DM by reason; atoms taken natively by type.
pub fn report() -> Vec<String> {
    STATS.with(|s| {
        let s = s.borrow();
        let mut out = Vec::new();
        let mut names: Vec<&&str> = s.native.keys().chain(s.fallback.keys().map(|(n, _)| n)).collect();
        names.sort();
        names.dedup();
        for name in names {
            let ran = s.native.get(*name).copied().unwrap_or(0);
            let mut why: Vec<(&str, u64)> = s.fallback.iter().filter(|((n, _), _)| n == name).map(|((_, w), c)| (*w, *c)).collect();
            why.sort_by(|a, b| b.1.cmp(&a.1));
            let why: Vec<String> = why.iter().map(|(w, c)| format!("{c} {w}")).collect();
            out.push(format!("native {name}: {ran} in Rust; as DM: {}", if why.is_empty() { "none".into() } else { why.join(", ") }));
        }
        let mut types: Vec<(&String, &u64)> = s.by_type.iter().collect();
        types.sort_by(|a, b| b.1.cmp(a.1).then(a.0.cmp(b.0)));
        let total: u64 = types.iter().map(|t| *t.1).sum();
        let shown: Vec<String> = types.iter().take(20).map(|(t, c)| format!("{t} {c}")).collect();
        out.push(format!("inert atoms initialized in Rust: {total} of {} types ({})", types.len(), shown.join(", ")));
        ab_report(&mut out);
        out
    })
}

// ---- in-process A/B timing (`BWORLD_NATIVE_AB=1`, a debug flag) ----
//
// The machine these boots are measured on is shared and loaded, so two boots are not comparable to a few percent. With
// `BWORLD_NATIVE_AB=1` every outermost call into these replacements (an InitAtomInert() from CreateAtoms(), or a
// caps_init() from InitAtom()) alternates between the DM body and the Rust, and each side is timed exactly: the calls
// nested inside take the same side. The boot report prints both per replacement and, for InitAtomInert(), per atom type.
// The world is the same either way (each atom is initialized once, by one side); the timing is what the flag adds.

#[derive(Default)]
struct Ab {
    on: bool,
    /// Calls of these replacements on the stack (0: the next call is an outermost one).
    depth: u32,
    /// The side of the outermost call running now: true = DM.
    dm: bool,
    flip: bool,
    /// (replacement, side) -> (calls, ns), outermost calls only.
    time: HashMap<(&'static str, bool), (u64, u64)>,
    /// (replacement, side) -> (calls, ns), every call (inclusive of what it calls): the per-proc table.
    all: HashMap<(&'static str, bool), (u64, u64)>,
    /// (type, side) -> (calls, ns) of outermost InitAtomInert() calls.
    by_type: HashMap<(String, bool), (u64, u64)>,
}

thread_local! {
    static AB: RefCell<Ab> = RefCell::new(Ab { on: std::env::var("BWORLD_NATIVE_AB").is_ok_and(|v| v == "1"), ..Ab::default() });
}

pub(crate) type Body = fn(&mut Native<'_>, &Value, &Value, &Args) -> Result<Value, Trap>;

/// Run `body` (the Rust), or under the A/B flag the side this call takes, timed when it is the outermost.
pub(crate) fn guard(n: &mut Native<'_>, src: &Value, usr: &Value, a: &Args, body: Body) -> Result<Value, Trap> {
    let (on, outer, dm) = AB.with(|ab| {
        let mut ab = ab.borrow_mut();
        if !ab.on {
            return (false, false, false);
        }
        let outer = ab.depth == 0;
        if outer {
            ab.flip = !ab.flip;
            ab.dm = ab.flip;
        }
        ab.depth += 1;
        (true, outer, ab.dm)
    });
    if !on {
        return body(n, src, usr, a);
    }
    let name = n.name;
    let ty = if outer && name == "init_atom_inert" {
        let atom = n.live(a.get(0).clone());
        Some(type_name(n, &atom))
    } else {
        None
    };
    let t = std::time::Instant::now();
    let r = if dm { n.fall_through(src, usr, a) } else { body(n, src, usr, a) };
    let ns = t.elapsed().as_nanos() as u64;
    AB.with(|ab| {
        let mut ab = ab.borrow_mut();
        ab.depth -= 1;
        let e = ab.all.entry((name, dm)).or_insert((0, 0));
        e.0 += 1;
        e.1 += ns;
        if outer {
            let e = ab.time.entry((name, dm)).or_insert((0, 0));
            e.0 += 1;
            e.1 += ns;
            if let Some(ty) = ty {
                let e = ab.by_type.entry((ty, dm)).or_insert((0, 0));
                e.0 += 1;
                e.1 += ns;
            }
        }
    });
    r
}

fn ab_report(out: &mut Vec<String>) {
    AB.with(|ab| {
        let ab = ab.borrow();
        if !ab.on {
            return;
        }
        let mut names: Vec<&str> = ab.time.keys().map(|k| k.0).collect();
        names.sort();
        names.dedup();
        let per = |e: Option<&(u64, u64)>| e.map_or((0, 0.0), |(c, ns)| (*c, if *c == 0 { 0.0 } else { *ns as f64 / *c as f64 / 1000.0 }));
        for name in names {
            let (dc, du) = per(ab.time.get(&(name, true)));
            let (rc, ru) = per(ab.time.get(&(name, false)));
            out.push(format!("native A/B {name} (outermost calls): DM {dc} calls {du:.2} us each, Rust {rc} calls {ru:.2} us each"));
        }
        let mut all: Vec<&str> = ab.all.keys().map(|k| k.0).collect();
        all.sort();
        all.dedup();
        for name in all {
            let (dc, du) = per(ab.all.get(&(name, true)));
            let (rc, ru) = per(ab.all.get(&(name, false)));
            out.push(format!("native A/B {name} (every call, inclusive): DM {dc} calls {du:.2} us each, Rust {rc} calls {ru:.2} us each"));
        }
        let mut types: Vec<(&String, u64)> = ab.by_type.iter().filter(|(k, _)| k.1).map(|(k, v)| (&k.0, v.0)).collect();
        types.sort_by(|a, b| b.1.cmp(&a.1).then(a.0.cmp(b.0)));
        for (ty, _) in types.into_iter().take(12) {
            let (dc, du) = per(ab.by_type.get(&(ty.clone(), true)));
            let (rc, ru) = per(ab.by_type.get(&(ty.clone(), false)));
            out.push(format!("native A/B InitAtomInert {ty}: DM {dc} x {du:.2} us, Rust {rc} x {ru:.2} us"));
        }
    })
}

// ---- shared helpers ----

pub(crate) const AUG_ADD: u32 = 0x45;
const AUG_BOR: u32 = 0x4b;
const AUG_BAND: u32 = 0x4a;
/// Built-in opcodes run through the host (`ops.rs`).
const OP_GET_STEP: u32 = 0x90;

fn num(v: &Value) -> Option<f32> {
    v.as_num()
}

/// `a & b` on numbers (BYOND's 24 bits); anything else is the DM's error.
fn band(a: &Value, b: u32) -> Result<u32, Trap> {
    match num(a) {
        Some(x) => Ok(((x as i64) & (b as i64) & 0xff_ffff) as u32),
        None => Err(Trap::Runtime(format!("type mismatch: {} & {b}", a.kind_name()))),
    }
}

fn truthy(v: &Value) -> bool {
    v.truthy()
}

/// `QDELETED(A)`: null (a deleted object reads null) or `gc_destroyed` set.
fn qdeleted(n: &mut Native<'_>, a: &Value, gc: FieldKey) -> Result<bool, Trap> {
    let a = n.live(a.clone());
    if a.is_null() {
        return Ok(true);
    }
    Ok(truthy(&n.get(&a, gc)?))
}

/// `length(v)` of a list (0 for null), as the `Length` opcode for those two.
fn list_len(n: &mut Native<'_>, v: &Value) -> Option<usize> {
    match v {
        Value::Null => Some(0),
        Value::List(l) => n.lists().get(*l).map(|x| x.len()),
        _ => None,
    }
}

/// The items of a list (a `for(x in L)` snapshot); null iterates nothing.
fn items(n: &mut Native<'_>, v: &Value) -> Result<Vec<Value>, Trap> {
    match v {
        Value::Null => Ok(Vec::new()),
        Value::List(l) => n.lists().get(*l).map(|x| x.items.clone()).ok_or_else(|| Trap::Runtime("bad list".into())),
        other => Err(Trap::Runtime(format!("cannot iterate {}", other.kind_name()))),
    }
}

fn type_name(n: &mut Native<'_>, v: &Value) -> String {
    let Some(t) = n.type_of(v) else { return "?".into() };
    if let Some(s) = TYPE_NAMES.with(|m| m.borrow().get(&t.0).cloned()) {
        return s;
    }
    let s = {
        let image = n.vm().image.clone();
        image.text(image.types[t.index()].path)
    };
    TYPE_NAMES.with(|m| m.borrow_mut().insert(t.0, s.clone()));
    s
}

/// `obj.v <op>= rhs` for a declared field.
fn aug_field(n: &mut Native<'_>, obj: &Value, key: FieldKey, op: u32, rhs: Value) -> Result<(), Trap> {
    let old = n.get(obj, key)?;
    let new = n.augment(op, old, rhs)?;
    n.set(obj, key, new)
}

/// `global <op>= rhs`.
fn aug_global(n: &mut Native<'_>, key: GlobalKey, op: u32, rhs: Value) -> Result<(), Trap> {
    let old = n.global(key);
    let new = n.augment(op, old, rhs)?;
    n.set_global(key, new);
    Ok(())
}

/// A call with named arguments placed by the callee's parameter names (`CallGlobalArgList` with a keyed list).
fn call_def_named(n: &mut Native<'_>, key: ProcKey, src: Value, pos: Vec<Value>, named: &[(&str, Value)]) -> Result<Value, Trap> {
    let p = n.def_id(key);
    let image = n.vm().image.clone();
    let params = &image.procs[p.index()].params;
    let mut args = pos;
    for (name, v) in named {
        let at = params
            .iter()
            .position(|d| image.string(d.name) == name.as_bytes())
            .ok_or_else(|| Trap::Runtime(format!("bad argument name: {name}")))?;
        if args.len() <= at {
            args.resize(at + 1, Value::Null);
        }
        args[at] = v.clone();
    }
    n.call_def(key, src, args)
}

// ---- /datum/system/atoms/proc/InitAtomInert(atom/A, bits, list/arguments, from_template) ----

mod iai {
    use super::*;
    pub const DATUM_FLAGS: FieldKey = FieldKey(0);
    pub const LOC: FieldKey = FieldKey(1);
    pub const TYPE: FieldKey = FieldKey(2);
    pub const GC: FieldKey = FieldKey(3);
    pub const SETUP_EARLY: FieldKey = FieldKey(4);
    pub const FLAGS: FieldKey = FieldKey(5);
    pub const BAD_INIT: FieldKey = FieldKey(6);
    pub const MAT_SUPPRESSED: FieldKey = FieldKey(7);
    pub const RX: FieldKey = FieldKey(8);
    pub const LEDGER: FieldKey = FieldKey(9);
    pub const NOTICE_TYPES: FieldKey = FieldKey(10);
    pub const HOOKS: FieldKey = FieldKey(11);
    pub const CREATED_ATOMS: FieldKey = FieldKey(12);
    pub const FIELDS: &[FieldDecl] = &[
        FieldDecl { ty: "/datum", var: "datum_flags", write: true },
        FieldDecl { ty: "/atom", var: "loc", write: false },
        FieldDecl { ty: "/datum", var: "type", write: false },
        FieldDecl { ty: "/datum", var: "gc_destroyed", write: false },
        FieldDecl { ty: "/datum/lifeform_plan", var: "setup_rows_early", write: false },
        FieldDecl { ty: "/atom", var: "flags", write: true },
        FieldDecl { ty: "/datum/system/atoms", var: "BadInitializeCalls", write: false },
        FieldDecl { ty: "/datum/system/atoms", var: "materialize_suppressed", write: false },
        FieldDecl { ty: "/datum", var: "rx", write: false },
        FieldDecl { ty: "/datum/rx_state", var: "containment_ledger", write: false },
        FieldDecl { ty: "/datum/rx_state", var: "notice_types", write: false },
        FieldDecl { ty: "/datum/rx_state", var: "hooks", write: false },
        FieldDecl { ty: "/datum/system/atoms", var: "created_atoms", write: true },
    ];
    pub const SETTLE_AIR: CallKey = CallKey(0);
    pub const TABLE_INITIALIZE: CallKey = CallKey(1);
    pub const MATERIALIZE: CallKey = CallKey(2);
    pub const GET_ALL_CONTENTS: CallKey = CallKey(3);
    pub const CALLS: &[&str] = &["settle_air", "table_initialize", "materialize", "get_all_contents"];
    pub const TURF: TypeKey = TypeKey(0);
    pub const MOVABLE: TypeKey = TypeKey(1);
    pub const TYPES: &[&str] = &["/turf", "/atom/movable"];
    pub const REPORT_CAUGHT: ProcKey = ProcKey(0);
    pub const CTOR_SETUP_ROWS: ProcKey = ProcKey(1);
    pub const CONSTRUCTION_BIRTH: ProcKey = ProcKey(2);
    pub const SPENT: ProcKey = ProcKey(3);
    pub const CTOR_MATERIALIZE_WORK: ProcKey = ProcKey(4);
    pub const NOTICE_HOOKS_LIVE_HEAR: ProcKey = ProcKey(5);
    pub const PUBLISH: ProcKey = ProcKey(6);
    pub const RANGE_WATCH_NOTIFY: ProcKey = ProcKey(7);
    pub const PROCS: &[&str] = &[
        "/proc/report_caught_exception",
        "/proc/ctor_setup_rows",
        "/proc/construction_birth",
        "/proc/spent",
        "/proc/ctor_materialize_work",
        "/proc/notice_hooks_live_hear",
        "/proc/publish_atom_after_successful_initialized_on",
        "/proc/range_watch_notify",
    ];
    pub const LIFEFORM_PLANS: GlobalKey = GlobalKey(0);
    pub const ATOM_INITIALIZING: GlobalKey = GlobalKey(1);
    pub const CTOR_PLAN_CURRENT: GlobalKey = GlobalKey(2);
    pub const ATOMS_INIT_OUTER: GlobalKey = GlobalKey(3);
    pub const BOOT_PHASE_ON: GlobalKey = GlobalKey(4);
    pub const NOTICE_UNHEARD: GlobalKey = GlobalKey(5);
    pub const RANGE_WATCH_COUNT: GlobalKey = GlobalKey(6);
    pub const GLOBALS: &[&str] =
        &["lifeform_plans", "atom_initializing", "ctor_plan_current", "atoms_init_outer", "boot_phase_on", "notice_unheard", "range_watch_count"];
}

pub const INIT_ATOM_INERT: Replacement = Replacement {
    name: "init_atom_inert",
    proc: "/datum/system/atoms/proc/InitAtomInert",
    covers: &[],
    kind: Kind::Effectful,
    fields: iai::FIELDS,
    calls: iai::CALLS,
    types: iai::TYPES,
    procs: iai::PROCS,
    globals: iai::GLOBALS,
    run: run_init_atom_inert,
};

/// `/datum/notice/atom_after_successful_initialized_on`, looked up once.
fn notice_type(n: &mut Native<'_>) -> Option<Value> {
    thread_local! { static T: std::cell::Cell<Option<u32>> = const { std::cell::Cell::new(None) }; }
    let t = match T.with(|c| c.get()) {
        Some(t) => rustydream_image::TypeId(t),
        None => {
            let t = n.vm().type_by_path(b"/datum/notice/atom_after_successful_initialized_on")?;
            T.with(|c| c.set(Some(t.0)));
            t
        }
    };
    Some(Value::Type { tag: 32, ty: t })
}

fn body_init_atom_inert(n: &mut Native<'_>, src: &Value, usr: &Value, a: &Args) -> Result<Value, Trap> {
    use iai::*;
    let atom = n.live(a.get(0).clone());
    let bits_v = a.get(1).clone();
    let arguments = a.get(2).clone();
    let from_template = a.get(3).clone();
    // The boot phase timers wrap table_initialize() in clock reads and a report row: the DM does that.
    if truthy(&n.global(BOOT_PHASE_ON)) {
        return fell(n, src, usr, a, "boot phase timers on");
    }
    let Some(bits_f) = num(&bits_v) else { return fell(n, src, usr, a, "plan bits not a number") };
    let bits = bits_f as i64 as u32;
    if !matches!(atom, Value::Obj(_)) || !matches!(arguments, Value::List(_)) {
        return fell(n, src, usr, a, "not an atom or no argument list");
    }
    // A.datum_flags |= DF_CONSTRUCTING
    aug_field(n, &atom, DATUM_FLAGS, AUG_BOR, Value::Num(32.0))?;
    // if(isturf(A.loc)) A.loc.settle_air()
    let loc = n.get(&atom, LOC)?;
    if n.is_a(&loc, TURF) {
        n.call(&loc, SETTLE_AIR, vec![])?;
    }
    // (UNIT_TESTS: start_tick = world.time; nothing here or in what it calls may sleep, so world.time cannot move.)
    if bits & 4 != 0 {
        // setup(early = TRUE) rows, each in a try.
        let ty = n.get(&atom, TYPE)?;
        let plans = n.global(LIFEFORM_PLANS);
        let plan = n.index(&plans, &ty)?;
        let rows = n.get(&plan, SETUP_EARLY)?;
        for handler in items(n, &rows)? {
            if let Err(e) = n.call_value(&atom, &handler, vec![]) {
                let Trap::Runtime(msg) = e else { return Err(e) };
                // catch(var/exception/early_error): report_caught_exception(early_error, "setup([handler], early = TRUE) on [A.type]")
                let ex = n.runtime_exception(&msg);
                let mut text = b"setup(".to_vec();
                text.extend(n.to_text(&handler));
                text.extend_from_slice(b", early = TRUE) on ");
                let ty = n.get(&atom, TYPE)?;
                text.extend(n.to_text(&ty));
                n.call_def(REPORT_CAUGHT, Value::Null, vec![ex, Value::bytes(&text)])?;
            }
            if qdeleted(n, &atom, GC)? {
                return Ok(Value::Num(1.0));
            }
        }
    }
    let outer_initializing = n.global(ATOM_INITIALIZING);
    let outer_plan = n.global(CTOR_PLAN_CURRENT);
    n.set_global(ATOM_INITIALIZING, atom.clone());
    n.set_global(CTOR_PLAN_CURRENT, bits_v.clone());
    if truthy(&outer_initializing) {
        aug_global(n, ATOMS_INIT_OUTER, AUG_ADD, outer_initializing.clone())?;
    }
    // BOOT_PHASE_BEGIN: boot_phase_on was read false above and nothing since could set it (a table_initialize() that does
    // sets it for its own END, which reads the local, still null).
    n.call(&atom, TABLE_INITIALIZE, vec![])?;
    n.set_global(ATOM_INITIALIZING, outer_initializing.clone());
    n.set_global(CTOR_PLAN_CURRENT, outer_plan);
    if truthy(&outer_initializing) {
        // GLOB.atoms_init_outer.len--
        if let Value::List(l) = n.global(ATOMS_INIT_OUTER) {
            if let Some(mut list) = n.lists().get_mut(l) {
                let len = list.len();
                list.truncate(len.saturating_sub(1));
            }
        } else {
            return Err(Trap::Runtime("Cannot modify null.len.".into()));
        }
    }
    let mut qdel = false;
    if bits & 2048 != 0 && !qdeleted(n, &atom, GC)? {
        let mapload = n.index(&arguments, &Value::Num(1.0))?;
        let hint = n.call_def(CTOR_SETUP_ROWS, Value::Null, vec![atom.clone(), mapload])?;
        if hint.dm_eq(&Value::Num(2.0)) {
            qdel = true;
        }
    }
    let atom_now = n.live(atom.clone());
    let flags = if atom_now.is_null() { Value::Null } else { n.get(&atom_now, DATUM_FLAGS)? };
    if atom_now.is_null() {
        return Err(Trap::Runtime("Cannot read null.datum_flags".into()));
    }
    if band(&flags, 64)? == 0 {
        aug_field(n, &atom, DATUM_FLAGS, AUG_BAND, Value::Num(16777183.0))?;
    } else {
        n.call_def(CONSTRUCTION_BIRTH, Value::Null, vec![atom.clone()])?;
    }
    if qdel {
        n.call_def(SPENT, Value::Null, vec![atom.clone()])?;
    }
    let atom = n.live(atom);
    if atom.is_null() {
        return Ok(Value::Num(1.0));
    }
    let aflags = n.get(&atom, FLAGS)?;
    if band(&aflags, 8388608)? == 0 {
        // BadInitializeCalls[A.type] |= BAD_INIT_DIDNT_INIT
        let bad = n.get(src, BAD_INIT)?;
        let ty = n.get(&atom, TYPE)?;
        let old = n.index(&bad, &ty)?;
        let new = n.augment(AUG_BOR, old, Value::Num(2.0))?;
        n.set_index(&bad, &ty, new)?;
        if qdel {
            return Ok(Value::Num(1.0));
        }
        return n.get(&atom, GC);
    }
    let suppressed = n.get(src, MAT_SUPPRESSED)?;
    if !truthy(&suppressed) && !qdel && !truthy(&n.get(&atom, GC)?) {
        let mut cheap = false;
        if n.is_a(&atom, TURF) {
            let rx = n.get(&atom, RX)?;
            let ledger = if rx.is_null() { Value::Null } else { n.get(&rx, LEDGER)? };
            if !truthy(&ledger) {
                let work = if bits & 4096 != 0 { Value::Num((bits & 8192) as f32) } else { n.call_def(CTOR_MATERIALIZE_WORK, Value::Null, vec![atom.clone(), bits_v.clone()])? };
                cheap = !truthy(&work);
            }
        }
        if cheap {
            aug_field(n, &atom, FLAGS, AUG_BOR, Value::Num(2097152.0))?;
        } else {
            n.call(&atom, MATERIALIZE, vec![])?;
        }
    }
    let location = n.get(&atom, LOC)?;
    if truthy(&location) {
        let location_rx = n.get(&location, RX)?;
        let unheard_by_type = n.global(NOTICE_UNHEARD);
        let lty = n.get(&location, TYPE)?;
        let unheard = n.index(&unheard_by_type, &lty)?;
        let notice = notice_type(n).ok_or_else(|| Trap::Runtime("no /datum/notice/atom_after_successful_initialized_on".into()))?;
        // !(unheard?[N] && (!rx || (!rx.notice_types && (!rx.hooks || !notice_hooks_live_hear(rx, N)))))
        let quiet = if unheard.is_null() {
            false
        } else if !truthy(&n.index(&unheard, &notice)?) {
            false
        } else if !truthy(&location_rx) {
            true
        } else if truthy(&n.get(&location_rx, NOTICE_TYPES)?) {
            false
        } else if !truthy(&n.get(&location_rx, HOOKS)?) {
            true
        } else {
            !truthy(&n.call_def(NOTICE_HOOKS_LIVE_HEAR, Value::Null, vec![location_rx.clone(), notice.clone()])?)
        };
        if !quiet {
            let mapload = n.index(&arguments, &Value::Num(1.0))?;
            call_def_named(n, PUBLISH, Value::Null, vec![location.clone()], &[("created", atom.clone()), ("mapload", mapload)])?;
        }
        if truthy(&n.global(RANGE_WATCH_COUNT)) && n.is_a(&location, TURF) {
            let mapload = n.index(&arguments, &Value::Num(1.0))?;
            n.call_def(RANGE_WATCH_NOTIFY, Value::Null, vec![location.clone(), Value::text("range_initialized"), atom.clone(), mapload])?;
        }
    }
    let created = n.get(src, CREATED_ATOMS)?;
    if truthy(&created) && truthy(&from_template) && n.is_a(&atom, MOVABLE) {
        let all = n.call(&atom, GET_ALL_CONTENTS, vec![])?;
        aug_field(n, src, CREATED_ATOMS, AUG_ADD, all)?;
    }
    native("init_atom_inert");
    let tn = type_name(n, &atom);
    STATS.with(|s| *s.borrow_mut().by_type.entry(tn).or_insert(0) += 1);
    if qdel {
        return Ok(Value::Num(1.0));
    }
    let atom = n.live(atom);
    if atom.is_null() {
        return Err(Trap::Runtime("Cannot read null.gc_destroyed".into()));
    }
    n.get(&atom, GC)
}

// ---- /turf/table_initialize() ----

/// `/turf/table_initialize()`: `..()` then `turf_instance_setup()`. Both are replaced; the DM frame between them is what this
/// takes away (one per turf the table path makes). The parent runs as the interpreter runs it (its own replacement or its DM),
/// and `turf_instance_setup()` is called by name, as the DM calls it.
mod tti {
    use super::*;
    pub const PARENT: ProcKey = ProcKey(0);
    pub const PROCS: &[&str] = &["/atom/proc/table_initialize"];
    pub const TURF_INSTANCE_SETUP: CallKey = CallKey(0);
    pub const CALLS: &[&str] = &["turf_instance_setup"];
}

pub const TURF_TABLE_INITIALIZE: Replacement = Replacement {
    name: "turf_table_initialize",
    proc: "/turf/table_initialize",
    covers: &[],
    kind: Kind::Effectful,
    fields: &[],
    calls: tti::CALLS,
    types: &[],
    procs: tti::PROCS,
    globals: &[],
    run: run_turf_table_initialize,
};

fn run_turf_table_initialize(n: &mut Native<'_>, src: &Value, usr: &Value, a: &Args) -> Result<Value, Trap> {
    guard(n, src, usr, a, body_turf_table_initialize)
}

fn body_turf_table_initialize(n: &mut Native<'_>, src: &Value, _usr: &Value, a: &Args) -> Result<Value, Trap> {
    // ..(): the parent with this call's arguments (none on the table path).
    n.call_def(tti::PARENT, src.clone(), a.vals.clone())?;
    let turf = n.live(src.clone());
    if turf.is_null() {
        return Err(Trap::Runtime("Cannot execute null.turf_instance_setup().".into()));
    }
    n.call(&turf, tti::TURF_INSTANCE_SETUP, vec![])?;
    native("turf_table_initialize");
    Ok(Value::Null)
}

// ---- /atom/proc/table_initialize() ----

mod ati {
    use super::*;
    pub const FLAGS: FieldKey = FieldKey(0);
    pub const FIELDS: &[FieldDecl] = &[FieldDecl { ty: "/atom", var: "flags", write: true }];
    pub const LIFECYCLE_DECLS_INIT: ProcKey = ProcKey(0);
    pub const CAPS_INIT: ProcKey = ProcKey(1);
    pub const PROCS: &[&str] = &["/proc/lifecycle_decls_init", "/proc/caps_init"];
    pub const CTOR_PLAN_CURRENT: GlobalKey = GlobalKey(0);
    pub const ATOM_INITIALIZING: GlobalKey = GlobalKey(1);
    pub const BOOT_PHASE_ON: GlobalKey = GlobalKey(2);
    pub const GLOBALS: &[&str] = &["ctor_plan_current", "atom_initializing", "boot_phase_on"];
}

pub const ATOM_TABLE_INITIALIZE: Replacement = Replacement {
    name: "atom_table_initialize",
    proc: "/atom/proc/table_initialize",
    covers: &[],
    kind: Kind::Effectful,
    fields: ati::FIELDS,
    calls: &[],
    types: &[],
    procs: ati::PROCS,
    globals: ati::GLOBALS,
    run: run_atom_table_initialize,
};

/// `CTOR_PLAN_FOR(D)`: the plan bits when `D` is the atom InitAtom() is initializing, else 0.
fn plan_for(n: &mut Native<'_>, d: &Value, current: GlobalKey, initializing: GlobalKey) -> Value {
    let cur = n.global(current);
    if truthy(&cur) && d.dm_eq(&n.global(initializing)) {
        cur
    } else {
        Value::Num(0.0)
    }
}

fn body_atom_table_initialize(n: &mut Native<'_>, src: &Value, usr: &Value, a: &Args) -> Result<Value, Trap> {
    use ati::*;
    if truthy(&n.global(BOOT_PHASE_ON)) {
        return fell(n, src, usr, a, "boot phase timers on");
    }
    aug_field(n, src, FLAGS, AUG_BOR, Value::Num(8388608.0))?;
    let plan = plan_for(n, src, CTOR_PLAN_CURRENT, ATOM_INITIALIZING);
    if !truthy(&plan) || band(&plan, 224)? != 0 {
        n.call_def(LIFECYCLE_DECLS_INIT, Value::Null, vec![src.clone(), Value::Num(1.0)])?;
    }
    n.call_def(CAPS_INIT, Value::Null, vec![src.clone(), Value::Num(1.0)])?;
    native("atom_table_initialize");
    Ok(Value::Null)
}

// ---- /proc/caps_init(atom/holder, mapload) ----

mod ci {
    use super::*;
    pub const TYPE: FieldKey = FieldKey(0);
    pub const ENGINE_HOOKS: FieldKey = FieldKey(1);
    pub const REFRESH_QUEUED: FieldKey = FieldKey(2);
    pub const FIELDS: &[FieldDecl] = &[
        FieldDecl { ty: "/datum", var: "type", write: false },
        FieldDecl { ty: "/datum/own_table", var: "engine_hooks", write: false },
        FieldDecl { ty: "/datum", var: "refresh_queued", write: true },
    ];
    pub const MISS: CallKey = CallKey(0);
    pub const LEGACY_HOLDER_INIT: CallKey = CallKey(1);
    pub const CALLS: &[&str] = &["miss", "legacy_holder_init"];
    pub const ENGINE_HOLDER_INIT: ProcKey = ProcKey(0);
    pub const TYPE_DERIVE_FLAGS: ProcKey = ProcKey(1);
    pub const TYPE_VERBS_ALWAYS: ProcKey = ProcKey(2);
    pub const VERB_STORE_REFRESH: ProcKey = ProcKey(3);
    pub const CAPS_OF: ProcKey = ProcKey(4);
    pub const CAP_JOIN_SYSTEMS: ProcKey = ProcKey(5);
    pub const REFRESH_GRANTED_VERBS: ProcKey = ProcKey(6);
    pub const DERIVED_ATTACH: ProcKey = ProcKey(7);
    pub const RX_TYPE_ENROLS: ProcKey = ProcKey(8);
    pub const RX_ENROL: ProcKey = ProcKey(9);
    pub const TYPE_LOOK_STAMPED: ProcKey = ProcKey(10);
    pub const BOOT_CREATED_HOLD: ProcKey = ProcKey(11);
    pub const REFRESH_MARK: ProcKey = ProcKey(12);
    pub const PROCS: &[&str] = &[
        "/proc/engine_holder_init",
        "/proc/type_derive_flags",
        "/proc/type_verbs_always",
        "/proc/verb_store_refresh",
        "/proc/caps_of",
        "/proc/cap_join_systems",
        "/proc/refresh_granted_verbs",
        "/proc/derived_attach",
        "/proc/rx_type_enrols",
        "/proc/rx_enrol",
        "/proc/type_look_stamped",
        "/proc/boot_created_hold",
        "/proc/refresh_mark",
    ];
    pub const CTOR_PLAN_CURRENT: GlobalKey = GlobalKey(0);
    pub const ATOM_INITIALIZING: GlobalKey = GlobalKey(1);
    pub const BOOT_PHASE_ON: GlobalKey = GlobalKey(2);
    pub const SCS_OWN_TABLE: GlobalKey = GlobalKey(3);
    pub const SC_OWN_TABLE: GlobalKey = GlobalKey(4);
    pub const TYPE_DERIVES_CACHE: GlobalKey = GlobalKey(5);
    pub const RX_ENROL_CACHE: GlobalKey = GlobalKey(6);
    pub const STAMP_SKIPPED: GlobalKey = GlobalKey(7);
    pub const GLOBALS: &[&str] = &[
        "ctor_plan_current",
        "atom_initializing",
        "boot_phase_on",
        "_scs_own_table",
        "_sc_own_table",
        "type_derives_cache",
        "rx_enrol_cache",
        "type_look_stamp_skipped",
    ];
}

pub const CAPS_INIT: Replacement = Replacement {
    name: "caps_init",
    proc: "/proc/caps_init",
    covers: &[],
    kind: Kind::Effectful,
    fields: ci::FIELDS,
    calls: ci::CALLS,
    types: &[],
    procs: ci::PROCS,
    globals: ci::GLOBALS,
    run: run_caps_init,
};

fn body_caps_init(n: &mut Native<'_>, src: &Value, usr: &Value, a: &Args) -> Result<Value, Trap> {
    use ci::*;
    if truthy(&n.global(BOOT_PHASE_ON)) {
        return fell(n, src, usr, a, "boot phase timers on");
    }
    let holder = n.live(a.get(0).clone());
    let mapload = a.get(1).clone();
    if holder.is_null() {
        return fell(n, src, usr, a, "no holder");
    }
    let ty = n.get(&holder, TYPE)?;
    let plan = plan_for(n, &holder, CTOR_PLAN_CURRENT, ATOM_INITIALIZING);
    if truthy(&plan) {
        if band(&plan, 256)? != 0 && band(&plan, 2048)? == 0 {
            n.call_def(ENGINE_HOLDER_INIT, Value::Null, vec![holder.clone(), mapload.clone()])?;
        }
    } else {
        // _CACHED_KEY_FAST(own_table, holder.type, holder)
        let store = n.global(SCS_OWN_TABLE);
        let mut own = n.index(&store, &ty)?;
        if !truthy(&own) {
            let cache = n.global(SC_OWN_TABLE);
            own = n.call(&cache, MISS, vec![ty.clone(), holder.clone()])?;
        }
        let hooks = n.get(&own, ENGINE_HOOKS)?;
        if band(&hooks, 2)? != 0 {
            n.call_def(ENGINE_HOLDER_INIT, Value::Null, vec![holder.clone(), mapload.clone()])?;
        }
    }
    let cache = n.global(TYPE_DERIVES_CACHE);
    let mut flags = n.index(&cache, &ty)?;
    if flags.is_null() {
        flags = n.call_def(TYPE_DERIVE_FLAGS, Value::Null, vec![holder.clone()])?;
    }
    if band(&flags, 16)? != 0 {
        let verbs = n.call_def(TYPE_VERBS_ALWAYS, Value::Null, vec![holder.clone()])?;
        n.call_def(VERB_STORE_REFRESH, Value::Null, vec![holder.clone(), verbs])?;
    }
    if band(&flags, 1)? != 0 {
        let caps = n.call_def(CAPS_OF, Value::Null, vec![holder.clone()])?;
        for c in items(n, &caps)? {
            let c = n.live(c);
            n.call(&c, LEGACY_HOLDER_INIT, vec![holder.clone(), mapload.clone()])?;
            n.call_def(CAP_JOIN_SYSTEMS, Value::Null, vec![holder.clone(), c])?;
        }
        n.call_def(REFRESH_GRANTED_VERBS, Value::Null, vec![holder.clone()])?;
    }
    if band(&flags, 32)? != 0 {
        n.call_def(DERIVED_ATTACH, Value::Null, vec![holder.clone()])?;
    }
    let mut enrols = if truthy(&plan) {
        Value::Num(band(&plan, 512)? as f32)
    } else {
        let c = n.global(RX_ENROL_CACHE);
        if c.is_null() { Value::Null } else { n.index(&c, &ty)? }
    };
    if enrols.is_null() {
        enrols = n.call_def(RX_TYPE_ENROLS, Value::Null, vec![holder.clone()])?;
    }
    if truthy(&enrols) {
        n.call_def(RX_ENROL, Value::Null, vec![holder.clone()])?;
    }
    native("caps_init");
    if !truthy(&flags) {
        return Ok(Value::Null);
    }
    if !truthy(&n.get(&holder, REFRESH_QUEUED)?) && truthy(&n.call_def(TYPE_LOOK_STAMPED, Value::Null, vec![holder.clone()])?) {
        aug_global(n, STAMP_SKIPPED, AUG_ADD, Value::Num(1.0))?;
        return Ok(Value::Null);
    }
    if !truthy(&n.get(&holder, REFRESH_QUEUED)?) && truthy(&n.call_def(BOOT_CREATED_HOLD, Value::Null, vec![holder.clone()])?) {
        return Ok(Value::Null);
    }
    let fresh = !truthy(&n.get(&holder, REFRESH_QUEUED)?);
    n.call_def(REFRESH_MARK, Value::Null, vec![holder.clone(), Value::Num(131070.0)])?;
    if fresh {
        aug_field(n, &holder, REFRESH_QUEUED, AUG_BOR, Value::Num(131072.0))?;
    }
    Ok(Value::Null)
}

// ---- /proc/type_look_stamped(datum/D) ----

mod tls {
    use super::*;
    pub const TYPE: FieldKey = FieldKey(0);
    pub const OPEN_TGUIS: FieldKey = FieldKey(1);
    pub const FIELDS: &[FieldDecl] = &[FieldDecl { ty: "/datum", var: "type", write: false }, FieldDecl { ty: "/datum", var: "open_tguis", write: false }];
    pub const ATOM: TypeKey = TypeKey(0);
    pub const LOOK_CACHE_KEY: ProcKey = ProcKey(0);
    pub const PROCS: &[&str] = &["/proc/look_cache_key"];
    pub const TYPE_LOOK_STAMP: GlobalKey = GlobalKey(0);
    pub const TYPE_DERIVES_CACHE: GlobalKey = GlobalKey(1);
    pub const TYPE_LOOK_STAMP_KEY: GlobalKey = GlobalKey(2);
    pub const GLOBALS: &[&str] = &["type_look_stamp", "type_derives_cache", "type_look_stamp_key"];
}

/// Effectful only through `look_cache_key()` (its per-type cache), which it calls as DM.
pub const TYPE_LOOK_STAMPED: Replacement = Replacement {
    name: "type_look_stamped",
    proc: "/proc/type_look_stamped",
    covers: &[],
    kind: Kind::Effectful,
    fields: tls::FIELDS,
    calls: &[],
    types: &["/atom"],
    procs: tls::PROCS,
    globals: tls::GLOBALS,
    run: run_type_look_stamped,
};

fn body_type_look_stamped(n: &mut Native<'_>, _src: &Value, _usr: &Value, a: &Args) -> Result<Value, Trap> {
    use tls::*;
    let d = n.live(a.get(0).clone());
    let ty = n.get(&d, TYPE)?;
    let stamps = n.global(TYPE_LOOK_STAMP);
    let stamp = n.index(&stamps, &ty)?;
    native("type_look_stamped");
    if !truthy(&stamp) {
        return Ok(Value::Num(0.0));
    }
    let tguis = n.get(&d, OPEN_TGUIS)?;
    let len = list_len(n, &tguis).ok_or_else(|| Trap::Runtime("length() of a non-list".into()))?;
    if len != 0 {
        return Ok(Value::Num(0.0));
    }
    let cache = n.global(TYPE_DERIVES_CACHE);
    let flags = n.index(&cache, &ty)?;
    if flags.is_null() || band(&flags, 8)? != 0 {
        return Ok(Value::Num(0.0));
    }
    let keys = n.global(TYPE_LOOK_STAMP_KEY);
    let sample = n.index(&keys, &ty)?;
    if truthy(&sample) && n.is_a(&d, ATOM) {
        let key = n.call_def(LOOK_CACHE_KEY, Value::Null, vec![d.clone(), Value::Num(0.0)])?;
        if !key.dm_eq(&sample) {
            return Ok(Value::Num(0.0));
        }
    }
    Ok(Value::Num(1.0))
}

// ---- /proc/boot_created_hold(atom/A) ----

mod bch {
    use super::*;
    pub const TYPE: FieldKey = FieldKey(0);
    pub const DATUM_FLAGS: FieldKey = FieldKey(1);
    pub const FIELDS: &[FieldDecl] = &[FieldDecl { ty: "/datum", var: "type", write: false }, FieldDecl { ty: "/datum", var: "datum_flags", write: true }];
    pub const FRAME_RUNNING: CallKey = CallKey(0);
    pub const CALLS: &[&str] = &["frame_running"];
    pub const MOB: TypeKey = TypeKey(0);
    pub const MATERIALIZATION_HOST: ProcKey = ProcKey(0);
    pub const PROCS: &[&str] = &["/proc/materialization_host"];
    pub const SETTLED: GlobalKey = GlobalKey(0);
    pub const TYPE_LOOK_STAMP: GlobalKey = GlobalKey(1);
    pub const SAMPLED: GlobalKey = GlobalKey(2);
    pub const BUCKETS: GlobalKey = GlobalKey(3);
    pub const HELD: GlobalKey = GlobalKey(4);
    pub const GLOBALS: &[&str] = &["boot_created_settled", "type_look_stamp", "boot_created_sampled", "boot_created_buckets", "boot_created_held"];
}

pub const BOOT_CREATED_HOLD: Replacement = Replacement {
    name: "boot_created_hold",
    proc: "/proc/boot_created_hold",
    covers: &[],
    kind: Kind::Effectful,
    fields: bch::FIELDS,
    calls: bch::CALLS,
    types: &["/mob"],
    procs: bch::PROCS,
    globals: bch::GLOBALS,
    run: run_boot_created_hold,
};

fn body_boot_created_hold(n: &mut Native<'_>, _src: &Value, _usr: &Value, a: &Args) -> Result<Value, Trap> {
    use bch::*;
    let atom = n.live(a.get(0).clone());
    native("boot_created_hold");
    if truthy(&n.global(SETTLED)) || n.is_a(&atom, MOB) {
        return Ok(Value::Num(0.0));
    }
    if n.builtin(OP_GET_STEP, &[atom.clone(), Value::Num(0.0)])?.is_null() {
        return Ok(Value::Num(0.0));
    }
    let host = n.call_def(MATERIALIZATION_HOST, Value::Null, vec![])?;
    if !truthy(&n.call(&host, FRAME_RUNNING, vec![])?) {
        return Ok(Value::Num(0.0));
    }
    let ty = n.get(&atom, TYPE)?;
    let stamps = n.global(TYPE_LOOK_STAMP);
    if !n.index(&stamps, &ty)?.is_null() {
        return Ok(Value::Num(0.0));
    }
    let sampled = n.global(SAMPLED);
    if !truthy(&n.index(&sampled, &ty)?) {
        n.set_index(&sampled, &ty, Value::Num(1.0))?;
        return Ok(Value::Num(0.0));
    }
    let buckets = n.global(BUCKETS);
    let mut bucket = n.index(&buckets, &ty)?;
    if !truthy(&bucket) {
        bucket = Value::List(n.lists().alloc_items(Vec::new()));
        n.set_index(&buckets, &ty, bucket.clone())?;
    }
    // bucket += A (a local: the list is edited in place)
    n.augment(AUG_ADD, bucket, atom.clone())?;
    aug_field(n, &atom, DATUM_FLAGS, AUG_BOR, Value::Num(128.0))?;
    aug_global(n, HELD, AUG_ADD, Value::Num(1.0))?;
    Ok(Value::Num(1.0))
}

// ---- /turf/proc/turf_instance_setup() ----

mod tis {
    use super::*;
    pub const CONTENTS: FieldKey = FieldKey(0);
    pub const LUMINOSITY: FieldKey = FieldKey(1);
    pub const OPACITY: FieldKey = FieldKey(2);
    pub const DIRECTIONAL_OPACITY: FieldKey = FieldKey(3);
    pub const MOVEMENT_COST: FieldKey = FieldKey(4);
    pub const PATH_WEIGHT: FieldKey = FieldKey(5);
    pub const Z: FieldKey = FieldKey(6);
    pub const FIELDS: &[FieldDecl] = &[
        FieldDecl { ty: "/atom", var: "contents", write: false },
        FieldDecl { ty: "/atom", var: "luminosity", write: false },
        FieldDecl { ty: "/atom", var: "opacity", write: false },
        FieldDecl { ty: "/turf", var: "directional_opacity", write: true },
        FieldDecl { ty: "/turf", var: "movement_cost", write: false },
        FieldDecl { ty: "/turf", var: "path_weight", write: true },
        FieldDecl { ty: "/atom", var: "z", write: false },
    ];
    pub const SET_LUMINOSITY: CallKey = CallKey(0);
    pub const IS_INITIALIZED: CallKey = CallKey(1);
    pub const HAS_DYNAMIC_LIGHTING: CallKey = CallKey(2);
    pub const CLIENT_GLOW_WHITE: CallKey = CallKey(3);
    pub const CLIENT_GLOW_WALL_SYNC: CallKey = CallKey(4);
    pub const MULTIZ_TURF_NEW: CallKey = CallKey(5);
    pub const CALLS: &[&str] = &["set_luminosity", "is_initialized", "has_dynamic_lighting", "client_glow_white", "client_glow_wall_sync", "multiz_turf_new"];
    pub const SIGHT_OPACITY_CHANGED: ProcKey = ProcKey(0);
    pub const ATOMS_BOOTING: ProcKey = ProcKey(1);
    pub const HAS_ABOVE: ProcKey = ProcKey(2);
    pub const HAS_BELOW: ProcKey = ProcKey(3);
    pub const PROCS: &[&str] = &["/proc/sight_opacity_changed", "/proc/atoms_booting", "/proc/HasAbove", "/proc/HasBelow"];
    pub const SS_LIGHTING: GlobalKey = GlobalKey(0);
    pub const GLOBALS: &[&str] = &["SSlighting"];
}

pub const TURF_INSTANCE_SETUP: Replacement = Replacement {
    name: "turf_instance_setup",
    proc: "/turf/proc/turf_instance_setup",
    covers: &[],
    kind: Kind::Effectful,
    fields: tis::FIELDS,
    calls: tis::CALLS,
    types: &[],
    procs: tis::PROCS,
    globals: tis::GLOBALS,
    run: run_turf_instance_setup,
};

fn body_turf_instance_setup(n: &mut Native<'_>, src: &Value, usr: &Value, a: &Args) -> Result<Value, Trap> {
    use tis::*;
    // Something on the turf: each is Entered() through the DM's loop over turf_contents_of_type().
    let contents = n.get(src, CONTENTS)?;
    match list_len(n, &contents) {
        Some(0) => {}
        Some(_) => return fell(n, src, usr, a, "turf has contents"),
        None => return fell(n, src, usr, a, "contents not a list"),
    }
    if !n.get(src, LUMINOSITY)?.dm_eq(&Value::Num(1.0)) {
        n.call(src, SET_LUMINOSITY, vec![Value::Num(1.0)])?;
    }
    let lighting = n.global(SS_LIGHTING);
    if truthy(&n.call(&lighting, IS_INITIALIZED, vec![])?) && !truthy(&n.call(src, HAS_DYNAMIC_LIGHTING, vec![])?) {
        n.call(src, CLIENT_GLOW_WHITE, vec![])?;
    }
    if truthy(&n.get(src, OPACITY)?) {
        n.set(src, DIRECTIONAL_OPACITY, Value::Num(15.0))?;
        n.call(src, CLIENT_GLOW_WALL_SYNC, vec![])?;
        n.call_def(SIGHT_OPACITY_CHANGED, Value::Null, vec![src.clone()])?;
    }
    let cost = n.get(src, MOVEMENT_COST)?;
    if truthy(&cost) && n.get(src, PATH_WEIGHT)?.dm_eq(&Value::Num(1.0)) {
        n.set(src, PATH_WEIGHT, cost)?;
    }
    native("turf_instance_setup");
    if truthy(&n.call_def(ATOMS_BOOTING, Value::Null, vec![])?) {
        return Ok(Value::Null);
    }
    let z = n.get(src, Z)?;
    if truthy(&n.call_def(HAS_ABOVE, Value::Null, vec![z.clone()])?) {
        let above = n.builtin(OP_GET_STEP, &[src.clone(), Value::Num(16.0)])?;
        if !above.is_null() {
            n.call(&above, MULTIZ_TURF_NEW, vec![src.clone(), Value::Num(32.0)])?;
        }
    }
    let z = n.get(src, Z)?;
    if truthy(&n.call_def(HAS_BELOW, Value::Null, vec![z])?) {
        let below = n.builtin(OP_GET_STEP, &[src.clone(), Value::Num(32.0)])?;
        if !below.is_null() {
            n.call(&below, MULTIZ_TURF_NEW, vec![src.clone(), Value::Num(16.0)])?;
        }
    }
    Ok(Value::Null)
}

// ---- /proc/ctor_setup_rows(atom/A, mapload) ----

mod csr {
    use super::*;
    pub const TYPE: FieldKey = FieldKey(0);
    pub const SETUP_ROWS_PLAIN: FieldKey = FieldKey(1);
    pub const GC: FieldKey = FieldKey(2);
    pub const FIELDS: &[FieldDecl] = &[
        FieldDecl { ty: "/datum", var: "type", write: false },
        FieldDecl { ty: "/datum/lifeform_plan", var: "setup_rows_plain", write: false },
        FieldDecl { ty: "/datum", var: "gc_destroyed", write: false },
    ];
    pub const LOG_WORLD: ProcKey = ProcKey(0);
    pub const STACK_TRACE: ProcKey = ProcKey(1);
    pub const PROCS: &[&str] = &["/proc/log_world", "/proc/_stack_trace"];
    pub const LIFEFORM_PLANS: GlobalKey = GlobalKey(0);
    pub const GLOBALS: &[&str] = &["lifeform_plans"];
}

pub const CTOR_SETUP_ROWS: Replacement = Replacement {
    name: "ctor_setup_rows",
    proc: "/proc/ctor_setup_rows",
    covers: &[],
    kind: Kind::Effectful,
    fields: csr::FIELDS,
    calls: &[],
    types: &[],
    procs: csr::PROCS,
    globals: csr::GLOBALS,
    run: run_ctor_setup_rows,
};

fn body_ctor_setup_rows(n: &mut Native<'_>, src: &Value, usr: &Value, a: &Args) -> Result<Value, Trap> {
    use csr::*;
    let atom = n.live(a.get(0).clone());
    let mapload = a.get(1).clone();
    let ty = n.get(&atom, TYPE)?;
    let plans = n.global(LIFEFORM_PLANS);
    let plan = n.index(&plans, &ty)?;
    let rows_v = n.get(&plan, SETUP_ROWS_PLAIN)?;
    let rows = items(n, &rows_v)?;
    // Read every row first: a name-prefix row (no handler) runs hascall() and a name write, left to the DM; so does a row
    // that is not a list.
    let mut plain = Vec::with_capacity(rows.len());
    for row in &rows {
        let Value::List(_) = row else { return fell(n, src, usr, a, "a setup row that is not a list") };
        let handler = n.index(row, &Value::Num(1.0))?;
        if !truthy(&handler) {
            return fell(n, src, usr, a, "a name_prefix setup row");
        }
        let with_mapload = truthy(&n.index(row, &Value::Num(3.0))?);
        plain.push((handler, with_mapload));
    }
    for (handler, with_mapload) in plain {
        if with_mapload {
            let hint = n.call_value(&atom, &handler, vec![mapload.clone()])?;
            if hint.dm_eq(&Value::Num(2.0)) {
                let mut text = b"setup(".to_vec();
                text.extend(n.to_text(&handler));
                text.extend_from_slice(b") on ");
                text.extend(n.to_text(&ty));
                text.extend_from_slice(b" returned INITIALIZE_HINT_QDEL (mapload=");
                text.push(if truthy(&mapload) { b'1' } else { b'0' });
                text.extend_from_slice(b"): the instance is discarded");
                n.call_def(LOG_WORLD, Value::Null, vec![Value::bytes(&text)])?;
                return Ok(Value::Num(2.0));
            }
            if !hint.is_null() && !hint.dm_eq(&Value::Num(0.0)) {
                let mut text = b"setup(".to_vec();
                text.extend(n.to_text(&handler));
                text.extend_from_slice(b") on ");
                text.extend(n.to_text(&ty));
                text.extend_from_slice(b" returned init hint ");
                text.extend(n.to_text(&hint));
                text.extend_from_slice(b"; only INITIALIZE_HINT_NORMAL and INITIALIZE_HINT_QDEL are supported there");
                n.call_def(STACK_TRACE, Value::Null, vec![Value::bytes(&text), Value::text("code/world/systems/atoms_init.dm"), Value::Num(319.0)])?;
            }
        } else {
            n.call_value(&atom, &handler, vec![])?;
        }
        if qdeleted(n, &atom, GC)? {
            native("ctor_setup_rows");
            return Ok(Value::Num(0.0));
        }
    }
    native("ctor_setup_rows");
    Ok(Value::Num(0.0))
}

// ---- /turf/open/proc/open_air_start(mapload) ----

mod oas {
    use super::*;
    pub const IMMUTABLE_ATMOS: FieldKey = FieldKey(0);
    pub const Z: FieldKey = FieldKey(1);
    pub const FIELDS: &[FieldDecl] = &[FieldDecl { ty: "/turf/open", var: "immutable_atmos", write: false }, FieldDecl { ty: "/atom", var: "z", write: false }];
    pub const REGISTER_OPEN_AIR: CallKey = CallKey(0);
    pub const CALLS: &[&str] = &["register_open_air"];
    pub const AIR_BULK_LEVELS: GlobalKey = GlobalKey(0);
    pub const GLOBALS: &[&str] = &["air_bulk_levels"];
}

pub const OPEN_AIR_START: Replacement = Replacement {
    name: "open_air_start",
    proc: "/turf/open/proc/open_air_start",
    covers: &[],
    kind: Kind::Effectful,
    fields: oas::FIELDS,
    calls: oas::CALLS,
    types: &[],
    procs: &[],
    globals: oas::GLOBALS,
    run: run_open_air_start,
};

fn body_open_air_start(n: &mut Native<'_>, src: &Value, usr: &Value, a: &Args) -> Result<Value, Trap> {
    use oas::*;
    let mapload = a.get(0).clone();
    // A turf made in play tells the heat-exchanging pipes on it whether they now lie on space: the DM's loop.
    if !truthy(&mapload) {
        return fell(n, src, usr, a, "not a map load");
    }
    native("open_air_start");
    if truthy(&n.get(src, IMMUTABLE_ATMOS)?) {
        let levels = n.global(AIR_BULK_LEVELS);
        let z = n.get(src, Z)?;
        let key = Value::bytes(&n.to_text(&z));
        if truthy(&n.index(&levels, &key)?) {
            return Ok(Value::Num(0.0));
        }
    }
    n.call(src, REGISTER_OPEN_AIR, vec![])?;
    Ok(Value::Num(0.0))
}

// ---- /turf/space/proc/space_appearance() ----

mod sa {
    use super::*;
    pub const KEEP_SPRITE: FieldKey = FieldKey(0);
    pub const EDGE: FieldKey = FieldKey(1);
    pub const FORCED_DIRS: FieldKey = FieldKey(2);
    pub const X: FieldKey = FieldKey(3);
    pub const Y: FieldKey = FieldKey(4);
    pub const Z: FieldKey = FieldKey(5);
    pub const APPEARANCE: FieldKey = FieldKey(6);
    pub const FIELDS: &[FieldDecl] = &[
        FieldDecl { ty: "/turf/space", var: "keep_sprite", write: false },
        FieldDecl { ty: "/turf/space", var: "edge", write: true },
        FieldDecl { ty: "/turf/space", var: "forced_dirs", write: false },
        FieldDecl { ty: "/atom", var: "x", write: false },
        FieldDecl { ty: "/atom", var: "y", write: false },
        FieldDecl { ty: "/atom", var: "z", write: false },
        FieldDecl { ty: "/atom", var: "appearance", write: true },
    ];
    pub const STARLIGHT_VALUE: CallKey = CallKey(0);
    pub const UPDATE_STARLIGHT: CallKey = CallKey(1);
    pub const READY: CallKey = CallKey(2);
    pub const MAPEDGE_APPEARANCE: CallKey = CallKey(3);
    pub const DUST_APPEARANCE_INDEX: CallKey = CallKey(4);
    pub const DUST_APPEARANCE: CallKey = CallKey(5);
    pub const CALLS: &[&str] = &["starlight_value", "update_starlight", "ready", "mapedge_appearance", "dust_appearance_index", "dust_appearance"];
    pub const SS_SKYBOX: GlobalKey = GlobalKey(0);
    pub const GLOBALS: &[&str] = &["SSskybox"];
}

pub const SPACE_APPEARANCE: Replacement = Replacement {
    name: "space_appearance",
    proc: "/turf/space/proc/space_appearance",
    covers: &[],
    kind: Kind::Effectful,
    fields: sa::FIELDS,
    calls: sa::CALLS,
    types: &[],
    procs: &[],
    globals: sa::GLOBALS,
    run: run_space_appearance,
};

fn eq(a: &Value, b: &Value) -> bool {
    a.dm_eq(b)
}

fn arith(a: &Value, what: &str) -> Result<f32, Trap> {
    num(a).ok_or_else(|| Trap::Runtime(format!("type mismatch: cannot do {what} with {}", a.kind_name())))
}

fn body_space_appearance(n: &mut Native<'_>, src: &Value, _usr: &Value, _a: &Args) -> Result<Value, Trap> {
    use sa::*;
    let sky = n.global(SS_SKYBOX);
    if truthy(&n.call(&sky, STARLIGHT_VALUE, vec![])?) {
        n.call(src, UPDATE_STARLIGHT, vec![])?;
    }
    if truthy(&n.get(src, KEEP_SPRITE)?) {
        native("space_appearance");
        return Ok(Value::Null);
    }
    let world = n.world();
    let max_x = n.get_named(&world, b"maxx")?;
    let max_y = n.get_named(&world, b"maxy")?;
    let mut edge = n.get(src, EDGE)?;
    let forced = n.get(src, FORCED_DIRS)?;
    let y = n.get(src, Y)?;
    if eq(&y, &max_y) || band(&forced, 1)? != 0 {
        edge = n.augment(AUG_BOR, edge, Value::Num(1.0))?;
    } else if eq(&n.get(src, Y)?, &Value::Num(1.0)) || band(&forced, 2)? != 0 {
        edge = n.augment(AUG_BOR, edge, Value::Num(2.0))?;
    }
    if eq(&n.get(src, X)?, &Value::Num(1.0)) || band(&forced, 8)? != 0 {
        edge = n.augment(AUG_BOR, edge, Value::Num(8.0))?;
    } else if eq(&n.get(src, X)?, &max_x) || band(&forced, 4)? != 0 {
        edge = n.augment(AUG_BOR, edge, Value::Num(4.0))?;
    }
    let sky = n.global(SS_SKYBOX);
    let sky = n.call(&sky, READY, vec![])?;
    if truthy(&edge) {
        n.set(src, EDGE, edge.clone())?;
        let key = Value::bytes(&n.to_text(&edge));
        let app = n.call(&sky, MAPEDGE_APPEARANCE, vec![key])?;
        n.set(src, APPEARANCE, app)?;
    } else {
        // ((x + y) ^ ~(x * y) + z) % 25, as the interpreter computes it (f32 sums and products, 24-bit bit operations).
        let x = arith(&n.get(src, X)?, "+")?;
        let yv = arith(&n.get(src, Y)?, "+")?;
        let sum = x + yv;
        let x = arith(&n.get(src, X)?, "*")?;
        let yv = arith(&n.get(src, Y)?, "*")?;
        let prod = x * yv;
        let not = (!(prod as i64) & 0xff_ffff) as f32;
        let z = arith(&n.get(src, Z)?, "+")?;
        let right = not + z;
        let xor = (((sum as i64) ^ (right as i64)) & 0xff_ffff) as f32;
        let dust = ((xor as i64) % 25) as f32;
        let index = n.call(&sky, DUST_APPEARANCE_INDEX, vec![])?;
        let len = list_len(n, &index).ok_or_else(|| Trap::Runtime("length() of a non-list".into()))?;
        if dust >= 0.0 && dust < len as f32 {
            let app = n.index(&index, &Value::Num(dust + 1.0))?;
            n.set(src, APPEARANCE, app)?;
        } else {
            let key = Value::bytes(&n.to_text(&Value::Num(dust)));
            let app = n.call(&sky, DUST_APPEARANCE, vec![key])?;
            n.set(src, APPEARANCE, app)?;
        }
    }
    native("space_appearance");
    Ok(Value::Null)
}

fn run_space_appearance(n: &mut Native<'_>, src: &Value, usr: &Value, a: &Args) -> Result<Value, Trap> {
    guard(n, src, usr, a, body_space_appearance)
}

fn run_init_atom_inert(n: &mut Native<'_>, src: &Value, usr: &Value, a: &Args) -> Result<Value, Trap> {
    guard(n, src, usr, a, body_init_atom_inert)
}

fn run_boot_created_hold(n: &mut Native<'_>, src: &Value, usr: &Value, a: &Args) -> Result<Value, Trap> {
    guard(n, src, usr, a, body_boot_created_hold)
}

fn run_turf_instance_setup(n: &mut Native<'_>, src: &Value, usr: &Value, a: &Args) -> Result<Value, Trap> {
    guard(n, src, usr, a, body_turf_instance_setup)
}

fn run_open_air_start(n: &mut Native<'_>, src: &Value, usr: &Value, a: &Args) -> Result<Value, Trap> {
    guard(n, src, usr, a, body_open_air_start)
}

fn run_ctor_setup_rows(n: &mut Native<'_>, src: &Value, usr: &Value, a: &Args) -> Result<Value, Trap> {
    guard(n, src, usr, a, body_ctor_setup_rows)
}

fn run_caps_init(n: &mut Native<'_>, src: &Value, usr: &Value, a: &Args) -> Result<Value, Trap> {
    guard(n, src, usr, a, body_caps_init)
}

fn run_atom_table_initialize(n: &mut Native<'_>, src: &Value, usr: &Value, a: &Args) -> Result<Value, Trap> {
    guard(n, src, usr, a, body_atom_table_initialize)
}

fn run_type_look_stamped(n: &mut Native<'_>, src: &Value, usr: &Value, a: &Args) -> Result<Value, Trap> {
    guard(n, src, usr, a, body_type_look_stamped)
}
