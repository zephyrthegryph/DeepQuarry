//! Immutable source class/member projection for the cold writer. Wire allocation
//! remains separate: instance declarations are variable records, shared fields
//! additionally acquire VM footer slots, and field selectors remain strings.
use crate::initializer_policy::DefaultValue;
mod callbacks;
pub(crate) mod class_lists;
mod field_placements;
pub use field_placements::FieldPlacements;
mod class_roster;
pub(crate) mod header_recipes;
mod headers;
pub use header_recipes::HeaderRecipes;
pub(crate) mod member_contribution;
pub(crate) mod retained;
mod type_construction;
pub(crate) mod type_roster;
pub(crate) use class_roster::MaterializedClassRoster;
pub use retained::ClassProjections;
mod method_roster;
mod methods;
mod variable_records;
pub(crate) use variable_records::{VariableRecord, VariableRecordRoster};
mod routing;
pub(crate) mod string_demands;
pub use callbacks::materialize_callback_flags;
use dm_ir::{SemanticValue, SymbolId, SymbolicExpression};
use dm_link::Key;
use dm_tree::{DefinitionMode, MemberKind, OccurrenceId, Target, TreeSnapshot};
pub(super) use headers::finalize_headers_retained;
use std::{
    collections::{BTreeMap, HashMap, HashSet},
    sync::Arc,
};

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ProjectionError {
    IdentityMismatch,
    InvalidOccurrence(OccurrenceId),
    IncompleteOrder,
    MissingMember,
    OpaqueField { owner: SymbolId, name: SymbolId },
    Unsupported(String),
    Evaluation(String),
    SourceError { field: usize, message: String },
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TypeProjection {
    pub path: SymbolId,
    pub parent: Option<SymbolId>,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FieldRole {
    Declaration,
    Assignment,
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FieldProjection {
    pub owner: SymbolId,
    pub declaring_owner: SymbolId,
    pub name: SymbolId,
    pub role: FieldRole,
    /// Backend declaration flags, distinct from source modifier bits.
    pub wire_flags: Option<u32>,
    pub intrinsic: bool,
    pub shared: bool,
    pub value: DefaultValue,
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ProcedureChain {
    pub owner: SymbolId,
    pub name: SymbolId,
    pub verb: bool,
    pub entries: Arc<[Key]>,
}
#[derive(Clone, Debug)]
pub struct ClassProjection {
    pub(crate) source_features: dm_codegen_byond::SourceFeatures,
    pub(crate) type_construction: Arc<type_construction::TypeConstruction>,
    pub(crate) variable_records: std::sync::OnceLock<Arc<VariableRecordRoster>>,
    /// Current source binding is excluded from retained semantic field payloads.
    pub field_placements: FieldPlacements,
    /// Exact source occurrence mode for physical proc/verb namespace paths.
    pub procedure_declarations: Arc<BTreeMap<Key, bool>>,
    pub shared_slot_order: Arc<[Key]>,
    pub procedure_statics: Arc<[ProcedureStaticProjection]>,
    pub runtime_writes: Arc<[(usize, dm_link::InitializerIdentity)]>,
    pub tree_identity: u128,
    pub occurrence_count: usize,
    pub types: Arc<[TypeProjection]>,
    /// Original occurrence order; writer emits formal declarations separately
    /// from assignment records, retaining each ordered assignment.
    pub fields: Arc<[Arc<FieldProjection>]>,
    pub chains: Arc<[ProcedureChain]>,
    /// Current authored method encounter order, normalized for BYOND membership.
    /// Independent of hashed linker table indexes and semantic super chains.
    pub procedure_membership: Arc<[Key]>,
}
/// The part of a projection that composition writes rows from (everything but the source locations of diagnostics, the
/// type-construction memo and the derived variable roster, and the identities `owned::validate_projected` checks): a
/// retained copy of Arcs, compared with the next request's projection by `same` (Arc identity first, then content).
#[derive(Clone)]
pub(crate) struct ProjectionOutput {
    source_features: dm_codegen_byond::SourceFeatures,
    procedure_declarations: Arc<BTreeMap<Key, bool>>,
    procedure_statics: Arc<[ProcedureStaticProjection]>,
    runtime_writes: Arc<[(usize, dm_link::InitializerIdentity)]>,
    types: Arc<[TypeProjection]>,
    fields: Arc<[Arc<FieldProjection>]>,
    chains: Arc<[ProcedureChain]>,
    procedure_membership: Arc<[Key]>,
}
impl ProjectionOutput {
    /// The classes whose own projection entries differ between `self` (retained) and `current`: a type added, removed or
    /// given another parent, and every owner whose fields differ; a reparented class's descendants join (their headers
    /// inherit through it). `Err(part)` when a part that is not per class differs (`difference`'s names), or a class's
    /// procedure declarations differ (not composed over a set yet), or chains or membership differ outside the set.
    pub(crate) fn class_set(
        &self,
        current: &Self,
        symbols: &dm_ir::SymbolTable,
    ) -> Result<std::collections::BTreeSet<SymbolId>, String> {
        // Names a symbol in a refusal (the log is how a decline is read).
        let named = |id: SymbolId| symbols.text(id).map_or_else(|| format!("{id:?}"), str::to_string);
        let key_named = |key: Option<Key>| match key {
            Some(Key::Proc { owner, name, occurrence }) => format!("{}/proc/{}#{occurrence}", named(owner), named(name)),
            Some(Key::Verb { owner, name, occurrence }) => format!("{}/verb/{}#{occurrence}", named(owner), named(name)),
            other => format!("{other:?}"),
        };
        fn same<T: ?Sized + PartialEq>(a: &Arc<T>, b: &Arc<T>) -> bool {
            Arc::ptr_eq(a, b) || **a == **b
        }
        if self.source_features != current.source_features {
            return Err("source features".into());
        }
        for (equal, part) in [
            // Source ordinals number every initializer of the program (a type added before one shifts them); the
            // composition writes neither, so these compare without them.
            (
                same(&self.procedure_statics, &current.procedure_statics)
                    || self.procedure_statics.len() == current.procedure_statics.len()
                        && self.procedure_statics.iter().zip(current.procedure_statics.iter()).all(|(a, b)| {
                            a.identity == b.identity && a.wire_flags == b.wire_flags && a.value == b.value
                        }),
                "procedure statics",
            ),
            (
                same(&self.runtime_writes, &current.runtime_writes)
                    || self.runtime_writes.iter().map(|(_, identity)| identity).eq(current
                        .runtime_writes
                        .iter()
                        .map(|(_, identity)| identity)),
                "runtime writes",
            ),
        ] {
            if !equal {
                return Err(part.into());
            }
        }
        let mut set = std::collections::BTreeSet::new();
        if !same(&self.types, &current.types) {
            let old: HashMap<SymbolId, Option<SymbolId>> = self.types.iter().map(|ty| (ty.path, ty.parent)).collect();
            let new: HashMap<SymbolId, Option<SymbolId>> =
                current.types.iter().map(|ty| (ty.path, ty.parent)).collect();
            let mut reparented = Vec::new();
            for (path, parent) in &new {
                match old.get(path) {
                    None => {
                        set.insert(*path);
                    }
                    Some(before) if before != parent => {
                        set.insert(*path);
                        reparented.push(*path);
                    }
                    Some(_) => {}
                }
            }
            for path in old.keys().filter(|path| !new.contains_key(path)) {
                set.insert(*path);
            }
            if !reparented.is_empty() {
                let mut children: HashMap<SymbolId, Vec<SymbolId>> = HashMap::new();
                for ty in current.types.iter() {
                    if let Some(parent) = ty.parent {
                        children.entry(parent).or_default().push(ty.path);
                    }
                }
                while let Some(path) = reparented.pop() {
                    for &child in children.get(&path).into_iter().flatten() {
                        if set.insert(child) {
                            reparented.push(child);
                        }
                    }
                }
            }
        }
        if !same(&self.fields, &current.fields) {
            fn by_owner(fields: &[Arc<FieldProjection>]) -> HashMap<SymbolId, Vec<&FieldProjection>> {
                let mut owners: HashMap<SymbolId, Vec<&FieldProjection>> = HashMap::new();
                for field in fields {
                    owners.entry(field.owner).or_default().push(field);
                }
                owners
            }
            let old = by_owner(&self.fields);
            let new = by_owner(&current.fields);
            for (owner, fields) in &new {
                if old.get(owner) != Some(fields) {
                    set.insert(*owner);
                }
            }
            for owner in old.keys().filter(|owner| !new.contains_key(owner)) {
                set.insert(*owner);
            }
        }
        // Procedure chains outside the set must be the same, in order (a set class's own chains are written with its
        // procedure lists; the membership they order is compared per owner below).
        if !same(&self.chains, &current.chains) {
            let outside = |chains: &Arc<[ProcedureChain]>| {
                chains.iter().filter(|chain| !set.contains(&chain.owner)).cloned().collect::<Vec<_>>()
            };
            let (old, new) = (outside(&self.chains), outside(&current.chains));
            if old != new {
                let at = old.iter().zip(&new).position(|(a, b)| a != b).unwrap_or(old.len().min(new.len()));
                let name = |chain: Option<&ProcedureChain>| {
                    chain.map(|chain| {
                        format!(
                            "{} {} {} ({} entries)",
                            named(chain.owner),
                            if chain.verb { "verb" } else { "proc" },
                            named(chain.name),
                            chain.entries.len()
                        )
                    })
                };
                return Err(format!(
                    "procedure chains: {} against {} outside the set, first difference at {at}: {:?} against {:?}",
                    old.len(),
                    new.len(),
                    name(old.get(at)),
                    name(new.get(at))
                ));
            }
        }
        // A procedure's declaration mode is part of its row's frame (`frame_contribution`), which the delta writes only
        // for the rows the link marks dirty and for procedures added (`composition::delta`, which admits an added one only
        // when its class is of the set): a declaration added there is written; any other difference composes in full
        // (named, with whether its owner is in the set).
        if !same(&self.procedure_declarations, &current.procedure_declarations) {
            let added_in_set = |key: &Key| {
                !self.procedure_declarations.contains_key(key)
                    && matches!(key, Key::Proc { owner, .. } | Key::Verb { owner, .. } if set.contains(owner))
            };
            let differs = self
                .procedure_declarations
                .iter()
                .find(|(key, mode)| current.procedure_declarations.get(*key) != Some(*mode))
                .or_else(|| {
                    current
                        .procedure_declarations
                        .iter()
                        .find(|(key, mode)| self.procedure_declarations.get(*key) != Some(*mode) && !added_in_set(key))
                })
                .map(|(key, _)| *key);
            if let Some(differs) = differs {
                let owner = match differs {
                    Key::Proc { owner, .. } | Key::Verb { owner, .. } => Some(owner),
                    _ => None,
                };
                return Err(format!(
                    "procedure declarations: {} against {} keys, first difference {} (its owner in the set: {})",
                    self.procedure_declarations.len(),
                    current.procedure_declarations.len(),
                    key_named(Some(differs)),
                    owner.is_some_and(|owner| set.contains(&owner))
                ));
            }
        }
        // Membership is written as one procedure list per owner (`methods::procedure_membership`): outside the set each
        // owner's list must be the same, in order (the encounter order across owners is not written).
        if !same(&self.procedure_membership, &current.procedure_membership) {
            let outside = |order: &Arc<[Key]>| {
                let mut lists: BTreeMap<(SymbolId, bool), Vec<Key>> = BTreeMap::new();
                for &key in order.iter() {
                    let (owner, verb) = match key {
                        Key::Proc { owner, .. } => (owner, false),
                        Key::Verb { owner, .. } => (owner, true),
                        _ => (SymbolId::of("/"), false),
                    };
                    if !set.contains(&owner) {
                        lists.entry((owner, verb)).or_default().push(key);
                    }
                }
                lists
            };
            let (old, new) = (outside(&self.procedure_membership), outside(&current.procedure_membership));
            if old != new {
                let first = old
                    .keys()
                    .chain(new.keys())
                    .find(|owner| old.get(*owner) != new.get(*owner))
                    .copied();
                return Err(format!(
                    "procedure membership: owner {} differs outside the set",
                    first.map_or_else(|| "?".into(), |(owner, verb)| format!("{} (verbs: {verb})", named(owner)))
                ));
            }
        }
        // The shared slot order is the footer's order: a class set lays the footer out again from it
        // (`materialize_members_scoped`), so it is not compared here.
        Ok(set)
    }
}
impl ClassProjection {
    pub(crate) fn output(&self) -> ProjectionOutput {
        ProjectionOutput {
            source_features: self.source_features,
            procedure_declarations: Arc::clone(&self.procedure_declarations),
            procedure_statics: Arc::clone(&self.procedure_statics),
            runtime_writes: Arc::clone(&self.runtime_writes),
            types: Arc::clone(&self.types),
            fields: Arc::clone(&self.fields),
            chains: Arc::clone(&self.chains),
            procedure_membership: Arc::clone(&self.procedure_membership),
        }
    }
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ProcedureStaticProjection {
    pub identity: dm_ir::ProcedureStaticIdentity,
    pub wire_flags: u32,
    pub value: DefaultValue,
    pub source_ordinal: usize,
}
/// Evaluator reads only a captured immutable resolver/configuration. Dynamic
/// initializers must use initializer artifacts; failures are not replaced by0.
pub trait CapturedFieldEvaluator {
    fn evaluate(
        &self,
        owner: SymbolId,
        value: &SymbolicExpression,
    ) -> Result<SemanticValue, String>;
}
pub(crate) fn wire_flags(flags: u32, owner: SymbolId) -> Result<(u32, bool), ProjectionError> {
    if flags & !15 != 0 {
        return Err(ProjectionError::Unsupported(
            "unknown source variable modifiers".into(),
        ));
    }
    let shared = owner == SymbolId::of("/") || flags & 11 != 0;
    let flags = (if flags & 2 != 0 {
        3
    } else if shared {
        1
    } else {
        0
    }) | (flags & 4);
    Ok((flags, shared))
}
pub fn project(
    source: &TreeSnapshot,
    order: &[OccurrenceId],
    evaluator: &dyn CapturedFieldEvaluator,
) -> Result<ClassProjection, ProjectionError> {
    project_inner(source, order, evaluator, None, None, None)
}
pub fn project_classified(
    source: &TreeSnapshot,
    order: &[OccurrenceId],
    plan: &dm_tree::initializers::InitializerPlan,
    classified: &crate::initializer_policy::ClassifiedInitializers,
    units: &[crate::initializer_lowering::LoweredInitializerUnit],
) -> Result<ClassProjection, ProjectionError> {
    project_classified_with_artifacts(source, order, plan, classified, units, None)
}
pub fn project_classified_with_artifacts(
    source: &TreeSnapshot,
    order: &[OccurrenceId],
    plan: &dm_tree::initializers::InitializerPlan,
    classified: &crate::initializer_policy::ClassifiedInitializers,
    units: &[crate::initializer_lowering::LoweredInitializerUnit],
    artifacts: Option<&ClassProjections>,
) -> Result<ClassProjection, ProjectionError> {
    struct NoEvaluation;
    impl CapturedFieldEvaluator for NoEvaluation {
        fn evaluate(&self, _: SymbolId, _: &SymbolicExpression) -> Result<SemanticValue, String> {
            Err("classified source default is absent".into())
        }
    }
    if plan.source.tree.identity() != source.tree.identity() {
        return Err(ProjectionError::IdentityMismatch);
    }
    let phase = dm_profile::detail_timer("init.projection.admit_ledger");
    let ledger = crate::class_initialization::admit_lowered_borrowed(plan, classified, units)
        .map_err(ProjectionError::Unsupported)?;
    drop(phase);
    let mut projection = project_inner(
        source,
        order,
        &NoEvaluation,
        Some(ledger.as_slice()),
        artifacts,
        Some(&NoEvaluation),
    )?;
    for write in &classified.writes {
        projection.source_features.union(write.source_features);
    }
    let mut statics = Vec::new();
    for default in &ledger {
        if let dm_tree::initializers::InitializerOriginKind::ProcedureStatic { identity, .. } =
            &default.origin_kind
        {
            let write = plan
                .writes
                .get(default.source_ordinal)
                .ok_or(ProjectionError::MissingMember)?;
            let flags = write.declaration_flags.ok_or_else(|| {
                ProjectionError::Unsupported("static modifier knowledge missing".into())
            })?;
            let (flags, shared) = wire_flags(flags, identity.procedure.owner)?;
            if !shared {
                return Err(ProjectionError::Unsupported(
                    "procedure static lacks shared storage modifiers".into(),
                ));
            }
            statics.push(ProcedureStaticProjection {
                identity: *identity,
                wire_flags: flags,
                value: default.value.clone(),
                source_ordinal: default.source_ordinal,
            });
        }
    }
    projection.procedure_statics = statics.into();
    let mut order = Vec::new();
    let mut seen = std::collections::BTreeSet::new();
    for default in &ledger {
        let write = &plan.writes[default.source_ordinal];
        let key = match &default.origin_kind {
            dm_tree::initializers::InitializerOriginKind::ProcedureStatic { identity, .. } => {
                Some(Key::ProcedureStatic(*identity))
            }
            dm_tree::initializers::InitializerOriginKind::Declaration(member)
                if source
                    .tree
                    .member(*member)
                    .is_some_and(|member| member.definition == DefinitionMode::Declare) =>
            {
                match write.target {
                    dm_ir::InitializerTarget::Shared { owner, name, .. } => {
                        Some(Key::Variable { owner, name })
                    }
                    _ => None,
                }
            }
            _ => None,
        };
        if let Some(key) = key {
            if seen.insert(key) {
                order.push(key);
            }
        }
    }
    projection.shared_slot_order = order.into();
    Ok(projection)
}
fn project_inner(
    source: &TreeSnapshot,
    order: &[OccurrenceId],
    evaluator: &dyn CapturedFieldEvaluator,
    defaults: Option<&[crate::class_initialization::BorrowedDefault<'_>]>,
    artifacts: Option<&ClassProjections>,
    // The same evaluator, when it may be shared across threads to compute missed owners in parallel.
    parallel: Option<&(dyn CapturedFieldEvaluator + Sync)>,
) -> Result<ClassProjection, ProjectionError> {
    let mut method_request = artifacts.map(ClassProjections::begin_methods);
    if source.tree.identity() != source.occurrences.tree_identity() {
        return Err(ProjectionError::IdentityMismatch);
    }
    let occurrences = source.occurrences.source_order();
    if occurrences.len() != order.len() {
        return Err(ProjectionError::IncompleteOrder);
    }
    let tree = &source.tree;
    let phase = dm_profile::detail_timer("init.projection.types");
    let (types, type_construction) = match artifacts {
        Some(artifacts) => {
            let issued = artifacts.types.obtain(tree);
            (issued.types.clone(), issued.construction.clone())
        }
        None => (type_roster::produce(tree.types()), Default::default()),
    };
    drop(phase);
    let phase = dm_profile::detail_timer("init.projection.default_index");
    // Each occurrence once, by occurrence id (dense in source order).
    let mut seen = vec![false; occurrences.len()];
    let mut fields = Vec::new();
    let mut field_placements = FieldPlacements::default();
    // Each occurrence's default by occurrence id (dense in source order): an array slot per occurrence, no hashing.
    let mut default_index: Vec<Option<&DefaultValue>> = vec![None; occurrences.len()];
    for value in defaults.into_iter().flat_map(|ledger| ledger.iter()).filter(|value| {
        matches!(
            value.origin_kind,
            dm_tree::initializers::InitializerOriginKind::Declaration(_)
        )
    }) {
        if let Some(slot) = default_index.get_mut(value.occurrence.0 as usize) {
            *slot = Some(value.value);
        }
    }
    let mut retention = artifacts
        .filter(|_| defaults.is_some())
        .and_then(|store| store.begin(source, order, &default_index));
    if let (Some(request), Some(parallel)) = (retention.as_mut(), parallel) {
        let _phase = dm_profile::detail_timer("init.projection.prefetch");
        request.prefetch(tree, parallel);
    }
    let mut method_inputs = Vec::new();
    drop(phase);
    let phase = dm_profile::detail_timer("init.projection.members");
    for &id in order {
        match seen.get_mut(id.0 as usize) {
            Some(seen) if !*seen => *seen = true,
            Some(_) => return Err(ProjectionError::IncompleteOrder),
            None => return Err(ProjectionError::InvalidOccurrence(id)),
        }
        let occurrence = source
            .occurrences
            .get(id)
            .ok_or(ProjectionError::InvalidOccurrence(id))?;
        let placement = member_contribution::CurrentPlacement { occurrence };
        let Target::Member(member_id) = placement.occurrence.target else {
            continue;
        };
        let contribution = match retention.as_mut() {
            Some(request) => request.produce(
                tree,
                member_id,
                default_index.get(id.0 as usize).copied().flatten(),
                evaluator,
            )?,
            None => member_contribution::produce(
                tree,
                member_id,
                default_index.get(id.0 as usize).copied().flatten(),
                defaults.is_some(),
                evaluator,
            )?,
        };
        match contribution {
            member_contribution::MemberContribution::Field(field) => {
                field_placements.push(fields.len(), id, &field);
                fields.push(field);
            }
            member_contribution::MemberContribution::Procedure {
                owner,
                name,
                verb,
                key,
                declared,
            } => {
                let input = method_roster::MethodInput {
                    owner,
                    name,
                    verb,
                    key,
                    declared,
                };
                match method_request.as_mut() {
                    Some(request) => request.push(input),
                    None => method_inputs.push(input),
                }
            }
        }
    }
    drop(phase);
    let phase = dm_profile::detail_timer("init.projection.retention_finish");
    let retained = retention.is_some();
    if let Some(request) = retention {
        request.finish();
    }
    drop(phase);
    if let (true, Some(store)) = (retained, artifacts) {
        use std::sync::atomic::Ordering::Relaxed;
        crate::daemon_eprintln!(
            "native init projection: {} owners kept from the store, {} recomputed, {} declined; {} occurrences placed, {} fields",
            store.hits.load(Relaxed),
            store.recomputed.load(Relaxed),
            store.declined.load(Relaxed),
            order.len(),
            fields.len(),
        );
    }
    let phase = dm_profile::detail_timer("init.projection.methods");
    let methods = match method_request {
        Some(request) => request.finish(),
        None => Arc::new(method_roster::MethodRoster::produce(method_inputs)),
    };
    drop(phase);
    Ok(ClassProjection {
        source_features: Default::default(),
        type_construction,
        variable_records: Default::default(),
        field_placements,
        procedure_declarations: Arc::clone(&methods.declarations),
        shared_slot_order: fields
            .iter()
            .filter(|field| field.role == FieldRole::Declaration && field.shared)
            .map(|field| Key::Variable {
                owner: field.owner,
                name: field.name,
            })
            .collect::<Vec<_>>()
            .into(),
        procedure_statics: Arc::from([]),
        runtime_writes: defaults
            .into_iter()
            .flat_map(|ledger| ledger.iter())
            .filter(|value| value.runtime)
            .map(|value| (value.source_ordinal, value.initializer))
            .collect::<Vec<_>>()
            .into(),
        tree_identity: tree.identity(),
        occurrence_count: occurrences.len(),
        types,
        fields: fields.into(),
        chains: Arc::clone(&methods.chains),
        procedure_membership: Arc::clone(&methods.membership),
    })
}

/// Materialize source type records from their actual parent's pinned/native ABI.
/// This stage writes only type skeletons. Field defaults, proc chains and world
/// metadata are separate mandatory stages, never implicitly reported complete.
/// Canonical type IDs come from LinkTables and are checked against retained paths.
pub fn materialize_types(
    dmb: &mut byond_dmb::dmb::Dmb,
    projection: &ClassProjection,
    tables: &dm_link::LinkTables,
    symbols: &dm_ir::SymbolTable,
) -> Result<(), ProjectionError> {
    let mut strings = crate::composition::StringIndex::build(dmb)
        .map_err(|e| ProjectionError::Unsupported(format!("type strings {e:?}")))?;
    materialize_types_with_strings(dmb, projection, tables, symbols, &mut strings)
}

pub(crate) fn materialize_types_with_strings(
    dmb: &mut byond_dmb::dmb::Dmb,
    projection: &ClassProjection,
    tables: &dm_link::LinkTables,
    symbols: &dm_ir::SymbolTable,
    strings: &mut crate::composition::StringIndex,
) -> Result<(), ProjectionError> {
    materialize_types_with_roster(dmb, projection, tables, symbols, strings).map(|_| ())
}
pub(crate) fn materialize_types_with_roster(
    dmb: &mut byond_dmb::dmb::Dmb,
    projection: &ClassProjection,
    tables: &dm_link::LinkTables,
    symbols: &dm_ir::SymbolTable,
    strings: &mut crate::composition::StringIndex,
) -> Result<MaterializedClassRoster, ProjectionError> {
    use byond_dmb::{dmb::Class, ids::NONE};
    let spelling = |symbol| {
        symbols.text(symbol).ok_or_else(|| {
            ProjectionError::Unsupported(format!("missing type spelling {symbol:?}"))
        })
    };
    let mut retained = HashMap::new();
    // A slot whose path is NONE is a placeholder the composer left for a source class
    // (engine classes are renumbered into the class table order before materialization).
    let placeholders: HashSet<u32> = dmb
        .classes
        .iter()
        .enumerate()
        .filter(|(_, class)| class.path_string_id() == NONE)
        .map(|(index, _)| index as u32)
        .collect();
    for (index, class) in dmb.classes.iter().enumerate() {
        if placeholders.contains(&(index as u32)) {
            continue;
        }
        let bytes = dmb
            .string(class.path_string_id())
            .ok_or_else(|| ProjectionError::Unsupported("retained class path missing".into()))?;
        let symbol = SymbolId::of_bytes(bytes);
        if spelling(symbol)?.as_bytes() != bytes || retained.insert(symbol, index as u32).is_some()
        {
            return Err(ProjectionError::Unsupported(
                "ambiguous retained class identity".into(),
            ));
        }
    }
    let mut planned = BTreeMap::new();
    let mut type_ids = retained.clone();
    for ty in projection.types.iter() {
        let path = spelling(ty.path)?;
        if routing::separate_type_record(ty.path) {
            continue;
        }
        let index = tables
            .index(Key::Type(ty.path))
            .or_else(|| retained.get(&ty.path).copied())
            .ok_or_else(|| ProjectionError::Unsupported(format!("unbound type {path}")))?;
        if let Some(&retained_index) = retained.get(&ty.path) {
            if index != retained_index {
                return Err(ProjectionError::Unsupported(
                    "canonical engine type remap".into(),
                ));
            }
            let expected_parent = match ty.parent {
                None => NONE,
                Some(parent) if spelling(parent)? == "/" => NONE,
                Some(parent) => tables
                    .index(Key::Type(parent))
                    .or_else(|| retained.get(&parent).copied())
                    .ok_or_else(|| {
                        ProjectionError::Unsupported("unbound retained class parent".into())
                    })?,
            };
            // Authored parent_type changes the parent edge, not the retained
            // engine class identity or its opaque native header metadata.
            // Apply before cloning retained prototypes for fresh descendants.
            dmb.classes[retained_index as usize].initial_ids[1] = expected_parent;
            continue;
        }
        if ((index as usize) < dmb.classes.len() && !placeholders.contains(&index))
            || index == NONE
            || planned.insert(index, ty).is_some()
        {
            return Err(ProjectionError::Unsupported(
                "source class index collides with retained/sentinel record".into(),
            ));
        }
        type_ids.insert(ty.path, index);
    }
    for (ordinal, &index) in planned
        .keys()
        .filter(|index| !placeholders.contains(index))
        .enumerate()
    {
        if index as usize != dmb.classes.len() + ordinal {
            return Err(ProjectionError::Unsupported(
                "noncontiguous canonical class indexes".into(),
            ));
        }
    }

    let mut constructed: BTreeMap<u32, Class> = BTreeMap::new();
    let mut image_family = HashSet::new();
    if let Some(&image) = retained.get(&SymbolId::of("/image")) {
        image_family.insert(image);
        loop {
            let before = image_family.len();
            for (id, class) in dmb.classes.iter().enumerate() {
                if image_family.contains(&class.initial_ids[1]) {
                    image_family.insert(id as u32);
                }
            }
            if image_family.len() == before {
                break;
            }
        }
    }
    let parents = planned.iter().map(|(&index, ty)| {
        let parent = ty
                .parent
                .and_then(|symbol| type_ids.get(&symbol).copied())
                .ok_or_else(|| {
                    ProjectionError::Unsupported(format!("unproven source class parent ABI: class={}, index={index}, semantic_parent={:?}",
                        spelling(ty.path).unwrap_or("<unknown>"),
                        ty.parent.and_then(|parent| symbols.text(parent))))
                })?;
        Ok((index, parent))
    }).collect::<Result<BTreeMap<_, _>, ProjectionError>>()?;
    for wave in projection
        .type_construction
        .waves(&planned, &parents, &|index: u32| !planned.contains_key(&index))?
    {
        for index in wave {
            let ty = planned[&index];
            let parent = parents[&index];
            let mut record = constructed
                .get(&parent)
                .or_else(|| dmb.classes.get(parent as usize))
                .ok_or_else(|| {
                    ProjectionError::Unsupported("unavailable parent class record".into())
                })?
                .clone();
            let image = image_family.contains(&parent);
            reset_skeleton(&mut record, spelling(ty.path)?, parent, image, dmb, strings)?;
            if image {
                image_family.insert(index);
            }
            constructed.insert(index, record);
        }
    }
    if let Some(unfilled) = placeholders.iter().find(|index| !constructed.contains_key(index)) {
        return Err(ProjectionError::Unsupported(format!(
            "class table row {unfilled} has no source class"
        )));
    }
    for (index, record) in constructed {
        if placeholders.contains(&index) {
            dmb.classes[index as usize] = record;
        } else {
            dmb.classes.push(record);
        }
    }
    Ok(MaterializedClassRoster::issued(type_ids))
}

/// A composition over a class set (composition from the delta, `composition/delta.rs`): the member and header writers
/// write only `owners`' records and lists; every other class keeps its retained declaration records and header recipe.
pub(crate) struct ClassScope<'a> {
    pub owners: &'a std::collections::BTreeSet<SymbolId>,
    /// The retained composition's declaration records (`FieldRecords`).
    pub declarations: &'a FieldRecords,
    /// The retained composition's header recipes by class slot.
    pub recipes: &'a HashMap<u32, Arc<header_recipes::HeaderRecipe>>,
}
/// The class roster of a model whose classes are all composed (composition from the delta): every class key's slot.
pub(crate) fn roster_of_tables(tables: &dm_link::LinkTables) -> MaterializedClassRoster {
    MaterializedClassRoster::issued(
        tables
            .iter_assignments()
            .filter_map(|(key, index)| match key {
                Key::Type(path) => Some((path, index)),
                _ => None,
            })
            .collect(),
    )
}
pub(crate) use headers::{finalize_headers_scoped, ClassRecipes};
/// Why the member and header writers cannot compose over `set` (None: they can): a set holding the root, the world,
/// the savefile or a client configuration owner (written by the whole-model writers `materialize_members_scoped` skips),
/// or a class with a shared field (the variable footer is the whole model's).
pub(crate) fn scope_refusal(
    projection: &ClassProjection,
    tables: &dm_link::LinkTables,
    set: &std::collections::BTreeSet<SymbolId>,
) -> Result<Option<String>, ProjectionError> {
    for special in ["/", "/world", "/savefile"] {
        if set.contains(&SymbolId::of(special)) {
            return Ok(Some(format!("{special} is in the class set")));
        }
    }
    if routing::client_configuration_order(projection, tables)?.iter().any(|owner| set.contains(owner)) {
        return Ok(Some("a client configuration owner is in the class set".into()));
    }
    if projection.fields.iter().any(|field| field.shared && set.contains(&field.owner)) {
        return Ok(Some("a class of the set has a shared field".into()));
    }
    Ok(None)
}
/// A source class's own part of its starting record (the rest is its nearest engine ancestor's): its path, parent,
/// display name and letter (DreamMaker 516.1687 gives source subclasses of /image and /mutable_appearance a null name
/// and text: production build 59 records, fixtures/native_compiler/image_defaults; authored assignments are applied by
/// the common writers), and no lists.
fn reset_skeleton(
    record: &mut byond_dmb::dmb::Class,
    path: &str,
    parent: u32,
    image: bool,
    dmb: &mut byond_dmb::dmb::Dmb,
    strings: &mut crate::composition::StringIndex,
) -> Result<(), ProjectionError> {
    use byond_dmb::ids::NONE;
    let display = path.rsplit('/').next().unwrap_or(path).replace('_', " ");
    let letter = display.chars().take(1).collect::<String>();
    record.initial_ids[0] = strings
        .intern(dmb, path.as_bytes())
        .map_err(|e| ProjectionError::Unsupported(format!("type path {e:?}")))?;
    record.initial_ids[1] = parent;
    if image {
        record.initial_ids[2] = NONE;
        record.text = NONE;
    } else {
        record.initial_ids[2] = strings
            .intern(dmb, display.as_bytes())
            .map_err(|e| ProjectionError::Unsupported(format!("type display {e:?}")))?;
        record.text = strings
            .intern(dmb, letter.as_bytes())
            .map_err(|e| ProjectionError::Unsupported(format!("type letter {e:?}")))?;
    }
    record.lists_and_procs = [NONE; 6];
    record.overrides = NONE;
    Ok(())
}
/// The starting record of source class `path` in a composition over a class set, as `materialize_types_with_roster`
/// constructs it: the record of its nearest engine ancestor (`engine`: the engine image's records by path; a record's
/// only class reference is its parent, which `reset_skeleton` sets) with the class's own part.
pub(crate) fn class_skeleton(
    engine: &byond_dmb::dmb::Dmb,
    engine_paths: &HashMap<&[u8], usize>,
    dmb: &mut byond_dmb::dmb::Dmb,
    parents: &HashMap<SymbolId, Option<SymbolId>>,
    tables: &dm_link::LinkTables,
    symbols: &dm_ir::SymbolTable,
    strings: &mut crate::composition::StringIndex,
    path: SymbolId,
) -> Result<byond_dmb::dmb::Class, ProjectionError> {
    use byond_dmb::ids::NONE;
    let spelling = |symbol| {
        symbols
            .text(symbol)
            .ok_or_else(|| ProjectionError::Unsupported(format!("missing type spelling {symbol:?}")))
    };
    let parent_path = parents
        .get(&path)
        .copied()
        .flatten()
        .ok_or_else(|| ProjectionError::Unsupported("a set class has no parent".into()))?;
    let parent = if spelling(parent_path)? == "/" {
        NONE
    } else {
        tables
            .index(Key::Type(parent_path))
            .ok_or_else(|| ProjectionError::Unsupported("unbound set class parent".into()))?
    };
    // The nearest engine ancestor: source classes are never engine records.
    let mut at = Some(parent_path);
    let mut base = None;
    while let Some(ancestor) = at {
        if let Some(&index) = engine_paths.get(spelling(ancestor)?.as_bytes()) {
            base = Some(index);
            break;
        }
        at = parents.get(&ancestor).copied().flatten();
    }
    let base = base.ok_or_else(|| ProjectionError::Unsupported("a set class has no engine ancestor".into()))?;
    // The image family as `materialize_types_with_roster` finds it: /image and every engine class below it.
    let mut image = false;
    let mut walk = Some(base);
    let mut steps = 0;
    while let Some(index) = walk {
        let record = engine.classes.get(index).ok_or(ProjectionError::MissingMember)?;
        if engine.string(record.path_string_id()) == Some(b"/image".as_slice()) {
            image = true;
            break;
        }
        steps += 1;
        if steps > engine.classes.len() {
            return Err(ProjectionError::Unsupported("cyclic engine class ancestry".into()));
        }
        walk = (record.initial_ids[1] != NONE).then_some(record.initial_ids[1] as usize);
    }
    let mut record = engine.classes[base].clone();
    reset_skeleton(&mut record, spelling(path)?, parent, image, dmb, strings)?;
    Ok(record)
}
#[path = "class_projection/members.rs"]
mod members;
pub use members::materialize_members;
pub(crate) use members::{materialize_members_scoped, materialize_members_with_roster};
pub(crate) use members::FieldRecords;
pub(crate) use members::plain_scalar_record;

fn encoded_constant(kind: u8, value: u32) -> Result<Vec<u32>, ProjectionError> {
    if kind != 42 && value > 0x00ff_ffff {
        return Err(ProjectionError::Unsupported(
            "constant ID exceeds packed24".into(),
        ));
    }
    let operand = if kind == 42 {
        byond_dmb::operands::Value {
            tag_word: 42,
            data_word: value >> 16,
            extra_word: Some(value & 0xffff),
        }
    } else {
        byond_dmb::operands::Value {
            tag_word: u32::from(kind) | ((value >> 16) << 8),
            data_word: value & 0xffff,
            extra_word: None,
        }
    };
    Ok(operand.encode())
}
/// Runtime-family tags must be proved by the captured resolver/target schema;
/// modifiers/aliases cannot be inferred from the type path spelling alone.
pub trait TypeValuePolicy {
    /// Captured semantic content key; a dense resource ID is allocated later by
    /// the shared linker. Runtime CRC and class IDs are different namespaces.
    fn resource_key(&self, _path: SymbolId) -> Result<Key, ProjectionError> {
        Err(ProjectionError::Unsupported(
            "resource content domain was not captured".into(),
        ))
    }
    /// Mob-table identity is a separate domain from class-table identity.
    fn mob_index(&self, _path: SymbolId) -> Result<u32, ProjectionError> {
        Err(ProjectionError::Unsupported(
            "mob table inventory was not captured".into(),
        ))
    }
    fn resource_index(&self, _path: SymbolId) -> Result<u32, ProjectionError> {
        Err(ProjectionError::Unsupported(
            "resource domain was not captured".into(),
        ))
    }
    fn tag(&self, path: SymbolId) -> Result<u8, ProjectionError>;
    /// `world.name` when the source does not set it: DreamMaker names the world after the project file.
    fn world_name_default(&self) -> Option<Arc<[u8]>> {
        None
    }
    /// A retained copy of every answer this policy gives (`crate::composition::OutputIdentity`); None: not comparable.
    fn output_identity(&self) -> Option<Box<dyn crate::composition::OutputIdentity>> {
        None
    }
}

fn client_header_directives(
    fields: &[Arc<FieldProjection>],
    owner_order: &[SymbolId],
    symbols: &dm_ir::SymbolTable,
) -> Result<Vec<crate::client_projection::Directive>, ProjectionError> {
    let mut by_owner: HashMap<SymbolId, Vec<&FieldProjection>> = HashMap::new();
    for field in fields.iter().filter(|field| field.intrinsic) {
        by_owner.entry(field.owner).or_default().push(field);
    }
    let mut directives = Vec::new();
    for owner in owner_order {
        for field in by_owner.get(owner).into_iter().flatten() {
            let name = symbols.text(field.name).ok_or_else(|| {
                ProjectionError::Unsupported("client field spelling missing".into())
            })?;
            if !crate::client_projection::is_header_field(name) {
                continue;
            }
            let DefaultValue::Scalar(value) = &field.value else {
                return Err(ProjectionError::Unsupported(
                    "client header requires scalar default".into(),
                ));
            };
            if let Some(directive) = crate::client_projection::project(name, value)
                .map_err(|error| ProjectionError::Unsupported(format!("client policy {error:?}")))?
            {
                directives.push(directive);
            }
        }
    }
    Ok(directives)
}

/// Preserve the old sorted readiness waves, including string-intern order,
/// without rescanning every pending class at each inheritance depth.
/// `retained`: whether a class index is a record the model already holds.
fn class_construction_waves(
    parents: &BTreeMap<u32, u32>,
    retained: impl Fn(u32) -> bool,
) -> Result<Vec<Vec<u32>>, ProjectionError> {
    let mut children: BTreeMap<u32, Vec<u32>> = BTreeMap::new();
    let mut ready = Vec::new();
    for (&index, &parent) in parents {
        if retained(parent) {
            ready.push(index);
        } else if parents.contains_key(&parent) {
            children.entry(parent).or_default().push(index);
        } else {
            return Err(ProjectionError::Unsupported(
                "cyclic/unavailable parent class records".into(),
            ));
        }
    }
    let mut waves = Vec::new();
    let mut count = 0;
    while !ready.is_empty() {
        // Children of different parents interleave by assigned wire index.
        ready.sort_unstable();
        let mut next = Vec::new();
        for &index in &ready {
            if let Some(entries) = children.remove(&index) {
                next.extend(entries);
            }
        }
        count += ready.len();
        waves.push(ready);
        ready = next;
    }
    if count != parents.len() {
        return Err(ProjectionError::Unsupported(
            "cyclic/unavailable parent class records".into(),
        ));
    }
    Ok(waves)
}

#[cfg(test)]
mod construction_order_tests {
    use super::*;

    #[test]
    fn readiness_waves_preserve_forward_parent_and_branch_index_order() {
        // Allocation index order differs from dependency order; children of
        // separate parents interleave in the second wave.
        let parents = BTreeMap::from([(2, 6), (3, 5), (4, 6), (5, 0), (6, 1), (7, 2)]);
        assert_eq!(
            class_construction_waves(&parents, |index| (index as usize) < 2).unwrap(),
            vec![vec![5, 6], vec![2, 3, 4], vec![7]]
        );
    }

    #[test]
    fn deep_chains_construct_once_and_unavailable_or_cycles_fail() {
        let parents = (1..=4096).map(|index| (index, index - 1)).collect();
        let waves = class_construction_waves(&parents, |index| (index as usize) < 1).unwrap();
        assert_eq!(waves.len(), 4096);
        assert!(waves
            .iter()
            .enumerate()
            .all(|(i, wave)| wave == &vec![i as u32 + 1]));
        assert!(class_construction_waves(&BTreeMap::from([(1, 2), (2, 1)]), |index| (index as usize) < 1).is_err());
        assert!(class_construction_waves(&BTreeMap::from([(1, 8)]), |index| (index as usize) < 1).is_err());
    }
}

#[cfg(test)]
#[path = "class_projection_tests.rs"]
mod tests;

#[cfg(test)]
#[path = "class_projection/image_header_tests.rs"]
mod image_header_tests;
#[cfg(test)]
#[path = "class_projection/shared_writer_tests.rs"]
mod shared_writer_tests;

#[cfg(test)]
#[path = "class_projection/shared_tmp_tests.rs"]
mod shared_tmp_tests;

/// Whether a callable name sets class or header callback flags.
pub(crate) fn recognizes_callback(name: dm_ir::SymbolId) -> bool {
    callbacks::recognizes_callback(name)
}
