//! `analyze gen var_getters` -> `code/engine/_generated/var_getters.dm`.
//!
//! The by-name variable readers (doc/rewrite/api_reference.md "Reflection reads"; runtime/docs/typed_contracts.md section 7, change 2),
//! the read side of `gens::var_setters`:
//!
//! - `D.get_var_by_name(name)`: the value of the variable `name`;
//! - `D.initial_var_by_name(name)`: `initial()` of it;
//! - `type_initial_var_by_name(path, name)`: `initial()` of it on a type path, with no instance (a preview of a thing not made);
//! - `D.saved_var_by_name(name)`: `issaved()` of it;
//! - `global_var_by_name(name)`: a real global (`global.x`) by name.
//!
//! Each is one proc on its root (`/datum`, `/client` included, and the global proc): `if(name == "vars")` returns what a missing variable
//! reads, then the host's own by-name read. No reader ever returns a `vars` list, and `runtime/crates/type-infer` proves it from the
//! guard (`Narrow::Text`, `lattice::NOT_VARS`): the name past it is any text but `"vars"`, so the read reaches ordinary variables
//! only. Raw `vars[k]` reads are banned everywhere else (`lints::byname_read`).
//!
//! Decision (lane 4, 2026-12-09, measured; typed_contracts.md section 7): the first version generated a `switch(name)` per type
//! with one branch per declared variable and `..()` up the chain. DreamDaemon compares the cases one by one, so a read of a base
//! variable from a deep type (an `/atom` var on a human, past about 350 cases and 6 calls) cost 6.4-8.0 us against 0.39-0.50 us
//! for `vars[k]` (bworld 8.0-9.8 us against 0.33-0.38 us), and 4.4 % of a profiled boot ran inside the readers. The guarded
//! host read gives the analysis the same bound at about the cost of `vars[k]` plus one call.
//!
//! A typed list whose elements the census may trust (`var/list/T` that nothing reaches by name, `sem::field_census::by_name`) is handed
//! out as a copy by `get_var_by_name()` / `global_var_by_name()`, so no by-name reader can add to the live list: an editor changes its
//! copy and writes it back with `set_var_by_name()`, which tests the elements and stores a copy (`gens::var_setters`). One static
//! table maps each such name to the types that declare it (one keyed lookup per read); every other var is the host read as before.

use crate::sem::gen::{GenCx, GenOut, Generator};

struct VarGetters;

/// Where the readers are written (the read walk does not enter them: `sem::reads`, `enter`).
pub const OUTPUT_REL: &str = "code/engine/_generated/var_getters.dm";

/// The names of the generated readers: a call of one is a read by a computed name (what `vars[k]` was).
pub const READERS: &[&str] =
    &["get_var_by_name", "initial_var_by_name", "type_initial_var_by_name", "saved_var_by_name", "global_var_by_name"];

/// The root whose instances can be read by name: everything under `/datum` (`/client` included: the compiler counts it a datum, so a
/// second definition on it is a duplicate).
const ROOTS: &[&str] = &["/datum"];

/// One reader: its proc name, the read (`{}` is the host's by-name read), and what a missing variable (or `"vars"`) reads.
struct Reader {
    proc_name: &'static str,
    expr: &'static str,
    missing: &'static str,
}

/// The builds a declaration is in, each a superset of the one before: production, the unit-test build, the benchmark build.
const PROD: u8 = 0;
const TEST: u8 = 1;
const BENCH: u8 = 2;

const TYPE_READERS: &[Reader] = &[
    Reader { proc_name: "get_var_by_name", expr: "{}", missing: "null" },
    Reader { proc_name: "initial_var_by_name", expr: "initial({})", missing: "null" },
    Reader { proc_name: "saved_var_by_name", expr: "issaved({})", missing: "FALSE" },
];

impl Generator for VarGetters {
    fn name(&self) -> &'static str {
        "var_getters"
    }

    fn stage(&self) -> u8 {
        1
    }

    fn output(&self) -> &'static str {
        "var_getters.dm"
    }

    fn generate(&self, cx: &GenCx, out: &mut GenOut) {
        // name -> the types declaring it as an element-trusted typed list (the root `/` for a global), each with the build that has the
        // declaration: PROD, TEST (its type, its file or a `#if defined(UNIT_TESTS)` branch) or BENCH (a benchmark file: only the bench build).
        let mut copied: std::collections::BTreeMap<String, std::collections::BTreeSet<(String, u8)>> = std::collections::BTreeMap::new();
        if let Some(sem) = cx.sem() {
            let reached = sem.reached_lists();
            let test_types = crate::sem::gen::test_only_types(cx.tree);
            let bench_types = crate::sem::gen::bench_only_types(cx.tree);
            let mut guarded: std::collections::HashMap<String, Vec<bool>> = std::collections::HashMap::new();
            for t in std::iter::once(sem.objtree.root()).chain(sem.objtree.iter_types()) {
                let path = if t.get().path.is_empty() { "/".to_string() } else { t.get().path.clone() };
                for (n, v) in &t.get().vars {
                    let Some(d) = &v.declaration else { continue };
                    if !reached.contains(n) && d.var_type.type_path.len() > 1 && d.var_type.type_path[0] == "list" {
                        let file = (!d.location.is_builtins()).then(|| sem.file_of(d.location)).flatten();
                        let bench = bench_types.contains(&path) || file.is_some_and(crate::sem::gen::bench_only);
                        let test = test_types.contains(&path)
                            || file.is_some_and(|f| {
                                crate::sem::gen::test_only(f)
                                    || guarded
                                        .entry(f.to_string())
                                        .or_insert_with(|| cx.tree.get(f).map(|sf| crate::sem::gen::test_guarded_lines(sf.text())).unwrap_or_default())
                                        .get((d.location.line as usize).wrapping_sub(1))
                                        .copied()
                                        .unwrap_or(false)
                            });
                        copied.entry(n.clone()).or_default().insert((path.clone(), if bench { BENCH } else if test { TEST } else { PROD }));
                    }
                }
            }
        }
        // The table's rows for the roots `roots` admits, with the owners a build of level `upto` has.
        let table = |roots: &dyn Fn(&str) -> bool, upto: u8| -> Vec<String> {
            copied
                .iter()
                .filter_map(|(n, ts)| {
                    let ts: Vec<&str> = ts.iter().filter(|(t, level)| roots(t) && *level <= upto).map(|(t, _)| t.as_str()).collect();
                    if ts.is_empty() {
                        None
                    } else {
                        Some(format!("\"{n}\" = list({})", ts.join(", ")))
                    }
                })
                .collect()
        };
        let tables = |roots: &dyn Fn(&str) -> bool| [table(roots, PROD), table(roots, TEST), table(roots, BENCH)];
        let emit = |out: &mut GenOut, head: String, missing: &str, read: String, copies: Option<([Vec<String>; 3], bool)>| {
            out.line(head);
            // The guard is what bounds the read: past it the name is not "vars", so no reader returns a vars list.
            out.line("	if(name == \"vars\")");
            out.line(format!("		return {missing}"));
            if let Some(([prod, test, bench], global)) = copies.filter(|([_, _, bench], _)| !bench.is_empty()) {
                // Filled on the first read, not by a static initializer: the readers run during preboot (a system's New()), before the
                // world's static initializers have all run, and an unset table must not fail the read.
                out.line("	var/static/list/copied // the element-trusted typed lists, handed out as copies");
                out.line("	if(!copied)");
                let decl = |rows: &[String]| format!("		copied = list({})", rows.join(", "));
                if prod == bench {
                    out.line(decl(&prod));
                } else {
                    // A test-only owner exists only in the test build, a benchmark's only in the bench build (`sem::gen::test_only`, `bench_only`).
                    if test != bench {
                        out.line(crate::sem::gen::BENCH_GUARD);
                        out.line(decl(&bench));
                        out.line("#elif defined(UNIT_TESTS) || defined(SPACEMAN_DMM)");
                    } else {
                        out.line("#if defined(UNIT_TESTS) || defined(SPACEMAN_DMM)");
                    }
                    out.line(decl(&test));
                    out.line("#else");
                    out.line(decl(&prod));
                    out.line("#endif");
                }
                out.line("	var/list/owners = copied[name]");
                out.line("	if(owners)");
                if global {
                    out.line(format!("		var/list/held = {read}"));
                    out.line("		return islist(held) ? held.Copy() : held");
                } else {
                    out.line("		for(var/owner in owners)");
                    out.line("			if(istype(src, owner))");
                    out.line(format!("				var/list/held = {read}"));
                    out.line("				return islist(held) ? held.Copy() : held");
                }
            }
            out.line(format!("	return {read}"));
            out.blank();
        };
        for root in ROOTS {
            for r in TYPE_READERS {
                out.doc(&format!("`{}` by a computed name, never the vars list (tools/analyze/src/gens/var_getters.rs).", r.proc_name));
                let copies = (r.proc_name == "get_var_by_name").then(|| (tables(&|t: &str| t != "/"), false));
                emit(out, format!("{root}/proc/{}(name)", r.proc_name), r.missing, r.expr.replace("{}", "vars[name]"), copies);
            }
        }
        out.doc("`initial_var_by_name` of a type path by a computed name, never the vars list (tools/analyze/src/gens/var_getters.rs).");
        // The path is held as a /datum only for initial()'s member form (it reads the type's compiled default, nothing is made).
        out.line("/proc/type_initial_var_by_name(type_path, name)");
        out.line("	if(name == \"vars\")");
        out.line("		return null");
        out.line("	var/datum/proto = type_path");
        out.line("	return initial(proto.vars[name])");
        out.blank();
        out.doc("A real global by name, never `global.vars` itself (tools/analyze/src/gens/var_getters.rs); `GLOB` globals are `GLOB.get_var_by_name()`.");
        emit(out, "/proc/global_var_by_name(name)".to_string(), "null", "global.vars[name]".to_string(), Some((tables(&|t: &str| t == "/"), true)));
    }
}

pub fn register(reg: &mut Vec<Box<dyn Generator>>) {
    reg.push(Box::new(VarGetters));
}
