//! Named query records packed into immutable SHA pages and independent transactional locators.
//! This is a byte-record index, independent of typed table/page row codecs.
use super::*;
const MAGIC:&[u8;8]=b"DMPACK01";
const COMPRESSED_MAGIC:&[u8;8]=b"DMPKLZ01";
const PAGE_BYTES:usize=8*1024*1024;
const PAGE_ROWS:usize=1024;
const BATCH_BYTES:usize=32*1024*1024;
const INDEX_BYTES:usize=64*1024*1024;
const KEY_BYTES:usize=16*1024;
fn publisher_account()->&'static std::sync::Arc<dm_work::retained_memory::AllocationAccount>{
    static ACCOUNT:std::sync::OnceLock<std::sync::Arc<dm_work::retained_memory::AllocationAccount>>=std::sync::OnceLock::new();
    ACCOUNT.get_or_init(||std::sync::Arc::new(Default::default()))
}
// Packing owns copies in addition to the caller's payload window. Admit those
// copies through the existing process budget, independently of producer limits.
fn reserve_writer_scratch<'a>(records:impl Iterator<Item=(&'a str,&'a [u8])>,dependencies:Option<&BTreeMap<Key,Vec<Key>>>)->io::Result<dm_work::retained_memory::AllocationReservation>{
    fn add(total:&mut usize,bytes:usize)->io::Result<()>{*total=total.checked_add(bytes).ok_or_else(||invalid_data("packed scratch size overflow"))?;Ok(())}
    let mut raw=12usize;let mut metadata=4096usize;let mut count=0usize;
    for (key,value) in records{
        count=count.checked_add(1).ok_or_else(||invalid_data("packed scratch count overflow"))?;
        if count>64000{return Err(io::Error::new(io::ErrorKind::InvalidInput,"packed record count exceeds64000"));}
        let size=12usize.checked_add(key.len()).and_then(|n|n.checked_add(value.len())).ok_or_else(||invalid_data("packed record size overflow"))?;
        if key.len()>KEY_BYTES||size>PAGE_BYTES-12{return Err(io::Error::new(io::ErrorKind::InvalidInput,"packed record exceeds page limits"));}
        // Include duplicate inputs conservatively; last-wins semantics stay in
        // the ordinary writer. No allocation is needed to estimate this bound.
        add(&mut raw,12)?;add(&mut raw,key.len())?;add(&mut raw,value.len())?;
        add(&mut metadata,2048)?;add(&mut metadata,key.len().checked_mul(8).ok_or_else(||invalid_data("packed scratch key overflow"))?)?;
    }
    if let Some(dependencies)=dependencies{
        if dependencies.len()>64000{return Err(io::Error::new(io::ErrorKind::InvalidInput,"packed dependency source count exceeds64000"));}
        let mut dependency_bytes=0usize;
        for (source,targets) in dependencies{
        if targets.len()>1023{return Err(io::Error::new(io::ErrorKind::InvalidInput,"packed logical child count exceeds1023"));}
        for key in std::iter::once(source).chain(targets.iter()){
            if key.namespace.len()>KEY_BYTES||key.name.len()>KEY_BYTES{return Err(io::Error::new(io::ErrorKind::InvalidInput,"external packed dependency key exceeds limit"));}
            add(&mut dependency_bytes,key.namespace.len()+key.name.len()+96)?;
            if dependency_bytes>64*1024*1024{return Err(io::Error::new(io::ErrorKind::InvalidInput,"packed external dependency batch exceeds64MiB"));}
            add(&mut metadata,512)?;
            add(&mut metadata,key.namespace.len().checked_add(key.name.len()).and_then(|n|n.checked_mul(4)).ok_or_else(||invalid_data("packed scratch dependency overflow"))?)?;
        }
    }}
    // Sealed page capacity/envelopes occupy at most twice framed input.
    // Only one active page overlaps compression and conversion buffers: charge
    // its Vec growth, LZ4 worst-case output and converted envelope separately.
    let active=raw.min(PAGE_BYTES);
    let compression=lz4_flex::block::get_maximum_output_size(active);
    let peak=raw.checked_mul(2).and_then(|n|n.checked_add(active.checked_mul(3)?)).and_then(|n|n.checked_add(compression)).and_then(|n|n.checked_add(metadata)).and_then(|n|n.checked_add(256*1024)).ok_or_else(||invalid_data("packed scratch peak overflow"))?;
    publisher_account().try_reserve(peak,usize::MAX)
        .ok_or_else(||io::Error::new(io::ErrorKind::Unsupported,"packed publisher scratch admission pressure"))
}
/// Opaque lifetime authority for a bounded subset of an accepted immutable
/// parent's actual children. This never licenses payload bytes or page shape.
#[derive(Clone)]
pub struct OwnedChildClosure(std::sync::Arc<ChildClosure>);
struct ChildClosure{parent:OwnedPackedReceipt,children:Vec<Key>,bytes:usize,_lease:dm_work::retained_memory::AllocationReservation}
impl OwnedChildClosure{
    pub fn covers(&self,store:&Store,stage:&ProducerStage,key:&Key)->bool{self.0.parent.store.same_store(store)&&self.0.parent.stage.same_owner(stage)&&self.0.children.binary_search(key).is_ok()}
    /// Includes this proof's own metadata; its shared parent stage is accounted
    /// by the escaped source owner, as before.
    pub fn retained_bytes(&self)->usize{self.0.bytes}
}
// Aggregate process cap, shared by namespaces and clones. Handles can only be
// reused after Store observes the current authenticated head in a fresh transaction.
#[derive(Default)]
struct PageCache { bytes:usize, clock:u64, rows:BTreeMap<(PathBuf,Key),CachedPage> }
struct CachedPage {record:crate::VerifiedRecord,decoded:Option<DecodedPage>,charge:usize,touched:u64,lease:std::sync::Arc<dm_work::retained_memory::AllocationReservation>}
#[derive(Clone)]
struct DecodedPage {bytes:std::sync::Arc<[u8]>,offsets:std::sync::Arc<[(usize,usize,usize,usize)]>,_lease:Option<std::sync::Arc<dm_work::retained_memory::AllocationReservation>>,_record_lease:Option<std::sync::Arc<dm_work::retained_memory::AllocationReservation>>}
impl PageCache {
    fn admit(&mut self,extra:usize)->Option<std::sync::Arc<dm_work::retained_memory::AllocationReservation>>{
        self.make_room(extra);
        if let Some(lease)=page_cache_account().try_reserve(extra,64*1024*1024){return Some(std::sync::Arc::new(lease));}
        // Global pressure may be caused by unrelated or escaped allocations.
        // Drop optional cache ownership once rather than repeatedly scanning
        // every row to find a victim when none can release enough live bytes.
        self.rows.clear();self.bytes=0;
        page_cache_account().try_reserve(extra,64*1024*1024).map(std::sync::Arc::new)
    }
    fn make_room(&mut self,extra:usize) {
        while self.bytes.saturating_add(extra)>64*1024*1024 {
            let Some(key)=self.rows.iter().min_by_key(|(_,row)|row.touched).map(|(key,_)|key.clone())else{break;};
            if let Some(row)=self.rows.remove(&key){self.bytes=self.bytes.saturating_sub(row.charge);}
        }
    }
}
fn page_cache_account()->&'static std::sync::Arc<dm_work::retained_memory::AllocationAccount>{
    static ACCOUNT:std::sync::OnceLock<std::sync::Arc<dm_work::retained_memory::AllocationAccount>>=std::sync::OnceLock::new();
    ACCOUNT.get_or_init(||std::sync::Arc::new(Default::default()))
}
fn page_cache()->&'static std::sync::Mutex<PageCache> {
    static CACHE:std::sync::OnceLock<std::sync::Mutex<PageCache>>=std::sync::OnceLock::new();
    CACHE.get_or_init(Default::default)
}
pub fn packed_page_resident_bytes()->usize {page_cache_account().live_bytes()}
pub fn clear_packed_pages(){*page_cache().lock().unwrap_or_else(|e|e.into_inner())=PageCache::default();}
#[derive(Clone,Copy,Debug,Default)]
pub struct PackedReadStats {pub calls:u64,pub records:u64,pub pages:u64,pub cached_pages:u64,pub decoded_hits:u64,pub decoded_bytes:u64,pub physical_bytes:u64,pub requested_bytes:u64,pub locator_ns:u64,pub read_ns:u64,pub verification_ns:u64}
#[derive(Debug,Default)]
struct ReadCounters {calls:std::sync::atomic::AtomicU64,records:std::sync::atomic::AtomicU64,pages:std::sync::atomic::AtomicU64,cached_pages:std::sync::atomic::AtomicU64,decoded_hits:std::sync::atomic::AtomicU64,decoded_bytes:std::sync::atomic::AtomicU64,physical_bytes:std::sync::atomic::AtomicU64,requested_bytes:std::sync::atomic::AtomicU64,locator_ns:std::sync::atomic::AtomicU64,read_ns:std::sync::atomic::AtomicU64,verification_ns:std::sync::atomic::AtomicU64}
#[derive(Clone,Debug)]
pub struct PackedRecords {store:Store,pages:String,locators:String,reads:std::sync::Arc<ReadCounters>}
/// A transport receipt minted only after an actual packed payload read and exact
/// named-head ownership acquisition. It never licenses a semantic query result.
#[derive(Clone,Debug)]
pub struct OwnedPackedReceipt{store:Store,stage:ProducerStage,witness:ReadWitness,payload_digest:[u8;32]}
/// Exact transport identity without retaining the source producer frontier.
/// Consumers must independently own the accepted closure before remembering it.
#[derive(Clone)]
pub struct PackedReceiptIdentity{store:Store,witness:ReadWitness,payload_digest:[u8;32]}
impl OwnedPackedReceipt{
 pub fn identity(&self)->PackedReceiptIdentity{PackedReceiptIdentity{store:self.store.clone(),witness:self.witness.clone(),payload_digest:self.payload_digest}}
 pub fn matches_identity(&self,identity:&PackedReceiptIdentity)->bool{self.store.same_store(&identity.store)&&self.witness==identity.witness&&self.payload_digest==identity.payload_digest}
 pub fn identity_retained_bytes(&self)->usize{std::mem::size_of::<PackedReceiptIdentity>()+self.witness.key.namespace.capacity()+self.witness.key.name.capacity()+self.witness.value_digest.as_ref().map_or(0,String::capacity)+128}
 pub fn key(&self)->&Key{&self.witness.key}
 pub fn payload_digest(&self)->[u8;32]{self.payload_digest}
 pub fn retained_bytes(&self)->usize{std::mem::size_of::<Self>()+self.witness.key.namespace.capacity()+self.witness.key.name.capacity()+self.witness.value_digest.as_ref().map_or(0,String::capacity)}
}
#[derive(Clone,Serialize,Deserialize)]
struct Locator {page:String,slot:u32}
impl PackedRecords {
    /// The actual backing Store; carried records still require exact witnesses
    /// and Applied stage retention before a new parent can own their closure.
    pub fn store(&self)->&Store { &self.store }
    pub fn new(store:Store,namespace:impl Into<String>)->io::Result<Self> {
        let namespace=namespace.into();Key::new(&namespace,"probe").encode()?;
        Ok(Self {store,pages:format!("{namespace}-packed-pages-v2"),locators:format!("{namespace}-packed-locators-v4"),reads:std::sync::Arc::default()})
    }
    /// Read and certify bounded packed payloads under the caller's producer
    /// stage. Exact same-snapshot heads plus transactional retain reject a raced
    /// locator. Absence remains distinct from corruption and changed ownership.
    pub fn read_many_owned_receipts(&self,names:&[String],max_record:usize,max_batch:usize,stage:&ProducerStage,cancel:Option<&AtomicBool>)->io::Result<Vec<Option<(Vec<u8>,OwnedPackedReceipt)>>>{
        if names.len()>256||max_record>PAGE_BYTES||max_batch>PAGE_BYTES||!stage.same_store(&self.store){return Err(io::Error::new(io::ErrorKind::InvalidInput,"packed receipt window or store exceeds bounds"));}
        let keys=names.iter().map(|name|self.locator_key(name)).collect::<Vec<_>>();
        let (values,after)=self.store.with_read_snapshot(cancel,|snapshot|{
            let witnesses=crate::immutable_records::witness_transaction(snapshot,&keys,1024*1024,MAX_RECORD,cancel)?;
            let values=self.read_snapshot(snapshot,names,max_record,max_batch,cancel,false)?;
            Ok((values,witnesses))
        })?;
        if values.len()!=keys.len()||after.len()!=keys.len(){return Err(invalid_data("packed receipt extent"));}
        for ((key,witness),value) in keys.iter().zip(&after).zip(&values){if key!=&witness.key||value.is_some()!=witness.value_digest.is_some(){return Err(invalid_data("packed receipt presence or key mismatch"));}}
        let present=after.iter().filter(|witness|witness.value_digest.is_some()).cloned().collect::<Vec<_>>();
        if !present.is_empty()&&stage.retain_named(&present,cancel)?!=Commit::Applied{return Err(io::Error::new(io::ErrorKind::WouldBlock,"packed receipt ownership changed"));}
        Ok(values.into_iter().zip(after).map(|(value,witness)|value.map(|bytes|{let payload_digest=Sha256::digest(&bytes).into();(bytes,OwnedPackedReceipt{store:self.store.clone(),stage:stage.clone(),witness,payload_digest})})).collect())
    }
    /// Admit only exact owned payload receipts whose current named heads still
    /// match. A false result demands ordinary payload validation. IO errors are
    /// required errors, never converted to an empty or licensed result.
    pub fn admit_owned_receipts(&self,receipts:&[&OwnedPackedReceipt],stage:&ProducerStage,cancel:Option<&AtomicBool>)->io::Result<Vec<bool>>{
        if receipts.len()>256||!stage.same_store(&self.store){return Err(io::Error::new(io::ErrorKind::InvalidInput,"packed admission window or store exceeds bounds"));}
        if receipts.iter().any(|receipt|!self.store.same_store(&receipt.store)||receipt.witness.key.namespace!=self.locators){return Err(io::Error::new(io::ErrorKind::InvalidInput,"packed receipt belongs to another source"));}
        let roots=receipts.iter().map(|receipt|(&receipt.witness,&receipt.stage)).collect::<Vec<_>>();
        stage.retain_matching_named(&roots,cancel)
    }
    /// Validate exact current immutable parent edges without authoring redundant
    /// child ownership. Parent receipt/stage remains live in the returned proof.
    /// Optional scratch pressure or missing eligibility declines to ordinary
    /// child retention. IO/corrupt proofs remain required source failures.
    pub fn owned_child_closure(&self,parent:&OwnedPackedReceipt,children:&[Key],cancel:Option<&AtomicBool>)->io::Result<Option<OwnedChildClosure>>{
        if children.len()>64||!self.store.same_store(&parent.store)||parent.witness.key.namespace!=self.locators||!parent.stage.same_store(&self.store)||!parent.stage.owns(&parent.witness.key){return Err(io::Error::new(io::ErrorKind::InvalidInput,"owned child closure source or extent mismatch"));}
        let mut metadata=std::mem::size_of::<ChildClosure>()+512;
        for key in children{let bytes=key.namespace.len().checked_add(key.name.len()).ok_or_else(||invalid_data("owned child key overflow"))?;if bytes>16*1024{return Err(io::Error::new(io::ErrorKind::InvalidInput,"owned child key exceeds bound"));}metadata=metadata.checked_add(bytes.checked_mul(6).and_then(|n|n.checked_add(256)).ok_or_else(||invalid_data("owned child metadata overflow"))?).ok_or_else(||invalid_data("owned child metadata overflow"))?;}
        metadata=metadata.checked_add(parent.witness.key.namespace.len()).and_then(|n|n.checked_add(parent.witness.key.name.len())).and_then(|n|n.checked_add(parent.witness.value_digest.as_ref().map_or(0,String::len))).ok_or_else(||invalid_data("owned parent metadata overflow"))?;
        // Existing dependency rows are bounded2MiB; decoding, canonical edge
        // vectors and proof hashing can overlap. This is transient scratch.
        let peak=metadata.checked_add(8*1024*1024+128*1024).ok_or_else(||invalid_data("owned child scratch overflow"))?;
        let Some(mut lease)=publisher_account().try_reserve(peak,usize::MAX)else{return Ok(None)};
        let accepted=self.store.access(cancel,|db|{let snapshot=db.begin_read().map_err(error)?;crate::dependency_gc::owned_children_snapshot(&snapshot,&parent.witness,children,cancel)})?;
        if !accepted{return Ok(None);}
        let mut keys=children.to_vec();keys.sort();keys.dedup();
        let parent=parent.clone();
        let bytes=std::mem::size_of::<ChildClosure>()+64+keys.capacity()*std::mem::size_of::<Key>()+keys.iter().map(|key|key.namespace.capacity()+key.name.capacity()).sum::<usize>()+parent.witness.key.namespace.capacity()+parent.witness.key.name.capacity()+parent.witness.value_digest.as_ref().map_or(0,String::capacity);
        if bytes>metadata{return Err(invalid_data("owned child retained metadata exceeds admission"));}
        lease.resize(bytes);
        Ok(Some(OwnedChildClosure(std::sync::Arc::new(ChildClosure{parent,children:keys,bytes,_lease:lease}))))
    }
    pub fn read_stats(&self)->PackedReadStats {
        use std::sync::atomic::Ordering::Relaxed;
        let r=&self.reads;
        PackedReadStats {calls:r.calls.load(Relaxed),records:r.records.load(Relaxed),pages:r.pages.load(Relaxed),cached_pages:r.cached_pages.load(Relaxed),decoded_hits:r.decoded_hits.load(Relaxed),decoded_bytes:r.decoded_bytes.load(Relaxed),physical_bytes:r.physical_bytes.load(Relaxed),requested_bytes:r.requested_bytes.load(Relaxed),locator_ns:r.locator_ns.load(Relaxed),read_ns:r.read_ns.load(Relaxed),verification_ns:r.verification_ns.load(Relaxed)}
    }
    fn read_pages(&self,snapshot:&redb::ReadTransaction,keys:&[Key],budget:usize,cancel:Option<&AtomicBool>)->io::Result<crate::SharedReadBatch> {
        let cached={let cache=page_cache().lock().map_err(|_|invalid_data("packed page cache poisoned"))?;
            keys.iter().filter_map(|key|cache.rows.get(&(self.store.path.clone(),key.clone())).map(|value|(key.clone(),value.record.clone()))).collect::<BTreeMap<_,_>>()};
        let encoded=keys.iter().map(Key::encode).collect::<io::Result<Vec<_>>>()?;
        let batch=crate::immutable_records::read_shared_transaction(snapshot,keys,&encoded,&cached,keys.len().max(1),PAGE_BYTES,budget,budget,cancel,false)?;
        let mut cache=page_cache().lock().map_err(|_|invalid_data("packed page cache poisoned"))?;
        for (key,value) in keys.iter().zip(&batch.values) {
            let Some(value)=value else{continue;};
            use std::sync::atomic::Ordering::Relaxed;
            if cached.get(key).is_some_and(|old|old.identity()==value.identity()&&old.bytes().len()==value.bytes().len()) {self.reads.cached_pages.fetch_add(1,Relaxed);}
            else {self.reads.physical_bytes.fetch_add(value.bytes().len() as u64,Relaxed);}
            let identity=(self.store.path.clone(),key.clone());
            cache.clock=cache.clock.saturating_add(1);let touched=cache.clock;
            if let Some(old)=cache.rows.get_mut(&identity) {
                if old.record.identity()==value.identity()&&old.record.bytes().len()==value.bytes().len(){old.touched=touched;continue;}
            }
            if let Some(old)=cache.rows.remove(&identity){cache.bytes=cache.bytes.saturating_sub(old.charge);}
            let cost=value.bytes().len()+identity.0.as_os_str().len()*2+identity.1.namespace.len()+identity.1.name.len()+320;
            if cost>64*1024*1024{continue;}
            let Some(lease)=cache.admit(cost)else{continue;};cache.bytes+=cost;
            cache.rows.insert(identity,CachedPage{record:value.clone(),decoded:None,charge:cost,touched,lease});
        }
        Ok(batch)
    }
    fn decode_cached_page(&self,key:&Key,record:&crate::VerifiedRecord)->io::Result<DecodedPage> {
        let identity=(self.store.path.clone(),key.clone());
        {
            let mut cache=page_cache().lock().map_err(|_|invalid_data("packed page cache poisoned"))?;
            cache.clock=cache.clock.saturating_add(1);let touched=cache.clock;
            if let Some(row)=cache.rows.get_mut(&identity){
                if row.record.identity()==record.identity(){row.touched=touched;if let Some(decoded)=&row.decoded{self.reads.decoded_hits.fetch_add(1,std::sync::atomic::Ordering::Relaxed);return Ok(decoded.clone());}}
            }
        }
        let compressed=record.bytes().starts_with(COMPRESSED_MAGIC);
        let bytes=if compressed {std::sync::Arc::from(decode_page_storage(record.bytes())?.into_owned())}else{record.shared_bytes()};
        self.reads.decoded_bytes.fetch_add(bytes.len() as u64,std::sync::atomic::Ordering::Relaxed);
        let offsets:std::sync::Arc<[_]>=decode_page(&bytes)?.into();
        let extra=offsets.len()*std::mem::size_of::<(usize,usize,usize,usize)>()+if compressed{bytes.len()}else{0};
        let mut decoded=DecodedPage{bytes,offsets,_lease:None,_record_lease:None};
        let mut cache=page_cache().lock().map_err(|_|invalid_data("packed page cache poisoned"))?;
        // Retained copies are optional. A required verified decode still
        // returns under the caller's transport workspace when admission fails.
        // Shared leases travel with escaped decoded Arcs after cache eviction.
        decoded._record_lease=cache.rows.get(&identity).filter(|row|row.record.identity()==record.identity()).map(|row|row.lease.clone());
        let Some(lease)=cache.admit(extra+std::mem::size_of::<DecodedPage>()+64)else{return Ok(decoded);};
        decoded._lease=Some(lease);
        if let Some(row)=cache.rows.get_mut(&identity){
            if row.record.identity()==record.identity()&&row.decoded.is_none(){row.decoded=Some(decoded.clone());row.charge+=extra+std::mem::size_of::<DecodedPage>()+64;cache.bytes+=extra+std::mem::size_of::<DecodedPage>()+64;}
        }
        Ok(decoded)
    }
    /// Exact named locator key for cross-namespace dependency publication.
    pub fn locator_key(&self,key:&str)->Key {Key::new(&self.locators,key)}
    /// Acquire the exact locator closure before demanding its packed payload.
    /// This is a transport lease; current producer proofs license semantic reuse.
    /// Absence is distinct from an unreadable or concurrently changed head.
    pub fn pin(&self,name:&str,cancel:Option<&AtomicBool>)->io::Result<Option<RootPin>> {
        let key=self.locator_key(name);
        let read=self.store.read_many_bounded(std::slice::from_ref(&key),64*1024,64*1024,cancel)?;
        let Some(witness)=read.witnesses.first().filter(|row|row.value_digest.is_some())else{return Ok(None);};
        self.store.pin_named_root(witness,cancel).map(Some)
    }

    /// Locators are independent transactional Store rows. redb owns their index;
    /// there is no second whole-bucket cache to retain or merge.
    pub fn retained_index_bytes(&self)->usize {0}
    pub fn clear_index_cache(&self) {}
    fn read_locators(&self,snapshot:&redb::ReadTransaction,keys:&[String],cancel:Option<&AtomicBool>)->io::Result<Vec<Option<Locator>>> {
        let mut result=Vec::with_capacity(keys.len());let mut at=0usize;
        while at<keys.len() {
            let mut names=Vec::new();let mut scratch=0usize;
            while at<keys.len()&&names.len()<4096 {
                // JSON escaping needs at most six bytes per input byte. Keep
                // each encoded-key window inside Store's8MiB scratch bound.
                let cost=self.locators.len().saturating_add(keys[at].len()).saturating_mul(6).saturating_add(128);
                if scratch.saturating_add(cost)>7*1024*1024&&!names.is_empty(){break;}
                scratch=scratch.saturating_add(cost);names.push(self.locator_key(&keys[at]));at+=1;
            }
            let heads=snapshot.open_table(HEADS).map_err(error)?;let payloads=snapshot.open_table(PAYLOADS).map_err(error)?;
            let values=names.iter().map(|key|{
                if cancel.is_some_and(|flag|flag.load(Ordering::Relaxed)){return Err(io::Error::new(io::ErrorKind::Interrupted,"packed locator read cancelled"));}
                let name=key.encode()?;immutable_records::read_named_payload(&heads,&payloads,&name)?.map(|value|{if value.bytes().len()!=36{return Err(invalid_data("invalid locator extent"));}Ok(value.bytes().to_vec())}).transpose()
            }).collect::<io::Result<Vec<_>>>()?;
            for bytes in values {result.push(bytes.map(|bytes|decode_locator(&bytes)).transpose()?);}
        }
        Ok(result)
    }
    /// At most64000 records and32MiB encoded row bytes per call. Each immutable
    /// page has at most1024 rows/8MiB. Pages and per-name locators are published
    /// atomically; unrelated names never require a read/merge or conflict retry.
    /// Concurrent writes to the same name retain the last committed locator.
    pub fn write_many(&self,records:&[(String,Vec<u8>)],cancel:Option<&AtomicBool>)->io::Result<Commit> {
        self.write_many_inner(records,None,cancel)
    }
    /// Publish records with exact logical child names in this namespace. Each
    /// source must occur in records; children may already exist or be in this
    /// batch. The physical page edge is always retained. At most 1023 distinct
    /// logical children per source fit the shared 1024-edge bound.
    pub fn write_many_with_dependencies(&self,records:&[(String,Vec<u8>)],dependencies:&BTreeMap<String,Vec<String>>,cancel:Option<&AtomicBool>)->io::Result<Commit>{
        if dependencies.len()>64000{return Err(io::Error::new(io::ErrorKind::InvalidInput,"packed dependency source count exceeds64000"));}
        // Bound translation before allocating duplicate exact Key strings.
        let mut dependency_bytes=0usize;
        for (source,targets) in dependencies {
            if targets.len()>1023{return Err(io::Error::new(io::ErrorKind::InvalidInput,"packed logical child count exceeds1023"));}
            dependency_bytes=dependency_bytes.saturating_add(source.len()+self.locators.len()+64);
            for target in targets{dependency_bytes=dependency_bytes.saturating_add(target.len()+self.locators.len()+64);}
            if dependency_bytes>64*1024*1024{return Err(io::Error::new(io::ErrorKind::InvalidInput,"packed dependency translation exceeds64MiB"));}
        }
        let mut named=BTreeMap::new();
        for (source,targets) in dependencies {
            if source.len()>KEY_BYTES||targets.iter().any(|target|target.len()>KEY_BYTES){return Err(io::Error::new(io::ErrorKind::InvalidInput,"packed dependency key exceeds limit"));}
            if targets.len()>1023{return Err(io::Error::new(io::ErrorKind::InvalidInput,"packed logical child count exceeds1023"));}
            named.insert(self.locator_key(source),targets.iter().map(|target|self.locator_key(target)).collect());
        }
        self.write_many_with_external_dependencies(records,&named,cancel)
    }
    /// Publish prepared pages, immutable locators and exact cross-namespace child
    /// edges in one existing Store transaction. Sources must be this writer's
    /// locator_key(name) and occur in records. Targets may use other namespaces
    /// in the same Store; no cross-database atomicity is implied. Rewriting a
    /// exact named HEAD identifies the current immutable locator.
    /// Exact payload+logical-edge matches are snapshot admitted. Entirely
    /// unchanged batches finish at that snapshot; mixed batches transactionally
    /// recheck proofs and return Conflict on concurrent changes. Only changed
    /// records need new pages.
    pub fn write_many_with_external_dependencies(&self,records:&[(String,Vec<u8>)],dependencies:&BTreeMap<Key,Vec<Key>>,cancel:Option<&AtomicBool>)->io::Result<Commit>{
        self.write_external(records,dependencies,None,cancel)
    }
    /// Publication and temporary producer ownership share one transaction. Even
    /// unchanged snapshot-admitted rows acquire stage ownership before returning.
    pub fn write_many_owned(&self,records:&[(String,Vec<u8>)],dependencies:&BTreeMap<Key,Vec<Key>>,stage:&ProducerStage,cancel:Option<&AtomicBool>)->io::Result<Commit>{
        self.write_external(records,dependencies,Some(stage),cancel)
    }
    fn write_external(&self,records:&[(String,Vec<u8>)],dependencies:&BTreeMap<Key,Vec<Key>>,stage:Option<&ProducerStage>,cancel:Option<&AtomicBool>)->io::Result<Commit>{
        if records.len()>64000{return Err(io::Error::new(io::ErrorKind::InvalidInput,"packed record count exceeds64000"));}
        let _scratch=reserve_writer_scratch(records.iter().map(|(key,value)|(key.as_str(),value.as_slice())),Some(dependencies))?;
        let borrowed=records.iter().map(|(key,value)|(key.as_str(),value.as_slice())).collect::<Vec<_>>();
        self.write_external_admitted(&borrowed,dependencies,stage,cancel)
    }
    /// Consume immutable producer payloads synchronously without an intermediate
    /// owned record window. Admission and actual packed publication are shared.
    pub fn write_many_borrowed_owned(&self,records:&[(&str,&[u8])],dependencies:&BTreeMap<Key,Vec<Key>>,stage:&ProducerStage,cancel:Option<&AtomicBool>)->io::Result<Commit>{self.write_external_borrowed(records,dependencies,Some(stage),cancel)}
    pub(crate) fn write_many_borrowed_with_external_dependencies(&self,records:&[(&str,&[u8])],dependencies:&BTreeMap<Key,Vec<Key>>,cancel:Option<&AtomicBool>)->io::Result<Commit>{self.write_external_borrowed(records,dependencies,None,cancel)}
    fn write_external_borrowed(&self,records:&[(&str,&[u8])],dependencies:&BTreeMap<Key,Vec<Key>>,stage:Option<&ProducerStage>,cancel:Option<&AtomicBool>)->io::Result<Commit>{
        let _scratch=reserve_writer_scratch(records.iter().copied(),Some(dependencies))?;
        self.write_external_admitted(records,dependencies,stage,cancel)
    }
    fn write_external_admitted(&self,records:&[(&str,&[u8])],dependencies:&BTreeMap<Key,Vec<Key>>,stage:Option<&ProducerStage>,cancel:Option<&AtomicBool>)->io::Result<Commit>{
        if dependencies.len()>64000{return Err(io::Error::new(io::ErrorKind::InvalidInput,"packed dependency source count exceeds64000"));}
        let mut bytes=0usize;
        for (source,targets) in dependencies{
            if source.namespace!=self.locators||source.namespace.len()>KEY_BYTES||source.name.len()>KEY_BYTES{return Err(io::Error::new(io::ErrorKind::InvalidInput,"packed dependency source is not a bounded local locator"));}
            if targets.len()>1023{return Err(io::Error::new(io::ErrorKind::InvalidInput,"packed logical child count exceeds1023"));}
            bytes=bytes.saturating_add(source.namespace.len()+source.name.len()+96);
            for target in targets{
                if target.namespace.len()>KEY_BYTES||target.name.len()>KEY_BYTES{return Err(io::Error::new(io::ErrorKind::InvalidInput,"external packed dependency key exceeds limit"));}
                bytes=bytes.saturating_add(target.namespace.len()+target.name.len()+96);
            }
            if bytes>64*1024*1024{return Err(io::Error::new(io::ErrorKind::InvalidInput,"packed external dependency batch exceeds64MiB"));}
        }
        // Validate the complete requested batch before filtering admitted rows.
        if records.len()>64000{return Err(io::Error::new(io::ErrorKind::InvalidInput,"packed record count exceeds64000"));}
        let last=records.iter().enumerate().map(|(index,(key,_))|(*key,index)).collect::<std::collections::HashMap<_,_>>();
        let mut record_bytes=0usize;
        for (index,(key,value)) in records.iter().enumerate(){
            if last.get(*key)!=Some(&index){continue;}
            let size=12usize.saturating_add(key.len()).saturating_add(value.len());
            if key.len()>KEY_BYTES||size>PAGE_BYTES-12{return Err(io::Error::new(io::ErrorKind::InvalidInput,"packed record exceeds page limits"));}
            record_bytes=record_bytes.saturating_add(size);if record_bytes>BATCH_BYTES{return Err(io::Error::new(io::ErrorKind::InvalidInput,"packed batch exceeds32MiB"));}
        }
        if dependencies.keys().any(|source|!last.contains_key(source.name.as_str())){return Err(io::Error::new(io::ErrorKind::InvalidInput,"dependency source is not in packed record batch"));}
        let admissions=self.store.with_read_snapshot(cancel,|snapshot|self.admit_exact(snapshot,records,&last,dependencies,cancel))?;
        // No publication effect exists when every final logical record and
        // exact child set was authenticated in the same snapshot. That snapshot
        // is the successful operation's linearization point; do not create a
        // no-op write transaction. Mixed batches still recheck all proofs.
        if admissions.len()==last.len()&&stage.is_none(){return Ok(Commit::Applied);}
        self.write_many_admitted(records,Some(dependencies),&admissions,stage,cancel)
    }
    /// Snapshot admission is provisional until the ordinary write transaction
    /// rechecks the exact immutable locator, page identity and logical edge proof.
    fn admit_exact(&self,snapshot:&redb::ReadTransaction,records:&[(&str,&[u8])],last:&std::collections::HashMap<&str,usize>,dependencies:&BTreeMap<Key,Vec<Key>>,cancel:Option<&AtomicBool>)->io::Result<Vec<dependency_gc::PackedAdmission>>{
        let heads=snapshot.open_table(HEADS).map_err(error)?;let payloads=snapshot.open_table(PAYLOADS).map_err(error)?;
        let mut proofs=Vec::new();let mut proof_bytes=0usize;
        // One current verified page is bounded by8MiB encoded+8MiB decoded
        // plus<=1024 offsets. It never survives this read transaction; page
        // authority/existence is observed afresh in every later snapshot.
        let mut current_page:Option<(Key,crate::VerifiedRecord,DecodedPage,dm_work::retained_memory::AllocationReservation)>=None;
        for (index,(name,wanted)) in records.iter().enumerate(){
            if last.get(*name)!=Some(&index){continue;}
            if cancel.is_some_and(|flag|flag.load(Ordering::Relaxed)){return Err(io::Error::new(io::ErrorKind::Interrupted,"packed admission cancelled"));}
            let source=self.locator_key(name);let encoded=source.encode()?;
            let Some(locator)=immutable_records::read_named_payload(&heads,&payloads,&encoded)? else{continue;};
            if locator.bytes().len()!=36{return Err(invalid_data("invalid admission locator extent"));}
            let locator_value=decode_locator(locator.bytes())?;
            let page=Key::new(&self.pages,&locator_value.page);
            let charge=source.namespace.len()+source.name.len()+page.namespace.len()+page.name.len()+256;
            if charge>(64*1024*1024usize).saturating_sub(proof_bytes){continue;}
            if current_page.as_ref().is_none_or(|(key,_,_,_)|key!=&page){
                current_page=None;
                // Admission may demand an existing full page even for a tiny
                // requested value. Reserve that workspace only when a locator
                // actually exists, rather than on every fresh publication.
                let _page_scratch=publisher_account().try_reserve(3*PAGE_BYTES+PAGE_ROWS*32,usize::MAX).ok_or_else(||io::Error::new(io::ErrorKind::Unsupported,"packed admission page scratch pressure"))?;
                let batch=match self.read_pages(snapshot,std::slice::from_ref(&page),PAGE_BYTES+32,cancel){
                    Ok(batch)=>batch,
                    // Absence licenses repair; corrupt SHA/shape remains error.
                    Err(error) if error.kind()==io::ErrorKind::InvalidData&&error.to_string()=="immutable payload missing"=>continue,
                    Err(error)=>return Err(error),
                };
                let Some(payload)=batch.values.into_iter().next().flatten() else{continue;};
                if payload.identity()!=page.name{return Err(invalid_data("packed admission page SHA mismatch"));}
                let decoded=self.decode_cached_page(&page,&payload)?;
                current_page=Some((page.clone(),payload,decoded,_page_scratch));
            }
            let (_,payload,decoded,_)=current_page.as_ref().unwrap();
            let Some(&(key_start,key_end,start,end))=decoded.offsets.get(locator_value.slot as usize) else{continue;};
            if &decoded.bytes[key_start..key_end]!=name.as_bytes()||&decoded.bytes[start..end]!=*wanted{continue;}
            let mut targets=dependencies.get(&source).into_iter().flatten().map(Key::encode).collect::<io::Result<Vec<_>>>()?;targets.sort();targets.dedup();let physical=page.encode()?;targets.retain(|target|target!=&physical);
            let wanted_identity=dependency_gc::logical_identity(&targets)?;
            proof_bytes+=charge;
            proofs.push(dependency_gc::PackedAdmission {source,source_identity:locator.identity().to_owned(),page_identity:payload.identity().to_owned(),page,logical_identity:wanted_identity});
        }
        dependency_gc::retain_logical_admissions(snapshot,&mut proofs,cancel)?;
        Ok(proofs)
    }
    fn write_many_inner(&self,records:&[(String,Vec<u8>)],dependencies:Option<&BTreeMap<Key,Vec<Key>>>,cancel:Option<&AtomicBool>)->io::Result<Commit>{
        if records.len()>64000{return Err(io::Error::new(io::ErrorKind::InvalidInput,"packed record count exceeds64000"));}
        let _scratch=reserve_writer_scratch(records.iter().map(|(key,value)|(key.as_str(),value.as_slice())),dependencies)?;
        let borrowed=records.iter().map(|(key,value)|(key.as_str(),value.as_slice())).collect::<Vec<_>>();
        self.write_many_admitted(&borrowed,dependencies,&[],None,cancel)
    }
    fn write_many_admitted(&self,records:&[(&str,&[u8])],dependencies:Option<&BTreeMap<Key,Vec<Key>>>,admissions:&[dependency_gc::PackedAdmission],stage:Option<&ProducerStage>,cancel:Option<&AtomicBool>)->io::Result<Commit>{
        if records.len()>64000 {return Err(io::Error::new(io::ErrorKind::InvalidInput,"packed record count exceeds64000"));}
        // Query producers supply their consumption order. Sorting content SHA
        // names scatters adjacent source queries across large physical pages,
        // making a bounded four-query read hydrate several megabytes per row.
        // Preserve locality while retaining the existing last-duplicate-wins
        // contract. Packing is private storage layout, not semantic identity.
        let last:std::collections::HashMap<_,_>=records.iter().enumerate()
            .map(|(index,(key,_))|(*key,index)).collect();
        let admitted=admissions.iter().map(|proof|proof.source.name.as_str()).collect::<std::collections::BTreeSet<_>>();
        let mut changes=Vec::new();let mut locators=BTreeMap::<String,Locator>::new();
        let mut page=MAGIC.to_vec();page.extend_from_slice(&0u32.to_le_bytes());let mut rows=Vec::<String>::new();let mut bytes=0usize;
        fn seal(page:&mut Vec<u8>,rows:&mut Vec<String>,namespace:&str,changes:&mut Vec<PreparedChange>,locators:&mut BTreeMap<String,Locator>) {
            if rows.is_empty(){return;}
            page[8..12].copy_from_slice(&(rows.len() as u32).to_le_bytes());let raw=std::mem::replace(page,MAGIC.to_vec());let encoded=AuthenticatedPayload::owned(encode_page_storage(raw));let name=immutable_records::hex(encoded.identity().as_bytes());
            for (slot,key) in rows.drain(..).enumerate(){locators.insert(key,Locator {page:name.clone(),slot:slot as u32});}
            changes.push(PreparedChange {key:Key::new(namespace,name),payload:encoded});page.extend_from_slice(&0u32.to_le_bytes());
        }
        for (index,(key,value)) in records.iter().enumerate() {
            if last.get(*key)!=Some(&index)||admitted.contains(*key){continue;}
            let key=*key;let value=*value;
            let size=12usize.checked_add(key.len()).and_then(|n|n.checked_add(value.len())).ok_or_else(||invalid_data("packed record size overflow"))?;
            if key.len()>KEY_BYTES || size>PAGE_BYTES-12 {return Err(io::Error::new(io::ErrorKind::InvalidInput,"packed record exceeds page limits"));}
            if rows.len()==PAGE_ROWS || page.len()+size>PAGE_BYTES {seal(&mut page,&mut rows,&self.pages,&mut changes,&mut locators);}
            bytes=bytes.checked_add(size).ok_or_else(||invalid_data("packed batch overflow"))?;
            if bytes>BATCH_BYTES {return Err(io::Error::new(io::ErrorKind::InvalidInput,"packed batch exceeds32MiB"));}
            page.extend_from_slice(&(key.len() as u32).to_le_bytes());page.extend_from_slice(&(value.len() as u64).to_le_bytes());page.extend_from_slice(key.as_bytes());page.extend_from_slice(value);rows.push(key.to_owned());
        }
        seal(&mut page,&mut rows,&self.pages,&mut changes,&mut locators);
        if locators.is_empty()&&admissions.is_empty(){if dependencies.is_some_and(|dependencies|!dependencies.is_empty()){return Err(io::Error::new(io::ErrorKind::InvalidInput,"dependency source is not in empty packed batch"));}return Ok(Commit::Applied);}
        for (key,locator) in locators {
            changes.push(PreparedChange {key:self.locator_key(&key),payload:AuthenticatedPayload::owned(encode_locator(&locator)?)});
        }
        if let Some(stage)=stage{
            let members=last.keys().map(|name|self.locator_key(name)).collect::<Vec<_>>();
            stage.commit_packed(&self.store,&changes,&self.locators,dependencies.unwrap_or(&BTreeMap::new()),admissions,&members,cancel)
        }else{self.store.commit_packed(&changes,&self.locators,dependencies,admissions,cancel)}
    }
    /// Missing named locators return None. A located missing/corrupt page is an
    /// error, never proof of absence. Values are hydrated only for requested keys.
    pub fn read_many(&self,keys:&[String],max_payload_bytes:usize,max_batch_bytes:usize,cancel:Option<&AtomicBool>)->io::Result<Vec<Option<Vec<u8>>>> {
        self.read_inner(keys,max_payload_bytes,max_batch_bytes,cancel,false)
    }
    /// Returns an ordered witnessed prefix fitting the payload byte budget.
    /// Omitted trailing keys have not been observed and must not count as misses.
    pub fn read_prefix(&self,keys:&[String],max_payload_bytes:usize,max_batch_bytes:usize,cancel:Option<&AtomicBool>)->io::Result<Vec<Option<Vec<u8>>>> {
        self.read_inner(keys,max_payload_bytes,max_batch_bytes,cancel,true)
    }
    fn read_inner(&self,keys:&[String],max_payload_bytes:usize,max_batch_bytes:usize,cancel:Option<&AtomicBool>,prefix:bool)->io::Result<Vec<Option<Vec<u8>>>> {
        self.store.with_read_snapshot(cancel,|snapshot|self.read_snapshot(snapshot,keys,max_payload_bytes,max_batch_bytes,cancel,prefix))
    }
    fn read_snapshot(&self,snapshot:&redb::ReadTransaction,keys:&[String],max_payload_bytes:usize,max_batch_bytes:usize,cancel:Option<&AtomicBool>,prefix:bool)->io::Result<Vec<Option<Vec<u8>>>> {
        use std::sync::atomic::Ordering::Relaxed;
        if keys.len()>64000 || keys.iter().any(|key|key.len()>KEY_BYTES) {return Err(io::Error::new(io::ErrorKind::InvalidInput,"packed read key limits exceeded"));}
        self.reads.calls.fetch_add(1,Relaxed);self.reads.records.fetch_add(keys.len() as u64,Relaxed);
        let locator_started=std::time::Instant::now();
        let locators=self.read_locators(snapshot,keys,cancel)?;
        self.reads.locator_ns.fetch_add(locator_started.elapsed().as_nanos() as u64,Relaxed);
        let max_batch_bytes=max_batch_bytes.min(INDEX_BYTES);
        if !prefix {
            // Group by immutable identity so repeated locators share a read,
            // including historical pages packed in SHA-name order.
            let mut requests=BTreeMap::<String,Vec<(usize,u32)>>::new();
            for index in 0..keys.len() {
                if let Some(locator)=&locators[index] {
                    requests.entry(locator.page.clone()).or_default().push((index,locator.slot));
                }
            }
            let names:Vec<_>=requests.keys().map(|name|Key::new(&self.pages,name)).collect();
            let mut result=vec![None;keys.len()];let mut total=0usize;
            for group in names.chunks(4) {
                let read_started=std::time::Instant::now();
                let batch=self.read_pages(snapshot,group,BATCH_BYTES+4*32,cancel)?;
                self.reads.read_ns.fetch_add(read_started.elapsed().as_nanos() as u64,Relaxed);
                for (name,bytes) in group.iter().zip(batch.values) {
                    let bytes=bytes.ok_or_else(||invalid_data("packed locator page missing"))?;
                    self.reads.pages.fetch_add(1,Relaxed);
                    let verify_started=std::time::Instant::now();
                    if bytes.identity()!=name.name{return Err(invalid_data("packed page SHA mismatch"));}
                    let decoded=self.decode_cached_page(name,&bytes)?;
                    let bytes=decoded.bytes.as_ref();
                    let offsets=&decoded.offsets;
                    self.reads.verification_ns.fetch_add(verify_started.elapsed().as_nanos() as u64,Relaxed);
                    for &(index,slot) in &requests[&name.name] {
                        let &(key_start,key_end,start,end)=offsets.get(slot as usize).ok_or_else(||invalid_data("packed locator slot out of bounds"))?;
                        if &bytes[key_start..key_end]!=keys[index].as_bytes(){return Err(invalid_data("packed locator key mismatch"));}
                        let len=end-start;
                        if len>max_payload_bytes||total.checked_add(len).is_none_or(|sum|sum>max_batch_bytes){return Err(io::Error::new(io::ErrorKind::InvalidInput,"packed payload hydration budget exceeded"));}
                        total+=len;self.reads.requested_bytes.fetch_add(len as u64,Relaxed);result[index]=Some(bytes[start..end].to_vec());
                    }
                }
            }
            return Ok(result);
        }
        let mut result=Vec::new();let mut total=0usize;
        // One bounded page window; adjacent locators reuse its verified bytes.
        let mut current:Option<(String,DecodedPage)>=None;
        for (key,locator) in keys.iter().zip(&locators) {
            let Some(locator)=locator else {result.push(None);continue;};
            if current.as_ref().is_none_or(|(name,_)|name!=&locator.page) {
                let read_started=std::time::Instant::now();
                let batch=self.read_pages(snapshot,&[Key::new(&self.pages,&locator.page)],PAGE_BYTES+32,cancel)?;
                self.reads.read_ns.fetch_add(read_started.elapsed().as_nanos() as u64,Relaxed);
                let bytes=batch.values.into_iter().next().flatten().ok_or_else(||invalid_data("packed locator page missing"))?;
                self.reads.pages.fetch_add(1,Relaxed);
                let verify_started=std::time::Instant::now();
                if bytes.identity()!=locator.page {return Err(invalid_data("packed page SHA mismatch"));}
                let decoded=self.decode_cached_page(&Key::new(&self.pages,&locator.page),&bytes)?;current=Some((locator.page.clone(),decoded));
                self.reads.verification_ns.fetch_add(verify_started.elapsed().as_nanos() as u64,Relaxed);
            }
            let (_,decoded)=current.as_ref().unwrap();
            let bytes=decoded.bytes.as_ref();let offsets=&decoded.offsets;
            let &(key_start,key_end,start,end)=offsets.get(locator.slot as usize).ok_or_else(||invalid_data("packed locator slot out of bounds"))?;
            if &bytes[key_start..key_end]!=key.as_bytes() {return Err(invalid_data("packed locator key mismatch"));}
            let len=end-start;
            if len>max_payload_bytes || total.checked_add(len).is_none_or(|sum|sum>max_batch_bytes) {
                if prefix {break;}return Err(io::Error::new(io::ErrorKind::InvalidInput,"packed payload hydration budget exceeded"));
            }
            total+=len;self.reads.requested_bytes.fetch_add(len as u64,Relaxed);result.push(Some(bytes[start..end].to_vec()));
        }
        Ok(result)
    }
}
// Versioned private storage envelope. Locators authenticate the stored envelope;
// decompression is bounded before allocation and decoded rows retain all checks.
fn encode_page_storage(raw:Vec<u8>)->Vec<u8> {
    if raw.len()<4096{return raw;}
    let compressed=lz4_flex::block::compress(&raw);
    if compressed.len().saturating_add(12)>=raw.len().saturating_sub(raw.len()/8){return raw;}
    let mut encoded=Vec::with_capacity(compressed.len()+12);
    encoded.extend_from_slice(COMPRESSED_MAGIC);
    encoded.extend_from_slice(&(raw.len() as u32).to_le_bytes());
    encoded.extend_from_slice(&compressed);encoded
}
fn decode_page_storage(bytes:&[u8])->io::Result<std::borrow::Cow<'_,[u8]>> {
    if bytes.starts_with(MAGIC){return Ok(std::borrow::Cow::Borrowed(bytes));}
    if bytes.len()<12||bytes.len()>PAGE_BYTES||!bytes.starts_with(COMPRESSED_MAGIC){return Err(invalid_data("invalid packed storage envelope"));}
    let len=u32::from_le_bytes(bytes[8..12].try_into().unwrap()) as usize;
    if !(12..=PAGE_BYTES).contains(&len){return Err(invalid_data("packed decompression budget exceeded"));}
    let decoded=lz4_flex::block::decompress(&bytes[12..],len).map_err(error)?;
    if decoded.len()!=len{return Err(invalid_data("packed decompression length mismatch"));}
    Ok(std::borrow::Cow::Owned(decoded))
}
fn decode_page(bytes:&[u8])->io::Result<Vec<(usize,usize,usize,usize)>> {
    if bytes.len()<12||bytes.len()>PAGE_BYTES||&bytes[..8]!=MAGIC{return Err(invalid_data("invalid packed page header"));}
    let count=u32::from_le_bytes(bytes[8..12].try_into().unwrap()) as usize;if count>PAGE_ROWS{return Err(invalid_data("packed page row count"));}
    let mut at=12usize;let mut result=Vec::with_capacity(count);
    for _ in 0..count {
        let header=bytes.get(at..at.checked_add(12).ok_or_else(||invalid_data("packed row overflow"))?).ok_or_else(||invalid_data("truncated packed row"))?;
        let key_len=u32::from_le_bytes(header[..4].try_into().unwrap()) as usize;
        let value_len=usize::try_from(u64::from_le_bytes(header[4..12].try_into().unwrap())).map_err(error)?;
        let key_start=at+12;let key_end=key_start.checked_add(key_len).ok_or_else(||invalid_data("packed key overflow"))?;
        let end=key_end.checked_add(value_len).ok_or_else(||invalid_data("packed value overflow"))?;
        if key_len>KEY_BYTES||end>bytes.len()||std::str::from_utf8(&bytes[key_start..key_end]).is_err(){return Err(invalid_data("invalid packed row bounds"));}
        result.push((key_start,key_end,key_end,end));at=end;
    }
    if at!=bytes.len(){return Err(invalid_data("packed page trailing bytes"));}Ok(result)
}

// Exact fixed-size locator payload, protected by Store's SHA envelope.
fn encode_locator(locator:&Locator)->io::Result<Vec<u8>> {
    if locator.page.len()!=64||!locator.page.bytes().all(|b|b.is_ascii_digit()||(b'a'..=b'f').contains(&b))||locator.slot as usize>=PAGE_ROWS {
        return Err(invalid_data("invalid packed locator publication"));
    }
    let mut bytes=Vec::with_capacity(36);
    for pair in locator.page.as_bytes().chunks_exact(2) {
        let digit=|b:u8|if b<=b'9'{b-b'0'}else{b-b'a'+10};
        bytes.push((digit(pair[0])<<4)|digit(pair[1]));
    }
    bytes.extend_from_slice(&locator.slot.to_le_bytes());Ok(bytes)
}
fn decode_locator(bytes:&[u8])->io::Result<Locator> {
    if bytes.len()!=36{return Err(invalid_data("invalid packed locator length"));}
    let slot=u32::from_le_bytes(bytes[32..].try_into().unwrap());
    if slot as usize>=PAGE_ROWS{return Err(invalid_data("invalid packed locator slot"));}
    Ok(Locator {page:immutable_records::hex(&bytes[..32]),slot})
}
