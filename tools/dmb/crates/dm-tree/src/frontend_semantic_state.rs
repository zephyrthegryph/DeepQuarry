//! Request-independent resolved declarations, never old source/body authority.
use super::EngineSeed;
use crate::{MemberId, Provenance, SemanticTree, Skeleton, SnapshotError, TreeSnapshot};
use std::sync::Arc;

#[derive(Default)]
pub struct RetainedSemanticTree {
    pub(super) declarations: super::declaration_state::RetainedDeclarations,
    entry: Option<Entry>,
    shared_tree: Option<Arc<dm_session::ObservedArtifactLease<SharedGraph, (), (), ()>>>,
    callable_roster: Option<Arc<super::CallableRoster>>,
    normalization: crate::owner_normalization::RetainedNormalization,
    hits: u64,
    rebuilds: u64,
    metadata_updates: u64,
    symbol_only_rebinds: u64,
    /// Tests of the full structural path turn the change-set splice off.
    splice_disabled: bool,
    splices: u64,
    /// The last published frontend with the project and defines it was built for: the base the next
    /// request's plan and expansion adopt their unchanged include subtrees and regions from.
    previous: Option<(std::path::PathBuf, std::collections::BTreeMap<String, String>, super::FrontendRevision)>,
    /// The last revision built in this state (`next_revision`).
    revisions: u64,
    /// The deltas of the last `DELTA_LOG` remembered revisions, oldest first (`changes_since`).
    deltas: std::collections::VecDeque<super::FrontendDelta>,
    /// Where a state with no entry looks for a stored one, and where a tree built without one is stored (`StoredTrees`).
    store: Option<Arc<dyn StoredTrees>>,
    /// Entries restored from `store` and admitted.
    restored: u64,
    /// Declaration identities of trees another declaration set stored, most wanted first (`hint_predecessors`): a state
    /// with no entry and no stored tree of the request's own rows restores the first one stored as its predecessor.
    predecessor_hints: Vec<u128>,
    /// Predecessors restored from a hint (`hint_predecessors`).
    predecessors_restored: u64,
    /// Declaration identities whose tree this state restored, stored or found stored (`store_entry`): each new declaration
    /// set is staged once, whichever path (rebuild, update, splice) resolved it.
    stored_identities: std::collections::HashSet<u128>,
}
/// Resolved front ends on disk (`tree_codec`): a state with no retained entry (a new process or session) restores the
/// stored entry of its skeleton rows and engine, admitted by the same comparison as a retained one; a tree resolved
/// without a predecessor is stored for the next process.
pub trait StoredTrees: Send + Sync {
    /// Offer each stored candidate under `key` to `admit` until it accepts one.
    fn load(&self, key: u128, admit: &mut dyn FnMut(&[u8]) -> bool);
    /// Offer each stored candidate of the tree with declaration identity `identity` to `admit` until it accepts one.
    fn load_by_identity(&self, identity: u128, admit: &mut dyn FnMut(&[u8]) -> bool);
    /// Whether a tree of declaration identity `identity` is stored and readable (its alias record and the tree record it
    /// names), so `store_entry` need not encode it again. A store that cannot tell answers false (the tree is staged again).
    fn holds_identity(&self, _identity: u128) -> bool {
        false
    }
    /// Stage a record for `key`, findable by the tree's declaration identity `identity` as well; `encode` builds its bytes
    /// (`None`: nothing to store) and may run off the request path, but must finish before the request's cache batch is
    /// published.
    fn store(&self, key: u128, identity: u128, encode: Box<dyn FnOnce() -> Option<Vec<u8>> + Send>);
    /// As `load`, for stored directive plans (`dm_preprocess::regions::restore_plan`), newest first; a store without plans
    /// offers none.
    fn load_plan(&self, _key: u128, _admit: &mut dyn FnMut(&[u8]) -> bool) {}
    /// As `store`, for a directive plan (`dm_preprocess::regions::encode_plan`); a store without plans drops it.
    fn store_plan(&self, _key: u128, _encode: Box<dyn FnOnce() -> Option<Vec<u8>> + Send>) {}
}
/// Remembered deltas; a consumer that last saw an older revision recomputes.
const DELTA_LOG: usize = 64;
/// Only source-neutral data can cross a checkout boundary. The lease is
/// scoped by the engine owner and follows the current declaration roster.
/// Each consumer builds occurrences from its own source and origins.
pub(crate) struct SharedGraph {
    leaves: crate::skeleton_roster::SkeletonRoster,
    engine: Option<EngineSeed>,
    tree: Arc<SemanticTree>,
    symbols: Arc<dm_ir::SymbolTable>,
    occurrence_index: Arc<crate::occurrence_index::TargetOccurrenceIndex>,
}
pub(crate) type GraphStore = dm_session::ObservedArtifactStore<SharedGraph, (), (), ()>;
struct GraphInputs;
impl dm_session::ObservationHost<(), (), ()> for GraphInputs {
    fn answer(&self, _: &()) {}
}

struct Entry {
    index: crate::declaration_contributions::KeyedDeclarations,
    /// The authored skeleton leaves `index` was made from (the same rows), compared with the next request's leaf by leaf.
    leaves: crate::skeleton_roster::SkeletonRoster,
    symbols: Arc<dm_ir::SymbolTable>,
    symbol_catalog: Option<Arc<super::symbol_catalog::SymbolCatalog>>,
    engine: Option<EngineSeed>,
    tree: Arc<SemanticTree>,
    occurrence_index: Arc<crate::occurrence_index::TargetOccurrenceIndex>,
    metadata_dependencies: Option<crate::metadata_update::MetadataDependencies>,
    /// Restored from disk: `index` and `metadata_dependencies` are not built until a request needs them (`materialize`).
    restored: bool,
}
impl Entry {
    /// Build what a restored entry left out (the keyed declarations and the dependency graph the update and splice paths
    /// read). `false` when the declarations cannot be keyed (the entry is then dropped).
    fn materialize(&mut self) -> bool {
        if !self.restored {
            return true;
        }
        let _timer = dm_profile::detail_timer("tree.restored.materialize");
        match crate::declaration_contributions::KeyedDeclarations::capture_view(None, self.leaves.view()) {
            Ok((index, _)) => {
                self.metadata_dependencies = crate::metadata_update::MetadataDependencies::capture(&self.tree, &index);
                self.index = index;
                self.restored = false;
                true
            }
            Err(_) => false,
        }
    }
}
impl RetainedSemanticTree {
    /// Restore and store resolved front ends through `store` (`StoredTrees`).
    pub fn attach_store(&mut self, store: Option<Arc<dyn StoredTrees>>) {
        self.store = store;
    }
    /// Entries restored from the attached store and admitted.
    pub fn restored(&self) -> u64 {
        self.restored
    }
    /// The newest stored directive plan of this project and defines, restored against `provider`'s current texts, with the
    /// input digest it was stored under: the previous plan of a request whose state remembers none (`previous_frontend`).
    /// The ordered pass proves every subtree it adopts from it, so any stored plan of the project is a sound base.
    pub(super) fn restore_plan<P: dm_preprocess::SourceProvider>(
        &self,
        project: &std::path::Path,
        defines: &std::collections::BTreeMap<String, String>,
        provider: &P,
    ) -> Option<(dm_preprocess::regions::RestoredPlan, u128)> {
        let store = self.store.as_ref()?;
        let started = std::time::Instant::now();
        let _timer = dm_profile::detail_timer("plan.restore");
        let key = dm_preprocess::regions::stored_plan_key(project, defines);
        // The newest plan (the closest to the current inputs) is offered first; one that does not decode is passed over.
        let (mut offered, mut restored) = (0usize, None);
        let mut outcome = String::from("none");
        store.load_plan(key, &mut |bytes| {
            offered += 1;
            match dm_preprocess::regions::restore_plan(bytes, provider) {
                Ok(found) => {
                    let digest = dm_preprocess::regions::stored_plan_header(bytes).map_or(0, |(_, digest)| digest);
                    let stats = found.stats;
                    outcome = format!(
                        "restored ({} bytes; {} files, {} changed; {} regions without lines; {} environments; decode={:.3}s compare={:.3}s (lookup={:.3}s digest={:.3}s) environments={:.3}s assemble={:.3}s)",
                        stats.bytes,
                        stats.files,
                        stats.stale_files,
                        stats.stale_regions,
                        stats.environments,
                        stats.decode.as_secs_f64(),
                        stats.compare.as_secs_f64(),
                        stats.lookup.as_secs_f64(),
                        stats.digest.as_secs_f64(),
                        stats.rebuild_environments.as_secs_f64(),
                        stats.assemble.as_secs_f64(),
                    );
                    restored = Some((found, digest));
                    true
                }
                Err(error) => {
                    outcome = format!("stored plan unreadable: {error}");
                    false
                }
            }
        });
        crate::change_set::record_outcome(format!(
            "frontend stored plan: {outcome} ({offered} offered) in {:.3}s",
            started.elapsed().as_secs_f64()
        ));
        restored
    }
    /// Stage `plan` for the next process (`StoredTrees::store_plan`), unless it is the plan of the inputs `restored_digest`
    /// names (the stored plan this request restored). Encoding runs off the request path.
    pub(super) fn store_plan(
        &self,
        project: &std::path::Path,
        defines: &std::collections::BTreeMap<String, String>,
        plan: dm_preprocess::regions::DirectivePlan,
        restored_digest: Option<u128>,
    ) {
        let Some(store) = self.store.as_ref() else {
            return;
        };
        let key = dm_preprocess::regions::stored_plan_key(project, defines);
        store.store_plan(
            key,
            Box::new(move || {
                let started = std::time::Instant::now();
                if restored_digest == Some(dm_preprocess::regions::plan_digest(&plan)) {
                    crate::change_set::record_outcome(
                        "frontend stored plan: not stored again (the inputs of the restored plan)".into(),
                    );
                    return None;
                }
                let sequence = std::time::SystemTime::now()
                    .duration_since(std::time::UNIX_EPOCH)
                    .map_or(0, |elapsed| elapsed.as_nanos() as u64);
                match dm_preprocess::regions::encode_plan(&plan, sequence) {
                    Ok(bytes) => {
                        crate::change_set::record_outcome(format!(
                            "frontend stored plan: encoded {} bytes in {:.3}s",
                            bytes.len(),
                            started.elapsed().as_secs_f64()
                        ));
                        Some(bytes)
                    }
                    Err(error) => {
                        crate::change_set::record_outcome(format!("frontend stored plan: not stored: {error}"));
                        None
                    }
                }
            }),
        );
    }
    /// The declaration identities of the trees the caller's stored outputs were built from (a patch base of another
    /// declaration set), most wanted first. A request of this state that finds no retained entry and no stored tree of
    /// its own rows restores the first of these stored (`StoredTrees::load_by_identity`) as its predecessor, so the change
    /// set (appended callables, default edits) is computed relative to that tree, as in a session that built it.
    pub fn hint_predecessors(&mut self, identities: Vec<u128>) {
        self.predecessor_hints = identities;
    }
    /// Predecessors restored from a hint (`hint_predecessors`).
    pub fn predecessors_restored(&self) -> u64 {
        self.predecessors_restored
    }
    /// The retained entry's tree, leaves, symbols and engine (`tree_codec` tests).
    #[cfg(test)]
    pub(crate) fn entry_parts_for_tests(
        &self,
    ) -> (Arc<SemanticTree>, crate::skeleton_roster::SkeletonRoster, Arc<dm_ir::SymbolTable>, Option<EngineSeed>) {
        let entry = self.entry.as_ref().expect("a retained entry");
        (Arc::clone(&entry.tree), entry.leaves.clone(), Arc::clone(&entry.symbols), entry.engine.clone())
    }
    /// The stored entry of these leaves and engine, decoded against the request's leaves (`tree_codec::decode`).
    fn restore(
        &self,
        skeletons: &crate::skeleton_roster::SkeletonRoster,
        engine: Option<&EngineSeed>,
        executor: &dm_exec::BuildExecutor,
    ) -> Option<Entry> {
        if self.shared_tree.is_none() && self.store.is_none() { return None; }
        let started = std::time::Instant::now();
        let _timer = dm_profile::detail_timer("tree.restore");
        let key = crate::tree_codec::key(skeletons, engine);
        if let Some(lease) = &self.shared_tree {
            // Key equality alone cannot admit a tree. Check rows and engine
            // here, then run the same ordered symbol comparison as disk
            // restoration before exposing anything to the current request.
            if let Some(graph) = lease.visit_explained(
                &key.to_le_bytes(), &GraphInputs, &mut |candidate| {
                    candidate.leaves.same_rows(skeletons)
                        && same_engine(candidate.engine.as_ref(), engine)
                },
            ).0 {
                crate::change_set::record_outcome(format!(
                    "frontend shared graph: candidate {key:032x}"
                ));
                return Some(Entry {
                    index: Default::default(),
                    leaves: skeletons.clone(),
                    symbols: Arc::clone(&graph.symbols),
                    symbol_catalog: None,
                    engine: graph.engine.clone(),
                    occurrence_index: Arc::clone(&graph.occurrence_index),
                    tree: Arc::clone(&graph.tree),
                    metadata_dependencies: None,
                    restored: true,
                });
            }
        }
        let store = self.store.as_ref()?;
        let mut restored = None;
        let mut outcome = "no stored tree".to_string();
        store.load(key, &mut |bytes| match crate::tree_codec::decode(bytes, skeletons, executor) {
            Ok(Some(found)) => {
                outcome = format!("restored ({} bytes)", bytes.len());
                restored = Some(found);
                true
            }
            Ok(None) => {
                outcome = "stored tree declined: other rows".into();
                false
            }
            Err(error) => {
                outcome = format!("stored tree unreadable: {error}");
                false
            }
        });
        crate::change_set::record_outcome(format!(
            "frontend stored tree: {outcome} in {:.3}s",
            started.elapsed().as_secs_f64()
        ));
        let restored = restored?;
        let tree = Arc::new(restored.tree);
        Some(Entry {
            index: Default::default(),
            leaves: skeletons.clone(),
            symbols: Arc::new(restored.symbols),
            symbol_catalog: None,
            engine: restored.engine,
            occurrence_index: crate::occurrence_index::TargetOccurrenceIndex::capture(&tree),
            tree,
            metadata_dependencies: None,
            restored: true,
        })
    }
    /// The stored tree of the first hinted identity found (`hint_predecessors`), with the leaves it was built from, as the
    /// predecessor of a request whose own rows have no stored tree. The tree was built without a predecessor, so it is the
    /// tree a session that built those rows held; the request's tree is then derived from it by the update, splice or
    /// rebuild path exactly as in that session.
    fn restore_predecessor(&mut self, executor: &dm_exec::BuildExecutor) -> Option<Entry> {
        let store = Arc::clone(self.store.as_ref()?);
        let hints = std::mem::take(&mut self.predecessor_hints);
        for identity in hints {
            let started = std::time::Instant::now();
            let _timer = dm_profile::detail_timer("tree.restore_predecessor");
            let mut restored = None;
            let mut outcome = "no stored tree of that identity".to_string();
            store.load_by_identity(identity, &mut |bytes| match crate::tree_codec::decode_standalone(bytes, executor) {
                Ok((found, leaves)) if found.tree.identity == identity => {
                    outcome = format!("restored ({} bytes)", bytes.len());
                    restored = Some((found, leaves));
                    true
                }
                Ok(_) => {
                    outcome = "stored tree declined: another identity".into();
                    false
                }
                Err(error) => {
                    outcome = format!("stored tree unreadable: {error}");
                    false
                }
            });
            crate::change_set::record_outcome(format!(
                "frontend stored predecessor {identity:032x}: {outcome} in {:.3}s",
                started.elapsed().as_secs_f64()
            ));
            let Some((restored, leaves)) = restored else {
                continue;
            };
            let tree = Arc::new(restored.tree);
            let mut entry = Entry {
                index: Default::default(),
                leaves,
                symbols: Arc::new(restored.symbols),
                symbol_catalog: None,
                engine: restored.engine,
                occurrence_index: crate::occurrence_index::TargetOccurrenceIndex::capture(&tree),
                tree,
                metadata_dependencies: None,
                restored: true,
            };
            if !entry.materialize() {
                crate::change_set::record_outcome(format!(
                    "frontend stored predecessor {identity:032x}: declarations could not be keyed"
                ));
                continue;
            }
            self.predecessors_restored += 1;
            self.stored_identities.insert(identity);
            return Some(entry);
        }
        None
    }
    /// Keep only the declaration lease alive if admission drops the source host.
    /// This gives no authority to reuse a revision. Restore still compares the
    /// engine, every skeleton and every ordered symbol against the new inputs.
    pub fn graph_handoff(&self) -> Option<impl Send + Sync + use<>> {
        self.entry.as_ref()?;
        self.shared_tree.clone()
    }

    fn share_current(&self) {
        let Some(lease) = &self.shared_tree else { return };
        let Some(entry) = self.entry.as_ref() else {
            lease.retain_current_keys(std::iter::empty());
            return;
        };
        let key = crate::tree_codec::key(&entry.leaves, entry.engine.as_ref()).to_le_bytes();
        lease.retain_current_keys([key.as_slice()]);
        lease.insert_with(Arc::from(key.as_slice()), Vec::new(), 0, || SharedGraph {
            leaves: entry.leaves.clone(),
            engine: entry.engine.clone(),
            tree: Arc::clone(&entry.tree),
            symbols: Arc::clone(&entry.symbols),
            occurrence_index: Arc::clone(&entry.occurrence_index),
        });
    }
    /// Stage the retained entry for the next process (`StoredTrees::store`) unless its declaration set is stored already.
    /// Every entry is staged, whichever path resolved it: a tree derived from a retained or restored predecessor (the update,
    /// splice and rebuild paths) is the tree a session holding those rows holds, and the stored patch base of those rows
    /// records its identity (`RetainedGeneration`, `Header::declarations`). Leaving derived trees out (before 2026-12-02)
    /// broke the chain a new process follows: the newest stored base named a tree nobody stored ("no alias"), so the next
    /// declaration edit in a new session or after an eviction restored an older predecessor, or none, and compiled whole.
    /// Slots of a derived tree may differ from a fresh build's (stable-slot splice); compile output does not depend on slots
    /// (`DMB_MEMBER_SLOT_SHUFFLE` proof), and the stored form keeps them, so a restore is the session's own tree.
    fn store_entry(&mut self, path: &str) {
        self.share_current();
        let (Some(store), Some(entry)) = (self.store.as_ref(), self.entry.as_ref()) else {
            return;
        };
        let identity = entry.tree.identity;
        if !self.stored_identities.insert(identity) {
            return;
        }
        if store.holds_identity(identity) {
            crate::change_set::record_outcome(format!(
                "frontend stored tree: {identity:032x} ({path}) is stored already"
            ));
            return;
        }
        crate::change_set::record_outcome(format!("frontend stored tree: staging {identity:032x} ({path})"));
        self.store_built();
    }
    /// Encode and stage the retained entry (`store_entry` decides whether to).
    fn store_built(&self) {
        let (Some(store), Some(entry)) = (self.store.as_ref(), self.entry.as_ref()) else {
            return;
        };
        let key = crate::tree_codec::key(&entry.leaves, entry.engine.as_ref());
        let tree = Arc::clone(&entry.tree);
        let leaves = entry.leaves.clone();
        let symbols = Arc::clone(&entry.symbols);
        let engine = entry.engine.clone();
        store.store(
            key,
            tree.identity,
            Box::new(move || {
                let started = std::time::Instant::now();
                match crate::tree_codec::encode(&tree, &leaves, &symbols, engine.as_ref()) {
                    Ok(bytes) => {
                        crate::change_set::record_outcome(format!(
                            "frontend stored tree: encoded {} bytes in {:.3}s",
                            bytes.len(),
                            started.elapsed().as_secs_f64()
                        ));
                        Some(bytes)
                    }
                    Err(error) => {
                        crate::change_set::record_outcome(format!("frontend stored tree: not stored: {error}"));
                        None
                    }
                }
            }),
        );
    }
    /// Remember the frontend a request published as the base of the next one.
    pub fn remember_frontend(
        &mut self,
        project: &std::path::Path,
        defines: &std::collections::BTreeMap<String, String>,
        revision: super::FrontendRevision,
    ) {
        // A chain of deltas, so a consumer that last saw an older revision asks `changes_since`.
        match &revision.delta {
            Some(delta) => {
                self.deltas.push_back(delta.clone());
                while self.deltas.len() > DELTA_LOG {
                    self.deltas.pop_front();
                }
            }
            None => self.deltas.clear(),
        }
        // The replaced revision usually owns the last references to the previous request's tree,
        // syntax and body arena.
        release_in_background(
            self.previous
                .replace((project.to_path_buf(), defines.clone(), revision)),
        );
    }
    /// A number for the next revision built in this state (`ColdFrontend::revision`).
    ///
    /// Numbers are unique in the process, not per state: a consumer that kept a revision of an evicted session and asks a new
    /// session for `changes_since` it (or reads a delta's `base`) must not find another lineage's revision under that number.
    pub(super) fn next_revision(&mut self) -> u64 {
        static NEXT: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(1);
        self.revisions = NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        self.revisions
    }
    /// What changed from revision `base` to the remembered frontend (`remember_frontend`): the chained deltas of the
    /// revisions since. `None` when the chain does not reach back to `base` (a revision built without a delta in between,
    /// or one older than the log): the consumer recomputes everything.
    pub fn changes_since(&self, base: u64) -> Option<super::FrontendDelta> {
        let (_, _, current) = self.previous.as_ref()?;
        if base == current.revision {
            return Some(super::FrontendDelta { base, revision: base, ..Default::default() });
        }
        let start = self.deltas.iter().position(|delta| delta.base == base)?;
        let mut chained = self.deltas[start].clone();
        for delta in self.deltas.iter().skip(start + 1) {
            chained = chained.then(delta)?;
        }
        (chained.revision == current.revision).then_some(chained)
    }
    /// The frontend `remember_frontend` kept for this project and define set (the base the next request adopts from).
    pub fn previous_frontend(
        &self,
        project: &std::path::Path,
        defines: &std::collections::BTreeMap<String, String>,
    ) -> Option<super::FrontendRevision> {
        let (path, remembered, revision) = self.previous.as_ref()?;
        (path == project && remembered == defines).then(|| revision.clone())
    }
    /// Stage source-neutral declaration claims for this request, independently
    /// of the current semantic/query tree. Dropping the guard aborts claims.
    pub fn begin_declaration_request(&mut self, publishable: bool) -> super::DeclarationRequest {
        self.declarations.begin_request(publishable)
    }
    fn discard_foreign_callable_roster(&mut self, tree: &Arc<SemanticTree>) {
        self.discard_foreign_callable_roster_after(tree, None);
    }
    /// As `discard_foreign_callable_roster`; after a stable-slot splice that
    /// touched only `touched` (vars), the roster is kept for the new tree.
    fn discard_foreign_callable_roster_after(&mut self, tree: &Arc<SemanticTree>, touched: Option<&[MemberId]>) {
        if let Some(roster) = &self.callable_roster {
            if !roster.authenticates_tree(tree) {
                let rebound = touched.and_then(|touched| roster.rebind_after_stable_splice(tree, touched));
                if let Some(touched) = touched {
                    crate::change_set::record_outcome(format!(
                        "callable roster after stable splice ({} touched): {}",
                        touched.len(),
                        if rebound.is_some() { "kept" } else { "issued again" }
                    ));
                }
                self.callable_roster = rebound.or_else(|| roster.rebind_semantic_owner(tree));
            }
        }
    }
    pub(super) fn bind_callable_roster(
        &mut self,
        tree: &Arc<SemanticTree>,
        bodies: &[super::BodyOccurrence],
    ) -> Result<Arc<super::CallableRoster>, String> {
        if let Some(roster) = &self.callable_roster {
            if roster.matches(tree, bodies) {
                return Ok(Arc::clone(roster));
            }
        }
        let roster = super::CallableRoster::issue(tree, bodies)?;
        self.callable_roster = Some(Arc::clone(&roster));
        Ok(roster)
    }

    /// Actual immutable admission spellings; no separately owned text roster.
    pub fn retained_symbol_owner(&self) -> Option<&Arc<dm_ir::SymbolTable>> {
        self.entry.as_ref().map(|entry| &entry.symbols)
    }

    /// Immutable semantic authority only; no source occurrence or body issuance is retained.
    pub fn snapshot_tree(&self) -> Option<&Arc<SemanticTree>> {
        self.entry.as_ref().map(|entry| &entry.tree)
    }

    /// Exposed immutable payloads; private HashMap bucket backing remains unknown.
    pub fn visit_occurrence_index_storage(&self, mut visit: impl FnMut(usize, usize, usize)) {
        if let Some(entry) = &self.entry {
            crate::occurrence_index::TargetOccurrenceIndex::visit_storage(
                &entry.occurrence_index,
                &mut visit,
            );
        }
    }
    /// Diagnostic-only current keyed declaration owner.
    pub fn retained_declaration_index(
        &self,
    ) -> Option<&crate::declaration_contributions::KeyedDeclarations> {
        self.entry.as_ref().map(|entry| &entry.index)
    }
    /// Explicit shared authored owner census; current source bindings are separate.
    pub fn visit_authored_storage(
        &self,
        visit: impl FnMut(
            dm_session::ObservedArtifactStorageView<
                '_,
                crate::declaration_contributions::TypeContribution,
                dm_ir::SymbolId,
                Option<Arc<[crate::declaration_contributions::DeclarationRow]>>,
                (),
            >,
        ),
    ) {
        self.declarations.visit_authored_storage(visit);
    }
    pub fn visit_normalization_storage(
        &self,
        visit: impl FnMut(crate::owner_normalization::NormalizationStorageView<'_>),
    ) {
        self.normalization.visit_storage(visit);
    }
    pub fn storage_owner_hits(&self) -> usize {
        self.normalization.storage.hits()
    }
    pub fn visit_storage_owner_storage(
        &self,
        visit: impl FnMut(
            dm_session::ObservedArtifactStorageView<
                '_,
                crate::StorageOwner,
                crate::StorageQuery,
                crate::StorageAnswer,
                (),
            >,
        ),
    ) {
        self.normalization.storage.visit_storage(visit);
    }
    pub fn callable_owner_hits(&self) -> usize {
        self.normalization.callables.hits()
    }
    pub fn visit_callable_owner_storage(
        &self,
        visit: impl FnMut(
            dm_session::ObservedArtifactStorageView<
                '_,
                crate::owner_callable::CallableOwner,
                crate::declaration_observations::SourceQuery,
                crate::declaration_observations::SourceAnswer,
                crate::declaration_observations::SourceDomain,
            >,
        ),
    ) {
        self.normalization.callables.visit_storage(visit);
    }
    pub fn type_path_hits(&self) -> usize {
        self.normalization.paths.hits()
    }
    pub fn visit_type_path_storage(
        &self,
        visit: impl FnMut(
            dm_session::ObservedArtifactStorageView<
                '_,
                crate::type_paths::LexicalPath,
                dm_ir::SymbolId,
                Option<Arc<str>>,
                (),
            >,
        ),
    ) {
        self.normalization.paths.visit_storage(visit);
    }
    pub fn local_shape_hits(&self) -> usize {
        self.normalization.local.hits()
    }
    /// Diagnostic counts of the whole local-shape core, including sibling host
    /// leases when shared. Private allocation bytes remain explicitly excluded.
    pub fn local_shape_storage_accounting(&self) -> dm_session::ArtifactStorageAccounting {
        self.normalization.local.storage_accounting()
    }
    pub fn visit_local_shape_storage(
        &self,
        visit: impl FnMut(crate::owner_local_shape::LocalShapeStorageView<'_>),
    ) {
        self.normalization.local.visit_storage(visit);
    }
    pub fn metadata_resolution_stats(&self) -> crate::owner_metadata::MetadataResolutionStats {
        self.normalization.metadata.resolution_stats()
    }
    pub fn metadata_owner_hits(&self) -> usize {
        self.normalization.metadata.hits()
    }
    pub fn visit_effective_metadata_storage(
        &self,
        visit: impl FnMut(crate::owner_metadata::MetadataStorageView<'_>),
    ) {
        self.normalization.metadata.visit_storage(visit);
    }
    /// Diagnostic-only borrowed dependency backing; no roster is materialized.
    pub fn visit_metadata_dependency_storage(&self, visit: impl FnMut(usize, usize, usize)) {
        if let Some(graph) = self
            .entry
            .as_ref()
            .and_then(|entry| entry.metadata_dependencies.as_ref())
        {
            graph.visit_storage(visit);
        }
    }
    pub fn visit_metadata_dependency_edges(
        &self,
        visit: impl FnMut(&Arc<Vec<crate::declaration_contributions::DeclarationKey>>),
    ) {
        if let Some(graph) = self
            .entry
            .as_ref()
            .and_then(|entry| entry.metadata_dependencies.as_ref())
        {
            graph.visit_edges(visit);
        }
    }
    /// Explicit census; callback must not mutate/reenter this retained store.
    pub fn visit_grammar_storage(
        &self,
        visit: impl FnMut(
            dm_session::ObservedArtifactStorageView<
                '_,
                super::GrammarDescriptors,
                super::GrammarQuery,
                super::GrammarAnswer,
                (),
            >,
        ),
    ) {
        self.declarations.grammar.visit_storage(visit);
    }
    pub fn visit_declaration_storage(&self, visit: impl FnMut(super::DeclarationStorageView<'_>)) {
        self.declarations.visit_storage(visit);
    }
    pub fn declaration_retention_stats(&self) -> super::DeclarationRetentionStats {
        self.declarations.stats()
    }
    pub fn new() -> Self {
        Self::default()
    }
    /// Keep structural member edits on the full constructor (path tests).
    #[cfg(test)]
    pub(crate) fn disable_splice(&mut self) {
        self.splice_disabled = true;
    }
    /// Structural member edits applied by the change-set splice.
    pub fn splices(&self) -> u64 {
        self.splices
    }
    /// The request-local owner of a one-shot compile.
    pub fn one_shot() -> Self {
        Self::default()
    }
    pub fn with_shared_normalized(
        owner: Arc<crate::owner_normalization::SharedNormalizedDeclarations>,
    ) -> Self {
        Self {
            declarations: super::declaration_state::RetainedDeclarations::with_shared_authored(
                Arc::clone(&owner),
            ),
            shared_tree: Some(Arc::new(owner.graphs.lease())),
            normalization: crate::owner_normalization::RetainedNormalization::with_shared(owner),
            ..Self::default()
        }
    }
    pub fn clear(&mut self) {
        self.entry = None;
        self.share_current();
        self.callable_roster = None;
        self.normalization = self.normalization.fresh();
        self.declarations.clear();
    }
    pub fn hits(&self) -> u64 {
        self.hits
    }
    pub fn normalization_hits(&self) -> usize {
        self.normalization.hits()
    }
    pub fn symbol_only_rebinds(&self) -> u64 {
        self.symbol_only_rebinds
    }
    pub fn metadata_updates(&self) -> u64 {
        self.metadata_updates
    }
    pub fn rebuilds(&self) -> u64 {
        self.rebuilds
    }
    #[allow(unused_assignments)] // the stage timer is re-armed after the last tick of each path
    pub(crate) fn resolve(
        &mut self,
        adapted: impl Into<crate::SharedAdaptedDeclarations>,
        engine: Option<&EngineSeed>,
        mut on_error: impl FnMut(&SnapshotError, &[Skeleton], &[Provenance]),
        executor: &dm_exec::BuildExecutor,
    ) -> Result<TreeSnapshot, SnapshotError> {
        let mut adapted = adapted.into();
        let resolve_started = std::time::Instant::now();
        let mut phases: Vec<(&'static str, f64)> = Vec::new();
        let mut mark = std::time::Instant::now();
        macro_rules! tick {
            ($label:expr) => {{
                phases.push(($label, mark.elapsed().as_secs_f64()));
                mark = std::time::Instant::now();
            }};
        }
        macro_rules! report {
            ($path:expr) => {{
                crate::change_set::record_outcome(format!(
                    "frontend tree detail ({}): {} total={:.3}s",
                    $path,
                    phases
                        .iter()
                        .map(|(label, seconds)| format!("{label}={seconds:.3}s"))
                        .collect::<Vec<_>>()
                        .join(" "),
                    resolve_started.elapsed().as_secs_f64()
                ));
            }};
        }
        if adapted
            .symbol_catalog
            .as_ref()
            .is_some_and(|catalog| !adapted.symbols.is_empty_overlay_of(&catalog.symbols))
        {
            adapted.symbol_catalog = None;
        }
        let origins = std::mem::replace(&mut adapted.origins, Vec::new().into()).into_owned();
        // A state with no entry (a new process or session) restores the stored one of these rows, if any, else the stored
        // tree of a hinted declaration set as its predecessor (`hint_predecessors`).
        let built_without_predecessor = self.entry.is_none();
        let mut hinted_predecessor = false;
        if built_without_predecessor {
            self.entry = self.restore(&adapted.skeletons, engine, executor);
            if self.entry.is_none() && !self.predecessor_hints.is_empty() {
                self.entry = self.restore_predecessor(executor);
                hinted_predecessor = self.entry.is_some();
            }
        }
        self.predecessor_hints.clear();
        let shared_catalog = self.entry.as_ref().is_some_and(|entry| {
            entry
                .symbol_catalog
                .as_ref()
                .zip(adapted.symbol_catalog.as_ref())
                .is_some_and(|(previous, current)| Arc::ptr_eq(previous, current))
        });
        let symbols = (self.entry.is_some() && !shared_catalog).then(|| adapted.symbols.ordered());
        let reusable = self.entry.as_ref().filter(|entry| {
            entry.leaves.same_rows(&adapted.skeletons)
                && (shared_catalog
                    || symbols
                        .as_ref()
                        .is_some_and(|symbols| entry.symbols.ordered() == *symbols))
                && same_engine(entry.engine.as_ref(), engine)
        });
        let mut admitted = reusable.is_some();
        let restored_entry = self.entry.as_ref().is_some_and(|entry| entry.restored);
        if admitted && restored_entry && crate::frontend_verify_enabled() {
            // Build the tree as well and compare every field; on a difference the built tree is the authority.
            let mut built = adapted.clone();
            built.origins = origins.clone().into();
            let stored = &self.entry.as_ref().expect("restored entry").tree;
            // Built as a new process builds it: a fresh state, no store (a `dyn` observer: one instance of `resolve`).
            let mut ignore_errors = |_: &SnapshotError, _: &[Skeleton], _: &[Provenance]| {};
            let ignore: &mut dyn FnMut(&SnapshotError, &[Skeleton], &[Provenance]) = &mut ignore_errors;
            let difference = match RetainedSemanticTree::new().resolve(built, engine, ignore, executor) {
                // By declaration position: a stored tree a session derived (stable-slot splice) keeps that session's slots.
                Ok(snapshot) => crate::metadata_update::splice::first_difference(stored, &snapshot.tree),
                Err(error) => Some(format!("the built tree failed: {error:?}")),
            };
            crate::change_set::record_outcome(match &difference {
                None => "frontend verify: restored tree equals the built tree".to_string(),
                Some(difference) => {
                    eprintln!("frontend verify: RESTORED TREE MISMATCH: {difference}");
                    format!("frontend verify: RESTORED TREE MISMATCH: {difference}")
                }
            });
            admitted = difference.is_none();
        }
        if restored_entry && !admitted {
            // Restored by this request and not admitted: dropped, the tree is built as in a new process. Restored by an
            // earlier request: the update and splice paths take it once its index and dependencies are built.
            // A hinted predecessor is kept: it is materialized and not this request's rows by construction.
            let entry = self.entry.as_mut().expect("restored entry");
            if (built_without_predecessor && !hinted_predecessor) || !entry.materialize() {
                self.entry = None;
            }
        }
        tick!("prepare");
        if let Some(entry) = self.entry.as_ref().filter(|_| admitted) {
            let tree = Arc::clone(&entry.tree);
            let occurrences = crate::OccurrenceTable::build_with_index(
                &tree,
                origins,
                Some(&entry.occurrence_index),
            )
            .map_err(|error| {
                let error = SnapshotError::Origins(error);
                on_error(&error, &adapted.skeletons.to_vec(), &[]);
                error
            })?;
            self.hits += 1;
            let restored = entry.restored;
            if restored {
                if built_without_predecessor { self.share_current(); }
                self.restored += 1;
                self.stored_identities.insert(entry.tree.identity);
            }
            tick!("occurrences");
            report!(if restored { "restored" } else { "reuse" });
            return Ok(TreeSnapshot {
                tree,
                occurrences: Arc::new(occurrences),
            });
        }
        drop(symbols);
        // The catalog has already passed the empty-overlay check above. Its
        // immutable owner is the exact admission input, not a pointer-only key.
        // Standalone adapters clone map descriptors while sharing every Arcstr.
        let symbol_owner = adapted.symbol_catalog.as_ref().map_or_else(
            || Arc::new(adapted.symbols.clone()),
            |catalog| Arc::clone(&catalog.symbols),
        );
        // Exact per-owner equality shares immutable declaration contributions;
        // this index never carries a previous request's source authority.
        let index = self
            .declarations
            .take_authored_index(adapted.skeletons.view())
            .or_else(|| {
                crate::declaration_contributions::KeyedDeclarations::capture_view(
                    self.entry.as_ref().map(|entry| &entry.index),
                    adapted.skeletons.view(),
                )
                .ok()
                .map(|(index, _)| index)
            });
        tick!("index");
        // The entry's index is the index of its leaves: compare the leaves (a shared leaf is equal
        // without visiting its rows) instead of every row of the index.
        let unchanged_declarations = self.entry.as_ref().is_some_and(|entry| {
            !entry.restored && same_engine(entry.engine.as_ref(), engine) && entry.leaves.same_rows(&adapted.skeletons)
        });
        let update_timer = dm_profile::detail_timer("tree.metadata_update_attempt");
        let updated = self.entry.as_ref().and_then(|entry| {
            index.as_ref()?;
            if !same_engine(entry.engine.as_ref(), engine) {
                return None;
            }
            entry.metadata_dependencies.as_ref()?.update(
                &entry.tree,
                entry.index.skeletons(),
                adapted.skeletons.iter(),
                adapted.symbols.clone(),
                executor,
            )
        });
        drop(update_timer);
        tick!("update_attempt");
        // Structural member edits: splice into the retained tree (change set).
        let mut spliced_dependencies = false;
        let mut stable_splice = None;
        let mut verify_splice = None;
        let updated = match updated {
            Some(tree) => Some(tree),
            None => {
                let splice_timer = std::time::Instant::now();
                let attempt = match (self.entry.as_ref(), index.as_ref()) {
                    _ if self.splice_disabled => Err("splice disabled"),
                    (Some(entry), Some(current)) if same_engine(entry.engine.as_ref(), engine) => {
                        match entry.metadata_dependencies.as_ref() {
                            Some(graph) => graph.splice(
                                &entry.tree,
                                &entry.index,
                                current,
                                adapted.symbols.clone(),
                                executor,
                            ),
                            None => Err("no retained dependency graph"),
                        }
                    }
                    (Some(_), _) => Err("engine or declaration index changed"),
                    (None, _) => Err("no retained tree"),
                };
                let elapsed = splice_timer.elapsed().as_secs_f64();
                match attempt {
                    Ok(spliced) => {
                        crate::change_set::record_outcome(format!(
                            "tree splice dirty={} in {elapsed:.3}s",
                            spliced.dirty
                        ));
                        if crate::metadata_update::splice::verify_enabled() {
                            verify_splice = Some(spliced.tree);
                            None
                        } else {
                            spliced_dependencies = true;
                            stable_splice = spliced.stable;
                            self.splices += 1;
                            Some(spliced.tree)
                        }
                    }
                    Err(reason) => {
                        if self.entry.is_some() && !unchanged_declarations {
                            crate::change_set::record_outcome(format!(
                                "tree full ({reason}) after {elapsed:.3}s"
                            ));
                        }
                        None
                    }
                }
            }
        };
        tick!("splice");
        let _full_timer = updated
            .is_none()
            .then(|| dm_profile::detail_timer("tree.full_resolution_total"));
        if let Some(mut tree) = updated {
            // DMB_FRONTEND_VERIFY: the spliced tree is compared with the tree the full constructor
            // builds from the same rows (below, once the identity is refreshed); the spliced one is kept.
            let verify_built = (crate::frontend_verify_enabled() && spliced_dependencies).then(|| {
                let mut built = adapted.clone();
                built.origins = origins.clone().into();
                built
            });
            let identity_timer = dm_profile::detail_timer("tree.update.identity_refresh");
            if !unchanged_declarations {
                let (identity, hierarchy) = crate::adapter::projected_identity_indexed(
                    index
                        .as_ref()
                        .expect("updated tree has current declaration index"),
                    engine,
                )
                .map_err(|error| {
                    let error = SnapshotError::Tree(error);
                    on_error(&error, &adapted.skeletons.to_vec(), &origins);
                    error
                })?;
                tick!("identity_rows");
                tree.refresh_metadata_identity(identity, hierarchy);
            }
            drop(identity_timer);
            tick!("certify");
            let prior_index = self
                .entry
                .as_ref()
                .expect("metadata update has retained entry");
            let occurrence_timer = dm_profile::detail_timer("tree.update.occurrences");
            let occurrences = crate::OccurrenceTable::build_with_index(
                &tree,
                origins,
                Some(&prior_index.occurrence_index),
            )
            .map_err(|error| {
                let error = SnapshotError::Origins(error);
                on_error(&error, &adapted.skeletons.to_vec(), &[]);
                error
            })?;
            drop(occurrence_timer);
            tick!("occurrences");
            let _carry_timer = dm_profile::detail_timer("tree.update.carry_and_publish");
            if !unchanged_declarations {
                record_change_since(
                    &prior_index.tree,
                    &prior_index.index,
                    &mut tree,
                    index.as_ref().expect("updated tree has its index"),
                    "update",
                );
            } else {
                tree.change_since = Some(Arc::new(crate::change_set::ChangeSince {
                    from_identity: prior_index.tree.identity,
                    set: Default::default(),
                }));
            }
            tick!("change_since");
            if let Some(built) = verify_built {
                let mut ignore_errors = |_: &SnapshotError, _: &[Skeleton], _: &[Provenance]| {};
                let ignore: &mut dyn FnMut(&SnapshotError, &[Skeleton], &[Provenance]) = &mut ignore_errors;
                let path = if stable_splice.is_some() { "stable" } else { "renumbered" };
                let difference = match RetainedSemanticTree::new().resolve(built, engine, ignore, executor) {
                    Ok(snapshot) => crate::metadata_update::splice::first_difference(&tree, &snapshot.tree),
                    Err(error) => Some(format!("the built tree failed: {error:?}")),
                };
                crate::change_set::record_outcome(match &difference {
                    None => format!(
                        "frontend verify: {path} tree splice equals the built tree ({} members, {} slots)",
                        tree.member_count(),
                        tree.members.len()
                    ),
                    Some(difference) => {
                        eprintln!("frontend verify: {path} TREE SPLICE MISMATCH: {difference}");
                        format!("frontend verify: {path} TREE SPLICE MISMATCH: {difference}")
                    }
                });
                tick!("verify");
            }
            let tree = Arc::new(tree);
            let entry = self
                .entry
                .as_mut()
                .expect("updated tree has its retained producer");
            // The previous request's tree, index and occurrence index are freed off the request path.
            let replaced_index = std::mem::replace(
                &mut entry.occurrence_index,
                occurrences.target_index(),
            );
            let replaced_tree = std::mem::replace(&mut entry.tree, Arc::clone(&tree));
            let replaced_contributions = std::mem::replace(
                &mut entry.index,
                index.expect("updated tree has its exact contribution index"),
            );
            tick!("swap_entry");
            let _capture_timer = dm_profile::detail_timer("tree.update.capture_dependencies");
            if spliced_dependencies {
                let previous = entry.metadata_dependencies.take();
                entry.metadata_dependencies = match (&stable_splice, &previous) {
                    // Slots kept: take the added members and the changed edges into the graph.
                    (Some(stable), Some(graph)) => {
                        let updated = graph.after_stable_splice(&replaced_tree, &tree, &entry.index, stable);
                        if crate::frontend_verify_enabled() {
                            let fresh = crate::metadata_update::MetadataDependencies::capture(&tree, &entry.index);
                            let difference = match (&updated, &fresh) {
                                (Some(updated), Some(fresh)) => updated.first_difference(fresh),
                                (None, None) => None,
                                (a, b) => Some(format!("updated {} fresh {}", a.is_some(), b.is_some())),
                            };
                            crate::change_set::record_outcome(match difference {
                                None => "frontend verify: stable-slot dependency graph equals a fresh capture".to_string(),
                                Some(difference) => format!("frontend verify: stable-slot dependency graph differs: {difference}"),
                            });
                        }
                        match updated {
                            Some(updated) => Some(updated),
                            None => {
                                crate::change_set::record_outcome("tree splice: stable dependency update declined; captured afresh".to_string());
                                crate::metadata_update::MetadataDependencies::capture(&tree, &entry.index)
                            }
                        }
                    }
                    // Slots renumbered: reissue the stable-key graph for the next edit.
                    _ => crate::metadata_update::MetadataDependencies::capture(&tree, &entry.index),
                };
                release_in_background(previous);
            }
            release_in_background((replaced_index, replaced_tree, replaced_contributions));
            entry.symbol_catalog = adapted.symbol_catalog.clone();
            entry.leaves = adapted.skeletons.clone();
            entry.symbols = symbol_owner;
            // Body indexing follows this return and may fail. Do not keep the
            // previous tree rooted through its now-foreign callable roster.
            // A freed slot is touched: its last node is the removed member (a removed callable
            // issues the roster again).
            let touched: Option<Vec<MemberId>> = stable_splice.as_ref().map(|stable| {
                stable
                    .relinked
                    .iter()
                    .copied()
                    .chain(stable.added.iter().map(|added| added.1))
                    .chain(stable.changed.iter().map(|changed| changed.0))
                    .chain(stable.removed.iter().map(|removed| removed.1))
                    .collect()
            });
            self.discard_foreign_callable_roster_after(&tree, touched.as_deref());
            self.normalization.release_publication();
            self.metadata_updates += 1;
            if unchanged_declarations {
                self.symbol_only_rebinds += 1;
            }
            tick!("capture_dependencies");
            // Census: the slots the update kept (every one but the cone, the changed and the added on
            // a stable splice; none on a renumbering splice) and the declaration rows it compared.
            {
                let slots = tree.members.len();
                let (path, kept, compared) = match (&stable_splice, spliced_dependencies) {
                    (Some(stable), _) => (
                        "stable",
                        slots.saturating_sub(stable.added.len() + stable.changed.len() + stable.removed.len() + stable.relinked.len()),
                        stable.compared,
                    ),
                    (None, true) => ("renumbered", 0, tree.declarations().len()),
                    (None, false) => ("update", slots, 0),
                };
                crate::change_set::record_outcome(format!(
                    "frontend tree census: path={path} slots kept={kept} of {slots}; freed={}; declaration rows compared={compared} of {}",
                    slots - tree.member_count(),
                    tree.declarations().len()
                ));
            }
            report!(if spliced_dependencies { "splice" } else { "update" });
            self.store_entry(if spliced_dependencies { "splice" } else { "update" });
            return Ok(TreeSnapshot {
                tree,
                occurrences: Arc::new(occurrences),
            });
        }
        // Capture admission inputs before consuming them; never memoize failures.

        let symbol_catalog = adapted.symbol_catalog.clone();
        let leaves = adapted.skeletons.clone();
        adapted.origins = origins.into();
        let mut snapshot = adapted.finish_with_engine_normalization(
            engine,
            on_error,
            executor,
            index.as_ref().map(|index| (index, &self.normalization)),
            self.entry
                .as_ref()
                .filter(|entry| same_engine(entry.engine.as_ref(), engine))
                .and_then(|entry| {
                    entry.metadata_dependencies.as_ref().map(|graph| {
                        crate::metadata_update::StructuralMetadata {
                            tree: &entry.tree,
                            declarations: &entry.index,
                            graph,
                        }
                    })
                }),
        )?;
        if let Some(spliced) = &verify_splice {
            let mut candidate = spliced.clone();
            if let Some(index) = index.as_ref() {
                if let Ok((identity, hierarchy)) =
                    crate::adapter::projected_identity_indexed(index, engine)
                {
                    candidate.refresh_metadata_identity(identity, hierarchy);
                }
            }
            match crate::metadata_update::splice::first_difference(&candidate, &snapshot.tree) {
                None => crate::change_set::record_outcome("tree splice verified equal".into()),
                Some(difference) => {
                    eprintln!("dm-tree splice mismatch: {difference}");
                    crate::change_set::record_outcome(format!(
                        "tree splice MISMATCH: {difference}"
                    ));
                }
            }
        }
        match (self.entry.as_ref(), index.as_ref()) {
            (Some(entry), Some(current)) if same_engine(entry.engine.as_ref(), engine) => {
                match Arc::get_mut(&mut snapshot.tree) {
                    Some(tree) => record_change_since(&entry.tree, &entry.index, tree, current, "rebuild"),
                    None => crate::change_set::record_outcome(
                        "demand tokens full (rebuilt tree already shared)".into(),
                    ),
                }
            }
            (Some(_), _) => crate::change_set::record_outcome(
                "demand tokens full (engine or declaration index changed)".into(),
            ),
            (None, _) => {}
        }
        self.discard_foreign_callable_roster(&snapshot.tree);
        let next_entry = index.map(|index| {
            let previous = self.entry.as_ref().and_then(|entry| {
                entry
                    .metadata_dependencies
                    .as_ref()
                    .map(|graph| (graph, &entry.index))
            });
            let metadata_dependencies =
                crate::metadata_update::MetadataDependencies::capture_rebased(
                    &snapshot.tree,
                    &index,
                    previous,
                );
            Entry {
                index,
                leaves,
                symbols: symbol_owner,
                symbol_catalog,
                engine: engine.cloned(),
                tree: Arc::clone(&snapshot.tree),
                occurrence_index: snapshot.occurrences.target_index(),
                metadata_dependencies,
                restored: false,
            }
        });
        self.entry = next_entry;
        if self.entry.is_none() { self.share_current(); }
        if self.entry.is_some() {
            self.store_entry(if built_without_predecessor && !hinted_predecessor { "built" } else { "rebuilt from a predecessor" });
        }
        self.rebuilds += 1;
        tick!("rebuild");
        report!("rebuild");
        Ok(snapshot)
    }
}
/// Classify the declaration change from the retained tree; the answer table carries answers across it.
fn record_change_since(
    previous_tree: &crate::SemanticTree,
    previous: &crate::declaration_contributions::KeyedDeclarations,
    current_tree: &mut crate::SemanticTree,
    current: &crate::declaration_contributions::KeyedDeclarations,
    path: &str,
) {
    let timer = std::time::Instant::now();
    let _detail = dm_profile::detail_timer("tree.update.change_since");
    let change = crate::change_set::StructuralChangeSet::between(
        previous_tree,
        previous,
        current_tree,
        current,
    );
    crate::change_set::record_outcome(format!(
        "declaration change ({path}): {} in {:.3}s",
        change.summary(),
        timer.elapsed().as_secs_f64()
    ));
    current_tree.change_since = change.unclassified.is_none().then(|| {
        Arc::new(crate::change_set::ChangeSince {
            from_identity: previous_tree.identity,
            set: change,
        })
    });
}
fn same_engine(previous: Option<&EngineSeed>, current: Option<&EngineSeed>) -> bool {
    match (previous, current) {
        (None, None) => true,
        (Some(previous), Some(current)) => {
            previous.identity == current.identity
                && previous.hierarchy == current.hierarchy
                && previous.intrinsics == current.intrinsics
                && previous.fields == current.fields
                && previous.symbols.ordered() == current.symbols.ordered()
        }
        _ => false,
    }
}
#[cfg(test)]
#[path = "frontend_semantic_state_tests.rs"]
mod tests;

#[cfg(test)]
#[path = "frontend_callable_lifecycle_tests.rs"]
mod callable_lifecycle_tests;

#[cfg(test)]
#[path = "frontend_semantic_symbol_tests.rs"]
mod symbol_owner_tests;

/// Free a previous request's large owners on a helper thread: dropping a whole tree, syntax roster
/// or index took seconds on the request path, and nothing observes when the memory returns. Without
/// a thread (spawn failure) the value is dropped right here.
pub(crate) fn release_in_background<T: Send + 'static>(value: T) {
    let _ = std::thread::Builder::new()
        .name("dmb-release".into())
        .spawn(move || drop(value));
}
