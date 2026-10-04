//! Disk-backed structural composition, using the linker's existing witnesses.
//! This index authorizes no semantic reuse: callers still use ObjectWitness and
//! the authoritative dependency graph. Physical prefixes must remain exact.
use crate::object_directory::{AllocationCounts,LinkedObject,ObjectPages,ObjectWitness,OrderedDirectory};
use dm_store::{Digest256,Key,Store};
use serde::{Deserialize,Serialize};
use sha2::{Digest,Sha256};
use std::{collections::{BTreeMap,BTreeSet},io,io::Write,ops::Range,sync::{Arc,Mutex}};
const LEAF:usize=64;
const FANOUT:usize=32;
const PAGE_BYTES:usize=1024*1024;
const MAX_OBJECTS:usize=1_000_000;
const MAX_DEPTH:u8=16;
const ORDER_BYTES:usize=16*1024*1024;
const NODE_NAMESPACE:&str="ordered-composition-nodes-v2";
fn invalid(message:&'static str)->io::Error{io::Error::new(io::ErrorKind::InvalidData,message)}
#[derive(Clone,Debug,Eq,PartialEq,Serialize,Deserialize)]
pub struct PrefixSummary {pub objects:usize,pub start:AllocationCounts,pub end:AllocationCounts}
impl PrefixSummary {
    fn valid(&self)->bool{self.objects>0&&self.objects<=MAX_OBJECTS&&self.end.strings>=self.start.strings&&self.end.variables>=self.start.variables&&self.end.lists>=self.start.lists&&self.end.procedures>=self.start.procedures&&self.end.references>=self.start.references&&self.end.instances>=self.start.instances}
    /// Observed physical counts, including reserved slots. These are not a
    /// relocatable allocation function: rebase through the existing recipes.
    pub fn observed_delta(&self)->Option<AllocationCounts>{Some(AllocationCounts{strings:self.end.strings.checked_sub(self.start.strings)?,variables:self.end.variables.checked_sub(self.start.variables)?,lists:self.end.lists.checked_sub(self.start.lists)?,procedures:self.end.procedures.checked_sub(self.start.procedures)?,references:self.end.references.checked_sub(self.start.references)?,instances:self.end.instances.checked_sub(self.start.instances)?})}
}
#[derive(Clone,Debug,Eq,PartialEq,Serialize,Deserialize)]
struct NodeRef {identity:Digest256,depth:u8,summary:PrefixSummary}
#[derive(Serialize,Deserialize)]
enum Node {Leaf(#[serde(deserialize_with="decode_leaf")] Vec<LinkedObject>),Branch(#[serde(deserialize_with="decode_children")] Vec<NodeRef>),AddressedLeaf(#[serde(deserialize_with="decode_locators")] Vec<ObjectLocator>),Object(LinkedObject)}
/// Authenticated lookup metadata, never a substitute for the full reuse witness.
/// Its enclosing pinned directory owns the addressed witness payload.
#[derive(Clone,Debug,Serialize,Deserialize)]
pub struct ObjectLocator {
    pub key:String,pub semantic_identity:String,pub recipe_identity:String,
    pub start:AllocationCounts,pub end:AllocationCounts,pub pages:ObjectPages,
    pub read_marker:Option<String>,payload:Digest256,
    #[serde(skip)] legacy:Option<Arc<LinkedObject>>,
}
impl ObjectLocator {
    pub fn is_legacy_inline(&self)->bool{self.legacy.is_some()}
    fn from_object(object:&LinkedObject,payload:Digest256)->Self{Self{key:object.key.clone(),semantic_identity:object.witness.semantic_identity.clone(),recipe_identity:object.witness.recipe_identity.clone(),start:object.witness.start.clone(),end:object.end.clone(),pages:object.pages.clone(),read_marker:object.witness.read_identities.first().cloned(),payload,legacy:None}}
    fn summary(&self)->PrefixSummary{PrefixSummary{objects:1,start:self.start.clone(),end:self.end.clone()}}
    pub fn valid_ranges(&self)->bool{self.summary().valid()&&!self.key.is_empty()&&self.pages.ranges.iter().all(|range|range.start.checked_add(range.count).is_some())&&[&self.semantic_identity,&self.recipe_identity].iter().all(|value|value.len()==64&&value.bytes().all(|b|b.is_ascii_hexdigit()))&&self.read_marker.as_ref().is_none_or(|value|value.len()==64&&value.bytes().all(|b|b.is_ascii_hexdigit()))}
    pub fn charge_retained(&self,ledger:&mut crate::retained_memory::RetainedMemoryLedger){
        ledger.add_owned(self.key.capacity()+self.semantic_identity.capacity()+self.recipe_identity.capacity()+self.read_marker.as_ref().map_or(0,String::capacity));
        ledger.add_owned(self.pages.physical_manifest.capacity()+self.pages.typed_manifests.capacity()*std::mem::size_of::<(String,String)>()+self.pages.typed_manifests.iter().map(|(a,b)|a.capacity()+b.capacity()).sum::<usize>()+self.pages.ranges.capacity()*std::mem::size_of::<crate::object_directory::ObjectRange>());
        if let Some(object)=&self.legacy{ledger.add_shared(Arc::as_ptr(object),std::mem::size_of::<LinkedObject>()+32);object.charge_retained(ledger);}
    }
}
fn decode_locators<'de,D:serde::Deserializer<'de>>(deserializer:D)->Result<Vec<ObjectLocator>,D::Error>{bounded::<D,ObjectLocator,FANOUT>(deserializer)}
fn bounded<'de,D,T,const N:usize>(deserializer:D)->Result<Vec<T>,D::Error> where D:serde::Deserializer<'de>,T:Deserialize<'de>{
    struct Items<T,const N:usize>(std::marker::PhantomData<T>);
    impl<'de,T:Deserialize<'de>,const N:usize> serde::de::Visitor<'de> for Items<T,N>{type Value=Vec<T>;
        fn expecting(&self,f:&mut std::fmt::Formatter)->std::fmt::Result{write!(f,"at most {N} composition entries")}
        fn visit_seq<A:serde::de::SeqAccess<'de>>(self,mut seq:A)->Result<Vec<T>,A::Error>{let mut rows=Vec::with_capacity(seq.size_hint().unwrap_or(0).min(N));while let Some(row)=seq.next_element()?{if rows.len()>=N{return Err(serde::de::Error::custom("composition node count exceeds bound"));}rows.push(row);}Ok(rows)}
    }deserializer.deserialize_seq(Items::<T,N>(std::marker::PhantomData))
}
fn decode_leaf<'de,D:serde::Deserializer<'de>>(deserializer:D)->Result<Vec<LinkedObject>,D::Error>{bounded::<D,LinkedObject,LEAF>(deserializer)}
fn decode_children<'de,D:serde::Deserializer<'de>>(deserializer:D)->Result<Vec<NodeRef>,D::Error>{bounded::<D,NodeRef,FANOUT>(deserializer)}
struct PageSink(Vec<u8>);
impl Write for PageSink {
    fn write(&mut self,bytes:&[u8])->io::Result<usize>{if self.0.len().saturating_add(bytes.len())>PAGE_BYTES{return Err(invalid("composition page encoding exceeds bound"));}self.0.extend_from_slice(bytes);Ok(bytes.len())}
    fn flush(&mut self)->io::Result<()>{Ok(())}
}
fn encode(value:&impl Serialize)->io::Result<Vec<u8>>{let mut sink=PageSink(Vec::new());rmp_serde::encode::write(&mut sink,value).map_err(io::Error::other)?;Ok(sink.0)}
#[derive(Clone,Serialize,Deserialize)]
struct RootRecord {version:u8,node:Option<NodeRef>,order:Digest256}
/// Constructed only from publication or an authenticated persisted root.
#[derive(Clone)]
pub struct CompositionRoot {identity:Digest256,record:RootRecord,pin:dm_store::RootPin,source:Store,roster:Option<Digest256>}
impl CompositionRoot {
    pub fn identity(&self)->Digest256{self.identity}
    pub fn len(&self)->usize{self.record.node.as_ref().map_or(0,|node|node.summary.objects)}
    pub fn is_empty(&self)->bool{self.len()==0}
    pub fn summary(&self)->Option<&PrefixSummary>{self.record.node.as_ref().map(|node|&node.summary)}
    pub fn retained_pin_bytes(&self)->usize{self.pin.retained_bytes()+std::mem::size_of::<Store>()+self.source.database_path().as_os_str().len()*4}
}
/// Immutable rows minted only by an authenticated tree read or its writer.
/// Root ownership and source-store identity travel with the physical roster.
#[derive(Clone)]
pub struct CompositionRoster {root:CompositionRoot,rows:Arc<[Arc<ObjectLocator>]>,capabilities:RosterCapabilities,immutable_bytes:usize,manifests:Arc<Mutex<Option<Arc<ManifestSummary>>>>,manifest_account:Arc<crate::retained_memory::AllocationAccount>,key_index:Arc<Mutex<Option<Arc<RosterKeyIndex>>>>}
#[derive(Clone,Copy)]
struct RosterCapabilities {has_legacy:bool,valid_ranges:bool}
struct RosterKeyIndex {keys:BTreeMap<String,Vec<usize>>,proofs:BTreeMap<String,Vec<usize>>,legacy:bool,bytes:usize,_reservation:crate::retained_memory::AllocationReservation}
/// Opaque source-owned query handle; an unavailable optional index scans
/// the authenticated compact rows rather than manufacturing an empty bucket.
#[derive(Clone)]
pub struct RosterLookup {source:CompositionRoster,index:Option<Arc<RosterKeyIndex>>}
impl RosterLookup {
    pub fn index_bytes(&self)->usize{self.index.as_ref().map_or(0,|index|index.bytes)}
    pub fn by_key<'s,'q>(&'s self,key:&'q str)->Box<dyn Iterator<Item=&'s ObjectLocator>+'q> where 's:'q{
        if let Some(index)=&self.index{Box::new(index.keys.get(key).into_iter().flatten().map(move|slot|self.source.rows[*slot].as_ref()))}
        else{Box::new(self.source.rows.iter().filter(move|row|row.key==key).map(AsRef::as_ref))}
    }
    pub fn by_proof<'s,'q>(&'s self,proof:&'q str)->Box<dyn Iterator<Item=&'s ObjectLocator>+'q> where 's:'q{
        if let Some(index)=&self.index{Box::new(index.proofs.get(proof).into_iter().flatten().map(move|slot|self.source.rows[*slot].as_ref()))}
        else{Box::new(self.source.rows.iter().filter(move|row|row.pages.physical_manifest==proof).map(AsRef::as_ref))}
    }
    pub fn charge_retained(&self,ledger:&mut crate::retained_memory::RetainedMemoryLedger){self.source.charge_retained(ledger);ledger.add_owned(std::mem::size_of::<Self>());}
}
pub struct ManifestSummary {rows:Arc<[(String,String)]>,_reservation:crate::retained_memory::AllocationReservation}
impl ManifestSummary {pub fn iter(&self)->std::slice::Iter<'_ ,(String,String)>{self.rows.iter()}}
impl CompositionRoster {
    // Only actual writer/read rows derive these structural capabilities.
    // They never authorize semantic reuse or override individual link proofs.
    fn new(root:CompositionRoot,rows:Vec<Arc<ObjectLocator>>)->Self {
        let capabilities=rows.iter().fold(RosterCapabilities{has_legacy:false,valid_ranges:true},|mut facts,row|{facts.has_legacy|=row.is_legacy_inline();facts.valid_ranges&=row.valid_ranges();facts});
        // All locators and legacy witness payloads are immutable and retained
        // by these rows. Sum per-row ownership conservatively: aliases across
        // distinct source rosters may overcharge, never lose live ownership.
        let immutable_bytes=rows.iter().fold(rows.len()*std::mem::size_of::<Arc<ObjectLocator>>()+32,|bytes,row|{
            let mut ledger=crate::retained_memory::RetainedMemoryLedger::new();row.charge_retained(&mut ledger);
            bytes.saturating_add(std::mem::size_of::<ObjectLocator>()+32).saturating_add(ledger.bytes())
        });
        Self{root,rows:rows.into(),capabilities,immutable_bytes,manifests:Arc::new(Mutex::new(None)),manifest_account:Arc::new(crate::retained_memory::AllocationAccount::default()),key_index:Arc::new(Mutex::new(None))}
    }
    pub fn root(&self)->&CompositionRoot{&self.root}
    pub fn rows(&self)->&[Arc<ObjectLocator>]{&self.rows}
    /// Exact compact ownership names from this authenticated immutable roster.
    /// Shared clones of an untouched source reuse this producer summary; it
    /// grants no semantic license and contains no decoded witness payload.
    pub fn typed_manifest_names(&self)->io::Result<Arc<ManifestSummary>> {
        let mut cached=self.manifests.lock().map_err(|_|invalid("composition manifest summary lock poisoned"))?;
        if let Some(summary)=cached.as_ref(){return Ok(summary.clone());}
        let mut reservation=self.manifest_account.reserve(2*ORDER_BYTES+2*PAGE_BYTES);
        let mut names=BTreeSet::new();let mut bytes=0usize;
        for row in self.rows.iter(){for (kind,name) in &row.pages.typed_manifests {
            // Only these producer-owned artifact roles are checkpoint children.
            if !matches!(kind.as_str(),"projection-input-v3"|"physical-range-v1"|"portable-range-v2"){continue;}
            if !names.contains(&(kind.clone(),name.clone())) {
                if names.len()>=4096{return Err(invalid("composition manifest children exceed bound"));}
                let charge=kind.len().saturating_add(name.len()).saturating_add(128);
                bytes=bytes.checked_add(charge).filter(|bytes|*bytes<=ORDER_BYTES).ok_or_else(||invalid("composition manifest summary exceeds bound"))?;
                names.insert((kind.clone(),name.clone()));
            }
        }}
        let rows:Arc<[(String,String)]>=names.into_iter().collect();
        reservation.resize(bytes+std::mem::size_of::<ManifestSummary>()+32);
        let summary=Arc::new(ManifestSummary{rows,_reservation:reservation});*cached=Some(summary.clone());Ok(summary)
    }
    fn source_key_index(&self,max_bytes:usize)->io::Result<Option<Arc<RosterKeyIndex>>> {
        let mut cached=self.key_index.lock().map_err(|_|invalid("composition source index lock poisoned"))?;
        if let Some(index)=cached.as_ref(){return Ok((index.bytes<=max_bytes).then(||index.clone()));}
        if self.rows.len()>MAX_OBJECTS{return Ok(None);}
        let mut reservation=self.manifest_account.reserve(2*ORDER_BYTES+2*PAGE_BYTES);
        let mut keys=BTreeMap::<String,Vec<usize>>::new();let mut proofs=BTreeMap::<String,Vec<usize>>::new();let legacy=self.capabilities.has_legacy;let mut bytes=std::mem::size_of::<RosterKeyIndex>()+32;
        for(slot,row)in self.rows.iter().enumerate(){
            // Entry borrows existing keys; only first occurrences clone a name.
            if let Some(ordinals)=keys.get_mut(row.key.as_str()) {
                bytes=bytes.saturating_add(64);if bytes>max_bytes.min(ORDER_BYTES){return Ok(None);}ordinals.push(slot);
            }else{
                bytes=bytes.saturating_add(row.key.len()+256);if bytes>max_bytes.min(ORDER_BYTES){return Ok(None);}
                keys.insert(row.key.clone(),vec![slot]);
            }
            let proof=&row.pages.physical_manifest;
            if let Some(ordinals)=proofs.get_mut(proof.as_str()) {
                bytes=bytes.saturating_add(64);if bytes>max_bytes.min(ORDER_BYTES){return Ok(None);}ordinals.push(slot);
            }else{
                bytes=bytes.saturating_add(proof.len()+256);if bytes>max_bytes.min(ORDER_BYTES){return Ok(None);}proofs.insert(proof.clone(),vec![slot]);
            }
        }
        reservation.resize(bytes);
        let index=Arc::new(RosterKeyIndex{keys,proofs,legacy,bytes,_reservation:reservation});*cached=Some(index.clone());Ok(Some(index))
    }
    pub fn lookup(&self,max_index_bytes:usize)->io::Result<RosterLookup>{Ok(RosterLookup{source:self.clone(),index:self.source_key_index(max_index_bytes.min(ORDER_BYTES))?})}
    pub fn edits(&self)->Option<RosterEdits>{
        if self.capabilities.has_legacy||!self.capabilities.valid_ranges||self.rows.len()>ORDER_BYTES/128{return None;}
        Some(RosterEdits{source:self.clone(),seen:vec![false;self.rows.len()],completed:0,updates:BTreeMap::new(),bytes:0,compatible:true})
    }
    pub fn charge_retained(&self,ledger:&mut crate::retained_memory::RetainedMemoryLedger){
        ledger.add_owned(self.root.retained_pin_bytes());
        ledger.add_shared(Arc::as_ptr(&self.manifests),std::mem::size_of::<Mutex<Option<Arc<ManifestSummary>>>>()+32);
        self.manifest_account.charge(ledger);
        ledger.add_shared(Arc::as_ptr(&self.key_index),std::mem::size_of::<Mutex<Option<Arc<RosterKeyIndex>>>>()+32);

        ledger.add_shared(Arc::as_ptr(&self.rows),self.immutable_bytes);
    }
}
/// Actual finalized producer rows are the only input. No caller-supplied
/// unchanged flags are accepted; complete ordinal coverage is required.
pub struct RosterEdits {source:CompositionRoster,seen:Vec<bool>,completed:usize,updates:BTreeMap<usize,Arc<ObjectLocator>>,bytes:usize,compatible:bool}
impl RosterEdits {
    pub fn set(&mut self,ordinal:usize,row:&ObjectLocator)->io::Result<Option<Arc<ObjectLocator>>> {
        let previous=self.source.rows.get(ordinal).ok_or_else(||invalid("composition finalized ordinal exceeds source"))?;
        if self.seen[ordinal]{return Err(invalid("composition producer finalized ordinal twice"));}
        self.seen[ordinal]=true;self.completed+=1;
        if !self.compatible{return Ok(None);}
        if row.is_legacy_inline()||!row.valid_ranges()||row.key!=previous.key{self.compatible=false;return Ok(None);}
        if same_locator(previous,row){return Ok(Some(Arc::clone(previous)));}
        {
            let mut ledger=crate::retained_memory::RetainedMemoryLedger::new();row.charge_retained(&mut ledger);
            let charge=ledger.bytes()+std::mem::size_of::<ObjectLocator>()+160;
            if self.bytes.saturating_add(charge)>ORDER_BYTES{self.compatible=false;self.updates.clear();self.bytes=0;return Ok(None);}
            self.bytes+=charge;self.updates.insert(ordinal,Arc::new(row.clone()));
        }Ok(None)
    }
    pub fn retained_bytes(&self)->usize{std::mem::size_of::<Self>()+self.source.root.retained_pin_bytes()+self.seen.capacity()+self.bytes}
    pub fn changed_count(&self)->usize{self.updates.len()}
}
/// Ordered current rows come only from the completed producer boundary. Exact
/// source matches retain an opaque source ordinal; all other rows stay dirty.
pub struct CompositionSequence {
    sources:Vec<CompositionRoster>,indexes:Vec<Arc<RosterKeyIndex>>,
    rows:Vec<Option<Arc<ObjectLocator>>>,origins:Vec<Option<(usize,usize)>>,
    metadata:usize,payload_bytes:usize,completed:usize,compatible:bool,
}
impl CompositionSequence {
    pub fn is_supported(&self)->bool{self.compatible}
    pub fn carried_count(&self,range:Range<usize>)->usize{self.origins.get(range).map_or(0,|rows|rows.iter().filter(|row|row.is_some()).count())}
    pub fn set(&mut self,ordinal:usize,row:&ObjectLocator)->io::Result<Option<Arc<ObjectLocator>>> {
        if !self.compatible{return Ok(None);}
        if ordinal>=MAX_OBJECTS||row.is_legacy_inline()||!row.valid_ranges(){self.compatible=false;return Ok(None);}
        if ordinal>=self.rows.len(){
            let count=ordinal+1;
            if self.metadata.saturating_add(self.payload_bytes).saturating_add(count*128)>ORDER_BYTES{self.compatible=false;return Ok(None);}
            self.rows.resize_with(count,||None);self.origins.resize(count,None);
        }
        if self.rows[ordinal].is_some(){return Err(invalid("composition sequence finalized ordinal twice"));}
        let source=self.indexes.iter().enumerate().find_map(|(source,index)|index.keys.get(row.key.as_str()).and_then(|slots|slots.iter().copied().find(|slot|same_locator(&self.sources[source].rows[*slot],row))).map(|slot|(source,slot)));
        let value=if let Some((source,slot))=source{Arc::clone(&self.sources[source].rows[slot])}else{
            let mut ledger=crate::retained_memory::RetainedMemoryLedger::new();row.charge_retained(&mut ledger);
            let charge=ledger.bytes()+std::mem::size_of::<ObjectLocator>()+32;
            if self.metadata.saturating_add(self.payload_bytes).saturating_add(charge).saturating_add(self.rows.capacity()*128)>ORDER_BYTES{self.compatible=false;return Ok(None);}
            self.payload_bytes+=charge;Arc::new(row.clone())
        };
        let carried=source.map(|_|value.clone());self.rows[ordinal]=Some(value);self.origins[ordinal]=source;self.completed+=1;Ok(carried)
    }
    pub fn retained_bytes(&self)->usize{std::mem::size_of::<Self>()+self.metadata+self.payload_bytes+self.rows.capacity()*std::mem::size_of::<Option<Arc<ObjectLocator>>>()+self.origins.capacity()*std::mem::size_of::<Option<(usize,usize)>>()}
}
fn same_locator(a:&ObjectLocator,b:&ObjectLocator)->bool{
    !a.is_legacy_inline()&&!b.is_legacy_inline()&&a.payload==b.payload&&a.key==b.key&&a.semantic_identity==b.semantic_identity&&a.recipe_identity==b.recipe_identity&&a.start==b.start&&a.end==b.end&&a.pages==b.pages&&a.read_marker==b.read_marker
}
/// The caller already owns these ordered keys from its authoritative graph.
/// They certify only structural order; no body/lookup proof is duplicated here.
pub struct OrderSplice<'a> {pub previous:&'a [&'a str],pub current:&'a [&'a str]}
/// Borrowed current producer inputs. Only changed objects need encoding;
/// locators already carry their authenticated immutable payload identity.
pub enum CompositionInput<'a>{Locator(&'a ObjectLocator),Object(&'a LinkedObject)}
impl CompositionInput<'_>{fn key(&self)->&str{match self{Self::Locator(row)=>&row.key,Self::Object(row)=>&row.key}}}
#[derive(Clone)]
pub struct CompositionDirectory {store:Store,nodes:dm_store::PackedRecords,pending:Arc<Mutex<Publication>>}
#[derive(Default)]
struct Publication {receipts:BTreeMap<Digest256,dm_store::OwnedPackedReceipt>,receipt_bytes:usize,objects:BTreeMap<Digest256,Vec<u8>>,dependencies:BTreeMap<Digest256,Vec<Key>>,stage:Option<dm_store::ProducerStage>,bytes:usize,holds:usize}
/// Keep intermediate newly minted nodes owned until the caller publishes its
/// complete ordered checkpoint. Failure drops only the hold, retaining stage
/// ownership for a later retry; it never makes unfinished payloads collectible.
pub struct CompositionPublication {directory:CompositionDirectory,released:bool}
impl CompositionPublication {
    pub fn finish(mut self)->io::Result<()>{self.release();self.directory.finish_stage()}
    fn release(&mut self){if !self.released{let mut pending=self.directory.pending.lock().unwrap_or_else(|error|error.into_inner());pending.holds=pending.holds.checked_sub(1).expect("composition publication hold mismatch");self.released=true;}}
}
impl Drop for CompositionPublication{fn drop(&mut self){self.release();}}
fn identity(bytes:&[u8])->Digest256{Digest256::new(Sha256::digest(bytes).into())}
fn node_name(sha:Digest256)->String{const HEX:&[u8;16]=b"0123456789abcdef";let mut name=String::with_capacity(64);for &byte in sha.as_bytes(){name.push(HEX[(byte>>4)as usize]as char);name.push(HEX[(byte&15)as usize]as char);}name}
fn order_identity(keys:&[&str])->io::Result<Digest256>{
    if keys.len()>MAX_OBJECTS{return Err(invalid("composition order count exceeds bound"));}
    let mut hash=Sha256::new();hash.update(b"ordered-composition-keys-v1");let mut bytes=0usize;let mut seen=BTreeSet::new();
    for &value in keys{bytes=bytes.checked_add(value.len()).ok_or_else(||invalid("composition key bytes overflow"))?;if bytes>ORDER_BYTES||value.is_empty()||!seen.insert(value){return Err(invalid("composition keys duplicate or exceed bound"));}hash.update((value.len() as u64).to_le_bytes());hash.update(value.as_bytes());}
    Ok(Digest256::new(hash.finalize().into()))
}
// A physical publication receipt, derived only from a complete authenticated
// tree read or this writer's complete ordered output. Never semantic authority.
fn roster_identity(rows:impl IntoIterator<Item=impl std::borrow::Borrow<ObjectLocator>>)->io::Result<Option<Digest256>>{
    struct HashSink<'a>{hash:&'a mut Sha256,total:&'a mut usize,row:usize,bounded:bool}
    impl Write for HashSink<'_>{
        fn write(&mut self,bytes:&[u8])->io::Result<usize>{
            let row=self.row.checked_add(bytes.len());let total=self.total.checked_add(bytes.len());
            if row.is_none_or(|bytes|bytes>PAGE_BYTES)||total.is_none_or(|bytes|bytes>ORDER_BYTES){self.bounded=true;return Err(invalid("composition roster hashing bound"));}
            self.row=row.unwrap();*self.total=total.unwrap();self.hash.update(bytes);Ok(bytes.len())
        }
        fn flush(&mut self)->io::Result<()>{Ok(())}
    }
    let mut hash=Sha256::new();hash.update(b"composition-complete-locator-roster-v2");let mut bytes=0usize;let mut count=0usize;
    for row in rows{let row=row.borrow();if row.is_legacy_inline(){return Ok(None);}
        if !row.valid_ranges(){return Err(invalid("composition roster locator invalid"));}
        count+=1;if count>MAX_OBJECTS{return Ok(None);}
        hash.update((count as u64).to_le_bytes());
        let mut sink=HashSink{hash:&mut hash,total:&mut bytes,row:0,bounded:false};
        if let Err(error)=rmp_serde::encode::write(&mut sink,row){if sink.bounded{return Ok(None);}return Err(io::Error::other(error));}
    }hash.update((count as u64).to_le_bytes());Ok(Some(Digest256::new(hash.finalize().into())))
}
fn join(summaries:impl IntoIterator<Item=PrefixSummary>)->io::Result<PrefixSummary>{
    let mut summaries=summaries.into_iter();let mut result=summaries.next().ok_or_else(||invalid("empty composition node"))?;if !result.valid(){return Err(invalid("composition summary invalid"));}
    for next in summaries{if !next.valid()||result.end!=next.start{return Err(invalid("composition prefix changed; rebase existing range recipes first"));}result.objects=result.objects.checked_add(next.objects).ok_or_else(||invalid("composition object count overflow"))?;result.end=next.end;}
    if result.objects>MAX_OBJECTS{return Err(invalid("composition object count exceeds bound"));}Ok(result)
}
impl CompositionDirectory {
    fn input_leaf(&self,inputs:&[CompositionInput<'_>])->io::Result<(NodeRef,Vec<ObjectLocator>)>{
        if inputs.is_empty()||inputs.len()>FANOUT{return Err(invalid("composition input leaf exceeds bound"));}
        let local=self.store.begin_producer_stage(None)?;let mut records=Vec::new();let mut bytes=0usize;let mut locators=Vec::with_capacity(inputs.len());let mut reused=Vec::new();
        for input in inputs{
            let object=match input{CompositionInput::Locator(row) if !row.is_legacy_inline()=>{if !row.valid_ranges(){return Err(invalid("composition locator invalid"));}reused.push(self.nodes.locator_key(&node_name(row.payload)));locators.push((*row).clone());continue;},CompositionInput::Locator(row)=>self.load_object(row)?,CompositionInput::Object(row)=>(*row).clone()};
            if !object.valid_ranges(){return Err(invalid("composition producer object invalid"));}
            let payload=encode(&Node::Object(object.clone()))?;let sha=identity(&payload);
            if bytes.saturating_add(payload.len()+256)>8*1024*1024&&!records.is_empty(){if self.nodes.write_many_owned(&records,&BTreeMap::new(),&local,None)?!=dm_store::Commit::Applied{return Err(invalid("composition payload publication conflict"));}records.clear();bytes=0;}
            bytes+=payload.len()+256;records.push((node_name(sha),payload));locators.push(ObjectLocator::from_object(&object,sha));
        }
        if !records.is_empty()&&self.nodes.write_many_owned(&records,&BTreeMap::new(),&local,None)?!=dm_store::Commit::Applied{return Err(invalid("composition payload publication conflict"));}
        reused.sort_unstable();reused.dedup();if !reused.is_empty(){let witnesses=self.store.witness_many(&reused,128*1024,None)?;if witnesses.iter().any(|w|w.value_digest.is_none())||local.retain_named(&witnesses,None)?!=dm_store::Commit::Applied{return Err(invalid("composition reused payload ownership changed"));}}
        let summary=join(locators.iter().map(ObjectLocator::summary))?;let payload=encode(&Node::AddressedLeaf(locators.clone()))?;let sha=identity(&payload);let key=self.nodes.locator_key(&node_name(sha));let edges=BTreeMap::from([(key.clone(),locators.iter().map(|row|self.nodes.locator_key(&node_name(row.payload))).collect())]);
        if self.nodes.write_many_owned(&[(node_name(sha),payload)],&edges,&local,None)?!=dm_store::Commit::Applied{return Err(invalid("composition leaf publication conflict"));}
        // The parent retains only this complete immutable leaf while the local
        // stage still owns every payload; eligibility cannot create a GC gap.
        let parent={let mut pending=self.pending.lock().map_err(|_|invalid("composition publication lock poisoned"))?;if pending.stage.is_none(){pending.stage=Some(self.store.begin_producer_stage(None)?);}pending.stage.as_ref().unwrap().clone()};
        let witnesses=self.store.witness_many(&[key],4096,None)?;if witnesses.iter().any(|w|w.value_digest.is_none())||parent.retain_named(&witnesses,None)?!=dm_store::Commit::Applied{return Err(invalid("composition leaf handoff changed"));}
        local.mark_complete_packed_members(None)?;drop(local);Ok((NodeRef{identity:sha,depth:0,summary},locators))
    }
    /// Complete a bounded producer window. The main stage owns its immutable
    /// leaf before this returns, so callers can immediately release full rows.
    pub fn complete_objects(&self,objects:&[&LinkedObject])->io::Result<Vec<ObjectLocator>>{let inputs:Vec<_>=objects.iter().map(|row|CompositionInput::Object(*row)).collect();self.input_leaf(&inputs).map(|(_,rows)|rows)}
    /// Compose an ordered current inventory with bounded local payload stages.
    /// The pinned previous tree remains the lifetime owner of reused locators.
    /// Green regions still hash their current compact roster; this is not a
    /// sparse changed-locator frontier or semantic dependency admission.
    pub fn compose(&self,previous:Option<&CompositionRoot>,inputs:&[CompositionInput<'_>])->io::Result<(CompositionRoot,Vec<ObjectLocator>)>{
        let keys:Vec<_>=inputs.iter().map(CompositionInput::key).collect();let order=order_identity(&keys)?;
        let old=previous.filter(|root|self.store.same_store(&root.source)&&root.len()==inputs.len()&&root.record.order==order);
        if let Some(root)=old.filter(|root|root.roster.is_some()){
            if inputs.iter().all(|input|matches!(input,CompositionInput::Locator(_))){
                let current=||inputs.iter().filter_map(|input|match input{CompositionInput::Locator(row)=>Some(*row),_=>None});
                if roster_identity(current())?==root.roster{return Ok((root.clone(),current().cloned().collect()));}
            }
        }
        fn walk(directory:&CompositionDirectory,node:&NodeRef,inputs:&[CompositionInput<'_>],rows:&mut Vec<ObjectLocator>)->io::Result<Vec<NodeRef>>{
            match directory.node(node)?{
                Node::Branch(children)=>{let mut next=Vec::new();let mut offset=0;for child in &children{let end=offset+child.summary.objects;next.extend(walk(directory,child,&inputs[offset..end],rows)?);offset=end;}if next==children{return Ok(vec![node.clone()]);}next.chunks(FANOUT).map(|children|directory.branch(children.to_vec())).collect()},
                Node::AddressedLeaf(old)=>{let same=inputs.len()==old.len()&&inputs.iter().zip(&old).all(|(input,old)|matches!(input,CompositionInput::Locator(row) if directory.same_payload(row,old)));if same{rows.extend(old);return Ok(vec![node.clone()]);}let mut nodes=Vec::new();for group in inputs.chunks(FANOUT){let(node,values)=directory.input_leaf(group)?;nodes.push(node);rows.extend(values);}Ok(nodes)},
                Node::Leaf(_)=>{let mut nodes=Vec::new();for group in inputs.chunks(FANOUT){let(node,values)=directory.input_leaf(group)?;nodes.push(node);rows.extend(values);}Ok(nodes)},
                Node::Object(_)=>Err(invalid("composition payload used as directory node")),
            }
        }
        let mut rows=Vec::with_capacity(inputs.len());let mut nodes=if let Some(node)=old.and_then(|root|root.record.node.as_ref()){walk(self,node,inputs,&mut rows)?}else{let mut nodes=Vec::new();for group in inputs.chunks(FANOUT){let(node,values)=self.input_leaf(group)?;nodes.push(node);rows.extend(values);}nodes};
        while nodes.len()>1{let mut next=Vec::new();for children in nodes.chunks(FANOUT){next.push(self.branch(children.to_vec())?);}nodes=next;}
        if let Some(root)=old{if nodes.first()==root.record.node.as_ref(){let mut root=root.clone();root.roster=roster_identity(&rows)?;return Ok((root,rows));}}
        let mut root=self.seal(nodes.pop(),order)?;root.roster=roster_identity(&rows)?;Ok((root,rows))
    }
    pub fn begin_sequence(&self,sources:&[CompositionRoster])->io::Result<Option<CompositionSequence>>{
        if sources.is_empty()||sources.len()>ORDER_BYTES/(std::mem::size_of::<CompositionRoster>()+std::mem::size_of::<Arc<RosterKeyIndex>>()){return Ok(None);}
        let mut indexes=Vec::with_capacity(sources.len());let mut metadata=sources.len()*(std::mem::size_of::<CompositionRoster>()+std::mem::size_of::<Arc<RosterKeyIndex>>());let mut count=0usize;
        for roster in sources {
            if !self.store.same_store(&roster.root.source){return Err(invalid("composition sequence source store mismatch"));}
            count=count.saturating_add(roster.rows.len());
            if count>MAX_OBJECTS{return Ok(None);}
            metadata=metadata.saturating_add(roster.root.retained_pin_bytes());
            let Some(index)=roster.source_key_index(ORDER_BYTES.saturating_sub(metadata))?else{return Ok(None);};
            if index.legacy{return Ok(None);}
            metadata=metadata.saturating_add(index.bytes);
            if metadata>ORDER_BYTES{return Ok(None);}indexes.push(index);
        }
        Ok(Some(CompositionSequence{sources:sources.to_vec(),indexes,rows:Vec::new(),origins:Vec::new(),metadata,payload_bytes:0,completed:0,compatible:true}))
    }
    // Full source subtrees retain their reference without loading a node. Only
    // partial range boundaries decode; leaf slices remain compact locators.
    fn slice_nodes(&self,node:&NodeRef,range:Range<usize>)->io::Result<Vec<NodeRef>>{
        if range.start>range.end||range.end>node.summary.objects{return Err(invalid("composition source slice extent"));}
        if range.is_empty(){return Ok(Vec::new());}if range.start==0&&range.end==node.summary.objects{return Ok(vec![node.clone()]);}
        match self.node(node)?{
            Node::AddressedLeaf(rows)=>rows[range].chunks(FANOUT).map(|rows|self.locator_leaf(rows.to_vec())).collect(),
            Node::Branch(children)=>{let mut nodes=Vec::new();let mut offset=0;for child in children{let end=offset+child.summary.objects;if range.start<end&&range.end>offset{nodes.extend(self.slice_nodes(&child,range.start.saturating_sub(offset)..range.end.min(end)-offset)?);}offset=end;}Ok(nodes)},
            _=>Err(invalid("composition source slice requires addressed directory")),
        }
    }
    // B-tree join: descend the taller boundary spine, merge equal-height child
    // lists, split at existing fanout. Height grows only after a full split.
    fn concat_nodes(&self,left:NodeRef,right:NodeRef)->io::Result<Vec<NodeRef>>{
        if left.summary.end!=right.summary.start{return Err(invalid("composition sequence physical prefix mismatch"));}
        if left.depth==0&&right.depth==0{return Ok(vec![left,right]);}
        let nodes=if left.depth==right.depth{
            let Node::Branch(mut a)=self.node(&left)?else{return Err(invalid("composition left branch missing"));};
            let Node::Branch(b)=self.node(&right)?else{return Err(invalid("composition right branch missing"));};a.extend(b);a
        }else if left.depth>right.depth{
            let Node::Branch(mut children)=self.node(&left)?else{return Err(invalid("composition taller left branch missing"));};
            let tail=children.pop().ok_or_else(||invalid("composition left branch empty"))?;children.extend(self.concat_nodes(tail,right)?);children
        }else{
            let Node::Branch(mut children)=self.node(&right)?else{return Err(invalid("composition taller right branch missing"));};
            let head=children.remove(0);let mut next=self.concat_nodes(left,head)?;next.extend(children);next
        };
        nodes.chunks(FANOUT).map(|children|self.branch(children.to_vec())).collect()
    }
    pub fn compose_sequence(&self,sequence:&CompositionSequence,range:Range<usize>,total:usize)->io::Result<Option<CompositionRoster>>{
        if !sequence.compatible||sequence.rows.len()!=total||range.start>range.end||range.end>total||sequence.completed!=total{return Ok(None);}
        for source in &sequence.sources{if !self.store.same_store(&source.root.source){return Err(invalid("composition sequence source store mismatch"));}}
        let rows:Vec<_>=sequence.rows[range.clone()].iter().map(|row|Arc::clone(row.as_ref().unwrap())).collect();
        let keys:Vec<_>=rows.iter().map(|row|row.key.as_str()).collect();let order=order_identity(&keys)?;
        let mut parts=Vec::new();let mut at=range.start;
        while at<range.end{
            if let Some((source,slot))=sequence.origins[at]{
                let mut end=at+1;while end<range.end&&sequence.origins[end]==Some((source,slot+end-at)){end+=1;}
                let root=&sequence.sources[source].root;let node=root.record.node.as_ref().ok_or_else(||invalid("composition carried source root empty"))?;
                parts.extend(self.slice_nodes(node,slot..slot+end-at)?);at=end;
            }else{
                let mut end=at+1;while end<range.end&&sequence.origins[end].is_none()&&end-at<FANOUT{end+=1;}
                parts.push(self.locator_leaf(sequence.rows[at..end].iter().map(|row|row.as_ref().unwrap().as_ref().clone()).collect())?);at=end;
            }
        }
        let mut node=None;for part in parts{node=Some(match node{None=>part,Some(left)=>{let mut joined=self.concat_nodes(left,part)?;if joined.len()==1{joined.pop().unwrap()}else{self.branch(joined)?}}});}
        let root=self.seal(node,order)?;Ok(Some(CompositionRoster::new(root,rows)))
    }
    /// Only changed boundaries load: untouched source rows were checked at
    /// their actual finalization producer, and the complete source remains pinned.
    pub fn compose_edits(&self,edits:&RosterEdits)->io::Result<Option<CompositionRoster>>{
        if !self.store.same_store(&edits.source.root.source){return Err(invalid("composition edit source store mismatch"));}
        if !edits.compatible||edits.completed!=edits.source.rows.len(){return Ok(None);}
        if edits.updates.is_empty(){return Ok(Some(edits.source.clone()));}
        let updates:Vec<_>=edits.updates.iter().map(|(ordinal,row)|(*ordinal,row.as_ref())).collect();
        let root=self.replace_many(&edits.source.root,&updates)?;
        let mut rows=edits.source.rows.to_vec();for(ordinal,row)in &edits.updates{rows[*ordinal]=Arc::clone(row);}
        Ok(Some(CompositionRoster::new(root,rows)))
    }
    /// Writer handoff for its exact composed rows; no independently supplied
    /// source inventory is admitted through this interface.
    pub fn compose_roster(&self,previous:Option<&CompositionRoot>,inputs:&[CompositionInput<'_>])->io::Result<CompositionRoster>{
        let(root,rows)=self.compose(previous,inputs)?;Ok(CompositionRoster::new(root,rows.into_iter().map(Arc::new).collect()))
    }
    pub fn begin_publication(&self)->io::Result<CompositionPublication>{let mut pending=self.pending.lock().map_err(|_|invalid("composition publication lock poisoned"))?;pending.holds=pending.holds.checked_add(1).ok_or_else(||invalid("composition publication hold overflow"))?;Ok(CompositionPublication{directory:self.clone(),released:false})}
    pub fn new(store:Store)->Self{Self{nodes:dm_store::PackedRecords::new(store.clone(),NODE_NAMESPACE).expect("constant composition namespace"),store,pending:Arc::new(Mutex::new(Publication::default()))}}
    /// The producer checkpoint owns this named root and its recorded node DAG.
    pub fn root_locator(&self,root:&CompositionRoot)->Key{root.pin.root().clone()}
    fn pin_root(&self,sha:Digest256)->io::Result<dm_store::RootPin>{
        let key=self.nodes.locator_key(&node_name(sha));let batch=self.store.read_many_bounded(&[key],4096,4096,None)?;
        let witness=batch.witnesses.first().ok_or_else(||invalid("composition root witness missing"))?;
        let pin=self.store.pin_named_root(witness,None)?;
        // Pin first, then verify the addressed value again: a concurrent root
        // retirement or locator replacement cannot release its old children
        // between authenticated restoration and this reader's lifetime.
        let _:RootRecord=self.read(sha)?;Ok(pin)
    }
    pub fn resident_bytes(&self)->usize{let pending=self.pending.lock().unwrap_or_else(|error|error.into_inner());pending.bytes+pending.receipt_bytes+pending.stage.as_ref().map_or(0,dm_store::ProducerStage::retained_bytes)}
    fn remember_receipt(pending:&mut Publication,sha:Digest256,receipt:dm_store::OwnedPackedReceipt){
        let charge=receipt.retained_bytes()+128;
        if pending.bytes.saturating_add(pending.receipt_bytes).saturating_add(charge)>8*1024*1024||pending.receipts.len()>=8192{pending.receipts.clear();pending.receipt_bytes=0;}
        if let Some(old)=pending.receipts.remove(&sha){pending.receipt_bytes=pending.receipt_bytes.saturating_sub(old.retained_bytes()+128);}
        if pending.bytes.saturating_add(pending.receipt_bytes).saturating_add(charge)<=8*1024*1024{pending.receipt_bytes+=charge;pending.receipts.insert(sha,receipt);}
    }
    fn admit_children(&self,children:&[Digest256])->io::Result<BTreeSet<Digest256>>{
        let pending=self.pending.lock().map_err(|_|invalid("composition publication lock poisoned"))?;
        let mut admitted=children.iter().filter(|sha|pending.objects.contains_key(*sha)).copied().collect::<BTreeSet<_>>();
        let Some(stage)=pending.stage.as_ref()else{return Ok(admitted)};
        let candidates=children.iter().filter_map(|sha|pending.receipts.get(sha).map(|receipt|(*sha,receipt))).collect::<Vec<_>>();
        if candidates.is_empty(){return Ok(admitted);}
        let receipts=candidates.iter().map(|(_,receipt)|*receipt).collect::<Vec<_>>();
        let accepted=self.nodes.admit_owned_receipts(&receipts,stage,None)?;
        if accepted.len()!=candidates.len(){return Err(invalid("composition receipt admission extent"));}
        for((sha,receipt),accepted)in candidates.into_iter().zip(accepted){if accepted&&receipt.payload_digest()==*sha.as_bytes(){admitted.insert(sha);}}
        Ok(admitted)
    }
    fn flush(&self,pending:&mut Publication)->io::Result<()>{
        if pending.objects.is_empty(){return Ok(());}
        let objects:Vec<_>=pending.objects.iter().map(|(sha,bytes)|(node_name(*sha),bytes.clone())).collect();
        let dependencies=pending.dependencies.iter().map(|(sha,children)|(self.nodes.locator_key(&node_name(*sha)),children.clone())).collect();
        if pending.stage.is_none(){pending.stage=Some(self.store.begin_producer_stage(None)?);}
        if !matches!(self.nodes.write_many_owned(&objects,&dependencies,pending.stage.as_ref().unwrap(),None)?,dm_store::Commit::Applied){return Err(invalid("composition publication conflict"));}
        let names=objects.iter().map(|(name,_)|name.clone()).collect::<Vec<_>>();
        let read=self.nodes.read_many_owned_receipts(&names,PAGE_BYTES,8*1024*1024,pending.stage.as_ref().unwrap(),None)?;
        if read.len()!=objects.len(){return Err(invalid("composition writer receipt extent"));}
        pending.objects.clear();pending.dependencies.clear();pending.bytes=0;
        for((_,expected),value)in objects.into_iter().zip(read){let Some((bytes,receipt))=value else{return Err(invalid("composition writer receipt missing"));};let sha=identity(&expected);if identity(&bytes)!=sha||receipt.payload_digest()!=*sha.as_bytes(){return Err(invalid("composition writer receipt identity mismatch"));}Self::remember_receipt(pending,sha,receipt);}
        Ok(())
    }
    fn finish_stage(&self)->io::Result<()>{
        let stage={let mut pending=self.pending.lock().map_err(|_|invalid("composition publication lock poisoned"))?;if pending.holds!=0{return Ok(());}pending.receipts.clear();pending.receipt_bytes=0;pending.stage.take()};
        let Some(stage)=stage else{return Ok(());};
        stage.mark_complete_packed_members(None)?;
        // Complete root pins/checkpoints now own the graph. Releasing this
        // producer stage makes only unreachable intermediate nodes collectible.
        drop(stage);Ok(())
    }
    fn publish(&self,bytes:&[u8],children:&[Digest256])->io::Result<Digest256>{
        if bytes.len()>PAGE_BYTES||children.len()>FANOUT{return Err(invalid("composition publication exceeds bound"));}
        self.retain_children(children)?;
        let admitted=self.admit_children(children)?;let mut migration_bytes=0usize;for child in children{if !admitted.contains(child){self.ensure_node(*child,0,&mut migration_bytes)?;}}
        self.stage(bytes,children)
    }
    fn retain_children(&self,children:&[Digest256])->io::Result<()>{
        let (keys,stage)={let mut pending=self.pending.lock().map_err(|_|invalid("composition publication lock poisoned"))?;
            let keys=children.iter().filter(|sha|!pending.objects.contains_key(*sha)).map(|sha|self.nodes.locator_key(&node_name(*sha))).filter(|key|pending.stage.as_ref().is_none_or(|stage|!stage.owns(key))).collect::<Vec<_>>();
            if keys.is_empty(){return Ok(());}
            if pending.stage.is_none(){pending.stage=Some(self.store.begin_producer_stage(None)?);}(keys,pending.stage.as_ref().unwrap().clone())};
        let batch=self.store.read_many_bounded(&keys,4096,128*1024,None)?;
        let witnesses=batch.witnesses.into_iter().zip(batch.values).filter_map(|(witness,value)|value.map(|_|witness)).collect::<Vec<_>>();
        if !witnesses.is_empty()&&!matches!(stage.retain_named(&witnesses,None)?,dm_store::Commit::Applied){return Err(invalid("composition child ownership changed"));}Ok(())
    }
    /// One-time upgrade of legacy raw nodes. New nodes always record their exact
    /// child edges. Legacy batch roots remain protected; no ownership is guessed.
    fn ensure_node(&self,sha:Digest256,depth:u8,migration_bytes:&mut usize)->io::Result<()>{
        if depth>MAX_DEPTH{return Err(invalid("composition migration depth exceeds bound"));}
        if self.pending.lock().map_err(|_|invalid("composition publication lock poisoned"))?.objects.contains_key(&sha){return Ok(());}
        let key=node_name(sha);
        let stage={let mut pending=self.pending.lock().map_err(|_|invalid("composition publication lock poisoned"))?;if pending.stage.is_none(){pending.stage=Some(self.store.begin_producer_stage(None)?);}pending.stage.as_ref().unwrap().clone()};
        if let Some((bytes,receipt))=self.nodes.read_many_owned_receipts(&[key],PAGE_BYTES,PAGE_BYTES,&stage,None)?.pop().flatten(){if identity(&bytes)!=sha||receipt.payload_digest()!=*sha.as_bytes(){return Err(invalid("composition named node identity mismatch"));}let mut pending=self.pending.lock().map_err(|_|invalid("composition publication lock poisoned"))?;Self::remember_receipt(&mut pending,sha,receipt);return Ok(());}
        let value=self.store.read_objects(&[sha],PAGE_BYTES,PAGE_BYTES+32,None)?.pop().flatten().ok_or_else(||invalid("composition legacy child missing"))?;
        *migration_bytes=migration_bytes.saturating_add(value.bytes().len()+256);if *migration_bytes>64*1024*1024{return Err(io::Error::new(io::ErrorKind::InvalidInput,"composition legacy migration exceeds64MiB"));}
        let node:Node=rmp_serde::from_slice(value.bytes()).map_err(io::Error::other)?;
        let children=match node{Node::Leaf(_)|Node::Object(_)=>Vec::new(),Node::Branch(children)=>children.into_iter().map(|child|child.identity).collect::<Vec<_>>(),Node::AddressedLeaf(objects)=>objects.into_iter().map(|object|object.payload).collect()};
        self.retain_children(&children)?;
        for child in &children{self.ensure_node(*child,depth+1,migration_bytes)?;}
        self.stage(value.bytes(),&children)?;Ok(())
    }
    fn stage(&self,bytes:&[u8],children:&[Digest256])->io::Result<Digest256>{
        if bytes.len()>PAGE_BYTES||children.len()>FANOUT{return Err(invalid("composition publication exceeds bound"));}
        let sha=identity(bytes);let mut pending=self.pending.lock().map_err(|_|invalid("composition publication lock poisoned"))?;
        let charge=bytes.len()+256+children.len()*256;
        if pending.bytes.saturating_add(charge)>8*1024*1024||pending.objects.len()>=256{self.flush(&mut pending)?;}
        if pending.bytes.saturating_add(pending.receipt_bytes).saturating_add(charge)>8*1024*1024{pending.receipts.clear();pending.receipt_bytes=0;}
        if let Some(previous)=pending.objects.get(&sha){if previous!=bytes{return Err(invalid("composition content identity collision"));}}
        else{pending.objects.insert(sha,bytes.to_vec());pending.dependencies.insert(sha,children.iter().map(|child|self.nodes.locator_key(&node_name(*child))).collect());pending.bytes+=charge;}
        Ok(sha)
    }
    fn read<T:serde::de::DeserializeOwned>(&self,sha:Digest256)->io::Result<T>{
        {let pending=self.pending.lock().map_err(|_|invalid("composition publication lock poisoned"))?;if let Some(bytes)=pending.objects.get(&sha){return rmp_serde::from_slice(bytes).map_err(io::Error::other);}}
        if let Some(bytes)=self.nodes.read_many(&[node_name(sha)],PAGE_BYTES,PAGE_BYTES,None)?.pop().flatten(){if identity(&bytes)!=sha{return Err(invalid("composition named node identity mismatch"));}return rmp_serde::from_slice(&bytes).map_err(io::Error::other);}
        let value=self.store.read_objects(&[sha],PAGE_BYTES,PAGE_BYTES+32,None)?.pop().flatten().ok_or_else(||invalid("composition immutable node missing"))?;rmp_serde::from_slice(value.bytes()).map_err(io::Error::other)
    }
    fn leaf(&self,objects:Vec<LinkedObject>)->io::Result<NodeRef>{
        if objects.is_empty()||objects.len()>FANOUT||objects.iter().any(|object|!object.valid_ranges()){return Err(invalid("composition leaf invalid"));}
        let locators=objects.iter().map(|object|self.store_object(object)).collect::<io::Result<Vec<_>>>()?;
        self.locator_leaf(locators)
    }
    /// Mint once from an actual producer object; publication can subsequently
    /// compose this immutable receipt without serializing its witness again.
    pub fn store_object(&self,object:&LinkedObject)->io::Result<ObjectLocator>{
        if !object.valid_ranges(){return Err(invalid("composition object invalid"));}
        let bytes=encode(&Node::Object(object.clone()))?;let payload=self.publish(&bytes,&[])?;Ok(ObjectLocator::from_object(object,payload))
    }
    fn locator_leaf(&self,locators:Vec<ObjectLocator>)->io::Result<NodeRef>{
        if locators.is_empty()||locators.len()>FANOUT||locators.iter().any(|row|!row.valid_ranges()||row.legacy.is_some()){return Err(invalid("composition locator leaf invalid"));}
        let summary=join(locators.iter().map(ObjectLocator::summary))?;let children:Vec<_>=locators.iter().map(|row|row.payload).collect();
        let bytes=encode(&Node::AddressedLeaf(locators))?;Ok(NodeRef{identity:self.publish(&bytes,&children)?,depth:0,summary})
    }
    fn branch(&self,children:Vec<NodeRef>)->io::Result<NodeRef>{
        if children.is_empty()||children.len()>FANOUT||children.iter().any(|child|child.depth!=children[0].depth){return Err(invalid("composition child shape invalid"));}
        let depth=children[0].depth.checked_add(1).ok_or_else(||invalid("composition depth overflow"))?;if depth>MAX_DEPTH{return Err(invalid("composition depth exceeds bound"));}
        let summary=join(children.iter().map(|child|child.summary.clone()))?;let dependencies:Vec<_>=children.iter().map(|child|child.identity).collect();
        let bytes=encode(&Node::Branch(children))?;Ok(NodeRef{identity:self.publish(&bytes,&dependencies)?,depth,summary})
    }
    fn node(&self,reference:&NodeRef)->io::Result<Node>{
        if reference.depth>MAX_DEPTH||!reference.summary.valid(){return Err(invalid("composition reference invalid"));}
        let node:Node=self.read(reference.identity)?;
        let actual=match &node{
            Node::Leaf(objects)=>{if reference.depth!=0||objects.is_empty()||objects.len()>LEAF||objects.iter().any(|object|!object.valid_ranges()){return Err(invalid("composition leaf shape invalid"));}join(objects.iter().map(|object|PrefixSummary{objects:1,start:object.witness.start.clone(),end:object.end.clone()}))?},
            Node::AddressedLeaf(objects)=>{if reference.depth!=0||objects.is_empty()||objects.len()>FANOUT||objects.iter().any(|object|!object.valid_ranges()){return Err(invalid("composition addressed leaf shape invalid"));}join(objects.iter().map(ObjectLocator::summary))?},
            Node::Object(_)=>return Err(invalid("composition payload used as directory node")),
            Node::Branch(children)=>{if reference.depth==0||children.is_empty()||children.len()>FANOUT||children.iter().any(|child|child.depth.checked_add(1)!=Some(reference.depth)){return Err(invalid("composition branch shape invalid"));}join(children.iter().map(|child|child.summary.clone()))?},
        };
        if actual!=reference.summary{return Err(invalid("composition node summary mismatch"));}Ok(node)
    }
    fn seal(&self,node:Option<NodeRef>,order:Digest256)->io::Result<CompositionRoot>{
        let record=RootRecord{version:2,node,order};let children:Vec<_>=record.node.iter().map(|node|node.identity).collect();let bytes=encode(&record)?;
        let identity=self.publish(&bytes,&children)?;let mut pending=self.pending.lock().map_err(|_|invalid("composition publication lock poisoned"))?;self.flush(&mut pending)?;drop(pending);
        let root=CompositionRoot{pin:self.pin_root(identity)?,identity,record,source:self.store.clone(),roster:None};self.finish_stage()?;Ok(root)
    }
    pub fn restore(&self,sha:Digest256)->io::Result<CompositionRoot>{
        let record:RootRecord=self.read(sha)?;if !matches!(record.version,1|2){return Err(invalid("composition root version unsupported"));}if let Some(node)=&record.node{self.node(node)?;}
        let bytes=encode(&record)?;let children:Vec<_>=record.node.iter().map(|node|node.identity).collect();if self.publish(&bytes,&children)?!=sha{return Err(invalid("composition restored root identity mismatch"));}let mut pending=self.pending.lock().map_err(|_|invalid("composition publication lock poisoned"))?;self.flush(&mut pending)?;drop(pending);let root=CompositionRoot{pin:self.pin_root(sha)?,identity:sha,record,source:self.store.clone(),roster:None};self.finish_stage()?;Ok(root)
    }
    pub fn build(&self,directory:&OrderedDirectory)->io::Result<CompositionRoot>{
        if directory.objects.len()>MAX_OBJECTS||!directory.validate(){return Err(invalid("composition ordered directory invalid"));}
        let keys:Vec<_>=directory.objects.iter().map(|object|object.key.as_str()).collect();let order=order_identity(&keys)?;
        let mut nodes=Vec::new();for objects in directory.objects.chunks(FANOUT){nodes.push(self.leaf(objects.to_vec())?);}
        while nodes.len()>1{let mut next=Vec::with_capacity(nodes.len().div_ceil(FANOUT));for children in nodes.chunks(FANOUT){next.push(self.branch(children.to_vec())?);}nodes=next;}
        self.seal(nodes.pop(),order)
    }
    pub fn build_locators(&self,objects:&[ObjectLocator])->io::Result<CompositionRoot>{
        let keys:Vec<_>=objects.iter().map(|object|object.key.as_str()).collect();let order=order_identity(&keys)?;
        let mut nodes=Vec::new();for rows in objects.chunks(FANOUT){nodes.push(self.locator_leaf(rows.to_vec())?);}
        while nodes.len()>1{let mut next=Vec::with_capacity(nodes.len().div_ceil(FANOUT));for children in nodes.chunks(FANOUT){next.push(self.branch(children.to_vec())?);}nodes=next;}self.seal(nodes.pop(),order)
    }
    pub fn object_at(&self,root:&CompositionRoot,mut ordinal:usize)->io::Result<LinkedObject>{
        if ordinal>=root.len(){return Err(invalid("composition ordinal out of bounds"));}let mut reference=root.record.node.clone().ok_or_else(||invalid("composition root empty"))?;
        loop{match self.node(&reference)?{Node::Leaf(objects)=>return objects.get(ordinal).cloned().ok_or_else(||invalid("composition leaf ordinal missing")),Node::AddressedLeaf(objects)=>return self.load_object(objects.get(ordinal).ok_or_else(||invalid("composition leaf ordinal missing"))?),Node::Object(_)=>return Err(invalid("composition payload used as directory node")),Node::Branch(children)=>{let mut found=None;for child in children{if ordinal<child.summary.objects{found=Some(child);break;}ordinal-=child.summary.objects;}reference=found.ok_or_else(||invalid("composition child ordinal missing"))?;}}}
    }
    pub fn load_object(&self,locator:&ObjectLocator)->io::Result<LinkedObject>{
        if let Some(object)=&locator.legacy{return Ok((**object).clone());}
        let Node::Object(object)=self.read(locator.payload)?else{return Err(invalid("composition witness payload shape invalid"));};
        let actual=ObjectLocator::from_object(&object,locator.payload);
        if !object.valid_ranges()||actual.key!=locator.key||actual.semantic_identity!=locator.semantic_identity||actual.recipe_identity!=locator.recipe_identity||actual.start!=locator.start||actual.end!=locator.end||actual.pages!=locator.pages||actual.read_marker!=locator.read_marker{return Err(invalid("composition witness differs from authenticated roster"));}Ok(object)
    }
    pub fn matches_object(&self,locator:&ObjectLocator,object:&LinkedObject)->io::Result<bool>{
        if let Some(old)=&locator.legacy{return Ok(old.as_ref()==object);}
        Ok(identity(&encode(&Node::Object(object.clone()))?)==locator.payload)
    }
    /// Compact roster reads retain no operand/witness arrays for new roots.
    /// Legacy leaves retain their original authenticated full rows explicitly.
    pub fn visit_locators(&self,root:&CompositionRoot,range:Range<usize>,mut visit:impl FnMut(usize,&[ObjectLocator])->io::Result<()>)->io::Result<()>{
        if range.start>range.end||range.end>root.len(){return Err(invalid("composition visit range invalid"));}
        fn walk(directory:&CompositionDirectory,node:&NodeRef,base:usize,range:&Range<usize>,visit:&mut impl FnMut(usize,&[ObjectLocator])->io::Result<()>)->io::Result<()>{
            if range.end<=base||range.start>=base+node.summary.objects{return Ok(());}
            match directory.node(node)?{
                Node::Leaf(objects)=>{let mut rows=Vec::with_capacity(objects.len());for object in objects{let mut row=ObjectLocator::from_object(&object,identity(b"legacy-inline-object"));row.legacy=Some(Arc::new(object));rows.push(row);}let start=range.start.saturating_sub(base).min(rows.len());let end=range.end.saturating_sub(base).min(rows.len());visit(base+start,&rows[start..end])},
                Node::AddressedLeaf(rows)=>{let start=range.start.saturating_sub(base).min(rows.len());let end=range.end.saturating_sub(base).min(rows.len());visit(base+start,&rows[start..end])},
                Node::Branch(children)=>{let mut offset=base;for child in children{walk(directory,&child,offset,range,visit)?;offset+=child.summary.objects;}Ok(())},
                Node::Object(_)=>Err(invalid("composition payload used as directory node")),
            }
        }
        if let Some(node)=&root.record.node{walk(self,node,0,&range,&mut visit)?;}Ok(())
    }
    /// Obtain the compact immutable producer roster under its exact root pin.
    /// The returned root can later carry a completely equal ordered region
    /// without loading old branches/leaves again. Full witness demand is separate.
    pub fn read_roster(&self,root:&CompositionRoot)->io::Result<(CompositionRoot,Vec<ObjectLocator>)>{
        if !self.store.same_store(&root.source){return Err(invalid("composition roster source store mismatch"));}
        let mut rows=Vec::with_capacity(root.len());self.visit_locators(root,0..root.len(),|_,values|{rows.extend_from_slice(values);Ok(())})?;
        if rows.len()!=root.len()||order_identity(&rows.iter().map(|row|row.key.as_str()).collect::<Vec<_>>())?!=root.record.order{return Err(invalid("composition complete roster order mismatch"));}
        let mut rooted=root.clone();rooted.roster=roster_identity(&rows)?;Ok((rooted,rows))
    }
    pub fn read_source_roster(&self,root:&CompositionRoot)->io::Result<CompositionRoster>{
        let(root,rows)=self.read_roster(root)?;Ok(CompositionRoster::new(root,rows.into_iter().map(Arc::new).collect()))
    }
    pub fn reusable_at(&self,root:&CompositionRoot,ordinal:usize,current:&ObjectWitness)->io::Result<Option<LinkedObject>>{let object=self.object_at(root,ordinal)?;Ok(object.reusable(current).then_some(object))}
    /// Stream bounded leaf slices. The callback must not retain an unbounded
    /// inventory; the directory itself retains no decoded page cache.
    pub fn visit_range(&self,root:&CompositionRoot,range:Range<usize>,mut visit:impl FnMut(usize,&[LinkedObject])->io::Result<()>)->io::Result<()>{
        if range.start>range.end||range.end>root.len(){return Err(invalid("composition visit range invalid"));}
        if range.is_empty(){return Ok(());}
        fn walk(directory:&CompositionDirectory,node:&NodeRef,base:usize,range:&Range<usize>,visit:&mut impl FnMut(usize,&[LinkedObject])->io::Result<()>)->io::Result<()>{
            if range.end<=base||range.start>=base+node.summary.objects{return Ok(());}
            match directory.node(node)?{
                Node::Leaf(objects)=>{let start=range.start.saturating_sub(base).min(objects.len());let end=range.end.saturating_sub(base).min(objects.len());visit(base+start,&objects[start..end])},
                Node::AddressedLeaf(locators)=>{let start=range.start.saturating_sub(base).min(locators.len());let end=range.end.saturating_sub(base).min(locators.len());for (offset,locator) in locators[start..end].iter().enumerate(){let object=directory.load_object(locator)?;visit(base+start+offset,std::slice::from_ref(&object))?;}Ok(())},
                Node::Object(_)=>Err(invalid("composition payload used as directory node")),
                Node::Branch(children)=>{let mut offset=base;for child in children{walk(directory,&child,offset,range,visit)?;offset+=child.summary.objects;}Ok(())},
            }
        }
        if let Some(node)=&root.record.node{walk(self,node,0,&range,&mut visit)?;}Ok(())
    }
    fn rewrite(&self,reference:&NodeRef,range:Range<usize>,replacement:&mut Option<&[ObjectLocator]>)->io::Result<Vec<NodeRef>>{
        if range.start==0&&range.end==reference.summary.objects&&replacement.is_none(){return Ok(Vec::new());}
        match self.node(reference)?{
            Node::Leaf(objects)=>self.rewrite_leaf(objects.iter().map(|object|self.store_object(object)).collect::<io::Result<Vec<_>>>()?,range,replacement),
            Node::AddressedLeaf(locators)=>self.rewrite_leaf(locators,range,replacement),
            Node::Object(_)=>Err(invalid("composition payload used as directory node")),
            Node::Branch(children)=>{let mut next=Vec::with_capacity(FANOUT+2);let mut offset=0usize;for child in children{let end=offset+child.summary.objects;let removes=range.start<end&&range.end>offset;let inserts=replacement.is_some()&&range.start>=offset&&range.start<=end;if removes||inserts{next.extend(self.rewrite(&child,range.start.saturating_sub(offset).min(child.summary.objects)..range.end.saturating_sub(offset).min(child.summary.objects),replacement)?);}else{next.push(child);}offset=end;}next.chunks(FANOUT).map(|children|self.branch(children.to_vec())).collect()},
        }
    }
    fn rewrite_leaf(&self,objects:Vec<ObjectLocator>,range:Range<usize>,replacement:&mut Option<&[ObjectLocator]>)->io::Result<Vec<NodeRef>>{let mut values=Vec::with_capacity(LEAF*3);values.extend_from_slice(&objects[..range.start]);if let Some(additions)=replacement.take(){values.extend_from_slice(additions);}values.extend_from_slice(&objects[range.end..]);values.chunks(FANOUT).map(|objects|self.locator_leaf(objects.to_vec())).collect()}
    fn splice_checked(&self,root:&CompositionRoot,range:Range<usize>,replacement:&[LinkedObject],order:Digest256)->io::Result<CompositionRoot>{
        let locators=replacement.iter().map(|object|self.store_object(object)).collect::<io::Result<Vec<_>>>()?;
        self.splice_locators_checked(root,range,&locators,order)
    }
    fn splice_locators_checked(&self,root:&CompositionRoot,range:Range<usize>,replacement:&[ObjectLocator],order:Digest256)->io::Result<CompositionRoot>{
        if range.start>range.end||range.end>root.len()||replacement.len()>LEAF||root.len()-range.len()+replacement.len()>MAX_OBJECTS{return Err(invalid("composition splice exceeds bound"));}
        let mut additions=Some(replacement);let mut nodes=if let Some(node)=&root.record.node{self.rewrite(node,range,&mut additions)?}else{additions.take();replacement.chunks(FANOUT).map(|objects|self.locator_leaf(objects.to_vec())).collect::<io::Result<Vec<_>>>()?};
        if additions.is_some(){return Err(invalid("composition replacement not consumed"));}
        while nodes.len()>1{let mut next=Vec::new();for children in nodes.chunks(FANOUT){next.push(self.branch(children.to_vec())?);}nodes=next;}
        let mut node=nodes.pop();while let Some(reference)=&node{if reference.depth==0{break;}match self.node(reference)?{Node::Branch(children) if children.len()==1=>node=children.into_iter().next(),_=>break,}}
        self.seal(node,order)
    }
    /// Same ordered identities: only boundary paths and replacement pages load.
    pub fn replace(&self,root:&CompositionRoot,range:Range<usize>,replacement:&[LinkedObject])->io::Result<CompositionRoot>{
        if range.start>range.end||range.end>root.len()||range.len()!=replacement.len()||replacement.len()>LEAF{return Err(invalid("composition replacement shape invalid"));}
        if replacement.is_empty(){return Ok(root.clone());}
        self.visit_locators(root,range.clone(),|base,locators|{for (offset,locator) in locators.iter().enumerate(){if locator.key!=replacement[base-range.start+offset].key{return Err(invalid("composition replacement changes ordered identity"));}}Ok(())})?;
        self.splice_checked(root,range,replacement,root.record.order)
    }
    pub fn replace_locators(&self,root:&CompositionRoot,range:Range<usize>,replacement:&[ObjectLocator])->io::Result<CompositionRoot>{
        if range.start>range.end||range.end>root.len()||range.len()!=replacement.len()||replacement.len()>LEAF{return Err(invalid("composition replacement shape invalid"));}
        if replacement.is_empty(){return Ok(root.clone());}
        self.visit_locators(root,range.clone(),|base,locators|{for (offset,locator) in locators.iter().enumerate(){if locator.key!=replacement[base-range.start+offset].key{return Err(invalid("composition replacement changes ordered identity"));}}Ok(())})?;
        self.splice_locators_checked(root,range,replacement,root.record.order)
    }
    pub fn same_payload(&self,left:&ObjectLocator,right:&ObjectLocator)->bool{!left.is_legacy_inline()&&!right.is_legacy_inline()&&left.payload==right.payload}
    /// Visit each changed boundary node once; intermediate roots are never
    /// published per object. Empty child partitions retain their exact node.
    pub fn replace_many(&self,root:&CompositionRoot,updates:&[(usize,&ObjectLocator)])->io::Result<CompositionRoot>{
        if updates.is_empty(){return Ok(root.clone());}
        if updates.len()>MAX_OBJECTS||updates.last().is_some_and(|(index,_)|*index>=root.len())||!updates.windows(2).all(|rows|rows[0].0<rows[1].0){return Err(invalid("composition update order invalid"));}
        fn walk(directory:&CompositionDirectory,reference:&NodeRef,base:usize,updates:&[(usize,&ObjectLocator)])->io::Result<Vec<NodeRef>>{
            if updates.is_empty(){return Ok(vec![reference.clone()]);}
            match directory.node(reference)?{
                Node::Branch(children)=>{let mut next=Vec::new();let mut offset=base;let mut start=0;for child in children{let end=offset+child.summary.objects;let count=updates[start..].partition_point(|(ordinal,_)|*ordinal<end);next.extend(walk(directory,&child,offset,&updates[start..start+count])?);start+=count;offset=end;}if start!=updates.len(){return Err(invalid("composition update extent invalid"));}next.chunks(FANOUT).map(|rows|directory.branch(rows.to_vec())).collect()},
                node=>{let mut rows=match node{Node::AddressedLeaf(rows)=>rows,Node::Leaf(objects)=>objects.iter().map(|object|directory.store_object(object)).collect::<io::Result<Vec<_>>>()?,_=>return Err(invalid("composition payload used as directory node"))};for (ordinal,value) in updates{let index=ordinal.checked_sub(base).filter(|index|*index<rows.len()).ok_or_else(||invalid("composition update leaf extent invalid"))?;if rows[index].key!=value.key{return Err(invalid("composition update changes ordered identity"));}rows[index]=(*value).clone();}rows.chunks(FANOUT).map(|rows|directory.locator_leaf(rows.to_vec())).collect()},
            }
        }
        let reference=root.record.node.as_ref().ok_or_else(||invalid("composition update root empty"))?;let mut nodes=walk(self,reference,0,updates)?;
        while nodes.len()>1{let mut next=Vec::new();for children in nodes.chunks(FANOUT){next.push(self.branch(children.to_vec())?);}nodes=next;}self.seal(nodes.pop(),root.record.order)
    }
    /// Structural edits reuse the caller's exact previous/current order lists.
    /// Unchanged nodes are retained; shifted physical prefixes must be supplied
    /// already rebased by existing typed recipes, never silently reassigned.
    pub fn splice(&self,root:&CompositionRoot,range:Range<usize>,replacement:&[LinkedObject],order:OrderSplice<'_>)->io::Result<CompositionRoot>{
        if range.start>range.end||range.end>root.len()||order.previous.len()!=root.len()||order_identity(order.previous)?!=root.record.order||replacement.len()>LEAF{return Err(invalid("composition previous order witness invalid"));}
        let expected=root.len()-range.len()+replacement.len();if order.current.len()!=expected||order.current[..range.start]!=order.previous[..range.start]||order.current[range.start+replacement.len()..]!=order.previous[range.end..]||!replacement.iter().map(|object|object.key.as_str()).eq(order.current[range.start..range.start+replacement.len()].iter().copied()){return Err(invalid("composition splice order differs outside replacement"));}
        let current=order_identity(order.current)?;self.splice_checked(root,range,replacement,current)
    }
}
