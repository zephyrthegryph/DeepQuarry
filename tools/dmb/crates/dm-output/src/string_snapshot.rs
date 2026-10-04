//! Addressed immutable string blocks. Input keys consume exact current values;
//! origin/table IDs live only in the ordered directory. Cold hydration is eager.
use byond_dmb::dmb::DmString;
use dm_store::{Store,Key,QueryResults,QueryResultRecord,QueryResultDescriptor,ProducerStage,Commit};
use serde::{Serialize,Deserialize};
use sha2::{Digest,Sha256};
use std::{io,collections::BTreeMap};
const ROW_BYTES:usize=1024*1024;
const BLOCK_ROWS:usize=1024;
const BLOCKS:usize=32768;
const WINDOW:usize=128;
const RESULTS:&str="physical-string-results-v1";
const SELECTORS:&str="physical-string-selectors-v1";
#[derive(Clone,Serialize,Deserialize)]
pub struct AddressedStrings{version:u8,count:usize,directory:QueryResultDescriptor}
impl AddressedStrings{pub fn ownership_key(&self)->Key{self.directory.locator()}}
#[derive(Serialize,Deserialize)]
struct Block{key:String,count:usize,selector:Key,result:QueryResultDescriptor}
#[derive(Serialize,Deserialize)]
struct Part{key:String,count:usize,result:QueryResultDescriptor}
#[derive(Serialize,Deserialize)]
struct Directory{version:u8,count:usize,#[serde(deserialize_with="bounded_parts")] parts:Vec<Part>}
#[derive(Serialize,Deserialize)]
struct BlockPage{version:u8,count:usize,#[serde(deserialize_with="bounded_blocks")] blocks:Vec<Block>}
fn bounded_blocks<'de,D:serde::Deserializer<'de>>(d:D)->Result<Vec<Block>,D::Error>{
 struct Rows;impl<'de>serde::de::Visitor<'de> for Rows{type Value=Vec<Block>;fn expecting(&self,f:&mut std::fmt::Formatter)->std::fmt::Result{write!(f,"bounded string directory")}
 fn visit_seq<A:serde::de::SeqAccess<'de>>(self,mut seq:A)->Result<Self::Value,A::Error>{let mut rows=Vec::new();while let Some(row)=seq.next_element()?{if rows.len()>=WINDOW{return Err(serde::de::Error::custom("string block count bound"));}rows.push(row);}Ok(rows)}}d.deserialize_seq(Rows)
}
fn bounded_parts<'de,D:serde::Deserializer<'de>>(d:D)->Result<Vec<Part>,D::Error>{
 struct Rows;impl<'de>serde::de::Visitor<'de> for Rows{type Value=Vec<Part>;fn expecting(&self,f:&mut std::fmt::Formatter)->std::fmt::Result{write!(f,"bounded string directory pages")}
 fn visit_seq<A:serde::de::SeqAccess<'de>>(self,mut seq:A)->Result<Self::Value,A::Error>{let mut rows=Vec::new();while let Some(row)=seq.next_element()?{if rows.len()>=BLOCKS/WINDOW{return Err(serde::de::Error::custom("string directory page count bound"));}rows.push(row);}Ok(rows)}}d.deserialize_seq(Rows)
}
fn applied(value:Commit)->io::Result<()>{if value==Commit::Applied{Ok(())}else{Err(io::Error::new(io::ErrorKind::WouldBlock,"string snapshot publication conflict"))}}
fn invalid(message:&str)->io::Error{io::Error::new(io::ErrorKind::InvalidData,message)}
fn key(rows:&[DmString])->String{let mut hash=Sha256::new();hash.update(b"physical-string-block-input-v1");hash.update((rows.len()as u64).to_le_bytes());for row in rows{hash.update(row.data.content_digest());hash.update(row.long_chunks.to_le_bytes());}format!("block:{:x}",hash.finalize())}
fn retain(store:&Store,stage:&ProducerStage,keys:&[Key])->io::Result<()>{let witnessed=store.witness_many(keys,4096,None)?;if witnessed.iter().any(|row|row.value_digest.is_none()){return Err(invalid("string result disappeared"));}applied(stage.retain_named(&witnessed,None)?)}
pub fn publish(store:&Store,strings:&[DmString])->io::Result<(AddressedStrings,ProducerStage)>{
 if strings.len()>2_000_000{return Err(invalid("string snapshot row bound"));}
 let results=QueryResults::new(store.clone(),RESULTS)?;let stage=store.begin_producer_stage(None)?;
 let selectors=dm_store::PackedRecords::new(store.clone(),SELECTORS)?;
 let mut plans=Vec::new();let mut at=0usize;
 while at<strings.len(){let start=at;let mut bytes=0usize;
  while at<strings.len(){let next=strings[at].data.len().saturating_mul(2).saturating_add(64);if next>ROW_BYTES/2{return Err(io::Error::new(io::ErrorKind::Unsupported,"large string requires legacy snapshot"));}if at>start&&(bytes.saturating_add(next)>ROW_BYTES/2||at-start>=BLOCK_ROWS){break;}bytes+=next;at+=1;if at-start>=64&&strings[at-1].data.content_digest()[0]&63==0{break;}}
  if plans.len()>=BLOCKS{return Err(io::Error::new(io::ErrorKind::Unsupported,"string directory requires legacy snapshot"));}
  plans.push((start,at,key(&strings[start..at])));
 }
 let mut parts=Vec::new();let mut reused=0usize;let mut written=0usize;
 for window in plans.chunks(WINDOW){
  let window_stage=store.begin_producer_stage(None)?;let mut blocks=Vec::with_capacity(window.len());
  let names:Vec<_>=window.iter().map(|(_,_,key)|key.clone()).collect();
  let selected=selectors.read_many(&names,4096,512*1024,None)?;if selected.len()!=window.len(){return Err(invalid("string selector window extent"));}
  let mut descriptors=vec![None;window.len()];let mut keep=Vec::new();let mut missing=Vec::new();
  for(at,((_,_,input),bytes))in window.iter().zip(selected).enumerate(){
   if let Some(bytes)=bytes{let descriptor:QueryResultDescriptor=rmp_serde::from_slice(&bytes).map_err(io::Error::other)?;
    if descriptor.key()!=input{return Err(invalid("string selector input mismatch"));}results.validate_descriptor(&descriptor)?;
    keep.push(selectors.locator_key(input));keep.push(descriptor.locator());descriptors[at]=Some(descriptor);reused+=1;
   }else{missing.push(at);}
  }
  if !keep.is_empty(){retain(store,&window_stage,&keep)?;}
  let mut selector_rows=Vec::new();let mut edges=BTreeMap::new();
  for group in missing.chunks(4){
   let mut records=Vec::new();
   for at in group{let(start,end,input)=&window[*at];let payload=rmp_serde::to_vec_named(&strings[*start..*end]).map_err(io::Error::other)?;if payload.len()>ROW_BYTES{return Err(invalid("string result byte bound"));}written+=payload.len();records.push(QueryResultRecord{key:input.clone(),payload,dependencies:Vec::new()});}
   let published=results.publish_owned(&records,&window_stage,None)?;if published.len()!=group.len(){return Err(invalid("string result window extent"));}
   for(at,descriptor)in group.iter().zip(published){let input=&window[*at].2;let encoded=rmp_serde::to_vec(&descriptor).map_err(io::Error::other)?;edges.insert(selectors.locator_key(input),vec![descriptor.locator()]);selector_rows.push((input.clone(),encoded));descriptors[*at]=Some(descriptor);}
  }
  if !selector_rows.is_empty(){applied(selectors.write_many_owned(&selector_rows,&edges,&window_stage,None)?)?;}
  for((start,end,input),descriptor)in window.iter().zip(descriptors){blocks.push(Block{key:input.clone(),count:end-start,selector:selectors.locator_key(input),result:descriptor.ok_or_else(||invalid("string result missing"))?});}
  let count=blocks.iter().map(|block|block.count).sum();let children=blocks.iter().map(|block|block.selector.clone()).collect();
  let payload=rmp_serde::to_vec_named(&BlockPage{version:1,count,blocks}).map_err(io::Error::other)?;
  if payload.len()>ROW_BYTES{return Err(invalid("string ownership page byte bound"));}
  let input=format!("page:{:x}",Sha256::digest(&payload));let mut published=results.publish_owned(&[QueryResultRecord{key:input.clone(),payload,dependencies:children}],&stage,None)?;
  let result=published.pop().ok_or_else(||invalid("string ownership page extent"))?;parts.push(Part{key:input,count,result});
  window_stage.mark_complete_packed_members(None)?;drop(window_stage);
 }
 let children=parts.iter().map(|part|part.result.locator()).collect();
 let payload=rmp_serde::to_vec_named(&Directory{version:1,count:strings.len(),parts}).map_err(io::Error::other)?;
 if payload.len()>ROW_BYTES{return Err(io::Error::new(io::ErrorKind::Unsupported,"string directory byte bound"));}
 let input=format!("directory:{:x}",Sha256::digest(&payload));
 let mut descriptors=results.publish_owned(&[QueryResultRecord{key:input,payload,dependencies:children}],&stage,None)?;
 let directory=descriptors.pop().ok_or_else(||invalid("string directory extent"))?;
 if std::env::var_os("DM_BUILD_TRACE").is_some(){eprintln!("DM_BUILD_TRACE string snapshot producer: blocks={} reused={reused} encoded_bytes={written}",plans.len());}
 Ok((AddressedStrings{version:1,count:strings.len(),directory},stage))
}
pub fn hydrate(store:&Store,handle:&AddressedStrings)->io::Result<Vec<DmString>>{
 if handle.version!=1||handle.count>2_000_000{return Err(invalid("string snapshot shape"));}
 let results=QueryResults::new(store.clone(),RESULTS)?;let selectors=dm_store::PackedRecords::new(store.clone(),SELECTORS)?;results.validate_descriptor(&handle.directory)?;
 let witnesses=store.witness_many(&[handle.directory.locator()],4096,None)?;let witness=witnesses.first().ok_or_else(||invalid("string directory witness"))?;
 let _pin=store.pin_named_root(witness,None)?;
 let bytes=results.read_many(&[handle.directory.clone()],ROW_BYTES,ROW_BYTES,None)?.into_iter().next().flatten().ok_or_else(||invalid("string directory absent"))?;
 if handle.directory.key()!=format!("directory:{:x}",Sha256::digest(&bytes)){return Err(invalid("string directory identity"));}
 let directory:Directory=rmp_serde::from_slice(&bytes).map_err(io::Error::other)?;
 if directory.version!=1||directory.count!=handle.count{return Err(invalid("string directory shape"));}
 let mut strings=Vec::new();
 for part in directory.parts{
  if part.result.key()!=part.key||part.count>BLOCK_ROWS*WINDOW{return Err(invalid("string directory page shape"));}
  let bytes=results.read_many(&[part.result],ROW_BYTES,ROW_BYTES,None)?.into_iter().next().flatten().ok_or_else(||invalid("string directory page absent"))?;
  if part.key!=format!("page:{:x}",Sha256::digest(&bytes)){return Err(invalid("string directory page identity"));}
  let page:BlockPage=rmp_serde::from_slice(&bytes).map_err(io::Error::other)?;if page.version!=1||page.count!=part.count{return Err(invalid("string directory page count"));}
  let before=strings.len();
  for group in page.blocks.chunks(4){let descriptors:Vec<_>=group.iter().map(|block|block.result.clone()).collect();let payloads=results.read_many(&descriptors,ROW_BYTES,4*ROW_BYTES,None)?;
   if payloads.len()!=group.len(){return Err(invalid("string block read extent"));}
   for(block,bytes)in group.iter().zip(payloads){
    if block.result.key()!=block.key||block.count>BLOCK_ROWS||block.selector!=selectors.locator_key(&block.key){return Err(invalid("string block shape"));}
    let bytes=bytes.ok_or_else(||invalid("string block absent"))?;let rows:DecodedRows=rmp_serde::from_slice(&bytes).map_err(io::Error::other)?;let rows=rows.0;
    if rows.len()!=block.count||key(&rows)!=block.key||strings.len().saturating_add(rows.len())>handle.count{return Err(invalid("string block content mismatch"));}strings.extend(rows);
   }
  }
  if strings.len()-before!=part.count{return Err(invalid("string page coverage"));}
 }
 if strings.len()!=handle.count{return Err(invalid("string snapshot coverage"));}Ok(strings)
}
struct DecodedRows(Vec<DmString>);
#[derive(Deserialize)]
struct DecodedString{#[serde(deserialize_with="bounded_bytes")] data:Vec<u8>,long_chunks:u16}
fn bounded_bytes<'de,D:serde::Deserializer<'de>>(d:D)->Result<Vec<u8>,D::Error>{
 struct Bytes;impl<'de>serde::de::Visitor<'de> for Bytes{type Value=Vec<u8>;fn expecting(&self,f:&mut std::fmt::Formatter)->std::fmt::Result{write!(f,"bounded string bytes")}
 fn visit_seq<A:serde::de::SeqAccess<'de>>(self,mut seq:A)->Result<Self::Value,A::Error>{let mut bytes=Vec::new();while let Some(byte)=seq.next_element()?{if bytes.len()>=ROW_BYTES{return Err(serde::de::Error::custom("string byte bound"));}bytes.push(byte);}Ok(bytes)}}d.deserialize_seq(Bytes)
}
impl<'de>Deserialize<'de> for DecodedRows{fn deserialize<D:serde::Deserializer<'de>>(d:D)->Result<Self,D::Error>{
 struct Rows;impl<'de>serde::de::Visitor<'de> for Rows{type Value=DecodedRows;fn expecting(&self,f:&mut std::fmt::Formatter)->std::fmt::Result{write!(f,"bounded string rows")}
 fn visit_seq<A:serde::de::SeqAccess<'de>>(self,mut seq:A)->Result<Self::Value,A::Error>{let mut rows=Vec::new();let mut bytes=0usize;while let Some(row)=seq.next_element::<DecodedString>()?{bytes=bytes.saturating_add(row.data.capacity());if rows.len()>=BLOCK_ROWS||bytes>ROW_BYTES{return Err(serde::de::Error::custom("string row byte/count bound"));}rows.push(DmString{data:row.data.into(),long_chunks:row.long_chunks});}Ok(DecodedRows(rows))}}d.deserialize_seq(Rows)
}}
