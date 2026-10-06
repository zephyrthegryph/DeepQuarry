//! Producer layout is transport metadata, not a second semantic validity cache.
use super::*;
#[derive(Clone,Debug)]
pub struct ProducerSegments{pub segments:Arc<[dm_syntax::SourceSegment]>}
impl PartialEq for ProducerSegments{
 fn eq(&self,other:&Self)->bool{self.segments.len()==other.segments.len()&&self.segments.iter().zip(other.segments.iter()).all(|(a,b)|a.len==b.len&&a.digest==b.digest&&a.lines==b.lines&&a.non_boundaries==b.non_boundaries)}
}
impl Eq for ProducerSegments{}
#[derive(Clone,Debug,Serialize,Deserialize)]
pub(super) struct PieceLayout{pub len:usize,pub digest:[u8;32],pub lines:Arc<[usize]>,pub non_boundaries:Arc<[usize]>}
impl PieceLayout{
 pub fn from_text(text:&str)->Self{Self{len:text.len(),digest:Sha256::digest(text.as_bytes()).into(),lines:text.match_indices('\n').map(|(at,_)|at+1).collect::<Vec<_>>().into(),non_boundaries:text.bytes().enumerate().filter_map(|(at,byte)|((byte&0xc0)==0x80).then_some(at)).collect::<Vec<_>>().into()}}
 pub fn valid(&self)->bool{self.lines.iter().all(|v|*v>0&&*v<=self.len)&&self.lines.windows(2).all(|v|v[0]<v[1])&&self.non_boundaries.iter().all(|v|*v<self.len)&&self.non_boundaries.windows(2).all(|v|v[0]<v[1])}
 pub fn bytes(&self)->usize{std::mem::size_of::<Self>()+(self.lines.len()+self.non_boundaries.len())*std::mem::size_of::<usize>()+64}
 pub fn segment(&self,text:Arc<str>,backing:Option<Arc<dyn dm_syntax::SegmentBacking>>)->dm_syntax::SourceSegment{dm_syntax::SourceSegment{text,len:self.len,lines:self.lines.clone(),non_boundaries:self.non_boundaries.clone(),digest:self.digest,backing,layout:None}}
}
#[derive(Debug)]
struct AddressedPiece{store:dm_store::Store,descriptor:dm_store::QueryResultDescriptor,pin:dm_store::RootPin}
impl dm_syntax::SegmentBacking for AddressedPiece{
 fn as_any(&self)->&dyn std::any::Any{self}
 fn read(&self,expected_len:usize)->Result<Arc<str>,String>{if expected_len>512*1024{return Err("expanded query piece extent bound".into());}let query=dm_store::QueryResults::new(self.store.clone(),"preprocess-ordered-pieces-v1").map_err(|e|e.to_string())?;let bytes=query.read_many(std::slice::from_ref(&self.descriptor),512*1024,512*1024,None).map_err(|e|e.to_string())?.pop().flatten().ok_or("expanded query piece absent")?;if bytes.len()!=expected_len{return Err("expanded query piece length mismatch".into());}String::from_utf8(bytes).map(Arc::from).map_err(|e|e.to_string())}
 fn resident_bytes(&self)->usize{let locator=self.descriptor.locator();std::mem::size_of::<Self>()+self.descriptor.key().len()+locator.namespace.len()+locator.name.len()+self.pin.retained_bytes()+512}
}
pub(super) fn addressed(layout:&PieceLayout,text:Arc<str>,descriptor:&dm_store::QueryResultDescriptor,store:&dm_store::Store,pin:&dm_store::RootPin)->dm_syntax::SourceSegment{layout.segment(text,Some(Arc::new(AddressedPiece{store:store.clone(),descriptor:descriptor.clone(),pin:pin.clone()})))}
pub(super) fn owned_piece(segment:&dm_syntax::SourceSegment,store:&dm_store::Store)->Option<dm_store::QueryResultDescriptor>{
 let backing=segment.backing.as_ref()?.as_any().downcast_ref::<AddressedPiece>()?;
 if !backing.store.same_store(store)||segment.len>512*1024||segment.digest!=*backing.descriptor.digest().as_bytes(){return None;}
 Some(backing.descriptor.clone())
}
pub(super) fn layout(segment:&dm_syntax::SourceSegment)->PieceLayout{PieceLayout{len:segment.len,digest:segment.digest,lines:Arc::clone(&segment.lines),non_boundaries:Arc::clone(&segment.non_boundaries)}}

/// Persisted transport ownership lives in the source store. Legacy bridges
/// remain protected; v2 transfers hold pins until the local head is accepted,
/// then advance stable source-store scopes. This is not a cross-store transaction.
#[derive(Clone,Debug,Serialize,Deserialize)]
pub struct PreparedPiece {database:PathBuf,root:dm_store::Key,descriptor:dm_store::QueryResultDescriptor,#[serde(default)]transport_version:u8,#[serde(default)]directory:Option<dm_store::Key>}
const PREPARED_ROOTS:&str="prepared-expansion-source-roots-v1";
const TRANSFER_GROUPS:&str="prepared-expansion-source-groups-v2";
const TRANSFER_DIRECTORIES:&str="prepared-expansion-source-directories-v2";
const TRANSFER_SCOPES:&str="prepared-expansion-source-scopes-v2";
const TRANSFER_BYTES:usize=8*1024*1024;
struct TransferStore{publisher:dm_store::ScopedRootPublisher,root:dm_store::ReadWitness,pin:dm_store::RootPin,old_pin:Option<dm_store::RootPin>}
pub struct PreparedTransfer{receipts:Vec<Option<PreparedPiece>>,stores:Vec<TransferStore>,clears:Vec<(dm_store::ScopedRootPublisher,dm_store::RootPin)>,scope:String,bytes:usize}
impl PreparedPiece{
 fn retained_bytes(&self)->usize{let locator=self.descriptor.locator();self.database.as_os_str().len()*2+self.root.namespace.capacity()+self.root.name.capacity()+self.descriptor.key().len()+locator.namespace.len()+locator.name.len()+128+self.directory.as_ref().map_or(0,|key|key.namespace.capacity()+key.name.capacity())}
}
impl PreparedTransfer{
 pub fn receipts(&self)->&[Option<PreparedPiece>]{&self.receipts}
 pub fn retained_bytes(&self)->usize{self.bytes}
 /// Queue only previously accepted v2 stores absent from the new foreign set.
 /// Their source scopes remain owned until the local head publication succeeds.
 pub fn reconcile_previous(&mut self,previous:&[dm_store::RootPin])->Result<(),String>{
  for pin in previous{
   if pin.root().namespace!=TRANSFER_DIRECTORIES{continue;}
   if self.stores.iter().any(|store|store.pin.database_path()==pin.database_path())||self.clears.iter().any(|(_,old)|old.database_path()==pin.database_path()){continue;}
   let store=pin.cache_factory().open(pin.database_path()).map_err(|e|e.to_string())?;
   let publisher=dm_store::ScopedRootPublisher::new(store,TRANSFER_SCOPES,&self.scope).map_err(|e|e.to_string())?;
   let backing=if self.clears.len()==self.clears.capacity(){self.clears.capacity().max(4)*std::mem::size_of::<(dm_store::ScopedRootPublisher,dm_store::RootPin)>()}else{0};
   let added=publisher.retained_bytes()+pin.retained_bytes()+backing;
   if self.bytes.saturating_add(added)>TRANSFER_BYTES{return Err("prepared source previous frontier metadata extent".into());}
   self.bytes+=publisher.retained_bytes()+pin.retained_bytes();let capacity=self.clears.capacity();self.clears.push((publisher,pin.clone()));self.bytes+=(self.clears.capacity()-capacity)*std::mem::size_of::<(dm_store::ScopedRootPublisher,dm_store::RootPin)>();
  }Ok(())
 }
 /// Call only after the local prepared head owns these receipts. This is a
 /// cross-store handoff, not an atomic commit across the two databases.
 pub fn accept(self)->Result<Vec<dm_store::RootPin>,String>{
  let mut pins=Vec::with_capacity(self.stores.len());
  for mut store in self.stores{let pin=store.publisher.publish(&store.root,None).map_err(|e|e.to_string())?;pins.push(pin);drop(store.old_pin);}
  for(mut publisher,previous)in self.clears{publisher.clear(None).map_err(|e|e.to_string())?;drop(previous);}
  Ok(pins)
 }
}
fn transfer_applied(commit:dm_store::Commit)->Result<(),String>{if commit==dm_store::Commit::Applied{Ok(())}else{Err("prepared source transfer conflict".into())}}
pub fn begin_prepared_transfer(segments:&[dm_syntax::SourceSegment],scope:&str)->Result<PreparedTransfer,String>{
 if scope.len()>1024*1024{return Err("prepared source scope extent".into());}
 let mut transfer=PreparedTransfer{receipts:vec![None;segments.len()],stores:Vec::new(),clears:Vec::new(),scope:scope.to_owned(),bytes:0};
 transfer.bytes=std::mem::size_of::<PreparedTransfer>()+transfer.scope.capacity()+transfer.receipts.capacity()*std::mem::size_of::<Option<PreparedPiece>>();
 if segments.len()>16384{return Ok(transfer);}
 let mut groups:BTreeMap<PathBuf,Vec<(usize,&AddressedPiece)>>=BTreeMap::new();let mut grouping_bytes=0usize;
 for(index,segment)in segments.iter().enumerate(){
  let Some(backing)=segment.backing.as_ref().and_then(|value|value.as_any().downcast_ref::<AddressedPiece>())else{continue};
  if segment.len>512*1024||segment.digest!=*backing.descriptor.digest().as_bytes(){continue;}
  let database=backing.store.database_path();let added=32+if groups.contains_key(database){0}else{database.as_os_str().len()*2+128};
  if database.as_os_str().len()>16384||transfer.retained_bytes().saturating_add(grouping_bytes).saturating_add(added)>TRANSFER_BYTES{continue;}
  grouping_bytes+=added;groups.entry(database.to_path_buf()).or_default().push((index,backing));
 }
 for(database,entries)in groups{
  let added=entries.iter().map(|(_,backing)|{let locator=backing.descriptor.locator();database.as_os_str().len()*2+backing.descriptor.key().len()+locator.namespace.len()+locator.name.len()+512}).sum::<usize>()+16*1024+if transfer.stores.len()==transfer.stores.capacity(){transfer.stores.capacity().max(4)*std::mem::size_of::<TransferStore>()}else{0};
  if transfer.retained_bytes().saturating_add(added)>TRANSFER_BYTES{continue;} // bounded ordinary CAS fallback
  let store=&entries[0].1.store;let query=dm_store::QueryResults::new(store.clone(),"preprocess-ordered-pieces-v1").map_err(|e|e.to_string())?;
  let publisher=dm_store::ScopedRootPublisher::new(store.clone(),TRANSFER_SCOPES,scope).map_err(|e|e.to_string())?;
  let old_pin=publisher.pin_current(None).map_err(|e|e.to_string())?;let stage=store.begin_producer_stage(None).map_err(|e|e.to_string())?;
  let mut roots=Vec::new();let mut assignments=Vec::new();
  for group in entries.chunks(512){
   let local=store.begin_producer_stage(None).map_err(|e|e.to_string())?;
   for(_,backing)in group{if !backing.store.same_store(store){return Err("prepared source transfer mixed store".into());}query.validate_descriptor(&backing.descriptor).map_err(|e|e.to_string())?;}
   let descriptors=group.iter().map(|(_,backing)|backing.descriptor.clone()).collect::<Vec<_>>();let children=descriptors.iter().map(|row|row.locator()).collect::<Vec<_>>();
   let witnesses=store.witness_many(&children,2*1024*1024,None).map_err(|e|e.to_string())?;transfer_applied(local.retain_named(&witnesses,None).map_err(|e|e.to_string())?)?;
   let mut bytes=dm_store::BoundedBytes::new(1024*1024);serde_json::to_writer(&mut bytes,&descriptors).map_err(|e|e.to_string())?;let bytes=bytes.into_inner();
   let root=dm_store::Key::new(TRANSFER_GROUPS,format!("{:x}",Sha256::digest(&bytes)));let witness=dm_store::ReadWitness{key:root.clone(),value_digest:Some(root.name.clone())};
   transfer_applied(local.write_named_borrowed(&[(&root,bytes.as_slice())],&BTreeMap::from([(root.clone(),children)]),None).map_err(|e|e.to_string())?)?;
   transfer_applied(stage.retain_named(std::slice::from_ref(&witness),None).map_err(|e|e.to_string())?)?;
   transfer_applied(store.mark_retirable_roots(std::slice::from_ref(&witness),None).map_err(|e|e.to_string())?)?;
   for(index,backing)in group{assignments.push((*index,root.clone(),backing.descriptor.clone()));}roots.push(root);
  }
  if roots.len()>32{return Err("prepared source directory extent".into());}
  let mut bytes=dm_store::BoundedBytes::new(128*1024);serde_json::to_writer(&mut bytes,&roots).map_err(|e|e.to_string())?;let bytes=bytes.into_inner();
  let root=dm_store::Key::new(TRANSFER_DIRECTORIES,format!("{:x}",Sha256::digest(&bytes)));let witness=dm_store::ReadWitness{key:root.clone(),value_digest:Some(root.name.clone())};
  transfer_applied(stage.write_named_borrowed(&[(&root,bytes.as_slice())],&BTreeMap::from([(root.clone(),roots)]),None).map_err(|e|e.to_string())?)?;
  let pin=store.pin_named_root(&witness,None).map_err(|e|e.to_string())?;transfer_applied(store.mark_retirable_roots(std::slice::from_ref(&witness),None).map_err(|e|e.to_string())?)?;
  for(index,group,descriptor)in assignments{let receipt=PreparedPiece{database:database.clone(),root:group,descriptor,transport_version:2,directory:Some(root.clone())};transfer.bytes+=receipt.retained_bytes();transfer.receipts[index]=Some(receipt);}
  transfer.bytes+=publisher.retained_bytes()+pin.retained_bytes()+old_pin.as_ref().map_or(0,dm_store::RootPin::retained_bytes)+witness.key.namespace.capacity()+witness.key.name.capacity()+witness.value_digest.as_ref().map_or(0,String::capacity);
  let previous_capacity=transfer.stores.capacity();transfer.stores.push(TransferStore{publisher,root:witness,pin,old_pin});transfer.bytes+=(transfer.stores.capacity()-previous_capacity)*std::mem::size_of::<TransferStore>();
  if transfer.retained_bytes()>TRANSFER_BYTES{return Err("prepared source transfer metadata extent".into());}
 }
 if std::env::var_os("DM_BUILD_TRACE").is_some(){eprintln!("DM_BUILD_TRACE prepared source v2 transfer: pieces={} stores={} metadata={}",transfer.receipts.iter().filter(|row|row.is_some()).count(),transfer.stores.len(),transfer.retained_bytes());}
 Ok(transfer)
}
struct PreparedDescriptors(Vec<dm_store::QueryResultDescriptor>);
impl<'de> Deserialize<'de> for PreparedDescriptors{
 fn deserialize<D:serde::Deserializer<'de>>(decoder:D)->Result<Self,D::Error>{
  struct Visitor;
  impl<'de> serde::de::Visitor<'de> for Visitor{
   type Value=PreparedDescriptors;
   fn expecting(&self,f:&mut std::fmt::Formatter)->std::fmt::Result{f.write_str("at most512 prepared descriptors")}
   fn visit_seq<A:serde::de::SeqAccess<'de>>(self,mut rows:A)->Result<Self::Value,A::Error>{
    let mut result=Vec::new();
    while let Some(value)=rows.next_element::<dm_store::QueryResultDescriptor>()?{
     if result.len()==512{return Err(serde::de::Error::custom("prepared source root fanout"));}result.push(value);
    }Ok(PreparedDescriptors(result))
   }
  }decoder.deserialize_seq(Visitor)
 }
}
struct PreparedGroups(Vec<dm_store::Key>);
impl<'de> Deserialize<'de> for PreparedGroups{
 fn deserialize<D:serde::Deserializer<'de>>(decoder:D)->Result<Self,D::Error>{
  struct Visitor;impl<'de> serde::de::Visitor<'de> for Visitor{
   type Value=PreparedGroups;
   fn expecting(&self,f:&mut std::fmt::Formatter)->std::fmt::Result{f.write_str("at most32 prepared source groups")}
   fn visit_seq<A:serde::de::SeqAccess<'de>>(self,mut rows:A)->Result<Self::Value,A::Error>{let mut groups=Vec::new();while let Some(key)=rows.next_element::<dm_store::Key>()?{if groups.len()==32{return Err(serde::de::Error::custom("prepared source directory fanout"));}groups.push(key);}Ok(PreparedGroups(groups))}
  }decoder.deserialize_seq(Visitor)
 }
}
fn prepared_key(key:&dm_store::Key,namespace:&str)->bool{key.namespace==namespace&&key.name.len()==64&&key.name.bytes().all(|byte|byte.is_ascii_hexdigit())}
pub fn restore_prepared_segments(receipts:&[Option<PreparedPiece>],segments:&mut[dm_syntax::SourceSegment])->Result<(),String>{restore_prepared_segments_owned(receipts,segments).map(drop)}
pub fn restore_prepared_segments_owned(receipts:&[Option<PreparedPiece>],segments:&mut[dm_syntax::SourceSegment])->Result<Vec<dm_store::RootPin>,String>{restore_prepared_segments_owned_with_factory(receipts,segments,dm_store::CacheStoreFactory::compatible())}
pub fn restore_prepared_segments_owned_with_factory(receipts:&[Option<PreparedPiece>],segments:&mut[dm_syntax::SourceSegment],factory:dm_store::CacheStoreFactory)->Result<Vec<dm_store::RootPin>,String>{
 if receipts.len()!=segments.len()||receipts.len()>16384{return Err("prepared source receipt extent".into());}
 let mut roots:BTreeMap<(PathBuf,dm_store::Key),(dm_store::Store,dm_store::RootPin,Vec<dm_store::QueryResultDescriptor>)>=BTreeMap::new();
 let mut directories:BTreeMap<(PathBuf,dm_store::Key),(dm_store::Store,dm_store::RootPin,Vec<dm_store::Key>)>=BTreeMap::new();let mut metadata=0usize;
 for(receipt,segment)in receipts.iter().zip(segments.iter_mut()){let Some(receipt)=receipt else{continue};
  let owned=match receipt.transport_version{0|1 if receipt.directory.is_none()=>false,2 if receipt.directory.is_some()=>true,_=>return Err("prepared source transport version".into())};
  if !prepared_key(&receipt.root,if owned{TRANSFER_GROUPS}else{PREPARED_ROOTS})||segment.len>512*1024||segment.digest!=*receipt.descriptor.digest().as_bytes()||receipt.database.as_os_str().len()>16384{return Err("prepared source receipt identity".into());}
  let identity=(receipt.database.clone(),receipt.root.clone());
  if !roots.contains_key(&identity){
   let (store,pin)=if owned{
    let directory=receipt.directory.as_ref().unwrap();if !prepared_key(directory,TRANSFER_DIRECTORIES){return Err("prepared source directory identity".into());}
    let directory_identity=(receipt.database.clone(),directory.clone());
    if !directories.contains_key(&directory_identity){
     let store=factory.open(&receipt.database).map_err(|e|e.to_string())?;
     let witnesses=store.witness_many(std::slice::from_ref(directory),64*1024,None).map_err(|e|e.to_string())?;
     // An old collectible directory may be gone: caller rejects this optional
     // prepared cache and executes current source preparation instead.
     let pin=store.pin_named_root(&witnesses[0],None).map_err(|e|e.to_string())?;
     let read=store.read_many_bounded(std::slice::from_ref(directory),128*1024,128*1024,None).map_err(|e|e.to_string())?;
     let bytes=read.values[0].as_ref().ok_or("prepared source directory absent")?;
     if format!("{:x}",Sha256::digest(bytes))!=directory.name{return Err("prepared source directory digest".into());}
     let groups=serde_json::from_slice::<PreparedGroups>(bytes).map_err(|e|e.to_string())?.0;
     if groups.iter().any(|key|!prepared_key(key,TRANSFER_GROUPS)){return Err("prepared source directory member".into());}
     metadata=metadata.saturating_add(pin.retained_bytes()+receipt.database.as_os_str().len()*2+groups.capacity()*std::mem::size_of::<dm_store::Key>()+groups.iter().map(|key|key.namespace.capacity()+key.name.capacity()).sum::<usize>()+256);
     if metadata>TRANSFER_BYTES{return Err("prepared source restore metadata extent".into());}
     directories.insert(directory_identity.clone(),(store,pin,groups));
    }
    let(store,pin,groups)=&directories[&directory_identity];if !groups.contains(&receipt.root){return Err("prepared source group not owned".into());}(store.clone(),pin.clone())
   }else{
    let store=factory.open(&receipt.database).map_err(|e|e.to_string())?;let witnesses=store.witness_many(std::slice::from_ref(&receipt.root),64*1024,None).map_err(|e|e.to_string())?;
    let pin=store.pin_named_root(&witnesses[0],None).map_err(|e|e.to_string())?;metadata=metadata.saturating_add(pin.retained_bytes());(store,pin)
   };
   let read=store.read_many_bounded(std::slice::from_ref(&receipt.root),1024*1024,1024*1024,None).map_err(|e|e.to_string())?;
   let bytes=read.values[0].as_ref().ok_or("prepared source group absent")?;
   if format!("{:x}",Sha256::digest(bytes))!=receipt.root.name{return Err("prepared source group digest".into());}
   let descriptors=serde_json::from_slice::<PreparedDescriptors>(bytes).map_err(|e|e.to_string())?.0;
   let query=dm_store::QueryResults::new(store.clone(),"preprocess-ordered-pieces-v1").map_err(|e|e.to_string())?;
   for descriptor in &descriptors{query.validate_descriptor(descriptor).map_err(|e|e.to_string())?;let key=descriptor.locator();metadata=metadata.saturating_add(descriptor.key().len()+key.namespace.len()+key.name.len()+128);}
   metadata=metadata.saturating_add(descriptors.capacity()*std::mem::size_of::<dm_store::QueryResultDescriptor>()+receipt.database.as_os_str().len()*2+receipt.root.namespace.capacity()+receipt.root.name.capacity()+256);
   if metadata>TRANSFER_BYTES{return Err("prepared source restore metadata extent".into());}
   roots.insert(identity.clone(),(store,pin,descriptors));
  }
  let(store,pin,descriptors)=&roots[&identity];
  let query=dm_store::QueryResults::new(store.clone(),"preprocess-ordered-pieces-v1").map_err(|e|e.to_string())?;query.validate_descriptor(&receipt.descriptor).map_err(|e|e.to_string())?;
  if !descriptors.iter().any(|value|value.locator()==receipt.descriptor.locator()&&value.key()==receipt.descriptor.key()&&value.digest()==receipt.descriptor.digest()){return Err("prepared source descriptor not owned".into());}
  segment.backing=Some(Arc::new(AddressedPiece{store:store.clone(),descriptor:receipt.descriptor.clone(),pin:pin.clone()}));
 }
 Ok(directories.into_values().map(|(_,pin,_)|pin).collect())
}
