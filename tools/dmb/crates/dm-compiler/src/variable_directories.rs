//! Exact immutable declaration-list indexes, never semantic variable receipts.
//! Current owner paths and variable rows remain the consuming witness's reads.
use dm_output::{assembly::AssemblyImage,retained_memory::{AllocationAccount,AllocationReservation,RetainedMemoryLedger}};
use std::{collections::HashMap,io,sync::Arc};
const PAYLOAD_LIMIT:usize=7*1024*1024;
const ENTRIES:usize=4096;
#[derive(Clone,Hash,Eq,PartialEq)]
struct Key {projected:bool,digest:String,words:usize,width:usize}
pub(crate) struct Directory {rows:Vec<(u32,usize)>,_reservation:AllocationReservation}
impl Directory {
 /// IDs observed under this exact immutable declaration-list shape.
 pub fn ids(&self)->impl Iterator<Item=u32>+'_ {self.rows.iter().map(|row|row.0)}
 pub fn ordinal(&self,id:u32)->Option<usize>{let index=self.rows.binary_search_by_key(&id,|row|row.0).ok()?;Some(self.rows[index].1)}}
#[derive(Default)]
pub(crate) struct VariableDirectories {rows:HashMap<Key,Arc<Directory>>,account:Arc<AllocationAccount>,hits:usize,misses:usize}
impl VariableDirectories {
 pub fn lookup(&mut self,image:&impl AssemblyImage,id:u32)->io::Result<Option<Arc<Directory>>>{
  let Some(identity)=image.list_reference_identity(id)? else{return Ok(None)};
  let sha=match identity.kind{byond_dmb::dmb::ListReferenceIdentityKind::RawBytesSHA=>Some(identity.digest.as_str()),byond_dmb::dmb::ListReferenceIdentityKind::ProjectedPlanIdentity=>identity.digest.strip_prefix("projected-plan-v2:")};
  if identity.words>65536||identity.words%2!=0||!matches!(identity.width,2|4)||!sha.is_some_and(|sha|sha.len()==64&&sha.bytes().all(|byte|byte.is_ascii_hexdigit())){return Ok(None)}
  let mut digest=identity.digest;digest.shrink_to_fit();
  let key=Key{projected:identity.kind==byond_dmb::dmb::ListReferenceIdentityKind::ProjectedPlanIdentity,digest,words:identity.words,width:identity.width};
  if let Some(directory)=self.rows.get(&key){self.hits=self.hits.saturating_add(1);return Ok(Some(directory.clone()))}
  self.misses=self.misses.saturating_add(1);
  // Clear optional indexes before reserving new payloads. Live client handles
  // stay charged by their reservations and can cause conservative refusal.
  let bytes=32+std::mem::size_of::<Directory>()+(key.words/2)*std::mem::size_of::<(u32,usize)>();
  if self.rows.len()>=ENTRIES||self.account.live_bytes().saturating_add(bytes)>PAYLOAD_LIMIT{self.rows.clear();self.rows.shrink_to_fit();}
  if self.account.live_bytes().saturating_add(bytes)>PAYLOAD_LIMIT{return Ok(None)}
  let projected=image.list_projection(id,dm_output::list_projection::Schema::VariablePairs)?;
  if projected.len()!=key.words/2||projected.iter().enumerate().any(|(ordinal,row)|row[1]as usize!=ordinal){return Err(io::Error::new(io::ErrorKind::InvalidData,"declaration directory shape changed"))}
  let mut rows:Vec<_>=projected.into_iter().map(|row|(row[0],row[1]as usize)).collect();
  rows.sort_unstable_by_key(|&(id,ordinal)|(id,ordinal));rows.dedup_by_key(|row|row.0);
  let actual=32+std::mem::size_of::<Directory>()+rows.capacity()*std::mem::size_of::<(u32,usize)>();
  if self.account.live_bytes().saturating_add(actual)>PAYLOAD_LIMIT{return Ok(None)}
  let directory=Arc::new(Directory{rows,_reservation:self.account.reserve(actual)});self.rows.insert(key,directory.clone());Ok(Some(directory))
 }
 pub fn charge_retained(&self,ledger:&mut RetainedMemoryLedger){self.account.charge(ledger);ledger.add_owned(std::mem::size_of::<Self>()+self.rows.capacity()*(std::mem::size_of::<(Key,Arc<Directory>)>()+16)+self.rows.keys().map(|key|key.digest.capacity()).sum::<usize>());}
 pub fn stats(&self)->(usize,usize){(self.hits,self.misses)}
}
