//! Procedure statics (`var/static` locals) of the units a patch lowers, on the general incremental path
//! (doc/incremental_core.md, step S2).
//!
//! A static is a link key (`Key::ProcedureStatic`, a Variables-table index), a Variables record holding its
//! compile-time value, and a pair in the shared-slot footer. A unit's code names the static by index, so a unit that
//! declares one the retained tables do not bind could not be linked. The plan below reads, for every lowered unit, the
//! static declarations the current startup capture holds for its procedure and classifies each initializer exactly as the
//! whole program does (`initializer_policy::classify_with_token_mode`, the same evaluator chain):
//! - a static the tables bind keeps its index; its record is rewritten when the classified value differs;
//! - a new static takes the next Variables index and a record and footer pair appended after everything else
//!   (append-only numbering, as for new procedures); the records are written before any other record the patch appends,
//!   because the link tables number them from the model's current record count;
//! - a static the tables bind for a lowered procedure that the capture no longer declares declines (a removal),
//!   and so does an initializer that is not a plain null, number or text, runs at startup, or has source features.
use crate::lowering::{Namespace, UnitIdentity};
use dm_ir::{InitializerSite, InitializerTarget, InitializerWrite, ProcedureIdentity, ProcedureStaticIdentity, SemanticValue};
use dm_link::{EntryContent, Key, LinkTables};
use std::collections::HashSet;
use std::sync::Arc;

struct PlannedStatic {
    key: Key,
    identity: ProcedureStaticIdentity,
    flags: u32,
    /// The static's own name (the startup capture's spelling: a local name the tree's table need not hold).
    name: String,
    value: SemanticValue,
    /// The tables do not bind it yet.
    fresh: bool,
}

/// The statics of the lowered units and what the patch writes for them.
#[derive(Default)]
pub(crate) struct StaticPlan {
    statics: Vec<PlannedStatic>,
}

fn procedure_of(unit: UnitIdentity) -> ProcedureIdentity {
    ProcedureIdentity {
        owner: unit.owner,
        name: unit.name,
        verb: unit.namespace == Namespace::Verb,
        occurrence: unit.occurrence,
    }
}

/// Classify the current static declarations of `units` against the retained link `tables`.
pub(crate) fn plan(
    units: &[UnitIdentity],
    facts: &crate::startup::StartupFacts,
    previous: Option<&dm_tree::procedure_statics::StaticInventory>,
    tables: &LinkTables,
    evaluator: &dyn crate::initializer_policy::CapturedInitializerEvaluator,
    symbols: &dm_ir::SymbolTable,
    debug_defined: bool,
) -> Result<StaticPlan, String> {
    let procedures: HashSet<ProcedureIdentity> = units.iter().copied().map(procedure_of).collect();
    // Keep the existing startup code only for the exact same declaration
    // ledger and resolution context. New/edited static expressions still go
    // through the full classifier, including the conservative fallback.
    if previous.is_some_and(|old| old.declarations().eq(facts.static_inventory().declarations()))
        && facts.static_inventory().declarations().all(|d| {
            !procedures.contains(&d.identity.procedure)
                || tables.assignments().contains_key(&Key::ProcedureStatic(d.identity))
        })
    {
        return Ok(StaticPlan::default());
    }
    let mut declarations = Vec::new();
    let mut writes = Vec::new();
    for declaration in facts.static_inventory().declarations() {
        let identity = declaration.identity;
        if !procedures.contains(&identity.procedure) {
            continue;
        }
        writes.push(InitializerWrite {
            source_site: InitializerSite::Declaration,
            target: InitializerTarget::ProcedureStatic(identity),
            lexical_owner: identity.procedure.owner,
            lexical_procedure: Some(identity.procedure),
            value: declaration.initializer.clone(),
            declared_array: declaration.declared_array.clone(),
            declaration_flags: Some(declaration.modifiers),
        });
        declarations.push(Arc::clone(declaration));
    }
    // A bound static of a lowered procedure that the capture no longer declares is a removal.
    let declared: HashSet<ProcedureStaticIdentity> = declarations.iter().map(|declaration| declaration.identity).collect();
    for key in tables.assignments().keys() {
        if let Key::ProcedureStatic(identity) = key {
            if procedures.contains(&identity.procedure) && !declared.contains(identity) {
                return Err("a procedure static was removed".into());
            }
        }
    }
    if writes.is_empty() {
        return Ok(StaticPlan::default());
    }
    let classified = crate::initializer_policy::classify_with_token_mode(&writes, symbols, evaluator, debug_defined)
        .map_err(|error| format!("procedure static classification: {error}"))?;
    if classified.writes.len() != declarations.len() {
        return Err("procedure static classification covers another roster".into());
    }
    let mut statics = Vec::with_capacity(declarations.len());
    for (declaration, write) in declarations.iter().zip(&classified.writes) {
        let crate::initializer_policy::DefaultValue::Scalar(value) = &write.default else {
            return Err("procedure static initializer is not a scalar".into());
        };
        if write.phase.is_some()
            || write.runtime_value.is_some()
            || write.source_features != Default::default()
            || !matches!(value, SemanticValue::Null | SemanticValue::NumberBits(_) | SemanticValue::Text(_))
        {
            return Err("procedure static initializer is not a plain constant".into());
        }
        let (flags, shared) = crate::class_projection::wire_flags(declaration.modifiers, declaration.identity.procedure.owner)
            .map_err(|error| format!("procedure static flags: {error:?}"))?;
        if !shared {
            return Err("procedure static lacks shared storage modifiers".into());
        }
        let key = Key::ProcedureStatic(declaration.identity);
        statics.push(PlannedStatic {
            key,
            identity: declaration.identity,
            flags,
            name: symbols
                .text(declaration.identity.name)
                .ok_or("procedure static name has no spelling")?
                .to_string(),
            value: value.clone(),
            fresh: tables.index(key).is_none(),
        });
    }
    Ok(StaticPlan { statics })
}

impl StaticPlan {
    /// The link entries the plan adds: its statics the tables do not bind yet, in plan order.
    pub(crate) fn entries(&self) -> Vec<(Key, EntryContent)> {
        self.statics
            .iter()
            .map(|planned| {
                let mut content = planned.identity.canonical_bytes();
                content.extend_from_slice(&planned.flags.to_le_bytes());
                (planned.key, EntryContent::from(content))
            })
            .collect()
    }
    pub(crate) fn is_empty(&self) -> bool {
        self.statics.is_empty()
    }
    /// Whether any static is new to the retained link tables.
    pub(crate) fn has_fresh(&self) -> bool {
        self.statics.iter().any(|planned| planned.fresh)
    }
    /// Write the records: first, before the patch appends any other record. `tables` are the extended link tables.
    pub(crate) fn apply(
        &self,
        model: &mut byond_dmb::dmb::Dmb,
        strings: &mut crate::composition::StringIndex,
        tables: &LinkTables,
    ) -> Result<(), crate::composition::CompositionError> {
        let fail = |what: &str| crate::composition::CompositionError::NonContiguous(what.into());
        let mut footer = Vec::new();
        for planned in &self.statics {
            let index = tables
                .index(planned.key)
                .ok_or_else(|| fail("procedure static has no variable index"))?;
            let (kind, value) = crate::class_projection::plain_scalar_record(model, strings, &planned.value)
                .map_err(|error| fail(&format!("procedure static value: {error:?}")))?
                .ok_or_else(|| fail("procedure static value is not plain"))?;
            if !planned.fresh {
                let record = model
                    .variables
                    .get_mut(index as usize)
                    .ok_or_else(|| fail("procedure static record"))?;
                record.kind = kind;
                record.value = value;
                continue;
            }
            let name = planned.name.as_str();
            let name_id = strings.intern(model, name.as_bytes())?;
            if model.variables.len() != index as usize {
                return Err(fail("procedure static index disagrees with record allocation"));
            }
            model.variables.push(byond_dmb::dmb::Variable { kind, value, name: name_id });
            // The slot named `vars` is a real slot the declaration footer leaves out; tmp is stripped from the footer.
            if name != "vars" {
                footer.extend([index, planned.flags & !4]);
            }
        }
        if footer.is_empty() {
            return Ok(());
        }
        let mut words = if model.variable_footer == byond_dmb::ids::NONE {
            Vec::new()
        } else {
            model
                .lists
                .get(model.variable_footer as usize)
                .cloned()
                .ok_or_else(|| fail("variable footer row"))?
        };
        words.extend(footer);
        model.variable_footer = crate::composition::append_list(model, words)?;
        Ok(())
    }
}
