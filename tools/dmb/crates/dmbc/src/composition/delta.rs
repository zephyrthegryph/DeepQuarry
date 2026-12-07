//! Composition from the delta (E2, `tools/dmb/doc/incremental_core.md` section 15).
//!
//! The model a successful composition encoded is retained with what it was composed from (`ComposeState`). The next
//! request composes from the delta when every input other than the procedure-table rows is the same: the link bindings
//! (the delta keeps the previous bindings, relative to this model's), the engine image, the class projection's output
//! parts, the type and resource answers and the non-text stage (compared by their retained identities). The
//! procedure-table rows of the units the link delta marks dirty (with their argument-source helpers) are then cleared and
//! written again at their link indexes by the same writers the full composition uses; every other row is the retained
//! model's. Anything else (a type, class, initializer, list or string change, a key added, removed or moved) composes in
//! full, and the reason is logged (`native compose: full (...)`).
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
}
#[derive(Default)]
struct UndoLog(Vec<Undo>);
impl UndoLog {
    /// The list, procedure and variable rows written, each once, and the string and variable tails cut and grown.
    fn changed_rows(&self) -> byond_dmb::dmb::ChangedRows {
        let mut changed = byond_dmb::dmb::ChangedRows::default();
        for undo in &self.0 {
            match undo {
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
        changed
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

/// Why this request composes in full (None: it may compose from the delta), and the rows it rewrites.
fn admit(
    state: &ComposeState,
    engine: &[u8],
    batch: &FrozenBatch,
    projection: &crate::class_projection::ClassProjection,
    values: &dyn crate::class_projection::TypeValuePolicy,
    stage: Option<&dyn NonTextOutputStage>,
) -> Result<Vec<DirtyRow>, String> {
    let delta = batch.tables.delta().ok_or("the link has no delta")?;
    if delta.full {
        return Err("the link was rebuilt".into());
    }
    if !delta.relative_to(&state.bindings) {
        return Err("the link delta is not relative to the retained model's bindings".into());
    }
    // Only string and local-variable keys may come or go (the tables' tails, `resize_tails`); any other key change, a
    // move or a slot change composes in full.
    let only_strings = !delta.full
        && delta.moved.is_empty()
        && !delta.slots_changed
        && delta
            .added
            .iter()
            .chain(&delta.removed)
            .all(|(key, _)| matches!(key, Key::String(_) | Key::LocalVariable { .. }));
    if !delta.same_bindings() && !only_strings {
        let other = delta
            .added
            .iter()
            .chain(&delta.removed)
            .map(|(key, _)| key)
            .chain(delta.moved.iter().map(|(key, _, _)| key))
            .find(|key| !matches!(key, Key::String(_) | Key::LocalVariable { .. }))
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
        !matches!(
            key,
            Key::Proc { .. } | Key::Verb { .. } | Key::ArgumentSource { .. } | Key::LocalVariable { .. } | Key::String(_)
        )
    }) {
        return Err(format!("content of {key:?} changed"));
    }
    if xxhash_rust::xxh3::xxh3_128(engine) != state.engine {
        return Err("the engine image changed".into());
    }
    if !state.units.iter().copied().eq(batch.units.iter().map(|unit| unit.lowered.identity))
        || !state
            .helpers
            .iter()
            .copied()
            .eq(batch.helpers.iter().map(|helper| crate::symbolic::helper_key(helper.owner, helper.argument)))
        || !state.initializers.iter().copied().eq(batch.initializers.iter().map(|unit| unit.identity))
    {
        return Err("the procedure, helper or initializer roster changed".into());
    }
    if let Some(part) = state.projection.difference(&projection.output()) {
        return Err(format!("class projection changed ({part})"));
    }
    match values.output_identity() {
        Some(identity) => {
            if let Some(part) = identity.difference(state.values.as_ref()) {
                return Err(format!("{part} changed"));
            }
        }
        None => return Err("type answers are not comparable".into()),
    }
    match (stage, &state.stage) {
        (None, None) => {}
        (Some(stage), Some(retained)) => match stage.output_identity() {
            Some(identity) => {
                if let Some(part) = identity.difference(retained.as_ref()) {
                    return Err(format!("non-text output changed ({part})"));
                }
            }
            None => return Err("non-text output is not comparable".into()),
        },
        _ => return Err("non-text stage presence changed".into()),
    }
    let mut rows = Vec::new();
    for id in &delta.dirty {
        match id {
            dm_link::session::ContributorId::Base(_) => {}
            dm_link::session::ContributorId::Keyed(key @ (Key::Proc { .. } | Key::Verb { .. })) => {
                let index = batch.tables.index(*key).ok_or("a dirty unit is not linked")?;
                let slot = state
                    .procedures
                    .binary_search_by_key(&index, |slot| slot.table_index)
                    .map_err(|_| "a dirty unit has no procedure slot")?;
                let identity = state.procedures[slot].identity;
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
            dm_link::session::ContributorId::Keyed(key) => {
                return Err(format!("dirty contributor {key:?} is not a procedure"));
            }
        }
    }
    Ok(rows)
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
    let mut undo = UndoLog::default();
    let admitted = admit(&state, engine, batch, projection, values, stage).and_then(|rows| {
        if seed.admit_same(&dmb).is_none() {
            return Err("the retained string seed does not cover the retained model".into());
        }
        // An added local variable is written by its procedure's re-emission: it must be a dirty unit's.
        let rewritten: Vec<Key> = rows
            .iter()
            .filter_map(|row| match row {
                DirtyRow::Unit(slot) => Some(crate::symbolic::unit_key(state.procedures[*slot].identity)),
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
        let (strings, variables) = resize_tails(&mut dmb, &mut undo, &batch.tables)?;
        let (index, next_seed) = match strings {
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
        Ok((rows, index, strings, variables, next_seed))
    });
    let (rows, string_index, strings_changed, variables_changed, next_seed) = match admitted {
        Ok(admitted) => admitted,
        Err(reason) => {
            if report() {
                crate::daemon_eprintln!("native compose: full ({reason})");
            }
            undo.restore(&mut dmb, &mut state);
            generation.give_back(dmb, seed, state, encoded);
            return Ok(None);
        }
    };
    drop(timer);
    let rows_previous = dmb.lists.encoded_rows();
    let final_header = dmb.header.clone();
    let result = if verify_enabled() {
        // The verify composition links every unit again, so the rewrite must not take the units' images.
        let mut borrowed = owned::BatchAccess::Borrowed(&**batch);
        rewrite(&mut dmb, &mut undo, &mut state, string_index, &mut borrowed, &rows, projection, symbols, generation)
    } else {
        rewrite(&mut dmb, &mut undo, &mut state, string_index, batch, &rows, projection, symbols, generation)
    }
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
        let strings = strings_changed.map_or(String::new(), |(cut, added)| format!(", strings: {cut} cut, {added} added"))
            + &variables_changed.map_or(String::new(), |(cut, added)| format!(", variables: {cut} cut, {added} added"));
        crate::daemon_eprintln!(
            "native compose: delta ({units} procedure rows, {helpers} helper rows rewritten{strings}; {} writes undoable)",
            undo.0.len()
        );
    }
    let seed = next_seed.unwrap_or(seed);
    state.bindings = batch.tables.binding_tables();
    let timer = dm_profile::detail_timer("compose.delta.encode");
    let mut inputs = generation::CertifiedGenerationInputs::after_validation(dmb)
        .with_string_seed(Some(seed))
        .with_compose_state(state)
        .with_previous_rows(rows_previous);
    if same_header {
        // The undo log names every row and table tail the delta wrote; nothing else differs from the previous image.
        inputs = inputs.with_changed_rows(undo.changed_rows());
    }
    let encoded = generation.encode(inputs, executor)?;
    drop(timer);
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

/// Bring the string table to the link's string rows when only its tail changed: rows of removed string keys must be the
/// last ones, rows of added keys follow the kept ones (reserved indexes padded as the full composition pads them). Every
/// string is one the link numbered (composition appends none), so the table is the link's. `Ok(None)`: nothing changed;
/// `Some((cut, added))`: rows cut and rows added. Local-variable keys of a dirty procedure likewise at the variable
/// table's end: added rows are left unwritten for the procedure's re-emission. Recorded for undo.
#[allow(clippy::type_complexity)]
fn resize_tails(
    dmb: &mut Dmb,
    undo: &mut UndoLog,
    tables: &dm_link::LinkTables,
) -> Result<(Option<(usize, usize)>, Option<(usize, usize)>), String> {
    let delta = tables.delta().ok_or("the link has no delta")?;
    let is_string = |key: &Key| matches!(key, Key::String(_));
    let removed_variables: Vec<u32> =
        delta.removed.iter().filter(|(key, _)| !is_string(key)).map(|&(_, index)| index).collect();
    let added_variables: Vec<u32> =
        delta.added.iter().filter(|(key, _)| !is_string(key)).map(|&(_, index)| index).collect();
    let variables = if removed_variables.is_empty() && added_variables.is_empty() {
        None
    } else {
        let len = dmb.variables.len();
        let keep = len - removed_variables.len().min(len);
        let mut removed = removed_variables;
        removed.sort_unstable();
        if !removed.iter().copied().eq((keep..len).map(|index| index as u32)) {
            return Err(format!("removed local variables are not the variable table's last rows ({len} rows)"));
        }
        let mut added = added_variables;
        added.sort_unstable();
        if !added.iter().copied().eq((keep..keep + added.len()).map(|index| index as u32)) {
            return Err(format!("added local variables do not follow the kept variable rows ({keep} rows)"));
        }
        undo.0.push(Undo::Variables(keep, dmb.variables[keep..].to_vec()));
        dmb.variables.truncate(keep);
        dmb.variables.resize(keep + added.len(), crate::composition::UNWRITTEN_VARIABLE);
        Some((len - keep, added.len()))
    };
    if !delta.added.iter().chain(&delta.removed).any(|(key, _)| is_string(key)) {
        return Ok((None, variables));
    }
    let len = dmb.strings.len();
    let mut keep = len;
    let mut removed: Vec<u32> = delta.removed.iter().filter(|(key, _)| is_string(key)).map(|&(_, index)| index).collect();
    removed.sort_unstable();
    for &index in removed.iter().rev() {
        // Cut back over reserved padding to the removed row; it must be the last real row.
        while keep > 0 && dm_link::is_reserved_string_index(keep as u32 - 1) && keep as u32 - 1 > index {
            keep -= 1;
        }
        if keep == 0 || index as usize != keep - 1 {
            return Err(format!("a removed string key is not at the table's end (row {index}, {keep} rows)"));
        }
        keep -= 1;
    }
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
    Ok((Some((len - keep, count)), variables))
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
