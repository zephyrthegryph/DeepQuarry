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

    fn generate(&self, _cx: &GenCx, out: &mut GenOut) {
        let emit = |out: &mut GenOut, head: String, missing: &str, read: String| {
            out.line(head);
            // The guard is what bounds the read: past it the name is not "vars", so no reader returns a vars list.
            out.line("	if(name == \"vars\")");
            out.line(format!("		return {missing}"));
            out.line(format!("	return {read}"));
            out.blank();
        };
        for root in ROOTS {
            for r in TYPE_READERS {
                out.doc(&format!("`{}` by a computed name, never the vars list (tools/analyze/src/gens/var_getters.rs).", r.proc_name));
                emit(out, format!("{root}/proc/{}(name)", r.proc_name), r.missing, r.expr.replace("{}", "vars[name]"));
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
        emit(out, "/proc/global_var_by_name(name)".to_string(), "null", "global.vars[name]".to_string());
    }
}

pub fn register(reg: &mut Vec<Box<dyn Generator>>) {
    reg.push(Box::new(VarGetters));
}
