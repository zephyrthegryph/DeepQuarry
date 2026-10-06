//! Structural syntax results share the common addressed store and ownership DAG.
//! Only current owned structural results are accepted.
use super::StoredChunk;
use dm_store::{Change,Commit,Key,QueryResultDescriptor,QueryResultRecord,QueryResults,Store};
use serde::{Deserialize,Serialize};
use std::{collections::BTreeMap,io::{self,Write},path::Path};
const PIECE:usize=512*1024;
const MAX_BYTES:usize=8*1024*1024;
const MAX_PIECES:usize=16;
const HEAD_BYTES:usize=32*1024;
const RESULTS:&str="frontend-structural-results-v2";
const SELECTORS:&str="frontend-structural-selectors-v2";
#[derive(Serialize,Deserialize)]
struct Header {
 version:u32,compiler:String,source:String,source_len:usize,payload_len:usize,
 #[serde(deserialize_with="pieces")]
 pieces:Vec<QueryResultDescriptor>,
}
fn pieces<'de,D:serde::Deserializer<'de>>(decoder:D)->Result<Vec<QueryResultDescriptor>,D::Error>{
 struct Rows;
 impl<'de> serde::de::Visitor<'de> for Rows {
  type Value=Vec<QueryResultDescriptor>;
  fn expecting(&self,f:&mut std::fmt::Formatter)->std::fmt::Result{write!(f,"at most sixteen structural result pieces")}
  fn visit_seq<A:serde::de::SeqAccess<'de>>(self,mut rows:A)->Result<Self::Value,A::Error>{
   let mut result=Vec::with_capacity(rows.size_hint().unwrap_or(0).min(MAX_PIECES));
   while let Some(row)=rows.next_element()?{if result.len()==MAX_PIECES{return Err(serde::de::Error::custom("structural result extent exceeds bound"));}result.push(row);}Ok(result)
  }
 }decoder.deserialize_seq(Rows)
}
fn invalid(message:&str)->io::Error{io::Error::new(io::ErrorKind::InvalidData,message)}
fn selector_in(namespace:&str,digest:&str)->io::Result<Key>{
 if digest.len()!=64||!digest.bytes().all(|byte|byte.is_ascii_hexdigit()){return Err(invalid("invalid structural source identity"));}
 Ok(Key::new(namespace,format!("{}:{digest}",env!("DM_EMISSION_FINGERPRINT"))))
}
fn selector(digest:&str)->io::Result<Key>{selector_in(SELECTORS,digest)}
pub(super) fn open(root:&Path)->io::Result<Store>{crate::cache_store::open(root.join("frontend-artifacts.redb"))}
pub(super) fn read(root:&Path,digest:&str,len:usize)->io::Result<Option<StoredChunk>>{
 let store=open(root)?;let key=selector(digest)?;
 let selected=store.read_many_bounded(std::slice::from_ref(&key),HEAD_BYTES,HEAD_BYTES,None)?;
 let Some(bytes)=selected.values[0].as_ref()else{return Ok(None)};
 // An exact selector pin protects all immutable children until eager AST restore
 // finishes. No deferred reader escapes this adapter or bypasses the pin.
 let _pin=store.pin_named_root(&selected.witnesses[0],None)?;
 let header:Header=rmp_serde::from_slice(bytes).map_err(io::Error::other)?;
 if header.version!=2||header.compiler!=env!("DM_EMISSION_FINGERPRINT")||header.source!=digest||header.source_len!=len
  ||header.payload_len>MAX_BYTES||header.pieces.is_empty()||header.pieces.len()!=header.payload_len.div_ceil(PIECE){return Err(invalid("invalid structural result header"));}
 let results=QueryResults::new(store,RESULTS)?;
 let mut payload=Vec::with_capacity(header.payload_len);
 for (ordinal,descriptor) in header.pieces.iter().enumerate(){
  if descriptor.key()!=format!("{digest}:{ordinal}"){return Err(invalid("structural result piece order changed"));}
  let mut rows=results.read_many(std::slice::from_ref(descriptor),PIECE,PIECE,None)?;
  let bytes=rows.pop().flatten().ok_or_else(||invalid("structural result piece missing"))?;
  let expected=PIECE.min(header.payload_len-payload.len());
  if bytes.len()!=expected{return Err(invalid("structural result piece extent changed"));}payload.extend_from_slice(&bytes);
 }
 let stored:StoredChunk=rmp_serde::from_slice(&payload).map_err(io::Error::other)?;
 Ok(Some(stored))
}
/// Restore a small selector window under one exact ownership handoff. Raw
/// payload groups stay bounded even when an individual structural row is large.
pub(super) fn read_many(root:&Path,requests:&[(String,usize)],mut visit:impl FnMut(usize,StoredChunk))->io::Result<()> {
 if requests.len()>16{return Err(invalid("structural restoration selector window exceeds bound"));}
 let account=std::sync::Arc::new(dm_work::retained_memory::AllocationAccount::default());
 let _scratch=account.try_reserve(24*1024*1024,24*1024*1024).ok_or_else(||io::Error::new(io::ErrorKind::Unsupported,"structural restoration workspace pressure"))?;
 let store=open(root)?;let keys=requests.iter().map(|(digest,_)|selector(digest)).collect::<io::Result<Vec<_>>>()?;
 let selected=store.read_many_bounded(&keys,HEAD_BYTES,16*HEAD_BYTES,None)?;
 let witnesses=selected.witnesses.iter().zip(&selected.values).filter_map(|(witness,value)|value.as_ref().map(|_|witness.clone())).collect::<Vec<_>>();
 let stage=store.begin_producer_stage(None)?;
 if !witnesses.is_empty()&&stage.retain_named(&witnesses,None)?!=Commit::Applied{return Err(io::Error::new(io::ErrorKind::WouldBlock,"structural restoration selector changed"));}
 let mut headers=Vec::new();
 for(index,((digest,len),bytes))in requests.iter().zip(selected.values).enumerate(){
  let Some(bytes)=bytes else{continue;};let header:Header=rmp_serde::from_slice(&bytes).map_err(io::Error::other)?;
  if header.version!=2||header.compiler!=env!("DM_EMISSION_FINGERPRINT")||header.source!=*digest||header.source_len!=*len||header.payload_len>MAX_BYTES||header.pieces.is_empty()||header.pieces.len()!=header.payload_len.div_ceil(PIECE){return Err(invalid("invalid structural result header"));}
  for(ordinal,descriptor)in header.pieces.iter().enumerate(){if descriptor.key()!=format!("{digest}:{ordinal}"){return Err(invalid("structural result piece order changed"));}}
  headers.push((index,header));
 }
 let results=QueryResults::new(store,RESULTS)?;let mut start=0;
 while start<headers.len(){
  let mut end=start;let mut bytes=0usize;
  while end<headers.len()&&bytes.saturating_add(headers[end].1.payload_len)<=MAX_BYTES{bytes+=headers[end].1.payload_len;end+=1;}
  if end==start{return Err(invalid("structural restoration payload window exceeds bound"));}
  let descriptors=headers[start..end].iter().flat_map(|(_,header)|header.pieces.iter().cloned()).collect::<Vec<_>>();
  let mut pieces=results.read_many(&descriptors,PIECE,MAX_BYTES,None)?.into_iter();
  for(index,header)in &headers[start..end]{
   let mut payload=Vec::with_capacity(header.payload_len);
   for _ in &header.pieces{let bytes=pieces.next().flatten().ok_or_else(||invalid("structural result piece missing"))?;if bytes.len()!=PIECE.min(header.payload_len-payload.len()){return Err(invalid("structural result piece extent changed"));}payload.extend_from_slice(&bytes);}
   let stored:StoredChunk=rmp_serde::from_slice(&payload).map_err(io::Error::other)?;visit(*index,stored);
  }
  start=end;
 }
 // stage remains live through every decode and exact source-bound validation.
 Ok(())
}
/// Existing ordered frontend coordinator owns one bounded producer window.
pub(super) struct Publication {
 store:Store,results:QueryResults,stage:Option<dm_store::ProducerStage>,
 records:Vec<QueryResultRecord>,record_bytes:usize,descriptors:BTreeMap<String,QueryResultDescriptor>,
 headers:Vec<(String,usize,usize,usize)>,chunks:usize,
}
impl Publication {
 pub fn new(store:Store)->io::Result<Self>{Ok(Self{results:QueryResults::new(store.clone(),RESULTS)?,store,stage:None,records:Vec::new(),record_bytes:0,descriptors:BTreeMap::new(),headers:Vec::new(),chunks:0})}
 fn retained_bytes(&self)->usize{
  std::mem::size_of::<Self>()+self.records.capacity()*std::mem::size_of::<QueryResultRecord>()+self.records.iter().map(|row|row.key.capacity()+row.payload.capacity()+row.dependencies.capacity()*std::mem::size_of::<Key>()).sum::<usize>()
  // Producer keys/namespaces have fixed small bounds; this includes descriptor
  // strings, BTree nodes and stage metadata without hydrating any payload.
  +self.descriptors.len()*1024+self.headers.capacity()*std::mem::size_of::<(String,usize,usize,usize)>()+self.headers.iter().map(|row|row.0.capacity()).sum::<usize>()+self.stage.as_ref().map_or(0,dm_store::ProducerStage::retained_bytes)
 }
 fn check_budget(&self,extra:usize)->io::Result<()>{if self.retained_bytes().saturating_add(extra).saturating_add(4*1024*1024)>MAX_BYTES{return Err(invalid("structural publication window allocation bound"));}Ok(())}
 fn stage(&mut self)->io::Result<dm_store::ProducerStage>{if self.stage.is_none(){self.stage=Some(self.store.begin_producer_stage(None)?);}Ok(self.stage.as_ref().unwrap().clone())}
 fn flush_records(&mut self)->io::Result<()>{if self.records.is_empty(){return Ok(());}self.check_budget(0)?;let stage=self.stage()?;let rows=self.results.publish_owned(&self.records,&stage,None)?;for row in rows{self.descriptors.insert(row.key().to_owned(),row);}self.records.clear();self.record_bytes=0;Ok(())}
 fn piece(&mut self,digest:&str,ordinal:usize,payload:Vec<u8>)->io::Result<()>{
  // Payload plus record strings/ownership metadata remains bounded; transport
  // duplicates at most this 2 MiB window while the coordinator borrows syntax.
  let key=format!("{digest}:{ordinal}");
  if let Some(old)=self.records.iter().find(|record|record.key==key){if old.payload!=payload{return Err(invalid("duplicate structural producer piece differs"));}return Ok(());}
  if let Some(old)=self.descriptors.get(&key){let record=QueryResultRecord{key:key.clone(),payload,dependencies:Vec::new()};if self.results.planned_descriptor(&record)?.digest()!=old.digest(){return Err(invalid("repeated structural producer piece differs"));}return Ok(());}
  let charge=payload.capacity()+digest.len()+128;
  if self.record_bytes.saturating_add(charge)>2*1024*1024{self.flush_records()?;}
  self.check_budget(charge)?;self.record_bytes+=charge;self.records.push(QueryResultRecord{key,payload,dependencies:Vec::new()});Ok(())
 }
 pub fn push(&mut self,digest:&str,len:usize,stored:&impl Serialize)->io::Result<()>{
  if self.headers.iter().any(|(source,source_len,_,_)|source==digest&&*source_len==len){return Ok(());}if self.chunks==32{self.flush()?;}selector(digest)?;self.chunks+=1;
  let mut writer=PieceWriter{publication:self,digest,piece:Vec::new(),ordinal:0,written:0,source_len:len};
  let encoded=rmp_serde::encode::write_named(&mut writer,stored);
  if let Err(error)=encoded{return Err(io::Error::other(error));}
  writer.finish()?;Ok(())
 }
 pub fn flush(&mut self)->io::Result<()>{
  if self.stage.is_none()&&self.records.is_empty(){self.headers.clear();self.chunks=0;return Ok(());}self.flush_records()?;
  self.check_budget(0)?;let stage=self.stage()?;let mut changes=Vec::new();let mut edges=BTreeMap::new();
  for(digest,len,payload_len,count)in &self.headers{
   let pieces=(0..*count).map(|ordinal|self.descriptors.get(&format!("{digest}:{ordinal}")).cloned().ok_or_else(||invalid("structural coordinator piece missing"))).collect::<io::Result<Vec<_>>>()?;
   let header=Header{version:2,compiler:env!("DM_EMISSION_FINGERPRINT").into(),source:digest.clone(),source_len:*len,payload_len:*payload_len,pieces};
   let bytes=rmp_serde::to_vec_named(&header).map_err(io::Error::other)?;if bytes.len()>HEAD_BYTES{return Err(invalid("structural selector metadata exceeds bound"));}
   let key=selector(digest)?;edges.insert(key.clone(),header.pieces.iter().map(QueryResultDescriptor::locator).collect());changes.push(Change::Put(key,bytes));
  }
  if !changes.is_empty()&&stage.write_named_owned(&changes,&edges,None)?!=Commit::Applied{return Err(io::Error::new(io::ErrorKind::WouldBlock,"structural selector window conflicted"));}
  // This versioned family has only eager pinned readers. Retire only exact
  // selector/result witnesses authored by this successful producer window;
  // No namespace-wide sweep is performed.
  // The producer stage protects the complete DAG through eligibility handoff.
  let mut children=self.descriptors.values().map(QueryResultDescriptor::locator).collect::<Vec<_>>();
  children.extend(changes.iter().filter_map(|change|match change{Change::Put(key,_)=>Some(key.clone()),_=>None}));
  for group in children.chunks(512){let witnesses=self.store.witness_many(group,8*1024*1024,None)?;if self.store.mark_retirable_roots(&witnesses,None)?!=Commit::Applied{return Err(io::Error::new(io::ErrorKind::WouldBlock,"structural result eligibility window conflicted"));}}
  self.records.clear();self.record_bytes=0;self.descriptors.clear();self.headers.clear();self.chunks=0;self.stage=None;Ok(())
 }
}
struct PieceWriter<'a>{publication:&'a mut Publication,digest:&'a str,piece:Vec<u8>,ordinal:usize,written:usize,source_len:usize}
impl Write for PieceWriter<'_>{
 fn write(&mut self,mut bytes:&[u8])->io::Result<usize>{let length=bytes.len();if self.written.saturating_add(length)>MAX_BYTES{return Err(invalid("structural result serialization exceeds bound"));}self.written+=length;
  while !bytes.is_empty(){let count=(PIECE-self.piece.len()).min(bytes.len());self.piece.extend_from_slice(&bytes[..count]);bytes=&bytes[count..];if self.piece.len()==PIECE{let piece=std::mem::take(&mut self.piece);self.publication.piece(self.digest,self.ordinal,piece)?;self.ordinal+=1;}}
  Ok(length)
 }
 fn flush(&mut self)->io::Result<()>{Ok(())}
}
impl PieceWriter<'_>{fn finish(mut self)->io::Result<()>{if !self.piece.is_empty(){self.publication.piece(self.digest,self.ordinal,std::mem::take(&mut self.piece))?;self.ordinal+=1;}if self.written>0{self.publication.headers.push((self.digest.into(),self.source_len,self.written,self.ordinal));}Ok(())}}
