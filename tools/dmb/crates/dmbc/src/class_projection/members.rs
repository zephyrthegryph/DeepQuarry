//! Wire materialization of scalar members and procedure chains.
use super::*;

/// Append scalar variable records/default assignments and procedure chains to a
/// staged output. Shared operand IDs are checked against actual VarIDs; instance
/// field declaration IDs remain a separate exact(owner,name) record domain.
/// The caller discards this staged image on error and must emit any runtime
/// initializer units before publication.
pub fn materialize_members(
    dmb: &mut byond_dmb::dmb::Dmb,
    projection: &ClassProjection,
    tables: &dm_link::LinkTables,
    symbols: &dm_ir::SymbolTable,
    value_types: &dyn TypeValuePolicy,
) -> Result<(), ProjectionError> {
    let mut pool = crate::composition::StringIndex::build(dmb)
        .map_err(|e| ProjectionError::Unsupported(format!("world strings {e:?}")))?;
    materialize_members_with_strings(dmb, projection, tables, symbols, value_types, &mut pool)
}

pub(crate) fn materialize_members_with_strings(
    dmb: &mut byond_dmb::dmb::Dmb,
    projection: &ClassProjection,
    tables: &dm_link::LinkTables,
    symbols: &dm_ir::SymbolTable,
    value_types: &dyn TypeValuePolicy,
    pool: &mut crate::composition::StringIndex,
) -> Result<(), ProjectionError> {
    let mobs = crate::mob_writer::materialize_projection(dmb, tables, projection)
        .map_err(ProjectionError::Unsupported)?;
    materialize_members_with_mob_bindings(
        dmb,
        projection,
        (tables, mobs),
        symbols,
        value_types,
        pool,
    )
}

pub(crate) fn materialize_members_with_mob_bindings(
    dmb: &mut byond_dmb::dmb::Dmb,
    projection: &ClassProjection,
    domains: (&dm_link::LinkTables, dm_link::MobBindings),
    symbols: &dm_ir::SymbolTable,
    value_types: &dyn TypeValuePolicy,
    pool: &mut crate::composition::StringIndex,
) -> Result<(), ProjectionError> {
    let tables = domains.0;
    let mut lists = super::class_lists::ClassLists::default();
    materialize_members_with_roster(dmb, projection, domains, symbols, value_types, pool, None, &mut lists)?;
    lists.flush(dmb, Some(tables)).map(|_| ())
}
/// The Variables record `(kind, value)` of a null, number or text scalar; `None` for any other value (a type, a
/// resource, a procedure, a list: those need the link tables or the whole program).
pub(crate) fn plain_scalar_record(
    dmb: &mut byond_dmb::dmb::Dmb,
    pool: &mut crate::composition::StringIndex,
    value: &SemanticValue,
) -> Result<Option<(u8, u32)>, ProjectionError> {
    Ok(Some(match value {
        SemanticValue::Null => (0, 0),
        SemanticValue::NumberBits(bits) => (42, *bits),
        SemanticValue::Text(bytes) => (
            6,
            pool.intern(dmb, bytes)
                .map_err(|e| ProjectionError::Unsupported(format!("string literal {e:?}")))?,
        ),
        _ => return Ok(None),
    }))
}

/// Variables-table record of each declared field, `(owner, name) -> record`,
/// retained so a numeric default edit can patch the record in place.
#[derive(Clone, Debug, Default)]
pub(crate) struct FieldRecords(pub(crate) Arc<HashMap<(SymbolId, SymbolId), u32>>);
#[allow(clippy::too_many_arguments)]
pub(crate) fn materialize_members_with_roster(
    dmb: &mut byond_dmb::dmb::Dmb,
    projection: &ClassProjection,
    domains: (&dm_link::LinkTables, dm_link::MobBindings),
    symbols: &dm_ir::SymbolTable,
    value_types: &dyn TypeValuePolicy,
    pool: &mut crate::composition::StringIndex,
    roster: Option<&MaterializedClassRoster>,
    lists: &mut super::class_lists::ClassLists,
) -> Result<FieldRecords, ProjectionError> {
    materialize_members_scoped(dmb, projection, domains, symbols, value_types, pool, roster, lists, None)
}
/// `materialize_members_with_roster` over a class set (`ClassScope`, composition from the delta): only the set's
/// declarations, assignments and procedure lists are written; the world, client and savefile records are not (no set
/// holds their owners); every other class's declaration records are the retained ones.
#[allow(clippy::too_many_arguments)]
pub(crate) fn materialize_members_scoped(
    dmb: &mut byond_dmb::dmb::Dmb,
    projection: &ClassProjection,
    domains: (&dm_link::LinkTables, dm_link::MobBindings),
    symbols: &dm_ir::SymbolTable,
    value_types: &dyn TypeValuePolicy,
    pool: &mut crate::composition::StringIndex,
    roster: Option<&MaterializedClassRoster>,
    lists: &mut super::class_lists::ClassLists,
    scope: Option<&ClassScope<'_>>,
) -> Result<FieldRecords, ProjectionError> {
    let in_scope = |owner: SymbolId| scope.is_none_or(|scope| scope.owners.contains(&owner));
    use crate::symbolic::{ClassListOwner, DECLARATIONS_LIST, FOOTER_LIST, INITIAL_VALUES_LIST, OVERRIDES_LIST};
    let (tables, mobs) = domains;
    let mut mm_lap = std::time::Instant::now();
    let mut mm_mark = |label: &str| {
        if dm_profile::detail_enabled() {
            eprintln!("detail {label}: {:.3}s", mm_lap.elapsed().as_secs_f64());
        }
        mm_lap = std::time::Instant::now();
    };
    use byond_dmb::{dmb::Variable, ids::NONE};
    struct Values<'a> {
        underlying: &'a dyn TypeValuePolicy,
        mobs: HashMap<SymbolId, u32>,
        tables: &'a dm_link::LinkTables,
    }
    impl TypeValuePolicy for Values<'_> {
        fn tag(&self, path: SymbolId) -> Result<u8, ProjectionError> {
            self.underlying.tag(path)
        }
        fn world_name_default(&self) -> Option<Arc<[u8]>> {
            self.underlying.world_name_default()
        }
        fn resource_index(&self, path: SymbolId) -> Result<u32, ProjectionError> {
            let key = self.underlying.resource_key(path)?;
            if !matches!(key, Key::Resource(_)) {
                return Err(ProjectionError::Unsupported(
                    "resource policy returned a non-resource key".into(),
                ));
            }
            self.tables.index(key).ok_or_else(|| {
                ProjectionError::Unsupported(
                    "resource content absent from frozen link inventory".into(),
                )
            })
        }
        fn mob_index(&self, path: SymbolId) -> Result<u32, ProjectionError> {
            self.mobs.get(&path).copied().ok_or_else(|| {
                ProjectionError::Unsupported(
                    "mob default absent from explicit type inventory".into(),
                )
            })
        }
    }
    let values = Values {
        underlying: value_types,
        mobs,
        tables,
    };
    let value_types: &dyn TypeValuePolicy = &values;
    let text = |symbol| {
        symbols.text(symbol).ok_or_else(|| {
            ProjectionError::Unsupported(format!("missing field spelling {symbol:?}"))
        })
    };
    let world = SymbolId::of("/world");
    let savefile = SymbolId::of("/savefile");
    let client_order = routing::client_configuration_order(projection, tables)?;
    let client_owners: HashSet<_> = client_order.iter().copied().collect();
    if scope.is_none() {
        let savefile_values = projection
            .fields
            .iter()
            .filter(|field| {
                field.owner == savefile
                    && field.intrinsic
                    && field.name == SymbolId::of("byond_version")
            })
            .map(|field| match &field.value {
                DefaultValue::Scalar(value) => {
                    crate::savefile_projection::project(value).map_err(ProjectionError::Unsupported)
                }
                _ => Err(ProjectionError::Unsupported(
                    "savefile header requires scalar default".into(),
                )),
            })
            .collect::<Result<Vec<_>, _>>()?;
        crate::savefile_projection::apply(dmb, &savefile_values)
            .map_err(ProjectionError::Unsupported)?;
        let world_values = projection
            .fields
            .iter()
            .filter(|field| field.owner == world && field.intrinsic)
            .map(|field| match &field.value {
                DefaultValue::Scalar(value) => Ok((text(field.name)?, value)),
                _ => Err(ProjectionError::Unsupported(
                    "world intrinsic constructor default unsupported".into(),
                )),
            })
            .collect::<Result<Vec<_>, ProjectionError>>()?;
        let mut directives = crate::world_projection::project(world_values)
            .map_err(|error| ProjectionError::Unsupported(format!("world policy {error:?}")))?;
        if !directives.iter().any(|directive| {
            matches!(
                directive,
                crate::world_projection::Directive::Text {
                    field: crate::world_projection::TextField::Name,
                    ..
                }
            )
        }) {
            if let Some(name) = value_types.world_name_default() {
                directives.insert(
                    0,
                    crate::world_projection::Directive::Text {
                        field: crate::world_projection::TextField::Name,
                        bytes: Some(name),
                    },
                );
            }
        }
        let client_directives = client_header_directives(&projection.fields, &client_order, symbols)?;
        crate::client_projection::apply(dmb, &client_directives);
        struct Defaults<'a> {
            tables: &'a dm_link::LinkTables,
            values: &'a dyn TypeValuePolicy,
        }
        impl crate::world_writer::DefaultBindings for Defaults<'_> {
            fn index(
                &self,
                kind: crate::world_projection::DefaultKind,
                path: SymbolId,
            ) -> Result<u32, String> {
                match kind {
                    crate::world_projection::DefaultKind::Mob => {
                        self.values.mob_index(path).map_err(|e| format!("{e:?}"))
                    }
                    _ => self
                        .tables
                        .index(Key::Type(path))
                        .ok_or_else(|| "world default class missing".into()),
                }
            }
        }

        crate::world_writer::apply(
            dmb,
            &directives,
            pool,
            &Defaults {
                tables,
                values: value_types,
            },
        )
        .map_err(ProjectionError::Unsupported)?;
        if let Some(script) = client_directives
            .iter()
            .rev()
            .find_map(|directive| match directive {
                crate::client_projection::Directive::Script(script) => Some(script),
                _ => None,
            })
        {
            struct ScriptBindings<'a> {
                strings: &'a mut crate::composition::StringIndex,
                resources: &'a dyn TypeValuePolicy,
            }
            impl crate::client_script::Bindings for ScriptBindings<'_> {
                fn string(
                    &mut self,
                    dmb: &mut byond_dmb::dmb::Dmb,
                    bytes: &[u8],
                ) -> Result<u32, String> {
                    self.strings
                        .intern(dmb, bytes)
                        .map_err(|error| format!("{error:?}"))
                }
                fn resource(&self, symbol: SymbolId) -> Result<u32, String> {
                    self.resources
                        .resource_index(symbol)
                        .map_err(|error| format!("{error:?}"))
                }
            }
            crate::client_script::apply(
                dmb,
                script,
                &mut ScriptBindings {
                    strings: pool,
                    resources: value_types,
                },
            )
            .map_err(ProjectionError::Unsupported)?;
        }
    }
    mm_mark("mm.headers_done");
    let mut legacy_classes = HashMap::new();
    let mut declarations = HashMap::new();
    if let Some(scope) = scope {
        // The retained records of every class outside the set; the set's are written below.
        declarations.extend(
            scope.declarations.0.iter().filter(|((owner, _), _)| !scope.owners.contains(owner)).map(|(k, v)| (*k, *v)),
        );
    }
    for (index, class) in dmb.classes.iter().enumerate().filter(|_| scope.is_none()) {
        let owner = if let Some(roster) = roster {
            roster.owner(index).ok_or(ProjectionError::MissingMember)?
        } else {
            let path = dmb
                .string(class.path_string_id())
                .ok_or(ProjectionError::MissingMember)?;
            let owner = SymbolId::of_bytes(path);
            if text(owner)?.as_bytes() != path
                || legacy_classes.insert(owner, index as u32).is_some()
            {
                return Err(ProjectionError::Unsupported(
                    "ambiguous retained class paths".into(),
                ));
            }
            owner
        };
        for (variable, _) in dmb.class_variable_declarations(index).unwrap_or_default() {
            let record = dmb
                .variables
                .get(variable as usize)
                .ok_or(ProjectionError::MissingMember)?;
            let name = dmb
                .string(record.name)
                .ok_or(ProjectionError::MissingMember)?;
            let symbol = SymbolId::of_bytes(name);
            // Unknown engine fields remain indexed by exact bytes, not claimed
            // typed. Only source fields with checked symbol spellings use them.
            if declarations.insert((owner, symbol), variable).is_some() {
                return Err(ProjectionError::Unsupported(
                    "ambiguous declaring field records".into(),
                ));
            }
        }
    }

    let classes = roster.map(|roster| &roster.ids).unwrap_or(&legacy_classes);

    fn scalar(
        dmb: &mut byond_dmb::dmb::Dmb,
        pool: &mut crate::composition::StringIndex,
        default: &DefaultValue,
        tables: &dm_link::LinkTables,
        types: &dyn TypeValuePolicy,
    ) -> Result<(u8, u32), ProjectionError> {
        let value = match default {
            DefaultValue::Transform(_) => {
                return Err(ProjectionError::Unsupported(
                    "transform default outside intrinsic transform".into(),
                ));
            }
            DefaultValue::Scalar(value) => value,
            DefaultValue::InitializerExpression { token, .. } => return Ok((62, *token)),
        };
        if let Some(record) = plain_scalar_record(dmb, pool, value)? {
            return Ok(record);
        }
        match value {
            SemanticValue::Null | SemanticValue::NumberBits(_) | SemanticValue::Text(_) => {
                unreachable!("plain scalars are handled by plain_scalar_record")
            }
            SemanticValue::Type(path) => {
                let tag = types.tag(*path)?;
                if let Some(primitive) = dm_codegen_byond::NativePrimitiveType::from_symbol(*path) {
                    if tag != primitive.tag() {
                        return Err(ProjectionError::Unsupported(
                            "primitive family policy disagrees with captured native tag".into(),
                        ));
                    }
                    return Ok((tag, 0));
                }
                let index = if tag == 8 {
                    types.mob_index(*path)?
                } else {
                    tables.index(Key::Type(*path)).ok_or_else(|| {
                        ProjectionError::Unsupported("missing type literal binding".into())
                    })?
                };
                Ok((tag, index))
            }
            SemanticValue::Resource(path) => Ok((12, types.resource_index(*path)?)),
            SemanticValue::Procedure(identity) => {
                let key = if identity.verb {
                    Key::Verb {
                        owner: identity.owner,
                        name: identity.name,
                        occurrence: identity.occurrence,
                    }
                } else {
                    Key::Proc {
                        owner: identity.owner,
                        name: identity.name,
                        occurrence: identity.occurrence,
                    }
                };
                let index = tables.index(key).ok_or_else(|| {
                    ProjectionError::Unsupported(
                        "procedure literal absent from frozen link inventory".into(),
                    )
                })?;
                Ok((38, index))
            }
            SemanticValue::ModifiedInstance(instance) => {
                let key = Key::Instance(SymbolId::of(&instance.alias()));
                let index = tables.index(key).ok_or_else(|| {
                    ProjectionError::Unsupported(
                        "modified default descriptor absent from frozen inventory".into(),
                    )
                })?;
                if tables.content(key) != Some(instance.canonical_bytes()) {
                    return Err(ProjectionError::Unsupported(
                        "modified default descriptor content differs from frozen inventory".into(),
                    ));
                }
                Ok((41, index))
            }
            SemanticValue::List(_) => Err(ProjectionError::Unsupported(
                "list literal requires initializer materialization".into(),
            )),
        }
    }
    let mut shared_records = BTreeMap::new();
    let record_roster = projection.variable_record_roster();
    mm_mark("mm.declarations_index");
    for record in record_roster.iter() {
        match record {
            VariableRecord::Field(index) if !in_scope(projection.fields[index].owner) => {}
            VariableRecord::ProcedureStatic(index) if scope.is_some_and(|scope| !scope.statics.contains(&index)) => {}
            VariableRecord::Field(index) => {
                let field = &projection.fields[index];
                let flags = field.wire_flags.ok_or_else(|| {
                    ProjectionError::Unsupported("formal declaration wire flags unavailable".into())
                })?;
                if declarations.contains_key(&(field.owner, field.name)) {
                    return Err(ProjectionError::Unsupported(
                        "source field redeclares retained record".into(),
                    ));
                }
                let name = pool
                    .intern(dmb, text(field.name)?.as_bytes())
                    .map_err(|e| ProjectionError::Unsupported(format!("field name {e:?}")))?;
                let (kind, value) = scalar(dmb, pool, &field.value, tables, value_types)?;
                // Every field record is a link row `Key::Variable { owner, name }` (lane 11, N1): written at its index.
                let record_key = Key::Variable {
                    owner: field.owner,
                    name: field.name,
                };
                let variable = crate::composition::put_variable(
                    dmb,
                    tables.index(record_key),
                    Variable { kind, value, name },
                )
                .map_err(|error| ProjectionError::Unsupported(format!("field record {error:?}")))?;
                declarations.insert((field.owner, field.name), variable);
                if field.shared {
                    let key = record_key;
                    let index = tables.index(key).ok_or_else(|| {
                        ProjectionError::Unsupported("shared slot binding missing".into())
                    })?;
                    if index != variable {
                        return Err(ProjectionError::Unsupported(
                            "shared VarID disagrees with record allocation".into(),
                        ));
                    }
                    if shared_records.insert(key, (variable, flags)).is_some() {
                        return Err(ProjectionError::Unsupported(
                            "duplicate shared slot record".into(),
                        ));
                    }
                }
                if field.owner != SymbolId::of("/") {
                    let class = *classes
                        .get(&field.owner)
                        .ok_or(ProjectionError::MissingMember)?;
                    lists.extend(
                        dmb,
                        ClassListOwner::Class(field.owner),
                        Some(class),
                        DECLARATIONS_LIST,
                        [variable, flags],
                    )?;
                }
            }
            VariableRecord::ProcedureStatic(index) => {
                let local = &projection.procedure_statics[index];
                let index = tables
                    .index(Key::ProcedureStatic(local.identity))
                    .ok_or_else(|| {
                        ProjectionError::Unsupported("procedure static slot binding missing".into())
                    })?;
                let name = pool
                    .intern(dmb, text(local.identity.name)?.as_bytes())
                    .map_err(|error| {
                        ProjectionError::Unsupported(format!("procedure static name {error:?}"))
                    })?;
                let (kind, value) = scalar(dmb, pool, &local.value, tables, value_types)?;
                let variable = crate::composition::put_variable(dmb, Some(index), Variable { kind, value, name })
                    .map_err(|error| ProjectionError::Unsupported(format!("procedure static record {error:?}")))?;
                if index != variable {
                    return Err(ProjectionError::Unsupported(
                        "procedure static VarID disagrees with record allocation".into(),
                    ));
                }
                // Over a class set the footer is laid out below from the link's rows; the record alone is written.
                if scope.is_some() {
                    continue;
                }
                if shared_records
                    .insert(
                        Key::ProcedureStatic(local.identity),
                        (variable, local.wire_flags),
                    )
                    .is_some()
                {
                    return Err(ProjectionError::Unsupported(
                        "duplicate procedure static shared slot".into(),
                    ));
                }
            }
        }
    }
    if scope.is_some() {
        // A class set holds no shared field (`scope_refusal`), but a class added or removed can move where the link's
        // ledger places the shared records among themselves: the footer is laid out again in the current order from
        // the retained records (a shared field's record is its link row, a static's its own), and written only when it
        // differs. The engine's own words before the shared records stay.
        let mut entries = Vec::new();
        let flags: HashMap<(SymbolId, SymbolId), u32> = projection
            .fields
            .iter()
            .filter(|field| field.role == FieldRole::Declaration && field.shared)
            .filter_map(|field| field.wire_flags.map(|flags| ((field.owner, field.name), flags)))
            .collect();
        let statics: HashMap<_, u32> =
            projection.procedure_statics.iter().map(|local| (local.identity, local.wire_flags)).collect();
        for key in projection.shared_slot_order.iter() {
            let (record, flag) = match key {
                Key::Variable { owner, name } => (
                    *declarations.get(&(*owner, *name)).ok_or_else(|| {
                        ProjectionError::Unsupported("shared record outside the class set not retained".into())
                    })?,
                    *flags.get(&(*owner, *name)).ok_or_else(|| {
                        ProjectionError::Unsupported("shared declaration wire flags unavailable".into())
                    })?,
                ),
                Key::ProcedureStatic(identity) => {
                    if text(identity.name)? == "vars" {
                        continue;
                    }
                    (
                        tables.index(*key).ok_or_else(|| {
                            ProjectionError::Unsupported("procedure static slot binding missing".into())
                        })?,
                        *statics.get(identity).ok_or_else(|| {
                            ProjectionError::Unsupported("procedure static projection missing".into())
                        })?,
                    )
                }
                _ => return Err(ProjectionError::Unsupported("shared slot order names another key".into())),
            };
            entries.extend([record, flag & !4]);
        }
        let current = lists.current(dmb, ClassListOwner::Footer, None, FOOTER_LIST)?;
        let Some(prefix) = current.len().checked_sub(entries.len()) else {
            return Err(ProjectionError::Unsupported("variable footer shorter than its shared records".into()));
        };
        let (engine, tail) = current.split_at(prefix);
        if tail != entries.as_slice() {
            let pairs = |words: &[u32]| {
                let mut pairs: Vec<(u32, u32)> = words.chunks(2).map(|pair| (pair[0], pair[1])).collect();
                pairs.sort_unstable();
                pairs
            };
            if prefix % 2 != 0 || pairs(tail) != pairs(&entries) {
                return Err(ProjectionError::Unsupported(
                    "variable footer holds other shared records than the class set's composition".into(),
                ));
            }
            let mut footer = engine.to_vec();
            footer.extend(entries);
            lists.set(ClassListOwner::Footer, None, FOOTER_LIST, footer)?;
        }
    }
    if !shared_records.is_empty() {
        let mut footer = lists.current(dmb, ClassListOwner::Footer, None, FOOTER_LIST)?.to_vec();
        if footer.len() % 2 != 0 {
            return Err(ProjectionError::Unsupported(
                "invalid variable footer".into(),
            ));
        }
        for key in projection.shared_slot_order.iter() {
            let Some((record, flags)) = shared_records.remove(key) else {
                continue;
            };
            // Captured DreamMaker keeps the real procedure-static slot named
            // vars, but excludes it from the global vars declaration footer.
            if matches!(key, Key::ProcedureStatic(identity) if text(identity.name)? == "vars") {
                continue;
            }
            // BYOND retains tmp on the class declaration, but strips it from
            // the shared VM slot footer (including globals and proc statics).
            footer.extend([record, flags & !4]);
        }
        if !shared_records.is_empty() {
            return Err(ProjectionError::Unsupported(
                "shared declaration order incomplete".into(),
            ));
        }
        lists.set(ClassListOwner::Footer, None, FOOTER_LIST, footer)?;
    }
    let mut mob_settings = BTreeMap::<u32, Vec<(u8, u32)>>::new();
    mm_mark("mm.records");
    for (field_index, field) in projection
        .fields
        .iter()
        .enumerate()
        .filter(|(_, field)| field.role == FieldRole::Assignment && in_scope(field.owner))
    {
        if routing::separate_intrinsic_field(field, &client_owners, symbols)? {
            continue;
        }
        if field.shared {
            return Err(ProjectionError::Unsupported(
                "shared variable reinitialization requires explicit compile-error policy".into(),
            ));
        }
        let class = *classes
            .get(&field.owner)
            .ok_or(ProjectionError::MissingMember)?;
        if field.intrinsic && !declarations.contains_key(&(field.declaring_owner, field.name)) {
            let name = text(field.name)?;
            if let DefaultValue::Transform(matrix) = &field.value {
                if name != "transform" || field.declaring_owner != SymbolId::of("/atom") {
                    return Err(ProjectionError::Unsupported(
                        "transform default has uncertified target".into(),
                    ));
                }
                let record = &mut dmb.classes[class as usize];
                let identity = [1.0f32.to_bits(), 0, 0, 0, 1.0f32.to_bits(), 0];
                record.transform_flag = u8::from(*matrix != identity);
                record.transform = (*matrix != identity).then_some(*matrix);
                continue;
            }
            let (kind, value) = scalar(dmb, pool, &field.value, tables, value_types)?;
            if let Some(message) = field_placements::source_error_message(field) {
                return Err(projection.field_placements.error(field_index, message));
            }
            let numeric = match &field.value {
                DefaultValue::Scalar(SemanticValue::NumberBits(bits)) => {
                    Some(f32::from_bits(*bits))
                }
                _ => None,
            };
            let integer = |low: f32, high: f32| -> Result<f32, ProjectionError> {
                let number = numeric
                    .filter(|number| {
                        number.is_finite()
                            && number.fract() == 0.0
                            && *number >= low
                            && *number <= high
                    })
                    .ok_or_else(|| {
                        ProjectionError::Unsupported(format!(
                            "invalid intrinsic {name} numeric value"
                        ))
                    })?;
                Ok(number)
            };
            if field.declaring_owner == SymbolId::of("/mob")
                && values.mobs.contains_key(&field.owner)
            {
                let setting = match name {
                    "sight" => Some(0),
                    "see_in_dark" => Some(1),
                    "see_invisible" => Some(2),
                    _ => None,
                };
                if let Some(setting) = setting {
                    let number = numeric.filter(|number| number.is_finite()).ok_or_else(|| {
                        ProjectionError::Unsupported(format!(
                            "invalid intrinsic {name} numeric value"
                        ))
                    })?;
                    // Positive fractions truncate toward zero in the pinned VM record.
                    if number as f64 > u32::MAX as f64 {
                        return Err(ProjectionError::Unsupported(format!(
                            "invalid intrinsic {name} numeric value"
                        )));
                    }
                    mob_settings
                        .entry(class)
                        .or_default()
                        .push((setting, number as u32));
                    continue;
                }
            }
            // BYOND retains invisibility as a builtin default as well as its
            // zero/nonzero appearance-header bit. Keep the normal default arm.
            if name == "invisibility" {
                let visible = match &field.value {
                    DefaultValue::Scalar(SemanticValue::Null) => true,
                    _ => {
                        numeric.ok_or_else(|| {
                            ProjectionError::Unsupported("invisibility is not numeric".into())
                        })? == 0.0
                    }
                };
                dmb.classes[class as usize].set_normally_visible(visible);
            }
            if name == "transform" && kind == 0 {
                dmb.classes[class as usize].transform_flag = 0;
                dmb.classes[class as usize].transform = None;
                continue;
            }
            match name {
                "name" | "desc" | "icon_state" | "text" | "maptext" | "suffix" => {
                    if kind != 0 && kind != 6 {
                        return Err(ProjectionError::Unsupported(
                            "intrinsic text default has wrong value kind".into(),
                        ));
                    }
                    let mut id = if kind == 0 { NONE } else { value };
                    // An authored `icon_state = ""` is stored as null by DreamMaker (name, desc and suffix keep the
                    // empty string).
                    if name == "icon_state" && id != NONE && dmb.string(id) == Some(b"".as_slice()) {
                        id = NONE;
                    }
                    let record = &mut dmb.classes[class as usize];
                    match name {
                        "name" => record.initial_ids[2] = id,
                        "desc" => record.initial_ids[3] = id,
                        "icon_state" => record.initial_ids[5] = id,
                        "text" => record.text = id,
                        "maptext" => record.maptext = id,
                        _ => record.suffix = id,
                    }
                }
                "icon" => {
                    if kind != 0 && kind != 12 {
                        return Err(ProjectionError::Unsupported(
                            "icon default is not a resource".into(),
                        ));
                    }
                    dmb.classes[class as usize].initial_ids[4] =
                        if kind == 0 { NONE } else { value };
                }
                "gender" if field.declaring_owner == SymbolId::of("/atom") => {
                    let code = match &field.value {
                        DefaultValue::Scalar(SemanticValue::Text(value)) => match value.as_ref() {
                            b"neuter" => 0,
                            b"male" => 1,
                            b"female" => 2,
                            b"plural" => 3,
                            _ => {
                                return Err(projection
                                    .field_placements
                                    .error(field_index, "invalid gender".into()));
                            }
                        },
                        _ => {
                            return Err(ProjectionError::Unsupported(
                                "gender default is not text".into(),
                            ));
                        }
                    };
                    dmb.classes[class as usize]
                        .set_gender_code(code)
                        .map_err(|error| ProjectionError::Unsupported(error.to_string()))?;
                }
                "density" => dmb.classes[class as usize].set_dense(integer(0.0, 1.0)? != 0.0),
                "opacity" => dmb.classes[class as usize].set_opaque(integer(0.0, 1.0)? != 0.0),
                "layer" => {
                    dmb.classes[class as usize].layer_bits = match field.value {
                        DefaultValue::Scalar(SemanticValue::NumberBits(bits)) => bits,
                        _ => {
                            return Err(ProjectionError::Unsupported(
                                "layer is not numeric".into(),
                            ));
                        }
                    }
                }
                "dir" => {
                    dmb.classes[class as usize].direction = direction::header_direction(numeric)?;
                }
                "maptext_width" | "maptext_height" | "maptext_x" | "maptext_y" => {
                    let slot = match name {
                        "maptext_width" => 0,
                        "maptext_height" => 1,
                        "maptext_x" => 2,
                        _ => 3,
                    };
                    dmb.classes[class as usize].maptext_geometry[slot] = if slot < 2 {
                        integer(0.0, 65535.0)? as u16
                    } else {
                        integer(-32768.0, 32767.0)? as i16 as u16
                    };
                }
                "mouse_opacity" => dmb.classes[class as usize]
                    .set_mouse_opacity(integer(0.0, 255.0)? as u8)
                    .map_err(|e| ProjectionError::Unsupported(e.to_string()))?,
                "animate_movement" => dmb.classes[class as usize]
                    .set_animate_movement(integer(0.0, 255.0)? as u8)
                    .map_err(|e| ProjectionError::Unsupported(e.to_string()))?,
                "luminosity" => {
                    dmb.classes[class as usize]
                        .set_luminosity(integer(0.0, 7.0)? as u8)
                        .map_err(|e| ProjectionError::Unsupported(e.to_string()))?;
                    // Pinned BYOND stores authored luminosity both in the
                    // appearance header and as a builtin selector default,
                    // including assignments equal to the engine baseline.
                    let selector = pool.intern(dmb, name.as_bytes()).map_err(|e| {
                        ProjectionError::Unsupported(format!("luminosity selector {e:?}"))
                    })?;
                    let mut words = vec![selector];
                    words.extend(encoded_constant(kind, value)?);
                    lists.extend(dmb, ClassListOwner::Class(field.owner), Some(class), OVERRIDES_LIST, words)?;
                }
                "appearance_flags" => {
                    dmb.classes[class as usize]
                        .set_appearance_flags(integer(0.0, u32::MAX as f32)? as u32)
                }
                _ => {
                    let selector = pool.intern(dmb, name.as_bytes()).map_err(|e| {
                        ProjectionError::Unsupported(format!("native selector {e:?}"))
                    })?;
                    let mut words = vec![selector];
                    words.extend(encoded_constant(kind, value)?);
                    lists.extend(dmb, ClassListOwner::Class(field.owner), Some(class), OVERRIDES_LIST, words)?;
                }
            }
            continue;
        }
        let variable = *declarations
            .get(&(field.declaring_owner, field.name))
            .ok_or(ProjectionError::MissingMember)?;
        let (kind, value) = scalar(dmb, pool, &field.value, tables, value_types)?;
        let mut words = vec![variable];
        words.extend(encoded_constant(kind, value)?);
        lists.extend(dmb, ClassListOwner::Class(field.owner), Some(class), INITIAL_VALUES_LIST, words)?;
    }
    crate::mob_writer::apply_settings(dmb, &mob_settings).map_err(ProjectionError::Unsupported)?;
    let proc_lists = methods::procedure_membership(projection, tables)?;
    mm_mark("mm.fields");
    for ((owner, verb), mut entries) in proc_lists {
        if !in_scope(owner) {
            continue;
        }
        if owner == SymbolId::of("/world") {
            if verb {
                return Err(ProjectionError::Unsupported(
                    "world verb ABI not supported".into(),
                ));
            }
            entries.extend_from_slice(lists.current(dmb, ClassListOwner::World, None, crate::symbolic::PROC_LIST)?);
            lists.set(ClassListOwner::World, None, crate::symbolic::PROC_LIST, entries)?;
        } else {
            let class = *classes.get(&owner).ok_or(ProjectionError::MissingMember)?;
            let slot = if verb { crate::symbolic::VERB_LIST } else { crate::symbolic::PROC_LIST };
            entries.extend_from_slice(lists.current(dmb, ClassListOwner::Class(owner), Some(class), slot)?);
            lists.set(ClassListOwner::Class(owner), Some(class), slot, entries)?;
        }
    }
    mm_mark("mm.proc_lists");
    Ok(FieldRecords(Arc::new(declarations)))
}

#[cfg(test)]
#[path = "members_luminosity_tests.rs"]
mod luminosity_tests;

#[cfg(test)]
#[path = "members_transform_tests.rs"]
mod transform_tests;

#[cfg(test)]
#[path = "members_visibility_tests.rs"]
mod visibility_tests;

#[cfg(test)]
#[path = "members_mob_tests.rs"]
mod mob_tests;

#[cfg(test)]
#[path = "members_gender_tests.rs"]
mod gender_tests;

#[cfg(test)]
#[path = "members_mob_numeric_tests.rs"]
mod mob_numeric_tests;
#[cfg(test)]
#[path = "static_vars_tests.rs"]
mod static_vars_tests;

#[path = "members_direction.rs"]
mod direction;
