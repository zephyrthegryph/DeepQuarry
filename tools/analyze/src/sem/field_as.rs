//! `analyze sem annotate-as [--apply] [--residue FILE]`: stage 2 of doc/rewrite/proposals/typed_fields.md. Every untyped field whose
//! initializer fixes a number or a text gets the DM `as` clause on its declaring line (`var/power = 5 as num`, `var/label = "" as text`;
//! `as num|null` / `as text|null` when some store writes null). Without `--apply` it prints what it would do; a line it cannot edit in
//! one step (a continued line, a macro, a grouped declaration) is residue, listed with its reason and left alone.

use std::collections::BTreeMap;
use std::fmt::Write as _;
use std::path::Path;
use std::process::ExitCode;

use super::Sem;

/// The byte offset where a declaration line's code ends: before a `//` comment outside a string, trailing space trimmed.
fn code_end(line: &str) -> usize {
    let b = line.as_bytes();
    let mut i = 0;
    let mut quote: Option<u8> = None;
    let mut embed = 0usize;
    while i < b.len() {
        let c = b[i];
        match quote {
            Some(q) if embed == 0 => {
                if c == b'\\' {
                    i += 2;
                    continue;
                }
                if c == q {
                    quote = None;
                } else if c == b'[' && q == b'"' {
                    embed = 1;
                }
            }
            Some(_) => {
                if c == b'[' {
                    embed += 1;
                } else if c == b']' {
                    embed -= 1;
                }
            }
            None => {
                if c == b'"' || c == b'\'' {
                    quote = Some(c);
                } else if c == b'/' && b.get(i + 1) == Some(&b'/') {
                    return line[..i].trim_end().len();
                } else if c == b'/' && b.get(i + 1) == Some(&b'*') {
                    return line[..i].trim_end().len();
                }
            }
        }
        i += 1;
    }
    line.trim_end().len()
}

/// Why a declaring line cannot take the clause by a one-line edit (residue, left for a hand edit), or None when it can.
fn as_residue(line: &str, name: &str) -> Option<&'static str> {
    let code = &line[..code_end(line)];
    if code.ends_with('\\') {
        return Some("continued line");
    }
    if code.contains(" as ") || code.contains("\tas ") {
        return Some("already has an as clause");
    }
    let t = code.trim_start();
    let decl = t.split('=').next().unwrap_or("").trim_end();
    let last = decl.rsplit('/').next().unwrap_or("").trim();
    if last != name {
        return Some("the line does not declare the field (a macro or a grouped declaration)");
    }
    if t.matches("var/").count() > 1 || code.contains(';') {
        return Some("more than one declaration on the line");
    }
    let (mut depth, mut quote) = (0i32, false);
    for c in code.chars() {
        match c {
            '"' => quote = !quote,
            '(' | '[' if !quote => depth += 1,
            ')' | ']' if !quote => depth -= 1,
            _ => {}
        }
    }
    if depth != 0 {
        return Some("the initializer spans lines");
    }
    if !code.contains('=') {
        return Some("no initializer on the line");
    }
    None
}


pub fn run(sem: &Sem, root: &Path, args: &[String]) -> ExitCode {
    let apply = args.iter().any(|a| a == "--apply");
    let residue_out = args.iter().position(|a| a == "--residue").and_then(|i| args.get(i + 1)).cloned();
    let mut by_file: BTreeMap<String, Vec<super::field_census::AsCandidate>> = BTreeMap::new();
    for c in super::field_census::as_candidates(sem) {
        by_file.entry(c.file.clone()).or_default().push(c);
    }
    let (mut edited, mut files) = (0usize, 0usize);
    let mut clauses: BTreeMap<&'static str, usize> = BTreeMap::new();
    let mut residue: BTreeMap<&'static str, usize> = BTreeMap::new();
    let mut residue_rows = String::from("file\tline\tfield\treason\n");
    for (rel, cands) in &by_file {
        let path = root.join(rel);
        let Ok(text) = std::fs::read_to_string(&path) else {
            *residue.entry("file not readable").or_default() += cands.len();
            continue;
        };
        let mut lines: Vec<String> = text.split('\n').map(str::to_string).collect();
        let mut changed = false;
        for c in cands {
            let idx = c.line as usize - 1;
            let Some(raw) = lines.get(idx) else {
                *residue.entry("line out of range").or_default() += 1;
                continue;
            };
            let (body, cr) = match raw.strip_suffix('\r') {
                Some(b) => (b.to_string(), "\r"),
                None => (raw.clone(), ""),
            };
            let why = if c.call_init { Some("the initializer is a proc call (DreamMaker reads `f() as text` as a return type on the call)") } else { as_residue(&body, &c.name) };
            if let Some(why) = why {
                *residue.entry(why).or_default() += 1;
                let _ = writeln!(residue_rows, "{}\t{}\t{}.{}\t{}", rel, c.line, c.owner, c.name, why);
                continue;
            }
            let end = code_end(&body);
            let new = format!("{}{}{}{}", &body[..end], c.clause, &body[end..], cr);
            lines[idx] = new;
            changed = true;
            edited += 1;
            *clauses.entry(c.clause).or_default() += 1;
        }
        if changed {
            files += 1;
            if apply {
                if let Err(e) = std::fs::write(&path, lines.join("\n")) {
                    eprintln!("annotate-as: cannot write {rel}: {e}");
                    return ExitCode::from(2);
                }
            }
        }
    }
    println!("annotate-as: {} declarations in {} files{}", edited, files, if apply { " written" } else { " (dry run; --apply writes)" });
    for (k, n) in &clauses {
        println!("  {k}: {n}");
    }
    let total: usize = residue.values().sum();
    println!("residue (left for a hand edit): {total}");
    for (k, n) in &residue {
        println!("  {k}: {n}");
    }
    if let Some(p) = residue_out {
        if let Err(e) = std::fs::write(&p, residue_rows) {
            eprintln!("annotate-as: cannot write {p}: {e}");
            return ExitCode::from(2);
        }
    }
    ExitCode::SUCCESS
}
