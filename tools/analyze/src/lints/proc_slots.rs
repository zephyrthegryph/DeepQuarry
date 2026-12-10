//! `proc_slots`: a proc-ref slot holds only procs the code names (runtime/docs/typed_contracts.md section 9, change 9).
//!
//! `PROC_SLOT(param)` (code/defines/engine/planned_calls.dm) opens a global proc's body and declares its parameter `param` a proc-ref slot:
//! setup()'s `handler`, per_type()'s `build`. Every call of the proc must pass for it a `PROC_REF()` / `TYPE_PROC_REF()` literal, null, or
//! a proc-ref slot of the calling proc itself (a capability that forwards its own slot); a call by `arglist()` passes it unseen and is
//! refused too. That is the whole proof: the plan rows the engine builds from these entries then hold only names of procs the code takes
//! as values, so the plan dispatchers' `PLANNED_CALL()` (rule `planned` of `open_call`) needs no guard and no lookup, and
//! runtime/crates/type-infer bounds it by the callable names. No ALLOW, no run-time check.
//!
//! The calls are read from the semantic model, generated files included: a `CAPABILITIES` block's entries are calls in the generated
//! `declared_block_*()` procs (`global.setup(PROC_REF(x))`). A type's own proc of the same name (`/datum/event/setup()`) is not the slot proc.

use std::collections::BTreeMap;

use dreammaker::ast::{AssignOp, Expression, Term};

use crate::lint::{Cx, Lint, Meta, Policy, Registry, RuleMeta, ScanKind, Sink};
use crate::tree::CODE_DM;

static META: Meta = Meta {
    name: "proc_slots",
    group: "",
    label: "proc_slots",
    legacy: "",
    select: CODE_DM,
    scan: ScanKind::Tree,
    policy: Policy::Hard,
    rules: &[
        RuleMeta { name: "unproven", hint: "a proc-ref slot takes PROC_REF(x) / TYPE_PROC_REF(T, x), null, or the calling proc's own proc-ref slot (PROC_SLOT()); name the proc where it is written" },
        RuleMeta { name: "semantic_model", hint: "repair the parsed environment; proc-ref slots cannot be judged without the semantic model" },
    ],
    allow: &[],
    lists: &[],
};

/// A global proc's proc-ref slots: (parameter index, name), from the `PROC_SLOT(x)` lines that open its body.
pub fn declared_slots(cx: &Cx, sem: &crate::sem::Sem) -> BTreeMap<String, Vec<(usize, String)>> {
    let mut out: BTreeMap<String, Vec<(usize, String)>> = BTreeMap::new();
    for (pname, tp) in &sem.objtree.root().get().procs {
        let Some(v) = tp.value.iter().find(|v| !v.location.is_builtins()) else { continue };
        let Some(file) = sem.file_of(v.location) else { continue };
        let Some(f) = cx.tree.get(file) else { continue };
        let text = f.text();
        if !text.contains("PROC_SLOT(") {
            continue;
        }
        let lines: Vec<&str> = text.lines().collect();
        let mut i = v.location.line as usize; // the line after the definition (1-based line -> 0-based next)
        while i < lines.len() && (lines[i].starts_with('\t') || lines[i].trim().is_empty()) {
            let l = lines[i].trim();
            if let Some(rest) = l.strip_prefix("PROC_SLOT(") {
                let param = rest.trim_end_matches(')').trim();
                if let Some(idx) = v.parameters.iter().position(|p| p.name.as_str() == param) {
                    out.entry(pname.to_string()).or_default().push((idx, param.to_string()));
                }
            }
            i += 1;
        }
    }
    out
}

/// The proc name a `PROC_REF(x)` / `TYPE_PROC_REF(T, x)` value spells (`nameof(.proc/x)`).
fn proc_ref(e: &Expression) -> bool {
    let Some(("nameof", args)) = crate::sem::ast::as_call(crate::sem::ast::strip_parens(e)) else { return false };
    let [a] = args else { return false };
    let Some(Term::Prefab(p)) = crate::sem::ast::strip_parens(a).as_term() else { return false };
    p.path.iter().any(|(_, n)| n == "proc" || n == "verb")
}

fn is_null(e: &Expression) -> bool {
    matches!(crate::sem::ast::strip_parens(e).as_term(), Some(Term::Null))
}

/// Each call of a slot proc that gives a slot a value no slot proves: (file, line, what).
pub fn unproven(cx: &Cx, sem: &crate::sem::Sem) -> (Vec<(String, u32, String)>, usize) {
    let slots = declared_slots(cx, sem);
    let mut out = Vec::new();
    let mut seen = 0usize;
    if slots.is_empty() {
        return (out, seen);
    }
    for t in std::iter::once(sem.objtree.root()).chain(sem.objtree.iter_types()) {
        let path = t.get().path.clone();
        for (pname, tp) in t.get().procs.iter() {
            for v in &tp.value {
                let Some(code) = v.code.as_ref() else { continue };
                let Some(file) = sem.file_of(v.location) else { continue };
                // The calling proc's own slots (a global proc forwarding its slot parameter).
                let own: Vec<&str> = if path.is_empty() { slots.get(pname.as_str()).map(|s| s.iter().map(|(_, n)| n.as_str()).collect()).unwrap_or_default() } else { Vec::new() };
                crate::sem::ast::walk_block(code, &mut |e, line| {
                    let Expression::Base { term, .. } = e else { return };
                    let (name, args, global) = match &term.elem {
                        Term::Call(n, a) => (n.as_str(), a, false),
                        Term::GlobalCall(n, a) => (n.as_str(), a, true),
                        _ => return,
                    };
                    let Some(want) = slots.get(name) else { return };
                    // `setup()` in a type that has its own setup() is that proc, not the slot proc.
                    if !global && !path.is_empty() && t.get_proc(name).is_some_and(|p| !p.ty().is_root()) {
                        return;
                    }
                    seen += 1;
                    for (pos, a) in args.iter().enumerate() {
                        if crate::sem::ast::as_call(crate::sem::ast::strip_parens(a)).is_some_and(|(n, _)| n == "arglist") {
                            out.push((file.to_string(), line, format!("{name}(arglist(...)) passes its proc-ref slot unseen")));
                            continue;
                        }
                        let (param, value): (Option<&str>, &Expression) = match a {
                            Expression::AssignOp { op: AssignOp::Assign, lhs, rhs } => (crate::sem::ast::as_ident(lhs), &**rhs),
                            _ => (want.iter().find(|(i, _)| *i == pos).map(|(_, n)| n.as_str()), a),
                        };
                        let Some(param) = param else { continue };
                        if !want.iter().any(|(_, n)| n == param) {
                            continue;
                        }
                        let forwarded = crate::sem::ast::as_ident(crate::sem::ast::strip_parens(value)).is_some_and(|id| own.contains(&id));
                        if !(proc_ref(value) || is_null(value) || forwarded) {
                            out.push((file.to_string(), line, format!("{name}({param} = ...) is given a value that is not PROC_REF(), null or a proc-ref slot of {pname}()")));
                        }
                    }
                });
            }
        }
    }
    (out, seen)
}

struct ProcSlots;

impl Lint for ProcSlots {
    fn meta(&self) -> &Meta {
        &META
    }

    fn scan_tree(&self, cx: &Cx, out: &mut Sink) {
        let files = cx.files();
        if files.is_empty() {
            return;
        }
        let Some(sem) = cx.sem() else {
            out.site_in_msg("semantic_model", &files[0].rel, 1, "no semantic model: proc-ref slots not judged");
            return;
        };
        let slots = declared_slots(cx, &sem);
        let (found, seen) = unproven(cx, &sem);
        for (file, line, what) in found {
            out.site_in_msg("unproven", &file, line as usize, what);
        }
        out.note(format!("proc_slots: {seen} calls of {} slot proc(s): {}", slots.len(), slots.iter().map(|(p, s)| format!("{p}({})", s.iter().map(|(_, n)| n.as_str()).collect::<Vec<_>>().join(", "))).collect::<Vec<_>>().join(", ")));
    }
}

pub fn register(reg: &mut Registry) {
    reg.add(ProcSlots);
}
