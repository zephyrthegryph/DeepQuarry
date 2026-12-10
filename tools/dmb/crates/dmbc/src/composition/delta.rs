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
    initializer_slots: Arc<Vec<procedure_plan::Slot<dm_link::InitializerIdentity>>>,
    /// The image each procedure-table row was written from, by roster position.
    images: RetainedImages,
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
    pub initializer_slots: Arc<Vec<procedure_plan::Slot<dm_link::InitializerIdentity>>>,
    pub images: RetainedImages,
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
            initializer_slots: full.initializer_slots,
            images: full.images,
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

/// The linked image words each procedure-table row is written from, by roster position (units, helpers, initializers).
/// A row reads its image: the link binds an image again when one of its relocation answers moved or was removed, and
/// a row whose image is another one than the retained row's is written again (`admit`). Images are interned, so an
/// image bound again to the same words is the same allocation; pointers are compared.
#[derive(Clone, Default)]
pub(super) struct RetainedImages {
    units: Vec<Option<Arc<Vec<u32>>>>,
    helpers: Vec<Option<Arc<Vec<u32>>>>,
    initializers: Vec<Option<Arc<Vec<u32>>>>,
}
impl RetainedImages {
    pub(super) fn of(batch: &FrozenBatch) -> Self {
        Self {
            units: batch.units.iter().map(|unit| unit.current_image_words().cloned()).collect(),
            helpers: batch.helpers.iter().map(|helper| helper.current_image_words().cloned()).collect(),
            initializers: batch.initializers.iter().map(|unit| unit.current_image_words().cloned()).collect(),
        }
    }
}
fn same_image(retained: Option<&Option<Arc<Vec<u32>>>>, current: Option<&Arc<Vec<u32>>>) -> bool {
    match (retained, current) {
        (Some(Some(retained)), Some(current)) => Arc::ptr_eq(retained, current),
        _ => false,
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
    /// A string row written in place (a moved string's new row, below the table's cut).
    String(usize, DmString),
    /// The world's global initializer procedure before an initializer row moved.
    WorldInitializer(u32),
    /// An instance's initializer procedure before a map or modified initializer row moved.
    Instance(usize, u32),
    /// The composition state's initializer slots and retained images before this composition replaced them.
    Rows(Arc<Vec<procedure_plan::Slot<dm_link::InitializerIdentity>>>, RetainedImages),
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
                // A string written in place or the world record: the encoder writes every table, reusing rows.
                Undo::Class(..) | Undo::Classes(..) | Undo::Lists(..) | Undo::Procs(..) | Undo::String(..)
                | Undo::WorldInitializer(_) | Undo::Instance(..) => return None,
                Undo::ClassState(..) | Undo::Procedures(..) | Undo::Rows(..) => {}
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
                Undo::String(index, row) => dmb.strings[index] = row,
                Undo::WorldInitializer(id) => dmb.world.ids[4] = id,
                Undo::Instance(index, id) => dmb.instances[index].initializer = id,
                Undo::Rows(initializers, images) => {
                    state.initializer_slots = initializers;
                    state.images = images;
                }
            }
        }
    }
}

/// A moved map or modified initializer's attachment: every instance holding its old procedure index holds the new one,
/// the index the non-text stage writes (`map_output`: the initializer key's table index). One pass over the old-to-new
/// map, so two moves that exchange rows are not applied twice.
fn attach_instances(dmb: &mut Dmb, undo: &mut UndoLog, moved: &HashMap<u32, u32>) -> usize {
    if moved.is_empty() {
        return 0;
    }
    let mut written = 0;
    for (index, instance) in dmb.instances.iter_mut().enumerate() {
        if let Some(&new) = moved.get(&instance.initializer) {
            undo.0.push(Undo::Instance(index, std::mem::replace(&mut instance.initializer, new)));
            written += 1;
        }
    }
    if report() {
        crate::daemon_eprintln!("native compose: {written} instance initializers follow {} moved rows", moved.len());
    }
    written
}

/// A row of the procedure table the delta dirtied (an index into the state's slots after admission).
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum DirtyRow {
    Unit(usize),
    Helper(usize),
    Initializer(usize),
}

/// Why each procedure-table row is written again and how the class set was formed (the census line,
/// `native compose census:`).
#[derive(Default)]
struct Census {
    /// Classes of the projection's set (types, fields, chains, declarations, membership).
    projected: usize,
    joined: [usize; 3],
    /// Classes that own a moved or removed key (a class record, a declaration record) and classes whose rows hold a
    /// moved or removed index.
    owners: usize,
    users: usize,
    /// Procedure rows: dirty by the link, an image bound again, a declaration mode, a moved key, a row holding a moved or
    /// removed index, an added procedure, a class initializer of the set.
    linked: usize,
    images: usize,
    modes: usize,
    moved: usize,
    holding: usize,
    added: usize,
    initializers: usize,
    /// Procedure static records written again (a record holding a moved or removed index).
    statics: usize,
    /// Old indexes the users scan looked for (moved and removed keys) and its seconds.
    invalid: usize,
    scan: f64,
}
impl Census {
    fn line(&self, set: usize, rows: usize) -> String {
        format!(
            "set={set} (projection {}: chains {}, declarations {}, membership {}; key owners {}; index users {}) \
             rows={rows} (link {}, images {}, modes {}, moved {}, holding {}, added {}, set initializers {}); \
             statics {}; invalid indexes {} scanned in {:.3}s",
            self.projected,
            self.joined[0],
            self.joined[1],
            self.joined[2],
            self.owners,
            self.users,
            self.linked,
            self.images,
            self.modes,
            self.moved,
            self.holding,
            self.added,
            self.initializers,
            self.statics,
            self.invalid,
            self.scan
        )
    }
}

/// What a request composes from the delta: the procedure-table rows it rewrites and the class set whose records, lists
/// and declaration records it writes again (`ProjectionOutput::class_set` and the readers of moved or removed keys;
/// empty: no class changed).
struct Admitted {
    rows: Vec<DirtyRow>,
    set: BTreeSet<SymbolId>,
    /// When the procedure roster or a procedure row's index changed: every unit's slot (sorted by table index, artifacts
    /// at the current roster) and the current unit roster.
    procedures: Option<(Arc<Vec<procedure_plan::Slot<crate::lowering::UnitIdentity>>>, Vec<crate::lowering::UnitIdentity>)>,
    /// The initializer slots at the current table indexes.
    initializers: Arc<Vec<procedure_plan::Slot<dm_link::InitializerIdentity>>>,
    /// The request's images (the state's on success).
    images: RetainedImages,
    census: Census,
    /// The procedure statics whose records are written again (indexes into the projection's statics).
    statics: BTreeSet<usize>,
    /// Moved map and modified instance initializers, old index to new.
    instance_initializers: HashMap<u32, u32>,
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

/// The old indexes the delta took from their keys (moved and removed keys), per table: a retained row holding one
/// read a key that is elsewhere now or gone.
#[derive(Default)]
struct Invalid {
    strings: HashSet<u32>,
    types: HashSet<u32>,
    procedures: HashSet<u32>,
    variables: HashSet<u32>,
    lists: HashSet<u32>,
    /// A moved map or modified instance's initializer: old index to new. The instances holding the old index are its
    /// attachment, written again with the new one (`attach_instances`).
    instance_initializers: HashMap<u32, u32>,
}
impl Invalid {
    fn of(delta: &dm_link::session::LinkDelta) -> Self {
        let mut invalid = Self::default();
        for (key, index) in delta.removed.iter().copied().chain(delta.moved.iter().map(|&(key, old, _)| (key, old))) {
            let table = match key.table() {
                dm_link::Table::String => &mut invalid.strings,
                dm_link::Table::Type => &mut invalid.types,
                dm_link::Table::Procedure => &mut invalid.procedures,
                dm_link::Table::Variable => &mut invalid.variables,
                dm_link::Table::List => &mut invalid.lists,
                _ => continue,
            };
            table.insert(index);
        }
        for &(key, old, new) in &delta.moved {
            if let Key::Initializer(dm_link::InitializerIdentity::Map { .. } | dm_link::InitializerIdentity::Modified(_)) = key {
                invalid.instance_initializers.insert(old, new);
            }
        }
        invalid
    }
    fn len(&self) -> usize {
        self.strings.len() + self.types.len() + self.procedures.len() + self.variables.len() + self.lists.len()
    }
    fn string(&self, id: u32) -> bool {
        id != byond_dmb::ids::NONE && self.strings.contains(&id)
    }
    fn class(&self, id: u32) -> bool {
        id != byond_dmb::ids::NONE && self.types.contains(&id)
    }
    fn procedure(&self, id: u32) -> bool {
        id != byond_dmb::ids::NONE && self.procedures.contains(&id)
    }
    fn variable(&self, id: u32) -> bool {
        id != byond_dmb::ids::NONE && self.variables.contains(&id)
    }
    fn list(&self, id: u32) -> bool {
        id != byond_dmb::ids::NONE && self.lists.contains(&id)
    }
    /// A typed value (a class value list entry, a variable record's value) naming an invalid index of its table.
    fn value(&self, tag: u8, id: u32) -> bool {
        use byond_dmb::operands::ValueKind;
        match ValueKind::from_tag(tag) {
            ValueKind::String => self.string(id),
            ValueKind::ProcPath => self.procedure(id),
            ValueKind::MobPath
            | ValueKind::MovablePath
            | ValueKind::AtomPath
            | ValueKind::AreaPath
            | ValueKind::DatumPath
            | ValueKind::SavefilePath
            | ValueKind::FilePath
            | ValueKind::ListPath
            | ValueKind::ImagePath
            | ValueKind::ClientPath
            | ValueKind::BuiltinPath => self.class(id),
            _ => false,
        }
    }
    /// A variable record (a declaration, a local, a formal) whose name or value names an invalid index.
    fn record(&self, record: &Variable) -> bool {
        self.string(record.name) || (record.kind != 42 && record.kind != 62 && self.value(record.kind, record.value))
    }
    fn variable_row(&self, dmb: &Dmb, variable: u32) -> bool {
        self.variable(variable) || dmb.variables.get(variable as usize).is_some_and(|row| self.record(row))
    }
}

/// The variable index of `users`'s uncovered record refusal.
fn uncovered_variable(reason: &str) -> Option<u32> {
    reason.strip_prefix("variable record ")?.split(' ').next()?.parse().ok()
}
/// A variable record the refusal names, for the census line: its fields, which of them is invalid, the link key at its
/// index and the lists that hold it.
fn describe_variable(dmb: &Dmb, tables: &dm_link::LinkTables, invalid: &Invalid, variable: u32) -> String {
    let Some(row) = dmb.variables.get(variable as usize) else { return "absent".into() };
    let key = tables
        .iter_assignments()
        .find(|(key, index)| *index == variable && key.table() == dm_link::Table::Variable)
        .map(|(key, _)| format!("{key:?}"))
        .unwrap_or_else(|| "no key".into());
    let holders: Vec<String> = dmb
        .lists
        .iter()
        .enumerate()
        .filter(|(_, words)| words.contains(&variable))
        .take(4)
        .map(|(id, _)| id.to_string())
        .collect();
    format!(
        "kind {} value {}{} name {}{} (\"{}\"); key {key}; lists holding it [{}]; footer {}, world globals {}",
        row.kind,
        row.value,
        if row.kind != 42 && row.kind != 62 && invalid.value(row.kind, row.value) { " (invalid)" } else { "" },
        row.name,
        if invalid.string(row.name) { " (invalid)" } else { "" },
        dmb.string(row.name).map(|bytes| String::from_utf8_lossy(bytes).into_owned()).unwrap_or_default(),
        holders.join(", "),
        dmb.variable_footer,
        dmb.world.ids.iter().map(|id| id.to_string()).collect::<Vec<_>>().join("/"),
    )
}

/// The rows of the retained model that hold an invalid index: the classes (by slot) whose record, lists or declaration
/// records hold one, and the procedure-table rows (by index) whose record, locals or arguments do (their code is the
/// image's, compared apart). A class's initializer attachment (`lists_and_procs[2]`) and the world's global initializer
/// are the initializer rows' own (written with them). Err names a whole-model row that holds one (the world, a mob, an
/// instance, the grid, a procedure reference, the variable footer): those are not written over a set.
struct Users {
    classes: BTreeSet<usize>,
    procedures: BTreeSet<usize>,
}
fn users(dmb: &Dmb, invalid: &Invalid, statics: &HashSet<u32>) -> Result<Users, String> {
    let mut classes = BTreeSet::new();
    for (slot, class) in dmb.classes.iter().enumerate() {
        let strings = [
            class.path_string_id(),
            class.name_string_id(),
            class.description_string_id(),
            class.icon_state_string_id(),
            class.text,
            class.maptext,
            class.suffix,
        ];
        let lists = [
            class.verb_list_id(),
            class.proc_list_id(),
            class.initialized_variable_list_id(),
            class.defining_variable_list_id(),
            class.overriding_variable_list_id(),
        ];
        let record = strings.into_iter().any(|id| invalid.string(id))
            || invalid.class(class.parent_class_id())
            || lists.into_iter().any(|id| invalid.list(id));
        let rows = || {
            [class.verb_list_id(), class.proc_list_id()]
                .into_iter()
                .filter(|&id| id != byond_dmb::ids::NONE)
                .any(|id| dmb.lists.get(id as usize).is_some_and(|words| words.iter().any(|&p| invalid.procedure(p))))
                || dmb.class_initial_values(slot).is_some_and(|values| {
                    values.iter().any(|v| invalid.variable(v.variable_id) || invalid.value(v.value.tag(), v.value.id()))
                })
                || dmb
                    .class_variable_declarations(slot)
                    .is_some_and(|declared| declared.iter().any(|&(variable, _)| invalid.variable_row(dmb, variable)))
                || dmb.class_builtin_overrides(slot).is_some_and(|overrides| {
                    overrides.iter().any(|o| invalid.string(o.name_string_id) || invalid.value(o.value.tag(), o.value.id()))
                })
        };
        if record || rows() {
            classes.insert(slot);
        }
    }
    // The variable records the found classes write (their declarations), and the procedure statics' records (their
    // writer writes a static's record alone, `ClassScope::statics`).
    let mut covered: HashSet<u32> = statics.clone();
    for &slot in &classes {
        if let Some(declared) = dmb.class_variable_declarations(slot) {
            covered.extend(declared.iter().map(|&(variable, _)| variable));
        }
    }
    let mut procedures = BTreeSet::new();
    for (index, row) in dmb.procs.iter().enumerate() {
        if dmb.is_reserved_proc_slot(index) {
            continue;
        }
        let locals = row.code_locals_args[1];
        let holds = row.strings.iter().any(|&id| invalid.string(id))
            || row.code_locals_args.iter().any(|&id| invalid.list(id))
            || dmb
                .lists
                .get(locals as usize)
                .is_some_and(|words| locals != byond_dmb::ids::NONE && words.iter().any(|&v| invalid.variable_row(dmb, v)))
            || dmb
                .proc_arguments_iter(index)
                .is_some_and(|mut arguments| arguments.any(|argument| invalid.variable_row(dmb, argument.variable_id)));
        if holds {
            procedures.insert(index);
            if let Some(words) = dmb.lists.get(locals as usize).filter(|_| locals != byond_dmb::ids::NONE) {
                covered.extend(words.iter().copied());
            }
            if let Some(arguments) = dmb.proc_arguments_iter(index) {
                covered.extend(arguments.map(|argument| argument.variable_id));
            }
        }
    }
    // A variable record holding an invalid index that none of those rows writes (a procedure static, the builtin
    // `vars` record, a footer record) is not written over a set.
    if let Some(variable) = dmb
        .variables
        .iter()
        .enumerate()
        .find(|(index, row)| invalid.record(row) && !covered.contains(&(*index as u32)))
        .map(|(index, _)| index)
    {
        return Err(format!("variable record {variable} holds a moved or removed index and no row found writes it"));
    }
    let world = &dmb.world;
    let named = |what: &str| Err(format!("{what} holds a moved or removed index"));
    if [world.ids[1], world.ids[2], world.client, world.image].into_iter().any(|id| invalid.class(id)) {
        return named("the world's classes");
    }
    let world_procs = world.ids[3];
    if invalid.list(world_procs)
        || (world_procs != byond_dmb::ids::NONE
            && dmb.lists.get(world_procs as usize).is_some_and(|words| words.iter().any(|&p| invalid.procedure(p))))
    {
        return named("the world's procedure list");
    }
    if [
        world.ids[5],
        world.ids[6],
        world.client_script,
        world.hub_password,
        world.server_name,
        world.hub_channel_skin[0],
        world.hub_channel_skin[1],
    ]
    .into_iter()
    .chain(world.command_ids.iter().copied())
    .any(|id| invalid.string(id))
    {
        return named("the world's strings");
    }
    if dmb.mobs.iter().any(|mob| invalid.class(mob.class) || invalid.string(mob.key)) {
        return named("a mob record");
    }
    if dmb
        .instances
        .iter()
        .any(|instance| {
            (instance.kind != 8 && invalid.class(instance.class))
                || (invalid.procedure(instance.initializer)
                    && !invalid.instance_initializers.contains_key(&instance.initializer))
        })
    {
        return named("an instance");
    }
    if dmb.grid.iter().any(|run| invalid.list(run.contents)) {
        return named("the grid");
    }
    if dmb.proc_references.iter().any(|&id| invalid.procedure(id)) {
        return named("a procedure reference");
    }
    let footer = dmb.variable_footer;
    if invalid.list(footer)
        || dmb
            .lists
            .get(footer as usize)
            .is_some_and(|words| {
                words.chunks(2).any(|pair| invalid.variable(pair[0]) || (!statics.contains(&pair[0]) && invalid.variable_row(dmb, pair[0])))
            })
    {
        return named("the variable footer");
    }
    Ok(Users { classes, procedures })
}

/// Why this request composes in full (Err), else what it composes from the delta.
#[allow(clippy::too_many_arguments)]
fn admit(
    state: &ComposeState,
    dmb: &Dmb,
    engine: &[u8],
    batch: &FrozenBatch,
    projection: &crate::class_projection::ClassProjection,
    values: &dyn crate::class_projection::TypeValuePolicy,
    stage: Option<&dyn NonTextOutputStage>,
    symbols: &SymbolTable,
) -> Result<Admitted, String> {
    use crate::lowering::UnitIdentity;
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
    if delta.slots_changed {
        return Err("a slot alias changed".into());
    }
    let mut census = Census::default();
    // The classes whose own projection entries changed; a part that is not per class composes in full.
    let projected = state
        .projection
        .class_set(&projection.output(), symbols)
        .map_err(|part| format!("class projection changed ({part})"))?;
    census.projected = projected.classes.len();
    census.joined = projected.joined;
    let mut set = projected.classes;
    // Every key the delta moved or removed is read by the rows that hold its old index: a key's own owner (a class
    // record, a declaration record) and every class whose rows hold such an index join the set; a procedure-table row
    // that holds one is written again. Keys of other kinds compose in full.
    let unit_key = |key: &Key| matches!(key, Key::Proc { .. } | Key::Verb { .. });
    for (key, _) in &delta.removed {
        match key {
            Key::String(_) | Key::LocalVariable { .. } | Key::ListRow { .. } | Key::Proc { .. } | Key::Verb { .. } => {}
            Key::Type(path) | Key::Variable { owner: path, .. } => {
                if set.insert(*path) {
                    census.owners += 1;
                }
            }
            other => return Err(format!("a removed {other:?} is not composed over a set")),
        }
    }
    for (key, _, _) in &delta.moved {
        match key {
            Key::String(_) | Key::LocalVariable { .. } | Key::ListRow { .. } | Key::Proc { .. } | Key::Verb { .. } => {}
            Key::Initializer(_) => {}
            Key::Type(path) | Key::Variable { owner: path, .. } => {
                if set.insert(*path) {
                    census.owners += 1;
                }
            }
            other => return Err(format!("a moved {other:?} is not composed over a set")),
        }
    }
    let invalid = Invalid::of(delta);
    census.invalid = invalid.len();
    let instance_initializers = invalid.instance_initializers.clone();
    // The procedure statics' records by their link row (written by their own writer when one holds an invalid index). With
    // no moved or removed index no record holds an invalid one, so none is visited.
    let static_rows: HashMap<u32, usize> = if invalid.len() == 0 {
        HashMap::new()
    } else {
        projection
            .procedure_statics
            .iter()
            .enumerate()
            .filter_map(|(at, local)| batch.tables.index(Key::ProcedureStatic(local.identity)).map(|row| (row, at)))
            .collect()
    };
    let static_indexes: HashSet<u32> = static_rows.keys().copied().collect();
    let statics: BTreeSet<usize> = static_rows
        .iter()
        .filter(|(row, _)| dmb.variables.get(**row as usize).is_some_and(|record| invalid.record(record)))
        .map(|(_, at)| *at)
        .collect();
    census.statics = statics.len();
    let held = if census.invalid == 0 {
        Users { classes: BTreeSet::new(), procedures: BTreeSet::new() }
    } else {
        let started = std::time::Instant::now();
        let _timer = dm_profile::detail_timer("compose.delta.users");
        let held = users(dmb, &invalid, &static_indexes).map_err(|reason| match uncovered_variable(&reason) {
            Some(variable) => format!("{reason}: {}", describe_variable(dmb, &batch.tables, &invalid, variable)),
            None => reason,
        })?;
        census.scan = started.elapsed().as_secs_f64();
        held
    };
    // A class row holding a moved or removed index: its path is the retained record's (the slot is its key's old index
    // or its current one).
    for &slot in &held.classes {
        let path = dmb
            .string(dmb.classes[slot].path_string_id())
            .and_then(|path| std::str::from_utf8(path).ok())
            .ok_or_else(|| format!("class slot {slot} holding a moved index has no path"))?;
        let path = SymbolId::of(path);
        let key = Key::Type(path);
        let at = delta.removed.iter().any(|&(removed, index)| removed == key && index as usize == slot)
            || delta.moved.iter().any(|&(moved, old, _)| moved == key && old as usize == slot)
            || batch.tables.index(key) == Some(slot as u32);
        if !at {
            return Err(format!("class slot {slot} holding a moved index is not its path's"));
        }
        if set.insert(path) {
            census.users += 1;
        }
    }
    if !set.is_empty() {
        if let Some(reason) = crate::class_projection::scope_refusal(projection, &batch.tables, &set)
            .map_err(|error| format!("class set: {error:?}"))?
        {
            return Err(reason);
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
    let removed_keys: HashSet<Key> = delta.removed.iter().map(|(key, _)| *key).collect();
    let moved_to: HashMap<Key, u32> = delta.moved.iter().map(|&(key, _, new)| (key, new)).collect();
    let added_units: Vec<(usize, UnitIdentity)> = batch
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
    // An added key is a string, a local variable, the set's own or an added procedure's key or list.
    if let Some((key, _)) = delta.added.iter().find(|(key, _)| {
        !(matches!(key, Key::String(_) | Key::LocalVariable { .. })
            || of_set(key)
            || (unit_key(key) && added_keys.contains(key))
            || added_lists.contains(key))
    }) {
        return Err(format!(
            "keys changed ({} added, {} removed, {} moved; first other: {key:?})",
            delta.added.len(),
            delta.removed.len(),
            delta.moved.len()
        ));
    }
    if let Some(id) = delta.removed_contributors.iter().find(|id| match id {
        dm_link::session::ContributorId::Keyed(key) => !(removed_keys.contains(key) && (unit_key(key) || of_set(key))),
        dm_link::session::ContributorId::Base(_) => true,
    }) {
        return Err(format!("removed link contributor {id:?} is not a removed procedure or class of the set"));
    }
    if let Some(key) = delta.content_changed.iter().find(|key| {
        !(matches!(
            key,
            Key::Proc { .. } | Key::Verb { .. } | Key::ArgumentSource { .. } | Key::LocalVariable { .. } | Key::String(_)
        ) || of_set(key))
    }) {
        return Err(format!("content of {key:?} changed"));
    }
    // The unit roster: the retained one less the removed procedures is the current one less the added ones; `kept_at`
    // maps each retained roster position to its current one.
    let fresh: HashSet<usize> = added_units.iter().map(|(index, _)| *index).collect();
    let mut kept_at = Vec::with_capacity(state.units.len());
    {
        let mut current = batch.units.iter().enumerate().filter(|(index, _)| !fresh.contains(index));
        for identity in &state.units {
            if removed_keys.contains(&crate::symbolic::unit_key(*identity)) {
                kept_at.push(None);
                continue;
            }
            match current.next() {
                Some((index, unit)) if unit.lowered.identity == *identity => kept_at.push(Some(index)),
                _ => return Err("the procedure roster changed".into()),
            }
        }
        if current.next().is_some() {
            return Err("the procedure roster changed".into());
        }
    }
    let helper_key = |key: &Key| matches!(key, Key::ArgumentSource { .. });
    if delta.added.iter().chain(&delta.removed).any(|(key, _)| helper_key(key))
        || delta.moved.iter().any(|(key, _, _)| helper_key(key))
        || !state
            .helpers
            .iter()
            .copied()
            .eq(batch.helpers.iter().map(|helper| crate::symbolic::helper_key(helper.owner, helper.argument)))
    {
        return Err("the helper roster or a helper row's index changed".into());
    }
    if !state.initializers.iter().copied().eq(batch.initializers.iter().map(|unit| unit.identity)) {
        return Err("the initializer roster changed".into());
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
    // The unit slots: removed procedures' slots dropped, moved ones at their new rows, added ones at the table's end;
    // artifacts at the current roster. Rebuilt only when one of those changed.
    let procedures_changed = !added_units.is_empty()
        || delta.removed.iter().any(|(key, _)| unit_key(key))
        || delta.moved.iter().any(|(key, _, _)| unit_key(key));
    let procedures = if !procedures_changed {
        None
    } else {
        let mut slots = Vec::with_capacity(state.procedures.len() + added_units.len());
        for slot in state.procedures.iter() {
            let key = crate::symbolic::unit_key(slot.identity);
            if removed_keys.contains(&key) {
                continue;
            }
            let artifact = match slot.artifact {
                Some(artifact) => Some(
                    kept_at
                        .get(artifact)
                        .copied()
                        .flatten()
                        .ok_or("a retained procedure slot's unit is not in the current roster")?,
                ),
                None => None,
            };
            let table_index = moved_to.get(&key).copied().unwrap_or(slot.table_index);
            slots.push(procedure_plan::Slot { table_index, artifact, ..*slot });
        }
        for &(index, identity) in &added_units {
            let table_index = batch.tables.index(crate::symbolic::unit_key(identity)).ok_or("an added unit is not linked")?;
            slots.push(procedure_plan::Slot { table_index, identity, artifact: Some(index) });
        }
        slots.sort_by_key(|slot| slot.table_index);
        if slots.windows(2).any(|pair| pair[0].table_index == pair[1].table_index) {
            return Err("two procedure slots share a row".into());
        }
        Some((Arc::new(slots), batch.units.iter().map(|unit| unit.lowered.identity).collect::<Vec<_>>()))
    };
    let slots = procedures.as_ref().map_or(&state.procedures, |(slots, _)| slots);
    let initializers: Arc<Vec<procedure_plan::Slot<dm_link::InitializerIdentity>>> =
        if delta.moved.iter().any(|(key, _, _)| matches!(key, Key::Initializer(_))) {
            let mut moved: Vec<_> = state
                .initializer_slots
                .iter()
                .map(|slot| procedure_plan::Slot {
                    table_index: moved_to.get(&Key::Initializer(slot.identity)).copied().unwrap_or(slot.table_index),
                    ..*slot
                })
                .collect();
            moved.sort_by_key(|slot| slot.table_index);
            Arc::new(moved)
        } else {
            Arc::clone(&state.initializer_slots)
        };
    let initializer_slot = |identity: dm_link::InitializerIdentity| {
        initializers.iter().position(|slot| slot.identity == identity).ok_or("an initializer has no procedure slot")
    };
    // The rows written again.
    let mut rows = BTreeSet::new();
    let unit_slot = |key: Key| -> Result<usize, String> {
        let index = batch.tables.index(key).ok_or("a dirty unit is not linked")?;
        slots.binary_search_by_key(&index, |slot| slot.table_index).map_err(|_| "a dirty unit has no procedure slot".to_string())
    };
    let helpers_of = |identity: UnitIdentity, rows: &mut BTreeSet<DirtyRow>| {
        for (helper, row) in state.helper_slots.iter().enumerate() {
            if let Key::ArgumentSource { owner, name, verb, occurrence, .. } = row.identity {
                if owner == identity.owner
                    && name == identity.name
                    && occurrence == identity.occurrence
                    && verb == (identity.namespace == crate::lowering::Namespace::Verb)
                {
                    rows.insert(DirtyRow::Helper(helper));
                }
            }
        }
    };
    for (slot, _) in slots.iter().enumerate().filter(|(_, slot)| added_keys.contains(&crate::symbolic::unit_key(slot.identity))) {
        rows.insert(DirtyRow::Unit(slot));
        census.added += 1;
    }
    for id in &delta.dirty {
        match id {
            dm_link::session::ContributorId::Base(_) => {}
            // An added procedure is written as one of the rows above.
            dm_link::session::ContributorId::Keyed(key) if added_keys.contains(key) && unit_key(key) => {}
            dm_link::session::ContributorId::Keyed(key @ (Key::Proc { .. } | Key::Verb { .. })) => {
                let slot = unit_slot(*key)?;
                if rows.insert(DirtyRow::Unit(slot)) {
                    census.linked += 1;
                }
                helpers_of(slots[slot].identity, &mut rows);
            }
            dm_link::session::ContributorId::Keyed(Key::Initializer(identity)) => {
                if rows.insert(DirtyRow::Initializer(initializer_slot(*identity)?)) {
                    census.linked += 1;
                }
            }
            // A class of the set: its record, lists and declaration records are written again.
            dm_link::session::ContributorId::Keyed(key) if of_set(key) => {}
            dm_link::session::ContributorId::Keyed(key) => {
                return Err(format!("dirty contributor {key:?} is not a procedure"));
            }
        }
    }
    // Images bound again (a relocation answer moved or was removed, or the unit changed).
    let images = RetainedImages::of(batch);
    for (retained, at) in kept_at.iter().enumerate() {
        let Some(index) = *at else { continue };
        if !same_image(state.images.units.get(retained), images.units[index].as_ref()) {
            let slot = unit_slot(crate::symbolic::unit_key(batch.units[index].lowered.identity))?;
            if rows.insert(DirtyRow::Unit(slot)) {
                census.images += 1;
            }
        }
    }
    for (helper, current) in images.helpers.iter().enumerate() {
        if !same_image(state.images.helpers.get(helper), current.as_ref()) {
            let slot = state
                .helper_slots
                .iter()
                .position(|slot| slot.artifact == Some(helper))
                .ok_or("a helper has no procedure slot")?;
            if rows.insert(DirtyRow::Helper(slot)) {
                census.images += 1;
            }
        }
    }
    for (initializer, current) in images.initializers.iter().enumerate() {
        if !same_image(state.images.initializers.get(initializer), current.as_ref()) {
            let slot = initializers
                .iter()
                .position(|slot| slot.artifact == Some(initializer))
                .ok_or("an initializer has no procedure slot")?;
            if rows.insert(DirtyRow::Initializer(slot)) {
                census.images += 1;
            }
        }
    }
    // A declaration mode is its row's frame.
    for key in &projected.modes {
        if rows.insert(DirtyRow::Unit(unit_slot(*key)?)) {
            census.modes += 1;
        }
    }
    // Moved procedure-table rows are written at their new rows.
    for (key, _, _) in &delta.moved {
        let row = match key {
            Key::Proc { .. } | Key::Verb { .. } => DirtyRow::Unit(unit_slot(*key)?),
            Key::Initializer(identity) => DirtyRow::Initializer(initializer_slot(*identity)?),
            _ => continue,
        };
        if rows.insert(row) {
            census.moved += 1;
        }
    }
    // Rows holding a moved or removed index (found at the retained row's index; a removed procedure needs nothing).
    for &old in &held.procedures {
        let old = old as u32;
        let row = if let Ok(retained) = state.procedures.binary_search_by_key(&old, |slot| slot.table_index) {
            let key = crate::symbolic::unit_key(state.procedures[retained].identity);
            if removed_keys.contains(&key) {
                continue;
            }
            DirtyRow::Unit(unit_slot(key)?)
        } else if let Some(helper) = state.helper_slots.iter().position(|slot| slot.table_index == old) {
            DirtyRow::Helper(helper)
        } else if let Some(slot) = state.initializer_slots.iter().find(|slot| slot.table_index == old) {
            DirtyRow::Initializer(initializer_slot(slot.identity)?)
        } else {
            return Err(format!("procedure row {old} holding a moved index has no slot"));
        };
        if rows.insert(row) {
            census.holding += 1;
        }
    }
    // A class initializer of the set is attached to the class's fresh record by its row's emission.
    for (slot, initializer) in initializers.iter().enumerate() {
        if let dm_link::InitializerIdentity::Class(owner) = initializer.identity {
            if set.contains(&owner) && rows.insert(DirtyRow::Initializer(slot)) {
                census.initializers += 1;
            }
        }
    }
    Ok(Admitted { rows: rows.into_iter().collect(), set, procedures, initializers, images, census, statics, instance_initializers })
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
    let mut census = Census::default();
    let admitted = admit(&state, &dmb, engine, batch, projection, values, stage, symbols).and_then(|admitted| {
        let Admitted { rows, set, procedures, initializers, images, census: admitted_census, statics, instance_initializers } =
            admitted;
        census = admitted_census;
        if seed.admit_same(&dmb).is_none() {
            return Err("the retained string seed does not cover the retained model".into());
        }
        // An added local variable is written by its procedure's re-emission: it must be a rewritten row's.
        let slots = procedures.as_ref().map_or(&state.procedures, |(slots, _)| slots);
        let rewritten: Vec<Key> = rows
            .iter()
            .map(|row| match row {
                DirtyRow::Unit(slot) => crate::symbolic::unit_key(slots[*slot].identity),
                DirtyRow::Helper(slot) => state.helper_slots[*slot].identity,
                DirtyRow::Initializer(slot) => Key::Initializer(initializers[*slot].identity),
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
                let (index, next) =
                    seed.extend(&dmb, keep, &tails.strings_in_place).map_err(|error| format!("string index: {error:?}"))?;
                if verify_enabled() {
                    let equal = next.equals_built(&dmb).map_err(|error| format!("string index: {error:?}"))?;
                    crate::daemon_eprintln!(
                        "native compose verify: string index {} the built one (tail from row {keep}, {} rows in place)",
                        if equal { "equals" } else { "differs from" },
                        tails.strings_in_place.len()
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
        undo.0.push(Undo::Rows(
            std::mem::replace(&mut state.initializer_slots, initializers),
            std::mem::replace(&mut state.images, images),
        ));
        // A procedure row cut from the table leaves the final instruction certificates.
        let cut: Vec<u32> = match tails.procs {
            Some((removed, _)) if removed > 0 => {
                state.certificates.keys().copied().filter(|&index| index as usize >= dmb.procs.len()).collect()
            }
            _ => Vec::new(),
        };
        for index in cut {
            let old = state.certificates.remove(&index);
            undo.0.push(Undo::Certificate(index, old));
        }
        attach_instances(&mut dmb, &mut undo, &instance_initializers);
        Ok((rows, set, statics, index, tails, next_seed))
    });
    let (rows, set, statics, mut string_index, tails, next_seed) = match admitted {
        Ok(admitted) => admitted,
        Err(reason) => {
            if report() {
                crate::daemon_eprintln!("native compose: full ({reason})");
                crate::daemon_eprintln!("native compose census: full ({reason})");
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
    let classes = if set.is_empty() && statics.is_empty() {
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
            &statics,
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
        // Every list row the tables grew by or a moved key filled in place was written (by a class of the set or a
        // procedure row written again), and so was every procedure, variable and class row a moved key filled.
        let from = dmb.lists.len() - tails.lists.map_or(0, |(_, added)| added);
        let unwritten = unwritten_list();
        let list = (from..dmb.lists.len())
            .chain(tails.in_place.lists.iter().map(|&index| index as usize))
            .find(|&index| dmb.lists.shared(index).is_some_and(|row| Arc::ptr_eq(row, &unwritten)));
        if let Some(index) = list {
            return Err(unsupported(format!("grown or filled list row {index} was not written")));
        }
        let sentinel = crate::composition::procedure_sentinel();
        if let Some(index) = tails.in_place.procs.iter().find(|&&index| dmb.procs[index as usize] == sentinel) {
            return Err(unsupported(format!("procedure row {index} a moved key filled was not written")));
        }
        if let Some(index) = tails.in_place.variables.iter().find(|&&index| dmb.variables[index as usize] == UNWRITTEN_VARIABLE) {
            return Err(unsupported(format!("variable record {index} a moved key filled was not written")));
        }
        if let Some(index) =
            tails.in_place.classes.iter().find(|&&index| dmb.classes[index as usize].path_string_id() == byond_dmb::ids::NONE)
        {
            return Err(unsupported(format!("class slot {index} a moved key filled was not written")));
        }
        Ok(())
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
        crate::daemon_eprintln!("native compose census: full (the composition from the delta failed: {error:?})");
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
            crate::daemon_eprintln!("native compose verify: MISMATCH ({} differences; the delta was undone)", differences.len());
            crate::daemon_eprintln!("native compose: full (the composition from the delta differs from the full one; undone)");
            return Ok(None);
        }
        verified_model = Some(full);
    }
    let same_header = dmb.header == final_header;
    let (units, helpers, initializers) = rows.iter().fold((0, 0, 0), |(units, helpers, initializers), row| match row {
        DirtyRow::Unit(_) => (units + 1, helpers, initializers),
        DirtyRow::Helper(_) => (units, helpers + 1, initializers),
        DirtyRow::Initializer(_) => (units, helpers, initializers + 1),
    });
    if report() {
        crate::daemon_eprintln!(
            "native compose: delta ({units} procedure rows, {helpers} helper rows, {initializers} initializer rows, {} classes \
             rewritten{}; {} writes undoable)",
            set.len(),
            tails.report(),
            undo.0.len()
        );
        crate::daemon_eprintln!("native compose census: {}; {}", census.line(set.len(), rows.len()), undo.written());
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

/// What `resize_tails` cut and added: (rows cut, rows added) per table, None where the table did not change; and the
/// rows below each table's cut that a moved key filled (written again by their writers, or for strings, here).
#[derive(Default)]
struct Tails {
    procs: Option<(usize, usize)>,
    strings: Option<(usize, usize)>,
    variables: Option<(usize, usize)>,
    classes: Option<(usize, usize)>,
    lists: Option<(usize, usize)>,
    in_place: InPlace,
    strings_in_place: Vec<u32>,
}
/// Rows below a table's cut that a moved key filled: reset to unwritten for their writers, checked after them.
#[derive(Default)]
struct InPlace {
    procs: Vec<u32>,
    variables: Vec<u32>,
    classes: Vec<u32>,
    lists: Vec<u32>,
}
impl Tails {
    fn report(&self) -> String {
        let mut out: String = [
            ("procedures", self.procs),
            ("strings", self.strings),
            ("variables", self.variables),
            ("classes", self.classes),
            ("lists", self.lists),
        ]
        .into_iter()
        .filter_map(|(name, change)| change.map(|(cut, added)| format!(", {name}: {cut} cut, {added} added")))
        .collect();
        let moved = [
            ("procedures", self.in_place.procs.len()),
            ("strings", self.strings_in_place.len()),
            ("variables", self.in_place.variables.len()),
            ("classes", self.in_place.classes.len()),
            ("lists", self.in_place.lists.len()),
        ];
        if moved.iter().any(|(_, count)| *count > 0) {
            let parts: Vec<String> =
                moved.iter().filter(|(_, count)| *count > 0).map(|(name, count)| format!("{name} {count}")).collect();
            out.push_str(&format!(", filled in place: {}", parts.join(" ")));
        }
        out
    }
}

/// The rows a table of `len` rows keeps and its new length when the delta removed and added keys only at its end:
/// removed rows must be the last ones (reserved padding above or below a removed row goes with it), added rows follow
/// the kept ones (reserved indexes padded between them, as the full composition pads them). A row both vacated and
/// filled (a removed key's hole a moved key fills) is neither: it stays, written again in place.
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

/// Per table, the rows the delta vacates (removed keys' and moved keys' old rows) and fills (added keys' and moved keys'
/// new rows): (vacated only, filled only, both). A row both vacated and filled stays (its writer writes it again); the
/// others are the table's cut end and its grown end.
fn table_shape(delta: &dm_link::session::LinkDelta, table: dm_link::Table) -> (Vec<u32>, Vec<u32>, Vec<u32>) {
    let removed: Vec<u32> = delta.removed.iter().filter(|(key, _)| key.table() == table).map(|&(_, index)| index).collect();
    let moved: Vec<(u32, u32)> =
        delta.moved.iter().filter(|(key, _, _)| key.table() == table).map(|&(_, old, new)| (old, new)).collect();
    let added: Vec<u32> = delta.added.iter().filter(|(key, _)| key.table() == table).map(|&(_, index)| index).collect();
    shape_of(&removed, &moved, &added)
}
/// `table_shape` of one table's removed rows, moved rows (old, new) and added rows.
fn shape_of(removed: &[u32], moved: &[(u32, u32)], added: &[u32]) -> (Vec<u32>, Vec<u32>, Vec<u32>) {
    let vacated: BTreeSet<u32> = removed.iter().copied().chain(moved.iter().map(|&(old, _)| old)).collect();
    let filled: BTreeSet<u32> = added.iter().copied().chain(moved.iter().map(|&(_, new)| new)).collect();
    (
        vacated.difference(&filled).copied().collect(),
        filled.difference(&vacated).copied().collect(),
        vacated.intersection(&filled).copied().collect(),
    )
}

/// Bring the tables to the link's rows: each table's cut end and grown end (`tail_shape`), and the rows below the cut a
/// moved key filled. Every string is one the link numbered (composition appends none), so the string table is the
/// link's: added and moved rows get their content. Procedure rows (a moved or added procedure's), variable records (a
/// procedure's locals, a set class's declarations), class records (a set class) and list rows (a set class's lists, a
/// procedure's) are left unwritten for their writers (procedure rows as the sentinel record, class records as the
/// placeholder record the full composition starts from). Recorded for undo.
fn resize_tails(dmb: &mut Dmb, undo: &mut UndoLog, tables: &dm_link::LinkTables) -> Result<Tails, String> {
    let delta = tables.delta().ok_or("the link has no delta")?;
    let mut tails = Tails::default();
    let none = |_: u32| false;
    // Procedure rows: the grown and filled rows are left for their writers (`emit_at`); reserved rows keep the sentinel
    // the full composition writes there.
    let (removed, added, filled) = table_shape(delta, dm_link::Table::Procedure);
    if !removed.is_empty() || !added.is_empty() || !filled.is_empty() {
        let len = dmb.procs.len();
        let reserved = |index: u32| dm_link::is_reserved_table_index(dm_link::Table::Procedure, index);
        let (keep, end) = tail_shape(len, removed, added, &reserved, "procedure")?;
        for &index in &filled {
            let row = std::mem::replace(
                dmb.procs.get_mut(index as usize).ok_or("a filled procedure row is past the table")?,
                crate::composition::procedure_sentinel(),
            );
            undo.0.push(Undo::Proc(index as usize, row));
        }
        if keep != len || end != len {
            undo.0.push(Undo::Procs(keep, dmb.procs[keep..].to_vec()));
            dmb.procs.truncate(keep);
            dmb.procs.resize(end, crate::composition::procedure_sentinel());
            tails.procs = Some((len - keep, end - keep));
        }
        tails.in_place.procs = filled;
    }
    // Variable records.
    let (removed, added, filled) = table_shape(delta, dm_link::Table::Variable);
    if !removed.is_empty() || !added.is_empty() || !filled.is_empty() {
        let len = dmb.variables.len();
        let (keep, end) = tail_shape(len, removed, added, &none, "variable")?;
        for &index in &filled {
            let row = std::mem::replace(
                dmb.variables.get_mut(index as usize).ok_or("a filled variable record is past the table")?,
                crate::composition::UNWRITTEN_VARIABLE,
            );
            undo.0.push(Undo::Variable(index as usize, row));
        }
        if keep != len || end != len {
            undo.0.push(Undo::Variables(keep, dmb.variables[keep..].to_vec()));
            dmb.variables.truncate(keep);
            dmb.variables.resize(end, crate::composition::UNWRITTEN_VARIABLE);
            tails.variables = Some((len - keep, end - keep));
        }
        tails.in_place.variables = filled;
    }
    // Class records.
    let (removed, added, filled) = table_shape(delta, dm_link::Table::Type);
    if !removed.is_empty() || !added.is_empty() || !filled.is_empty() {
        let len = dmb.classes.len();
        let (keep, end) = tail_shape(len, removed, added, &none, "class")?;
        let mut placeholder = dmb.classes.first().cloned().ok_or("the retained model has no classes")?;
        placeholder.initial_ids[0] = byond_dmb::ids::NONE;
        for &index in &filled {
            let row = std::mem::replace(
                dmb.classes.get_mut(index as usize).ok_or("a filled class slot is past the table")?,
                placeholder.clone(),
            );
            undo.0.push(Undo::Class(index as usize, row));
        }
        if keep != len || end != len {
            undo.0.push(Undo::Classes(keep, dmb.classes[keep..].to_vec()));
            dmb.classes.truncate(keep);
            dmb.classes.resize(end, placeholder);
            tails.classes = Some((len - keep, end - keep));
        }
        tails.in_place.classes = filled;
    }
    // List rows.
    let (removed, added, filled) = table_shape(delta, dm_link::Table::List);
    if !removed.is_empty() || !added.is_empty() || !filled.is_empty() {
        let len = dmb.lists.len();
        let reserved = |index: u32| dm_link::is_reserved_table_index(dm_link::Table::List, index);
        let (keep, end) = tail_shape(len, removed, added, &reserved, "list")?;
        for &index in &filled {
            let old = dmb.lists.shared(index as usize).cloned().ok_or("a filled list row is past the table")?;
            undo.0.push(Undo::List(index as usize, old));
            dmb.lists.set_shared(index as usize, unwritten_list());
        }
        if keep != len || end != len {
            undo.0.push(Undo::Lists(keep, dmb.lists.storage()[keep..].to_vec()));
            dmb.lists.resize_shared(keep, unwritten_list());
            for index in keep..end {
                dmb.lists.push_shared(if reserved(index as u32) { Arc::new(Vec::new()) } else { unwritten_list() });
            }
            tails.lists = Some((len - keep, end - keep));
        }
        tails.in_place.lists = filled;
    }
    // Strings: an added or moved key's row gets the link's content.
    let (removed, added_rows, filled) = table_shape(delta, dm_link::Table::String);
    if removed.is_empty() && added_rows.is_empty() && filled.is_empty() {
        return Ok(tails);
    }
    let len = dmb.strings.len();
    let (keep, _) = tail_shape(len, removed, added_rows, &|index| dm_link::is_reserved_string_index(index), "string")?;
    let content = |key: Key| -> Result<DmString, String> {
        let data = tables.content(key).ok_or("a string key has no content")?.to_vec();
        let long_chunks = u16::try_from(data.len() / 65535).map_err(|_| "string too large")?;
        Ok(DmString { data, long_chunks })
    };
    let mut rows: Vec<(u32, Key)> = delta
        .added
        .iter()
        .copied()
        .chain(delta.moved.iter().map(|&(key, _, new)| (key, new)))
        .filter(|(key, _)| matches!(key, Key::String(_)))
        .map(|(key, index)| (index, key))
        .collect();
    rows.sort_unstable_by_key(|(index, _)| *index);
    for &(index, key) in rows.iter().filter(|(index, _)| (*index as usize) < keep) {
        let row = std::mem::replace(
            dmb.strings.get_mut(index as usize).ok_or("a filled string row is past the table")?,
            content(key)?,
        );
        undo.0.push(Undo::String(index as usize, row));
        tails.strings_in_place.push(index);
    }
    let tail = dmb.strings[keep..].to_vec();
    undo.0.push(Undo::Strings(keep, tail));
    dmb.strings.truncate(keep);
    let mut count = 0;
    for &(index, key) in rows.iter().filter(|(index, _)| (*index as usize) >= keep) {
        while dmb.strings.len() < index as usize && dm_link::is_reserved_string_index(dmb.strings.len() as u32) {
            dmb.strings.push(DmString { data: Vec::new(), long_chunks: 0 });
        }
        if index as usize != dmb.strings.len() {
            return Err(format!("an added string key is not at the table's end (row {index}, {} rows)", dmb.strings.len()));
        }
        dmb.strings.push(content(key)?);
        count += 1;
    }
    tails.strings = Some((len - keep, count));
    Ok(tails)
}

impl UndoLog {
    /// The rows this composition wrote, per table (the census line).
    fn written(&self) -> String {
        let (mut procs, mut lists, mut variables, mut classes, mut strings) = (0usize, 0usize, 0usize, 0usize, 0usize);
        for undo in &self.0 {
            match undo {
                Undo::Proc(..) => procs += 1,
                Undo::List(..) => lists += 1,
                Undo::Variable(..) => variables += 1,
                Undo::Class(..) => classes += 1,
                Undo::String(..) => strings += 1,
                Undo::Procs(_, rows) => procs += rows.len(),
                Undo::Lists(_, rows) => lists += rows.len(),
                Undo::Variables(_, rows) => variables += rows.len(),
                Undo::Classes(_, rows) => classes += rows.len(),
                Undo::Strings(_, rows) => strings += rows.len(),
                _ => {}
            }
        }
        format!(
            "rows written over the retained model: procedures {procs}, lists {lists}, variables {variables}, classes \
             {classes}, strings {strings} (table tails counted by the rows they replaced)"
        )
    }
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
    statics: &BTreeSet<usize>,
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
        let slot = tables.index(Key::Type(path)).ok_or(CompositionError::MissingSymbol(path))? as usize;
        let skeleton = match engine_paths.get(spelling.as_bytes()) {
            // An engine class starts from its engine record, as `materialize_types_with_roster` keeps it: the engine's
            // own lists and header (engine rows of every table keep their engine index), the parent edge at the
            // parent's class slot.
            Some(&engine_index) => {
                let mut record = engine.classes[engine_index].clone();
                record.initial_ids[1] = match parents.get(&path).copied().flatten() {
                    None => byond_dmb::ids::NONE,
                    Some(parent) if text(symbols, parent)? == "/" => byond_dmb::ids::NONE,
                    Some(parent) => tables.index(Key::Type(parent)).ok_or(CompositionError::MissingSymbol(parent))?,
                };
                record
            }
            None => crate::class_projection::class_skeleton(
                &engine,
                &engine_paths,
                dmb,
                &parents,
                tables,
                symbols,
                string_index,
                path,
            )
            .map_err(projected)?,
        };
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
    // The procedure statics written again: their records unwritten for their writer.
    for &at in statics {
        let identity = projection.procedure_statics[at].identity;
        let index = tables.index(Key::ProcedureStatic(identity)).ok_or_else(|| unsupported("a static has no row"))? as usize;
        let row = dmb.variables.get(index).cloned().ok_or_else(|| unsupported("a static record is past the table"))?;
        if row != UNWRITTEN_VARIABLE {
            undo.0.push(Undo::Variable(index, row));
            dmb.variables[index] = UNWRITTEN_VARIABLE;
        }
        cleared_variables.push(index);
    }
    // The writers, over the set.
    let scope = crate::class_projection::ClassScope {
        owners: set,
        declarations: &state.fields,
        recipes: &state.recipes,
        statics,
    };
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
    if derived.is_err() || after != state.callback_headers.1 {
        for (class, before) in dmb.classes.iter_mut().zip(flags) {
            class.flags = before;
        }
        derived.map_err(projected)?;
        return Err(unsupported("the callback header flags changed"));
    }
    // A class outside the set whose inherited callback flags changed (a callback procedure added to or removed from an
    // ancestor in the set): the flag writer wrote its record; recorded for undo.
    let mut flagged = 0usize;
    for (slot, before) in flags.iter().enumerate() {
        if dmb.classes[slot].flags != *before && !slots.contains(&slot) {
            let mut old = dmb.classes[slot].clone();
            old.flags = *before;
            undo.0.push(Undo::Class(slot, old));
            flagged += 1;
        }
    }
    if flagged > 0 {
        crate::daemon_eprintln!("native compose: delta: callback flags of {flagged} classes outside the set written");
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
            DirtyRow::Initializer(slot) => {
                let slot = &state.initializer_slots[slot];
                (slot.table_index, Key::Initializer(slot.identity))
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
            DirtyRow::Initializer(slot) => {
                let slot = state.initializer_slots[slot];
                let initializer_index = slot.artifact.ok_or_else(|| unsupported("initializer artifact absent"))?;
                let words = batch.initializer_words(initializer_index, &state.mobs).map_err(CompositionError::Link)?;
                let initializer = &batch.initializers[initializer_index];
                let features = initializer.bytecode_features().composed_under(&batch.tables);
                emit_at(dmb, index, |dmb| {
                    helper_metadata::emit_numbered(
                        dmb,
                        &mut string_index,
                        Arc::clone(&words),
                        &initializer.local_names,
                        &[],
                        Some((owner, &batch.tables)),
                    )
                })?;
                // The row's attachment, as the full composition's emission writes it: the world's global initializer,
                // a class's initializer procedure. A map or modified instance's initializer is the instances holding
                // its index (`attach_instances`, after the rows).
                match slot.identity {
                    dm_link::InitializerIdentity::Global => {
                        if dmb.world.ids[4] != index {
                            undo.0.push(Undo::WorldInitializer(std::mem::replace(&mut dmb.world.ids[4], index)));
                        }
                    }
                    dm_link::InitializerIdentity::Class(owner) => {
                        let class = batch.tables.index(Key::Type(owner)).ok_or(CompositionError::MissingSymbol(owner))?;
                        let record = dmb
                            .classes
                            .get_mut(class as usize)
                            .ok_or_else(|| unsupported("initializer class absent"))?;
                        if record.lists_and_procs[2] != index {
                            let old = record.clone();
                            record.lists_and_procs[2] = index;
                            undo.0.push(Undo::Class(class as usize, old));
                        }
                    }
                    dm_link::InitializerIdentity::Map { .. } | dm_link::InitializerIdentity::Modified(_) => {}
                }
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
    use super::*;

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

    /// A removed key's hole filled by the table's highest row (the link's swap-remove): the hole is written again in
    /// place, the highest row is the cut end. Two removals, one at the end, the other filled.
    #[test]
    fn a_removed_key_filled_by_a_moved_one_is_written_in_place() {
        let none = |_: u32| false;
        let (removed, added, in_place) = shape_of(&[3], &[(9, 3)], &[]);
        assert_eq!((removed.clone(), added.clone(), in_place), (vec![9], vec![], vec![3]));
        assert_eq!(tail_shape(10, removed, added, &none, "t"), Ok((9, 9)));
        let (removed, added, in_place) = shape_of(&[2, 9], &[(8, 2)], &[]);
        assert_eq!(in_place, vec![2]);
        assert_eq!(tail_shape(10, removed, added, &none, "t"), Ok((8, 8)));
        // A moved row not at the end leaves a hole the shape refuses (the link never does this).
        let (removed, added, _) = shape_of(&[3], &[(5, 3)], &[]);
        assert!(tail_shape(10, removed, added, &none, "t").is_err());
    }

    fn template() -> Dmb {
        Dmb::from_bytes(include_bytes!("../../../../fixtures/native_template.bin")).unwrap()
    }

    /// The rows holding a removed or moved index: a class by its record's string and by a declaration record's name, a
    /// procedure by its record's string and by a local's name; the world holding one refuses.
    #[test]
    fn rows_holding_a_removed_index_are_found() {
        let mut dmb = template();
        let gone = dmb.strings.len() as u32;
        dmb.strings.push(DmString { data: b"gone".to_vec(), long_chunks: 0 });
        let mut invalid = Invalid::default();
        invalid.strings.insert(gone);
        assert!(users(&dmb, &invalid, &HashSet::new()).unwrap().classes.is_empty());
        let mut described = dmb.classes[0].clone();
        described.initial_ids[3] = gone;
        dmb.classes.push(described);
        let described = dmb.classes.len() - 1;
        let variable = dmb.variables.len() as u32;
        dmb.variables.push(Variable { kind: 0, value: 0, name: gone });
        let declarations = crate::composition::append_list(&mut dmb, vec![variable, 0]).unwrap();
        let mut declaring = dmb.classes[0].clone();
        declaring.lists_and_procs[4] = declarations;
        dmb.classes.push(declaring);
        let declaring = dmb.classes.len() - 1;
        let mut named = dmb.procs[0].clone();
        named.strings[0] = gone;
        dmb.procs.push(named);
        let named = dmb.procs.len() - 1;
        let locals = crate::composition::append_list(&mut dmb, vec![variable]).unwrap();
        let mut with_local = dmb.procs[0].clone();
        with_local.code_locals_args[1] = locals;
        dmb.procs.push(with_local);
        let with_local = dmb.procs.len() - 1;
        let found = users(&dmb, &invalid, &HashSet::new()).unwrap();
        assert_eq!(found.classes, BTreeSet::from([described, declaring]));
        assert!(found.procedures.contains(&named) && found.procedures.contains(&with_local));
        assert!(!found.procedures.contains(&0));
        // A moved variable record (its old index): the declaring class and the procedure whose locals hold it.
        let mut moved = Invalid::default();
        moved.variables.insert(variable);
        let found = users(&dmb, &moved, &HashSet::new()).unwrap();
        assert_eq!(found.classes, BTreeSet::from([declaring]));
        assert!(found.procedures.contains(&with_local) && !found.procedures.contains(&named));
        // A record no found row writes (a procedure static's, held by no class or procedure) declines, unless its own
        // writer covers it.
        let static_row = dmb.variables.len() as u32;
        dmb.variables.push(Variable { kind: 0, value: 0, name: gone });
        assert!(users(&dmb, &invalid, &HashSet::new()).is_err());
        assert!(users(&dmb, &invalid, &HashSet::from([static_row])).is_ok());
        assert_eq!(uncovered_variable(&users(&dmb, &invalid, &HashSet::new()).err().unwrap()), Some(static_row));
        dmb.variables.pop();
        dmb.world.server_name = gone;
        assert!(users(&dmb, &invalid, &HashSet::new()).is_err());
    }

    /// A moved map initializer: the instances holding its old index hold the new one, once each, an exchange of two
    /// rows included; undone, they hold the old ones again.
    #[test]
    fn instances_follow_a_moved_initializer() {
        let mut dmb = template();
        let template_instance = dmb.instances.first().cloned().unwrap_or(byond_dmb::dmb::Instance { kind: 0, class: 0, initializer: 0 });
        dmb.instances.clear();
        for initializer in [5, 7, 5, 9] {
            dmb.instances.push(byond_dmb::dmb::Instance { initializer, ..template_instance.clone() });
        }
        let mut undo = UndoLog::default();
        let moved = HashMap::from([(5, 7), (7, 5)]);
        assert_eq!(attach_instances(&mut dmb, &mut undo, &moved), 3);
        assert_eq!(dmb.instances.iter().map(|i| i.initializer).collect::<Vec<_>>(), vec![7, 5, 7, 9]);
        let held: Vec<(usize, u32)> = undo
            .0
            .iter()
            .filter_map(|undo| match undo {
                Undo::Instance(index, old) => Some((*index, *old)),
                _ => None,
            })
            .collect();
        assert_eq!(held, vec![(0, 5), (1, 7), (2, 5)]);
        assert!(undo.changed_rows().is_none());
    }

    /// The string index after a removed string's row was filled by the table's last string and the tail cut equals the
    /// index built from the model.
    #[test]
    fn the_string_index_follows_a_string_moved_into_a_hole() {
        let mut dmb = template();
        let first = dmb.strings.len();
        for text in [&b"kept"[..], b"removed", b"moved"] {
            dmb.strings.push(DmString { data: text.to_vec(), long_chunks: 0 });
        }
        let seed = StringIndex::build(&dmb).unwrap().seed(dmb.strings.len());
        dmb.strings[first + 1] = DmString { data: b"moved".to_vec(), long_chunks: 0 };
        dmb.strings.truncate(first + 2);
        let (index, next) = seed.extend(&dmb, first + 2, &[(first + 1) as u32]).unwrap();
        assert!(next.equals_built(&dmb).unwrap());
        assert_eq!(index.lookup(&dmb, b"moved"), Some((first + 1) as u32));
        assert_eq!(index.lookup(&dmb, b"removed"), None);
        assert_eq!(index.lookup(&dmb, b"kept"), Some(first as u32));
    }
}
