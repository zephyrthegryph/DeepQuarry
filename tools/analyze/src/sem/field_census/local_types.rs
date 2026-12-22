//! Inventory of local contracts. A name can have several declarations in
//! disjoint scopes. Never infer one annotation for such names or for a local
//! the host writes. A loop's type filter changes which values are visited, so
//! it is not a candidate for a source rewrite.
use super::*;

fn kind(s: &St) -> String {
    match s {
        St::Null => "null".into(),
        St::Num => "num".into(),
        St::Text => "text".into(),
        St::Res => "resource".into(),
        St::Path => "path".into(),
        St::Proc => "proc".into(),
        St::List(None) => "list".into(),
        St::List(Some(t)) => format!("list{t}"),
        St::Obj(t) | St::New(t) => t.clone(),
        St::NewImplied => "?implied".into(),
        St::Unk(r) => format!("?{r:?}"),
    }
}

/// Disjoint blocks can reuse the same spelling for different locals. Keep
/// declarations scoped to their own block during expression evaluation.
/// Sidecar validation remains conservative, because a name is not sufficient
/// to identify one of these stores in its current on-disk format.
pub(super) fn enter_scope(
    cx: &ProcCx<'_, '_>,
    st: &Statement,
    line: u32,
) -> Option<(usize, usize)> {
    if cx.c.strict.is_some() {
        return None;
    }
    let before = (cx.narrow.borrow().len(), cx.scopes.borrow().len());
    let bind = |name: &str, vt: &VarType| {
        if !cx
            .locals
            .get(name)
            .is_some_and(|l| l.redeclared || l.collection_scopes.is_some() || l.loop_scopes.is_some())
        {
            return;
        }
        let d = cx.locals[name]
            .scope_annotations
            .as_deref()
            .and_then(|m| m.get(&line))
            .cloned()
            .unwrap_or_else(|| decl_of_vartype(vt, vt.input_type));
        cx.scopes
            .borrow_mut()
            .push((name.to_owned(), d.clone(), line));
        if !cx.locals[name].redeclared {
            return;
        }
        let kinds = sts_of_decl(&d, Reason::Other);
        let kind = match kinds.as_slice() {
            [one] => one.clone(),
            _ => St::Unk(Reason::Other),
        };
        cx.narrow.borrow_mut().push((name.to_string(), kind));
    };
    match st {
        Statement::Var(v) => bind(&v.name, &v.var_type),
        Statement::Vars(vs) => {
            for v in vs {
                bind(&v.name, &v.var_type);
            }
        }
        Statement::ForLoop {
            init: Some(init), ..
        } => {
            enter_scope(cx, init, line);
            return Some(before);
        }
        Statement::ForList(fl) => {
            if let Some(vt) = &fl.var_type {
                bind(fl.name.as_str(), vt);
            }
            return Some(before);
        }
        Statement::ForKeyValue(fk) => {
            if let Some(vt) = &fk.var_type {
                bind(fk.key.as_str(), vt);
                bind(fk.value.as_str(), &VarType::default());
            }
            return Some(before);
        }
        Statement::ForRange(fr) => {
            if let Some(vt) = &fr.var_type {
                bind(fr.name.as_str(), vt);
            }
            return Some(before);
        }
        _ => {}
    }
    None
}

fn scoped_line(cx: &ProcCx<'_, '_>, name: &str) -> u32 {
    if !cx
        .locals
        .get(name)
        .is_some_and(|local| local.collection_scopes.is_some())
    {
        return 0;
    }
    cx.scopes
        .borrow()
        .iter()
        .rev()
        .find(|(n, _, _)| n == name)
        .map_or(0, |(_, _, line)| *line)
}

fn schema_at<'a>(
    local: &'a Local<'_>,
    line: u32,
) -> Option<&'a super::super::field_annotation::Ty> {
    match &local.collection_scopes {
        Some(scoped) => scoped.get(&line),
        None => local.schema.as_ref(),
    }
}

pub(super) fn collect(
    cx: &ProcCx<'_, '_>,
    code: &Block,
    file: &str,
    host: &[String],
    rows: &std::cell::RefCell<String>,
) {
    let mut rows = rows.borrow_mut();
    let forwarded = forwarded_arguments(cx, code);
    let proposals = proposals(cx, code, forwarded.as_ref(), false);
    let mut emit = |n: &str, line: u32, form: &str, vt: Option<&VarType>| {
        let Some(local) = cx.locals.get(n) else {
            return;
        };
        let scoped = vt
            .filter(|_| local.redeclared && cx.c.strict.is_none())
            .map(|vt| {
                local
                    .scope_annotations
                    .as_deref()
                    .and_then(|m| m.get(&line))
                    .cloned()
                    .unwrap_or_else(|| decl_of_vartype(vt, vt.input_type))
            })
            .filter(|d| {
                matches!(
                    d,
                    Decl::Num | Decl::Text | Decl::Obj(_) | Decl::Untyped(Some(InitKind::Path))
                )
            });
        let proposal = proposals.get(&(
            n.to_owned(),
            if local.collection_scopes.is_some() {
                line
            } else {
                0
            },
        ));
        let inferred = proposal.filter(|(ty, ok)| {
            *ok && !ty.is_empty() && forwarded.as_ref().is_some_and(|(name, _)| name == n)
        });
        let status = if scoped.is_some() && !host.iter().any(|x| x == n) {
            "declared"
        } else if local.redeclared || local.param {
            "shadow"
        } else if host.iter().any(|x| x == n) {
            "host"
        } else if let Some((_, false)) = proposal {
            "unproven-elements"
        } else if inferred.is_some() {
            "inferred"
        } else if local.declared.is_some() {
            "declared"
        } else {
            "inferred"
        };
        let mut alts = cx.local_st(n, local).iter().map(kind).collect::<Vec<_>>();
        if let Some(d) = scoped {
            alts = sts_of_decl(&d, Reason::Other).iter().map(kind).collect();
        } else if let Some(schema) = schema_at(local, line) {
            alts = vec![format!("{schema:?}")];
        } else if let Some((schema, _)) = inferred {
            alts = vec![schema.clone()];
        } else if cx.c.strict.is_none() && matches!(form, "loop" | "key" | "value" | "range") {
            if let Some(kinds) = local.iteration_at(line) {
                alts = kinds.iter().map(kind).collect();
            }
        }
        alts.sort();
        alts.dedup();
        writeln!(
            rows,
            "{file}\t{line}\t{}\t{}\t{}\t{n}\t{form}\t{status}\t{}\t{}",
            cx.owner_path(),
            cx.proc_name,
            cx.ordinal,
            alts.join("|"),
            proposal.map_or("", |(s, _)| s.as_str())
        )
        .unwrap();
    };
    for child in code.iter() {
        declaration(&child.elem, child.location.line, &mut emit);
    }
}

fn declaration(st: &Statement, line: u32, emit: &mut dyn FnMut(&str, u32, &str, Option<&VarType>)) {
    match st {
        Statement::Var(v) => emit(&v.name, line, "var", Some(&v.var_type)),
        Statement::Vars(vs) => {
            for v in vs {
                emit(&v.name, line, "vars", Some(&v.var_type));
            }
        }
        Statement::ForLoop { init, .. } => {
            if let Some(i) = init {
                declaration(i, line, emit);
            }
        }
        Statement::ForRange(fr) if fr.var_type.is_some() => {
            emit(fr.name.as_str(), line, "range", fr.var_type.as_ref())
        }
        Statement::ForList(fl) if fl.var_type.is_some() => {
            emit(fl.name.as_str(), line, "loop", fl.var_type.as_ref())
        }
        Statement::ForKeyValue(fk) if fk.var_type.is_some() => {
            emit(fk.key.as_str(), line, "key", fk.var_type.as_ref());
            emit(fk.value.as_str(), line, "value", None);
        }
        _ => {}
    }
    for block in super::super::ast::stmt_blocks(st) {
        for child in block.iter() {
            declaration(&child.elem, child.location.line, emit);
        }
    }
}
pub(super) fn single_kind(values: &[St]) -> Option<Decl> {
    let mut result = None;
    for value in values {
        let d = match value {
            St::Null => continue,
            St::Text => Decl::Text,
            St::Num => Decl::Num,
            St::List(_) => Decl::List(None),
            St::Obj(p) | St::New(p) if p == "/list" => Decl::List(None),
            St::Obj(p) | St::New(p) => Decl::Obj(p.clone()),
            _ => return None,
        };
        if result.as_ref().is_some_and(|prev| prev != &d) {
            return None;
        }
        result = Some(d);
    }
    result
}

#[cfg(test)]
mod tests {
    use super::*;

    fn local_rows(file: &str, source: &str) -> String {
        use crate::tree::{SourceFile, Tree};
        let root = tempfile::tempdir().unwrap();
        let path = root.path().join(file);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, source).unwrap();
        let tree = Tree::from_files(vec![SourceFile::from_text(file, source)]);
        let sem = crate::sem::Sem::build(root.path(), &tree).unwrap();
        let mut c = Census::new(&sem, true, false);
        c.local_contracts = Some(Default::default());
        c.run_passes();
        c.local_contracts.unwrap().into_inner()
    }

    #[test]
    fn lazy_state_slots_require_matching_literal_feature_and_field() {
        let matches = |source: &[u8]| {
            let context = Default::default();
            let lexer = dreammaker::lexer::Lexer::new(&context, Default::default(), source);
            let expr =
                dreammaker::parser::parse_expression(&context, Default::default(), lexer).unwrap();
            let (_, args) = crate::sem::ast::as_call(&expr).unwrap();
            lazy_state_slot(args).is_some()
        };
        assert!(matches(
            br#"lazy_state_get(H, "work", "ids", /datum/work_state::ids)"#
        ));
        assert!(!matches(
            br#"lazy_state_get(H, "work", "ids", /datum/work_state::other)"#
        ));
        assert!(!matches(
            br#"lazy_state_get(H, "other", "ids", /datum/work_state::ids)"#
        ));
        assert!(!matches(
            br#"lazy_state_get(H, "work", key, /datum/work_state::ids)"#
        ));
    }

    #[test]
    fn tuple_unions_require_a_common_column() {
        use crate::sem::field_annotation::parse;
        let ty = parse("tuple(text, num)|tuple(text, text, num)|null").unwrap().ty;
        assert_eq!(tuple_column(&ty, 1), Some(&parse("text").unwrap().ty));
        for i in [-1, 0, 2, 3] {
            assert_eq!(tuple_column(&ty, i), None);
        }
        let mixed = parse("tuple(text, num)|list(text)").unwrap().ty;
        assert_eq!(tuple_column(&mixed, 1), None);
    }

    #[test]
    fn nullable_json_keys_must_be_guarded_before_storing() {
        let file = "code/json_guard.dm";
        let source = r#"
/proc/example(list/params /*: list(text = json) */, list/channels /*: list(text = text|null) */)
    var/key = channels["selected"]
    var/before /*: json */ = params["before"]
    before[key] = 0
    if(!key)
        return
    var/after_guard /*: json */ = params["after"]
    after_guard[key] = 0
"#;
        let rows = local_rows(file, source);
        assert!(
            rows.contains("\tbefore\tvar\tunproven-elements\t"),
            "{rows}"
        );
        assert!(rows.contains("\tafter_guard\tvar\tdeclared\t"), "{rows}");
    }

    #[test]
    fn disjoint_loop_bindings_do_not_borrow_each_others_elements() {
        let rows = local_rows(
            "code/loops.dm",
            r#"
/proc/scan(list/unknown)
    for(var/k in list("a", "b"))
        world.log << k
    for(var/k in unknown)
        world.log << k
    for(var/k in 1 to 3)
        world.log << k
    if(length(unknown))
        var/k = unknown[1]
        world.log << k
/proc/changed(list/unknown)
    for(var/k in list("a", "b"))
        k = 5
    for(var/k in unknown)
        world.log << k
"#,
        );
        assert_eq!(
            rows.matches("\tk\tloop\tinferred\ttext\t").count(),
            1,
            "{rows}"
        );
        assert!(
            rows.contains("\tk\tloop\tinferred\t?ListElement\t"),
            "{rows}"
        );
        assert!(rows.contains("\tk\trange\tinferred\tnum\t"), "{rows}");
    }

    #[test]
    fn typed_list_preferences_require_an_unfiltered_path_check() {
        let source = r#"
/datum/preferences/proc/read_preference(p) /*returns: json|path|list(path)*/
    return null
/datum/preference/proc/resolve_read(x)
    return x
/datum/preference/typed_list
    var/entry_base_type
/datum/preference/typed_list/proc/is_valid(value /*: json */) as num
    if(!istype(value, /list))
        return 0
    if(!entry_base_type)
        return 0
    for(var/entry in value)
        if(!ispath(entry, entry_base_type))
            return 0
    return 1
/proc/read(datum/preferences/P)
    var/list/paths = P.read_preference(/datum/preference/typed_list)
    for(var/k in paths)
        world.log << k
"#;
        let file = "code/content/client/preferences/_preference.dm";
        let rows = local_rows(file, source);
        let expected = "\tk\tloop\tinferred\tpath\t";
        assert!(rows.contains(expected), "{rows}");
        for bad in [
            source.replace("for(var/entry ", "for(var/datum/entry "),
            source.replace("ispath(entry,", "ispath(value,"),
        ] {
            let rows = local_rows(file, &bad);
            assert!(!rows.contains(expected), "{rows}");
        }
    }

    #[test]
    fn field_alias_preserves_the_resolved_shape_and_excludes_modified_copies() {
        let rows = local_rows("code/alias.dm", r#"
/datum/form
    var/value //: num|list(text)|null
/datum/other
    var/value as num
/proc/read(datum/form/F, datum/other/O)
    var/copied = F.value
    var/changed = F.value
    changed += 1
    var/number = O.value
"#);
        assert!(rows.contains("\tcopied\tvar\tinferred\tTy([Num, List("), "{rows}");
        assert!(!rows.contains("\tchanged\tvar\tinferred\tTy(["), "{rows}");
        assert!(!rows.contains("\tnumber\tvar\tinferred\tTy(["), "{rows}");
    }

    #[test]
    fn appending_one_or_many_uses_the_resolved_collection_return() {
        let source = r#"
/datum/node
/datum/source/proc/read() /*returns: /datum/node|list(/datum/node)|null*/
    return null
/datum/other/proc/read() /*returns: /datum/node|list(text)|null*/
    return null
/proc/collect(datum/source/S, datum/other/O)
    var/list/nodes /*: list(/datum/node|null) */ = list()
    var/list/rejected /*: list(/datum/node|null) */ = list()
    var/one_or_many = S.read()
    var/mixed = O.read()
    nodes += one_or_many
    rejected += mixed
"#;
        let rows = local_rows("code/alias.dm", source);
        assert!(rows.contains("\tnodes\tvar\tdeclared\t"), "{rows}");
        assert!(rows.contains("\trejected\tvar\tunproven-elements\t"), "{rows}");
    }

    #[test]
    fn direct_field_guards_only_apply_to_the_next_matching_read() {
        use crate::tree::{SourceFile, Tree};
        let file = "code/immediate.dm";
        let source = r#"
/datum/box
    var/datum/item
/datum/token
/proc/inspect(datum/box/B, datum/box/C)
    if(istype(B.item, /datum/token))
        var/datum/token/exact = B.item
    if(istype(B.item, /datum/token))
        var/datum/token/different = C.item
    if(istype(B.item, /datum/token))
        B.item = C.item
        var/datum/token/later = B.item
    if(istype(B.item, /datum/token) || C)
        var/datum/token/alternative = B.item
    if(!B || !istype(B.item, /datum/token))
        return
    var/datum/token/accepted = B.item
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
        for name in ["exact", "different", "later", "alternative", "accepted"] {
            let target = format!("local {name}");
            let site = c
                .sites
                .iter()
                .find(|s| s.stage == "local" && s.target == target)
                .unwrap();
            assert_eq!(
                site.verdict == Verdict::Proven,
                matches!(name, "exact" | "accepted"),
                "{name}"
            );
        }
    }

    #[test]
    fn rejected_union_only_applies_to_the_next_direct_append() {
        let source = r#"
/proc/decode(key, other)
    var/list/keys /*: list(text|num|path|/datum) */ = list()
    if(!isnum(key) && !istext(key) && !ispath(key) && !istype(key, /datum))
        return
    keys += key
"#;
        let rows = local_rows("code/decode.dm", source);
        assert!(rows.contains("\tkeys\tvar\tdeclared\t"), "{rows}");
        for bad in [
            source.replace("istext(key)", "istext(other)"),
            source.replace("keys +=", "key = other\n    keys +="),
            source.replace("return", "world.log << key"),
            source.replace("!istext(key)", "istext(key)"),
        ] {
            let rows = local_rows("code/decode.dm", &bad);
            assert!(rows.contains("\tkeys\tvar\tunproven-elements\t"), "{bad}\n{rows}");
        }
    }

    #[test]
    fn appending_a_checked_path_preserves_only_the_tested_root() {
        let source = r#"
/datum/node
/datum/other
/proc/filter(list/types /*: list(path) */)
    var/list/nodes /*: list(path /datum/node) */ = list()
    var/list/wrong /*: list(path /datum/other) */ = list()
    for(var/kind in types)
        if(ispath(kind, /datum/node))
            nodes |= kind
            wrong |= kind
"#;
        let rows = local_rows("code/paths.dm", source);
        assert!(rows.contains("\tnodes\tvar\tdeclared\t"), "{rows}");
        assert!(rows.contains("\twrong\tvar\tunproven-elements\t"), "{rows}");
    }

    #[test]
    fn positional_literal_loop_requires_all_rows() {
        let source = r#"
/proc/offsets()
    for(var/list/offset in list(list(1, 0), list(-1, 0)))
        return offset
/proc/opaque(unknown)
    for(var/list/row in list(list(1, 0), unknown))
        return row
"#;
        let rows = local_rows("code/literal_rows.dm", source);
        assert!(
            rows.contains("\toffset\tloop\tdeclared\tTy([List(Some(Ty([Num])), None)])"),
            "{rows}"
        );
        assert!(rows.contains("\trow\tloop\tdeclared\tlist\t"), "{rows}");
    }

    #[test]
    fn projected_return_keeps_collection_arms_only_for_direct_bindings() {
        let source = r#"
/proc/identity_or_datum(value) /*returns: param(value)|/datum*/
    return value
/proc/example(list/rows /*: list(record(id = num)) */)
    var/forwarded = identity_or_datum(rows)
    var/opaque = identity_or_datum(arglist(rows))
    var/changed = identity_or_datum(rows)
    changed += "unexpected"
"#;
        let rows = local_rows("code/forwarded.dm", source);
        assert!(
            rows.contains("\tforwarded\tvar\tinferred\tTy([List(Some(Ty([Record("),
            "{rows}"
        );
        assert_eq!(
            rows.matches("Ty([List(Some(Ty([Record(").count(),
            1,
            "{rows}"
        );
    }

    #[test]
    fn tuple_aliases_preserve_only_unchanged_alternatives() {
        let rows = local_rows("code/tuple_alias.dm", r#"
/datum/cache
    var/list/entry //: tuple(num, text)|tuple(num, path, text)|null
    var/list/entries //: list(text = tuple(num, text)|tuple(num, path, text))
    var/list/mixed //: list(text = tuple(num, text)|list(text))
/proc/example(datum/cache/C)
    var/list/direct = C.entry
    var/list/indexed = C.entries["slot"]
    var/list/mixed = C.mixed["slot"]
    var/list/changed = C.entry
    changed[1] = "bad"
    var/list/rebound = C.entry
    rebound = list("bad")
"#);
        for name in ["direct", "indexed"] {
            assert!(rows.contains(&format!("\t{name}\tvar\tdeclared\tTy([Tuple(")), "{rows}");
        }
        assert_eq!(rows.matches("\tvar\tdeclared\tTy([Tuple(").count(), 2, "{rows}");
        assert!(!rows.contains("unproven-elements"), "{rows}");
    }

    #[test]
    fn indexed_json_alias_requires_a_single_unmodified_source() {
        let file = "code/aliases.dm";
        let source = r#"
/proc/example(list/params /*: list(text = json) */, list/unknown, list/choices /*: list(text = json|path) */)
    var/selected = choices["key"]
    var/plain = params["value"]
    var/rebound = params["value"]
    rebound = new /datum
    var/changed = params["value"]
    changed["key"] = new /datum
    var/opaque = unknown["value"]
    for(var/item in params["items"])
        if(!item)
            continue
"#;
        let rows = local_rows(file, source);
        assert!(
            rows.contains("\tplain\tvar\tinferred\tTy([Json])"),
            "{rows}"
        );
        assert!(
            rows.contains("\titem\tloop\tinferred\tTy([Json])"),
            "{rows}"
        );
        assert_eq!(rows.matches("Ty([Json])").count(), 2, "{rows}");
        assert!(
            rows.contains("\tselected\tvar\tinferred\tTy([Json, Path(None)])"),
            "{rows}"
        );
    }

    #[test]
    fn preference_slots_use_scalar_validators_only_for_unmodified_reads() {
        let file = "code/content/client/preferences/_preference.dm";
        let source = r#"
/datum/preferences/proc/read_preference(p) /*returns: json|path*/
    return null
/datum/preference/proc/resolve_read(x)
    return x
/datum/preference/proc/is_valid(value as num)
    return isnum(value)
/datum/preference/toggle
/datum/preference/transformed/resolve_read(x)
    return "text"
/proc/example(datum/preferences/P)
    var/list/plain /*: list(text = num|null) */ = list()
    plain["flag"] = P.read_preference(/datum/preference/toggle)
    var/list/changed /*: list(text = num|null) */ = list()
    changed["flag"] = P.read_preference(/datum/preference/transformed)
"#;
        let rows = local_rows(file, source);
        assert!(rows.contains("\tplain\tvar\tdeclared\t"), "{rows}");
        assert!(
            rows.contains("\tchanged\tvar\tunproven-elements\t"),
            "{rows}"
        );
    }

    #[test]
    fn forwarding_requires_unmodified_arguments_and_matching_target() {
        use dreammaker::ast::{Spanned, VarStatement};
        let expr = |source: &[u8]| {
            let context = Default::default();
            let lexer = dreammaker::lexer::Lexer::new(&context, Default::default(), source);
            dreammaker::parser::parse_expression(&context, Default::default(), lexer).unwrap()
        };
        let statement = |elem| Spanned::new(Default::default(), elem);
        let mut body = vec![
            statement(Statement::Var(Box::new(VarStatement {
                var_type: VarType::default(),
                name: "copy".into(),
                value: Some(expr(b"list(usr, /datum/admin_verb/test)")),
            }))),
            statement(Statement::Expr(expr(b"copy += args"))),
            statement(Statement::Expr(expr(
                b"SSadmin_verbs.dynamic_invoke_verb(arglist(copy))",
            ))),
        ];
        let clean = body.clone().into_boxed_slice();
        assert_eq!(forwarding_local(&clean, "test"), Some("copy"));
        assert_eq!(forwarding_local(&clean, "other"), None);
        body.insert(1, statement(Statement::Expr(expr(b"args[1] = 5"))));
        assert_eq!(forwarding_local(&body.into_boxed_slice(), "test"), None);
    }

    #[test]
    fn guards_keep_only_the_arm_where_a_list_is_present() {
        let test = |source: &[u8], positive| {
            let context = Default::default();
            let lexer = dreammaker::lexer::Lexer::new(&context, Default::default(), source);
            let expr =
                dreammaker::parser::parse_expression(&context, Default::default(), lexer).unwrap();
            list_guard(&expr, "L", positive)
        };
        assert!(test(b"!L", false));
        assert!(test(b"length(L) && ok", true));
        assert!(test(b"isnull(L) || done", false));
        assert!(!test(b"length(other)", true));
        assert!(!test(b"L || ok", true));
        assert!(!test(b"!L", true));
    }

    #[test]
    fn nested_indexing_preserves_key_and_value_domains() {
        let parse = |s| super::super::super::field_annotation::parse(s).unwrap().ty;
        let map = parse("list(text = alist(num = /mob))");
        assert_eq!(indexed(&map, &[St::Num]), Some(&parse("text")));
        assert_eq!(
            indexed(&map, &[St::Text, St::Null]).and_then(|ty| indexed(ty, &[St::Num])),
            Some(&parse("/mob"))
        );
        assert!(indexed(&map, &[St::Text, St::Num]).is_none());
        assert!(indexed(&map, &[St::Unk(Reason::ListElement)]).is_none());
    }

    #[test]
    fn iteration_of_heterogeneous_rows_requires_every_column() {
        let parse = |s| super::super::super::field_annotation::parse(s).unwrap().ty;
        let columns = [parse("text"), parse("num"), parse("text")];
        assert_eq!(
            union_of_values(columns.iter()),
            Some(vec![St::Text, St::Num])
        );
        assert!(union_of_values(std::iter::empty()).is_none());
    }

    #[test]
    fn single_kind_rejects_unresolved_stores() {
        assert_eq!(single_kind(&[St::Num, St::Null]), Some(Decl::Num));
        assert_eq!(single_kind(&[St::Text, St::Num]), None);
        assert_eq!(single_kind(&[St::Null]), None);
        assert_eq!(single_kind(&[St::Text, St::Unk(Reason::ListElement)]), None);
        assert_eq!(
            single_kind(&[St::Obj("/mob".into()), St::New("/mob".into())]),
            Some(Decl::Obj("/mob".into()))
        );
        // Neither an alias nor an element annotation proves all later mutations.
        assert_eq!(
            single_kind(&[St::List(Some("/obj".into()))]),
            Some(Decl::List(None))
        );
    }
}

pub(super) fn collection_schema<'a>(
    cx: &'a ProcCx<'_, '_>,
    expr: &Expression,
) -> Option<&'a super::super::field_annotation::Ty> {
    if cx.c.strict.is_some() {
        return None;
    }
    if let Expression::BinaryOp {
        op: BinaryOp::Add,
        lhs,
        rhs,
    } = expr
    {
        use super::super::field_annotation::Alt;
        let left = collection_schema(cx, lhs)?;
        if matches!(left.0.as_slice(), [Alt::List(Some(_), None)])
            && collection_schema(cx, rhs)? == left
        {
            return Some(left);
        }
        return None;
    }
    // Filtering a homogeneous list cannot introduce elements. Positional
    // tuples and records can lose required slots, so keep them out.
    if let Expression::BinaryOp {
        op: BinaryOp::Sub | BinaryOp::BitAnd,
        lhs,
        ..
    } = expr
    {
        use super::super::field_annotation::Alt;
        let source = collection_schema(cx, lhs)?;
        if matches!(source.0.as_slice(), [Alt::List(Some(_), None)]) {
            return Some(source);
        }
        return None;
    }
    if let Expression::TernaryOp { if_, else_, .. } = expr {
        let branch = |value: &Expression| collection_schema(cx, value);
        let absent = |value: &Expression| matches!(value.as_term(), Some(Term::Null));
        if absent(if_) {
            return branch(else_);
        }
        if absent(else_) {
            return branch(if_);
        }
        let left = branch(if_)?;
        return (branch(else_)? == left).then_some(left);
    }
    // A shared cache returns either the stored table or the result of
    // its builder. Both arms must agree on the same element contract.
    if let Expression::BinaryOp {
        op: BinaryOp::Or,
        lhs,
        rhs,
    } = expr
    {
        let left = collection_schema(cx, lhs)?;
        if matches!(lhs.as_term(), Some(Term::Null)) {
            return None;
        }
        if matches!(rhs.as_term(), Some(Term::List(entries)) if entries.is_empty())
            && matches!(
                left.non_null().as_slice(),
                [super::super::field_annotation::Alt::List(..)]
            )
        {
            return Some(left);
        }
        let right = collection_schema(cx, rhs)?;
        return (left == right).then_some(left);
    }
    let Expression::Base { term, follow } = expr else {
        return None;
    };
    chain_schema(cx, term, follow)
}

/// STATE_PEEK names the feature and field twice: as literal arguments and
/// as the fallback state's static field. Both must resolve to the same slot.
pub(super) fn lazy_state_slot<'a>(args: &'a [Expression]) -> Option<(String, &'a str)> {
    use super::super::ast::strip_parens;
    let [_, feature, key, fallback] = args else {
        return None;
    };
    let Term::String(feature) = strip_parens(feature).as_term()? else {
        return None;
    };
    let Term::String(key) = strip_parens(key).as_term()? else {
        return None;
    };
    let owner = format!("/datum/{feature}_state");
    let Expression::Base { term, follow } = strip_parens(fallback) else {
        return None;
    };
    if !matches!(&term.elem, Term::Prefab(p) if prefab_abs(p).as_ref() == Some(&owner))
        || follow.len() != 1
        || !matches!(&follow[0].elem, Follow::StaticField(f) if f.as_str() == key.as_str())
    {
        return None;
    }
    Some((owner, key.as_str()))
}

/// A union of positional rows may share a prefix. A slot only has a
/// definite type when it exists with that same type in every alternative.
fn tuple_column(ty: &super::super::field_annotation::Ty, index: i32) -> Option<&super::super::field_annotation::Ty> {
    use super::super::field_annotation::Alt;
    let slot = usize::try_from(index).ok()?.checked_sub(1)?;
    let mut result = None;
    for arm in ty.non_null() {
        let Alt::Tuple(items) = arm else { return None };
        let value = items.get(slot)?;
        if result.is_some_and(|old| old != value) {
            return None;
        }
        result = Some(value);
    }
    result
}

/// The final test before entering an arm (or after an exiting rejection)
/// can establish the type of a repeated direct field read. Limit this fact
/// to the first initializer; a subsequent statement can mutate the field.
pub(super) fn tested_initializer<'a>(
    condition: &Expression,
    positive: bool,
    first: &'a Statement,
) -> Option<(&'a str, &'a Expression, St)> {
    use crate::sem::ast::strip_parens;
    let Statement::Var(v) = first else {
        return None;
    };
    let rhs = v.value.as_ref()?;
    let read = strip_parens(rhs);
    let Expression::Base { term, follow } = read else {
        return None;
    };
    let Term::Ident(root) = &term.elem else {
        return None;
    };
    if root == &v.name
        || follow.is_empty()
        || !follow.iter().all(|f| matches!(f.elem, Follow::Field(..)))
    {
        return None;
    }
    let mut test = strip_parens(condition);
    while let Expression::BinaryOp { op, rhs, .. } = test {
        if !matches!(
            (op, positive),
            (BinaryOp::And, true) | (BinaryOp::Or, false)
        ) {
            return None;
        }
        test = strip_parens(rhs);
    }
    let Expression::Base { term, follow } = test else {
        return None;
    };
    match (&follow[..], positive) {
        ([], true) => {}
        ([f], false) if matches!(f.elem, Follow::Unary(UnaryOp::Not)) => {}
        _ => return None,
    }
    let Term::Call(test, args) = &term.elem else {
        return None;
    };
    if strip_parens(args.first()?) != read {
        return None;
    }
    let kind = match (test.as_str(), &args[..]) {
        ("istype", [_, ty]) => {
            let Term::Prefab(path) = ty.as_term()? else {
                return None;
            };
            let path = prefab_abs(path)?;
            if path == "/list" {
                St::List(None)
            } else {
                St::Obj(path)
            }
        }
        ("ismob", [_]) => St::Obj("/mob".into()),
        ("isobj", [_]) => St::Obj("/obj".into()),
        ("isturf", [_]) => St::Obj("/turf".into()),
        ("isarea", [_]) => St::Obj("/area".into()),
        ("isnum", [_]) => St::Num,
        ("istext", [_]) => St::Text,
        ("ispath", [_]) => St::Path,
        ("islist", [_]) => St::List(None),
        _ => return None,
    };
    Some((&v.name, rhs, kind))
}

/// A failed conjunction of primitive rejections guarantees that at
/// least one accepted kind holds. Bind only the immediately appended
/// identifier: neither another statement nor a computed LHS may intervene.
pub(super) fn checked_append<'a>(
    guard: &Statement,
    next: &'a Statement,
) -> Option<(&'a str, &'a Expression, Vec<St>)> {
    use crate::sem::ast::{as_ident, strip_parens};
    fn alternatives(e: &Expression, name: &str, kinds: &mut Vec<St>) -> Option<()> {
        match strip_parens(e) {
            Expression::BinaryOp {
                op: BinaryOp::And,
                lhs,
                rhs,
            } => {
                alternatives(lhs, name, kinds)?;
                alternatives(rhs, name, kinds)
            }
            Expression::Base { term, follow } if matches!(&follow[..], [f] if matches!(f.elem, Follow::Unary(UnaryOp::Not))) =>
            {
                let Term::Call(test, args) = &term.elem else {
                    return None;
                };
                if as_ident(args.first()?)? != name {
                    return None;
                }
                let kind = match (test.as_str(), &args[..]) {
                    ("istext", [_]) => St::Text,
                    ("isnum", [_]) => St::Num,
                    ("ispath", [_]) => St::Path,
                    ("istype", [_, ty]) => {
                        let Term::Prefab(p) = ty.as_term()? else {
                            return None;
                        };
                        let path = prefab_abs(p)?;
                        if path == "/list" {
                            return None;
                        }
                        St::Obj(path)
                    }
                    _ => return None,
                };
                kinds.push(kind);
                Some(())
            }
            _ => None,
        }
    }
    let Statement::If {
        arms,
        else_arm: None,
    } = guard
    else {
        return None;
    };
    let [(condition, body)] = arms.as_slice() else {
        return None;
    };
    if !matches!(
        body.last().map(|s| &s.elem),
        Some(Statement::Return(_) | Statement::Throw(_) | Statement::Crash(_))
    ) {
        return None;
    }
    let Statement::Expr(Expression::AssignOp {
        op: AssignOp::AddAssign | AssignOp::BitOrAssign,
        lhs,
        rhs,
    }) = next
    else {
        return None;
    };
    let name = as_ident(rhs)?;
    if as_ident(lhs)? == name {
        return None;
    }
    let mut kinds = Vec::new();
    alternatives(&condition.elem, name, &mut kinds)?;
    (kinds.len() > 1).then_some((name, rhs, kinds))
}

/// A typed-list preference is a path sequence only when the validator
/// tests every entry. A filtered loop or an early success cannot prove it.
pub(super) fn validated_path_list(
    validator: dreammaker::objtree::ProcRef<'_>,
) -> Option<&'static super::super::field_annotation::Ty> {
    use super::super::field_annotation::{Alt, Ty};
    use crate::sem::ast::{as_ident, strip_parens};
    fn rejected_test(st: &Statement) -> Option<&Term> {
        let Statement::If {
            arms,
            else_arm: None,
        } = st
        else {
            return None;
        };
        let [(guard, body)] = arms.as_slice() else {
            return None;
        };
        let [failure] = &body[..] else { return None };
        if !matches!(&failure.elem, Statement::Return(Some(e)) if matches!(e.as_term(), Some(Term::Int(0))))
        {
            return None;
        }
        let Expression::Base { term, follow } = strip_parens(&guard.elem) else {
            return None;
        };
        matches!(&follow[..], [f] if matches!(f.elem, Follow::Unary(UnaryOp::Not)))
            .then_some(&term.elem)
    }
    if type_path(validator.ty()) != "/datum/preference/typed_list" {
        return None;
    }
    let proc = validator.get();
    let [param] = &proc.parameters[..] else {
        return None;
    };
    let [list, base, entries, success] = proc.code.as_deref()? else {
        return None;
    };
    let Term::Call(test, args) = rejected_test(&list.elem)? else {
        return None;
    };
    let value = match (test.as_str(), &args[..]) {
        ("islist", [v]) => v,
        ("istype", [v, t]) if matches!(t.as_term(), Some(Term::Prefab(p)) if prefab_abs(p).as_deref() == Some("/list")) => {
            v
        }
        _ => return None,
    };
    let Term::Ident(key) = rejected_test(&base.elem)? else {
        return None;
    };
    let Statement::ForList(fl) = &entries.elem else {
        return None;
    };
    if key != "entry_base_type"
        || as_ident(value)? != param.name.as_str()
        || as_ident(fl.in_list.as_ref()?)? != param.name.as_str()
        || !fl.var_type.as_ref()?.type_path.is_empty()
        || fl.input_type.is_some()
    {
        return None;
    }
    let [guard] = &fl.block[..] else { return None };
    let Term::Call(test, args) = rejected_test(&guard.elem)? else {
        return None;
    };
    let [entry, bound] = &args[..] else {
        return None;
    };
    if test != "ispath"
        || as_ident(entry)? != fl.name.as_str()
        || as_ident(bound)? != key.as_str()
        || !matches!(&success.elem, Statement::Return(Some(e)) if matches!(e.as_term(), Some(Term::Int(1))))
    {
        return None;
    }
    static PATH_LIST: std::sync::LazyLock<Ty> = std::sync::LazyLock::new(|| {
        Ty(vec![Alt::List(
            Some(Box::new(Ty(vec![Alt::Path(None)]))),
            None,
        )])
    });
    Some(&PATH_LIST)
}

pub(super) fn chain_schema<'a>(
    cx: &'a ProcCx<'_, '_>,
    term: &dreammaker::ast::Spanned<Term>,
    follow: &[dreammaker::ast::Spanned<Follow>],
) -> Option<&'a super::super::field_annotation::Ty> {
    if cx.c.strict.is_some() {
        return None;
    }
    let mut start = follow.iter().rposition(|f| !matches!(&f.elem, Follow::Index(..))
        && !matches!(&f.elem, Follow::Call(PropertyAccessKind::Dot | PropertyAccessKind::SafeDot, method, _) if method == "Copy"))
        .map_or(0, |n| n+1);
    let return_schema = |t: TypeRef<'_>, name: &str, args: &[Expression]| {
        let declaration = t.get_proc_declaration(name)?;
        if name == "lazy_state_get"
            && cx.c.sem.file_of(declaration.location) == Some("code/engine/declare/lazy_state.dm")
        {
            let (owner, key) = lazy_state_slot(args)?;
            let field = &cx.c.fields[cx.field_index(&owner, key)?];
            return cx.c.list_schemas.get(&(field.owner.clone(), field.name.clone()));
        }
        if let Some(&annotate_returns::Projection::Element(index)) =
            cx.c.result_params.get(&declaration.location)
        {
            // A positional choice returns a key, including a nested list key
            // in a weighted table. A fallback result could be a different
            // collection entirely, so only forward a pure element projection.
            if !matches!(cx.c.result_annotations.get(&declaration.location),
                Some(Decl::OneOf(fixed)) if fixed.is_empty())
                || args.iter().any(|e| matches!(e, Expression::AssignOp { .. })
                    || matches!(e.as_term(), Some(Term::Call(n, _)) if n == "arglist"))
            {
                return None;
            }
            let source = collection_schema(cx, args.get(index)?)?;
            return match source.non_null().as_slice() {
                [super::super::field_annotation::Alt::List(Some(key), _)] => Some(key.as_ref()),
                _ => None,
            };
        }
        if let Some(&annotate_returns::Projection::Method(index)) =
            cx.c.result_params.get(&declaration.location)
        {
            if args.iter().any(|e| {
                matches!(e, Expression::AssignOp { .. })
                    || matches!(e.as_term(), Some(Term::Call(n, _)) if n == "arglist")
            }) {
                return None;
            }
            let builder = crate::sem::cap_callbacks::proc_ref_name(args.get(index)?)?;
            let method = t.get_proc_declaration(&builder)?;
            if cx.c.result_params.contains_key(&method.location) {
                return None;
            }
            return cx.c.result_schemas.get(&method.location);
        }
        if let Some(index) = cx.c.result_generics.get(&declaration.location) {
            if args.iter().any(|e| {
                matches!(e, Expression::AssignOp { .. })
                    || matches!(e.as_term(), Some(Term::Call(n, _)) if n == "arglist")
            }) {
                return None;
            }
            let source = collection_schema(cx, args.get(*index)?)?;
            if matches!(
                source.non_null().as_slice(),
                [super::super::field_annotation::Alt::List(Some(_), None)]
            ) {
                return Some(source);
            }
        }
        // Generated SYSTEM_ACCESSOR getters are simple aliases for a field
        // of a typed global. Resolve the receiver at the root, outside any
        // caller-local shadow with the same spelling.
        if args.is_empty()
            && cx.c.sem.file_of(declaration.location)
                == Some("code/engine/_generated/system_accessors.dm")
        {
            let (global, key) = annotate_returns::system_accessor(t.get_proc(name)?)?;
            let (_, Decl::Obj(receiver)) = cx.c.lookup_var("/", global)? else {
                return None;
            };
            let field = &cx.c.fields[cx.field_index(&receiver, key)?];
            return cx
                .c
                .list_schemas
                .get(&(field.owner.clone(), field.name.clone()));
        }
        // Match preference_value's acceptance and resolve_read checks.
        // A collection validator supplies its own schema, which is more
        // specific than the generic preference reader's result.
        if matches!(
            name,
            "read_preference" | "read_preference_raw" | "preference_or_default"
        ) && cx.c.sem.file_of(declaration.location)
            == Some("code/content/client/preferences/_preference.dm")
            && cx.preference_value(name, args).is_some()
        {
            if let Some(Term::Prefab(p)) = super::super::ast::strip_parens(&args[0]).as_term() {
                let validator = cx.c.sem.ty(&prefab_abs(p)?)?.get_proc("is_valid")?;
                if let Some(accepted) = validated_path_list(validator) {
                    return Some(accepted);
                }
                let param = validator.get().parameters.first()?;
                // No collection annotation means the narrowed scalar result
                // must be classified by eval. Falling back to the reader's
                // generic json|path would discard the validator evidence.
                return cx.c.parameter_annotations.collection_ref(param);
            }
        }
        if matches!(
            (name, cx.c.sem.file_of(declaration.location)),
            (
                "shuffle" | "sortList" | "sortAssoc" | "sortByKey" | "deep_copy_list_alt",
                Some("code/host/helpers/_lists.dm")
            ) | ("sortTim", Some("code/host/helpers/sorts/tim_sort.dm"))
        ) && !args.iter().any(|e| {
            matches!(e, Expression::AssignOp { .. })
                || matches!(e.as_term(), Some(Term::Call(n, _)) if n == "arglist")
        }) {
            // A deep copy keeps the same slots in the same order. A
            // permutation only preserves homogeneous elements, and
            // sortByKey does not copy associative keys.
            use super::super::field_annotation::Alt;
            let source = collection_schema(cx, args.first()?)?;
            match source.non_null().as_slice() {
                [Alt::Tuple(_) | Alt::Record(_)] if name == "deep_copy_list_alt" => {
                    return Some(source);
                }
                [Alt::List(Some(_), None)] => return Some(source),
                [Alt::List(Some(_), Some(_))] if name != "sortByKey" => return Some(source),
                _ => {}
            }
        }
        cx.c.result_schemas.get(&declaration.location)
    };
    // Both a direct cache hit and the registered miss handler yield one
    // builder result. Consume the cache key before applying nested indexes.
    let cached = if start <= 1 {
        follow.first().and_then(|f| cx.cache_builder(&term.elem, &f.elem))
            .and_then(|d| cx.c.result_schemas.get(&d.location))
    } else {
        None
    };
    let mut ty = match &term.elem {
        Term::Prefab(p) if start == 1 => {
            let Follow::StaticField(key) = &follow[0].elem else { return None };
            let field = &cx.c.fields[cx.field_index(&prefab_abs(p)?, key.as_str())?];
            cx.c.list_schemas.get(&(field.owner.clone(), field.name.clone()))?
        }
        Term::Ident(_) if cached.is_some() => {
            start = 1;
            cached?
        }
        Term::Call(name, _)
            if start == 0
                && name == "params2list"
                && cx
                    .owner
                    .get_proc(name)
                    .or_else(|| cx.c.sem.objtree.root().get_proc(name))
                    .is_some_and(|p| p.is_builtin()) =>
        {
            // RustyDream's codec decodes key and value as text. A bare
            // key has an empty text value, not an untyped sentinel.
            use super::super::field_annotation::{Alt, Ty};
            static PARAMS: std::sync::LazyLock<Ty> = std::sync::LazyLock::new(|| {
                let text = || Some(Box::new(Ty(vec![Alt::Text])));
                Ty(vec![Alt::List(text(), text())])
            });
            &*PARAMS
        }
        Term::Call(name, args)
            if start == 0
                && matches!(name.as_str(), "typesof" | "subtypesof")
                && !args.is_empty()
                && (name == "typesof" || args.len() == 1)
                && cx
                    .owner
                    .get_proc(name)
                    .or_else(|| cx.c.sem.objtree.root().get_proc(name))
                    .is_some_and(|p| {
                        p.ty().is_root()
                            && if name == "typesof" {
                                p.is_builtin()
                            } else {
                                cx.c.sem.file_of(p.get().location)
                                    == Some("code/host/helpers/_lists.dm")
                            }
                    }) =>
        {
            use super::super::field_annotation::{Alt, Ty};
            // typesof(/T/proc) and typesof(/T/verb) enumerate strings in
            // the runtime. Do not turn either of them into type paths.
            static PATHS: std::sync::LazyLock<Ty> = std::sync::LazyLock::new(|| {
                Ty(vec![Alt::List(
                    Some(Box::new(Ty(vec![Alt::Path(None)]))),
                    None,
                )])
            });
            static STRINGS: std::sync::LazyLock<Ty> = std::sync::LazyLock::new(|| {
                Ty(vec![Alt::List(Some(Box::new(Ty(vec![Alt::Text]))), None)])
            });
            let mut kind = None;
            for arg in args {
                let Term::Prefab(p) = arg.as_term()? else {
                    return None;
                };
                let path = prefab_abs(p)?;
                let selector = path.ends_with("/proc") || path.ends_with("/verb");
                if !selector && cx.c.sem.ty(&path).is_none() {
                    return None;
                }
                if kind.replace(selector).is_some_and(|prev| prev != selector) {
                    return None;
                }
            }
            if kind? { &*STRINGS } else { &*PATHS }
        }

        Term::Call(name, args) if start == 0 => {
            let ty = if cx.owner.get_proc(name).is_some() {
                cx.owner
            } else {
                cx.c.sem.objtree.root()
            };
            return_schema(ty, name, args)?
        }
        Term::ParentCall(_) | Term::SelfCall(_) if start == 0 => {
            cx.c.result_schemas
                .get(&cx.owner.get_proc_declaration(&cx.proc_name)?.location)?
        }
        // TYPE_TABLE and GLOBAL_TABLE both register a single builder. The
        // stored schema wraps its result in a path or text keyed cache.
        Term::Ident(n)
            if start == 1
                && (n.starts_with("_sc_tt_") || n.starts_with("_sc_gt_"))
                && !cx.locals.contains_key(n.as_str()) =>
        {
            use super::super::field_annotation::Alt;
            cx.cached_result(&term.elem, &follow[0].elem)?;
            let schema =
                cx.c.list_schemas
                    .get(&("/".into(), format!("_scs_{}", n.strip_prefix("_sc_")?)))?;
            let [Alt::List(_, Some(result))] = schema.0.as_slice() else {
                return None;
            };
            result.as_ref()
        }
        Term::Ident(n) if start == 0 && cx.locals.contains_key(n.as_str()) => {
            schema_at(&cx.locals[n.as_str()], scoped_line(cx, n))?
        }
        Term::Expr(e) if start == 0 => collection_schema(cx, e)?,
        _ if start > 0 && matches!(&follow[start - 1].elem, Follow::Call(..)) => {
            let Follow::Call(PropertyAccessKind::Dot | PropertyAccessKind::SafeDot, name, args) =
                &follow[start - 1].elem
            else {
                return None;
            };
            let recv = cx.eval(&Expression::Base {
                term: Box::new(term.clone()),
                follow: follow[..start - 1].to_vec().into_boxed_slice(),
            });
            let mut result = None;
            for r in &recv {
                if matches!(r, St::Null) {
                    continue;
                }
                let (St::Obj(path) | St::New(path)) = r else {
                    return None;
                };
                let schema = return_schema(cx.c.sem.ty(path)?, name, args)?;
                if result.is_some_and(|ty| ty != schema) {
                    return None;
                }
                result = Some(schema);
            }
            result?
        }
        _ => {
            let fi = cx.resolve_field(&Expression::Base {
                term: Box::new(term.clone()),
                follow: follow[..start].to_vec().into_boxed_slice(),
            })?;
            let f = &cx.c.fields[fi];
            let base = cx.c.list_schemas.get(&(f.owner.clone(), f.name.clone()))?;
            if f.owner == "/datum/entry" && f.name == "args" && start == 1 {
                cx.c.entry_args.at(term.location).unwrap_or(base)
            } else {
                base
            }
        }
    };
    for step in &follow[start..] {
        if let Follow::Index(_, ix) = &step.elem {
            if let [super::super::field_annotation::Alt::Record(fields)] = ty.non_null().as_slice()
            {
                let Term::String(key) = ix.as_term()? else {
                    return None;
                };
                ty = &fields.iter().find(|(k, _)| k == key || k == "*")?.1;
            } else if matches!(ty.non_null().first(), Some(super::super::field_annotation::Alt::Tuple(_))) {
                let Term::Int(index) = ix.as_term()? else {
                    return None;
                };
                ty = tuple_column(ty, *index)?;
            } else {
                ty = indexed(ty, &cx.eval(ix))?;
            }
        } else if !matches!(
            ty.non_null().as_slice(),
            [super::super::field_annotation::Alt::List(..)
                | super::super::field_annotation::Alt::Json]
        ) {
            return None;
        }
    }
    Some(ty)
}

/// A numeric list index reads a position (a key on an associative list).
/// Numeric alist indices are ordinary keys. If the index can do either,
/// only propagate an element type when both reads have the same shape.
fn indexed<'a>(
    ty: &'a super::super::field_annotation::Ty,
    index: &[St],
) -> Option<&'a super::super::field_annotation::Ty> {
    use super::super::field_annotation::Alt;
    match ty.non_null().as_slice() {
        // Indexing a JSON container can yield a scalar, null or another
        // JSON container. It cannot yield a DM reference or a type path.
        [Alt::Json] => Some(ty),
        [Alt::Alist(_, v)] => Some(v),
        [Alt::List(Some(k), None)] => Some(k),
        [Alt::List(Some(k), Some(v))] => {
            if k == v {
                return Some(k);
            }
            let mut positional = false;
            let mut associated = false;
            for kind in index {
                match kind {
                    St::Null => (),
                    St::Num => positional = true,
                    St::Text
                    | St::Path
                    | St::Obj(_)
                    | St::New(_)
                    | St::Proc
                    | St::Res
                    | St::List(_) => associated = true,
                    _ => return None,
                }
            }
            match (positional, associated) {
                (true, false) => Some(k),
                (false, true) => Some(v),
                _ => None,
            }
        }
        _ => None,
    }
}

/// Narrow only calls resolved to native list producers, not user overrides.
/// typesof also accepts a procedure selector, handled separately below.
pub(super) fn builtin_elements(cx: &ProcCx<'_, '_>, name: &str) -> Option<&'static str> {
    let kind = match name {
        "splittext" | "splittext_char" | "flist" | "icon_states" => "text",
        "rgb2num" => "num",
        "block" => "/turf",
        "view" | "oview" | "range" | "orange" => "/atom",
        "hearers" | "ohearers" | "viewers" | "oviewers" => "/mob",
        _ => return None,
    };
    cx.owner
        .get_proc(name)
        .or_else(|| cx.c.sem.objtree.root().get_proc(name))
        .is_some_and(|p| p.is_builtin())
        .then_some(kind)
}

pub(super) fn iteration(cx: &ProcCx<'_, '_>, l: &Expression, associated: bool) -> Option<Vec<St>> {
    use super::super::field_annotation::Alt;
    // A datum's host-owned vars collection enumerates names, independent
    // of the types of their values. Never assume this for a user list
    // merely called vars or for an unresolved receiver.
    if !associated {
        if let Expression::Base { term, follow } = l {
            if let Some((last, prefix)) = follow.split_last() {
                if matches!(&last.elem, Follow::Field(PropertyAccessKind::Dot | PropertyAccessKind::SafeDot, n) if n == "vars")
                {
                    let receiver = cx.eval(&Expression::Base {
                        term: term.clone(),
                        follow: prefix.to_vec().into_boxed_slice(),
                    });
                    let mut refs = receiver
                        .iter()
                        .filter(|r| !matches!(r, St::Null))
                        .peekable();
                    if refs.peek().is_some()
                        && refs.all(|r| match r {
                            St::Obj(t) | St::New(t) => {
                                cx.c.sem
                                    .ty(t)
                                    .and_then(|ty| ty.get_var_declaration("vars"))
                                    .is_some_and(|v| v.location.is_builtins())
                            }
                            _ => false,
                        })
                    {
                        return Some(vec![St::Text]);
                    }
                }
            } else if matches!(&term.elem, Term::Ident(n) if n=="vars")
                && !cx.locals.contains_key("vars")
                && cx
                    .owner
                    .get_var_declaration("vars")
                    .is_some_and(|v| v.location.is_builtins())
            {
                return Some(vec![St::Text]);
            }
        }
    }
    if let Some(schema) = collection_schema(cx, l) {
        match schema.non_null().as_slice() {
            // JSON object keys are text and array elements are themselves
            // JSON. A successful .Copy() cannot introduce references.
            [Alt::Json] => return ProcCx::schema_values(schema),
            [Alt::Nested(leaf)] => {
                let mut values = ProcCx::schema_values(leaf)?;
                values.push(St::List(None));
                return Some(values);
            }
            [Alt::Record(_)] if !associated => return Some(vec![St::Text]),
            [Alt::Record(fields)] if associated => {
                return union_of_values(fields.iter().map(|(_, ty)| ty));
            }
            [Alt::Tuple(items)] if !associated => return union_of_values(items.iter()),
            [Alt::List(Some(k), _)] | [Alt::Alist(k, _)] if !associated => {
                return ProcCx::schema_values(k);
            }
            [Alt::List(_, Some(v))] | [Alt::Alist(_, v)] if associated => {
                return ProcCx::schema_values(v);
            }
            _ => {}
        }
    }
    if !associated {
        let mut vals = cx.eval(l);
        vals.retain(|v| !matches!(v, St::Null));
        if let [St::List(Some(t))] = vals.as_slice() {
            return Some(vec![St::Obj(t.clone()), St::Null]);
        }
    }
    match l.as_term()? {
        Term::List(items) if !items.is_empty() => {
            let mut elems = Vec::new();
            for item in items.iter() {
                let key = match item {
                    Expression::AssignOp {
                        op: AssignOp::Assign,
                        lhs,
                        rhs,
                    } => {
                        if associated {
                            rhs.as_ref()
                        } else if matches!(lhs.as_term(), Some(Term::Ident(_))) {
                            if !elems.contains(&St::Text) {
                                elems.push(St::Text);
                            }
                            continue;
                        } else {
                            lhs.as_ref()
                        }
                    }
                    _ if associated => return None,
                    _ => item,
                };
                for value in cx.eval(key) {
                    if !elems.contains(&value) {
                        elems.push(value);
                    }
                }
            }
            Some(elems)
        }
        Term::Call(name, _) if !associated && builtin_elements(cx, name).is_some() => {
            Some(vec![match builtin_elements(cx, name)? {
                "num" => St::Num,
                "text" => St::Text,
                path => St::Obj(path.into()),
            }])
        }
        // The strict pass does not consult source collection annotations.
        // A literal type root is independently sufficient for native typesof.
        Term::Call(name, args)
            if !associated
                && name == "typesof"
                && !args.is_empty()
                && cx
                    .owner
                    .get_proc(name)
                    .or_else(|| cx.c.sem.objtree.root().get_proc(name))
                    .is_some_and(|p| p.ty().is_root() && p.is_builtin())
                && args.iter().all(|arg| {
                    matches!(arg.as_term(), Some(Term::Prefab(p))
                    if prefab_abs(p).is_some_and(|path| cx.c.sem.ty(&path).is_some()))
                }) =>
        {
            Some(vec![St::Path])
        }
        _ => None,
    }
}

/// Iteration visits every position. Reject the entire projection if even one
/// column has no contract, or if the collection is empty.
pub(super) fn union_of_values<'a>(
    types: impl Iterator<Item = &'a super::super::field_annotation::Ty>,
) -> Option<Vec<St>> {
    let mut values = Vec::new();
    for ty in types {
        for value in ProcCx::schema_values(ty)? {
            if !values.contains(&value) {
                values.push(value);
            }
        }
    }
    (!values.is_empty()).then_some(values)
}

pub(super) fn apply_annotations(
    code: &Block,
    lines: &HashMap<u32, String>,
    locals: &mut HashMap<String, Local<'_>>,
) {
    for st in code.iter() {
        declaration(&st.elem, st.location.line, &mut |name, line, _, _| {
            let Some(text) = lines.get(&line) else { return };
            let Some(local) = locals.get_mut(name) else {
                return;
            };
            if local.redeclared {
                if let Some(decl) = parameter_contracts::inline_decl(text, name) {
                    local
                        .scope_annotations
                        .get_or_insert_with(Default::default)
                        .insert(line, decl);
                }
                return;
            }
            if local.param {
                return;
            }
            if let Some(body) = parameter_contracts::inline_annotation(text, name) {
                let Some(d) = decl_of_annotation(body) else {
                    return;
                };
                use super::super::field_annotation::Alt;
                local.schema = super::super::field_annotation::parse(body)
                    .ok()
                    .map(|ann| ann.ty)
                    .filter(|ty| {
                        ty.0.iter().any(|a| {
                            matches!(
                                a,
                                Alt::List(..)
                                    | Alt::Alist(..)
                                    | Alt::Nested(_)
                                    | Alt::Json
                                    | Alt::Tuple(..)
                                    | Alt::Record(..)
                            )
                        })
                    })
                    .filter(field_contracts::complete);
                if let Some(scopes) = &mut local.collection_scopes {
                    if let Some(schema) = local.schema.take() {
                        scopes.insert(line, schema);
                    }
                    return;
                }
                if matches!(d, Decl::Untyped(Some(InitKind::Path))) {
                    use super::super::field_annotation::parse;
                    local.path_scope = parse(body)
                        .ok()
                        .and_then(|a| match a.ty.non_null().as_slice() {
                            [Alt::Path(Some(scope))] => Some(scope.clone()),
                            _ => None,
                        })
                        .or_else(|| match &local.declared {
                            Some(Decl::Obj(scope)) => Some(scope.clone()),
                            _ => None,
                        });
                }
                local.declared = Some(d);
            }
        });
    }
}

pub(super) fn check(c: &Census<'_>) -> usize {
    let mut missing = 0;
    let rows = c
        .local_contracts
        .as_ref()
        .expect("local coverage requested")
        .borrow();
    for row in rows.lines() {
        let cols: Vec<_> = row.split('\t').collect();
        let values = cols[8];
        let cause = if cols[7] == "shadow" {
            "conflicting declarations"
        } else if cols[7] == "unproven-elements" {
            "unproven collection mutations"
        } else if cols[7] == "host" {
            "external writer"
        } else if values.contains('?') || values.is_empty() || values == "null" {
            "unresolved type"
        } else if values
            .split('|')
            .any(|v| matches!(v, "list" | "/list" | "/alist" | "list/list" | "list/alist"))
        {
            "unresolved elements"
        } else {
            continue;
        };
        eprintln!(
            "{}:{}: local {}: {cause} ({values})",
            cols[0], cols[1], cols[5]
        );
        missing += 1;
    }
    for site in &c.sites {
        if site.stage == "local" && site.verdict != Verdict::Proven {
            eprintln!(
                "{}:{}: {}: {}",
                site.file,
                site.line,
                site.target,
                verdict_label(site.verdict)
            );
            missing += 1;
        }
    }
    eprintln!("local contracts: {missing} incomplete or unproved");
    missing
}
/// A generated client verb forwards its fixed input vector exactly once.
/// Check the complete body: any extra statement could mutate args or the
/// local copy. Ordinary procs can receive surplus arguments, and a variadic
/// verb or an unknown parameter supplies no finite element domain.
fn forwarded_arguments(cx: &ProcCx<'_, '_>, code: &Block) -> Option<(String, Vec<St>)> {
    if cx.c.strict.is_some() || cx.owner_path() != "/client" || cx.locals.contains_key("args") {
        return None;
    }
    let verb = cx.proc_name.strip_prefix("__avd_")?;
    let local = forwarding_local(code, verb)?;
    let proc = cx.owner.get_proc(&cx.proc_name)?;
    if proc.index() != cx.ordinal {
        return None;
    }
    let mut kinds = vec![St::Null];
    for p in proc.get().parameters.iter() {
        if p.name == "..." {
            return None;
        }
        let d = cx.c.parameter_annotations.get(p);
        // "in choices" limits a verb argument to the keys of that list.
        // Never transfer this rule to ordinary internal proc calls.
        let inputs = if d == Decl::Untyped(None) {
            iteration(cx, p.in_list.as_ref()?, false)?
        } else {
            sts_of_decl(&d, Reason::UntypedParam)
        };
        if inputs.is_empty() {
            return None;
        }
        for kind in inputs {
            if matches!(kind, St::Unk(_) | St::List(None)) {
                return None;
            }
            kinds.push(kind);
        }
    }
    Some((local.to_owned(), kinds))
}

fn forwarding_local<'a>(code: &'a Block, verb: &str) -> Option<&'a str> {
    let mut statements = code
        .iter()
        .map(|s| &s.elem)
        .skip_while(|s| matches!(s, Statement::Setting { .. }));
    let Statement::Var(v) = statements.next()? else {
        return None;
    };
    let Term::List(prefix) = v.value.as_ref()?.as_term()? else {
        return None;
    };
    let [user, path] = prefix.as_ref() else {
        return None;
    };
    let Term::Prefab(root) = path.as_term()? else {
        return None;
    };
    if !matches!(user.as_term(), Some(Term::Ident(n)) if n == "usr")
        || prefab_abs(root)? != format!("/datum/admin_verb/{verb}")
    {
        return None;
    }
    let Statement::Expr(Expression::AssignOp {
        op: AssignOp::AddAssign,
        lhs,
        rhs,
    }) = statements.next()?
    else {
        return None;
    };
    if !matches!(lhs.as_term(), Some(Term::Ident(n)) if n.as_str() == v.name.as_str())
        || !matches!(rhs.as_term(), Some(Term::Ident(n)) if n == "args")
    {
        return None;
    }
    let Statement::Expr(Expression::Base { term, follow }) = statements.next()? else {
        return None;
    };
    let [call] = follow.as_ref() else { return None };
    let Follow::Call(PropertyAccessKind::Dot, name, args) = &call.elem else {
        return None;
    };
    let [arg] = args.as_ref() else { return None };
    let Term::Call(pack, values) = arg.as_term()? else {
        return None;
    };
    if statements.next().is_some()
        || !matches!(&term.elem, Term::Ident(n) if n == "SSadmin_verbs")
        || name != "dynamic_invoke_verb"
        || pack != "arglist"
        || !matches!(values.as_ref(), [e] if matches!(e.as_term(), Some(Term::Ident(n)) if n.as_str() == v.name.as_str()))
    {
        return None;
    }
    Some(v.name.as_str())
}

/// A bare local may preserve the exact recursive type of a single
/// producer. This only starts a search: proposals still checks the
/// initializer, all mutations and the source schema.
fn slot_alias(local: &Local<'_>, c: &Census<'_>) -> bool {
    if local.declared.is_some() {
        return false;
    }
    if let Some(kinds) = &local.loop_elem {
        return local.assigns.is_empty() && kinds.contains(&St::List(None));
    }
    let [expr] = &local.assigns[..] else {
        return false;
    };
    if !local.written {
        let method = match expr {
            Expression::Base { term, follow } => match follow.last().map(|f| &f.elem) {
                Some(Follow::Call(_, name, _)) => Some(name.as_str()),
                Some(Follow::Field(_, field)) => return c.collection_fields.contains(field.as_str()),
                None => match &term.elem {
                    Term::Ident(field) => return c.collection_fields.contains(field.as_str()),
                    Term::Call(name, _) => Some(name.as_str()),
                    _ => None,
                },
                _ => None,
            },
            _ => None,
        };
        if method.is_some_and(|name| c.collection_results.contains(name)) {
            return true;
        }
    }
    if let Some((name, _)) = crate::sem::ast::as_call(expr) {
        return c
            .sem
            .objtree
            .root()
            .get_proc_declaration(name)
            .is_some_and(|d| {
                matches!(
                    c.result_params.get(&d.location),
                    Some(annotate_returns::Projection::Param(_))
                )
            });
    }
    matches!(expr, Expression::Base { follow, .. }
        if matches!(follow.last().map(|f| &f.elem), Some(Follow::Index(..))))
}

/// A return such as param(value)|/datum keeps the argument's nested
/// record shape. The other branches must be scalar or instance values;
/// a second unknown collection would lose the element proof.
fn parameter_result(
    cx: &ProcCx<'_, '_>,
    expr: &Expression,
) -> Option<super::super::field_annotation::Ty> {
    use super::super::field_annotation::Alt;
    let (name, args) = crate::sem::ast::as_call(expr)?;
    if args.iter().any(|arg| {
        matches!(arg, Expression::AssignOp { .. })
            || matches!(arg.as_term(), Some(Term::Call(n,_)) if n == "arglist")
    }) {
        return None;
    }
    let target = cx
        .owner
        .get_proc(name)
        .or_else(|| cx.c.sem.objtree.root().get_proc(name))?;
    if !target.ty().is_root() {
        return None;
    }
    let d = target.ty().get_proc_declaration(name)?;
    let &annotate_returns::Projection::Param(index) = cx.c.result_params.get(&d.location)? else {
        return None;
    };
    let mut ty = collection_schema(cx, args.get(index)?)?.clone();
    for kind in result_values(&cx.c.return_contract(d)?) {
        let arm = match kind {
            St::Num => Alt::Num,
            St::Text => Alt::Text,
            St::Null => Alt::Null,
            St::Path => Alt::Path(None),
            St::Obj(path) if path != "/list" && path != "/alist" => Alt::Obj(path),
            _ => return None,
        };
        if !ty.0.contains(&arm) {
            ty.0.push(arm);
        }
    }
    Some(ty)
}

pub(super) fn needs_inference(l: &Local<'_>, c: &Census<'_>) -> bool {
    !l.param
        && !l.redeclared
        && l.schema.is_none()
        && (matches!(l.declared, Some(Decl::List(None) | Decl::Alist)) || slot_alias(l, c))
}

/// Derive schemas in independent rounds. A candidate needs evidence for
/// every direct assignment and mutation. Keep the original tuple/record
/// schema on borrowed rows so that indexing preserves the slot type.
pub(super) fn infer(cx: &mut ProcCx<'_, '_>, code: &Block) -> bool {
    if cx.c.strict.is_some() || !cx.locals.values().any(|local| needs_inference(local, cx.c)) {
        return false;
    }
    let mut changed = false;
    for ((name, line), (body, _)) in proposals(cx, code, None, true) {
        let Some(local) = cx.locals.get_mut(&name) else {
            continue;
        };
        let Ok(ann) = super::super::field_annotation::parse(&body) else {
            continue;
        };
        if let Some(rows) = &mut local.collection_scopes {
            rows.insert(line, ann.ty);
        } else {
            local.schema = Some(ann.ty);
        }
        changed = true;
    }
    changed
}

fn proposals(
    cx: &ProcCx<'_, '_>,
    code: &Block,
    forwarded: Option<&(String, Vec<St>)>,
    infer: bool,
) -> HashMap<(String, u32), (String, bool)> {
    use super::super::field_annotation::{Alt, Ty, parse, spelling};
    let mut sources: HashMap<(String, u32), Ty> = HashMap::new();
    let mut blocked = HashSet::<String>::new();
    let mut modified = HashSet::<String>::new();
    let mut evidence: HashMap<(String, u32), field_contracts::Elements> = HashMap::new();
    let mut names = HashSet::new();
    for (name, local) in &cx.locals {
        if local.param
            || local.redeclared
            || !(matches!(local.declared, Some(Decl::List(None) | Decl::Alist))
                || slot_alias(local, cx.c)
                || local
                    .schema
                    .as_ref()
                    .is_some_and(|s| s.0 == [super::super::field_annotation::Alt::Json]))
        {
            continue;
        }
        names.insert(name.as_str());
    }
    if names.is_empty() {
        return HashMap::new();
    }
    // Resolve every initializer at its lexical location. Evaluating the
    // procedure-wide assignment bag first mixed same-named loop variables.
    walk_narrowed(code, cx, &mut |st, _| {
        let mut initializer = |name: &str, value: Option<&Expression>| {
            if names.contains(name) {
                let row = evidence
                    .entry((name.to_owned(), scoped_line(cx, name)))
                    .or_default();
                if let Some(expr) = value {
                    let schema = schema_at(&cx.locals[name], scoped_line(cx, name));
                    if infer || slot_alias(&cx.locals[name], cx.c)
                        || schema.is_some_and(|s| matches!(s.non_null().first(), Some(Alt::Tuple(_))))
                    {
                        let source = collection_schema(cx, expr).cloned()
                            .or_else(|| parameter_result(cx, expr));
                        if let Some(source) = source {
                            sources.insert((name.to_string(), scoped_line(cx, name)), source);
                        }
                    }
                    if schema.is_some_and(|s| matches!(s.non_null().as_slice(),
                        [Alt::List(Some(element), None)] if matches!(element.0.as_slice(), [Alt::Tuple(_)]))) {
                        field_contracts::table_literal(row, cx, expr);
                    } else {
                        row.direct(cx, expr);
                    }
                }
            }
        };
        let decl = match st {
            Statement::ForLoop {
                init: Some(init), ..
            } => &**init,
            other => other,
        };
        match decl {
            Statement::Var(v) => initializer(&v.name, v.value.as_ref()),
            Statement::ForList(fl) if names.contains(fl.name.as_str()) => {
                use super::super::field_annotation::Alt;
                let row = evidence
                    .entry((fl.name.to_string(), scoped_line(cx, &fl.name)))
                    .or_default();
                let schema = fl
                    .in_list
                    .as_ref()
                    .and_then(|source| collection_schema(cx, source));
                let slot = schema.and_then(|ty| match ty.non_null().as_slice() {
                    [Alt::Json] => Some(ty),
                    [Alt::List(Some(element), _) | Alt::Alist(element, _)] => Some(element.as_ref()),
                    _ => None,
                });
                let name = fl.name.as_str();
                if let Some(element) = slot {
                    if infer || slot_alias(&cx.locals[name], cx.c) {
                        let key = (name.to_string(), scoped_line(cx, name));
                        if sources.insert(key, element.clone()).is_some() {
                            blocked.insert(name.to_string());
                        }
                    }
                    row.adopt(element);
                } else if let Some(items) = fl.in_list.as_ref().and_then(|e| match e.as_term()? {
                    Term::List(items) if !items.is_empty()
                        && items.iter().all(|item| matches!(item.as_term(), Some(Term::List(_)))) => Some(items),
                    _ => None,
                }) {
                    // Each positional literal contributes one complete row.
                    // Associative entries iterate their keys, so reject them.
                    for item in items.iter() {
                        row.direct(cx, item);
                    }
                } else {
                    blocked.insert(name.to_string());
                    row.unknown_source = true;
                }
            }
            Statement::Vars(vars) => {
                for v in vars {
                    initializer(&v.name, v.value.as_ref());
                }
            }
            _ => {}
        }
        if let Statement::ForKeyValue(fk) = st {
            blocked.insert(fk.key.to_string());
            blocked.insert(fk.value.to_string());
        }
        if let Statement::ForRange(fr) = st {
            blocked.insert(fr.name.to_string());
        }
        for expr in stmt_all_exprs(st) {
            walk_stores(expr, &mut |x| match x {
                Expression::BinaryOp {
                    op: BinaryOp::RShift,
                    rhs,
                    ..
                } => {
                    if let Some(Term::Ident(n)) = rhs.as_term() {
                        blocked.insert(n.to_string());
                    }
                }
                Expression::AssignOp { op, lhs, rhs } => {
                    let Expression::Base { term, follow } = lhs.as_ref() else {
                        return;
                    };
                    let Term::Ident(name) = &term.elem else {
                        return;
                    };
                    if !names.contains(name.as_str()) {
                        return;
                    }
                    modified.insert(name.to_string());
                    if follow.len() > 1 {
                        blocked.insert(name.to_string());
                    }
                    let row = evidence
                        .entry((name.to_string(), scoped_line(cx, name)))
                        .or_default();
                    match follow.as_ref() {
                        [] => match op {
                            AssignOp::Assign | AssignOp::AssignInto | AssignOp::OrAssign => {
                                row.direct(cx, rhs)
                            }
                            AssignOp::AddAssign
                                if forwarded.is_some_and(|(local, _)| local == name.as_str()) =>
                            {
                                row.append_arguments(&forwarded.unwrap().1);
                            }
                            AssignOp::AddAssign
                            | AssignOp::BitOrAssign
                            | AssignOp::BitXorAssign => row.append(cx, rhs),
                            _ => {}
                        },
                        [f] => {
                            if let Follow::Index(_, key) = &f.elem {
                                // A numeric counter update writes a number, not a
                                // nested collection. Keep checking every key and
                                // every other assignment against the declared map.
                                let counter =
                                    matches!(op, AssignOp::AddAssign | AssignOp::SubAssign)
                                        && matches!(cx.eval(rhs).as_slice(), [St::Num])
                                        && schema_at(
                                            &cx.locals[name.as_str()],
                                            scoped_line(cx, name),
                                        )
                                        .and_then(|ty| indexed(ty, &cx.eval(key)))
                                        .is_some_and(
                                            |value| {
                                                value.0
                                                    == [super::super::field_annotation::Alt::Num]
                                            },
                                        );
                                if counter || matches!(op, AssignOp::Assign | AssignOp::OrAssign) {
                                    row.index(
                                        cx,
                                        key,
                                        rhs,
                                        matches!(
                                            cx.locals[name.as_str()].declared,
                                            Some(Decl::Alist)
                                        ),
                                    );
                                } else if matches!(
                                    op,
                                    AssignOp::AddAssign
                                        | AssignOp::BitOrAssign
                                        | AssignOp::BitXorAssign
                                ) {
                                    row.index_append(
                                        cx,
                                        key,
                                        rhs,
                                        matches!(
                                            cx.locals[name.as_str()].declared,
                                            Some(Decl::Alist)
                                        ),
                                    );
                                } else {
                                    row.unknown_source = true;
                                }
                            }
                        }
                        _ => {}
                    }
                }
                Expression::Base { term, follow } => {
                    if let Term::Ident(n) = &term.elem {
                        if names.contains(n.as_str()) {
                            for f in follow.iter() {
                                match &f.elem {
                                    Follow::Unary(
                                        UnaryOp::Reference
                                        | UnaryOp::PreIncr
                                        | UnaryOp::PostIncr
                                        | UnaryOp::PreDecr
                                        | UnaryOp::PostDecr,
                                    ) => {
                                        blocked.insert(n.to_string());
                                    }
                                    Follow::Call(_, m, _)
                                        if !matches!(m.as_str(), "Copy" | "Find" | "Join") =>
                                    {
                                        modified.insert(n.to_string());
                                    }
                                    _ => {}
                                }
                            }
                        }
                        if let (Some(row), Some(Follow::Call(_, method, args))) = (
                            evidence.get_mut(&(n.to_string(), scoped_line(cx, n))),
                            follow.first().map(|x| &x.elem),
                        ) {
                            if method == "Add" || method == "Insert" {
                                for arg in args.iter().skip(usize::from(method == "Insert")) {
                                    row.append(cx, arg);
                                }
                            }
                        }
                    }
                }
                _ => {}
            });
        }
    });
    evidence
        .into_iter()
        .filter_map(|((name, line), row)| {
            let local = &cx.locals[&name];
            // A typed list read aliases the existing tuple. Its initializer
            // is not a fresh tuple literal and cannot supply literal rows.
            // Keep every variant so tuple_column can check their agreement.
            let tuple_alias = matches!(local.declared, Some(Decl::List(None)))
                && matches!(local.assigns.as_slice(), [Expression::Base { follow, .. }]
                    if matches!(follow.last().map(|f| &f.elem), Some(Follow::Index(..) | Follow::Field(..))))
                && sources.get(&(name.clone(), line)).is_some_and(|ty| {
                    let arms = ty.non_null();
                    !arms.is_empty() && arms.iter().all(|arm| matches!(arm, Alt::Tuple(_)))
                });
            if slot_alias(local, cx.c) || tuple_alias {
                // A read from a source such as list(text = json|path) does
                // not construct a new list. Preserve the whole slot type,
                // including any scalar arms. A modified or untrusted alias
                // cannot claim the producer's contract.
                let prove = || -> Option<String> {
                    if blocked.contains(&name) || modified.contains(&name) {
                        return None;
                    }
                    let source = sources.get(&(name.clone(), line))?;
                    if !field_contracts::complete(source)
                        || !source.0.iter().any(|a| {
                            matches!(
                                a,
                                Alt::Json
                                    | Alt::List(..)
                                    | Alt::Tuple(_)
                                    | Alt::Record(_)
                                    | Alt::Alist(..)
                                    | Alt::Nested(_)
                            )
                        })
                    {
                        return None;
                    }
                    let kinds = ProcCx::schema_values(source)?;
                    let actual = cx.local_st(&name, local);
                    if !actual.iter().any(|s| matches!(s, St::List(_)))
                        || actual
                            .iter()
                            .any(|s| matches!(s, St::Unk(_)) || !kinds.contains(s))
                    {
                        return None;
                    }
                    let text = spelling(source)?;
                    (parse(&text).ok()?.ty == *source).then_some(text)
                };
                if let Some(schema) = schema_at(local, line) {
                    if infer {
                        return None;
                    }
                    let verified = prove().is_some_and(|s| spelling(schema).as_ref() == Some(&s));
                    return Some(((name, line), (String::new(), verified)));
                }
                return infer
                    .then(prove)
                    .flatten()
                    .map(|body| ((name, line), (body, true)));
            }
            if let Some(schema) = schema_at(local, line) {
                return (!infer)
                    .then(|| ((name, line), (String::new(), row.admitted(schema, cx.c))));
            }
            if infer {
                if blocked.contains(&name) {
                    return None;
                }
                if !modified.contains(&name) {
                    if let Some(source) = sources.get(&(name.clone(), line)) {
                        if field_contracts::complete(source)
                            && row.admitted(source, cx.c)
                            && matches!(
                                source.non_null().as_slice(),
                                [Alt::Record(_)
                                    | Alt::Tuple(_)
                                    | Alt::List(..)
                                    | Alt::Alist(..)
                                    | Alt::Nested(_)]
                            )
                        {
                            let text = spelling(source)?;
                            if parse(&text).ok()?.ty == *source {
                                return Some(((name, line), (text, true)));
                            }
                        }
                    }
                }
            }
            let proposal = row.candidate(matches!(cx.locals[&name].declared, Some(Decl::Alist)))?;
            if infer || forwarded.is_some_and(|(local, _)| local == &name) {
                let schema = super::super::field_annotation::parse(&proposal).ok()?.ty;
                if !row.admitted(&schema, cx.c) {
                    return None;
                }
            }
            Some(((name, line), (proposal, true)))
        })
        .collect()
}

fn same_local(e: &Expression, name: &str) -> bool {
    crate::sem::ast::as_ident(crate::sem::ast::strip_parens(e)) == Some(name)
}

/// A local list can start out null and be initialized on first use. Track
/// this within its lexical block. The separate whole-body check rules out
/// assignments that could invalidate the fact, including loop rebinding.
fn list_guard(expr: &Expression, name: &str, positive: bool) -> bool {
    use crate::sem::ast::{as_ident, strip_parens};
    let same = |e: &Expression| as_ident(strip_parens(e)) == Some(name);
    match expr {
        Expression::BinaryOp { op, lhs, rhs }
            if (*op == BinaryOp::And && positive) || (*op == BinaryOp::Or && !positive) =>
        {
            list_guard(lhs, name, positive) || list_guard(rhs, name, positive)
        }
        Expression::Base { term, follow }
            if follow
                .iter()
                .all(|f| matches!(f.elem, Follow::Unary(UnaryOp::Not))) =>
        {
            let holds = positive == follow.len().is_multiple_of(2);
            match &term.elem {
                Term::Expr(inner) => list_guard(inner, name, holds),
                Term::Ident(n) => holds && n == name,
                Term::Call(n, args) => match (n.as_str(), args.as_ref()) {
                    ("length" | "islist", [e]) => holds && same(e),
                    ("isnull", [e]) => !holds && same(e),
                    ("istype", [e, path]) => {
                        holds
                            && same(e)
                            && matches!(path.as_term(),Some(Term::Prefab(p)) if prefab_abs(p).as_deref()==Some("/list"))
                    }
                    _ => false,
                },
                _ => false,
            }
        }
        _ => false,
    }
}

pub(super) fn list_ready(cx: &ProcCx<'_, '_>, name: &str, target: &Expression) -> bool {
    if cx.c.strict.is_some() {
        return false;
    }
    let Some(local) = cx.locals.get(name) else {
        return false;
    };
    if local.param || local.redeclared || local.collection_scopes.is_some() {
        return false;
    }
    let Some(code) = cx
        .owner
        .get()
        .procs
        .get(&cx.proc_name)
        .and_then(|p| p.value.get(cx.ordinal))
        .and_then(|v| v.code.as_ref())
    else {
        return false;
    };
    let fresh = |e: &Expression| cx.fresh_list(e);
    let mut todo = vec![code];
    while let Some(block) = todo.pop() {
        for st in block.iter() {
            match &st.elem {
                Statement::Goto(_) => return false,
                Statement::ForList(fl) if fl.name.as_str() == name => return false,
                Statement::ForRange(fr) if fr.name.as_str() == name => return false,
                Statement::ForKeyValue(fk)
                    if fk.key.as_str() == name || fk.value.as_str() == name =>
                {
                    return false;
                }
                _ => {}
            }
            todo.extend(crate::sem::ast::stmt_blocks(&st.elem));
        }
    }
    let mut stable = true;
    crate::sem::ast::walk_block(code, &mut |e, _| match e {
        Expression::AssignOp { op, lhs, rhs } if same_local(lhs, name) => {
            if !is_list_op(*op)
                && !(matches!(op, AssignOp::Assign | AssignOp::OrAssign) && fresh(rhs))
            {
                stable = false;
            }
        }
        Expression::BinaryOp {
            op: BinaryOp::RShift,
            rhs,
            ..
        } if same_local(rhs, name) => stable = false,
        Expression::Base { term, follow }
            if matches!(&term.elem,Term::Ident(n) if n==name)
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
            stable = false
        }
        _ => {}
    });
    if !stable {
        return false;
    }
    fn visit(block: &Block, name: &str, target: &Expression, mut ready: bool) -> (bool, bool) {
        let mut proved = false;
        for st in block.iter() {
            match &st.elem {
                Statement::Expr(e) => {
                    if std::ptr::eq(e, target) {
                        proved = ready;
                    }
                    if matches!(e,Expression::AssignOp {op:AssignOp::Assign|AssignOp::OrAssign,lhs,..} if same_local(lhs,name))
                    {
                        ready = true;
                    }
                }
                Statement::If { arms, else_arm } if arms.len() == 1 => {
                    let (test, body) = &arms[0];
                    let yes = ready || list_guard(&test.elem, name, true);
                    let no = ready || list_guard(&test.elem, name, false);
                    let (proved_yes, after_yes) = visit(body, name, target, yes);
                    let (proved_no, after_no) = else_arm
                        .as_ref()
                        .map_or((false, no), |other| visit(other, name, target, no));
                    proved |= proved_yes || proved_no;
                    ready = (after_yes || exits(body))
                        && (after_no || else_arm.as_ref().is_some_and(exits));
                }
                Statement::ForList(fl) => {
                    let iterates = fl.in_list.as_ref().is_some_and(|e| same_local(e, name));
                    for body in crate::sem::ast::stmt_blocks(&st.elem) {
                        proved |= visit(body, name, target, ready || iterates).0;
                    }
                }
                _ => {
                    for body in crate::sem::ast::stmt_blocks(&st.elem) {
                        proved |= visit(body, name, target, ready).0;
                    }
                }
            }
        }
        (proved, ready)
    }
    visit(code, name, target, false).0
}
