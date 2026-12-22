//! `analyze gen var_setters` -> `code/engine/_generated/var_setters.dm`.
//!
//! The one by-name variable writer (doc/rewrite/api_reference.md "Reflection writes"; runtime/docs/typed_contracts.md section 4, change 1):
//! `D.set_var_by_name(name, value)`. For every type that declares instance variables, an override whose `switch(name)` holds one branch per
//! variable the type itself declares, each a direct assignment, so the name a caller passes reaches only the variables that exist and every
//! write is a plain field write the compiler and `runtime/crates/type-infer` follow like any other. A variable declared with an object type
//! (`var/obj/item/x`) or `var/list/x` takes a value of that type or null (never the type path), a variable declared `as num` / `as text` a
//! number / a text or null; any other value is refused (FALSE, logged once per variable by `var_write_refused()`), so a boundary writer (view
//! variables, SDQL, build mode, the state decoders, the map loader) never stores a value outside the declaration. A list variable whose
//! every other value is a fresh list (`NOT_NULL`) refuses null too, so it is never null. An untyped variable takes
//! any value. A built-in variable (`name`, `icon`, `loc`, ...) takes any value, as the host does, and is written as `src.vars["name"]` with a
//! constant name (the native compiler stores only the built-ins its engine catalog proves); a read-only one (`type`, `vars`) has no
//! branch. A name no type on the chain declares falls through to the `/datum` base (which `/client` inherits), which returns FALSE.
//!
//! A const variable has no branch (it cannot be written). A static or global variable has one: the host lists it in `vars` (the
//! `GLOB` globals are `var/global`), and a write through the branch writes the shared value, as `vars[name] = v` did. A type declared in a test-only file gets its branches in the test
//! guard (a second definition whose `..()` reaches the production one), and so does a variable declared in the test branch of a conditional
//! (`#if defined(UNIT_TESTS)`) in any file, generated ones included.

use std::collections::BTreeMap;

use dreammaker::ast::InputType;

use crate::sem::gen::{GenCx, GenOut, Generator};

struct VarSetters;

/// Where the setters are written (read by the write indexes, which do not count them: `sem::reads::WriteIndex::build`, `gens::auto_tracked`).
pub const OUTPUT_REL: &str = "code/engine/_generated/var_setters.dm";

/// The most branches one generated proc holds (see `emit`).
const PART_BRANCHES: usize = 400;

/// The check marker of a built-in variable (written through `vars` with a constant name, see `emit`).
const BUILTIN: &str = "@builtin";

/// The check markers of a var declared `as num` / `as text`: the branch takes a number (a text) or null, as the store rule does.
const AS_NUM: &str = "@num";
const AS_TEXT: &str = "@text";

/// The check marker of a capability's callback field (`sem::cap_callbacks`), followed by its names: the branch takes one of them or null.
const CALLBACK: &str = "@callback:";
/// A `var/list/T` var the program never reaches by name (`sem::field_census::by_name`): the branch tests every element
/// (`list_elements_are()`) and stores a copy, so the caller keeps no hold on the list and its elements stay `T` (the boundary the element
/// census relies on, `sem::field_census::list_elements`). A typed list the program does reach by name (the engine's relation, list-state
/// and per-type lists, a shared table) is never element-trusted, and its branch stores what it is given, shared, as any other var's.
const LIST_OF: &str = "@list_of:";
/// The prefix of a list var's check (`/list` or [`LIST_OF`]) whose branch refuses null: every value the var gets apart from this writer
/// is a fresh list (`sem::field_census::by_name::NameFacts::refuses_null`), so it is never null, and a by-name null write is refused as
/// any value outside the declaration is. The census reads the branch and so trusts the list never null (`field_census::settle_list_ops`).
const NOT_NULL: &str = "@not_null:";
/// A proc-ref slot field (`lints::proc_slots::slot_fields`): never written by name, so it holds only what its slot proc was given.
const SLOT_FIELD: &str = "@slot_field";

/// The roots whose instances can be written by name: everything under `/datum`, and `/client`.
const ROOTS: &[&str] = &["/datum", "/client"];

/// Built-in types under `/datum` that no by-name writer targets and that cannot all take a proc definition.
const SKIP: &[&str] = &["/appearance", "/dm_filter", "/list", "/alist", "/world", "/savefile", "/database", "/regex", "/exception", "/callee", "/generator", "/vector", "/pixloc", "/filter", "/icon", "/matrix"];

/// Declared types whose values a check can recognise with `istype()` (an object or a list); a var declared with another built-in type
/// (`/icon`, `/sound`, `/matrix`, ...) often holds a resource file or a value of another kind, so it is written unchecked.
pub(crate) fn checkable(sem: &crate::sem::Sem, path: &str) -> bool {
    if path == "/list" {
        return true;
    }
    if sem.ty(path).is_none() {
        return false;
    }
    ["/datum", "/atom"].iter().any(|r| sem.is_subtype(path, r))
        && !["/image", "/sound", "/icon", "/matrix", "/mutable_appearance", "/particles", "/regex", "/savefile", "/database", "/generator", "/vector", "/callee", "/exception", "/filter"]
            .iter()
            .any(|b| sem.is_subtype(path, b))
}

impl Generator for VarSetters {
    fn name(&self) -> &'static str {
        "var_setters"
    }

    fn stage(&self) -> u8 {
        1
    }

    fn output(&self) -> &'static str {
        "var_setters.dm"
    }

    fn generate(&self, cx: &GenCx, out: &mut GenOut) {
        let Some(sem) = cx.sem() else {
            out.diag("code/engine/_generated/var_setters.dm", 0, "the semantic model is unavailable: no by-name setters generated");
            return;
        };
        let test_types = crate::sem::gen::test_only_types(cx.tree);
        // file -> per line, whether it is in a test-build branch (`sem::gen::test_guarded_lines`), read once per file that declares a var.
        let mut guarded: std::collections::HashMap<String, Vec<bool>> = std::collections::HashMap::new();
        // type -> (production branches, test-only branches); a branch is (var name, check).
        let mut rows: BTreeMap<String, (Vec<(String, Option<String>)>, Vec<(String, Option<String>)>)> = BTreeMap::new();
        // A capability's callback fields take only the names the program gives them (`sem::cap_callbacks`).
        let callbacks = crate::sem::cap_callbacks::callback_fields(&sem);
        let slot_fields = crate::lints::proc_slots::slot_fields(cx.tree, &sem);
        for t in std::iter::once(sem.objtree.root()).chain(sem.objtree.iter_types()) {
            let path = t.get().path.clone();
            if path.is_empty() || !ROOTS.iter().any(|r| path == *r || sem.is_subtype(&path, r)) {
                continue;
            }
            if SKIP.iter().any(|r| path == *r || path.starts_with(&format!("{r}/"))) {
                continue;
            }
            for (name, v) in &t.get().vars {
                let Some(decl) = &v.declaration else { continue };
                let flags = &decl.var_type.flags;
                if flags.is_const() {
                    continue;
                }
                let builtin = decl.location.is_builtins();
                // A benchmark is compiled only into the bench build: its types get no setter (nothing writes them by name).
                if !builtin && sem.file_of(decl.location).is_some_and(|f| f.starts_with("code/tests/benchmarks/")) {
                    continue;
                }
                let declared = if decl.var_type.type_path.is_empty() { String::new() } else { format!("/{}", decl.var_type.type_path.join("/")) };
                let input = decl.var_type.input_type;
                let as_kind = if !declared.is_empty() {
                    ""
                } else if input.contains(InputType::NUM) && !input.contains(InputType::TEXT) && !input.contains(InputType::MESSAGE) {
                    AS_NUM
                } else if (input.contains(InputType::TEXT) || input.contains(InputType::MESSAGE)) && !input.contains(InputType::NUM) {
                    AS_TEXT
                } else {
                    ""
                };
                let callback = callbacks.get(&(path.clone(), name.to_string()));
                let check: Option<String> = if builtin {
                    Some(BUILTIN.to_string())
                } else if slot_fields.iter().any(|(o, f, _)| f == name.as_str() && (path == *o || sem.is_subtype(&path, o))) {
                    Some(SLOT_FIELD.to_string())
                } else if let Some(names) = callback {
                    Some(format!("{CALLBACK}{}", names.iter().cloned().collect::<Vec<_>>().join(",")))
                } else if !as_kind.is_empty() {
                    Some(as_kind.to_string())
                } else if let Some(elem) =
                    declared.strip_prefix("/list/").map(|e| format!("/{e}")).filter(|e| !sem.reached_by_name(&path, name) && checkable(&sem, e))
                {
                    Some(format!("{LIST_OF}{elem}"))
                } else if declared.is_empty() || !checkable(&sem, &declared) {
                    None
                } else {
                    Some(declared)
                };
                let list_check = check.as_deref().is_some_and(|c| c == "/list" || c.starts_with(LIST_OF));
                // Test-only: the type is, or the declaration is in a test-only file or in the test branch of a conditional (a
                // `#if defined(UNIT_TESTS)` global in a production file, a generated test fixture's ACTION variables): a production
                // compile has no such variable, so its branch would be "undefined var" there.
                let test = test_types.contains(&path)
                    || (!builtin
                        && sem.file_of(decl.location).is_some_and(|f| {
                            crate::sem::gen::test_only(f)
                                || guarded
                                    .entry(f.to_string())
                                    .or_insert_with(|| cx.tree.get(f).map(|sf| crate::sem::gen::test_guarded_lines(sf.text())).unwrap_or_default())
                                    .get((decl.location.line as usize).wrapping_sub(1))
                                    .copied()
                                    .unwrap_or(false)
                        }));
                // The production store census excludes test files. A bare test-only list
                // starts null, so absence of a recorded null write proves nothing here.
                let nullable_fixture = test && v.value.expression.is_none();
                let check = match check {
                    Some(c) if list_check && !nullable_fixture && sem.name_facts().refuses_null(&sem, &path, name) => Some(format!("{NOT_NULL}{c}")),
                    c => c,
                };
                let e = rows.entry(path.clone()).or_default();
                if test {
                    e.1.push((name.clone(), check));
                } else {
                    e.0.push((name.clone(), check));
                }
            }
        }
        // One branch's body: the assignment (or the typed tests, then FALSE).
        let branch = |out: &mut GenOut, name: &str, check: Option<&str>| {
            out.line(format!("		if(\"{}\")", name));
            match check {
                Some(SLOT_FIELD) => {
                    out.line(format!("			return var_write_refused(src, \"{}\", value)", name));
                }
                Some(BUILTIN) => {
                    // A built-in variable is written through the host's own by-name path with its name as a constant: the native
                    // compiler stores only the built-ins its engine catalog proves (tools/dmb/crates/dmbc/src/engine_catalog.rs),
                    // and the host checks the value itself. The name stays a closed literal, so the write is still bounded.
                    out.line(format!("			src.vars[\"{}\"] = value", name));
                    out.line("			return TRUE");
                }
                None => {
                    out.line(format!("			src.{} = value", name));
                    out.line("			return TRUE");
                }
                Some(c) => {
                    let (not_null, c) = match c.strip_prefix(NOT_NULL) {
                        Some(inner) => (true, inner),
                        None => (false, c),
                    };
                    // One test per branch, so the value each assignment stores is narrowed to what its test admits. An object var takes an
                    // object of its type, never the type path (a path and the object it makes are two fields: decision 3 of typed_fields.md).
                    if let Some(elem) = c.strip_prefix(LIST_OF) {
                        out.line(format!("			if(islist(value) && list_elements_are(value, {elem}))"));
                        // `value` is untyped (the caller's anything): a typed local of the branch takes the copy.
                        out.line(format!("				var/list/given_{} = value", name));
                        out.line(format!("				src.{} = given_{}.Copy()", name, name));
                        out.line("				return TRUE");
                        if !not_null {
                            out.line("			if(isnull(value))");
                            out.line(format!("				src.{} = null", name));
                            out.line("				return TRUE");
                        }
                        out.line(format!("			return var_write_refused(src, \"{}\", value)", name));
                        return;
                    }
                    let tests = match c {
                        "/list" => vec!["islist(value)".to_string()],
                        AS_NUM => vec!["isnum(value)".to_string()],
                        AS_TEXT => vec!["istext(value)".to_string()],
                        c if c.starts_with(CALLBACK) => {
                            let names: Vec<String> = c[CALLBACK.len()..].split(',').map(|n| format!("\"{n}\"")).collect();
                            vec![format!("istext(value) && (value in list({}))", names.join(", "))]
                        }
                        _ => vec![format!("istype(value, {c})")],
                    };
                    for test in tests {
                        out.line(format!("			if({})", test));
                        out.line(format!("				src.{} = value", name));
                        out.line("				return TRUE");
                    }
                    if !not_null {
                        out.line("			if(isnull(value))");
                        out.line(format!("				src.{} = null", name));
                        out.line("				return TRUE");
                    }
                    out.line(format!("			return var_write_refused(src, \"{}\", value)", name));
                }
            }
        };
        // A type with more than PART_BRANCHES variables (the GLOB holder has thousands) would overflow one proc's code, so its
        // switch is split into part procs: each returns TRUE (written), FALSE (refused) or null (not one of its names).
        let emit = |out: &mut GenOut, ty: &str, branches: &[(String, Option<String>)], tag: &str| {
            // Membership comes from the exact writer branch. Runtime initial()
            // can return null for a list allocated by an instance initializer.
            let required: Vec<_> = branches.iter()
                .filter(|(_, check)| check.as_deref().is_some_and(|c| c.starts_with(NOT_NULL)))
                .map(|(name, _)| format!("\"{name}\""))
                .collect();
            if !required.is_empty() {
                out.line(format!("{ty}/requires_list_by_name(name as text)"));
                out.line("\tswitch(name)");
                for group in required.chunks(PART_BRANCHES) {
                    out.line(format!("\t\tif({})", group.join(", ")));
                    out.line("\t\t\treturn TRUE");
                }
                out.line("\treturn ..()");
                out.blank();
            }
            if branches.len() <= PART_BRANCHES {
                out.line(format!("{}/set_var_by_name(name as text, value /*: field(name) */)", ty));
                out.line("	switch(name)");
                for (name, check) in branches {
                    branch(out, name, check.as_deref());
                }
                out.line("	return ..()");
                out.blank();
                return;
            }
            let parts: Vec<_> = branches.chunks(PART_BRANCHES).collect();
            out.line(format!("{}/set_var_by_name(name as text, value /*: field(name) */)", ty));
            for i in 1..=parts.len() {
                out.line(format!("	. = set_var_by_name{}_part{}(name, value)", tag, i));
                out.line("	if(!isnull(.))");
                out.line("		return .");
            }
            out.line("	return ..()");
            out.blank();
            for (i, part) in parts.iter().enumerate() {
                out.line(format!("{}/proc/set_var_by_name{}_part{}(name as text, value /*: field(name) */)", ty, tag, i + 1));
                out.line("	switch(name)");
                for (name, check) in part.iter() {
                    branch(out, name, check.as_deref());
                }
                out.blank();
            }
        };
        out.doc("The by-name writer's base: no variable of that name (tools/analyze/src/gens/var_setters.rs). TRUE when written, FALSE when refused.");
        out.line("/datum/proc/set_var_by_name(name as text, value /*: field(name) */)");
        out.line("	return FALSE");
        out.blank();
        out.doc("Whether set_var_by_name requires a list even when a relation is empty.");
        out.line("/datum/proc/requires_list_by_name(name as text)");
        out.line("\treturn FALSE");
        out.blank();
        for (ty, (prod, _)) in &rows {
            if !prod.is_empty() {
                emit(out, ty, prod, "");
            }
        }
        if rows.values().any(|r| !r.1.is_empty()) {
            out.line(crate::sem::gen::TEST_GUARD);
            out.blank();
            for (ty, (_, test)) in &rows {
                if !test.is_empty() {
                    emit(out, ty, test, "_test");
                }
            }
            out.line("#endif");
        }
    }
}

pub fn register(reg: &mut Vec<Box<dyn Generator>>) {
    reg.push(Box::new(VarSetters));
}
