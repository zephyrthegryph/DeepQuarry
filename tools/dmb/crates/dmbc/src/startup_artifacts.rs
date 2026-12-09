//! Position-independent stored-declaration syntax. Every use is bound to an
//! authenticated current body before this immutable payload may be borrowed.
use dm_ir::{ProcedureIdentity, ProcedureStaticDeclaration};
use dm_session::observations::ObservationHost;
use dm_tree::frontend::{IssuedStaticPlan, RelativeStaticPlan};
use std::sync::{
    atomic::{AtomicU64, Ordering},
    Arc,
};

#[path = "startup_allocation_store.rs"]
mod allocation_store;
#[path = "startup_callable_index.rs"]
mod callable_index;
#[path = "startup_inventory_receipt.rs"]
mod inventory_receipt;
const INVENTORY_KEY: &[u8] = b"dmbc-startup-inventory-v1\0";

pub struct StartupArtifacts {
    callables: Arc<callable_index::CallableIndex>,
    values: crate::initializer_lowering::receipts::publication_store::Store<
        Artifact,
        Query,
        Answer,
        Option<dm_ir::ReadDomain>,
    >,
    pub hits: AtomicU64,
    pub recomputed: AtomicU64,
    pub declined: AtomicU64,
    pub inventory_hits: AtomicU64,
    pub inventory_recomputed: AtomicU64,
    /// Layouts carried by the per-procedure receipts (`startup_receipts.rs`) in this view's requests.
    pub layouts_carried: AtomicU64,
    /// Syntax hits over the retained store's life, every request view of it counted (tests read it on the retained store).
    lifetime_hits: Arc<AtomicU64>,
    /// The last request's per-procedure startup receipts (`startup_receipts.rs`), shared by every request view.
    receipts: Arc<crate::startup_receipts::Held>,
}
impl Default for StartupArtifacts {
    fn default() -> Self {
        Self {
            callables: Default::default(),
            values:
                crate::initializer_lowering::receipts::publication_store::Store::shared_current_revision("startup.artifacts"),
            hits: AtomicU64::new(0),
            recomputed: AtomicU64::new(0),
            declined: AtomicU64::new(0),
            inventory_hits: AtomicU64::new(0),
            inventory_recomputed: AtomicU64::new(0),
            layouts_carried: AtomicU64::new(0),
            lifetime_hits: Default::default(),
            receipts: Default::default(),
        }
    }
}
pub(crate) enum Artifact {
    Syntax(Arc<RelativeStaticPlan>),
    Layout(Arc<dm_tree::procedure_statics::StaticLayout>),
    Inventory(inventory_receipt::InventoryReceipt),
    Allocation(Arc<crate::startup_allocation::AllocationReceipt>),
    AllocationFinal(Arc<crate::startup_allocation::FinalReceipt>),
}
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) enum Query {
    Static(ProcedureIdentity),
    Resolver(dm_ir::ResolveQuery),
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Answer {
    Static(Arc<[Arc<ProcedureStaticDeclaration>]>),
    Resolver(dm_ir::ResolvedMeaning),
    Unavailable,
}
struct StaticInputs(Arc<[Arc<ProcedureStaticDeclaration>]>);
impl ObservationHost<Query, Answer, Option<dm_ir::ReadDomain>> for StaticInputs {
    fn answer(&self, query: &Query) -> Answer {
        match query {
            Query::Static(_) => Answer::Static(Arc::clone(&self.0)),
            Query::Resolver(_) => Answer::Unavailable,
        }
    }
}
fn layout_key(procedure: ProcedureIdentity) -> Arc<[u8]> {
    let mut key = b"dmbc-procedure-static-layout-v1\0".to_vec();
    key.extend_from_slice(&procedure.owner.bits().to_le_bytes());
    key.extend_from_slice(&procedure.name.bits().to_le_bytes());
    key.push(u8::from(procedure.verb));
    key.extend_from_slice(&procedure.occurrence.to_le_bytes());
    key.into()
}
/// A body's key: its procedure identity and its text's length and digest (`crate::body_digest`), not the text itself, which
/// every request copied into a key and hashed again for every body.
pub(super) fn key(identity: ProcedureIdentity, length: usize, digest: u128) -> Vec<u8> {
    let mut key = b"dmbc-startup-static-syntax-v2\0".to_vec();
    key.extend_from_slice(&identity.owner.bits().to_le_bytes());
    key.extend_from_slice(&identity.name.bits().to_le_bytes());
    key.push(u8::from(identity.verb));
    key.extend_from_slice(&identity.occurrence.to_le_bytes());
    key.extend_from_slice(&(length as u64).to_le_bytes());
    key.extend_from_slice(&digest.to_le_bytes());
    key
}
impl StartupArtifacts {
    pub(crate) fn compact_for_pressure(&self, bytes: usize) -> dm_session::PressurePrune {
        self.clear_callable_index();
        self.values.prune_for_pressure(
            bytes,
            crate::heap_census::startup_artifacts::compact::weight,
        )
    }
    pub(crate) fn for_request(&self, publishable: bool) -> Arc<Self> {
        Arc::new(Self {
            callables: Arc::clone(&self.callables),
            values: self.values.for_request(publishable),
            hits: AtomicU64::new(0),
            recomputed: AtomicU64::new(0),
            declined: AtomicU64::new(0),
            inventory_hits: AtomicU64::new(0),
            inventory_recomputed: AtomicU64::new(0),
            layouts_carried: AtomicU64::new(0),
            lifetime_hits: Arc::clone(&self.lifetime_hits),
            receipts: Arc::clone(&self.receipts),
        })
    }
    #[cfg(test)]
    pub(crate) fn lifetime_hits(&self) -> u64 {
        self.lifetime_hits.load(Ordering::Relaxed)
    }
    pub(crate) fn publish_successful(&self) -> bool {
        self.values.publish_successful()
    }
    /// The per-procedure startup receipts kept across requests.
    pub(crate) fn receipts(&self) -> &crate::startup_receipts::Held {
        &self.receipts
    }

    /// Drop only the source-neutral callable index's strong semantic root.
    /// Stored static syntax/layout payloads do not own the semantic tree.
    pub(crate) fn clear_callable_index(&self) {
        self.callables.clear();
    }

    pub(crate) fn retain_callable_tree(&self, tree: Option<&Arc<dm_tree::SemanticTree>>) {
        self.callables.retain_tree(tree);
    }
    pub(super) fn unit_members(
        &self,
        frontend: &dm_tree::frontend::ColdFrontend,
    ) -> Result<
        Arc<std::collections::BTreeMap<crate::lowering::UnitIdentity, dm_tree::MemberId>>,
        String,
    > {
        self.callables.get(frontend)
    }
    pub(crate) fn visit_callable_storage(
        &self,
        visitor: impl FnMut(
            dm_session::ObservedArtifactStorageView<
                '_,
                Arc<std::collections::BTreeMap<crate::lowering::UnitIdentity, dm_tree::MemberId>>,
                (),
                Arc<dm_tree::frontend::CallableRoster>,
                (),
            >,
        ),
    ) {
        self.callables.visit_storage(visitor);
    }

    pub(super) fn retain_keys<'a>(
        &self,
        keys: impl IntoIterator<Item = &'a [u8]>,
        procedures: impl IntoIterator<Item = ProcedureIdentity>,
    ) {
        let mut roster: Vec<Arc<[u8]>> = keys.into_iter().map(Arc::from).collect();
        roster.extend(procedures.into_iter().map(layout_key));
        roster.push(Arc::from(INVENTORY_KEY));
        roster.extend(crate::startup_allocation::retained_keys().map(Arc::from));
        self.values
            .retain_current_keys(roster.iter().map(AsRef::as_ref));
    }
    pub(super) fn lookup(&self, key: &[u8]) -> Option<Arc<RelativeStaticPlan>> {
        let value = self.values.lookup(key, &StaticInputs(Arc::from([])))?;
        let Artifact::Syntax(payload) = value.as_ref() else {
            return None;
        };
        self.hits.fetch_add(1, Ordering::Relaxed);
        self.lifetime_hits.fetch_add(1, Ordering::Relaxed);
        Some(Arc::clone(payload))
    }
    pub(super) fn remember(&self, key: Vec<u8>, receipt: &Arc<IssuedStaticPlan>) {
        let Ok(payload) = receipt.relative_payload() else {
            self.declined.fetch_add(1, Ordering::Relaxed);
            self.recomputed.fetch_add(1, Ordering::Relaxed);
            return;
        };
        // Current-roster retention has no byte admission budget. The issued
        // relative payload remains mandatory; this is only an inline charge.
        self.values.insert_with(
            key.into(),
            Vec::new(),
            std::mem::size_of::<Artifact>(),
            || Artifact::Syntax(payload),
        );
        self.recomputed.fetch_add(1, Ordering::Relaxed);
    }
}

impl StartupArtifacts {
    pub(super) fn admit_layout(
        &self,
        procedure: ProcedureIdentity,
        declarations: Arc<[Arc<ProcedureStaticDeclaration>]>,
    ) -> Option<Arc<dm_tree::procedure_statics::StaticLayout>> {
        let key = layout_key(procedure);
        let host = StaticInputs(Arc::clone(&declarations));
        if let Some(owner) = self.values.lookup(&key, &host) {
            if let Artifact::Layout(layout) = owner.as_ref() {
                return Some(Arc::clone(layout));
            }
        }
        let ledger = dm_session::observations::ObservationLedger::default();
        ledger.record(
            Query::Static(procedure),
            Answer::Static(Arc::clone(&declarations)),
            None);
        // Current-roster store has no byte admission budget. Exact owner
        // accounting belongs to explicit census, not a hot-path heap walk.
        let layout = dm_tree::procedure_statics::StaticLayout::capture(procedure, declarations)?;
        let owner = self.values.insert_with_owned(
            key,
            ledger.reads(),
            0,
            || Artifact::Layout(Arc::new(layout)),
        )?;
        match owner.as_ref() {
            Artifact::Layout(layout) => Some(Arc::clone(layout)),
            _ => None,
        }
    }
    /// Called only after current source capture and initializer assembly succeed.
    #[cfg(test)]
    pub(super) fn inventory(
        &self,
        plans: &[&dm_tree::procedure_statics::StaticPlan],
    ) -> Result<Arc<dm_tree::procedure_statics::StaticInventory>, String> {
        self.inventory_with_rosters(plans, &[])
    }
    pub(super) fn inventory_with_rosters(
        &self,
        plans: &[&dm_tree::procedure_statics::StaticPlan],
        rosters: &[Option<Arc<[Arc<ProcedureStaticDeclaration>]>>],
    ) -> Result<Arc<dm_tree::procedure_statics::StaticInventory>, String> {
        // Per-procedure receipts (`startup_receipts.rs`): a procedure whose plan is certified the same as the last request's
        // (found by an aligned cursor, so a procedure added or removed before it does not move it) takes that request's
        // layout without sorting its declarations or asking the store.
        let held = self.receipts.layouts();
        let verify = crate::startup_receipts::verify_enabled();
        let mut rows = Vec::with_capacity(plans.len());
        let mut receipts = Vec::with_capacity(plans.len());
        let mut reused = 0usize;
        let mut verify_mismatches = 0usize;
        let mut cursor = 0usize;
        for (index, plan) in plans.iter().enumerate() {
            let owner = rosters.get(index).and_then(Option::as_ref);
            let carried = held
                .as_ref()
                .and_then(|held| held.carried(&mut cursor, plan, owner));
            if let Some(layout) = carried.clone().filter(|_| !verify) {
                reused += 1;
                receipts.push(crate::startup_receipts::LayoutReceipt::new(plan, owner, &layout));
                rows.push((plan.procedure, layout));
                continue;
            }
            let declarations = match owner {
                Some(owner) => {
                    let mut current: Vec<_> = plan.declarations.iter().collect();
                    current.sort_by_key(|declaration| declaration.identity);
                    if !owner.iter().map(AsRef::as_ref).eq(current) {
                        if carried.is_some() {
                            crate::daemon_eprintln!(
                                "native startup receipts verify: MISMATCH carried procedure {:?} at {index} whose plan differs from its roster",
                                plan.procedure
                            );
                        }
                        return self.fresh_inventory(plans);
                    }
                    Arc::clone(owner)
                }
                None => {
                    let mut declarations: Vec<_> =
                        plan.declarations.iter().cloned().map(Arc::new).collect();
                    declarations.sort_by_key(|declaration| declaration.identity);
                    declarations.into()
                }
            };
            let Some(layout) = self.admit_layout(plan.procedure, declarations) else {
                return self.fresh_inventory(plans);
            };
            if let Some(carried) = &carried {
                // Verify: the carried layout is the one the store admits for this plan.
                reused += 1;
                if !Arc::ptr_eq(carried, &layout) && carried.declarations() != layout.declarations() {
                    verify_mismatches += 1;
                    if verify_mismatches <= 10 {
                        crate::daemon_eprintln!(
                            "native startup receipts verify: MISMATCH layout of procedure {:?} at {index}",
                            plan.procedure
                        );
                    }
                }
            }
            receipts.push(crate::startup_receipts::LayoutReceipt::new(plan, owner, &layout));
            rows.push((plan.procedure, layout));
        }
        drop(held);
        self.receipts.keep_layouts(receipts);
        self.layouts_carried.fetch_add(reused as u64, Ordering::Relaxed);
        crate::startup_receipts::note_layouts(plans.len(), reused, verify.then_some(verify_mismatches));
        let mut admitted = None;
        self.values
            .visit_explained(INVENTORY_KEY, &StaticInputs(Arc::from([])), &mut |owner| {
                if let Artifact::Inventory(receipt) = owner.as_ref() {
                    admitted = receipt.admit(&rows);
                }
                admitted.is_some()
            });
        if let Some(inventory) = admitted {
            self.inventory_hits.fetch_add(1, Ordering::Relaxed);
            return Ok(inventory);
        }
        let Some(receipt) = inventory_receipt::InventoryReceipt::capture(rows, plans) else {
            return self.fresh_inventory(plans);
        };
        let inventory = Arc::clone(receipt.storage().1);
        self.values.insert_fresh_with_owned(
            Arc::from(INVENTORY_KEY),
            Vec::new(),
            0,
            || Artifact::Inventory(receipt),
        );
        self.inventory_recomputed.fetch_add(1, Ordering::Relaxed);
        Ok(inventory)
    }
    fn fresh_inventory(
        &self,
        plans: &[&dm_tree::procedure_statics::StaticPlan],
    ) -> Result<Arc<dm_tree::procedure_statics::StaticInventory>, String> {
        let mut inventory = dm_tree::procedure_statics::StaticInventory::from_plans(
            plans.iter().map(|plan| (plan.procedure, *plan)),
        )?;
        inventory.certify(|procedure, declarations| self.admit_layout(procedure, declarations));
        self.inventory_recomputed.fetch_add(1, Ordering::Relaxed);
        Ok(Arc::new(inventory))
    }
    pub(crate) fn visit_storage(
        &self,
        visitor: impl FnMut(
            dm_session::ObservedArtifactStorageView<
                '_,
                Artifact,
                Query,
                Answer,
                Option<dm_ir::ReadDomain>,
            >,
        ),
    ) {
        self.values.visit_storage(visitor);
    }
    pub fn retention_census(&self) -> crate::heap_census::HeapCensusReport {
        let mut census = crate::heap_census::HeapCensus::new("startup_artifacts");
        crate::heap_census::startup_artifacts::inspect(&mut census, self);
        census.finish()
    }
}
