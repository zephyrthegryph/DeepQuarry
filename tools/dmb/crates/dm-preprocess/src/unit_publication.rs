//! Per-file immutable cache variants owned through one bounded producer stage.
use super::*;
use dm_store::{Commit,Key,QueryResults,QueryResultRecord,RootPin,Store};
const DIRECTORIES:&str="preprocess-unit-variant-directories-v1";
pub(super) fn publish(store:&Store,file:&Path,units:&[CachedUnit],encoding_ns:&AtomicU64)->Result<(Vec<String>,Option<Key>,Option<RootPin>),String>{
 if units.len()>2{return Err("unit variant count exceeds bound".into());}
 let stage=store.begin_producer_stage(None).map_err(|e|e.to_string())?;let mut keys=Vec::new();let mut eligible=Vec::new();
 for entry in units{
  let(bytes,children,rows)=unit_transport::publish(store,file,entry,&stage,encoding_ns)?;eligible.extend(rows);let name=format!("{:x}",Sha256::digest(&bytes));let key=Key::new(BLOB_NAMESPACE,name.clone());
  match stage.write_named_owned(&[dm_store::Change::Put(key.clone(),bytes)],&BTreeMap::from([(key.clone(),children)]),None).map_err(|e|e.to_string())?{Commit::Applied=>{},Commit::Conflict=>return Err("unit blob publication conflict".into())}eligible.push(key);keys.push(name);
 }
 if keys.is_empty(){return Ok((keys,None,None));}
 let payload=serde_json::to_vec(&keys).map_err(|e|e.to_string())?;let query=QueryResults::new(store.clone(),DIRECTORIES).map_err(|e|e.to_string())?;let row=QueryResultRecord{key:format!("{:x}",Sha256::digest(&payload)),payload,dependencies:keys.iter().map(|name|Key::new(BLOB_NAMESPACE,name)).collect()};
 let root=query.publish_owned(&[row],&stage,None).map_err(|e|e.to_string())?.pop().ok_or("unit directory publication missing")?;let locator=root.locator();let witnesses=store.witness_many(&[locator.clone()],4096,None).map_err(|e|e.to_string())?;let pin=store.pin_named_root(&witnesses[0],None).map_err(|e|e.to_string())?;eligible.push(locator.clone());
 for rows in eligible.chunks(256){let witnesses=store.witness_many(rows,1024*1024,None).map_err(|e|e.to_string())?;match store.mark_retirable_roots(&witnesses,None).map_err(|e|e.to_string())?{Commit::Applied=>{},Commit::Conflict=>return Err("unit eligibility conflict".into())}}
 Ok((keys,Some(locator),Some(pin)))
}
