//! `guarded_names`: a name the named-call guard would refuse must not reach it (runtime/docs/typed_contracts.md section 9, change 6).
//!
//! `call_named(D, name, ...)` and `call_named_list(D, name, list)` (`code/engine/kernel/named_calls.dm`) admit only a name the code takes
//! as a value (`PROC_REF()`, `TYPE_PROC_REF()`, a literal `call(o, "x")` / `hascall(o, "x")`: the generated `callable_procs()`). A text
//! literal (or a define that expands to one) that can flow into such a call's name, through any chain of parameters, and that no code
//! takes as a value is refused at run time, every time: a step proc named by a text define, a fallback to a proc that was removed. The
//! flow is the by-name census's (`sem::field_census::by_name`): a name value passed as an argument reaches the parameter it lands in,
//! and a parameter passed on reaches the next, to a fixed point. Write the name with `PROC_REF()` / `TYPE_PROC_REF()` instead, which the
//! compiler checks.
//!
//! Calls on `src` resolve to the callee's definitions on related types (a subtype either way) or global ones; other calls to every
//! definition of the name. A text that names a declared var is taken as a var name and not judged: dispatchers such as
//! `condition_holds()` take a var or a proc through one parameter and read the var by it, a branch this flow does not see.
//!
//! What it cannot see: a name stored first (in a local, a list, a field, a declaration's argument table) and dispatched later, and a
//! name built at run time. The note counts the guarded calls by where their name comes from: written at the call, through parameters
//! that written names reach, and fed only from stores (the blind spot). The flow is path-insensitive: a parameter that a `switch` sends
//! to the guard only in its `else` branch still counts as reaching it, so sentinel values passed there must not be names (numbers are).
//!
//! A hard ban with no baseline and no ALLOW annotation. A tree lint: an edit in one file moves the verdict of names passed in others.

use crate::lint::{Cx, Lint, Meta, Policy, Registry, RuleMeta, ScanKind, Sink};
use crate::tree::CODE_DM;

static META: Meta = Meta {
    name: "guarded_names",
    group: "",
    label: "guarded_names",
    legacy: "",
    select: CODE_DM,
    scan: ScanKind::Tree,
    policy: Policy::Hard,
    rules: &[
        RuleMeta {
            name: "refused",
            hint: "the named-call guard refuses a name no code takes as a value: pass PROC_REF(x) / TYPE_PROC_REF(/T, x), or call the proc directly",
        },
        RuleMeta { name: "semantic_model", hint: "repair the parsed environment; guarded names cannot be judged without the semantic model" },
    ],
    allow: &[],
    lists: &[],
};

struct GuardedNames;

impl Lint for GuardedNames {
    fn meta(&self) -> &Meta {
        &META
    }

    fn scan_tree(&self, cx: &Cx, out: &mut Sink) {
        let files = cx.files();
        if files.is_empty() {
            return;
        }
        let Some(sem) = cx.sem() else {
            out.site_in_msg("semantic_model", &files[0].rel, 1, "no semantic model: guarded names not judged");
            return;
        };
        let g = &sem.name_facts().guarded;
        for r in &g.refused {
            if cx.tree.get(&r.file).is_none() {
                continue;
            }
            let owner = if r.owner == "/" { String::new() } else { r.owner.clone() };
            out.site_in_msg(
                "refused",
                &r.file,
                r.line as usize,
                format!("{}/proc/{} passes \"{}\" along {}: no code takes {} as a value, so the guard refuses it", owner, r.proc_name, r.name, r.callee, r.name),
            );
        }
        out.note(format!(
            "guarded_names: {} guarded calls: {} name written at the call, {} through parameters written names reach, {} fed only from stores (not judged); {} var names on those paths not judged",
            g.calls, g.named, g.through_params, g.from_stores, g.var_names
        ));
    }
}

pub fn register(reg: &mut Registry) {
    reg.add(GuardedNames);
}
