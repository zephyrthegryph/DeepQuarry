//! Current declaration modifier admission, independent of value evaluation.
use super::*;
use dm_ir::{ResolveQuery, Resolver};
use std::sync::atomic::{AtomicU64, Ordering};

fn header_domain(
    write: &InitializerWrite,
    symbols: &SymbolTable,
) -> Result<Option<HeaderDomain>, String> {
    if write.declaration_flags.is_some() {
        return Ok(None);
    }
    if crate::savefile_projection::is_header_target(&write.target, symbols) {
        return Ok(Some(HeaderDomain::Savefile));
    }
    if crate::world_projection::is_header_target(&write.target, symbols) {
        return Ok(Some(HeaderDomain::World));
    }
    if let InitializerTarget::Instance {
        declaring_owner,
        name,
        ..
    } = write.target
    {
        let name = symbols
            .text(name)
            .ok_or("client property spelling unavailable")?;
        if declaring_owner == SymbolId::of("/client")
            && crate::client_projection::is_header_field(name)
        {
            return Ok(Some(HeaderDomain::Client));
        }
    }
    Ok(None)
}
fn capture(
    write: &InitializerWrite,
    symbols: &SymbolTable,
    evaluator: &dyn CapturedInitializerEvaluator,
    ordinal: usize,
) -> Result<ModifierFact, String> {
    if let Some(domain) = header_domain(write, symbols)? {
        return Ok(ModifierFact::Header(domain));
    }
    let knowledge = evaluator.binding_knowledge(write)?.ok_or_else(|| {
        let (owner, name) = match write.target {
            InitializerTarget::Instance {
                declaring_owner,
                name,
                ..
            } => (declaring_owner, name),
            InitializerTarget::Shared { owner, name, .. } => (owner, name),
            InitializerTarget::ProcedureStatic(identity) => {
                (identity.procedure.owner, identity.name)
            }
        };
        format!(
            "opaque initializer declaration modifiers: {}::{} (write {ordinal})",
            symbols.text(owner).unwrap_or("<unknown owner>"),
            symbols.text(name).unwrap_or("<unknown variable>")
        )
    })?;
    let flags = match knowledge {
        BindingKnowledge::Modifiers(flags) => flags,
        BindingKnowledge::MutableInstance {
            owner,
            name,
            receipt,
        } => {
            if write.declaration_flags.is_some()
                || receipt == 0
                || !matches!(write.target, InitializerTarget::Instance { declaring_owner, name: target_name, .. }
                            if owner == declaring_owner && name == target_name)
            {
                return Err("mutable instance knowledge disagrees with target".into());
            }
            return Ok(ModifierFact::MutableInstance);
        }
    };
    if write
        .declaration_flags
        .is_some_and(|source| source != flags)
    {
        return Err("captured initializer modifiers disagree with source facts".into());
    }
    if flags & !15 != 0 {
        return Err("unknown initializer modifiers".into());
    }
    Ok(ModifierFact::Known(flags))
}

pub(super) fn modifier_facts(
    writes: &[InitializerWrite],
    symbols: &SymbolTable,
    evaluator: &dyn CapturedInitializerEvaluator,
) -> Result<Vec<ModifierFact>, ClassificationError> {
    modifier_facts_indexed(writes.iter(), symbols, evaluator, None)
}
pub(super) fn modifier_facts_indexed<'a>(
    writes: impl ExactSizeIterator<Item = &'a InitializerWrite>,
    symbols: &SymbolTable,
    evaluator: &dyn CapturedInitializerEvaluator,
    ordinals: Option<&[usize]>,
) -> Result<Vec<ModifierFact>, ClassificationError> {
    collect(writes, ordinals, |write, ordinal| {
        capture(write, symbols, evaluator, ordinal)
    })
}
fn collect<'a>(
    writes: impl ExactSizeIterator<Item = &'a InitializerWrite>,
    ordinals: Option<&[usize]>,
    mut produce: impl FnMut(&InitializerWrite, usize) -> Result<ModifierFact, String>,
) -> Result<Vec<ModifierFact>, ClassificationError> {
    let mut facts = Vec::with_capacity(writes.len());
    let mut issues = Vec::new();
    for (local, write) in writes.enumerate() {
        let ordinal = ordinals.map_or(local, |ordinals| ordinals[local]);
        match produce(write, ordinal) {
            Ok(fact) => facts.push(fact),
            Err(reason) => issues.push(ClassificationIssue {
                kind: ClassificationIssueKind::Unsupported,
                source_ordinal: ordinal,
                reason,
            }),
        }
    }
    if issues.is_empty() {
        Ok(facts)
    } else {
        Err(ClassificationError { issues })
    }
}

pub(super) struct ModifierArtifacts {
    values: crate::initializer_lowering::receipts::publication_store::Store<
        ModifierArtifact,
        dm_ir::ResolveQuery,
        dm_ir::ResolvedMeaning,
        dm_ir::ReadDomain,
    >,
    pub(super) hits: AtomicU64,
    pub(super) recomputed: AtomicU64,
}
pub(crate) struct ModifierArtifact {
    pub(crate) input: Arc<InitializerWrite>,
    fact: ModifierFact,
}
pub(super) struct ModifierKey {
    bytes: Arc<[u8]>,
    pub(super) input: Arc<InitializerWrite>,
    admitted: std::sync::OnceLock<Arc<InitializerWrite>>,
}
impl ModifierKey {
    pub(super) fn shared_input(&self) -> &Arc<InitializerWrite> {
        self.admitted.get().unwrap_or(&self.input)
    }
}
impl Default for ModifierArtifacts {
    fn default() -> Self {
        Self {
            values:
                crate::initializer_lowering::receipts::publication_store::Store::shared_current_revision("initializer.modifiers"),
            hits: AtomicU64::new(0),
            recomputed: AtomicU64::new(0),
        }
    }
}
impl ModifierArtifacts {
    pub(crate) fn compact_for_pressure(&self, bytes: usize) -> dm_session::PressurePrune {
        self.values.prune_for_pressure_shared(
            bytes,
            crate::heap_census::initializer_artifacts::compact_modifier_allocations,
        )
    }
    pub(super) fn for_request(&self, publishable: bool) -> Self {
        Self {
            values: self.values.for_request(publishable),
            hits: AtomicU64::new(0),
            recomputed: AtomicU64::new(0),
        }
    }
    pub(super) fn publish_successful(&self) -> bool {
        self.values.publish_successful()
    }

    pub(super) fn visit_storage(
        &self,
        visitor: impl FnMut(dm_session::ArtifactStorageView<'_, ModifierArtifact>),
    ) {
        self.values.visit_storage(visitor);
    }

    pub(super) fn with_limit(bytes: usize) -> Self {
        Self {
            values: crate::initializer_lowering::receipts::publication_store::Store::with_limit(
                bytes,
            ),
            hits: AtomicU64::new(0),
            recomputed: AtomicU64::new(0),
        }
    }
    pub(super) fn retain_current<'a>(&self, keys: impl IntoIterator<Item = &'a [u8]>) {
        self.values.retain_current_keys(keys);
    }
    pub(super) fn retain_keys(&self, keys: &[Vec<u8>]) {
        self.values
            .retain_current_keys(keys.iter().map(Vec::as_slice));
    }
}
struct Host<'a>(&'a dyn Resolver);
impl Resolver for Host<'_> {
    fn resolve_with_canonical(&self, query: ResolveQuery) -> dm_ir::CanonicalResolvedAnswer {
        self.0.resolve_with_canonical(query)
    }
    fn transparent_receipt_observer(&self) -> Option<dm_ir::TransparentReceiptObserver<'_>> {
        self.0.transparent_receipt_observer()
    }
    fn observes_reads(&self) -> bool {
        self.0.observes_reads()
    }
    fn resolve(&self, q: ResolveQuery) -> dm_ir::ResolvedMeaning {
        self.0.resolve(q)
    }
    fn answer_world(&self) -> Option<u128> {
        self.0.answer_world()
    }
}
/// The digest of the parts every modifier key of one classification shares (version tag, both policies, the resource
/// context and the engine); see `classification::artifact::key`. None when the factory records no policy.
pub(super) fn modifier_context(factory: ParallelEvaluator<'_>, reuse: InitializerReuse<'_>) -> Option<u128> {
    let policy = factory.factory.recording_policy_identity()?;
    let mut context = b"dmbc-modifier-fact-v3-context-digest\0".to_vec();
    context.extend_from_slice(&reuse.policy.to_le_bytes());
    context.extend_from_slice(&policy.to_le_bytes());
    match reuse.resource_search_context {
        Some(value) => {
            context.push(1);
            context.extend_from_slice(&value.to_le_bytes());
        }
        None => context.push(0),
    }
    match factory.engine {
        Some(engine) => {
            context.push(1);
            context.extend_from_slice(&engine.identity().to_le_bytes());
        }
        None => context.push(0),
    }
    Some(xxhash_rust::xxh3::xxh3_128(&context))
}
/// A write's modifier key: the context digest, its locator and how many earlier writes share that locator. It is also
/// the write's key in the classification rows (`classification::keyed_rows`).
pub(super) fn modifier_key_bytes(context: u128, locator: &[u8], duplicate: u32) -> Vec<u8> {
    let mut key = Vec::with_capacity(21 + locator.len());
    key.push(3);
    key.extend_from_slice(&context.to_le_bytes());
    // The existing certified evaluator may inspect any write field. Full exact
    // inputs avoid inventing a weaker modifier-only policy contract.
    key.extend_from_slice(locator);
    key.extend_from_slice(&duplicate.to_le_bytes());
    key
}
/// Every write's modifier key in source order, outside a classification (the keys a classification computes per owner
/// with its rows).
#[cfg(test)]
pub(super) fn keys(
    writes: &[InitializerWrite],
    factory: ParallelEvaluator<'_>,
    reuse: InitializerReuse<'_>,
) -> Option<Vec<ModifierKey>> {
    let context = modifier_context(factory, reuse)?;
    let mut duplicates = std::collections::HashMap::<Vec<u8>, u32>::new();
    let keys: Vec<_> = writes
        .iter()
        .map(|write| {
            let locator = crate::initializer_lowering::receipts::fragment_locator(write);
            let duplicate = duplicates.entry(locator.clone()).or_default();
            let bytes = modifier_key_bytes(context, &locator, *duplicate);
            *duplicate += 1;
            let row = classification::token_roster::preparation::shared_locator(bytes, write);
            ModifierKey::new(row.bytes, row.input)
        })
        .collect();
    reuse
        .store
        .modifiers
        .values
        .retain_current_keys(keys.iter().map(|key| key.bytes.as_ref()));
    Some(keys)
}
impl ModifierKey {
    pub(super) fn new(bytes: Arc<[u8]>, input: Arc<InitializerWrite>) -> Self {
        Self {
            bytes,
            input,
            admitted: Default::default(),
        }
    }
    pub(super) fn bytes(&self) -> &Arc<[u8]> {
        &self.bytes
    }
}
/// A modifier fact as its store holds it, with the receipt it was admitted by: the classification rows keep both by
/// key and prove the receipt again instead of visiting the store.
#[derive(Clone)]
pub(crate) struct ModifierPart {
    pub(crate) value: Arc<ModifierArtifact>,
    pub(crate) receipt: super::current_admission::ResolverReceipt,
}
impl ModifierArtifact {
    pub(super) fn fact(&self) -> ModifierFact {
        self.fact
    }
}
impl ModifierArtifacts {
    pub(super) fn carry_published_claims(&self) -> Option<usize> {
        self.values.carry_published_claims()
    }
    pub(super) fn release_claim(&self, key: &[u8], value: &Arc<ModifierArtifact>) -> bool {
        self.values.release_claim(key, value)
    }
}
pub(super) fn modifier_facts_reused<'a>(
    writes: impl ExactSizeIterator<Item = &'a InitializerWrite>,
    symbols: &SymbolTable,
    evaluator: &dyn CapturedInitializerEvaluator,
    ordinals: &[usize],
    factory: ParallelEvaluator<'_>,
    reuse: InitializerReuse<'_>,
    keys: &[ModifierKey],
) -> Result<Vec<ModifierFact>, ClassificationError> {
    modifier_facts_reused_in(
        writes, symbols, evaluator, ordinals, factory, reuse, keys, None,
    )
}
#[allow(clippy::too_many_arguments)]
pub(super) fn modifier_facts_reused_in<'a>(
    writes: impl ExactSizeIterator<Item = &'a InitializerWrite>,
    symbols: &SymbolTable,
    evaluator: &dyn CapturedInitializerEvaluator,
    ordinals: &[usize],
    factory: ParallelEvaluator<'_>,
    reuse: InitializerReuse<'_>,
    keys: &[ModifierKey],
    admission: Option<&super::current_admission::Admission<'_, '_>>,
) -> Result<Vec<ModifierFact>, ClassificationError> {
    collect(writes, Some(ordinals), |write, ordinal| {
        modifier_fact_one(
            write,
            symbols,
            evaluator,
            ordinal,
            factory,
            reuse,
            &keys[ordinal],
            admission,
        )
        .map(|(fact, _)| fact)
    })
}
/// One write's modifier fact through its store: the stored fact when its receipt holds, else captured by the recording
/// evaluator and stored. Returns the stored part (value and receipt) when the store holds the fact.
#[allow(clippy::too_many_arguments)]
pub(super) fn modifier_fact_one(
    write: &InitializerWrite,
    symbols: &SymbolTable,
    evaluator: &dyn CapturedInitializerEvaluator,
    ordinal: usize,
    factory: ParallelEvaluator<'_>,
    reuse: InitializerReuse<'_>,
    key: &ModifierKey,
    admission: Option<&super::current_admission::Admission<'_, '_>>,
) -> Result<(ModifierFact, Option<ModifierPart>), String> {
    static ITEM: dm_profile::Accumulator = dm_profile::Accumulator::new("init.modifier.item");
    static VISIT: dm_profile::Accumulator = dm_profile::Accumulator::new("init.modifier.visit");
    static INPUT: dm_profile::Accumulator = dm_profile::Accumulator::new("init.modifier.input_eq");
    let host = Host(reuse.resolver);
    let _item = ITEM.time();
    let input_timer = INPUT.time();
    if key.input.as_ref() != write {
        return capture(write, symbols, evaluator, ordinal).map(|fact| (fact, None));
    }
    drop(input_timer);
    let visit_timer = VISIT.time();
    let mut accept = |value: &Arc<ModifierArtifact>| value.input.as_ref() == write;
    let visited = match admission {
        Some(admission) => super::current_admission::visit_receipted(
            &reuse.store.modifiers.values,
            &key.bytes,
            admission,
            &mut accept,
        )
        .map(|(value, receipt)| (value, Some(receipt))),
        None => super::current_admission::visit(
            &reuse.store.modifiers.values,
            &key.bytes,
            &host,
            None,
            &mut accept,
        )
        .0
        .map(|value| (value, None)),
    };
    drop(visit_timer);
    if let Some((value, receipt)) = visited {
        let _ = key.admitted.set(Arc::clone(&value.input));
        reuse.store.modifiers.hits.fetch_add(1, Ordering::Relaxed);
        let fact = value.fact;
        return Ok((fact, receipt.map(|receipt| ModifierPart { value, receipt })));
    }
    let recording = crate::lowering_memo::RecordingResolver::new(&host);
    let mut result = None;
    let captured =
        factory
            .factory
            .with_recording_evaluator(factory.engine, &recording, &mut |worker| {
                assert!(result.is_none(), "modifier recording factory invoked twice");
                result = Some(capture(write, symbols, worker, ordinal));
            });
    let fact = if captured {
        result.ok_or("modifier recording factory omitted operation")??
    } else {
        capture(write, symbols, evaluator, ordinal)?
    };
    reuse
        .store
        .modifiers
        .recomputed
        .fetch_add(1, Ordering::Relaxed);
    let mut part = None;
    if captured {
        let _ = key.admitted.set(Arc::clone(&key.input));
        let reads = recording.reads();
        if let Some(weight) =
            crate::heap_census::resident_modifier_weight(&key.input, &key.bytes, &reads)
        {
            let receipt: dm_session::Receipt<_, _, _> = reads.into();
            let noted = receipt.clone();
            let stored = reuse.store.modifiers.values.insert_current_qualified_with(
                key.bytes.clone(),
                receipt,
                weight,
                || ModifierArtifact {
                    input: Arc::clone(&key.input),
                    fact,
                },
            );
            // Held clean in the answer reader index from now: the next request does not prove it read by read.
            if let Some(admission) = admission.filter(|_| stored.is_some()) {
                admission.note_recorded(&noted);
            }
            part = stored.map(|value| ModifierPart {
                value,
                receipt: noted,
            });
        }
    }
    Ok((fact, part))
}

#[cfg(test)]
#[path = "modifier_facts_tests.rs"]
mod tests;
