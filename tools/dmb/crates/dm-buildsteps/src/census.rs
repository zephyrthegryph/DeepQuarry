//! The type paths `tools/ci/variant_census.py` sees declared in a file (`parse_file`'s keys): comments and literals blanked
//! (`clean`), statements joined across open brackets and trailing backslashes (`statements`), and the indentation-aware path
//! stack of `parse_one`. Only the keys matter to the mapping manifest (whether a stub's path is declared for real).

use crate::py;
use regex::Regex;
use std::collections::BTreeSet;
use std::sync::OnceLock;

/// `variant_census.clean`: blank comments, replace string and file literals by empty ones; newlines kept (except the one a
/// string broken at the end of its line consumes, as the Python does).
pub fn clean(text: &str) -> String {
    let b = text.as_bytes();
    let n = b.len();
    let mut out: Vec<u8> = Vec::with_capacity(n);
    let find = |from: usize, pat: &[u8]| -> Option<usize> {
        if from >= n {
            return None;
        }
        b[from..].windows(pat.len()).position(|w| w == pat).map(|p| p + from)
    };
    let count_nl = |from: usize, to: usize| b[from..to.min(n)].iter().filter(|&&c| c == b'\n').count();
    let mut i = 0;
    while i < n {
        let k = b[i..].iter().position(|&c| matches!(c, b'/' | b'{' | b'"' | b'\'')).map_or(n, |p| p + i);
        if k > i {
            out.extend_from_slice(&b[i..k]);
            i = k;
            if i >= n {
                break;
            }
        }
        let c = b[i];
        let next = b.get(i + 1).copied();
        if c == b'/' && next == Some(b'/') {
            i = find(i, b"\n").unwrap_or(n);
            continue;
        }
        if c == b'/' && next == Some(b'*') {
            let j = find(i + 2, b"*/").map_or(n, |j| j + 2);
            out.extend(std::iter::repeat(b'\n').take(count_nl(i, j)));
            i = j;
            continue;
        }
        if c == b'{' && next == Some(b'"') {
            let j = find(i + 2, b"\"}").map_or(n, |j| j + 2);
            out.extend_from_slice(b"\"\"");
            out.extend(std::iter::repeat(b'\n').take(count_nl(i, j)));
            i = j;
            continue;
        }
        if c == b'"' {
            let mut j = i + 1;
            let mut depth = 0usize;
            while j < n {
                let d = b[j];
                if d == b'\\' {
                    j += 2;
                    continue;
                }
                if d == b'[' {
                    depth += 1;
                } else if d == b']' && depth > 0 {
                    depth -= 1;
                } else if (d == b'"' || d == b'\n') && depth == 0 {
                    break;
                }
                j += 1;
            }
            out.extend_from_slice(b"\"\"");
            i = j + 1;
            continue;
        }
        if c == b'\'' {
            match find(i + 1, b"'") {
                Some(j) if !b[i..j].contains(&b'\n') => {
                    out.extend_from_slice(b"''");
                    i = j + 1;
                }
                _ => {
                    out.push(c);
                    i += 1;
                }
            }
            continue;
        }
        out.push(c);
        i += 1;
    }
    // Every cut is at an ASCII byte, so the result is valid UTF-8 wherever the input was.
    String::from_utf8(out).unwrap_or_else(|e| String::from_utf8_lossy(e.as_bytes()).into_owned())
}

fn bracket_depth(s: &str) -> i64 {
    s.bytes().fold(0i64, |d, c| match c {
        b'(' | b'[' | b'{' => d + 1,
        b')' | b']' | b'}' => d - 1,
        _ => d,
    })
}

/// `variant_census.statements`: (indent, statement).
pub fn statements(text: &str) -> Vec<(usize, String)> {
    let mut out = Vec::new();
    let mut buf: Option<String> = None;
    let mut indent = 0usize;
    for ln in text.split('\n') {
        match buf.as_mut() {
            None => {
                if py::strip(ln).is_empty() {
                    continue;
                }
                let stripped = ln.trim_start_matches(['\t', ' ']);
                if stripped.starts_with('#') {
                    continue;
                }
                let lead = &ln[..ln.len() - stripped.len()];
                indent = lead.matches('\t').count() + lead.matches(' ').count() / 4;
                buf = Some(stripped.to_string());
            }
            Some(b) => {
                b.push(' ');
                b.push_str(py::strip(ln));
            }
        }
        let b = buf.as_mut().unwrap();
        let depth = bracket_depth(b);
        if b.ends_with('\\') {
            b.pop();
            continue;
        }
        if depth > 0 {
            continue;
        }
        out.push((indent, py::strip(b).to_string()));
        buf = None;
    }
    if let Some(b) = buf {
        if !b.is_empty() {
            out.push((indent, py::strip(&b).to_string()));
        }
    }
    out
}

/// `variant_census.split_assign`.
fn split_assign(s: &str) -> (&str, Option<&str>) {
    let b = s.as_bytes();
    let mut depth = 0i64;
    for (i, &c) in b.iter().enumerate() {
        match c {
            b'(' | b'[' | b'{' => depth += 1,
            b')' | b']' | b'}' => depth -= 1,
            b'=' if depth == 0 => {
                let nxt = b.get(i + 1).copied();
                let prv = if i > 0 { Some(b[i - 1]) } else { None };
                if nxt == Some(b'=') || matches!(prv, Some(b'!' | b'<' | b'>' | b'=')) {
                    continue;
                }
                return (py::strip(&s[..i]), Some(py::strip(&s[i + 1..])));
            }
            _ => {}
        }
    }
    (s, None)
}

#[derive(Clone, Copy, PartialEq)]
enum Kind {
    Caps,
    CapsIn,
    Member,
    Body,
    Other,
    Type,
}

const MEMBER_KW: [&str; 7] = ["var", "proc", "verb", "static", "global", "const", "tmp"];

struct Res {
    macro_root: Regex,
    macro_call: Regex,
    head_ok: Regex,
}

fn res() -> &'static Res {
    static R: OnceLock<Res> = OnceLock::new();
    R.get_or_init(|| Res {
        macro_root: Regex::new(r"^([A-Z_][A-Z0-9_]*)\s*\(\s*(/[\w/]+)").unwrap(),
        macro_call: Regex::new(r"^[A-Z_][A-Z0-9_]*\s*\(").unwrap(),
        head_ok: Regex::new(r"^/?[\w.]+(/[\w.]+)*$").unwrap(),
    })
}

/// Every type path `parse_one` creates for `text` (the file's raw text, as read).
pub fn declared(text: &str) -> BTreeSet<String> {
    let r = res();
    let mut types: BTreeSet<String> = BTreeSet::new();
    let mut stack: Vec<(usize, String, Kind)> = Vec::new();
    for (indent, st) in statements(&clean(text)) {
        while stack.last().is_some_and(|t| t.0 >= indent) {
            stack.pop();
        }
        let top = stack.last().map(|t| (t.1.clone(), t.2));
        if let Some((path, kind)) = &top {
            if matches!(kind, Kind::Caps | Kind::CapsIn) {
                types.insert(path.clone());
                stack.push((indent, path.clone(), Kind::CapsIn));
                continue;
            }
            if matches!(kind, Kind::Member | Kind::Body | Kind::Other) && !(*kind == Kind::Other && path.is_empty()) {
                stack.push((indent, path.clone(), Kind::Body));
                continue;
            }
        }
        let base = top.as_ref().map_or(String::new(), |t| t.0.clone());
        if top.is_none() {
            if let Some(m) = r.macro_root.captures(&st) {
                let path = m[2].to_string();
                types.insert(path.clone());
                if &m[1] == "CAPABILITIES" {
                    stack.push((indent, path, Kind::Caps));
                }
                continue;
            }
            if r.macro_call.is_match(&st) {
                continue;
            }
        }
        let (left, val) = split_assign(&st);
        let paren = left.find('(');
        let head: String = py::strip(paren.map_or(left, |p| &left[..p])).replace(' ', "");
        if head.is_empty() || !r.head_ok.is_match(&head) {
            stack.push((indent, base, Kind::Other));
            continue;
        }
        let segs: Vec<&str> = head.split('/').filter(|s| !s.is_empty()).collect();
        let absolute = head.starts_with('/');
        let prefix: Vec<&str> = if absolute || base.is_empty() { Vec::new() } else { base.split('/').filter(|s| !s.is_empty()).collect() };
        let member = segs.iter().position(|s| MEMBER_KW.contains(s));
        let owner = |tp: Vec<&str>| -> Option<String> { (!tp.is_empty()).then(|| format!("/{}", tp.join("/"))) };
        let last_dropped = || -> Vec<&str> {
            let mut tp = prefix.clone();
            tp.extend_from_slice(&segs[..segs.len().saturating_sub(1)]);
            tp
        };
        let declared_as = if let Some(mi) = member {
            let mut tp = prefix.clone();
            tp.extend_from_slice(&segs[..mi]);
            Some((owner(tp), Kind::Member))
        } else if paren.is_some() || val.is_some() {
            Some((owner(last_dropped()), Kind::Member))
        } else {
            None
        };
        match declared_as {
            Some((None, _)) => stack.push((indent, base, Kind::Other)),
            Some((Some(tpath), kind)) => {
                types.insert(tpath.clone());
                stack.push((indent, tpath, kind));
            }
            None => {
                let mut tp = prefix.clone();
                tp.extend_from_slice(&segs);
                let tpath = format!("/{}", tp.join("/"));
                types.insert(tpath.clone());
                stack.push((indent, tpath, Kind::Type));
            }
        }
    }
    types
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn nested_and_member_declarations() {
        let text = "/obj/item/sign\n\tname = \"x\"\n\tfoo\n\t\tdesc = 1\n\tproc/bar()\n\t\tvar/obj/item/sign/fake = 1\n/obj/item/sign/baz/New()\n\treturn\nCAPABILITIES(/obj/item/caps)\n\tthing\n";
        let got: Vec<String> = declared(text).into_iter().collect();
        assert_eq!(got, ["/obj/item/caps", "/obj/item/sign", "/obj/item/sign/baz", "/obj/item/sign/foo"]);
    }

    #[test]
    fn comments_and_strings_are_blanked() {
        assert_eq!(clean("a // c\nb /* x\ny */ \"s\\\"t\" {\"q\nr\"} 'f'"), "a \nb \n \"\" \"\"\n ''");
    }
}
