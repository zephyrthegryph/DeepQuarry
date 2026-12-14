//! `form_args`: argument shapes a declaration form refuses when the world is built, caught at compile time instead.
//!
//! - `seq_step_conflict`: `seq_step()` given both `rewake` (a proc) and `rewake_in` (deciseconds), or `once = TRUE` with a `should_run`
//!   (a once step runs once per wake). seq_step() CRASHes on either when the table is built (code/engine/kernel/sequence_table.dm).
//! - `entry_handler`: a handler where a parts form takes parts. `every(interval, ...)`, `on_change(cond, edge, ...)` and
//!   `on_notice(type, ...)` are the CAPABILITIES entry forms; a bare `PROC_REF()` in their handler position is the kernel / reaction
//!   form, which has its own name (`work_every()`, `reaction_on_change()`, `reaction_on_notice()`, code/engine/actions/reactions.dm).
//!   The forms declare_report() it at run time; this sees it where it is written.
//! - `when_proc`: a proc given as a `when` condition (or as another condition: `repeats`, `until`, `raised_while`, `reach`, latch()'s). A text condition is a var of the holder; a proc condition has its own name:
//!   `when_proc = PROC_REF(x)` on a constructor, `when_proc(PROC_REF(x), ...)` for the part, `proc_value(PROC_REF(x))` as a leaf of
//!   `not()` / `all_of()` / `any_of()` / `on_change()`. The readers never tell a var from a proc at run time (relations.dm proc_value()).

use crate::dm::dx::call_arg_spans;
use crate::lint::{Cx, Lint, Meta, Policy, Registry, RuleMeta, ScanKind, Sink};
use crate::tree::{SourceFile, CODE_DM};

const HINT_SEQ: &str = "give a seq_step() one rewake setting (rewake = PROC_REF(x) or rewake_in = deciseconds), and no should_run on a once step";
const HINT_WHEN: &str = "a text condition is a var: a proc condition is when_proc = PROC_REF(x), when_proc(PROC_REF(x), ...) or proc_value(PROC_REF(x))";
const HINT_ENTRY: &str = "every(), on_change() and on_notice() take parts: then(PROC_REF(x)). A system's reaction with a handler is work_every(interval, PROC_REF(x), ...), reaction_on_change(reads, PROC_REF(x)) or reaction_on_notice(type, PROC_REF(x)) in its reactions()";

static META: Meta = Meta {
    name: "form_args",
    group: "",
    label: "form_args",
    legacy: "",
    select: CODE_DM,
    scan: ScanKind::File,
    policy: Policy::Hard,
    rules: &[RuleMeta { name: "seq_step_conflict", hint: HINT_SEQ }, RuleMeta { name: "entry_handler", hint: HINT_ENTRY }, RuleMeta { name: "when_proc", hint: HINT_WHEN }],
    allow: &[],
    lists: &[],
};

struct FormArgs;

/// seq_step()'s parameters in order (code/engine/kernel/sequence_table.dm).
const SEQ_PARAMS: &[&str] = &["handler", "after", "when", "reads", "should_run", "rewake", "key", "woken_by", "once", "rewake_in"];

/// The value given to parameter `name` of a call (named, or at its position among the positional arguments), or None.
fn arg_value<'a>(args: &[&'a str], params: &[&str], name: &str) -> Option<&'a str> {
    let named = crate::pat!(r"^\s*([A-Za-z_]\w*)\s*=(?!=)\s*([\s\S]*)$");
    let mut position = 0usize;
    for a in args {
        if let Some(m) = named.captures(a) {
            if m.s(1) == name {
                return Some(m.get(2).map(str::trim).unwrap_or(""));
            }
            continue;
        }
        if params.get(position) == Some(&name) {
            return Some(a.trim());
        }
        position += 1;
    }
    None
}

/// A value that gives nothing (an omitted or null/0/FALSE argument).
fn empty(v: Option<&str>) -> bool {
    matches!(v.map(str::trim), None | Some("") | Some("null") | Some("0") | Some("FALSE"))
}

/// (line, rule, message) for every refused call in `f`.
fn findings(f: &SourceFile) -> Vec<(usize, &'static str, String)> {
    let call = crate::pat!(r"(?<![\w./:])(seq_step|every|on_change|on_notice)\s*\(");
    let handler = crate::pat_match!(r"^\s*((GLOBAL_|TYPE_)?PROC_REF|CAP_PROC)\s*\(");
    let clean = f.clean();
    let text = clean.text.as_str();
    let mut out = Vec::new();
    // `when = REF(`, `when(REF(`, a bare REF( leaf of a condition combinator or of on_change()'s condition, and a REF( given to another condition
    // (wait()/asks() `repeats`, wait_until() `until`, popup_cover() `raised_while`, wires() `reach`, latch()'s condition).
    let when_ref = crate::pat!(r"(?<![\w./:])(?:(?:when|repeats|until|raised_while|reach)\s*=(?!=)\s*|when\s*\(\s*|(?:not|all_of|any_of|on_change)\s*\(\s*|latch\s*\([^,()]*,\s*)((?:GLOBAL_|TYPE_)?PROC_REF|CAP_PROC)\s*\(");
    for m in when_ref.captures_iter(text) {
        out.push((clean.line_of(m.start(0)), "when_proc", format!("a proc condition ({}) where a var is read: write it as when_proc = / when_proc() / proc_value()", m.s(1))));
    }
    for m in call.captures_iter(text) {
        let Some(spans) = call_arg_spans(text, m.end(0) - 1) else { continue };
        let args: Vec<&str> = spans.iter().map(|(a, b)| text.get(*a..*b).unwrap_or("")).filter(|a| !a.trim().is_empty()).collect();
        let line = clean.line_of(m.start(0));
        match m.s(1) {
            "seq_step" => {
                if !empty(arg_value(&args, SEQ_PARAMS, "rewake")) && !empty(arg_value(&args, SEQ_PARAMS, "rewake_in")) {
                    out.push((line, "seq_step_conflict", "seq_step() is given both rewake and rewake_in: one rewake setting".to_string()));
                }
                if !empty(arg_value(&args, SEQ_PARAMS, "once")) && !empty(arg_value(&args, SEQ_PARAMS, "should_run")) {
                    out.push((line, "seq_step_conflict", "seq_step(once = TRUE) is given a should_run: a once step runs once per wake".to_string()));
                }
            }
            name => {
                // The handler position: every(interval, HERE), on_notice(type, HERE), on_change(cond, HERE) (the edge's place).
                let Some(second) = args.get(1) else { continue };
                if handler.is_match(second) {
                    let instead = match name {
                        "every" => "work_every",
                        "on_change" => "reaction_on_change",
                        _ => "reaction_on_notice",
                    };
                    out.push((line, "entry_handler", format!("{}() takes parts, not a handler: then({}), or {}() in a system's reactions()", name, second.trim(), instead)));
                }
            }
        }
    }
    out.sort_by_key(|(line, rule, _)| (*line, *rule));
    out
}

impl Lint for FormArgs {
    fn meta(&self) -> &Meta {
        &META
    }

    fn scan_file(&self, _cx: &Cx, f: &SourceFile, out: &mut Sink) {
        if f.rel.starts_with("code/engine/_generated/") {
            return;
        }
        for (line, rule, msg) in findings(f) {
            out.site_msg(rule, line, msg);
        }
    }

    fn selftest(&self) -> Result<String, String> {
        let text = "\
/mob/living/life_steps()
\t. += seq_step(PROC_REF(a), rewake = PROC_REF(a_due), rewake_in = 3 SECONDS)
\t. += seq_step(PROC_REF(b), LIFE_INPUT, null, null, PROC_REF(b_due), PROC_REF(b_rewake), rewake_in = 1)
\t. += seq_step(PROC_REF(c), rewake_in = 3 SECONDS)
\t. += seq_step(PROC_REF(d), once = TRUE, should_run = PROC_REF(d_due))
\t. += seq_step(PROC_REF(e), once = TRUE, rewake = null, rewake_in = 2)
CAPABILITIES(/obj/a)
\tevery(1 SECOND, PROC_REF(tick))
\tevery(1 SECOND, then(PROC_REF(tick)), when_proc = PROC_REF(ready))
\ton_change(nameof(v), PROC_REF(changed))
\ton_change(nameof(v), ANY, then(PROC_REF(changed)))
\ton_notice(/datum/notice/x, GLOBAL_PROC_REF(heard))
\ton_notice(/datum/notice/x, then(PROC_REF(heard)))
/datum/system/s/reactions()
\t. += work_every(1 SECOND, PROC_REF(step))
\t. += reaction_on_change(list(nameof(v)), PROC_REF(changed))
\t// every(1, PROC_REF(no))
\tx = \"on_notice(/datum/notice/x, PROC_REF(no))\"
\tasks(/datum/request/x, when = PROC_REF(open))
\twhen(CAP_PROC(ready), then(PROC_REF(go)))
\tevery(1 SECOND, then(PROC_REF(tick)), when = not(PROC_REF(busy)))
\tasks(/datum/request/x, when_proc = PROC_REF(open))
\twhen_proc(CAP_PROC(ready), then(PROC_REF(go)))
\tevery(1 SECOND, then(PROC_REF(tick)), when = not(proc_value(PROC_REF(busy))))
\tif(x == when)
\twait(1 SECOND, repeats = PROC_REF(more))
\twait(1 SECOND, repeats = proc_value(PROC_REF(more)))
";
        let f = SourceFile::from_text("code/a.dm", text);
        let got: Vec<(usize, &str)> = findings(&f).into_iter().map(|(l, r, _)| (l, r)).collect();
        let want = [(2, "seq_step_conflict"), (3, "seq_step_conflict"), (5, "seq_step_conflict"), (8, "entry_handler"), (10, "entry_handler"), (12, "entry_handler"), (19, "when_proc"), (20, "when_proc"), (21, "when_proc"), (26, "when_proc")];
        if got == want {
            Ok(String::new())
        } else {
            Err(format!("unexpected findings {:?}", got))
        }
    }
}

pub fn register(reg: &mut Registry) {
    reg.add(FormArgs);
}
