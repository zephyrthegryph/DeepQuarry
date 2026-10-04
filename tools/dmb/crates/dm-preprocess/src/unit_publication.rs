//! Per-file immutable cache variants owned through one bounded producer stage.
use super::*;
use dm_store::{Commit,Key,QueryResults,QueryResultRecord,RootPin,Store};
const DIRECTORIES:&str="preprocess-unit-variant-directories-v1";
pub(super) fn publish(store:&Store,file:&Path,units:&[CachedUnit],encoding_ns:&AtomicU64)->Result<(Vec<String>,Option<Key>,Option<RootPin>),String>{
 if units.len()>2{return Err("unit variant count exceeds bound".into());}
 let stage=store.begin_producer_stage(None).map_err(|e|e.to_string())?;let mut keys=Vec::new();let mut eligible=Vec::new();
 for entry in units{
  let mut disk=DiskEntry::from(entry);if !entry.child_recipes.is_empty(){let(root,rows)=child_results_disk::publish_owned(store,&entry.child_recipes,&entry.recipe_project,&stage)?;disk.recipe_transport=root;eligible.extend(rows);if let Some(node)=&entry.dependency_node{disk.dependencies=node.flatten(&entry.recipe_project,MAX_CACHED_PATHS).ok_or("unit recipe closure exceeds bound")?;}}
  let started=std::time::Instant::now();let bytes=serde_json::to_vec(&disk).map_err(|e|e.to_string())?;encoding_ns.fetch_add(started.elapsed().as_nanos().min(u64::MAX as u128)as u64,Ordering::Relaxed);if bytes.len()>PUBLICATION_BYTES{continue;}
  let(bytes,children,rows)=query_results::publish_owned(store,file,&disk,&bytes,&stage)?;eligible.extend(rows);let name=format!("{:x}",Sha256::digest(&bytes));let key=Key::new(BLOB_NAMESPACE,name.clone());
  match stage.write_named_owned(&[dm_store::Change::Put(key.clone(),bytes)],&BTreeMap::from([(key.clone(),children)]),None).map_err(|e|e.to_string())?{Commit::Applied=>{},Commit::Conflict=>return Err("unit blob publication conflict".into())}eligible.push(key);keys.push(name);
 }
 if keys.is_empty(){return Ok((keys,None,None));}
 let payload=serde_json::to_vec(&keys).map_err(|e|e.to_string())?;let query=QueryResults::new(store.clone(),DIRECTORIES).map_err(|e|e.to_string())?;let row=QueryResultRecord{key:format!("{:x}",Sha256::digest(&payload)),payload,dependencies:keys.iter().map(|name|Key::new(BLOB_NAMESPACE,name)).collect()};
 let root=query.publish_owned(&[row],&stage,None).map_err(|e|e.to_string())?.pop().ok_or("unit directory publication missing")?;let locator=root.locator();let witnesses=store.witness_many(&[locator.clone()],4096,None).map_err(|e|e.to_string())?;let pin=store.pin_named_root(&witnesses[0],None).map_err(|e|e.to_string())?;eligible.push(locator.clone());
 for rows in eligible.chunks(256){let witnesses=store.witness_many(rows,1024*1024,None).map_err(|e|e.to_string())?;match store.mark_retirable_roots(&witnesses,None).map_err(|e|e.to_string())?{Commit::Applied=>{},Commit::Conflict=>return Err("unit eligibility conflict".into())}}
 Ok((keys,Some(locator),Some(pin)))
}
