//! Numeric procedure frame contributions on the existing admitted recipe owner.
use super::procedure_plan::{PreparedMetadata, ProcedureMetadata};
use super::*;
use crate::symbolic::FrozenUnit;
use std::sync::Arc;
/// The index of each of a frame's variable records (locals, then arguments): the link's index of
/// `local_variable_key(owner, slot)` (lane 11, N1), or, for a record the link did not number (or without link tables), the
/// next append position, which is where `put_variable` will write it.
fn variable_ids(dmb: &Dmb, tables: Option<&dm_link::LinkTables>, owner: Key, count: usize) -> Vec<u32> {
    let mut next = dmb.variables.len() as u32;
    (0..count)
        .map(|slot| {
            tables
                .and_then(|tables| tables.index(crate::symbolic::local_variable_key(owner, slot as u32)))
                .unwrap_or_else(|| {
                    next += 1;
                    next - 1
                })
        })
        .collect()
}
struct StringAssignment {
    bytes: Arc<[u8]>,
    index: u32,
}
pub(super) struct FrameContribution {
    /// The index of each variable record the frame wrote (`variable_ids`); a hit needs the same indexes now.
    variable_ids: Vec<u32>,
    declared: bool,
    identity: crate::lowering::UnitIdentity,
    frame: Arc<crate::symbolic::FrozenFrame>,
    abi: Arc<crate::procedure_policy::PreparedAbi>,
    path: Arc<str>,
    display: Arc<str>,
    strings: Vec<StringAssignment>,
    variables: Vec<Variable>,
    locals: Arc<Vec<u32>>,
    arguments: Arc<Vec<u32>>,
    procedure: Proc,
}
impl FrameContribution {
    pub(super) fn census(&self, census: &mut crate::heap_census::HeapCensus) {
        let owner = "procedure_metadata.frame";
        census.frozen_frame(owner, &self.frame);
        census.vec_payload(owner, &self.variables);
        census.vec_payload(owner, &self.variable_ids);
        census.vec_payload(owner, &self.strings);
        for request in &self.strings {
            census.slice(owner, &request.bytes, true);
        }
        census.arc_text(owner, &self.path);
        census.arc_text(owner, &self.display);
        for words in [&self.locals, &self.arguments] {
            if census.arc_object(owner, words) {
                census.vec_payload(owner, words);
            }
        }
        census.abi(&self.abi);
    }
    pub(super) fn admit_current_metadata(
        &self,
        unit: &FrozenUnit,
        projection: Option<&crate::class_projection::ClassProjection>,
        symbols: &SymbolTable,
        references: &dm_link::ArgumentSourceReferences,
    ) -> bool {
        let Some(abi) = unit.lowered.abi.as_ref() else {
            return false;
        };
        let frame = &unit.lowered.frame;
        let declared = projection.map_or(Some(true), |plan| {
            plan.procedure_declarations
                .get(&crate::symbolic::unit_key(unit.lowered.identity))
                .copied()
        });
        if declared != Some(self.declared)
            || symbols.text(unit.lowered.identity.owner).is_none()
            || symbols.text(unit.lowered.identity.name).is_none()
            || self.identity != unit.lowered.identity
            || !(Arc::ptr_eq(&self.frame, frame) || self.frame.as_ref() == frame.as_ref())
            || !(Arc::ptr_eq(abi, &self.abi) || abi.as_ref() == self.abi.as_ref())
            || frame.argument_names.len() != frame.argument_type_flags.len()
            || frame.argument_names.len() != abi.argument_sources.len()
            || frame.local_count as usize != frame.local_names.len()
        {
            return false;
        }
        abi.argument_sources
            .iter()
            .zip(self.arguments.chunks_exact(4))
            .all(|(source, row)| {
                use dm_codegen_byond::procedure_abi::ArgumentSource;
                let value = match source {
                    ArgumentSource::Builtin { kind, parameter } => {
                        Some(u32::from(*kind) | (u32::from(*parameter) << 8))
                    }
                    ArgumentSource::Helper { argument } => u32::try_from(*argument)
                        .ok()
                        .and_then(|argument| {
                            references
                                .index(crate::symbolic::helper_key(unit.lowered.identity, argument))
                        })
                        .map(|position| 0x40 | (u32::from(position) << 8)),
                };
                value == Some(row[1])
            })
    }
    fn metadata(&self) -> ProcedureMetadata {
        ProcedureMetadata {
            declared: Some(self.declared),
            path: Ok(Arc::clone(&self.path)),
            default_display: Ok(Arc::clone(&self.display)),
            value_sources: self
                .arguments
                .chunks_exact(4)
                .map(|row| Ok(row[1]))
                .collect(),
        }
    }
    fn output_matches(&self, dmb: &Dmb, index: &StringIndex, ids: &[u32]) -> bool {
        // Procedure/list IDs are rebound during emission. Only local/argument
        // rows embed VarIDs (the link's indexes); string bindings are checked below.
        if self.variable_ids != ids {
            return false;
        }
        let mut next = dmb.strings.len();
        for (position, request) in self.strings.iter().enumerate() {
            let actual = index.lookup(dmb, &request.bytes).or_else(|| {
                self.strings[..position]
                    .iter()
                    .find(|prior| prior.bytes == request.bytes)
                    .map(|prior| prior.index)
            });
            let actual = match actual {
                Some(id) => id,
                None => {
                    while u32::try_from(next)
                        .ok()
                        .is_some_and(dm_link::is_reserved_string_index)
                    {
                        next += 1;
                    }
                    let Ok(id) = u32::try_from(next) else {
                        return false;
                    };
                    next += 1;
                    id
                }
            };
            if actual != request.index {
                return false;
            }
        }
        true
    }
    fn admits(
        &self,
        dmb: &Dmb,
        unit: &FrozenUnit,
        metadata: &ProcedureMetadata,
        index: &StringIndex,
        ids: &[u32],
    ) -> bool {
        let frame = &unit.lowered.frame;
        if metadata.declared != Some(self.declared)
            || self.identity != unit.lowered.identity
            || !(Arc::ptr_eq(&self.frame, frame) || self.frame.as_ref() == frame.as_ref())
            || unit.lowered.abi.as_ref().is_none_or(|abi| {
                !(Arc::ptr_eq(abi, &self.abi) || abi.as_ref() == self.abi.as_ref())
            })
            || !metadata
                .path
                .as_ref()
                .is_ok_and(|x| x.as_ref() == self.path.as_ref())
            || !metadata
                .default_display
                .as_ref()
                .is_ok_and(|x| x.as_ref() == self.display.as_ref())
            || metadata.value_sources.len() != self.frame.argument_names.len()
            || metadata
                .value_sources
                .iter()
                .zip(self.arguments.chunks_exact(4))
                .any(|(source, row)| !source.as_ref().is_ok_and(|x| *x == row[1]))
        {
            return false;
        }
        self.output_matches(dmb, index, ids)
    }
}
/// The strings `emit` asks for, in its order: local names, argument names, the path, the display name, the description and
/// the category text. They are the procedure's link rows (`UnitLinkSource`), so the link numbers them
/// (`tools/dmb/doc/incremental_core.md` section 11, E1). `path` is `None` when the declaration provenance is missing (the
/// frame fails then and asks for no path).
pub(crate) fn string_demands(
    frame: &crate::symbolic::FrozenFrame,
    layout: Option<&dm_codegen_byond::procedure_abi::ProcLayout>,
    path: Option<&str>,
    default_display: &str,
    out: &mut Vec<Arc<[u8]>>,
) {
    for name in frame.local_names.iter().chain(&frame.argument_names) {
        out.push(Arc::from(name.as_bytes()));
    }
    let Some(path) = path else {
        return;
    };
    out.push(Arc::from(path.as_bytes()));
    let Some(layout) = layout else {
        return;
    };
    out.push(Arc::from(layout.display_name.as_deref().unwrap_or(default_display.as_bytes())));
    if let Some(value) = &layout.description {
        out.push(Arc::from(value.as_slice()));
    }
    if let Category::Text(value) = &layout.category {
        out.push(Arc::from(value.as_slice()));
    }
}
fn record_string(
    rows: &mut Option<Vec<StringAssignment>>,
    index: &mut StringIndex,
    dmb: &mut Dmb,
    bytes: &[u8],
) -> Result<u32, CompositionError> {
    let id = index.intern(dmb, bytes)?;
    if let Some(rows) = rows {
        rows.push(StringAssignment {
            bytes: bytes.into(),
            index: id,
        });
    }
    Ok(id)
}
pub(super) fn emit(
    dmb: &mut Dmb,
    string_index: &mut StringIndex,
    unit: &FrozenUnit,
    linked_words: Arc<Vec<u32>>,
    metadata: impl Into<PreparedMetadata>,
    retain_frames: bool,
) -> Result<(), CompositionError> {
    emit_numbered(dmb, string_index, unit, linked_words, metadata, retain_frames, None)
}
/// `tables`: the link tables that number the frame's variable records (lane 11, N1); `None` appends them (the
/// retained-output patchers and fixtures).
pub(super) fn emit_numbered(
    dmb: &mut Dmb,
    string_index: &mut StringIndex,
    unit: &FrozenUnit,
    linked_words: Arc<Vec<u32>>,
    metadata: impl Into<PreparedMetadata>,
    retain_frames: bool,
    tables: Option<&dm_link::LinkTables>,
) -> Result<(), CompositionError> {
    let abi = unit
        .lowered
        .abi
        .as_ref()
        .ok_or_else(|| unsupported("procedure ABI was not authoritative"))?;
    let owner = crate::symbolic::unit_key(unit.lowered.identity);
    // The link's index of each of the frame's three list rows (lane 11, N2); `None` appends.
    let list_index = |slot: u32| tables.and_then(|tables| tables.index(crate::symbolic::procedure_list_key(owner, slot)));
    // Current code binding precedes frame admission and deferred metadata errors.
    let code_id = put_list(dmb, list_index(crate::symbolic::CODE_LIST), linked_words)?;
    let frame = &unit.lowered.frame;
    let ids = variable_ids(
        dmb,
        tables,
        owner,
        frame.local_names.len() + frame.argument_names.len(),
    );
    let (hit, metadata) = match metadata.into() {
        PreparedMetadata::Retained(hit) => (Some(Arc::clone(&hit)), None),
        PreparedMetadata::Fresh(metadata) => (None, Some(metadata)),
    };
    let hit = hit.or_else(|| {
        retain_frames
            .then(|| {
                unit.metadata_recipe
                    .frame_owner()
                    .lock()
                    .unwrap_or_else(|e| e.into_inner())
                    .clone()
            })
            .flatten()
    });
    if let Some(hit) = hit.as_ref().filter(|hit| {
        metadata.as_ref().map_or_else(
            || hit.output_matches(dmb, string_index, &ids),
            |metadata| hit.admits(dmb, unit, metadata, string_index, &ids),
        )
    }) {
        for request in &hit.strings {
            let id = string_index.intern(dmb, &request.bytes)?;
            debug_assert_eq!(id, request.index);
        }
        for (&id, row) in ids.iter().zip(&hit.variables) {
            put_variable(dmb, Some(id), row.clone())?;
        }
        let locals = put_list(dmb, list_index(crate::symbolic::LOCALS_LIST), Arc::clone(&hit.locals))?;
        let arguments = put_list(dmb, list_index(crate::symbolic::ARGUMENTS_LIST), Arc::clone(&hit.arguments))?;
        let mut procedure = hit.procedure.clone();
        procedure.code_locals_args = [code_id, locals, arguments];
        dmb.procs.push(procedure);
        return Ok(());
    }
    let metadata = metadata.unwrap_or_else(|| hit.expect("retained metadata owner").metadata());
    let declared = metadata.declared;
    let admitted_path = retain_frames
        .then(|| metadata.path.as_ref().ok().cloned())
        .flatten();
    let admitted_display = retain_frames
        .then(|| metadata.default_display.as_ref().ok().cloned())
        .flatten();
    let mut strings = retain_frames.then(Vec::new);

    let proc = &unit.lowered.frame;

    let mut rows = Vec::with_capacity(ids.len());
    for (local, name) in proc.local_names.iter().enumerate() {
        let name_id = record_string(&mut strings, string_index, dmb, name.as_bytes())?;
        let row = Variable {
            kind: 0,
            value: 0,
            name: name_id,
        };
        put_variable(dmb, Some(ids[local]), row.clone())?;
        rows.push(row);
    }
    let local_count = proc.local_names.len();
    let locals = unit.metadata_recipe.local_list(&ids[..local_count]);
    let locals_id = put_list(dmb, list_index(crate::symbolic::LOCALS_LIST), Arc::clone(&locals))?;
    let mut resolved_sources = Vec::with_capacity(proc.argument_names.len());
    let mut value_sources = metadata.value_sources.into_iter();
    for (argument, name) in proc.argument_names.iter().enumerate() {
        let name_id = record_string(&mut strings, string_index, dmb, name.as_bytes())?;
        let row = Variable {
            kind: 0,
            value: 0,
            name: name_id,
        };
        put_variable(dmb, Some(ids[local_count + argument]), row.clone())?;
        rows.push(row);
        let value_source = value_sources
            .next()
            .expect("prepared argument count checked")?;
        resolved_sources.push(value_source);
    }
    let args = unit.metadata_recipe.argument_list(
        &ids[local_count..],
        &proc.argument_type_flags,
        resolved_sources,
    );
    let args_id = put_list(dmb, list_index(crate::symbolic::ARGUMENTS_LIST), Arc::clone(&args))?;
    let path = metadata.path?;
    let path_id = record_string(&mut strings, string_index, dmb, path.as_bytes())?;
    let default_display = metadata.default_display?;
    let display = abi
        .layout
        .display_name
        .as_deref()
        .unwrap_or(default_display.as_bytes());
    let display_id = record_string(&mut strings, string_index, dmb, display)?;
    let description_id = match &abi.layout.description {
        Some(value) => record_string(&mut strings, string_index, dmb, value)?,
        None => NONE,
    };
    let category_id = match &abi.layout.category {
        Category::Text(value) => record_string(&mut strings, string_index, dmb, value)?,
        Category::Default | Category::Null => NONE,
    };
    let (flags, extended_flags) = abi.layout.encoded_flags();
    let procedure = Proc {
        strings: [path_id, display_id, description_id, category_id],
        source_parameter: abi.layout.source_parameter,
        source_kind: abi.layout.source_kind,
        flags,
        extended_flags,
        code_locals_args: [code_id, locals_id, args_id],
    };
    if !retain_frames {
        dmb.procs.push(procedure);
        return Ok(());
    }
    dmb.procs.push(procedure.clone());
    let retained = Arc::new(FrameContribution {
        variable_ids: ids,
        declared: declared.expect("successful declaration admission"),
        identity: unit.lowered.identity,
        frame: Arc::clone(&unit.lowered.frame),
        abi: Arc::clone(abi),
        path: admitted_path.expect("successful path"),
        display: admitted_display.expect("successful display"),
        strings: strings.expect("retained string recorder"),
        variables: rows,
        locals,
        arguments: args,
        procedure,
    });
    *unit
        .metadata_recipe
        .frame_owner()
        .lock()
        .unwrap_or_else(|e| e.into_inner()) = Some(retained);
    Ok(())
}
