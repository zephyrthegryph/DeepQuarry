//! Rooted, chunked durable expansion results over the common query store.
use super::*;
use dm_store::{Change,Key,Commit,QueryResults,QueryResultRecord,QueryResultDescriptor,Store};
const MAGIC:&[u8]=b"DMPPQ01";
const INPUTS:&str="preprocess-recorded-inputs-v1";
const RESULTS:&str="preprocess-expansion-results-v1";
// Descriptors issued here are private planning values until flush succeeds.
pub(super) struct Pending {query:QueryResults,namespace:&'static str,rows:Vec<QueryResultRecord>,inputs:Vec<Change>,input_edges:BTreeMap<Key,Vec<Key>>,bytes:usize,_lease:dm_work::retained_memory::AllocationReservation}
impl Pending {
 pub fn new(store:&Store,namespace:&'static str)->Result<Self,PublicationError>{let account=Arc::new(dm_work::retained_memory::AllocationAccount::default());let lease=account.try_reserve(1024*1024,1024*1024).ok_or("child publication workspace pressure")?;Ok(Self{query:QueryResults::new(store.clone(),namespace)?,namespace,rows:Vec::new(),inputs:Vec::new(),input_edges:BTreeMap::new(),bytes:0,_lease:lease})}
 pub fn flush(&mut self,stage:&dm_store::ProducerStage)->Result<(),PublicationError>{
  // Input identities and fanout roots must be Applied before any result that
  // names them. Queues remain intact after a partial commit for exact retry.
  if !self.inputs.is_empty(){if stage.write_named_owned(&self.inputs,&self.input_edges,None)?!=Commit::Applied{return Err("input cohort publication conflict".into());}}
  if !self.rows.is_empty(){let published=self.query.publish_owned(&self.rows,stage,None)?;if published.len()!=self.rows.len(){return Err("child publication extent mismatch".into());}}
  if std::env::var_os("DM_BUILD_TRACE").is_some()&&(!self.rows.is_empty()||!self.inputs.is_empty()){eprintln!("DM_BUILD_TRACE preprocessing child publication batch: namespace={} rows={} input_objects={} retained_bytes={}",self.namespace,self.rows.len(),self.inputs.len(),self.bytes);}
  self.rows.clear();self.inputs.clear();self.input_edges.clear();self.bytes=0;Ok(())
 }
 fn input(&mut self,changes:Vec<Change>,edges:BTreeMap<Key,Vec<Key>>,stage:&dm_store::ProducerStage)->Result<(),PublicationError>{
  let charge=changes.iter().fold(0usize,|bytes,change|match change{Change::Put(key,payload)=>bytes.saturating_add(payload.capacity()).saturating_add(key.namespace.capacity()).saturating_add(key.name.capacity()).saturating_add(256),_=>bytes.saturating_add(256)})
   .saturating_add(edges.iter().map(|(key,children)|key.namespace.capacity()+key.name.capacity()+children.capacity()*std::mem::size_of::<Key>()+children.iter().map(|key|key.namespace.capacity()+key.name.capacity()+64).sum::<usize>()+128).sum::<usize>());
  if self.inputs.len().saturating_add(self.rows.len()).saturating_add(changes.len())>64||self.bytes.saturating_add(charge)>1024*1024{self.flush(stage)?;}
  if changes.len()>64||charge>1024*1024{if stage.write_named_owned(&changes,&edges,None)?!=Commit::Applied{return Err("input closure publication conflict".into());}return Ok(());}
  for change in changes{let Change::Put(key,payload)=change else{return Err("input publication mutation kind".into());};
   if let Some(previous)=self.inputs.iter().find(|change|matches!(change,Change::Put(old,_)if old==&key)){
    if !matches!(previous,Change::Put(_,old)if old==&payload)||self.input_edges.get(&key)!=edges.get(&key){return Err("queued input identity mismatch".into());}
   }else{self.inputs.push(Change::Put(key,payload));}
  }
  for(key,children)in edges{self.input_edges.entry(key).or_insert(children);}
  self.bytes=self.bytes.saturating_add(charge);Ok(())
 }
 pub fn row(&mut self,row:QueryResultRecord,stage:&dm_store::ProducerStage)->Result<QueryResultDescriptor,PublicationError>{
  let charge=row.payload.capacity().saturating_add(row.key.capacity()).saturating_add(256).saturating_add(row.dependencies.capacity()*std::mem::size_of::<Key>()).saturating_add(row.dependencies.iter().map(|key|key.namespace.capacity()+key.name.capacity()+64).sum::<usize>());
  if self.rows.len().saturating_add(self.inputs.len())>=64||self.bytes.saturating_add(charge)>1024*1024{self.flush(stage)?;}
  let descriptor=self.query.planned_descriptor(&row)?;
  if charge>1024*1024{self.query.publish_owned(&[row],stage,None)?;return Ok(descriptor);}
  if let Some(prior)=self.rows.iter().find(|prior|prior.key==row.key){if prior.payload!=row.payload||prior.dependencies!=row.dependencies{return Err("queued child identity mismatch".into());}return Ok(descriptor);}
  self.bytes+=charge;self.rows.push(row);Ok(descriptor)
 }
 pub fn pending_key(&self,key:&Key)->bool{self.inputs.iter().any(|change|matches!(change,Change::Put(old,_)if old==key))||self.rows.iter().any(|row|self.query.planned_descriptor(row).is_ok_and(|descriptor|descriptor.locator()==*key))}
 pub fn dependencies(&self)->impl Iterator<Item=&Key>{self.rows.iter().flat_map(|row|row.dependencies.iter()).chain(self.input_edges.values().flat_map(|children|children.iter()))}
}
#[derive(Serialize,Deserialize)]
struct ResultRoot {version:u8,digest:[u8;32],length:usize,#[serde(deserialize_with="result_chunks")] chunks:Vec<QueryResultDescriptor>}
// The current envelope contains at most four 512 KiB metadata chunks.
// Enforce that protocol bound during decode, before growing the directory.
fn result_chunks<'de,D:serde::Deserializer<'de>>(decoder:D)->Result<Vec<QueryResultDescriptor>,D::Error>{
 struct Chunks;
 impl<'de> serde::de::Visitor<'de> for Chunks{
  type Value=Vec<QueryResultDescriptor>;
  fn expecting(&self,f:&mut std::fmt::Formatter)->std::fmt::Result{f.write_str("at most four expansion metadata chunks")}
  fn visit_seq<A:serde::de::SeqAccess<'de>>(self,mut rows:A)->Result<Self::Value,A::Error>{
   let mut chunks=Vec::with_capacity(4);
   while let Some(row)=rows.next_element()?{if chunks.len()==4{return Err(serde::de::Error::custom("expansion metadata chunk bound"));}chunks.push(row);}
   Ok(chunks)
  }
 }
 decoder.deserialize_seq(Chunks)
}
pub(super) struct PublishedInput {pub root:Key,stage:dm_store::ProducerStage}
fn eligible_stage(store:&Store,stage:&dm_store::ProducerStage)->Result<(),String>{for keys in stage.members().chunks(256){let witnesses=store.witness_many(keys,1024*1024,None).map_err(|e|e.to_string())?;match store.mark_retirable_roots(&witnesses,None).map_err(|e|e.to_string())?{Commit::Applied=>{},Commit::Conflict=>return Err("input eligibility conflict".into())}}Ok(())}
impl PublishedInput{pub fn parent_published(self,store:&Store)->Result<(),String>{eligible_stage(store,&self.stage)}}
/// Bounded source leaves transfer to their immutable fanout before the leaf
/// stage is released; final ownership transfers only after caller publication.
pub(super) fn input_root_owned(store:&Store,path:&Path,entry:&DiskEntry)->Result<PublishedInput,String>{
 if entry.dependencies.len()>MAX_CACHED_PATHS{return Err("include input source count exceeds bound".into());}
 let outer=store.begin_producer_stage(None).map_err(|e|e.to_string())?;let mut roots=Vec::new();let mut pending=Vec::new();
 let flush=|pending:&mut Vec<Change>,roots:&mut Vec<Key>|->Result<(),String>{if pending.is_empty(){return Ok(());}let stage=store.begin_producer_stage(None).map_err(|e|e.to_string())?;
  match stage.write_named_owned(pending,&BTreeMap::new(),None).map_err(|e|e.to_string())?{Commit::Applied=>{},Commit::Conflict=>return Err("input leaf publication conflict".into())}
  let children=pending.iter().map(|change|match change{Change::Put(key,_)=>key.clone(),_=>unreachable!()}).collect::<Vec<_>>();let payload=serde_json::to_vec(&children).map_err(|e|e.to_string())?;let key=Key::new(INPUTS,format!("{:x}",Sha256::digest(&payload)));
  match stage.write_named_owned(&[Change::Put(key.clone(),payload)],&BTreeMap::from([(key.clone(),children)]),None).map_err(|e|e.to_string())?{Commit::Applied=>{},Commit::Conflict=>return Err("input fanout publication conflict".into())}
  let witnesses=store.witness_many(&[key.clone()],4096,None).map_err(|e|e.to_string())?;match outer.retain_named(&witnesses,None).map_err(|e|e.to_string())?{Commit::Applied=>{},Commit::Conflict=>return Err("input fanout retention conflict".into())}eligible_stage(store,&stage)?;roots.push(key);pending.clear();Ok(())
 };
 for(source_path,digest)in std::iter::once((path,&entry.source_digest)).chain(entry.dependencies.iter().filter(|(source_path,digest)|source_path.as_path()!=path||**digest!=entry.source_digest).map(|(path,digest)|(path.as_path(),digest))){let payload=serde_json::to_vec(&(source_path,digest)).map_err(|e|e.to_string())?;if payload.len()>32*1024{return Err("include source identity exceeds bound".into());}let key=Key::new(INPUTS,format!("{:x}",Sha256::digest(&payload)));pending.push(Change::Put(key,payload));if pending.len()>=64{flush(&mut pending,&mut roots)?;}}
 pending.push(Change::Put(Key::new(INPUTS,format!("{:x}",Sha256::digest(entry.input_digest))),entry.input_digest.to_vec()));flush(&mut pending,&mut roots)?;
 if roots.len()>1023{return Err("include input fanout exceeds bound".into());}let payload=serde_json::to_vec(&roots).map_err(|e|e.to_string())?;let root=Key::new(INPUTS,format!("{:x}",Sha256::digest(&payload)));
 match outer.write_named_owned(&[Change::Put(root.clone(),payload)],&BTreeMap::from([(root.clone(),roots)]),None).map_err(|e|e.to_string())?{Commit::Applied=>{},Commit::Conflict=>return Err("input root publication conflict".into())}Ok(PublishedInput{root,stage:outer})
}
/// Publish the common small input closure as one bounded transaction in the
/// caller's stage. Larger source inventories keep the bounded fanout writer.
pub(super) fn input_root_into(store:&Store,path:&Path,entry:&DiskEntry,stage:&dm_store::ProducerStage)->Result<Key,PublicationError>{input_root_into_pending(store,path,entry,stage,None)}
fn input_root_into_pending(store:&Store,path:&Path,entry:&DiskEntry,stage:&dm_store::ProducerStage,pending:Option<&mut Pending>)->Result<Key,PublicationError>{
 if entry.dependencies.len()>128{
  let input=input_root_owned(store,path,entry)?;let witnesses=store.witness_many(&[input.root.clone()],4096,None).map_err(|e|e.to_string())?;
  if stage.retain_named(&witnesses,None).map_err(PublicationError::from)?!=Commit::Applied{return Err("input root handoff conflict".into());}
  let root=input.root.clone();input.parent_published(store)?;return Ok(root);
 }
 let mut changes=Vec::new();let mut roots=Vec::new();let mut children=Vec::new();let mut edges=BTreeMap::new();let mut bytes=0usize;
 for(source_path,digest)in std::iter::once((path,&entry.source_digest)).chain(entry.dependencies.iter().filter(|(source_path,digest)|source_path.as_path()!=path||**digest!=entry.source_digest).map(|(path,digest)|(path.as_path(),digest))){
  let payload=serde_json::to_vec(&(source_path,digest)).map_err(|e|e.to_string())?;
  if payload.len()>32*1024{return Err("include source identity exceeds bound".into());}
  bytes=bytes.saturating_add(payload.len()+512);let key=Key::new(INPUTS,format!("{:x}",Sha256::digest(&payload)));children.push(key.clone());changes.push(Change::Put(key,payload));
 }
 let key=Key::new(INPUTS,format!("{:x}",Sha256::digest(entry.input_digest)));children.push(key.clone());changes.push(Change::Put(key,entry.input_digest.to_vec()));
 for group in children.chunks(64){let payload=serde_json::to_vec(group).map_err(|e|e.to_string())?;bytes=bytes.saturating_add(payload.len()+512);let key=Key::new(INPUTS,format!("{:x}",Sha256::digest(&payload)));edges.insert(key.clone(),group.to_vec());roots.push(key.clone());changes.push(Change::Put(key,payload));}
 let payload=serde_json::to_vec(&roots).map_err(|e|e.to_string())?;let root=Key::new(INPUTS,format!("{:x}",Sha256::digest(&payload)));bytes=bytes.saturating_add(payload.len()+512);edges.insert(root.clone(),roots);changes.push(Change::Put(root.clone(),payload));
 // The worst allowed path spelling can exceed the small window. Preserve the
 // streaming fanout path instead of increasing its publication allowance.
 if bytes>2*1024*1024{let input=input_root_owned(store,path,entry)?;let witnesses=store.witness_many(&[input.root.clone()],4096,None).map_err(|e|e.to_string())?;if stage.retain_named(&witnesses,None).map_err(PublicationError::from)?!=Commit::Applied{return Err("input root handoff conflict".into());}let root=input.root.clone();input.parent_published(store)?;return Ok(root);}
 if let Some(pending)=pending{pending.input(changes,edges,stage)?;}else{if stage.write_named_owned(&changes,&edges,None).map_err(PublicationError::from)?!=Commit::Applied{return Err("input closure publication conflict".into());}}
 Ok(root)
}
pub(super) fn publish_owned(store:&Store,path:&Path,entry:&DiskEntry,bytes:&[u8],stage:&dm_store::ProducerStage)->Result<(Vec<u8>,Vec<Key>,Vec<Key>),PublicationError>{
 let mut pending=Pending::new(store,RESULTS)?;let result=publish_pending(store,path,entry,bytes,stage,&mut pending)?;pending.flush(stage)?;Ok(result)
}
pub(super) fn metadata_pending(store:&Store)->Result<Pending,PublicationError>{Pending::new(store,RESULTS)}
pub(super) fn publish_pending(store:&Store,path:&Path,entry:&DiskEntry,bytes:&[u8],stage:&dm_store::ProducerStage,pending:&mut Pending)->Result<(Vec<u8>,Vec<Key>,Vec<Key>),PublicationError>{
 if bytes.len()>PUBLICATION_BYTES{return Err("expansion result exceeds bound".into());}
 let input=input_root_into_pending(store,path,entry,stage,Some(&mut *pending))?;
 let digest:[u8;32]=Sha256::digest(bytes).into();let name=format!("{:x}",Sha256::digest(bytes));
 let mut dependencies=vec![input];if let Some(recipe)=&entry.recipe_transport{dependencies.push(recipe.locator());}
 let records=bytes.chunks(512*1024).enumerate().map(|(ordinal,payload)|QueryResultRecord{key:format!("{name}:{ordinal}"),payload:payload.to_vec(),dependencies:dependencies.clone()}).collect::<Vec<_>>();
 let chunks=records.into_iter().map(|row|pending.row(row,stage)).collect::<Result<Vec<_>,_>>()?;let children=chunks.iter().map(QueryResultDescriptor::locator).collect::<Vec<_>>();let mut header=MAGIC.to_vec();header.extend(serde_json::to_vec(&ResultRoot{version:1,digest,length:bytes.len(),chunks}).map_err(|e|e.to_string())?);if header.len()>32*1024{return Err("include result descriptor exceeds bound".into());}Ok((header,children.clone(),children))
}
pub(super) fn read(store:&Store,bytes:&[u8])->Result<Vec<u8>,String>{
 if !bytes.starts_with(MAGIC){return Ok(bytes.to_vec());}
 if bytes.len()>32*1024{return Err("include result descriptor exceeds bound".into());}
 let root:ResultRoot=serde_json::from_slice(&bytes[MAGIC.len()..]).map_err(|e|e.to_string())?;if root.version!=1||root.length>PUBLICATION_BYTES||root.chunks.len()!=root.length.div_ceil(512*1024){return Err("invalid include result descriptor".into());}
 let results=QueryResults::new(store.clone(),RESULTS).map_err(|e|e.to_string())?;let parts=results.read_many(&root.chunks,512*1024,PUBLICATION_BYTES,None).map_err(|e|e.to_string())?;let mut payload=Vec::with_capacity(root.length);
 for (ordinal,part)in parts.into_iter().enumerate(){let part=part.ok_or("include result chunk missing")?;if part.len()!=(root.length-ordinal*512*1024).min(512*1024){return Err("include result chunk extent mismatch".into());}payload.extend(part);}
 if Sha256::digest(&payload).as_slice()!=root.digest{return Err("include result identity mismatch".into());}Ok(payload)
}
