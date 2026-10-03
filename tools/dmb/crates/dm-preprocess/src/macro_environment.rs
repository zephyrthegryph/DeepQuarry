//! Persistent macro scopes shared by ordered include transitions.
//!
//! Updating one definition copies only the ordered tree path. Definitions are
//! shared independently, so capturing an include entry scope never clones every
//! replacement string. The public project result is materialized once.
use super::{macro_hash, xor_digest, Macro};
use std::collections::BTreeMap;
use std::sync::Arc;

pub(crate) trait MacroLookup {
    fn get_key_value(&self, name: &str) -> Option<(&String, &Macro)>;
    fn get(&self, name: &str) -> Option<&Macro> {
        self.get_key_value(name).map(|(_, value)| value)
    }
    fn contains_key(&self, name: &str) -> bool { self.get(name).is_some() }
}
impl MacroLookup for BTreeMap<String, Macro> {
    fn get_key_value(&self, name: &str) -> Option<(&String, &Macro)> {
        BTreeMap::get_key_value(self, name)
    }
}

struct Definition {
    name: String,
    value: Macro,
    hash: [u8; 32],
}

#[derive(Clone, Default)]
pub(crate) struct MacroEnvironment {
    definitions: im::OrdMap<String, Arc<Definition>>,
    digest: [u8; 32],
}
impl MacroEnvironment {
    pub fn set(&mut self, name: String, value: Option<Macro>) {
        if let Some(old) = self.definitions.remove(&name) {
            xor_digest(&mut self.digest, old.hash);
        }
        if let Some(value) = value {
            let hash = macro_hash(&name, &value);
            xor_digest(&mut self.digest, hash);
            self.definitions.insert(name.clone(), Arc::new(Definition { name, value, hash }));
        }
    }
    pub fn digest(&self) -> [u8; 32] { self.digest }
    pub fn hash(&self, name: &str) -> Option<&[u8; 32]> {
        self.definitions.get(name).map(|value| &value.hash)
    }
    pub fn materialize(&self) -> BTreeMap<String, Macro> {
        self.definitions.iter().map(|(name, value)| (name.clone(), value.value.clone())).collect()
    }
}
impl MacroLookup for MacroEnvironment {
    fn get_key_value(&self, name: &str) -> Option<(&String, &Macro)> {
        self.definitions.get(name).map(|value| (&value.name, &value.value))
    }
}
