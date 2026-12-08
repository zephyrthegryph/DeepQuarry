//! Composition from the delta (E2, `tools/dmb/doc/incremental_core.md` section 15).
//!
//! The model a successful composition encoded is retained with what it was composed from (`ComposeState`). The next
//! request composes from the delta when every input other than the procedure-table rows is the same: the link bindings
//! (the delta keeps the previous bindings, relative to this model's), the engine image, the class projection's output
//! parts, the type and resource answers and the non-text stage (compared by their retained identities). The
//! procedure-table rows of the units the link delta marks dirty (with their argument-source helpers) are then cleared and
//! written again at their link indexes by the same writers the full composition uses; every other row is the retained
//! model's. A class set (classes added, removed, reparented or with other fields) is written again by the member and
//! header writers over the set (`rewrite_classes`); keys come and go only at the tables' ends, and a set's own record or
//! list may move into a removed key's hole. A procedure added to a class of the set (its key and lists numbered at the
//! tables' ends) gets a slot past the retained ones and is written like a dirty unit. Anything else composes in full,
//! and the reason is logged
//! (`native compose: full (...)`).
//!
//! Every write is recorded (table, index, old row) and undone if the request fails before its output is encoded.
//! `DMB_COMPOSE_VERIFY=1` composes the full model as well and compares every table row for row.
use super::*;
use std::sync::Arc;

/// What the composition that produced the retained model was composed from, and the per-row facts a composition from the
/// delta keeps current.
pub(super) struct ComposeState {
    bindings: dm_link::BindingTables,
    engine: u128,
    projection: crate::class_projection::ProjectionOutput,
    values: Box<dyn OutputIdentity>,
    /// None: the composition had no non-text stage.
    stage: Option<Box<dyn OutputIdentity>>,
    units: Vec<crate::lowering::UnitIdentity>,
    helpers: Vec<Key>,
    initializers: Vec<dm_link::InitializerIdentity>,
    procedures: Arc<Vec<procedure_plan::Slot<crate::lowering::UnitIdentity>>>,
    helper_slots: Arc<Vec<procedure_plan::Slot<Key>>>,
    references: Arc<dm_link::ArgumentSourceReferences>,
    mobs: Arc<dm_link::MobBindings>,
    fields: crate::class_projection::FieldRecords,
    /// Each class's effective header recipe: a composition over a class set takes every other class's from here.
    recipes: crate::class_projection::ClassRecipes,
    /// The header before the callback flags (`materialize_callback_flags`) and after them.
    callback_headers: (byond_dmb::dmb::Header, byond_dmb::dmb::Header),
    /// Each procedure-table row's final-instruction certificate (`final_instructions::Certificates`).
    certificates: final_instructions::Certificates,
    /// The header before the final instruction flags and compatibility line were applied.
    header: byond_dmb::dmb::Header,
}

/// The inputs `ComposeState` is built from at the end of a full composition.
pub(super) struct FullComposition<'a> {
    pub engine: &'a [u8],
    pub batch: &'a FrozenBatch,
    pub projection: &'a crate::class_projection::ClassProjection,
    pub values: &'a dyn crate::class_projection::TypeValuePolicy,
    pub stage: Option<&'a dyn NonTextOutputStage>,
    pub procedures: Arc<Vec<procedure_plan::Slot<crate::lowering::UnitIdentity>>>,
    pub helper_slots: Arc<Vec<procedure_plan::Slot<Key>>>,
    pub references: Arc<dm_link::ArgumentSourceReferences>,
    pub mobs: dm_link::MobBindings,
    pub fields: crate::class_projection::FieldRecords,
    pub recipes: crate::class_projection::ClassRecipes,
    pub callback_headers: (byond_dmb::dmb::Header, byond_dmb::dmb::Header),
}
impl ComposeState {
    /// The state of a full composition, when its inputs are comparable (None: the next request composes in full).
    pub(super) fn of_full(
        full: FullComposition<'_>,
        certificates: final_instructions::Certificates,
        header: byond_dmb::dmb::Header,
    ) -> Option<Self> {
        let values = full.values.output_identity()?;
        let stage = match full.stage {
            Some(stage) => Some(stage.output_identity()?),
            None => None,
        };
        Some(Self {
            bindings: full.batch.tables.binding_tables(),
            engine: xxhash_rust::xxh3::xxh3_128(full.engine),
            projection: full.projection.output(),
            values,
            stage,
            units: full.batch.units.iter().map(|unit| unit.lowered.identity).collect(),
            helpers: full
                .batch
                .helpers
                .iter()
                .map(|helper| crate::symbolic::helper_key(helper.owner, helper.argument))
                .collect(),
            initializers: full.batch.initializers.iter().map(|unit| unit.identity).collect(),
            procedures: full.procedures,
            helper_slots: full.helper_slots,
            references: full.references,
            mobs: Arc::new(full.mobs),
            fields: full.fields,
            recipes: full.recipes,
            callback_headers: full.callback_headers,
            certificates,
            header,
        })
    }
}

/// Whether `DMB_COMPOSE_VERIFY=1`: every composition from the delta is compared with the full composition.
pub(super) fn verify_enabled() -> bool {
    static ENABLED: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ENABLED.get_or_init(|| std::env::var_os("DMB_COMPOSE_VERIFY").is_some_and(|value| value == "1"))
}
fn report() -> bool {
    dm_profile::detail_enabled() || verify_enabled()
}

/// One write of a composition from the delta, with the row it replaced.
enum Undo {
    Proc(usize, Proc),
    List(usize, Arc<Vec<u32>>),
    Variable(usize, Variable),
    Certificate(u32, Option<(Arc<Vec<u32>>, crate::symbolic::BytecodeFeatures)>),
    /// The string table was cut to `.0` rows and grown again; `.1` are the rows it had from `.0` on.
    Strings(usize, Vec<DmString>),
    /// The variable table was cut to `.0` rows and grown again; `.1` are the rows it had from `.0` on.
    Variables(usize, Vec<Variable>),
    /// The class order before the link's class order replaced it.
    ClassOrder(byond_dmb::dmb::ClassOrder),
    /// A class record written over (a class of the set).
    Class(usize, byond_dmb::dmb::Class),
    /// The class table was cut to `.0` rows and grown again; `.1` are the rows it had from `.0` on.
    Classes(usize, Vec<byond_dmb::dmb::Class>),
    /// The list table was cut to `.0` rows and grown again; `.1` are the rows it had from `.0` on.
    Lists(usize, Vec<Arc<Vec<u32>>>),
    /// The procedure table was cut to `.0` rows and grown again (procedures added); `.1` are the rows it had from `.0` on.
    Procs(usize, Vec<Proc>),
    /// The composition state's procedure slots and unit roster before procedures were added.
    Procedures(Arc<Vec<procedure_plan::Slot<crate::lowering::UnitIdentity>>>, Vec<crate::lowering::UnitIdentity>),
    /// The composition state's declaration records and header recipes before a composition over a class set replaced
    /// them.
    ClassState(crate::class_projection::FieldRecords, crate::class_projection::ClassRecipes),
}
#[derive(Default)]
struct UndoLog(Vec<Undo>);
impl UndoLog {
    /// The list, procedure and variable rows written, each once, and the string and variable tails cut and grown; None
    /// when a class record or the list table's length changed (the encoder then writes every table, reusing rows).
    fn changed_rows(&self) -> Option<byond_dmb::dmb::ChangedRows> {
        let mut changed = byond_dmb::dmb::ChangedRows::default();
        for undo in &self.0 {
            match undo {
                Undo::Class(..) | Undo::Classes(..) | Undo::Lists(..) | Undo::Procs(..) => return None,
                Undo::ClassState(..) | Undo::Procedures(..) => {}
                Undo::Proc(index, _) => changed.procs.push(*index),
                Undo::List(index, _) => changed.lists.push(*index),
                Undo::Variable(index, _) => changed.variables.push(*index),
                Undo::Strings(keep, old) => changed.strings = Some((*keep, old.clone())),
                Undo::Variables(keep, old) => changed.variable_tail = Some((*keep, keep + old.len())),
                Undo::Certificate(..) | Undo::ClassOrder(_) => {}
            }
        }
        for rows in [&mut changed.lists, &mut changed.procs, &mut changed.variables] {
            rows.sort_unstable();
            rows.dedup();
        }
        Some(changed)
    }
    fn restore(self, dmb: &mut Dmb, state: &mut ComposeState) {
        for undo in self.0.into_iter().rev() {
            match undo {
                Undo::Proc(index, row) => dmb.procs[index] = row,
                Undo::List(index, row) => dmb.lists.set_shared(index, row),
                Undo::Variable(index, row) => dmb.variables[index] = row,
                Undo::Certificate(index, Some(row)) => {
                    state.certificates.insert(index, row);
                }
                Undo::Certificate(index, None) => {
                    state.certificates.remove(&index);
                }
                Undo::Strings(keep, rows) => {
                    dmb.strings.truncate(keep);
                    dmb.strings.extend(rows);
                }
                Undo::Variables(keep, rows) => {
                    dmb.variables.truncate(keep);
                    dmb.variables.extend(rows);
                }
                Undo::ClassOrder(order) => dmb.class_order = order,
                Undo::Class(index, row) => dmb.classes[index] = row,
                Undo::Classes(keep, rows) => {
                    dmb.classes.truncate(keep);
                    dmb.classes.extend(rows);
                }
                Undo::Lists(keep, rows) => {
                    dmb.lists.resize_shared(keep, unwritten_list());
                    for row in rows {
                        dmb.lists.push_shared(row);
                    }
                }
                Undo::ClassState(fields, recipes) => {
                    state.fields = fields;
                    state.recipes = recipes;
                }
                Undo::Procs(keep, rows) => {
                    dmb.procs.truncate(keep);
                    dmb.procs.extend(rows);
                }
                Undo::Procedures(procedures, units) => {
                    state.procedures = procedures;
                    state.units = units;
                }
            }
        }
    }
}

/// A row of the procedure table the delta dirtied.
#[derive(Clone, Copy)]
enum DirtyRow {
    Unit(usize),
    Helper(usize),
}

/// What a request composes from the delta: the procedure-table rows it rewrites and the class set whose records, lists
/// and declaration records it writes again (`ProjectionOutput::class_set`; empty: no class changed).
struct Admitted {
    rows: Vec<DirtyRow>,
    set: BTreeSet<SymbolId>,
    /// With procedures added: every unit's slot (the retained ones, their artifacts at the current roster, then the added
    /// ones at the table's end) and the current unit roster.
    procedures: Option<(Arc<Vec<procedure_plan::Slot<crate::lowering::UnitIdentity>>>, Vec<crate::lowering::UnitIdentity>)>,
}

/// The link keys a class of `set` owns: its class record and its class-side lists (its declaration records are
/// `Key::Variable { owner, .. }`).
fn set_keys(set: &BTreeSet<SymbolId>) -> HashSet<Key> {
    use crate::symbolic::{ClassListOwner, DECLARATIONS_LIST, INITIAL_VALUES_LIST, OVERRIDES_LIST, PROC_LIST, VERB_LIST};
    set.iter()
        .flat_map(|&path| {
            [VERB_LIST, PROC_LIST, INITIAL_VALUES_LIST, DECLARATIONS_LIST, OVERRIDES_LIST]
                .into_iter()
                .map(move |slot| crate::symbolic::class_list_key(ClassListOwner::Class(path), slot))
                .chain([Key::Type(path)])
        })
        .collect()
}

/// Why this request composes in full (Err), else what it composes from the delta.
fn admit(
    state: &ComposeState,
    engine: &[u8],
    batch: &FrozenBatch,
    projection: &crate::class_projection::ClassProjection,
    values: &dyn crate::class_projection::TypeValuePolicy,
    stage: Option<&dyn NonTextOutputStage>,
    symbols: &SymbolTable,
) -> Result<Admitted, String> {
    let delta = batch.tables.delta().ok_or("the link has no delta")?;
    if delta.full {
        return Err("the link was rebuilt".into());
    }
    if !delta.relative_to(&state.bindings) {
        return Err("the link delta is not relative to the retained model's bindings".into());
    }
    if xxhash_rust::xxh3::xxh3_128(engine) != state.engine {
        return Err("the engine image changed".into());
    }
    // The classes whose own projection entries changed; a part that is not per class composes in full.
    let set = state
        .projection
        .class_set(&projection.output(), symbols)
        .map_err(|part| format!("class projection changed ({part})"))?;
    if !set.is_empty() {
        if let Some(reason) = crate::class_projection::scope_refusal(projection, &batch.tables, &set)
            .map_err(|error| format!("class set: {error:?}"))?
        {
            return Err(reason);
        }
        // A class initializer is attached to its class record by the procedure emission, which a class set does not run.
        if let Some(identity) = batch.initializers.iter().map(|unit| unit.identity).find(
            |identity| matches!(identity, dm_link::InitializerIdentity::Class(owner) if set.contains(owner)),
        ) {
            return Err(format!("a class of the set has an initializer ({identity:?})"));
        }
    }
    let owned = set_keys(&set);
    let of_set = |key: &Key| match key {
        Key::Variable { owner, .. } => set.contains(owner),
        Key::Type(_) | Key::ListRow { .. } => owned.contains(key),
        _ => false,
    };
    // Procedures added (a `proc` or `verb` declared or overridden anew): the link numbers each at the procedure table's
    // end; its row and its three lists are written like a dirty unit's, and its class is of the set (the class's procedure
    // list is written again).
    let added_keys: HashSet<Key> = delta.added.iter().map(|(key, _)| *key).collect();
    let added_units: Vec<(usize, crate::lowering::UnitIdentity)> = batch
        .units
        .iter()
        .enumerate()
        .map(|(index, unit)| (index, unit.lowered.identity))
        .filter(|(_, identity)| added_keys.contains(&crate::symbolic::unit_key(*identity)))
        .collect();
    if let Some((_, identity)) = added_units.iter().find(|(_, identity)| !set.contains(&identity.owner)) {
        return Err(format!("an added procedure's class is not of the set ({:?})", crate::symbolic::unit_key(*identity)));
    }
    let added_lists: HashSet<Key> = added_units
        .iter()
        .flat_map(|(_, identity)| {
            [crate::symbolic::CODE_LIST, crate::symbolic::LOCALS_LIST, crate::symbolic::ARGUMENTS_LIST]
                .map(|slot| crate::symbolic::procedure_list_key(crate::symbolic::unit_key(*identity), slot))
        })
        .collect();
    let added_unit = |key: &Key| {
        matches!(key, Key::Proc { .. } | Key::Verb { .. })
            && added_units.iter().any(|(_, identity)| crate::symbolic::unit_key(*identity) == *key)
    };
    // String and local-variable keys may come or go (the tables' tails, `resize_tails`), the set's own keys and the added
    // procedures' keys and lists may come; any other key change, a move or a slot change composes in full.
    let tails = |key: &Key| {
        matches!(key, Key::String(_) | Key::LocalVariable { .. })
            || of_set(key)
            || added_unit(key)
            || added_lists.contains(key)
    };
    // A removal fills its hole with the table's highest row (the link's swap-remove): a set's own declaration record or
    // class list may move so, its writer writes it at its new index (`resize_tails` cuts the vacated end).
    let movable = |key: &Key| matches!(key, Key::Variable { .. } | Key::ListRow { .. }) && of_set(key);
    if !delta.same_bindings()
        && (!delta.moved.iter().all(|(key, _, _)| movable(key))
            || delta.slots_changed
            || !delta.added.iter().chain(&delta.removed).all(|(key, _)| tails(key)))
    {
        let other = delta
            .added
            .iter()
            .chain(&delta.removed)
            .map(|(key, _)| key)
            .find(|key| !tails(key))
            .or_else(|| delta.moved.iter().map(|(key, _, _)| key).find(|key| !movable(key)))
            .map_or(String::new(), |key| format!("; first other: {key:?}"));
        return Err(format!(
            "keys changed ({} added, {} removed, {} moved{other})",
            delta.added.len(),
            delta.removed.len(),
            delta.moved.len()
        ));
    }
    if !delta.removed_contributors.is_empty() {
        return Err(format!("{} link contributors removed", delta.removed_contributors.len()));
    }
    if let Some(key) = delta.content_changed.iter().find(|key| {
        !(matches!(
            key,
            Key::Proc { .. } | Key::Verb { .. } | Key::ArgumentSource { .. } | Key::LocalVariable { .. } | Key::String(_)
        ) || of_set(key))
    }) {
        return Err(format!("content of {key:?} changed"));
    }
    let fresh: HashSet<usize> = added_units.iter().map(|(index, _)| *index).collect();
    if !state.units.iter().copied().eq(batch
        .units
        .iter()
        .enumerate()
        .filter(|(index, _)| !fresh.contains(index))
        .map(|(_, unit)| unit.lowered.identity))
        || !state
            .helpers
            .iter()
            .copied()
            .eq(batch.helpers.iter().map(|helper| crate::symbolic::helper_key(helper.owner, helper.argument)))
        || !state.initializers.iter().copied().eq(batch.initializers.iter().map(|unit| unit.identity))
    {
        return Err("the procedure, helper or initializer roster changed".into());
    }
    match values.output_identity() {
        Some(identity) => {
            if let Some(part) = identity.difference_outside(state.values.as_ref(), &set) {
                return Err(format!("{part} changed"));
            }
        }
        None => return Err("type answers are not comparable".into()),
    }
    match (stage, &state.stage) {
        (None, None) => {}
        (Some(stage), Some(retained)) => match stage.output_identity() {
            Some(identity) => {
                if let Some(part) = identity.difference_outside(retained.as_ref(), &set) {
                    return Err(format!("non-text output changed ({part})"));
                }
            }
            None => return Err("non-text output is not comparable".into()),
        },
        _ => return Err("non-text stage presence changed".into()),
    }
    let mut rows = Vec::new();
    // The added procedures' slots follow the retained ones (the link numbers them past every row); the retained slots'
    // artifacts are their units' indexes in the current roster.
    let procedures = if added_units.is_empty() {
        None
    } else {
        let kept: Vec<usize> = (0..batch.units.len()).filter(|index| !fresh.contains(index)).collect();
        let mut slots = Vec::with_capacity(state.procedures.len() + added_units.len());
        for slot in state.procedures.iter() {
            let artifact = match slot.artifact {
                Some(artifact) => Some(*kept.get(artifact).ok_or("a retained procedure slot's unit is past the roster")?),
                None => None,
            };
            slots.push(procedure_plan::Slot { artifact, ..*slot });
        }
        let mut added: Vec<(u32, usize, crate::lowering::UnitIdentity)> = Vec::with_capacity(added_units.len());
        for &(index, identity) in &added_units {
            let table_index = batch.tables.index(crate::symbolic::unit_key(identity)).ok_or("an added unit is not linked")?;
            added.push((table_index, index, identity));
        }
        added.sort_unstable_by_key(|(table_index, _, _)| *table_index);
        for (table_index, index, identity) in added {
            if slots.last().is_some_and(|last: &procedure_plan::Slot<_>| last.table_index >= table_index) {
                return Err(format!("an added procedure is not past the retained ones (row {table_index})"));
            }
            rows.push(DirtyRow::Unit(slots.len()));
            slots.push(procedure_plan::Slot { table_index, identity, artifact: Some(index) });
        }
        Some((Arc::new(slots), batch.units.iter().map(|unit| unit.lowered.identity).collect::<Vec<_>>()))
    };
    let slots = procedures.as_ref().map_or(&state.procedures, |(slots, _)| slots);
    for id in &delta.dirty {
        match id {
            dm_link::session::ContributorId::Base(_) => {}
            // An added procedure is written as one of the rows above.
            dm_link::session::ContributorId::Keyed(key) if added_keys.contains(key) && matches!(key, Key::Proc { .. } | Key::Verb { .. }) => {}
            dm_link::session::ContributorId::Keyed(key @ (Key::Proc { .. } | Key::Verb { .. })) => {
                let index = batch.tables.index(*key).ok_or("a dirty unit is not linked")?;
                let slot = slots
                    .binary_search_by_key(&index, |slot| slot.table_index)
                    .map_err(|_| "a dirty unit has no procedure slot")?;
                let identity = slots[slot].identity;
                rows.push(DirtyRow::Unit(slot));
                for (helper, row) in state.helper_slots.iter().enumerate() {
                    if let Key::ArgumentSource { owner, name, verb, occurrence, .. } = row.identity {
                        if owner == identity.owner
                            && name == identity.name
                            && occurrence == identity.occurrence
                            && verb == (identity.namespace == crate::lowering::Namespace::Verb)
                        {
                            rows.push(DirtyRow::Helper(helper));
                        }
                    }
                }
            }
            // A class of the set: its record, lists and declaration records are written again.
            dm_link::session::ContributorId::Keyed(key) if of_set(key) => {}
            dm_link::session::ContributorId::Keyed(key) => {
                return Err(format!("dirty contributor {key:?} is not a procedure"));
            }
        }
    }
    Ok(Admitted { rows, set, procedures })
}

/// Compose from the delta when the request admits it: `Ok(None)` composes in full (the reason is logged).
#[allow(clippy::too_many_arguments)]
pub(super) fn compose(
    engine: &[u8],
    batch: &mut owned::BatchAccess<'_>,
    symbols: &SymbolTable,
    projection: &crate::class_projection::ClassProjection,
    values: &dyn crate::class_projection::TypeValuePolicy,
    stage: Option<&dyn NonTextOutputStage>,
    executor: Option<&dm_exec::BuildExecutor>,
    generation: &RetainedGeneration,
) -> Result<Option<byond_dmb::dmb::EncodedDmb>, CompositionError> {
    let timer = dm_profile::detail_timer("compose.delta.admit");
    let Some(retained) = generation.take_for_delta() else {
        if report() {
            crate::daemon_eprintln!("native compose: full (no retained model with its composition state)");
        }
        return Ok(None);
    };
    let (mut dmb, seed, mut state, encoded) = retained;
    // The retained list encoding, taken before any row changes (a changed list tail clears it): the encode reuses its
    // unchanged rows.
    let rows_previous = dmb.lists.encoded_rows();
    let mut undo = UndoLog::default();
    let admitted = admit(&state, engine, batch, projection, values, stage, symbols).and_then(|Admitted { rows, set, procedures }| {
        if seed.admit_same(&dmb).is_none() {
            return Err("the retained string seed does not cover the retained model".into());
        }
        // An added local variable is written by its procedure's re-emission: it must be a dirty unit's.
        let slots = procedures.as_ref().map_or(&state.procedures, |(slots, _)| slots);
        let rewritten: Vec<Key> = rows
            .iter()
            .filter_map(|row| match row {
                DirtyRow::Unit(slot) => Some(crate::symbolic::unit_key(slots[*slot].identity)),
                DirtyRow::Helper(_) => None,
            })
            .collect();
        let delta = batch.tables.delta().ok_or("the link has no delta")?;
        if let Some((key, _)) = delta.added.iter().find(|(key, _)| match key {
            Key::LocalVariable { slot, .. } => {
                !rewritten.iter().any(|owner| crate::symbolic::local_variable_key(*owner, *slot) == *key)
            }
            _ => false,
        }) {
            return Err(format!("an added local variable belongs to no rewritten procedure ({key:?})"));
        }
        // The model stays in class slots; a changed class order is the write's (`Dmb::class_order`).
        let order = crate::composition::class_order_of(&batch.tables).map_err(|error| format!("{error:?}"))?;
        if order != dmb.class_order {
            undo.0.push(Undo::ClassOrder(std::mem::replace(&mut dmb.class_order, order)));
        }
        let tails = resize_tails(&mut dmb, &mut undo, &batch.tables)?;
        let (index, next_seed) = match tails.strings {
            None => (seed.admit_same(&dmb).ok_or("the retained string seed does not cover the retained model")?, None),
            Some(_) => {
                // The table's tail changed: keep the seed's index of the rows before it and index the new tail.
                let _timer = dm_profile::detail_timer("compose.delta.string_index");
                let keep = undo
                    .0
                    .iter()
                    .find_map(|undo| match undo {
                        Undo::Strings(keep, _) => Some(*keep),
                        _ => None,
                    })
                    .ok_or("the string tail change was not recorded")?;
                let (index, next) = seed.extend(&dmb, keep).map_err(|error| format!("string index: {error:?}"))?;
                if verify_enabled() {
                    let equal = next.equals_built(&dmb).map_err(|error| format!("string index: {error:?}"))?;
                    crate::daemon_eprintln!(
                        "native compose verify: string index {} the built one (tail from row {keep})",
                        if equal { "equals" } else { "differs from" }
                    );
                    if !equal {
                        return Err("the extended string index differs from the built one".into());
                    }
                }
                (index, Some(next))
            }
        };
        // The added procedures' slots and roster are the state the rewrite writes from (undone with the rest).
        if let Some((procedures, units)) = procedures {
            let procedures = std::mem::replace(&mut state.procedures, procedures);
            let units = std::mem::replace(&mut state.units, units);
            undo.0.push(Undo::Procedures(procedures, units));
        }
        Ok((rows, set, index, tails, next_seed))
    });
    let (rows, set, mut string_index, tails, next_seed) = match admitted {
        Ok(admitted) => admitted,
        Err(reason) => {
            if report() {
                crate::daemon_eprintln!("native compose: full ({reason})");
            }
            undo.restore(&mut dmb, &mut state);
            if let Some(rows) = rows_previous {
                dmb.lists.retain_encoded_rows(rows);
            }
            generation.give_back(dmb, seed, state, encoded);
            return Ok(None);
        }
    };
    drop(timer);
    let final_header = dmb.header.clone();
    let classes = if set.is_empty() {
        Ok(())
    } else {
        rewrite_classes(
            &mut dmb,
            &mut undo,
            &mut state,
            &mut string_index,
            engine,
            &tails,
            &set,
            ClassInputs { tables: &batch.tables, projection, values, symbols, generation },
        )
    };
    let result = classes.and_then(|()| if verify_enabled() {
        // The verify composition links every unit again, so the rewrite must not take the units' images.
        let mut borrowed = owned::BatchAccess::Borrowed(&**batch);
        rewrite(&mut dmb, &mut undo, &mut state, string_index, &mut borrowed, &rows, projection, symbols, generation)
    } else {
        rewrite(&mut dmb, &mut undo, &mut state, string_index, batch, &rows, projection, symbols, generation)
    })
    .and_then(|()| {
        // Every list row the tables grew by was written (by a class of the set or an added procedure).
        let from = dmb.lists.len() - tails.lists.map_or(0, |(_, added)| added);
        let unwritten = unwritten_list();
        match (from..dmb.lists.len()).find(|&index| dmb.lists.shared(index).is_some_and(|row| Arc::ptr_eq(row, &unwritten))) {
            Some(index) => Err(unsupported(format!("grown list row {index} was not written"))),
            None => Ok(()),
        }
    })
    .and_then(|()| finish(&mut dmb, &state.certificates, projection, &state.header, executor));
    if let Err(error) = result {
        // Undone, the model is the retained one again; the full composition decides this request.
        undo.restore(&mut dmb, &mut state);
        dmb.header = final_header;
        if let Some(rows) = rows_previous {
            dmb.lists.retain_encoded_rows(rows);
        }
        generation.give_back(dmb, seed, state, encoded);
        crate::daemon_eprintln!("native compose: full (the composition from the delta failed and was undone: {error:?})");
        return Ok(None);
    }
    let mut verified_model = None;
    if verify_enabled() {
        let _timer = dm_profile::detail_timer("compose.delta.verify");
        let full = compose_records_core(
            engine,
            owned::BatchAccess::Borrowed(&**batch),
            symbols,
            Some((projection, values)),
            stage,
            executor,
            None,
            Mode::FinalModel,
        )?;
        let Composed::Model(full) = full else {
            return Err(unsupported("verify composition returned no model"));
        };
        let differences = compare(&full, &dmb, &batch.tables, 20);
        for line in &differences {
            crate::daemon_eprintln!("native compose verify mismatch: {line}");
        }
        crate::daemon_eprintln!(
            "native compose verify: {} mismatches ({} procedure rows, {} lists, {} variables)",
            differences.len(),
            dmb.procs.len(),
            dmb.lists.len(),
            dmb.variables.len()
        );
        if !differences.is_empty() {
            undo.restore(&mut dmb, &mut state);
            dmb.header = final_header;
            if let Some(rows) = rows_previous {
                dmb.lists.retain_encoded_rows(rows);
            }
            generation.give_back(dmb, seed, state, encoded);
            crate::daemon_eprintln!("native compose: full (the composition from the delta differs from the full one; undone)");
            return Ok(None);
        }
        verified_model = Some(full);
    }
    let same_header = dmb.header == final_header;
    let (units, helpers) = rows.iter().fold((0, 0), |(units, helpers), row| match row {
        DirtyRow::Unit(_) => (units + 1, helpers),
        DirtyRow::Helper(_) => (units, helpers + 1),
    });
    if report() {
        crate::daemon_eprintln!(
            "native compose: delta ({units} procedure rows, {helpers} helper rows, {} classes rewritten{}; {} writes undoable)",
            set.len(),
            tails.report(),
            undo.0.len()
        );
    }
    let seed = next_seed.unwrap_or(seed);
    state.bindings = batch.tables.binding_tables();
    if !set.is_empty() {
        // The next request's class set is relative to this composition's projection and answers.
        state.projection = projection.output();
        state.values = values.output_identity().ok_or_else(|| unsupported("type answers are not comparable"))?;
        // The non-text stage was admitted outside the set; its identity carries the answers too.
        if let Some(stage) = stage {
            state.stage = Some(stage.output_identity().ok_or_else(|| unsupported("non-text output is not comparable"))?);
        }
    }
    // The encode is its own stage of the request timeline (wall and CPU, `stages.py` column `encode`).
    dm_profile::request_mark("compilation.encode_begin");
    let timer = dm_profile::detail_timer("compose.delta.encode");
    let mut inputs = generation::CertifiedGenerationInputs::after_validation(dmb)
        .with_string_seed(Some(seed))
        .with_compose_state(state)
        .with_previous_rows(rows_previous);
    if same_header {
        // The undo log names every row and table tail the delta wrote; nothing else differs from the previous image.
        if let Some(changed) = undo.changed_rows() {
            inputs = inputs.with_changed_rows(changed);
        }
    }
    let encoded = generation.encode(inputs, executor)?;
    drop(timer);
    dm_profile::request_mark("compilation.encoded");
    if let Some(full) = verified_model {
        // The image too: the delta's bytes against the full model's canonical encoding.
        let _timer = dm_profile::detail_timer("compose.delta.verify");
        let fresh = generation::encode_model(&full, executor)?;
        if fresh.bytes() == encoded.bytes() {
            crate::daemon_eprintln!("native compose verify: image equal ({} bytes)", encoded.len());
        } else {
            let first = fresh.bytes().iter().zip(encoded.bytes()).position(|(a, b)| a != b);
            crate::daemon_eprintln!(
                "native compose verify mismatch: image differs ({} bytes full, {} delta, first difference at {:?})",
                fresh.len(),
                encoded.len(),
                first
            );
            return Err(unsupported("the delta's image differs from the full composition's"));
        }
    }
    Ok(Some(encoded))
}

/// What `resize_tails` cut and added: (rows cut, rows added) per table, None where the table did not change.
#[derive(Default)]
struct Tails {
    procs: Option<(usize, usize)>,
    strings: Option<(usize, usize)>,
    variables: Option<(usize, usize)>,
    classes: Option<(usize, usize)>,
    lists: Option<(usize, usize)>,
}
impl Tails {
    fn report(&self) -> String {
        [
            ("procedures", self.procs),
            ("strings", self.strings),
            ("variables", self.variables),
            ("classes", self.classes),
            ("lists", self.lists),
        ]
            .into_iter()
            .filter_map(|(name, change)| change.map(|(cut, added)| format!(", {name}: {cut} cut, {added} added")))
            .collect()
    }
}

/// The rows a table of `len` rows keeps and its new length when the delta removed and added keys only at its end:
/// removed rows must be the last ones (reserved padding above or below a removed row goes with it), added rows follow
/// the kept ones (reserved indexes padded between them, as the full composition pads them).
fn tail_shape(
    len: usize,
    mut removed: Vec<u32>,
    mut added: Vec<u32>,
    reserved: &dyn Fn(u32) -> bool,
    table: &str,
) -> Result<(usize, usize), String> {
    removed.sort_unstable();
    added.sort_unstable();
    let mut keep = len;
    for &index in removed.iter().rev() {
        while keep > 0 && reserved(keep as u32 - 1) && keep as u32 - 1 > index {
            keep -= 1;
        }
        if keep == 0 || index as usize != keep - 1 {
            return Err(format!("a removed {table} key is not at the table's end (row {index}, {keep} rows)"));
        }
        keep -= 1;
    }
    // A table never ends in reserved padding: the full composition pads only below a row it writes.
    while !removed.is_empty() && keep > 0 && reserved(keep as u32 - 1) {
        keep -= 1;
    }
    let mut end = keep;
    for &index in &added {
        while end < index as usize && reserved(end as u32) {
            end += 1;
        }
        if index as usize != end {
            return Err(format!("an added {table} key does not follow the kept rows (row {index}, {end} rows)"));
        }
        end += 1;
    }
    Ok((keep, end))
}

/// Bring the tables to the link's rows when only their tails changed. Every string is one the link numbered
/// (composition appends none), so the string table is the link's: added rows get their content. Variable records
/// (a dirty procedure's locals, a set class's declarations), class records (a set class) and list rows (a set class's
/// lists) added at their table's end are left unwritten for their writers (class records as the placeholder record the
/// full composition starts from). Recorded for undo.
fn resize_tails(dmb: &mut Dmb, undo: &mut UndoLog, tables: &dm_link::LinkTables) -> Result<Tails, String> {
    let delta = tables.delta().ok_or("the link has no delta")?;
    // Per table, the rows the delta vacates (removed keys' and moved keys' old rows) and fills (added keys' and moved
    // keys' new rows): a row both vacated and filled stays (its writer writes it again), the others are the table's
    // cut end and its grown end.
    let shape = |table: dm_link::Table| -> (Vec<u32>, Vec<u32>) {
        let vacated: BTreeSet<u32> = delta
            .removed
            .iter()
            .filter(|(key, _)| key.table() == table)
            .map(|&(_, index)| index)
            .chain(delta.moved.iter().filter(|(key, _, _)| key.table() == table).map(|&(_, old, _)| old))
            .collect();
        let filled: BTreeSet<u32> = delta
            .added
            .iter()
            .filter(|(key, _)| key.table() == table)
            .map(|&(_, index)| index)
            .chain(delta.moved.iter().filter(|(key, _, _)| key.table() == table).map(|&(_, _, new)| new))
            .collect();
        (vacated.difference(&filled).copied().collect(), filled.difference(&vacated).copied().collect())
    };
    let mut tails = Tails::default();
    let none = |_: u32| false;
    // Procedure rows (procedures added): the grown rows are left for their writers; reserved rows keep the sentinel the
    // full composition writes there.
    let (removed, added) = shape(dm_link::Table::Procedure);
    if !removed.is_empty() || !added.is_empty() {
        let len = dmb.procs.len();
        let reserved = |index: u32| dm_link::is_reserved_table_index(dm_link::Table::Procedure, index);
        let (keep, end) = tail_shape(len, removed, added, &reserved, "procedure")?;
        undo.0.push(Undo::Procs(keep, dmb.procs[keep..].to_vec()));
        dmb.procs.truncate(keep);
        // A row to be written holds the sentinel record until its writer replaces it (`emit_at`).
        dmb.procs.resize(end, crate::composition::procedure_sentinel());
        tails.procs = Some((len - keep, end - keep));
    }
    // Variable records.
    let (removed, added) = shape(dm_link::Table::Variable);
    if !removed.is_empty() || !added.is_empty() {
        let len = dmb.variables.len();
        let (keep, end) = tail_shape(len, removed, added, &none, "variable")?;
        undo.0.push(Undo::Variables(keep, dmb.variables[keep..].to_vec()));
        dmb.variables.truncate(keep);
        dmb.variables.resize(end, crate::composition::UNWRITTEN_VARIABLE);
        tails.variables = Some((len - keep, end - keep));
    }
    // Class records.
    let (removed, added) = shape(dm_link::Table::Type);
    if !removed.is_empty() || !added.is_empty() {
        let len = dmb.classes.len();
        let (keep, end) = tail_shape(len, removed, added, &none, "class")?;
        let mut placeholder = dmb.classes.first().cloned().ok_or("the retained model has no classes")?;
        placeholder.initial_ids[0] = byond_dmb::ids::NONE;
        undo.0.push(Undo::Classes(keep, dmb.classes[keep..].to_vec()));
        dmb.classes.truncate(keep);
        dmb.classes.resize(end, placeholder);
        tails.classes = Some((len - keep, end - keep));
    }
    // List rows.
    let (removed, added) = shape(dm_link::Table::List);
    if !removed.is_empty() || !added.is_empty() {
        let len = dmb.lists.len();
        let reserved = |index: u32| dm_link::is_reserved_table_index(dm_link::Table::List, index);
        let (keep, end) = tail_shape(len, removed, added, &reserved, "list")?;
        undo.0.push(Undo::Lists(keep, dmb.lists.storage()[keep..].to_vec()));
        dmb.lists.resize_shared(keep, unwritten_list());
        for index in keep..end {
            dmb.lists.push_shared(if reserved(index as u32) { Arc::new(Vec::new()) } else { unwritten_list() });
        }
        tails.lists = Some((len - keep, end - keep));
    }
    // Strings.
    let is_string = |key: &Key| matches!(key, Key::String(_));
    if !delta.added.iter().chain(&delta.removed).any(|(key, _)| is_string(key)) {
        return Ok(tails);
    }
    let len = dmb.strings.len();
    let (removed, added_rows) = shape(dm_link::Table::String);
    let (keep, _) = tail_shape(len, removed, added_rows, &|index| dm_link::is_reserved_string_index(index), "string")?;
    let mut added: Vec<(u32, Vec<u8>)> = Vec::with_capacity(delta.added.len());
    for &(key, index) in delta.added.iter().filter(|(key, _)| is_string(key)) {
        let bytes = tables.content(key).ok_or("an added string key has no content")?;
        added.push((index, bytes.to_vec()));
    }
    added.sort_unstable_by_key(|(index, _)| *index);
    let tail = dmb.strings[keep..].to_vec();
    undo.0.push(Undo::Strings(keep, tail));
    dmb.strings.truncate(keep);
    let count = added.len();
    for (index, data) in added {
        while dmb.strings.len() < index as usize && dm_link::is_reserved_string_index(dmb.strings.len() as u32) {
            dmb.strings.push(DmString { data: Vec::new(), long_chunks: 0 });
        }
        if index as usize != dmb.strings.len() {
            return Err(format!("an added string key is not at the table's end (row {index}, {} rows)", dmb.strings.len()));
        }
        let long_chunks = u16::try_from(data.len() / 65535).map_err(|_| "string too large")?;
        dmb.strings.push(DmString { data, long_chunks });
    }
    tails.strings = Some((len - keep, count));
    Ok(tails)
}

/// The request inputs a composition over a class set writes from.
struct ClassInputs<'a> {
    tables: &'a dm_link::LinkTables,
    projection: &'a crate::class_projection::ClassProjection,
    values: &'a dyn crate::class_projection::TypeValuePolicy,
    symbols: &'a SymbolTable,
    generation: &'a RetainedGeneration,
}

/// Write the class set's records, lists and declaration records again with the full composition's writers over the
/// set (`ClassScope`): each set class starts from its skeleton (`class_projection::class_skeleton`), its old lists and
/// declaration records are cleared, the member and header writers write the set's, and the callback flags are derived
/// again over the whole model (unchanged outside the set, or the request composes in full). Recorded for undo.
#[allow(clippy::too_many_arguments)]
fn rewrite_classes(
    dmb: &mut Dmb,
    undo: &mut UndoLog,
    state: &mut ComposeState,
    string_index: &mut StringIndex,
    engine_bytes: &[u8],
    tails: &Tails,
    set: &BTreeSet<SymbolId>,
    inputs: ClassInputs<'_>,
) -> Result<(), CompositionError> {
    use crate::class_projection::ProjectionError;
    use crate::symbolic::{ClassListOwner, DECLARATIONS_LIST, INITIAL_VALUES_LIST, OVERRIDES_LIST, PROC_LIST, VERB_LIST};
    let _timer = dm_profile::detail_timer("compose.delta.classes");
    let ClassInputs { tables, projection, values, symbols, generation } = inputs;
    let projected = |error: ProjectionError| unsupported(format!("class set {error:?}"));
    let strings = dmb.strings.len();
    let engine = Dmb::from_bytes(engine_bytes).map_err(CompositionError::Decode)?;
    let engine_paths: HashMap<&[u8], usize> = engine
        .classes
        .iter()
        .enumerate()
        .filter_map(|(index, class)| engine.string(class.path_string_id()).map(|path| (path, index)))
        .collect();
    let parents: HashMap<SymbolId, Option<SymbolId>> =
        projection.types.iter().map(|ty| (ty.path, ty.parent)).collect();
    // Skeletons: every set class that still exists starts from its nearest engine ancestor's record.
    let mut slots = HashSet::new();
    for &path in set.iter().filter(|path| parents.contains_key(path)) {
        let spelling = text(symbols, path)?;
        if engine_paths.contains_key(spelling.as_bytes()) {
            return Err(unsupported(format!("engine class {spelling} is in the class set")));
        }
        let slot = tables.index(Key::Type(path)).ok_or(CompositionError::MissingSymbol(path))? as usize;
        let skeleton = crate::class_projection::class_skeleton(
            &engine,
            &engine_paths,
            dmb,
            &parents,
            tables,
            symbols,
            string_index,
            path,
        )
        .map_err(projected)?;
        let old = std::mem::replace(
            dmb.classes.get_mut(slot).ok_or_else(|| unsupported("a set class is past the class table"))?,
            skeleton,
        );
        undo.0.push(Undo::Class(slot, old));
        slots.insert(slot);
    }
    // The set's old lists and declaration records: unwritten again, for their writers.
    let unwritten = unwritten_list();
    let mut cleared_lists = Vec::new();
    for &path in set {
        for slot in [VERB_LIST, PROC_LIST, INITIAL_VALUES_LIST, DECLARATIONS_LIST, OVERRIDES_LIST] {
            let Some(index) = tables.index(crate::symbolic::class_list_key(ClassListOwner::Class(path), slot)) else {
                continue;
            };
            let index = index as usize;
            if let Some(old) = dmb.lists.shared(index).filter(|row| !Arc::ptr_eq(row, &unwritten)).cloned() {
                undo.0.push(Undo::List(index, old));
                dmb.lists.set_shared(index, Arc::clone(&unwritten));
            }
            cleared_lists.push(index);
        }
    }
    let mut cleared_variables = Vec::new();
    for field in projection.fields.iter().filter(|field| set.contains(&field.owner)) {
        let Some(index) = tables.index(Key::Variable { owner: field.owner, name: field.name }) else {
            continue;
        };
        let index = index as usize;
        let row = dmb.variables.get(index).cloned().ok_or_else(|| unsupported("a set record is past the table"))?;
        if row != UNWRITTEN_VARIABLE {
            undo.0.push(Undo::Variable(index, row));
            dmb.variables[index] = UNWRITTEN_VARIABLE;
        }
        cleared_variables.push(index);
    }
    // The writers, over the set.
    let scope = crate::class_projection::ClassScope { owners: set, declarations: &state.fields, recipes: &state.recipes };
    let roster = crate::class_projection::roster_of_tables(tables);
    let mut lists = crate::class_projection::class_lists::ClassLists::default();
    let fields = crate::class_projection::materialize_members_scoped(
        dmb,
        projection,
        (tables, (*state.mobs).clone()),
        symbols,
        values,
        string_index,
        Some(&roster),
        &mut lists,
        Some(&scope),
    )
    .map_err(projected)?;
    let recipes = crate::class_projection::finalize_headers_scoped(
        dmb,
        &engine,
        projection,
        tables,
        symbols,
        string_index,
        Some(&roster),
        Some(generation.header_recipes.as_ref()),
        &mut lists,
        Some(&scope),
    )
    .map_err(projected)?;
    // The footer is the one list outside the set the writers may lay out again (its shared records' order).
    // Its row is unwritten for the flush (a list row is written once) and given back when the writers left it alone.
    let footer = dmb.variable_footer as usize;
    let footer_before = dmb.lists.shared(footer).cloned();
    if footer_before.is_some() {
        dmb.lists.set_shared(footer, Arc::clone(&unwritten));
    }
    let flushed = lists.flush(dmb, Some(tables)).map_err(projected);
    if let Some(old) = footer_before {
        if dmb.lists.shared(footer).is_some_and(|row| Arc::ptr_eq(row, &unwritten)) {
            dmb.lists.set_shared(footer, old);
        } else {
            crate::daemon_eprintln!("native compose: delta: variable footer laid out again (shared record order)");
            undo.0.push(Undo::List(footer, old));
        }
    }
    flushed?;
    if dmb.variable_footer as usize != footer {
        return Err(unsupported("the variable footer moved to another list row"));
    }
    // The callback flags over the whole model, from the header the full composition derived them on.
    let flags: Vec<u64> = dmb.classes.iter().map(|class| class.flags).collect();
    let header = std::mem::replace(&mut dmb.header, state.callback_headers.0.clone());
    let derived = crate::class_projection::materialize_callback_flags(dmb, projection, tables);
    let after = std::mem::replace(&mut dmb.header, header);
    let outside = dmb
        .classes
        .iter()
        .zip(&flags)
        .enumerate()
        .find(|(slot, (class, before))| class.flags != **before && !slots.contains(slot))
        .map(|(slot, _)| slot);
    if derived.is_err() || outside.is_some() || after != state.callback_headers.1 {
        for (class, before) in dmb.classes.iter_mut().zip(flags) {
            class.flags = before;
        }
        derived.map_err(projected)?;
        return Err(unsupported(match outside {
            Some(slot) => format!("the callback flags of class {slot}, outside the set, changed"),
            None => "the callback header flags changed".into(),
        }));
    }
    if dmb.strings.len() != strings {
        return Err(unsupported("a class of the set interned a string the link did not number"));
    }
    // Every row the set's writers own was written.
    let classes_from = dmb.classes.len() - tails.classes.map_or(0, |(_, added)| added);
    if let Some(slot) = (classes_from..dmb.classes.len()).find(|&slot| dmb.classes[slot].path_string_id() == byond_dmb::ids::NONE) {
        return Err(unsupported(format!("class slot {slot} of the link was not written")));
    }
    // (The grown list rows are checked after the procedure rows too are written: an added procedure's lists are its.)
    if let Some(index) =
        cleared_lists.iter().copied().find(|&index| dmb.lists.shared(index).is_some_and(|row| Arc::ptr_eq(row, &unwritten)))
    {
        return Err(unsupported(format!("list row {index} of the class set was not written")));
    }
    if let Some(index) = cleared_variables.iter().copied().find(|&index| dmb.variables[index] == UNWRITTEN_VARIABLE) {
        return Err(unsupported(format!("variable record {index} of the class set was not written")));
    }
    undo.0.push(Undo::ClassState(
        std::mem::replace(&mut state.fields, fields),
        std::mem::replace(&mut state.recipes, recipes),
    ));
    Ok(())
}

/// Clear and write again every dirty row, recording each write.
#[allow(clippy::too_many_arguments)]
fn rewrite(
    dmb: &mut Dmb,
    undo: &mut UndoLog,
    state: &mut ComposeState,
    mut string_index: StringIndex,
    batch: &mut owned::BatchAccess<'_>,
    rows: &[DirtyRow],
    projection: &crate::class_projection::ClassProjection,
    symbols: &SymbolTable,
    generation: &RetainedGeneration,
) -> Result<(), CompositionError> {
    let _timer = dm_profile::detail_timer("compose.delta.rewrite");
    let strings = dmb.strings.len();
    generation.capture_patch_link(&batch.tables, &state.mobs, batch.initializer_patch_code());
    generation.capture_field_records(state.fields.clone());
    for &row in rows {
        let (index, owner) = match row {
            DirtyRow::Unit(slot) => {
                let slot = &state.procedures[slot];
                (slot.table_index, crate::symbolic::unit_key(slot.identity))
            }
            DirtyRow::Helper(slot) => {
                let slot = &state.helper_slots[slot];
                (slot.table_index, slot.identity)
            }
        };
        clear(dmb, undo, &batch.tables, index, owner)?;
        let (words, features) = match row {
            DirtyRow::Unit(slot) => {
                let slot = state.procedures[slot];
                let unit_index = slot.artifact.ok_or_else(|| unsupported("missing global procedure artifact"))?;
                let words = batch.unit_words(unit_index, &state.mobs).map_err(CompositionError::Link)?;
                let mut metadata = procedure_plan::prepare_metadata(
                    std::slice::from_ref(&slot),
                    batch,
                    Some(projection),
                    symbols,
                    &state.references,
                    None,
                    true,
                );
                let metadata = metadata.pop().ok_or_else(|| unsupported("procedure metadata absent"))??;
                let unit = &batch.units[unit_index];
                let features = unit.bytecode_features().composed_under(&batch.tables);
                emit_at(dmb, index, |dmb| {
                    frame_contribution::emit_numbered(
                        dmb,
                        &mut string_index,
                        unit,
                        Arc::clone(&words),
                        metadata,
                        true,
                        Some(&batch.tables),
                    )
                })?;
                (words, features)
            }
            DirtyRow::Helper(slot) => {
                let slot = state.helper_slots[slot];
                let helper_index = slot.artifact.ok_or_else(|| unsupported("missing helper artifact"))?;
                let words = batch.helper_words(helper_index, &state.mobs).map_err(CompositionError::Link)?;
                let helper = &batch.helpers[helper_index];
                let features = helper.bytecode_features().composed_under(&batch.tables);
                let prefix = helper_metadata::prefix(
                    batch,
                    &state.procedures,
                    helper.owner,
                    helper.argument,
                    helper.frozen.referenced_argument_prefix(),
                )?;
                emit_at(dmb, index, |dmb| {
                    helper_metadata::emit_numbered(
                        dmb,
                        &mut string_index,
                        Arc::clone(&words),
                        &helper.local_names,
                        prefix,
                        Some((owner, &batch.tables)),
                    )
                })?;
                (words, features)
            }
        };
        if dmb.strings.len() != strings {
            return Err(unsupported("a rewritten procedure row interned a string the link did not number"));
        }
        let old = state.certificates.insert(index, (words, features));
        undo.0.push(Undo::Certificate(index, old));
    }
    Ok(())
}

/// Reset the procedure-table row `index` of `owner`, its three lists and its variable records to unwritten, recording the
/// rows they held, so the writers write them once again at their link indexes.
fn clear(
    dmb: &mut Dmb,
    undo: &mut UndoLog,
    tables: &dm_link::LinkTables,
    index: u32,
    owner: Key,
) -> Result<(), CompositionError> {
    let row = dmb
        .procs
        .get(index as usize)
        .cloned()
        .ok_or_else(|| unsupported("a dirty procedure row is past the retained table"))?;
    undo.0.push(Undo::Proc(index as usize, row));
    for slot in [crate::symbolic::CODE_LIST, crate::symbolic::LOCALS_LIST, crate::symbolic::ARGUMENTS_LIST] {
        if let Some(list) = tables.index(crate::symbolic::procedure_list_key(owner, slot)) {
            let old = dmb
                .lists
                .shared(list as usize)
                .cloned()
                .ok_or_else(|| unsupported("a dirty procedure list is past the retained table"))?;
            undo.0.push(Undo::List(list as usize, old));
            dmb.lists.set_shared(list as usize, unwritten_list());
        }
    }
    let mut slot = 0;
    while let Some(variable) = tables.index(crate::symbolic::local_variable_key(owner, slot)) {
        let old = dmb
            .variables
            .get(variable as usize)
            .cloned()
            .ok_or_else(|| unsupported("a dirty variable record is past the retained table"))?;
        undo.0.push(Undo::Variable(variable as usize, old));
        dmb.variables[variable as usize] = UNWRITTEN_VARIABLE;
        slot += 1;
    }
    Ok(())
}

/// Run a writer that appends one procedure row and move that row to `index` (the old row was recorded by `clear`).
fn emit_at(
    dmb: &mut Dmb,
    index: u32,
    write: impl FnOnce(&mut Dmb) -> Result<(), CompositionError>,
) -> Result<(), CompositionError> {
    let len = dmb.procs.len();
    write(dmb)?;
    if dmb.procs.len() != len + 1 {
        return Err(unsupported("a procedure writer did not write exactly one row"));
    }
    dmb.procs.swap_remove(index as usize);
    Ok(())
}

/// The final instruction checks and header flags, the same for both paths: `header` is the header before them.
pub(super) fn finish(
    dmb: &mut Dmb,
    certificates: &final_instructions::Certificates,
    projection: &crate::class_projection::ClassProjection,
    header: &byond_dmb::dmb::Header,
    executor: Option<&dm_exec::BuildExecutor>,
) -> Result<(), CompositionError> {
    let _timer = dm_profile::detail_timer("compose.delta.final_validation");
    dmb.header = header.clone();
    apply_final_flags(dmb, certificates, Some(projection), executor)
}

/// The final instruction validation and the header flags it decides (shared with the full path).
pub(super) fn apply_final_flags(
    dmb: &mut Dmb,
    certificates: &final_instructions::Certificates,
    projection: Option<&crate::class_projection::ClassProjection>,
    executor: Option<&dm_exec::BuildExecutor>,
) -> Result<(), CompositionError> {
    let (external, debug, compat) = final_instructions::validate(dmb, certificates, executor)?;
    let mut source_features = final_instructions::source_features(dmb, certificates)?;
    if let Some(projection) = projection {
        source_features.union(projection.source_features);
    }
    if source_features.world_cpu {
        dmb.header.flags |= 1;
    }
    if source_features.native_graphics {
        dmb.header.flags &= !0x40;
    }
    if external {
        dmb.header.flags |= 0x2000_0000;
    }
    if debug {
        dmb.header.flags |= 0x0002_0000;
    }
    crate::header_compat::apply(dmb, compat);
    // Choose the wide table ABI explicitly for the composed model. No instruction
    // operand is guessed/rebased; shared symbolic linking already fixed those.
    dmb.header.flags |= 0x4000_0000;
    Ok(())
}

/// Every table of two models row for row: the first differences, as (table, index, key, rows).
fn compare(full: &Dmb, delta: &Dmb, tables: &dm_link::LinkTables, limit: usize) -> Vec<String> {
    let mut out = Vec::new();
    let key_of = |table: dm_link::Table, index: usize| -> String {
        tables
            .iter_assignments()
            .find(|(key, at)| *at as usize == index && key.table() == table)
            .map_or_else(|| "no key".to_string(), |(key, _)| format!("{key:?}"))
    };
    if full.header != delta.header {
        out.push(format!("header: full {:?} delta {:?}", full.header, delta.header));
    }
    fn rows<T: PartialEq + std::fmt::Debug>(
        out: &mut Vec<String>,
        limit: usize,
        name: &str,
        table: Option<dm_link::Table>,
        full: &[T],
        delta: &[T],
        key_of: &dyn Fn(dm_link::Table, usize) -> String,
    ) {
        if full.len() != delta.len() {
            out.push(format!("{name}: full has {} rows, delta {}", full.len(), delta.len()));
        }
        for (index, (a, b)) in full.iter().zip(delta).enumerate() {
            if out.len() >= limit {
                return;
            }
            if a != b {
                let key = table.map_or_else(String::new, |table| key_of(table, index));
                out.push(format!("{name}[{index}] {key}: full {a:?} delta {b:?}"));
            }
        }
    }
    rows(&mut out, limit, "classes", Some(dm_link::Table::Type), &full.classes, &delta.classes, &key_of);
    rows(&mut out, limit, "mobs", None, &full.mobs, &delta.mobs, &key_of);
    rows(&mut out, limit, "strings", Some(dm_link::Table::String), &full.strings, &delta.strings, &key_of);
    rows(&mut out, limit, "lists", Some(dm_link::Table::List), full.lists.storage(), delta.lists.storage(), &key_of);
    rows(&mut out, limit, "procs", Some(dm_link::Table::Procedure), &full.procs, &delta.procs, &key_of);
    rows(&mut out, limit, "variables", Some(dm_link::Table::Variable), &full.variables, &delta.variables, &key_of);
    rows(&mut out, limit, "proc_references", None, &full.proc_references, &delta.proc_references, &key_of);
    rows(&mut out, limit, "instances", Some(dm_link::Table::Instance), &full.instances, &delta.instances, &key_of);
    rows(&mut out, limit, "map_objects", None, &full.map_objects, &delta.map_objects, &key_of);
    rows(&mut out, limit, "grid", None, &full.grid, &delta.grid, &key_of);
    rows(&mut out, limit, "resources", None, &full.resources, &delta.resources, &key_of);
    if full.dimensions != delta.dimensions {
        out.push(format!("dimensions: full {:?} delta {:?}", full.dimensions, delta.dimensions));
    }
    if full.variable_footer != delta.variable_footer {
        out.push(format!("variable footer: full {} delta {}", full.variable_footer, delta.variable_footer));
    }
    if full.class_order != delta.class_order {
        out.push(format!(
            "class order: full {:?} delta {:?}",
            full.class_order.positions().map(<[u32]>::len),
            delta.class_order.positions().map(<[u32]>::len)
        ));
    }
    if full.world != delta.world {
        out.push(format!("world: full {:?} delta {:?}", full.world, delta.world));
    }
    out.truncate(limit);
    out
}

#[cfg(test)]
mod tests {
    use super::tail_shape;

    /// Removed rows must be the table's last (reserved padding above one goes with it); added rows follow the kept ones
    /// with reserved indexes padded between.
    #[test]
    fn tails_cut_and_grow_only_at_the_end() {
        let none = |_: u32| false;
        assert_eq!(tail_shape(10, vec![9, 8], vec![], &none, "t"), Ok((8, 8)));
        assert_eq!(tail_shape(10, vec![], vec![11, 10], &none, "t"), Ok((10, 12)));
        assert_eq!(tail_shape(10, vec![9], vec![9, 10], &none, "t"), Ok((9, 11)));
        assert!(tail_shape(10, vec![7], vec![], &none, "t").is_err());
        assert!(tail_shape(10, vec![], vec![11], &none, "t").is_err());
        let reserved = |index: u32| index == 5;
        assert_eq!(tail_shape(5, vec![], vec![6], &reserved, "t"), Ok((5, 7)));
        assert_eq!(tail_shape(7, vec![6], vec![], &reserved, "t"), Ok((5, 5)));
    }
}
