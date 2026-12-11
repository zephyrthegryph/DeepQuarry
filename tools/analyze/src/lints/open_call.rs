//! `open_call`: every call of a proc named at run time is bounded (runtime/docs/typed_contracts.md section 8; doc/rewrite/api_reference.md
//! "Calls by name").
//!
//! A proc value is born from a proc constant (`PROC_REF()`, `TYPE_PROC_REF()`, `GLOBAL_PROC_REF()`), a verb, or a literal
//! `typesof("/x/proc")`; a name is a literal text or a text built from a literal beginning (`"set_[name]"`). Then a `call()` by a proc value
//! or a name reaches only the procs those forms can name, and `runtime/crates/type-infer` follows it like any call. Three forms break that,
//! and each is rejected here:
//!
//! - `text2path(...)` outside `code/host/helpers/text2type.dm`: a path read from text may be any proc. Use `text2type(text)` (a type path
//!   only) or `path_text_exists(text)`.
//! - `typesof("...")` with a text that is not a literal proc or verb branch (`"/mob/proc"`): a computed text may name any proc branch. Pass
//!   the type path.
//! - `call(x, "[name]")` / `call("/proc/[name]")`: a name built with no literal beginning reaches every proc. Start it with the literal the
//!   targets share (`"set_[name]"`), or hold a proc value.
//!
//! - `call(x, name)` whose name is not a literal (a text, a built text with a literal beginning, `PROC_REF()`, `TYPE_PROC_REF()`,
//!   `GLOBAL_PROC_REF()`, `nameof()`) outside the one shared dispatch path (`code/engine/kernel/named_calls.dm`): a name the code computes
//!   goes through `call_named()` / `call_named_list()` (an admin's through `call_named_admin()`), whose guard refuses a proc the code never
//!   takes as a value and an argument that does not fit its parameter (typed_contracts.md section 9, change 6). Rule `guarded` counts the
//!   game's calls through it (not the unit tests', which test the guard); its ceiling (`[lint.open_call.ceilings]`) only shrinks, so a new one is a static call instead.
//!
//! - `admin_global_proc(name)` outside the admin's Call Proc (`code/content/admin/callproc/callproc.dm`): it takes a global proc by a
//!   name an admin typed, the one open boundary, and is called from nowhere else.
//!
//! - `PLANNED_CALL(x, name)` outside the plan dispatchers (`gens::callable_procs::PLANNED_HOMES`): their names are read from plan rows that
//!   only proc-ref slots fill (`PROC_SLOT()`, the `proc_slots` lint), so type-infer bounds them by the callable names with no guard.
//!
//! There are no exceptions: no ALLOW annotation and no list of callers.

use crate::lint::{Cx, Lint, Meta, Policy, Registry, RuleMeta, ScanKind, Sink};
use crate::parity::Parity;
use crate::tree::{SourceFile, CODE_DM};

use super::byname_read::blank_block_comments;
use super::byname_write::{blank_strings, enclosing_proc};

/// The one file that may call `text2path()`.
const TEXT2TYPE_HOME: &str = "code/host/helpers/text2type.dm";
/// The one shared dispatch path of a call named at run time: the only file whose `call(x, name)` takes a computed name.
const DISPATCH_HOME: &str = "code/engine/kernel/named_calls.dm";
/// The one file that may call `admin_global_proc()` (the admin's Call Proc).
const CALLPROC_HOME: &str = "code/content/admin/callproc/callproc.dm";

static META: Meta = Meta {
    name: "open_call",
    group: "",
    label: "open_call",
    legacy: "",
    select: CODE_DM,
    scan: ScanKind::File,
    policy: Policy::Hard,
    rules: &[
        RuleMeta { name: "text2path", hint: "text2path() may return any proc: call text2type(text) (a type path or null) or path_text_exists(text)" },
        RuleMeta { name: "typesof_text", hint: "typesof() of a computed text may list any proc: pass the type path, or a literal \"/type/proc\" branch" },
        RuleMeta { name: "admin_proc", hint: "admin_global_proc() takes any global proc by a typed name: only the admin's Call Proc (WrapAdminProcCall) calls it" },
        RuleMeta { name: "unguarded", hint: "a call by a name the code computes goes through call_named(x, name, args...) / call_named_list(x, name, list), whose guard admits only procs taken as values with fitting arguments" },
        RuleMeta { name: "guarded", hint: "a call through the run-time-named guard: the count only shrinks; name the proc where it is written (PROC_REF()) and call it directly" },
        RuleMeta { name: "planned", hint: "PLANNED_CALL() is the plan dispatchers' call by a proc-ref slot's name (gens/callable_procs.rs PLANNED_HOMES); anywhere else call the proc directly or through call_named()" },
        RuleMeta { name: "built_name", hint: "a call by a name with no literal beginning reaches every proc: start the name with the literal its targets share (\"set_[v]\"), or hold a proc value" },
    ],
    allow: &[],
    lists: &[],
};

struct OpenCall;

/// The calls `word(` on a line (whole word), with the text of each top-level argument (raw, trimmed).
fn calls<'a>(code: &str, raw: &'a str, word: &str) -> Vec<Vec<&'a str>> {
    let b = code.as_bytes();
    let mut out = Vec::new();
    let mut from = 0;
    let pat = format!("{}(", word);
    while let Some(off) = code[from..].find(&pat) {
        let i = from + off;
        from = i + pat.len();
        if i > 0 && (b[i - 1].is_ascii_alphanumeric() || b[i - 1] == b'_' || b[i - 1] == b'.' || b[i - 1] == b'/') {
            continue;
        }
        let start = i + pat.len();
        let mut depth = 1;
        let mut p = start;
        let mut cuts = vec![start];
        while p < b.len() && depth > 0 {
            match b[p] {
                b'(' | b'[' => depth += 1,
                b')' | b']' => depth -= 1,
                b',' if depth == 1 => cuts.push(p + 1),
                _ => {}
            }
            p += 1;
        }
        if depth != 0 {
            continue;
        }
        cuts.push(p);
        let args: Vec<&str> = cuts.windows(2).map(|w| raw.get(w[0]..w[1] - 1).unwrap_or("").trim()).collect();
        out.push(args);
    }
    out
}

/// A text argument's literal beginning (before the first embed), if it is a built text (`"set_[v]"`); `None` for a plain literal or a
/// non-text argument.
fn built_prefix(arg: &str) -> Option<&str> {
    let body = arg.strip_prefix('"')?;
    let at = body.find('[')?;
    // An escaped bracket is literal text, not an embed.
    if at > 0 && body.as_bytes()[at - 1] == b'\\' {
        return None;
    }
    Some(&body[..at])
}

/// Whether a built name's literal beginning bounds the procs it can name: something after the last proc or verb marker, and no further
/// path (`"/proc/[x]"` and `"[x]"` name any proc; `"set_[x]"`, `"/proc/log_[x]"` do not).
fn bounded_prefix(pre: &str) -> bool {
    let mut rest = pre;
    for marker in ["/proc/", "/verb/"] {
        if let Some(at) = rest.rfind(marker) {
            rest = &rest[at + marker.len()..];
        }
    }
    !rest.is_empty() && !rest.contains('/')
}

/// A name whose procs are known where it is written: a text literal, or a proc reference.
fn literal_name(arg: &str) -> bool {
    arg.starts_with('"') || ["PROC_REF(", "TYPE_PROC_REF(", "GLOBAL_PROC_REF(", "nameof("].iter().any(|p| arg.starts_with(p))
}

/// The findings on one line: (rule, the text to report).
fn findings(rel: &str, code: &str, raw: &str) -> Vec<(&'static str, String)> {
    let mut out = Vec::new();
    if rel != TEXT2TYPE_HOME {
        for args in calls(code, raw, "text2path") {
            out.push(("text2path", format!("text2path({})", args.join(", "))));
        }
    }
    if rel != TEXT2TYPE_HOME && rel != CALLPROC_HOME {
        for args in calls(code, raw, "admin_global_proc") {
            out.push(("admin_proc", format!("admin_global_proc({})", args.join(", "))));
        }
    }
    for args in calls(code, raw, "typesof") {
        for a in args {
            if !a.starts_with('"') {
                continue;
            }
            let literal_branch = !a.contains('[') && (a.ends_with("/proc\"") || a.ends_with("/verb\""));
            if !literal_branch {
                out.push(("typesof_text", format!("typesof({})", a)));
            }
        }
    }
    // The count is of the game's calls through the guard: the unit tests call it to test the guard itself.
    if rel != DISPATCH_HOME && !rel.starts_with("code/tests/") {
        for word in ["call_named", "call_named_list", "call_global_named", "call_named_admin", "call_global_admin"] {
            for args in calls(code, raw, word) {
                out.push(("guarded", format!("{word}({})", args.join(", "))));
            }
        }
    }
    if !crate::gens::callable_procs::PLANNED_HOMES.contains(&rel) {
        for word in ["PLANNED_CALL", "PLANNED_CALL_GLOBAL"] {
            for args in calls(code, raw, word) {
                out.push(("planned", format!("{word}({})", args.join(", "))));
            }
        }
    }
    for args in calls(code, raw, "call") {
        // `call(name)` / `call(obj, name)`: the name is the last argument (`call(lib, func)` of a library is call_ext()).
        let Some(name) = args.last() else { continue };
        if args.len() > 2 {
            continue;
        }
        if let Some(pre) = built_prefix(name) {
            if !bounded_prefix(pre) {
                out.push(("built_name", format!("call({})", args.join(", "))));
            }
        } else if args.len() == 2 && rel != DISPATCH_HOME && !literal_name(name) {
            out.push(("unguarded", format!("call({})", args.join(", "))));
        }
    }
    out
}

impl Lint for OpenCall {
    fn meta(&self) -> &Meta {
        &META
    }

    fn scan_file(&self, _cx: &Cx, f: &SourceFile, out: &mut Sink) {
        if f.rel.starts_with("code/engine/_generated/") || _cx.exempt(&f.rel) {
            return;
        }
        let t = &f.raw().text;
        if !t.contains("text2path") && !t.contains("typesof") && !t.contains("call(") && !t.contains("call_named") && !t.contains("call_global_admin") && !t.contains("call_global_named") && !t.contains("admin_global_proc") && !t.contains("PLANNED_CALL") {
            return;
        }
        let text = blank_block_comments(t);
        let raw_lines: Vec<&str> = text.split('\n').collect();
        for (idx, raw) in raw_lines.iter().enumerate() {
            if raw.trim_start().starts_with("//") || raw.trim_start().starts_with('#') {
                continue;
            }
            for (rule, what) in findings(&f.rel, &blank_strings(raw), raw) {
                let site = format!("{}::{}", f.rel, enclosing_proc(&raw_lines, idx));
                let msg = match rule {
                    "text2path" => format!("`{}` in {}: use text2type() or path_text_exists(); text2path() is called only in {}", what, site, TEXT2TYPE_HOME),
                    "admin_proc" => format!("`{}` in {}: only the admin's Call Proc ({}) takes a global proc by name", what, site, CALLPROC_HOME),
                    "typesof_text" => format!("`{}` in {}: typesof() takes a type path or a literal \"/type/proc\" branch", what, site),
                    "planned" => format!("`{}` in {}: only the plan dispatchers call by a proc-ref slot's name", what, site),
                    "guarded" => format!("`{}` in {}: a call through the run-time-named guard (the count only shrinks)", what, site),
                    "unguarded" => format!("`{}` in {}: a computed name goes through call_named() / call_named_list() ({})", what, site, DISPATCH_HOME),
                    _ => format!("`{}` in {}: the name has no literal beginning, so it reaches every proc", what, site),
                };
                out.site_msg(rule, idx + 1, msg);
            }
        }
    }

    fn selftest(&self) -> Result<String, String> {
        let text = "/proc/a(datum/D, n, t)\n\tvar/x = text2path(t)\n\tx = text2type(t)\n\tx = typesof(\"/mob/proc\")\n\tx = typesof(\"[t]/proc\")\n\tx = typesof(/mob)\n\tcall(D, \"set_[n]\")(1)\n\tcall(D, \"[n]\")(1)\n\tcall(\"/proc/[n]\")(1)\n\tcall(\"/proc/log_[n]\")(1)\n\tcall(D, n)(1)\n\thascall(D, \"[n]\")\n\tx = \"text2path(t)\"\n// text2path(t)\n/* call(D, \"[n]\") */\n\tx = typesof(\"/obj\")\n\tx = admin_global_proc(t)\n";
        let mut out = Sink::new();
        let scope = crate::scopes::LintScope::default();
        let tree = crate::tree::Tree::from_files(vec![]);
        let cx = Cx { tree: &tree, meta: &META, scope: &scope };
        let f = SourceFile::from_text("code/a.dm", text);
        out.cur = f.rel.clone();
        self.scan_file(&cx, &f, &mut out);
        let home = SourceFile::from_text(TEXT2TYPE_HOME, "/proc/text2type(text)\n\tvar/path = text2path(text)\n");
        out.cur = home.rel.clone();
        self.scan_file(&cx, &home, &mut out);
        let admin = SourceFile::from_text(CALLPROC_HOME, "/world/proc/W(n)\n\treturn call(admin_global_proc(n))()\n");
        out.cur = admin.rel.clone();
        self.scan_file(&cx, &admin, &mut out);
        let lines: Vec<u32> = out.sites.iter().map(|s| s.line).collect();
        if lines == [2, 5, 8, 9, 11, 16, 17] {
            Ok(String::new())
        } else {
            Err(format!("open_call selftest: sites on lines {:?}, want [2, 5, 8, 9, 11, 16, 17]", lines))
        }
    }

    fn parity(&self) -> Option<Parity> {
        None
    }
}

pub fn register(reg: &mut Registry) {
    reg.add(OpenCall);
}
