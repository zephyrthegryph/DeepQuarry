//! `annotations`: every `//:` field annotation is well formed, sits on a field declaration and agrees with what DM declares there
//! (doc/rewrite/proposals/typed_fields.md section 11; doc/rewrite/api_reference.md "Field annotations"). A hard lint, no baseline, no ALLOW.
//!
//! * `malformed`: the annotation does not parse under the grammar of `sem::field_annotation` (an unknown word, a bad or missing type path,
//!   an option on a type it does not apply to). A `//` comment that starts with `:` is always an annotation, so a typo is never ignored.
//! * `not_a_field`: the line declares no field (a proc's local, a statement, a comment line).
//! * `contradicts`: the annotation disagrees with the line's DM declaration (`var/obj/item/x //: text`, `var/list/x //: num`, a null in
//!   the annotation of an `as num` field).
//! * `any`: a field annotated `any`. Counted, never the default: the rule is judged by its count against `[lint.annotations.ceilings]
//!   any` in tools/ci/lint_scopes.toml, which `analyze baseline --update --lint annotations` only lowers.
//!
//! A tree lint: `--changed-only` still judges the whole tree (the table is one fact about every file).

use crate::lint::{Cx, Lint, Meta, Policy, Registry, RuleMeta, ScanKind, Sink};
use crate::tree::CODE_DM;

static META: Meta = Meta {
    name: "annotations",
    group: "",
    label: "annotations",
    legacy: "",
    select: CODE_DM,
    scan: ScanKind::Tree,
    policy: Policy::Hard,
    rules: &[
        RuleMeta { name: "malformed", hint: "write the annotation under the grammar of doc/rewrite/proposals/typed_fields.md section 11a (e.g. `//: path /obj/item`, `//: list(text = num)`, `//: num min 0 max 10`)" },
        RuleMeta { name: "not_a_field", hint: "a `//:` comment is a field annotation: put it on the field's declaration line, or write the comment as `// ...`" },
        RuleMeta { name: "contradicts", hint: "the annotation may only say what DM cannot (a path, a key and value type, a range, a narrower object type or null): make it agree with the declaration" },
        RuleMeta { name: "any", hint: "`any` is counted and may only fall: give the field its real type (a union such as `path|text|null` is fine); never add an `any`" },
        RuleMeta { name: "semantic_model", hint: "repair the parsed environment; annotations cannot be checked without the semantic model" },
    ],
    allow: &[],
    lists: &[],
};

struct Annotations;

impl Lint for Annotations {
    fn meta(&self) -> &Meta {
        &META
    }

    fn scan_tree(&self, cx: &Cx, out: &mut Sink) {
        let files = cx.files();
        if files.is_empty() {
            return;
        }
        let Some(sem) = cx.sem() else {
            out.site_in_msg("semantic_model", &files[0].rel, 1, "no semantic model: annotations not checked");
            return;
        };
        let t = std::time::Instant::now();
        let table = crate::sem::field_annotation::table(cx.tree, &sem);
        for p in &table.problems {
            if cx.tree.get(&p.file).is_none() {
                continue;
            }
            out.site_in_msg(p.rule, &p.file, p.line as usize, p.msg.clone());
        }
        let anys: Vec<&crate::sem::field_annotation::Row> = table.rows.iter().filter(|r| r.ann.ty.is_any()).collect();
        for r in &anys {
            out.site_in_msg("any", &r.file, r.line as usize, format!("{}.{} is `any`", r.owner, r.var));
        }
        out.note(format!("annotations: {} annotated fields, {} `any` ({:.1?})", table.rows.len(), anys.len(), t.elapsed()));
    }
}

pub fn register(reg: &mut Registry) {
    reg.add(Annotations);
}
