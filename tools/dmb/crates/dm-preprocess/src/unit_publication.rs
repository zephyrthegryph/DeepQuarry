//! Per-file immutable cache variants owned through one bounded producer stage.
use super::*;
use dm_store::{Commit,Key,QueryResults,QueryResultRecord,Store};
const DIRECTORIES:&str="preprocess-unit-variant-directories-v1";
pub(super) struct Publisher{directories:QueryResults}
impl Publisher{
 pub fn new(store:&Store)->Result<Self,String>{Ok(Self{directories:QueryResults::new(store.clone(),DIRECTORIES).map_err(|error|error.to_string())?})}
 pub fn publish_into(&self,store:&Store,file:&Path,units:&[CachedUnit],encoding_ns:&AtomicU64,stage:&dm_store::ProducerStage)->Result<(Vec<String>,Option<Key>),PublicationError>{
 if units.len()>2{return Err("unit variant count exceeds bound".into());}
 let mut keys=Vec::new();
 for entry in units{
  let(bytes,children,_rows)=unit_transport::publish(store,file,entry,&stage,encoding_ns)?;let name=format!("{:x}",Sha256::digest(&bytes));let key=Key::new(BLOB_NAMESPACE,name.clone());
  match stage.write_named_owned(&[dm_store::Change::Put(key.clone(),bytes)],&BTreeMap::from([(key.clone(),children)]),None).map_err(PublicationError::from)?{Commit::Applied=>{},Commit::Conflict=>return Err("unit blob publication conflict".into())}keys.push(name);
 }
 if keys.is_empty(){return Ok((keys,None));}
 let payload=serde_json::to_vec(&keys).map_err(|error|error.to_string())?;let row=QueryResultRecord{key:format!("{:x}",Sha256::digest(&payload)),payload,dependencies:keys.iter().map(|name|Key::new(BLOB_NAMESPACE,name)).collect()};
 let root=self.directories.publish_owned(&[row],stage,None).map_err(PublicationError::from)?.pop().ok_or("unit directory publication missing")?;let locator=root.locator();
 Ok((keys,Some(locator)))
}

}
