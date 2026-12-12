//! The link session as stored parts (doc `incremental_core.md`, "The restore that closes the gap", item 1): what a new
//! process reads back so its first request applies a delta to the session a previous process left, instead of adding
//! every contributor's rows again.
//!
//! The parts are flat and position-indexed: one sorted key column and parallel columns for each key's index, count and
//! content, so a reader decodes them in bulk. Content is stored as canonical bytes (equality of `EntryContent` is
//! canonical, so a restored key compares with a current contributor's content exactly as the live session compares).
//! Each contributor is stored as the positions of the rows it added, with the digest its source stated
//! (`ContributorSource::stored_digest`). A restored contributor is a `StoredSource`: a current source with the same digest
//! is clean without its rows being walked; any other is diffed against the stored rows, as a live session diffs.
//! Nothing here trusts the parts: `LinkSession::from_parts` checks every position and count, and the caller checks the
//! file's identity and digests before it gets here.
use super::*;

/// No index, count or content at this key position.
const NONE: u32 = u32::MAX;

/// A contributor read back from stored parts: the rows it added and the digest its source stated.
pub struct StoredSource {
    digest: Option<u128>,
    entries: Vec<Entry>,
    spellings: Vec<(SymbolId, Arc<[u8]>)>,
    slots: Vec<SlotAlias>,
}
impl ContributorSource for StoredSource {
    fn rows(&self, rows: &mut LinkInventory) {
        rows.entries.extend(self.entries.iter().cloned());
        rows.spellings.extend(self.spellings.iter().cloned());
        rows.slots.extend(self.slots.iter().copied());
    }
    fn same_as(&self, previous: &dyn ContributorSource) -> bool {
        self.digest.is_some() && previous.stored_digest() == self.digest
    }
    fn as_any(&self) -> &dyn Any {
        self
    }
    fn row_slices(&self) -> Option<RowSlices<'_>> {
        Some(RowSlices {
            entries: &self.entries,
            spellings: &self.spellings,
            slots: &self.slots,
        })
    }
    fn stored_digest(&self) -> Option<u128> {
        self.digest
    }
}

/// Whether the current source `new` adds exactly the rows `previous` added. A restored previous source is compared by the
/// digest both state (the current source's own `same_as` knows nothing of stored sources); any other by `same_as`.
pub(super) fn same_source(new: &dyn ContributorSource, previous: &dyn ContributorSource) -> bool {
    match previous.as_any().downcast_ref::<StoredSource>() {
        Some(stored) => stored.digest.is_some() && new.stored_digest() == stored.digest,
        None => new.same_as(previous),
    }
}

/// A digest of exactly the rows `source` adds (`ContributorSource::rows`, in replay order): for a source whose rows are cheap
/// to read (a string or list contributor, a base section, an initializer), stated as its `stored_digest`, so a restored
/// session takes it as clean without diffing it. Equal rows give equal digests; the digest is compared only between
/// processes of one compiler (the stored session is keyed by the compiler policy), so `Hash` of a key is a stable encoding.
pub fn rows_digest(source: &dyn ContributorSource) -> u128 {
    if let Some(rows) = source.row_slices() {
        return digest(rows.entries.iter(), rows.spellings.iter().map(|(id, bytes)| (*id, bytes)), rows.slots.iter());
    }
    let mut rows = LinkInventory::default();
    source.rows(&mut rows);
    digest(rows.entry_iter(), rows.spelling_iter(), rows.slot_iter())
}

fn digest<'a, E: std::borrow::Borrow<Entry>>(
    rows: impl Iterator<Item = E>,
    names: impl Iterator<Item = (SymbolId, &'a Arc<[u8]>)>,
    aliases: impl Iterator<Item = &'a SlotAlias>,
) -> u128 {
    use std::hash::{Hash, Hasher};
    struct Feed<'a>(&'a mut xxhash_rust::xxh3::Xxh3);
    impl Hasher for Feed<'_> {
        fn write(&mut self, bytes: &[u8]) {
            self.0.update(bytes);
        }
        fn finish(&self) -> u64 {
            unreachable!("only fed")
        }
    }
    let mut hash = xxhash_rust::xxh3::Xxh3::new();
    hash.update(b"dm-link-rows-v1\0");
    let mut content = Vec::new();
    let mut entries = 0u64;
    for row in rows {
        let entry = row.borrow();
        entries += 1;
        entry.key.hash(&mut Feed(&mut hash));
        let bytes = match entry.content.materialized_bytes() {
            Some(bytes) => bytes.as_ref(),
            None => {
                content.clear();
                entry.content.append_canonical(&mut content);
                content.as_slice()
            }
        };
        hash.update(&(bytes.len() as u64).to_le_bytes());
        hash.update(bytes);
    }
    hash.update(&entries.to_le_bytes());
    let mut spellings = 0u64;
    for (id, bytes) in names {
        spellings += 1;
        hash.update(&id.bits().to_le_bytes());
        hash.update(&(bytes.len() as u64).to_le_bytes());
        hash.update(bytes);
    }
    hash.update(&spellings.to_le_bytes());
    let mut slots = 0u64;
    for slot in aliases {
        slots += 1;
        for id in [slot.symbol, slot.owner, slot.name] {
            hash.update(&id.bits().to_le_bytes());
        }
    }
    hash.update(&slots.to_le_bytes());
    hash.digest128()
}

/// One stored contributor: its id, its source's digest, and its rows as positions in the parts' columns.
#[derive(Clone, Debug, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct StoredContributor {
    pub id: Option<ContributorId>,
    pub digest: Option<u128>,
    /// Key positions of its entries, in replay order (the content is the key's).
    pub entries: Vec<u32>,
    /// Spelling positions, in replay order (the bytes are the spelling's).
    pub spellings: Vec<u32>,
    pub slots: Vec<(SymbolId, SymbolId, SymbolId)>,
}

/// A link session's state, flat. The byte blobs (`content`, `spelling_bytes`) are left out of serde: a writer stores them
/// raw, beside the encoded rest.
#[derive(Clone, Debug, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct SessionParts {
    /// Every key the session numbers or counts, sorted.
    pub keys: Vec<Key>,
    pub indexes: Vec<u32>,
    pub refs: Vec<u32>,
    /// Each key's content length in `content` (`NONE`: no content).
    pub content_lengths: Vec<u32>,
    #[serde(skip)]
    pub content: Vec<u8>,
    pub spelling_ids: Vec<SymbolId>,
    pub spelling_refs: Vec<u32>,
    pub spelling_lengths: Vec<u32>,
    #[serde(skip)]
    pub spelling_bytes: Vec<u8>,
    pub symbol_uses: Vec<(SymbolId, u32)>,
    pub slots: Vec<(SymbolId, (SymbolId, SymbolId), u32)>,
    pub slot_targets: Vec<((SymbolId, SymbolId), u32)>,
    /// Each table's assignment in index order, as (key position, index).
    pub tables: Vec<Vec<(u32, u32)>>,
    pub methods: u64,
    pub fixed: Vec<(Key, u32)>,
    pub orders: BTreeMap<Table, Vec<Key>>,
    pub lead_orders: BTreeMap<Table, Vec<Key>>,
    pub reserved_prefixes: BTreeMap<Table, u32>,
    pub class_order: Option<Vec<u32>>,
    pub strip_debug_ops: bool,
    pub generation: u64,
    /// The last applied request's contributors, in its replay order.
    pub contributors: Vec<StoredContributor>,
}

fn sorted<K: Ord + Copy, V: Copy>(map: &ShardedMap<K, V>) -> Vec<(K, V)>
where
    K: std::hash::Hash + Eq,
{
    let mut all: Vec<(K, V)> = map.iter().map(|(key, value)| (*key, *value)).collect();
    all.sort_unstable_by_key(|(key, _)| *key);
    all
}

impl LinkSession {
    /// The session's state as stored parts. Reads every contributor's rows (off the request path: the caller stores a
    /// snapshot, `LinkSession::clone`, on a thread of its own). `None` when the state is not one a request left whole (a
    /// held row whose key or spelling the session does not count).
    pub fn to_parts(&self) -> Option<SessionParts> {
        self.to_parts_until(&|| false)
    }
    /// `to_parts`, given up (`None`) as soon as `stop` answers true: a background writer stops when a request arrives.
    pub fn to_parts_until(&self, stop: &dyn Fn() -> bool) -> Option<SessionParts> {
        if stop() {
            return None;
        }
        let mut keys = Vec::with_capacity(self.indexes.len() + self.refs.len());
        keys.extend(self.indexes.keys().chain(self.refs.keys()).copied());
        keys.sort_unstable();
        keys.dedup();
        if stop() {
            return None;
        }
        // Borrow the sorted keys. A second copy of every full Key dominates the position map.
        let position: FxHashMap<&Key, u32> = keys.iter().enumerate().map(|(at, key)| (key, at as u32)).collect();
        let mut parts = SessionParts {
            indexes: Vec::with_capacity(keys.len()),
            refs: Vec::with_capacity(keys.len()),
            content_lengths: Vec::with_capacity(keys.len()),
            spelling_ids: Vec::with_capacity(self.spellings.len()),
            spelling_refs: Vec::with_capacity(self.spellings.len()),
            spelling_lengths: Vec::with_capacity(self.spellings.len()),
            contributors: Vec::with_capacity(self.order.len()),
            ..SessionParts::default()
        };
        for (at, key) in keys.iter().enumerate() {
            if at % 4096 == 0 && stop() {
                return None;
            }
            parts.indexes.push(self.indexes.get(key).copied().unwrap_or(NONE));
            parts.refs.push(self.refs.get(key).copied().unwrap_or(NONE));
            match self.content.get(key) {
                Some(content) => {
                    let start = parts.content.len();
                    content.append_canonical(&mut parts.content);
                    parts.content_lengths.push(u32::try_from(parts.content.len() - start).ok()?);
                }
                None => parts.content_lengths.push(NONE),
            }
        }
        let mut spellings = Vec::with_capacity(self.spellings.len());
        spellings.extend(self.spellings.iter());
        spellings.sort_unstable_by_key(|(id, _)| **id);
        let mut spelling_position = FxHashMap::with_capacity_and_hasher(spellings.len(), Default::default());
        for (at, (id, (bytes, refs))) in spellings.into_iter().enumerate() {
            if at % 4096 == 0 && stop() {
                return None;
            }
            spelling_position.insert(*id, at as u32);
            parts.spelling_ids.push(*id);
            parts.spelling_refs.push(*refs);
            parts.spelling_lengths.push(u32::try_from(bytes.len()).ok()?);
            parts.spelling_bytes.extend_from_slice(bytes);
        }
        parts.symbol_uses = sorted(&self.symbol_uses);
        let mut slots: Vec<(SymbolId, (SymbolId, SymbolId), u32)> =
            self.slots.iter().map(|(symbol, (target, refs))| (*symbol, *target, *refs)).collect();
        slots.sort_unstable_by_key(|(symbol, _, _)| *symbol);
        parts.slots = slots;
        parts.slot_targets = sorted(&self.slot_targets);
        for table in &self.tables {
            let mut rows = Vec::with_capacity(table.len());
            for (at, (key, index)) in table.iter().enumerate() {
                if at % 4096 == 0 && stop() {
                    return None;
                }
                rows.push((*position.get(key)?, *index));
            }
            parts.tables.push(rows);
        }
        parts.methods = self.methods as u64;
        parts.fixed = self.params.fixed.as_ref().clone();
        parts.orders = self.params.orders.as_ref().clone();
        parts.lead_orders = self.params.lead_orders.as_ref().clone();
        parts.reserved_prefixes = self.params.reserved_prefixes.clone();
        parts.class_order = self.class_order.as_ref().map(|order| order.to_vec());
        parts.strip_debug_ops = self.strip_debug_ops;
        parts.generation = self.generation;
        for (at, contributor) in self.order.iter().enumerate() {
            if at % 1024 == 0 && stop() {
                return None;
            }
            let source = self.contributors.get(&contributor.id)?;
            let mut stored = StoredContributor {
                id: Some(contributor.id),
                digest: source.stored_digest(),
                ..StoredContributor::default()
            };
            if let Some(rows) = source.row_slices() {
                // A restored source or a base section already owns its flat rows.
                stored.entries.reserve_exact(rows.entries.len());
                for entry in rows.entries {
                    stored.entries.push(*position.get(&entry.key)?);
                }
                stored.spellings.reserve_exact(rows.spellings.len());
                for (id, _) in rows.spellings {
                    stored.spellings.push(*spelling_position.get(id)?);
                }
                stored.slots = rows.slots.iter().map(|slot| (slot.symbol, slot.owner, slot.name)).collect();
            } else {
                let mut inventory = LinkInventory::default();
                source.rows(&mut inventory);
                for entry in inventory.entry_iter() {
                    stored.entries.push(*position.get(&entry.key)?);
                }
                for (id, _) in inventory.spelling_iter() {
                    stored.spellings.push(*spelling_position.get(&id)?);
                }
                stored.slots = inventory.slot_iter().map(|slot| (slot.symbol, slot.owner, slot.name)).collect();
            }
            parts.contributors.push(stored);
        }
        drop(position);
        parts.keys = keys;
        Some(parts)
    }

    /// The session stored as `parts`, with every contributor a `StoredSource`. Checks every position, length and count;
    /// `Err` names the first inconsistency (the caller then builds the session from its contributors, as without parts).
    pub fn from_parts(mut parts: SessionParts) -> Result<Self, String> {
        let count = parts.keys.len();
        if parts.indexes.len() != count || parts.refs.len() != count || parts.content_lengths.len() != count {
            return Err("key columns of different lengths".into());
        }
        if parts.keys.windows(2).any(|pair| pair[0] >= pair[1]) {
            return Err("keys not sorted".into());
        }
        if parts.tables.len() != TABLES.len() {
            return Err("table count differs".into());
        }
        let mut contents: Vec<Option<EntryContent>> = Vec::with_capacity(count);
        let mut through = 0usize;
        for length in &parts.content_lengths {
            if *length == NONE {
                contents.push(None);
                continue;
            }
            let end = through.checked_add(*length as usize).filter(|end| *end <= parts.content.len()).ok_or("content past its blob")?;
            contents.push(Some(EntryContent::from(&parts.content[through..end])));
            through = end;
        }
        if through != parts.content.len() {
            return Err("content blob longer than its lengths".into());
        }
        // EntryContent now owns the bytes. Release the large input before allocating the maps.
        drop(parts.content);
        drop(parts.content_lengths);
        let spelling_count = parts.spelling_ids.len();
        if parts.spelling_refs.len() != spelling_count || parts.spelling_lengths.len() != spelling_count {
            return Err("spelling columns of different lengths".into());
        }
        let mut spellings: Vec<Arc<[u8]>> = Vec::with_capacity(spelling_count);
        let mut through = 0usize;
        for ((id, length), refs) in parts.spelling_ids.iter().zip(&parts.spelling_lengths).zip(&parts.spelling_refs) {
            let end = through
                .checked_add(*length as usize)
                .filter(|end| *end <= parts.spelling_bytes.len())
                .ok_or("spelling past its blob")?;
            let bytes = &parts.spelling_bytes[through..end];
            if *refs == 0 {
                return Err("stored spelling without references".into());
            }
            if SymbolId::of_bytes(bytes) != *id {
                return Err(format!("spelling {id:?} does not spell its id"));
            }
            spellings.push(Arc::from(bytes));
            through = end;
        }
        if through != parts.spelling_bytes.len() {
            return Err("spelling blob longer than its lengths".into());
        }
        drop(parts.spelling_bytes);
        drop(parts.spelling_lengths);
        let mut session = Self::default();
        // Size all three maps by shard from the dense columns. No intermediate
        // Vec<(Key, ...)> or rehashing of partially filled shards on restore.
        let mut indexes = session.indexes.shards_mut();
        let mut refs = session.refs.shards_mut();
        let mut content = session.content.shards_mut();
        let mut sizes = vec![(0usize, 0usize); indexes.len()];
        for (at, key) in parts.keys.iter().enumerate() {
            let size = &mut sizes[crate::sharded::shard_of(key)];
            size.0 += usize::from(parts.indexes[at] != NONE);
            size.1 += usize::from(parts.refs[at] != NONE);
        }
        for (shard, (assigned, held)) in sizes.into_iter().enumerate() {
            indexes[shard].reserve(assigned);
            refs[shard].reserve(held);
            content[shard].reserve(held);
        }
        for (at, key) in parts.keys.iter().enumerate() {
            let shard = crate::sharded::shard_of(key);
            if parts.indexes[at] != NONE {
                indexes[shard].insert(*key, parts.indexes[at]);
            }
            if parts.refs[at] == 0 {
                return Err("stored key counts differ from the stored rows".into());
            }
            if parts.refs[at] != NONE {
                refs[shard].insert(*key, parts.refs[at]);
                let held = contents[at].clone().ok_or_else(|| format!("{key:?} is counted without content"))?;
                content[shard].insert(*key, held);
            } else if contents[at].is_some() {
                return Err(format!("{key:?} has content and no count"));
            }
        }
        session.indexes.recount();
        session.refs.recount();
        session.content.recount();
        session.spellings = parts
            .spelling_ids
            .iter()
            .zip(&spellings)
            .zip(&parts.spelling_refs)
            .map(|((id, bytes), refs)| (*id, (Arc::clone(bytes), *refs)))
            .collect();
        session.symbol_uses = parts.symbol_uses.iter().copied().collect();
        session.slots = parts.slots.iter().map(|(symbol, target, refs)| (*symbol, (*target, *refs))).collect();
        session.slot_targets = parts.slot_targets.iter().copied().collect();
        session.slots_view = Arc::new(parts.slots.iter().map(|(symbol, target, _)| (*symbol, *target)).collect());
        let mut tables: [Arc<Vec<(Key, u32)>>; 8] = Default::default();
        for (slot, rows) in parts.tables.iter().enumerate() {
            let mut table = Vec::with_capacity(rows.len());
            for (at, index) in rows {
                let key = *parts.keys.get(*at as usize).ok_or("table row past the keys")?;
                if table_slot(key.table()) != slot || parts.indexes[*at as usize] != *index {
                    return Err(format!("table row {key:?} at {index} is not the key's assignment"));
                }
                table.push((key, *index));
            }
            if table.windows(2).any(|pair| pair[0].1 >= pair[1].1) {
                return Err("a table is not in index order".into());
            }
            tables[slot] = Arc::new(table);
        }
        drop(parts.tables);
        session.tables = tables;
        session.methods = usize::try_from(parts.methods).map_err(|_| "method count")?;
        let mut fixed_by_table: [Vec<(Key, u32)>; 8] = Default::default();
        for (key, index) in &parts.fixed {
            fixed_by_table[table_slot(key.table())].push((*key, *index));
        }
        session.params = Params {
            fixed: Arc::new(parts.fixed),
            fixed_by_table: fixed_by_table.map(Arc::new),
            orders: Arc::new(parts.orders),
            lead_orders: Arc::new(parts.lead_orders),
            reserved_prefixes: parts.reserved_prefixes,
        };
        session.class_order = parts.class_order.map(Arc::from);
        session.strip_debug_ops = parts.strip_debug_ops;
        session.generation = parts.generation;
        drop(parts.indexes);
        // Validate while decoding. Flattened positions address the original count
        // columns directly. This avoids rebuilding inventories and hashing every key
        // a second time. The session already owns copies of the original counts.
        if session.spellings.len() != spelling_count {
            return Err("duplicate stored spelling".into());
        }
        if session.slots.len() != parts.slots.len() || session.slot_targets.len() != parts.slot_targets.len() {
            return Err("duplicate stored slot or target".into());
        }
        // Targets can linger at zero after their last alias leaves. Aliases cannot.
        let mut targets: FxHashMap<_, _> = parts.slot_targets.into_iter().collect();
        for (_, (owner, name), refs) in &parts.slots {
            if *refs == 0 || session.refs.get(&Key::Variable { owner: *owner, name: *name }).is_none() {
                return Err("stored slot without references or a live variable".into());
            }
            let remaining = targets.get_mut(&(*owner, *name)).ok_or("missing stored slot target")?;
            *remaining = remaining.checked_sub(*refs).ok_or("stored slot target count too low")?;
        }
        if targets.into_values().any(|remaining| remaining != 0) {
            return Err("stored slot target count too high".into());
        }
        let mut slot_counts: FxHashMap<_, _> = parts.slots.into_iter().map(|(symbol, target, refs)| (symbol, (target, refs))).collect();
        let mut order = Vec::with_capacity(parts.contributors.len());
        for stored in parts.contributors {
            let id = stored.id.ok_or("a contributor without an id")?;
            let mut entries = Vec::with_capacity(stored.entries.len());
            for at in &stored.entries {
                let at = *at as usize;
                let key = *parts.keys.get(at).ok_or("a contributor row past the keys")?;
                let content = contents[at].clone().ok_or_else(|| format!("{key:?} is held without content"))?;
                parts.refs[at] = parts.refs[at].checked_sub(1).ok_or("stored key counts differ from the stored rows")?;
                entries.push(Entry { key, content });
            }
            let mut spelled = Vec::with_capacity(stored.spellings.len());
            for at in &stored.spellings {
                let at = *at as usize;
                let bytes = spellings.get(at).ok_or("a contributor spelling past the spellings")?;
                parts.spelling_refs[at] = parts.spelling_refs[at].checked_sub(1).ok_or("stored spelling counts differ from the stored rows")?;
                spelled.push((parts.spelling_ids[at], Arc::clone(bytes)));
            }
            let mut slots = Vec::with_capacity(stored.slots.len());
            for (symbol, owner, name) in stored.slots {
                let (target, remaining) = slot_counts.get_mut(&symbol).ok_or("missing stored slot")?;
                if *target != (owner, name) {
                    return Err("stored slot target differs from the stored rows".into());
                }
                *remaining = remaining.checked_sub(1).ok_or("stored slot count too low")?;
                slots.push(SlotAlias { symbol, owner, name });
            }
            let source: Arc<dyn ContributorSource> = Arc::new(StoredSource { digest: stored.digest, entries, spellings: spelled, slots });
            if session.contributors.insert(id, Arc::clone(&source)).is_some() {
                return Err(format!("contributor {id:?} stored twice"));
            }
            order.push(Contributor { id, source });
        }
        session.order = order.into();
        session.bindings = Some(BindingTables::from_session(session.indexes.clone(), Arc::clone(&session.slots_view)));
        if parts.refs.iter().any(|&n| n != NONE && n != 0) {
            return Err("stored key counts differ from the stored rows".into());
        }
        if parts.spelling_refs.iter().any(|&n| n != 0) {
            return Err("stored spelling counts differ from the stored rows".into());
        }
        if slot_counts.into_values().any(|(_, remaining)| remaining != 0) {
            return Err("stored slot counts differ from the stored rows".into());
        }
        Ok(session)
    }
}
