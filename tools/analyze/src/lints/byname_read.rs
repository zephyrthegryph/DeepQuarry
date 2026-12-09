//! `byname_read`: no read of a variable by a run-time name, and no `vars` list as a value (runtime/docs/typed_contracts.md section 7,
//! change 2; doc/rewrite/api_reference.md "Reflection reads").
//!
//! A read `X.vars[K]` (or `global.vars[K]`, `initial(X.vars[K])`, `issaved(X.vars[K])`) whose name `K` is not a literal text or
//! `nameof(x)` may read `"vars"` and so return the `vars` list itself; a `vars` list kept as a value (`L = X.vars`, `X.vars.Copy()`,
//! `X.vars.Find(k)`, a `vars` list passed to a proc) carries every variable of `X` wherever it goes. Either one makes every field of every
//! type unknown to the type inference (runtime/docs/type_inference.md section 1). A read goes through the generated
//! `X.get_var_by_name(K)` / `initial_var_by_name(K)` / `saved_var_by_name(K)` / `global_var_by_name(K)` instead (no `vars` branch).
//!
//! What stays: `X.vars[K]` with a bounded `K` (one literal or `nameof()`), `K in X.vars` (a membership test), and `for(K in X.vars)`
//! (the names). There are no exceptions: no ALLOW annotation and no list of readers.

use crate::lint::{Cx, Lint, Meta, Policy, Registry, RuleMeta, ScanKind, Sink};
use crate::parity::Parity;
use crate::tree::{SourceFile, CODE_DM};

use super::byname_write::{blank_strings, bounded, enclosing_proc};

static META: Meta = Meta {
    name: "byname_read",
    group: "",
    label: "byname_read",
    legacy: "",
    select: CODE_DM,
    scan: ScanKind::File,
    policy: Policy::Hard,
    rules: &[
        RuleMeta {
            name: "unbounded",
            hint: "a read by a computed variable name: call X.get_var_by_name(name) (initial_var_by_name, saved_var_by_name, global_var_by_name) or name the variable directly",
        },
        RuleMeta {
            name: "vars_value",
            hint: "a vars list used as a value: test a name with `name in X.vars`, walk the names with `for(name in X.vars)`, read with X.get_var_by_name(name)",
        },
    ],
    allow: &[],
    lists: &[],
};

struct BynameRead;

/// The text with every `/* ... */` comment's characters blanked to spaces (newlines kept, so line numbers stay). A `/*` inside a string
/// or after `//` on its line does not open one.
pub(super) fn blank_block_comments(text: &str) -> String {
    let b = text.as_bytes();
    let mut out = Vec::with_capacity(b.len());
    let mut i = 0;
    let (mut in_str, mut in_line, mut depth) = (false, false, 0usize);
    while i < b.len() {
        let c = b[i];
        if depth > 0 {
            if c == b'*' && b.get(i + 1) == Some(&b'/') {
                depth -= 1;
                out.extend_from_slice(b"  ");
                i += 2;
                continue;
            }
            if c == b'/' && b.get(i + 1) == Some(&b'*') {
                depth += 1;
                out.extend_from_slice(b"  ");
                i += 2;
                continue;
            }
            out.push(if c == b'\n' { b'\n' } else { b' ' });
            i += 1;
            continue;
        }
        if c == b'\n' {
            in_str = false;
            in_line = false;
        } else if !in_line {
            if in_str {
                if c == b'\\' {
                    out.push(c);
                    if let Some(&n) = b.get(i + 1) {
                        out.push(n);
                    }
                    i += 2;
                    continue;
                }
                if c == b'"' {
                    in_str = false;
                }
            } else if c == b'"' {
                in_str = true;
            } else if c == b'/' && b.get(i + 1) == Some(&b'/') {
                in_line = true;
            } else if c == b'/' && b.get(i + 1) == Some(&b'*') {
                depth = 1;
                out.extend_from_slice(b"  ");
                i += 2;
                continue;
            }
        }
        out.push(c);
        i += 1;
    }
    String::from_utf8(out).unwrap_or_default()
}

/// One finding on a line: (rule, the text to report).
fn findings(code: &str, raw: &str) -> Vec<(&'static str, String)> {
    let mut out = Vec::new();
    let b = code.as_bytes();
    let mut from = 0;
    while let Some(off) = code[from..].find("vars") {
        let i = from + off;
        from = i + 4;
        // `vars` as a whole word: not `my_vars` or `vars_list`.
        if i > 0 && (b[i - 1].is_ascii_alphanumeric() || b[i - 1] == b'_') {
            continue;
        }
        if i + 4 < b.len() && (b[i + 4].is_ascii_alphanumeric() || b[i + 4] == b'_') {
            continue;
        }
        // A declaration of a var named `vars` is not a use (`var/vars`, `/vars`): reported where it is used.
        if i > 0 && b[i - 1] == b'/' {
            continue;
        }
        // `X.vars`: the receiver is the word (or `)`/`]`) before the dot; a bare `vars` is src's.
        let mut j = i + 4;
        while j < b.len() && b[j] == b' ' {
            j += 1;
        }
        if j < b.len() && b[j] == b'[' {
            let mut depth = 1;
            let mut p = j + 1;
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
            let key = raw.get(j + 1..p - 1).unwrap_or("").trim().to_string();
            if !bounded(&key) {
                out.push(("unbounded", format!("vars[{}]", key)));
            }
            continue;
        }
        // `NAMEOF(D, vars)`: the name, checked by the compiler, not the list.
        let pre = code[..i].trim_end();
        if let Some(open) = pre.rfind("NAMEOF(") {
            if pre.ends_with(',') && !pre[open..].contains(')') {
                continue;
            }
        }
        // `K in X.vars` / `for(K in X.vars)`: the receiver chain starts after ` in `.
        // The receiver chain: words, dots, `?.`, and balanced `(...)` / `[...]` groups (`type_trait_of(holder, kind).vars`).
        let mut s = i;
        while s > 0 {
            let c = b[s - 1];
            if c.is_ascii_alphanumeric() || c == b'_' || c == b'.' || c == b'?' {
                s -= 1;
            } else if c == b')' || c == b']' {
                let (open, close) = if c == b')' { (b'(', b')') } else { (b'[', b']') };
                let mut depth = 0;
                let mut k = s;
                while k > 0 {
                    let d = b[k - 1];
                    if d == close {
                        depth += 1;
                    } else if d == open {
                        depth -= 1;
                        if depth == 0 {
                            break;
                        }
                    }
                    k -= 1;
                }
                if k == 0 {
                    break;
                }
                s = k - 1;
            } else {
                break;
            }
        }
        let before = code[..s].trim_end();
        if before.ends_with(" in") || before.ends_with("(in") || before == "in" {
            continue;
        }
        out.push(("vars_value", code[s..i + 4].to_string()));
    }
    out
}

impl Lint for BynameRead {
    fn meta(&self) -> &Meta {
        &META
    }

    fn scan_file(&self, _cx: &Cx, f: &SourceFile, out: &mut Sink) {
        if f.rel.starts_with("code/engine/_generated/") || !f.raw().text.contains("vars") {
            return;
        }
        let text = blank_block_comments(&f.raw().text);
        let raw_lines: Vec<&str> = text.split('\n').collect();
        for (idx, raw) in raw_lines.iter().enumerate() {
            let no = idx + 1;
            if !raw.contains("vars") || raw.trim_start().starts_with("//") {
                continue;
            }
            for (rule, what) in findings(&blank_strings(raw), raw) {
                let site = format!("{}::{}", f.rel, enclosing_proc(&raw_lines, idx));
                let msg = if rule == "unbounded" {
                    format!("`{}` read by a computed name in {}: use get_var_by_name() (or initial_/saved_/global_var_by_name())", what, site)
                } else {
                    format!("`{}` used as a value in {}: only `name in X.vars`, `for(name in X.vars)` and a literal `X.vars[\"name\"]` keep it bounded", what, site)
                };
                out.site_msg(rule, no, msg);
            }
        }
    }

    fn selftest(&self) -> Result<String, String> {
        let text = "/proc/a(datum/D, n)\n\tvar/x = D.vars[n]\n\tx = D.vars[\"x\"]\n\tx = D.vars[nameof(y)]\n\tif(n in D.vars)\n\t\treturn\n\tfor(var/k in D.vars)\n\t\tx = k\n\tvar/list/L = D.vars\n\tx = initial(D.vars[n])\n\tx = global.vars[n]\n\tx = my_vars[n]\n\tx = D.vars.Copy()\n\tx = \"vars[n]\"\n/* a block\nwith vars in it */\n\tx = NAMEOF(D, vars)\n\tif(n in f(D, 1).vars)\n\t\treturn\n\tx = f(D).vars\n";
        let f = SourceFile::from_text("code/a.dm", text);
        let mut out = Sink::new();
        out.cur = f.rel.clone();
        let scope = crate::scopes::LintScope::default();
        let tree = crate::tree::Tree::from_files(vec![]);
        let cx = Cx { tree: &tree, meta: &META, scope: &scope };
        self.scan_file(&cx, &f, &mut out);
        let lines: Vec<u32> = out.sites.iter().map(|s| s.line).collect();
        if lines == [2, 9, 10, 11, 13, 20] {
            Ok(String::new())
        } else {
            Err(format!("byname_read selftest: sites on lines {:?}, want [2, 9, 10, 11, 13, 20]", lines))
        }
    }

    fn parity(&self) -> Option<Parity> {
        None
    }
}

pub fn register(reg: &mut Registry) {
    reg.add(BynameRead);
}
