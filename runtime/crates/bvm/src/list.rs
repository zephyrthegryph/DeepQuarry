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
}

impl DmList {
    pub fn from_items(items: Vec<Value>) -> Self {
        Self { items, assoc: None, vars_of: None, alist: false }
    }

    pub fn len(&self) -> usize {
        self.items.len()
    }

    pub fn is_empty(&self) -> bool {
        self.items.is_empty()
    }

    /// 0-based position of the first item equal to `v`.
    pub fn position(&self, v: &Value) -> Option<usize> {
        self.items.iter().position(|i| i.dm_eq(v))
    }

    fn assoc_mut(&mut self) -> &mut Vec<Value> {
        let n = self.items.len();
        self.assoc.get_or_insert_with(|| vec![Value::Null; n])
    }

    /// Append an item (a key with no associated value).
    pub fn push(&mut self, v: Value) {
        self.items.push(v);
        if let Some(a) = &mut self.assoc {
            a.push(Value::Null);
        }
    }

    /// Append a key with an associated value.
    pub fn push_assoc(&mut self, key: Value, value: Value) {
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
        self.items.insert(at, v);
        if let Some(a) = &mut self.assoc {
            a.insert(at, Value::Null);
        }
    }

    pub fn remove_at(&mut self, at: usize) -> Value {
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
                    Err(format!("Index out of range: {} (list length {})", crate::value::format_number(*n), l.len()))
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
                    l.items[i as usize - 1] = v;
                    Ok(())
                } else if i >= 1 && (i as usize) == l.len() + 1 {
                    l.push(v);
                    Ok(())
                } else {
                    Err(format!("Index out of range: {} (list length {})", crate::value::format_number(*n), l.len()))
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
