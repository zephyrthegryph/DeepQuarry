//! DM lists: ordered, optionally associative, shared by reference.

use crate::ids::ListId;
use crate::value::Value;

#[derive(Clone, Debug, Default)]
pub struct DmList {
    pub items: Vec<Value>,
    /// Associated value per item (same length as `items`) once any key has one.
    pub assoc: Option<Vec<Value>>,
    /// Set on the `vars` list of an object: a live view. The items are the
    /// variable names; `L[name]` reads and writes go to the host's variable
    /// store instead of this list.
    pub vars_of: Option<crate::ids::ObjId>,
    /// An `alist()`: every key, numbers included, is an association key (no positional indexing).
    pub alist: bool,
    /// Lazy first-occurrence index for long lists (see [`DmList::position`]); dropped on any edit.
    index: std::cell::RefCell<Option<KeyIndex>>,
    /// Linear searches since the index was last dropped: the index is built only once a list is searched more than
    /// [`INDEX_AFTER_SCANS`] times between edits (a list edited between every search pays one scan per search, not a rebuild).
    scans: std::cell::Cell<u32>,
}

/// Hashable form of the values `==` compares by identity or content.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
enum HKey {
    Num(u32),
    Str(crate::value::Text),
    Obj(u32),
    List(u32),
    /// Type, primitive type, proc and resource keys: the static tables keyed by type path (`typecache[/obj/x]`) were linear scans.
    Type(u32),
    Prim(u8),
    Proc(u32),
    Res(u32),
}

#[derive(Clone, Debug)]
struct KeyIndex {
    len: usize,
    first: crate::fxhash::FxHashMap<HKey, usize>,
}

/// Lists at least this long answer `position` from the index.
const INDEX_MIN: usize = 24;
/// Linear searches of a long list between edits before its index is built.
const INDEX_AFTER_SCANS: u32 = 4;

fn hkey(v: &Value) -> Option<HKey> {
    match v {
        Value::Num(n) if !n.is_nan() => Some(HKey::Num(if *n == 0.0 { 0 } else { n.to_bits() })),
        Value::Str(s) => Some(HKey::Str(s.clone())),
        Value::Obj(o) => Some(HKey::Obj(o.0)),
        Value::List(l) => Some(HKey::List(l.0)),
        Value::Type { ty, .. } => Some(HKey::Type(ty.0)),
        Value::Prim(p) => Some(HKey::Prim(*p)),
        Value::Proc(p) => Some(HKey::Proc(p.0)),
        Value::Res(r) => Some(HKey::Res(r.0)),
        _ => None,
    }
}

impl DmList {
    pub fn from_items(items: Vec<Value>) -> Self {
        Self { items, assoc: None, vars_of: None, alist: false, index: Default::default(), scans: Default::default() }
    }

    pub fn len(&self) -> usize {
        self.items.len()
    }

    pub fn is_empty(&self) -> bool {
        self.items.is_empty()
    }

    /// 0-based position of the first item equal to `v`.
    pub fn position(&self, v: &Value) -> Option<usize> {
        if self.items.len() >= INDEX_MIN {
            if let Some(k) = hkey(v) {
                let mut slot = self.index.borrow_mut();
                let stale = slot.as_ref().is_none_or(|ix| ix.len != self.items.len());
                if stale && self.scans.get() < INDEX_AFTER_SCANS {
                    self.scans.set(self.scans.get() + 1);
                    drop(slot);
                    return self.scan(v);
                }
                if stale {
                    let mut first = crate::fxhash::FxHashMap::with_capacity_and_hasher(self.items.len(), Default::default());
                    for (i, it) in self.items.iter().enumerate() {
                        if let Some(k) = hkey(it) {
                            first.entry(k).or_insert(i);
                        }
                    }
                    *slot = Some(KeyIndex { len: self.items.len(), first });
                }
                return slot.as_ref().and_then(|ix| ix.first.get(&k).copied());
            }
        }
        self.scan(v)
    }

    /// The first item equal to `v`, by a linear scan specialised on the needle's kind (the same answer as `dm_eq` per item).
    #[inline]
    fn scan(&self, v: &Value) -> Option<usize> {
        match v {
            Value::Obj(o) => self.items.iter().position(|i| matches!(i, Value::Obj(x) if x == o)),
            Value::Num(n) => self.items.iter().position(|i| matches!(i, Value::Num(x) if x == n)),
            Value::List(l) => self.items.iter().position(|i| matches!(i, Value::List(x) if x == l)),
            Value::Str(t) => self.items.iter().position(|i| matches!(i, Value::Str(x) if std::sync::Arc::ptr_eq(x, t) || x[..] == t[..])),
            _ => self.items.iter().position(|i| i.dm_eq(v)),
        }
    }

    /// Drop the lookup index; call after editing `items` in place.
    pub fn invalidate(&mut self) {
        *self.index.get_mut() = None;
        self.scans.set(0);
    }

    fn assoc_mut(&mut self) -> &mut Vec<Value> {
        let n = self.items.len();
        self.assoc.get_or_insert_with(|| vec![Value::Null; n])
    }

    /// `items[at] = v`, keeping the lookup index when the replaced key was not the first of its kind.
    pub fn replace_at(&mut self, at: usize, v: Value) {
        let old = hkey(&self.items[at]);
        let new = hkey(&v);
        let slot = self.index.get_mut();
        if let Some(ix) = slot {
            let first_of_old = old.as_ref().is_some_and(|k| ix.first.get(k) == Some(&at));
            if first_of_old {
                *slot = None;
                self.scans.set(0);
            } else if let Some(k) = new {
                let e = ix.first.entry(k).or_insert(at);
                *e = (*e).min(at);
            }
        }
        self.items[at] = v;
    }

    /// Keep the lookup index current across an append of `v` at the end (rebuilding it per append makes
    /// a list that is grown and read in turn quadratic).
    fn index_after_push(&mut self, v: &Value) {
        let at = self.items.len();
        let slot = self.index.get_mut();
        match slot {
            Some(ix) if ix.len == at => {
                if let Some(k) = hkey(v) {
                    ix.first.entry(k).or_insert(at);
                }
                ix.len = at + 1;
            }
            _ => {
                *slot = None;
                self.scans.set(0);
            }
        }
    }

    /// Append an item (a key with no associated value).
    pub fn push(&mut self, v: Value) {
        self.index_after_push(&v);
        self.items.push(v);
        if let Some(a) = &mut self.assoc {
            a.push(Value::Null);
        }
    }

    /// Append a key with an associated value.
    pub fn push_assoc(&mut self, key: Value, value: Value) {
        self.index_after_push(&key);
        let at = self.items.len();
        self.items.push(key);
        let a = self.assoc_mut();
        a.truncate(at);
        a.push(value);
    }

    /// Associated value of key `k` (null when absent or without a value).
    pub fn assoc_get(&self, k: &Value) -> Value {
        match (self.position(k), &self.assoc) {
            (Some(i), Some(a)) => a[i].clone(),
            _ => Value::Null,
        }
    }

    /// `L[k] = v` for a non-numeric key: associate, adding the key if absent.
    pub fn assoc_set(&mut self, k: Value, v: Value) {
        match self.position(&k) {
            Some(i) => self.assoc_mut()[i] = v,
            None => self.push_assoc(k, v),
        }
    }

    pub fn insert(&mut self, at: usize, v: Value) {
        self.invalidate();
        self.items.insert(at, v);
        if let Some(a) = &mut self.assoc {
            a.insert(at, Value::Null);
        }
    }

    pub fn remove_at(&mut self, at: usize) -> Value {
        self.invalidate();
        if let Some(a) = &mut self.assoc {
            a.remove(at);
        }
        self.items.remove(at)
    }

    /// Remove the first item equal to `v`.
    pub fn remove_value(&mut self, v: &Value) -> bool {
        match self.position(v) {
            Some(i) => {
                self.remove_at(i);
                true
            }
            None => false,
        }
    }

    pub fn truncate(&mut self, n: usize) {
        self.invalidate();
        self.items.truncate(n);
        if let Some(a) = &mut self.assoc {
            a.truncate(n);
        }
    }
}

/// Arena of lists. Handles stay valid until [`ListStore::free`].
#[derive(Debug, Default)]
pub struct ListStore {
    lists: Vec<Option<DmList>>,
    free: Vec<u32>,
    /// Bumped by every free and mutable borrow.
    gen: u64,
    /// While tracking ([`ListStore::begin_tracking`]): the lists borrowed mutably or freed since, so a cache over the contents of
    /// some lists (`refcount()`) can tell whether any of its lists changed. `dirty_overflow` when there were too many to keep.
    tracking: bool,
    dirty: Vec<u32>,
    dirty_overflow: bool,
}

/// The most dirty list ids kept while tracking; past it the cache is simply rebuilt.
const DIRTY_MAX: usize = 1 << 16;

impl ListStore {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn alloc(&mut self, list: DmList) -> ListId {
        // No bump: a new list changes no reference count until it is stored somewhere, and every store bumps (`get_mut`, an
        // object's `obj_mut`, a global write). An id reused after `free` is covered by the bump in `free`.
        if let Some(i) = self.free.pop() {
            self.lists[i as usize] = Some(list);
            ListId(i)
        } else {
            self.lists.push(Some(list));
            ListId(self.lists.len() as u32 - 1)
        }
    }

    pub fn alloc_items(&mut self, items: Vec<Value>) -> ListId {
        self.alloc(DmList::from_items(items))
    }

    pub fn free(&mut self, id: ListId) {
        self.gen += 1;
        self.mark_dirty(id);
        if let Some(slot) = self.lists.get_mut(id.0 as usize) {
            if slot.take().is_some() {
                self.free.push(id.0);
            }
        }
    }

    pub fn get(&self, id: ListId) -> Option<&DmList> {
        self.lists.get(id.0 as usize).and_then(|l| l.as_ref())
    }

    pub fn get_mut(&mut self, id: ListId) -> Option<&mut DmList> {
        self.gen += 1;
        self.mark_dirty(id);
        self.lists.get_mut(id.0 as usize).and_then(|l| l.as_mut())
    }

    fn mark_dirty(&mut self, id: ListId) {
        if self.tracking {
            if self.dirty.len() < DIRTY_MAX {
                self.dirty.push(id.0);
            } else {
                self.dirty_overflow = true;
            }
        }
    }

    /// Start (or restart) recording which lists change.
    pub fn begin_tracking(&mut self) {
        self.tracking = true;
        self.dirty.clear();
        self.dirty_overflow = false;
    }

    /// The lists changed since tracking began or since [`ListStore::clear_dirty`]; `None` when not tracking or too many to list.
    pub fn dirty(&self) -> Option<&[u32]> {
        (self.tracking && !self.dirty_overflow).then_some(self.dirty.as_slice())
    }

    pub fn clear_dirty(&mut self) {
        self.dirty.clear();
    }

    /// See the `gen` field.
    pub fn generation(&self) -> u64 {
        self.gen
    }

    pub fn live(&self) -> usize {
        self.lists.iter().filter(|l| l.is_some()).count()
    }

    /// A shallow copy (`L.Copy()`); associated values come along.
    pub fn copy(&mut self, id: ListId) -> Option<ListId> {
        let l = self.get(id)?.clone();
        Some(self.alloc(l))
    }

    /// `L[index]` read: numbers index 1-based, anything else is an associative key.
    pub fn index(&self, id: ListId, key: &Value) -> Result<Value, String> {
        let l = self.get(id).ok_or("bad list")?;
        match key {
            k if l.alist => Ok(l.assoc_get(k)),
            Value::Num(n) => {
                let i = *n as i64;
                if i >= 1 && (i as usize) <= l.len() {
                    Ok(l.items[i as usize - 1].clone())
                } else {
                    Err("list index out of bounds".to_string())
                }
            }
            // `L[null]` reads as a missing key (null): DreamDaemon runs code/engine/actions/hooks.dm observe(), which indexes
            // `hook_caps_interned[observe_shape_caps[shape]]` with null for every new shape, without an error.
            k => Ok(l.assoc_get(k)),
        }
    }

    /// `L[index] = v`.
    pub fn set_index(&mut self, id: ListId, key: &Value, v: Value) -> Result<(), String> {
        let l = self.get_mut(id).ok_or("bad list")?;
        match key {
            k if l.alist => {
                l.assoc_set(k.clone(), v);
                Ok(())
            }
            Value::Num(n) => {
                let i = *n as i64;
                if i >= 1 && (i as usize) <= l.len() {
                    l.replace_at(i as usize - 1, v);
                    Ok(())
                } else if i >= 1 && (i as usize) == l.len() + 1 {
                    l.push(v);
                    Ok(())
                } else {
                    Err("list index out of bounds".to_string())
                }
            }
            // `L[null] = v` adds null as a key (host corpus `null_key_set`: the antag system's `spawnpoints[landmark_id]`
            // with no landmark id).
            k => {
                l.assoc_set(k.clone(), v);
                Ok(())
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dirty_tracking_records_writes_and_frees() {
        let mut s = ListStore::new();
        let a = s.alloc_items(vec![Value::num(1)]);
        let b = s.alloc_items(vec![]);
        assert!(s.dirty().is_none(), "not tracking yet");
        s.begin_tracking();
        assert_eq!(s.dirty(), Some(&[][..]));
        let _ = s.get(a);
        let _ = s.index(a, &Value::num(1));
        assert_eq!(s.dirty(), Some(&[][..]), "reads are not writes");
        s.set_index(b, &Value::num(1), Value::num(2)).unwrap();
        s.free(a);
        assert_eq!(s.dirty(), Some(&[b.0, a.0][..]));
        s.clear_dirty();
        assert_eq!(s.dirty(), Some(&[][..]));
    }

    #[test]
    fn indexing_and_assoc() {
        let mut s = ListStore::new();
        let id = s.alloc_items(vec![Value::num(10), Value::num(20)]);
        assert!(s.index(id, &Value::num(1)).unwrap().dm_eq(&Value::num(10)));
        assert!(s.index(id, &Value::num(3)).is_err());
        s.set_index(id, &Value::text("k"), Value::num(7)).unwrap();
        assert_eq!(s.get(id).unwrap().len(), 3);
        assert!(s.index(id, &Value::text("k")).unwrap().dm_eq(&Value::num(7)));
        assert!(s.index(id, &Value::text("zz")).unwrap().is_null());
        assert!(s.index(id, &Value::num(3)).unwrap().dm_eq(&Value::text("k")));
    }

    #[test]
    fn remove_keeps_assoc_in_step() {
        let mut l = DmList::default();
        l.push_assoc(Value::text("a"), Value::num(1));
        l.push_assoc(Value::text("b"), Value::num(2));
        assert!(l.remove_value(&Value::text("a")));
        assert!(l.assoc_get(&Value::text("b")).dm_eq(&Value::num(2)));
    }
}

#[cfg(test)]
mod index_tests {
    use super::*;

    #[test]
    fn long_list_lookup_matches_scan() {
        let mut l = DmList::default();
        for i in 0..100 {
            l.push_assoc(Value::text(&format!("k{i}")), Value::num(i));
        }
        l.push(Value::num(5));
        l.push(Value::num(5));
        assert_eq!(l.position(&Value::text("k42")), Some(42));
        assert_eq!(l.position(&Value::num(5)), Some(100));
        assert_eq!(l.position(&Value::text("nope")), None);
        l.remove_at(0);
        assert_eq!(l.position(&Value::text("k42")), Some(41));
        assert_eq!(l.position(&Value::text("k0")), None);
        l.assoc_set(Value::text("k42"), Value::num(7));
        assert!(l.assoc_get(&Value::text("k42")).dm_eq(&Value::num(7)));
        l.push(Value::text("new"));
        assert_eq!(l.position(&Value::text("new")), Some(l.len() - 1));
    }

    #[test]
    fn type_keys_are_indexed_like_a_scan() {
        use rustydream_image::{ProcId, TypeId};
        let mut l = DmList::default();
        for i in 0..100u32 {
            l.push_assoc(Value::Type { tag: 0x20, ty: TypeId(i) }, Value::num(i as i32));
        }
        l.push(Value::Proc(ProcId(3)));
        for _ in 0..INDEX_AFTER_SCANS + 1 {
            // A type value with another tag is the same key (`==` compares the type only).
            assert_eq!(l.position(&Value::Type { tag: 0x08, ty: TypeId(42) }), Some(42));
        }
        assert_eq!(l.position(&Value::Proc(ProcId(3))), Some(100));
        assert_eq!(l.position(&Value::Type { tag: 0x20, ty: TypeId(500) }), None);
        assert!(l.assoc_get(&Value::Type { tag: 0x20, ty: TypeId(7) }).dm_eq(&Value::num(7)));
    }
}
