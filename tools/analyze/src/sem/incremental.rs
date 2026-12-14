//! Reusing the semantic results across runs, so a one-file edit does not re-parse the tree.
//!
//! The full model (dreammaker over every included file) takes 7 to 8 s. What the semantic lints
//! derive from it depends on very little of it: the type, var and proc *structure* of the tree,
//! the bodies and declarations of the few procs the analysis actually walked (the **footprint**,
//! recorded by [`Sem`](super::Sem) as it answers), and which var names any body writes. So after a
//! full run this module stores, beside the lints' results:
//!
//! * per included file: its content key, a digest of the structure it contributes (the **shape**:
//!   every var declaration, proc definition and parameter list, no bodies, no line numbers), the
//!   var names its procs write, a digest of what its procs do with name values (the typed lists
//!   reached by name follow from these alone: `field_census::by_name`), and whether it holds a
//!   preprocessor definition;
//! * the footprint, and the set of types with where each is located.
//!
//! A later run reuses the stored results when everything the model could have answered from is
//! unchanged:
//!
//! 1. the environment: `fluffstation.dme`, the declaration text ([`Decls::key`]), every
//!    `#include`d `.dm` the tree does not hold, and every file under `code/__defines/`;
//! 2. the file set; and every file whose content changed is
//! 3. outside the footprint, free of `#define`/`#undef`/`#include` (before and after), and its shape,
//!    written names and name-value digest, read back from a parse of just that file plus the defines, equal the stored
//!    ones, and the set of types it creates neither gains an unknown type nor loses one it was the
//!    location of.
//!
//! Any doubt is a miss, never a stale hit: a changed file the partial parse reads differently
//! (a macro from some other file, an `#ifdef`) simply fails step 3 and the full model runs.

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::sync::{Arc, Mutex};

use serde::{Deserialize, Serialize};

use super::Sem;
use crate::lint::Sink;
use crate::tree::{Hash, Tree, CODE_DM};

const FILE: &str = "sem-cache.bin";

#[derive(Serialize, Deserialize, Default, Clone, PartialEq)]
pub struct FileFacts {
    pub fkey: Hash,
    pub shape: Hash,
    pub writes: Vec<String>,
    /// Digest of what the file's procs do with name values and their own parameters (`field_census::by_name::ProcSummary`): the typed
    /// lists reached by name follow from these alone, so the by-name generators never footprint the bodies.
    pub names: Hash,
    pub directive: bool,
    /// Digest of the comment-stripped, blank-line-free text: equal means the parse is unchanged but for line numbers.
    pub tokens: Hash,
    /// Digest of the file's single-token lines (`/datum/foo`, `foo`): a type header with no body defines a type
    /// and leaves no var or proc entry in the shape, so a change to these lines is treated as a structure change.
    pub bare: Hash,
}

#[derive(Serialize, Deserialize, Default, Clone)]
pub struct Record {
    pub stamp: String,
    pub env: Hash,
    pub files: BTreeMap<String, FileFacts>,
    /// type path -> the file the model located it in. Stored apart (`sem-types.bin`) and read only when a changed
    /// file needs a partial parse.
    #[serde(skip)]
    pub type_loc: BTreeMap<String, String>,
    pub footprint: Vec<String>,
    /// The filter every file's `names` digest was taken through (the typed-list names and the parameters they flow into).
    pub name_filter: super::field_census::by_name::NameFilter,
    pub sinks: BTreeMap<String, Sink>,
    /// Generator name -> (text, diagnostics) of a generator that used the full model.
    pub gens: BTreeMap<String, GenCache>,
}

#[derive(Serialize, Deserialize, Default, Clone)]
pub struct GenCache {
    pub text: String,
    pub diags: Vec<(String, u32, String)>,
}

fn path() -> Option<std::path::PathBuf> {
    let _ = crate::cache::ENGINE_HASH;
    crate::incr::dir().map(|d| d.join(FILE))
}

fn types_path() -> Option<std::path::PathBuf> {
    crate::incr::dir().map(|d| d.join("sem-types.bin"))
}

fn load_types(stamp: &str, env: Hash) -> Option<BTreeMap<String, String>> {
    let (st, e, map): (String, Hash, Vec<(String, String)>) = crate::incr::de(&std::fs::read(types_path()?).ok()?).ok()?;
    (st == stamp && e == env).then(|| map.into_iter().collect())
}

fn save_types(stamp: &str, env: Hash, map: &BTreeMap<String, String>) {
    let Some(p) = types_path() else { return };
    let rows: Vec<(&String, &String)> = map.iter().collect();
    if let Ok(bytes) = crate::incr::ser(&(stamp, env, rows)) {
        let _ = std::fs::write(&p, bytes);
    }
}

fn load() -> Option<Record> {
    let trace = hostio::var("ANALYZE_TRACE").is_ok();
    let Some(stamp) = crate::incr::stamp() else {
        if trace { eprintln!("analyze: sem record: caching is off"); }
        return None;
    };
    let bytes = match std::fs::read(path()?) {
        Ok(b) => b,
        Err(e) => {
            if trace { eprintln!("analyze: sem record: read failed: {}", e); }
            return None;
        }
    };
    let r: Record = match crate::incr::de(&bytes) {
        Ok(r) => r,
        Err(e) => {
            if trace { eprintln!("analyze: sem record: decode failed: {}", e); }
            return None;
        }
    };
    if r.stamp != stamp {
        if trace { eprintln!("analyze: sem record: stamp differs ({} vs {})", r.stamp, stamp); }
        return None;
    }
    Some(r)
}

fn save(r: &Record) {
    let Some(p) = path() else { return };
    if let Some(dir) = p.parent() {
        let _ = std::fs::create_dir_all(dir);
    }
    if let Ok(bytes) = crate::incr::ser(r) {
        let tmp = p.with_extension(format!("tmp{}", std::process::id()));
        if std::fs::write(&tmp, &bytes).is_ok() {
            let _ = std::fs::rename(&tmp, &p);
        } else {
            let _ = std::fs::remove_file(&tmp);
        }
    }
}

fn h128(bytes: &[u8]) -> Hash {
    u128::from_le_bytes(blake3::hash(bytes).as_bytes()[..16].try_into().unwrap())
}

/// A digest of the lines that may declare a type with no body (see [`FileFacts::bare`]).
pub(crate) fn bare_hash(tree: &Tree, rel: &str) -> Hash {
    const STATEMENTS: &[&str] = &["return", "break", "continue", "else", "do", "sleep", "goto", "try", "catch", "finally", "spawn", "set", "new", "null"];
    let mut lines: Vec<String> = Vec::new();
    let code: String = match tree.get(rel) {
        Some(f) => f.code().text.clone(),
        None => crate::strip::code_only(&text_of(tree, rel)),
    };
    for line in code.lines() {
        let t = line.trim_end();
        let body = t.trim_start();
        if body.is_empty() || !body.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'/') {
            continue;
        }
        if !body.starts_with('/') && STATEMENTS.contains(&body) {
            continue;
        }
        lines.push(t.to_string());
    }
    lines.sort();
    h128(lines.join("
").as_bytes())
}

/// The text of an included file, from the tree or (a file no lint selected) from disk.
pub(crate) fn text_of(tree: &Tree, rel: &str) -> String {
    match tree.get(rel) {
        Some(f) => f.text().to_string(),
        None => tree.read_extra(rel).map(|t| t.as_ref().clone()).unwrap_or_default(),
    }
}

/// Digest of the text with comments removed, trailing space trimmed and blank lines dropped.
pub(crate) fn token_hash(tree: &Tree, rel: &str) -> Hash {
    let stripped = super::decls::strip_comments_keep_strings(&text_of(tree, rel));
    let mut out = String::with_capacity(stripped.len());
    for l in stripped.lines() {
        let t = l.trim_end();
        if !t.trim().is_empty() {
            out.push_str(t);
            out.push('\n');
        }
    }
    h128(out.as_bytes())
}

pub(crate) fn has_directive(text: &str) -> bool {
    crate::pat!(r"(?m)^[ \t]*#[ \t]*(?:define|undef|include)\b").is_match(text)
}

/// The `.dm` files `fluffstation.dme` includes, repo-relative.
fn included(tree: &Tree) -> Option<(Vec<String>, Hash)> {
    let text = std::fs::read_to_string(tree.root.join("fluffstation.dme")).ok()?;
    let mut out = Vec::new();
    for line in text.lines() {
        if let Some(rest) = line.strip_prefix("#include \"") {
            if let Some(p) = rest.strip_suffix('"') {
                let p = p.replace('\\', "/");
                if p.ends_with(".dm") {
                    out.push(p);
                }
            }
        }
    }
    Some((out, h128(text.as_bytes())))
}

/// The environment key and the content hash of every included `.dm` (whether or not the tree holds
/// it, so the key does not depend on which lints this run selected).
pub(crate) fn environment(tree: &Tree) -> Option<(Hash, BTreeMap<String, Hash>)> {
    let (inc, dme) = included(tree)?;
    let decls = super::decls::Decls::get(tree);
    let mut files = BTreeMap::new();
    for rel in inc {
        let h = match tree.get(&rel) {
            Some(f) => f.hash,
            None => h128(&std::fs::read(tree.root.join(&rel)).unwrap_or_default()),
        };
        files.insert(rel, h);
    }
    let defines: Vec<(&str, Hash)> = tree.select(&CODE_DM).iter().filter(|f| crate::scopes::is_defines(&f.rel)).map(|f| (f.rel.as_str(), f.hash)).collect();
    if hostio::var("ANALYZE_TRACE").is_ok() {
        eprintln!("analyze: sem env parts: dme {:x} decls {:x} defines {:x}", dme, decls.key, crate::incr::ctx_key(&defines));
    }
    let env = crate::incr::ctx_key(&(dme, decls.key, defines));
    Some((env, files))
}

/// Per-file facts read off a model: shape digests, written names, and the types each file locates.
pub(crate) struct Collected {
    pub(crate) shape: HashMap<String, Vec<String>>,
    pub(crate) writes: HashMap<String, BTreeSet<String>>,
    /// File -> its procs' by-name summaries, one line each, sorted.
    pub(crate) names: HashMap<String, Vec<String>>,
    pub(crate) types: HashMap<String, BTreeSet<String>>,
}

fn collect(sem: &Sem, filter: &NameFilter) -> Collected {
    collect_in(sem, None, filter)
}

/// [`collect`] for the files in `only` (the rest come out empty).
fn collect_files(sem: &Sem, only: &HashSet<String>, filter: &NameFilter) -> Collected {
    collect_in(sem, Some(only), filter)
}

use super::field_census::by_name::NameFilter;

/// `filter`: the name filter each file's `names` digest is taken through.
fn collect_in(sem: &Sem, only: Option<&HashSet<String>>, filter: &NameFilter) -> Collected {
    // `file_of`, restricted to `only` when given: what lies outside is not collected.
    let file_of = |loc: dreammaker::Location| -> Option<&str> { sem.file_of(loc).filter(|f| only.is_none_or(|o| o.contains(*f))) };
    let mut c = Collected { shape: HashMap::new(), writes: HashMap::new(), names: HashMap::new(), types: HashMap::new() };
    let mut procs: Vec<(dreammaker::objtree::ProcRef, &str)> = Vec::new();
    let root = sem.objtree.root();
    let builtin = |n: &str| root.get_proc(n).is_some_and(|p| p.is_builtin());
    for ty in sem.objtree.iter_types() {
        let t = ty.get();
        let path = if t.path.is_empty() { "/".to_string() } else { t.path.clone() };
        if let Some(f) = file_of(t.location) {
            c.types.entry(f.to_string()).or_default().insert(path.clone());
        }
        for (name, v) in &t.vars {
            // Whether a list var's value here is a fresh list: the by-name writer refuses null by it (`by_name::NameFacts::refuses_null`).
            if filter.lists.contains(name) {
                let loc = if v.value.location.is_builtins() { v.declaration.as_ref().map(|d| d.location) } else { Some(v.value.location) };
                if let Some(f) = loc.and_then(|l| file_of(l)) {
                    let fresh = super::field_census::by_name::fresh_value(&v.value, &builtin);
                    c.shape.entry(f.to_string()).or_default().push(format!("LV|{}|{}|{}", path, name, fresh));
                }
            }
            if let Some(d) = &v.declaration {
                if let Some(f) = file_of(d.location) {
                    let mut e = format!("V|{}|{}|{:?}|{}", path, name, d.var_type.flags, d.var_type.type_path.join("/"));
                    if name == "parent_type" {
                        e.push_str(&format!("|{:?}", v.value.constant));
                    }
                    c.shape.entry(f.to_string()).or_default().push(e);
                }
            } else if name == "parent_type" {
                if let Some(f) = file_of(v.value.location) {
                    c.shape.entry(f.to_string()).or_default().push(format!("PT|{}|{:?}", path, v.value.constant));
                }
            }
        }
        for (name, tp) in &t.procs {
            if let Some(d) = &tp.declaration {
                if let Some(f) = file_of(d.location) {
                    c.shape.entry(f.to_string()).or_default().push(format!("D|{}|{}|{:?}", path, name, d.kind));
                }
            }
            for v in &tp.value {
                if let Some(f) = file_of(v.location) {
                    let params: Vec<String> = v.parameters.iter().map(|p| format!("{}:{:?}:{}", p.name, p.var_type.flags, p.var_type.type_path.join("/"))).collect();
                    c.shape.entry(f.to_string()).or_default().push(format!("P|{}|{}|{}|{}", path, name, params.join(","), v.code.has_body()));
                }
            }
        }
        for p in ty.iter_self_procs() {
            if p.is_builtin() {
                continue;
            }
            if let Some(f) = file_of(p.get().location) {
                procs.push((p, f));
            }
        }
    }
    // The bodies of every proc, walked on plain threads (this runs under a memo init).
    let sets: Vec<HashSet<String>> = super::par_map(&procs, |(p, _)| super::reads::proc_writes(*p));
    for ((_, f), w) in procs.iter().zip(sets) {
        if !w.is_empty() {
            c.writes.entry(f.to_string()).or_default().extend(w);
        }
    }
    let summaries: Vec<Option<String>> = super::par_map(&procs, |(p, f)| {
        if super::field_census::by_name::boundary_file(f) {
            return None;
        }
        filter.line(&p.ty().get().path, &super::field_census::by_name::summarize(p.name(), p.ty().get().path.is_empty(), p.get(), &builtin))
    });
    for ((_, f), line) in procs.iter().zip(summaries) {
        if let Some(line) = line {
            c.names.entry(f.to_string()).or_default().push(line);
        }
    }
    for v in c.names.values_mut() {
        v.sort();
    }
    for v in c.shape.values_mut() {
        v.sort();
    }
    c
}

pub(crate) fn shape_hash(entries: Option<&Vec<String>>) -> Hash {
    match entries {
        Some(v) => h128(v.join("\n").as_bytes()),
        None => 0,
    }
}

/// Is `rec` still the answer for this tree? Updates the stored content keys when it is.
fn miss(why: u32) -> Option<Record> {
    if hostio::var("ANALYZE_TRACE").is_ok() {
        eprintln!("analyze: sem record miss (reason {})", why);
    }
    None
}

fn validate(tree: &Tree) -> Option<Record> {
    let Some(mut rec) = load() else { return miss(0) };
    let (env, now) = environment(tree)?;
    if rec.env != env {
        return miss(1);
    }
    if rec.files.len() != now.len() || !rec.files.keys().eq(now.keys()) {
        return miss(2);
    }
    let changed: Vec<String> = now.iter().filter(|(rel, k)| rec.files[*rel].fkey != **k).map(|(rel, _)| rel.clone()).collect();
    if changed.is_empty() {
        return Some(rec);
    }
    let footprint: std::collections::HashSet<&str> = rec.footprint.iter().map(|s| s.as_str()).collect();
    for rel in &changed {
        if footprint.contains(rel.as_str()) || crate::scopes::is_defines(&rel) || rec.files[rel].directive {
            return miss(3);
        }
    }
    // A change that leaves the comment-stripped text alone (a comment, blank lines) cannot change what the
    // model derives from a file outside the footprint: no parse.
    let changed_tokens: Vec<(String, Hash)> = changed.iter().map(|rel| (rel.clone(), token_hash(tree, rel))).collect();
    let all_same = changed_tokens.iter().all(|(rel, t)| *t == rec.files[rel].tokens);
    if all_same {
        // Nothing to learn and nothing worth a 1 MB write: the next run finds the same changed files the same way
        // (a token hash each, no parse).
        for rel in &changed {
            rec.files.get_mut(rel)?.fkey = now[rel];
        }
        return Some(rec);
    }
    let changed: Vec<String> = changed_tokens.iter().filter(|(rel, t)| *t != rec.files[rel].tokens).map(|(rel, _)| rel.clone()).collect();
    let same_tokens: Vec<String> = changed_tokens.iter().filter(|(rel, t)| *t == rec.files[rel].tokens).map(|(rel, _)| rel.clone()).collect();
    for rel in &changed {
        if bare_hash(tree, rel) != rec.files[rel].bare {
            return miss(9);
        }
        if has_directive(&text_of(tree, rel)) {
            return miss(4);
        }
    }
    let Some(type_loc) = load_types(&rec.stamp, rec.env) else { return miss(10) };
    rec.type_loc = type_loc;
    let sem = Sem::build_partial(&tree.root, tree, &changed).ok()?;
    let got = collect(&sem, &rec.name_filter);
    for rel in &changed {
        let old = &rec.files[rel];
        if shape_hash(got.shape.get(rel)) != old.shape {
            return miss(5);
        }
        let w: Vec<String> = got.writes.get(rel).map(|s| s.iter().cloned().collect()).unwrap_or_default();
        if w != old.writes {
            return miss(6);
        }
        if shape_hash(got.names.get(rel)) != old.names {
            return miss(11);
        }
        let made = got.types.get(rel).cloned().unwrap_or_default();
        if hostio::var("ANALYZE_TRACE").is_ok() {
            eprintln!("analyze: sem partial {}: {} types made", rel, made.len());
        }
        if made.iter().any(|t| !rec.type_loc.contains_key(t)) {
            return miss(7);
        }
        if rec.type_loc.iter().any(|(t, loc)| loc == rel && !made.contains(t)) {
            return miss(8);
        }
    }
    for rel in changed.iter().chain(same_tokens.iter()) {
        let f = rec.files.get_mut(rel)?;
        f.fkey = now[rel];
        f.tokens = token_hash(tree, rel);
    }
    save(&rec);
    Some(rec)
}

/// The stored record when it is valid for this tree (memoized per run).
pub fn lookup(tree: &Tree) -> Option<Arc<Record>> {
    let r = tree.memo("sem/record", || validate(tree).map(Arc::new));
    r.as_ref().clone()
}

type Pending = Mutex<Option<Record>>;

fn pending(tree: &Tree) -> Arc<Pending> {
    tree.memo("sem/pending", || Mutex::new(None))
}

/// After a full analysis: the facts of every included file, to be completed by [`store`]. When the
/// stored record describes exactly this tree already (another consumer of the model ran first) its
/// results are kept and the footprint is widened by what this run consulted.
/// Off for `analyze gen`: the record's footprint is every file the walks reached, nearly the whole tree, so after an edit it is never
/// valid there; the parsed model and the walks are kept by `model_store` and `walk_cache` instead. The lints (`analyze check`) keep it.
static CAPTURE_OFF: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// Whether this is an `analyze gen` run (the lints' facts are not needed).
pub fn gen_mode() -> bool {
    CAPTURE_OFF.load(std::sync::atomic::Ordering::Relaxed)
}

pub fn disable_capture() {
    CAPTURE_OFF.store(true, std::sync::atomic::Ordering::Relaxed);
}

pub fn capture(tree: &Tree, sem: &Sem, footprint: Vec<String>) {
    if CAPTURE_OFF.load(std::sync::atomic::Ordering::Relaxed) {
        return;
    }
    let _g = RECORD_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    capture_unlocked(tree, sem, footprint);
}

/// Generators render in parallel (`gen::run_stage`): one capture (load, compare, collect, save) at a time, so two consumers of the model
/// never build competing records and lose each other's entries.
static RECORD_LOCK: Mutex<()> = Mutex::new(());

/// [`capture`] then [`store_gen`], as one step against other captures.
pub fn capture_and_store_gen(tree: &Tree, sem: &Sem, footprint: Vec<String>, name: &str, g: GenCache) {
    if CAPTURE_OFF.load(std::sync::atomic::Ordering::Relaxed) {
        return;
    }
    let _g = RECORD_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    capture_unlocked(tree, sem, footprint);
    store_gen(tree, name, g);
}

fn capture_unlocked(tree: &Tree, sem: &Sem, footprint: Vec<String>) {
    let Some((env, now)) = environment(tree) else { return };
    let Some(stamp) = crate::incr::stamp() else { return };
    let same = |r: &Record| r.env == env && r.files.len() == now.len() && r.files.iter().all(|(k, f)| now.get(k) == Some(&f.fkey));
    if let Some(mut rec) = load().filter(|r| same(r)) {
        let mut fp: BTreeSet<String> = rec.footprint.iter().cloned().collect();
        fp.extend(footprint);
        rec.footprint = fp.into_iter().collect();
        *pending(tree).lock().unwrap() = Some(rec);
        return;
    }
    // A record of the same environment keeps the facts of every file whose content is unchanged (each is a function of the file in
    // that environment): only the edited files are collected again, not the whole model.
    let previous = load().filter(|r| r.env == env && r.stamp == stamp);
    // Each file's `names` digest went through the record's filter: a new filter (a typed list declared, or a name now flowing into
    // another parameter) collects every file again.
    let filter = sem.name_facts().filter.clone();
    let previous = previous.filter(|r| r.name_filter == filter);
    let changed: Option<HashSet<String>> = previous.as_ref().map(|r| {
        now.iter().filter(|(rel, k)| r.files.get(*rel).map(|f| f.fkey) != Some(**k)).map(|(rel, _)| rel.clone()).collect()
    });
    let col = match &changed {
        Some(c) => collect_files(sem, c, &filter),
        None => collect(sem, &filter),
    };
    let mut files = BTreeMap::new();
    for (rel, fkey) in now {
        if let (Some(prev), Some(c)) = (&previous, &changed) {
            if !c.contains(&rel) {
                if let Some(f) = prev.files.get(&rel) {
                    files.insert(rel.clone(), f.clone());
                    continue;
                }
            }
        }
        files.insert(
            rel.clone(),
            FileFacts {
                fkey,
                shape: shape_hash(col.shape.get(&rel)),
                writes: col.writes.get(&rel).map(|s| { let mut v: Vec<String> = s.iter().cloned().collect(); v.sort(); v }).unwrap_or_default(),
                names: shape_hash(col.names.get(&rel)),
                directive: has_directive(&text_of(tree, &rel)),
                bare: bare_hash(tree, &rel),
                tokens: token_hash(tree, &rel),
            },
        );
    }
    // SEM_RECORD_VERIFY=1: collect the whole model as well and require the same facts.
    if changed.is_some() && hostio::var_os("SEM_RECORD_VERIFY").is_some() {
        let full = collect(sem, &filter);
        let bad: Vec<&String> = files
            .iter()
            .filter(|(rel, f)| f.shape != shape_hash(full.shape.get(*rel)) || f.names != shape_hash(full.names.get(*rel)) || { let mut a = f.writes.clone(); a.sort(); let mut b: Vec<String> = full.writes.get(*rel).map(|s| s.iter().cloned().collect()).unwrap_or_default(); b.sort(); a != b })
            .map(|(rel, _)| rel)
            .collect();
        eprintln!("analyze: sem record verify: {} file(s) differ{}", bad.len(), bad.first().map(|r| format!(" (first {r})")).unwrap_or_default());
        assert!(bad.is_empty(), "sem record: reused facts differ from a full collection");
    }
    let type_loc: BTreeMap<String, String> = sem.type_loc.iter().map(|(k, v)| (k.clone(), v.clone())).collect();
    save_types(&stamp, env, &type_loc);
    *pending(tree).lock().unwrap() = Some(Record { stamp, env, files, type_loc: BTreeMap::new(), footprint, name_filter: filter, sinks: BTreeMap::new(), gens: BTreeMap::new() });
}

/// The stored output of a generator that used the full model, when the record is valid.
pub fn cached_gen(tree: &Tree, name: &str) -> Option<GenCache> {
    lookup(tree)?.gens.get(name).cloned()
}

/// Records a generator's output (after [`capture`] ran for the model it used).
pub fn store_gen(tree: &Tree, name: &str, g: GenCache) {
    let p = pending(tree);
    let mut guard = p.lock().unwrap();
    if let Some(rec) = guard.as_mut() {
        rec.gens.insert(name.to_string(), g);
        save(rec);
    }
}

/// Records a lint's semantic result next to the facts captured by the run that computed it.
pub fn store(tree: &Tree, lint: &str, sink: &Sink) {
    let p = pending(tree);
    let mut g = p.lock().unwrap();
    if let Some(rec) = g.as_mut() {
        rec.sinks.insert(lint.to_string(), sink.clone());
        save(rec);
    }
}

/// Run state for `crate::host::reset_run_state`.
pub(crate) fn reset() {
    CAPTURE_OFF.store(false, std::sync::atomic::Ordering::Relaxed);
}
