//! Bounded unit blobs and directories share one actual producer cohort.
use super::*;
use dm_store::{Commit,Key,QueryResults,QueryResultRecord,Store};
const DIRECTORIES:&str="preprocess-unit-variant-directories-v1";
const PENDING_BYTES:usize=2*1024*1024;
pub(super) struct Publisher{directories:QueryResults,pieces:query_results::Pending,metadata:query_results::Pending,blobs:Vec<dm_store::Change>,edges:BTreeMap<Key,Vec<Key>>,rows:Vec<QueryResultRecord>,bytes:usize,files:usize}
impl Publisher{
 pub fn new(store:&Store)->Result<Self,String>{Ok(Self{directories:QueryResults::new(store.clone(),DIRECTORIES).map_err(|error|error.to_string())?,pieces:query_results::Pending::new(store,"preprocess-ordered-pieces-v1").map_err(String::from)?,metadata:query_results::metadata_pending(store).map_err(String::from)?,blobs:Vec::new(),edges:BTreeMap::new(),rows:Vec::new(),bytes:0,files:0})}
 pub fn flush(&mut self,stage:&dm_store::ProducerStage)->Result<(),PublicationError>{
  self.pieces.flush(stage)?;self.metadata.flush(stage)?;
  if self.blobs.is_empty(){return Ok(());}
  if stage.write_named_owned(&self.blobs,&self.edges,None)?!=Commit::Applied{return Err("unit blob publication conflict".into());}
  let roots=self.directories.publish_owned(&self.rows,stage,None)?;
  if roots.len()!=self.rows.len(){return Err("unit directory publication extent mismatch".into());}
  // Never discard a queue after a partially Applied flush: a fresh-stage retry
  // must still retain its exact payload children and author both parent levels.
  if std::env::var_os("DM_BUILD_TRACE").is_some(){eprintln!("DM_BUILD_TRACE preprocessing unit payload batch: files={} blobs={} directories={} retained_bytes={}",self.files,self.blobs.len(),self.rows.len(),self.bytes);}
  self.blobs.clear();self.edges.clear();self.rows.clear();self.bytes=0;self.files=0;Ok(())
 }
 pub fn retain_pending(&self,store:&Store,stage:&dm_store::ProducerStage)->Result<(),PublicationError>{
  let mut keys=self.edges.values().flatten().chain(self.pieces.dependencies()).chain(self.metadata.dependencies()).filter(|key|!self.pieces.pending_key(key)&&!self.metadata.pending_key(key)).cloned().collect::<Vec<_>>();keys.sort();keys.dedup();
  for keys in keys.chunks(128){
   let witnesses=store.witness_many(keys,512*1024,None)?;
   if witnesses.len()!=keys.len()||witnesses.iter().zip(keys).any(|(row,key)|&row.key!=key||row.value_digest.is_none()){return Err("queued unit child witness missing".into());}
   if stage.retain_named(&witnesses,None)?!=Commit::Applied{return Err("queued unit child handoff conflict".into());}
  }Ok(())
 }
 pub fn publish_into(&mut self,store:&Store,file:&Path,units:&[CachedUnit],encoding_ns:&AtomicU64,stage:&dm_store::ProducerStage)->Result<(Vec<String>,Option<Key>),PublicationError>{
  if units.len()>2{return Err("unit variant count exceeds bound".into());}
  let mut keys=Vec::new();let mut blobs=Vec::new();let mut edges=BTreeMap::new();let mut charge=0usize;
  for entry in units{
   let(bytes,children,_rows)=unit_transport::publish(store,file,entry,stage,encoding_ns,&mut self.pieces,&mut self.metadata)?;let name=format!("{:x}",Sha256::digest(&bytes));let key=Key::new(BLOB_NAMESPACE,name.clone());
   charge=charge.saturating_add(bytes.capacity()+key.namespace.capacity()+key.name.capacity()+256+children.capacity()*std::mem::size_of::<Key>()+children.iter().map(|key|key.namespace.capacity()+key.name.capacity()+64).sum::<usize>());
   if let Some(prior)=edges.get(&key){
    if prior!=&children{return Err("duplicate unit blob dependency mismatch".into());}
    if !blobs.iter().any(|change|matches!(change,dm_store::Change::Put(old,payload) if old==&key&&payload==&bytes)){return Err("duplicate unit blob payload mismatch".into());}
   }else{edges.insert(key.clone(),children);blobs.push(dm_store::Change::Put(key,bytes));}
   keys.push(name);
  }
  if keys.is_empty(){return Ok((keys,None));}
  let payload=serde_json::to_vec(&keys).map_err(|error|error.to_string())?;let row=QueryResultRecord{key:format!("{:x}",Sha256::digest(&payload)),payload,dependencies:keys.iter().map(|name|Key::new(BLOB_NAMESPACE,name)).collect()};
  charge=charge.saturating_add(row.payload.capacity()+row.key.capacity()+256+row.dependencies.capacity()*std::mem::size_of::<Key>()+row.dependencies.iter().map(|key|key.namespace.capacity()+key.name.capacity()+64).sum::<usize>());
  let locator=self.directories.planned_descriptor(&row)?.locator();
  if self.files>=32||self.bytes.saturating_add(charge)>PENDING_BYTES{self.flush(stage)?;}
  if charge>PENDING_BYTES{
   // One already-supported large transport remains an immediate bounded write;
   // it never expands the cohort's retained queue allowance.
   self.pieces.flush(stage)?;self.metadata.flush(stage)?;
   if stage.write_named_owned(&blobs,&edges,None)?!=Commit::Applied{return Err("unit blob publication conflict".into());}
   let root=self.directories.publish_owned(&[row],stage,None)?.pop().ok_or("unit directory publication missing")?;
   return Ok((keys,Some(root.locator())));
  }
  for change in blobs{let dm_store::Change::Put(key,payload)=change else{unreachable!()};
   if let Some(prior)=self.edges.get(&key){
    if edges.get(&key)!=Some(prior)||!self.blobs.iter().any(|change|matches!(change,dm_store::Change::Put(old,bytes) if old==&key&&bytes==&payload)){return Err("queued duplicate unit blob mismatch".into());}
   }else{self.edges.insert(key.clone(),edges.remove(&key).ok_or("queued unit dependencies missing")?);self.blobs.push(dm_store::Change::Put(key,payload));}
  }
  if !self.rows.iter().any(|prior|self.directories.planned_descriptor(prior).is_ok_and(|descriptor|descriptor.locator()==locator)){self.rows.push(row);}
  self.bytes+=charge;self.files+=1;
  // This locator is private planning metadata until flush is Applied. The
  // scoped index and worker parent cannot observe it before finish_cohort.
  Ok((keys,Some(locator)))
 }
}
