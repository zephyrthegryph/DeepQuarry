//! Narrow an entry payload only inside a branch that selects its constructor.
//! The discriminator comes from the literal entry kind, or the binding's
//! bind_kind declaration. Values come from the actual constructor parameters.
use super::*;
use crate::sem::ast::{as_call, as_ident, strip_parens, walk_block};
use crate::sem::field_annotation::{Alt, Ty};
use dreammaker::ast::Case;

#[derive(Default)]
pub(super) struct EntryArgs(BTreeMap<dreammaker::Location, Ty>);

type Fields = BTreeMap<String, Ty>;
type Producers = HashMap<String, Option<Fields>>;

fn member(e: &Expression) -> Option<(&str, &str, dreammaker::Location)> {
    let Expression::Base { term, follow } = strip_parens(e) else {
        return None;
    };
    let Term::Ident(n) = &term.elem else {
        return None;
    };
    let [f] = &follow[..] else { return None };
    let Follow::Field(PropertyAccessKind::Dot, field) = &f.elem else {
        return None;
    };
    Some((n, field, term.location))
}

/// A literal index cannot change the entry or call another procedure.
/// Keep projected reads separate from aliases of the entire payload.
fn indexed_arg(e: &Expression) -> Option<(&str, dreammaker::Location)> {
    let Expression::Base { term, follow } = strip_parens(e) else { return None };
    let Term::Ident(name) = &term.elem else { return None };
    let [field, slot] = &follow[..] else { return None };
    if !matches!(&field.elem, Follow::Field(PropertyAccessKind::Dot, member) if member == "args")
        || !matches!(&slot.elem, Follow::Index(_, key) if literal(key).is_some()) {
        return None;
    }
    Some((name, term.location))
}

fn direct_arg(st: &Statement) -> Option<(&str, dreammaker::Location)> {
    match st {
        Statement::Var(v) => indexed_arg(v.value.as_ref()?),
        Statement::Return(Some(result)) => indexed_arg(result),
        _ => None,
    }
}

fn literal(e: &Expression) -> Option<&str> {
    match strip_parens(e).as_term()? {
        Term::String(s) => Some(s),
        _ => None,
    }
}

fn tag(receiver: &str, e: &Expression) -> Option<String> {
    let (name, field, _) = member(e)?;
    (receiver == name && matches!(field, "kind" | "bind_kind")).then(|| field.into())
}

fn choices(receiver: &str, e: &Expression, yes: bool) -> Option<Vec<String>> {
    let Expression::BinaryOp { op, lhs, rhs } = strip_parens(e) else {
        return None;
    };
    if matches!((op, yes), (BinaryOp::Or, true) | (BinaryOp::And, false)) {
        let mut a = choices(receiver, lhs, yes)?;
        a.extend(choices(receiver, rhs, yes)?);
        return Some(a);
    }
    if !matches!((op, yes), (BinaryOp::Eq, true) | (BinaryOp::NotEq, false)) {
        return None;
    }
    Some(vec![format!("{}:{}", tag(receiver, lhs)?, literal(rhs)?)])
}

/// A missing named slot reads null. A present slot whose value could
/// not be resolved (empty Ty) invalidates just that key across producers.
fn common(a: &mut Fields, b: &Fields) {
    for (key, ty) in b {
        a.entry(key.clone())
            .and_modify(|old| {
                if old.0.is_empty() || ty.0.is_empty() {
                    old.0.clear();
                    return;
                }
                for alt in &ty.0 {
                    if !old.0.contains(alt) {
                        old.0.push(alt.clone());
                    }
                }
            })
            .or_insert_with(|| ty.clone());
    }
}

fn union(types: impl IntoIterator<Item = Option<Ty>>) -> Option<Ty> {
    let mut values = Vec::new();
    for ty in types {
        for alt in ty?.0 {
            if !values.contains(&alt) {
                values.push(alt)
            }
        }
    }
    (!values.is_empty()).then_some(Ty(values))
}

fn primitive(d: &Decl) -> Option<Ty> {
    Some(Ty(vec![match d {
        Decl::Num => Alt::Num,
        Decl::Text => Alt::Text,
        Decl::Obj(t) => Alt::Obj(t.clone()),
        Decl::Untyped(Some(InitKind::Path)) => Alt::Path(None),
        Decl::OneOf(alts) => return union(alts.iter().map(primitive)),
        _ => return None,
    }]))
}

/// A parameter-preserving wrapper may also return a literal list containing
/// that parameter. Substitute actual types into those returns. Decline
/// routines with local writes or a non-literal return expression.
fn expression_type(e: &Expression, vars: &Fields) -> Option<Ty> {
    Some(Ty(vec![match strip_parens(e).as_term()? {
        Term::Ident(n) => return vars.get(n).cloned(),
        Term::Int(_) | Term::Float(_) => Alt::Num,
        Term::String(_) => Alt::Text,
        Term::Null => Alt::Null,
        Term::List(items) => Alt::List(
            Some(Box::new(union(
                items.iter().map(|x| expression_type(x, vars)),
            )?)),
            None,
        ),
        _ => return None,
    }]))
}

fn wrapper(c: &Census<'_>, e: &Expression, vars: &Fields) -> Option<Ty> {
    let (name, args) = as_call(e)?;
    let root = c.sem.objtree.root();
    let declaration = root.get_proc_declaration(name)?;
    if !matches!(
        c.result_params.get(&declaration.location),
        Some(annotate_returns::Projection::Param(_))
    ) {
        return None;
    }
    let proc = root.get_proc(name)?;
    let pv = proc.get();
    if pv.parameters.len() != args.len() {
        return None;
    }
    let mut mapped = Fields::new();
    for (p, arg) in pv.parameters.iter().zip(args) {
        mapped.insert(p.name.clone(), expression_type(arg, vars)?);
    }
    fn returns(b: &Block, env: &Fields, out: &mut Vec<Option<Ty>>) -> Option<()> {
        for st in b.iter() {
            match &st.elem {
                Statement::If {
                    arms,
                    else_arm: None,
                } => {
                    for (cond, b) in arms {
                        let ("isnull", [check]) = as_call(&cond.elem)? else {
                            return None;
                        };
                        as_ident(check)?;
                        returns(b, env, out)?;
                    }
                }
                Statement::Return(Some(e)) => out.push(expression_type(e, env)),
                _ => return None,
            }
        }
        Some(())
    }
    let block = pv.code.as_ref()?;
    if !matches!(block.last()?.elem, Statement::Return(Some(_))) {
        return None;
    }
    let mut out = Vec::new();
    returns(block, &mapped, &mut out)?;
    union(out)
}

fn producer(
    c: &Census<'_>,
    params: &[Parameter],
    block: &Block,
    source: &Expression,
) -> Option<Fields> {
    let named = as_ident(source);
    let payload = if let Some(n) = named {
        block.iter().find_map(|st| match &st.elem {
            Statement::Var(v) if v.name == n => v.value.as_ref(),
            _ => None,
        })?
    } else {
        source
    };
    let Term::List(items) = strip_parens(payload).as_term()? else {
        return None;
    };
    let mut vars = Fields::new();
    for p in params {
        if let Some(mut ty) = c
            .parameter_annotations
            .contracts
            .get(&(p.location, p.name.clone()))
            .cloned()
            .or_else(|| primitive(&c.parameter_annotations.get(p)))
        {
            if !ty.nullable() {
                ty.0.push(Alt::Null);
            }
            vars.insert(p.name.clone(), ty);
        }
    }
    let mut assignments = Vec::new();
    for st in block.iter() {
        let Statement::Expr(e) = &st.elem else {
            continue;
        };
        let Expression::AssignOp {
            lhs,
            rhs,
            op: AssignOp::Assign,
        } = e
        else {
            continue;
        };
        let Some(n) = as_ident(lhs) else { continue };
        if vars.contains_key(n) {
            let ty = wrapper(c, rhs, &vars);
            if let Some(ty) = ty {
                vars.insert(n.into(), ty);
                assignments.push(e);
            }
        }
    }
    let mut fields = Fields::new();
    let mut names = HashSet::new();
    for item in items {
        let Expression::AssignOp { lhs, rhs, .. } = item else {
            return None;
        };
        let key = literal(lhs).or_else(|| as_ident(lhs))?;
        if !names.insert(key) {
            return None;
        }
        let mut ty = expression_type(rhs, &vars).unwrap_or_else(|| Ty(Vec::new()));
        if !ty.0.is_empty() && !ty.nullable() {
            ty.0.push(Alt::Null)
        }
        fields.insert(key.into(), ty);
    }
    // A constructor may accumulate optional keys in a local. A subsequent
    // write to one of the initial keys invalidates evidence for that key.
    let mut opaque = false;
    let mut rebound = HashSet::new();
    walk_block(block, &mut |expr, _| {
        if let Expression::AssignOp { lhs, .. } = expr {
            if let Some(n) = as_ident(lhs) {
                if named == Some(n) {
                    opaque = true
                } else if params.iter().any(|p| p.name == n)
                    && !assignments.iter().any(|item| std::ptr::eq(*item, expr))
                {
                    rebound.insert(n.to_owned());
                }
            } else if let Expression::Base { term, follow } = lhs.as_ref() {
                if matches!(&term.elem,Term::Ident(n) if Some(n.as_str())==named) {
                    if let [f] = &follow[..] {
                        if let Follow::Index(_, k) = &f.elem {
                            if let Some(key) = literal(k) {
                                fields.insert(key.to_owned(), Ty(Vec::new()));
                                return;
                            }
                        }
                    }
                    opaque = true;
                }
            }
        }
    });
    if opaque {
        return None;
    }
    if !rebound.is_empty() {
        // Rebuilding one argument (e.g. starts = list() in owns_many)
        // leaves unrelated constructor arguments intact. A wrapper might
        // depend on a rebuilt parameter, so do not substitute through it.
        if !assignments.is_empty() {
            return None;
        }
        vars.retain(|n, _| !rebound.contains(n));
        for item in items {
            let Expression::AssignOp { lhs, rhs, .. } = item else { return None };
            if expression_type(rhs, &vars).is_none() {
                let key = literal(lhs).or_else(|| as_ident(lhs))?;
                fields.insert(key.into(), Ty(Vec::new()));
            }
        }
    }
    Some(fields)
}

/// The exact set of kinds entering a direct call in a branch or after
/// an exiting guard. Do not propagate through reassignment or an opaque call.
fn guarded_call(
    block: &Block,
    site: &Expression,
    receiver: &str,
    mut active: Option<Vec<String>>,
) -> Option<Vec<String>> {
    for st in block.iter() {
        match &st.elem {
            Statement::Var(v) => {
                if v.value.as_ref().is_some_and(|rhs| std::ptr::eq(rhs, site)) {
                    return active;
                }
                if v.name == receiver {
                    active = None;
                }
            }
            Statement::If { arms, else_arm } => {
                for (cond, b) in arms {
                    if let Some(rows) =
                        guarded_call(b, site, receiver, choices(receiver, &cond.elem, true))
                    {
                        return Some(rows);
                    }
                }
                if let ([(cond, b)], None) = (&arms[..], else_arm) {
                    if exits(b) {
                        if let Some(k) = choices(receiver, &cond.elem, false) {
                            active = Some(k);
                            continue;
                        }
                        if let Some(except) = choices(receiver, &cond.elem, true) {
                            if let Some(old) = active.as_mut() {
                                old.retain(|k| !except.contains(k));
                            }
                            continue;
                        }
                    }
                }
                active = None;
            }
            other => {
                for b in crate::sem::ast::stmt_blocks(other) {
                    if let Some(rows) = guarded_call(b, site, receiver, None) {
                        return Some(rows);
                    }
                }
                active = None;
            }
        }
    }
    None
}

struct Forward {
    position: usize,
    location: dreammaker::Location,
    incoming: Option<Vec<String>>,
}

impl EntryArgs {
    pub(super) fn at(&self, location: dreammaker::Location) -> Option<&Ty> {
        self.0.get(&location)
    }

    pub(super) fn gather<'s>(c: &Census<'s>, work: &[(TypeRef<'s>, String, usize)]) -> Self {
        let mut out = Self::default();
        let Some(base) = c.list_schemas.get(&("/datum/entry".into(), "args".into())) else {
            return out;
        };
        let mut sources = Producers::new();
        let mut forwarded = HashMap::new();
        for (owner, name, i) in work {
            if !owner.is_root() || owner.get().procs[name].value.len() != 1 {
                continue;
            }
            let pv = &owner.get().procs[name].value[*i];
            let Some(block) = &*pv.code else { continue };
            for st in block.iter() {
                let Statement::Var(v) = &st.elem else {
                    continue;
                };
                let Some((receiver, "args", location)) = v.value.as_ref().and_then(member) else {
                    continue;
                };
                let Some(position) = pv.parameters.iter().position(|p| {
                    p.name == receiver
                        && c.parameter_annotations.get(p) == Decl::Obj("/datum/entry".into())
                }) else {
                    continue;
                };
                // A reassignment, including a change of tag or payload, means
                // the visible receiver need no longer be the caller's entry.
                let mut modified = false;
                walk_block(block, &mut |e, _| {
                    if let Expression::AssignOp { lhs, .. } = e {
                        if as_ident(lhs) == Some(receiver)
                            || member(lhs).is_some_and(|(n, _, _)| n == receiver)
                        {
                            modified = true;
                        }
                    }
                });
                if !modified {
                    forwarded.insert(
                        name.clone(),
                        Forward {
                            position,
                            location,
                            incoming: Some(vec![]),
                        },
                    );
                }
            }
        }
        let mut readers = vec![];
        for (owner, name, i) in work {
            let pv = &owner.get().procs[name].value[*i];
            let Some(block) = &*pv.code else { continue };
            let mut reads = false;
            walk_block(block, &mut |e, _| {
                if member(e).is_some_and(|(_, k, _)| k == "args") || indexed_arg(e).is_some() {
                    reads = true
                }
                let Some((proc, args)) = as_call(e) else {
                    return;
                };
                if let Some(f) = forwarded.get_mut(proc) {
                    let tags = args
                        .get(f.position)
                        .and_then(as_ident)
                        .and_then(|n| guarded_call(block, e, n, None));
                    if let (Some(rows), Some(tags)) = (f.incoming.as_mut(), tags) {
                        rows.extend(tags);
                    } else {
                        f.incoming = None;
                    }
                }
                let (tag, source) = match (proc, args) {
                    ("entry_make", [kind, _, payload, ..]) => {
                        let Some(kind) = literal(kind) else { return };
                        // An entry engine merges matching declarations by copying
                        // the old keys, then replacing them with non-null changes.
                        // This contributes no new values to the kind's domain.
                        if name == "merge"
                            && type_path(*owner).starts_with("/datum/entry_engine/")
                            && owner
                                .get()
                                .vars
                                .get("kind")
                                .and_then(|v| v.value.expression.as_ref())
                                .and_then(literal)
                                == Some(kind)
                            && matches!(as_call(payload),Some(("entry_merge_args",[old,changes])) if as_ident(old)==Some("old")&&as_ident(changes)==Some("changes"))
                            && c.sem
                                .objtree
                                .root()
                                .get_proc_declaration("entry_merge_args")
                                .and_then(|p| c.sem.file_of(p.location))
                                == Some("code/library/loot/loot_entries.dm")
                        {
                            return;
                        }
                        (format!("kind:{kind}"), payload)
                    }
                    ("part_make", [kind, payload, ..]) => {
                        let Some(Term::Prefab(p)) = kind.as_term() else {
                            return;
                        };
                        let Some(t) = prefab_abs(p).and_then(|s| c.sem.ty(&s)) else {
                            return;
                        };
                        let tag = t
                            .get()
                            .vars
                            .get("bind_kind")
                            .and_then(|v| v.value.expression.as_ref())
                            .and_then(literal)
                            .map(|kind| format!("bind_kind:{kind}"))
                            .unwrap_or_else(|| format!("part:{}", type_path(t)));
                        (tag, payload)
                    }
                    _ => return,
                };
                let fields = producer(c, &pv.parameters, block, source);
                sources
                    .entry(tag)
                    .and_modify(|old| {
                        if let (Some(a), Some(b)) = (old.as_mut(), fields.as_ref()) {
                            common(a, b)
                        } else {
                            *old = None
                        }
                    })
                    .or_insert(fields);
            });
            if reads {
                readers.push((block, *owner, pv, name))
            }
        }
        for f in forwarded.into_values() {
            if let Some(kinds) = f.incoming {
                out.specialize(f.location, &kinds, &sources, base)
            }
        }
        for (block, owner, pv, name) in readers {
            let path = type_path(owner);
            if path.starts_with("/datum/entry/part/") {
                let kind = format!("part:{path}");
                let nested = format!("{kind}/");
                if !sources.keys().any(|child| child.starts_with(&nested)) {
                    out.arm(block, &sources, base, |n| {
                        (n == "src").then(|| vec![kind.clone()])
                    });
                }
            }
            // static_built_of selects both the engine and the centry by
            // the same kind. Follow only an unmodified alias of C.item.
            if path.starts_with("/datum/entry_engine/") && name == "static_build" {
                if let (Some(kind), Some(centry)) = (
                    owner
                        .get()
                        .vars
                        .get("kind")
                        .and_then(|v| v.value.expression.as_ref())
                        .and_then(literal),
                    pv.parameters.get(1),
                ) {
                    let mut entries = HashSet::new();
                    for st in block.iter() {
                        match &st.elem {
                            Statement::Var(v) => match v.value.as_ref().and_then(member) {
                                Some((n, "item", _)) if n == centry.name => {
                                    entries.insert(v.name.as_str());
                                }
                                Some((n, "args", loc)) if entries.contains(n) => {
                                    out.specialize(loc, &[format!("kind:{kind}")], &sources, base);
                                }
                                _ => {}
                            },
                            Statement::If {
                                arms,
                                else_arm: None,
                            } if arms.iter().all(|(_, b)| exits(b)) => {}
                            _ => break,
                        }
                    }
                }
            }
            out.scan(block, &sources, base)
        }
        out
    }

    fn scan(&mut self, block: &Block, sources: &Producers, base: &Ty) {
        for (idx, st) in block.iter().enumerate() {
            if let Some((receiver, location)) = direct_arg(&st.elem) {
                if let Some(Statement::If { arms, else_arm: None }) = block[..idx].last().map(|s| &s.elem) {
                    if let [(cond, body)] = &arms[..] {
                        if exits(body) {
                            if let Some(tags) = choices(receiver, &cond.elem, false) {
                                self.specialize(location, &tags, sources, base);
                            }
                        }
                    }
                }
            }
            if let Statement::Var(v) = &st.elem {
                if let Some((receiver, "args", location)) = v.value.as_ref().and_then(member) {
                    for prev in block[..idx].iter().rev() {
                        match &prev.elem {
                            Statement::If {
                                arms,
                                else_arm: None,
                            } if arms.len() == 1 && exits(&arms[0].1) => {
                                if let Some(tags) = choices(receiver, &arms[0].0.elem, false) {
                                    self.specialize(location, &tags, sources, base);
                                    break;
                                }
                            }
                            Statement::Var(decl) if decl.name != receiver => {}
                            _ => break,
                        }
                    }
                }
            }
            match &st.elem {
                Statement::If { arms, .. } => {
                    for (cond, b) in arms {
                        self.arm(b, sources, base, |n| choices(n, &cond.elem, true));
                    }
                }
                Statement::Switch { input, cases, .. } => {
                    for (cases, b) in cases.iter() {
                        self.arm(b, sources, base, |n| {
                            let field = tag(n, input)?;
                            cases
                                .elem
                                .iter()
                                .map(|case| {
                                    let Case::Exact(e) = case else { return None };
                                    Some(format!("{field}:{}", literal(e)?))
                                })
                                .collect()
                        });
                    }
                }
                _ => {}
            }
            for b in crate::sem::ast::stmt_blocks(&st.elem) {
                self.scan(b, sources, base)
            }
        }
    }

    fn arm(
        &mut self,
        b: &Block,
        sources: &Producers,
        base: &Ty,
        tags: impl Fn(&str) -> Option<Vec<String>>,
    ) {
        if let Some((receiver, location)) = b.first().and_then(|s| direct_arg(&s.elem)) {
            if let Some(kinds) = tags(receiver) {
                self.specialize(location, &kinds, sources, base);
            }
        }
        for st in b.iter() {
            let Statement::Var(v) = &st.elem else { break };
            let Some((receiver, "args", location)) = v.value.as_ref().and_then(member) else {
                continue;
            };
            let Some(kinds) = tags(receiver) else {
                continue;
            };
            self.specialize(location, &kinds, sources, base);
        }
    }
    fn specialize(
        &mut self,
        location: dreammaker::Location,
        kinds: &[String],
        sources: &Producers,
        base: &Ty,
    ) {
        let Some(fields) = kinds
            .iter()
            .map(|key| sources.get(key)?.clone())
            .collect::<Option<Vec<_>>>()
        else {
            return;
        };
        let Some(narrow) = fields.into_iter().reduce(|mut a, b| {
            common(&mut a, &b);
            a
        }) else {
            return;
        };
        let mut ty = base.clone();
        let [Alt::Record(fields)] = ty.0.as_mut_slice() else {
            return;
        };
        for (key, schema) in narrow {
            if schema.0.is_empty() {
                continue;
            }
            fields.retain(|(k, _)| k != &key);
            fields.insert(0, (key, schema));
        }
        self.0.insert(location, ty);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tree::{SourceFile, Tree};

    #[test]
    fn dispatch_uses_matching_producers_only() {
        let file = "code/engine/declare/entries.dm";
        let source = r#"
/datum/entry
    var/kind as text
    var/list/args //: record(extra = num|null, * = json|path)
/datum/entry/part/bind
    var/bind_kind as text
/datum/entry/part/bind/item
    bind_kind = "item"
/proc/entry_make(kind as text, key as text, list/args)
    return null
/proc/part_make(part_type, list/args)
    return null
/proc/make_item(item_type /*: path */)
    return part_make(/datum/entry/part/bind/item, list("item" = item_type))
/proc/make_a(title as text)
    var/list/named = list("label" = title)
    return entry_make("a", null, named)
/proc/make_b(count as num)
    return entry_make("b", null, list("label" = count))
/proc/wrap(condition as text, extra as text) /*returns: param(condition)|list(text|list(text))*/
    if(isnull(extra))
        return condition
    return list(condition, list(extra))
/proc/make_wrapped(condition as text, extra as text)
    condition = wrap(condition, extra)
    return entry_make("wrapped", null, list("test" = condition))
/proc/consume(datum/entry/E, datum/entry/part/bind/B)
    if(B.bind_kind == "item")
        var/list/item = B.args
    if(E.kind == "a" || E.kind == "b")
        var/list/both = E.args
    if(E.kind == "a")
        var/list/wrong = B.args
    switch(E.kind)
        if("a")
            var/list/named = E.args
    if(E.kind == "wrapped")
        var/list/wrapped = E.args
    var/list/other = E.args
    if(E.kind != "b")
        return
    var/selected = read_b(E)
/proc/read_b(datum/entry/E)
    var/list/payload = E.args
    return payload["label"]
/proc/direct(datum/entry/E)
    if(E.kind == "a")
        return E.args["label"]
    if(E.kind != "b")
        return
    var/item = E.args["label"]
/proc/wrong(datum/entry/E, datum/entry/F)
    if(E.kind == "a")
        return F.args["label"]
    if(E.kind != "a")
        return
    E = F
    return E.args["label"]
/proc/make_changed(title as text, count as num)
    if(count)
        count = list()
    return entry_make("changed", null, list("title" = title, "count" = count, "nested" = list(count)))
/proc/read_changed(datum/entry/E)
    if(E.kind == "changed")
        var/list/local = E.args
"#;
        let root = tempfile::tempdir().unwrap();
        let path = root.path().join(file);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, source).unwrap();
        let tree = Tree::from_files(vec![SourceFile::from_text(file, source)]);
        let sem = Sem::build(root.path(), &tree).unwrap();
        let mut c = Census::new(&sem, true, false);
        c.run_passes();
        let rows = c
            .entry_args
            .0
            .values()
            .map(|ty| {
                let [Alt::Record(fields)] = ty.0.as_slice() else {
                    panic!("missing record")
                };
                fields[0].clone()
            })
            .collect::<Vec<_>>();
        assert_eq!(rows.len(), 8, "{rows:?}");
        assert_eq!(rows[0].1.non_null(), vec![&Alt::Path(None)]);
        assert_eq!(rows[1].1.non_null(), vec![&Alt::Text, &Alt::Num]);
        assert_eq!(rows[2].1.non_null(), vec![&Alt::Text]);
        assert_eq!(rows[3].0, "test");
        assert!(matches!(
            &rows[3].1.non_null()[..],
            [Alt::Text, Alt::List(Some(_), None)]
        ));
        assert_eq!(rows[4].1.non_null(), vec![&Alt::Num]);
        assert_eq!(rows[5].1.non_null(), vec![&Alt::Text]);
        assert_eq!(rows[6].1.non_null(), vec![&Alt::Num]);
        assert_eq!(rows[7].0, "title");
        assert_eq!(rows[7].1.non_null(), vec![&Alt::Text]);
        let [Alt::Record(fields)] = c.entry_args.0.values().last().unwrap().0.as_slice() else { unreachable!() };
        assert!(!fields.iter().any(|(key, _)| matches!(key.as_str(), "count" | "nested")));
    }
}
