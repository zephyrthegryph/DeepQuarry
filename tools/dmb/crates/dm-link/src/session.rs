//! The link session: link tables as retained state that a request updates by the delta of its contributors
//! (doc `incremental_core.md`, "Incremental link and composition", section 3).
//!
//! Each request still names every contributor (a procedure unit with its helpers, an initializer, the base
//! inventory). A contributor whose source is the same as last time (`ContributorSource::same_as`: the same
//! immutable artifact and debug paths) is clean and costs one comparison. A dirty contributor's rows are diffed
//! against the rows it added last time; only the difference touches the session. Keys are reference counted
//! across contributors (a string is contributed by many units): a key whose count reaches zero is removed, a key
//! never numbered before is fresh. Numbering uses the one policy of `numbering.rs`, which the full build with the
//! previous bindings (`stabilize`) also uses, so `DMB_LINK_VERIFY=1` can compare the two exactly.
//!
//! Every map is a `ShardedMap`, so the state before a request is a cheap clone: rolling a request back (an error,
//! or a request that does not publish) restores that clone. A delta that cannot be numbered from what changed (a
//! declaration-ordered table that must renumber while it has survivors) declines to `rebuild`, the same apply over
//! every contributor, which costs what the full build costs and keeps the previous indexes by the same policy.
use super::numbering::{allocate, carry_table, number_by_order, Carry};
use super::*;
use std::any::Any;

/// Who adds a set of rows. A unit (with its argument-source helpers) and an initializer are keyed by their own link
/// key; the base inventory sections by number.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, serde::Serialize, serde::Deserialize)]
pub enum ContributorId {
    Base(u32),
    Keyed(Key),
}

/// The rows one contributor adds, reproducible from the source itself (a removed or changed contributor's old
/// rows are read back from its previous source).
pub trait ContributorSource: Send + Sync {
    /// Append this contributor's entries, spellings and slot aliases, in replay order.
    fn rows(&self, rows: &mut LinkInventory);
    /// Whether this source adds exactly the rows `previous` added. Must be cheap: called for every contributor.
    fn same_as(&self, previous: &dyn ContributorSource) -> bool;
    fn as_any(&self) -> &dyn Any;
    /// The rows as slices, when the source holds them that way (a base inventory section): a changed source is then
    /// diffed against its previous one past the rows both hold at the same place at either end, which are neither
    /// copied nor hashed. `None` (the default): the rows are read through `rows`.
    fn row_slices(&self) -> Option<RowSlices<'_>> {
        None
    }
    /// A digest of exactly the rows this source adds (equal digests: equal rows), when the source can state one without
    /// walking its rows. A restored session's contributor (`StoredSource`) is clean for a current source of the same
    /// digest, without either side's rows being read. `None` (the default): such a contributor is diffed by its rows.
    fn stored_digest(&self) -> Option<u128> {
        None
    }
}

/// A source's rows held as slices (`ContributorSource::row_slices`).
#[derive(Clone, Copy)]
pub struct RowSlices<'a> {
    pub entries: &'a [Entry],
    pub spellings: &'a [(SymbolId, Arc<[u8]>)],
    pub slots: &'a [SlotAlias],
}

#[derive(Clone)]
pub struct Contributor {
    pub id: ContributorId,
    pub source: Arc<dyn ContributorSource>,
}

/// Everything a request hands to the session: its contributors in replay order and the base parameters.
pub struct SessionInput {
    pub contributors: Vec<Contributor>,
    pub fixed: Vec<(Key, u32)>,
    pub orders: BTreeMap<Table, Vec<Key>>,
    /// Keys that lead a table's fresh order, the rest following in replay order: the procedure declaration roster
    /// (`Table::Procedure`, which must list every non-pinned method) and the source string registrations
    /// (`Table::String`). Other tables number fresh keys in canonical key order.
    pub lead_orders: BTreeMap<Table, Vec<Key>>,
    pub reserved_prefixes: BTreeMap<Table, u32>,
    pub strip_debug_ops: bool,
    /// Threads a session holding no rows may use to add every contributor's rows (`add_rows_bulk`); 1 adds them in turn.
    pub workers: usize,
}
impl SessionInput {
    /// The complete inventory these contributors add, in replay order: what the full build links.
    pub fn full_inventory(&self) -> LinkInventory {
        let mut inventory = LinkInventory::default();
        for contributor in &self.contributors {
            contributor.source.rows(&mut inventory);
        }
        inventory.fixed = self.fixed.clone();
        inventory.orders = self.orders.clone();
        inventory.reserved_prefixes = self.reserved_prefixes.clone();
        inventory.strip_debug_ops = self.strip_debug_ops;
        inventory
    }
}

/// What a request changed: the product handed to images and composition.
#[derive(Clone, Debug, Default)]
pub struct LinkDelta {
    /// The session was rebuilt from every contributor: treat everything as changed.
    pub full: bool,
    pub added: Vec<(Key, u32)>,
    pub removed: Vec<(Key, u32)>,
    pub moved: Vec<(Key, u32, u32)>,
    pub content_changed: Vec<Key>,
    pub dirty: Vec<ContributorId>,
    pub removed_contributors: Vec<ContributorId>,
    pub slots_changed: bool,
    /// The class order gave some class slot another position than the previous tables did (`LinkTables::class_order`).
    /// No index moved for it: only the `.dmb` class table's order (and what is ordered by it) changes.
    pub class_order_changed: bool,
    pub tables_touched: [bool; 8],
    /// Contributors seen clean (diagnostics).
    pub clean: usize,
    /// Why a delta declined to a rebuild, when it did.
    pub declined: Option<String>,
    /// The bindings this delta is relative to (the session's previous bindings), when it had any.
    pub previous: Option<BindingTables>,
    /// The old indexes of moved and removed keys, built on first use (`invalidates`).
    invalidated: std::sync::OnceLock<FxHashSet<u32>>,
}
impl LinkDelta {
    /// No key gained, lost or changed its index, and no slot alias changed: the previous bindings still hold.
    pub fn same_bindings(&self) -> bool {
        !self.full
            && self.added.is_empty()
            && self.removed.is_empty()
            && self.moved.is_empty()
            && !self.slots_changed
    }
    /// Whether an image bound against `bindings` can be carried through this delta: `bindings` are the ones this delta
    /// is relative to, and no slot alias changed (a reference's key depends on the slots).
    pub fn relative_to(&self, bindings: &BindingTables) -> bool {
        !self.slots_changed && self.previous.as_ref().is_some_and(|previous| previous.same_owner(bindings))
    }
    /// Whether relocation answers bound against the previous bindings may differ under this delta's: one of them is the old
    /// index of a moved or removed key. Answers do not say which table an index is in, so any table's counts (a
    /// conservative superset: a false hit only rebinds). A key that was added cannot be in a previous successful answer.
    pub fn invalidates(&self, answers: &[u32]) -> bool {
        if self.moved.is_empty() && self.removed.is_empty() {
            return false;
        }
        let invalidated = self.invalidated.get_or_init(|| {
            self.moved
                .iter()
                .map(|(_, old, _)| *old)
                .chain(self.removed.iter().map(|(_, index)| *index))
                .collect()
        });
        answers.iter().any(|answer| invalidated.contains(answer))
    }
}

/// Why `apply` did not produce tables.
#[derive(Debug)]
pub enum Decline {
    /// The delta cannot be numbered from what changed; `rebuild` can.
    NeedsRebuild(String),
    /// The inputs are invalid. The caller runs the full build, whose error (and error order) is the cold one.
    Error(LinkError),
}
impl From<LinkError> for Decline {
    fn from(error: LinkError) -> Self {
        Self::Error(error)
    }
}

fn is_method(key: Key) -> bool {
    matches!(key, Key::Proc { .. } | Key::Verb { .. })
}
fn table_slot(table: Table) -> usize {
    TABLES.iter().position(|candidate| *candidate == table).expect("every table is listed")
}

#[derive(Clone, Default)]
struct Params {
    fixed: Arc<Vec<(Key, u32)>>,
    fixed_by_table: [Arc<Vec<(Key, u32)>>; 8],
    orders: Arc<BTreeMap<Table, Vec<Key>>>,
    lead_orders: Arc<BTreeMap<Table, Vec<Key>>>,
    reserved_prefixes: BTreeMap<Table, u32>,
}

#[derive(Clone, Default)]
pub struct LinkSession {
    indexes: ShardedMap<Key, u32>,
    content: ShardedMap<Key, EntryContent>,
    refs: ShardedMap<Key, u32>,
    spellings: ShardedMap<SymbolId, (Arc<[u8]>, u32)>,
    /// How many entry rows name each symbol (a spelling may not leave while one does).
    symbol_uses: ShardedMap<SymbolId, u32>,
    slots: ShardedMap<SymbolId, ((SymbolId, SymbolId), u32)>,
    /// How many slot alias rows target each variable (the variable may not leave while one does).
    slot_targets: ShardedMap<(SymbolId, SymbolId), u32>,
    slots_view: Arc<BTreeMap<SymbolId, (SymbolId, SymbolId)>>,
    /// Each table's complete assignment (pins included).
    tables: [Arc<Vec<(Key, u32)>>; 8],
    /// Present method keys (`Proc`/`Verb`), for the declaration roster check.
    methods: usize,
    params: Params,
    contributors: ShardedMap<ContributorId, Arc<dyn ContributorSource>>,
    /// The last applied request's contributors in replay order. A contributor at the same position with the same id and
    /// the very same source allocation is clean without a lookup: the classification walks only the others.
    order: Arc<[Contributor]>,
    bindings: Option<BindingTables>,
    /// Each class slot's position in the last applied class order (`numbering::slot_ordered`; `None`: the identity).
    class_order: Option<Arc<[u32]>>,
    strip_debug_ops: bool,
    pub generation: u64,
}

/// Rows of one contributor as multisets, for diffing.
struct RowSet {
    entries: Vec<Entry>,
    spellings: Vec<(SymbolId, Arc<[u8]>)>,
    slots: Vec<SlotAlias>,
}
impl RowSet {
    fn of(source: &dyn ContributorSource) -> Self {
        let mut inventory = LinkInventory::default();
        source.rows(&mut inventory);
        Self {
            entries: inventory.entry_iter().collect(),
            spellings: inventory
                .spelling_iter()
                .map(|(id, bytes)| (id, Arc::clone(bytes)))
                .collect(),
            slots: inventory.slot_iter().copied().collect(),
        }
    }
    /// `RowSet::diff` of two sources held as slices, past the rows equal at the same place at either end (each list on
    /// its own). Equal rows cancel one for one in `diff` too, so the difference is the same multiset; it only skips
    /// copying and hashing the shared ends. Returns the diff and how many rows of each side it trimmed.
    fn diff_slices(old: RowSlices<'_>, new: RowSlices<'_>) -> ((Self, Self), usize) {
        fn middle<'a, T: PartialEq>(old: &'a [T], new: &'a [T]) -> (&'a [T], &'a [T]) {
            let head = old.iter().zip(new).take_while(|(a, b)| a == b).count();
            let (old, new) = (&old[head..], &new[head..]);
            let tail = old.iter().rev().zip(new.iter().rev()).take_while(|(a, b)| a == b).count();
            (&old[..old.len() - tail], &new[..new.len() - tail])
        }
        let (old_entries, new_entries) = middle(old.entries, new.entries);
        let (old_spellings, new_spellings) = middle(old.spellings, new.spellings);
        let (old_slots, new_slots) = middle(old.slots, new.slots);
        let trimmed = old.entries.len() - old_entries.len();
        let set = |entries: &[Entry], spellings: &[(SymbolId, Arc<[u8]>)], slots: &[SlotAlias]| Self {
            entries: entries.to_vec(),
            spellings: spellings.to_vec(),
            slots: slots.to_vec(),
        };
        (
            Self::diff(set(old_entries, old_spellings, old_slots), set(new_entries, new_spellings, new_slots)),
            trimmed,
        )
    }
    /// `(rows only in old, rows only in new)`, each in its own order. Equal rows cancel one for one.
    fn diff(old: Self, new: Self) -> (Self, Self) {
        let mut entries: FxHashMap<Key, Vec<(EntryContent, bool)>> = FxHashMap::default();
        for entry in old.entries {
            entries.entry(entry.key).or_default().push((entry.content, false));
        }
        let mut added = Vec::new();
        for entry in new.entries {
            let matched = entries.get_mut(&entry.key).and_then(|rows| {
                rows.iter_mut()
                    .find(|(content, used)| !*used && *content == entry.content)
            });
            match matched {
                Some(row) => row.1 = true,
                None => added.push(entry),
            }
        }
        let removed_entries = entries
            .into_iter()
            .flat_map(|(key, rows)| {
                rows.into_iter()
                    .filter(|(_, used)| !*used)
                    .map(move |(content, _)| Entry { key, content })
            })
            .collect();
        let mut spellings: FxHashMap<SymbolId, Vec<(Arc<[u8]>, bool)>> = FxHashMap::default();
        for (id, bytes) in old.spellings {
            spellings.entry(id).or_default().push((bytes, false));
        }
        let mut added_spellings = Vec::new();
        for (id, bytes) in new.spellings {
            match spellings
                .get_mut(&id)
                .and_then(|rows| rows.iter_mut().find(|(old, used)| !*used && *old == bytes))
            {
                Some(row) => row.1 = true,
                None => added_spellings.push((id, bytes)),
            }
        }
        let removed_spellings = spellings
            .into_iter()
            .flat_map(|(id, rows)| {
                rows.into_iter()
                    .filter(|(_, used)| !*used)
                    .map(move |(bytes, _)| (id, bytes))
            })
            .collect();
        let mut slots: FxHashMap<(SymbolId, SymbolId, SymbolId), usize> = FxHashMap::default();
        for slot in old.slots {
            *slots.entry((slot.symbol, slot.owner, slot.name)).or_default() += 1;
        }
        let mut added_slots = Vec::new();
        for slot in new.slots {
            match slots.get_mut(&(slot.symbol, slot.owner, slot.name)) {
                Some(count) if *count > 0 => *count -= 1,
                _ => added_slots.push(slot),
            }
        }
        let removed_slots = slots
            .into_iter()
            .flat_map(|((symbol, owner, name), count)| {
                std::iter::repeat(SlotAlias { symbol, owner, name }).take(count)
            })
            .collect();
        (
            Self {
                entries: removed_entries,
                spellings: removed_spellings,
                slots: removed_slots,
            },
            Self {
                entries: added,
                spellings: added_spellings,
                slots: added_slots,
            },
        )
    }
}

/// Per-request bookkeeping while rows are applied.
#[derive(Default)]
struct Pending {
    /// Keys whose count reached zero (they leave unless re-added).
    zeroed: Vec<Key>,
    /// Keys added that the previous numbering does not hold, in first-add order.
    fresh: Vec<Key>,
    fresh_set: FxHashSet<Key>,
    /// Every key added this request, in first-add order (complete in a rebuild).
    added_order: Vec<Key>,
    added_set: FxHashSet<Key>,
    content_changed: Vec<Key>,
    spellings_zeroed: Vec<SymbolId>,
    spellings_added: Vec<SymbolId>,
    slots_zeroed: Vec<SymbolId>,
    slots_added: Vec<SlotAlias>,
}

/// Tables numbered by `carry_removed` (tests: the delta path for removals is taken).
#[cfg(test)]
pub(crate) static REMOVED_BY_DELTA: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);

fn detail_enabled() -> bool {
    static ENABLED: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ENABLED.get_or_init(|| std::env::var_os("DMB_TIMINGS_DETAIL").is_some_and(|value| value == "1"))
}
fn lap(lap: &mut std::time::Instant, label: &str) {
    if detail_enabled() {
        dm_profile::detail_note(format_args!("detail link.session.{label}: {:.4}s", lap.elapsed().as_secs_f64()));
    }
    *lap = std::time::Instant::now();
}

impl LinkSession {
    /// A session numbered like `previous` (its indexes are kept by the numbering policy) and holding no rows:
    /// the first `rebuild` adds every contributor.
    pub fn seeded(previous: Option<&BindingTables>) -> Self {
        let mut session = Self::default();
        if let Some(previous) = previous {
            let mut tables: [Vec<(Key, u32)>; 8] = Default::default();
            for (key, index) in previous.iter() {
                tables[table_slot(key.table())].push((*key, *index));
            }
            // Every table's assignment is kept in index order: the delta numbering finds rows by index.
            for rows in &mut tables {
                rows.sort_unstable_by_key(|(_, index)| *index);
            }
            session.indexes = previous.index_map().clone();
            session.tables = tables.map(Arc::new);
            session.bindings = Some(previous.clone());
        }
        session
    }
    /// The bindings this session issued last (the previous bindings of its next request).
    pub fn bindings(&self) -> Option<&BindingTables> {
        self.bindings.as_ref()
    }
    pub fn contributor_count(&self) -> usize {
        self.contributors.len()
    }
    /// The last applied request's contributors in replay order (`LinkSession::order`): a caller that would build the
    /// same source again for a contributor hands this allocation back, and the classification passes it by position.
    pub fn contributor_order(&self) -> Arc<[Contributor]> {
        Arc::clone(&self.order)
    }

    /// The session's contributors by id (a cheap clone of the shard handles): a caller that meets a contributor away from
    /// its previous position finds the source it would hand back here.
    pub fn contributor_sources(&self) -> ShardedMap<ContributorId, Arc<dyn ContributorSource>> {
        self.contributors.clone()
    }

    /// Numbered string rows no current contributor holds (refcount zero), pins excepted. Every output string is a
    /// contributor's row, so this is empty after every request; the verify mode checks it.
    pub fn orphan_strings(&self) -> Vec<Key> {
        let pinned: FxHashSet<Key> = self.params.fixed_by_table[table_slot(Table::String)]
            .iter()
            .map(|(key, _)| *key)
            .collect();
        self.tables[table_slot(Table::String)]
            .iter()
            .filter(|(key, _)| !pinned.contains(key) && !self.refs.get(key).is_some_and(|refs| *refs > 0))
            .map(|(key, _)| *key)
            .collect()
    }

    /// Apply the request's delta. On `Err` the session may be partly updated: the caller restores its clone.
    pub fn apply(&mut self, input: &SessionInput) -> Result<(LinkTables, Arc<LinkDelta>), Decline> {
        self.apply_mode(input, false)
    }
    /// The same apply over every contributor: a new set of rows, numbered against this session's previous indexes.
    /// Its cost is the full build's; its numbering is the full build's with the previous bindings.
    pub fn rebuild(&self, input: &SessionInput) -> Result<(Self, LinkTables, Arc<LinkDelta>), LinkError> {
        let mut fresh = Self {
            indexes: self.indexes.clone(),
            tables: self.tables.clone(),
            bindings: self.bindings.clone(),
            class_order: self.class_order.clone(),
            generation: self.generation,
            ..Self::default()
        };
        match fresh.apply_mode(input, true) {
            Ok((tables, delta)) => Ok((fresh, tables, delta)),
            Err(Decline::Error(error)) => Err(error),
            Err(Decline::NeedsRebuild(reason)) => {
                unreachable!("a rebuild knows every key's order: {reason}")
            }
        }
    }

    fn apply_mode(&mut self, input: &SessionInput, rebuild: bool) -> Result<(LinkTables, Arc<LinkDelta>), Decline> {
        let mut clock = std::time::Instant::now();
        let mut delta = LinkDelta {
            full: rebuild,
            previous: self.bindings.clone(),
            ..LinkDelta::default()
        };
        // 1. Classify contributors: clean (same source), dirty (changed or new), removed (absent now), by the aligned
        // walk below; when it cannot account for every contributor (an id named twice), by the full walk.
        let previous_order = if rebuild { Arc::from(Vec::new()) } else { Arc::clone(&self.order) };
        // The aligned walk: the previous order is followed by a cursor. A contributor whose id is the cursor's, or one
        // within `ALIGN_WINDOW` after it (the ones between were removed or moved), is the previous contributor of that id
        // without a lookup: clean when it is the same source allocation, else compared with it. Any other contributor is
        // looked up. A looked-up previous contributor must be one the cursor passed over (else its id is named twice);
        // the passed-over ones nobody named are the removed contributors. No walk over the session's contributor map.
        const ALIGN_WINDOW: usize = 256;
        type Walk = (Vec<(usize, Option<Arc<dyn ContributorSource>>)>, Vec<(ContributorId, Arc<dyn ContributorSource>)>, usize, usize);
        let aligned = || -> Result<Option<Walk>, Decline> {
            let mut looked_up: FxHashSet<ContributorId> = FxHashSet::default();
            let mut found: Vec<ContributorId> = Vec::new();
            let mut passed: Vec<ContributorId> = Vec::new();
            let mut dirty: Vec<(usize, Option<Arc<dyn ContributorSource>>)> = Vec::new();
            let (mut clean, mut by_position) = (0usize, 0usize);
            let mut cursor = 0usize;
            for (position, contributor) in input.contributors.iter().enumerate() {
                let at = previous_order[cursor.min(previous_order.len())..]
                    .iter()
                    .take(ALIGN_WINDOW)
                    .position(|held| held.id == contributor.id)
                    .map(|offset| cursor + offset);
                if let Some(at) = at {
                    passed.extend(previous_order[cursor..at].iter().map(|held| held.id));
                    cursor = at + 1;
                    by_position += 1;
                    if Arc::ptr_eq(&previous_order[at].source, &contributor.source) {
                        clean += 1;
                        continue;
                    }
                    let Some(previous) = self.contributors.get(&contributor.id).map(Arc::clone) else {
                        return Ok(None);
                    };
                    if store::same_source(contributor.source.as_ref(), previous.as_ref()) {
                        clean += 1;
                    } else {
                        dirty.push((position, Some(previous)));
                    }
                    continue;
                }
                if !looked_up.insert(contributor.id) {
                    return Err(Decline::NeedsRebuild(format!("contributor {:?} named twice", contributor.id)));
                }
                match self.contributors.get(&contributor.id) {
                    Some(previous) => {
                        found.push(contributor.id);
                        if !store::same_source(contributor.source.as_ref(), previous.as_ref()) {
                            dirty.push((position, Some(Arc::clone(previous))));
                        } else {
                            clean += 1;
                        }
                    }
                    None => dirty.push((position, None)),
                }
            }
            passed.extend(previous_order[cursor.min(previous_order.len())..].iter().map(|held| held.id));
            let passed_set: FxHashSet<ContributorId> = passed.iter().copied().collect();
            if found.iter().any(|id| !passed_set.contains(id)) {
                // Also named at its own place: the full walk reports it.
                return Ok(None);
            }
            let found_set: FxHashSet<ContributorId> = found.into_iter().collect();
            let mut removed = Vec::new();
            for id in passed.into_iter().filter(|id| !found_set.contains(id)) {
                match self.contributors.get(&id) {
                    Some(source) => removed.push((id, Arc::clone(source))),
                    None => return Ok(None),
                }
            }
            Ok(Some((dirty, removed, clean, by_position)))
        };
        let classify = || -> Result<Walk, Decline> {
            let mut seen: FxHashSet<ContributorId> = FxHashSet::default();
            let mut dirty: Vec<(usize, Option<Arc<dyn ContributorSource>>)> = Vec::new();
            let mut kept = 0usize;
            let mut clean = 0usize;
            for (position, contributor) in input.contributors.iter().enumerate() {
                if !seen.insert(contributor.id) {
                    return Err(Decline::NeedsRebuild(format!("contributor {:?} named twice", contributor.id)));
                }
                match self.contributors.get(&contributor.id) {
                    Some(previous) => {
                        kept += 1;
                        if !store::same_source(contributor.source.as_ref(), previous.as_ref()) {
                            dirty.push((position, Some(Arc::clone(previous))));
                        } else {
                            clean += 1;
                        }
                    }
                    None => dirty.push((position, None)),
                }
            }
            let mut removed = Vec::new();
            if kept != self.contributors.len() {
                for (id, source) in self.contributors.iter() {
                    if !seen.contains(id) {
                        removed.push((*id, Arc::clone(source)));
                    }
                }
            }
            Ok((dirty, removed, clean, 0))
        };
        let walk = if previous_order.is_empty() { None } else { aligned()? };
        let (dirty, mut removed_sources, clean, by_position) = match walk {
            Some(walk) => walk,
            None => classify()?,
        };
        removed_sources.sort_by_key(|(id, _)| *id);
        delta.clean += clean;
        if detail_enabled() {
            dm_profile::detail_note(format_args!(
                "detail link.session.by_position: {by_position} of {} contributors",
                input.contributors.len()
            ));
        }
        lap(&mut clock, "classify");
        // 2. Rows: removed contributors lose all their rows, dirty ones the difference.
        let mut pending = Pending::default();
        let mut additions: Vec<RowSet> = Vec::with_capacity(dirty.len());
        let mut removals: Vec<RowSet> = Vec::with_capacity(dirty.len() + removed_sources.len());
        for (id, source) in &removed_sources {
            removals.push(RowSet::of(source.as_ref()));
            delta.removed_contributors.push(*id);
        }
        // Where the row diff goes (`detail link.session.rows_split`): the base inventory's sections against the rest.
        let mut base_seconds = 0.0f64;
        let mut trimmed_rows = 0usize;
        for (position, previous) in &dirty {
            let contributor = &input.contributors[*position];
            let started = detail_enabled().then(std::time::Instant::now);
            match previous {
                Some(previous) => {
                    let (old, new) = match (previous.row_slices(), contributor.source.row_slices()) {
                        (Some(old), Some(new)) => {
                            let (diff, trimmed) = RowSet::diff_slices(old, new);
                            trimmed_rows += trimmed;
                            diff
                        }
                        _ => RowSet::diff(RowSet::of(previous.as_ref()), RowSet::of(contributor.source.as_ref())),
                    };
                    removals.push(old);
                    additions.push(new);
                }
                None => additions.push(RowSet::of(contributor.source.as_ref())),
            }
            if let (Some(started), ContributorId::Base(_)) = (started, contributor.id) {
                base_seconds += started.elapsed().as_secs_f64();
            }
            delta.dirty.push(contributor.id);
        }
        if detail_enabled() {
            dm_profile::detail_note(format_args!(
                "detail link.session.rows_split: base {base_seconds:.4}s, {} dirty, {} removed, rows -{} +{}, {trimmed_rows} equal at the ends",
                dirty.len(),
                removed_sources.len(),
                removals.iter().map(|rows| rows.entries.len()).sum::<usize>(),
                additions.iter().map(|rows| rows.entries.len()).sum::<usize>(),
            ));
        }
        lap(&mut clock, "rows");
        for rows in &removals {
            self.remove_rows(rows, &mut pending);
        }
        if input.workers > 1 && removals.is_empty() && self.holds_no_rows() {
            self.add_rows_bulk(&additions, &mut pending, input.workers)?;
        } else {
            for rows in &additions {
                self.add_rows(rows, &mut pending)?;
            }
        }
        drop(removals);
        drop(additions);
        lap(&mut clock, "refs");
        for (id, _) in &removed_sources {
            self.contributors.remove(id);
        }
        for (position, _) in &dirty {
            let contributor = &input.contributors[*position];
            self.contributors.insert(contributor.id, Arc::clone(&contributor.source));
        }
        // 3. Removed keys: counted to zero and not added back (a rebuild: every previous key not added).
        let removed: Vec<Key> = if rebuild {
            self.indexes
                .keys()
                .filter(|key| !self.refs.get(key).is_some_and(|refs| *refs > 0))
                .copied()
                .collect()
        } else {
            let mut set = FxHashSet::default();
            pending
                .zeroed
                .iter()
                .filter(|key| self.refs.get(key).is_some_and(|refs| *refs == 0) && set.insert(**key))
                .copied()
                .collect()
        };
        let removed_set: FxHashSet<Key> = removed.iter().copied().collect();
        for key in &removed {
            self.refs.remove(key);
            self.content.remove(key);
        }
        // 4. The checks the full build makes, for what changed.
        self.check_symbols(&removed, &pending)?;
        let slots_changed = self.check_slots(&removed_set, &pending)?;
        lap(&mut clock, "checks");
        // 5. Numbering, table by table.
        let (params_changed, carry_changed) = self.take_params(input);
        self.check_fixed(input, &removed_set, params_changed.iter().any(|changed| *changed) || rebuild)?;
        self.check_roster(
            input,
            &pending,
            &removed,
            params_changed[table_slot(Table::Procedure)] || rebuild,
        )?;
        self.check_string_leads(input, &removed_set, params_changed[table_slot(Table::String)] || rebuild)?;
        for table in TABLES {
            self.number_table(
                table,
                input,
                &pending,
                &removed_set,
                rebuild,
                params_changed,
                carry_changed,
                &mut delta,
            )?;
        }
        lap(&mut clock, "numbering");
        if slots_changed || rebuild {
            self.slots_view = Arc::new(
                self.slots
                    .iter()
                    .map(|(symbol, (target, _))| (*symbol, *target))
                    .collect(),
            );
        }
        // A rebuild starts from no slots, so its own check reports every alias; what changed is the difference from the
        // previous bindings' slots.
        delta.slots_changed = if rebuild {
            self.bindings
                .as_ref()
                .is_none_or(|previous| **previous.slots_owner() != *self.slots_view)
        } else {
            slots_changed
        };
        delta.content_changed = pending.content_changed;
        for (key, index) in &delta.removed {
            debug_assert!(removed_set.contains(key), "{key:?} at {index} left without being removed");
        }
        self.strip_debug_ops = input.strip_debug_ops;
        self.order = input.contributors.as_slice().into();
        self.generation += 1;
        let bindings = match self.bindings.as_ref().filter(|_| delta.same_bindings()) {
            Some(previous) => previous.clone(),
            None => BindingTables::from_session(self.indexes.clone(), Arc::clone(&self.slots_view)),
        };
        self.bindings = Some(bindings.clone());
        let delta = Arc::new(delta);
        lap(&mut clock, "issue");
        Ok((
            LinkTables {
                bindings,
                content: Arc::new(self.content.clone()),
                strip_debug_ops: input.strip_debug_ops,
                delta: Some(Arc::clone(&delta)),
                class_order: self.class_order.clone(),
            },
            delta,
        ))
    }

    fn remove_rows(&mut self, rows: &RowSet, pending: &mut Pending) {
        for entry in &rows.entries {
            if let Some(refs) = self.refs.get_mut(&entry.key) {
                let was = *refs;
                *refs = refs.saturating_sub(1);
                if *refs == 0 && was > 0 {
                    pending.zeroed.push(entry.key);
                    if is_method(entry.key) {
                        self.methods -= 1;
                    }
                }
            }
            for symbol in symbols(entry.key) {
                if let Some(uses) = self.symbol_uses.get_mut(&symbol) {
                    *uses = uses.saturating_sub(1);
                }
            }
        }
        for (id, _) in &rows.spellings {
            if let Some((_, refs)) = self.spellings.get_mut(id) {
                *refs = refs.saturating_sub(1);
                if *refs == 0 {
                    pending.spellings_zeroed.push(*id);
                }
            }
        }
        for slot in &rows.slots {
            if let Some((_, refs)) = self.slots.get_mut(&slot.symbol) {
                *refs = refs.saturating_sub(1);
                if *refs == 0 {
                    pending.slots_zeroed.push(slot.symbol);
                }
            }
            if let Some(count) = self.slot_targets.get_mut(&(slot.owner, slot.name)) {
                *count = count.saturating_sub(1);
            }
        }
    }

    /// No row is counted: a rebuild, or a session's first request.
    fn holds_no_rows(&self) -> bool {
        self.refs.is_empty()
            && self.content.is_empty()
            && self.spellings.is_empty()
            && self.symbol_uses.is_empty()
            && self.slots.is_empty()
            && self.slot_targets.is_empty()
            && self.methods == 0
    }
    /// `add_rows` of every addition in turn, for a session holding no rows (a rebuild or a fresh session adds every
    /// contributor's rows: 2.8 million on the test dme, 5 s on one thread). Each of `workers` threads owns a range of
    /// every map's shards and walks all rows, taking the ones whose key falls in its range; what `add_rows` appends in
    /// row order (first-added keys, spellings and slots) is collected with each row's position and merged in that order,
    /// and the first error in row order is the one returned. The result is `add_rows`'s exactly.
    fn add_rows_bulk(&mut self, additions: &[RowSet], pending: &mut Pending, workers: usize) -> Result<(), Decline> {
        use crate::sharded::{shard_of, ShardedMap};
        type Position = (u32, u8, u32);
        #[derive(Default)]
        struct Found {
            keys: Vec<(Position, Key)>,
            spellings: Vec<(Position, SymbolId)>,
            slots: Vec<(Position, SlotAlias)>,
            methods: usize,
            error: Option<(Position, LinkError)>,
        }
        let shards = ShardedMap::<Key, u32>::SHARDS;
        let per = shards.div_ceil(workers);
        let mut refs = self.refs.shards_mut();
        let mut content = self.content.shards_mut();
        let mut spellings = self.spellings.shards_mut();
        let mut symbol_uses = self.symbol_uses.shards_mut();
        let mut slots = self.slots.shards_mut();
        let mut slot_targets = self.slot_targets.shards_mut();
        let found: Vec<Found> = std::thread::scope(|scope| {
            let handles: Vec<_> = refs
                .chunks_mut(per)
                .zip(content.chunks_mut(per))
                .zip(spellings.chunks_mut(per))
                .zip(symbol_uses.chunks_mut(per))
                .zip(slots.chunks_mut(per))
                .zip(slot_targets.chunks_mut(per))
                .enumerate()
                .map(|(worker, (((((refs, content), spellings), symbol_uses), slots), slot_targets))| {
                    let start = worker * per;
                    let count = refs.len();
                    scope.spawn(move || {
                        let own = |shard: usize| shard.checked_sub(start).filter(|at| *at < count);
                        let mut found = Found::default();
                        'rows: for (a, rows) in additions.iter().enumerate() {
                            let a = a as u32;
                            for (i, (id, bytes)) in rows.spellings.iter().enumerate() {
                                let Some(at) = own(shard_of(id)) else { continue };
                                let position = (a, 0, i as u32);
                                if SymbolId::of_bytes(bytes) != *id {
                                    found.error = Some((position, LinkError::InvalidSymbol(*id)));
                                    break 'rows;
                                }
                                match spellings[at].get_mut(id) {
                                    Some((existing, refs)) => {
                                        if existing != bytes {
                                            found.error = Some((position, LinkError::SymbolCollision(*id)));
                                            break 'rows;
                                        }
                                        *refs += 1;
                                    }
                                    None => {
                                        spellings[at].insert(*id, (Arc::clone(bytes), 1));
                                        found.spellings.push((position, *id));
                                    }
                                }
                            }
                            for (i, entry) in rows.entries.iter().enumerate() {
                                let key = entry.key;
                                for symbol in symbols(key) {
                                    if let Some(at) = own(shard_of(&symbol)) {
                                        *symbol_uses[at].entry(symbol).or_insert(0) += 1;
                                    }
                                }
                                let Some(at) = own(shard_of(&key)) else { continue };
                                let position = (a, 1, i as u32);
                                match refs[at].get_mut(&key) {
                                    Some(count) => {
                                        *count += 1;
                                        if content[at].get(&key) != Some(&entry.content) {
                                            found.error = Some((position, LinkError::ContentCollision(key)));
                                            break 'rows;
                                        }
                                    }
                                    None => {
                                        refs[at].insert(key, 1);
                                        found.methods += usize::from(is_method(key));
                                        content[at].insert(key, entry.content.clone());
                                        found.keys.push((position, key));
                                    }
                                }
                            }
                            for (i, slot) in rows.slots.iter().enumerate() {
                                let target = (slot.owner, slot.name);
                                if let Some(at) = own(shard_of(&target)) {
                                    *slot_targets[at].entry(target).or_insert(0) += 1;
                                }
                                let Some(at) = own(shard_of(&slot.symbol)) else { continue };
                                let position = (a, 2, i as u32);
                                match slots[at].get_mut(&slot.symbol) {
                                    Some((existing, refs)) => {
                                        if *existing != target {
                                            found.error = Some((position, LinkError::SlotCollision(slot.symbol)));
                                            break 'rows;
                                        }
                                        *refs += 1;
                                    }
                                    None => {
                                        slots[at].insert(slot.symbol, (target, 1));
                                        found.slots.push((position, *slot));
                                    }
                                }
                            }
                        }
                        found
                    })
                })
                .collect();
            handles.into_iter().map(|handle| handle.join().expect("link row worker panicked")).collect()
        });
        drop((refs, content, spellings, symbol_uses, slots, slot_targets));
        self.refs.recount();
        self.content.recount();
        self.spellings.recount();
        self.symbol_uses.recount();
        self.slots.recount();
        self.slot_targets.recount();
        let mut keys = Vec::new();
        let mut spelled = Vec::new();
        let mut slotted = Vec::new();
        let mut error: Option<(Position, LinkError)> = None;
        for found in found {
            self.methods += found.methods;
            keys.extend(found.keys);
            spelled.extend(found.spellings);
            slotted.extend(found.slots);
            if let Some((position, failure)) = found.error {
                if error.as_ref().is_none_or(|(first, _)| position < *first) {
                    error = Some((position, failure));
                }
            }
        }
        if let Some((_, failure)) = error {
            // `add_rows` stops at its first failing row; the caller restores its clone of the session.
            return Err(failure.into());
        }
        keys.sort_unstable_by_key(|(position, _)| *position);
        spelled.sort_unstable_by_key(|(position, _)| *position);
        slotted.sort_unstable_by_key(|(position, _)| *position);
        // Each shard emits a key only on its first insertion. Bulk loading
        // starts with no removals and exhausts the additions in this call,
        // so the incremental dedup sets would duplicate the entire inventory.
        debug_assert!(pending.added_order.is_empty() && pending.fresh.is_empty());
        pending.added_order = keys.into_iter().map(|(_, key)| key).collect();
        pending.fresh = if self.indexes.is_empty() {
            pending.added_order.clone()
        } else {
            pending.added_order.iter().copied()
                .filter(|key| !self.indexes.contains_key(key)).collect()
        };
        pending.spellings_added.extend(spelled.into_iter().map(|(_, id)| id));
        pending.slots_added.extend(slotted.into_iter().map(|(_, slot)| slot));
        Ok(())
    }
    fn add_rows(&mut self, rows: &RowSet, pending: &mut Pending) -> Result<(), Decline> {
        for (id, bytes) in &rows.spellings {
            if SymbolId::of_bytes(bytes) != *id {
                return Err(LinkError::InvalidSymbol(*id).into());
            }
            match self.spellings.get_mut(id) {
                Some((existing, refs)) => {
                    if *refs > 0 && existing != bytes {
                        return Err(LinkError::SymbolCollision(*id).into());
                    }
                    if *refs == 0 {
                        *existing = Arc::clone(bytes);
                    }
                    *refs += 1;
                }
                None => {
                    self.spellings.insert(*id, (Arc::clone(bytes), 1));
                    pending.spellings_added.push(*id);
                }
            }
        }
        for entry in &rows.entries {
            let key = entry.key;
            for symbol in symbols(key) {
                match self.symbol_uses.get_mut(&symbol) {
                    Some(uses) => *uses += 1,
                    None => {
                        self.symbol_uses.insert(symbol, 1);
                    }
                }
            }
            match self.refs.get_mut(&key) {
                Some(refs) if *refs > 0 => {
                    *refs += 1;
                    if self.content.get(&key) != Some(&entry.content) {
                        return Err(LinkError::ContentCollision(key).into());
                    }
                }
                Some(refs) => {
                    // Its last holder left this request; it is held again, perhaps with new content.
                    *refs = 1;
                    if is_method(key) {
                        self.methods += 1;
                    }
                    if self.content.get(&key) != Some(&entry.content) {
                        self.content.insert(key, entry.content.clone());
                        pending.content_changed.push(key);
                    }
                }
                None => {
                    self.refs.insert(key, 1);
                    if is_method(key) {
                        self.methods += 1;
                    }
                    self.content.insert(key, entry.content.clone());
                    if !self.indexes.contains_key(&key) && pending.fresh_set.insert(key) {
                        pending.fresh.push(key);
                    }
                }
            }
            if pending.added_set.insert(key) {
                pending.added_order.push(key);
            }
        }
        for slot in &rows.slots {
            let target = (slot.owner, slot.name);
            match self.slots.get_mut(&slot.symbol) {
                Some((existing, refs)) => {
                    if *refs > 0 && *existing != target {
                        return Err(LinkError::SlotCollision(slot.symbol).into());
                    }
                    if *refs == 0 && *existing != target {
                        *existing = target;
                        pending.slots_added.push(*slot);
                    }
                    *refs += 1;
                }
                None => {
                    self.slots.insert(slot.symbol, (target, 1));
                    pending.slots_added.push(*slot);
                }
            }
            match self.slot_targets.get_mut(&target) {
                Some(count) => *count += 1,
                None => {
                    self.slot_targets.insert(target, 1);
                }
            }
        }
        Ok(())
    }

    /// Every added key's symbols are spelled; no spelling leaves while an entry still names it.
    fn check_symbols(&mut self, removed: &[Key], pending: &Pending) -> Result<(), Decline> {
        for key in &pending.added_order {
            for symbol in symbols(*key) {
                if !self.spellings.get(&symbol).is_some_and(|(_, refs)| *refs > 0) {
                    return Err(LinkError::MissingSpelling(symbol).into());
                }
            }
        }
        for key in removed {
            for symbol in symbols(*key) {
                if self.symbol_uses.get(&symbol).is_some_and(|uses| *uses == 0) {
                    self.symbol_uses.remove(&symbol);
                }
            }
        }
        for id in &pending.spellings_zeroed {
            if self.spellings.get(id).is_some_and(|(_, refs)| *refs == 0) {
                if self.symbol_uses.get(id).is_some_and(|uses| *uses > 0) {
                    return Err(LinkError::MissingSpelling(*id).into());
                }
                self.spellings.remove(id);
            }
        }
        Ok(())
    }

    /// Every slot alias targets a present variable. Returns whether the alias set changed.
    fn check_slots(&mut self, removed: &FxHashSet<Key>, pending: &Pending) -> Result<bool, Decline> {
        let mut changed = !pending.slots_added.is_empty();
        for slot in &pending.slots_added {
            let key = Key::Variable {
                owner: slot.owner,
                name: slot.name,
            };
            if !self.refs.get(&key).is_some_and(|refs| *refs > 0) {
                return Err(LinkError::UnknownKey(key).into());
            }
        }
        for symbol in &pending.slots_zeroed {
            if self.slots.get(symbol).is_some_and(|(_, refs)| *refs == 0) {
                self.slots.remove(symbol);
                changed = true;
            }
        }
        for key in removed {
            if let Key::Variable { owner, name } = *key {
                if self.slot_targets.get(&(owner, name)).is_some_and(|count| *count > 0) {
                    return Err(LinkError::UnknownKey(*key).into());
                }
                self.slot_targets.remove(&(owner, name));
            }
        }
        Ok(changed)
    }

    /// Install this request's parameters; returns which tables' pins, prefix or orders changed (lead orders included),
    /// and which tables' pins, prefix or supplied order changed (what the carry of the previous rows reads).
    fn take_params(&mut self, input: &SessionInput) -> ([bool; 8], [bool; 8]) {
        let mut changed = [false; 8];
        let mut carry = [false; 8];
        let fixed_same = *self.params.fixed == input.fixed;
        if !fixed_same {
            let mut by_table: [Vec<(Key, u32)>; 8] = Default::default();
            for (key, index) in &input.fixed {
                by_table[table_slot(key.table())].push((*key, *index));
            }
            for (slot, rows) in by_table.into_iter().enumerate() {
                if *self.params.fixed_by_table[slot] != rows {
                    changed[slot] = true;
                    carry[slot] = true;
                    self.params.fixed_by_table[slot] = Arc::new(rows);
                }
            }
            self.params.fixed = Arc::new(input.fixed.clone());
        }
        for table in TABLES {
            let slot = table_slot(table);
            if self.params.reserved_prefixes.get(&table) != input.reserved_prefixes.get(&table)
                || self.params.orders.get(&table) != input.orders.get(&table)
            {
                changed[slot] = true;
                carry[slot] = true;
            }
            if self.params.lead_orders.get(&table) != input.lead_orders.get(&table) {
                changed[slot] = true;
            }
        }
        if *self.params.orders != input.orders {
            self.params.orders = Arc::new(input.orders.clone());
        }
        if *self.params.lead_orders != input.lead_orders {
            self.params.lead_orders = Arc::new(input.lead_orders.clone());
        }
        self.params.reserved_prefixes = input.reserved_prefixes.clone();
        (changed, carry)
    }

    /// The full build's pin checks: on a reserved index, of an absent key, twice, or two pins on one index.
    fn check_fixed(
        &self,
        input: &SessionInput,
        removed: &FxHashSet<Key>,
        changed: bool,
    ) -> Result<(), Decline> {
        if changed {
            let mut keys = FxHashSet::default();
            let mut indexes: FxHashSet<(Table, u32)> = FxHashSet::default();
            for (key, index) in &input.fixed {
                if is_reserved_table_index(key.table(), *index) {
                    return Err(LinkError::ReservedIndex(key.table(), *index).into());
                }
                if !self.refs.get(key).is_some_and(|refs| *refs > 0) {
                    return Err(LinkError::UnknownKey(*key).into());
                }
                if !keys.insert(*key) {
                    return Err(LinkError::DuplicateFixed(*key).into());
                }
                if !indexes.insert((key.table(), *index)) {
                    return Err(LinkError::FixedIndexCollision(key.table(), *index).into());
                }
            }
        } else if !removed.is_empty() {
            for (key, _) in input.fixed.iter() {
                if removed.contains(key) {
                    return Err(LinkError::UnknownKey(*key).into());
                }
            }
        }
        Ok(())
    }

    /// `procedure_order::complete`'s roster check: the roster lists every present, non-pinned method exactly once.
    fn check_roster(
        &self,
        input: &SessionInput,
        pending: &Pending,
        removed: &[Key],
        changed: bool,
    ) -> Result<(), Decline> {
        let Some(roster) = input.lead_orders.get(&Table::Procedure) else {
            return Ok(());
        };
        let methods_moved = pending
            .fresh
            .iter()
            .chain(removed)
            .any(|key| matches!(key, Key::Proc { .. } | Key::Verb { .. }));
        if !changed && !methods_moved {
            return Ok(());
        }
        let fixed = &self.params.fixed_by_table[table_slot(Table::Procedure)];
        let pinned: FxHashSet<Key> = fixed.iter().map(|(key, _)| *key).collect();
        let mut seen = FxHashSet::default();
        for key in roster {
            if !matches!(key, Key::Proc { .. } | Key::Verb { .. })
                || pinned.contains(key)
                || !self.refs.get(key).is_some_and(|refs| *refs > 0)
                || !seen.insert(*key)
            {
                // procedure_order: "invalid current procedure declaration allocation roster".
                return Err(LinkError::IncompleteOrder(Table::Procedure).into());
            }
        }
        let pinned_methods = fixed
            .iter()
            .filter(|(key, _)| matches!(key, Key::Proc { .. } | Key::Verb { .. }))
            .count();
        if self.methods != roster.len() + pinned_methods {
            // procedure_order: "procedure declaration omitted from current allocation roster".
            return Err(LinkError::IncompleteOrder(Table::Procedure).into());
        }
        Ok(())
    }

    /// `string_order`'s check: every source string registration names a present string.
    fn check_string_leads(
        &self,
        input: &SessionInput,
        removed: &FxHashSet<Key>,
        changed: bool,
    ) -> Result<(), Decline> {
        let Some(lead) = input.lead_orders.get(&Table::String) else {
            return Ok(());
        };
        if !changed && !removed.iter().any(|key| key.table() == Table::String) {
            return Ok(());
        }
        for key in lead {
            if key.table() != Table::String || !self.refs.get(key).is_some_and(|refs| *refs > 0) {
                return Err(LinkError::UnknownKey(*key).into());
            }
        }
        Ok(())
    }

    /// Whether a table's previous rows fit the carry rule (`numbering::carry_table` returns pins, not `Renumber`), with
    /// unchanged pins and prefix, read from the rows at the edges alone: `previous` is the table's assignment in index
    /// order (pins at their fixed indexes, every index once). Rows may not sit under the prefix, no pin may sit above
    /// the highest row, and the entries between the prefix and the highest row fill every unreserved index there.
    /// `Some((below, highest))`: the entries under the prefix and the highest row's index.
    fn carry_fit(
        table: Table,
        previous: &[(Key, u32)],
        pinned: &FxHashMap<Key, u32>,
        prefix: Option<u32>,
    ) -> Option<(usize, u32)> {
        if table == Table::Resource {
            return None;
        }
        debug_assert!(
            previous.windows(2).all(|pair| pair[0].1 < pair[1].1),
            "{table:?} assignment out of index order"
        );
        let start = prefix.unwrap_or(0);
        let below = previous.partition_point(|(_, index)| *index < start);
        if previous[..below].iter().any(|(key, _)| !pinned.contains_key(key)) {
            return None;
        }
        // The highest entry must be a row: a pin above every row renumbers the table.
        let &(top_key, highest) = previous.last()?;
        if pinned.contains_key(&top_key) {
            return None;
        }
        let span = u64::from(highest - start) + 1;
        let filled = (previous.len() - below) as u64;
        (filled == span - crate::numbering::reserved_between(table, start, highest)).then_some((below, highest))
    }

    /// The table's fresh keys (added this request, never numbered, present, not pinned) in its fresh order: the lead
    /// order first, then the rest in first-add order (the procedure table: argument sources and initializers only), or
    /// canonical key order for a table without a lead. The same keys and order as `order_keys` with a `keep` that admits
    /// exactly these keys, without asking the key maps about every lead row.
    fn fresh_in_order(&self, table: Table, pending: &Pending, pinned: &FxHashMap<Key, u32>) -> Vec<Key> {
        let candidates: FxHashSet<Key> = pending
            .fresh
            .iter()
            .copied()
            .filter(|key| {
                key.table() == table
                    && !pinned.contains_key(key)
                    && !self.indexes.contains_key(key)
                    && self.refs.get(key).is_some_and(|refs| *refs > 0)
            })
            .collect();
        if candidates.is_empty() {
            return Vec::new();
        }
        match self.params.lead_orders.get(&table) {
            Some(lead) => {
                let mut seen = FxHashSet::default();
                let mut keys = Vec::with_capacity(candidates.len());
                for key in lead {
                    if seen.len() == candidates.len() {
                        break;
                    }
                    if candidates.contains(key) && seen.insert(*key) {
                        keys.push(*key);
                    }
                }
                keys.extend(pending.added_order.iter().copied().filter(|key| {
                    candidates.contains(key)
                        && (table != Table::Procedure
                            || matches!(key, Key::ArgumentSource { .. } | Key::Initializer(_)))
                        && seen.insert(*key)
                }));
                keys
            }
            None => {
                let mut keys: Vec<Key> = candidates.into_iter().collect();
                keys.sort_unstable();
                keys
            }
        }
    }

    /// The numbering of a table that only gained keys (no removal, unchanged pins and prefix, no supplied order), when
    /// the previous rows fit the carry rule unchanged: the fresh keys and their indexes, appended after the highest
    /// occupied index exactly as `carry_table` + `allocate` would number them, without walking every previous row
    /// through the key maps. `None`: the general path decides (a row under the prefix, a pin above or onto a row, a
    /// hole, an empty or resource table).
    fn append_fresh(
        &self,
        table: Table,
        previous: &[(Key, u32)],
        fixed: &[(Key, u32)],
        pinned: &FxHashMap<Key, u32>,
        prefix: Option<u32>,
        pending: &Pending,
    ) -> Result<Option<Vec<(Key, u32)>>, Decline> {
        let Some((_, highest_row)) = Self::carry_fit(table, previous, pinned, prefix) else {
            return Ok(None);
        };
        let keys = self.fresh_in_order(table, pending, pinned);
        let highest = fixed.iter().map(|(_, index)| *index).chain([highest_row]).max();
        let mut added = Vec::with_capacity(keys.len());
        allocate(table, highest, prefix.unwrap_or(0), keys, |key, index| added.push((key, index)))?;
        Ok(Some(added))
    }

    /// The numbering of a table that lost keys (and perhaps gained some) with unchanged pins and prefix and no supplied
    /// order, when its previous rows fit the carry rule: `carry_table`'s swap-remove (each removed row's index, lowest
    /// first, takes the highest surviving row above it) and `allocate`'s append, computed from the removed rows and the
    /// rows at the table's top alone. The delta and the new assignment are the general path's, in its order: removed
    /// keys by old index, moved keys in move order, fresh keys in allocation order. `false`: the general path decides.
    #[allow(clippy::too_many_arguments)]
    fn carry_removed(
        &mut self,
        table: Table,
        previous: &[(Key, u32)],
        fixed: &[(Key, u32)],
        pinned: &FxHashMap<Key, u32>,
        prefix: Option<u32>,
        pending: &Pending,
        removed: &FxHashSet<Key>,
        delta: &mut LinkDelta,
    ) -> Result<bool, Decline> {
        if Self::carry_fit(table, previous, pinned, prefix).is_none() {
            return Ok(false);
        }
        let position = |index: u32| previous.partition_point(|(_, at)| *at < index);
        // The holes: removed rows by old index, ascending.
        let mut holes: Vec<(u32, Key)> = Vec::new();
        for key in removed.iter().filter(|key| key.table() == table) {
            match self.indexes.get(key).copied() {
                Some(index) if previous.get(position(index)).is_some_and(|(at, _)| at == key) => {
                    holes.push((index, *key))
                }
                _ => return Ok(false),
            }
        }
        holes.sort_unstable_by_key(|(index, _)| *index);
        let survivor = |row: &(Key, u32)| !pinned.contains_key(&row.0) && !removed.contains(&row.0);
        // Swap-remove from the top.
        let mut cursor = previous.len();
        let mut moved: Vec<(Key, u32, u32)> = Vec::new();
        for &(hole, _) in &holes {
            while cursor > 0 && !survivor(&previous[cursor - 1]) {
                cursor -= 1;
            }
            match cursor.checked_sub(1).map(|at| previous[at]) {
                Some((key, index)) if index > hole => {
                    moved.push((key, index, hole));
                    cursor -= 1;
                }
                _ => break,
            }
        }
        while cursor > 0 && !survivor(&previous[cursor - 1]) {
            cursor -= 1;
        }
        let highest = fixed
            .iter()
            .map(|(_, index)| *index)
            .chain(moved.iter().map(|(_, _, to)| *to))
            .chain(cursor.checked_sub(1).map(|at| previous[at].1))
            .max();
        let keys = self.fresh_in_order(table, pending, pinned);
        let mut added = Vec::with_capacity(keys.len());
        allocate(table, highest, prefix.unwrap_or(0), keys, |key, index| added.push((key, index)))?;
        // The new assignment in index order: a filled hole takes its mover, an emptied row (a hole left open, a mover's
        // old row) is dropped, the fresh rows follow the highest kept index.
        let mut edits: Vec<(usize, Option<(Key, u32)>)> = Vec::with_capacity(holes.len() + moved.len());
        let mut filled = 0usize;
        for &(hole, _) in &holes {
            let mover = moved.get(filled).filter(|(_, _, to)| *to == hole).map(|(key, _, to)| (*key, *to));
            filled += usize::from(mover.is_some());
            edits.push((position(hole), mover));
        }
        for &(_, from, _) in &moved {
            edits.push((position(from), None));
        }
        edits.sort_unstable_by_key(|(at, _)| *at);
        let mut assignment = Vec::with_capacity(previous.len() + added.len() - holes.len());
        let mut copied = 0usize;
        for (at, replacement) in edits {
            assignment.extend_from_slice(&previous[copied..at]);
            assignment.extend(replacement);
            copied = at + 1;
        }
        assignment.extend_from_slice(&previous[copied..]);
        assignment.extend_from_slice(&added);
        debug_assert!(assignment.windows(2).all(|pair| pair[0].1 < pair[1].1));
        for &(index, key) in &holes {
            delta.removed.push((key, index));
            self.indexes.remove(&key);
        }
        for &(key, from, to) in &moved {
            delta.moved.push((key, from, to));
            self.indexes.insert(key, to);
        }
        for &(key, index) in &added {
            delta.added.push((key, index));
            self.indexes.insert(key, index);
        }
        self.tables[table_slot(table)] = Arc::new(assignment);
        delta.tables_touched[table_slot(table)] = true;
        #[cfg(test)]
        REMOVED_BY_DELTA.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        Ok(true)
    }

    /// A table's keys in its fresh order, restricted by `keep`.
    fn order_keys(&self, table: Table, pending: &Pending, keep: impl Fn(&Key) -> bool) -> Vec<Key> {
        match self.params.lead_orders.get(&table) {
            Some(lead) => {
                // Both input lists are unique after their first occurrence.
                // Remember every lead, including excluded ones.
                let mut lead_set = FxHashSet::default();
                lead_set.reserve(lead.len());
                let mut keys: Vec<Key> = lead
                    .iter()
                    .filter(|key| lead_set.insert(**key) && keep(key))
                    .copied()
                    .collect();
                keys.extend(pending.added_order.iter().copied().filter(|key| {
                    key.table() == table
                        && !lead_set.contains(key)
                        && (table != Table::Procedure
                            || matches!(key, Key::ArgumentSource { .. } | Key::Initializer(_)))
                        && keep(key)
                }));
                keys
            }
            None => {
                let mut keys: Vec<Key> = pending
                    .added_order
                    .iter()
                    .copied()
                    .filter(|key| key.table() == table && keep(key))
                    .collect();
                keys.sort_unstable();
                keys.dedup();
                keys
            }
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn number_table(
        &mut self,
        table: Table,
        input: &SessionInput,
        pending: &Pending,
        removed: &FxHashSet<Key>,
        rebuild: bool,
        params_changed: [bool; 8],
        carry_changed: [bool; 8],
        delta: &mut LinkDelta,
    ) -> Result<(), Decline> {
        let slot = table_slot(table);
        let fresh_here = pending.fresh.iter().any(|key| key.table() == table);
        let previous = Arc::clone(&self.tables[slot]);
        let removed_here = removed.iter().any(|key| key.table() == table);
        if !rebuild && !fresh_here && !removed_here && !params_changed[slot] {
            return Ok(());
        }
        let fixed = Arc::clone(&self.params.fixed_by_table[slot]);
        let pinned: FxHashMap<Key, u32> = fixed.iter().copied().collect();
        let prefix = input.reserved_prefixes.get(&table).copied();
        let started = detail_enabled().then(std::time::Instant::now);
        let note = |path: &str, delta: &LinkDelta, before: (usize, usize, usize)| {
            if let Some(started) = started {
                dm_profile::detail_note(format_args!(
                    "detail link.session.number {table:?}: {path}, rows {}, pins {}, added {}, removed {}, moved {}, {:.4}s",
                    previous.len(),
                    fixed.len(),
                    delta.added.len() - before.0,
                    delta.removed.len() - before.1,
                    delta.moved.len() - before.2,
                    started.elapsed().as_secs_f64()
                ));
            }
        };
        let before = (delta.added.len(), delta.removed.len(), delta.moved.len());
        // A changed lead order only orders the fresh keys: the carry of the previous rows reads the pins, the prefix and
        // a supplied order (`carry_changed`).
        if !rebuild && removed_here && !carry_changed[slot] && !input.orders.contains_key(&table) {
            if self.carry_removed(table, &previous, &fixed, &pinned, prefix, pending, removed, delta)? {
                note("removed by delta", delta, before);
                return Ok(());
            }
        }
        if !rebuild && !removed_here && !carry_changed[slot] && !input.orders.contains_key(&table) {
            if let Some(added) = self.append_fresh(table, &previous, &fixed, &pinned, prefix, pending)? {
                // Every previous row keeps its index; the fresh keys follow the highest occupied index.
                let mut assignment = Vec::with_capacity(previous.len() + added.len());
                assignment.extend_from_slice(&previous);
                for &(key, index) in &added {
                    delta.added.push((key, index));
                    self.indexes.insert(key, index);
                    assignment.push((key, index));
                }
                let touched = !added.is_empty();
                if touched {
                    assignment.sort_unstable_by_key(|(_, index)| *index);
                    self.tables[slot] = Arc::new(assignment);
                }
                delta.tables_touched[slot] = touched;
                note("appended", delta, before);
                return Ok(());
            }
        }
        let present = |key: &Key| self.refs.get(key).is_some_and(|refs| *refs > 0);
        let mut assignment: Vec<(Key, u32)> = fixed.iter().copied().collect();
        if let Some(order) = input.orders.get(&table) {
            if input.lead_orders.contains_key(&table) {
                return Err(LinkError::ConflictingOrderModes(table).into());
            }
            let survivors = previous.iter().filter(|(key, _)| present(key)).count();
            let fresh_count = pending.fresh.iter().filter(|key| key.table() == table).count();
            let occupied: FxHashSet<u32> = fixed.iter().map(|(_, index)| *index).collect();
            let mut ordered = Vec::with_capacity(order.len());
            number_by_order(
                table,
                order,
                survivors + fresh_count,
                present,
                |key| pinned.get(key).copied(),
                |index| occupied.contains(&index),
                prefix.unwrap_or(0),
                |key, index| ordered.push((key, index)),
            )?;
            if table == crate::numbering::SLOTTED {
                // Survivors keep their slots; the order gives each slot its position (the full build's rule).
                let rows: Vec<(Key, u32)> =
                    previous.iter().filter(|(key, _)| !pinned.contains_key(key)).copied().collect();
                let (slots, class_order) =
                    crate::numbering::slot_ordered(table, &ordered, &rows, &fixed, present, prefix)?;
                if class_order != self.class_order {
                    delta.class_order_changed = true;
                    self.class_order = class_order;
                }
                assignment = slots;
            } else {
                assignment = ordered;
            }
        } else {
            let rows: Vec<(Key, u32)> = previous
                .iter()
                .filter(|(key, _)| !pinned.contains_key(key))
                .copied()
                .collect();
            let fixed_indexes: Vec<u32> = fixed.iter().map(|(_, index)| *index).collect();
            let carry = carry_table(table, &rows, present, &fixed_indexes, prefix);
            let (pins, keys) = match carry {
                Carry::Pins { pins, .. } => {
                    let kept: FxHashSet<Key> = pins.iter().map(|(key, _)| *key).collect();
                    let keys = self.order_keys(table, pending, |key| {
                        !pinned.contains_key(key) && !kept.contains(key) && present(key)
                    });
                    (pins, keys)
                }
                Carry::Renumber => {
                    let survivors = rows.iter().any(|(key, _)| present(key));
                    if survivors && !rebuild {
                        if input.lead_orders.contains_key(&table) {
                            return Err(Decline::NeedsRebuild(format!(
                                "{table:?} renumbers and its order is the declaration order"
                            )));
                        }
                        let mut keys: Vec<Key> = rows
                            .iter()
                            .map(|(key, _)| *key)
                            .filter(|key| present(key))
                            .chain(pending.fresh.iter().copied().filter(|key| key.table() == table))
                            .filter(|key| !pinned.contains_key(key))
                            .collect();
                        keys.sort_unstable();
                        keys.dedup();
                        (Vec::new(), keys)
                    } else {
                        (Vec::new(), self.order_keys(table, pending, |key| !pinned.contains_key(key) && present(key)))
                    }
                }
            };
            let highest = fixed
                .iter()
                .chain(&pins)
                .map(|(_, index)| *index)
                .max();
            assignment.extend(pins);
            allocate(table, highest, prefix.unwrap_or(0), keys, |key, index| {
                assignment.push((key, index))
            })?;
        }
        // Diff against the previous assignment of the table.
        let mut touched = false;
        let mut current: FxHashSet<Key> = FxHashSet::default();
        // The reverse membership test is only needed for old rows.
        if !previous.is_empty() {
            current.reserve(assignment.len());
        }
        for &(key, index) in &assignment {
            if !previous.is_empty() {
                current.insert(key);
            } else {
                let prior = self.indexes.insert(key, index);
                match prior {
                    None => delta.added.push((key, index)),
                    Some(old) if old != index => delta.moved.push((key, old, index)),
                    Some(_) => continue,
                }
                touched = true;
                continue;
            }
            match self.indexes.get(&key).copied() {
                Some(old) if old == index => {}
                Some(old) => {
                    delta.moved.push((key, old, index));
                    self.indexes.insert(key, index);
                    touched = true;
                }
                None => {
                    delta.added.push((key, index));
                    self.indexes.insert(key, index);
                    touched = true;
                }
            }
        }
        for &(key, index) in previous.iter() {
            if !current.contains(&key) {
                delta.removed.push((key, index));
                self.indexes.remove(&key);
                touched = true;
            }
        }
        if touched || *previous != assignment {
            assignment.sort_unstable_by_key(|(_, index)| *index);
            self.tables[slot] = Arc::new(assignment);
        }
        delta.tables_touched[slot] = touched;
        note(
            if input.orders.contains_key(&table) { "ordered" } else { "carried in full" },
            delta,
            before,
        );
        Ok(())
    }
}

/// `Some(mismatch lines)` comparing a delta build's tables with the full build's (keys, every index, every content,
/// slots). Empty when they agree.
pub fn compare(delta: &LinkTables, full: &LinkTables, limit: usize) -> Vec<String> {
    let mut lines = Vec::new();
    let mut push = |line: String| {
        if lines.len() < limit {
            lines.push(line);
        }
    };
    if delta.len() != full.len() {
        push(format!("key count {} (delta) != {} (full)", delta.len(), full.len()));
    }
    for (key, index) in full.iter_assignments() {
        match delta.index(key) {
            None => push(format!("{key:?}: missing from delta (full {index})")),
            Some(other) if other != index => push(format!("{key:?}: index {other} (delta) != {index} (full)")),
            Some(_) => {}
        }
        if delta.content_value(key) != full.content_value(key) {
            push(format!("{key:?}: content differs"));
        }
    }
    for (key, index) in delta.iter_assignments() {
        if full.index(key).is_none() {
            push(format!("{key:?}: only in delta (index {index})"));
        }
    }
    if delta.slots() != full.slots() {
        push(format!("slots differ ({} delta, {} full)", delta.slots().len(), full.slots().len()));
    }
    if delta.strips_debug_ops() != full.strips_debug_ops() {
        push("strip_debug_ops differs".into());
    }
    if delta.class_order() != full.class_order() {
        let first = (0..delta.len().max(full.len()) as u32)
            .find(|slot| delta.class_position(*slot) != full.class_position(*slot));
        push(format!("class order differs (first slot {first:?})"));
    }
    lines
}

#[cfg(test)]
#[path = "session_tests.rs"]
mod tests;
#[path = "session_store.rs"]
mod store;
pub use store::{rows_digest, SessionParts, StoredContributor, StoredSource};
