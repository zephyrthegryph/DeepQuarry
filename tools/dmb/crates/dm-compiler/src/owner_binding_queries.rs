//! Owner-local symbolic binding roots. Physical table IDs are never cache inputs.
//! Current allocation aliases compose separately from the immutable semantic roots.
#[path="owner_binding_projection.rs"] mod projection;
#[path="owner_binding_snapshot.rs"] pub(super) mod snapshot;
#[path="owner_binding_summary.rs"] mod summary;
#[path="owner_binding_oracle.rs"] mod oracle;
#[path="owner_binding_tracked.rs"] mod tracked;
#[path="owner_binding_field_types.rs"] mod field_types;
pub(crate) use field_types::OwnerFieldTypes;
#[path="owner_binding_receipts.rs"] mod receipts;
pub(crate) use receipts::{ClassBindingReceipt,BindingReceiptFrontier,NamedDirectory};
pub(crate) use projection::NamedFieldRecipe;
// Request-local read acceleration over one immutable assembly image. No
// errors or cross-image validity are cached; pressure keeps scalar demand.
struct OwnerInputWindow<'a,I:AssemblyImage> {
 image:&'a I,start:usize,rows:Vec<byond_dmb::dmb::Class>,
 account:Arc<dm_output::retained_memory::AllocationAccount>,
 row_lease:Option<dm_output::retained_memory::AllocationReservation>,
 parent_slots:Option<dm_output::retained_memory::AllocationReservation>,
 parents:Vec<(usize,Arc<[u8]>,dm_output::retained_memory::AllocationReservation)>,
}
impl<'a,I:AssemblyImage> OwnerInputWindow<'a,I> {
 fn new(image:&'a I)->Self {
  let account=Arc::new(dm_output::retained_memory::AllocationAccount::default());
  let row_lease=account.try_reserve(64*std::mem::size_of::<byond_dmb::dmb::Class>()*2+256,128*1024);
  let parent_slots=account.try_reserve(64*std::mem::size_of::<(usize,Arc<[u8]>,dm_output::retained_memory::AllocationReservation)>()+256,128*1024);
  let mut parents=Vec::new();if parent_slots.is_some(){parents.reserve_exact(64);}
  Self{image,start:0,rows:Vec::new(),account,row_lease,parent_slots,parents}
 }
 fn class(&mut self,index:usize)->Result<byond_dmb::dmb::Class,String> {
  if self.row_lease.is_none(){return self.image.class(index).map_err(|error|error.to_string());}
  if index<self.start||index>=self.start+self.rows.len(){
   self.rows=Vec::new();self.start=index/64*64;
   let end=self.start.saturating_add(64).min(self.image.class_count());
   self.rows=self.image.class_range(self.start,end).map_err(|error|error.to_string())?;
   if self.rows.len()!=end-self.start{return Err("owner input class window extent mismatch".into());}
  }
  self.rows.get(index-self.start).cloned().ok_or_else(||"owner input class window index".into())
 }
 fn parent(&mut self,index:usize)->Result<Arc<[u8]>,String> {
  if index>=self.image.class_count(){return Ok(Arc::from([]));}
  if let Some((_,value,_))=self.parents.iter().find(|(id,_,_)|*id==index){return Ok(Arc::clone(value));}
  let row=if index>=self.start&&index<self.start+self.rows.len(){self.rows[index-self.start].clone()}else{self.image.class(index).map_err(|error|error.to_string())?};
  let value=self.image.string_value(row.path_string_id()).map_err(|error|error.to_string())?;
  let bytes=value.as_deref().unwrap_or_default();
  // Original demand allocates its returned parent. Admission precedes only
  // optional cache ownership; denial preserves that same scalar result.
  let lease=if self.parent_slots.is_some(){self.account.try_reserve(bytes.len().saturating_add(128),128*1024)}else{None};
  let result:Arc<[u8]>=Arc::from(bytes);
  if let Some(lease)=lease{if self.parents.len()==64{self.parents.remove(0);}self.parents.push((index,Arc::clone(&result),lease));}
  Ok(result)
 }
}
use super::*;
use serde::{Serialize,Deserialize};
use dm_codegen_byond::{AllocationCensus,CompactMap,CompactSet};
use sha2::{Digest,Sha256};
type Root=dm_codegen_byond::OwnerSemanticBindings;
#[derive(Clone)]
pub(super) struct DirectoryEntry{root:[u8;32],bucket:u8,published:Option<[u8;32]>,topology:Option<(bool,Option<String>)>,field_receipt:Option<[u8;32]>}
#[derive(Default)]
pub(crate) struct OwnerBindingQueries {
 roots:im::OrdMap<String,(Arc<str>,Root)>,snapshot:SharedLowerBindings,store:Option<Store>,producer:Option<std::sync::Mutex<dm_store::ScopedRootPublisher>>,bytes:usize,
 projections:projection::Cache,snapshot_ready:bool,recency:HashMap<String,u64>,clock:u64,
 overlap_cache:std::sync::Mutex<Option<(std::sync::Weak<SharedLowerBindings>,usize)>>,
 directory:im::OrdMap<String,DirectoryEntry>,directory_buckets:im::OrdMap<u8,im::OrdSet<String>>,directory_bytes:usize,restore_attempted:bool,publisher:std::sync::Mutex<snapshot::Publisher>,oracle:oracle::Oracle,summaries:summary::SummaryMemo,field_type_outputs:OwnerFieldTypes,
 owner_transitions:BTreeSet<String>,owner_removals:BTreeSet<String>,
}
impl OwnerBindingQueries {
 pub(crate) fn begin_field_types(&self)->field_types::Builder{field_types::Builder::new(self.field_type_outputs.clone(),self.store.clone())}
 pub(crate) fn accept_field_types(&mut self,types:OwnerFieldTypes){self.field_type_outputs=types;}
 const LIMIT:usize=32*1024*1024;
 fn namespace()->String {format!("owner-binding-roots-v6-{}",env!("DM_EMISSION_FINGERPRINT"))}
 pub(super) fn bind(&mut self,root:&Path,producer:&str){
  let store=crate::cache_store::open(root.join("declaration-fragments.redb")).ok();
  let producer=store.clone().and_then(|store|dm_store::ScopedRootPublisher::new(store,format!("owner-binding-current-v2-{}",env!("DM_EMISSION_FINGERPRINT")),producer).ok()).map(std::sync::Mutex::new);
  *self=Self {store,producer,..Default::default()};
 }
 fn producer_bytes(&self)->usize{self.producer.as_ref().map_or(0,|producer|producer.lock().unwrap_or_else(|e|e.into_inner()).retained_bytes())+self.owner_transitions.iter().chain(self.owner_removals.iter()).map(|key|key.capacity()+96).sum::<usize>()}
 pub(super) fn resident_bytes(&self)->usize{self.producer_bytes()+self.bytes+self.projections.bytes()+self.directory_bytes+self.publisher.lock().unwrap_or_else(|e|e.into_inner()).bytes()+self.oracle.bytes()+self.summaries.bytes()+self.field_type_outputs.bytes()}
 pub(super) fn resident_bytes_excluding(&self,shared:&Arc<SharedLowerBindings>)->usize {
  let mut cached=self.overlap_cache.lock().unwrap_or_else(|error|error.into_inner());
  let live=self.producer_bytes()+recency_charge(&self.recency)+self.projections.bytes()+self.directory_bytes+self.publisher.lock().unwrap_or_else(|e|e.into_inner()).bytes()+self.oracle.bytes()+self.summaries.bytes()+self.field_type_outputs.bytes();
  if let Some((weak,bytes))=&*cached {if weak.upgrade().is_some_and(|old|Arc::ptr_eq(&old,shared)){return bytes.saturating_add(live);}}
  let bytes=resident_charge_excluding(&self.roots,&self.snapshot,Some(shared));
  if std::env::var_os("DM_BUILD_TRACE").is_some(){eprintln!("DM_BUILD_TRACE owner binding allocation census: standalone_bytes={} unique_after_frozen_bytes={} shared_bytes={}",self.bytes,bytes,self.bytes.saturating_sub(bytes));}
  *cached=Some((Arc::downgrade(shared),bytes));bytes.saturating_add(live)
 }
 /// Release derivation-only caches once the current shared resolver owns its
 /// published directory and pin. Keep all descriptor publication state intact.
 pub(super) fn release_derivation_caches(&mut self,shared:&SharedLowerBindings){
  let Some(resolver)=shared.lazy_owners.resolver.as_ref()else{return;};
  let accepted={let publisher=self.publisher.lock().unwrap_or_else(|e|e.into_inner());publisher.owns_clean_descriptor(resolver.identity())};
  if !accepted{return;}
  self.roots=Default::default();self.snapshot=SharedLowerBindings::default();
  self.projections.clear();self.field_type_outputs=Default::default();self.summaries.clear();
  self.recency=Default::default();self.bytes=0;self.snapshot_ready=false;
  *self.overlap_cache.lock().unwrap_or_else(|e|e.into_inner())=None;
 }
 pub(super) fn clear(&mut self){self.field_type_outputs=Default::default();self.summaries.clear();self.oracle.clear();self.directory.clear();self.directory_buckets.clear();self.directory_bytes=0;self.restore_attempted=false;*self.publisher.lock().unwrap_or_else(|e|e.into_inner())=Default::default();self.projections.clear();self.roots.clear();self.snapshot=SharedLowerBindings::default();self.bytes=0;self.snapshot_ready=false;self.recency.clear();*self.overlap_cache.lock().unwrap_or_else(|error|error.into_inner())=None;}
 pub(crate) fn build(&mut self,dmb:&impl AssemblyImage,mut types:HashMap<String,HashMap<String,String>>,pending:&[PendingProc<'_>],shared:&mut SharedLowerBindings,source_debug:Option<&crate::source_debug::SourceDebugIndex<'_>>)->Result<HashMap<String,u32>,String> {
  self.build_with_receipts(dmb,OwnerFieldTypes::legacy(types)?,pending,shared,source_debug,None,None)
 }
 pub(crate) fn build_with_receipts(&mut self,dmb:&impl AssemblyImage,mut types:OwnerFieldTypes,pending:&[PendingProc<'_>],shared:&mut SharedLowerBindings,source_debug:Option<&crate::source_debug::SourceDebugIndex<'_>>,receipts:Option<&Arc<std::sync::Mutex<BindingReceiptFrontier>>>,headers:Option<&super::invocation_queries::AuthoredHeaders>)->Result<HashMap<String,u32>,String>{
  let started=std::time::Instant::now();let mut restore_seconds=0.0;
  self.restore_previous_descriptor().map_err(|error|error.to_string())?;
  shared.lazy_owners=Default::default();shared.member_global_oracle=None;
  shared.member_types=self.snapshot.member_types.clone();shared.member_globals=self.snapshot.member_globals.clone();
  shared.known_member_fields=self.snapshot.known_member_fields.clone();shared.member_procs=self.snapshot.member_procs.clone();
  shared.known_member_procs=self.snapshot.known_member_procs.clone();shared.member_proc_return_types=self.snapshot.member_proc_return_types.clone();shared.parent_types=self.snapshot.parent_types.clone();
  types.bind(self.store.as_ref())?;
  self.field_type_outputs=types.clone();
  self.oracle.begin_sources();
  let mut authored:HashMap<&str,Vec<&PendingProc<'_>>>=HashMap::new();
  for procedure in pending.iter().filter(|_|headers.is_none()) {if !procedure.owner_path.is_empty(){authored.entry(&procedure.owner_path).or_default().push(procedure);}}
  let mut projections=projection::Build::new(&mut self.projections);
  let mut inputs_owned=Vec::with_capacity(dmb.class_count());let mut input_owner_bytes=0usize;
  // Address lookup is a compact roster, not semantic validation. Current
  // declaration producer row/list/prefix licenses govern every shared handle.
  let mut topology=HashMap::<String,(bool,Option<String>)>::new();
  let producer_inputs=if dmb.class_count()<=100000{receipts.map(|frontier|{
   let mut frontier=frontier.lock().unwrap_or_else(|e|e.into_inner());
   if let Some(rows)=frontier.sealed_roster(dmb){Ok(rows)}else{(0..dmb.class_count()).map(|class|frontier.producer_input(dmb,class as u32)).collect::<Result<Vec<_>,String>>()}
  }).transpose()?}else{None};
  let roster_account=Arc::new(dm_output::retained_memory::AllocationAccount::default());
  let _roster_reservation=producer_inputs.as_ref().map(|rows|roster_account.reserve(rows.capacity()*std::mem::size_of::<Option<Arc<receipts::ProducerInput>>>()+64));
  let mut producer_hits=0usize;let mut physical_fallbacks=0usize;
  let mut physical_inputs=OwnerInputWindow::new(dmb);
  for class_id in 0..dmb.class_count(){
   let produced=producer_inputs.as_ref().and_then(|rows|rows.get(class_id)).and_then(Option::as_deref);
   let class=if produced.is_none(){physical_fallbacks+=1;Some(physical_inputs.class(class_id)?)}else{producer_hits+=1;None};
   let owner_value=if let Some(class)=&class{dmb.string_value(class.path_string_id()).map_err(|e|e.to_string())?}else{None};
   let owner=if let Some(produced)=produced{produced.owner.as_ref()}else{
    let Some(owner)=owner_value.as_ref().and_then(|bytes|std::str::from_utf8(bytes.as_ref()).ok())else{continue};owner
   };

   let parent=if let Some(produced)=produced{Arc::clone(&produced.parent)}else{physical_inputs.parent(class.as_ref().unwrap().parent_class_id() as usize)?};

   let receipt=if let Some(produced)=produced{Some(Arc::clone(&produced.receipt))}else{receipts.map(|frontier|frontier.lock().unwrap_or_else(|e|e.into_inner()).get(dmb,class_id as u32)).transpose()?.flatten()};
   let fields=if let Some(receipt)=&receipt{receipt.fields}else{projections.get(dmb,class.as_ref().unwrap().defining_variable_list_id(),false)?.digest};

   let mut native=[[0;32];2];for slot in 0..2{native[slot]=if let Some(receipt)=&receipt{receipt.native[slot]}else{projections.get(dmb,class.as_ref().unwrap().lists_and_procs[slot],true)?.digest};}
   let authored_root=if let Some(headers)=headers{headers.owners.get(owner).map(|partition|partition.root).unwrap_or([0;32])}else{
    let mut hash=Sha256::new();hash.update(b"owner-authored-source-fallback-v1");
    if let Some(procedures)=authored.get(owner){for procedure in procedures{hash.update((procedure.item.header.len()as u64).to_le_bytes());hash.update(procedure.item.header.as_bytes());hash.update([procedure.verb as u8,has_proc_name_setting(&procedure.item.children)as u8]);}}
    hash.finalize().into()
   };
   // An empty legacy parent-name projection is not a terminal receipt. Only
   // the actual physical sentinel licenses termination; fast ProducerInput
   // supplies the same sentinel flag from its exact retained class row.
   let terminal=produced.map_or_else(||class.as_ref().is_some_and(|row|row.parent_class_id()==0xffff),|input|input.parent_terminal);
   if !parent.is_empty(){topology.insert(owner.to_owned(),(true,Some(std::str::from_utf8(&parent).map_err(|_|"owner parent is not UTF-8")?.to_owned())));}
   else if terminal{topology.insert(owner.to_owned(),(true,None));}
   let key=self.oracle.source_identity(owner,tracked::SourceFacts{physical:true,parent,fields,native,types:types.root(owner),authored:authored_root})?;
   let owner=if let Some(produced)=produced{Arc::clone(&produced.owner)}else{input_owner_bytes+=owner.len()+48;Arc::<str>::from(owner)};
   inputs_owned.push((Some(class_id),owner,key));
  }
  if std::env::var_os("DM_BUILD_TRACE").is_some(){eprintln!("DM_BUILD_TRACE owner input producer roster: immutable_handles={producer_hits} physical_fallbacks={physical_fallbacks} bounded_roster_bytes={}",producer_inputs.as_ref().map_or(0,|rows|rows.capacity()*std::mem::size_of::<Option<Arc<receipts::ProducerInput>>>()));}
  drop(physical_inputs);
  // Pseudo owners such as /world have authored member procedures but no
  // physical class row. Their semantic namespace still needs an owner root.
  let physical:HashSet<_>=inputs_owned.iter().map(|(_,owner,_)|owner.as_ref()).collect();
  let synthetic:BTreeSet<_>=if let Some(headers)=headers{headers.owners.keys().map(String::as_str).filter(|owner|!owner.is_empty()&&!physical.contains(owner)).collect()}else{authored.keys().copied().filter(|owner|!physical.contains(owner)).collect()};
  let synthetic:Vec<_>=synthetic.into_iter().map(Arc::<str>::from).collect();drop(physical);
  for owner in synthetic {let owner=owner.as_ref();
   let authored_root=if let Some(headers)=headers{headers.owners[owner].root}else{
    let mut hash=Sha256::new();hash.update(b"owner-authored-source-fallback-v1");for procedure in &authored[owner]{hash.update((procedure.item.header.len()as u64).to_le_bytes());hash.update(procedure.item.header.as_bytes());hash.update([procedure.verb as u8,has_proc_name_setting(&procedure.item.children)as u8]);}hash.finalize().into()
   };topology.insert(owner.to_owned(),(false,None));let key=self.oracle.source_identity(owner,tracked::SourceFacts{physical:false,parent:Arc::from([]),fields:[0;32],native:[[0;32];2],types:types.root(owner),authored:authored_root})?;input_owner_bytes+=owner.len()+48;inputs_owned.push((None,Arc::<str>::from(owner),key));

  }
  let inputs:Vec<_>=inputs_owned.iter().map(|(class,owner,key)|(*class,owner.as_ref(),Arc::clone(key))).collect();
  let _input_owner_reservation=roster_account.reserve(inputs_owned.capacity()*std::mem::size_of::<(Option<usize>,Arc<str>,Arc<str>)>()+input_owner_bytes+inputs.capacity()*std::mem::size_of::<(Option<usize>,&str,Arc<str>)>());
  // The directory comes from these exact current query inputs, never from the
  // evictable decoded recipe inventory. Bound optional metadata independently.
  let topology_bytes=topology.capacity()*(std::mem::size_of::<(String,(bool,Option<String>))>()+16)+topology.iter().map(|(owner,(_,parent))|owner.capacity()+parent.as_ref().map_or(0,String::capacity)).sum::<usize>();
  let _topology_reservation=roster_account.reserve(topology_bytes);
  let directory_bytes=inputs.iter().map(|(_,owner,_)|owner.len()*2+336+topology.get(*owner).and_then(|(_,parent)|parent.as_ref()).map_or(0,String::capacity)).sum::<usize>();
  {
   let publisher=self.publisher.get_mut().unwrap_or_else(|e|e.into_inner());
   if directory_bytes<=8*1024*1024{
    let mut present=HashSet::new();
    for(_,owner,key)in &inputs{
     if !present.insert(*owner){return Err("duplicate current owner binding roster".into());}
     let root=snapshot::parse_digest(key).ok_or("owner binding input digest malformed")?;
     if self.directory.get(*owner).is_some_and(|entry|entry.root==root&&entry.topology.as_ref()==topology.get(*owner)){continue;}
     self.owner_removals.remove(*owner);self.owner_transitions.insert((*owner).to_owned());
     let bucket=self.directory.get(*owner).map_or_else(||Sha256::digest(owner.as_bytes())[0],|entry|entry.bucket);
     if !self.directory.contains_key(*owner){let mut members=self.directory_buckets.get(&bucket).cloned().unwrap_or_default();members.insert((*owner).to_owned());self.directory_buckets.insert(bucket,members);}
     self.directory.insert((*owner).to_owned(),DirectoryEntry{root,bucket,published:self.directory.get(*owner).filter(|entry|entry.root==root).and_then(|entry|entry.published),topology:topology.get(*owner).cloned(),field_receipt:None});publisher.changed(bucket);
    }
    let removed:Vec<_>=self.directory.keys().filter(|owner|!present.contains(owner.as_str())).cloned().collect();
    for owner in removed{if let Some(entry)=self.directory.remove(&owner){publisher.changed(entry.bucket);let mut members=self.directory_buckets.get(&entry.bucket).cloned().unwrap_or_default();members.remove(&owner);if members.is_empty(){self.directory_buckets.remove(&entry.bucket);}else{self.directory_buckets.insert(entry.bucket,members);}self.owner_transitions.remove(&owner);self.owner_removals.insert(owner);}}
    self.directory_bytes=directory_bytes;
   }else{for entry in self.directory.values(){publisher.changed(entry.bucket);}self.directory.clear();self.directory_buckets.clear();self.directory_bytes=0;}
  }
  let input_seconds=started.elapsed().as_secs_f64();
  // Repeated failed generations must not accumulate an unbounded delta queue.
  // Reset optional tracked/reduction accelerators, never semantic absence.
  if self.owner_transitions.iter().chain(self.owner_removals.iter()).map(|key|key.len()+96).sum::<usize>()>8*1024*1024{
   self.oracle.clear();self.owner_transitions.clear();self.owner_removals.clear();
  }
  if self.store.is_some()&&!self.directory.is_empty(){drop(projections);return self.finish_lazy(dmb,inputs,types,&authored,shared,source_debug,started,input_seconds,headers);}
  let mut next=self.roots.clone();let present:HashSet<_>=inputs.iter().map(|(_,owner,_)|*owner).collect();
  let removed:BTreeSet<_>=self.snapshot.member_types.keys().chain(next.keys()).filter(|owner|!present.contains(owner.as_str())).cloned().collect();for owner in removed{next.remove(&owner);shared.member_types.remove(&owner);shared.member_globals.remove(&owner);shared.known_member_fields.remove(&owner);shared.member_procs.remove(&owner);shared.known_member_procs.remove(&owner);shared.member_proc_return_types.remove(&owner);shared.parent_types.remove(&owner);}
  let mut aliases=HashMap::new();let mut hits=0;let mut misses=0;
  let mut input_iter=inputs.into_iter();
  loop {
   let window:Vec<_>=input_iter.by_ref().take(1024).collect();if window.is_empty(){break;}
  for (class_id,owner,key) in window {

   self.clock=self.clock.wrapping_add(1);
   if let Some(recency)=self.recency.get_mut(owner){*recency=self.clock;}else{self.recency.insert(owner.to_owned(),self.clock);}
   let unchanged=self.snapshot_ready&&self.roots.get(owner).is_some_and(|(old,_)|old==&key);
   let root=if let Some((old,root))=self.roots.get(owner).filter(|(old,_)|old==&key){let _=old;hits+=1;root.clone()}
    else {misses+=1;let root=derive(dmb,class_id,owner,types.values(owner)?,authored.get(owner).map(Vec::as_slice).unwrap_or(&[]),source_debug,&mut projections,headers)?;
     next.insert(owner.to_owned(),(key.clone(),root.clone()));root};
   let has_statics=!root.globals.is_empty();
   if !unchanged {
    shared.member_types.insert(owner.to_owned(),root.types);shared.member_globals.insert(owner.to_owned(),root.globals);
    shared.known_member_fields.insert(owner.to_owned(),root.fields);shared.member_procs.insert(owner.to_owned(),root.procs);
    shared.known_member_procs.insert(owner.to_owned(),root.known_procs);shared.member_proc_return_types.insert(owner.to_owned(),root.returns);
    if let Some(parent)=root.parent{shared.parent_types.insert(owner.to_owned(),parent);}else{shared.parent_types.remove(owner);}
   }
   shared.global_types.extend(root.static_types);
   if has_statics {if let Some(class_id)=class_id{let class=dmb.class(class_id).map_err(|error|error.to_string())?;let fields=projections.get(dmb,class.defining_variable_list_id(),false)?;
    for field in &fields.statics{if field.present&&field.flags&1!=0{if let Ok(name)=std::str::from_utf8(&field.name){let symbol=static_symbol("__dm_class_static_",owner,name);shared.globals.insert(symbol.clone());aliases.insert(symbol,field.id);}}}
   }}
  }
  }
  drop(projections);
  // Optional owner recipes use bounded LRU admission, rather than discarding
  // the complete inventory when one owner pushes it over budget.
  let mut charges:Vec<_>=next.iter().map(|(owner,(key,root))|(self.recency.get(owner).copied().unwrap_or(0),owner.clone(),root_charge(owner,key,root))).collect();
  let mut recipe_bytes=charges.iter().map(|(_,_,bytes)|*bytes).sum::<usize>();
  if recipe_bytes>Self::LIMIT {
   charges.sort_by_key(|(recency,_,_)|*recency);
   for (_,owner,charge) in charges {if recipe_bytes<=Self::LIMIT{break;}next.remove(&owner);self.recency.remove(&owner);recipe_bytes=recipe_bytes.saturating_sub(charge);}
  }
  self.recency.retain(|owner,_|next.contains_key(owner));
  self.roots=next;
  self.snapshot=SharedLowerBindings {member_types:shared.member_types.clone(),member_globals:shared.member_globals.clone(),known_member_fields:shared.known_member_fields.clone(),member_procs:shared.member_procs.clone(),known_member_procs:shared.known_member_procs.clone(),member_proc_return_types:shared.member_proc_return_types.clone(),parent_types:shared.parent_types.clone(),..Default::default()};
  // The aggregate is a shared semantic model, separately bounded from decoded
  // recipe admission. Container allocation identities prevent double charging
  // the same Arc through both recipe rows and the aggregate indexes.
  self.snapshot_ready=true;
  if snapshot_charge(&self.snapshot)>64*1024*1024 {self.snapshot=SharedLowerBindings::default();self.snapshot_ready=false;}
  self.bytes=resident_charge(&self.roots,&self.snapshot)+recency_charge(&self.recency);
  *self.overlap_cache.lock().unwrap_or_else(|error|error.into_inner())=None;
  if std::env::var_os("DM_BUILD_TRACE").is_some(){eprintln!("DM_BUILD_TRACE owner binding roots: reused={hits} derived={misses} retained_bytes={} inputs_seconds={input_seconds:.3} restore_seconds={restore_seconds:.3} total_seconds={:.3}",self.bytes,started.elapsed().as_secs_f64());}
  Ok(aliases)
 }
}
fn owner_variable_name(dmb:&impl AssemblyImage,id:u32)->Result<Option<dm_output::string_snapshot::StringValue>,String> {
 let row=dmb.variable(id as usize).map_err(|error|error.to_string())?;dmb.string_value(row.name).map_err(|e|e.to_string())
}

fn derive(dmb:&impl AssemblyImage,class_id:Option<usize>,owner:&str,types:Option<CompactMap<String,String>>,authored:&[&PendingProc<'_>],source_debug:Option<&crate::source_debug::SourceDebugIndex<'_>>,projections:&mut projection::Build<'_>,headers:Option<&super::invocation_queries::AuthoredHeaders>)->Result<Root,String>{
 let mut root=Root::default();if let Some(types)=types{root.types=types;}
 let declared_types=root.types.clone();
 let mut builtin=LowerBindings::default();seed_builtin_fields(owner,&mut builtin);
 root.fields.extend(builtin.fields);for(name,ty)in builtin.field_types{root.types.entry(name).or_insert(ty);}
 let class=class_id.map(|id|dmb.class(id)).transpose().map_err(|error|error.to_string())?;
 let parent=class.as_ref().map(|class|class.parent_class_id()as usize).filter(|id|*id<dmb.class_count()).map(|id|dmb.class(id).map_err(|e|e.to_string()).and_then(|row|dmb.string_value(row.path_string_id()).map_err(|e|e.to_string()))).transpose()?.flatten();
 root.parent=parent.as_ref().and_then(|bytes|std::str::from_utf8(bytes.as_ref()).ok()).filter(|parent|*parent!=owner).map(str::to_owned);
 if let Some(class)=&class{let fields=projections.get(dmb,class.defining_variable_list_id(),false)?;for field in &fields.fields{if !field.present{continue;}if let Ok(name)=std::str::from_utf8(&field.name){root.fields.insert(name.to_owned());if field.flags&1!=0{let symbol=static_symbol("__dm_class_static_",owner,name);root.globals.insert(name.to_owned(),symbol.clone());if let Some(ty)=declared_types.get(name){root.static_types.insert(symbol,ty.clone());}}}}
 for slot in 0..2{let native=projections.get(dmb,class.lists_and_procs[slot],true)?;for procedure in &native.native{if !procedure.path_present{continue;}if let Ok(path)=std::str::from_utf8(&procedure.path){if let Some(name)=path.rsplit('/').next(){root.known_procs.insert(name.to_owned());if !procedure.display_present||procedure.display!=name.replace('_'," ").as_bytes(){root.procs.insert(name.to_owned(),path.to_owned());}}}}}
 }
 if let Some(headers)=headers{
  if let Some(partition)=headers.owners.get(owner){for ordinal in &partition.ordinals {
   let header=headers.header(*ordinal)?;
   let name=header.path.rsplit('/').next().unwrap_or("").to_owned();root.known_procs.insert(name.clone());
   if let Some(Some(ty))=&header.return_annotation{root.returns.insert(name.clone(),ty.clone());}
   if header.has_name_setting{root.procs.insert(name,header.path.clone());}
  }}
 }else{
 for procedure in authored {let path=InvocationFragments::declaration_path(procedure.item,owner,procedure.verb)?;let name=path.rsplit('/').next().unwrap_or("").to_owned();root.known_procs.insert(name.clone());if let Some(Some(ty))=declared_proc_return_type(&procedure.item.header).map_err(|reason|source_error(source_debug,procedure.span().start,&procedure.item.header,&reason))?{root.returns.insert(name.clone(),ty);}if has_proc_name_setting(&procedure.item.children){root.procs.insert(name,path);}}
 }
 Ok(root)
}

fn map_charge(rows:&CompactMap<String,String>)->usize {
 rows.storage_bytes()+rows.iter().map(|(key,value)|key.capacity()+value.capacity()).sum::<usize>()
}
fn set_charge(rows:&CompactSet<String>)->usize {
 rows.storage_bytes()+rows.iter().map(String::capacity).sum::<usize>()
}
fn root_charge(owner:&str,key:&str,root:&Root)->usize {
 owner.len()+key.len()+256
 +[&root.types,&root.globals,&root.procs,&root.returns,&root.static_types].iter().map(|rows|map_charge(rows)).sum::<usize>()
 +[&root.fields,&root.known_procs].iter().map(|rows|set_charge(rows)).sum::<usize>()
 +root.parent.as_ref().map_or(0,String::capacity)
}
fn snapshot_charge(snapshot:&SharedLowerBindings)->usize {
 let mut seen=HashSet::new();aggregate_charge(snapshot,&mut seen)
}
fn aggregate_charge(snapshot:&SharedLowerBindings,seen:&mut HashSet<usize>)->usize {
 let mut bytes=std::mem::size_of::<SharedLowerBindings>();
 for map in [&snapshot.member_types,&snapshot.member_globals,&snapshot.member_procs,&snapshot.member_proc_return_types] {
  for (owner,rows) in map {bytes+=owner.capacity()+96;if seen.insert(rows.allocation_id()){bytes+=map_charge(rows);}}
 }
 for map in [&snapshot.known_member_fields,&snapshot.known_member_procs] {
  for (owner,rows) in map {bytes+=owner.capacity()+96;if seen.insert(rows.allocation_id()){bytes+=set_charge(rows);}}
 }
 bytes+snapshot.parent_types.iter().map(|(key,value)|key.capacity()+value.capacity()+96).sum::<usize>()
}
fn resident_charge(roots:&im::OrdMap<String,(Arc<str>,Root)>,snapshot:&SharedLowerBindings)->usize {
 let mut seen=HashSet::new();let mut bytes=aggregate_charge(snapshot,&mut seen);
 for (owner,(key,root)) in roots {
  bytes+=owner.capacity()+key.len()+256+root.parent.as_ref().map_or(0,String::capacity);
  for rows in [&root.types,&root.globals,&root.procs,&root.returns,&root.static_types] {if seen.insert(rows.allocation_id()){bytes+=map_charge(rows);}}
  for rows in [&root.fields,&root.known_procs] {if seen.insert(rows.allocation_id()){bytes+=set_charge(rows);}}
 }
 bytes
}

fn recency_charge(recency:&HashMap<String,u64>)->usize {
 recency.capacity()*(std::mem::size_of::<(String,u64)>()+16)+recency.keys().map(String::capacity).sum::<usize>()
}
fn resident_charge_excluding(roots:&im::OrdMap<String,(Arc<str>,Root)>,snapshot:&SharedLowerBindings,other:Option<&SharedLowerBindings>)->usize {
 let mut census=AllocationCensus::default();
 if let Some(other)=other {
  for map in [&other.member_types,&other.member_globals,&other.member_procs,&other.member_proc_return_types] {for (_,rows) in map {census.observe(rows.allocation_id());}}
  for map in [&other.known_member_fields,&other.known_member_procs] {for (_,rows) in map {census.observe(rows.allocation_id());}}
 }
 let mut bytes=std::mem::size_of::<SharedLowerBindings>();
 for (index,map) in [&snapshot.member_types,&snapshot.member_globals,&snapshot.member_procs,&snapshot.member_proc_return_types].into_iter().enumerate() {
  let shared_root=other.is_some_and(|other|map.ptr_eq([&other.member_types,&other.member_globals,&other.member_procs,&other.member_proc_return_types][index]));
  for (owner,rows) in map {if !shared_root{bytes+=owner.capacity()+96;}bytes+=census.claim(rows.allocation_id(),map_charge(rows));}
 }
 for (index,map) in [&snapshot.known_member_fields,&snapshot.known_member_procs].into_iter().enumerate() {
  let shared_root=other.is_some_and(|other|map.ptr_eq([&other.known_member_fields,&other.known_member_procs][index]));
  for (owner,rows) in map {if !shared_root{bytes+=owner.capacity()+96;}bytes+=census.claim(rows.allocation_id(),set_charge(rows));}
 }
 if !other.is_some_and(|other|snapshot.parent_types.ptr_eq(&other.parent_types)) {bytes+=snapshot.parent_types.iter().map(|(key,value)|key.capacity()+value.capacity()+96).sum::<usize>();}
 for (owner,(key,root)) in roots {
  bytes+=owner.capacity()+key.len()+256+root.parent.as_ref().map_or(0,String::capacity);
  for rows in [&root.types,&root.globals,&root.procs,&root.returns,&root.static_types] {bytes+=census.claim(rows.allocation_id(),map_charge(rows));}
  for rows in [&root.fields,&root.known_procs] {bytes+=census.claim(rows.allocation_id(),set_charge(rows));}
 }
 bytes
}

// Physical publication receipts are separate from symbolic owner query identities.
// A restored legacy byte representation stays protected unless it is precisely
// the current finite Root encoding; unknown trailing fields are never a leaf proof.
fn canonical_leaf_digest(root:&Root,bytes:&[u8])->Option<[u8;32]>{
 rmp_serde::to_vec_named(root).ok().filter(|canonical|canonical.as_slice()==bytes).map(|_|Sha256::digest(bytes).into())
}
fn record_leaf(directory:&mut im::OrdMap<String,DirectoryEntry>,owner:&str,key:&str,digest:Option<[u8;32]>)->Result<(),String>{
 if let Some(digest)=digest{if let Some(entry)=directory.get_mut(owner){
  if snapshot::parse_digest(key)!=Some(entry.root){return Err("owner leaf receipt/current query mismatch".into());}
  entry.published=Some(digest);
 }}Ok(())
}
fn publish_leaves(store:&Store,directory:&mut im::OrdMap<String,DirectoryEntry>,writes:&mut Vec<Change>,receipts:&mut Vec<(String,String,[u8;32])>)->Result<(),String>{
 match store.commit(&[],writes,None).map_err(|error|format!("owner root publication: {error}"))?{
  dm_store::Commit::Applied=>{},dm_store::Commit::Conflict=>return Err("owner root publication conflict".into()),
 }
 for(owner,key,digest)in receipts.drain(..){record_leaf(directory,&owner,&key,Some(digest))?;}
 writes.clear();Ok(())
}
