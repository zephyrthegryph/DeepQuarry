//! Complete owner-member inventory with leased, demanded immutable payload pages.
use std::{collections::{BTreeMap, BTreeSet, HashMap}, io, ops::Deref, sync::{Arc, Mutex, OnceLock}};
use dm_store::{Commit, Key, PackedRecords, ProducerStage};
use dm_work::retained_memory::{AllocationAccount, AllocationReservation};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

const MEMBERS: usize = 4096;
const MEMBER_BYTES: usize = 64 * 1024;
const OWNER_BYTES: usize = 1024 * 1024;
const LIVE_BYTES: usize = 4 * OWNER_BYTES;
const MAGIC: &[u8; 4] = b"DMP1";
fn account() -> Arc<AllocationAccount> { static ACCOUNT: OnceLock<Arc<AllocationAccount>> = OnceLock::new(); ACCOUNT.get_or_init(|| Arc::new(AllocationAccount::default())).clone() }
pub(crate) fn workspace_bytes() -> usize { account().live_bytes() }
fn invalid(message: &str) -> io::Error { io::Error::new(io::ErrorKind::InvalidData, message) }
fn pressure(message: &str) -> io::Error { io::Error::new(io::ErrorKind::Unsupported, message) }
pub(crate) use dm_store::source_error::is_required_source_error;
fn required(error:io::Error)->io::Error{if error.kind()==io::ErrorKind::Unsupported{error}else{dm_store::source_error::required(error)}}
/// Admission scratch participates in the same live aggregate as escaped rows.
pub(crate) fn reserve_scratch(bytes:usize)->io::Result<AllocationReservation>{
 account().try_reserve(bytes,LIVE_BYTES).ok_or_else(||pressure("owner member shared scratch budget"))
}

fn canonical(value: &str) -> bool { value.len() == 64 && value.bytes().all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b)) }

#[derive(Clone, Serialize, Deserialize)]
pub(crate) struct MemberLocator {
    key: String,
    page: String,
    ordinal: u16,
    digest: [u8; 32],
    length: usize,
    #[serde(default)] page_count:u16,
    #[serde(default)] page_bytes:usize,
}
impl MemberLocator {
    pub(crate) fn key(&self)->&str{&self.key}
    fn valid(&self) -> bool {
        canonical(&self.key) && self.page.strip_prefix("member-page:").is_some_and(canonical)
            && self.ordinal < 64 && self.length <= MEMBER_BYTES
            && ((self.page_count==0&&self.page_bytes==0)||(self.page_count>0&&self.page_count<=64&&self.ordinal<self.page_count&&self.page_bytes>=6+self.page_count as usize*4&&self.page_bytes<=OWNER_BYTES))
    }
}

struct PayloadPage{
    bytes:Arc<[u8]>,
    extents:Vec<std::ops::Range<usize>>,
    _lease:AllocationReservation,
    _ownership:Arc<ProducerStage>,
}
enum MemberBacking{Resident(Arc<[u8]>),Page{source:Arc<PayloadPage>,extent:std::ops::Range<usize>}}
pub(crate) struct MemberBytes {
    backing:MemberBacking,
    _lease:AllocationReservation,
}
impl Deref for MemberBytes{type Target=[u8];fn deref(&self)->&[u8]{match &self.backing{MemberBacking::Resident(bytes)=>bytes,MemberBacking::Page{source,extent}=>&source.bytes[extent.clone()]}}}
impl AsRef<[u8]> for MemberBytes{fn as_ref(&self)->&[u8]{self.deref()}}

enum Entry { Resident(Arc<MemberBytes>), Addressed(MemberLocator) }
struct Source {
    entries: BTreeMap<String, Entry>,
    records: Option<PackedRecords>,
    ownership: Option<Arc<ProducerStage>>,
    child_closure:Option<dm_store::OwnedChildClosure>,
    account: Arc<AllocationAccount>,
    _metadata: AllocationReservation,
    witnesses: BTreeMap<String, dm_store::ReadWitness>,
    metadata_bytes: usize,
    bindings:BTreeMap<String,Vec<(u16,usize,[u8;32])>>,
    page_summaries:BTreeMap<String,(usize,usize)>,
    cache: Mutex<HashMap<String, Arc<PayloadPage>>>,
}
/// Private construction metadata; no payload reader exists before Applied handoff.
pub(crate) struct PreparedMemberSet {
 records:PackedRecords,ownership:Arc<ProducerStage>,account:Arc<AllocationAccount>,
 child_closure:Option<dm_store::OwnedChildClosure>,
 lease:AllocationReservation,wire_lease:AllocationReservation,projected:usize,metadata:usize,
 entries:BTreeMap<String,Entry>,pages:BTreeSet<String>,bindings:BTreeMap<String,Vec<(u16,usize,[u8;32])>>,
 page_summaries:BTreeMap<String,(usize,usize)>,
}
impl PreparedMemberSet {
 pub(crate) fn with_parent(mut self,parent:&dm_store::OwnedPackedReceipt)->io::Result<Self>{
  // The admitted witness workspace covers this bounded temporary key vector.
  let keys=self.pages.iter().map(|page|self.records.locator_key(page)).collect::<Vec<_>>();
  self.child_closure=self.records.owned_child_closure(parent,&keys,None).map_err(dm_store::source_error::required)?;
  Ok(self)
 }
 pub(crate) fn page_count(&self)->usize{self.pages.len()} pub(crate) fn source_store(&self)->&dm_store::Store{self.records.store()}}
/// Private bounded authoring frontier. No addressed facade is issued until
/// both fresh pages and exact carried heads have been transferred Applied.
pub(crate) struct MemberCaptureWriter {
 records:PackedRecords,stage:Arc<ProducerStage>,pending:Vec<(String,Vec<u8>)>,
 dependencies:BTreeMap<Key,Vec<Key>>,carried:BTreeMap<Key,dm_store::ReadWitness>,bytes:usize,
 _lease:AllocationReservation,
}
impl MemberCaptureWriter {
 pub(crate) fn new(records:PackedRecords,stage:Arc<ProducerStage>)->io::Result<Self>{
  let lease=Arc::new(AllocationAccount::default()).try_reserve(OWNER_BYTES+128*1024,OWNER_BYTES+128*1024).ok_or_else(||pressure("owner member writer workspace"))?;
  Ok(Self{records,stage,pending:Vec::with_capacity(64),dependencies:BTreeMap::new(),carried:BTreeMap::new(),bytes:0,_lease:lease})
 }
 pub(crate) fn flush(&mut self)->io::Result<()>{
  // Recheck accepted carried HEADs before publishing any overlapping fresh key.
  // Packed exact admission then preserves existing identical immutable locators.
  if !self.carried.is_empty(){
   let rows:Vec<_>=self.carried.values().cloned().collect();
   if self.stage.retain_named(&rows,None).map_err(dm_store::source_error::required)?!=Commit::Applied{return Err(io::Error::new(io::ErrorKind::WouldBlock,"owner member carry conflict"));}
   self.carried.clear();
  }
  if !self.pending.is_empty(){
   if self.records.write_many_owned(&self.pending,&self.dependencies,&self.stage,None)?!=Commit::Applied{return Err(io::Error::new(io::ErrorKind::WouldBlock,"owner member publication conflict"));}
   self.pending.clear();self.dependencies.clear();self.bytes=0;
  }
  Ok(())
 }
 /// Publish fresh member pages and their complete parent rows atomically.
 /// Carried pages still require their original exact accepted HEAD handoff.
 pub(crate) fn flush_with_parents(&mut self,records:&PackedRecords,stage:&Arc<ProducerStage>,parents:&[(&str,&[u8])],edges:&BTreeMap<Key,Vec<Key>>)->io::Result<()> {
  if !self.records.store().same_store(records.store())||self.records.locator_key("").namespace!=records.locator_key("").namespace||!Arc::ptr_eq(&self.stage,stage){return Err(invalid("owner combined publication source mismatch"));}
  if parents.len()>64{return Err(pressure("owner combined parent row bound"));}
  if !self.carried.is_empty(){
   let rows:Vec<_>=self.carried.values().cloned().collect();
   if self.stage.retain_named(&rows,None).map_err(dm_store::source_error::required)?!=Commit::Applied{return Err(io::Error::new(io::ErrorKind::WouldBlock,"owner member carry conflict"));}
   self.carried.clear();
  }
  // Parent edge copies are admitted by their retained QueuedOwner leases;
  // this charge covers the merged borrowed row array and empty page edges.
  let slots=self.pending.len().checked_add(parents.len()).ok_or_else(||invalid("owner combined row overflow"))?;
  let scratch=slots.checked_mul(1024).and_then(|n|n.checked_add(16*1024)).ok_or_else(||invalid("owner combined scratch overflow"))?;
  let _scratch=Arc::new(AllocationAccount::default()).try_reserve(scratch,144*1024).ok_or_else(||pressure("owner combined row scratch"))?;
  let mut rows=Vec::with_capacity(slots);
  rows.extend(self.pending.iter().map(|(name,bytes)|(name.as_str(),bytes.as_slice())));
  rows.extend_from_slice(parents);
  let mut dependencies=edges.clone();
  for(key,children)in &self.dependencies{if dependencies.insert(key.clone(),children.clone()).is_some(){return Err(invalid("owner combined duplicate authored key"));}}
  if !rows.is_empty()&&self.records.write_many_borrowed_owned(&rows,&dependencies,&self.stage,None)?!=Commit::Applied{return Err(io::Error::new(io::ErrorKind::WouldBlock,"owner combined publication conflict"));}
  drop(rows);drop(dependencies);
  self.pending.clear();self.dependencies.clear();self.bytes=0;
  Ok(())
 }
 fn carry(&mut self,witness:dm_store::ReadWitness)->io::Result<()>{
  if witness.value_digest.is_none(){return Err(invalid("owner member carried page missing"));}
  if self.carried.len()>=64&&!self.carried.contains_key(&witness.key){self.flush()?;}
  if let Some(old)=self.carried.get(&witness.key){if old!=&witness{return Err(invalid("owner member carried head diverged"));}}
  self.carried.insert(witness.key.clone(),witness);Ok(())
 }
 fn push(&mut self,name:String,payload:Vec<u8>)->io::Result<()>{
  if payload.len()>OWNER_BYTES{return Err(pressure("owner member page bytes"));}
  if !self.pending.is_empty()&&(self.pending.len()>=64||self.bytes.saturating_add(payload.len())>OWNER_BYTES){self.flush()?;}
  if let Some((_,old))=self.pending.iter().find(|(key,_)|key==&name){if old!=&payload{return Err(invalid("owner member duplicate page identity"));}return Ok(());}
  self.bytes=self.bytes.checked_add(payload.len()).ok_or_else(||invalid("owner member publication byte overflow"))?;
  self.dependencies.insert(self.records.locator_key(&name),Vec::new());self.pending.push((name,payload));Ok(())
 }
}
#[derive(Clone)]
pub(crate) struct MemberSet(Arc<Source>);
impl Default for MemberSet { fn default() -> Self { static EMPTY:OnceLock<MemberSet>=OnceLock::new(); EMPTY.get_or_init(||{let account=account(); let metadata=account.reserve(std::mem::size_of::<Source>()+256); Self(Arc::new(Source{entries:Default::default(),records:None,ownership:None,child_closure:None,account,_metadata:metadata,witnesses:Default::default(),metadata_bytes:0,bindings:Default::default(),page_summaries:Default::default(),cache:Default::default()}))}).clone() } }
impl MemberSet {
    pub(crate) fn from_resident(rows: HashMap<String, Arc<[u8]>>) -> io::Result<Self> {
        let account = account();
        let charge = std::mem::size_of::<Source>() + rows.len() * (std::mem::size_of::<(String,Entry)>()+64) + rows.keys().map(String::capacity).sum::<usize>();
        let payload=rows.values().map(|row|row.len()+std::mem::size_of::<MemberBytes>()+64).sum::<usize>();
        let mut metadata=account.try_reserve(charge.saturating_add(payload),LIVE_BYTES).ok_or_else(||pressure("owner member resident budget"))?;
        let entries = rows.into_iter().map(|(key, bytes)| {
            let lease = metadata.split_off(bytes.len() + std::mem::size_of::<MemberBytes>() + 64).expect("precharged owner member row");
            (key, Entry::Resident(Arc::new(MemberBytes { backing:MemberBacking::Resident(bytes), _lease:lease })))
        }).collect();
        Ok(Self(Arc::new(Source { entries, records: None, ownership: None, child_closure:None, account, _metadata: metadata, witnesses:Default::default(),metadata_bytes:charge,bindings:Default::default(),page_summaries:Default::default(),cache: Default::default() })))
    }
    pub(crate) fn keys(&self) -> impl Iterator<Item = &String> { self.0.entries.keys() }
    pub(crate) fn contains_key(&self, key: &str) -> bool { self.0.entries.contains_key(key) }
    pub(crate) fn resident_bytes(&self) -> usize { self.0.metadata_bytes.saturating_add(self.0.child_closure.as_ref().map_or(0,dm_store::OwnedChildClosure::retained_bytes)) }
    pub(crate) fn ownership(&self) -> Option<&Arc<ProducerStage>> { self.0.ownership.as_ref() }
    pub(crate) fn bound_to(&self,records:&PackedRecords)->bool {
        self.0.records.as_ref().is_some_and(|source|source.store().same_store(records.store()))
    }
    pub(crate) fn resident_get(&self, key: &str) -> Option<Arc<MemberBytes>> {
        match self.0.entries.get(key) { Some(Entry::Resident(row)) => Some(row.clone()), _ => None }
    }
    /// Caller has acquired the exact immutable parent payload into this stage
    /// before decoding its complete member inventory. A locator alone is no license.
    pub(crate) fn metadata_reservation_bound(locators:&[MemberLocator])->usize{
        // One member can occupy one page: include every page-index/string copy
        // and conservative tree-node/Vec growth overhead before allocating.
        locators.iter().fold(std::mem::size_of::<Source>()+4096,|total,row|total.saturating_add(row.key.capacity().saturating_mul(2)).saturating_add(row.page.capacity().saturating_mul(8)).saturating_add(2048))
    }
    pub(crate) fn open(records: PackedRecords, ownership: Arc<ProducerStage>, locators: Vec<MemberLocator>) -> io::Result<Self> {
        if locators.len() > MEMBERS { return Err(pressure("owner member count")); }
        let admitted=reserve_scratch(Self::metadata_reservation_bound(&locators).saturating_add(64*1024))?;
        Self::open_admitted(records,ownership,locators,admitted)
    }
    pub(crate) fn open_admitted(records:PackedRecords,ownership:Arc<ProducerStage>,locators:Vec<MemberLocator>,lease:AllocationReservation)->io::Result<Self>{
        let prepared=Self::prepare_admitted(records,ownership,locators,lease)?;
        Self::finish_many(vec![prepared])?.pop().ok_or_else(||invalid("owner member singleton missing"))
    }
    pub(crate) fn prepare_admitted(records:PackedRecords,ownership:Arc<ProducerStage>,locators:Vec<MemberLocator>,mut lease:AllocationReservation)->io::Result<PreparedMemberSet>{
        if locators.len()>MEMBERS{return Err(pressure("owner member count"));}
        let projected=Self::metadata_reservation_bound(&locators);
        let account=account();
        if !Arc::ptr_eq(lease.account(),&account){return Err(invalid("owner member admission account"));}
        let wire_lease=lease.split_off(64*1024).ok_or_else(||invalid("owner member witness admission"))?;
        // Verify the caller admitted the full metadata frontier before allocation.
        let probe=lease.split_off(projected).ok_or_else(||invalid("owner member metadata admission"))?;
        drop(lease);let mut lease=probe;
        let mut total = 0usize; let mut pages = BTreeSet::new(); let mut entries = BTreeMap::new();let mut bindings=BTreeMap::<String,Vec<(u16,usize,[u8;32])>>::new();let mut page_summaries=BTreeMap::new();
        let mut metadata = std::mem::size_of::<Source>() + 4096;
        for row in locators {
            if !row.valid() { return Err(invalid("owner member locator policy")); }
            total = total.checked_add(row.length).ok_or_else(|| invalid("owner member extent overflow"))?;
            metadata = metadata.saturating_add(row.key.capacity() * 2 + row.page.capacity() + 256);
            let summary=(row.page_count as usize,row.page_bytes);
            if page_summaries.get(&row.page).is_some_and(|saved|*saved!=summary){return Err(invalid("owner member page summary disagreement"));}
            page_summaries.insert(row.page.clone(),summary);
            let page_bindings=bindings.entry(row.page.clone()).or_default();
            if page_bindings.len()>=64||page_bindings.iter().any(|(ordinal,_,_)|*ordinal==row.ordinal){return Err(invalid("owner member page ordinal inventory"));}
            page_bindings.push((row.ordinal,row.length,row.digest));
            pages.insert(row.page.clone());
            if total > OWNER_BYTES || metadata > LIVE_BYTES || pages.len() > 64 { return Err(pressure("owner member inventory budget")); }
            if entries.insert(row.key.clone(), Entry::Addressed(row)).is_some() { return Err(invalid("duplicate owner member key")); }
        }
        for(page,rows)in &bindings{let(count,bytes)=page_summaries[page];if count!=0{
            let minimum=6+count*4+rows.iter().map(|(_,length,_)|*length).sum::<usize>();
            if minimum>bytes||(rows.len()==count&&minimum!=bytes){return Err(invalid("owner member page framing summary"));}
        }}
        Ok(PreparedMemberSet{records,ownership,account,child_closure:None,lease,wire_lease,projected,metadata,entries,pages,bindings,page_summaries})
    }
    pub(crate) fn finish_many(prepared:Vec<PreparedMemberSet>)->io::Result<Vec<Self>>{
        if prepared.len()>32{return Err(pressure("owner member prepared cohort count"));}
        let Some(first)=prepared.first()else{return Ok(Vec::new());};
        let mut keys=BTreeSet::new();
        for row in &prepared {
            if !Arc::ptr_eq(&row.ownership,&first.ownership)||!row.records.store().same_store(first.records.store())||row.records.locator_key("__probe")!=first.records.locator_key("__probe"){return Err(invalid("owner member cohort source mismatch"));}
            for page in &row.pages{keys.insert(row.records.locator_key(page));if keys.len()>64{return Err(pressure("owner member prepared page cohort"));}}
        }
        let keys=keys.into_iter().collect::<Vec<_>>();
        let observed=first.records.store().witness_many(&keys,64*1024,None).map_err(dm_store::source_error::required)?;
        if observed.len()!=keys.len()||observed.iter().zip(&keys).any(|(row,key)|&row.key!=key||row.value_digest.is_none()){return Err(invalid("owner member source page missing or mismatched"));}
        // A live immutable parent closure can own the page without another
        // stage edge. Current page HEAD validation above remains mandatory.
        let proof_scratch=if prepared.iter().any(|row|row.child_closure.is_some()){reserve_scratch(64*1024).ok()}else{None};
        if let Some(scratch)=proof_scratch{
            let uncovered=observed.iter().filter(|witness|prepared.iter().any(|row|
                row.pages.contains(&witness.key.name)
                && !row.child_closure.as_ref().is_some_and(|proof|proof.covers(row.records.store(),&row.ownership,&witness.key))
            )).cloned().collect::<Vec<_>>();
            if !uncovered.is_empty()&&first.ownership.retain_named(&uncovered,None).map_err(dm_store::source_error::required)?!=Commit::Applied{return Err(io::Error::new(io::ErrorKind::WouldBlock,"owner member source retention conflict"));}
            drop(uncovered);drop(scratch);
        }else if !observed.is_empty()&&first.ownership.retain_named(&observed,None).map_err(dm_store::source_error::required)?!=Commit::Applied{return Err(io::Error::new(io::ErrorKind::WouldBlock,"owner member source retention conflict"));}
        let mut result=Vec::with_capacity(prepared.len());let mut wire_leases=Vec::with_capacity(prepared.len());
        for row in prepared {
            let witnesses=row.pages.iter().map(|page|{let key=row.records.locator_key(page);let at=keys.binary_search(&key).map_err(|_|invalid("owner member cohort witness absent"))?;Ok(observed[at].clone())}).collect::<io::Result<Vec<_>>>()?;
            let(source,wire)=Self::finish_observed(row,witnesses)?;result.push(source);wire_leases.push(wire);
        }
        drop(observed);drop(keys);drop(wire_leases);Ok(result)
    }
    fn finish_observed(prepared:PreparedMemberSet,observed:Vec<dm_store::ReadWitness>)->io::Result<(Self,AllocationReservation)>{
        let PreparedMemberSet{records,ownership,account,child_closure,mut lease,wire_lease,projected,mut metadata,entries,pages,bindings,page_summaries}=prepared;
        metadata=metadata.saturating_add(observed.iter().map(|row|row.key.namespace.capacity()+row.key.name.capacity()+row.value_digest.as_ref().map_or(0,String::capacity)+256).sum::<usize>());
        if metadata>projected{return Err(pressure("owner member metadata allowance"));}
        let witnesses:BTreeMap<String,dm_store::ReadWitness>=pages.into_iter().zip(observed).collect();
        // Charge retained capacities and conservative BTree node overhead. The
        // empty payload cache owns no bucket allocation until a demanded read.
        let mut retained=std::mem::size_of::<Source>()+4096;
        for(key,entry)in &entries{if let Entry::Addressed(row)=entry{
            retained=retained.saturating_add(key.capacity()+row.key.capacity()+row.page.capacity()+std::mem::size_of::<(String,Entry)>()+256);
        }}
        for(page,rows)in &bindings{retained=retained.saturating_add(page.capacity()+rows.capacity()*std::mem::size_of::<(u16,usize,[u8;32])>()+std::mem::size_of::<(String,Vec<(u16,usize,[u8;32])>)>()+256);}
        for(page,_)in &page_summaries{retained=retained.saturating_add(page.capacity()+std::mem::size_of::<(String,(usize,usize))>()+256);}
        for(page,row)in &witnesses{retained=retained.saturating_add(page.capacity()+row.key.namespace.capacity()+row.key.name.capacity()+row.value_digest.as_ref().map_or(0,String::capacity)+std::mem::size_of::<(String,dm_store::ReadWitness)>()+256);}
        if retained>projected{return Err(pressure("owner member retained metadata allowance"));}
        // The cohort keeps every wire lease until shared witness/key buffers
        // drop; this lease now charges only the retained facade metadata.
        lease.resize(retained);
        Ok((Self(Arc::new(Source { entries, records: Some(records), ownership: Some(ownership), child_closure, account, _metadata: lease, witnesses,metadata_bytes:retained,bindings,page_summaries,cache: Default::default() })),wire_lease))
    }
    pub(crate) fn get(&self, key: &str) -> io::Result<Option<Arc<MemberBytes>>> {self.get_inner(key).map_err(required)}
    fn get_inner(&self, key: &str) -> io::Result<Option<Arc<MemberBytes>>> {
        let Some(entry) = self.0.entries.get(key) else { return Ok(None); };
        let row = match entry { Entry::Resident(bytes) => return Ok(Some(bytes.clone())), Entry::Addressed(row) => row };
        let mut cache = self.0.cache.lock().map_err(|_| invalid("owner member cache poisoned"))?;
        if !cache.contains_key(&row.page) {
            // Reserve raw transport plus worst bounded decoded backing BEFORE I/O.
            // Eviction cannot release leases held by escaped MemberBytes.
            cache.clear();
            let (certified_count,certified_bytes)=*self.0.page_summaries.get(&row.page).ok_or_else(||invalid("owner member page summary absent"))?;
            let maximum=if certified_count==0{OWNER_BYTES}else{certified_bytes};
            let maximum_rows=if certified_count==0{64}else{certified_count};
            let structural=maximum_rows*std::mem::size_of::<std::ops::Range<usize>>()+std::mem::size_of::<PayloadPage>()+4096;
            let allowance = 2 * maximum + structural;
            let mut page_lease=self.0.account.try_reserve(allowance,LIVE_BYTES).ok_or_else(||pressure("owner member live payload budget"))?;
            let records = self.0.records.as_ref().ok_or_else(|| invalid("owner member source absent"))?;
            let ownership = self.0.ownership.as_ref().ok_or_else(|| invalid("owner member ownership absent"))?;
            let bytes = records.read_many_owned_receipts(&[row.page.clone()], maximum, maximum, ownership, None).map_err(dm_store::source_error::required)?
                .pop().flatten().ok_or_else(|| invalid("owner member page missing"))?.0;
            if certified_count!=0&&bytes.len()!=certified_bytes{return Err(invalid("owner member page byte summary"));}
            if row.page != format!("member-page:{:x}", Sha256::digest(&bytes)) { return Err(invalid("owner member page SHA")); }
            if bytes.get(..4) != Some(MAGIC.as_slice()) { return Err(invalid("owner member page schema")); }
            let count = u16::from_le_bytes(bytes.get(4..6).ok_or_else(|| invalid("owner member page count"))?.try_into().unwrap()) as usize;
            if certified_count!=0&&count!=certified_count{return Err(invalid("owner member page count summary"));}
            if count == 0 || count > 64 { return Err(invalid("owner member page count")); }
            let mut at = 6usize; let mut extents = Vec::with_capacity(count);
            for _ in 0..count {
                let stop = at.checked_add(4).ok_or_else(|| invalid("owner member page overflow"))?;
                let length = u32::from_le_bytes(bytes.get(at..stop).ok_or_else(|| invalid("owner member page framing"))?.try_into().unwrap()) as usize;
                at = stop; let end = at.checked_add(length).ok_or_else(|| invalid("owner member row overflow"))?;
                if length > MEMBER_BYTES || end > bytes.len() { return Err(invalid("owner member page row extent")); }
                extents.push(at..end); at = end;
            }
            if at != bytes.len() { return Err(invalid("owner member page trailing bytes")); }
            // Validate EVERY recorded locator for this page before caching rows.
            for (ordinal,length,digest) in self.0.bindings.get(&row.page).ok_or_else(||invalid("owner member page binding absent"))? {
                let extent=extents.get(*ordinal as usize).ok_or_else(||invalid("owner member ordinal"))?;
                if extent.len()!=*length||Sha256::digest(&bytes[extent.clone()]).as_slice()!=digest{return Err(invalid("owner member payload binding"));}
            }
            let page_charge=bytes.len()+extents.capacity()*std::mem::size_of::<std::ops::Range<usize>>()+std::mem::size_of::<PayloadPage>()+256;
            // The full peak lease includes the transient Vec-to-Arc copy.
            if page_charge>allowance{return Err(invalid("owner member page allocation bound"));}
            let payload=Arc::from(bytes.as_slice());drop(bytes);
            page_lease.resize(page_charge);
            let page=Arc::new(PayloadPage{bytes:payload,extents,_lease:page_lease,_ownership:ownership.clone()});
            cache.insert(row.page.clone(),page);
        }
        let source=cache.get(&row.page).ok_or_else(||invalid("owner member cached page"))?.clone();
        let extent=source.extents.get(row.ordinal as usize).ok_or_else(||invalid("owner member cached ordinal"))?.clone();
        if extent.len()!=row.length{return Err(invalid("owner member cached extent"));}
        let charge=std::mem::size_of::<MemberBytes>()+128;
        let lease=self.0.account.try_reserve(charge,LIVE_BYTES).ok_or_else(||pressure("owner member escaped view budget"))?;
        Ok(Some(Arc::new(MemberBytes{backing:MemberBacking::Page{source,extent},_lease:lease})))
    }
    /// Rebuild only affected bounded member blocks. Exact untouched page sources
    /// retain their immutable closure while the old parent stage remains live.
    pub(crate) fn capture_owned(records: &PackedRecords, stage: &Arc<ProducerStage>, expected: &[String], changed: &HashMap<String, Arc<[u8]>>, inherited: &Self) -> io::Result<(Self, Vec<MemberLocator>, Vec<Key>)> {
        let mut writer=MemberCaptureWriter::new(records.clone(),stage.clone())?;
        let (locators,children)=Self::capture_prepared(&mut writer,expected,changed,inherited)?;
        writer.flush()?;drop(writer);
        let source=Self::open(records.clone(),stage.clone(),locators.clone())?;
        Ok((source,locators,children))
    }
    pub(crate) fn capture_prepared(writer:&mut MemberCaptureWriter,expected:&[String],changed:&HashMap<String,Arc<[u8]>>,inherited:&Self)->io::Result<(Vec<MemberLocator>,Vec<Key>)>{
        let records=writer.records.clone();
        if expected.len() > MEMBERS { return Err(pressure("owner member count")); }
        let capture_account=account();
        let payload_bound=expected.iter().try_fold(0usize,|total,key|{
            let length=changed.get(key).map(|bytes|bytes.len()).or_else(||match inherited.0.entries.get(key){Some(Entry::Resident(bytes))=>Some(bytes.len()),Some(Entry::Addressed(row))=>Some(row.length),None=>None}).ok_or_else(||invalid("owner member producer missing"))?;
            if length>MEMBER_BYTES{return Err(pressure("owner member bytes"));}
            total.checked_add(length).filter(|sum|*sum<=OWNER_BYTES).ok_or_else(||pressure("owner member aggregate bytes"))
        })?;
        let allowance=payload_bound+expected.len()*260+64*1024+4096;
        let capture_lease=capture_account.try_reserve(allowance,LIVE_BYTES).ok_or_else(||pressure("owner member capture scratch budget"))?;
        let mut seen = BTreeSet::new(); let mut total = 0usize;
        for key in expected {
            if !canonical(key) || !seen.insert(key) { return Err(invalid("owner member key inventory")); }
            let length = if let Some(bytes) = changed.get(key) { bytes.len() } else { match inherited.0.entries.get(key) { Some(Entry::Resident(bytes)) => bytes.len(), Some(Entry::Addressed(row)) => row.length, None => return Err(invalid("owner member producer missing")) } };
            if length > MEMBER_BYTES { return Err(pressure("owner member bytes")); }
            total = total.checked_add(length).ok_or_else(|| invalid("owner member total overflow"))?;
            if total > OWNER_BYTES { return Err(pressure("owner member aggregate bytes")); }
        }
        let mut locators = Vec::with_capacity(expected.len()); let mut children = BTreeSet::new();
        for block in expected.chunks(64) {
            let carry = inherited.0.records.as_ref().is_some_and(|source| source.store().same_store(records.store()))
                && inherited.0.ownership.is_some() && block.iter().all(|key| !changed.contains_key(key) && matches!(inherited.0.entries.get(key), Some(Entry::Addressed(_))))
                && block.iter().filter_map(|key| match &inherited.0.entries[key] { Entry::Addressed(row) => Some(&row.page), _ => None }).collect::<BTreeSet<_>>().len() == 1;
            if carry {
                let rows = block.iter().map(|key| match &inherited.0.entries[key] { Entry::Addressed(row) => row.clone(), _ => unreachable!() }).collect::<Vec<_>>();
                let key = records.locator_key(&rows[0].page);
                let witness=inherited.0.witnesses.get(&rows[0].page).ok_or_else(||invalid("owner member source witness absent"))?.clone();
                writer.carry(witness)?;
                children.insert(key); locators.extend(rows); continue;
            }
            let projected=block.iter().try_fold(MAGIC.len()+2,|sum,key|{let length=changed.get(key).map_or_else(||match &inherited.0.entries[key]{Entry::Resident(bytes)=>bytes.len(),Entry::Addressed(row)=>row.length},|bytes|bytes.len());sum.checked_add(4+length).ok_or_else(||invalid("owner member page size overflow"))})?;
            if projected>OWNER_BYTES{return Err(pressure("owner member page bytes"));}
            let mut payload = Vec::with_capacity(projected); payload.extend_from_slice(MAGIC); payload.extend_from_slice(&(block.len() as u16).to_le_bytes());
            let mut rows = Vec::with_capacity(block.len());
            for (ordinal, key) in block.iter().enumerate() {
                let inherited_bytes = if changed.contains_key(key) { None } else { Some(inherited.get(key)?.ok_or_else(|| invalid("owner member demanded producer missing"))?) };
                let bytes = changed.get(key).map(|bytes| bytes.as_ref()).unwrap_or_else(|| inherited_bytes.as_ref().unwrap().as_ref().as_ref());
                if payload.len().saturating_add(4 + bytes.len()) > OWNER_BYTES { return Err(pressure("owner member page bytes")); }
                payload.extend_from_slice(&(bytes.len() as u32).to_le_bytes()); payload.extend_from_slice(bytes);
                rows.push(MemberLocator { key: key.clone(), page: String::new(), ordinal: ordinal as u16, digest: Sha256::digest(bytes).into(), length: bytes.len(),page_count:block.len() as u16,page_bytes:0 });
            }
            let page_bytes=payload.len();
            let name = format!("member-page:{:x}", Sha256::digest(&payload)); let key = records.locator_key(&name);
            writer.push(name.clone(),payload)?;
            for row in &mut rows { row.page = name.clone();row.page_bytes=page_bytes; } children.insert(key); locators.extend(rows);
        }
        if children.len() > 64 { return Err(pressure("owner member page fanout")); }
        drop(capture_lease);
        Ok((locators,children.into_iter().collect()))
    }
}
