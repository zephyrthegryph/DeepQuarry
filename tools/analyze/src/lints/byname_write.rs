//! `byname_write`: every write of a variable by a run-time name is bounded (runtime/docs/typed_contracts.md section 4, change 1;
//! doc/rewrite/api_reference.md "Reflection writes").
//!
//! A write `X.vars[K] = v` (or `+=`, `|=`, `++`, ...) or `global.vars[K] = v` whose name `K` is not a literal text (`"amount"`) or
//! `nameof(x)` reaches any variable, so no analysis can bound it and every field of every type is unknown to the type inference
//! (runtime/docs/type_inference.md section 6). Such a write goes through the generated `X.set_var_by_name(K, v)` instead: one branch per
//! declared variable, each a direct assignment that refuses a value outside the variable's declared type.
//!
//! There are no exceptions: the engine's own writers (relations, ownership, stats, params, derives, ...) call `set_var_by_name()` too,
//! and report a refusal through `declare_report()`. There is no ALLOW annotation and no list of writers.

use crate::lint::{Cx, Lint, Meta, Policy, Registry, RuleMeta, ScanKind, Sink};
use crate::parity::Parity;
use crate::tree::{SourceFile, CODE_DM};

static META: Meta = Meta {
    name: "byname_write",
    group: "",
    label: "byname_write",
    legacy: "",
    select: CODE_DM,
    scan: ScanKind::File,
    policy: Policy::Hard,
    rules: &[RuleMeta {
        name: "unbounded",
        hint: "a write by a computed variable name: call X.set_var_by_name(name, value) (generated, typed) or name the variable directly",
    }],
    allow: &[],
    lists: &[],
};

struct BynameWrite;

/// The name of the proc a line sits in: the nearest unindented definition line above it (`/type/proc/name(`, `/proc/name(`,
/// `/type/name(`), as `/type/proc/name` text up to the parenthesis.
pub(super) fn enclosing_proc(lines: &[&str], idx: usize) -> String {
    for i in (0..=idx).rev() {
        let l = lines[i];
        if l.starts_with('/') {
            if let Some(p) = l.find('(') {
                return l[..p].trim().to_string();
            }
        }
    }
    String::new()
}

/// The raw line with its strings' text and any trailing `//` comment blanked to spaces (a string's quotes kept, an embedded `[...]` kept,
/// so a key's offsets stay those of the raw line).
pub(super) fn blank_strings(raw: &str) -> String {
    let mut out = String::with_capacity(raw.len());
    let b = raw.as_bytes();
    let mut i = 0;
    let mut in_str = false;
    let mut embed = 0;
    while i < b.len() {
        let c = b[i];
        if in_str && embed == 0 {
            if c == b'\\' && i + 1 < b.len() {
                out.push_str("  ");
                i += 2;
                continue;
            }
            if c == b'"' {
                in_str = false;
                out.push('"');
            } else if c == b'[' {
                embed = 1;
                out.push('[');
            } else {
                out.push(' ');
            }
        } else if in_str {
            if c == b'[' {
                embed += 1;
            } else if c == b']' {
                embed -= 1;
            }
            out.push(c as char);
        } else if c == b'"' {
            in_str = true;
            out.push('"');
        } else if c == b'/' && b.get(i + 1) == Some(&b'/') {
            break;
        } else {
            out.push(c as char);
        }
        i += 1;
    }
    out
}

/// Every by-name write on one line: the key's raw text. `code` is the line with strings blanked (`blank_strings`), `raw` the line.
fn writes(code: &str, raw: &str) -> Vec<String> {
    let mut out = Vec::new();
    let b = code.as_bytes();
    let mut from = 0;
    while let Some(off) = code[from..].find("vars[") {
        let i = from + off;
        from = i + 5;
        // `vars` as a whole word: not `my_vars[`.
        if i > 0 && (b[i - 1].is_ascii_alphanumeric() || b[i - 1] == b'_') {
            continue;
        }
        let mut depth = 1;
        let mut p = i + 5;
        while p < b.len() && depth > 0 {
            match b[p] {
                b'[' => depth += 1,
                b']' => depth -= 1,
                _ => {}
            }
            p += 1;
        }
        if depth != 0 {
            continue;
        }
        let rest = code[p..].trim_start();
        let assign = (rest.starts_with('=') && !rest.starts_with("=="))
            || ["+=", "-=", "|=", "&=", "*=", "/=", "^=", "%=", "<<=", ">>=", "||=", "&&=", "++", "--"].iter().any(|op| rest.starts_with(op));
        if !assign {
            continue;
        }
        out.push(raw.get(i + 5..p - 1).unwrap_or("").trim().to_string());
    }
    out
}

/// A key the analysis can bound: one literal text with no embedded expression, or `nameof(x)`.
pub(super) fn bounded(key: &str) -> bool {
    let lit = key.len() >= 2 && key.starts_with('"') && key.ends_with('"') && !key[1..key.len() - 1].contains(['"', '[']);
    lit || (key.starts_with("nameof(") && key.ends_with(')'))
}

impl Lint for BynameWrite {
    fn meta(&self) -> &Meta {
        &META
    }

    fn scan_file(&self, _cx: &Cx, f: &SourceFile, out: &mut Sink) {
        if f.rel.starts_with("code/engine/_generated/") || !f.raw().text.contains("vars[") {
            return;
        }
        let raw_lines: Vec<&str> = f.raw().text.split('\n').collect();
        for (idx, raw) in raw_lines.iter().enumerate() {
            let no = idx + 1;
            if !raw.contains("vars[") || raw.trim_start().starts_with("//") {
                continue;
            }
            for key in writes(&blank_strings(raw), raw) {
                if bounded(&key) {
                    continue;
                }
                let site = format!("{}::{}", f.rel, enclosing_proc(&raw_lines, idx));
                out.site_msg("unbounded", no, format!("`vars[{}]` written in {}: use X.set_var_by_name({}, value)", key, site, key));
            }
        }
    }

    fn selftest(&self) -> Result<String, String> {
        let text = "/proc/a(D, n)\n\tD.vars[n] = 1\n\tD.vars[\"x\"] = 2\n\tD.vars[nameof(y)] += 3\n\tif(D.vars[n] == 1)\n\t\treturn\n\tglobal.vars[\"_s_[n]\"] = 4\n\tmy_vars[n] = 5\n";
        let f = SourceFile::from_text("code/a.dm", text);
        let mut out = Sink::new();
        out.cur = f.rel.clone();
        let scope = crate::scopes::LintScope::default();
        let tree = crate::tree::Tree::from_files(vec![]);
        let cx = Cx { tree: &tree, meta: &META, scope: &scope };
        self.scan_file(&cx, &f, &mut out);
        let lines: Vec<u32> = out.sites.iter().map(|s| s.line).collect();
        if lines == [2, 7] {
            Ok(String::new())
        } else {
            Err(format!("byname_write selftest: sites on lines {:?}, want [2, 7]", lines))
        }
    }

    fn parity(&self) -> Option<Parity> {
        None
    }
}

pub fn register(reg: &mut Registry) {
    reg.add(BynameWrite);
}
