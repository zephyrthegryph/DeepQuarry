//! `look_cache_key()` in Rust (`runtime/docs/inert_init.md`, "C2"): the appearance cache's key of an atom's next draw, the type
//! and every var its draw reads, as text. The boot keys every atom that `boot_created_release()` settles and every draw it runs.
//!
//! The DM (`code/engine/present/look_cache.dm`) reads the type's var names from the `look_cache_vars_of` shared cache. A test
//! build reads it through `guarded()`, which counts the lookup (`guard_lookups`) and checks the stored list against the
//! snapshot taken when it was built; the Rust does the same, and the check is a comparison it makes before anything is written.
//! A production build reads the store inline (`CACHED_FAST`: no count, no check), and so does the Rust there
//! (`Native::unit_test_build`); the lock holds the body of each build.
//!
//! Each part is the DM's `look_key_part()`: null `_`, a number or a path as text, a text `t<text>` and a file `f<name>`, with
//! `\` and `|` escaped (`look_key_escape()`) where the DM escapes them. The parts are joined with `|` as `jointext()` joins them.
//!
//! Anything else runs the DM, before anything is written: the cache not resolved or not built for the type (its builder runs),
//! a stored list that differs from its snapshot (the DM's check reports it), a holder with activations (the grant check), a
//! var holding a value the key cannot name.

use rustydream_bvm::replace::{Args, FieldDecl, FieldKey, GlobalKey, Kind, Native, Replacement};
use rustydream_bvm::{Trap, Value};

use crate::inert_init::{fell, guard, native};

pub const LOOK_CACHE_KEY: Replacement = Replacement {
    name: "look_cache_key",
    proc: "/proc/look_cache_key",
    covers: &[
        "/proc/look_key_part",
        "/proc/look_key_escape",
        "/proc/look_cache_granted",
        "/proc/capability_data",
        "/proc/capability_runtime_peek",
        "/datum/shared_cache/proc/guarded",
        "/datum/shared_cache/proc/verify",
        "/proc/shared_cache_snapshot_matches",
    ],
    kind: Kind::Effectful,
    fields: lk::FIELDS,
    calls: &[],
    types: &[],
    procs: &[],
    globals: lk::GLOBALS,
    run: run_look_cache_key,
};

mod lk {
    use super::*;
    pub const TYPE: FieldKey = FieldKey(0);
    pub const RX: FieldKey = FieldKey(1);
    pub const UID: FieldKey = FieldKey(2);
    pub const ACTIVATIONS: FieldKey = FieldKey(3);
    pub const LOOK_SET_BITS: FieldKey = FieldKey(4);
    pub const DATA: FieldKey = FieldKey(5);
    pub const STORE: FieldKey = FieldKey(6);
    pub const GUARD_LOOKUPS: FieldKey = FieldKey(7);
    pub const ICON: FieldKey = FieldKey(8);
    pub const ICON_STATE: FieldKey = FieldKey(9);
    pub const COLOR: FieldKey = FieldKey(10);
    pub const ALPHA: FieldKey = FieldKey(11);
    pub const DIR: FieldKey = FieldKey(12);
    pub const PLANE: FieldKey = FieldKey(13);
    pub const LAYER: FieldKey = FieldKey(14);
    pub const INVISIBILITY: FieldKey = FieldKey(15);
    pub const PIXEL_X: FieldKey = FieldKey(16);
    pub const PIXEL_Y: FieldKey = FieldKey(17);
    pub const FIELDS: &[FieldDecl] = &[
        FieldDecl { ty: "/datum", var: "type", write: false },
        FieldDecl { ty: "/datum", var: "rx", write: false },
        FieldDecl { ty: "/datum", var: "shared_cache_uid", write: false },
        FieldDecl { ty: "/datum/rx_state", var: "activations", write: false },
        FieldDecl { ty: "/datum/rx_state", var: "look_set_bits", write: false },
        FieldDecl { ty: "/datum/capability_runtime", var: "data", write: false },
        FieldDecl { ty: "/datum/shared_cache", var: "store", write: false },
        FieldDecl { ty: "/datum/shared_cache", var: "guard_lookups", write: true },
        FieldDecl { ty: "/atom", var: "icon", write: false },
        FieldDecl { ty: "/atom", var: "icon_state", write: false },
        FieldDecl { ty: "/atom", var: "color", write: false },
        FieldDecl { ty: "/atom", var: "alpha", write: false },
        FieldDecl { ty: "/atom", var: "dir", write: false },
        FieldDecl { ty: "/atom", var: "plane", write: false },
        FieldDecl { ty: "/atom", var: "layer", write: false },
        FieldDecl { ty: "/atom", var: "invisibility", write: false },
        FieldDecl { ty: "/atom", var: "pixel_x", write: false },
        FieldDecl { ty: "/atom", var: "pixel_y", write: false },
    ];
    pub const LOOK_CACHE_ON: GlobalKey = GlobalKey(0);
    pub const CACHE: GlobalKey = GlobalKey(1);
    pub const RUNTIME_RECORDS: GlobalKey = GlobalKey(2);
    pub const GLOBALS: &[&str] = &["look_cache_on", "_sc_look_cache_vars_of", "capability_runtime_records"];
}

/// `LOOK_SET_*` (`code/defines/engine/look_bits.dm`): a base var a look has set is the draw's own output, keyed `~`.
const LOOK_SET_ICON: u32 = 1 << 0;
const LOOK_SET_ICON_STATE: u32 = 1 << 1;
const LOOK_SET_COLOR: u32 = 1 << 2;
const LOOK_SET_ALPHA: u32 = 1 << 3;
const LOOK_SET_DIR: u32 = 1 << 5;
const LOOK_SET_PLANE: u32 = 1 << 6;
const LOOK_SET_LAYER: u32 = 1 << 7;
const LOOK_SET_OFFSET: u32 = 1 << 9;
const LOOK_SET_INVISIBILITY: u32 = 1 << 10;

fn truthy(v: &Value) -> bool {
    v.truthy()
}

fn run_look_cache_key(n: &mut Native<'_>, src: &Value, usr: &Value, a: &Args) -> Result<Value, Trap> {
    guard(n, src, usr, a, body_look_cache_key)
}

/// `look_key_escape()`: `\` to `\\`, then `|` to `\!`.
fn escape(t: &[u8], out: &mut Vec<u8>) {
    for &c in t {
        match c {
            b'\\' => out.extend_from_slice(b"\\\\"),
            b'|' => out.extend_from_slice(b"\\!"),
            _ => out.push(c),
        }
    }
}

/// `look_key_part(v)`, or None for a value the DM part would not make the same way here (the caller runs the DM).
fn key_part(n: &mut Native<'_>, v: &Value) -> Option<Vec<u8>> {
    match v {
        Value::Null => Some(b"_".to_vec()),
        Value::Str(t) => {
            let mut out = Vec::with_capacity(t.len() + 1);
            out.push(b't');
            if t.iter().any(|&c| c == b'|' || c == b'\\') {
                escape(t, &mut out);
            } else {
                out.extend_from_slice(t);
            }
            Some(out)
        }
        Value::Res(_) => {
            let name = n.to_text(v);
            let mut out = Vec::with_capacity(name.len() + 1);
            out.push(b'f');
            escape(&name, &mut out);
            Some(out)
        }
        Value::Num(_) | Value::Type { .. } => Some(n.to_text(v)),
        _ => None,
    }
}

/// A var of the holder that the key reads: null, a number, text, a path or a named file (the DM's test in the names loop).
fn keyable(n: &mut Native<'_>, v: &Value) -> Option<bool> {
    Some(match v {
        Value::Null | Value::Num(_) | Value::Str(_) | Value::Type { .. } => true,
        Value::Res(_) => !n.to_text(v).is_empty(),
        Value::Obj(_) | Value::List(_) => false,
        // A primitive or proc path, an instance token: ispath() and its key text are not modelled here.
        _ => return None,
    })
}

/// A base var joined as a number by `jointext()` (`parts += A.alpha`): its text as `jointext()` writes it.
fn joined(n: &mut Native<'_>, v: &Value) -> Option<Vec<u8>> {
    match v {
        Value::Null | Value::Num(_) | Value::Str(_) => Some(n.to_text(v)),
        _ => None,
    }
}

fn bits(v: &Value) -> Option<u32> {
    match v {
        Value::Null => Some(0),
        Value::Num(x) if x.is_finite() => Some(*x as i64 as u32),
        _ => None,
    }
}

fn body_look_cache_key(n: &mut Native<'_>, src: &Value, usr: &Value, a: &Args) -> Result<Value, Trap> {
    use lk::*;
    let atom = n.live(a.get(0).clone());
    let base = match a.get(1) {
        Value::Null if !a.given(1) => true,
        v => truthy(v),
    };
    if !truthy(&n.global(LOOK_CACHE_ON)) {
        native("look_cache_key");
        return Ok(Value::Null);
    }
    if !matches!(atom, Value::Obj(_)) {
        return fell(n, src, usr, a, "not an atom");
    }
    // CACHED_KEY(look_cache_vars_of, A.type, A): the test build's guarded().
    let cache = n.global(CACHE);
    if !matches!(cache, Value::Obj(_)) {
        return fell(n, src, usr, a, "no look_cache_vars_of cache");
    }
    let store = n.get(&cache, STORE)?;
    if !matches!(store, Value::List(_)) {
        return fell(n, src, usr, a, "cache store not resolved");
    }
    let ty = n.get(&atom, TYPE)?;
    if !matches!(ty, Value::Type { .. }) {
        return fell(n, src, usr, a, "type not a path");
    }
    let names = n.index(&store, &ty)?;
    if !truthy(&names) {
        return fell(n, src, usr, a, "type not in the cache yet");
    }
    let mut name_items: Option<Vec<Value>> = None;
    if let Value::List(l) = names {
        let (items, plain) = match n.lists().get(l) {
            Some(list) => (list.items.clone(), list.assoc.is_none() && !list.alist),
            None => return fell(n, src, usr, a, "names list freed"),
        };
        if !plain {
            return fell(n, src, usr, a, "names list with associations");
        }
        // verify() (the unit-test build's guarded() only): the stored list against its snapshot (a plain list of texts: list(copy, null)).
        // `snapshots` is declared in the test build only (code/tests/engine/test_only_defs.dm): read by name, not as a FieldDecl.
        let snaps = if n.unit_test_build() { n.get_named(&cache, b"snapshots")? } else { Value::Null };
        let snap = if snaps.is_null() { Value::Null } else { n.index(&snaps, &ty)? };
        if truthy(&snap) {
            let Value::List(sl) = snap else { return fell(n, src, usr, a, "snapshot not a list") };
            let parts = n.lists().get(sl).map(|x| x.items.clone()).unwrap_or_default();
            let (Some(Value::List(copy)), nested) = (parts.first().cloned(), parts.get(1).cloned()) else {
                return fell(n, src, usr, a, "snapshot shape");
            };
            let nested_empty = match nested {
                None | Some(Value::Null) => true,
                Some(Value::List(x)) => n.lists().get(x).is_some_and(|x| x.len() == 0),
                _ => false,
            };
            let same = match n.lists().get(copy) {
                Some(c) => c.assoc.is_none() && !c.alist && c.items.len() == items.len()
                    && c.items.iter().zip(items.iter()).all(|(x, y)| matches!((x, y), (Value::Str(p), Value::Str(q)) if p == q)),
                None => false,
            };
            if !nested_empty || !same {
                return fell(n, src, usr, a, "names list differs from its snapshot");
            }
        }
        name_items = Some(items);
    }
    let Some(names) = name_items else {
        // LOOK_CACHE_NEVER: guarded() counted the lookup.
        aug_lookups(n, &cache)?;
        native("look_cache_key");
        return Ok(Value::Null);
    };
    // capability_data(A)?[/datum/cap_engine_state]
    let uid = n.get(&atom, UID)?;
    if truthy(&uid) {
        let records = n.global(RUNTIME_RECORDS);
        let runtime = if records.is_null() { Value::Null } else { n.index(&records, &uid)? };
        if truthy(&runtime) {
            let data = n.get(&runtime, DATA)?;
            if truthy(&data) {
                return fell(n, src, usr, a, "capability data");
            }
        }
    }
    let rx = n.get(&atom, RX)?;
    let (activations, was) = if rx.is_null() { (Value::Null, Value::Null) } else { (n.get(&rx, ACTIVATIONS)?, n.get(&rx, LOOK_SET_BITS)?) };
    match &activations {
        Value::Null => {}
        Value::List(l) if n.lists().get(*l).is_some_and(|x| x.len() == 0) => {}
        _ => return fell(n, src, usr, a, "activations (the grant check)"),
    }
    let mut out = n.to_text(&ty);
    for name in &names {
        let Value::Str(t) = name else { return fell(n, src, usr, a, "a var name not text") };
        let v = n.get_named(&atom, t)?;
        match keyable(n, &v) {
            Some(true) => {}
            Some(false) => {
                aug_lookups(n, &cache)?;
                native("look_cache_key");
                return Ok(Value::Null);
            }
            None => return fell(n, src, usr, a, "a var value the key does not model"),
        }
        let Some(p) = key_part(n, &v) else { return fell(n, src, usr, a, "a var value the key does not model") };
        out.push(b'|');
        out.extend_from_slice(&p);
    }
    if !base {
        aug_lookups(n, &cache)?;
        native("look_cache_key");
        return Ok(Value::bytes(&out));
    }
    // isnull(A.icon) || istext(A.icon) || (isfile(A.icon) && length("[A.icon]")): a number or a path is no icon either.
    let icon = n.get(&atom, ICON)?;
    let icon_ok = match &icon {
        Value::Null | Value::Str(_) => true,
        Value::Res(_) => !n.to_text(&icon).is_empty(),
        _ => false,
    };
    if !icon_ok {
        aug_lookups(n, &cache)?;
        native("look_cache_key");
        return Ok(Value::Null);
    }
    let Some(was) = bits(&was) else { return fell(n, src, usr, a, "look_set_bits not a number") };
    let mut parts: Vec<Vec<u8>> = Vec::with_capacity(9);
    let tilde = || b"~".to_vec();
    macro_rules! part {
        ($bit:expr, $make:expr) => {
            if was & $bit != 0 {
                parts.push(tilde());
            } else {
                match $make {
                    Some(p) => parts.push(p),
                    None => return fell(n, src, usr, a, "a base var the key does not model"),
                }
            }
        };
    }
    part!(LOOK_SET_ICON, key_part(n, &icon));
    let v = n.get(&atom, ICON_STATE)?;
    part!(LOOK_SET_ICON_STATE, key_part(n, &v));
    let v = n.get(&atom, COLOR)?;
    part!(LOOK_SET_COLOR, key_part(n, &v));
    let v = n.get(&atom, ALPHA)?;
    part!(LOOK_SET_ALPHA, joined(n, &v));
    let v = n.get(&atom, DIR)?;
    part!(LOOK_SET_DIR, joined(n, &v));
    let v = n.get(&atom, PLANE)?;
    part!(LOOK_SET_PLANE, joined(n, &v));
    let v = n.get(&atom, LAYER)?;
    part!(LOOK_SET_LAYER, joined(n, &v));
    let v = n.get(&atom, INVISIBILITY)?;
    part!(LOOK_SET_INVISIBILITY, joined(n, &v));
    if was & LOOK_SET_OFFSET != 0 {
        parts.push(tilde());
    } else {
        let x = n.get(&atom, PIXEL_X)?;
        let y = n.get(&atom, PIXEL_Y)?;
        let mut p = n.to_text(&x);
        p.push(b',');
        p.extend_from_slice(&n.to_text(&y));
        parts.push(p);
    }
    for p in parts {
        out.push(b'|');
        out.extend_from_slice(&p);
    }
    aug_lookups(n, &cache)?;
    native("look_cache_key");
    Ok(Value::bytes(&out))
}

/// guarded()'s `guard_lookups++`: the unit-test build's `CACHED_KEY` only. A production build's `CACHED_KEY` is the inline
/// `_scs_look_cache_vars_of[A.type] || _sc_look_cache_vars_of.miss(A.type, A)`, which counts nothing (the lock holds both bodies
/// of `look_cache_key`: `body@test`, `body@production`; `guarded`, `verify` and `shared_cache_snapshot_matches` are test-only).
fn aug_lookups(n: &mut Native<'_>, cache: &Value) -> Result<(), Trap> {
    if !n.unit_test_build() {
        return Ok(());
    }
    let old = n.get(cache, lk::GUARD_LOOKUPS)?;
    let new = n.augment(crate::inert_init::AUG_ADD, old, Value::Num(1.0))?;
    n.set(cache, lk::GUARD_LOOKUPS, new)
}
