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
 pub fn segment(&self,text:Arc<str>,backing:Option<Arc<dyn dm_syntax::SegmentBacking>>)->dm_syntax::SourceSegment{dm_syntax::SourceSegment{text,len:self.len,lines:self.lines.clone(),non_boundaries:self.non_boundaries.clone(),digest:self.digest,backing}}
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

/// Persisted transport ownership lives in the source store. Cross-store bridge
/// roots remain protected until a cross-store retirement protocol exists.
#[derive(Clone,Debug,Serialize,Deserialize)]
pub struct PreparedPiece {database:PathBuf,root:dm_store::Key,descriptor:dm_store::QueryResultDescriptor}
const PREPARED_ROOTS:&str="prepared-expansion-source-roots-v1";
pub fn retain_prepared_segments(segments:&[dm_syntax::SourceSegment])->Result<Vec<Option<PreparedPiece>>,String>{
 if segments.len()>16384{return Ok(vec![None;segments.len()]);}
 let mut result=vec![None;segments.len()];let mut groups:BTreeMap<PathBuf,Vec<(usize,&AddressedPiece)>>=BTreeMap::new();
 for(index,segment)in segments.iter().enumerate(){
  let Some(backing)=segment.backing.as_ref().and_then(|v|v.as_any().downcast_ref::<AddressedPiece>())else{continue};
  if segment.len>512*1024||segment.digest!=*backing.descriptor.digest().as_bytes(){continue;}
  groups.entry(backing.store.database_path().to_path_buf()).or_default().push((index,backing));
 }
 for(database,entries)in groups{for group in entries.chunks(512){
  let metadata=group.iter().map(|(_,v)|{let key=v.descriptor.locator();v.descriptor.key().len()+key.namespace.len()+key.name.len()+512}).sum::<usize>();
  if metadata>1024*1024||database.as_os_str().len()>16384{continue;} // ordinary CAS fallback before descriptor allocation
  let store=&group[0].1.store;let stage=store.begin_producer_stage(None).map_err(|e|e.to_string())?;
  let descriptors=group.iter().map(|(_,v)|v.descriptor.clone()).collect::<Vec<_>>();
  let children=descriptors.iter().map(|v|v.locator()).collect::<Vec<_>>();
  let witnesses=store.witness_many(&children,2*1024*1024,None).map_err(|e|e.to_string())?;
  if !matches!(stage.retain_named(&witnesses,None).map_err(|e|e.to_string())?,dm_store::Commit::Applied){return Err("prepared source ownership conflict".into());}
  let bytes=serde_json::to_vec(&descriptors).map_err(|e|e.to_string())?;
  if bytes.len()>1024*1024{return Err("prepared source root metadata bound".into());}
  let key=dm_store::Key::new(PREPARED_ROOTS,format!("{:x}",Sha256::digest(&bytes)));
  let dependencies=BTreeMap::from([(key.clone(),children)]);
  if !matches!(stage.write_named_owned(&[dm_store::Change::Put(key.clone(),bytes)],&dependencies,None).map_err(|e|e.to_string())?,dm_store::Commit::Applied){return Err("prepared source root publication conflict".into());}
  // Intentionally not eligible: another store owns the manifest reference.
  for(index,backing)in group{result[*index]=Some(PreparedPiece{database:database.clone(),root:key.clone(),descriptor:backing.descriptor.clone()});}
 }}Ok(result)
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
pub fn restore_prepared_segments(receipts:&[Option<PreparedPiece>],segments:&mut[dm_syntax::SourceSegment])->Result<(),String>{
 if receipts.len()!=segments.len()||receipts.len()>16384{return Err("prepared source receipt extent".into());}
 let mut roots:BTreeMap<(PathBuf,dm_store::Key),(dm_store::Store,dm_store::RootPin,Vec<dm_store::QueryResultDescriptor>)>=BTreeMap::new();
 for(receipt,segment)in receipts.iter().zip(segments.iter_mut()){let Some(receipt)=receipt else{continue};
  if receipt.root.namespace!=PREPARED_ROOTS||receipt.root.name.len()!=64||segment.len>512*1024||segment.digest!=*receipt.descriptor.digest().as_bytes(){return Err("prepared source receipt identity".into());}
  let identity=(receipt.database.clone(),receipt.root.clone());
  if !roots.contains_key(&identity){
   let store=dm_store::Store::open(&receipt.database).map_err(|e|e.to_string())?;
   let witnesses=store.witness_many(std::slice::from_ref(&receipt.root),64*1024,None).map_err(|e|e.to_string())?;
   let pin=store.pin_named_root(&witnesses[0],None).map_err(|e|e.to_string())?;
   let read=store.read_many_bounded(std::slice::from_ref(&receipt.root),1024*1024,1024*1024,None).map_err(|e|e.to_string())?;
   let bytes=read.values[0].as_ref().ok_or("prepared source root absent")?;
   if format!("{:x}",Sha256::digest(bytes))!=receipt.root.name{return Err("prepared source root digest".into());}
   let descriptors=serde_json::from_slice::<PreparedDescriptors>(bytes).map_err(|e|e.to_string())?.0;
   if descriptors.len()>512{return Err("prepared source root fanout".into());}
   roots.insert(identity.clone(),(store,pin,descriptors));
  }
  let(store,pin,descriptors)=&roots[&identity];
  if !descriptors.iter().any(|v|v.locator()==receipt.descriptor.locator()&&v.key()==receipt.descriptor.key()&&v.digest()==receipt.descriptor.digest()){return Err("prepared source descriptor not owned".into());}
  segment.backing=Some(Arc::new(AddressedPiece{store:store.clone(),descriptor:receipt.descriptor.clone(),pin:pin.clone()}));
 }
 Ok(())
}
