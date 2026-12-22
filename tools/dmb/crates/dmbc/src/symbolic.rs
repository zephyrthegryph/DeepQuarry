//! Real lowering→shared encoder→canonical linker bridge, with explicit externals.
use crate::lowering::{LoweredUnit, Namespace, UnitIdentity};
use dm_codegen_byond::encoder::{freeze_proc_observed, FreezeStage};
use dm_codegen_byond::FrozenProc;
use dm_ir::{SymRef, SymbolId, SymbolTable};
use dm_link::{Entry, Key, LinkInventory, LinkTables, ProcedureImage, SlotAlias, SourceBindings};
use std::sync::Arc;
pub(crate) mod shared_procedure_code;

/// External engine/class/proc/instance/list/resource facts must be captured by the
/// caller. No legacy ledger, dense IDs or fabricated missing payloads are used.
#[derive(Clone, Debug, Default)]
pub struct ReferenceBindings {
    pub references: std::collections::BTreeSet<SymRef>,
}
pub struct FrozenUnit {
    pub lowered: FrozenUnitMetadata,
    pub frozen: Arc<FrozenProc>,
    pub(crate) metadata_recipe: Arc<crate::composition::ProcedureMetadataRecipe>,
    current_image: Option<CurrentImage>,
    image_owner: Arc<latest_image::LatestImage>,
    features: BytecodeFeatures,
}
impl FrozenUnit {
    pub(crate) fn bytecode_features(&self) -> BytecodeFeatures {
        self.features
    }
    /// The request's linked image words, before they are taken for emission (a composition from the delta compares them
    /// by pointer with the image the retained row was written from).
    pub(crate) fn current_image_words(&self) -> Option<&Arc<Vec<u32>>> {
        self.current_image.as_ref().map(|current| &current.image.words)
    }
    pub(crate) fn latest_image(&self) -> &Arc<latest_image::LatestImage> {
        &self.image_owner
    }
}
/// Composition-only metadata: resolver receipts and rich instructions are released.
pub struct FrozenUnitMetadata {
    pub(crate) warnings: Arc<[dm_codegen_byond::ProcedureWarning]>,
    pub identity: UnitIdentity,
    pub origin: dm_tree::frontend::BodyOccurrence,
    pub abi: Option<Arc<crate::procedure_policy::PreparedAbi>>,
    pub debug_origins: crate::debug_sources::FrozenDebugOrigins,
    pub frame: Arc<FrozenFrame>,
}
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct FrozenFrame {
    pub local_count: u32,
    pub local_names: Vec<String>,
    pub argument_names: Vec<String>,
    pub argument_type_flags: Vec<u32>,
}
impl FrozenUnitMetadata {
    fn consume(unit: LoweredUnit) -> Self {
        let procedure = unit.code.procedure;
        Self {
            identity: unit.identity,
            origin: unit.origin,
            abi: unit.abi,
            debug_origins: unit.debug_origins.into(),
            warnings: procedure.warnings.into(),
            frame: Arc::new(FrozenFrame {
                local_count: procedure.local_count,
                local_names: procedure.local_names,
                argument_names: procedure.argument_names,
                argument_type_flags: procedure.argument_type_flags,
            }),
        }
    }
}
pub struct FrozenHelper {
    pub(crate) warnings: Arc<[dm_codegen_byond::ProcedureWarning]>,
    pub owner: UnitIdentity,
    pub argument: u32,
    pub frozen: Arc<FrozenProc>,
    current_image: Option<CurrentImage>,
    image_owner: Arc<latest_image::LatestImage>,
    features: BytecodeFeatures,
    pub debug_origins: crate::debug_sources::FrozenDebugOrigins,
    pub local_names: Arc<Vec<String>>,
}
impl FrozenHelper {
    pub(crate) fn bytecode_features(&self) -> BytecodeFeatures {
        self.features
    }
    /// The request's linked image words (`FrozenUnit::current_image_words`).
    pub(crate) fn current_image_words(&self) -> Option<&Arc<Vec<u32>>> {
        self.current_image.as_ref().map(|current| &current.image.words)
    }
    pub(crate) fn latest_image(&self) -> &Arc<latest_image::LatestImage> {
        &self.image_owner
    }
}
/// Feature facts from encoder-validated instruction boundaries, never operand words.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct BytecodeFeatures {
    pub external: bool,
    pub debug: bool,
    /// Minimum-client requirement implied by this image's opcodes and built-in field names.
    pub compat: dm_ir::header_compat::HeaderCompat,
    pub source_features: dm_codegen_byond::SourceFeatures,
}
impl BytecodeFeatures {
    /// What a build reports of an image composed under `tables`: without `DEBUG` the debug instructions the
    /// lowering emitted are dropped from the words (`debug_strip`), so the image has none.
    pub(crate) fn composed_under(mut self, tables: &LinkTables) -> Self {
        if tables.strips_debug_ops() {
            self.debug = false;
        }
        self
    }
    fn from_procedure(procedure: &dm_codegen_byond::SimpleProc) -> Self {
        Self {
            source_features: procedure.source_features,
            ..Self::of(&procedure.code)
        }
    }
    fn of(code: &dm_codegen_byond::SymbolicProc) -> Self {
        use byond_dmb::bytecode::opcode;
        let mut value = Self::default();
        let mut unit = dm_ir::header_compat::UnitCompat::default();
        for item in &code.items {
            if let dm_codegen_byond::Item::Instruction(instruction) = item {
                value.external |= matches!(instruction.opcode, opcode::LOAD_EXT | opcode::CALL_EXT);
                value.debug |= matches!(instruction.opcode, opcode::DBG_FILE | opcode::DBG_LINE);
                unit.note_instruction(
                    instruction.opcode,
                    match instruction.operands.first() {
                        Some(dm_codegen_byond::Word::Immediate(word)) => Some(*word),
                        _ => None,
                    },
                );
                for word in &instruction.operands {
                    if let dm_codegen_byond::Word::Variable(variable) = word {
                        note_variable_fields(&mut unit, variable, false);
                    }
                }
            }
        }
        value.compat = unit.seal();
        value
    }
}
/// Built-in field names reached through a variable operand. A field behind a `src->` or bare receiver is the
/// implicit form; any other receiver is explicit (`a.pixel_z`).
fn note_variable_fields(
    compat: &mut dm_ir::header_compat::UnitCompat,
    variable: &dm_codegen_byond::VariableWord,
    explicit: bool,
) {
    use dm_codegen_byond::VariableWord::*;
    match variable {
        Field(name) => compat.note_field(*name, explicit),
        Initial(inner) | IsSaved(inner) => note_variable_fields(compat, inner, explicit),
        SetCache(receiver, field) => {
            note_variable_fields(compat, receiver, explicit);
            note_variable_fields(compat, field, !matches!(**receiver, Src | Cache));
        }
        _ => {}
    }
}
/// Request-local certificate. Neither dense words nor table bindings enter memo storage.
struct CurrentImage {
    frozen: Arc<FrozenProc>,
    bindings: dm_link::BindingTables,
    origins: crate::debug_sources::FrozenDebugOrigins,
    image: ProcedureImage,
    features: BytecodeFeatures,
}
impl CurrentImage {
    fn issue(
        frozen: &Arc<FrozenProc>,
        origins: &crate::debug_sources::FrozenDebugOrigins,
        tables: &LinkTables,
        features: BytecodeFeatures,
        owner: &Arc<latest_image::LatestImage>,
        tally: &latest_image::ImageTally,
    ) -> Result<Self, IntegrationError> {
        // A uniquely owned completion has no retained artifact consumer. Keep
        // the ordinary cold path movable rather than retaining its own image
        // and forcing a second full word allocation during output emission.
        let image = if Arc::strong_count(owner) > 1 {
            owner.link_counted(frozen, origins, tables, tally)?
        } else {
            tables
                .link_from(frozen.code(), origins)
                .map_err(IntegrationError::Link)?
        };
        Ok(Self {
            frozen: Arc::clone(frozen),
            bindings: tables.binding_tables(),
            origins: origins.clone(),
            image,
            features,
        })
    }
    fn matches(
        &self,
        frozen: &Arc<FrozenProc>,
        origins: &crate::debug_sources::FrozenDebugOrigins,
        tables: &LinkTables,
    ) -> bool {
        Arc::ptr_eq(&self.frozen, frozen)
            && self.bindings.same_owner(&tables.binding_tables())
            && self.origins == *origins
    }
}
fn current_link(
    frozen: &Arc<FrozenProc>,
    origins: &crate::debug_sources::FrozenDebugOrigins,
    tables: &LinkTables,
    certificate: Option<&CurrentImage>,
) -> Result<ProcedureImage, IntegrationError> {
    if let Some(certificate) = certificate.filter(|value| value.matches(frozen, origins, tables)) {
        return Ok(certificate.image.clone());
    }
    tables
        .link_from(frozen.code(), origins)
        .map_err(IntegrationError::Link)
}
fn take_current_link(
    frozen: &Arc<FrozenProc>,
    origins: &crate::debug_sources::FrozenDebugOrigins,
    tables: &LinkTables,
    certificate: &mut Option<CurrentImage>,
) -> Result<ProcedureImage, IntegrationError> {
    // Check the exact frozen/table/origin contract before moving any image data.
    // Changed public artifacts retain the borrowed API's exact re-link fallback.
    if certificate
        .as_ref()
        .is_some_and(|image| image.matches(frozen, origins, tables))
    {
        return Ok(certificate.take().expect("checked current image").image);
    }
    *certificate = None;
    tables
        .link_from(frozen.code(), origins)
        .map_err(IntegrationError::Link)
}

pub struct FrozenBatch {
    pub units: Vec<FrozenUnit>,
    pub tables: LinkTables,
    pub helpers: Vec<FrozenHelper>,
    pub initializers: Vec<FrozenInitializer>,
}
pub struct FrozenInitializer {
    pub identity: dm_link::InitializerIdentity,
    pub coverage: crate::initialization_artifact::InitializationCoverage,
    pub frozen: Arc<FrozenProc>,
    current_image: Option<CurrentImage>,
    image_owner: Arc<latest_image::LatestImage>,
    features: BytecodeFeatures,
    pub debug_origins: crate::debug_sources::FrozenDebugOrigins,
    pub local_names: Vec<String>,
}
impl FrozenInitializer {
    pub(crate) fn bytecode_features(&self) -> BytecodeFeatures {
        self.features
    }
    /// The request's linked image words (`FrozenUnit::current_image_words`).
    pub(crate) fn current_image_words(&self) -> Option<&Arc<Vec<u32>>> {
        self.current_image.as_ref().map(|current| &current.image.words)
    }
    pub(crate) fn latest_image(&self) -> &Arc<latest_image::LatestImage> {
        &self.image_owner
    }

    pub fn declaration_writes(&self) -> &[usize] {
        match &self.coverage {
            crate::initialization_artifact::InitializationCoverage::DeclarationWrites(writes) => {
                writes
            }
            _ => &[],
        }
    }
}
#[derive(Debug)]
pub enum IntegrationError {
    WireDomain(dm_link::WireDomainError),
    CurrentImageWorker(String),
    InvalidInitializer(String),
    LoweringFailed(usize),
    MissingSpelling(SymbolId),
    DuplicateUnit(UnitIdentity),
    ConflictingBinding(SymRef),
    Freeze { unit: UnitIdentity, message: String },
    Link(dm_link::LinkError),
}
impl FrozenBatch {
    /// Borrow current certified words once. Callers must compare the actual
    /// composed words before using the associated features; public artifacts
    /// may have changed since freeze and then are deliberately omitted.
    #[cfg(test)]
    pub(crate) fn feature_images(
        &self,
    ) -> std::collections::HashMap<u32, (&[u32], BytecodeFeatures)> {
        let mut result = std::collections::HashMap::with_capacity(
            self.units.len() + self.helpers.len() + self.initializers.len(),
        );
        fn add<'a>(
            result: &mut std::collections::HashMap<u32, (&'a [u32], BytecodeFeatures)>,
            tables: &LinkTables,
            key: Key,
            frozen: &Arc<FrozenProc>,
            origins: &crate::debug_sources::FrozenDebugOrigins,
            image: &'a Option<CurrentImage>,
        ) {
            if let Some(image) = image
                .as_ref()
                .filter(|image| image.matches(frozen, origins, tables))
            {
                if let Some(index) = tables.index(key) {
                    result.insert(index, (image.image.words.as_slice(), image.features));
                }
            }
        }
        for unit in &self.units {
            add(
                &mut result,
                &self.tables,
                unit_key(unit.lowered.identity),
                &unit.frozen,
                &unit.lowered.debug_origins,
                &unit.current_image,
            );
        }
        for helper in &self.helpers {
            add(
                &mut result,
                &self.tables,
                helper_key(helper.owner, helper.argument),
                &helper.frozen,
                &helper.debug_origins,
                &helper.current_image,
            );
        }
        for unit in &self.initializers {
            add(
                &mut result,
                &self.tables,
                dm_link::Key::Initializer(unit.identity),
                &unit.frozen,
                &unit.debug_origins,
                &unit.current_image,
            );
        }
        result
    }

    /// Consume a linked image for output ownership transfer. Final composed
    /// instructions still require complete validation after mutable output stages.
    pub fn take_unit_image(
        &mut self,
        index: usize,
        source: &SourceBindings,
    ) -> Result<ProcedureImage, IntegrationError> {
        let unit = self
            .units
            .get_mut(index)
            .ok_or(IntegrationError::LoweringFailed(index))?;
        if source.first_line == 0 && source.files.is_empty() && source.lines.is_empty() {
            take_current_link(
                &unit.frozen,
                &unit.lowered.debug_origins,
                &self.tables,
                &mut unit.current_image,
            )
        } else {
            unit.current_image = None;
            self.tables
                .link(unit.frozen.code(), source)
                .map_err(IntegrationError::Link)
        }
    }
    pub(crate) fn take_helper_image(
        &mut self,
        index: usize,
    ) -> Result<ProcedureImage, IntegrationError> {
        let unit = self
            .helpers
            .get_mut(index)
            .ok_or(IntegrationError::LoweringFailed(index))?;
        take_current_link(
            &unit.frozen,
            &unit.debug_origins,
            &self.tables,
            &mut unit.current_image,
        )
    }
    pub(crate) fn take_initializer_image(
        &mut self,
        index: usize,
    ) -> Result<ProcedureImage, IntegrationError> {
        let unit = self
            .initializers
            .get_mut(index)
            .ok_or(IntegrationError::LoweringFailed(index))?;
        take_current_link(
            &unit.frozen,
            &unit.debug_origins,
            &self.tables,
            &mut unit.current_image,
        )
    }

    /// Current source origins stay outside reusable code. Shared IR encoding is
    /// the only packed/direct path. This does not write a DMB section.
    pub fn link_unit(
        &self,
        index: usize,
        source: &SourceBindings,
    ) -> Result<ProcedureImage, IntegrationError> {
        let unit = self
            .units
            .get(index)
            .ok_or(IntegrationError::LoweringFailed(index))?;
        if source.first_line == 0 && source.files.is_empty() && source.lines.is_empty() {
            current_link(
                &unit.frozen,
                &unit.lowered.debug_origins,
                &self.tables,
                unit.current_image.as_ref(),
            )
        } else {
            self.tables
                .link(unit.frozen.code(), source)
                .map_err(IntegrationError::Link)
        }
    }
    pub(crate) fn link_helper(
        &self,
        helper: &FrozenHelper,
    ) -> Result<ProcedureImage, IntegrationError> {
        current_link(
            &helper.frozen,
            &helper.debug_origins,
            &self.tables,
            helper.current_image.as_ref(),
        )
    }
    pub(crate) fn link_initializer(
        &self,
        unit: &FrozenInitializer,
    ) -> Result<ProcedureImage, IntegrationError> {
        current_link(
            &unit.frozen,
            &unit.debug_origins,
            &self.tables,
            unit.current_image.as_ref(),
        )
    }
}
#[cfg(test)]
mod test_batch;
#[cfg(test)]
pub(crate) use test_batch::{link_test_batch, link_test_artifacts, link_test_artifacts_with_workers};
// Preserve this test-only facade for an independently edited initializer fixture.
// It delegates to the current contribution producer; no eager freezer remains.
#[cfg(test)]
pub(crate) use test_batch::link_test_artifacts_with_workers as freeze_artifact_tables_with_workers;
struct FrozenInventory {
    inventory: LinkInventory,
    sources: Vec<dm_link::session::Contributor>,
    spellings: link_sources::Spellings,
    units: Vec<FrozenUnit>,
    helpers: Vec<FrozenHelper>,
    source_bindings: freezing::SortedLicenses,
}
fn finish_frozen_inventory(
    state: FrozenInventory,
    symbols: &SymbolTable,
    external: &ReferenceBindings,
    initialization: Vec<crate::initialization_artifact::InitializationArtifact>,
    freeze_detail: bool,
    executor: Option<&dm_exec::BuildExecutor>,
    bindings: Option<&dm_link::RetainedBindings>,
    strings: Option<&crate::class_projection::string_demands::CompositionStrings<'_>>,
    backend: crate::cold::Backend,
) -> Result<FrozenBatch, IntegrationError> {
    let FrozenInventory {
        inventory,
        mut sources,
        mut spellings,
        mut units,
        mut helpers,
        source_bindings,
    } = state;
    // Unchanged initializer and class contributors keep their previous source allocations too (`PreviousOrder`).
    let previous = link_sources::PreviousOrder::of(bindings);
    let initializer_timer = dm_profile::detail_timer("link.initializers");
    let mut initializers = Vec::with_capacity(initialization.len());
    let mut initialization_keys = std::collections::BTreeSet::new();
    for unit in initialization {
        unit.validate()
            .map_err(IntegrationError::InvalidInitializer)?;
        let identity = unit.identity;
        let key = Key::Initializer(identity);
        if !initialization_keys.insert(key) {
            return Err(IntegrationError::InvalidInitializer(
                "duplicate initialization scope".into(),
            ));
        }
        let owner = match identity {
            dm_link::InitializerIdentity::Class(owner) => {
                symbols
                    .text(owner)
                    .ok_or(IntegrationError::MissingSpelling(owner))?;
                Some(spellings.of(symbols, owner))
            }
            _ => None,
        };
        // This context labels diagnostics only; no callable identity is issued.
        let context = UnitIdentity {
            owner: match identity {
                dm_link::InitializerIdentity::Class(owner) => owner,
                _ => SymbolId::of("/"),
            },
            name: SymbolId::of("<initializer>"),
            namespace: Namespace::Proc,
            occurrence: 0,
        };
        let freeze_timer = dm_profile::detail_timer("link.initializers.freeze");
        let contribution = initializer_contribution::freeze_current(
            &unit,
            context,
            &source_bindings,
            external,
            freeze_detail,
        )?;
        drop(freeze_timer);
        let frozen = Arc::clone(&contribution.frozen);
        let debug_origins: crate::debug_sources::FrozenDebugOrigins = unit.debug_origins.into();
        let coverage = link_sources::CoverageContent::of(&unit.coverage);
        let id = dm_link::session::ContributorId::Keyed(key);
        let local_names = &unit.code.procedure.local_names;
        // The session's held source adds exactly these rows when it was built from the same frozen contribution, owner,
        // debug paths, coverage and local names: it is taken without building the content again.
        let held = previous.at(sources.len(), id, |held| {
            held.as_any()
                .downcast_ref::<link_sources::InitializerLinkSource>()
                .is_some_and(|held| {
                    Arc::ptr_eq(&held.contribution, &contribution)
                        && held.key == key
                        && held.owner == owner
                        && held.coverage == coverage
                        && held.local_names == *local_names
                        && held.debug.same_paths(&debug_origins)
                })
        });
        let source = match held {
            Some(held) => held,
            None => {
                let mut content = b"dm-initializer-code-v1\0".to_vec();
                coverage.write(&mut content);
                let shared_code = frozen.shared_code();
                content.extend_from_slice(&(shared_code.canonical_len() as u64).to_le_bytes());
                let mut suffix = Vec::new();
                for name in local_names {
                    suffix.extend_from_slice(&(name.len() as u64).to_le_bytes());
                    suffix.extend_from_slice(name.as_bytes());
                }
                Arc::new(link_sources::InitializerLinkSource {
                    local_names: local_names.clone(),
                    owner,
                    contribution: Arc::clone(&contribution),
                    debug: debug_origins.clone(),
                    key,
                    coverage,
                    content: dm_link::EntryContent::symbolic(content.into(), shared_code, suffix.into()),
                })
            }
        };
        sources.push(dm_link::session::Contributor { id, source });
        initializers.push(FrozenInitializer {
            identity,
            coverage: unit.coverage,
            frozen,
            current_image: None,
            image_owner: Arc::clone(&contribution.image_owner),
            features: BytecodeFeatures::from_procedure(&unit.code.procedure),
            debug_origins,
            local_names: unit.code.procedure.local_names.clone(),
        });
    }
    drop(initializer_timer);
    drop(source_bindings);
    drop(spellings);
    if let Some((projection, engine, world_name_default)) =
        strings.and_then(|strings| strings.classes.as_ref())
    {
        // Composition's class, header, configuration and static strings are link rows: one contributor per class,
        // one each for the headers, the configuration and the statics (incremental_core.md section 11, E1).
        let _class_timer = dm_profile::detail_timer("link.class_strings");
        let lists_timer = dm_profile::detail_timer("link.class_strings.lists");
        let lists = crate::class_projection::string_demands::ClassStringInputs {
            projection,
            symbols,
            engine: Arc::clone(engine),
            type_order: inventory
                .orders
                .get(&dm_link::Table::Type)
                .map_or(&[][..], Vec::as_slice),
            world_name_default: world_name_default.clone(),
        }
        .shared_lists();
        drop(lists_timer);
        // The contributors depend on the lists alone (each source is compared with the session's held one when built), so
        // a request that reuses the lists reuses its contributors whole: no class is visited.
        let mut built = false;
        let class_contributors = lists.link_contributors.get_or_init(|| {
            built = true;
            class_string_contributors(&lists, &previous, sources.len())
        });
        sources.extend(class_contributors.iter().cloned());
        dm_profile::detail_note(format_args!(
            "detail link.class_strings: classes={} headers={} configuration={} statics={} contributors={} ({})",
            lists.classes.len(),
            lists.headers.len(),
            lists.configuration.len(),
            lists.statics.len(),
            class_contributors.len(),
            if built { "built" } else { "kept with the lists" },
        ));
    }
    // The session's contributor map is shared with `previous` until here: released before the session writes it.
    drop(previous);
    let tables = link_sources::link_tables(
        inventory,
        sources,
        &units,
        bindings,
        executor.map_or(1, |executor| executor.workers()),
    )?;
    if backend == crate::cold::Backend::Compatibility {
        // Validate once and retain images certified for these exact current inputs.
        let image_profile = dm_profile::stage("linking.current_images");
        let _image_detail = dm_profile::detail_timer("link.current_images");
        current_images::issue(
            &mut units,
            &mut helpers,
            &mut initializers,
            &tables,
            executor,
        )?;
        drop(image_profile);
    }
    Ok(FrozenBatch {
        units,
        tables,
        helpers,
        initializers,
    })
}
/// The link contributors of the class string lists: one per class (its strings and its list rows, lane 12; classes with
/// strings first, in listing order, then classes that only write lists, in path order), then the side lists, headers,
/// configuration and statics. `first` is the position of the first one among the request's contributors.
fn class_string_contributors(
    lists: &crate::class_projection::string_demands::ClassStringLists,
    previous: &link_sources::PreviousOrder,
    first: usize,
) -> Arc<[dm_link::session::Contributor]> {
    let mut sources = Vec::with_capacity(lists.classes.len() + lists.class_lists.len() + 4);
    let class_slots: std::collections::HashMap<SymbolId, &Arc<[u32]>> =
        lists.class_lists.iter().map(|(path, slots)| (*path, slots)).collect();
    let no_slots: Arc<[u32]> = Arc::from(Vec::new());
    let no_strings: Arc<[Arc<[u8]>]> = Arc::from(Vec::new());
    let mut class_source = |sources: &mut Vec<dm_link::session::Contributor>,
                            path: SymbolId,
                            strings: &Arc<[Arc<[u8]>]>,
                            slots: &Arc<[u32]>| {
        let id = dm_link::session::ContributorId::Keyed(Key::Type(path));
        let source = previous.reuse(
            first + sources.len(),
            id,
            Arc::new(link_sources::ClassLinkSource {
                path,
                strings: Arc::clone(strings),
                lists: Arc::clone(slots),
            }),
        );
        sources.push(dm_link::session::Contributor { id, source });
    };
    let mut with_strings = std::collections::HashSet::new();
    for (path, strings) in &lists.classes {
        with_strings.insert(*path);
        class_source(&mut sources, *path, strings, class_slots.get(path).copied().unwrap_or(&no_slots));
    }
    for (path, slots) in &lists.class_lists {
        if !with_strings.contains(path) {
            class_source(&mut sources, *path, &no_strings, slots);
        }
    }
    sources.push(dm_link::session::Contributor {
        id: dm_link::session::ContributorId::Base(4),
        source: Arc::new(link_sources::SideListSource {
            lists: Arc::clone(&lists.side_lists),
        }),
    });
    for (base, strings) in [(1, &lists.headers), (2, &lists.configuration), (3, &lists.statics)] {
        sources.push(dm_link::session::Contributor {
            id: dm_link::session::ContributorId::Base(base),
            source: Arc::new(link_sources::StringListSource {
                strings: Arc::clone(strings),
            }),
        });
    }
    sources.into()
}
fn procedure_content(
    lowered: &LoweredUnit,
    code: Arc<dm_ir::SymbolicCode>,
) -> dm_link::EntryContent {
    let procedure = &lowered.code.procedure;
    procedure_content_fields(
        lowered.abi.as_deref(),
        &lowered.metadata,
        procedure.local_count,
        &procedure.local_names,
        &procedure.argument_names,
        &procedure.argument_type_flags,
        &procedure.argument_value_sources,
        code,
    )
}
#[allow(clippy::too_many_arguments)]
fn procedure_content_fields(
    abi: Option<&crate::procedure_policy::PreparedAbi>,
    metadata: &dm_ir::ProcedureMetadata,
    local_count: u32,
    local_names: &[String],
    argument_names: &[String],
    argument_type_flags: &[u32],
    value_sources: &[u32],
    code: Arc<dm_ir::SymbolicCode>,
) -> dm_link::EntryContent {
    let mut prefix = b"dm-frozen-procedure-v2\0".to_vec();
    match abi {
        None => prefix.push(0),
        Some(abi) => {
            prefix.push(1);
            let encoded = abi.canonical_bytes();
            prefix.extend_from_slice(&(encoded.len() as u64).to_le_bytes());
            prefix.extend_from_slice(&encoded);
        }
    }
    let metadata = metadata.canonical_bytes();
    prefix.extend_from_slice(&(code.canonical_len() as u64).to_le_bytes());
    let mut bytes = Vec::new();
    bytes.extend_from_slice(&(metadata.len() as u64).to_le_bytes());
    bytes.extend_from_slice(&metadata);
    bytes.extend_from_slice(&local_count.to_le_bytes());
    for names in [local_names, argument_names] {
        bytes.extend_from_slice(&(names.len() as u64).to_le_bytes());
        for name in names {
            bytes.extend_from_slice(&(name.len() as u64).to_le_bytes());
            bytes.extend_from_slice(name.as_bytes());
        }
    }
    for values in [argument_type_flags, value_sources] {
        bytes.extend_from_slice(&(values.len() as u64).to_le_bytes());
        for value in values {
            bytes.extend_from_slice(&value.to_le_bytes());
        }
    }
    dm_link::EntryContent::symbolic(prefix.into(), code, bytes.into())
}
fn unit_reference(identity: UnitIdentity) -> SymRef {
    match identity.namespace {
        Namespace::Proc => SymRef::Proc {
            owner: identity.owner,
            name: identity.name,
            occurrence: identity.occurrence,
        },
        Namespace::Verb => SymRef::Verb {
            owner: identity.owner,
            name: identity.name,
            occurrence: identity.occurrence,
        },
    }
}
pub(crate) fn unit_key(identity: UnitIdentity) -> Key {
    match identity.namespace {
        Namespace::Proc => Key::Proc {
            owner: identity.owner,
            name: identity.name,
            occurrence: identity.occurrence,
        },
        Namespace::Verb => Key::Verb {
            owner: identity.owner,
            name: identity.name,
            occurrence: identity.occurrence,
        },
    }
}

/// Request-local exact byte interning. Conflicting hash identities are retained
/// for the linker's existing collision diagnostics, never silently coalesced.
struct StringInventory {
    spellings: std::collections::HashMap<SymbolId, Arc<[u8]>>,
    content: std::collections::HashMap<SymbolId, Arc<[u8]>>,
}
impl StringInventory {
    fn new(inventory: &LinkInventory) -> Self {
        Self {
            spellings: inventory
                .spelling_iter()
                .map(|(id, bytes)| (id, Arc::clone(bytes)))
                .collect(),
            content: inventory
                .entry_iter()
                .filter_map(|entry| match entry.key {
                    Key::String(id) => Some((id, entry.content.shared_bytes())),
                    _ => None,
                })
                .collect(),
        }
    }
    fn append_spelling(&mut self, inventory: &mut LinkInventory, id: SymbolId, bytes: &[u8]) {
        if self
            .spellings
            .get(&id)
            .is_some_and(|old| old.as_ref() == bytes)
        {
            return;
        }
        let bytes: Arc<[u8]> = Arc::from(bytes);
        self.spellings
            .entry(id)
            .or_insert_with(|| Arc::clone(&bytes));
        inventory.spellings.push((id, bytes));
    }
    fn append(&mut self, inventory: &mut LinkInventory, id: SymbolId, bytes: &[u8]) {
        let spelling_needed = self
            .spellings
            .get(&id)
            .is_none_or(|old| old.as_ref() != bytes);
        let content_needed = self
            .content
            .get(&id)
            .is_none_or(|old| old.as_ref() != bytes);
        if !spelling_needed && !content_needed {
            return;
        }
        let bytes: Arc<[u8]> = Arc::from(bytes);
        if spelling_needed {
            self.spellings
                .entry(id)
                .or_insert_with(|| Arc::clone(&bytes));
            inventory.spellings.push((id, Arc::clone(&bytes)));
        }
        if content_needed {
            self.content.entry(id).or_insert_with(|| Arc::clone(&bytes));
            inventory.entries.push(Entry {
                key: Key::String(id),
                content: bytes.into(),
            });
        }
    }
}
fn append_debug_inventory(
    origins: &impl crate::debug_sources::OriginAccess,
    inventory: &mut LinkInventory,
    strings: &mut StringInventory,
) {
    // Lines retain separate debug origins, but identical path spellings need
    // only one inventory entry. Compare the full spelling, never just its hash.
    let mut paths = std::collections::HashSet::new();
    for origin in origins.iter() {
        if !paths.insert(origin.semantic_path.as_ref()) {
            continue;
        }
        let symbol = SymbolId::of(origin.semantic_path);
        strings.append(inventory, symbol, origin.semantic_path.as_bytes());
    }
}
pub fn helper_key(owner: UnitIdentity, argument: u32) -> Key {
    Key::ArgumentSource {
        owner: owner.owner,
        name: owner.name,
        verb: owner.namespace == Namespace::Verb,
        occurrence: owner.occurrence,
        argument,
    }
}
/// The link key of variable record `slot` of the frame of procedure-table row `owner` (a procedure, a helper or an
/// initializer): a content digest of the owner key, so the key stays small and is the same in every request
/// (incremental_core.md, lane 11, N1). The digest covers the whole owner identity; equal-content checks of the link guard
/// the record's name.
pub(crate) fn local_variable_key(owner: Key, slot: u32) -> Key {
    Key::LocalVariable {
        procedure: procedure_digest(owner),
        slot,
    }
}
/// Which list of a procedure-table row a `Key::ListRow` names (lane 11, N2).
pub(crate) const CODE_LIST: u32 = 0;
pub(crate) const LOCALS_LIST: u32 = 1;
pub(crate) const ARGUMENTS_LIST: u32 = 2;
/// The link key of list `slot` (`CODE_LIST`, `LOCALS_LIST`, `ARGUMENTS_LIST`) of procedure-table row `owner`.
pub(crate) fn procedure_list_key(owner: Key, slot: u32) -> Key {
    Key::ListRow {
        owner: procedure_digest(owner),
        slot,
    }
}
/// The content of a procedure list's link row: which list it is (its words are bound by composition).
pub(crate) fn procedure_list_content(slot: u32) -> dm_link::EntryContent {
    let mut content = b"dm-procedure-list-v1\0".to_vec();
    content.extend_from_slice(&slot.to_le_bytes());
    std::sync::Arc::<[u8]>::from(content).into()
}
/// Which list a class-side `Key::ListRow` names (lane 12, N2 second part): a class record's verb list
/// (`lists_and_procs[0]`), procedure list (`[1]`), initial values (`[3]`), declarations (`[4]`) and builtin overrides; the
/// world's procedure list (owner `ClassListOwner::World`, slot `PROC_LIST`) and the shared variable footer
/// (`ClassListOwner::Footer`, slot `FOOTER_LIST`). The slot numbers are the class record's field numbers where it has one.
pub(crate) const VERB_LIST: u32 = 0;
pub(crate) const PROC_LIST: u32 = 1;
pub(crate) const INITIAL_VALUES_LIST: u32 = 3;
pub(crate) const DECLARATIONS_LIST: u32 = 4;
pub(crate) const OVERRIDES_LIST: u32 = 6;
pub(crate) const FOOTER_LIST: u32 = 7;
/// The owner of a class-side list row: one key, one writer, one row (lane 12).
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub(crate) enum ClassListOwner {
    /// A class record, by path (`Key::Type(path)`).
    Class(SymbolId),
    /// The world record (its procedure list).
    World,
    /// The shared variable declaration footer.
    Footer,
}
/// The link key of class-side list `slot` of `owner`: a content digest of the owner in its own domain (procedure-table
/// digests use tags 1-7), so the key is the same in every request and never meets a procedure list's key.
pub(crate) fn class_list_key(owner: ClassListOwner, slot: u32) -> Key {
    let mut bytes = Vec::with_capacity(16);
    match owner {
        ClassListOwner::Class(path) => {
            bytes.extend_from_slice(&16u64.to_le_bytes());
            bytes.extend_from_slice(&path.bits().to_le_bytes());
        }
        ClassListOwner::World => bytes.extend_from_slice(&17u64.to_le_bytes()),
        ClassListOwner::Footer => bytes.extend_from_slice(&18u64.to_le_bytes()),
    }
    Key::ListRow {
        owner: xxhash_rust::xxh3::xxh3_128(&bytes),
        slot,
    }
}
/// The content of a class-side list's link row: which list it is (its words are bound by composition).
pub(crate) fn class_list_content(slot: u32) -> dm_link::EntryContent {
    let mut content = b"dm-class-list-v1\0".to_vec();
    content.extend_from_slice(&slot.to_le_bytes());
    std::sync::Arc::<[u8]>::from(content).into()
}
/// A 128-bit content digest of a procedure-table key (procedure, verb, helper or initializer), the owner part of the keys
/// of its variable records and list rows.
fn procedure_digest(owner: Key) -> u128 {
    let mut bytes = Vec::with_capacity(48);
    let mut word = |value: u64| bytes.extend_from_slice(&value.to_le_bytes());
    match owner {
        Key::Proc { owner, name, occurrence } => {
            word(1);
            word(owner.bits());
            word(name.bits());
            word(u64::from(occurrence));
        }
        Key::Verb { owner, name, occurrence } => {
            word(2);
            word(owner.bits());
            word(name.bits());
            word(u64::from(occurrence));
        }
        Key::ArgumentSource { owner, name, verb, occurrence, argument } => {
            word(3);
            word(owner.bits());
            word(name.bits());
            word(u64::from(verb));
            word(u64::from(occurrence));
            word(u64::from(argument));
        }
        Key::Initializer(identity) => match identity {
            dm_link::InitializerIdentity::Global => word(4),
            dm_link::InitializerIdentity::Class(owner) => {
                word(5);
                word(owner.bits());
            }
            dm_link::InitializerIdentity::Map { source, descriptor } => {
                word(6);
                word(source as u64);
                word((source >> 64) as u64);
                word(u64::from(descriptor));
            }
            dm_link::InitializerIdentity::Modified(alias) => {
                word(7);
                word(alias.bits());
            }
        },
        other => unreachable!("variable records and procedure lists belong to procedure-table rows, not {other:?}"),
    }
    xxhash_rust::xxh3::xxh3_128(&bytes)
}
/// The content of a frame variable record's link row: its name (the row's only input besides its position).
pub(crate) fn local_variable_content(name: &str) -> dm_link::EntryContent {
    let mut content = b"dm-local-variable-v1\0".to_vec();
    content.extend_from_slice(name.as_bytes());
    std::sync::Arc::<[u8]>::from(content).into()
}
trait InventorySink {
    fn string(&mut self, id: SymbolId, bytes: &[u8]);
    fn slot(&mut self, alias: SlotAlias);
}
pub(crate) mod debug_strip;
mod image_pool;
mod current_images;
mod freezing;
mod link_sources;
pub(crate) use link_sources::string_rows;
mod initializer_contribution;
pub(crate) mod latest_image;
mod wire_image;
pub(crate) use initializer_contribution::InitializerEncoding;
#[cfg(test)]
mod helper_reuse_tests;
pub(crate) mod origin_roster;
mod parallel;
mod prepared_contribution;
pub(crate) use prepared_contribution::{freeze_appended, freeze_existing};
pub(crate) mod procedure_artifact;
mod procedure_order;
mod string_order;
pub use prepared_contribution::{
    link_prepared_artifact_tables, link_prepared_artifact_tables_on_executor,
    link_prepared_artifact_tables_on_executor_with_bindings, prepare_contribution,
    PreparedContribution, PreparedModifiedSeed, ReusableProcedureArtifact,
};
pub(crate) use prepared_contribution::{link_prepared_units_on_executor_with_bindings, PreparedPatchRecord};
pub(crate) use freezing::UnitOrder;
pub(crate) use procedure_artifact::patch::{Footprint, FOOTPRINT_NAMES};

#[cfg(test)]
#[path = "symbolic_tests.rs"]
mod tests;

/// Position-bearing code kept with a retained output (see `crate::retained_output`):
/// an initializer procedure whose debug lines must follow a line shift.
#[derive(Clone)]
pub(crate) struct PositionedCode {
    pub key: Key,
    frozen: Arc<FrozenProc>,
    origins: crate::debug_sources::FrozenDebugOrigins,
    image_owner: Arc<latest_image::LatestImage>,
}
impl PositionedCode {
    /// The debug lines this code carries, as (semantic path, line).
    pub(crate) fn origin_lines(&self) -> impl Iterator<Item = (Arc<str>, u32)> {
        self.origins
            .to_owned_origins()
            .entries
            .into_iter()
            .map(|origin| (origin.semantic_path, origin.line))
    }
    /// Whether this code links a resource whose content key is in `contents`.
    pub(crate) fn reads_resource(&self, contents: &std::collections::BTreeMap<u128, u128>) -> bool {
        self.frozen
            .code()
            .relocations()
            .any(|relocation| matches!(relocation.reference, dm_ir::SymRef::Resource(content) if contents.contains_key(&content)))
    }
    /// Relink with every debug line mapped through `shift(path, line)`.
    /// `None` when no line moves (the retained code list is still exact);
    /// otherwise the new words and this code with its shifted origins, which
    /// the next patch must start from.
    pub(crate) fn relink_shifted(
        &self,
        tables: &LinkTables,
        mobs: &dm_link::MobBindings,
        shift: &dyn Fn(&str, u32) -> u32,
    ) -> Result<Option<(Arc<Vec<u32>>, Self)>, IntegrationError> {
        let mut origins = self.origins.to_owned_origins();
        let mut moved = false;
        for origin in &mut origins.entries {
            let line = shift(&origin.semantic_path, origin.line);
            moved |= line != origin.line;
            origin.line = line;
        }
        if !moved {
            return Ok(None);
        }
        let origins: crate::debug_sources::FrozenDebugOrigins = origins.into();
        let image = tables
            .link_from(self.frozen.code(), &origins)
            .map_err(IntegrationError::Link)?;
        let words = latest_image::LatestImage::wire_image(
            &self.image_owner,
            image,
            self.frozen.code(),
            tables,
            mobs,
        )?
        .words;
        Ok(Some((
            words,
            Self {
                key: self.key,
                frozen: Arc::clone(&self.frozen),
                origins,
                image_owner: Arc::clone(&self.image_owner),
            },
        )))
    }
}
/// The initializer procedures of a retained output as stored data: each one's symbolic code (words, relocations and labels,
/// checked again by the independent decoder grammar when restored) and its debug origins. Restoring rebuilds the same
/// `PositionedCode`, so a patch that moves lines relinks initializers of a restored output exactly as of a live one.
#[derive(Default, serde::Serialize, serde::Deserialize)]
pub(crate) struct PositionedList {
    paths: Vec<String>,
    codes: Vec<StoredCode>,
}
#[derive(serde::Serialize, serde::Deserialize)]
struct StoredCode {
    key: Key,
    words: Vec<u32>,
    /// `(offset, reference, packed value tag)`.
    relocations: Vec<(u32, SymRef, Option<u8>)>,
    labels: Vec<Option<u32>>,
    /// `(path position, line)` of each origin entry, in order.
    origins: Vec<(u32, u32)>,
}
impl PositionedList {
    pub(crate) fn of(codes: &[PositionedCode]) -> Self {
        let mut paths: Vec<String> = Vec::new();
        let mut at: std::collections::HashMap<Arc<str>, u32> = std::collections::HashMap::new();
        let codes = codes
            .iter()
            .map(|code| {
                let symbolic = code.frozen.code();
                StoredCode {
                    key: code.key,
                    words: symbolic.words().into_owned(),
                    relocations: symbolic
                        .relocations()
                        .map(|site| {
                            let tag = match site.encoding {
                                dm_ir::RelocationEncoding::Direct => None,
                                dm_ir::RelocationEncoding::PackedValue24 { tag } => Some(tag),
                            };
                            (site.offset, site.reference, tag)
                        })
                        .collect(),
                    labels: code.frozen.labels().to_vec(),
                    origins: code
                        .origins
                        .to_owned_origins()
                        .entries
                        .into_iter()
                        .map(|origin| {
                            let next = paths.len() as u32;
                            let id = *at.entry(Arc::clone(&origin.semantic_path)).or_insert_with(|| {
                                paths.push(origin.semantic_path.to_string());
                                next
                            });
                            (id, origin.line)
                        })
                        .collect(),
                }
            })
            .collect();
        Self { paths, codes }
    }
    /// The codes, or `None` when any stored one is not valid code.
    pub(crate) fn restore(self) -> Option<Vec<PositionedCode>> {
        let paths: Vec<Arc<str>> = self.paths.iter().map(|path| Arc::from(path.as_str())).collect();
        self.codes
            .into_iter()
            .map(|stored| {
                let relocations = stored
                    .relocations
                    .into_iter()
                    .map(|(offset, reference, tag)| dm_ir::Relocation {
                        offset,
                        reference,
                        encoding: match tag {
                            None => dm_ir::RelocationEncoding::Direct,
                            Some(tag) => dm_ir::RelocationEncoding::PackedValue24 { tag },
                        },
                    })
                    .collect();
                let code = dm_ir::SymbolicCode::new(stored.words, relocations).ok()?;
                let frozen = FrozenProc::restore(code, stored.labels).ok()?;
                let origins = crate::debug_sources::DebugOrigins {
                    entries: stored
                        .origins
                        .into_iter()
                        .map(|(path, line)| {
                            Some(crate::debug_sources::DebugOrigin {
                                semantic_path: Arc::clone(paths.get(path as usize)?),
                                line,
                            })
                        })
                        .collect::<Option<Vec<_>>>()?,
                };
                Some(PositionedCode {
                    key: stored.key,
                    frozen: Arc::new(frozen),
                    origins: origins.into(),
                    image_owner: Arc::new(latest_image::LatestImage::default()),
                })
            })
            .collect()
    }
}
impl FrozenBatch {
    pub(crate) fn initializer_patch_code(&self) -> Vec<PositionedCode> {
        self.initializers
            .iter()
            .map(|unit| PositionedCode {
                key: Key::Initializer(unit.identity),
                frozen: Arc::clone(&unit.frozen),
                origins: unit.debug_origins.clone(),
                image_owner: Arc::clone(&unit.image_owner),
            })
            .collect()
    }
}
