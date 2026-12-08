//! `sortTim()` in Rust for the two comparators the boot sorts with (`runtime/docs/inert_init.md`, "B4"), from the first item to
//! the last: numbers by `cmp_numeric_asc` (`a - b`; each type table's op clash pairs, `op_clash_candidates()`,
//! `code/engine/parts/plan.dm`) and texts by `cmp_text_asc` (`sorttext(b, a)`). The DM TimSort makes a DM comparator call per
//! comparison; that was nearly all the time of the procs that sort. Two more comparators the boot sorts by (2026-12-08):
//! `cmp_type_text_asc` (`cmp_text_asc("[a]", "[b]")`: type paths by their text, `xform_build()`'s declaring types) and
//! `cmp_xform_asc` (by `priority`, then `order`: the compiled transformation rules).
//!
//! The DM leaves state behind, and the Rust leaves the same:
//! - the list is sorted in place (a stable sort: the order of a consistent comparator is unique; `a - b` of two finite
//!   numbers is 0 only when they are equal, and `sorttext()` is a total order on lowercased bytes);
//! - `GLOB.sortInstance` keeps `L` (the list), `cmp`, `associative`;
//! - its `runBases`/`runLens` lists are emptied, then for 32 items or more (the merging path) hold the one run left after
//!   `mergeForceCollapse()`: `runBases = list(1)`, `runLens = list(n)`; that path also resets `minGallop` to `MIN_GALLOP` (7).
//!
//! Anything else (another comparator, `associative`, a sub-range, a value that is not a finite number, an association, an
//! `alist`, no `GLOB.sortInstance`) runs the DM. The covered bodies pin every proc of the DM sort: an edit to any of them
//! makes the entry stale.

use rustydream_bvm::replace::{Args, FieldDecl, FieldKey, GlobalKey, Kind, Native, ProcKey, Replacement, TypeKey};
use rustydream_bvm::{Trap, Value};

use crate::inert_init::{fell, guard, native};

pub const SORT_TIM: Replacement = Replacement {
    name: "sort_tim",
    proc: "/proc/sortTim",
    covers: &[
        "/proc/cmp_numeric_asc",
        "/proc/cmp_text_asc",
        "/proc/cmp_type_text_asc",
        "/proc/cmp_xform_asc",
        "/datum/sort_instance/proc/timSort",
        "/datum/sort_instance/proc/binarySort",
        "/datum/sort_instance/proc/countRunAndMakeAscending",
        "/datum/sort_instance/proc/minRunLength",
        "/datum/sort_instance/proc/mergeCollapse",
        "/datum/sort_instance/proc/mergeForceCollapse",
        "/datum/sort_instance/proc/mergeAt",
        "/datum/sort_instance/proc/gallopLeft",
        "/datum/sort_instance/proc/gallopRight",
        "/datum/sort_instance/proc/mergeLo",
        "/datum/sort_instance/proc/mergeHi",
    ],
    kind: Kind::Effectful,
    fields: st::FIELDS,
    calls: &[],
    types: st::TYPES,
    procs: st::PROCS,
    globals: st::GLOBALS,
    run: run_sort_tim,
};

mod st {
    use super::*;
    pub const FIELDS: &[FieldDecl] = &[
        FieldDecl { ty: "/datum/sort_instance", var: "L", write: true },
        FieldDecl { ty: "/datum/sort_instance", var: "cmp", write: true },
        FieldDecl { ty: "/datum/sort_instance", var: "associative", write: true },
        FieldDecl { ty: "/datum/sort_instance", var: "minGallop", write: true },
        FieldDecl { ty: "/datum/sort_instance", var: "runBases", write: false },
        FieldDecl { ty: "/datum/sort_instance", var: "runLens", write: false },
        FieldDecl { ty: "/datum/xform", var: "priority", write: false },
        FieldDecl { ty: "/datum/xform", var: "order", write: false },
    ];
    pub const L: FieldKey = FieldKey(0);
    pub const CMP: FieldKey = FieldKey(1);
    pub const ASSOCIATIVE: FieldKey = FieldKey(2);
    pub const MIN_GALLOP: FieldKey = FieldKey(3);
    pub const RUN_BASES: FieldKey = FieldKey(4);
    pub const RUN_LENS: FieldKey = FieldKey(5);
    pub const XFORM_PRIORITY: FieldKey = FieldKey(6);
    pub const XFORM_ORDER: FieldKey = FieldKey(7);
    pub const PROCS: &[&str] = &["/proc/cmp_numeric_asc", "/proc/cmp_text_asc", "/proc/cmp_type_text_asc", "/proc/cmp_xform_asc"];
    pub const CMP_NUMERIC_ASC: ProcKey = ProcKey(0);
    pub const CMP_TEXT_ASC: ProcKey = ProcKey(1);
    pub const CMP_TYPE_TEXT_ASC: ProcKey = ProcKey(2);
    pub const CMP_XFORM_ASC: ProcKey = ProcKey(3);
    pub const XFORM: TypeKey = TypeKey(0);
    pub const TYPES: &[&str] = &["/datum/xform"];
    pub const GLOBALS: &[&str] = &["sortInstance"];
    pub const SORT_INSTANCE: GlobalKey = GlobalKey(0);
}

/// The comparators the Rust sorts by.
#[derive(Clone, Copy)]
enum By {
    Numeric,
    Text,
    TypeText,
    Xform,
}

/// An item's sort key: a number pair (the second 0 for `cmp_numeric_asc`), or the text `sorttext()` compares.
enum Key {
    Num(f32, f32),
    Text(Vec<u8>),
}

/// `MIN_MERGE` and `MIN_GALLOP` of `code/host/helpers/sorts/__main.dm`.
const MIN_MERGE: usize = 32;
const MIN_GALLOP_VALUE: f32 = 7.0;

/// A fallback reason built at run time, interned for the life of the process (the counters key reasons by `&'static str`).
fn reason(what: String) -> &'static str {
    thread_local! {
        static SEEN: std::cell::RefCell<std::collections::HashMap<String, &'static str>> = Default::default();
    }
    SEEN.with(|s| *s.borrow_mut().entry(what.clone()).or_insert_with(|| Box::leak(what.into_boxed_str())))
}

fn run_sort_tim(n: &mut Native<'_>, src: &Value, usr: &Value, a: &Args) -> Result<Value, Trap> {
    guard(n, src, usr, a, body_sort_tim)
}

fn body_sort_tim(n: &mut Native<'_>, src: &Value, usr: &Value, a: &Args) -> Result<Value, Trap> {
    use st::*;
    let to_sort = a.get(0).clone();
    // The defaults the body applies to a null argument.
    let cmp = match a.get(1) {
        Value::Null => Value::Proc(n.def_id(CMP_NUMERIC_ASC)),
        v => v.clone(),
    };
    let by = match cmp {
        Value::Proc(p) if p == n.def_id(CMP_NUMERIC_ASC) => By::Numeric,
        Value::Proc(p) if p == n.def_id(CMP_TEXT_ASC) => By::Text,
        Value::Proc(p) if p == n.def_id(CMP_TYPE_TEXT_ASC) => By::TypeText,
        Value::Proc(p) if p == n.def_id(CMP_XFORM_ASC) => By::Xform,
        _ => {
            // The reason names the comparator (a handful of distinct texts for the whole run, each kept once).
            let what = format!("comparator {}", String::from_utf8_lossy(&n.to_text(&cmp)));
            return fell(n, src, usr, a, reason(what));
        }
    };
    let associative = match a.get(2) {
        Value::Null => Value::Num(0.0),
        v => v.clone(),
    };
    if !matches!(associative, Value::Num(x) if x == 0.0) {
        return fell(n, src, usr, a, "associative");
    }
    if !matches!(a.get(3), Value::Null | Value::Num(1.0)) {
        return fell(n, src, usr, a, "a sub-range");
    }
    if !matches!(a.get(4), Value::Null | Value::Num(0.0)) {
        return fell(n, src, usr, a, "a sub-range");
    }
    let Value::List(l) = to_sort else { return fell(n, src, usr, a, "not a list") };
    let items: Vec<Value> = {
        let Some(list) = n.lists().get(l) else { return fell(n, src, usr, a, "not a live list") };
        if list.alist || list.vars_of.is_some() || list.assoc.is_some() {
            return fell(n, src, usr, a, "an alist, vars or associations");
        }
        list.items.clone()
    };
    // The sort key of each item, read before anything is written.
    let mut keys: Vec<Key> = Vec::with_capacity(items.len());
    for v in &items {
        let k = match (by, v) {
            (By::Numeric, Value::Num(x)) if x.is_finite() => Key::Num(*x, 0.0),
            (By::Numeric, _) => return fell(n, src, usr, a, "a value that is not a finite number"),
            (By::Text, Value::Str(t)) => Key::Text(t.to_vec()),
            (By::Text, _) => return fell(n, src, usr, a, "a value that is not text"),
            // cmp_type_text_asc: cmp_text_asc("[a]", "[b]").
            (By::TypeText, Value::Type { .. } | Value::Str(_)) => Key::Text(n.to_text(v)),
            (By::TypeText, _) => return fell(n, src, usr, a, "a value that is not a path or text"),
            // cmp_xform_asc: by priority, then order (`a.priority - b.priority`, then `a.order - b.order`).
            (By::Xform, Value::Obj(_)) if n.is_a(v, XFORM) => {
                let (p, o) = (n.get(v, XFORM_PRIORITY)?, n.get(v, XFORM_ORDER)?);
                match (p, o) {
                    (Value::Num(p), Value::Num(o)) if p.is_finite() && o.is_finite() => Key::Num(p, o),
                    _ => return fell(n, src, usr, a, "an xform priority or order that is not a finite number"),
                }
            }
            (By::Xform, _) => return fell(n, src, usr, a, "a value that is not an xform"),
        };
        keys.push(k);
    }
    let len = items.len();
    if len < 2 {
        native("sort_tim");
        return Ok(to_sort);
    }
    let sorter = n.global(SORT_INSTANCE);
    if !matches!(sorter, Value::Obj(_)) {
        return fell(n, src, usr, a, "no GLOB.sortInstance");
    }
    let (Value::List(bases), Value::List(lens)) = (n.get(&sorter, RUN_BASES)?, n.get(&sorter, RUN_LENS)?) else {
        return fell(n, src, usr, a, "runBases or runLens not a list");
    };
    n.set(&sorter, L, to_sort.clone())?;
    n.set(&sorter, CMP, cmp)?;
    n.set(&sorter, ASSOCIATIVE, associative)?;
    // `call(cmp)(x, y) < 0` and friends: a stable sort by the comparator's sign. cmp_numeric_asc is `x - y`;
    // cmp_text_asc is `sorttext(y, x)`, the interpreter's own case-insensitive comparison.
    // cmp_text_asc is `sorttext(y, x)`; a number pair compares by the sign of each difference in turn.
    let sign = |c: f32| c.partial_cmp(&0.0).unwrap_or(std::cmp::Ordering::Equal);
    let mut pairs: Vec<(Key, Value)> = keys.into_iter().zip(items).collect();
    pairs.sort_by(|(x, _), (y, _)| match (x, y) {
        (Key::Num(a1, a2), Key::Num(b1, b2)) => {
            if a1 != b1 { sign(a1 - b1) } else { sign(a2 - b2) }
        }
        (Key::Text(x), Key::Text(y)) => sign(rustydream_bvm::text::sorttext(y, x, false) as f32),
        _ => std::cmp::Ordering::Equal,
    });
    let items: Vec<Value> = pairs.into_iter().map(|(_, v)| v).collect();
    if let Some(mut list) = n.lists().get_mut(l) {
        for (i, v) in items.into_iter().enumerate() {
            // By identity of the value: 0 and -0 compare equal but are different numbers to put back.
            let same = match (&list.items[i], &v) {
                (Value::Num(x), Value::Num(y)) => x.to_bits() == y.to_bits(),
                (Value::Str(x), Value::Str(y)) => std::sync::Arc::ptr_eq(x, y),
                (Value::Obj(x), Value::Obj(y)) => x == y,
                (Value::Type { tag: a, ty: x }, Value::Type { tag: b, ty: y }) => a == b && x == y,
                _ => false,
            };
            if !same {
                list.replace_at(i, v);
            }
        }
    }
    n.list_changed(l)?;
    for (id, end) in [(bases, Value::Num(1.0)), (lens, Value::Num(len as f32))] {
        if let Some(mut list) = n.lists().get_mut(id) {
            list.truncate(0);
            if len >= MIN_MERGE {
                list.push(end);
            }
        }
        n.list_changed(id)?;
    }
    if len >= MIN_MERGE {
        n.set(&sorter, MIN_GALLOP, Value::Num(MIN_GALLOP_VALUE))?;
    }
    native("sort_tim");
    Ok(to_sort)
}
