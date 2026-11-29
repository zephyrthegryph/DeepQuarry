//! The icon repack step, natively (`dmbc steps icons`): every `foo.dmi.toml` + `foo.png` pair under the roots becomes
//! `<output>/<same path>/foo.dmi` (`icons/effects/x.dmi.toml` -> `icons/gen/icons/effects/x.dmi`). Formerly
//! `tools/dq_icons/build_step.py`, which stays as the fallback for a compiler too old to have this (it answers exit 10).
//!
//! The record, `<output>/.icons-record.json`, holds per source the SHA-256 of its inputs (PNG bytes, a separator, TOML bytes), the
//! SHA-256 and size of the output written for them, and the stat fingerprints (`size:mtime_ns`) of the two inputs and the output.
//! An output is regenerated when it is missing, when its inputs' hash differs from the record, or when its bytes differ from the
//! recorded hash or fail [`png::validate`]. The no-change path reads no file: a pair whose input and output fingerprints all equal
//! the record is current. A fingerprint that moved (a branch switch rewrites mtimes) costs a hash of that pair; an output whose
//! fingerprint moved is hashed and validated. A record of another format or generator ([`png::GENERATOR`]) counts as none: every
//! output is regenerated once, to the canonical bytes. `--verify` hashes and validates every output whatever the fingerprints say
//! (a torn write that kept the file's size and mtime is invisible to the stat check; the writes below make new ones impossible).
//!
//! Outputs are written to a temporary file in the same directory, flushed to disk (`sync_all`) and renamed over the old one, so a
//! crash or power loss leaves either the old file or the new one; the record is written the same way after the outputs.
//!
//! The output store: a missing or stale output whose input hash is in the machine-wide store of generated outputs ([`cache_root`],
//! keyed by generator and input hash) is copied from it once its bytes check out; every output encoded here is added to it, so only
//! the first worktree to see an input encodes it.
//!
//! Seeding: a missing or stale output whose inputs match the seed tree's record (`DQ_ICON_SEED`, else the main checkout's own
//! output tree when this is a worktree) is copied from it, but only when the seed's generator is ours and the seed file's bytes hash
//! to the seed's recorded output hash and validate; anything else is regenerated.
//!
//! Then outputs without a source (and their legacy `.hash` sidecars, and temporary files a killed run left) are deleted.
//! `--check` only reports: exit 10 when there is work to do, 0 when none (the old contract). `DQ_ICON_FORCE_HASH=1` ignores the
//! fingerprints (hashes every input and output). `DQ_ICON_WORKERS` (1-32, default 4) is the regeneration pool: at most that many
//! sheets in memory (some are hundreds of MB) and that many threads (a big sheet's deflate segments share them); the checks use 8. `DQ_BUILD_PID` names the build process: the step exits when it does.

use crate::{png, py, repack};
use rayon::prelude::*;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::collections::{BTreeMap, HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Mutex;

pub const RECORD_NAME: &str = ".icons-record.json";
pub const RECORD_FORMAT: u32 = 1;
const INPUT_SEPARATOR: &[u8] = b"\x00png-toml-separator\x00";

#[derive(Serialize, Deserialize, Clone, PartialEq, Debug)]
pub struct Entry {
    /// SHA-256 of PNG bytes + separator + TOML bytes.
    pub input: String,
    /// SHA-256 and size of the output written for that input.
    pub output: String,
    pub size: u64,
    /// `png_sig|toml_sig` and the output's `size:mtime_ns` when the entry was last confirmed.
    pub src: String,
    pub dmi: String,
}

#[derive(Serialize, Deserialize, Default)]
pub struct Record {
    pub format: u32,
    pub generator: String,
    pub entries: BTreeMap<String, Entry>,
}

impl Record {
    pub fn load(path: &Path) -> Option<Record> {
        let r: Record = serde_json::from_slice(&std::fs::read(path).ok()?).ok()?;
        (r.format == RECORD_FORMAT && r.generator == png::GENERATOR).then_some(r)
    }
}

#[derive(Default, Clone)]
pub struct Options {
    pub verify: bool,
    pub check_only: bool,
}

pub fn sha256_hex(parts: &[&[u8]]) -> String {
    let mut h = Sha256::new();
    for p in parts {
        h.update(p);
    }
    h.finalize().iter().map(|b| format!("{b:02x}")).collect()
}

fn sig(meta: &std::fs::Metadata) -> String {
    format!("{}:{}", meta.len(), py::mtime_ns(meta))
}

/// `DQ_ICON_WORKERS`: a plain decimal 1-32 (no sign, padding or leading zero), default 4.
pub fn configured_workers(raw: Option<&str>) -> Result<usize, String> {
    let Some(raw) = raw else { return Ok(4) };
    let ok = !raw.is_empty() && raw.len() <= 2 && raw.bytes().all(|b| b.is_ascii_digit()) && !raw.starts_with('0');
    match raw.parse::<usize>() {
        Ok(n) if ok && (1..=32).contains(&n) => Ok(n),
        _ => Err(format!("DQ_ICON_WORKERS must be a whole number from 1 to 32, not {:?}", raw.chars().take(20).collect::<String>())),
    }
}

/// `Path.rglob("*.dmi.toml")` under `root/top` (case-insensitive on Windows), skipping the output tree; relative `/` paths, and
/// the stat of every file seen.
fn gather(root: &Path, top: &str, output: &str, out: &mut Vec<String>, listing: &mut HashMap<String, String>) {
    fn rec(dir: &Path, rel: &str, skip: &str, out: &mut Vec<String>, listing: &mut HashMap<String, String>) {
        let Ok(read) = std::fs::read_dir(dir) else { return };
        for entry in read.filter_map(Result::ok) {
            let name = entry.file_name().to_string_lossy().into_owned();
            let child = format!("{rel}/{name}");
            let Ok(kind) = entry.file_type() else { continue };
            if kind.is_dir() {
                if normcase(&child) != skip {
                    rec(&entry.path(), &child, skip, out, listing);
                }
            } else if kind.is_file() {
                if let Ok(meta) = entry.metadata() {
                    listing.insert(child.clone(), sig(&meta));
                }
                let matched = if cfg!(windows) { name.to_lowercase().ends_with(".dmi.toml") } else { name.ends_with(".dmi.toml") };
                if matched {
                    out.push(child);
                }
            }
        }
    }
    let top = top.trim_end_matches('/');
    let dir = root.join(top);
    if dir.is_dir() {
        rec(&dir, top, &normcase(output), out, listing);
    }
}

/// Every file under the output tree: `.dmi` files with their stat, and everything else by name.
fn walk_outputs(root: &Path, output: &str, dmis: &mut HashMap<String, String>, others: &mut Vec<(String, std::fs::Metadata)>) {
    fn rec(dir: &Path, rel: &str, dmis: &mut HashMap<String, String>, others: &mut Vec<(String, std::fs::Metadata)>) {
        let Ok(read) = std::fs::read_dir(dir) else { return };
        for entry in read.filter_map(Result::ok) {
            let name = entry.file_name().to_string_lossy().into_owned();
            let child = format!("{rel}/{name}");
            let Ok(kind) = entry.file_type() else { continue };
            if kind.is_dir() {
                rec(&entry.path(), &child, dmis, others);
            } else if let Ok(meta) = entry.metadata() {
                if name.ends_with(".dmi") {
                    dmis.insert(child, sig(&meta));
                } else {
                    others.push((child, meta));
                }
            }
        }
    }
    rec(&root.join(output), output, dmis, others);
}

fn normcase(p: &str) -> String {
    if cfg!(windows) {
        p.to_lowercase().replace('\\', "/")
    } else {
        p.to_string()
    }
}

static TMP_SEQ: AtomicUsize = AtomicUsize::new(0);

/// Writes `bytes` to `path` atomically: a temporary file beside it, flushed to disk, renamed over it.
pub fn write_atomic(path: &Path, bytes: &[u8]) -> std::io::Result<()> {
    use std::io::Write;
    let dir = path.parent().unwrap_or(Path::new("."));
    std::fs::create_dir_all(dir)?;
    let name = path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
    let tmp = dir.join(format!(".{name}.{}-{}.tmp", std::process::id(), TMP_SEQ.fetch_add(1, Ordering::Relaxed)));
    let result = (|| {
        let mut f = std::fs::File::create(&tmp)?;
        f.write_all(bytes)?;
        f.sync_all()?;
        drop(f);
        // A reader holding the old file open without FILE_SHARE_DELETE (a scanner, a compile) refuses the rename for a moment.
        let mut tries = 0;
        loop {
            match std::fs::rename(&tmp, path) {
                Ok(()) => return Ok(()),
                Err(e) if tries < 40 && e.kind() == std::io::ErrorKind::PermissionDenied => {
                    tries += 1;
                    std::thread::sleep(std::time::Duration::from_millis(50));
                }
                Err(e) => return Err(e),
            }
        }
    })();
    if result.is_err() {
        let _ = std::fs::remove_file(&tmp);
    }
    result
}

/// The output tree in the repository's main checkout when `root` is a linked worktree (its `.git` is a `gitdir:` file).
fn main_checkout_output(root: &Path, output: &str) -> Option<PathBuf> {
    let dotgit = std::fs::read_to_string(root.join(".git")).ok()?;
    let gitdir = PathBuf::from(dotgit.strip_prefix("gitdir:")?.trim());
    let gitdir = if gitdir.is_absolute() { gitdir } else { root.join(gitdir) };
    let common = std::fs::read_to_string(gitdir.join("commondir")).ok()?;
    let common = gitdir.join(common.trim());
    let common = std::fs::canonicalize(&common).unwrap_or(common);
    Some(common.parent()?.join(output))
}

fn seed_root(root: &Path, output: &str) -> Option<PathBuf> {
    let seed = match std::env::var("DQ_ICON_SEED") {
        Ok(s) if !s.is_empty() => PathBuf::from(s),
        _ => main_checkout_output(root, output)?,
    };
    let seed = std::fs::canonicalize(&seed).ok()?;
    let ours = std::fs::canonicalize(root.join(output)).unwrap_or_else(|_| root.join(output));
    (seed.is_dir() && seed != ours).then_some(seed)
}

/// Exits the process when the build that started it (`DQ_BUILD_PID`) exits: Windows does not end a child with its parent.
fn watch_build() {
    let Some(pid) = std::env::var("DQ_BUILD_PID").ok().and_then(|p| p.parse::<u32>().ok()) else { return };
    #[cfg(windows)]
    {
        type Handle = *mut std::ffi::c_void;
        #[link(name = "kernel32")]
        unsafe extern "system" {
            fn OpenProcess(access: u32, inherit: i32, pid: u32) -> Handle;
            fn WaitForSingleObject(handle: Handle, millis: u32) -> u32;
        }
        let handle = unsafe { OpenProcess(0x0010_0000, 0, pid) } as usize;
        if handle == 0 {
            return;
        }
        std::thread::spawn(move || {
            unsafe { WaitForSingleObject(handle as Handle, u32::MAX) };
            eprintln!("icon-repack: build process (pid {pid}) exited; stopping");
            std::process::exit(3);
        });
    }
    #[cfg(not(windows))]
    std::thread::spawn(move || loop {
        if unsafe { libc_kill(pid as i32, 0) } != 0 {
            eprintln!("icon-repack: build process (pid {pid}) exited; stopping");
            std::process::exit(3);
        }
        std::thread::sleep(std::time::Duration::from_secs(1));
    });
}

#[cfg(not(windows))]
unsafe fn libc_kill(pid: i32, sig: i32) -> i32 {
    unsafe extern "C" {
        fn kill(pid: i32, sig: i32) -> i32;
    }
    unsafe { kill(pid, sig) }
}

#[derive(Clone, Copy, PartialEq)]
enum Origin {
    Cache,
    Seed,
    Regenerated,
}

/// The machine-wide store of generated outputs, shared by every worktree: `<root>/<generator id>/<input hash[..2]>/<input
/// hash>-<output hash>.dmi`. `DQ_ICON_CACHE` names the root (`off` disables it); the default is `<DQ_CACHE_ROOT or
/// E:/dq-cache>/icons-cas` on Windows and none elsewhere. A file is used only when its bytes hash to the output hash in its name
/// and pass [`png::validate`] (a bad one is deleted); a use refreshes its mtime (tools/ci/disk_budget.toml evicts by age and LRU;
/// a miss only costs a regeneration).
pub fn cache_root() -> Option<PathBuf> {
    let root = match std::env::var("DQ_ICON_CACHE") {
        Ok(v) if v == "off" || v == "0" => return None,
        Ok(v) if !v.is_empty() => PathBuf::from(v),
        _ if cfg!(windows) => {
            PathBuf::from(std::env::var("DQ_CACHE_ROOT").ok().filter(|v| !v.is_empty()).unwrap_or_else(|| "E:/dq-cache".into())).join("icons-cas")
        }
        _ => return None,
    };
    let generator = sha256_hex(&[png::GENERATOR.as_bytes()]);
    Some(root.join(&generator[..16]))
}

fn cache_find(dir: &Path, input: &str) -> Option<(PathBuf, String)> {
    let prefix = format!("{input}-");
    std::fs::read_dir(dir.join(input.get(..2)?)).ok()?.filter_map(Result::ok).find_map(|e| {
        let name = e.file_name().to_string_lossy().into_owned();
        let out = name.strip_prefix(&prefix)?.strip_suffix(".dmi")?.to_string();
        Some((e.path(), out))
    })
}

fn cache_has(dir: &Path, input: &str) -> bool {
    cache_find(dir, input).is_some()
}

fn cache_get(dir: &Path, input: &str) -> Option<Vec<u8>> {
    let (path, out) = cache_find(dir, input)?;
    let bytes = std::fs::read(&path).ok()?;
    if sha256_hex(&[&bytes]) != out || png::validate(&bytes).is_err() {
        eprintln!("icon-repack: stored output {} is corrupt; deleted, regenerating", path.display());
        let _ = std::fs::remove_file(&path);
        return None;
    }
    if let Ok(f) = std::fs::File::options().write(true).open(&path) {
        let _ = f.set_modified(std::time::SystemTime::now());
    }
    Some(bytes)
}

fn cache_put(dir: &Path, input: &str, output: &str, bytes: &[u8]) {
    let Some(shard) = input.get(..2) else { return };
    let path = dir.join(shard).join(format!("{input}-{output}.dmi"));
    if !path.exists() {
        let _ = write_atomic(&path, bytes); // best effort: a missing entry only costs another regeneration
    }
}

enum Verdict {
    Current(Entry),
    /// Regenerate (or seed); the input hash, and why.
    Work(String, &'static str),
}

#[derive(Default)]
pub struct Summary {
    pub sources: usize,
    pub by_stat: usize,
    pub rehashed: usize,
    pub regenerated: usize,
    pub seeded: usize,
    pub cached: usize,
    pub published: usize,
    pub seed_rejected: usize,
    pub pruned: usize,
    pub failures: Vec<(String, String)>,
    pub reasons: BTreeMap<&'static str, usize>,
    pub upgraded: bool,
}

/// Runs the step; the exit status (0 done, 1 a source failed, 10 `--check` found work).
pub fn run(root: &Path, output: &str, roots: &[String], opts: &Options) -> (i32, Summary) {
    let output = output.trim_end_matches('/');
    let mut s = Summary::default();
    let force_hash = std::env::var("DQ_ICON_FORCE_HASH").as_deref() == Ok("1");
    let workers = match configured_workers(std::env::var("DQ_ICON_WORKERS").ok().as_deref()) {
        Ok(n) => n,
        Err(e) => {
            s.failures.push(("DQ_ICON_WORKERS".into(), e));
            return (2, s);
        }
    };
    if !opts.check_only {
        watch_build();
    }
    let t0 = std::time::Instant::now();
    let mut tomls = Vec::new();
    let mut listing = HashMap::new();
    for r in roots {
        gather(root, r, output, &mut tomls, &mut listing);
    }
    tomls.sort();
    tomls.dedup();
    crate::trace("icons: sources walked", t0);
    let record_path = root.join(output).join(RECORD_NAME);
    let old = Record::load(&record_path);
    s.upgraded = old.is_none();
    let old = old.unwrap_or_default();
    let mut out_dmis = HashMap::new();
    let mut out_others = Vec::new();
    walk_outputs(root, output, &mut out_dmis, &mut out_others);
    crate::trace("icons: record read, outputs walked", t0);

    // Pairs: (toml, png, out_dmi).
    let pairs: Vec<(String, String, String)> = tomls
        .iter()
        .filter_map(|t| {
            let png = format!("{}.png", &t[..t.len() - ".dmi.toml".len()]);
            listing.contains_key(&png).then(|| (t.clone(), png, format!("{output}/{}", &t[..t.len() - ".toml".len()])))
        })
        .collect();
    s.sources = pairs.len();

    // Pass 1: decide (parallel; reads only what a moved fingerprint asks for).
    // At most 8 threads for the checks (the machine is also a desktop), `workers` for the regenerations.
    let check_pool = rayon::ThreadPoolBuilder::new().num_threads(8).build().expect("icon check pool");
    let verdicts: Vec<Result<Verdict, String>> = check_pool.install(|| pairs
        .par_iter()
        .map(|(toml, png_rel, out_rel)| {
            let src = format!("{}|{}", listing[png_rel], listing[toml]);
            let have = old.entries.get(toml);
            let out_sig = out_dmis.get(out_rel);
            if let (Some(e), Some(o)) = (have, out_sig) {
                if !opts.verify && !force_hash && e.src == src && &e.dmi == o {
                    return Ok(Verdict::Current(e.clone()));
                }
            }
            let input = match have {
                Some(e) if e.src == src && !force_hash => e.input.clone(),
                _ => {
                    let p = std::fs::read(root.join(png_rel)).map_err(|e| format!("{png_rel}: {e}"))?;
                    let t = std::fs::read(root.join(toml)).map_err(|e| format!("{toml}: {e}"))?;
                    sha256_hex(&[&p, INPUT_SEPARATOR, &t])
                }
            };
            let Some(e) = have else { return Ok(Verdict::Work(input, "new")) };
            if e.input != input {
                return Ok(Verdict::Work(input, "inputs changed"));
            }
            if out_sig.is_none() {
                return Ok(Verdict::Work(input, "output missing"));
            }
            let bytes = match std::fs::read(root.join(out_rel)) {
                Ok(b) => b,
                Err(_) => return Ok(Verdict::Work(input, "output unreadable")),
            };
            if bytes.len() as u64 != e.size || sha256_hex(&[&bytes]) != e.output {
                return Ok(Verdict::Work(input, "output differs from its record"));
            }
            if png::validate(&bytes).is_err() {
                return Ok(Verdict::Work(input, "output invalid"));
            }
            let meta = std::fs::metadata(root.join(out_rel)).map_err(|e| format!("{out_rel}: {e}"))?;
            Ok(Verdict::Current(Entry { input, output: e.output.clone(), size: e.size, src, dmi: sig(&meta) }))
        })
        .collect());

    crate::trace("icons: checked", t0);
    let mut entries: BTreeMap<String, Entry> = BTreeMap::new();
    let mut work: Vec<(usize, String)> = Vec::new();
    for (k, v) in verdicts.into_iter().enumerate() {
        let toml = &pairs[k].0;
        match v {
            Ok(Verdict::Current(e)) => {
                if old.entries.get(toml) == Some(&e) {
                    s.by_stat += 1;
                } else {
                    s.rehashed += 1;
                }
                entries.insert(toml.clone(), e);
            }
            Ok(Verdict::Work(input, why)) => {
                *s.reasons.entry(why).or_default() += 1;
                work.push((k, input));
            }
            Err(e) => s.failures.push((toml.clone(), e)),
        }
    }
    let live: HashSet<String> = pairs.iter().map(|p| normcase(&p.2)).collect();
    let stray: Vec<&String> = out_dmis.keys().filter(|o| !live.contains(&normcase(o))).collect();
    let now = std::time::SystemTime::now();
    let leftovers: Vec<&String> = out_others
        .iter()
        .filter(|(rel, meta)| {
            let name = rel.rsplit('/').next().unwrap_or("");
            let old_enough = meta.modified().ok().and_then(|m| now.duration_since(m).ok()).is_some_and(|d| d.as_secs() > 600);
            (name.starts_with('.') && name.ends_with(".tmp") && name.contains(".dmi.") && old_enough)
                || (name.ends_with(".dmi.hash") && !live.contains(&normcase(&rel[..rel.len() - ".hash".len()])))
        })
        .map(|(rel, _)| rel)
        .collect();

    if opts.check_only {
        let busy = !work.is_empty() || !stray.is_empty() || !s.failures.is_empty() || entries.len() != old.entries.len() || entries != old.entries;
        return (if busy { 10 } else { 0 }, s);
    }

    // Pass 2: seed or regenerate, at most `workers` at once.
    let seed = if work.is_empty() { None } else { seed_root(root, output) };
    let seed_record = seed.as_ref().and_then(|d| Record::load(&d.join(RECORD_NAME)));
    let seed_output_prefix = format!("{output}/");
    let cache = cache_root();
    let done = Mutex::new(Vec::<(String, Result<(Entry, Origin), String>)>::new());
    let rejected = AtomicUsize::new(0);
    let one = |k: usize, input: &String| {
            let (toml, png_rel, out_rel) = &pairs[k];
            let out_path = root.join(out_rel);
            let finish = |bytes: &[u8], from: Origin| -> Result<(Entry, Origin), String> {
                write_atomic(&out_path, bytes).map_err(|e| format!("writing {out_rel}: {e}"))?;
                let meta = std::fs::metadata(&out_path).map_err(|e| format!("{out_rel}: {e}"))?;
                let src = format!("{}|{}", listing[png_rel], listing[toml]);
                let output = sha256_hex(&[bytes]);
                if from != Origin::Cache {
                    if let Some(c) = &cache {
                        cache_put(c, input, &output, bytes);
                    }
                }
                Ok((Entry { input: input.clone(), output, size: bytes.len() as u64, src, dmi: sig(&meta) }, from))
            };
            if let Some(b) = cache.as_ref().and_then(|c| cache_get(c, input)) {
                done.lock().unwrap().push((toml.clone(), finish(&b, Origin::Cache)));
                return;
            }
            let seeded = (|| {
                let (dir, rec) = (seed.as_ref()?, seed_record.as_ref()?);
                let e = rec.entries.get(toml).filter(|e| &e.input == input)?;
                let bytes = std::fs::read(dir.join(out_rel.strip_prefix(&seed_output_prefix)?)).ok();
                match bytes {
                    Some(b) if b.len() as u64 == e.size && sha256_hex(&[&b]) == e.output && png::validate(&b).is_ok() => Some(b),
                    _ => {
                        rejected.fetch_add(1, Ordering::Relaxed);
                        if std::env::var_os("DQ_ICON_SEED_DEBUG").is_some() {
                            eprintln!("icon-repack: seed copy of {out_rel} rejected (missing, or its bytes differ from the seed's record, or invalid)");
                        }
                        None
                    }
                }
            })();
            let result = match seeded {
                Some(b) => finish(&b, Origin::Seed),
                None => (|| {
                    let p = std::fs::read(root.join(png_rel)).map_err(|e| format!("{png_rel}: {e}"))?;
                    let t = std::fs::read(root.join(toml)).map_err(|e| format!("{toml}: {e}"))?;
                    if sha256_hex(&[&p, INPUT_SEPARATOR, &t]) != *input {
                        return Err("the source changed while the step ran; build again".to_string());
                    }
                    let text = String::from_utf8(t).map_err(|_| format!("{toml}: not UTF-8"))?;
                    let bytes = repack::repack(&text, &p).map_err(|e| format!("{toml}: {e}"))?;
                    finish(&bytes, Origin::Regenerated)
                })(),
            };
            done.lock().unwrap().push((toml.clone(), result));
    };
    // `workers` sheets in flight at once (memory), biggest first so a 300 MB sheet never starts last; each sheet's filtering and
    // deflate segments run on one shared pool of at most 8 threads, so the big ones use the threads the small ones leave idle.
    let pool = rayon::ThreadPoolBuilder::new().num_threads(8).build().expect("icon repack pool");
    let png_size = |k: usize| listing[&pairs[k].1].split(':').next().and_then(|n| n.parse::<u64>().ok()).unwrap_or(0);
    let mut work = work;
    work.sort_by_key(|(k, _)| std::cmp::Reverse(png_size(*k)));
    let next = AtomicUsize::new(0);
    std::thread::scope(|scope| {
        for _ in 0..workers.min(work.len()) {
            scope.spawn(|| loop {
                let i = next.fetch_add(1, Ordering::Relaxed);
                let Some((k, input)) = work.get(i) else { break };
                pool.install(|| one(*k, input));
            });
        }
    });
    s.seed_rejected = rejected.into_inner();
    for (toml, r) in done.into_inner().unwrap() {
        match r {
            Ok((e, from)) => {
                match from {
                    Origin::Cache => s.cached += 1,
                    Origin::Seed => s.seeded += 1,
                    Origin::Regenerated => s.regenerated += 1,
                }
                entries.insert(toml, e);
            }
            Err(e) => s.failures.push((toml, e)),
        }
    }
    // --verify read every current output: publish the ones the store lacks (a tree generated before the store existed).
    if opts.verify {
        if let Some(c) = &cache {
            s.published = check_pool.install(|| {
                pairs
                    .par_iter()
                    .filter_map(|(toml, _, out_rel)| {
                        let e = entries.get(toml)?;
                        if cache_has(c, &e.input) {
                            return None;
                        }
                        let b = std::fs::read(root.join(out_rel)).ok()?;
                        (sha256_hex(&[&b]) == e.output).then(|| cache_put(c, &e.input, &e.output, &b)).map(|_| 1usize)
                    })
                    .sum()
            });
        }
    }
    if entries != old.entries || s.upgraded {
        let rec = Record { format: RECORD_FORMAT, generator: png::GENERATOR.into(), entries };
        if let Err(e) = write_atomic(&record_path, &serde_json::to_vec(&rec).unwrap_or_default()) {
            eprintln!("icon-repack: could not write {}: {e} (the next run re-hashes)", record_path.display());
        }
    }

    // Pass 3: outputs without a source, their sidecars, a killed run's temporary files; then empty directories.
    for rel in stray.iter().copied().chain(leftovers.iter().copied()) {
        if std::fs::remove_file(root.join(rel)).is_ok() && rel.ends_with(".dmi") {
            s.pruned += 1;
            let _ = std::fs::remove_file(root.join(format!("{rel}.hash")));
        }
    }
    if s.pruned > 0 {
        fn prune_empty(dir: &Path, top: bool) {
            if let Ok(read) = std::fs::read_dir(dir) {
                for e in read.filter_map(Result::ok) {
                    if e.file_type().is_ok_and(|k| k.is_dir()) {
                        prune_empty(&e.path(), false);
                    }
                }
            }
            if !top {
                let _ = std::fs::remove_dir(dir); // only succeeds when empty
            }
        }
        prune_empty(&root.join(output), true);
    }
    (if s.failures.is_empty() { 0 } else { 1 }, s)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn worker_bounds() {
        assert_eq!(configured_workers(None), Ok(4));
        for n in [1usize, 3, 4, 32] {
            assert_eq!(configured_workers(Some(&n.to_string())), Ok(n));
        }
        for raw in ["", "0", "-1", "+4", "04", " 4", "4 ", "1.5", "33", "10000"] {
            assert!(configured_workers(Some(raw)).is_err(), "{raw:?}");
        }
    }
}
