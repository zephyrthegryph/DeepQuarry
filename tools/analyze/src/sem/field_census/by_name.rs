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

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, serde::Serialize, serde::Deserialize)]
pub enum Pos {
    At(usize),
    Named(String),
}

/// The list methods that keep an argument (as an element); every other list method reads it.
const KEEPING_METHODS: &[&str] = &["Add", "Insert", "Splice"];
const READING_METHODS: &[&str] = &["Find", "Remove", "RemoveAll", "Cut", "Copy", "Swap", "Join"];

struct Walk<'a> {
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
            Term::String(s) => self.note_text(s, u),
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
            // A list literal, `pick()`, a dynamic or external call and anything else: every name in it is kept.
            _ => {
                let wrapped = Expression::Base { term: Box::new(dreammaker::ast::Spanned::new(Default::default(), t.clone())), follow: Box::new([]) };
                crate::sem::ast::walk_expr(&wrapped, &mut |x| {
                    if let Some(term) = x.as_term() {
                        match term {
                            Term::Ident(n) if self.params.contains(n.as_str()) => {
                                self.kept_params.insert((self.proc_name.clone(), n.to_string()));
                            }
                            Term::String(s) => {
                                self.kept_names.extend(names_in(s).into_iter().filter(|n| name_like(n)).map(str::to_string));
                            }
                            Term::InterpString(first, parts) => {
                                let pieces = std::iter::once(first.as_str()).chain(parts.iter().map(|(_, p)| &**p));
                                self.kept_names.extend(pieces.flat_map(names_in).filter(|n| name_like(n)).map(str::to_string));
                            }
                            Term::Call(n, a) if n.as_str() == "nameof" && a.len() == 1 => {
                                if let Some(name) = last_name(&a[0]).filter(|n| name_like(n)) {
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

/// What one proc definition does with name values and with its own parameters: a function of its body and parameters only, so the
/// semantic record keeps one digest of them per file (`sem::incremental`, `names`) and an edit that changes none leaves the reached set
/// (and the by-name generators reading it) as stored.
#[derive(Clone, Debug, Default, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
pub struct ProcSummary {
    pub proc_name: String,
    pub params: Vec<String>,
    /// Its parameters used where they may reach a var.
    pub kept_params: BTreeSet<String>,
    /// (its parameter, callee, position) for each parameter passed on.
    pub param_edges: BTreeSet<(String, String, Pos)>,
    /// Name values kept.
    pub kept_names: BTreeSet<String>,
    /// (name, callee, position) for each name value passed as an argument.
    pub name_edges: BTreeSet<(String, String, Pos)>,
}

/// The summary of one definition. `builtin`: whether a global proc name is a built-in.
pub fn summarize(proc_name: &str, v: &dreammaker::objtree::ProcValue, builtin: &dyn Fn(&str) -> bool) -> ProcSummary {
    let params: Vec<String> = v.parameters.iter().map(|p| p.name.to_string()).collect();
    let mut w = Walk {
        params: params.iter().cloned().collect(),
        proc_name: proc_name.to_string(),
        builtin,
        kept_params: HashSet::new(),
        param_edges: Vec::new(),
        kept_names: BTreeSet::new(),
        name_edges: Vec::new(),
    };
    if let Some(code) = v.code.as_ref() {
        w.block(code);
    }
    ProcSummary {
        proc_name: proc_name.to_string(),
        params,
        kept_params: w.kept_params.into_iter().map(|(_, p)| p).collect(),
        param_edges: w.param_edges.into_iter().map(|((_, p), c, pos)| (p, c, pos)).collect(),
        kept_names: w.kept_names,
        name_edges: w.name_edges.into_iter().collect(),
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
}

impl NameFilter {
    /// One summary as the record digests it, or None when nothing in it can move the reached set.
    pub fn line(&self, owner: &str, s: &ProcSummary) -> Option<String> {
        let kept: Vec<&String> = s.kept_names.iter().filter(|n| self.names.contains(*n)).collect();
        let edges: Vec<&(String, String, Pos)> = s.name_edges.iter().filter(|(n, _, _)| self.names.contains(n)).collect();
        let carried = |p: &String| self.carrying.contains(&(s.proc_name.clone(), p.clone()));
        let kept_params: Vec<&String> = s.kept_params.iter().filter(|p| carried(p)).collect();
        let param_edges: Vec<&(String, String, Pos)> = s.param_edges.iter().filter(|(p, _, _)| carried(p)).collect();
        if kept.is_empty() && edges.is_empty() && kept_params.is_empty() && param_edges.is_empty() {
            return None;
        }
        Some(format!("{owner}|{}|{kept:?}|{edges:?}|{kept_params:?}|{param_edges:?}", s.proc_name))
    }
}

/// What the program does with names: the typed lists it reaches by name, and the record's filter.
pub struct NameFacts {
    pub reached: BTreeSet<String>,
    pub filter: NameFilter,
}

/// The `var/list/T` var names the program reaches by name (see the module doc), with the record's filter. Test code counts.
pub fn name_facts(sem: &Sem) -> NameFacts {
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
    // Each file's definitions (`iter_types` includes the root), summarized per file and cached in the `incr` store by the file's content
    // in the macro environment (`Sem::location_key`), as `sem::procs::per_file` does: after an edit only the edited files' bodies are decoded
    // and walked, so `analyze gen` pays for the files it changed, not for every body. A summary reads only its own body and the fixed set
    // of built-in proc names.
    let mut by_file: std::collections::BTreeMap<&str, (u128, Vec<(&str, &dreammaker::objtree::ProcValue)>)> = std::collections::BTreeMap::new();
    for t in sem.objtree.iter_types() {
        for (pname, procs) in &t.get().procs {
            for v in &procs.value {
                if !v.location.is_builtins() {
                    let rel = sem.file_of(v.location).unwrap_or("");
                    by_file.entry(rel).or_insert_with(|| (sem.location_key(v.location), Vec::new())).1.push((pname.as_str(), v));
                }
            }
        }
    }
    let groups: Vec<(&str, &Vec<(&str, &dreammaker::objtree::ProcValue)>)> = by_file.iter().map(|(rel, (_, defs))| (*rel, defs)).collect();
    // The by-name writer and readers, and a definition with no file, take part with their parameters only.
    let of_file = |i: usize| -> Vec<ProcSummary> {
        let (rel, defs) = groups[i];
        let skipped = rel.is_empty() || boundary_file(rel);
        defs.iter()
            .map(|(n, v)| {
                if skipped {
                    ProcSummary { proc_name: n.to_string(), params: v.parameters.iter().map(|p| p.name.to_string()).collect(), ..Default::default() }
                } else {
                    summarize(n, v, &builtin)
                }
            })
            .collect()
    };
    let per_file: Vec<Vec<ProcSummary>> = if sem.cacheable() {
        let keys: Vec<u128> = by_file.values().map(|(k, _)| *k).collect();
        crate::incr::keyed_by("byname-summaries-v2", 0, &keys, of_file)
    } else {
        crate::sem::par_map(&(0..groups.len()).collect::<Vec<_>>(), |i| of_file(*i))
    };
    let summaries: Vec<ProcSummary> = per_file.into_iter().flatten().collect();
    let reached = reached_from(&summaries, &names);
    let carrying = carrying_from(&summaries, &names);
    NameFacts { reached, filter: NameFilter { names: names.into_iter().collect(), carrying } }
}

/// Proc name -> the parameter names of each of its definitions.
fn params_of(summaries: &[ProcSummary]) -> HashMap<&str, Vec<&[String]>> {
    let mut out: HashMap<&str, Vec<&[String]>> = HashMap::new();
    for s in summaries {
        out.entry(s.proc_name.as_str()).or_default().push(&s.params);
    }
    out
}

/// The parameters an argument at `pos` of `callee` lands in; None when no definition takes it.
fn targets(params_of: &HashMap<&str, Vec<&[String]>>, callee: &str, pos: &Pos) -> Option<Vec<(String, String)>> {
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
}

/// The parameters a name in `names` can flow into, forward through the calls.
fn carrying_from(summaries: &[ProcSummary], names: &HashSet<String>) -> BTreeSet<(String, String)> {
    let po = params_of(summaries);
    let mut out: BTreeSet<(String, String)> = BTreeSet::new();
    for s in summaries {
        for (n, callee, pos) in &s.name_edges {
            if names.contains(n) {
                out.extend(targets(&po, callee, pos).unwrap_or_default());
            }
        }
    }
    loop {
        let before = out.len();
        for s in summaries {
            for (p, callee, pos) in &s.param_edges {
                if out.contains(&(s.proc_name.clone(), p.clone())) {
                    out.extend(targets(&po, callee, pos).unwrap_or_default());
                }
            }
        }
        if out.len() == before {
            break;
        }
    }
    out
}

/// The fixed point over the summaries, kept to the names in `names`.
pub fn reached_from(summaries: &[ProcSummary], names: &HashSet<String>) -> BTreeSet<String> {
    let po = params_of(summaries);
    let mut kept: HashSet<(String, String)> = HashSet::new();
    for s in summaries {
        kept.extend(s.kept_params.iter().map(|p| (s.proc_name.clone(), p.clone())));
        // The by-name writer's name is the one sink no read shows (it switches on the name and stores the branch's var).
        if s.proc_name == "set_var_by_name" || s.proc_name.starts_with("set_var_by_name_part") {
            if let Some(first) = s.params.first() {
                kept.insert((s.proc_name.clone(), first.clone()));
            }
        }
    }
    // A callee no definition takes the argument of keeps it (fail closed).
    let reaches = |kept: &HashSet<(String, String)>, callee: &str, pos: &Pos| match targets(&po, callee, pos) {
        Some(ts) => ts.iter().any(|t| kept.contains(t)),
        None => true,
    };
    loop {
        let before = kept.len();
        for s in summaries {
            for (p, callee, pos) in &s.param_edges {
                let from = (s.proc_name.clone(), p.clone());
                if !kept.contains(&from) && reaches(&kept, callee, pos) {
                    kept.insert(from);
                }
            }
        }
        if kept.len() == before {
            break;
        }
    }
    let mut out = BTreeSet::new();
    for s in summaries {
        out.extend(s.kept_names.iter().filter(|n| names.contains(*n)).cloned());
        for (n, callee, pos) in &s.name_edges {
            if names.contains(n) && reaches(&kept, callee, pos) {
                out.insert(n.clone());
            }
        }
    }
    out
}
