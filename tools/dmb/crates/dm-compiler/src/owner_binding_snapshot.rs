//! Authoritative owner-query descriptors. Payloads stay in the existing query
//! namespace; descriptor pages own those exact rows transactionally.
use super::*;
use dm_store::PackedRecords;
use std::io;
#[derive(Serialize,Deserialize)]
struct Index {version:u32,count:usize,pages:Vec<(u8,String)>,#[serde(default)] summary_pages:Vec<String>}
pub(super) fn records(store:Store)->io::Result<PackedRecords>{PackedRecords::new(store,format!("owner-binding-descriptors-v2-{}",env!("DM_EMISSION_FINGERPRINT")))}
fn valid(key:&str)->bool{key.len()==64&&key.bytes().all(|b|b.is_ascii_digit()||(b'a'..=b'f').contains(&b))}
pub(super) fn parse_digest(key:&str)->Option<[u8;32]>{if !valid(key){return None;}let mut digest=[0;32];for (i,byte) in digest.iter_mut().enumerate(){*byte=u8::from_str_radix(&key[i*2..i*2+2],16).ok()?;}Some(digest)}
pub(super) fn key_string(digest:&[u8;32])->String{const HEX:&[u8;16]=b"0123456789abcdef";let mut text=String::with_capacity(64);for byte in digest{text.push(HEX[(byte>>4)as usize]as char);text.push(HEX[(byte&15)as usize]as char);}text}
fn invalid()->io::Error{io::Error::new(io::ErrorKind::InvalidData,"invalid owner binding descriptor")}
fn applied(commit:dm_store::Commit)->io::Result<()>{if commit==dm_store::Commit::Applied{Ok(())}else{Err(io::Error::new(io::ErrorKind::WouldBlock,"binding descriptor publication conflict"))}}
pub(crate) fn locator(store:Store,identity:&str)->io::Result<Key>{if !valid(identity){return Err(invalid());}Ok(records(store)?.locator_key(&format!("index:{identity}")))}
/// Projection publication state only: CURRENT query roots remain authority.
/// Immutable unchanged pages share their already published dependency closure.
#[derive(Default)]
pub(super) struct Publisher{pages:BTreeMap<u8,Vec<String>>,summary_pages:Vec<String>,dirty:BTreeSet<u8>,identity:Option<String>,pin:Option<dm_store::RootPin>}
impl Publisher{
 pub fn changed(&mut self,bucket:u8){self.dirty.insert(bucket);self.identity=None;}
 pub fn bytes(&self)->usize{128+self.summary_pages.capacity()*std::mem::size_of::<String>()+self.summary_pages.iter().map(String::capacity).sum::<usize>()+self.pin.as_ref().map_or(0,dm_store::RootPin::retained_bytes)+self.pages.values().map(|names|64+names.capacity()*std::mem::size_of::<String>()+names.iter().map(String::capacity).sum::<usize>()).sum::<usize>()+self.dirty.len()*32+self.identity.as_ref().map_or(0,String::capacity)}
}
impl OwnerBindingQueries {
 pub(crate) fn publish_descriptor(&self)->io::Result<Option<String>>{
  self.publish_descriptor_with_summaries(None)
 }
 pub(super) fn publish_descriptor_with_summaries(&self,summary_pages:Option<&[String]>)->io::Result<Option<String>>{
  let Some(store)=self.store.clone()else{return Ok(None)};
  if self.directory.is_empty(){
   if let Some(alias)=&self.producer_alias{
    let previous=store.read_many_bounded(std::slice::from_ref(alias),64,64,None)?;
    if previous.witnesses[0].value_digest.is_some(){applied(store.retire_named_root(&previous.witnesses[0],None)?)?;}
   }
   *self.publisher.lock().unwrap_or_else(|e|e.into_inner())=Publisher::default();return Ok(None);
  }
  if self.directory.len()>100000||self.directory.keys().any(|owner|owner.len()>16384){return Err(invalid());}
  let started=std::time::Instant::now();let mut publisher=self.publisher.lock().unwrap_or_else(|e|e.into_inner());
  let summaries=summary_pages.unwrap_or(&publisher.summary_pages).to_vec();
  if summaries.len()>196||summaries.iter().any(|name|!name.strip_prefix("summary-ownership:").is_some_and(valid))||summaries.iter().collect::<BTreeSet<_>>().len()!=summaries.len(){return Err(invalid());}
  let alias=self.producer_alias.as_ref().ok_or_else(||io::Error::new(io::ErrorKind::InvalidInput,"owner binding producer scope missing"))?;
  let previous=store.read_many_bounded(std::slice::from_ref(alias),64,64,None)?;
  let previous_identity=previous.values[0].as_deref().map(|bytes|std::str::from_utf8(bytes).map(str::to_owned).map_err(|_|invalid())).transpose()?;
  if previous_identity.as_ref().is_some_and(|identity|!valid(identity)){return Err(invalid());}
  if publisher.dirty.is_empty()&&summaries==publisher.summary_pages{if let Some(identity)=&publisher.identity{if previous_identity.as_ref()==Some(identity){return Ok(Some(identity.clone()));}}}
  // Keep the last accepted index alive while concurrent publishers may change
  // its alias; one transactional stage owns all fresh/reused packed locators.
  let retained_identity=publisher.identity.as_deref().or(previous_identity.as_deref());
  let mut rebuild_pages=false;
  let previous_pin=if let Some(pin)=publisher.pin.as_ref(){Some(pin.clone())}else if let Some(identity)=retained_identity{match pin_descriptor(&store,identity){
   Ok(pin)=>Some(pin),
   // A concurrent writer may retire our old process-local descriptor. Regenerate
   // its pages from the current producer directory, not stale locator guesses.
   Err(error) if matches!(error.kind(),io::ErrorKind::NotFound|io::ErrorKind::WouldBlock)=>{rebuild_pages=true;None},
   Err(error)=>return Err(error),
  }}else{None};
  let stage=store.begin_producer_stage(None)?;
  let records=records(store.clone())?;let mut current_pages=publisher.pages.clone();let mut pending=Vec::new();let mut edges=BTreeMap::new();let mut pending_bytes=0usize;let mut serialized_owners=0usize;let mut fresh_nodes=Vec::new();let mut leaf_witnesses=Vec::new();
  // Only buckets whose CURRENT owner result roots changed need serialization.
  // Canonical ordering and page boundaries exactly match fresh publication.
  let changed=if rebuild_pages{self.directory.values().map(|entry|entry.bucket).collect::<BTreeSet<_>>()}else{publisher.dirty.clone()};
  if rebuild_pages{current_pages.clear();}
  let mut buckets:BTreeMap<u8,Vec<(&String,&[u8;32])>>=changed.iter().map(|bucket|(*bucket,Vec::new())).collect();
  for(owner,entry)in &self.directory{if let Some(rows)=buckets.get_mut(&entry.bucket){rows.push((owner,&entry.root));}}
  for (bucket,rows) in buckets{
   let mut names=Vec::new();serialized_owners+=rows.len();
   for chunk in rows.chunks(512){
    let bytes=rmp_serde::to_vec_named(chunk).map_err(|_|invalid())?;
    if bytes.len()>1024*1024{return Err(invalid());}
    let name=format!("page:{:x}",Sha256::digest(&bytes));
    let children=chunk.iter().map(|(_,root)|Key::new(Self::namespace(),key_string(root))).collect();
    for(owner,root)in chunk{
     if let Some(digest)=self.directory.get(owner.as_str()).and_then(|entry|entry.published){
      leaf_witnesses.push(dm_store::ReadWitness{key:Key::new(Self::namespace(),key_string(root)),value_digest:Some(key_string(&digest))});
     }
    }
    pending_bytes+=bytes.len();edges.insert(records.locator_key(&name),children);pending.push((name.clone(),bytes));fresh_nodes.push(records.locator_key(&name));names.push(name);
    if pending.len()>=16||pending_bytes>=1024*1024{applied(records.write_many_owned(&pending,&edges,&stage,None)?)?;mark_leaves(&store,&mut leaf_witnesses)?;pending.clear();edges.clear();pending_bytes=0;}
   }
   if names.is_empty(){current_pages.remove(&bucket);}else{current_pages.insert(bucket,names);}
  }
  if !pending.is_empty(){applied(records.write_many_owned(&pending,&edges,&stage,None)?)?;mark_leaves(&store,&mut leaf_witnesses)?;}
  let pages:Vec<_>=current_pages.iter().flat_map(|(bucket,names)|names.iter().map(move|name|(*bucket,name.clone()))).collect();
  let page_count=pages.len();
  let bytes=rmp_serde::to_vec_named(&Index{version:3,count:self.directory.len(),pages:pages.clone(),summary_pages:summaries.clone()}).map_err(|_|invalid())?;
  if bytes.len()>512*1024||pages.len()>512{return Err(invalid());}
  let identity=format!("{:x}",Sha256::digest(&bytes));let name=format!("index:{identity}");
  if pages.len()+summaries.len()>1023{return Err(invalid());}
  let edges=BTreeMap::from([(records.locator_key(&name),pages.iter().map(|(_,name)|records.locator_key(name)).chain(summaries.iter().map(|name|records.locator_key(name))).collect())]);
  let index_key=records.locator_key(&name);
  applied(records.write_many_owned(&[(name,bytes)],&edges,&stage,None)?)?;
  let new_pin=pin_descriptor(&store,&identity)?;
  let ownership=BTreeMap::from([(alias.clone(),vec![index_key.clone()])]);
  // Until this succeeds the old durable alias remains untouched. Process-local
  // Publisher state is installed only after the complete immutable DAG is owned.
  applied(store.commit_with_dependencies(&previous.witnesses,&[dm_store::Change::Put(alias.clone(),identity.as_bytes().to_vec())],&ownership,None)?)?;
  fresh_nodes.push(index_key);
  stage.mark_complete_packed_members(None)?;
  drop(stage);
  publisher.pages=current_pages;publisher.summary_pages=summaries;publisher.dirty.clear();publisher.identity=Some(identity.clone());publisher.pin=Some(new_pin);
  let old_root=previous_pin.as_ref().map(|pin|pin.root().clone());drop(previous_pin);
  if let Some(old_root)=old_root{if old_root!=fresh_nodes[fresh_nodes.len()-1]{
   match store.collect_retirable_roots(&[old_root],None){
    Ok(stats)=>{if std::env::var_os("DM_BUILD_TRACE").is_some(){eprintln!("DM_BUILD_TRACE owner binding historical root retirement: deleted={} protected={} conflicts={}",stats.deleted,stats.protected,stats.conflicts);}},
    Err(error)=>eprintln!("DM_STORE owner binding historical root retained: {error}"),
   }
  }}

  if std::env::var_os("DM_BUILD_TRACE").is_some(){eprintln!("DM_BUILD_TRACE owner binding descriptor: owners={} pages={} serialized_owners={serialized_owners} metadata_bytes={} publication_seconds={:.3}",self.directory.len(),page_count,self.directory_bytes,started.elapsed().as_secs_f64());}
  Ok(Some(identity))
 }
}
// Root payloads are finite embedded semantic maps with no external handles.
// Only physical receipts minted by the successful current writer or a current
// canonical authenticated restore are eligible. The owning descriptor page has
// already joined the transactional publication stage before this is called.
fn mark_leaves(store:&Store,witnesses:&mut Vec<dm_store::ReadWitness>)->io::Result<()>{
 for window in witnesses.chunks(1024){applied(store.mark_retirable_roots(window,None)?)?;}
 witnesses.clear();Ok(())
}
pub(crate) fn global_overlay(shared:&SharedLowerBindings)->SharedLowerBindings{
 let mut overlay=shared.clone();overlay.member_global_oracle=Some(dm_codegen_byond::PreparedMemberGlobals::new(Arc::new(shared.clone())).oracle());overlay.lazy_owners=Default::default();overlay.member_types.clear();overlay.member_globals.clear();overlay.known_member_fields.clear();
 overlay.member_procs.clear();overlay.known_member_procs.clear();overlay.member_proc_return_types.clear();overlay.parent_types.clear();overlay.member_type_fingerprints.clear();overlay
}
struct Lease{_reservation:dm_output::retained_memory::AllocationReservation}
#[derive(Default)]
struct Window{rows:BTreeMap<String,(u64,dm_codegen_byond::OwnerBindingGuard)>,recent:BTreeMap<u64,String>,clock:u64}
impl Window{
 fn tick(&mut self)->u64{if self.clock==u64::MAX{self.rows.clear();self.recent.clear();self.clock=0;}self.clock+=1;self.clock}
 fn get(&mut self,owner:&str)->Option<dm_codegen_byond::OwnerBindingGuard>{let clock=self.tick();let(recent,row)=self.rows.get_mut(owner)?;self.recent.remove(recent);*recent=clock;self.recent.insert(clock,owner.to_owned());Some(row.clone())}
 fn insert(&mut self,owner:String,row:dm_codegen_byond::OwnerBindingGuard){let clock=self.tick();if let Some((old,_))=self.rows.insert(owner.clone(),(clock,row)){self.recent.remove(&old);}self.recent.insert(clock,owner);}
 fn evict(&mut self)->bool{let Some((_,owner))=self.recent.pop_first()else{return false};self.rows.remove(&owner);true}
}
struct Reader{
 identity:String,store:Store,pin:dm_store::RootPin,entries:Vec<(String,[u8;32])>,current:Option<im::OrdMap<String,DirectoryEntry>>,metadata_bytes:usize,
 cache:std::sync::Mutex<Window>,account:Arc<dm_output::retained_memory::AllocationAccount>,transient_account:Arc<dm_output::retained_memory::AllocationAccount>,
 hits:std::sync::atomic::AtomicUsize,misses:std::sync::atomic::AtomicUsize,batches:std::sync::atomic::AtomicUsize,
}
fn pin_descriptor(store:&Store,identity:&str)->io::Result<dm_store::RootPin>{
 let key=locator(store.clone(),identity)?;
 let row=store.read_many_bounded(std::slice::from_ref(&key),64*1024,64*1024,None)?;
 let witness=row.witnesses.first().filter(|w|w.value_digest.is_some()).ok_or_else(||io::Error::new(io::ErrorKind::NotFound,"owner binding descriptor root missing"))?;
 store.pin_named_root(witness,None)
}
pub(crate) fn open(store:Store,identity:&str)->io::Result<Arc<dyn dm_codegen_byond::OwnerBindingResolver>>{
 if !valid(identity){return Err(invalid());}
 let pin=pin_descriptor(&store,identity)?;let records=records(store.clone())?;
 let rows=records.read_many(&[format!("index:{identity}")],512*1024,512*1024,None)?;
 let bytes=rows.first().and_then(Option::as_ref).ok_or_else(invalid)?;
 if format!("{:x}",Sha256::digest(bytes))!=identity{return Err(invalid());}
 let index:Index=rmp_serde::from_slice(bytes).map_err(|_|invalid())?;
 if !matches!(index.version,2|3)||index.count==0||index.count>100000||index.pages.is_empty()||index.pages.len()>512||index.count>index.pages.len().saturating_mul(512)||index.summary_pages.len()>196||index.pages.len()+index.summary_pages.len()>1023||index.summary_pages.iter().any(|name|!name.strip_prefix("summary-ownership:").is_some_and(valid))||index.summary_pages.iter().collect::<BTreeSet<_>>().len()!=index.summary_pages.len()||(index.version==2&&!index.summary_pages.is_empty()){return Err(invalid());}
 let page_names:Vec<_>=index.pages.iter().map(|(_,name)|name.clone()).collect();let mut unique=BTreeSet::new();let mut entries=Vec::with_capacity(index.count);let mut metadata_bytes=std::mem::size_of::<Reader>();
 for window in page_names.chunks(64){
  let rows=records.read_many(window,1024*1024,8*1024*1024,None)?;if rows.len()!=window.len(){return Err(invalid());}
  for(name,bytes)in window.iter().zip(rows){
   let Some(digest)=name.strip_prefix("page:")else{return Err(invalid())};if !valid(digest)||!unique.insert(name.clone()){return Err(invalid());}
   let bytes=bytes.ok_or_else(invalid)?;if format!("{:x}",Sha256::digest(&bytes))!=digest{return Err(invalid());}
   let rows:Vec<(String,[u8;32])>=rmp_serde::from_slice(&bytes).map_err(|_|invalid())?;let bucket=index.pages.iter().find(|(_,candidate)|candidate==name).map(|(bucket,_)|*bucket).ok_or_else(invalid)?;
   if rows.len()>512||rows.windows(2).any(|rows|rows[0].0>=rows[1].0)||rows.iter().any(|(owner,_)|owner.len()>16384||Sha256::digest(owner.as_bytes())[0]!=bucket){return Err(invalid());}
   metadata_bytes=metadata_bytes.saturating_add(rows.iter().map(|(owner,_)|owner.capacity()+std::mem::size_of::<(String,[u8;32])>()).sum::<usize>());if metadata_bytes>8*1024*1024{return Err(invalid());}entries.extend(rows);
  }
 }
 entries.sort_by(|a,b|a.0.cmp(&b.0));if entries.len()!=index.count||entries.windows(2).any(|rows|rows[0].0>=rows[1].0){return Err(invalid());}
 if std::env::var_os("DM_BUILD_TRACE").is_some(){eprintln!("DM_BUILD_TRACE owner binding lazy frontier restored: owners={} descriptor_pages={} eager_owner_payloads=0 metadata_bytes={metadata_bytes}",index.count,unique.len());}
 Ok(Arc::new(Reader{identity:identity.to_owned(),store,pin,entries,current:None,metadata_bytes,cache:Default::default(),account:Default::default(),transient_account:Default::default(),hits:Default::default(),misses:Default::default(),batches:Default::default()}))
}

impl OwnerBindingQueries{
 pub(super) fn current_resolver(&self,identity:&str)->io::Result<Arc<dyn dm_codegen_byond::OwnerBindingResolver>>{
  let publisher=self.publisher.lock().unwrap_or_else(|e|e.into_inner());
  if !publisher.dirty.is_empty()||publisher.identity.as_deref()!=Some(identity)||self.directory.is_empty(){return Err(invalid());}
  let store=self.store.clone().ok_or_else(invalid)?;let pin=publisher.pin.clone().ok_or_else(invalid)?;
  // This metadata is the exact CURRENT query roster whose descriptor and
  // dependency closure were successfully published. Share those input handles
  // directly; cold/external descriptors still take the authenticated read path.
  Ok(Arc::new(Reader{identity:identity.to_owned(),store,pin,entries:Vec::new(),current:Some(self.directory.clone()),metadata_bytes:self.directory_bytes+std::mem::size_of::<Reader>(),cache:Default::default(),account:Default::default(),transient_account:Default::default(),hits:Default::default(),misses:Default::default(),batches:Default::default()}))
 }
}
impl dm_codegen_byond::OwnerBindingResolver for Reader{
 fn identity(&self)->&str{&self.identity}
 fn retained_bytes(&self)->usize{self.metadata_bytes+self.pin.retained_bytes()+self.account.live_bytes()+self.transient_account.live_bytes()+4096+self.cache.lock().unwrap_or_else(|e|e.into_inner()).rows.keys().map(|name|name.capacity()+128).sum::<usize>()}
 fn resolve(&self,owner:&str)->Result<Option<dm_codegen_byond::OwnerBindingGuard>,String>{self.resolve_inner(owner).map_err(|error|format!("owner {owner}: {error}"))}
}
impl Reader{
 fn decode(&self,owner:&str,key:&str,bytes:&[u8],cache:&mut Window)->io::Result<dm_codegen_byond::OwnerBindingGuard>{
  let provisional=bytes.len().saturating_mul(64).saturating_add(16384);
  if self.transient_account.live_bytes().saturating_add(provisional)>66*1024*1024{return Err(io::Error::new(io::ErrorKind::OutOfMemory,"owner binding decode exceeds bounded transient window"));}
  let reservation=self.transient_account.reserve(provisional);let data:Root=rmp_serde::from_slice(bytes).map_err(|_|invalid())?;let charge=root_charge(owner,key,&data).saturating_add(owner.len()).saturating_add(256);
  while cache.rows.len()>=2048||self.account.live_bytes().saturating_add(charge)>16*1024*1024{if !cache.evict(){break;}}
  if self.account.live_bytes().saturating_add(charge)>16*1024*1024{return Err(io::Error::new(io::ErrorKind::OutOfMemory,"decoded owner binding exceeds bounded window"));}
  let lease=Arc::new(Lease{_reservation:self.account.reserve(charge)});let guard=dm_codegen_byond::OwnerBindingGuard::new(data,lease);drop(reservation);Ok(guard)
 }
 fn resolve_inner(&self,owner:&str)->io::Result<Option<dm_codegen_byond::OwnerBindingGuard>>{
  if owner.len()>16384{return Err(invalid());}let mut cache=self.cache.lock().unwrap_or_else(|e|e.into_inner());
  if let Some(row)=cache.get(owner){self.hits.fetch_add(1,Ordering::Relaxed);return Ok(Some(row));}
  self.misses.fetch_add(1,Ordering::Relaxed);
  let (wanted_digest,entries)=if let Some(current)=&self.current{
   let Some(wanted)=current.get(owner)else{return Ok(None)};
   let rows=current.range(owner.to_owned()..).take(64).filter(|(path,_)|!cache.rows.contains_key(*path)).map(|(path,entry)|(path,&entry.root)).collect::<Vec<_>>();
   (&wanted.root,rows)
  }else{
   let Ok(index)=self.entries.binary_search_by(|(path,_)|path.as_str().cmp(owner))else{return Ok(None)};
   let start=index/64*64;let end=(start+64).min(self.entries.len());
   (&self.entries[index].1,self.entries[start..end].iter().filter(|(path,_)|!cache.rows.contains_key(path)).map(|(path,digest)|(path,digest)).collect::<Vec<_>>())
  };
  let keys:Vec<_>=entries.iter().map(|(_,digest)|Key::new(OwnerBindingQueries::namespace(),key_string(digest))).collect();
  self.batches.fetch_add(1,Ordering::Relaxed);
  let rows=match self.store.read_many_bounded(&keys,1024*1024,8*1024*1024,None){Ok(rows)=>rows,Err(_)=>{let key=key_string(wanted_digest);let rows=self.store.read_many_bounded(&[Key::new(OwnerBindingQueries::namespace(),&key)],1024*1024,1024*1024,None)?;let bytes=rows.values.first().and_then(Option::as_ref).ok_or_else(invalid)?;let guard=self.decode(owner,&key,bytes,&mut cache)?;cache.insert(owner.to_owned(),guard.clone());return Ok(Some(guard));}};
  if rows.values.len()!=entries.len(){return Err(invalid());}let mut wanted=None;
  // Decode the demanded row first. Neighbors are optional acceleration; failed
  // speculative reads never become absence and are retried if later demanded.
  for demanded in [true,false]{for((path,digest),bytes)in entries.iter().zip(&rows.values){if (path.as_str()==owner)!=demanded{continue;}let Some(bytes)=bytes else{if demanded{return Err(invalid());}continue};let key=key_string(digest);
   let guard=match self.decode(path,&key,bytes,&mut cache){Ok(guard)=>guard,Err(error)=>{if demanded{return Err(error);}continue;}};
   if demanded{wanted=Some(guard.clone());}cache.insert((*path).clone(),guard);
  }}
  let _=cache.get(owner);wanted.map(Some).ok_or_else(invalid)
 }
}
impl Drop for Reader{fn drop(&mut self){if std::env::var_os("DM_BUILD_TRACE").is_some(){eprintln!("DM_BUILD_TRACE owner binding lazy demand: hits={} misses={} batches={} live_bytes={}",self.hits.load(Ordering::Relaxed),self.misses.load(Ordering::Relaxed),self.batches.load(Ordering::Relaxed),self.account.live_bytes());}}}
