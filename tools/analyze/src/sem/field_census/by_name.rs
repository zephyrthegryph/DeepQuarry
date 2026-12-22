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
//!
//! Reach is by owner where the receiver is proven, fail-closed otherwise. A by-name access has a receiver: `src` (a bare `vars[...]` or
//! `set_var_by_name(...)`, or `src.vars[...]`) is an instance of the proc's own type, `global.vars` the globals, and a parameter is
//! whatever each caller passes there, followed through the calls like the name. A name used at such an access reaches only the vars of
//! that name whose owner is related to the receiver's type (either way: the var may be inherited, or declared on the subtype the
//! receiver is). Any other receiver, a `src` of a global proc, and a name kept where no receiver goes with it (stored, returned, put in
//! a list) reach every var of the name, as a name alone did before.

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};

use dreammaker::ast::{AssignOp, Case, Expression, Follow, Statement, Term};

use crate::sem::Sem;

/// Whose vars a by-name access reaches, in the terms of the proc that makes it.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, serde::Serialize, serde::Deserialize)]
pub enum Recv {
    /// Any object's: an unproven receiver, or a name kept with no receiver.
    Any,
    /// This proc's `src`: an instance of its type.
    Src,
    /// The globals (`global.vars`).
    Global,
    /// Whatever the caller passes as this parameter.
    Param(String),
}

/// Where a name value goes.
#[derive(Clone)]
enum Use {
    /// Read as a text only.
    Text,
    /// Used where it reaches the vars of the receiver.
    Kept(Recv),
    /// An argument of a call: (the call's index in [`ProcSummary::sites`], position or parameter name).
    Arg(usize, Pos),
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, serde::Serialize, serde::Deserialize)]
pub enum Pos {
    At(usize),
    Named(String),
}

/// One call that may take a name: the proc called, the object it is called on, and each argument as a receiver.
#[derive(Clone, Debug, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
pub struct Site {
    pub callee: String,
    pub recv: Recv,
    pub args: Vec<(Pos, Recv)>,
}

/// The list methods that keep an argument (as an element); every other list method reads it.
const KEEPING_METHODS: &[&str] = &["Add", "Insert", "Splice"];
const READING_METHODS: &[&str] = &["Find", "Remove", "RemoveAll", "Cut", "Copy", "Swap", "Join"];

struct Walk<'a> {
    /// The parameters of the proc being walked.
    params: HashSet<String>,
    proc_name: String,
    /// Whether the proc is a global one: its `src` is no object of a type, so a by-name access on it reaches any owner.
    global_proc: bool,
    builtin: &'a dyn Fn(&str) -> bool,
    kept_params: BTreeSet<(String, Recv)>,
    param_edges: BTreeSet<(String, usize, Pos)>,
    kept_names: BTreeSet<(String, Recv)>,
    name_edges: BTreeSet<(String, usize, Pos)>,
    sites: Vec<Site>,
    guarded: Vec<Guarded>,
    loose: BTreeSet<(String, Owner)>,
    /// The locals in scope, innermost last: name -> declared type path (`""` untyped).
    scopes: Vec<HashMap<String, String>>,
    /// The parameters' declared type paths.
    param_types: HashMap<String, String>,
}

/// Whose var a store writes, in the terms of the proc that makes it ([`ProcSummary::loose`]).
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, serde::Serialize, serde::Deserialize)]
pub enum Owner {
    /// Any object's: a receiver that is not this proc's `src` or a typed local or parameter.
    Any,
    /// This proc's `src`: an instance of its type (a global proc's bare name: a global var).
    Src,
    /// An object of this declared type (a typed local or parameter), as the census resolves the store (`ProcCx::store_target`).
    Type(String),
}

fn type_of(v: &dreammaker::ast::VarType) -> String {
    if v.type_path.is_empty() { String::new() } else { format!("/{}", v.type_path.join("/")) }
}

/// What a guarded call's name (`call_named(D, name, ...)`, `call_named_list(D, name, list)`) is at the call: the guard admits only names
/// the code takes as values, so where the name comes from decides whether `guarded_names` can see it.
#[derive(Clone, Debug, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
pub enum Guarded {
    /// A name value written there (a literal, `nameof()`, a `PROC_REF()`): its edge is in `name_edges`.
    Named,
    /// One of the proc's parameters: whatever its callers pass.
    Param(String),
    /// Anything else (a local, a list element, a field, a call's result): a name stored earlier and dispatched here, which the name flow
    /// does not follow.
    Stored,
}

/// The guarded entry points whose second argument is a proc name (`code/engine/kernel/named_calls.dm`); the admin's calls are any proc by
/// design and `call_global_named()` takes paths.
pub const GUARDED_NAME_CALLS: &[&str] = &["call_named", "call_named_list"];

impl Walk<'_> {
    /// The declared type of a local in scope or a parameter; None when `n` is neither.
    fn local_type(&self, n: &str) -> Option<&String> {
        self.scopes.iter().rev().find_map(|s| s.get(n)).or_else(|| self.param_types.get(n))
    }

    /// The var a store into `lhs` writes and whose it is: `x` (src's, unless a local or parameter: then no var), `src.x`, `T.x` (a typed
    /// local or parameter `T`), `a.b.x` (any owner), and the same through `vars["x"]`. Any other index stores an element, not the var.
    fn stored_var(&self, lhs: &Expression) -> Option<(String, Owner)> {
        let Expression::Base { term, follow } = lhs else { return None };
        // The owner of a var read off the term through one `.`: src, a typed local or parameter, else any.
        let owner_of_term = || match &term.elem {
            Term::Ident(r) if r.as_str() == "src" && !self.global_proc => Owner::Src,
            Term::Ident(r) => match self.local_type(r.as_str()) {
                Some(t) if !t.is_empty() => Owner::Type(t.clone()),
                _ => Owner::Any,
            },
            _ => Owner::Any,
        };
        match follow.last().map(|f| &f.elem) {
            Some(Follow::Field(_, n)) => Some((n.to_string(), if follow.len() == 1 { owner_of_term() } else { Owner::Any })),
            // `vars["x"] = v` / `D.vars["x"] = v`: a literal name writes that var as a plain store does.
            Some(Follow::Index(_, ix)) => {
                let Some(Term::String(n)) = ix.as_term() else { return None };
                match (&term.elem, follow.len()) {
                    (Term::Ident(v), 1) if v.as_str() == "vars" => Some((n.to_string(), if self.global_proc { Owner::Any } else { Owner::Src })),
                    (_, 2) if matches!(&follow[0].elem, Follow::Field(_, f) if f.as_str() == "vars") => Some((n.to_string(), owner_of_term())),
                    _ => {
                        let on_vars = follow.len() >= 2 && matches!(&follow[follow.len() - 2].elem, Follow::Field(_, f) if f.as_str() == "vars");
                        on_vars.then(|| (n.to_string(), Owner::Any))
                    }
                }
            }
            None => match &term.elem {
                Term::Ident(n) if n.as_str() == "." || n.as_str() == "src" || self.local_type(n.as_str()).is_some() => None,
                // A bare name is src's var, or in a global proc a global var (the root's, joined in by `name_facts`).
                Term::Ident(n) => Some((n.to_string(), Owner::Src)),
                Term::Expr(inner) => self.stored_var(inner),
                _ => None,
            },
            _ => None,
        }
    }

    fn note_loose(&mut self, lhs: &Expression) {
        if let Some(v) = self.stored_var(lhs) {
            self.loose.insert(v);
        }
    }

    fn note_param(&mut self, p: &str, u: &Use) {
        match u {
            Use::Text => {}
            Use::Kept(r) => {
                self.kept_params.insert((p.to_string(), r.clone()));
            }
            Use::Arg(site, pos) => {
                self.param_edges.insert((p.to_string(), *site, pos.clone()));
            }
        }
    }

    /// A text value: every name it spells ([`names_in`]) goes where the text goes.
    fn note_text(&mut self, s: &str, u: &Use) {
        for n in names_in(s) {
            self.note_name(n, u);
        }
    }

    fn note_name(&mut self, n: &str, u: &Use) {
        if !name_like(n) {
            return;
        }
        match u {
            Use::Text => {}
            Use::Kept(r) => {
                self.kept_names.insert((n.to_string(), r.clone()));
            }
            Use::Arg(site, pos) => {
                self.name_edges.insert((n.to_string(), *site, pos.clone()));
            }
        }
    }

    /// This proc's `src` as a receiver.
    fn src(&self) -> Recv {
        if self.global_proc { Recv::Any } else { Recv::Src }
    }

    /// What a term followed by nothing is as the receiver of a by-name access.
    fn recv_of_term(&self, t: &Term) -> Recv {
        match t {
            Term::Ident(n) if n.as_str() == "src" => self.src(),
            Term::Ident(n) if n.as_str() == "global" => Recv::Global,
            Term::Ident(n) if self.params.contains(n.as_str()) => Recv::Param(n.to_string()),
            Term::Expr(inner) => self.recv_of(inner),
            _ => Recv::Any,
        }
    }

    fn recv_of(&self, e: &Expression) -> Recv {
        match e {
            Expression::Base { term, follow } if follow.is_empty() => self.recv_of_term(&term.elem),
            _ => Recv::Any,
        }
    }

    /// The receiver of what follows `term` at `follow[i]`: proven only right after the term.
    fn recv_at(&self, term: &Term, i: usize) -> Recv {
        if i == 0 { self.recv_of_term(term) } else { Recv::Any }
    }

    fn args(&mut self, callee: &str, args: &[Expression], method: bool, recv: Recv) {
        if !method && GUARDED_NAME_CALLS.contains(&callee) {
            if let Some(name) = args.get(1) {
                let kind = match name.as_term() {
                    Some(Term::Ident(n)) if self.params.contains(n.as_str()) => Guarded::Param(n.to_string()),
                    Some(Term::String(_)) | Some(Term::InterpString(..)) => Guarded::Named,
                    Some(Term::Call(n, _)) if n.as_str() == "nameof" => Guarded::Named,
                    _ => Guarded::Stored,
                };
                self.guarded.push(kind);
            }
        }
        let builtin = if method { READING_METHODS.contains(&callee) } else { (self.builtin)(callee) };
        let keeping = method && KEEPING_METHODS.contains(&callee);
        let pairs: Vec<(Pos, &Expression)> = args
            .iter()
            .enumerate()
            .map(|(i, a)| match a {
                Expression::AssignOp { op: AssignOp::Assign, lhs, rhs } => match lhs.as_term() {
                    Some(Term::Ident(n)) => (Pos::Named(n.to_string()), &**rhs),
                    Some(Term::String(n)) => (Pos::Named(n.to_string()), &**rhs),
                    _ => (Pos::At(i), a),
                },
                _ => (Pos::At(i), a),
            })
            .collect();
        let site = if keeping || builtin {
            None
        } else {
            let args = pairs.iter().map(|(p, v)| (p.clone(), self.recv_of(v))).collect();
            self.sites.push(Site { callee: callee.to_string(), recv, args });
            Some(self.sites.len() - 1)
        };
        for (pos, value) in pairs {
            let u = match site {
                Some(s) => Use::Arg(s, pos),
                None if keeping => Use::Kept(Recv::Any),
                None => Use::Text,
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
                // Whose vars the `vars` read so far is: a bare `vars` is src's, `global.vars` the globals', `x.vars` x's.
                let mut on_vars: Option<Recv> = match &term.elem {
                    Term::Ident(n) if n.as_str() == "vars" => Some(self.src()),
                    Term::GlobalIdent(n) if n.as_str() == "vars" => Some(Recv::Global),
                    _ => None,
                };
                for (i, f) in follow.iter().enumerate() {
                    if let Follow::Unary(dreammaker::ast::UnaryOp::Reference) = f.elem {
                        // `&x`: whoever holds the pointer may write x.
                        let prefix = Expression::Base { term: term.clone(), follow: follow[..i].to_vec().into_boxed_slice() };
                        self.note_loose(&prefix);
                    }
                    match &f.elem {
                        Follow::Index(_, ix) => {
                            let iu = match &on_vars {
                                Some(r) => Use::Kept(r.clone()),
                                None => Use::Text,
                            };
                            self.expr(ix, &iu);
                        }
                        Follow::Call(_, m, args) => {
                            let recv = self.recv_at(&term.elem, i);
                            self.args(m.as_str(), args, true, recv);
                        }
                        _ => {}
                    }
                    on_vars = match &f.elem {
                        Follow::Field(_, n) if n.as_str() == "vars" => Some(self.recv_at(&term.elem, i)),
                        _ => None,
                    };
                }
            }
            Expression::BinaryOp { op: dreammaker::ast::BinaryOp::RShift, lhs, rhs } => {
                // `F >> x`: the host writes x.
                self.note_loose(rhs);
                self.expr(lhs, &Use::Text);
                self.expr(rhs, &Use::Text);
            }
            Expression::BinaryOp { op, lhs, rhs } => {
                // `a || b` and `a && b` are one of their operands; every other operator makes a new value.
                let v = if matches!(op, dreammaker::ast::BinaryOp::Or | dreammaker::ast::BinaryOp::And) { u.clone() } else { Use::Text };
                self.expr(lhs, &v);
                self.expr(rhs, &v);
            }
            Expression::AssignOp { op, lhs, rhs } => {
                if matches!(op, AssignOp::Assign | AssignOp::AssignInto | AssignOp::AndAssign) && !super::fresh_list_expr(rhs, self.builtin, &|_| false) {
                    self.note_loose(lhs);
                }
                self.store_target(lhs);
                self.expr(rhs, &Use::Kept(Recv::Any));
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
            for (i, f) in follow.iter().enumerate() {
                match &f.elem {
                    Follow::Index(_, ix) => self.expr(ix, &Use::Kept(Recv::Any)),
                    Follow::Call(_, m, args) => {
                        let recv = self.recv_at(&term.elem, i);
                        self.args(m.as_str(), args, true, recv);
                    }
                    _ => {}
                }
            }
        } else {
            self.expr(lhs, &Use::Kept(Recv::Any));
        }
    }

    fn term(&mut self, t: &Term, u: &Use) {
        match t {
            Term::Ident(n) => {
                if self.params.contains(n.as_str()) {
                    self.note_param(n.as_str(), u);
                }
            }
            Term::String(s) => self.note_text(s, u),
            Term::Expr(inner) => self.expr(inner, u),
            Term::Call(n, args) if n.as_str() == "nameof" && args.len() == 1 => {
                if let Some(name) = last_name(&args[0]) {
                    self.note_name(&name, u);
                }
            }
            // A bare call is made on src (a global proc it names has no src: its `Src` uses reach any owner, see `summarize`).
            Term::Call(n, args) => {
                let recv = self.src();
                self.args(n.as_str(), args, false, recv)
            }
            Term::GlobalCall(n, args) => self.args(n.as_str(), args, false, Recv::Any),
            Term::SelfCall(args) | Term::ParentCall(args) => {
                let p = self.proc_name.clone();
                let recv = self.src();
                self.args(&p, args, false, recv);
            }
            Term::NewImplicit { args: Some(args) } | Term::NewPrefab { args: Some(args), .. } | Term::NewMiniExpr { args: Some(args), .. } => {
                self.args("New", args, false, Recv::Any)
            }
            Term::InterpString(first, parts) => {
                // Its fixed pieces are text it carries (`"[T]::v"` names v); what it embeds is only read.
                self.note_text(first, u);
                for (e, piece) in parts.iter() {
                    if let Some(e) = e {
                        self.expr(e, &Use::Text);
                    }
                    self.note_text(piece, u);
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
            // A list literal, `pick()`, a dynamic or external call and anything else: every name in it is kept, for any owner.
            _ => {
                let wrapped = Expression::Base { term: Box::new(dreammaker::ast::Spanned::new(Default::default(), t.clone())), follow: Box::new([]) };
                let mut params: Vec<String> = Vec::new();
                let mut names: Vec<String> = Vec::new();
                crate::sem::ast::walk_expr(&wrapped, &mut |x| {
                    if let Some(term) = x.as_term() {
                        match term {
                            Term::Ident(n) if self.params.contains(n.as_str()) => params.push(n.to_string()),
                            Term::String(s) => names.extend(names_in(s).into_iter().filter(|n| name_like(n)).map(str::to_string)),
                            Term::InterpString(first, parts) => {
                                let pieces = std::iter::once(first.as_str()).chain(parts.iter().map(|(_, p)| &**p));
                                names.extend(pieces.flat_map(names_in).filter(|n| name_like(n)).map(str::to_string));
                            }
                            Term::Call(n, a) if n.as_str() == "nameof" && a.len() == 1 => {
                                if let Some(name) = last_name(&a[0]).filter(|n| name_like(n)) {
                                    names.push(name);
                                }
                            }
                            _ => {}
                        }
                    }
                });
                self.kept_params.extend(params.into_iter().map(|p| (p, Recv::Any)));
                self.kept_names.extend(names.into_iter().map(|n| (n, Recv::Any)));
            }
        }
    }

    fn block(&mut self, b: &dreammaker::ast::Block) {
        self.scopes.push(HashMap::new());
        for s in b.iter() {
            self.stmt(&s.elem);
        }
        self.scopes.pop();
    }

    fn declare(&mut self, v: &dreammaker::ast::VarStatement) {
        if let Some(scope) = self.scopes.last_mut() {
            scope.insert(v.name.to_string(), type_of(&v.var_type));
        }
    }

    fn stmt(&mut self, s: &Statement) {
        match s {
            Statement::Return(Some(e)) | Statement::Throw(e) => self.expr(e, &Use::Kept(Recv::Any)),
            Statement::Var(v) => {
                if let Some(e) = &v.value {
                    self.expr(e, &Use::Kept(Recv::Any));
                }
                self.declare(v);
            }
            Statement::Vars(vs) => {
                for v in vs.iter() {
                    if let Some(e) = &v.value {
                        self.expr(e, &Use::Kept(Recv::Any));
                    }
                    self.declare(v);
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

/// The var names a text spells: the whole text when it is one name, and each name after a `::` (`"/obj/machinery/telecomms::bs_rx_listeners"`:
/// a relation end as `gen declare` writes it, split by `link_end()`). A message or a key with a space is no name.
fn names_in(s: &str) -> Vec<&str> {
    let mut out = Vec::new();
    if name_like(s) {
        out.push(s);
    }
    let mut rest = s;
    while let Some(at) = rest.find("::") {
        rest = &rest[at + 2..];
        let end = rest.find(|c: char| !(c.is_ascii_alphanumeric() || c == '_')).unwrap_or(rest.len());
        if end > 0 {
            out.push(&rest[..end]);
        }
    }
    out
}

/// A text that could be a var name: only these are name values (a message or a key with a space never names a var).
fn name_like(s: &str) -> bool {
    let mut c = s.chars();
    c.next().is_some_and(|f| f.is_ascii_alphabetic() || f == '_') && c.all(|x| x.is_ascii_alphanumeric() || x == '_')
}

/// What one proc definition does with name values and with its own parameters: a function of its body, its parameters and whether it
/// is a global proc only, so the semantic record keeps one digest of them per file (`sem::incremental`, `names`) and an edit that
/// changes none leaves the reached set (and the by-name generators reading it) as stored. Receivers are in the definition's own terms
/// ([`Recv`]); the owner type that `Src` stands for is the definition's, joined in by [`name_facts`].
#[derive(Clone, Debug, Default, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
pub struct ProcSummary {
    pub proc_name: String,
    pub params: Vec<String>,
    /// Its parameters used where they reach a var, with whose.
    pub kept_params: BTreeSet<(String, Recv)>,
    /// (its parameter, call site, position) for each parameter passed on.
    pub param_edges: BTreeSet<(String, usize, Pos)>,
    /// Name values used where they reach a var, with whose.
    pub kept_names: BTreeSet<(String, Recv)>,
    /// (name, call site, position) for each name value passed as an argument.
    pub name_edges: BTreeSet<(String, usize, Pos)>,
    /// The calls the edges index.
    pub sites: Vec<Site>,
    /// Each guarded call's name argument ([`Guarded`]), in the order the body makes them.
    pub guarded: Vec<Guarded>,
    /// The vars it stores a value into that may not be a fresh list (`field_census::fresh_list_expr`), each with whose: `x = v`,
    /// `a.x = v`, `F >> x`, `&x`. Such a list var may be left null by this proc ([`NameFacts::refuses_null`]).
    pub loose: BTreeSet<(String, Owner)>,
}

/// The summary of one definition; `global_proc`: whether it is a global proc. `builtin`: whether a global proc name is a built-in.
pub fn summarize(proc_name: &str, global_proc: bool, v: &dreammaker::objtree::ProcValue, builtin: &dyn Fn(&str) -> bool) -> ProcSummary {
    let params: Vec<String> = v.parameters.iter().map(|p| p.name.to_string()).collect();
    let mut w = Walk {
        params: params.iter().cloned().collect(),
        proc_name: proc_name.to_string(),
        global_proc,
        builtin,
        kept_params: BTreeSet::new(),
        param_edges: BTreeSet::new(),
        kept_names: BTreeSet::new(),
        name_edges: BTreeSet::new(),
        sites: Vec::new(),
        guarded: Vec::new(),
        loose: BTreeSet::new(),
        scopes: Vec::new(),
        param_types: v.parameters.iter().map(|p| (p.name.to_string(), type_of(&p.var_type))).collect(),
    };
    if let Some(code) = v.code.as_ref() {
        w.block(code);
    }
    // Only the calls an edge uses are kept.
    let used: BTreeSet<usize> = w.param_edges.iter().map(|(_, i, _)| *i).chain(w.name_edges.iter().map(|(_, i, _)| *i)).collect();
    let renumber: HashMap<usize, usize> = used.iter().enumerate().map(|(new, old)| (*old, new)).collect();
    let sites = used.iter().map(|i| w.sites[*i].clone()).collect();
    ProcSummary {
        proc_name: proc_name.to_string(),
        params,
        kept_params: w.kept_params,
        param_edges: w.param_edges.into_iter().map(|(p, i, pos)| (p, renumber[&i], pos)).collect(),
        kept_names: w.kept_names,
        name_edges: w.name_edges.into_iter().map(|(n, i, pos)| (n, renumber[&i], pos)).collect(),
        sites,
        guarded: w.guarded,
        loose: w.loose,
    }
}

/// The by-name writer and readers themselves are the boundary: their branches name every var (`gens::var_setters`, `gens::var_getters`).
pub fn boundary_file(f: &str) -> bool {
    f == super::BYNAME_SETTERS || f == crate::gens::var_getters::OUTPUT_REL
}

/// Which name facts can move the reached set: the `var/list/T` names, and the parameters a name value of one of them can flow into
/// (`carrying`, forward through the calls). The semantic record digests each file's summaries through this filter only, so an edit that
/// adds a literal naming no typed list, or passes a parameter no such name reaches, keeps the record (`sem::incremental`). Both sets are
/// functions of the whole program: the record keeps them and collects every file again when they change.
#[derive(Clone, Debug, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct NameFilter {
    pub names: BTreeSet<String>,
    pub carrying: BTreeSet<(String, String)>,
    /// Every name a `var/list` declares: a summary's loose stores of these decide which list vars the by-name writer refuses null for.
    pub lists: BTreeSet<String>,
}

impl NameFilter {
    /// One summary as the record digests it, or None when nothing in it can move the reached set. An edge is spelled with its call
    /// (callee, receiver, the arguments as receivers), which decides whose vars it reaches.
    pub fn line(&self, owner: &str, s: &ProcSummary) -> Option<String> {
        let kept: Vec<&(String, Recv)> = s.kept_names.iter().filter(|(n, _)| self.names.contains(n)).collect();
        let edges: Vec<(&String, Option<&Site>, &Pos)> =
            s.name_edges.iter().filter(|(n, _, _)| self.names.contains(n)).map(|(n, i, pos)| (n, s.sites.get(*i), pos)).collect();
        let loose: Vec<&(String, Owner)> = s.loose.iter().filter(|(n, _)| self.lists.contains(n)).collect();
        let carried = |p: &String| self.carrying.contains(&(s.proc_name.clone(), p.clone()));
        let kept_params: Vec<&(String, Recv)> = s.kept_params.iter().filter(|(p, _)| carried(p)).collect();
        let param_edges: Vec<(&String, Option<&Site>, &Pos)> =
            s.param_edges.iter().filter(|(p, _, _)| carried(p)).map(|(p, i, pos)| (p, s.sites.get(*i), pos)).collect();
        if kept.is_empty() && edges.is_empty() && kept_params.is_empty() && param_edges.is_empty() && loose.is_empty() {
            return None;
        }
        Some(format!("{owner}|{}|{kept:?}|{edges:?}|{kept_params:?}|{param_edges:?}|{loose:?}", s.proc_name))
    }
}

/// Which owners' vars of one name the program reaches by name.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Reach {
    /// Every var of the name (an unproven receiver somewhere).
    pub any: bool,
    /// The proven receivers' types (`/` for the globals).
    pub owners: BTreeSet<String>,
}

/// What the program does with names: the typed lists it reaches by name, and the record's filter.
pub struct NameFacts {
    pub reached: BTreeMap<String, Reach>,
    pub filter: NameFilter,
    /// For each reached name, the first way found in (`kept in P`: a definition of P uses the name value itself where it reaches; `to P`:
    /// it is handed to a parameter of P that reaches): the first way that reaches every var of the name, marked `(any owner)`, else the
    /// first owner-bound way. The sidecar's `#reached names` counts.
    pub how: BTreeMap<String, String>,
    /// `var/list` name -> the owners some proc (the by-name writer and readers aside) stores a value of it into that may not be a fresh
    /// list: a type (the var of that type, inherited or declared on a subtype), or None for any owner.
    pub loose: HashMap<String, BTreeSet<Option<String>>>,
    /// `var/list` name -> the types whose own value for it (an initializer, an override, or a declaration with none) is not a fresh list.
    pub unfresh_values: HashMap<String, Vec<String>>,
    /// The name values that reach a guarded call's name and that no code takes as a value ([`GuardedNames`]).
    pub guarded: GuardedNames,
}

/// One name value that can reach a guarded call's name but is no name the code takes as a value: the guard refuses it at run time.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct Refusal {
    /// Where the definition that passes it is.
    pub file: String,
    pub line: u32,
    pub owner: String,
    pub proc_name: String,
    pub name: String,
    /// The chain of parameters it takes to the guarded call (`f(p) -> g(q) -> call_named(name)`).
    pub callee: String,
}

/// The guarded calls' names as the name flow sees them (lints/guarded_names.rs).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct GuardedNames {
    pub refused: Vec<Refusal>,
    /// The guarded calls the definitions make.
    pub calls: usize,
    /// Of those: a name value written at the call.
    pub named: usize,
    /// A parameter some name value written elsewhere flows into (its callers may also pass stored names).
    pub through_params: usize,
    /// Name values that reach a guarded call's parameter chain but name a declared var: taken as var names, not judged.
    pub var_names: usize,
    /// Fed only from stores (a local, a list element, a field, a call's result, or a parameter no written name reaches): what the flow
    /// cannot judge.
    pub from_stores: usize,
}

impl NameFacts {
    /// Whether the var `name` declared on `owner` (`/` for a global) is reached by name: by an unproven receiver, or by one whose type
    /// is `owner`, a subtype (the var is inherited) or a supertype (the receiver may be an instance of `owner`).
    pub fn reaches(&self, sem: &Sem, owner: &str, name: &str) -> bool {
        let Some(r) = self.reached.get(name) else { return false };
        let owner = if owner.is_empty() { "/" } else { owner };
        r.any || r.owners.iter().any(|o| o == owner || (o != "/" && owner != "/" && (sem.is_subtype(o, owner) || sem.is_subtype(owner, o))))
    }

    /// Whether the by-name writer refuses null for the list var `name` declared on `owner` (`gens::var_setters`): every value it gets
    /// apart from that writer is a fresh list (`field_census::fresh_list_expr`): its initializer and every override on `owner` and its
    /// subtypes, and every store into it anywhere: a store whose receiver may be an instance of `owner` (src, a typed local or parameter of a related type, or any other receiver) gives it a fresh list. Null is then no value the
    /// var ever holds, so a by-name null write would be the only one, and refusing it keeps the list never null (the census reads the
    /// refusing branch: `field_census::settle_list_ops`). A var some code does leave null keeps taking null by name.
    pub fn refuses_null(&self, sem: &Sem, owner: &str, name: &str) -> bool {
        let owner = if owner.is_empty() { "/" } else { owner };
        let related = |t: &str| t == owner || (t != "/" && owner != "/" && (sem.is_subtype(t, owner) || sem.is_subtype(owner, t)));
        !self.loose.get(name).is_some_and(|os| os.iter().any(|o| o.as_deref().is_none_or(related)))
            && !self.unfresh_values.get(name).is_some_and(|ts| ts.iter().any(|t| t == owner || sem.is_subtype(t, owner)))
    }
}

/// The `var/list/T` var names the program reaches by name, each with the owners it reaches (see the module doc), and the record's
/// filter. Test code counts.
pub fn name_facts(sem: &Sem) -> NameFacts {
    // Every name a `var/list/T` declares, and every name a `var/list` declares.
    let mut names: HashSet<String> = HashSet::new();
    let mut lists: BTreeSet<String> = BTreeSet::new();
    for t in sem.objtree.iter_types() {
        for (n, v) in &t.get().vars {
            if let Some(d) = &v.declaration {
                match super::decl_of_vartype(&d.var_type, d.var_type.input_type) {
                    super::Decl::List(Some(_)) => {
                        names.insert(n.clone());
                        lists.insert(n.clone());
                    }
                    super::Decl::List(None) => {
                        lists.insert(n.clone());
                    }
                    _ => {}
                }
            }
        }
    }
    let root = sem.objtree.root();
    let builtin = |n: &str| root.get_proc(n).is_some_and(|p| p.is_builtin());
    let unfresh_values = unfresh_values(sem, &lists, &builtin);
    // Each file's definitions (`iter_types` includes the root), summarized per file and cached in the `incr` store by the file's content
    // in the macro environment (`Sem::location_key`), as `sem::procs::per_file` does: after an edit only the edited files' bodies are decoded
    // and walked, so `analyze gen` pays for the files it changed, not for every body. A summary reads only its own body, whether it is a
    // global proc and the fixed set of built-in proc names; the owner type is joined in after the cache.
    type Def<'d> = (&'d str, &'d str, &'d dreammaker::objtree::ProcValue);
    let mut by_file: BTreeMap<&str, (u128, Vec<Def<'_>>)> = BTreeMap::new();
    for t in sem.objtree.iter_types() {
        let path = t.get().path.as_str();
        for (pname, procs) in &t.get().procs {
            for v in &procs.value {
                if !v.location.is_builtins() {
                    let rel = sem.file_of(v.location).unwrap_or("");
                    by_file.entry(rel).or_insert_with(|| (sem.location_key(v.location), Vec::new())).1.push((path, pname.as_str(), v));
                }
            }
        }
    }
    let groups: Vec<(&str, &Vec<Def<'_>>)> = by_file.iter().map(|(rel, (_, defs))| (*rel, defs)).collect();
    // The by-name writer and readers, and a definition with no file, take part with their parameters only.
    let of_file = |i: usize| -> Vec<ProcSummary> {
        let (rel, defs) = groups[i];
        let skipped = rel.is_empty() || boundary_file(rel);
        defs.iter()
            .map(|(path, n, v)| {
                if skipped {
                    ProcSummary { proc_name: n.to_string(), params: v.parameters.iter().map(|p| p.name.to_string()).collect(), ..Default::default() }
                } else {
                    let mut s = summarize(n, path.is_empty(), v, &builtin);
                    // A test-only file's stores never run in the production build: the null refusal is the production build's fact
                    // (`NameFacts::refuses_null`), and the census with tests counts them itself.
                    if crate::sem::gen::test_only(rel) {
                        s.loose.clear();
                    }
                    s
                }
            })
            .collect()
    };
    let per_file: Vec<Vec<ProcSummary>> = if sem.cacheable() {
        let keys: Vec<u128> = by_file.values().map(|(k, _)| *k).collect();
        crate::incr::keyed_by("byname-summaries-v7", 0, &keys, of_file)
    } else {
        crate::sem::par_map(&(0..groups.len()).collect::<Vec<_>>(), |i| of_file(*i))
    };
    // Each summary with the type its `src` is (`/` for a global proc), in the order the files were grouped.
    let owners = by_file.values().flat_map(|(_, defs)| defs.iter().map(|(path, _, _)| if path.is_empty() { "/" } else { *path }));
    let locs: Vec<(&str, u32)> = by_file.iter().flat_map(|(rel, (_, defs))| defs.iter().map(move |(_, _, v)| (*rel, v.location.line))).collect();
    let summaries: Vec<(&str, ProcSummary)> = owners.zip(per_file.into_iter().flatten()).collect();
    let (reached, how) = reached_how(&summaries, &names);
    let plain: Vec<&ProcSummary> = summaries.iter().map(|(_, s)| s).collect();
    let carrying = carrying_from(&plain, &names);
    let (callable, _) = crate::dm::value_procs::callable_names(sem);
    let mut var_names: HashSet<String> = HashSet::new();
    for t in sem.objtree.iter_types() {
        var_names.extend(t.get().vars.keys().cloned());
    }
    let guarded = guarded_names(&summaries, &locs, &|n| callable.contains_key(n), &|n| var_names.contains(n), &|a, b| {
        sem.is_subtype(a, b) || sem.is_subtype(b, a)
    });
    let mut loose: HashMap<String, BTreeSet<Option<String>>> = HashMap::new();
    for (owner, s) in &summaries {
        for (n, o) in s.loose.iter().filter(|(n, _)| lists.contains(n)) {
            let at = match o {
                Owner::Any => None,
                // A bare store in a global proc writes a global var: the root's.
                Owner::Src => Some(owner.to_string()),
                Owner::Type(t) => Some(t.clone()),
            };
            loose.entry(n.clone()).or_default().insert(at);
        }
    }
    NameFacts { reached, filter: NameFilter { names: names.into_iter().collect(), carrying, lists }, how, guarded, loose, unfresh_values }
}

/// Whether a type's own value for a var (`v`) is a fresh list (`field_census::fresh_list_expr`): none is not.
pub fn fresh_value(v: &dreammaker::objtree::VarValue, builtin: &dyn Fn(&str) -> bool) -> bool {
    v.expression.as_ref().is_some_and(|e| super::fresh_list_expr(e, builtin, &|_| false))
}

/// `var/list` name (of `lists`) -> the types whose own value for it is not a fresh list ([`NameFacts::unfresh_values`]).
/// A value in a test-only file is left out, as its stores are ([`name_facts`]).
fn unfresh_values(sem: &Sem, lists: &BTreeSet<String>, builtin: &dyn Fn(&str) -> bool) -> HashMap<String, Vec<String>> {
    let mut out: HashMap<String, Vec<String>> = HashMap::new();
    for t in sem.objtree.iter_types() {
        for (n, v) in &t.get().vars {
            if !lists.contains(n) || fresh_value(&v.value, builtin) {
                continue;
            }
            let at = if v.value.location.is_builtins() { v.declaration.as_ref().map(|d| d.location) } else { Some(v.value.location) };
            if at.and_then(|l| sem.file_of(l)).is_some_and(crate::sem::gen::test_only) {
                continue;
            }
            let path = if t.get().path.is_empty() { "/".to_string() } else { t.get().path.clone() };
            out.entry(n.clone()).or_default().push(path);
        }
    }
    out
}

/// The name values that reach a guarded call's name (`GUARDED_NAME_CALLS`, through any chain of parameters) and are not `callable`,
/// with where each is passed and the chain it takes; and how the guarded calls are fed. `locs[i]` is the file and line of
/// `summaries[i]`'s definition. A call on `src` lands only in the definitions of the callee on types related to the caller's (`related`:
/// either is a subtype of the other) or global ones; any other call, in every definition of the name. A text that names a declared var
/// (`is_var`) is a var name: the dispatchers that take a var or a proc through one parameter (`condition_holds()`) read a var by it, and
/// this flow does not see that branch.
fn guarded_names(
    summaries: &[(&str, ProcSummary)],
    locs: &[(&str, u32)],
    callable: &dyn Fn(&str) -> bool,
    is_var: &dyn Fn(&str) -> bool,
    related: &dyn Fn(&str, &str) -> bool,
) -> GuardedNames {
    // proc name -> the summaries defining it.
    let mut defs: HashMap<&str, Vec<usize>> = HashMap::new();
    for (k, (_, s)) in summaries.iter().enumerate() {
        defs.entry(s.proc_name.as_str()).or_default().push(k);
    }
    // Whether a call made by summary `j` at `site` can run definition `k`, and the parameter of `k` an argument at `pos` lands in.
    let lands_in = |j: usize, site: &Site, pos: &Pos, k: usize| -> Option<String> {
        let caller = summaries[j].0;
        let owner = summaries[k].0;
        if site.recv == Recv::Src && caller != "/" && owner != "/" && owner != caller && !related(owner, caller) {
            return None;
        }
        let ps = &summaries[k].1.params;
        match pos {
            Pos::At(i) => ps.get(*i),
            Pos::Named(n) => ps.iter().find(|p| *p == n),
        }
        .cloned()
    };
    // callee name -> the parameter edges and the name edges of calls to it: (caller summary, its parameter or the name, site, position).
    // Only the callees on a path to the guard are ever looked up, so the walk costs the edges into those, not every call in the program.
    let mut param_calls: HashMap<&str, Vec<(usize, &String, &Site, &Pos)>> = HashMap::new();
    let mut name_calls: HashMap<&str, Vec<(usize, &String, &Site, &Pos)>> = HashMap::new();
    for (j, (_, s)) in summaries.iter().enumerate() {
        for (p, i, pos) in &s.param_edges {
            if let Some(site) = s.sites.get(*i) {
                param_calls.entry(site.callee.as_str()).or_default().push((j, p, site, pos));
            }
        }
        for (n, i, pos) in &s.name_edges {
            if let Some(site) = s.sites.get(*i) {
                name_calls.entry(site.callee.as_str()).or_default().push((j, n, site, pos));
            }
        }
    }
    // The parameters a name passes through to a guarded call's name, backward from the guarded calls' second parameter, each with the
    // next step toward it.
    let mut next: HashMap<(usize, String), Option<(usize, String)>> = HashMap::new();
    let mut queue: Vec<(usize, String)> = Vec::new();
    for g in GUARDED_NAME_CALLS {
        for &k in defs.get(g).into_iter().flatten() {
            if let Some(p) = summaries[k].1.params.get(1) {
                if next.insert((k, p.clone()), None).is_none() {
                    queue.push((k, p.clone()));
                }
            }
        }
    }
    // (summary, parameter) -> the parameters passed into it (on a path to the guard).
    let mut into: HashMap<(usize, String), Vec<(usize, String)>> = HashMap::new();
    let mut at = 0;
    while at < queue.len() {
        let key = queue[at].clone();
        at += 1;
        let callee = summaries[key.0].1.proc_name.as_str();
        for &(j, p, site, pos) in param_calls.get(callee).into_iter().flatten() {
            if lands_in(j, site, pos, key.0).as_ref() != Some(&key.1) {
                continue;
            }
            let from = (j, p.clone());
            into.entry(key.clone()).or_default().push(from.clone());
            if !next.contains_key(&from) {
                next.insert(from.clone(), Some(key.clone()));
                queue.push(from);
            }
        }
    }
    let chain = |mut key: (usize, String)| -> String {
        let mut out = Vec::new();
        loop {
            let (k, p) = &key;
            out.push(format!("{}({})", summaries[*k].1.proc_name, p));
            match next.get(&key) {
                Some(Some(n)) => key = n.clone(),
                _ => break,
            }
        }
        out.join(" -> ")
    };
    let mut out = GuardedNames::default();
    let mut seen: BTreeSet<Refusal> = BTreeSet::new();
    // The path parameters some written name value is passed to.
    let mut written: HashSet<(usize, String)> = HashSet::new();
    for key in queue.iter() {
        let callee = summaries[key.0].1.proc_name.as_str();
        for &(j, n, site, pos) in name_calls.get(callee).into_iter().flatten() {
            if lands_in(j, site, pos, key.0).as_ref() != Some(&key.1) {
                continue;
            }
            written.insert(key.clone());
            if callable(n) {
                continue;
            }
            if is_var(n) {
                out.var_names += 1;
                continue;
            }
            let (owner, s) = &summaries[j];
            let (file, line) = locs[j];
            seen.insert(Refusal {
                file: file.to_string(),
                line,
                owner: owner.to_string(),
                proc_name: s.proc_name.clone(),
                name: n.clone(),
                callee: chain(key.clone()),
            });
        }
    }
    out.refused = seen.into_iter().collect();
    // A guarded call through a parameter is seen when a written name reaches that parameter through the path (backward over `into`).
    let reached_by_written = |start: (usize, String)| -> bool {
        let mut seen: HashSet<(usize, String)> = HashSet::new();
        let mut stack = vec![start];
        while let Some(k) = stack.pop() {
            if !seen.insert(k.clone()) {
                continue;
            }
            if written.contains(&k) {
                return true;
            }
            stack.extend(into.get(&k).into_iter().flatten().cloned());
        }
        false
    };
    for (j, (_, s)) in summaries.iter().enumerate() {
        for g in &s.guarded {
            out.calls += 1;
            match g {
                Guarded::Named => out.named += 1,
                Guarded::Param(p) if reached_by_written((j, p.clone())) => out.through_params += 1,
                _ => out.from_stores += 1,
            }
        }
    }
    out
}

/// Proc name -> the parameter names of each of its definitions.
fn params_of<'s>(summaries: impl Iterator<Item = &'s ProcSummary>) -> HashMap<&'s str, Vec<&'s [String]>> {
    let mut out: HashMap<&str, Vec<&[String]>> = HashMap::new();
    // All consumers join by (proc name, parameter) and translate through the
    // parameter list. Identical signatures give the same result even for
    // unrelated owners. Keep the first occurrence in declaration order.
    let mut seen = HashSet::new();
    for s in summaries {
        let key = (s.proc_name.as_str(), s.params.as_slice());
        if seen.insert(key) {
            out.entry(key.0).or_default().push(key.1);
        }
    }
    out
}

/// The parameters an argument at `pos` of `callee` lands in, each with its definition's parameter list; None when no definition takes it.
fn targets<'d>(params_of: &HashMap<&str, Vec<&'d [String]>>, callee: &str, pos: &Pos) -> Option<Vec<(&'d [String], &'d String)>> {
    let defs = params_of.get(callee)?;
    let out: Vec<(&[String], &String)> = defs
        .iter()
        .filter_map(|d| match pos {
            Pos::At(i) => d.get(*i).map(|p| (*d, p)),
            Pos::Named(n) => d.iter().find(|p| *p == n).map(|p| (*d, p)),
        })
        .collect();
    if out.is_empty() { None } else { Some(out) }
}

/// A callee's receiver `r`, in the terms of a definition with parameters `d`, in the caller's terms at `site`. A parameter the call
/// does not pass reaches any owner (fail closed).
fn translate(r: &Recv, site: &Site, d: &[String]) -> Recv {
    match r {
        Recv::Any => Recv::Any,
        Recv::Global => Recv::Global,
        Recv::Src => site.recv.clone(),
        Recv::Param(p) => {
            let at = d.iter().position(|x| x == p);
            site.args
                .iter()
                .find(|(pos, _)| match pos {
                    Pos::At(i) => Some(*i) == at,
                    Pos::Named(n) => n == p,
                })
                .map(|(_, r)| r.clone())
                .unwrap_or(Recv::Any)
        }
    }
}

/// The parameters a name in `names` can flow into, forward through the calls. A worklist over the parameters: a parameter's edges are
/// followed once, when it first joins (a sweep over every edge per round cost minutes on the whole program).
fn carrying_from(summaries: &[&ProcSummary], names: &HashSet<String>) -> BTreeSet<(String, String)> {
    let po = params_of(summaries.iter().copied());
    // (proc, parameter) -> the param edges that carry it on: (summary, call index, position).
    let mut onward: HashMap<(&str, &str), Vec<(&ProcSummary, usize, &Pos)>> = HashMap::new();
    for s in summaries {
        for (p, i, pos) in &s.param_edges {
            onward.entry((s.proc_name.as_str(), p.as_str())).or_default().push((s, *i, pos));
        }
    }
    let mut out: BTreeSet<(String, String)> = BTreeSet::new();
    let mut queue: Vec<(String, String)> = Vec::new();
    let land = |out: &mut BTreeSet<(String, String)>, queue: &mut Vec<(String, String)>, s: &ProcSummary, i: usize, pos: &Pos| {
        if let Some(site) = s.sites.get(i) {
            for (_, p) in targets(&po, &site.callee, pos).unwrap_or_default() {
                let key = (site.callee.clone(), p.clone());
                if out.insert(key.clone()) {
                    queue.push(key);
                }
            }
        }
    };
    for s in summaries {
        for (n, i, pos) in &s.name_edges {
            if names.contains(n) {
                land(&mut out, &mut queue, s, *i, pos);
            }
        }
    }
    while let Some((proc_name, p)) = queue.pop() {
        if let Some(edges) = onward.get(&(proc_name.as_str(), p.as_str())) {
            for (s, i, pos) in edges.iter() {
                land(&mut out, &mut queue, s, *i, pos);
            }
        }
    }
    out
}

/// The fixed point over the summaries (each with the type its `src` is), kept to the names in `names`: each reached name with the
/// owners it reaches, and the first way it gets in ([`NameFacts::how`]).
fn reached_how(summaries: &[(&str, ProcSummary)], names: &HashSet<String>) -> (BTreeMap<String, Reach>, BTreeMap<String, String>) {
    let po = params_of(summaries.iter().map(|(_, s)| s));
    // (proc, parameter) -> whose vars it reaches, in the terms of the proc's definitions.
    let mut kept: HashMap<(String, String), BTreeSet<Recv>> = HashMap::new();
    for (_, s) in summaries {
        for (p, r) in &s.kept_params {
            kept.entry((s.proc_name.clone(), p.clone())).or_default().insert(r.clone());
        }
        // The by-name writer's name is the one sink no read shows (it switches on the name and stores its src's var of that name).
        if s.proc_name == "set_var_by_name" || s.proc_name.starts_with("set_var_by_name_part") {
            if let Some(first) = s.params.first() {
                kept.entry((s.proc_name.clone(), first.clone())).or_default().insert(Recv::Src);
            }
        }
    }
    // What an argument at `pos` of `site` reaches, in the caller's terms. A callee no definition takes the argument of keeps it, for any
    // owner (fail closed).
    let reach_at = |kept: &HashMap<(String, String), BTreeSet<Recv>>, site: &Site, pos: &Pos| -> BTreeSet<Recv> {
        match targets(&po, &site.callee, pos) {
            Some(ts) => ts
                .iter()
                .flat_map(|(d, p)| kept.get(&(site.callee.clone(), (*p).clone())).into_iter().flatten().map(|r| translate(r, site, d)))
                .collect(),
            None => BTreeSet::from([Recv::Any]),
        }
    };
    // The fixed point as a worklist over the param edges: an edge is evaluated again only when a parameter it reads from grew (a sweep
    // over every edge per round cost minutes on the whole program). The kept sets only grow, so this reaches the same point.
    let edges: Vec<(&ProcSummary, &String, &Site, &Pos)> = summaries
        .iter()
        .flat_map(|(_, s)| s.param_edges.iter().filter_map(move |(p, i, pos)| s.sites.get(*i).map(|site| (s, p, site, pos))))
        .collect();
    // (callee, parameter) -> the edges whose argument lands there.
    let mut readers: HashMap<(String, String), Vec<usize>> = HashMap::new();
    for (e, (_, _, site, pos)) in edges.iter().enumerate() {
        for (_, p) in targets(&po, &site.callee, pos).unwrap_or_default() {
            readers.entry((site.callee.clone(), p.clone())).or_default().push(e);
        }
    }
    let mut queued = vec![true; edges.len()];
    let mut queue: Vec<usize> = (0..edges.len()).rev().collect();
    while let Some(e) = queue.pop() {
        queued[e] = false;
        let (s, p, site, pos) = edges[e];
        let add = reach_at(&kept, site, pos);
        if add.is_empty() {
            continue;
        }
        let key = (s.proc_name.clone(), p.clone());
        let set = kept.entry(key.clone()).or_default();
        let mut grew = false;
        for r in add {
            grew |= set.insert(r);
        }
        if grew {
            for &d in readers.get(&key).into_iter().flatten() {
                if !queued[d] {
                    queued[d] = true;
                    queue.push(d);
                }
            }
        }
    }
    // A receiver in a definition's terms as an owner: `src` is its type, `global` the globals; a parameter is whatever its callers pass,
    // which this point does not pair with the name, so it is any owner, as is an unproven receiver.
    let owner_of = |owner: &str, r: &Recv| -> Option<String> {
        match r {
            Recv::Src if owner != "/" => Some(owner.to_string()),
            Recv::Global => Some("/".to_string()),
            _ => None,
        }
    };
    let mut out: BTreeMap<String, Reach> = BTreeMap::new();
    let mut how: BTreeMap<String, String> = BTreeMap::new();
    let mut note = |n: &String, owner: Option<String>, way: String| {
        let e = out.entry(n.clone()).or_default();
        match owner {
            Some(o) => {
                e.owners.insert(o);
                how.entry(n.clone()).or_insert(way);
            }
            // The way that reaches every owner is the one that blocks the name's lists: it replaces an owner-bound one.
            None => {
                if !e.any {
                    how.insert(n.clone(), format!("{way} (any owner)"));
                }
                e.any = true;
            }
        }
    };
    for (owner, s) in summaries {
        for (n, r) in s.kept_names.iter().filter(|(n, _)| names.contains(n)) {
            note(n, owner_of(owner, r), format!("kept in {}", s.proc_name));
        }
        for (n, i, pos) in &s.name_edges {
            if !names.contains(n) {
                continue;
            }
            let Some(site) = s.sites.get(*i) else { continue };
            for r in reach_at(&kept, site, pos) {
                note(n, owner_of(owner, &r), format!("to {}", site.callee));
            }
        }
    }
    (out, how)
}

#[cfg(test)]
mod guarded_names_tests {
    use super::*;

    fn def(name: &str, params: &[&str]) -> ProcSummary {
        ProcSummary { proc_name: name.to_string(), params: params.iter().map(|p| p.to_string()).collect(), ..Default::default() }
    }

    #[test]
    fn gen_keeps_distinct_parameter_orders_once_per_name() {
        let defs = [def("f", &["a", "b"]), def("f", &["a", "b"]), def("f", &["b", "a"]), def("g", &["a", "b"])];
        let po = params_of(defs.iter());
        let named = targets(&po, "f", &Pos::Named("a".into())).unwrap();
        assert_eq!(named.len(), 2);
        assert_eq!(named[0].0[0], "a");
        assert_eq!(named[1].0[0], "b");
        assert_eq!(targets(&po, "g", &Pos::At(1)).unwrap().len(), 1);
    }

    fn call(callee: &str, recv: Recv) -> Site {
        Site { callee: callee.to_string(), recv, args: Vec::new() }
    }

    /// The power plant test's shape: a helper passes its parameter to call_named()'s name, and callers hand it text names. A name no code
    /// takes as a value is refused, with its chain; a callable one and a declared var's name are not; a name only another type's helper
    /// of the same name would forward (a call on src) does not reach.
    #[test]
    fn a_text_name_reaching_the_guard_is_refused() {
        let guard = def("call_named", &["target", "name"]);
        let mut step = def("pp_step", &["D", "step"]);
        step.sites = vec![call("call_named", Recv::Any)];
        step.param_edges.insert(("step".into(), 0, Pos::At(1)));
        step.guarded.push(Guarded::Param("step".into()));
        // An unrelated type's own pp_step that never reaches the guard.
        let other = def("pp_step", &["D", "step"]);
        let mut test = def("Run", &[]);
        test.sites = vec![call("pp_step", Recv::Any)];
        for n in ["field_react", "sm_step", "injecting"] {
            test.name_edges.insert((n.into(), 0, Pos::At(1)));
        }
        let mut unrelated = def("Run", &[]);
        unrelated.sites = vec![call("pp_step", Recv::Src)];
        unrelated.name_edges.insert(("not_a_proc".into(), 0, Pos::At(1)));
        let summaries = vec![("/", guard), ("/", step), ("/datum/other", other), ("/datum/unit_test/pp", test), ("/datum/far", unrelated)];
        let locs = vec![("a.dm", 1), ("b.dm", 2), ("c.dm", 3), ("t.dm", 4), ("f.dm", 5)];
        // pp_step's guard-reaching definition is global, so the src call from /datum/far lands there too: only an unrelated type's
        // own definition is skipped, which the second case pins below.
        let g = guarded_names(&summaries, &locs, &|n| n == "sm_step", &|n| n == "injecting", &|a, b| a == b);
        let names: Vec<&str> = g.refused.iter().map(|r| r.name.as_str()).collect();
        assert_eq!(names, vec!["not_a_proc", "field_react"], "{:?}", g.refused);
        assert_eq!(g.refused[1].callee, "pp_step(step) -> call_named(name)");
        assert_eq!(g.var_names, 1);
        assert_eq!((g.calls, g.through_params, g.from_stores), (1, 1, 0));

        // A src call lands only in related types' definitions: a typed helper on /datum/a does not take /datum/b's names.
        let guard = def("call_named", &["target", "name"]);
        let mut helper = def("press", &["key"]);
        helper.sites = vec![call("call_named", Recv::Any)];
        helper.param_edges.insert(("key".into(), 0, Pos::At(1)));
        let mut caller = def("Run", &[]);
        caller.sites = vec![call("press", Recv::Src)];
        caller.name_edges.insert(("changeLabel".into(), 0, Pos::At(0)));
        let summaries = vec![("/", guard), ("/datum/a", helper), ("/datum/b", caller)];
        let locs = vec![("a.dm", 1), ("b.dm", 2), ("c.dm", 3)];
        let g = guarded_names(&summaries, &locs, &|_| false, &|_| false, &|a, b| a == b);
        assert!(g.refused.is_empty(), "{:?}", g.refused);
    }
}
