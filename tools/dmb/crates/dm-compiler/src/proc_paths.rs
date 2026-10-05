//! Procedure-path presence owned by the declaration producer.
use dm_store::{Key,Store};
use serde::Deserialize;
#[derive(Clone,Default)]
pub(crate) struct ProcPaths(dm_store::AddressedMap<u32>);
impl ProcPaths {
 pub(super) fn insert(&mut self,path:&[u8])->Result<bool,String>{let path=std::str::from_utf8(path).map_err(|e|e.to_string())?;self.0.insert(path.to_owned(),1).map(|old|old.is_none()).map_err(|e|e.to_string())}
 pub(super) fn resident_bytes(&self)->usize{self.0.retained_bytes()}
 pub(super) fn bind(&mut self,store:&Store)->std::io::Result<()>{self.0.bind(store)}
 pub(super) fn capture_owned(&self,store:&Store,stage:&dm_store::ProducerStage)->std::io::Result<(Self,Key)>{self.0.capture_owned(store,stage).map(|(map,key)|(Self(map),key))}
}
impl serde::Serialize for ProcPaths{fn serialize<S:serde::Serializer>(&self,s:S)->Result<S::Ok,S::Error>{self.0.serialize(s)}}
impl<'de> serde::Deserialize<'de> for ProcPaths {
 fn deserialize<D:serde::Deserializer<'de>>(d:D)->Result<Self,D::Error>{dm_store::AddressedMap::<u32>::deserialize(d).map(Self)}
}
