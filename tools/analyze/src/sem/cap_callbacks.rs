//! Callback fields of capability definitions (runtime/docs/typed_contracts.md section 10): a capability's parameter that names a proc of its
//! holder (`fabricator(build_time = PROC_REF(design_build_time))`), read as the name of a guarded call (`call_named(M, build_time, D)`).
//!
//! A field is a callback field when the capability's own procs pass it as the name of `call_named()` / `call_named_list()` or as the proc
//! of `holder_call()` (a planned call whose slot a callback field proves), and every
//! value the program gives it is a proc reference or null: each call of the capability's constructor (the generated `/proc/<cap>(...)`
//! whose body is `return cap_construct(KEY, /datum/capability/T, list(<its parameters>), ...)`) passes `PROC_REF(x)` or nothing for it, no
//! type overrides its initial value, and nothing assigns it. Its names are then the closed set of those references. The by-name boundary
//! enforces the set (`gens/var_setters.rs`: the field's branch of `set_var_by_name()` refuses any other name, so neither the
//! constructor's by-name write nor an admin's edit can store another), and the typed-fields census reads a guarded call by such a field
//! as a call of exactly those procs (`field_census.rs`, `callback_return`).

use std::collections::{BTreeMap, BTreeSet};

use dreammaker::ast::{AssignOp, Expression, Follow, Statement, Term};

use super::Sem;

/// (capability type, field) -> the names of the procs its values reference.
pub type CallbackFields = BTreeMap<(String, String), BTreeSet<String>>;

/// The proc name a `PROC_REF(x)` / `TYPE_PROC_REF(T, x)` value spells (`nameof(.proc/x)`), or None.
pub(crate) fn proc_ref_name(e: &Expression) -> Option<String> {
    let Expression::Base { term, follow } = super::ast::strip_parens(e) else { return None };
    if !follow.is_empty() {
        return None;
    }
    let Term::Call(n, args) = &term.elem else { return None };
    if n.as_str() != "nameof" || args.len() != 1 {
        return None;
    }
    let Expression::Base { term: at, .. } = super::ast::strip_parens(&args[0]) else { return None };
    let Term::Prefab(p) = &at.elem else { return None };
    let i = p.path.iter().position(|(_, n)| n == "proc")?;
    p.path.get(i + 1).map(|(_, n)| n.to_string())
}

/// The declared type path of every typed local of a block, nested blocks included.
fn local_types(b: &dreammaker::ast::Block, out: &mut BTreeMap<String, String>) {
    for st in b.iter() {
        let vars: Vec<&dreammaker::ast::VarStatement> = match &st.elem {
            Statement::Var(v) => vec![&**v],
            Statement::Vars(vs) => vs.iter().collect(),
            _ => Vec::new(),
        };
        for v in vars {
            if !v.var_type.type_path.is_empty() {
                out.insert(v.name.to_string(), format!("/{}", v.var_type.type_path.join("/")));
            }
        }
        for nb in super::ast::stmt_blocks(&st.elem) {
            local_types(nb, out);
        }
    }
}

/// The name of every local a block declares, nested blocks included.
fn local_names(b: &dreammaker::ast::Block, out: &mut BTreeSet<String>) {
    for st in b.iter() {
        match &st.elem {
            Statement::Var(v) => {
                out.insert(v.name.to_string());
            }
            Statement::Vars(vs) => {
                for v in vs.iter() {
                    out.insert(v.name.to_string());
                }
            }
            _ => {}
        }
        for nb in super::ast::stmt_blocks(&st.elem) {
            local_names(nb, out);
        }
    }
}

fn is_null(e: &Expression) -> bool {
    matches!(super::ast::strip_parens(e).as_term(), Some(Term::Null))
}

/// The callback fields of the program's capability types.
pub fn callback_fields(sem: &Sem) -> CallbackFields {
    // Constructor name -> (capability type, its parameters in order).
    let mut ctors: BTreeMap<String, (String, Vec<String>)> = BTreeMap::new();
    let root = sem.objtree.root();
    for (pname, tp) in &root.get().procs {
        let Some(v) = tp.value.last() else { continue };
        let Some(code) = v.code.as_ref() else { continue };
        let Some(Statement::Return(Some(e))) = code.iter().map(|s| &s.elem).find(|s| !matches!(s, Statement::Setting { .. })) else { continue };
        let Some(("cap_construct", args)) = super::ast::as_call(e) else { continue };
        if args.len() < 3 {
            continue;
        }
        let Some(Term::Prefab(p)) = super::ast::strip_parens(&args[1]).as_term() else { continue };
        let ty: String = p.path.iter().map(|(_, n)| format!("/{n}")).collect();
        let Some(Term::List(items)) = super::ast::strip_parens(&args[2]).as_term() else { continue };
        let params: Vec<String> = v.parameters.iter().map(|p| p.name.to_string()).collect();
        let fits = items.len() == params.len() && items.iter().zip(&params).all(|(it, p)| super::ast::as_ident(it) == Some(p.as_str()));
        if fits {
            ctors.insert(pname.to_string(), (ty, params));
        }
    }
    // The fields each capability type's own procs pass as a guarded call's name.
    let mut wanted: BTreeSet<(String, String)> = BTreeSet::new();
    let cap_types: BTreeSet<String> = ctors.values().map(|(t, _)| t.clone()).collect();
    let mut assigned: BTreeSet<String> = BTreeSet::new();
    for t in sem.objtree.iter_types() {
        let path = t.get().path.clone();
        let owner = cap_types.iter().find(|c| path == **c || sem.is_subtype(&path, c)).cloned();
        for tp in t.get().procs.values() {
            for v in &tp.value {
                let Some(code) = v.code.as_ref() else { continue };
                // The generated setters (`set_var_by_name()`, the tracked setters) write every var: they are the boundary that enforces the set.
                let generated = sem.file_of(v.location).is_some_and(|f| f.starts_with("code/engine/_generated/") || f.starts_with("code/_generated/"));
                // The declared types of the proc's parameters and locals: `run.build_time = x` on a `datum/fab_run/run` is not the field.
                let mut typed: BTreeMap<String, String> = BTreeMap::new();
                for p in v.parameters.iter() {
                    if !p.var_type.type_path.is_empty() {
                        typed.insert(p.name.to_string(), format!("/{}", p.var_type.type_path.join("/")));
                    }
                }
                local_types(code, &mut typed);
                // Every local and parameter name, typed or not: `changed = TRUE` on a local is no store into the field.
                let mut locals: BTreeSet<String> = v.parameters.iter().map(|p| p.name.to_string()).collect();
                local_names(code, &mut locals);
                typed.insert("src".to_string(), if path.is_empty() { "/".to_string() } else { path.clone() });
                // A named argument (`f(build_time = x)`) is an AssignOp inside a call: not a store.
                let mut named_args: std::collections::HashSet<*const Expression> = std::collections::HashSet::new();
                let unrelated = |base: &str| {
                    typed.get(base).is_some_and(|bt| !cap_types.iter().any(|c| bt == c || sem.is_subtype(bt, c) || sem.is_subtype(c, bt)))
                };
                super::ast::walk_block(code, &mut |e, _| {
                    if let Expression::Base { term, follow } = e {
                        let mut mark = |args: &[Expression]| {
                            for a in args {
                                named_args.insert(a as *const Expression);
                            }
                        };
                        match &term.elem {
                            Term::Call(_, args) | Term::GlobalCall(_, args) | Term::List(args) => mark(args),
                            Term::NewPrefab { args: Some(args), .. } | Term::NewImplicit { args: Some(args) } => mark(args),
                            _ => {}
                        }
                        for f in follow.iter() {
                            if let Follow::Call(_, _, args) = &f.elem {
                                mark(args);
                            }
                        }
                    }
                    if generated || named_args.contains(&(e as *const Expression)) {
                        // not a store
                    } else if let Expression::AssignOp { lhs, .. } = e {
                        if let Expression::Base { term, follow } = &**lhs {
                            match follow.last().map(|f| &f.elem) {
                                Some(Follow::Field(_, n)) => {
                                    let skip = follow.len() == 1 && matches!(&term.elem, Term::Ident(b) if unrelated(b.as_str()));
                                    if !skip {
                                        assigned.insert(n.to_string());
                                    }
                                }
                                None => {
                                    if let Term::Ident(n) = &term.elem {
                                        if owner.is_some() && !locals.contains(n.as_str()) {
                                            assigned.insert(n.to_string());
                                        }
                                    }
                                }
                                _ => {}
                            }
                        }
                    }
                    let Some(owner) = &owner else { return };
                    if let Some((n, args)) = super::ast::as_call(e) {
                        // The name of a guarded call, or the handler of a then() / adjusts_with() part or of holder_call() (a proc-ref slot
                        // of its own).
                        let at = match n {
                            "call_named" | "call_named_list" | "holder_call" => Some(1),
                            "then" | "adjusts_with" => Some(0),
                            _ => None,
                        };
                        if let Some(at) = at.filter(|&at| args.len() > at) {
                            if let Some(f) = super::ast::as_ident(&args[at]) {
                                if t.get_var_declaration(f).is_some() {
                                    let decl_owner = sem.var_owner(&path, f).unwrap_or_else(|| owner.clone());
                                    wanted.insert((decl_owner, f.to_string()));
                                }
                            }
                        }
                    }
                });
            }
        }
    }
    // Every value each constructor call gives a wanted field.
    let mut names: BTreeMap<(String, String), Option<BTreeSet<String>>> = wanted.iter().map(|k| (k.clone(), Some(BTreeSet::new()))).collect();
    fn close(names: &mut BTreeMap<(String, String), Option<BTreeSet<String>>>, key: &(String, String), value: Option<&Expression>) {
        let Some(slot) = names.get_mut(key) else { return };
        match value {
            None => {}
            Some(e) if is_null(e) => {}
            Some(e) => match (proc_ref_name(e), slot.as_mut()) {
                (Some(n), Some(set)) => {
                    set.insert(n);
                }
                _ => *slot = None,
            },
        }
    }
    for t in std::iter::once(root).chain(sem.objtree.iter_types()) {
        for tp in t.get().procs.values() {
            for v in &tp.value {
                let Some(code) = v.code.as_ref() else { continue };
                super::ast::walk_block(code, &mut |e, _| {
                    let Expression::Base { term, .. } = e else { return };
                    let (Term::Call(n, args) | Term::GlobalCall(n, args)) = &term.elem else { return };
                    let Some((ty, params)) = ctors.get(n.as_str()) else { return };
                    let arglist = args.iter().any(|a| matches!(super::ast::as_call(a), Some(("arglist", _))));
                    let mut given: BTreeMap<String, &Expression> = BTreeMap::new();
                    for (i, a) in args.iter().enumerate() {
                        match a {
                            Expression::AssignOp { op: AssignOp::Assign, lhs, rhs } => match lhs.as_term() {
                                Some(Term::Ident(p)) => {
                                    given.insert(p.to_string(), rhs);
                                }
                                Some(Term::String(p)) => {
                                    given.insert(p.to_string(), rhs);
                                }
                                _ => {}
                            },
                            _ => {
                                if let Some(p) = params.get(i) {
                                    given.insert(p.clone(), a);
                                }
                            }
                        }
                    }
                    for p in params {
                        let key = (ty.clone(), p.clone());
                        if arglist {
                            if let Some(slot) = names.get_mut(&key) {
                                *slot = None;
                            }
                            continue;
                        }
                        close(&mut names, &key, given.get(p).copied());
                    }
                });
            }
        }
    }
    // A type that overrides the field's initial value, or any assignment to a var of its name, opens it.
    for t in sem.objtree.iter_types() {
        let path = t.get().path.clone();
        for ((ty, f), slot) in names.iter_mut() {
            if path != *ty && !sem.is_subtype(&path, ty) {
                continue;
            }
            if let Some(v) = t.get().vars.get(f.as_str()) {
                if v.value.expression.as_ref().is_some_and(|e| !is_null(e)) {
                    *slot = None;
                }
            }
        }
    }
    names
        .into_iter()
        .filter(|((_, f), _)| !assigned.contains(f))
        .filter_map(|(k, v)| v.filter(|s| !s.is_empty()).map(|s| (k, s)))
        .collect()
}
