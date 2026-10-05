//! Immutable addressed prefix plus current resident append rows.
//! Logical IDs remain dense; returned values own their bounded read leases.
use byond_dmb::dmb::DmString;
use std::{io,sync::{Arc,OnceLock}};
use crate::string_snapshot::{StringReader,StringRow,StringValue,AddressedStrings};
#[derive(Clone,Default)]
pub struct StringObjectTable{prefix:Option<Arc<StringReader>>,rows:Vec<DmString>,account:Arc<crate::retained_memory::AllocationAccount>,physical_identity:OnceLock<[u8;32]>,total:OnceLock<Option<usize>>,lookup:OnceLock<crate::string_lookup::LookupView>}
impl StringObjectTable{
 pub fn from_rows(rows:Vec<DmString>)->Self{Self{rows,..Default::default()}}
 pub fn addressed(store:dm_store::Store,handle:AddressedStrings)->io::Result<Self>{Ok(Self{prefix:Some(Arc::new(StringReader::open(store,handle)?)),..Default::default()})}
 pub fn lookup_view(&self)->io::Result<crate::string_lookup::LookupView>{if let Some(view)=self.lookup.get(){return Ok(view.clone());}let view=crate::string_lookup::LookupView::new(self.prefix.clone(),&self.rows)?;let _=self.lookup.set(view);Ok(self.lookup.get().expect("initialized lookup").clone())}
 /// Full physical source proof includes native long-string framing, unlike
 /// the byte-only equality lookup identity. The pinned directory authenticates
 /// all prefix rows; appended rows contribute their actual content SHA/framing.
 pub(crate) fn source_identity(&self)->io::Result<[u8;32]>{
  if let Some(value)=self.physical_identity.get(){return Ok(*value);}
  let mut hash=crate::source_identity::SourceHash::new(b"physical-string-source-context-v1");
  hash.part(&self.len())?;
  match &self.prefix{Some(prefix)=>hash.part(&(1u8,prefix.handle()))?,None=>hash.part(&0u8)?,}
  for row in &self.rows{hash.part(&(row.data.content_digest(),row.long_chunks))?;}
  let value=hash.finish();let _=self.physical_identity.set(value);Ok(value)
 }
 pub fn total_bytes(&self)->io::Result<Option<usize>>{let suffix=*self.total.get_or_init(||crate::string_snapshot::encoded_total(&self.rows).ok());let Some(suffix)=suffix else{return Err(io::Error::new(io::ErrorKind::InvalidData,"string total overflow"))};let prefix=match &self.prefix{Some(prefix)=>match prefix.total_bytes(){Some(total)=>total,None=>return Ok(None)},None=>0};prefix.checked_add(suffix).map(Some).ok_or_else(||io::Error::new(io::ErrorKind::InvalidData,"string total overflow"))}
 pub fn len(&self)->usize{self.prefix.as_ref().map_or(0,|prefix|prefix.len())+self.rows.len()}
 pub fn is_empty(&self)->bool{self.len()==0}
 pub fn addressed_prefix(&self)->Option<&Arc<StringReader>>{self.prefix.as_ref()}
 pub fn row(&self,index:usize)->io::Result<StringRow>{let base=self.prefix.as_ref().map_or(0,|prefix|prefix.len());if index<base{return self.prefix.as_ref().expect("prefix extent").row(index);}let row=self.rows.get(index-base).ok_or_else(||io::Error::new(io::ErrorKind::InvalidInput,"string row out of bounds"))?;Ok(StringRow::resident(row.clone(),&self.account))}
 pub fn value(&self,id:u32)->io::Result<Option<StringValue>>{if id as usize>=self.len(){return Ok(None);}self.row(id as usize).map(|row|Some(row.value()))}
 pub fn publish(&self,store:&dm_store::Store)->io::Result<(AddressedStrings,dm_store::ProducerStage)>{if let Some(prefix)=&self.prefix{prefix.publish_append_in(store,&self.rows)}else{crate::string_snapshot::publish(store,&self.rows)}}
 pub fn appended_rows(&self,start:usize)->Option<&[DmString]>{let base=self.prefix.as_ref().map_or(0,|prefix|prefix.len());if start<base||start>self.len(){return None;}Some(&self.rows[start-base..])}
 pub fn same_prefix_as(&self,other:&Self)->bool{let base=self.prefix.as_ref().map_or(0,|prefix|prefix.len());if base!=other.prefix.as_ref().map_or(0,|prefix|prefix.len()){return false;}let same=match (&self.prefix,&other.prefix){(None,None)=>true,(Some(a),Some(b))=>Arc::ptr_eq(a,b)||a.handle().ownership_key()==b.handle().ownership_key(),_=>false};same&&self.rows.len()>=other.rows.len()&&self.rows[..other.rows.len()]==other.rows}
 pub fn resident_bytes(&self)->usize{let mut ledger=crate::retained_memory::RetainedMemoryLedger::default();self.charge_retained(&mut ledger);ledger.bytes()}
 pub fn push(&mut self,row:DmString){self.physical_identity.take();if let Some(total)=self.total.get_mut(){*total=total.and_then(|n|n.checked_add(row.data.len())).and_then(|n|n.checked_add(1));}let id=self.len() as u32;if let Some(view)=self.lookup.get_mut(){view.append_shared(row.data.clone(),id).expect("dense string producer append order");}self.rows.push(row);}
 pub fn extend(&mut self,rows:&[DmString]){for row in rows{self.push(row.clone());}}
 pub fn range(&self,start:usize,end:usize)->io::Result<Vec<DmString>>{if start>end||end>self.len()||end-start>1024{return Err(io::Error::new(io::ErrorKind::InvalidInput,"string range shape"));}(start..end).map(|index|self.row(index).map(|row|row.row().clone())).collect()}
 pub fn prepare_window(&self,start:usize,max_rows:usize)->io::Result<usize>{if max_rows==0||start>=self.len(){return Err(io::Error::new(io::ErrorKind::InvalidInput,"string window shape"));}let base=self.prefix.as_ref().map_or(0,|prefix|prefix.len());if start<base{return self.prefix.as_ref().expect("prefix extent").prepare_window(start,max_rows);}let mut end=start;let mut bytes=0usize;while end<self.len()&&end-start<max_rows{let size=self.rows[end-base].data.len();if end>start&&bytes.saturating_add(size)>1024*1024{break;}bytes=bytes.saturating_add(size);end+=1;}Ok(end)}
 pub fn materialize(&self)->io::Result<Vec<DmString>>{let mut rows=self.prefix.as_ref().map(|prefix|prefix.hydrate()).transpose()?.unwrap_or_default();rows.extend_from_slice(&self.rows);Ok(rows)}
 pub fn materialize_mut(&mut self)->io::Result<&mut Vec<DmString>>{self.physical_identity.take();self.lookup.take();self.total.take();if self.prefix.is_some(){self.rows=self.materialize()?;self.prefix=None;}Ok(&mut self.rows)}
 /// Explicit resident native adapter. Demand consumers must use fallible owned
 /// reads instead; a lazy table cannot lend an evictable payload indefinitely.
 pub fn resident_rows(&self)->&Vec<DmString>{assert!(self.prefix.is_none(),"borrowed string compatibility requires explicit materialization");&self.rows}
 pub fn charge_retained(&self,ledger:&mut crate::retained_memory::RetainedMemoryLedger){if let Some(view)=self.lookup.get(){view.charge_retained(ledger);}if let Some(prefix)=&self.prefix{prefix.charge_retained(ledger);}self.account.charge(ledger);ledger.add_shared(self.rows.as_ptr(),self.rows.capacity()*std::mem::size_of::<DmString>());for row in &self.rows{let(ptr,bytes)=row.data.allocation();ledger.add_shared(ptr,bytes);}}
}
