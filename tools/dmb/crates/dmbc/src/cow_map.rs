//! A sorted map shared copy-on-write in fixed-size chunks (tools/dmb/doc/incremental_core.md section 20).
//!
//! An input snapshot is copied into a new snapshot on every request (validation, the resource manifest's selection),
//! although nearly every entry is the same. A `CowMap` clone shares every chunk; an insert or a removal copies only the
//! chunk it falls in. Order, lookup, equality and the wire form are a `BTreeMap`'s (serialized as a map), so a snapshot
//! that holds `CowMap`s encodes and compares exactly as before.
use serde::{Deserialize, Deserializer, Serialize, Serializer};
use std::borrow::Borrow;
use std::sync::Arc;

/// Entries per chunk when built in bulk; a chunk splits at twice this.
const CHUNK: usize = 128;

pub(crate) struct CowMap<K, V> {
    chunks: Vec<Arc<Vec<(K, V)>>>,
    len: usize,
}

impl<K, V> Default for CowMap<K, V> {
    fn default() -> Self {
        Self { chunks: Vec::new(), len: 0 }
    }
}

impl<K, V> Clone for CowMap<K, V> {
    fn clone(&self) -> Self {
        Self { chunks: self.chunks.clone(), len: self.len }
    }
}

impl<K: Ord + Clone, V: Clone> CowMap<K, V> {
    pub(crate) fn new() -> Self {
        Self::default()
    }
    pub(crate) fn len(&self) -> usize {
        self.len
    }
    pub(crate) fn is_empty(&self) -> bool {
        self.len == 0
    }
    /// Build from entries in strictly ascending key order.
    fn from_sorted(entries: Vec<(K, V)>) -> Self {
        let len = entries.len();
        let mut chunks = Vec::with_capacity(len.div_ceil(CHUNK));
        let mut entries = entries.into_iter().peekable();
        while entries.peek().is_some() {
            chunks.push(Arc::new(entries.by_ref().take(CHUNK).collect::<Vec<_>>()));
        }
        Self { chunks, len }
    }
    /// The chunk a key belongs in: the first whose last key is not below it (the last chunk past every key).
    fn chunk_of<Q>(&self, key: &Q) -> usize
    where
        K: Borrow<Q>,
        Q: Ord + ?Sized,
    {
        self.chunks
            .partition_point(|chunk| chunk.last().is_some_and(|(last, _)| last.borrow() < key))
    }
    fn find<Q>(&self, key: &Q) -> Option<(usize, usize)>
    where
        K: Borrow<Q>,
        Q: Ord + ?Sized,
    {
        let chunk = self.chunk_of(key);
        let entries = self.chunks.get(chunk)?;
        entries
            .binary_search_by(|(own, _)| own.borrow().cmp(key))
            .ok()
            .map(|at| (chunk, at))
    }
    pub(crate) fn get_key_value<Q>(&self, key: &Q) -> Option<(&K, &V)>
    where
        K: Borrow<Q>,
        Q: Ord + ?Sized,
    {
        self.find(key).map(|(chunk, at)| {
            let (key, value) = &self.chunks[chunk][at];
            (key, value)
        })
    }
    pub(crate) fn get<Q>(&self, key: &Q) -> Option<&V>
    where
        K: Borrow<Q>,
        Q: Ord + ?Sized,
    {
        self.get_key_value(key).map(|(_, value)| value)
    }
    pub(crate) fn contains_key<Q>(&self, key: &Q) -> bool
    where
        K: Borrow<Q>,
        Q: Ord + ?Sized,
    {
        self.find(key).is_some()
    }
    /// Insert or replace; returns the replaced value. Copies only the chunk the key falls in (when it is shared).
    pub(crate) fn insert(&mut self, key: K, value: V) -> Option<V> {
        if self.chunks.is_empty() {
            self.chunks.push(Arc::new(vec![(key, value)]));
            self.len = 1;
            return None;
        }
        let chunk = self.chunk_of(&key).min(self.chunks.len() - 1);
        let entries = Arc::make_mut(&mut self.chunks[chunk]);
        match entries.binary_search_by(|(own, _)| own.cmp(&key)) {
            Ok(at) => return Some(std::mem::replace(&mut entries[at].1, value)),
            Err(at) => entries.insert(at, (key, value)),
        }
        self.len += 1;
        if entries.len() >= 2 * CHUNK {
            let tail = entries.split_off(CHUNK);
            self.chunks.insert(chunk + 1, Arc::new(tail));
        }
        None
    }
    pub(crate) fn remove<Q>(&mut self, key: &Q) -> Option<V>
    where
        K: Borrow<Q>,
        Q: Ord + ?Sized,
    {
        let (chunk, at) = self.find(key)?;
        let entries = Arc::make_mut(&mut self.chunks[chunk]);
        let (_, value) = entries.remove(at);
        if entries.is_empty() {
            self.chunks.remove(chunk);
        }
        self.len -= 1;
        Some(value)
    }
    pub(crate) fn iter(&self) -> Iter<'_, K, V> {
        Iter { chunks: self.chunks.iter(), entries: [].iter() }
    }
    pub(crate) fn keys(&self) -> impl Iterator<Item = &K> + '_ {
        self.iter().map(|(key, _)| key)
    }
    pub(crate) fn values(&self) -> impl Iterator<Item = &V> + '_ {
        self.iter().map(|(_, value)| value)
    }
    /// Chunks two maps hold by the same pointer: how much a clone shared (`DMB_INPUTS_VERIFY` reports it).
    pub(crate) fn shared_chunks(&self, other: &Self) -> usize {
        let held: std::collections::HashSet<*const Vec<(K, V)>> =
            other.chunks.iter().map(Arc::as_ptr).collect();
        self.chunks.iter().filter(|chunk| held.contains(&Arc::as_ptr(chunk))).count()
    }
    pub(crate) fn chunk_count(&self) -> usize {
        self.chunks.len()
    }
}

/// Entries in key order, chunk after chunk.
pub(crate) struct Iter<'a, K, V> {
    chunks: std::slice::Iter<'a, Arc<Vec<(K, V)>>>,
    entries: std::slice::Iter<'a, (K, V)>,
}
impl<'a, K, V> Iterator for Iter<'a, K, V> {
    type Item = (&'a K, &'a V);
    fn next(&mut self) -> Option<Self::Item> {
        loop {
            if let Some((key, value)) = self.entries.next() {
                return Some((key, value));
            }
            self.entries = self.chunks.next()?.iter();
        }
    }
}
impl<'a, K: Ord + Clone, V: Clone> IntoIterator for &'a CowMap<K, V> {
    type Item = (&'a K, &'a V);
    type IntoIter = Iter<'a, K, V>;
    fn into_iter(self) -> Self::IntoIter {
        self.iter()
    }
}

impl<K: Clone, V: Clone> IntoIterator for CowMap<K, V> {
    type Item = (K, V);
    type IntoIter = std::iter::Flatten<std::iter::Map<std::vec::IntoIter<Arc<Vec<(K, V)>>>, fn(Arc<Vec<(K, V)>>) -> Vec<(K, V)>>>;
    /// Owned entries: a chunk held only here is moved, a shared one copied.
    fn into_iter(self) -> Self::IntoIter {
        let owned: fn(Arc<Vec<(K, V)>>) -> Vec<(K, V)> = Arc::unwrap_or_clone;
        self.chunks.into_iter().map(owned).flatten()
    }
}

impl<K: Ord + Clone, V: Clone> FromIterator<(K, V)> for CowMap<K, V> {
    /// A `BTreeMap`'s collection: sorted, the last value of a repeated key kept.
    fn from_iter<I: IntoIterator<Item = (K, V)>>(entries: I) -> Self {
        let mut entries: Vec<(K, V)> = entries.into_iter().collect();
        if entries.windows(2).all(|pair| pair[0].0 < pair[1].0) {
            return Self::from_sorted(entries);
        }
        // Stable sort keeps insertion order among equal keys; keep the last of each.
        entries.sort_by(|a, b| a.0.cmp(&b.0));
        let mut deduped: Vec<(K, V)> = Vec::with_capacity(entries.len());
        for entry in entries {
            match deduped.last_mut() {
                Some(last) if last.0 == entry.0 => *last = entry,
                _ => deduped.push(entry),
            }
        }
        Self::from_sorted(deduped)
    }
}

impl<K: Ord + Clone, V: Clone> Extend<(K, V)> for CowMap<K, V> {
    fn extend<I: IntoIterator<Item = (K, V)>>(&mut self, entries: I) {
        for (key, value) in entries {
            self.insert(key, value);
        }
    }
}

impl<K: Ord + Clone, V: Clone, Q: Ord + ?Sized> std::ops::Index<&Q> for CowMap<K, V>
where
    K: Borrow<Q>,
{
    type Output = V;
    fn index(&self, key: &Q) -> &V {
        self.get(key).expect("no entry found for key")
    }
}

impl<K: PartialEq, V: PartialEq> PartialEq for CowMap<K, V> {
    fn eq(&self, other: &Self) -> bool {
        if self.len != other.len {
            return false;
        }
        // Chunks shared by pointer at the same place are equal without a look; the rest entry by entry.
        if self.chunks.len() == other.chunks.len()
            && self
                .chunks
                .iter()
                .zip(&other.chunks)
                .all(|(a, b)| Arc::ptr_eq(a, b) || a.as_slice() == b.as_slice())
        {
            return true;
        }
        self.chunks
            .iter()
            .flat_map(|chunk| chunk.iter())
            .eq(other.chunks.iter().flat_map(|chunk| chunk.iter()))
    }
}
impl<K: Eq, V: Eq> Eq for CowMap<K, V> {}

impl<K: std::fmt::Debug, V: std::fmt::Debug> std::fmt::Debug for CowMap<K, V> {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_map()
            .entries(self.chunks.iter().flat_map(|chunk| chunk.iter().map(|(key, value)| (key, value))))
            .finish()
    }
}

impl<K: Serialize, V: Serialize> Serialize for CowMap<K, V> {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        // An exact length up front: a length-prefixed wire format (dm_wire) refuses a map of unknown length.
        use serde::ser::SerializeMap;
        let mut map = serializer.serialize_map(Some(self.len))?;
        for (key, value) in self.chunks.iter().flat_map(|chunk| chunk.iter()) {
            map.serialize_entry(key, value)?;
        }
        map.end()
    }
}
impl<'de, K: Deserialize<'de> + Ord + Clone, V: Deserialize<'de> + Clone> Deserialize<'de> for CowMap<K, V> {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        // A map on the wire, as a `BTreeMap` would decode it.
        let map = std::collections::BTreeMap::<K, V>::deserialize(deserializer)?;
        Ok(Self::from_sorted(map.into_iter().collect()))
    }
}

/// A sorted set shared copy-on-write in chunks (`CowMap` with no values); a sequence on the wire, like a `BTreeSet`.
#[derive(Clone, Default, PartialEq, Eq)]
pub(crate) struct CowSet<K>(CowMap<K, ()>);

impl<K: Ord + Clone> CowSet<K> {
    pub(crate) fn new() -> Self {
        Self(CowMap::new())
    }
    pub(crate) fn len(&self) -> usize {
        self.0.len()
    }
    pub(crate) fn is_empty(&self) -> bool {
        self.0.is_empty()
    }
    pub(crate) fn contains<Q>(&self, key: &Q) -> bool
    where
        K: Borrow<Q>,
        Q: Ord + ?Sized,
    {
        self.0.contains_key(key)
    }
    /// True when the key was not held.
    pub(crate) fn insert(&mut self, key: K) -> bool {
        self.0.insert(key, ()).is_none()
    }
    pub(crate) fn remove<Q>(&mut self, key: &Q) -> bool
    where
        K: Borrow<Q>,
        Q: Ord + ?Sized,
    {
        self.0.remove(key).is_some()
    }
    pub(crate) fn iter(&self) -> impl Iterator<Item = &K> + '_ {
        self.0.keys()
    }
    pub(crate) fn shared_chunks(&self, other: &Self) -> usize {
        self.0.shared_chunks(&other.0)
    }
    pub(crate) fn chunk_count(&self) -> usize {
        self.0.chunk_count()
    }
}
impl<K: Ord + Clone> FromIterator<K> for CowSet<K> {
    fn from_iter<I: IntoIterator<Item = K>>(keys: I) -> Self {
        Self(keys.into_iter().map(|key| (key, ())).collect())
    }
}
impl<K: Ord + Clone> Extend<K> for CowSet<K> {
    fn extend<I: IntoIterator<Item = K>>(&mut self, keys: I) {
        for key in keys {
            self.insert(key);
        }
    }
}
impl<'a, K: Ord + Clone> IntoIterator for &'a CowSet<K> {
    type Item = &'a K;
    type IntoIter = Box<dyn Iterator<Item = &'a K> + 'a>;
    fn into_iter(self) -> Self::IntoIter {
        Box::new(self.iter())
    }
}
impl<K: std::fmt::Debug> std::fmt::Debug for CowSet<K> {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.debug_set().entries(self.0.chunks.iter().flat_map(|chunk| chunk.iter().map(|(key, _)| key))).finish()
    }
}
impl<K: Serialize> Serialize for CowSet<K> {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        use serde::ser::SerializeSeq;
        let mut seq = serializer.serialize_seq(Some(self.0.len))?;
        for (key, _) in self.0.chunks.iter().flat_map(|chunk| chunk.iter()) {
            seq.serialize_element(key)?;
        }
        seq.end()
    }
}
impl<'de, K: Deserialize<'de> + Ord + Clone> Deserialize<'de> for CowSet<K> {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let set = std::collections::BTreeSet::<K>::deserialize(deserializer)?;
        Ok(Self(CowMap::from_sorted(set.into_iter().map(|key| (key, ())).collect())))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeMap;

    #[test]
    fn behaves_as_a_btree_map_under_inserts_and_removals() {
        let mut model = BTreeMap::new();
        let mut map = CowMap::new();
        let mut seed = 0x2545_f491_4f6c_dd1du64;
        for step in 0..20_000u32 {
            seed ^= seed << 13;
            seed ^= seed >> 7;
            seed ^= seed << 17;
            let key = (seed % 3_000) as u32;
            if seed % 5 == 0 {
                assert_eq!(map.remove(&key), model.remove(&key), "remove {key} at {step}");
            } else {
                assert_eq!(map.insert(key, step), model.insert(key, step), "insert {key} at {step}");
            }
            assert_eq!(map.len(), model.len());
        }
        assert!(map.iter().map(|(k, v)| (*k, *v)).eq(model.iter().map(|(k, v)| (*k, *v))));
        for key in 0..3_000u32 {
            assert_eq!(map.get(&key), model.get(&key));
        }
        let rebuilt: CowMap<u32, u32> = model.clone().into_iter().collect();
        assert!(rebuilt == map);
    }

    #[test]
    fn a_clone_shares_every_chunk_until_one_is_written() {
        let map: CowMap<u32, u32> = (0..10_000).map(|key| (key, key)).collect();
        let mut copy = map.clone();
        assert_eq!(copy.shared_chunks(&map), map.chunk_count());
        copy.insert(5_000, 0);
        assert_eq!(copy.shared_chunks(&map), map.chunk_count() - 1);
        assert!(copy != map);
        copy.insert(5_000, 5_000);
        assert!(copy == map);
    }

    #[test]
    fn collecting_keeps_the_last_value_of_a_repeated_key() {
        let map: CowMap<u32, &str> = vec![(2, "a"), (1, "b"), (2, "c")].into_iter().collect();
        assert_eq!(map.iter().map(|(k, v)| (*k, *v)).collect::<Vec<_>>(), vec![(1, "b"), (2, "c")]);
    }

    #[test]
    fn the_wire_form_is_a_btree_maps() {
        let model: BTreeMap<String, u32> = (0..500).map(|key| (format!("p{key:04}"), key)).collect();
        let map: CowMap<String, u32> = model.clone().into_iter().collect();
        let encoded = serde_json::to_vec(&map).unwrap();
        assert_eq!(encoded, serde_json::to_vec(&model).unwrap());
        let decoded: CowMap<String, u32> = serde_json::from_slice(&encoded).unwrap();
        assert!(decoded == map);
        let set: CowSet<String> = model.keys().cloned().collect();
        let encoded = serde_json::to_vec(&set).unwrap();
        let keys: std::collections::BTreeSet<String> = model.keys().cloned().collect();
        assert_eq!(encoded, serde_json::to_vec(&keys).unwrap());
        // The length-prefixed session wire too, byte for byte.
        let wire = dm_wire::encode(1, &map).unwrap();
        assert_eq!(wire, dm_wire::encode(1, &model).unwrap());
        let decoded: CowMap<String, u32> = dm_wire::decode(1, &wire, dm_wire::MAX_BYTES).unwrap();
        assert!(decoded == map);
        assert_eq!(dm_wire::encode(2, &set).unwrap(), dm_wire::encode(2, &keys).unwrap());
    }
}
