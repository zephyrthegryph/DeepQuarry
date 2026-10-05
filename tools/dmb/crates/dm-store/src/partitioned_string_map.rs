//! Persistent keyed producer results with stable, bounded publication shards.
//! Shard sharing only avoids re-encoding an unchanged immutable producer result;
//! persisted identity is always derived from the actual payload, never pointers.
use sha2::{Digest,Sha256};
use std::sync::Arc;

#[derive(Clone)]
pub struct PartitionedStringMap<V:Clone>{shards:Option<Arc<[im::OrdMap<String,V>;256]>>,len:usize,touched:[u64;4]}
impl<V:Clone> Default for PartitionedStringMap<V>{
 fn default()->Self{
  Self{shards:None,len:0,touched:[0;4]}
 }
}
impl<V:Clone> PartitionedStringMap<V>{
 pub fn partition_for(key:&str)->u8{Sha256::digest(key.as_bytes())[0]}
 pub fn len(&self)->usize{self.len}
 pub fn is_empty(&self)->bool{self.len==0}
 pub fn get(&self,key:&str)->Option<&V>{self.shards.as_ref()?.get(Self::partition_for(key)as usize)?.get(key)}
 pub fn contains_key(&self,key:&str)->bool{self.get(key).is_some()}
 /// Ordinary mutable access revokes this shard's sharing before exposing data.
 pub fn get_mut(&mut self,key:&str)->Option<&mut V>{
  let id=Self::partition_for(key);if !self.partition(id).contains_key(key){return None;}
  self.touch(id);Arc::make_mut(self.shards.as_mut().unwrap())[id as usize].get_mut(key)
 }
 pub fn insert(&mut self,key:String,value:V)->Option<V>{
  let id=Self::partition_for(&key);self.touch(id);let old=self.shards_mut()[id as usize].insert(key,value);
  if old.is_none(){self.len+=1;}old
 }
 pub fn remove(&mut self,key:&str)->Option<V>{
  let id=Self::partition_for(key);
  if !self.partition(id).contains_key(key){return None;}
  let old=Arc::make_mut(self.shards.as_mut().unwrap())[id as usize].remove(key);
  if old.is_some(){self.touch(id);}
  if old.is_some(){self.len-=1;if self.len==0{self.shards=None;}}old
 }
 /// Deterministic shard order, then canonical key order within each shard.
 pub fn iter(&self)->impl Iterator<Item=(&String,&V)>{self.shards.iter().flat_map(|shards|shards.iter()).flat_map(|shard|shard.iter())}
 pub fn keys(&self)->impl Iterator<Item=&String>{self.iter().map(|(key,_)|key)}
 pub fn partition(&self,id:u8)->PartitionView<'_,V>{PartitionView(self.shards.as_ref().map(|shards|&shards[id as usize]))}
 fn shards_mut(&mut self)->&mut [im::OrdMap<String,V>;256]{
  let shards=self.shards.get_or_insert_with(||{let empty=im::OrdMap::new();Arc::new(std::array::from_fn(|_|empty.clone()))});
  Arc::make_mut(shards)
 }
 /// Runtime publication frontier only; it never participates in content identity.
 pub fn touched_partitions(&self)->impl Iterator<Item=u8>+'_ {
  (0u16..256).map(|id|id as u8).filter(|id|self.touched[*id as usize/64]&(1u64<<(*id as usize%64))!=0)
 }
 /// Clear only after the consumer accepts the corresponding producer output.
 pub fn clear_touched(&mut self){self.touched=[0;4];}
 /// Fixed handles/frontier only. Consumers separately charge live keys/values.
 pub fn fixed_metadata_bytes(&self)->usize{std::mem::size_of::<Self>()+self.backing_metadata_bytes()}
 /// Charge allocated shard handles and the shared initial node only when present.
 pub(crate) fn backing_metadata_bytes(&self)->usize{if self.shards.is_some(){std::mem::size_of::<[im::OrdMap<String,V>;256]>()+32+Self::empty_node_bytes()}else{0}}
 /// Conservative charge for the shared inline64-key/65-child empty im node.
 pub(crate) fn empty_node_bytes()->usize{64*std::mem::size_of::<(String,V)>()+65*std::mem::size_of::<[usize;4]>()+256}
 fn touch(&mut self,id:u8){self.touched[id as usize/64]|=1u64<<(id as usize%64);}
 pub fn unchanged_partition(&self,other:&Self,id:u8)->bool{match(self.shards.as_ref(),other.shards.as_ref()){(None,None)=>true,(Some(a),Some(b))=>a[id as usize].ptr_eq(&b[id as usize]),(None,Some(b))=>b[id as usize].is_empty(),(Some(a),None)=>a[id as usize].is_empty()}}
}

/// An absent partition is an exact empty producer, without allocating an im node.
#[derive(Clone,Copy)]
pub struct PartitionView<'a,V:Clone>(Option<&'a im::OrdMap<String,V>>);
impl<'a,V:Clone> PartitionView<'a,V>{
 pub fn len(&self)->usize{self.0.map_or(0,im::OrdMap::len)}
 pub fn is_empty(&self)->bool{self.len()==0}
 pub fn contains_key(&self,key:&str)->bool{self.0.is_some_and(|rows|rows.contains_key(key))}
 pub fn get_key_value(&self,key:&str)->Option<(&'a String,&'a V)>{self.0.and_then(|rows|rows.get_key_value(key))}
 pub fn keys(&self)->impl DoubleEndedIterator<Item=&'a String>+'a{self.iter().map(|(key,_)|key)}
 pub fn iter(&self)->impl DoubleEndedIterator<Item=(&'a String,&'a V)>+'a{self.0.into_iter().flat_map(|rows|rows.iter())}
}
impl<'a,V:Clone> IntoIterator for PartitionView<'a,V>{
 type Item=(&'a String,&'a V);
 type IntoIter=std::iter::FlatMap<std::option::IntoIter<&'a im::OrdMap<String,V>>,im::ordmap::Iter<'a,String,V>,fn(&'a im::OrdMap<String,V>)->im::ordmap::Iter<'a,String,V>>;
 fn into_iter(self)->Self::IntoIter{self.0.into_iter().flat_map(im::OrdMap::iter as fn(&'a im::OrdMap<String,V>)->im::ordmap::Iter<'a,String,V>)}
}
