//! validate-dme (formerly `ValidateDmeTarget` in tools/build/build.ts): every `.dm` file under `code/` (names starting with `.`
//! left out, as Juke's glob did) is reachable from `fluffstation.dme` through the transitive `#include` graph, or named by a
//! commented-out include (`// #include "x.dm"`, an intentional disable), or under `code/tests/unit_tests/` (compiled only by the
//! test manifest).
//!
//! What is read: `fluffstation.dme`, the directory listing of `code/`, and the active and commented `.dm` includes of every file
//! reached (kept by stat in the facts store). Include paths in the manifest are relative to the root, inside a file relative to
//! the file's directory, either slash; `..` pops a segment.

use crate::py;
use crate::store::Store;
use crate::tree::Tree;
use regex::Regex;
use std::collections::HashSet;
use std::path::Path;
use std::sync::OnceLock;

fn active_re() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| Regex::new(r#"(?mR)^[ \t]*#include\s+"([^"]+\.dm)""#).unwrap())
}

fn commented_re() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| Regex::new(r#"(?mR)^[ \t]*//\s*#include\s+"([^"]+\.dm)""#).unwrap())
}

fn scan(text: &str) -> (Vec<String>, Vec<String>) {
    (
        active_re().captures_iter(text).map(|c| c[1].to_string()).collect(),
        commented_re().captures_iter(text).map(|c| c[1].to_string()).collect(),
    )
}

/// The build tool's `resolveInclude`: `..` pops, empty and `.` segments vanish.
pub fn resolve(base_dir: &str, raw: &str) -> String {
    let combined = if base_dir == "." { raw.to_string() } else { format!("{base_dir}/{raw}") };
    let mut out: Vec<&str> = Vec::new();
    let combined = combined.replace('\\', "/");
    for seg in combined.split('/') {
        match seg {
            "" | "." => {}
            ".." => {
                out.pop();
            }
            s => out.push(s),
        }
    }
    out.join("/")
}

fn dir_of(file: &str) -> &str {
    file.rfind('/').map_or(".", |i| &file[..i])
}

pub struct Verdict {
    pub checked: usize,
    pub missing: Vec<String>,
}

pub fn validate(root: &Path, tree: &mut Tree, store: &mut Store) -> Result<Verdict, String> {
    for base in ["code", "interface", "maps"] {
        tree.dm(root, base);
    }
    // A cold store: read the include lines of code/'s files in parallel first (nearly all of them are reached).
    let missing: Vec<(String, u64, i64)> = tree
        .dm(root, "code")
        .iter()
        .map(|e| (e.rel.clone(), e.size, e.mtime_ns))
        .collect::<Vec<_>>()
        .into_iter()
        .filter(|(f, size, mtime)| store.facts(f, *size, *mtime).vinc.is_none())
        .collect();
    if !missing.is_empty() {
        use rayon::prelude::*;
        let read: Vec<_> = missing
            .into_par_iter()
            .filter_map(|(f, size, mtime)| std::fs::read(root.join(&f)).ok().map(|bytes| (scan(&py::decode(&bytes)), f, size, mtime)))
            .collect();
        for (found, f, size, mtime) in read {
            store.facts(&f, size, mtime).vinc = Some(found);
            store.mark();
        }
    }
    let dme = py::read_raw(&root.join(crate::dme::DME)).map_err(|e| format!("{}: {e}", crate::dme::DME))?;
    let mut reachable: HashSet<String> = HashSet::new();
    let mut disabled: HashSet<String> = HashSet::new();
    let (active, commented) = scan(&dme);
    let mut queue: Vec<String> = active.iter().map(|r| resolve(".", r)).collect();
    disabled.extend(commented.iter().map(|r| resolve(".", r)));
    while let Some(file) = queue.pop() {
        if !reachable.insert(file.clone()) {
            continue;
        }
        let (size, mtime) = match tree.stat(&file) {
            Some(s) => s,
            None => {
                let Ok(meta) = std::fs::metadata(root.join(&file)) else { continue };
                (meta.len(), py::mtime_ns(&meta))
            }
        };
        let facts = store.facts(&file, size, mtime);
        let (act, com) = match &facts.vinc {
            Some(v) => v.clone(),
            None => {
                let bytes = std::fs::read(root.join(&file)).map_err(|e| format!("{file}: {e}"))?;
                let found = scan(&py::decode(&bytes));
                store.facts(&file, size, mtime).vinc = Some(found.clone());
                store.mark();
                found
            }
        };
        let dir = dir_of(&file).to_string();
        queue.extend(act.iter().map(|r| resolve(&dir, r)));
        disabled.extend(com.iter().map(|r| resolve(&dir, r)));
    }
    let files: Vec<String> = tree
        .dm(root, "code")
        .iter()
        .filter(|e| !e.rel.split('/').skip(1).any(|seg| seg.starts_with('.')))
        .map(|e| e.rel.clone())
        .collect();
    let mut missing: Vec<String> = files
        .iter()
        .filter(|f| !reachable.contains(*f) && !disabled.contains(*f) && !f.starts_with("code/tests/unit_tests/"))
        .cloned()
        .collect();
    missing.sort_by(|a, b| a.to_lowercase().cmp(&b.to_lowercase()).then(a.cmp(b)));
    Ok(Verdict { checked: files.len(), missing })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn resolves_like_the_build_tool() {
        assert_eq!(resolve(".", "code\\a.dm"), "code/a.dm");
        assert_eq!(resolve("code/world/tgs", "core/../v5/x.dm"), "code/world/tgs/v5/x.dm");
        assert_eq!(resolve("code", "../../x.dm"), "x.dm");
    }

    #[test]
    fn active_and_commented() {
        let (a, c) = scan("#include \"a.dm\"\r\n\t// #include \"b.dm\"\n#include \"m.dmm\"\n");
        assert_eq!(a, ["a.dm"]);
        assert_eq!(c, ["b.dm"]);
    }
}
