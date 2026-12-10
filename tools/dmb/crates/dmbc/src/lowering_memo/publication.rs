//! Successful current ownership over the existing procedure observation core.
use super::*;
type RichLease = dm_session::ObservedArtifactLease<
    CachedProcedure,
    ResolveQuery,
    dm_ir::ResolvedMeaning,
    ReadDomain,
>;
pub struct RetainedProcedures {
    pub(crate) values: Arc<LoweringMemo<CachedProcedure>>,
    publication: Arc<dm_session::ArtifactPublication<RichLease>>,
}
impl Default for RetainedProcedures {
    fn default() -> Self {
        Self {
            values: LoweringMemo::shared_current_rosters_with_limit(RESIDENT_LIMIT),
            publication: Arc::new(Default::default()),
        }
    }
}
impl RetainedProcedures {
    fn begin(&self, publishable: bool) -> dm_session::ArtifactAttempt<RichLease> {
        let lease = self.values.lease();
        if publishable {
            self.publication.begin(lease)
        } else {
            self.publication.begin_ephemeral(lease)
        }
    }
    pub(crate) fn visit_storage(
        &self,
        visit: impl FnMut(dm_session::ArtifactStorageView<'_, CachedProcedure>),
    ) {
        self.values.visit_storage(visit);
    }
}
impl ProcedureMemo {
    pub fn with_resident_for_request(
        policy: u128,
        owner: Arc<RetainedProcedures>,
        disk: Option<Arc<crate::runner_disk::LazyDisk>>,
        publishable: bool,
    ) -> Self {
        let mut memo = Self::with_resident(policy, Arc::clone(&owner.values), disk);
        memo.rich_attempt = Some(owner.begin(publishable));
        memo.publishable = publishable;
        memo
    }
    pub(crate) fn visit_resident<R: Resolver>(
        &self,
        key: &[u8],
        host: &R,
        accept: &mut dyn FnMut(&Arc<CachedProcedure>) -> bool,
    ) -> (
        Option<dm_session::AcceptedArtifact<CachedProcedure>>,
        Option<ResolveQuery>,
    ) {
        if let Some(attempt) = &self.rich_attempt {
            // Exact host/caller callbacks run outside the generic core lock.
            // The core atomically budgets a new/reattached physical claim.
            attempt
                .with_pending(|lease| lease.visit_explained_accepted(key, host, accept))
                .unwrap_or((None, None))
        } else {
            self.values.visit_receipted(key, host, accept)
        }
    }
    /// Called only after successful complete compilation/output admission; `executor` notes the lowering carry's reads.
    pub(crate) fn publish_successful(&self, executor: Option<&dm_exec::BuildExecutor>) {
        if !self.publishable {
            return;
        }
        if let Some(owner) = &self.symbolic {
            let _timer = dm_profile::detail_timer("memo.publish.symbolic");
            owner.publish_successful_on(executor);
        }
        let carried = self
            .initializer_stage_carried
            .load(std::sync::atomic::Ordering::Relaxed);
        if let Some(owner) = self.initializers.as_ref().filter(|_| !carried) {
            let _timer = dm_profile::detail_timer("memo.publish.initializers");
            owner.publish_successful();
        }
        if let Some(owner) = &self.startup {
            let _timer = dm_profile::detail_timer("memo.publish.startup");
            owner.publish_successful();
        }
        if let Some(owner) = self.initializer_fragments.as_ref().filter(|_| !carried) {
            let _timer = dm_profile::detail_timer("memo.publish.initializer_fragments");
            owner.publish_successful();
        }
        if let Some(owner) = self.initializer_assemblies.as_ref().filter(|_| !carried) {
            let _timer = dm_profile::detail_timer("memo.publish.initializer_assemblies");
            owner.publish_successful();
        }
        if let Some(owner) = self.class_projections.as_ref().filter(|_| !carried) {
            let _timer = dm_profile::detail_timer("memo.publish.class_projections");
            owner.publish_successful();
        }
        if let Some(owner) = &self.required_types {
            let _timer = dm_profile::detail_timer("memo.publish.required_types");
            owner.publish_successful();
        }
        if let Some(owner) = &self.link_bindings {
            let _timer = dm_profile::detail_timer("memo.publish.link_bindings");
            owner.publish_successful();
        }
        if let Some(stages) = &self.stages {
            stages.publish_successful(self.query_db().and_then(|db| db.answers_version()));
        }
        if let Some(index) = self.dep_index.get().and_then(Option::as_ref) {
            let world = self.query_db().and_then(|db| db.answer_world());
            if let (Some(owner), Some(world)) = (&self.symbolic, world) {
                owner.note_carry_in_index(index, world);
            }
            let _timer = dm_profile::detail_timer("memo.publish.dep_index");
            index.flush();
        }
        let _timer = dm_profile::detail_timer("memo.publish.procedures");
        self.publish_procedures();
    }
    /// After an output patched onto the retained one: publish only the stores whose request view is complete for this
    /// request. The startup capture runs over every current body (hits and recaptures alike, `StartupArtifacts::retain_keys`
    /// keeps exactly the current roster), so its view is what a whole compile would publish; left unpublished, a session that
    /// began from a restored patch base never had a startup hit and recaptured every static-bearing body on each edit. The
    /// procedure and the other stores hold only what the patch relowered, so publishing them would evict the rest.
    pub(crate) fn publish_after_patch(&self) {
        if !self.publishable {
            return;
        }
        if let Some(owner) = &self.startup {
            let _timer = dm_profile::detail_timer("memo.publish.startup");
            owner.publish_successful();
        }
    }
    pub(crate) fn publish_procedures(&self) -> bool {
        self.rich_attempt
            .as_ref()
            .is_some_and(|attempt| attempt.publish_successful())
    }
}

#[cfg(test)]
#[path = "publication_tests.rs"]
mod tests;
