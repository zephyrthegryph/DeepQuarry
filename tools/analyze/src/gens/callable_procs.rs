//! `analyze gen callable_procs` -> `code/engine/_generated/callable_procs.dm`.
//!
//! The tables the guard of a call whose proc is named at run time reads (runtime/docs/typed_contracts.md section 9, change 6):
//! `call_named(D, name, ...)`, `call_named_list(D, name, list)` and the admin's `call_named_admin()` / `call_global_admin()`
//! (`code/engine/kernel/named_calls.dm`) refuse a name the code never takes as a value, a path the code never writes as a value, and an
//! argument that does not fit the parameter it lands in.
//!
//! - `callable_procs()`: for each name the code takes as a value (`dm::value_procs::callable_names`), the types that define a proc of that
//!   name with their parameters' declared types, `list(/T, list(/P1 or null, ...), ...)`, the most derived first, so the first type the
//!   receiver is an instance of is the definition the call runs. A definition whose checks equal its nearest defining ancestor's is that
//!   ancestor's row.
//! - `callable_paths()`: each proc or verb path the code writes as a value (a `typesof(/T/proc)` branch is every proc of the branch), with
//!   the parameters' declared types of the definition it names.
//!
//! A parameter whose declared type is not an object or list type DM can test (`gens::var_setters::checkable`) is null: not checked. What
//! only test-only files name, or what names a test-only type, is emitted inside the test guard.
//!
//! The strings `callable_procs()` spells are exactly the callable names and the proc constants `callable_paths()` spells exactly the
//! callable paths: `runtime/crates/type-infer` (`guard.rs`) reads both tables from their code.

use std::collections::BTreeMap;

use crate::sem::gen::{GenCx, GenOut, Generator};

struct CallableProcs;

type Sig = Vec<Option<String>>;

impl Generator for CallableProcs {
    fn name(&self) -> &'static str {
        "callable_procs"
    }

    fn stage(&self) -> u8 {
        1
    }

    fn output(&self) -> &'static str {
        "callable_procs.dm"
    }

    fn generate(&self, cx: &GenCx, out: &mut GenOut) {
        let Some(sem) = cx.sem() else {
            out.diag("code/engine/_generated/callable_procs.dm", 0, "the semantic model is unavailable: no callable table generated");
            return;
        };
        let (names, paths) = crate::dm::value_procs::callable_names(&sem);
        let test_types = crate::sem::gen::test_only_types(cx.tree);
        // A type defined only in test-only files, or below one.
        let test_type = |path: &str| test_types.iter().any(|t| path == t || (path.starts_with(t.as_str()) && path.as_bytes().get(t.len()) == Some(&b'/')));
        // The same for the benchmark scenarios' types, which only a benchmark build compiles.
        let bench_types = crate::sem::gen::bench_only_types(cx.tree);
        let bench_type = |path: &str| bench_types.iter().any(|t| path == t || (path.starts_with(t.as_str()) && path.as_bytes().get(t.len()) == Some(&b'/')));
        let sig_of = |v: &dreammaker::objtree::ProcValue| -> Sig {
            v.parameters
                .iter()
                .map(|p| {
                    let declared = if p.var_type.type_path.is_empty() { String::new() } else { format!("/{}", p.var_type.type_path.join("/")) };
                    (!declared.is_empty() && crate::gens::var_setters::checkable(&sem, &declared)).then_some(declared)
                })
                .collect()
        };
        let in_test_file = |v: &dreammaker::objtree::ProcValue| sem.file_of(v.location).is_some_and(crate::sem::gen::test_only);
        let in_bench_file = |v: &dreammaker::objtree::ProcValue| sem.file_of(v.location).is_some_and(crate::sem::gen::bench_only);
        // Which build a row belongs in: production, the test build (`TEST_GUARD`), or the benchmark build (`BENCH_GUARD`, which has the test
        // defines too).
        let class_of = |prod: bool, owner: &str, v: &dreammaker::objtree::ProcValue, sig: &Sig| -> u8 {
            if bench_type(owner) || in_bench_file(v) || sig.iter().flatten().any(|c| bench_type(c)) {
                BENCH
            } else if !prod || test_type(owner) || in_test_file(v) || sig.iter().flatten().any(|c| test_type(c)) {
                TEST
            } else {
                PROD
            }
        };
        let fmt_sig = |sig: &Sig| sig.iter().map(|c| c.clone().unwrap_or_else(|| "null".into())).collect::<Vec<_>>().join(", ");

        // name -> type -> (its definition's checks, the build the row belongs in).
        let mut defs: BTreeMap<String, BTreeMap<String, (Sig, u8)>> = BTreeMap::new();
        for t in sem.objtree.iter_types() {
            let path = t.get().path.clone();
            if path.is_empty() {
                continue; // a global proc is called by path (`callable_paths()`), never on a receiver by name
            }
            for (name, tp) in t.get().procs.iter() {
                let Some(&prod) = names.get(name.as_str()) else { continue };
                let Some(v) = tp.value.last() else { continue };
                if v.location.is_builtins() {
                    continue;
                }
                let sig = sig_of(v);
                let class = class_of(prod, &path, v, &sig);
                defs.entry(name.to_string()).or_default().insert(path.clone(), (sig, class));
            }
        }
        out.doc("The procs a call named at run time may reach, by name: each defining type (most derived first) with its parameters' declared types (tools/analyze/src/gens/callable_procs.rs). Read only by the guard in code/engine/kernel/named_calls.dm.");
        out.line("/proc/callable_procs()");
        out.line("	RETURN_TYPE(/alist)");
        out.line("	var/static/alist/table");
        out.line("	if(table)");
        out.line("		return table");
        out.line("	table = alist()");
        let mut test_lines: Vec<String> = Vec::new();
        let mut bench_lines: Vec<String> = Vec::new();
        for (name, by_type) in &defs {
            // A definition whose checks equal its nearest defining ancestor's is covered by that ancestor's row.
            let mut rows: Vec<(&String, &Sig, u8)> = Vec::new();
            for (ty, (sig, class)) in by_type {
                let mut up = sem.parent_of(ty);
                let mut same = false;
                while let Some(u) = up {
                    if let Some((s, _)) = by_type.get(&u) {
                        same = s == sig;
                        break;
                    }
                    up = sem.parent_of(&u).filter(|p| p != "/");
                }
                if !same {
                    rows.push((ty, sig, *class));
                }
            }
            rows.sort_by(|a, b| b.0.matches('/').count().cmp(&a.0.matches('/').count()).then(a.0.cmp(b.0)));
            let fmt = |rows: &[&(&String, &Sig, u8)]| rows.iter().map(|(ty, sig, _)| format!("{ty}, list({})", fmt_sig(sig))).collect::<Vec<_>>().join(", ");
            // The production build has the production rows, the test build those and the test rows, the benchmark build them all: each later
            // build's line replaces the earlier one.
            let upto = |c: u8| rows.iter().filter(|r| r.2 <= c).collect::<Vec<_>>();
            let (prod, test, all) = (upto(PROD), upto(TEST), upto(BENCH));
            if !prod.is_empty() {
                out.line(format!("	table[\"{name}\"] = list({})", fmt(&prod)));
            }
            if test.len() > prod.len() {
                test_lines.push(format!("	table[\"{name}\"] = list({})", fmt(&test)));
            }
            if all.len() > test.len() {
                bench_lines.push(format!("	table[\"{name}\"] = list({})", fmt(&all)));
            }
        }
        if !test_lines.is_empty() {
            out.line(crate::sem::gen::TEST_GUARD);
            for l in test_lines {
                out.line(l);
            }
            out.line("#endif");
        }
        if !bench_lines.is_empty() {
            out.line(crate::sem::gen::BENCH_GUARD);
            for l in bench_lines {
                out.line(l);
            }
            out.line("#endif");
        }
        out.line("	return table");
        out.blank();

        // A branch (`typesof(/T/proc)`, name "") is every proc of that kind defined on `T` or a subtype.
        let mut expanded: Vec<(String, String, String, bool)> = Vec::new();
        for ((owner, kind, name), &prod) in &paths {
            if !name.is_empty() {
                expanded.push((owner.clone(), kind.clone(), name.clone(), prod));
                continue;
            }
            for t in sem.objtree.iter_types() {
                let tp = t.get().path.clone();
                if tp.is_empty() || !(tp == *owner || sem.is_subtype(&tp, owner)) {
                    continue;
                }
                for (pname, proc_) in t.get().procs.iter() {
                    // Only a proc declared on the type itself: `/T/proc/x` of an override of an ancestor's proc is no path.
                    let Some(d) = proc_.declaration.as_ref() else { continue };
                    let verb = matches!(d.kind, dreammaker::ast::ProcDeclKind::Verb);
                    if proc_.value.iter().any(|v| !v.location.is_builtins()) && (kind == "verb") == verb {
                        expanded.push((tp.clone(), kind.clone(), pname.to_string(), prod));
                    }
                }
            }
        }
        // path -> (checks, the build the row belongs in).
        let mut by_path: BTreeMap<String, (Sig, u8)> = BTreeMap::new();
        for (owner, kind, name, prod) in &expanded {
            // The definition the path names: the owner's own, or its nearest ancestor's (a global proc is the root's, never inherited).
            let mut at = Some(owner.clone());
            while let Some(ty) = at {
                let found = sem.ty(&ty).and_then(|t| t.get().procs.get(name.as_str()).and_then(|tp| tp.value.last().cloned()));
                if let Some(v) = found {
                    if !v.location.is_builtins() {
                        let sig = sig_of(&v);
                        let class = class_of(*prod, owner, &v, &sig);
                        let key = if owner == "/" { format!("/{kind}/{name}") } else { format!("{owner}/{kind}/{name}") };
                        let e = by_path.entry(key).or_insert((sig, class));
                        e.1 = e.1.min(class);
                    }
                    break;
                }
                at = if ty == "/" { None } else { sem.parent_of(&ty).filter(|p| !p.is_empty() && p != "/") };
            }
        }
        out.doc("The proc and verb paths the code writes as values, with their parameters' declared types (tools/analyze/src/gens/callable_procs.rs). Read only by the guard in code/engine/kernel/named_calls.dm.");
        out.line("/proc/callable_paths()");
        out.line("	RETURN_TYPE(/alist)");
        out.line("	var/static/alist/table");
        out.line("	if(table)");
        out.line("		return table");
        out.line("	table = alist()");
        let mut test_paths = Vec::new();
        let mut bench_paths = Vec::new();
        for (key, (sig, class)) in &by_path {
            let line = format!("	table[{key}] = list({})", fmt_sig(sig));
            match *class {
                PROD => out.line(line),
                TEST => test_paths.push(line),
                _ => bench_paths.push(line),
            }
        }
        if !test_paths.is_empty() {
            out.line(crate::sem::gen::TEST_GUARD);
            for l in test_paths {
                out.line(l);
            }
            out.line("#endif");
        }
        if !bench_paths.is_empty() {
            out.line(crate::sem::gen::BENCH_GUARD);
            for l in bench_paths {
                out.line(l);
            }
            out.line("#endif");
        }
        out.line("	return table");
        out.blank();
    }
}

/// The builds a row belongs in, each including the ones before it.
const PROD: u8 = 0;
const TEST: u8 = 1;
const BENCH: u8 = 2;

pub fn register(reg: &mut Vec<Box<dyn Generator>>) {
    reg.push(Box::new(CallableProcs));
}
