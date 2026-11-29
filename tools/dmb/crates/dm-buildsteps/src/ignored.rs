//! The files git ignores under the scan roots (`gen_dme.ignored_files`: `git ls-files --others --ignored --exclude-standard`).
//! The answer depends on the paths present and the ignore rules, so it is kept by a digest of the walked paths and the text of
//! every ignore file that can apply (the root's and each scan root's ancestors' `.gitignore`, every `.gitignore` under the
//! roots, `info/exclude`). git runs only when a file is added or removed or a rule changed.

use crate::store::Store;
use crate::tree::Tree;
use sha2::{Digest, Sha256};
use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::process::Command;

/// The repository's common git directory (`.git`, or the main checkout's for a worktree).
fn common_git_dir(root: &Path) -> Option<PathBuf> {
    let dot = root.join(".git");
    if dot.is_dir() {
        return Some(dot);
    }
    let text = std::fs::read_to_string(&dot).ok()?;
    let gitdir = PathBuf::from(text.trim().strip_prefix("gitdir:")?.trim());
    let gitdir = if gitdir.is_absolute() { gitdir } else { root.join(gitdir) };
    match std::fs::read_to_string(gitdir.join("commondir")) {
        Ok(c) => {
            let c = PathBuf::from(c.trim());
            Some(if c.is_absolute() { c } else { gitdir.join(c) })
        }
        Err(_) => Some(gitdir),
    }
}

pub fn ignored_files(root: &Path, roots: &[String], tree: &mut Tree, store: &mut Store) -> HashSet<String> {
    let mut h = Sha256::new();
    h.update(b"ignored-v1\0");
    let mut rules: Vec<String> = vec![".gitignore".into()];
    for base in roots {
        let mut dir = String::new();
        for seg in base.split('/') {
            if !dir.is_empty() {
                dir.push('/');
            }
            dir.push_str(seg);
            rules.push(format!("{dir}/.gitignore"));
        }
        h.update(base.as_bytes());
        h.update(b"\0");
        for e in tree.dm(root, base) {
            h.update(e.rel.as_bytes());
            h.update(b"\n");
        }
        rules.extend(tree.gitignores(base).iter().cloned());
    }
    rules.sort();
    rules.dedup();
    for r in &rules {
        h.update(r.as_bytes());
        h.update(b"=");
        h.update(std::fs::read(root.join(r)).unwrap_or_default());
        h.update(b"\0");
    }
    if let Some(common) = common_git_dir(root) {
        h.update(std::fs::read(common.join("info").join("exclude")).unwrap_or_default());
    }
    let key = format!("{:x}", h.finalize());
    if let Some(hit) = store.ignored(&key) {
        return hit.into_iter().collect();
    }
    let mut command = Command::new("git");
    // No console window for the child (the build runs hidden; a console per git start flashed on the user's desktop).
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        command.creation_flags(0x0800_0000); // CREATE_NO_WINDOW
    }
    let out = command
        .arg("-C")
        .arg(root)
        .args(["ls-files", "--others", "--ignored", "--exclude-standard", "--"])
        .args(roots)
        .output();
    let Ok(out) = out else { return HashSet::new() };
    if !out.status.success() {
        return HashSet::new();
    }
    let list: Vec<String> =
        String::from_utf8_lossy(&out.stdout).lines().map(|l| crate::py::strip(l).to_string()).filter(|l| !l.is_empty()).collect();
    store.put_ignored(key, list.clone());
    list.into_iter().collect()
}
