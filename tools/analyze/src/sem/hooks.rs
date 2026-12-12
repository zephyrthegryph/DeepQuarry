//! Handler discovery: the procs a declaration names.
//!
//! "Every proc the engine calls to run a part or a trigger is `x(datum/act/A)`: effects,
//! requirements, conditions, hook handlers, every() and sequence work, outputs, then(),
//! because = PROC_REF, CAP_PROC" (doc/rewrite/final_api.html section 7). A declaration is a marker
//! (`CAPABILITIES(T, ...)`, `CAPABILITY_DEF/TYPE`, `STAT`, and the entry procs a block names); a hook form inside it
//! (`needs(...)`, `when(...)`, `contributes(...)`, `every(...)`, `then(...)`, ...) takes handlers as
//! `PROC_REF(x)`, `TYPE_PROC_REF(/type, x)` or `CAP_PROC(x)`. The hook form decides which context
//! type the handler is called with, and so which fields it may read (section 8, "Contexts").

use super::decls::{matching_paren, split_args, Decls, Marker};

/// The five context types of section 8.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Ctx {
    /// The context of a world action's own hooks (instead, adjusts_with): its typed act, which carries the action's fields.
    Action,
    Eval,
    Op,
    Timer,
    Notice,
    Request,
}

impl Ctx {
    pub fn type_path(&self) -> &'static str {
        match self {
            Ctx::Eval => "/datum/act/eval",
            Ctx::Op => "/datum/act/op",
            Ctx::Timer => "/datum/act/timer",
            Ctx::Notice => "/datum/act/notice",
            Ctx::Action => "/datum/act/action",
            Ctx::Request => "/datum/act/request",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Role {
    Condition,
    /// A pure boolean evaluated only during lifecycle setup, never subscribed reactively.
    InitCondition,
    Requirement,
    BooleanRequirement,
    Effect,
    Output,
    Contribution,
    Reason,
    Work,
    Reaction,
}

impl Role {
    /// Pure roles: evaluated with the no-write, no-publish, no-message guard.
    pub fn pure(&self) -> bool {
        matches!(self, Role::Condition | Role::InitCondition | Role::Requirement | Role::BooleanRequirement | Role::Output | Role::Contribution | Role::Reason)
    }

    /// Conditions and explicit transitional requirements answer TRUE/FALSE.
    pub fn boolean(&self) -> bool {
        matches!(self, Role::Condition | Role::InitCondition | Role::BooleanRequirement)
    }

    /// Roles whose result feeds the dependency graph (what they read subscribes).
    pub fn reads_covered(&self) -> bool {
        matches!(self, Role::Condition | Role::Requirement | Role::BooleanRequirement | Role::Output | Role::Contribution)
    }
}

pub struct HookForm {
    pub kw: &'static str,
    pub ctx: Ctx,
    pub role: Role,
}

/// Hook forms the analysis knows. A requirement runs in the op's context (it has an actor, no dt);
/// a condition or contribution runs in the eval context (a dt for outputs, no actor).
pub const HOOK_FORMS: &[HookForm] = &[
    HookForm { kw: "needs", ctx: Ctx::Op, role: Role::Requirement },
    HookForm { kw: "req", ctx: Ctx::Op, role: Role::Requirement },
    HookForm { kw: "req_bool", ctx: Ctx::Op, role: Role::BooleanRequirement },
    HookForm { kw: "when", ctx: Ctx::Eval, role: Role::Condition },
    HookForm { kw: "contributes", ctx: Ctx::Eval, role: Role::Contribution },
    HookForm { kw: "contributes_to", ctx: Ctx::Eval, role: Role::Contribution },
    // `factors(PROC_REF(table), scale = PROC_REF(x))`: the table and the scale are read at the holder, pure, like a contribution's value
    HookForm { kw: "factors", ctx: Ctx::Eval, role: Role::Contribution },
    HookForm { kw: "outputs", ctx: Ctx::Eval, role: Role::Output },
    HookForm { kw: "look_layer", ctx: Ctx::Eval, role: Role::Condition },
    // `look_glow(PROC_REF(x), when = ...)`: the light's value (a GLOW()), read when the look is drawn; pure, and it reads declared state only
    HookForm { kw: "look_glow", ctx: Ctx::Eval, role: Role::Contribution },
    HookForm { kw: "then", ctx: Ctx::Op, role: Role::Effect },
    HookForm { kw: "because", ctx: Ctx::Op, role: Role::Reason },
    // req_window_usable(remote = ...): the optional remote admission predicate remains boolean.
    HookForm { kw: "remote", ctx: Ctx::Op, role: Role::Condition },
    HookForm { kw: "remote_because", ctx: Ctx::Op, role: Role::Reason },
    // `asks(..., repeats = PROC_REF(x))`: asked with the op's context after each answer (pending_op request_done)
    HookForm { kw: "repeats", ctx: Ctx::Op, role: Role::Condition },
    // `wait_until(until = PROC_REF(x))`: the hold's end condition, asked with the op's context whenever something it reads is published
    HookForm { kw: "until", ctx: Ctx::Op, role: Role::Condition },
    // `wait(t, repeats = PROC_REF(x), after_step = PROC_REF(y))`: x is asked after each lap (a condition), y runs each finished lap's effect (pending_op step_done)
    HookForm { kw: "after_step", ctx: Ctx::Op, role: Role::Effect },
    // `asks(..., answerer = PROC_REF(x))`: the mob the question goes to, asked with the op's context when the question opens
    HookForm { kw: "answerer", ctx: Ctx::Op, role: Role::Work },
    HookForm { kw: "every", ctx: Ctx::Timer, role: Role::Work },
    HookForm { kw: "after_init", ctx: Ctx::Timer, role: Role::Work },
    HookForm { kw: "after", ctx: Ctx::Timer, role: Role::Work },
    HookForm { kw: "delayed", ctx: Ctx::Timer, role: Role::Work },
    HookForm { kw: "instead", ctx: Ctx::Action, role: Role::Effect },
    HookForm { kw: "on_notice", ctx: Ctx::Notice, role: Role::Reaction },
    HookForm { kw: "on_op", ctx: Ctx::Notice, role: Role::Reaction },
    HookForm { kw: "on_change", ctx: Ctx::Notice, role: Role::Reaction },
    // a computed() field of an asks() is called with the op's context when the question opens (op_request_fields())
    HookForm { kw: "computed", ctx: Ctx::Op, role: Role::Work },
    HookForm { kw: "asks", ctx: Ctx::Request, role: Role::Work },
    HookForm { kw: "request", ctx: Ctx::Request, role: Role::Work },
];

/// A proc a declaration names as a handler.
#[derive(Clone, Debug)]
pub struct HandlerRef {
    /// The type the handler runs on (the declaring type of `CAPABILITIES(T, ...)`); "" when the
    /// holder is not known from the declaration.
    pub owner: String,
    /// `CAP_PROC(x)`: the proc is on the capability datum, not the holder.
    pub cap_proc: bool,
    /// The capability datum type for `CAP_PROC` (`CAPABILITY_TYPE(name, CAP_X, /datum/capability/x)`).
    pub cap_type: String,
    pub proc: String,
    pub form: &'static str,
    pub ctx: Ctx,
    pub role: Role,
    pub rel: String,
    pub line: u32,
    /// The notice type of the enclosing `on_notice(/datum/notice/x, ...)` (`/datum/notice/op_done` for `on_op`), whose typed fields the handler may read.
    pub notice: String,
    /// For a `then(...)` inside an `op(...)` that has a `ui_act(...)` or `topic(...)` binding: the names of its `arg(...)`s, in order. The
    /// handler of such an op is x(datum/act/A, args...): the declared args arrive as typed parameters after A (section 9, "The one signature").
    pub ui_args: Option<Vec<String>>,
}

fn is_word(b: u8) -> bool {
    b.is_ascii_alphanumeric() || b == b'_'
}

/// `(kw index, start of args, end of args)` for each hook-form call in `body`.
fn hook_ranges(body: &str) -> Vec<(usize, usize, usize)> {
    let b = body.as_bytes();
    let mut out = Vec::new();
    let mut i = 0;
    let mut in_str = false;
    while i < b.len() {
        let c = b[i];
        if c == b'"' {
            in_str = !in_str;
            i += 1;
            continue;
        }
        if in_str || !(c.is_ascii_alphabetic() || c == b'_') {
            i += 1;
            continue;
        }
        let start = i;
        while i < b.len() && is_word(b[i]) {
            i += 1;
        }
        // `when_proc` (a constructor's proc condition, or the when_proc() entry) is when's proc form: the same hook form. A proc_value() leaf
        // is read where it stands (on_change()'s condition, a combinator), as its bare PROC_REF() was.
        let word = match &body[start..i] {
            "when_proc" => "when",
            w => w,
        };
        let prev_ok = start == 0 || !(is_word(b[start - 1]) || b[start - 1] == b'.');
        if prev_ok {
            // `because = PROC_REF(x)` is a named argument, not a call.
            if matches!(word, "because" | "when" | "repeats" | "answerer" | "remote" | "remote_because" | "until" | "after_step") {
                let rest = body[i..].trim_start();
                if rest.starts_with('=') && !rest.starts_with("==") {
                    out.push((HOOK_FORMS.iter().position(|f| f.kw == word).unwrap(), i, i));
                    continue;
                }
            }
            if let Some(idx) = HOOK_FORMS.iter().position(|f| f.kw == word) {
                let rest = &body[i..];
                let skip = rest.len() - rest.trim_start().len();
                if rest.trim_start().starts_with('(') {
                    let open = i + skip;
                    if let Some(close) = matching_paren(body, open) {
                        out.push((idx, open + 1, close));
                    }
                }
            }
        }
    }
    out
}

/// Every handler a declaration marker names.
pub fn discover(decls: &Decls) -> Vec<HandlerRef> {
    let mut out = Vec::new();
    for m in &decls.markers {
        if !matches!(m.name.as_str(), "CAPABILITIES" | "CAPABILITY_DEF" | "CAPABILITY_TYPE" | "STAT" | crate::sem::decls::ENTRY_PROC | crate::sem::decls::RUNTIME_OBSERVE) {
            continue;
        }
        marker_handlers(m, &mut out);
    }
    out
}

/// The handlers the markers named `names` name (a family [`discover`] leaves out, such as `CAP_ENTRIES` for `gen deps`).
pub fn discover_in(decls: &Decls, names: &[&str]) -> Vec<HandlerRef> {
    let mut out = Vec::new();
    for m in &decls.markers {
        if names.contains(&m.name.as_str()) {
            marker_handlers(m, &mut out);
        }
    }
    out
}

fn marker_handlers(m: &Marker, out: &mut Vec<HandlerRef>) {
    // The non-path observe overload is a legacy key subscription, not an act handler.
    // Its callback receives a key list; only path triggers use native action parts.
    let runtime_trigger = if m.name == crate::sem::decls::RUNTIME_OBSERVE {
        let Some(trigger) = m.args.get(1).filter(|arg| arg.starts_with("/datum/")) else { return };
        Some(trigger.as_str())
    } else { None };
    let mut runtime_parts_start = 0;
    if runtime_trigger.is_some() {
        // Only arguments four onward are parts. Source/trigger/listener expressions
        // may themselves contain forms, but are not this observer's callbacks.
        for arg in m.args.iter().take(3) {
            let Some(offset) = m.body[runtime_parts_start..].find(arg) else { return };
            runtime_parts_start += offset + arg.len();
        }
    }
    let (owner, cap_type) = match m.name.as_str() {
        "CAPABILITIES" => (m.args.first().cloned().unwrap_or_default(), String::new()),
        "STAT" => (m.args.first().cloned().unwrap_or_default(), String::new()),
        "CAPABILITY_TYPE" => (holder_arg(m), m.args.get(2).cloned().unwrap_or_default()),
        "CAPABILITY_DEF" => (holder_arg(m), String::new()),
        _ => (String::new(), String::new()),
    };
    let body = &m.body;
    let ranges = hook_ranges(body);
    let b = body.as_bytes();
    let mut i = 0;
    while i < b.len() {
        if !(b[i].is_ascii_alphabetic() || b[i] == b'_') {
            i += 1;
            continue;
        }
        let start = i;
        while i < b.len() && is_word(b[i]) {
            i += 1;
        }
        let word = &body[start..i];
        if start < runtime_parts_start { continue; }
        if start > 0 && (is_word(b[start - 1]) || b[start - 1] == b'.') {
            continue;
        }
        let (cap_proc, typed) = match word {
            "PROC_REF" => (false, false),
            "TYPE_PROC_REF" => (false, true),
            "CAP_PROC" => (true, false),
            _ => continue,
        };
        let rest = &body[i..];
        let skip = rest.len() - rest.trim_start().len();
        if !rest.trim_start().starts_with('(') {
            continue;
        }
        let open = i + skip;
        let Some(close) = matching_paren(body, open) else { continue };
        let args = super::decls::split_args(&body[open + 1..close]);
        let (ty, proc) = if typed {
            (args.first().cloned().unwrap_or_default(), args.get(1).cloned().unwrap_or_default())
        } else {
            (owner.clone(), args.first().cloned().unwrap_or_default())
        };
        if proc.is_empty() || !proc.chars().all(|c| c.is_alphanumeric() || c == '_') {
            continue;
        }
        // The innermost hook form around this reference.
        let mut best: Option<&(usize, usize, usize)> = None;
        for r in &ranges {
            let (idx, s, e) = *r;
            let kw = HOOK_FORMS[idx].kw;
            // A named `when_proc = PROC_REF(x)` / `repeats = proc_value(PROC_REF(x))` / `because = PROC_REF(x)` covers only the reference written
            // right after its `=` (through a proc_value() leaf), not the next named
            // argument of the same entry (`adjacency(..., when = nameof(v), changed = PROC_REF(y))`).
            let covers = if matches!(kw, "because" | "when" | "repeats" | "answerer" | "remote" | "remote_because" | "until" | "after_step") && s == e { start >= s && start <= s + 64 && body.get(s..start).is_some_and(|t| { let t = t.trim(); t == "=" || t.strip_prefix('=').is_some_and(|r| r.trim() == "proc_value(") }) } else { start >= s && start < e };
            if covers && best.map(|b| s >= b.1).unwrap_or(true) {
                best = Some(r);
            }
        }
        let Some(&(idx, bs, be)) = best else { continue };
        let f = &HOOK_FORMS[idx];
        // `asks(..., when = PROC_REF(x))`: the step's own condition, asked with the op's context when the step is reached (pending_op).
        let in_asks_when = f.kw == "when"
            && bs == be
            && ranges.iter().any(|&(oidx, s, e)| HOOK_FORMS[oidx].kw == "asks" && s != e && start >= s && start < e);
        // A then() or when() inside a hook that carries its own context (instead, adjusts_with, on_notice, on_op, on_change, after_init) runs in that context.
        let in_op_when = f.kw == "when" && enclosing_op_start(body, start).is_some_and(|op_start| {
            !ranges.iter().any(|&(oidx, s, e)| s > op_start && s != e && start >= s && start < e
                && matches!(HOOK_FORMS[oidx].kw, "every" | "after" | "delayed" | "contributes" | "contributes_to" | "factors" | "outputs" | "look_layer" | "look_glow"))
        });
        let mut ctx = if in_asks_when || in_op_when { Ctx::Op } else { f.ctx };
        let mut notice = String::new();
        let mut role = f.role;
        // registry(when =) decides initial membership once. Rekey/movement only watches
        // its key; treating this predicate as a persistent input invents a subscription.
        if f.kw == "when" && bs == be && enclosing_call_start(body, start, "registry").is_some() {
            role = Role::InitCondition;
        }
        if matches!(f.kw, "then" | "when") {
            let mut outer: Option<&(usize, usize, usize)> = None;
            for r in &ranges {
                let (oidx, s, e) = *r;
                let kw = HOOK_FORMS[oidx].kw;
                let carries_context = matches!(kw, "instead" | "on_notice" | "on_op" | "on_change" | "after_init")
                    || (f.kw == "then" && matches!(kw, "every" | "after" | "delayed"));
                if carries_context && s != e && start >= s && start < e && outer.map(|o| s >= o.1).unwrap_or(true) {
                    outer = Some(r);
                }
            }
            if let Some(&(oidx, s, e)) = outer {
                ctx = HOOK_FORMS[oidx].ctx;
                if f.kw == "then" && HOOK_FORMS[oidx].role == Role::Reaction {
                    role = Role::Reaction;
                }
                match HOOK_FORMS[oidx].kw {
                    "on_notice" => notice = split_args(&body[s..e]).first().cloned().unwrap_or_default(),
                    "on_op" => notice = "/datum/notice/op_done".to_string(),
                    _ => {}
                }
            }
        }
        // Runtime observe is extend(action, parts...) or on_notice(notice, parts...),
        // selected by its trigger. Requirements still receive the operation query.
        if let Some(trigger) = runtime_trigger {
            if matches!(f.kw, "then" | "when" | "instead" | "adjusts_with") {
                ctx = if trigger.starts_with("/datum/act/") { Ctx::Action } else { Ctx::Notice };
                notice = trigger.to_string();
                if f.kw == "then" { role = Role::Reaction; }
            }
        }
        let condition_value = f.kw == "on_change" && split_args(&body[bs..be]).first().is_some_and(|argument| {
            body[bs..be].find(argument).is_some_and(|offset| start >= bs + offset && start < bs + offset + argument.len())
        });
        if condition_value { ctx = Ctx::Eval; }
        if condition_value { role = Role::Output; }
        let ui_args = if f.kw == "then" && ctx == Ctx::Op { op_ui_args(body, start) } else { None };
        out.push(HandlerRef { owner: ty, cap_proc, cap_type: cap_type.clone(), proc, form: f.kw, ctx, role, rel: m.rel.clone(), line: m.line_at(start), notice, ui_args });
    }
}

/// The innermost operation containing this reference; ordinary op when() is evaluated by op_cond with the full operation context.
fn enclosing_op_start(body: &str, pos: usize) -> Option<usize> {
    enclosing_call_start(body, pos, "op")
}

fn enclosing_call_start(body: &str, pos: usize, name: &str) -> Option<usize> {
    let bytes = body.as_bytes();
    let mut found = None;
    let mut i = 0;
    while i < pos {
        if bytes[i] == b'"' || bytes[i] == b'\'' {
            let quote = bytes[i];
            i += 1;
            while i < pos {
                if bytes[i] == b'\\' { i += 2; continue; }
                if bytes[i] == quote { i += 1; break; }
                i += 1;
            }
            continue;
        }
        if bytes[i].is_ascii_alphabetic() || bytes[i] == b'_' {
            let begin = i;
            while i < bytes.len() && (bytes[i].is_ascii_alphanumeric() || bytes[i] == b'_') { i += 1; }
            if &body[begin..i] == name {
                let mut open = i;
                while open < bytes.len() && bytes[open].is_ascii_whitespace() { open += 1; }
                if bytes.get(open) == Some(&b'(') && matching_paren(body, open).is_some_and(|close| pos > open && pos < close) { found = Some(open); }
            }
        } else { i += 1; }
    }
    found
}

/// The `arg("name", ...)` names of the `ui_act(...)` / `topic(...)` bindings of the innermost `op(...)` call around `pos` of `body`; `None` when
/// that op has neither binding (or no op surrounds `pos`).
fn op_ui_args(body: &str, pos: usize) -> Option<Vec<String>> {
    let b = body.as_bytes();
    let mut innermost: Option<(usize, usize)> = None;
    let mut i = 0;
    while i < b.len() {
        if !(b[i].is_ascii_alphabetic() || b[i] == b'_') {
            i += 1;
            continue;
        }
        let start = i;
        while i < b.len() && is_word(b[i]) {
            i += 1;
        }
        if &body[start..i] != "op" || (start > 0 && (is_word(b[start - 1]) || b[start - 1] == b'.')) {
            continue;
        }
        let rest = &body[i..];
        let skip = rest.len() - rest.trim_start().len();
        if !rest.trim_start().starts_with('(') {
            continue;
        }
        let open = i + skip;
        if let Some(close) = matching_paren(body, open) {
            if open < pos && pos < close && innermost.map(|(o, _)| open > o).unwrap_or(true) {
                innermost = Some((open, close));
            }
        }
    }
    let (open, close) = innermost?;
    let text = &body[open + 1..close];
    let tb = text.as_bytes();
    let mut names = Vec::new();
    let mut bound = false;
    let mut j = 0;
    while j < tb.len() {
        if !(tb[j].is_ascii_alphabetic() || tb[j] == b'_') {
            j += 1;
            continue;
        }
        let start = j;
        while j < tb.len() && is_word(tb[j]) {
            j += 1;
        }
        let word = &text[start..j];
        if start > 0 && (is_word(tb[start - 1]) || tb[start - 1] == b'.') {
            continue;
        }
        let rest = &text[j..];
        let skip = rest.len() - rest.trim_start().len();
        if !rest.trim_start().starts_with('(') {
            continue;
        }
        match word {
            "ui_act" | "topic" | "topic_in" => bound = true,
            "arg" => {
                let open_arg = j + skip;
                if let Some(close_arg) = matching_paren(text, open_arg) {
                    let args = super::decls::split_args(&text[open_arg + 1..close_arg]);
                    if let Some(name) = args.first() {
                        names.push(name.trim().trim_matches('"').to_string());
                    }
                }
            }
            _ => {}
        }
    }
    if bound {
        Some(names)
    } else {
        None
    }
}

/// The `holder = /type` / `of = /type` parameter of a capability marker, if given.
fn holder_arg(m: &Marker) -> String {
    for a in &m.args {
        let c = a.replace(' ', "");
        for p in ["holder=", "of="] {
            if let Some(v) = c.strip_prefix(p) {
                if v.starts_with('/') {
                    return v.to_string();
                }
            }
        }
    }
    String::new()
}

#[cfg(test)]
mod context_tests {
    use super::*;
    use crate::tree::{SourceFile, Tree};

    fn handlers(source: &str) -> Vec<HandlerRef> {
        let file = SourceFile::from_text("code/content/probe.dm", source);
        let tree = Tree::from_files(vec![file]);
        let decls = Decls::get(&tree);
        let found = discover(&decls);
        assert!(!found.is_empty(), "the fixture must discover its declarations");
        found
    }

    #[test]
    fn runtime_observe_typed_requirements_are_read_roots() {
        let found = handlers("/datum/test/proc/register()\n\tvar/H = observe(box, /datum/act/insert, P, needs(req(TYPE_PROC_REF(/datum/probe, admission))))\n");
        assert_eq!(found.len(), 1);
        let handler = &found[0];
        assert_eq!(handler.owner, "/datum/probe");
        assert_eq!(handler.proc, "admission");
        assert_eq!(handler.ctx, Ctx::Op);
        assert_eq!(handler.role, Role::Requirement);
        assert!(handler.role.reads_covered());
        assert_eq!(handler.line, 2);
    }

    #[test]
    fn runtime_observe_preserves_typed_event_effects_and_op_requirements() {
        let found = handlers("/proc/install()\n\tobserve(host, /datum/notice/ended, listener, then(TYPE_PROC_REF(/datum/probe, heard)))\n\tobserve(host, /datum/act/strike, listener, instead(when(TYPE_PROC_REF(/datum/probe, blocks))), needs(req(TYPE_PROC_REF(/datum/probe, admission))))\n");
        let heard = found.iter().find(|h| h.proc == "heard").unwrap();
        assert_eq!(heard.ctx, Ctx::Notice);
        assert_eq!(heard.notice, "/datum/notice/ended");
        assert_eq!(heard.role, Role::Reaction);
        let blocks = found.iter().find(|h| h.proc == "blocks").unwrap();
        assert_eq!(blocks.ctx, Ctx::Action);
        assert_eq!(blocks.notice, "/datum/act/strike");
        let admission = found.iter().find(|h| h.proc == "admission").unwrap();
        assert_eq!(admission.ctx, Ctx::Op);
        assert_eq!(admission.role, Role::Requirement);
    }

    #[test]
    fn runtime_observe_exact_act_root_uses_notice_delivery() {
        // observe() only uses action hooks for descendants of /datum/act/action;
        // the exact /datum/act root takes the notice-delivery branch.
        let found = handlers("/proc/test()\n\tobserve(source, /datum/act, listener, then(TYPE_PROC_REF(/datum/probe, heard)))\n");
        assert_eq!(found.len(), 1);
        assert_eq!(found[0].ctx, Ctx::Notice);
        assert_eq!(found[0].notice, "/datum/act");
        assert_eq!(found[0].role, Role::Reaction);
    }

    #[test]
    fn runtime_legacy_key_subscription_is_not_an_act_callback() {
        let file = SourceFile::from_text("code/content/probe.dm", "/proc/test()\n\tobserve(source, on_change(list(key), TYPE_PROC_REF(/datum/probe, on_key)), listener, TYPE_PROC_REF(/datum/probe, on_key))\n");
        let tree = Tree::from_files(vec![file]);
        assert!(discover(&Decls::get(&tree)).is_empty());
    }

    #[test]
    fn runtime_observe_ignores_strings_comments_and_member_calls() {
        let file = SourceFile::from_text("code/content/probe.dm",
            "/proc/observe(a, b, c, d)\n\treturn\n/proc/test()\n\tvar/text = \"observe(a, b, c, needs(req(TYPE_PROC_REF(/datum/probe, string_fake))))\"\n\t// observe(a, b, c, needs(req(TYPE_PROC_REF(/datum/probe, comment_fake))))\n\tx.observe(a, b, c, needs(req(TYPE_PROC_REF(/datum/probe, member_fake))))\n");
        let tree = Tree::from_files(vec![file]);
        assert!(discover(&Decls::get(&tree)).is_empty());
    }

    #[test]
    fn change_value_getter_is_an_output_but_handler_is_a_reaction() {
        let found = handlers("CAPABILITIES(/datum/probe)\n\ton_change(all_of(PROC_REF(value), PROC_REF(other)), ANY, then(PROC_REF(deliver)))\n");
        let value = found.iter().find(|h| h.proc == "value").unwrap();
        assert_eq!(value.ctx, Ctx::Eval);
        assert_eq!(value.role, Role::Output);
        assert!(value.role.reads_covered());
        assert_eq!(found.iter().find(|h| h.proc == "other").unwrap().role, Role::Output);
        let deliver = found.iter().find(|h| h.proc == "deliver").unwrap();
        assert_eq!(deliver.ctx, Ctx::Notice);
        assert_eq!(deliver.role, Role::Reaction);
    }

    #[test]
    fn requirement_protocol_callbacks_keep_purity_reads_and_distinct_return_shapes() {
        let found = handlers("CAPABILITIES(/datum/probe)\n\top(\"use\", needs(req(PROC_REF(reason)), req_bool(PROC_REF(boolean))), then(PROC_REF(effect)))\n");
        let reason = found.iter().find(|handler| handler.proc == "reason").unwrap();
        let boolean = found.iter().find(|handler| handler.proc == "boolean").unwrap();
        assert_eq!(reason.ctx, Ctx::Op);
        assert_eq!(reason.role, Role::Requirement);
        assert!(!reason.role.boolean());
        assert_eq!(boolean.ctx, Ctx::Op);
        assert_eq!(boolean.role, Role::BooleanRequirement);
        assert!(boolean.role.boolean());
        for handler in [reason, boolean] {
            assert!(handler.role.pure());
            assert!(handler.role.reads_covered());
        }
    }

    #[test]
    fn requirement_protocol_window_remote_predicate_stays_boolean_with_its_own_reason() {
        let found = handlers("CAPABILITIES(/datum/probe)\n\top(\"use\", needs(req_window_usable(remote = PROC_REF(remote_allowed), remote_because = PROC_REF(remote_refusal)), req(PROC_REF(final_requirement))), then(PROC_REF(effect)))\n");
        let remote = found.iter().find(|handler| handler.proc == "remote_allowed").unwrap();
        assert_eq!(remote.ctx, Ctx::Op);
        assert_eq!(remote.role, Role::Condition);
        assert!(remote.role.boolean());
        assert!(remote.role.pure());
        assert!(remote.role.reads_covered());
        let refusal = found.iter().find(|handler| handler.proc == "remote_refusal").unwrap();
        assert_eq!(refusal.ctx, Ctx::Op);
        assert_eq!(refusal.role, Role::Reason);
        assert!(!refusal.role.boolean());
        assert_eq!(found.iter().find(|handler| handler.proc == "final_requirement").unwrap().role, Role::Requirement);
        assert_eq!(found.iter().find(|handler| handler.proc == "effect").unwrap().role, Role::Effect);
    }

    #[test]
    fn only_notice_carried_then_handlers_gain_reaction_role() {
        let found = handlers("CAPABILITIES(/datum/probe)
	on_notice(/datum/notice/probe, then(PROC_REF(noticed)))
	on_op(\"use\", then(PROC_REF(completed)))
	every(10, then(PROC_REF(tick)))
	op(\"ordinary\", then(PROC_REF(effect)))
");
        for name in ["noticed", "completed"] {
            let handler = found.iter().find(|h| h.proc == name).unwrap();
            assert_eq!(handler.role, Role::Reaction);
            assert_eq!(handler.ctx, Ctx::Notice);
        }
        assert_eq!(found.iter().find(|h| h.proc == "tick").unwrap().role, Role::Effect);
        assert_eq!(found.iter().find(|h| h.proc == "effect").unwrap().role, Role::Effect);
    }

    #[test]
    fn operation_when_receives_full_op_but_periodic_when_does_not() {
        let found = handlers("CAPABILITIES(/datum/probe)\n\top(\"use\", item(/obj), when(PROC_REF(offered)), then(PROC_REF(use)))\n\top(\"nested\", every(10, when = PROC_REF(ready), then(PROC_REF(tick))))\n\tevery(10, when = PROC_REF(standalone_ready), then(PROC_REF(standalone_tick)))\n");
        assert_eq!(found.iter().find(|h| h.proc == "offered").unwrap().ctx, Ctx::Op);
        assert_eq!(found.iter().find(|h| h.proc == "ready").unwrap().ctx, Ctx::Eval);
        assert_eq!(found.iter().find(|h| h.proc == "standalone_ready").unwrap().ctx, Ctx::Eval);
        assert_eq!(found.iter().find(|h| h.proc == "tick").unwrap().ctx, Ctx::Timer);
    }

    #[test]
    fn nested_every_members_effect_uses_timer_context() {
        let found = handlers("CAPABILITIES(/datum/system/probe)\n\tevery(10, then(PROC_REF(visit)), members = /datum/member, when = PROC_REF(ready))\n\top(\"ordinary\", then(PROC_REF(ordinary)))\n");
        let visit = found.iter().find(|h| h.proc == "visit").unwrap();
        assert_eq!(visit.ctx, Ctx::Timer);
        assert_eq!(visit.form, "then");
        assert_eq!(found.iter().find(|h| h.proc == "ready").unwrap().ctx, Ctx::Eval, "every admission conditions remain evaluation contexts");
        assert_eq!(found.iter().find(|h| h.proc == "ordinary").unwrap().ctx, Ctx::Op, "ordinary effects retain operation contexts");
    }

    #[test]
    fn nearest_timer_carrier_wins_and_does_not_take_ui_args() {
        let found = handlers("CAPABILITIES(/datum/probe)\n\top(\"press\", ui_act(\"press\", arg(\"value\")), on_notice(/datum/notice/probe, delayed(10, then(PROC_REF(later)))))\n");
        let later = found.iter().find(|h| h.proc == "later").unwrap();
        assert_eq!(later.ctx, Ctx::Timer, "a delayed effect receives a timer rather than its enclosing notice");
        assert!(later.ui_args.is_none(), "timer callbacks do not inherit UI invocation parameters");
    }
    #[test]
    fn registry_when_is_pure_but_init_only_while_live_conditions_remain_reactive() {
        let found = handlers("CAPABILITIES(/obj/probe)\n\tregistry(\"joins\", when = PROC_REF(initial_join))\n\top(\"use\", when(PROC_REF(live_gate)), then(PROC_REF(effect)))\n\tevery(1, then(PROC_REF(step)), when = PROC_REF(periodic_gate))\n");
        let initial = found.iter().find(|h| h.proc == "initial_join").unwrap();
        assert_eq!(initial.role, Role::InitCondition);
        assert!(initial.role.pure() && initial.role.boolean());
        assert!(!initial.role.reads_covered());
        for name in ["live_gate", "periodic_gate"] {
            let live = found.iter().find(|h| h.proc == name).unwrap();
            assert_eq!(live.role, Role::Condition);
            assert!(live.role.reads_covered());
        }
    }

    #[test]
    fn quoted_registry_text_does_not_hide_a_live_condition() {
        let found = handlers("CAPABILITIES(/obj/probe)\n\top(\"registry(fake(\", when(PROC_REF(live_gate)), then(PROC_REF(effect)))\n");
        assert_eq!(found.iter().find(|h| h.proc == "live_gate").unwrap().role, Role::Condition);
    }

}

/// Which argument of an entry constructor holds a handler: a position, or a named argument (`apply = PROC_REF(x)`) that may also be written
/// at its position.
#[derive(Clone, Copy, Debug)]
pub enum ArityArg {
    Pos(usize),
    Named(&'static str, Option<usize>),
}

/// A lifecycle entry whose handler the engine calls with plain arguments (not a datum/act context): how many it passes.
pub struct ArityForm {
    pub kw: &'static str,
    pub arg: ArityArg,
    pub passes: usize,
    /// What the engine passes, for the message.
    pub call: &'static str,
}

/// Every entry form whose handler takes plain arguments, with the call the engine makes (code/engine/lifeforms/*.dm). `setup()` is listed
/// with 0 and read as 1 when the entry says `mapload = TRUE` (setup.dm: `x(mapload)`).
pub const ARITY_FORMS: &[ArityForm] = &[
    ArityForm { kw: "setup", arg: ArityArg::Pos(0), passes: 0, call: "x() (x(mapload) with mapload = TRUE), setup.dm" },
    ArityForm { kw: "name_prefix", arg: ArityArg::Pos(0), passes: 0, call: "x(), setup.dm" },
    ArityForm { kw: "param", arg: ArityArg::Named("apply", Some(5)), passes: 1, call: "apply(value), params.dm" },
    ArityForm { kw: "param", arg: ArityArg::Named("default", Some(2)), passes: 0, call: "default(), params.dm" },
    ArityForm { kw: "preset", arg: ArityArg::Pos(1), passes: 1, call: "x(target), preset.dm" },
    ArityForm { kw: "rolls", arg: ArityArg::Pos(1), passes: 2, call: "x(roller, target), rolls.dm" },
    ArityForm { kw: "derives", arg: ArityArg::Pos(1), passes: 1, call: "x(target), derives.dm" },
    ArityForm { kw: "per_type", arg: ArityArg::Pos(1), passes: 1, call: "build(var_name), per_type.dm" },
    ArityForm { kw: "variants", arg: ArityArg::Pos(1), passes: 0, call: "table(), variants.dm" },
    ArityForm { kw: "keeps_if", arg: ArityArg::Pos(0), passes: 0, call: "cond(), keeps_if.dm" },
    ArityForm { kw: "keeps_if", arg: ArityArg::Named("instead", Some(2)), passes: 0, call: "instead(), keeps_if.dm" },
    ArityForm { kw: "adjacency", arg: ArityArg::Named("connects", Some(2)), passes: 2, call: "connects(other, bit), adjacency.dm" },
    ArityForm { kw: "adjacency", arg: ArityArg::Named("changed", Some(5)), passes: 1, call: "changed(mask), adjacency.dm" },
    ArityForm { kw: "on_ending", arg: ArityArg::Pos(0), passes: 2, call: "x(cause, by), lifetimes.dm" },
    ArityForm { kw: "tooltip", arg: ArityArg::Pos(0), passes: 1, call: "x(user), input.dm" },
    ArityForm { kw: "radio_listen", arg: ArityArg::Named("filter", Some(1)), passes: 0, call: "filter(), registry.dm" },
    ArityForm { kw: "radio_listen", arg: ArityArg::Named("via", Some(2)), passes: 1, call: "via(freq), registry.dm" },
];

/// A handler of an [`ARITY_FORMS`] entry.
#[derive(Clone, Debug)]
pub struct ArityRef {
    pub owner: String,
    pub proc: String,
    pub form: &'static str,
    pub passes: usize,
    pub call: &'static str,
    pub rel: String,
    pub line: u32,
}

/// `PROC_REF(x)` / `TYPE_PROC_REF(/t, x)` in `arg`: (type or "" for the holder, proc).
fn arity_proc(arg: &str) -> Option<(String, String)> {
    let a = arg.trim();
    let (typed, inner) = if let Some(r) = a.strip_prefix("TYPE_PROC_REF") {
        (true, r.trim_start())
    } else if let Some(r) = a.strip_prefix("PROC_REF") {
        (false, r.trim_start())
    } else {
        return None;
    };
    let inner = inner.strip_prefix('(')?.strip_suffix(')')?;
    let parts = split_args(inner);
    let (ty, proc) = if typed { (parts.first()?.clone(), parts.get(1)?.clone()) } else { (String::new(), parts.first()?.clone()) };
    if proc.is_empty() || !proc.chars().all(|c| c.is_alphanumeric() || c == '_') {
        return None;
    }
    Some((ty, proc))
}

/// `name = value` of an argument (not `==`): (name, value).
fn named_arg(a: &str) -> Option<(&str, &str)> {
    let (k, v) = a.split_once('=')?;
    if v.starts_with('=') || k.ends_with('!') || k.ends_with('<') || k.ends_with('>') {
        return None;
    }
    let k = k.trim();
    (!k.is_empty() && k.chars().all(|c| c.is_alphanumeric() || c == '_')).then(|| (k, v.trim()))
}

/// Every handler of an [`ARITY_FORMS`] entry in a `CAPABILITIES` block (the holder type is known there).
pub fn discover_arity(decls: &Decls) -> Vec<ArityRef> {
    let mut out = Vec::new();
    for m in &decls.markers {
        if m.name != "CAPABILITIES" {
            continue;
        }
        let owner = m.args.first().cloned().unwrap_or_default();
        if owner.is_empty() {
            continue;
        }
        let body = &m.body;
        let b = body.as_bytes();
        let mut i = 0;
        let mut in_str = false;
        while i < b.len() {
            let c = b[i];
            if c == b'"' {
                in_str = !in_str;
                i += 1;
                continue;
            }
            if in_str || !(c.is_ascii_alphabetic() || c == b'_') {
                i += 1;
                continue;
            }
            let start = i;
            while i < b.len() && is_word(b[i]) {
                i += 1;
            }
            if start > 0 && (is_word(b[start - 1]) || b[start - 1] == b'.' || b[start - 1] == b'/') {
                continue;
            }
            let word = &body[start..i];
            if !ARITY_FORMS.iter().any(|f| f.kw == word) {
                continue;
            }
            let rest = &body[i..];
            let skip = rest.len() - rest.trim_start().len();
            if !rest.trim_start().starts_with('(') {
                continue;
            }
            let open = i + skip;
            let Some(close) = matching_paren(body, open) else { continue };
            let args = split_args(&body[open + 1..close]);
            let named = |name: &str| -> Option<String> { args.iter().find_map(|a| named_arg(a).filter(|(k, _)| *k == name).map(|(_, v)| v.to_string())) };
            let positional: Vec<&String> = args.iter().filter(|a| named_arg(a).is_none()).collect();
            let mapload = named("mapload").is_some_and(|v| v == "TRUE" || v == "1");
            for f in ARITY_FORMS.iter().filter(|f| f.kw == word) {
                let arg = match f.arg {
                    ArityArg::Pos(n) => positional.get(n).map(|s| s.to_string()),
                    ArityArg::Named(name, pos) => named(name).or_else(|| pos.and_then(|n| positional.get(n).map(|s| s.to_string()))),
                };
                let Some((ty, proc)) = arg.as_deref().and_then(arity_proc) else { continue };
                let passes = if f.kw == "setup" && mapload { 1 } else { f.passes };
                out.push(ArityRef { owner: if ty.is_empty() { owner.clone() } else { ty }, proc, form: f.kw, passes, call: f.call, rel: m.rel.clone(), line: m.line_at(start) });
            }
        }
    }
    out
}
