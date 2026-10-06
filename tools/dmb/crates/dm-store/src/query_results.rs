//! Immutable query bytes using the existing packed transactional ownership graph.
//! Input selectors are producer-owned descriptors; this module adds no validity
//! cache or cross-store transaction. Dependencies participate in result identity.
use super::*;
const LIMIT:usize=8*1024*1024;
const ROW_LIMIT:usize=1024*1024;
#[derive(Clone,Debug,Serialize,Deserialize,Eq,PartialEq)]
pub struct QueryResultDescriptor { key:String,digest:Digest256,dependencies:Digest256,address:String,locator:Key }
impl QueryResultDescriptor {
 pub fn key(&self)->&str{&self.key}
 pub fn digest(&self)->Digest256{self.digest}
 pub fn locator(&self)->Key{self.locator.clone()}
}
pub struct QueryResultRecord {pub key:String,pub payload:Vec<u8>,pub dependencies:Vec<Key>}
#[derive(Clone,Debug)]
pub struct QueryResults {packed:PackedRecords}
fn address(key:&str,digest:Digest256,dependencies:Digest256)->String{let mut hash=Sha256::new();hash.update(b"dm-query-result-v1");hash.update((key.len()as u64).to_le_bytes());hash.update(key.as_bytes());hash.update(digest.as_bytes());hash.update(dependencies.as_bytes());immutable_records::hex(&hash.finalize())}
impl QueryResults {
 pub fn new(store:Store,namespace:impl Into<String>)->io::Result<Self>{Ok(Self{packed:PackedRecords::new(store,namespace)?})}
 /// Locator indexes belong to redb; there is no adapter-owned index cache.
 pub fn retained_index_bytes(&self)->usize{self.packed.retained_index_bytes()}
 pub fn clear_index_cache(&mut self){}
 fn record_charge(record:&QueryResultRecord)->io::Result<usize>{
  if record.key.len()>16*1024||record.payload.len()>ROW_LIMIT||record.dependencies.len()>1023{return Err(io::Error::new(io::ErrorKind::InvalidInput,"query result row exceeds bounds"));}
  let mut charge=record.key.len()+record.payload.len()+256;
  for dependency in &record.dependencies{
   if dependency.namespace.len()>16*1024||dependency.name.len()>16*1024{return Err(io::Error::new(io::ErrorKind::InvalidInput,"query dependency identity exceeds bounds"));}
   charge=charge.saturating_add(dependency.namespace.len()+dependency.name.len()+104);
  }
  if charge>LIMIT{return Err(io::Error::new(io::ErrorKind::InvalidInput,"query result publication exceeds8MiB"));}Ok(charge)
 }
 /// Compute an immutable address for topological batch planning. This does not
 /// publish bytes, retain ownership or license a cache hit. Producers may use
 /// its locator in pending edges; publication succeeds only after Applied.
 pub fn planned_descriptor(&self,record:&QueryResultRecord)->io::Result<QueryResultDescriptor>{
  Self::record_charge(record)?;
  self.descriptor_from_identity(record.key.clone(),Digest256::new(Sha256::digest(&record.payload).into()),&record.dependencies)

 }
 /// Reconstruct canonical transport metadata from an authenticated producer
 /// directory. This does not authenticate payloads, license reuse, or own roots.
 pub fn descriptor_from_identity(&self,key:String,digest:Digest256,dependencies:&[Key])->io::Result<QueryResultDescriptor>{
  if key.len()>16*1024||dependencies.len()>1023{return Err(io::Error::new(io::ErrorKind::InvalidInput,"query identity metadata bound"));}
  let mut metadata=key.len();for dependency in dependencies{metadata=metadata.saturating_add(dependency.namespace.len()+dependency.name.len()+104);if metadata>LIMIT||dependency.namespace.len()>16*1024||dependency.name.len()>16*1024{return Err(io::Error::new(io::ErrorKind::InvalidInput,"query identity dependencies bound"));}}
  let mut encoded_dependencies=dependencies.iter().map(Key::encode).collect::<io::Result<Vec<_>>>()?;encoded_dependencies.sort();encoded_dependencies.dedup();
  let mut hash=Sha256::new();hash.update(b"dm-query-dependencies-v1");hash.update((encoded_dependencies.len()as u64).to_le_bytes());
  for dependency in encoded_dependencies{hash.update((dependency.len()as u64).to_le_bytes());hash.update(dependency.as_bytes());}
  let dependency_digest=Digest256::new(hash.finalize().into());let address=address(&key,digest,dependency_digest);let locator=self.packed.locator_key(&address);
  Ok(QueryResultDescriptor{key,digest,dependencies:dependency_digest,address,locator})
 }
 /// Return addressed descriptors only after the existing packed publication
 /// reports Applied. Roots are retained conservatively until explicitly retired.
 pub fn publish(&self,records:&[QueryResultRecord],cancel:Option<&AtomicBool>)->io::Result<Vec<QueryResultDescriptor>>{
  self.publish_inner(records,None,cancel)
 }
 /// Publish under a transactional producer lease until a complete parent owns
 /// these locators. Existing exact-admitted rows acquire the same protection.
 pub fn publish_owned(&self,records:&[QueryResultRecord],stage:&ProducerStage,cancel:Option<&AtomicBool>)->io::Result<Vec<QueryResultDescriptor>>{
  self.publish_inner(records,Some(stage),cancel)
 }
 fn publish_inner(&self,records:&[QueryResultRecord],stage:Option<&ProducerStage>,cancel:Option<&AtomicBool>)->io::Result<Vec<QueryResultDescriptor>>{
  if records.len()>1024{return Err(io::Error::new(io::ErrorKind::InvalidInput,"query result window exceeds1024"));}
  let mut charge=0usize;let mut edges=BTreeMap::new();let mut descriptors=Vec::with_capacity(records.len());
  for record in records{
   charge=charge.saturating_add(Self::record_charge(record)?);
   if charge>LIMIT{return Err(io::Error::new(io::ErrorKind::InvalidInput,"query result publication exceeds8MiB"));}
   let descriptor=self.planned_descriptor(record)?;
   edges.insert(descriptor.locator(),record.dependencies.clone());descriptors.push(descriptor);
  }
  let rows=descriptors.iter().zip(records).map(|(descriptor,record)|(descriptor.address.as_str(),record.payload.as_slice())).collect::<Vec<_>>();
  let committed=match stage{Some(stage)=>self.packed.write_many_borrowed_owned(&rows,&edges,stage,cancel)?,None=>self.packed.write_many_borrowed_with_external_dependencies(&rows,&edges,cancel)?};
  match committed{Commit::Applied=>Ok(descriptors),Commit::Conflict=>Err(io::Error::new(io::ErrorKind::WouldBlock,"query result publication conflict"))}
 }
 /// Validate transport metadata through the same canonical address gate as reads.
 /// This grants no payload authenticity or ownership; callers must retain an
 /// exact locator witness and authenticate bytes on eventual demand.
 pub fn validate_descriptor(&self,descriptor:&QueryResultDescriptor)->io::Result<()>{
  let metadata=descriptor.key.len().saturating_add(descriptor.address.len()).saturating_add(descriptor.locator.namespace.len()).saturating_add(descriptor.locator.name.len()).saturating_add(128);
  if metadata>LIMIT||descriptor.key.len()>16*1024||descriptor.address.len()!=64||descriptor.address!=address(&descriptor.key,descriptor.digest,descriptor.dependencies)||descriptor.locator!=self.packed.locator_key(&descriptor.address){return Err(invalid_data("invalid addressed query result descriptor"));}Ok(())
 }
 /// Missing addressed rows stay None; located corrupt pages or a mismatched
 /// result digest fail. Consumers decide whether absence permits recomputation.
 pub fn read_many(&self,descriptors:&[QueryResultDescriptor],per_row:usize,total:usize,cancel:Option<&AtomicBool>)->io::Result<Vec<Option<Vec<u8>>>>{
  if descriptors.len()>1024||per_row>ROW_LIMIT||total>LIMIT{return Err(io::Error::new(io::ErrorKind::InvalidInput,"query result read exceeds bounds"));}
  let mut metadata=0usize;let mut keys=Vec::with_capacity(descriptors.len());
  for descriptor in descriptors{metadata=metadata.saturating_add(descriptor.key.len()+descriptor.address.len()+descriptor.locator.namespace.len()+descriptor.locator.name.len()+128);if metadata>LIMIT{return Err(invalid_data("query descriptor metadata bound"));}self.validate_descriptor(descriptor)?;keys.push(descriptor.address.clone());}
  let values=self.packed.read_many(&keys,per_row,total,cancel)?;
  for (descriptor,value)in descriptors.iter().zip(&values){if let Some(value)=value{if Sha256::digest(value).as_slice()!=descriptor.digest.as_bytes(){return Err(invalid_data("query result digest mismatch"));}}}
  Ok(values)
 }
}
