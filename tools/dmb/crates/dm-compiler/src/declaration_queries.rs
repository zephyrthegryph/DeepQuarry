//! Current logical declaration inputs over the authoritative typed read path.
//! These receipts describe observed facts, never historical output authority.
use byond_dmb::dmb::{Class,ClassReferenceSite};
use serde::Serialize;
fn serialize_root<S:serde::Serializer>(root:&[u8;32],serializer:S)->Result<S::Ok,S::Error>{serializer.serialize_bytes(root)}
#[derive(Clone,Serialize)]
pub(super) struct ClassFact {pub site:ClassReferenceSite,#[serde(serialize_with="serialize_root")] pub root:[u8;32]}
#[derive(Clone,Serialize)]
pub(super) struct LogicalClassInput {#[serde(serialize_with="serialize_root")] pub scalar_root:[u8;32],pub references:Vec<ClassFact>,#[serde(serialize_with="serialize_root")] pub ancestry_root:[u8;32],#[serde(serialize_with="serialize_root")] pub root:[u8;32]}
struct Bytes<'a>(&'a [u8]);
impl Serialize for Bytes<'_>{fn serialize<S:serde::Serializer>(&self,serializer:S)->Result<S::Ok,S::Error>{serializer.serialize_bytes(self.0)}}
impl LogicalClassInput {
 pub fn identity(&self)->String{crate::content_hash::text(self.root)}
 pub fn ancestry_step(path:&[u8],authored:bool,parent:[u8;32])->Option<[u8;32]>{crate::content_hash::compact(b"declaration-ancestry-node-v2",&(Bytes(path),authored,Bytes(&parent)))}
 pub fn fact(site:ClassReferenceSite,value:&[u8])->Option<ClassFact>{Some(ClassFact{site,root:crate::content_hash::compact(b"declaration-class-fact-v1",&(site,Bytes(value)))?})}
 pub fn compose(neutral:&Class,references:Vec<ClassFact>,ancestry_root:[u8;32])->Option<Self>{
  if references.len()!=ClassReferenceSite::ALL.len()||references.iter().zip(ClassReferenceSite::ALL).any(|(fact,site)|fact.site!=site){return None;}
  let scalar_root=crate::content_hash::compact(b"declaration-class-scalars-v1",neutral)?;
  let root=crate::content_hash::compact(b"declaration-logical-class-input-v2",&(Bytes(&scalar_root),&references,Bytes(&ancestry_root)))?;Some(Self{scalar_root,references,ancestry_root,root})
 }

 /// Each reference receipt has already consumed its complete typed current
 /// value/list/binding witness. The neutral class retains all nonreference
 /// scalars; the ordered ancestry receipt retains current name/text policy.
 pub fn observe(neutral:&Class,references:&[(ClassReferenceSite,Vec<u8>)],ancestry:&[(Vec<u8>,bool)])->Option<Self>{
  if references.len()!=ClassReferenceSite::ALL.len()||ancestry.len()>256{return None;}
  let scalar_root=crate::content_hash::compact(b"declaration-class-scalars-v1",neutral)?;
  let references:Vec<_>=references.iter().map(|(site,value)|Some(ClassFact{site:*site,root:crate::content_hash::compact(b"declaration-class-fact-v1",&(*site,Bytes(value)))?})).collect::<Option<_>>()?;
  if references.iter().zip(ClassReferenceSite::ALL).any(|(fact,site)|fact.site!=site){return None;}
  let mut ancestry_root=crate::content_hash::compact(b"declaration-ancestry-empty-v2",&())?;for(path,authored)in ancestry.iter().rev(){ancestry_root=Self::ancestry_step(path,*authored,ancestry_root)?;}
  let root=crate::content_hash::compact(b"declaration-logical-class-input-v2",&(Bytes(&scalar_root),&references,Bytes(&ancestry_root)))?;
  Some(Self{scalar_root,references,ancestry_root,root})
 }
}

/// Current-stage receipts produced by inheritance/member emission. Exact live
/// rows and protected-list identities must be rechecked by the consumer.
pub(super) struct InheritanceReceipt {pub row:Class,pub overrides_identity:Vec<u8>,pub override_fact:ClassFact,pub ancestry_root:[u8;32],pub ancestry_proof:Vec<(u32,u32,u32,bool)>,pub input:Option<LogicalClassInput>,_reservation:dm_output::retained_memory::AllocationReservation}
#[derive(Default)]
pub(super) struct ClassReceiptFrontier {rows:std::collections::HashMap<u32,std::sync::Arc<InheritanceReceipt>>,order:std::collections::VecDeque<u32>,account:std::sync::Arc<dm_output::retained_memory::AllocationAccount>,hits:usize,misses:usize}
impl ClassReceiptFrontier {
 pub fn get(&mut self,class:u32)->Option<std::sync::Arc<InheritanceReceipt>>{let row=self.rows.get(&class).cloned();if row.is_some(){self.hits+=1}else{self.misses+=1}row}
 pub fn retain(&mut self,class:u32,row:Class,overrides_identity:Vec<u8>,override_fact:ClassFact,ancestry_root:[u8;32],ancestry_proof:Vec<(u32,u32,u32,bool)>,input:Option<LogicalClassInput>){
  let bytes=std::mem::size_of::<InheritanceReceipt>()+64+overrides_identity.capacity()+ancestry_proof.capacity()*std::mem::size_of::<(u32,u32,u32,bool)>()+input.as_ref().map_or(0,|input|input.references.capacity()*std::mem::size_of::<ClassFact>());
  if bytes>7*1024*1024{return;}self.rows.remove(&class);self.order.retain(|old|*old!=class);
  while self.rows.len()>=4096||self.account.live_bytes().saturating_add(bytes)>7*1024*1024{let Some(old)=self.order.pop_front()else{return;};self.rows.remove(&old);}
  let receipt=std::sync::Arc::new(InheritanceReceipt{row,overrides_identity,override_fact,ancestry_root,ancestry_proof,input,_reservation:self.account.reserve(bytes)});self.rows.insert(class,receipt);self.order.push_back(class);
 }
 pub fn charge_retained(&self,ledger:&mut dm_output::retained_memory::RetainedMemoryLedger){self.account.charge(ledger);ledger.add_owned(std::mem::size_of::<Self>()+self.rows.capacity()*(std::mem::size_of::<(u32,std::sync::Arc<InheritanceReceipt>)>()+16)+self.order.capacity()*std::mem::size_of::<u32>());}
 pub fn stats(&self)->(usize,usize){(self.hits,self.misses)}
}
