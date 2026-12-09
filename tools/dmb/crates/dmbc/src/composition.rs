//! Deterministic DMB composition from pinned engine records, resolved native
//! declarations, initializers and linked procedure images. Current-image
//! certificates share linker validation with feature discovery; custom and
//! changed images retain the independent decoder path.
use crate::{lowering::Namespace, symbolic::FrozenBatch};
use byond_dmb::{
    dmb::{DmString, Dmb, Proc, Variable},
    ids::NONE,
};
use dm_codegen_byond::procedure_abi::Category;
use dm_ir::{SymbolId, SymbolTable};
use dm_link::Key;
use std::{
    collections::{BTreeMap, BTreeSet, HashMap, HashSet},
    io,
};

#[derive(Debug)]
pub enum CompositionError {
    Decode(io::Error),
    SourceError(crate::lowering::LoweringDiagnostic),
    Unsupported(String),
    MissingSymbol(SymbolId),
    InvalidBinding(Key, u32),
    NonContiguous(String),
    Link(crate::symbolic::IntegrationError),
}
/// Captured non-text records join the same generation before final encoding.
/// Implementations verify source closure and return every exact linker key they
/// attached; the composer rejects dropped keys and unattached map initializers.
pub trait NonTextOutputStage {
    fn required_types(&self) -> Vec<SymbolId> {
        Vec::new()
    }
    fn validate_source(&self, frontend: &dm_tree::frontend::ColdFrontend) -> Result<(), String>;
    fn apply(&self, dmb: &mut Dmb, batch: &FrozenBatch) -> Result<BTreeSet<Key>, String>;
    /// A digest of the resource contents this stage archives (None: no resources). Initializer code links resources by
    /// content key and its stage reuse does not read the resources through the answer table, so its key includes this.
    fn resource_contents(&self) -> Option<u128> {
        None
    }
    /// Every archived resource alias as (content key, name), in archive order: the names the `.rsc` carries
    /// (the runtime's image names a resource by the first alias of its content).
    fn resource_names(&self) -> Vec<(u128, SymbolId)> {
        Vec::new()
    }
    /// A retained copy of everything `apply` writes the output from besides the batch and the model (maps, descriptors,
    /// resource rows, skin, modified instances), compared with the next request's: equal identities write equal rows,
    /// so a composition from the delta need not apply the stage again (`delta.rs`). None: not comparable (full path).
    fn output_identity(&self) -> Option<Box<dyn OutputIdentity>> {
        None
    }
}
/// A request input's retained output identity (`NonTextOutputStage::output_identity`,
/// `TypeValuePolicy::output_identity`): plain data, compared exactly with the next request's.
pub trait OutputIdentity: Send + Sync {
    /// The first part that differs (its name), None when the identities are equal.
    fn difference(&self, other: &dyn OutputIdentity) -> Option<String>;
    fn as_any(&self) -> &dyn std::any::Any;
    fn same(&self, other: &dyn OutputIdentity) -> bool {
        self.difference(other).is_none()
    }
    /// The first part that differs for anything but the classes of `set` (a composition over a class set, `delta.rs`);
    /// an identity without per-class parts compares whole.
    fn difference_outside(&self, other: &dyn OutputIdentity, set: &BTreeSet<SymbolId>) -> Option<String> {
        let _ = set;
        self.difference(other)
    }
}
struct ValueIdentity<T>(&'static str, T);
impl<T: PartialEq + Send + Sync + 'static> OutputIdentity for ValueIdentity<T> {
    fn difference(&self, other: &dyn OutputIdentity) -> Option<String> {
        match other.as_any().downcast_ref::<Self>() {
            Some(other) if other.1 == self.1 => None,
            Some(_) => Some(self.0.to_string()),
            None => Some(format!("{} (another kind)", self.0)),
        }
    }
    fn as_any(&self) -> &dyn std::any::Any {
        self
    }
}
/// The identity of a value compared by `PartialEq`, named `name` in a difference.
pub fn output_identity<T: PartialEq + Send + Sync + 'static>(name: &'static str, value: T) -> Box<dyn OutputIdentity> {
    Box::new(ValueIdentity(name, value))
}
/// An identity of named parts, each compared on its own (the first that differs is named).
pub struct PartsIdentity(pub Vec<Box<dyn OutputIdentity>>);
impl OutputIdentity for PartsIdentity {
    fn difference(&self, other: &dyn OutputIdentity) -> Option<String> {
        let Some(other) = other.as_any().downcast_ref::<Self>() else {
            return Some("parts (another kind)".into());
        };
        if self.0.len() != other.0.len() {
            return Some("part count".into());
        }
        self.0.iter().zip(&other.0).find_map(|(a, b)| a.difference(b.as_ref()))
    }
    fn difference_outside(&self, other: &dyn OutputIdentity, set: &BTreeSet<SymbolId>) -> Option<String> {
        let Some(other) = other.as_any().downcast_ref::<Self>() else {
            return Some("parts (another kind)".into());
        };
        if self.0.len() != other.0.len() {
            return Some("part count".into());
        }
        self.0.iter().zip(&other.0).find_map(|(a, b)| a.difference_outside(b.as_ref(), set))
    }
    fn as_any(&self) -> &dyn std::any::Any {
        self
    }
}
/// The classes a stage writes rows for by their answers (a modified instance's runtime type): equal lists compare
/// equal, and outside a class set they must also name no class of the set (its answers may have changed).
pub struct ClassesRead(pub &'static str, pub Vec<SymbolId>);
impl OutputIdentity for ClassesRead {
    fn difference(&self, other: &dyn OutputIdentity) -> Option<String> {
        match other.as_any().downcast_ref::<Self>() {
            Some(other) if other.1 == self.1 => None,
            _ => Some(self.0.to_string()),
        }
    }
    fn difference_outside(&self, other: &dyn OutputIdentity, set: &BTreeSet<SymbolId>) -> Option<String> {
        self.difference(other).or_else(|| {
            self.1.iter().any(|class| set.contains(class)).then(|| format!("{} (a class of the set)", self.0))
        })
    }
    fn as_any(&self) -> &dyn std::any::Any {
        self
    }
}
fn unsupported(message: impl Into<String>) -> CompositionError {
    CompositionError::Unsupported(message.into())
}
fn text(symbols: &SymbolTable, id: SymbolId) -> Result<&str, CompositionError> {
    symbols.text(id).ok_or(CompositionError::MissingSymbol(id))
}
fn proc_path(
    symbols: &SymbolTable,
    owner: SymbolId,
    name: SymbolId,
    namespace: Namespace,
    declared: bool,
) -> Result<String, CompositionError> {
    let owner = text(symbols, owner)?;
    let name = text(symbols, name)?;
    let namespace = match namespace {
        Namespace::Proc => "proc",
        Namespace::Verb => "verb",
    };
    Ok(if owner == "/" {
        format!("/{namespace}/{name}")
    } else if declared {
        format!("{owner}/{namespace}/{name}")
    } else {
        // Physical namespace membership records the source declaration form.
        // Implicit overrides are callable methods but are excluded by
        // typesof("/owner/proc"). Symbolic keys still retain their namespace.
        format!("{owner}/{name}")
    })
}
/// The class table follows the linker's order (DreamMaker's, `class_inventory`): move each
/// engine class from its template row to its assigned index, leaving placeholder rows (path
/// NONE) for the source classes materialization writes.
pub(crate) fn renumber_engine_classes(
    dmb: &mut Dmb,
    tables: &dm_link::LinkTables,
    _symbols: &SymbolTable,
) -> Result<(), CompositionError> {
    let mut map = Vec::with_capacity(dmb.classes.len());
    for class in &dmb.classes {
        let path = dmb
            .string(class.path_string_id())
            .ok_or_else(|| unsupported("engine class path missing"))?;
        map.push(tables.index(Key::Type(SymbolId::of_bytes(path))));
    }
    // A program that binds no engine class (bounded fixtures) keeps the template rows.
    if map.iter().all(Option::is_none) {
        return Ok(());
    }
    let map: Vec<u32> = map
        .into_iter()
        .collect::<Option<_>>()
        .ok_or_else(|| unsupported("engine class has no class index"))?;
    if map.iter().enumerate().all(|(old, &new)| old as u32 == new) {
        return Ok(());
    }
    let len = tables
        .iter_assignments()
        .filter(|(key, _)| matches!(key, Key::Type(_)))
        .map(|(_, index)| index as usize + 1)
        .max()
        .unwrap_or(0)
        .max(dmb.classes.len());
    let mut placeholder = dmb.classes.first().cloned().ok_or_else(|| unsupported("engine has no classes"))?;
    placeholder.initial_ids[0] = byond_dmb::ids::NONE;
    dmb.renumber_classes(&map, len, &placeholder)
        .map_err(|error| unsupported(format!("engine class renumbering: {error}")))
}
/// The link's class order as the model's (`Dmb::class_order`): class slot to written position.
pub(crate) fn class_order_of(tables: &dm_link::LinkTables) -> Result<byond_dmb::dmb::ClassOrder, CompositionError> {
    byond_dmb::dmb::ClassOrder::from_shared(tables.class_order())
        .map_err(|error| unsupported(format!("class order: {error}")))
}
/// Every retained linker binding is checked against the pinned wire artifact.
/// VM Global operands index `Dmb.variables`; the footer only orders declarations.
fn validate_binding(
    dmb: &Dmb,
    key: Key,
    index: u32,
    symbols: &SymbolTable,
    content: Option<&[u8]>,
) -> Result<(), CompositionError> {
    let valid = match key {
        Key::BuiltinGlobalVars => dmb.variables.get(index as usize).is_some_and(|record| {
            record.kind == 82
                && record.value == 0
                && dmb.string(record.name) == Some(b"vars".as_slice())
        }),
        Key::String(_) => dmb.string(index) == content && content.is_some(),
        Key::Type(symbol) => {
            dmb.classes
                .get(index as usize)
                .and_then(|class| dmb.string(class.path_string_id()))
                == Some(text(symbols, symbol)?.as_bytes())
        }
        Key::Proc {
            owner,
            name,
            occurrence: 0,
        } => retained_named_procedure(dmb, symbols, owner, name, index, false)?,
        Key::Verb {
            owner,
            name,
            occurrence: 0,
        } => retained_named_procedure(dmb, symbols, owner, name, index, true)?,
        Key::Variable { owner, name } if text(symbols, owner)? == "/" => {
            dmb.variables
                .get(index as usize)
                .and_then(|record| dmb.string(record.name))
                == Some(text(symbols, name)?.as_bytes())
        }
        _ => return Err(unsupported(format!("unproven retained binding {key:?}"))),
    };
    if valid {
        Ok(())
    } else {
        Err(CompositionError::InvalidBinding(key, index))
    }
}
/// Engine member names may be bare rather than qualified procedure paths. The
/// captured owner's procedure/verb list proves ownership independently of that
/// spelling; accepting only a matching bare name would conflate owners.
fn retained_named_procedure(
    dmb: &Dmb,
    symbols: &SymbolTable,
    owner: SymbolId,
    name: SymbolId,
    index: u32,
    verb: bool,
) -> Result<bool, CompositionError> {
    let owner_text = text(symbols, owner)?;
    let name_text = text(symbols, name)?;
    let list = if owner_text == "/" && !verb {
        Some(dmb.world.proc_list_id())
    } else {
        dmb.classes
            .iter()
            .find(|class| dmb.string(class.path_string_id()) == Some(owner_text.as_bytes()))
            .map(|class| {
                if verb {
                    class.verb_list_id()
                } else {
                    class.proc_list_id()
                }
            })
    };
    let owned = list
        .and_then(|list| dmb.lists.get(list as usize))
        .is_some_and(|list| list.contains(&index));
    let namespace = if verb { "verb" } else { "proc" };
    let qualified = format!(
        "{}/{namespace}/{name_text}",
        owner_text.trim_end_matches('/')
    );
    let implicit_path = format!("{}/{name_text}", owner_text.trim_end_matches('/'));
    let actual = dmb
        .procs
        .get(index as usize)
        .and_then(|proc| dmb.string(proc.strings[0]));
    Ok(owned
        && (actual == Some(name_text.as_bytes())
            || actual == Some(qualified.as_bytes())
            || actual == Some(implicit_path.as_bytes())))
}
pub(crate) fn append_list(
    dmb: &mut Dmb,
    words: impl Into<std::sync::Arc<Vec<u32>>>,
) -> Result<u32, CompositionError> {
    let next = u32::try_from(dmb.lists.len()).map_err(|_| unsupported("list count overflow"))?;
    if dm_link::is_reserved_table_index(dm_link::Table::List, next) {
        dmb.lists.push(Vec::new());
    }
    let id = u32::try_from(dmb.lists.len()).map_err(|_| unsupported("list count overflow"))?;
    dmb.lists.push_shared(words.into());
    Ok(id)
}
mod strings;
pub(crate) use strings::StringIndex;

/// Validate the complete source declaration admission before composing a program.
/// The artifact-only entry below does not claim it consumed a source program.
pub fn validate_global_program(
    frontend: &dm_tree::frontend::ColdFrontend,
) -> Result<(), CompositionError> {
    if frontend
        .plan
        .items
        .iter()
        .any(|item| matches!(item, dm_preprocess::regions::OrderedItem::NonText { .. }))
    {
        return Err(unsupported("source maps and skins are not admitted"));
    }
    fn admit<'a>(
        items: impl IntoIterator<Item = dm_tree::frontend::ItemView<'a>>,
    ) -> Result<(), CompositionError> {
        for item in items {
            match item.kind() {
                dm_syntax::ItemKind::Proc => {}
                dm_syntax::ItemKind::Type
                    if matches!(item.header().trim(), "/" | "proc" | "/proc") =>
                {
                    admit(item.children())?
                }
                _ => {
                    return Err(unsupported(format!(
                        "source declaration not admitted: {}",
                        item.header()
                    )));
                }
            }
        }
        Ok(())
    }
    admit(frontend.syntax.items())?;
    let mut names = std::collections::BTreeSet::new();
    for body in frontend.bodies.iter() {
        let member = frontend
            .snapshot
            .tree
            .member(body.member)
            .ok_or_else(|| unsupported("missing source member"))?;
        let owner = frontend
            .snapshot
            .tree
            .type_node(member.owner)
            .ok_or_else(|| unsupported("missing source owner"))?
            .path;
        if owner != SymbolId::of("/")
            || member.kind != dm_tree::MemberKind::Proc
            || !names.insert(member.name)
        {
            return Err(unsupported(
                "only unique fresh global procedures are admitted",
            ));
        }
    }
    Ok(())
}

pub fn compose_global_program(
    engine_bytes: &[u8],
    batch: &FrozenBatch,
    frontend: &dm_tree::frontend::ColdFrontend,
) -> Result<Vec<u8>, CompositionError> {
    compose_global_program_encoded(engine_bytes, batch, frontend)
        .map(byond_dmb::dmb::EncodedDmb::into_bytes)
}
pub fn compose_global_program_encoded(
    engine_bytes: &[u8],
    batch: &FrozenBatch,
    frontend: &dm_tree::frontend::ColdFrontend,
) -> Result<byond_dmb::dmb::EncodedDmb, CompositionError> {
    validate_global_program(frontend)?;
    let covered: HashSet<_> = batch
        .units
        .iter()
        .map(|unit| unit.lowered.origin.declaration)
        .collect();
    if covered.len() != batch.units.len()
        || frontend.bodies.len() != batch.units.len()
        || frontend
            .bodies
            .iter()
            .any(|body| !covered.contains(&body.declaration))
    {
        return Err(unsupported(
            "source procedure coverage does not match lowered artifacts",
        ));
    }
    compose_records_access(
        engine_bytes,
        owned::BatchAccess::Borrowed(batch),
        frontend.snapshot.tree.symbols(),
        None,
        None,
        None,
        None,
    )
}
/// Compose new global procedures into a pinned immutable engine image. Symbolic
/// table assignments are never silently rebased. Unsupported source table keys,
/// metadata, overrides and occupied indexes are explicit errors.
///
/// Returned bytes are a real validated DMB, not a complete production compiler.
/// Resources/maps/world configuration remain exactly the pinned engine artifact.
pub fn compose_global_fixture(
    engine_bytes: &[u8],
    batch: &FrozenBatch,
    symbols: &SymbolTable,
) -> Result<Vec<u8>, CompositionError> {
    compose_records(engine_bytes, batch, symbols, None, None)
}
/// Class emission uses the same procedure/argument/helper writer as the bounded
/// global entry, with mandatory immutable class/default/chain projection.
pub fn compose_projected_program(
    engine_bytes: &[u8],
    batch: &FrozenBatch,
    frontend: &dm_tree::frontend::ColdFrontend,
    projection: &crate::class_projection::ClassProjection,
    values: &dyn crate::class_projection::TypeValuePolicy,
) -> Result<Vec<u8>, CompositionError> {
    compose_projected_with_stage(engine_bytes, batch, frontend, projection, values, None)
}
pub fn compose_projected_with_stage(
    engine_bytes: &[u8],
    batch: &FrozenBatch,
    frontend: &dm_tree::frontend::ColdFrontend,
    projection: &crate::class_projection::ClassProjection,
    values: &dyn crate::class_projection::TypeValuePolicy,
    stage: Option<&dyn NonTextOutputStage>,
) -> Result<Vec<u8>, CompositionError> {
    compose_projected_with_symbols(
        engine_bytes,
        batch,
        frontend,
        projection,
        values,
        stage,
        frontend.snapshot.tree.symbols(),
    )
}
/// Body-local startup declarations use the collision-checked captured union dictionary.
pub fn compose_projected_with_symbols(
    engine_bytes: &[u8],
    batch: &FrozenBatch,
    frontend: &dm_tree::frontend::ColdFrontend,
    projection: &crate::class_projection::ClassProjection,
    values: &dyn crate::class_projection::TypeValuePolicy,
    stage: Option<&dyn NonTextOutputStage>,
    symbols: &SymbolTable,
) -> Result<Vec<u8>, CompositionError> {
    owned::validate_projected(batch, frontend, projection, stage)?;
    compose_records(
        engine_bytes,
        batch,
        symbols,
        Some((projection, values)),
        stage,
    )
}
fn compose_records(
    engine_bytes: &[u8],
    batch: &FrozenBatch,
    symbols: &SymbolTable,
    projection: Option<(
        &crate::class_projection::ClassProjection,
        &dyn crate::class_projection::TypeValuePolicy,
    )>,
    stage: Option<&dyn NonTextOutputStage>,
) -> Result<Vec<u8>, CompositionError> {
    compose_records_access(
        engine_bytes,
        owned::BatchAccess::Borrowed(batch),
        symbols,
        projection,
        stage,
        None,
        None,
    )
    .map(byond_dmb::dmb::EncodedDmb::into_bytes)
}
fn compose_records_access(
    engine_bytes: &[u8],
    batch: owned::BatchAccess<'_>,
    symbols: &SymbolTable,
    projection: Option<(
        &crate::class_projection::ClassProjection,
        &dyn crate::class_projection::TypeValuePolicy,
    )>,
    stage: Option<&dyn NonTextOutputStage>,
    executor: Option<&dm_exec::BuildExecutor>,
    generation: Option<&RetainedGeneration>,
) -> Result<byond_dmb::dmb::EncodedDmb, CompositionError> {
    match compose_records_core(engine_bytes, batch, symbols, projection, stage, executor, generation, Mode::Encode)? {
        Composed::Encoded(encoded) => Ok(encoded),
        Composed::Model(_) => Err(unsupported("a model-only composition was not requested")),
    }
}
/// What a composition returns: the encoded `.dmb`, or (model only) the record tables before encoding.
enum Composed {
    Encoded(byond_dmb::dmb::EncodedDmb),
    Model(Box<Dmb>),
}
/// The record tables of a program with no procedure code: every table the `.dmb` carries (types, members,
/// headers, variables, instances, resources, map, world) written by the same functions that write the `.dmb`,
/// with each procedure row present and its code list empty. The runtime's image producer takes everything but
/// code from this model (`PreparedCold::to_image`) and builds the code from the symbolic units, so no word is
/// linked and nothing is encoded.
pub(crate) fn compose_model(
    engine_bytes: &[u8],
    batch: &FrozenBatch,
    symbols: &SymbolTable,
    projection: (
        &crate::class_projection::ClassProjection,
        &dyn crate::class_projection::TypeValuePolicy,
    ),
    stage: Option<&dyn NonTextOutputStage>,
    executor: Option<&dm_exec::BuildExecutor>,
) -> Result<Dmb, CompositionError> {
    match compose_records_core(
        engine_bytes,
        owned::BatchAccess::Borrowed(batch),
        symbols,
        Some(projection),
        stage,
        executor,
        None,
        Mode::ModelOnly,
    )? {
        Composed::Model(dmb) => Ok(*dmb),
        Composed::Encoded(_) => Err(unsupported("a model-only composition produced an encoding")),
    }
}
/// What `compose_records_core` produces.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Mode {
    /// The encoded output (the composition from the delta is tried first when a generation is given).
    Encode,
    /// The record tables with every procedure's code list empty (the runtime image producer).
    ModelOnly,
    /// The complete model just before encoding, composed in full (`DMB_COMPOSE_VERIFY=1`'s reference).
    FinalModel,
}
#[allow(clippy::too_many_arguments)]
fn compose_records_core(
    engine_bytes: &[u8],
    mut batch: owned::BatchAccess<'_>,
    symbols: &SymbolTable,
    projection: Option<(
        &crate::class_projection::ClassProjection,
        &dyn crate::class_projection::TypeValuePolicy,
    )>,
    stage: Option<&dyn NonTextOutputStage>,
    executor: Option<&dm_exec::BuildExecutor>,
    generation: Option<&RetainedGeneration>,
    mode: Mode,
) -> Result<Composed, CompositionError> {
    let model_only = mode == Mode::ModelOnly;
    if let (Some(generation), Some((plan, values)), Mode::Encode) = (generation, projection, mode) {
        if let Some(encoded) =
            delta::compose(engine_bytes, &mut batch, symbols, plan, values, stage, executor, generation)?
        {
            return Ok(Composed::Encoded(encoded));
        }
    }
    let phase = dm_profile::detail_timer("compose.decode_engine");
    let mut dmb = {
        let _profile = dm_profile::stage("composition.decode_engine");
        Dmb::from_bytes(engine_bytes).map_err(CompositionError::Decode)?
    };
    renumber_engine_classes(&mut dmb, &batch.tables, symbols)?;
    // Classes are composed at their link slots; the `.dmb` write places each at its position in the class order.
    dmb.class_order = class_order_of(&batch.tables)?;
    if let Some((plan, _)) = projection {
        let required: BTreeMap<_, _> = plan.runtime_writes.iter().copied().collect();
        let mut actual = BTreeMap::new();
        for unit in &batch.initializers {
            for &ordinal in unit.declaration_writes() {
                if actual.insert(ordinal, unit.identity).is_some() {
                    return Err(unsupported("duplicate executable initializer coverage"));
                }
            }
        }
        if required.len() != plan.runtime_writes.len() || actual != required {
            return Err(unsupported(
                "classified runtime defaults differ from executable initializer coverage",
            ));
        }
    } else if !batch.initializers.is_empty() {
        return Err(unsupported(
            "initializer artifacts require classified declaration projection",
        ));
    }
    // The pinned engine image is validated when it is captured; this repeats it
    // on every request, so it follows the same verification switch as the output.
    if generation::full_verification() {
        dmb.validate_references()
            .map_err(CompositionError::Decode)?;
    }
    let engine_strings = dmb.strings.len();
    let engine_procs = dmb.procs.len();
    // Variable and list rows composition appends, by producer (`detail compose.rows`, incremental_core.md lane 11).
    let mut row_census = RowCensus::start(&dmb);
    let mut strings = BTreeMap::new();
    // The existing binding owner proves exact assignment contents. The floor is
    // the only engine input selecting these three raw emission rosters. Current
    // artifact order is independently checked before admitting the bound plan.
    drop(phase);
    let phase = dm_profile::detail_timer("compose.bind_assignments");
    let admitted_plan =
        generation.and_then(|owner| owner.admit_assignment_plan(&batch, engine_procs));
    let mut plan = procedure_plan::CompositionPlan::default();
    let mut stage_keys = BTreeSet::new();
    let mut builtin_global_vars = None;
    // One past the highest index the link gave a variable record (lane 11, N1): composition writes every record at its
    // link index into a table of this length.
    let mut variable_end = dmb.variables.len();
    // The same for list rows (lane 11, N2: the procedure-table rows' code, locals and arguments lists).
    let mut list_end = dmb.lists.len();
    // Every binding is visited once, in no defined order (a key-ordered walk would sort every key); an invalid binding
    // is then reported as the first one in key order, as before.
    let mut visit = |key: Key, index: u32| -> Result<(), CompositionError> {
            match key.table() {
                dm_link::Table::Variable => variable_end = variable_end.max(index as usize + 1),
                dm_link::Table::List if matches!(key, Key::ListRow { .. }) => {
                    list_end = list_end.max(index as usize + 1)
                }
                _ => {}
            }
            match key {
                Key::String(_) if (index as usize) >= engine_strings => {
                    let bytes = batch
                        .tables
                        .content(key)
                        .ok_or(CompositionError::InvalidBinding(key, index))?;
                    strings.insert(index, bytes.to_vec());
                }
                Key::BuiltinGlobalVars if (index as usize) >= dmb.variables.len() => {
                    builtin_global_vars = Some(index);
                }
                Key::Proc {
                    owner,
                    name,
                    occurrence,
                }
                | Key::Verb {
                    owner,
                    name,
                    occurrence,
                } if (index as usize) >= engine_procs => {
                    let namespace = if matches!(key, Key::Verb { .. }) {
                        Namespace::Verb
                    } else {
                        Namespace::Proc
                    };
                    if projection.is_none()
                        && (text(symbols, owner)? != "/"
                            || occurrence != 0
                            || namespace != Namespace::Proc)
                    {
                        return Err(unsupported(
                            "only fresh global procedures are supported by the bounded entry",
                        ));
                    }
                    if admitted_plan.is_none() {
                        plan.procedures.push((
                            index,
                            crate::lowering::UnitIdentity {
                                owner,
                                name,
                                namespace,
                                occurrence,
                            },
                        ));
                    }
                }
                Key::Type(_)
                    if projection.is_some()
                        && dmb
                            .classes
                            .get(index as usize)
                            .is_none_or(|class| class.path_string_id() == byond_dmb::ids::NONE) => {}
                Key::Variable { .. } | Key::ProcedureStatic(_) if projection.is_some() => {}
                Key::LocalVariable { .. } | Key::ListRow { .. } => {}
                Key::ArgumentSource { .. } if (index as usize) >= engine_procs => {
                    if admitted_plan.is_none() {
                        plan.helpers.push((index, key));
                    }
                }
                Key::Initializer(identity) if (index as usize) >= engine_procs => {
                    if matches!(
                        identity,
                        dm_link::InitializerIdentity::Map { .. }
                            | dm_link::InitializerIdentity::Modified(_)
                    ) {
                        if stage.is_none() {
                            return Err(unsupported("map initializer attachment stage absent"));
                        }
                        stage_keys.insert(key);
                    }
                    if admitted_plan.is_none() {
                        plan.initializers.push((index, identity));
                    }
                }
                Key::Instance(_) if stage.is_some() && (index as usize) >= dmb.instances.len() => {
                    stage_keys.insert(key);
                }
                Key::MapInstance { .. } | Key::DefaultMapInstance { .. } | Key::Resource(_)
                    if stage.is_some() =>
                {
                    stage_keys.insert(key);
                }
                _ => validate_binding(&dmb, key, index, symbols, batch.tables.content(key))?,
            }
    
        Ok(())
    };
    let mut failed = false;
    for (key, index) in batch.tables.iter_assignments() {
        if visit(key, index).is_err() {
            failed = true;
            break;
        }
    }
    if failed {
        for (&key, &index) in batch.tables.assignments() {
            visit(key, index)?;
        }
        return Err(unsupported("a binding failed in one key order and not in another"));
    }
    drop(visit);
    // Every record the link numbered gets its row at its index; a producer fills it (`put_variable`). Rows still unwritten
    // at the end are records the link numbered that no producer wrote (over-listing), reported below.
    dmb.variables.resize(variable_end, UNWRITTEN_VARIABLE);
    let engine_lists = dmb.lists.len();
    dmb.lists.resize_shared(list_end, unwritten_list());
    for index in engine_lists..list_end {
        if dm_link::is_reserved_table_index(dm_link::Table::List, index as u32) {
            dmb.lists.set_shared(index, std::sync::Arc::new(Vec::new()));
        }
    }
    row_census.restart(&dmb);
    // The plan's rows arrive in table order, not key order; admission compares canonical plans.
    plan.canonicalize();
    let plan = match (admitted_plan, generation) {
        (Some(plan), _) => plan,
        (None, Some(generation)) => generation.bind_assignment_plan(plan, &batch, engine_procs),
        (None, None) => {
            plan.canonicalize();
            plan.bind(&batch)
        }
    };
    let [procedure_count, helper_count, initializer_count] = plan.counts;
    drop(phase);
    let phase = dm_profile::detail_timer("compose.strings");
    for (index, data) in strings {
        while dmb.strings.len() < index as usize
            && dm_link::is_reserved_string_index(dmb.strings.len() as u32)
        {
            dmb.strings.push(DmString {
                data: Vec::new(),
                long_chunks: 0,
            });
        }
        if index as usize != dmb.strings.len() {
            return Err(CompositionError::NonContiguous(
                "string table indexes".into(),
            ));
        }
        let chunks =
            u16::try_from(data.len() / 65535).map_err(|_| unsupported("string too large"))?;
        dmb.strings.push(DmString {
            data,
            long_chunks: chunks,
        });
    }
    let (mut string_index, string_seed) = {
        let _profile = dm_profile::stage("composition.string_index_build");
        match generation {
            Some(owner) => {
                let (index, seed) = owner.string_index(&dmb)?;
                (index, Some(seed))
            }
            None => (StringIndex::build(&dmb)?, None),
        }
    };
    drop(phase);
    // Strings composition interns that the link did not number, by producer (`detail compose.appended`).
    let mut appended = AppendedStrings::default();
    let phase = dm_profile::detail_timer("compose.types_and_mobs");
    let class_roster = if let Some((plan, _)) = projection {
        let _profile = dm_profile::stage("composition.materialize_types");
        Some(
            crate::class_projection::materialize_types_with_roster(
                &mut dmb,
                plan,
                &batch.tables,
                symbols,
                &mut string_index,
            )
            .map_err(|e| unsupported(format!("class skeleton {e:?}")))?,
        )
    } else {
        None
    };
    appended.note("types", &string_index);
    row_census.note("types", &dmb);
    // VM MobPath values use the mob table, not the class table. Allocate the
    // shared domain before admitting any compiler-owned procedure words.
    let mob_bindings = if let Some((plan, _)) = projection {
        crate::mob_writer::materialize_projection(&mut dmb, &batch.tables, plan)
            .map_err(unsupported)?
    } else {
        dm_link::MobBindings::new()
    };
    drop(phase);
    let phase = dm_profile::detail_timer("compose.patch_link_and_references");
    if let Some(generation) = generation {
        generation.capture_patch_link(
            &batch.tables,
            &mob_bindings,
            batch.initializer_patch_code(),
        );
    }
    let linked_records_profile = dm_profile::stage("composition.linked_records");
    if let Some(index) = builtin_global_vars {
        let name = string_index.intern(&mut dmb, b"vars")?;
        if put_variable(&mut dmb, Some(index), Variable { kind: 82, value: 0, name })? != index {
            return Err(CompositionError::NonContiguous(
                "builtin variable record index".into(),
            ));
        }
    }
    appended.note("vars", &string_index);
    row_census.note("vars", &dmb);
    if helper_count != batch.helpers.len() {
        return Err(unsupported("helper inventory coverage mismatch"));
    }
    let helper_order = batch
        .helpers
        .iter()
        .map(|helper| crate::symbolic::helper_key(helper.owner, helper.argument))
        .collect::<Vec<_>>();
    let source_references = match generation {
        Some(generation) => {
            generation.argument_sources(&batch.tables, dmb.proc_references.len(), &helper_order)
        }
        None => dm_link::ArgumentSourceReferences::assign(
            &batch.tables,
            dmb.proc_references.len(),
            &helper_order,
        )
        .map(std::sync::Arc::new),
    }
    .map_err(|e| unsupported(format!("argument references {e:?}")))?;
    for key in &helper_order {
        dmb.proc_references.push(
            batch
                .tables
                .index(*key)
                .ok_or_else(|| unsupported("missing helper procedure index"))?,
        );
    }
    if procedure_count != batch.units.len() {
        return Err(unsupported("every unit must be one fresh global procedure"));
    }
    let procedures = plan.procedures?;
    let metadata = match generation {
        Some(owner) => owner.prepare_metadata(
            &procedures,
            &batch,
            projection.map(|(plan, _)| plan),
            symbols,
            &source_references,
            executor,
        ),
        None => procedure_plan::prepare_metadata(
            &procedures,
            &batch,
            projection.map(|(plan, _)| plan),
            symbols,
            &source_references,
            executor,
            false,
        ),
    };
    drop(phase);
    let phase = dm_profile::detail_timer("compose.emit_procedures");
    // The images every procedure-table row is written from (before emission takes them): a composition from the delta
    // writes again the rows whose image is another one (`delta::RetainedImages`).
    let retained_images = (generation.is_some() && projection.is_some() && mode == Mode::Encode)
        .then(|| delta::RetainedImages::of(&batch));
    let mut feature_images = final_instructions::Certificates::new();
    // Units, helpers and initializers share the procedure table. Emit every row in
    // table-index order: a fresh assignment already follows this plan order, while
    // stable link numbering appends added rows after the previous helpers.
    if initializer_count != batch.initializers.len() {
        return Err(unsupported("initializer inventory coverage mismatch"));
    }
    enum Row<'p, S, H, I, M> {
        Unit(&'p S, M),
        Helper(&'p H),
        Initializer(&'p I),
    }
    let helper_slots = plan.helpers?;
    let initializer_slots = plan.initializers?;
    let mut rows: Vec<(u32, Row<_, _, _, _>)> = procedures
        .iter()
        .zip(metadata)
        .map(|(slot, metadata)| (slot.table_index, Row::Unit(slot, metadata)))
        .chain(helper_slots.iter().map(|slot| (slot.table_index, Row::Helper(slot))))
        .chain(initializer_slots.iter().map(|slot| (slot.table_index, Row::Initializer(slot))))
        .collect();
    if rows.windows(2).any(|pair| pair[0].0 > pair[1].0) {
        rows.sort_by_key(|(index, _)| *index);
    }
    for (_, row) in rows {
        match row {
            Row::Unit(slot, metadata) => {
                let index = slot.table_index;
                reserve_procedure_sentinel(&mut dmb);
                if index as usize != dmb.procs.len() {
                    return Err(CompositionError::NonContiguous(format!(
                        "procedure table indexes (slot {index}, next row {})",
                        dmb.procs.len()
                    )));
                }
                let unit_index = slot
                    .artifact
                    .ok_or_else(|| unsupported("missing global procedure artifact"))?;
                let linked_words = if model_only {
                    std::sync::Arc::new(Vec::new())
                } else {
                    batch
                        .unit_words(unit_index, &mob_bindings)
                        .map_err(CompositionError::Link)?
                };
                let metadata = metadata?;
                let unit = &batch.units[unit_index];
                feature_images.insert(
                    index,
                    (
                        std::sync::Arc::clone(&linked_words),
                        unit.bytecode_features().composed_under(&batch.tables),
                    ),
                );
                frame_contribution::emit_numbered(
                    &mut dmb,
                    &mut string_index,
                    unit,
                    linked_words,
                    metadata,
                    generation.is_some(),
                    Some(&batch.tables),
                )?;
                appended.note("frames", &string_index);
    row_census.note("frames", &dmb);
            }
            Row::Helper(slot) => {
                let index = slot.table_index;
                reserve_procedure_sentinel(&mut dmb);
                if index as usize != dmb.procs.len() {
                    return Err(CompositionError::NonContiguous(
                        "helper procedure indexes".into(),
                    ));
                }
                let helper_index = slot
                    .artifact
                    .ok_or_else(|| unsupported("missing helper artifact"))?;
                let words = if model_only {
                    std::sync::Arc::new(Vec::new())
                } else {
                    batch
                        .helper_words(helper_index, &mob_bindings)
                        .map_err(CompositionError::Link)?
                };
                feature_images.insert(
                    index,
                    (
                        std::sync::Arc::clone(&words),
                        batch.helpers[helper_index].bytecode_features().composed_under(&batch.tables),
                    ),
                );
                let helper = &batch.helpers[helper_index];
                let prefix = helper_metadata::prefix(
                    &batch,
                    &procedures,
                    helper.owner,
                    helper.argument,
                    helper.frozen.referenced_argument_prefix(),
                )?;
                helper_metadata::emit_numbered(
                    &mut dmb,
                    &mut string_index,
                    words,
                    &helper.local_names,
                    prefix,
                    Some((
                        crate::symbolic::helper_key(helper.owner, helper.argument),
                        &batch.tables,
                    )),
                )?;
                appended.note("helpers", &string_index);
    row_census.note("helpers", &dmb);
            }
            Row::Initializer(slot) => {
                let index = slot.table_index;
                let identity = slot.identity;
                reserve_procedure_sentinel(&mut dmb);
                if index as usize != dmb.procs.len() {
                    return Err(CompositionError::NonContiguous(
                        "initializer indexes".into(),
                    ));
                }
                let unit_index = slot
                    .artifact
                    .ok_or_else(|| unsupported("initializer artifact absent"))?;
                let words = if model_only {
                    std::sync::Arc::new(Vec::new())
                } else {
                    batch
                        .initializer_words(unit_index, &mob_bindings)
                        .map_err(CompositionError::Link)?
                };
                feature_images.insert(
                    index,
                    (
                        std::sync::Arc::clone(&words),
                        batch.initializers[unit_index].bytecode_features().composed_under(&batch.tables),
                    ),
                );
                helper_metadata::emit_numbered(
                    &mut dmb,
                    &mut string_index,
                    words,
                    &batch.initializers[unit_index].local_names,
                    &[],
                    Some((Key::Initializer(identity), &batch.tables)),
                )?;
                appended.note("initializers", &string_index);
    row_census.note("initializers", &dmb);
                match identity {
                    dm_link::InitializerIdentity::Global => {
                        if dmb.world.ids[4] != NONE {
                            return Err(unsupported(
                                "retained global initializer requires explicit composition",
                            ));
                        }
                        dmb.world.ids[4] = index;
                    }
                    dm_link::InitializerIdentity::Class(owner) => {
                        let class = batch
                            .tables
                            .index(Key::Type(owner))
                            .ok_or(CompositionError::MissingSymbol(owner))?;
                        let record = dmb
                            .classes
                            .get_mut(class as usize)
                            .ok_or_else(|| unsupported("initializer class absent"))?;
                        if record.lists_and_procs[2] != NONE {
                            return Err(unsupported(
                                "retained class initializer requires explicit composition",
                            ));
                        }
                        record.lists_and_procs[2] = index;
                    }
                    dm_link::InitializerIdentity::Map { .. }
                    | dm_link::InitializerIdentity::Modified(_) => (),
                }
            }
        }
    }
    drop(linked_records_profile);
    drop(phase);
    let phase = dm_profile::detail_timer("compose.members_headers");
    // The composition state the next request's composition from the delta starts from (`delta.rs`).
    let keep_state = generation.is_some() && projection.is_some() && mode == Mode::Encode;
    let retained_mobs = keep_state.then(|| mob_bindings.clone());
    let mut retained_fields = None;
    let mut retained_recipes = None;
    let mut callback_headers = None;
    if let Some((plan, values)) = projection {
        let members_profile = dm_profile::stage("composition.member_records");
        let _mh_members = dm_profile::detail_timer("compose.mh.members");
        // The class side's lists: staged by the member and header writers, written once at their link index (lane 12).
        let mut class_lists = crate::class_projection::class_lists::ClassLists::default();
        let field_records = crate::class_projection::materialize_members_with_roster(
            &mut dmb,
            plan,
            (&batch.tables, mob_bindings),
            symbols,
            values,
            &mut string_index,
            class_roster.as_ref(),
            &mut class_lists,
        )
        .map_err(|error| match error {
            crate::class_projection::ProjectionError::SourceError { field, message } => {
                match plan.source_diagnostic(field, message) {
                    Some(diagnostic) => CompositionError::SourceError(diagnostic),
                    None => unsupported("class member source error has no current source binding"),
                }
            }
            error => unsupported(format!("class members {error:?}")),
        })?;
        appended.note("members", &string_index);
    row_census.note("members", &dmb);
        if let Some(generation) = generation {
            if keep_state {
                retained_fields = Some(field_records.clone());
            }
            generation.capture_field_records(field_records);
        }
        drop(members_profile);
        drop(_mh_members);
        let headers_profile = dm_profile::stage("composition.authored_headers");
        let _mh_headers = dm_profile::detail_timer("compose.mh.headers");
        let recipes = crate::class_projection::finalize_headers_retained(
            &mut dmb,
            engine_bytes,
            plan,
            &batch.tables,
            symbols,
            &mut string_index,
            class_roster.as_ref(),
            generation.map(|owner| owner.header_recipes.as_ref()),
            &mut class_lists,
        )
        .map_err(|e| unsupported(format!("class headers {e:?}")))?;
        if keep_state {
            retained_recipes = Some(recipes);
        }
        appended.note("headers", &string_index);
        row_census.note("headers", &dmb);
        drop(headers_profile);
        drop(_mh_headers);
        let _mh_lists = dm_profile::detail_timer("compose.mh.class_lists");
        let written = class_lists
            .flush(&mut dmb, Some(&batch.tables))
            .map_err(|e| unsupported(format!("class lists {e:?}")))?;
        row_census.note("class_lists", &dmb);
        row_census.class_lists = written;
        drop(_mh_lists);
        let _profile = dm_profile::stage("composition.callback_flags");
        let _mh_callbacks = dm_profile::detail_timer("compose.mh.callbacks");
        let before_callbacks = keep_state.then(|| dmb.header.clone());
        crate::class_projection::materialize_callback_flags(&mut dmb, plan, &batch.tables)
            .map_err(|e| unsupported(format!("class callbacks {e:?}")))?;
        callback_headers = before_callbacks.map(|before| (before, dmb.header.clone()));
        row_census.note("callbacks", &dmb);
    }
    drop(class_roster);
    appended.report(&string_index);
    // The pool is valid only across writers that intern through this context.
    // Arbitrary non-text stages may mutate strings and must not reuse it.
    drop(string_index);
    drop(phase);
    let phase = dm_profile::detail_timer("compose.output_stage");
    if let Some(stage) = stage {
        let _profile = dm_profile::stage("composition.nontext_apply");
        let attached = stage.apply(&mut dmb, &batch).map_err(unsupported)?;
        if attached != stage_keys {
            return Err(unsupported("non-text output stage linker coverage differs"));
        }
        let map_initializers: HashSet<u32> = dmb
            .instances
            .iter()
            .map(|instance| instance.initializer)
            .collect();
        for key in stage_keys {
            let index = batch
                .tables
                .index(key)
                .ok_or_else(|| unsupported("attached key has no linker index"))?;
            let present = attached_key_present(&dmb, key, index, &map_initializers);
            if !present {
                return Err(CompositionError::InvalidBinding(key, index));
            }
        }
    }
    row_census.note("output_stage", &dmb);
    row_census.report(&dmb, &batch.tables);
    report_variable_numbering(&dmb, variable_end)?;
    report_list_numbering(&dmb, list_end, &row_census, &batch.tables)?;
    drop(phase);
    if model_only {
        return Ok(Composed::Model(Box::new(dmb)));
    }
    let phase = dm_profile::detail_timer("compose.final_validation");
    let final_validation = dm_profile::stage("composition.final_instruction_validation");
    let header_before_flags = dmb.header.clone();
    delta::apply_final_flags(&mut dmb, &feature_images, projection.map(|(plan, _)| plan), executor)?;
    drop(final_validation);
    let compose_state = match (
        keep_state,
        projection,
        retained_mobs,
        retained_fields,
        retained_recipes,
        callback_headers,
    ) {
        (true, Some((plan, values)), Some(mobs), Some(fields), Some(recipes), Some(before_callbacks)) => {
            delta::ComposeState::of_full(
            delta::FullComposition {
                engine: engine_bytes,
                batch: &batch,
                projection: plan,
                values,
                stage,
                procedures: std::sync::Arc::clone(&procedures),
                helper_slots: std::sync::Arc::clone(&helper_slots),
                initializer_slots: std::sync::Arc::clone(&initializer_slots),
                images: retained_images.unwrap_or_default(),
                references: std::sync::Arc::clone(&source_references),
                mobs,
                fields,
                recipes,
                callback_headers: before_callbacks,
            },
            feature_images,
            header_before_flags,
        )
        }
        _ => {
            drop(feature_images);
            None
        }
    };
    // All output-stage and final instruction checks are complete. Consuming
    // requests release frozen IR/table inventories before encode/decode overlap.
    drop(batch);
    if generation::full_verification() {
        let references_profile = dm_profile::stage("composition.reference_validation");
        dmb.validate_references()
            .map_err(CompositionError::Decode)?;
        drop(references_profile);
    }
    crate::heap_census::emit_if_enabled("composition.model", |census| census.dmb(&dmb))
        .map_err(CompositionError::Decode)?;
    drop(phase);
    if mode == Mode::FinalModel {
        return Ok(Composed::Model(Box::new(dmb)));
    }
    // The encode is its own stage of the request timeline (wall and CPU, `stages.py` column `encode`).
    dm_profile::request_mark("compilation.encode_begin");
    let phase = dm_profile::detail_timer("compose.encode");
    let bytes = match generation {
        Some(generation) => {
            let inputs = generation::CertifiedGenerationInputs::after_validation(dmb).with_string_seed(string_seed);
            let inputs = match compose_state {
                Some(state) => inputs.with_compose_state(state),
                None => inputs,
            };
            generation.encode(inputs, executor)?
        }
        None => {
            let encoded = generation::encode_model(&dmb, executor)?;
            drop(dmb);
            generation::validate_encoded(&encoded)?;
            encoded
        }
    };
    crate::heap_census::emit_if_enabled("composition.encoded", |census| {
        census.output_encoded("dmb.bytes", &bytes)
    })
    .map_err(CompositionError::Decode)?;
    drop(phase);
    dm_profile::request_mark("compilation.encoded");
    Ok(Composed::Encoded(bytes))
}
fn attached_key_present(dmb: &Dmb, key: Key, index: u32, map_initializers: &HashSet<u32>) -> bool {
    match key {
        Key::Instance(_) | Key::MapInstance { .. } | Key::DefaultMapInstance { .. } => {
            dmb.instances.get(index as usize).is_some()
        }
        Key::Resource(_) => dmb.resources.get(index as usize).is_some(),
        Key::Initializer(dm_link::InitializerIdentity::Map { .. }) => {
            map_initializers.contains(&index)
        }
        Key::Initializer(dm_link::InitializerIdentity::Modified(_)) => {
            map_initializers.contains(&index)
        }
        _ => false,
    }
}

/// Strings a composition appended to the link's string table, attributed to the producer that interned them (the
/// counts between consecutive `note`s). Printed as `detail compose.appended` with a few sample spellings.
#[derive(Default)]
struct AppendedStrings {
    seen: u32,
    by_producer: Vec<(&'static str, u32)>,
}
impl AppendedStrings {
    fn note(&mut self, producer: &'static str, index: &StringIndex) {
        let (now, _) = index.appended();
        let added = now - self.seen;
        self.seen = now;
        if added == 0 {
            return;
        }
        match self.by_producer.iter_mut().find(|(name, _)| *name == producer) {
            Some((_, count)) => *count += added,
            None => self.by_producer.push((producer, added)),
        }
    }
    /// Every output string is a link row (incremental_core.md section 11, E1): a string composition had to append is a
    /// producer whose listing missed it. The output stays correct (the string is appended as before); the line names
    /// the producer and the first strings so the listing can be fixed.
    fn report(&self, index: &StringIndex) {
        let (total, samples) = index.appended();
        if total == 0 && !dm_profile::detail_enabled() {
            return;
        }
        let parts: Vec<String> = self.by_producer.iter().map(|(name, count)| format!("{name}={count}")).collect();
        let samples: Vec<String> = samples
            .iter()
            .map(|bytes| format!("{:?}", String::from_utf8_lossy(&bytes[..bytes.len().min(48)])))
            .collect();
        dm_profile::detail_note(format_args!(
            "detail compose.appended: {total} strings not numbered by the link [{}] samples {}",
            parts.join(" "),
            samples.join(", ")
        ));
        if total > 0 {
            crate::daemon_eprintln!(
                "native compose: {total} strings not numbered by the link [{}] samples {}",
                parts.join(" "),
                samples.join(", ")
            );
        }
    }
}

/// A variable row no producer has written yet: the placeholder `compose_records_core` fills the link's variable table
/// with before the producers write their records at their link indexes (lane 11, N1).
pub(crate) const UNWRITTEN_VARIABLE: Variable = Variable {
    kind: u8::MAX,
    value: u32::MAX,
    name: u32::MAX,
};
fn is_unwritten(row: &Variable) -> bool {
    row.kind == UNWRITTEN_VARIABLE.kind && row.value == UNWRITTEN_VARIABLE.value && row.name == UNWRITTEN_VARIABLE.name
}
/// Write one variable record at the index the link gave it and return that index. `None` (a record the link did not
/// number, or a caller without link tables: the retained-output patchers and fixtures) appends it, as composition did
/// before the link numbered records; the census counts such rows. An index at the table end appends; an index past it,
/// or onto a row already written, is a numbering error.
pub(crate) fn put_variable(dmb: &mut Dmb, index: Option<u32>, row: Variable) -> Result<u32, CompositionError> {
    let next = u32::try_from(dmb.variables.len()).map_err(|_| unsupported("variable record overflow"))?;
    match index {
        Some(index) if index < next => {
            let slot = &mut dmb.variables[index as usize];
            if !is_unwritten(slot) {
                return Err(CompositionError::NonContiguous(format!("variable record {index} written twice")));
            }
            *slot = row;
            Ok(index)
        }
        Some(index) if index > next => {
            Err(CompositionError::NonContiguous(format!("variable record {index} past the table end {next}")))
        }
        _ => {
            dmb.variables.push(row);
            Ok(next)
        }
    }
}
/// The placeholder every list row the link numbered holds until its producer writes it (compared by identity; empty, so
/// an unwritten row encodes as an empty list).
fn unwritten_list() -> std::sync::Arc<Vec<u32>> {
    static UNWRITTEN: std::sync::OnceLock<std::sync::Arc<Vec<u32>>> = std::sync::OnceLock::new();
    std::sync::Arc::clone(UNWRITTEN.get_or_init(|| std::sync::Arc::new(Vec::new())))
}
/// Write one list row at the index the link gave it and return that index (lane 11, N2). `None` (a row the link did not
/// number, or a caller without link tables) appends it (`append_list`); an index at the table end appends; an index past
/// it, or onto a row already written, is a numbering error.
pub(crate) fn put_list(
    dmb: &mut Dmb,
    index: Option<u32>,
    words: impl Into<std::sync::Arc<Vec<u32>>>,
) -> Result<u32, CompositionError> {
    let next = u32::try_from(dmb.lists.len()).map_err(|_| unsupported("list count overflow"))?;
    match index {
        Some(index) if index < next => {
            let unwritten = unwritten_list();
            if !dmb.lists.shared(index as usize).is_some_and(|row| std::sync::Arc::ptr_eq(row, &unwritten)) {
                return Err(CompositionError::NonContiguous(format!("list row {index} written twice")));
            }
            dmb.lists.set_shared(index as usize, words.into());
            Ok(index)
        }
        Some(index) if index > next => {
            Err(CompositionError::NonContiguous(format!("list row {index} past the table end {next}")))
        }
        _ => append_list(dmb, words),
    }
}
/// Every list row composition writes is a link row: the procedure-table rows' lists (lane 11, N2) and the class side's
/// (class records, the world's procedure list, the variable footer: lane 12). A producer that appended (a list the
/// link did not number), or a numbered row no producer wrote (a listing naming a list nobody writes), is a listing bug:
/// printed as a `native compose:` line with the appending producers, and `DMB_LINK_VERIFY=1` fails the request.
fn report_list_numbering(
    dmb: &Dmb,
    list_end: usize,
    census: &RowCensus,
    tables: &dm_link::LinkTables,
) -> Result<(), CompositionError> {
    let unwritten = unwritten_list();
    let unwritten = dmb.lists.storage().iter().take(list_end).filter(|row| std::sync::Arc::ptr_eq(row, &unwritten)).count();
    let appended: Vec<String> = census
        .by_producer
        .iter()
        .filter(|(_, _, lists)| *lists > 0)
        .map(|(name, _, lists)| format!("{name}={lists}"))
        .collect();
    let appended_rows: usize = census.by_producer.iter().map(|(_, _, lists)| *lists).sum();
    if unwritten == 0 && appended_rows == 0 {
        return Ok(());
    }
    crate::daemon_eprintln!(
        "native compose: {appended_rows} list rows not numbered by the link [{}], {unwritten} numbered by the link and not written",
        appended.join(" ")
    );
    if unwritten > 0 {
        // Name the first few listed rows nobody wrote (a listing that over-lists).
        let placeholder = unwritten_list();
        let mut named = 0usize;
        for (key, index) in tables.iter_assignments() {
            if !matches!(key, Key::ListRow { .. }) {
                continue;
            }
            if dmb.lists.shared(index as usize).is_some_and(|row| std::sync::Arc::ptr_eq(row, &placeholder)) {
                crate::daemon_eprintln!("native compose: list row {key:?} at {index} was numbered by the link and not written");
                named += 1;
                if named == 8 {
                    break;
                }
            }
        }
    }
    if std::env::var_os("DMB_LINK_VERIFY").is_some_and(|value| value == "1") {
        return Err(unsupported("list rows disagree with the link numbering (DMB_LINK_VERIFY=1)"));
    }
    Ok(())
}
/// The link numbers every variable record (lane 11, N1): rows appended past the link's table (records no listing named)
/// and rows the link numbered that no producer wrote (a listing naming a record composition never writes) are both
/// listing bugs. Printed as `native compose:` lines; `DMB_LINK_VERIFY=1` fails the request on either.
fn report_variable_numbering(dmb: &Dmb, variable_end: usize) -> Result<(), CompositionError> {
    let appended = dmb.variables.len().saturating_sub(variable_end);
    let unwritten = dmb.variables.iter().take(variable_end).filter(|row| is_unwritten(row)).count();
    if appended == 0 && unwritten == 0 {
        return Ok(());
    }
    crate::daemon_eprintln!(
        "native compose: {appended} variable records not numbered by the link, {unwritten} numbered by the link and not written"
    );
    if std::env::var_os("DMB_LINK_VERIFY").is_some_and(|value| value == "1") {
        return Err(unsupported("variable records disagree with the link numbering (DMB_LINK_VERIFY=1)"));
    }
    Ok(())
}
/// Variable and list rows a composition appends, attributed to the producer between consecutive `note`s, and how many
/// of them the link numbered (`detail compose.rows`, printed only with `DMB_TIMINGS_DETAIL=1`). The list part also says
/// whether list rows are shared: rows, distinct contents, and rows referenced by more than one owner field.
struct RowCensus {
    engine: (usize, usize),
    last: (usize, usize),
    by_producer: Vec<(&'static str, usize, usize)>,
    /// Class-side lists written at their link index (lane 12).
    class_lists: usize,
}
impl RowCensus {
    fn start(dmb: &Dmb) -> Self {
        let now = (dmb.variables.len(), dmb.lists.len());
        Self { engine: now, last: now, by_producer: Vec::new(), class_lists: 0 }
    }
    /// Count from here: the link-numbered variable table is in place, so later variable rows are rows past it.
    fn restart(&mut self, dmb: &Dmb) {
        self.last = (dmb.variables.len(), dmb.lists.len());
    }
    /// Always counted (two lengths per note): `report_list_numbering` reads the procedure producers' appended rows.
    fn note(&mut self, producer: &'static str, dmb: &Dmb) {
        let now = (dmb.variables.len(), dmb.lists.len());
        let added = (now.0.saturating_sub(self.last.0), now.1.saturating_sub(self.last.1));
        self.last = now;
        if added == (0, 0) {
            return;
        }
        match self.by_producer.iter_mut().find(|(name, ..)| *name == producer) {
            Some((_, variables, lists)) => {
                *variables += added.0;
                *lists += added.1;
            }
            None => self.by_producer.push((producer, added.0, added.1)),
        }
    }
    fn report(&self, dmb: &Dmb, tables: &dm_link::LinkTables) {
        if !dm_profile::detail_enabled() {
            return;
        }
        let (mut linked_variables, mut linked_lists) = (0usize, 0usize);
        for (key, index) in tables.iter_assignments() {
            match key.table() {
                dm_link::Table::Variable | dm_link::Table::VariableRecord if index as usize >= self.engine.0 => {
                    linked_variables += 1
                }
                dm_link::Table::List if index as usize >= self.engine.1 => linked_lists += 1,
                _ => {}
            }
        }
        let mut references = vec![0u32; dmb.lists.len()];
        let mut mark = |id: u32| {
            if let Some(count) = references.get_mut(id as usize) {
                *count += 1;
            }
        };
        for class in &dmb.classes {
            for index in [0, 1, 3, 4] {
                mark(class.lists_and_procs[index]);
            }
            mark(class.overrides);
        }
        for proc in &dmb.procs {
            for &id in &proc.code_locals_args {
                mark(id);
            }
        }
        for run in &dmb.grid {
            mark(run.contents);
        }
        mark(dmb.world.ids[3]);
        mark(dmb.variable_footer);
        let fresh = self.engine.1..dmb.lists.len();
        let (mut unreferenced, mut shared) = (0usize, 0usize);
        let mut distinct = HashSet::new();
        for id in fresh.clone() {
            match references[id] {
                0 => unreferenced += 1,
                1 => {}
                _ => shared += 1,
            }
            distinct.insert(dmb.lists.get(id).map(|words| words.as_slice()));
        }
        let parts: Vec<String> = self
            .by_producer
            .iter()
            .map(|(name, variables, lists)| format!("{name}={variables}/{lists}"))
            .collect();
        dm_profile::detail_note(format_args!(
            "detail compose.rows: variables {} after the engine ({} numbered by the link), lists {} after the engine ({} numbered by the link, \
             {} distinct contents, {} referenced by several owner fields, {} by none; {} class-side lists written at their link index) \
             [producer=variables/lists appended past the link's table: {}]",
            dmb.variables.len() - self.engine.0,
            linked_variables,
            fresh.len(),
            linked_lists,
            distinct.len(),
            shared,
            unreferenced,
            self.class_lists,
            parts.join(" ")
        ));
    }
}
/// Native wide ProcIDs keep the nullable NONE slot as an exact blank record.
fn reserve_procedure_sentinel(dmb: &mut Dmb) {
    if dm_link::is_reserved_table_index(dm_link::Table::Procedure, dmb.procs.len() as u32) {
        dmb.procs.push(procedure_sentinel());
    }
}
/// The record of a reserved procedure-table row.
fn procedure_sentinel() -> Proc {
    Proc {
        strings: [byond_dmb::ids::NONE; 4],
        source_parameter: 255,
        source_kind: 0,
        flags: 4,
        extended_flags: None,
        code_locals_args: [byond_dmb::ids::NONE; 3],
    }
}
mod helper_metadata;
mod delta;

#[cfg(test)]
#[path = "composition/tests.rs"]
mod tests;

mod final_instructions;
mod lifecycle;
pub use lifecycle::{OwnedCompositionInputs, ValidatedComposition};
mod owned;
pub use owned::{
    compose_global_fixture_owned, compose_projected_owned_with_symbols,
    compose_projected_owned_with_symbols_on_executor,
};

mod frame_contribution;
pub(crate) use frame_contribution::string_demands as frame_string_demands;
mod procedure_plan;
pub(crate) mod append;

mod generation;
pub use generation::RetainedGeneration;
pub(crate) use generation::{PatchImage, PatchLink};

mod procedure_metadata_recipe;
pub(crate) use procedure_metadata_recipe::ProcedureMetadataRecipe;
