//! One view of the file tree per run: each directory walked once (`dm_filecache.walk` order, with the stat of the listing), shared
//! by every step that asks (the manifest's scan roots, the test tree, the census, validate-dme).

use crate::py::{Entry, Walk};
use std::collections::HashMap;
use std::path::Path;

#[derive(Default)]
pub struct Tree {
    walks: HashMap<String, Vec<Entry>>,
    gitignores: HashMap<String, Vec<String>>,
    pub walked: usize,
    index: Option<HashMap<String, (u64, i64)>>,
}

impl Tree {
    /// Every `.dm` file under `base` (relative to the root), in walk order.
    pub fn dm(&mut self, root: &Path, base: &str) -> &[Entry] {
        if !self.walks.contains_key(base) {
            let parent = self
                .walks
                .keys()
                .filter(|k| base.len() > k.len() && base.starts_with(k.as_str()) && base.as_bytes()[k.len()] == b'/')
                .max_by_key(|k| k.len())
                .cloned();
            let entries = if let Some(parent) = parent {
                let prefix = format!("{base}/");
                self.walks[&parent].iter().filter(|e| e.rel.starts_with(&prefix)).cloned().collect()
            } else {
                let mut out = Vec::new();
                let mut others = Vec::new();
                Walk { suffix: ".dm", skip_dot: false }.run(root, base, &mut out, &mut others);
                self.walked += out.len();
                self.gitignores.insert(base.to_string(), others);
                out
            };
            self.walks.insert(base.to_string(), entries);
            self.index = None;
        }
        &self.walks[base]
    }

    /// The stat a walk listed for `rel` (a `.dm` file under a walked directory), so a step that reaches files by name does not
    /// stat each one again (a stat by path costs a file open on Windows; the listing has it for free).
    pub fn stat(&mut self, rel: &str) -> Option<(u64, i64)> {
        if self.index.is_none() {
            let mut index = HashMap::new();
            for entries in self.walks.values() {
                for e in entries {
                    index.insert(e.rel.clone(), (e.size, e.mtime_ns));
                }
            }
            self.index = Some(index);
        }
        self.index.as_ref().unwrap().get(rel).copied()
    }

    /// Whether `rel` exists, as far as this run's walks know: Some(true) listed, Some(false) under a walked directory but not
    /// listed (a `.dm` file that is gone), None outside every walk (or not a `.dm` file).
    pub fn present(&mut self, rel: &str) -> Option<bool> {
        if self.stat(rel).is_some() {
            return Some(true);
        }
        if !rel.ends_with(".dm") {
            return None;
        }
        let under = self.walks.keys().any(|base| rel.len() > base.len() && rel.starts_with(base.as_str()) && rel.as_bytes()[base.len()] == b'/');
        under.then_some(false)
    }

    /// The `.gitignore` files the walk of `base` listed (only for a base walked on its own).
    pub fn gitignores(&self, base: &str) -> &[String] {
        self.gitignores.get(base).map_or(&[], Vec::as_slice)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn present_answers_from_the_walk() {
        let root = crate::test_scratch::dir("tree-present");
        std::fs::create_dir_all(root.join("code/a")).unwrap();
        std::fs::write(root.join("code/a/x.dm"), "").unwrap();
        let mut tree = Tree::default();
        assert_eq!(tree.dm(&root, "code").len(), 1);
        assert_eq!(tree.present("code/a/x.dm"), Some(true));
        assert_eq!(tree.present("code/a/gone.dm"), Some(false));
        assert_eq!(tree.present("maps/other.dm"), None);
        assert_eq!(tree.present("code/a/map.dmm"), None);
    }
}
