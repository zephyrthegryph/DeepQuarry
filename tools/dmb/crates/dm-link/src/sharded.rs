//! A hash map split into a fixed number of shards, each behind its own `Arc`.
//!
//! Cloning the map clones the shard handles only (one `Arc` increment per shard), so a link session can hand an
//! immutable snapshot to a request's `LinkTables` and keep mutating its own copy: a write copies only the shard it
//! touches when that shard is still shared with a snapshot (`Arc::make_mut`). Restoring a snapshot is how a
//! session rolls a request back. Shards are selected by a fixed (Fx) hash, so the shard of a key never depends
//! on the process.
use std::{
    collections::HashMap,
    hash::{BuildHasherDefault, Hash, Hasher},
    sync::Arc,
};

/// The rustc `FxHasher`: one multiply and rotate per word. Keys here are already well-distributed hash ids.
#[derive(Default, Clone, Copy)]
pub struct FxHasher {
    hash: u64,
}
const SEED: u64 = 0x51_7c_c1_b7_27_22_0a_95;
impl FxHasher {
    #[inline]
    fn add(&mut self, word: u64) {
        self.hash = (self.hash.rotate_left(5) ^ word).wrapping_mul(SEED);
    }
}
impl Hasher for FxHasher {
    #[inline]
    fn write(&mut self, bytes: &[u8]) {
        let mut chunks = bytes.chunks_exact(8);
        for chunk in &mut chunks {
            self.add(u64::from_le_bytes(chunk.try_into().expect("eight bytes")));
        }
        for &byte in chunks.remainder() {
            self.add(u64::from(byte));
        }
    }
    #[inline]
    fn write_u8(&mut self, value: u8) {
        self.add(u64::from(value));
    }
    #[inline]
    fn write_u16(&mut self, value: u16) {
        self.add(u64::from(value));
    }
    #[inline]
    fn write_u32(&mut self, value: u32) {
        self.add(u64::from(value));
    }
    #[inline]
    fn write_u64(&mut self, value: u64) {
        self.add(value);
    }
    #[inline]
    fn write_u128(&mut self, value: u128) {
        self.add(value as u64);
        self.add((value >> 64) as u64);
    }
    #[inline]
    fn write_usize(&mut self, value: usize) {
        self.add(value as u64);
    }
    #[inline]
    fn finish(&self) -> u64 {
        self.hash
    }
}
pub type FxBuild = BuildHasherDefault<FxHasher>;
pub type FxHashMap<K, V> = HashMap<K, V, FxBuild>;
pub type FxHashSet<K> = std::collections::HashSet<K, FxBuild>;

const SHARDS: usize = 256;

#[derive(Debug)]
pub struct ShardedMap<K, V> {
    shards: Vec<Arc<FxHashMap<K, V>>>,
    len: usize,
}
impl<K, V> Clone for ShardedMap<K, V> {
    fn clone(&self) -> Self {
        Self {
            shards: self.shards.clone(),
            len: self.len,
        }
    }
}
impl<K: Hash + Eq + Clone, V: Clone> Default for ShardedMap<K, V> {
    fn default() -> Self {
        Self {
            shards: (0..SHARDS).map(|_| Arc::new(FxHashMap::default())).collect(),
            len: 0,
        }
    }
}
#[inline]
pub(crate) fn shard_of<K: Hash>(key: &K) -> usize {
    let mut hasher = FxHasher::default();
    key.hash(&mut hasher);
    // The high bits mix best after the final multiply.
    (hasher.finish() >> 56) as usize % SHARDS
}
impl<K: Hash + Eq + Clone, V: Clone> ShardedMap<K, V> {
    pub fn len(&self) -> usize {
        self.len
    }
    /// Every shard, writable (copied first where a snapshot shares it), in shard order: `shard_of(key)` is a key's place.
    /// The caller fills disjoint shards from several threads, then calls `recount`.
    pub(crate) fn shards_mut(&mut self) -> Vec<&mut FxHashMap<K, V>> {
        self.shards.iter_mut().map(Arc::make_mut).collect()
    }
    /// Count the entries again after `shards_mut` writes.
    pub(crate) fn recount(&mut self) {
        self.len = self.shards.iter().map(|shard| shard.len()).sum();
    }
    pub(crate) const SHARDS: usize = SHARDS;
    pub fn is_empty(&self) -> bool {
        self.len == 0
    }
    #[inline]
    pub fn get(&self, key: &K) -> Option<&V> {
        self.shards[shard_of(key)].get(key)
    }
    #[inline]
    pub fn contains_key(&self, key: &K) -> bool {
        self.shards[shard_of(key)].contains_key(key)
    }
    pub fn insert(&mut self, key: K, value: V) -> Option<V> {
        let shard = Arc::make_mut(&mut self.shards[shard_of(&key)]);
        let previous = shard.insert(key, value);
        if previous.is_none() {
            self.len += 1;
        }
        previous
    }
    pub fn remove(&mut self, key: &K) -> Option<V> {
        let index = shard_of(key);
        if !self.shards[index].contains_key(key) {
            return None;
        }
        let previous = Arc::make_mut(&mut self.shards[index]).remove(key);
        if previous.is_some() {
            self.len -= 1;
        }
        previous
    }
    /// Mutable access to one value; copies its shard first when a snapshot still shares it.
    pub fn get_mut(&mut self, key: &K) -> Option<&mut V> {
        let index = shard_of(key);
        if !self.shards[index].contains_key(key) {
            return None;
        }
        Arc::make_mut(&mut self.shards[index]).get_mut(key)
    }
    /// Every entry, in shard order (no defined key order).
    pub fn iter(&self) -> impl Iterator<Item = (&K, &V)> {
        self.shards.iter().flat_map(|shard| shard.iter())
    }
    pub fn keys(&self) -> impl Iterator<Item = &K> {
        self.iter().map(|(key, _)| key)
    }
    /// Shards whose storage is the same allocation in both maps (diagnostics: how much a snapshot shares).
    pub fn shared_shards(&self, other: &Self) -> usize {
        self.shards
            .iter()
            .zip(&other.shards)
            .filter(|(a, b)| Arc::ptr_eq(a, b))
            .count()
    }
}
impl<K: Hash + Eq + Clone, V: Clone> FromIterator<(K, V)> for ShardedMap<K, V> {
    fn from_iter<I: IntoIterator<Item = (K, V)>>(iter: I) -> Self {
        let mut shards: Vec<FxHashMap<K, V>> = (0..SHARDS).map(|_| FxHashMap::default()).collect();
        let mut len = 0;
        for (key, value) in iter {
            if shards[shard_of(&key)].insert(key, value).is_none() {
                len += 1;
            }
        }
        Self {
            shards: shards.into_iter().map(Arc::new).collect(),
            len,
        }
    }
}
impl<K: Hash + Eq + Clone, V: Clone + PartialEq> PartialEq for ShardedMap<K, V> {
    fn eq(&self, other: &Self) -> bool {
        self.len == other.len
            && self
                .shards
                .iter()
                .zip(&other.shards)
                .all(|(a, b)| Arc::ptr_eq(a, b) || a == b)
    }
}
impl<K: Hash + Eq + Clone, V: Clone + Eq> Eq for ShardedMap<K, V> {}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn a_snapshot_keeps_its_values_while_the_map_changes_and_shares_untouched_shards() {
        let mut map: ShardedMap<u64, u32> = (0..10_000u64).map(|key| (key, key as u32)).collect();
        let snapshot = map.clone();
        map.insert(5, 99);
        map.remove(&6);
        map.insert(20_000, 1);
        assert_eq!(snapshot.get(&5), Some(&5));
        assert_eq!(snapshot.get(&6), Some(&6));
        assert_eq!(snapshot.get(&20_000), None);
        assert_eq!(map.get(&5), Some(&99));
        assert_eq!(map.get(&6), None);
        assert_eq!(map.len(), 10_000);
        assert_eq!(snapshot.len(), 10_000);
        assert!(map.shared_shards(&snapshot) >= SHARDS - 3);
        assert_ne!(map, snapshot);
        let restored = snapshot.clone();
        assert_eq!(restored, snapshot);
    }
}
