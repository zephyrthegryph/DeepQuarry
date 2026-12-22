//! The parsed model, kept between runs: a one-file edit re-parses one file instead of the tree.
//!
//! The full parse of `fluffstation.dme` is 10-12 s; reading the model back is about 1.5 s. After a full parse the object tree is written to
//! `data/analyze-cache/sem-model.bin` (the **base**) with the file table it was parsed with (every file the preprocessor registered, in
//! order, a content key for each and whether it holds a preprocessor directive). The next run that builds the model reads it back and
//! compares the keys:
//!
//! * nothing changed: the stored tree is the model;
//! * a few `.dm` files changed, none of them under `code/__defines/`, none holding an `#include`, and none whose `#define`, `#undef` and
//!   conditional directives changed (a body edit in a file that defines macros keeps them: [`directive_digest`]): each is parsed again on its own, after the files whose preprocessor state it can see (the `.dme` itself and every earlier
//!   file holding such a directive), with the file table pre-registered so its locations name the same file ids. What the file now
//!   contributes ([`FilePatch`](dreammaker::objtree::FilePatch)) replaces what it contributed
//!   ([`ObjectTree::splice_patch`](dreammaker::objtree::ObjectTree::splice_patch)); a change of structure (a definition added, removed or
//!   re-declared, a var value expression changed) is refused there;
//! * anything else (the `.dme`, the file set, the analyzer build, a define): the full parse.
//!
//! The patches of the files that differ from the base are kept in `sem-model-delta.bin` with the content they were made from, so the next
//! run applies them without parsing; the base is rewritten (on a side thread, [`finish`] waits for it) only after a full parse or when
//! the delta holds more than [`REBASE_AT`] files. `MODEL_VERIFY=1` proves every update by parsing the whole tree too and comparing the
//! two byte for byte (and uses the full parse when they differ). `MODEL_STORE=off` disables the store.
//!
//! A process that serves many runs (the dmbc daemon) keeps the model of the last run decoded ([`Resident`]): the next run of the same store
//! starts from it and splices only the files that changed since that run (a patch the delta already holds for a file's content, else a
//! parse of the file alone), while the delta it writes stays relative to the base on disk, so a new process reads a consistent store. A run
//! that parsed the whole tree or folded the delta into a new base keeps nothing (the next run reads the new base).

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::Mutex;

use dreammaker::objtree::{FilePatch, ObjectTree};
use serde::{Deserialize, Serialize};

use crate::tree::{Hash, Tree};

const FILE: &str = "sem-model.bin";
const DELTA: &str = "sem-model-delta.bin";
/// More files to parse than this and the full parse is cheaper than the partial ones (each is about 55 ms on one core, spread over all of them; the
/// full parse is 8-12 s, and loaded it is several times that: a merge batch of dozens of files must not cost it).
const MAX_SPLICED: usize = 128;
/// A delta of more files than this is folded into a new base.
const REBASE_AT: usize = 48;
/// ... or when the patches are about this large (an estimate: 2 KB a proc).
const REBASE_BYTES: usize = 12 << 20;

/// A checker parse's diagnostics (`super::parse_source`'s `checker`), in the order the standalone checker prints them.
pub struct CheckerDiagnostics {
    /// Preprocessor and parser, in stream order.
    pub stream: Vec<dreammaker::DMError>,
    /// The parser's "parsed N/M proc bodies" line, printed after `stream`.
    pub summary: Option<String>,
    /// What finishing the object tree registered.
    pub finish: Vec<dreammaker::DMError>,
}

pub struct Parsed {
    pub objtree: ObjectTree,
    pub files: dreammaker::FileList,
    pub errors: Vec<String>,
    /// The macro environment ([`environment`]), when the store already knows it.
    pub env: Option<Hash>,
    /// The structure digest (`Sem::structure_digest`), when the store already knows it: patches never change the structure.
    pub structure: Option<u128>,
    /// A full parse's macro history: the macro state at the start of every file, so a later run parses one file alone.
    pub defines: Option<dreammaker::preprocessor::StoredDefineHistory>,
    /// A checker parse's diagnostics, every severity, in source order (`parse_source`'s `checker`); never stored.
    pub raw: Option<CheckerDiagnostics>,
    /// The parser stopped on a fatal error.
    pub fatal: bool,
    /// The tail's files and the digest of its directives ([`TailKeys`]): their bodies key by both, the rest of the tree by `env`.
    pub tail: Option<TailKeys>,
    /// A parse of a few files alone: the best mention of each type in each file it read (`dreammaker::objtree::Mentions`).
    pub mentions: Option<dreammaker::objtree::Mentions>,
}

/// The tail of the include order ([`tail_start`]): its files, and a digest of every directive in it. The macro environment
/// (`Parsed::env`) covers the files before it; a tail file's proc bodies are a function of its content, the environment and the tail's
/// directives, so `Sem` keys its locations by all three (a `#define` a generated file renumbers changes only the tail's keys).
#[derive(Clone, Debug, Default)]
pub struct TailKeys {
    pub paths: Vec<PathBuf>,
    pub digest: Hash,
}

#[derive(Serialize)]
struct StoredRef<'a> {
    engine: &'a str,
    dme: Hash,
    paths: &'a [PathBuf],
    keys: &'a [Hash],
    directive: &'a [bool],
    dlines: &'a [Hash],
    env: Hash,
    structure: u128,
    errors: &'a [String],
    /// How many slice files (`sem-model.<generation>.<n>.bin`) hold the type graph: each is read and decoded on its own core. A new
    /// base writes a new generation, so a reader of the old header never meets the new slices.
    slices: usize,
    generation: u128,
    types: &'a std::collections::BTreeMap<String, dreammaker::objtree::NodeIndex>,
}

#[derive(Deserialize)]
struct Stored {
    engine: String,
    dme: Hash,
    paths: Vec<PathBuf>,
    keys: Vec<Hash>,
    directive: Vec<bool>,
    /// For a file holding a directive, the digest of its directives as the preprocessor reads them ([`directive_digest`]).
    dlines: Vec<Hash>,
    env: Hash,
    structure: u128,
    errors: Vec<String>,
    slices: usize,
    generation: u128,
    types: std::collections::BTreeMap<String, dreammaker::objtree::NodeIndex>,
}

/// [`Stored`] with its tree decoded.
struct Base {
    engine: String,
    dme: Hash,
    paths: Vec<PathBuf>,
    keys: Vec<Hash>,
    directive: Vec<bool>,
    /// For a file holding a directive, the digest of its directives as the preprocessor reads them ([`directive_digest`]).
    dlines: Vec<Hash>,
    env: Hash,
    structure: u128,
    errors: Vec<String>,
    generation: u128,
    objtree: ObjectTree,
}

/// A file's patch and the parse errors its parse raised in that file (the model's errors are the base's for the files the base reflects
/// and each patch's for a patched file, so an error fixed in a patched file leaves with its old patch).
#[derive(Serialize, Deserialize, Clone)]
struct Patch {
    tree: FilePatch,
    errors: Vec<String>,
}

// A file parsed alone may override a var declared in a different file. Resolve
// that specific diagnostic again after every patch has been spliced. Keep
// unknown diagnostics and genuine missing declarations, including typos.
fn resolved_override(tree: &ObjectTree, diagnostic: &str) -> bool {
    // A standalone file can also refer to an explicit parent defined
    // elsewhere. Require the actual direct edge in the merged hierarchy.
    if let Some((_, rest)) = diagnostic.rsplit_once(": error: bad parent type for ") {
        let Some((child, parent)) = rest.split_once(": ") else { return false };
        return tree.find(child).and_then(|t| t.parent_type())
            .is_some_and(|resolved| resolved.path == parent);
    }
    let Some((_, rest)) = diagnostic.rsplit_once(": error: undefined var '") else { return false };
    let Some((name, owner)) = rest.strip_suffix('\'').and_then(|s| s.split_once("' on type '")) else { return false };
    tree.find(owner).and_then(|ty| ty.get_var_declaration(name)).is_some()
}

/// The errors of `errors` raised in `path` (each is prefixed with its file, as `parse_source` writes them).
fn errors_in(errors: &[String], path: &Path) -> Vec<String> {
    let prefix = format!("{}:", path.display());
    errors.iter().filter(|e| e.starts_with(&prefix)).cloned().collect()
}

/// The files that differ from the base: index into the base's file table, the content key the patch was made from, the patch.
#[derive(Serialize, Deserialize, Default)]
struct Delta {
    engine: String,
    base: Hash,
    patches: Vec<(u32, Hash, Patch)>,
    /// The tail state the patches of the tail files from the first index on were made in ([`TailState`]), when the tail's directives
    /// differ from the base's.
    #[serde(default)]
    tail: Option<TailState>,
}

/// The tail ([`tail_start`]) parsed again from file `.0` on, from the base's macro state at its start: every tail file from `.0` was
/// parsed in that one parse, whose input `.1` digests (the content key of each of those files). The files' patches are valid while the
/// first file whose directives differ from the base's is `.0` and their contents digest to `.1`.
type TailState = (u32, Hash);

/// What [`save_later`] writes: the table of the model just built.
struct Meta {
    path: PathBuf,
    defines: Option<dreammaker::preprocessor::StoredDefineHistory>,
    dme: Hash,
    paths: Vec<PathBuf>,
    keys: Vec<Hash>,
    directive: Vec<bool>,
    /// For a file holding a directive, the digest of its directives as the preprocessor reads them ([`directive_digest`]).
    dlines: Vec<Hash>,
    env: Hash,
    errors: Vec<String>,
}

static PENDING_META: Mutex<Option<Meta>> = Mutex::new(None);

/// The last run's model, kept decoded for the next run of the same store (hosted only): the model as that run used it, the content
/// key of every file it reflects, and the base on disk the delta is relative to (its id, its keys, the patch of every file that differs
/// from it).
struct Resident {
    store: PathBuf,
    base: Base,
    disk_id: Hash,
    disk_keys: Vec<Hash>,
    disk_patches: HashMap<u32, (Hash, Patch)>,
    /// The delta's [`TailState`], and the one the model's own tail was parsed in.
    disk_tail: Option<TailState>,
    tail: Option<TailState>,
}

/// What a run's `update` leaves for [`keep_resident`]: the model's table (its objtree is the run's, taken back at the end).
struct ResidentMeta {
    store: PathBuf,
    engine: String,
    dme: Hash,
    paths: Vec<PathBuf>,
    keys: Vec<Hash>,
    directive: Vec<bool>,
    /// For a file holding a directive, the digest of its directives as the preprocessor reads them ([`directive_digest`]).
    dlines: Vec<Hash>,
    env: Hash,
    errors: Vec<String>,
    generation: u128,
    disk_id: Hash,
    disk_keys: Vec<Hash>,
    disk_patches: HashMap<u32, (Hash, Patch)>,
    /// The delta's [`TailState`], and the one the model's own tail was parsed in.
    disk_tail: Option<TailState>,
    tail: Option<TailState>,
}

static RESIDENT: Mutex<Option<Resident>> = Mutex::new(None);
/// How the last `obtain` made its model: "full: <why>", "reused: <parsed> parsed, <patched> patched" or "resident: ..." (tests read it).
static OUTCOME: Mutex<String> = Mutex::new(String::new());

/// [`OUTCOME`].
pub fn last_outcome() -> String {
    OUTCOME.lock().unwrap_or_else(|e| e.into_inner()).clone()
}

fn set_outcome(s: String) {
    *OUTCOME.lock().unwrap_or_else(|e| e.into_inner()) = s;
}
static PENDING_RESIDENT: Mutex<Option<ResidentMeta>> = Mutex::new(None);
/// The run's model, for [`keep_resident`] (set by [`save_later`]).
static RUN_MODEL: Mutex<Option<std::sync::Arc<super::SemBox>>> = Mutex::new(None);
/// The base and delta a warm worker read before its request (`prewarm`), for `obtain` to use instead of reading them.
static PREWARMED: Mutex<Option<(PathBuf, Option<Base>, Option<Delta>)>> = Mutex::new(None);
static WRITER: Mutex<Option<std::thread::JoinHandle<()>>> = Mutex::new(None);

pub(crate) fn trace() -> bool {
    hostio::var_os("ANALYZE_TRACE").is_some()
}

fn enabled() -> bool {
    !matches!(hostio::var("MODEL_STORE").as_deref(), Ok("off") | Ok("0")) && crate::incr::stamp().is_some()
}

fn engine() -> String {
    format!("{}|model-v6", crate::cache::ENGINE_HASH)
}

fn h128(bytes: &[u8]) -> Hash {
    u128::from_le_bytes(blake3::hash(bytes).as_bytes()[..16].try_into().unwrap())
}

fn abs_in(root: &Path, p: &Path) -> PathBuf {
    if p.is_absolute() {
        p.to_path_buf()
    } else {
        root.join(p)
    }
}

/// The content key of a registered file: the tree's hash for a file the tree holds, else a digest of its bytes on disk.
fn key_of(tree: &Tree, root: &Path, path: &Path) -> Hash {
    let rel = crate::util::rel_slash(&abs_in(root, path), root);
    if let Some(f) = tree.get(&rel) {
        return f.hash;
    }
    std::fs::read(abs_in(root, path)).map(|b| h128(&b)).unwrap_or(0)
}

/// A preprocessor directive that changes the macro state later files see.
fn mutates_macros(text: &str) -> bool {
    text.lines().any(|l| {
        let t = l.trim_start();
        if !t.starts_with('#') {
            return false;
        }
        let d = t[1..].trim_start();
        d.starts_with("define") || d.starts_with("undef") || d.starts_with("include")
    })
}

/// What a file's directives are to the preprocessor: every `#` directive's tokens in order, lexed as the preprocessor lexes them (a
/// `#define` inside a comment or a string is not one, a continuation line is part of its directive). Two texts with one digest leave the
/// same macro state after them from the same state before, whatever else differs: a body edit in a file that defines macros leaves it.
pub(crate) fn directive_digest(text: &str) -> Hash {
    use dreammaker::lexer::{Punctuation, Token};
    let ctx = dreammaker::Context::default();
    let fid = ctx.register_file(Path::new("directives.dm"));
    let mut h = blake3::Hasher::new();
    let mut inside = false;
    for t in dreammaker::lexer::Lexer::new(&ctx, fid, text.as_bytes()) {
        match &t.token {
            Token::Punct(Punctuation::Hash) => {
                inside = true;
                h.update(b"#");
            }
            Token::Punct(Punctuation::Newline) if inside => {
                inside = false;
                h.update(b"\n");
            }
            tok if inside => {
                h.update(format!("{:?}", tok).as_bytes());
                h.update(b"\x1f");
            }
            _ => {}
        }
    }
    h128(h.finalize().as_bytes())
}

/// A file's text as it is on disk (the tree's text has its strings and comments blanked, and a `#define`'s value is in a string).
fn raw_text(root: &Path, path: &Path) -> Option<String> {
    std::fs::read(abs_in(root, path)).ok().map(|b| String::from_utf8_lossy(&b).into_owned())
}

/// Whether a file's directives include an `#include` (its included text would be parsed into it: never spliced).
fn includes_files(text: &str) -> bool {
    text.lines().any(|l| l.trim_start().strip_prefix('#').is_some_and(|d| d.trim_start().starts_with("include")))
}

fn text_of(tree: &Tree, root: &Path, path: &Path) -> Option<String> {
    let rel = crate::util::rel_slash(&abs_in(root, path), root);
    match tree.get(&rel) {
        Some(f) => Some(f.code().text.clone()),
        None => std::fs::read_to_string(abs_in(root, path)).ok(),
    }
}

/// A registered path (relative to the .dme's directory, or absolute) in one comparable form.
fn norm_in(root: &Path, p: &Path) -> String {
    abs_in(root, p).to_string_lossy().replace('\\', "/").to_ascii_lowercase()
}

/// The macro environment of a full model: the `.dme` and every registered file before the tail ([`tail_start`]) holding a `#define`,
/// `#undef` or `#include`. Two models of one environment parse a file before the tail the same way, so its proc bodies are a function of
/// its content (`walk_cache`); a tail file's are also a function of the tail's directives ([`TailKeys`]).
fn environment_of(root: &Path, dme: Hash, paths: &[PathBuf], dlines: &[Hash], directive: &[bool], tail: usize) -> Hash {
    let mut h = blake3::Hasher::new();
    h.update(&dme.to_le_bytes());
    // A directive file counts by its directives ([`directive_digest`]), not its whole text: a body edit there keeps the environment.
    for ((p, k), d) in paths.iter().zip(dlines).zip(directive).take(tail) {
        if *d {
            h.update(norm_in(root, p).as_bytes());
            h.update(&k.to_le_bytes());
        }
    }
    u128::from_le_bytes(h.finalize().as_bytes()[..16].try_into().unwrap())
}

/// The tail's [`TailKeys`]: its files and a digest of their directives as they are now.
fn tail_keys_of(root: &Path, paths: &[PathBuf], dlines: &[Hash], directive: &[bool], tail: usize) -> TailKeys {
    let mut h = blake3::Hasher::new();
    h.update(&(tail as u64).to_le_bytes());
    for ((p, k), d) in paths.iter().zip(dlines).zip(directive).skip(tail) {
        h.update(norm_in(root, p).as_bytes());
        h.update(&[*d as u8]);
        h.update(&k.to_le_bytes());
    }
    TailKeys { paths: paths.get(tail..).unwrap_or_default().to_vec(), digest: u128::from_le_bytes(h.finalize().as_bytes()[..16].try_into().unwrap()) }
}

/// How many files at the end of the include order make up the tail at most.
pub const TAIL_MAX: usize = 64;

/// Where the tail of the include order starts: the last [`TAIL_MAX`] files, after the last of them that holds an `#include` (or cannot
/// be read). The generated files sit there (`fluffstation.dme` includes them last), and their `#define`s (the change graph's keys,
/// renumbered when one is added) are read by no file before them. A tail file whose directives change is parsed again with every tail
/// file after it, from the macro state at its start (`update`), instead of the whole tree.
pub(crate) fn tail_start(tree: &Tree, root: &Path, paths: &[PathBuf]) -> usize {
    let n = paths.len();
    let lo = n.saturating_sub(TAIL_MAX).max(1);
    for i in (lo..n).rev() {
        if text_of(tree, root, &paths[i]).is_none_or(|t| includes_files(&t)) {
            return i + 1;
        }
    }
    lo
}

/// [`environment_of`] and the [`TailKeys`] for a model the store does not describe.
pub fn environment(tree: &Tree, root: &Path, dme_path: &Path, files: &dreammaker::FileList) -> (Hash, TailKeys) {
    let mut paths = Vec::new();
    files.for_each(|p| paths.push(p.to_path_buf()));
    let (_keys, directive, dlines) = table(tree, root, &paths);
    let tail = tail_start(tree, root, &paths);
    let dme = std::fs::read(dme_path).map(|b| h128(&b)).unwrap_or(0);
    (environment_of(root, dme, &paths, &dlines, &directive, tail), tail_keys_of(root, &paths, &dlines, &directive, tail))
}

/// Each file's content key, directive flag and directive digest (0 for a file without a directive), on all cores.
fn table(tree: &Tree, root: &Path, paths: &[PathBuf]) -> (Vec<Hash>, Vec<bool>, Vec<Hash>) {
    let rows: Vec<(Hash, bool, Hash)> = super::par_map(paths, |p| {
        let key = key_of(tree, root, p);
        match text_of(tree, root, p) {
            Some(t) if mutates_macros(&t) => (key, true, raw_text(root, p).map(|r| directive_digest(&r)).unwrap_or(key)),
            Some(_) => (key, false, 0),
            // Unreadable: a directive file whose directives are its whole content.
            None => (key, true, key),
        }
    });
    let mut keys = Vec::with_capacity(rows.len());
    let mut directive = Vec::with_capacity(rows.len());
    let mut dlines = Vec::with_capacity(rows.len());
    for (k, d, l) in rows {
        keys.push(k);
        directive.push(d);
        dlines.push(l);
    }
    (keys, directive, dlines)
}

fn base_id(s: &Base) -> Hash {
    base_key(s.dme, &s.keys)
}

fn base_key(dme: Hash, keys: &[Hash]) -> Hash {
    let mut h = blake3::Hasher::new();
    h.update(&dme.to_le_bytes());
    for k in keys {
        h.update(&k.to_le_bytes());
    }
    u128::from_le_bytes(h.finalize().as_bytes()[..16].try_into().unwrap())
}

/// Whether a stored model exists for this worktree (a warm run: most of the tree is known).
pub fn stored(_root: &Path) -> bool {
    enabled() && crate::incr::dir().map(|d| d.join(FILE).exists()).unwrap_or(false)
}

/// The tree stores proc bodies encoded and decodes one when something reads it (`dreammaker::objtree::LazyCode`): bincode both ways.
pub fn ensure_codec() {
    fn enc(c: &Option<dreammaker::ast::Block>) -> Vec<u8> {
        bincode::serialize(c).unwrap_or_default()
    }
    fn dec(b: &[u8]) -> Option<dreammaker::ast::Block> {
        bincode::deserialize(b).expect("a stored proc body decodes (the store is stamped with the analyzer build)")
    }
    dreammaker::objtree::set_code_codec(enc, dec);
}

/// The model of the real `.dme`: the stored one brought up to date, or a full parse.
/// Reads the stored model and delta now and decodes every proc body (a warm worker does this before its request: `crate::warm`).
pub fn prewarm() {
    ensure_codec();
    if !enabled() {
        return;
    }
    let Some(dir) = crate::incr::dir() else { return };
    if resident_for(&dir) {
        return;
    }
    let store = dir.join(FILE);
    let (loaded, delta) = std::thread::scope(|s| {
        let d = s.spawn(|| std::fs::read(dir.join(DELTA)).ok().and_then(|b| bincode::deserialize::<Delta>(&b).ok()));
        let l = load(&store);
        (l, d.join().ok().flatten())
    });
    if let Some(base) = loaded.as_ref().filter(|_| !crate::cli::request_waiting()) {
        let mut bodies: Vec<&dreammaker::objtree::ProcValue> = Vec::new();
        for ty in base.objtree.iter_types() {
            for (_, tp) in ty.get().procs.iter() {
                bodies.extend(tp.value.iter());
            }
        }
        // Decoding every body is most of a read-ahead: it stops when a request is waiting (an undecoded body decodes when read).
        super::par_map(&bodies, |v| {
            if !crate::cli::request_waiting() {
                let _ = v.code.as_ref();
            }
        });
    }
    *PREWARMED.lock().unwrap() = Some((store, loaded, delta));
}

pub fn obtain(root: &Path, tree: &Tree, dme_path: &Path) -> Result<Parsed, String> {
    ensure_codec();
    // A model from another front end (`ANALYZE_PARSE=dmbc`) is built whole each run: the store splices dreammaker parses.
    if let Some(parsed) = super::provided_parse(dme_path, false) {
        return parsed;
    }
    if !enabled() {
        return super::parse_dme(dme_path, &[], None);
    }
    let Some(dir) = crate::incr::dir() else { return super::parse_dme(dme_path, &[], None) };
    let store = dir.join(FILE);
    let dme_hash = std::fs::read(dme_path).map(|b| h128(&b)).unwrap_or(0);
    let t0 = std::time::Instant::now();
    // The last run's model, kept in this process: brought up to date by the files that changed since that run.
    let resident = RESIDENT.lock().unwrap_or_else(|e| e.into_inner()).take().filter(|r| r.store == store && r.base.engine == engine() && r.base.dme == dme_hash);
    let mut resident_refused: Option<String> = None;
    let mut identical_base = false;
    if let Some(r) = resident {
        identical_base = r.base.keys == r.disk_keys && r.tail.is_none() && r.disk_patches.is_empty();
        let disk = Disk { id: r.disk_id, keys: r.disk_keys, known: r.disk_patches, tail: r.disk_tail };
        match update(root, tree, dme_path, r.base, disk, r.tail) {
            Ok(u) => {
                set_outcome(format!("resident: {} parsed, {} patched", u.parsed, u.patched));
                log_run(format!("the model kept in memory, {} in {:.1?}", u.note, t0.elapsed()));
                if trace() {
                    eprintln!("analyze: model store: brought the model kept in memory up to date, {} patch(es) applied, {} file(s) re-parsed, in {:.1?}", u.patched, u.parsed, t0.elapsed());
                }
                return Ok(u.model);
            }
            Err(why) => {
                if trace() {
                    eprintln!("analyze: model store: the model kept in memory cannot be updated ({})", why);
                }
                resident_refused = Some(why);
            }
        }
    }
    let prewarmed = PREWARMED.lock().unwrap().take().filter(|(p, _, _)| *p == store);
    let (loaded, delta) = match prewarmed {
        None if identical_base => (None, None),
        Some((_, l, d)) => (l, d),
        None => std::thread::scope(|s| {
            let d = s.spawn(|| std::fs::read(dir.join(DELTA)).ok().and_then(|b| bincode::deserialize::<Delta>(&b).ok()));
            let l = load(&store);
            (l, d.join().ok().flatten())
        }),
    };
    if trace() {
        eprintln!("analyze: model store: read the stored model in {:.1?}", t0.elapsed());
    }
    let reused = match loaded {
        Some(s) if s.engine == engine() && s.dme == dme_hash => {
            let id = base_id(&s);
            let (known, tail) = match delta.filter(|d| d.engine == engine() && d.base == id) {
                Some(d) => (d.patches.into_iter().map(|(i, k, p)| (i, (k, p))).collect(), d.tail),
                None => (HashMap::new(), None),
            };
            let disk = Disk { id, keys: s.keys.clone(), known, tail };
            update(root, tree, dme_path, s, disk, None)
        }
        Some(_) => Err("the analyzer or the .dme changed".to_string()),
        None => Err(resident_refused.clone().unwrap_or_else(|| "no stored model".to_string())),
    };
    match reused {
        Ok(u) => {
            set_outcome(format!("reused: {} parsed, {} patched", u.parsed, u.patched));
            let kept = resident_refused.map(|w| format!(" (the model kept in memory could not be: {w})")).unwrap_or_default();
            log_run(format!("the stored model{}, {} in {:.1?}", kept, u.note, t0.elapsed()));
            if trace() {
                eprintln!("analyze: model store: reused the stored model, {} patch(es) applied, {} file(s) re-parsed, in {:.1?}", u.patched, u.parsed, t0.elapsed());
            }
            Ok(u.model)
        }
        Err(why) => {
            set_outcome(format!("full: {}", why));
            if trace() {
                eprintln!("analyze: model store: full parse ({})", why);
            }
            let _ = std::fs::remove_file(dir.join(DELTA));
            let mut parsed = super::parse_source(dme_path, &[], super::Source::Dme(None), true, None)?;
            let mut paths = Vec::new();
            parsed.files.for_each(|p| paths.push(p.to_path_buf()));
            let (keys, directive, dlines) = table(tree, root, &paths);
            let tail = tail_start(tree, root, &paths);
            let env = environment_of(root, dme_hash, &paths, &dlines, &directive, tail);
            parsed.env = Some(env);
            parsed.tail = Some(tail_keys_of(root, &paths, &dlines, &directive, tail));
            let defines = parsed.defines.take();
            log_run(format!("a full parse of {} files ({}) in {:.1?}", paths.len(), why, t0.elapsed()));
            *PENDING_META.lock().unwrap() = Some(Meta { path: store, defines, dme: dme_hash, paths, keys, directive, dlines, env, errors: parsed.errors.clone() });
            Ok(parsed)
        }
    }
}

/// What the model builds of this run did (how each model was made, which files were parsed and why), for `analyze gen`'s timing line.
static LOG: Mutex<Vec<String>> = Mutex::new(Vec::new());

fn log_run(line: String) {
    let mut log = LOG.lock().unwrap_or_else(|e| e.into_inner());
    // Only `analyze gen` takes it; a host serving other commands keeps the last few.
    if log.len() >= 16 {
        log.remove(0);
    }
    log.push(line);
}

/// [`LOG`] so far, emptied.
pub fn take_log() -> Vec<String> {
    std::mem::take(&mut *LOG.lock().unwrap_or_else(|e| e.into_inner()))
}

/// A list of files for a log line: the first few by repo-relative path, then how many more.
fn name_files(root: &Path, paths: &[PathBuf], ix: &[usize]) -> String {
    let mut names: Vec<String> = ix.iter().take(4).map(|&i| crate::util::rel_slash(&abs_in(root, &paths[i]), root)).collect();
    if ix.len() > 4 {
        names.push(format!("{} more", ix.len() - 4));
    }
    names.join(", ")
}

/// The file of slice `i` of the base at `path`.
fn slice_path(path: &Path, generation: u128, i: usize) -> PathBuf {
    path.with_extension(format!("{:032x}.{}.bin", generation, i))
}

/// The macro history file of the base generation `generation`.
fn defines_path(path: &Path, generation: u128) -> PathBuf {
    path.with_extension(format!("{:032x}.defines.bin", generation))
}

fn load_defines(path: &Path, generation: u128) -> Option<std::sync::Arc<dreammaker::preprocessor::StoredDefineHistory>> {
    let b = std::fs::read(defines_path(path, generation)).ok()?;
    bincode::deserialize(&b).ok().map(std::sync::Arc::new)
}

fn load(path: &Path) -> Option<Base> {
    let bytes = std::fs::read(path).ok()?;
    let s: Stored = bincode::deserialize(&bytes).ok()?;
    let names: Vec<PathBuf> = (0..s.slices).map(|i| slice_path(path, s.generation, i)).collect();
    let slices: Vec<Option<Vec<dreammaker::objtree::Type>>> = super::map_partitions(&names, |p| {
        let b = std::fs::read(p).ok()?;
        let v = bincode::deserialize(&b).ok();
        hostio::discard(b);
        v
    });
    let slices: Option<Vec<_>> = slices.into_iter().collect();
    Some(Base { engine: s.engine, dme: s.dme, paths: s.paths, keys: s.keys, directive: s.directive, dlines: s.dlines, env: s.env, structure: s.structure, errors: s.errors, generation: s.generation, objtree: ObjectTree::from_parts(slices?, s.types) })
}

fn file_list(paths: &[PathBuf]) -> dreammaker::FileList {
    let fl = dreammaker::FileList::default();
    for p in paths {
        fl.register(p);
    }
    fl
}

/// The first `.dm` file the `.dme` includes that exists on disk but is not in `paths` (the files the stored model was parsed from).
fn appeared_include(root: &Path, dme_path: &Path, paths: &[PathBuf]) -> Option<String> {
    let text = std::fs::read_to_string(dme_path).ok()?;
    let known: std::collections::HashSet<String> = paths.iter().map(|p| norm_in(root, p)).collect();
    let base = dme_path.parent().unwrap_or(root);
    for line in text.lines() {
        let Some(rest) = line.trim_start().strip_prefix("#include") else { continue };
        let Some(name) = rest.trim().strip_prefix('"').and_then(|r| r.split('"').next()) else { continue };
        if !name.to_ascii_lowercase().ends_with(".dm") {
            continue;
        }
        let rel = PathBuf::from(name.replace('\\', "/"));
        if known.contains(&norm_in(root, &rel)) || known.contains(&norm_in(root, &base.join(&rel))) {
            continue;
        }
        if abs_in(base, &rel).is_file() {
            return Some(name.replace('\\', "/"));
        }
    }
    None
}

/// The base on disk a model's delta is relative to: its id, the content key of each file in it, and the patch of each file that differs
/// from it (as the delta on disk holds them).
struct Disk {
    id: Hash,
    keys: Vec<Hash>,
    known: HashMap<u32, (Hash, Patch)>,
    /// The delta's [`TailState`].
    tail: Option<TailState>,
}

/// What [`update`] made: the model, how many files it parsed and how many patches it applied, and a line saying which and why.
struct Updated {
    model: Parsed,
    parsed: usize,
    patched: usize,
    note: String,
}

/// A model brought up to this tree. `s` is the model to start from (the base on disk, or the last run's model kept in memory) with the
/// content key of every file it reflects, and `s_tail` the [`TailState`] its tail was parsed in (None: the base's); `disk` is the base
/// on disk. A file whose content differs from what `s` reflects gets the delta's patch for its content, else a fresh patch of the file
/// parsed alone. When a tail file's directives differ from the base's, the tail from the first such file on is parsed again in one parse
/// (once per change: the delta keeps its patches). The delta written stays relative to `disk`.
fn update(root: &Path, tree: &Tree, dme_path: &Path, mut s: Base, disk: Disk, s_tail: Option<TailState>) -> Result<Updated, String> {
    // The stored file table lists only the files the preprocessor registered. A `.dm` the `.dme` includes that was missing when the model
    // was parsed (a generated file `analyze gen` had not written yet) is in no table, so comparing keys cannot see it appear: the model
    // would be reused without it. Any included `.dm` that exists now and is not in the table is a full parse.
    if let Some(appeared) = appeared_include(root, dme_path, &s.paths) {
        return Err(format!("{} appeared", appeared));
    }
    let now: Vec<Hash> = super::par_map(&s.paths, |p| key_of(tree, root, p));
    if disk.keys.len() != s.paths.len() {
        return Err("the base on disk has another file table".to_string());
    }
    let n = s.paths.len();
    // The tail: its directives now, the first file whose directives differ from the base's (`s.directive` and `s.dlines` are the base's
    // table: a model kept in memory carries the base's), and the tail state this tree must be in.
    let tail = tail_start(tree, root, &s.paths);
    let (_, tail_directive, tail_dlines) = table(tree, root, &s.paths[tail..]);
    let dirty: Option<usize> = (tail..n).find(|&i| (tail_directive[i - tail], tail_dlines[i - tail]) != (s.directive[i], s.dlines[i]));
    let tail_state = |from: usize| -> TailState {
        let mut h = blake3::Hasher::new();
        for k in &now[from..] {
            h.update(&k.to_le_bytes());
        }
        (from as u32, u128::from_le_bytes(h.finalize().as_bytes()[..16].try_into().unwrap()))
    };
    let want: Option<TailState> = dirty.map(tail_state);
    let mut known = disk.known;
    // Where the tail is parsed again from, if it is: when the tail state this tree needs is not the one `s` reflects, from the first file
    // either state parsed again (the files before it are in the base's macro state in both).
    let mut tail_from: Option<usize> = None;
    let mut tail_patches: Vec<(u32, Hash, Patch)> = Vec::new();
    let mut note_tail = String::new();
    if want != s_tail {
        let from_delta = want.is_some() && want == disk.tail && s_tail.is_none() && (dirty.unwrap()..n).all(|i| known.get(&(i as u32)).is_some_and(|(k, _)| *k == now[i]));
        if from_delta {
            // The delta holds this tail state's patches: take them.
            for i in dirty.unwrap()..n {
                let (k, p) = known.remove(&(i as u32)).unwrap();
                tail_patches.push((i as u32, k, p));
            }
            note_tail = format!("; the tail from {} as the delta holds it", name_files(root, &s.paths, &[dirty.unwrap()]));
        } else {
            let from = [dirty, s_tail.map(|t| t.0 as usize)].into_iter().flatten().min().unwrap();
            tail_from = Some(from);
        }
    }
    // A patch the delta holds for a tail file was made in the delta's tail state: valid only in that state. Such a file is parsed again.
    let mut dropped: std::collections::HashSet<usize> = std::collections::HashSet::new();
    if disk.tail.is_some() && disk.tail != want {
        dropped.extend(known.keys().map(|i| *i as usize).filter(|i| *i >= tail));
        known.retain(|i, _| (*i as usize) < tail);
    }
    // What the model must change (its content differs from what `s` reflects) and what the delta must hold (it differs from the base).
    let tail_lo = tail_from.unwrap_or(n);
    let in_tail_parse = |i: usize| i >= tail_lo || (!tail_patches.is_empty() && i >= dirty.unwrap_or(n));
    let changed: Vec<usize> = (0..n).filter(|&i| now[i] != s.keys[i] && !in_tail_parse(i)).collect();
    let off_base: Vec<usize> = (0..n).filter(|&i| now[i] != disk.keys[i] && !in_tail_parse(i)).collect();
    let files = file_list(&s.paths);
    let id = disk.id;
    let before: std::collections::BTreeSet<(u32, Hash)> = known.iter().map(|(i, (k, _))| (*i, *k)).collect();
    let mut to_parse: Vec<usize> = Vec::new();
    // Patches to splice onto `s`, and the delta's patches of the files that differ from the base but not from `s` (kept as they are).
    let mut patches: Vec<(u32, Hash, Patch)> = Vec::new();
    let mut kept: Vec<(u32, Hash, Patch)> = Vec::new();
    let changed_set: std::collections::HashSet<usize> = changed.iter().copied().collect();
    for &i in &changed {
        match known.remove(&(i as u32)) {
            Some((k, p)) if k == now[i] => patches.push((i as u32, k, p)),
            _ => to_parse.push(i),
        }
    }
    for &i in &off_base {
        if changed_set.contains(&i) {
            continue;
        }
        match known.remove(&(i as u32)) {
            Some((k, p)) if k == now[i] => kept.push((i as u32, k, p)),
            // A tail file whose patch was made in another tail state: parsed alone again.
            _ if dropped.contains(&i) => to_parse.push(i),
            _ => return Err(format!("no patch for {} in the delta", crate::util::rel_slash(&abs_in(root, &s.paths[i]), root))),
        }
    }
    if to_parse.len() > MAX_SPLICED {
        return Err(format!("{} files changed", to_parse.len()));
    }
    let dme_norm = norm_in(root, dme_path);
    for &i in &to_parse {
        let p = &s.paths[i];
        let rel = crate::util::rel_slash(&abs_in(root, p), root);
        if norm_in(root, p) == dme_norm || !rel.ends_with(".dm") || crate::scopes::is_defines(&rel) {
            return Err(format!("{} changed", rel));
        }
        let Some(text) = text_of(tree, root, p) else { return Err(format!("{} unreadable", rel)) };
        // A file whose directives changed changes what later files see: a directive added, removed or edited (a `#define` value, an
        // `#undef`, an `#if` around one), or one that holds or held none on only one side. One whose directives are as they were (a
        // body edit in a file that defines macros) is parsed alone like any other: from the macro state at its start, through its own
        // directives. An `#include` would parse another file's text into it. (A tail file's changed directives are the tail parse's.)
        let has = mutates_macros(&text);
        let had = s.directive.get(i).copied().unwrap_or(true);
        if has || had {
            let same = has && had && !includes_files(&text) && raw_text(root, p).is_some_and(|r| s.dlines.get(i).is_some_and(|d| *d == directive_digest(&r)));
            if !same {
                return Err(format!("{} changed a preprocessor directive", rel));
            }
        }
    }
    // The patched files' directives are the base's (checked when their patch was made), so the base's flags and digests are the tree's.
    let parsed = to_parse.len() + tail_from.map(|f| n - f).unwrap_or(0);
    let hist = if !to_parse.is_empty() || tail_from.is_some() {
        Some(load_defines(&crate::incr::dir().ok_or("no cache dir")?.join(FILE), s.generation).ok_or("no stored macro history")?)
    } else {
        None
    };
    if !to_parse.is_empty() {
        let hist = hist.clone().unwrap();
        let jobs: Vec<(usize, Option<dreammaker::FileId>)> = to_parse.iter().map(|&i| (i, files.get_id(&s.paths[i]))).collect();
        let made: Vec<Result<(u32, Hash, Patch), String>> = super::par_map(&jobs, |&(i, fid)| {
            let target = &s.paths[i];
            let fid = fid.ok_or("no file id")?;
            // The file alone, from the macro state at its start, then the file after it (the parser places the end of the file's last
            // statement at the next token, which must be what follows it in the whole tree).
            let mut read: Vec<(PathBuf, PathBuf)> = vec![(target.clone(), abs_in(root, target))];
            if let Some(next) = s.paths.get(i + 1) {
                read.push((next.clone(), abs_in(root, next)));
            }
            let tp = std::time::Instant::now();
            let partial = super::parse_source(dme_path, &s.paths, super::Source::Alone(hist.clone(), read), false, None)?;
            if partial.files.get_id(target) != Some(fid) {
                return Err("the partial parse named the file differently".to_string());
            }
            if trace() {
                eprintln!("analyze: model store: parsed {} alone in {:.1?} ({} error(s) of the partial parse)", crate::util::rel_slash(&abs_in(root, target), root), tp.elapsed(), partial.errors.len());
                for e in partial.errors.iter().take(3) {
                    eprintln!("analyze: model store:   {}", e);
                }
            }
            Ok((i as u32, now[i], Patch { tree: partial.objtree.file_patch_with(fid, partial.mentions.as_ref()), errors: errors_in(&partial.errors, target) }))
        });
        for m in made {
            patches.push(m?);
        }
    }
    if let Some(from) = tail_from {
        // The tail from `from` on, in one parse from the base's macro state at its start: every file in it sees the tail's directives
        // as they are now.
        let tp = std::time::Instant::now();
        let read: Vec<(PathBuf, PathBuf)> = s.paths[from..].iter().map(|p| (p.clone(), abs_in(root, p))).collect();
        let partial = super::parse_source(dme_path, &s.paths, super::Source::Alone(hist.clone().unwrap(), read), false, None)?;
        for i in from..n {
            let fid = files.get_id(&s.paths[i]).ok_or("no file id")?;
            if partial.files.get_id(&s.paths[i]) != Some(fid) {
                return Err("the tail parse named a file differently".to_string());
            }
            tail_patches.push((i as u32, now[i], Patch { tree: partial.objtree.file_patch_with(fid, partial.mentions.as_ref()), errors: errors_in(&partial.errors, &s.paths[i]) }));
        }
        let why = match (dirty, s_tail) {
            (Some(d), _) if d == from => format!("the directives of {} differ from the stored model's", name_files(root, &s.paths, &[d])),
            (Some(_), _) => "a tail file the last tail parse covered".to_string(),
            (None, _) => "the tail's directives are the stored model's again".to_string(),
        };
        note_tail = format!("; the tail from {} parsed again ({} files, {:.1?}): {}", name_files(root, &s.paths, &[from]), n - from, tp.elapsed(), why);
        if trace() {
            eprintln!("analyze: model store: parsed the tail from {} ({} files) in {:.1?} ({} error(s) of the partial parse)", name_files(root, &s.paths, &[from]), n - from, tp.elapsed(), partial.errors.len());
        }
    }
    let patched = patches.len() + tail_patches.len();
    // The errors: `s`'s, less those of each file a patch now replaces, plus that patch's own (a fixed file's old errors leave with it).
    {
        let mut touched: Vec<&Patch> = Vec::new();
        let mut prefixes: Vec<String> = Vec::new();
        for (i, _, p) in patches.iter().chain(tail_patches.iter()) {
            prefixes.push(format!("{}:", s.paths[*i as usize].display()));
            touched.push(p);
        }
        if !touched.is_empty() {
            s.errors.retain(|e| !prefixes.iter().any(|pre| e.starts_with(pre.as_str())));
            for p in touched {
                s.errors.extend(p.errors.iter().cloned());
            }
        }
    }
    let mut structural = false;
    let mut refold = false;
    for (i, _, p) in patches.iter().chain(tail_patches.iter()) {
        let target = &s.paths[*i as usize];
        let fid = files.get_id(target).ok_or("no file id")?;
        let done = s.objtree.splice_patch_ex(fid, &p.tree).map_err(|e| format!("{}: {}", crate::util::rel_slash(&abs_in(root, target), root), e))?;
        structural |= done.structural;
        refold |= done.fields_changed;
    }
    if refold {
        s.objtree.refold_fields()?;
    }
    s.errors.retain(|error| !resolved_override(&s.objtree, error));
    let note = {
        let mut parts: Vec<String> = Vec::new();
        if !to_parse.is_empty() {
            parts.push(format!("{} file(s) parsed alone ({}: edited)", to_parse.len(), name_files(root, &s.paths, &to_parse)));
        }
        let from_delta = patches.len() - to_parse.len();
        if from_delta > 0 {
            parts.push(format!("{} patch(es) from the delta", from_delta));
        }
        if parts.is_empty() && note_tail.is_empty() {
            parts.push("nothing changed".to_string());
        }
        if structural {
            parts.push("proc definitions added or removed".to_string());
        }
        format!("{}{}", parts.join(", "), note_tail)
    };
    // The delta relative to the base: what this run spliced for files that differ from the base, what it kept, and the tail's patches
    // (all of them while the tail differs from the base's: a file with the base's content still parses differently after it).
    let tail_keep = |i: u32, k: Hash| -> bool { dirty.is_some_and(|d| i as usize >= d) || disk.keys[i as usize] != k };
    let mut patches: Vec<(u32, Hash, Patch)> = patches.into_iter().filter(|(i, k, _)| disk.keys[*i as usize] != *k).collect();
    patches.extend(tail_patches.into_iter().filter(|(i, k, _)| tail_keep(*i, *k)));
    patches.extend(kept);
    // The delta's other tail patches still in `known` (a tail state the delta holds and this tree is in already, kept as they are).
    if want.is_some() && want == disk.tail && s_tail == want {
        for (i, (k, p)) in known.drain() {
            if i as usize >= tail && tail_keep(i, k) && !patches.iter().any(|(j, _, _)| *j == i) {
                patches.push((i, k, p));
            }
        }
    }
    patches.sort_by_key(|(i, _, _)| *i);
    if hostio::var_os("MODEL_VERIFY").is_some() && patched > 0 {
        let full = super::parse_dme(dme_path, &[], None)?;
        let a = bincode::serialize(&normalized(&s.objtree)).map_err(|e| e.to_string())?;
        let b = bincode::serialize(&normalized(&full.objtree)).map_err(|e| e.to_string())?;
        if a != b {
            if let Some(d) = hostio::var_os("MODEL_VERIFY_DUMP") {
                let d = PathBuf::from(d);
                let _ = std::fs::write(d.join("spliced.bin"), &a);
                let _ = std::fs::write(d.join("full.bin"), &b);
            }
            eprintln!("analyze: model store: VERIFY FAILED: the updated model differs from a full parse ({} vs {} bytes); using the full parse", a.len(), b.len());
            for d in s.objtree.differences(&full.objtree, 12) {
                eprintln!("analyze: model store:   {}", d);
            }
            return Err("verify failed".to_string());
        }
        eprintln!("analyze: model store: verify ok");
    }
    let env = s.env;
    // The tail's keys as they are now (its directives may differ from the base's).
    let tail_keys = {
        let mut directive = s.directive.clone();
        let mut dlines = s.dlines.clone();
        directive[tail..].copy_from_slice(&tail_directive);
        dlines[tail..].copy_from_slice(&tail_dlines);
        tail_keys_of(root, &s.paths, &dlines, &directive, tail)
    };
    // Fold into a new base past REBASE_AT files or REBASE_BYTES of patches (a big file's patch is most of a delta's read time). Not while
    // the tail differs from the base's: the new base would keep the old macro history for it.
    let delta_bytes: usize = patches.iter().map(|(_, _, p)| p.tree.types.iter().map(|t| t.procs.len() * 2048 + t.vals.len() * 256).sum::<usize>()).sum();
    let rebase = want.is_none() && (patches.len() > REBASE_AT || delta_bytes > REBASE_BYTES);
    let delta_changed = before != patches.iter().map(|(i, k, _)| (*i, *k)).collect::<std::collections::BTreeSet<_>>() || disk.tail != want;
    if !rebase && crate::incr::hosted() {
        let disk_patches: HashMap<u32, (Hash, Patch)> = patches.iter().map(|(i, k, p)| (*i, (*k, p.clone()))).collect();
        *PENDING_RESIDENT.lock().unwrap_or_else(|e| e.into_inner()) = Some(ResidentMeta {
            store: crate::incr::dir().map(|d| d.join(FILE)).unwrap_or_default(),
            engine: s.engine.clone(),
            dme: s.dme,
            paths: s.paths.clone(),
            keys: now.clone(),
            directive: s.directive.clone(),
            dlines: s.dlines.clone(),
            env,
            errors: s.errors.clone(),
            generation: s.generation,
            disk_id: id,
            disk_keys: disk.keys.clone(),
            disk_patches,
            disk_tail: want,
            tail: want,
        });
    }
    if rebase {
        // Fold the patches into a new base (written on a side thread once the model is in the memo).
        let (keys, directive, dlines) = (now, s.directive.clone(), s.dlines.clone());
        let dir = crate::incr::dir().ok_or("no cache dir")?;
        let _ = std::fs::remove_file(dir.join(DELTA));
        let defines = load_defines(&dir.join(FILE), s.generation).map(|d| (*d).clone());
        *PENDING_META.lock().unwrap() = Some(Meta { path: dir.join(FILE), defines, dme: s.dme, paths: s.paths.clone(), keys, directive, dlines, env, errors: s.errors.clone() });
    } else if delta_changed {
        // The delta now describes exactly the files that differ from the base (a file back at its base content needs no patch).
        if let Some(dir) = crate::incr::dir() {
            let d = Delta { engine: engine(), base: id, patches, tail: want };
            if let Ok(bytes) = bincode::serialize(&d) {
                let path = dir.join(DELTA);
                let tmp = path.with_extension(format!("tmp{}", std::process::id()));
                if std::fs::write(&tmp, &bytes).is_ok() && std::fs::rename(&tmp, &path).is_err() {
                    let _ = std::fs::remove_file(&tmp);
                }
                if trace() {
                    eprintln!("analyze: model store: wrote the delta ({} file(s), {} KB)", d.patches.len(), bytes.len() >> 10);
                }
            }
            hostio::discard(d);
        }
    } else {
        hostio::discard(patches);
    }
    // A structural splice (a proc entry added or removed) changes the structure digest: computed again from the tree.
    let structure = (!structural).then_some(s.structure);
    Ok(Updated {
        model: Parsed { objtree: s.objtree, files, errors: s.errors, env: Some(env), structure, defines: None, raw: None, fatal: false, tail: Some(tail_keys), mentions: None },
        parsed,
        patched,
        note,
    })
}

/// A tree with every symbol id and type doc comment cleared: what `MODEL_VERIFY` compares. A spliced proc declaration keeps the id its
/// file's parse gave it, and an existing type keeps its docs (`ObjectTree::clear_type_docs`); the analyzer reads neither.
fn normalized(t: &ObjectTree) -> ObjectTree {
    let mut b = bincode::serialize(t).ok().and_then(|b| bincode::deserialize::<ObjectTree>(&b).ok()).unwrap_or_default();
    b.clear_symbol_ids();
    b.clear_type_docs();
    b
}

/// Called once the model is in the memo: writes a new base on a side thread when this run parsed the tree or folded the delta, and
/// remembers the model for [`keep_resident`].
pub fn save_later(handle: std::sync::Arc<super::SemBox>) {
    if PENDING_RESIDENT.lock().unwrap_or_else(|e| e.into_inner()).is_some() {
        *RUN_MODEL.lock().unwrap_or_else(|e| e.into_inner()) = Some(handle.clone());
    }
    let Some(meta) = PENDING_META.lock().unwrap().take() else { return };
    let hosted = crate::incr::hosted();
    let t = std::thread::Builder::new().name("model-store".into()).spawn(move || {
        let Some(sem) = handle.sem.as_ref() else { return };
        let t0 = std::time::Instant::now();
        let (slices, types) = sem.objtree.parts(16);
        // The slices first, then the header naming them: a reader that sees the new header finds its slices (a stale header with new
        // slices fails to decode or names a different engine and is a full parse).
        let generation = h128(format!("{}|{:?}", std::process::id(), std::time::SystemTime::now()).as_bytes());
        let idx: Vec<usize> = (0..slices.len()).collect();
        let sizes: Vec<Option<usize>> = super::map_partitions(&idx, |&i| {
            // serialize() walks every node twice to size the output first.
            let mut b = Vec::with_capacity(1 << 20);
            bincode::serialize_into(&mut b, slices[i]).ok()?;
            let p = slice_path(&meta.path, generation, i);
            let tmp = p.with_extension(format!("tmp{}", std::process::id()));
            let done = std::fs::write(&tmp, &b).is_ok() && std::fs::rename(&tmp, &p).is_ok();
            let size = b.len();
            hostio::discard(b);
            done.then_some(size)
        });
        let Some(slice_bytes) = sizes.into_iter().sum::<Option<usize>>() else { return };
        if let Some(d) = &meta.defines {
            let p = defines_path(&meta.path, generation);
            let tmp = p.with_extension(format!("tmp{}", std::process::id()));
            let done = bincode::serialize(d).map(|b| std::fs::write(&tmp, &b).is_ok()).unwrap_or(false) && std::fs::rename(&tmp, &p).is_ok();
            if !done {
                return;
            }
        }
        let r = StoredRef { engine: &engine(), dme: meta.dme, paths: &meta.paths, keys: &meta.keys, directive: &meta.directive, dlines: &meta.dlines, env: meta.env, structure: sem.structure_digest(), errors: &meta.errors, slices: slices.len(), generation, types };
        let Ok(bytes) = bincode::serialize(&r) else { return };
        let tmp = meta.path.with_extension(format!("tmp{}", std::process::id()));
        if std::fs::write(&tmp, &bytes).is_err() || std::fs::rename(&tmp, &meta.path).is_err() {
            let _ = std::fs::remove_file(&tmp);
            return;
        }
        // A new or rebased model can serve the next generation pass too.
        // Publish only after the on-disk header commits the same generation.
        if hosted {
            *PENDING_RESIDENT.lock().unwrap_or_else(|e| e.into_inner()) = Some(ResidentMeta {
                store: meta.path.clone(), engine: engine(), dme: meta.dme, paths: meta.paths,
                disk_id: base_key(meta.dme, &meta.keys), disk_keys: meta.keys.clone(),
                keys: meta.keys, directive: meta.directive, dlines: meta.dlines, env: meta.env,
                errors: meta.errors, generation, disk_patches: HashMap::new(), disk_tail: None, tail: None,
            });
            *RUN_MODEL.lock().unwrap_or_else(|e| e.into_inner()) = Some(handle.clone());
        }
        // The slices of older generations (a reader still holding an older header already read them, or reads them as a miss).
        let keep = format!("{:032x}", generation);
        if let (Some(dir), Some(stem)) = (meta.path.parent(), meta.path.file_stem().and_then(|s| s.to_str())) {
            if let Ok(rd) = std::fs::read_dir(dir) {
                for e in rd.filter_map(|e| e.ok()) {
                    let name = e.file_name().to_string_lossy().to_string();
                    if name.starts_with(&format!("{}.", stem)) && name.ends_with(".bin") && name.len() > stem.len() + 33 && !name.contains(&keep) {
                        let _ = std::fs::remove_file(e.path());
                    }
                }
            }
        }
        if trace() {
            eprintln!("analyze: model store: wrote {} MB in {:.1?}", (bytes.len() + slice_bytes) >> 20, t0.elapsed());
        }
        hostio::discard(bytes);
    });
    if let Ok(t) = t {
        *WRITER.lock().unwrap() = Some(t);
    }
}

/// Waits for the model write (called before the process exits).
pub fn finish() {
    if let Some(t) = WRITER.lock().unwrap().take() {
        let _ = t.join();
    }
}

/// The end of a hosted run: keeps the run's model decoded for the next run of the same store, when this run brought a stored model up to
/// date (nothing else may still hold the model then: the run is over).
pub fn keep_resident() {
    let meta = PENDING_RESIDENT.lock().unwrap_or_else(|e| e.into_inner()).take();
    let handle = RUN_MODEL.lock().unwrap_or_else(|e| e.into_inner()).take();
    let (Some(meta), Some(handle)) = (meta, handle) else { return };
    let t0 = std::time::Instant::now();
    // The model's structure as the run left it (a splice that added or removed a proc entry changed the stored one).
    let Some((objtree, structure)) = super::SemBox::into_objtree_and_structure(handle) else {
        if trace() {
            eprintln!("analyze: model store: the run's model is still shared; not kept in memory");
        }
        return;
    };
    let base = Base {
        engine: meta.engine,
        dme: meta.dme,
        paths: meta.paths,
        keys: meta.keys,
        directive: meta.directive,
        dlines: meta.dlines,
        env: meta.env,
        structure,
        errors: meta.errors,
        generation: meta.generation,
        objtree,
    };
    *RESIDENT.lock().unwrap_or_else(|e| e.into_inner()) =
        Some(Resident { store: meta.store, base, disk_id: meta.disk_id, disk_keys: meta.disk_keys, disk_patches: meta.disk_patches, disk_tail: meta.disk_tail, tail: meta.tail });
    if trace() {
        eprintln!("analyze: model store: kept the model in memory in {:.1?}", t0.elapsed());
    }
}

/// Whether a model is kept in memory for the store at `dir`: the read-ahead then has nothing to read.
pub fn resident_for(dir: &Path) -> bool {
    RESIDENT.lock().unwrap_or_else(|e| e.into_inner()).as_ref().is_some_and(|r| r.store == dir.join(FILE))
}

/// Drops the prewarmed model and the one kept in memory (a hosting process sheds them when idle or short of memory).
pub fn shed() {
    *PREWARMED.lock().unwrap_or_else(|e| e.into_inner()) = None;
    *RESIDENT.lock().unwrap_or_else(|e| e.into_inner()) = None;
}

/// Run state for `crate::host::reset_run_state`: the store writer joined (it holds the run's model) and the pending meta. The
/// prewarmed model stays.
pub(crate) fn reset() {
    if let Some(t) = WRITER.lock().unwrap_or_else(|e| e.into_inner()).take() {
        let _ = t.join();
    }
    *PENDING_META.lock().unwrap_or_else(|e| e.into_inner()) = None;
    *PENDING_RESIDENT.lock().unwrap_or_else(|e| e.into_inner()) = None;
    *RUN_MODEL.lock().unwrap_or_else(|e| e.into_inner()) = None;
}

#[cfg(test)]
mod directive_tests {
    use super::directive_digest;

    #[test]
    fn override_errors_are_checked_against_the_complete_hierarchy() {
        use crate::tree::{SourceFile, Tree};
        let root = tempfile::tempdir().unwrap();
        let text = "/datum/base\n\tvar/points = 1\n/datum/base/child\n\tpoints = 2\n";
        let file = "code/fixture.dm";
        std::fs::create_dir(root.path().join("code")).unwrap();
        std::fs::write(root.path().join(file), text).unwrap();
        let sem = crate::sem::Sem::build(root.path(), &Tree::from_files(vec![SourceFile::from_text(file, text)])).unwrap();
        let check = |error| super::resolved_override(&sem.objtree, error);
        assert!(check("file.dm:3:1: error: bad parent type for /datum/base/child: /datum/base"));
        assert!(!check("file.dm:3:1: error: bad parent type for /datum/base/child: /datum"));
        assert!(!check("file.dm:3:1: error: bad parent type for /datum/base/child: /datum/typo"));
        assert!(check("file.dm:4:1: error: undefined var 'points' on type '/datum/base/child'"));
        assert!(!check("file.dm:4:1: error: undefined var 'point' on type '/datum/base/child'"));
        assert!(!check("file.dm:4:1: error: undefined var 'points' on type '/datum/other'"));
        assert!(!check("file.dm:4:1: error: missing expression"));
    }

    const BASE: &str = "#define FOO \"a\"\n/proc/p()\n\treturn FOO\n#ifdef FOO\n/proc/q()\n\treturn 1\n#endif\n#undef FOO\n";

    #[test]
    fn a_body_edit_keeps_the_digest() {
        let edited = BASE.replace("return 1", "return 2 // and more\n\tworld.log << \"x\"");
        assert_eq!(directive_digest(BASE), directive_digest(&edited));
    }

    #[test]
    fn a_directive_change_moves_the_digest() {
        assert_ne!(directive_digest(BASE), directive_digest(&BASE.replace("\"a\"", "\"b\"")), "a #define value");
        assert_ne!(directive_digest(BASE), directive_digest(&format!("{BASE}#undef BAR\n")), "an added #undef");
        assert_ne!(directive_digest(BASE), directive_digest(&BASE.replace("#ifdef FOO", "#ifndef FOO")), "a condition");
        assert_ne!(directive_digest(BASE), directive_digest(&BASE.replace("#define FOO \"a\"", "#define FOO(x) \"a\"")), "a function-like macro");
    }

    #[test]
    fn a_directive_inside_a_comment_or_string_is_not_one() {
        let commented = BASE.replace("/proc/p()", "/*\n#define BAR 1\n*/\n/proc/p()");
        assert_eq!(directive_digest(BASE), directive_digest(&commented));
        let block = BASE.replace("return FOO", "return {\"\n#define BAR 1\n\"}");
        assert_eq!(directive_digest(BASE), directive_digest(&block));
        // Commenting a real #define out is a change.
        assert_ne!(directive_digest(BASE), directive_digest(&BASE.replace("#undef FOO", "/*\n#undef FOO\n*/")));
    }
}
