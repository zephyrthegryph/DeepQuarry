//! Addressed immutable invocation outputs. Ordinals retain authored source order;
//! callers restore projected headers in bounded windows. Full semantic templates
//! remain in the exact dependency-recording query store, not duplicated here.
use super::*;
use dm_store::PackedRecords;
const ROWS:usize=128;
const WINDOW:usize=1024;
const PAGE_BYTES:usize=4*1024*1024;
const MANIFEST_BYTES:usize=32*1024*1024;
/// Only this current immutable invocation producer constructs the capability.
pub(crate) struct DescriptorSpanIdentity {count:usize,digest:[u8;32]}
impl DescriptorSpanIdentity {pub(crate) fn matches(&self,count:usize,digest:[u8;32])->bool{self.count==count&&self.digest==digest}}
#[derive(Clone,Serialize,Deserialize)]
pub(in crate::bootstrap) struct InvocationHeader {
    pub path:String,
    pub params:Vec<ParsedParameter>,
    pub metadata:Arc<ProcMetadata>,
    pub frame_digest:String,
    pub static_ids:HashMap<String,u32>,
    pub declaration_identity:String,
    #[serde(default)] pub authored_header:Option<Arc<invocation_queries::AuthoredInvocationHeader>>,
    pub bindings:Arc<InvocationOverlay>,
    #[serde(skip)] pub source_lease:Option<Arc<dm_output::retained_memory::AllocationReservation>>,
}
impl InvocationHeader {
    pub(in crate::bootstrap) fn required(plan:&InvocationPlan)->std::io::Result<Self> {if matches!(&plan.template,TemplateSource::Lazy(_)){return invocation_queries::invocation_group_source::headers_required(std::slice::from_ref(plan))?.pop().ok_or_else(||invalid("invocation source header missing"));}let template=plan.template_required()?;Ok(Self {path:plan.path.clone(),params:template.params.clone(),metadata:Arc::clone(&plan.metadata),frame_digest:plan.frame_digest.clone(),static_ids:plan.static_ids.clone(),declaration_identity:plan.declaration_identity.clone(),authored_header:plan.authored_header.clone(),bindings:Arc::clone(&template.bindings),source_lease:template.source_lease.clone()})}
}
#[derive(Clone,Serialize,Deserialize)]
struct Page {start:usize,len:usize,headers:String,summaries:String}
// Do not trust an encoded sequence size_hint before enforcing roster bounds.
struct BoundedRoster<T>(Vec<T>);
impl<'de,T:serde::Deserialize<'de>> serde::Deserialize<'de> for BoundedRoster<T>{
 fn deserialize<D:serde::Deserializer<'de>>(deserializer:D)->Result<Self,D::Error>{
  struct Visitor<T>(std::marker::PhantomData<T>);
  impl<'de,T:serde::Deserialize<'de>> serde::de::Visitor<'de> for Visitor<T>{type Value=BoundedRoster<T>;
   fn expecting(&self,f:&mut std::fmt::Formatter)->std::fmt::Result{f.write_str("bounded invocation roster")}
   fn visit_seq<A:serde::de::SeqAccess<'de>>(self,mut seq:A)->Result<Self::Value,A::Error>{let mut rows=Vec::new();while let Some(row)=seq.next_element()?{if rows.len()==2_000_000{return Err(serde::de::Error::custom("invocation roster count bound"));}rows.push(row);}Ok(BoundedRoster(rows))}
  }deserializer.deserialize_seq(Visitor(std::marker::PhantomData))
 }
}
fn roster_vec<'de,D:serde::Deserializer<'de>,T:serde::Deserialize<'de>>(d:D)->Result<Vec<T>,D::Error>{Ok(BoundedRoster::<T>::deserialize(d)?.0)}
fn roster_arc<'de,D:serde::Deserializer<'de>,T:serde::Deserialize<'de>>(d:D)->Result<Arc<[T]>,D::Error>{Ok(roster_vec(d)?.into())}
fn optional_roster<'de,D:serde::Deserializer<'de>,T:serde::Deserialize<'de>>(d:D)->Result<Option<Arc<[T]>>,D::Error>{Ok(Option::<BoundedRoster<T>>::deserialize(d)?.map(|rows|rows.0.into()))}
#[derive(Clone,Serialize,Deserialize)]
struct Manifest {version:u32,count:usize,pages:Vec<Page>,order_digest:dm_store::Digest256,#[serde(deserialize_with="roster_arc")] order:Arc<[crate::ProcKey]>,#[serde(deserialize_with="roster_vec")] frames:Vec<dm_store::Digest256>,#[serde(default)] private_frames_identity:Option<dm_store::Digest256>,#[serde(default,deserialize_with="optional_roster")] private_receipts:Option<Arc<[dm_store::Digest256]>>,#[serde(default,deserialize_with="optional_roster")] private_order:Option<Arc<[usize]>>,#[serde(default,deserialize_with="optional_roster")] private_helpers:Option<Arc<[(crate::ProcKey,usize,usize,dm_store::Digest256)]>>,#[serde(default,deserialize_with="optional_roster")] private_receivers:Option<Arc<[Option<String>]>>,helpers:Vec<u8>,#[serde(default)] helper_slots:Option<Vec<(usize,Vec<usize>)>>,#[serde(default)] authored_owner_roots:Option<Vec<(String,[u8;32])>>,#[serde(default)] body_digests:Option<Vec<String>>,static_slots:Vec<(usize,HashMap<String,u32>)>}
#[derive(Serialize,Deserialize)]
struct ManifestIndex {version:u32,bytes:usize,parts:Vec<String>}
#[derive(Clone,Serialize,Deserialize)]
pub(in crate::bootstrap) struct InvocationSummary {pub path:String,pub frame_digest:String,pub argument_sources:Vec<usize>,pub static_ids:HashMap<String,u32>,#[serde(default)]pub emission_metadata:Option<Arc<ProcMetadata>>}
impl From<&InvocationPlan> for InvocationSummary {fn from(plan:&InvocationPlan)->Self {Self {path:plan.path.clone(),frame_digest:plan.frame_digest.clone(),argument_sources:plan.helpers.clone(),static_ids:plan.static_ids.clone(),emission_metadata:Some(plan.metadata.clone())}}}
#[derive(Default)]
struct SummaryStats {reads:std::sync::atomic::AtomicU64,bytes:std::sync::atomic::AtomicU64,read_ns:std::sync::atomic::AtomicU64,hash_ns:std::sync::atomic::AtomicU64,decode_ns:std::sync::atomic::AtomicU64}
impl SummaryStats {fn snapshot(&self)->[u64;5]{use std::sync::atomic::Ordering::Relaxed;[self.reads.load(Relaxed),self.bytes.load(Relaxed),self.read_ns.load(Relaxed),self.hash_ns.load(Relaxed),self.decode_ns.load(Relaxed)]}}
#[derive(Clone)]
pub(crate) struct PrivateFrameRoster {order:Arc<[crate::ProcKey]>,receipts:Arc<[dm_store::Digest256]>,sorted:Arc<[usize]>,receivers:Option<Arc<[Option<String>]>>,helpers:Option<Arc<[(crate::ProcKey,usize,usize,dm_store::Digest256)]>>}
impl PrivateFrameRoster {
    /// Exact named transitions include additions, removals and argument helpers.
    /// Missing legacy relations or excessive change metadata are unknown.
    pub(crate) fn changed_keys(&self,previous:&Self)->Option<BTreeSet<crate::ProcKey>>{
        let mut changed=BTreeSet::new();let mut bytes=0usize;
        let current=self.sorted.iter().map(|id|(&self.order[*id],self.receipts[*id]));
        let old=previous.sorted.iter().map(|id|(&previous.order[*id],previous.receipts[*id]));
        merge_private_changes(current,old,&mut changed,&mut bytes)?;
        let current=self.helpers.as_ref()?.iter().map(|row|(&row.0,row.3));
        let old=previous.helpers.as_ref()?.iter().map(|row|(&row.0,row.3));
        merge_private_changes(current,old,&mut changed,&mut bytes)?;Some(changed)
    }

    /// Actual authenticated invocation and helper keys, without header demand.
    pub(crate) fn keys(&self)->Option<impl Iterator<Item=&crate::ProcKey>>{
        self.receivers.as_ref()?;let helpers=self.helpers.as_ref()?;
        Some(self.order.iter().chain(helpers.iter().map(|row|&row.0)))
    }
    pub(crate) fn receipt(&self,key:&crate::ProcKey)->Option<dm_store::Digest256>{if let Ok(at)=self.sorted.binary_search_by(|index|self.order[*index].cmp(key)){return self.receipts.get(self.sorted[at]).copied();}let helpers=self.helpers.as_ref()?;let at=helpers.binary_search_by(|row|row.0.cmp(key)).ok()?;Some(helpers[at].3)}
    pub(crate) fn receiver(&self,key:&crate::ProcKey)->Option<&str>{let ordinal=if let Ok(at)=self.sorted.binary_search_by(|index|self.order[*index].cmp(key)){self.sorted[at]}else{let helpers=self.helpers.as_ref()?;helpers[helpers.binary_search_by(|row|row.0.cmp(key)).ok()?].1};self.receivers.as_ref()?.get(ordinal)?.as_deref()}
    pub(crate) fn resident_bytes(&self)->usize{self.helpers.as_ref().map_or(0,|rows|rows.len()*std::mem::size_of::<(crate::ProcKey,usize,usize,dm_store::Digest256)>()+rows.iter().map(|row|row.0.path.capacity()).sum::<usize>())+self.receivers.as_ref().map_or(0,|rows|rows.len()*std::mem::size_of::<Option<String>>()+rows.iter().flatten().map(String::capacity).sum::<usize>())+self.order.iter().map(|key|std::mem::size_of::<crate::ProcKey>()+key.path.capacity()).sum::<usize>()+self.receipts.len()*32+self.sorted.len()*std::mem::size_of::<usize>()}
}
fn hash_private_key(hash:&mut Sha256,key:&crate::ProcKey,receipt:dm_store::Digest256){
 hash.update((key.path.len()as u64).to_le_bytes());hash.update(key.path.as_bytes());hash.update(key.occurrence.to_le_bytes());hash.update(receipt.into_bytes());
}
fn merge_private_changes<'a>(current:impl Iterator<Item=(&'a crate::ProcKey,dm_store::Digest256)>,previous:impl Iterator<Item=(&'a crate::ProcKey,dm_store::Digest256)>,changed:&mut BTreeSet<crate::ProcKey>,bytes:&mut usize)->Option<()>{
 let mut current=current.peekable();let mut previous=previous.peekable();
 while current.peek().is_some()||previous.peek().is_some(){
  let key=match(current.peek(),previous.peek()){
   (Some((a,_)),Some((b,_)))if a<b=>Some(current.next()?.0),
   (Some((a,_)),Some((b,_)))if a>b=>Some(previous.next()?.0),
   (Some(_),Some(_))=>{let(a,left)=current.next()?;let(_,right)=previous.next()?;if left!=right{Some(a)}else{None}},
   (Some(_),None)=>Some(current.next()?.0),(None,Some(_))=>Some(previous.next()?.0),(None,None)=>None,
  };
  if let Some(key)=key{if !changed.contains(key){let charge=key.path.len()+std::mem::size_of::<crate::ProcKey>()+96;let next=bytes.checked_add(charge)?;if next>8*1024*1024||changed.len()>=128000{return None;}changed.insert(key.clone());*bytes=next;}}
 }
 Some(())
}
/// Address-only lookup over the exact ordered invocation producer. It never
/// hydrates headers or duplicates keys. Legacy/runtime indices are bounded.
pub(in crate::bootstrap) struct InvocationOrdinals {
 order:Arc<[crate::ProcKey]>,sorted:Option<Arc<[usize]>>,
 _reservation:Option<dm_output::retained_memory::AllocationReservation>,
}
impl InvocationOrdinals {
 pub(in crate::bootstrap) fn get(&self,key:&crate::ProcKey)->Option<usize>{
  if let Some(sorted)=&self.sorted{sorted.binary_search_by(|ordinal|self.order[*ordinal].cmp(key)).ok().map(|at|sorted[at])}
  else{self.order.iter().rposition(|candidate|candidate==key)}
 }
}
pub(in crate::bootstrap) struct InvocationDirectory {records:PackedRecords,manifest_pin:dm_store::RootPin,manifest:Manifest,identity:String,summary_stats:SummaryStats,order_leaves:Mutex<HashMap<usize,[u8;32]>>,window:Mutex<Option<(usize,Vec<Arc<InvocationSummary>>,usize)>>,headers:Mutex<Option<(usize,Vec<Arc<InvocationHeader>>,usize)>>,summaries:Mutex<Option<(usize,Vec<Arc<InvocationSummary>>,usize)>>}
pub(in crate::bootstrap) fn argument_helper_key(parent:&crate::ProcKey,parameter:usize)->crate::ProcKey{crate::ProcKey{path:format!("@argument|{}|{parameter}",parent.path),occurrence:parent.occurrence}}
fn argument_receipt(key:&crate::ProcKey,parameter:usize,parent:dm_store::Digest256)->Option<dm_store::Digest256>{crate::content_hash::compact(b"private-argument-frame-v1",&(key,parameter,parent)).map(Into::into)}
fn invalid(message:&str)->std::io::Error {std::io::Error::new(std::io::ErrorKind::InvalidData,message)}
fn encode<T:Serialize+?Sized>(value:&T)->std::io::Result<Vec<u8>> {rmp_serde::to_vec_named(value).map_err(std::io::Error::other)}
fn digest(bytes:&[u8])->String {format!("{:x}",Sha256::digest(bytes))}
fn frame_bytes(text:&str)->std::io::Result<dm_store::Digest256>{
    if text.len()!=64{return Err(invalid("invocation frame digest length"));}let mut bytes=[0u8;32];
    for (at,pair) in text.as_bytes().chunks_exact(2).enumerate(){let digit=|byte:u8|match byte {b'0'..=b'9'=>Some(byte-b'0'),b'a'..=b'f'=>Some(byte-b'a'+10),_=>None};bytes[at]=digit(pair[0]).and_then(|a|digit(pair[1]).map(|b|a*16+b)).ok_or_else(||invalid("invocation frame digest encoding"))?;}Ok(bytes.into())
}
fn frame_text(digest:dm_store::Digest256)->String{crate::content_hash::text(digest.into_bytes())}
impl InvocationDirectory {
    // Pin the exact locator HEAD before reading its packed index. Rechecking
    // the same HEAD ties those bytes to the retained immutable closure.
    fn pinned_index(records:&PackedRecords,name:&str)->std::io::Result<Option<(dm_store::RootPin,Vec<u8>)>>{
        let key=records.locator_key(name);let store=records.store();
        let observed=store.read_many_bounded(std::slice::from_ref(&key),64*1024,64*1024,None)?;
        let Some(witness)=observed.witnesses.first().filter(|row|row.value_digest.is_some())else{return Ok(None);};
        let pin=store.pin_named_root(witness,None)?;
        let bytes=records.read_many(&[name.to_owned()],4096,4096,None)?.pop().flatten().ok_or_else(||invalid("pinned invocation index missing"))?;
        let current=store.witness_many(std::slice::from_ref(&key),4096,None)?;
        if current.first().is_none_or(|row|row.key!=witness.key||row.value_digest!=witness.value_digest){return Err(invalid("invocation index HEAD changed during admission"));}
        Ok(Some((pin,bytes)))
    }
    fn records(root:&Path)->std::io::Result<PackedRecords> {PackedRecords::new(crate::cache_store::open(root.join("declaration-fragments.redb"))?,format!("addressed-invocations-v9-{}",env!("DM_EMISSION_FINGERPRINT")))}
    /// Publish projected outputs before their manifest. Failed
    /// publication leaves unreachable immutable pages, never an incomplete view.
    pub(in crate::bootstrap) fn publish(root:&Path,key:&str,plans:&[InvocationPlan],groups:&[(usize,usize,String)])->std::io::Result<Self> {
        let started=std::time::Instant::now();let records=Self::records(root)?;let source_store=crate::cache_store::open(root.join("declaration-fragments.redb"))?;let mut pages=Vec::new();let mut pending=Vec::new();let mut pending_bytes=0;let mut summary_pending=Vec::new();let mut summary_pending_bytes=0usize;let mut selectors_pending=Vec::new();let mut selector_dependencies=BTreeMap::new();let mut reused=0usize;let mut encoded=0usize;let mut encoded_bytes=0usize;let mut selector_seconds=0.0;
        let ranges:Vec<_>=if groups.is_empty(){(0..plans.len()).step_by(ROWS).map(|start|(start,(start+ROWS).min(plans.len()))).collect()}else{groups.iter().map(|(start,end,_)|(*start,*end)).collect()};
        let mut cursor=0;for (start,end) in &ranges {if *start!=cursor||*end<=*start||*end-*start>ROWS||*end>plans.len(){return Err(invalid("invocation source group extent"));}cursor=*end;}if cursor!=plans.len(){return Err(invalid("invocation source groups incomplete"));}
        for window in ranges.chunks(128) {
            let selectors:Vec<String>=window.iter().map(|(start,end)|{
                let identities:Vec<_>=plans[*start..*end].iter().map(|row|(&row.path,&row.declaration_identity,&row.inherited_identity,&row.frame_digest,row.authored_identity())).collect();
                format!("group:{}",crate::lower_cache::shared_binding_fingerprint(&("immutable-invocation-header-group-v11",identities)))
            }).collect();
            let selector_started=std::time::Instant::now();
            let known=records.read_many(&selectors,4096,128*4096,None)?;
            selector_seconds+=selector_started.elapsed().as_secs_f64();
            let known_pages:Vec<Option<Page>>=known.into_iter().zip(window).map(|(known,(start,end))|known.and_then(|bytes|rmp_serde::from_slice::<Page>(&bytes).ok()).filter(|page|page.len==end-start&&valid_name(&page.headers,"headers:")&&valid_name(&page.summaries,"summaries:"))).collect();
            for (((start,end),selector),known) in window.iter().zip(selectors).zip(known_pages) {
            let (start,end)=(*start,*end);let rows=&plans[start..end];
            if let Some(mut page)=known {
                // The authenticated selector names this exact immutable output
                // under the CURRENT semantic inputs and expected page extent.
                // Reuse its summary descriptor just like its executable header:
                // payload checksum/schema/extent remain authenticated when read.
                // Manifest owned-edge publication below requires both locators
                // to exist transactionally and keeps them reachable through GC.
                // No decoded summary contents contribute to this publication.
                page.start=start;pages.push(page);reused+=1;continue;
            }
            // Source headers contain no physical static slots. The CURRENT
            // manifest owns static_slots, and header() reapplies those IDs.
            // This permits mixed groups only when all allocation-free facts
            // still match the authenticated source projection exactly.
            let carried=rows.iter().find_map(|row|match &row.template{TemplateSource::Lazy(handle)=>Some(handle),_=>None}).filter(|first|first.source.store.same_store(&source_store)&&first.source.rows.len()==rows.len()&&rows.iter().zip(&first.source.rows).all(|(row,source)|row.authored_header.is_none()&&row.path==source.path&&row.metadata==source.metadata&&row.frame_digest==source.frame_digest&&row.declaration_identity==source.declaration_identity&&row.inherited_identity==source.inherited_identity&&row.static_count==source.static_count&&row.receiver==source.receiver&&row.helpers==source.helpers));
            if let Some(handle)=carried {
                let summaries=if handle.source.emission_metadata{handle.source.summaries.clone()}else{
                    // Legacy source groups may carry headers, but never invent a
                    // new metadata capability. Mint it from current compact Plans.
                    let mut summaries:Vec<_>=rows.iter().map(InvocationSummary::from).collect();for row in &mut summaries{row.static_ids.clear();}
                    let bytes=encode(&summaries)?;if bytes.len()>PAGE_BYTES{return Err(invalid("invocation summary page bound"));}
                    if summary_pending_bytes+bytes.len()>PAGE_BYTES{publish_records(&records,&summary_pending)?;summary_pending.clear();summary_pending_bytes=0;}
                    let name=format!("summaries:{}",digest(&bytes));summary_pending_bytes+=bytes.len();summary_pending.push((name.clone(),bytes));name
                };
                let page=Page{start,len:rows.len(),headers:handle.source.headers.clone(),summaries};
                selector_dependencies.insert(selector.clone(),vec![page.headers.clone(),page.summaries.clone()]);
                selectors_pending.push((selector,encode(&page)?));pages.push(page);reused+=1;continue;
            }
            let mut headers=invocation_queries::invocation_group_source::headers_required(rows)?;for header in &mut headers {header.static_ids.clear();}
            let header_bytes=encode(&headers)?;
            if header_bytes.len()>PAGE_BYTES {return Err(invalid("invocation header page exceeds byte bound"));}
            encoded+=1;encoded_bytes+=header_bytes.len();
            let header_name=format!("headers:{}",digest(&header_bytes));
            if pending_bytes+header_bytes.len()>PAGE_BYTES&&!pending.is_empty() {publish_records(&records,&pending)?;pending.clear();pending_bytes=0;}
            pending_bytes+=header_bytes.len();pending.push((header_name.clone(),header_bytes));
            let mut projected:Vec<_>=rows.iter().map(InvocationSummary::from).collect();for summary in &mut projected{summary.static_ids.clear();}
            let summary_bytes=encode(&projected)?;if summary_bytes.len()>PAGE_BYTES{return Err(invalid("invocation summary page exceeds byte bound"));}
            let summary_name=format!("summaries:{}",digest(&summary_bytes));
            // Keep compact analysis projections on their own packed pages.
            // Interleaving executable headers here makes small summary reads
            // fetch and authenticate megabytes of unrelated header payloads.
            if summary_pending_bytes+summary_bytes.len()>PAGE_BYTES&&!summary_pending.is_empty(){publish_records(&records,&summary_pending)?;summary_pending.clear();summary_pending_bytes=0;}
            summary_pending_bytes+=summary_bytes.len();summary_pending.push((summary_name.clone(),summary_bytes));
            let page=Page {start,len:rows.len(),headers:header_name,summaries:summary_name};
            selector_dependencies.insert(selector.clone(),vec![page.headers.clone(),page.summaries.clone()]);
            selectors_pending.push((selector,encode(&page)?));pages.push(page);
            }
        }
        if !pending.is_empty(){publish_records(&records,&pending)?;}
        if !summary_pending.is_empty(){publish_records(&records,&summary_pending)?;}
        // Selectors own both projections. Publish them only after their child
        // payloads, so every registered edge names an already durable locator.
        for rows in selectors_pending.chunks(512) {
            let dependencies=rows.iter().map(|(name,_)|(name.clone(),selector_dependencies[name].clone())).collect();
            publish_owned_records(&records,rows,&dependencies)?;
        }
        let mut occurrences=HashMap::<String,u32>::new();let mut order=Vec::with_capacity(plans.len());let mut frames=Vec::with_capacity(plans.len());let mut helpers=vec![0u8;plans.len().div_ceil(8)];let mut helper_slots=Vec::new();
        for (index,plan) in plans.iter().enumerate(){let occurrence=occurrences.entry(plan.path.clone()).or_default();order.push(crate::ProcKey{path:plan.path.clone(),occurrence:*occurrence});*occurrence=occurrence.checked_add(1).ok_or_else(||invalid("invocation occurrence overflow"))?;frames.push(frame_bytes(&plan.frame_digest)?);let sources:Vec<_>=plan.helpers.clone();if !sources.is_empty(){helpers[index/8]|=1<<(index%8);helper_slots.push((index,sources));}}
        let authored_owner_roots=if plans.iter().all(|plan|plan.authored_owner().is_some()){
            let mut owners=BTreeMap::<String,Vec<[u8;32]>>::new();for plan in plans{let(path,owner,semantic)=plan.authored_owner().ok_or_else(||invalid("authored invocation source projection missing"))?;if path!=plan.path{return Err(invalid("authored invocation source path mismatch"));}owners.entry(owner.to_owned()).or_default().push(semantic);}
            Some(owners.into_iter().map(|(owner,rows)|Ok((owner,crate::content_hash::compact(b"authored-owner-header-partition-v1",&rows).ok_or_else(||invalid("authored owner partition encoding"))?))).collect::<std::io::Result<Vec<_>>>()?)
        }else{None};
        // Mint once from the complete ordered private frame producer: path/params/
        // overlays are authenticated by frame digests; static assignments also
        // participate because they supply invocation-private global bindings.
        let private_receipts:Arc<[dm_store::Digest256]>=plans.iter().enumerate().map(|(ordinal,plan)|{
            let mut statics:Vec<_>=plan.static_ids.keys().collect();statics.sort_unstable();
            crate::content_hash::compact(b"private-invocation-row-v2",&(&order[ordinal],frames[ordinal],statics)).map(dm_store::Digest256::from).ok_or_else(||invalid("private invocation receipt encoding"))
        }).collect::<std::io::Result<Vec<_>>>()?.into();
        let mut private_order:Vec<_>=(0..order.len()).collect();private_order.sort_unstable_by(|a,b|order[*a].cmp(&order[*b]));
        let mut private_helpers=Vec::new();
        for (parent,parameters) in &helper_slots{for parameter in parameters{if private_helpers.len()==2_000_000{return Err(invalid("private helper count bound"));}let key=argument_helper_key(&order[*parent],*parameter);let receipt=argument_receipt(&key,*parameter,private_receipts[*parent]).ok_or_else(||invalid("private helper receipt encoding"))?;private_helpers.push((key,*parent,*parameter,receipt));}}
        private_helpers.sort_unstable_by(|a,b|a.0.cmp(&b.0));
        // Named semantic inputs exclude source order and dense static slots.
        let mut private_root=Sha256::new();private_root.update(b"private-invocation-inputs-v2");
        private_root.update((private_order.len()as u64).to_le_bytes());
        for ordinal in &private_order{hash_private_key(&mut private_root,&order[*ordinal],private_receipts[*ordinal]);}
        private_root.update((private_helpers.len()as u64).to_le_bytes());
        for (key,_,_,receipt)in &private_helpers{hash_private_key(&mut private_root,key,*receipt);}
        let private_digest:[u8;32]=private_root.finalize().into();
        let private_frames_identity=Some(dm_store::Digest256::from(private_digest));
        let manifest=Manifest {version:9,private_helpers:Some(private_helpers.into()),private_receivers:Some(plans.iter().map(|plan|plan.receiver.clone()).collect::<Vec<_>>().into()),private_receipts:Some(private_receipts),private_order:Some(private_order.into()),private_frames_identity,count:plans.len(),pages,order_digest:crate::content_hash::compact(b"",&order).ok_or_else(||invalid("invocation order encoding"))?.into(),order:order.into(),frames,helpers,helper_slots:Some(helper_slots),authored_owner_roots,body_digests:plans.iter().map(|plan|plan.authored_body_digest().map(str::to_owned)).collect::<Option<Vec<_>>>(),static_slots:plans.iter().enumerate().filter(|(_,plan)|!plan.static_ids.is_empty()).map(|(ordinal,plan)|(ordinal,plan.static_ids.clone())).collect()};
        let bytes=encode(&manifest)?;let identity=digest(&bytes);
        if bytes.len()>MANIFEST_BYTES {return Err(invalid("invocation manifest exceeds byte bound"));}
        let mut parts=Vec::new();
        for chunk in bytes.chunks(PAGE_BYTES) {let name=format!("manifest-part:{}",digest(chunk));publish_records(&records,&[(name.clone(),chunk.to_vec())])?;parts.push(name);}
        let mut children:Vec<_>=manifest.pages.iter().flat_map(|page|[page.headers.clone(),page.summaries.clone()]).collect();
        children.sort();children.dedup();
        // Bound ownership fanout independently of project size. These are
        // producer-authored edges, never inferred by scanning opaque payloads.
        let mut roots=parts.clone();
        for children in children.chunks(512) {
            let bytes=encode(children)?;let name=format!("ownership:{}",digest(&bytes));
            publish_owned_records(&records,&[(name.clone(),bytes)],&BTreeMap::from([(name.clone(),children.to_vec())]))?;
            roots.push(name);
        }
        let index=ManifestIndex {version:1,bytes:bytes.len(),parts};
        let name=format!("manifest:{identity}");
        let expected_index=encode(&index)?;
        publish_owned_records(&records,&[(name.clone(),expected_index.clone())],&BTreeMap::from([(name.clone(),roots)]))?;
        let (manifest_pin,accepted_index)=Self::pinned_index(&records,&name)?.ok_or_else(||invalid("published invocation index missing"))?;
        if accepted_index!=expected_index{return Err(invalid("published invocation index identity mismatch"));}
        if std::env::var_os("DM_BUILD_TRACE").is_some(){eprintln!("DM_BUILD_TRACE addressed invocation directory: reused={reused} encoded={encoded} encoded_bytes={encoded_bytes} descriptor_only_reused={reused} unchanged_summary_payload_reads=0 manifest_bytes={} selector_seconds={selector_seconds:.3} total_seconds={:.3}",bytes.len(),started.elapsed().as_secs_f64());}
        let _=key;Ok(Self {records,manifest_pin,manifest,identity,headers:Mutex::new(None),summaries:Mutex::new(None),summary_stats:SummaryStats::default(),order_leaves:Mutex::new(HashMap::new()),window:Mutex::new(None)})
    }
    pub(in crate::bootstrap) fn open(root:&Path,key:&str)->std::io::Result<Option<Self>> {
        let records=Self::records(root)?;
        let Some((manifest_pin,index_bytes))=Self::pinned_index(&records,&format!("manifest:{key}"))?else{return Ok(None);};
        let index:ManifestIndex=rmp_serde::from_slice(&index_bytes).map_err(std::io::Error::other)?;
        if index.version!=1||index.bytes>MANIFEST_BYTES||index.parts.is_empty()||index.parts.len()!=index.bytes.div_ceil(PAGE_BYTES)||index.parts.iter().any(|name|!valid_name(name,"manifest-part:")){return Err(invalid("invocation manifest index"));}
        let mut bytes=Vec::with_capacity(index.bytes);
        for names in index.parts.chunks(2) {let rows=records.read_many(names,PAGE_BYTES,2*PAGE_BYTES,None)?;for (name,row) in names.iter().zip(rows) {let row=row.ok_or_else(||invalid("invocation manifest part missing"))?;if name.strip_prefix("manifest-part:")!=Some(digest(&row).as_str())||bytes.len()+row.len()>index.bytes {return Err(invalid("invocation manifest part checksum/extent"));}bytes.extend_from_slice(&row);}}
        if bytes.len()!=index.bytes||digest(&bytes)!=key {return Err(invalid("invocation manifest checksum"));}
        let manifest:Manifest=rmp_serde::from_slice(&bytes).map_err(std::io::Error::other)?;
        if manifest.version!=9||manifest.helper_slots.is_none()||manifest.count>2_000_000 {return Err(invalid("invocation manifest schema/count"));}
        if crate::content_hash::compact(b"",&manifest.order).map(dm_store::Digest256::from)!=Some(manifest.order_digest){return Err(invalid("invocation order digest"));}
        if manifest.order.len()!=manifest.count||manifest.frames.len()!=manifest.count||manifest.helpers.len()!=manifest.count.div_ceil(8){return Err(invalid("invocation order projection extent"));}
        if let Some(rows)=&manifest.private_receivers{if rows.len()!=manifest.count||rows.iter().flatten().any(|path|path.len()>16384){return Err(invalid("private receiver inventory"));}}
        match (&manifest.private_receipts,&manifest.private_order){
            (Some(rows),Some(sorted))=>{if rows.len()!=manifest.count||sorted.len()!=manifest.count||sorted.iter().any(|i|*i>=manifest.count)||sorted.windows(2).any(|pair|manifest.order[pair[0]]>=manifest.order[pair[1]]){return Err(invalid("private invocation receipt index"));}},
            (None,None)=>{},_=>return Err(invalid("private invocation receipt incomplete index")),
        }
        if let Some(slots)=&manifest.helper_slots{let mut observed=vec![0u8;manifest.helpers.len()];let mut previous=None;
            for(index,parameters)in slots{if *index>=manifest.count||previous.is_some_and(|old|old>=*index)||parameters.is_empty()||parameters.len()>65536||parameters.windows(2).any(|pair|pair[0]>=pair[1]){return Err(invalid("invocation helper query projection"));}previous=Some(*index);observed[*index/8]|=1<<(*index%8);}
            if observed!=manifest.helpers{return Err(invalid("invocation helper query extent mismatch"));}
        }
        if let Some(rows)=&manifest.private_helpers{
            let slots=manifest.helper_slots.as_ref().ok_or_else(||invalid("private helper relation lacks producer slots"))?;let receipts=manifest.private_receipts.as_ref().ok_or_else(||invalid("private helper relation lacks frame receipts"))?;
            if rows.len()!=slots.iter().map(|(_,parameters)|parameters.len()).sum::<usize>()||rows.windows(2).any(|pair|pair[0].0>=pair[1].0){return Err(invalid("private helper relation extent/order"));}
            for (key,parent,parameter,receipt) in rows.iter(){if *parent>=manifest.count||slots.binary_search_by_key(parent,|row|row.0).ok().is_none_or(|at|slots[at].1.binary_search(parameter).is_err())||*key!=argument_helper_key(&manifest.order[*parent],*parameter)||argument_receipt(key,*parameter,receipts[*parent])!=Some(*receipt){return Err(invalid("private helper relation authority"));}}
        }
        if let Some(owners)=&manifest.authored_owner_roots{if owners.len()>manifest.count||owners.iter().any(|(owner,_)|owner.len()>16384)||owners.windows(2).any(|pair|pair[0].0>=pair[1].0){return Err(invalid("authored invocation owner root index"));}}
        if let Some(digests)=&manifest.body_digests{if digests.len()!=manifest.count||digests.iter().any(|digest|digest.len()!=64||!digest.bytes().all(|byte|byte.is_ascii_hexdigit())){return Err(invalid("invocation source body projection"));}}
        let mut occurrences=HashMap::<&str,u32>::new();for key in manifest.order.iter(){if key.path.len()>16384{return Err(invalid("invocation order path bound"));}let next=occurrences.entry(&key.path).or_default();if key.occurrence!=*next{return Err(invalid("invocation order occurrence"));}*next=next.checked_add(1).ok_or_else(||invalid("invocation occurrence overflow"))?;}
        let mut cursor=0;for page in &manifest.pages {if page.start!=cursor||page.len==0||page.len>ROWS||!valid_name(&page.headers,"headers:")||!valid_name(&page.summaries,"summaries:"){return Err(invalid("invocation manifest page"));}cursor+=page.len;}
        if cursor!=manifest.count {return Err(invalid("invocation manifest extent"));}
        let mut previous=None;for (ordinal,slots) in &manifest.static_slots{if *ordinal>=manifest.count||previous.is_some_and(|old|old>=*ordinal)||slots.is_empty(){return Err(invalid("invocation static overlay"));}previous=Some(*ordinal);}
        Ok(Some(Self {records,manifest_pin,manifest,identity:key.to_owned(),headers:Mutex::new(None),summaries:Mutex::new(None),summary_stats:SummaryStats::default(),order_leaves:Mutex::new(HashMap::new()),window:Mutex::new(None)}))
    }
    pub(in crate::bootstrap) fn private_frame_roster(&self)->Option<PrivateFrameRoster>{Some(PrivateFrameRoster{order:Arc::clone(&self.manifest.order),receipts:Arc::clone(self.manifest.private_receipts.as_ref()?),sorted:Arc::clone(self.manifest.private_order.as_ref()?),receivers:self.manifest.private_receivers.clone(),helpers:self.manifest.private_helpers.clone()})}
    pub(in crate::bootstrap) fn private_frames_identity(&self)->Option<[u8;32]>{self.manifest.private_frames_identity.map(|digest|digest.into_bytes())}
    pub(in crate::bootstrap) fn identity(&self)->&str {&self.identity}
    pub(super) fn ownership_key(&self,root:&Path)->std::io::Result<Key>{Ok(Self::records(root)?.locator_key(&format!("manifest:{}",self.identity)))}
    pub(in crate::bootstrap) fn order(&self)->Arc<[crate::ProcKey]>{Arc::clone(&self.manifest.order)}
    /// Compact current order receipt for physical owner/verb projections. This
    /// observes authored keys only, not lowering frames or procedure bodies.
    pub(in crate::bootstrap) fn physical_roster_order_identity(&self)->[u8;32]{self.manifest.order_digest.into_bytes()}
    pub(in crate::bootstrap) fn helper(&self,index:usize)->std::io::Result<bool>{if index>=self.len(){return Err(invalid("invocation helper index"));}Ok(self.manifest.helpers[index/8]&(1<<(index%8))!=0)}
    /// Immutable authored helper query output from the complete producer slots.
    pub(in crate::bootstrap) fn helper_parameters(&self,index:usize)->std::io::Result<Vec<usize>>{
        if !self.helper(index)?{return Ok(Vec::new());}
        let rows=self.manifest.helper_slots.as_ref().ok_or_else(||invalid("invocation helper producer slots missing"))?;
        rows.binary_search_by_key(&index,|(ordinal,_)|*ordinal).ok().map(|at|rows[at].1.clone()).ok_or_else(||invalid("invocation helper projection missing"))
    }
    pub(in crate::bootstrap) fn body_digest(&self,index:usize)->Option<&str>{self.manifest.body_digests.as_ref()?.get(index).map(String::as_str)}
    pub(in crate::bootstrap) fn descriptor_span(&self,start:usize,end:usize)->Option<DescriptorSpanIdentity>{
        if start>=end||end>self.len()||end-start>WINDOW{return None;}
        let bodies=self.manifest.body_digests.as_ref()?.get(start..end)?;
        let (count,digest)=crate::descriptor_span::digest_bytes(bodies.iter().zip(&self.manifest.frames[start..end]).map(|(body,frame)|Some((crate::descriptor_span::canonical_digest(body)?,frame.into_bytes()))))?;
        Some(DescriptorSpanIdentity{count,digest})
    }
    pub(in crate::bootstrap) fn authored_owner_root(&self,owner:&str)->Option<[u8;32]>{let roots=self.manifest.authored_owner_roots.as_ref()?;roots.binary_search_by(|(path,_)|path.as_str().cmp(owner)).ok().map(|index|roots[index].1)}
    pub(in crate::bootstrap) fn frame(&self,index:usize)->std::io::Result<String>{self.manifest.frames.get(index).copied().map(frame_text).ok_or_else(||invalid("invocation frame index"))}
    pub(in crate::bootstrap) fn range_identity(&self,start:usize,end:usize)->Option<[u8;32]>{
        if start>=end||end>self.len()||end-start>WINDOW.checked_mul(64)? {return None;}
        if end-start<=WINDOW {return crate::content_hash::compact(b"invocation-order-range-v1",&(&self.manifest.order[start..end],&self.manifest.frames[start..end]));}
        // The manifest has already been authenticated. Cache only complete,
        // aligned leaf digests; boundary pieces retain their exact current rows.
        // This cache is bounded by the manifest's two-million-row admission cap.
        let mut cached=self.order_leaves.lock().ok()?;
        let mut leaves=Vec::with_capacity((end-start).div_ceil(WINDOW)+1);
        let mut cursor=start;
        while cursor<end {
            let stop=((cursor/WINDOW+1)*WINDOW).min(end);
            let full=cursor%WINDOW==0&&stop-cursor==WINDOW;
            let hash=if full {
                if let Some(hash)=cached.get(&cursor){*hash}else{
                    let hash=crate::content_hash::compact(b"invocation-order-range-v1",&(&self.manifest.order[cursor..stop],&self.manifest.frames[cursor..stop]))?;
                    cached.insert(cursor,hash);hash
                }
            }else{crate::content_hash::compact(b"invocation-order-range-v1",&(&self.manifest.order[cursor..stop],&self.manifest.frames[cursor..stop]))?};
            leaves.push((cursor-start,stop-cursor,hash));cursor=stop;
        }
        crate::content_hash::compact(b"invocation-order-subtree-v1",&leaves)
    }
    pub(in crate::bootstrap) fn summary(&self,index:usize)->std::io::Result<Arc<InvocationSummary>> {
        if index>=self.len(){return Err(invalid("invocation summary index"));}
        if let Some(row)=self.window.lock().map_err(|_|invalid("invocation summary window poisoned"))?.as_ref().and_then(|(start,rows,_)|index.checked_sub(*start).and_then(|offset|rows.get(offset))).map(Arc::clone){return Ok(row);}
        let page_index=self.manifest.pages.partition_point(|page|page.start<=index)-1;
        let mut cache=self.summaries.lock().map_err(|_|invalid("invocation summary cache poisoned"))?;
        if cache.as_ref().is_none_or(|(start,rows,_)|index<*start||index>=*start+rows.len()){
            let first=page_index/4*4;let pages=&self.manifest.pages[first..(first+4).min(self.manifest.pages.len())];
            let names:Vec<_>=pages.iter().map(|page|page.summaries.clone()).collect();let read_started=std::time::Instant::now();let values=self.records.read_many(&names,PAGE_BYTES,4*PAGE_BYTES,None)?;
            use std::sync::atomic::Ordering::Relaxed;self.summary_stats.reads.fetch_add(1,Relaxed);self.summary_stats.read_ns.fetch_add(read_started.elapsed().as_nanos() as u64,Relaxed);
            let mut rows=Vec::new();
            for (page,bytes) in pages.iter().zip(values){
                let bytes=bytes.ok_or_else(||invalid("invocation summary page missing"))?;
                self.summary_stats.bytes.fetch_add(bytes.len() as u64,Relaxed);let hash_started=std::time::Instant::now();let valid=page.summaries.strip_prefix("summaries:")==Some(digest(&bytes).as_str());self.summary_stats.hash_ns.fetch_add(hash_started.elapsed().as_nanos() as u64,Relaxed);if !valid{return Err(invalid("invocation summary checksum"));}
                invocation_queries::invocation_group_source::projection_preflight(&bytes)?;let decode_started=std::time::Instant::now();let mut projected:Vec<InvocationSummary>=rmp_serde::from_slice(&bytes).map_err(std::io::Error::other)?;self.summary_stats.decode_ns.fetch_add(decode_started.elapsed().as_nanos() as u64,Relaxed);
                if projected.len()!=page.len||projected.iter().any(|row|!row.static_ids.is_empty()){return Err(invalid("invocation summary extent/overlay"));}
                for (offset,row) in projected.iter_mut().enumerate(){let ordinal=page.start+offset;if row.path!=self.manifest.order[ordinal].path||frame_bytes(&row.frame_digest)?!=self.manifest.frames[ordinal]||(!row.argument_sources.is_empty())!=self.helper(ordinal)?{return Err(invalid("invocation summary authenticated projection mismatch"));}if let Ok(slot)=self.manifest.static_slots.binary_search_by_key(&(page.start+offset),|(ordinal,_)|*ordinal){row.static_ids=self.manifest.static_slots[slot].1.clone();}}
                rows.extend(projected);
            }
            let charge=summary_heap(&rows);*cache=Some((pages[0].start,rows.into_iter().map(Arc::new).collect(),charge));
        }
        Ok(Arc::clone(&cache.as_ref().unwrap().1[index-cache.as_ref().unwrap().0]))
    }
    pub(in crate::bootstrap) fn summary_range(&self,start:usize,end:usize)->std::io::Result<Vec<Arc<InvocationSummary>>> {
        if start>end||end>self.len()||end-start>WINDOW{return Err(std::io::Error::new(std::io::ErrorKind::InvalidInput,"invocation summary window"));}
        let rows:Vec<Arc<InvocationSummary>>= (start..end).map(|index|self.summary(index)).collect::<std::io::Result<_>>()?;
        let charge=rows.capacity()*std::mem::size_of::<Arc<InvocationSummary>>()+rows.iter().map(|row|summary_row_heap(row)).sum::<usize>();
        if charge<=16*1024*1024{*self.window.lock().map_err(|_|invalid("invocation summary window poisoned"))?=Some((start,rows.clone(),charge));}
        Ok(rows)
    }
    pub(in crate::bootstrap) fn header(&self,index:usize)->std::io::Result<Arc<InvocationHeader>> {
        if index>=self.len(){return Err(invalid("invocation header index"));}
        let page_index=self.manifest.pages.partition_point(|page|page.start<=index)-1;let start=self.manifest.pages[page_index].start;let mut cache=self.headers.lock().map_err(|_|invalid("invocation header cache poisoned"))?;
        if cache.as_ref().is_none_or(|(cached,_,_)|*cached!=start) {
            let mut rows=self.header_range(start,start+self.manifest.pages[page_index].len)?;
            let mut metadata=HashMap::<Arc<ProcMetadata>,Arc<ProcMetadata>>::new();let mut overlays=HashMap::<Arc<InvocationOverlay>,Arc<InvocationOverlay>>::new();
            for row in &mut rows {row.metadata=Arc::clone(metadata.entry(Arc::clone(&row.metadata)).or_insert_with(||Arc::clone(&row.metadata)));row.bindings=Arc::clone(overlays.entry(Arc::clone(&row.bindings)).or_insert_with(||Arc::clone(&row.bindings)));}
            let charge=header_heap(&rows);
            *cache=Some((start,rows.into_iter().map(Arc::new).collect(),charge));
        }
        Ok(Arc::clone(&cache.as_ref().unwrap().1[index-start]))
    }
    pub(in crate::bootstrap) fn len(&self)->usize {self.manifest.count}
    pub(in crate::bootstrap) fn header_range(&self,start:usize,end:usize)->std::io::Result<Vec<InvocationHeader>> {let mut rows:Vec<InvocationHeader>=self.range(start,end)?;for (offset,row) in rows.iter_mut().enumerate() {let summary=self.summary(start+offset)?;if row.path!=summary.path||row.frame_digest!=summary.frame_digest {return Err(invalid("invocation header summary mismatch"));}row.static_ids=summary.static_ids.clone();}Ok(rows)}
    fn range(&self,start:usize,end:usize)->std::io::Result<Vec<InvocationHeader>> {
        if start>end||end>self.len()||end-start>WINDOW {return Err(std::io::Error::new(std::io::ErrorKind::InvalidInput,"invocation restore window"));}
        let mut result=Vec::with_capacity(end-start);
        // Consume one immutable page at a time: an oversized neighbor cannot
        // force whole-directory restoration or unbounded decoded retention.
        for page in self.manifest.pages.iter().skip(self.manifest.pages.partition_point(|page|page.start+page.len<=start)).take_while(|page|page.start<end) {
            let name=&page.headers;
            let mut values=self.records.read_many(&[name.clone()],PAGE_BYTES,PAGE_BYTES,None)?;
            let bytes=values.pop().flatten().ok_or_else(||invalid("invocation immutable page missing"))?;
            if name.split_once(':').map(|(_,hash)|hash)!=Some(digest(&bytes).as_str()) {return Err(invalid("invocation immutable page checksum"));}
            let rows:Vec<InvocationHeader>=rmp_serde::from_slice(&bytes).map_err(std::io::Error::other)?;
            if rows.len()!=page.len {return Err(invalid("invocation page row extent"));}
            let left=start.saturating_sub(page.start);let right=(end-page.start).min(page.len);
            result.extend(rows.into_iter().skip(left).take(right-left));
        }
        if result.len()!=end-start {return Err(invalid("invocation restore incomplete"));}Ok(result)
    }
    pub(in crate::bootstrap) fn resident_bytes(&self)->usize {self.manifest_pin.retained_bytes()+self.manifest.private_helpers.as_ref().map_or(0,|rows|rows.len()*std::mem::size_of::<(crate::ProcKey,usize,usize,dm_store::Digest256)>()+rows.iter().map(|row|row.0.path.capacity()).sum::<usize>())+self.manifest.private_receivers.as_ref().map_or(0,|rows|rows.len()*std::mem::size_of::<Option<String>>()+rows.iter().flatten().map(String::capacity).sum::<usize>())+self.manifest.private_receipts.as_ref().map_or(0,|rows|rows.len()*32)+self.manifest.private_order.as_ref().map_or(0,|rows|rows.len()*std::mem::size_of::<usize>())+self.manifest.order.len()*std::mem::size_of::<crate::ProcKey>()+self.manifest.order.iter().map(|key|key.path.capacity()).sum::<usize>()+self.manifest.frames.capacity()*std::mem::size_of::<dm_store::Digest256>()+self.manifest.helpers.capacity()+self.manifest.body_digests.as_ref().map_or(0,|rows|rows.capacity()*std::mem::size_of::<String>()+rows.iter().map(String::capacity).sum::<usize>())+self.manifest.authored_owner_roots.as_ref().map_or(0,|rows|rows.capacity()*std::mem::size_of::<(String,[u8;32])>()+rows.iter().map(|(owner,_)|owner.capacity()).sum::<usize>())+self.manifest.helper_slots.as_ref().map_or(0,|rows|rows.capacity()*std::mem::size_of::<(usize,Vec<usize>)>()+rows.iter().map(|(_,slots)|slots.capacity()*std::mem::size_of::<usize>()).sum::<usize>())+self.manifest.pages.capacity()*std::mem::size_of::<Page>()+self.manifest.pages.iter().map(|page|page.headers.capacity()+page.summaries.capacity()).sum::<usize>()+self.manifest.static_slots.capacity()*std::mem::size_of::<(usize,HashMap<String,u32>)>()+self.manifest.static_slots.iter().map(|(_,slots)|slots.capacity()*(std::mem::size_of::<(String,u32)>()+16)+slots.keys().map(String::capacity).sum::<usize>()).sum::<usize>()+self.window.lock().ok().and_then(|cache|cache.as_ref().map(|(_,_,charge)|*charge)).unwrap_or(0)+self.summaries.lock().ok().and_then(|cache|cache.as_ref().map(|(_,_,charge)|*charge)).unwrap_or(0)+self.records.retained_index_bytes()+self.headers.lock().ok().and_then(|cache|cache.as_ref().map(|(_,_,charge)|*charge)).unwrap_or(0)}
    pub(in crate::bootstrap) fn trim(&self){if let Ok(mut window)=self.window.lock(){*window=None;}self.records.clear_index_cache();if let Ok(mut headers)=self.headers.lock(){*headers=None;}if let Ok(mut summaries)=self.summaries.lock(){*summaries=None;}}
}
fn valid_name(name:&str,prefix:&str)->bool {name.strip_prefix(prefix).is_some_and(|hash|hash.len()==64&&hash.bytes().all(|byte|byte.is_ascii_hexdigit()))}

fn publish_records(records:&PackedRecords,rows:&[(String,Vec<u8>)])->std::io::Result<()> {
    match records.write_many(rows,None)? {
        dm_store::Commit::Applied=>Ok(()),
        dm_store::Commit::Conflict=>Err(std::io::Error::new(std::io::ErrorKind::WouldBlock,"invocation directory publication conflicted")),
    }
}
fn publish_owned_records(records:&PackedRecords,rows:&[(String,Vec<u8>)],dependencies:&BTreeMap<String,Vec<String>>)->std::io::Result<()> {
    match records.write_many_with_dependencies(rows,dependencies,None)? {
        dm_store::Commit::Applied=>Ok(()),
        dm_store::Commit::Conflict=>Err(std::io::Error::new(std::io::ErrorKind::WouldBlock,"invocation ownership publication conflicted")),
    }
}

impl InvocationHeader {
    pub(in crate::bootstrap) fn lower_bindings(&self)->LowerBindings {
        LowerBindings {current_proc_path:Some(self.path.clone()),current_type_path:self.bindings.current_type_path.clone(),parameters:self.params.iter().map(|p|p.name.clone()).collect(),parameter_type_flags:self.params.iter().map(|p|p.type_flags).collect(),parameter_value_sources:self.params.iter().map(|p|p.value_source).collect(),parameter_defaults:self.params.iter().map(|p|p.default.clone()).collect(),parameter_types:self.params.iter().filter_map(|p|p.type_path.as_ref().map(|ty|(p.name.clone(),ty.clone()))).collect(),fields:self.bindings.fields.iter().cloned().collect(),globals:self.bindings.globals.iter().cloned().collect(),field_types:self.bindings.field_types.iter().cloned().collect(),global_types:self.bindings.global_types.iter().cloned().collect(),global_procs:self.bindings.global_procs.iter().cloned().collect(),hidden_owner_fields:self.bindings.hidden_owner_fields.iter().cloned().collect(),..Default::default()}
    }
}
pub(in crate::bootstrap) struct InvocationView<'a> {plans:&'a [InvocationPlan],directory:Option<&'a InvocationDirectory>,fresh:Mutex<Option<(usize,Vec<Arc<InvocationSummary>>)>>,calls:std::sync::atomic::AtomicU64,helper_calls:std::sync::atomic::AtomicU64,projection_ns:std::sync::atomic::AtomicU64,before:[u64;5],before_packed:dm_store::PackedReadStats}
impl<'a> InvocationView<'a> {
    pub(in crate::bootstrap) fn new(plans:&'a [InvocationPlan],directory:Option<&'a InvocationDirectory>)->Self {Self {plans,directory,fresh:Mutex::new(None),calls:Default::default(),helper_calls:Default::default(),projection_ns:Default::default(),before:directory.map_or([0;5],|directory|directory.summary_stats.snapshot()),before_packed:directory.map_or_else(Default::default,|directory|directory.records.read_stats())}}
    /// Producer-owned sparse helper contract. Current manifests expose their
    /// authenticated index directly; old inline output derives it once.
    pub(in crate::bootstrap) fn helper_inventory(&self)->std::io::Result<std::borrow::Cow<'_,[(usize,Vec<usize>)]>>{
        if let Some(directory)=self.directory{return directory.manifest.helper_slots.as_deref().map(std::borrow::Cow::Borrowed).ok_or_else(||invalid("invocation helper producer slots missing"));}
        let mut slots=Vec::new();
        for ordinal in 0..self.len(){if self.helper(ordinal)?{let parameters=self.helper_parameters(ordinal)?;if !parameters.is_empty(){slots.push((ordinal,parameters));}}}
        Ok(std::borrow::Cow::Owned(slots))
    }
    /// Actual current static allocation output, preserved as the authenticated
    /// sparse manifest projection; never reconstructed from source/bindings.
    pub(in crate::bootstrap) fn publish_static_assignments(&self,queries:&mut crate::physical_projection::Queries,snapshot:&str)->Result<crate::physical_projection::DomainReceipt,String>{
        if let Some(directory)=self.directory{
            queries.publish_domain("scoped-statics",&directory.identity,directory.manifest.static_slots.iter().flat_map(|(ordinal,rows)|{
                let key=&directory.manifest.order[*ordinal];rows.iter().map(move |(name,id)|(super::super::range_recipe::static_locator(key,name),Some(*id)))
            }))
        }else{
            let mut occurrences=HashMap::<&str,u32>::new();let mut rows=Vec::new();let mut bytes=0usize;
            for plan in self.plans{
                let occurrence=occurrences.entry(plan.path.as_str()).or_default();let key=crate::ProcKey{path:plan.path.clone(),occurrence:*occurrence};*occurrence=occurrence.checked_add(1).ok_or("static allocation occurrence overflow")?;
                for(name,id)in &plan.static_ids{let locator=super::super::range_recipe::static_locator(&key,name);bytes=bytes.saturating_add(locator.len()+64);if bytes>16*1024*1024||rows.len()>=100256{return Err("static allocation projection exceeds bounds".into());}rows.push((locator,Some(*id)));}
            }
            queries.publish_domain("scoped-statics",snapshot,rows)
        }
    }
    pub(in crate::bootstrap) fn len(&self)->usize {self.directory.map_or(self.plans.len(),InvocationDirectory::len)}
    pub(in crate::bootstrap) fn private_frame_roster(&self)->Option<PrivateFrameRoster>{self.directory.and_then(|directory|directory.private_frame_roster())}
    pub(in crate::bootstrap) fn private_frames_identity(&self)->Option<[u8;32]>{self.directory.and_then(|directory|directory.private_frames_identity())}
    pub(in crate::bootstrap) fn order_identity(&self)->Option<[u8;32]>{self.directory.map(|directory|directory.manifest.order_digest.into_bytes())}
    pub(in crate::bootstrap) fn order(&self)->std::io::Result<Arc<[crate::ProcKey]>>{if let Some(directory)=self.directory{return Ok(directory.order());}let mut occurrences=HashMap::<String,u32>::new();let mut keys=Vec::with_capacity(self.plans.len());for plan in self.plans{let occurrence=occurrences.entry(plan.path.clone()).or_default();keys.push(crate::ProcKey{path:plan.path.clone(),occurrence:*occurrence});*occurrence=occurrence.checked_add(1).ok_or_else(||invalid("invocation occurrence overflow"))?;}Ok(keys.into())}
    pub(in crate::bootstrap) fn ordinal_lookup(&self,order:Arc<[crate::ProcKey]>)->std::io::Result<InvocationOrdinals>{
        if order.len()!=self.len(){return Err(invalid("invocation ordinal lookup extent"));}
        if let Some(directory)=self.directory{
            if !Arc::ptr_eq(&order,&directory.manifest.order){return Err(invalid("invocation ordinal lookup producer mismatch"));}
            if let Some(sorted)=&directory.manifest.private_order{return Ok(InvocationOrdinals{order,sorted:Some(Arc::clone(sorted)),_reservation:None});}
        }
        // Explicit compatibility route: bounded ordinal-only index. Oversized
        // legacy input stays exact with a demanded reverse scan, never absent.
        let bound=order.len().checked_mul(2*std::mem::size_of::<usize>()+1);
        let (sorted,reservation)=if bound.is_some_and(|bytes|bytes<=4*1024*1024){
            let account=Arc::new(dm_output::retained_memory::AllocationAccount::default());
            let reservation=account.reserve(bound.unwrap());
            let mut sorted:Vec<_>=(0..order.len()).collect();sorted.sort_unstable_by(|a,b|order[*a].cmp(&order[*b]));
            if sorted.windows(2).any(|pair|order[pair[0]]==order[pair[1]]){return Err(invalid("duplicate invocation key"));}
            (Some(sorted.into()),Some(reservation))
        }else{(None,None)};
        Ok(InvocationOrdinals{order,sorted,_reservation:reservation})
    }
    pub(in crate::bootstrap) fn helper(&self,index:usize)->std::io::Result<bool>{if let Some(directory)=self.directory{return directory.helper(index);}self.plans.get(index).map(|plan|!plan.helpers.is_empty()).ok_or_else(||invalid("invocation helper index"))}
    pub(in crate::bootstrap) fn frame(&self,index:usize)->std::io::Result<String>{if let Some(directory)=self.directory{return directory.frame(index);}self.plans.get(index).map(|plan|plan.frame_digest.clone()).ok_or_else(||invalid("invocation frame index"))}
    pub(in crate::bootstrap) fn range_identity(&self,start:usize,end:usize)->Option<[u8;32]>{self.directory.and_then(|directory|directory.range_identity(start,end))}
    pub(in crate::bootstrap) fn helper_parameters(&self,index:usize)->std::io::Result<Vec<usize>>{use std::sync::atomic::Ordering::Relaxed;self.helper_calls.fetch_add(1,Relaxed);if let Some(directory)=self.directory{return directory.helper_parameters(index);}let plan=self.plans.get(index).ok_or_else(||invalid("invocation helper query index"))?;Ok(plan.helpers.clone())}
    pub(in crate::bootstrap) fn summary(&self,index:usize)->std::io::Result<Arc<InvocationSummary>> {
        use std::sync::atomic::Ordering::Relaxed;self.calls.fetch_add(1,Relaxed);
        if let Some(directory)=self.directory{return directory.summary(index);}
        if index>=self.plans.len(){return Err(invalid("invocation summary index"));}
        let mut cache=self.fresh.lock().map_err(|_|invalid("invocation fresh summary cache poisoned"))?;
        if cache.as_ref().is_none_or(|(start,rows)|index<*start||index>=*start+rows.len()){
            let started=std::time::Instant::now();let start=index/512*512;let rows=self.plans[start..(start+512).min(self.plans.len())].iter().map(|plan|Arc::new(InvocationSummary::from(plan))).collect();*cache=Some((start,rows));self.projection_ns.fetch_add(started.elapsed().as_nanos() as u64,Relaxed);
        }
        Ok(Arc::clone(&cache.as_ref().unwrap().1[index-cache.as_ref().unwrap().0]))
    }
    pub(in crate::bootstrap) fn summary_range(&self,start:usize,end:usize)->std::io::Result<Vec<Arc<InvocationSummary>>> {
        if start>end||end>self.len()||end-start>WINDOW{return Err(std::io::Error::new(std::io::ErrorKind::InvalidInput,"invocation summary view window"));}
        if let Some(directory)=self.directory{return directory.summary_range(start,end);}
        let started=std::time::Instant::now();let rows:Vec<_>=self.plans[start..end].iter().map(|plan|Arc::new(InvocationSummary::from(plan))).collect();self.projection_ns.fetch_add(started.elapsed().as_nanos() as u64,std::sync::atomic::Ordering::Relaxed);
        *self.fresh.lock().map_err(|_|invalid("invocation fresh summary cache poisoned"))?=Some((start,rows.clone()));Ok(rows)
    }
    pub(in crate::bootstrap) fn descriptor_span(&self,start:usize,end:usize)->Option<DescriptorSpanIdentity>{
        if let Some(directory)=self.directory{return directory.descriptor_span(start,end);}
        if start>=end||end>self.len()||end-start>WINDOW{return None;}
        let (count,digest)=crate::descriptor_span::digest(self.plans[start..end].iter().map(|plan|(plan.authored_body_digest().unwrap_or(""),plan.frame_digest.as_str())))?;
        Some(DescriptorSpanIdentity{count,digest})
    }
    pub(in crate::bootstrap) fn body_digest(&self,index:usize)->Option<&str>{
        if let Some(directory)=self.directory{directory.body_digest(index)}else{self.plans.get(index)?.authored_body_digest()}
    }
    pub(in crate::bootstrap) fn header(&self,index:usize)->std::io::Result<Arc<InvocationHeader>> {if let Some(directory)=self.directory {directory.header(index)}else{self.plans.get(index).ok_or_else(||invalid("invocation view index")).and_then(|plan|InvocationHeader::required(plan).map(Arc::new))}}
    pub(in crate::bootstrap) fn overlays(&self)->std::io::Result<Vec<Arc<InvocationOverlay>>> {
        let mut intern=HashMap::<Arc<InvocationOverlay>,Arc<InvocationOverlay>>::new();let mut outputs=Vec::with_capacity(self.len());
        for index in 0..self.len(){let header=self.header(index)?;let shared=intern.entry(Arc::clone(&header.bindings)).or_insert_with(||Arc::clone(&header.bindings));outputs.push(Arc::clone(shared));}Ok(outputs)
    }
}

fn header_heap(rows:&[InvocationHeader])->usize {
    fn strings(rows:&Vec<String>)->usize {rows.capacity()*std::mem::size_of::<String>()+rows.iter().map(String::capacity).sum::<usize>()}
    fn pairs(rows:&Vec<(String,String)>)->usize {rows.capacity()*std::mem::size_of::<(String,String)>()+rows.iter().map(|(a,b)|a.capacity()+b.capacity()).sum::<usize>()}
    let mut bytes=rows.len()*(std::mem::size_of::<InvocationHeader>()+4*std::mem::size_of::<usize>());let mut values=HashSet::new();let mut overlays=HashSet::new();let mut authored=HashSet::new();
    for row in rows {
        if let Some(header)=&row.authored_header{if authored.insert(Arc::as_ptr(header) as usize){bytes+=header.retained_bytes();}}
        bytes+=row.path.capacity()+row.frame_digest.capacity()+row.declaration_identity.capacity()+row.params.capacity()*std::mem::size_of::<ParsedParameter>()+row.static_ids.capacity()*(std::mem::size_of::<(String,u32)>()+16)+row.static_ids.keys().map(String::capacity).sum::<usize>();
        for param in &row.params {bytes+=param.name.capacity()+param.type_path.as_ref().map_or(0,String::capacity)+param.source_expression.as_ref().map_or(0,String::capacity)+param.default.as_ref().map_or(0,String::capacity);}
        if values.insert(Arc::as_ptr(&row.metadata) as usize) {bytes+=std::mem::size_of::<ProcMetadata>()+16+row.metadata.name.as_ref().map_or(0,Vec::capacity)+row.metadata.description.as_ref().map_or(0,Vec::capacity)+row.metadata.category.as_ref().map_or(0,Vec::capacity);}
        if overlays.insert(Arc::as_ptr(&row.bindings) as usize) {let overlay=&row.bindings;bytes+=std::mem::size_of::<InvocationOverlay>()+16+overlay.current_type_path.as_ref().map_or(0,String::capacity)+strings(&overlay.fields)+strings(&overlay.globals)+strings(&overlay.global_procs)+strings(&overlay.hidden_owner_fields)+pairs(&overlay.field_types)+pairs(&overlay.global_types);}
    }bytes
}

fn summary_heap(rows:&[InvocationSummary])->usize {let mut seen=HashSet::new();let metadata=rows.iter().filter_map(|row|row.emission_metadata.as_ref()).filter(|value|seen.insert(Arc::as_ptr(value)as usize)).map(|value|std::mem::size_of::<ProcMetadata>()+32+value.name.as_ref().map_or(0,Vec::capacity)+value.description.as_ref().map_or(0,Vec::capacity)+value.category.as_ref().map_or(0,Vec::capacity)).sum::<usize>();metadata+rows.len()*(std::mem::size_of::<InvocationSummary>()+32)+rows.iter().map(|row|row.path.capacity()+row.frame_digest.capacity()+row.argument_sources.capacity()*std::mem::size_of::<usize>()+row.static_ids.capacity()*(std::mem::size_of::<(String,u32)>()+16)+row.static_ids.keys().map(String::capacity).sum::<usize>()).sum::<usize>()}

impl Drop for InvocationView<'_> {
    fn drop(&mut self) {
        if std::env::var_os("DM_BUILD_TRACE").is_none(){return;}
        use std::sync::atomic::Ordering::Relaxed;
        let now=self.directory.map_or([0;5],|directory|directory.summary_stats.snapshot());
        let delta:Vec<_>=now.iter().zip(self.before).map(|(now,before)|now.saturating_sub(before)).collect();
        eprintln!("DM_BUILD_TRACE invocation summary view: helper_queries={} calls={} read_batches={} read_bytes={} read_seconds={:.3} hash_seconds={:.3} decode_seconds={:.3} fresh_projection_seconds={:.3}",self.helper_calls.load(Relaxed),self.calls.load(Relaxed),delta[0],delta[1],delta[2] as f64/1e9,delta[3] as f64/1e9,delta[4] as f64/1e9,self.projection_ns.load(Relaxed) as f64/1e9);
        if let Some(directory)=self.directory {
            let now=directory.records.read_stats();let before=&self.before_packed;
            eprintln!("DM_BUILD_TRACE invocation packed reads: calls={} records={} pages={} cached_pages={} decoded_hits={} decoded_bytes={} physical_bytes={} requested_bytes={} locator_seconds={:.3} read_seconds={:.3} verification_seconds={:.3}",
                now.calls.saturating_sub(before.calls),now.records.saturating_sub(before.records),now.pages.saturating_sub(before.pages),now.cached_pages.saturating_sub(before.cached_pages),now.decoded_hits.saturating_sub(before.decoded_hits),now.decoded_bytes.saturating_sub(before.decoded_bytes),now.physical_bytes.saturating_sub(before.physical_bytes),now.requested_bytes.saturating_sub(before.requested_bytes),now.locator_ns.saturating_sub(before.locator_ns) as f64/1e9,now.read_ns.saturating_sub(before.read_ns) as f64/1e9,now.verification_ns.saturating_sub(before.verification_ns) as f64/1e9);
        }
    }
}

fn summary_row_heap(row:&InvocationSummary)->usize{std::mem::size_of::<InvocationSummary>()+32+row.path.capacity()+row.frame_digest.capacity()+row.argument_sources.capacity()*std::mem::size_of::<usize>()+row.static_ids.capacity()*(std::mem::size_of::<(String,u32)>()+16)+row.static_ids.keys().map(String::capacity).sum::<usize>()}
