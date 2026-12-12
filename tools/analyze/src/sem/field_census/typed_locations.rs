//! The typed-locations sidecar (doc/rewrite/proposals/typed_fields.md section 7b, decision 7): for each field, global, local, parameter
//! and return with a declared type, whether the store rule proved every value it can hold, written as a table only of the proven rows. The native
//! runtime reads it beside the image (`runtime/crates/type-infer`, `--typed`), and nothing at run time depends on an unproven declaration.
//!
//! The census alone proves a store against the declarations it reads (a store `x = y` is proven when `y`'s declaration fits `x`'s), so one
//! pass is only as sound as every declaration it trusts. The sidecar runs the census in a strict mode until nothing changes: every read
//! trusts only the locations the previous pass proved (the first pass trusts every declaration), a parameter only when every call the
//! census sees gives it a proven value and no call can reach it unseen ([`ParamStatic`]: one the host calls, an `arglist()` call, a proc
//! taken as a value while any raw `call()` can reach it), and a typed list's elements only when every element store into its location was judged and the list never escaped
//! (`list_elements.rs`). The fixed point is the greatest set
//! of declarations whose stores all hold given each other.
//!
//! Format (tab-separated, `#` lines are comments):
//!
//! ```text
//! #fluff-typed-locations 1
//! F <declaring type> <var> <kind>            a type var or static (a GLOB var: /datum/controller/global_vars)
//! G <name> <kind>                            a root global
//! L <owner type> <proc> <ordinal> <local> <kind>
//! A <owner type> <proc> <ordinal> <parameter> <kind>
//! R <owner type> <proc> <ordinal> <kind>
//! E F <declaring type> <var> <element type>       the elements of a proven list field (`var/list/T`): each a T or null
//! E G <name> <element type>
//! E L <owner type> <proc> <ordinal> <local> <element type>
//! E A <owner type> <proc> <ordinal> <parameter> <element type>   a proven parameter's list
//! ```
//!
//! `kind` is `num`, `text`, `path`, a type path (`/obj/item`, `/list`, `/alist`), or several joined by `|`; every row also allows null.
//! `ordinal` is the definition's place among the type's definitions of that proc name (`/obj/item/attack()` defined twice: 0 and 1), in
//! compile order; `/` is the owner of a global proc.

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::fmt::Write as _;

use dreammaker::ast::{Expression, Follow, Term};
use dreammaker::objtree::TypeRef;

use super::{Census, Decl, ElemLoc, InitKind, Scope, Shape, St, Verdict, Why};
use crate::sem::Sem;

/// The locations the previous strict pass did not prove: reads of them are unknown.
#[derive(Clone, Default, PartialEq, Eq)]
pub(super) struct Strict {
    /// (declaring type, var).
    pub fields: BTreeSet<(String, String)>,
    /// (proc name, parameter): a parameter some call or store of the previous pass gave a value it did not prove.
    pub params: BTreeSet<(String, String)>,
    /// Proc names whose parameters the previous pass saw a call it cannot bind (an `arglist()`, `..(args)`, a built name).
    pub procs: BTreeSet<String>,
    /// (owner, proc, ordinal, local).
    pub locals: HashSet<(String, String, usize, String)>,
    /// Proc name -> the owners of its definitions whose declared return is not proven.
    pub returns: BTreeMap<String, BTreeSet<String>>,
    /// List locations whose elements are not trusted (`list_elements.rs`).
    pub elems: BTreeSet<ElemLoc>,
}

/// What one walked definition came to.
#[derive(Default)]
pub(super) struct ProcFacts {
    /// Declared local -> (its declaration, every store proven).
    pub locals: BTreeMap<String, (Decl, bool)>,
    /// The declared return and whether every `return` was proven and nothing stored into `.`.
    pub ret: Option<(Decl, bool)>,
    /// Typed loop variables that filter (`for (var/T/x in L)` without `as anything`): a read after the test holds a `T`, so strict
    /// reads trust them, but the image stores every element into the variable before its `istype` test, so the variable's location
    /// holds other values and no sidecar row is written (the store check found 45 such locations).
    pub filtered: BTreeSet<String>,
    /// The definition's file, and for the `--why` report the first thing that kept each unproven local, and the return, unproven:
    /// (line, what; line 0 when it is not one store).
    pub file: String,
    pub local_why: BTreeMap<String, (u32, String)>,
    pub ret_why: Option<(u32, String)>,
    /// A definition with no declared return: every value its `return v` and `. = v` give, when each is known (`annotate_returns.rs`).
    pub inferred: Option<Vec<St>>,
}

/// What decides, before any pass, which parameters the strict census may ever trust (`Census::param_trusted`).
///
/// A parameter is keyed by its proc's name and its own name, across every definition of the name, because a call by name reaches
/// whichever definition its receiver dispatches to and the census does not always know the receiver: every definition must declare the
/// parameter alike (one declaration; a call by position needs the same place in every definition's list), its default must be null or a
/// literal that fits, and each call's argument for it is judged against that one declaration. A name is never trusted when a call can
/// reach it with arguments the census does not see: the host calls it (a verb, a built-in proc or an override of one, an operator, a
/// `typesof()` branch), a definition sits in a file the census does not walk (the test tree without `--with-tests`: every name such a file
/// calls), or the program takes it as a value (`PROC_REF()`, a proc path, a literal `call()` / `hascall()` name) while a raw call can reach
/// it. The reaching calls of a name taken as a value (runtime/docs/typed_contracts.md sections 8-9) are read from the code, so the rule
/// follows the code with no second change:
///
/// - a raw `call()` whose proc is neither a literal nor a plan dispatcher's `PLANNED_CALL()` nor the guard's own dispatch
///   (`code/engine/kernel/named_calls.dm`): an open site. While any is left (`open_sites`), every name taken as a value stays untrusted.
/// - the guard (`call_named()` and the admin's calls): it checks an argument only against a declared type `gens::callable_procs::
///   guard_check` returns; a typed parameter it does not check is untrusted.
/// - a plan dispatcher's `PLANNED_CALL()` (`gens::callable_procs::plan_dispatchers`): its arguments are judged against every name its
///   plan rows can hold, the names the code passes into a proc-ref slot of a slot proc of the dispatcher's file (`proc_slots`), a slot
///   forwarded from one slot proc to another included. A slot dispatcher's arguments that are its own parameters (`call_output()`'s
///   `arg`) are judged at each call of it instead, against the names its slot receives there.
/// - a literal `call(o, "x")` / `call(o, PROC_REF(x))` / `call(/proc/x)`: judged as a call of `x`.
pub(super) struct ParamStatic {
    pub never: HashSet<String>,
    /// (proc name, parameter) -> the one declaration every definition gives it.
    pub decl: HashMap<(String, String), Decl>,
    /// Proc name -> its parameters in order (the longest list; every definition's list is a beginning of it).
    pub order: HashMap<String, Vec<String>>,
    /// Proc names whose definitions place their parameters differently: an argument by position is not bound (the name is distrusted).
    pub unordered: HashSet<String>,
    /// Every typed parameter of a walked definition, for the count.
    pub typed: Vec<(String, String)>,
    /// The raw `call()` sites that can reach any name taken as a value with arguments nothing judges: (file, line).
    pub open_sites: Vec<(String, u32)>,
    /// The names taken as values that only the open sites keep untrusted.
    pub held_back: BTreeSet<String>,
    /// The plan dispatchers, as `(owner type, proc name)` (`/` owns a global proc) -> the names their `PLANNED_CALL()` can reach.
    pub dispatch: HashMap<(String, String), BTreeSet<String>>,
    /// Slot dispatcher name -> (its slot's index, the dispatched call's (argument index, the dispatcher's parameter it forwards)).
    pub forwards: HashMap<String, (usize, Vec<(usize, String)>)>,
    /// (slot proc name, slot index) -> the names the code passes into that slot.
    pub slot_names: HashMap<(String, usize), BTreeSet<String>>,
    /// Slot proc name -> its slots (index, parameter).
    pub slots: HashMap<String, Vec<(usize, String)>>,
}

impl ParamStatic {
    pub fn new(sem: &Sem, with_tests: bool) -> ParamStatic {
        let mut never: HashSet<String> = HashSet::new();
        let mut decl: HashMap<(String, String), Decl> = HashMap::new();
        let mut mixed: HashSet<(String, String)> = HashSet::new();
        let mut order: HashMap<String, Vec<String>> = HashMap::new();
        let mut unordered: HashSet<String> = HashSet::new();
        let mut typed = Vec::new();
        let (names, paths) = crate::dm::value_procs::callable_names(sem);
        // The names the program takes as values (a proc path's name included): untrusted below while any raw call is open.
        let mut callable: BTreeSet<String> = names.into_keys().collect();
        let mut branches: Vec<(String, String)> = Vec::new();
        for (owner, kind, name) in paths.into_keys() {
            if name.is_empty() {
                branches.push((owner, kind));
            } else {
                callable.insert(name);
            }
        }
        let skip = |f: &str| f.is_empty() || (!with_tests && (f.starts_with("code/tests/") || f.starts_with("code/tests\\")));
        let text_of = |f: &str| std::fs::read_to_string(sem.root.join(f)).ok();
        let (planned, slot_dispatchers) = crate::gens::callable_procs::plan_dispatchers(&text_of);
        let slots: HashMap<String, Vec<(usize, String)>> =
            crate::lints::proc_slots::declared_slots_in(sem, &text_of).into_iter().map(|(n, s)| (n, s.slots)).collect();
        let mut guard_unchecked: HashSet<(String, String)> = HashSet::new();
        let mut open_sites: Vec<(String, u32)> = Vec::new();
        let mut slot_names: HashMap<(String, usize), BTreeSet<String>> = HashMap::new();
        // (a slot proc's slot that forwards its value, the slot it forwards into).
        let mut slot_edges: Vec<((String, usize), (String, usize))> = Vec::new();
        // File -> the slot procs defined there; a plan dispatcher's (owner, name) -> its file.
        let mut slot_files: HashMap<String, BTreeSet<String>> = HashMap::new();
        let mut dispatcher_files: Vec<((String, String), String)> = Vec::new();
        let mut forward_args: HashMap<String, (usize, String, Vec<(usize, String)>)> = HashMap::new();
        for t in std::iter::once(sem.objtree.root()).chain(sem.objtree.iter_types()) {
            let tp = super::type_path(t);
            let in_branch = branches.iter().any(|(o, _)| tp == *o || (!t.is_root() && sem.is_subtype(&tp, o)));
            for (pname, procs) in &t.get().procs {
                if in_branch || pname.starts_with("operator") {
                    never.insert(pname.clone());
                }
                if let Some(d) = t.get_proc_declaration(pname) {
                    if d.location.is_builtins() || matches!(d.kind, dreammaker::ast::ProcDeclKind::Verb) {
                        never.insert(pname.clone());
                    }
                }
                for v in &procs.value {
                    if v.location.is_builtins() {
                        never.insert(pname.clone());
                        continue;
                    }
                    let file = sem.file_of(v.location).unwrap_or("");
                    if skip(file) {
                        never.insert(pname.clone());
                        if let Some(code) = v.code.as_ref() {
                            crate::sem::ast::walk_block(code, &mut |e, _| {
                                crate::sem::ast::calls_in(e, &mut |n, _| {
                                    never.insert(n.to_string());
                                });
                            });
                        }
                        continue;
                    }
                    let lit = if tp == "/" { format!("/proc/{pname}") } else { format!("{tp}/proc/{pname}") };
                    let is_dispatcher = planned.contains(&lit);
                    if is_dispatcher {
                        dispatcher_files.push(((tp.clone(), pname.clone()), file.to_string()));
                    }
                    if slots.contains_key(pname.as_str()) {
                        slot_files.entry(file.to_string()).or_default().insert(pname.clone());
                    }
                    // A slot dispatcher's own-slot call: which of its parameters it forwards to which argument of the called proc.
                    let own_slot = slot_dispatchers.iter().find(|(d, _, _, _, _)| *d == lit).and_then(|(_, pos, _, _, _)| v.parameters.get(pos - 1).map(|p| (pos - 1, p.name.to_string())));
                    let own_slots: Vec<(usize, String)> = slots.get(pname.as_str()).cloned().unwrap_or_default();
                    if let Some(code) = v.code.as_ref() {
                        crate::sem::ast::walk_block(code, &mut |e, line| {
                            let Expression::Base { term, follow } = e else { return };
                            let mut calls: Vec<(&str, &[Expression])> = Vec::new();
                            match &term.elem {
                                Term::Call(n, args) | Term::GlobalCall(n, args) => calls.push((n.as_str(), args)),
                                Term::DynamicCall(a, b) => {
                                    let slot_call = own_slot.as_ref().filter(|(_, sp)| a.last().and_then(crate::sem::ast::as_ident) == Some(sp.as_str()));
                                    if let Some((si, sp)) = slot_call {
                                        let fwd: Vec<(usize, String)> = b
                                            .iter()
                                            .enumerate()
                                            .filter_map(|(i, x)| crate::sem::ast::as_ident(x).filter(|q| v.parameters.iter().any(|p| p.name.as_str() == *q)).map(|q| (i, q.to_string())))
                                            .collect();
                                        forward_args.insert(pname.clone(), (*si, sp.clone(), fwd));
                                    }
                                    let literal = a.last().is_some_and(|x| literal_proc_names(x).is_some() || built_name(x));
                                    if !is_dispatcher && !literal && file != GUARD_HOME {
                                        open_sites.push((file.to_string(), line));
                                    }
                                }
                                _ => {}
                            }
                            for f in follow.iter() {
                                if let Follow::Call(_, n, args) = &f.elem {
                                    calls.push((n.as_str(), args));
                                }
                            }
                            // What a call passes into a proc-ref slot: a proc name, or the calling proc's own slot (forwarded).
                            for (n, args) in calls {
                                let Some(want) = slots.get(n) else { continue };
                                for (si, sp) in want {
                                    let Some(x) = arg_for(args, *si, sp) else { continue };
                                    if let Some(found) = literal_proc_names(x) {
                                        slot_names.entry((n.to_string(), *si)).or_default().extend(found);
                                    } else if let Some((ci, _)) = crate::sem::ast::as_ident(x).and_then(|q| own_slots.iter().find(|(_, c)| c == q)) {
                                        slot_edges.push(((pname.clone(), *ci), (n.to_string(), *si)));
                                    }
                                }
                            }
                        });
                    }
                    let list: Vec<String> = v.parameters.iter().map(|p| p.name.to_string()).collect();
                    match order.get_mut(pname.as_str()) {
                        None => {
                            order.insert(pname.clone(), list);
                        }
                        Some(o) => {
                            let n = o.len().min(list.len());
                            if o[..n] != list[..n] {
                                // Definitions that place their parameters differently (each request type's `request_set()`): a call by
                                // position cannot be bound, a call by name still is.
                                unordered.insert(pname.clone());
                            } else if list.len() > o.len() {
                                *o = list;
                            }
                        }
                    }
                    for p in v.parameters.iter() {
                        let key = (pname.clone(), p.name.to_string());
                        let d = super::decl_of_vartype(&p.var_type, p.input_type.unwrap_or_default());
                        if !matches!(d, Decl::Untyped(_)) {
                            typed.push(key.clone());
                            if callable.contains(pname.as_str()) && crate::gens::callable_procs::guard_check(sem, p).is_none() {
                                guard_unchecked.insert(key.clone());
                            }
                        }
                        let default_fits = match p.default.as_ref() {
                            None => true,
                            Some(e) if super::is_null_expr(e) => true,
                            Some(e) => matches!((&d, e.as_term()), (Decl::Num, Some(Term::Int(_) | Term::Float(_))) | (Decl::Text, Some(Term::String(_)))),
                        };
                        if !default_fits || matches!(d, Decl::Untyped(_)) {
                            mixed.insert(key.clone());
                        }
                        match decl.get(&key) {
                            Some(prev) if *prev != d => {
                                mixed.insert(key);
                            }
                            Some(_) => {}
                            None => {
                                decl.insert(key, d);
                            }
                        }
                    }
                }
            }
        }
        // A forwarded slot holds every name passed into the slot it is passed from.
        loop {
            let mut grew = false;
            for (from, to) in &slot_edges {
                let add: Vec<String> = slot_names.get(from).map(|s| s.iter().cloned().collect()).unwrap_or_default();
                let into = slot_names.entry(to.clone()).or_default();
                for n in add {
                    grew |= into.insert(n);
                }
            }
            if !grew {
                break;
            }
        }
        let mut dispatch: HashMap<(String, String), BTreeSet<String>> = HashMap::new();
        for (key, file) in dispatcher_files {
            let names = dispatch.entry(key).or_default();
            for sp in slot_files.get(&file).into_iter().flatten() {
                for (si, _) in slots.get(sp).into_iter().flatten() {
                    names.extend(slot_names.get(&(sp.clone(), *si)).into_iter().flatten().cloned());
                }
            }
        }
        let forwards: HashMap<String, (usize, Vec<(usize, String)>)> = forward_args.into_iter().map(|(n, (si, _, f))| (n, (si, f))).collect();
        let held_back: BTreeSet<String>;
        if open_sites.is_empty() {
            // Every call of a name taken as a value is judged (a static or literal call, a plan dispatcher's) or checked by the guard.
            held_back = BTreeSet::new();
            mixed.extend(guard_unchecked);
        } else {
            held_back = callable.iter().filter(|n| !never.contains(*n)).cloned().collect();
            never.extend(callable);
        }
        open_sites.sort();
        open_sites.dedup();
        for k in mixed {
            decl.remove(&k);
        }
        let slots = slots.into_iter().collect();
        ParamStatic { never, decl, order, unordered, typed, open_sites, held_back, dispatch, forwards, slot_names, slots }
    }
}

/// The guard's own dispatch: its `call()` runs only what the guard admitted (`call_named()`, the admin's calls).
const GUARD_HOME: &str = "code/engine/kernel/named_calls.dm";

/// The proc names a `call()`'s proc argument (or a proc-ref slot's value) spells: a text, `nameof(.proc/x)` (`PROC_REF()`,
/// `TYPE_PROC_REF()`), a proc path (`GLOBAL_PROC_REF()`), null (none), or a `?:` of them. None when it is not a literal.
pub(super) fn literal_proc_names(e: &Expression) -> Option<Vec<String>> {
    let e = crate::sem::ast::strip_parens(e);
    if let Expression::TernaryOp { if_, else_, .. } = e {
        let mut a = literal_proc_names(if_)?;
        a.extend(literal_proc_names(else_)?);
        return Some(a);
    }
    match e.as_term()? {
        Term::String(s) => Some(vec![s.to_string()]),
        Term::Null => Some(Vec::new()),
        Term::Prefab(p) => proc_name_of(p).map(|n| vec![n]),
        Term::Call(n, args) if n.as_str() == "nameof" && args.len() == 1 => match crate::sem::ast::strip_parens(&args[0]).as_term()? {
            Term::Prefab(p) => proc_name_of(p).map(|n| vec![n]),
            _ => None,
        },
        _ => None,
    }
}

/// `"set_[v]"`: a name built from a literal beginning; the census distrusts every proc of that beginning (`Strict::procs`).
fn built_name(e: &Expression) -> bool {
    matches!(crate::sem::ast::strip_parens(e).as_term(), Some(Term::InterpString(lead, _)) if !lead.is_empty())
}

/// The proc name of a proc or verb path (`/proc/x`, `/T/proc/x`, `.proc/x`).
fn proc_name_of(p: &dreammaker::ast::Prefab) -> Option<String> {
    let segs: Vec<&str> = p.path.iter().map(|(_, n)| n.as_str()).collect();
    let i = segs.iter().position(|s| *s == "proc" || *s == "verb")?;
    (i + 2 == segs.len()).then(|| segs[i + 1].to_string())
}

/// A call's argument for parameter `name` at place `pos`: by name, else by position.
pub(super) fn arg_for<'a>(args: &'a [Expression], pos: usize, name: &str) -> Option<&'a Expression> {
    for a in args {
        if let Expression::AssignOp { op: dreammaker::ast::AssignOp::Assign, lhs, rhs } = a {
            match lhs.as_term() {
                Some(Term::Ident(n)) if n.as_str() == name => return Some(rhs),
                Some(Term::String(n)) if n.as_str() == name => return Some(rhs),
                _ => {}
            }
        }
    }
    args.get(pos).filter(|a| !matches!(a, Expression::AssignOp { op: dreammaker::ast::AssignOp::Assign, .. }))
}

impl Strict {
    pub fn field_trusted(&self, c: &Census<'_>, owner: &str, name: &str) -> bool {
        match c.index.get(&(owner.to_string(), name.to_string())) {
            Some(_) => !self.fields.contains(&(owner.to_string(), name.to_string())),
            // A built-in var: the host-kept ones read by their kind before trust is asked (`host_kind`); no other is trusted.
            None => false,
        }
    }

    /// Whether a call of `name` resolved on `t` may reach a definition whose return is not proven: one on a type `t` inherits it from or
    /// on a subtype of `t` (an override the call dispatches to).
    pub fn return_distrusted(&self, c: &Census<'_>, t: TypeRef<'_>, name: &str) -> bool {
        let Some(owners) = self.returns.get(name) else { return false };
        owners.iter().any(|o| {
            if o == "/" {
                return t.is_root();
            }
            match c.sem.ty(o) {
                Some(ot) => t.is_subtype_of(ot.get()) || ot.is_subtype_of(t.get()),
                None => true,
            }
        })
    }
}

impl Strict {
    /// Whether `..()` in definition `ordinal` of `name` on `t` may run a definition whose return is not proven: an earlier definition on
    /// `t` itself (keyed by owner, so any when this is not the first) or one on a type `t` inherits from.
    pub fn parent_return_distrusted(&self, c: &Census<'_>, t: TypeRef<'_>, name: &str, ordinal: usize) -> bool {
        let Some(owners) = self.returns.get(name) else { return false };
        let own = super::type_path(t);
        owners.iter().any(|o| {
            if *o == own {
                return ordinal > 0;
            }
            if o == "/" {
                return false;
            }
            match c.sem.ty(o) {
                Some(ot) => t.is_subtype_of(ot.get()),
                None => true,
            }
        })
    }
}

/// A list read without its element type (the strict pass trusts no element).
pub(super) fn without_elements(v: Vec<St>) -> Vec<St> {
    v.into_iter().map(|s| if let St::List(Some(_)) = s { St::List(None) } else { s }).collect()
}

/// The row kind of a declaration, or None when it declares nothing the sidecar carries.
fn kind_of(d: &Decl, annotated: bool) -> Option<String> {
    Some(match d {
        Decl::Num => "num".into(),
        Decl::Text => "text".into(),
        Decl::Obj(p) => p.clone(),
        Decl::List(_) => "/list".into(),
        Decl::Alist => "/alist".into(),
        Decl::Untyped(Some(InitKind::Path)) if annotated => "path".into(),
        Decl::OneOf(ds) if annotated => {
            let ks: Option<Vec<String>> = ds.iter().map(|d| kind_of(d, true)).collect();
            ks?.join("|")
        }
        _ => return None,
    })
}

/// Whether field `i` is proven: it declares a kind, every store into it was proven, its by-name and tracked setter bodies proved theirs,
/// and nothing stores into a var of its name blind or behind the census's back.
fn field_proven(c: &Census<'_>, i: usize) -> Option<String> {
    let f = &c.fields[i];
    let kind = kind_of(&f.decl, f.shape == Shape::Schema)?;
    let all_proven = f.verdicts.keys().all(|v| *v == Verdict::Proven);
    (all_proven && f.boundary_ok && !c.blind_store_names.contains(&f.name) && !c.blind_bad.contains_key(&i) && !c.blind_fields.contains(&i)).then_some(kind)
}

/// The next pass's distrust from a finished pass.
fn distrust_of(c: &Census<'_>) -> Strict {
    let mut st = Strict::default();
    for (i, f) in c.fields.iter().enumerate() {
        if field_proven(c, i).is_none() {
            st.fields.insert((f.owner.clone(), f.name.clone()));
        }
    }
    st.params.extend(c.param_bad.iter().cloned());
    st.elems.extend(c.elem_bad.iter().cloned());
    st.procs.extend(c.procs_bad.iter().cloned());
    if let Some(ps) = &c.param_static {
        for (name, _) in ps.decl.keys() {
            if c.prefix_bad.iter().any(|pre| name.starts_with(pre.as_str())) {
                st.procs.insert(name.clone());
            }
        }
    }
    for ((owner, pname, ord), facts) in &c.proc_facts {
        for (n, (_, ok)) in &facts.locals {
            if !ok {
                st.locals.insert((owner.clone(), pname.clone(), *ord, n.clone()));
            }
        }
    }
    // Returns: a walked definition by its facts; one the census did not walk (a test file, when tests are left out) is not proven; one
    // with no body returns null.
    let sem = c.sem;
    for t in std::iter::once(sem.objtree.root()).chain(sem.objtree.iter_types()) {
        for (pname, tp) in &t.get().procs {
            if t.get_proc_declaration(pname).and_then(|d| super::return_st(&d.return_type)).is_none() {
                continue;
            }
            for (i, pv) in tp.value.iter().enumerate() {
                if pv.location.is_builtins() || pv.code.is_none() {
                    continue;
                }
                let ok = c.proc_facts.get(&(super::type_path(t), pname.clone(), i)).and_then(|f| f.ret.as_ref()).is_some_and(|(_, ok)| *ok);
                if !ok {
                    st.returns.entry(pname.clone()).or_default().insert(super::type_path(t));
                }
            }
        }
    }
    st
}

/// What the sidecar holds, with the counts for its header and the report.
pub struct Sidecar {
    pub text: String,
    pub passes: usize,
    /// (class, proven, declared).
    pub counts: Vec<(&'static str, usize, usize)>,
    /// The `--why` report: each declared location left unproven and the first thing that keeps it so (`why_report`).
    pub why: String,
}

/// Runs the strict census to its fixed point: the last pass, the distrust it was run with (which it reproduces), the parameter facts and
/// the number of passes.
pub(super) fn fixpoint(sem: &Sem, with_tests: bool) -> (Census<'_>, Strict, std::rc::Rc<ParamStatic>, usize) {
    let mut strict = Strict::default();
    let mut passes = 0;
    let ps = std::rc::Rc::new(ParamStatic::new(sem, with_tests));
    // The typed lists the program reaches by name: never element-trusted (`by_name.rs`); test code counts, as for the by-name setters.
    let c = loop {
        passes += 1;
        let mut c = Census::new(sem, with_tests, false);
        c.strict = Some(strict.clone());
        c.param_static = Some(ps.clone());
        c.run_passes();
        // After the fields are declared: the typed lists reached by name.
        let named: Vec<(ElemLoc, Why)> = c
            .fields
            .iter()
            .filter(|f| matches!(f.decl, Decl::List(Some(_))) && sem.reached_by_name(&f.owner, &f.name))
            .map(|f| (ElemLoc::Field(f.owner.clone(), f.name.clone()), Why::ReachedByName))
            .collect();
        c.note_elem_bad(named, None);
        let next = distrust_of(&c);
        // Distrust only grows from pass to pass (a read that becomes unknown can only make a store unproven), so this ends.
        if next == strict || passes >= 64 {
            break c;
        }
        strict = next;
    };
    (c, strict, ps, passes)
}

/// Runs the strict census to its fixed point and writes the proven rows.
pub fn typed_locations(sem: &Sem, with_tests: bool) -> Sidecar {
    let (c, strict, ps, passes) = fixpoint(sem, with_tests);
    let mut rows: Vec<String> = Vec::new();
    let (mut f_ok, mut f_all, mut g_ok, mut g_all) = (0, 0, 0, 0);
    let (mut e_ok, mut e_all, mut e_named) = (0, 0, 0);
    // Why each untrusted list location is: (label -> locations, locations with that reason alone).
    let mut blocked: BTreeMap<&'static str, (usize, usize)> = BTreeMap::new();
    let mut block = |unproven: bool, loc: &ElemLoc| {
        let mut why: Vec<&'static str> = c.elem_why.get(loc).map(|w| w.iter().map(|w| w.label()).collect()).unwrap_or_default();
        if unproven {
            why.push("location unproven");
        }
        if why.is_empty() {
            why.push("unrecorded");
        }
        let alone = why.len() == 1;
        for w in why {
            let e = blocked.entry(w).or_default();
            e.0 += 1;
            if alone {
                e.1 += 1;
            }
        }
    };
    for (i, f) in c.fields.iter().enumerate() {
        if kind_of(&f.decl, f.shape == Shape::Schema).is_none() {
            continue;
        }
        let global = f.scope == Scope::RootGlobal;
        if global { g_all += 1 } else { f_all += 1 }
        if let Decl::List(Some(e)) = &f.decl {
            e_all += 1;
            if sem.reached_by_name(&f.owner, &f.name) {
                e_named += 1;
            }
            let loc = ElemLoc::Field(f.owner.clone(), f.name.clone());
            if field_proven(&c, i).is_some() && !c.elem_bad.contains(&loc) {
                e_ok += 1;
                rows.push(if global { format!("E\tG\t{}\t{e}", f.name) } else { format!("E\tF\t{}\t{}\t{e}", f.owner, f.name) });
            } else {
                block(field_proven(&c, i).is_none(), &loc);
            }
        }
        if let Some(k) = field_proven(&c, i) {
            if global {
                g_ok += 1;
                rows.push(format!("G\t{}\t{k}", f.name));
            } else {
                f_ok += 1;
                rows.push(format!("F\t{}\t{}\t{k}", f.owner, f.name));
            }
        }
    }
    let (mut l_ok, mut l_all, mut r_ok, mut r_all) = (0, 0, 0, 0);
    let mut facts: Vec<_> = c.proc_facts.iter().collect();
    facts.sort_by(|a, b| a.0.cmp(b.0));
    for ((owner, pname, ord), pf) in facts {
        for (n, (d, ok)) in &pf.locals {
            let Some(k) = kind_of(d, false) else { continue };
            l_all += 1;
            if *ok && !pf.filtered.contains(n) {
                l_ok += 1;
                rows.push(format!("L\t{owner}\t{pname}\t{ord}\t{n}\t{k}"));
            }
            if let Decl::List(Some(e)) = d {
                e_all += 1;
                let loc = ElemLoc::Local(owner.clone(), pname.clone(), *ord, n.clone());
                if *ok && !pf.filtered.contains(n) && !c.elem_bad.contains(&loc) {
                    e_ok += 1;
                    rows.push(format!("E\tL\t{owner}\t{pname}\t{ord}\t{n}\t{e}"));
                } else {
                    block(!*ok || pf.filtered.contains(n), &loc);
                }
            }
        }
        if let Some((d, ok)) = &pf.ret {
            let Some(k) = kind_of(d, false) else { continue };
            r_all += 1;
            if *ok && !strict.returns.get(pname).is_some_and(|o| o.contains(owner)) {
                r_ok += 1;
                rows.push(format!("R\t{owner}\t{pname}\t{ord}\t{k}"));
            }
        }
    }
    // The trusted parameters, a row per definition (every definition of the name declares the parameter alike).
    for t in std::iter::once(sem.objtree.root()).chain(sem.objtree.iter_types()) {
        let owner = super::type_path(t);
        for (pname, procs) in &t.get().procs {
            for (ord, v) in procs.value.iter().enumerate() {
                if v.location.is_builtins() || sem.file_of(v.location).map_or(true, |f| !with_tests && f.starts_with("code/tests/")) {
                    continue;
                }
                for p in v.parameters.iter() {
                    if !c.param_trusted(pname, &p.name) {
                        continue;
                    }
                    let d = super::decl_of_vartype(&p.var_type, p.input_type.unwrap_or_default());
                    if let Some(k) = kind_of(&d, false) {
                        rows.push(format!("A\t{owner}\t{pname}\t{ord}\t{}\t{k}", p.name));
                    }
                    if let Decl::List(Some(e)) = &d {
                        if !c.elem_bad.contains(&ElemLoc::Param(pname.clone(), p.name.to_string())) {
                            rows.push(format!("E\tA\t{owner}\t{pname}\t{ord}\t{}\t{e}", p.name));
                        }
                    }
                }
            }
        }
    }
    let p_ok = ps.typed.iter().filter(|(n, p)| c.param_trusted(n, p)).count();
    let counts = vec![("fields", f_ok, f_all), ("globals", g_ok, g_all), ("locals", l_ok, l_all), ("returns", r_ok, r_all), ("params", p_ok, ps.typed.len()), ("elements", e_ok, e_all), ("elements reached by name", e_named, e_all)];
    let mut text = String::new();
    let _ = writeln!(text, "#fluff-typed-locations 1");
    let _ = writeln!(text, "#source analyze sem typed-locations; tests {}; {passes} strict passes", if with_tests { "included" } else { "left out" });
    for (k, ok, all) in &counts {
        let _ = writeln!(text, "#proven {k} {ok} of {all}");
    }
    for (why, (n, alone)) in &blocked {
        let _ = writeln!(text, "#elements blocked {why}: {n} (alone {alone})");
    }
    // How the reached names get in, by the proc that keeps them or takes them (the 16 commonest).
    let mut how: BTreeMap<&str, usize> = BTreeMap::new();
    for h in sem.name_facts().how.values() {
        *how.entry(h.as_str()).or_default() += 1;
    }
    let mut how: Vec<(&str, usize)> = how.into_iter().collect();
    how.sort_by(|a, b| b.1.cmp(&a.1).then(a.0.cmp(b.0)));
    for (h, n) in how.iter().take(16) {
        let _ = writeln!(text, "#reached names {h}: {n}");
    }
    let _ = writeln!(text, "#params: a typed parameter is proven when every argument any call that can reach it gives it is (ParamStatic)");
    let _ = writeln!(
        text,
        "#params open calls {}: raw call() sites that keep {} names taken as values untrusted{}",
        ps.open_sites.len(),
        ps.held_back.len(),
        ps.open_sites.iter().take(12).map(|(f, l)| format!(" {f}:{l}")).collect::<String>()
    );
    for r in rows {
        let _ = writeln!(text, "{r}");
    }
    let why = why_report(&c, &strict, &ps, with_tests);
    Sidecar { text, passes, counts, why }
}

/// For each declared location the fixed point left unproven, the first site that keeps it so, one tab-separated row each, after a
/// count of the reasons per class. A reason `a typed location not proven` (or `a typed parameter not proven`) is a cascade: the value
/// is read from another unproven location, so fixing that one may prove this one too.
///
/// ```text
/// F <declaring type> <var> <file>:<line> <reason>
/// L <owner> <proc> <ordinal> <local> <file>:<line> <reason>
/// R <owner> <proc> <ordinal> <file>:<line> <reason>
/// A <proc> <parameter> <file>:<line> <reason>        (where a call or store gave it an unproven value, when one did)
/// E <location> <why> <file>:<line>
/// ```
fn why_report(c: &Census<'_>, strict: &Strict, ps: &ParamStatic, with_tests: bool) -> String {
    let mut rows: Vec<(&'static str, String, String)> = Vec::new();
    // Fields: the first store not proven, else what else keeps it.
    let mut first: HashMap<&str, (&str, u32, Verdict)> = HashMap::new();
    for site in &c.sites {
        if site.verdict != Verdict::Proven && site.target.contains('.') && !matches!(site.stage, "local" | "argument" | "return") && !site.stage.starts_with("src") {
            first.entry(site.target.as_str()).or_insert((site.file.as_str(), site.line, site.verdict));
        }
    }
    for (i, f) in c.fields.iter().enumerate() {
        if kind_of(&f.decl, f.shape == Shape::Schema).is_none() || field_proven(c, i).is_some() {
            continue;
        }
        let target = format!("{}.{}", f.owner, f.name);
        let (at, reason) = match first.get(target.as_str()) {
            Some((file, line, Verdict::ListOpNullable)) => (format!("{file}:{line}"), format!("{}: {}", super::verdict_label(Verdict::ListOpNullable), c.null_cause(i))),
            Some((file, line, v)) => (format!("{file}:{line}"), super::verdict_label(*v)),
            None if !f.boundary_ok => (format!("{}:{}", f.file, f.line), "the by-name or tracked setter body".into()),
            None if c.blind_fields.contains(&i) => (format!("{}:{}", f.file, f.line), "written by the host (`>>`, `&`)".into()),
            None => match c.blind_bad.get(&i) {
                Some((file, line)) => (format!("{file}:{line}"), "a store of its name through an unknown receiver or `:` of a value that may not fit".into()),
                None => (format!("{}:{}", f.file, f.line), "its name written by the host through an unknown receiver (`>>`, `&`)".into()),
            },
        };
        rows.push(("F", format!("F\t{}\t{}\t{at}\t{reason}", f.owner, f.name), reason));
    }
    let mut facts: Vec<_> = c.proc_facts.iter().collect();
    facts.sort_by(|a, b| a.0.cmp(b.0));
    for ((owner, pname, ord), pf) in facts {
        for (n, (d, ok)) in &pf.locals {
            if kind_of(d, false).is_none() || (*ok && !pf.filtered.contains(n)) {
                continue;
            }
            let (line, reason) = match pf.local_why.get(n) {
                Some((l, r)) => (*l, r.clone()),
                None => (0, "a filtering loop variable (`for (var/T x in L)`)".into()),
            };
            rows.push(("L", format!("L\t{owner}\t{pname}\t{ord}\t{n}\t{}:{line}\t{reason}", pf.file), reason));
        }
        if let Some((d, ok)) = &pf.ret {
            if kind_of(d, false).is_none() {
                continue;
            }
            let reason = match (&pf.ret_why, *ok) {
                (Some((l, r)), _) => Some((*l, r.clone())),
                (None, true) if strict.returns.get(pname).is_some_and(|o| o.contains(owner)) => Some((0, "distrusted by an earlier pass".into())),
                _ => None,
            };
            if let Some((line, reason)) = reason {
                rows.push(("R", format!("R\t{owner}\t{pname}\t{ord}\t{}:{line}\t{reason}", pf.file), reason));
            }
        }
    }
    let mut typed: Vec<&(String, String)> = ps.typed.iter().collect();
    typed.sort();
    typed.dedup();
    for (pname, p) in typed {
        if c.param_trusted(pname, p) {
            continue;
        }
        let key = (pname.clone(), p.clone());
        let reason = if ps.never.contains(pname) {
            if ps.held_back.contains(pname) { "taken as a value while a raw call() is open" } else { "called by the host or unseen" }
        } else if !ps.decl.contains_key(&key) {
            "declared differently across definitions"
        } else if strict.procs.contains(pname) {
            "a call the census cannot bind (arglist, ..(args), a built name)"
        } else {
            "a call or store gives it a value not proven"
        };
        let at = c.param_bad_at.get(&key).map(|(f, l)| format!("{f}:{l}")).unwrap_or_default();
        rows.push(("A", format!("A\t{pname}\t{p}\t{at}\t{reason}"), reason.to_string()));
    }
    let mut elems: Vec<(&ElemLoc, &BTreeSet<Why>)> = c.elem_why.iter().collect();
    elems.sort();
    for (loc, whys) in elems {
        let name = match loc {
            ElemLoc::Field(o, n) => format!("{o}.{n}"),
            ElemLoc::Local(o, p, i, n) => format!("{o}/proc/{p}#{i} {n}"),
            ElemLoc::Param(p, n) => format!("{p}({n})"),
        };
        for w in whys {
            let at = c.elem_at.get(&(loc.clone(), *w)).map(|(f, l)| format!("{f}:{l}")).unwrap_or_default();
            rows.push(("E", format!("E\t{name}\t{}\t{at}", w.label()), w.label().to_string()));
        }
    }
    let mut text = String::new();
    let _ = writeln!(text, "#fluff-typed-why 1 (tests {})", if with_tests { "included" } else { "left out" });
    let mut counts: BTreeMap<(&str, &str), usize> = BTreeMap::new();
    for (k, _, r) in &rows {
        *counts.entry((k, r.as_str())).or_default() += 1;
    }
    let mut counts: Vec<_> = counts.into_iter().collect();
    counts.sort_by(|a, b| a.0 .0.cmp(b.0 .0).then(b.1.cmp(&a.1)));
    for ((k, r), n) in counts {
        let _ = writeln!(text, "#{k} {n}\t{r}");
    }
    // The raw `call()` sites that keep every name taken as a value untrusted (`ParamStatic::open_sites`).
    for (f, l) in &ps.open_sites {
        let _ = writeln!(text, "#open call {f}:{l}");
    }
    for (_, row, _) in rows {
        let _ = writeln!(text, "{row}");
    }
    text
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn row_kinds_come_only_from_declarations() {
        assert_eq!(kind_of(&Decl::Num, false).as_deref(), Some("num"));
        assert_eq!(kind_of(&Decl::Obj("/obj/item".into()), false).as_deref(), Some("/obj/item"));
        assert_eq!(kind_of(&Decl::List(Some("/obj".into())), false).as_deref(), Some("/list"));
        // An initializer's kind is no declaration; an annotation's path or union is.
        assert_eq!(kind_of(&Decl::Untyped(Some(InitKind::Num)), true), None);
        assert_eq!(kind_of(&Decl::Untyped(Some(InitKind::Path)), false), None);
        assert_eq!(kind_of(&Decl::Untyped(Some(InitKind::Path)), true).as_deref(), Some("path"));
        assert_eq!(kind_of(&Decl::OneOf(vec![Decl::Num, Decl::Text]), true).as_deref(), Some("num|text"));
        assert_eq!(kind_of(&Decl::OneOf(vec![Decl::Num, Decl::Untyped(None)]), true), None);
    }

    #[test]
    fn strict_reads_drop_list_elements() {
        assert_eq!(without_elements(vec![St::List(Some("/obj".into())), St::Null]), vec![St::List(None), St::Null]);
    }
}
