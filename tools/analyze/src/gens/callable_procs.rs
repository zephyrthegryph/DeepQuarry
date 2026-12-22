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
//! only test-only files name, or what names a test-only type, is emitted inside the test guard; a definition in a file only one map's own
//! `#include` reaches (`maps/southern_cross/structures/...`) inside that map's `USE_MAP_*` guard, its rows ahead of the game's. `world` is
//! no datum and a proc the host declares (`/mob/proc/Login`) has no path literal: neither has a row, so the guard refuses a call of them.
//!
//! The strings `callable_procs()` spells are exactly the callable names and the proc constants `callable_paths()` spells exactly the
//! callable paths: `runtime/crates/type-infer` (`guard.rs`) reads both tables from their code.

use std::collections::BTreeMap;

use crate::sem::gen::{GenCx, GenOut, Generator};

struct CallableProcs;

/// Only complete path segments can match. Probe the ancestors rather than scanning
/// every test type for every owner and parameter in the callable table.
fn at_or_below(types: &std::collections::BTreeSet<String>, path: &str) -> bool {
    types.contains(path) || path.match_indices('/').any(|(i, _)| types.contains(&path[..i]))
}

#[test]
fn classified_path_matches_complete_segments() {
    let types = std::collections::BTreeSet::from(["/datum/test".to_string()]);
    assert!(at_or_below(&types, "/datum/test"));
    assert!(at_or_below(&types, "/datum/test/child/deep"));
    assert!(!at_or_below(&types, "/datum/testing"));
    assert!(!at_or_below(&types, "/datum"));
}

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
        let test_type = |path: &str| at_or_below(&test_types, path);
        // The same for the benchmark scenarios' types, which only a benchmark build compiles.
        let bench_types = crate::sem::gen::bench_only_types(cx.tree);
        let bench_type = |path: &str| at_or_below(&bench_types, path);
        let sig_of = |v: &dreammaker::objtree::ProcValue| -> Sig {
            v.parameters
                .iter()
                .map(|p| guard_check(&sem, p))
                .collect()
        };
        // Which builds compile a definition: every build (code/, or a maps/ or interface/ file fluffstation.dme itself includes: `Some(None)`),
        // only a build of one map (a file only that map's own `#include` reaches, maps/southern_cross/structures/...: `Some(Some(define))`,
        // the map's `USE_MAP_*` define), or none the generator knows (`None`, left out). A row naming a map's type outside its guard would
        // not compile in the unit-test build, which loads another map.
        let included = crate::sem::decls::dme_include_order(&cx.tree.root);
        let map_defines = map_defines(&cx.tree.root);
        let build_of = |v: &dreammaker::objtree::ProcValue| -> Option<Option<String>> {
            let f = sem.file_of(v.location)?;
            if f.starts_with("code/") || included.contains_key(f) {
                return Some(None);
            }
            map_defines.iter().find(|(dir, _)| f.starts_with(dir.as_str())).map(|(_, d)| Some(d.clone()))
        };
        // map define -> name -> its rows there, and map define -> its path lines.
        let mut map_rows: BTreeMap<String, BTreeMap<String, Vec<(String, Sig)>>> = BTreeMap::new();
        let mut map_paths: BTreeMap<String, Vec<String>> = BTreeMap::new();
        // A definition in a test-only file, or in the test branch of a conditional in a production file (a `#if defined(UNIT_TESTS) ||
        // defined(SPACEMAN_DMM)` global's initializer): a production compile has no such proc.
        let guarded: std::cell::RefCell<BTreeMap<String, Vec<bool>>> = Default::default();
        let in_test_file = |v: &dreammaker::objtree::ProcValue| {
            sem.file_of(v.location).is_some_and(|f| {
                crate::sem::gen::test_only(f)
                    || guarded
                        .borrow_mut()
                        .entry(f.to_string())
                        .or_insert_with(|| cx.tree.get(f).map(|sf| crate::sem::gen::test_guarded_lines(sf.text())).unwrap_or_default())
                        .get((v.location.line as usize).wrapping_sub(1))
                        .copied()
                        .unwrap_or(false)
            })
        };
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
            if path == "/world" {
                continue; // `world` is no datum: a DM type path literal cannot name its type, and the guard refuses a call on it
            }
            for (name, tp) in t.get().procs.iter() {
                let Some(&prod) = names.get(name.as_str()) else { continue };
                let Some(v) = tp.value.last() else { continue };
                if v.location.is_builtins() {
                    continue;
                }
                match build_of(v) {
                    Some(None) => {}
                    Some(Some(define)) => {
                        map_rows.entry(define).or_default().entry(name.to_string()).or_default().push((path.clone(), sig_of(v)));
                        continue;
                    }
                    None => continue,
                }
                let sig = sig_of(v);
                let class = class_of(prod, &path, v, &sig);
                defs.entry(name.to_string()).or_default().insert(path.clone(), (sig, class));
            }
        }
        let mut prod_lines: Vec<String> = Vec::new();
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
                prod_lines.push(format!("	table[\"{name}\"] = list({})", fmt(&prod)));
            }
            if test.len() > prod.len() {
                test_lines.push(format!("	table[\"{name}\"] = list({})", fmt(&test)));
            }
            if all.len() > test.len() {
                bench_lines.push(format!("	table[\"{name}\"] = list({})", fmt(&all)));
            }
        }
        let mut sections: Vec<(Option<String>, Vec<String>)> = vec![(None, prod_lines), (Some(crate::sem::gen::TEST_GUARD.to_string()), test_lines), (Some(crate::sem::gen::BENCH_GUARD.to_string()), bench_lines)];
        // A map's own types are subtypes of the game's, so their rows go first (most derived first), ahead of whatever the build above set.
        for (define, by_name) in &mut map_rows {
            let mut lines = Vec::new();
            for (name, rows) in by_name.iter_mut() {
                rows.sort_by(|a, b| b.0.matches('/').count().cmp(&a.0.matches('/').count()).then(a.0.cmp(&b.0)));
                let r = rows.iter().map(|(ty, sig)| format!("{ty}, list({})", fmt_sig(sig))).collect::<Vec<_>>().join(", ");
                lines.push(format!("	table[\"{name}\"] = list({r}) + table[\"{name}\"]"));
            }
            sections.push((Some(format!("#if defined({define})")), lines));
        }
        emit_table(out, "callable_procs", "The procs a call named at run time may reach, by name: each defining type (most derived first) with its parameters' declared types (tools/analyze/src/gens/callable_procs.rs). Read only by the guard in code/engine/kernel/named_calls.dm.", sections);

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
            // A proc the host declares (`/mob/proc/Login`, an override of it) has no path a DM literal can write: the engine enters it.
            if sem.ty(owner).and_then(|t| t.get_proc_declaration(name.as_str())).is_some_and(|d| d.location.is_builtins()) {
                continue;
            }
            let mut at = Some(owner.clone());
            while let Some(ty) = at {
                let found = sem.ty(&ty).and_then(|t| t.get().procs.get(name.as_str()).and_then(|tp| tp.value.last()));
                if let Some(v) = found {
                    let build = build_of(v);
                    if let (false, Some(Some(define))) = (v.location.is_builtins(), &build) {
                        let key = if owner == "/" { format!("/{kind}/{name}") } else { format!("{owner}/{kind}/{name}") };
                        map_paths.entry(define.clone()).or_default().push(format!("	table[{key}] = list({})", fmt_sig(&sig_of(v))));
                    } else if !v.location.is_builtins() && build.is_some() {
                        let sig = sig_of(v);
                        let class = class_of(*prod, owner, v, &sig);
                        let key = if owner == "/" { format!("/{kind}/{name}") } else { format!("{owner}/{kind}/{name}") };
                        let e = by_path.entry(key).or_insert((sig, class));
                        e.1 = e.1.min(class);
                    }
                    break;
                }
                at = if ty == "/" { None } else { sem.parent_of(&ty).filter(|p| !p.is_empty() && p != "/") };
            }
        }
        let mut prod_paths = Vec::new();
        let mut test_paths = Vec::new();
        let mut bench_paths = Vec::new();
        for (key, (sig, class)) in &by_path {
            let line = format!("	table[{key}] = list({})", fmt_sig(sig));
            match *class {
                PROD => prod_paths.push(line),
                TEST => test_paths.push(line),
                _ => bench_paths.push(line),
            }
        }
        let mut sections: Vec<(Option<String>, Vec<String>)> = vec![(None, prod_paths), (Some(crate::sem::gen::TEST_GUARD.to_string()), test_paths), (Some(crate::sem::gen::BENCH_GUARD.to_string()), bench_paths)];
        for (define, lines) in &mut map_paths {
            lines.sort();
            lines.dedup();
            sections.push((Some(format!("#if defined({define})")), std::mem::take(lines)));
        }
        emit_table(out, "callable_paths", "The proc and verb paths the code writes as values, with their parameters' declared types (tools/analyze/src/gens/callable_procs.rs). Read only by the guard in code/engine/kernel/named_calls.dm.", sections);

        // The global initializers, called directly in the order `typesof(/datum/controller/global_vars/proc)` lists them (the order they are
        // declared in, which the model's proc table keeps): `GLOBAL_INIT_STEP(X)` (code/defines/host/__globals.dm) times one and warns when it
        // sleeps. A static call per global, no proc named at run time.
        let mut steps: Vec<(Option<String>, String)> = Vec::new();
        if let Some(t) = sem.ty("/datum/controller/global_vars") {
            for (pname, tp) in t.get().procs.iter() {
                let Some(var) = pname.as_str().strip_prefix("InitGlobal") else { continue };
                let Some(v) = tp.value.iter().find(|v| !v.location.is_builtins()) else { continue };
                let guard = match build_of(v) {
                    None => continue,
                    Some(Some(define)) => Some(format!("#if defined({define})")),
                    Some(None) => match class_of(true, "/datum/controller/global_vars", v, &Vec::new()) {
                        PROD => None,
                        TEST => Some(crate::sem::gen::TEST_GUARD.to_string()),
                        _ => Some(crate::sem::gen::BENCH_GUARD.to_string()),
                    },
                };
                steps.push((guard, var.to_string()));
            }
        }
        // In part procs of at most GLOBAL_STEPS steps: a compiled proc's tables count to 65 535.
        let chunks: Vec<&[(Option<String>, String)]> = steps.chunks(GLOBAL_STEPS).collect();
        out.doc("Runs every global's initializer, in declaration order (tools/analyze/src/gens/callable_procs.rs); /datum/controller/global_vars/Initialize() calls it.");
        out.line("/datum/controller/global_vars/proc/init_all_globals()");
        for i in 1..=chunks.len() {
            out.line(format!("	init_all_globals_part_{i}()"));
        }
        out.blank();
        for (i, chunk) in chunks.iter().enumerate() {
            out.line(format!("/datum/controller/global_vars/proc/init_all_globals_part_{}()", i + 1));
            // A trailing chunk can contain only conditional steps. Its timing
            // locals are needed exactly when at least one step is compiled.
            let conditional = chunk.iter().all(|(guard, _)| guard.is_some());
            if conditional {
                let guards: std::collections::BTreeSet<_> = chunk.iter()
                    .filter_map(|(guard, _)| guard.as_deref())
                    .map(|guard| guard.strip_prefix("#if ").expect("global initializer guard"))
                    .collect();
                out.line(format!("#if {}", guards.into_iter().collect::<Vec<_>>().join(" || ")));
            }
            out.line("	var/start_tick");
            out.line("#if defined(BENCHMARK) || defined(SPACEMAN_DMM)");
            out.line("	var/started");
            out.line("	var/mb_before");
            out.line("#endif");
            if conditional {
                out.line("#endif");
            }
            let mut open: Option<String> = None;
            for (guard, var) in chunk.iter() {
                if *guard != open {
                    if open.is_some() {
                        out.line("#endif");
                    }
                    if let Some(g) = guard {
                        out.line(g.clone());
                    }
                    open = guard.clone();
                }
                out.line(format!("	GLOBAL_INIT_STEP({var})"));
            }
            if open.is_some() {
                out.line("#endif");
            }
            out.blank();
        }

        // The plan dispatchers (`plan_dispatchers`): runtime/crates/type-infer (`guard.rs`) reads this list and bounds their calls by name
        // by the callable names; a slot dispatcher's call is modelled at each call site, where the slot holds a `PROC_REF()` literal.
        // A test-only home's dispatchers exist only in a test compile: their rows go under the test guard.
        let (planned, slot_sites) = plan_dispatchers(&|home: &str| if crate::sem::gen::test_only(home) { None } else { cx.tree.get(home).map(|f| f.text().to_string()) });
        let (test_planned, test_slot_sites) = plan_dispatchers(&|home: &str| if crate::sem::gen::test_only(home) { cx.tree.get(home).map(|f| f.text().to_string()) } else { None });
        let slot_rows = |sites: &[SlotDispatcher]| sites.iter().map(|(p, i, r, a, l)| format!("{p}, \"{i}:{r}:{}\"", match (l, a) { (Some(n), _) => format!("@{n}"), (None, None) => "*".to_string(), (None, Some(v)) => v.iter().map(|x| x.to_string()).collect::<Vec<_>>().join(",") })).collect::<Vec<_>>().join(", ");
        out.doc("The procs that call by a name read from a proc-ref slot (PLANNED_CALL(); tools/analyze/src/gens/callable_procs.rs). Read only by runtime/crates/type-infer.");
        out.line("/proc/planned_dispatchers()");
        out.line(format!("	. = list({})", planned.join(", ")));
        if !test_planned.is_empty() {
            out.line("#if defined(UNIT_TESTS) || defined(SPACEMAN_DMM)");
            out.line(format!("	. += list({})", test_planned.join(", ")));
            out.line("#endif");
        }
        out.blank();
        out.doc("The slot dispatchers, each with `<its proc-ref slot's position>:<its receiver's position, 0 for the calling proc's src>:<the positions of the arguments it passes, * for all after the slot, @n for arglist() of its list parameter n>` (tools/analyze/src/gens/callable_procs.rs): their call is modelled at each call site. Read only by runtime/crates/type-infer.");
        out.line("/proc/slot_dispatchers()");
        out.line(format!("	. = list({})", slot_rows(&slot_sites)));
        if !test_slot_sites.is_empty() {
            out.line("#if defined(UNIT_TESTS) || defined(SPACEMAN_DMM)");
            out.line(format!("	. += list({})", slot_rows(&test_slot_sites)));
            out.line("#endif");
        }
        out.blank();
    }
}

/// What the guard checks an argument for parameter `p` against: its declared type when DM can test it (`var_setters::checkable`), else
/// None (any value passes). The typed-locations sidecar trusts a guarded parameter only when this is Some (`ParamStatic`), so a kind the
/// guard learns to check is trusted with no second change.
pub(crate) fn guard_check(sem: &crate::sem::Sem, p: &dreammaker::ast::Parameter) -> Option<String> {
    let declared = if p.var_type.type_path.is_empty() { String::new() } else { format!("/{}", p.var_type.type_path.join("/")) };
    (!declared.is_empty() && crate::gens::var_setters::checkable(sem, &declared)).then_some(declared)
}

/// The plan dispatchers: each proc of a `PLANNED_HOMES` file whose `PLANNED_CALL()` calls by a name a plan row read from a proc-ref slot,
/// as its DM proc constant, and the slot dispatchers among them (a `PLANNED_CALL()` of the proc's own proc-ref slot) with that slot's
/// 1-based position, its receiver's position (0 for the calling proc's src) and the positions of the arguments it passes (None for
/// `arglist()` of everything after the slot). A proc that also calls with a raw `call()` is no dispatcher. `text_of` gives a home file's text.
/// A slot dispatcher: (proc, its slot's 1-based position, its receiver's position (0: the calling proc's src), the positions of the
/// arguments it passes (None: `arglist()`), the position of the list parameter it passes as `arglist(L)`).
pub(crate) type SlotDispatcher = (String, usize, usize, Option<Vec<usize>>, Option<usize>);

pub(crate) fn plan_dispatchers(text_of: &dyn Fn(&str) -> Option<String>) -> (Vec<String>, Vec<SlotDispatcher>) {
    let mut planned: Vec<String> = Vec::new();
    // A slot dispatcher: a planned dispatcher whose `PLANNED_CALL()` calls its own proc-ref slot (`safe_call()`), with that slot's
    // 1-based position. Its call is modelled at each call site, where the slot holds a `PROC_REF()` literal (the `proc_slots` lint).
    // (dispatcher, its slot's position, its receiver's position: 0 when the receiver is the calling proc's src, as safe_call()'s is)
    // and the arguments it passes: positions of its own parameters, or None for `arglist()` of everything after the slot or of one list
    // parameter (then its position: `with_actor(actor, target, proc_ref, list/call_args)` passes `arglist(call_args)`)
    let mut slot_sites: Vec<SlotDispatcher> = Vec::new();
    // A proc that also calls with a raw `call()` is no plan dispatcher: the analysis could not tell that call from its planned ones.
    let mut mixed: Vec<String> = Vec::new();
    for home in PLANNED_HOMES {
        let Some(text) = text_of(home) else { continue };
        let mut def: Option<String> = None;
        let mut params: Vec<String> = Vec::new();
        let mut slot: Option<String> = None;
        for line in text.lines() {
            if line.starts_with('/') {
                if let Some(i) = line.find('(') {
                    def = Some(proc_literal(&line[..i]));
                    params = top_level_params(&line[i + 1..]);
                    slot = None;
                }
            }
            let t = line.trim();
            if let Some(rest) = t.strip_prefix("PROC_SLOT(") {
                slot = Some(rest.trim_end_matches(')').trim().to_string());
            }
            if raw_call(t.split("//").next().unwrap_or("")) {
                if let Some(d) = &def {
                    mixed.push(d.clone());
                }
            }
            if (line.contains("PLANNED_CALL(") || line.contains("PLANNED_CALL_GLOBAL(")) && !t.starts_with("//") {
                if let Some(d) = &def {
                    if !planned.contains(d) {
                        planned.push(d.clone());
                    }
                    if let Some(s) = &slot {
                        let margs: Vec<&str> = line.split("PLANNED_CALL(").nth(1).and_then(|a| a.split(')').next()).map(|a| a.split(',').map(str::trim).collect()).unwrap_or_default();
                        let own = margs.iter().any(|x| x == s);
                        if own {
                            if let Some(i) = params.iter().position(|p| p == s) {
                                let recv = margs.first().and_then(|r| params.iter().position(|p| p == r)).map_or(0, |r| r + 1);
                                // The call's own arguments: `PLANNED_CALL(x, s)(a, b)`.
                                let passed = line.split("PLANNED_CALL(").nth(1).and_then(|a| a.split_once(")(")).map(|(_, rest)| rest.split(')').next().unwrap_or("").to_string()).unwrap_or_default();
                                let listed: Option<usize> = passed
                                    .trim()
                                    .strip_prefix("arglist(")
                                    .map(|x| x.trim())
                                    .and_then(|x| params.iter().position(|p| p == x))
                                    .map(|j| j + 1);
                                let pos: Option<Vec<usize>> = if passed.contains("arglist(") {
                                    None
                                } else {
                                    Some(passed.split(',').map(str::trim).filter(|x| !x.is_empty()).filter_map(|x| params.iter().position(|p| p == x).map(|j| j + 1)).collect())
                                };
                                match slot_sites.iter_mut().find(|(p, _, _, _, _)| p == d) {
                                    None => slot_sites.push((d.clone(), i + 1, recv, pos, listed)),
                                    Some(e) => match (&mut e.3, pos) {
                                        (Some(a), Some(b)) => {
                                            for x in b {
                                                if !a.contains(&x) {
                                                    a.push(x);
                                                }
                                            }
                                        }
                                        (a, _) => *a = None,
                                    },
                                }
                            }
                        }
                        // The global branch of a dispatcher whose slot may hold a global proc as well (`build_type_list()`: a type proc on
                        // D, or a global builder given D): its arguments join the row's, so a global literal at a site is called with what the
                        // branch passes. Only into a row its receiver branch (on an earlier line) made: a global-only call is no slot row.
                        let gargs = line.split("PLANNED_CALL_GLOBAL(").nth(1).and_then(|a| a.split_once(")(")).filter(|(g, _)| g.trim() == s.as_str());
                        if let Some((_, rest)) = gargs {
                            let passed = rest.split(')').next().unwrap_or("");
                            if let Some(e) = slot_sites.iter_mut().find(|(p, _, _, _, _)| p == d) {
                                match &mut e.3 {
                                    Some(a) if !passed.contains("arglist(") => {
                                        for x in passed.split(',').map(str::trim).filter(|x| !x.is_empty()).filter_map(|x| params.iter().position(|p| p == x).map(|j| j + 1)) {
                                            if !a.contains(&x) {
                                                a.push(x);
                                            }
                                        }
                                    }
                                    Some(_) if e.4.is_none() => e.3 = None,
                                    _ => {}
                                }
                            }
                        }
                    }
                }
            }
        }
    }
    planned.retain(|d| !mixed.contains(d));
    slot_sites.retain(|(d, _, _, _, _)| !mixed.contains(d));
    (planned, slot_sites)
}

/// Whether a code line calls with a raw `call(` (not `PLANNED_CALL(`, `call_named(`, ...).
fn raw_call(line: &str) -> bool {
    let b = line.as_bytes();
    line.match_indices("call(").any(|(i, _)| i == 0 || !(b[i - 1].is_ascii_alphanumeric() || b[i - 1] == b'_'))
}

/// The parameter names of a definition line after its `(`: `a, b = list(1, 2), list/c)` gives `a`, `b`, `c`.
fn top_level_params(rest: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut depth = 0i32;
    let mut cur = String::new();
    for ch in rest.chars() {
        match ch {
            '(' => depth += 1,
            ')' if depth == 0 => break,
            ')' => depth -= 1,
            ',' if depth == 0 => {
                out.push(std::mem::take(&mut cur));
                continue;
            }
            _ => {}
        }
        cur.push(ch);
    }
    out.push(cur);
    out.iter()
        .map(|p| p.split('=').next().unwrap_or("").split(" as ").next().unwrap_or("").trim().rsplit('/').next().unwrap_or("").trim().to_string())
        .filter(|p| !p.is_empty() && p != "...")
        .collect()
}

/// The file this generator writes.
pub const GENERATED_FILE: &str = "code/engine/_generated/callable_procs.dm";

/// The files whose procs may write `PLANNED_CALL()`: the plan dispatchers (the `open_call` lint's rule `planned`).
pub const PLANNED_HOMES: &[&str] = &["code/engine/lifeforms/setup.dm", "code/engine/lifeforms/per_type.dm", "code/world/systems/atoms_init.dm", "code/engine/kernel/safe.dm", "code/engine/change/derived.dm", "code/engine/lifeforms/adjacency.dm", "code/library/datum/callback.dm", "code/host/helpers/sorts/__main.dm", "code/host/helpers/priority_queue.dm", "code/content/maps/map_resolvers.dm", "code/content/loot/loot.dm", "code/engine/state/shared_cache.dm", "code/defines/procs/astar.dm", "code/library/helpers/graphs/astar.dm", "code/engine/actions/hooks.dm", "code/engine/lifeforms/input.dm", "code/content/prompts/sequence.dm", "code/library/capabilities/dispatch.dm", "code/engine/declare/type_lists.dm", "code/engine/kernel/jobs.dm", "code/engine/kernel/sequence.dm", "code/engine/kernel/sequence_state.dm", "code/engine/actions/reactions.dm", "code/engine/actions/work.dm", "code/tests/unit_tests/kernel_work.dm", "code/engine/time/after.dm", "code/engine/time/timers.dm", "code/domains/body/body_effects.dm", "code/engine/change/delivery.dm", "code/content/mob/living/bot/bot.dm", "code/content/mob/living/simple_mob/combat.dm", "code/content/mob/living/simple_mob/subtypes/animal/giant_spider/tunneler.dm", "code/content/gear/gear_tweaks.dm", "code/content/integrated_electronics/core/pins.dm", "code/library/mob/statuses.dm", "code/domains/body/organs/organ_external.dm", "code/content/mob/living/carbon/human/species/station/station_special_abilities/helpers.dm", "code/content/appearance/portrait_cache.dm", "code/content/client/client_session.dm", "code/content/machinery/telecomms/telecomunications.dm", "code/content/mob/living/carbon/human/human_modular_limbs.dm", "code/content/mob/say_old.dm", "code/library/helpers/files.dm", "code/content/alarm/alarm_handler.dm", "code/content/gamemodes/changeling/state/changeling.dm", "code/library/ui/tgui/tgui_window.dm", "code/content/movement/connect_range.dm", "code/engine/hooks/native_watch.dm", "code/engine/parts/dispatch.dm", "code/engine/actions/periodic_dispatch.dm", "code/content/machinery/computer/specops_shuttle.dm", "code/world/world.dm", "code/content/client/dx_exec.dm", "code/tests/unit_tests/unit_test.dm", "code/engine/change/state.dm", "code/world/kernel/work_item.dm"];

/// The DM constant of a proc defined by `def` (a definition line up to its `(`): `/T/x` is `/T/proc/x`.
fn proc_literal(def: &str) -> String {
    if def.contains("/proc/") || def.contains("/verb/") {
        return def.to_string();
    }
    match def.rsplit_once('/') {
        Some(("", name)) => format!("/proc/{name}"),
        Some((head, name)) => format!("{head}/proc/{name}"),
        None => def.to_string(),
    }
}

/// Global initializers per part proc of `init_all_globals()`.
const GLOBAL_STEPS: usize = 250;

/// The buckets a table is split into: a lookup builds only the bucket of its key, so a world that looks up a few names never builds the
/// rest (the whole table is tens of thousands of rows).
const BUCKETS: usize = 1024;

/// The bucket of a key, as the generated lookup computes it in DM: `(length(k) * 7 + text2ascii(k, 1) + text2ascii(k, length(k))) % 1024 + 1`
/// (a proc path's key is its text). Keys are ASCII.
fn bucket(key: &str) -> usize {
    let b = key.as_bytes();
    if b.is_empty() {
        return 1;
    }
    (b.len() * 7 + b[0] as usize + b[b.len() - 1] as usize) % BUCKETS + 1
}

/// The key a row line `\ttable[<key>] = ...` writes, as text: a name without its quotes, a proc path as written.
fn line_key(line: &str) -> &str {
    let rest = line.trim_start().strip_prefix("table[").unwrap_or("");
    let end = rest.find("] =").unwrap_or(rest.len());
    rest[..end].trim_matches('"')
}

/// Writes `/proc/<name>(key)`: the row of one key, null when it has none. The rows sit in part procs `<name>_part_<n>(table)`, one per
/// bucket ([`bucket`]), each holding its sections' rows in order, a guarded section's inside its guard; the first lookup in a bucket runs its
/// part proc. runtime/crates/type-infer reads every part proc's rows.
fn emit_table(out: &mut GenOut, name: &str, doc: &str, sections: Vec<(Option<String>, Vec<String>)>) {
    let mut parts: Vec<Vec<(Option<String>, String)>> = vec![Vec::new(); BUCKETS];
    for (guard, lines) in sections {
        for l in lines {
            parts[bucket(line_key(&l)) - 1].push((guard.clone(), l));
        }
    }
    out.doc(doc);
    let (key, table) = if name == "callable_paths" {
        ("key /*: path */", "list/table /*: list(path = list(path|null)) */")
    } else {
        ("key as text", "list/table /*: list(text = list(path|list(path|null))) */")
    };
    out.line(format!("/proc/{name}({key}, refresh = FALSE as num)"));
    out.line("	var/static/list/table = list()");
    out.line("	var/static/list/built");
    out.line("	if(refresh)");
    out.line("		table.Cut()");
    out.line("		built = null");
    out.line("		return");
    out.line("	if(!built)");
    out.line("		built = list()");
    out.line(format!("		built.len = {BUCKETS}"));
    out.line("	var/text = \"[key]\"");
    out.line(format!("	var/at = (length(text) * 7 + text2ascii(text, 1) + text2ascii(text, length(text))) % {BUCKETS} + 1"));
    out.line("	if(!built[at])");
    out.line("		built[at] = TRUE");
    out.line(format!("		{name}_bucket(at, table)"));
    out.line("	return table[key]");
    out.blank();
    out.line(format!("/proc/{name}_bucket(at as num, {table})"));
    out.line("	switch(at)");
    for i in 1..=BUCKETS {
        out.line(format!("		if({i})"));
        out.line(format!("			{name}_part_{i}(table)"));
    }
    out.blank();
    for (i, lines) in parts.into_iter().enumerate() {
        out.line(format!("/proc/{name}_part_{}({table})", i + 1));
        let mut open: Option<String> = None;
        for (guard, l) in lines {
            if guard != open {
                if open.is_some() {
                    out.line("#endif");
                }
                if let Some(g) = &guard {
                    out.line(g.clone());
                }
                open = guard;
            }
            out.line(l);
        }
        if open.is_some() {
            out.line("#endif");
        }
        out.blank();
    }
}

/// The maps the build selects by a define: `maps/<dir>/` -> `USE_MAP_<X>`, from the `#ifdef USE_MAP_X` / `#include "../<dir>/<file>.dm"` pairs
/// of `maps/~map_system/_map_selection.dm`.
fn map_defines(root: &std::path::Path) -> Vec<(String, String)> {
    let text = std::fs::read_to_string(root.join("maps/~map_system/_map_selection.dm")).unwrap_or_default();
    let mut out = Vec::new();
    let mut define: Option<String> = None;
    for line in text.lines() {
        let line = line.trim();
        if let Some(d) = line.strip_prefix("#ifdef ") {
            define = Some(d.trim().to_string());
        } else if line.starts_with("#endif") {
            define = None;
        } else if let (Some(d), Some(rest)) = (&define, line.strip_prefix("#include \"../")) {
            if let Some(dir) = rest.split('/').next().filter(|d| !d.is_empty() && !d.contains('"')) {
                out.push((format!("maps/{dir}/"), d.clone()));
            }
        }
    }
    out
}

/// The builds a row belongs in, each including the ones before it.
const PROD: u8 = 0;
const TEST: u8 = 1;
const BENCH: u8 = 2;

pub fn register(reg: &mut Vec<Box<dyn Generator>>) {
    reg.push(Box::new(CallableProcs));
}
