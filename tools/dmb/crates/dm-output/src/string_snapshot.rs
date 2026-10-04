//! Addressed immutable string blocks. Input keys consume exact current values;
//! origin/table IDs live only in the ordered directory. Owned reads are bounded.
//! Version 4 carries checked native len+1 totals through the authenticated tree;
//! legacy summaries remain unknown and use the encoder bounded prepass.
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
#[derive(Clone,Serialize,Deserialize)]
struct Block{#[serde(default)]total_bytes:Option<usize>,key:String,count:usize,selector:Key,result:QueryResultDescriptor}
#[derive(Clone,Serialize,Deserialize)]
struct Part{#[serde(default)]total_bytes:Option<usize>,key:String,count:usize,result:QueryResultDescriptor,#[serde(default)]height:u8}
#[derive(Clone,Serialize,Deserialize)]
struct PartBranch{#[serde(default)]total_bytes:Option<usize>,version:u8,count:usize,height:u8,children:[Part;2]}
#[derive(Serialize,Deserialize)]
struct Directory{#[serde(default)]total_bytes:Option<usize>,version:u8,count:usize,#[serde(default)]lookup_identity:[u8;32],#[serde(default,deserialize_with="bounded_lookups")]lookups:Vec<crate::string_lookup::LookupRoot>,#[serde(deserialize_with="bounded_parts")] parts:Vec<Part>}
#[derive(Serialize,Deserialize)]
struct BlockPage{#[serde(default)]total_bytes:Option<usize>,version:u8,count:usize,#[serde(deserialize_with="bounded_blocks")] blocks:Vec<Block>}
fn bounded_lookups<'de,D:serde::Deserializer<'de>>(d:D)->Result<Vec<crate::string_lookup::LookupRoot>,D::Error>{struct Rows;impl<'de>serde::de::Visitor<'de> for Rows{type Value=Vec<crate::string_lookup::LookupRoot>;fn expecting(&self,f:&mut std::fmt::Formatter)->std::fmt::Result{write!(f,"bounded lookup forest")}fn visit_seq<A:serde::de::SeqAccess<'de>>(self,mut seq:A)->Result<Self::Value,A::Error>{let mut rows=Vec::new();while let Some(row)=seq.next_element()?{if rows.len()>=256{return Err(serde::de::Error::custom("lookup forest bound"));}rows.push(row);}Ok(rows)}}d.deserialize_seq(Rows)}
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
pub(crate) fn encoded_total(rows:&[DmString])->io::Result<usize>{rows.iter().try_fold(0usize,|total,row|total.checked_add(row.data.len()).and_then(|n|n.checked_add(1)).ok_or_else(||invalid("string total overflow")))}
fn combine_totals(values:impl IntoIterator<Item=Option<usize>>)->io::Result<Option<usize>>{let mut total=0usize;for value in values{let Some(value)=value else{return Ok(None)};total=total.checked_add(value).ok_or_else(||invalid("string total overflow"))?;}Ok(Some(total))}
fn key(rows:&[DmString])->String{let mut hash=Sha256::new();hash.update(b"physical-string-block-input-v1");hash.update((rows.len()as u64).to_le_bytes());for row in rows{hash.update(row.data.content_digest());hash.update(row.long_chunks.to_le_bytes());}format!("block:{:x}",hash.finalize())}
fn retain(store:&Store,stage:&ProducerStage,keys:&[Key])->io::Result<()>{let witnessed=store.witness_many(keys,8*1024*1024,None)?;if witnessed.iter().any(|row|row.value_digest.is_none()){return Err(invalid("string result disappeared"));}applied(stage.retain_named(&witnessed,None)?)}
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
  for((start,end,input),descriptor)in window.iter().zip(descriptors){blocks.push(Block{total_bytes:Some(encoded_total(&strings[*start..*end])?),key:input.clone(),count:end-start,selector:selectors.locator_key(input),result:descriptor.ok_or_else(||invalid("string result missing"))?});}
  let count=blocks.iter().map(|block|block.count).sum();let children=blocks.iter().map(|block|block.selector.clone()).collect();
  let total_bytes=combine_totals(blocks.iter().map(|block|block.total_bytes))?;let payload=rmp_serde::to_vec_named(&BlockPage{total_bytes,version:1,count,blocks}).map_err(io::Error::other)?;
  if payload.len()>ROW_BYTES{return Err(invalid("string ownership page byte bound"));}
  let input=format!("page:{:x}",Sha256::digest(&payload));let mut published=results.publish_owned(&[QueryResultRecord{key:input.clone(),payload,dependencies:children}],&stage,None)?;
  let result=published.pop().ok_or_else(||invalid("string ownership page extent"))?;parts.push(Part{total_bytes,key:input,count,result,height:0});
  window_stage.mark_complete_packed_members(None)?;drop(window_stage);
 }
 let parts=compose_parts(store,&results,&stage,parts)?;
 let lookup=crate::string_lookup::publish(store,strings,&stage)?;let mut children:Vec<_>=parts.iter().map(|part|part.result.locator()).collect();children.push(lookup.result.locator());
 let total_bytes=combine_totals(parts.iter().map(|part|part.total_bytes))?;let payload=rmp_serde::to_vec_named(&Directory{total_bytes,version:4,count:strings.len(),lookup_identity:crate::string_lookup::extend_identity([0;32],strings,0),parts,lookups:vec![lookup]}).map_err(io::Error::other)?;
 if payload.len()>ROW_BYTES{return Err(io::Error::new(io::ErrorKind::Unsupported,"string directory byte bound"));}
 let input=format!("directory:{:x}",Sha256::digest(&payload));
 let mut descriptors=results.publish_owned(&[QueryResultRecord{key:input,payload,dependencies:children}],&stage,None)?;
 let directory=descriptors.pop().ok_or_else(||invalid("string directory extent"))?;
 if std::env::var_os("DM_BUILD_TRACE").is_some(){eprintln!("DM_BUILD_TRACE string snapshot producer: blocks={} reused={reused} encoded_bytes={written}",plans.len());}
 Ok((AddressedStrings{version:4,count:strings.len(),directory},stage))
}
fn compose_parts(store:&Store,results:&QueryResults,stage:&ProducerStage,parts:Vec<Part>)->io::Result<Vec<Part>>{
 let keys:Vec<_>=parts.iter().map(|part|part.result.locator()).collect();for window in keys.chunks(256){retain(store,stage,window)?;}let mut frontier:Vec<Part>=Vec::new();for mut part in parts{if part.height>31{return Err(invalid("string part height"));}loop{let Some(previous)=frontier.last()else{break};if previous.height!=part.height{break;}let left=frontier.pop().expect("part frontier last");let count=left.count.checked_add(part.count).filter(|count|*count<=2_000_000).ok_or_else(||invalid("string part count"))?;let height=left.height.checked_add(1).filter(|height|*height<=31).ok_or_else(||invalid("string part carry height"))?;let total_bytes=combine_totals([left.total_bytes,part.total_bytes])?;let children=[left,part];let dependencies=children.iter().map(|part|part.result.locator()).collect();let payload=rmp_serde::to_vec_named(&PartBranch{total_bytes,version:1,count,height,children}).map_err(io::Error::other)?;if payload.len()>ROW_BYTES{return Err(invalid("string part branch bytes"));}let key=format!("part-node:{:x}",Sha256::digest(&payload));let result=results.publish_owned(&[QueryResultRecord{key:key.clone(),payload,dependencies}],stage,None)?.pop().ok_or_else(||invalid("string part branch publication"))?;part=Part{total_bytes,key,count,result,height};}frontier.push(part);}if frontier.len()>32||frontier.windows(2).any(|pair|pair[0].height<=pair[1].height){return Err(invalid("string part frontier order"));}Ok(frontier)
}
pub fn hydrate(store:&Store,handle:&AddressedStrings)->io::Result<Vec<DmString>>{
 if handle.version>=3{return StringReader::open(store.clone(),handle.clone())?.hydrate();}
 if !matches!(handle.version,1|2|3|4)||handle.count>2_000_000{return Err(invalid("string snapshot shape"));}
 let results=QueryResults::new(store.clone(),RESULTS)?;let selectors=dm_store::PackedRecords::new(store.clone(),SELECTORS)?;results.validate_descriptor(&handle.directory)?;
 let witnesses=store.witness_many(&[handle.directory.locator()],4096,None)?;let witness=witnesses.first().ok_or_else(||invalid("string directory witness"))?;
 let _pin=store.pin_named_root(witness,None)?;
 let bytes=results.read_many(&[handle.directory.clone()],ROW_BYTES,ROW_BYTES,None)?.into_iter().next().flatten().ok_or_else(||invalid("string directory absent"))?;
 if handle.directory.key()!=format!("directory:{:x}",Sha256::digest(&bytes)){return Err(invalid("string directory identity"));}
 let directory:Directory=rmp_serde::from_slice(&bytes).map_err(io::Error::other)?;
 if directory.version!=handle.version||directory.count!=handle.count{return Err(invalid("string directory shape"));}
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

struct LeasedRows{rows:Vec<DmString>,_reservation:crate::retained_memory::AllocationReservation}
#[derive(Clone)]
pub struct StringRow {rows:std::sync::Arc<LeasedRows>,index:usize}
impl StringRow{pub(crate) fn resident(row:DmString,account:&std::sync::Arc<crate::retained_memory::AllocationAccount>)->Self{Self{rows:std::sync::Arc::new(LeasedRows{rows:vec![row],_reservation:account.reserve(std::mem::size_of::<DmString>()+128)}),index:0}}pub fn row(&self)->&DmString{&self.rows.rows[self.index]}pub fn value(&self)->StringValue{StringValue(self.clone())}}
#[derive(Clone)]
pub struct StringValue(StringRow);
impl std::ops::Deref for StringValue{type Target=[u8];fn deref(&self)->&[u8]{self.0.row().data.as_slice()}}
impl AsRef<[u8]> for StringValue{fn as_ref(&self)->&[u8]{self}}
struct PageWindow{start:usize,blocks:Vec<Block>}
struct RowWindow{start:usize,rows:std::sync::Arc<LeasedRows>}
/// One immutable rooted directory; pages and decoded rows are demand windows.
/// Returned values retain their block lease even after the optional cache evicts.
pub struct StringReader{store:Store,results:QueryResults,selectors:dm_store::PackedRecords,handle:AddressedStrings,parts:Vec<(usize,Part)>,_pin:dm_store::RootPin,page:std::sync::Mutex<Option<PageWindow>>,rows:std::sync::Mutex<Option<RowWindow>>,account:std::sync::Arc<crate::retained_memory::AllocationAccount>,branches:std::sync::Mutex<(usize,std::collections::HashMap<String,PartBranch>)>,lookups:Vec<(usize,crate::string_lookup::LookupRoot,crate::string_lookup::LookupIndex)>,lookup_identity:[u8;32],total_bytes:Option<usize>}
impl StringReader{
 pub fn open(store:Store,handle:AddressedStrings)->io::Result<Self>{
  if !matches!(handle.version,1|2|3|4)||handle.count>2_000_000{return Err(invalid("string snapshot shape"));}
  let results=QueryResults::new(store.clone(),RESULTS)?;results.validate_descriptor(&handle.directory)?;
  let witness=store.witness_many(&[handle.directory.locator()],4096,None)?.into_iter().next().ok_or_else(||invalid("string directory witness"))?;
  let pin=store.pin_named_root(&witness,None)?;
  let bytes=results.read_many(&[handle.directory.clone()],ROW_BYTES,ROW_BYTES,None)?.into_iter().next().flatten().ok_or_else(||invalid("string directory missing"))?;
  if handle.directory.key()!=format!("directory:{:x}",Sha256::digest(&bytes)){return Err(invalid("string directory identity"));}
  let directory:Directory=rmp_serde::from_slice(&bytes).map_err(io::Error::other)?;
  if directory.version!=handle.version||directory.count!=handle.count{return Err(invalid("string directory shape"));}
  let mut parts=Vec::new();let mut count=0usize;
  for part in directory.parts{if part.count==0||part.height>31||part.count>2_000_000||(part.height==0&&part.count>BLOCK_ROWS*WINDOW)||part.result.key()!=part.key{return Err(invalid("string part shape"));}parts.push((count,part));count=count.checked_add(parts.last().expect("just inserted").1.count).ok_or_else(||invalid("string part overflow"))?;}
  if count!=handle.count{return Err(invalid("string directory coverage"));}
  let total_bytes=if handle.version>=4{let total=combine_totals(parts.iter().map(|(_,part)|part.total_bytes))?;if total!=directory.total_bytes{return Err(invalid("string total coverage"));}total}else{None};
  let mut lookups=Vec::new();let mut covered=0usize;let lookup_cache=std::sync::Arc::new(crate::string_lookup::LookupCache::default());for root in directory.lookups{let index=crate::string_lookup::LookupIndex::open(&store,&root,lookup_cache.clone())?;let start=covered;covered=covered.checked_add(root.count).ok_or_else(||invalid("lookup forest overflow"))?;lookups.push((start,root,index));}if handle.version>=2&&(covered!=handle.count||lookups.is_empty()){return Err(invalid("lookup forest coverage"));}
  Ok(Self{total_bytes,branches:Default::default(),lookup_identity:directory.lookup_identity,lookups,selectors:dm_store::PackedRecords::new(store.clone(),SELECTORS)?,store,results,handle,parts,_pin:pin,page:Default::default(),rows:Default::default(),account:Default::default()})
 }
 pub fn publish_append_in(&self,store:&Store,suffix:&[DmString])->io::Result<(AddressedStrings,ProducerStage)>{
  if !self.store.same_store(store){return Err(invalid("string prefix belongs to another store"));}
  if suffix.is_empty(){let stage=self.store.begin_producer_stage(None)?;retain(&self.store,&stage,&[self.handle.ownership_key()])?;return Ok((self.handle.clone(),stage));}
  let (added,added_stage)=publish(&self.store,suffix)?;let reader=Self::open(self.store.clone(),added)?;
  let stage=self.store.begin_producer_stage(None)?;let source_parts:Vec<_>=self.parts.iter().chain(reader.parts.iter()).map(|(_,part)|part.clone()).collect();let parts=compose_parts(&self.store,&self.results,&stage,source_parts)?;
  let mut children:Vec<_>=parts.iter().map(|part|part.result.locator()).collect();if self.handle.version<2{return Err(io::Error::new(io::ErrorKind::Unsupported,"legacy string lookup composition"));}let previous=crate::string_lookup::compose(&self.store,self.lookups.iter().map(|(_,root,_)|root.clone()).collect(),&stage)?;let lookups=crate::string_lookup::compose(&self.store,previous.into_iter().chain(reader.lookups.iter().map(|(_,root,_)|root.clone())).collect(),&stage)?;children.extend(lookups.iter().map(|root|root.result.locator()));for window in children.chunks(WINDOW){retain(&self.store,&stage,window)?;}
  let count=self.len().checked_add(suffix.len()).filter(|count|*count<=2_000_000).ok_or_else(||invalid("composed string count"))?;
  let payload=rmp_serde::to_vec_named(&Directory{total_bytes:combine_totals([self.total_bytes,reader.total_bytes])?,version:4,count,lookup_identity:crate::string_lookup::extend_identity(self.lookup_identity,suffix,self.len()),parts,lookups}).map_err(io::Error::other)?;if payload.len()>ROW_BYTES{return Err(invalid("composed string directory bytes"));}
  let input=format!("directory:{:x}",Sha256::digest(&payload));let descriptor=self.results.publish_owned(&[QueryResultRecord{key:input,payload,dependencies:children}],&stage,None)?.pop().ok_or_else(||invalid("composed string publication extent"))?;
  // Newly published suffix closure is now owned by the composed directory;
  // keeping its outer stage until that transaction prevents orphan reuse races.
  added_stage.mark_complete_packed_members(None)?;drop(added_stage);
  Ok((AddressedStrings{version:4,count,directory:descriptor},stage))
 }
 pub fn lookup_identity(&self)->io::Result<[u8;32]>{if self.handle.version<2{return Err(io::Error::new(io::ErrorKind::Unsupported,"legacy lookup identity"));}Ok(self.lookup_identity)}
 pub fn find_first(&self,bytes:&[u8],eligible:&impl Fn(u32)->bool)->io::Result<Option<u32>>{if self.handle.version<2{return Err(io::Error::new(io::ErrorKind::Unsupported,"legacy string snapshot has no equality directory"));}for(offset,_,index)in &self.lookups{if let Some(id)=index.find(bytes,*offset as u32,eligible,&|ordinal|self.row(offset+ordinal).map(|row|row.row().clone()))?{return Ok(Some(id));}}Ok(None)}
 pub fn total_bytes(&self)->Option<usize>{self.total_bytes}
 pub fn len(&self)->usize{self.handle.count}
 pub fn handle(&self)->&AddressedStrings{&self.handle}
 pub fn row(&self,index:usize)->io::Result<StringRow>{
  if index>=self.len(){return Err(io::Error::new(io::ErrorKind::InvalidInput,"string row out of range"));}
  let mut rows=self.rows.lock().map_err(|_|invalid("string row window poisoned"))?;
  if let Some(window)=&*rows{if index>=window.start&&index-window.start<window.rows.rows.len(){return Ok(StringRow{rows:window.rows.clone(),index:index-window.start});}}
  let at=self.parts.partition_point(|(start,_)|*start<=index).checked_sub(1).ok_or_else(||invalid("string part missing"))?;let(start,part)=&self.parts[at];let(mut start,mut part)=(*start,part.clone());
  while part.height!=0{let branch={let mut cache=self.branches.lock().map_err(|_|invalid("string branch cache poisoned"))?;if let Some(branch)=cache.1.get(&part.key){branch.clone()}else{let bytes=self.results.read_many(&[part.result.clone()],ROW_BYTES,ROW_BYTES,None)?.pop().flatten().ok_or_else(||invalid("string part branch missing"))?;if part.key!=format!("part-node:{:x}",Sha256::digest(&bytes)){return Err(invalid("string part branch identity"));}let branch:PartBranch=rmp_serde::from_slice(&bytes).map_err(io::Error::other)?;if branch.total_bytes!=part.total_bytes||combine_totals(branch.children.iter().map(|child|child.total_bytes))?!=part.total_bytes||branch.version!=1||branch.count!=part.count||branch.height!=part.height||branch.children[0].height!=branch.children[1].height||branch.children[0].height.checked_add(1)!=Some(branch.height)||branch.children[0].count.checked_add(branch.children[1].count)!=Some(branch.count)||branch.children.iter().any(|child|child.count==0||child.result.key()!=child.key){return Err(invalid("string branch shape/coverage"));}let charge=bytes.len().saturating_mul(4).saturating_add(256);if charge>ROW_BYTES{return Err(invalid("string branch resident bound"));}if cache.0.saturating_add(charge)>ROW_BYTES{*cache=(0,Default::default());}cache.0+=charge;cache.1.insert(part.key.clone(),branch.clone());branch}};if index-start<branch.children[0].count{part=branch.children[0].clone();}else{start=start.checked_add(branch.children[0].count).ok_or_else(||invalid("string branch offset"))?;part=branch.children[1].clone();}}
  let mut page=self.page.lock().map_err(|_|invalid("string page window poisoned"))?;
  if page.as_ref().is_none_or(|window|window.start!=start){
   let bytes=self.results.read_many(&[part.result.clone()],ROW_BYTES,ROW_BYTES,None)?.into_iter().next().flatten().ok_or_else(||invalid("string page missing"))?;
   if part.key!=format!("page:{:x}",Sha256::digest(&bytes)){return Err(invalid("string page identity"));}
   let decoded:BlockPage=rmp_serde::from_slice(&bytes).map_err(io::Error::other)?;let count=decoded.blocks.iter().try_fold(0usize,|count,block|count.checked_add(block.count).ok_or_else(||invalid("string page overflow")))?;
   if decoded.total_bytes!=part.total_bytes||combine_totals(decoded.blocks.iter().map(|block|block.total_bytes))?!=part.total_bytes||decoded.version!=1||decoded.count!=part.count||count!=part.count||decoded.blocks.iter().any(|block|block.count==0||block.count>BLOCK_ROWS||block.result.key()!=block.key||block.selector!=self.selectors.locator_key(&block.key)){return Err(invalid("string page shape"));}
   *page=Some(PageWindow{start,blocks:decoded.blocks});
  }
  let mut offset=start;let mut selected=None;
  for block in &page.as_ref().expect("loaded page").blocks{if index-offset<block.count{selected=Some(block.clone());break;}offset+=block.count;}
  let block=selected.ok_or_else(||invalid("string block missing"))?;drop(page);
  let bytes=self.results.read_many(&[block.result.clone()],ROW_BYTES,ROW_BYTES,None)?.into_iter().next().flatten().ok_or_else(||invalid("string block missing"))?;
  let decoded:DecodedRows=rmp_serde::from_slice(&bytes).map_err(io::Error::other)?;
  if block.total_bytes.is_some_and(|total|encoded_total(&decoded.0).ok()!=Some(total))||decoded.0.len()!=block.count||key(&decoded.0)!=block.key{return Err(invalid("string block identity/extent"));}
  let charge=decoded.0.capacity()*std::mem::size_of::<DmString>()+decoded.0.iter().map(|row|row.data.allocation().1).sum::<usize>()+128;
  // Outstanding callers own charged leases; a demand cannot silently exceed
  // the existing bounded transient output window through escaped references.
  *rows=None;if self.account.live_bytes().saturating_add(charge)>8*1024*1024{return Err(io::Error::new(io::ErrorKind::OutOfMemory,"string demand leases exceed8MiB"));}
  let value=std::sync::Arc::new(LeasedRows{rows:decoded.0,_reservation:self.account.reserve(charge)});
  *rows=Some(RowWindow{start:offset,rows:value.clone()});Ok(StringRow{rows:value,index:index-offset})
 }
 pub fn prepare_window(&self,start:usize,max_rows:usize)->io::Result<usize>{if max_rows==0||start>=self.len(){return Err(io::Error::new(io::ErrorKind::InvalidInput,"string window shape"));}let row=self.row(start)?;let window=self.rows.lock().map_err(|_|invalid("string row window poisoned"))?;let value=window.as_ref().ok_or_else(||invalid("string row window unavailable"))?;let end=(value.start+value.rows.rows.len()).min(start.saturating_add(max_rows)).min(self.len());drop(row);Ok(end)}
 pub fn charge_retained(&self,ledger:&mut crate::retained_memory::RetainedMemoryLedger){for(_,_,index)in &self.lookups{index.charge(ledger);}self.account.charge(ledger);ledger.add_shared(self as *const Self,self.parts.capacity()*std::mem::size_of::<(usize,Part)>()+self.parts.iter().map(|(_,part)|part.key.capacity()+512).sum::<usize>()+self._pin.retained_bytes()+2*ROW_BYTES+4096);}
 pub fn hydrate(&self)->io::Result<Vec<DmString>>{(0..self.len()).map(|index|self.row(index).map(|row|row.row().clone())).collect()}
}
