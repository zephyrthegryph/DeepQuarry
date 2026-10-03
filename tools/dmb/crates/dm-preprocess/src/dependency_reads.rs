//! Expansion readsets compose immutable child receipts instead of replaying
//! every transitive path into every ancestor recorder. Flattening occurs only
//! for a bounded newly produced legacy unit or the public project boundary.
use super::{normalize, Arc, BTreeMap, BTreeSet, Path, PathBuf};

enum ReadRoot {
    Source(PathBuf, [u8; 32]),
    Child { base: Arc<PathBuf>, relative: Arc<BTreeMap<PathBuf, [u8; 32]>> },
}
#[derive(Default)]
pub(super) struct DependencyReads { roots: Vec<ReadRoot> }
impl DependencyReads {
    pub fn push(&mut self, (path, digest): (PathBuf, [u8; 32])) {
        self.roots.push(ReadRoot::Source(path, digest));
    }
    pub fn child(&mut self, base: Arc<PathBuf>, relative: Arc<BTreeMap<PathBuf, [u8; 32]>>) {
        self.roots.push(ReadRoot::Child { base, relative });
    }
    pub fn len(&self) -> usize { self.roots.len() }
    pub fn bounded_since(&self, start: usize, base: &Path, limit: usize) -> Option<BTreeMap<PathBuf, [u8; 32]>> {
        let mut output = BTreeMap::new();
        for root in &self.roots[start..] {
            let mut add = |path: PathBuf, digest| {
                let relative = path.strip_prefix(base).unwrap_or(&path).to_owned();
                output.insert(relative, digest);
                output.len() <= limit
            };
            match root {
                ReadRoot::Source(path, digest) => if !add(path.clone(), *digest) { return None; },
                ReadRoot::Child { base, relative } => for (path, digest) in relative.iter() {
                    if !add(normalize(base.join(path)), *digest) { return None; }
                },
            }
        }
        Some(output)
    }
    pub fn append_project_paths(&self, output: &mut BTreeSet<PathBuf>) {
        for root in &self.roots {
            match root {
                ReadRoot::Source(path, _) => { output.insert(path.clone()); },
                ReadRoot::Child { base, relative } => for path in relative.keys() {
                    output.insert(normalize(base.join(path)));
                },
            }
        }
    }
}
