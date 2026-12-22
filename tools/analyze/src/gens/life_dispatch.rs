//! `analyze gen life_dispatch` -> `code/engine/_generated/life_dispatch.dm`.
//!
//! The Life sequence runs a mob's steps through `/datum/sequence/life/run_step()` and `ask_step()`, overridden here with a
//! switch per step name: a typed call per step proc (one virtual call, about 1 us) instead of a call by name (a lookup in the
//! mob type's proc table, 15-20 us on a human). The cases are every proc a `seq_step()` in a mob's `life_steps()` names: its
//! handler, its `should_run =` and its `rewake =`, plus `seq_never()` when a step is `once = TRUE` (seq_step() gives a once step
//! that should_run). `seq_step()`'s slots take only `PROC_REF()` literals (the `proc_slots` lint), so this list is every name a
//! mob's Life table can hold: the switches have no default branch and nothing is called by name. A step proc is called on the
//! type that first declares it (`/proc/`), cast from the mob when that is below `/mob/living`.

use std::collections::{BTreeMap, BTreeSet};

use crate::sem::gen::{test_only, GenCx, GenOut, Generator, TEST_GUARD};

struct LifeDispatch;

/// One file's facts: the procs it declares (type, name), and each name a `seq_step()` literal gives that is a mob's step proc
/// (role: 's' a handler, 'a' a should_run or rewake, 'o' a once step, '!' an error; name; the type it is named on; line; error).
#[derive(Default, Clone, PartialEq, serde::Serialize, serde::Deserialize)]
struct Facts {
    defs: Vec<(String, String)>,
    steps: Vec<(char, String, String, u32, String)>,
}

/// The arguments of the call whose `(` is at `open` in `text`, split at top-level commas, and where the call ends.
fn call_args(text: &str, open: usize) -> Option<(Vec<String>, usize)> {
    let mut depth = 0i32;
    let mut cur = String::new();
    let mut out = Vec::new();
    let mut in_str = false;
    for (i, ch) in text[open..].char_indices() {
        if in_str {
            cur.push(ch);
            if ch == '"' {
                in_str = false;
            }
            continue;
        }
        match ch {
            '"' => {
                in_str = true;
                cur.push(ch);
            }
            '(' | '[' => {
                if depth > 0 {
                    cur.push(ch);
                }
                depth += 1;
            }
            ')' | ']' => {
                depth -= 1;
                if depth == 0 {
                    out.push(cur.trim().to_string());
                    return Some((out, open + i));
                }
                cur.push(ch);
            }
            ',' if depth == 1 => {
                out.push(cur.trim().to_string());
                cur.clear();
            }
            _ => cur.push(ch),
        }
    }
    None
}

/// The type a `TYPE_PROC_REF(T, x)` names (None for `PROC_REF(x)`) and the proc, of a proc-ref literal.
fn proc_ref(arg: &str) -> Option<(Option<String>, String)> {
    let arg = arg.trim();
    let (typed, inner) = if let Some(r) = arg.strip_prefix("TYPE_PROC_REF(") {
        (true, r.strip_suffix(')')?)
    } else {
        (false, arg.strip_prefix("PROC_REF(")?.strip_suffix(')')?)
    };
    let (ty, name) = if typed {
        let (t, n) = inner.split_once(',')?;
        (Some(t.trim().to_string()), n.trim())
    } else {
        (None, inner.trim())
    };
    (!name.is_empty() && name.chars().all(|c| c.is_ascii_alphanumeric() || c == '_')).then(|| (ty, name.to_string()))
}

/// Whether type path `t` is `of` or one of its ancestors (`/datum`, `/atom` and `/atom/movable` are every mob's).
fn is_ancestor(t: &str, of: &str) -> bool {
    t == of || of.starts_with(&format!("{}/", t)) || (of.starts_with("/mob") && matches!(t, "/datum" | "/atom" | "/atom/movable"))
}

/// The type a top-level proc definition line is on (`/mob/living/proc/x(` and `/mob/living/x(` give `/mob/living`, `/proc/x(` `/`).
fn def_type(line: &str) -> Option<String> {
    if !line.starts_with('/') || line.starts_with("//") {
        return None;
    }
    let end = line.find(|c: char| !(c.is_ascii_alphanumeric() || c == '_' || c == '/'))?;
    if !line[end..].starts_with('(') {
        return None;
    }
    let path = &line[..end];
    let path = path.rsplit_once('/').map(|(a, _)| a)?;
    let path = path.strip_suffix("/proc").or_else(|| path.strip_suffix("/verb")).unwrap_or(path);
    Some(if path.is_empty() { "/".to_string() } else { path.to_string() })
}

fn file_facts(text: &str) -> Facts {
    let def = crate::pat!(r"(?m)^(/[A-Za-z0-9_/]*?)/proc/(\w+)\(");
    let mut f = Facts::default();
    for c in def.captures_iter(text) {
        f.defs.push((c.s(1).to_string(), c.s(2).to_string()));
    }
    if !text.contains("seq_step(") {
        return f;
    }
    // Each proc body: the lines after a definition up to the next top-level line that is not a preprocessor line.
    let lines: Vec<&str> = text.lines().collect();
    let mut i = 0;
    while i < lines.len() {
        let Some(enclosing) = def_type(lines[i]) else {
            i += 1;
            continue;
        };
        let start = i + 1;
        let mut end = start;
        while end < lines.len() && (lines[end].is_empty() || lines[end].starts_with('\t') || lines[end].starts_with(' ') || lines[end].starts_with('#')) {
            end += 1;
        }
        i = end;
        let body: String = lines[start..end].iter().map(|l| l.split("//").next().unwrap_or("")).collect::<Vec<_>>().join("\n");
        if !body.contains("seq_step(") {
            continue;
        }
        let line_of = |at: usize| (start + 1 + body[..at].matches('\n').count()) as u32;
        let mut from = 0;
        while let Some(k) = body[from..].find("seq_step(") {
            let at = from + k;
            from = at + 9;
            if at > 0 && (body.as_bytes()[at - 1].is_ascii_alphanumeric() || body.as_bytes()[at - 1] == b'_') {
                continue;
            }
            let line = line_of(at);
            let Some((args, close)) = call_args(&body, at + 8) else {
                f.steps.push(('!', String::new(), String::new(), line, "a seq_step( call with no closing )".into()));
                break;
            };
            from = close;
            // A name is a mob's step proc when the literal names a /mob type, or is a PROC_REF() in a /mob proc's body.
            let mut push = |f: &mut Facts, role: char, what: &str, value: &str| match proc_ref(value) {
                Some((ty, name)) => {
                    let on = ty.unwrap_or_else(|| enclosing.clone());
                    if on.starts_with("/mob") {
                        f.steps.push((role, name, on, line, String::new()));
                    }
                }
                None => f.steps.push(('!', String::new(), String::new(), line, format!("seq_step()'s {} is `{}`, not a proc-ref literal", what, value))),
            };
            push(&mut f, 's', "handler", args.first().map(String::as_str).unwrap_or(""));
            let mut once = false;
            for a in &args[1..] {
                let Some((key, value)) = a.split_once('=') else { continue };
                let (key, value) = (key.trim(), value.trim());
                match key {
                    "should_run" | "rewake" if value != "null" => push(&mut f, 'a', key, value),
                    "once" if value != "FALSE" && value != "0" => once = true,
                    _ => {}
                }
            }
            if once && (enclosing.starts_with("/mob") || args.first().and_then(|a| proc_ref(a)).and_then(|(t, _)| t).is_some_and(|t| t.starts_with("/mob"))) {
                f.steps.push(('o', String::new(), String::new(), line, String::new()));
            }
        }
    }
    f
}

impl Generator for LifeDispatch {
    fn name(&self) -> &'static str {
        "life_dispatch"
    }

    fn output(&self) -> &'static str {
        "life_dispatch.dm"
    }

    fn generate(&self, cx: &GenCx, out: &mut GenOut) {
        let files: Vec<_> = cx.tree.select(&crate::tree::CODE_DM).into_iter().filter(|f| !f.rel.starts_with("code/engine/_generated/")).collect();
        let facts: Vec<Facts> = crate::incr::facts("gen-life-dispatch", &files, |f| file_facts(f.text()));
        // name -> the types that declare it (/proc/).
        let mut defs: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();
        // name -> (only test-only files name it, the mob types it is named on, where first)
        let mut names: [BTreeMap<String, (bool, BTreeSet<String>, (String, u32))>; 2] = [BTreeMap::new(), BTreeMap::new()];
        let mut once = false;
        for (file, fx) in files.iter().zip(&facts) {
            let t = test_only(&file.rel);
            for (ty, name) in &fx.defs {
                defs.entry(name.clone()).or_default().insert(ty.clone());
            }
            for (role, name, on, line, err) in &fx.steps {
                match role {
                    '!' => out.diag(&file.rel, *line, err.clone()),
                    'o' => once = true,
                    's' | 'a' => {
                        let e = names[(*role == 'a') as usize].entry(name.clone()).or_insert((t, BTreeSet::new(), (file.rel.clone(), *line)));
                        e.0 = e.0 && t;
                        e.1.insert(on.clone());
                    }
                    _ => {}
                }
            }
        }
        if once {
            names[1].entry("seq_never".to_string()).or_insert((false, BTreeSet::from(["/mob/living".to_string()]), (String::new(), 0)));
        }
        // The type a step proc is called on: for each mob type it is named on, the shallowest type above it that declares it.
        let owner = |name: &str, on: &BTreeSet<String>| -> Result<String, String> {
            if name == "seq_never" {
                return Ok("/datum".to_string());
            }
            let mut owners: BTreeSet<String> = BTreeSet::new();
            for ty in on {
                let found = defs.get(name).and_then(|d| d.iter().filter(|t| is_ancestor(t, ty)).min_by_key(|t| (t.matches('/').count(), (*t).clone())).cloned());
                match found {
                    Some(t) => {
                        owners.insert(t);
                    }
                    None => return Err(format!("Life step proc `{}` (named on {}) has no proc/{}() definition on that type or above it", name, ty, name)),
                }
            }
            match owners.len() {
                1 => Ok(owners.into_iter().next().unwrap_or_default()),
                _ => Err(format!("Life step proc `{}` is declared separately on {}: one switch case cannot call both", name, owners.into_iter().collect::<Vec<_>>().join(", "))),
            }
        };
        out.doc("The Life sequence's typed step dispatch (tools/analyze/src/gens/life_dispatch.rs): every step proc a mob's Life table can name.");
        out.line("/datum/sequence/life/run_step(mob/living/L, name as text, datum/seq_frame/life/F)");
        out.line("\treturn L.life_step(name, F)");
        out.blank();
        out.line("/datum/sequence/life/ask_step(mob/living/L, name as text)");
        out.line("\treturn L.life_step_ask(name)");
        out.blank();
        let heads = [
            ("Runs Life step `name` with frame `F`.", "/mob/living/proc/life_step(name as text, datum/seq_frame/life/F)", "F"),
            ("Asks Life step proc `name` (a should_run or a rewake).", "/mob/living/proc/life_step_ask(name as text)", ""),
        ];
        for (which, (title, signature, call_args)) in heads.iter().enumerate() {
            out.doc(*title);
            out.line(*signature);
            out.line("\tswitch(name)");
            for guarded in [false, true] {
                let rows: Vec<_> = names[which].iter().filter(|(_, (t, _, _))| *t == guarded).collect();
                if rows.is_empty() {
                    continue;
                }
                if guarded {
                    out.line(TEST_GUARD);
                }
                for (name, (_, on, (rel, line))) in rows {
                    match owner(name, on) {
                        Err(e) => out.diag(rel, *line, e),
                        Ok(t) => {
                            out.line(format!("\t\tif(\"{}\")", name));
                            if is_ancestor(&t, "/mob/living") {
                                out.line(format!("\t\t\treturn {}({})", name, call_args));
                            } else {
                                out.line(format!("\t\t\tvar{}/M = src", t));
                                out.line(format!("\t\t\treturn M.{}({})", name, call_args));
                            }
                        }
                    }
                }
                if guarded {
                    out.line("#endif");
                }
            }
            out.blank();
        }
    }
}

pub fn register(reg: &mut Vec<Box<dyn Generator>>) {
    reg.push(Box::new(LifeDispatch));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_every_literal_of_a_mob_table() {
        let text = "/mob/living/carbon/human/proc/life_breathing(F)\n\treturn\n\n/mob/living/carbon/human/life_steps()\n\t. = ..()\n\t. += seq_step(PROC_REF(life_breathing), after = list(A, \"b\"), \n\t\tshould_run = PROC_REF(life_breathing_due), rewake = PROC_REF(life_breathing_rewake)) // seq_step(PROC_REF(no))\n\t. += seq_step(PROC_REF(life_afk), once = TRUE, rewake = null)\n/datum/x/life_steps()\n\t. += seq_step(PROC_REF(not_a_mob_step))\n";
        let f = file_facts(text);
        assert_eq!(f.defs, vec![("/mob/living/carbon/human".to_string(), "life_breathing".to_string())]);
        let got: Vec<(char, &str, &str)> = f.steps.iter().map(|(r, n, on, _, _)| (*r, n.as_str(), on.as_str())).collect();
        let h = "/mob/living/carbon/human";
        assert_eq!(got, vec![('s', "life_breathing", h), ('a', "life_breathing_due", h), ('a', "life_breathing_rewake", h), ('s', "life_afk", h), ('o', "", "")]);
        assert!(is_ancestor("/mob/living", h) && is_ancestor("/datum", h) && !is_ancestor("/mob/living/silicon", h));
    }
}
