//! Rooted, chunked durable expansion results over the common query store.
use super::*;
use dm_store::{Change,Key,Commit,QueryResults,QueryResultRecord,QueryResultDescriptor,Store};
const MAGIC:&[u8]=b"DMPPQ01";
const INPUTS:&str="preprocess-recorded-inputs-v1";
const RESULTS:&str="preprocess-expansion-results-v1";
#[derive(Serialize,Deserialize)]
struct ResultRoot {version:u8,digest:[u8;32],length:usize,chunks:Vec<QueryResultDescriptor>}
fn applied(store:&Store,changes:&[Change],edges:&BTreeMap<Key,Vec<Key>>)->Result<(),String>{match store.commit_with_dependencies(&[],changes,edges,None).map_err(|e|e.to_string())?{Commit::Applied=>Ok(()),Commit::Conflict=>Err("preprocess result publication conflict".into())}}
pub(super) fn input_root(store:&Store,path:&Path,entry:&DiskEntry)->Result<Key,String>{
 let mut input_keys=Vec::new();let mut pending=Vec::new();
 for (path,digest)in std::iter::once((path,&entry.source_digest)).chain(entry.dependencies.iter().map(|(path,digest)|(path.as_path(),digest))){
  let payload=serde_json::to_vec(&(path,digest)).map_err(|e|e.to_string())?;if payload.len()>32*1024{return Err("include source identity exceeds bound".into());}
  let key=Key::new(INPUTS,format!("{:x}",Sha256::digest(&payload)));input_keys.push(key.clone());pending.push(Change::Put(key,payload));
  if pending.len()>=64{applied(store,&pending,&BTreeMap::new())?;pending.clear();}
 }
 let key=Key::new(INPUTS,format!("{:x}",Sha256::digest(entry.input_digest)));pending.push(Change::Put(key.clone(),entry.input_digest.to_vec()));input_keys.push(key);if !pending.is_empty(){applied(store,&pending,&BTreeMap::new())?;}
 // Bounded fanout composes one consumed input root; macro-state identity is
 // already minted by the existing recorder, never rescanned independently.
 let mut roots=Vec::new();
 for group in input_keys.chunks(256){let payload=serde_json::to_vec(group).map_err(|e|e.to_string())?;let key=Key::new(INPUTS,format!("{:x}",Sha256::digest(&payload)));applied(store,&[Change::Put(key.clone(),payload)],&BTreeMap::from([(key.clone(),group.to_vec())]))?;roots.push(key);}
 if roots.len()>1023{return Err("include input fanout exceeds bound".into());}
 let payload=serde_json::to_vec(&roots).map_err(|e|e.to_string())?;let root=Key::new(INPUTS,format!("{:x}",Sha256::digest(&payload)));applied(store,&[Change::Put(root.clone(),payload)],&BTreeMap::from([(root.clone(),roots)]))?;
 Ok(root)
}
pub(super) fn publish(store:&Store,path:&Path,entry:&DiskEntry,bytes:&[u8])->Result<(Vec<u8>,Vec<Key>),String>{
 if bytes.len()>PUBLICATION_BYTES{return Err("expansion result exceeds bound".into());}
 let root=input_root(store,path,entry)?;
 let digest:[u8;32]=Sha256::digest(bytes).into();let result_key=format!("{:x}",Sha256::digest(bytes));let results=QueryResults::new(store.clone(),RESULTS).map_err(|e|e.to_string())?;
 let mut dependencies=vec![root.clone()];if let Some(recipe)=&entry.recipe_transport{dependencies.push(recipe.locator());}
 let chunks=bytes.chunks(512*1024).enumerate().map(|(ordinal,payload)|QueryResultRecord{key:format!("{result_key}:{ordinal}"),payload:payload.to_vec(),dependencies:dependencies.clone()}).collect::<Vec<_>>();
 let descriptors=results.publish(&chunks,None).map_err(|e|e.to_string())?;let children=descriptors.iter().map(QueryResultDescriptor::locator).collect();let mut header=MAGIC.to_vec();header.extend(serde_json::to_vec(&ResultRoot{version:1,digest,length:bytes.len(),chunks:descriptors}).map_err(|e|e.to_string())?);if header.len()>32*1024{return Err("include result descriptor exceeds bound".into());}Ok((header,children))
}
pub(super) fn read(store:&Store,bytes:&[u8])->Result<Vec<u8>,String>{
 if !bytes.starts_with(MAGIC){return Ok(bytes.to_vec());}
 if bytes.len()>32*1024{return Err("include result descriptor exceeds bound".into());}
 let root:ResultRoot=serde_json::from_slice(&bytes[MAGIC.len()..]).map_err(|e|e.to_string())?;if root.version!=1||root.length>PUBLICATION_BYTES||root.chunks.len()!=root.length.div_ceil(512*1024){return Err("invalid include result descriptor".into());}
 let results=QueryResults::new(store.clone(),RESULTS).map_err(|e|e.to_string())?;let parts=results.read_many(&root.chunks,512*1024,PUBLICATION_BYTES,None).map_err(|e|e.to_string())?;let mut payload=Vec::with_capacity(root.length);
 for (ordinal,part)in parts.into_iter().enumerate(){let part=part.ok_or("include result chunk missing")?;if part.len()!=(root.length-ordinal*512*1024).min(512*1024){return Err("include result chunk extent mismatch".into());}payload.extend(part);}
 if Sha256::digest(&payload).as_slice()!=root.digest{return Err("include result identity mismatch".into());}Ok(payload)
}
