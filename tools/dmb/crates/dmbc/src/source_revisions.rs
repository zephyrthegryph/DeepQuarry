//! Immutable source pages are shared by content across projects and macro views.
//! A checkout owns only its root, the current page references and a bounded
//! journal. No revision retains lexical storage or a predecessor chain.
use super::{Revision, CHANGE_LOG, TOKEN_REVISION_BITS};
use dm_preprocess::regions::prepared_source::PreparedSources;
use std::collections::{BTreeMap, BTreeSet, HashMap, VecDeque};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, OnceLock, Weak};
use xxhash_rust::xxh3::Xxh3;

#[path = "revision_disk.rs"]
pub mod disk;

const BUCKETS: usize = 256;
fn bucket(path: &Path) -> usize {
    dm_query::hash_bytes(path.as_os_str().as_encoded_bytes()) as usize % BUCKETS
}
type Rows = BTreeMap<(bool, PathBuf), u128>;

struct Page {
    key: u128,
    rows: Rows,
}
struct Snapshot {
    root: PathBuf,
    configuration: u128,
    pages: Vec<Arc<Page>>,
}
#[derive(Default)]
struct Pool {
    pages: HashMap<u128, Weak<Page>>,
    sweep_at: usize,
}
fn intern(rows: Rows) -> (u128, Arc<Page>) {
    static POOL: OnceLock<Mutex<Pool>> = OnceLock::new();
    let mut digest = Xxh3::new();
    for ((local, path), hash) in &rows {
        let bytes = path.as_os_str().as_encoded_bytes();
        digest.update(&[*local as u8]);
        digest.update(&(bytes.len() as u64).to_le_bytes());
        digest.update(bytes);
        digest.update(&hash.to_le_bytes());
    }
    let key = digest.digest128();
    let mut pool = POOL
        .get_or_init(Default::default)
        .lock()
        .unwrap_or_else(|e| e.into_inner());
    if let Some(page) = pool.pages.get(&key).and_then(Weak::upgrade) {
        if page.rows == rows {
            return (key, page);
        }
    }
    if pool.pages.len() >= pool.sweep_at {
        pool.pages.retain(|_, p| p.strong_count() > 0);
        pool.sweep_at = (pool.pages.len() * 2).max(1024);
    }
    let page = Arc::new(Page { key, rows });
    pool.pages.insert(key, Arc::downgrade(&page));
    (key, page)
}
#[derive(Default)]
pub(super) struct History {
    sequence: u64,
    head: Option<Snapshot>,
    journal: VecDeque<Vec<PathBuf>>,
}
impl History {
    pub(super) fn sequence(&self) -> u64 {
        self.sequence
    }
    pub(super) fn changes(&self, since: u64) -> Option<Arc<BTreeSet<PathBuf>>> {
        let count = usize::try_from(self.sequence.checked_sub(since)?).ok()?;
        let start = self.journal.len().checked_sub(count)?;
        Some(Arc::new(
            self.journal
                .range(start..)
                .flat_map(|paths| paths.iter().cloned())
                .collect(),
        ))
    }
    pub(super) fn advance(
        &mut self,
        root: &Path,
        inputs: &PreparedSources,
        configuration: u128,
    ) -> Result<(Revision, bool), &'static str> {
        let mut groups = vec![Vec::new(); BUCKETS];
        for (path, source) in inputs.iter() {
            let (local, name) = match path.strip_prefix(root) {
                Ok(relative) if !root.as_os_str().is_empty() => (true, relative),
                _ => (false, path.as_path()),
            };
            groups[bucket(name)].push((local, name, source.content_hash()));
        }
        let previous = self.head.as_ref();
        let relocated = previous.is_some_and(|p| p.root != root);
        let config_changed = relocated || previous.is_none_or(|p| p.configuration != configuration);
        let mut pages = Vec::with_capacity(BUCKETS);
        let mut identity = Xxh3::new();
        let mut changed = Vec::new();
        let mut removed = Vec::new();
        let mut reused = 0;
        let absolute = |root: &Path, (local, path): &(bool, PathBuf)| {
            if *local {
                root.join(path)
            } else {
                path.clone()
            }
        };
        for (i, mut entries) in groups.into_iter().enumerate() {
            let old = previous.map(|p| &p.pages[i]);
            // The input map is ordered by path. Only pages mixing absolute
            // dependencies and local names may need reordering.
            if entries.iter().any(|(local, _, _)| !local) {
                entries.sort_unstable();
            }
            if let Some(prior) = old.filter(|p| {
                !relocated
                    && p.rows.len() == entries.len()
                    && p.rows.iter().zip(&entries).all(
                        |(((local, path), hash), (new_local, new_path, new_hash))| {
                            local == new_local && path.as_path() == *new_path && hash == new_hash
                        },
                    )
            }) {
                identity.update(&prior.key.to_le_bytes());
                pages.push(Arc::clone(prior));
                reused += 1;
                continue;
            }
            let count = entries.len();
            let rows: Rows = entries
                .into_iter()
                .map(|(local, name, hash)| ((local, name.to_owned()), hash))
                .collect();
            if rows.len() != count {
                return Err("duplicate revision input");
            }
            let (key, page) = intern(rows);
            identity.update(&key.to_le_bytes());
            {
                for (name, hash) in &page.rows {
                    if relocated || old.and_then(|p| p.rows.get(name)) != Some(hash) {
                        changed.push(absolute(root, name));
                    }
                }
                if let Some(p) = previous {
                    for name in p.pages[i].rows.keys() {
                        if relocated || !page.rows.contains_key(name) {
                            removed.push(absolute(&p.root, name));
                        }
                    }
                }
            }
            pages.push(page);
        }
        let green = !config_changed && changed.is_empty() && removed.is_empty();
        let counts = (changed.len(), removed.len());
        if !green {
            if self.sequence >= (1 << TOKEN_REVISION_BITS) - 1 {
                return Err("revision space exhausted");
            }
            self.sequence += 1;
            changed.extend(removed);
            // An initial snapshot has no predecessor capable of consuming this delta.
            if previous.is_some() {
                self.journal.push_back(changed);
                if self.journal.len() > CHANGE_LOG {
                    self.journal.pop_front();
                }
            }
            self.head = Some(Snapshot {
                root: root.to_owned(),
                configuration,
                pages,
            });
        }
        Ok((
            Revision {
                revision: self.sequence,
                sources: inputs.len(),
                changed: counts.0,
                removed: counts.1,
                green,
                source_root: identity.digest128(),
                reused_pages: reused,
            },
            config_changed,
        ))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use dm_preprocess::regions::prepared_source::PreparedSource;

    fn capture(root: &str, edit: bool) -> PreparedSources {
        PreparedSources::from_prepared((0..2048).map(|i| {
            let text = if edit && i == 78 {
                "edited"
            } else {
                "original"
            };
            (
                Path::new(root).join(format!("sub/{i}.dm")),
                Arc::new(PreparedSource::new(Arc::from(text))),
            )
        }))
        .unwrap()
    }

    #[test]
    fn isolated_checkouts_share_pages_without_pinning_preparations() {
        let mut a = History::default();
        let mut b = History::default();
        let inputs = capture("left", false);
        let weak = Arc::downgrade(inputs.iter().next().unwrap().1);
        let (initial, _) = a.advance(Path::new("left"), &inputs, 1).unwrap();
        drop(inputs);
        assert!(weak.upgrade().is_none());
        let (sibling, _) = b
            .advance(Path::new("right"), &capture("right", false), 2)
            .unwrap();
        assert_eq!(initial.source_root, sibling.source_root);
        let original = &a.head.as_ref().unwrap().pages;
        assert!(original
            .iter()
            .zip(&b.head.as_ref().unwrap().pages)
            .all(|(x, y)| Arc::ptr_eq(x, y)));
        let (edit, _) = b
            .advance(Path::new("right"), &capture("right", true), 2)
            .unwrap();
        assert_eq!(edit.reused_pages, BUCKETS - 1);
        assert_eq!(edit.changed, 1);
        assert_ne!(initial.source_root, edit.source_root);
        assert_eq!(
            *b.changes(sibling.revision).unwrap(),
            BTreeSet::from([PathBuf::from("right/sub/78.dm")])
        );
        assert!(a.changes(initial.revision).unwrap().is_empty());
        let (undo, _) = b
            .advance(Path::new("right"), &capture("right", false), 2)
            .unwrap();
        assert_eq!(initial.source_root, undo.source_root);
        assert!(original
            .iter()
            .zip(&b.head.as_ref().unwrap().pages)
            .all(|(x, y)| Arc::ptr_eq(x, y)));
    }
}
