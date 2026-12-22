//! Parameter declarations and the values at their resolved call sites.
use super::*;
use std::cell::RefCell;

/// A parameter's DM class may be needed only to resolve initial(T.field).
/// The adjacent contract describes the value actually passed (e.g. a path).
/// Only a comment directly following this identifier belongs to it.
pub(super) fn inline_decl(line: &str, name: &str) -> Option<Decl> {
    decl_of_annotation(inline_annotation(line, name)?)
}

pub(super) fn inline_annotation<'a>(line: &'a str, name: &str) -> Option<&'a str> {
    let mut chars = line.char_indices().peekable();
    let mut quote = None;
    while let Some((i, ch)) = chars.next() {
        if let Some(end) = quote {
            if ch == '\\' { chars.next(); }
            else if ch == end { quote = None; }
        } else if ch == '"' || ch == '\'' {
            quote = Some(ch);
        } else if ch == '/' && line[i..].starts_with("//") {
            break;
        } else if ch == '/' && line[i..].starts_with("/*") {
            let (body, _) = line[i+2..].split_once("*/")?;
            if let (Some(contract), Some(prefix)) = (body.strip_prefix(':'), line[..i].trim_end().strip_suffix(name)) {
                if !prefix.ends_with(|c: char| c == '_' || c.is_alphanumeric()) {
                    return Some(contract.trim());
                }
            }
            while chars.peek().is_some_and(|(j, _)| *j < i + body.len() + 4) { chars.next(); }
        }
    }
    None
}

/// Procedure-local generics are nominal placeholders, never game object
/// paths. T is bound by the first list(T) parameter. At a caller the
/// element domain comes from the actual list expression, not its formal.
pub(super) fn schema(body: &str) -> Option<super::super::field_annotation::Ty> {
    use super::super::field_annotation::{Alt, Ty};
    let element = || Ty(vec![Alt::Obj("T".into())]);
    match body {
        "list(T)" => Some(Ty(vec![Alt::List(Some(Box::new(element())), None)])),
        "T" => Some(element()),
        _ => super::super::field_annotation::parse(body).ok().map(|a| a.ty),
    }
}

#[derive(Default)]
pub(super) struct Annotations {
    /// Complete source types, including scalar/collection unions, for constructor payloads.
    pub(super) contracts: BTreeMap<(dreammaker::Location, String), super::super::field_annotation::Ty>,
    collections: BTreeMap<(dreammaker::Location, String), super::super::field_annotation::Ty>,
    bindings: BTreeMap<(dreammaker::Location, String), (String, usize, bool)>,
    decls: BTreeMap<dreammaker::Location, HashMap<String, Decl>>,
    incomplete: BTreeSet<(dreammaker::Location, String)>,
    field_values: BTreeMap<(dreammaker::Location, String), (String, usize, String)>,
}

impl Census<'_> {
    /// A generated TRACKED setter writes exactly one field. Its scalar
    /// initializer fixes the write domain even without a DM type clause.
    /// A list initializer alone cannot supply an element contract.
    pub(super) fn record_generated_setter(&mut self, owner: TypeRef<'_>, name: &str, params: &[Parameter]) {
        let (Some(field), [p]) = (name.strip_prefix("set_"), params) else { return };
        if self.parameter_annotations.get(p) != Decl::Untyped(None) { return; }
        let Some((_, decl)) = self.lookup_var(&type_path(owner), field) else { return };
        if matches!(decl, Decl::Untyped(Some(InitKind::Num | InitKind::Text | InitKind::Path | InitKind::Res))) {
            self.parameter_annotations.record_setter(p, decl);
        }
    }
}

impl Annotations {
    pub(super) fn record(&mut self, params: &[Parameter], lines: &HashMap<u32, String>) {
        for p in params {
            let Some(text) = lines.get(&p.location.line) else { continue };
            let body = inline_annotation(text, &p.name).or_else(|| {
                // The compiler expands one slot group to p1 ... pN at
                // this declaration. It is a homogeneous rest argument in
                // source, with fixed arity so named options can follow.
                let index = p.name.strip_prefix('p')?.parse::<u32>().ok()?;
                match index {
                    1..=6 if text.contains("ENTRY_SLOTS") => inline_annotation(text, "ENTRY_SLOTS"),
                    1..=16 => inline_annotation(text, "OP_PART_SLOTS"),
                    _ => None,
                }
            });
            if let Some(body) = body {
                if let Some(binding) = body.strip_prefix("field(").and_then(|s| s.strip_suffix(')')) {
                    let (owner, key) = binding.split_once(',').map_or(("", binding), |(owner, key)| (owner.trim(), key.trim()));
                    if matches!(p.name.as_str(), "value" | "default") && matches!(key, "name" | "field") {
                        if let Some(index) = params.iter().position(|a| a.name == key) {
                            self.field_values.insert((p.location, p.name.clone()), (key.to_owned(), index, owner.to_owned()));
                            continue;
                        }
                    }
                }
                if matches!(body, "list(T)" | "T") {
                    let anchor = params.iter().enumerate().find(|(_, a)| {
                        lines.get(&a.location.line).and_then(|s| inline_annotation(s, &a.name)) == Some("list(T)")
                    });
                    if let Some((i, anchor)) = anchor {
                        if anchor.name != p.name {
                            self.bindings.insert((p.location, p.name.clone()), (anchor.name.clone(), i, body == "list(T)"));
                        }
                        let decl = if body == "list(T)" { Decl::List(None) } else { Decl::Obj("T".into()) };
                        self.decls.entry(p.location).or_default().insert(p.name.clone(), decl);
                        continue;
                    }
                }
                if let Some(ty) = schema(body).filter(field_contracts::complete) {
                    self.contracts.insert((p.location, p.name.clone()), ty.clone());
                    use super::super::field_annotation::Alt;
                    // Record and tuple parameters are DM lists as well. Keep
                    // their key/column schemas on inherited implementations.
                    if matches!(ty.non_null().as_slice(), [Alt::List(..) | Alt::Alist(..) | Alt::Record(..) | Alt::Tuple(..)]) {
                        self.collections.insert((p.location, p.name.clone()), ty);
                    }
                } else {
                    self.incomplete.insert((p.location, p.name.clone()));
                }
                if let Some(decl) = decl_of_annotation(body) {
                    self.decls.entry(p.location).or_default().insert(p.name.clone(), decl);
                }
            }
        }
    }

    /// TRACKED and TRACKED_DATA expand to setters with one untyped formal. The field
    /// declaration is the public write contract, including nullability.
    pub(super) fn record_setter(&mut self, p: &Parameter, decl: Decl) {
        if p.name == "value" && !matches!(decl, Decl::Untyped(None) | Decl::List(None) | Decl::Alist) {
            self.decls.entry(p.location).or_default().insert(p.name.clone(), decl);
        }
    }

    /// Overridden arguments implement the base contract. In particular,
    /// overrides produced by DM macros have no comment at the expansion site.
    /// Do not infer across argument reordering, a different container kind,
    /// an explicit annotation or a parameter whose type depends on a sibling.
    pub(super) fn inherit(&mut self, sem: &Sem) {
        for t in sem.objtree.iter_types() {
            for (name, proc) in &t.get().procs {
                for pv in &proc.value {
                    if pv.location.is_builtins() { continue; }
                    for (index, p) in pv.parameters.iter().enumerate() {
                        let inherited = self.get(p);
                        let bare = matches!(inherited, Decl::Untyped(None)) && p.var_type.type_path.is_empty()
                            && p.input_type.unwrap_or_default().is_empty() && p.name != "..."
                            && p.default.as_ref().is_none_or(|d| matches!(d.as_term(), Some(Term::Null)));
                        let key = (p.location, p.name.clone());
                        if !(bare || matches!(inherited, Decl::List(None) | Decl::Alist))
                            || self.bindings.contains_key(&key) || self.field_values.contains_key(&key) || self.incomplete.contains(&key)
                            || self.decls.get(&p.location).is_some_and(|row| row.contains_key(&p.name)) {
                            continue;
                        }
                        let mut parent = t.parent_type_without_root();
                        while let Some(base) = parent {
                            parent = base.parent_type_without_root();
                            let Some(over) = base.get().procs.get(name) else { continue };
                            let Some(a) = over.value.last().and_then(|v| v.parameters.get(index)) else { break };
                            if p.name != a.name || (!bare && p.var_type.type_path != a.var_type.type_path) { break; }
                            let key = (a.location, a.name.clone());
                            if self.bindings.contains_key(&key) || self.incomplete.contains(&key) || self.field_values.contains_key(&key) { break; }
                            if let Some(ty) = self.collection(a) {
                                let Some(decl) = decl_of_ty(&ty) else { break };
                                self.decls.entry(p.location).or_default().insert(p.name.clone(), decl);
                                self.collections.insert((p.location, p.name.clone()), ty);
                                break;
                            }
                            if bare {
                                let decl = self.get(a);
                                if !matches!(decl, Decl::Untyped(None) | Decl::List(None) | Decl::Alist) {
                                    self.decls.entry(p.location).or_default().insert(p.name.clone(), decl);
                                    break;
                                }
                            }
                            if self.decls.get(&a.location).is_some_and(|row| row.contains_key(&a.name)) { break; }
                        }
                    }
                }
            }
        }
    }

    pub(super) fn collection(&self, p: &Parameter) -> Option<super::super::field_annotation::Ty> {
        self.collection_ref(p).cloned()
    }

    pub(super) fn collection_ref(&self, p: &Parameter) -> Option<&super::super::field_annotation::Ty> {
        self.collections.get(&(p.location, p.name.clone()))
    }

    // A generated writer's second argument is constrained by the field
    // named by its first argument. Never grant this to hand-written code:
    // dynamic names there have no guaranteed generated guard.
    pub(super) fn field_value(&self, p: &Parameter, file: &str) -> Option<&(String, usize, String)> {
        if !matches!(file, BYNAME_SETTERS | TRACKED_SETTERS | "code/engine/_generated/declare.dm") || !matches!(p.name.as_str(), "value" | "default") {
            return None;
        }
        self.field_values.get(&(p.location, p.name.clone()))
    }

    /// None if the parameter is not a dependent argument. An unresolved
    /// list element is a failed proof, never permission to accept anything.
    pub(super) fn bound_argument(&self, cx: &ProcCx<'_, '_>, param: &Parameter, args: &[Expression], value: &Expression) -> Option<Verdict> {
        if self.bindings.is_empty() { return None; }
        let (name, index, list) = self.bindings.get(&(param.location, param.name.clone()))?;
        let fail = Verdict::Unproven(Reason::ListElement);
        let anchor = args.iter().enumerate().find_map(|(i, a)| match a {
            Expression::AssignOp { op: AssignOp::Assign, lhs, rhs }
                if matches!(lhs.as_term(), Some(Term::Ident(n)) if n.as_str() == name)
                    || matches!(lhs.as_term(), Some(Term::String(n)) if n == name) => Some(&**rhs),
            Expression::AssignOp { .. } => None,
            _ if i == *index => Some(a),
            _ => None,
        });
        let Some(kinds) = anchor.and_then(|a| local_types::iteration(cx, a, false)) else {
            return Some(fail);
        };
        let Some(expected) = element_domain(&kinds) else { return Some(fail) };
        if !list { return Some(cx.c.judge(&expected, &cx.eval(value))); }
        if matches!(value.as_term(), Some(Term::List(v)) if v.is_empty()) { return Some(Verdict::Proven); }
        Some(local_types::iteration(cx, value, false).map_or(fail, |actual| cx.c.judge(&expected, &actual)))
    }

    pub(super) fn get(&self, p: &Parameter) -> Decl {
        if let Some(d) = self.decls.get(&p.location).and_then(|row| row.get(&p.name)) {
            return d.clone();
        }
        let input = p.input_type.unwrap_or_default();
        if !p.var_type.type_path.is_empty() || input.is_empty() || input.contains(InputType::ANYTHING) {
            return decl_of_vartype(&p.var_type, input);
        }
        let mut choices = Vec::new();
        if input.contains(InputType::NUM) {
            choices.push(Decl::Num);
        }
        if input.intersects(InputType::TEXT | InputType::MESSAGE | InputType::PASSWORD | InputType::COMMAND_TEXT | InputType::COLOR) {
            choices.push(Decl::Text);
        }
        for (flag, path) in [(InputType::MOB, "/mob"), (InputType::OBJ, "/obj"), (InputType::TURF, "/turf"),
                             (InputType::AREA, "/area"), (InputType::ICON, "/icon"), (InputType::SOUND, "/sound")] {
            if input.contains(flag) {
                choices.push(Decl::Obj(path.into()));
            }
        }
        if input.contains(InputType::FILE) {
            choices.push(Decl::Untyped(Some(InitKind::Res)));
        }
        match choices.len() {
            0 => Decl::Untyped(None),
            1 => choices.pop().unwrap(),
            _ => Decl::OneOf(choices),
        }
    }
}

pub(super) fn field_name<'a>(args: &'a [Expression], formal: &str, index: usize) -> Option<&'a str> {
    for (i, arg) in args.iter().enumerate() {
        let key = match arg {
            Expression::AssignOp { op: AssignOp::Assign, lhs, rhs }
                if matches!(lhs.as_term(), Some(Term::Ident(n)) if n.as_str() == formal)
                    || matches!(lhs.as_term(), Some(Term::String(n)) if n == formal) => rhs.as_ref(),
            Expression::AssignOp { .. } => continue,
            _ if i == index => arg,
            _ => continue,
        };
        // STATE_SET expands to ("field" || TYPE_PROC_REF(...)). The right
        // operand is for compile-time validation only.
        let mut key = key;
        while let Some(Term::Expr(inner)) = key.as_term() { key = inner; }
        if let Expression::BinaryOp { op: BinaryOp::Or, lhs, .. } = key {
            return match lhs.as_term()? {
                Term::String(s) if !s.is_empty() => Some(s.as_str()),
                _ => None,
            };
        }
        return match key.as_term()? {
            Term::String(s) => Some(s.as_str()),
            Term::Call(name, inner) if name.as_str() == "nameof" => super::super::ast::as_ident(inner.first()?),
            _ => None,
        };
    }
    None
}

/// A direct call in a short-circuit or conditional arm sees the tested
/// local in its narrowed domain. Restrict this to the first argument of
/// a call with no computed receiver or earlier argument that can overwrite it.
pub(super) fn guarded_first(cx: &ProcCx<'_, '_>, top: &Expression, call: &Expression, value: &Expression) -> Option<Vec<St>> {
    use super::super::ast::{as_ident, strip_parens};
    let selected = |e: &Expression| std::ptr::eq(strip_parens(e), call);
    let (guard, positive) = match strip_parens(top) {
        Expression::BinaryOp { op: BinaryOp::And, lhs, rhs } if selected(rhs) => (lhs, true),
        Expression::BinaryOp { op: BinaryOp::Or, lhs, rhs } if selected(rhs) => (lhs, false),
        Expression::TernaryOp { cond, if_, .. } if selected(if_) => (cond, true),
        Expression::TernaryOp { cond, else_, .. } if selected(else_) => (cond, false),
        _ => return None,
    };
    let Expression::Base { term, follow } = call else { return None };
    match (&term.elem, &follow[..]) {
        (Term::Call(..), []) => {}
        (Term::Ident(_), [method]) if matches!(method.elem, Follow::Call(..)) => {}
        _ => return None,
    }
    let name = as_ident(value)?;
    let local = cx.locals.get(name)?;
    if local.redeclared { return None; }
    // Compound guards may overwrite a local after checking it. For stable
    // locals, scalar facts survive later calls even when list contents do not.
    let guard = strip_parens(guard);
    let compound = !matches!(guard, Expression::Base { term, .. } if matches!(term.elem, Term::Call(..)));
    if compound && (local.written || local.loop_elem.is_some()) { return None; }
    let mut facts = vec![];
    narrowings(guard, positive, &mut facts);
    if let Some((_, ty)) = facts.iter().find(|(n, _)| n == name) {
        if compound && !matches!(ty, St::Text | St::Num) { return None; }
        return Some(vec![ty.clone()]);
    }
    // A failed scalar test excludes just that alternative. Retain all
    // unknowns and never treat an empty domain as proof.
    narrowings(guard, !positive, &mut facts);
    let (_, excluded) = facts.iter().find(|(n, ty)| n == name && matches!(ty, St::Num | St::Text))?;
    let mut actual = cx.eval(value);
    actual.retain(|ty| ty != excluded);
    (!actual.is_empty()).then_some(actual)
}

/// Keep a successful literal-key list test only for the next read. A
/// scalar literal or a simple receiver can precede that read, but never
/// another statement or a call that could mutate the list through an alias.
pub(super) fn tested_slot<'a>(cond: &'a Expression, block: &'a Block) -> Option<(&'a str, &'a Expression, St)> {
    use super::super::ast::strip_parens;
    fn slot(e: &Expression) -> Option<(&str, &str)> {
        let Expression::Base { term, follow } = strip_parens(e) else { return None };
        let Term::Ident(local) = &term.elem else { return None };
        let [f] = &follow[..] else { return None };
        let Follow::Index(_, idx) = &f.elem else { return None };
        let Term::String(key) = idx.as_term()? else { return None };
        Some((local, key))
    }
    let Term::Call(test, args) = strip_parens(cond).as_term()? else { return None };
    let [checked] = &args[..] else { return None };
    let kind = match test.as_str() {
        "istext" => St::Text,
        "isnum" => St::Num,
        "islist" => St::List(None),
        _ => return None,
    };
    let (name, key) = slot(checked)?;
    let first = match &block.first()?.elem {
        Statement::Var(var) if var.name != name => var.value.as_ref()?,
        Statement::Return(Some(e)) | Statement::Expr(e) => e,
        _ => return None,
    };
    let mut read = strip_parens(first);
    loop {
        if slot(read) == Some((name, key)) {
            return Some((name, read, kind));
        }
        let Expression::Base { term, follow } = read else { return None };
        let args = match (&term.elem, &follow[..]) {
            (Term::Call(_, args), []) => args,
            (Term::Ident(_), [method]) => {
                let Follow::Call(_, _, args) = &method.elem else { return None };
                args
            }
            _ => return None,
        };
        read = strip_parens(args.iter().find(|arg| !matches!(arg.as_term(),
            Some(Term::Int(_) | Term::Float(_) | Term::String(_) | Term::Null)))?);
    }
}

/// This gate has no baseline. Missing annotations and failed call-site
/// proofs are reported separately so the two cannot offset one another.
pub(super) fn check(c: &Census<'_>) -> usize {
    let mut missing = 0usize;
    let mut bad = 0usize;
    let ann = &c.parameter_annotations;
    for t in c.sem.objtree.iter_types() {
        for (name, proc) in &t.get().procs {
            for pv in &proc.value {
                if pv.location.is_builtins() { continue; }
                let Some(file) = c.sem.file_of(pv.location) else { continue };
                if c.skip_file(file) { continue; }
                for p in pv.parameters.iter() {
                    if ann.field_value(p, file).is_some() { continue; }
                    let annotated = ann.decls.get(&p.location).is_some_and(|row| row.contains_key(&p.name));
                    let incomplete = if annotated {
                        ann.incomplete.contains(&(p.location, p.name.clone()))
                    } else {
                        matches!(ann.get(p), Decl::Untyped(None) | Decl::List(None) | Decl::Alist)
                    };
                    if incomplete {
                        eprintln!("{file}:{}: missing parameter contract: {}/{}({})", pv.location.line, type_path(t), name, p.name);
                        missing += 1;
                    }
                }
            }
        }
    }
    for site in &c.sites {
        if site.stage == "argument" && site.verdict != Verdict::Proven {
            eprintln!("{}:{}: call {}: {}", site.file, site.line, site.target, verdict_label(site.verdict));
            bad += 1;
        }
    }
    eprintln!("parameter contracts: {missing} incomplete declarations, {bad} unresolved or incompatible arguments");
    missing + bad
}

pub(super) fn parameters(rows: &RefCell<String>, t: TypeRef<'_>, name: &str, file: &str, line: u32, params: &[Parameter], annotations: &Annotations) {
    let mut rows = rows.borrow_mut();
    let parent = t.parent_type_without_root().map(type_path).unwrap_or_default();
    let path = type_path(t);
    let _ = writeln!(rows, "T\t{path}\t{parent}");
    for (i, param) in params.iter().enumerate() {
        let default = match param.default.as_ref().and_then(Expression::as_term) {
            Some(Term::String(_)) => "Text",
            Some(Term::Int(_) | Term::Float(_)) => "Num",
            Some(Term::Null) => "Null",
            _ if param.default.is_some() => "Other",
            _ => "",
        };
        let decl = if let Some((key, _, owner)) = annotations.field_value(param, file) { format!("Field({owner},{key})") } else { format!("{:?}", annotations.get(param)) };
        let _ = writeln!(rows, "P\t{file}\t{line}\t{}\t{path}\t{name}\t{i}\t{decl}\t{default}\t{}\t{}", param.name, param.location.line, param.location.column);
    }
}

fn element_domain(kinds: &[St]) -> Option<Decl> {
    let mut choices = Vec::new();
    for kind in kinds {
        let ty = match kind {
            St::Null => continue,
            St::Obj(path) | St::New(path) => Decl::Obj(path.clone()),
            St::Num => Decl::Num,
            St::Text => Decl::Text,
            St::Res => Decl::Untyped(Some(InitKind::Res)),
            St::Path => Decl::Untyped(Some(InitKind::Path)),
            St::Proc => Decl::Obj("/proc".into()),
            St::List(ty) => Decl::List(ty.clone()),
            _ => return None,
        };
        if !choices.contains(&ty) { choices.push(ty); }
    }
    match choices.len() {
        0 => None,
        1 => choices.pop(),
        _ => Some(Decl::OneOf(choices)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn short_circuit_evidence_is_scoped_to_the_guarded_call() {
        use crate::tree::{SourceFile, Tree};
        let file = "code/guards.dm";
        let source = concat!(
            "/proc/inspect(list/items /*: list(T) */) as num\n    return 1\n",
            "/proc/check(value, other)\n",
            "    var/a = islist(value) && inspect(value)\n",
            "    var/b = !islist(value) || inspect(value)\n",
            "    var/c = islist(value) || inspect(value)\n",
            "    var/d = islist(value) && inspect(other)\n",
            "    return inspect(value)\n",
            "/proc/consume(x as text) as num\n    return 1\n",
            "/proc/choose(x as num|text, y as num|text)\n",
            "    var/a = isnum(x) ? x : consume(x)\n",
            "    var/b = isnum(x) ? x : consume(y)\n",
            "    return istext(x) ? consume(x) : consume(x)\n",
            "/proc/pair(x as num)\n",
            "    var/a = (consume(x)) + consume(x)\n",
            "/datum/proc/show(x as text) as num\n    return 1\n",
            "/proc/safe(datum/d, x as num|text)\n",
            "    return istext(x) && (x in d.vars) ? d.show(x) : 0\n",
            "/proc/unsafe(datum/d, x as num|text)\n",
            "    return istext(x) && (x = 1) ? d.show(x) : 0\n",
        );
        let root = tempfile::tempdir().unwrap();
        let path = root.path().join(file);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, source).unwrap();
        let tree = Tree::from_files(vec![SourceFile::from_text(file, source)]);
        let sem = Sem::build(root.path(), &tree).unwrap();
        let mut c = Census::new(&sem, true, false);
        c.run_passes();
        let calls = c.sites.iter().filter(|s| s.stage == "argument" && s.target.ends_with("/inspect(items)"))
            .map(|s| (s.line, s.verdict == Verdict::Proven)).collect::<BTreeMap<_, _>>();
        assert_eq!(calls, BTreeMap::from([(4, true), (5, true), (6, false), (7, false), (8, false)]));
        let mut branches = c.sites.iter().filter(|s| s.stage == "argument" && s.target.ends_with("/consume(x)"))
            .map(|s| (s.line, s.verdict == Verdict::Proven)).collect::<Vec<_>>();
        branches.sort_unstable();
        // Each initializer and parenthesized expression is walked once,
        // even when two distinct failures occur on the very same line.
        assert_eq!(branches, [(12, true), (13, false), (14, false), (14, true), (16, false), (16, false)]);
        let methods = c.sites.iter().filter(|s| s.stage == "argument" && s.target.ends_with("/show(x)"))
            .map(|s| (s.line, s.verdict == Verdict::Proven)).collect::<BTreeMap<_, _>>();
        assert_eq!(methods, BTreeMap::from([(20, true), (22, false)]));
    }

    #[test]
    fn exiting_type_tests_exclude_only_stable_values_in_the_same_scope() {
        use crate::tree::{SourceFile, Tree};
        let file = "code/exclusions.dm";
        let source = r#"
/proc/consume(x as text) as num
    return 1
/proc/check(x /*: /datum|/client|text */, flag as num)
    if(flag)
        if(istype(x, /datum))
            return 0
        if(istype(x, /client))
            return 0
        consume(x)
    consume(x)
/proc/change(x /*: /datum|text */, datum/replacement)
    if(istype(x, /datum))
        return 0
    x = replacement
    consume(x)
"#;
        let root = tempfile::tempdir().unwrap();
        let path = root.path().join(file);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, source).unwrap();
        let tree = Tree::from_files(vec![SourceFile::from_text(file, source)]);
        let sem = Sem::build(root.path(), &tree).unwrap();
        let mut c = Census::new(&sem, true, false);
        c.run_passes();
        let calls = c.sites.iter().filter(|s| s.stage == "argument" && s.target.ends_with("/consume(x)"))
            .map(|s| (s.line, s.verdict == Verdict::Proven)).collect::<BTreeMap<_, _>>();
        assert_eq!(calls, BTreeMap::from([(10, true), (11, false), (16, false)]));
    }

    #[test]
    fn list_test_evidence_expires_before_another_statement_or_argument() {
        use crate::tree::{SourceFile, Tree};
        let file = "code/slots.dm";
        let source = r#"
/proc/consume(x as text) as num
    return 1
/proc/use(list/L, list/M)
    if(istext(L["a"]))
        var/ok = consume(L["a"])
    if(istext(L["a"]))
        var/wrong_key = consume(L["b"])
    if(istext(L["a"]))
        var/wrong_receiver = consume(M["a"])
    if(istext(L["a"]))
        L["a"] = 42
        var/changed = consume(L["a"])
    if(isnum(L["a"]))
        return consume(L["a"])
/datum/probe/proc/check_slot(label as text, x as text) as num
    return 1
/datum/probe/proc/run(list/L)
    if(istext(L["a"]))
        var/label = L["a"]
        consume(label)
    if(istext(L["a"]))
        src.check_slot("slot", L["a"])
    if(istext(L["a"]))
        src.check_slot(mutate(L), L["a"])

"#;
        let root = tempfile::tempdir().unwrap();
        let path = root.path().join(file);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, source).unwrap();
        let tree = Tree::from_files(vec![SourceFile::from_text(file, source)]);
        let sem = Sem::build(root.path(), &tree).unwrap();
        let mut c = Census::new(&sem, true, false);
        c.run_passes();
        let calls = c.sites.iter().filter(|s| s.stage == "argument" && s.target.ends_with("/consume(x)"))
            .map(|s| (s.line, s.verdict == Verdict::Proven)).collect::<BTreeMap<_, _>>();
        assert_eq!(calls, BTreeMap::from([(6, true), (8, false), (10, false), (13, false), (15, false), (21, true)]));
        let methods = c.sites.iter().filter(|s| s.stage == "argument" && s.target.ends_with("/check_slot(x)"))
            .map(|s| (s.line, s.verdict == Verdict::Proven)).collect::<BTreeMap<_, _>>();
        assert_eq!(methods, BTreeMap::from([(23, true), (25, false)]));
    }

    #[test]
    fn generated_setter_uses_scalar_write_kind_only_for_bare_values() {
        use crate::tree::{SourceFile, Tree};
        let source = concat!(
            "/datum/example/var/score = 0\n",
            "/datum/example/var/label = \"\"\n",
            "/datum/example/var/items = list()\n",
            "/datum/example/var/other\n",
            "/datum/example/proc/set_score(value)\n\tscore = value\n",
            "/datum/example/proc/set_label(value as num)\n\tlabel = value\n",
            "/datum/example/proc/set_items(value)\n\titems = value\n",
            "/datum/example/proc/set_other(value)\n\tother = value\n",
        );
        let root = tempfile::tempdir().unwrap();
        let path = root.path().join(TRACKED_SETTERS);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, source).unwrap();
        let tree = Tree::from_files(vec![SourceFile::from_text(TRACKED_SETTERS, source)]);
        let sem = Sem::build(root.path(), &tree).unwrap();
        let mut c = Census::new(&sem, true, false);
        c.run_passes();
        let owner = sem.ty("/datum/example").unwrap();
        let formal = |name| c.parameter_annotations.get(&owner.get_proc(name).unwrap().get().parameters[0]);
        assert_eq!(formal("set_score"), Decl::Untyped(Some(InitKind::Num)));
        assert_eq!(formal("set_label"), Decl::Num);
        assert_eq!(formal("set_items"), Decl::Untyped(None));
        assert_eq!(formal("set_other"), Decl::Untyped(None));
    }
    #[test]
    fn generic_domains_preserve_mixed_types_and_reject_unknowns() {
        assert_eq!(element_domain(&[St::Num, St::Text, St::Null]), Some(Decl::OneOf(vec![Decl::Num, Decl::Text])));
        assert_eq!(element_domain(&[St::Num, St::Unk(Reason::Other)]), None);
        assert_eq!(element_domain(&[St::Null]), None);
        let placeholder = schema("list(T)").unwrap();
        assert!(field_contracts::complete(&placeholder));
        assert!(schema("list(Unknown)").is_none());
    }

    #[test]
    fn omitted_arguments_keep_their_positions() {
        let context = Default::default();
        let lexer = dreammaker::lexer::Lexer::new(&context, Default::default(), b"f(, 2, , 4,)");
        let expr = dreammaker::parser::parse_expression(&context, Default::default(), lexer).unwrap();
        let Some(Term::Call(_, args)) = expr.as_term() else { panic!("expected a call") };
        assert_eq!(args.len(), 4);
        assert!(matches!(args[0].as_term(), Some(Term::Null)));
        assert!(matches!(args[1].as_term(), Some(Term::Int(2))));
        assert!(matches!(args[2].as_term(), Some(Term::Null)));
        assert!(matches!(args[3].as_term(), Some(Term::Int(4))));
    }

    #[test]
    fn named_contracts_are_distinct() {
        let sig = "/proc/use_type(turf/N /*: path /turf */, D, some_D /*: num|text */)";
        assert_eq!(inline_decl(sig, "N"), Some(Decl::Untyped(Some(InitKind::Path))));
        assert_eq!(inline_decl(sig, "D"), None);
        assert_eq!(inline_decl(sig, "some_D"), Some(Decl::OneOf(vec![Decl::Num, Decl::Text])));
    }
}

pub(super) fn call(cx: &ProcCx<'_, '_>, rows: &RefCell<String>, file: &str, line: u32, param: &Parameter, actual: &[St], source: &str, at: u32, arg: &Expression) {
    if actual.iter().any(|v| matches!(v, St::List(_))) {
        let mut elems = field_contracts::Elements::default();
        elems.direct(cx, arg);
        if let Some(schema) = elems.candidate(matches!(cx.c.parameter_annotations.get(param), Decl::Alist)) {
            let _ = writeln!(rows.borrow_mut(), "E\t{file}\t{line}\t{}\t{schema}\t{source}\t{at}", param.name);
        }
    }
    let ident = match arg.as_term() {
        Some(Term::Ident(n)) => n.as_str(),
        _ => "",
    };
    let _ = writeln!(rows.borrow_mut(), "C\t{file}\t{line}\t{}\t{actual:?}\t{source}\t{at}\t{ident}", param.name);
}
