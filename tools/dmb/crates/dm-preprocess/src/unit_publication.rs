//! Per-file immutable cache variants owned through one bounded producer stage.
use super::*;
use dm_store::{Commit,Key,QueryResults,QueryResultRecord,Store};
const DIRECTORIES:&str="preprocess-unit-variant-directories-v1";
pub(super) fn publish(store:&Store,file:&Path,units:&[CachedUnit],encoding_ns:&AtomicU64,parent:&dm_store::ProducerStage)->Result<(Vec<String>,Option<Key>),String>{
 if units.len()>2{return Err("unit variant count exceeds bound".into());}
 let stage=store.begin_producer_stage(None).map_err(|e|e.to_string())?;let mut keys=Vec::new();
 for entry in units{
  let(bytes,children,_rows)=unit_transport::publish(store,file,entry,&stage,encoding_ns)?;let name=format!("{:x}",Sha256::digest(&bytes));let key=Key::new(BLOB_NAMESPACE,name.clone());
  match stage.write_named_owned(&[dm_store::Change::Put(key.clone(),bytes)],&BTreeMap::from([(key.clone(),children)]),None).map_err(|e|e.to_string())?{Commit::Applied=>{},Commit::Conflict=>return Err("unit blob publication conflict".into())}keys.push(name);
 }
 if keys.is_empty(){return Ok((keys,None));}
 let payload=serde_json::to_vec(&keys).map_err(|e|e.to_string())?;let query=QueryResults::new(store.clone(),DIRECTORIES).map_err(|e|e.to_string())?;let row=QueryResultRecord{key:format!("{:x}",Sha256::digest(&payload)),payload,dependencies:keys.iter().map(|name|Key::new(BLOB_NAMESPACE,name)).collect()};
 let root=query.publish_owned(&[row],&stage,None).map_err(|e|e.to_string())?.pop().ok_or("unit directory publication missing")?;let locator=root.locator();let witnesses=store.witness_many(&[locator.clone()],4096,None).map_err(|e|e.to_string())?;match parent.retain_named(&witnesses,None).map_err(|e|e.to_string())?{Commit::Applied=>{},Commit::Conflict=>return Err("unit directory handoff conflict".into())}
 stage.mark_complete_packed_members(None).map_err(|e|e.to_string())?;
 Ok((keys,Some(locator)))
}
