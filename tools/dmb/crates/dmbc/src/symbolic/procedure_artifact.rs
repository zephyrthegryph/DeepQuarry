//! Reusable immutable symbolic ownership and current-generation provenance.
//! Table assignments and CurrentImage certificates are always issued later.
use super::parallel::BoundContribution;
use super::*;
pub(crate) mod disk;
pub(super) mod retained_abi;
pub(crate) mod patch;
use retained_abi::RetainedAbi;
#[path = "retained_census.rs"]
mod retained_census;

/// Immutable procedure payload, independent of source positions and link tables.
/// Its private constructor is reached only through the existing checked freezer.
pub struct ReusableProcedureArtifact {
    warnings: Arc<[dm_codegen_byond::ProcedureWarning]>,
    identity: UnitIdentity,
    frozen: Arc<FrozenProc>,
    metadata_recipe: Arc<crate::composition::ProcedureMetadataRecipe>,
    image_owner: Arc<latest_image::LatestImage>,
    features: BytecodeFeatures,
    frame: Arc<FrozenFrame>,
    abi: Option<Arc<RetainedAbi>>,
    inventory: Arc<dm_link::InventoryContribution>,
    instances: Vec<(SymbolId, SymbolId)>,
    helpers: Vec<HelperArtifact>,
}
struct HelperArtifact {
    warnings: Arc<[dm_codegen_byond::ProcedureWarning]>,
    argument: u32,
    frozen: Arc<FrozenProc>,
    image_owner: Arc<latest_image::LatestImage>,
    features: BytecodeFeatures,
    local_names: Arc<Vec<String>>,
    inventory: Arc<dm_link::InventoryContribution>,
    instances: Vec<(SymbolId, SymbolId)>,
}
/// Current source occurrence, kept outside the reusable payload. Fields remain
/// private; this is not a caller-supplied proof of a different source revision.
struct ProcedureRevisionBinding {
    origin: dm_tree::frontend::BodyOccurrence,
    debug: crate::debug_sources::FrozenDebugOrigins,
    helpers: Vec<crate::debug_sources::FrozenDebugOrigins>,
    abi: Option<Arc<crate::procedure_policy::PreparedAbi>>,
}
pub(super) struct Contribution {
    artifact: Arc<ReusableProcedureArtifact>,
    binding: ProcedureRevisionBinding,
}
impl Contribution {
    pub(super) fn current_warnings(
        &self,
        symbols: &SymbolTable,
    ) -> Result<Vec<crate::initializer_policy::warnings::InitializerWarning>, String> {
        let mut warnings = crate::procedure_warnings::bind(
            &self.artifact.warnings,
            &self.binding.debug,
            symbols,
            &self.artifact.frame.local_names,
        )?;
        if self.artifact.helpers.len() != self.binding.helpers.len() {
            return Err("procedure helper warning bindings incomplete".into());
        }
        for (helper, origins) in self.artifact.helpers.iter().zip(&self.binding.helpers) {
            warnings.extend(crate::procedure_warnings::bind(
                &helper.warnings,
                origins,
                symbols,
                &helper.local_names,
            )?);
        }
        Ok(warnings)
    }
    pub(super) fn current_source(&self) -> &dm_tree::frontend::SourceLocation {
        &self.binding.origin.source
    }
    /// The body moved (same text, same source place; its expanded span, declaration occurrence or member id shifted by an
    /// earlier edit): the origin is the one value of the contribution that names those positions.
    pub(super) fn rebase_origin(&mut self, body: &dm_tree::frontend::BodyOccurrence) {
        self.binding.origin = body.clone();
    }

}
impl ReusableProcedureArtifact {
    pub(crate) fn code_owner_keys(&self) -> Vec<Vec<u8>> {
        let mut keys = vec![super::shared_procedure_code::key(self.identity, None)];
        keys.extend(
            self.helpers.iter().map(|helper| {
                super::shared_procedure_code::key(self.identity, Some(helper.argument))
            }),
        );
        keys
    }
    pub(crate) fn release_bound_images(&self) -> usize {
        self.helpers.iter().fold(
            self.image_owner
                .release_bound_images()
                .saturating_add(self.metadata_recipe.release_numeric_caches()),
            |released, helper| released.saturating_add(helper.image_owner.release_bound_images()),
        )
    }
    #[cfg(test)]
    pub(super) fn inventory_owner(&self) -> &Arc<dm_link::InventoryContribution> {
        &self.inventory
    }
    pub fn identity(&self) -> UnitIdentity {
        self.identity
    }
    pub fn code(&self) -> &FrozenProc {
        &self.frozen
    }
    pub(super) fn can_rebind(
        &self,
        abi: &Option<Arc<crate::procedure_policy::PreparedAbi>>,
    ) -> bool {
        match (&self.abi, abi) {
            (Some(old), Some(current)) => {
                old.layout == current.layout
                    && old.argument_sources == current.argument_sources
                    && self.helpers.len() == current.source_helpers.len()
                    && self
                        .helpers
                        .iter()
                        .zip(&current.source_helpers)
                        .all(|(stored, issued)| stored.argument as usize == issued.argument)
            }
            (None, None) => self.helpers.is_empty(),
            _ => false,
        }
    }
    pub(super) fn helper_origins(
        &self,
        frontend: &dm_tree::frontend::ColdFrontend,
        body: &dm_tree::frontend::BodyOccurrence,
        prepared: &crate::procedure_policy::PreparedUnit,
    ) -> Option<Vec<crate::debug_sources::FrozenDebugOrigins>> {
        if self.helpers.is_empty() {
            return Some(Vec::new());
        }
        let parsed = frontend.compact_body(body).ok()?;
        let member = frontend.snapshot.tree.member(body.member)?;
        let metadata = member.metadata.procedure.as_ref()?;
        let abi = prepared.abi.as_ref()?;
        let context = crate::argument_sources::HelperInputs {
            frontend,
            parsed: parsed.into(),
            metadata,
            owner: self.identity,
            inputs: &prepared.inputs,
            helpers: &abi.source_helpers,
            symbols: frontend.snapshot.tree.symbols(),
        };
        self.helpers
            .iter()
            .map(|helper| {
                crate::argument_sources::current_helper_origins(
                    &context,
                    helper.argument,
                    helper.frozen.referenced_argument_prefix(),
                )
                .ok()
                .map(Into::into)
            })
            .collect()
    }
}
impl Clone for HelperArtifact {
    fn clone(&self) -> Self {
        Self {
            argument: self.argument,
            warnings: Arc::clone(&self.warnings),
            frozen: self.frozen.clone(),
            image_owner: Arc::clone(&self.image_owner),
            features: self.features,
            local_names: self.local_names.clone(),
            inventory: self.inventory.clone(),
            instances: self.instances.clone(),
        }
    }
}
impl Clone for ReusableProcedureArtifact {
    fn clone(&self) -> Self {
        Self {
            identity: self.identity,
            warnings: Arc::clone(&self.warnings),
            frozen: self.frozen.clone(),
            metadata_recipe: Arc::clone(&self.metadata_recipe),
            image_owner: Arc::clone(&self.image_owner),
            features: self.features,
            frame: Arc::clone(&self.frame),
            instances: self.instances.clone(),
            abi: self.abi.clone(),
            inventory: self.inventory.clone(),
            helpers: self.helpers.clone(),
        }
    }
}
impl Contribution {
    pub(super) fn rebind(
        artifact: &Arc<ReusableProcedureArtifact>,
        origin: dm_tree::frontend::BodyOccurrence,
        debug: impl Into<crate::debug_sources::FrozenDebugOrigins>,
        abi: Option<Arc<crate::procedure_policy::PreparedAbi>>,
        helpers: Vec<crate::debug_sources::FrozenDebugOrigins>,
    ) -> Self {
        Self {
            artifact: Arc::clone(artifact),
            binding: ProcedureRevisionBinding {
                origin,
                debug: debug.into(),
                helpers,
                abi,
            },
        }
    }
    pub(super) fn from_bound(bound: BoundContribution) -> Self {
        let FrozenUnit {
            lowered,
            frozen,
            metadata_recipe,
            features,
            current_image,
            image_owner,
        } = bound.unit;
        debug_assert!(
            current_image.is_none(),
            "artifact is created before output linking"
        );
        let FrozenUnitMetadata {
            warnings,
            identity,
            origin,
            abi,
            debug_origins,
            frame,
        } = lowered;
        let mut helper_artifacts = Vec::with_capacity(bound.helpers.len());
        let mut helper_origins = Vec::with_capacity(bound.helpers.len());
        for entry in bound.helpers {
            let FrozenHelper {
                warnings,
                owner,
                argument,
                frozen,
                image_owner,
                features,
                current_image,
                debug_origins,
                local_names,
            } = entry.helper;
            debug_assert_eq!(owner, identity);
            debug_assert!(current_image.is_none());
            helper_origins.push(debug_origins);
            helper_artifacts.push(HelperArtifact {
                warnings,
                argument,
                frozen,
                image_owner,
                features,
                local_names,
                inventory: Arc::new(
                    dm_link::InventoryContribution::new(
                        helper_key(identity, argument),
                        entry.content,
                        entry.slots.0,
                    )
                    .with_strings(entry.strings.0),
                ),
                instances: entry.instances,
            });
        }
        let artifact_abi = abi.clone();
        Self {
            artifact: Arc::new(ReusableProcedureArtifact {
                warnings,
                identity,
                frozen,
                metadata_recipe,
                image_owner,
                features,
                frame,
                abi: abi.as_ref().map(|abi| Arc::new(RetainedAbi::capture(abi))),
                inventory: Arc::new(
                    dm_link::InventoryContribution::new(
                        unit_key(identity),
                        bound.content,
                        bound.slots.0,
                    )
                    .with_strings(bound.strings.0),
                ),
                instances: bound.instances,
                helpers: helper_artifacts,
            }),
            binding: ProcedureRevisionBinding {
                abi: artifact_abi,
                origin,
                debug: debug_origins,
                helpers: helper_origins,
            },
        }
    }
    /// Exact eligibility of this same physical-sharing stage. Shared or weakly
    /// witnessed artifacts cannot be mutated by Arc::get_mut below.
    pub(super) fn can_share_code(&mut self) -> bool {
        Arc::get_mut(&mut self.artifact).is_some()
    }
    pub(super) fn share_code(&mut self, lease: &super::shared_procedure_code::Lease) {
        // Reused artifacts already have an admitted physical owner. Never mutate
        // another contribution's current facade or image state.
        if let Some(artifact) = Arc::get_mut(&mut self.artifact) {
            super::shared_procedure_code::share(
                lease,
                artifact.identity,
                None,
                &mut artifact.frozen,
            );
            for helper in &mut artifact.helpers {
                super::shared_procedure_code::share(
                    lease,
                    artifact.identity,
                    Some(helper.argument),
                    &mut helper.frozen,
                );
            }
        }
    }
    pub(super) fn shared_artifact(&self) -> Arc<ReusableProcedureArtifact> {
        self.artifact.clone()
    }
    /// This unit's link rows as a link session contributor (`dm_link::session`): the shared artifact plus the
    /// spellings and debug paths the replay adds beside it.
    /// `declared` is the procedure's declaration provenance (`ClassProjection::procedure_declarations`; `Some(true)` with no
    /// projection), which chooses its path string; `None` when it has none (composition fails that frame).
    pub(super) fn link_source(
        &self,
        symbols: &SymbolTable,
        spellings: &mut super::link_sources::Spellings,
        declared: Option<bool>,
        record_id: Option<u128>,
    ) -> Arc<UnitLinkSource> {
        let identity = self.artifact.identity;
        let digest = record_id.map(|record| {
            unit_rows_digest(record, declared, self.binding.abi.as_deref(), &self.binding.debug, &self.binding.helpers)
        });
        Arc::new(UnitLinkSource {
            artifact: Arc::clone(&self.artifact),
            spellings: [
                spellings.of(symbols, identity.owner),
                spellings.of(symbols, identity.name),
            ],
            debug: self.binding.debug.clone(),
            helpers: self.binding.helpers.clone(),
            declared,
            abi: self.binding.abi.clone(),
            digest,
        })
    }
    /// Whether `previous` (a unit's link source) adds exactly the rows `link_source` would build for this contribution:
    /// `UnitLinkSource::same_as` asked of the contribution, so an unchanged unit keeps its previous source allocation.
    pub(super) fn adds_rows_of(&self, previous: &dyn dm_link::session::ContributorSource, declared: Option<bool>) -> bool {
        let Some(previous) = previous.as_any().downcast_ref::<UnitLinkSource>() else {
            return false;
        };
        Arc::ptr_eq(&self.artifact, &previous.artifact)
            && declared == previous.declared
            && match (&self.binding.abi, &previous.abi) {
                (Some(a), Some(b)) => Arc::ptr_eq(a, b) || a.layout == b.layout,
                (None, None) => true,
                _ => false,
            }
            && self.binding.debug.same_paths(&previous.debug)
            && self.binding.helpers.len() == previous.helpers.len()
            && self.binding.helpers.iter().zip(&previous.helpers).all(|(a, b)| a.same_paths(b))
    }
    /// The unit and its helpers, without replaying link rows (the link session reads those from `link_source`).
    /// The frozen unit and helpers of this contribution, copied (the contribution is kept for the next request).
    pub(super) fn frozen_copy(&self, units: &mut Vec<FrozenUnit>, helpers: &mut Vec<FrozenHelper>) {
        let Self { artifact, binding } = self;
        let binding = ProcedureRevisionBinding {
            origin: binding.origin.clone(),
            debug: binding.debug.clone(),
            helpers: binding.helpers.clone(),
            abi: binding.abi.clone(),
        };
        units.push(FrozenUnit {
            lowered: FrozenUnitMetadata {
                warnings: artifact.warnings.clone(),
                identity: artifact.identity,
                origin: binding.origin,
                abi: binding.abi,
                debug_origins: binding.debug,
                frame: artifact.frame.clone(),
            },
            frozen: artifact.frozen.clone(),
            metadata_recipe: artifact.metadata_recipe.clone(),
            image_owner: artifact.image_owner.clone(),
            features: artifact.features,
            current_image: None,
        });
        for (retained, debug_origins) in artifact.helpers.iter().zip(binding.helpers) {
            helpers.push(FrozenHelper {
                warnings: retained.warnings.clone(),
                owner: artifact.identity,
                argument: retained.argument,
                frozen: retained.frozen.clone(),
                image_owner: retained.image_owner.clone(),
                features: retained.features,
                current_image: None,
                debug_origins,
                local_names: retained.local_names.clone(),
            });
        }
    }
    pub(super) fn replay(
        self,
        inventory: &mut LinkInventory,
        strings: &mut StringInventory,
        symbols: &SymbolTable,
        units: &mut Vec<FrozenUnit>,
        helpers: &mut Vec<FrozenHelper>,
    ) {
        let Self { artifact, binding } = self;
        let unit = FrozenUnit {
            lowered: FrozenUnitMetadata {
                warnings: artifact.warnings.clone(),
                identity: artifact.identity,
                origin: binding.origin,
                abi: binding.abi,
                debug_origins: binding.debug,
                frame: artifact.frame.clone(),
            },
            frozen: artifact.frozen.clone(),
            metadata_recipe: artifact.metadata_recipe.clone(),
            image_owner: artifact.image_owner.clone(),
            features: artifact.features,
            current_image: None,
        };
        super::parallel::replay_shared_unit(
            &unit,
            Arc::clone(&artifact.inventory),
            inventory,
            strings,
            symbols,
        );
        units.push(unit);
        for (retained, debug_origins) in artifact.helpers.iter().zip(binding.helpers) {
            let helper = FrozenHelper {
                warnings: retained.warnings.clone(),
                owner: artifact.identity,
                argument: retained.argument,
                frozen: retained.frozen.clone(),
                image_owner: retained.image_owner.clone(),
                features: retained.features,
                current_image: None,
                debug_origins,
                local_names: retained.local_names.clone(),
            };
            super::parallel::replay_shared_helper(
                &helper,
                Arc::clone(&retained.inventory),
                inventory,
                strings,
            );
            helpers.push(helper);
        }
    }
    pub(super) fn census(&self, census: &mut crate::heap_census::HeapCensus) {
        crate::composition::ProcedureMetadataRecipe::census(&self.artifact.metadata_recipe, census);
        census.arc_object("prepared_artifact", &self.artifact);
        if let Some(abi) = &self.artifact.abi {
            RetainedAbi::census(abi, census);
        }
        census.vec_payload("prepared_revision.debug_helpers", &self.binding.helpers);
        census.prepared_procedure_parts(
            &self.artifact.frozen,
            &self.artifact.frame,
            &self.binding.abi,
            &self.binding.origin,
            &self.binding.debug,
        );
        census.prepared_inventory_contribution(&self.artifact.inventory);
        census.vec_payload("prepared_helpers", &self.artifact.helpers);
        for (helper, debug) in self.artifact.helpers.iter().zip(&self.binding.helpers) {
            census.prepared_helper_parts(&helper.frozen, &helper.local_names, debug);
            census.prepared_inventory_contribution(&helper.inventory);
        }
    }
}

/// One procedure unit's link rows (`Contribution::link_source`): the same rows `replay` adds, in the same order.
pub(crate) struct UnitLinkSource {
    artifact: Arc<ReusableProcedureArtifact>,
    spellings: [(SymbolId, Arc<[u8]>); 2],
    debug: crate::debug_sources::FrozenDebugOrigins,
    helpers: Vec<crate::debug_sources::FrozenDebugOrigins>,
    /// The frame's path, display, description and category strings depend on these (`frame_string_demands`).
    declared: Option<bool>,
    abi: Option<Arc<crate::procedure_policy::PreparedAbi>>,
    /// `unit_rows_digest` of the stored record this unit's artifact is, when it has one (`ContributorSource::stored_digest`).
    digest: Option<u128>,
}
/// A digest of exactly what a unit's link rows are made of (what `UnitLinkSource::same_as` compares), with the artifact
/// named by its stored record's id (`dep_index::record_id`): the record's full key and every read with its answer, which
/// under one compiler determine the artifact (its inventory, frame, helpers, metadata recipe and the identity the
/// spellings name). The stored link session is keyed by the compiler policy (`variant_spill::key`), so two digests are only
/// compared under one compiler. The ABI is taken whole (`PreparedAbi::canonical_bytes`, more than the layout the rows read:
/// a difference there only diffs the rows).
fn unit_rows_digest(
    record: u128,
    declared: Option<bool>,
    abi: Option<&crate::procedure_policy::PreparedAbi>,
    debug: &crate::debug_sources::FrozenDebugOrigins,
    helpers: &[crate::debug_sources::FrozenDebugOrigins],
) -> u128 {
    fn paths(hash: &mut xxhash_rust::xxh3::Xxh3, origins: &crate::debug_sources::FrozenDebugOrigins) {
        hash.update(&(origins.paths().len() as u64).to_le_bytes());
        for path in origins.paths() {
            hash.update(&(path.len() as u64).to_le_bytes());
            hash.update(path.as_bytes());
        }
    }
    let mut hash = xxhash_rust::xxh3::Xxh3::new();
    hash.update(b"dm-unit-link-rows-v1\0");
    hash.update(&record.to_le_bytes());
    hash.update(&[match declared {
        None => 0,
        Some(false) => 1,
        Some(true) => 2,
    }]);
    match abi {
        Some(abi) => {
            let bytes = abi.canonical_bytes();
            hash.update(&[1]);
            hash.update(&(bytes.len() as u64).to_le_bytes());
            hash.update(&bytes);
        }
        None => hash.update(&[0]),
    }
    paths(&mut hash, debug);
    hash.update(&(helpers.len() as u64).to_le_bytes());
    for helper in helpers {
        paths(&mut hash, helper);
    }
    hash.digest128()
}
impl UnitLinkSource {
    /// The strings composition asks for when it emits this unit's frame and its helpers' frames.
    pub(crate) fn composition_strings(&self, out: &mut Vec<Arc<[u8]>>) {
        let recipe = &self.artifact.metadata_recipe;
        crate::composition::frame_string_demands(
            &self.artifact.frame,
            self.abi.as_ref().map(|abi| &abi.layout),
            self.declared.map(|declared| recipe.path_text(declared).as_ref()),
            recipe.display_text(),
            out,
        );
        for helper in &self.artifact.helpers {
            out.extend(helper.local_names.iter().map(|name| Arc::from(name.as_bytes())));
        }
    }
}
impl UnitLinkSource {
    /// The variable records and list rows composition writes for this unit's frame and its helpers' frames, as link rows
    /// (lane 11, N1 and N2: three lists per procedure-table row):
    /// the unit's locals then arguments; each helper's locals then the owner's argument names it takes as formals
    /// (`helper_metadata::prefix`). A helper whose prefix is outside the frame lists none (its composition fails).
    fn variable_rows(&self, rows: &mut LinkInventory) {
        let artifact = &self.artifact;
        let frame = &artifact.frame;
        super::link_sources::variable_rows(
            super::unit_key(artifact.identity),
            frame.local_names.iter().chain(&frame.argument_names).map(String::as_str),
            rows,
        );
        super::link_sources::procedure_list_rows(super::unit_key(artifact.identity), rows);
        for helper in &artifact.helpers {
            super::link_sources::procedure_list_rows(super::helper_key(artifact.identity, helper.argument), rows);
            let Some(prefix) = helper_formal_count(frame, helper) else {
                continue;
            };
            super::link_sources::variable_rows(
                super::helper_key(artifact.identity, helper.argument),
                helper
                    .local_names
                    .iter()
                    .chain(&frame.argument_names[..prefix])
                    .map(String::as_str),
                rows,
            );
        }
    }
}
/// How many of the owner's argument names a helper takes as formals (`helper_metadata::prefix`): its argument position,
/// extended through any directly referenced formal. `None` when that is outside the frame.
fn helper_formal_count(frame: &FrozenFrame, helper: &HelperArtifact) -> Option<usize> {
    let argument = usize::try_from(helper.argument).ok()?;
    let prefix = argument.max(usize::try_from(helper.frozen.referenced_argument_prefix()).ok()?);
    (argument < frame.argument_names.len() && prefix <= frame.argument_names.len()).then_some(prefix)
}
impl dm_link::session::ContributorSource for UnitLinkSource {
    fn rows(&self, rows: &mut LinkInventory) {
        rows.append_shared_strings(Arc::clone(&self.artifact.inventory));
        rows.spellings.extend(self.spellings.iter().cloned());
        super::link_sources::debug_rows(&self.debug, rows);
        rows.append_shared(Arc::clone(&self.artifact.inventory));
        for (helper, debug) in self.artifact.helpers.iter().zip(&self.helpers) {
            rows.append_shared_strings(Arc::clone(&helper.inventory));
            super::link_sources::debug_rows(debug, rows);
            rows.append_shared(Arc::clone(&helper.inventory));
        }
        let mut strings = Vec::new();
        self.composition_strings(&mut strings);
        super::link_sources::string_rows(strings, rows);
        self.variable_rows(rows);
    }
    fn same_as(&self, previous: &dyn dm_link::session::ContributorSource) -> bool {
        let Some(previous) = previous.as_any().downcast_ref::<Self>() else {
            return false;
        };
        Arc::ptr_eq(&self.artifact, &previous.artifact)
            && self.declared == previous.declared
            && match (&self.abi, &previous.abi) {
                (Some(a), Some(b)) => Arc::ptr_eq(a, b) || a.layout == b.layout,
                (None, None) => true,
                _ => false,
            }
            && self.debug.same_paths(&previous.debug)
            && self.helpers.len() == previous.helpers.len()
            && self
                .helpers
                .iter()
                .zip(&previous.helpers)
                .all(|(a, b)| a.same_paths(b))
    }
    fn as_any(&self) -> &dyn std::any::Any {
        self
    }
    fn stored_digest(&self) -> Option<u128> {
        self.digest
    }
}

impl Contribution {
    pub(crate) fn verification_equal(&self, other: &Self) -> bool {
        fn inventory(
            a: &dm_link::InventoryContribution,
            b: &dm_link::InventoryContribution,
        ) -> bool {
            a.entry().key == b.entry().key
                && a.entry().content == b.entry().content
                && a.slots()
                    .iter()
                    .map(|v| (v.symbol, v.owner, v.name))
                    .eq(b.slots().iter().map(|v| (v.symbol, v.owner, v.name)))
                && a.strings()
                    .iter()
                    .map(|v| (v.id, v.bytes.as_ref()))
                    .eq(b.strings().iter().map(|v| (v.id, v.bytes.as_ref())))
        }
        fn frozen(a: &FrozenProc, b: &FrozenProc) -> bool {
            a.code().canonical_bytes() == b.code().canonical_bytes() && a.labels() == b.labels()
        }
        let a = &self.artifact;
        let b = &other.artifact;
        a.identity == b.identity
            && a.frame == b.frame
            && a.warnings == b.warnings
            && a.abi.as_ref().map(|v| v.canonical_bytes())
                == b.abi.as_ref().map(|v| v.canonical_bytes())
            && a.instances == b.instances
            && frozen(&a.frozen, &b.frozen)
            && inventory(&a.inventory, &b.inventory)
            && a.helpers.len() == b.helpers.len()
            && a.helpers.iter().zip(&b.helpers).all(|(a, b)| {
                a.argument == b.argument
                    && a.warnings == b.warnings
                    && a.local_names == b.local_names
                    && a.instances == b.instances
                    && frozen(&a.frozen, &b.frozen)
                    && inventory(&a.inventory, &b.inventory)
            })
            && self.binding.debug == other.binding.debug
            && self.binding.helpers == other.binding.helpers
            && {
                // The origin too: a kept unit whose body moved is rebased, and must name the place the walk does.
                let (a, b) = (&self.binding.origin, &other.binding.origin);
                a.declaration == b.declaration
                    && a.member == b.member
                    && a.expanded_span == b.expanded_span
                    && a.ast_path == b.ast_path
                    && a.source == b.source
                    && a.setting_context_origins == b.setting_context_origins
            }
    }
}
