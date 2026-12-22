//! analyze sem annotate-returns [--with-tests] [--objects] [--apply]
//!
//! Infer one contract for the complete family, including overrides and writes
//! to the implicit result. Leave an unresolved family unchanged. Prefer native
//! clauses, using checked return comments for unions and type paths. Procedures
//! without a value-producing exit return null. Generated declarations belong
//! to their generators.
//!
//! The default proof uses the strict census fixed point. Use --modular to
//! consume separately checked field and parameter contracts, or --check for
//! the zero-baseline modular gate (both missing and unproven returns). Add
//! --evidence to an inference run for the per-definition source locations
//! and unknowns blocking each family.

use std::collections::BTreeMap;
use std::fmt::Write as _;
use std::path::Path;

use dreammaker::objtree::TypeRef;

use super::{type_path, Census, St};
use crate::sem::Sem;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(super) enum Projection<T> {
    Param(T),
    Element(T),
    PathDefault(T, T, T),
    Instance(T),
    Field(T, T),
    Call(T, T),
    Method(T),
    Dispatch(T, T),
    Global(T),
    OpArg(T),
}

impl<T> Projection<T> {
    pub(super) fn bind<U>(self, f: impl Fn(T) -> Option<U>) -> Option<Projection<U>> {
        Some(match self {
            Self::Param(n) => Projection::Param(f(n)?),
            Self::Instance(n) => Projection::Instance(f(n)?),
            Self::Element(n) => Projection::Element(f(n)?),
            Self::PathDefault(m, c, d) => Projection::PathDefault(f(m)?, f(c)?, f(d)?),
            Self::Field(t, k) => Projection::Field(f(t)?, f(k)?),
            Self::Dispatch(t, k) => Projection::Dispatch(f(t)?, f(k)?),
            Self::Method(n) => Projection::Method(f(n)?),
            Self::Call(t, k) => Projection::Call(f(t)?, f(k)?),
            Self::Global(n) => Projection::Global(f(n)?),
            Self::OpArg(n) => Projection::OpArg(f(n)?),
        })
    }
}

/// The return contract uses the same type grammar as fields for types
/// that do not have a native result clause (paths and heterogeneous unions).
pub(super) fn inline_contract(line: &str) -> Option<(super::Decl, Option<Projection<&str>>)> {
    let (prefix, rest) = line.split_once("/*returns:")?;
    let typed_instance = prefix.rsplit_once(") as /").is_some_and(|(_, base)| !base.trim().is_empty()) && rest.trim_start().starts_with("instance(");
    // Preserve the native /list result for DM consumers while adding element facts.
    let typed_list = prefix.trim_end().ends_with(") as /list")
        && ["list(", "record(", "tuple(", "nested(", "alist("].iter().any(|kind| rest.trim_start().starts_with(kind));
    if !prefix.trim_end().ends_with(')') && !typed_instance && !typed_list {
        return None;
    }
    let mut body = rest.split_once("*/")?.0.trim();
    let mut param = None;
    if let Some((kind, tail)) = body.split_once('(').filter(|(k, _)| matches!(*k, "param" | "instance" | "element" | "path_default" | "field" | "call" | "method" | "dispatch" | "global" | "op_arg")) {
        let (names, fixed) = tail.split_once(')')?;
        let names = names.split(',').map(str::trim).collect::<Vec<_>>();
        if names.iter().any(|name| name.is_empty() || !name.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_')) {
            return None;
        }
        param = Some(match (kind, &names[..]) {
            ("param", &[n]) => Projection::Param(n),
            ("instance", &[n]) if typed_instance && fixed.trim().is_empty() => Projection::Instance(n),
            ("element", &[n]) => Projection::Element(n),
            ("path_default", &[m,c,d]) => Projection::PathDefault(m,c,d),
            ("field", &[t, k]) => Projection::Field(t, k),
            ("dispatch", &[t, k]) => Projection::Dispatch(t, k),
            ("method", &[n]) => Projection::Method(n),
            ("call", &[t, k]) => Projection::Call(t, k),
            ("global", &[n]) => Projection::Global(n),
            ("op_arg", &[n]) => Projection::OpArg(n),
            _ => return None,
        });
        if fixed.trim().is_empty() {
            return Some((super::Decl::OneOf(Vec::new()), param));
        }
        body = fixed.trim_start().strip_prefix('|')?.trim_start();
    }
    if typed_list && body == "list(T)" {
        return Some((super::Decl::List(None), None));
    }
    // Fixed alternatives of a projection must provide the same element
    // contracts as ordinary results. A projected arm alone is not evidence
    // for an additional unspecialized list.
    if param.is_some() && body != "null" && !super::field_contracts::complete(&super::super::field_annotation::parse(body).ok()?.ty) {
        return None;
    }
    let mut contract = super::decl_of_annotation(body)?;
    if matches!(contract, super::Decl::List(None)) {
        use super::super::field_annotation::{parse, Alt};
        let schema = parse(body).ok()?;
        if let [Alt::List(Some(keys), None)] = schema.ty.non_null().as_slice() {
            if let [Alt::Obj(path)] = keys.non_null().as_slice() {
                contract = super::Decl::List(Some(path.clone()));
            }
        }
    }
    (!matches!(contract, super::Decl::Untyped(None))).then_some((contract, param))
}

/// Match a generated zero-argument alias. Only accept the direct return
/// of one root field, independently of shadowing in the caller's scope.
pub(super) fn system_accessor<'s>(p: dreammaker::objtree::ProcRef<'s>) -> Option<(&'s str, &'s str)> {
    use super::{Expression, Follow, PropertyAccessKind, Statement, Term};
    if !p.ty().is_root() || !p.get().parameters.is_empty() { return None; }
    let [stmt] = &p.get().code.as_ref()?[..] else { return None };
    let Statement::Return(Some(Expression::Base { term, follow })) = &stmt.elem else { return None };
    let global = match &term.elem {
        Term::Ident(n) => n.as_str(),
        Term::GlobalIdent(n) => n.as_str(),
        _ => return None,
    };
    let [member] = &follow[..] else { return None };
    let Follow::Field(PropertyAccessKind::Dot | PropertyAccessKind::SafeDot, field) = &member.elem else { return None };
    Some((global, field))
}

/// The same signature rows checked against Rust dispatch by
/// runtime/tools/test_flight_contract.py. Match both command and arity.
fn flight_result(command: &str, argc: usize) -> Option<St> {
    let schema = include_str!("../../../../../runtime/docs/flight_contract.md");
    for row in schema.split("```flight").nth(1)?.split("```").next()?.lines() {
        let Some((fields, result)) = row.split_once(" -> ") else { continue };
        let mut fields = fields.split_whitespace();
        if !fields.next()?.split('|').any(|name| name == command) || fields.count() != argc {
            continue;
        }
        return Some(match result.trim() {
            "null" => St::Null,
            "json" => St::Text,
            "turf" => St::Obj("/turf".into()),
            "ok" | "world_dir" | "arrival_axis" | "destination_dir" => St::Num,
            "pixel_transition" | "pose" | "stride" | "local_delta" => St::List(None),
            _ => return None,
        });
    }
    None
}

/// The RustyDream Rust-G adapter returns the C string as text. Only match
/// an actual Rust-G dispatch, never a Verdigris/native service or an
/// arbitrary extension that happens to export an identically named symbol.
pub(super) fn rust_g_result(library: &super::Expression, function: &super::Expression) -> Option<Vec<St>> {
    use super::{BinaryOp, Expression, Term};
    use super::super::ast::{as_ident, strip_parens};
    let library = strip_parens(library);
    match library {
        Expression::BinaryOp { op: BinaryOp::Or, lhs, rhs }
            if as_ident(lhs) == Some("__rust_g") && matches!(rhs.as_term(), Some(Term::Call(name, args)) if name == "__detect_rust_g" && args.is_empty()) => {}
        _ if matches!(library.as_term(), Some(Term::String(lib)) if lib.contains("rust_g")) => {}
        _ => return None,
    }
    let Term::String(symbol) = strip_parens(function).as_term()? else { return None };
    let table = include_str!("../../../../../runtime/crates/natives-rustg/src/table.rs");
    if symbol == "get_version" || table.lines().filter_map(|line| line.trim().strip_prefix("(\"")?.split_once('"')).any(|(name, _)| name == symbol) {
        Some(vec![St::Text, St::Null])
    } else {
        None
    }
}

/// Verdigris keyed sight v1 returns [] or [text, turf...]. Tie the
/// projection to the native list builder, including its early empty exit.
/// A change to this ABI requires rechecking the producer and its callers.
fn keyed_sight_v1(source: &str) -> bool {
    let Some((_, body)) = source.split_once("fn glow_corner_view(") else { return false };
    let body = body.split("\n}").next().unwrap_or_default();
    let tail = body.split_whitespace().collect::<String>();
    tail.ends_with(concat!(
        "letSome((key,cells))=keyedelse{returnOk(crate::held::hand_list(&[])?);};",
        "letmutitems:Vec<Held>=Vec::with_capacity(cells.len()+1);",
        "items.push(Held::new_str(key)?);forcincells{",
        "items.push(Held::adopt(HostValue::new_ref(HostType::Turf,c)));}",
        "Ok(crate::held::hand_owned_list(items)?)",
    )) && tail.matches("returnOk(crate::held::hand_list").count() == 1 && tail.matches("hand_owned_list(").count() == 1
}

/// Corner redraw v1 always emits a numeric row count first.
fn redraw_head_v1(source: &str) -> bool {
    let Some((_, body)) = source.split_once("fn glow_corner_draw(") else { return false };
    let tail = body.split("\n}").next().unwrap_or_default().split_whitespace().collect::<String>();
    tail.contains(concat!(
        "letmutout=Vec::with_capacity(1+rows.len()*15);",
        "out.push(HostValue::new_num(takenasf32));",
    )) && tail.ends_with("Ok(crate::held::hand_list(&out)?)")
        && tail.matches("out.").count() == 5 && !tail.contains("returnOk(")
}

impl<'a, 's> super::ProcCx<'a, 's> {
    /// The native view and redraw APIs prefix variable-length data with a
    /// single header. Only the first read of the new list may use it. A view
    /// can be empty, so its projection also requires a length guard.
    pub(super) fn sight_head(&self, name: &str, ix: &super::Expression) -> Option<St> {
        use super::{Expression, Follow, Statement, Term};
        let local = self.locals.get(name)?;
        let [init] = &local.assigns[..] else { return None };
        let Term::Call(wrapper, args) = init.as_term()? else { return None };
        if local.param || local.redeclared || !matches!(ix.as_term(), Some(Term::Int(1))) {
            return None;
        }
        const SOURCE: &str = include_str!("../../../../../verdigris/ffi/src/corners.rs");
        let (kind, chain, arity): (St, &[(&str, &str)], usize) = match (wrapper.as_str(), args.len()) {
            ("lighting_corner_view", 4) if keyed_sight_v1(SOURCE) => (St::Text, &[
                ("lighting_corner_view", "sight_view_keyed_light"),
                ("sight_view_keyed_light", "vg_glow_corner_view"),
            ], 9),
            ("corner_layer_draw", 1) if redraw_head_v1(SOURCE) => (St::Num, &[
                ("corner_layer_draw", "vg_glow_corner_draw"),
            ], 1),
            _ => return None,
        };
        let code = self.owner.get().procs.get(&self.proc_name)?.value.get(self.ordinal)?.code.as_ref()?;
        let first = code.iter().position(|st| matches!(&st.elem, Statement::Var(v)
            if v.name.as_str() == name && v.value.as_ref().is_some_and(|e| std::ptr::eq(e, *init))))?;
        let mut seen = false;
        for statement in &code[first + 1..] {
            let value = match &statement.elem {
                Statement::Var(v) => v.value.as_ref(),
                Statement::Expr(e) => Some(e),
                _ => return None,
            }?;
            let mut reads = false;
            super::walk_stores(value, &mut |e| {
                reads |= matches!(e, Expression::Base { term, .. } if matches!(&term.elem, Term::Ident(id) if id == name));
            });
            if !reads { continue; }
            let read = if kind == St::Text {
                let Expression::TernaryOp { cond, if_, .. } = value else { return None };
                let Term::Call(check, args) = cond.as_term()? else { return None };
                if check != "length" || args.len() != 1 || super::super::ast::as_ident(&args[0]) != Some(name) {
                    return None;
                }
                if_.as_ref()
            } else { value };
            let Expression::Base { term, follow } = read else { return None };
            seen = matches!(&term.elem, Term::Ident(id) if id == name)
                && matches!(&follow[..], [one] if matches!(&one.elem, Follow::Index(_, k) if std::ptr::eq(&**k, ix)));
            break;
        }
        if !seen { return None; }
        let root = self.c.sem.objtree.root();
        for &(from, to) in chain {
            let proc = root.get_proc(from)?;
            let body = proc.get().code.as_ref()?;
            if !matches!(body.last().map(|st| &st.elem), Some(Statement::Return(Some(e)))
                if matches!(e.as_term(), Some(Term::Call(n, args)) if n == to && args.len() == arity)) {
                return None;
            }
            fn safe_prefix(block: &[dreammaker::ast::Spanned<Statement>], allow_empty: bool) -> bool {
                block.iter().all(|st| match &st.elem {
                    Statement::Return(Some(e)) => allow_empty && matches!(e.as_term(), Some(Term::List(v)) if v.is_empty()),
                    Statement::Return(None) => false,
                    other => super::super::ast::stmt_blocks(other).into_iter().all(|b| safe_prefix(b, allow_empty)),
                })
            }
            if !safe_prefix(&body[..body.len()-1], kind == St::Text) { return None; }
        }
        let native = root.get_proc(chain.last()?.1)?;
        (self.c.sem.file_of(native.get().location) == Some("code/__defines/verdigris/_bindings.dm")
            && native.get().parameters.len() == arity).then_some(kind)
    }
    /// The entry engine registry links each constant kind to one concrete
    /// type for both its shared and default instances. Dynamic or ambiguous
    /// registry keys must retain the common /datum/type_trait result.
    pub(super) fn trait_result(&self, args: &[super::Expression]) -> Option<Vec<St>> {
        use super::Term;
        let [_, kind] = args else { return None };
        let Term::String(key) = kind.as_term()? else { return None };
        let root = self.c.sem.objtree.find("/datum/entry_engine/type_trait")?;
        let mut found = None;
        for engine in root.children() {
            let vars = &engine.get().vars;
            let Some(Term::String(k)) = vars.get("kind").and_then(|v| v.value.expression.as_ref()).and_then(|e| e.as_term()) else { continue };
            if k != key { continue; }
            let Term::Prefab(p) = vars.get("trait_type")?.value.expression.as_ref()?.as_term()? else { return None };
            if found.is_some() { return None; }
            found = Some(St::Obj(super::prefab_abs(p)?));
        }
        Some(vec![found?, St::Null])
    }

    /// DECLARE_SHARED_CACHE wires both the hit store and the miss handler to
    /// one global builder. Caller-managed stores have no builder and therefore
    /// yield no evidence here. Never infer through a locally shadowed name.
    pub(super) fn cache_builder(&self, term: &super::Term, step: &super::Follow) -> Option<&dreammaker::objtree::ProcDeclaration> {
        use super::{Follow, Term};
        let Term::Ident(var) = term else { return None };
        let id = match step {
            Follow::Call(_, name, _) if matches!(name.as_str(), "miss" | "miss_int" | "guarded" | "guarded_int") => var.strip_prefix("_sc_")?,
            Follow::Index(..) => var.strip_prefix("_scs_")?,
            _ => return None,
        };
        if self.locals.contains_key(var.as_str()) || self.c.strict.is_some() { return None; }
        let root = self.c.sem.objtree.root();
        let key = format!("_sc_{id}");
        let init = root.get().vars.get(&key)?.value.expression.as_ref()?;
        let Term::NewPrefab { prefab, args: Some(args) } = init.as_term()? else { return None };
        if super::prefab_abs(prefab).as_deref() != Some("/datum/shared_cache") { return None; }
        let Term::String(actual) = args.first()?.as_term()? else { return None };
        if actual != id { return None; }
        let Term::Prefab(path) = super::super::ast::strip_parens(args.get(1)?).as_term()? else { return None };
        let [(_, kind), (_, name)] = &path.path[..] else { return None };
        if kind != "proc" { return None; }
        root.get_proc_declaration(name)
    }

    pub(super) fn cached_result(&self, term: &super::Term, step: &super::Follow) -> Option<Vec<St>> {
        let decl = self.cache_builder(term, step)?;
        let base = self.c.return_contract(decl)?;
        if self.c.result_params.contains_key(&decl.location) {
            let values = match step {
                super::Follow::Call(_, _, args) => if args.len() > 1 { &args[1..] } else { &args[..] },
                super::Follow::Index(_, e) => std::slice::from_ref(&**e),
                _ => return None,
            };
            return Some(self.at_call(decl, &base, values));
        }
        Some(super::result_values(&base))
    }

    // An immutable shared cache delegates both hit and miss to a single
    // constructor. Preserve the instance projection only if BOTH alternatives
    // use the same type argument and the registered builder is also dependent.
    fn cached_instance(&self, name: &str, expr: &super::Expression) -> bool {
        use super::{BinaryOp, Expression, Follow};
        use super::super::ast::{as_ident, strip_parens};
        match strip_parens(expr) {
            Expression::BinaryOp { op: BinaryOp::Or, lhs, rhs } => self.cached_instance(name,lhs) && self.cached_instance(name,rhs),
            Expression::Base {term,follow} if follow.len() == 1 => {
                let Some(builder) = self.cache_builder(&term.elem, &follow[0].elem) else { return false };
                if self.c.result_params.get(&builder.location) != Some(&Projection::Instance(0)) {return false;}
                match &follow[0].elem {
                    Follow::Call(_,_,args) => matches!(&args[..], [e] if as_ident(e) == Some(name)),
                    Follow::Index(_,e) => as_ident(e) == Some(name),
                    _ => false,
                }
            }
            _ => false,
        }
    }

    /// The preference cache stores validated values. Resolve a literal key
    /// through that preference's concrete validation signature. A custom
    /// read adapter may transform it, so keep the union unless the adapter
    /// is the inherited identity or a scalar palette resolution.
    pub(super) fn preference_value(&self, name: &str, args: &[super::Expression]) -> Option<Vec<St>> {
        use super::{Decl, Term};
        let [key] = args else { return None };
        let Term::Prefab(p) = super::super::ast::strip_parens(key).as_term()? else {return None};
        let path = super::prefab_abs(p)?;
        if !self.c.sem.is_subtype(&path, "/datum/preference") {return None;}
        let t = self.c.sem.ty(&path)?;
        let validator = t.get_proc("is_valid")?;
        let ty = self.c.parameter_annotations.get(validator.get().parameters.first()?);
        if matches!(ty, Decl::Untyped(None)) {return None;}
        if name != "read_preference_raw" {
            let resolve = t.get_proc("resolve_read")?.get().location;
            if self.c.sem.ty("/datum/preference")?.get_proc("resolve_read")?.get().location != resolve
                && !(matches!(ty, Decl::Text) && self.c.sem.ty("/datum/preference/color")?.get_proc("resolve_read")?.get().location == resolve) {
                return None;
            }
        }
        if super::local_types::validated_path_list(validator).is_some() {
            return Some(vec![St::List(None), St::Null]);
        }
        // A validator can accept arbitrary JSON as input but only admit
        // lists to the cache. Require its whole body to be the predicate
        // on the validated formal. Custom read adapters were excluded above.
        if let Some([statement]) = validator.get().code.as_deref() {
            if let super::Statement::Return(Some(expr)) = &statement.elem {
                if let Some(Term::Call(test, values)) = super::super::ast::strip_parens(expr).as_term() {
                    // _lists.dm expands islist(value) to istype(value, /list).
                    let subject = match (test.as_str(), &values[..]) {
                        ("islist", [arg]) => Some(arg),
                        ("istype", [arg, ty]) if matches!(ty.as_term(), Some(Term::Prefab(p))
                            if super::prefab_abs(p).as_deref() == Some("/list")) => Some(arg),
                        _ => None,
                    };
                    if subject.and_then(super::super::ast::as_ident) == Some(validator.get().parameters[0].name.as_str()) {
                        return Some(vec![St::List(None), St::Null]);
                    }
                }
            }
        }
        // A literal pref_choices table supersedes init_possible_values()
        // for this preference. Only narrow when the inherited validator
        // still checks membership and every entry is a literal text key.
        if self.c.sem.ty("/datum/preference/choiced").and_then(|base|base.get_proc("is_valid"))
            .is_some_and(|inherited| inherited.get().location == validator.get().location) {
            if let Some(values) = t.get_proc("_tt_pref_choices").and_then(|p| p.get().code.as_ref()) {
                if let [s] = &values[..] {
                    if let super::Statement::Return(Some(e)) = &s.elem {
                        if let Some(Term::List(entries)) = e.as_term() {
                            if !entries.is_empty() && entries.iter().all(|e| matches!(e.as_term(), Some(Term::String(_)))) {
                                return Some(vec![St::Text,St::Null]);
                            }
                        }
                    }
                }
            }
        }
        Some(super::result_values(&ty))
    }

    /// A loaded service handle is usable only if the single definition
    /// names the native service explicitly. Unrecognized imports stay unknown.
    pub(super) fn external_result(&self, function: &super::Expression, args: &[super::Expression]) -> Option<Vec<St>> {
        use super::{Expression, Term};
        let local = self.locals.get(super::super::ast::as_ident(function)?)?;
        if local.param || local.redeclared || local.loop_elem.is_some() { return None; }
        let [load] = &local.assigns[..] else { return None };
        let Term::Call(f, path) = load.as_term()? else { return None };
        if f != "load_ext" || path.len() != 2 { return None; }
        let Term::String(service) = path[1].as_term()? else { return None };
        if let Some(symbol) = service.strip_prefix("byond:").and_then(|s| s.strip_suffix("_ffi")) {
            // Generated from the Rust bind signatures by gen_verdigris_bindings.sh.
            // Only the exact generated adapter forwarding the correct symbol and
            // number of arguments can use that native ABI as the source of truth.
            let declaration = self.owner.get_proc_declaration(&self.proc_name)?;
            if !self.owner.is_root() || self.proc_name.strip_prefix("vg_") != Some(symbol)
                || self.c.sem.file_of(declaration.location)? != "code/__defines/verdigris/_bindings.dm" {
                return None;
            }
            let def = self.owner.get_proc(&self.proc_name)?;
            if args.len() != def.get().parameters.len() {
                return None;
            }
            return Some(super::result_values(&self.c.return_contract(declaration)?));
        }
        let Term::String(library) = path[0].as_term()? else { return None };
        if library != "rustydream" || service != "flight" { return None; }
        let (selector, values) = args.split_first()?;
        let result = |e: &Expression| match e.as_term()? {
            Term::String(cmd) => flight_result(cmd, values.len()),
            _ => None,
        };
        let mut out = vec![St::Null];
        if let Expression::TernaryOp { if_, else_, .. } = selector {
            out.push(result(if_)?);
            out.push(result(else_)?);
        } else {
            out.push(result(selector)?);
        }
        out.dedup();
        Some(out)
    }

    /// Resolve the bound parameter only for the argument position it names.
    /// A computed argument list or ambiguous binding gives no evidence.
    pub(super) fn at_call(&self, d: &dreammaker::objtree::ProcDeclaration, fixed: &super::Decl, args: &[super::Expression]) -> Vec<St> {
        self.at_method(self.owner, d, fixed, args)
    }

    pub(super) fn at_method(&self, receiver: TypeRef<'s>, d: &dreammaker::objtree::ProcDeclaration, fixed: &super::Decl, args: &[super::Expression]) -> Vec<St> {
        use super::{Expression, Term};
        let mut out = super::result_values(fixed);
        if let Some(&binding) = self.c.result_params.get(&d.location) {
            if args.iter().any(|e| matches!(e, Expression::AssignOp { .. }) || matches!(e.as_term(), Some(Term::Call(n, _)) if n == "arglist")) {
                out.push(St::Unk(super::Reason::UntypedParam));
            } else if let Some(actual) = binding.bind(|i| args.get(i)) {
                match actual {
                    Projection::Instance(e) => {
                        // The native declaration is the upper bound when the
                        // supplied path is dynamic. Never narrow a computed tag.
                        let path = match super::super::ast::strip_parens(e).as_term() {
                            Some(Term::Prefab(p)) => super::prefab_abs(p),
                            Some(t @ Term::Ident(n)) => super::instance_flow::checked_path(self, t, n)
                                .or_else(||self.locals.get(n.as_str()).and_then(|l| l.path_scope.clone())),
                            _ => None,
                        };
                        if let Some(p) = path.filter(|p| self.c.judge(fixed, &[St::Obj(p.clone())]) == super::Verdict::Proven) {
                            return vec![St::Obj(p), St::Null];
                        }
                    }
                    Projection::Param(e) => out.extend(self.eval(e)),
                    Projection::Element(e) => out.extend(self.picked_values(e)),
                    Projection::PathDefault(source, cache, fallback) => {
                        use super::super::field_annotation::Alt;
                        out.extend(self.eval(fallback));
                        for map in [source, cache] {
                            let values = super::local_types::collection_schema(self, map).and_then(|ty| {
                                match ty.non_null().as_slice() {
                                    [Alt::List(Some(k), Some(v))] if matches!(k.non_null().as_slice(), [Alt::Path(_)]) => Self::schema_values(v),
                                    _ => None,
                                }
                            });
                            out.extend(values.unwrap_or_else(|| vec![St::Unk(super::Reason::ListElement)]));
                        }
                    }
                    Projection::Field(target, key) => match key.as_term() {
                        Some(Term::String(k)) => out.extend(self.field_read(&self.eval(target), k)),
                        _ => out.push(St::Unk(super::Reason::UntypedFieldRead)),
                    },
                    // A planned dispatch chooses the global form for a proc
                    // path, otherwise the receiver's named implementation.
                    Projection::Dispatch(_, key) if matches!(super::super::ast::strip_parens(key).as_term(), Some(Term::Prefab(_))) =>
                        out.extend(self.projected_global(key)),
                    Projection::Call(target, key) | Projection::Dispatch(target,key) => match crate::sem::cap_callbacks::proc_ref_name(key).or_else(|| {
                        match super::super::ast::strip_parens(key).as_term()? {
                            Term::String(k) => Some(k.to_string()),
                            _ => None,
                        }
                    }) {
                        Some(k) => {
                            for recv in self.eval(target) {
                                if matches!(recv, St::Null) { continue; }
                                let result = match recv {
                                    St::Obj(t) | St::New(t) => self.c.sem.ty(&t).and_then(|t| self.projected_call(t, &k)),
                                    _ => None,
                                };
                                out.extend(result.unwrap_or_else(|| vec![St::Unk(super::Reason::DynamicCall)]));
                            }
                        }
                        _ => out.push(St::Unk(super::Reason::DynamicCall)),
                    },
                    Projection::Method(key) => {
                        let result = crate::sem::cap_callbacks::proc_ref_name(key)
                            .and_then(|k| self.projected_call(receiver, &k));
                        out.extend(result.unwrap_or_else(|| vec![St::Unk(super::Reason::DynamicCall)]));
                    }
                    Projection::OpArg(key) => {
                        out.extend(self.c.op_inputs.get(&self.proc_name, key).unwrap_or_else(|| vec![St::Unk(super::Reason::ListElement)]));
                    }
                    Projection::Global(e) => out.extend(self.projected_global(e)),
                }
            } else if !matches!(binding, Projection::Param(_) | Projection::Element(_)) {
                out.push(St::Unk(super::Reason::UntypedParam));
            }
        }
        self.strict_list(out)
    }

    pub(super) fn record_getter(&self, t: TypeRef<'s>, name: &str, key: i32) -> Option<Vec<St>> {
        use super::super::field_annotation::Alt;
        use super::{Expression, Follow, Statement, Term};
        let p = t.get_proc(name)?;
        let [param] = &p.get().parameters[..] else { return None };
        let [statement] = &p.get().code.as_ref()?[..] else { return None };
        let Statement::Return(Some(Expression::Base { term, follow })) = &statement.elem else { return None };
        let (Term::Ident(field), [access]) = (&term.elem, &follow[..]) else { return None };
        if field == &param.name { return None; }
        let Follow::Index(_, index) = &access.elem else { return None };
        let Term::InterpString(prefix, parts) = index.as_term()? else { return None };
        let [(Some(arg), suffix)] = &parts[..] else { return None };
        if !prefix.is_empty() || !suffix.is_empty() || super::super::ast::as_ident(arg) != Some(param.name.as_str()) { return None; }
        let f = &self.c.fields[self.field_index(&type_path(t), field)?];
        let ty = self.c.list_schemas.get(&(f.owner.clone(), f.name.clone()))?;
        let [Alt::Record(fields)] = ty.non_null()[..] else { return None };
        let key = key.to_string();
        let (_, value) = fields.iter().find(|(k, _)| *k == key)?;
        Self::schema_values(value)
    }

    /// Only a direct, global name-to-proc adapter can forward a global
    /// result projection through a computed path. Prefixes, suffixes and
    /// transformations other than the exact proc path are not identities.
    fn global_name_path(&self, e: &super::Expression, key: &str) -> bool {
        use super::super::ast::{as_ident, strip_parens};
        use super::{Statement, Term};
        let Some((t, adapter, args)) = self.call_target(e) else { return false };
        if !t.is_root() || !matches!(args, [arg] if as_ident(arg) == Some(key)) { return false; }
        let Some(p) = t.get_proc(&adapter) else { return false };
        let [param] = &p.get().parameters[..] else { return false };
        let Some([stmt]) = p.get().code.as_deref() else { return false };
        let Statement::Return(Some(result)) = &stmt.elem else { return false };
        let Some(Term::Call(converter, values)) = strip_parens(result).as_term() else { return false };
        let [value] = &values[..] else { return false };
        let Some(Term::InterpString(prefix, parts)) = value.as_term() else { return false };
        converter == "text2path" && t.get_proc(converter).is_none_or(|p| p.is_builtin())
            && prefix.as_str() == "/proc/"
            && matches!(&parts[..], [(Some(arg), suffix)] if suffix.is_empty() && as_ident(arg) == Some(param.name.as_str()))
    }

    /// Follow an actor-context wrapper only when the global arm is selected
    /// by its actual sentinel, forwards the original argument list unchanged,
    /// and the selected global has the same dependent receiver and name.
    fn forwarded_dispatch(
        &self, wrapper: dreammaker::objtree::ProcRef<'s>, target: usize, key: usize,
        args: &[super::Expression], outer: Projection<&str>,
    ) -> Option<Vec<St>> {
        use super::super::ast::{as_ident, strip_parens};
        use super::{AssignOp, BinaryOp, Expression, Statement, Term};
        if !wrapper.ty().is_root() { return None; }
        let Projection::Dispatch(..) = outer else { return None };
        let Term::String(sentinel) = strip_parens(args.get(target)?).as_term()? else { return None };
        let Term::Prefab(path) = strip_parens(args.get(key)?).as_term()? else { return None };
        let global = super::prefab_abs(path)?;
        let name = global.strip_prefix("/proc/")?;
        let decl = wrapper.ty().get_proc_declaration(name)?;
        let nested = self.c.result_params.get(&decl.location)?;
        let params = &wrapper.get().parameters;
        let code = wrapper.get().code.as_deref()?;
        // The optional context save/restore may write only usr. In
        // particular no intervening code can change the list or proc.
        fn usr_write(st: &Statement) -> Option<&str> { match st {
            Statement::Expr(Expression::AssignOp { op: AssignOp::Assign, lhs, rhs })
                if as_ident(lhs) == Some("usr") => as_ident(rhs),
            _ => None,
        }}
        let dispatch = match code {
            [single] => &single.elem,
            [save, set, guarded, restore] => {
                let Statement::Var(v) = &save.elem else { return None };
                if v.value.as_ref().and_then(as_ident) != Some("usr")
                    || params.iter().any(|p| p.name == v.name)
                    || usr_write(&set.elem).is_none()
                    || usr_write(&restore.elem) != Some(v.name.as_str()) { return None; }
                let Statement::TryCatch { try_block, catch_block, .. } = &guarded.elem else { return None };
                let [single] = &try_block[..] else { return None };
                let [reset, thrown] = &catch_block[..] else { return None };
                if usr_write(&reset.elem) != Some(v.name.as_str()) || !matches!(thrown.elem, Statement::Throw(_)) { return None; }
                &single.elem
            }
            _ => return None,
        };
        let Statement::If { arms, .. } = dispatch else { return None };
        let [(cond, branch)] = &arms[..] else { return None };
        let Expression::BinaryOp { op: BinaryOp::Eq, lhs, rhs } = &cond.elem else { return None };
        if as_ident(lhs) != Some(params.get(target)?.name.as_str())
            || !matches!(rhs.as_term(), Some(Term::String(s)) if s == sentinel) { return None; }
        let [only] = &branch[..] else { return None };
        let call = match &only.elem {
            Statement::Expr(Expression::AssignOp { op: AssignOp::Assign, lhs, rhs }) if as_ident(lhs) == Some(".") => &**rhs,
            Statement::Return(Some(e)) => e,
            _ => return None,
        };
        let Term::DynamicCall(targets, supplied) = call.as_term()? else { return None };
        let [handler] = &targets[..] else { return None };
        if as_ident(handler) != Some(params.get(key)?.name.as_str()) { return None; }
        let [arglist] = &supplied[..] else { return None };
        let Term::Call(unpack, actual) = arglist.as_term()? else { return None };
        let [list] = &actual[..] else { return None };
        if unpack != "arglist" { return None; }
        let payload = as_ident(list)?;
        let slot = params.iter().position(|p| p.name == payload)?;
        let Term::List(values) = strip_parens(args.get(slot)?).as_term()? else { return None };
        if values.iter().any(|e| matches!(e, Expression::AssignOp { .. }))
            || nested.bind(|i| values.get(i).and_then(as_ident)) != Some(outer) {
            return None;
        }
        self.c.return_contract(decl).map(|d| super::result_values(&d))
    }

    fn projected_global(&self, e: &super::Expression) -> Vec<St> {
        let result = match super::super::ast::strip_parens(e).as_term() {
            Some(super::Term::Prefab(p)) => super::prefab_abs(p).and_then(|s| {
                self.projected_call(self.c.sem.objtree.root(), s.strip_prefix("/proc/")?)
            }),
            _ => None,
        };
        result.unwrap_or_else(|| vec![St::Unk(super::Reason::DynamicCall)])
    }

    // Dynamic dispatch does not give us the argument list. It is unsound
    // to erase a second projection, or to assume a distrusted result.
    fn projected_call(&self, t: TypeRef<'s>, name: &str) -> Option<Vec<St>> {
        let decl = t.get_proc_declaration(name)?;
        if self.c.result_params.contains_key(&decl.location)
            || self.c.strict.as_ref().is_some_and(|st| st.return_distrusted(self.c, t, name)) {
            return None;
        }
        Some(super::result_values(&self.c.return_contract(decl)?))
    }

    /// Prove that the implementation returns exactly the declared projection
    /// of the caller's inputs or one of its fixed alternatives.
    // A selected key can survive a loop and one or more locals (e.g.
    // weighted pick's last-key fallback). Require every assignment and
    // every iteration of that local to come from this same list.
    fn key_of(&self, name: &str, e: &super::Expression, seen: &mut Vec<String>) -> bool {
        use super::super::ast::{as_ident, strip_parens, stmt_blocks};
        use super::{Expression, Follow, Statement, Term};
        let e = strip_parens(e);
        if let Some(Term::Pick(args)) = e.as_term() {
            return matches!(&args[..], [(None, source)] if as_ident(source) == Some(name));
        }
        if let Expression::Base { term, follow } = e {
            if matches!(&term.elem, Term::Ident(n) if n == name) && follow.len() == 1 {
                if let Follow::Index(_, ix) = &follow[0].elem {
                    let kinds = self.eval(ix);
                    return kinds.contains(&St::Num) && kinds.iter().all(|k| matches!(k, St::Num | St::Null));
                }
            }
        }
        let Some(id) = as_ident(e) else { return false };
        let Some(l) = self.locals.get(id) else { return false };
        if l.param || l.declared.is_some() || seen.iter().any(|s| s == id) { return false; }
        if l.loop_elem.is_some() {
            let mut count = 0;
            let mut pending = vec![];
            let Some(code) = self.owner.get().procs[&self.proc_name].value[self.ordinal].code.as_ref() else { return false };
            pending.push(code);
            while let Some(b) = pending.pop() {
                for s in b.iter() {
                    match &s.elem {
                        Statement::ForList(fl) if fl.name.as_str() == id => {
                            if fl.in_list.as_ref().and_then(as_ident) != Some(name) {return false;}
                            count += 1;
                        }
                        Statement::ForRange(fr) if fr.name.as_str() == id => return false,
                        Statement::ForKeyValue(fk) if fk.key.as_str() == id || fk.value.as_str() == id => return false,
                        _ => {}
                    }
                    pending.extend(stmt_blocks(&s.elem));
                }
            }
            if count == 0 { return false; }
        } else if l.assigns.is_empty() { return false; }
        seen.push(id.into());
        let ok = l.assigns.iter().all(|v| matches!(v.as_term(), Some(Term::Null)) || self.key_of(name, v, seen));
        seen.pop();
        ok
    }

    pub(super) fn result_expr(&self, expr: &super::Expression, binding: Option<Projection<&str>>) -> Vec<St> {
        use super::super::ast::as_ident;
        use super::{Expression, Follow, Term};
        let Some(projection) = binding else { return self.eval(expr) };
        let same = |expr: &Expression, name: &str| as_ident(expr) == Some(name);
        // CACHED_KEY invokes a registered builder with the arguments AFTER
        // the cache key. A release hit must read that same cache and key.
        if let Projection::PathDefault(source, cache, fallback) = projection {
            // A numeric index would select a key, not an associated value.
            if same(expr, fallback) { return vec![]; }
            if let Expression::Base { term, follow } = expr {
                if let (Term::Ident(map), [access]) = (&term.elem, &follow[..]) {
                    if map == source || map == cache {
                        if let Follow::Index(_, key) = &access.elem {
                            let key = self.eval(key);
                            if key.contains(&St::Path) && key.iter().all(|s| matches!(s, St::Path | St::Null)) {
                                return vec![];
                            }
                        }
                    }
                }
            }
        }
        if let Projection::Method(name) = projection {
            let (hit, miss) = match super::super::ast::strip_parens(expr) {
                Expression::BinaryOp { op: super::BinaryOp::Or, lhs, rhs } => (Some(lhs), &**rhs),
                other => (None, other),
            };
            if let Expression::Base { term, follow } = miss {
                if let [call] = &follow[..] {
                    if let Follow::Call(_, method, args) = &call.elem {
                        if let Some(builder) = self.cache_builder(&term.elem, &call.elem) {
                            let matches_hit = match hit {
                                None => method == "guarded",
                                Some(lhs) => matches!(&**lhs, Expression::Base { term, follow }
                                    if follow.len() == 1 && self.cache_builder(&term.elem, &follow[0].elem)
                                        .is_some_and(|d| d.location == builder.location)
                                    && matches!(&follow[0].elem, Follow::Index(_, k)
                                        if as_ident(k).is_some() && as_ident(k) == args.first().and_then(as_ident))),
                            };
                            if matches_hit && args.len() >= 3 && same(&args[1], "src") && same(&args[2], name)
                                && self.c.result_params.get(&builder.location) == Some(&Projection::Call(0, 1)) {
                                if let Some(base) = self.c.return_contract(builder) {
                                    return super::result_values(&base);
                                }
                            }
                        }
                    }
                }
            }
        }
        // A forwarding helper may use the guarded dispatch wrapper. Its
        // dependent components must match by parameter position; retain
        // every fixed alternative (e.g. a failure code) for the outer check.
        if let Some((t, name, args)) = self.call_target(expr) {
            if !args.iter().any(|arg| matches!(arg, Expression::AssignOp { .. })) {
                if let Some(d) = t.get_proc_declaration(&name) {
                    if let Some(inner) = self.c.result_params.get(&d.location) {
                        let forwarded = inner.bind(|i|args.get(i).and_then(as_ident));
                        if let Projection::Dispatch(target, key) = *inner {
                            if let Some(mut nested) = t.get_proc(&name).and_then(|p| self.forwarded_dispatch(p, target, key, args, projection)) {
                                if let Some(fixed) = self.c.return_contract(d) {
                                    nested.extend(super::result_values(&fixed));
                                    return nested;
                                }
                            }
                        }
                        let named_global = matches!((projection, *inner),
                            (Projection::Global(key), Projection::Global(i))
                                if args.get(i).is_some_and(|arg| self.global_name_path(arg, key)));
                        if forwarded == binding || named_global
                            || matches!((projection,forwarded),
                                (Projection::Dispatch(t,k), Some(Projection::Call(u,n))) if t == u && k == n)
                            || matches!((projection,forwarded),
                                (Projection::Dispatch(_,k), Some(Projection::Global(n))) if k == n) {
                            if let Some(fixed) = self.c.return_contract(d) {
                                return super::result_values(&fixed);
                            }
                        }
                    }
                }
            }
        }
        if let Projection::Instance(name) = projection {
            // An instance projection only narrows a literal type argument.
            // A branch exclusively for numeric handles or ref strings cannot
            // run with a type argument. Its result must still fit the base.
            fn handle_guard(cond: &Expression, name: &str) -> bool {
                match super::super::ast::strip_parens(cond) {
                    Expression::BinaryOp { op: super::BinaryOp::Or, lhs, rhs } =>
                        handle_guard(lhs, name) && handle_guard(rhs, name),
                    e => matches!(e.as_term(), Some(Term::Call(n, args))
                        if matches!(n.as_str(), "istext" | "isnum")
                        && matches!(&args[..], [key] if as_ident(key) == Some(name))),
                }
            }
            if let Some(body) = self.owner.get().procs[&self.proc_name].value[self.ordinal].code.as_ref() {
                for stmt in body.iter() {
                    if let super::Statement::If { arms, .. } = &stmt.elem {
                        for (guard, arm) in arms {
                            if handle_guard(&guard.elem, name) && arm.iter().any(|s|
                                matches!(&s.elem, super::Statement::Return(Some(e)) if std::ptr::eq(e, expr))) {
                                return self.eval(expr);
                            }
                        }
                    }
                }
            }
            let is_guarded = |id: &str| {
                // An adjacent return in an istype branch has the exact
                // refinement, with no intervening writes to either value.
                let Some(block) = self.owner.get().procs[&self.proc_name].value[self.ordinal].code.as_ref() else { return false };
                let mut todo = vec![block];
                while let Some(block) = todo.pop() {
                    for s in block.iter() {
                        if let super::Statement::If { arms, .. } = &s.elem {
                            for (guard, body) in arms {
                                if let Some(Term::Call(n, args)) = guard.elem.as_term() {
                                    if n == "istype" && matches!(&args[..], [o, p] if same(o, id) && same(p, name))
                                        && matches!(body.first().map(|s|&s.elem), Some(super::Statement::Return(Some(v))) if std::ptr::eq(expr, v)) {
                                        return true;
                                    }
                                }
                            }
                        }
                        todo.extend(super::super::ast::stmt_blocks(&s.elem));
                    }
                }
                false
            };
            if self.cached_instance(name,expr)
                || super::instance_flow::forwarded(self,name,expr)
            {
                return self.eval(expr);
            }
            match expr.as_term() {
                Some(Term::Locate { args, in_list: Some(_) }) if matches!(&args[..], [p] if same(p, name)) => return vec![],
                Some(Term::NewMiniExpr { expr: target, .. }) if target.ident.as_str() == name && target.fields.is_empty() => return self.eval(expr),
                Some(Term::Ident(id)) if is_guarded(id) => return self.eval(expr),
                Some(Term::Null) => return vec![St::Null],
                _ => return vec![St::Unk(super::Reason::NewComputed)],
            }
        }
        if let Projection::OpArg(key) = projection {
            let e = super::super::ast::strip_parens(expr);
            if let Expression::Base { term, follow } = e {
                // LAZYACCESS(src.args, name) has null guards around two
                // equivalent (src.args)[name] branches.
                if let Term::Expr(map) = &term.elem {
                    if let Expression::Base { term: base, follow: field } = super::super::ast::strip_parens(map) {
                        if matches!(&base.elem, Term::Ident(id) if id == "src")
                            && field.len() == 1 && matches!(&field[0].elem, Follow::Field(_, f) if f == "args")
                            && follow.len() == 1 && matches!(&follow[0].elem, Follow::Index(_, ix) if same(super::super::ast::strip_parens(ix), key)) {
                            return vec![];
                        }
                    }
                }
            }
            if let Expression::TernaryOp { if_, else_, .. } = e {
                let mut out = self.result_expr(if_, binding);
                out.extend(self.result_expr(else_, binding));
                return out;
            }
        }
        if let Projection::Field(target, key) = projection {
            if let Expression::Base { term, follow } = expr {
                if matches!(&term.elem, Term::Ident(n) if n == target) && follow.len() == 1 {
                    if let Follow::Call(_, f, args) = &follow[0].elem {
                        if f == "get_var_by_name" && matches!(&args[..], [k] if same(k, key)) {
                            return vec![];
                        }
                    }
                }
            }
        }
        if let Some(Term::DynamicCall(targets, _)) = expr.as_term() {
            match (projection, &targets[..]) {
                (Projection::Call(target, key) | Projection::Dispatch(target,key), [t, k]) if same(t, target) && same(k, key) => return vec![],
                (Projection::Global(name) | Projection::Dispatch(_,name), [e]) if same(e, name) => return vec![],
                _ => {}
            }
        }
        if let Projection::Element(name) = projection {
            if self.key_of(name, expr, &mut vec![]) {
                return vec![];
            }
        } else if matches!(projection, Projection::Param(name) if same(expr, name)) {
            return vec![];
        }
        if let super::Expression::TernaryOp { if_, else_, .. } = expr {
            let mut out = self.result_expr(if_, binding);
            out.extend(self.result_expr(else_, binding));
            return out;
        }
        if matches!(expr.as_term(), Some(super::Term::ParentCall(args)) if args.is_empty()) {
            // With no explicit args the parent receives this same parameter.
            return vec![];
        }
        self.eval(expr)
    }
}

/// A globally unique method name has no override on any receiver.
pub(super) fn fixed_dispatch(c: &Census<'_>, p: dreammaker::objtree::ProcRef<'_>) -> bool {
    p.ty().is_root() || c.unique_methods.get_or_init(|| {
        let mut unique = std::collections::HashSet::new();
        let mut seen = std::collections::HashSet::new();
        for t in c.sem.objtree.iter_types() {
            for (name, tp) in &t.get().procs {
                if seen.insert(name.clone()) && tp.value.len() == 1 {
                    unique.insert(name.clone());
                } else {
                    unique.remove(name);
                }
            }
        }
        unique
    }).contains(p.name())
}

/// Prove the common result-builder chain: a root returns a fresh list,
/// overrides initialize the implicit result from the parent then append.
/// A nullable return, aliasing write, or unrecognized replacement anywhere
/// in the family stops the proof at that level.
pub(super) fn always_list<'s>(c: &Census<'s>, proc: dreammaker::objtree::ProcRef<'s>, calls_left: u8) -> bool {
    use super::{BinaryOp, Expression, Follow, Statement, Term, UnaryOp};
    let Some(code) = proc.get().code.as_ref() else { return false };
    fn made_list(e: &Expression, parent_ok: bool, builder: &dyn Fn(&Expression) -> bool) -> bool {
        let e = super::super::ast::strip_parens(e);
        matches!(e.as_term(), Some(Term::List(_)))
            || (parent_ok && matches!(e.as_term(), Some(Term::ParentCall(_))))
            || matches!(e, Expression::TernaryOp { if_, else_, .. } if made_list(if_, parent_ok, builder) && made_list(else_, parent_ok, builder))
            || matches!(e, Expression::BinaryOp { op: BinaryOp::Add | BinaryOp::Sub | BinaryOp::BitOr | BinaryOp::BitAnd | BinaryOp::BitXor, lhs, .. } if made_list(lhs, parent_ok, builder))
            || builder(e)
    }
    fn exits(block: &[dreammaker::ast::Spanned<Statement>], name: &str, parent_ok: bool, initialized: bool, builder: &dyn Fn(&Expression) -> bool) -> bool {
        let is_list = |e: &Expression| {
            made_list(e, parent_ok, builder)
                || (initialized && super::super::ast::as_ident(e) == Some(name))
        };
        for stmt in block.iter() {
            match &stmt.elem {
                Statement::Return(Some(e)) if !is_list(e) => return false,
                Statement::Return(None) if name != "." || !initialized => return false,
                Statement::Goto(_) => return false,
                Statement::Var(v) if v.name.as_str() == name => return false,
                Statement::Vars(vs) if vs.iter().any(|v| v.name.as_str() == name) => return false,
                Statement::ForList(fl) if fl.name.as_str() == name => return false,
                Statement::ForRange(fr) if fr.name.as_str() == name => return false,
                Statement::ForKeyValue(fk) if fk.key.as_str() == name || fk.value.as_str() == name => return false,
                _ => {}
            }
            for top in super::stmt_all_exprs(&stmt.elem) {
                let mut safe = true;
                super::walk_stores(top, &mut |e| match e {
                    Expression::AssignOp { op, lhs, .. } if super::super::ast::as_ident(lhs) == Some(name) => {
                        safe &= super::is_list_op(*op);
                    }
                    Expression::Base { term, follow } if matches!(&term.elem, Term::Ident(n) if n.as_str() == name) => {
                        safe &= !follow.iter().any(|f| matches!(f.elem, Follow::Unary(UnaryOp::Reference | UnaryOp::PreIncr | UnaryOp::PostIncr | UnaryOp::PreDecr | UnaryOp::PostDecr)));
                    }
                    Expression::BinaryOp { op: BinaryOp::RShift, rhs, .. } if super::super::ast::as_ident(rhs) == Some(name) => safe = false,
                    _ => {}
                });
                if !safe { return false; }
            }
            if super::super::ast::stmt_blocks(&stmt.elem).into_iter().any(|child| !exits(child, name, parent_ok, initialized, builder)) {
                return false;
            }
        }
        true
    }
    let parent_ok = proc.parent_proc().is_some_and(|p| always_list(c, p, calls_left));
    // Analyze a Copy receiver in its own scope. A safe navigation may
    // return null. Limit call expansion independently of finite parent chains.
    let scope = std::cell::OnceCell::new();
    let builder = |e: &Expression| {
        let Expression::Base { term, follow } = e else { return false };
        if let Some(Term::Call(name, _)) = e.as_term() {
            if super::LIST_BUILTINS.contains(&name.as_str()) && proc.ty().get_proc(name).is_none_or(|p| p.is_builtin())
                && c.sem.objtree.root().get_proc(name).is_some_and(|p| p.is_builtin()) {
                return true;
            }
        }
        let copy = matches!(follow.last().map(|f| &f.elem), Some(Follow::Call(super::PropertyAccessKind::Dot, method, _)) if method == "Copy")
            && matches!(&term.elem, Term::Ident(_) | Term::GlobalIdent(_))
            && follow[..follow.len()-1].iter().all(|f| matches!(f.elem, Follow::Field(super::PropertyAccessKind::Dot, _)));
        let call = calls_left > 0 && follow.is_empty() && matches!(&term.elem, Term::Call(..));
        if !copy && !call { return false; }
        let cx = scope.get_or_init(|| {
            let mut locals = std::collections::HashMap::new();
            for p in &proc.get().parameters {
                locals.insert(p.name.clone(), super::Local {
                    written: false, tested_slots: None, collection_scopes: None, scope_annotations: None, schema: None, path_scope: None,
                    declared: Some(c.parameter_annotations.get(p)), param: true, assigns: Vec::new(),
                    loop_elem: None, loop_scopes: None, redeclared: false,
                });
            }
            super::collect_locals(code, &mut locals);
            super::ProcCx {
                c, owner: proc.ty(), proc_name: proc.name().to_string(), ordinal: proc.index(), locals,
                memo: Default::default(), busy: Default::default(), narrow: Default::default(),
                excluded: Default::default(), scopes: Default::default(),
            }
        });
        if copy { return cx.fresh_list(e); }
        cx.call_target(e).and_then(|(target, name, _)| target.get_proc(&name))
            .is_some_and(|p| fixed_dispatch(c, p) && always_list(c, p, calls_left - 1))
    };
    if let Some(at) = result_init(code, |rhs| made_list(rhs, parent_ok, &builder)) {
        return exits(&code[..at], ".", parent_ok, false, &builder) && exits(&code[at+1..], ".", parent_ok, true, &builder);
    }
    let Some(Statement::Return(Some(e))) = code.last().map(|s| &s.elem) else { return false };
    if made_list(e, parent_ok, &builder) {
        return exits(code, ".", parent_ok, false, &builder);
    }
    let Some(name) = super::super::ast::as_ident(e) else { return false };
    let Some(at) = code.iter().position(|s| matches!(&s.elem, Statement::Var(v) if v.name.as_str() == name && matches!(v.value.as_ref().and_then(|x| x.as_term()), Some(Term::List(_))))) else { return false };
    exits(&code[..at], name, parent_ok, false, &builder) && exits(&code[at+1..], name, parent_ok, true, &builder)
}

/// Leading declarations and metadata directives can precede the result initializer.
/// Do not skip over branches, loops or a prior use of the result.
pub(super) fn result_init(code: &super::Block, accepts: impl Fn(&super::Expression) -> bool) -> Option<usize> {
    use super::{AssignOp, Expression, Statement, Term};
    for (at, statement) in code.iter().enumerate() {
        match &statement.elem {
            Statement::Expr(Expression::AssignOp { op: AssignOp::Assign, lhs, rhs }) if super::super::ast::as_ident(lhs) == Some(".") => {
                return accepts(rhs).then_some(at);
            }
            Statement::Var(_) | Statement::Vars(_) | Statement::Setting { .. } | Statement::Expr(_) => {}
            Statement::If { .. } | Statement::ForList(_) | Statement::ForRange(_) | Statement::ForKeyValue(_) | Statement::ForLoop { .. } => {}
            _ => return None,
        }
        // Only fallthrough paths can reach the subsequent accumulation. An
        // early return is judged independently. Include every nested branch
        // so a read/write of the previous result can never escape this gate.
        fn safe(st: &Statement) -> bool {
            let mut valid = true;
            for expr in super::stmt_all_exprs(st) {
                super::walk_stores(expr, &mut |e| {
                    if matches!(e, Expression::Base { term, .. } if matches!(&term.elem, Term::Ident(n) if n == ".")) {
                        valid = false;
                    }
                });
            }
            valid && super::super::ast::stmt_blocks(st).into_iter().all(|b| b.iter().all(|s| safe(&s.elem)))
        }
        if !safe(&statement.elem) { return None; }
    }
    None
}

/// One proposed return declaration.
pub struct ReturnClause {
    pub file: String,
    pub line: u32,
    pub owner: String,
    pub name: String,
    /// The text after the parameter list: `as /obj/item`, `as num`, `as text`, `as /list`.
    pub clause: String,
    pub definitions: usize,
}

/// The narrowest native clause accepting every alternative, or None when DM cannot express it.
fn clause_of(sem: &Sem, alts: &[St]) -> Option<String> {
    let mut objs: Vec<&str> = Vec::new();
    let mut path = false;
    let mut proc_ref = false;
    let (mut num, mut text, mut resource, mut list, mut other) = (false, false, false, false, false);
    for s in alts {
        match s {
            St::Null => {}
            St::Num => num = true,
            St::Text => text = true,
            St::Res => resource = true,
            St::Path => path = true,
            St::Proc => proc_ref = true,
            St::List(_) => list = true,
            St::Obj(t) | St::New(t) if t == "/list" || t.starts_with("/list/") => list = true,
            St::Obj(t) | St::New(t) => objs.push(t.as_str()),
            _ => other = true,
        }
    }
    if other {
        return None;
    }
    if proc_ref || path || ((num || text || list || resource) && !objs.is_empty()) || ((num || text || resource) && list) {
        let mut kinds = Vec::new();
        for (present, name) in [(num, "num"), (text, "text"), (path, "path"), (list, "list"), (resource, "/file"), (proc_ref, "/proc")] {
            if present {
                kinds.push(name);
            }
        }
        objs.sort_unstable();
        objs.dedup();
        kinds.extend(objs);
        return Some(format!("/*returns: {}*/", kinds.join("|")));
    }
    if !list && objs.is_empty() {
        let mut kinds = Vec::new();
        if num {
            kinds.push("num");
        }
        if text {
            kinds.push("text");
        }
        if resource {
            kinds.push("file");
        }
        if kinds.is_empty() {
            kinds.push("null");
        }
        return Some(format!("as {}", kinds.join("|")));
    }
    if num || text || resource || (list && !objs.is_empty()) {
        return None;
    }
    if list {
        return Some("as /list".into());
    }
    // The nearest type every object type is (or derives from).
    let first = sem.ty(objs[0])?;
    let mut at: Option<TypeRef<'_>> = Some(first);
    while let Some(t) = at {
        if t.is_root() {
            return None;
        }
        if objs.iter().all(|o| sem.ty(o).is_some_and(|ot| ot.is_subtype_of(t.get()))) {
            return Some(format!("as {}", type_path(t)));
        }
        at = t.parent_type();
    }
    None
}

/// The return clauses the census proves, one per proc name and declaring type.
pub fn return_clauses(c: &Census<'_>) -> Vec<ReturnClause> {
    let sem = c.sem;
    let mut out = Vec::new();
    // Proc name -> the types that define it.
    let mut definers: std::collections::HashMap<&str, Vec<TypeRef<'_>>> = std::collections::HashMap::new();
    for t in sem.objtree.iter_types() {
        for (pname, tp) in &t.get().procs {
            if !tp.value.is_empty() {
                definers.entry(pname.as_str()).or_default().push(t);
            }
        }
    }
    for t in sem.objtree.iter_types() {
        for (pname, tp) in &t.get().procs {
            // The type that declares the name (`proc/f()`), with no return declared.
            let Some(decl) = tp.declaration.as_ref() else { continue };
            if decl.location.is_builtins() || !decl.return_type.is_empty() || c.return_contract(decl).is_some() {
                continue;
            }
            let Some(file) = sem.file_of(decl.location) else { continue };
            // Generated files (the build's, the Verdigris bindings) are written by their generators; tests are not walked.
            if file.contains("_generated/") || file.starts_with("code/__defines/verdigris/") {
                continue;
            }
            // Every definition of the name on the type and its subtypes (a global proc's are the root's own).
            let mut alts: Vec<St> = Vec::new();
            let mut defs = 0;
            let mut ok = true;
            let family: Vec<TypeRef<'_>> = if t.is_root() {
                vec![t]
            } else {
                definers.get(pname.as_str()).into_iter().flatten().copied().filter(|s| !s.is_root() && s.is_subtype_of(t.get())).collect()
            };
            'defs: for s in family {
                let Some(sp) = s.get().procs.get(pname) else { continue };
                for (i, v) in sp.value.iter().enumerate() {
                    let walked = c.proc_facts.get(&(type_path(s), pname.clone(), i)).and_then(|f| f.inferred.as_ref());
                    match walked {
                        Some(vs) if !v.location.is_builtins() => {
                            defs += 1;
                            for x in vs {
                                if !alts.contains(x) {
                                    alts.push(x.clone());
                                }
                            }
                        }
                        _ => {
                            ok = false;
                            break 'defs;
                        }
                    }
                }
            }
            if !ok || defs == 0 {
                continue;
            }
            let Some(clause) = clause_of(sem, &alts) else { continue };
            out.push(ReturnClause { file: file.to_string(), line: decl.location.line, owner: type_path(t), name: pname.clone(), clause, definitions: defs });
        }
    }
    out.sort_by(|a, b| (&a.file, a.line, &a.name).cmp(&(&b.file, b.line, &b.name)));
    // The root is reached once as itself and once among the types.
    out.dedup_by(|a, b| a.file == b.file && a.line == b.line && a.name == b.name);
    out
}

/// Writes ` as T` after the parameter list on the declaring line (before a trailing comment). False when the line is not a one-line
/// header of that proc (a header split over lines is left for a hand).
fn apply_one(text: &mut Vec<String>, r: &ReturnClause) -> bool {
    let Some(line) = text.get_mut(r.line as usize - 1) else { return false };
    let Some(open) = line.find(&format!("{}(", r.name)).map(|i| i + r.name.len()) else { return false };
    let mut depth = 0i32;
    let mut close = None;
    let mut quote = false;
    for (i, ch) in line[open..].char_indices() {
        match ch {
            '"' => quote = !quote,
            '(' if !quote => depth += 1,
            ')' if !quote => {
                depth -= 1;
                if depth == 0 {
                    close = Some(open + i);
                    break;
                }
            }
            _ => {}
        }
    }
    let Some(close) = close else { return false };
    let rest = line[close + 1..].trim_start();
    if !(rest.is_empty() || rest.starts_with("//")) {
        return false;
    }
    line.insert_str(close + 1, &format!(" {}", r.clause));
    true
}

/// A declaration covers overrides. Validate each implementation against the
/// inherited contract, including definitions with only implicit return stores.
pub(super) fn check(c: &Census<'_>, with_tests: bool) -> std::process::ExitCode {
    let mut errors = std::collections::BTreeSet::new();
    for t in c.sem.objtree.iter_types() {
        for (name, tp) in &t.get().procs {
            let owner = type_path(t);
            let Some(decl) = t.get_proc_declaration(name) else { continue };
            if decl.location.is_builtins() {
                continue;
            }
            for (i, pv) in tp.value.iter().enumerate() {
                if pv.location.is_builtins() {
                    continue;
                }
                let Some(file) = c.sem.file_of(pv.location) else { continue };
                if file.contains("_generated/") || file.starts_with("code/__defines/verdigris/") || (!with_tests && file.starts_with("code/tests/")) {
                    continue;
                }
                let facts = c.proc_facts.get(&(owner.clone(), name.clone(), i));
                let problem = if decl.return_type.is_empty() && c.return_contract(decl).is_none() {
                    "missing return type"
                } else if c.return_contract(decl).is_none() {
                    "unsupported return type"
                } else if pv.code.is_none() || facts.and_then(|f| f.ret.as_ref()).is_some_and(|(_, ok)| *ok) {
                    continue;
                } else {
                    facts.and_then(|f| f.ret_why.as_ref()).map(|(_, reason)| reason.as_str()).unwrap_or("unproven return")
                };
                let line = facts.and_then(|f| f.ret_why.as_ref()).map(|(line, _)| *line).filter(|line| *line > 0).unwrap_or(pv.location.line);
                errors.insert(format!("{file}:{line} {owner}/proc/{name} {problem}"));
            }
        }
    }
    for error in &errors {
        println!("{error}");
    }
    eprintln!("return contracts: {} findings (baseline 0)", errors.len());
    if errors.is_empty() { std::process::ExitCode::SUCCESS } else { std::process::ExitCode::FAILURE }
}

pub fn run(sem: &Sem, root: &Path, args: &[String]) -> std::process::ExitCode {
    let with_tests = args.iter().any(|a| a == "--with-tests");
    let apply = args.iter().any(|a| a == "--apply");
    let (c, passes) = if args.iter().any(|a| a == "--modular" || a == "--check") {
        let mut c = Census::new(sem, with_tests, false);
        c.run_passes();
        (c, 1)
    } else {
        let (c, _, _, passes) = super::typed_locations::fixpoint(sem, with_tests);
        (c, passes)
    };
    if args.iter().any(|a| a == "--check") {
        return check(&c, with_tests);
    }
    if args.iter().any(|a| a == "--evidence") {
        let mut rows = std::collections::BTreeSet::new();
        for ((owner, name, i), facts) in &c.proc_facts {
            let Some(t) = sem.ty(owner) else { continue };
            let Some(decl) = t.get_proc_declaration(name) else { continue };
            if decl.location.is_builtins() || c.return_contract(decl).is_some() {
                continue;
            }
            let Some(source) = sem.file_of(decl.location) else { continue };
            let pv = &t.get().procs[name].value[*i];
            let Some(file) = sem.file_of(pv.location) else { continue };
            let (line, reason) = match &facts.ret_why {
                Some((line, why)) => ((*line).max(pv.location.line), why.clone()),
                None => (pv.location.line, format!("{:?}", facts.inferred)),
            };
            rows.insert(format!("{source}:{}\t{name}\t{file}:{line}\t{owner}\t{reason}", decl.location.line));
        }
        for row in rows {
            println!("{row}");
        }
        return std::process::ExitCode::SUCCESS;
    }
    // `--objects`: only the clauses that name an object type (what a call's receiver needs), not `num`, `text` or `/list`.
    let objects = args.iter().any(|a| a == "--objects");
    let found: Vec<ReturnClause> = return_clauses(&c).into_iter().filter(|r| !objects || (r.clause.starts_with("as /") && r.clause != "as /list")).collect();
    let mut report = String::new();
    let _ = writeln!(report, "annotate-returns: {} procs ({passes} census passes)", found.len());
    let mut by_file: BTreeMap<&str, Vec<&ReturnClause>> = BTreeMap::new();
    for r in &found {
        let _ = writeln!(report, "{}:{}\t{}/proc/{}\t{}\t{} definitions", r.file, r.line, r.owner, r.name, r.clause, r.definitions);
        by_file.entry(r.file.as_str()).or_default().push(r);
    }
    print!("{report}");
    if apply {
        let mut written = 0;
        for (file, rs) in by_file {
            let path = root.join(file);
            let Ok(src) = std::fs::read_to_string(&path) else { continue };
            let crlf = src.contains("\r\n");
            let mut lines: Vec<String> = src.split('\n').map(|l| l.trim_end_matches('\r').to_string()).collect();
            let mut n = 0;
            for r in rs {
                if apply_one(&mut lines, r) {
                    n += 1;
                } else {
                    eprintln!("annotate-returns: left {}:{} ({}): not a one-line header", r.file, r.line, r.name);
                }
            }
            if n > 0 {
                let joined = lines.join(if crlf { "\r\n" } else { "\n" });
                if std::fs::write(&path, joined).is_ok() {
                    written += n;
                }
            }
        }
        eprintln!("annotate-returns: wrote {written} clauses");
    }
    std::process::ExitCode::SUCCESS
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn record_getter_requires_the_exact_field_and_interpolated_index() {
        use crate::tree::{SourceFile, Tree};
        let source = concat!(
            "/datum/bag\n\tvar/list/values //: record(35 = text|null, * = json)\n",
            "/datum/bag/proc/read(k as num) /*returns: json*/\n\treturn values[\"[k]\"]\n",
            "/datum/bag/proc/other(k as num) /*returns: json*/\n\treturn values[\"prefix[k]\"]\n",
            "/proc/known(datum/bag/B) as text\n\treturn B.read(35)\n",
            "/proc/wrong_key(datum/bag/B) as text\n\treturn B.read(39)\n",
            "/proc/wrong_getter(datum/bag/B) as text\n\treturn B.other(35)\n",
            "/proc/wrong_type(datum/bag/B) as num\n\treturn B.read(35)\n",
            "/proc/either(x as num) as /list\n\treturn x ? list(1) : list()\n",
            "/proc/clone_values(list/L) as /list\n\treturn L.Copy()\n",
            "/proc/maybe_clone(list/L) as /list\n\treturn L?.Copy()\n",
            "/proc/arm(x as num) as /list\n\tif(x)\n\t\t. = list()\n\t\t. += \"x\"\n\t\treturn\n\treturn null\n",
            "/proc/lazy() as /list\n\tdo\n\t\tif(!.)\n\t\t\t. = list()\n\t\t. += list(either(1))\n\twhile(0)\n",
            "/proc/two_paths(x as num) as /list\n\tif(x)\n\t\t. = list()\n\t\t. += \"a\"\n\t\treturn\n\t. = list()\n\t. += \"b\"\n",
            "/proc/too_early() as /list\n\t. += \"a\"\n\t. = list()\n\t. += \"b\"\n",
            "/proc/truthy() as text\n\t. = \"word\"\n\tif(.)\n\t\t. += \"/\"\n",
            "/proc/optional(list/L /*: tuple(num)|tuple(num,text) */) as text\n\treturn length(L) >= 2 ? L[2] : null\n",
            "/proc/unconditional(list/L /*: tuple(num)|tuple(num,text) */) as text\n\treturn L[2]\n",
            "/proc/other_list(list/L /*: tuple(num)|tuple(num,text) */, list/M) as text\n\treturn length(M) >= 2 ? L[2] : null\n",
            "/proc/different_column(list/L /*: tuple(num)|tuple(num,text)|tuple(num,num) */) as text\n\treturn length(L) >= 2 ? L[2] : null\n",
            "/proc/resource_only(x /*: /file|text */) /*returns: /file|null*/\n\tif(isfile(x))\n\t\treturn x\n\treturn null\n",
            "/proc/resource_wrong(x /*: /file|text */) /*returns: /file|null*/\n\tif(isfile(x))\n\t\treturn null\n\treturn x\n",
            "/proc/survivor(x as text) as text\n\treturn pick(list(\"a\", \"b\", \"c\") - x - \"c\")\n",
            "/proc/wide_survivor(x as text) as text\n\treturn pick(list(\"a\", 1) - x)\n",
            "/proc/by_text(k as text) as num\n\treturn list(\"a\" = 1, \"b\" = 2)[k]\n",
            "/proc/by_position(k as num) as num\n\treturn list(\"a\" = 1)[k]\n",
            "/proc/wide_table(k as text) as num\n\treturn list(\"a\" = 1, \"b\" = \"two\")[k]\n",
            "/proc/select_one(list/L /*: list(T) */) /*returns: element(L)*/\n\treturn L[1]\n",
            "/proc/select_extra(list/L /*: list(T) */) /*returns: element(L)|list(num)*/\n\treturn list(1)\n",
            "/proc/inner_key(list/L /*: list(list(text) = num) */) as text\n\treturn pick(select_one(L))\n",
            "/proc/inner_value(list/L /*: list(list(text) = num) */) as num\n\treturn pick(select_one(L))\n",
            "/proc/inner_extra(list/L /*: list(list(text) = num) */) as text\n\treturn pick(select_extra(L))\n",
            "/proc/clobber() as /list\n\tif(!.)\n\t\t. = list()\n\t. += list((. = null))\n",
            "/proc/mixed(x as num) /*returns: text|list(text)*/\n\t. = x ? list() : null\n\t. += \"x\"\n",
            "/proc/character(s as text, i as num) as text\n\treturn s[i]\n",
            "/proc/invalid_key(s as text, k as text) as text\n\treturn s[k]\n",
            "/proc/mixed_bad(x as num) as text\n\t. = x ? list() : null\n\t. += \"x\"\n",
            "/proc/sibling(x as num) as /list\n\tif(x)\n\t\t. = list()\n\telse\n\t\t. += \"x\"\n",
            "/proc/join(x as num) as /list\n\tif(x)\n\t\t. = list()\n\t. += \"x\"\n",
            "/proc/cleared(x as num) as /list\n\tif(x)\n\t\t. = list()\n\t\t. = null\n\t\t. += \"x\"\n",
            "/proc/indirect() as /list\n\treturn either(1)\n",
            "/proc/recurse() as /list\n\treturn recurse()\n",
            "/datum/proc/factory() as /list\n\treturn list()\n",
            "/datum/override/factory()\n\treturn null\n",
            "/datum/proc/delegates() as /list\n\treturn factory()\n",
            "/proc/nullable(x as num) as /list\n\treturn x ? list(1) : null\n",
        );
        let file = "code/record.dm";
        let root = tempfile::tempdir().unwrap();
        let path = root.path().join(file);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, source).unwrap();
        let tree = Tree::from_files(vec![SourceFile::from_text(file, source)]);
        let sem = Sem::build(root.path(), &tree).unwrap();
        let mut c = Census::new(&sem, false, false);
        c.run_passes();
        for name in ["known", "wrong_key", "wrong_getter", "wrong_type"] {
            let facts = &c.proc_facts[&("/".into(), name.into(), 0)];
            assert_eq!(facts.ret.as_ref().unwrap().1, name == "known", "{name} {:?}", facts.ret_why);
        }
        for name in ["arm", "sibling", "join", "cleared", "lazy", "clobber", "mixed", "mixed_bad", "character", "invalid_key", "two_paths", "too_early", "truthy", "optional", "unconditional", "other_list", "different_column", "resource_only", "resource_wrong", "survivor", "wide_survivor", "by_text", "by_position", "wide_table", "inner_key", "inner_value", "inner_extra"] {
            let facts = &c.proc_facts[&("/".into(), name.into(), 0)];
            assert_eq!(facts.ret.as_ref().unwrap().1, matches!(name, "arm" | "lazy" | "mixed" | "character" | "two_paths" | "truthy" | "optional" | "resource_only" | "survivor" | "by_text" | "inner_key"), "{name} {:?}", facts.ret_why);
        }
        for (name, expected) in [("clone_values", true), ("maybe_clone", false), ("indirect", true), ("recurse", false)] {
            assert_eq!(always_list(&c, sem.objtree.root().get_proc(name).unwrap(), 1), expected, "{name}");
        }
        assert!(!always_list(&c, sem.ty("/datum").unwrap().get_proc("delegates").unwrap(), 1));
        assert!(always_list(&c, sem.objtree.root().get_proc("either").unwrap(), 1));
        assert!(!always_list(&c, sem.objtree.root().get_proc("nullable").unwrap(), 1));
    }

    #[test]
    fn path_default_checks_both_maps_and_fallback_and_requires_path_index() {
        use crate::tree::{SourceFile, Tree};
        let source = concat!(
            "/proc/get_default(t /*: path */, list/source, list/cache, fallback) /*returns: path_default(source, cache, fallback)*/\n",
            "\tif(t in source)\n\t\treturn source[t]\n\tif(t in cache)\n\t\treturn cache[t]\n\treturn fallback\n",
            "/proc/bad_index(list/s, list/c, d) /*returns: path_default(s, c, d)*/\n\treturn s[1]\n",
            "/proc/right(list/L /*: list(path = text) */) as text\n\treturn get_default(/datum, L, L, null)\n",
            "/proc/wrong_cache(list/L /*: list(path = text) */, list/C /*: list(path = num) */) as text\n\treturn get_default(/datum, L, C, null)\n",
            "/proc/wrong_default(list/L /*: list(path = text) */) as text\n\treturn get_default(/datum, L, L, 1)\n",
            "/datum/answer\n",
            "/proc/guarded(x /*: msg|/datum/answer */) /*returns: msg*/\n\tif(istype(x, /datum/answer))\n\t\treturn null\n\telse if(x)\n\t\treturn x\n",
            "/proc/wrong_guard(x /*: msg|/datum/answer */) /*returns: msg*/\n\tif(istype(x, /obj))\n\t\treturn null\n\telse if(x)\n\t\treturn x\n",
        );
        let file = "code/defaults.dm";
        let root = tempfile::tempdir().unwrap();
        let path = root.path().join(file);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, source).unwrap();
        let tree = Tree::from_files(vec![SourceFile::from_text(file, source)]);
        let sem = Sem::build(root.path(), &tree).unwrap();
        let mut c = Census::new(&sem, false, false);
        c.run_passes();
        for name in ["get_default", "bad_index", "right", "wrong_cache", "wrong_default", "guarded", "wrong_guard"] {
            let facts = &c.proc_facts[&("/".into(), name.into(), 0)];
            assert_eq!(facts.ret.as_ref().unwrap().1, matches!(name, "right" | "get_default" | "guarded"), "{name} {:?}", facts.ret_why);
        }
    }

    #[test]
    fn generic_result_requires_a_list_parameter_and_preserves_the_element_at_calls() {
        use crate::tree::{SourceFile, Tree};
        let source = concat!(
            "/proc/items(list/L /*: list(T) */) as /list /*returns: list(T)*/\n\treturn L\n",
            "/proc/missing_binding() as /list /*returns: list(T)*/\n\treturn list()\n",
            "/proc/outer() as /list /*returns: nested(num|text)*/\n\treturn list(1)\n",
            "/proc/first(list/L /*: list(text) */) as text\n\treturn items(L)[1]\n",
            "/proc/wrong(list/L /*: list(text) */) as num\n\treturn items(L)[1]\n",
        );
        let file = "code/generic.dm";
        let root = tempfile::tempdir().unwrap();
        let path = root.path().join(file);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, source).unwrap();
        let tree = Tree::from_files(vec![SourceFile::from_text(file, source)]);
        let sem = Sem::build(root.path(), &tree).unwrap();
        let mut c = Census::new(&sem, false, false);
        c.return_elements = Some(Default::default());
        c.run_passes();
        let rows = c.return_elements.unwrap().into_inner();
        assert_eq!(rows.len(), 1);
        assert_eq!(rows.values().next().unwrap().0, "missing_binding");
        for name in ["first", "wrong"] {
            let facts = &c.proc_facts[&("/".into(), name.into(), 0)];
            assert_eq!(facts.ret.as_ref().unwrap().1, name == "first", "{name} {:?}", facts.ret_why);
        }
    }

    #[test]
    fn list_preference_requires_the_exact_validator_and_an_unchanged_read() {
        use crate::tree::{SourceFile, Tree};
        let file = "code/content/client/preferences/_preference.dm";
        let source = concat!(
            "/datum/preferences/proc/read_preference(p) /*returns: json|path|list*/\n\treturn null\n",
            "/datum/preferences/proc/read_preference_raw(p) /*returns: json|path|list*/\n\treturn null\n",
            "/datum/preference/proc/resolve_read(x)\n\treturn x\n",
            "/datum/preference/proc/is_valid(value /*: json */) as num\n\treturn islist(value)\n",
            "/datum/preference/transformed/resolve_read(x)\n\treturn 42\n",
            "/datum/preference/expanded/is_valid(value /*: json */)\n\treturn istype(value, /list)\n",
            "/datum/preference/different/is_valid(value /*: json */)\n\treturn istype(value, /datum)\n",
            "/datum/preference/other/is_valid(value /*: json */)\n\treturn islist(list())\n",
            "/datum/preference/mixed/is_valid(value /*: json */)\n\treturn islist(value) || isnum(value)\n",
            "/proc/plain(datum/preferences/P) as /list\n\treturn P.read_preference(/datum/preference)\n",
            "/proc/raw(datum/preferences/P) as /list\n\treturn P.read_preference_raw(/datum/preference/transformed)\n",
            "/proc/expanded(datum/preferences/P) as /list\n\treturn P.read_preference(/datum/preference/expanded)\n",
            "/proc/different(datum/preferences/P) as /list\n\treturn P.read_preference(/datum/preference/different)\n",
            "/proc/transformed(datum/preferences/P) as /list\n\treturn P.read_preference(/datum/preference/transformed)\n",
            "/proc/other(datum/preferences/P) as /list\n\treturn P.read_preference(/datum/preference/other)\n",
            "/proc/mixed(datum/preferences/P) as /list\n\treturn P.read_preference(/datum/preference/mixed)\n",
        );
        let root = tempfile::tempdir().unwrap();
        let path = root.path().join(file);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, source).unwrap();
        let tree = Tree::from_files(vec![SourceFile::from_text(file, source)]);
        let sem = Sem::build(root.path(), &tree).unwrap();
        let mut c = Census::new(&sem, true, false);
        c.run_passes();
        for name in ["plain", "raw", "expanded", "different", "transformed", "other", "mixed"] {
            let facts = &c.proc_facts[&("/".into(), name.into(), 0)];
            assert_eq!(facts.ret.as_ref().unwrap().1, matches!(name, "plain" | "raw" | "expanded"), "{name} {:?}", facts.ret_why);
        }
    }

    #[test]
    fn dispatch_result_requires_the_actual_name_receiver_and_result_type() {
        use crate::tree::{SourceFile, Tree};
        let source = concat!(
            "/datum/shared_cache/proc/guarded(k)\n\treturn k\n",
            "/var/datum/shared_cache/_sc_example = new /datum/shared_cache(\"example\", (/proc/build_for_example))\n",
            "/proc/build_for_example() as num\n\treturn 1\n",
            "/proc/cache_probe() as num\n\treturn _sc_example.guarded(1)\n",
            "/datum/example/var/count = 0 as num\n",
            "/datum/foo\n",
            "/datum/base/var/datum/holder\n",
            "/datum/base/sub\n\tholder = null //: /datum/example|null\n",
            "/datum/base/sub/deeper\n",
            "/proc/read_refined(datum/base/sub/deeper/S) as /datum/example\n\treturn S.holder\n",
            "/proc/bad_base(datum/base/S) as /datum/example\n\treturn S.holder\n",
            "/proc/factory(p /*: path /datum */) as /datum /*returns: instance(p)*/\n\treturn new p()\n",
            "/datum/example/proc/table_value() as num\n\treturn 1\n",
            "/proc/table_probe(datum/example/x) as num\n\treturn call(x, nameof(/datum/example.proc/table_value))()\n",
            "/proc/bad_table_probe(datum/example/x, key as text) as num\n\treturn call(x, key)()\n",
            "/proc/instance_probe() as /datum/example\n\treturn factory(/datum/example)\n",
            "/proc/bad_instance() as /datum/example\n\treturn factory(/datum/foo)\n",
            "/proc/bad_factory(p /*: path /datum */) as /datum /*returns: instance(p)*/\n\treturn new /datum/foo()\n",
            "/proc/link_get(datum/input, key) as /datum\n\treturn null\n",
            "/proc/spec()\n\tlinks((\"[/datum/example]::[\"f\"]\"), (\"[/datum/foo]::[\"e\"]\"))\n",
            "/proc/link_ok(datum/example/x) as /datum/foo\n\treturn link_get(x, \"f\")\n",
            "/proc/bad_link(datum/example/x) as /datum/foo\n\treturn link_get(x, \"e\")\n",
            "/proc/last_key(list/L) /*returns: element(L)*/\n\tvar/k = null\n\tfor(var/i in L)\n\t\tk = i\n\treturn k\n",
            "/proc/bad_last(list/L, list/M) /*returns: element(L)*/\n\tfor(var/i in M)\n\t\treturn i\n",
            "/proc/relay(datum/D, k) /*returns: call(D,k)*/\n\treturn dispatch(D, k)\n",
            "/proc/via_global(key) /*returns: global(key)*/\n\treturn call(key)()\n",
            "/proc/send(datum/target, name) /*returns: dispatch(target,name)*/\n\treturn call(target, name)()\n",
            "/proc/via_actor(mob/actor, receiver, key, list/payload) /*returns: dispatch(receiver,key)*/\n",
            "\tvar/mob/old = usr\n\tusr = actor\n\ttry\n\t\tif(receiver == \"global\")\n",
            "\t\t\t. = call(key)(arglist(payload))\n\t\telse\n\t\t\t. = call(receiver, key)(arglist(payload))\n",
            "\tcatch(var/exception/E)\n\t\tusr = old\n\t\tthrow E\n\tusr = old\n",
            "/proc/actor_ok(datum/x, name) /*returns: dispatch(x,name)*/\n\treturn via_actor(null, \"global\", (/proc/send), list(x, name))\n",
            "/proc/bad_actor(datum/x, name) /*returns: dispatch(x,name)*/\n\treturn via_actor(null, \"global\", (/proc/send), list(name, x))\n",
            "/proc/bad_sentinel(datum/x, name) /*returns: dispatch(x,name)*/\n\treturn via_actor(null, \"local\", (/proc/send), list(x, name))\n",
            "/proc/to_global(key as text) /*returns: path*/\n\treturn text2path(\"/proc/[key]\")\n",
            "/proc/to_other(key as text) /*returns: path*/\n\treturn text2path(\"/proc/[key]_other\")\n",
            "/proc/named_global(key as text) /*returns: global(key)*/\n\treturn via_global(to_global(key))\n",
            "/proc/bad_global(key as text) /*returns: global(key)*/\n\treturn via_global(to_other(key))\n",
            "/proc/bad_global_param(key as text, other as text) /*returns: global(key)*/\n\treturn via_global(to_global(other))\n",
            "/proc/bad_relay(datum/D, k) /*returns: call(D,k)*/\n\treturn dispatch(D, \"other\")\n",
            "/datum/example/proc/get_count() as num\n\treturn count\n",
            "/proc/dispatch(datum/x, name) /*returns: call(x,name)*/\n\treturn call(x, name)()\n",
            "/proc/read_field(datum/x, key) /*returns: field(x,key)*/\n\treturn x.get_var_by_name(key)\n",
            "/proc/pass(x) /*returns: param(x)*/\n\treturn x\n",
            "/proc/bad_dispatch(datum/x, name) /*returns: call(x,name)*/\n\treturn call(x, \"other\")()\n",
            "/proc/bad_pass(x) /*returns: param(x)*/\n\tx = 2\n\treturn x\n",
            "/proc/ok(datum/example/x) as num\n\treturn pass(dispatch(x, \"get_count\"))\n",
            "/proc/via_key(datum/example/x) as num\n\treturn read_field(x, \"count\")\n",
            "/proc/bad_key(datum/example/x) as text\n\treturn read_field(x, \"count\")\n",
            "/proc/unknown(datum/example/x, k) as num\n\treturn dispatch(x, k)\n",
        );
        let root = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(root.path().join("code")).unwrap();
        std::fs::write(root.path().join("code/probe.dm"), source).unwrap();
        let tree = Tree::from_files(vec![SourceFile::from_text("code/probe.dm", source)]);
        let sem = Sem::build(root.path(), &tree).unwrap();
        let mut c = Census::new(&sem, true, false);
        c.run_passes();
        for name in ["actor_ok", "bad_actor", "bad_sentinel", "via_global", "named_global", "bad_global", "bad_global_param", "table_probe", "bad_table_probe", "read_refined","bad_base","factory","instance_probe","bad_instance","bad_factory","last_key", "bad_last", "relay", "bad_relay", "link_ok", "bad_link", "cache_probe", "dispatch", "read_field", "pass", "ok", "via_key", "bad_dispatch", "bad_pass", "bad_key", "unknown"] {
            let facts = &c.proc_facts[&("/".into(), name.into(), 0)];
            let expected = !name.starts_with("bad") && name != "unknown";
            assert_eq!(facts.ret.as_ref().unwrap().1, expected, "{name} {:?}", facts.ret_why);
        }
    }

    #[test]
    fn keyed_sight_shape_requires_native_text_then_turfs() {
        let source = include_str!("../../../../../verdigris/ffi/src/corners.rs");
        assert!(redraw_head_v1(source));
        assert!(!redraw_head_v1(&source.replace("new_num(taken as f32)", "null()")));
        assert!(keyed_sight_v1(source));
        assert!(!keyed_sight_v1(&source.replace("Held::new_str(key)", "Held::new_num(key)")));
        assert!(!keyed_sight_v1(&source.replace("HostType::Turf", "HostType::Obj")));
    }

    #[test]
    fn native_result_checks_the_same_name_and_arity_as_flight() {
        assert_eq!(flight_result("brake", 1), Some(St::Num));
        assert_eq!(flight_result("drift_launch", 4), Some(St::Null));
        assert_eq!(flight_result("grid_crossing", 3), Some(St::Num));
        assert_eq!(flight_result("ghost_step", 2), Some(St::Obj("/turf".into())));
        assert_eq!(flight_result("brake", 2), None);
        assert_eq!(flight_result("unknown", 0), None);
    }

    #[test]
    fn checked_result_annotations_need_their_own_marker() {
        use super::super::{Decl, InitKind};
        assert_eq!(inline_contract("/proc/f(x /*: text */) /*returns: path*/"), Some((Decl::Untyped(Some(InitKind::Path)), None)));
        assert!(inline_contract("/proc/f(x /*: text */)").is_none());
        assert!(inline_contract("/proc/f() /*returns: any*/").is_none());
        assert_eq!(inline_contract("/proc/f() as /list /*returns: list(text)*/"), Some((Decl::List(None), None)));
        assert!(inline_contract("/proc/f() as /list /*returns: text*/").is_none());
        assert!(inline_contract("/proc/f() as num /*returns: list(text)*/").is_none());
        assert!(inline_contract("/proc/f(x) /*returns: field(x)*/").is_none());
        assert!(inline_contract("/proc/f(x) /*returns: call(x,)*/").is_none());
        assert_eq!(inline_contract("/proc/f(x, k) /*returns: field(x, k)|num*/"), Some((Decl::Num, Some(Projection::Field("x", "k")))));
        assert_eq!(Projection::Call("x", "k").bind(|n| ["k", "x"].iter().position(|s| *s == n)), Some(Projection::Call(1, 0)));
        assert!(Projection::Field("x", "k").bind(|n| ["x"].iter().position(|s| *s == n)).is_none());
        assert!(inline_contract("/proc/f(x) /*returns: param(x)|list*/").is_none());
        assert!(inline_contract("/proc/f(x) /*returns: param(x)|list(text)*/").is_some());
        assert_eq!(inline_contract("/proc/f(x) /*returns: param(x)|num*/"), Some((Decl::Num, Some(Projection::Param("x")))));
        assert_eq!(inline_contract("/proc/f(x) /*returns: param(x)*/"), Some((Decl::OneOf(vec![]), Some(Projection::Param("x")))));
        assert!(inline_contract("/proc/f(x) /*returns: param()*/").is_none());
        assert_eq!(inline_contract("/proc/f(list/L) /*returns: element(L)*/"), Some((Decl::OneOf(vec![]), Some(Projection::Element("L")))));
        assert_eq!(inline_contract("/proc/f() /*returns: list(/datum)*/"), Some((Decl::List(Some("/datum".into())), None)));
    }

    #[test]
    fn null_and_unions_retain_every_possible_result() {
        use super::super::{result_values, return_st, InputType, ProcReturnType};
        let values = |bits| result_values(&return_st(&ProcReturnType::InputType(bits)).unwrap());
        assert_eq!(values(InputType::NULL), vec![St::Null]);
        assert_eq!(values(InputType::NUM | InputType::TEXT), vec![St::Num, St::Text, St::Null]);
        assert_eq!(values(InputType::FILE | InputType::NULL), vec![St::Res, St::Null]);
        assert!(return_st(&ProcReturnType::InputType(InputType::NUM | InputType::MOB)).is_none());
    }

    fn clause(name: &str, line: u32, text: &str) -> (Vec<String>, bool) {
        let r = ReturnClause { file: String::new(), line, owner: String::new(), name: name.into(), clause: "as /obj/item".into(), definitions: 1 };
        let mut lines = vec![text.to_string()];
        let ok = apply_one(&mut lines, &r);
        (lines, ok)
    }

    #[test]
    fn the_clause_goes_after_the_parameter_list() {
        assert_eq!(clause("f", 1, "/proc/f(a, b = list(1))"), (vec!["/proc/f(a, b = list(1)) as /obj/item".to_string()], true));
        assert_eq!(clause("f", 1, "/atom/proc/f() // what it gives"), (vec!["/atom/proc/f() as /obj/item // what it gives".to_string()], true));
        // A text with a paren in a default, then a body on the same line: not a plain header.
        assert_eq!(clause("f", 1, "/proc/f(a = \")\") return 1").1, false);
        assert_eq!(clause("f", 1, "MACRO_DEF(f)").1, false);
    }
}
