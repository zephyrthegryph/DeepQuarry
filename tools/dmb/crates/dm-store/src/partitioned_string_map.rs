//! Persistent keyed producer results with stable, bounded publication shards.
//! Shard sharing only avoids re-encoding an unchanged immutable producer result;
//! persisted identity is always derived from the actual payload, never pointers.
use sha2::{Digest,Sha256};

#[derive(Clone)]
pub struct PartitionedStringMap<V:Clone>{shards:[im::OrdMap<String,V>;256],len:usize,touched:[u64;4]}
impl<V:Clone> Default for PartitionedStringMap<V>{
 fn default()->Self{
  // Empty partitions share one immutable node; im detaches only the mutated
  // partition. Independent empty nodes otherwise amplify large value layouts.
  let empty=im::OrdMap::new();Self{shards:std::array::from_fn(|_|empty.clone()),len:0,touched:[0;4]}
 }
}
impl<V:Clone> PartitionedStringMap<V>{
 pub fn partition_for(key:&str)->u8{Sha256::digest(key.as_bytes())[0]}
 pub fn len(&self)->usize{self.len}
 pub fn is_empty(&self)->bool{self.len==0}
 pub fn get(&self,key:&str)->Option<&V>{self.shards[Self::partition_for(key)as usize].get(key)}
 pub fn contains_key(&self,key:&str)->bool{self.get(key).is_some()}
 /// Ordinary mutable access revokes this shard's sharing before exposing data.
 pub fn get_mut(&mut self,key:&str)->Option<&mut V>{
  let id=Self::partition_for(key);if !self.shards[id as usize].contains_key(key){return None;}
  self.touch(id);self.shards[id as usize].get_mut(key)
 }
 pub fn insert(&mut self,key:String,value:V)->Option<V>{
  let id=Self::partition_for(&key);self.touch(id);let old=self.shards[id as usize].insert(key,value);
  if old.is_none(){self.len+=1;}old
 }
 pub fn remove(&mut self,key:&str)->Option<V>{
  let id=Self::partition_for(key);let old=self.shards[id as usize].remove(key);
  if old.is_some(){self.touch(id);}
  if old.is_some(){self.len-=1;}old
 }
 /// Deterministic shard order, then canonical key order within each shard.
 pub fn iter(&self)->impl Iterator<Item=(&String,&V)>{self.shards.iter().flat_map(|shard|shard.iter())}
 pub fn keys(&self)->impl Iterator<Item=&String>{self.iter().map(|(key,_)|key)}
 pub fn partition(&self,id:u8)->&im::OrdMap<String,V>{&self.shards[id as usize]}
 /// Runtime publication frontier only; it never participates in content identity.
 pub fn touched_partitions(&self)->impl Iterator<Item=u8>+'_ {
  (0u16..256).map(|id|id as u8).filter(|id|self.touched[*id as usize/64]&(1u64<<(*id as usize%64))!=0)
 }
 /// Clear only after the consumer accepts the corresponding producer output.
 pub fn clear_touched(&mut self){self.touched=[0;4];}
 /// Fixed handles/frontier only. Consumers separately charge live keys/values.
 pub fn fixed_metadata_bytes(&self)->usize{std::mem::size_of::<Self>()+Self::empty_node_bytes()}
 /// Conservative charge for the shared inline64-key/65-child empty im node.
 pub(crate) fn empty_node_bytes()->usize{64*std::mem::size_of::<(String,V)>()+65*std::mem::size_of::<[usize;4]>()+256}
 fn touch(&mut self,id:u8){self.touched[id as usize/64]|=1u64<<(id as usize%64);}
 pub fn unchanged_partition(&self,other:&Self,id:u8)->bool{self.shards[id as usize].ptr_eq(&other.shards[id as usize])}
}
