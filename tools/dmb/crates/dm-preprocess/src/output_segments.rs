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
