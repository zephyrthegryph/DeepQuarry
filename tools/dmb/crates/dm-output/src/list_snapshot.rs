//! Immutable list-handle chunks under one pinned common-store directory.
//! Code payloads retain their existing external-store protection policy.
use std::{io,sync::{Arc,Mutex}};
use serde::{Serialize,Deserialize};
use sha2::{Digest,Sha256};
use dm_store::{Store,QueryResults,QueryResultRecord,QueryResultDescriptor,ProducerStage,Key,Commit};
use crate::wire_image::VerifiedCodeHandle;
const RESULTS:&str="physical-list-directory-v1";
const MAX:usize=1024*1024;
const CHUNKS:usize=8192;
fn invalid(message:&str)->io::Error{io::Error::new(io::ErrorKind::InvalidData,message)}
fn applied(commit:Commit)->io::Result<()>{if commit==Commit::Applied{Ok(())}else{Err(io::Error::new(io::ErrorKind::WouldBlock,"list snapshot ownership changed"))}}
#[derive(Clone,Serialize,Deserialize)]
pub(crate) struct Handle{version:u8,count:usize,width:usize,words:usize,bytes:usize,root:QueryResultDescriptor}
impl Handle{pub(crate) fn ownership_key(&self)->Key{self.root.locator()}}
#[derive(Clone,Serialize,Deserialize)]
pub(crate) struct Chunk{pub(crate) count:usize,#[serde(deserialize_with="bounded_counts")]pub(crate) words:Vec<u16>,pub(crate) result:QueryResultDescriptor,#[serde(skip)]origin:Option<(Arc<PageOrigin>,usize)>}
// Runtime capability issued only by authenticated page decode. It is not a caller hint.
struct PageOrigin{owner:Arc<()>,page:PageRef,rows:Vec<Chunk>,bytes:usize}
pub(crate) struct PageProof{origin:Arc<PageOrigin>}
impl Chunk{
 pub(crate) fn page_start_extent(&self)->Option<usize>{self.origin.as_ref().and_then(|(origin,index)|(*index==0).then_some(origin.rows.len()))}
 pub(crate) fn origin_charge(&self,ledger:&mut crate::retained_memory::RetainedMemoryLedger){if let Some((origin,_))=&self.origin{ledger.add_shared(Arc::as_ptr(origin),origin.bytes);}}
 pub(crate) fn origin_allocation(&self)->Option<(*const (),usize)>{self.origin.as_ref().map(|(origin,_)|(Arc::as_ptr(origin).cast(),origin.bytes))}
 fn same_source(&self,other:&Self)->bool{self.count==other.count&&self.words==other.words&&self.result.locator()==other.result.locator()&&self.result.digest()==other.result.digest()&&self.result.key()==other.result.key()}
}
#[derive(Clone,Serialize,Deserialize)]struct PageRef{count:usize,words:usize,chunks:usize,result:QueryResultDescriptor}
#[derive(Serialize,Deserialize)]struct Head{version:u8,count:usize,width:usize,words:usize,bytes:usize,#[serde(deserialize_with="bounded_pages")]pages:Vec<PageRef>}
#[derive(Serialize,Deserialize)]struct Page(#[serde(deserialize_with="bounded_chunks")]Vec<Chunk>);
#[derive(Serialize,Deserialize)]struct Payload(#[serde(deserialize_with="bounded_rows")]Vec<VerifiedCodeHandle>);
fn bounded<'de,D:serde::Deserializer<'de>,T:Deserialize<'de>>(d:D,max:usize)->Result<Vec<T>,D::Error>{struct Rows<T>(usize,std::marker::PhantomData<T>);impl<'de,T:Deserialize<'de>>serde::de::Visitor<'de> for Rows<T>{type Value=Vec<T>;fn expecting(&self,f:&mut std::fmt::Formatter)->std::fmt::Result{write!(f,"bounded list snapshot rows")}fn visit_seq<A:serde::de::SeqAccess<'de>>(self,mut seq:A)->Result<Self::Value,A::Error>{if seq.size_hint().is_some_and(|n|n>self.0){return Err(serde::de::Error::custom("list snapshot extent"));}let mut rows=Vec::new();while rows.len()<self.0{let Some(row)=seq.next_element()?else{return Ok(rows);};rows.push(row);}if seq.next_element::<serde::de::IgnoredAny>()?.is_some(){return Err(serde::de::Error::custom("list snapshot extent"));}Ok(rows)}}d.deserialize_seq(Rows(max,std::marker::PhantomData))}
fn bounded_pages<'de,D:serde::Deserializer<'de>>(d:D)->Result<Vec<PageRef>,D::Error>{bounded(d,128)}
fn bounded_chunks<'de,D:serde::Deserializer<'de>>(d:D)->Result<Vec<Chunk>,D::Error>{bounded(d,64)}
fn bounded_counts<'de,D:serde::Deserializer<'de>>(d:D)->Result<Vec<u16>,D::Error>{bounded(d,256)}
fn bounded_rows<'de,D:serde::Deserializer<'de>>(d:D)->Result<Vec<VerifiedCodeHandle>,D::Error>{bounded(d,256)}
fn retain(store:&Store,stage:&ProducerStage,keys:&[Key])->io::Result<()>{let witnesses=store.witness_many(keys,1024*1024,None)?;if witnesses.iter().any(|w|w.value_digest.is_none()){return Err(invalid("list snapshot child missing"));}applied(stage.retain_named(&witnesses,None)?)}
pub(crate) struct Writer{store:Store,results:QueryResults,outer:ProducerStage,window:ProducerStage,chunks:Vec<Chunk>,pages:Vec<PageRef>,count:usize,total_chunks:usize,width:usize,words:usize,carried:Vec<(Key,Arc<Reader>)>}
impl Writer{
 pub(crate) fn new(store:&Store,width:usize)->io::Result<Self>{if !matches!(width,2|4){return Err(invalid("list snapshot width"));}Ok(Self{store:store.clone(),results:QueryResults::new(store.clone(),RESULTS)?,outer:store.begin_producer_stage(None)?,window:store.begin_producer_stage(None)?,chunks:Vec::new(),pages:Vec::new(),count:0,total_chunks:0,width,words:0,carried:Vec::new()})}
 pub(crate) fn carry(&mut self,reader:&Arc<Reader>,chunk:Chunk)->io::Result<()>{if !self.store.same_store(&reader.store)||reader.handle.width!=self.width||!reader.chunk_source_valid(&chunk){return Err(io::Error::new(io::ErrorKind::Unsupported,"foreign list snapshot source"));}self.carried.push((chunk.result.locator(),reader.clone()));self.add(chunk)}
 pub(crate) fn carry_page(&mut self,reader:&Reader,proof:PageProof)->io::Result<()>{if !self.store.same_store(&reader.store)||reader.handle.width!=self.width||!Arc::ptr_eq(&reader.owner,&proof.origin.owner){return Err(invalid("foreign list page capability"));}self.flush()?;let page=proof.origin.page.clone();if self.total_chunks.checked_add(page.chunks).is_none_or(|n|n>CHUNKS)||self.pages.len()>=128{return Err(io::Error::new(io::ErrorKind::Unsupported,"list snapshot page extent"));}retain(&self.store,&self.outer,&[page.result.locator()])?;self.count=self.count.checked_add(page.count).ok_or_else(||invalid("list count overflow"))?;self.words=self.words.checked_add(page.words).ok_or_else(||invalid("list word overflow"))?;self.total_chunks+=page.chunks;self.pages.push(page);Ok(())}
 pub(crate) fn rows(&mut self,rows:&[VerifiedCodeHandle])->io::Result<()>{if rows.is_empty()||rows.len()>256||rows.iter().any(|row|!row.valid()||row.object_width()!=self.width){return Err(invalid("list snapshot producer rows"));}let payload=rmp_serde::to_vec(&Payload(rows.to_vec())).map_err(io::Error::other)?;if payload.len()>MAX||allocation_bound(&payload)?.is_none_or(|bytes|bytes.saturating_add(payload.capacity())>4*MAX){if rows.len()>1{let middle=rows.len()/2;self.rows(&rows[..middle])?;return self.rows(&rows[middle..]);}return Err(io::Error::new(io::ErrorKind::Unsupported,"list snapshot chunk decode bytes"));}let key=format!("chunk:{:x}",Sha256::digest(&payload));let result=self.results.publish_owned(&[QueryResultRecord{key,payload,dependencies:Vec::new()}],&self.window,None)?.pop().ok_or_else(||invalid("list snapshot chunk publication"))?;self.add(Chunk{count:rows.len(),words:rows.iter().map(|row|row.word_count() as u16).collect(),result,origin:None})}
 fn add(&mut self,chunk:Chunk)->io::Result<()>{if self.total_chunks>=CHUNKS||chunk.count==0||chunk.count>256||chunk.words.len()!=chunk.count{return Err(io::Error::new(io::ErrorKind::Unsupported,"list snapshot directory extent"));}self.words=self.words.checked_add(chunk.words.iter().map(|words|usize::from(*words)).sum::<usize>()).ok_or_else(||invalid("list word total overflow"))?;self.count=self.count.checked_add(chunk.count).ok_or_else(||invalid("list snapshot count overflow"))?;self.total_chunks+=1;self.chunks.push(chunk);if self.chunks.len()==64{self.flush()?;}Ok(())}
 fn flush(&mut self)->io::Result<()>{if self.chunks.is_empty(){return Ok(());}if self.pages.len()>=128{return Err(io::Error::new(io::ErrorKind::Unsupported,"list snapshot page extent"));}if !self.carried.is_empty(){let keys=self.carried.iter().map(|(key,_)|key.clone()).collect::<Vec<_>>();retain(&self.store,&self.window,&keys)?;self.carried.clear();}let count=self.chunks.iter().map(|chunk|chunk.count).sum();let words=self.chunks.iter().flat_map(|chunk|&chunk.words).map(|words|usize::from(*words)).sum();let chunks=self.chunks.len();let dependencies=self.chunks.iter().map(|chunk|chunk.result.locator()).collect();let payload=rmp_serde::to_vec(&Page(std::mem::take(&mut self.chunks))).map_err(io::Error::other)?;if payload.len()>MAX{return Err(invalid("list snapshot page bytes"));}let result=self.results.publish_owned(&[QueryResultRecord{key:format!("page:{:x}",Sha256::digest(&payload)),payload,dependencies}],&self.window,None)?.pop().ok_or_else(||invalid("list snapshot page publication"))?;retain(&self.store,&self.outer,&[result.locator()])?;self.window.mark_complete_packed_members(None)?;self.pages.push(PageRef{count,words,chunks,result});self.window=self.store.begin_producer_stage(None)?;Ok(())}
 pub(crate) fn finish(mut self,parent:&ProducerStage)->io::Result<Handle>{self.flush()?;let dependencies=self.pages.iter().map(|page|page.result.locator()).collect();let payload=rmp_serde::to_vec(&Head{version:1,count:self.count,width:self.width,words:self.words,bytes:self.words.checked_mul(self.width).and_then(|bytes|self.count.checked_mul(2).and_then(|headers|bytes.checked_add(headers))).ok_or_else(||invalid("list byte total overflow"))?,pages:self.pages}).map_err(io::Error::other)?;if payload.len()>MAX{return Err(invalid("list snapshot head bytes"));}let root=self.results.publish_owned(&[QueryResultRecord{key:format!("head:{:x}",Sha256::digest(&payload)),payload,dependencies}],&self.outer,None)?.pop().ok_or_else(||invalid("list snapshot head publication"))?;retain(&self.store,parent,&[root.locator()])?;self.outer.mark_complete_packed_members(None)?;Ok(Handle{version:1,count:self.count,width:self.width,words:self.words,bytes:self.words.checked_mul(self.width).and_then(|bytes|self.count.checked_mul(2).and_then(|headers|bytes.checked_add(headers))).ok_or_else(||invalid("list byte total overflow"))?,root})}
}
struct Rows{values:Vec<VerifiedCodeHandle>,_lease:Arc<crate::retained_memory::AllocationReservation>}
pub(crate) struct Reader{store:Store,results:QueryResults,handle:Handle,pages:Vec<(usize,PageRef)>,pin:dm_store::RootPin,page:Mutex<Option<(usize,Vec<Chunk>)>>,rows:Mutex<Option<(Key,Arc<Rows>)>>,account:Arc<crate::retained_memory::AllocationAccount>,owner:Arc<()>}
impl Reader{
 pub(crate) fn open(store:&Store,handle:Handle)->io::Result<Arc<Self>>{if handle.version!=1||!matches!(handle.width,2|4){return Err(invalid("list snapshot schema"));}let witness=store.witness_many(&[handle.root.locator()],4096,None)?.pop().ok_or_else(||invalid("list snapshot root witness"))?;let pin=store.pin_named_root(&witness,None)?;let results=QueryResults::new(store.clone(),RESULTS)?;let bytes=results.read_many(&[handle.root.clone()],MAX,MAX,None)?.pop().flatten().ok_or_else(||invalid("list snapshot head missing"))?;if handle.root.key()!=format!("head:{:x}",Sha256::digest(&bytes)){return Err(invalid("list snapshot head identity"));}let head:Head=rmp_serde::from_slice(&bytes).map_err(io::Error::other)?;if head.version!=1||head.count!=handle.count||head.width!=handle.width||head.words!=handle.words||head.bytes!=handle.bytes||handle.words.checked_mul(handle.width).and_then(|bytes|handle.count.checked_mul(2).and_then(|headers|bytes.checked_add(headers)))!=Some(handle.bytes){return Err(invalid("list snapshot head binding"));}let mut pages=Vec::new();let mut count=0usize;let mut chunks=0usize;let mut words=0usize;for page in head.pages{if page.count==0||page.chunks==0||page.chunks>64||page.count>page.chunks*256{return Err(invalid("list snapshot page extent"));}pages.push((count,page.clone()));count=count.checked_add(page.count).ok_or_else(||invalid("list snapshot count overflow"))?;chunks+=page.chunks;words=words.checked_add(page.words).ok_or_else(||invalid("list word total overflow"))?;}if count!=handle.count||words!=handle.words||chunks>CHUNKS{return Err(invalid("list snapshot head coverage"));}Ok(Arc::new(Self{store:store.clone(),results,handle,pages,pin,page:Default::default(),rows:Default::default(),account:Default::default(),owner:Arc::new(())}))}
 pub(crate) fn handle(&self)->&Handle{&self.handle}
 pub(crate) fn total_words(&self)->usize{self.handle.words}
 pub(crate) fn width(&self)->usize{self.handle.width}
 pub(crate) fn len(&self)->usize{self.handle.count}
 pub(crate) fn carry_root(&self,store:&Store,parent:&ProducerStage,width:usize)->io::Result<Option<Handle>>{if self.store.same_store(store)&&self.handle.width==width{retain(store,parent,&[self.handle.ownership_key()])?;Ok(Some(self.handle.clone()))}else{Ok(None)}}
 pub(crate) fn chunks(&self)->io::Result<Vec<Chunk>>{let mut result=Vec::new();for (start,_) in &self.pages{result.extend(self.page_chunks(*start)?);}Ok(result)}
 fn page_chunks(&self,start:usize)->io::Result<Vec<Chunk>>{let mut cache=self.page.lock().map_err(|_|invalid("list snapshot page cache poisoned"))?;if let Some((at,rows))=&*cache{if *at==start{return Ok(rows.clone());}}let at=self.pages.partition_point(|(base,_)|*base<=start).checked_sub(1).ok_or_else(||invalid("list snapshot page absent"))?;let page=&self.pages[at].1;let bytes=self.results.read_many(&[page.result.clone()],MAX,MAX,None)?.pop().flatten().ok_or_else(||invalid("list snapshot page missing"))?;if page.result.key()!=format!("page:{:x}",Sha256::digest(&bytes)){return Err(invalid("list snapshot page identity"));}let Page(mut rows)=rmp_serde::from_slice(&bytes).map_err(io::Error::other)?;if rows.len()!=page.chunks||rows.iter().any(|chunk|chunk.count==0||chunk.count>256||chunk.words.len()!=chunk.count)||rows.iter().map(|chunk|chunk.count).sum::<usize>()!=page.count||rows.iter().flat_map(|chunk|&chunk.words).map(|words|usize::from(*words)).sum::<usize>()!=page.words{return Err(invalid("list snapshot page coverage"));}let origin=Arc::new(PageOrigin{owner:self.owner.clone(),page:page.clone(),rows:rows.clone(),bytes:bytes.len().saturating_mul(4)+rows.capacity()*std::mem::size_of::<Chunk>()+1024});for(index,row)in rows.iter_mut().enumerate(){row.origin=Some((origin.clone(),index));}*cache=Some((self.pages[at].0,rows.clone()));Ok(rows)}
 fn chunk_source_valid(&self,chunk:&Chunk)->bool{chunk.origin.as_ref().is_some_and(|(origin,index)|Arc::ptr_eq(&origin.owner,&self.owner)&&origin.rows.get(*index).is_some_and(|row|chunk.same_source(row)))}
 pub(crate) fn page_proof(&self,chunks:&[&Chunk])->Option<(usize,PageProof)>{let(origin,ordinal)=chunks.first()?.origin.as_ref()?;if *ordinal!=0||!Arc::ptr_eq(&origin.owner,&self.owner)||chunks.len()<origin.rows.len(){return None;}for(index,(chunk,expected))in chunks.iter().zip(&origin.rows).enumerate(){let(current,at)=chunk.origin.as_ref()?;if !Arc::ptr_eq(current,origin)||*at!=index||!chunk.same_source(expected){return None;}}Some((origin.rows.len(),PageProof{origin:origin.clone()}))}
 pub(crate) fn row(&self,chunk:&Chunk,index:usize)->io::Result<VerifiedCodeHandle>{if index>=chunk.count{return Err(invalid("list snapshot row extent"));}let mut cache=self.rows.lock().map_err(|_|invalid("list snapshot row cache poisoned"))?;let key=chunk.result.locator();if let Some((current,rows))=&*cache{if current==&key{if rows.values.len()!=chunk.count||chunk.words.len()!=chunk.count||rows.values.iter().zip(&chunk.words).any(|(row,words)|row.object_width()!=self.handle.width||row.word_count()!=usize::from(*words)){return Err(invalid("cached list snapshot chunk binding"));}return rows.values.get(index).cloned().ok_or_else(||invalid("cached list snapshot row extent"));}}let bytes=self.results.read_many(&[chunk.result.clone()],MAX,MAX,None)?.pop().flatten().ok_or_else(||invalid("list snapshot chunk missing"))?;if chunk.result.key()!=format!("chunk:{:x}",Sha256::digest(&bytes)){return Err(invalid("list snapshot chunk identity"));}*cache=None;let allowance=allocation_bound(&bytes)?.ok_or_else(||invalid("list snapshot nesting extent"))?.checked_add(bytes.capacity()).ok_or_else(||invalid("list snapshot decode allowance overflow"))?;if self.account.live_bytes().saturating_add(allowance)>8*MAX{return Err(io::Error::new(io::ErrorKind::OutOfMemory,"list snapshot decode leases exceed bound"));}let mut reservation=self.account.reserve(allowance);let Payload(mut values)=rmp_serde::from_slice(&bytes).map_err(io::Error::other)?;if values.len()!=chunk.count||values.iter().any(|row|!row.valid()||row.object_width()!=self.handle.width)||values.iter().zip(&chunk.words).any(|(row,words)|row.word_count()!=usize::from(*words)){return Err(invalid("list snapshot chunk binding"));}let charge=values.capacity()*std::mem::size_of::<VerifiedCodeHandle>()+values.iter().map(VerifiedCodeHandle::resident_bytes).sum::<usize>()+128+values.len()*64;if self.account.live_bytes().saturating_sub(allowance).saturating_add(charge)>8*MAX{return Err(io::Error::new(io::ErrorKind::OutOfMemory,"list snapshot row leases exceed bound"));}drop(bytes);reservation.resize(charge);let lease=Arc::new(reservation);for row in &mut values{row.attach_source_lease(lease.clone());}let rows=Arc::new(Rows{values,_lease:lease});let row=rows.values[index].clone();*cache=Some((key,rows));Ok(row)}
 pub(crate) fn charge(&self,ledger:&mut crate::retained_memory::RetainedMemoryLedger){self.account.charge(ledger);ledger.add_shared(self as *const Self,self.pages.capacity()*std::mem::size_of::<(usize,PageRef)>()+self.pages.len()*512+self.pin.retained_bytes()+MAX+std::mem::size_of::<Self>());}
 pub(crate) fn retained_bytes(&self)->usize{self.account.live_bytes()+self.pages.capacity()*std::mem::size_of::<(usize,PageRef)>()+self.pages.len()*512+self.pin.retained_bytes()+MAX+std::mem::size_of::<Self>()}
}

// Conservative framing allocation reservation before required payload serde.
fn allocation_bound(bytes:&[u8])->io::Result<Option<usize>> {
    let mut scan=Scan{bytes,at:0,charge:0,budget:usize::MAX,within:true};
    if !scan.value(0)?{return Ok(None);}
    if scan.at!=bytes.len(){return Err(invalid("trailing MessagePack bytes"));}
    Ok(scan.within.then_some(scan.charge))
}


struct Scan<'a> { bytes: &'a [u8], at: usize, charge: usize, budget: usize, within: bool }
impl Scan<'_> {
    fn take(&mut self, len: usize) -> io::Result<&[u8]> {
        let end = self.at.checked_add(len).filter(|end| *end <= self.bytes.len())
            .ok_or_else(|| invalid("truncated MessagePack framing"))?;
        let result = &self.bytes[self.at..end]; self.at = end; Ok(result)
    }
    fn size(&mut self, width: usize) -> io::Result<usize> {
        let mut value = 0usize;
        for byte in self.take(width)? { value = value.checked_mul(256).and_then(|n| n.checked_add(*byte as usize))
            .ok_or_else(|| invalid("MessagePack extent overflow"))?; }
        Ok(value)
    }
    fn charge(&mut self, count: usize, width: usize) {
        match count.checked_mul(width).and_then(|n| self.charge.checked_add(n)) {
            Some(total) => { self.charge = total; self.within &= total <= self.budget; }
            None => { self.within = false; self.charge = usize::MAX; }
        }
    }
    fn payload(&mut self, len: usize, text: bool) -> io::Result<()> {
        self.charge(len, 4);
        let payload = self.take(len)?;
        if text && std::str::from_utf8(payload).is_err() { return Err(invalid("invalid MessagePack string UTF-8")); }
        Ok(())
    }
    fn children(&mut self, count: usize, depth: usize) -> io::Result<bool> {
        // Collection size hints are charged before any element is visited.
        self.charge(count, 512);
        if count > self.bytes.len().saturating_sub(self.at) { return Err(invalid("truncated MessagePack collection")); }
        for _ in 0..count { if !self.value(depth + 1)? { return Ok(false); } }
        Ok(true)
    }
    fn value(&mut self, depth: usize) -> io::Result<bool> {
        if depth >= 64 { return Ok(false); }
        self.charge(1, 512);
        let tag = self.take(1)?[0];
        match tag {
            0x00..=0x7f | 0xe0..=0xff | 0xc0 | 0xc2 | 0xc3 => {},
            0x80..=0x8f => return self.children(usize::from(tag & 15) * 2, depth),
            0x90..=0x9f => return self.children(usize::from(tag & 15), depth),
            0xa0..=0xbf => self.payload(usize::from(tag & 31), true)?,
            0xc1 => return Err(invalid("reserved MessagePack marker")),
            0xc4..=0xc6 => { let len = self.size(1usize << (tag - 0xc4))?; self.payload(len, false)?; },
            0xc7..=0xc9 => { let len = self.size(1usize << (tag - 0xc7))?; self.take(1)?; self.payload(len, false)?; },
            0xca | 0xce | 0xd2 => { self.take(4)?; },
            0xcb | 0xcf | 0xd3 => { self.take(8)?; },
            0xcc | 0xd0 => { self.take(1)?; },
            0xcd | 0xd1 => { self.take(2)?; },
            0xd4..=0xd8 => { self.take(1)?; self.payload(1usize << (tag - 0xd4), false)?; },
            0xd9..=0xdb => { let len = self.size(1usize << (tag - 0xd9))?; self.payload(len, true)?; },
            0xdc | 0xdd => { let count = self.size(if tag == 0xdc { 2 } else { 4 })?; return self.children(count, depth); },
            0xde | 0xdf => { let count = self.size(if tag == 0xde { 2 } else { 4 })?.checked_mul(2)
                .ok_or_else(|| invalid("MessagePack map extent overflow"))?; return self.children(count, depth); },
        }
        Ok(true)
    }
}

