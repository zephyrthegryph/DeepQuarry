//! Return-flow proofs for instance(path) contracts. A local may forward a
//! dependent constructor without losing its type argument.
use super::annotate_returns::Projection;
use super::*;
use crate::sem::ast::{as_call, as_ident, strip_parens, walk_block};

fn ident(e: &Expression, name: &str) -> bool {
    as_ident(strip_parens(e)) == Some(name)
}

fn field(e: &Expression, name: &str, key: &str) -> bool {
    matches!(strip_parens(e), Expression::Base{term,follow}
        if matches!(&term.elem,Term::Ident(n) if n == name)
            && matches!(&follow[..],[f] if matches!(&f.elem,Follow::Field(PropertyAccessKind::Dot,k) if k == key)))
}

/// Check both rebinding and escaping addresses. Field writes on a datum
/// preserve its identity, but a read through >> can replace the local.
fn stores<'a>(body: &'a Block, name: &str) -> Option<Vec<&'a Expression>> {
    let mut writes = Some(Vec::new());
    walk_block(body, &mut |e, _| match e {
        Expression::AssignOp { lhs, op, rhs } if ident(lhs, name) => {
            if *op == AssignOp::Assign {
                if let Some(w) = &mut writes {
                    w.push(&**rhs);
                }
            } else {
                writes = None;
            }
        }
        Expression::BinaryOp {
            op: BinaryOp::RShift,
            rhs,
            ..
        } if ident(rhs, name) => writes = None,
        Expression::Base { term, follow }
            if matches!(&term.elem, Term::Ident(n) if n == name)
                && matches!(
                    follow.first().map(|f| &f.elem),
                    Some(Follow::Unary(
                        UnaryOp::Reference
                            | UnaryOp::PreIncr
                            | UnaryOp::PreDecr
                            | UnaryOp::PostIncr
                            | UnaryOp::PostDecr
                    ))
                ) =>
        {
            writes = None
        }
        _ => {}
    });
    let mut todo = vec![body];
    while let Some(block) = todo.pop() {
        for st in block.iter() {
            match &st.elem {
                Statement::Goto(_) => return None,
                Statement::ForList(fl) if fl.name.as_str() == name => return None,
                Statement::ForRange(fr) if fr.name.as_str() == name => return None,
                Statement::ForKeyValue(fk)
                    if fk.key.as_str() == name || fk.value.as_str() == name =>
                {
                    return None;
                }
                _ => {}
            }
            todo.extend(crate::sem::ast::stmt_blocks(&st.elem));
        }
    }
    writes
}

/// The lazy initialization boundary preserves the system subtype only if
/// every dispatch returns src (or delegates unchanged to that implementation).
pub(super) fn ready_returns_receiver(sem: &Sem) -> bool {
    let mut base = false;
    for ty in sem.objtree.iter_types() {
        let Some(proc) = ty.get().procs.get("ready") else {
            continue;
        };
        let path = type_path(ty);
        if !sem.is_subtype(&path, "/datum/system") {
            continue;
        }
        let [pv] = &proc.value[..] else { return false };
        let Some(body) = pv.code.as_ref() else {
            return false;
        };
        if !pv.parameters.is_empty() || !stores(body, "src").is_some_and(|v| v.is_empty()) {
            return false;
        }
        let Some((last, prefix)) = body.split_last() else {
            return false;
        };
        let Statement::Return(Some(value)) = &last.elem else {
            return false;
        };
        if path != "/datum/system" {
            if !prefix
                .iter()
                .all(|s| matches!(s.elem, Statement::Setting { .. }))
                || !matches!(strip_parens(value).as_term(), Some(Term::ParentCall(args)) if args.is_empty())
            {
                return false;
            }
            continue;
        }
        if !ident(value, "src") || sem.file_of(pv.location) != Some("code/world/kernel/system.dm") {
            return false;
        }
        let mut work = vec![prefix];
        while let Some(block) = work.pop() {
            for stmt in block {
                if matches!(stmt.elem, Statement::Return(_) | Statement::Throw(_)) {
                    return false;
                }
                for nested in crate::sem::ast::stmt_blocks(&stmt.elem) {
                    work.push(&nested[..]);
                }
            }
        }
        base = true;
    }
    base
}

fn init<'a>(body: &'a Block, name: &str) -> Option<(usize, &'a Expression)> {
    body.iter().enumerate().find_map(|(i, st)| match &st.elem {
        Statement::Var(v) if v.name.as_str() == name => Some((i, v.value.as_ref()?)),
        _ => None,
    })
}

/// A borrowed context is reusable if the preceding guard rejects every
/// non-null context whose type differs from the requested type.
fn guarded(body: &Block, index: usize, fallback: &Expression, path: &str) -> bool {
    let Some(local) = as_ident(fallback) else {
        return false;
    };
    let Some(prev) = index.checked_sub(1) else {
        return false;
    };
    let Statement::If {
        arms,
        else_arm: None,
    } = &body[prev].elem
    else {
        return false;
    };
    let [(test, arm)] = arms.as_slice() else {
        return false;
    };
    let Expression::BinaryOp {
        op: BinaryOp::And,
        lhs,
        rhs,
    } = strip_parens(&test.elem)
    else {
        return false;
    };
    ident(lhs, local)
        && matches!(strip_parens(rhs),Expression::BinaryOp{op: BinaryOp::NotEq,lhs,rhs}
            if field(lhs,local,"type") && ident(rhs,path))
        && matches!(
            arm.first().map(|s| &s.elem),
            Some(Statement::Crash(_) | Statement::Throw(_))
        )
}

pub(super) fn forwarded(cx: &ProcCx<'_, '_>, name: &str, expr: &Expression) -> bool {
    let Some(id) = as_ident(expr) else {
        return false;
    };
    let Some(local) = cx.locals.get(id) else {
        return false;
    };
    if local.redeclared || local.param || local.assigns.len() != 1 {
        return false;
    }
    let Some(body) = cx.owner.get().procs[&cx.proc_name].value[cx.ordinal]
        .code
        .as_ref()
    else {
        return false;
    };
    let Some((index, init)) = init(body, id) else {
        return false;
    };
    if !stores(body, id).is_some_and(|s| s.is_empty()) {
        return false;
    }
    let call = match strip_parens(init) {
        Expression::BinaryOp {
            op: BinaryOp::Or,
            lhs,
            rhs,
        } if guarded(body, index, lhs, name) => &**rhs,
        value => value,
    };
    let Some((ty, method, args)) = cx.call_target(call) else {
        return false;
    };
    let Some(decl) = ty.get_proc_declaration(&method) else {
        return false;
    };
    if args.iter().any(|e| {
        matches!(e, Expression::AssignOp { .. }) || matches!(as_call(e), Some(("arglist", _)))
    }) {
        return false;
    }
    matches!(cx.c.result_params.get(&decl.location), Some(Projection::Instance(i)) if args.get(*i).is_some_and(|arg|ident(arg,name)))
}

/// A positive ispath test constrains the class of an object created from
/// the tested tag. Keep the evidence lexical and require a stable binding.
fn path_test(test: &Expression, positive: bool, id: &str) -> Option<String> {
    match test {
        Expression::BinaryOp { op, lhs, rhs }
            if (*op == BinaryOp::And && positive) || (*op == BinaryOp::Or && !positive) =>
        {
            path_test(lhs, positive, id).or_else(|| path_test(rhs, positive, id))
        }
        Expression::Base { term, follow }
            if follow
                .iter()
                .all(|f| matches!(f.elem, Follow::Unary(UnaryOp::Not))) =>
        {
            let holds = positive == follow.len().is_multiple_of(2);
            match &term.elem {
                Term::Expr(inner) => path_test(inner, holds, id),
                Term::Call(n, args) if holds && n == "ispath" => {
                    let [subject, bound] = args.as_ref() else {
                        return None;
                    };
                    if !ident(subject, id) {
                        return None;
                    }
                    let Term::Prefab(p) = strip_parens(bound).as_term()? else {
                        return None;
                    };
                    prefab_abs(p)
                }
                _ => None,
            }
        }
        _ => None,
    }
}

fn guarded_use(
    block: &Block,
    target: &Term,
    id: &str,
    mut held: Option<String>,
    binding: Option<(&Expression, &str)>,
) -> Option<String> {
    for st in block.iter() {
        let mut present = false;
        for e in stmt_all_exprs(&st.elem) {
            crate::sem::ast::walk_expr(e, &mut |v| {
                if matches!(v,Expression::Base{term,..} if std::ptr::eq(&term.elem,target)) {
                    present = true;
                }
            });
        }
        if present {
            return held;
        }
        // A constructor bound from an initializer starts only after that
        // declaration, and only in its lexical block and descendants.
        if let (Some((initializer, path)), Statement::Var(v)) = (binding, &st.elem) {
            if v.name == id
                && v.value
                    .as_ref()
                    .is_some_and(|e| std::ptr::eq(e, initializer))
            {
                held = Some(path.to_owned());
            }
        }
        if let Statement::If { arms, else_arm } = &st.elem {
            for (condition, body) in arms {
                if let Some(p) = guarded_use(
                    body,
                    target,
                    id,
                    path_test(&condition.elem, true, id).or_else(|| held.clone()),
                    binding,
                ) {
                    return Some(p);
                }
            }
            let negated = if let [(test, _)] = arms.as_slice() {
                path_test(&test.elem, false, id)
            } else {
                None
            };
            if let Some(other) = else_arm {
                if let Some(p) =
                    guarded_use(other, target, id, negated.or_else(|| held.clone()), binding)
                {
                    return Some(p);
                }
            } else if arms.len() == 1
                && matches!(
                    arms[0].1.last().map(|s| &s.elem),
                    Some(
                        Statement::Crash(_)
                            | Statement::Throw(_)
                            | Statement::Return(_)
                            | Statement::Break(_)
                            | Statement::Continue(_)
                    )
                )
            {
                held = negated.or(held);
            }
        } else {
            for child in crate::sem::ast::stmt_blocks(&st.elem) {
                if let Some(p) = guarded_use(child, target, id, held.clone(), binding) {
                    return Some(p);
                }
            }
        }
    }
    None
}

/// A path list may be sampled or iterated. A general path, a string,
/// or an object in any alternative loses the construction bound.
fn common_path(sem: &Sem, mut paths: impl Iterator<Item = Option<String>>) -> Option<String> {
    let mut base = paths.next()??;
    sem.ty(&base)?;
    for candidate in paths {
        let candidate = candidate?;
        sem.ty(&candidate)?;
        while !sem.is_subtype(&candidate, &base) {
            let parent = sem.parent_of(&base)?;
            if parent.is_empty() || parent == "/" || parent == base {
                return None;
            }
            base = parent;
        }
    }
    Some(base)
}

fn literal_path(e: &Expression) -> Option<String> {
    let Term::Prefab(path) = strip_parens(e).as_term()? else {
        return None;
    };
    prefab_abs(path)
}

fn path_elements(cx: &ProcCx<'_, '_>, source: &Expression) -> Option<String> {
    use super::super::field_annotation::Alt;
    let source = strip_parens(source);
    if let Some(Term::List(items)) = source.as_term() {
        return common_path(cx.c.sem, items.iter().map(literal_path));
    }
    if as_ident(source).is_some() {
        let ty = local_types::collection_schema(cx, source)?;
        let [Alt::List(Some(keys), _)] = ty.0.as_slice() else {
            return None;
        };
        return common_path(
            cx.c.sem,
            keys.0.iter().map(|kind| match kind {
                Alt::Path(bound) => bound.clone(),
                _ => None,
            }),
        );
    }
    let (method, args) = as_call(source)?;
    let [root] = args else { return None };
    let Term::Prefab(path) = strip_parens(root).as_term()? else {
        return None;
    };
    let base = prefab_abs(path)?;
    cx.c.sem.ty(&base)?;
    let proc = cx
        .owner
        .get_proc(method)
        .or_else(|| cx.c.sem.objtree.root().get_proc(method))?;
    if !proc.ty().is_root() {
        return None;
    }
    match method {
        "typesof" if proc.is_builtin() => Some(base),
        "subtypesof"
            if cx.c.sem.file_of(proc.get().location) == Some("code/host/helpers/_lists.dm") =>
        {
            Some(base)
        }
        "valid_subtypesof"
            if cx.c.sem.file_of(proc.get().location)
                == Some("code/library/helpers/abstract_types.dm")
                && cx.c.sem.file_of(
                    cx.c.sem
                        .objtree
                        .root()
                        .get_proc("subtypesof")?
                        .get()
                        .location,
                ) == Some("code/host/helpers/_lists.dm") =>
        {
            Some(base)
        }
        _ => None,
    }
}

/// A requested turf may be replaced by a different turf (for instance,
/// space above an atmos zone becomes open). Non-turfs use new type.
pub(super) fn construction_scope(cx: &ProcCx<'_, '_>, arg: &Expression) -> Option<String> {
    use super::super::field_annotation::Alt;
    let arg = strip_parens(arg);
    let bound = if let Some(Term::Prefab(_)) = arg.as_term() {
        literal_path(arg)?
    } else {
        let Expression::Base { term, follow } = arg else { return None };
        let Term::Ident(id) = &term.elem else { return None };
        let binding = cx.locals.get(id.as_str())?;
        if binding.redeclared || binding.written || binding.loop_elem.is_some() || !binding.param {
            return None;
        }
        let ty = local_types::chain_schema(cx, term, follow)?;
        let [Alt::Path(Some(scope))] = ty.0.as_slice() else { return None };
        scope.clone()
    };
    if cx.c.sem.is_subtype(&bound, "/turf") {
        return Some("/turf".into());
    }
    cx.c.sem.is_subtype(&bound, "/datum").then_some(bound)
}

fn selected_path(cx: &ProcCx<'_, '_>, e: &Expression) -> Option<String> {
    match strip_parens(e).as_term()? {
        Term::Prefab(_) => literal_path(e),
        Term::Pick(choices) => match &choices[..] {
            [(None, source)] => path_elements(cx, source),
            [_, _, ..] => common_path(cx.c.sem, choices.iter().map(|(_, item)| literal_path(item))),
            _ => None,
        },
        _ => None,
    }
}

/// A single literal root enumerated by typesof (or the shared helper
/// that removes that root) bounds every constructor in this loop. Never
/// carry that bound past the loop or through reassignment of its key.
fn loop_path(cx: &ProcCx<'_, '_>, body: &Block, target: &Term, name: &str) -> Option<String> {
    let mut found = None;
    let mut todo = vec![body];
    while let Some(block) = todo.pop() {
        for st in block.iter() {
            match &st.elem {
                Statement::Goto(_) => return None,
                Statement::ForList(fl) if fl.name.as_str() == name => {
                    if fl.var_type.is_none() || found.replace(fl).is_some() {
                        return None;
                    }
                }
                Statement::ForRange(fr) if fr.name.as_str() == name => return None,
                Statement::ForKeyValue(fk)
                    if fk.key.as_str() == name || fk.value.as_str() == name =>
                {
                    return None;
                }
                Statement::Var(v) if v.name == name => return None,
                Statement::Vars(vs) if vs.iter().any(|v| v.name == name) => return None,
                _ => {}
            }
            todo.extend(crate::sem::ast::stmt_blocks(&st.elem));
        }
    }
    let fl = found?;
    if !stores(&fl.block, name)?.is_empty() {
        return None;
    }
    let bound = fl
        .in_list
        .as_ref()
        .and_then(|source| path_elements(cx, source));
    guarded_use(&fl.block, target, name, bound, None)
}

pub(super) fn checked_path(cx: &ProcCx<'_, '_>, target: &Term, name: &str) -> Option<String> {
    let local = cx.locals.get(name)?;
    if local.redeclared || cx.c.strict.is_some() || local.assigns.len() > 1 {
        return None;
    }
    let body = cx
        .owner
        .get()
        .procs
        .get(&cx.proc_name)?
        .value
        .get(cx.ordinal)?
        .code
        .as_ref()?;
    let p = if local.loop_elem.is_some() && !local.param && local.assigns.is_empty() {
        loop_path(cx, body, target, name)?
    } else {
        if !stores(body, name)?.is_empty() {
            return None;
        }
        let bound = match &local.assigns[..] {
            [value]
                if !local.param
                    && !local.written
                    && local.loop_elem.is_none()
                    && local.loop_scopes.is_none() =>
            {
                selected_path(cx, value)
            }
            _ => None,
        };
        guarded_use(
            body,
            target,
            name,
            None,
            local.assigns.first().copied().zip(bound.as_deref()),
        )?
    };
    if let Some(base) = &local.path_scope {
        if !cx.c.sem.is_subtype(&p, base) {
            return None;
        }
    }
    cx.c.sem.ty(&p)?;
    Some(p)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn ready_projection_requires_all_overrides_to_forward() {
        use crate::tree::{SourceFile, Tree};
        let check = |body: &str, override_expr: &str| {
            let root = tempfile::tempdir().unwrap();
            let file = "code/world/kernel/system.dm";
            let path = root.path().join(file);
            let source = format!(
                "/datum/system/proc/ready() as /datum/system\n{body}\n    return src\n/datum/system/sub/ready()\n    return {override_expr}\n"
            );
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(path, &source).unwrap();
            let tree = Tree::from_files(vec![SourceFile::from_text(file, &source)]);
            ready_returns_receiver(&Sem::build(root.path(), &tree).unwrap())
        };
        assert!(check("", "..()"));
        assert!(!check("", "new /datum/system"));
        assert!(!check(
            "    if(src)\n        return new /datum/system",
            "..()"
        ));
        assert!(!check("    src = new /datum/system", "..()"));
    }

    fn parse(source: &[u8]) -> Expression {
        let context = Default::default();
        let lexer = dreammaker::lexer::Lexer::new(&context, Default::default(), source);
        dreammaker::parser::parse_expression(&context, Default::default(), lexer).unwrap()
    }
    #[test]
    fn make_keeps_the_requested_non_turf_scope_only() {
        use crate::tree::{SourceFile, Tree};
        let root = tempfile::tempdir().unwrap();
        let files = [
            ("code/engine/_generated/declare.dm", "/proc/make(type, at) as /datum\n\treturn make_build(type, at)\n"),
            ("code/engine/lifeforms/params.dm", "/proc/make_build(type, at) as /datum\n\treturn new type\n"),
            ("code/construction.dm", r#"
/obj/part
/turf/space
/proc/part(list/row /*: record(path = path /obj/part) */) as /obj/part
    return make(row["path"], at = null)
/proc/unknown(list/row /*: record(path = path) */) as /obj/part
    return make(row["path"])
/proc/space() as /turf/space
    return make(/turf/space)
/proc/surface() as /turf
    return make(/turf/space)
/proc/factory() as /obj/part
    return make(/obj/part)
/proc/variant() as /obj/part
    return make("/obj/part/blue")
"#),
        ];
        let tree = Tree::from_files(files.into_iter().map(|(file, source)| {
            let path = root.path().join(file);
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(path, source).unwrap();
            SourceFile::from_text(file, source)
        }).collect());
        let sem = crate::sem::Sem::build(root.path(), &tree).unwrap();
        let mut c = Census::new(&sem, false, false);
        c.run_passes();
        for name in ["part", "unknown", "space", "surface", "factory", "variant"] {
            let facts = &c.proc_facts[&("/".into(), name.into(), 0)];
            assert_eq!(facts.ret.as_ref().unwrap().1, matches!(name, "part" | "surface" | "factory"), "{name} {:?}", facts.ret_why);
        }
    }

    #[test]
    fn loop_constructors_require_an_unchanged_key_and_single_type_root() {
        use crate::tree::{SourceFile, Tree};
        let file = "code/loop.dm";
        let source = r#"
/datum/node
/datum/node/sub
/datum/other
/proc/example(list/paths /*: list(path /datum/node) */)
    var/choice = pick(/datum/node, /datum/node/sub)
    var/datum/node/picked = new choice
    var/p = pick(paths)
    var/datum/node/typed_pick = new p
    var/heterogeneous = pick(/datum/node, /datum/other)
    var/datum/node/invalid = new heterogeneous
    var/unbounded = pick(/datum/node, "string")
    var/datum/node/unknown = new unbounded
    var/replaceable = pick(paths)
    replaceable = /datum/other
    var/datum/node/replaced = new replaceable
    for(var/kind in typesof(/datum/node))
        var/datum/node/good = new kind
    for(var/mixed in typesof(/datum/node, /datum/other))
        var/datum/node/wide = new mixed
    for(var/changed in typesof(/datum/node))
        changed = /datum/other
        var/datum/node/bad = new changed
"#;
        let root = tempfile::tempdir().unwrap();
        let path = root.path().join(file);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, source).unwrap();
        let tree = Tree::from_files(vec![SourceFile::from_text(file, source)]);
        let sem = crate::sem::Sem::build(root.path(), &tree).unwrap();
        let mut c = Census::new(&sem, true, false);
        c.local_contracts = Some(Default::default());
        c.run_passes();
        for (name, expected) in [
            ("good", true),
            ("wide", false),
            ("bad", false),
            ("picked", true),
            ("typed_pick", true),
            ("invalid", false),
            ("unknown", false),
            ("replaced", false),
        ] {
            let target = format!("local {name}");
            let site = c
                .sites
                .iter()
                .find(|s| s.stage == "local" && s.target == target)
                .unwrap();
            assert_eq!(site.verdict == Verdict::Proven, expected, "{name}");
        }
    }

    #[test]
    fn path_checks_keep_the_valid_arm_and_parameter() {
        let guard = parse(b"!ispath(tag, /obj/item)");
        assert_eq!(
            path_test(&guard, false, "tag").as_deref(),
            Some("/obj/item")
        );
        assert_eq!(path_test(&guard, true, "tag"), None);
        assert_eq!(path_test(&guard, false, "other"), None);
        assert_eq!(
            path_test(&parse(b"ispath(tag, /obj) || ok"), true, "tag"),
            None
        );
        assert_eq!(
            path_test(&parse(b"!ispath(tag, /obj) || disabled"), false, "tag").as_deref(),
            Some("/obj")
        );
    }
}
