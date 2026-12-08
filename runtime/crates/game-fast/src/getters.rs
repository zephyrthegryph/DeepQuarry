//! Per-type and per-world answers the init path asks per atom (`runtime/docs/inert_init.md`, "Getters"): small DM procs that
//! read one variable and return it, each a replacement of its own DM proc. A call into DM costs a frame; these answer from the
//! variable directly. Each one that can do something else (build a value on first use, initialize a lazy system) runs its DM
//! for that case, counted by reason; the common case only reads.
//!
//! Generic: nothing is keyed on a turf or a type. Every DM caller of these procs gets the same answer the DM would give.

use rustydream_bvm::replace::{Args, FieldDecl, FieldKey, GlobalKey, Kind, Native, Replacement};
use rustydream_bvm::{Trap, Value};

use crate::inert_init::{fell, native};

fn truthy(v: &Value) -> bool {
    match v {
        Value::Null => false,
        Value::Num(x) => *x != 0.0,
        Value::Str(t) => !t.is_empty(),
        _ => true,
    }
}

const fn pure(
    name: &'static str,
    proc: &'static str,
    covers: &'static [&'static str],
    fields: &'static [FieldDecl],
    globals: &'static [&'static str],
    run: fn(&mut Native<'_>, &Value, &Value, &Args) -> Result<Value, Trap>,
) -> Replacement {
    Replacement { name, proc, covers, kind: Kind::Pure, fields, calls: &[], types: &[], procs: &[], globals, run }
}

const SYSTEM_INITIALIZED: &[FieldDecl] = &[FieldDecl { ty: "/datum/system", var: "initialized", write: false }];

/// `/datum/system/lighting/proc/is_initialized()`: `return initialized`.
pub const LIGHTING_IS_INITIALIZED: Replacement =
    pure("lighting_is_initialized", "/datum/system/lighting/proc/is_initialized", &[], SYSTEM_INITIALIZED, &[], run_is_initialized);

fn run_is_initialized(n: &mut Native<'_>, src: &Value, _usr: &Value, _a: &Args) -> Result<Value, Trap> {
    let v = n.get(src, FieldKey(0))?;
    native("lighting_is_initialized");
    Ok(v)
}

/// `/datum/system/proc/ready()`: the system when it is initialized; the first call (it initializes) runs the DM.
pub const SYSTEM_READY: Replacement = pure("system_ready", "/datum/system/proc/ready", &[], SYSTEM_INITIALIZED, &[], run_system_ready);

fn run_system_ready(n: &mut Native<'_>, src: &Value, usr: &Value, a: &Args) -> Result<Value, Trap> {
    if !truthy(&n.get(src, FieldKey(0))?) {
        return fell(n, src, usr, a, "not initialized yet");
    }
    native("system_ready");
    Ok(src.clone())
}

/// `/datum/system/skybox/ready()`: `return ..()`, the parent's answer inlined (the parent is covered).
pub const SKYBOX_READY: Replacement =
    pure("skybox_ready", "/datum/system/skybox/ready", &["/datum/system/proc/ready"], SYSTEM_INITIALIZED, &[], run_skybox_ready);

fn run_skybox_ready(n: &mut Native<'_>, src: &Value, usr: &Value, a: &Args) -> Result<Value, Trap> {
    if !truthy(&n.get(src, FieldKey(0))?) {
        return fell(n, src, usr, a, "not initialized yet");
    }
    native("skybox_ready");
    Ok(src.clone())
}

/// `/datum/system/skybox/proc/starlight_value()`: the kept config value; the first call (it reads the config) runs the DM.
pub const STARLIGHT_VALUE: Replacement = pure(
    "starlight_value",
    "/datum/system/skybox/proc/starlight_value",
    &[],
    &[FieldDecl { ty: "/datum/system/skybox", var: "starlight", write: false }],
    &[],
    run_starlight_value,
);

fn run_starlight_value(n: &mut Native<'_>, src: &Value, usr: &Value, a: &Args) -> Result<Value, Trap> {
    let v = n.get(src, FieldKey(0))?;
    if matches!(v, Value::Null) {
        return fell(n, src, usr, a, "not read from the config yet");
    }
    native("starlight_value");
    Ok(v)
}

/// `/datum/system/skybox/proc/dust_appearance_index()`: the static `dust_by_index` list.
pub const DUST_APPEARANCE_INDEX: Replacement =
    pure("dust_appearance_index", "/datum/system/skybox/proc/dust_appearance_index", &[], &[], &["dust_by_index"], run_dust_index);

fn run_dust_index(n: &mut Native<'_>, _src: &Value, _usr: &Value, _a: &Args) -> Result<Value, Trap> {
    let v = n.global(GlobalKey(0));
    native("dust_appearance_index");
    Ok(v)
}

/// `/datum/system/skybox/proc/mapedge_appearance(key)`: `mapedge_cache[key]`, the interpreter's own index.
pub const MAPEDGE_APPEARANCE: Replacement =
    pure("mapedge_appearance", "/datum/system/skybox/proc/mapedge_appearance", &[], &[], &["mapedge_cache"], run_mapedge);

fn run_mapedge(n: &mut Native<'_>, _src: &Value, _usr: &Value, a: &Args) -> Result<Value, Trap> {
    let cache = n.global(GlobalKey(0));
    let v = n.index(&cache, a.get(0))?;
    native("mapedge_appearance");
    Ok(v)
}

/// `/proc/atoms_booting()`: `SSatoms?.booting`.
pub const ATOMS_BOOTING: Replacement = pure(
    "atoms_booting",
    "/proc/atoms_booting",
    &[],
    &[FieldDecl { ty: "/datum/system/atoms", var: "booting", write: false }],
    &["SSatoms"],
    run_atoms_booting,
);

fn run_atoms_booting(n: &mut Native<'_>, _src: &Value, _usr: &Value, _a: &Args) -> Result<Value, Trap> {
    let ss = n.global(GlobalKey(0));
    let v = if matches!(ss, Value::Null) { Value::Null } else { n.get(&ss, FieldKey(0))? };
    native("atoms_booting");
    Ok(v)
}

/// `/proc/materialization_host()`: the global host; the first call (it makes one) runs the DM.
pub const MATERIALIZATION_HOST: Replacement =
    pure("materialization_host", "/proc/materialization_host", &[], &[], &["materialization_host"], run_materialization_host);

fn run_materialization_host(n: &mut Native<'_>, src: &Value, usr: &Value, a: &Args) -> Result<Value, Trap> {
    let v = n.global(GlobalKey(0));
    if !truthy(&v) {
        return fell(n, src, usr, a, "no host yet");
    }
    native("materialization_host");
    Ok(v)
}

/// `/datum/materialization_host/frame_running()` (the library's override, `code/library/materialization/host.dm`):
/// `!isnull(SSatoms?.active_batch)`. The table path asks it per atom.
pub const FRAME_RUNNING: Replacement = pure(
    "frame_running",
    "/datum/materialization_host/frame_running",
    &[],
    &[FieldDecl { ty: "/datum/system/atoms", var: "active_batch", write: false }],
    &["SSatoms"],
    run_frame_running,
);

fn run_frame_running(n: &mut Native<'_>, _src: &Value, _usr: &Value, _a: &Args) -> Result<Value, Trap> {
    let ss = n.global(GlobalKey(0));
    let batch = if matches!(ss, Value::Null) { Value::Null } else { n.get(&ss, FieldKey(0))? };
    native("frame_running");
    Ok(Value::bool(!batch.is_null()))
}
