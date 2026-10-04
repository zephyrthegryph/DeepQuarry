//! Exact rendered list outputs keyed by the original immutable projection
//! producer. The generic addressed map owns every result through leaf edges.
use std::{io,sync::Arc,collections::BTreeMap};
use serde::{Serialize,Deserialize};
use sha2::{Digest,Sha256};
use dm_store::{AddressedMap,AddressedValue,Store,Key,Change,Commit,QueryResults,QueryResultRecord,ProducerStage,RootPin,ScopedRootPublisher,Digest256};
const RESULTS:&str="projected-list-wire-results-v1";
const INPUTS:&str="projected-list-wire-inputs-v1";
const HEADS:&str="projected-list-wire-heads-v1";
const GROUPS:&str="projected-list-wire-stages-v1";
fn invalid(s:&str)->io::Error{io::Error::new(io::ErrorKind::InvalidData,s)}
fn applied(c:Commit)->io::Result<()>{if c==Commit::Applied{Ok(())}else{Err(io::Error::new(io::ErrorKind::WouldBlock,"projected output ownership conflict"))}}
#[derive(Clone,PartialEq,Serialize,Deserialize)]struct Value([u8;32]);
impl AddressedValue for Value{fn retained_bytes(&self)->usize{32}}
#[derive(Serialize,Deserialize)]struct Head{version:u8,ownership_policy:u8,map:AddressedMap<Value>}
pub(crate) struct ProjectedOutputs{store:Store,results:QueryResults,publisher:ScopedRootPublisher,_old:Option<RootPin>,map:AddressedMap<Value>,outer:ProducerStage,local:ProducerStage,pending:Vec<QueryResultRecord>,pending_bytes:usize,roots:Vec<Key>,inputs:Vec<Key>,disabled:bool,hits:usize,renders:usize,_phase:crate::retained_memory::AllocationReservation}
impl ProjectedOutputs{
 pub fn open(store:Store,scope:&str,account:&Arc<crate::retained_memory::AllocationAccount>)->io::Result<Self>{
  // Preserve existing generic map32MiB overlay, two4MiB demand-cache limits,
  // and bounded2MiB publication payload; this phase reservation charges growth.
  let phase=account.reserve(32*1024*1024+8*1024*1024+2*1024*1024);
  let results=QueryResults::new(store.clone(),RESULTS)?;let publisher=ScopedRootPublisher::new(store.clone(),"projected-list-wire-current-v1",scope)?;let old=publisher.pin_current(None)?;
  let mut map=AddressedMap::default();if let Some(pin)=&old{let raw=store.read_many_bounded(std::slice::from_ref(pin.root()),64*1024,64*1024,None)?.values.pop().flatten().ok_or_else(||invalid("projected output head missing"))?;if pin.root().namespace!=HEADS||pin.root().name!=format!("{:x}",Sha256::digest(&raw)){return Err(invalid("projected output head identity"));}let head:Head=serde_json::from_slice(&raw).map_err(io::Error::other)?;if head.version!=1||head.ownership_policy!=1||head.map.ownership_key().is_none(){return Err(invalid("projected output schema"));}map=head.map;map.bind(&store)?;}
  let outer=store.begin_producer_stage(None)?;let local=store.begin_producer_stage(None)?;
  Ok(Self{store,results,publisher,_old:old,map,outer,local,pending:Vec::new(),pending_bytes:0,roots:Vec::new(),inputs:Vec::new(),disabled:false,hits:0,renders:0,_phase:phase})
 }
 fn descriptor(&self,key:&str,value:&Value)->io::Result<dm_store::QueryResultDescriptor>{self.results.descriptor_from_identity(key.to_owned(),Digest256::new(value.0),&[Key::new(INPUTS,key)])}
 fn retain(&self,stage:&ProducerStage,keys:&[Key])->io::Result<()>{let witnesses=self.store.witness_many(keys,1024*1024,None)?;if witnesses.iter().any(|w|w.value_digest.is_none()){return Err(invalid("projected output root missing"));}applied(stage.retain_named(&witnesses,None)?)}
 pub fn read(&mut self,key:&str)->io::Result<Option<Arc<[u8]>>>{if self.disabled{return Ok(None);}if let Some(record)=self.pending.iter().find(|record|record.key==key){self.hits+=1;return Ok(Some(Arc::from(record.payload.as_slice())));}let Some(value)=self.map.get(key)?else{return Ok(None);};let result=self.descriptor(key,&value)?;self.retain(&self.local,&[result.locator()])?;let bytes=self.results.read_many(&[result.clone()],1024*1024,1024*1024,None)?.pop().flatten().ok_or_else(||invalid("owned projected output missing"))?;self.roots.push(result.locator());self.hits+=1;if self.roots.len()>=64{self.flush()?;}Ok(Some(bytes.into()))}
 pub fn record(&mut self,key:String,bytes:&[u8])->io::Result<()>{if self.disabled||bytes.len()>1024*1024{return Ok(());}if self.map.len()>=100000||self.map.retained_bytes().saturating_add(512)>32*1024*1024{self.disabled=true;return Ok(());}let value=Value(Sha256::digest(bytes).into());if self.map.get(&key)?.as_ref()==Some(&value){return Ok(());}if self.pending_bytes.saturating_add(bytes.len())>2*1024*1024{self.flush()?;}let input=Key::new(INPUTS,&key);let record=QueryResultRecord{key:key.clone(),payload:bytes.to_vec(),dependencies:vec![input.clone()]};let result=self.results.planned_descriptor(&record)?;self.map.insert(key,value)?;self.pending_bytes+=record.payload.len();self.pending.push(record);self.inputs.push(input);self.roots.push(result.locator());self.renders+=1;if self.pending.len()>=8||self.roots.len()>=64{self.flush()?;}Ok(())}
 fn flush(&mut self)->io::Result<()>{if self.roots.is_empty(){return Ok(());}if !self.pending.is_empty(){let changes:Vec<_>=self.pending.iter().map(|r|Change::Put(r.dependencies[0].clone(),r.key.as_bytes().to_vec())).collect();applied(self.local.write_named_owned(&changes,&BTreeMap::new(),None)?)?;self.results.publish_owned(&self.pending,&self.local,None)?;}
  self.roots.sort();self.roots.dedup();let payload=serde_json::to_vec(&self.roots).map_err(io::Error::other)?;let key=Key::new(GROUPS,format!("{:x}",Sha256::digest(&payload)));let edges=BTreeMap::from([(key.clone(),self.roots.clone())]);applied(self.local.write_named_owned(&[Change::Put(key.clone(),payload)],&edges,None)?)?;self.retain(&self.outer,std::slice::from_ref(&key))?;self.local.mark_complete_packed_members(None)?;let mut named=self.inputs.clone();named.push(key);let witnesses=self.store.witness_many(&named,1024*1024,None)?;applied(self.store.mark_retirable_roots(&witnesses,None)?)?;self.pending.clear();self.pending_bytes=0;self.roots.clear();self.inputs.clear();self.local=self.store.begin_producer_stage(None)?;Ok(())
 }
 pub fn finish(mut self,successful:bool)->io::Result<()>{if !successful{return Ok(());}if self.disabled{if std::env::var_os("DM_BUILD_TRACE").is_some(){eprintln!("DM_BUILD_TRACE projected output cache: bounded producer pressure; retained current scope unchanged");}return Ok(());}self.flush()?;
  let results=self.results.clone();let captured=self.map.capture_owned_with_dependencies(&self.store,&self.outer,&|key,value|Ok(vec![results.descriptor_from_identity(key.to_owned(),Digest256::new(value.0),&[Key::new(INPUTS,key)])?.locator()]));
  let(map,root)=match captured{Ok(value)=>value,Err(error)if error.kind()==io::ErrorKind::Unsupported=>{if std::env::var_os("DM_BUILD_TRACE").is_some(){eprintln!("DM_BUILD_TRACE projected output capture fallback: {error}");}return Ok(());},Err(error)=>return Err(error)};
  let payload=serde_json::to_vec(&Head{version:1,ownership_policy:1,map}).map_err(io::Error::other)?;if payload.len()>64*1024{return Err(invalid("projected output head bound"));}let key=Key::new(HEADS,format!("{:x}",Sha256::digest(&payload)));let edges=BTreeMap::from([(key.clone(),vec![root])]);applied(self.outer.write_named_owned(&[Change::Put(key.clone(),payload)],&edges,None)?)?;let witness=self.store.witness_many(std::slice::from_ref(&key),4096,None)?.pop().ok_or_else(||invalid("projected output head witness"))?;let _pin=self.publisher.publish(&witness,None)?;self.outer.mark_complete_packed_members(None)?;applied(self.store.mark_retirable_roots(&[witness],None)?)?;
  if std::env::var_os("DM_BUILD_TRACE").is_some(){eprintln!("DM_BUILD_TRACE projected output producer: persisted_hits={} actual_renders={} indexed_outputs={}",self.hits,self.renders,self.map.len());}Ok(())
 }
}
