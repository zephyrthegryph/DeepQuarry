//! Consumed owner-root projections for lazy producer composition.
use super::*;
use dm_store::{PackedRecords,QueryResults,QueryResultRecord,QueryResultDescriptor};
#[derive(Clone,Default,Serialize,Deserialize)]
pub(super) struct Summary {
 pub globals:CompactMap<String,String>,pub static_types:CompactMap<String,String>,pub fields:CompactSet<String>,
 pub parent:Option<String>,pub global_facts:[u8;32],pub ancestor_facts:[u8;32],
 pub has_fields:bool,pub unresolved_fields:bool,
}
impl Summary {
 pub fn from_root(owner:&str,root:&Root)->Self {
  fn text(hash:&mut Sha256,text:&str){hash.update((text.len()as u64).to_le_bytes());hash.update(text.as_bytes());}
  let mut local=Sha256::new();local.update(b"owner-global-local-facts-v2");text(&mut local,owner);
  local.update((root.fields.len()as u64).to_le_bytes());for field in &root.fields{text(&mut local,field);}
  let mut ancestor=Sha256::new();ancestor.update(b"owner-global-lookup-facts-v2");text(&mut ancestor,owner);
  for hash in [&mut local,&mut ancestor] {
   hash.update((root.globals.len()as u64).to_le_bytes());
   for(name,symbol)in &root.globals{text(hash,name);text(hash,symbol);}
  }
  match &root.parent{Some(parent)=>{ancestor.update([1]);text(&mut ancestor,parent);},None=>ancestor.update([0])}
  Self{globals:root.globals.clone(),static_types:root.static_types.clone(),fields:root.fields.clone(),parent:root.parent.clone(),
   global_facts:local.finalize().into(),ancestor_facts:ancestor.finalize().into(),
   has_fields:!root.fields.is_empty(),unresolved_fields:root.fields.iter().any(|field|!root.globals.contains_key(field))}
 }
}
pub(super) fn records(store:Store)->Result<PackedRecords,String>{PackedRecords::new(store,format!("owner-binding-summary-selectors-v4-{}",env!("DM_EMISSION_FINGERPRINT"))).map_err(|e|e.to_string())}
pub(super) fn publish(records:&PackedRecords,results:&QueryResults,rows:&[(String,Summary)])->Result<(),String>{
 let mut pending=Vec::new();let mut pending_bytes=0usize;
 fn flush(records:&PackedRecords,results:&QueryResults,pending:&mut Vec<QueryResultRecord>)->Result<(),String>{
  if pending.is_empty(){return Ok(());}
  let descriptors=results.publish(pending,None).map_err(|e|e.to_string())?;
  if descriptors.len()!=pending.len(){return Err("owner summary result publication extent".into());}
  let mut selectors=Vec::new();let mut edges=BTreeMap::new();
  for descriptor in descriptors {
   let key=descriptor.key().to_owned();let locator=descriptor.locator();
   selectors.push((key.clone(),rmp_serde::to_vec_named(&descriptor).map_err(|e|e.to_string())?));
   edges.insert(records.locator_key(&key),vec![locator,Key::new(OwnerBindingQueries::namespace(),&key)]);
  }
  match records.write_many_with_external_dependencies(&selectors,&edges,None).map_err(|e|e.to_string())?{
   dm_store::Commit::Applied=>{pending.clear();Ok(())},dm_store::Commit::Conflict=>Err("owner binding summary selector publication conflict".into())
  }
 }
 for (key,row) in rows {
  let payload=rmp_serde::to_vec_named(row).map_err(|e|e.to_string())?;
  if payload.len()>1024*1024{return Err("owner binding summary payload limit".into());}
  let charge=payload.len()+key.len()+512;
  if !pending.is_empty()&&(pending_bytes+charge>4*1024*1024||pending.len()>=256){flush(records,results,&mut pending)?;pending_bytes=0;}
  pending_bytes+=charge;pending.push(QueryResultRecord{key:key.clone(),payload,dependencies:vec![Key::new(OwnerBindingQueries::namespace(),key)]});
 }
 flush(records,results,&mut pending)
}
fn read_summaries(records:&PackedRecords,results:&QueryResults,keys:&[String])->Result<Vec<Option<Vec<u8>>>,String>{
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
 pub(super) fn finish_lazy(&mut self,dmb:&impl AssemblyImage,inputs:Vec<(Option<usize>,&str,String)>,mut types:HashMap<String,HashMap<String,String>>,authored:&HashMap<&str,Vec<&PendingProc<'_>>>,shared:&mut SharedLowerBindings,source_debug:Option<&crate::source_debug::SourceDebugIndex<'_>>,started:std::time::Instant,input_seconds:f64)->Result<HashMap<String,u32>,String>{
  let store=self.store.clone().ok_or("owner binding store unavailable")?;let packed=records(store.clone())?;
  let results=QueryResults::new(store.clone(),format!("owner-binding-summary-results-v2-{}",env!("DM_EMISSION_FINGERPRINT"))).map_err(|e|e.to_string())?;
  // The producer retains compact static/ancestry receipts, not the full owner
  // model. Actual member consumers demand the original authenticated roots.
  self.roots.clear();self.snapshot=SharedLowerBindings::default();self.snapshot_ready=false;self.recency.clear();self.bytes=0;
  shared.member_types.clear();shared.member_globals.clear();shared.known_member_fields.clear();shared.member_procs.clear();shared.known_member_procs.clear();shared.member_proc_return_types.clear();shared.parent_types.clear();
  let mut headers=BTreeMap::new();let mut header_bytes=0usize;
  let working_account=Arc::new(dm_output::retained_memory::AllocationAccount::default());let mut header_reservations=Vec::new();let mut derived=0usize;let mut reused=0usize;let mut roots_restored=0usize;
  let mut iterator=inputs.into_iter();let mut projections=projection::Build::new(&mut self.projections);
  loop{
   let window:Vec<_>=iterator.by_ref().take(1024).collect();if window.is_empty(){break;}
   let keys:Vec<_>=window.iter().map(|(_,_,key)|key.clone()).collect();
   let known=read_summaries(&packed,&results,&keys)?;
   if known.len()!=window.len(){return Err("owner summary extent mismatch".into());}
   let missing_keys:Vec<_>=window.iter().zip(&known).filter(|(_,bytes)|bytes.is_none()).map(|((_,_,key),_)|Key::new(Self::namespace(),key)).collect();
   let mut restored=HashMap::new();let mut restored_bytes=0usize;let mut restored_reservations=Vec::new();
   default_plans::read_stage_batch(&store,&missing_keys,1024*1024,8*1024*1024,&mut|key,bytes|{if let Some(bytes)=bytes{if restored_bytes.saturating_add(bytes.len().saturating_mul(4))<=16*1024*1024{if let Ok(root)=rmp_serde::from_slice::<Root>(&bytes){let charge=root_charge("",&key.name,&root)+64;if restored_bytes.saturating_add(charge)<=16*1024*1024{restored_bytes+=charge;restored_reservations.push(working_account.reserve(charge));restored.insert(key.name.clone(),root);}}}}});
   let mut root_writes=Vec::new();let mut summary_writes=Vec::new();let mut write_bytes=0usize;
   for((class_id,owner,key),known)in window.into_iter().zip(known){
    let header=if let Some(bytes)=known{reused+=1;rmp_serde::from_slice::<Summary>(&bytes).map_err(|e|format!("owner summary {owner}: {e}"))?}else{
     let root=if let Some(root)=restored.remove(&key){roots_restored+=1;root}else{derived+=1;let root=derive(dmb,class_id,owner,types.remove(owner),authored.get(owner).map(Vec::as_slice).unwrap_or(&[]),source_debug,&mut projections)?;let bytes=rmp_serde::to_vec_named(&root).map_err(|e|e.to_string())?;if bytes.len()>1024*1024{return Err("owner binding root payload limit".into());}write_bytes+=bytes.len();root_writes.push(Change::Put(Key::new(Self::namespace(),&key),bytes));root};
     let header=Summary::from_root(owner,&root);summary_writes.push((key.clone(),header.clone()));header
    };
    let charge=owner.len()+320+header.parent.as_ref().map_or(0,String::capacity)+map_charge(&header.globals)+map_charge(&header.static_types)+set_charge(&header.fields);
    header_bytes+=charge;header_reservations.push(working_account.reserve(charge));
    if header_bytes>64*1024*1024{return Err("owner binding summary frontier exceeds 64 MiB".into());}
    shared.global_types.extend(header.static_types.iter().map(|(name,ty)|(name.clone(),ty.clone())));
    headers.insert(owner.to_owned(),header);
    if write_bytes>=1024*1024{match store.commit(&[],&root_writes,None).map_err(|e|e.to_string())?{dm_store::Commit::Applied=>{},dm_store::Commit::Conflict=>return Err("owner root publication conflict".into())};root_writes.clear();write_bytes=0;}
   }
   if !root_writes.is_empty(){match store.commit(&[],&root_writes,None).map_err(|e|e.to_string())?{dm_store::Commit::Applied=>{},dm_store::Commit::Conflict=>return Err("owner root publication conflict".into())}}
   if !summary_writes.is_empty(){publish(&packed,&results,&summary_writes)?;}
  }
  drop(projections);
  let descriptor=self.publish_descriptor().map_err(|e|e.to_string())?.ok_or("owner binding descriptor unavailable")?;
  shared.lazy_owners=dm_codegen_byond::LazyOwnerBindings::new(snapshot::open(store.clone(),&descriptor).map_err(|e|e.to_string())?);
  shared.member_global_oracle=Some(self.oracle.build(&store,&descriptor,&headers,&self.directory,shared)?);
  let mut aliases=HashMap::new();let mut projections=projection::Build::new(&mut self.projections);
  for class_id in 0..dmb.class_count(){let class=dmb.class(class_id).map_err(|e|e.to_string())?;let Some(owner)=dmb.string(class.path_string_id()).and_then(|bytes|std::str::from_utf8(bytes).ok())else{continue};
   if headers.get(owner).is_none_or(|row|row.globals.is_empty()){continue;}
   let fields=projections.get(dmb,class.defining_variable_list_id(),false)?;
   for field in &fields.statics{if field.present&&field.flags&1!=0{if let Ok(name)=std::str::from_utf8(&field.name){let symbol=static_symbol("__dm_class_static_",owner,name);shared.globals.insert(symbol.clone());aliases.insert(symbol,field.id);}}}
  }
  drop(projections);*self.overlap_cache.lock().unwrap_or_else(|e|e.into_inner())=None;
  if std::env::var_os("DM_BUILD_TRACE").is_some(){eprintln!("DM_BUILD_TRACE owner binding lazy producer: summaries_reused={reused} summaries_derived={derived} legacy_roots_restored={roots_restored} eager_owner_payloads=0 summary_bytes={header_bytes} input_seconds={input_seconds:.3} total_seconds={:.3}",started.elapsed().as_secs_f64());}
  Ok(aliases)
 }
}
