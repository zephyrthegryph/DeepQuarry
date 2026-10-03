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
    pub fn finish_project(&self, output: &mut BTreeSet<PathBuf>, mut observe: impl FnMut(&Path, [u8; 32]) -> Result<(), String>) -> Result<(), String> {
        let mut consumed = BTreeMap::new();
        let mut add = |path: PathBuf, digest| -> Result<(), String> {
            if let Some(previous) = consumed.insert(path.clone(), digest) {
                if previous != digest { return Err(format!("source changed within expansion: {}", path.display())); }
            }
            output.insert(path);
            Ok(())
        };
        for root in &self.roots {
            match root {
                ReadRoot::Source(path, digest) => { add(path.clone(), *digest)?; },
                ReadRoot::Child { base, relative } => for (path, digest) in relative.iter() {
                    add(normalize(base.join(path)), *digest)?;
                },
            }
        }
        for (path, digest) in consumed { observe(&path, digest)?; }
        Ok(())
    }
}
