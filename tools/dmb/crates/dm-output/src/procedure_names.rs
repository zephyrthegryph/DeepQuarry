//! Actual physical procedure names, including complete negative coverage.
//! Journal reuse is runtime authority; durable maps travel in the exact physical
//! snapshot that produced them. Exact ordered occurrences select the next ID on
//! replacement without visiting other paths. Unknown provenance derives.
use std::{io,sync::{Arc,Mutex}};
use byond_dmb::dmb::Proc;
use crate::{typed_table::{TypedTable,RowChangeCheckpoint,PrefixLicense},wire_image::WireImageBuilder};
const BUDGET:usize=32*1024*1024;
const MAX_ROWS:usize=100_000;
fn unsupported(message:&str)->io::Error{io::Error::new(io::ErrorKind::Unsupported,message)}
fn trace(mode:&str,rows:usize,names:usize){if std::env::var_os("DM_BUILD_TRACE").is_some(){eprintln!("DM_BUILD_TRACE named physical procedures: mode={mode} observed_rows={rows} names={names}");}}
#[derive(Clone,serde::Serialize,serde::Deserialize)]
pub(crate) struct Snapshot {pub map:dm_store::AddressedMap<u32>,pub procs:usize,pub strings:usize,#[serde(default)]pub occurrences:Option<dm_store::AddressedMap<Occurrences>>}
#[derive(Clone,PartialEq,Eq,serde::Serialize)]
pub(crate) struct Occurrences(im::OrdSet<u32>);
impl<'de> serde::Deserialize<'de> for Occurrences{
 fn deserialize<D:serde::Deserializer<'de>>(d:D)->Result<Self,D::Error>{struct Ids;impl<'de>serde::de::Visitor<'de> for Ids{type Value=Occurrences;fn expecting(&self,f:&mut std::fmt::Formatter)->std::fmt::Result{write!(f,"bounded ordered procedure occurrences")}fn visit_seq<A:serde::de::SeqAccess<'de>>(self,mut seq:A)->Result<Self::Value,A::Error>{let mut ids=im::OrdSet::new();let mut previous=None;while let Some(id)=seq.next_element::<u32>()?{if ids.len()>=MAX_ROWS||previous.is_some_and(|old|old>=id){return Err(serde::de::Error::custom("procedure occurrence order/extent"));}ids.insert(id);previous=Some(id);}if ids.is_empty(){return Err(serde::de::Error::custom("empty procedure occurrences"));}Ok(Occurrences(ids))}}d.deserialize_seq(Ids)}
}
impl dm_store::AddressedValue for Occurrences{fn retained_bytes(&self)->usize{std::mem::size_of::<Self>()+self.0.len()*(std::mem::size_of::<u32>()+64)+128}}
struct State{map:dm_store::AddressedMap<u32>,occurrences:Option<dm_store::AddressedMap<Occurrences>>,procs:TypedTable<Proc>,checkpoint:RowChangeCheckpoint,strings:PrefixLicense,registration:crate::retained_memory::RetainedRegistration,registry:crate::retained_memory::RetainedRegistry}
#[derive(Clone,Default)]
pub(crate) struct Producer(Arc<Mutex<Option<Arc<State>>>>);
impl Producer{
 pub(crate) fn retained_bytes(&self)->usize{self.0.lock().unwrap_or_else(|e|e.into_inner()).as_ref().map_or(64,|state|64+state.registry.bytes()+state.registry.metadata_bytes()+state.registration.metadata_bytes()+std::mem::size_of::<State>())}
 pub(crate) fn charge_retained(&self,ledger:&mut crate::retained_memory::RetainedMemoryLedger){let state=self.0.lock().unwrap_or_else(|e|e.into_inner());ledger.add_shared(Arc::as_ptr(&self.0),64);if let Some(state)=state.as_ref(){ledger.add_registration(&state.registration);ledger.add_shared(Arc::as_ptr(state),state.registry.metadata_bytes()+state.registration.metadata_bytes()+std::mem::size_of::<State>());}}
 fn commit(&self,image:&WireImageBuilder,map:dm_store::AddressedMap<u32>,occurrences:Option<dm_store::AddressedMap<Occurrences>>)->io::Result<dm_store::AddressedMap<u32>>{
  let procs=image.procs.shared_snapshot()?;let snapshot_registration=procs.retained_snapshot_registration(|_|0);let mut ledger=crate::retained_memory::RetainedMemoryLedger::new();ledger.add_registration(&snapshot_registration);map.charge_retained(&mut ledger);if let Some(map)=&occurrences{map.charge_retained(&mut ledger);}let registration=ledger.into_registration();let mut registry=crate::retained_memory::RetainedRegistry::default();registry.add(&registration);let bytes=registry.bytes()+registry.metadata_bytes()+registration.metadata_bytes()+std::mem::size_of::<State>()+128;
  if bytes>BUDGET{return Err(unsupported("named procedure producer residency bound"));}
  let checkpoint=image.procs.changes_checkpoint();let strings=image.string_prefix.license(image.strings.len());
  *self.0.lock().map_err(|_|io::Error::other("named procedure producer lock poisoned"))?=Some(Arc::new(State{map:map.clone(),occurrences,procs,checkpoint,strings,registration,registry}));Ok(map)
 }
 pub(crate) fn install(&self,image:&WireImageBuilder,map:dm_store::AddressedMap<u32>,occurrences:Option<dm_store::AddressedMap<Occurrences>>)->io::Result<()>{self.commit(image,map,occurrences).map(drop)}
 pub(crate) fn occurrences(&self)->Option<dm_store::AddressedMap<Occurrences>>{self.0.lock().unwrap_or_else(|e|e.into_inner()).as_ref().and_then(|state|state.occurrences.clone())}
 pub(crate) fn current(&self,image:&WireImageBuilder)->io::Result<dm_store::AddressedMap<u32>>{
  if image.procs.len()>MAX_ROWS{return Err(unsupported("named procedure row bound"));}
  let previous=self.0.lock().map_err(|_|io::Error::other("named procedure producer lock poisoned"))?.clone();
  if let Some(previous)=previous.filter(|state|image.string_prefix.accepts(&state.strings,image.strings.len())&&image.procs.len()>=state.procs.len()){
   if let Some(mut ranges)=image.procs.changes_since(&previous.checkpoint){
    if ranges.is_empty(){
     if (previous.registry.bytes()+previous.registry.metadata_bytes()+previous.registration.metadata_bytes()+std::mem::size_of::<State>())>BUDGET{*self.0.lock().map_err(|_|io::Error::other("named procedure producer lock poisoned"))?=None;return Err(unsupported("named procedure live residency bound"));}
     trace("green",0,previous.map.len());return Ok(previous.map.clone());
    }
    ranges.sort_by_key(|range|(range.start,range.end));let mut merged=Vec::<std::ops::Range<usize>>::new();for range in ranges{if let Some(last)=merged.last_mut().filter(|last|range.start<=last.end){last.end=last.end.max(range.end);}else{merged.push(range);}}
    if let Some(mut occurrences)=previous.occurrences.clone(){
     let mut map=previous.map.clone();let mut observed=0usize;
     for range in merged{for id in range{
      if id>=image.procs.len(){return Err(io::Error::other("procedure journal extent"));}
      let current=image.procs.get(id)?.strings[0];observed+=1;
      let old=if id<previous.procs.len(){Some(previous.procs.get(id)?.strings[0])}else{None};
      if old==Some(current){continue;}
      let current_name=name(image,current)?;
      if let Some(old)=old{
       let old_name=name(image,old)?;
       // Equal bytes from distinct StringIDs preserve the exact path membership.
       // The accepted string-prefix lease keeps both operands immutable.
       if old_name==current_name{continue;}
       if let Some(path)=old_name{
        let mut ids=occurrences.get(&path)?.ok_or_else(||io::Error::other("procedure occurrence membership missing"))?;
        if ids.0.remove(&(id as u32)).is_none(){return Err(io::Error::other("procedure occurrence ID missing"));}
        if let Some(&highest)=ids.0.iter().next_back(){map.insert(path.clone(),highest)?;occurrences.insert(path,ids)?;}else{map.remove(&path)?;occurrences.remove(&path)?;}
       }
      }
      if let Some(path)=current_name{insert_occurrence(&mut occurrences,&mut map,path,id as u32)?;}
     }}
     trace("journal-membership",observed,map.len());return self.commit(image,map,Some(occurrences));
    }
   }
  }
  // Optional previous producer handles must not retain an incompatible full
  // map while the bounded complete replacement is being derived.
  *self.0.lock().map_err(|_|io::Error::other("named procedure producer lock poisoned"))?=None;
  let mut map=dm_store::AddressedMap::default();let mut occurrences=dm_store::AddressedMap::default();
  image.procs.visit_projection(crate::typed_projection::PROCEDURE_NAMES,&mut |id,value|{if let Some(path)=name(image,value[0])?{insert_occurrence(&mut occurrences,&mut map,path,id as u32)?;}Ok(())})?;
  trace("derive-membership",image.procs.len(),map.len());self.commit(image,map,Some(occurrences))
 }
}
fn insert_occurrence(occurrences:&mut dm_store::AddressedMap<Occurrences>,map:&mut dm_store::AddressedMap<u32>,path:String,id:u32)->io::Result<()>{
 let mut ids=occurrences.get(&path)?.unwrap_or_else(||Occurrences(im::OrdSet::new()));
 if !ids.0.contains(&id){if ids.0.len()>=MAX_ROWS{return Err(unsupported("procedure occurrence extent"));}ids.0.insert(id);}
 let highest=*ids.0.iter().next_back().ok_or_else(||io::Error::other("procedure occurrence empty"))?;map.insert(path.clone(),highest)?;occurrences.insert(path,ids)?;Ok(())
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
