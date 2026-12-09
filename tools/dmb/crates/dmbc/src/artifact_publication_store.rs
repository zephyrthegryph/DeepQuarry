//! Request claims on the existing observed core; no second payload store.
//! Shared leases replay exact answers rather than trusting issuer-local versions.
use dm_session::observations::ObservationHost;
use dm_session::{
    ArtifactAttempt, ArtifactPublication, Observation, ObservedArtifactLease,
    ObservedArtifactStorageView, ObservedArtifactStore, Receipt,
};
use std::sync::Arc;
type Lease<T, Q, A, D> = ObservedArtifactLease<T, Q, A, D>;
pub(crate) struct PublicationStore<T, Q, A, D> {
    core: Arc<ObservedArtifactStore<T, Q, A, D>>,
    publication: Option<Arc<ArtifactPublication<Lease<T, Q, A, D>>>>,
    attempt: Option<ArtifactAttempt<Lease<T, Q, A, D>>>,
}
impl<T, Q, A, D> PublicationStore<T, Q, A, D>
where
    T: Send + Sync + 'static,
    Q: Send + Sync + 'static,
    A: Send + Sync + 'static,
    D: Send + Sync + 'static,
{
    pub(crate) fn publish_successful(&self) -> bool {
        self.attempt
            .as_ref()
            .is_none_or(ArtifactAttempt::publish_successful)
    }
}
impl<T, Q, A, D> PublicationStore<T, Q, A, D>
where
    T: Send + Sync + 'static,
    Q: Send + Sync + 'static,
    A: Send + Sync + 'static,
    D: Send + Sync + 'static,
{
    /// A store over the daemon-wide core named `name` (shared by every session and variant, each with its own lease) when
    /// the daemon runs, else over a private core. `name` is the purpose: two purposes never share keys.
    pub(crate) fn shared_current_revision(name: &'static str) -> Self {
        Self::over(crate::shared_store::artifact_core(name, None))
    }
    /// A store over a private core: tests and owners whose artifacts are not content-defined.
    pub(crate) fn current_revision() -> Self {
        Self::over(ObservedArtifactStore::shared_current_rosters())
    }
    fn over(core: Arc<ObservedArtifactStore<T, Q, A, D>>) -> Self {
        let publication = Arc::new(ArtifactPublication::default());
        let attempt = Some(publication.begin(core.lease()));
        Self {
            core,
            publication: Some(publication),
            attempt,
        }
    }
    /// An owner with its own explicit aggregate budget: always a private core, never the daemon-wide one.
    pub(crate) fn with_limit(bytes: usize) -> Self {
        let core = ObservedArtifactStore::shared_current_rosters_with_limit(bytes);
        let publication = Arc::new(ArtifactPublication::default());
        let attempt = Some(publication.begin(core.lease()));
        Self {
            core,
            publication: Some(publication),
            attempt,
        }
    }
}
impl<T, Q, A, D> PublicationStore<T, Q, A, D> {
    pub(crate) fn for_request(&self, publishable: bool) -> Self {
        let attempt = self.publication.as_ref().map(|owner| {
            if publishable {
                owner.begin(self.core.lease())
            } else {
                owner.begin_ephemeral(self.core.lease())
            }
        });
        Self {
            core: Arc::clone(&self.core),
            publication: self.publication.clone(),
            attempt,
        }
    }
    pub(crate) fn retain_current_keys<'a>(&self, keys: impl IntoIterator<Item = &'a [u8]>) {
        match &self.attempt {
            Some(attempt) => {
                attempt.with_pending(|lease| lease.retain_current_keys(keys));
            }
            None => self.core.retain_current_keys(keys),
        }
    }
    /// Explicit performance-cache eviction; does not alter publication generation identity.
    pub(crate) fn evict_all_claims(&self) {
        self.retain_current_keys(std::iter::empty::<&[u8]>());
        if let Some(owner) = &self.publication {
            owner.with_published(|lease| lease.retain_current_keys(std::iter::empty::<&[u8]>()));
        }
    }
    pub(crate) fn visit_storage(
        &self,
        visitor: impl FnMut(ObservedArtifactStorageView<'_, T, Q, A, D>),
    ) {
        self.core.visit_storage(visitor);
    }
}
impl<T: Send + Sync, Q: Clone + Ord, A: Clone + Eq, D: Clone + Ord> PublicationStore<T, Q, A, D> {
    pub(crate) fn prune_for_pressure(
        &self,
        limit: usize,
        charge: impl FnMut(&Arc<[u8]>, &Receipt<Q, A, D>, &Arc<T>) -> Option<usize>,
    ) -> dm_session::PressurePrune
    where
        D: Copy,
    {
        self.core.prune_for_pressure(limit, charge)
    }
    pub(crate) fn prune_for_pressure_shared(
        &self,
        limit: usize,
        charge: impl FnMut(
            &Arc<[u8]>,
            &Receipt<Q, A, D>,
            &Arc<T>,
            usize,
        ) -> Option<Vec<dm_session::PressureAllocation>>,
    ) -> dm_session::PressurePrune
    where
        D: Copy,
    {
        self.core.prune_for_pressure_shared(limit, charge)
    }
    pub(crate) fn lookup<H: ObservationHost<Q, A, D>>(
        &self,
        key: &[u8],
        host: &H,
    ) -> Option<Arc<T>> {
        self.visit_explained(key, host, &mut |_| true).0
    }
    pub(crate) fn visit_explained<H: ObservationHost<Q, A, D>>(
        &self,
        key: &[u8],
        host: &H,
        accept: &mut dyn FnMut(&Arc<T>) -> bool,
    ) -> (Option<Arc<T>>, Option<Q>) {
        match &self.attempt {
            Some(attempt) => attempt
                .with_pending(|lease| lease.visit_explained(key, host, accept))
                .unwrap_or((None, None)),
            None => self.core.visit_explained(key, host, accept),
        }
    }
    /// Additive current-issuer admission. Ordinary/cross-host callers keep
    /// `visit_explained`; observable hosts always replay every exact answer.
    /// Only complete matching immutable provider-qualified issuer receipts skip
    /// their own domains (including engine overlays, never a bare source stamp).
    pub(crate) fn visit_current_qualified<H: ObservationHost<Q, A, D>>(
        &self,
        key: &[u8],
        host: &H,
        accept: &mut dyn FnMut(&Arc<T>) -> bool,
    ) -> (Option<Arc<T>>, Option<Q>)
    where
        Q: Send + Sync + 'static,
        A: Send + Sync + 'static,
        D: Send + Sync + 'static,
    {
        if host.observes_answers() {
            return self.visit_explained(key, host, accept);
        }
        let admission = dm_session::observations::ReceiptAdmission::new(host);
        self.visit_current_qualified_in(key, &admission, accept)
    }
    /// The borrowed request context is the sole current provider authority; no
    /// separately supplied host can mix certificates from another provider.
    pub(crate) fn visit_current_qualified_in<H: ObservationHost<Q, A, D>>(
        &self,
        key: &[u8],
        admission: &dm_session::observations::ReceiptAdmission<'_, Q, A, D, H>,
        accept: &mut dyn FnMut(&Arc<T>) -> bool,
    ) -> (Option<Arc<T>>, Option<Q>)
    where
        Q: Send + Sync + 'static,
        A: Send + Sync + 'static,
        D: Send + Sync + 'static,
    {
        let mut validate =
            |reads: &Receipt<Q, A, D>| admission.first_changed_receipted(reads, |_| {});
        let (accepted, changed) = match &self.attempt {
            Some(attempt) => attempt
                .with_pending(|lease| lease.visit_receipted_with(key, &mut validate, accept))
                .unwrap_or((None, None)),
            None => self.core.visit_receipted_with(key, &mut validate, accept),
        };
        (accepted.map(|receipt| receipt.value), changed)
    }
    /// [`Self::visit_current_qualified_in`], handing back the accepted variant's stored receipt with its value (a caller
    /// keeping the value by key proves the same receipt again later without visiting the store).
    #[allow(clippy::type_complexity)]
    pub(crate) fn visit_current_qualified_receipted_in<H: ObservationHost<Q, A, D>>(
        &self,
        key: &[u8],
        admission: &dm_session::observations::ReceiptAdmission<'_, Q, A, D, H>,
        accept: &mut dyn FnMut(&Arc<T>) -> bool,
    ) -> (Option<(Arc<T>, Receipt<Q, A, D>)>, Option<Q>)
    where
        Q: Send + Sync + 'static,
        A: Send + Sync + 'static,
        D: Send + Sync + 'static,
    {
        let mut validate =
            |reads: &Receipt<Q, A, D>| admission.first_changed_receipted(reads, |_| {});
        let (accepted, changed) = match &self.attempt {
            Some(attempt) => attempt
                .with_pending(|lease| lease.visit_receipted_with(key, &mut validate, accept))
                .unwrap_or((None, None)),
            None => self.core.visit_receipted_with(key, &mut validate, accept),
        };
        (accepted.map(|receipt| (receipt.value, receipt.reads)), changed)
    }
    /// The request's pending lease takes every claim of the last published lease in one pass (a bit per variant, no
    /// observation replayed): a caller that keeps its published values by key starts from exactly the claims it keeps
    /// and releases the few it does not (`release_claim`). None without a published lease.
    pub(crate) fn carry_published_claims(&self) -> Option<usize> {
        let owner = self.publication.as_ref()?;
        let attempt = self.attempt.as_ref()?;
        owner
            .with_published(|published| attempt.with_pending(|pending| pending.claim_all_held_by(published)))
            .flatten()
    }
    /// Release the pending lease's claim on the stored variant `value` of `key` (only that variant).
    pub(crate) fn release_claim(&self, key: &[u8], value: &Arc<T>) -> bool {
        self.attempt
            .as_ref()
            .and_then(|attempt| attempt.with_pending(|pending| pending.release_claim(key, value)))
            .unwrap_or(false)
    }
    /// Fresh producer publication after exact current input admission missed.
    /// Versions were recorded by the same current immutable evaluator host.
    /// Equal locator/read ledgers cannot reuse the rejected old input payload.
    /// The no-lease compatibility core insertion already creates a fresh value.
    pub(crate) fn insert_current_qualified_with(
        &self,
        key: Arc<[u8]>,
        reads: Receipt<Q, A, D>,
        weight: usize,
        create: impl FnOnce() -> T,
    ) -> Option<Arc<T>> {
        match &self.attempt {
            Some(attempt) => attempt
                .with_pending(|lease| {
                    lease.insert_fresh_with_qualified_receipt(key, reads, weight, create)
                })
                .flatten(),
            None => self
                .core
                .insert_with_receipt(key, reads, weight, create),
        }
    }
    /// Fresh post-miss producer output whose exact inputs live in its payload.
    /// A short locator and unchanged read ledger cannot certify those inputs.
    pub(crate) fn insert_fresh_with_owned(
        &self,
        key: Arc<[u8]>,
        reads: Vec<Observation<Q, A, D>>,
        weight: usize,
        create: impl FnOnce() -> T,
    ) -> Option<Arc<T>> {
        self.insert_current_qualified_with(key, reads.into(),weight, create)
    }
    /// Original accepted receipt; caller may compare it with an independent producer.
    pub(crate) fn lookup_accepted<H: ObservationHost<Q, A, D>>(
        &self,
        key: &[u8],
        host: &H,
    ) -> Option<dm_session::ObservedArtifact<T, Q, A, D>> {
        match &self.attempt {
            Some(attempt) => attempt
                .with_pending(|lease| lease.visit_explained_accepted(key, host, &mut |_| true).0)
                .flatten(),
            None => self.core.visit_receipted(key, host, &mut |_| true).0,
        }
    }
    pub(crate) fn insert_with(
        &self,
        key: Arc<[u8]>,
        reads: Vec<Observation<Q, A, D>>,
        weight: usize,
        create: impl FnOnce() -> T,
    ) -> bool {
        self.insert_with_owned(key, reads, weight, create)
            .is_some()
    }
    pub(crate) fn insert_with_owned(
        &self,
        key: Arc<[u8]>,
        reads: Vec<Observation<Q, A, D>>,
        weight: usize,
        create: impl FnOnce() -> T,
    ) -> Option<Arc<T>> {
        self.insert_with_receipt(key, reads.into(),weight, create)
    }
    pub(crate) fn insert_with_receipt(
        &self,
        key: Arc<[u8]>,
        reads: Receipt<Q, A, D>,
        weight: usize,
        create: impl FnOnce() -> T,
    ) -> Option<Arc<T>> {
        match &self.attempt {
            Some(attempt) => attempt
                .with_pending(|lease| lease.insert_with_receipt(key, reads, weight, create))
                .flatten(),
            None => self
                .core
                .insert_with_receipt(key, reads, weight, create),
        }
    }
}

#[cfg(test)]
#[path = "artifact_publication_store_tests.rs"]
mod tests;

pub(crate) type Store<T, Q, A, D> = PublicationStore<T, Q, A, D>;

#[cfg(test)]
#[path = "artifact_publication_qualified_tests.rs"]
mod qualified_tests;
