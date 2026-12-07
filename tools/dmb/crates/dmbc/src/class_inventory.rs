//! Source inventory admission with explicit observable class and shared-slot
//! orders. Retained engine indexes stay fixed; hash order is never substituted.
use crate::class_projection::{ClassProjection, FieldRole};
use dm_ir::{SymbolId, SymbolTable};
use dm_link::{Entry, Key, LinkInventory, Table};
use std::{
    collections::{BTreeSet, HashSet},
    sync::Arc,
};
mod string_registration;
pub(crate) use string_registration::contribute_source_strings;
pub(crate) mod dreammaker_type_order;

/// `touches`: every path a declaration block names, first encounter first
/// (`AllocationRoster::touches`); it orders the class table as DreamMaker does.
pub fn contribute(
    plan: &ClassProjection,
    symbols: &SymbolTable,
    source_type_order: &[SymbolId],
    touches: &[SymbolId],
    inventory: &mut LinkInventory,
) -> Result<(), String> {
    let retained: BTreeSet<_> = inventory.fixed.iter().map(|(key, _)| *key).collect();
    let mut source_types = HashSet::new();
    for ty in plan.types.iter() {
        let text = symbols.text(ty.path).ok_or("type spelling missing")?;
        if text == "/" || text == "/world" || retained.contains(&Key::Type(ty.path)) {
            continue;
        }
        let mut content = b"dm-class-skeleton-v1\0".to_vec();
        match ty.parent {
            None => content.push(0),
            Some(parent) => {
                content.push(1);
                content.extend_from_slice(&parent.bits().to_le_bytes());
            }
        }
        inventory.entries.push(Entry {
            key: Key::Type(ty.path),
            content: content.into(),
        });
        inventory
            .spellings
            .push((ty.path, Arc::from(text.as_bytes())));
        source_types.insert(ty.path);
    }
    if source_type_order.len() != source_types.len()
        || source_type_order.iter().copied().collect::<HashSet<_>>() != source_types
    {
        let supplied: HashSet<_> = source_type_order.iter().copied().collect();
        let mut missing: Vec<_> = source_types
            .difference(&supplied)
            .map(|id| symbols.text(*id).unwrap_or("<uncaptured>"))
            .collect();
        let mut extra: Vec<_> = supplied
            .difference(&source_types)
            .map(|id| symbols.text(*id).unwrap_or("<uncaptured>"))
            .collect();
        missing.sort_unstable();
        extra.sort_unstable();
        return Err(format!(
            "source class order must explicitly cover all fresh classes exactly once; missing={missing:?}; extra={extra:?}; ordered={}, unique={}, required={}",
            source_type_order.len(),
            supplied.len(),
            source_types.len()
        ));
    }
    let mut variable_order = Vec::new();
    for field in plan
        .fields
        .iter()
        .filter(|field| field.role == FieldRole::Declaration && field.shared)
    {
        let key = Key::Variable {
            owner: field.owner,
            name: field.name,
        };
        if retained.contains(&key) {
            continue;
        }
        let flags = field.wire_flags.ok_or("shared formal flags unknown")?;
        let mut content = b"dm-shared-slot-v1\0".to_vec();
        content.extend_from_slice(&flags.to_le_bytes());
        inventory.entries.push(Entry {
            key,
            content: content.into(),
        });
        for symbol in [field.owner, field.name] {
            inventory.spellings.push((
                symbol,
                Arc::from(
                    symbols
                        .text(symbol)
                        .ok_or("shared field spelling absent")?
                        .as_bytes(),
                ),
            ));
        }
        variable_order.push(key);
    }
    for local in plan.procedure_statics.iter() {
        let key = Key::ProcedureStatic(local.identity);
        if retained.contains(&key) {
            return Err("source static redeclares retained slot".into());
        }
        let mut content = local.identity.canonical_bytes();
        content.extend_from_slice(&local.wire_flags.to_le_bytes());
        inventory.entries.push(Entry {
            key,
            content: content.into(),
        });
        for symbol in [
            local.identity.procedure.owner,
            local.identity.procedure.name,
            local.identity.name,
        ] {
            inventory.spellings.push((
                symbol,
                Arc::from(
                    symbols
                        .text(symbol)
                        .ok_or("procedure static spelling absent")?
                        .as_bytes(),
                ),
            ));
        }
        variable_order.push(key);
    }
    let all: BTreeSet<_> = variable_order.iter().copied().collect();
    let projected: Vec<_> = plan
        .shared_slot_order
        .iter()
        .copied()
        .filter(|key| !retained.contains(key))
        .collect();
    if projected.len() != all.len() || projected.iter().copied().collect::<BTreeSet<_>>() != all {
        return Err(
            "shared slot source order does not cover class/global/procedure slots exactly once"
                .into(),
        );
    }
    variable_order = projected;
    // Procedure IDs are observable through typesof(/type/proc), independently
    // of the class's method footer. Carry the issued encounter roster into
    // the existing linker; its finalizer appends generated executable domains.
    // Membership is prepended (reverse allocation); numeric IDs use the
    // opposite order so typesof observes the authored declaration order.
    let procedure_order = plan
        .procedure_membership
        .iter()
        .rev()
        .copied()
        .filter(|key| !retained.contains(key))
        .collect::<Vec<_>>();
    // The class table follows DreamMaker's order over engine and source types alike; engine
    // classes are no longer pinned to their template rows (composition moves them).
    let mut engine: Vec<(u32, SymbolId)> = inventory
        .fixed
        .iter()
        .filter_map(|(key, index)| match key {
            Key::Type(path) => Some((*index, *path)),
            _ => None,
        })
        .collect();
    engine.sort_unstable();
    let engine: Vec<SymbolId> = engine.into_iter().map(|(_, path)| path).collect();
    let source: Vec<(SymbolId, Option<SymbolId>)> = plan
        .types
        .iter()
        .filter(|ty| source_types.contains(&ty.path))
        .map(|ty| (ty.path, ty.parent))
        .collect();
    let type_order = dreammaker_type_order::order(&engine, touches, &source, symbols)?;
    if inventory.orders.contains_key(&Table::Type) || inventory.append_orders.contains_key(&Table::Type) {
        return Err("class order supplied twice".into());
    }
    inventory
        .fixed
        .retain(|(key, _)| !matches!(key, Key::Type(_)));
    inventory.reserved_prefixes.remove(&Table::Type);
    inventory
        .orders
        .insert(Table::Type, type_order.into_iter().map(Key::Type).collect());
    for (table, fresh) in [
        (Table::Variable, variable_order),
        (Table::Procedure, procedure_order),
    ] {
        if inventory.orders.contains_key(&table) {
            return Err("fresh append order conflicts with complete table order".into());
        }
        if inventory
            .append_orders
            .get(&table)
            .is_some_and(|existing| *existing != fresh)
        {
            return Err("source order conflicts with supplied table order".into());
        }
        inventory.append_orders.insert(table, fresh);
    }
    Ok(())
}

/// Bind VM Global operands to actual VarIDs. Footer order is a separate
/// declaration roster and must never be substituted for a variable record ID.
pub(crate) fn bind_global_records(
    plan: &ClassProjection,
    frame_records: usize,
    inventory: &mut LinkInventory,
) -> Result<(), String> {
    let mut next = usize::try_from(
        *inventory
            .reserved_prefixes
            .get(&Table::VariableRecord)
            .ok_or("variable record prefix missing")?,
    )
    .map_err(|_| "variable prefix overflow")?;
    let builtin_vars = inventory
        .entries
        .iter()
        .any(|entry| entry.key == Key::BuiltinGlobalVars);
    if builtin_vars {
        // Composition names the builtin record "vars": a link row like every output string (incremental_core.md 11, E1).
        crate::symbolic::string_rows([std::sync::Arc::<[u8]>::from(&b"vars"[..])], inventory);
    }
    if builtin_vars
        && !inventory
            .fixed
            .iter()
            .any(|(key, _)| *key == Key::BuiltinGlobalVars)
    {
        next = next.checked_add(1).ok_or("builtin variable overflow")?;
    }
    next = next
        .checked_add(frame_records)
        .ok_or("procedure variable overflow")?;
    let roster = plan.variable_record_roster();
    for record in roster.iter() {
        match record {
            crate::class_projection::VariableRecord::Field(index) => {
                let field = &plan.fields[index];
                let index = u32::try_from(next).map_err(|_| "field variable overflow")?;
                next = next.checked_add(1).ok_or("field variable overflow")?;
                if field.shared {
                    let key = Key::Variable {
                        owner: field.owner,
                        name: field.name,
                    };
                    if inventory.fixed.iter().any(|(existing, _)| *existing == key) {
                        return Err("source field redeclares retained record".into());
                    }
                    inventory.fixed.push((key, index));
                }
            }
            crate::class_projection::VariableRecord::ProcedureStatic(index) => {
                let local = &plan.procedure_statics[index];
                let index = u32::try_from(next).map_err(|_| "static variable overflow")?;
                next = next.checked_add(1).ok_or("static variable overflow")?;
                inventory
                    .fixed
                    .push((Key::ProcedureStatic(local.identity), index));
            }
        }
    }
    inventory.append_orders.remove(&Table::Variable);
    Ok(())
}

#[cfg(test)]
mod global_record_tests {
    use super::*;
    #[test]
    fn frame_and_nonshared_records_are_counted_without_changing_footer_order() {
        use crate::class_projection::{FieldProjection, ProcedureStaticProjection};
        let owner = SymbolId::of("/");
        let shared = Key::Variable {
            owner,
            name: SymbolId::of("shared"),
        };
        let local = dm_ir::ProcedureStaticIdentity {
            procedure: dm_ir::ProcedureIdentity {
                owner,
                name: SymbolId::of("probe"),
                verb: false,
                occurrence: 0,
            },
            name: SymbolId::of("local_static"),
        };
        let plan = ClassProjection {
            source_features: Default::default(),
            type_construction: Default::default(),
            variable_records: Default::default(),
            field_placements: Default::default(),
            types: Arc::from([]),
            chains: Arc::from([]),
            procedure_membership: Arc::from([]),
            fields: [false, true]
                .into_iter()
                .enumerate()
                .map(|(ordinal, shared)| {
                    Arc::new(FieldProjection {
                        owner,
                        declaring_owner: owner,
                        name: SymbolId::of(if ordinal == 0 { "instance" } else { "shared" }),
                        role: FieldRole::Declaration,
                        wire_flags: Some(if shared { 1 } else { 0 }),
                        intrinsic: false,
                        shared,
                        value: crate::initializer_policy::DefaultValue::Scalar(
                            dm_ir::SemanticValue::Null,
                        ),
                    })
                })
                .collect::<Vec<_>>()
                .into(),
            procedure_declarations: Default::default(),
            shared_slot_order: Arc::from([Key::ProcedureStatic(local), shared]),
            procedure_statics: Arc::from([ProcedureStaticProjection {
                identity: local,
                wire_flags: 1,
                value: crate::initializer_policy::DefaultValue::Scalar(dm_ir::SemanticValue::Null),
                source_ordinal: 0,
            }]),
            runtime_writes: Arc::from([]),
            tree_identity: 0,
            occurrence_count: 0,
        };
        let roster = plan.variable_record_roster();
        assert!(Arc::ptr_eq(&roster, &plan.variable_record_roster()));
        assert_eq!(
            roster.iter().collect::<Vec<_>>(),
            [
                crate::class_projection::VariableRecord::Field(0),
                crate::class_projection::VariableRecord::Field(1),
                crate::class_projection::VariableRecord::ProcedureStatic(0),
            ]
        );
        let mut equivalent = plan.clone();
        equivalent.fields = plan.fields.to_vec().into();
        assert!(Arc::ptr_eq(&roster, &equivalent.variable_record_roster()));
        let mut replaced = plan.clone();
        let mut fields = replaced.fields.to_vec();
        let mut changed = (*fields[0]).clone();
        changed.role = FieldRole::Assignment;
        fields[0] = Arc::new(changed);
        replaced.fields = fields.into();
        let replacement = replaced.variable_record_roster();
        assert!(!Arc::ptr_eq(&roster, &replacement));
        assert_eq!(
            replacement.iter().collect::<Vec<_>>(),
            [
                crate::class_projection::VariableRecord::Field(1),
                crate::class_projection::VariableRecord::ProcedureStatic(0),
            ]
        );
        let mut inventory = LinkInventory::default();
        inventory
            .reserved_prefixes
            .insert(Table::VariableRecord, 177);
        inventory.entries.push(Entry {
            key: Key::BuiltinGlobalVars,
            content: Vec::<u8>::new().into(),
        });
        inventory
            .append_orders
            .insert(Table::Variable, plan.shared_slot_order.to_vec());
        bind_global_records(&plan, 7, &mut inventory).unwrap();
        assert_eq!(
            inventory.fixed,
            vec![(shared, 186), (Key::ProcedureStatic(local), 187)]
        );
        assert!(!inventory.append_orders.contains_key(&Table::Variable));
        assert_eq!(
            &*plan.shared_slot_order,
            &[Key::ProcedureStatic(local), shared]
        );
    }
}
