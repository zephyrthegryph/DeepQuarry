//! Exact member-order query results. Runtime row licenses accelerate observation;
//! only original ordered member/path inputs authorize a persisted permutation.
use dm_output::{assembly::AssemblyImage,typed_table::{RowLicense,PrefixLicense}};
use dm_store::{Store,PackedRecords,QueryResults,QueryResultDescriptor,QueryResultRecord,RootPin,ScopedRootPublisher};
use serde::{Serialize,Deserialize};
use sha2::{Digest,Sha256};
use std::{collections::{BTreeMap,HashMap,HashSet},path::Path};
const LIMIT:usize=4*1024*1024;
const ROWS:usize=4096;
const RESULTS:&str="member-order-results-v1";
const INDEX:&str="member-order-directory-v1";
#[derive(Default)]
pub(super) struct MemberFinalization {
 disk:Option<Disk>,hot:HashMap<(usize,usize),Hot>,hot_bytes:usize,
 decoded:HashMap<String,Vec<u8>>,decoded_bytes:usize,
 pub hits:usize,pub misses:usize,pub hot_hits:usize,
}
struct Disk{store:Store,results:QueryResults,index:PackedRecords,publisher:ScopedRootPublisher,pin:Option<RootPin>,selected:BTreeMap<String,QueryResultDescriptor>}
struct Hot{key:String,owner:u32,list:RowLicense,strings:PrefixLicense,procs:Vec<(usize,Option<u32>,Option<RowLicense>)>,permutation:Vec<u16>}
#[derive(Serialize,Deserialize)]
struct Directory{version:u8,#[serde(deserialize_with="directory_pages")]pages:Vec<String>}
impl MemberFinalization {
 pub fn open(root:&Path,scope:&str)->Self{
  let disk=(||->std::io::Result<Disk>{let store=crate::cache_store::open(root.join("member-finalization.redb"))?;Ok(Disk{results:QueryResults::new(store.clone(),RESULTS)?,index:PackedRecords::new(store.clone(),INDEX)?,publisher:ScopedRootPublisher::new(store.clone(),"member-order-scope-v1",scope)?,store,pin:None,selected:BTreeMap::new()})})();
  match disk{Ok(disk)=>Self{disk:Some(disk),..Self::default()},Err(error)=>{eprintln!("member finalization store unavailable: {error}");Self::default()}}
 }
 pub fn retained_bytes(&self)->usize{
  self.hot_bytes+self.decoded_bytes+std::mem::size_of::<Self>()+self.disk.as_ref().map_or(0,|disk|disk.publisher.retained_bytes()+disk.pin.as_ref().map_or(0,RootPin::retained_bytes)+disk.selected.iter().map(|(key,descriptor)|key.capacity()+descriptor.key().len()+640).sum::<usize>())
 }
 pub fn clear(&mut self){self.hot.clear();self.hot_bytes=0;self.decoded.clear();self.decoded_bytes=0;if let Some(disk)=&mut self.disk{disk.selected.clear();disk.pin=None;}}
 pub fn begin(&mut self)->Result<(),String>{
  self.hits=0;self.misses=0;self.hot_hits=0;
  let Some(disk)=&mut self.disk else{return Ok(())};
  if disk.pin.is_some(){return Ok(())}
  let Some(pin)=disk.publisher.pin_current(None).map_err(|e|e.to_string())? else{return Ok(())};
  if pin.root().namespace!=disk.index.locator_key("").namespace{return Err("member directory pin namespace mismatch".into())}
  let bytes=disk.index.read_many(std::slice::from_ref(&pin.root().name),LIMIT,LIMIT,None).map_err(|e|e.to_string())?.pop().flatten().ok_or("member directory disappeared")?;
  if format!("{:x}",Sha256::digest(&bytes))!=pin.root().name{return Err("member directory address mismatch".into())}
  let root:Directory=rmp_serde::from_slice(&bytes).map_err(|e|e.to_string())?;
  if root.version!=1||root.pages.len()>16{return Err("invalid member directory".into())}
  let pages=disk.index.read_many(&root.pages,LIMIT,LIMIT,None).map_err(|e|e.to_string())?;
  let mut selected=BTreeMap::new();
  for(name,bytes)in root.pages.iter().zip(pages){let bytes=bytes.ok_or("member directory page disappeared")?;if format!("{:x}",Sha256::digest(&bytes))!=*name{return Err("member directory page address mismatch".into())}let rows:BoundedDescriptors=rmp_serde::from_slice(&bytes).map_err(|e|e.to_string())?;
   for descriptor in rows.0{disk.results.validate_descriptor(&descriptor).map_err(|e|e.to_string())?;let key=descriptor.key();if key.len()!=64||!key.bytes().all(|b|b.is_ascii_hexdigit())||selected.len()>=ROWS||selected.contains_key(key){return Err("invalid member result directory".into())}selected.insert(key.to_owned(),descriptor);}
  }
  // Compact permutation payloads are a bounded query-result window, never
  // source/procedure bodies. Read in one shared path rather than a transaction
  // for every member list. Values outside the window remain demand backed.
  let descriptors=selected.values().cloned().collect::<Vec<_>>();
  for group in descriptors.chunks(16){
   let values=disk.results.read_many(group,256*1024,LIMIT,None).map_err(|e|e.to_string())?;
   for(descriptor,bytes)in group.iter().zip(values){if let Some(bytes)=bytes{let charge=bytes.capacity()+256;if self.decoded_bytes.saturating_add(charge)>LIMIT{break}self.decoded_bytes+=charge;self.decoded.insert(descriptor.key().to_owned(),bytes);}}
   if self.decoded_bytes>=LIMIT-256*1024{break}
  }
  disk.selected=selected;disk.pin=Some(pin);Ok(())
 }
 pub fn hot<I:AssemblyImage>(&mut self,image:&I,class:usize,slot:usize,list:u32)->Option<(String,Vec<u16>)>{
  let old=self.hot.get(&(class,slot))?;
  // Original-list license changes after reversal. Calling this pass twice is
  // deliberately a new query, never an idempotent replay of the first result.
  if !image.accepts_list_row(&old.list)||!image.accepts_string_prefix(&old.strings)||old.procs.iter().any(|(id,path,license)|!license.as_ref().is_some_and(|license|image.accepts_proc_row(license))&&!path.is_some_and(|path|image.proc(*id).is_ok_and(|row|row.strings[0]==path))){return None}
  let current=image.class(class).ok()?;if current.lists_and_procs[slot]!=list||current.path_string_id()!=old.owner{return None}
  self.hot_hits+=1;Some((old.key.clone(),old.permutation.clone()))
 }
 pub fn remember<I:AssemblyImage>(&mut self,image:&I,class:usize,slot:usize,list:u32,members:&[u32],key:&str,permutation:&[u16]){
  let Some(list)=image.list_row_license(list as usize) else{return};let Some(strings)=image.string_prefix_license()else{return};
  // Capture exact current producer licenses without demanding modern row payloads.
  // Invalidated licenses miss conservatively; legacy rows retain path comparison.
  let Some(procs)=members.iter().map(|id|{let index=*id as usize;if let Some(license)=image.proc_row_license(index){Some((index,None,Some(license)))}else{image.proc(index).ok().map(|row|(index,Some(row.strings[0]),None))}}).collect::<Option<Vec<_>>>()else{return};
  let Ok(owner)=image.class(class).map(|row|row.path_string_id())else{return};
  let charge=320+procs.capacity()*(std::mem::size_of::<(usize,Option<u32>,Option<RowLicense>)>()+64)+permutation.len()*2;
  if charge>LIMIT{return}if self.hot_bytes.saturating_add(charge)>LIMIT{self.hot.clear();self.hot_bytes=0;}
  if let Some(old)=self.hot.remove(&(class,slot)){self.hot_bytes=self.hot_bytes.saturating_sub(320+old.procs.capacity()*(std::mem::size_of::<(usize,Option<u32>,Option<RowLicense>)>()+64)+old.permutation.capacity()*2);}
  self.hot_bytes+=charge;self.hot.insert((class,slot),Hot{key:key.to_owned(),owner,list,strings,procs,permutation:permutation.to_vec()});
  if !self.decoded.contains_key(key){let bytes=encode_permutation(permutation);let charge=bytes.capacity()+256;if self.decoded_bytes.saturating_add(charge)<=LIMIT{self.decoded_bytes+=charge;self.decoded.insert(key.to_owned(),bytes);}}
 }
 pub fn input<I:AssemblyImage>(image:&I,list:u32,owner:&str,members:&[u32],paths:&[&str])->Result<String,String>{
  if members.len()!=paths.len(){return Err("member observation shape mismatch".into())}
  let mut hash=Sha256::new();hash.update(b"member-order-observed-input-v1");hash.update((owner.len()as u64).to_le_bytes());hash.update(owner.as_bytes());
  if let Some(identity)=image.list_reference_identity(list).map_err(|e|e.to_string())?{
   hash.update([1,match identity.kind{byond_dmb::dmb::ListReferenceIdentityKind::RawBytesSHA=>0,byond_dmb::dmb::ListReferenceIdentityKind::ProjectedPlanIdentity=>1}]);
   hash.update((identity.digest.len()as u64).to_le_bytes());hash.update(identity.digest.as_bytes());hash.update((identity.words as u64).to_le_bytes());hash.update((identity.width as u64).to_le_bytes());
  }else{hash.update([0]);}
  hash.update((members.len()as u64).to_le_bytes());
  for(id,path)in members.iter().zip(paths){hash.update(id.to_le_bytes());hash.update(Sha256::digest(path.as_bytes()));}Ok(format!("{:x}",hash.finalize()))
 }
 pub fn lookup(&mut self,key:&str,len:usize)->Result<Option<Vec<u16>>,String>{
  if let Some(bytes)=self.decoded.get(key){let result=decode_permutation(bytes,len)?;self.hits+=1;return Ok(Some(result));}
  let Some(disk)=&self.disk else{self.misses+=1;return Ok(None)};let Some(descriptor)=disk.selected.get(key)else{self.misses+=1;return Ok(None)};
  if descriptor.key()!=key{return Err("member result input mismatch".into())}
  let bytes=disk.results.read_many(std::slice::from_ref(descriptor),256*1024,256*1024,None).map_err(|e|e.to_string())?.pop().flatten().ok_or("owned member result disappeared")?;
  let result=decode_permutation(&bytes,len)?;self.hits+=1;Ok(Some(result))
 }
 pub fn publish(&mut self,mut rows:BTreeMap<String,Vec<u16>>)->Result<(),String>{
  let Some(disk)=&mut self.disk else{return Ok(())};if rows.len()>ROWS{return Ok(())}
  // The accepted pin owns these immutable deterministic/versioned recipes.
  // All current inputs were observed before this boundary; identical key sets
  // therefore need neither another selector generation nor page re-encoding.
  // Any ordering-algorithm change must bump the observed-input domain above.
  if disk.pin.is_some()&&rows.len()==disk.selected.len()&&rows.keys().eq(disk.selected.keys()){return Ok(())}
  let stage=disk.store.begin_producer_stage(None).map_err(|e|e.to_string())?;let mut descriptors=Vec::new();
  let existing=rows.keys().filter_map(|key|disk.selected.get(key).cloned()).collect::<Vec<_>>();
  for group in existing.chunks(512){let keys=group.iter().map(QueryResultDescriptor::locator).collect::<Vec<_>>();let witnessed=disk.store.witness_many(&keys,LIMIT,None).map_err(|e|e.to_string())?;applied(stage.retain_named(&witnessed,None).map_err(|e|e.to_string())?)?;}
  for descriptor in existing{rows.remove(descriptor.key());descriptors.push(descriptor);}
  while !rows.is_empty(){let mut batch=Vec::new();let mut charge=0usize;
   while let Some((key,permutation))=rows.first_key_value(){let bytes=encode_permutation(permutation);if !batch.is_empty()&&charge+bytes.len()>LIMIT{break}charge+=bytes.len();batch.push(QueryResultRecord{key:key.clone(),payload:bytes,dependencies:Vec::new()});rows.pop_first();if batch.len()>=128{break}}
   descriptors.extend(disk.results.publish_owned(&batch,&stage,None).map_err(|e|e.to_string())?);
  }
  descriptors.sort_by(|left,right|left.key().cmp(right.key()));
  let mut pages=Vec::new();for group in descriptors.chunks(256){let mut buffer=dm_store::BoundedBytes::new(1024*1024);group.serialize(&mut rmp_serde::Serializer::new(&mut buffer).with_struct_map()).map_err(|e|e.to_string())?;let bytes=buffer.into_inner();let name=format!("{:x}",Sha256::digest(&bytes));let key=disk.index.locator_key(&name);let edges=BTreeMap::from([(key,group.iter().map(QueryResultDescriptor::locator).collect())]);
   disk.index.write_many_owned(&[(name.clone(),bytes)],&edges,&stage,None).map_err(|e|e.to_string()).and_then(applied)?;pages.push(name);
  }
  let root=rmp_serde::to_vec_named(&Directory{version:1,pages:pages.clone()}).map_err(|e|e.to_string())?;let name=format!("{:x}",Sha256::digest(&root));let key=disk.index.locator_key(&name);let edges=BTreeMap::from([(key.clone(),pages.iter().map(|page|disk.index.locator_key(page)).collect())]);
  disk.index.write_many_owned(&[(name,root)],&edges,&stage,None).map_err(|e|e.to_string()).and_then(applied)?;
  let witness=disk.store.witness_many(&[key],64*1024,None).map_err(|e|e.to_string())?.pop().ok_or("member index witness missing")?;
  let pin=disk.publisher.publish(&witness,None).map_err(|e|e.to_string())?;stage.mark_complete_packed_members(None).map_err(|e|e.to_string())?;
  disk.selected=descriptors.into_iter().map(|descriptor|(descriptor.key().to_owned(),descriptor)).collect();disk.pin=Some(pin);
  // Drop results no longer owned by the accepted complete current directory.
  self.decoded.retain(|key,_|disk.selected.contains_key(key));self.decoded_bytes=self.decoded.values().map(|bytes|bytes.capacity()+256).sum();Ok(())
 }
}
fn applied(commit:dm_store::Commit)->Result<(),String>{if matches!(commit,dm_store::Commit::Applied){Ok(())}else{Err("member result publication conflict".into())}}
fn encode_permutation(values:&[u16])->Vec<u8>{let mut bytes=Vec::with_capacity(4+values.len()*2);bytes.extend_from_slice(&(values.len()as u32).to_le_bytes());for value in values{bytes.extend_from_slice(&value.to_le_bytes())}bytes}
fn decode_permutation(bytes:&[u8],len:usize)->Result<Vec<u16>,String>{
 if len>u16::MAX as usize||bytes.len()!=4+len*2||bytes.get(..4)!=Some((len as u32).to_le_bytes().as_slice()){return Err("invalid member permutation shape".into())}let mut seen=vec![false;len];let mut result=Vec::with_capacity(len);for word in bytes[4..].chunks_exact(2){let value=u16::from_le_bytes([word[0],word[1]]);let slot=seen.get_mut(value as usize).ok_or("member permutation ordinal out of bounds")?;if *slot{return Err("duplicate member permutation ordinal".into())}*slot=true;result.push(value);}Ok(result)
}
struct BoundedDescriptors(Vec<QueryResultDescriptor>);
impl<'de> Deserialize<'de> for BoundedDescriptors{fn deserialize<D:serde::Deserializer<'de>>(deserializer:D)->Result<Self,D::Error>{struct Visitor;impl<'de> serde::de::Visitor<'de> for Visitor{type Value=BoundedDescriptors;fn expecting(&self,f:&mut std::fmt::Formatter)->std::fmt::Result{f.write_str("at most256 member result descriptors")}fn visit_seq<A:serde::de::SeqAccess<'de>>(self,mut seq:A)->Result<Self::Value,A::Error>{let mut rows=Vec::new();while let Some(row)=seq.next_element()?{if rows.len()>=256{return Err(serde::de::Error::custom("member result page count exceeds bound"))}rows.push(row)}Ok(BoundedDescriptors(rows))}}deserializer.deserialize_seq(Visitor)}}
fn directory_pages<'de,D:serde::Deserializer<'de>>(deserializer:D)->Result<Vec<String>,D::Error>{struct Visitor;impl<'de> serde::de::Visitor<'de> for Visitor{type Value=Vec<String>;fn expecting(&self,f:&mut std::fmt::Formatter)->std::fmt::Result{f.write_str("at most16 addressed member pages")}fn visit_seq<A:serde::de::SeqAccess<'de>>(self,mut seq:A)->Result<Self::Value,A::Error>{let mut rows=Vec::new();while let Some(row)=seq.next_element::<String>()?{if rows.len()>=16||row.len()!=64||!row.bytes().all(|byte|byte.is_ascii_hexdigit()){return Err(serde::de::Error::custom("invalid member page address"))}rows.push(row)}Ok(rows)}}deserializer.deserialize_seq(Visitor)}
pub(super) fn permutation(owner:&str,paths:&[&str])->Vec<usize>{
 let prefix=format!("{owner}/");let proc_prefix=format!("{owner}/proc/");let verb_prefix=format!("{owner}/verb/");let mut positions=HashMap::<&str,Vec<usize>>::new();for(index,path)in paths.iter().enumerate(){positions.entry(path).or_default().push(index);}
 let mut order:Vec<usize>=(0..paths.len()).collect();for group in positions.values(){for(&destination,&source)in group.iter().zip(group.iter().rev()){order[destination]=source;}}
 let implicit:HashSet<&str>=paths.iter().filter_map(|path|path.strip_prefix(&prefix).filter(|name|!name.contains('/'))).collect();if implicit.is_empty(){return order}
 let(mut active,mut other,mut shadowed)=(Vec::new(),Vec::new(),Vec::new());
 // Preserve original pass semantics: path classification uses each original
 // destination's path even when equal-path implementations were reversed.
 for(id,path)in order.into_iter().zip(paths){if path.strip_prefix(&prefix).is_some_and(|name|implicit.contains(name)){active.push(id)}else if path.strip_prefix(&proc_prefix).is_some_and(|name|implicit.contains(name))||path.strip_prefix(&verb_prefix).is_some_and(|name|implicit.contains(name)){shadowed.push(id)}else{other.push(id)}}active.extend(other);active.extend(shadowed);active
}
