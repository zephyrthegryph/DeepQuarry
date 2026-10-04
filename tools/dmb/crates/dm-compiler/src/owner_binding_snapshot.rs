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
pub(super) struct Publisher{pages:BTreeMap<u8,Vec<String>>,summary_pages:Vec<String>,summary_witnesses:BTreeMap<String,dm_store::ReadWitness>,dirty:BTreeSet<u8>,identity:Option<String>,pin:Option<dm_store::RootPin>}
impl Publisher{
 pub(super) fn owned_summary_pages(&self)->(BTreeMap<String,dm_store::ReadWitness>,Option<dm_store::RootPin>){
  match &self.pin{Some(pin)=>(self.summary_witnesses.clone(),Some(pin.clone())),None=>(BTreeMap::new(),None)}
 }

 pub fn changed(&mut self,bucket:u8){self.dirty.insert(bucket);self.identity=None;}
 pub fn bytes(&self)->usize{128+self.summary_witnesses.iter().map(|(name,witness)|name.capacity()+256+witness.key.namespace.capacity()+witness.key.name.capacity()+witness.value_digest.as_ref().map_or(0,String::capacity)).sum::<usize>()+self.summary_pages.capacity()*std::mem::size_of::<String>()+self.summary_pages.iter().map(String::capacity).sum::<usize>()+self.pin.as_ref().map_or(0,dm_store::RootPin::retained_bytes)+self.pages.values().map(|names|64+names.capacity()*std::mem::size_of::<String>()+names.iter().map(String::capacity).sum::<usize>()).sum::<usize>()+self.dirty.len()*32+self.identity.as_ref().map_or(0,String::capacity)}
}
impl OwnerBindingQueries {
 /// Restore only the actual scoped producer's pinned completed directory. The
 /// current input roster still revalidates every root/topology before demand;
 /// this restores transport ownership, never marks current semantic facts valid.
 pub(super) fn restore_previous_descriptor(&mut self)->io::Result<bool>{
  if self.restore_attempted{return Ok(false);}self.restore_attempted=true;
  let Some(store)=self.store.clone()else{return Ok(false)};
  let Some(producer)=&self.producer else{return Ok(false)};
  let Some(pin)=producer.lock().unwrap_or_else(|error|error.into_inner()).pin_current(None)?else{return Ok(false)};
  let identity=pin.root().name.strip_prefix("index:").ok_or_else(invalid)?.to_owned();
  if locator(store.clone(),&identity)?!=*pin.root(){return Err(invalid());}
  let reader=open_reader(store.clone(),&identity)?;
  let charge=reader.entries.iter().map(|(owner,_,topology,_,_)|owner.len()*2+336+topology.as_ref().and_then(|(_,parent)|parent.as_ref()).map_or(0,String::capacity)).sum::<usize>();
  if charge>8*1024*1024{return Ok(false);}
  let records=records(store.clone())?;
  let bytes=records.read_many(&[format!("index:{identity}")],512*1024,512*1024,None)?.pop().flatten().ok_or_else(invalid)?;
  if format!("{:x}",Sha256::digest(&bytes))!=identity{return Err(invalid());}
  let index:Index=rmp_serde::from_slice(&bytes).map_err(|_|invalid())?;
  let mut summary_witnesses=BTreeMap::new();
  for group in index.summary_pages.chunks(64){
   let values=records.read_many(group,512*1024,8*1024*1024,None)?;
   let keys=group.iter().map(|name|records.locator_key(name)).collect::<Vec<_>>();
   let witnesses=store.witness_many(&keys,64*1024,None)?;
   if values.len()!=group.len()||witnesses.len()!=group.len(){return Err(invalid());}
   for((name,value),witness)in group.iter().zip(values).zip(witnesses){
    let value=value.ok_or_else(invalid)?;let digest=name.strip_prefix("summary-ownership:").ok_or_else(invalid)?;
    if format!("{:x}",Sha256::digest(&value))!=digest||witness.value_digest.is_none(){return Err(invalid());}
    summary_witnesses.insert(name.clone(),witness);
   }
  }
  let mut directory=im::OrdMap::new();let mut buckets=im::OrdMap::<u8,im::OrdSet<String>>::new();
  for(owner,root,topology,field,published)in &reader.entries{
   let bucket=Sha256::digest(owner.as_bytes())[0];let mut members=buckets.get(&bucket).cloned().unwrap_or_default();members.insert(owner.clone());buckets.insert(bucket,members);
   directory.insert(owner.clone(),DirectoryEntry{root:*root,bucket,published:*published,topology:topology.clone(),field_receipt:*field});
  }
  let mut pages=BTreeMap::<u8,Vec<String>>::new();for(bucket,name)in index.pages{pages.entry(bucket).or_default().push(name);}
  self.directory=directory;self.directory_buckets=buckets;self.directory_bytes=charge;
  *self.publisher.get_mut().unwrap_or_else(|error|error.into_inner())=Publisher{pages,summary_pages:index.summary_pages,summary_witnesses,dirty:BTreeSet::new(),identity:Some(identity),pin:Some(pin)};
  if std::env::var_os("DM_BUILD_TRACE").is_some(){eprintln!("DM_BUILD_TRACE owner producer cold descriptor restored: owners={} metadata_bytes={charge} current_inputs_unvalidated=true",self.directory.len());}
  Ok(true)
 }
 pub(crate) fn publish_descriptor(&self)->io::Result<Option<String>>{
  self.publish_descriptor_with_summaries(None)
 }
 pub(super) fn publish_descriptor_with_summaries(&self,summary_pages:Option<&[String]>)->io::Result<Option<String>>{
  let Some(store)=self.store.clone()else{return Ok(None)};
  if self.directory.is_empty(){
   if let Some(producer)=&self.producer{producer.lock().unwrap_or_else(|e|e.into_inner()).clear(None)?;}
   *self.publisher.lock().unwrap_or_else(|e|e.into_inner())=Publisher::default();return Ok(None);
  }
  if self.directory.len()>100000||self.directory.keys().any(|owner|owner.len()>16384){return Err(invalid());}
  let started=std::time::Instant::now();let mut publisher=self.publisher.lock().unwrap_or_else(|e|e.into_inner());
  let summaries=summary_pages.unwrap_or(&publisher.summary_pages).to_vec();
  if summaries.len()>196||summaries.iter().any(|name|!name.strip_prefix("summary-ownership:").is_some_and(valid))||summaries.iter().collect::<BTreeSet<_>>().len()!=summaries.len(){return Err(invalid());}
  // Current immutable index pins protect cached pages independently of the
  // scoped selector. The common publisher performs the entire witnessed swap.
  if publisher.dirty.is_empty()&&summaries==publisher.summary_pages{
   if let Some(identity)=publisher.identity.clone(){
    publisher.pin=Some(self.publish_descriptor_root(&store,&identity)?);
    return Ok(Some(identity));
   }
  }
  let rebuild_pages=publisher.pin.is_none()&&!publisher.pages.is_empty();
  let stage=store.begin_producer_stage(None)?;
  let records=records(store.clone())?;let mut current_pages=publisher.pages.clone();let mut pending=Vec::new();let mut edges=BTreeMap::new();let mut pending_bytes=0usize;let mut serialized_owners=0usize;let mut leaf_witnesses=Vec::new();
  // Only buckets whose CURRENT owner result roots changed need serialization.
  // Canonical ordering and page boundaries exactly match fresh publication.
  let changed=if rebuild_pages{self.directory_buckets.keys().copied().collect::<BTreeSet<_>>()}else{publisher.dirty.clone()};
  if rebuild_pages{current_pages.clear();}
  let mut buckets:BTreeMap<u8,Vec<(&String,&[u8;32],&Option<(bool,Option<String>)>,&Option<[u8;32]>,&Option<[u8;32]>)>>=changed.iter().map(|bucket|(*bucket,Vec::new())).collect();
  // Membership is maintained by the same actual directory insert/remove producer.
  // Sparse publication visits only changed SHA buckets, in canonical owner order.
  for(bucket,rows)in &mut buckets{if let Some(members)=self.directory_buckets.get(bucket){for owner in members{let entry=self.directory.get(owner).ok_or_else(invalid)?;if entry.bucket!=*bucket{return Err(invalid());}rows.push((owner,&entry.root,&entry.topology,&entry.field_receipt,&entry.published));}}}
  for (bucket,rows) in buckets{
   let mut names=Vec::new();serialized_owners+=rows.len();
   for chunk in rows.chunks(512){
    let bytes=rmp_serde::to_vec_named(chunk).map_err(|_|invalid())?;
    if bytes.len()>1024*1024{return Err(invalid());}
    let name=format!("page:{:x}",Sha256::digest(&bytes));
    let children=chunk.iter().map(|(_,root,_,_,_)|Key::new(Self::namespace(),key_string(root))).collect();
    for(owner,root,_,_,_)in chunk{
     if let Some(digest)=self.directory.get(owner.as_str()).and_then(|entry|entry.published){
      leaf_witnesses.push(dm_store::ReadWitness{key:Key::new(Self::namespace(),key_string(root)),value_digest:Some(key_string(&digest))});
     }
    }
    pending_bytes+=bytes.len();edges.insert(records.locator_key(&name),children);pending.push((name.clone(),bytes));names.push(name);
    if pending.len()>=16||pending_bytes>=1024*1024{applied(records.write_many_owned(&pending,&edges,&stage,None)?)?;mark_leaves(&store,&mut leaf_witnesses)?;pending.clear();edges.clear();pending_bytes=0;}
   }
   if names.is_empty(){current_pages.remove(&bucket);}else{current_pages.insert(bucket,names);}
  }
  if !pending.is_empty(){applied(records.write_many_owned(&pending,&edges,&stage,None)?)?;mark_leaves(&store,&mut leaf_witnesses)?;}
  let pages:Vec<_>=current_pages.iter().flat_map(|(bucket,names)|names.iter().map(move|name|(*bucket,name.clone()))).collect();
  let page_count=pages.len();
  let bytes=rmp_serde::to_vec_named(&Index{version:6,count:self.directory.len(),pages:pages.clone(),summary_pages:summaries.clone()}).map_err(|_|invalid())?;
  if bytes.len()>512*1024||pages.len()>512{return Err(invalid());}
  let identity=format!("{:x}",Sha256::digest(&bytes));let name=format!("index:{identity}");
  if pages.len()+summaries.len()>1023{return Err(invalid());}
  let edges=BTreeMap::from([(records.locator_key(&name),pages.iter().map(|(_,name)|records.locator_key(name)).chain(summaries.iter().map(|name|records.locator_key(name))).collect())]);
  applied(records.write_many_owned(&[(name,bytes)],&edges,&stage,None)?)?;
  let new_pin=self.publish_descriptor_root(&store,&identity)?;
  let mut summary_witnesses=BTreeMap::new();
  for group in summaries.chunks(64){let keys=group.iter().map(|name|records.locator_key(name)).collect::<Vec<_>>();let witnesses=store.witness_many(&keys,64*1024,None)?;if witnesses.len()!=group.len()||witnesses.iter().any(|witness|witness.value_digest.is_none()){return Err(invalid());}for(name,witness)in group.iter().zip(witnesses){summary_witnesses.insert(name.clone(),witness);}}

  stage.mark_complete_packed_members(None)?;
  drop(stage);
  publisher.pages=current_pages;publisher.summary_pages=summaries;publisher.summary_witnesses=summary_witnesses;publisher.dirty.clear();publisher.identity=Some(identity.clone());publisher.pin=Some(new_pin);

  if std::env::var_os("DM_BUILD_TRACE").is_some(){eprintln!("DM_BUILD_TRACE owner binding descriptor: owners={} pages={} serialized_owners={serialized_owners} metadata_bytes={} publication_seconds={:.3}",self.directory.len(),page_count,self.directory_bytes,started.elapsed().as_secs_f64());}
  Ok(Some(identity))
 }
 fn publish_descriptor_root(&self,store:&Store,identity:&str)->io::Result<dm_store::RootPin>{
  let key=locator(store.clone(),identity)?;
  let observed=store.read_many_bounded(std::slice::from_ref(&key),36,36,None)?;
  let root=observed.witnesses.first().filter(|root|root.value_digest.is_some()).ok_or_else(||io::Error::new(io::ErrorKind::NotFound,"owner descriptor root missing before publication"))?;
  self.producer.as_ref().ok_or_else(||io::Error::new(io::ErrorKind::InvalidInput,"owner binding producer scope missing"))?.lock().unwrap_or_else(|e|e.into_inner()).publish(root,None)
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
 // The current producer already owns the counted member-name result. Copy
 // only global transport fields; owner maps are intentionally absent here.
 let oracle=shared.member_global_oracle.clone().unwrap_or_else(||
  dm_codegen_byond::PreparedMemberGlobals::new(Arc::new(shared.clone())).oracle());
 SharedLowerBindings {
  member_global_oracle:Some(oracle),
  lazy_declarations:shared.lazy_declarations.clone(),
  modified_instances:shared.modified_instances.clone(),
  global_proc_return_types:shared.global_proc_return_types.clone(),
  fields:shared.fields.clone(),globals:shared.globals.clone(),
  field_types:shared.field_types.clone(),global_types:shared.global_types.clone(),
  global_procs:shared.global_procs.clone(),
  numeric_constants:shared.numeric_constants.clone(),
  string_constants:shared.string_constants.clone(),
  fingerprint:shared.fingerprint.clone(),
  ..SharedLowerBindings::default()
 }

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
struct FieldChainMemo{rows:BTreeMap<[u8;32],(Option<dm_codegen_byond::OwnerChainIdentity>,dm_output::retained_memory::AllocationReservation)>,bytes:usize}
impl Default for FieldChainMemo{fn default()->Self{Self{rows:BTreeMap::new(),bytes:0}}}
struct Reader{
 identity:String,store:Store,pin:dm_store::RootPin,entries:Vec<(String,[u8;32],Option<(bool,Option<String>)>,Option<[u8;32]>,Option<[u8;32]>)>,current:Option<im::OrdMap<String,DirectoryEntry>>,metadata_bytes:usize,
 field_chains:std::sync::Mutex<FieldChainMemo>,cache:std::sync::Mutex<Window>,account:Arc<dm_output::retained_memory::AllocationAccount>,transient_account:Arc<dm_output::retained_memory::AllocationAccount>,
 hits:std::sync::atomic::AtomicUsize,misses:std::sync::atomic::AtomicUsize,batches:std::sync::atomic::AtomicUsize,
}
fn pin_descriptor(store:&Store,identity:&str)->io::Result<dm_store::RootPin>{
 let key=locator(store.clone(),identity)?;
 let row=store.read_many_bounded(std::slice::from_ref(&key),64*1024,64*1024,None)?;
 let witness=row.witnesses.first().filter(|w|w.value_digest.is_some()).ok_or_else(||io::Error::new(io::ErrorKind::NotFound,"owner binding descriptor root missing"))?;
 store.pin_named_root(witness,None)
}
pub(crate) fn open(store:Store,identity:&str)->io::Result<Arc<dyn dm_codegen_byond::OwnerBindingResolver>>{Ok(open_reader(store,identity)?)}
fn open_reader(store:Store,identity:&str)->io::Result<Arc<Reader>>{
 if !valid(identity){return Err(invalid());}
 let pin=pin_descriptor(&store,identity)?;let records=records(store.clone())?;
 let rows=records.read_many(&[format!("index:{identity}")],512*1024,512*1024,None)?;
 let bytes=rows.first().and_then(Option::as_ref).ok_or_else(invalid)?;
 if format!("{:x}",Sha256::digest(bytes))!=identity{return Err(invalid());}
 let index:Index=rmp_serde::from_slice(bytes).map_err(|_|invalid())?;
 if !matches!(index.version,2|3|4|5|6)||index.count==0||index.count>100000||index.pages.is_empty()||index.pages.len()>512||index.count>index.pages.len().saturating_mul(512)||index.summary_pages.len()>196||index.pages.len()+index.summary_pages.len()>1023||index.summary_pages.iter().any(|name|!name.strip_prefix("summary-ownership:").is_some_and(valid))||index.summary_pages.iter().collect::<BTreeSet<_>>().len()!=index.summary_pages.len()||(index.version==2&&!index.summary_pages.is_empty()){return Err(invalid());}
 let page_names:Vec<_>=index.pages.iter().map(|(_,name)|name.clone()).collect();let mut unique=BTreeSet::new();let mut entries=Vec::with_capacity(index.count);let mut metadata_bytes=std::mem::size_of::<Reader>();
 for (page_window,window) in index.pages.chunks(64).zip(page_names.chunks(64)){
  let rows=records.read_many(window,1024*1024,8*1024*1024,None)?;if rows.len()!=window.len(){return Err(invalid());}
  for((bucket,name),bytes)in page_window.iter().zip(rows){
   let Some(digest)=name.strip_prefix("page:")else{return Err(invalid())};if !valid(digest)||!unique.insert(name.clone()){return Err(invalid());}
   let bytes=bytes.ok_or_else(invalid)?;if format!("{:x}",Sha256::digest(&bytes))!=digest{return Err(invalid());}
   let rows:Vec<(String,[u8;32],Option<(bool,Option<String>)>,Option<[u8;32]>,Option<[u8;32]>)>=if index.version==6{rmp_serde::from_slice(&bytes).map_err(|_|invalid())?}else if index.version==5{let legacy:Vec<(String,[u8;32],Option<(bool,Option<String>)>,Option<[u8;32]>)>=rmp_serde::from_slice(&bytes).map_err(|_|invalid())?;legacy.into_iter().map(|(owner,root,topology,field)|(owner,root,topology,field,None)).collect()}else if index.version==4{let legacy:Vec<(String,[u8;32],Option<(bool,Option<String>)>)>=rmp_serde::from_slice(&bytes).map_err(|_|invalid())?;legacy.into_iter().map(|(owner,root,topology)|(owner,root,topology,None,None)).collect()}else{let legacy:Vec<(String,[u8;32])>=rmp_serde::from_slice(&bytes).map_err(|_|invalid())?;legacy.into_iter().map(|(owner,root)|(owner,root,None,None,None)).collect()};
   if rows.len()>512||rows.windows(2).any(|rows|rows[0].0>=rows[1].0)||rows.iter().any(|(owner,_,topology,_,_)|topology.as_ref().and_then(|(_,parent)|parent.as_ref()).is_some_and(|parent|parent.len()>16384)||owner.len()>16384||Sha256::digest(owner.as_bytes())[0]!=*bucket){return Err(invalid());}
   metadata_bytes=metadata_bytes.saturating_add(rows.iter().map(|(owner,_,topology,_,_)|owner.capacity()+std::mem::size_of::<(String,[u8;32],Option<(bool,Option<String>)>,Option<[u8;32]>,Option<[u8;32]>)>()+topology.as_ref().and_then(|(_,parent)|parent.as_ref()).map_or(0,String::capacity)).sum::<usize>());if metadata_bytes>8*1024*1024{return Err(invalid());}entries.extend(rows);
  }
 }
 entries.sort_by(|a,b|a.0.cmp(&b.0));if entries.len()!=index.count||entries.windows(2).any(|rows|rows[0].0>=rows[1].0){return Err(invalid());}
 if std::env::var_os("DM_BUILD_TRACE").is_some(){eprintln!("DM_BUILD_TRACE owner binding lazy frontier restored: owners={} descriptor_pages={} eager_owner_payloads=0 metadata_bytes={metadata_bytes}",index.count,unique.len());}
 Ok(Arc::new(Reader{identity:identity.to_owned(),store,pin,entries,current:None,metadata_bytes,field_chains:Default::default(),cache:Default::default(),account:Default::default(),transient_account:Default::default(),hits:Default::default(),misses:Default::default(),batches:Default::default()}))
}

impl OwnerBindingQueries{
 pub(super) fn current_resolver(&self,identity:&str)->io::Result<Arc<dyn dm_codegen_byond::OwnerBindingResolver>>{
  let publisher=self.publisher.lock().unwrap_or_else(|e|e.into_inner());
  if !publisher.dirty.is_empty()||publisher.identity.as_deref()!=Some(identity)||self.directory.is_empty(){return Err(invalid());}
  let store=self.store.clone().ok_or_else(invalid)?;let pin=publisher.pin.clone().ok_or_else(invalid)?;
  // This metadata is the exact CURRENT query roster whose descriptor and
  // dependency closure were successfully published. Share those input handles
  // directly; cold/external descriptors still take the authenticated read path.
  Ok(Arc::new(Reader{identity:identity.to_owned(),store,pin,entries:Vec::new(),current:Some(self.directory.clone()),metadata_bytes:self.directory_bytes+std::mem::size_of::<Reader>(),field_chains:Default::default(),cache:Default::default(),account:Default::default(),transient_account:Default::default(),hits:Default::default(),misses:Default::default(),batches:Default::default()}))
 }
}
impl dm_codegen_byond::OwnerBindingResolver for Reader{
 fn field_chain_identity(&self,owner:&str)->Result<Option<[u8;32]>,String>{self.chain_identity(dm_codegen_byond::OwnerChainRole::Fields,owner)}
 fn semantic_chain_identity(&self,owner:&str)->Result<Option<[u8;32]>,String>{self.chain_identity(dm_codegen_byond::OwnerChainRole::Semantic,owner)}
 fn semantic_receipt(&self,owner:&str)->Result<Option<dm_codegen_byond::OwnerFieldReceipt>,String>{
  if owner.len()>16384{return Err("owner semantic receipt path limit".into());}
  let row=if let Some(current)=&self.current{current.get(owner).map(|entry|(entry.published,entry.topology.as_ref()))}else{self.entries.binary_search_by(|(path,_,_,_,_)|path.as_str().cmp(owner)).ok().map(|at|(self.entries[at].4,self.entries[at].2.as_ref()))};
  let Some((Some(root),Some((physical,parent))))=row else{return Ok(None)};
  let mut hash=Sha256::new();hash.update(b"owner-semantic-facet-v1");hash.update(root);hash.update([u8::from(*physical)]);let root=hash.finalize().into();
  Ok(Some(dm_codegen_byond::OwnerFieldReceipt::Present{root,parent:parent.clone()}))
 }
 fn field_receipt(&self,owner:&str)->Result<Option<dm_codegen_byond::OwnerFieldReceipt>,String>{
  if owner.len()>16384{return Err("owner field receipt path limit".into());}
  let row=if let Some(current)=&self.current{current.get(owner).map(|entry|(entry.field_receipt,entry.topology.as_ref()))}else{self.entries.binary_search_by(|(path,_,_,_,_)|path.as_str().cmp(owner)).ok().map(|at|(self.entries[at].3,self.entries[at].2.as_ref()))};
  let Some((facet,topology))=row else{return Ok(Some(dm_codegen_byond::OwnerFieldReceipt::Absent))};
  let (Some(root),Some((_,parent)))=(facet,topology)else{return Ok(None)};
  Ok(Some(dm_codegen_byond::OwnerFieldReceipt::Present{root,parent:parent.clone()}))
 }
 fn receipt(&self,owner:&str)->Result<Option<dm_codegen_byond::OwnerBindingReceipt>,String>{
  let row=if let Some(current)=&self.current{current.get(owner).map(|entry|(entry.root,entry.topology.as_ref()))}else{self.entries.binary_search_by(|(path,_,_,_,_)|path.as_str().cmp(owner)).ok().map(|at|(self.entries[at].1,self.entries[at].2.as_ref()))};
  let Some((root,topology))=row else{return Ok(None)};let Some((physical,parent))=topology else{return Err("legacy owner topology unavailable".into())};
  Ok(Some(dm_codegen_byond::OwnerBindingReceipt{root,physical:*physical,parent:parent.clone()}))
 }
 fn identity(&self)->&str{&self.identity}
 fn retained_bytes(&self)->usize{self.metadata_bytes+self.pin.retained_bytes()+self.account.live_bytes()+self.transient_account.live_bytes()+4096+self.cache.lock().unwrap_or_else(|e|e.into_inner()).rows.keys().map(|name|name.capacity()+128).sum::<usize>()}
 fn resolve(&self,owner:&str)->Result<Option<dm_codegen_byond::OwnerBindingGuard>,String>{self.resolve_inner(owner).map_err(|error|format!("owner {owner}: {error}"))}
}
impl Reader{
 fn chain_identity(&self,role:dm_codegen_byond::OwnerChainRole,owner:&str)->Result<Option<[u8;32]>,String>{
  if owner.len()>16384{return Ok(None);}
  let key=dm_codegen_byond::owner_chain_key(role,owner);
  {let memo=self.field_chains.lock().unwrap_or_else(|e|e.into_inner());if let Some((identity,_))=memo.rows.get(&key){return Ok(identity.map(|identity|identity.root));}}
  let _window=self.cache.lock().unwrap_or_else(|e|e.into_inner());let mut memo=self.field_chains.lock().unwrap_or_else(|e|e.into_inner());
  if let Some((identity,_))=memo.rows.get(&key){return Ok(identity.map(|identity|identity.root));}
  let scratch=dm_codegen_byond::OWNER_FIELD_CHAIN_SCRATCH_BYTES;if self.transient_account.live_bytes().saturating_add(scratch)>66*1024*1024{return Ok(None);}
  let _scratch=self.transient_account.reserve(scratch);
  let walk=dm_codegen_byond::owner_chain_walk(self,role,owner,|key|memo.rows.get(key).map(|(identity,_)|*identity))?;
  let identity=walk.identity;
  let mut admit=|key,identity|{let charge=256usize;if !memo.rows.contains_key(&key)&&memo.rows.len()<4096&&memo.bytes+charge<=1024*1024&&self.account.live_bytes().saturating_add(charge)<=16*1024*1024{let lease=self.account.reserve(charge);memo.rows.insert(key,(identity,lease));memo.bytes+=charge;}};
  if identity.is_none(){admit(key,None);}else{for entry in walk.entries{admit(entry.key,Some(entry.identity));}}
  Ok(identity.map(|identity|identity.root))
 }

 fn decode(&self,owner:&str,key:&str,bytes:&[u8],cache:&mut Window)->io::Result<dm_codegen_byond::OwnerBindingGuard>{
  let provisional=bytes.len().saturating_mul(64).saturating_add(16384);
  if self.transient_account.live_bytes().saturating_add(provisional)>66*1024*1024{return Err(io::Error::new(io::ErrorKind::OutOfMemory,"owner binding decode exceeds bounded transient window"));}
  let reservation=self.transient_account.reserve(provisional);let data:Root=rmp_serde::from_slice(bytes).map_err(|_|invalid())?;let charge=root_charge(owner,key,&data).saturating_add(owner.len()).saturating_add(256);
  // Optional chain memoization cannot consume admission needed by an actual
  // required owner row. Lock order is row window then chain memo everywhere.
  if self.account.live_bytes().saturating_add(charge)>16*1024*1024{*self.field_chains.lock().unwrap_or_else(|e|e.into_inner())=FieldChainMemo::default();}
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
   let Ok(index)=self.entries.binary_search_by(|(path,_,_,_,_)|path.as_str().cmp(owner))else{return Ok(None)};
   let start=index/64*64;let end=(start+64).min(self.entries.len());
   (&self.entries[index].1,self.entries[start..end].iter().filter(|(path,_,_,_,_)|!cache.rows.contains_key(path)).map(|(path,digest,_,_,_)|(path,digest)).collect::<Vec<_>>())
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
