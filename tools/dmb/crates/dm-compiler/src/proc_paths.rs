//! Procedure-path presence owned by the declaration producer.
use dm_store::{Key,Store};
use serde::{Deserialize,Serialize};
struct LegacyPath(Vec<u8>);
impl<'de> Deserialize<'de> for LegacyPath {
 fn deserialize<D:serde::Deserializer<'de>>(d:D)->Result<Self,D::Error>{
  struct Bytes;
  impl<'de> serde::de::Visitor<'de> for Bytes {
   type Value=LegacyPath;
   fn expecting(&self,f:&mut std::fmt::Formatter)->std::fmt::Result{write!(f,"bounded procedure path bytes")}
   fn visit_seq<A:serde::de::SeqAccess<'de>>(self,mut seq:A)->Result<Self::Value,A::Error>{let mut bytes=Vec::new();while let Some(byte)=seq.next_element::<u8>()?{if bytes.len()>=16384{return Err(serde::de::Error::custom("procedure path extent"));}bytes.push(byte);}Ok(LegacyPath(bytes))}
  }
  d.deserialize_seq(Bytes)
 }
}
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
 fn deserialize<D:serde::Deserializer<'de>>(d:D)->Result<Self,D::Error>{
  struct Paths;
  impl<'de> serde::de::Visitor<'de> for Paths {
   type Value=ProcPaths;
   fn expecting(&self,f:&mut std::fmt::Formatter)->std::fmt::Result{write!(f,"addressed presence map or legacy procedure paths")}
   fn visit_map<A:serde::de::MapAccess<'de>>(self,map:A)->Result<Self::Value,A::Error>{let map=dm_store::AddressedMap::<u32>::deserialize(serde::de::value::MapAccessDeserializer::new(map))?;Ok(ProcPaths(map))}
   fn visit_seq<A:serde::de::SeqAccess<'de>>(self,mut seq:A)->Result<Self::Value,A::Error>{let mut paths=ProcPaths::default();let mut bytes=0usize;while let Some(LegacyPath(path))=seq.next_element::<LegacyPath>()?{bytes=bytes.saturating_add(path.capacity()+256);if bytes>32*1024*1024{return Err(serde::de::Error::custom("legacy procedure paths bound"));}paths.insert(&path).map_err(serde::de::Error::custom)?;}Ok(paths)}
  }
  d.deserialize_any(Paths)
 }
}
