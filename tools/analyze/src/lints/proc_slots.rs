//! `proc_slots`: a proc-ref slot holds only procs the code names (runtime/docs/typed_contracts.md section 9, change 9).
//!
//! `PROC_SLOT(param)` (code/defines/engine/planned_calls.dm) opens a proc's body and declares its parameter `param` a proc-ref slot:
//! setup()'s `handler`, per_type()'s `build`, safe_call()'s `proc_ref`, a flow's `run_step(step)`. Every call of the proc must pass for it a
//! `PROC_REF()` / `TYPE_PROC_REF()` / `GLOBAL_PROC_REF()` literal (or a `?:` of them), null, or a proc-ref slot of the calling proc itself
//! (a proc that forwards its own slot); a call by `arglist()` passes it unseen and is refused too, as is a slot proc that writes its own
//! slot or is taken as a value (it could then be called unseen). That is the whole proof: the names the slot procs hand on are procs the
//! code takes as values, so the dispatchers' `PLANNED_CALL()` (rule `planned` of `open_call`) needs no guard and no lookup, and
//! runtime/crates/type-infer bounds it by the callable names. No ALLOW, no run-time check.
//!
//! A global slot proc is matched by its calls (`setup(...)`, `global.setup(...)`); a type's slot proc (`/datum/x/proc/run_step()`) by the
//! calls that resolve to it from its type and subtypes, and by every `obj.run_step(...)` call of that name (the receiver is not resolved,
//! so every such call is judged). The calls are read from the semantic model, generated files included: a `CAPABILITIES` block's entries
//! are calls in the generated `declared_block_*()` procs. A type's own proc of a global slot proc's name (`/datum/event/setup()`) is not it.

use std::collections::{BTreeMap, HashSet};

use dreammaker::ast::{AssignOp, BinaryOp, Block, Expression, Follow, Statement, Term};

use crate::lint::{Cx, Lint, Meta, Policy, Registry, RuleMeta, ScanKind, Sink};
use crate::tree::{Tree, CODE_DM};

static META: Meta = Meta {
    name: "proc_slots",
    group: "",
    label: "proc_slots",
    legacy: "",
    select: CODE_DM,
    scan: ScanKind::Tree,
    policy: Policy::Hard,
    rules: &[
        RuleMeta { name: "unproven", hint: "a proc-ref slot takes PROC_REF(x) / TYPE_PROC_REF(T, x) / GLOBAL_PROC_REF(x), null, or the calling proc's own proc-ref slot (PROC_SLOT()); name the proc where it is written, or call a name computed at run time through the guard (call_named())" },
        RuleMeta { name: "cap_name", hint: "a capability proc's name is written only as CAP_PROC(x): never build a \"cap:\" text by hand" },
        RuleMeta { name: "semantic_model", hint: "repair the parsed environment; proc-ref slots cannot be judged without the semantic model" },
    ],
    allow: &[],
    lists: &[],
};

/// The slot procs of one name: their slots (parameter index, name) and the types that declare them ("" for a global proc).
#[derive(Default, Clone)]
pub struct SlotProc {
    pub slots: Vec<(usize, String)>,
    pub owners: Vec<String>,
}

/// Every proc's proc-ref slots, by proc name, from the `PROC_SLOT(x)` lines that open its body.
pub fn declared_slots(tree: &Tree, sem: &crate::sem::Sem) -> BTreeMap<String, SlotProc> {
    declared_slots_in(sem, &|file: &str| tree.get(file).map(|f| f.text().to_string()))
}

/// [`declared_slots`] with the files' text from `text_of` (the typed-locations sidecar reads them from disk: it has no lint context).
pub fn declared_slots_in(sem: &crate::sem::Sem, text_of: &dyn Fn(&str) -> Option<String>) -> BTreeMap<String, SlotProc> {
    let mut out: BTreeMap<String, SlotProc> = BTreeMap::new();
    // A generated file can contain tens of thousands of definitions and no slot.
    // Read and test each file once, keeping only the lines of candidate files.
    let mut lines_by_file: std::collections::HashMap<&str, Vec<String>> = std::collections::HashMap::new();
    for t in std::iter::once(sem.objtree.root()).chain(sem.objtree.iter_types()) {
        let path = t.get().path.clone();
        for (pname, tp) in &t.get().procs {
            for v in tp.value.iter().filter(|v| !v.location.is_builtins()) {
                let Some(file) = sem.file_of(v.location) else { continue };
                let lines = lines_by_file.entry(file).or_insert_with(|| {
                    text_of(file)
                        .filter(|text| text.contains("PROC_SLOT("))
                        .map(|text| text.lines().map(str::to_owned).collect())
                        .unwrap_or_default()
                });
                let mut i = v.location.line as usize; // the line after the definition (1-based line -> 0-based next)
                let mut found: Vec<(usize, String)> = Vec::new();
                // A signature over several lines closes with a `)` line of its own.
                while i < lines.len() && (lines[i].starts_with('\t') || lines[i].trim().is_empty() || lines[i].starts_with(')')) {
                    let l = lines[i].trim();
                    if let Some(rest) = l.strip_prefix("PROC_SLOT(") {
                        let param = rest.trim_end_matches(')').trim();
                        if let Some(idx) = v.parameters.iter().position(|p| p.name.as_str() == param) {
                            found.push((idx, param.to_string()));
                        }
                    }
                    i += 1;
                }
                if found.is_empty() {
                    continue;
                }
                // Constructors differ per type (`/datum/callback/New(thingtocall, proctocall)`, `/datum/priority_queue/New(cmp)`): each type's
                // is its own entry, `New@<type>`, found from a `new` expression's type (`new_slots()`).
                let key = if pname == "New" && !path.is_empty() { format!("New@{path}") } else { pname.to_string() };
                let e = out.entry(key).or_default();
                for s in found {
                    if !e.slots.contains(&s) {
                        e.slots.push(s);
                    }
                }
                if !e.owners.contains(&path) {
                    e.owners.push(path.clone());
                }
            }
        }
    }
    out
}

/// Whether a value is a proc reference literal: `PROC_REF(x)` / `TYPE_PROC_REF(T, x)` (`nameof(.proc/x)`), `GLOBAL_PROC_REF(x)` /
/// `VERB_REF(x)` (a proc or verb path), or a `?:` whose two values are.
fn proc_ref(e: &Expression) -> bool {
    let e = crate::sem::ast::strip_parens(e);
    if let Expression::TernaryOp { if_, else_, .. } = e {
        return (proc_ref(if_) || is_null(if_)) && (proc_ref(else_) || is_null(else_));
    }
    if cap_proc(e) {
        return true;
    }
    if let Some(Term::Prefab(p)) = e.as_term() {
        return p.path.iter().any(|(_, n)| n == "proc" || n == "verb");
    }
    let Some(("nameof", args)) = crate::sem::ast::as_call(e) else { return false };
    let [a] = args else { return false };
    let Some(Term::Prefab(p)) = crate::sem::ast::strip_parens(a).as_term() else { return false };
    p.path.iter().any(|(_, n)| n == "proc" || n == "verb")
}

/// `CAP_PROC(x)`: `"cap:" + PROC_REF(x)`, a proc of the capability datum named by a literal (the dispatcher strips the prefix).
fn cap_proc(e: &Expression) -> bool {
    let Expression::BinaryOp { op: BinaryOp::Add, lhs, rhs } = crate::sem::ast::strip_parens(e) else { return false };
    cap_prefix(lhs) && !cap_proc(rhs) && proc_ref(rhs)
}

/// The bare `"cap:"` text.
fn cap_prefix(e: &Expression) -> bool {
    matches!(crate::sem::ast::strip_parens(e).as_term(), Some(Term::String(s)) if s.as_str() == "cap:")
}

/// Every "cap:" name written by hand: a `"cap:x"` text, a `"cap:[x]"` interpolation, or `"cap:" + v` where v is not a proc reference.
/// CAP_PROC(x) is the only way to write one (the "cap:" branches of the dispatchers then reach only procs the code names).
pub fn hand_built_cap_names(sem: &crate::sem::Sem) -> Vec<(String, u32, String)> {
    let mut out = Vec::new();
    let mut judge = |e: &Expression, file: &str, line: u32, out: &mut Vec<(String, u32, String)>| {
        let bad = match e {
            Expression::Base { term, .. } => match &term.elem {
                Term::String(s) => s.starts_with("cap:") && s.len() > 4,
                Term::InterpString(first, _) => first.starts_with("cap:"),
                _ => false,
            },
            Expression::BinaryOp { op: BinaryOp::Add, lhs, rhs } => cap_prefix(lhs) && !proc_ref(rhs),
            _ => false,
        };
        if bad {
            out.push((file.to_string(), line, "a \"cap:\" name built by hand: write CAP_PROC(x)".to_string()));
        }
    };
    for t in std::iter::once(sem.objtree.root()).chain(sem.objtree.iter_types()) {
        for tp in t.get().procs.values() {
            for v in &tp.value {
                let Some(code) = v.code.as_ref() else { continue };
                let Some(file) = sem.file_of(v.location) else { continue };
                crate::sem::ast::walk_block(code, &mut |e, line| judge(e, file, line, &mut out));
            }
        }
        for (_, tv) in t.get().vars.iter() {
            let Some(e) = tv.value.expression.as_ref() else { continue };
            let Some(file) = sem.file_of(tv.value.location) else { continue };
            let line = tv.value.location.line;
            crate::sem::ast::walk_expr(e, &mut |x| judge(x, file, line, &mut out));
        }
    }
    out
}

fn is_null(e: &Expression) -> bool {
    matches!(crate::sem::ast::strip_parens(e).as_term(), Some(Term::Null))
}

/// Each call of a slot proc that gives a slot a value no slot proves, each slot proc that writes its slot or is taken as a value:
/// (file, line, what), and the number of calls judged.
pub fn unproven(tree: &Tree, sem: &crate::sem::Sem) -> (Vec<(String, u32, String)>, usize) {
    let slots = declared_slots(tree, sem);
    let fields = slot_fields(tree, sem);
    // A capability's callback field (`on_wire(cut = PROC_REF(x))` then `then(cut)` in its entries()): a closed set of the names its
    // constructor calls give it, enforced at the by-name boundary (`sem::cap_callbacks`), so it is as good as the literals themselves.
    let callbacks = crate::sem::cap_callbacks::callback_fields(sem);
    let mut out = Vec::new();
    let mut seen = 0usize;
    if slots.is_empty() {
        return (out, seen);
    }
    let typed_names: HashSet<&str> = slots.iter().filter(|(_, s)| s.owners.iter().any(|o| !o.is_empty())).map(|(n, _)| n.as_str()).collect();
    for t in std::iter::once(sem.objtree.root()).chain(sem.objtree.iter_types()) {
        let path = t.get().path.clone();
        for (pname, tp) in t.get().procs.iter() {
            for v in &tp.value {
                let Some(code) = v.code.as_ref() else { continue };
                let Some(file) = sem.file_of(v.location) else { continue };
                // The calling proc's own slots (a slot proc forwarding its slot parameter).
                let own_key = if pname == "New" && !path.is_empty() { format!("New@{path}") } else { pname.to_string() };
                let own: Vec<&str> = slots
                    .get(own_key.as_str())
                    .filter(|s| s.owners.contains(&path))
                    .map(|s| s.slots.iter().map(|(_, n)| n.as_str()).collect())
                    .unwrap_or_default();
                // The declared types of the proc's parameters and locals: `J.on_done = x` on a `datum/io_job/J` is not a slot field of
                // another type, and `step_call.proc_ref` on a `datum/ask_call/step_call` is one.
                let mut typed: Vec<(String, String)> = Vec::new();
                for p in v.parameters.iter() {
                    if !p.var_type.type_path.is_empty() {
                        typed.push((p.name.to_string(), format!("/{}", p.var_type.type_path.join("/"))));
                    }
                }
                local_types(code, &mut typed);
                let related = |a: &str, b: &str| a == b || sem.is_subtype(a, b) || sem.is_subtype(b, a);
                let type_of = |x: &str| -> Option<String> {
                    if x == "src" {
                        return Some(path.clone()); // a global proc's src ("") is related to no type
                    }
                    typed.iter().rev().find(|(n, _)| n == x).map(|(_, t)| t.clone())
                };
                // A read of a slot field: `f` in a proc of its type, or `x.f` / `src.f` with x declared as that type. The field holds only
                // what its slot proc's slot was given, which the lint proves at each call of that proc.
                let field_read = |e: &Expression| -> bool {
                    let Expression::Base { term, follow } = crate::sem::ast::strip_parens(e) else { return false };
                    match (&term.elem, follow.len()) {
                        (Term::Ident(id), 0) => !path.is_empty() && fields.iter().any(|(o, f, _)| f == id.as_str() && (path == *o || sem.is_subtype(&path, o))),
                        (Term::Ident(x), 1) => match &follow[0].elem {
                            Follow::Field(_, f) => type_of(x.as_str()).is_some_and(|ty| fields.iter().any(|(o, ff, _)| ff == f.as_str() && (ty == *o || sem.is_subtype(&ty, o)))),
                            _ => false,
                        },
                        _ => false,
                    }
                };
                let mut judge = |name: &str, args: &[Expression], line: u32, out: &mut Vec<(String, u32, String)>| {
                    let Some(want) = slots.get(name) else { return };
                    seen += 1;
                    for (pos, a) in args.iter().enumerate() {
                        if crate::sem::ast::as_call(crate::sem::ast::strip_parens(a)).is_some_and(|(n, _)| n == "arglist") {
                            out.push((file.to_string(), line, format!("{name}(arglist(...)) passes its proc-ref slot unseen")));
                            continue;
                        }
                        let (param, value): (Option<&str>, &Expression) = match a {
                            Expression::AssignOp { op: AssignOp::Assign, lhs, rhs } => (crate::sem::ast::as_ident(lhs), &**rhs),
                            _ => (want.slots.iter().find(|(i, _)| *i == pos).map(|(_, n)| n.as_str()), a),
                        };
                        let Some(param) = param else { continue };
                        if !want.slots.iter().any(|(_, n)| n == param) {
                            continue;
                        }
                        let forwarded = crate::sem::ast::as_ident(crate::sem::ast::strip_parens(value)).is_some_and(|id| {
                            own.contains(&id)
                                || (!path.is_empty() && callbacks.keys().any(|(o, f)| f == id && (path == *o || sem.is_subtype(&path, o))))
                        });
                        if !(proc_ref(value) || is_null(value) || forwarded || field_read(value)) {
                            out.push((file.to_string(), line, format!("{name}({param} = ...) is given a value that is not PROC_REF(), null or a proc-ref slot of {pname}()")));
                        }
                    }
                };
                // `var/datum/callback/C = new(...)`: an implicit `new()` judged by the declared type of the var it initializes.
                {
                    let mut implicit: Vec<(String, &[Expression], u32)> = Vec::new();
                    implicit_news(code, &mut implicit);
                    for (ty, args, line) in implicit {
                        if let Some(k) = new_slots(&slots, sem, &ty) {
                            judge(&k, args, line, &mut out);
                        }
                    }
                }
                // A timer's handler taken as a value: `after(owner, delay, PROC_REF(h), with = list(a, b))` runs h(a, b), so the timer form is a
                // call of h whose arguments are the `with` list. The handler is not taken unseen, and h's slots are judged in the list.
                let mut timer_handlers: HashSet<usize> = HashSet::new();
                crate::sem::ast::walk_block(code, &mut |e, line| {
                    // `after(...)` or a negated `!after(...)` (its result tested): the call term with only unary follows.
                    let call = match e {
                        Expression::Base { term, follow } if follow.iter().all(|f| matches!(f.elem, Follow::Unary(_))) => match &term.elem {
                            Term::Call(n, a) => Some((n.as_str(), &a[..])),
                            _ => None,
                        },
                        _ => None,
                    };
                    let Some((tname, targs)) = call else { return };
                    let Some(&(_, hpos, wpos, wname)) = TIMER_FORMS.iter().find(|(n, _, _, _)| *n == tname) else { return };
                    let Some(h) = targs.get(hpos) else { return };
                    let Some((hname, prefab)) = handler_prefab(h) else { return };
                    if !slots.contains_key(hname) {
                        return;
                    }
                    timer_handlers.insert(prefab as *const _ as usize);
                    let with = targs.iter().enumerate().find_map(|(i, a)| match a {
                        Expression::AssignOp { op: AssignOp::Assign, lhs, rhs } => (crate::sem::ast::as_ident(lhs) == Some(wname)).then_some(&**rhs),
                        _ => (i == wpos).then_some(a),
                    });
                    match with.map(crate::sem::ast::strip_parens) {
                        None => {}
                        Some(w) if is_null(w) => {}
                        Some(w) => match list_items(w) {
                            Some(items) if !items.iter().any(|x| matches!(x, Expression::AssignOp { .. })) => judge(hname, items, line, &mut out),
                            _ => out.push((file.to_string(), line, format!("{tname}(..., {hname}, {wname} = ...) carries the proc-ref slots of {hname}() in a value that is not a list() of positional arguments"))),
                        },
                    }
                });
                crate::sem::ast::walk_block(code, &mut |e, line| {
                    // A slot field (`/datum/callback.delegate`) is written only by the slot proc that fills it from its slot. Clearing it (null)
                    // keeps what it may hold: its default or what a slot was given.
                    if let Expression::AssignOp { lhs, rhs, .. } = e {
                        let written = if is_null(rhs) { None } else { match &**lhs {
                            Expression::Base { term, follow } if follow.is_empty() => match &term.elem {
                                Term::Ident(n) => fields.iter().find(|(o, f, by)| f == n.as_str() && *by != *pname && !path.is_empty() && (path == *o || sem.is_subtype(&path, o))).map(|(_, f, _)| f.clone()),
                                _ => None,
                            },
                            Expression::Base { term, follow } => match follow.last().map(|x| &x.elem) {
                                // `src.f = ...` is the calling type's own var: a slot field only when that type has it; any other receiver is
                                // judged by the name.
                                Some(Follow::Field(_, n)) => {
                                    // A receiver of a declared type (`src`, a typed parameter or local) writes a slot field only when that
                                    // type is related to the field's owner; any other receiver is judged by the name.
                                    let receiver = match (&term.elem, follow.len()) {
                                        (Term::Ident(x), 1) => type_of(x.as_str()),
                                        _ => None,
                                    };
                                    fields
                                        .iter()
                                        .find(|(o, f, by)| f == n.as_str() && *by != *pname && receiver.as_ref().is_none_or(|ty| related(ty, o)))
                                        .map(|(_, f, _)| f.clone())
                                }
                                _ => None,
                            },
                            _ => None,
                        } };
                        if let Some(f) = written {
                            out.push((file.to_string(), line, format!("the proc-ref slot field {f} is written outside the slot proc that fills it")));
                        }
                    }
                    // A slot proc's own body never writes its slot: the value its callers gave is the one it calls.
                    if let Expression::AssignOp { lhs, .. } = e {
                        if let Some(id) = crate::sem::ast::as_ident(lhs) {
                            if own.contains(&id) {
                                out.push((file.to_string(), line, format!("{pname}() writes its proc-ref slot {id}")));
                            }
                        }
                    }
                    let Expression::Base { term, follow } = e else { return };
                    // A slot proc taken as a value (`GLOBAL_PROC_REF(setup)`, `PROC_REF(run_step)`) could be called unseen. The
                    // generated dispatcher lists (`planned_dispatchers()`, read only by type-infer) name them without calling them.
                    if let (Term::Prefab(pf), false) = (&term.elem, file == crate::gens::callable_procs::GENERATED_FILE || timer_handlers.contains(&(&term.elem as *const Term as usize))) {
                        let n = pf.path.len();
                        // The type the literal names the proc on (`/datum/x/proc/f`: /datum/x; `/proc/f`: the global proc): a slot proc only
                        // when one of the same name is declared there or on a related type.
                        // `.proc/f` (PROC_REF) names the calling type's proc.
                        let relative = pf.path.first().is_some_and(|(op, _)| *op != dreammaker::ast::PathOp::Slash);
                        let named_on: String = if relative { path.clone() } else if n >= 2 { pf.path[..n - 2].iter().map(|(_, x)| format!("/{x}")).collect() } else { String::new() };
                        let is_slot_proc = n >= 2
                            && pf.path[n - 2].1 == "proc"
                            && slots.get(pf.path[n - 1].1.as_str()).is_some_and(|w| {
                                w.owners.iter().any(|o| if o.is_empty() || named_on.is_empty() { o.is_empty() && named_on.is_empty() } else { related(o, &named_on) })
                            });
                        if is_slot_proc {
                            out.push((file.to_string(), line, format!("proc {} is taken as a value: a proc-ref slot proc is called only directly", pf.path[n - 1].1)));
                        }
                    }
                    // `obj.run_step(...)`: a type's slot proc called on another object. A receiver of a declared type (a typed parameter or
                    // local, a var of the calling type, a typed global such as `SSinput`) is judged only against the slot procs of related
                    // types; any other receiver is judged by the name.
                    for (fi, f) in follow.iter().enumerate() {
                        if let Follow::Call(_, n, a) = &f.elem {
                            if typed_names.contains(n.as_str()) {
                                let receiver = match (&term.elem, fi) {
                                    (Term::Ident(x), 0) => type_of(x.as_str())
                                        .or_else(|| (!path.is_empty()).then(|| sem.var_decl(&path, x.as_str())).flatten().map(|d| d.declared))
                                        .or_else(|| sem.var_decl("/", x.as_str()).map(|d| d.declared))
                                        .filter(|t| !t.is_empty()),
                                    _ => None,
                                };
                                let fits = receiver.as_ref().is_none_or(|rt| slots.get(n.as_str()).is_some_and(|w| w.owners.iter().any(|o| !o.is_empty() && related(rt, o))));
                                if fits {
                                    judge(n.as_str(), a, line, &mut out);
                                }
                            }
                        }
                    }
                    // `new /datum/callback(...)`: the type's `New()` slot proc.
                    if let Term::NewPrefab { prefab, args: Some(a), .. } = &term.elem {
                        let ty = format!("/{}", prefab.path.iter().map(|(_, n)| n.as_str()).collect::<Vec<_>>().join("/"));
                        if let Some(k) = new_slots(&slots, sem, &ty) {
                            judge(&k, a, line, &mut out);
                        }
                        return;
                    }
                    let (name, args, global) = match &term.elem {
                        Term::Call(n, a) => (n.as_str(), a, false),
                        Term::GlobalCall(n, a) => (n.as_str(), a, true),
                        _ => return,
                    };
                    let Some(want) = slots.get(name) else { return };
                    // The proc the call resolves to: a global call, or the nearest definition from the calling type.
                    let target = if global || path.is_empty() { String::new() } else { t.get_proc(name).map(|p| if p.ty().is_root() { String::new() } else { p.ty().get().path.clone() }).unwrap_or_default() };
                    let declared = want.owners.iter().any(|o| *o == target || (!o.is_empty() && !target.is_empty() && sem.is_subtype(&target, o)));
                    if !declared {
                        return;
                    }
                    judge(name, args, line, &mut out);
                });
            }
        }
        // A var's initializer (`var/datum/shared_cache/_sc_x = new /datum/shared_cache("x", GLOBAL_PROC_REF(build_x), ...)`): its `new` is
        // judged like a call, with no slot of its own to forward.
        for (_, tv) in t.get().vars.iter() {
            let Some(e) = tv.value.expression.as_ref() else { continue };
            let Some(file) = sem.file_of(tv.value.location) else { continue };
            let line = tv.value.location.line;
            crate::sem::ast::walk_expr(e, &mut |x| {
                let Expression::Base { term, .. } = x else { return };
                let Term::NewPrefab { prefab, args: Some(args), .. } = &term.elem else { return };
                let ty = format!("/{}", prefab.path.iter().map(|(_, n)| n.as_str()).collect::<Vec<_>>().join("/"));
                let Some(key) = new_slots(&slots, sem, &ty) else { return };
                let Some(want) = slots.get(&key) else { return };
                seen += 1;
                for (pos, a) in args.iter().enumerate() {
                    let (param, value): (Option<&str>, &Expression) = match a {
                        Expression::AssignOp { op: AssignOp::Assign, lhs, rhs } => (crate::sem::ast::as_ident(lhs), &**rhs),
                        _ => (want.slots.iter().find(|(i, _)| *i == pos).map(|(_, n)| n.as_str()), a),
                    };
                    let Some(param) = param else { continue };
                    if want.slots.iter().any(|(_, n)| n == param) && !(proc_ref(value) || is_null(value)) {
                        out.push((file.to_string(), line, format!("new {ty}({param} = ...) is given a value that is not PROC_REF() or null")));
                    }
                }
            });
        }
    }
    // A call reached twice (a `new` both as an expression and as a returned value) is one site.
    let mut kept = HashSet::new();
    out.retain(|x| kept.insert(x.clone()));
    (out, seen)
}

/// The items of a `list(...)` literal (the parser's Term::List, or a call named list).
fn list_items(e: &Expression) -> Option<&[Expression]> {
    match e {
        Expression::Base { term, follow } if follow.is_empty() => match &term.elem {
            Term::List(items) => Some(items),
            Term::Call(n, items) if n.as_str() == "list" => Some(items),
            _ => None,
        },
        _ => None,
    }
}

/// The timer forms that run a handler with a list of arguments: (name, the handler's position, the list's position, the list's parameter name).
const TIMER_FORMS: &[(&str, usize, usize, &str)] = &[("after", 2, 5, "with"), ("after_if_alive", 2, 3, "with"), ("after_unique", 2, 3, "with"), ("rx_after", 2, 5, "handler_args")];

/// A handler value's proc name and the prefab term that names it: `PROC_REF(h)` / `TYPE_PROC_REF(T, h)` (`nameof(.proc/h)`) or
/// `GLOBAL_PROC_REF(h)` (`/proc/h`).
fn handler_prefab(e: &Expression) -> Option<(&str, &Term)> {
    let e = crate::sem::ast::strip_parens(e);
    let term = match e {
        Expression::Base { term, follow } if follow.is_empty() => &term.elem,
        _ => return None,
    };
    let term = match term {
        Term::Call(n, a) if n.as_str() == "nameof" && a.len() == 1 => match crate::sem::ast::strip_parens(&a[0]) {
            Expression::Base { term, follow } if follow.is_empty() => &term.elem,
            _ => return None,
        },
        t => t,
    };
    let Term::Prefab(pf) = term else { return None };
    let n = pf.path.len();
    (n >= 2 && pf.path[n - 2].1 == "proc").then(|| (pf.path[n - 1].1.as_str(), term))
}

/// The slot entry (`New@<type>`) of the `New()` that `new ty(...)` runs, when it declares proc-ref slots: `ty`'s own, else its nearest
/// ancestor's.
fn new_slots(slots: &BTreeMap<String, SlotProc>, sem: &crate::sem::Sem, ty: &str) -> Option<String> {
    // The New() a `new ty(...)` runs is the nearest definition from ty up: a subtype's own New() (`sched_piece/New(piece, phase, lane)`)
    // takes its own arguments, whatever its parent's slots are.
    let mut cur = sem.ty(ty);
    while let Some(t) = cur {
        if t.is_root() {
            break;
        }
        let path = t.get().path.clone();
        if t.get().procs.contains_key("New") {
            let key = format!("New@{path}");
            return slots.contains_key(&key).then_some(key);
        }
        cur = t.parent_type();
    }
    None
}

/// Each `var/T/x = new(...)` in a block, nested blocks included: (T, the arguments, the line).
fn implicit_news<'a>(b: &'a Block, out: &mut Vec<(String, &'a [Expression], u32)>) {
    for st in b.iter() {
        let line = st.location.line;
        let mut one = |vt: &dreammaker::ast::VarType, value: Option<&'a Expression>| {
            let Some(Expression::Base { term, follow }) = value else { return };
            if let (Term::NewImplicit { args: Some(a) }, true) = (&term.elem, follow.is_empty()) {
                if !vt.type_path.is_empty() {
                    out.push((format!("/{}", vt.type_path.join("/")), &a[..], line));
                }
            }
        };
        match &st.elem {
            Statement::Var(v) => one(&v.var_type, v.value.as_ref()),
            Statement::Vars(vs) => {
                for v in vs.iter() {
                    one(&v.var_type, v.value.as_ref());
                }
            }
            _ => {}
        }
        for nb in crate::sem::ast::stmt_blocks(&st.elem) {
            implicit_news(nb, out);
        }
    }
}

/// The proc-ref slot fields: a var that a slot proc assigns from its slot, its own (`delegate = proctocall` in `/datum/callback/New()`) or a
/// typed local's (`sorter.cmp = cmp` in `sortTim()`): (the var's type, the var, the slot proc's name). Nothing else may write one (the
/// lint), and its by-name setter refuses every write (`gens/var_setters.rs`), so the field holds its declared default or what a slot was given.
pub fn slot_fields(tree: &Tree, sem: &crate::sem::Sem) -> Vec<(String, String, String)> {
    let slots = declared_slots(tree, sem);
    let mut out: Vec<(String, String, String)> = Vec::new();
    for (key, sp) in &slots {
        let pname = key.split('@').next().unwrap_or(key).to_string();
        for owner in &sp.owners {
            let t = if owner.is_empty() { Some(sem.objtree.root()) } else { sem.ty(owner) };
            let Some(t) = t else { continue };
            let Some(tp) = t.get().procs.get(pname.as_str()) else { continue };
            for v in &tp.value {
                let Some(code) = v.code.as_ref() else { continue };
                let mut locals: Vec<(String, String)> = Vec::new();
                local_types(code, &mut locals);
                crate::sem::ast::walk_block(code, &mut |e, _| {
                    let Expression::AssignOp { op: AssignOp::Assign, lhs, rhs } = e else { return };
                    let Some(r) = crate::sem::ast::as_ident(crate::sem::ast::strip_parens(rhs)) else { return };
                    if !sp.slots.iter().any(|(_, n)| n == r) {
                        return;
                    }
                    let field = match &**lhs {
                        Expression::Base { term, follow } if follow.is_empty() => match &term.elem {
                            Term::Ident(f) if !owner.is_empty() && t.get_value(f).is_some() => Some((owner.clone(), f.to_string())),
                            _ => None,
                        },
                        Expression::Base { term, follow } if follow.len() == 1 => match (&term.elem, &follow[0].elem) {
                            // `src.then = then` in the slot proc of the field's own type (a parameter that shadows the var).
                            (Term::Ident(x), Follow::Field(_, f)) if x.as_str() == "src" => (!owner.is_empty() && t.get_value(f).is_some()).then(|| (owner.clone(), f.to_string())),
                            (Term::Ident(x), Follow::Field(_, f)) => locals
                                .iter()
                                .find(|(n, _)| n == x.as_str())
                                .filter(|(_, ty)| sem.var_decl(ty, f).is_some())
                                .map(|(_, ty)| (ty.clone(), f.to_string())),
                            _ => None,
                        },
                        _ => None,
                    };
                    if let Some((o, f)) = field {
                        if !out.iter().any(|(a, b, _)| *a == o && *b == f) {
                            out.push((o, f, pname.clone()));
                        }
                    }
                });
            }
        }
    }
    out.extend(declared_proc_fields(sem));
    out
}

/// The proc-ref fields set only where they are declared: a var name whose every declaration and override, on any type, is a proc literal or
/// null (`verbpath = /mob/proc/changeling_claw`), with at least one literal, and that no code assigns (any var of that name, any receiver:
/// a name match is enough to disqualify it). (the declaring type, the var, "": no slot proc fills it, so any write is outside one.)
fn declared_proc_fields(sem: &crate::sem::Sem) -> Vec<(String, String, String)> {
    let mut written: HashSet<String> = HashSet::new();
    for t in std::iter::once(sem.objtree.root()).chain(sem.objtree.iter_types()) {
        for (_, tp) in t.get().procs.iter() {
            for v in &tp.value {
                let Some(code) = v.code.as_ref() else { continue };
                crate::sem::ast::walk_block(code, &mut |e, _| {
                    let Expression::AssignOp { lhs, .. } = e else { return };
                    let Expression::Base { term, follow } = &**lhs else { return };
                    match follow.last().map(|x| &x.elem) {
                        Some(Follow::Field(_, n)) => {
                            written.insert(n.to_string());
                        }
                        None => {
                            if let Term::Ident(n) = &term.elem {
                                written.insert(n.to_string());
                            }
                        }
                        _ => {}
                    }
                });
            }
        }
    }
    // Per var name, over every type that declares or overrides one: (a proc literal seen, every value a proc literal or null).
    let mut by_name: std::collections::HashMap<String, (bool, bool)> = std::collections::HashMap::new();
    for t in sem.objtree.iter_types() {
        for (name, v) in &t.get().vars {
            let e = by_name.entry(name.to_string()).or_insert((false, true));
            match v.value.expression.as_ref() {
                None => {}
                Some(x) if is_null(x) => {}
                Some(x) if proc_ref(x) => e.0 = true,
                Some(_) => e.1 = false,
            }
        }
    }
    let mut out = Vec::new();
    for t in sem.objtree.iter_types() {
        for (name, v) in &t.get().vars {
            if v.declaration.is_none() || written.contains(name.as_str()) {
                continue;
            }
            if by_name.get(name.as_str()).is_some_and(|(lit, fits)| *lit && *fits) {
                out.push((t.get().path.clone(), name.to_string(), String::new()));
            }
        }
    }
    out
}

/// The typed locals of a block, nested blocks included: (name, type path).
fn local_types(b: &Block, out: &mut Vec<(String, String)>) {
    for st in b.iter() {
        let mut one = |name: &str, vt: &dreammaker::ast::VarType| {
            if !vt.type_path.is_empty() {
                out.push((name.to_string(), format!("/{}", vt.type_path.join("/"))));
            }
        };
        match &st.elem {
            Statement::Var(v) => one(&v.name, &v.var_type),
            Statement::Vars(vs) => {
                for v in vs.iter() {
                    one(&v.name, &v.var_type);
                }
            }
            // `for(var/datum/io_job/J as anything in L)`: the loop's own typed var.
            Statement::ForList(f) => {
                if let Some(vt) = &f.var_type {
                    one(f.name.as_str(), vt);
                }
            }
            Statement::ForKeyValue(f) => {
                if let Some(vt) = &f.var_type {
                    one(f.key.as_str(), vt);
                }
            }
            _ => {}
        }
        for nb in crate::sem::ast::stmt_blocks(&st.elem) {
            local_types(nb, out);
        }
    }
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
        let slots = declared_slots(cx.tree, &sem);
        let (found, seen) = unproven(cx.tree, &sem);
        for (file, line, what) in found {
            out.site_in_msg("unproven", &file, line as usize, what);
        }
        for (file, line, what) in hand_built_cap_names(&sem) {
            out.site_in_msg("cap_name", &file, line as usize, what);
        }
        out.note(format!(
            "proc_slots: {seen} calls of {} slot proc(s): {}",
            slots.len(),
            slots.iter().map(|(p, s)| format!("{p}({})", s.slots.iter().map(|(_, n)| n.as_str()).collect::<Vec<_>>().join(", "))).collect::<Vec<_>>().join(", ")
        ));
    }
}

pub fn register(reg: &mut Registry) {
    reg.add(ProcSlots);
}
