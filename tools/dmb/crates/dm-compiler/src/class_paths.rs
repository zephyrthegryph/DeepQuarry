//! Physical class assignments owned by the declaration producer.
use super::*;
use dm_store::{Store,Key};
#[derive(Clone,Default,serde::Serialize,serde::Deserialize)]
pub(crate) struct ClassPaths(dm_store::AddressedMap<u32>);
impl From<HashMap<String,u32>> for ClassPaths {fn from(rows:HashMap<String,u32>)->Self{Self(rows.into())}}
impl ClassPaths {
 pub(crate) fn len(&self)->usize{self.0.len()}
 pub(super) fn is_empty(&self)->bool{self.0.is_empty()}
 pub(crate) fn get(&self,key:&str)->Result<Option<u32>,String>{self.0.get(key).map_err(|e|e.to_string())}
 pub(super) fn remove(&mut self,key:&str)->Result<Option<u32>,String>{self.0.remove(key).map_err(|e|e.to_string())}
 pub(super) fn insert(&mut self,key:String,value:u32)->Result<Option<u32>,String>{self.0.insert(key,value).map_err(|e|e.to_string())}
 pub(super) fn visit(&self,visitor:&mut dyn FnMut(&str,u32)->Result<(),String>)->Result<(),String>{self.0.visit(&mut|k,v|visitor(k,*v).map_err(std::io::Error::other)).map_err(|e|e.to_string())}
 pub(super) fn producer(&self)->&dm_store::AddressedMap<u32>{&self.0}
 pub(super) fn resident_bytes(&self)->usize{self.0.retained_bytes()}
 pub(super) fn bind(&mut self,store:&Store)->std::io::Result<()>{self.0.bind(store)}
 pub(super) fn ownership_key(&self)->Option<Key>{self.0.ownership_key()}
 pub(super) fn capture_owned(&self,store:&Store,stage:&dm_store::ProducerStage)->std::io::Result<(Self,Key)>{self.0.capture_owned(store,stage).map(|(map,key)|(Self(map),key))}
}
