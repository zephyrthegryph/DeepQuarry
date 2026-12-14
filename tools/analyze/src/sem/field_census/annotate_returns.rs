//! `analyze sem annotate-returns [--objects] [--apply]`: declares the return of a proc with none (`proc/f() as /obj/item`, `as num`, `as text`)
//! where the strict census's fixed point (`typed_locations.rs`) shows every definition of the name, overrides included, returns only
//! values of one kind: every `return v` and `. = v` of each is proven to be that kind or null. The clause names the narrowest such kind
//! (the nearest common ancestor of the object types). It only writes a declaration the census then proves at every definition: the next
//! run trusts it (its `R` rows), so a call of the proc reads its kind and a typed local or field it is stored into is proven
//! (typed_fields.md section 7b: "fix a finding by typing the value's source").
//!
//! A proc is left alone when any definition is not walked (a built-in, a test file, a generated file: the generator writes its own),
//! when one returns an unknown value or more than one kind, or when every return is null.

use std::collections::BTreeMap;
use std::fmt::Write as _;
use std::path::Path;

use dreammaker::objtree::TypeRef;

use super::{type_path, Census, St};
use crate::sem::Sem;

/// One proposed return declaration.
pub struct ReturnClause {
    pub file: String,
    pub line: u32,
    pub owner: String,
    pub name: String,
    /// The text after the parameter list: `as /obj/item`, `as num`, `as text`, `as /list`.
    pub clause: String,
    pub definitions: usize,
}

/// The kind every value of `alts` is (null aside), as a return clause; None when they are unknown, mixed or only null.
fn clause_of(sem: &Sem, alts: &[St]) -> Option<String> {
    let mut objs: Vec<&str> = Vec::new();
    let (mut num, mut text, mut list, mut other) = (false, false, false, false);
    for s in alts {
        match s {
            St::Null => {}
            St::Num => num = true,
            St::Text => text = true,
            St::List(_) => list = true,
            St::Obj(t) | St::New(t) if t.starts_with("/list") => list = true,
            St::Obj(t) | St::New(t) => objs.push(t.as_str()),
            _ => other = true,
        }
    }
    let kinds = usize::from(num) + usize::from(text) + usize::from(list) + usize::from(!objs.is_empty());
    if other || kinds != 1 {
        return None;
    }
    if num {
        return Some("as num".into());
    }
    if text {
        return Some("as text".into());
    }
    if list {
        return Some("as /list".into());
    }
    // The nearest type every object type is (or derives from).
    let first = sem.ty(objs[0])?;
    let mut at: Option<TypeRef<'_>> = Some(first);
    while let Some(t) = at {
        if t.is_root() {
            return None;
        }
        if objs.iter().all(|o| sem.ty(o).is_some_and(|ot| ot.is_subtype_of(t.get()))) {
            return Some(format!("as {}", type_path(t)));
        }
        at = t.parent_type();
    }
    None
}

/// The return clauses the census proves, one per proc name and declaring type.
pub fn return_clauses(c: &Census<'_>) -> Vec<ReturnClause> {
    let sem = c.sem;
    let mut out = Vec::new();
    // Proc name -> the types that define it.
    let mut definers: std::collections::HashMap<&str, Vec<TypeRef<'_>>> = std::collections::HashMap::new();
    for t in std::iter::once(sem.objtree.root()).chain(sem.objtree.iter_types()) {
        for (pname, tp) in &t.get().procs {
            if !tp.value.is_empty() {
                definers.entry(pname.as_str()).or_default().push(t);
            }
        }
    }
    for t in std::iter::once(sem.objtree.root()).chain(sem.objtree.iter_types()) {
        for (pname, tp) in &t.get().procs {
            // The type that declares the name (`proc/f()`), with no return declared.
            let Some(decl) = tp.declaration.as_ref() else { continue };
            if decl.location.is_builtins() || super::return_st(&decl.return_type).is_some() || !matches!(decl.kind, dreammaker::ast::ProcDeclKind::Proc) {
                continue;
            }
            let Some(file) = sem.file_of(decl.location) else { continue };
            // Generated files (the build's, the Verdigris bindings) are written by their generators; tests are not walked.
            if file.contains("_generated/") || file.starts_with("code/tests/") || file.starts_with("code/__defines/verdigris/") {
                continue;
            }
            // Every definition of the name on the type and its subtypes (a global proc's are the root's own).
            let mut alts: Vec<St> = Vec::new();
            let mut defs = 0;
            let mut ok = true;
            let family: Vec<TypeRef<'_>> = if t.is_root() {
                vec![t]
            } else {
                definers.get(pname.as_str()).into_iter().flatten().copied().filter(|s| !s.is_root() && s.is_subtype_of(t.get())).collect()
            };
            'defs: for s in family {
                let Some(sp) = s.get().procs.get(pname) else { continue };
                for (i, v) in sp.value.iter().enumerate() {
                    let walked = c.proc_facts.get(&(type_path(s), pname.clone(), i)).and_then(|f| f.inferred.as_ref());
                    match walked {
                        Some(vs) if !v.location.is_builtins() => {
                            defs += 1;
                            for x in vs {
                                if !alts.contains(x) {
                                    alts.push(x.clone());
                                }
                            }
                        }
                        _ => {
                            ok = false;
                            break 'defs;
                        }
                    }
                }
            }
            if !ok || defs == 0 {
                continue;
            }
            let Some(clause) = clause_of(sem, &alts) else { continue };
            out.push(ReturnClause { file: file.to_string(), line: decl.location.line, owner: type_path(t), name: pname.clone(), clause, definitions: defs });
        }
    }
    out.sort_by(|a, b| (&a.file, a.line, &a.name).cmp(&(&b.file, b.line, &b.name)));
    // The root is reached once as itself and once among the types.
    out.dedup_by(|a, b| a.file == b.file && a.line == b.line && a.name == b.name);
    out
}

/// Writes ` as T` after the parameter list on the declaring line (before a trailing comment). False when the line is not a one-line
/// header of that proc (a header split over lines is left for a hand).
fn apply_one(text: &mut Vec<String>, r: &ReturnClause) -> bool {
    let Some(line) = text.get_mut(r.line as usize - 1) else { return false };
    let Some(open) = line.find(&format!("{}(", r.name)).map(|i| i + r.name.len()) else { return false };
    let mut depth = 0i32;
    let mut close = None;
    let mut quote = false;
    for (i, ch) in line[open..].char_indices() {
        match ch {
            '"' => quote = !quote,
            '(' if !quote => depth += 1,
            ')' if !quote => {
                depth -= 1;
                if depth == 0 {
                    close = Some(open + i);
                    break;
                }
            }
            _ => {}
        }
    }
    let Some(close) = close else { return false };
    let rest = line[close + 1..].trim_start();
    if !(rest.is_empty() || rest.starts_with("//")) {
        return false;
    }
    line.insert_str(close + 1, &format!(" {}", r.clause));
    true
}

pub fn run(sem: &Sem, root: &Path, args: &[String]) -> std::process::ExitCode {
    let with_tests = args.iter().any(|a| a == "--with-tests");
    let apply = args.iter().any(|a| a == "--apply");
    let (c, _, _, passes) = super::typed_locations::fixpoint(sem, with_tests);
    // `--objects`: only the clauses that name an object type (what a call's receiver needs), not `num`, `text` or `/list`.
    let objects = args.iter().any(|a| a == "--objects");
    let found: Vec<ReturnClause> = return_clauses(&c).into_iter().filter(|r| !objects || !matches!(r.clause.as_str(), "as num" | "as text" | "as /list")).collect();
    let mut report = String::new();
    let _ = writeln!(report, "annotate-returns: {} procs ({passes} strict passes)", found.len());
    let mut by_file: BTreeMap<&str, Vec<&ReturnClause>> = BTreeMap::new();
    for r in &found {
        let _ = writeln!(report, "{}:{}\t{}/proc/{}\t{}\t{} definitions", r.file, r.line, r.owner, r.name, r.clause, r.definitions);
        by_file.entry(r.file.as_str()).or_default().push(r);
    }
    print!("{report}");
    if apply {
        let mut written = 0;
        for (file, rs) in by_file {
            let path = root.join(file);
            let Ok(src) = std::fs::read_to_string(&path) else { continue };
            let crlf = src.contains("\r\n");
            let mut lines: Vec<String> = src.split('\n').map(|l| l.trim_end_matches('\r').to_string()).collect();
            let mut n = 0;
            for r in rs {
                if apply_one(&mut lines, r) {
                    n += 1;
                } else {
                    eprintln!("annotate-returns: left {}:{} ({}): not a one-line header", r.file, r.line, r.name);
                }
            }
            if n > 0 {
                let joined = lines.join(if crlf { "\r\n" } else { "\n" });
                if std::fs::write(&path, joined).is_ok() {
                    written += n;
                }
            }
        }
        eprintln!("annotate-returns: wrote {written} clauses");
    }
    std::process::ExitCode::SUCCESS
}

#[cfg(test)]
mod tests {
    use super::*;

    fn clause(name: &str, line: u32, text: &str) -> (Vec<String>, bool) {
        let r = ReturnClause { file: String::new(), line, owner: String::new(), name: name.into(), clause: "as /obj/item".into(), definitions: 1 };
        let mut lines = vec![text.to_string()];
        let ok = apply_one(&mut lines, &r);
        (lines, ok)
    }

    #[test]
    fn the_clause_goes_after_the_parameter_list() {
        assert_eq!(clause("f", 1, "/proc/f(a, b = list(1))"), (vec!["/proc/f(a, b = list(1)) as /obj/item".to_string()], true));
        assert_eq!(clause("f", 1, "/atom/proc/f() // what it gives"), (vec!["/atom/proc/f() as /obj/item // what it gives".to_string()], true));
        // A text with a paren in a default, then a body on the same line: not a plain header.
        assert_eq!(clause("f", 1, "/proc/f(a = \")\") return 1").1, false);
        assert_eq!(clause("f", 1, "MACRO_DEF(f)").1, false);
    }
}
