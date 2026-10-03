//! Authoritative owner-query descriptors. Payloads stay in the existing query
//! namespace; descriptor pages own those exact rows transactionally.
use super::*;
use dm_store::PackedRecords;
use std::io;
#[derive(Serialize,Deserialize)]
struct Index {version:u32,count:usize,pages:Vec<String>}
fn records(store:Store)->io::Result<PackedRecords>{PackedRecords::new(store,format!("owner-binding-descriptors-v1-{}",env!("DM_EMISSION_FINGERPRINT")))}
fn valid(key:&str)->bool{key.len()==64&&key.bytes().all(|b|b.is_ascii_digit()||(b'a'..=b'f').contains(&b))}
pub(super) fn parse_digest(key:&str)->Option<[u8;32]>{if !valid(key){return None;}let mut digest=[0;32];for (i,byte) in digest.iter_mut().enumerate(){*byte=u8::from_str_radix(&key[i*2..i*2+2],16).ok()?;}Some(digest)}
fn key_string(digest:&[u8;32])->String{const HEX:&[u8;16]=b"0123456789abcdef";let mut text=String::with_capacity(64);for byte in digest{text.push(HEX[(byte>>4)as usize]as char);text.push(HEX[(byte&15)as usize]as char);}text}
fn invalid()->io::Error{io::Error::new(io::ErrorKind::InvalidData,"invalid owner binding descriptor")}
fn applied(commit:dm_store::Commit)->io::Result<()>{if commit==dm_store::Commit::Applied{Ok(())}else{Err(io::Error::new(io::ErrorKind::WouldBlock,"binding descriptor publication conflict"))}}
pub(crate) fn locator(store:Store,identity:&str)->io::Result<Key>{if !valid(identity){return Err(invalid());}Ok(records(store)?.locator_key(&format!("index:{identity}")))}
impl OwnerBindingQueries {
 pub(crate) fn publish_descriptor(&self)->io::Result<Option<String>>{
  let Some(store)=self.store.clone()else{return Ok(None)};
  if self.directory.is_empty(){return Ok(None);}
  if self.directory.len()>100000||self.directory.iter().any(|(owner,_)|owner.len()>16384)||self.directory.windows(2).any(|rows|rows[0].0>=rows[1].0){return Err(invalid());}
  let started=std::time::Instant::now();let records=records(store)?;let mut pages=Vec::new();let mut pending=Vec::new();let mut edges=BTreeMap::new();let mut pending_bytes=0usize;
  // Stable owner buckets prevent insertion in one owner namespace from shifting
  // every following page. Each actual owner root is a same-store dependency.
  let mut buckets:BTreeMap<u8,Vec<&(String,[u8;32])>>=BTreeMap::new();
  for entry in &self.directory{buckets.entry(Sha256::digest(entry.0.as_bytes())[0]).or_default().push(entry);}
  for bucket in buckets.values(){for chunk in bucket.chunks(512){
   let bytes=rmp_serde::to_vec_named(chunk).map_err(|_|invalid())?;
   if bytes.len()>1024*1024{return Err(invalid());}
   let name=format!("page:{:x}",Sha256::digest(&bytes));
   let children=chunk.iter().map(|entry|Key::new(Self::namespace(),key_string(&entry.1))).collect();
   pending_bytes+=bytes.len();edges.insert(records.locator_key(&name),children);pending.push((name.clone(),bytes));pages.push(name);
   if pending.len()>=16||pending_bytes>=1024*1024{applied(records.write_many_with_external_dependencies(&pending,&edges,None)?)?;pending.clear();edges.clear();pending_bytes=0;}
  }}
  if !pending.is_empty(){applied(records.write_many_with_external_dependencies(&pending,&edges,None)?)?;}
  let page_count=pages.len();
  let bytes=rmp_serde::to_vec_named(&Index{version:1,count:self.directory.len(),pages:pages.clone()}).map_err(|_|invalid())?;
  if bytes.len()>512*1024||pages.len()>512{return Err(invalid());}
  let identity=format!("{:x}",Sha256::digest(&bytes));let name=format!("index:{identity}");
  let edges=BTreeMap::from([(records.locator_key(&name),pages.iter().map(|name|records.locator_key(name)).collect())]);
  applied(records.write_many_with_external_dependencies(&[(name,bytes)],&edges,None)?)?;
  if std::env::var_os("DM_BUILD_TRACE").is_some(){eprintln!("DM_BUILD_TRACE owner binding descriptor: owners={} pages={} metadata_bytes={} publication_seconds={:.3}",self.directory.len(),page_count,self.directory_bytes,started.elapsed().as_secs_f64());}
  Ok(Some(identity))
 }
}
pub(crate) fn global_overlay(shared:&SharedLowerBindings)->SharedLowerBindings{
 let mut overlay=shared.clone();overlay.member_types.clear();overlay.member_globals.clear();overlay.known_member_fields.clear();
 overlay.member_procs.clear();overlay.known_member_procs.clear();overlay.member_proc_return_types.clear();overlay.parent_types.clear();overlay.member_type_fingerprints.clear();overlay
}
/// Compatibility hydration is deliberately explicit. Missing owner payloads
/// are integrity failures, never semantic absence. Consumers can later retain
/// the same descriptors and demand bounded windows instead of this full model.
pub(crate) fn hydrate(store:Store,identity:&str,mut overlay:SharedLowerBindings)->io::Result<SharedLowerBindings>{
 if !valid(identity){return Err(invalid());}let records=records(store.clone())?;
 let rows=records.read_many(&[format!("index:{identity}")],512*1024,512*1024,None)?;
 let bytes=rows.first().and_then(Option::as_ref).ok_or_else(invalid)?;
 if format!("{:x}",Sha256::digest(bytes))!=identity{return Err(invalid());}
 let index:Index=rmp_serde::from_slice(bytes).map_err(|_|invalid())?;
 if index.version!=1||index.count>100000||index.pages.len()>512{return Err(invalid());}
 let mut seen=BTreeSet::new();let mut seen_bytes=0usize;let mut root_bytes=0usize;
 for name in index.pages{
  let Some(digest)=name.strip_prefix("page:")else{return Err(invalid())};if !valid(digest){return Err(invalid());}
  let rows=records.read_many(&[name.clone()],1024*1024,1024*1024,None)?;
  let bytes=rows.first().and_then(Option::as_ref).ok_or_else(invalid)?;
  if format!("{:x}",Sha256::digest(bytes))!=digest{return Err(invalid());}
  let entries:Vec<(String,[u8;32])>=rmp_serde::from_slice(bytes).map_err(|_|invalid())?;
  if entries.len()>512{return Err(invalid());}
  for window in entries.chunks(64){
   if window.iter().any(|(owner,_)|owner.len()>16384||!seen.insert(owner.clone())){return Err(invalid());}
   seen_bytes=seen_bytes.saturating_add(window.iter().map(|(owner,_)|owner.len()+std::mem::size_of::<(String,[u8;32])>()).sum::<usize>());
   if seen_bytes>8*1024*1024{return Err(invalid());}
   let keys:Vec<_>=window.iter().map(|(_,key)|Key::new(OwnerBindingQueries::namespace(),key_string(key))).collect();
   let rows=store.read_many_bounded(&keys,1024*1024,8*1024*1024,None)?;
   if rows.values.len()!=window.len(){return Err(invalid());}
   for ((owner,_),bytes) in window.iter().zip(rows.values){
    let bytes=bytes.ok_or_else(invalid)?;root_bytes=root_bytes.saturating_add(bytes.len());if root_bytes>512*1024*1024{return Err(invalid());}let root:Root=rmp_serde::from_slice(&bytes).map_err(|_|invalid())?;
    overlay.member_types.insert(owner.clone(),root.types);overlay.member_globals.insert(owner.clone(),root.globals);
    overlay.known_member_fields.insert(owner.clone(),root.fields);overlay.member_procs.insert(owner.clone(),root.procs);
    overlay.known_member_procs.insert(owner.clone(),root.known_procs);overlay.member_proc_return_types.insert(owner.clone(),root.returns);
    if let Some(parent)=root.parent{overlay.parent_types.insert(owner.clone(),parent);}
   }
  }
 }
 if seen.len()!=index.count{return Err(invalid());}Ok(overlay)
}
