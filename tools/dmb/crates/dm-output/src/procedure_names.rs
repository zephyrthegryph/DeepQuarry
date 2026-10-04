//! Actual physical procedure names, including complete negative coverage.
//! Journal reuse is runtime authority; durable maps travel in the exact physical
//! snapshot that produced them. Replacement of a highest duplicate performs one
//! bounded facet traversal for the affected names. Unknown provenance derives.
use std::{collections::BTreeSet,io,sync::{Arc,Mutex}};
use byond_dmb::dmb::Proc;
use crate::{typed_table::{TypedTable,RowChangeCheckpoint,PrefixLicense},wire_image::WireImageBuilder};
const BUDGET:usize=32*1024*1024;
const MAX_ROWS:usize=100_000;
// The complete addressed reader has two mutable 4MiB caches. Until the common
// map exposes live accounts, reserve their full possible growth in immutable
// phase registrations. This stays inside the existing producer admission cap.
fn map_charge(map:&dm_store::AddressedMap<u32>)->usize{map.retained_bytes()+if map.ownership_key().is_some(){8*1024*1024}else{0}}
fn unsupported(message:&str)->io::Error{io::Error::new(io::ErrorKind::Unsupported,message)}
fn trace(mode:&str,rows:usize,names:usize){if std::env::var_os("DM_BUILD_TRACE").is_some(){eprintln!("DM_BUILD_TRACE named physical procedures: mode={mode} observed_rows={rows} names={names}");}}
#[derive(Clone,serde::Serialize,serde::Deserialize)]
pub(crate) struct Snapshot {pub map:dm_store::AddressedMap<u32>,pub procs:usize,pub strings:usize}
struct State{map:dm_store::AddressedMap<u32>,procs:TypedTable<Proc>,checkpoint:RowChangeCheckpoint,strings:PrefixLicense,registration:crate::retained_memory::RetainedRegistration,registry:crate::retained_memory::RetainedRegistry}
#[derive(Clone,Default)]
pub(crate) struct Producer(Arc<Mutex<Option<Arc<State>>>>);
impl Producer{
 pub(crate) fn retained_bytes(&self)->usize{self.0.lock().unwrap_or_else(|e|e.into_inner()).as_ref().map_or(64,|state|64+state.registry.bytes()+state.registry.metadata_bytes()+state.registration.metadata_bytes()+std::mem::size_of::<State>()+map_charge(&state.map))}
 pub(crate) fn charge_retained(&self,ledger:&mut crate::retained_memory::RetainedMemoryLedger){let state=self.0.lock().unwrap_or_else(|e|e.into_inner());ledger.add_shared(Arc::as_ptr(&self.0),64);if let Some(state)=state.as_ref(){ledger.add_registration(&state.registration);ledger.add_shared(Arc::as_ptr(state),state.registry.metadata_bytes()+state.registration.metadata_bytes()+std::mem::size_of::<State>()+map_charge(&state.map));}}
 fn commit(&self,image:&WireImageBuilder,map:dm_store::AddressedMap<u32>)->io::Result<dm_store::AddressedMap<u32>>{
  let procs=image.procs.shared_snapshot()?;let registration=procs.retained_snapshot_registration(|_|0);let mut registry=crate::retained_memory::RetainedRegistry::default();registry.add(&registration);let bytes=registry.bytes()+registry.metadata_bytes()+registration.metadata_bytes()+std::mem::size_of::<State>()+128;
  if bytes.saturating_add(map_charge(&map))>BUDGET{return Err(unsupported("named procedure producer residency bound"));}
  let checkpoint=image.procs.changes_checkpoint();let strings=image.string_prefix.license(image.strings.len());
  *self.0.lock().map_err(|_|io::Error::other("named procedure producer lock poisoned"))?=Some(Arc::new(State{map:map.clone(),procs,checkpoint,strings,registration,registry}));Ok(map)
 }
 pub(crate) fn install(&self,image:&WireImageBuilder,map:dm_store::AddressedMap<u32>)->io::Result<()>{self.commit(image,map).map(drop)}
 pub(crate) fn current(&self,image:&WireImageBuilder)->io::Result<dm_store::AddressedMap<u32>>{
  if image.procs.len()>MAX_ROWS{return Err(unsupported("named procedure row bound"));}
  let previous=self.0.lock().map_err(|_|io::Error::other("named procedure producer lock poisoned"))?.clone();
  if let Some(previous)=previous.filter(|state|image.string_prefix.accepts(&state.strings,image.strings.len())&&image.procs.len()>=state.procs.len()){
   if let Some(mut ranges)=image.procs.changes_since(&previous.checkpoint){
    if ranges.is_empty(){
     if (previous.registry.bytes()+previous.registry.metadata_bytes()+previous.registration.metadata_bytes()+std::mem::size_of::<State>()).saturating_add(map_charge(&previous.map))>BUDGET{*self.0.lock().map_err(|_|io::Error::other("named procedure producer lock poisoned"))?=None;return Err(unsupported("named procedure live residency bound"));}
     trace("green",0,previous.map.len());return Ok(previous.map.clone());
    }
    ranges.sort_by_key(|range|(range.start,range.end));let mut merged=Vec::<std::ops::Range<usize>>::new();for range in ranges{if let Some(last)=merged.last_mut().filter(|last|range.start<=last.end){last.end=last.end.max(range.end);}else{merged.push(range);}}
    let mut map=previous.map.clone();let mut affected=BTreeSet::new();let mut observed=0usize;let mut metadata=0usize;
    for range in merged{for id in range{
     if id>=image.procs.len(){return Err(io::Error::other("procedure journal extent"));}
     let current=image.procs.get(id)?.strings[0];observed+=1;
     if id<previous.procs.len(){let old=previous.procs.get(id)?.strings[0];if old==current{continue;}
      if let Some(path)=name(image,old)?{if map.get(&path)?==Some(id as u32){metadata=metadata.saturating_add(path.capacity()+128);if metadata>BUDGET{return Err(unsupported("procedure replacement names bound"));}affected.insert(path);}}
     }
     if let Some(path)=name(image,current)?{let old=map.get(&path)?;if old.is_none_or(|old|old<(id as u32)){map.insert(path,id as u32)?;}}
    }}
    if !affected.is_empty(){for path in &affected{map.remove(path)?;}
     image.procs.visit_projection(crate::typed_projection::PROCEDURE_NAMES,&mut |id,value|{if let Some(path)=name(image,value[0])?{if affected.contains(&path){map.insert(path,id as u32)?;}}Ok(())})?;
     trace("replacement-facet-traversal",image.procs.len(),affected.len());
    }
    trace("journal",observed,map.len());return self.commit(image,map);
   }
  }
  // Optional previous producer handles must not retain an incompatible full
  // map while the bounded complete replacement is being derived.
  *self.0.lock().map_err(|_|io::Error::other("named procedure producer lock poisoned"))?=None;
  let mut map=dm_store::AddressedMap::default();
  image.procs.visit_projection(crate::typed_projection::PROCEDURE_NAMES,&mut |id,value|{if let Some(path)=name(image,value[0])?{map.insert(path,id as u32)?;}Ok(())})?;
  trace("derive",image.procs.len(),map.len());self.commit(image,map)
 }
}
fn name(image:&WireImageBuilder,id:u32)->io::Result<Option<String>>{
 if id==0xffff{return Ok(None);}let Some(value)=image.strings.value(id)?else{return Ok(None)};
 let Ok(path)=std::str::from_utf8(&value)else{return Ok(None)};
 if path.len()>16384{return Err(unsupported("procedure path extent"));}Ok(Some(path.to_owned()))
}
/// Native images explicitly derive the same highest-ID map once per demand.
pub(crate) fn derive_native<I:crate::assembly::AssemblyImage+?Sized>(image:&I)->io::Result<dm_store::AddressedMap<u32>>{
 if image.proc_count()>MAX_ROWS{return Err(unsupported("native named procedure row bound"));}
 let mut map=dm_store::AddressedMap::default();image.visit_procedure_path_strings(&mut |id,string|{if let Some(value)=image.string_value(string)?{if let Ok(path)=std::str::from_utf8(&value){map.insert(path.to_owned(),id as u32)?;}}Ok(())})?;
 trace("native-derive",image.proc_count(),map.len());Ok(map)
}
