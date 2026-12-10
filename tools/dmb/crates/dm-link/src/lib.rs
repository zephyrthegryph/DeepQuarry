//! Independent deterministic table assignment. No DMB writer or global ledger.
use dm_ir::{RelocationError, SymRef, SymbolId, SymbolicCode};
use std::{
    collections::{BTreeMap, BTreeSet, HashMap},
    sync::Arc,
};
mod entry_content;
mod numbering;
pub mod session;
mod sharded;
pub use sharded::ShardedMap;
pub(crate) use sharded::{FxHashMap, FxHashSet};
mod type_path_binding;
mod wire_domains;
pub use entry_content::{EntryContent, SymbolicContent};
pub use type_path_binding::{bind_type_path_words, BoundTypeWords, TypePathAnswers, TypePathPatch};
#[cfg(test)]
mod link_lookup_tests;
pub use wire_domains::{admit_type_path_words, MobBindings, WireDomainError};

/// String slots sharing the native variable-modifier/sentinel word space.
pub fn is_reserved_string_index(index: u32) -> bool {
    (0xffcd..=0xfff1).contains(&index) || index == 0xffff
}

/// Confirmed native holes only; other table policies remain independent.
pub fn is_reserved_table_index(table: Table, index: u32) -> bool {
    match table {
        Table::String => is_reserved_string_index(index),
        Table::Procedure | Table::List => index == 0xffff,
        _ => false,
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, serde::Serialize, serde::Deserialize)]
pub enum Table {
    String,
    Type,
    Procedure,
    Variable,
    /// Actual DMB variable records; separate from the shared footer slot domain.
    VariableRecord,
    Instance,
    List,
    Resource,
}
/// Anonymous executable initialization domains. A map descriptor has its own
/// occurrence identity even when it initializes the same receiver class.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, serde::Serialize, serde::Deserialize)]
pub enum InitializerIdentity {
    Global,
    Class(SymbolId),
    Map { source: u128, descriptor: u32 },
    Modified(SymbolId),
}
/// Proc and verb semantic namespaces remain distinct even when sharing a wire table.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, serde::Serialize, serde::Deserialize)]
pub enum Key {
    ProcedureStatic(dm_ir::ProcedureStaticIdentity),
    String(SymbolId),
    Type(SymbolId),
    Proc {
        owner: SymbolId,
        name: SymbolId,
        occurrence: u32,
    },
    Verb {
        owner: SymbolId,
        name: SymbolId,
        occurrence: u32,
    },
    Variable {
        owner: SymbolId,
        name: SymbolId,
    },
    ArgumentSource {
        owner: SymbolId,
        name: SymbolId,
        verb: bool,
        occurrence: u32,
        argument: u32,
    },
    Initializer(InitializerIdentity),
    BuiltinGlobalVars,
    Instance(SymbolId),
    MapInstance {
        source: u128,
        descriptor: u32,
    },
    DefaultMapInstance {
        kind: u8,
        owner: SymbolId,
    },
    List(u128),
    Resource(u128),
    /// One variable record of a procedure-table row's frame (a procedure's locals then its arguments, a helper's locals
    /// then its formals, an initializer's locals): `procedure` is a content digest of that row's key, `slot` the record's
    /// position in the frame. The link numbers every variable record composition writes (incremental_core.md, lane 11, N1).
    LocalVariable {
        procedure: u128,
        slot: u32,
    },
    /// One list row composition writes for an owner (incremental_core.md, lane 11, N2): `owner` is a content digest of
    /// the owner's key, `slot` which of its lists. A procedure-table row (procedure, helper, initializer) has three: its
    /// code (0), its locals (1) and its arguments (2). A class record has one per list it writes (its verb and procedure
    /// lists, initial values, declarations and builtin overrides), and the world's procedure list and the variable footer
    /// have their own owners (lane 12). List rows are one per use, never interned.
    ListRow {
        owner: u128,
        slot: u32,
    },
}
impl Key {
    pub fn table(self) -> Table {
        match self {
            Self::String(_) => Table::String,
            Self::Type(_) => Table::Type,
            Self::Proc { .. }
            | Self::Verb { .. }
            | Self::ArgumentSource { .. }
            | Self::Initializer(_) => Table::Procedure,
            // Every physical variable record is a row of one table: fields, statics, the builtin `vars` record and frame
            // locals (lane 11, N1). `VariableRecord` keeps its prefix entry for stored layouts and holds no key.
            Self::Variable { .. }
            | Self::ProcedureStatic(_)
            | Self::BuiltinGlobalVars
            | Self::LocalVariable { .. } => Table::Variable,
            Self::Instance(_) | Self::MapInstance { .. } | Self::DefaultMapInstance { .. } => {
                Table::Instance
            }
            Self::List(_) | Self::ListRow { .. } => Table::List,
            Self::Resource(_) => Table::Resource,
        }
    }
}
#[derive(Clone, Debug, PartialEq)]
pub struct Entry {
    pub key: Key,
    pub content: EntryContent,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SlotAlias {
    pub symbol: SymbolId,
    pub owner: SymbolId,
    pub name: SymbolId,
}
#[derive(Clone, Debug, Default)]
pub struct LinkInventory {
    pub shared: Vec<SharedContribution>,
    pub entries: Vec<Entry>,
    /// Exact spellings validate hashed SymbolId identity across all inventories.
    pub spellings: Vec<(SymbolId, Arc<[u8]>)>,
    pub slots: Vec<SlotAlias>,
    /// Pinned engine indexes. Unfilled holes remain reserved, never silently reused.
    pub fixed: Vec<(Key, u32)>,
    /// Full observable order for a table, when supplied. Unordered tables use
    /// canonical structural key order; the linker never guesses BYOND order.
    pub orders: BTreeMap<Table, Vec<Key>>,
    /// Entire retained physical table lengths, including unnamed/duplicate rows.
    /// Their indexes are unavailable for new allocations without fake symbols.
    pub reserved_prefixes: BTreeMap<Table, u32>,
    /// Complete order of fresh keys only, following the retained physical prefix.
    pub append_orders: BTreeMap<Table, Vec<Key>>,
    /// Current authored string side effects awaiting symbolic finalization.
    /// The producer must consume these into a complete String append order;
    /// the numeric linker rejects unexpanded events rather than ignoring them.
    pub string_registration: Option<StringRegistration>,
    /// The build does not define `DEBUG`: procedure words are composed without the `DbgFile`/`DbgLine`
    /// instructions every lowered body carries, so one lowered record serves both kinds of build.
    pub strip_debug_ops: bool,
    /// Where each producer of a base inventory stopped adding rows (`close_section`), in order. The link session takes
    /// each range as its own contributor, so an edit that changes one producer's rows diffs that range alone (doc
    /// `incremental_core.md` section 12, slice a). Rows after the last mark are one more range. Metadata only: the rows
    /// and their order are unchanged, and nothing but the session reads it.
    pub sections: Vec<InventorySection>,
}
/// The end of one producer's rows in a base inventory: positions in `entries`, `spellings` and `slots`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct InventorySection {
    pub name: &'static str,
    pub entries: usize,
    pub spellings: usize,
    pub slots: usize,
}
impl LinkInventory {
    /// Marks the rows added since the previous mark as the producer `name`'s section.
    pub fn close_section(&mut self, name: &'static str) {
        self.sections.push(InventorySection {
            name,
            entries: self.entries.len(),
            spellings: self.spellings.len(),
            slots: self.slots.len(),
        });
    }
    /// Every section as `(name, entries, spellings, slots)` ranges covering all rows in order; rows after the last mark
    /// form the section `rest`. An inventory with no marks is one section, `base`.
    pub fn section_ranges(
        &self,
    ) -> Vec<(&'static str, std::ops::Range<usize>, std::ops::Range<usize>, std::ops::Range<usize>)> {
        let mut ranges = Vec::with_capacity(self.sections.len() + 1);
        let (mut entries, mut spellings, mut slots) = (0, 0, 0);
        for section in &self.sections {
            // Marks only move forward; a mark behind the previous one (rows removed in between) ends an empty range.
            let end = (
                section.entries.clamp(entries, self.entries.len()),
                section.spellings.clamp(spellings, self.spellings.len()),
                section.slots.clamp(slots, self.slots.len()),
            );
            ranges.push((section.name, entries..end.0, spellings..end.1, slots..end.2));
            (entries, spellings, slots) = end;
        }
        if ranges.is_empty()
            || entries < self.entries.len()
            || spellings < self.spellings.len()
            || slots < self.slots.len()
        {
            let name = if ranges.is_empty() { "base" } else { "rest" };
            ranges.push((name, entries..self.entries.len(), spellings..self.spellings.len(), slots..self.slots.len()));
        }
        ranges
    }
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum LinkError {
    InvalidContributionOrder,
    IncompleteStringRegistration,
    SymbolCollision(SymbolId),
    InvalidSymbol(SymbolId),
    MissingSpelling(SymbolId),
    ContentCollision(Key),
    SlotCollision(SymbolId),
    UnknownKey(Key),
    DuplicateFixed(Key),
    FixedIndexCollision(Table, u32),
    DuplicateOrder(Key),
    WrongTable(Key),
    IncompleteOrder(Table),
    OrderConflictsFixed(Key),
    ConflictingOrderModes(Table),
    ReservedIndex(Table, u32),
    IndexOverflow(Table),
    UnknownReference(SymRef),
    MissingSourceFile(u32),
    MissingSourceLine(u32),
    SourceLineOverflow(u32),
    Relocation(RelocationError),
}
mod relocation_binding;
pub use relocation_binding::{BindingAnswers, BoundRelocations, SourceBindingAccess};
mod inventory_contribution;
pub use inventory_contribution::{InventoryContribution, SharedContribution};
mod string_registration;
pub use string_registration::{
    StringRegistration, StringRegistrationEvent, StringRegistrationSource,
};
mod bindings;
mod shared_pool;
pub use bindings::{BindingTables, LinkPath, RetainedBindings};
#[derive(Clone, Debug)]
pub struct LinkTables {
    bindings: BindingTables,
    content: Arc<ShardedMap<Key, EntryContent>>,
    strip_debug_ops: bool,
    /// What changed against the previous tables of the same link session (`None`: a full build).
    delta: Option<Arc<session::LinkDelta>>,
    /// Each class slot's position in the supplied class order (`numbering::slot_ordered`); `None`: every slot is its
    /// position. The `.dmb` write maps slots to positions (`byond_dmb::dmb::ClassOrder`).
    class_order: Option<Arc<[u32]>>,
}
/// Every table, in the order the numbering visits them.
pub const TABLES: [Table; 8] = [
    Table::String,
    Table::Type,
    Table::Procedure,
    Table::Variable,
    Table::VariableRecord,
    Table::Instance,
    Table::List,
    Table::Resource,
];
fn link_lap(lap: &mut std::time::Instant, label: &str) {
    static ENABLED: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    if *ENABLED.get_or_init(|| std::env::var_os("DMB_TIMINGS_DETAIL").is_some_and(|value| value == "1")) {
        dm_profile::detail_note(format_args!("detail {label}: {:.3}s", lap.elapsed().as_secs_f64()));
    }
    *lap = std::time::Instant::now();
}
/// Stable numbering against the previous bindings (`numbering::carry_table`): a table keeps every surviving index,
/// fills the indexes its removed keys leave by moving its highest survivors down (swap-remove), and appends its fresh
/// keys in the current order. Output is then equivalent to, not byte-identical with, a fresh build. A table whose
/// complete order is supplied (`orders`: the class table, whose order `typesof()` observes) is skipped here: the build
/// numbers it by `numbering::slot_ordered` (stable slots, each with its position in the order, mapped at the `.dmb`
/// write). The link session numbers through the same functions.
pub(crate) fn stabilize(
    inventory: &mut LinkInventory,
    present: impl Fn(&Key) -> bool,
    previous: &BindingTables,
) {
    let pinned: FxHashSet<Key> = inventory.fixed.iter().map(|(key, _)| *key).collect();
    let mut by_table: BTreeMap<Table, Vec<(Key, u32)>> = BTreeMap::new();
    for (key, index) in previous.iter() {
        if !pinned.contains(key) {
            by_table.entry(key.table()).or_default().push((*key, *index));
        }
    }
    for (table, rows) in by_table {
        if inventory.orders.contains_key(&table) {
            continue;
        }
        let fixed: Vec<u32> = inventory
            .fixed
            .iter()
            .filter(|(key, _)| key.table() == table)
            .map(|(_, index)| *index)
            .collect();
        let numbering::Carry::Pins { pins, .. } = numbering::carry_table(
            table,
            &rows,
            &present,
            &fixed,
            inventory.reserved_prefixes.get(&table).copied(),
        ) else {
            continue;
        };
        let kept: FxHashSet<Key> = pins.iter().map(|(key, _)| *key).collect();
        if let Some(order) = inventory.append_orders.remove(&table) {
            inventory
                .append_orders
                .insert(table, order.into_iter().filter(|key| !kept.contains(key)).collect());
        }
        inventory.fixed.extend(pins);
    }
}
/// The class order after `extended` appended `added`: an appended class slot is its own position (the extension appends
/// at the table's end, as it did before slots).
fn extended_order(order: Option<&Arc<[u32]>>, added: &[(Key, u32)]) -> Option<Arc<[u32]>> {
    let order = order?;
    let mut positions = order.to_vec();
    for &(key, slot) in added {
        if key.table() == numbering::SLOTTED {
            if positions.len() <= slot as usize {
                positions.extend(positions.len() as u32..=slot);
            }
        }
    }
    Some(positions.into())
}
/// The class order after `renumbered` moved every class slot by `map` (`map[old] = new`): each slot keeps its position.
fn renumbered_order(order: Option<&Arc<[u32]>>, map: &[u32]) -> Option<Arc<[u32]>> {
    let order = order?;
    let mut positions = order.to_vec();
    for (old, &position) in order.iter().enumerate() {
        let new = map.get(old).copied().unwrap_or(old as u32) as usize;
        if let Some(entry) = positions.get_mut(new) {
            *entry = position;
        }
    }
    let identity = positions.iter().enumerate().all(|(slot, position)| slot as u32 == *position);
    (!identity).then(|| positions.into())
}
impl LinkTables {
    #[inline]
    pub fn index(&self, key: Key) -> Option<u32> {
        self.bindings.index(&key)
    }
    /// Every assignment in key order (built on first use). Hot callers use `index` or `iter_assignments`.
    pub fn assignments(&self) -> &BTreeMap<Key, u32> {
        self.bindings.assignments()
    }
    /// Every assignment, in no defined order.
    pub fn iter_assignments(&self) -> impl Iterator<Item = (Key, u32)> + '_ {
        self.bindings.iter().map(|(key, index)| (*key, *index))
    }
    /// The number of keys bound.
    pub fn len(&self) -> usize {
        self.bindings.len()
    }
    pub fn is_empty(&self) -> bool {
        self.bindings.is_empty()
    }
    pub fn content(&self, key: Key) -> Option<&[u8]> {
        self.content.get(&key).map(AsRef::as_ref)
    }
    /// Borrow structural content without materializing canonical byte buffers.
    pub fn content_value(&self, key: Key) -> Option<&EntryContent> {
        self.content.get(&key)
    }
    pub fn binding_tables(&self) -> BindingTables {
        self.bindings.clone()
    }
    /// What changed against the previous tables of the same link session; `None` for tables of a full build.
    pub fn delta(&self) -> Option<&session::LinkDelta> {
        self.delta.as_deref()
    }
    /// Each class slot's position in the class order (`None`: every slot is its position). Indexes of `Key::Type` are
    /// slots; the `.dmb` class table is in position order.
    pub fn class_order(&self) -> Option<&Arc<[u32]>> {
        self.class_order.as_ref()
    }
    /// A class slot's position in the class order (the slot itself when the order is the identity).
    pub fn class_position(&self, slot: u32) -> u32 {
        self.class_order
            .as_ref()
            .and_then(|order| order.get(slot as usize).copied())
            .unwrap_or(slot)
    }
    /// The same tables with the class order a stored generation recorded (`class_order`); restored tables carry none.
    pub fn with_class_order(mut self, order: Option<Arc<[u32]>>) -> Self {
        self.class_order = order;
        self
    }
    /// Variable slot aliases (`slot symbol -> (owner, name)`).
    pub fn slots(&self) -> &BTreeMap<SymbolId, (SymbolId, SymbolId)> {
        self.bindings.slots()
    }
    /// Every string table entry's bytes, in key order, for persisting the tables beside a retained output.
    pub fn string_contents(&self) -> impl Iterator<Item = (SymbolId, &[u8])> {
        let mut strings: Vec<(SymbolId, &[u8])> = self
            .content
            .iter()
            .filter_map(|(key, content)| match key {
                Key::String(id) => Some((*id, content.as_ref())),
                _ => None,
            })
            .collect();
        strings.sort_unstable_by_key(|(id, _)| *id);
        strings.into_iter()
    }
    /// Tables restored from storage: the numbering and the string contents only. A restored table holds no content for any
    /// other key, so `extended` refuses to re-supply one it already numbers (it cannot prove the content equal).
    pub fn from_stored(
        indexes: BTreeMap<Key, u32>,
        slots: BTreeMap<SymbolId, (SymbolId, SymbolId)>,
        strings: impl IntoIterator<Item = (SymbolId, Arc<[u8]>)>,
    ) -> Self {
        let content = strings
            .into_iter()
            .map(|(id, bytes)| (Key::String(id), EntryContent::from(bytes)))
            .collect();
        Self {
            bindings: BindingTables::validated(indexes, slots, None),
            content: Arc::new(content),
            strip_debug_ops: false,
            delta: None,
            class_order: None,
        }
    }
    /// Whether procedure words are composed without their `DbgFile`/`DbgLine` instructions (a build without `DEBUG`).
    pub fn strips_debug_ops(&self) -> bool {
        self.strip_debug_ops
    }
    /// The same tables, composing words with or without the debug instructions (restored tables carry no flag).
    pub fn with_strip_debug_ops(mut self, strip: bool) -> Self {
        self.strip_debug_ops = strip;
        self
    }
    /// Append-only extension for stable incremental numbering
    /// (doc/structural_change_set.md, addendum). Keys already bound keep
    /// their index and must carry identical content; each new key takes
    /// `next(table)` (the caller's current physical table length, skipping
    /// reserved indexes) in the given order. Returns the extended tables and
    /// the new `(key, index)` assignments in order. Never renumbers.
    /// `starts` gives each table's first free physical index.
    pub fn extended(
        &self,
        entries: impl IntoIterator<Item = (Key, EntryContent)>,
        starts: &BTreeMap<Table, u32>,
    ) -> Result<(Self, Vec<(Key, u32)>), LinkError> {
        let mut counters = starts.clone();
        let mut indexes = self.bindings.index_map().clone();
        let mut content = (*self.content).clone();
        let mut added = Vec::new();
        for (key, value) in entries {
            if let Some(existing) = content.get(&key) {
                if existing != &value {
                    return Err(LinkError::ContentCollision(key));
                }
                continue;
            }
            if indexes.contains_key(&key) {
                // Numbered without retained content (restored tables): equality cannot be shown.
                return Err(LinkError::ContentCollision(key));
            }
            let table = key.table();
            let counter = counters
                .get_mut(&table)
                .ok_or(LinkError::UnknownKey(key))?;
            while is_reserved_table_index(table, *counter) {
                *counter = counter.checked_add(1).ok_or(LinkError::IndexOverflow(table))?;
            }
            let index = *counter;
            *counter = counter.checked_add(1).ok_or(LinkError::IndexOverflow(table))?;
            indexes.insert(key, index);
            content.insert(key, value);
            added.push((key, index));
        }
        Ok((
            Self {
                bindings: BindingTables::validated_map(
                    indexes,
                    Arc::clone(self.bindings.slots_owner()),
                    None,
                ),
                content: Arc::new(content),
                strip_debug_ops: self.strip_debug_ops,
                delta: None,
                class_order: extended_order(self.class_order.as_ref(), &added),
            },
            added,
        ))
    }
    /// The same tables with every index of `table` renumbered by `map`
    /// (`map[old] = new`; indexes beyond the map are kept).
    pub fn renumbered(&self, table: Table, map: &[u32]) -> Self {
        let indexes = self
            .bindings
            .iter()
            .map(|(key, &index)| {
                let index = if key.table() == table {
                    map.get(index as usize).copied().unwrap_or(index)
                } else {
                    index
                };
                (*key, index)
            })
            .collect();
        Self {
            bindings: BindingTables::validated_map(
                indexes,
                Arc::clone(self.bindings.slots_owner()),
                None,
            ),
            content: Arc::clone(&self.content),
            strip_debug_ops: self.strip_debug_ops,
            delta: None,
            class_order: if table == numbering::SLOTTED {
                renumbered_order(self.class_order.as_ref(), map)
            } else {
                self.class_order.clone()
            },
        }
    }
    /// The same tables with a new resource table: each key of `renames` (old content -> new content) is bound as the new
    /// key, every resource index is moved by `map` (`map[old] = new`; indexes beyond it are kept) and every resource key
    /// carries the content of its entry in `entries`. The renamed table must bind exactly the keys of `entries`.
    pub fn with_resources(
        &self,
        entries: &[Entry],
        renames: &BTreeMap<u128, u128>,
        map: &[u32],
    ) -> Result<Self, LinkError> {
        let mut indexes = BTreeMap::new();
        for (&key, &index) in self.bindings.assignments() {
            let key = match key {
                Key::Resource(content) => {
                    let index = map.get(index as usize).copied().unwrap_or(index);
                    let key = Key::Resource(renames.get(&content).copied().unwrap_or(content));
                    if indexes.insert(key, index).is_some() {
                        return Err(LinkError::DuplicateFixed(key));
                    }
                    continue;
                }
                key => key,
            };
            indexes.insert(key, index);
        }
        let mut content: ShardedMap<Key, EntryContent> = self
            .content
            .iter()
            .filter(|(key, _)| key.table() != Table::Resource)
            .map(|(key, value)| (*key, value.clone()))
            .collect();
        for entry in entries {
            if entry.key.table() != Table::Resource {
                return Err(LinkError::WrongTable(entry.key));
            }
            if !indexes.contains_key(&entry.key) {
                return Err(LinkError::UnknownKey(entry.key));
            }
            if content.insert(entry.key, entry.content.clone()).is_some() {
                return Err(LinkError::DuplicateOrder(entry.key));
            }
        }
        if let Some(unbound) = indexes
            .keys()
            .find(|key| key.table() == Table::Resource && !content.contains_key(key))
        {
            return Err(LinkError::UnknownKey(*unbound));
        }
        let mut used = BTreeSet::new();
        if let Some((key, index)) = indexes
            .iter()
            .filter(|(key, _)| key.table() == Table::Resource)
            .find(|(_, index)| !used.insert(**index))
        {
            return Err(LinkError::FixedIndexCollision(key.table(), *index));
        }
        Ok(Self {
            bindings: BindingTables::validated(indexes, self.bindings.slots().clone(), None),
            content: Arc::new(content),
            strip_debug_ops: self.strip_debug_ops,
            delta: None,
            class_order: self.class_order.clone(),
        })
    }
    pub fn build(inventory: LinkInventory) -> Result<Self, LinkError> {
        Self::build_with_bindings(inventory, None)
    }
    /// The full build: every key of the inventory numbered, keeping the previous bindings' indexes by the numbering
    /// policy (`stabilize`) when given.
    pub fn build_with_bindings(
        inventory: LinkInventory,
        previous: Option<&BindingTables>,
    ) -> Result<Self, LinkError> {
        if inventory.string_registration.is_some() {
            return Err(LinkError::IncompleteStringRegistration);
        }
        let mut lap = std::time::Instant::now();
        inventory.validate_shared()?;
        // Bulk-build both maps from sorted rows (one sort, linear tree build)
        // instead of one tree insert per row. Any invalid or colliding input
        // falls back to the ordered per-row loop, so errors keep their order.
        link_lap(&mut lap, "link.assign.validate_shared");
        let (_spellings, content) = match bulk_maps(&inventory) {
            Some(maps) => maps,
            None => ordered_maps(&inventory)?,
        };
        link_lap(&mut lap, "link.assign.maps");
        let mut slots = BTreeMap::new();
        for slot in inventory.slot_iter() {
            let tuple = (slot.owner, slot.name);
            if slots
                .insert(slot.symbol, tuple)
                .is_some_and(|previous| previous != tuple)
            {
                return Err(LinkError::SlotCollision(slot.symbol));
            }
            if !content.contains_key(&Key::Variable {
                owner: slot.owner,
                name: slot.name,
            }) {
                return Err(LinkError::UnknownKey(Key::Variable {
                    owner: slot.owner,
                    name: slot.name,
                }));
            }
        }
        link_lap(&mut lap, "link.assign.slots");
        let mut inventory = inventory;
        // A retained link keeps every surviving index and appends new keys; a fresh build
        // (no previous bindings) numbers in source order.
        if let Some(previous) = previous {
            stabilize(&mut inventory, |key| content.contains_key(key), previous);
        }
        link_lap(&mut lap, "link.assign.stabilize");
        let mut indexes: FxHashMap<Key, u32> = FxHashMap::default();
        let mut occupied: BTreeMap<Table, BTreeSet<u32>> = BTreeMap::new();
        let slotted_fixed: Vec<(Key, u32)> =
            inventory.fixed.iter().copied().filter(|(key, _)| key.table() == numbering::SLOTTED).collect();
        let mut class_order = None;
        for (key, index) in inventory.fixed {
            if is_reserved_table_index(key.table(), index) {
                return Err(LinkError::ReservedIndex(key.table(), index));
            }
            if !content.contains_key(&key) {
                return Err(LinkError::UnknownKey(key));
            }
            if indexes.insert(key, index).is_some() {
                return Err(LinkError::DuplicateFixed(key));
            }
            if !occupied.entry(key.table()).or_default().insert(index) {
                return Err(LinkError::FixedIndexCollision(key.table(), index));
            }
        }
        // Partition once in canonical Key order. Each domain retains the exact
        // previous sorted fallback order without scanning all keys eight times.
        let mut domain_keys: BTreeMap<Table, Vec<Key>> = BTreeMap::new();
        for &key in content.keys() {
            domain_keys.entry(key.table()).or_default().push(key);
        }
        for table in TABLES {
            let keys = domain_keys.remove(&table).unwrap_or_default();
            let ordered = inventory.orders.get(&table);
            let append_order = inventory.append_orders.get(&table);
            let prefix = inventory
                .reserved_prefixes
                .get(&table)
                .copied()
                .unwrap_or(0);
            if ordered.is_some() && append_order.is_some() {
                return Err(LinkError::ConflictingOrderModes(table));
            }
            if let Some(order) = ordered {
                let occupied_table = occupied.get(&table);
                let mut assigned = Vec::with_capacity(order.len());
                numbering::number_by_order(
                    table,
                    order,
                    keys.len(),
                    |key| content.contains_key(key),
                    |key| indexes.get(key).copied(),
                    |index| occupied_table.is_some_and(|set| set.contains(&index)),
                    prefix,
                    |key, index| assigned.push((key, index)),
                )?;
                // The class table keeps the previous slots; the order gives each slot its position.
                if let (true, Some(previous)) = (table == numbering::SLOTTED, previous) {
                    let pinned: FxHashSet<Key> = slotted_fixed.iter().map(|(key, _)| *key).collect();
                    let rows: Vec<(Key, u32)> = previous
                        .iter()
                        .filter(|(key, _)| key.table() == table && !pinned.contains(key))
                        .map(|(key, index)| (*key, *index))
                        .collect();
                    let (slots, order) = numbering::slot_ordered(
                        table,
                        &assigned,
                        &rows,
                        &slotted_fixed,
                        |key| content.contains_key(key),
                        inventory.reserved_prefixes.get(&table).copied(),
                    )?;
                    assigned = slots;
                    class_order = order;
                }
                for (key, index) in assigned {
                    indexes.insert(key, index);
                    occupied.entry(table).or_default().insert(index);
                }
            } else {
                let highest = occupied.get(&table).and_then(|set| set.last()).copied();
                let fresh: Vec<_> = keys
                    .into_iter()
                    .filter(|key| !indexes.contains_key(key))
                    .collect();
                let allocation = if let Some(order) = append_order {
                    let mut seen = BTreeSet::new();
                    for key in order {
                        if key.table() != table {
                            return Err(LinkError::WrongTable(*key));
                        }
                        if !content.contains_key(key) {
                            return Err(LinkError::UnknownKey(*key));
                        }
                        if indexes.contains_key(key) {
                            return Err(LinkError::OrderConflictsFixed(*key));
                        }
                        if !seen.insert(*key) {
                            return Err(LinkError::DuplicateOrder(*key));
                        }
                    }
                    if seen.len() != fresh.len() {
                        return Err(LinkError::IncompleteOrder(table));
                    }
                    order.as_slice()
                } else {
                    fresh.as_slice()
                };
                numbering::allocate(table, highest, prefix, allocation.iter().copied(), |key, index| {
                    indexes.insert(key, index);
                })?;
            }
        }
        link_lap(&mut lap, "link.assign.indexes");
        let content: ShardedMap<Key, EntryContent> = content.into_iter().collect();
        link_lap(&mut lap, "link.assign.content_shards");
        Ok(Self {
            bindings: BindingTables::validated_map(
                indexes.into_iter().collect(),
                Arc::new(slots),
                previous,
            ),
            content: Arc::new(content),
            strip_debug_ops: inventory.strip_debug_ops,
            delta: None,
            class_order,
        })
    }
    pub fn link(
        &self,
        code: &SymbolicCode,
        source: &SourceBindings,
    ) -> Result<ProcedureImage, LinkError> {
        self.link_from(code, source)
    }
    /// Borrow current source answers through the common ordered relocation binder.
    pub fn link_from(
        &self,
        code: &SymbolicCode,
        source: &(impl SourceBindingAccess + ?Sized),
    ) -> Result<ProcedureImage, LinkError> {
        self.bind_relocations_from(code, source)?.encode()
    }
}
type SpellingMap = BTreeMap<SymbolId, Arc<[u8]>>;
type ContentMap = BTreeMap<Key, EntryContent>;
fn bulk_maps(inventory: &LinkInventory) -> Option<(SpellingMap, ContentMap)> {
    let mut spellings: Vec<(SymbolId, Arc<[u8]>)> = inventory
        .spelling_iter()
        .map(|(id, bytes)| (id, Arc::clone(bytes)))
        .collect();
    spellings.sort_by_key(|(id, _)| *id);
    for pair in spellings.windows(2) {
        if pair[0].0 == pair[1].0 && pair[0].1 != pair[1].1 {
            return None;
        }
    }
    if spellings.iter().any(|(id, bytes)| SymbolId::of_bytes(bytes) != *id) {
        return None;
    }
    // Equal duplicates: later rows win, as the per-row inserts did
    // (`BTreeMap::from_iter` keeps the last of equal keys).
    let spellings: SpellingMap = spellings.into_iter().collect();
    let mut entries: Vec<(Key, EntryContent)> = inventory
        .entry_iter()
        .map(|entry| (entry.key, entry.content))
        .collect();
    entries.sort_by_key(|(key, _)| *key);
    for pair in entries.windows(2) {
        if pair[0].0 == pair[1].0 && pair[0].1 != pair[1].1 {
            return None;
        }
    }
    if entries
        .iter()
        .any(|(key, _)| symbols(*key).any(|symbol| !spellings.contains_key(&symbol)))
    {
        return None;
    }
    Some((spellings, entries.into_iter().collect()))
}
fn ordered_maps(inventory: &LinkInventory) -> Result<(SpellingMap, ContentMap), LinkError> {
    let mut spellings = BTreeMap::new();
    for (id, bytes) in inventory.spelling_iter() {
        if SymbolId::of_bytes(&bytes) != id {
            return Err(LinkError::InvalidSymbol(id));
        }
        if spellings
            .insert(id, Arc::clone(bytes))
            .is_some_and(|previous| previous != *bytes)
        {
            return Err(LinkError::SymbolCollision(id));
        }
    }
    let mut content = BTreeMap::new();
    for entry in inventory.entry_iter() {
        for symbol in symbols(entry.key) {
            if !spellings.contains_key(&symbol) {
                return Err(LinkError::MissingSpelling(symbol));
            }
        }
        if content
            .get(&entry.key)
            .is_some_and(|previous| previous != &entry.content)
        {
            return Err(LinkError::ContentCollision(entry.key));
        }
        content.insert(entry.key, entry.content);
    }
    Ok((spellings, content))
}
fn symbols(key: Key) -> impl Iterator<Item = SymbolId> {
    let values = match key {
        Key::ProcedureStatic(identity) => [
            Some(identity.procedure.owner),
            Some(identity.procedure.name),
            Some(identity.name),
        ],
        Key::Initializer(InitializerIdentity::Class(owner))
        | Key::DefaultMapInstance { owner, .. } => [Some(owner), None, None],
        Key::Initializer(InitializerIdentity::Modified(alias)) => [Some(alias), None, None],
        Key::String(id) | Key::Type(id) | Key::Instance(id) => [Some(id), None, None],
        Key::Proc { owner, name, .. }
        | Key::Verb { owner, name, .. }
        | Key::ArgumentSource { owner, name, .. }
        | Key::Variable { owner, name } => [Some(owner), Some(name), None],
        _ => [None; 3],
    };
    values.into_iter().flatten()
}
fn reference_key(
    reference: SymRef,
    slots: &BTreeMap<SymbolId, (SymbolId, SymbolId)>,
) -> Option<Key> {
    Some(match reference {
        SymRef::ProcedureStatic(identity) => Key::ProcedureStatic(identity),
        SymRef::String(id) => Key::String(id),
        SymRef::Type(id) => Key::Type(id),
        SymRef::Proc {
            owner,
            name,
            occurrence,
        } => Key::Proc {
            owner,
            name,
            occurrence,
        },
        SymRef::Verb {
            owner,
            name,
            occurrence,
        } => Key::Verb {
            owner,
            name,
            occurrence,
        },
        SymRef::ArgumentSource {
            owner,
            name,
            verb,
            occurrence,
            argument,
        } => Key::ArgumentSource {
            owner,
            name,
            verb,
            occurrence,
            argument,
        },
        SymRef::Var { owner, name } => Key::Variable { owner, name },
        SymRef::VariableSlot(symbol) => {
            let &(owner, name) = slots.get(&symbol)?;
            Key::Variable { owner, name }
        }
        SymRef::BuiltinGlobalVars => Key::BuiltinGlobalVars,
        SymRef::Instance(id) => Key::Instance(id),
        SymRef::ConstantList(id) => Key::List(id),
        SymRef::Resource(id) => Key::Resource(id),
        SymRef::SourceFile(_) | SymRef::SourceLine(_) | SymRef::LineDelta(_) => return None,
    })
}
#[derive(Clone, Debug, Default)]
pub struct SourceBindings {
    pub first_line: u32,
    pub files: BTreeMap<u32, SymbolId>,
    pub lines: BTreeMap<u32, u32>,
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ProcedureImage {
    pub words: Arc<Vec<u32>>,
}

impl ProcedureImage {
    /// Move the linked allocation when uniquely owned. A retained borrowed
    /// snapshot gets an exact independent copy and remains unchanged.
    pub fn into_words(self) -> Vec<u32> {
        Arc::try_unwrap(self.words).unwrap_or_else(|shared| shared.as_ref().clone())
    }
}

/// Initializer dependencies/registration order are supplied by semantic lowering,
/// separately from code words. This linker validates identities; it does not
/// infer constructor order or lower initializer expressions.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct InitializerReferences {
    pub reads: Vec<Key>,
    pub writes: Vec<Key>,
    pub registrations: Vec<Key>,
}
impl LinkTables {
    pub fn validate_initializer(&self, sidecar: &InitializerReferences) -> Result<(), LinkError> {
        for key in sidecar
            .reads
            .iter()
            .chain(&sidecar.writes)
            .chain(&sidecar.registrations)
        {
            if self.index(*key).is_none() {
                return Err(LinkError::UnknownKey(*key));
            }
        }
        Ok(())
    }
}

/// Positions in DMB.proc_references are an 8-bit argument-source ABI domain,
/// distinct from the helper's canonical procedure table index.
#[derive(Clone, Debug)]
pub struct ArgumentSourceReferences {
    references: BTreeMap<Key, u8>,
}
impl ArgumentSourceReferences {
    pub fn assign(
        tables: &LinkTables,
        retained_count: usize,
        order: &[Key],
    ) -> Result<Self, LinkError> {
        let mut references = BTreeMap::new();
        for (ordinal, &key) in order.iter().enumerate() {
            if !matches!(key, Key::ArgumentSource { .. }) {
                return Err(LinkError::WrongTable(key));
            }
            if tables.index(key).is_none() {
                return Err(LinkError::UnknownKey(key));
            }
            let position = retained_count
                .checked_add(ordinal)
                .and_then(|value| u8::try_from(value).ok())
                .ok_or(LinkError::IndexOverflow(Table::Procedure))?;
            if references.insert(key, position).is_some() {
                return Err(LinkError::DuplicateOrder(key));
            }
        }
        let expected = tables
            .assignments()
            .keys()
            .filter(|key| matches!(key, Key::ArgumentSource { .. }))
            .count();
        if expected != references.len() {
            return Err(LinkError::IncompleteOrder(Table::Procedure));
        }
        Ok(Self { references })
    }
    pub fn index(&self, key: Key) -> Option<u8> {
        self.references.get(&key).copied()
    }
    /// No references: for appended procedures that have no helpers.
    pub fn none() -> Self {
        Self {
            references: BTreeMap::new(),
        }
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn renamed_resources_take_the_fresh_order_of_the_new_key_set() {
        use super::*;
        let entry = |content: u128| Entry {
            key: Key::Resource(content),
            content: Arc::<[u8]>::from(content.to_le_bytes().as_slice()).into(),
        };
        let build = |contents: &[u128]| {
            let mut inventory = LinkInventory::default();
            inventory.entries.extend(contents.iter().copied().map(entry));
            inventory.entries.push(Entry { key: Key::String(SymbolId::of("s")), content: Arc::<[u8]>::from(b"s".as_slice()).into() });
            inventory.spellings.push((SymbolId::of("s"), Arc::from(b"s".as_slice())));
            LinkTables::build(inventory).unwrap()
        };
        let old = build(&[10, 20, 30, 40]);
        // 20 becomes 35: it moves past 30, which moves down by one.
        let renames = BTreeMap::from([(20u128, 35u128)]);
        let map = [0, 2, 1, 3];
        let renamed = old.with_resources(&[entry(10), entry(30), entry(35), entry(40)], &renames, &map).unwrap();
        let fresh = build(&[10, 30, 35, 40]);
        for content in [10, 30, 35, 40] {
            assert_eq!(renamed.index(Key::Resource(content)), fresh.index(Key::Resource(content)), "{content}");
            assert_eq!(renamed.content(Key::Resource(content)), fresh.content(Key::Resource(content)));
        }
        assert_eq!(renamed.index(Key::Resource(20)), None);
        assert_eq!(renamed.index(Key::String(SymbolId::of("s"))), old.index(Key::String(SymbolId::of("s"))));
        // Entries must cover exactly the renamed key set, and a map that is not injective is refused.
        assert!(old.with_resources(&[entry(10), entry(30), entry(35)], &renames, &map).is_err());
        assert!(old.with_resources(&[entry(10), entry(20), entry(30), entry(40)], &renames, &map).is_err());
        assert!(old.with_resources(&[entry(10), entry(30), entry(35), entry(40)], &renames, &[0, 1, 1, 3]).is_err());
        // Two old keys renamed onto one (a merge) is refused.
        let merge = BTreeMap::from([(20u128, 30u128)]);
        assert!(old.with_resources(&[entry(10), entry(30), entry(40)], &merge, &[0, 1, 1, 2]).is_err());
    }
    #[test]
    fn list_allocation_skips_nullable_slot_without_changing_other_domains() {
        let mut inventory = LinkInventory::default();
        let keys = [Key::List(1), Key::List(2), Key::List(3)];
        for key in keys {
            inventory.entries.push(Entry {
                key,
                content: Arc::<[u8]>::from([]).into(),
            });
        }
        inventory.reserved_prefixes.insert(Table::List, 0xfffe);
        inventory.append_orders.insert(Table::List, keys.to_vec());
        let tables = LinkTables::build(inventory.clone()).unwrap();
        assert_eq!(
            keys.map(|key| tables.index(key).unwrap()),
            [0xfffe, 0x10000, 0x10001]
        );
        inventory.fixed.push((keys[0], 0xffff));
        assert_eq!(
            LinkTables::build(inventory).unwrap_err(),
            LinkError::ReservedIndex(Table::List, 0xffff)
        );
        assert!(!is_reserved_table_index(Table::Variable, 0xffff));
        assert!(!is_reserved_table_index(Table::Resource, 0xffff));
    }
    #[test]
    fn initialization_domains_do_not_alias_callable_or_map_occurrences() {
        use super::*;
        let owner = SymbolId::of("/obj/a");
        let keys = [
            Key::Initializer(InitializerIdentity::Global),
            Key::Initializer(InitializerIdentity::Class(owner)),
            Key::Initializer(InitializerIdentity::Map {
                source: 1,
                descriptor: 0,
            }),
            Key::Initializer(InitializerIdentity::Map {
                source: 1,
                descriptor: 1,
            }),
            Key::Initializer(InitializerIdentity::Map {
                source: 2,
                descriptor: 0,
            }),
            Key::Proc {
                owner,
                name: SymbolId::of("Initialize"),
                occurrence: 0,
            },
        ];
        assert_eq!(keys.into_iter().collect::<BTreeSet<_>>().len(), 6);
        assert!(keys.into_iter().all(|key| key.table() == Table::Procedure));
    }
    use super::*;
    use dm_ir::{Relocation, RelocationEncoding};
    #[test]
    fn section_ranges_cover_every_row_in_order() {
        let mut inventory = sample_inventory();
        assert_eq!(
            inventory.section_ranges(),
            vec![("base", 0..inventory.entries.len(), 0..inventory.spellings.len(), 0..inventory.slots.len())]
        );
        let (entries, spellings, slots) = (inventory.entries.len(), inventory.spellings.len(), inventory.slots.len());
        inventory.close_section("first");
        inventory.close_section("empty");
        inventory.entries.push(Entry {
            key: Key::String(SymbolId::of("later")),
            content: Arc::<[u8]>::from(&b"later"[..]).into(),
        });
        let ranges = inventory.section_ranges();
        assert_eq!(ranges.len(), 3);
        assert_eq!(ranges[0], ("first", 0..entries, 0..spellings, 0..slots));
        assert_eq!(ranges[1], ("empty", entries..entries, spellings..spellings, slots..slots));
        assert_eq!(ranges[2], ("rest", entries..entries + 1, spellings..spellings, slots..slots));
        // A mark left behind by rows removed later ends an empty range; the ranges still cover every row once.
        inventory.close_section("last");
        inventory.entries.truncate(1);
        let ranges = inventory.section_ranges();
        assert_eq!(ranges.iter().map(|(_, entries, ..)| entries.len()).sum::<usize>(), 1);
        assert_eq!(ranges.last().unwrap().0, "last");
    }
    fn sample_inventory() -> LinkInventory {
        let names = ["/datum/a", "read", "vars", "text", "/datum/a/modified"];
        let owner = SymbolId::of(names[0]);
        let name = SymbolId::of(names[1]);
        LinkInventory {
            spellings: names
                .iter()
                .map(|s| (SymbolId::of(s), Arc::from(s.as_bytes())))
                .collect(),
            entries: vec![
                Key::String(SymbolId::of("text")),
                Key::Type(owner),
                Key::Proc {
                    owner,
                    name,
                    occurrence: 0,
                },
                Key::Verb {
                    owner,
                    name,
                    occurrence: 0,
                },
                Key::Variable {
                    owner,
                    name: SymbolId::of("vars"),
                },
                Key::BuiltinGlobalVars,
                Key::Instance(SymbolId::of(names[4])),
            ]
            .into_iter()
            .map(|key| Entry {
                key,
                content: Arc::<[u8]>::from([]).into(),
            })
            .collect(),
            ..Default::default()
        }
    }
    #[test]
    fn independent_inventory_orders_produce_identical_tables() {
        let inventory = sample_inventory();
        let a = LinkTables::build(inventory.clone()).unwrap();
        let mut reversed = inventory;
        reversed.entries.reverse();
        reversed.spellings.reverse();
        let b = LinkTables::build(reversed).unwrap();
        assert_eq!(a.assignments(), b.assignments());
        let owner = SymbolId::of("/datum/a");
        let name = SymbolId::of("read");
        assert_ne!(
            a.index(Key::Proc {
                owner,
                name,
                occurrence: 0
            }),
            a.index(Key::Verb {
                owner,
                name,
                occurrence: 0
            })
        );
        assert_eq!(
            Key::BuiltinGlobalVars.table(),
            Key::Variable {
                owner,
                name: SymbolId::of("vars")
            }
            .table()
        );
    }

    #[test]
    fn string_allocation_skips_modifier_and_absent_slots_in_both_order_modes() {
        let count = 65540usize;
        let mut inventory = LinkInventory::default();
        let mut order = Vec::new();
        for ordinal in 0..count {
            let text = format!("field_{ordinal}");
            let id = SymbolId::of(&text);
            let bytes: Arc<[u8]> = Arc::from(text.as_bytes());
            inventory.spellings.push((id, Arc::clone(&bytes)));
            inventory.entries.push(Entry {
                key: Key::String(id),
                content: bytes.into(),
            });
            order.push(Key::String(id));
        }
        for explicit in [false, true] {
            let mut input = inventory.clone();
            if explicit {
                input.orders.insert(Table::String, order.clone());
            } else {
                input.append_orders.insert(Table::String, order.clone());
            }
            let tables = LinkTables::build(input).unwrap();
            let mut next = 0u32;
            for key in &order {
                while is_reserved_string_index(next) {
                    next += 1;
                }
                assert_eq!(tables.index(*key), Some(next));
                assert!(!is_reserved_string_index(next));
                next += 1;
            }
            assert!(next > 0x10000);
        }
        let mut invalid = LinkInventory::default();
        let entry = inventory.entries[0].clone();
        invalid.spellings.push(inventory.spellings[0].clone());
        invalid.fixed.push((entry.key, 0xffe9));
        invalid.entries.push(entry);
        assert_eq!(
            LinkTables::build(invalid).unwrap_err(),
            LinkError::ReservedIndex(Table::String, 0xffe9)
        );
    }

    #[test]
    fn procedure_allocation_skips_native_absent_slot_in_both_order_modes() {
        let owner = SymbolId::of("/datum/owner");
        let name = SymbolId::of("repeated");
        let mut inventory = LinkInventory {
            spellings: vec![
                (owner, Arc::from(b"/datum/owner".as_slice())),
                (name, Arc::from(b"repeated".as_slice())),
            ],
            ..Default::default()
        };
        let mut order = Vec::new();
        for occurrence in 0..65536 {
            let key = Key::Proc {
                owner,
                name,
                occurrence,
            };
            inventory.entries.push(Entry {
                key,
                content: Arc::<[u8]>::from([]).into(),
            });
            order.push(key);
        }
        for explicit in [false, true] {
            let mut input = inventory.clone();
            if explicit {
                input.orders.insert(Table::Procedure, order.clone());
            } else {
                input.append_orders.insert(Table::Procedure, order.clone());
            }
            let tables = LinkTables::build(input).unwrap();
            for (ordinal, key) in order.iter().enumerate() {
                let expected = ordinal as u32 + u32::from(ordinal >= 0xffff);
                assert_eq!(tables.index(*key), Some(expected));
                assert!(!is_reserved_table_index(Table::Procedure, expected));
            }
            assert_eq!(tables.index(order[65535]), Some(0x10000));
        }
        let mut invalid = LinkInventory {
            spellings: inventory.spellings.clone(),
            ..Default::default()
        };
        invalid.entries.push(inventory.entries[0].clone());
        invalid.fixed.push((order[0], 0xffff));
        assert_eq!(
            LinkTables::build(invalid).unwrap_err(),
            LinkError::ReservedIndex(Table::Procedure, 0xffff)
        );
        assert!(!is_reserved_table_index(Table::Resource, 0xffff));
        assert!(!is_reserved_table_index(Table::Variable, 0xffff));
    }

    #[test]
    fn retained_prefixes_reserve_unnamed_rows_and_append_order_is_complete() {
        let mut inventory = sample_inventory();
        let fresh = Key::String(SymbolId::of("text"));
        inventory.reserved_prefixes.insert(Table::String, 7);
        inventory.append_orders.insert(Table::String, vec![fresh]);
        let linked = LinkTables::build(inventory.clone()).unwrap();
        assert_eq!(linked.index(fresh), Some(7));
        inventory.append_orders.insert(Table::String, vec![]);
        assert_eq!(
            LinkTables::build(inventory).unwrap_err(),
            LinkError::IncompleteOrder(Table::String)
        );
    }

    #[test]
    fn builtin_and_field_records_share_one_variable_table() {
        // Every physical variable record is a row of `Table::Variable` (lane 11, N1): a field record is numbered after
        // the highest record already held, here the pinned builtin `vars` record, never onto it.
        let mut inventory = sample_inventory();
        inventory.fixed.push((Key::BuiltinGlobalVars, 120));
        let linked = LinkTables::build(inventory).unwrap();
        assert_eq!(linked.index(Key::BuiltinGlobalVars), Some(120));
        assert_eq!(
            linked.index(Key::Variable {
                owner: SymbolId::of("/datum/a"),
                name: SymbolId::of("vars")
            }),
            Some(121)
        );
    }
    #[test]
    fn explicit_orders_and_fixed_bindings_are_constraints() {
        let mut inventory = sample_inventory();
        let key = Key::Type(SymbolId::of("/datum/a"));
        inventory.fixed.push((key, 12));
        let a = LinkTables::build(inventory.clone()).unwrap();
        assert_eq!(a.index(key), Some(12));
        inventory.orders.insert(Table::Type, vec![key]);
        assert_eq!(
            LinkTables::build(inventory).unwrap_err(),
            LinkError::OrderConflictsFixed(key)
        );
        let mut inventory = sample_inventory();
        inventory.orders.insert(Table::Procedure, vec![]);
        assert_eq!(
            LinkTables::build(inventory).unwrap_err(),
            LinkError::IncompleteOrder(Table::Procedure)
        );
    }
    #[test]
    fn exact_slot_aliases_reject_hash_collision_and_unknown_refs() {
        let mut inventory = sample_inventory();
        let owner = SymbolId::of("/datum/a");
        let name = SymbolId::of("vars");
        let symbol = SymbolId::of("slot");
        inventory.slots = vec![
            SlotAlias {
                symbol,
                owner,
                name,
            },
            SlotAlias {
                symbol,
                owner,
                name: SymbolId::of("read"),
            },
        ];
        assert_eq!(
            LinkTables::build(inventory).unwrap_err(),
            LinkError::SlotCollision(symbol)
        );
        let tables = LinkTables::build(sample_inventory()).unwrap();
        let reference = SymRef::VariableSlot(symbol);
        let code = SymbolicCode::new(
            vec![0],
            vec![Relocation {
                offset: 0,
                reference,
                encoding: RelocationEncoding::Direct,
            }],
        )
        .unwrap();
        assert_eq!(
            tables.link(&code, &SourceBindings::default()).unwrap_err(),
            LinkError::UnknownReference(reference)
        );
    }
    #[test]
    fn packed_direct_and_source_operands_are_immutable() {
        let mut inventory = sample_inventory();
        let key = Key::Type(SymbolId::of("/datum/a"));
        inventory.fixed.push((key, 0x123456));
        let tables = LinkTables::build(inventory.clone()).unwrap();
        let code = SymbolicCode::new(
            vec![42, 0, 0, 0, 0],
            vec![
                Relocation {
                    offset: 1,
                    reference: SymRef::Type(SymbolId::of("/datum/a")),
                    encoding: RelocationEncoding::Direct,
                },
                Relocation {
                    offset: 2,
                    reference: SymRef::Type(SymbolId::of("/datum/a")),
                    encoding: RelocationEncoding::PackedValue24 { tag: 6 },
                },
                Relocation {
                    offset: 4,
                    reference: SymRef::LineDelta(4),
                    encoding: RelocationEncoding::Direct,
                },
            ],
        )
        .unwrap();
        let image = tables
            .link(
                &code,
                &SourceBindings {
                    first_line: 20,
                    ..Default::default()
                },
            )
            .unwrap();
        assert_eq!(&*image.words, &[42, 0x123456, 0x1206, 0x3456, 24]);
        assert_eq!(code.words().as_ref(), &[42, 0, 0, 0, 0]);
        inventory.fixed = vec![(key, 0x1000000)];
        let oversized = LinkTables::build(inventory).unwrap();
        assert_eq!(
            oversized
                .link(&code, &SourceBindings::default())
                .unwrap_err(),
            LinkError::Relocation(RelocationError::PackedValueOverflow {
                offset: 2,
                value: 0x1000000
            })
        );
        assert_eq!(code.words().as_ref(), &[42, 0, 0, 0, 0]);
    }
}

#[cfg(test)]
mod image_ownership_tests {
    use super::*;
    #[test]
    fn unique_linked_words_transfer_the_existing_allocation() {
        let words = vec![1, 2, 3, 4];
        let pointer = words.as_ptr();
        let image = ProcedureImage {
            words: Arc::new(words),
        };
        let transferred = image.into_words();
        assert_eq!(transferred.as_ptr(), pointer);
        assert_eq!(transferred, [1, 2, 3, 4]);
    }
    #[test]
    fn retained_snapshot_stays_unchanged_when_words_are_consumed() {
        let image = ProcedureImage {
            words: Arc::new(vec![4, 5, 6]),
        };
        let snapshot = image.clone();
        let mut transferred = image.into_words();
        assert_ne!(transferred.as_ptr(), snapshot.words.as_ptr());
        transferred[0] = 99;
        assert_eq!(snapshot.words.as_slice(), &[4, 5, 6]);
    }
}
