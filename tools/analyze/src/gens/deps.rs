//! `analyze gen deps` -> `code/engine/_generated/deps.dm`: what each stat input and draw can and cannot see change.
//!
//! The reads table (`gen reads`) says what a consumer reads. This file says which of those reads the graph cannot follow, so the runtime knows
//! whether a value computed from them may be kept until an input publishes (doc/rewrite/final_api.html section 5, "Caching", and section 7,
//! "Generated reads"):
//!
//! ```text
//! GLOB.generated_untracked_reads   "<type>::<proc>" = list(<what it cannot see>, ...)   for every condition, requirement, output and
//!                                  contribution a declaration names, every STAT formula and every draw() whose reads are not all tracked
//! GLOB.generated_untracked_leaves  "<type>" = list(<var>, ...)   vars a declaration of the type names as a condition or a contribution's value
//!                                  (nameof(v) inside contributes(), contributes_to() or a when() around one) that nothing publishes
//! (What each draw() reads on the holder and up to three hops away is the change graph's plan: `gen plans`, GLOB.generated_plans.)
//! ```
//!
//! An untracked read is a var that is not tracked, a relation, a stat, a derived value or constant (`ReadsEngine::classify`, the same test as
//! `sem/reads`, but counting the `ALLOW(reads)` sites too: an allowed read is still invisible to the graph), `?<rule>` for a read the walk could
//! not resolve (an unannotated global, `vars[]`/`call()`, a hop through a var that is not a relation), or `?opaque:<type>::<proc>` for a call
//! into an engine-internal body the walk does not enter. The `untracked_inputs` lint reports the same sites against a shrink-only baseline.

use std::collections::{BTreeMap, BTreeSet};

use crate::sem::decls::{matching_paren, Decls, Marker};
use crate::sem::gen::{GenCx, GenOut, Generator};
use crate::sem::handlers;
use crate::sem::reads::{Annotations, ReadKind, ReadSet, ReadsEngine, VarClass, WriteIndex};

/// The diagnostics of a reads walk that leave a consumer's inputs incomplete.
pub const UNRESOLVED_RULES: &[&str] = &["unannotated_global", "dynamic_read", "hop_not_relation", "ffi_call", "unresolved_global"];

/// Engine procs a consumer may call whose reads the runtime registers itself, so the opaque crossing hides nothing: the stat and capability-key
/// readers resolve to inputs the stat layer indexes (stat_value of a literal id is a stat read; cap_key_get a capability key read).
/// A draw's `..()` into the engine's base draw reads the base look the engine itself keeps current. tracked_changed() publishes a write (a setter's
/// last line) and reads nothing. expiry_clock_now() reads a clock, as `world.time` does (a clock read never subscribes).
pub const OPAQUE_SEEN: &[&str] = &["/::stat_value", "/::cap_key_get", "/::condition_holds", "/::condition_id_holds", "/atom::draw", "/datum::draw", "/::tracked_changed", "/::expiry_clock_now"];

/// The `(declaring type, var)` pairs a read set reads off the holder.
fn note_reads(set: &ReadSet, reads: &mut BTreeSet<(String, String)>) {
    for r in &set.reads {
        // Every var read, off the holder, a context hop (actor, held, target) or an object a hop crosses without a declared relation: reactive code
        // reads it, so it publishes (whether the reader hears it is the dependency graph's question, `hop_not_relation`).
        if r.kind == ReadKind::Var && !r.owner.is_empty() {
            reads.insert((r.owner.clone(), r.var.clone()));
        }
        // A var of a datum reached through global state (`GLOB.net.wanted_issue().author`): the runtime binds the chain and hears the var.
        if let ReadKind::Global(g) = &r.kind {
            reads.insert((g.owner.clone(), g.field.clone()));
        }
    }
}

/// A call to the setter `analyze gen auto_tracked` writes (`<type>::set_<var>`): it writes the var and publishes it, and reads nothing the graph
/// must follow, so the walk's not entering its body (the engine's generated directory is opaque) hides no input.
fn is_generated_setter(eng: &ReadsEngine, callee: &str) -> bool {
    let Some((owner, name)) = callee.rsplit_once("::") else { return false };
    if !name.starts_with("set_") {
        return false;
    }
    eng.sem.proc_ref(owner, name).is_some_and(|p| eng.sem.file_of(p.get().location) == Some(super::auto_tracked::AUTO_REL))
}

/// One untracked read of a consumer: what it is, and where the read sits.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, serde::Serialize, serde::Deserialize)]
pub struct Untracked {
    pub what: String,
    /// The type that declares the var read (empty when the finding is not a var read).
    pub owner: String,
    pub rel: String,
    pub line: u32,
}

/// The hops an output's subscriptions follow only one step from the holder: a draw (or another derived output) redraws from its own vars, from
/// the entities it declares it watches (`look.watch()`, a derived() hop over a relation), and from a var one container, turf or area hop away
/// (the plan's PLAN_DRAW_HOP keys, heard by `draw_hop_published()`). A read deeper through one of them (`hat.loc.species`, `loc.loc.x`) is an input
/// an output cannot hear change. Stat inputs, conditions and requirements hear every depth.
const DRAW_PSEUDO_HOPS: &[&str] = &["loc", "turf", "area"];

/// A draw hears this read through its plan's PLAN_DRAW_HOP keys: one container, turf or area hop off the holder.
pub fn draw_hop_heard(r: &crate::sem::reads::Read) -> bool {
    r.root == "holder" && r.hop_ok && !r.hops.is_empty() && r.hops.len() <= DRAW_HOP_DEPTH && DRAW_PSEUDO_HOPS.contains(&r.hops[0].as_str())
}

/// The longest hop chain a draw hears: a container, turf or area hop and then declared relations (or further container hops), each republished by
/// its own publisher. `loc.cell.charge` has two hops; `loc.loc.cell.maxcharge` has three.
const DRAW_HOP_DEPTH: usize = 3;

/// What a consumer's reads leave the graph unable to see change. `output`: the consumer is a draw() or another derived output.
pub fn untracked_of(set: &ReadSet, eng: &ReadsEngine, written: &WriteIndex, output: bool) -> Vec<Untracked> {
    let mut out = Vec::new();
    for r in &set.reads {
        if r.kind != ReadKind::Var || r.root != "holder" || set.internal.contains(r) {
            continue;
        }
        // `type` and `parent_type` never change for a thing, however far off it is.
        if matches!(r.var.as_str(), "type" | "parent_type") {
            continue;
        }
        if output && r.hops.iter().any(|h| DRAW_PSEUDO_HOPS.contains(&h.as_str())) && !draw_hop_heard(r) {
            let (rel, line) = set.sites.get(r).cloned().unwrap_or_default();
            out.push(Untracked { what: r.key(), owner: r.owner.clone(), rel, line });
            continue;
        }
        if !r.hop_ok || (!eng.turf_coordinate(r) && eng.classify(&r.owner, &r.var, written) == VarClass::Unknown) {
            let (rel, line) = set.sites.get(r).cloned().unwrap_or_default();
            out.push(Untracked { what: r.key(), owner: r.owner.clone(), rel, line });
        }
    }
    for d in &set.diags {
        if d.rule == "untracked_global" {
            // Global state that changes after boot and that nothing publishes: `GLOB.x`, `SSx.y`, a real global.
            out.push(Untracked { what: d.msg.clone(), owner: String::new(), rel: d.rel.clone(), line: d.line });
        } else if UNRESOLVED_RULES.contains(&d.rule) {
            out.push(Untracked { what: format!("?{}", d.rule), owner: String::new(), rel: d.rel.clone(), line: d.line });
        }
    }
    for (callee, (rel, line)) in &set.opaque {
        if OPAQUE_SEEN.contains(&callee.as_str()) || is_generated_setter(eng, callee) {
            continue;
        }
        out.push(Untracked { what: format!("?opaque:{}", callee), owner: String::new(), rel: rel.clone(), line: *line });
    }
    out.sort();
    out.dedup();
    out
}

/// A `nameof(v)` a declaration names as a stat input: inside contributes()/contributes_to()/factors(), or inside a when() that wraps one.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, serde::Serialize, serde::Deserialize)]
pub struct Leaf {
    pub owner: String,
    pub var: String,
    pub rel: String,
    pub line: u32,
}

fn is_word(b: u8) -> bool {
    b.is_ascii_alphanumeric() || b == b'_'
}

/// `(keyword, open paren, close paren)` of each `contributes(`, `contributes_to(` and `when(` call in `body`.
fn stat_ranges(body: &str) -> Vec<(&'static str, usize, usize)> {
    let b = body.as_bytes();
    let mut out = Vec::new();
    let mut i = 0;
    let mut in_str = false;
    while i < b.len() {
        if b[i] == b'"' {
            in_str = !in_str;
            i += 1;
            continue;
        }
        if in_str || !(b[i].is_ascii_alphabetic() || b[i] == b'_') {
            i += 1;
            continue;
        }
        let start = i;
        while i < b.len() && is_word(b[i]) {
            i += 1;
        }
        if start > 0 && (is_word(b[start - 1]) || b[start - 1] == b'.') {
            continue;
        }
        let kw: &'static str = match &body[start..i] {
            "contributes" => "contributes",
            "contributes_to" => "contributes_to",
            "factors" => "factors",
            // when_proc() is when() with a proc condition (cond_proc() its leaf): the same gate.
            "when" | "when_proc" | "cond_proc" => "when",
            _ => continue,
        };
        let rest = &body[i..];
        let skip = rest.len() - rest.trim_start().len();
        if !rest.trim_start().starts_with('(') {
            continue;
        }
        let open = i + skip;
        if let Some(close) = matching_paren(body, open) {
            out.push((kw, open, close));
        }
    }
    out
}

/// The stat-input leaves of one CAPABILITIES block.
pub fn marker_leaves(m: &Marker) -> Vec<Leaf> {
    let Some(owner) = m.args.first().filter(|o| o.starts_with('/')) else { return Vec::new() };
    let body = &m.body;
    let ranges = stat_ranges(body);
    let contributes: Vec<(usize, usize)> = ranges.iter().filter(|r| r.0 != "when").map(|r| (r.1, r.2)).collect();
    let feeds_stat = |pos: usize| {
        ranges.iter().any(|&(kw, s, e)| {
            pos > s && pos < e && (kw != "when" || contributes.iter().any(|&(cs, _)| cs > s && cs < e))
        })
    };
    let mut out = Vec::new();
    let mut from = 0;
    while let Some(at) = body[from..].find("nameof(") {
        let start = from + at;
        from = start + 7;
        if start > 0 && is_word(body.as_bytes()[start - 1]) {
            continue;
        }
        let Some(close) = matching_paren(body, start + 6) else { continue };
        let name = body[start + 7..close].trim();
        if name.is_empty() || !name.bytes().all(is_word) || !feeds_stat(start) {
            continue;
        }
        out.push(Leaf { owner: owner.clone(), var: name.to_string(), rel: m.rel.clone(), line: m.line_at(start) });
    }
    out
}

/// The var names a CAPABILITIES block names with `nameof(v)` (a `when` condition, a stat input, an `every(when =)` gate, a toggle): the block declares
/// that it reads or drives them, so they are read by reactive code whether or not a proc body does.
pub fn marker_named_vars(m: &Marker) -> Vec<String> {
    let body = &m.body;
    let mut out = Vec::new();
    let mut from = 0;
    while let Some(at) = body[from..].find("nameof(") {
        let start = from + at;
        from = start + 7;
        if start > 0 && is_word(body.as_bytes()[start - 1]) {
            continue;
        }
        let Some(close) = matching_paren(body, start + 6) else { continue };
        let name = body[start + 7..close].trim();
        if !name.is_empty() && name.bytes().all(is_word) {
            out.push(name.to_string());
        }
    }
    out
}

/// The vars a CAPABILITIES block hands to the engine to WRITE (`gas_level(into = nameof(v))`, `toggles(nameof(v))`): the engine calls their setters at run
/// time, so no text write names them.
pub fn marker_driven_vars(m: &Marker) -> Vec<String> {
    let mut out = Vec::new();
    for c in crate::pat!(r"\binto\s*=\s*nameof\(\s*(\w+)\s*\)").captures_iter(&m.body) {
        out.push(c.s(1).to_string());
    }
    for c in crate::pat!(r"\btoggles\(\s*nameof\(\s*(\w+)\s*\)").captures_iter(&m.body) {
        out.push(c.s(1).to_string());
    }
    // A copy_on_write per_type list is written through its setter and mutators (the engine binds the shared table to it), so it is tracked.
    out.extend(super::tracked_lists::cow_names(&m.body));
    out
}

/// Every consumer of a stat or a draw and its untracked reads, computed once per tree (the generator and the lint share it).
#[derive(Clone, serde::Serialize, serde::Deserialize)]
pub struct DepsAnalysis {
    /// "<type>::<proc>" -> its untracked reads.
    pub consumers: BTreeMap<String, Vec<Untracked>>,
    /// The consumers that are draw() procs (the lint reports them as `draw_untracked`).
    pub draws: BTreeSet<String>,
    /// Untracked leaves, per declaring type.
    pub leaves: Vec<Leaf>,
    /// "<type>" -> the holder vars its own draw() reads.
    pub draw_reads: BTreeMap<String, BTreeSet<String>>,
    /// "<type>" -> the published keys its own draw() reads through a READS_AS accessor (`nutrition_of(src)` stands for MOB_KEY_NUTRITION), as the
    /// DM text of the key (a define is written `[MOB_KEY_NUTRITION]` so the compile resolves it): a PUBLISH_CHANGE of one redraws the thing.
    pub draw_keys: BTreeMap<String, BTreeSet<String>>,
    /// "<type>" -> what its own draw() reads one container, turf or area hop away, as "<hop>.<var>".
    pub draw_hops: BTreeMap<String, BTreeSet<String>>,
    /// "<type>" -> the first segment of every hop chain its own draw() reads (a link var on the holder, `cell` of `cell.charge`): a write of the
    /// link changes what the draw sees. The change graph's plans (`gen plans`) mark these PLAN_DRAW too.
    pub draw_links: BTreeMap<String, BTreeSet<String>>,
    /// "<type>::hidden_verbs" / "<type>::granted_verbs" -> the holder vars (and hop chains' first segments) that proc reads, and whether its
    /// walk left a read unresolved: the verb outputs share the draw's refresh bit, so the plans need them before a write may skip a redraw.
    pub verb_reads: BTreeMap<String, (BTreeSet<String>, bool)>,
    /// The var names contribution and condition handlers and STAT formulas read (a holder var, each link of a hop chain, a system var): the
    /// over-inclusive stat input set `gen plans` writes takes them beside the declared names.
    pub stat_reads: BTreeSet<String>,
    /// Every `(declaring type, var)` a consumer reads off the holder (or through a declared relation hop), whatever its class: the read
    /// set `gens::auto_tracked` turns into tracked vars.
    pub reads: BTreeSet<(String, String)>,
    /// The reads of `reads` no declaration makes reactive (see `gens::auto_tracked::candidate`): the vars the inference tracks.
    pub candidates: BTreeSet<(String, String)>,
    /// "<type>::<proc>" of a draw, a contribution or a STAT formula -> where it samples with `read_once()` (rule `sampled_in_look`).
    pub sampled: BTreeMap<String, BTreeSet<(String, u32)>>,
}

/// What each consumer's reads leave the graph unable to see change, over the closed walk (`ReadsEngine::closed`): engine bodies entered, virtual
/// calls the union of their overrides, global procs walked like any proc and global state classified (`sem/globals.rs`). The `untracked_inputs`
/// lint and the generated `deps.dm` read this.
pub fn analyzed(tree: &crate::tree::Tree) -> std::sync::Arc<Option<DepsAnalysis>> {
    tree.memo("gen/deps", || folded(tree))
}

/// [`compute`] over the closed walk, kept as a fold (`crate::incr::fold`): its inputs are the declarations, the setter calls and the
/// presentation reactions' reads (text facts); its lookups are the walk context (structure, annotations, globals, the write index), the
/// writes outside setters, the setter-call candidates, which files define the procs it walks by name, and a proof of every walk it reads
/// ([`crate::sem::walk_cache::proof`]). A body edit no walk entered and that adds no write keeps every answer: the analysis is held.
fn folded(tree: &crate::tree::Tree) -> Option<DepsAnalysis> {
    let sem = crate::sem::sem_for(tree)?;
    if !sem.cacheable() || !crate::sem::walk_cache::on() {
        return compute(tree, true).0;
    }
    drop(sem);
    let decls = Decls::get(tree);
    let inputs = crate::incr::FoldInputs::new()
        .key("decls", decls.key)
        .value("set-calls", &*super::auto_tracked::set_calls(tree))
        .value("reactions", &*reaction_pairs(tree))
        .value("gen-mode", &crate::sem::incremental::gen_mode());
    crate::incr::fold("deps-analysis", &inputs, |q: &Vec<String>| answer(tree, q), || {
        let (an, walks) = compute(tree, true);
        let mut asked: Vec<(Vec<String>, Vec<u8>)> = Vec::new();
        let mut ask = |q: Vec<String>| {
            let a = answer(tree, &q);
            asked.push((q, a));
        };
        for q in FIXED_LOOKUPS {
            ask(q.iter().map(|s| s.to_string()).collect());
        }
        for k in walks {
            ask(vec!["walk".to_string(), k]);
        }
        (an, asked)
    })
}

/// The lookups every [`folded`] render makes besides its walks.
const FIXED_LOOKUPS: &[&[&str]] = &[
    &["context"],
    &["outside"],
    &["called"],
    &["auto_rel"],
    &["defs", "draw"],
    &["defs", "hidden_verbs", "granted_verbs"],
    &["defs", "ui_data", "ui_static_data", "tgui_data"],
];

fn enc<T: serde::Serialize + ?Sized>(v: &T) -> Vec<u8> {
    crate::incr::ser(v).unwrap_or_default()
}

/// The model's answer to one of [`folded`]'s lookups, encoded.
fn answer(tree: &crate::tree::Tree, q: &[String]) -> Vec<u8> {
    let Some(sem) = crate::sem::sem_for(tree) else { return Vec::new() };
    let decls = Decls::get(tree);
    match q.first().map(|s| s.as_str()) {
        Some("context") => {
            let ann = Annotations::shared(tree, &sem, &decls);
            enc(&ReadsEngine::new(&sem, &decls, &ann).closed_shared(tree).context())
        }
        Some("outside") => enc(&super::auto_tracked::writes_outside_setters_of(tree, &sem).digest()),
        Some("called") => {
            let ann = Annotations::shared(tree, &sem, &decls);
            let eng = ReadsEngine::new(&sem, &decls, &ann).closed_shared(tree);
            let outside = super::auto_tracked::writes_outside_setters_of(tree, &sem);
            enc(&super::auto_tracked::called_candidates(tree, &sem, &eng, &outside, &super::auto_tracked::set_calls(tree)))
        }
        Some("auto_rel") => {
            let mut procs: Vec<String> = Vec::new();
            for t in sem.objtree.iter_types() {
                for (name, tp) in &t.get().procs {
                    if tp.value.iter().any(|v| sem.file_of(v.location) == Some(super::auto_tracked::AUTO_REL)) {
                        procs.push(format!("{}::{}", t.get().path, name));
                    }
                }
            }
            procs.sort();
            enc(&procs)
        }
        Some("defs") => {
            let mut rows: Vec<(String, String, String)> = Vec::new();
            for t in sem.objtree.iter_types() {
                for name in &q[1..] {
                    let Some(tp) = t.get().procs.get(name.as_str()) else { continue };
                    for v in tp.value.iter().filter(|v| v.code.has_body()) {
                        rows.push((t.get().path.clone(), name.clone(), sem.file_of(v.location).unwrap_or("").to_string()));
                    }
                }
            }
            rows.sort();
            enc(&rows)
        }
        Some("walk") => enc(&q.get(1).map(|k| crate::sem::walk_cache::proof(k, &sem)).unwrap_or(0)),
        _ => Vec::new(),
    }
}

/// The presentation reactions' reads (Life steps, HUD, sight, canmove): from the text alone, once per tree.
fn reaction_pairs(tree: &crate::tree::Tree) -> std::sync::Arc<BTreeSet<(String, String)>> {
    tree.memo("gen/deps-reaction-pairs", || crate::lints::derived_reads::reaction_read_pairs(tree, &tree.select(&crate::tree::CODE_DM)))
}

/// The same analysis over the walk the lints used before the closed walk replaced it (engine directories opaque, a call followed on the receiver's
/// static type, a global proc followed only through `READS_FROM`). `analyze sem closure` compares the two; no lint reads it.
pub fn analyzed_legacy(tree: &crate::tree::Tree) -> std::sync::Arc<Option<DepsAnalysis>> {
    tree.memo("gen/deps-legacy", || compute(tree, false).0)
}

/// The analysis, and the walk cache keys of the closed walks it read (empty for the legacy walk).
fn compute(tree: &crate::tree::Tree, closed: bool) -> (Option<DepsAnalysis>, Vec<String>) {
    let mut walks: Vec<String> = Vec::new();
    let an = compute_into(tree, closed, &mut walks);
    if !closed {
        walks.clear();
    }
    (an, walks)
}

fn compute_into(tree: &crate::tree::Tree, closed: bool, walks: &mut Vec<String>) -> Option<DepsAnalysis> {
    let started = std::time::Instant::now();
    let trace = hostio::var("ANALYZE_TRACE").is_ok();
    // The presentation reactions' reads come from the text alone: found while the model loads.
    let (reaction_pairs, sem) = std::thread::scope(|s| {
        let pairs = std::thread::Builder::new().stack_size(64 << 20).spawn_scoped(s, || reaction_pairs(tree)).expect("spawn");
        let sem = crate::sem::sem_for(tree);
        (pairs.join().expect("reaction reads"), sem)
    });
    let sem = sem?;
    let decls = Decls::get(tree);
    let ann = Annotations::shared(tree, &sem, &decls);
    let eng = if closed { ReadsEngine::new(&sem, &decls, &ann).closed_shared(tree) } else { ReadsEngine::new(&sem, &decls, &ann).with_opaque(handlers::OPAQUE_DIRS) };
    let t_setup = started.elapsed();
    let c_setup = crate::util::cpu_ms();
    let written: &WriteIndex = sem.write_index();
    let set_calls = super::auto_tracked::set_calls(tree);
    let outside_setters = super::auto_tracked::writes_outside_setters_of(tree, &sem);
    let t_written = started.elapsed();
    let c_written = crate::util::cpu_ms();
    let mut reads: BTreeSet<(String, String)> = BTreeSet::new();
    let mut consumers: BTreeMap<String, Vec<Untracked>> = BTreeMap::new();
    let mut sampled: BTreeMap<String, BTreeSet<(String, u32)>> = BTreeMap::new();
    let mut stat_reads: BTreeSet<String> = BTreeSet::new();
    fn note_stat_reads(set: &ReadSet, into: &mut BTreeSet<String>) {
        for r in &set.reads {
            match r.kind {
                ReadKind::System => {
                    into.insert(r.var.clone());
                }
                ReadKind::Var | ReadKind::Accessor if r.root == "holder" => {
                    into.insert(r.var.clone());
                    for h in &r.hops {
                        into.insert(h.trim_end_matches("[]").to_string());
                    }
                }
                _ => {}
            }
        }
    }
    if let Some(an) = handlers::analyzed(tree) {
        // The first handler of each consumer decides (as `entry().or_insert_with` did); judging each is independent and runs on all cores,
        // the bookkeeping in order.
        let mut firsts: Vec<&handlers::Analyzed> = Vec::new();
        let mut seen: std::collections::HashSet<String> = std::collections::HashSet::new();
        for a in &an.handlers {
            if !a.h.role.reads_covered() || a.h.cap_proc {
                continue;
            }
            let Some(handled) = &a.closed else { continue };
            if closed && a.h.role == crate::sem::hooks::Role::Contribution && !handled.sampled.is_empty() {
                sampled.entry(format!("{}::{}", a.on, a.h.proc)).or_default().extend(handled.sampled.iter().cloned());
            }
            if seen.insert(format!("{}::{}", a.on, a.h.proc)) {
                firsts.push(a);
            }
        }
        let judged: Vec<(Option<ReadSet>, Vec<Untracked>)> = crate::sem::par_map_deep(&firsts, |a| {
            let output = a.h.role == crate::sem::hooks::Role::Output;
            if closed {
                // `handlers::analyzed` keeps the closed walk's set beside the targeted one.
                let handled = a.closed.as_ref().expect("filtered above");
                (None, untracked_of(handled, &eng, written, output))
            } else {
                let set = eng.analyze_handler(&a.on, &a.h.proc, a.h.ctx.type_path());
                let u = untracked_of(&set, &eng, written, output);
                (Some(set), u)
            }
        });
        walks.extend(firsts.iter().map(|a| eng.walk_key_handler(&a.on, &a.h.proc, a.h.ctx.type_path())));
        for (a, (set, untracked)) in firsts.into_iter().zip(judged) {
            let walked = match &set {
                Some(set) => set,
                None => a.closed.as_ref().expect("filtered above"),
            };
            note_reads(walked, &mut reads);
            if matches!(a.h.role, crate::sem::hooks::Role::Contribution | crate::sem::hooks::Role::Condition) {
                note_stat_reads(walked, &mut stat_reads);
            }
            consumers.insert(format!("{}::{}", a.on, a.h.proc), untracked);
        }
    }
    let t_handlers = started.elapsed();
    let c_handlers = crate::util::cpu_ms();
    // A capability's entries() (CAP_ENTRIES) names holder procs too (powered()'s TYPE_PROC_REF(/obj/machinery, power_available)): judged here only,
    // not by sem/reads, so the runtime learns what they cannot see.
    // The walks are the cost and each is independent: the distinct ones run in parallel, their bookkeeping in declaration order.
    {
        let mut work: Vec<(String, crate::sem::hooks::HandlerRef)> = Vec::new();
        let mut queued: BTreeSet<String> = BTreeSet::new();
        for h in crate::sem::hooks::discover_in(&decls, &[crate::sem::decls::CAP_ENTRIES]) {
            if !h.role.reads_covered() || h.cap_proc || h.owner.is_empty() {
                continue;
            }
            let id = format!("{}::{}", h.owner, h.proc);
            if consumers.contains_key(&id) || queued.contains(&id) || sem.proc_ref(&h.owner, &h.proc).is_none() {
                continue;
            }
            queued.insert(id.clone());
            work.push((id, h));
        }
        let walked: Vec<(std::sync::Arc<ReadSet>, Vec<Untracked>)> = crate::sem::par_map_deep(&work, |(_, h)| {
            let set = eng.analyze_handler_shared(&h.owner, &h.proc, h.ctx.type_path());
            let untracked = untracked_of(&set, &eng, &written, h.role == crate::sem::hooks::Role::Output);
            (set, untracked)
        });
        walks.extend(work.iter().map(|(_, h)| eng.walk_key_handler(&h.owner, &h.proc, h.ctx.type_path())));
        for ((id, h), (set, untracked)) in work.into_iter().zip(walked) {
            note_reads(&set, &mut reads);
            if matches!(h.role, crate::sem::hooks::Role::Contribution | crate::sem::hooks::Role::Condition) {
                note_stat_reads(&set, &mut stat_reads);
            }
            consumers.insert(id, untracked);
        }
    }
    // STAT(T, v, FORMULA, formula = PROC_REF(f)): the formula is the stat's one input.
    {
        let mut work: Vec<(String, String)> = Vec::new();
        for m in decls.markers_named("STAT") {
            let Some(owner) = m.args.first() else { continue };
            for arg in &m.args {
                let compact = arg.replace(' ', "");
                let Some(name) = compact.strip_prefix("formula=PROC_REF(").and_then(|r| r.strip_suffix(')')) else { continue };
                if sem.proc_ref(owner, name).is_none() {
                    continue;
                }
                work.push((owner.clone(), name.to_string()));
            }
        }
        let walked: Vec<(std::sync::Arc<ReadSet>, Vec<Untracked>)> = crate::sem::par_map_deep(&work, |(owner, name)| {
            let set = eng.analyze_handler_shared(owner, name, "/datum/act/eval");
            let untracked = untracked_of(&set, &eng, &written, false);
            (set, untracked)
        });
        walks.extend(work.iter().map(|(owner, name)| eng.walk_key_handler(owner, name, "/datum/act/eval")));
        for ((owner, name), (set, untracked)) in work.into_iter().zip(walked) {
            note_reads(&set, &mut reads);
            note_stat_reads(&set, &mut stat_reads);
            if !set.sampled.is_empty() {
                sampled.entry(format!("{}::{}", owner, name)).or_default().extend(set.sampled.iter().cloned());
            }
            consumers.entry(format!("{}::{}", owner, name)).or_insert(untracked);
        }
    }
    // The presentation reactions (Life steps, HUD, sight, canmove) read holder vars too: reactive code the handler roles do not cover.
    {
        for (owner, var) in reaction_pairs.iter() {
            if let Some(declaring) = sem.var_owner(owner, var) {
                reads.insert((declaring, var.clone()));
            }
        }
    }
    let t_stat = started.elapsed();
    let c_stat = crate::util::cpu_ms();
    let mut draws = BTreeSet::new();
    let mut draw_reads: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();
    let mut draw_keys: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();
    let mut draw_hops: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();
    let mut draw_links: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();
    let capability_keys: BTreeSet<String> = ann.capkey_accessors.values().cloned().collect();
    let defines: BTreeSet<String> = decls.defines.iter().cloned().collect();
    let mut draw_work: Vec<(String, String)> = Vec::new();
    for d in crate::sem::procs::proc_defs(&sem, &["draw"]) {
        if d.owner == "/" || handlers::OPAQUE_DIRS.iter().any(|p| d.rel.starts_with(p)) {
            continue;
        }
        let id = format!("{}::draw", d.owner);
        if draws.contains(&id) {
            continue;
        }
        draws.insert(id.clone());
        draw_work.push((d.owner.clone(), id));
    }
    draws.clear();
    // Each draw's closed walk is independent: run them in parallel, then fold the results in the order the definitions came.
    let draw_walked: Vec<(std::sync::Arc<ReadSet>, Vec<Untracked>)> = crate::sem::par_map_deep(&draw_work, |(owner, _)| {
        let set = eng.analyze_shared(owner, "draw");
        let untracked = untracked_of(&set, &eng, &written, true);
        (set, untracked)
    });
    walks.extend(draw_work.iter().map(|(owner, _)| eng.walk_key(owner, "draw")));
    for ((owner, id), (set, untracked)) in draw_work.into_iter().zip(draw_walked) {
        note_reads(&set, &mut reads);
        if !set.sampled.is_empty() {
            sampled.entry(id.clone()).or_default().extend(set.sampled.iter().cloned());
        }
        let keys = draw_reads.entry(owner.clone()).or_default();
        let published = draw_keys.entry(owner.clone()).or_default();
        let hopped = draw_hops.entry(owner.clone()).or_default();
        let linked = draw_links.entry(owner.clone()).or_default();
        for r in &set.reads {
            if r.root == "holder" && r.kind == ReadKind::Var && !r.hops.is_empty() {
                linked.insert(r.hops[0].trim_end_matches("[]").to_string());
            }
            if r.kind == ReadKind::Var && draw_hop_heard(r) {
                hopped.insert(format!("{}.{}", r.hops.join("."), r.var));
            }
            if r.root == "holder" && r.hops.is_empty() && r.kind == ReadKind::Var {
                keys.insert(r.var.clone());
            }
            // A capability's state key redraws its holder already (capability_key_changed -> look_key_changed); any other accessor key is a
            // producer's PUBLISH_CHANGE, which reaches the draw through this table.
            if r.root == "holder" && r.hops.is_empty() && r.kind == ReadKind::Accessor && !capability_keys.contains(&r.var) {
                published.insert(crate::gens::reads::canonical_read_key(&r.kind, &r.var, &capability_keys, &defines));
            }
        }
        consumers.insert(id.clone(), untracked);
        draws.insert(id);
    }
    // The verb outputs (hidden_verbs(), granted_verbs()) refresh on the draw's bit: what each override reads, for the plans.
    let mut verb_work: Vec<(String, String)> = Vec::new();
    {
        let mut seen = BTreeSet::new();
        for d in crate::sem::procs::proc_defs(&sem, &["hidden_verbs", "granted_verbs"]) {
            if d.owner == "/" || handlers::OPAQUE_DIRS.iter().any(|p| d.rel.starts_with(p)) || !seen.insert(format!("{}::{}", d.owner, d.name)) {
                continue;
            }
            verb_work.push((d.owner.clone(), d.name.clone()));
        }
    }
    let verb_walked: Vec<(std::sync::Arc<ReadSet>, Vec<Untracked>)> = crate::sem::par_map_deep(&verb_work, |(owner, name)| {
        let set = eng.analyze_shared(owner, name);
        let untracked = untracked_of(&set, &eng, &written, true);
        (set, untracked)
    });
    walks.extend(verb_work.iter().map(|(owner, name)| eng.walk_key(owner, name)));
    let mut verb_reads: BTreeMap<String, (BTreeSet<String>, bool)> = BTreeMap::new();
    for ((owner, name), (set, untracked)) in verb_work.into_iter().zip(verb_walked) {
        note_reads(&set, &mut reads);
        let mut vars = BTreeSet::new();
        for r in &set.reads {
            if r.root == "holder" && r.kind == ReadKind::Var {
                vars.insert(if r.hops.is_empty() { r.var.clone() } else { r.hops[0].trim_end_matches("[]").to_string() });
            }
        }
        let unresolved = untracked.iter().any(|u| u.what.starts_with('?'));
        verb_reads.insert(format!("{}::{}", owner, name), (vars, unresolved));
    }
    let t_draws = started.elapsed();
    let c_draws = crate::util::cpu_ms();
    // A window host's ui_data(A) is an output whether or not a CAPABILITIES block names an interface() for it (an inherited or implicit window):
    // every var it reads must publish, or the window never hears a write. The reads count here; nothing is added to the consumer table.
    {
        let mut seen_ui = BTreeSet::new();
        for d in crate::sem::procs::proc_defs(&sem, &["ui_data", "ui_static_data", "tgui_data"]) {
            if d.owner == "/" || d.owner == "/datum" || d.rel.starts_with("code/engine/") || !seen_ui.insert(format!("{}::{}", d.owner, d.name)) {
                continue;
            }
            walks.push(eng.walk_key_handler(&d.owner, &d.name, "/datum/act/eval"));
            let set = eng.analyze_handler(&d.owner, &d.name, "/datum/act/eval");
            // The base /datum's own vars (open_tguis, rx, the weakref, ...) are the framework's bookkeeping, reached from a window's data only through
            // a helper such as update_static_data_for_all_viewers(): a host's window data is its own type's vars, never these.
            for r in &set.reads {
                if r.kind == ReadKind::Var && !r.owner.is_empty() && r.owner != "/datum" {
                    reads.insert((r.owner.clone(), r.var.clone()));
                }
                if let ReadKind::Global(g) = &r.kind {
                    reads.insert((g.owner.clone(), g.field.clone()));
                }
            }
        }
    }
    let t_ui = started.elapsed();
    let c_ui = crate::util::cpu_ms();
    let mut leaves = Vec::new();
    let mut named: BTreeSet<(String, String)> = BTreeSet::new();
    for m in decls.markers_named("CAPABILITIES") {
        if let Some(owner) = m.args.first().filter(|o| o.starts_with('/')) {
            for name in marker_named_vars(m) {
                if let Some(declaring) = sem.var_owner(owner, &name) {
                    reads.insert((declaring, name));
                }
            }
        }
        if let Some(owner) = m.args.first().filter(|o| o.starts_with('/')) {
            for name in marker_driven_vars(m) {
                if let Some(declaring) = sem.var_owner(owner, &name) {
                    named.insert((declaring, name));
                }
            }
        }
        for leaf in marker_leaves(m) {
            // A stat's input named by nameof() is read by the stat whatever its class.
            if let Some(declaring) = sem.var_owner(&leaf.owner, &leaf.var) {
                reads.insert((declaring, leaf.var.clone()));
            }
            if eng.classify(&leaf.owner, &leaf.var, &written) == VarClass::Unknown {
                leaves.push(leaf);
            }
        }
    }
    leaves.sort();
    leaves.dedup();
    if trace {
        eprintln!("analyze: gen/deps ({}) {} consumers in {:.1?}", if closed { "closed" } else { "legacy" }, consumers.len(), started.elapsed());
        eprintln!("analyze: gen/deps cpu at: setup {} written {} handlers {} stat {} draws {} ui {} end {}", c_setup, c_written, c_handlers, c_stat, c_draws, c_ui, crate::util::cpu_ms());
        eprintln!("analyze: gen/deps phases: sem+setup {:.1?}, written/set-calls {:.1?}, handler loop {:.1?}, cap entries+stat {:.1?}, draws {:.1?}, ui_data {:.1?}, markers {:.1?}", t_setup, t_written - t_setup, t_handlers - t_written, t_stat - t_handlers, t_draws - t_stat, t_ui - t_draws, started.elapsed() - t_ui);
    }
    let mut candidates: BTreeSet<(String, String)> = reads.iter().filter(|(owner, var)| super::auto_tracked::candidate(&eng, &outside_setters, &set_calls, owner, var)).cloned().collect();
    // A var written through a generated setter stays tracked after its last reader goes (the calls `analyze fix` wrote must keep compiling), and
    // so does a var whose `TRACKED()` line was dropped while nothing walked reads it: the transition set (see `auto_tracked::called_candidates`).
    // A var a CAPABILITIES block names with nameof() is driven by the engine (`gas_level(into = nameof(v))` writes it through its setter at run time, a
    // `toggles()` gate flips it): it needs the setter whether or not a text write exists.
    candidates.extend(named.iter().filter(|(o, v)| super::auto_tracked::named_candidate(&eng, o, v)).cloned());
    candidates.extend(super::auto_tracked::called_candidates(tree, &sem, &eng, &outside_setters, &set_calls));
    // Every var of a lazy owned state (owns_one(lazy = TRUE)) has a setter: a write is always `x_of(A).set_v(...)`, whether or not reactive code reads it yet.
    let lazy = super::declare::lazy_types_of(decls.markers_named("CAPABILITIES"));
    if !lazy.is_empty() {
        for t in sem.objtree.iter_types() {
            let path = if t.get().path.is_empty() { "/".to_string() } else { t.get().path.clone() };
            if !lazy.iter().any(|l| sem.is_subtype(&path, l)) {
                continue;
            }
            for (name, v) in &t.get().vars {
                if v.declaration.is_some() && super::auto_tracked::named_candidate(&eng, &path, name) {
                    candidates.insert((path.clone(), name.clone()));
                }
            }
        }
    }
    Some(DepsAnalysis { consumers, draws, leaves, draw_reads, draw_keys, draw_hops, draw_links, verb_reads, stat_reads, reads, candidates, sampled })
}

struct Deps;

/// Writes `GLOB.<name>` from `rows` (each tab-indented `"key" = value`) through builder procs of at most 300 rows: one GLOBAL_LIST_INIT over thousands
/// of entries is a macro argument DreamMaker cannot parse (the reads table is chunked for the same reason).
fn emit_table(out: &mut GenOut, name: &str, rows: &[String]) {
    let chunks: Vec<&[String]> = rows.chunks(300).collect();
    for (n, chunk) in chunks.iter().enumerate() {
        out.line(format!("/proc/{}_chunk_{}()", name, n));
        out.line("	. = list()");
        for r in chunk.iter() {
            let r = r.trim_start_matches('\t');
            let (key, value) = r.split_once(" = ").unwrap_or((r, "TRUE"));
            out.line(format!("	.[{}] = {}", key, value));
        }
    }
    out.line(format!("/proc/{}_build()", name));
    out.line("	. = list()");
    for n in 0..chunks.len() {
        out.line(format!("	var/list/c{} = {}_chunk_{}()", n, name, n));
        out.line(format!("	for(var/k in c{})", n));
        out.line(format!("		.[k] = c{}[k]", n));
    }
    out.line(format!("GLOBAL_LIST_INIT({}, {}_build())", name, name));
}

/// A published key as DM text: quotes and backslashes escaped, `[` left alone (a define is written `[MOB_KEY_X]` and the compile interpolates it).
fn quote_key(s: &str) -> String {
    format!("\"{}\"", s.replace('\\', "\\\\").replace('"', "\\\""))
}

fn quote(s: &str) -> String {
    // `[` opens an embedded expression in a DM string: a list hop ("parts[].x") is written `\[`.
    format!("\"{}\"", s.replace('\\', "\\\\").replace('"', "\\\"").replace('[', "\\["))
}

impl Generator for Deps {
    fn name(&self) -> &'static str {
        "deps"
    }

    fn stage(&self) -> u8 {
        1
    }

    fn output(&self) -> &'static str {
        "deps.dm"
    }

    fn generate(&self, cx: &GenCx, out: &mut GenOut) {
        let _ = cx.sem();
        let an = analyzed(cx.tree);
        let Some(an) = an.as_ref().as_ref() else {
            out.diag("fluffstation.dme", 1, "the semantic model could not be built; stat and draw dependencies cannot be generated");
            return;
        };
        if hostio::var("AUTO_REPORT").is_ok() {
            let mut hist: BTreeMap<&str, usize> = BTreeMap::new();
            for u in an.consumers.values().flatten() {
                *hist.entry(u.what.as_str()).or_default() += 1;
            }
            let mut rows: Vec<_> = hist.into_iter().collect();
            rows.sort_by(|a, b| b.1.cmp(&a.1).then(a.0.cmp(b.0)));
            for (what, n) in rows {
                eprintln!("untracked-read {:5} {}", n, what);
            }
        }
        out.doc("\"<type>::<proc>\" -> what a stat input, condition, requirement, output or draw reads that nothing publishes: an untracked var");
        out.doc("(\"power_area.x\"), ?<rule> for a read the analysis could not resolve, ?opaque:<type>::<proc> for an engine body it does not enter.");
        out.doc("A stat with such an input recomputes on every read instead of caching (stat_value(), code/engine/stats/recompute.dm).");
        let rows: Vec<String> = an
            .consumers
            .iter()
            .filter(|(_, u)| !u.is_empty())
            .map(|(id, u)| {
                let whats: BTreeSet<&str> = u.iter().map(|x| x.what.as_str()).collect();
                format!("\t{} = list({})", quote(id), whats.iter().map(|w| quote(w)).collect::<Vec<_>>().join(", "))
            })
            .collect();
        emit_table(out, "generated_untracked_reads", &rows);
        out.blank();
        out.doc("\"<type>\" -> vars its declarations name as a stat input (nameof(v) in contributes(), contributes_to() or a when() around one) that");
        out.doc("nothing publishes: a stat that reads one recomputes on every read.");
        let mut by_type: BTreeMap<&str, BTreeSet<&str>> = BTreeMap::new();
        for l in &an.leaves {
            by_type.entry(l.owner.as_str()).or_default().insert(l.var.as_str());
        }
        let rows: Vec<String> = by_type.iter().map(|(t, vs)| format!("\t{} = list({})", quote(t), vs.iter().map(|v| quote(v)).collect::<Vec<_>>().join(", "))).collect();
        emit_table(out, "generated_untracked_leaves", &rows);
        out.blank();
        // The holder vars and hop reads of each draw() are the change graph's plans now (`gen plans`, GLOB.generated_plans).
        out.doc("\"<type>\" -> the published keys its own draw() (and the parent draws it calls) reads through a READS_AS accessor: a PUBLISH_CHANGE of one");
        out.doc("redraws the thing (publish_key_changed(), code/engine/stats/recompute.dm), so a draw needs no hand-written on_change() for a key it reads.");
        let rows: Vec<String> = an
            .draw_keys
            .iter()
            .filter(|(_, ks)| !ks.is_empty())
            .map(|(t, ks)| format!("	{} = list({})", quote(t), ks.iter().map(|k| quote_key(k)).collect::<Vec<_>>().join(", ")))
            .collect();
        emit_table(out, "generated_draw_keys", &rows);
    }
}

pub fn register(reg: &mut Vec<Box<dyn Generator>>) {
    reg.push(Box::new(Deps));
}
