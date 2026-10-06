//! Physical composition adapter. The graph and StringPlan range proof remain
//! semantic authority. Capturable contiguous regions have persistent ordered
//! directories; unsupported helper gaps continue through ordinary composition.
use dm_output::{composition_directory::{CompositionDirectory,CompositionRoot,CompositionInput,ObjectLocator,CompositionRoster,RosterEdits,CompositionSequence},object_directory::{AllocationCounts,AllocationMask,LinkedObject,ObjectPages,ObjectRange,ObjectWitness},wire_image::{PhysicalRangeCursor,PreparedPhysicalRange,WireImageBuilder}};
use serde::{Deserialize,Serialize};
use sha2::{Digest,Sha256};
use std::{collections::{HashMap,HashSet},sync::Arc};
use dm_output::retained_memory::{RetainedMemoryLedger,RetainedRegistration,RetainedRegistry};
const RETAINED_LIMIT:usize=64*1024*1024;
const BLOCK_LIMIT:usize=4096;
const CHECKPOINT_LIMIT:usize=1024*1024;
const PROJECTION_INPUT_MANIFEST:&str="projection-input-v3";
struct Region {start:usize,end:usize,root:CompositionRoot,source:CompositionRoster,lookup:dm_output::composition_directory::RosterLookup,edits:Option<RosterEdits>}
struct CurrentImmutable {row:Arc<ObjectLocator>,_reservation:dm_output::retained_memory::AllocationReservation}
impl std::ops::Deref for CurrentImmutable{type Target=ObjectLocator;fn deref(&self)->&Self::Target{self.row.as_ref()}}
enum CurrentObject{Mutable(LinkedObject),Immutable(CurrentImmutable)}
impl CurrentObject{
 fn key(&self)->&str{match self{Self::Mutable(row)=>&row.key,Self::Immutable(row)=>&row.key}}
 fn semantic(&self)->&str{match self{Self::Mutable(row)=>&row.witness.semantic_identity,Self::Immutable(row)=>&row.semantic_identity}}
 fn recipe(&self)->&str{match self{Self::Mutable(row)=>&row.witness.recipe_identity,Self::Immutable(row)=>&row.recipe_identity}}
 fn start(&self)->&AllocationCounts{match self{Self::Mutable(row)=>&row.witness.start,Self::Immutable(row)=>&row.start}}
 fn end(&self)->&AllocationCounts{match self{Self::Mutable(row)=>&row.end,Self::Immutable(row)=>&row.end}}
 fn pages(&self)->&ObjectPages{match self{Self::Mutable(row)=>&row.pages,Self::Immutable(row)=>&row.pages}}
 fn mutable(&mut self)->Option<&mut LinkedObject>{match self{Self::Mutable(row)=>Some(row),Self::Immutable(_)=>None}}
 fn object(&self)->Option<&LinkedObject>{match self{Self::Mutable(row)=>Some(row),Self::Immutable(_)=>None}}
 fn charge_retained(&self,ledger:&mut RetainedMemoryLedger){match self{Self::Mutable(row)=>row.charge_retained(ledger),Self::Immutable(row)=>row._reservation.account().charge(ledger)}}
}
struct Checkpoint{store:dm_store::Store,records:dm_store::PackedRecords,publisher:dm_store::ScopedRootPublisher,pin:Option<dm_store::RootPin>}
impl Checkpoint{
 fn new(store:dm_store::Store,scope:&str)->std::io::Result<Self>{Self::with_alias(store,scope,"ordered-output-current-v1")}
 fn with_alias(store:dm_store::Store,scope:&str,alias:&str)->std::io::Result<Self>{Ok(Self{records:dm_store::PackedRecords::new(store.clone(),format!("ordered-output-checkpoint-nodes-v1-{}",env!("DM_EMISSION_FINGERPRINT")))?,publisher:dm_store::ScopedRootPublisher::new(store.clone(),alias,scope)?,store,pin:None})}
 fn retained_bytes(&self)->usize{std::mem::size_of::<Self>()+self.records.retained_index_bytes()+self.publisher.retained_bytes()+self.pin.as_ref().map_or(0,dm_store::RootPin::retained_bytes)}
 fn restore(&mut self)->std::io::Result<Option<Vec<u8>>>{
  let Some(pin)=self.publisher.pin_current(None)?else{return Ok(None)};
  let name=&pin.root().name;
  if self.records.locator_key(name)!=*pin.root(){return Err(std::io::Error::new(std::io::ErrorKind::Unsupported,"checkpoint root namespace mismatch"));}
  let bytes=self.records.read_many(std::slice::from_ref(name),CHECKPOINT_LIMIT,CHECKPOINT_LIMIT,None)?.pop().flatten().ok_or_else(||std::io::Error::new(std::io::ErrorKind::NotFound,"pinned checkpoint forest missing"))?;
  if name!=&format!("forest:{:x}",Sha256::digest(&bytes)){return Err(std::io::Error::new(std::io::ErrorKind::InvalidData,"checkpoint forest identity mismatch"));}
  self.pin=Some(pin);Ok(Some(bytes))
 }
 fn publish(&mut self,bytes:Vec<u8>,children:Vec<dm_store::Key>)->std::io::Result<()>{
  if children.len()>BLOCK_LIMIT{return Err(std::io::Error::other("checkpoint region dependencies exceed bound"));}
  let stage=self.store.begin_producer_stage(None)?;
  let mut records=Vec::new();let mut edges=std::collections::BTreeMap::new();let mut roots=Vec::new();
  for group in children.chunks(512){let payload=rmp_serde::to_vec(group).map_err(std::io::Error::other)?;let name=format!("fanout:{:x}",Sha256::digest(&payload));let key=self.records.locator_key(&name);edges.insert(key.clone(),group.to_vec());roots.push(key);records.push((name,payload));}
  let name=format!("forest:{:x}",Sha256::digest(&bytes));let key=self.records.locator_key(&name);edges.insert(key.clone(),roots);records.push((name,bytes));
  if self.records.write_many_owned(&records,&edges,&stage,None)?!=dm_store::Commit::Applied{return Err(std::io::Error::other("checkpoint immutable publication conflicted"));}
  let observed=self.store.read_many_bounded(&[key],36,36+32,None)?;
  let root=observed.witnesses.first().ok_or_else(||std::io::Error::other("checkpoint root witness missing"))?;
  self.pin=Some(self.publisher.publish(root,None)?);
  stage.mark_complete_packed_members(None)?;Ok(())
 }
}
#[derive(Clone,Copy)]
enum PreparationKind{Physical=0,Transition=1,Sidecar=2}
#[derive(Default,Clone,Copy,Debug)]
struct SelectionStats {coarse_probe_hit:usize,coarse_probe_miss:usize,coarse_hit:usize,coarse_license_miss:usize,coarse_physical_miss:usize,coarse_preparation_miss:usize,coarse_sidecar_miss:usize,coarse_string_miss:usize,coarse_effect_miss:usize,coarse_preflight_miss:usize,row_hit:usize,row_not_live:usize,row_absent:usize,prepared_hit:usize,prepared_not_live:usize,prepared_absent:usize,prepared_over_budget:usize,witness_demands:usize}
#[derive(Serialize,Deserialize)]
struct RegionLocator {start:usize,end:usize,identity:dm_store::Digest256}
#[derive(Serialize,Deserialize)]
struct ForestCheckpoint {version:u8,#[serde(deserialize_with="decode_regions")] regions:Vec<RegionLocator>}
fn decode_regions<'de,D:serde::Deserializer<'de>>(d:D)->Result<Vec<RegionLocator>,D::Error>{
 struct Regions;impl<'de> serde::de::Visitor<'de> for Regions{type Value=Vec<RegionLocator>;
  fn expecting(&self,f:&mut std::fmt::Formatter)->std::fmt::Result{write!(f,"bounded ordered composition regions")}
  fn visit_seq<A:serde::de::SeqAccess<'de>>(self,mut seq:A)->Result<Self::Value,A::Error>{let mut rows=Vec::with_capacity(seq.size_hint().unwrap_or(0).min(BLOCK_LIMIT));while let Some(row)=seq.next_element()?{if rows.len()==BLOCK_LIMIT{return Err(serde::de::Error::custom("composition region count exceeds bound"));}rows.push(row);}Ok(rows)}
 }d.deserialize_seq(Regions)
}
#[derive(Default)]
pub(super) struct OutputComposition {
 directory:Option<CompositionDirectory>,regions:Vec<Region>,prefix_regions:Vec<Region>,prefix_checkpoint:Option<Checkpoint>,prefix_authored:Vec<(RegionLocator,CompositionRoot)>,prefix_extent:usize,prefix_declines:u8,prefix_restore_error:Option<ProducerError>,prefix_lease:Option<dm_output::retained_memory::AllocationReservation>,current_sequence:Option<CompositionSequence>,checkpoint:Option<Checkpoint>,
 current:Vec<CurrentObject>,mutable_ordinals:std::collections::BTreeSet<usize>,current_immutable_account:Arc<dm_output::retained_memory::AllocationAccount>,finalized:Vec<bool>,finalized_count:usize,source_shared_locators:usize,region_starts:std::collections::BTreeSet<usize>,current_receipts:Vec<Option<ObjectLocator>>,ready:Vec<usize>,producer_error:Option<ProducerError>,certified_locator:Option<ObjectLocator>,
 current_by_proof:HashMap<String,Vec<usize>>,current_proof_payload_bytes:usize,
 parent_code_store:Option<std::sync::Weak<dm_output::wire_image::CodeObjectStore>>,
 protected_preparations:HashSet<String>,
 prepared:HashMap<String,(Arc<PreparedPhysicalRange>,Arc<super::procedure_fragments::ProcedureRange>)>,retained:usize,
 string_transitions:HashMap<String,super::StringTransition>,
 sidecars:HashMap<String,Arc<[super::PhysicalEmittedProc]>>,
 preparation_registry:RetainedRegistry,preparation_registrations:[HashMap<String,RetainedRegistration>;3],registration_metadata:usize,
 coarse_records:HashMap<[u8;32],Arc<super::output_coarse::Record>>,coarse_pending:Option<super::output_coarse::Pending>,
 aggregate_children:Vec<([u8;32],String)>,aggregate_provenance:Vec<(usize,String)>,aggregate_context:Option<crate::project_graph::BindingContextProof>,aggregate_end:Option<PhysicalRangeCursor>,
 selection:std::sync::Mutex<SelectionStats>,replay_start:dm_output::wire_image::PreparedReplayStats,
 pub reused:usize,pub admitted:usize,pub rejected:usize,
}
pub(super) fn counts(cursor:PhysicalRangeCursor)->Option<AllocationCounts>{Some(AllocationCounts{strings:cursor.strings.try_into().ok()?,variables:cursor.variables.try_into().ok()?,lists:cursor.lists.try_into().ok()?,procedures:cursor.procs.try_into().ok()?,references:cursor.references.try_into().ok()?,instances:cursor.instances.try_into().ok()?})}
#[derive(Clone)]
struct ProducerError {message:String,kind:std::io::ErrorKind,required:bool}
impl From<String> for ProducerError {fn from(message:String)->Self{Self{message,kind:std::io::ErrorKind::Other,required:false}}}
impl From<&str> for ProducerError {fn from(message:&str)->Self{message.to_owned().into()}}
impl From<std::io::Error> for ProducerError {fn from(error:std::io::Error)->Self{Self{required:dm_output::source_error::is_required_source_error(&error),kind:error.kind(),message:error.to_string()}}}
impl ProducerError {fn as_io(&self)->std::io::Error{let error=std::io::Error::new(self.kind,self.message.clone());if self.required{dm_output::source_error::required(error)}else{error}}}
impl OutputComposition {
 fn install_immutable(&mut self,index:usize,row:Arc<ObjectLocator>){
  // Only actual completed receipts reach this conversion. The immutable Arc
  // keeps every charged byte alive; the lease follows its current wrapper.
  let mut ledger=RetainedMemoryLedger::new();row.charge_retained(&mut ledger);
  let reservation=self.current_immutable_account.reserve(ledger.bytes().saturating_add(std::mem::size_of::<ObjectLocator>()+32));
  self.current[index]=CurrentObject::Immutable(CurrentImmutable{row,_reservation:reservation});
  self.mutable_ordinals.remove(&index);
 }
 fn attach_manifest(&mut self,index:usize,kind:&str,name:&str){
  if self.ready.contains(&index){self.producer_error=Some("output marker mutation after completed producer boundary".into());return;}
  let Some(object)=self.current[index].mutable()else{self.producer_error=Some("output marker mutation after producer finalization".into());return;};
  if object.pages.typed_manifests.iter().filter(|(old,_)|old==kind).count()==1&&object.pages.typed_manifests.iter().any(|(old,value)|old==kind&&value==name){return;}
  self.current_receipts[index]=None;object.pages.typed_manifests.retain(|(old,_)|old!=kind);object.pages.typed_manifests.push((kind.into(),name.into()));object.pages.typed_manifests.sort_unstable();
 }
 fn begin_sequence(&mut self){
  self.current_sequence=None;
  if let Some(directory)=&self.directory{
   let sources:Vec<_>=self.regions.iter().map(|region|region.source.clone()).collect();
   match directory.begin_sequence(&sources){Ok(sequence)=>self.current_sequence=sequence,Err(error)=>self.producer_error=Some(error.into())}
  }
 }
 fn finalized_receipt(&mut self,index:usize)->Result<(),String>{
  let CurrentObject::Immutable(row)=&self.current[index]else{return Err("composition finalized receipt missing".into());};
  if self.finalized.get(index)!=Some(&false){return Err("composition finalized ordinal twice or outside producer extent".into());}
  let mut shared=None;
  let sequence_supported=if let Some(sequence)=&mut self.current_sequence{shared=sequence.set(index,row).map_err(|error|error.to_string())?;sequence.is_supported()}else{true};
  if !sequence_supported{self.current_sequence=None;}
  let slot=self.regions.partition_point(|region|region.end<=index);
  if let Some(region)=self.regions.get_mut(slot).filter(|region|region.start<=index){if let Some(edits)=&mut region.edits{let prior=edits.set(index-region.start,row).map_err(|error|error.to_string())?;if shared.is_none(){shared=prior;}}}
  // Both neighboring boundaries derive only from actual finalized receipts.
  // Out-of-order completion resolves each boundary once its second row arrives.
  if index==0{self.region_starts.insert(0);}
  else if self.finalized[index-1]&&self.current[index-1].end()!=&row.start{self.region_starts.insert(index);}
  if self.finalized.get(index+1)==Some(&true)&&&row.end!=self.current[index+1].start(){self.region_starts.insert(index+1);}
  self.finalized[index]=true;self.finalized_count+=1;
  if let Some(source)=shared{self.source_shared_locators+=1;self.install_immutable(index,source);}
  Ok(())
 }
 fn flush_ready(&mut self)->std::io::Result<()>{
  if self.ready.is_empty(){return Ok(());}
  let directory=self.directory.as_ref().ok_or_else(||std::io::Error::other("completed output producer is unbound"))?;
  let objects=self.ready.iter().map(|index|self.current[*index].object().ok_or("completed output producer row missing")).collect::<Result<Vec<_>,_>>().map_err(std::io::Error::other)?;
  let receipts=directory.complete_objects(&objects)?;drop(objects);
  if receipts.len()!=self.ready.len(){return Err(std::io::Error::other("output producer window extent mismatch"));}
  if std::env::var_os("DM_BUILD_TRACE").is_some(){eprintln!("DM_BUILD_TRACE completed output producer window: objects={} full_witness_retained_after_handoff=false",self.ready.len());}
  let completed:Vec<_>=self.ready.drain(..).zip(receipts).collect();
  for(index,row)in completed{self.install_immutable(index,Arc::new(row));self.current_receipts[index]=None;self.finalized_receipt(index).map_err(std::io::Error::other)?;}
  Ok(())
 }
 /// Called only after every row, observed witness and marker producer effect.
 /// The finalization window is actual retained memory, independent of optional
 /// cache admission; full witness rows are dropped after the owned leaf handoff.
 pub fn finalize_object(&mut self,proof:&str)->Result<(),String>{
  if let Some(error)=&self.producer_error{return Err(error.message.clone());}
  let Some(index)=self.current_by_proof.get(proof).and_then(|indices|indices.last()).copied()else{return Ok(());};
  if self.current[index].object().is_none(){return Ok(());}
  if self.certified_locator.as_ref().is_some_and(|row|row.pages.physical_manifest==proof){let receipt=self.certified_locator.take().unwrap();let row=&self.current[index];
   if row.key()!=receipt.key||row.semantic()!=receipt.semantic_identity||row.recipe()!=receipt.recipe_identity||row.start()!=&receipt.start||row.end()!=&receipt.end||row.pages()!=&receipt.pages{return Err("certified output locator changed before producer finalization".into());}
   self.install_immutable(index,Arc::new(receipt));self.current_receipts[index]=None;self.finalized_receipt(index)?;return Ok(());
  }
  if let Some(receipt)=self.current_receipts[index].take(){self.install_immutable(index,Arc::new(receipt));self.finalized_receipt(index)?;return Ok(());}
  if self.ready.contains(&index){return Ok(());}
  let mut ledger=RetainedMemoryLedger::new();self.current[index].charge_retained(&mut ledger);let added=ledger.bytes()+std::mem::size_of::<CurrentObject>();
  if added>8*1024*1024{return Err("single output witness exceeds producer memory window".into());}
  let mut ledger=RetainedMemoryLedger::new();for old in &self.ready{self.current[*old].charge_retained(&mut ledger);ledger.add_owned(std::mem::size_of::<CurrentObject>());}
  if ledger.bytes().saturating_add(added)>8*1024*1024||self.ready.last().is_some_and(|last|self.current[*last].end()!=self.current[index].start()){self.flush_ready().map_err(|error|error.to_string())?;}
  self.ready.push(index);if self.ready.len()==32{self.flush_ready().map_err(|error|error.to_string())?;}Ok(())
 }
 fn registration_bytes(&self)->usize {
  self.registration_metadata+self.preparation_registry.metadata_bytes()
   +self.preparation_registrations.iter().map(|rows|rows.capacity()*(std::mem::size_of::<(String,RetainedRegistration)>()+16)).sum::<usize>()
 }
 fn unregister_preparation(&mut self,kind:PreparationKind,proof:&str){
  // Remove while its immutable payload is still owned by the corresponding
  // map: a raw allocation address is never left registered after its release.
  if let Some((key,registration))=self.preparation_registrations[kind as usize].remove_entry(proof){
   self.preparation_registry.remove(&registration);
   self.registration_metadata=self.registration_metadata.checked_sub(key.capacity()+registration.metadata_bytes()).expect("preparation registration metadata mismatch");
  }
 }
 fn register_preparation(&mut self,kind:PreparationKind,proof:&str){
  self.unregister_preparation(kind,proof);let mut ledger=RetainedMemoryLedger::new();
  match kind {
   PreparationKind::Physical=>{let Some((key,(prepared,row)))=self.prepared.get_key_value(proof)else{return;};ledger.add_owned(key.capacity());prepared.charge_retained(&mut ledger);ledger.add_shared(Arc::as_ptr(row),std::mem::size_of::<super::procedure_fragments::ProcedureRange>()+32+row.emitted.capacity()*std::mem::size_of::<usize>()+row.proof.capacity());},
   PreparationKind::Transition=>{let Some((key,transition))=self.string_transitions.get_key_value(proof)else{return;};ledger.add_owned(key.capacity());transition.charge_retained(&mut ledger,&mut HashSet::new());},
   PreparationKind::Sidecar=>{let Some((key,rows))=self.sidecars.get_key_value(proof)else{return;};ledger.add_owned(key.capacity());ledger.add_shared(Arc::as_ptr(rows),32+rows.len()*std::mem::size_of::<super::PhysicalEmittedProc>()+rows.iter().map(|row|row.path.capacity()).sum::<usize>());},
  }
  let key=proof.to_owned();let registration=ledger.into_registration();
  self.registration_metadata=self.registration_metadata.checked_add(key.capacity()+registration.metadata_bytes()).expect("preparation registration metadata overflow");
  self.preparation_registry.add(&registration);self.preparation_registrations[kind as usize].insert(key,registration);
 }
 fn remove_component(&mut self,kind:PreparationKind,proof:&str){
  self.unregister_preparation(kind,proof);
  match kind {PreparationKind::Physical=>{self.prepared.remove(proof);},PreparationKind::Transition=>{self.string_transitions.remove(proof);},PreparationKind::Sidecar=>{self.sidecars.remove(proof);}}
 }
 fn remove_preparation(&mut self,proof:&str){
  self.remove_component(PreparationKind::Transition,proof);self.remove_component(PreparationKind::Sidecar,proof);self.remove_component(PreparationKind::Physical,proof);self.protected_preparations.remove(proof);
 }
 fn clear_component(&mut self,kind:PreparationKind){
  for (key,registration) in self.preparation_registrations[kind as usize].drain(){self.preparation_registry.remove(&registration);self.registration_metadata=self.registration_metadata.checked_sub(key.capacity()+registration.metadata_bytes()).expect("preparation registration metadata mismatch");}
  self.preparation_registrations[kind as usize].shrink_to_fit();
  match kind {PreparationKind::Physical=>{self.prepared.clear();self.prepared.shrink_to_fit();},PreparationKind::Transition=>{self.string_transitions.clear();self.string_transitions.shrink_to_fit();},PreparationKind::Sidecar=>{self.sidecars.clear();self.sidecars.shrink_to_fit();}}
 }
 fn object_index_bytes(&self)->usize{
  self.current_by_proof.capacity().saturating_mul(std::mem::size_of::<(String,Vec<usize>)>()+16).saturating_add(self.current_proof_payload_bytes)
 }
 fn index_current_proof(&mut self,proof:&str,ordinal:usize){
  let bucket=match self.current_by_proof.entry(proof.to_owned()){
   std::collections::hash_map::Entry::Occupied(entry)=>entry.into_mut(),
   std::collections::hash_map::Entry::Vacant(entry)=>{
    self.current_proof_payload_bytes=self.current_proof_payload_bytes.saturating_add(entry.key().capacity());entry.insert(Vec::new())
   }
  };
  let before=bucket.capacity();bucket.push(ordinal);
  self.current_proof_payload_bytes=self.current_proof_payload_bytes.saturating_add(bucket.capacity().saturating_sub(before).saturating_mul(std::mem::size_of::<usize>()));
 }
 fn previous_key<'s,'q>(&'s self,key:&'q str)->impl Iterator<Item=&'s ObjectLocator>+'q where 's:'q{self.regions.iter().chain(&self.prefix_regions).flat_map(move|region|region.lookup.by_key(key))}
 fn previous_proof<'s,'q>(&'s self,proof:&'q str)->impl Iterator<Item=&'s ObjectLocator>+'q where 's:'q{self.regions.iter().chain(&self.prefix_regions).flat_map(move|region|region.lookup.by_proof(proof))}
 fn proof_is_live(&self,proof:&str)->bool{self.previous_proof(proof).any(ObjectLocator::valid_ranges)}
 // Trace-only count is current object count, not a unique proof inventory.
 fn committed_objects(&self)->usize{self.regions.iter().map(|region|region.source.rows().len()).sum()}
 pub fn bind(&mut self,store:Option<(dm_store::Store,String)>){
  self.clear_component(PreparationKind::Transition);self.clear_component(PreparationKind::Sidecar);self.clear_component(PreparationKind::Physical);
  *self=Self::default();let Some((store,name))=store else{return;};let directory=CompositionDirectory::new(store.clone());
  let mut checkpoint=match Checkpoint::new(store.clone(),&name){Ok(checkpoint)=>checkpoint,Err(error)=>{eprintln!("DM_STORE ordered checkpoint binding unavailable: {error}");self.directory=Some(directory);return;}};
  let current=match checkpoint.restore(){Ok(bytes)=>bytes,Err(error)=>{eprintln!("DM_STORE ordered checkpoint restore missed: {error}");None}};
  let restored=(||->Option<Vec<Region>>{
   let bytes=current?;
   let forest:ForestCheckpoint=rmp_serde::from_slice(&bytes).ok()?;if forest.version!=1{return None;}
   let mut regions=Vec::new();let mut extent=0usize;let mut index_remaining=16*1024*1024usize;
   for locator in forest.regions{if locator.start!=extent||locator.end<=locator.start||locator.end>BLOCK_LIMIT{return None;}
    let root=directory.restore(locator.identity).ok()?;if root.len()!=locator.end-locator.start{return None;}
    let source=directory.read_source_roster(&root).ok()?;if source.rows().len()!=locator.end-locator.start{return None;}extent=locator.end;
    let lookup=source.lookup(index_remaining).ok()?;index_remaining=index_remaining.saturating_sub(lookup.index_bytes());
    let root=source.root().clone();regions.push(Region{start:locator.start,end:locator.end,root,lookup,source,edits:None});
   }Some(regions)
  })();
  if let Some(regions)=restored{if std::env::var_os("DM_BUILD_TRACE").is_some(){let objects:usize=regions.iter().map(|region|region.source.rows().len()).sum();eprintln!("DM_BUILD_TRACE composition roster restored: objects={objects} addressed_witness_decode=false");}self.regions=regions;}
  // Prefix authority is distinct from the complete forest and is searched last.
  match Checkpoint::with_alias(store.clone(),&name,"ordered-output-prefix-current-v1"){
   Ok(mut prefix)=>{
    let restored=(||->std::io::Result<Vec<Region>>{
     let Some(bytes)=prefix.restore()?else{return Ok(Vec::new());};
     let account=Arc::new(dm_output::retained_memory::AllocationAccount::default());
     let lease=account.try_reserve(BLOCK_LIMIT*std::mem::size_of::<Region>()*2+4096,8*1024*1024).ok_or_else(||std::io::Error::new(std::io::ErrorKind::Unsupported,"partial output forest metadata admission"))?;
     let forest:ForestCheckpoint=rmp_serde::from_slice(&bytes).map_err(std::io::Error::other)?;
     if forest.version!=2{return Err(std::io::Error::other("partial output forest schema"));}
     let mut rows=Vec::new();let mut extent=0;let mut remaining=16*1024*1024;
     for locator in forest.regions{
      if locator.start!=extent||locator.end<=extent||locator.end>BLOCK_LIMIT{return Err(std::io::Error::other("partial output forest extent"));}
      let root=directory.restore(locator.identity)?;if root.len()!=locator.end-locator.start{return Err(std::io::Error::other("partial output forest root extent"));}
      let source=directory.read_source_roster(&root)?;if source.rows().len()!=locator.end-locator.start{return Err(std::io::Error::other("partial output forest roster extent"));}
      let lookup=source.lookup(remaining)?;remaining=remaining.saturating_sub(lookup.index_bytes());extent=locator.end;
      rows.push(Region{start:locator.start,end:locator.end,root:source.root().clone(),source,lookup,edits:None});
     }
     self.prefix_lease=Some(lease);Ok(rows)
    })();
    match restored{Ok(rows)=>self.prefix_regions=rows,Err(error)if matches!(error.kind(),std::io::ErrorKind::Unsupported|std::io::ErrorKind::WouldBlock)&&!dm_output::source_error::is_required_source_error(&error)=>eprintln!("DM_STORE partial output forest admission declined: {error}"),Err(error)=>self.prefix_restore_error=Some(dm_output::source_error::required(error).into())}
    self.prefix_checkpoint=Some(prefix);
   },Err(error)=>eprintln!("DM_STORE partial output forest binding unavailable: {error}")
  }
  self.directory=Some(directory);self.checkpoint=Some(checkpoint);
 }
 /// Only this exact arena is owned/accounted by the parent session. A weak
 /// reference cannot itself prolong parent ownership or exempt foreign stores.
 pub fn set_parent_code_store(&mut self,store:Option<Arc<dm_output::wire_image::CodeObjectStore>>) {self.parent_code_store=store.as_ref().map(Arc::downgrade);self.enforce_retention();}
 /// Cold capture records bounded unlicensed aggregation intent in the same
 /// graph query system; sealing leaf page proofs decides whether it becomes live.
 pub fn record_aggregate_child(&mut self,graph:&mut crate::ProjectProcedureGraph,context:&crate::project_graph::BindingContextProof,key:[u8;32],semantic:&str,count:usize,debug:&str,start:PhysicalRangeCursor,end:PhysicalRangeCursor){
  if self.aggregate_context.as_ref().is_some_and(|old|old!=context)||self.aggregate_end.is_some_and(|old|old!=start){self.finish_aggregate_children(graph);}
  if self.aggregate_context.is_none(){self.aggregate_context=Some(context.clone());}
  self.aggregate_children.push((key,semantic.into()));self.aggregate_provenance.push((count,debug.into()));self.aggregate_end=Some(end);
  if self.aggregate_children.len()==64{self.finish_aggregate_children(graph);}
 }
 pub fn finish_aggregate_children(&mut self,graph:&mut crate::ProjectProcedureGraph){
  if let Some(context)=&self.aggregate_context{if let Some((key,root))=super::range_recipe::aggregate_inputs(graph,context,&self.aggregate_children,&self.aggregate_provenance){
   if !graph.retain_aggregate_projection(key,&self.aggregate_children,&root,context){graph.defer_aggregate_projection(key,&self.aggregate_children,&root,context);}
  }}
  self.aggregate_children.clear();self.aggregate_provenance.clear();self.aggregate_context=None;self.aggregate_end=None;
 }
 pub fn observe_coarse(&self,reason:Option<super::output_coarse::Miss>){self.observe_selection(|stats|{let slot=match reason{None=>&mut stats.coarse_hit,Some(super::output_coarse::Miss::License)=>&mut stats.coarse_license_miss,Some(super::output_coarse::Miss::Physical)=>&mut stats.coarse_physical_miss,Some(super::output_coarse::Miss::Preparation)=>&mut stats.coarse_preparation_miss,Some(super::output_coarse::Miss::Sidecars)=>&mut stats.coarse_sidecar_miss,Some(super::output_coarse::Miss::Strings)=>&mut stats.coarse_string_miss,Some(super::output_coarse::Miss::Effects)=>&mut stats.coarse_effect_miss,Some(super::output_coarse::Miss::Preflight)=>&mut stats.coarse_preflight_miss};*slot=slot.saturating_add(1);});}
 fn coarse_bytes(&self)->usize{self.coarse_records.capacity()*(std::mem::size_of::<([u8;32],Arc<super::output_coarse::Record>)>()+16)+self.coarse_records.values().map(|record|record.resident_bytes()).sum::<usize>()}
 pub fn coarse_record(&mut self,plan:&super::output_coarse::Plan,fragments:&mut super::procedure_fragments::ProcedureFragments)->Option<Arc<super::output_coarse::Record>>{
  if let Some(record)=self.coarse_records.get(&plan.probe).filter(|record|record.valid(plan)){self.observe_selection(|stats|stats.coarse_probe_hit=stats.coarse_probe_hit.saturating_add(1));return Some(record.clone());}
  let record:Option<super::output_coarse::Record>=fragments.read_range(&super::output_coarse::Record::locator(plan.probe));let Some(record)=record.filter(|record|record.valid(plan))else{self.observe_selection(|stats|stats.coarse_probe_miss=stats.coarse_probe_miss.saturating_add(1));return None;};self.observe_selection(|stats|stats.coarse_probe_hit=stats.coarse_probe_hit.saturating_add(1));
  let record=Arc::new(record);self.coarse_records.insert(plan.probe,record.clone());if self.coarse_records.len()>512||self.coarse_bytes()>1024*1024{self.coarse_records.clear();}Some(record)
 }
 pub fn record_coarse_child(&mut self,plan:Arc<super::output_coarse::Plan>,graph:&mut crate::ProjectProcedureGraph,fragments:&mut super::procedure_fragments::ProcedureFragments,start:usize,end:usize,cursor:PhysicalRangeCursor,end_cursor:PhysicalRangeCursor,child:super::output_coarse::Child){
  if self.coarse_records.contains_key(&plan.probe){return;}
  if self.coarse_pending.as_ref().is_none_or(|pending|pending.plan.probe!=plan.probe){self.coarse_pending=None;if start!=plan.start{return;}self.coarse_pending=Some(super::output_coarse::Pending{plan:plan.clone(),children:Vec::with_capacity(plan.lengths.len()),next:start,end_cursor:None});}
  let pending=self.coarse_pending.as_mut().unwrap();
  if pending.next!=start||end-start!=child.length||pending.children.len()>=plan.lengths.len()||plan.lengths[pending.children.len()]!=child.length||pending.end_cursor.is_some_and(|old|old!=cursor){self.coarse_pending=None;return;}
  pending.next=end;pending.end_cursor=Some(end_cursor);pending.children.push(child);
  if end!=plan.end{return;}let pending=self.coarse_pending.take().unwrap();
  if pending.children.len()!=plan.lengths.len(){return;}
  let children:Vec<_>=pending.children.iter().map(|child|(child.query,child.semantic.clone())).collect();let provenance:Vec<_>=pending.children.iter().map(|child|(child.length,child.debug.clone())).collect();
  let Some((aggregate,semantic))=super::range_recipe::aggregate_inputs(graph,&plan.context,&children,&provenance)else{return;};
  if !graph.retain_aggregate_projection(aggregate,&children,&semantic,&plan.context){graph.defer_aggregate_projection(aggregate,&children,&semantic,&plan.context);}
  let record=Arc::new(super::output_coarse::Record{version:1,probe:plan.probe,aggregate,semantic,children:pending.children});if !record.valid(&plan){return;}
  let physical=record.children.iter().map(|child|child.physical.clone()).collect::<Vec<_>>();if let Err(error)=fragments.retain_coarse_range(super::output_coarse::Record::locator(plan.probe),record.as_ref(),&physical){eprintln!("DM_STORE coarse ownership publication fallback: {error}");}
  self.coarse_records.insert(plan.probe,record);if self.coarse_records.len()>512||self.coarse_bytes()>1024*1024{self.coarse_records.clear();}
 }
 pub fn begin(&mut self){self.prefix_authored.clear();self.prefix_extent=0;self.prefix_declines=0;for region in &mut self.regions{region.edits=region.source.edits();}self.coarse_pending=None;self.aggregate_children.clear();self.aggregate_provenance.clear();self.aggregate_context=None;self.aggregate_end=None;self.enforce_retention();self.protected_preparations=self.prepared.keys().filter(|proof|self.proof_is_live(proof)).cloned().collect();self.current.clear();self.mutable_ordinals.clear();self.finalized.clear();self.finalized_count=0;self.source_shared_locators=0;self.region_starts.clear();self.current_receipts.clear();self.ready.clear();self.producer_error=self.prefix_restore_error.clone();self.certified_locator=None;self.current_by_proof.clear();self.current_proof_payload_bytes=0;self.reused=0;self.admitted=0;self.rejected=0;*self.selection.get_mut().unwrap_or_else(|error|error.into_inner())=SelectionStats::default();self.replay_start=dm_output::wire_image::prepared_replay_stats();self.begin_sequence();if std::env::var_os("DM_BUILD_TRACE").is_some(){let components=self.preparation_components();eprintln!("DM_BUILD_TRACE ordered composition generation begin: committed_objects={} retained_entries={} protected={} physical_bytes={} lookup_bytes={} sidecar_bytes={}",self.committed_objects(),self.prepared.len(),self.protected_preparations.len(),components[0],components[1],components[2]);}}
 fn observe_selection(&self,update:impl FnOnce(&mut SelectionStats)){update(&mut self.selection.lock().unwrap_or_else(|error|error.into_inner()));}
 fn charge_preparations(&self,ledger:&mut dm_output::retained_memory::RetainedMemoryLedger)->[usize;3] {
  let initial=ledger.bytes();
  ledger.add_owned(self.prepared.capacity()*(std::mem::size_of::<(String,(Arc<PreparedPhysicalRange>,Arc<super::procedure_fragments::ProcedureRange>))>()+16));
  for (proof,(prepared,row)) in &self.prepared {ledger.add_owned(proof.capacity());prepared.charge_retained(ledger);ledger.add_shared(Arc::as_ptr(row),std::mem::size_of::<super::procedure_fragments::ProcedureRange>()+32+row.emitted.capacity()*std::mem::size_of::<usize>()+row.proof.capacity());}
  let physical=ledger.bytes().saturating_sub(initial);
  ledger.add_owned(self.string_transitions.capacity()*(std::mem::size_of::<(String,super::StringTransition)>()+16));let mut seen=HashSet::new();for(proof,transition)in &self.string_transitions{ledger.add_owned(proof.capacity());transition.charge_retained(ledger,&mut seen);}
  let lookup=ledger.bytes().saturating_sub(initial).saturating_sub(physical);
  ledger.add_owned(self.sidecars.capacity()*(std::mem::size_of::<(String,Arc<[super::PhysicalEmittedProc]>)>()+16));for(proof,rows)in &self.sidecars{ledger.add_owned(proof.capacity());ledger.add_shared(Arc::as_ptr(rows),32+rows.len()*std::mem::size_of::<super::PhysicalEmittedProc>()+rows.iter().map(|row|row.path.capacity()).sum::<usize>());}
  [physical,lookup,ledger.bytes().saturating_sub(initial).saturating_sub(physical).saturating_sub(lookup)]
 }
 fn preparation_components(&self)->[usize;3] {
  let mut ledger=dm_output::retained_memory::RetainedMemoryLedger::new();
  if let Some(store)=self.parent_code_store.as_ref().and_then(std::sync::Weak::upgrade){store.charge_retained(&mut ledger);}
  self.charge_preparations(&mut ledger)
 }
 fn preparation_bytes(&self)->usize {
  // Immutable allocations were registered once at producer admission. Mutable
  // stores and literal arenas remain live accounts, never frozen byte snapshots.
  let parent=self.parent_code_store.as_ref().and_then(std::sync::Weak::upgrade).map(|store|store.allocation_account());
  self.preparation_registry.bytes_excluding(parent.as_ref())+self.registration_bytes()
   +self.prepared.capacity()*(std::mem::size_of::<(String,(Arc<PreparedPhysicalRange>,Arc<super::procedure_fragments::ProcedureRange>))>()+16)
   +self.string_transitions.capacity()*(std::mem::size_of::<(String,super::StringTransition)>()+16)
   +self.sidecars.capacity()*(std::mem::size_of::<(String,Arc<[super::PhysicalEmittedProc]>)>()+16)
 }
 /// Optional semantic snapshots can include a growing shared lookup arena.
 /// Drop these accelerators before durable physical preparations. Their absence
 /// uses the same exact membership replay as an ordinary manifest hit.
 fn release_optional_overage(&mut self){
  if self.preparation_bytes()>RETAINED_LIMIT&&!self.string_transitions.is_empty(){self.clear_component(PreparationKind::Transition);}
  if self.preparation_bytes()>RETAINED_LIMIT&&!self.sidecars.is_empty(){self.clear_component(PreparationKind::Sidecar);}
 }
 fn enforce_retention(&mut self) {
  let components=if self.preparation_bytes()>RETAINED_LIMIT&&std::env::var_os("DM_BUILD_TRACE").is_some(){self.preparation_components()}else{[0;3]};let before=self.prepared.len();let transitions=self.string_transitions.len();let sidecars=self.sidecars.len();
  self.release_optional_overage();self.retained=self.preparation_bytes();
  // New read-through candidates cannot displace not-yet-visited committed
  // generation entries. Genuine backing growth still enforces the hard cap.
  while self.retained>RETAINED_LIMIT&&!self.prepared.is_empty(){
   let mut keys:Vec<_>=self.prepared.keys().filter(|key|!self.protected_preparations.contains(*key)).cloned().collect();
   if keys.is_empty(){keys=self.prepared.keys().cloned().collect();}
   keys.sort_unstable();let remove=(keys.len()+1)/2;
   for key in keys.into_iter().take(remove){self.remove_preparation(&key);}
   self.prepared.shrink_to_fit();self.retained=self.preparation_bytes();
  }
  if (before!=self.prepared.len()||transitions!=self.string_transitions.len()||sidecars!=self.sidecars.len())&&std::env::var_os("DM_BUILD_TRACE").is_some(){eprintln!("DM_BUILD_TRACE ordered composition retention eviction: before={before} after={} lookup_before={transitions} lookup_after={} sidecars_before={sidecars} sidecars_after={} physical_bytes={} lookup_bytes={} sidecar_bytes={} resident_bytes={} protected={}",self.prepared.len(),self.string_transitions.len(),self.sidecars.len(),components[0],components[1],components[2],self.retained,self.protected_preparations.len());}
 }
 pub fn charge_retained(&self,ledger:&mut dm_output::retained_memory::RetainedMemoryLedger) {
  ledger.add_owned(self.checkpoint.as_ref().map_or(0,Checkpoint::retained_bytes));
  ledger.add_owned(self.prefix_checkpoint.as_ref().map_or(0,Checkpoint::retained_bytes));if let Some(lease)=&self.prefix_lease{lease.account().charge(ledger);}for region in &self.prefix_regions{region.source.charge_retained(ledger);region.lookup.charge_retained(ledger);}for(_,root)in &self.prefix_authored{ledger.add_owned(root.retained_pin_bytes());}
  self.charge_preparations(ledger);
  ledger.add_owned(self.regions.iter().map(|region|region.root.retained_pin_bytes()).sum());ledger.add_owned(self.current_sequence.as_ref().map_or(0,CompositionSequence::retained_bytes));
  ledger.add_owned(self.registration_bytes());
  ledger.add_owned(self.coarse_records.capacity()*(std::mem::size_of::<([u8;32],Arc<super::output_coarse::Record>)>()+16));for record in self.coarse_records.values(){ledger.add_shared(Arc::as_ptr(record),record.resident_bytes());}
  if let Some(pending)=&self.coarse_pending{ledger.add_owned(std::mem::size_of::<super::output_coarse::Pending>()+pending.children.capacity()*std::mem::size_of::<super::output_coarse::Child>()+pending.children.iter().map(|child|child.semantic.capacity()+child.debug.capacity()+child.physical.capacity()).sum::<usize>());ledger.add_shared(Arc::as_ptr(&pending.plan),std::mem::size_of::<super::output_coarse::Plan>()+pending.plan.lengths.capacity()*std::mem::size_of::<usize>()+pending.plan.context.retained_bytes().saturating_sub(std::mem::size_of_val(&pending.plan.context))+32);}

  ledger.add_owned(self.aggregate_children.capacity()*std::mem::size_of::<([u8;32],String)>()+self.aggregate_children.iter().map(|(_,root)|root.capacity()).sum::<usize>()+self.aggregate_provenance.capacity()*std::mem::size_of::<(usize,String)>()+self.aggregate_provenance.iter().map(|(_,debug)|debug.capacity()).sum::<usize>()+self.aggregate_context.as_ref().map_or(0,|context|context.retained_bytes()));
  ledger.add_owned(self.protected_preparations.capacity()*(std::mem::size_of::<String>()+1)+self.protected_preparations.iter().map(String::capacity).sum::<usize>());
  if let Some(receipt)=&self.certified_locator{ledger.add_owned(std::mem::size_of::<ObjectLocator>());receipt.charge_retained(ledger);}for index in &self.mutable_ordinals{if let Some(receipt)=&self.current_receipts[*index]{receipt.charge_retained(ledger);}}ledger.add_owned(self.current_receipts.capacity()*std::mem::size_of::<Option<ObjectLocator>>());for region in &self.regions{region.source.charge_retained(ledger);region.lookup.charge_retained(ledger);ledger.add_owned(region.edits.as_ref().map_or(0,RosterEdits::retained_bytes));}self.current_immutable_account.charge(ledger);for index in &self.mutable_ordinals{self.current[*index].charge_retained(ledger);}ledger.add_owned(std::mem::size_of_val(&self.mutable_ordinals)+self.mutable_ordinals.len()*64);ledger.add_owned(self.object_index_bytes());ledger.add_owned(self.finalized.capacity()+self.region_starts.len()*64+std::mem::size_of_val(&self.region_starts));ledger.add_owned(self.directory.as_ref().map_or(0,CompositionDirectory::resident_bytes)+self.regions.capacity()*std::mem::size_of::<Region>()+self.current.capacity()*std::mem::size_of::<CurrentObject>()+self.ready.capacity()*std::mem::size_of::<usize>()+self.producer_error.as_ref().map_or(0,|error|error.message.capacity()+std::mem::size_of::<ProducerError>()));
 }
 pub fn resident_bytes(&self)->usize {let mut ledger=dm_output::retained_memory::RetainedMemoryLedger::new();self.charge_retained(&mut ledger);ledger.bytes()}
 pub fn prepared(&self,proof:&str)->Option<Arc<PreparedPhysicalRange>>{
  if !self.proof_is_live(proof){self.observe_selection(|stats|stats.prepared_not_live=stats.prepared_not_live.saturating_add(1));return None;}
  if self.preparation_bytes()>RETAINED_LIMIT{self.observe_selection(|stats|stats.prepared_over_budget=stats.prepared_over_budget.saturating_add(1));return None;}
  let prepared=self.prepared.get(proof).map(|(prepared,_)|prepared.clone());self.observe_selection(|stats|if prepared.is_some(){stats.prepared_hit=stats.prepared_hit.saturating_add(1)}else{stats.prepared_absent=stats.prepared_absent.saturating_add(1)});prepared
 }
 pub fn row(&self,proof:&str)->Option<Arc<super::procedure_fragments::ProcedureRange>>{
  // previous is loaded from authenticated directory leaves or checked local
  // publication. The locator is still selected by the current graph proof.
  if !self.proof_is_live(proof){self.observe_selection(|stats|stats.row_not_live=stats.row_not_live.saturating_add(1));return None;}
  let row=self.prepared.get(proof).map(|(_,row)|row.clone());self.observe_selection(|stats|if row.is_some(){stats.row_hit=stats.row_hit.saturating_add(1)}else{stats.row_absent=stats.row_absent.saturating_add(1)});row
 }
 pub fn string_transition(&self,proof:&str)->Option<super::StringTransition>{if !self.proof_is_live(proof){return None;}self.string_transitions.get(proof).cloned()}
 pub fn record_string_transition(&mut self,proof:&str,incoming:[u8;32],strings:&super::StringIndex){
  if !self.prepared.contains_key(proof)||self.string_transitions.contains_key(proof){return;}
  if let Some(transition)=strings.capture_transition(incoming){self.string_transitions.insert(proof.to_owned(),transition);self.register_preparation(PreparationKind::Transition,proof);if self.preparation_bytes()>RETAINED_LIMIT{self.remove_component(PreparationKind::Transition,proof);}}
 }
 pub fn sidecars(&self,proof:&str)->Option<Arc<[super::PhysicalEmittedProc]>>{if !self.proof_is_live(proof){return None;}self.sidecars.get(proof).cloned()}
 pub fn record_sidecars(&mut self,proof:&str,rows:Arc<[super::PhysicalEmittedProc]>){
  if self.sidecars.contains_key(proof){return;}let Some((_,range))=self.prepared.get(proof)else{return;};
  if rows.len()>1024||!rows.iter().map(|row|row.proc_index).eq(range.emitted.iter().copied()){return;}
  self.sidecars.insert(proof.to_owned(),rows);self.register_preparation(PreparationKind::Sidecar,proof);if self.preparation_bytes()>RETAINED_LIMIT{self.remove_component(PreparationKind::Sidecar,proof);}
 }
 /// Exact observed-ID certificates are minted only by the ordinary symbolic
 /// recipe producer/linker. Empty historical directory vectors never qualify.
 pub fn record_observed_links(&mut self,proof:&str,observed:&super::procedure_linker::ObservedLinks)->bool{
  let Some(index)=self.current_by_proof.get(proof).and_then(|indices|indices.last()).copied()else{return false;};if self.ready.contains(&index){self.producer_error=Some("observed output mutation after completed producer boundary".into());return false;}let Some(object)=self.current[index].mutable()else{self.producer_error=Some("observed output mutation after producer finalization".into());return false;};
  let mut witness=object.witness.clone();
  witness.allocation_mask=AllocationMask::NONE;
  witness.symbol_ids=observed.symbols.clone().into();witness.string_ids=observed.strings.clone().into();witness.debug_ids=observed.debug.clone().into();
  witness.read_identities=observed.reads.clone().into();witness.scalar_reads=observed.scalars.clone().into();
  if !witness.valid(){return false;}if object.witness!=witness{self.current_receipts[index]=None;object.witness=witness;}true
 }
 /// The caller has authenticated the descriptor and compared every recorded current tracked role, then preflighted the exact physical payload. Only unchanged complete row metadata can forward its saved witness locator.
 pub fn certify_linked_locator(&mut self,row:&super::procedure_fragments::ProcedureRange,locator:&ObjectLocator)->bool{
  if locator.pages.physical_manifest!=row.proof||!locator.valid_ranges()||counts(row.physical.start()).as_ref()!=Some(&locator.start)||counts(row.physical.end()).as_ref()!=Some(&locator.end){return false;}
  self.certified_locator=Some(locator.clone());true
 }
 pub fn carry_observed_links(&mut self,proof:&str)->bool{
  if self.certified_locator.as_ref().is_some_and(|row|row.pages.physical_manifest==proof){return true;}
  let Some(locator)=self.previous_proof(proof).find(|object|object.read_marker.as_ref().is_some_and(|marker|marker==&crate::source_outline::digest(b"observed-physical-links-v2"))).cloned()else{return false;};
  let Some(directory)=&self.directory else{return false;};
  self.observe_selection(|stats|stats.witness_demands=stats.witness_demands.saturating_add(1));
  let object=match directory.load_object(&locator){Ok(object)=>object,Err(error)=>{eprintln!("DM_STORE observed composition witness carry rejected: {error}");return false;}};
  let Some(index)=self.current_by_proof.get(proof).and_then(|indices|indices.iter().rev().find(|index|self.current[**index].recipe()==object.witness.recipe_identity)).copied()else{return false;};
  if self.ready.contains(&index){self.producer_error=Some("observed output carry after completed producer boundary".into());return false;}
  let Some(current)=self.current[index].mutable()else{self.producer_error=Some("observed output carry after producer finalization".into());return false;};
  if current.witness!=object.witness{self.current_receipts[index]=None;current.witness=object.witness.clone();}
  for (kind,name) in object.pages.typed_manifests.iter().filter(|(kind,_)|kind==PROJECTION_INPUT_MANIFEST||kind=="portable-range-v2"){self.attach_manifest(index,kind,name);}
  // The receipt comes from an authenticated full payload, not a subset hash.
  // Future effect hooks revoke it on every changed field before publication.
  if self.current[index].object()==Some(&object){self.current_receipts[index]=Some(locator);}true
 }
 /// Descriptor locators are part of the ordinary linked object's ownership,
 /// never a second mutable recipe selector. Only the actual fragment store's
 /// typed namespace can authorize this attachment.
 pub fn record_physical_object(&mut self,proof:&str,key:&dm_store::Key,fragments:&super::procedure_fragments::ProcedureFragments)->bool{
  if fragments.physical_range_key(&key.name).ok().as_ref()!=Some(key){return false;}
  let Some(index)=self.current_by_proof.get(proof).and_then(|indices|indices.last()).copied()else{return false;};
  self.attach_manifest(index,"physical-range-v1",&key.name);true
 }
 pub fn row_or_read(&mut self,proof:&str,fragments:&mut super::procedure_fragments::ProcedureFragments)->Result<Option<(Arc<super::procedure_fragments::ProcedureRange>,Option<dm_store::Key>)>,String>{
  if let Some(row)=self.row(proof){return Ok(Some((row,None)));}
  let name=self.previous_proof(proof).find_map(|object|object.pages.typed_manifests.iter().find(|(kind,_)|kind=="physical-range-v1").map(|(_,name)|name.clone()));
  if let Some(name)=name{let key=fragments.physical_range_key(&name)?;
   let row=fragments.read_physical_range(&key)?.ok_or("owned physical immutable range missing")?;
   if row.version!=2||row.proof!=proof{return Err("owned physical immutable range proof mismatch".into());}return Ok(Some((Arc::new(row),Some(key))));
  }
  Ok(None)
 }
 pub fn record_portable_source(&mut self,proof:&str,key:&dm_store::Key,fragments:&super::procedure_fragments::ProcedureFragments)->bool{
  if fragments.portable_source_key(&key.name).ok().as_ref()!=Some(key){return false;}
  let Some(index)=self.current_by_proof.get(proof).and_then(|indices|indices.last()).copied()else{return false;};self.attach_manifest(index,"portable-range-v2",&key.name);true
 }
 pub fn record_projection_descriptor(&mut self,proof:&str,key:&dm_store::Key,fragments:&super::procedure_fragments::ProcedureFragments)->bool {
  if fragments.projection_descriptor_key(&key.name).ok().as_ref()!=Some(key){return false;}
  let Some(index)=self.current_by_proof.get(proof).and_then(|indices|indices.last()).copied()else{return false;};self.attach_manifest(index,PROJECTION_INPUT_MANIFEST,&key.name);true
 }
 pub fn carry_licensed_links(&mut self,proof:&str,old:&ObjectWitness)->bool{
  let Some(index)=self.current_by_proof.get(proof).and_then(|indices|indices.iter().rev().find(|index|self.current[**index].semantic()==old.semantic_identity)).copied()else{return false;};if self.ready.contains(&index){self.producer_error=Some("licensed output mutation after completed producer boundary".into());return false;}let Some(current)=self.current[index].mutable()else{self.producer_error=Some("licensed output mutation after producer finalization".into());return false;};
  let mut witness=old.clone();witness.start=current.witness.start.clone();witness.recipe_identity=current.witness.recipe_identity.clone();
  if !witness.valid(){return false;}if current.witness!=witness{self.current_receipts[index]=None;current.witness=witness;}true
 }
 pub fn prior_symbolic_object(&self,key:&str,semantic:&str)->Option<&ObjectLocator>{self.previous_key(key).find(|object|object.semantic_identity==semantic&&object.valid_ranges())}
 pub fn prior_observed_object(&self,key:&str,semantic:&str)->Result<Option<Arc<LinkedObject>>,String>{
  let Some(locator)=self.previous_key(key).find(|object|object.semantic_identity==semantic&&object.read_marker.as_ref().is_some_and(|marker|marker==&crate::source_outline::digest(b"observed-physical-links-v2"))&&object.valid_ranges())else{return Ok(None)};
  let directory=self.directory.as_ref().ok_or("composition witness directory unbound")?;
  self.observe_selection(|stats|stats.witness_demands=stats.witness_demands.saturating_add(1));
  Ok(Some(Arc::new(directory.load_object(locator).map_err(|error|format!("composition witness demand failed: {error}"))?)))
 }
 pub fn observed_links_match(&self,object:&LinkedObject,observed:&super::procedure_linker::ObservedLinks)->bool{
  object.witness.read_identities==observed.reads&&object.witness.scalar_reads==observed.scalars
   &&object.witness.symbol_ids==observed.symbols&&object.witness.string_ids==observed.strings&&object.witness.debug_ids==observed.debug
 }
 pub fn record(&mut self,key:String,semantic:String,proof:String,debug:&str,incoming:[u8;32],context:&str,row:Arc<super::procedure_fragments::ProcedureRange>,image:&mut WireImageBuilder)->Option<()> {
  if self.directory.is_none()||self.producer_error.is_some(){return None;}
  let range=&row.physical;let start=counts(range.start())?;let end=counts(range.end())?;
  let retained_row=self.prepared.get(&proof).is_some_and(|(_,previous)|Arc::ptr_eq(previous,&row));
  // Only the exact same immutable row can reuse a recipe byte identity. Equal
  // semantic/layout keys alone do not prove equal owner-prefix recipe bytes.
  let recipe=if retained_row{self.previous_proof(&proof).find(|object|object.key==key).map(|object|object.recipe_identity.clone())}else{None}.or_else(||range.relocation_identity().ok())?;
  let object=LinkedObject{key,witness:ObjectWitness{semantic_identity:semantic,recipe_identity:recipe,start:start.clone(),allocation_mask:AllocationMask::ALL,symbol_ids:Vec::new().into(),string_ids:Vec::new().into(),debug_ids:Vec::new().into(),read_identities:vec![crate::source_outline::digest(debug.as_bytes()),crate::content_hash::text(incoming),crate::source_outline::digest(context.as_bytes())].into(),scalar_reads:vec![range.start().mutations as u64,range.start().header_flags as u64,range.end().mutations as u64,range.end().header_flags as u64].into(),unresolved_debug:Vec::new().into()},end:end.clone(),pages:ObjectPages{physical_manifest:proof.clone(),typed_manifests:Vec::new(),ranges:vec![ObjectRange{section:0,start:start.procedures,count:end.procedures.checked_sub(start.procedures)?},ObjectRange{section:1,start:start.variables,count:end.variables.checked_sub(start.variables)?},ObjectRange{section:2,start:start.lists,count:end.lists.checked_sub(start.lists)?}]}};
  if !object.valid_ranges()||self.current.len()==BLOCK_LIMIT{self.rejected+=1;return None;}
  self.index_current_proof(&proof,self.current.len());self.mutable_ordinals.insert(self.current.len());self.current.push(CurrentObject::Mutable(object));self.finalized.push(false);self.current_receipts.push(None);
  // Exact ordinary hits, including coarse replay, retain the same producer
  // certificate instead of erasing its observed IDs on each generation.
  if retained_row{
   // Pointer identity licenses the whole decoded ProcedureRange, including
   // emitted ordinals/version/proof; a partial physical recipe hash alone
   // does not carry an encoded row root.
   let markers=self.previous_proof(&proof).find(|object|object.recipe_identity==self.current.last().unwrap().recipe()).map(|object|object.pages.typed_manifests.iter().filter(|(kind,_)|kind=="physical-range-v1"||kind=="portable-range-v2").cloned().collect::<Vec<_>>()).unwrap_or_default();
   for (kind,name) in markers{self.attach_manifest(self.current.len()-1,&kind,&name);}
  }
  if let Some(receipt)=self.certified_locator.as_ref().filter(|row|row.pages.physical_manifest==proof){let markers=receipt.pages.typed_manifests.clone();for(kind,name)in markers{self.attach_manifest(self.current.len()-1,&kind,&name);}}
  self.carry_observed_links(&proof);
  // A structural block that acquired a new graph/layout proof no longer needs
  // the previous generation's preparation. Retire it before bounded admission.
  let old=self.previous_key(self.current.last().unwrap().key()).find(|object|object.pages.physical_manifest!=proof).map(|object|object.pages.physical_manifest.clone());
  if let Some(old)=old{self.remove_preparation(&old);}
  self.enforce_retention();
  if !self.prepared.contains_key(&proof){match image.capture_prepared_range(row.physical.clone()){Ok(prepared)=>{
   self.prepared.insert(proof.clone(),(Arc::new(prepared),row));
   self.register_preparation(PreparationKind::Physical,&proof);
   self.release_optional_overage();let charge=self.preparation_bytes();
   if charge<=RETAINED_LIMIT {self.retained=charge;self.admitted+=1;}else{self.remove_preparation(&proof);self.prepared.shrink_to_fit();self.retained=self.preparation_bytes();self.rejected+=1;}
  },Err(error)if dm_output::source_error::is_required_source_error(&error)=>{self.producer_error=Some(error.into());return None;},Err(_)=>{}}}else{self.reused+=1;}
  self.enforce_retention();
  Some(())
 }
 /// Checked dependencies precede every directory/checkpoint publication. Each
 /// region remains strictly contiguous; there is no proof for skipped helpers.
 /// Publish only completed immutable objects under a separate partial selector.
 /// This never replaces or claims the complete generation forest.
 // At most one diagnostic per decline class and generation; no per-object log.
 fn trace_prefix_decline(&mut self,bit:u8,reason:&str,extent:usize,requested_bytes:usize){
  if self.prefix_declines&bit!=0{return;}self.prefix_declines|=bit;
  if std::env::var_os("DM_BUILD_TRACE").is_some(){eprintln!("DM_BUILD_TRACE completed output prefix declined: reason={reason} extent={extent} published={} current={} finalized={} ready={} first_unfinalized={:?} requested_bytes={requested_bytes} metadata_limit={} region_bytes={}",self.prefix_extent,self.current.len(),self.finalized_count,self.ready.len(),self.finalized.iter().position(|done|!*done),8*1024*1024,std::mem::size_of::<Region>());}
 }
 pub fn publish_completed_prefix(&mut self,fragments:&mut super::procedure_fragments::ProcedureFragments)->std::io::Result<()> {
  if self.prefix_checkpoint.is_none(){self.trace_prefix_decline(1,"checkpoint-unbound",0,0);return Ok(());}
  // Fresh receipts become immutable only after their directory batch Applied.
  // Seal a bounded eight-row prefix here; ordinary finalization retains its
  // existing32-row/8MiB maximum when no prefix publication is requested.
  if self.ready.len()>=8{self.flush_ready()?;}
  let extent=self.finalized.iter().take_while(|done|**done).count();
  if extent.saturating_sub(self.prefix_extent)<8{if self.current.len().saturating_sub(self.prefix_extent)>=8{self.trace_prefix_decline(2,"contiguous-finalized-prefix",extent,0);}return Ok(());}
  if extent>BLOCK_LIMIT{return Err(std::io::Error::new(std::io::ErrorKind::Unsupported,"partial output object bound"));}
  let account=Arc::new(dm_output::retained_memory::AllocationAccount::default());
  let scratch_bytes=self.current[..extent].iter().flat_map(|row|&row.pages().typed_manifests).fold(128*1024+extent*2048,|bytes,(_,name)|bytes.saturating_add(name.len().saturating_mul(4)+2048));
  let Some(_scratch)=account.try_reserve(scratch_bytes,8*1024*1024)else{self.trace_prefix_decline(4,"scratch-admission",extent,scratch_bytes);return Ok(());};
  if self.prefix_lease.is_none(){let bytes=BLOCK_LIMIT*std::mem::size_of::<Region>()*2+4096;let Some(lease)=account.try_reserve(bytes,8*1024*1024)else{self.trace_prefix_decline(8,"forest-metadata-admission",extent,bytes);return Ok(());};self.prefix_lease=Some(lease);}
  fragments.flush_checked()?;
  let directory=self.directory.as_ref().ok_or_else(||std::io::Error::other("partial output directory unbound"))?;
  let publication=directory.begin_publication()?;
  let mut added=Vec::new();let mut start=self.prefix_extent;
  while start<extent{
   let mut end=(start+32).min(extent);
   for index in start+1..end{if self.current[index-1].end()!=self.current[index].start(){end=index;break;}}
   let inputs=(start..end).map(|index|match &self.current[index]{CurrentObject::Immutable(row)=>Ok(CompositionInput::Locator(row)),_=>Err(std::io::Error::other("partial output contains unsealed object"))}).collect::<std::io::Result<Vec<_>>>()?;
   let source=directory.compose_roster(None,&inputs)?;let root=source.root().clone();
   added.push((RegionLocator{start,end,identity:root.identity()},root));start=end;
  }
  let forest=ForestCheckpoint{version:2,regions:self.prefix_authored.iter().chain(&added).map(|(row,_)|RegionLocator{start:row.start,end:row.end,identity:row.identity}).collect()};
  let bytes=rmp_serde::to_vec(&forest).map_err(std::io::Error::other)?;if bytes.len()>CHECKPOINT_LIMIT{return Err(std::io::Error::new(std::io::ErrorKind::Unsupported,"partial output forest bytes"));}
  let mut children=self.prefix_authored.iter().chain(&added).map(|(_,root)|directory.root_locator(root)).collect::<Vec<_>>();
  for row in &self.current[..extent]{for(kind,name)in &row.pages().typed_manifests{
   if kind==PROJECTION_INPUT_MANIFEST{children.push(fragments.projection_descriptor_key(name).map_err(std::io::Error::other)?);}
   if kind=="physical-range-v1"{children.push(fragments.physical_range_key(name).map_err(std::io::Error::other)?);}
   if kind=="portable-range-v2"{children.push(fragments.portable_source_key(name).map_err(std::io::Error::other)?);}
  }}
  children.sort_unstable();children.dedup();
  self.prefix_checkpoint.as_mut().unwrap().publish(bytes,children)?;
  publication.finish()?;
  self.prefix_authored.extend(added);self.prefix_extent=extent;
  if std::env::var_os("DM_BUILD_TRACE").is_some(){eprintln!("DM_BUILD_TRACE completed output prefix published: objects={extent} regions={} complete_generation=false",self.prefix_authored.len());}
  Ok(())
 }
 pub fn publish(&mut self,fragments:&mut super::procedure_fragments::ProcedureFragments)->std::io::Result<()>{
  if let Some(error)=&self.producer_error{return Err(error.as_io());}
  self.flush_ready()?;
  if self.finalized.len()!=self.current.len()||self.finalized_count!=self.current.len(){return Err(std::io::Error::other("output producer omitted finalized_object boundary"));}
  if std::env::var_os("DM_BUILD_TRACE").is_some(){let selection=*self.selection.lock().unwrap_or_else(|error|error.into_inner());let replay=dm_output::wire_image::prepared_replay_stats().since(self.replay_start);eprintln!("DM_BUILD_TRACE ordered composition selection: directory_bound={} committed_objects={} retained_entries={} selection={selection:?} preflight={replay:?}",self.directory.is_some(),self.committed_objects(),self.prepared.len());}
  fragments.flush_checked()?;let Some(directory)=self.directory.as_ref()else{if std::env::var_os("DM_BUILD_TRACE").is_some(){eprintln!("DM_BUILD_TRACE ordered composition publication disabled: output-fragment backing store is unbound; no committed directory authority");}return Ok(());};
  if self.current_receipts.len()!=self.current.len(){return Err(std::io::Error::other("current output receipt roster extent mismatch"));}
  let publication=directory.begin_publication()?;
  let mut carried=0usize;let mut minted=0usize;let mut sparse_regions=0usize;let mut sparse_changed=0usize;let mut structural_regions=0usize;let mut structural_carried=0usize;
  let mut regions=Vec::new();let mut index_remaining=16*1024*1024usize;
  let mut boundaries=self.region_starts.iter().copied().peekable();
  while let Some(start)=boundaries.next(){let end=boundaries.peek().copied().unwrap_or(self.current.len());
   let old=self.regions.iter().find(|region|region.start==start&&region.end==end);
   let source=if let Some(edits)=old.and_then(|region|region.edits.as_ref()){
    directory.compose_edits(edits)?
   }else{None};
   let sparse=source.is_some();
   let source=if source.is_some(){source}else if let Some(sequence)=&self.current_sequence{
    directory.compose_sequence(sequence,start..end,self.current.len())?
   }else{None};
   let source=if let Some(source)=source{carried+=end-start;if sparse{sparse_regions+=1;sparse_changed+=old.and_then(|region|region.edits.as_ref()).map_or(0,RosterEdits::changed_count);}else{structural_regions+=1;structural_carried+=self.current_sequence.as_ref().map_or(0,|sequence|sequence.carried_count(start..end));}source}else{
    let inputs:Vec<_>=(start..end).map(|index|match &self.current[index]{CurrentObject::Immutable(receipt)=>{carried+=1;CompositionInput::Locator(receipt)},CurrentObject::Mutable(row)=>{minted+=1;CompositionInput::Object(row)}}).collect();
    directory.compose_roster(old.map(|region|&region.root),&inputs)?
   };
   let root=source.root().clone();
   let lookup=source.lookup(index_remaining)?;index_remaining=index_remaining.saturating_sub(lookup.index_bytes());
   regions.push(Region{start,end,root,lookup,source,edits:None});
  }
  drop(boundaries);
  if std::env::var_os("DM_BUILD_TRACE").is_some(){let source_shared_locators=self.source_shared_locators;eprintln!("DM_BUILD_TRACE composition payload publication: source_shared_locators={source_shared_locators} carried={carried} minted={minted} carried_payload_encode=false payload_stage_window=32 sparse_regions={sparse_regions} sparse_changed_locators={sparse_changed} structural_regions={structural_regions} structural_carried_locators={structural_carried}");}
  let forest=ForestCheckpoint{version:1,regions:regions.iter().map(|region|RegionLocator{start:region.start,end:region.end,identity:region.root.identity()}).collect()};
  let bytes=rmp_serde::to_vec(&forest).map_err(std::io::Error::other)?;if bytes.len()>CHECKPOINT_LIMIT{return Err(std::io::Error::other("ordered composition checkpoint exceeds bound"));}
  if let Some(checkpoint)=&mut self.checkpoint{
   let mut children:Vec<_>=regions.iter().map(|region|directory.root_locator(&region.root)).collect();
   for region in &regions {let manifests=region.source.typed_manifest_names()?;for (kind,name) in manifests.iter() {
    if kind==PROJECTION_INPUT_MANIFEST {children.push(fragments.projection_descriptor_key(name).map_err(std::io::Error::other)?);}
    if kind=="physical-range-v1" {children.push(fragments.physical_range_key(name).map_err(std::io::Error::other)?);}
    if kind=="portable-range-v2" {children.push(fragments.portable_source_key(name).map_err(std::io::Error::other)?);}
   }}
   children.sort_unstable();children.dedup();
   checkpoint.publish(bytes,children)?;
   // The accepted scoped root now owns every descriptor and its immutable
   // source closure. Only this successful handoff can release producer pins
   // and authorize retirement of the known complete writer nodes.
   fragments.finish_projection_publication()?;
   publication.finish()?;
  }
  self.regions=regions;self.current.clear();self.mutable_ordinals.clear();self.finalized.clear();self.finalized_count=0;self.source_shared_locators=0;self.region_starts.clear();self.current_receipts.clear();self.current_sequence=None;self.current_by_proof.clear();self.current_proof_payload_bytes=0;
  let retired:Vec<_>=self.prepared.keys().filter(|proof|!self.proof_is_live(proof)).cloned().collect();
  for proof in retired{self.remove_preparation(&proof);}
  let retired:Vec<_>=self.string_transitions.keys().filter(|proof|!self.proof_is_live(proof)||!self.prepared.contains_key(*proof)).cloned().collect();
  for proof in retired{self.remove_component(PreparationKind::Transition,&proof);}
  let retired:Vec<_>=self.sidecars.keys().filter(|proof|!self.proof_is_live(proof)||!self.prepared.contains_key(*proof)).cloned().collect();
  for proof in retired{self.remove_component(PreparationKind::Sidecar,&proof);}
  self.protected_preparations.retain(|proof|self.prepared.contains_key(proof));self.enforce_retention();Ok(())
 }
}
