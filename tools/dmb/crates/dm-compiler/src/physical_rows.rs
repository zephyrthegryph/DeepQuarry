//! Optional exact physical row directory. Symbol/debug witnesses remain the replay gate.
use std::{collections::BTreeMap,io,path::Path,sync::{Arc,Mutex}};
use byond_dmb::dmb::{Proc,Variable};
use dm_output::{assembly::AssemblyImage,typed_table::{TypedTable,PageSliceRef},typed_pages::TypedPages,wire_image::WireImageBuilder};
use serde::{Serialize,Deserialize};
#[path="project_graph_msgpack_budget.rs"]mod source_budget;
use sha2::{Digest,Sha256};
#[derive(Clone)]
struct Location {proc_index:usize,variable_start:usize,variables:usize,digest:[u8;32]}
#[derive(Clone,Serialize,Deserialize)]
struct Durable {version:u32,digest:[u8;32],procs:Vec<PageSliceRef>,variables:Vec<PageSliceRef>}
struct Disk {records:dm_store::PackedRecords,store:dm_store::Store,base_namespace:String,selected_namespace:String,inventory:Mutex<crate::bootstrap::scoped_artifact_inventory::ScopeArtifactInventory>,procs:Arc<Mutex<TypedPages<Proc>>>,variables:Arc<Mutex<TypedPages<Variable>>>}
#[derive(Default)]
struct Misses {unsupported:usize,noentry:usize,variables:usize,digest:usize,slices:usize}
#[derive(Default)]
pub(crate) struct PhysicalRowsDirectory {procs:Option<TypedTable<Proc>>,variables:Option<TypedTable<Variable>>,entries:BTreeMap<crate::ProcKey,Location>,pending:BTreeMap<crate::ProcKey,(usize,usize,usize)>,pub hits:usize,disk:Option<Disk>,restored:BTreeMap<crate::ProcKey,Durable>,known:BTreeMap<crate::ProcKey,[u8;32]>,misses:Misses}
// Only descriptors are queued. The existing typed adopter authenticates each
// source HEAD/SHA/extent and transfers actual stage ownership before returning.
fn disk_page_wire_bound(page:&dm_output::typed_pages::PageHandle,target:&Path)->usize{page.digest.capacity()+target.as_os_str().len()*4+2048}
fn adopt_physical_pages(rows:&mut [(String,Durable)],disk:&Disk,stage:&dm_store::ProducerStage,adopter:&mut dm_output::typed_pages::TypedPayloadAdopter)->io::Result<()> {
 let account=Arc::new(dm_work::retained_memory::AllocationAccount::default());
 let _slots=account.try_reserve(64*(std::mem::size_of::<dm_output::typed_pages::PageHandle>()+std::mem::size_of::<&mut dm_output::typed_pages::PageHandle>())+4096,2*1024*1024).ok_or_else(||io::Error::new(io::ErrorKind::Unsupported,"physical page window slots"))?;
 let mut pending=rows.iter_mut().flat_map(|(_,row)|row.procs.iter_mut().chain(&mut row.variables).map(|slice|&mut slice.page)).peekable();
 while pending.peek().is_some(){
  let mut destinations=Vec::with_capacity(64);for _ in 0..64{let Some(page)=pending.next()else{break;};destinations.push(page);}
  let bytes=destinations.iter().fold(64*2048usize,|bytes,page|bytes.saturating_add(page.digest.capacity()+page.source.as_ref().map_or(0,|source|source.database.as_os_str().len()*8+source.namespace.capacity()*2+2048)));
  let _metadata=account.try_reserve(bytes,2*1024*1024).ok_or_else(||io::Error::new(io::ErrorKind::Unsupported,"physical page window metadata"))?;
  let mut pages=destinations.iter().map(|page|(**page).clone()).collect::<Vec<_>>();
  let keys=adopter.adopt(&mut pages,&disk.store,stage)?;
  if keys.len()!=destinations.len(){return Err(dm_store::source_error::required(io::Error::new(io::ErrorKind::InvalidData,"physical page adoption coverage")));}
  for(destination,page)in destinations.into_iter().zip(pages){*destination=page;}
 }
 Ok(())
}
fn fingerprint(proc:&Proc,variables:&[Variable])->io::Result<[u8;32]> {crate::content_hash::compact(b"",&(proc,variables)).ok_or_else(||io::Error::other("physical row fingerprint encoding failed"))}
impl PhysicalRowsDirectory {
 pub fn open(root:&Path,identity:&str)->Self {
  let disk=(||->io::Result<Disk> {let namespace=format!("physical-rows-v2-{:x}",Sha256::digest(format!("{}\0{}",identity,env!("DM_EMISSION_FINGERPRINT"))));
   let store=crate::cache_store::open(root.join("physical-row-directory.redb"))?;
   Ok(Disk {records:dm_store::PackedRecords::new(store.clone(),namespace.clone())?,inventory:Mutex::new(crate::bootstrap::scoped_artifact_inventory::ScopeArtifactInventory::open(store.clone(),"physical-rows-current-v2",identity)?),store,base_namespace:namespace.clone(),selected_namespace:namespace,
    procs:Arc::new(Mutex::new(TypedPages::open_with_factory(root,crate::cache_store::factory(),"wire-proc-v1",1024*1024,|_|0)?.with_projection(dm_output::typed_projection::PROCEDURE_NAMES))),variables:Arc::new(Mutex::new(TypedPages::open_with_factory(root,crate::cache_store::factory(),"wire-variable-v1",1024*1024,|_|0)?.with_projection(dm_output::typed_projection::PROCEDURE_VALUES)))})})();
  Self {disk:disk.ok(),..Default::default()}
 }
 /// Context is not a physical-row dependency. This directory only locates a
 /// candidate; reuse independently checks the complete current Proc/Variable
 /// fingerprint and authenticated immutable page contents. A structural edit
 /// must therefore not clear unrelated candidates or select a whole-program
 /// namespace. Changed physical IDs still fail the exact fingerprint gate.
 pub fn select_context(&mut self,_proof:Option<&crate::project_graph::BindingContextProof>)->io::Result<()> {
  let Some(disk)=&self.disk else {return Ok(());};
  if disk.selected_namespace==disk.base_namespace {return Ok(());}
  let namespace=disk.base_namespace.clone();
  let records=dm_store::PackedRecords::new(disk.store.clone(),namespace.clone())?;
  if let Some(disk)=&mut self.disk {disk.records=records;disk.selected_namespace=namespace;}
  self.restored.clear();self.known.clear();
  Ok(())
 }
 pub fn clear(&mut self) {if std::env::var_os("DM_BUILD_TRACE").is_some() {eprintln!("DM_BUILD_TRACE physical rows pressure/reset clear: entries={} bytes={}",self.entries.len(),self.resident_bytes());}let disk=self.disk.take();if let Some(disk)=&disk {disk.records.clear_index_cache();disk.procs.lock().unwrap_or_else(|e|e.into_inner()).clear_decoded();disk.variables.lock().unwrap_or_else(|e|e.into_inner()).clear_decoded();}*self=Self {disk,..Default::default()};}
 fn name(key:&crate::ProcKey)->String {format!("{:x}",Sha256::digest(format!("{}\0{}",key.path,key.occurrence)))}
 pub fn prefetch(&mut self,keys:&[crate::ProcKey])->io::Result<()> {
  self.restored.clear();let Some(disk)=&self.disk else {return Ok(());};
  if keys.len()>1024 {return Ok(());}
  let requested:Vec<_>=keys.iter().filter(|key|!self.entries.contains_key(*key)).collect();if requested.is_empty() {return Ok(());}
  let names:Vec<_>=requested.iter().map(|key|Self::name(key)).collect();
  let stage=disk.store.begin_producer_stage(None)?;
  // The lookahead roster can contain 1024 procedures; the shared receipt API
  // admits at most 256 records per snapshot. Consume each bounded window
  // immediately while the same stage retains all accepted source closures.
  for (keys,names) in requested.chunks(256).zip(names.chunks(256)) {
  let rows=disk.records.read_many_owned_receipts(names,1024*1024,8*1024*1024,&stage,None).map_err(dm_store::source_error::required)?;
  if rows.len()!=keys.len(){return Err(dm_store::source_error::required(io::Error::new(io::ErrorKind::InvalidData,"physical row receipt window extent")));}
  for (key,bytes) in keys.iter().copied().zip(rows) {let Some((bytes,_receipt))=bytes else {continue;};
   if !source_budget::preflight(&bytes,1024*1024).map_err(dm_store::source_error::required)?{continue;}let Ok(mut row)=rmp_serde::from_slice::<Durable>(&bytes) else {continue;};
   if row.procs.iter().chain(&row.variables).any(|slice|slice.start>slice.end||slice.end>slice.page.rows||slice.page.rows>256) {continue;}
   if row.version!=2||row.procs.len()>2||row.variables.len()>8||row.procs.iter().map(|slice|slice.end.saturating_sub(slice.start)).sum::<usize>()!=1 {continue;}
   for slice in row.procs.iter_mut().chain(&mut row.variables){slice.page.bind_payload_source_with_ownership(&disk.store,&stage).map_err(dm_store::source_error::required)?;}self.known.insert(key.clone(),row.digest);self.restored.insert(key.clone(),row);
  }
  }
 Ok(())
 }
 pub fn begin(&mut self) {self.pending.clear();self.hits=0;self.misses=Misses::default();}
 pub fn observe(&mut self,key:&crate::ProcKey,proc_index:usize,start:usize,count:usize) {if self.pending.len()<100_000 {self.pending.insert(key.clone(),(proc_index,start,count));}}
 pub fn reuse<I:AssemblyImage>(&mut self,key:&crate::ProcKey,image:&mut I,proc:&Proc,variables:&[Variable])->io::Result<bool> {
  if !image.supports_typed_segments() {self.misses.unsupported+=1;return Ok(false);}
  let digest=fingerprint(proc,variables)?;
  if !self.entries.contains_key(key) {if let (Some(disk),Some(saved))=(&self.disk,self.restored.get(key)) {
   if saved.digest!=digest {
    self.misses.digest+=1;
    if self.misses.digest<=3&&std::env::var_os("DM_BUILD_TRACE").is_some() {
     let mut previous=TypedTable::default();
     if previous.append_page_slices(disk.procs.clone(),saved.procs.clone()).is_ok() {
      if let Ok(previous)=previous.get(0) {eprintln!("DM_BUILD_TRACE durable physical row mismatch: path={} occurrence={} previous={:?} current={:?} variables={}",key.path,key.occurrence,previous,proc,variables.len());}
     }
    }
    return Ok(false);
   }
   let mut procs=TypedTable::default();let mut vars=TypedTable::default();
   if procs.append_page_slices(disk.procs.clone(),saved.procs.clone()).is_err()||vars.append_page_slices(disk.variables.clone(),saved.variables.clone()).is_err()||vars.len()!=variables.len() {return Ok(false);}
   let Ok(actual)=procs.get(0).and_then(|row|vars.range(0,vars.len()).and_then(|values|fingerprint(&row,&values))) else {self.known.remove(key);return Ok(false);};
   if actual!=digest {self.known.remove(key);return Ok(false);}
   image.append_variable_source_segments(vars.slice_segments(0,vars.len())?)?;image.append_proc_source_segments(procs.slice_segments(0,1)?)?;self.hits+=1;return Ok(true);
  }self.misses.noentry+=1;return Ok(false);}
  let Some(location)=self.entries.get(key) else {return Ok(false);};
  if location.variables!=variables.len() {self.misses.variables+=1;return Ok(false);}
   if location.digest!=digest {
    self.misses.digest+=1;
    // Bound diagnostics to the first three differences: physical allocation
    // drift should be visible without producing one log per procedure.
    if self.misses.digest<=3&&std::env::var_os("DM_BUILD_TRACE").is_some() {
     if let Some(rows)=&self.procs {if let Ok(previous)=rows.get(location.proc_index) {
      eprintln!("DM_BUILD_TRACE physical row mismatch: path={} occurrence={} previous={:?} current={:?} variables={}",key.path,key.occurrence,previous,proc,variables.len());
     }}
     if let Some(rows)=&self.variables {if let Ok(previous)=rows.range(location.variable_start,location.variable_start+location.variables) {
      if let Some((index,(before,after)))=previous.iter().zip(variables).enumerate().find(|(_, (before,after))|before!=after) {
       eprintln!("DM_BUILD_TRACE physical variable mismatch: path={} index={} previous={:?} current={:?}",key.path,index,before,after);
      }
     }}
    }
    return Ok(false);
   }
  let (Some(procs),Some(vars))=(&self.procs,&self.variables) else {return Ok(false);};
  let Ok(proc_rows)=procs.slice_segments(location.proc_index,location.proc_index+1) else {self.misses.slices+=1;return Ok(false);};
  let Ok(variable_rows)=vars.slice_segments(location.variable_start,location.variable_start+location.variables) else {self.misses.slices+=1;return Ok(false);};
  image.append_variable_source_segments(variable_rows)?;image.append_proc_source_segments(proc_rows)?;self.hits+=1;Ok(true)
 }
 pub fn capture(&mut self,image:&mut WireImageBuilder)->io::Result<()> {
  let started=std::time::Instant::now();let mut procs=image.capture_proc_table()?;let mut variables=image.capture_variable_table()?;
  if self.disk.is_some() {procs.address_resident_segments()?;variables.address_resident_segments()?;}
  let workspace=Arc::new(dm_work::retained_memory::AllocationAccount::default());let _scratch=if self.disk.is_some()&&self.pending.len()<=262144{workspace.try_reserve(64*1024*1024,64*1024*1024)}else{None};let publish_disk=_scratch.is_some();let mut changed=Vec::new();let mut changed_bytes=0usize;let mut source_edges=std::collections::BTreeMap::new();let mut current_stage=self.disk.as_ref().map(|disk|disk.store.begin_producer_stage(None)).transpose()?;if let Some(disk)=&self.disk{disk.inventory.lock().unwrap_or_else(|e|e.into_inner()).begin();}let mut published=0usize;let mut entries=BTreeMap::new();
  // Walk physical order so bounded page caches decode each page once, rather
  // than thrashing them in the unrelated lexical declaration-key order.
  let mut ordered:Vec<_>=self.pending.iter().collect();ordered.sort_unstable_by_key(|(_,location)|location.0);
  let mut unchanged_windows=0usize;let mut unchanged_rows=0usize;let mut adopter=dm_output::typed_pages::TypedPayloadAdopter::default();
  for window in ordered.chunks(64) {
  // The typed table producer already authenticates its immutable pages and
  // exact overlays. Reuse the prior fingerprints only when both current
  // physical extents and their complete typed representation agree. This
  // bypasses decoding every green Proc/Variable row just to hash it again.
  let unchanged=self.unchanged_window(&procs,&variables,window)?;
  unchanged_windows+=usize::from(unchanged);
  let prepared_account=Arc::new(dm_work::retained_memory::AllocationAccount::default());let mut prepared_lease=None;let mut prepared_bytes=64*std::mem::size_of::<(String,Durable)>();let mut prepared=Vec::new();
  for &(key,(proc_index,start,count)) in window {if *count>1024 {continue;}
   let variable_end=start.checked_add(*count).ok_or_else(||io::Error::other("physical variable extent overflow"))?;
   let digest=if unchanged {unchanged_rows+=1;self.entries[key].digest}
       else {fingerprint(&procs.get(*proc_index)?,&variables.range(*start,variable_end)?)?};
   if publish_disk&&self.known.get(key)!=Some(&digest) {
    if prepared_lease.is_none(){prepared_lease=Some(prepared_account.try_reserve(2*1024*1024,2*1024*1024).ok_or_else(||io::Error::new(io::ErrorKind::Unsupported,"physical descriptor cohort admission"))?);prepared=Vec::with_capacity(64);}
    let saved=Durable {version:2,digest,procs:procs.export_page_slices(*proc_index,*proc_index+1)?,variables:variables.export_page_slices(*start,variable_end)?};
    prepared_bytes=prepared_bytes.saturating_add(256+(saved.procs.capacity()+saved.variables.capacity())*std::mem::size_of::<PageSliceRef>()).saturating_add(saved.procs.iter().chain(&saved.variables).map(|slice|slice.page.digest.capacity()+slice.page.source.as_ref().map_or(0,|source|source.database.as_os_str().len()*8+source.namespace.capacity()*2+2048)).sum::<usize>());
    if prepared_bytes>2*1024*1024{return Err(io::Error::new(io::ErrorKind::Unsupported,"physical descriptor cohort bytes"));}
    prepared.push((Self::name(key),saved));
   }
   entries.insert(key.clone(),Location {proc_index:*proc_index,variable_start:*start,variables:*count,digest});
  }
  if !prepared.is_empty(){
   // Rotate before adopting a new window: no deferred parent can outlive the
   // stage that owns its payloads before the actual metadata Applied barrier.
   let metadata_bound=prepared.iter().fold(0usize,|bytes,(name,row)|bytes.saturating_add(name.len()+256).saturating_add(row.procs.iter().chain(&row.variables).map(|slice|disk_page_wire_bound(&slice.page,self.disk.as_ref().unwrap().store.database_path())).sum::<usize>()));
   if !changed.is_empty()&&(changed.len()+prepared.len()>256||changed_bytes.saturating_add(metadata_bound)>7*1024*1024){
    if let Some(disk)=&self.disk{if disk.records.write_many_with_external_dependencies(&changed,&source_edges,None)?!=dm_store::Commit::Applied{return Err(io::Error::new(io::ErrorKind::WouldBlock,"physical directory publication conflict"));}}
    published+=changed.len();changed.clear();source_edges.clear();changed_bytes=0;adopter=Default::default();
    if let Some(stage)=current_stage.take(){stage.mark_complete_packed_members(None)?;}
    current_stage=self.disk.as_ref().map(|disk|disk.store.begin_producer_stage(None)).transpose()?;
   }
   if let(Some(disk),Some(stage))=(&self.disk,&current_stage){adopt_physical_pages(&mut prepared,disk,stage,&mut adopter)?;
    for(name,saved)in prepared{
     let mut keys=std::collections::BTreeSet::new();for slice in saved.procs.iter().chain(&saved.variables){let source=slice.page.source.as_ref().ok_or_else(||dm_store::source_error::required(io::Error::new(io::ErrorKind::InvalidData,"physical adopted page source")))?;keys.insert(dm_store::Key::new(&source.namespace,&slice.page.digest));}
     source_edges.insert(disk.records.locator_key(&name),keys.into_iter().collect());
     let bytes=rmp_serde::to_vec(&saved).map_err(io::Error::other)?;changed_bytes+=bytes.len()+80;changed.push((name,bytes));
    }
   }
  }
  }
  if !changed.is_empty() {if let Some(disk)=&self.disk {if !matches!(disk.records.write_many_with_external_dependencies(&changed,&source_edges,None)?,dm_store::Commit::Applied) {return Err(io::Error::new(io::ErrorKind::WouldBlock,"physical directory publication conflict"));}}published+=changed.len();}
  adopter=Default::default();drop(adopter);
  if publish_disk{for(key,entry)in &entries{self.known.insert(key.clone(),entry.digest);}}
  if let Some(stage)=current_stage.take(){stage.mark_complete_packed_members(None)?;}if publish_disk{if let Some(disk)=&self.disk{let head_stage=disk.store.begin_producer_stage(None)?;let keys=entries.keys().map(|key|disk.records.locator_key(&Self::name(key))).collect::<Vec<_>>();for group in keys.chunks(128){let rows=disk.store.witness_many(group,8*1024*1024,None)?;let mut inventory=disk.inventory.lock().unwrap_or_else(|e|e.into_inner());for row in rows{inventory.remember(row);}}if let Err(error)=disk.inventory.lock().unwrap_or_else(|e|e.into_inner()).publish(&head_stage){eprintln!("DM_STORE physical row ownership head fallback: {error}");}for group in keys.chunks(128){let rows=disk.store.witness_many(group,8*1024*1024,None)?;let rows=rows.into_iter().filter(|row|row.value_digest.is_some()).collect::<Vec<_>>();if !rows.is_empty()&&disk.store.mark_retirable_roots(&rows,None)?!=dm_store::Commit::Applied{return Err(io::Error::new(io::ErrorKind::WouldBlock,"physical row retirement conflict"));}}}}
  if std::env::var_os("DM_BUILD_TRACE").is_some() {eprintln!("DM_BUILD_TRACE physical row directory: rows={} published={} capture_seconds={:.3} hits={} unsupported={} noentry={} variable_count={} digest={} slices={}",entries.len(),published,started.elapsed().as_secs_f64(),self.hits,self.misses.unsupported,self.misses.noentry,self.misses.variables,self.misses.digest,self.misses.slices);}
  if std::env::var_os("DM_BUILD_TRACE").is_some() {eprintln!("DM_BUILD_TRACE physical row capture reuse: unchanged_windows={unchanged_windows} unchanged_rows={unchanged_rows} window_rows=64");}
  self.procs=Some(procs);self.variables=Some(variables);self.entries=entries;self.pending.clear();
  if self.resident_bytes()>64*1024*1024 {self.clear();}Ok(())
 }
 fn unchanged_window(&self,procs:&TypedTable<Proc>,variables:&TypedTable<Variable>,window:&[(&crate::ProcKey,&(usize,usize,usize))])->io::Result<bool> {
  let (Some(previous_procs),Some(previous_variables))=(&self.procs,&self.variables) else {return Ok(false);};
  if window.is_empty(){return Ok(false);}
  let mut proc_start=usize::MAX;let mut proc_end=0usize;let mut variable_start=usize::MAX;let mut variable_end=0usize;
  for &(key,(index,start,count)) in window {
   let Some(previous)=self.entries.get(key) else {return Ok(false);};
   if previous.proc_index!=*index||previous.variable_start!=*start||previous.variables!=*count||*count>1024{return Ok(false);}
   let Some(end)=start.checked_add(*count) else {return Ok(false);};
   let Some(next)=index.checked_add(1) else {return Ok(false);};
   proc_start=proc_start.min(*index);proc_end=proc_end.max(next);
   variable_start=variable_start.min(*start);variable_end=variable_end.max(end);
  }
  if proc_end-proc_start>1024||variable_end-variable_start>1024
      ||proc_end>procs.len()||proc_end>previous_procs.len()
      ||variable_end>variables.len()||variable_end>previous_variables.len(){return Ok(false);}
  Ok(procs.range_identity(proc_start,proc_end)?==previous_procs.range_identity(proc_start,proc_end)?
      &&variables.range_identity(variable_start,variable_end)?==previous_variables.range_identity(variable_start,variable_end)?)
 }
 pub fn resident_bytes(&self)->usize {self.procs.as_ref().map_or(0,TypedTable::resident_bytes)+self.variables.as_ref().map_or(0,TypedTable::resident_bytes)+self.entries.iter().map(|(key,_)|key.path.capacity()+std::mem::size_of::<Location>()+96).sum::<usize>()+self.pending.keys().map(|key|key.path.capacity()+120).sum::<usize>()+self.known.keys().map(|key|key.path.capacity()+128).sum::<usize>()+self.restored.iter().map(|(key,row)|key.path.capacity()+256+(row.procs.len()+row.variables.len())*192).sum::<usize>()+self.disk.as_ref().map_or(0,|disk|disk.records.retained_index_bytes()+disk.inventory.lock().unwrap_or_else(|e|e.into_inner()).retained_bytes()+disk.procs.lock().unwrap_or_else(|e|e.into_inner()).resident_bytes()+disk.variables.lock().unwrap_or_else(|e|e.into_inner()).resident_bytes())}
}
