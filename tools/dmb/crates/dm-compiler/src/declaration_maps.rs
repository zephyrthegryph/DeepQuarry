//! Producer-owned global declaration assignments and type observations.
use super::*;
use dm_store::{AddressedMap,AddressedValue,Store,Key,ProducerStage};
#[derive(Clone,Default,serde::Serialize,serde::Deserialize)]
#[serde(bound(serialize="V: AddressedValue", deserialize="V: AddressedValue"))]
pub(crate) struct DeclarationMap<V:AddressedValue>(AddressedMap<V>);
pub(crate) type Globals=DeclarationMap<u32>;
pub(crate) type GlobalTypes=DeclarationMap<String>;
pub(crate) type ProcedureIds=DeclarationMap<u32>;
impl<V:AddressedValue> From<HashMap<String,V>> for DeclarationMap<V>{fn from(rows:HashMap<String,V>)->Self{Self(rows.into())}}
impl<V:AddressedValue> FromIterator<(String,V)> for DeclarationMap<V>{fn from_iter<I:IntoIterator<Item=(String,V)>>(rows:I)->Self{Self(rows.into_iter().collect::<HashMap<_,_>>().into())}}
impl<V:AddressedValue> DeclarationMap<V>{
 pub(super) fn len(&self)->usize{self.0.len()}
 pub(super) fn is_empty(&self)->bool{self.0.is_empty()}
 pub(super) fn get(&self,key:&str)->Result<Option<V>,String>{self.0.get(key).map_err(|e|e.to_string())}
 pub(super) fn get_many(&self,keys:&[&str])->Result<Vec<Option<V>>,String>{self.0.get_many(keys).map_err(|e|e.to_string())}
 pub(super) fn remove(&mut self,key:&str)->Result<Option<V>,String>{self.0.remove(key).map_err(|e|e.to_string())}
 pub(super) fn insert(&mut self,key:String,value:V)->Result<Option<V>,String>{self.0.insert(key,value).map_err(|e|e.to_string())}
 pub(super) fn extend<I:IntoIterator<Item=(String,V)>>(&mut self,rows:I)->Result<(),String>{for(k,v)in rows{self.insert(k,v)?;}Ok(())}
 // Same-store producer composition carries disjoint immutable shards and
 // merges collisions through bounded demand. Unknown/cross-store sources keep
 // the authored streaming path; required storage failures are propagated.
 pub(super) fn merge(&mut self, source:&Self)->Result<(),String>{
  if self.is_empty(){*self=source.clone();return Ok(());}
  if self.0.merge_owned(&source.0).map_err(|error|error.to_string())?{return Ok(());}
  source.visit(&mut|key,value|{self.insert(key.to_owned(),value.clone())?;Ok(())})
 }

 pub(super) fn visit(&self,visitor:&mut dyn FnMut(&str,&V)->Result<(),String>)->Result<(),String>{self.0.visit(&mut|k,v|visitor(k,v).map_err(std::io::Error::other)).map_err(|e|e.to_string())}
 pub(super) fn from_producer(map:AddressedMap<V>)->Self{Self(map)}
 pub(super) fn producer(&self)->&AddressedMap<V>{&self.0}
 pub(super) fn resident_bytes(&self)->usize{self.0.retained_bytes()}
 pub(super) fn bind(&mut self,store:&Store)->std::io::Result<()>{self.0.bind(store)}
 pub(super) fn ownership_key(&self)->Option<Key>{self.0.ownership_key()}
 pub(super) fn capture_owned(&self,store:&Store,stage:&ProducerStage)->std::io::Result<(Self,Key)>{self.0.capture_owned(store,stage).map(|(map,key)|(Self(map),key))}
}
