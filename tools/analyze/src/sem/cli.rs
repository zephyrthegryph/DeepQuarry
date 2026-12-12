//! `analyze sem ...`: ad-hoc queries on the semantic layer.

use std::path::Path;
use std::process::ExitCode;
use std::time::Instant;

use crate::run::{Engine, Options};

use super::decls::Decls;
use super::reads::{Annotations, ReadKind, ReadsEngine};

/// Engine-internal directories the reads walk does not enter (dispatchers that read `vars[]` by design).
pub const DEFAULT_OPAQUE: &[&str] = &["code/library/sys/", "code/datums/om/", "code/library/ui/tgui/", "code/library/capabilities/", "code/library/reactions/", "code/library/ownership/", "code/engine/", "code/__defines/verdigris/"];

pub fn run(args: &[String], root: &Path) -> ExitCode {
    let sub = args.first().map(|s| s.as_str()).unwrap_or("help");
    let o = Options { root: root.to_path_buf(), lints: vec!["sem/keys".to_string()], ..Default::default() };
    let engine = match Engine::new(crate::run::registry(), o) {
        Ok(e) => e,
        Err(e) => {
            eprintln!("analyze: {}", e);
            return ExitCode::from(2);
        }
    };
    let t = Instant::now();
    let Some(sem) = super::sem_for(&engine.tree) else { return ExitCode::from(2) };
    eprintln!("sem build: {:.2?}, {} parse errors", t.elapsed(), sem.errors.len());
    for e in sem.errors.iter().take(20) {
        eprintln!("  {}", e);
    }
    let t = Instant::now();
    let decls = Decls::get(&engine.tree);
    eprintln!("decls: {:.2?} ({} markers)", t.elapsed(), decls.markers.len());
    let ann = Annotations::get(&sem, &decls);
    let eng = ReadsEngine::new(&sem, &decls, &ann).with_opaque(DEFAULT_OPAQUE);
    match sub {
        "reads" => {
            let (Some(ty), Some(name)) = (args.get(1), args.get(2)) else {
                eprintln!("usage: analyze sem reads /type proc");
                return ExitCode::from(2);
            };
            debug_proc(&sem, ty, name);
            let t = Instant::now();
            // The closed walk (what the generated reads come from): engine bodies, virtual calls and global state are followed.
            let set = if args.iter().any(|a| a == "--open") { eng.analyze(ty, name) } else { ReadsEngine::new(&sem, &decls, &ann).closed().analyze(ty, name) };
            eprintln!("analysis: {:.2?}", t.elapsed());
            // Each read with the first line the walk found it on (`ReadSet::sites`): where a draw's dependency comes from.
            for r in &set.reads {
                let site = set.sites.get(r).map(|(rel, line)| format!("{rel}:{line}")).unwrap_or_default();
                match &r.kind {
                    ReadKind::Global(g) => println!("{}\tGlobal\t{}.{}\t{}\t{site}", r.key(), g.chain.display(), g.field, g.owner),
                    _ => println!("{}\t{:?}\t{}\t{site}", r.key(), r.kind, r.owner),
                }
            }
            for d in &set.diags {
                println!("DIAG {} {}:{} {}", d.rule, d.rel, d.line, d.msg);
            }
            ExitCode::SUCCESS
        }
        "clothing-dump" => {
            // One JSON object per line: every wearable type and its resolved (inherited) art vars. tools/clothing_channels reads this.
            const ROOTS: [&str; 3] = ["/obj/item/clothing", "/obj/item/storage/belt", "/obj/item/storage/backpack"];
            const VARS: [&str; 8] = ["icon", "icon_state", "item_state", "worn_state", "icon_override", "item_icons", "sprite_sheets", "item_state_slots"];
            for t in sem.objtree.iter_types() {
                if !ROOTS.iter().any(|r| t.path == *r || t.path.starts_with(&format!("{r}/"))) {
                    continue;
                }
                let mut vars = serde_json::Map::new();
                for name in VARS {
                    let Some(v) = t.get_value(name) else { continue };
                    let text = match (&v.constant, &v.expression) {
                        (Some(c), _) => format!("{c:?}"),
                        (None, Some(e)) => format!("{e:?}"),
                        (None, None) => continue,
                    };
                    vars.insert(name.to_string(), serde_json::Value::String(text));
                }
                println!("{}", serde_json::json!({"path": t.path, "vars": vars}));
            }
            ExitCode::SUCCESS
        }
        "closure" => super::closure::run(&engine.tree, root, args.iter().any(|a| a == "--write")),
        "fields" => super::field_census::run(&sem, root, &args[1..]),
        // The typed-locations sidecar (typed_fields.md section 7b): `--out FILE` writes it, `--with-tests` judges the test code too (for
        // the test image), `--why FILE` writes each unproven location with the first thing that keeps it unproven.
        "typed-locations" => {
            let t = std::time::Instant::now();
            let with_tests = args.iter().any(|a| a == "--with-tests");
            let side = super::field_census::typed_locations(&sem, with_tests);
            let counts: Vec<String> = side.counts.iter().map(|(k, ok, all)| format!("{k} {ok} of {all}")).collect();
            eprintln!("typed-locations: {} strict passes in {:.1?}; proven {}", side.passes, t.elapsed(), counts.join(", "));
            match args.iter().position(|a| a == "--out").and_then(|i| args.get(i + 1)) {
                Some(out) => {
                    if let Err(e) = std::fs::write(out, &side.text) {
                        eprintln!("typed-locations: cannot write {out}: {e}");
                        return ExitCode::FAILURE;
                    }
                    eprintln!("typed-locations: written to {out}");
                }
                None => print!("{}", side.text),
            }
            if let Some(out) = args.iter().position(|a| a == "--why").and_then(|i| args.get(i + 1)) {
                if let Err(e) = std::fs::write(out, &side.why) {
                    eprintln!("typed-locations: cannot write {out}: {e}");
                    return ExitCode::FAILURE;
                }
            }
            ExitCode::SUCCESS
        }
        // `annotate-returns [--apply]`: an `as` return where every definition's returns are proven of one kind (`field_census::annotate_returns`).
        "annotate-returns" => super::field_census::annotate_returns(&sem, root, &args[1..]),
        "annotate-as" => super::field_as::run(&sem, root, &args[1..]),
        "annotate-kinds" => super::field_as::run_kinds(&sem, root, &args[1..]),
        "annotate-schema" => super::field_annotation::convert_run(&sem, root, &args[1..]),
        "oracle" => {
            let cfg_path = root.join("tools/analyze/oracle/spike.toml");
            let cfg = std::fs::read_to_string(&cfg_path).map(|t| super::oracle::SpikeConfig::parse(&t)).unwrap_or_default();
            let all = args.iter().any(|a| a == "--all");
            let mut entries = super::oracle::entries(&sem);
            entries.extend(super::oracle::generated_entries(root));
            let rows = super::oracle::evaluate(&sem, &eng, &entries, &cfg.tokens);
            let mut shown = 0;
            let mut bad = 0;
            for r in &rows {
                let pinned = cfg.handlers.iter().any(|(t, k, v)| t == &r.ty && k == r.kind.label() && v == &r.var);
                if !all && !pinned {
                    continue;
                }
                shown += 1;
                if r.needs_annotation() {
                    bad += 1;
                }
                println!(
                    "{:<8} {:<62} {}{} declared={} generated={} tokens=[{}] missing=[{}] unresolved={}",
                    r.kind.label(),
                    r.ty,
                    if r.var.is_empty() { String::new() } else { format!("{} ", r.var) },
                    format!("procs={:?}", r.procs),
                    r.declared.len(),
                    r.generated.len(),
                    r.tokens.iter().cloned().collect::<Vec<_>>().join(","),
                    r.missing.iter().cloned().collect::<Vec<_>>().join(","),
                    r.unresolved
                );
            }
            let mut helpers: std::collections::BTreeSet<String> = std::collections::BTreeSet::new();
            let mut with_globals = 0;
            for r in &rows {
                if cfg.handlers.iter().any(|(t, k, v)| t == &r.ty && k == r.kind.label() && v == &r.var) || all {
                    if !r.unannotated.is_empty() {
                        with_globals += 1;
                    }
                    helpers.extend(r.unannotated.iter().cloned());
                }
            }
            println!("{} handlers, {} miss a hand-written read ({} entries in tree)", shown, bad, entries.len());
            println!("{} of them call {} distinct global procs without READS_FROM: {}", with_globals, helpers.len(), helpers.iter().cloned().collect::<Vec<_>>().join(", "));
            ExitCode::SUCCESS
        }
        _ => {
            println!("analyze sem reads /type proc | analyze sem oracle [--all] | analyze sem closure [--write] | analyze sem clothing-dump");
            ExitCode::SUCCESS
        }
    }
}

pub fn debug_proc(sem: &super::Sem, ty: &str, name: &str) {
    match sem.proc_ref(ty, name) {
        None => eprintln!("no proc {} {} (type known: {})", ty, name, sem.ty(ty).is_some()),
        Some(p) => {
            let b = sem.proc_body(p);
            eprintln!("proc {}::{} at {}:{} builtin={} code={}", b.owner, b.name, b.file, b.line, b.builtin, b.code.map(|c| c.len() as i64).unwrap_or(-1));
        }
    }
}

/// What `analyze gen` remembers of its last converged run: the analyzer, a digest of every file the generators can read, and the
/// content digest of every file it wrote or found fresh. While all three still hold, a run has nothing to do.
#[derive(serde::Serialize, serde::Deserialize, Default)]
struct GenState {
    engine: String,
    key: u128,
    outputs: Vec<(String, u128)>,
}

fn gen_state_path() -> Option<std::path::PathBuf> {
    crate::incr::dir().map(|d| d.join("gen-state.bin"))
}

/// A digest of everything a generator reads: the content of every file in the tree, and `fluffstation.dme`.
fn gen_input_key(tree: &crate::tree::Tree, root: &Path) -> u128 {
    let mut h = blake3::Hasher::new();
    for f in &tree.files {
        h.update(f.rel.as_bytes());
        h.update(&f.hash.to_le_bytes());
    }
    h.update(&std::fs::read(root.join("fluffstation.dme")).unwrap_or_default());
    hash_scope_inputs(&mut h, root);
    u128::from_le_bytes(h.finalize().as_bytes()[..16].try_into().unwrap())
}

/// The part of `tools/ci/lint_scopes.toml` a generator reads (`auto_tracked`'s lists). It is not a `.dm` file, so the tree walk does not
/// see it; without it in the key, a run after an edit of those lists restored or skipped as if nothing had changed.
fn hash_scope_inputs(h: &mut blake3::Hasher, root: &Path) {
    for item in crate::gens::auto_tracked::scope_inputs(root) {
        h.update(&(item.len() as u64).to_le_bytes());
        h.update(item.as_bytes());
    }
}

/// Like [`gen_input_key`] but blind to the generated files themselves, so it is the same before and after they are written: the key of
/// the shared store (`GEN_STORE`).
fn gen_store_key(tree: &crate::tree::Tree, root: &Path) -> u128 {
    let mut h = blake3::Hasher::new();
    h.update(engine_stamp().as_bytes());
    for f in &tree.files {
        if f.rel.starts_with("code/engine/_generated/") || f.rel.starts_with("code/_generated/") {
            continue;
        }
        h.update(f.rel.as_bytes());
        h.update(&f.hash.to_le_bytes());
    }
    h.update(&std::fs::read(root.join("fluffstation.dme")).unwrap_or_default());
    hash_scope_inputs(&mut h, root);
    u128::from_le_bytes(h.finalize().as_bytes()[..16].try_into().unwrap())
}

/// The shared store of generated outputs, keyed by the content of everything the generators read: a worktree that meets inputs another
/// worktree already generated (a new worktree of the same commit, a merge of one lane whose lane-ready run generated the same tree)
/// copies the files instead of generating them. `GEN_STORE` moves it (default E:/fluff-cache/gen-store on Windows when E: exists, else
/// ~/.cache/fluff/gen-store; `off` disables it). An entry is a directory of the generated files by repo-relative path and a `manifest` of
/// their digests, written under a temporary name and renamed into place; the newest `GEN_STORE_KEEP` entries are kept.
fn gen_store_dir() -> Option<std::path::PathBuf> {
    match hostio::var("GEN_STORE") {
        Ok(v) if v == "off" || v == "0" => return None,
        Ok(v) if !v.is_empty() => return Some(std::path::PathBuf::from(v)),
        _ => {}
    }
    if cfg!(windows) && Path::new("E:/").exists() {
        return Some(std::path::PathBuf::from("E:/fluff-cache/gen-store"));
    }
    hostio::var_os("HOME").or_else(|| hostio::var_os("USERPROFILE")).map(|h| std::path::PathBuf::from(h).join(".cache").join("fluff").join("gen-store"))
}

const GEN_STORE_KEEP: usize = 40;
static GEN_STORE_SEQ: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);

/// Restores the stored outputs for `key` into the tree; the paths written, or None (no entry, a damaged one, or nothing to restore).
fn gen_store_restore(key: u128, root: &Path) -> Option<Vec<std::path::PathBuf>> {
    let dir = gen_store_dir()?.join(format!("{:032x}", key));
    let manifest = std::fs::read_to_string(dir.join("manifest")).ok()?;
    let mut rows: Vec<(String, u128)> = Vec::new();
    for line in manifest.lines() {
        let (rel, d) = line.split_once('\t')?;
        rows.push((rel.to_string(), u128::from_str_radix(d, 16).ok()?));
    }
    if rows.is_empty() {
        return None;
    }
    // Verify every file before writing any: a damaged entry restores nothing.
    for (rel, d) in &rows {
        if file_digest(&dir.join("files").join(rel)) != Some(*d) {
            return None;
        }
    }
    let mut out = Vec::new();
    for (rel, d) in &rows {
        let dest = root.join(rel);
        if file_digest(&dest) != Some(*d) {
            if let Some(parent) = dest.parent() {
                std::fs::create_dir_all(parent).ok()?;
            }
            std::fs::copy(dir.join("files").join(rel), &dest).ok()?;
        }
        out.push(dest);
    }
    // Touch the entry so pruning keeps what is in use.
    let _ = std::fs::write(dir.join("used"), b"");
    Some(out)
}

fn gen_store_put(key: u128, root: &Path, results: &[super::gen::GenResult]) {
    let Some(base) = gen_store_dir() else { return };
    let dir = base.join(format!("{:032x}", key));
    if dir.join("manifest").exists() {
        return;
    }
    let tmp = base.join(format!(".tmp{}-{}-{:032x}", std::process::id(), GEN_STORE_SEQ.fetch_add(1, std::sync::atomic::Ordering::Relaxed), key));
    let _ = std::fs::remove_dir_all(&tmp);
    let mut manifest = String::new();
    for r in results {
        if r.path.ends_with("tgui/packages/tgui/interfaces/generated") {
            continue;
        }
        let Ok(rel) = r.path.strip_prefix(root) else { return };
        let Some(d) = file_digest(&r.path) else { return };
        let rel_s = rel.to_string_lossy().replace('\\', "/");
        let dest = tmp.join("files").join(&rel_s);
        if let Some(parent) = dest.parent() {
            if std::fs::create_dir_all(parent).is_err() {
                return;
            }
        }
        if std::fs::copy(&r.path, &dest).is_err() {
            let _ = std::fs::remove_dir_all(&tmp);
            return;
        }
        manifest.push_str(&format!("{}\t{:032x}\n", rel_s, d));
    }
    if manifest.is_empty() || std::fs::write(tmp.join("manifest"), manifest).is_err() || std::fs::rename(&tmp, &dir).is_err() {
        let _ = std::fs::remove_dir_all(&tmp);
        return;
    }
    // Prune the oldest entries.
    if let Ok(rd) = std::fs::read_dir(&base) {
        let mut entries: Vec<(std::time::SystemTime, std::path::PathBuf)> = rd
            .filter_map(|e| e.ok())
            .filter(|e| e.file_name().to_string_lossy().len() == 32)
            .map(|e| {
                let used = e.path().join("used");
                let t = std::fs::metadata(&used).or_else(|_| std::fs::metadata(e.path())).and_then(|m| m.modified()).unwrap_or(std::time::UNIX_EPOCH);
                (t, e.path())
            })
            .collect();
        if entries.len() > GEN_STORE_KEEP {
            entries.sort();
            for (_, p) in entries.iter().take(entries.len() - GEN_STORE_KEEP) {
                let _ = std::fs::remove_dir_all(p);
            }
        }
    }
}

fn file_digest(path: &Path) -> Option<u128> {
    let bytes = std::fs::read(path).ok()?;
    Some(u128::from_le_bytes(blake3::hash(&bytes).as_bytes()[..16].try_into().unwrap()))
}

/// `analyze gen`'s timing line: how long it took, how many passes, how each pass got its model (which files were parsed and why), and
/// how long a hosted run waited for its turn on the analysis host before it started (time a build sees and this run did not spend).
fn gen_timing_line(started: std::time::Instant, passes: usize, models: &[String]) -> String {
    let mut line = format!("gen: {:.1} s", started.elapsed().as_secs_f64());
    if passes > 0 {
        line.push_str(&format!(", {} pass(es)", passes));
    }
    if !models.is_empty() {
        let shown: Vec<String> = models.iter().enumerate().map(|(i, m)| if models.len() > 1 { format!("[{}] {}", i + 1, m) } else { m.clone() }).collect();
        line.push_str(&format!("; model: {}", shown.join("; ")));
    }
    if let Some((queued, tail)) = crate::cli::host_wait() {
        if queued.as_millis() >= 500 || tail.as_millis() >= 500 {
            line.push_str(&format!("; before it started, waited {:.1} s for the analysis host (other requests) and {:.1} s for the last request's end-of-run work", queued.as_secs_f64(), tail.as_secs_f64()));
        }
    }
    line
}

fn engine_stamp() -> String {
    // A model from dmbc's front end (`ANALYZE_PARSE=dmbc`) is its own engine: its outputs are neither the memo nor the shared store's.
    let parse = if crate::sem::provided_parse_selected() { "|parse=dmbc" } else { "" };
    format!("gen-v1|{}{}", crate::cache::ENGINE_HASH, parse)
}

/// The outputs of the last converged run when nothing they depend on changed (None = run the generators).
fn gen_memo_hit(tree: &crate::tree::Tree, root: &Path) -> Option<Vec<std::path::PathBuf>> {
    let st: GenState = crate::incr::de(&std::fs::read(gen_state_path()?).ok()?).ok()?;
    if st.engine != engine_stamp() || st.outputs.is_empty() || st.key != gen_input_key(tree, root) {
        return None;
    }
    let mut paths = Vec::new();
    for (p, d) in &st.outputs {
        let path = std::path::PathBuf::from(p);
        if file_digest(&path) != Some(*d) {
            return None;
        }
        paths.push(path);
    }
    Some(paths)
}

fn gen_memo_store(tree: &crate::tree::Tree, root: &Path, results: &[super::gen::GenResult]) {
    let Some(path) = gen_state_path() else { return };
    let mut outputs = Vec::new();
    for r in results {
        // A generator that wrote nothing has no output; every other result must be a fresh file we can digest.
        if r.path.ends_with("tgui/packages/tgui/interfaces/generated") {
            continue;
        }
        match file_digest(&r.path) {
            Some(d) => outputs.push((r.path.to_string_lossy().to_string(), d)),
            None => return,
        }
    }
    let st = GenState { engine: engine_stamp(), key: gen_input_key(tree, root), outputs };
    if let Ok(bytes) = crate::incr::ser(&st) {
        if let Some(dir) = path.parent() {
            let _ = std::fs::create_dir_all(dir);
        }
        let tmp = path.with_extension(format!("tmp{}", std::process::id()));
        if std::fs::write(&tmp, bytes).is_ok() {
            let _ = std::fs::rename(&tmp, &path);
        }
    }
}

/// `analyze gen [--check] [NAME...]`.
///
/// Some generators read another's output (`reads` and `derived_reads` read `declare.dm` and the model includes every generated
/// file), so the generators run in two stages (`Generator::stage`): stage 0, the ones that read only declarations and text, to a
/// fixed point, then stage 1 on the settled files, so the full model (the 8-15 s parse) is built once against its final inputs. A
/// stage that wrote something is followed by a pass on the reloaded tree until nothing changes, which also proves the fixed
/// point. The generated files are not committed: every build runs this first (tools/build/build.ts GenTarget), so it must
/// converge on its own. A run that converged records a digest of its inputs and outputs (`gen-state.bin`); the next run with the
/// same inputs and intact outputs returns at once.
/// The generated files the `.dme` includes (`_generated/` directories) exist before the model is built: a fresh worktree has none, and
/// the compiler's front end refuses a missing include. An empty file is what the generators then overwrite (they are gitignored build
/// output, never committed).
fn ensure_generated_includes(root: &Path) -> Vec<std::path::PathBuf> {
    let mut created = Vec::new();
    let Ok(entries) = std::fs::read_dir(root) else { return created };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.extension().and_then(|e| e.to_str()) != Some("dme") {
            continue;
        }
        let Ok(text) = std::fs::read_to_string(&path) else { continue };
        for line in text.lines() {
            let Some(rest) = line.trim().strip_prefix("#include") else { continue };
            let spelled = rest.trim().trim_matches('"').replace('\\', "/");
            if !spelled.contains("_generated/") {
                continue;
            }
            let file = root.join(&spelled);
            if !file.exists() {
                if let Some(dir) = file.parent() {
                    let _ = std::fs::create_dir_all(dir);
                }
                if std::fs::write(&file, "").is_ok() {
                    created.push(file);
                }
            }
        }
    }
    created
}

pub fn gen(args: &[String], root: &Path) -> ExitCode {
    let gen_started = std::time::Instant::now();
    let _ = super::model_store::take_log();
    let mut passes = 0usize;
    super::incremental::disable_capture();
    let stubs = if args.iter().any(|a| a == "--check") { Vec::new() } else { ensure_generated_includes(root) };
    super::set_bootstrap_stubs(stubs);
    let check = args.iter().any(|a| a == "--check");
    let names: Vec<String> = args.iter().filter(|a| !a.starts_with("--")).cloned().collect();
    let trace = hostio::var("ANALYZE_TRACE").is_ok();
    let mut written: Vec<std::path::PathBuf> = Vec::new();
    let mut results = Vec::new();
    let mut last_tree: Option<Engine> = None;
    // The store key of the inputs the first pass saw. What the generators produce is only valid for those inputs, so a run stores its
    // outputs only when the inputs are still the same after it (a build target that rewrites `_bindings.dm` beside it would
    // otherwise store reads made from the old bindings under the key of the new ones).
    let mut first_key: Option<u128> = None;
    let stages: std::collections::HashMap<&'static str, u8> = super::gen::registry().iter().map(|g| (g.name(), g.stage())).collect();
    let order: Vec<&'static str> = super::gen::registry().iter().map(|g| g.name()).collect();
    // The stage 1 results of the pass that ran it: its files were written, and the next pass only proves stage 0 is still fresh.
    let mut stage1_results: Option<Vec<super::gen::GenResult>> = None;
    for pass in 0..6 {
        passes = pass + 1;
        let o = Options { root: root.to_path_buf(), lints: vec!["sem/keys".to_string()], ..Default::default() };
        let engine = match Engine::new(crate::run::registry(), o) {
            Ok(e) => e,
            Err(e) => {
                eprintln!("analyze: {}", e);
                return ExitCode::from(2);
            }
        };
        if pass == 0 && names.is_empty() {
            first_key = Some(gen_store_key(&engine.tree, root));
            if let Some(paths) = gen_memo_hit(&engine.tree, root) {
                if trace {
                    eprintln!("analyze: gen: inputs and outputs unchanged since the last run; nothing to do");
                }
                for p in paths {
                    println!("fresh {}", p.display());
                }
                println!("{}", gen_timing_line(gen_started, 0, &["inputs and outputs unchanged since the last run".to_string()]));
                return ExitCode::SUCCESS;
            }
            // Another worktree generated these exact inputs: take its files instead of generating them.
            if !check {
                if let Some(paths) = gen_store_restore(gen_store_key(&engine.tree, root), root) {
                    // The restored files are part of the tree now; reload it and record the memo against the full state.
                    let o2 = Options { root: root.to_path_buf(), lints: vec!["sem/keys".to_string()], ..Default::default() };
                    if let Ok(e2) = Engine::new(crate::run::registry(), o2) {
                        let mut outputs = Vec::new();
                        for p in &paths {
                            if let Some(d) = file_digest(p) {
                                outputs.push((p.to_string_lossy().to_string(), d));
                            }
                        }
                        // Also the TypeScript outputs and anything else the store holds are in `paths`; the memo is the same shape.
                        let st = GenState { engine: engine_stamp(), key: gen_input_key(&e2.tree, root), outputs };
                        if let (Some(path), Ok(bytes)) = (gen_state_path(), crate::incr::ser(&st)) {
                            if let Some(dir) = path.parent() {
                                let _ = std::fs::create_dir_all(dir);
                            }
                            let _ = std::fs::write(&path, bytes);
                        }
                    }
                    if trace {
                        eprintln!("analyze: gen: restored {} file(s) from the shared store", paths.len());
                    }
                    println!("restored {} generated file(s) from the shared store", paths.len());
                    for p in paths {
                        println!("fresh {}", p.display());
                    }
                    println!("{}", gen_timing_line(gen_started, 0, &["another worktree generated these inputs".to_string()]));
                    return ExitCode::SUCCESS;
                }
            }
        }
        // Stage 1 renders beside stage 0 on the same tree when this pass would run it next: it is committed only if stage 0 wrote
        // nothing (the tree it read is then the tree a serial pass would hand it), else dropped and rendered again on the reloaded tree.
        let speculate = stage1_results.is_none() && hostio::var("GEN_SERIAL").is_err();
        let (r0, spec1) = std::thread::scope(|s| {
            let spec = speculate.then(|| {
                std::thread::Builder::new()
                    .name("gen-stage1".into())
                    .stack_size(64 << 20)
                    .spawn_scoped(s, || super::gen::render_stage(root, &engine.tree, &names, Some(1)))
                    .expect("spawn the stage 1 render")
            });
            let r0 = super::gen::run_stage(root, &engine.tree, &names, check, Some(0));
            (r0, spec.map(|h| h.join().expect("the stage 1 render panicked")))
        });
        let wrote0: Vec<_> = r0.iter().filter(|r| r.state == super::gen::State::Written).map(|r| r.path.clone()).collect();
        if !check && !wrote0.is_empty() {
            // Stage 1 reads these files: reload the tree and start over.
            if trace {
                eprintln!("analyze: gen pass {}: stage 0 wrote {} file(s); reloading before stage 1", pass + 1, wrote0.len());
            }
            written.extend(wrote0);
            results = r0;
            stage1_results = None;
            continue;
        }
        if let Some(s1) = stage1_results.take() {
            // Stage 0 is still fresh against the files stage 1 wrote, and none of them is part of the model (a `.dm` file runs stage 1
            // again, below): stage 1 is not run again, which would prove the same thing.
            let mut all = r0;
            all.extend(s1);
            all.sort_by_key(|r| order.iter().position(|n| *n == r.name).unwrap_or(usize::MAX));
            results = all;
            last_tree = Some(engine);
            break;
        }
        let r1 = match spec1 {
            Some(rendered) => super::gen::commit_stage(root, rendered, check),
            None => super::gen::run_stage(root, &engine.tree, &names, check, Some(1)),
        };
        let wrote1: Vec<_> = r1.iter().filter(|r| r.state == super::gen::State::Written).map(|r| r.path.clone()).collect();
        // Report in registry order, as a single pass always did.
        let mut all = r0;
        all.extend(r1);
        all.sort_by_key(|r| order.iter().position(|n| *n == r.name).unwrap_or(usize::MAX));
        if check || wrote1.is_empty() {
            results = all;
            last_tree = Some(engine);
            break;
        }
        if trace {
            let names: Vec<String> = wrote1.iter().map(|p| p.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default()).collect();
            eprintln!("analyze: gen pass {}: stage 1 wrote {} file(s) ({}); checking that stage 0 is still fresh", pass + 1, wrote1.len(), names.join(", "));
            if let Some(dir) = hostio::var_os("GEN_PASS_DUMP") {
                // Debugging a pass loop: each pass's stage 1 files, as written.
                let dir = std::path::PathBuf::from(dir).join(format!("pass{}", pass + 1));
                let _ = std::fs::create_dir_all(&dir);
                for p in &wrote1 {
                    if let Some(n) = p.file_name() {
                        let _ = std::fs::copy(p, dir.join(n));
                    }
                }
            }
        }
        let model_written = wrote1.iter().any(|p| p.extension().is_some_and(|e| e == "dm"));
        written.extend(wrote1);
        // A stage 1 file is part of the model the stage 1 generators read: its declarations (`tracked_lists.dm`'s `<list>_version` vars
        // and setters, which `plans` keys on) and its bodies (the accessors in `code/_generated/reads.dm`, which the draws' walks enter:
        // a draw that starts reading a var rewrites reads.dm, and the plans walked over the old one). Another stage 1 generator read the
        // model before the rewrite, so stage 1 runs again on the reloaded tree until it writes nothing. A plain edit writes no stage 1
        // file and pays nothing for this.
        if model_written {
            if trace {
                eprintln!("analyze: gen pass {}: stage 1 rewrote part of the model; running it again on the reloaded tree", pass + 1);
            }
            results = all;
            stage1_results = None;
            continue;
        }
        let (s1, s0): (Vec<_>, Vec<_>) = all.into_iter().partition(|r| stages.get(r.name).copied().unwrap_or(0) == 1);
        results = s0;
        stage1_results = Some(s1);
    }
    if results.is_empty() {
        eprintln!("analyze gen: no generator named {:?}", names);
        return ExitCode::from(2);
    }
    // The last pass reports every file fresh; name the ones an earlier pass rewrote.
    written.sort();
    written.dedup();
    for r in results.iter_mut() {
        if r.state == super::gen::State::Fresh && written.contains(&r.path) {
            r.state = super::gen::State::Written;
        }
    }
    let clean = super::gen::report(&results);
    let mut unstable = false;
    if clean && !check && names.is_empty() {
        if let Some(e) = &last_tree {
            // Judge the inputs as they are now, not as the last pass loaded them: something else may have written one during the run.
            let o = Options { root: root.to_path_buf(), lints: vec!["sem/keys".to_string()], ..Default::default() };
            let settled = Engine::new(crate::run::registry(), o).ok().map(|e2| gen_store_key(&e2.tree, root));
            let stable = first_key.is_some() && settled == first_key && gen_store_key(&e.tree, root) == first_key.unwrap_or(0);
            if stable {
                gen_memo_store(&e.tree, root, &results);
                gen_store_put(first_key.unwrap_or(0), root, &results);
            } else {
                unstable = true;
                eprintln!("analyze: gen: an input changed while the generators ran (a build step rewriting a gitignored .dm such as _bindings.dm?); the outputs are not remembered or shared. The files on disk may not match the tree: run it again.");
            }
        }
    }
    // A one-shot process ends right after this: freeing the model and every memo of the tree one allocation at a time takes seconds,
    // and the OS reclaims it at once. A host drops it (`hostio::discard`): forgotten there, the tree and its hold on the
    // model stayed for the life of the daemon, once per request.
    hostio::discard(last_tree);
    println!("{}", gen_timing_line(gen_started, passes, &super::model_store::take_log()));
    if unstable {
        ExitCode::from(3)
    } else if clean {
        ExitCode::SUCCESS
    } else {
        ExitCode::FAILURE
    }
}

/// `analyze sem fixture NAME [--bless]`: the engine's findings (with messages) on `fixtures/NAME`;
/// `--bless` writes `expected.txt` from them. Review the output before blessing: there is no legacy script to compare with.
pub fn fixture(args: &[String], root: &Path) -> ExitCode {
    let Some(name) = args.iter().find(|a| !a.starts_with("--")) else {
        eprintln!("usage: analyze sem fixture LINT [--bless]");
        return ExitCode::from(2);
    };
    let bless = args.iter().any(|a| a == "--bless");
    let dir = crate::parity::fixture_dir(root, name);
    let opts = Options { root: dir.clone(), lints: vec![name.to_string()], no_cache: true, raw: true, scopes_from: Some(root.to_path_buf()), ..Default::default() };
    let engine = match Engine::new(crate::run::registry(), opts) {
        Ok(e) => e,
        Err(e) => {
            eprintln!("analyze: {}", e);
            return ExitCode::from(2);
        }
    };
    let Some(lint) = engine.reg.find(name) else {
        eprintln!("no lint {}", name);
        return ExitCode::from(2);
    };
    let (run, _, _) = engine.scan(lint);
    let mut sites = run.sites.clone();
    sites.sort_by(|a, b| (a.rule.as_str(), a.rel.as_str(), a.line).cmp(&(b.rule.as_str(), b.rel.as_str(), b.line)));
    for s in &sites {
        println!("{}\t{}\t{}\t{}", s.rule, s.rel, s.line, s.msg);
    }
    println!("{} findings", sites.len());
    if bless {
        let findings = crate::parity::engine_raw_findings(&engine, lint);
        let text = crate::parity::format_expected(&findings);
        if let Err(e) = std::fs::write(dir.join("expected.txt"), text) {
            eprintln!("write expected.txt: {}", e);
            return ExitCode::FAILURE;
        }
        println!("wrote {}", dir.join("expected.txt").display());
    }
    ExitCode::SUCCESS
}
