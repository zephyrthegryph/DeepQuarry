//! Which typed lists (`var/list/T/x`) the program reaches by name. A var reached by name is read with `get_var_by_name()` / `vars[name]`
//! or written with `set_var_by_name()`, and the list read that way is held under an untyped name that the element census does not
//! follow: the engine's relation, ownership, list-state and per-type writers fetch the list by name and add to it, and a by-name
//! store shares the caller's list. Such a list's elements are never trusted, and its by-name setter branch stores what it is given,
//! shared, as before (`gens::var_setters`). Every other typed list is written by name only through its branch, which tests the
//! elements and stores a copy, so its trust is the census's.
//!
//! A name reaches a var when it is taken as a value: a string literal or a `nameof(x)` whose text is the var's name. Its use decides:
//! compared, switched on, interpolated, an index read (but `vars[...]`) or an argument of a built-in proc that reads it leaves it a
//! text; passed to a proc, it reaches what that parameter reaches; stored, returned, put in a list or used anywhere else it may reach
//! any by-name access later, so the var counts as reached. A parameter reaches a var by name when its value is used the same way
//! (`set_var_by_name(name, ...)` is the writer, `vars[name]` the reader), to a fixed point over the calls.

use std::collections::{BTreeSet, HashMap, HashSet};

use dreammaker::ast::{AssignOp, Case, Expression, Follow, Statement, Term};

use crate::sem::Sem;

/// Where a name value goes.
#[derive(Clone)]
enum Use {
    /// Read as a text only.
    Text,
    /// Kept, or used where it may reach a var by name.
    Kept,
    /// An argument of a proc: (proc name, position or parameter name).
    Arg(String, Pos),
}

#[derive(Clone)]
enum Pos {
    At(usize),
    Named(String),
}

/// The list methods that keep an argument (as an element); every other list method reads it.
const KEEPING_METHODS: &[&str] = &["Add", "Insert", "Splice"];
const READING_METHODS: &[&str] = &["Find", "Remove", "RemoveAll", "Cut", "Copy", "Swap", "Join"];

struct Walk<'a> {
    names: &'a HashSet<String>,
    /// The parameters of the proc being walked.
    params: HashSet<String>,
    proc_name: String,
    builtin: &'a dyn Fn(&str) -> bool,
    /// (proc, parameter) used where it may reach a var.
    kept_params: HashSet<(String, String)>,
    /// (proc, parameter) -> the argument it is passed as.
    param_edges: Vec<((String, String), String, Pos)>,
    kept_names: BTreeSet<String>,
    name_edges: Vec<(String, String, Pos)>,
}

impl Walk<'_> {
    fn note_param(&mut self, p: &str, u: &Use) {
        let key = (self.proc_name.clone(), p.to_string());
        match u {
            Use::Text => {}
            Use::Kept => {
                self.kept_params.insert(key);
            }
            Use::Arg(callee, pos) => self.param_edges.push((key, callee.clone(), pos.clone())),
        }
    }

    fn note_name(&mut self, n: &str, u: &Use) {
        if !self.names.contains(n) {
            return;
        }
        match u {
            Use::Text => {}
            Use::Kept => {
                self.kept_names.insert(n.to_string());
            }
            Use::Arg(callee, pos) => self.name_edges.push((n.to_string(), callee.clone(), pos.clone())),
        }
    }

    fn args(&mut self, callee: &str, args: &[Expression], method: bool) {
        let builtin = if method { READING_METHODS.contains(&callee) } else { (self.builtin)(callee) };
        let keeping = method && KEEPING_METHODS.contains(&callee);
        for (i, a) in args.iter().enumerate() {
            let (pos, value) = match a {
                Expression::AssignOp { op: AssignOp::Assign, lhs, rhs } => match lhs.as_term() {
                    Some(Term::Ident(n)) => (Pos::Named(n.to_string()), &**rhs),
                    Some(Term::String(n)) => (Pos::Named(n.to_string()), &**rhs),
                    _ => (Pos::At(i), a),
                },
                _ => (Pos::At(i), a),
            };
            let u = if keeping {
                Use::Kept
            } else if builtin {
                Use::Text
            } else {
                Use::Arg(callee.to_string(), pos)
            };
            self.expr(value, &u);
        }
    }

    fn expr(&mut self, e: &Expression, u: &Use) {
        match e {
            Expression::Base { term, follow } => {
                // The term is the receiver of what follows it: read, unless it is the value itself.
                let tu = if follow.is_empty() { u.clone() } else { Use::Text };
                self.term(&term.elem, &tu);
                let mut on_vars = match &term.elem { Term::Ident(n) => n.as_str() == "vars", Term::GlobalIdent(n) => n.as_str() == "vars", _ => false };
                for f in follow.iter() {
                    match &f.elem {
                        Follow::Index(_, ix) => self.expr(ix, if on_vars { &Use::Kept } else { &Use::Text }),
                        Follow::Call(_, m, args) => self.args(m.as_str(), args, true),
                        _ => {}
                    }
                    on_vars = matches!(&f.elem, Follow::Field(_, n) if n.as_str() == "vars");
                }
            }
            Expression::BinaryOp { op, lhs, rhs } => {
                // `a || b` and `a && b` are one of their operands; every other operator makes a new value.
                let v = if matches!(op, dreammaker::ast::BinaryOp::Or | dreammaker::ast::BinaryOp::And) { u.clone() } else { Use::Text };
                self.expr(lhs, &v);
                self.expr(rhs, &v);
            }
            Expression::AssignOp { lhs, rhs, .. } => {
                self.store_target(lhs);
                self.expr(rhs, &Use::Kept);
            }
            Expression::TernaryOp { cond, if_, else_ } => {
                self.expr(cond, &Use::Text);
                self.expr(if_, u);
                self.expr(else_, u);
            }
        }
    }

    /// A store's target: an index there is a key kept in the list.
    fn store_target(&mut self, lhs: &Expression) {
        if let Expression::Base { term, follow } = lhs {
            self.term(&term.elem, &Use::Text);
            for f in follow.iter() {
                match &f.elem {
                    Follow::Index(_, ix) => self.expr(ix, &Use::Kept),
                    Follow::Call(_, m, args) => self.args(m.as_str(), args, true),
                    _ => {}
                }
            }
        } else {
            self.expr(lhs, &Use::Kept);
        }
    }

    fn term(&mut self, t: &Term, u: &Use) {
        match t {
            Term::Ident(n) => {
                if self.params.contains(n.as_str()) {
                    self.note_param(n.as_str(), u);
                }
            }
            Term::String(s) => self.note_name(s, u),
            Term::Expr(inner) => self.expr(inner, u),
            Term::Call(n, args) if n.as_str() == "nameof" && args.len() == 1 => {
                if let Some(name) = last_name(&args[0]) {
                    self.note_name(&name, u);
                }
            }
            Term::Call(n, args) | Term::GlobalCall(n, args) => self.args(n.as_str(), args, false),
            Term::SelfCall(args) | Term::ParentCall(args) => {
                let p = self.proc_name.clone();
                self.args(&p, args, false);
            }
            Term::NewImplicit { args: Some(args) } | Term::NewPrefab { args: Some(args), .. } | Term::NewMiniExpr { args: Some(args), .. } => {
                self.args("New", args, false)
            }
            Term::InterpString(_, parts) => {
                for (e, _) in parts.iter() {
                    if let Some(e) = e {
                        self.expr(e, &Use::Text);
                    }
                }
            }
            Term::Input { args, in_list, .. } | Term::Locate { args, in_list } => {
                for a in args.iter() {
                    self.expr(a, &Use::Text);
                }
                if let Some(l) = in_list {
                    self.expr(l, &Use::Text);
                }
            }
            Term::Null | Term::Int(_) | Term::Float(_) | Term::Resource(_) | Term::As(_) | Term::Prefab(_) => {}
            // A list literal, `pick()`, a dynamic or external call and anything else: every name in it is kept.
            _ => {
                let wrapped = Expression::Base { term: Box::new(dreammaker::ast::Spanned::new(Default::default(), t.clone())), follow: Box::new([]) };
                crate::sem::ast::walk_expr(&wrapped, &mut |x| {
                    if let Some(term) = x.as_term() {
                        match term {
                            Term::Ident(n) if self.params.contains(n.as_str()) => {
                                self.kept_params.insert((self.proc_name.clone(), n.to_string()));
                            }
                            Term::String(s) if self.names.contains(s.as_str()) => {
                                self.kept_names.insert(s.to_string());
                            }
                            Term::Call(n, a) if n.as_str() == "nameof" && a.len() == 1 => {
                                if let Some(name) = last_name(&a[0]).filter(|n| self.names.contains(n)) {
                                    self.kept_names.insert(name);
                                }
                            }
                            _ => {}
                        }
                    }
                });
            }
        }
    }

    fn block(&mut self, b: &dreammaker::ast::Block) {
        for s in b.iter() {
            self.stmt(&s.elem);
        }
    }

    fn stmt(&mut self, s: &Statement) {
        match s {
            Statement::Return(Some(e)) | Statement::Throw(e) => self.expr(e, &Use::Kept),
            Statement::Var(v) => {
                if let Some(e) = &v.value {
                    self.expr(e, &Use::Kept);
                }
            }
            Statement::Vars(vs) => {
                for v in vs.iter() {
                    if let Some(e) = &v.value {
                        self.expr(e, &Use::Kept);
                    }
                }
            }
            Statement::Switch { input, cases, .. } => {
                self.expr(input, &Use::Text);
                for (conds, _) in cases.iter() {
                    for c in conds.elem.iter() {
                        match c {
                            Case::Exact(e) => self.expr(e, &Use::Text),
                            Case::Range(a, b) => {
                                self.expr(a, &Use::Text);
                                self.expr(b, &Use::Text);
                            }
                        }
                    }
                }
            }
            other => {
                for e in crate::sem::ast::stmt_exprs(other) {
                    self.expr(e, &Use::Text);
                }
            }
        }
        for b in crate::sem::ast::stmt_blocks(s) {
            self.block(b);
        }
    }
}

/// The last name of `nameof(a.b.c)` / `nameof(x)` / `nameof(/T::v)`.
fn last_name(e: &Expression) -> Option<String> {
    match e {
        Expression::Base { term, follow } => match follow.last().map(|f| &f.elem) {
            Some(Follow::Field(_, n)) => Some(n.to_string()),
            Some(Follow::StaticField(n)) => Some(n.to_string()),
            None => match &term.elem {
                Term::Ident(n) => Some(n.to_string()),
                Term::Expr(inner) => last_name(inner),
                _ => None,
            },
            _ => None,
        },
        _ => None,
    }
}

/// The `var/list/T` var names the program reaches by name (see the module doc). `with_tests`: the test code counts too.
pub fn reached_list_names(sem: &Sem, with_tests: bool) -> BTreeSet<String> {
    // Every name a `var/list/T` declares.
    let mut names: HashSet<String> = HashSet::new();
    for t in std::iter::once(sem.objtree.root()).chain(sem.objtree.iter_types()) {
        for (n, v) in &t.get().vars {
            if let Some(d) = &v.declaration {
                if matches!(super::decl_of_vartype(&d.var_type, d.var_type.input_type), super::Decl::List(Some(_))) {
                    names.insert(n.clone());
                }
            }
        }
    }
    let root = sem.objtree.root();
    let builtin = |n: &str| root.get_proc(n).is_some_and(|p| p.is_builtin());
    // Proc name -> the parameter names of each of its definitions.
    let mut params_of: HashMap<String, Vec<Vec<String>>> = HashMap::new();
    let mut w = Walk {
        names: &names,
        params: HashSet::new(),
        proc_name: String::new(),
        builtin: &builtin,
        kept_params: HashSet::new(),
        param_edges: Vec::new(),
        kept_names: BTreeSet::new(),
        name_edges: Vec::new(),
    };
    // The by-name writer and readers themselves are the boundary: their branches name every var (`gens::var_setters`, `gens::var_getters`).
    let skip = |f: &str| {
        f.is_empty() || f == super::BYNAME_SETTERS || f == crate::gens::var_getters::OUTPUT_REL || (!with_tests && f.starts_with("code/tests/"))
    };
    for t in std::iter::once(root).chain(sem.objtree.iter_types()) {
        for (pname, procs) in &t.get().procs {
            for v in &procs.value {
                if v.location.is_builtins() {
                    continue;
                }
                params_of.entry(pname.clone()).or_default().push(v.parameters.iter().map(|p| p.name.to_string()).collect());
                // `rel()` puts every walked file in the footprint: any body may name a list, so an edit anywhere re-runs the generators
                // that read this (`sem::incremental`), never a stale hit.
                if skip(sem.rel(v.location)) {
                    continue;
                }
                let Some(code) = v.code.as_ref() else { continue };
                w.proc_name = pname.clone();
                w.params = v.parameters.iter().map(|p| p.name.to_string()).collect();
                w.block(code);
            }
        }
    }
    // The by-name writer's name is the one sink no read shows (it switches on the name and stores the branch's var).
    for (pname, defs) in &params_of {
        if pname == "set_var_by_name" || pname.starts_with("set_var_by_name_part") {
            for d in defs {
                if let Some(first) = d.first() {
                    w.kept_params.insert((pname.clone(), first.clone()));
                }
            }
        }
    }
    // The parameters an argument at `pos` of `callee` lands in; None when no definition takes it (the value is kept: fail closed).
    let targets = |callee: &str, pos: &Pos| -> Option<Vec<(String, String)>> {
        let defs = params_of.get(callee)?;
        let out: Vec<(String, String)> = defs
            .iter()
            .filter_map(|d| match pos {
                Pos::At(i) => d.get(*i).cloned(),
                Pos::Named(n) => d.iter().find(|p| *p == n).cloned(),
            })
            .map(|p| (callee.to_string(), p))
            .collect();
        if out.is_empty() { None } else { Some(out) }
    };
    let reaches = |kept: &HashSet<(String, String)>, callee: &str, pos: &Pos| match targets(callee, pos) {
        Some(ts) => ts.iter().any(|t| kept.contains(t)),
        None => true,
    };
    let mut kept = w.kept_params;
    loop {
        let before = kept.len();
        for (from, callee, pos) in &w.param_edges {
            if !kept.contains(from) && reaches(&kept, callee, pos) {
                kept.insert(from.clone());
            }
        }
        if kept.len() == before {
            break;
        }
    }
    let mut out = w.kept_names;
    for (n, callee, pos) in &w.name_edges {
        if reaches(&kept, callee, pos) {
            out.insert(n.clone());
        }
    }
    out
}
