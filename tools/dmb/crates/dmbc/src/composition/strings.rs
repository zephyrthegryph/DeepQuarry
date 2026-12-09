//! Request-local exact-byte string interning for staged output writers.
use super::*;
use std::sync::Arc;

#[derive(Default, PartialEq, Eq)]
struct BaseIndex {
    buckets: HashMap<u128, u32>,
    collisions: HashMap<u128, Vec<u32>>,
}
impl BaseIndex {
    /// Bucket selector for the shared pool: sizes plus an order-independent fold of the contents.
    fn fingerprint(&self) -> u64 {
        let mut fold = (self.buckets.len() as u64) ^ ((self.collisions.len() as u64) << 32);
        for (hash, id) in &self.buckets {
            fold ^= (*hash as u64).wrapping_add((*hash >> 64) as u64).wrapping_mul(31).wrapping_add(u64::from(*id));
        }
        fold
    }
}
#[derive(Clone)]
pub(super) struct StringSeed {
    len: usize,
    base: Arc<BaseIndex>,
}
impl StringSeed {
    pub(super) fn admit(&self, current: &Dmb, previous: &Dmb) -> Option<StringIndex> {
        if current.strings.len() != self.len
            || previous.strings.get(..self.len)? != current.strings.as_slice()
        {
            return None;
        }
        Some(StringIndex {
            base: Some(self.base.clone()),
            buckets: HashMap::new(),
            collisions: HashMap::new(),
            appended: 0,
            samples: Vec::new(),
        })
    }
    /// The index of the very model this seed was taken from (a composition from the delta edits it in place, and every
    /// string it interns is one the link numbered, so the table is the seed's).
    pub(super) fn admit_same(&self, model: &Dmb) -> Option<StringIndex> {
        (model.strings.len() == self.len).then(|| StringIndex {
            base: Some(self.base.clone()),
            buckets: HashMap::new(),
            collisions: HashMap::new(),
            appended: 0,
            samples: Vec::new(),
        })
    }
    /// The index of the model this seed was taken from after its string table changed from row `keep` on and in the
    /// rows `in_place` below it (a composition from the delta cut and grew the tail and wrote moved strings into removed
    /// ones' rows): the seed's entries below `keep` are kept except those of the rows written in place, the rows written
    /// in place are indexed again and the new tail indexed in order. That is the index `StringIndex::build` makes of the
    /// model (it indexes rows in order and the first row of equal bytes wins: a row written in place takes a bucket from
    /// a later row of equal bytes). Also returns the seed of the result.
    pub(super) fn extend(
        &self,
        model: &Dmb,
        keep: usize,
        in_place: &[u32],
    ) -> Result<(StringIndex, StringSeed), CompositionError> {
        let keep_id = u32::try_from(keep).map_err(|_| unsupported("string count overflow"))?;
        let rewritten: HashSet<u32> = in_place.iter().copied().collect();
        let mut buckets = self.base.buckets.clone();
        buckets.retain(|_, id| *id < keep_id && !rewritten.contains(id));
        let mut collisions = self.base.collisions.clone();
        collisions.retain(|_, rows| {
            rows.retain(|id| *id < keep_id && !rewritten.contains(id));
            !rows.is_empty()
        });
        let mut index = StringIndex {
            base: None,
            buckets,
            collisions,
            appended: 0,
            samples: Vec::new(),
        };
        // A bucket whose row was written in place may have kept a collision row: promote the lowest remaining one.
        if !rewritten.is_empty() {
            let orphaned: Vec<u128> =
                index.collisions.keys().copied().filter(|hash| !index.buckets.contains_key(hash)).collect();
            for hash in orphaned {
                let mut rows = index.collisions.remove(&hash).unwrap_or_default();
                rows.sort_unstable();
                let first = rows.remove(0);
                index.buckets.insert(hash, first);
                if !rows.is_empty() {
                    index.collisions.insert(hash, rows);
                }
            }
        }
        let mut sorted: Vec<u32> = in_place.to_vec();
        sorted.sort_unstable();
        for id in sorted {
            let Some(string) = model.strings.get(id as usize) else {
                return Err(unsupported("a string row written in place is past the table"));
            };
            let hash = xxhash_rust::xxh3::xxh3_128(&string.data);
            match index.find(model, hash, &string.data) {
                // The first row of equal bytes wins.
                Some(existing) if existing > id => {
                    if index.buckets.get(&hash) == Some(&existing) {
                        index.buckets.insert(hash, id);
                    } else if let Some(rows) = index.collisions.get_mut(&hash) {
                        rows.retain(|row| *row != existing);
                        rows.push(id);
                    }
                }
                Some(_) => {}
                None => index.remember(hash, id),
            }
        }
        for (offset, string) in model.strings.get(keep..).unwrap_or_default().iter().enumerate() {
            let id = u32::try_from(keep + offset).map_err(|_| unsupported("string count overflow"))?;
            if dm_link::is_reserved_string_index(id) {
                continue;
            }
            let hash = xxhash_rust::xxh3::xxh3_128(&string.data);
            if index.find(model, hash, &string.data).is_none() {
                index.remember(hash, id);
            }
        }
        let seed = index.seed(model.strings.len());
        Ok((index, seed))
    }
    /// Whether this seed's index equals `StringIndex::build` of `model` (the string-index verify, `DMB_COMPOSE_VERIFY`).
    pub(super) fn equals_built(&self, model: &Dmb) -> Result<bool, CompositionError> {
        let built = StringIndex::build(model)?;
        Ok(self.len == model.strings.len()
            && self.base.buckets == built.buckets
            && self.base.collisions == built.collisions)
    }
    pub(crate) fn census(&self, census: &mut crate::heap_census::HeapCensus) {
        if census.arc_object("retained.generation.string_index", &self.base) {
            for rows in self.base.collisions.values() {
                census.vec_payload("retained.generation.string_collisions", rows);
            }
            census.unknown("retained.generation.string_index", "HashMap backing and Arc control bytes are private; no string payload copy is retained");
        }
    }
}
pub(crate) struct StringIndex {
    base: Option<Arc<BaseIndex>>,
    pub(super) buckets: HashMap<u128, u32>,
    collisions: HashMap<u128, Vec<u32>>,
    /// Strings this index appended (a miss: the link did not number them), for the `detail compose.appended` line;
    /// the first few spellings kept as samples.
    appended: u32,
    samples: Vec<Vec<u8>>,
}
impl StringIndex {
    pub(crate) fn build(dmb: &Dmb) -> Result<Self, CompositionError> {
        let mut result = Self {
            base: None,
            buckets: HashMap::with_capacity(dmb.strings.len()),
            collisions: HashMap::new(),
            appended: 0,
            samples: Vec::new(),
        };
        for (index, string) in dmb.strings.iter().enumerate() {
            let id = u32::try_from(index).map_err(|_| unsupported("string count overflow"))?;
            if dm_link::is_reserved_string_index(id) {
                continue;
            }
            let hash = xxhash_rust::xxh3::xxh3_128(&string.data);
            if result.find(dmb, hash, &string.data).is_none() {
                result.remember(hash, id);
            }
        }
        Ok(result)
    }
    pub(super) fn seed(&mut self, len: usize) -> StringSeed {
        let base = self
            .base
            .get_or_insert_with(|| {
                static POOL: std::sync::OnceLock<crate::shared_pool::Pool<BaseIndex>> = std::sync::OnceLock::new();
                let built = BaseIndex {
                    buckets: std::mem::take(&mut self.buckets),
                    collisions: std::mem::take(&mut self.collisions),
                };
                // A second session of the same output builds an equal index; keep one allocation for both.
                let fingerprint = built.fingerprint();
                POOL.get_or_init(crate::shared_pool::Pool::new)
                    .share("string_index", fingerprint, built)
            })
            .clone();
        StringSeed { len, base }
    }
    pub(super) fn lookup(&self, dmb: &Dmb, data: &[u8]) -> Option<u32> {
        self.find(dmb, xxhash_rust::xxh3::xxh3_128(data), data)
    }
    pub(crate) fn intern(&mut self, dmb: &mut Dmb, data: &[u8]) -> Result<u32, CompositionError> {
        self.intern_hashed(dmb, data, xxhash_rust::xxh3::xxh3_128(data))
    }
    fn find(&self, dmb: &Dmb, hash: u128, data: &[u8]) -> Option<u32> {
        fn in_map(
            dmb: &Dmb,
            buckets: &HashMap<u128, u32>,
            collisions: &HashMap<u128, Vec<u32>>,
            hash: u128,
            data: &[u8],
        ) -> Option<u32> {
            let first = *buckets.get(&hash)?;
            if dmb.string(first) == Some(data) {
                return Some(first);
            }
            collisions
                .get(&hash)?
                .iter()
                .copied()
                .find(|&id| dmb.string(id) == Some(data))
        }
        self.base
            .as_ref()
            .and_then(|base| in_map(dmb, &base.buckets, &base.collisions, hash, data))
            .or_else(|| in_map(dmb, &self.buckets, &self.collisions, hash, data))
    }

    fn remember(&mut self, hash: u128, id: u32) {
        match self.buckets.entry(hash) {
            std::collections::hash_map::Entry::Vacant(entry) => {
                entry.insert(id);
            }
            std::collections::hash_map::Entry::Occupied(_) => {
                self.collisions.entry(hash).or_default().push(id);
            }
        }
    }
    fn intern_hashed(
        &mut self,
        dmb: &mut Dmb,
        data: &[u8],
        hash: u128,
    ) -> Result<u32, CompositionError> {
        if let Some(id) = self.find(dmb, hash, data) {
            return Ok(id);
        }
        while dm_link::is_reserved_string_index(
            u32::try_from(dmb.strings.len()).map_err(|_| unsupported("string count overflow"))?,
        ) {
            dmb.strings.push(DmString {
                data: Vec::new(),
                long_chunks: 0,
            });
        }
        let id =
            u32::try_from(dmb.strings.len()).map_err(|_| unsupported("string count overflow"))?;
        let chunks =
            u16::try_from(data.len() / 65535).map_err(|_| unsupported("string too large"))?;
        dmb.strings.push(DmString {
            data: data.to_vec(),
            long_chunks: chunks,
        });
        self.remember(hash, id);
        self.appended += 1;
        if self.samples.len() < 8 {
            self.samples.push(data.to_vec());
        }
        Ok(id)
    }
    /// How many strings this index appended so far, and the first spellings (diagnostics).
    pub(crate) fn appended(&self) -> (u32, &[Vec<u8>]) {
        (self.appended, &self.samples)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn issued_prefix_reuses_base_and_declines_changed_order_or_chunks() {
        let mut original =
            Dmb::from_bytes(include_bytes!("../../../../fixtures/native_template.bin")).unwrap();
        original.strings.push(DmString {
            data: vec![b'x'; 65535],
            long_chunks: 1,
        });
        let mut index = StringIndex::build(&original).unwrap();
        let seed = index.seed(original.strings.len());
        let mut previous = original.clone();
        index
            .intern(&mut previous, b"late generation string")
            .unwrap();
        let mut current = original.clone();
        let mut reused = seed.admit(&current, &previous).unwrap();
        assert!(Arc::ptr_eq(reused.base.as_ref().unwrap(), &seed.base));
        let mut fresh = StringIndex::build(&current).unwrap();
        let mut fresh_model = current.clone();
        for text in [
            b"late generation string".as_slice(),
            b"new metadata",
            b"new metadata",
        ] {
            assert_eq!(
                reused.intern(&mut current, text).unwrap(),
                fresh.intern(&mut fresh_model, text).unwrap()
            );
        }
        let hash = 91234;
        for text in [
            b"first collision".as_slice(),
            b"second collision",
            b"first collision",
        ] {
            assert_eq!(
                reused.intern_hashed(&mut current, text, hash).unwrap(),
                fresh.intern_hashed(&mut fresh_model, text, hash).unwrap()
            );
        }
        assert_eq!(
            current.encode().unwrap().bytes(),
            fresh_model.encode().unwrap().bytes()
        );
        let mut changed = original.clone();
        changed.strings.last_mut().unwrap().long_chunks = 2;
        assert!(seed.admit(&changed, &previous).is_none());
        changed = original.clone();
        changed.strings.swap(0, 1);
        assert!(seed.admit(&changed, &previous).is_none());
        changed = original;
        changed.strings.push(DmString {
            data: b"new initial binding".to_vec(),
            long_chunks: 0,
        });
        assert!(seed.admit(&changed, &previous).is_none());
    }
    #[test]
    fn forced_collision_retains_exact_bytes_and_first_index() {
        let mut dmb =
            Dmb::from_bytes(include_bytes!("../../../../fixtures/native_template.bin")).unwrap();
        let mut pool = StringIndex::build(&dmb).unwrap();
        let hash = 123;
        let first = pool
            .intern_hashed(&mut dmb, b"collision first", hash)
            .unwrap();
        let second = pool
            .intern_hashed(&mut dmb, b"collision second", hash)
            .unwrap();
        assert_ne!(first, second);
        assert_eq!(
            pool.intern_hashed(&mut dmb, b"collision first", hash)
                .unwrap(),
            first
        );
        assert_eq!(
            pool.intern_hashed(&mut dmb, b"collision second", hash)
                .unwrap(),
            second
        );
        assert_eq!(pool.collisions[&hash], [second]);
    }
    #[test]
    fn duplicate_bytes_build_keeps_first_without_overflow_allocation() {
        let mut dmb =
            Dmb::from_bytes(include_bytes!("../../../../fixtures/native_template.bin")).unwrap();
        let first = dmb.strings.len() as u32;
        for _ in 0..2 {
            dmb.strings.push(DmString {
                data: b"duplicate build probe".to_vec(),
                long_chunks: 0,
            });
        }
        let mut pool = StringIndex::build(&dmb).unwrap();
        assert_eq!(
            pool.intern(&mut dmb, b"duplicate build probe").unwrap(),
            first
        );
        assert!(!pool
            .collisions
            .contains_key(&xxhash_rust::xxh3::xxh3_128(b"duplicate build probe")));
    }
}
