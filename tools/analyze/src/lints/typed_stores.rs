//! `typed_stores`: a store into a typed field must be proven to fit (doc/rewrite/proposals/typed_fields.md, sections 2 and 6b;
//! doc/rewrite/api_reference.md "Typed fields").
//!
//! A field has a contract when it declares a type (`var/obj/item/x`, `var/list/x`, `var/list/T/x`, `var/alist/x`, `as num`, `as text`, a
//! `//:` annotation with a kind) or when its initializer fixes one primitive kind (`= 0`, `= "text"`, `= /obj/item`, `= list()`, `= 'file'`).
//! Every store into it (an initializer, a subtype's override, an assignment in a proc, a call to its generated tracked setter `set_v(x)`)
//! is judged from declared types alone: literals, `new /T`, null, reads of typed locals, parameters, fields and `as`-typed procs, with the
//! `istype()`/`ispath()`/`is*()` tests the code already makes narrowing a local. No run-time check is ever added to make a store pass.
//!
//! * `refused`: some value the right-hand side can be is of another kind (a type path into an object field, a number into a list).
//! * `unproven`: the analyzer cannot prove the value fits; the message names the root cause (an untyped proc return, parameter or field
//!   read, a list element, a wider class, ...). The fix is to type the source (section 6c), not to test the value.
//! * `list_op`: `L += x` (or `-=`, `|=`, `&=`) on a list field that may be null, where DM makes `L` the value `x` itself: start the field
//!   as `= list()` or write it through the lazy list macros.
//!
//! A shrink-only ratchet over `tools/ci/typed_stores_baseline.txt` (rows: rule, file, the store's normalized line text). The generated
//! files (`code/engine/_generated/`, `code/_generated/`; `set_var_by_name()` is the allowed by-name boundary) and the tests are not
//! judged. There is no ALLOW annotation. A tree lint: `--changed-only` still judges the whole tree, since typing one field moves the
//! verdict of stores in files that did not change. The judgement is `sem::field_census` (`analyze sem fields` prints the census).

use crate::lint::{Cx, Lint, Meta, Policy, Registry, RuleMeta, ScanKind, Sink};
use crate::tree::CODE_DM;

static META: Meta = Meta {
    name: "typed_stores",
    group: "",
    label: "typed_stores",
    legacy: "",
    select: CODE_DM,
    scan: ScanKind::Tree,
    policy: Policy::Sites {
        baseline: "tools/ci/typed_stores_baseline.txt",
        header: &[
            "Stores into typed fields the analyzer cannot prove fit (doc/rewrite/proposals/typed_fields.md). rule<TAB>file<TAB>normalized line.",
            "`analyze check --lint typed_stores` fails on a site not listed here.",
            "Shrink-only: after a sweep, `analyze baseline --update --lint typed_stores`.",
        ],
        banned: &["semantic_model"],
    },
    rules: &[
        RuleMeta {
            name: "refused",
            hint: "the value is of another kind than the field declares: fix the declaration, or split the field (a type path and the object it makes are two fields: `x_type` and `x`)",
        },
        RuleMeta {
            name: "unproven",
            hint: "type the value's source (an `as` return on the proc, a typed parameter, a declared field, `var/list/T` or a `//: list(...)` annotation); never add a run-time check to pass",
        },
        RuleMeta { name: "list_op", hint: "the list field may be null, where `L += x` makes L the value itself: start it as `= list()` or write it with LAZYADD / LAZYOR" },
        RuleMeta { name: "semantic_model", hint: "repair the parsed environment; typed stores cannot be judged without the semantic model" },
    ],
    allow: &[],
    lists: &[],
};

struct TypedStores;

impl Lint for TypedStores {
    fn meta(&self) -> &Meta {
        &META
    }

    fn scan_tree(&self, cx: &Cx, out: &mut Sink) {
        let files = cx.files();
        if files.is_empty() {
            return;
        }
        let Some(sem) = cx.sem() else {
            out.site_in_msg("semantic_model", &files[0].rel, 1, "no semantic model: typed stores not judged");
            return;
        };
        let t = std::time::Instant::now();
        let found = crate::sem::field_census::field_store_findings(&sem);
        let mut n = 0usize;
        for f in found {
            if cx.exempt(&f.file) || cx.tree.get(&f.file).is_none() {
                continue;
            }
            n += 1;
            out.site_in_msg(f.rule, &f.file, f.line as usize, format!("store into {} ({}): {}", f.target, f.stage, f.why));
        }
        out.note(format!("typed_stores: {} stores into typed fields not proven ({:.1?})", n, t.elapsed()));
    }
}

pub fn register(reg: &mut Registry) {
    reg.add(TypedStores);
}
