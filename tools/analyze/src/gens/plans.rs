//! `analyze gen plans` -> `code/engine/_generated/plans.dm`: the change graph's interned keys and per-type plans
//! (doc/rewrite/proposals/change_graph.md sections 2, 4 and 11 step 2).
//!
//! ```text
//! #define CGK_<var> <n>                 one int per observable var name any plan names, numbered by sorted name (deterministic, diff-free)
//! GLOB.generated_key_names              list: id -> name (the log table; runtime-only keys are interned above it, code/engine/change/plan.dm)
//! GLOB.generated_plans                  "<type>" = list("<var>" = PLAN_*, ...)   for each type that declares a draw(): what its draw reads, on the
//!                                       holder (PLAN_DRAW) and one container, turf or area hop away (PLAN_DRAW_HOP, keyed "<hop>.<var>")
//! GLOB.generated_plan_fallbacks         "<type>" = TRUE   a draw whose reads the walk could not resolve (D5: such a type redraws on every write)
//! ```
//!
//! Step 2 generates the plan from the same analysis `gen deps` uses (`deps::analyzed`) so that the runtime can answer "who reads this key" from one
//! table; the parity test (`change_plan_parity`) proves the plan and today's tables agree for every type before step 3 deletes the tables.
//! Kept in its own module: `gen deps` and the analyzer core are being reworked elsewhere.

use std::collections::{BTreeMap, BTreeSet};

use crate::sem::gen::{GenCx, GenOut, Generator};

use super::deps;

struct Plans;

fn quote(s: &str) -> String {
    format!("\"{}\"", s.replace('\\', "\\\\").replace('"', "\\\"").replace('[', "\\["))
}

/// A var name that can be a `KEY_<name>` define.
fn key_ident(s: &str) -> bool {
    !s.is_empty() && s.chars().all(|c| c.is_ascii_alphanumeric() || c == '_') && !s.starts_with(|c: char| c.is_ascii_digit())
}

fn emit_table(out: &mut GenOut, name: &str, rows: &[(String, String)]) {
    for (n, chunk) in rows.chunks(300).enumerate() {
        out.line(format!("/proc/{}_chunk_{}()", name, n));
        out.line("\t. = list()");
        for (k, v) in chunk {
            out.line(format!("\t.[{}] = {}", k, v));
        }
    }
    out.line(format!("/proc/{}_build()", name));
    out.line("\t. = list()");
    for n in 0..rows.chunks(300).count() {
        out.line(format!("\tvar/list/c{} = {}_chunk_{}()", n, name, n));
        out.line(format!("\tfor(var/k in c{})", n));
        out.line(format!("\t\t.[k] = c{}[k]", n));
    }
    let schema = match name {
        "generated_plans" => "list(text = list(text = num))",
        "generated_plan_granted_verbs" | "generated_plan_hidden_verbs" => "list(text = list(text))",
        "generated_plan_fallbacks" | "generated_capability_legacy_outputs" | "generated_side_overrides"
        | "generated_look_overrides" | "generated_verb_overrides" => "list(text = num)",
        _ => panic!("missing generated plan contract for {name}"),
    };
    out.line(format!("GLOBAL_LIST_INIT({}, {}_build()) //: {schema}", name, name));
}

impl Generator for Plans {
    fn name(&self) -> &'static str {
        "plans"
    }

    fn stage(&self) -> u8 {
        1
    }

    fn output(&self) -> &'static str {
        "plans.dm"
    }

    /// The deps analysis (itself a fold), the markers, the defines and tracked vars of the declarations, and each file's reader lines
    /// ([`reader_lines`]); the model answers which types define the procs the tables name and the bodies of the reaction procs.
    fn fold_inputs(&self, cx: &GenCx) -> Option<crate::incr::FoldInputs> {
        let decls = crate::sem::decls::Decls::get(cx.tree);
        let defines: BTreeSet<&String> = decls.defines.iter().collect();
        let tracked: BTreeSet<(&String, &String)> = decls.tracked.iter().flat_map(|(t, vs)| vs.iter().map(move |v| (t, v))).collect();
        Some(
            crate::incr::FoldInputs::new()
                .value("deps", &*deps::analyzed(cx.tree))
                .key("markers", decls.markers_key())
                .value("defines", &defines)
                .value("tracked", &tracked)
                .value("reader-lines", &*reader_lines(cx.tree)),
        )
    }

    fn lookup(&self, cx: &GenCx, q: &[String]) -> Vec<u8> {
        match q.first().map(|s| s.as_str()) {
            Some("owners") => crate::incr::ser(&cx.sem().map(|sem| owners_defining(&sem, &q[1..]))).unwrap_or_default(),
            Some("reader_bodies") => crate::incr::ser(&cx.sem().map(|sem| reader_bodies(cx, &sem))).unwrap_or_default(),
            _ => Vec::new(),
        }
    }

    fn generate(&self, cx: &GenCx, out: &mut GenOut) {
        let _ = cx.sem();
        let an = deps::analyzed(cx.tree);
        let Some(an) = an.as_ref().as_ref() else {
            out.diag("fluffstation.dme", 1, "the semantic model could not be built; the change graph's plans cannot be generated");
            return;
        };
        // Per type: var -> PLAN bits as DM text.
        let mut plans: BTreeMap<&str, BTreeMap<String, BTreeSet<&str>>> = BTreeMap::new();
        let mut names: BTreeSet<String> = BTreeSet::new();
        for (t, vars) in &an.draw_reads {
            for v in vars {
                plans.entry(t.as_str()).or_default().entry(v.clone()).or_default().insert("PLAN_DRAW");
                names.insert(v.clone());
            }
        }
        for (t, reads) in &an.draw_hops {
            for r in reads {
                plans.entry(t.as_str()).or_default().entry(r.clone()).or_default().insert("PLAN_DRAW_HOP");
                if let Some((_, v)) = r.rsplit_once('.') {
                    names.insert(v.to_string());
                }
            }
        }
        for (t, links) in &an.draw_links {
            for v in links {
                plans.entry(t.as_str()).or_default().entry(v.clone()).or_default().insert("PLAN_DRAW");
                names.insert(v.clone());
            }
        }
        let mut verbs: BTreeMap<&str, BTreeMap<&str, &BTreeSet<String>>> = BTreeMap::new();
        for (id, (vars, _)) in &an.verb_reads {
            if let Some((t, proc_name)) = id.rsplit_once("::") {
                verbs.entry(proc_name).or_default().insert(t, vars);
                for v in vars {
                    names.insert(v.clone());
                }
            }
        }
        for (_, v) in &an.reads {
            names.insert(v.clone());
        }
        let names: Vec<String> = names.into_iter().filter(|n| key_ident(n)).collect();
        out.doc("The change graph's keys (doc/rewrite/proposals/change_graph.md section 2): one int per var name a plan or a reactive read names,");
        out.doc("numbered by sorted name. Hand code writes CGK_<name> (CGK: a KEY_ prefix is taken by other defines), never the int.");
        for (i, n) in names.iter().enumerate() {
            out.line(format!("#define CGK_{} {}", n, i + 1));
        }
        out.line(format!("#define CGK_BUILD_MAX {}", names.len()));
        out.blank();
        out.doc("id -> key name (logs and runtime interning, code/engine/change/plan.dm).");
        out.line("/proc/generated_key_names_build()");
        out.line("\t. = list()");
        for n in &names {
            out.line(format!("\t. += {}", quote(n)));
        }
        out.line("GLOBAL_LIST_INIT(generated_key_names, generated_key_names_build()) //: list(text)");
        out.blank();
        out.doc("\"<type>\" -> list(\"<var>\" or \"<hop>.<var>\" = PLAN_* bits): what the type's own draw() (and the parent draws it calls) reads.");
        out.doc("A type with no row inherits the nearest ancestor's (plan_of(), code/engine/change/plan.dm).");
        let rows: Vec<(String, String)> = plans
            .iter()
            .map(|(t, vars)| {
                let body = vars
                    .iter()
                    .map(|(v, bits)| format!("{} = {}", quote(v), bits.iter().copied().collect::<Vec<_>>().join("|")))
                    .collect::<Vec<_>>()
                    .join(", ");
                (quote(t), format!("list({})", body))
            })
            .collect();
        emit_table(out, "generated_plans", &rows);
        out.blank();
        out.doc("\"<type>\" -> TRUE: a draw() whose reads the walk could not resolve (an untracked or unresolved read). D5: until the walk resolves it, a");
        out.doc("write to such a type marks every output (plan_fallback, counted in GLOB.plan_fallbacks).");
        for (proc_name, by_type) in &verbs {
            out.blank();
            out.doc(format!("\"<type>\" -> list(\"<var>\", ...): what the type's own {}() reads on the holder (a hop chain counts by its first link). It", proc_name));
            out.doc("refreshes on the draw's bit (DEP_DRAW), so a write may skip that bit only when neither the draw nor the verb outputs read the var.");
            let rows: Vec<(String, String)> = by_type
                .iter()
                .map(|(t, vars)| (quote(t), format!("list({})", vars.iter().map(|v| quote(v)).collect::<Vec<_>>().join(", "))))
                .collect();
            emit_table(out, &format!("generated_plan_{}", proc_name), &rows);
        }
        let mut fallbacks: BTreeSet<&str> = BTreeSet::new();
        for (id, (_, unresolved)) in &an.verb_reads {
            if *unresolved {
                if let Some((t, _)) = id.rsplit_once("::") {
                    fallbacks.insert(t);
                }
            }
        }
        for id in &an.draws {
            if an.consumers.get(id).is_some_and(|u| !u.is_empty()) {
                if let Some((t, _)) = id.rsplit_once("::") {
                    fallbacks.insert(t);
                }
            }
        }
        let rows: Vec<(String, String)> = fallbacks.iter().map(|t| (quote(t), "TRUE".to_string())).collect();
        emit_table(out, "generated_plan_fallbacks", &rows);
        out.blank();
        out.doc("\"<capability type>\" -> TRUE: a capability that overrides the legacy draw(holder, look) or hidden_verbs(holder): its reads of the holder");
        out.doc("are not in any plan, so a holder carrying one keeps redrawing on every write (plan_spares_build(), code/engine/change/plan.dm).");
        let mut legacy: BTreeSet<String> = BTreeSet::new();
        for owner in ask_owners(cx, &["draw", "hidden_verbs"]) {
            if owner.starts_with("/datum/capability/") {
                legacy.insert(owner);
            }
        }
        let rows: Vec<(String, String)> = legacy.iter().map(|t| (quote(t), "TRUE".to_string())).collect();
        emit_table(out, "generated_capability_legacy_outputs", &rows);
        out.blank();
        out.doc("\"<type>\" -> TRUE: a type that defines push_to_rust() or on_state_changed() with a body (subtypes inherit). A datum of such a type has side");
        out.doc("effects a refresh must run; a datum of any other type, with no derived() table, has no live output (datum_derive_flags(), refresh.dm).");
        let mut side: BTreeSet<String> = BTreeSet::new();
        for owner in ask_owners(cx, &["push_to_rust", "on_state_changed"]) {
            if owner != "/datum" && owner != "/" {
                side.insert(owner);
            }
        }
        let rows: Vec<(String, String)> = side.iter().map(|t| (quote(t), "TRUE".to_string())).collect();
        emit_table(out, "generated_side_overrides", &rows);
        // What an atom type derives, from its declared overrides: draw() (TYPE_DERIVES_LOOK) and hidden_verbs()/granted_verbs()
        // (TYPE_DERIVES_VERBS). type_derive_flags() (code/engine/change/type_derive.dm) reads these instead of probing a first refresh.
        for (table, names, what) in [
            ("generated_look_overrides", &["draw"][..], "draw()"),
            ("generated_verb_overrides", &["hidden_verbs", "granted_verbs"][..], "hidden_verbs() or granted_verbs()"),
        ] {
            let mut owners: BTreeSet<String> = BTreeSet::new();
            for owner in ask_owners(cx, names) {
                if owner.starts_with("/atom/") || owner.starts_with("/obj/") || owner.starts_with("/mob/") || owner.starts_with("/turf/") || owner.starts_with("/area/") || owner == "/obj" || owner == "/mob" || owner == "/turf" || owner == "/area" {
                    owners.insert(owner);
                }
            }
            out.blank();
            out.doc(format!("\"<type>\" -> TRUE: an atom type that defines {} with a body (subtypes inherit).", what));
            let rows: Vec<(String, String)> = owners.iter().map(|t| (quote(t), "TRUE".to_string())).collect();
            emit_table(out, table, &rows);
        }
        // The stat layer's input names (step 3 of the change graph, the stats fold): over-inclusive by design. Every nameof() and every
        // `reads = list(...)` item of a declaration block can feed a contribution (entry-building procs such as heat_pump() take them as
        // arguments, which no static rule can follow), so all of them are inputs; the runtime adds the holder reads of the generated handler
        // rows (stat_input_names_build(), code/engine/change/plan.dm). stat_index_oracle proves this covers every key the stat builder
        // registers.
        let decls = crate::sem::decls::Decls::get(cx.tree);
        let mut inputs: BTreeSet<String> = BTreeSet::new();
        for name in ["CAPABILITIES", crate::sem::decls::CAP_ENTRIES, "STAT"] {
            for m in decls.markers_named(name) {
                for v in deps::marker_named_vars(m) {
                    inputs.insert(quote(&v));
                }
                for c in crate::pat!(r"\breads\s*=\s*list\(([^)]*)\)").captures_iter(&m.body) {
                    for item in c.s(1).split(',') {
                        let item = item.trim();
                        if item.len() > 2 && item.starts_with('"') && item.ends_with('"') && !item[1..item.len() - 1].contains('[') {
                            inputs.insert(item.to_string());
                        } else if decls.defines.contains(item) {
                            inputs.insert(item.to_string());
                        }
                    }
                }
            }
        }
        for v in &an.stat_reads {
            if key_ident(v) {
                inputs.insert(quote(v));
            }
        }
        out.blank();
        out.doc("The stat layer's declared input names (raw: a var, \"rel.var\", \"sys:system.var\" or a define naming one), over-inclusive: every nameof()");
        out.doc("and reads = list() item of a declaration block. stat_input_names_build() splits them into GLOB.stat_input_keys.");
        out.line("/proc/generated_stat_input_reads_build()");
        out.line("	. = list()");
        for i in &inputs {
            out.line(format!("	. += {}", i));
        }
        out.line("GLOBAL_LIST_INIT(generated_stat_input_reads, generated_stat_input_reads_build()) //: list(text = num)");
        emit_reader_keys(cx, &decls, out);
    }
}

/// Reader keys by owner: ("" for every type, or a type path whose subtypes inherit the row, name) -> PLAN_READ_* bits.
type ReaderKeys = BTreeMap<(String, String), u8>;

/// The names a declaration text can make a reader of: every nameof(), every quoted identifier and every key define it names (a stat id: the
/// runtime resolves it to the stat's name). Over-inclusive by design (see `emit_reader_keys`). The names go on `owner` ("" = every type), except
/// the segments after the first of a dotted path ("terminal.charge"): those are read on the far end of a hop, whatever its type, so they go on "".
fn reader_names(body: &str, defines: &std::collections::HashSet<String>, owner: &str, into: &mut ReaderKeys, bits: u8) {
    let add = |o: &str, s: String, into: &mut ReaderKeys| *into.entry((o.to_string(), s)).or_default() |= bits;
    for c in crate::pat!(r"\bnameof\(\s*(?:[\w/]+::)?(\w+)\s*\)").captures_iter(body) {
        add(owner, quote(c.s(1)), into);
    }
    for c in crate::pat!(r#""([A-Za-z_][A-Za-z0-9_.]*)""#).captures_iter(body) {
        for (i, seg) in c.s(1).split('.').enumerate() {
            if key_ident(seg) {
                add(if i == 0 { owner } else { "" }, quote(seg), into);
            }
        }
    }
    // A handler gate or a key handed as a proc name (every(when = PROC_REF(work_ready))): the table registers the proc's name.
    for c in crate::pat!(r"\b(?:TYPE_|GLOBAL_)?PROC_REF\(\s*(?:[\w/]+\s*,\s*)?(\w+)\s*\)").captures_iter(body) {
        add(owner, quote(c.s(1)), into);
    }
    // A key define: a stat id (STAT_*), a hop (HOP_*) or a named key (*_KEY_*, *_KEY): the runtime evaluates it (a text key, or a stat id it
    // resolves to the stat's name). Function-like macros are not keys.
    for c in crate::pat!(r"\b((?:STAT|HOP)_[A-Z0-9_]+|[A-Z][A-Z0-9]*_KEY(?:_[A-Z0-9_]+)?)\b(\s*\()?").captures_iter(body) {
        if c.get(2).is_none() && defines.contains(c.s(1)) {
            add(owner, c.s(1).to_string(), into);
        }
    }
}

/// The owner a declaration's names belong to: its type, or "" (every type) for a capability (its entries and reactions fold into whichever
/// holder carries it) and for the root.
fn reader_owner(t: &str) -> &str {
    let t = t.trim();
    if t.is_empty() || t == "/" || t.starts_with("/datum/capability") || !t.starts_with('/') {
        ""
    } else {
        t
    }
}

/// The body lines of the proc whose header is at `header` (1-based) in `text`: the indented lines that follow it.
fn proc_body(text: &str, header: u32) -> String {
    let mut out = String::new();
    for line in text.lines().skip(header as usize) {
        if !line.trim().is_empty() && !line.starts_with('\t') && !line.starts_with(' ') {
            break;
        }
        out.push_str(line);
        out.push('\n');
    }
    out
}

/// The reader keys of the change graph's plan (step 3d, change_graph.md section 11): which names a static reader of each class may read, so that
/// a tracked write consults the reaction tables, the on_change() hook index and the lifecycle forms only for a name one of them can read.
/// Over-inclusive like the stat inputs: every name a declaration block (hooks, forms, sequences, stats) can name is PLAN_READ_ALL, every name a
/// reactions() or derived() body names is PLAN_READ_REACT, and the runtime adds the names of the generated handler reads (plan_reader_keys_build(),
/// code/engine/change/plan.dm). change_reader_plan_oracle proves it covers every key the runtime tables register.
fn emit_reader_keys(cx: &GenCx, decls: &crate::sem::decls::Decls, out: &mut GenOut) {
    let mut keys: ReaderKeys = BTreeMap::new();
    const ALL: u8 = 7;
    const REACT: u8 = 1;
    const HOOK: u8 = 2;
    for m in &decls.markers {
        if m.name == "STAT" {
            if let Some(n) = m.args.get(1) {
                let n = n.trim();
                if key_ident(n) {
                    *keys.entry((String::new(), quote(n))).or_default() |= ALL;
                }
            }
            continue;
        }
        let owner = if m.name == "CAPABILITIES" { reader_owner(m.args.first().map(|a| a.as_str()).unwrap_or("")) } else { "" };
        if matches!(m.name.as_str(), "CAPABILITIES" | "CAPABILITY_DEF" | "CAPABILITY_TYPE" | "STATE_GRAPH" | "ENTRY_PROC" | "RUNTIME_OBSERVE") || m.name == crate::sem::decls::CAP_ENTRIES {
            reader_names(&m.body, &decls.defines, owner, &mut keys, ALL);
            for a in m.args.iter().skip(if m.name == "CAPABILITIES" { 1 } else { 0 }) {
                reader_names(a, &decls.defines, owner, &mut keys, ALL);
            }
        }
    }
    for (owner, name, body) in cx.ask::<Option<Vec<(String, String, String)>>>(&["reader_bodies".to_string()]).unwrap_or_default() {
        // A generated_reads() body's reaction_reads() also feed the hooks whose then() is that handler (change_generated_reads()).
        let bits = if name == "generated_reads" { REACT | HOOK } else { REACT };
        reader_names(&body, &decls.defines, reader_owner(&owner), &mut keys, bits);
    }
    for (_, lines) in reader_lines(cx.tree).iter() {
        for (t, all) in lines {
            reader_names(t, &decls.defines, "", &mut keys, if *all { ALL } else { REACT });
        }
    }
    out.blank();
    out.doc("The change graph's reader keys (step 3d/3e): list(name, PLAN_READ_* bits, owner) rows; owner null = every type, else a type path whose");
    out.doc("subtypes inherit the row (a define is a stat id the runtime resolves to its name). Over-inclusive: a name absent from E's type chain and");
    out.doc("the null rows is read by no reaction, on_change() hook or lifecycle form of E's type.");
    // Chunked: one proc body holds at most 300 rows (the native compiler caps a proc's constant list sizes).
    let rows: Vec<(&(String, String), &u8)> = keys.iter().collect();
    for (n, chunk) in rows.chunks(300).enumerate() {
        out.line(format!("/proc/generated_reader_keys_chunk_{}()", n));
        out.line("\t. = list()");
        for ((o, k), b) in chunk {
            let owner = if o.is_empty() { "null".to_string() } else { quote(o) };
            out.line(format!("\t. += list(list({}, {}, {}))", k, b, owner));
        }
    }
    out.line("/proc/generated_reader_keys_build()");
    out.line("\t. = list()");
    for n in 0..rows.chunks(300).count() {
        out.line(format!("\t. += generated_reader_keys_chunk_{}()", n));
    }
    // The names the plan answers for: the tracked vars (declared or inferred). Only their writes are narrowed; any other key (an engine key a
    // producer publishes, a hand-written setter's var) keeps every class.
    let tracked: BTreeSet<&String> = decls.tracked.values().flatten().filter(|v| key_ident(v)).collect();
    let rows: Vec<&String> = tracked.into_iter().collect();
    out.blank();
    out.doc("The tracked var names (declared and inferred): the keys the reader plan narrows (plan_reader_bits(), code/engine/change/plan.dm).");
    for (n, chunk) in rows.chunks(300).enumerate() {
        out.line(format!("/proc/generated_tracked_names_chunk_{}()", n));
        out.line("\t. = list()");
        for v in chunk {
            out.line(format!("\t.[{}] = TRUE", quote(v)));
        }
    }
    out.line("/proc/generated_tracked_names_build() as /list");
    out.line("\t. = list()");
    for n in 0..rows.chunks(300).count() {
        out.line(format!("\t. |= generated_tracked_names_chunk_{}()", n));
    }
}

/// The lines of each file the reader keys mine for every type, in file order (files with none left out), each with whether it is a
/// declaration entry line (all bits) or a sequence step or define (reactions only): a function of the file's text, kept per file.
/// Sequence steps (seq_step(..., reads = ...)) are declared in plain procs, and their read lists are often defines (LIFE_CONDITION_READS):
/// every seq_step() line and every define that names a var are mined. A plain global proc that returns declaration entries without being
/// an entry proc (`return adjacency(...)`, a helper building on_change() or registry() entries) hands them to whichever type names it: its
/// entry lines are mined too.
fn reader_lines(tree: &crate::tree::Tree) -> std::sync::Arc<Vec<(String, Vec<(String, bool)>)>> {
    tree.memo("plans/reader-lines", || {
        let files = tree.select(&crate::tree::CODE_DM);
        let per: Vec<Vec<(String, bool)>> = crate::incr::facts("plans-reader-lines", &files, |f| {
            let mut out = Vec::new();
            let mut in_global_proc = false;
            for line in f.text().lines() {
                if !line.starts_with('\t') && !line.starts_with(' ') && !line.trim().is_empty() {
                    in_global_proc = line.starts_with("/proc/");
                }
                let t = line.trim_start();
                if t.contains("seq_step(") || (t.starts_with("#define") && t.contains("nameof(")) {
                    out.push((t.to_string(), false));
                } else if in_global_proc
                    && ["on_change(", "on_cross(", "adjacency(", "registry(", "radio_listen(", "derives(", "lives_while("].iter().any(|c| t.contains(c))
                {
                    out.push((t.to_string(), true));
                }
            }
            out
        });
        files.iter().zip(per).filter(|(_, l)| !l.is_empty()).map(|(f, l)| (f.rel.clone(), l)).collect()
    })
}

/// The types that define one of `names` with a body (`/` for a global proc), sorted: what `sem::procs::proc_defs` names as owners, without
/// reading the files for their header lines.
fn owners_defining(sem: &crate::sem::Sem, names: &[String]) -> Vec<String> {
    let mut out = BTreeSet::new();
    for ty in sem.objtree.iter_types() {
        let owner = if ty.get().path.is_empty() { "/".to_string() } else { ty.get().path.clone() };
        for name in names {
            let Some(tp) = ty.get().procs.get(name.as_str()) else { continue };
            if tp.value.iter().any(|v| v.code.has_body() && sem.file_of(v.location).is_some()) {
                out.insert(owner.clone());
            }
        }
    }
    out.into_iter().collect()
}

/// The owners [`owners_defining`] answers, asked as a lookup (none without a model).
fn ask_owners(cx: &GenCx, names: &[&str]) -> Vec<String> {
    let mut q = vec!["owners".to_string()];
    q.extend(names.iter().map(|n| n.to_string()));
    cx.ask::<Option<Vec<String>>>(&q).unwrap_or_default()
}

/// The body of every reactions(), derived(), generated_reads() and derived_reads() definition: (owner, name, body).
fn reader_bodies(cx: &GenCx, sem: &crate::sem::Sem) -> Vec<(String, String, String)> {
    let mut texts: BTreeMap<String, String> = BTreeMap::new();
    let mut out = Vec::new();
    for d in crate::sem::procs::proc_defs(sem, &["reactions", "derived", "generated_reads", "derived_reads"]) {
        let text = texts.entry(d.rel.clone()).or_insert_with(|| crate::sem::incremental::text_of(cx.tree, &d.rel));
        out.push((d.owner.clone(), d.name.clone(), proc_body(text, d.header)));
    }
    out
}

pub fn register(reg: &mut Vec<Box<dyn Generator>>) {
    reg.push(Box::new(Plans));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn proc_body_stops_at_the_next_top_level_line() {
        let text = "/datum/x/reactions()\n\t. = ..()\n\n\t. += on_change(\"a\")\n/datum/x/other()\n\treturn \"b\"\n";
        let body = proc_body(text, 1);
        assert!(body.contains("on_change(\"a\")"));
        assert!(!body.contains("\"b\""));
    }

    #[test]
    fn reader_names_collect_nameof_literals_segments_and_stat_ids() {
        let mut defines = std::collections::HashSet::new();
        defines.insert("STAT_OPERABLE".to_string());
        defines.insert("STAT_MACRO".to_string());
        defines.insert("MOB_KEY_CLIENT".to_string());
        let mut keys: ReaderKeys = BTreeMap::new();
        reader_names(
            "on_change(nameof(charge), then(PROC_REF(x))) seq_step(reads = list(nameof(/mob/living::phobias))) on_change(\"terminal.power\") on_change(STAT_OPERABLE) STAT_MACRO(1) every(when = PROC_REF(work_ready)) MOB_KEY_CLIENT \"has space\"",
            &defines,
            "/obj/x",
            &mut keys,
            1,
        );
        for k in ["\"phobias\"", "\"charge\"", "\"terminal\"", "STAT_OPERABLE", "\"work_ready\"", "MOB_KEY_CLIENT"] {
            assert_eq!(keys.get(&("/obj/x".to_string(), k.to_string())), Some(&1), "{k}");
        }
        assert_eq!(keys.get(&(String::new(), "\"power\"".to_string())), Some(&1), "the far end of a hop is read on every type");
        assert!(!keys.keys().any(|(_, k)| k == "STAT_MACRO"), "a function-like macro is not a stat id");
        assert!(!keys.keys().any(|(_, k)| k.contains("space")), "a literal that is not an identifier path is no key");
        assert_eq!(reader_owner("/datum/capability/powered"), "", "a capability's names fold into every holder");
        assert_eq!(reader_owner(" /obj/machinery "), "/obj/machinery");
    }
}
