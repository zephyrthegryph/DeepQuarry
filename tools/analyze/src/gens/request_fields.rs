//! `analyze gen request_fields` -> `code/engine/_generated/request_fields.dm`.
//!
//! The fields a request is opened with (runtime/docs/typed_contracts.md section 8, change 4): `R.request_set(answerer = M, timeout = 30
//! SECONDS, ...)`, one proc per request type that declares fields, with one named parameter per field the type can be opened with (its
//! parent's, in the parent's order, then its own), each written by its own statement. `open_request()` passes its named arguments
//! straight to it, so each argument is bound to its own field by the language (and by `runtime/crates/type-infer`, which binds a
//! named-argument package entry by entry), where `request_open()` used to loop over a list and write each name through
//! `set_var_by_name()`, which joined every argument of every request into every field.
//!
//! A null argument leaves the field's default, as before. Each parameter is declared as its field is (`turf/goal`, `list/headers`, `body as
//! text|null`), so a call's arguments are judged against the field's type where they are written (the typed-locations census trusts a
//! parameter whose every argument it proved: `field_census.rs`, `ParamTrust`), and each body statement is a plain store. A field a relation
//! declares (`ref_one()`, `owns_one()`) is written through `rel_set()`. The engine's own fields (`owner`, `handler`, `valid`, `outcome`,
//! `opened_at`, `answerer_expected`, `kept_by_op`) are not parameters: `request_open()` sets them, `valid` from its own argument. Nor is a
//! proc-ref slot field (`lints::proc_slots::slot_fields`): the request type's slot proc fills it. A field list
//! made at run time (an op's `asks()` step, an ask sequence) is written by name through `request_set_by_name()` (`requests.dm`), whose
//! `set_var_by_name()` is the by-name boundary.

use std::collections::BTreeMap;

use crate::sem::gen::{GenCx, GenOut, Generator};

struct RequestFields;

/// The root of the request kinds.
const ROOT: &str = "/datum/request";

/// Fields the engine sets itself (`request_open()`), never a caller.
const ENGINE: &[&str] = &["owner", "handler", "valid", "outcome", "opened_at", "answerer_expected", "kept_by_op"];

impl Generator for RequestFields {
    fn name(&self) -> &'static str {
        "request_fields"
    }

    fn stage(&self) -> u8 {
        1
    }

    fn output(&self) -> &'static str {
        "request_fields.dm"
    }

    fn generate(&self, cx: &GenCx, out: &mut GenOut) {
        let Some(sem) = cx.sem() else {
            out.diag("code/engine/_generated/request_fields.dm", 0, "the semantic model is unavailable: no request setters generated");
            return;
        };
        let test_types = crate::sem::gen::test_only_types(cx.tree);
        // A proc-ref slot field (`lints::proc_slots::slot_fields`, `/datum/prompt/text/chat_line.action`) is filled only by its slot proc: it is
        // no request_set() parameter, which would write it unproven.
        let slot_fields = crate::lints::proc_slots::slot_fields(cx.tree, &sem);
        // type -> its own fields (name, parameter declaration, relation), sorted by name.
        let mut own: BTreeMap<String, Vec<(String, Option<String>, bool)>> = BTreeMap::new();
        // var name -> the request types whose CAPABILITIES declare it a relation (`ref_one()`, `owns_one()`).
        let mut relation_on: BTreeMap<String, Vec<String>> = BTreeMap::new();
        for t in sem.objtree.iter_types() {
            let path = t.get().path.clone();
            if path != ROOT && !sem.is_subtype(&path, ROOT) {
                continue;
            }
            let mut fields = Vec::new();
            for (name, v) in &t.get().vars {
                let Some(decl) = &v.declaration else { continue };
                let flags = &decl.var_type.flags;
                if flags.is_const() || flags.is_static() || decl.location.is_builtins() || ENGINE.contains(&name.as_str()) {
                    continue;
                }
                if slot_fields.iter().any(|(o, f, _)| f == name.as_str() && (path == *o || sem.is_subtype(&path, o))) {
                    continue;
                }
                if let Some(f) = sem.file_of(decl.location) {
                    if !test_types.contains(&path) && crate::sem::gen::test_only(f) {
                        out.diag(f, decl.location.line, format!("{path}.{name}: a test-only field on a production request type gets no request_set() parameter"));
                        continue;
                    }
                }
                // A request's parameter accepts the same values as its field,
                // including a union DM cannot express as an input filter.
                let native = param_decl(&sem, &decl.var_type);
                let contract = (|| {
                    let file = sem.file_of(decl.location)?;
                    let line = cx.tree.get(file)?.line(decl.location.line as usize);
                    let text = crate::sem::field_annotation::annotation_text(line)?;
                    if text.contains("*/") || text.contains("/*") {
                        return None;
                    }
                    let annotation = crate::sem::field_annotation::parse(text).ok()?;
                    if annotation.ty.non_null().iter().any(|a| matches!(a, crate::sem::field_annotation::Alt::Any)) {
                        return None;
                    }
                    Some(format!("/*: {text} */"))
                })();
                let formal = match (native, contract) {
                    (Some(path), Some(annotation)) if matches!(path.as_str(), "/list" | "/alist") => Some(format!("{path} {annotation}")),
                    (native, annotation) => native.or(annotation),
                };
                fields.push((name.clone(), formal, false));
            }
            fields.sort();
            own.insert(path, fields);
        }
        let names: std::collections::BTreeSet<String> = own.values().flatten().map(|f| f.0.clone()).collect();
        for ty in own.keys() {
            for name in &names {
                if cx.decls().is_relation(ty, name) {
                    relation_on.entry(name.clone()).or_default().push(ty.clone());
                }
            }
        }
        // A field is written through rel_set() only when a request type at or below the one declaring it makes it a relation: a
        // rel_set() naming a plain field would make the ownership lint read it as an entity var everywhere it is written.
        for (ty, fields) in own.iter_mut() {
            for f in fields.iter_mut() {
                f.2 = relation_on.get(&f.0).is_some_and(|tys| tys.iter().any(|u| u == ty || sem.is_subtype(u, ty)));
            }
        }
        // Every type's parameter list: the parent's, then its own fields.
        let mut params: BTreeMap<String, Vec<String>> = BTreeMap::new();
        fn params_of(path: &str, sem: &crate::sem::Sem, own: &BTreeMap<String, Vec<(String, Option<String>, bool)>>, memo: &mut BTreeMap<String, Vec<String>>) -> Vec<String> {
            if let Some(p) = memo.get(path) {
                return p.clone();
            }
            let mut list = if path == ROOT { Vec::new() } else { sem.parent_of(path).map(|pp| params_of(&pp, sem, own, memo)).unwrap_or_default() };
            for (name, _, _) in own.get(path).map(|v| v.as_slice()).unwrap_or(&[]) {
                if !list.contains(name) {
                    list.push(name.clone());
                }
            }
            memo.insert(path.to_string(), list.clone());
            list
        }
        let paths: Vec<String> = own.keys().cloned().collect();
        for p in &paths {
            params_of(p, &sem, &own, &mut params);
        }
        // Each parameter is declared as its field (the declaring type at or above the request type): `turf/goal = null`, `list/headers =
        // null`, `body = null as text|null`.
        let decl_of = |ty: &str, name: &str| -> Option<String> {
            let mut at = Some(ty.to_string());
            while let Some(t) = at {
                if let Some(f) = own.get(&t).and_then(|fs| fs.iter().find(|f| f.0 == name)) {
                    return f.1.clone();
                }
                at = if t == ROOT { None } else { sem.parent_of(&t) };
            }
            None
        };
        let emit = |out: &mut GenOut, ty: &str, fields: &[(String, Option<String>, bool)], list: &[String]| {
            let sig: Vec<String> = list.iter().map(|n| param_text(n, decl_of(ty, n).as_deref())).collect();
            if ty == ROOT {
                out.line(format!("{ty}/proc/request_set({}) as /datum/request", sig.join(", ")));
                out.line("	RETURN_TYPE(/datum/request)");
                out.line("	. = src");
            } else {
                out.line(format!("{ty}/request_set({})", sig.join(", ")));
                out.line("	. = ..()");
            }
            for (name, _, relation) in fields {
                out.line(format!("	if(!isnull({name}))"));
                if *relation {
                    out.line(format!("		if(own_table_of(src).entries?[\"{name}\"])"));
                    out.line(format!("			rel_set(src, \"{name}\", {name})"));
                    out.line("		else");
                    out.line(format!("			src.{name} = {name}"));
                } else {
                    out.line(format!("		src.{name} = {name}"));
                }
            }
            out.blank();
        };
        out.doc("The fields a request is opened with, one named parameter each (tools/analyze/src/gens/request_fields.rs). Returns the request.");
        let mut test = Vec::new();
        for (ty, fields) in &own {
            if ty != ROOT && fields.is_empty() {
                continue;
            }
            if test_types.contains(ty) {
                test.push(ty.clone());
                continue;
            }
            emit(out, ty, fields, &params[ty]);
        }
        if !test.is_empty() {
            out.line(crate::sem::gen::TEST_GUARD);
            out.blank();
            for ty in &test {
                emit(out, ty, &own[ty], &params[ty]);
            }
            out.line("#endif");
        }
    }
}

/// How a parameter of `request_set()` is declared for a field of this declaration: a type path (`/turf`, `/list`, `/alist`) or an input type
/// (`as num`, `as text`); None for an untyped field.
fn param_decl(sem: &crate::sem::Sem, vt: &dreammaker::ast::VarType) -> Option<String> {
    use dreammaker::ast::InputType;
    if !vt.type_path.is_empty() {
        let p = format!("/{}", vt.type_path.join("/"));
        if p == "/list" || p.starts_with("/list/") {
            return Some("/list".into());
        }
        if p == "/alist" || p.starts_with("/alist/") {
            return Some("/alist".into());
        }
        return sem.ty(&p).is_some().then_some(p);
    }
    let it = vt.input_type;
    if it.contains(InputType::NUM) && !it.contains(InputType::TEXT) && !it.contains(InputType::MESSAGE) {
        return Some("as num".into());
    }
    if (it.contains(InputType::TEXT) || it.contains(InputType::MESSAGE)) && !it.contains(InputType::NUM) {
        return Some("as text".into());
    }
    None
}

/// The parameter `name = null` declared as `decl` (`param_decl()`).
fn param_text(name: &str, decl: Option<&str>) -> String {
    match decl {
        Some(d) if d.starts_with("as ") => format!("{name} = null {d}|null"),
        Some(d) if d.starts_with("/*:") => format!("{name} {d} = null"),
        Some(d) if d.contains(" /*:") => {
            let (path, annotation) = d.split_once(' ').unwrap();
            format!("{}/{name} {annotation} = null", path.trim_start_matches('/'))
        }
        Some(path) => format!("{}/{name} = null", path.trim_start_matches('/')),
        None => format!("{name} = null"),
    }
}

pub fn register(reg: &mut Vec<Box<dyn Generator>>) {
    reg.push(Box::new(RequestFields));
}
