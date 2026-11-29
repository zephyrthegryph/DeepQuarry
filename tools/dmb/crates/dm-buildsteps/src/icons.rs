//! The icon repack's change detection (`tools/dq_icons/build_step.py`), native: decides whether the Python repack would do
//! anything at all, so a build where no icon source changed never starts it.
//!
//! The repack is a no-op exactly when (1) every `*.dmi.toml` under the roots whose `.png` sibling exists has a stat fingerprint
//! (`size:mtime_ns` of the PNG, the TOML, the output `.dmi` and its `.hash` sidecar) equal to its entry in
//! `<output>/.stat-manifest.json` (then it neither hashes nor repacks it), (2) the manifest has no other entries (else it would
//! rewrite the manifest), and (3) no `.dmi` under the output tree lacks a source (else the sweep would delete it). A TOML without
//! a PNG is skipped by the Python too. `DQ_ICON_FORCE_HASH=1` ignores the manifest, so it always runs the Python.

use crate::py;
use std::collections::{HashMap, HashSet};
use std::path::Path;

pub enum IconState {
    UpToDate { sources: usize },
    Stale { why: String },
}

/// `size:mtime_ns`, from the directory listing when the walk saw the file (no open per file), else a stat by path.
fn stat_sig(listing: &HashMap<String, (u64, i64)>, root: &Path, rel: &str) -> Option<String> {
    if let Some((size, mtime)) = listing.get(rel) {
        return Some(format!("{size}:{mtime}"));
    }
    let meta = std::fs::metadata(root.join(rel)).ok()?;
    Some(format!("{}:{}", meta.len(), py::mtime_ns(&meta)))
}

/// `Path.rglob("*.dmi.toml")` under `root/top` (case-insensitive on Windows, hidden names included), relative `/` paths.
fn gather(root: &Path, top: &str, out: &mut Vec<String>, listing: &mut HashMap<String, (u64, i64)>) {
    fn rec(dir: &Path, rel: &str, out: &mut Vec<String>, listing: &mut HashMap<String, (u64, i64)>) {
        let Ok(read) = std::fs::read_dir(dir) else { return };
        for entry in read.filter_map(Result::ok) {
            let name = entry.file_name().to_string_lossy().into_owned();
            let child = format!("{rel}/{name}");
            let Ok(kind) = entry.file_type() else { continue };
            if kind.is_dir() {
                rec(&entry.path(), &child, out, listing);
            } else {
                if kind.is_file() {
                    if let Ok(meta) = entry.metadata() {
                        listing.insert(child.clone(), (meta.len(), py::mtime_ns(&meta)));
                    }
                }
                let matched = if cfg!(windows) { name.to_lowercase().ends_with(".dmi.toml") } else { name.ends_with(".dmi.toml") };
                if matched {
                    out.push(child);
                }
            }
        }
    }
    let dir = root.join(top);
    if dir.exists() {
        rec(&dir, top.trim_end_matches('/'), out, listing);
    }
}

/// Every `.dmi` under the output tree (relative `/` paths under the root).
fn outputs(root: &Path, output: &str, out: &mut Vec<String>) {
    fn rec(dir: &Path, rel: &str, out: &mut Vec<String>) {
        let Ok(read) = std::fs::read_dir(dir) else { return };
        for entry in read.filter_map(Result::ok) {
            let name = entry.file_name().to_string_lossy().into_owned();
            let child = format!("{rel}/{name}");
            let Ok(kind) = entry.file_type() else { continue };
            if kind.is_dir() {
                rec(&entry.path(), &child, out);
            } else if name.ends_with(".dmi") {
                out.push(child);
            }
        }
    }
    rec(&root.join(output), output.trim_end_matches('/'), out);
}

fn normcase(p: &str) -> String {
    if cfg!(windows) {
        p.to_lowercase().replace('\\', "/")
    } else {
        p.to_string()
    }
}

pub fn check(root: &Path, output: &str, roots: &[String]) -> IconState {
    if std::env::var("DQ_ICON_FORCE_HASH").as_deref() == Ok("1") {
        return IconState::Stale { why: "DQ_ICON_FORCE_HASH=1".into() };
    }
    let mut tomls: Vec<String> = Vec::new();
    let mut listing: HashMap<String, (u64, i64)> = HashMap::new();
    for r in roots {
        gather(root, r, &mut tomls, &mut listing);
    }
    if tomls.is_empty() {
        return IconState::UpToDate { sources: 0 };
    }
    let manifest: HashMap<String, String> = std::fs::read(root.join(output).join(".stat-manifest.json"))
        .ok()
        .and_then(|b| serde_json::from_slice::<serde_json::Value>(&b).ok())
        .filter(|v| v.get("version").and_then(serde_json::Value::as_i64) == Some(1))
        .and_then(|v| v.get("entries").and_then(|e| e.as_object()).cloned())
        .map(|m| m.into_iter().filter_map(|(k, v)| v.as_str().map(|s| (k, s.to_string()))).collect())
        .unwrap_or_default();
    let output = output.trim_end_matches('/');
    let mut matched = 0usize;
    let mut live: HashSet<String> = HashSet::new();
    for toml in &tomls {
        let stem = &toml[..toml.len() - ".dmi.toml".len()];
        let out_dmi = format!("{output}/{}", &toml[..toml.len() - ".toml".len()]);
        live.insert(normcase(&out_dmi));
        let png = format!("{stem}.png");
        let png_sig = stat_sig(&listing, root, &png);
        if png_sig.is_none() {
            continue; // skipped by the repack too
        }
        let sigs = [png_sig, stat_sig(&listing, root, toml), stat_sig(&listing, root, &out_dmi), stat_sig(&listing, root, &format!("{out_dmi}.hash"))];
        let fp = if sigs.iter().all(Option::is_some) { Some(sigs.map(Option::unwrap).join("|")) } else { None };
        match (fp, manifest.get(toml)) {
            (Some(fp), Some(have)) if *have == fp => matched += 1,
            _ => return IconState::Stale { why: format!("{toml} changed") },
        }
    }
    if matched != manifest.len() {
        return IconState::Stale { why: "a source was removed".into() };
    }
    let mut outs = Vec::new();
    outputs(root, output, &mut outs);
    if let Some(stale) = outs.iter().find(|o| !live.contains(&normcase(o))) {
        return IconState::Stale { why: format!("{stale} has no source") };
    }
    IconState::UpToDate { sources: tomls.len() }
}
