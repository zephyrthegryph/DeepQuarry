//! Compact procedure completion: discard rich IR on its producing worker.
use super::*;
use crate::debug_sources::DebugOrigins;
use dm_codegen_byond::lower_resolver::ResolverProc;

pub use super::procedure_artifact::ReusableProcedureArtifact;
pub use crate::modified_initializers::PreparedSeed as PreparedModifiedSeed;
/// Patch-eligibility facts of one contribution (see `crate::retained_output`).
#[derive(Clone)]
pub(crate) struct PreparedPatchRecord {
    pub record: super::procedure_artifact::patch::PatchRecord,
    pub effective: bool,
    pub required_types: Arc<[SymbolId]>,
    /// Anonymous modified-instance seeds feed shared descriptor tables.
    pub modified: bool,
}
impl PreparedPatchRecord {
    pub(crate) fn footprint(&self) -> super::procedure_artifact::patch::Footprint {
        let mut parts = self.record.footprint();
        let mut hash = xxhash_rust::xxh3::Xxh3::new();
        hash.update(&[u8::from(self.effective), u8::from(self.modified)]);
        hash.update(format!("{:?}", self.required_types).as_bytes());
        parts.push(("sidecars", hash.digest128()));
        parts
    }
}
pub struct PreparedContribution {
    identity: UnitIdentity,
    effective: bool,
    contribution: super::procedure_artifact::Contribution,
    required_types: Arc<[SymbolId]>,
    modified_seeds: Vec<PreparedModifiedSeed>,
    modified_recipes: Option<Arc<[crate::modified_initializers::SourceRecipe]>>,
    selected_facts: Option<Arc<dm_ir::SelectedReferences>>,
    /// The dependency-index id of the stored lowering record this unit's artifact is (`dep_index::record_id`: the full
    /// key and every read with its answer, so under one compiler it determines the artifact). Set when the record is
    /// written or the unit is admitted from it; `None` for a unit lowered and not stored. Its link source states a digest
    /// from it (`UnitLinkSource::stored_digest`), so a restored link session takes the unit as clean without its rows.
    record_id: Option<u128>,
}
impl PreparedContribution {
    /// Name the stored record this unit's artifact is (`record_id`).
    pub(crate) fn set_record_id(&mut self, record_id: Option<u128>) {
        self.record_id = record_id;
    }
    pub(crate) fn verification_equal(&self, other: &Self) -> bool {
        self.identity == other.identity
            && self.effective == other.effective
            && self.required_types == other.required_types
            && match (&self.modified_recipes, &other.modified_recipes) {
                (Some(a), Some(b)) => {
                    a.len() == b.len()
                        && a.iter().zip(b.iter()).all(|(a, b)| {
                            match (
                                dm_wire::encode(1, &a.disk_evidence()),
                                dm_wire::encode(1, &b.disk_evidence()),
                            ) {
                                (Ok(a), Ok(b)) => a == b,
                                _ => false,
                            }
                        })
                }
                (None, None) => self.modified_seeds.is_empty() && other.modified_seeds.is_empty(),
                _ => false,
            }
            && self.contribution.verification_equal(&other.contribution)
    }
    /// A kept unit whose body only moved (`lowering/symbolic_carry.rs`, `CertVerdict::Moved`): its origin takes the body's
    /// new place. False when the unit holds other absolute positions (modified-instance seeds and their
    /// recipes, selected references): it is completed again.
    pub(crate) fn rebase_origin(&mut self, body: &dm_tree::frontend::BodyOccurrence) -> bool {
        if !self.modified_seeds.is_empty()
            || self.modified_recipes.as_ref().is_some_and(|recipes| !recipes.is_empty())
            || self.selected_facts.is_some()
        {
            return false;
        }
        self.contribution.rebase_origin(body);
        true
    }
    pub(crate) fn patch_record(&self) -> PreparedPatchRecord {
        PreparedPatchRecord {
            record: self.contribution.patch_record(),
            effective: self.effective,
            required_types: Arc::clone(&self.required_types),
            modified: !self.modified_seeds.is_empty()
                || self
                    .modified_recipes
                    .as_ref()
                    .is_some_and(|recipes| !recipes.is_empty()),
        }
    }
    pub(crate) fn current_warnings(
        &self,
        symbols: &SymbolTable,
    ) -> Result<Vec<crate::initializer_policy::warnings::InitializerWarning>, String> {
        self.contribution.current_warnings(symbols)
    }
    pub(crate) fn current_source(&self) -> &dm_tree::frontend::SourceLocation {
        self.contribution.current_source()
    }

    pub(crate) fn selected_facts(&self) -> Option<&Arc<dm_ir::SelectedReferences>> {
        self.selected_facts.as_ref()
    }

    pub(crate) fn is_reusable(&self) -> bool {
        self.modified_recipes.is_some()
    }
    pub(crate) fn modified_recipes(&self) -> Option<&[crate::modified_initializers::SourceRecipe]> {
        self.modified_recipes.as_deref()
    }
    pub(crate) fn modified_recipes_owner(
        &self,
    ) -> Option<&Arc<[crate::modified_initializers::SourceRecipe]>> {
        self.modified_recipes.as_ref()
    }
    pub(crate) fn required_types_owner(&self) -> &Arc<[SymbolId]> {
        &self.required_types
    }
    #[cfg(test)]
    pub(crate) fn rebind(
        artifact: &Arc<ReusableProcedureArtifact>,
        frontend: &dm_tree::frontend::ColdFrontend,
        body: &dm_tree::frontend::BodyOccurrence,
        prepared: &crate::procedure_policy::PreparedUnit,
        debug: crate::debug_sources::DebugOrigins,
        required_types: &[SymbolId],
    ) -> Option<Self> {
        Self::rebind_with_modified(
            artifact,
            frontend,
            body,
            prepared,
            debug,
            Arc::from(required_types),
            Vec::new(),
            Some(Arc::from([])),
        )
    }
    pub(crate) fn rebind_with_modified(
        artifact: &Arc<ReusableProcedureArtifact>,
        frontend: &dm_tree::frontend::ColdFrontend,
        body: &dm_tree::frontend::BodyOccurrence,
        prepared: &crate::procedure_policy::PreparedUnit,
        debug: crate::debug_sources::DebugOrigins,
        required_types: Arc<[SymbolId]>,
        modified_seeds: Vec<PreparedModifiedSeed>,
        modified_recipes: Option<Arc<[crate::modified_initializers::SourceRecipe]>>,
    ) -> Option<Self> {
        Self::rebind_with_modified_current(
            artifact,
            frontend,
            body,
            prepared,
            debug,
            required_types,
            modified_seeds,
            modified_recipes,
            None,
        )
    }
    pub(crate) fn rebind_with_modified_current(
        artifact: &Arc<ReusableProcedureArtifact>,
        frontend: &dm_tree::frontend::ColdFrontend,
        body: &dm_tree::frontend::BodyOccurrence,
        prepared: &crate::procedure_policy::PreparedUnit,
        debug: impl Into<crate::debug_sources::FrozenDebugOrigins>,
        required_types: Arc<[SymbolId]>,
        modified_seeds: Vec<PreparedModifiedSeed>,
        modified_recipes: Option<Arc<[crate::modified_initializers::SourceRecipe]>>,
        current: Option<&crate::lowering::PreparedBody<'_>>,
    ) -> Option<Self> {
        let current = match current {
            Some(current) if current.authenticates_body(frontend, body) => current.source(),
            Some(_) => return None,
            None => crate::lowering::source_unit_identity(frontend, body).ok()?,
        };
        let identity = current.identity;
        prepared.require_production_abi().ok()?;
        if artifact.identity() != identity || !artifact.can_rebind(&prepared.abi) {
            return None;
        }
        let helpers = artifact.helper_origins(frontend, body, prepared)?;
        let effective = current.effective;
        Some(Self {
            identity,
            effective,
            contribution: super::procedure_artifact::Contribution::rebind(
                artifact,
                body.clone(),
                debug,
                prepared.abi.clone(),
                helpers,
            ),
            required_types,
            modified_seeds,
            modified_recipes,
            selected_facts: None,
            record_id: None,
        })
    }
    pub(crate) fn census(&self, census: &mut crate::heap_census::HeapCensus) {
        self.contribution.census(census);
        if let Some(facts) = &self.selected_facts {
            let size = std::mem::size_of::<dm_ir::SelectedReferences>();
            if census.exposed_buffer(
                "prepared_selections",
                Arc::as_ptr(facts) as usize,
                size,
                size,
            ) && census.vec_payload("prepared_selections", &facts.references)
            {
                for reference in &facts.references {
                    census.vec_payload("prepared_selections", &reference.path);
                }
            }
        }
        census.slice("prepared_type_requests", &self.required_types, true);
        if let Some(recipes) = &self.modified_recipes {
            if census.slice("prepared_modified_recipes", recipes, true) {
                for recipe in recipes.iter() {
                    recipe.retained_census(census);
                }
            }
        }
        census.vec_payload("prepared_modified_seeds", &self.modified_seeds);
        for seed in &self.modified_seeds {
            seed.census(census);
        }
    }

    /// The physical-sharing stage mutates only an exclusively owned artifact.
    pub(crate) fn can_share_code(&mut self) -> bool {
        self.contribution.can_share_code()
    }
    /// Retain the immutable payload without retaining source/debug provenance
    /// or any current output table assignment.
    pub(crate) fn share_code(&mut self, lease: &super::shared_procedure_code::Lease) {
        self.contribution.share_code(lease);
    }
    pub fn shared_artifact(&self) -> Arc<ReusableProcedureArtifact> {
        self.contribution.shared_artifact()
    }
    pub fn identity(&self) -> UnitIdentity {
        self.identity
    }
    pub fn effective(&self) -> bool {
        self.effective
    }
    pub fn required_types(&self) -> &[SymbolId] {
        &self.required_types
    }
    pub fn modified_seeds(&self) -> &[PreparedModifiedSeed] {
        &self.modified_seeds
    }
    pub fn take_modified_seeds(&mut self) -> Vec<PreparedModifiedSeed> {
        std::mem::take(&mut self.modified_seeds)
    }
}
fn sidecars(
    code: &ResolverProc,
    debug: &DebugOrigins,
    symbols: &SymbolTable,
    types: &mut Vec<SymbolId>,
    seeds: &mut Vec<PreparedModifiedSeed>,
) -> Result<(), IntegrationError> {
    crate::required_types::append_code_requests(code, types, symbols)
        .map_err(IntegrationError::InvalidInitializer)?;
    let mut instances = Vec::new();
    code.procedure.code.for_each_reference(|reference| {
        if matches!(reference, SymRef::Instance(_)) {
            instances.push(reference);
        }
    });
    let mut seen = std::collections::BTreeSet::new();
    for reference in instances {
        let Some(captured) = code.modified_instances.get(&reference) else {
            continue;
        };
        if !seen.insert(reference) {
            continue;
        }
        seeds.push(
            crate::modified_initializers::prepare_seed(reference, captured, debug)
                .map_err(IntegrationError::InvalidInitializer)?,
        );
    }
    Ok(())
}
pub fn prepare_contribution(
    mut unit: LoweredUnit,
    symbols: &SymbolTable,
    source_bindings: &dyn super::freezing::SourceLicenses,
    external: &ReferenceBindings,
    freeze_detail: bool,
) -> Result<PreparedContribution, IntegrationError> {
    let identity = unit.identity;
    let effective = unit.effective;
    let body_span = unit.origin.expanded_span;
    let mut required_types = Vec::new();
    let mut modified_seeds = Vec::new();
    sidecars(
        &unit.code,
        &unit.debug_origins,
        symbols,
        &mut required_types,
        &mut modified_seeds,
    )?;
    let mut modified_recipes: Option<Vec<_>> = modified_seeds
        .iter()
        .map(|seed| seed.source_recipe(body_span))
        .collect();
    for helper in &unit.source_helpers {
        let start = modified_seeds.len();
        sidecars(
            &helper.code,
            &helper.debug_origins,
            symbols,
            &mut required_types,
            &mut modified_seeds,
        )?;
        if let Some(recipes) = &mut modified_recipes {
            if let Some(helper_recipes) = modified_seeds[start..]
                .iter()
                .map(|seed| seed.helper_source_recipe(helper.argument))
                .collect::<Option<Vec<_>>>()
            {
                recipes.extend(helper_recipes);
            } else {
                modified_recipes = None;
            }
        }
    }
    let selected_facts = unit.selected_references.take();
    let contribution =
        parallel::freeze_unit(unit, symbols, source_bindings, external, freeze_detail)?;
    if required_types.capacity() > required_types.len() {
        required_types.shrink_to_fit();
    }
    if modified_seeds.capacity() > modified_seeds.len() {
        modified_seeds.shrink_to_fit();
    }
    Ok(PreparedContribution {
        identity,
        effective,
        contribution,
        required_types: required_types.into(),
        modified_seeds,
        modified_recipes: modified_recipes.map(Arc::from),
        selected_facts,
        record_id: None,
    })
}
/// Replay pre-frozen contributions in the same source order as ordinary lowering.
pub fn link_prepared_artifact_tables(
    contributions: Vec<PreparedContribution>,
    symbols: &SymbolTable,
    external: &ReferenceBindings,
    inventory: LinkInventory,
    initialization: Vec<crate::initialization_artifact::InitializationArtifact>,
) -> Result<FrozenBatch, IntegrationError> {
    link_prepared_execution(
        contributions.iter(),
        symbols,
        external,
        inventory,
        initialization,
        None,
        None,
        None,
        None,
        crate::cold::Backend::Compatibility,
    )
}
pub fn link_prepared_artifact_tables_on_executor(
    contributions: Vec<PreparedContribution>,
    symbols: &SymbolTable,
    external: &ReferenceBindings,
    inventory: LinkInventory,
    initialization: Vec<crate::initialization_artifact::InitializationArtifact>,
    executor: &dm_exec::BuildExecutor,
) -> Result<FrozenBatch, IntegrationError> {
    link_prepared_execution(
        contributions.iter(),
        symbols,
        external,
        inventory,
        initialization,
        Some(executor),
        None,
        None,
        None,
        crate::cold::Backend::Compatibility,
    )
}
#[allow(clippy::too_many_arguments)]
pub fn link_prepared_artifact_tables_on_executor_with_bindings(
    contributions: Vec<PreparedContribution>,
    symbols: &SymbolTable,
    external: &ReferenceBindings,
    inventory: LinkInventory,
    initialization: Vec<crate::initialization_artifact::InitializationArtifact>,
    executor: &dm_exec::BuildExecutor,
    bindings: Option<&dm_link::RetainedBindings>,
    strings: Option<&crate::class_projection::string_demands::CompositionStrings<'_>>,
) -> Result<FrozenBatch, IntegrationError> {
    link_prepared_execution(
        contributions.iter(),
        symbols,
        external,
        inventory,
        initialization,
        Some(executor),
        bindings,
        strings,
        None,
        crate::cold::Backend::Compatibility,
    )
}
/// As `link_prepared_artifact_tables_on_executor_with_bindings`, reading the completed units in place: cold compilation
/// keeps them for the next request (`lowering/symbolic_carry.rs`), so linking copies what it freezes instead of taking it.
#[allow(clippy::too_many_arguments)]
pub(crate) fn link_prepared_units_on_executor_with_bindings(
    units: &[crate::lowering::CompletedUnit<PreparedContribution>],
    symbols: &SymbolTable,
    external: &ReferenceBindings,
    inventory: LinkInventory,
    initialization: Vec<crate::initialization_artifact::InitializationArtifact>,
    executor: &dm_exec::BuildExecutor,
    bindings: Option<&dm_link::RetainedBindings>,
    strings: Option<&crate::class_projection::string_demands::CompositionStrings<'_>>,
    order: &mut Option<Arc<super::freezing::UnitOrder>>,
    backend: crate::cold::Backend,
) -> Result<FrozenBatch, IntegrationError> {
    link_prepared_execution(
        units.iter().map(|unit| &unit.value),
        symbols,
        external,
        inventory,
        initialization,
        Some(executor),
        bindings,
        strings,
        Some(order),
        backend,
    )
}
#[allow(clippy::too_many_arguments)]
fn link_prepared_execution<'c>(
    contributions: impl ExactSizeIterator<Item = &'c PreparedContribution> + Clone,
    symbols: &SymbolTable,
    external: &ReferenceBindings,
    inventory: LinkInventory,
    initialization: Vec<crate::initialization_artifact::InitializationArtifact>,
    executor: Option<&dm_exec::BuildExecutor>,
    bindings: Option<&dm_link::RetainedBindings>,
    strings: Option<&crate::class_projection::string_demands::CompositionStrings<'_>>,
    mut order: Option<&mut Option<Arc<super::freezing::UnitOrder>>>,
    backend: crate::cold::Backend,
) -> Result<FrozenBatch, IntegrationError> {
    let setup_timer = dm_profile::detail_timer("link.setup");
    let mut units = Vec::with_capacity(contributions.len());
    let mut helpers = Vec::new();
    let mut source_bindings = Vec::with_capacity(contributions.len() + 1024);
    for entry in inventory.entry_iter() {
        if let Key::Type(id) = entry.key {
            let path = symbols
                .text(id)
                .ok_or(IntegrationError::MissingSpelling(id))?;
            if SymbolId::of(path) != id {
                return Err(IntegrationError::MissingSpelling(id));
            }
            source_bindings.push(SymRef::Type(id));
        }
    }
    // The unit order (`freezing::UnitOrder`): held with the kept unit vector while every position names the same unit
    // (`completion.rs` proves it by position), so setup sorts neither the identities nor the licenses. Without a held one
    // (the first request, or a unit changed identity) the identities are sorted once to prove no unit repeats, and the
    // order is built for the next request. `DMB_LINK_VERIFY=1` sorts as well and compares.
    let link_verify = std::env::var_os("DMB_LINK_VERIFY").is_some_and(|value| value == "1");
    let unit_count = contributions.len();
    let sorted_identities = || {
        let mut identities: Vec<UnitIdentity> = contributions.clone().map(|unit| unit.identity).collect();
        identities.sort_unstable();
        match identities.windows(2).find(|pair| pair[0] == pair[1]) {
            Some(pair) => Err(IntegrationError::DuplicateUnit(pair[0])),
            None => Ok(()),
        }
    };
    let unit_licenses = || {
        contributions
            .clone()
            .filter(|unit| unit.effective)
            .map(|unit| unit_reference(unit.identity))
    };
    let held = order
        .as_mut()
        .and_then(|slot| slot.take())
        .filter(|held| held.units == unit_count);
    let kept = held.is_some();
    let unit_order = match held {
        Some(held) => {
            let all: Option<Vec<SymRef>> =
                link_verify.then(|| source_bindings.iter().copied().chain(unit_licenses()).collect());
            let now = held.with_types(source_bindings);
            if let Some(all) = all {
                let unique = sorted_identities().is_ok();
                let equal = now.verify(all);
                crate::daemon_eprintln!(
                    "native link verify: held unit order: {} units, licenses {}, identities {}{}",
                    unit_count,
                    if equal { "equal the sort" } else { "differ from the sort" },
                    if unique { "unique" } else { "repeat" },
                    if equal && unique { "" } else { " MISMATCH" }
                );
            }
            now
        }
        None => {
            sorted_identities()?;
            Arc::new(super::freezing::UnitOrder::build(source_bindings, unit_licenses().collect(), unit_count))
        }
    };
    let source_bindings = unit_order.licenses();
    if let Some(slot) = order {
        *slot = Some(unit_order);
    }
    dm_profile::detail_note(format_args!(
        "detail link.setup order: units {}, {} licenses",
        if kept { "held with the kept units (no sort)" } else { "sorted" },
        source_bindings.len()
    ));
    drop(setup_timer);
    let replay_timer = dm_profile::detail_timer("link.replay_contributions");
    let mut spellings = super::link_sources::Spellings::default();
    let mut sources = Vec::with_capacity(contributions.len() + initialization.len() + 1);
    // A unit whose source would add the rows its previous one added hands that one back, so the session passes it by
    // position (`link_sources::PreviousOrder`).
    let previous = super::link_sources::PreviousOrder::of(bindings);
    // A position's held source and frozen copy depend on that position alone: they are found in parallel, then the
    // sources not held are built in roster order (they share the spelling table).
    let positions: Vec<&PreparedContribution> = contributions.collect();
    let replayed: Vec<_> = {
        use rayon::prelude::*;
        positions
            .par_iter()
            .enumerate()
            .map(|(position, prepared)| {
                let key = unit_key(prepared.identity);
                let id = dm_link::session::ContributorId::Keyed(key);
                let declared = match strings.and_then(|strings| strings.declarations) {
                    Some(declarations) => declarations.get(&key).copied(),
                    None => Some(true),
                };
                let held = previous.at(position, id, |held| prepared.contribution.adds_rows_of(held.as_ref(), declared));
                let (mut unit, mut own_helpers) = (Vec::with_capacity(1), Vec::new());
                prepared.contribution.frozen_copy(&mut unit, &mut own_helpers);
                (id, declared, held, unit, own_helpers)
            })
            .collect()
    };
    let mut reused = 0usize;
    for ((id, declared, held, unit, own_helpers), prepared) in replayed.into_iter().zip(&positions) {
        let source = match held {
            Some(held) => {
                reused += 1;
                held
            }
            None => prepared.contribution.link_source(symbols, &mut spellings, declared, prepared.record_id),
        };
        sources.push(dm_link::session::Contributor { id, source });
        units.extend(unit);
        helpers.extend(own_helpers);
    }
    dm_profile::detail_note(format_args!(
        "detail link.replay_contributions reused: {reused} of {} unit sources",
        sources.len()
    ));
    drop(replay_timer);
    drop(previous);
    let freeze_detail =
        std::env::var_os("DMB_PROFILE_FREEZE_DETAIL").is_some_and(|value| value == "1");
    finish_frozen_inventory(
        FrozenInventory {
            inventory,
            sources,
            spellings,
            units,
            helpers,
            source_bindings,
        },
        symbols,
        external,
        initialization,
        freeze_detail,
        executor,
        bindings,
        strings,
        backend,
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn shared_contributions_match_fresh_production_order_and_independent_content() {
        struct Source;
        impl dm_preprocess::SourceProvider for Source {
            fn read(&self, _: &std::path::Path) -> Result<String, String> {
                Ok(
                    "/proc/first()\n    return \"first\"\n/proc/second()\n    return \"second\"\n"
                        .into(),
                )
            }
        }
        struct Policy;
        impl crate::lowering::AbiPolicy for Policy {
            fn inputs(
                &self,
                _: UnitIdentity,
                _: &dm_ir::ProcedureMetadata,
                _: &SymbolTable,
                _: &dm_tree::frontend::SourceLocation,
            ) -> Result<dm_codegen_byond::ProcedureInputs, String> {
                Ok(Default::default())
            }
        }
        let frontend = dm_tree::frontend::build(
            std::path::Path::new("project.dme"),
            &Source,
            &Default::default(),
            1,
        )
        .unwrap();
        let tree = frontend.snapshot.tree.as_ref();
        let batch = crate::lowering::lower_frontend(&frontend, tree, &Policy, Default::default());
        assert!(batch.diagnostics.is_empty());
        let expected_content: std::collections::BTreeMap<_, _> = batch
            .units
            .iter()
            .map(|unit| {
                let frozen =
                    dm_codegen_byond::encoder::freeze_proc(&unit.code.procedure.code).unwrap();
                let mut bytes = b"dm-frozen-procedure-v2\0".to_vec();
                match &unit.abi {
                    None => bytes.push(0),
                    Some(abi) => {
                        bytes.push(1);
                        let data = abi.canonical_bytes();
                        bytes.extend_from_slice(&(data.len() as u64).to_le_bytes());
                        bytes.extend_from_slice(&data);
                    }
                }
                for data in [
                    frozen.code().canonical_bytes(),
                    unit.metadata.canonical_bytes(),
                ] {
                    bytes.extend_from_slice(&(data.len() as u64).to_le_bytes());
                    bytes.extend_from_slice(&data);
                }
                let procedure = &unit.code.procedure;
                bytes.extend_from_slice(&procedure.local_count.to_le_bytes());
                for names in [&procedure.local_names, &procedure.argument_names] {
                    bytes.extend_from_slice(&(names.len() as u64).to_le_bytes());
                    for name in names {
                        bytes.extend_from_slice(&(name.len() as u64).to_le_bytes());
                        bytes.extend_from_slice(name.as_bytes());
                    }
                }
                for values in [
                    &procedure.argument_type_flags,
                    &procedure.argument_value_sources,
                ] {
                    bytes.extend_from_slice(&(values.len() as u64).to_le_bytes());
                    for value in values {
                        bytes.extend_from_slice(&value.to_le_bytes());
                    }
                }
                (unit_key(unit.identity), bytes)
            })
            .collect();
        let external = ReferenceBindings::default();
        let fresh = link_test_batch(
            crate::lowering::LoweringBatch {
                units: batch.units.clone(),
                diagnostics: Vec::new(),
            },
            tree.symbols(),
            &external,
            LinkInventory::default(),
        )
        .unwrap();
        let bindings: std::collections::BTreeSet<SymRef> = batch
            .units
            .iter()
            .filter(|unit| unit.effective)
            .map(|unit| unit_reference(unit.identity))
            .collect();
        let prepared: Vec<PreparedContribution> = batch
            .units
            .into_iter()
            .map(|unit| {
                prepare_contribution(unit, tree.symbols(), &bindings, &external, false).unwrap()
            })
            .collect();
        // Retaining the reusable owner exercises the shared-payload emission
        // path; current provenance is still supplied by each completion.
        let retained: Vec<_> = prepared
            .iter()
            .map(PreparedContribution::shared_artifact)
            .collect();
        let early = link_prepared_artifact_tables(
            prepared,
            tree.symbols(),
            &external,
            LinkInventory::default(),
            Vec::new(),
        )
        .unwrap();
        assert_eq!(fresh.tables.assignments(), early.tables.assignments());
        for (key, bytes) in expected_content {
            assert_eq!(early.tables.content(key), Some(bytes.as_slice()));
        }

        assert_eq!(fresh.units.len(), early.units.len());
        assert_eq!(retained.len(), fresh.units.len());
        for (index, artifact) in retained.iter().enumerate() {
            assert_eq!(artifact.identity(), early.units[index].lowered.identity);
            assert!(Arc::ptr_eq(
                &artifact.code().shared_code(),
                &early.units[index].frozen.shared_code()
            ));
            assert_eq!(
                fresh.units[index].lowered.debug_origins,
                early.units[index].lowered.debug_origins
            );
            assert_eq!(
                fresh.units[index].lowered.identity,
                early.units[index].lowered.identity
            );
            assert_eq!(
                fresh.link_unit(index, &SourceBindings::default()).unwrap(),
                early.link_unit(index, &SourceBindings::default()).unwrap()
            );
        }
    }
}

/// Stable-numbering append (doc/structural_change_set.md, addendum): freeze
/// one new contribution on its own and return its unit with the link entries
/// it contributes, for append-only extension of the retained link tables.
/// Declines contributions that need whole-program state (helpers, modified
/// instances, required types, shared-slot aliases).
pub(crate) fn freeze_appended(
    prepared: PreparedContribution,
    symbols: &SymbolTable,
) -> Result<(FrozenUnit, Vec<(Key, dm_link::EntryContent)>), String> {
    freeze_unit(prepared, symbols, false)
}

/// The unit of an existing contribution whose link inventory (entry key, slot aliases) is equal to the retained one, for
/// re-emitting its frame: the slots it aliases and the types it requires (the footprint's inventory and sidecar parts are equal) are numbered already, so they are not whole-program state here.
pub(crate) fn freeze_existing(
    prepared: PreparedContribution,
    symbols: &SymbolTable,
) -> Result<FrozenUnit, String> {
    freeze_unit(prepared, symbols, true).map(|(unit, _)| unit)
}

fn freeze_unit(
    prepared: PreparedContribution,
    symbols: &SymbolTable,
    existing: bool,
) -> Result<(FrozenUnit, Vec<(Key, dm_link::EntryContent)>), String> {
    if !prepared.modified_seeds.is_empty()
        || prepared.modified_recipes.as_ref().is_some_and(|recipes| !recipes.is_empty())
    {
        return Err("appended procedure has modified instances".into());
    }
    if !existing && !prepared.required_types.is_empty() {
        return Err("appended procedure requires types".into());
    }
    let mut inventory = LinkInventory::default();
    let mut strings = StringInventory::new(&inventory);
    let mut units = Vec::new();
    let mut helpers = Vec::new();
    prepared
        .contribution
        .replay(&mut inventory, &mut strings, symbols, &mut units, &mut helpers);
    drop(strings);
    if !helpers.is_empty() {
        return Err("appended procedure has argument-source helpers".into());
    }
    if !existing && inventory.slot_iter().next().is_some() {
        return Err("appended procedure aliases a shared slot".into());
    }
    if inventory.string_registration.is_some() {
        return Err("appended procedure registers source strings".into());
    }
    let unit = units.pop().ok_or("appended contribution produced no unit")?;
    if !units.is_empty() {
        return Err("appended contribution produced several units".into());
    }
    let entries = inventory
        .entry_iter()
        .map(|entry| (entry.key, entry.content))
        .collect();
    Ok((unit, entries))
}
