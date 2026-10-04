//! Consumed owner-root projections for lazy producer composition.
use super::*;
use dm_store::{PackedRecords,QueryResults,QueryResultRecord,QueryResultDescriptor};
#[derive(Clone,Default,Serialize,Deserialize)]
pub(super) struct Summary {
 pub globals:CompactMap<String,String>,pub static_types:CompactMap<String,String>,pub fields:CompactSet<String>,
 pub parent:Option<String>,#[serde(default)] pub fields_facts:[u8;32],#[serde(default)] pub globals_facts:[u8;32],pub global_facts:[u8;32],pub ancestor_facts:[u8;32],
 #[serde(default)] pub field_receipt:Option<[u8;32]>,
 pub has_fields:bool,pub unresolved_fields:bool,
}
struct SummaryBacking {row:Summary,_reservation:Option<dm_output::retained_memory::AllocationReservation>}
#[derive(Clone)]
pub(super) struct SummaryHandle {backing:Arc<SummaryBacking>}
impl std::ops::Deref for SummaryHandle{type Target=Summary;fn deref(&self)->&Summary{&self.backing.row}}
#[derive(Default)]
pub(super) struct SummaryMemo {
 rows:HashMap<String,SummaryHandle>,order:std::collections::VecDeque<String>,
 account:Arc<dm_output::retained_memory::AllocationAccount>,
}
impl SummaryMemo {
 const LIMIT:usize=16*1024*1024;
 pub fn clear(&mut self){*self=Self::default();}
 pub fn bytes(&self)->usize{self.account.live_bytes()+self.rows.capacity()*(std::mem::size_of::<(String,SummaryHandle)>()+16)+self.rows.keys().map(String::capacity).sum::<usize>()+self.order.capacity()*std::mem::size_of::<String>()+self.order.iter().map(String::capacity).sum::<usize>()}
 fn get(&self,key:&str)->Option<SummaryHandle>{self.rows.get(key).cloned()}
 fn admit(&mut self,key:String,row:Summary)->SummaryHandle {
  let charge=std::mem::size_of::<SummaryBacking>()+64+row.parent.as_ref().map_or(0,String::capacity)+map_charge(&row.globals)+map_charge(&row.static_types)+set_charge(&row.fields);
  while !self.rows.is_empty()&&(self.rows.len()>=65536||self.account.live_bytes().saturating_add(charge)>Self::LIMIT){
   // Current composed headers may borrow this result. Evicting every still-live
   // handle would reclaim no bytes and destroy next-build locality.
   let Some(old)=self.order.front()else{break};
   if self.rows.get(old).is_some_and(|row|Arc::strong_count(&row.backing)>1){break;}
   let Some(old)=self.order.pop_front()else{break};self.rows.remove(&old);
  }
  let reservation=(charge<=Self::LIMIT&&self.account.live_bytes().saturating_add(charge)<=Self::LIMIT).then(||self.account.reserve(charge));
  let admitted=reservation.is_some();let handle=SummaryHandle{backing:Arc::new(SummaryBacking{row,_reservation:reservation})};
  if admitted{self.order.push_back(key.clone());self.rows.insert(key,handle.clone());}handle
 }
}
impl Summary {
 pub fn from_root(owner:&str,root:&Root)->Self {
  fn text(hash:&mut Sha256,text:&str){hash.update((text.len()as u64).to_le_bytes());hash.update(text.as_bytes());}
  let mut fields=Sha256::new();fields.update(b"owner-binding-field-name-facts-v1");text(&mut fields,owner);
  let mut local=Sha256::new();local.update(b"owner-global-local-facts-v2");text(&mut local,owner);
  fields.update((root.fields.len()as u64).to_le_bytes());local.update((root.fields.len()as u64).to_le_bytes());for field in &root.fields{text(&mut local,field);text(&mut fields,field);}
  let mut ancestor=Sha256::new();ancestor.update(b"owner-global-lookup-facts-v2");text(&mut ancestor,owner);
  for hash in [&mut local,&mut ancestor] {
   hash.update((root.globals.len()as u64).to_le_bytes());
   for(name,symbol)in &root.globals{text(hash,name);text(hash,symbol);}
  }
  let globals_facts:[u8;32]=ancestor.clone().finalize().into();
  match &root.parent{Some(parent)=>{ancestor.update([1]);text(&mut ancestor,parent);},None=>ancestor.update([0])}
  // CompactSet/CompactMap are sorted B-trees: stream canonical semantic
  // order directly without another transient roster. Physical IDs and source
  // recipes cannot license field/type equivalence.
  let mut facet=Sha256::new();facet.update(b"owner-field-type-facts-v1");text(&mut facet,owner);
  facet.update((root.fields.len()as u64).to_le_bytes());for name in &root.fields{text(&mut facet,name);}
  for map in [&root.types,&root.globals]{facet.update((map.len()as u64).to_le_bytes());for(name,value)in map{text(&mut facet,name);text(&mut facet,value);}}
  match &root.parent{Some(parent)=>{facet.update([1]);text(&mut facet,parent);},None=>facet.update([0])}
  Self{field_receipt:Some(facet.finalize().into()),fields_facts:fields.finalize().into(),globals_facts,globals:root.globals.clone(),static_types:root.static_types.clone(),fields:root.fields.clone(),parent:root.parent.clone(),
   global_facts:local.finalize().into(),ancestor_facts:ancestor.finalize().into(),
   has_fields:!root.fields.is_empty(),unresolved_fields:root.fields.iter().any(|field|!root.globals.contains_key(field))}
 }
}
pub(super) fn records(store:Store)->Result<PackedRecords,String>{PackedRecords::new(store,format!("owner-binding-summary-selectors-v6-{}",env!("DM_EMISSION_FINGERPRINT"))).map_err(|e|e.to_string())}
pub(super) fn publish(records:&PackedRecords,results:&QueryResults,rows:&[(String,Summary)],stage:&dm_store::ProducerStage)->Result<(),String>{
 let mut pending=Vec::new();let mut pending_bytes=0usize;
 fn flush(records:&PackedRecords,results:&QueryResults,pending:&mut Vec<QueryResultRecord>,stage:&dm_store::ProducerStage)->Result<(),String>{
  if pending.is_empty(){return Ok(());}
  let descriptors=results.publish_owned(pending,stage,None).map_err(|e|e.to_string())?;
  if descriptors.len()!=pending.len(){return Err("owner summary result publication extent".into());}
  let mut selectors=Vec::new();let mut edges=BTreeMap::new();
  for descriptor in descriptors {
   let key=descriptor.key().to_owned();let locator=descriptor.locator();
   selectors.push((key.clone(),rmp_serde::to_vec_named(&descriptor).map_err(|e|e.to_string())?));
   edges.insert(records.locator_key(&key),vec![locator,Key::new(OwnerBindingQueries::namespace(),&key)]);
  }
  match records.write_many_owned(&selectors,&edges,stage,None).map_err(|e|e.to_string())?{
   dm_store::Commit::Applied=>{pending.clear();Ok(())},dm_store::Commit::Conflict=>Err("owner binding summary selector publication conflict".into())
  }
 }
 for (key,row) in rows {
  let payload=rmp_serde::to_vec_named(row).map_err(|e|e.to_string())?;
  if payload.len()>1024*1024{return Err("owner binding summary payload limit".into());}
  let charge=payload.len()+key.len()+512;
  if !pending.is_empty()&&(pending_bytes+charge>4*1024*1024||pending.len()>=256){flush(records,results,&mut pending,stage)?;pending_bytes=0;}
  pending_bytes+=charge;pending.push(QueryResultRecord{key:key.clone(),payload,dependencies:vec![Key::new(OwnerBindingQueries::namespace(),key)]});
 }
 flush(records,results,&mut pending,stage)
}
fn read_summaries(records:&PackedRecords,results:&QueryResults,keys:&[String])->Result<Vec<Option<Vec<u8>>>,String>{
 if keys.is_empty(){return Ok(Vec::new());}
 let selectors=records.read_many(keys,1024*1024,8*1024*1024,None).map_err(|e|e.to_string())?;
 if selectors.len()!=keys.len(){return Err("owner summary selector extent".into());}
 let mut descriptors=Vec::new();let mut ordinals=Vec::new();
 for (ordinal,(key,bytes)) in keys.iter().zip(selectors).enumerate(){if let Some(bytes)=bytes{
  let descriptor:QueryResultDescriptor=rmp_serde::from_slice(&bytes).map_err(|e|e.to_string())?;
  if descriptor.key()!=key{return Err("owner summary selector query mismatch".into());}
  descriptors.push(descriptor);ordinals.push(ordinal);
 }}
 let payloads=results.read_many(&descriptors,1024*1024,8*1024*1024,None).map_err(|e|e.to_string())?;
 if payloads.len()!=ordinals.len(){return Err("owner summary result extent".into());}
 let mut output:Vec<Option<Vec<u8>>>=keys.iter().map(|_|None).collect();
 for (ordinal,payload) in ordinals.into_iter().zip(payloads){output[ordinal]=payload;}
 Ok(output)
}

impl OwnerBindingQueries{
 pub(super) fn finish_lazy(&mut self,dmb:&impl AssemblyImage,inputs:Vec<(Option<usize>,&str,Arc<str>)>,types:OwnerFieldTypes,authored:&HashMap<&str,Vec<&PendingProc<'_>>>,shared:&mut SharedLowerBindings,source_debug:Option<&crate::source_debug::SourceDebugIndex<'_>>,started:std::time::Instant,input_seconds:f64,headers_input:Option<&super::super::invocation_queries::AuthoredHeaders>)->Result<HashMap<String,u32>,String>{
  let store=self.store.clone().ok_or("owner binding store unavailable")?;let packed=records(store.clone())?;
  let results=QueryResults::new(store.clone(),format!("owner-binding-summary-results-v4-{}",env!("DM_EMISSION_FINGERPRINT"))).map_err(|e|e.to_string())?;
  // The producer retains compact static/ancestry receipts, not the full owner
  // model. Actual member consumers demand the original authenticated roots.
  self.roots.clear();self.snapshot=SharedLowerBindings::default();self.snapshot_ready=false;self.recency.clear();self.bytes=0;
  shared.member_types.clear();shared.member_globals.clear();shared.known_member_fields.clear();shared.member_procs.clear();shared.known_member_procs.clear();shared.member_proc_return_types.clear();shared.parent_types.clear();
  let mut headers=BTreeMap::new();let mut header_bytes=0usize;let mut alias_owners=Vec::new();
  let working_account=Arc::new(dm_output::retained_memory::AllocationAccount::default());let mut header_reservations=Vec::new();let mut derived=0usize;let mut reused=0usize;let mut memo_reused=0usize;let mut roots_restored=0usize;
  let mut ownership=SummaryOwnership::new(store.clone(),&self.publisher)?;
  let mut iterator=inputs.into_iter();let mut projections=projection::Build::new(&mut self.projections);
  loop{
   let window:Vec<_>=iterator.by_ref().take(1024).collect();if window.is_empty(){break;}
   let keys:Vec<_>=window.iter().map(|(_,_,key)|key.clone()).collect();
   let stage=store.begin_producer_stage(None).map_err(|error|error.to_string())?;
   // Acquire existing selector ownership before any addressed result read. This
   // is one bounded transaction per window, never a per-owner reader pin.
   let present=ownership.retain_window(&store,&packed,&keys,&stage)?;
   let mut known:Vec<Option<Vec<u8>>>=keys.iter().map(|_|None).collect();let mut memo=Vec::with_capacity(keys.len());let mut missing=Vec::new();let mut missing_ordinals=Vec::new();
   for (ordinal,key) in keys.iter().enumerate(){let hit=present[ordinal].then(||self.summaries.get(key)).flatten();if hit.is_none(){missing.push(key.to_string());missing_ordinals.push(ordinal);}memo.push(hit);}
   let loaded=read_summaries(&packed,&results,&missing)?;
   for (ordinal,bytes) in missing_ordinals.into_iter().zip(loaded){known[ordinal]=bytes;}
   if known.len()!=window.len(){return Err("owner summary extent mismatch".into());}
   let missing_keys:Vec<_>=window.iter().zip(&known).zip(&memo).filter(|((_,bytes),memo)|bytes.is_none()&&memo.is_none()).map(|((( _,_,key),_),_)|Key::new(Self::namespace(),key.as_ref())).collect();
   let mut restored=HashMap::new();let mut restored_bytes=0usize;let mut restored_reservations=Vec::new();
   default_plans::read_stage_batch(&store,&missing_keys,1024*1024,8*1024*1024,&mut|key,bytes|{if let Some(bytes)=bytes{if restored_bytes.saturating_add(bytes.len().saturating_mul(4))<=16*1024*1024{if let Ok(root)=rmp_serde::from_slice::<Root>(&bytes){let charge=root_charge("",&key.name,&root)+64;if restored_bytes.saturating_add(charge)<=16*1024*1024{restored_bytes+=charge;restored_reservations.push(working_account.reserve(charge));let digest=canonical_leaf_digest(&root,&bytes);restored.insert(key.name.clone(),(root,digest));}}}}});
   let mut root_writes=Vec::new();let mut leaf_receipts=Vec::new();let mut summary_writes=Vec::new();let mut write_bytes=0usize;
   // Durable metadata/publication retains its wide batch. Only missing Root
   // payload demands are decoded in a separately charged 64-owner window.
   let mut current=window.into_iter().zip(known).zip(memo);
   loop{
    let demand_window:Vec<_>=current.by_ref().take(64).collect();if demand_window.is_empty(){break;}
    let demanded:Vec<_>=demand_window.iter().filter(|((( _,_,key),bytes),memo)|bytes.is_none()&&memo.is_none()&&!restored.contains_key(key.as_ref())).map(|((( _,owner,_),_),_)|*owner).collect();
    let (mut field_values,field_charge)=types.demand(&demanded)?;
    let _field_reservation=working_account.reserve(field_charge);
    for(((class_id,owner,key),known),memo)in demand_window{
    let header=if let Some(header)=memo{memo_reused+=1;header}else if let Some(bytes)=known{reused+=1;let row=rmp_serde::from_slice::<Summary>(&bytes).map_err(|e|format!("owner summary {owner}: {e}"))?;self.summaries.admit(key.to_string(),row)}else{
     let root=if let Some((root,digest))=restored.remove(key.as_ref()){roots_restored+=1;record_leaf(&mut self.directory,owner,key.as_ref(),digest)?;root}else{derived+=1;let root=derive(dmb,class_id,owner,field_values.remove(owner),authored.get(owner).map(Vec::as_slice).unwrap_or(&[]),source_debug,&mut projections,headers_input)?;let bytes=rmp_serde::to_vec_named(&root).map_err(|e|e.to_string())?;if bytes.len()>1024*1024{return Err("owner binding root payload limit".into());}leaf_receipts.push((owner.to_owned(),key.to_string(),Sha256::digest(&bytes).into()));write_bytes+=bytes.len();root_writes.push(Change::Put(Key::new(Self::namespace(),key.as_ref()),bytes));root};
     let header=Summary::from_root(owner,&root);summary_writes.push((key.to_string(),header.clone()));self.summaries.admit(key.to_string(),header)
    };
    if let Some(entry)=self.directory.get_mut(owner){
     // The summary is derived/read under this exact current source root.
     // Unknown topology never becomes an authenticated terminal chain.
     if entry.topology.as_ref().is_some_and(|(_,parent)|parent==&header.parent)&&entry.field_receipt!=header.field_receipt{
      entry.field_receipt=header.field_receipt;self.publisher.get_mut().unwrap_or_else(|e|e.into_inner()).changed(entry.bucket);
     }
    }
    let charge=owner.len()+320+header.parent.as_ref().map_or(0,String::capacity)+map_charge(&header.globals)+map_charge(&header.static_types)+set_charge(&header.fields);
    header_bytes+=charge;header_reservations.push(working_account.reserve(charge));
    if header_bytes>64*1024*1024{return Err("owner binding summary frontier exceeds 64 MiB".into());}
    if !header.globals.is_empty(){if let Some(class_id)=class_id{
     let charge=owner.len()+std::mem::size_of::<(usize,String)>()+32;
     header_bytes+=charge;header_reservations.push(working_account.reserve(charge));
     if header_bytes>64*1024*1024{return Err("owner binding alias roster bound".into());}
     alias_owners.push((class_id,owner.to_owned()));
    }}
    shared.global_types.extend(header.static_types.iter().map(|(name,ty)|(name.clone(),ty.clone())));
    headers.insert(owner.to_owned(),header);
    if write_bytes>=1024*1024{publish_leaves(&store,&mut self.directory,&mut root_writes,&mut leaf_receipts)?;write_bytes=0;}
   }
   }
   if !root_writes.is_empty(){publish_leaves(&store,&mut self.directory,&mut root_writes,&mut leaf_receipts)?;}
   if !summary_writes.is_empty(){publish(&packed,&results,&summary_writes,&stage)?;}
   ownership.accept_window(&keys,&stage)?;
  }
  drop(projections);
  let descriptor=self.publish_descriptor_with_summaries(Some(&ownership.pages)).map_err(|e|e.to_string())?.ok_or("owner binding descriptor unavailable")?;
  shared.lazy_owners=dm_codegen_byond::LazyOwnerBindings::new(self.current_resolver(&descriptor).map_err(|e|e.to_string())?);
  ownership.stage.mark_complete_packed_members(None).map_err(|error|error.to_string())?;drop(ownership);
  shared.member_global_oracle=Some(self.oracle.build(&store,&descriptor,&headers,&self.directory,shared,&self.owner_transitions,&self.owner_removals)?);
  // These are producer input transitions, not consumer remembered-valid rows.
  // Failed builds retain the queue so retrying the same directory is complete.
  self.owner_transitions.clear();self.owner_removals.clear();
  let mut aliases=HashMap::new();let mut projections=projection::Build::new(&mut self.projections);
  // Only owners whose current Summary declares globals need allocation
  // aliases. Do not scan every class/path again to find this sparse set.
  for(class_id,owner)in alias_owners{let class=dmb.class(class_id).map_err(|e|e.to_string())?;
   let fields=projections.get(dmb,class.defining_variable_list_id(),false)?;
   for field in &fields.statics{if field.present&&field.flags&1!=0{if let Ok(name)=std::str::from_utf8(&field.name){let symbol=static_symbol("__dm_class_static_",&owner,name);shared.globals.insert(symbol.clone());aliases.insert(symbol,field.id);}}}
  }
  drop(projections);*self.overlap_cache.lock().unwrap_or_else(|e|e.into_inner())=None;
  if std::env::var_os("DM_BUILD_TRACE").is_some(){eprintln!("DM_BUILD_TRACE owner binding lazy producer: summaries_reused={reused} summary_handles_reused={memo_reused} summaries_derived={derived} legacy_roots_restored={roots_restored} eager_owner_payloads=0 summary_bytes={header_bytes} input_seconds={input_seconds:.3} total_seconds={:.3}",started.elapsed().as_secs_f64());}
  Ok(aliases)
 }
}

/// Physical ownership inventory only: summaries still come from the existing
/// current owner-input queries. This is not another semantic result cache.
struct SummaryOwnership{store:Store,records:PackedRecords,selectors:PackedRecords,stage:dm_store::ProducerStage,pages:Vec<String>,source_pages:BTreeMap<String,dm_store::ReadWitness>,_source_pin:Option<dm_store::RootPin>,_source_charge:dm_output::retained_memory::AllocationReservation}
impl SummaryOwnership{
 fn new(store:Store,publisher:&std::sync::Mutex<snapshot::Publisher>)->Result<Self,String>{
  let (source_pages,source_pin)=publisher.lock().unwrap_or_else(|error|error.into_inner()).owned_summary_pages();
  let account=Arc::new(dm_output::retained_memory::AllocationAccount::default());
  let charge=source_pages.iter().map(|(name,witness)|name.capacity()+256+witness.key.namespace.capacity()+witness.key.name.capacity()+witness.value_digest.as_ref().map_or(0,String::capacity)).sum::<usize>()+source_pin.as_ref().map_or(0,dm_store::RootPin::retained_bytes);
  Ok(Self{store:store.clone(),records:snapshot::records(store.clone()).map_err(|error|error.to_string())?,selectors:records(store.clone())?,stage:store.begin_producer_stage(None).map_err(|error|error.to_string())?,pages:Vec::new(),source_pages,_source_pin:source_pin,_source_charge:account.reserve(charge)})
 }
 fn page(group:&[Arc<str>])->Result<(String,Vec<u8>),String>{
  let names=group.iter().map(|key|key.as_ref()).collect::<Vec<_>>();
  let bytes=rmp_serde::to_vec_named(&names).map_err(|error|error.to_string())?;
  Ok((format!("summary-ownership:{:x}",Sha256::digest(&bytes)),bytes))
 }
 fn retain_window(&self,store:&Store,selectors:&PackedRecords,keys:&[Arc<str>],local:&dm_store::ProducerStage)->Result<Vec<bool>,String>{
  let mut present=Vec::with_capacity(keys.len());
  for group in keys.chunks(512){
   let(name,_)=Self::page(group)?;
   // The actual previously published descriptor pin owns this exact complete
   // ordered selector roster and its children throughout reads and publication.
   if self.retain_source_page(&name,local)?{present.extend(std::iter::repeat_n(true,group.len()));}
   else{present.extend(retain_selectors(store,selectors,group,local)?);}
  }
  Ok(present)
 }
 fn retain_source_page(&self,name:&str,stage:&dm_store::ProducerStage)->Result<bool,String>{
  let Some(expected)=self.source_pages.get(name)else{return Ok(false)};
  let witnesses=self.store.witness_many(std::slice::from_ref(&expected.key),4096,None).map_err(|error|error.to_string())?;
  if witnesses.as_slice()!=std::slice::from_ref(expected)||stage.retain_named(&witnesses,None).map_err(|error|error.to_string())?!=dm_store::Commit::Applied{return Err("summary source-page identity or ownership conflict".into());}
  Ok(true)
 }
 fn accept_window(&mut self,keys:&[Arc<str>],local:&dm_store::ProducerStage)->Result<(),String>{
  for group in keys.chunks(512){
   let names=group.iter().map(|key|key.as_ref()).collect::<Vec<_>>();
   let(name,bytes)=Self::page(group)?;
   if self.retain_source_page(&name,&self.stage)?{
    self.pages.push(name);if self.pages.len()>196{return Err("summary ownership-page count exceeds100000 owners".into());}continue;
   }
   let children=names.iter().map(|key|self.selectors.locator_key(key)).collect();
   let edges=BTreeMap::from([(self.records.locator_key(&name),children)]);
   match self.records.write_many_owned(&[(name.clone(),bytes)],&edges,&self.stage,None).map_err(|error|error.to_string())?{
    dm_store::Commit::Applied=>{},dm_store::Commit::Conflict=>return Err("summary ownership-page publication conflict".into()),
   }
   self.pages.push(name);if self.pages.len()>196{return Err("summary ownership-page count exceeds100000 owners".into());}
  }
  // Parent stage now owns all selectors (and their addressed result/owner-row
  // children). Only the producer-known complete packed members become eligible.
  local.mark_complete_packed_members(None).map_err(|error|error.to_string())
 }
}
fn retain_selectors(store:&Store,records:&PackedRecords,keys:&[Arc<str>],stage:&dm_store::ProducerStage)->Result<Vec<bool>,String>{
 let locators=keys.iter().map(|key|records.locator_key(key)).collect::<Vec<_>>();
 for _ in 0..3{
  let observed=store.read_many_bounded(&locators,36,8*1024*1024,None).map_err(|error|error.to_string())?;
  let present=observed.witnesses.iter().map(|root|root.value_digest.is_some()).collect::<Vec<_>>();
  let roots=observed.witnesses.into_iter().filter(|root|root.value_digest.is_some()).collect::<Vec<_>>();
  if roots.is_empty(){return Ok(present);}
  if matches!(stage.retain_named(&roots,None).map_err(|error|error.to_string())?,dm_store::Commit::Applied){
   // Authenticate the compact current-format selector before asserting its
   // complete edge family. Its stage ownership protects addressed children
   // while their exact physical witnesses join the same bounded stage.
   let names=keys.iter().zip(&present).filter(|(_,exists)|**exists).map(|(key,_)|key.to_string()).collect::<Vec<_>>();
   let values=records.read_many(&names,1024*1024,8*1024*1024,None).map_err(|error|error.to_string())?;
   if values.len()!=names.len(){return Err("summary retained selector extent".into());}
   let mut addressed=Vec::with_capacity(names.len());
   for(name,value)in names.iter().zip(values){
    let bytes=value.ok_or("summary retained selector disappeared")?;
    let descriptor:QueryResultDescriptor=rmp_serde::from_slice(&bytes).map_err(|error|error.to_string())?;
    if descriptor.key()!=name{return Err("summary retained selector query mismatch".into());}
    addressed.push(descriptor.locator());
   }
   let children=store.read_many_bounded(&addressed,36,8*1024*1024,None).map_err(|error|error.to_string())?;
   if children.witnesses.iter().any(|root|root.value_digest.is_none()){return Err("summary addressed result missing".into());}
   if !matches!(stage.retain_named(&children.witnesses,None).map_err(|error|error.to_string())?,dm_store::Commit::Applied){return Err("summary addressed result ownership conflicted".into());}
   return Ok(present);
  }
 }
 Err("summary selector ownership acquisition conflicted".into())
}
