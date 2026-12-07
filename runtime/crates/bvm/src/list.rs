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
}

/// Hashable form of the values `==` compares by identity or content.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
enum HKey {
    Num(u32),
    Str(Vec<u8>),
    Obj(u32),
    List(u32),
}

#[derive(Clone, Debug)]
struct KeyIndex {
    len: usize,
    first: std::collections::HashMap<HKey, usize>,
}

/// Lists at least this long answer `position` from the index.
const INDEX_MIN: usize = 24;

fn hkey(v: &Value) -> Option<HKey> {
    match v {
        Value::Num(n) if !n.is_nan() => Some(HKey::Num(if *n == 0.0 { 0 } else { n.to_bits() })),
        Value::Str(s) => Some(HKey::Str(s.to_vec())),
        Value::Obj(o) => Some(HKey::Obj(o.0)),
        Value::List(l) => Some(HKey::List(l.0)),
        _ => None,
    }
}

impl DmList {
    pub fn from_items(items: Vec<Value>) -> Self {
        Self { items, assoc: None, vars_of: None, alist: false, index: Default::default() }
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
                if slot.as_ref().is_none_or(|ix| ix.len != self.items.len()) {
                    let mut first = std::collections::HashMap::with_capacity(self.items.len());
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
        self.items.iter().position(|i| i.dm_eq(v))
    }

    /// Drop the lookup index; call after editing `items` in place.
    pub fn invalidate(&mut self) {
        *self.index.get_mut() = None;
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
            _ => *slot = None,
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
}

impl ListStore {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn alloc(&mut self, list: DmList) -> ListId {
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
        self.lists.get_mut(id.0 as usize).and_then(|l| l.as_mut())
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
            Value::Null => Err("Bad index: null".into()),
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
            Value::Null => Err("Bad index: null".into()),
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
}
