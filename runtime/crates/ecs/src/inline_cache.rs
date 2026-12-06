use std::hash::{Hash, Hasher};

#[derive(Default)]
struct InlineHasher(u64);

impl Hasher for InlineHasher {
    fn finish(&self) -> u64 {
        self.0
    }

    fn write(&mut self, bytes: &[u8]) {
        for byte in bytes {
            self.0 = (self.0 ^ u64::from(*byte)).wrapping_mul(0x100000001b3);
        }
    }

    fn write_u32(&mut self, value: u32) {
        self.0 = self
            .0
            .wrapping_mul(0x9e3779b185ebca87)
            .wrapping_add(u64::from(value));
    }

    fn write_usize(&mut self, value: usize) {
        self.0 = self
            .0
            .wrapping_mul(0x9e3779b185ebca87)
            .wrapping_add(value as u64);
    }
}

#[derive(Clone, Debug)]
struct Entry<K, V> {
    epoch: u64,
    key: K,
    value: V,
}

/// Small direct-mapped cache intended for native semantic-helper call sites.
///
/// Every lookup is guarded by both its complete semantic key and a runtime
/// epoch. Changing generated type/procedure metadata invalidates all old
/// entries without asking native code to walk or clear individual call sites.
#[derive(Clone, Debug)]
pub(crate) struct InlineCache<K, V, const SLOTS: usize> {
    entries: Vec<Option<Entry<K, V>>>,
}

impl<K, V, const SLOTS: usize> Default for InlineCache<K, V, SLOTS> {
    fn default() -> Self {
        assert!(SLOTS > 0, "an inline cache needs at least one slot");
        Self {
            entries: std::iter::repeat_with(|| None).take(SLOTS).collect(),
        }
    }
}

impl<K: Hash + Eq, V: Clone, const SLOTS: usize> InlineCache<K, V, SLOTS> {
    fn slot(key: &K) -> usize {
        let mut hasher = InlineHasher::default();
        key.hash(&mut hasher);
        hasher.finish() as usize % SLOTS
    }

    pub(crate) fn get(&self, epoch: u64, key: &K) -> Option<V> {
        self.entries[Self::slot(key)]
            .as_ref()
            .filter(|entry| entry.epoch == epoch && &entry.key == key)
            .map(|entry| entry.value.clone())
    }

    pub(crate) fn insert(&mut self, epoch: u64, key: K, value: V) {
        let slot = Self::slot(&key);
        self.entries[slot] = Some(Entry { epoch, key, value });
    }

    pub(crate) fn get_or_insert_with(
        &mut self,
        epoch: u64,
        key: K,
        resolve: impl FnOnce(&K) -> V,
    ) -> V {
        if let Some(value) = self.get(epoch, &key) {
            return value;
        }
        let value = resolve(&key);
        self.insert(epoch, key, value.clone());
        value
    }

    pub(crate) fn invalidate(&mut self) {
        self.entries.fill_with(|| None);
    }
}

#[cfg(test)]
mod tests {
    use super::InlineCache;

    #[test]
    fn guards_hits_with_the_full_key_and_epoch() {
        let mut cache = InlineCache::<(u32, String), Option<u32>, 1>::default();
        cache.insert(7, (3, "New".into()), Some(11));
        assert_eq!(cache.get(7, &(3, "New".into())), Some(Some(11)));
        assert_eq!(cache.get(8, &(3, "New".into())), None);
        assert_eq!(cache.get(7, &(4, "New".into())), None);
    }

    #[test]
    fn collisions_replace_and_negative_results_are_cached() {
        let mut cache = InlineCache::<u32, Option<u32>, 1>::default();
        let mut resolutions = 0;
        assert_eq!(
            cache.get_or_insert_with(1, 4, |_| {
                resolutions += 1;
                None
            }),
            None
        );
        assert_eq!(cache.get_or_insert_with(1, 4, |_| Some(9)), None);
        assert_eq!(resolutions, 1);
        cache.insert(1, 5, Some(12));
        assert_eq!(cache.get(1, &4), None);
        assert_eq!(cache.get(1, &5), Some(Some(12)));
        cache.invalidate();
        assert_eq!(cache.get(1, &5), None);
    }
}
