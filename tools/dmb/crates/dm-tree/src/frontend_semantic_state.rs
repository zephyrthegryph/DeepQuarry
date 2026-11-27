//! Request-independent resolved declarations, never old source/body authority.
use super::EngineSeed;
use crate::{MemberId, Provenance, SemanticTree, Skeleton, SnapshotError, TreeSnapshot};
use std::sync::Arc;

#[derive(Default)]
pub struct RetainedSemanticTree {
    pub(super) declarations: super::declaration_state::RetainedDeclarations,
    entry: Option<Entry>,
    callable_roster: Option<Arc<super::CallableRoster>>,
    /// The roster of the tree before a stable-slot splice that added callables, and the slots the splice touched: the
    /// next `bind_callable_roster` inserts the new bodies into it instead of issuing every callable again.
    roster_before_splice: Option<(Arc<super::CallableRoster>, super::SpliceSlots)>,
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
}
/// Remembered deltas; a consumer that last saw an older revision recomputes.
const DELTA_LOG: usize = 64;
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
}
impl RetainedSemanticTree {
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
    fn discard_foreign_callable_roster_after(&mut self, tree: &Arc<SemanticTree>, touched: Option<&super::SpliceSlots>) {
        self.roster_before_splice = None;
        if let Some(roster) = &self.callable_roster {
            if !roster.authenticates_tree(tree) {
                let rebound = touched.and_then(|touched| roster.rebind_after_stable_splice(tree, touched));
                if let Some(touched) = touched {
                    crate::change_set::record_outcome(format!(
                        "callable roster after stable splice ({} touched, {} removed, {} moved): {}",
                        touched.touched.len(),
                        touched.removed.len(),
                        touched.moved.len(),
                        if rebound.is_some() { "kept" } else { "update pending" }
                    ));
                    if rebound.is_none() {
                        // The bodies are not indexed yet: `bind_callable_roster` updates this roster for them.
                        self.roster_before_splice = Some((Arc::clone(roster), touched.clone()));
                    }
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
                self.roster_before_splice = None;
                return Ok(Arc::clone(roster));
            }
        }
        if let Some((previous, touched)) = self.roster_before_splice.take() {
            let started = std::time::Instant::now();
            if let Some(roster) = previous.insert_after_stable_splice(tree, bodies, &touched) {
                let inserted = started.elapsed();
                if crate::frontend_verify_enabled() {
                    let fresh = super::CallableRoster::issue(tree, bodies)?;
                    crate::change_set::record_outcome(match roster.first_difference(&fresh) {
                        None => "frontend verify: inserted callable roster equals a fresh issue".to_string(),
                        Some(what) => {
                            eprintln!("frontend verify: INSERTED CALLABLE ROSTER DIFFERS ({what})");
                            format!("frontend verify: INSERTED CALLABLE ROSTER DIFFERS ({what})")
                        }
                    });
                }
                crate::change_set::record_outcome(format!(
                    "callable roster: {} bodies, previous roster updated in {:.3}s",
                    roster.members().len(),
                    inserted.as_secs_f64()
                ));
                self.callable_roster = Some(Arc::clone(&roster));
                return Ok(roster);
            }
            crate::change_set::record_outcome("callable roster: insertion declined; issued again".to_string());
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
            normalization: crate::owner_normalization::RetainedNormalization::with_shared(owner),
            ..Self::default()
        }
    }
    pub fn clear(&mut self) {
        self.entry = None;
        self.callable_roster = None;
        self.roster_before_splice = None;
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
    pub(super) fn resolve(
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
        let origins = std::mem::replace(&mut adapted.origins, Vec::new().into());
        let shared_catalog = self.entry.as_ref().is_some_and(|entry| {
            entry
                .symbol_catalog
                .as_ref()
                .zip(adapted.symbol_catalog.as_ref())
                .is_some_and(|(previous, current)| Arc::ptr_eq(previous, current))
        });
        // The rows first (leaf by leaf): the spelling tables are sorted and compared only for the same rows.
        let same_rows = self.entry.as_ref().is_some_and(|entry| entry.leaves.same_rows(&adapted.skeletons));
        let reusable = self.entry.as_ref().filter(|entry| {
            same_rows
                && (shared_catalog || entry.symbols.ordered() == adapted.symbols.ordered())
                && same_engine(entry.engine.as_ref(), engine)
        });
        tick!("prepare");
        if let Some(entry) = reusable {
            let tree = Arc::clone(&entry.tree);
            let occurrences = crate::OccurrenceTable::build_from_roster(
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
            tick!("occurrences");
            report!("reuse");
            return Ok(TreeSnapshot {
                tree,
                occurrences: Arc::new(occurrences),
            });
        }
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
        // `entry.leaves` are the rows of `entry.index`: compared leaf by leaf (a shared leaf without visiting its rows).
        let unchanged_declarations = self.entry.as_ref().is_some_and(|entry| {
            same_engine(entry.engine.as_ref(), engine) && same_rows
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
                    on_error(&error, &adapted.skeletons.to_vec(), &origins.clone().into_owned());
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
            let occurrences = crate::OccurrenceTable::build_from_roster(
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
            let touched: Option<super::SpliceSlots> = stable_splice.as_ref().map(|stable| super::SpliceSlots {
                touched: stable
                    .relinked
                    .iter()
                    .copied()
                    .chain(stable.added.iter().map(|added| added.1))
                    .chain(stable.changed.iter().map(|changed| changed.0))
                    .chain(stable.moved.iter().map(|moved| moved.1))
                    .collect(),
                removed: stable.removed.iter().map(|removed| removed.1).collect(),
                moved: stable.moved.clone(),
            });
            self.discard_foreign_callable_roster_after(&tree, touched.as_ref());
            self.normalization.release_publication();
            self.metadata_updates += 1;
            if unchanged_declarations {
                self.symbol_only_rebinds += 1;
            }
            tick!("capture_dependencies");
            report!(if spliced_dependencies { "splice" } else { "update" });
            return Ok(TreeSnapshot {
                tree,
                occurrences: Arc::new(occurrences),
            });
        }
        // Capture admission inputs before consuming them; never memoize failures.

        let symbol_catalog = adapted.symbol_catalog.clone();
        let leaves = adapted.skeletons.clone();
        adapted.origins = origins;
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
            }
        });
        self.entry = next_entry;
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
