//! Declared variable types, read from the DM source (the compiled image keeps no declared types), and how they compare
//! with what the analysis infers (`runtime/docs/type_inference.md` section 6). Declarations are not trusted by the
//! analysis: this only reports where the two agree and where they do not.
//!
//! The scan is line-based: it follows the indentation of type blocks (`/obj/item` then indented `var/x`), path-form
//! declarations (`/obj/item/var/x`), `var` blocks, and skips proc bodies. It reads type vars, and the parameters of a
//! proc header written on one line (`/mob/proc/x(mob/living/L, n = 1)`).

use std::collections::HashMap;
use std::fmt::Write as _;
use std::path::Path;

use crate::lattice::*;
use crate::model::Model;
use crate::report::Class;

const MODIFIERS: &[&str] = &["global", "static", "const", "tmp", "final"];

/// Declared types: `(type path, var name)` and `(proc path, parameter name)` to the declared type path (`""`: untyped).
pub struct Decls {
    pub vars: HashMap<(String, String), String>,
    pub params: HashMap<(String, String), String>,
}

pub fn scan(root: &Path) -> Decls {
    let mut out = HashMap::new();
    let mut params = HashMap::new();
    let mut files = Vec::new();
    for d in ["code", "maps", "interface"] {
        walk(&root.join(d), &mut files);
    }
    files.sort();
    for f in files {
        if let Ok(text) = std::fs::read(&f) {
            scan_file(&String::from_utf8_lossy(&text), &mut out, &mut params);
        }
    }
    Decls { vars: out, params }
}

/// The parameters of a one-line proc header: `(a, mob/living/L, var/n = 1, x as num)`.
fn header_params(proc_path: &str, rest: &str, params: &mut HashMap<(String, String), String>) {
    let Some(open) = rest.find('(') else { return };
    let inner = &rest[open + 1..];
    let mut depth = 0i32;
    let mut cur = String::new();
    let mut args = Vec::new();
    let mut closed = false;
    for ch in inner.chars() {
        match ch {
            '(' | '[' => {
                depth += 1;
                cur.push(ch);
            }
            ')' | ']' if depth > 0 => {
                depth -= 1;
                cur.push(ch);
            }
            ')' => {
                args.push(std::mem::take(&mut cur));
                closed = true;
                break;
            }
            ',' if depth == 0 => args.push(std::mem::take(&mut cur)),
            _ => cur.push(ch),
        }
    }
    if !closed {
        return;
    }
    for a in args {
        let a = a.split('=').next().unwrap_or("").split(" as ").next().unwrap_or("").trim().to_string();
        if a.is_empty() || !a.chars().all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '/') {
            continue;
        }
        let segs: Vec<&str> = a.split('/').filter(|s| !s.is_empty() && *s != "var" && !MODIFIERS.contains(s)).collect();
        let Some((name, ty)) = segs.split_last() else { continue };
        let ty = if ty.is_empty() { String::new() } else { format!("/{}", ty.join("/")) };
        params.entry((proc_path.to_string(), name.to_string())).or_insert(ty);
    }
}

fn walk(dir: &Path, out: &mut Vec<std::path::PathBuf>) {
    let Ok(rd) = std::fs::read_dir(dir) else { return };
    for e in rd.flatten() {
        let p = e.path();
        if p.is_dir() {
            walk(&p, out);
        } else if p.extension().is_some_and(|x| x == "dm") {
            out.push(p);
        }
    }
}

#[derive(Clone)]
enum Ctx {
    Type(Vec<String>),
    VarBlock(Vec<String>),
    Proc,
}

/// Remove comments and string contents from one line, carrying an open block comment across lines.
fn strip(line: &str, in_block: &mut bool) -> String {
    let b = line.as_bytes();
    let mut s = String::new();
    let mut i = 0;
    let mut quote = false;
    while i < b.len() {
        if *in_block {
            if b[i] == b'*' && b.get(i + 1) == Some(&b'/') {
                *in_block = false;
                i += 2;
            } else {
                i += 1;
            }
            continue;
        }
        if quote {
            if b[i] == b'\\' {
                i += 2;
                continue;
            }
            if b[i] == b'"' {
                quote = false;
                s.push('"');
            }
            i += 1;
            continue;
        }
        match b[i] {
            b'/' if b.get(i + 1) == Some(&b'/') => break,
            b'/' if b.get(i + 1) == Some(&b'*') => {
                *in_block = true;
                i += 2;
            }
            b'"' => {
                quote = true;
                s.push('"');
                i += 1;
            }
            c => {
                s.push(c as char);
                i += 1;
            }
        }
    }
    s
}

fn indent_of(line: &str) -> usize {
    let mut n = 0;
    let mut spaces = 0;
    for c in line.chars() {
        match c {
            '\t' => n += 1,
            ' ' => {
                spaces += 1;
                if spaces == 4 {
                    n += 1;
                    spaces = 0;
                }
            }
            _ => break,
        }
    }
    n
}

fn scan_file(text: &str, out: &mut HashMap<(String, String), String>, params: &mut HashMap<(String, String), String>) {
    let mut stack: Vec<(usize, Ctx)> = Vec::new();
    let mut in_block = false;
    let mut cont = false;
    for raw in text.lines() {
        let was_cont = cont;
        cont = raw.trim_end().ends_with('\\');
        if was_cont {
            continue;
        }
        let line = strip(raw, &mut in_block);
        let c = line.trim();
        if c.is_empty() || c.starts_with('#') {
            continue;
        }
        let ind = indent_of(&line);
        while stack.last().is_some_and(|(i, _)| *i >= ind) {
            stack.pop();
        }
        let ctx = stack.last().map(|(_, c)| c.clone()).unwrap_or(Ctx::Type(Vec::new()));
        let base = match &ctx {
            Ctx::Proc => continue,
            Ctx::Type(p) => p.clone(),
            Ctx::VarBlock(p) => {
                // A declaration in a `var` block: `[modifier/]type/name`, or a nested modifier block.
                let head: String = c.chars().take_while(|ch| !matches!(ch, '=' | '[' | ' ' | '\t' | '(')).collect();
                let segs: Vec<&str> = head.split('/').filter(|s| !s.is_empty()).collect();
                if segs.len() == 1 && MODIFIERS.contains(&segs[0]) && !c.contains('=') {
                    stack.push((ind, Ctx::VarBlock(p.clone())));
                    continue;
                }
                declare(p, &segs, out);
                continue;
            }
        };
        let head: String = c.chars().take_while(|ch| !matches!(ch, '=' | '[' | ' ' | '\t' | '(' | '{')).collect();
        let rest = &c[head.len()..];
        let absolute = head.starts_with('/');
        let segs: Vec<&str> = head.split('/').filter(|s| !s.is_empty()).collect();
        if segs.is_empty() || segs.iter().any(|s| !s.chars().all(|ch| ch.is_ascii_alphanumeric() || ch == '_')) {
            continue;
        }
        let mut path = if absolute && ind == 0 { Vec::new() } else { base };
        if let Some(vi) = segs.iter().position(|s| *s == "var") {
            path.extend(segs[..vi].iter().map(|s| s.to_string()));
            let after = &segs[vi + 1..];
            if after.iter().all(|s| MODIFIERS.contains(s)) && !rest.trim_start().starts_with('=') {
                stack.push((ind, Ctx::VarBlock(path)));
            } else {
                declare(&path, after, out);
            }
            continue;
        }
        if segs.iter().any(|s| *s == "proc" || *s == "verb") || rest.trim_start().starts_with('(') {
            if rest.trim_start().starts_with('(') {
                let mut full = path.clone();
                full.extend(segs.iter().map(|s| s.to_string()));
                header_params(&format!("/{}", full.join("/")), rest, params);
            }
            stack.push((ind, Ctx::Proc));
            continue;
        }
        if rest.trim_start().starts_with('=') {
            continue;
        }
        path.extend(segs.iter().map(|s| s.to_string()));
        stack.push((ind, Ctx::Type(path)));
    }
}

fn declare(owner: &[String], segs: &[&str], out: &mut HashMap<(String, String), String>) {
    let segs: Vec<&str> = segs.iter().copied().filter(|s| !MODIFIERS.contains(s)).collect();
    let Some((name, ty)) = segs.split_last() else { return };
    let owner = if owner.is_empty() { "/".to_string() } else { format!("/{}", owner.join("/")) };
    let ty = if ty.is_empty() { String::new() } else { format!("/{}", ty.join("/")) };
    out.entry((owner, name.to_string())).or_insert(ty);
}

/// How one field family's declared type compares with its inferred kinds.
#[derive(Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Debug)]
pub enum Agree {
    /// Declared an object or list type, and every inferred value is that (or null).
    Agrees,
    /// Declared an object type; inferred objects are of a class that is not under it (and not "any object").
    OtherClass,
    /// Declared an object or list type; something other than an object/list/null is inferred.
    OtherKind,
    /// Declared a type; the inferred kinds are unknown (an escape hatch reaches it).
    Unknown,
    /// Untyped, and the inferred kinds are a single kind.
    UntypedSingle,
    /// Untyped and mixed or unknown.
    UntypedMixed,
    /// The declaration was not found by the source scan.
    NotFound,
}

/// How a declared type (`""`: untyped) compares with an inferred set.
pub fn judge(m: &Model, decl: &str, v: AVal) -> Agree {
    let h = &m.hier;
    let class = Class::of(v);
    if decl.is_empty() {
        return if class.single() { Agree::UntypedSingle } else { Agree::UntypedMixed };
    }
    if class == Class::Unknown {
        return Agree::Unknown;
    }
    if decl == "/list" || decl.starts_with("/list/") || decl == "/alist" {
        return if v.bits & !(LIST | NULL) == 0 { Agree::Agrees } else { Agree::OtherKind };
    }
    let dc = h.by_path.get(decl.as_bytes()).copied().unwrap_or(ANY);
    // An `/icon` or `/sound` var also holds a resource file (`'x.dmi'`, `'x.ogg'`).
    let res = if matches!(decl, "/icon" | "/sound") { RES } else { 0 };
    if v.bits & !(OBJ | NULL | res) != 0 {
        Agree::OtherKind
    } else if v.bits & OBJ == 0 || v.obj == ANY || dc == ANY || h.is_sub(v.obj, dc) {
        Agree::Agrees
    } else {
        Agree::OtherClass
    }
}

/// The type a location could be declared with from what the analysis proves (`None`: not one declarable type).
pub fn declarable(m: &Model, v: AVal) -> Option<String> {
    let nn = v.without(NULL);
    Some(match nn.bits {
        NUM => "num".into(),
        STR => "text".into(),
        OBJ if nn.obj != ANY => crate::hier::type_label(m.image, nn.obj),
        LIST => "/list".into(),
        TYPE => "path".into(),
        _ => return None,
    })
}

/// Parameters: declared against inferred, by comparison.
pub fn compare_params(m: &Model, decls: &Decls) -> (HashMap<Agree, usize>, Vec<(Agree, String, String, String)>) {
    let image = m.image;
    let mut counts: HashMap<Agree, usize> = HashMap::new();
    let mut bad = Vec::new();
    for (p, d) in image.procs.iter().enumerate() {
        let Some(path) = d.path.map(|s| image.text(s)) else { continue };
        for (i, prm) in d.params.iter().enumerate() {
            let name = image.text(prm.name).to_string();
            let v = m.vals[m.arg_loc(p as u32, i as u32).unwrap() as usize];
            let Some(decl) = decls.params.get(&(path.clone(), name.clone())) else {
                *counts.entry(Agree::NotFound).or_default() += 1;
                continue;
            };
            let a = judge(m, decl, v);
            *counts.entry(a).or_default() += 1;
            if matches!(a, Agree::OtherClass | Agree::OtherKind) {
                bad.push((a, format!("{path}({name})"), decl.clone(), m.hier.show(v, image)));
            }
        }
    }
    bad.sort();
    (counts, bad)
}

pub fn compare(m: &Model, decls: &HashMap<(String, String), String>, which: &str) -> (String, String) {
    let image = m.image;
    let h = &m.hier;
    let mut counts: HashMap<Agree, usize> = HashMap::new();
    let mut bad: Vec<(Agree, String, String, String)> = Vec::new();
    let mut untyped_kinds: HashMap<&'static str, usize> = HashMap::new();
    for (i, f) in m.fields.fields.iter().enumerate() {
        if f.is_static {
            continue;
        }
        let owner = crate::hier::type_label(image, f.root);
        let name = image.text(f.name).to_string();
        let v = m.vals[m.field_loc[i] as usize];
        let Some(decl) = decls.get(&(owner.clone(), name.clone())) else {
            *counts.entry(Agree::NotFound).or_default() += 1;
            continue;
        };
        let class = Class::of(v);
        let a = judge(m, decl, v);
        if a == Agree::UntypedSingle {
            *untyped_kinds.entry(class.name()).or_default() += 1;
        }
        *counts.entry(a).or_default() += 1;
        if matches!(a, Agree::OtherClass | Agree::OtherKind) {
            bad.push((a, format!("{owner}.{name}"), decl.clone(), h.show(v, image)));
        }
    }
    bad.sort();
    let mut md = String::new();
    let mut sum = String::new();
    let _ = writeln!(md, "## Declared types against inferred kinds ({which})\n");
    let _ = writeln!(md, "Declared types come from a scan of the DM source (`declared.rs`); the analysis never reads them.\n");
    let _ = writeln!(md, "| comparison | fields |\n|---|---:|");
    let order = [Agree::Agrees, Agree::OtherClass, Agree::OtherKind, Agree::Unknown, Agree::UntypedSingle, Agree::UntypedMixed, Agree::NotFound];
    for a in order {
        let n = counts.get(&a).copied().unwrap_or(0);
        let _ = writeln!(md, "| {a:?} | {n} |");
        let _ = writeln!(sum, "declared vs inferred ({which}): {a:?}: {n}");
    }
    let mut uk: Vec<_> = untyped_kinds.into_iter().collect();
    uk.sort_by(|a, b| b.1.cmp(&a.1));
    let _ = writeln!(md, "\nUntyped fields with a single inferred kind: {}\n", uk.iter().map(|(k, n)| format!("{k} {n}")).collect::<Vec<_>>().join(", "));
    let _ = writeln!(md, "### Disagreements ({} fields; first 60)\n", bad.len());
    let _ = writeln!(md, "| field | declared | inferred | how |\n|---|---|---|---|");
    for (a, f, d, v) in bad.iter().take(60) {
        let _ = writeln!(md, "| `{f}` | `{d}` | {v} | {a:?} |");
    }
    let _ = writeln!(md);
    (md, sum)
}
