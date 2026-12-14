//! `src_entry`: no proc is entered with a `src` outside its owner type (doc/rewrite/proposals/typed_fields.md section 7a, decision 6).
//!
//! DM has two such ways in, and the lint refuses each where the analyzer proves it (a hard lint, no baseline, no ALLOW):
//!
//! * `call_path`: `call(object, P)` with `P` a proc path (or a type path). A path call is not virtual and runs that definition with any
//!   object as `src`; call by name instead (`PROC_REF()` / `TYPE_PROC_REF()` are `nameof()`, a text), or call a global path without an
//!   object (`call(P)(...)`).
//! * `verb_holder`: a verb of `/T` given to something that is not a `T`: `grant(holder, granted_verb(/T/proc/x))` with a holder proven of
//!   another type, or a top-level `verb_entry(/T/proc/x)` in the block of a type that is not a subtype of `/T`.
//!
//! A site whose proc argument or holder the analyzer cannot type is counted in the note, not reported: the typed-sources work of
//! typed_fields.md stages 4 and 5 is what proves those. Generated files and tests are not judged. The judgement is
//! `sem::field_census::src_entry_findings`. A tree lint.

use crate::lint::{Cx, Lint, Meta, Policy, Registry, RuleMeta, ScanKind, Sink};
use crate::tree::CODE_DM;

static META: Meta = Meta {
    name: "src_entry",
    group: "",
    label: "src_entry",
    legacy: "",
    select: CODE_DM,
    scan: ScanKind::Tree,
    policy: Policy::Hard,
    rules: &[
        RuleMeta {
            name: "call_path",
            hint: "call the proc by name (`call(obj, PROC_REF(x))`, `TYPE_PROC_REF(/T, x)`): a proc path runs that definition with any object as src; a global proc path is called without an object",
        },
        RuleMeta { name: "verb_holder", hint: "give a verb of /T only to a T: grant it to the right holder, or move the verb to a type the holder is" },
        RuleMeta { name: "semantic_model", hint: "repair the parsed environment; src entries cannot be judged without the semantic model" },
    ],
    allow: &[],
    lists: &[],
};

struct SrcEntry;

impl Lint for SrcEntry {
    fn meta(&self) -> &Meta {
        &META
    }

    fn scan_tree(&self, cx: &Cx, out: &mut Sink) {
        let files = cx.files();
        if files.is_empty() {
            return;
        }
        let Some(sem) = cx.sem() else {
            out.site_in_msg("semantic_model", &files[0].rel, 1, "no semantic model: src entries not judged");
            return;
        };
        let t = std::time::Instant::now();
        let (found, calls, grants) = crate::sem::field_census::src_entry_findings(&sem);
        let mut n = 0usize;
        for f in found {
            if cx.exempt(&f.file) || cx.tree.get(&f.file).is_none() {
                continue;
            }
            n += 1;
            out.site_in_msg(f.rule, &f.file, f.line as usize, format!("{} ({}): {}", f.target, f.stage, f.why));
        }
        out.note(format!("src_entry: {} refused; not yet provable: {} call(object, P) sites, {} verb grants ({:.1?})", n, calls, grants, t.elapsed()));
    }
}

pub fn register(reg: &mut Registry) {
    reg.add(SrcEntry);
}
