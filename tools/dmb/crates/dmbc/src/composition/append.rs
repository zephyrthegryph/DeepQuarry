//! Stable-numbering append of new procedures into the retained composed model
//! (doc/structural_change_set.md, addendum). Indices come from append-only
//! link-table extension; nothing already numbered moves.
use super::*;
use crate::symbolic::FrozenUnit;

pub(crate) struct NewProcedure {
    pub unit: FrozenUnit,
    pub words: std::sync::Arc<Vec<u32>>,
    /// Index the extended link tables assigned to this unit's key.
    pub index: u32,
    /// Formal declaration (`proc/x`) rather than an override.
    pub declared: bool,
}

/// Table strings bound by the extension, in index order (as composition does).
pub(crate) fn append_table_strings(
    dmb: &mut Dmb,
    strings: &[(u32, Vec<u8>)],
) -> Result<(), CompositionError> {
    for (index, data) in strings {
        while dmb.strings.len() < *index as usize
            && dm_link::is_reserved_string_index(dmb.strings.len() as u32)
        {
            dmb.strings.push(DmString {
                data: Vec::new(),
                long_chunks: 0,
            });
        }
        if *index as usize != dmb.strings.len() {
            return Err(CompositionError::NonContiguous("appended string indexes".into()));
        }
        let chunks =
            u16::try_from(data.len() / 65535).map_err(|_| unsupported("string too large"))?;
        dmb.strings.push(DmString {
            data: data.clone(),
            long_chunks: chunks,
        });
    }
    Ok(())
}

/// Emit each new procedure record exactly as composition's procedure loop.
pub(crate) fn emit_procedures(
    dmb: &mut Dmb,
    string_index: &mut StringIndex,
    tables: &dm_link::LinkTables,
    symbols: &SymbolTable,
    procedures: Vec<NewProcedure>,
) -> Result<(), CompositionError> {
    let references = dm_link::ArgumentSourceReferences::none();
    let _ = tables;
    for procedure in procedures {
        reserve_procedure_sentinel(dmb);
        if procedure.index as usize != dmb.procs.len() {
            return Err(CompositionError::NonContiguous("appended procedure index".into()));
        }
        let mut metadata = procedure_plan::metadata(&procedure.unit, None, symbols, &references)?;
        metadata.declared = Some(procedure.declared);
        metadata.path = procedure
            .unit
            .metadata_recipe
            .path(symbols, procedure.declared);
        frame_contribution::emit(
            dmb,
            string_index,
            &procedure.unit,
            procedure.words,
            metadata,
            true,
        )?;
    }
    Ok(())
}

/// Re-emit the frame of an existing procedure whose locals or arguments changed (a body edit that adds a local).
/// The unit's new code list and the frame's variable rows, name strings and local/argument lists are appended, and the
/// procedure's record is pointed at them; the old code list and variable rows stay unreferenced (the same append-only
/// numbering as new procedures), and the record's strings and flags stay (the ABI part of the footprint is equal).
pub(crate) fn reframe_procedure(
    dmb: &mut Dmb,
    string_index: &mut StringIndex,
    symbols: &SymbolTable,
    unit: &FrozenUnit,
    index: u32,
    linked_words: std::sync::Arc<Vec<u32>>,
) -> Result<(), CompositionError> {
    let references = dm_link::ArgumentSourceReferences::none();
    let metadata = procedure_plan::metadata(unit, None, symbols, &references)?;
    let frame = &unit.lowered.frame;
    let code_id = append_list(dmb, linked_words)?;
    let mut first_local = 0;
    for (local, name) in frame.local_names.iter().enumerate() {
        let name_id = string_index.intern(dmb, name.as_bytes())?;
        let variable_id = u32::try_from(dmb.variables.len()).map_err(|_| unsupported("variable record overflow"))?;
        dmb.variables.push(Variable { kind: 0, value: 0, name: name_id });
        if local == 0 {
            first_local = variable_id;
        }
    }
    let local_ids: Vec<u32> = (first_local..).take(frame.local_names.len()).collect();
    let locals = unit.metadata_recipe.local_list(&local_ids);
    let locals_id = append_list(dmb, std::sync::Arc::clone(&locals))?;
    let mut first_argument = 0;
    let mut sources = Vec::with_capacity(frame.argument_names.len());
    let mut value_sources = metadata.value_sources.into_iter();
    for (argument, name) in frame.argument_names.iter().enumerate() {
        let name_id = string_index.intern(dmb, name.as_bytes())?;
        let variable_id = u32::try_from(dmb.variables.len()).map_err(|_| unsupported("argument record overflow"))?;
        dmb.variables.push(Variable { kind: 0, value: 0, name: name_id });
        if argument == 0 {
            first_argument = variable_id;
        }
        sources.push(value_sources.next().expect("prepared argument count checked")?);
    }
    let arguments = unit
        .metadata_recipe
        .argument_list(
            &(first_argument..).take(frame.argument_names.len()).collect::<Vec<u32>>(),
            &frame.argument_type_flags,
            sources,
        );
    let arguments_id = append_list(dmb, std::sync::Arc::clone(&arguments))?;
    let record = dmb
        .procs
        .get_mut(index as usize)
        .ok_or_else(|| CompositionError::NonContiguous("reframed procedure record".into()))?;
    record.code_locals_args = [code_id, locals_id, arguments_id];
    Ok(())
}
