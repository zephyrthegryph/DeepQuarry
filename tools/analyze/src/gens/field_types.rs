//! `analyze gen field_types` -> `code/engine/_generated/field_types.dm`: the one table of field annotations (doc/rewrite/proposals/
//! typed_fields.md section 11c).
//!
//! Every field whose declaration line carries a `//:` annotation (`sem::field_annotation`) is one row of `field_type_rows()`: the
//! declaring type, the var name, the run-time `/datum/schema` its annotation builds, its options (a `default`) and the schema's source
//! text (what `schema_range_text()` prints). `schemas_build()` (code/engine/declare/schema.dm) reads the rows; `schema_of()`,
//! `schema_check()` / `schema_write()`, the var editor, save and load and the UI types read the schemas it builds. A field declared in a
//! test-only file or in the test branch of a conditional is a row of `field_type_test_rows()`, inside the test guard, as
//! `var_setters.dm` does.

use crate::sem::gen::{GenCx, GenOut, Generator};

struct FieldTypes;

impl Generator for FieldTypes {
    fn name(&self) -> &'static str {
        "field_types"
    }

    fn stage(&self) -> u8 {
        1
    }

    fn output(&self) -> &'static str {
        "field_types.dm"
    }

    fn generate(&self, cx: &GenCx, out: &mut GenOut) {
        out.doc("The field annotations (`//:` on a var's declaration line), one row per field: list(declaring type, var name, schema,");
        out.doc("options, source text). Read by schemas_build() (code/engine/declare/schema.dm); written by tools/analyze/src/gens/field_types.rs.");
        let Some(sem) = cx.sem() else {
            out.diag("code/engine/_generated/field_types.dm", 0, "the semantic model is unavailable: no field annotations compiled");
            out.line("/proc/field_type_rows() as /list /*returns: list(tuple(path, text, /datum/schema, record(default = json|path|/datum|/client|null)|null, text))*/");
            out.line("	return list()");
            return;
        };
        let table = crate::sem::field_annotation::table(cx.tree, &sem);
        let test_types = crate::sem::gen::test_only_types(cx.tree);
        let mut guarded: std::collections::HashMap<String, Vec<bool>> = std::collections::HashMap::new();
        let mut prod: Vec<String> = Vec::new();
        let mut test: Vec<String> = Vec::new();
        for r in &table.rows {
            // A benchmark is compiled only into the bench build.
            if r.owner.is_empty() || r.owner == "/" || r.file.starts_with("code/tests/benchmarks/") {
                continue;
            }
            let opts = match &r.ann.opts.default {
                Some(d) => format!("list(\"default\" = {d})"),
                None => "null".to_string(),
            };
            let row = format!("		list({}, \"{}\", {}, {}, \"{}\")", r.owner, r.var, r.expr, opts, r.expr.replace('\\', "\\\\").replace('"', "\\\"").replace('[', "\\["));
            let is_test = test_types.contains(&r.owner)
                || crate::sem::gen::test_only(&r.file)
                || guarded
                    .entry(r.file.clone())
                    .or_insert_with(|| cx.tree.get(&r.file).map(|sf| crate::sem::gen::test_guarded_lines(sf.text())).unwrap_or_default())
                    .get((r.line as usize).wrapping_sub(1))
                    .copied()
                    .unwrap_or(false);
            if is_test {
                test.push(row);
            } else {
                prod.push(row);
            }
        }
        let emit = |out: &mut GenOut, name: &str, rows: &[String]| {
            out.line(format!("/proc/{name}() as /list /*returns: list(tuple(path, text, /datum/schema, record(default = json|path|/datum|/client|null)|null, text))*/"));
            // Each procedure's bytecode has a 16-bit word count in the DMB.
            // Append lists of rows in source order, preserving nested row lists.
            const BATCH: usize = 512;
            if rows.len() > BATCH {
                out.line("\t. = list()");
                for (i, _) in rows.chunks(BATCH).enumerate() {
                    out.line(format!("\t. += {name}_part_{i}()"));
                }
                for (i, part) in rows.chunks(BATCH).enumerate() {
                    out.blank();
                    out.line(format!("/proc/{name}_part_{i}() as /list /*returns: list(tuple(path, text, /datum/schema, record(default = json|path|/datum|/client|null)|null, text))*/"));
                    out.line("\treturn list(");
                    out.line(part.join(",\n"));
                    out.line("\t)");
                }
                return;
            }
            if rows.is_empty() {
                out.line("	return list()");
                return;
            }
            out.line("	return list(");
            out.line(rows.join(",\n"));
            out.line("	)");
        };
        emit(out, "field_type_rows", &prod);
        out.blank();
        out.line(crate::sem::gen::TEST_GUARD);
        out.doc("The rows of fields only the test build declares.");
        emit(out, "field_type_test_rows", &test);
        out.line("#endif");
        for p in &table.problems {
            out.diag(&p.file, p.line, p.msg.clone());
        }
    }
}

pub fn register(reg: &mut Vec<Box<dyn Generator>>) {
    reg.push(Box::new(FieldTypes));
}
