use super::*;
use dm_preprocess::SourceChanges;
use regions::{ExpansionMemo, ExpansionRecord};
use std::path::PathBuf;

// Receipts hold source-relative traces. The preprocessor validates the exact
// source, control digest, observed macro values and location-dependent reads
// before hydrating a receipt against the requesting checkout's own origins.
// Weak entries keep neither an evicted checkout nor an old macro variant alive.
type ReceiptShard = Mutex<HashMap<u128, Vec<Weak<ExpansionRecord>>>>;
#[derive(Default)]
pub(super) struct ReceiptPool {
    shards: [ReceiptShard; 32],
    // These locks span expansion of an entire region. Keep independent
    // large regions from waiting on each other at the receipt shard count.
    active: [[Mutex<()>; 32]; 32],
    sweep: std::sync::atomic::AtomicUsize,
}
impl ReceiptPool {
    fn shard(&self, key: u128) -> &ReceiptShard {
        &self.shards[key as usize % self.shards.len()]
    }
    // One bounded fraction of the table per revision. No per-worktree
    // snapshot or pinning of unrelated variants while processing an edit.
    pub fn sweep(&self) {
        let n = self
            .sweep
            .fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        self.shards[n % self.shards.len()]
            .lock()
            .unwrap()
            .retain(|_, versions| {
                versions.retain(|v| v.strong_count() != 0);
                !versions.is_empty()
            });
    }
}
impl ExpansionMemo for ReceiptPool {
    fn expansion_guard(&self, key: u128) -> Option<std::sync::MutexGuard<'_, ()>> {
        Some(
            self.active[(key as usize >> 5) & 31][key as usize & 31]
                .lock()
                .unwrap(),
        )
    }
    fn candidates(&self, key: u128) -> Vec<Arc<ExpansionRecord>> {
        self.shard(key)
            .lock()
            .unwrap()
            .get(&key)
            .into_iter()
            .flatten()
            .filter_map(Weak::upgrade)
            .collect()
    }
    fn insert(&self, record: Arc<ExpansionRecord>) {
        // Concurrent siblings can reuse a completed region immediately.
        // The reader still validates its own macros and location reads.
        let key = record.key();
        let mut shard = self.shard(key).lock().unwrap();
        let slot = shard.entry(key).or_default();
        slot.retain(|v| v.strong_count() != 0);
        if !slot.iter().any(|r| r.as_ptr() == Arc::as_ptr(&record)) {
            slot.push(Arc::downgrade(&record));
        }
    }
}

// A revision number is meaningful only to its issuer. Keep the project,
// provider, worker pool and previous plan together. A journal gap forces
// ordinary include validation. Never mix two checkout journals.
pub struct Workspace<P> {
    project: PathBuf,
    provider: P,
    executor: dm_exec::BuildExecutor,
    head: Option<Revision>,
}
impl<P: SourceProvider + SourceChanges + Sync> Workspace<P> {
    pub fn new(project: PathBuf, provider: P, workers: usize) -> Result<Self> {
        let executor = dm_exec::BuildExecutor::new(workers).map_err(|e| format!("{e:?}"))?;
        Ok(Self {
            project,
            provider,
            executor,
            head: None,
        })
    }
    pub fn current(&self) -> Option<&Revision> {
        self.head.as_ref()
    }
    pub fn update(
        &mut self,
        c: &Compiler,
        defines: &BTreeMap<String, String>,
    ) -> Result<&Revision> {
        let start = SourceChanges::revision(&self.provider);
        let next = c.index_inner(
            &self.project,
            &self.provider,
            defines,
            &self.executor,
            self.head.as_ref(),
            Some(&self.provider),
        )?;
        if start != SourceChanges::revision(&self.provider) {
            return Err("input revision changed during indexing".into());
        }
        Ok(self.head.insert(next))
    }
}

/// One validated transition from the host's *immediately preceding* input
/// snapshot. The host must discard the previous revision on a journal gap.
struct Transition {
    epoch: u64,
    paths: Arc<std::collections::BTreeSet<PathBuf>>,
}
impl SourceChanges for Transition {
    fn revision(&self) -> u64 {
        self.epoch
    }
    fn changes_since(&self, from: u64) -> Option<Arc<std::collections::BTreeSet<PathBuf>>> {
        (from.checked_add(1) == Some(self.epoch)).then(|| self.paths.clone())
    }
}
impl Compiler {
    pub fn index_validated(
        &self,
        project: &Path,
        provider: &(impl SourceProvider + Sync),
        defines: &BTreeMap<String, String>,
        workers: usize,
        previous: Option<&Revision>,
        epoch: u64,
        changes: std::collections::BTreeSet<PathBuf>,
    ) -> Result<Revision> {
        let executor = dm_exec::BuildExecutor::new(workers).map_err(|e| format!("{e:?}"))?;
        self.index_inner(
            project,
            provider,
            defines,
            &executor,
            previous,
            Some(&Transition {
                epoch,
                paths: Arc::new(changes),
            }),
        )
    }
}
impl Revision {
    pub fn is_dependency(&self, path: &Path) -> bool {
        self.plan.dependencies.contains(path) || self.contains_source(path)
    }
    pub fn contains_source(&self, path: &Path) -> bool {
        self.plan.source_texts.contains_key(path)
    }
}
