//! Ordered immutable typed segments with bounded fallible reads and overlays.
use crate::typed_pages::{TypedPages,PageHandle};
use serde::{Serialize,Deserialize,de::DeserializeOwned};
use std::{collections::BTreeMap,io,ops::Range,sync::{Arc,Mutex}};
use sha2::{Digest,Sha256};
struct IdentitySink(Sha256);
impl io::Write for IdentitySink {fn write(&mut self,bytes:&[u8])->io::Result<usize>{self.0.update(bytes);Ok(bytes.len())}fn flush(&mut self)->io::Result<()>{Ok(())}}
fn identity_part<T:Serialize+?Sized>(sink:&mut IdentitySink,value:&T)->io::Result<()> {value.serialize(&mut rmp_serde::Serializer::new(sink)).map_err(io::Error::other)}
fn invalid(message:&'static str)->io::Error {io::Error::new(io::ErrorKind::InvalidData,message)}
pub enum TableSegment<T> {
    DirectoryRange {store:Arc<Mutex<TypedPages<T>>>,directory:Arc<crate::typed_snapshot::Reader>,start:usize,end:usize},
    Resident(Arc<[T]>),
    ResidentRange {rows:Arc<[T]>,start:usize,end:usize},
    Addressed {store:Arc<Mutex<TypedPages<T>>>,page:PageHandle},
    AddressedRange {store:Arc<Mutex<TypedPages<T>>>,page:PageHandle,start:usize,end:usize},
}
impl<T> Clone for TableSegment<T> {fn clone(&self)->Self {match self {
    Self::DirectoryRange{store,directory,start,end}=>Self::DirectoryRange{store:store.clone(),directory:directory.clone(),start:*start,end:*end},
    Self::Resident(rows)=>Self::Resident(Arc::clone(rows)),
    Self::ResidentRange {rows,start,end}=>Self::ResidentRange {rows:rows.clone(),start:*start,end:*end},
    Self::Addressed {store,page}=>Self::Addressed {store:Arc::clone(store),page:page.clone()},
    Self::AddressedRange {store,page,start,end}=>Self::AddressedRange {store:store.clone(),page:page.clone(),start:*start,end:*end},
}}}
#[derive(Serialize,Deserialize)]
pub struct PageSliceRef {pub page:PageHandle,pub start:usize,pub end:usize,#[serde(skip)]pub(crate) source_lease:Option<Arc<crate::retained_memory::AllocationReservation>>}
impl Clone for PageSliceRef{fn clone(&self)->Self{let source_lease=self.source_lease.as_ref().map(|lease|Arc::new(lease.account().reserve(std::mem::size_of::<Self>()*2+self.page.digest.capacity()+128+self.page.source.as_ref().map_or(0,|source|source.metadata_bytes()))));Self{page:self.page.clone(),start:self.start,end:self.end,source_lease}}}
impl std::fmt::Debug for PageSliceRef{fn fmt(&self,f:&mut std::fmt::Formatter)->std::fmt::Result{f.debug_struct("PageSliceRef").field("page",&self.page).field("start",&self.start).field("end",&self.end).finish()}}
impl PageSliceRef{pub(crate) fn charge_source(&self,ledger:&mut crate::retained_memory::RetainedMemoryLedger){if let Some(lease)=&self.source_lease{lease.account().charge(ledger);}}}
impl<T> TableSegment<T> {
 fn len(&self)->usize {match self {Self::Resident(rows)=>rows.len(),Self::Addressed {page,..}=>page.rows,Self::DirectoryRange{start,end,..}|Self::ResidentRange {start,end,..}|Self::AddressedRange {start,end,..}=>end.saturating_sub(*start)}}
 fn valid(&self)->bool {match self {Self::DirectoryRange{directory,start,end,..}=>start<=end&&*end<=directory.len(),Self::ResidentRange {rows,start,end}=>start<=end&&*end<=rows.len(),Self::AddressedRange {page,start,end,..}=>start<=end&&*end<=page.rows,_=>true}}
 fn slice(&self,start:usize,end:usize)->Self {match self {
  Self::DirectoryRange{store,directory,start:base,..}=>Self::DirectoryRange{store:store.clone(),directory:directory.clone(),start:base+start,end:base+end},
  Self::Resident(rows)=>Self::ResidentRange {rows:rows.clone(),start,end},
  Self::ResidentRange {rows,start:base,..}=>Self::ResidentRange {rows:rows.clone(),start:base+start,end:base+end},
  Self::Addressed {store,page}=>Self::AddressedRange {store:store.clone(),page:page.clone(),start,end},
  Self::AddressedRange {store,page,start:base,..}=>Self::AddressedRange {store:store.clone(),page:page.clone(),start:base+start,end:base+end},
 }}
}
/// Charge whole retained allocations, including backing stores, rather than
/// only the visible slice. Shared allocations are counted once within this set.
pub(crate) fn charge_retained_segments<T:Serialize+DeserializeOwned>(segments:&Vec<TableSegment<T>>,row_charge:impl Fn(&[T])->usize,ledger:&mut crate::retained_memory::RetainedMemoryLedger) {
    ledger.add_owned(segments.capacity().saturating_mul(std::mem::size_of::<TableSegment<T>>()));
    for segment in segments {match segment {
        TableSegment::DirectoryRange{store,directory,..}=>{directory.charge(ledger);store.lock().unwrap_or_else(|error|error.into_inner()).charge_retained(ledger);},
        TableSegment::Resident(rows)|TableSegment::ResidentRange {rows,..}=>{
            let bytes=rows.len().saturating_mul(std::mem::size_of::<T>()).saturating_add(32).saturating_add(row_charge(rows));
            ledger.add_shared(Arc::as_ptr(rows),bytes);
        }
        TableSegment::Addressed {store,page}|TableSegment::AddressedRange {store,page,..}=>{
            ledger.add_owned(page.digest.capacity());
            store.lock().unwrap_or_else(|error|error.into_inner()).charge_retained(ledger);
        }
    }}
}
// Hash logical immutable runs, not incidental append/slice boundaries.
// Equal addressed handles authenticate identical typed rows; resident runs
// coalesce only when they share the exact immutable allocation and offsets.
enum IdentitySpan<'a,T> {Directory(&'a Arc<crate::typed_snapshot::Reader>,usize,usize),Resident(&'a Arc<[T]>,usize,usize),Addressed(&'a PageHandle,usize,usize)}
impl<'a,T> IdentitySpan<'a,T> {
 fn from_segment(segment:&'a TableSegment<T>,start:usize,end:usize)->Self {match segment {
  TableSegment::DirectoryRange{directory,start:base,..}=>Self::Directory(directory,base+start,base+end),
  TableSegment::Resident(rows)=>Self::Resident(rows,start,end),
  TableSegment::ResidentRange {rows,start:base,..}=>Self::Resident(rows,base+start,base+end),
  TableSegment::Addressed {page,..}=>Self::Addressed(page,start,end),
  TableSegment::AddressedRange {page,start:base,..}=>Self::Addressed(page,base+start,base+end),
 }}
 fn extend(&mut self,next:&Self)->bool {match (self,next) {
  (Self::Directory(a,_,end),Self::Directory(b,start,stop)) if a.same_source(b)&&*end==*start=>{*end=*stop;true},
  (Self::Resident(a,_,end),Self::Resident(b,start,stop)) if Arc::ptr_eq(*a,*b)&&*end==*start=>{*end=*stop;true},
  (Self::Addressed(a,_,end),Self::Addressed(b,start,stop)) if *a==*b&&*end==*start=>{*end=*stop;true},_=>false,
 }}
 fn write(&self,sink:&mut IdentitySink)->io::Result<()> where T:Serialize {match self {
  Self::Directory(source,start,end)=>{for row in source.slices(*start,*end)?{identity_part(sink,&1u8)?;identity_part(sink,&(&row.page,row.start,row.end))?;}Ok(())},
  Self::Resident(rows,start,end)=>{identity_part(sink,&0u8)?;identity_part(sink,&rows[*start..*end])},
  Self::Addressed(page,start,end)=>{identity_part(sink,&1u8)?;identity_part(sink,&(page,start,end))},
 }}
}
/// Ephemeral immutable-prefix authority. It is never an output/cache identity.
/// Independent mutations mint independent tokens, even after an exact clone.
#[derive(Clone,Default)]
pub struct PrefixVersion(Arc<()>);
#[derive(Clone)]
pub struct RowLicense {origin:PrefixVersion,version:RowVersion,index:usize}
/// Exact bounded window of producer row provenance. Retained row handles
/// prevent allocation reuse from aliasing a previously issued license.
#[derive(Clone)]
pub struct RowRangeLicense {rows:Arc<[RowLicense]>}
impl RowRangeLicense {
 pub fn matches(&self,other:&Self)->bool{self.rows.len()==other.rows.len()&&self.rows.iter().zip(other.rows.iter()).all(|(a,b)|a.index==b.index&&Arc::ptr_eq(&a.origin.0,&b.origin.0)&&a.version.matches(&b.version))}
 pub fn resident_bytes(&self)->usize{std::mem::size_of::<Self>()+32+self.rows.len()*(std::mem::size_of::<RowLicense>()+64)}
}
#[derive(Clone)]
enum RowVersion {Initial,Append(u64),Changed(PrefixVersion)}
impl RowVersion {fn matches(&self,other:&Self)->bool{match(self,other){(Self::Initial,Self::Initial)=>true,(Self::Append(a),Self::Append(b))=>a==b,(Self::Changed(a),Self::Changed(b))=>Arc::ptr_eq(&a.0,&b.0),_=>false}}}
#[derive(Clone)]
pub struct PrefixLicense {version:PrefixVersion,extent:usize}
impl PrefixVersion {
 pub fn revoke(&mut self){self.0=Arc::new(());}
 pub fn license(&self,extent:usize)->PrefixLicense{PrefixLicense{version:self.clone(),extent}}
 pub fn accepts(&self,license:&PrefixLicense,extent:usize)->bool{extent>=license.extent&&Arc::ptr_eq(&self.0,&license.version.0)}
}
/// Shared logical row provenance. Representation changes preserve it; any
/// mutable existing-row access revokes that row before exposing the borrow.
#[derive(Clone)]
pub struct RowChangeCheckpoint {origin:PrefixVersion,position:usize,token:PrefixVersion}
#[derive(Clone,Default)]
struct MutationJournal {base:usize,floor:PrefixVersion,events:im::Vector<(PrefixVersion,Range<usize>)>}
impl MutationJournal {
 fn checkpoint(&self,origin:&PrefixVersion)->RowChangeCheckpoint{RowChangeCheckpoint{origin:origin.clone(),position:self.base+self.events.len(),token:self.events.back().map(|(token,_)|token.clone()).unwrap_or_else(||self.floor.clone())}}
 // Authenticate the exact accepted branch before consulting its change ranges.
 fn offset(&self,origin:&PrefixVersion,checkpoint:&RowChangeCheckpoint)->Option<usize>{
  if !Arc::ptr_eq(&origin.0,&checkpoint.origin.0)||checkpoint.position<self.base||checkpoint.position>self.base.checked_add(self.events.len())?{return None;}
  let offset=checkpoint.position-self.base;
  let token=if offset==0{&self.floor}else{&self.events.get(offset-1)?.0};
  Arc::ptr_eq(&token.0,&checkpoint.token.0).then_some(offset)
 }
 fn since(&self,origin:&PrefixVersion,checkpoint:&RowChangeCheckpoint)->Option<Vec<Range<usize>>>{
  let offset=self.offset(origin,checkpoint)?;
  Some((offset..self.events.len()).map(|ordinal|self.events.get(ordinal).expect("bounded journal ordinal").1.clone()).collect())
 }
 fn prefix_unchanged_since(&self,origin:&PrefixVersion,checkpoint:&RowChangeCheckpoint,extent:usize)->Option<bool>{
  let offset=self.offset(origin,checkpoint)?;
  Some((offset..self.events.len()).all(|ordinal|self.events.get(ordinal).is_some_and(|(_,range)|range.start>=extent)))
 }
 fn record(&mut self,range:Range<usize>){self.events.push_back((PrefixVersion::default(),range));if self.events.len()>4096{if let Some((token,_))=self.events.pop_front(){self.base+=1;self.floor=token;}}}
}
#[derive(Clone,Copy)]
struct AppendRun {end:usize,serial:u64}
#[derive(Clone,Default)]
pub struct RowVersions {
 whole:PrefixVersion,origin:PrefixVersion,rows:im::OrdMap<usize,PrefixVersion>,appends:im::OrdMap<usize,AppendRun>,
 // Exact clones share the issuer. Independent append branches cannot reuse
 // a row serial even when their dense index ranges happen to be identical.
 issuer:Arc<std::sync::atomic::AtomicU64>,journal:MutationJournal,
}
impl RowVersions {
 pub fn range_license(&self,start:usize,end:usize,len:usize)->Option<RowRangeLicense>{if start>end||end>len||end-start>256{return None;}Some(RowRangeLicense{rows:(start..end).map(|index|RowLicense{origin:self.origin.clone(),version:self.version(index),index}).collect::<Vec<_>>().into()})}
 pub fn license(&self,index:usize,len:usize)->Option<RowLicense>{(index<len).then(||RowLicense{origin:self.origin.clone(),version:self.version(index),index})}
 pub fn accepts(&self,license:&RowLicense,len:usize)->bool{license.index<len&&Arc::ptr_eq(&self.origin.0,&license.origin.0)&&self.version(license.index).matches(&license.version)}
 fn version(&self,index:usize)->RowVersion{
  if let Some(version)=self.rows.get(&index){return RowVersion::Changed(version.clone());}
  if let Some((start,run))=self.appends.range(..=index).next_back(){if index<run.end{return RowVersion::Append(run.serial+(index-start)as u64);}}
  RowVersion::Initial
 }
 fn admit(&mut self){if self.rows.len()+self.appends.len()>=65536{self.revoke();}}
 pub fn mutate(&mut self,index:usize){self.whole.revoke();if !self.rows.contains_key(&index){self.admit();}self.rows.insert(index,PrefixVersion::default());self.journal.record(index..index+1);}
 pub fn append(&mut self,start:usize,end:usize){
  if start>=end{return;}
  self.whole.revoke();
  self.journal.record(start..end);
  use std::sync::atomic::Ordering;
  let count=(end-start)as u64;
  let serial=match self.issuer.fetch_update(Ordering::Relaxed,Ordering::Relaxed,|current|current.checked_add(count)){
   Ok(serial)=>serial,
   Err(_)=>{self.revoke();self.issuer=Arc::new(std::sync::atomic::AtomicU64::new(count));0}
  };
  if let Some((old_start,run))=self.appends.iter().next_back(){
   let old_start=*old_start;let run=*run;
   if run.end==start&&run.serial.checked_add((run.end-old_start)as u64)==Some(serial){
    self.appends.insert(old_start,AppendRun{end,serial:run.serial});return;
   }
  }
  self.admit();self.appends.insert(start,AppendRun{end,serial});
 }
 pub fn revoke(&mut self){self.whole.revoke();self.origin.revoke();self.rows.clear();self.appends.clear();self.journal=Default::default();}
 // Runtime producer lineage only. This never becomes a durable content key.
 pub(crate) fn prefix_unchanged_from(&self,previous:&Self,extent:usize)->Option<bool>{self.journal.prefix_unchanged_since(&self.origin,&previous.checkpoint(),extent)}
 pub(crate) fn same_complete_source(&self,other:&Self)->bool{Arc::ptr_eq(&self.whole.0,&other.whole.0)}
 pub fn checkpoint(&self)->RowChangeCheckpoint{self.journal.checkpoint(&self.origin)}
 pub fn changes_since(&self,checkpoint:&RowChangeCheckpoint)->Option<Vec<Range<usize>>>{self.journal.since(&self.origin,checkpoint)}
 pub fn bytes(&self)->usize{(self.rows.len()+self.appends.len())*128+self.journal.events.len()*80+192}
}
// Exact source proofs share immutable entries across snapshots. The account
// follows old snapshots and later admissions; no frozen byte charge is reused.
struct IdentityEntry { value:String, _lease:crate::retained_memory::AllocationReservation }
const WHOLE_SOURCE_IDENTITY:(usize,usize)=(0,usize::MAX);
struct IdentityMemo { min_start:usize,max_end:usize,rows:BTreeMap<(usize,usize),Arc<IdentityEntry>>, account:Arc<crate::retained_memory::AllocationAccount>, structural:crate::retained_memory::AllocationReservation }
const IDENTITY_LIVE_LIMIT:usize=4*1024*1024;
impl Default for IdentityMemo {fn default()->Self{let account=Arc::new(crate::retained_memory::AllocationAccount::default());let structural=account.reserve(std::mem::size_of::<Self>()+64);Self{min_start:usize::MAX,max_end:0,rows:BTreeMap::new(),account,structural}}}
impl IdentityMemo {
 fn clear(&mut self){self.rows.clear();self.min_start=usize::MAX;self.max_end=0;self.resize();}
 fn invalidate(&mut self,start:usize,end:usize){
  // Whole-source proofs include length/layout; any actual write revokes them.
  let whole=self.rows.remove(&WHOLE_SOURCE_IDENTITY).is_some();
  if start>=self.max_end||end<=self.min_start{if whole{self.resize();}return;}
  self.rows.retain(|&(lo,hi),_|hi<=start||lo>=end);
  self.min_start=usize::MAX;self.max_end=0;
  for &(lo,hi) in self.rows.keys(){self.min_start=self.min_start.min(lo);self.max_end=self.max_end.max(hi);}
  self.resize();
 }
 fn fork(&self)->Self{let bytes=std::mem::size_of::<Self>()+64+self.rows.len()*96;let Some(structural)=self.account.try_reserve(bytes,IDENTITY_LIVE_LIMIT)else{return Self::default();};Self{min_start:self.min_start,max_end:self.max_end,rows:self.rows.clone(),account:self.account.clone(),structural}}
 fn resize(&mut self){self.structural.resize(std::mem::size_of::<Self>()+64+self.rows.len()*96);}
 fn insert(&mut self,key:(usize,usize),value:String){if self.rows.contains_key(&key)||self.rows.len()>=4096{return;}let bytes=value.capacity()+std::mem::size_of::<IdentityEntry>()+32;let structural_bytes=std::mem::size_of::<Self>()+64+(self.rows.len()+1)*96;let Some(mut lease)=self.account.try_reserve(bytes.saturating_add(structural_bytes),IDENTITY_LIVE_LIMIT)else{return;};let structural=lease.split_off(structural_bytes).expect("admitted identity metadata extent");self.structural=structural;self.rows.insert(key,Arc::new(IdentityEntry{value,_lease:lease}));if key!=WHOLE_SOURCE_IDENTITY{self.min_start=self.min_start.min(key.0);self.max_end=self.max_end.max(key.1);}}
}
pub struct TypedTable<T> {versions:RowVersions,prefix:PrefixVersion,segments:Vec<TableSegment<T>>,starts:Vec<usize>,rows:usize,tail:Vec<T>,overlays:BTreeMap<usize,T>,backing:Option<Arc<Mutex<TypedPages<T>>>>,identities:Arc<Mutex<IdentityMemo>>}
impl<T> Default for TypedTable<T> {fn default()->Self {Self {versions:Default::default(),prefix:PrefixVersion::default(),segments:Vec::new(),starts:Vec::new(),rows:0,tail:Vec::new(),overlays:BTreeMap::new(),backing:None,identities:Arc::new(Mutex::new(IdentityMemo::default()))}}}
impl<T:Clone+Serialize+DeserializeOwned> TypedTable<T> {
    pub fn from_rows(rows:Vec<T>)->Self {let mut table=Self::default();if !rows.is_empty() {table.starts.push(0);table.rows=rows.len();table.segments.push(TableSegment::Resident(rows.into()));}table}
    pub fn with_backing(mut self,backing:Option<Arc<Mutex<TypedPages<T>>>>)->Self {self.backing=backing;self}
    pub fn flush_backing(&self)->io::Result<()> {
        let mut seen=std::collections::BTreeSet::new();
        for store in self.backing.iter().chain(self.segments.iter().filter_map(|segment|match segment {TableSegment::DirectoryRange{store,..}|TableSegment::Addressed {store,..}|TableSegment::AddressedRange {store,..}=>Some(store),_=>None})) {
            if seen.insert(Arc::as_ptr(store) as usize) {store.lock().map_err(|_|invalid("typed store poisoned"))?.flush()?;}
        }Ok(())
    }
    /// Producer-owned per-row provenance. Append-only growth does not revoke
    /// existing rows; independent mutable clones mint independent row tokens.
    pub fn changes_checkpoint(&self)->RowChangeCheckpoint{self.versions.checkpoint()}
    pub fn changes_since(&self,checkpoint:&RowChangeCheckpoint)->Option<Vec<Range<usize>>>{self.versions.changes_since(checkpoint)}
    pub fn row_license(&self,index:usize)->Option<RowLicense>{self.versions.license(index,self.len())}
    pub fn row_range_license(&self,start:usize,end:usize)->Option<RowRangeLicense>{self.versions.range_license(start,end,self.len())}
    pub fn accepts_row(&self,license:&RowLicense)->bool{self.versions.accepts(license,self.len())}
    fn mutate_row(&mut self,index:usize){self.versions.mutate(index);}
    fn appended_rows(&mut self,start:usize,end:usize){self.invalidate_identity_range(start,end);self.versions.append(start,end);}
    pub fn prefix_license(&self)->PrefixLicense{self.prefix.license(self.len())}
    pub fn accepts_prefix(&self,license:&PrefixLicense)->bool{self.prefix.accepts(license,self.len())}
    pub fn len(&self)->usize {self.rows+self.tail.len()}
    pub fn is_empty(&self)->bool {self.len()==0}
    /// Exact immutable representation proof for a bounded logical range. Pages
    /// remain addressed; sparse replacements and resident tails contribute their
    /// actual typed rows. A different page partition may conservatively miss.
    fn detach_identities(&mut self){if Arc::strong_count(&self.identities)>1{let memo=self.identities.lock().unwrap_or_else(|e|e.into_inner()).fork();self.identities=Arc::new(Mutex::new(memo));}}
    fn invalidate_identities(&mut self) {self.detach_identities();let mut memo=self.identities.lock().unwrap_or_else(|e|e.into_inner());memo.clear();}
    /// A row write only changes proofs whose logical extent includes that row.
    /// Append-only growth cannot change an already admitted bounded window.
    /// Representation changes (such as sealing the tail) use the same extent
    /// rule because these identities also describe the immutable page layout.
    fn invalidate_identity_range(&mut self,start:usize,end:usize) {
        if start>=end{return;}
        self.detach_identities();let mut memo=self.identities.lock().unwrap_or_else(|e|e.into_inner());memo.invalidate(start,end);
    }
    /// Complete pinned directory/span authority without leaf descriptor hydration.
    pub(crate) fn source_identity(&self)->io::Result<[u8;32]>{
        const KEY:(usize,usize)=WHOLE_SOURCE_IDENTITY;
        if let Some(entry)=self.identities.lock().unwrap_or_else(|e|e.into_inner()).rows.get(&KEY){let value=&entry.value;if value.len()==64{let mut digest=[0u8;32];for(i,pair)in value.as_bytes().chunks_exact(2).enumerate(){let digit=|b:u8|if b<=b'9'{b-b'0'}else{b-b'a'+10};digest[i]=(digit(pair[0])<<4)|digit(pair[1]);}return Ok(digest);}}
        let mut hash=crate::source_identity::SourceHash::new(b"typed-table-source-context-v1");hash.part(&self.len())?;
        for segment in &self.segments{if !segment.valid(){return Err(invalid("typed source identity segment"));}match segment{
            TableSegment::DirectoryRange{directory,start,end,..}=>hash.part(&(0u8,directory.source_range_identity(*start,*end)?))?,
            TableSegment::Resident(rows)=>hash.part(&(1u8,rows.as_ref()))?,
            TableSegment::ResidentRange{rows,start,end}=>hash.part(&(1u8,&rows[*start..*end]))?,
            TableSegment::Addressed{page,..}=>hash.part(&(2u8,page,0usize,page.rows))?,
            TableSegment::AddressedRange{page,start,end,..}=>hash.part(&(2u8,page,start,end))?,
        }}
        hash.part(&self.tail)?;hash.part(&self.overlays)?;let digest=hash.finish();let value=digest.iter().map(|byte|format!("{byte:02x}")).collect::<String>();self.identities.lock().unwrap_or_else(|e|e.into_inner()).insert(KEY,value);Ok(digest)
    }
    pub fn range_identity(&self,start:usize,end:usize)->io::Result<String> {
        if start>end||end>self.len()||end-start>1024 {return Err(invalid("typed identity window exceeds bound"));}
        if let Some(identity)=self.identities.lock().unwrap_or_else(|e|e.into_inner()).rows.get(&(start,end)){return Ok(identity.value.clone());}
        let mut sink=IdentitySink(Sha256::new());sink.0.update(b"typed-logical-window-v2");identity_part(&mut sink,&(start,end))?;
        let mut cursor=start;
        while cursor<end&&cursor<self.rows {
            let mut index=self.starts.partition_point(|base|*base<=cursor)-1;let base=self.starts[index];let segment=&self.segments[index];
            if !segment.valid(){return Err(invalid("typed identity segment invalid"));}
            let stop=end.min(base+segment.len());let mut span=IdentitySpan::from_segment(segment,cursor-base,stop-base);cursor=stop;
            while cursor<end&&index+1<self.segments.len()&&self.starts[index+1]==cursor {
                let next=&self.segments[index+1];if !next.valid(){return Err(invalid("typed identity segment invalid"));}
                let stop=end.min(cursor+next.len());let candidate=IdentitySpan::from_segment(next,0,stop-cursor);
                if !span.extend(&candidate){break;}cursor=stop;index+=1;
            }
            span.write(&mut sink)?;
        }
        if cursor<end {identity_part(&mut sink,&0u8)?;identity_part(&mut sink,&self.tail[cursor-self.rows..end-self.rows])?;}
        identity_part(&mut sink,&2u8)?;for (&index,row) in self.overlays.range(start..end){identity_part(&mut sink,&(index,row))?;}
        let identity=format!("{:x}",sink.0.finalize());
        let mut memo=self.identities.lock().unwrap_or_else(|e|e.into_inner());
        // At most 4096 fixed-size digests; this covers validation and encoding
        // windows without retaining any decoded rows or secondary page store.
        memo.insert((start,end),identity.clone());
        Ok(identity)
    }
    pub fn get(&self,index:usize)->io::Result<T> {
        (|| {
        if index>=self.len() {return Err(invalid("typed row index out of range"));}
        if let Some(row)=self.overlays.get(&index) {return Ok(row.clone());}
        if index>=self.rows {return Ok(self.tail[index-self.rows].clone());}
        let segment=self.starts.partition_point(|start|*start<=index)-1;let offset=index-self.starts[segment];
        match &self.segments[segment] {TableSegment::DirectoryRange{store,directory,start,..}=>{let row=directory.slices(start+offset,start+offset+1)?.pop().ok_or_else(||invalid("typed directory row absent"))?;Ok(store.lock().map_err(|_|invalid("typed store poisoned"))?.read_page(&row.page)?.get(row.start).ok_or_else(||invalid("typed directory row extent"))?.clone())},TableSegment::Resident(rows)=>Ok(rows[offset].clone()),
            TableSegment::ResidentRange {rows,start,..}=>Ok(rows[start+offset].clone()),
            TableSegment::AddressedRange {store,page,start,..}=>Ok(store.lock().map_err(|_|invalid("typed store poisoned"))?.read_page(page)?.get(start+offset).ok_or_else(||invalid("typed page row missing"))?.clone()),
            TableSegment::Addressed {store,page}=>{let mut store=store.lock().map_err(|_|invalid("typed page store lock poisoned"))?;
                Ok(store.read_page(page)?.get(offset).ok_or_else(||invalid("typed page row missing"))?.clone())}}

        })().map_err(crate::source_error::required)
    }
    pub fn range(&self,start:usize,end:usize)->io::Result<Vec<T>> {
        (|| {
        if start>end||end>self.len()||end-start>1024 {return Err(invalid("typed row range exceeds bound"));}
        let mut output=Vec::with_capacity(end-start);
        let mut cursor=start;
        while cursor<end && cursor<self.rows {
            let segment_index=self.starts.partition_point(|base|*base<=cursor)-1;
            let base=self.starts[segment_index];
            let segment=&self.segments[segment_index];
            let stop=end.min(base+segment.len());
            let local=cursor-base..stop-base;
            match segment {
                TableSegment::DirectoryRange{store,directory,start,..}=>{for row in directory.slices(start+local.start,start+local.end)?{let values=store.lock().map_err(|_|invalid("typed store poisoned"))?.read_page(&row.page)?;output.extend_from_slice(values.get(row.start..row.end).ok_or_else(||invalid("typed directory page extent"))?);}},
                TableSegment::Resident(rows)=>output.extend_from_slice(&rows[local]),
                TableSegment::ResidentRange {rows,start,..}=>output.extend_from_slice(&rows[start+local.start..start+local.end]),
                TableSegment::Addressed {store,page}=>{
                    let rows=store.lock().map_err(|_|invalid("typed store poisoned"))?.read_page(page)?;
                    output.extend_from_slice(rows.get(local).ok_or_else(||invalid("typed page range missing"))?);
                }
                TableSegment::AddressedRange {store,page,start,..}=>{
                    let rows=store.lock().map_err(|_|invalid("typed store poisoned"))?.read_page(page)?;
                    output.extend_from_slice(rows.get(start+local.start..start+local.end).ok_or_else(||invalid("typed page range missing"))?);
                }
            }
            cursor=stop;
        }
        if cursor<end {output.extend_from_slice(&self.tail[cursor-self.rows..end-self.rows]);}
        for (&index,row) in self.overlays.range(start..end) {output[index-start]=row.clone();}
        Ok(output)

        })().map_err(crate::source_error::required)
    }
    /// Compose bounded immutable page facets and current sparse writes. No
    /// cached row predicate may override an overlay or a current resident tail.
    pub fn visit_projection(&self,projection:crate::typed_projection::Projection<T>,consume:&mut dyn FnMut(usize,[u32;2])->io::Result<()>)->io::Result<()> {
        for(segment,&base)in self.segments.iter().zip(&self.starts){
            if !segment.valid(){return Err(invalid("typed projection segment invalid"));}
            for lo in (0..segment.len()).step_by(256){
                let hi=(lo+256).min(segment.len());let start=base+lo;let end=base+hi;
                let mut values=BTreeMap::new();
                if self.overlays.range(start..end).count()!=hi-lo {
                    match segment{
                        TableSegment::DirectoryRange{store,directory,start:offset,..}=>{let mut at=start;for row in directory.slices(offset+lo,offset+hi)?{for(index,value)in store.lock().map_err(|_|invalid("typed facet store poisoned"))?.page_projection(&row.page,projection)?{if index>=row.start&&index<row.end{values.insert(at+index-row.start,value);}}at+=row.end-row.start;}},
                        TableSegment::Resident(rows)=>for(at,row)in rows[lo..hi].iter().enumerate(){if let Some(value)=(projection.project)(row){values.insert(start+at,value);}},
                        TableSegment::ResidentRange{rows,start:offset,..}=>for(at,row)in rows[offset+lo..offset+hi].iter().enumerate(){if let Some(value)=(projection.project)(row){values.insert(start+at,value);}},
                        TableSegment::Addressed{store,page}=>for(at,value)in store.lock().map_err(|_|invalid("typed facet store poisoned"))?.page_projection(page,projection)?{if at>=lo&&at<hi{values.insert(base+at,value);}},
                        TableSegment::AddressedRange{store,page,start:offset,..}=>for(at,value)in store.lock().map_err(|_|invalid("typed facet store poisoned"))?.page_projection(page,projection)?{if at>=offset+lo&&at<offset+hi{values.insert(base+at-offset,value);}},
                    }
                }
                for(&at,row)in self.overlays.range(start..end){values.remove(&at);if let Some(value)=(projection.project)(row){values.insert(at,value);}}
                for(at,value)in values{consume(at,value)?;}
            }
        }
        for(at,row)in self.tail.iter().enumerate(){if let Some(value)=(projection.project)(row){consume(self.rows+at,value)?;}}
        Ok(())
    }
    pub fn append(&mut self,row:T)->io::Result<u32> {let index=u32::try_from(self.len()).map_err(io::Error::other)?;self.appended_rows(index as usize,index as usize+1);self.tail.push(row);if self.tail.len()>=256 {self.seal_tail()?;}Ok(index)}
    pub fn row_mut(&mut self,index:usize)->io::Result<&mut T> {
        if index>=self.len() {return Err(invalid("typed mutable row out of range"));}
        self.prefix.revoke();self.mutate_row(index);
        self.invalidate_identity_range(index,index+1);
        if index>=self.rows {return Ok(&mut self.tail[index-self.rows]);}
        if !self.overlays.contains_key(&index) {let row=self.get(index)?;self.overlays.insert(index,row);}
        self.overlays.get_mut(&index).ok_or_else(||invalid("typed mutable overlay missing"))
    }
    pub fn replace(&mut self,index:usize,row:T)->io::Result<()> {
        if index>=self.len() {return Err(invalid("typed replacement index out of range"));}
        self.prefix.revoke();self.mutate_row(index);
        self.invalidate_identity_range(index,index+1);
        if index>=self.rows {self.tail[index-self.rows]=row;}else {self.overlays.insert(index,row);}Ok(())
    }
    fn seal_tail(&mut self)->io::Result<()> {
        if self.tail.is_empty() {return Ok(());}
        let segment=if let Some(store)=&self.backing {
            let page=store.lock().map_err(|_|invalid("typed store poisoned"))?.stage_page(&self.tail)?;
            TableSegment::Addressed {store:Arc::clone(store),page}
        }else {TableSegment::Resident(self.tail.clone().into())};
        self.invalidate_identity_range(self.rows,self.len());
        self.starts.push(self.rows);self.rows+=self.tail.len();self.tail.clear();self.segments.push(segment);Ok(())
    }
    pub fn backing_store(&self)->Option<Arc<Mutex<TypedPages<T>>>> {self.backing.clone()}
    pub fn prepare_append_segments(&mut self,segments:&[TableSegment<T>])->io::Result<Range<usize>> {
        if segments.iter().any(|segment|!segment.valid()) {return Err(invalid("invalid typed segment slice"));}
        let added=segments.iter().try_fold(0usize,|sum,segment|sum.checked_add(segment.len())).ok_or_else(||invalid("typed table size overflow"))?;
        let start=self.len();let end=start.checked_add(added).ok_or_else(||invalid("typed table size overflow"))?;
        u32::try_from(end).map_err(io::Error::other)?;self.seal_tail()?;
        Ok(start..end)
    }
    pub fn append_segments(&mut self,segments:Vec<TableSegment<T>>)->io::Result<Range<usize>> {
        let range=self.prepare_append_segments(&segments)?;self.appended_rows(range.start,range.end);
        for segment in segments {if segment.len()==0 {continue;}self.starts.push(self.rows);self.rows+=segment.len();self.segments.push(segment);}Ok(range)
    }
    pub fn append_page_slices(&mut self,store:Arc<Mutex<TypedPages<T>>>,pages:Vec<PageSliceRef>)->io::Result<Range<usize>> {
        store.lock().map_err(|_|invalid("typed store poisoned"))?.manifest(pages.iter().map(|slice|slice.page.clone()).collect())?;
        self.append_segments(pages.into_iter().map(|slice|TableSegment::AddressedRange {store:store.clone(),page:slice.page,start:slice.start,end:slice.end}).collect())
    }
    pub fn append_pages(&mut self,store:Arc<Mutex<TypedPages<T>>>,pages:Vec<PageHandle>)->io::Result<Range<usize>> {
        store.lock().map_err(|_|invalid("typed page store lock poisoned"))?.manifest(pages.clone())?;
        self.append_segments(pages.into_iter().map(|page|TableSegment::Addressed {store:Arc::clone(&store),page}).collect())
    }
    /// Snapshot preserves immutable segments; overlays are explicit small rows.
    pub fn segments(&mut self)->io::Result<Vec<TableSegment<T>>>{self.seal_tail()?;self.slice_segments(0,self.rows)}
    /// Shares whole immutable pages; only cut edges and pages with actual overlays are rebuilt.
    pub fn slice_segments(&self,start:usize,end:usize)->io::Result<Vec<TableSegment<T>>> {
        if start>end||end>self.len() {return Err(invalid("typed segment range out of bounds"));}
        let mut result=Vec::new();
        let first=self.starts.partition_point(|base|*base<=start).saturating_sub(1);
        for (index,segment) in self.segments.iter().enumerate().skip(first) {
            let base=self.starts[index];if base>=end {break;}let limit=base+segment.len();let lo=start.max(base);let hi=end.min(limit);
            if lo>=hi {continue;}
            if self.overlays.range(lo..hi).next().is_none() {result.push(segment.slice(lo-base,hi-base));continue;}
            let mut cursor=lo;while cursor<hi{let next=self.overlays.range(cursor..hi).next().map(|(&at,_)|at);let Some(at)=next else{result.push(segment.slice(cursor-base,hi-base));break;};let block=(base+((at-base)/256)*256).max(cursor);if block>cursor{result.push(segment.slice(cursor-base,block-base));}let stop=(block+256).min(hi);let rows=self.range(block,stop)?;let piece=if let Some(store)=&self.backing{let page=store.lock().map_err(|_|invalid("typed store poisoned"))?.stage_page(&rows)?;TableSegment::Addressed{store:store.clone(),page}}else{TableSegment::Resident(rows.into())};result.push(piece);cursor=stop;}
        }
        let lo=start.max(self.rows);if lo<end {for at in (lo..end).step_by(256) {result.push(TableSegment::Resident(self.range(at,(at+256).min(end))?.into()));}}
        Ok(result)
    }
    /// Portable durable page references in the caller-selected schema/store.
    /// Reuses pages already belonging to that store; bounded edge rows are staged.
    pub fn export_page_refs(&self,store:Arc<Mutex<TypedPages<T>>>,start:usize,end:usize)->io::Result<Vec<PageHandle>> {
        let segments=self.slice_segments(start,end)?;let mut pages=Vec::new();
        for segment in segments {match segment {
            TableSegment::DirectoryRange{store:source,directory,start,end}=>{for row in directory.slices(start,end)?{let rows=source.lock().map_err(|_|invalid("typed store poisoned"))?.read_page(&row.page)?;pages.push(store.lock().map_err(|_|invalid("typed store poisoned"))?.stage_page(&rows[row.start..row.end])?);}},
            TableSegment::Addressed {store:source,page} if Arc::ptr_eq(&source,&store)=>pages.push(page),
            TableSegment::Addressed {store:source,page}=>{let rows=source.lock().map_err(|_|invalid("typed store poisoned"))?.read_page(&page)?;
                pages.push(store.lock().map_err(|_|invalid("typed store poisoned"))?.stage_page(&rows)?);},
            TableSegment::ResidentRange {rows,start,end}=>{for chunk in rows[start..end].chunks(256) {pages.push(store.lock().map_err(|_|invalid("typed store poisoned"))?.stage_page(chunk)?);}},
            TableSegment::AddressedRange {store:source,page,start,end}=>{let rows=source.lock().map_err(|_|invalid("typed store poisoned"))?.read_page(&page)?;pages.push(store.lock().map_err(|_|invalid("typed store poisoned"))?.stage_page(&rows[start..end])?);},
            TableSegment::Resident(rows)=>{for chunk in rows.chunks(256) {pages.push(store.lock().map_err(|_|invalid("typed store poisoned"))?.stage_page(chunk)?);}}
        }}
        store.lock().map_err(|_|invalid("typed store poisoned"))?.flush()?;Ok(pages)
    }
    /// Prove an immutable prefix without decoding addressed pages. A layout
    /// mismatch rejects the acceleration; callers can use their ordinary read
    /// path. Existing overlays are compared exactly, never just by row count.
    pub fn same_prefix_as(&self,prefix:&Self)->bool where T:PartialEq {
        if self.len()<prefix.len(){return false;}
        // A shared immutable snapshot supplies its actual accepted checkpoint.
        // Diverged or expired branches keep the exact representation fallback.
        if self.versions.prefix_unchanged_from(&prefix.versions,prefix.len())==Some(true){return true;}
        if self.overlays.range(..prefix.len()).ne(prefix.overlays.iter()){return false;}
        fn same<T:PartialEq>(left:&TableSegment<T>,left_at:usize,right:&TableSegment<T>,right_at:usize,len:usize)->bool {
            fn resident<T>(segment:&TableSegment<T>)->Option<(&Arc<[T]>,usize)> {match segment {
                TableSegment::Resident(rows)=>Some((rows,0)),TableSegment::ResidentRange {rows,start,..}=>Some((rows,*start)),_=>None,
            }}
            fn addressed<T>(segment:&TableSegment<T>)->Option<(&PageHandle,usize)> {match segment {
                TableSegment::Addressed {page,..}=>Some((page,0)),TableSegment::AddressedRange {page,start,..}=>Some((page,*start)),_=>None,
            }}
            if let (Some((a,base_a)),Some((b,base_b)))=(resident(left),resident(right)) {
                let a_at=base_a+left_at;let b_at=base_b+right_at;
                return (Arc::ptr_eq(a,b)&&a_at==b_at)||matches!((a.get(a_at..a_at+len),b.get(b_at..b_at+len)),(Some(a),Some(b)) if a==b);
            }
            if let (Some((a,base_a)),Some((b,base_b)))=(addressed(left),addressed(right)) {
                return a==b&&base_a+left_at==base_b+right_at;
            }
            if let(TableSegment::DirectoryRange{directory:a,start:aa,..},TableSegment::DirectoryRange{directory:b,start:bb,..})=(left,right){return a.same_source(b)&&aa+left_at==bb+right_at;}false
        }
        let mut cursor=0;
        while cursor<prefix.rows {
            if cursor>=self.rows {return false;}
            let a=self.starts.partition_point(|start|*start<=cursor)-1;
            let b=prefix.starts.partition_point(|start|*start<=cursor)-1;
            let left_at=cursor-self.starts[a];let right_at=cursor-prefix.starts[b];
            let len=(self.segments[a].len()-left_at).min(prefix.segments[b].len()-right_at);
            if !same(&self.segments[a],left_at,&prefix.segments[b],right_at,len) {return false;}cursor+=len;
        }
        // A mutable tail is bounded by the table's seal threshold. Snapshot
        // composition can turn it into a resident segment; compare actual rows.
        prefix.tail.len()<=1024&&prefix.tail.iter().enumerate().all(|(offset,row)|self.get(prefix.rows+offset).is_ok_and(|current|current==*row))
    }
    pub(crate) fn charge_identity_retained(&self,ledger:&mut crate::retained_memory::RetainedMemoryLedger){let memo=self.identities.lock().unwrap_or_else(|e|e.into_inner());memo.account.charge(ledger);}
    pub fn shared_snapshot(&self)->io::Result<Self> {
        // Keep the immutable base and its explicit overlays separate. Folding
        // overlays into new segments changes the prefix certificate even when
        // every logical row is identical, forcing a full binding proof on the
        // first build and a different proof after restoration from disk.
        // Mutable rows and the bounded append tail are independently cloned.
        Ok(Self {versions:self.versions.clone(),prefix:self.prefix.clone(),segments:self.segments.clone(),starts:self.starts.clone(),rows:self.rows,
            tail:self.tail.clone(),overlays:self.overlays.clone(),backing:self.backing.clone(),identities:self.identities.clone()})
    }
    /// Immutable snapshot allocations remain owned by this table; mutable
    /// backing arenas contribute their existing live accounts to the registry.
    pub(crate) fn retained_snapshot_registration(&self,row_charge:impl Fn(&[T])->usize)->crate::retained_memory::RetainedRegistration {
        let mut ledger=crate::retained_memory::RetainedMemoryLedger::new();
        charge_retained_segments(&self.segments,&row_charge,&mut ledger);
        if let Some(store)=&self.backing{store.lock().unwrap_or_else(|e|e.into_inner()).charge_retained(&mut ledger);}
        ledger.add_owned(self.versions.bytes()+96+self.tail.capacity()*std::mem::size_of::<T>()+row_charge(&self.tail)+self.starts.capacity()*std::mem::size_of::<usize>()+self.overlays.len()*(std::mem::size_of::<T>()+64)+self.overlays.values().map(|row|row_charge(std::slice::from_ref(row))).sum::<usize>());
        self.charge_identity_retained(&mut ledger);
        ledger.into_registration()
    }
    pub fn snapshot(&mut self)->io::Result<Self> {let segments=self.segments()?;self.flush_backing()?;let mut result=Self::default().with_backing(self.backing.clone());result.append_segments(segments)?;Ok(result)}
    pub fn address_resident_segments(&mut self)->io::Result<()> {
        if self.tail.is_empty()&&self.overlays.is_empty()&&self.segments.iter().all(|segment|matches!(segment,TableSegment::DirectoryRange{..}|TableSegment::Addressed{..}|TableSegment::AddressedRange{..})){
            return self.flush_backing();
        }
        let Some(store)=self.backing.clone() else {return Err(io::Error::new(io::ErrorKind::Unsupported,"typed table backing missing"));};
        let segments=self.segments()?;let mut addressed=Vec::new();
        for segment in segments {match segment {
            TableSegment::Resident(rows)=>{for chunk in rows.chunks(256) {let page=store.lock().map_err(|_|invalid("typed store poisoned"))?.stage_page(chunk)?;addressed.push(TableSegment::Addressed {store:store.clone(),page});}},
            TableSegment::ResidentRange {rows,start,end}=>{for chunk in rows[start..end].chunks(256) {let page=store.lock().map_err(|_|invalid("typed store poisoned"))?.stage_page(chunk)?;addressed.push(TableSegment::Addressed {store:store.clone(),page});}},
            other=>addressed.push(other),
        }}
        store.lock().map_err(|_|invalid("typed store poisoned"))?.flush()?;
        self.invalidate_identities();self.segments=addressed;self.starts.clear();self.rows=0;self.overlays.clear();for segment in &self.segments {self.starts.push(self.rows);self.rows+=segment.len();}Ok(())
    }
    pub(crate) fn restore_directory(directory:Arc<crate::typed_snapshot::Reader>,store:Arc<Mutex<TypedPages<T>>>)->io::Result<Self>{let mut table=Self::default().with_backing(Some(store.clone()));let end=directory.len();table.append_segments(vec![TableSegment::DirectoryRange{store,directory,start:0,end}])?;Ok(table)}
    pub(crate) fn install_directory(&mut self,directory:Arc<crate::typed_snapshot::Reader>)->io::Result<()>{if directory.len()!=self.len(){return Err(invalid("typed producer directory extent"));}let store=self.backing.clone().ok_or_else(||invalid("typed producer backing missing"))?;let end=self.len();self.invalidate_identities();self.segments=if end==0{Vec::new()}else{vec![TableSegment::DirectoryRange{store,directory,start:0,end}]};self.starts=if end==0{Vec::new()}else{vec![0]};self.rows=end;self.tail.clear();self.overlays.clear();Ok(())}
    pub(crate) fn publish_directory(&mut self,store:&dm_store::Store,parent:&dm_store::ProducerStage,role:&str,width:usize)->io::Result<crate::typed_snapshot::Handle>{if self.tail.is_empty()&&self.overlays.is_empty()&&self.segments.len()==1{if let TableSegment::DirectoryRange{directory,start,end,..}=&self.segments[0]{if *start==0&&*end==directory.len(){if let Some(handle)=directory.carry_root(store,parent,role,width)?{return Ok(handle);}}}}let mut writer=crate::typed_snapshot::Writer::new(store,role,width,self.backing.as_ref().map(|pages|pages.lock().unwrap_or_else(|e|e.into_inner()).page_source()))?;let adoption_account=Arc::new(crate::retained_memory::AllocationAccount::default());let _adoption_scaffolding=adoption_account.try_reserve(256*1024,1024*1024).ok_or_else(||io::Error::new(io::ErrorKind::Unsupported,"typed adoption batch scaffolding budget"))?;let mut adoption=Vec::with_capacity(64);let mut producers=Vec::<Arc<Mutex<TypedPages<T>>>>::with_capacity(64);
fn remember<T>(producers:&mut Vec<Arc<Mutex<TypedPages<T>>>>,pages:&Arc<Mutex<TypedPages<T>>>)->io::Result<()>{if !producers.iter().any(|old|Arc::ptr_eq(old,pages)){if producers.len()>=64{return Err(io::Error::new(io::ErrorKind::Unsupported,"typed adoption producer frontier"));}producers.push(pages.clone());}Ok(())}
fn flush_batch<T:Serialize+DeserializeOwned>(writer:&mut crate::typed_snapshot::Writer,adoption:&mut Vec<PageSliceRef>,producers:&mut Vec<Arc<Mutex<TypedPages<T>>>>)->io::Result<()>{for pages in producers.drain(..){pages.lock().map_err(|_|invalid("typed store poisoned"))?.flush()?;}if !adoption.is_empty(){writer.push_many(std::mem::replace(adoption,Vec::with_capacity(64)))?;}Ok(())}
fn push_batch<T:Serialize+DeserializeOwned>(writer:&mut crate::typed_snapshot::Writer,adoption:&mut Vec<PageSliceRef>,producers:&mut Vec<Arc<Mutex<TypedPages<T>>>>,row:PageSliceRef)->io::Result<()>{adoption.push(row);if adoption.len()==64{flush_batch(writer,adoption,producers)?;}Ok(())}
self.seal_tail()?;self.flush_backing()?;for(index,segment)in self.segments.iter().enumerate(){let base=self.starts[index];let end=base+segment.len();match segment{TableSegment::DirectoryRange{directory,start,store:pages,..}=>{for(lo,hi)in directory.leaf_ranges(*start,*start+segment.len())?{let from=base+lo-start;let to=base+hi-start;if self.overlays.range(from..to).next().is_none(){flush_batch(&mut writer,&mut adoption,&mut producers)?;writer.carry(directory,lo,hi)?;}else{let mut at=from;for slice in directory.slices(lo,hi)?{let stop=at+slice.end-slice.start;if self.overlays.range(at..stop).next().is_none(){push_batch(&mut writer,&mut adoption,&mut producers,slice)?;}else{let rows=self.range(at,stop)?;let page=pages.lock().map_err(|_|invalid("typed store poisoned"))?.write_page(&rows)?;remember(&mut producers,pages)?;push_batch(&mut writer,&mut adoption,&mut producers,PageSliceRef{start:0,end:page.rows,page,source_lease:None})?;}at=stop;}}}},_=>{let pieces=self.slice_segments(base,end)?;if self.overlays.range(base..end).next().is_some(){if let Some(pages)=&self.backing{remember(&mut producers,pages)?;}}for piece in pieces{match piece{TableSegment::Addressed{page,..}=>push_batch(&mut writer,&mut adoption,&mut producers,PageSliceRef{start:0,end:page.rows,page,source_lease:None})?,TableSegment::AddressedRange{page,start,end,..}=>push_batch(&mut writer,&mut adoption,&mut producers,PageSliceRef{page,start,end,source_lease:None})?,TableSegment::Resident(rows)=>{let pages=self.backing.as_ref().ok_or_else(||io::Error::new(io::ErrorKind::Unsupported,"typed directory backing missing"))?;for chunk in rows.chunks(256){let page=pages.lock().map_err(|_|invalid("typed store poisoned"))?.write_page(chunk)?;remember(&mut producers,pages)?;push_batch(&mut writer,&mut adoption,&mut producers,PageSliceRef{start:0,end:page.rows,page,source_lease:None})?;}},TableSegment::ResidentRange{rows,start,end}=>{let pages=self.backing.as_ref().ok_or_else(||io::Error::new(io::ErrorKind::Unsupported,"typed directory backing missing"))?;for chunk in rows[start..end].chunks(256){let page=pages.lock().map_err(|_|invalid("typed store poisoned"))?.write_page(chunk)?;remember(&mut producers,pages)?;push_batch(&mut writer,&mut adoption,&mut producers,PageSliceRef{start:0,end:page.rows,page,source_lease:None})?;}},TableSegment::DirectoryRange{directory,start,end,..}=>{flush_batch(&mut writer,&mut adoption,&mut producers)?;writer.carry(&directory,start,end)?;},}}}}}flush_batch(&mut writer,&mut adoption,&mut producers)?;self.flush_backing()?;writer.finish(parent)}
    pub fn export_portable_slices(&self,start:usize,end:usize)->io::Result<Vec<PageSliceRef>> {
        let backing=self.backing.clone().ok_or_else(||invalid("typed export backing missing"))?;
        let mut result=Vec::new();
        for segment in self.slice_segments(start,end)? {match segment {
            TableSegment::DirectoryRange{directory,start,end,..}=>result.extend(directory.slices(start,end)?),
            TableSegment::Addressed {page,..}=>{let end=page.rows;result.push(PageSliceRef {page,start:0,end,source_lease:None});},
            TableSegment::AddressedRange {page,start,end,..}=>result.push(PageSliceRef {page,start,end,source_lease:None}),
            TableSegment::Resident(rows)=>{for chunk in rows.chunks(256) {let page=backing.lock().map_err(|_|invalid("typed store poisoned"))?.stage_page(chunk)?;let end=page.rows;result.push(PageSliceRef {page,start:0,end,source_lease:None});}},
            TableSegment::ResidentRange {rows,start,end}=>{for chunk in rows[start..end].chunks(256) {let page=backing.lock().map_err(|_|invalid("typed store poisoned"))?.stage_page(chunk)?;let end=page.rows;result.push(PageSliceRef {page,start:0,end,source_lease:None});}},
        }}
        backing.lock().map_err(|_|invalid("typed store poisoned"))?.flush()?;Ok(result)
    }
    pub fn export_page_slices(&self,start:usize,end:usize)->io::Result<Vec<PageSliceRef>> {
        let mut result=Vec::new();let mut stores=std::collections::BTreeMap::new();
        for segment in self.slice_segments(start,end)? {match segment {
            TableSegment::DirectoryRange{store,directory,start,end}=>{stores.entry(Arc::as_ptr(&store) as usize).or_insert(store);result.extend(directory.slices(start,end)?);},
            TableSegment::Addressed {store,page}=>{stores.entry(Arc::as_ptr(&store) as usize).or_insert(store);let end=page.rows;result.push(PageSliceRef {page,start:0,end,source_lease:None});},
            TableSegment::AddressedRange {store,page,start,end}=>{stores.entry(Arc::as_ptr(&store) as usize).or_insert(store);result.push(PageSliceRef {page,start,end,source_lease:None});},
            _=>return Err(io::Error::new(io::ErrorKind::Unsupported,"resident typed slice requires explicit page export")),
        }}
        // Return portable locators only after each distinct producer store's
        // checked window flush, not one flush/lock for every slice.
        for store in stores.into_values(){store.lock().map_err(|_|invalid("typed store poisoned"))?.flush()?;}
        Ok(result)
    }
    pub fn persist_range(&self,store:&TypedPages<T>,start:usize,end:usize)->io::Result<Vec<PageHandle>> {
        let rows=self.range(start,end)?;let groups:Vec<_>=rows.chunks(256).collect();store.write_pages(&groups)
    }
    pub fn materialize(&self)->io::Result<Vec<T>> {let mut rows=Vec::with_capacity(self.len());for start in (0..self.len()).step_by(1024) {rows.extend(self.range(start,(start+1024).min(self.len()))?);}Ok(rows)}
    pub fn resident_bytes(&self)->usize {
        let mut stores=std::collections::BTreeSet::new();let mut residents=std::collections::BTreeSet::new();let mut shared=0;
        for store in self.backing.iter().chain(self.segments.iter().filter_map(|segment|match segment {TableSegment::DirectoryRange{store,..}|TableSegment::Addressed {store,..}|TableSegment::AddressedRange {store,..}=>Some(store),_=>None})) {
            if stores.insert(Arc::as_ptr(store) as usize) {shared+=store.lock().unwrap_or_else(|e|e.into_inner()).resident_bytes();}
        }
        for segment in &self.segments {if let TableSegment::Resident(rows)|TableSegment::ResidentRange {rows,..}=segment {if residents.insert(rows.as_ptr() as usize) {shared+=rows.len()*std::mem::size_of::<T>();}}}
        let memo=self.identities.lock().unwrap_or_else(|e|e.into_inner());
        let identity_bytes=memo.account.live_bytes();let mut directories=std::collections::BTreeSet::new();
        shared+identity_bytes+self.versions.bytes()+96+self.tail.capacity()*std::mem::size_of::<T>()+self.segments.capacity()*std::mem::size_of::<TableSegment<T>>()
            +self.starts.capacity()*std::mem::size_of::<usize>()+self.overlays.len()*(std::mem::size_of::<T>()+64)
            +self.segments.iter().map(|segment|match segment {TableSegment::DirectoryRange{directory,..}=>if directories.insert(Arc::as_ptr(directory) as usize){directory.retained_bytes()}else{0},TableSegment::Resident(_)|TableSegment::ResidentRange {..}=>0,TableSegment::Addressed {page,..}|TableSegment::AddressedRange {page,..}=>page.digest.capacity()+96}).sum::<usize>()
    }
}
