//! Bounded addressed typed table pages shared by linker and analysis consumers.
//! Manifests hold page handles rather than eagerly decoded namespace snapshots.
use serde::{Serialize, Deserialize, de::DeserializeOwned};
use sha2::{Digest,Sha256};
use std::{collections::{BTreeMap,BTreeSet},io,path::Path,sync::Arc};
use crate::retained_memory::{AccountedMutex,AllocationAccount,AllocationReservation,RetainedSize};
const MAX_ROWS: usize=256;
const MAX_ENCODED: usize=1024*1024;
#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct PageHandle {pub digest:String,pub rows:usize,pub encoded_bytes:usize,pub resident_bytes:usize,pub source:Option<PageSource>}
#[derive(Clone,Serialize,Deserialize)]
pub struct PageSource {pub database:std::path::PathBuf,pub namespace:String,#[serde(skip)]pub(crate) store:Option<dm_store::Store>,#[serde(skip)]pub(crate) pin:Option<dm_store::RootPin>,#[serde(skip)]pub(crate) stage:Option<dm_store::ProducerStage>}
impl std::fmt::Debug for PageSource{fn fmt(&self,f:&mut std::fmt::Formatter)->std::fmt::Result{f.debug_struct("PageSource").field("database",&self.database).field("namespace",&self.namespace).finish()}}
impl PartialEq for PageSource{fn eq(&self,other:&Self)->bool{self.database==other.database&&self.namespace==other.namespace}}impl Eq for PageSource{}
impl PageHandle{
 pub fn adopt_payload(&mut self,store:&dm_store::Store,stage:&dm_store::ProducerStage)->io::Result<dm_store::Key>{adopt_page(self,store,stage)}
 pub fn bind_payload_source_with_ownership(&mut self,store:&dm_store::Store,stage:&dm_store::ProducerStage)->io::Result<()>{let source=self.source.as_mut().ok_or_else(||io::Error::new(io::ErrorKind::Unsupported,"unowned typed artifact compatibility"))?;if source.database!=store.database_path()||!source.namespace.strip_prefix("owned-typed-page-v1-").is_some_and(valid_digest){return Err(invalid("typed payload parent policy"));}source.store=Some(store.clone());source.stage=Some(stage.clone());Ok(())}
}
impl PageSource {pub(crate) fn metadata_bytes(&self)->usize{std::mem::size_of::<Self>()+self.database.as_os_str().len()*4+self.namespace.capacity()+512}pub(crate) fn key(&self,digest:&str)->dm_store::Key{dm_store::Key::new(&self.namespace,digest)}}
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct TableManifest {pub version:u32,pub schema:String,pub pages:Vec<PageHandle>,pub rows:usize}
pub struct IndexedTable {manifest:TableManifest,starts:Vec<usize>}
impl IndexedTable {pub fn manifest(&self)->&TableManifest {&self.manifest}}
pub struct RowView<T> {page:Arc<[T]>,index:usize}
impl<T> std::ops::Deref for RowView<T> {type Target=T;fn deref(&self)->&T {&self.page[self.index]}}
struct Cached<T> {page:Arc<[T]>,charge:usize,encoded_bytes:usize,tick:u64}
// BTree collections expose no allocation-capacity API. Charge a conservative
// node/key envelope per entry (including sparsely occupied roots), preserving
// the existing accepted immutable page charge without traversing rows on hits.
const TREE_ENTRY_CHARGE:usize=2048;
struct DecodedPages<T>{cache:BTreeMap<String,Cached<T>>,lru:BTreeSet<(u64,String)>,bytes:usize,clock:u64,budget:usize}
impl<T> RetainedSize for DecodedPages<T>{
 fn retained_size(&self)->usize {self.bytes.saturating_add((self.cache.len()+self.lru.len()).saturating_mul(TREE_ENTRY_CHARGE))}
 fn mutation_bound(&self)->usize {self.retained_size().saturating_add(self.budget).saturating_add(TREE_ENTRY_CHARGE*4)}
}
#[derive(Default)]
struct PendingPages{rows:BTreeMap<String,Vec<u8>>,facets:BTreeMap<String,Vec<u8>>,bytes:usize}
impl RetainedSize for PendingPages{
 fn retained_size(&self)->usize {(self.rows.len()+self.facets.len())*TREE_ENTRY_CHARGE+self.rows.iter().chain(self.facets.iter()).map(|(key,bytes)|key.capacity()+bytes.capacity()).sum::<usize>()}
 fn mutation_bound(&self)->usize {32*1024*1024}
}
pub struct TypedPages<T> {
    store:dm_store::Store,ownership:dm_store::ProducerStage,schema:String,budget:usize,
    decoded:AccountedMutex<DecodedPages<T>>,pending:AccountedMutex<PendingPages>,
    projection:Option<crate::typed_projection::Projection<T>>,row_charge:fn(&T)->usize,account:Arc<AllocationAccount>,_metadata:AllocationReservation,
}
fn invalid(message:&'static str)->io::Error {io::Error::new(io::ErrorKind::InvalidData,message)}
pub(crate) fn adopt_page(page:&mut PageHandle,target:&dm_store::Store,stage:&dm_store::ProducerStage)->io::Result<dm_store::Key>{
 let source=page.source.as_ref().ok_or_else(||io::Error::new(io::ErrorKind::Unsupported,"typed source producer unavailable"))?;
 let namespace=if let Some(suffix)=source.namespace.strip_prefix("typed-page-stage-v2-").filter(|value|valid_digest(value)){format!("typed-page-v1-{suffix}")}else if let Some(value)=source.namespace.strip_prefix("owned-").filter(|value|value.strip_prefix("typed-page-v1-").is_some_and(valid_digest)){value.to_owned()}else{return Err(invalid("typed source namespace"));};
 let key=dm_store::Key::new(format!("owned-{namespace}"),&page.digest);let store=source.store.as_ref().filter(|store|store.database_path()==source.database).ok_or_else(||invalid("typed source producer unavailable"))?;
 let old_key=source.key(&page.digest);let witness=store.witness_many(std::slice::from_ref(&old_key),MAX_ENCODED,None).map_err(crate::source_error::required)?.pop().ok_or_else(||crate::source_error::required(invalid("typed source witness")))?;if witness.value_digest.as_deref()!=Some(page.digest.as_str()){return Err(crate::source_error::required(invalid("typed source digest")));}let _pin=store.pin_named_root(&witness,None).map_err(crate::source_error::required)?;
 if store.same_store(target)&&old_key==key{if stage.retain_named(std::slice::from_ref(&witness),None)?!=dm_store::Commit::Applied{return Err(io::Error::new(io::ErrorKind::WouldBlock,"typed payload carry conflict"));}}else{
  let bytes=store.read_many_bounded(&[old_key],MAX_ENCODED,MAX_ENCODED,None).map_err(crate::source_error::required)?.values.pop().flatten().ok_or_else(||crate::source_error::required(invalid("typed source missing")))?;if bytes.len()!=page.encoded_bytes||format!("{:x}",Sha256::digest(&bytes))!=page.digest{return Err(crate::source_error::required(invalid("typed source SHA")));}
  if stage.write_named_owned(&[dm_store::Change::Put(key.clone(),bytes)],&BTreeMap::new(),None)?!=dm_store::Commit::Applied{return Err(io::Error::new(io::ErrorKind::WouldBlock,"typed payload adoption conflict"));}
 }
 page.source=Some(PageSource{database:target.database_path().to_owned(),namespace:key.namespace.clone(),store:Some(target.clone()),pin:None,stage:Some(stage.clone())});Ok(key)
}
/// Explicit output-cohort receipt set. Every entry owns its Applied target stage.
#[derive(Default)]
pub struct TypedPayloadAdopter {rows:Vec<(dm_store::Store,String,PageHandle)>,account:Arc<AllocationAccount>,leases:Vec<AllocationReservation>}
impl TypedPayloadAdopter {
 pub(crate) fn receipt_sources(&self)->impl Iterator<Item=&PageSource>{self.rows.iter().filter_map(|(_,_,page)|page.source.as_ref())}

 pub(crate) fn with_account(account:Arc<AllocationAccount>)->Self{Self{rows:Vec::new(),account,leases:Vec::new()}}
 pub(crate) fn clear_receipts(&mut self){self.rows=Vec::new();self.leases=Vec::new();}
 pub fn adopt(&mut self,pages:&mut [PageHandle],target:&dm_store::Store,stage:&dm_store::ProducerStage)->io::Result<Vec<dm_store::Key>> {
  if pages.len()>64{return Err(invalid("typed cohort window"));}
  let metadata=pages.iter().fold(64*2048usize,|sum,page|sum.saturating_add(page.source.as_ref().map_or(0,PageSource::metadata_bytes).saturating_mul(4)));
  let _scratch=match self.account.try_reserve(3*MAX_ENCODED+metadata,8*MAX_ENCODED){Some(lease)=>lease,None=>{self.clear_receipts();self.account.try_reserve(3*MAX_ENCODED+metadata,8*MAX_ENCODED).ok_or_else(||io::Error::new(io::ErrorKind::Unsupported,"typed cohort workspace pressure"))?}};
  let mut origins=Vec::with_capacity(pages.len());
  for page in pages.iter_mut(){let source=page.source.as_ref().ok_or_else(||invalid("typed cohort source"))?;let origin=source.store.as_ref().filter(|store|store.database_path()==source.database).ok_or_else(||crate::source_error::required(invalid("typed cohort producer")))?.clone();let namespace=source.namespace.clone();
   if let Some((_,_,old))=self.rows.iter().find(|(store,kind,old)|store.same_store(&origin)&&kind==&namespace&&old.digest==page.digest&&old.rows==page.rows&&old.encoded_bytes==page.encoded_bytes&&old.resident_bytes==page.resident_bytes&&old.source.as_ref().is_some_and(|source|source.store.as_ref().is_some_and(|store|store.same_store(target)))){page.source=old.source.clone();}
   origins.push((origin,namespace));
  }
  let mut groups=Vec::<(dm_store::Store,String,Vec<usize>)>::new();
  for (at,page) in pages.iter().enumerate(){let source=page.source.as_ref().expect("typed cohort source");let store=source.store.as_ref().expect("authenticated typed cohort producer");let group=groups.iter().position(|(old,namespace,_)|old.same_store(store)&&namespace==&source.namespace);if let Some(group)=group{groups[group].2.push(at);}else{groups.push((store.clone(),source.namespace.clone(),vec![at]));}}
  for (source,namespace,indices) in groups {let target_namespace=if let Some(suffix)=namespace.strip_prefix("typed-page-stage-v2-").filter(|value|valid_digest(value)){format!("owned-typed-page-v1-{suffix}")}else if namespace.strip_prefix("owned-typed-page-v1-").is_some_and(valid_digest){namespace.clone()}else{return Err(crate::source_error::required(invalid("typed cohort namespace")));};
   let mut at=0;while at<indices.len(){let mut end=at;let mut bytes=0usize;let mut unique=Vec::<usize>::new();while end<indices.len(){let index=indices[end];if let Some(&old)=unique.iter().find(|&&old|pages[old].digest==pages[index].digest){if pages[old].rows!=pages[index].rows||pages[old].encoded_bytes!=pages[index].encoded_bytes||pages[old].resident_bytes!=pages[index].resident_bytes{return Err(crate::source_error::required(invalid("typed duplicate extent")));}}else{if !unique.is_empty()&&bytes.saturating_add(pages[index].encoded_bytes)>MAX_ENCODED{break;}if pages[index].encoded_bytes>MAX_ENCODED{return Err(crate::source_error::required(invalid("typed payload extent")));}bytes+=pages[index].encoded_bytes;unique.push(index);}end+=1;}
    let keys=unique.iter().map(|&index|dm_store::Key::new(&namespace,&pages[index].digest)).collect::<Vec<_>>();let witnesses=source.witness_many(&keys,MAX_ENCODED,None).map_err(crate::source_error::required)?;
    if witnesses.len()!=keys.len()||witnesses.iter().zip(&keys).any(|(witness,key)|witness.key!=*key||witness.value_digest.as_deref()!=Some(key.name.as_str())){return Err(crate::source_error::required(invalid("typed cohort source SHA")));}
    let _pins=source.pin_named_roots(&witnesses,None).map_err(crate::source_error::required)?;
    if source.same_store(target)&&namespace==target_namespace{if stage.retain_named(&witnesses,None)?!=dm_store::Commit::Applied{return Err(io::Error::new(io::ErrorKind::WouldBlock,"typed cohort handoff"));}}
    else{let read=source.read_many_bounded(&keys,MAX_ENCODED,MAX_ENCODED,None).map_err(crate::source_error::required)?;if read.values.len()!=unique.len(){return Err(crate::source_error::required(invalid("typed cohort read count")));}let mut changes=Vec::with_capacity(unique.len());for(&index,value)in unique.iter().zip(read.values){let value=value.ok_or_else(||crate::source_error::required(invalid("typed cohort payload missing")))?;if value.len()!=pages[index].encoded_bytes||format!("{:x}",Sha256::digest(&value))!=pages[index].digest{return Err(crate::source_error::required(invalid("typed cohort payload SHA")));}changes.push(dm_store::Change::Put(dm_store::Key::new(&target_namespace,&pages[index].digest),value));}if stage.write_named_owned(&changes,&BTreeMap::new(),None)?!=dm_store::Commit::Applied{return Err(io::Error::new(io::ErrorKind::WouldBlock,"typed cohort publication"));}}
    for &index in &indices[at..end]{pages[index].source=Some(PageSource{database:target.database_path().to_owned(),namespace:target_namespace.clone(),store:Some(target.clone()),pin:None,stage:Some(stage.clone())});}at=end;
   }
  }
  let mut keys=Vec::with_capacity(pages.len());
  for(page,(origin,namespace))in pages.iter().zip(origins){let source=page.source.as_ref().expect("Applied typed source");keys.push(source.key(&page.digest));if self.rows.len()<2048&&!self.rows.iter().any(|(old,kind,cached)|old.same_store(&origin)&&kind==&namespace&&cached.digest==page.digest&&cached.rows==page.rows&&cached.encoded_bytes==page.encoded_bytes&&cached.resident_bytes==page.resident_bytes){let charge=1024+namespace.capacity()+page.digest.capacity()+source.metadata_bytes()+origin.database_path().as_os_str().len()*4;if let Some(lease)=self.account.try_reserve(charge,8*MAX_ENCODED){self.rows.push((origin,namespace,page.clone()));self.leases.push(lease);}}}

  Ok(keys)
 }
}
fn valid_digest(digest:&str)->bool {digest.len()==64 && digest.bytes().all(|byte|byte.is_ascii_hexdigit())}
impl<T:Serialize+DeserializeOwned> TypedPages<T> {
    pub fn open(root:&Path,schema:&str,budget:usize,row_charge:fn(&T)->usize)->io::Result<Self> {Self::open_with_factory(root,dm_store::CacheStoreFactory::compatible(),schema,budget,row_charge)}
    pub fn open_with_factory(root:&Path,factory:dm_store::CacheStoreFactory,schema:&str,budget:usize,row_charge:fn(&T)->usize)->io::Result<Self> {
        if schema.is_empty() || schema.len()>256 {return Err(invalid("invalid typed page schema"));}
        let schema=schema.to_owned();let account=Arc::new(AllocationAccount::default());
        let metadata=account.reserve(std::mem::size_of::<Self>()+64+schema.capacity());
        let store=factory.open(root.join("typed-output-pages.redb"))?;let ownership=store.begin_producer_stage(None)?;Ok(Self {store,ownership,schema,
            budget,projection:None,decoded:AccountedMutex::new(DecodedPages{cache:BTreeMap::new(),lru:BTreeSet::new(),bytes:0,clock:0,budget},&account),pending:AccountedMutex::new(PendingPages::default(),&account),row_charge,account,_metadata:metadata})
    }
    pub fn with_projection(mut self,projection:crate::typed_projection::Projection<T>)->Self{self.projection=Some(projection);self}
    fn facet_namespace(&self,schema:&str)->String{let mut hash=Sha256::new();hash.update(b"typed-page-facet-schema-v1");hash.update((self.schema.len()as u64).to_le_bytes());hash.update(self.schema.as_bytes());hash.update((schema.len()as u64).to_le_bytes());hash.update(schema.as_bytes());format!("typed-page-facet-v1-{:x}",hash.finalize())}
    fn facet_bytes(rows:&[T],projection:crate::typed_projection::Projection<T>)->io::Result<Vec<u8>>{
        let entries:Vec<_>=rows.iter().enumerate().filter_map(|(at,row)|(projection.project)(row).map(|value|(at as u16,value))).collect();
        rmp_serde::to_vec(&(1u32,projection.schema,rows.len(),entries)).map_err(io::Error::other)
    }
    /// Exact schema/page-addressed output. Missing facets derive one bounded
    /// authoritative page; corrupt facets remain errors rather than absence.
    pub fn page_projection(&mut self,page:&PageHandle,projection:crate::typed_projection::Projection<T>)->io::Result<Vec<(usize,[u32;2])>>{
        if !valid_digest(&page.digest)||page.rows==0||page.rows>MAX_ROWS||page.encoded_bytes>MAX_ENCODED||page.resident_bytes>self.budget{return Err(invalid("invalid facet page handle"));}
        let key=dm_store::Key::new(self.facet_namespace(projection.schema),&page.digest);
        let pending=self.pending.lock().unwrap_or_else(|e|e.into_inner()).facets.get(&page.digest).cloned().filter(|_|self.projection.is_some_and(|p|p.schema==projection.schema));
        let bytes=match pending {Some(bytes)=>Some(bytes),None=>self.store.read_many_bounded(std::slice::from_ref(&key),16*1024,16*1024,None)?.values.into_iter().next().flatten()};
        let bytes=if let Some(bytes)=bytes{bytes}else{
            let rows=self.read_page(page)?;let bytes=Self::facet_bytes(&rows,projection)?;let current=self.write_page(&rows)?;if current.digest!=page.digest{return Err(invalid("typed facet source identity changed"));}
            // The actual immutable page must be durable before recording the
            // derived result's dependency, including staged cold-build pages.
            self.flush()?;
            self.publish_window(vec![(key,bytes.clone())])?;bytes
        };
        let (version,schema,count,entries):(u32,String,usize,Vec<(u16,[u32;2])>)=rmp_serde::from_slice(&bytes).map_err(io::Error::other)?;
        if version!=1||schema!=projection.schema||count!=page.rows||entries.len()>page.rows{return Err(invalid("typed facet schema mismatch"));}
        let mut previous=None;let mut output=Vec::with_capacity(entries.len());
        for(at,value)in entries{let at=at as usize;if at>=count||previous.is_some_and(|old|old>=at){return Err(invalid("typed facet ordinal mismatch"));}previous=Some(at);output.push((at,value));}
        Ok(output)
    }
    fn namespace(&self)->String {format!("typed-page-stage-v2-{}",format!("{:x}",Sha256::digest(self.schema.as_bytes())))}
    fn payload_namespace(&self)->String{format!("typed-page-v1-{:x}",Sha256::digest(self.schema.as_bytes()))}
    pub fn resident_bytes(&self)->usize {self.account.live_bytes().saturating_add(self.ownership.retained_bytes())}
    pub(crate) fn page_source(&self)->PageSource{PageSource{database:self.store.database_path().to_owned(),namespace:self.namespace(),store:Some(self.store.clone()),pin:None,stage:Some(self.ownership.clone())}}
    pub fn allocation_account(&self)->Arc<AllocationAccount>{self.account.clone()}
    pub fn charge_retained(&self,ledger:&mut crate::retained_memory::RetainedMemoryLedger){self.account.charge(ledger);ledger.add_shared(&self.ownership as *const _,self.ownership.retained_bytes());}
    pub fn clear_decoded(&mut self) {let mut decoded=self.decoded.lock().unwrap_or_else(|error|error.into_inner());decoded.cache.clear();decoded.lru.clear();decoded.bytes=0;}
    fn encode_page(&self,rows:&[T])->io::Result<(PageHandle,Vec<u8>)> {
        if rows.is_empty() || rows.len()>MAX_ROWS {return Err(invalid("typed page row bound exceeded"));}
        let bytes=rmp_serde::to_vec(rows).map_err(io::Error::other)?;
        if bytes.len()>MAX_ENCODED {return Err(invalid("typed page byte bound exceeded"));}
        let resident_bytes=rows.iter().try_fold(rows.len()*std::mem::size_of::<T>(),|sum,row|
            sum.checked_add((self.row_charge)(row))).ok_or_else(||invalid("typed page size overflow"))?;
        if resident_bytes.saturating_add(256)>self.budget {return Err(invalid("typed page exceeds resident budget"));}
        let digest=format!("{:x}",Sha256::digest(&bytes));
        Ok((PageHandle {digest,rows:rows.len(),encoded_bytes:bytes.len(),resident_bytes,source:Some(PageSource{database:self.store.database_path().to_owned(),namespace:self.namespace(),store:Some(self.store.clone()),pin:None,stage:Some(self.ownership.clone())})},bytes))
    }
    /// One bounded transaction per caller-selected page window, never one
    /// transaction per row. Encoding and hashing occur before DB ownership.
    pub fn stage_page(&mut self,rows:&[T])->io::Result<PageHandle> {
        let (handle,bytes)=self.encode_page(rows)?;
        let facet=self.projection.map(|projection|Self::facet_bytes(rows,projection)).transpose()?;
        let flush={let pending=self.pending.lock().unwrap_or_else(|error|error.into_inner());
            if pending.rows.contains_key(&handle.digest){return Ok(handle);}
            pending.bytes.saturating_add(bytes.len()+facet.as_ref().map_or(0,Vec::len))>8*1024*1024||pending.rows.len()>=if self.projection.is_some(){512}else{1024}};
        if flush{self.flush()?;}
        let mut pending=self.pending.lock().unwrap_or_else(|error|error.into_inner());
        pending.bytes+=bytes.len();if let Some(facet)=facet{pending.bytes+=facet.len();pending.facets.insert(handle.digest.clone(),facet);}pending.rows.insert(handle.digest.clone(),bytes);Ok(handle)
    }
    /// Only a current authenticated snapshot admits a complete unchanged
    /// window. Cached decoded rows alone are never durable publication proof.
    /// Mixed/missing windows retain the existing atomic publication path.
    fn publish_window(&self,records:Vec<(dm_store::Key,Vec<u8>)>)->io::Result<()> {
        if records.is_empty(){return Ok(());}
        let total=records.iter().try_fold(0usize,|sum,(_,bytes)|sum.checked_add(bytes.len())).ok_or_else(||invalid("typed publication charge overflow"))?;
        if records.len()>1024||total>8*1024*1024 {return Err(invalid("typed publication window exceeds bound"));}
        let namespace=self.namespace();let mut dependencies=BTreeMap::new();
        for(key,_)in &records{if key.namespace!=namespace{dependencies.insert(key.clone(),vec![dm_store::Key::new(&namespace,&key.name)]);}}
        let keys=records.iter().map(|(key,_)|key.clone()).collect::<Vec<_>>();
        let current=self.store.read_many_bounded(&keys,MAX_ENCODED,8*1024*1024,None)?;
        if dependencies.is_empty()&&current.values.len()==records.len()&&current.values.iter().zip(&records).all(|(value,(_,wanted))|value.as_ref()==Some(wanted)){if self.ownership.retain_named(&current.witnesses,None)?!=dm_store::Commit::Applied{return Err(io::Error::new(io::ErrorKind::WouldBlock,"typed existing payload handoff conflicted"));}return Ok(());}
        if dependencies.is_empty(){
            if self.ownership.write_named_owned(&records.into_iter().map(|(key,bytes)|dm_store::Change::Put(key,bytes)).collect::<Vec<_>>(),&dependencies,None)?!=dm_store::Commit::Applied{return Err(io::Error::new(io::ErrorKind::WouldBlock,"typed publication conflicted"));}self.ownership.mark_complete_packed_members(None)?;return Ok(());
        }
        // Optional facet nodes have a complete
        // dependency closure. Stage protects exact writer heads until their
        // eligibility is recorded. No namespace-wide source migration occurs.
        let stage_bytes=records.iter().fold(0usize,|sum,(key,bytes)|sum.saturating_add(bytes.len()+key.namespace.len()+key.name.len()+128));
        if stage_bytes>8*1024*1024{
            // Large generic source pages retain ordinary exact publication;
            // their optional facets can be derived in a smaller demand window.
            let sources=records.into_iter().filter(|(key,_)|key.namespace==namespace).collect();
            return self.publish_window(sources);
        }
        let stage=self.store.begin_producer_stage(None)?;
        let present:std::collections::BTreeSet<_>=records.iter().map(|(key,_)|key.clone()).collect();
        let prior:Vec<_>=dependencies.values().flatten().filter(|key|!present.contains(*key)).cloned().collect::<BTreeSet<_>>().into_iter().collect();
        if !prior.is_empty(){
            let witnesses=self.store.witness_many(&prior,8*1024*1024,None)?;
            if witnesses.iter().any(|witness|witness.value_digest.is_none()){return Err(invalid("typed facet source disappeared"));}
            if !matches!(stage.retain_named(&witnesses,None)?,dm_store::Commit::Applied){return Err(io::Error::new(io::ErrorKind::WouldBlock,"typed facet source acquisition conflicted"));}
        }
        let changes:Vec<_>=records.into_iter().map(|(key,bytes)|dm_store::Change::Put(key,bytes)).collect();
        if !matches!(stage.write_named_owned(&changes,&dependencies,None)?,dm_store::Commit::Applied){return Err(io::Error::new(io::ErrorKind::WouldBlock,"typed facet staged publication conflicted"));}
        let raw_keys=changes.iter().filter_map(|change|match change{dm_store::Change::Put(key,_)if key.namespace==namespace=>Some(key.clone()),_=>None}).collect::<Vec<_>>();if !raw_keys.is_empty(){let witnesses=self.store.witness_many(&raw_keys,8*1024*1024,None)?;if self.ownership.retain_named(&witnesses,None)?!=dm_store::Commit::Applied{return Err(invalid("typed writer lifetime handoff"));}}
        stage.mark_complete_packed_members(None)?;
        // Reader snapshots return owned bytes, then owned projection vectors.
        // They never retain raw DB payload references; retirement after the
        // snapshot therefore needs no extra permanent facet reader root.
        drop(stage);Ok(())
    }
    pub fn flush(&mut self)->io::Result<()> {
        let namespace=self.namespace();let rows={let pending=self.pending.lock().unwrap_or_else(|error|error.into_inner());
            if pending.rows.is_empty(){return Ok(());}
            pending.rows.iter().map(|(digest,bytes)|(dm_store::Key::new(&namespace,digest),bytes.clone())).chain(pending.facets.iter().map(|(digest,bytes)|(dm_store::Key::new(self.facet_namespace(self.projection.expect("staged facet configuration").schema),digest),bytes.clone()))).collect()};
        self.publish_window(rows)?;let mut pending=self.pending.lock().unwrap_or_else(|error|error.into_inner());pending.rows.clear();pending.facets.clear();pending.bytes=0;Ok(())
    }
    pub fn write_pages(&self,pages:&[&[T]])->io::Result<Vec<PageHandle>> {
        if pages.len()>128 {return Err(invalid("typed write window exceeds page bound"));}
        let mut handles=Vec::with_capacity(pages.len());let mut records=Vec::with_capacity(pages.len());
        let mut bytes=0usize;let namespace=self.namespace();
        for page in pages {
            let (handle,encoded)=self.encode_page(page)?;bytes=bytes.saturating_add(encoded.len());
            if bytes>8*1024*1024 {return Err(invalid("typed write window exceeds byte bound"));}
            records.push((dm_store::Key::new(&namespace,&handle.digest),encoded));
            if let Some(projection)=self.projection{let facet=Self::facet_bytes(page,projection)?;bytes=bytes.saturating_add(facet.len());if bytes>8*1024*1024{return Err(invalid("typed facet window exceeds byte bound"));}records.push((dm_store::Key::new(self.facet_namespace(projection.schema),&handle.digest),facet));}
            handles.push(handle);
        }
        self.publish_window(records)?;
        Ok(handles)
    }
    pub fn write_page(&self,rows:&[T])->io::Result<PageHandle> {
        self.write_pages(&[rows])?.pop().ok_or_else(||invalid("empty typed write result"))
    }
    pub fn read_page(&mut self,handle:&PageHandle)->io::Result<Arc<[T]>> {
        if !valid_digest(&handle.digest) || handle.rows==0 || handle.rows>MAX_ROWS
            || handle.encoded_bytes>MAX_ENCODED || handle.resident_bytes>self.budget {
            return Err(invalid("invalid typed page handle"));
        }
        if handle.source.is_none(){return Err(invalid("typed page lacks producer source"));}
        if let Some(source)=&handle.source{if source.database.as_os_str().len()>16384||source.namespace.len()>256||!(source.namespace==self.namespace()||source.namespace==format!("owned-{}",self.payload_namespace()))||source.store.as_ref().map_or(self.store.database_path()!=source.database,|store|store.database_path()!=source.database){return Err(invalid("typed page source producer policy"));}}
        {let mut guard=self.decoded.lock().unwrap_or_else(|error|error.into_inner());let decoded=&mut *guard;
        if let Some(entry)=decoded.cache.get_mut(&handle.digest) {
            if entry.page.len()!=handle.rows || entry.charge!=handle.resident_bytes.saturating_add(256)
                || entry.encoded_bytes!=handle.encoded_bytes {return Err(invalid("cached typed page shape mismatch"));}
            decoded.lru.remove(&(entry.tick,handle.digest.clone()));decoded.clock+=1;entry.tick=decoded.clock;
            decoded.lru.insert((entry.tick,handle.digest.clone()));return Ok(Arc::clone(&entry.page));
        }}
        let pending_bytes=self.pending.lock().unwrap_or_else(|error|error.into_inner()).rows.get(&handle.digest).cloned();
        let bytes=if let Some(bytes)=pending_bytes {bytes}else {
            if let Some(source)=&handle.source {
                if source.database.as_os_str().len()>16384||source.namespace.len()>256||!(source.namespace==self.namespace()||source.namespace==format!("owned-{}",self.payload_namespace())){return Err(invalid("typed page source policy"));}
                let store=source.store.as_ref().filter(|store|store.database_path()==source.database).or_else(||(self.store.database_path()==source.database).then_some(&self.store)).ok_or_else(||invalid("typed payload source has no producer"))?;let key=source.key(&handle.digest);
                let witness=store.witness_many(std::slice::from_ref(&key),MAX_ENCODED,None)?.pop().ok_or_else(||invalid("typed page witness"))?;
                let _pin=store.pin_named_root(&witness,None)?;
                store.read_many_bounded(&[key],MAX_ENCODED,MAX_ENCODED,None)?.values.into_iter().next().flatten().ok_or_else(||invalid("missing owned typed page"))?
            }else{return Err(invalid("typed page has no producer source"));}};
        if bytes.len()!=handle.encoded_bytes || format!("{:x}",Sha256::digest(&bytes))!=handle.digest {
            return Err(invalid("typed page content mismatch"));
        }
        let rows:Vec<T>=rmp_serde::from_slice(&bytes).map_err(io::Error::other)?;
        let charge=rows.iter().try_fold(rows.len()*std::mem::size_of::<T>(),|sum,row|
            sum.checked_add((self.row_charge)(row))).ok_or_else(||invalid("typed page size overflow"))?;
        if rows.len()!=handle.rows || charge!=handle.resident_bytes || charge.saturating_add(256)>self.budget {
            return Err(invalid("typed page shape mismatch"));
        }
        let charge=charge+256;
        let page:Arc<[T]>=rows.into();
        let mut guard=self.decoded.lock().unwrap_or_else(|error|error.into_inner());let decoded=&mut *guard;
        while decoded.bytes.saturating_add(charge)>self.budget {
            let Some((tick,key))=decoded.lru.pop_first() else {break;};
            if decoded.cache.get(&key).is_some_and(|entry|entry.tick==tick) {
                if let Some(old)=decoded.cache.remove(&key) {decoded.bytes=decoded.bytes.saturating_sub(old.charge);}
            }
        }
        decoded.clock+=1;decoded.bytes+=charge;decoded.lru.insert((decoded.clock,handle.digest.clone()));
        decoded.cache.insert(handle.digest.clone(),Cached {page:Arc::clone(&page),charge,encoded_bytes:handle.encoded_bytes,tick:decoded.clock});
        Ok(page)
    }
    pub fn read_row(&mut self,manifest:&TableManifest,index:usize)->io::Result<RowView<T>> {
        if manifest.version!=1 || manifest.schema!=self.schema || index>=manifest.rows {
            return Err(invalid("typed table index mismatch"));
        }
        let mut base=0usize;
        for handle in &manifest.pages {
            let end=base.checked_add(handle.rows).ok_or_else(||invalid("typed table size overflow"))?;
            if index<end {return Ok(RowView {page:self.read_page(handle)?,index:index-base});}
            base=end;
        }
        Err(invalid("incomplete typed table manifest"))
    }
    pub fn index(&self,manifest:TableManifest)->io::Result<IndexedTable> {
        if manifest.version!=1 || manifest.schema!=self.schema {return Err(invalid("typed table schema mismatch"));}
        let mut starts=Vec::with_capacity(manifest.pages.len());let mut rows=0usize;
        for page in &manifest.pages {
            if !valid_digest(&page.digest) || page.rows==0 || page.rows>MAX_ROWS
                || page.encoded_bytes>MAX_ENCODED || page.resident_bytes.saturating_add(256)>self.budget {
                return Err(invalid("invalid typed table page"));
            }
            starts.push(rows);rows=rows.checked_add(page.rows).ok_or_else(||invalid("typed table size overflow"))?;
        }
        if rows!=manifest.rows {return Err(invalid("typed table row count mismatch"));}
        Ok(IndexedTable {manifest,starts})
    }
    pub fn read_indexed(&mut self,table:&IndexedTable,index:usize)->io::Result<RowView<T>> {
        if table.manifest.schema!=self.schema || index>=table.manifest.rows {return Err(invalid("typed table index mismatch"));}
        let page=table.starts.partition_point(|start|*start<=index)-1;
        Ok(RowView {page:self.read_page(&table.manifest.pages[page])?,index:index-table.starts[page]})
    }
    pub fn manifest(&self,pages:Vec<PageHandle>)->io::Result<TableManifest> {
        let rows=pages.iter().try_fold(0usize,|sum,page|sum.checked_add(page.rows))
            .ok_or_else(||invalid("typed table size overflow"))?;
        if pages.iter().any(|page|!valid_digest(&page.digest) || page.rows==0 || page.rows>MAX_ROWS
            || page.encoded_bytes>MAX_ENCODED || page.resident_bytes>self.budget) {
            return Err(invalid("invalid typed table page"));
        }
        Ok(TableManifest {version:1,schema:self.schema.clone(),pages,rows})
    }
}
