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

/// What `contribute` adds to an inventory, and what it was computed from: the projection's parts (by `Arc` identity), the
/// source class order, the touched paths and the inventory's pinned rows. A body edit keeps all of them, so the next
/// request adds the retained rows instead of computing them again (`contribute_retained`).
pub(crate) struct ClassRows {
    types: Arc<[crate::class_projection::TypeProjection]>,
    fields: Arc<[Arc<crate::class_projection::FieldProjection>]>,
    procedure_statics: Arc<[crate::class_projection::ProcedureStaticProjection]>,
    shared_slot_order: Arc<[Key]>,
    procedure_membership: Arc<[Key]>,
    source_type_order: Vec<SymbolId>,
    touches: Vec<SymbolId>,
    fixed: Vec<(Key, u32)>,
    entries: Vec<Entry>,
    spellings: Vec<(SymbolId, Arc<[u8]>)>,
    type_order: Vec<Key>,
    procedure_order: Vec<Key>,
}
impl ClassRows {
    fn same_inputs(
        &self,
        plan: &ClassProjection,
        source_type_order: &[SymbolId],
        touches: &[SymbolId],
        fixed: &[(Key, u32)],
    ) -> bool {
        Arc::ptr_eq(&self.types, &plan.types)
            && Arc::ptr_eq(&self.fields, &plan.fields)
            && Arc::ptr_eq(&self.procedure_statics, &plan.procedure_statics)
            && Arc::ptr_eq(&self.shared_slot_order, &plan.shared_slot_order)
            && Arc::ptr_eq(&self.procedure_membership, &plan.procedure_membership)
            && self.source_type_order == source_type_order
            && self.touches == touches
            && self.fixed == fixed
    }
    fn same_rows(&self, other: &Self) -> Option<&'static str> {
        if self.entries != other.entries {
            Some("entries")
        } else if self.spellings != other.spellings {
            Some("spellings")
        } else if self.type_order != other.type_order {
            Some("type order")
        } else if self.procedure_order != other.procedure_order {
            Some("procedure order")
        } else {
            None
        }
    }
}

/// Whether `DMB_CLASS_INVENTORY_VERIFY=1`: retained class rows are computed again and compared.
fn verify_enabled() -> bool {
    static ENABLED: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ENABLED.get_or_init(|| std::env::var_os("DMB_CLASS_INVENTORY_VERIFY").is_some_and(|value| value == "1"))
}

/// `contribute` through `retained`, the rows of the last request: when this request's inputs are the same, those rows are
/// added again without computing them; otherwise they are computed and kept for the next request. A request that fails
/// later leaves rows that are still a function of their inputs, so nothing is undone.
pub(crate) fn contribute_retained(
    plan: &ClassProjection,
    symbols: &SymbolTable,
    source_type_order: &[SymbolId],
    touches: &[SymbolId],
    inventory: &mut LinkInventory,
    retained: Option<&std::sync::Mutex<Option<Arc<ClassRows>>>>,
) -> Result<(), String> {
    let Some(retained) = retained else {
        return contribute(plan, symbols, source_type_order, touches, inventory);
    };
    let held = retained.lock().unwrap_or_else(|error| error.into_inner()).clone();
    let rows = match held.filter(|rows| rows.same_inputs(plan, source_type_order, touches, &inventory.fixed)) {
        Some(rows) => {
            if verify_enabled() {
                let fresh = rows_of(plan, symbols, source_type_order, touches, inventory)?;
                let difference = rows.same_rows(&fresh);
                crate::daemon_eprintln!(
                    "native class inventory verify: {}",
                    difference.map_or("retained rows equal".to_string(), |part| format!("mismatch ({part})"))
                );
                if difference.is_some() {
                    *retained.lock().unwrap_or_else(|error| error.into_inner()) = None;
                    return Err(format!("retained class rows differ from the computed ones ({})", difference.unwrap()));
                }
            }
            crate::daemon_eprintln!("native class inventory: retained ({} rows)", rows.entries.len());
            rows
        }
        None => {
            let rows = Arc::new(rows_of(plan, symbols, source_type_order, touches, inventory)?);
            *retained.lock().unwrap_or_else(|error| error.into_inner()) = Some(Arc::clone(&rows));
            crate::daemon_eprintln!("native class inventory: computed ({} rows)", rows.entries.len());
            rows
        }
    };
    apply(&rows, inventory)
}

/// `touches`: every path a declaration block names, first encounter first
/// (`AllocationRoster::touches`); it orders the class table as DreamMaker does.
pub fn contribute(
    plan: &ClassProjection,
    symbols: &SymbolTable,
    source_type_order: &[SymbolId],
    touches: &[SymbolId],
    inventory: &mut LinkInventory,
) -> Result<(), String> {
    let rows = rows_of(plan, symbols, source_type_order, touches, inventory)?;
    apply(&rows, inventory)
}

/// Add computed class rows and orders to the inventory.
fn apply(rows: &ClassRows, inventory: &mut LinkInventory) -> Result<(), String> {
    inventory.entries.extend(rows.entries.iter().cloned());
    inventory.spellings.extend(rows.spellings.iter().cloned());
    if inventory.orders.contains_key(&Table::Type) || inventory.append_orders.contains_key(&Table::Type) {
        return Err("class order supplied twice".into());
    }
    inventory
        .fixed
        .retain(|(key, _)| !matches!(key, Key::Type(_)));
    inventory.reserved_prefixes.remove(&Table::Type);
    inventory.orders.insert(Table::Type, rows.type_order.clone());
    for (table, fresh) in [(Table::Procedure, rows.procedure_order.clone())] {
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

/// The rows and orders `contribute` adds, computed from the projection and the inventory's pinned rows.
fn rows_of(
    plan: &ClassProjection,
    symbols: &SymbolTable,
    source_type_order: &[SymbolId],
    touches: &[SymbolId],
    inventory: &LinkInventory,
) -> Result<ClassRows, String> {
    let mut entries = Vec::new();
    let mut spellings = Vec::new();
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
        entries.push(Entry {
            key: Key::Type(ty.path),
            content: content.into(),
        });
        spellings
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
        entries.push(Entry {
            key,
            content: content.into(),
        });
        for symbol in [field.owner, field.name] {
            spellings.push((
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
        entries.push(Entry {
            key,
            content: content.into(),
        });
        for symbol in [
            local.identity.procedure.owner,
            local.identity.procedure.name,
            local.identity.name,
        ] {
            spellings.push((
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
    // The shared slot order is checked above and is the footer's order (members.rs); it is not a numbering order: every
    // variable record is a link row numbered in the one `Variable` table (incremental_core.md, lane 11, N1).
    drop(projected);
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
    Ok(ClassRows {
        types: Arc::clone(&plan.types),
        fields: Arc::clone(&plan.fields),
        procedure_statics: Arc::clone(&plan.procedure_statics),
        shared_slot_order: Arc::clone(&plan.shared_slot_order),
        procedure_membership: Arc::clone(&plan.procedure_membership),
        source_type_order: source_type_order.to_vec(),
        touches: touches.to_vec(),
        fixed: inventory.fixed.clone(),
        entries,
        spellings,
        type_order: type_order.into_iter().map(Key::Type).collect(),
        procedure_order,
    })
}

/// The variable records the class side writes, as link rows (incremental_core.md, lane 11, N1): every declared field's
/// record is `Key::Variable { owner, name }` (a shared field's row and its slot content come from `contribute`; an instance
/// field's row is added here), procedure statics are `Key::ProcedureStatic` rows (`contribute`). The link numbers them all
/// with the frame records (`Key::LocalVariable`) and the builtin `vars` record in one `Variable` table; nothing is pinned
/// by counting what composition will append before them. Footer order is a separate declaration roster and is never
/// substituted for a record index.
pub(crate) fn bind_global_records(
    plan: &ClassProjection,
    inventory: &mut LinkInventory,
) -> Result<(), String> {
    let builtin_vars = inventory
        .entries
        .iter()
        .any(|entry| entry.key == Key::BuiltinGlobalVars);
    if builtin_vars {
        // Composition names the builtin record "vars": a link row like every output string (incremental_core.md 11, E1).
        crate::symbolic::string_rows([std::sync::Arc::<[u8]>::from(&b"vars"[..])], inventory);
    }
    let retained: HashSet<Key> = inventory.fixed.iter().map(|(key, _)| *key).collect();
    let roster = plan.variable_record_roster();
    for record in roster.iter() {
        let crate::class_projection::VariableRecord::Field(index) = record else {
            continue;
        };
        let field = &plan.fields[index];
        if field.shared {
            continue;
        }
        let key = Key::Variable {
            owner: field.owner,
            name: field.name,
        };
        if retained.contains(&key) {
            return Err("source field redeclares retained record".into());
        }
        inventory.entries.push(Entry {
            key,
            content: Arc::<[u8]>::from(&b"dm-field-record-v1\0"[..]).into(),
        });
    }
    inventory.append_orders.remove(&Table::Variable);
    Ok(())
}

#[cfg(test)]
mod global_record_tests {
    use super::*;
    #[test]
    fn field_records_are_link_rows_without_changing_footer_order() {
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
        inventory.entries.push(Entry {
            key: Key::BuiltinGlobalVars,
            content: Vec::<u8>::new().into(),
        });
        inventory
            .append_orders
            .insert(Table::Variable, plan.shared_slot_order.to_vec());
        bind_global_records(&plan, &mut inventory).unwrap();
        // Nothing is pinned: the instance field's record is a link row, numbered with every other record.
        assert!(inventory.fixed.is_empty());
        let instance = Key::Variable {
            owner,
            name: SymbolId::of("instance"),
        };
        assert!(inventory.entries.iter().any(|entry| entry.key == instance));
        assert!(!inventory.entries.iter().any(|entry| entry.key == shared));
        assert!(!inventory.append_orders.contains_key(&Table::Variable));
        assert_eq!(
            &*plan.shared_slot_order,
            &[Key::ProcedureStatic(local), shared]
        );
    }
}
