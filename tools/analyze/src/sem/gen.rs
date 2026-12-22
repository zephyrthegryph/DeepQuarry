//! The generator API: how the other engines write their generated DM.
//!
//! A generator is a query on the semantic layer whose answer is a DM file under
//! `code/engine/_generated/`. E1 (the table builder), E3 (stats), E4 (actions: `ACTION()` to
//! `/datum/act/x`, `act_x()` and the notice) and E6 write theirs the same way E5 writes `reads`
//! and `system_accessors`: one file in `src/gens/<name>.rs` (found by `build.rs`, no registry to
//! edit) that implements [`Generator`].
//!
//! ```text
//! analyze gen [NAME...]            write every (or the named) generated file
//! analyze gen --check [NAME...]    fail when a file is stale or not #included in fluffstation.dme
//! ```
//!
//! A generator asks a [`GenCx`] for what it needs and writes lines into a [`GenOut`]:
//!
//! * `cx.markers("STAT")`: the declaration markers of a family, with arguments split and lines kept;
//! * `cx.keys()`: the declared stat, source, stage, capability and op ids;
//! * `cx.sem()`: the full semantic model (type, proc and var resolution) when the generator needs
//!   structure; a generator that does not call it costs no parse;
//! * `cx.text_program()`: the cheap text scanner's type and var table;
//! * `cx.handlers()`: the procs declarations name as handlers, with their hook form and context;
//! * `out.diag(rel, line, msg)`: a finding in the engine's diagnostics format (`gen/<name>`), the
//!   same `file:line: [rule] message -- hint` the lints print; any diagnostic fails the run.
//!
//! Output is deterministic (sorted by the generator) and ends in a newline; `--check` compares
//! bytes, so a generator must never write a timestamp or an absolute path.

use std::path::{Path, PathBuf};
use std::sync::Arc;

use crate::frontend::Program;
use crate::tree::Tree;

use super::decls::{Decls, Marker};
use super::hooks::HandlerRef;
use super::keys::KeyIndex;
use super::SemHandle;

pub const OUT_DIR: &str = "code/engine/_generated";

/// The directories whose files .dme compiles only in a test build (`#if defined(UNIT_TESTS) || defined(SPACEMAN_DMM)`
/// in code/tests/_tests.dm and code/tests/unit_tests/_unit_tests.dm).
pub const TEST_ONLY_DIRS: &[&str] = &["code/tests/", "code/tests/unit_tests/"];

/// Under [`TEST_ONLY_DIRS`] but not test-only: the benchmark scenarios. The generators have always treated them as ordinary
/// declarations (their lines unguarded, their reads analysed), so a `-DBENCHMARK` build gets the same generated code wherever the
/// files sit; moving them under `code/tests/` must not change what a generator writes for them.
pub const NOT_TEST_ONLY: &[&str] = &["code/tests/benchmarks/"];

/// The guard a generator wraps test-only declarations in.
pub const TEST_GUARD: &str = "#if defined(UNIT_TESTS) || defined(SPACEMAN_DMM)";

/// Whether a source file is compiled only in a test build, so whatever a generator writes for it must sit inside [`TEST_GUARD`].
pub fn test_only(rel: &str) -> bool {
    TEST_ONLY_DIRS.iter().any(|d| rel.starts_with(d)) && !NOT_TEST_ONLY.iter().any(|d| rel.starts_with(d))
}

/// The type a top-level definition line names: `/datum/x` of `/datum/x`, `/datum/x/var/y = 1`, `/datum/x/proc/f()` or `/datum/x/f()`.
fn defined_type(line: &str) -> Option<&str> {
    if !line.starts_with('/') || line.starts_with("//") {
        return None;
    }
    let end = line.find(|c: char| !(c.is_ascii_alphanumeric() || c == '_' || c == '/')).unwrap_or(line.len());
    let mut path = line[..end].trim_end_matches('/');
    for kw in ["/var/", "/proc/", "/verb/"] {
        if let Some(i) = path.find(kw) {
            path = &path[..i];
        }
    }
    if line[end..].trim_start().starts_with('(') {
        path = path.rsplit_once('/').map(|(a, _)| a).unwrap_or(path);
    }
    (path.len() > 1).then_some(path)
}

/// The types only test-only files ([`test_only`]) define: a generated line that names one outside [`TEST_GUARD`] breaks the production build.
pub fn test_only_types(tree: &Tree) -> std::collections::BTreeSet<String> {
    // Asked by several generators: once per tree.
    (*tree.memo("gen/test-only-types", || test_only_types_uncached(tree))).clone()
}

/// The guard of what only a benchmark build compiles (`code/tests/benchmarks/`, [`NOT_TEST_ONLY`]; that build also defines the test defines).
pub const BENCH_GUARD: &str = "#if defined(BENCHMARK) && defined(UNIT_TESTS)";

/// Whether a source file is compiled only in a benchmark build.
pub fn bench_only(rel: &str) -> bool {
    NOT_TEST_ONLY.iter().any(|d| rel.starts_with(d))
}

/// The types only benchmark files ([`bench_only`]) define: a generated line that names one as a value outside [`BENCH_GUARD`] breaks every
/// other build. (A generated definition on such a type, as other generators write, creates the type instead and needs no guard.)
pub fn bench_only_types(tree: &Tree) -> std::collections::BTreeSet<String> {
    (*tree.memo("gen/bench-only-types", || types_only_in(tree, bench_only))).clone()
}

fn test_only_types_uncached(tree: &Tree) -> std::collections::BTreeSet<String> {
    types_only_in(tree, test_only)
}

/// The types that only files `only(rel)` define.
fn types_only_in(tree: &Tree, only: fn(&str) -> bool) -> std::collections::BTreeSet<String> {
    let mut test = std::collections::BTreeSet::new();
    let mut prod = std::collections::HashSet::new();
    let files: Vec<&crate::tree::SourceFile> = tree.files.iter().filter(|f| f.rel.ends_with(".dm") && !f.rel.starts_with(OUT_DIR) && !f.rel.starts_with("code/_generated/")).collect();
    // Per file, cached by content: the types its lines define. A warm run reads no file for this.
    let defined: Vec<Vec<String>> = crate::incr::facts("gen-defined-types", &files, |f| {
        let mut v: Vec<String> = f.text().lines().filter_map(defined_type).map(|t| t.to_string()).collect();
        v.sort();
        v.dedup();
        v
    });
    for (f, types) in files.iter().zip(defined) {
        let is_test = only(&f.rel);
        for t in types {
            if is_test {
                test.insert(t);
            } else {
                prod.insert(t);
            }
        }
    }
    test.retain(|t| !prod.contains(t));
    test
}

/// Per line of `text` (index 0 is line 1): whether it sits in a test-build branch of a preprocessor conditional, an `#if` / `#elif` that
/// names `UNIT_TESTS` (not negated) before its `#else`. The model parses the test build, so a declaration there (a test-only global in a
/// production file, a generated test-only ACTION's variables) exists in the model but not in a production compile.
pub fn test_guarded_lines(text: &str) -> Vec<bool> {
    // One entry per open conditional: whether its current branch is a test branch.
    let mut stack: Vec<bool> = Vec::new();
    let test_branch = |t: &str| t.contains("UNIT_TESTS") && !t.contains("!defined(UNIT_TESTS)") && !t.starts_with("#ifndef");
    text.lines()
        .map(|line| {
            let t = line.trim_start();
            if t.starts_with("#if") {
                stack.push(test_branch(t));
                return stack.iter().any(|g| *g);
            }
            if t.starts_with("#elif") {
                if let Some(top) = stack.last_mut() {
                    *top = test_branch(t);
                }
                return stack.iter().any(|g| *g);
            }
            if t.starts_with("#else") {
                if let Some(top) = stack.last_mut() {
                    *top = false;
                }
                return stack.iter().any(|g| *g);
            }
            if t.starts_with("#endif") {
                stack.pop();
                return stack.iter().any(|g| *g);
            }
            stack.iter().any(|g| *g)
        })
        .collect()
}

/// The lines (1-based) of generated `text` that name a test-only type outside a [`TEST_GUARD`] block, with the type.
pub fn test_type_leaks(text: &str, test_types: &std::collections::BTreeSet<String>) -> Vec<(u32, String)> {
    // Generated make() signatures include analyzer-only type contracts in comments.
    let text = super::decls::strip_comments_keep_strings(text);
    let mut leaks = Vec::new();
    let mut guards: Vec<bool> = Vec::new();
    for (i, line) in text.lines().enumerate() {
        let t = line.trim();
        if t.starts_with("#if") {
            guards.push(t.contains("UNIT_TESTS"));
            continue;
        }
        if t.starts_with("#endif") {
            guards.pop();
            continue;
        }
        if t.starts_with("//") || guards.iter().any(|g| *g) {
            continue;
        }
        let b = line.as_bytes();
        let mut j = 0;
        let mut in_text = false;
        while j < b.len() {
            let word = |c: u8| c.is_ascii_alphanumeric() || c == b'_';
            // A text ("/obj/x::f", a reads-table key) names no type the compiler resolves.
            if b[j] == b'"' && (j == 0 || b[j - 1] != b'\\') {
                in_text = !in_text;
                j += 1;
                continue;
            }
            if in_text {
                j += 1;
                continue;
            }
            if b[j] == b'/' && (j == 0 || !(word(b[j - 1]) || b[j - 1] == b'/' || b[j - 1] == b'.')) {
                let mut k = j;
                while k < b.len() && (word(b[k]) || b[k] == b'/') {
                    k += 1;
                }
                let tok = &line[j..k];
                let mut p = tok.trim_end_matches('/');
                loop {
                    if test_types.contains(p) {
                        leaks.push((i as u32 + 1, p.to_string()));
                        break;
                    }
                    match p.rsplit_once('/') {
                        Some((a, _)) if !a.is_empty() => p = a,
                        _ => break,
                    }
                }
                j = k;
            } else {
                j += 1;
            }
        }
    }
    leaks
}

/// The placeholder path of a file-only generator that wrote nothing but has findings to report.
const UI_NO_FILE: &str = "tgui/packages/tgui/interfaces/generated";

/// The template `system_accessors` uses to name a system's singleton: `{system}` is the SYSTEM_ACCESSOR's first argument.
pub const SYSTEM_INSTANCE: &str = "GLOB.{system}_service";

/// The types a system name may live at (`/datum/world_service/<x>`, `/datum/system/<x>`).
pub fn system_types(system: &str) -> Vec<String> {
    vec![format!("/datum/world_service/{}", system), format!("/datum/system/{}", system)]
}

/// The vars a system declares: `(some candidate type exists, its vars)`. Reads only the files that name the
/// system's type, not the whole tree.
pub fn system_vars(tree: &Tree, system: &str) -> (bool, std::collections::HashSet<String>) {
    // A pure function of the tree and the system name, asked once per accessor: one answer per system.
    type Answers = std::sync::Mutex<std::collections::HashMap<String, (bool, std::collections::HashSet<String>)>>;
    let answers: Arc<Answers> = tree.memo("sem/system_vars", || Answers::default());
    if let Some(known) = answers.lock().unwrap().get(system) {
        return known.clone();
    }
    let computed = system_vars_uncached(tree, system);
    answers.lock().unwrap().insert(system.to_string(), computed.clone());
    computed
}

fn system_vars_uncached(tree: &Tree, system: &str) -> (bool, std::collections::HashSet<String>) {
    let types = system_types(system);
    // Which files mention `/datum/world_service/<system>` or `/datum/system/<system>` (as a substring of the
    // comment-stripped text, like `contains`): per-file facts, read once per content change.
    let mentions: Arc<Vec<(String, Vec<(u8, String)>)>> = tree.memo("sem/system_mentions", || {
        let all = tree.select(&crate::tree::CODE_DM);
        let facts: Vec<Vec<(u8, String)>> = crate::incr::facts("system-type-mentions", &all, |f| {
            let text = &f.code().text;
            let mut out: Vec<(u8, String)> = Vec::new();
            for (k, prefix) in ["/datum/world_service/", "/datum/system/"].iter().enumerate() {
                let mut from = 0;
                while let Some(i) = text[from..].find(prefix) {
                    let start = from + i + prefix.len();
                    let run: String = text[start..].chars().take_while(|c| c.is_alphanumeric() || *c == '_').collect();
                    out.push((k as u8, run));
                    from = start;
                }
            }
            out.sort();
            out.dedup();
            out
        });
        all.iter().zip(facts).map(|(f, m)| (f.rel.clone(), m)).collect()
    });
    let plain = !system.is_empty() && system.chars().all(|c| c.is_alphanumeric() || c == '_');
    let files: Vec<&crate::tree::SourceFile> = if plain {
        mentions.iter().filter(|(_, m)| m.iter().any(|(_, run)| run.starts_with(system))).filter_map(|(rel, _)| tree.get(rel)).collect()
    } else {
        tree.select(&crate::tree::CODE_DM).into_iter().filter(|f| types.iter().any(|t| f.code().text.contains(t.as_str()))).collect()
    };
    let table = crate::dm::dx::type_vars_in(tree, &files);
    let mut vars = std::collections::HashSet::new();
    let mut known = false;
    for t in &types {
        if let Some(v) = table.get(t) {
            known = true;
            vars.extend(v.iter().cloned());
        } else if files.iter().any(|f| f.code().text.lines().any(|l| l.trim_end() == t.as_str())) {
            known = true;
        }
    }
    (known, vars)
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct GenDiag {
    pub rel: String,
    pub line: u32,
    pub msg: String,
}

#[derive(Default)]
pub struct GenOut {
    body: String,
    pub diags: Vec<GenDiag>,
}

impl GenOut {
    pub fn line(&mut self, s: impl AsRef<str>) {
        self.body.push_str(s.as_ref());
        self.body.push('\n');
    }

    pub fn blank(&mut self) {
        self.body.push('\n');
    }

    /// A `///` doc line.
    pub fn doc(&mut self, s: impl AsRef<str>) {
        self.line(format!("/// {}", s.as_ref()));
    }

    pub fn diag(&mut self, rel: &str, line: u32, msg: impl Into<String>) {
        self.diags.push(GenDiag { rel: rel.to_string(), line, msg: msg.into() });
    }

    pub fn text(&self) -> &str {
        &self.body
    }
}

/// What a generator can ask for.
pub struct GenCx<'a> {
    pub tree: &'a Tree,
    pub root: &'a Path,
    decls: Arc<Decls>,
    /// The full model, once a generator asked for it (its output is then cached with the semantic record).
    used_sem: std::sync::Mutex<Option<SemHandle>>,
    /// The generator this context renders, which answers its lookups ([`GenCx::ask`]).
    gen: Option<&'a dyn Generator>,
    /// The lookups asked through [`GenCx::ask`] and their encoded answers, in order.
    asked: std::sync::Mutex<Vec<(Vec<String>, Vec<u8>)>>,
}

impl<'a> GenCx<'a> {
    pub fn new(tree: &'a Tree, root: &'a Path) -> GenCx<'a> {
        GenCx { tree, root, decls: Decls::get(tree), used_sem: std::sync::Mutex::new(None), gen: None, asked: std::sync::Mutex::new(Vec::new()) }
    }

    /// A context for rendering `g`, whose [`Generator::lookup`] answers [`GenCx::ask`].
    pub fn for_gen(tree: &'a Tree, root: &'a Path, g: &'a dyn Generator) -> GenCx<'a> {
        GenCx { gen: Some(g), ..GenCx::new(tree, root) }
    }

    /// A lookup the generator answers ([`Generator::lookup`]: a question to the model), recorded: a generator with [`Generator::fold_inputs`]
    /// is held on a later run while every lookup it made answers the same. Which lookups a render asks must follow from its fold inputs.
    pub fn ask<A: serde::de::DeserializeOwned + Default>(&self, q: &[String]) -> A {
        let bytes = match self.gen {
            Some(g) => g.lookup(self, q),
            None => Vec::new(),
        };
        let a = crate::incr::de(&bytes).unwrap_or_default();
        self.asked.lock().unwrap().push((q.to_vec(), bytes));
        a
    }

    pub fn decls(&self) -> &Decls {
        &self.decls
    }

    pub fn markers<'b>(&'b self, name: &'b str) -> impl Iterator<Item = &'b Marker> + 'b {
        self.decls.markers_named(name)
    }

    pub fn keys(&self) -> KeyIndex {
        KeyIndex::build(&self.decls)
    }

    pub fn sem(&self) -> Option<SemHandle> {
        let s = super::sem_for(self.tree);
        if let Some(h) = &s {
            *self.used_sem.lock().unwrap() = Some(h.clone());
        }
        s
    }

    pub fn text_program(&self) -> Arc<Program> {
        // The same memoized program `Cx::program(Text)` hands lints.
        self.tree.memo("program/text", || {
            use crate::frontend::{Frontend, TextFrontend};
            TextFrontend.analyze(&self.tree.root, self.tree).unwrap_or_default()
        })
    }

    pub fn handlers(&self) -> Vec<HandlerRef> {
        super::hooks::discover(&self.decls)
    }
}

pub trait Generator: Send + Sync {
    /// 0 for a generator that reads only declarations and file text; 1 for one that reads other generators' output or builds the
    /// full model (`reads`, `derived_reads`). `analyze gen` runs stage 0 to a fixed point first and stage 1 on the settled
    /// files, so the model is parsed once against its final inputs instead of once per pass.
    fn stage(&self) -> u8 {
        0
    }

    /// The name `analyze gen NAME` takes (and the `[gen/NAME]` tag on its diagnostics).
    fn name(&self) -> &'static str;
    /// The file written, relative to `code/engine/_generated/`; empty for a generator that writes only `files()`.
    fn output(&self) -> &'static str;
    fn generate(&self, cx: &GenCx, out: &mut GenOut);
    /// Files written outside `code/engine/_generated/` (TypeScript types): `(path relative to the repo root, text)`. They are compared byte
    /// for byte like the DM file and are not `#include`d, so the check does not look for them in `fluffstation.dme`. Findings go to `out`.
    fn files(&self, _cx: &GenCx, _out: &mut GenOut) -> Vec<(String, String)> {
        Vec::new()
    }
    /// For a generator whose output is a fold of per-file facts, declarations and model lookups: everything it reads, digested
    /// ([`crate::incr::FoldInputs`]). Its rendered files and findings are then kept under that digest ([`crate::incr::fold`]), and a run
    /// whose inputs digest the same renders nothing. None (the default): rendered every run.
    fn fold_inputs(&self, _cx: &GenCx) -> Option<crate::incr::FoldInputs> {
        None
    }
    /// The answer to one lookup the generator asks through [`GenCx::ask`], encoded with [`crate::incr::ser`]: asked while rendering, and
    /// again on a later run whose fold inputs are unchanged, to decide whether the held render still stands.
    fn lookup(&self, _cx: &GenCx, _q: &[String]) -> Vec<u8> {
        Vec::new()
    }
}

/// What [`render_folded`] keeps of a generator's run: the DM file and its findings, the other files and theirs.
#[derive(Clone, serde::Serialize, serde::Deserialize)]
struct Folded {
    text: String,
    diags: Vec<(String, u32, String)>,
    files: Vec<(String, String)>,
    file_diags: Vec<(String, u32, String)>,
}

fn diag_rows(d: &[GenDiag]) -> Vec<(String, u32, String)> {
    d.iter().map(|d| (d.rel.clone(), d.line, d.msg.clone())).collect()
}

fn diags_of(rows: Vec<(String, u32, String)>) -> Vec<GenDiag> {
    rows.into_iter().map(|(rel, line, msg)| GenDiag { rel, line, msg }).collect()
}

/// A generator's [`render`] and [`Generator::files`], from the fold store when it names its inputs ([`Generator::fold_inputs`]).
fn render_folded(g: &dyn Generator, cx: &GenCx) -> ((String, Vec<GenDiag>), Vec<(String, String)>, GenOut) {
    let plain = || {
        let r = render_with(g, cx, false);
        let mut file_out = GenOut::default();
        let files = g.files(cx, &mut file_out);
        (r, files, file_out)
    };
    let Some(inputs) = g.fold_inputs(cx) else { return plain() };
    let f = crate::incr::fold(
        g.name(),
        &inputs,
        |q: &Vec<String>| g.lookup(cx, q),
        || {
            cx.asked.lock().unwrap().clear();
            let ((text, diags), files, file_out) = plain();
            let asked = std::mem::take(&mut *cx.asked.lock().unwrap());
            (Folded { text, diags: diag_rows(&diags), files, file_diags: diag_rows(&file_out.diags) }, asked)
        },
    );
    let file_out = GenOut { body: String::new(), diags: diags_of(f.file_diags) };
    ((f.text, diags_of(f.diags)), f.files, file_out)
}

pub fn registry() -> Vec<Box<dyn Generator>> {
    let mut v: Vec<Box<dyn Generator>> = Vec::new();
    crate::gens::register(&mut v);
    v
}

/// The file text a generator produces, header included.
pub fn render(g: &dyn Generator, cx: &GenCx) -> (String, Vec<GenDiag>) {
    render_with(g, cx, g.fold_inputs(cx).is_none())
}

/// [`render`], with the semantic record's stored output (`record`) or without it. A fold renders without it: a render the record
/// served would ask none of the lookups the fold keeps, and the fold already keeps the output.
fn render_with(g: &dyn Generator, cx: &GenCx, record: bool) -> (String, Vec<GenDiag>) {
    let mut out = GenOut::default();
    // A generator that needed the full model: reuse its stored output while the semantic record is valid.
    if let Some(c) = record.then(|| super::incremental::cached_gen(cx.tree, g.name())).flatten() {
        if hostio::var("ANALYZE_TRACE").is_ok() {
            eprintln!("analyze: gen {} served from the semantic record", g.name());
        }
        out.body = c.text;
        out.diags = c.diags.into_iter().map(|(rel, line, msg)| GenDiag { rel, line, msg }).collect();
    } else {
        g.generate(cx, &mut out);
        let used = cx.used_sem.lock().unwrap().take();
        if hostio::var("ANALYZE_TRACE").is_ok() {
            eprintln!("analyze: gen {} generated (full model used: {})", g.name(), used.is_some());
        }
        if let Some(sem) = used.filter(|_| record && !super::incremental::gen_mode()) {
            super::incremental::capture_and_store_gen(
                cx.tree,
                &sem,
                sem.footprint(),
                g.name(),
                super::incremental::GenCache { text: out.body.clone(), diags: out.diags.iter().map(|d| (d.rel.clone(), d.line, d.msg.clone())).collect() },
            );
        }
    }
    let mut text = format!(
        "// GENERATED by tools/analyze: `analyze gen {}`. Do not edit by hand; edit the declarations it reads.\n// Written to code/engine/_generated/{}; not committed: every build regenerates it (`analyze gen`).\n\n",
        g.name(),
        g.output()
    );
    text.push_str(out.text());
    if !text.ends_with('\n') {
        text.push('\n');
    }
    (text, out.diags)
}

#[derive(Debug, PartialEq, Eq)]
pub enum State {
    Written,
    Fresh,
    Stale,
    NotIncluded,
}

pub struct GenResult {
    pub name: &'static str,
    pub path: PathBuf,
    pub state: State,
    pub diags: Vec<GenDiag>,
}

fn norm(s: &str) -> String {
    s.replace("\r\n", "\n")
}

/// Runs the named generators (all when empty). With `check`, nothing is written.
pub fn run(root: &Path, tree: &Tree, names: &[String], check: bool) -> Vec<GenResult> {
    run_stage(root, tree, names, check, None)
}

/// [`run`] limited to the generators of one [`Generator::stage`] (all stages when None).
pub fn run_stage(root: &Path, tree: &Tree, names: &[String], check: bool, stage: Option<u8>) -> Vec<GenResult> {
    commit_stage(root, render_stage(root, tree, names, stage), check)
}

/// What one stage's generators rendered, not yet compared with the files on disk or written ([`commit_stage`]). Rendering reads only
/// the tree, so a stage can be rendered beside another one and committed only if the other one left the tree as it was.
pub struct StageRender {
    gens: Vec<Box<dyn Generator>>,
    rendered: Vec<((String, Vec<GenDiag>), Vec<(String, String)>, GenOut)>,
    dme: String,
    test_types: std::collections::BTreeSet<String>,
}

/// Renders the generators of `stage` (all of them for None) on `tree`.
pub fn render_stage(root: &Path, tree: &Tree, names: &[String], stage: Option<u8>) -> StageRender {
    let trace = hostio::var("ANALYZE_TRACE").is_ok();
    let began = std::time::Instant::now();
    // Reading and stripping every file up front pays only when most of them are read: a cold run. A run with a stored model reads the
    // few files whose cached facts changed.
    if hostio::var_os("ANALYZE_PREWARM").is_some() || !super::model_store::stored(root) {
        tree.prewarm_dm();
    }
    let dme = std::fs::read_to_string(root.join("fluffstation.dme")).unwrap_or_default();
    let test_types = test_only_types(tree);
    if trace {
        eprintln!("analyze: gen test-only types {} ms (cumulative {} ms)", began.elapsed().as_millis(), began.elapsed().as_millis());
    }
    let gens: Vec<Box<dyn Generator>> = registry()
        .into_iter()
        .filter(|g| names.is_empty() || names.iter().any(|n| n == g.name()))
        .filter(|g| !stage.is_some_and(|st| st != g.stage()))
        .collect();
    // The generators of one stage read the same tree and none reads another's output from it (that is what the stages are for), so they
    // render at once, each with its own context: the ones that need only declarations finish while the model parses. Their results are
    // written and reported in registry order, as a sequential pass did.
    let timings = std::sync::Mutex::new(Vec::new());
    let rendered: Vec<((String, Vec<GenDiag>), Vec<(String, String)>, GenOut)> = std::thread::scope(|s| {
        let handles: Vec<_> = gens
            .iter()
            .map(|g| {
                std::thread::Builder::new()
                    .name(format!("gen-{}", g.name()))
                    .stack_size(256 << 20)
                    .spawn_scoped(s, || {
                        let c0 = crate::util::thread_cpu_ms();
                        let cx = GenCx::for_gen(tree, root, g.as_ref());
                        let step = std::time::Instant::now();
                        let (r, files, file_out) = render_folded(g.as_ref(), &cx);
                        if trace {
                            eprintln!("analyze: gen {}: render and files() {} ms (cumulative {} ms, cpu {} ms)", g.name(), step.elapsed().as_millis(), began.elapsed().as_millis(), crate::util::cpu_ms());
                        }
                        timings.lock().unwrap().push((step.elapsed(), g.name()));
                        if crate::util::cpu_accounting() {
                            crate::util::cpu_account(format!("gen {} (own thread)", g.name()), crate::util::thread_cpu_ms().saturating_sub(c0));
                        }
                        (r, files, file_out)
                    })
                    .expect("spawn a generator thread")
            })
            .collect();
        handles.into_iter().map(|h| h.join().expect("a generator thread panicked")).collect()
    });
    if began.elapsed().as_secs() > 0 {
        let mut timings = timings.into_inner().unwrap();
        timings.sort_unstable_by_key(|row| std::cmp::Reverse(*row));
        let top = timings.iter().take(3).map(|(duration, name)| format!("{name} {:.2}s", duration.as_secs_f64())).collect::<Vec<_>>();
        let label = stage.map(|n| n.to_string()).unwrap_or_else(|| "all".to_string());
        println!("gen: stage {label} render {:.2}s, longest overlapping renders including shared model waits: {}", began.elapsed().as_secs_f64(), top.join(", "));
    }
    StageRender { gens, rendered, dme, test_types }
}

/// Compares a stage's rendered files with the files on disk and writes the ones that differ (none with `check`).
pub fn commit_stage(root: &Path, stage: StageRender, check: bool) -> Vec<GenResult> {
    let StageRender { gens, rendered, dme, test_types } = stage;
    let mut out = Vec::new();
    for (g, ((text, diags), files, file_out)) in gens.iter().zip(rendered) {
        let mut diags = diags;
        diags.extend(file_out.diags);
        for (rel, file_text) in files {
            let file_path = root.join(&rel);
            let current = std::fs::read_to_string(&file_path).map(|t| norm(&t));
            let fresh = current.as_ref().map(|c| c == &file_text).unwrap_or(false);
            let mut state = if fresh { State::Fresh } else { State::Stale };
            if !check && !fresh {
                if let Some(dir) = file_path.parent() {
                    let _ = std::fs::create_dir_all(dir);
                }
                if std::fs::write(&file_path, &file_text).is_ok() {
                    state = State::Written;
                }
            }
            out.push(GenResult { name: g.name(), path: file_path, state, diags: Vec::new() });
        }
        if g.output().is_empty() {
            if let Some(first) = out.iter_mut().rev().find(|r| r.name == g.name()) {
                first.diags = diags;
            } else if !diags.is_empty() {
                out.push(GenResult { name: g.name(), path: root.join(UI_NO_FILE), state: State::Fresh, diags });
            }
            continue;
        }
        let path = root.join(OUT_DIR).join(g.output());
        let current = std::fs::read_to_string(&path).map(|t| norm(&t));
        let fresh = current.as_ref().map(|c| c == &text).unwrap_or(false);
        let mut state = if fresh { State::Fresh } else { State::Stale };
        if !check && !fresh {
            if let Some(dir) = path.parent() {
                let _ = std::fs::create_dir_all(dir);
            }
            if std::fs::write(&path, &text).is_ok() {
                state = State::Written;
            }
        }
        // The file only counts when the build compiles it.
        let include = format!("{}\\{}", OUT_DIR.replace('/', "\\"), g.output());
        if dme.contains("#include") && !dme.replace('/', "\\").contains(&include) && matches!(state, State::Fresh | State::Written) {
            state = State::NotIncluded;
        }
        // A test-only type outside the guard compiles in a test build and breaks the production one (`build.sh dm`).
        let rel = format!("{}/{}", OUT_DIR, g.output());
        let mut diags = diags;
        for (line, ty) in test_type_leaks(&text, &test_types) {
            diags.push(GenDiag { rel: rel.clone(), line, msg: format!("{} is defined only in test-only files; emit it inside `{}` (see sem::gen::test_only)", ty, TEST_GUARD) });
        }
        out.push(GenResult { name: g.name(), path, state, diags });
    }
    out
}

/// Prints results; returns whether everything is clean.
pub fn report(results: &[GenResult]) -> bool {
    let mut ok = true;
    for r in results {
        for d in &r.diags {
            println!("{}:{}: [gen/{}] {}", d.rel, d.line, r.name, d.msg);
            ok = false;
        }
        match r.state {
            State::Written => println!("wrote {}", r.path.display()),
            State::Fresh => println!("fresh {}", r.path.display()),
            State::Stale => {
                println!("{}:1: [gen/{}] stale -- run `analyze gen {}` (every build.sh target that compiles DM does; the file is not committed)", r.path.display(), r.name, r.name);
                ok = false;
            }
            State::NotIncluded => {
                println!("fluffstation.dme:1: [gen/{}] {} is generated but not #included -- add it to fluffstation.dme", r.name, r.path.display());
                ok = false;
            }
        }
    }
    ok
}


#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn unit_test_files_are_test_only() {
        assert!(test_only("code/tests/engine/fixtures.dm"));
        assert!(test_only("code/tests/unit_tests/clothing_tests.dm"));
        assert!(!test_only("code/content/items/items.dm"));
        // the benchmark scenarios sit under code/tests/ but generate as ordinary code
        assert!(!test_only("code/tests/benchmarks/dx_refresh.dm"));
        assert!(test_only("code/tests/unit_tests/x.dm"));
    }

    #[test]
    fn test_guarded_lines_follow_the_test_branch() {
        let text = "a\n#if defined(UNIT_TESTS) || defined(SPACEMAN_DMM)\nb\n#else\nc\n#endif\nd\n#if !defined(UNIT_TESTS)\ne\n#endif\n#ifdef X\n#if defined(UNIT_TESTS)\nf\n#endif\ng\n#endif\n";
        let g = test_guarded_lines(text);
        let at = |needle: &str| g[text.lines().position(|l| l == needle).unwrap()];
        assert!(!at("a") && at("b") && !at("c") && !at("d") && !at("e") && at("f") && !at("g"), "{:?}", g);
    }

    #[test]
    fn a_test_only_type_outside_the_guard_is_a_leak() {
        let tree = Tree::from_files(vec![
            crate::tree::SourceFile::from_text("code/tests/unit_tests/a.dm", "/datum/probe\n\tvar/x\n/datum/probe/proc/f()\n/obj/shared\n"),
            crate::tree::SourceFile::from_text("code/game/b.dm", "/obj/shared\n"),
        ]);
        let types = test_only_types(&tree);
        assert!(types.contains("/datum/probe") && !types.contains("/obj/shared"), "{:?}", types);
        let text = "/datum/probe/declared_entries(list/into)\n\tinto += \"/datum/probe::f\"\n/obj/shared/x()\n#if defined(UNIT_TESTS) || defined(SPACEMAN_DMM)\n/datum/probe/declared_entries()\n#endif\n";
        assert_eq!(test_type_leaks(text, &types), vec![(1, "/datum/probe".to_string())]);
        assert_eq!(test_type_leaks("/proc/make(x /*: /datum/probe */)\n\treturn /datum/probe", &types), vec![(2, "/datum/probe".to_string())]);
    }
}
