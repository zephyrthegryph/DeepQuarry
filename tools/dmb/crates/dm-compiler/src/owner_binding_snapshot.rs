//! Authoritative owner-query descriptors. Payloads stay in the existing query
//! namespace; descriptor pages own those exact rows transactionally.
use super::*;
use dm_store::PackedRecords;
use std::io;
#[derive(Serialize,Deserialize)]
struct Index {version:u32,count:usize,pages:Vec<(u8,String)>}
fn records(store:Store)->io::Result<PackedRecords>{PackedRecords::new(store,format!("owner-binding-descriptors-v2-{}",env!("DM_EMISSION_FINGERPRINT")))}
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
  for (bucket,rows) in &buckets{for chunk in rows.chunks(512){
   let bytes=rmp_serde::to_vec_named(chunk).map_err(|_|invalid())?;
   if bytes.len()>1024*1024{return Err(invalid());}
   let name=format!("page:{:x}",Sha256::digest(&bytes));
   let children=chunk.iter().map(|entry|Key::new(Self::namespace(),key_string(&entry.1))).collect();
   pending_bytes+=bytes.len();edges.insert(records.locator_key(&name),children);pending.push((name.clone(),bytes));pages.push((*bucket,name));
   if pending.len()>=16||pending_bytes>=1024*1024{applied(records.write_many_with_external_dependencies(&pending,&edges,None)?)?;pending.clear();edges.clear();pending_bytes=0;}
  }}
  if !pending.is_empty(){applied(records.write_many_with_external_dependencies(&pending,&edges,None)?)?;}
  let page_count=pages.len();
  let bytes=rmp_serde::to_vec_named(&Index{version:2,count:self.directory.len(),pages:pages.clone()}).map_err(|_|invalid())?;
  if bytes.len()>512*1024||pages.len()>512{return Err(invalid());}
  let identity=format!("{:x}",Sha256::digest(&bytes));let name=format!("index:{identity}");
  let edges=BTreeMap::from([(records.locator_key(&name),pages.iter().map(|(_,name)|records.locator_key(name)).collect())]);
  applied(records.write_many_with_external_dependencies(&[(name,bytes)],&edges,None)?)?;
  if std::env::var_os("DM_BUILD_TRACE").is_some(){eprintln!("DM_BUILD_TRACE owner binding descriptor: owners={} pages={} metadata_bytes={} publication_seconds={:.3}",self.directory.len(),page_count,self.directory_bytes,started.elapsed().as_secs_f64());}
  Ok(Some(identity))
 }
}
pub(crate) fn global_overlay(shared:&SharedLowerBindings)->SharedLowerBindings{
 let mut overlay=shared.clone();overlay.member_global_oracle=Some(dm_codegen_byond::PreparedMemberGlobals::new(Arc::new(shared.clone())).oracle());overlay.lazy_owners=Default::default();overlay.member_types.clear();overlay.member_globals.clear();overlay.known_member_fields.clear();
 overlay.member_procs.clear();overlay.known_member_procs.clear();overlay.member_proc_return_types.clear();overlay.parent_types.clear();overlay.member_type_fingerprints.clear();overlay
}
struct DescriptorPage{entries:Vec<(String,[u8;32])>,_reservation:dm_output::retained_memory::AllocationReservation}
struct Lease{_reservation:dm_output::retained_memory::AllocationReservation}
struct Reader{
 identity:String,store:Store,records:PackedRecords,pages:BTreeMap<u8,Vec<String>>,metadata_bytes:usize,
 cache:std::sync::Mutex<BTreeMap<String,Option<dm_codegen_byond::OwnerBindingGuard>>>,
 account:Arc<dm_output::retained_memory::AllocationAccount>,
 directories:std::sync::Mutex<BTreeMap<String,Arc<DescriptorPage>>>,directory_account:Arc<dm_output::retained_memory::AllocationAccount>,transient_account:Arc<dm_output::retained_memory::AllocationAccount>,
}
pub(crate) fn open(store:Store,identity:&str)->io::Result<Arc<dyn dm_codegen_byond::OwnerBindingResolver>>{
 if !valid(identity){return Err(invalid());}let records=records(store.clone())?;
 let rows=records.read_many(&[format!("index:{identity}")],512*1024,512*1024,None)?;
 let bytes=rows.first().and_then(Option::as_ref).ok_or_else(invalid)?;
 if format!("{:x}",Sha256::digest(bytes))!=identity{return Err(invalid());}
 let index:Index=rmp_serde::from_slice(bytes).map_err(|_|invalid())?;
 if index.version!=2||index.count==0||index.count>100000||index.pages.is_empty()||index.pages.len()>512||index.count>index.pages.len().saturating_mul(512){return Err(invalid());}
 let mut pages:BTreeMap<u8,Vec<String>>=BTreeMap::new();let mut unique=BTreeSet::new();
 for(bucket,name) in index.pages{
  let Some(digest)=name.strip_prefix("page:")else{return Err(invalid())};
  if !valid(digest)||!unique.insert(name.clone()){return Err(invalid());}
  pages.entry(bucket).or_default().push(name);
 }
 let metadata_bytes=bytes.len().saturating_mul(3)+std::mem::size_of::<Reader>();
 if std::env::var_os("DM_BUILD_TRACE").is_some(){eprintln!("DM_BUILD_TRACE owner binding lazy frontier restored: owners={} descriptor_pages={} eager_owner_payloads=0 metadata_bytes={metadata_bytes}",index.count,unique.len());}
 Ok(Arc::new(Reader{identity:identity.to_owned(),store,records,pages,metadata_bytes,cache:Default::default(),account:Default::default(),directories:Default::default(),directory_account:Default::default(),transient_account:Default::default()}))
}
impl dm_codegen_byond::OwnerBindingResolver for Reader{
 fn identity(&self)->&str{&self.identity}
 fn retained_bytes(&self)->usize{self.metadata_bytes+self.account.live_bytes()+self.directory_account.live_bytes()+self.transient_account.live_bytes()+4096+self.cache.lock().unwrap_or_else(|e|e.into_inner()).keys().map(|name|name.capacity()+128).sum::<usize>()}
 fn resolve(&self,owner:&str)->Result<Option<dm_codegen_byond::OwnerBindingGuard>,String>{self.resolve_inner(owner).map_err(|error|format!("owner {owner}: {error}"))}
}
impl Reader{
 fn directory(&self,name:&str,bucket:u8)->io::Result<Arc<DescriptorPage>>{
  let mut cache=self.directories.lock().unwrap_or_else(|error|error.into_inner());
  if let Some(page)=cache.get(name){return Ok(page.clone());}
  let rows=self.records.read_many(&[name.to_owned()],1024*1024,1024*1024,None)?;
  let bytes=rows.first().and_then(Option::as_ref).ok_or_else(invalid)?;
  if format!("page:{:x}",Sha256::digest(bytes))!=name{return Err(invalid());}
  let provisional=bytes.len().saturating_mul(2)+65536;
  if cache.len()>=16||self.directory_account.live_bytes().saturating_add(provisional)>4*1024*1024{cache.clear();}
  if self.directory_account.live_bytes().saturating_add(provisional)>4*1024*1024{return Err(io::Error::new(io::ErrorKind::OutOfMemory,"live owner descriptors exceed bounded window"));}
  let reservation=self.directory_account.reserve(provisional);
  let entries:Vec<(String,[u8;32])>=rmp_serde::from_slice(bytes).map_err(|_|invalid())?;
  if entries.len()>512||entries.windows(2).any(|rows|rows[0].0>=rows[1].0)||entries.iter().any(|(owner,_)|owner.len()>16384||Sha256::digest(owner.as_bytes())[0]!=bucket){return Err(invalid());}
  let page=Arc::new(DescriptorPage{entries,_reservation:reservation});cache.insert(name.to_owned(),page.clone());Ok(page)
 }
 fn resolve_inner(&self,owner:&str)->io::Result<Option<dm_codegen_byond::OwnerBindingGuard>>{
  if owner.len()>16384{return Err(invalid());}
  let mut cache=self.cache.lock().unwrap_or_else(|e|e.into_inner());
  if let Some(row)=cache.get(owner){return Ok(row.clone());}
  let bucket=Sha256::digest(owner.as_bytes())[0];let mut found=None;
  if let Some(pages)=self.pages.get(&bucket){for name in pages{
   let page=self.directory(name,bucket)?;
   if let Ok(index)=page.entries.binary_search_by(|(path,_)|path.as_str().cmp(owner)){if found.replace(page.entries[index].1).is_some(){return Err(invalid());}}
  }}
  if cache.len()>=256{cache.clear();}
  let Some(digest)=found else{cache.insert(owner.to_owned(),None);return Ok(None)};
  let key=key_string(&digest);let rows=self.store.read_many_bounded(&[Key::new(OwnerBindingQueries::namespace(),&key)],1024*1024,1024*1024,None)?;
  let bytes=rows.values.first().and_then(Option::as_ref).ok_or_else(invalid)?;
  // Reserve before decode under a conservative wire-expansion allowance; the
  // retained receipt is reconciled to its allocation census before admission.
  // One serialized demand path holds the root-cache lock. Bound the
  // transient deserialize allowance separately from retained client guards.
  let provisional=bytes.len().saturating_mul(64).saturating_add(16384);
  if self.transient_account.live_bytes().saturating_add(provisional)>66*1024*1024{return Err(io::Error::new(io::ErrorKind::OutOfMemory,"owner binding decode exceeds bounded transient window"));}
  let reservation=self.transient_account.reserve(provisional);
  let data:Root=rmp_serde::from_slice(bytes).map_err(|_|invalid())?;
  let charge=root_charge(owner,&key,&data).saturating_add(256);
  if self.account.live_bytes().saturating_add(charge)>16*1024*1024{cache.clear();}
  if self.account.live_bytes().saturating_add(charge)>16*1024*1024{return Err(io::Error::new(io::ErrorKind::OutOfMemory,"decoded owner binding exceeds bounded window"));}
  let lease=Arc::new(Lease{_reservation:self.account.reserve(charge)});
  drop(reservation);
  let guard=dm_codegen_byond::OwnerBindingGuard{data:Arc::new(data),lease};cache.insert(owner.to_owned(),Some(guard.clone()));Ok(Some(guard))
 }
}
