//! Physical images with fallible addressed list objects. No logical Dmb is
//! exposed until all actual lists have been explicitly materialized.
use byond_dmb::dmb::{Dmb,ListWords,ChunkedDmb,DmbWireCache,WireListSource,ListReferenceIdentity,ListReferenceIdentityKind,ReferenceValidatedImage,Class,Proc,Variable,WireRecordSource};
use serde::{Serialize,Deserialize};
use sha2::{Digest,Sha256};
use std::{collections::{BTreeMap,HashMap,HashSet,VecDeque},io,ops::Range,path::{Path,PathBuf},sync::{Arc,Mutex}};
use crate::retained_memory::{AccountedMutex,AllocationAccount,AllocationReservation,RetainedSize};
// Borrowed relocation identities retain payload and effect fields. Transport
// Store/namespace ownership locators remain in manifests, outside this proof.
fn validate_binding_source(source:&crate::typed_pages::PageSource,store:&dm_store::Store,typed:bool)->io::Result<()> {
 if source.database!=store.database_path() || (!typed&&source.namespace!="owned-wire-list-object-v1") {return Err(crate::source_error::required(invalid("payload parent source binding")));}
 if source.namespace.len()>128{return Err(crate::source_error::required(invalid("payload namespace bound")));}Ok(())
}
fn bind_payload_source_window(pending:&mut Vec<(&mut crate::typed_pages::PageSource,String)>,store:&dm_store::Store)->io::Result<()> {
 if pending.is_empty(){return Ok(());}
 if pending.iter().any(|(_,digest)|digest.len()!=64||!digest.bytes().all(|byte|byte.is_ascii_hexdigit())){return Err(crate::source_error::required(invalid("payload binding digest framing")));}
 let mut keys:Vec<_>=pending.iter().map(|(source,digest)|source.key(digest)).collect();keys.sort();keys.dedup();
 let observed=store.witness_many(&keys,BUDGET,None).map_err(crate::source_error::required)?;
 if observed.len()!=keys.len()||observed.iter().zip(&keys).any(|(row,key)|row.key!=*key||row.value_digest.as_deref()!=Some(key.name.as_str())){return Err(crate::source_error::required(invalid("payload binding source SHA")));}
 let pins=store.pin_named_roots(&observed,None).map_err(crate::source_error::required)?;
 if pins.len()!=keys.len(){return Err(crate::source_error::required(invalid("payload binding pin count")));}
 for (source,digest) in pending.drain(..){let index=keys.binary_search(&source.key(&digest)).map_err(|_|invalid("payload binding key missing"))?;source.pin=Some(pins[index].clone());source.store=Some(store.clone());}Ok(())
}
struct RelocationCode<'a>(&'a VerifiedCodeHandle);
impl Serialize for RelocationCode<'_>{
 fn serialize<S:serde::Serializer>(&self,serializer:S)->Result<S::Ok,S::Error>{let row=self.0;(&row.digest,row.words,row.width,&row.projection).serialize(serializer)}
}
struct RelocationPages<'a>(&'a [crate::typed_table::PageSliceRef]);
impl Serialize for RelocationPages<'_>{
 fn serialize<S:serde::Serializer>(&self,serializer:S)->Result<S::Ok,S::Error>{use serde::ser::SerializeSeq;let mut sequence=serializer.serialize_seq(Some(self.0.len()))?;for row in self.0{let page=&row.page;sequence.serialize_element(&(&page.digest,page.rows,page.encoded_bytes,page.resident_bytes,row.start,row.end))?;}sequence.end()}
}
struct RelocationLists<'a>(&'a [SnapshotList]);
impl Serialize for RelocationLists<'_>{
 fn serialize<S:serde::Serializer>(&self,serializer:S)->Result<S::Ok,S::Error>{use serde::ser::SerializeSeq;let mut sequence=serializer.serialize_seq(Some(self.0.len()))?;for row in self.0{match row{SnapshotList::Resident(words)=>sequence.serialize_element(&(0u8,words))?,SnapshotList::Addressed(handle)=>sequence.serialize_element(&(1u8,RelocationCode(handle)))?}}sequence.end()}
}
struct RelocationPatches<'a>(&'a [OwnerListPatch]);
impl Serialize for RelocationPatches<'_>{
 fn serialize<S:serde::Serializer>(&self,serializer:S)->Result<S::Ok,S::Error>{use serde::ser::SerializeSeq;let mut sequence=serializer.serialize_seq(Some(self.0.len()))?;for row in self.0{sequence.serialize_element(&(row.id,row.before_len,row.before_digest,row.prepend,&row.words,row.variable_pairs,&row.before_identity,row.before_source.as_ref().map(RelocationCode)))?;}sequence.end()}
}
impl PhysicalRange{
 pub(crate) fn serialize_relocation_content<S:serde::Serializer>(&self,serializer:S)->Result<S::Ok,S::Error>{
  (&self.attachments,RelocationPatches(&self.patches),self.start,self.end,RelocationPages(&self.procs),RelocationPages(&self.variables),RelocationLists(&self.lists),&self.strings,&self.references,&self.instances).serialize(serializer)
 }
}
const WINDOW:usize=1024;
const ROW_WINDOW:usize=4096;
const BUDGET:usize=8*1024*1024;
fn invalid(message:&'static str)->io::Error {io::Error::new(io::ErrorKind::InvalidData,message)}
fn object_identity(hex:&str)->io::Result<dm_store::Digest256> {
    if hex.len()!=64{return Err(invalid("wire object SHA length invalid"));}
    let mut bytes=[0u8;32];
    for (slot,pair) in bytes.iter_mut().zip(hex.as_bytes().chunks_exact(2)) {
        let digit=|byte:u8|->io::Result<u8>{match byte {b'0'..=b'9'=>Ok(byte-b'0'),b'a'..=b'f'=>Ok(byte-b'a'+10),b'A'..=b'F'=>Ok(byte-b'A'+10),_=>Err(invalid("wire object SHA character invalid"))}};
        *slot=(digit(pair[0])?<<4)|digit(pair[1])?;
    }
    Ok(dm_store::Digest256::new(bytes))
}
#[derive(Clone,Serialize,Deserialize)]
pub struct VerifiedCodeHandle {digest:String,words:usize,width:usize, projection:Option<Arc<SparseCodeProjection>>,source:Option<crate::typed_pages::PageSource>}
const MAX_PROJECTION_SITES:usize=8192;
/// Byte identities and symbolic plans are disjoint cache/publication domains.
#[derive(Clone,Debug,Eq,PartialEq,Hash)]
pub enum CodeArtifactIdentity<'a> {RawBytesSHA(&'a str),ProjectedPlanIdentity(&'a str)}
fn projection_digest(base:&str,words:usize,width:usize,sites:&[crate::wire_relocation::RelocationSite])->[u8;32] {
    let mut hash=Sha256::new();hash.update(b"wire-projected-plan-v2");hash.update(base.as_bytes());hash.update((words as u64).to_le_bytes());hash.update((width as u64).to_le_bytes());
    for site in sites {hash.update(site.offset().to_le_bytes());hash.update(site.count().to_le_bytes());let (old,new)=site.values();hash.update(old.to_le_bytes());hash.update(new.to_le_bytes());match site{crate::wire_relocation::RelocationSite::Direct{..}=>hash.update([0,0]),crate::wire_relocation::RelocationSite::Tagged{tag,..}=>hash.update([1,*tag])};}
    hash.finalize().into()
}
fn projection_identity(base:&str,words:usize,width:usize,sites:&[crate::wire_relocation::RelocationSite])->String{let digest=projection_digest(base,words,width,sites);let mut value=String::with_capacity(82);value.push_str("projected-plan-v2:");for byte in digest{std::fmt::Write::write_fmt(&mut value,format_args!("{byte:02x}")).expect("String formatting");}value}
#[derive(Serialize,Deserialize)]
struct SparseCodeProjection {#[serde(skip)]source_lease:Option<Arc<AllocationReservation>>,#[serde(skip)]identity:std::sync::OnceLock<(usize,usize,[u8;32])>,version:u8,base_digest:String,#[serde(deserialize_with="decode_projection_sites")] sites:Vec<crate::wire_relocation::RelocationSite>, base_words:usize,#[serde(deserialize_with="decode_extension_words")] prefix:Vec<u32>,#[serde(deserialize_with="decode_extension_words")] suffix:Vec<u32>}
// Cache state is neither serialized nor part of recipe equality. A deep clone
// starts empty, so future changes to owned fields cannot inherit stale proof.
impl Clone for SparseCodeProjection{fn clone(&self)->Self{Self{source_lease:None,version:self.version,base_digest:self.base_digest.clone(),sites:self.sites.clone(),base_words:self.base_words,prefix:self.prefix.clone(),suffix:self.suffix.clone(),identity:Default::default()}}}
impl PartialEq for SparseCodeProjection{fn eq(&self,other:&Self)->bool{self.version==other.version&&self.base_digest==other.base_digest&&self.sites==other.sites&&self.base_words==other.base_words&&self.prefix==other.prefix&&self.suffix==other.suffix}}
impl Eq for SparseCodeProjection{}
impl SparseCodeProjection{
 fn matches_identity(&self,value:&str,words:usize,width:usize)->bool{
  let Some(hex)=value.strip_prefix("projected-plan-v2:")else{return false;};
  if hex.len()!=64||!hex.bytes().all(|byte|byte.is_ascii_digit()||(b'a'..=b'f').contains(&byte)){return false;}
  let Ok(actual)=object_identity(hex)else{return false;};
  let cached=self.identity.get_or_init(||(words,width,projection_digest(&self.base_digest,words,width,&self.sites)));
  let expected=if cached.0==words&&cached.1==width{cached.2}else{projection_digest(&self.base_digest,words,width,&self.sites)};
  actual.as_bytes()==&expected
 }
}
fn decode_projection_sites<'de,D:serde::Deserializer<'de>>(deserializer:D)->Result<Vec<crate::wire_relocation::RelocationSite>,D::Error> {
 struct Sites;impl<'de> serde::de::Visitor<'de> for Sites {type Value=Vec<crate::wire_relocation::RelocationSite>;
  fn expecting(&self,f:&mut std::fmt::Formatter)->std::fmt::Result {write!(f,"bounded sparse code sites")}
  fn visit_seq<A:serde::de::SeqAccess<'de>>(self,mut seq:A)->Result<Self::Value,A::Error>{let mut sites=Vec::with_capacity(seq.size_hint().unwrap_or(0).min(MAX_PROJECTION_SITES));while let Some(site)=seq.next_element()? {if sites.len()>=MAX_PROJECTION_SITES{return Err(serde::de::Error::custom("sparse code site bound exceeded"));}sites.push(site);}Ok(sites)}
 }deserializer.deserialize_seq(Sites)
}
fn decode_extension_words<'de,D:serde::Deserializer<'de>>(deserializer:D)->Result<Vec<u32>,D::Error>{
 struct Words;impl<'de> serde::de::Visitor<'de> for Words{type Value=Vec<u32>;fn expecting(&self,f:&mut std::fmt::Formatter)->std::fmt::Result{write!(f,"bounded list extension words")}fn visit_seq<A:serde::de::SeqAccess<'de>>(self,mut seq:A)->Result<Self::Value,A::Error>{let mut words=Vec::with_capacity(seq.size_hint().unwrap_or(0).min(u16::MAX as usize));while words.len()<u16::MAX as usize{match seq.next_element()?{Some(word)=>words.push(word),None=>return Ok(words)}}if seq.next_element::<serde::de::IgnoredAny>()?.is_some(){return Err(serde::de::Error::custom("list extension word bound"));}Ok(words)}}deserializer.deserialize_seq(Words)
}
fn extension_digest(recipe:&SparseCodeProjection,words:usize,width:usize)->[u8;32]{
 let mut hash=Sha256::new();hash.update(b"wire-list-extension-v3");hash.update(projection_digest(&recipe.base_digest,recipe.base_words,width,&recipe.sites));hash.update((words as u64).to_le_bytes());for values in [&recipe.prefix,&recipe.suffix]{hash.update((values.len() as u64).to_le_bytes());for word in values{hash.update(word.to_le_bytes());}}hash.finalize().into()
}
fn extension_identity(recipe:&SparseCodeProjection,words:usize,width:usize)->String{let digest=recipe.identity.get_or_init(||(words,width,extension_digest(recipe,words,width)));let bytes=if digest.0==words&&digest.1==width{digest.2}else{extension_digest(recipe,words,width)};let mut value=String::from("extended-plan-v3:");for byte in bytes{std::fmt::Write::write_fmt(&mut value,format_args!("{byte:02x}")).expect("String formatting");}value}
impl VerifiedCodeHandle {
    /// Opaque artifact key. Deferred plans use an explicit tagged identity;
    /// callers requiring an encoded-byte SHA must use byte_digest().
    pub fn digest(&self)->&str {&self.digest}
    pub fn artifact_identity(&self)->CodeArtifactIdentity<'_> {if self.projection.as_ref().is_some_and(|recipe|matches!(recipe.version,2|3)){CodeArtifactIdentity::ProjectedPlanIdentity(&self.digest)}else{CodeArtifactIdentity::RawBytesSHA(&self.digest)}}
    pub fn byte_digest(&self)->Option<&str> {match self.artifact_identity(){CodeArtifactIdentity::RawBytesSHA(digest)=>Some(digest),CodeArtifactIdentity::ProjectedPlanIdentity(_)=>None}}
    pub(crate) fn attach_source_lease(&mut self,lease:Arc<AllocationReservation>){if let Some(recipe)=&mut self.projection{Arc::make_mut(recipe).source_lease=Some(lease);}}
    pub fn bind_payload_source(&mut self,store:&dm_store::Store)->io::Result<()> {let account=Arc::new(AllocationAccount::default());let _scratch=account.try_reserve(1024*1024,1024*1024).ok_or_else(||io::Error::new(io::ErrorKind::Unsupported,"payload binding workspace"))?;let digest=self.base_handle().digest;if let Some(source)=&mut self.source{validate_binding_source(source,store,false)?;bind_payload_source_window(&mut vec![(source,digest)],store)?;}Ok(())}
    pub fn bind_payload_source_with_ownership(&mut self,store:&dm_store::Store,ownership:Arc<dm_store::ProducerStage>)->io::Result<()>{if self.source.is_none(){return Err(io::Error::new(io::ErrorKind::Unsupported,"unowned code artifact compatibility"));}self.bind_payload_source(store)?;if let Some(source)=&mut self.source{source.stage=Some(ownership.as_ref().clone());}Ok(())}
    pub(crate) fn bind_payload_source_pinned(&mut self,store:&dm_store::Store,pin:&dm_store::RootPin)->io::Result<()>{if let Some(source)=&mut self.source{if source.database!=store.database_path()||source.namespace!="owned-wire-list-object-v1"{return Err(invalid("code parent source policy"));}source.store=Some(store.clone());source.pin=Some(pin.clone());}Ok(())}
    pub fn adopt_payload(&mut self,store:&dm_store::Store,stage:&dm_store::ProducerStage,code:Option<&CodeObjectStore>)->io::Result<dm_store::Key>{
      let base=self.base_handle();let key=dm_store::Key::new("owned-wire-list-object-v1",base.digest());
      if let Some(source)=&base.source{if source.namespace!="owned-wire-list-object-v1"||source.store.as_ref().is_none_or(|old|old.database_path()!=source.database){return Err(crate::source_error::required(invalid("code source producer policy")));}}
      if let Some(source)=&base.source{if source.store.as_ref().is_some_and(|old|old.same_store(store)){let witnesses=store.witness_many(std::slice::from_ref(&key),BUDGET,None).map_err(crate::source_error::required)?;if witnesses.iter().any(|row|row.value_digest.as_deref()!=Some(base.digest())){return Err(crate::source_error::required(invalid("owned code payload missing or changed")));}if stage.retain_named(&witnesses,None)?!=dm_store::Commit::Applied{return Err(io::Error::new(io::ErrorKind::WouldBlock,"code payload handoff conflict"));}self.source=base.source;return Ok(key);}}
      let bytes:Arc<[u8]>=if let Some(source)=&base.source{let old=source.store.as_ref().filter(|old|old.database_path()==source.database).ok_or_else(||crate::source_error::required(invalid("code source producer unavailable")))?;let old_key=source.key(base.digest());let witness=old.witness_many(std::slice::from_ref(&old_key),BUDGET,None).map_err(crate::source_error::required)?.pop().ok_or_else(||crate::source_error::required(invalid("code source witness")))?;if witness.value_digest.as_deref()!=Some(base.digest()){return Err(crate::source_error::required(invalid("code source digest")));}let _pin=old.pin_named_root(&witness,None).map_err(crate::source_error::required)?;old.read_many_bounded(&[old_key],BUDGET,BUDGET,None).map_err(crate::source_error::required)?.values.pop().flatten().ok_or_else(||crate::source_error::required(invalid("code source payload missing")))?.into()}else{let code=code.ok_or_else(||io::Error::new(io::ErrorKind::Unsupported,"code source producer unavailable"))?;code.restore(&base).map_err(crate::source_error::required)?};validate_bytes(&base,&bytes).map_err(crate::source_error::required)?;
      if stage.write_named_owned(&[dm_store::Change::Put(key.clone(),bytes.to_vec())],&std::collections::BTreeMap::new(),None)?!=dm_store::Commit::Applied{return Err(io::Error::new(io::ErrorKind::WouldBlock,"code payload adoption conflict"));}
      self.source=Some(crate::typed_pages::PageSource{database:store.database_path().to_owned(),namespace:"owned-wire-list-object-v1".into(),store:Some(store.clone()),pin:None,stage:Some(stage.clone())});Ok(key)
    }
    // A large valid projection recipe can exceed directory metadata limits.
    // Publish its authenticated rendered bytes instead; the directory bounds stay fixed.
    pub(crate) fn materialize_snapshot_payload(&self,store:&dm_store::Store,stage:&dm_store::ProducerStage,code:&CodeObjectStore)->io::Result<Self> {
      if !self.valid()||self.projection.is_none(){return Err(invalid("snapshot materialization handle"));}
      let account=Arc::new(AllocationAccount::default());
      let allowance=(2+self.words*self.width).saturating_mul(4).saturating_add(store.database_path().as_os_str().len()*8+4096);
      let _scratch=account.try_reserve(allowance,BUDGET).ok_or_else(||io::Error::new(io::ErrorKind::Unsupported,"snapshot materialization workspace"))?;
      let bytes=code.restore(self)?;
      validate_bytes(self,&bytes)?;
      let digest=format!("{:x}",Sha256::digest(&bytes));
      let key=dm_store::Key::new("owned-wire-list-object-v1",&digest);
      if stage.write_named_borrowed(&[(&key,bytes.as_ref())],&std::collections::BTreeMap::new(),None)?!=dm_store::Commit::Applied{return Err(io::Error::new(io::ErrorKind::WouldBlock,"snapshot materialization conflict"));}
      Ok(Self{digest,words:self.words,width:self.width,projection:None,source:Some(crate::typed_pages::PageSource{database:store.database_path().to_owned(),namespace:"owned-wire-list-object-v1".into(),store:Some(store.clone()),pin:None,stage:Some(stage.clone())})})
    }
    pub fn word_count(&self)->usize {self.words}
    pub fn object_width(&self)->usize {self.width}
    pub fn resident_bytes(&self)->usize {self.source.as_ref().map_or(0,|source|source.database.as_os_str().len()*4+source.namespace.capacity()+128)+self.digest.capacity()+self.projection.as_ref().map_or(0,|recipe|std::mem::size_of::<SparseCodeProjection>()+if recipe.source_lease.is_some(){64}else{0}+recipe.base_digest.capacity()+recipe.sites.capacity()*std::mem::size_of::<crate::wire_relocation::RelocationSite>()+(recipe.prefix.capacity()+recipe.suffix.capacity())*4+if recipe.source_lease.is_some(){64}else{0})}
    fn base_handle(&self)->Self {Self {source:self.source.clone(),digest:self.projection.as_ref().map_or_else(||self.digest.clone(),|recipe|recipe.base_digest.clone()),words:self.projection.as_ref().filter(|recipe|recipe.version==3).map_or(self.words,|recipe|recipe.base_words),width:self.width,projection:None}}
    pub(crate) fn valid(&self)->bool {
        let hex=|value:&str|value.len()==64&&value.bytes().all(|c|c.is_ascii_hexdigit());
        if self.words>u16::MAX as usize||!matches!(self.width,2|4){return false;}
        match &self.projection {
            None=>hex(&self.digest),
            Some(recipe)=>hex(&recipe.base_digest)&&recipe.sites.len()<=MAX_PROJECTION_SITES&&match recipe.version {
                2=>recipe.base_words==0&&recipe.prefix.is_empty()&&recipe.suffix.is_empty()&&recipe.matches_identity(&self.digest,self.words,self.width),
                3=>recipe.base_words.checked_add(recipe.prefix.len()).and_then(|n|n.checked_add(recipe.suffix.len()))==Some(self.words)&&recipe.prefix.iter().chain(&recipe.suffix).all(|word|self.width==4||*word<=u16::MAX as u32)&&extension_identity(recipe,self.words,self.width)==self.digest&&crate::wire_relocation::RelocationPlan::new(&self.base_handle(),recipe.sites.clone()).is_ok(),
                _=>false,
            },
        }
    }
}
/// Publication-local receipts: never persisted or reused across target stages.
pub struct CodePayloadAdopter{receipts:BTreeMap<String,(dm_store::Store,String,usize,usize)>,account:Arc<AllocationAccount>,leases:Vec<AllocationReservation>,pub(crate) adopted:usize,pub(crate) reused:usize,pub(crate) batches:usize}
impl Default for CodePayloadAdopter{fn default()->Self{Self{receipts:Default::default(),account:Default::default(),leases:Vec::new(),adopted:0,reused:0,batches:0}}}
impl CodePayloadAdopter{
 pub(crate) fn with_account(account:Arc<AllocationAccount>)->Self{Self{account,..Default::default()}}
 pub fn adopt(&mut self,rows:&mut [VerifiedCodeHandle],target:&dm_store::Store,stage:&dm_store::ProducerStage,code:Option<&CodeObjectStore>)->io::Result<Vec<dm_store::Key>>{
  const LIMIT:usize=1024*1024;
  if rows.len()>64||rows.iter().any(|row|!row.valid()){return Err(invalid("code adoption window"));}
  let metadata=rows.iter().map(|row|target.database_path().as_os_str().len()*8+row.source.as_ref().map_or(512,|source|source.database.as_os_str().len()*8+source.namespace.len()*4+1024)).sum::<usize>();
  let _scratch=self.account.try_reserve(3*LIMIT+metadata+64*2048,8*LIMIT).ok_or_else(||io::Error::new(io::ErrorKind::Unsupported,"code adoption workspace budget"))?;
  let bases=rows.iter().map(VerifiedCodeHandle::base_handle).collect::<Vec<_>>();
  let origin=|base:&VerifiedCodeHandle|->io::Result<(dm_store::Store,String)>{if let Some(source)=&base.source{let store=source.store.as_ref().filter(|store|store.database_path()==source.database).ok_or_else(||crate::source_error::required(invalid("code source producer unavailable")))?;if source.namespace!="owned-wire-list-object-v1"{return Err(crate::source_error::required(invalid("code source producer policy")));}Ok((store.clone(),source.namespace.clone()))}else{let code=code.ok_or_else(||io::Error::new(io::ErrorKind::Unsupported,"code source producer unavailable"))?;Ok((code.store.clone(),"raw-code-producer-v2".into()))}};
  // Adoption order is independent of emitted list order. Group this bounded
  // window by actual producer, so interleaved owned/raw sources do not force
  // tiny transactions. Keep original order within each producer group.
  let mut producers=Vec::<(dm_store::Store,String)>::new();
  let mut grouped=Vec::with_capacity(bases.len());
  for base in bases{
   let (source,namespace)=origin(&base)?;
   let group=match producers.iter().position(|(store,kind)|store.same_store(&source)&&kind==&namespace){
    Some(index)=>index,
    None=>{let index=producers.len();producers.push((source,namespace));index},
   };
   if let Some((accepted,kind,words,width))=self.receipts.get(base.digest()){
    if accepted.same_store(&producers[group].0)&&kind==&producers[group].1{
     if *words!=base.words||*width!=base.width{return Err(invalid("code receipt shape"));}
     self.reused+=1;continue;
    }
   }
   grouped.push((group,base));
  }
  grouped.sort_by(|(left_group,left),(right_group,right)|left_group.cmp(right_group).then_with(||left.digest.cmp(&right.digest)));
  let bases=grouped.into_iter().map(|(_,base)|base).collect::<Vec<_>>();
  let mut at=0;
  while at<bases.len(){let base=&bases[at];let (source,namespace)=origin(base)?;
   if let Some((accepted,kind,words,width))=self.receipts.get(base.digest()){if accepted.same_store(&source)&&kind==&namespace{if *words!=base.words||*width!=base.width{return Err(invalid("code receipt shape"));}self.reused+=1;at+=1;continue;}}
   let local=base.source.is_some()&&source.same_store(target);let mut indices=Vec::<usize>::new();let mut extent=0usize;let mut end=at;
   while end<bases.len(){let row=&bases[end];let (candidate,kind)=origin(row)?;if !candidate.same_store(&source)||kind!=namespace{break;}
    if let Some(&first)=indices.iter().find(|&&index|bases[index].digest==row.digest){if bases[first].words!=row.words||bases[first].width!=row.width{return Err(invalid("code duplicate adoption shape"));}}else{let cost=2+row.words*row.width+32;if !indices.is_empty()&&extent.saturating_add(cost)>LIMIT{break;}extent=extent.saturating_add(cost);indices.push(end);}end+=1;
   }
   let keys=indices.iter().map(|&index|dm_store::Key::new("owned-wire-list-object-v1",bases[index].digest())).collect::<Vec<_>>();
   // Owned sources are acquired as one exact HEAD/pin window before reading.
   let pins=if bases[at].source.is_some(){let observed=source.witness_many(&keys,LIMIT,None).map_err(crate::source_error::required)?;if observed.len()!=keys.len()||observed.iter().zip(&keys).any(|(row,key)|row.value_digest.as_deref()!=Some(key.name.as_str())){return Err(crate::source_error::required(invalid("code adoption source SHA")));}let pins=source.pin_named_roots(&observed,None).map_err(crate::source_error::required)?;if local&&stage.retain_named(&observed,None)?!=dm_store::Commit::Applied{return Err(io::Error::new(io::ErrorKind::WouldBlock,"code adoption handoff conflict"));}Some(pins)}else{None};
   if !local{
    let values=if bases[at].source.is_some(){source.read_many_bounded(&keys,LIMIT,extent,None).map_err(crate::source_error::required)?.values.into_iter().map(|bytes|bytes.ok_or_else(||crate::source_error::required(invalid("code adoption payload missing")))).collect::<io::Result<Vec<_>>>()?}else{
     let handles=indices.iter().map(|&index|bases[index].clone()).collect::<Vec<_>>();let window=code.unwrap().read_owned(&handles).map_err(crate::source_error::required)?;handles.iter().map(|handle|window.rows.get(handle.digest()).map(|bytes|bytes.to_vec()).ok_or_else(||crate::source_error::required(invalid("code producer payload missing")))).collect::<io::Result<Vec<_>>>()?
    };
    if values.len()!=keys.len(){return Err(crate::source_error::required(invalid("code adoption batch extent")));}
    let mut changes=Vec::with_capacity(keys.len());for ((&index,key),bytes)in indices.iter().zip(&keys).zip(values){validate_bytes(&bases[index],&bytes).map_err(crate::source_error::required)?;if format!("{:x}",Sha256::digest(&bytes))!=bases[index].digest{return Err(crate::source_error::required(invalid("code adoption payload SHA")));}changes.push(dm_store::Change::Put(key.clone(),bytes));}
    if stage.write_named_owned(&changes,&BTreeMap::new(),None)?!=dm_store::Commit::Applied{return Err(io::Error::new(io::ErrorKind::WouldBlock,"code adoption publication conflict"));}self.adopted+=keys.len();self.batches+=1;
   }
   for &index in &indices{let base=&bases[index];if self.receipts.len()<2048&&!self.receipts.contains_key(base.digest()){let charge=512+source.database_path().as_os_str().len()*4+namespace.len()*2;if let Some(lease)=self.account.try_reserve(charge,8*LIMIT){self.receipts.insert(base.digest.clone(),(source.clone(),namespace.clone(),base.words,base.width));self.leases.push(lease);}}}
   self.reused+=end-at-indices.len();drop(pins);at=end;
  }
  let keys=rows.iter().map(|row|dm_store::Key::new("owned-wire-list-object-v1",row.base_handle().digest())).collect();
  for row in rows{row.source=Some(crate::typed_pages::PageSource{database:target.database_path().to_owned(),namespace:"owned-wire-list-object-v1".into(),store:Some(target.clone()),pin:None,stage:Some(stage.clone())});}Ok(keys)
 }
}

#[derive(Clone)]
pub enum ListObject {Resident(ListWords),Addressed(VerifiedCodeHandle)}
#[derive(Default)]
struct ReadWindow {rows:HashMap<String,Arc<[u8]>>,projections:HashMap<String,Vec<Arc<SparseCodeProjection>>>,bytes:usize}
enum FacetSource{Raw{base:VerifiedCodeHandle,bytes:Arc<[u8]>},Parent{witness:dm_store::ReadWitness,_pin:dm_store::RootPin}}
impl FacetSource{fn retained_bytes(&self)->usize{match self{Self::Raw{base,bytes}=>base.resident_bytes()+bytes.len()+32,Self::Parent{witness,_pin}=>witness.key.namespace.capacity()+witness.key.name.capacity()+witness.value_digest.as_ref().map_or(0,String::capacity)+_pin.retained_bytes()}}}
struct PendingFacet{key:dm_store::Key,payload:Vec<u8>,source:FacetSource}
#[derive(Default)]
struct PendingWrites {rows:Vec<dm_store::Change>,facets:Vec<PendingFacet>,bytes:usize,indices:HashMap<String,usize>}
// Inclusive conservative footprint: repeated Arc aliases remain charged rather
// than requiring allocation/IO during a producer unlock. Existing admission
// bounds cap raw bytes, recipes and row counts; this covers capacities and an
// in-flight replacement too, without increasing any actual cache limit.
fn code_container_mutation_bound()->usize {BUDGET*4+ROW_WINDOW*1024}
impl RetainedSize for ReadWindow {
 fn retained_size(&self)->usize {
  self.rows.capacity()*(std::mem::size_of::<(String,Arc<[u8]>)>()+16)
   +self.rows.iter().map(|(key,bytes)|key.capacity()+bytes.len()+32).sum::<usize>()
   +self.projections.capacity()*(std::mem::size_of::<(String,Vec<Arc<SparseCodeProjection>>)>()+16)
   +self.projections.iter().map(|(key,recipes)|key.capacity()+recipes.capacity()*std::mem::size_of::<Arc<SparseCodeProjection>>()
    +recipes.iter().map(|recipe|std::mem::size_of::<SparseCodeProjection>()+32+recipe.base_digest.capacity()+recipe.sites.capacity()*std::mem::size_of::<crate::wire_relocation::RelocationSite>()+(recipe.prefix.capacity()+recipe.suffix.capacity())*4+if recipe.source_lease.is_some(){64}else{0}).sum::<usize>()).sum::<usize>()
 }
 fn mutation_bound(&self)->usize {code_container_mutation_bound()}
}
impl RetainedSize for PendingWrites {
 fn retained_size(&self)->usize {
  self.rows.capacity()*std::mem::size_of::<dm_store::Change>()
   +self.rows.iter().map(|change|match change {
    dm_store::Change::Put(key,bytes)=>key.namespace.capacity()+key.name.capacity()+bytes.capacity(),
    dm_store::Change::Delete(key)=>key.namespace.capacity()+key.name.capacity(),
   }).sum::<usize>()
   +self.facets.capacity()*std::mem::size_of::<PendingFacet>()+self.facets.iter().map(|row|row.key.namespace.capacity()+row.key.name.capacity()+row.payload.capacity()+row.source.retained_bytes()).sum::<usize>()
   +self.indices.capacity()*(std::mem::size_of::<(String,usize)>()+16)+self.indices.keys().map(String::capacity).sum::<usize>()
 }
 fn mutation_bound(&self)->usize {code_container_mutation_bound()}
}
struct VerifiedHandles(Vec<VerifiedCodeHandle>);
impl std::ops::Deref for VerifiedHandles { type Target = Vec<VerifiedCodeHandle>; fn deref(&self)->&Self::Target { &self.0 } }
impl std::ops::DerefMut for VerifiedHandles { fn deref_mut(&mut self)->&mut Self::Target { &mut self.0 } }
impl RetainedSize for VerifiedHandles {
 fn retained_size(&self)->usize {self.capacity()*std::mem::size_of::<VerifiedCodeHandle>()+self.iter().map(|handle|handle.resident_bytes()+if handle.projection.is_some(){32}else{0}).sum::<usize>()}
 fn mutation_bound(&self)->usize {code_container_mutation_bound()}
}
// One bounded immutable payload arena for every compiler session/worktree.
// Entries enter only after SHA address binding, never from shape checks alone.
const PAYLOAD_ARENA_LIMIT:usize=64*1024*1024;
// Avoid spending more on unique metadata keys than on their useful payloads.
// Empty lists remain admitted because locals/args reuse that exact object.
const PAYLOAD_ARENA_MIN_BYTES:usize=128;
#[derive(Default)]
struct PayloadArena {rows:HashMap<(Arc<PathBuf>,String),Arc<[u8]>>,order:VecDeque<(Arc<PathBuf>,String)>,roots:HashMap<Arc<PathBuf>,usize>,bytes:usize,payload_bytes:usize,evictions:usize,rejected_small:usize}
fn payload_arena()->&'static Mutex<PayloadArena> {static ARENA:std::sync::OnceLock<Mutex<PayloadArena>>=std::sync::OnceLock::new();ARENA.get_or_init(||Mutex::new(PayloadArena::default()))}
fn payload_charge(_root:&Path,digest:&str,bytes:usize)->usize {bytes+digest.len()*2+192}
fn payload_root_charge(root:&Path)->usize {root.as_os_str().len()*4+128}
impl PayloadArena {
 fn insert(&mut self,root:Arc<PathBuf>,digest:&str,bytes:Arc<[u8]>) {
  if bytes.len()<PAYLOAD_ARENA_MIN_BYTES&&bytes.as_ref()!=[0u8,0].as_slice() {self.rejected_small+=1;return;}
  let key=(root,digest.to_owned());if self.rows.contains_key(&key){return;}
  let charge=payload_charge(&key.0,&key.1,bytes.len());let root_charge=payload_root_charge(&key.0);if charge.saturating_add(root_charge)>PAYLOAD_ARENA_LIMIT{return;}
  while self.bytes.saturating_add(charge).saturating_add(if self.roots.contains_key(&key.0){0}else{root_charge})>PAYLOAD_ARENA_LIMIT {let Some(old)=self.order.pop_front() else {break;};if let Some(value)=self.rows.remove(&old){self.evictions+=1;self.payload_bytes=self.payload_bytes.saturating_sub(value.len());self.bytes=self.bytes.saturating_sub(payload_charge(&old.0,&old.1,value.len()));if let Some(count)=self.roots.get_mut(&old.0){*count-=1;if *count==0 {self.roots.remove(&old.0);self.bytes=self.bytes.saturating_sub(payload_root_charge(&old.0));}}}}
  if !self.roots.contains_key(&key.0){self.bytes+=root_charge;}*self.roots.entry(key.0.clone()).or_default()+=1;self.bytes+=charge;self.payload_bytes+=bytes.len();self.order.push_back(key.clone());self.rows.insert(key,bytes);
 }
}
/// Aggregate process-wide charge, counted once rather than per code store.
pub fn authenticated_payload_resident_bytes()->usize {payload_arena().lock().unwrap_or_else(|error|error.into_inner()).bytes}
#[derive(Clone,Copy)]
struct PayloadArenaStats {objects:usize,payload_bytes:usize,resident_bytes:usize,evictions:usize,rejected_small:usize}
fn payload_arena_stats()->PayloadArenaStats {let arena=payload_arena().lock().unwrap_or_else(|error|error.into_inner());PayloadArenaStats {objects:arena.rows.len(),payload_bytes:arena.payload_bytes,resident_bytes:arena.bytes,evictions:arena.evictions,rejected_small:arena.rejected_small}}
/// Explicit memory-pressure trim; active read windows remain independently bounded.
pub fn clear_authenticated_payloads() {*payload_arena().lock().unwrap_or_else(|error|error.into_inner())=PayloadArena::default();}
#[derive(Default,Clone,Copy)]
pub struct CodeIoStats {pub windows:usize,pub bytes:usize,pub read_seconds:f64,pub pending_objects:usize,pub pending_bytes:usize,pub authenticated_hits:usize,pub authenticated_bytes:usize,pub durable_stage_skips:usize,pub durable_stage_skipped_bytes:usize,pub committed_objects:usize,pub committed_bytes:usize,pub committed_batches:usize,pub projected_staged:usize,pub projected_staged_bytes:usize,pub projected_rendered:usize,pub projection_render_seconds:f64}
struct PayloadOwners(Vec<dm_store::RootPin>);
impl RetainedSize for PayloadOwners{fn retained_size(&self)->usize{self.0.capacity()*std::mem::size_of::<dm_store::RootPin>()+self.0.iter().map(dm_store::RootPin::retained_bytes).sum::<usize>()}fn mutation_bound(&self)->usize{BUDGET}}
pub struct CodeObjectStore {root:PathBuf,arena_root:Arc<PathBuf>,repair_backing:std::sync::atomic::AtomicBool,io_stats:Mutex<CodeIoStats>,store:dm_store::Store,payload_owners:AccountedMutex<PayloadOwners>,window:AccountedMutex<ReadWindow>,pending:AccountedMutex<PendingWrites>,lookahead:AccountedMutex<VerifiedHandles>,account:Arc<AllocationAccount>,_metadata:AllocationReservation}
/// Pending addressed dependencies must commit before publishing any locator
/// which references them. The same store is shared across a bounded build phase.
#[derive(Clone)]
pub struct CodePublicationBarrier {store:Arc<CodeObjectStore>}
impl CodePublicationBarrier {
    pub(crate) fn from_store(store:Arc<CodeObjectStore>)->Self {Self {store}}
    pub fn identity(&self)->usize {Arc::as_ptr(&self.store) as usize}
    pub fn commit(&self)->io::Result<()> {self.store.flush()}
    pub fn resident_bytes(&self)->usize {self.store.resident_bytes()}
}
impl CodeObjectStore {
    pub fn charge_retained(&self,ledger:&mut crate::retained_memory::RetainedMemoryLedger) {self.account.charge(ledger);}
    pub fn allocation_account(&self)->Arc<AllocationAccount>{self.account.clone()}
    pub fn open(root:&Path)->io::Result<Arc<Self>> {Self::open_with_factory(root,dm_store::CacheStoreFactory::compatible())}
    pub fn open_with_factory(root:&Path,factory:dm_store::CacheStoreFactory)->io::Result<Arc<Self>> {
        let requested=root.join("wire-list-objects.redb");
        let backing_present=dm_store::Store::resolved_database_path(&requested)?.exists();
        let store=factory.open(&requested)?;
        if !backing_present {
            let mut arena=payload_arena().lock().unwrap_or_else(|error|error.into_inner());
            arena.rows.retain(|(key,_),_|key.as_path()!=root);arena.order.retain(|(key,_)|key.as_path()!=root);
            arena.roots.retain(|key,_|key.as_path()!=root);arena.payload_bytes=arena.rows.values().map(|bytes|bytes.len()).sum();arena.rows.shrink_to_fit();arena.order.shrink_to_fit();arena.roots.shrink_to_fit();arena.bytes=arena.rows.iter().map(|((key,digest),bytes)|payload_charge(key,digest,bytes.len())).sum::<usize>()+arena.roots.keys().map(|key|payload_root_charge(key)).sum::<usize>();
        }
        let root=root.to_owned();let arena_root=Arc::new(root.clone());let account=Arc::new(AllocationAccount::default());
        let metadata=account.reserve(std::mem::size_of::<Self>()+32+root.capacity()*2+arena_root.capacity()*2+std::mem::size_of::<PathBuf>()+32);
        Ok(Arc::new(Self {
        store,root,arena_root,payload_owners:AccountedMutex::new(PayloadOwners(Vec::new()),&account),repair_backing:std::sync::atomic::AtomicBool::new(false),io_stats:Mutex::new(CodeIoStats::default()),window:AccountedMutex::new(ReadWindow::default(),&account),pending:AccountedMutex::new(PendingWrites::default(),&account),lookahead:AccountedMutex::new(VerifiedHandles(Vec::new()),&account),account,_metadata:metadata}))}
    fn facet_key(handle:&VerifiedCodeHandle,schema:crate::list_projection::Schema)->io::Result<dm_store::Key>{
        let identity=rmp_serde::to_vec(&(1u8,schema,handle.digest(),handle.word_count(),handle.object_width(),&handle.projection)).map_err(io::Error::other)?;
        if identity.len()>crate::list_projection::MAX_BYTES{return Err(invalid("list projection identity bound"));}
        Ok(dm_store::Key::new(format!("wire-list-facet-{}",schema.name()),format!("{:x}",Sha256::digest(&identity))))
    }
    fn extended_facet(&self,handle:&VerifiedCodeHandle,schema:crate::list_projection::Schema)->io::Result<Option<(crate::list_projection::Facet,FacetSource)>>{
        let Some(recipe)=handle.projection.as_ref().filter(|recipe|recipe.version==3&&recipe.sites.is_empty())else{return Ok(None)};
        let base=handle.base_handle();let key=Self::facet_key(&base,schema)?;
        let witness=self.store.witness_many(std::slice::from_ref(&key),4096,None)?.remove(0);
        if witness.value_digest.is_none(){return Ok(None);}
        // Acquire the actual named closure before reading its payload. The pin
        // stays in PendingFacet until the new parent edge has committed.
        let pin=match self.store.pin_named_root(&witness,None){Ok(pin)=>pin,Err(error)if error.kind()==io::ErrorKind::WouldBlock=>return Ok(None),Err(error)=>return Err(error)};
        let read=self.store.read_many_bounded(std::slice::from_ref(&key),crate::list_projection::MAX_BYTES,crate::list_projection::MAX_BYTES,None)?;
        if read.witnesses.first()!=Some(&witness){return Err(invalid("pinned list facet witness changed"));}
        let bytes=read.values.into_iter().next().flatten().ok_or_else(||invalid("pinned list facet absent"))?;
        if witness.value_digest.as_deref()!=Some(format!("{:x}",Sha256::digest(&bytes)).as_str()){return Err(invalid("list facet payload digest mismatch"));}
        let facet:crate::list_projection::Facet=rmp_serde::from_slice(&bytes).map_err(io::Error::other)?;facet.validate(schema,base.words)?;
        Ok(facet.extend(&recipe.prefix,&recipe.suffix)?.map(|facet|(facet,FacetSource::Parent{witness,_pin:pin})))
    }
    /// Optional source-owned structure facet. Projected identities include the
    /// complete immutable relocation recipe; they are never treated as byte SHA.
    fn list_projection(&self,handle:&VerifiedCodeHandle,schema:crate::list_projection::Schema)->io::Result<Vec<[u32;2]>> {
        if !handle.valid(){return Err(invalid("invalid list projection source"));}
        // Bounded raw facet, decoded rows, composed rows and serialized copies
        // are temporary but must remain charged before allocation/publication.
        let _scratch=self.account.reserve(BUDGET);
        // Fresh current producer bytes already have exact source provenance.
        // A transient pair projection need not create a second persisted facet
        // for every appended owner list. Owned disk sources keep the facet path.
        if schema==crate::list_projection::Schema::VariablePairValues&&handle.source.is_none(){
            let base=handle.base_handle();
            let resident={let arena=payload_arena().lock().unwrap_or_else(|error|error.into_inner());arena.rows.get(&(self.arena_root.clone(),base.digest.clone())).cloned()};
            let resident=if resident.is_some(){resident}else{let pending=self.pending.lock().unwrap_or_else(|error|error.into_inner());pending.indices.get(&base.digest).and_then(|index|match pending.rows.get(*index){Some(dm_store::Change::Put(_,bytes))=>Some(Arc::<[u8]>::from(bytes.as_slice())),_=>None})};
            if let Some(bytes)=resident {
                validate_bytes(&base,&bytes).map_err(crate::source_error::required)?;
                let output=if let Some(recipe)=&handle.projection{crate::wire_relocation::RelocationPlan::new(&base,recipe.sites.clone())?.apply(&base,&bytes)?}else{bytes.to_vec()};
                let mut words=Vec::with_capacity(handle.words);
                if let Some(recipe)=&handle.projection{if recipe.version==3{words.extend_from_slice(&recipe.prefix);}}
                words.extend(output[2..].chunks_exact(handle.width).map(|bytes|if handle.width==2{u16::from_le_bytes(bytes.try_into().unwrap())as u32}else{u32::from_le_bytes(bytes.try_into().unwrap())}));
                if let Some(recipe)=&handle.projection{if recipe.version==3{words.extend_from_slice(&recipe.suffix);}}
                if words.len()!=handle.words{return Err(crate::source_error::required(invalid("resident pair projection extent")));}
                return crate::list_projection::derive(&words,schema);
            }
        }
        let key=Self::facet_key(handle,schema)?;
        let staged=self.pending.lock().unwrap_or_else(|error|error.into_inner()).facets.iter().find(|row|row.key==key).map(|row|row.payload.clone());
        let bytes=if staged.is_some(){staged}else{self.store.read_many_bounded(std::slice::from_ref(&key),crate::list_projection::MAX_BYTES,crate::list_projection::MAX_BYTES,None)?.values.into_iter().next().flatten()};
        let bytes=if let Some(bytes)=bytes{bytes}else{
            let (facet,source)=if let Some(composed)=self.extended_facet(handle,schema)?{composed}else{
                let bytes=self.restore(handle)?;
                let words:Vec<u32>=bytes[2..].chunks_exact(handle.width).map(|bytes|if handle.width==2{u16::from_le_bytes(bytes.try_into().unwrap())as u32}else{u32::from_le_bytes(bytes.try_into().unwrap())}).collect();
                let facet=crate::list_projection::Facet{version:1,schema,words:handle.words,rows:crate::list_projection::derive(&words,schema)?};
                let base=handle.base_handle();let bytes=self.restore(&base)?;
                (facet,FacetSource::Raw{base,bytes})
            };
            let payload=rmp_serde::to_vec(&facet).map_err(io::Error::other)?;
            if payload.len()>crate::list_projection::MAX_BYTES{return Err(invalid("list projection payload bound"));}
            // Share the existing bounded pending publication window. Facet
            // misses never force a transaction per declaration list.
            let charge=payload.capacity()+source.retained_bytes()+key.namespace.capacity()+key.name.capacity()+256;
            if charge>BUDGET{return Err(invalid("list projection staging bound"));}
            let mut pending=self.pending.lock().unwrap_or_else(|error|error.into_inner());
            if pending.bytes.saturating_add(charge)>BUDGET||pending.facets.len()+pending.rows.len()>=WINDOW{self.commit_pending(&mut pending)?;}
            if !pending.facets.iter().any(|row|row.key==key){pending.bytes+=charge;pending.facets.push(PendingFacet{key:key.clone(),payload:payload.clone(),source});}
            payload
        };
        let facet:crate::list_projection::Facet=rmp_serde::from_slice(&bytes).map_err(io::Error::other)?;facet.validate(schema,handle.words)?;Ok(facet.rows)
    }
    pub fn cache_root(&self)->&Path {&self.root}
    pub fn io_stats(&self)->CodeIoStats {*self.io_stats.lock().unwrap_or_else(|error|error.into_inner())}
    fn namespace()->&'static str {"wire-list-staging-input-v2"}
    pub fn resident_bytes(&self)->usize {self.account.live_bytes()}
    pub fn clear(&self) { *self.window.lock().unwrap_or_else(|e|e.into_inner())=ReadWindow::default(); }
    pub fn set_lookahead(&self,handles:Vec<VerifiedCodeHandle>)->io::Result<()> {
        if handles.len()>ROW_WINDOW||handles.iter().any(|h|!h.valid()) {return Err(invalid("invalid wire code lookahead"));}
        let mut handles=handles;let mut charge=0usize;let mut retained=0usize;
        for handle in &handles {
            let added=std::mem::size_of::<VerifiedCodeHandle>()+handle.resident_bytes();
            if charge.saturating_add(added)>BUDGET{break;}
            charge+=added;retained+=1;
        }
        // Lookahead is an acceleration only. A certificate-heavy suffix falls
        // back to ordinary one-object reads rather than growing retained memory.
        handles.truncate(retained);handles.shrink_to_fit();
        *self.lookahead.lock().unwrap_or_else(|e|e.into_inner())=VerifiedHandles(handles);Ok(())
    }
    pub fn persist_batch(&self,rows:&[(&[u32],usize)])->io::Result<Vec<VerifiedCodeHandle>> {
        let handles=self.stage_batch(rows)?;self.flush()?;Ok(handles)
    }
    /// Stage a bounded group through the same authenticated pending publication
    /// path. Filesystem admission and arena/pending locks are amortized per group.
    pub fn stage_batch(&self,rows:&[(&[u32],usize)])->io::Result<Vec<VerifiedCodeHandle>> {
        if rows.len()>WINDOW{return Err(invalid("wire list write window exceeds bound"));}
        let mut encoded=Vec::with_capacity(rows.len());let mut charge=0usize;
        for &(words,width) in rows {
            if words.len()>u16::MAX as usize||!matches!(width,2|4){return Err(invalid("wire list shape exceeds bound"));}
            charge=charge.checked_add(2+words.len()*width+256).ok_or_else(||invalid("wire list staging charge overflow"))?;
            if charge>BUDGET{return Err(invalid("wire list staging window exceeds bound"));}
            encoded.push((encode(&words,width)?,width));
        }
        self.stage_encoded_batch(encoded)
    }
    pub fn persist_words(&self,words:&[u32],width:usize)->io::Result<VerifiedCodeHandle> {
        self.persist_batch(&[(words,width)])?.pop().ok_or_else(||invalid("empty wire list write"))
    }
    /// Derived objects share bounded transactions, instead of committing once
    /// for every freshly compiled procedure. Locators may safely miss after an
    /// interrupted cache flush; final output publication still verifies bytes.
    pub fn stage_words(&self,words:&[u32],width:usize)->io::Result<VerifiedCodeHandle> {
        self.stage_encoded(encode(&words,width)?,width)
    }
    /// Stage a projected raw object after checked schema relocation. Shape,
    /// width and digest are proved here before admitting its addressed handle.
    pub fn stage_encoded(&self,bytes:Vec<u8>,width:usize)->io::Result<VerifiedCodeHandle> {
        // External callers may supply a tiny payload in an arbitrarily large
        // Vec. Retain only a length-sized allocation so producer mutation bounds
        // describe allocation capacity as well as the authenticated bytes.
        let bytes=if bytes.capacity()>bytes.len().saturating_mul(2).saturating_add(256) {bytes.into_boxed_slice().into_vec()}else{bytes};
        self.stage_encoded_batch(vec![(bytes,width)])?.pop().ok_or_else(||invalid("empty encoded staging batch"))
    }
    fn stage_encoded_batch(&self,encoded:Vec<(Vec<u8>,usize)>)->io::Result<Vec<VerifiedCodeHandle>> {
        if encoded.len()>WINDOW{return Err(invalid("wire encoded staging row bound exceeded"));}
        let mut handles=Vec::with_capacity(encoded.len());let mut charge=0usize;
        for (bytes,width) in &encoded {
            charge=charge.checked_add(bytes.len()+256).ok_or_else(||invalid("encoded staging charge overflow"))?;
            if charge>BUDGET{return Err(invalid("encoded staging byte bound exceeded"));}
            let count=bytes.get(..2).ok_or_else(||invalid("wire list length missing"))?;
            let handle=VerifiedCodeHandle {source:None,digest:format!("{:x}",Sha256::digest(bytes)),words:u16::from_le_bytes(count.try_into().unwrap()) as usize,width:*width,projection:None};
            validate_bytes(&handle,bytes)?;handles.push(handle);
        }
        if handles.is_empty(){return Ok(handles);}
        let backing_present=self.store.database_path().exists();
        if !backing_present{self.repair_backing.store(true,std::sync::atomic::Ordering::Relaxed);}
        let mut durable=vec![false;handles.len()];let mut skipped_bytes=0usize;let mut skipped=0usize;
        if backing_present&&!self.repair_backing.load(std::sync::atomic::Ordering::Relaxed) {
            let arena=payload_arena().lock().unwrap_or_else(|error|error.into_inner());
            for (index,(handle,(bytes,_))) in handles.iter().zip(&encoded).enumerate() {
                if let Some(previous)=arena.rows.get(&(self.arena_root.clone(),handle.digest.clone())) {
                    if previous.as_ref()!=bytes.as_slice(){return Err(invalid("durable wire object digest collision"));}
                    durable[index]=true;skipped+=1;skipped_bytes+=bytes.len();
                }
            }
        }
        // Never hold the arena across a pending commit: commit_pending admits
        // accepted durable bytes to that arena using the existing lock order.
        let mut pending=self.pending.lock().unwrap_or_else(|error|error.into_inner());
        for (index,(bytes,_)) in encoded.into_iter().enumerate() {
            if durable[index]{continue;}
            let digest=&handles[index].digest;
            if let Some(&at)=pending.indices.get(digest) {
                if let dm_store::Change::Put(_,previous)=&pending.rows[at] {
                    if previous!=&bytes{return Err(invalid("wire list object digest collision"));}
                }
                continue;
            }
            if pending.bytes.saturating_add(bytes.len()+digest.len()+128)>BUDGET||pending.rows.len()>=8192{self.commit_pending(&mut pending)?;}
            let at=pending.rows.len();pending.indices.insert(digest.clone(),at);
            pending.bytes+=bytes.len()+digest.len()+128;pending.rows.push(dm_store::Change::Put(dm_store::Key::new(Self::namespace(),digest),bytes));
        }
        drop(pending);
        if skipped!=0{let mut stats=self.io_stats.lock().unwrap_or_else(|error|error.into_inner());stats.durable_stage_skips+=skipped;stats.durable_stage_skipped_bytes+=skipped_bytes;}
        Ok(handles)
    }
    /// Persist only a compact, authenticated typed patch recipe. The immutable
    /// base remains the publication dependency; dense variants are rendered by
    /// the same bounded raw-byte source used by validation and serialization.
    pub fn stage_projection(&self,source:&VerifiedCodeHandle,plan:&crate::wire_relocation::RelocationPlan,bytes:&[u8])->io::Result<VerifiedCodeHandle> {
        if !source.valid(){return Err(invalid("invalid projection source"));}
        if source.projection.is_some() {let authenticated=self.restore(source)?;if authenticated.as_ref()!=bytes{return Err(invalid("projection source observation changed"));}}
        if source.projection.as_ref().is_some_and(|recipe|recipe.version==3){let output=plan.apply_after_source_authentication(source,bytes)?;return self.stage_encoded(output,source.width);}
        let output=if source.byte_digest().is_some(){plan.apply(source,bytes)?}else{plan.apply_after_source_authentication(source,bytes)?};if !plan.changed(){return Ok(source.clone());}
        let mut sites=std::collections::BTreeMap::new();
        if let Some(recipe)=&source.projection {for site in &recipe.sites {sites.insert(site.offset(),site.clone());}}
        for next in plan.sites() {
            let mut composed=next.clone();if let Some(old)=sites.get(&next.offset()) {
                if old.count()!=next.count()||old.values().1!=next.values().0{return self.stage_encoded(output,source.width);}
                let expected=old.values().0;let current=next.values().1;
                composed=match (old,next) {
                    (crate::wire_relocation::RelocationSite::Direct{offset,..},crate::wire_relocation::RelocationSite::Direct{..})=>crate::wire_relocation::RelocationSite::Direct{offset:*offset,expected,current},
                    (crate::wire_relocation::RelocationSite::Tagged{offset,tag,..},crate::wire_relocation::RelocationSite::Tagged{tag:next_tag,..}) if tag==next_tag=>crate::wire_relocation::RelocationSite::Tagged{offset:*offset,tag:*tag,expected,current},_=>return self.stage_encoded(output,source.width),
                };
            }
            sites.insert(next.offset(),composed);
        }
        let sites:Vec<_>=sites.into_values().filter(|site|site.values().0!=site.values().1).collect();
        if sites.len()>MAX_PROJECTION_SITES{return self.stage_encoded(output,source.width);}
        let base=source.base_handle();if crate::wire_relocation::RelocationPlan::new(&base,sites.clone()).is_err(){return self.stage_encoded(output,source.width);}
        let digest=format!("{:x}",Sha256::digest(&output));
        if sites.is_empty(){if digest!=base.digest{return Err(invalid("composed projection base mismatch"));}return Ok(base);}
        let digest=projection_identity(&base.digest,source.words,source.width,&sites);
        {let mut stats=self.io_stats.lock().unwrap_or_else(|error|error.into_inner());stats.projected_staged+=1;stats.projected_staged_bytes+=output.len();}
        Ok(VerifiedCodeHandle {source:source.source.clone(),digest,words:source.words,width:source.width,projection:Some(Arc::new(SparseCodeProjection {source_lease:None,identity:Default::default(),version:2,base_digest:base.digest,sites,base_words:0,prefix:Vec::new(),suffix:Vec::new()}))})
    }
    /// Relocate complete extension segments without rendering the unchanged
    /// base. Base operand witnesses remain deferred until actual consumption.
    fn project_extension(&self,source:&VerifiedCodeHandle,plan:&crate::wire_relocation::RelocationPlan)->io::Result<Option<VerifiedCodeHandle>> {
        let Some(recipe)=source.projection.as_ref().filter(|recipe|recipe.version==3)else{return Ok(None)};
        let _scratch=self.account.reserve(BUDGET);
        let first=recipe.prefix.len();let last=first+recipe.base_words;
        let mut prefix_sites=Vec::new();let mut base_sites=Vec::new();let mut suffix_sites=Vec::new();
        for site in plan.sites(){
            let start=site.offset() as usize;let end=start+site.count() as usize;
            let (target,shift)=if end<=first{(&mut prefix_sites,0)}else if start>=first&&end<=last{(&mut base_sites,first)}else if start>=last{(&mut suffix_sites,last)}else{return Ok(None)};
            let mut local=site.clone();match &mut local{crate::wire_relocation::RelocationSite::Direct{offset,..}|crate::wire_relocation::RelocationSite::Tagged{offset,..}=>*offset-=shift as u32};target.push(local);
        }
        // Common normalizer checks additions' actual old operands before any
        // publication. No source identity is substituted for these witnesses.
        let prefix=crate::wire_relocation::apply_word_sites(&recipe.prefix,source.width,prefix_sites)?;
        let suffix=crate::wire_relocation::apply_word_sites(&recipe.suffix,source.width,suffix_sites)?;
        let raw=source.base_handle();
        let base=if recipe.sites.is_empty(){raw}else{VerifiedCodeHandle{source:source.source.clone(),digest:projection_identity(&recipe.base_digest,recipe.base_words,source.width,&recipe.sites),words:recipe.base_words,width:source.width,projection:Some(Arc::new(SparseCodeProjection{source_lease:recipe.source_lease.clone(),identity:Default::default(),version:2,base_digest:recipe.base_digest.clone(),sites:recipe.sites.clone(),base_words:0,prefix:Vec::new(),suffix:Vec::new()}))}};
        let base_plan=crate::wire_relocation::RelocationPlan::new(&base,base_sites)?;
        let projected=self.stage_deferred_projection(&base,&base_plan)?;
        let (base_digest,sites)=match &projected.projection{None=>(projected.digest.clone(),Vec::new()),Some(value)if value.version==2=>(value.base_digest.clone(),value.sites.clone()),_=>return Ok(None)};
        let extension=SparseCodeProjection{source_lease:recipe.source_lease.clone(),identity:Default::default(),version:3,base_digest,sites,base_words:recipe.base_words,prefix,suffix};
        let digest=extension_identity(&extension,source.words,source.width);
        let output=VerifiedCodeHandle{source:source.source.clone(),digest,words:source.words,width:source.width,projection:Some(Arc::new(extension))};
        if !output.valid(){return Err(invalid("composed extension projection invalid"));}Ok(Some(output))
    }
    /// Capture a typed plan without hydrating its immutable base. Every old
    /// operand witness is checked when bounded consumption renders the object.
    pub fn stage_deferred_projection(&self,source:&VerifiedCodeHandle,plan:&crate::wire_relocation::RelocationPlan)->io::Result<VerifiedCodeHandle> {
        if !source.valid(){return Err(invalid("invalid deferred projection source"));}plan.validate_layout(source)?;
        if !plan.changed(){
            // Preserve the original owned handle only after authenticating its
            // rendered bytes and every expected operand. A no-op plan is not
            // itself evidence that its linked witness matches this payload.
            let bytes=self.restore(source)?;
            plan.validate_after_source_authentication(source,&bytes)?;
            return Ok(source.clone());
        }
        if source.projection.as_ref().is_some_and(|recipe|recipe.version==3){if let Some(output)=self.project_extension(source,plan)?{return Ok(output);}let bytes=self.restore(source)?;return self.stage_projection(source,plan,&bytes);}
        // Legacy v1 binds an encoded-output SHA. Authenticate that historical
        // obligation once before replacing it with a structural v2 recipe.
        let mut sites=std::collections::BTreeMap::new();
        if let Some(recipe)=&source.projection {for site in &recipe.sites {sites.insert(site.offset(),site.clone());}}
        for next in plan.sites() {
            let composed=if let Some(old)=sites.get(&next.offset()) {
                if old.count()!=next.count()||old.values().1!=next.values().0 {let bytes=self.restore(source)?;return self.stage_projection(source,plan,&bytes);}
                let expected=old.values().0;let current=next.values().1;
                match (old,next) {
                    (crate::wire_relocation::RelocationSite::Direct{offset,..},crate::wire_relocation::RelocationSite::Direct{..})=>crate::wire_relocation::RelocationSite::Direct{offset:*offset,expected,current},
                    (crate::wire_relocation::RelocationSite::Tagged{offset,tag,..},crate::wire_relocation::RelocationSite::Tagged{tag:next_tag,..}) if tag==next_tag=>crate::wire_relocation::RelocationSite::Tagged{offset:*offset,tag:*tag,expected,current},
                    _=>{let bytes=self.restore(source)?;return self.stage_projection(source,plan,&bytes);}
                }
            }else{next.clone()};sites.insert(next.offset(),composed);
        }
        let sites:Vec<_>=sites.into_values().collect();let base=source.base_handle();
        if sites.len()>MAX_PROJECTION_SITES||crate::wire_relocation::RelocationPlan::new(&base,sites.clone()).is_err(){let bytes=self.restore(source)?;return self.stage_projection(source,plan,&bytes);}
        if sites.is_empty(){return Ok(source.clone());}
        let digest=projection_identity(&base.digest,source.words,source.width,&sites);
        let identity=std::sync::OnceLock::from((source.words,source.width,*object_identity(digest.strip_prefix("projected-plan-v2:").expect("canonical projection prefix"))?.as_bytes()));
        {let mut stats=self.io_stats.lock().unwrap_or_else(|error|error.into_inner());stats.projected_staged+=1;stats.projected_staged_bytes+=2+source.words*source.width;}
        Ok(VerifiedCodeHandle {source:source.source.clone(),digest,words:source.words,width:source.width,projection:Some(Arc::new(SparseCodeProjection{source_lease:None,identity,version:2,base_digest:base.digest,sites,base_words:0,prefix:Vec::new(),suffix:Vec::new()}))})
    }
    fn extend_handle(&self,source:&VerifiedCodeHandle,added:&[u32],prepend:bool)->io::Result<VerifiedCodeHandle>{
        if !source.valid(){return Err(invalid("list extension source invalid"));}let words=source.words.checked_add(added.len()).ok_or_else(||invalid("list extension count overflow"))?;if words>u16::MAX as usize||added.iter().any(|word|source.width==2&&*word>u16::MAX as u32){return Err(invalid("list extension width/count"));}if added.is_empty(){return Ok(source.clone());}
        let mut recipe=match &source.projection{Some(recipe)=>recipe.as_ref().clone(),None=>SparseCodeProjection{source_lease:None,identity:Default::default(),version:3,base_digest:source.digest.clone(),sites:Vec::new(),base_words:source.words,prefix:Vec::new(),suffix:Vec::new()}};
        if recipe.version!=3{recipe.base_words=source.words;recipe.version=3;}if prepend{let mut prefix=Vec::with_capacity(added.len()+recipe.prefix.len());prefix.extend_from_slice(added);prefix.extend_from_slice(&recipe.prefix);recipe.prefix=prefix;}else{recipe.suffix.extend_from_slice(added);}recipe.identity=Default::default();let digest=extension_identity(&recipe,words,source.width);let output=VerifiedCodeHandle{source:source.source.clone(),digest,words,width:source.width,projection:Some(Arc::new(recipe))};if !output.valid(){return Err(invalid("list extension producer shape"));}Ok(output)
    }
    /// Same-store producer roots retain immutable leaves atomically. Batch root
    /// names are derived only from sorted content identities; they never enter
    /// DMB output or depend on daemon/worktree edit history.
    fn publish_payloads(&self,objects:&[(dm_store::Digest256,&[u8])])->io::Result<()> {
        if objects.is_empty(){return Ok(());}
        let mut identities:Vec<_>=objects.iter().map(|(identity,_)|*identity).collect();identities.sort_unstable();identities.dedup();
        let mut hash=Sha256::new();hash.update(b"wire-list-object-batch-root-v1");
        for identity in identities{hash.update(identity.as_bytes());}
        let root=dm_store::Key::new("content-object-roots-v1",format!("wire-list-stage-v2/{:x}",hash.finalize()));
        let mut owners=self.payload_owners.lock().unwrap_or_else(|e|e.into_inner());
        if owners.0.len()>=8192||owners.retained_size().saturating_add(4096)>BUDGET{return Err(io::Error::new(io::ErrorKind::Unsupported,"raw source owner frontier"));}
        if !matches!(self.store.publish_objects(&root,objects,&[],None)?,dm_store::Commit::Applied){return Err(invalid("wire object publication conflict"));}
        let witness=self.store.witness_many(std::slice::from_ref(&root),8*1024*1024,None)?.pop().ok_or_else(||invalid("raw source owner witness"))?;
        let pin=self.store.pin_named_root(&witness,None)?;
        if !owners.0.iter().any(|old|old.root()==&root){owners.0.push(pin);}
        if self.store.mark_retirable_root(&witness,None)?!=dm_store::Commit::Applied{return Err(io::Error::new(io::ErrorKind::WouldBlock,"raw source owner eligibility"));}Ok(())
    }
    /// One bounded optional-facet window owns its immutable bases. This bridge
    /// records lifetime edges only; semantic facet identity remains schema plus
    /// the exact artifact recipe, independent of window grouping/edit history.
    fn publish_list_facets(&self,facets:&[PendingFacet])->io::Result<()> {
        if facets.is_empty(){return Ok(());}
        if facets.len()>WINDOW{return Err(invalid("list facet publication window bound"));}
        let mut bases=std::collections::BTreeMap::new();for row in facets{if let FacetSource::Raw{base,bytes}=&row.source{bases.entry(base.digest.as_str()).or_insert(bytes.as_ref());}}
        let mut hash=Sha256::new();hash.update(b"wire-list-facet-base-window-v1");for key in bases.keys(){hash.update(key.as_bytes());}
        let source=dm_store::Key::new("content-object-roots-v1",format!("wire-list-facet-window-v1/{:x}",hash.finalize()));
        let objects=bases.iter().map(|(key,bytes)|Ok((object_identity(key)?,*bytes))).collect::<io::Result<Vec<_>>>()?;
        if !objects.is_empty()&&!matches!(self.store.publish_objects(&source,&objects,&[],None)?,dm_store::Commit::Applied){return Err(io::Error::new(io::ErrorKind::WouldBlock,"list facet base publication conflict"));}
        let stage=self.store.begin_producer_stage(None)?;let witnesses=if objects.is_empty(){Vec::new()}else{self.store.witness_many(std::slice::from_ref(&source),4096,None)?};
        let mut parents=std::collections::BTreeMap::new();for row in facets{if let FacetSource::Parent{witness,..}=&row.source{parents.insert(witness.key.clone(),witness.clone());}}let parents=parents.into_values().collect::<Vec<_>>();
        if !matches!(stage.retain_named(&parents,None)?,dm_store::Commit::Applied){return Err(io::Error::new(io::ErrorKind::WouldBlock,"list facet parent acquisition conflict"));}
        if !matches!(stage.retain_named(&witnesses,None)?,dm_store::Commit::Applied){return Err(io::Error::new(io::ErrorKind::WouldBlock,"list facet base acquisition conflict"));}
        let changes=facets.iter().map(|row|dm_store::Change::Put(row.key.clone(),row.payload.clone())).collect::<Vec<_>>();
        let edges=facets.iter().map(|row|(row.key.clone(),vec![match &row.source{FacetSource::Raw{..}=>source.clone(),FacetSource::Parent{witness,..}=>witness.key.clone()}])).collect();
        if !matches!(stage.write_named_owned(&changes,&edges,None)?,dm_store::Commit::Applied){return Err(io::Error::new(io::ErrorKind::WouldBlock,"list facet publication conflict"));}
        let mut complete=facets.iter().map(|row|dm_store::ReadWitness{key:row.key.clone(),value_digest:Some(format!("{:x}",Sha256::digest(&row.payload)))}).collect::<Vec<_>>();complete.extend(witnesses);
        for rows in complete.chunks(256){if !matches!(self.store.mark_retirable_roots(rows,None)?,dm_store::Commit::Applied){return Err(io::Error::new(io::ErrorKind::WouldBlock,"list facet eligibility conflict"));}}
        Ok(())
    }
    /// Admit only after an accepted durable transaction. Moving the committed
    /// payloads into shared ownership avoids keeping a second Vec pool.
    fn commit_pending(&self,pending:&mut PendingWrites)->io::Result<()> {
        if pending.rows.is_empty()&&pending.facets.is_empty(){return Ok(());}
        let objects:Vec<_>=pending.rows.iter().map(|change|match change {
            dm_store::Change::Put(key,value)=>Ok((object_identity(&key.name)?,value.as_slice())),
            _=>Err(invalid("wire object pending deletion unsupported")),
        }).collect::<io::Result<_>>()?;
        self.publish_payloads(&objects)?;drop(objects);
        self.publish_list_facets(&pending.facets)?;
        let completed=std::mem::take(pending);let mut count=0usize;let mut bytes=0usize;
        {let mut arena=payload_arena().lock().unwrap_or_else(|error|error.into_inner());
            for change in completed.rows {if let dm_store::Change::Put(key,value)=change {count+=1;bytes+=value.len();arena.insert(self.arena_root.clone(),&key.name,Arc::<[u8]>::from(value));}}
        }
        let mut stats=self.io_stats.lock().unwrap_or_else(|error|error.into_inner());stats.committed_objects+=count;stats.committed_bytes+=bytes;stats.committed_batches+=1;
        if std::env::var_os("DM_BUILD_TRACE").is_some(){let arena=payload_arena_stats();eprintln!("DM_BUILD_TRACE wire object publication: batch_objects={} batch_bytes={} committed_objects={} committed_bytes={} committed_batches={} durable_stage_skips={} durable_stage_skipped_bytes={} arena_objects={} arena_payload_bytes={} arena_resident_bytes={} arena_evictions={} arena_rejected_small={}",count,bytes,stats.committed_objects,stats.committed_bytes,stats.committed_batches,stats.durable_stage_skips,stats.durable_stage_skipped_bytes,arena.objects,arena.payload_bytes,arena.resident_bytes,arena.evictions,arena.rejected_small);}
        Ok(())
    }
    pub fn flush(&self)->io::Result<()> {
        // A removed derived database can be rebuilt from exact authenticated
        // bytes before publishing another locator. Existing corrupt databases
        // retain the store's normal error path; they are never declared valid.
        if self.repair_backing.load(std::sync::atomic::Ordering::Relaxed)||!self.store.database_path().exists() {
            let rows:Vec<_>={let arena=payload_arena().lock().unwrap_or_else(|error|error.into_inner());arena.rows.iter().filter(|((root,_),_)|root.as_path()==self.root.as_path()).map(|((_,digest),bytes)|(digest.clone(),bytes.clone())).collect()};
            let mut batch=Vec::new();let mut bytes=0usize;
            for (digest,value) in &rows {
                let charge=value.len()+32;
                if !batch.is_empty()&&(batch.len()>=WINDOW||bytes+charge>BUDGET){self.publish_payloads(&batch)?;batch.clear();bytes=0;}
                bytes+=charge;batch.push((object_identity(digest)?,value.as_ref()));
            }
            if !batch.is_empty(){self.publish_payloads(&batch)?;}
            self.repair_backing.store(false,std::sync::atomic::Ordering::Relaxed);
        }
        let mut pending=self.pending.lock().unwrap_or_else(|e|e.into_inner());
        if !pending.rows.is_empty()||!pending.facets.is_empty() {self.commit_pending(&mut pending)?;}Ok(())
    }
    /// One bounded ownership session, before serial composition consumes rows.
    pub fn prefetch(&self,handles:&[VerifiedCodeHandle])->io::Result<()> {
        let next=self.read_owned(handles)?;
        *self.window.lock().unwrap_or_else(|e|e.into_inner())=next;Ok(())
    }
    /// Owned exact read observation; independent of the synchronous replay cache.
    fn read_owned(&self,handles:&[VerifiedCodeHandle])->io::Result<ReadWindow> {
        (|| {
        if handles.iter().any(|handle|handle.projection.is_some()){return self.read_projected_owned(handles);}
        if handles.len()>ROW_WINDOW||handles.iter().any(|h|!h.valid()) {return Err(invalid("invalid wire list read window"));}
        // Limit logical source rows separately from actual addressed objects.
        // Repeated objects must agree in shape before allocating any payload.
        let mut seen=HashMap::new();let mut unique=Vec::new();
        for handle in handles {
            if let Some(&(words,width))=seen.get(handle.digest.as_str()) {
                if words!=handle.words||width!=handle.width{return Err(invalid("duplicate wire object has inconsistent shape"));}
            } else {
                if unique.len()>=WINDOW{return Err(invalid("unique wire object count exceeds bound"));}
                seen.insert(handle.digest.as_str(),(handle.words,handle.width));unique.push(handle);
            }
        }
        let wire_bytes=unique.iter().try_fold(0usize,|sum,handle|sum.checked_add(2+handle.words*handle.width)).ok_or_else(||invalid("wire read byte overflow"))?;
        if wire_bytes>BUDGET{return Err(invalid("combined pending/durable wire read exceeds budget"));}

        if !self.store.database_path().exists(){self.repair_backing.store(true,std::sync::atomic::Ordering::Relaxed);}
        let mut next=ReadWindow::default();
        for handle in &unique {if let Some(source)=&handle.source{if source.namespace!="owned-wire-list-object-v1"{return Err(invalid("code source schema"));}let store=source.store.as_ref().filter(|store|store.database_path()==source.database).ok_or_else(||invalid("code source producer unavailable"))?;let key=source.key(handle.digest());let witness=store.witness_many(std::slice::from_ref(&key),BUDGET,None)?.pop().ok_or_else(||invalid("code source witness"))?;let _pin=store.pin_named_root(&witness,None)?;let bytes=store.read_many_bounded(&[key],2+u16::MAX as usize*4,BUDGET,None)?.values.pop().flatten().ok_or_else(||invalid("owned code source missing"))?;validate_bytes(handle,&bytes)?;next.bytes+=bytes.len()+handle.digest.len()+128;next.rows.insert(handle.digest.clone(),Arc::from(bytes));}}
        {let arena=payload_arena().lock().unwrap_or_else(|error|error.into_inner());
            for handle in &unique {if next.rows.contains_key(&handle.digest){continue;}if let Some(bytes)=arena.rows.get(&(self.arena_root.clone(),handle.digest.clone())) {
                validate_bytes(&handle,bytes)?;next.bytes+=bytes.len()+handle.digest.len()+128;next.rows.insert(handle.digest.clone(),bytes.clone());
            }}
        }
        {let mut stats=self.io_stats.lock().unwrap_or_else(|error|error.into_inner());stats.authenticated_hits+=next.rows.len();stats.authenticated_bytes+=next.rows.values().map(|bytes|bytes.len()).sum::<usize>();}
        // Staged addressed objects are immediately readable, before their
        // durability barrier. Hold the pending lock only while copying the
        // requested bounded values; commits keep ownership until disk accepts.
        {let pending=self.pending.lock().unwrap_or_else(|error|error.into_inner());
            for handle in &unique {if next.rows.contains_key(&handle.digest){continue;}if let Some(&index)=pending.indices.get(&handle.digest) {
                if let Some(dm_store::Change::Put(_,bytes))=pending.rows.get(index) {
                    validate_bytes(&handle,bytes)?;
                    next.bytes+=bytes.len()+handle.digest.len()+128;
                    next.rows.insert(handle.digest.clone(),Arc::<[u8]>::from(bytes.as_slice()));
                }
            }}
        }
        let (pending_objects,pending_bytes)={let pending=self.pending.lock().unwrap_or_else(|error|error.into_inner());let mut objects=0;let mut bytes=0;for handle in &unique {if pending.indices.contains_key(&handle.digest){objects+=1;bytes+=2+handle.words*handle.width;}}(objects,bytes)};
        {let mut stats=self.io_stats.lock().unwrap_or_else(|error|error.into_inner());stats.pending_objects+=pending_objects;stats.pending_bytes+=pending_bytes;}
        let missing:Vec<_>=unique.iter().copied().filter(|handle|!next.rows.contains_key(&handle.digest)).collect();
        if !missing.is_empty() {
            let identities:Vec<_>=missing.iter().map(|handle|object_identity(&handle.digest)).collect::<io::Result<_>>()?;
            let started=std::time::Instant::now();
            let mut values=self.store.read_objects(&identities,2+u16::MAX as usize*4,BUDGET+WINDOW*32,None)?;
            let mut read_bytes=0usize;
            for (id,handle) in missing.into_iter().enumerate() {
                let bytes=if let Some(record)=values[id].take() {
                    if record.identity()!=handle.digest{return Err(invalid("immutable wire list digest mismatch"));}
                    record.shared_bytes()
                }else{return Err(io::Error::new(io::ErrorKind::InvalidData,format!("missing wire list object: digest={} words={} width={}",handle.digest,handle.words,handle.width)));};
                validate_bytes(&handle,&bytes)?;read_bytes+=bytes.len();
                next.bytes+=bytes.len()+handle.digest.len()+128;next.rows.insert(handle.digest.clone(),bytes);
            }
            {let mut stats=self.io_stats.lock().unwrap_or_else(|error|error.into_inner());stats.windows+=1;stats.bytes+=read_bytes;stats.read_seconds+=started.elapsed().as_secs_f64();}
        }
        // Pending objects are not admitted until durable commit. The arena's
        // authority therefore also certifies publication dependency existence.
        {let pending=self.pending.lock().unwrap_or_else(|error|error.into_inner());let mut arena=payload_arena().lock().unwrap_or_else(|error|error.into_inner());
            for handle in &unique {if !pending.indices.contains_key(&handle.digest) {if let Some(bytes)=next.rows.get(&handle.digest){arena.insert(self.arena_root.clone(),&handle.digest,bytes.clone());}}}
        }
        for handle in handles {
            let bytes=next.rows.get(&handle.digest).ok_or_else(||invalid("wire list read observation missing"))?;
            validate_bytes(&handle,bytes)?;
        }
        if next.bytes>BUDGET+WINDOW*256 {return Err(invalid("wire list resident window exceeds bound"));}
        Ok(next)

        })().map_err(crate::source_error::required)
    }
    fn read_projected_owned(&self,handles:&[VerifiedCodeHandle])->io::Result<ReadWindow> {self.read_projected_owned_with(handles,None)}
    fn projection_output_key(handle:&VerifiedCodeHandle)->Option<String>{if !handle.valid()||!handle.projection.as_ref().is_some_and(|recipe|matches!(recipe.version,2|3)){return None;}let mut hash=Sha256::new();hash.update(b"projected-native-list-output-v1");hash.update(handle.digest.as_bytes());hash.update((handle.words as u64).to_le_bytes());hash.update((handle.width as u64).to_le_bytes());Some(format!("{:x}",hash.finalize()))}
    fn read_projected_owned_with(&self,handles:&[VerifiedCodeHandle],mut outputs:Option<&mut crate::projected_outputs::ProjectedOutputs>)->io::Result<ReadWindow> {
        if handles.len()>ROW_WINDOW||handles.iter().any(|handle|!handle.valid()){return Err(invalid("invalid projected read window"));}
        let mut unique=HashMap::<&str,VerifiedCodeHandle>::new();let mut bases=HashMap::new();let mut bytes=0usize;let mut recipes=0usize;let started=std::time::Instant::now();let mut rendered=0usize;let mut completed=HashMap::<String,Arc<[u8]>>::new();
        for handle in handles {
            recipes=recipes.checked_add(handle.resident_bytes()).ok_or_else(||invalid("projection recipe charge overflow"))?;if recipes>BUDGET{return Err(invalid("projection recipe window exceeds bound"));}
            if let Some(previous)=unique.get(handle.digest()) {let previous:&VerifiedCodeHandle=previous;if previous.words!=handle.words||previous.width!=handle.width{return Err(invalid("projected shape conflict"));}}
            else {if unique.len()>=WINDOW{return Err(invalid("projected object count exceeds bound"));}bytes=bytes.checked_add(2+handle.words*handle.width).ok_or_else(||invalid("projected read overflow"))?;if bytes>BUDGET{return Err(invalid("projected read exceeds byte budget"));}unique.insert(handle.digest(),handle.clone());}
            if let (Some(source),Some(key))=(outputs.as_deref_mut(),Self::projection_output_key(handle)){if !completed.contains_key(handle.digest()){if let Some(output)=source.read(&key)?{validate_bytes(&handle,&output)?;completed.insert(handle.digest.clone(),output);}}if completed.contains_key(handle.digest()){continue;}}
            let base=handle.base_handle();
            if let Some(previous)=bases.get(&base.digest) {
                let previous:&VerifiedCodeHandle=previous;
                if previous.words!=base.words||previous.width!=base.width{return Err(invalid("projected base shape conflict"));}
            }else{bases.insert(base.digest.clone(),base);}
        }
        let bases:Vec<_>=bases.into_values().collect();let base_window=self.read_owned(&bases)?;let mut next=ReadWindow::default();
        for handle in handles {
            if let Some(recipe)=&handle.projection {if next.projections.get(handle.digest()).is_some_and(|recipes|recipes.iter().any(|previous|previous==recipe)){continue;}}
            else if next.rows.contains_key(handle.digest()){continue;}
            let output=if let Some(output)=completed.get(handle.digest()).cloned(){output}else{
            let base=handle.base_handle();let input=base_window.rows.get(base.digest()).ok_or_else(||invalid("projected base missing"))?;
            let output=if let Some(recipe)=&handle.projection {let plan=crate::wire_relocation::RelocationPlan::new(&base,recipe.sites.clone())?;let output=plan.apply(&base,input)?;let output=if recipe.version==3{let mut values=Vec::with_capacity(handle.words);values.extend_from_slice(&recipe.prefix);values.extend(output[2..].chunks_exact(handle.width).map(|bytes|if handle.width==2{u16::from_le_bytes(bytes.try_into().unwrap())as u32}else{u32::from_le_bytes(bytes.try_into().unwrap())}));values.extend_from_slice(&recipe.suffix);encode(&values,handle.width)?}else{output};rendered+=1;Arc::<[u8]>::from(output)}else{input.clone()};
            validate_bytes(&handle,&output)?;
            if let (Some(source),Some(key))=(outputs.as_deref_mut(),Self::projection_output_key(handle)){source.record(key,&output)?;}
            output};
            validate_bytes(&handle,&output)?;
            if !next.rows.contains_key(handle.digest()) {next.bytes+=output.len()+handle.digest.len()+128;next.rows.insert(handle.digest.clone(),output);}
            if let Some(recipe)=&handle.projection {next.projections.entry(handle.digest.clone()).or_default().push(recipe.clone());next.bytes+=32+handle.resident_bytes();}
        }
        if next.bytes>BUDGET*2+WINDOW*256+ROW_WINDOW*32{return Err(invalid("projected window resident bound exceeded"));}{let mut stats=self.io_stats.lock().unwrap_or_else(|error|error.into_inner());stats.projected_rendered+=rendered;stats.projection_render_seconds+=started.elapsed().as_secs_f64();}Ok(next)
    }
    pub fn restore(&self,handle:&VerifiedCodeHandle)->io::Result<Arc<[u8]>> {
        (|| {
        if !handle.valid() {return Err(invalid("invalid wire list handle"));}
        {let window=self.window.lock().unwrap_or_else(|e|e.into_inner());
            if handle.projection.as_ref().is_none_or(|recipe|window.projections.get(handle.digest()).is_some_and(|recipes|recipes.iter().any(|previous|previous==recipe))) {
                if let Some(bytes)=window.rows.get(&handle.digest).cloned(){validate_bytes(&handle,&bytes)?;return Ok(bytes);}
            }
        }
        let nearby={let handles=self.lookahead.lock().unwrap_or_else(|e|e.into_inner());
            if let Some(start)=handles.iter().position(|h|h.digest==handle.digest&&h.projection==handle.projection) {
                let mut end=start;let mut bytes=0;while end<handles.len()&&end-start<WINDOW {
                    let charge=2+handles[end].words*handles[end].width+handles[end].resident_bytes();
                    if end>start&&bytes+charge>BUDGET {break;}bytes+=charge;end+=1;
                }handles[start..end].to_vec()
            } else {vec![handle.clone()]}};
        self.prefetch(&nearby)?;
        self.window.lock().unwrap_or_else(|e|e.into_inner()).rows.get(&handle.digest).cloned().ok_or_else(||invalid("missing prefetched wire list"))

        })().map_err(crate::source_error::required)
    }
}
fn encode(words:&[u32],width:usize)->io::Result<Vec<u8>> {
    if words.len()>u16::MAX as usize||!matches!(width,2|4) {return Err(invalid("wire list shape exceeds bound"));}
    let mut bytes=Vec::with_capacity(2+words.len()*width);bytes.extend_from_slice(&(words.len() as u16).to_le_bytes());
    for &word in words {if width==2 {bytes.extend_from_slice(&u16::try_from(word).map_err(|_|invalid("narrow list operand overflow"))?.to_le_bytes());}
        else {bytes.extend_from_slice(&word.to_le_bytes());}}
    Ok(bytes)
}
fn validate_bytes(handle:&VerifiedCodeHandle,bytes:&[u8])->io::Result<()> {
    if !handle.valid()||bytes.len()!=2+handle.words*handle.width||bytes.get(..2)!=Some((handle.words as u16).to_le_bytes().as_slice()) {
        return Err(invalid("wire list object shape mismatch"));
    } Ok(())
}
#[derive(Clone)]
pub struct ListSourceSegment {page:Option<(Arc<crate::list_snapshot::Reader>,crate::list_snapshot::PageSource)>,source:Option<(Arc<crate::list_snapshot::Reader>,crate::list_snapshot::Chunk)>,charge:Arc<std::sync::OnceLock<usize>>,rows:Arc<Vec<ListObject>>,start:usize,end:usize,store:Option<Arc<CodeObjectStore>>}
impl ListSourceSegment {
 pub fn len(&self)->usize {self.end-self.start}
 fn row(&self,index:usize)->io::Result<ListObject>{
        (|| {if let Some((reader,page))=&self.page{return reader.page_row(page,index).map(ListObject::Addressed);}if let Some((reader,chunk))=&self.source{return reader.row(chunk,index).map(ListObject::Addressed);}self.rows.get(index).cloned().ok_or_else(||invalid("list source row extent"))
        })().map_err(crate::source_error::required)
    }
 fn iter(&self)->impl Iterator<Item=io::Result<ListObject>>+'_ {(self.start..self.end).map(|index|self.row(index))}
 fn charge_retained(&self,ledger:&mut crate::retained_memory::RetainedMemoryLedger){if let Some((reader,_))=&self.page{reader.charge(ledger);ledger.add_owned(self.resident_bytes());}else if let Some((reader,_))=&self.source{reader.charge(ledger);ledger.add_owned(self.resident_bytes());}else{ledger.add_shared(Arc::as_ptr(&self.rows),self.resident_bytes()+32);}}
 /// Accounting receipt for this exact immutable backing (not a reuse license).
 /// The inline cell never grows after allocation; mutation replaces the cell
 /// before changing/COWing rows. Slices share the original full-backing charge.
 pub fn resident_bytes(&self)->usize {if self.page.is_some(){return 2048;}if let Some((_,chunk))=&self.source{return 2048+chunk.words.capacity()*2;}*self.charge.get_or_init(||self.rows.capacity()*std::mem::size_of::<ListObject>()+self.rows.iter().map(list_object_charge).sum::<usize>())+std::mem::size_of::<std::sync::OnceLock<usize>>()+32}
}
const LIST_CHUNK:usize=256;
fn list_object_charge(row:&ListObject)->usize {match row {ListObject::Resident(words)=>words.capacity()*4,ListObject::Addressed(handle)=>handle.resident_bytes()}}
#[derive(Clone)]
struct ListChunkRows {identity:Arc<std::sync::OnceLock<[u8;32]>>,words:Option<usize>,origin:Option<Arc<crate::list_snapshot::Reader>>,chunks:Vec<ListSourceSegment>,ends:Vec<usize>,len:usize}
impl Default for ListChunkRows{fn default()->Self{Self{identity:Arc::new(Default::default()),words:Some(0),origin:None,chunks:Vec::new(),ends:Vec::new(),len:0}}}
impl ListChunkRows {
 // Source roots/slices authenticate unchanged recipes without decoding any handle.
 fn source_identity(&self)->io::Result<[u8;32]>{
  if let Some(value)=self.identity.get(){return Ok(*value);}
  let mut hash=crate::source_identity::SourceHash::new(b"list-table-source-context-v1");hash.part(&self.len)?;
  if let Some(reader)=&self.origin{
   hash.part(&(0u8,reader.source_identity()?))?;
  }else{
   for segment in &self.chunks{
    if let Some((reader,page))=&segment.page{
     hash.part(&(1u8,reader.source_page_identity(page)?,segment.start,segment.end))?;
    }else if let Some((_,chunk))=&segment.source{
     hash.part(&(2u8,chunk,segment.start,segment.end))?;
    }else{
     for row in &segment.rows[segment.start..segment.end]{
      match row{
       ListObject::Resident(words)=>hash.part(&(3u8,words.as_slice()))?,
       ListObject::Addressed(handle)=>{if !handle.valid(){return Err(invalid("binding list handle identity"));}hash.part(&(4u8,handle))?;}
      }
     }
    }
   }
  }
  let value=hash.finish();let _=self.identity.set(value);Ok(value)
 }
 fn len(&self)->usize {self.len}
 fn locate(&self,index:usize)->Option<(usize,usize)> {if index>=self.len{return None;}let chunk=self.ends.partition_point(|&end|end<=index);let base=if chunk==0{0}else{self.ends[chunk-1]};Some((chunk,self.chunks[chunk].start+index-base))}
 fn get(&self,index:usize)->Option<&ListObject>{let(c,i)=self.locate(index)?;if self.chunks[c].source.is_some()||self.chunks[c].page.is_some(){return None;}self.chunks[c].rows.get(i)}
 fn get_owned(&self,index:usize)->io::Result<ListObject>{
        (|| {let(c,i)=self.locate(index).ok_or_else(||invalid("list row extent"))?;self.chunks[c].row(i)
        })().map_err(crate::source_error::required)
    }
 // Expand only the touched head page into its bounded compact chunks.
 fn split_page(&mut self,ordinal:usize)->io::Result<()>{let segment=&self.chunks[ordinal];let Some((reader,page))=&segment.page else{return Ok(());};let replacements=reader.source_chunks(page,segment.start,segment.end)?.into_iter().map(|(chunk,start,end)|ListSourceSegment{page:None,source:Some((reader.clone(),chunk)),charge:Arc::new(Default::default()),rows:Arc::new(Vec::new()),start,end,store:segment.store.clone()}).collect::<Vec<_>>();self.chunks.splice(ordinal..ordinal+1,replacements);self.ends.clear();let mut end=0;for segment in &self.chunks{end+=segment.len();self.ends.push(end);}if end!=self.len{return Err(invalid("list page split coverage"));}Ok(())}
 fn get_mut(&mut self,index:usize)->io::Result<&mut ListObject>{self.identity=Arc::new(Default::default());self.origin=None;self.words=None;let(c,_)=self.locate(index).ok_or_else(||invalid("list row extent"))?;self.split_page(c)?;let(c,i)=self.locate(index).ok_or_else(||invalid("list row extent"))?;if let Some((reader,chunk))=self.chunks[c].source.as_ref(){let rows=(0..chunk.count).map(|at|reader.row(chunk,at).map(ListObject::Addressed)).collect::<io::Result<Vec<_>>>()?;self.chunks[c].rows=Arc::new(rows);self.chunks[c].source=None;}self.chunks[c].charge=Arc::new(Default::default());Arc::make_mut(&mut self.chunks[c].rows).get_mut(i).ok_or_else(||invalid("list row extent"))}
 fn word_count(&self,index:usize)->io::Result<usize>{
        (|| {let(c,i)=self.locate(index).ok_or_else(||invalid("list word count extent"))?;if let Some((reader,page))=&self.chunks[c].page{return reader.page_word_count(page,i);}if let Some((_,chunk))=&self.chunks[c].source{return chunk.words.get(i).map(|words|usize::from(*words)).ok_or_else(||invalid("list word count extent"));}Ok(match self.chunks[c].rows.get(i).ok_or_else(||invalid("list word count extent"))?{ListObject::Resident(words)=>words.len(),ListObject::Addressed(handle)=>handle.words})
        })().map_err(crate::source_error::required)
    }
 fn replace(&mut self,index:usize,row:ListObject)->io::Result<()>{let total=self.words;let before=self.word_count(index)?;let after=match &row{ListObject::Resident(words)=>words.len(),ListObject::Addressed(handle)=>handle.words};*self.get_mut(index)?=row;self.words=total.and_then(|total|total.checked_sub(before)).and_then(|total|total.checked_add(after));Ok(())}
 fn iter(&self)->impl Iterator<Item=io::Result<ListObject>>+'_ {self.chunks.iter().flat_map(ListSourceSegment::iter)}
 fn range(&self,range:Range<usize>)->impl Iterator<Item=io::Result<ListObject>>+'_ {(range.start..range.end).map(|index|self.get_owned(index))}
 fn push_segment(&mut self,segment:ListSourceSegment){self.identity=Arc::new(Default::default());self.origin=None;if segment.len()==0{return;}let words=if let Some((_,page))=&segment.page{(segment.start==0&&segment.end==page.len()).then_some(page.total_words())}else if let Some((_,chunk))=&segment.source{Some(chunk.words[segment.start..segment.end].iter().map(|words|usize::from(*words)).sum())}else{segment.rows[segment.start..segment.end].iter().try_fold(0usize,|total,row|total.checked_add(match row{ListObject::Resident(words)=>words.len(),ListObject::Addressed(handle)=>handle.words}))};self.words=self.words.and_then(|total|words.and_then(|words|total.checked_add(words)));self.len+=segment.len();self.ends.push(self.len);self.chunks.push(segment);}
 fn push(&mut self,row:ListObject){self.identity=Arc::new(Default::default());self.origin=None;let added=match &row{ListObject::Resident(words)=>words.len(),ListObject::Addressed(handle)=>handle.words};let old_words=self.words;let row=match row{ListObject::Resident(ListWords::Owned(words))=>ListObject::Resident(ListWords::Shared(words.into())),other=>other};if let Some(tail)=self.chunks.last_mut(){if tail.source.is_none()&&tail.page.is_none()&&tail.start==0&&tail.end==tail.rows.len()&&tail.end<LIST_CHUNK&&Arc::strong_count(&tail.rows)==1&&tail.resident_bytes().saturating_add(list_object_charge(&row)+std::mem::size_of::<ListObject>())<=BUDGET{tail.charge=Arc::new(Default::default());Arc::make_mut(&mut tail.rows).push(row);tail.end+=1;self.len+=1;self.words=old_words.and_then(|total|total.checked_add(added));*self.ends.last_mut().unwrap()=self.len;return;}}self.push_segment(ListSourceSegment{page:None,source:None,charge:Arc::new(Default::default()),rows:Arc::new(vec![row]),start:0,end:1,store:None});}
 // The cumulative extent directory is maintained by the actual append/splice
 // producer. Demand starts at its addressed chunk, without scanning the prefix.
 fn segments(&self,range:Range<usize>,store:Option<Arc<CodeObjectStore>>)->Vec<ListSourceSegment>{debug_assert!(range.start<=range.end&&range.end<=self.len);let mut result=Vec::new();let first=self.ends.partition_point(|&end|end<=range.start);let mut base=if first==0{0}else{self.ends[first-1]};for chunk in &self.chunks[first..]{let end=base+chunk.len();if end>range.start&&base<range.end{result.push(ListSourceSegment{page:chunk.page.clone(),source:chunk.source.clone(),charge:chunk.charge.clone(),rows:chunk.rows.clone(),start:chunk.start+range.start.saturating_sub(base),end:chunk.start+(range.end.min(end)-base),store:store.clone()});}base=end;if base>=range.end{break;}}result}
 fn retained_bytes(&self)->usize{let mut seen=std::collections::HashSet::new();let mut readers=std::collections::HashSet::new();96+self.chunks.capacity()*std::mem::size_of::<ListSourceSegment>()+self.ends.capacity()*std::mem::size_of::<usize>()+self.chunks.iter().filter(|chunk|seen.insert(Arc::as_ptr(&chunk.rows))).map(ListSourceSegment::resident_bytes).sum::<usize>()+self.chunks.iter().filter_map(|chunk|chunk.source.as_ref().map(|(reader,_)|reader).or_else(||chunk.page.as_ref().map(|(reader,_)|reader))).filter(|reader|readers.insert(Arc::as_ptr(reader))).map(|reader|reader.retained_bytes()).sum::<usize>()}
}
impl ListChunkRows{
 fn from_reader(reader:Arc<crate::list_snapshot::Reader>,store:Option<Arc<CodeObjectStore>>)->io::Result<Self>{let mut rows=Self::default();for page in reader.page_sources(){let end=page.len();rows.push_segment(ListSourceSegment{page:Some((reader.clone(),page)),source:None,charge:Arc::new(Default::default()),rows:Arc::new(Vec::new()),start:0,end,store:store.clone()});}if rows.len()!=reader.len(){return Err(invalid("list directory source extent"));}rows.origin=Some(reader);Ok(rows)}
 fn total_words(&self)->io::Result<usize>{self.chunks.iter().try_fold(0usize,|total,segment|{let words=if let Some((reader,page))=&segment.page{reader.page_words(page,segment.start,segment.end)?}else if let Some((_,chunk))=&segment.source{chunk.words[segment.start..segment.end].iter().map(|n|usize::from(*n)).sum()}else{segment.rows[segment.start..segment.end].iter().map(|row|match row{ListObject::Resident(words)=>words.len(),ListObject::Addressed(handle)=>handle.words}).sum()};total.checked_add(words).ok_or_else(||invalid("list total word overflow"))})}
 // Partial head-page ranges decode compact metadata only; whole pages carry directly.
 fn publish_segments(writer:&mut crate::list_snapshot::Writer,segments:&[ListSourceSegment])->io::Result<()>{let account=Arc::new(AllocationAccount::default());
  let _pending=account.try_reserve(1024*1024+256*std::mem::size_of::<VerifiedCodeHandle>(),BUDGET*2).ok_or_else(||io::Error::new(io::ErrorKind::Unsupported,"list snapshot pending workspace"))?;
  let mut rows=Vec::with_capacity(256);let mut bytes=0usize;
  let mut ordinal=0;while ordinal<segments.len(){let segment=&segments[ordinal];if let Some((reader,page))=&segment.page{if !rows.is_empty(){writer.rows(&rows)?;rows.clear();bytes=0;}if segment.start==0&&segment.end==page.len(){writer.carry_page(reader,reader.source_page_proof(page)?)?;}else{let chunks=reader.source_chunks(page,segment.start,segment.end)?.into_iter().map(|(chunk,start,end)|ListSourceSegment{page:None,source:Some((reader.clone(),chunk)),charge:Arc::new(Default::default()),rows:Arc::new(Vec::new()),start,end,store:segment.store.clone()}).collect::<Vec<_>>();Self::publish_segments(writer,&chunks)?;}ordinal+=1;continue;}if let Some((reader,chunk))=&segment.source{if segment.start==0&&segment.end==chunk.count{if !rows.is_empty(){writer.rows(&rows)?;rows.clear();bytes=0;}if let Some(extent)=chunk.page_start_extent(){let candidates=segments[ordinal..].iter().take(extent).take_while(|next|next.source.as_ref().is_some_and(|(source,row)|Arc::ptr_eq(source,reader)&&next.start==0&&next.end==row.count)).filter_map(|next|next.source.as_ref().map(|(_,row)|row)).collect::<Vec<_>>();if let Some((count,proof))=reader.page_proof(&candidates){writer.carry_page(reader,proof)?;ordinal+=count;continue;}}writer.carry(reader,chunk.clone())?;ordinal+=1;continue;}}for row in segment.iter(){let ListObject::Addressed(handle)=row?else{return Err(io::Error::new(io::ErrorKind::Unsupported,"resident list snapshot requires code store"));};let charge=handle.resident_bytes().saturating_mul(4).saturating_add(256);if charge>1024*1024{return Err(io::Error::new(io::ErrorKind::Unsupported,"large list recipe snapshot"));}if !rows.is_empty()&&(rows.len()>=256||bytes.saturating_add(charge)>1024*1024){writer.rows(&rows)?;rows.clear();bytes=0;}bytes+=charge;rows.push(handle);}ordinal+=1;}if !rows.is_empty(){writer.rows(&rows)?;}Ok(())}
 fn publish_snapshot(&self,store:&dm_store::Store,parent:&dm_store::ProducerStage,width:usize,code:Option<Arc<CodeObjectStore>>)->io::Result<crate::list_snapshot::Handle>{if let Some(reader)=&self.origin{if let Some(handle)=reader.carry_root(store,parent,width)?{return Ok(handle);}}let mut writer=crate::list_snapshot::Writer::new(store,width,code)?;Self::publish_segments(&mut writer,&self.chunks)?;writer.finish(parent)}
}
impl FromIterator<ListObject> for ListChunkRows {fn from_iter<T:IntoIterator<Item=ListObject>>(values:T)->Self{let mut rows=Self::default();for row in values{rows.push(row);}rows}}
/// Opaque append-only decomposition issued from actual copied list backing.
/// Retaining this value retains the immutable base and its source ownership.
pub struct VariablePairAppendParts{base:ListReferenceIdentity,row:crate::typed_table::RowLicense,pairs:Vec<[u32;2]>,_source:Arc<ListAppendSource>,_lease:AllocationReservation}
impl VariablePairAppendParts{
    pub fn base_identity(&self)->&ListReferenceIdentity{&self.base}
    pub fn suffix_pairs(&self)->&[[u32;2]]{&self.pairs}
    pub fn row_license(&self)->&crate::typed_table::RowLicense{&self.row}
}
struct ListAppendSource{base:ListObject,width:usize,prefix:crate::typed_table::RowLicense,identity:std::sync::OnceLock<ListReferenceIdentity>,charge:usize,_lease:AllocationReservation}
struct ListAppendWindow{rows:Mutex<Vec<(usize,Arc<ListAppendSource>)>>,_lease:AllocationReservation,charge:usize}
impl ListAppendWindow{
    fn snapshot(&self)->Option<Arc<Self>>{let next=Self::new()?;next.rows.lock().unwrap_or_else(|error|error.into_inner()).extend(self.rows.lock().unwrap_or_else(|error|error.into_inner()).iter().cloned());Some(next)}
    fn new()->Option<Arc<Self>>{
        let charge=64*std::mem::size_of::<(usize,Arc<ListAppendSource>)>()+512;
        let lease=initial_append_account().try_reserve(charge,BUDGET)?;
        Some(Arc::new(Self{rows:Mutex::new(Vec::with_capacity(64)),_lease:lease,charge}))
    }
}
struct ResidentIdentityProof{index:usize,width:usize,words:usize,row:crate::typed_table::RowLicense,digest:String}
struct ResidentIdentityWindow{rows:Mutex<Vec<ResidentIdentityProof>>,charge:usize,_lease:AllocationReservation}
impl ResidentIdentityWindow{
 fn new()->Option<Arc<Self>>{let charge=std::mem::size_of::<Self>()+64*(std::mem::size_of::<ResidentIdentityProof>()+256)+256;let lease=initial_append_account().try_reserve(charge,BUDGET)?;Some(Arc::new(Self{rows:Mutex::new(Vec::with_capacity(64)),charge,_lease:lease}))}
}
struct ResidentWidthProof{index:usize,words:usize,row:crate::typed_table::RowLicense,prefix:crate::typed_table::RowLicense}
struct ResidentWidthWindow{rows:Mutex<Vec<ResidentWidthProof>>,charge:usize,_lease:AllocationReservation}
impl ResidentWidthWindow{
    fn new()->Option<Arc<Self>>{
        const ROWS:usize=64;
        let bytes=std::mem::size_of::<Self>()+ROWS*(std::mem::size_of::<ResidentWidthProof>()+128)+256;
        let lease=initial_append_account().try_reserve(bytes,BUDGET)?;
        Some(Arc::new(Self{rows:Mutex::new(Vec::with_capacity(ROWS)),charge:bytes,_lease:lease}))
    }
}
pub struct ListObjectTable {versions:crate::typed_table::RowVersions,append_prefix_versions:crate::typed_table::RowVersions,resident_width:Option<Arc<ResidentWidthWindow>>,resident_identity:Mutex<Option<Arc<ResidentIdentityWindow>>>,append_sources:Mutex<Option<Arc<ListAppendWindow>>>,rows:ListChunkRows,pub(crate) store:Option<Arc<CodeObjectStore>>}
impl ListObjectTable {
    pub fn new(store:Option<Arc<CodeObjectStore>>)->Self {Self {versions:Default::default(),append_prefix_versions:Default::default(),resident_width:None,resident_identity:Mutex::new(None),append_sources:Mutex::new(None),rows:ListChunkRows::default(),store}}
    fn remember_append_source(&self,index:usize,base:ListObject,width:usize)->Option<Arc<ListAppendSource>>{
        if !matches!(width,2|4){return None;}
        let Some(prefix)=self.append_prefix_versions.license(index,self.len())else{return None;};
        let charge=list_object_charge(&base).saturating_add(std::mem::size_of::<ListAppendSource>()+1024);
        let Some(lease)=initial_append_account().try_reserve(charge,BUDGET)else{return None;};
        let mut slot=self.append_sources.lock().unwrap_or_else(|error|error.into_inner());
        if slot.is_none(){*slot=ListAppendWindow::new();}
        let Some(window)=slot.as_ref() else{return None;};
        let source=Arc::new(ListAppendSource{base,width,prefix,identity:Default::default(),charge,_lease:lease});
        let mut rows=window.rows.lock().unwrap_or_else(|error|error.into_inner());
        if let Some(old)=rows.iter_mut().find(|(id,_)|*id==index){*old=(index,Arc::clone(&source));}else{if rows.len()==64{rows.remove(0);}rows.push((index,Arc::clone(&source)));}Some(source)
    }
    pub(crate) fn observe_variable_pair_projection(&self,index:usize,width:usize)->io::Result<()> {
        let count=self.rows.word_count(index).map_err(crate::source_error::required)?;
        if count%2!=0||count>u16::MAX as usize{return Ok(());}
        // Bound an owned resident read, possible Vec->Arc normalization and
        // exact identity encoding before any optional source allocation.
        let Some(_scratch)=initial_append_account().try_reserve(count.saturating_mul(16).saturating_add(8192),BUDGET)else{return Ok(());};
        let Some(identity)=self.reference_identity(index,width).map_err(crate::source_error::required)?else{return Ok(());};
        let base=match self.rows.get_owned(index).map_err(crate::source_error::required)?{ListObject::Resident(ListWords::Owned(words))=>ListObject::Resident(ListWords::Shared(words.into())),base=>base};
        if let Some(source)=self.remember_append_source(index,base,width){let _=source.identity.set(identity);}
        Ok(())
    }
    pub(crate) fn variable_pair_append_parts(&self,index:usize,width:usize)->io::Result<Option<VariablePairAppendParts>>{
        let window=self.append_sources.lock().unwrap_or_else(|error|error.into_inner()).clone();
        let Some(window)=window else{return Ok(None);};
        let Some(source)=window.rows.lock().unwrap_or_else(|error|error.into_inner()).iter().rev().find(|(id,source)|*id==index&&source.width==width&&self.append_prefix_versions.accepts(&source.prefix,self.len())).map(|(_,source)|Arc::clone(source))else{return Ok(None);};
        let Some(row)=self.versions.license(index,self.len())else{return Ok(None);};
        let count=self.rows.word_count(index)?;
        if count>u16::MAX as usize{return Ok(None);}
        // Cover base encoding, identity cloning and the returned suffix before
        // any of those producer allocations; optional pressure declines reuse.
        let Some(lease)=initial_append_account().try_reserve(count.saturating_mul(8).saturating_add(8192),BUDGET)else{return Ok(None);};
        // The capability's immutable base, rather than a historical row ID,
        // authenticates the prefix. Snapshot branches read their actual suffix.
        let current=self.rows.get_owned(index)?;
        let (words,base_identity,added)=match (&source.base,&current){
            (ListObject::Resident(base),ListObject::Resident(current))=>{
                if base.len()%2!=0||current.len()<base.len()||(current.len()-base.len())%2!=0{return Ok(None);}
                let identity=if let Some(identity)=source.identity.get(){identity.clone()}else{
                    let identity=ListReferenceIdentity{kind:ListReferenceIdentityKind::RawBytesSHA,digest:format!("{:x}",Sha256::digest(encode(base,width)?)),words:base.len(),width};
                    let _=source.identity.set(identity.clone());identity
                };
                (current.len(),identity,&current[base.len()..])
            },
            (ListObject::Addressed(base),ListObject::Addressed(current))=>{
                if !base.valid()||!current.valid()||base.width!=width||current.width!=width{return Err(invalid("append-pair addressed shape"));}
                let Some(after)=current.projection.as_ref().filter(|recipe|recipe.version==3)else{return Ok(None);};
                let (start,prefix)=match &base.projection{None=>(0,&[][..]),Some(before)if before.version==3&&before.base_digest==after.base_digest&&before.base_words==after.base_words&&before.sites==after.sites=>(before.suffix.len(),before.prefix.as_slice()),_=>return Ok(None)};
                if after.base_digest!=base.base_handle().digest||after.prefix.as_slice()!=prefix||after.sites!=base.projection.as_ref().map_or(&[][..],|recipe|recipe.sites.as_slice())||start>after.suffix.len()||base.words%2!=0||(after.suffix.len()-start)%2!=0{return Ok(None);}
                let identity=ListReferenceIdentity{kind:match base.artifact_identity(){CodeArtifactIdentity::RawBytesSHA(_)=>ListReferenceIdentityKind::RawBytesSHA,CodeArtifactIdentity::ProjectedPlanIdentity(_)=>ListReferenceIdentityKind::ProjectedPlanIdentity},digest:base.digest.clone(),words:base.words,width};
                (current.words,identity,&after.suffix[start..])
            },_=>return Ok(None),
        };
        if words>u16::MAX as usize||base_identity.words.checked_add(added.len())!=Some(words)||added.len()/2>32{return Ok(None);}
        let pairs=added.chunks_exact(2).map(|pair|[pair[0],pair[1]]).collect();
        Ok(Some(VariablePairAppendParts{base:base_identity,row,pairs,_source:source,_lease:lease}))
    }
    fn append_source_bytes(&self)->usize{self.append_sources.lock().unwrap_or_else(|error|error.into_inner()).as_ref().map_or(0,|window|{let rows=window.rows.lock().unwrap_or_else(|error|error.into_inner());(window.charge+rows.iter().map(|(_,source)|source.charge).sum::<usize>()).div_ceil(Arc::strong_count(window).max(1))})}
    fn resident_width_valid(&self,index:usize,words:usize)->bool{
        self.resident_width.as_ref().is_some_and(|window|window.rows.lock().unwrap_or_else(|error|error.into_inner()).iter().any(|proof|proof.index==index&&proof.words==words&&self.versions.accepts(&proof.row,self.len())&&self.append_prefix_versions.accepts(&proof.prefix,self.len())))
    }
    fn remember_resident_width(&mut self,index:usize,words:usize){
        let Some(row)=self.versions.license(index,self.len())else{return;};
        let Some(prefix)=self.append_prefix_versions.license(index,self.len())else{return;};
        if self.resident_width.is_none(){self.resident_width=ResidentWidthWindow::new();}
        let Some(window)=&self.resident_width else{return;};
        let mut rows=window.rows.lock().unwrap_or_else(|error|error.into_inner());
        let proof=ResidentWidthProof{index,words,row,prefix};
        if let Some(old)=rows.iter_mut().find(|proof|proof.index==index){*old=proof;}else{if rows.len()==64{rows.remove(0);}rows.push(proof);}
    }
    fn resident_identity_bytes(&self)->usize{self.resident_identity.lock().unwrap_or_else(|error|error.into_inner()).as_ref().map_or(0,|window|window.charge.div_ceil(Arc::strong_count(window).max(1)))}
    fn resident_width_bytes(&self)->usize{self.resident_width.as_ref().map_or(0,|window|window.charge.div_ceil(Arc::strong_count(window).max(1)))}
    pub fn len(&self)->usize {self.rows.len()}
    pub(crate) fn addressed_handle(&self,index:usize)->io::Result<Option<VerifiedCodeHandle>>{Ok(match self.rows.get_owned(index)?{ListObject::Addressed(handle)=>Some(handle),ListObject::Resident(_)=>None})}
    pub fn changes_checkpoint(&self)->crate::typed_table::RowChangeCheckpoint{self.versions.checkpoint()}
    pub fn changes_since(&self,checkpoint:&crate::typed_table::RowChangeCheckpoint)->Option<Vec<std::ops::Range<usize>>>{self.versions.changes_since(checkpoint)}
    pub fn row_license(&self,index:usize)->Option<crate::typed_table::RowLicense>{self.versions.license(index,self.len())}
    pub fn accepts_row(&self,license:&crate::typed_table::RowLicense)->bool{self.versions.accepts(license,self.len())}
    pub fn append_resident(&mut self,words:impl Into<ListWords>)->usize {let id=self.len();self.versions.append(id,id+1);self.append_prefix_versions.append(id,id+1);let words=match words.into(){ListWords::Owned(words)=>ListWords::Shared(words.into()),other=>other};self.rows.push(ListObject::Resident(words));id}
    /// Positive same-source proof from currently borrowed immutable backing.
    /// Distinct allocations/representations are unknown, not unequal values.
    /// COW mutation revokes sharing; no allocation address escapes this call.
    pub fn rows_share_source(&self,left:usize,right:usize)->io::Result<Option<bool>>{
        let(lc,li)=self.rows.locate(left).ok_or_else(||invalid("list source comparison extent"))?;let(rc,ri)=self.rows.locate(right).ok_or_else(||invalid("list source comparison extent"))?;if let(Some((a,ap)),Some((b,bp)))=(&self.rows.chunks[lc].page,&self.rows.chunks[rc].page){if Arc::ptr_eq(a,b)&&ap.same_source(bp)&&li==ri{return Ok(Some(true));}}if let(Some((a,ac)),Some((b,bc)))=(&self.rows.chunks[lc].source,&self.rows.chunks[rc].source){if Arc::ptr_eq(a,b)&&ac.result.locator()==bc.result.locator()&&li==ri{return Ok(Some(true));}}
        let left_row=self.rows.get_owned(left)?;
        let right_row=self.rows.get_owned(right)?;
        if left==right{return Ok(Some(true));}
        let same=match(left_row,right_row){
            (ListObject::Resident(ListWords::Shared(a)),ListObject::Resident(ListWords::Shared(b)))=>Arc::ptr_eq(&a,&b),
            (ListObject::Addressed(a),ListObject::Addressed(b))=>a.digest==b.digest&&a.words==b.words&&a.width==b.width&&a.projection==b.projection,
            _=>false,
        };
        Ok(same.then_some(true))
    }
    /// Copy exact immutable same-table backing without materializing payloads.
    /// The new physical ID receives fresh append provenance; later mutation is COW.
    pub fn append_copy(&mut self,index:usize,width:usize)->io::Result<usize>{
        // The original copy requires one owned read; normalize that allocation
        // once so optional provenance shares the target backing without copying.
        let row=match self.rows.get_owned(index)?{ListObject::Resident(ListWords::Owned(words))=>ListObject::Resident(ListWords::Shared(words.into())),row=>row};
        let id=match &row{ListObject::Resident(words)=>self.append_resident(words.clone()),ListObject::Addressed(handle)=>self.append_verified(handle.clone())?};
        let _=self.remember_append_source(id,row,width);Ok(id)
    }
    pub fn append_verified(&mut self,handle:VerifiedCodeHandle)->io::Result<usize> {
        if !handle.valid()||self.store.is_none() {return Err(invalid("wire list handle lacks store"));}
        let id=self.len();self.versions.append(id,id+1);self.append_prefix_versions.append(id,id+1);self.rows.push(ListObject::Addressed(handle));Ok(id)
    }
    pub fn source_segments(&mut self,start:usize,end:usize)->io::Result<Vec<ListSourceSegment>> {
        if start>end||end>self.len() {return Err(invalid("list source range out of bounds"));}
        Ok(self.rows.segments(start..end,self.store.clone()))
    }
    pub fn prepare_append_source_segments(&self,segments:&[ListSourceSegment])->io::Result<Range<usize>> {
        let mut store=self.store.clone();let start=self.len();let count=segments.iter().try_fold(0usize,|count,segment|count.checked_add(segment.len())).ok_or_else(||invalid("list source count overflow"))?;
        let end=start.checked_add(count).ok_or_else(||invalid("list source count overflow"))?;u32::try_from(end).map_err(io::Error::other)?;
        // Segments are private immutable slices of a table whose addressed
        // rows passed append_verified or authenticated snapshot restoration.
        // Reusing that certificate avoids validating every unchanged handle.
        for segment in segments {if let Some(candidate)=segment.store.as_ref() {
            if store.as_ref().is_some_and(|old|!Arc::ptr_eq(old,candidate)) {return Err(invalid("foreign addressed list segment"));}store=Some(candidate.clone());
        }}
        Ok(start..end)
    }
    pub fn append_source_segments(&mut self,segments:Vec<ListSourceSegment>)->io::Result<Range<usize>> {
        let range=self.prepare_append_source_segments(&segments)?;
        if self.store.is_none() {self.store=segments.iter().find_map(|segment|segment.store.clone());}
        self.versions.append(range.start,range.end);self.append_prefix_versions.append(range.start,range.end);for segment in segments {self.rows.push_segment(segment);}Ok(range)
    }
    /// Replace an ordered slice with already certified immutable source slices.
    /// Logical ID relocation remains the caller's existing range-recipe duty.
    /// Only chunk descriptors are copied; boundary slices retain their backing.
    pub fn splice_source_segments(&mut self,range:Range<usize>,segments:Vec<ListSourceSegment>)->io::Result<Range<usize>> {
        if range.start>range.end||range.end>self.len(){return Err(invalid("list splice range out of bounds"));}
        let addition=self.prepare_append_source_segments(&segments)?.len();
        let end=self.len().checked_sub(range.len()).and_then(|n|n.checked_add(addition)).ok_or_else(||invalid("list splice count overflow"))?;
        u32::try_from(end).map_err(io::Error::other)?;
        if segments.len()>ROW_WINDOW||segments.iter().map(ListSourceSegment::resident_bytes).try_fold(0usize,usize::checked_add).is_none_or(|bytes|bytes>BUDGET){return Err(invalid("list splice replacement exceeds bound"));}
        let mut next=ListChunkRows::default();
        for segment in self.rows.segments(0..range.start,self.store.clone()){next.push_segment(segment);}
        for segment in segments{next.push_segment(segment);}
        for segment in self.rows.segments(range.end..self.len(),self.store.clone()){next.push_segment(segment);}
        if self.store.is_none(){self.store=next.chunks.iter().find_map(|segment|segment.store.clone());}
        self.versions.revoke();self.append_prefix_versions.revoke();self.rows=next;Ok(range.start..range.start+addition)
    }
    pub fn prepare_range(&self,range:Range<usize>)->io::Result<()> {
        if range.end>self.len()||range.start>range.end||range.len()>ROW_WINDOW {return Err(invalid("wire list preparation range exceeds bound"));}
        let handles:Vec<_>=self.rows.range(range).filter_map(|row|match row {Ok(ListObject::Addressed(h))=>Some(Ok(h)),Ok(_)=>None,Err(error)=>Some(Err(error))}).collect::<io::Result<Vec<_>>>()?;
        if handles.is_empty() {return Ok(());}
        let store=self.store.as_ref().ok_or_else(||invalid("wire list store missing"))?;
        store.prefetch(&handles)
    }
    pub fn read_words(&self,index:usize)->io::Result<ListWords> {
        match self.rows.get_owned(index)? {
            ListObject::Resident(words)=>Ok(words.clone()),ListObject::Addressed(h)=>{
                let bytes=self.store.as_ref().ok_or_else(||invalid("wire list store missing"))?.restore(&h)?;
                Ok(bytes[2..].chunks_exact(h.width).map(|b|if h.width==2 {u16::from_le_bytes(b.try_into().unwrap()) as u32}
                    else {u32::from_le_bytes(b.try_into().unwrap())}).collect::<Vec<_>>().into())}
        }
    }
    /// Append/prepend only the actual producer additions; immutable base words
    /// are checked by the existing code source when rendering is demanded.
    pub fn extend_words(&mut self,index:usize,added:&[u32],prepend:bool,width:usize)->io::Result<()> {
        if !matches!(width,2|4)||width==2&&added.iter().any(|word|*word>u16::MAX as u32){return Err(invalid("list extension operand width"));}
        if let Some(ListObject::Resident(current))=self.rows.get(index){
            let count=current.len().checked_add(added.len()).ok_or_else(||invalid("list extension count overflow"))?;
            // Both licenses authenticate the exact current branch. The prefix
            // license alone survives appends in divergent snapshots and cannot
            // certify their newly added words. Unknown/mutated rows still scan.
            if count>u16::MAX as usize||width==2&&!self.resident_width_valid(index,current.len())&&current.iter().any(|word|*word>u16::MAX as u32){return Err(invalid("resident list extension width/count"));}
            if added.is_empty(){if width==2{self.remember_resident_width(index,count);}return Ok(());}let total=self.rows.words;
            // Only a genuinely shared source chunk/word allocation is copied.
            // All logical checks precede COW and mutable prefix revocation.
            let ListObject::Resident(words)=self.rows.get_mut(index)?else{return Err(invalid("resident extension source changed"));};
            let words=words.to_mut();if prepend{let old_len=words.len();words.resize(count,0);words.copy_within(0..old_len,added.len());words[..added.len()].copy_from_slice(added);}else{words.extend_from_slice(added);}
            self.rows.words=total.and_then(|words|words.checked_add(added.len()));self.versions.mutate(index);if prepend{self.append_prefix_versions.mutate(index);}if width==2{self.remember_resident_width(index,count);}return Ok(());
        }
        let source=self.rows.get_owned(index)?;if added.is_empty(){return Ok(());}let output=match source{
            ListObject::Addressed(handle) if handle.width==width=>ListObject::Addressed(self.store.as_ref().ok_or_else(||invalid("list extension store missing"))?.extend_handle(&handle,added,prepend)?),
            _=>{let current=self.read_words(index)?;let count=current.len().checked_add(added.len()).ok_or_else(||invalid("list extension count overflow"))?;if count>u16::MAX as usize{return Err(invalid("list extension count bound"));}let mut words=Vec::with_capacity(count);if prepend{words.extend_from_slice(added);}words.extend_from_slice(&current);if !prepend{words.extend_from_slice(added);}encode(&words,width)?;ListObject::Resident(ListWords::Shared(words.into()))}
        };self.rows.replace(index,output)?;self.versions.mutate(index);if prepend{self.append_prefix_versions.mutate(index);}Ok(())
    }
    pub(crate) fn extension_prefix_handle(&self,index:usize,before:&ListReferenceIdentity,added:&[u32],prepend:bool)->io::Result<Option<VerifiedCodeHandle>>{
        let ListObject::Addressed(handle)=self.rows.get_owned(index)?else{return Ok(None);};if !handle.valid()||handle.width!=before.width||before.words.checked_add(added.len())!=Some(handle.words){return Ok(None);}let Some(recipe)=&handle.projection else{return Ok(None);};if recipe.version!=3{return Ok(None);}let mut previous=recipe.as_ref().clone();
        if prepend{if previous.prefix.get(..added.len())!=Some(added){return Ok(None);}previous.prefix.drain(..added.len());}else{let Some(start)=previous.suffix.len().checked_sub(added.len())else{return Ok(None);};if previous.suffix.get(start..)!=Some(added){return Ok(None);}previous.suffix.truncate(start);}
        previous.identity=Default::default();let projection=if previous.prefix.is_empty()&&previous.suffix.is_empty(){if previous.sites.is_empty(){None}else{previous.version=2;previous.base_words=0;Some(Arc::new(previous))}}else{Some(Arc::new(previous))};
        let digest=match &projection{None=>recipe.base_digest.clone(),Some(recipe)if recipe.version==2=>projection_identity(&recipe.base_digest,before.words,handle.width,&recipe.sites),Some(recipe)=>extension_identity(recipe,before.words,handle.width)};
        let output=VerifiedCodeHandle{source:handle.source.clone(),digest,words:before.words,width:handle.width,projection};let kind=match output.artifact_identity(){CodeArtifactIdentity::RawBytesSHA(_)=>ListReferenceIdentityKind::RawBytesSHA,CodeArtifactIdentity::ProjectedPlanIdentity(_)=>ListReferenceIdentityKind::ProjectedPlanIdentity};if output.valid()&&output.digest==before.digest&&kind==before.kind{Ok(Some(output))}else{Ok(None)}
    }
    pub fn project(&self,index:usize,schema:crate::list_projection::Schema)->io::Result<Vec<[u32;2]>> {
        match self.rows.get_owned(index)? {
            ListObject::Resident(words)=>crate::list_projection::derive(&words,schema),
            ListObject::Addressed(handle)=>self.store.as_ref().ok_or_else(||invalid("list projection store missing"))?.list_projection(&handle,schema),
        }
    }
    /// Whole-row replacement revokes the old row license without reading it.
    pub fn replace_resident(&mut self,index:usize,words:ListWords)->io::Result<()> {
        if index>=self.rows.len(){return Err(invalid("list ID out of range"));}
        self.versions.mutate(index);self.append_prefix_versions.mutate(index);
        let words=match words{ListWords::Owned(words)=>ListWords::Shared(words.into()),other=>other};
        self.rows.replace(index,ListObject::Resident(words))?;
        Ok(())
    }
    /// Reuse the native relocation producer for data lists too. No addressed
    /// base words are demanded merely to compose a checked sparse edit.
    pub fn relocate(&mut self,index:usize,width:usize,sites:Vec<crate::wire_relocation::RelocationSite>)->io::Result<()> {
        if sites.is_empty(){return Ok(());}
        let source=self.rows.get_owned(index)?;
        if let ListObject::Addressed(handle)=&source {
            if handle.object_width()==width {
                let plan=crate::wire_relocation::RelocationPlan::new(handle,sites)?;
                if !plan.changed(){return Ok(());}
                let store=self.store.as_ref().ok_or_else(||invalid("list relocation store missing"))?;
                let output=store.stage_deferred_projection(handle,&plan)?;
                self.rows.replace(index,ListObject::Addressed(output))?;
                self.versions.mutate(index);self.append_prefix_versions.mutate(index);return Ok(());
            }
        }
        let words=self.read_words(index)?;
        let output=crate::wire_relocation::apply_word_sites(&words,width,sites)?;
        self.replace_resident(index,output.into())
    }
    pub fn materialize_mut(&mut self,index:usize)->io::Result<&mut ListWords> {
        if index>=self.len(){return Err(invalid("wire list index out of bounds"));}
        self.versions.mutate(index);self.append_prefix_versions.mutate(index);
        if matches!(self.rows.get_owned(index)?,ListObject::Addressed(_)) {
            let words=self.read_words(index)?;self.rows.replace(index,ListObject::Resident(words))?;
        }
        match self.rows.get_mut(index)? {ListObject::Resident(words)=>Ok(words),_=>Err(invalid("wire list index out of bounds"))}
    }
}
impl WireListSource for ListObjectTable {
    fn len(&self)->usize {self.len()}
    fn resident_words(&self,index:usize)->Option<&ListWords> {match self.rows.get(index)? {ListObject::Resident(words)=>Some(words),_=>None}}
    fn reference_license(&self,index:usize,width:usize)->io::Result<Option<Arc<dyn byond_dmb::dmb::ScalarWindowIdentity>>>{
        if !matches!(width,2|4){return Err(invalid("wire list reference width"));}
        match self.rows.get_owned(index)?{
            ListObject::Resident(words)=>{
                if words.len()>u16::MAX as usize{return Err(invalid("wire list reference shape exceeds bound"));}
                // Narrow encodability requires checking every operand; keep the
                // exact encoder path rather than weakening that shape gate.
                if width==2{return Ok(None);}
            },
            ListObject::Addressed(handle)=>if !handle.valid()||handle.width!=width||self.store.is_none(){return Err(invalid("wire list reference source mismatch"));},
        }
        Ok(self.versions.range_license(index,index+1,self.len()).map(|license|Arc::new(ListReferenceWindow{width,license})as Arc<dyn byond_dmb::dmb::ScalarWindowIdentity>))
    }
    fn reference_identity(&self,index:usize,width:usize)->io::Result<Option<ListReferenceIdentity>> {
        let window=self.resident_identity.lock().unwrap_or_else(|error|error.into_inner()).clone();
        if let Some(window)=window{
            let rows=window.rows.lock().unwrap_or_else(|error|error.into_inner());
            if let Some(proof)=rows.iter().find(|proof|proof.index==index&&proof.width==width&&self.versions.accepts(&proof.row,self.len())){
                if self.rows.word_count(index)?==proof.words{return Ok(Some(ListReferenceIdentity{kind:ListReferenceIdentityKind::RawBytesSHA,digest:proof.digest.clone(),words:proof.words,width}));}
            }
        }
        let identity=match self.rows.get_owned(index)? {
            ListObject::Resident(words)=>{
                let identity=ListReferenceIdentity{kind:ListReferenceIdentityKind::RawBytesSHA,digest:format!("{:x}",Sha256::digest(encode(&words,width)?)),words:words.len(),width};
                if let Some(row)=self.versions.license(index,self.len()){
                    let mut slot=self.resident_identity.lock().unwrap_or_else(|error|error.into_inner());
                    if slot.is_none(){*slot=ResidentIdentityWindow::new();}
                    if let Some(window)=slot.as_ref(){let mut rows=window.rows.lock().unwrap_or_else(|error|error.into_inner());let proof=ResidentIdentityProof{index,width,words:identity.words,row,digest:identity.digest.clone()};if let Some(old)=rows.iter_mut().find(|old|old.index==index&&old.width==width){*old=proof;}else{if rows.len()==64{rows.remove(0);}rows.push(proof);}}
                }
                identity
            },
            ListObject::Addressed(handle)=>{
                if !handle.valid()||handle.width!=width||self.store.is_none() {return Err(invalid("wire list identity witness mismatch"));}
                ListReferenceIdentity {kind:match handle.artifact_identity(){CodeArtifactIdentity::RawBytesSHA(_)=>ListReferenceIdentityKind::RawBytesSHA,CodeArtifactIdentity::ProjectedPlanIdentity(_)=>ListReferenceIdentityKind::ProjectedPlanIdentity},digest:handle.digest.clone(),words:handle.words,width}
            }
        };Ok(Some(identity))
    }
    fn total_word_count(&self,width:usize)->io::Result<Option<usize>>{if !matches!(width,2|4){return Err(invalid("list total width"));}if self.rows.chunks.iter().any(|chunk|if let Some((reader,_))=&chunk.page{reader.width()!=width}else{chunk.source.as_ref().map_or_else(||chunk.rows.iter().any(|row|matches!(row,ListObject::Addressed(handle) if handle.object_width()!=width)),|(reader,_)|reader.width()!=width)}){return Ok(None);}Ok(Some(match self.rows.words{Some(words)=>words,None=>self.rows.total_words()?}))}
    fn word_count(&self,index:usize)->io::Result<usize>{self.rows.word_count(index)}
    fn read_wire(&self,index:usize,width:usize)->io::Result<Arc<[u8]>> {
        match self.rows.get_owned(index)? {
            ListObject::Resident(words)=>Ok(encode(&words,width)?.into()),ListObject::Addressed(h)=>{
                if h.width!=width {return Err(invalid("wire list width witness mismatch"));}
                self.store.as_ref().ok_or_else(||invalid("wire list store missing"))?.restore(&h)}
        }
    }
    fn prepare_reference_indices(&self,indices:&[usize])->io::Result<()> {
        if indices.len()>ROW_WINDOW{return Err(invalid("reference list preparation exceeds row bound"));}
        let mut handles=Vec::new();let mut seen=HashSet::new();let mut bytes=0usize;
        for &index in indices {match self.rows.get_owned(index)? {
            ListObject::Resident(_)=>{},ListObject::Addressed(handle)=>{
                if !handle.valid(){return Err(invalid("reference list handle invalid"));}
                let first=seen.insert(handle.digest.clone());
                // Projected reads charge every supplied handle's certificate,
                // including repeated plain handles in a mixed window.
                let charge=handle.resident_bytes()+if first||handle.projection.is_some(){2+handle.words*handle.width}else{0};
                bytes=bytes.checked_add(charge).ok_or_else(||invalid("reference list byte overflow"))?;
                handles.push(handle.clone());
            }
        }}
        if handles.is_empty(){return Ok(());}
        let store=self.store.as_ref().ok_or_else(||invalid("reference list store missing"))?;
        // Large valid argument tables are still supported: bounded lookahead
        // splits their reads as consumed instead of rejecting a large proc row
        // window or keeping multiple simultaneous decoded windows.
        if bytes>BUDGET||handles.len()>WINDOW {store.set_lookahead(handles)?;return Ok(());}
        store.prefetch(&handles)
    }
    fn prepare_window(&self,start:usize,max_rows:usize)->io::Result<usize> {
        let end=self.window_end(start,max_rows)?;self.prepare_range(start..end)?;Ok(end)
    }
}
impl ListObjectTable {
    fn stage_resident_range(&mut self,range:Range<usize>,width:usize,store:&Arc<CodeObjectStore>)->io::Result<()> {
        if range.start>range.end||range.end>self.rows.len(){return Err(invalid("resident staging range invalid"));}
        // Source-backed chunks are already certified addressed handles. Only
        // actual resident producer chunks are inspected/staged.
        let mut indices=Vec::new();let mut words=Vec::new();let mut bytes=0usize;
        let mut resident=Vec::new();
        if range.start<range.end {
            // The same ordered producer extents used by row demand select only
            // intersecting chunks. A per-procedure capture must not walk the
            // entire accumulated generation to stage its tiny appended range.
            let first=self.rows.ends.partition_point(|&end|end<=range.start);
            for index in first..self.rows.chunks.len(){
                let base=if index==0{0}else{self.rows.ends[index-1]};if base>=range.end{break;}
                let chunk=&self.rows.chunks[index];let end=self.rows.ends[index];
                if chunk.source.is_none()&&chunk.page.is_none()&&end>range.start{resident.push(base.max(range.start)..end.min(range.end));}
            }
        }
        for chunk_range in resident{for index in chunk_range{if let ListObject::Resident(value)=self.rows.get_owned(index)?{let charge=2+value.len()*width+256;if charge>BUDGET{return Err(invalid("resident staging object exceeds bound"));}if !indices.is_empty()&&(indices.len()>=WINDOW||bytes.saturating_add(charge)>BUDGET){let input:Vec<_>=words.iter().map(|value:&ListWords|(value.as_slice(),width)).collect();let handles=store.stage_batch(&input)?;for (id,handle) in indices.drain(..).zip(handles){self.rows.replace(id,ListObject::Addressed(handle))?;}words.clear();bytes=0;}indices.push(index);words.push(value);bytes+=charge;}}}
        if !indices.is_empty(){let input:Vec<_>=words.iter().map(|value:&ListWords|(value.as_slice(),width)).collect();let handles=store.stage_batch(&input)?;for(id,handle)in indices.into_iter().zip(handles){self.rows.replace(id,ListObject::Addressed(handle))?;}}
        Ok(())
    }
    fn window_end(&self,start:usize,max_rows:usize)->io::Result<usize> {
        if start>self.len()||max_rows==0 {return Err(invalid("invalid wire source window"));}
        let mut end=start;let mut bytes=0;let mut objects=0usize;let mut seen=HashSet::new();
        while end<self.len()&&end-start<max_rows.min(ROW_WINDOW) {
            let row=self.rows.get_owned(end)?;let handle=match &row {ListObject::Resident(_)=>None,ListObject::Addressed(handle)=>Some(handle)};
            if let Some(handle)=handle {
                if !handle.valid(){return Err(invalid("invalid wire source handle"));}
                // Equal output digests may carry distinct authenticated bases or
                // recipes. Charge every projected row conservatively so the
                // reader's recipe/base preflight cannot reject our own window.
                // Ordinary duplicate objects still share their payload charge.
                let projected=handle.projection.is_some();
                let distinct=projected||!seen.contains(&handle.digest);
                let charge=handle.resident_bytes()+if distinct{2+handle.words*handle.width}else{0};
                if end>start&&(bytes+charge>BUDGET||(distinct&&objects>=WINDOW)){break;}
                bytes+=charge;if distinct{objects+=1;}seen.insert(handle.digest.clone());
            }
            end+=1;
        }
        Ok(end)
    }
}
/// A rendezvous owns at most current + producer code windows. Disconnect
/// drops the pending read and terminates the scoped producer on every error.
struct PipelinedLists<'a> {
    lists:&'a ListObjectTable,
    receiver:Mutex<std::sync::mpsc::Receiver<io::Result<(usize,usize,ReadWindow)>>>,
    current:Mutex<(usize,usize,ReadWindow)>,
}
impl WireListSource for PipelinedLists<'_> {
    fn total_word_count(&self,width:usize)->io::Result<Option<usize>>{self.lists.total_word_count(width)}
    fn len(&self)->usize {self.lists.len()}
    fn word_count(&self,index:usize)->io::Result<usize> {self.lists.word_count(index)}
    fn resident_words(&self,index:usize)->Option<&ListWords> {self.lists.resident_words(index)}
    fn read_wire(&self,index:usize,width:usize)->io::Result<Arc<[u8]>> {
        match self.lists.rows.get_owned(index)? {
            ListObject::Resident(words)=>Ok(encode(&words,width)?.into()),
            ListObject::Addressed(handle)=>{
                if handle.width!=width {return Err(invalid("pipelined list width mismatch"));}
                let current=self.current.lock().map_err(|_|invalid("pipelined source lock poisoned"))?;
                if index<current.0||index>=current.1 {return Err(invalid("pipelined list outside current window"));}
                if let Some(recipe)=&handle.projection {if !current.2.projections.get(handle.digest()).is_some_and(|recipes|recipes.iter().any(|verified|verified==recipe)){return Err(invalid("pipelined projection certificate missing"));}}
                let bytes=current.2.rows.get(handle.digest()).cloned().ok_or_else(||invalid("pipelined code object missing"))?;
                validate_bytes(&handle,&bytes)?;Ok(bytes)
            }
        }
    }
    fn prepare_window(&self,start:usize,max_rows:usize)->io::Result<usize> {
        let expected=self.lists.window_end(start,max_rows)?;
        // The preceding window is fully consumed before accepting the next.
        // Release it first so the producer cannot race into a third live page.
        *self.current.lock().map_err(|_|invalid("pipelined source lock poisoned"))?=(0,0,ReadWindow::default());
        let next=self.receiver.lock().map_err(|_|invalid("pipelined receiver lock poisoned"))?.recv()
            .map_err(|_|io::Error::new(io::ErrorKind::BrokenPipe,"code source producer disconnected"))??;
        if next.0!=start||next.1!=expected {return Err(invalid("pipelined source order mismatch"));}
        *self.current.lock().map_err(|_|invalid("pipelined source lock poisoned"))?=next;Ok(expected)
    }
}
#[derive(Serialize,Deserialize)]
pub struct PhysicalSnapshot {version:u32,mutation_count:usize,metadata:Dmb, addressed_strings:Option<crate::string_snapshot::AddressedStrings>, named_procedures:Option<crate::procedure_names::Snapshot>, addressed_lists:Option<crate::list_snapshot::Handle>, addressed_typed:Option<crate::typed_snapshot::Snapshot>,addressed_scalars:Option<crate::scalar_snapshot::Snapshot>,addressed_sections:Option<crate::scalar_snapshot::Sections>}
#[derive(Clone,Serialize,Deserialize)]
pub(crate) enum SnapshotList {Resident(ListWords),Addressed(VerifiedCodeHandle)}
impl PhysicalSnapshot{
    pub fn ownership_keys(&self)->Vec<dm_store::Key>{let mut keys=Vec::new();keys.extend(self.string_ownership_key());keys.extend(self.list_ownership_key());keys.extend(self.named_procedure_ownership_keys());if let Some(typed)=&self.addressed_typed{keys.extend(typed.keys());}if let Some(scalars)=&self.addressed_scalars{keys.extend(scalars.keys());}if let Some(sections)=&self.addressed_sections{keys.extend(sections.keys());}keys.sort();keys.dedup();keys}
    pub fn list_ownership_key(&self)->Option<dm_store::Key>{self.addressed_lists.as_ref().map(crate::list_snapshot::Handle::ownership_key)}
    pub fn string_ownership_key(&self)->Option<dm_store::Key>{self.addressed_strings.as_ref().map(crate::string_snapshot::AddressedStrings::ownership_key)}
    pub fn named_procedure_ownership_key(&self)->Option<dm_store::Key>{self.named_procedures.as_ref().and_then(|names|names.map.ownership_key())}
    pub fn named_procedure_ownership_keys(&self)->Vec<dm_store::Key>{let mut keys=Vec::new();if let Some(names)=&self.named_procedures{keys.extend(names.map.ownership_key());if let Some(occurrences)=&names.occurrences{keys.extend(occurrences.ownership_key());}}keys.sort();keys.dedup();keys}
}
#[derive(Clone,Copy,Serialize,Deserialize,PartialEq,Eq,Hash)]
pub(crate) enum OwnerTarget {Class {class:u32,slot:u8},World,VariableFooter}
#[derive(Clone,Serialize,Deserialize)]
pub(crate) struct OwnerAttachment {pub target:OwnerTarget,pub before:u32,pub after:u32,pub before_len:usize,pub proc_index:u32,pub prepend:bool, pub variable_flags:Option<u32>,#[serde(skip)] pub before_identity:Option<ListReferenceIdentity>, pub tagged_value:Option<Vec<u32>>}
impl OwnerAttachment {pub(crate) fn word_len(&self)->usize {if let Some(value)=&self.tagged_value{1+value.len()}else if self.variable_flags.is_some(){2}else{1}}fn words(&self)->Vec<u32> {if let Some(value)=&self.tagged_value{let mut words=vec![self.proc_index];words.extend_from_slice(value);words}else{match self.variable_flags {Some(flags)=>vec![self.proc_index,flags],None=>vec![self.proc_index]}}}fn valid_tagged(&self)->bool{match &self.tagged_value{Some(words)=>self.variable_flags.is_none()&&!self.prepend&&matches!(self.target,OwnerTarget::Class{slot:3,..})&&byond_dmb::operands::Value::decode(words).is_ok_and(|(_,count)|count==words.len()),None=>true}}}
#[derive(Clone,Serialize,Deserialize)]
pub(crate) struct OwnerListPatch {pub(crate) id:u32,pub(crate) before_len:usize,pub(crate) before_digest:[u8;32],pub(crate) prepend:bool,pub(crate) words:Vec<u32>, pub(crate) variable_pairs:bool, pub(crate) before_identity:Option<ListReferenceIdentity>, pub(crate) before_source:Option<VerifiedCodeHandle>}
impl OwnerListPatch{
 pub(crate) fn source_words(&self,store:&CodeObjectStore)->io::Result<Option<Vec<u32>>>{
  match(&self.before_identity,&self.before_source){(None,None)=>Ok(None),(Some(identity),Some(handle))=>{let kind=match handle.artifact_identity(){CodeArtifactIdentity::RawBytesSHA(_)=>ListReferenceIdentityKind::RawBytesSHA,CodeArtifactIdentity::ProjectedPlanIdentity(_)=>ListReferenceIdentityKind::ProjectedPlanIdentity};if !handle.valid()||handle.words!=self.before_len||handle.words!=identity.words||handle.width!=identity.width||handle.digest!=identity.digest||kind!=identity.kind||self.before_digest!=[0;32]{return Err(invalid("owner prefix source binding"));}let bytes=store.restore(handle)?;Ok(Some(bytes[2..].chunks_exact(handle.width).map(|bytes|if handle.width==2{u16::from_le_bytes(bytes.try_into().unwrap())as u32}else{u32::from_le_bytes(bytes.try_into().unwrap())}).collect()))},_=>Err(invalid("owner prefix source incomplete"))}
 }
}
pub(crate) fn list_identity(words:&[u32])->[u8;32] {let mut hash=Sha256::new();hash.update(b"physical-owner-list-v1");hash.update((words.len() as u64).to_le_bytes());for word in words {hash.update(word.to_le_bytes());}hash.finalize().into()}
#[derive(Clone,Copy,Serialize,Deserialize,PartialEq,Eq)]
pub struct PhysicalRangeCursor {pub mutations:usize,pub header_flags:u32,pub classes:usize,pub procs:usize,pub variables:usize,pub lists:usize,pub strings:usize,pub references:usize,pub instances:usize}
#[derive(Clone,Serialize,Deserialize)]
pub struct PhysicalRange {pub(crate) attachments:Vec<OwnerAttachment>,pub(crate) patches:Vec<OwnerListPatch>,pub(crate) start:PhysicalRangeCursor,pub(crate) end:PhysicalRangeCursor,pub(crate) procs:Vec<crate::typed_table::PageSliceRef>,pub(crate) variables:Vec<crate::typed_table::PageSliceRef>,pub(crate) lists:Vec<SnapshotList>,pub(crate) strings:Vec<byond_dmb::dmb::DmString>,pub(crate) references:Vec<u32>,pub(crate) instances:Vec<byond_dmb::dmb::Instance>,#[serde(skip)] pub(crate) publication:Option<CodePublicationBarrier>}
/// Immutable effects admitted only from an image immediately after the normal
/// range capture/append proof. Semantic authorization remains the caller's
/// current graph witness; this object only avoids repeating physical replay.
pub struct PreparedPhysicalRange {
 range:Arc<PhysicalRange>,
 procs:Vec<crate::typed_table::TableSegment<Proc>>,
 variables:Vec<crate::typed_table::TableSegment<Variable>>,
 lists:Vec<ListSourceSegment>,
 pointers:Vec<(OwnerTarget,u32,u32)>,
 owners:Vec<(u32,VerifiedCodeHandle,VerifiedCodeHandle)>,
 entry_identities:HashMap<u32,ListReferenceIdentity>,
 store:Arc<CodeObjectStore>,
}
/// Bounded current allocation/owner view for ordered independently licensed
/// declaration leaves. The live image remains immutable until joined append.
pub struct VirtualRangeView {entry:PhysicalRangeCursor,cursor:PhysicalRangeCursor,footer:u32,footer_len:usize,entry_footer_len:usize,store:Arc<CodeObjectStore>}
impl VirtualRangeView {
 pub fn new(image:&WireImageBuilder)->io::Result<Self>{let footer=image.metadata.variable_footer;let footer_len=if footer==0xffff{0}else{image.lists.word_count(footer as usize)?};Ok(Self{entry:image.range_cursor(),cursor:image.range_cursor(),footer,footer_len,entry_footer_len:footer_len,store:image.lists.store.clone().ok_or_else(||invalid("virtual view store missing"))?})}
 pub fn cursor(&self)->PhysicalRangeCursor{self.cursor}
 pub fn footer_id(&self)->u32{self.footer}
 pub(crate) fn footer_len(&self)->usize{self.footer_len}
 pub(crate) fn matches(&self,image:&WireImageBuilder)->bool{self.entry==image.range_cursor()&&image.metadata.variable_footer==self.footer&&(self.footer==0xffff||image.lists.word_count(self.footer as usize).is_ok_and(|len|len==self.entry_footer_len))&&image.lists.store.as_ref().is_some_and(|store|Arc::ptr_eq(store,&self.store))}
 pub fn advance(&mut self,range:&PhysicalRange)->io::Result<()>{
  if range.start!=self.cursor||!range.supports_virtual_declarations(){return Err(invalid("virtual effect frontier/family mismatch"));}
  let mut footer=self.footer;let mut length=self.footer_len;
  for event in &range.attachments{if matches!(event.target,OwnerTarget::VariableFooter){if footer==0xffff||event.after!=footer||event.before!=footer||event.before_len!=length{return Err(invalid("virtual footer witness mismatch"));}footer=event.after;length=length.checked_add(event.word_len()).ok_or_else(||invalid("virtual footer overflow"))?;}}
  if length>u16::MAX as usize{return Err(invalid("virtual footer bound"));}self.footer=footer;self.footer_len=length;self.cursor=range.end;Ok(())
 }
}
/// One-shot prepared append. Semantic authorization stays with the caller;
/// this retains exact physical preparation only until immediate consumption.
pub struct PreparedRangeAppend {
 _content_prefix_leases:Vec<AllocationReservation>,
 range:Arc<PhysicalRange>,procs:Vec<crate::typed_table::TableSegment<Proc>>,variables:Vec<crate::typed_table::TableSegment<Variable>>,lists:Vec<ListSourceSegment>,
 targets:Vec<(OwnerTarget,u32,u32)>,prefixes:Vec<(u32,usize,Option<[u8;32]>)>,replacements:Vec<(u32,Vec<u32>)>,footer_appends:Vec<(u32,Vec<u32>)>,source_prefixes:Vec<(u32,ListReferenceIdentity)>,source_replacements:Vec<(u32,VerifiedCodeHandle)>,store:Arc<CodeObjectStore>,
}
impl PreparedRangeAppend {
 pub fn range(&self)->&PhysicalRange{&self.range}
 pub(crate) fn shared_range(&self)->Arc<PhysicalRange>{self.range.clone()}
 pub fn charge_retained(&self,ledger:&mut crate::retained_memory::RetainedMemoryLedger){
  ledger.add_owned(std::mem::size_of::<Self>()+self.targets.capacity()*std::mem::size_of::<(OwnerTarget,u32,u32)>()+self.prefixes.capacity()*std::mem::size_of::<(u32,usize,Option<[u8;32]>)>()+self.replacements.capacity()*std::mem::size_of::<(u32,Vec<u32>)>()+self.footer_appends.capacity()*std::mem::size_of::<(u32,Vec<u32>)>()+self.replacements.iter().chain(&self.footer_appends).map(|(_,words)|words.capacity()*4).sum::<usize>()+self.source_prefixes.capacity()*std::mem::size_of::<(u32,ListReferenceIdentity)>()+self.source_prefixes.iter().map(|(_,identity)|identity.digest.capacity()).sum::<usize>()+self.source_replacements.capacity()*std::mem::size_of::<(u32,VerifiedCodeHandle)>()+self.source_replacements.iter().map(|(_,handle)|handle.resident_bytes()).sum::<usize>());
  ledger.add_shared(Arc::as_ptr(&self.range),self.range.own_resident_bytes()+32);for row in self.range.procs.iter().chain(&self.range.variables){row.charge_source(ledger);}
  crate::typed_table::charge_retained_segments(&self.procs,|_|0,ledger);crate::typed_table::charge_retained_segments(&self.variables,|_|0,ledger);for segment in &self.lists{segment.charge_retained(ledger);if let Some(store)=&segment.store{store.charge_retained(ledger);}}
  ledger.add_owned(self.lists.capacity()*std::mem::size_of::<ListSourceSegment>());self.store.charge_retained(ledger);
 }
}
/// Generic ordered composition of admitted physical leaves. Children retain
/// their graph certificates at the compiler layer; this joins physical effects
/// only, and cannot authorize reuse from an old semantic root by itself.
pub struct PreparedPhysicalSubtree {children:Vec<Arc<PreparedPhysicalRange>>,start:PhysicalRangeCursor,end:PhysicalRangeCursor,pointers:Vec<(OwnerTarget,u32,u32)>,owners:Vec<(u32,Option<VerifiedCodeHandle>,VerifiedCodeHandle)>,entry_identities:HashMap<u32,ListReferenceIdentity>,store:Arc<CodeObjectStore>}
fn same_owner_handle(a:&VerifiedCodeHandle,b:&VerifiedCodeHandle)->bool{a.valid()&&b.valid()&&a.digest==b.digest&&a.words==b.words&&a.width==b.width&&a.projection==b.projection}
impl PreparedPhysicalSubtree {
 pub fn composition_metadata_bytes(&self)->usize{
  std::mem::size_of::<Self>()+self.children.capacity()*std::mem::size_of::<Arc<PreparedPhysicalRange>>()+self.pointers.capacity()*std::mem::size_of::<(OwnerTarget,u32,u32)>()+self.owners.capacity()*std::mem::size_of::<(u32,Option<VerifiedCodeHandle>,VerifiedCodeHandle)>()+self.owners.iter().map(|(_,before,after)|before.as_ref().map_or(0,VerifiedCodeHandle::resident_bytes)+after.resident_bytes()).sum::<usize>()+self.entry_identities.capacity()*(std::mem::size_of::<(u32,ListReferenceIdentity)>()+16)+self.entry_identities.values().map(|identity|identity.digest.capacity()).sum::<usize>()
 }
 pub fn start(&self)->PhysicalRangeCursor{self.start}
 pub fn end(&self)->PhysicalRangeCursor{self.end}
 pub fn compose(children:&[Arc<PreparedPhysicalRange>])->io::Result<Self>{
  if children.is_empty()||children.len()>64{return Err(invalid("prepared subtree child count exceeds bound"));}
  let mut entry_identities=HashMap::new();
  let first=&children[0];let start=first.range.start;let mut end=start;let mut pointers=Vec::<(OwnerTarget,u32,u32)>::new();let mut pointer_slots=HashMap::new();let mut owners=Vec::<(u32,Option<VerifiedCodeHandle>,VerifiedCodeHandle)>::new();let mut owner_slots=HashMap::new();let mut charge=children.len()*64;
  for(child_index,child)in children.iter().enumerate(){
   if child.range.start!=end||!Arc::ptr_eq(&first.store,&child.store){return Err(invalid("prepared subtree allocation/store chain mismatch"));}
   for &(target,before,after)in &child.pointers{if let Some(&slot)=pointer_slots.get(&target){let prior:&mut(OwnerTarget,u32,u32)=&mut pointers[slot];if prior.2!=before{return Err(invalid("prepared subtree owner pointer chain mismatch"));}prior.2=after;}else{pointer_slots.insert(target,pointers.len());pointers.push((target,before,after));charge+=96;}}
   for(id,before,after)in &child.owners{
    if let Some(&slot)=owner_slots.get(id){let prior:&mut(u32,Option<VerifiedCodeHandle>,VerifiedCodeHandle)=&mut owners[slot];if !same_owner_handle(&prior.2,before){return Err(invalid("prepared subtree owner content chain mismatch"));}prior.2=after.clone();}
    else{let external=(*id as usize)<start.lists;if !external{
      let source=children[..child_index].iter().find(|source|(*id as usize)>=source.range.start.lists&&(*id as usize)<source.range.end.lists).ok_or_else(||invalid("prepared subtree internal owner missing"))?;
      let mut local=*id as usize-source.range.start.lists;let mut row=None;for segment in &source.lists{if local<segment.len(){row=Some(segment.row(segment.start+local)?);break;}local-=segment.len();}
      let matches=match row{Some(ListObject::Addressed(handle))=>same_owner_handle(&handle,before),Some(ListObject::Resident(words))=>words.len()==before.words&&format!("{:x}",Sha256::digest(encode(&words,before.width)?))==before.digest,_=>false};
      if !matches{return Err(invalid("prepared subtree internal owner source mismatch"));}
     }
     if external{if let Some(identity)=child.entry_identities.get(id){entry_identities.insert(*id,identity.clone());charge=charge.saturating_add(identity.digest.capacity());}}
     owner_slots.insert(*id,owners.len());owners.push((*id,external.then(||before.clone()),after.clone()));charge=charge.saturating_add(before.resident_bytes()+after.resident_bytes()+128);
    }
   }
   if charge.saturating_add(entry_identities.capacity()*(std::mem::size_of::<(u32,ListReferenceIdentity)>()+16))>BUDGET{return Err(invalid("prepared subtree effects exceed bound"));}end=child.range.end;
  }
  Ok(Self{children:children.to_vec(),start,end,pointers,owners,entry_identities,store:first.store.clone()})
 }
 pub fn charge_retained(&self,ledger:&mut crate::retained_memory::RetainedMemoryLedger){ledger.add_owned(self.entry_identities.capacity()*(std::mem::size_of::<(u32,ListReferenceIdentity)>()+16)+self.entry_identities.values().map(|identity|identity.digest.capacity()).sum::<usize>());ledger.add_owned(std::mem::size_of::<Self>()+self.children.capacity()*std::mem::size_of::<Arc<PreparedPhysicalRange>>()+self.pointers.capacity()*std::mem::size_of::<(OwnerTarget,u32,u32)>()+self.owners.capacity()*std::mem::size_of::<(u32,Option<VerifiedCodeHandle>,VerifiedCodeHandle)>()+self.owners.iter().map(|(_,before,after)|before.as_ref().map_or(0,VerifiedCodeHandle::resident_bytes)+after.resident_bytes()).sum::<usize>());for child in &self.children{child.charge_retained(ledger);}}
}
#[derive(Default,Clone,Copy,Debug)]
pub struct PreparedReplayStats {pub hits:usize,pub cursor:usize,pub store:usize,pub pointer:usize,pub kind:usize,pub content:usize,pub errors:usize}
fn prepared_stats()->&'static Mutex<PreparedReplayStats>{static STATS:std::sync::OnceLock<Mutex<PreparedReplayStats>>=std::sync::OnceLock::new();STATS.get_or_init(||Mutex::new(PreparedReplayStats::default()))}
pub fn prepared_replay_stats()->PreparedReplayStats{*prepared_stats().lock().unwrap_or_else(|error|error.into_inner())}
fn prepared_observation(update:impl FnOnce(&mut PreparedReplayStats)){update(&mut prepared_stats().lock().unwrap_or_else(|error|error.into_inner()));}
impl PreparedReplayStats {pub fn since(self,previous:Self)->Self{Self{hits:self.hits.saturating_sub(previous.hits),cursor:self.cursor.saturating_sub(previous.cursor),store:self.store.saturating_sub(previous.store),pointer:self.pointer.saturating_sub(previous.pointer),kind:self.kind.saturating_sub(previous.kind),content:self.content.saturating_sub(previous.content),errors:self.errors.saturating_sub(previous.errors)}}}
impl PreparedPhysicalRange {
 pub fn range(&self)->&PhysicalRange {&self.range}
 pub fn resident_bytes(&self)->usize {let mut ledger=crate::retained_memory::RetainedMemoryLedger::new();self.charge_retained(&mut ledger);ledger.bytes()}
 pub fn charge_retained(&self,ledger:&mut crate::retained_memory::RetainedMemoryLedger) {
    let slices=|rows:&Vec<crate::typed_table::PageSliceRef>|rows.capacity()*std::mem::size_of::<crate::typed_table::PageSliceRef>()+rows.iter().map(|row|row.page.digest.capacity()).sum::<usize>();
    let range_bytes=std::mem::size_of::<PhysicalRange>()+32+slices(&self.range.procs)+slices(&self.range.variables)
    +self.range.lists.capacity()*std::mem::size_of::<SnapshotList>()+self.range.lists.iter().map(|row|match row{SnapshotList::Resident(words)=>words.capacity()*4,SnapshotList::Addressed(handle)=>handle.resident_bytes()}).sum::<usize>()
    +self.range.attachments.capacity()*std::mem::size_of::<OwnerAttachment>()
    +self.range.patches.capacity()*std::mem::size_of::<OwnerListPatch>()+self.range.patches.iter().map(|patch|patch.words.capacity()*4+patch.before_identity.as_ref().map_or(0,|identity|identity.digest.capacity())+patch.before_source.as_ref().map_or(0,VerifiedCodeHandle::resident_bytes)).sum::<usize>()
    +self.range.strings.capacity()*std::mem::size_of::<byond_dmb::dmb::DmString>()
    +self.range.references.capacity()*4+self.range.instances.capacity()*std::mem::size_of::<byond_dmb::dmb::Instance>();
    let range_bytes=range_bytes+self.range.attachments.iter().filter_map(|event|event.before_identity.as_ref()).map(|identity|identity.digest.capacity()).sum::<usize>()+self.range.attachments.iter().filter_map(|event|event.tagged_value.as_ref()).map(|words|words.capacity()*4).sum::<usize>();
    ledger.add_shared(Arc::as_ptr(&self.range),range_bytes);for row in self.range.procs.iter().chain(&self.range.variables){row.charge_source(ledger);}
    for row in &self.range.strings{let(ptr,bytes)=row.data.allocation();ledger.add_shared(ptr,bytes);}
    ledger.add_owned(self.entry_identities.capacity()*(std::mem::size_of::<(u32,ListReferenceIdentity)>()+16)+self.entry_identities.values().map(|identity|identity.digest.capacity()).sum::<usize>());
    ledger.add_owned(std::mem::size_of::<Self>()+32+self.lists.capacity()*std::mem::size_of::<ListSourceSegment>()+self.owners.capacity()*std::mem::size_of::<(u32,VerifiedCodeHandle,VerifiedCodeHandle)>()+self.owners.iter().map(|(_,before,after)|before.resident_bytes()+after.resident_bytes()).sum::<usize>()+self.pointers.capacity()*std::mem::size_of::<(OwnerTarget,u32,u32)>());
    for segment in &self.lists {segment.charge_retained(ledger);if let Some(store)=&segment.store {store.charge_retained(ledger);}}
    crate::typed_table::charge_retained_segments(&self.procs,|_|0,ledger);crate::typed_table::charge_retained_segments(&self.variables,|_|0,ledger);
    self.store.charge_retained(ledger);
 }

}
/// One explicit output flush owns these bounded receipts; no global validity cache.
pub struct OutputPayloadAdopter {typed:crate::typed_pages::TypedPayloadAdopter,code:Vec<(dm_store::Store,String,VerifiedCodeHandle)>,account:Arc<AllocationAccount>,leases:Vec<AllocationReservation>}
impl Default for OutputPayloadAdopter{fn default()->Self{let account=Arc::new(AllocationAccount::default());Self{typed:crate::typed_pages::TypedPayloadAdopter::with_account(account.clone()),code:Vec::new(),account,leases:Vec::new()}}}
impl OutputPayloadAdopter {
 // Fixed stack census avoids allocating another optional ownership index.
 // Existing stage leases own process admission; this is a local lifetime bound,
 // not a second aggregate reservation for those already admitted allocations.
 fn receipt_stage_bytes(&self)->Option<usize>{
  let mut stages:[Option<&dm_store::ProducerStage>;64]=std::array::from_fn(|_|None);
  let mut count=0usize;let mut bytes=0usize;
  for source in self.typed.receipt_sources().chain(self.code.iter().filter_map(|(_,_,handle)|handle.source.as_ref())){
   let Some(stage)=source.stage.as_ref()else{continue;};
   if stages[..count].iter().flatten().any(|old|old.same_owner(stage)){continue;}
   if count==stages.len(){return None;}
   bytes=bytes.checked_add(stage.retained_bytes())?;
   if bytes>1024*1024{return None;}
   stages[count]=Some(stage);count+=1;
  }
  Some(bytes)
 }
 /// Bound optional receipts retained between publication drains. Any declined
 /// reuse returns to the original authenticated adoption path next time.
 pub fn bound_retained_receipts(&mut self){if self.receipt_stage_bytes().is_none(){self.clear_receipts();}}
 pub fn retained_bytes(&self)->usize{
  std::mem::size_of::<Self>().saturating_add(self.account.live_bytes()).saturating_add(self.receipt_stage_bytes().unwrap_or(1024*1024+1))
 }
 fn clear_receipts(&mut self){self.typed.clear_receipts();self.code=Vec::new();self.leases=Vec::new();}
 fn adopt_code(&mut self,rows:&mut [VerifiedCodeHandle],target:&dm_store::Store,stage:&dm_store::ProducerStage,code:Option<&CodeObjectStore>)->io::Result<Vec<dm_store::Key>> {
  let charge=rows.iter().fold(64*2048usize,|sum,row|sum.saturating_add(row.resident_bytes().saturating_mul(3)));
  let _scratch=match self.account.try_reserve(charge,8*1024*1024){Some(lease)=>lease,None=>{self.clear_receipts();self.account.try_reserve(charge,8*1024*1024).ok_or_else(||io::Error::new(io::ErrorKind::Unsupported,"code cohort metadata pressure"))?}};
  let mut origins=Vec::with_capacity(rows.len());
  for row in rows.iter_mut(){let base=row.base_handle();let origin=if let Some(source)=&base.source{(source.store.as_ref().filter(|store|store.database_path()==source.database).ok_or_else(||crate::source_error::required(invalid("cohort code source")))?.clone(),source.namespace.clone())}else{(code.ok_or_else(||io::Error::new(io::ErrorKind::Unsupported,"cohort raw code source"))?.store.clone(),"raw-code-producer-v2".into())};
   if let Some((_,_,old))=self.code.iter().find(|(store,namespace,old)|store.same_store(&origin.0)&&namespace==&origin.1&&old.base_handle().digest==base.digest&&old.base_handle().words==base.words&&old.width==base.width&&old.source.as_ref().is_some_and(|source|source.store.as_ref().is_some_and(|store|store.same_store(target)))){row.source=old.source.clone();}
   origins.push(origin);
  }
  let mut producer=CodePayloadAdopter::with_account(self.account.clone());
  let keys=match producer.adopt(rows,target,stage,code){Ok(keys)=>keys,Err(error)if error.kind()==io::ErrorKind::Unsupported&&!crate::source_error::is_required_source_error(&error)=>{drop(producer);self.clear_receipts();CodePayloadAdopter::with_account(self.account.clone()).adopt(rows,target,stage,code)?},Err(error)=>return Err(error)};
  for (row,(origin,namespace)) in rows.iter().zip(origins){if self.code.len()>=2048{break;}if self.code.iter().any(|(store,kind,old)|store.same_store(&origin)&&kind==&namespace&&old.base_handle().digest==row.base_handle().digest&&old.base_handle().words==row.base_handle().words&&old.width==row.width){continue;}let charge=row.resident_bytes().saturating_add(namespace.capacity()+origin.database_path().as_os_str().len()*4+1024);if let Some(lease)=self.account.try_reserve(charge,8*1024*1024){self.code.push((origin,namespace,row.clone()));self.leases.push(lease);}}
  Ok(keys)
 }
}
impl PhysicalRange {
    /// Adopt actual payloads into the persisted parent's Store before serializing.
    pub fn adopt_payloads(&mut self,store:&dm_store::Store,stage:&dm_store::ProducerStage)->io::Result<Vec<dm_store::Key>>{self.adopt_payloads_with(&mut OutputPayloadAdopter::default(),store,stage)}
    pub fn adopt_payloads_with(&mut self,adopter:&mut OutputPayloadAdopter,store:&dm_store::Store,stage:&dm_store::ProducerStage)->io::Result<Vec<dm_store::Key>>{
      // Keep the range publisher's frontier proportional to ownership groups,
      // not every raw payload in every range. Handles retain their actual leaf
      // stage until the complete persisted parent takes over its closure.
      let account=Arc::new(AllocationAccount::default());
      let groups=self.procs.len().div_ceil(64).checked_add(self.variables.len().div_ceil(64)).and_then(|n|n.checked_add(self.lists.len().div_ceil(64))).and_then(|n|n.checked_add(self.patches.len().div_ceil(64))).ok_or_else(||invalid("range ownership group overflow"))?;
      let metadata=groups.checked_mul(1024).and_then(|n|n.checked_add(64*2048)).ok_or_else(||invalid("range ownership metadata overflow"))?;
      let _metadata=account.try_reserve(metadata,8*1024*1024).ok_or_else(||io::Error::new(io::ErrorKind::Unsupported,"range ownership metadata pressure"))?;
      let mut keys=std::collections::BTreeSet::new();
      for rows in [&mut self.procs,&mut self.variables]{for rows in rows.chunks_mut(64){
        let leaf=store.begin_producer_stage(None)?;
        let mut children=std::collections::BTreeSet::new();
        let mut pages=rows.iter().map(|row|row.page.clone()).collect::<Vec<_>>();children.extend(adopter.typed.adopt(&mut pages,store,&leaf)?);for(row,page)in rows.iter_mut().zip(pages){row.page=page;}
        if !children.is_empty(){keys.insert(leaf.handoff_owned_group(&children.into_iter().collect::<Vec<_>>(),stage)?);}
      }}
      let code=self.publication.as_ref().map(|barrier|barrier.store.as_ref());
      for rows in self.lists.chunks_mut(64){
        let charge=rows.iter().try_fold(64*2048usize,|total,row|total.checked_add(match row{SnapshotList::Addressed(handle)=>handle.resident_bytes().checked_mul(3)?,_=>0})).ok_or_else(||invalid("range code adoption metadata overflow"))?;
        let _scratch=account.try_reserve(charge,8*1024*1024).ok_or_else(||io::Error::new(io::ErrorKind::Unsupported,"range code adoption metadata pressure"))?;
        let mut handles=rows.iter().filter_map(|row|match row{SnapshotList::Addressed(handle)=>Some(handle.clone()),_=>None}).collect::<Vec<_>>();
        if handles.is_empty(){continue;}
        let leaf=store.begin_producer_stage(None)?;
        let children=adopter.adopt_code(&mut handles,store,&leaf,code)?;
        keys.insert(leaf.handoff_owned_group(&children,stage)?);
        let mut handles=handles.into_iter();for row in rows{if let SnapshotList::Addressed(handle)=row{*handle=handles.next().ok_or_else(||invalid("range adoption row correspondence"))?;}}
      }
      for rows in self.patches.chunks_mut(64){
        let charge=rows.iter().try_fold(64*2048usize,|total,row|total.checked_add(row.before_source.as_ref().map_or(Some(0),|handle|handle.resident_bytes().checked_mul(3))?)).ok_or_else(||invalid("range patch adoption metadata overflow"))?;
        let _scratch=account.try_reserve(charge,8*1024*1024).ok_or_else(||io::Error::new(io::ErrorKind::Unsupported,"range patch adoption metadata pressure"))?;
        let mut handles=rows.iter().filter_map(|row|row.before_source.clone()).collect::<Vec<_>>();
        if handles.is_empty(){continue;}
        let leaf=store.begin_producer_stage(None)?;
        let children=adopter.adopt_code(&mut handles,store,&leaf,code)?;
        keys.insert(leaf.handoff_owned_group(&children,stage)?);
        let mut handles=handles.into_iter();for row in rows{if let Some(handle)=&mut row.before_source{*handle=handles.next().ok_or_else(||invalid("range patch adoption row correspondence"))?;}}
      }
      Ok(keys.into_iter().collect())
    }
    /// Complete bounded payload leaf groups across a parent publication cohort.
    /// Returned roots must be attached to every corresponding parent before it
    /// publishes. A shared root may own sibling payloads, never sibling semantics.
    pub fn adopt_payloads_many_with(ranges:&mut [&mut Self],adopter:&mut OutputPayloadAdopter,store:&dm_store::Store,stage:&dm_store::ProducerStage)->io::Result<Vec<Vec<dm_store::Key>>>{
      const LIMIT:usize=1024*1024;
      if ranges.len()>32{return Err(io::Error::new(io::ErrorKind::Unsupported,"range adoption cohort count"));}
      let references=ranges.iter().try_fold(0usize,|n,r|n.checked_add(r.procs.len())?.checked_add(r.variables.len())?.checked_add(r.lists.len())?.checked_add(r.patches.len())).ok_or_else(||invalid("range adoption cohort overflow"))?;
      let account=Arc::new(AllocationAccount::default());
      // Charge root copies as well as the bounded borrowed-reference windows.
      let allowance=references.checked_mul(1024).and_then(|n|n.checked_add(64*2048)).ok_or_else(||invalid("range adoption cohort metadata overflow"))?;
      let _metadata=account.try_reserve(allowance,8*1024*1024).ok_or_else(||io::Error::new(io::ErrorKind::Unsupported,"range adoption cohort metadata pressure"))?;
      let mut roots=vec![Vec::new();ranges.len()];
      {
        let mut rows=ranges.iter_mut().enumerate().flat_map(|(i,r)|r.procs.iter_mut().chain(r.variables.iter_mut()).map(move |row|(i,&mut row.page))).peekable();
        while rows.peek().is_some(){
          let mut window=Vec::with_capacity(64);let mut bytes=0usize;
          while let Some((_,page))=rows.peek(){let next=bytes.checked_add(page.encoded_bytes).ok_or_else(||invalid("typed cohort extent overflow"))?;if !window.is_empty()&&(window.len()==64||next>LIMIT){break;}bytes=next;window.push(rows.next().unwrap());}
          let leaf=store.begin_producer_stage(None)?;
          let mut pages=window.iter().map(|(_,page)|(**page).clone()).collect::<Vec<_>>();
          let children=adopter.typed.adopt(&mut pages,store,&leaf)?;
          let root=leaf.handoff_owned_group(&children,stage)?;
          for ((owner,page),adopted) in window.into_iter().zip(pages){*page=adopted;if roots[owner].last()!=Some(&root){roots[owner].push(root.clone());}}
        }
      }
      {
        let mut rows=ranges.iter_mut().enumerate().flat_map(|(i,r)|{let code=r.publication.as_ref().map(|barrier|barrier.store.clone());r.lists.iter_mut().filter_map(|row|match row{SnapshotList::Addressed(h)=>Some(h),_=>None}).chain(r.patches.iter_mut().filter_map(|p|p.before_source.as_mut())).map(move |h|(i,h,code.clone()))}).peekable();
        while rows.peek().is_some(){
          let mut window=Vec::with_capacity(64);let mut bytes=0usize;let mut charge=64*2048usize;
          let mut raw_source:Option<Arc<CodeObjectStore>>=None;
          while let Some((_,handle,code))=rows.peek(){
            // Fresh handles have no persisted source yet. Use only the exact
            // producer carried by their range, and never mix raw authorities.
            if handle.source.is_none(){
              let source=code.as_ref().ok_or_else(||io::Error::new(io::ErrorKind::Unsupported,"range code producer unavailable"))?;
              if raw_source.as_ref().is_some_and(|old|!Arc::ptr_eq(old,source)){break;}
            }
            let base_words=handle.projection.as_ref().filter(|recipe|recipe.version==3).map_or(handle.words,|recipe|recipe.base_words);let extent=base_words.checked_mul(handle.width).and_then(|n|n.checked_add(34)).ok_or_else(||invalid("code cohort extent overflow"))?;
            let next=bytes.checked_add(extent).ok_or_else(||invalid("code cohort extent overflow"))?;
            if !window.is_empty()&&(window.len()==64||next>LIMIT){break;}
            if handle.source.is_none(){raw_source=code.clone();}
            charge=charge.checked_add(handle.resident_bytes().checked_mul(3).ok_or_else(||invalid("code cohort metadata overflow"))?).ok_or_else(||invalid("code cohort metadata overflow"))?;
            bytes=next;window.push(rows.next().unwrap());
          }
          let _scratch=account.try_reserve(charge,8*1024*1024).ok_or_else(||io::Error::new(io::ErrorKind::Unsupported,"code cohort metadata pressure"))?;
          let mut handles=window.iter().map(|(_,handle,_)|(**handle).clone()).collect::<Vec<_>>();
          let leaf=store.begin_producer_stage(None)?;
          let children=adopter.adopt_code(&mut handles,store,&leaf,raw_source.as_deref())?;
          let root=leaf.handoff_owned_group(&children,stage)?;
          for ((owner,handle,_),adopted) in window.into_iter().zip(handles){*handle=adopted;if roots[owner].last()!=Some(&root){roots[owner].push(root.clone());}}
        }
      }
      Ok(roots)
    }
    /// Capacity allowance for source descriptor replacement during adoption.
    /// Payload and shared ownership leases are charged by their producers.
    pub fn payload_adoption_metadata_bytes(&self,target:&dm_store::Store)->usize {
      let target_path=target.database_path().as_os_str().len().saturating_mul(4);
      let typed=self.procs.iter().chain(&self.variables).fold(0usize,|bytes,row|bytes.saturating_add(row.page.source.as_ref().map_or(0,|source|source.database.capacity().saturating_mul(4).saturating_add(source.namespace.capacity()))).saturating_add(target_path).saturating_add(512));
      typed.saturating_add(self.lists.len().saturating_add(self.patches.len()).saturating_mul(target_path.saturating_add(512)))
    }
    /// Parent authentication supplies the only runtime Store authority.
    pub fn bind_payload_source(&mut self,store:&dm_store::Store)->io::Result<()>{Self::bind_payload_sources_many(&mut [self],store)}
    /// Authenticate only actual payload sources, in bounded windows. Accepted
    /// parent ownership must remain live throughout this call.
    pub fn bind_payload_sources_many(ranges:&mut [&mut Self],store:&dm_store::Store)->io::Result<()>{
      let account=Arc::new(AllocationAccount::default());
      let _scratch=account.try_reserve(1024*1024,1024*1024).ok_or_else(||io::Error::new(io::ErrorKind::Unsupported,"payload binding workspace"))?;
      let mut pending=Vec::with_capacity(64);
      for range in ranges {
        for row in range.procs.iter_mut().chain(range.variables.iter_mut()) {if let Some(source)=&mut row.page.source {if source.namespace.starts_with("owned-"){validate_binding_source(source,store,true)?;pending.push((source,row.page.digest.clone()));if pending.len()==64{bind_payload_source_window(&mut pending,store)?;}}}}
        for row in &mut range.lists {if let SnapshotList::Addressed(handle)=row {let digest=handle.base_handle().digest;if let Some(source)=&mut handle.source{validate_binding_source(source,store,false)?;pending.push((source,digest));if pending.len()==64{bind_payload_source_window(&mut pending,store)?;}}}}
        for patch in &mut range.patches {if let Some(handle)=&mut patch.before_source {let digest=handle.base_handle().digest;if let Some(source)=&mut handle.source{validate_binding_source(source,store,false)?;pending.push((source,digest));if pending.len()==64{bind_payload_source_window(&mut pending,store)?;}}}}
      }
      bind_payload_source_window(&mut pending,store)
    }

 pub fn supports_virtual_declarations(&self)->bool{
  self.attachments.iter().all(|event|event.valid_tagged()&&!event.prepend&&match event.target{OwnerTarget::Class{slot:3|4,..}=>event.before==0xffff||(event.before as usize)>=self.start.lists,OwnerTarget::VariableFooter=>event.variable_flags.is_some()&&event.before!=0xffff&&event.before==event.after,_=>false})
   &&self.patches.iter().all(|patch|patch.variable_pairs&&!patch.prepend&&patch.before_digest==[0;32]&&self.attachments.iter().any(|event|matches!(event.target,OwnerTarget::VariableFooter)&&event.before==patch.id&&event.after==patch.id))
 }
 /// Ordered declaration effects share the exact footer prefix and retain
 /// every attachment; private class lists remain allocation-owned leaves.
 pub fn compose_ordered_effects(parts:Vec<Self>)->io::Result<Self>{
  if parts.is_empty()||parts.len()>64{return Err(invalid("ordered effect child bound"));}
  let total=parts.iter().try_fold(0usize,|sum,range|sum.checked_add(range.own_resident_bytes())).ok_or_else(||invalid("ordered effect accounting overflow"))?;if total>BUDGET{return Err(invalid("ordered effect bound"));}
  let mut parts=parts.into_iter();let mut joined=parts.next().ok_or_else(||invalid("ordered effects empty"))?;
  if !joined.supports_virtual_declarations(){return Err(invalid("ordered owner family unsupported"));}
  let barrier=joined.publication.as_ref().ok_or_else(||invalid("ordered effect publication missing"))?.identity();
  for next in parts{
   if !next.supports_virtual_declarations()||joined.end!=next.start||next.publication.as_ref().map(CodePublicationBarrier::identity)!=Some(barrier){return Err(invalid("ordered effect frontier/store mismatch"));}
   for patch in next.patches{if let Some(old)=joined.patches.iter_mut().find(|old|old.id==patch.id){if !old.variable_pairs||!patch.variable_pairs||old.before_len.checked_add(old.words.len())!=Some(patch.before_len){return Err(invalid("ordered footer prefix mismatch"));}old.words.extend(patch.words);}else{joined.patches.push(patch);}}
   joined.attachments.extend(next.attachments);joined.procs.extend(next.procs);joined.variables.extend(next.variables);joined.lists.extend(next.lists);joined.strings.extend(next.strings);joined.references.extend(next.references);joined.instances.extend(next.instances);joined.end=next.end;
  }
  if joined.own_resident_bytes()>BUDGET{return Err(invalid("ordered effect capacity bound"));}Ok(joined)
 }
 pub fn is_allocation_only(&self)->bool{self.attachments.is_empty()&&self.patches.is_empty()&&self.start.mutations==self.end.mutations}
 /// Join ordered current allocation effects, preserving all table/ID order.
 /// Current compiler query roots authorize leaves; this checks physical shape.
 pub fn compose_allocation_only(parts:Vec<Self>)->io::Result<Self>{
  if parts.is_empty()||parts.len()>64{return Err(invalid("allocation composition child bound"));}
  let total=parts.iter().try_fold(0usize,|sum,range|sum.checked_add(range.own_resident_bytes())).ok_or_else(||invalid("allocation composition accounting overflow"))?;
  if total>BUDGET{return Err(invalid("allocation composition exceeds bound"));}
  let mut parts=parts.into_iter();let mut joined=parts.next().ok_or_else(||invalid("allocation composition empty"))?;
  if !joined.is_allocation_only(){return Err(invalid("allocation composition owner effects unsupported"));}
  let barrier=joined.publication.as_ref().ok_or_else(||invalid("allocation composition publication authority missing"))?.identity();
  for next in parts{
   if !next.is_allocation_only()||joined.end!=next.start||next.publication.as_ref().map(CodePublicationBarrier::identity)!=Some(barrier){return Err(invalid("allocation composition frontier/store mismatch"));}
   joined.procs.extend(next.procs);joined.variables.extend(next.variables);joined.lists.extend(next.lists);joined.strings.extend(next.strings);joined.references.extend(next.references);joined.instances.extend(next.instances);joined.end=next.end;
  }
  if joined.own_resident_bytes()>BUDGET{return Err(invalid("allocation composition capacity bound"));}
  Ok(joined)
 }
 pub fn own_resident_bytes(&self)->usize{
  let pages=|rows:&Vec<crate::typed_table::PageSliceRef>|rows.capacity()*std::mem::size_of::<crate::typed_table::PageSliceRef>()+rows.iter().map(|row|row.page.digest.capacity()).sum::<usize>();
  std::mem::size_of::<Self>()+pages(&self.procs)+pages(&self.variables)+self.lists.capacity()*std::mem::size_of::<SnapshotList>()+self.lists.iter().map(|list|match list{SnapshotList::Resident(words)=>words.capacity()*4,SnapshotList::Addressed(handle)=>handle.resident_bytes()}).sum::<usize>()+self.attachments.capacity()*std::mem::size_of::<OwnerAttachment>()+self.attachments.iter().map(|event|event.tagged_value.as_ref().map_or(0,|words|words.capacity()*4)+event.before_identity.as_ref().map_or(0,|identity|identity.digest.capacity())).sum::<usize>()+self.patches.capacity()*std::mem::size_of::<OwnerListPatch>()+self.patches.iter().map(|patch|patch.words.capacity()*4+patch.before_identity.as_ref().map_or(0,|identity|identity.digest.capacity())+patch.before_source.as_ref().map_or(0,VerifiedCodeHandle::resident_bytes)).sum::<usize>()+self.strings.capacity()*std::mem::size_of::<byond_dmb::dmb::DmString>()+self.strings.iter().map(|row|row.data.allocation().1).sum::<usize>()+self.references.capacity()*4+self.instances.capacity()*std::mem::size_of::<byond_dmb::dmb::Instance>()
 }
}
impl PhysicalRange {
    /// Reuse authenticated immutable payload pages after the linker has proved
    /// its complete observed-ID projection unchanged. This changes allocation
    /// metadata only; append still checks current owner-prefix and typed effects.
    pub fn rebase_unchanged_payload(&self,cursor:PhysicalRangeCursor,strings:Vec<byond_dmb::dmb::DmString>)->io::Result<Self>{
        if self.start.header_flags&0x4000_0000!=cursor.header_flags&0x4000_0000
            ||self.strings.len()!=strings.len()||self.strings.iter().zip(&strings).any(|(old,new)|old.data!=new.data||old.long_chunks!=new.long_chunks){return Err(invalid("unchanged payload allocation/string policy differs"));}
        let shift=|old_start:usize,old_end:usize,new_start:usize|new_start.checked_add(old_end.checked_sub(old_start).ok_or_else(||invalid("unchanged payload reversed cursor"))?).ok_or_else(||invalid("unchanged payload cursor overflow"));
        for(old_start,old_end,new_start)in[(self.start.procs,self.end.procs,cursor.procs),(self.start.lists,self.end.lists,cursor.lists)]{let end=shift(old_start,old_end,new_start)?;if old_start!=new_start&&((old_start<=0xffff&&old_end>0xffff)||(new_start<=0xffff&&end>0xffff)){return Err(invalid("unchanged payload reserved inventory policy changed"));}}
        let mut range=self.clone();range.start=cursor;
        range.end=PhysicalRangeCursor{classes:cursor.classes,mutations:shift(self.start.mutations,self.end.mutations,cursor.mutations)?,header_flags:cursor.header_flags|(self.end.header_flags&0x4000_0000),procs:shift(self.start.procs,self.end.procs,cursor.procs)?,variables:shift(self.start.variables,self.end.variables,cursor.variables)?,lists:shift(self.start.lists,self.end.lists,cursor.lists)?,strings:shift(self.start.strings,self.end.strings,cursor.strings)?,references:shift(self.start.references,self.end.references,cursor.references)?,instances:shift(self.start.instances,self.end.instances,cursor.instances)?};
        range.strings=strings;Ok(range)
    }
}
impl PhysicalRange {pub fn end(&self)->PhysicalRangeCursor {self.end} pub fn strings(&self)->&[byond_dmb::dmb::DmString] {&self.strings} 
 pub fn start(&self)->PhysicalRangeCursor {self.start}pub fn publication_barrier(&self)->Option<CodePublicationBarrier> {self.publication.clone()}pub fn release_publication(&mut self) {self.publication=None;}}
/// Immediate immutable effect/list snapshot with typed rows still staged.
/// Finalize one bounded source-order owner window before publishing locators.
pub struct RangeCaptureToken {range:PhysicalRange,procs:crate::typed_table::TypedTable<Proc>,variables:crate::typed_table::TypedTable<Variable>}
impl RangeCaptureToken {
    pub fn start(&self)->PhysicalRangeCursor {self.range.start}
    pub fn end(&self)->PhysicalRangeCursor {self.range.end}
    /// Conservative own payload charge. Shared producer store buffers are owned
    /// by the live assembly image and its one publication-barrier arena.
    pub fn resident_bytes(&self)->usize {
        self.range.lists.iter().map(|list|128+match list {SnapshotList::Resident(words)=>words.capacity()*4,SnapshotList::Addressed(handle)=>handle.resident_bytes()}).sum::<usize>()+self.range.attachments.len()*std::mem::size_of::<OwnerAttachment>()+self.range.attachments.iter().filter_map(|event|event.before_identity.as_ref()).map(|identity|identity.digest.capacity()).sum::<usize>()+self.range.attachments.iter().filter_map(|event|event.tagged_value.as_ref()).map(|words|words.capacity()*4).sum::<usize>()+self.range.patches.iter().map(|patch|patch.words.capacity()*4+128+patch.before_identity.as_ref().map_or(0,|identity|identity.digest.capacity())+patch.before_source.as_ref().map_or(0,VerifiedCodeHandle::resident_bytes)).sum::<usize>()
        +self.range.strings.iter().map(|row|row.data.allocation().1).sum::<usize>()+self.range.references.capacity()*4+self.range.instances.capacity()*std::mem::size_of::<byond_dmb::dmb::Instance>()
        +self.procs.len()*std::mem::size_of::<Proc>()+self.variables.len()*std::mem::size_of::<Variable>()+256
    }
    /// Unsealed current producer metadata; not a durable publication handle.
    pub fn captured_range(&self)->&PhysicalRange{&self.range}
    /// Conservative preallocation bound for schema traversal of this frozen
    /// token. Reads only captured counts; no payload hydration or durable proof.
    /// The caller supplies the maximum key length its external resolver emits.
    pub fn schema_site_allocation_bound(&self,max_external_key_bytes:usize)->usize {
        use crate::range_relocation::RangeSite;
        let words=self.range.lists.iter().fold(0usize,|total,list|total.saturating_add(match list{SnapshotList::Resident(words)=>words.len(),SnapshotList::Addressed(handle)=>handle.word_count()}));
        let patch_words=self.range.patches.iter().fold(0usize,|total,patch|total.saturating_add(patch.words.len()));
        // Four procedure strings plus three list fields; each owned list can
        // contribute locals, arguments and tagged initial-value references.
        let sites=self.procs.len().saturating_mul(7)
            .saturating_add(self.variables.len().saturating_mul(2))
            .saturating_add(self.range.references.len())
            .saturating_add(self.range.instances.len().saturating_mul(2))
            .saturating_add(self.range.attachments.len().saturating_mul(5))
            .saturating_add(self.range.patches.len())
            .saturating_add(patch_words.saturating_mul(2))
            .saturating_add(words.saturating_mul(3));
        let key=max_external_key_bytes.max(10).max(self.range.strings.iter().map(|row|row.data.len()).max().unwrap_or(0));
        sites.saturating_mul(std::mem::size_of::<RangeSite>().saturating_mul(2).saturating_add(key.saturating_mul(2)).saturating_add(128))
            .saturating_add(words.saturating_add(patch_words).saturating_mul(24))
            .saturating_add(self.procs.len().min(1024).saturating_mul(std::mem::size_of::<Proc>()))
            .saturating_add(self.variables.len().min(1024).saturating_mul(std::mem::size_of::<Variable>()))
            .saturating_add(4096)
    }
    pub fn schema_sites<F>(&self,builder:&WireImageBuilder,external:F)->io::Result<Vec<crate::range_relocation::RangeSite>>
    where F:FnMut(crate::range_relocation::TableKind,u32)->io::Result<crate::range_relocation::RangeOperand>{self.range.schema_sites_with_tables(builder,&self.procs,&self.variables,external)}
    pub fn finish_batch(tokens:Vec<Self>)->io::Result<Vec<PhysicalRange>> {
        let started=std::time::Instant::now();
        if tokens.len()>1024||tokens.iter().try_fold(0usize,|sum,token|sum.checked_add(token.resident_bytes())).ok_or_else(||invalid("range capture charge overflow"))?>BUDGET {return Err(invalid("range capture window exceeds budget"));}
        if tokens.is_empty(){return Ok(Vec::new());}
        let proc_store=tokens[0].procs.backing_store().ok_or_else(||invalid("range capture proc backing missing"))?;
        let variable_store=tokens[0].variables.backing_store().ok_or_else(||invalid("range capture variable backing missing"))?;
        let mut procs=crate::typed_table::TypedTable::default().with_backing(Some(proc_store.clone()));
        let mut variables=crate::typed_table::TypedTable::default().with_backing(Some(variable_store.clone()));
        let mut ranges=Vec::with_capacity(tokens.len());let mut offsets=Vec::with_capacity(tokens.len());
        for mut token in tokens {
            if !token.procs.backing_store().is_some_and(|store|Arc::ptr_eq(&store,&proc_store))||!token.variables.backing_store().is_some_and(|store|Arc::ptr_eq(&store,&variable_store)){return Err(invalid("range capture window mixes typed stores"));}
            let p=procs.len();let v=variables.len();procs.append_segments(token.procs.segments()?)?;variables.append_segments(token.variables.segments()?)?;
            offsets.push((p,procs.len(),v,variables.len()));ranges.push(token.range);
        }
        // Stage all resident rows before the two durability barriers. Returning
        // only addressed slices ensures later owner reopening cannot change them.
        let proc_pages=procs.export_portable_slices(0,procs.len())?;let variable_pages=variables.export_portable_slices(0,variables.len())?;
        let mut sealed_procs=crate::typed_table::TypedTable::default().with_backing(Some(proc_store.clone()));sealed_procs.append_page_slices(proc_store,proc_pages)?;
        let mut sealed_variables=crate::typed_table::TypedTable::default().with_backing(Some(variable_store.clone()));sealed_variables.append_page_slices(variable_store,variable_pages)?;
        for (range,(p0,p1,v0,v1)) in ranges.iter_mut().zip(offsets) {range.procs=sealed_procs.export_page_slices(p0,p1)?;range.variables=sealed_variables.export_page_slices(v0,v1)?;}
        if std::env::var_os("DM_BUILD_TRACE").is_some(){eprintln!("DM_BUILD_TRACE typed range capture batch: ranges={} proc_rows={} variable_rows={} seconds={:.3}",ranges.len(),sealed_procs.len(),sealed_variables.len(),started.elapsed().as_secs_f64());}
        Ok(ranges)
    }
}
// Runtime producer licenses, excluded from wire identity. Exact shared row
// provenance preserves old windows through append while distinguishing branches.
#[derive(Clone)]
pub(crate) struct ScalarReferenceVersions([crate::typed_table::RowVersions;5]);
impl Default for ScalarReferenceVersions{fn default()->Self{Self(std::array::from_fn(|_|Default::default()))}}
struct ListReferenceWindow {width:usize,license:crate::typed_table::RowRangeLicense}
impl byond_dmb::dmb::ScalarWindowIdentity for ListReferenceWindow {
 fn as_any(&self)->&dyn std::any::Any{self}
 fn matches(&self,other:&dyn byond_dmb::dmb::ScalarWindowIdentity)->bool{other.as_any().downcast_ref::<Self>().is_some_and(|other|self.width==other.width&&self.license.matches(&other.license))}
 fn resident_bytes(&self)->usize{std::mem::size_of::<Self>()+self.license.resident_bytes()+32}
}
struct RecordReferenceWindow {role:byond_dmb::dmb::RecordReferenceRole,license:crate::typed_table::RowRangeLicense}
impl byond_dmb::dmb::ScalarWindowIdentity for RecordReferenceWindow {
 fn as_any(&self)->&dyn std::any::Any{self}
 fn matches(&self,other:&dyn byond_dmb::dmb::ScalarWindowIdentity)->bool{other.as_any().downcast_ref::<Self>().is_some_and(|other|self.role==other.role&&self.license.matches(&other.license))}
 fn resident_bytes(&self)->usize{std::mem::size_of::<Self>()+self.license.resident_bytes()+32}
}
struct ScalarReferenceWindow {role:byond_dmb::dmb::ScalarReferenceRole,license:crate::typed_table::RowRangeLicense}
impl byond_dmb::dmb::ScalarWindowIdentity for ScalarReferenceWindow {
 fn as_any(&self)->&dyn std::any::Any{self}
 fn matches(&self,other:&dyn byond_dmb::dmb::ScalarWindowIdentity)->bool{other.as_any().downcast_ref::<Self>().is_some_and(|other|self.role==other.role&&self.license.matches(&other.license))}
 fn resident_bytes(&self)->usize{std::mem::size_of::<Self>()+32+self.license.resident_bytes()}
}
impl ScalarReferenceVersions {
 fn index(role:byond_dmb::dmb::ScalarReferenceRole)->usize{use byond_dmb::dmb::ScalarReferenceRole::*;match role{Mob=>0,Instance=>1,Grid=>2,MapObject=>3,ProcedureReference=>4}}
 pub(crate) fn revoke(&mut self,role:byond_dmb::dmb::ScalarReferenceRole){self.0[Self::index(role)].revoke();}
 fn append(&mut self,role:byond_dmb::dmb::ScalarReferenceRole,start:usize,added:usize){let versions=&mut self.0[Self::index(role)];if let Some(end)=start.checked_add(added){versions.append(start,end);}else{versions.revoke();}
  // Optional provenance shares the existing bounded metadata window. Pressure
  // mints fresh baselines; it never rejects or drops actual scalar rows.
  if self.bytes()>BUDGET/2{for versions in &mut self.0{versions.revoke();}}
 }
 pub(crate) fn mutate(&mut self,role:byond_dmb::dmb::ScalarReferenceRole,index:usize){self.0[Self::index(role)].mutate(index);}
 fn bytes(&self)->usize{self.0.iter().map(crate::typed_table::RowVersions::bytes).sum()}
 fn identity(&self,_metadata:&Dmb,references:usize,instances:usize,mobs:usize,grid:usize,map_objects:usize,role:byond_dmb::dmb::ScalarReferenceRole,start:usize,end:usize)->io::Result<Option<Arc<dyn byond_dmb::dmb::ScalarWindowIdentity>>>{
  use byond_dmb::dmb::ScalarReferenceRole::*;let count=match role{Mob=>mobs,Instance=>instances,Grid=>grid,MapObject=>map_objects,ProcedureReference=>references};
  if start>end||end>count||end-start>256{return Err(invalid("scalar reference window extent"));}
  Ok(self.0[Self::index(role)].range_license(start,end,count).map(|license|Arc::new(ScalarReferenceWindow{role,license})as Arc<dyn byond_dmb::dmb::ScalarWindowIdentity>))
 }
}
pub struct WireImage {native_windows:Option<Arc<crate::native_windows::NativeWindows>>,pub(crate) scalar_references:ScalarReferenceVersions,pub(crate) grid:crate::scalar_snapshot::Column<byond_dmb::dmb::GridRun>,pub(crate) mobs:crate::scalar_snapshot::Column<byond_dmb::dmb::MobType>,pub(crate) map_objects:crate::scalar_snapshot::Column<byond_dmb::dmb::MapObject>,pub(crate) resources:crate::scalar_snapshot::Column<byond_dmb::dmb::ResourceRef>,pub(crate) references:crate::scalar_snapshot::Column<u32>,pub(crate) instances:crate::scalar_snapshot::Column<byond_dmb::dmb::Instance>,strings:crate::string_table::StringObjectTable,metadata:Dmb,lists:ListObjectTable,classes:crate::typed_table::TypedTable<Class>,procs:crate::typed_table::TypedTable<Proc>,variables:crate::typed_table::TypedTable<Variable>}
/// Exact live suffix of an immutable declaration prefix. The guard checks
/// every other physical input; matching dense lengths alone is insufficient.
#[derive(Serialize)]
pub struct BindingAppendDelta<'a> {
    resources:[u8;32],
    strings:&'a [byond_dmb::dmb::DmString],
    base_strings:usize,base_variables:usize,base_procedures:usize,
    variables:Vec<Variable>,procedures:Vec<Proc>,
}
/// Mutable physical assembly. Actual list objects occupy every table slot;
/// code handles never masquerade as empty logical lists.
#[derive(Default)]
struct MobLookupIndex {
 classes:Vec<u32>,first:HashMap<u32,usize>,checkpoint:Option<crate::typed_table::RowChangeCheckpoint>,
 account:Arc<AllocationAccount>,lease:Option<AllocationReservation>,
}
/// Runtime-only proof issued by the actual initial-value list producer.
/// Its exact producer branch and small lease survive the corresponding owner capture.
pub struct InitialAppendCheckpoint {
    class:u32,id:u32,words:usize,width:usize,
    prefix:crate::typed_table::RowLicense,
    store:Option<Arc<CodeObjectStore>>,
    _lease:crate::retained_memory::AllocationReservation,
}
impl InitialAppendCheckpoint {pub fn word_count(&self)->usize{self.words}}
fn initial_append_account()->Arc<crate::retained_memory::AllocationAccount>{
    static ACCOUNT:std::sync::OnceLock<Arc<crate::retained_memory::AllocationAccount>>=std::sync::OnceLock::new();
    ACCOUNT.get_or_init(||Arc::new(Default::default())).clone()
}
pub struct WireImageBuilder {inheritance_lookup:Mutex<crate::inheritance_lookup::InheritanceLookup>,mob_lookup:Mutex<MobLookupIndex>,native_windows:Option<Arc<crate::native_windows::NativeWindows>>,pub(crate) scalar_references:ScalarReferenceVersions,pub(crate) grid:crate::scalar_snapshot::Column<byond_dmb::dmb::GridRun>,pub(crate) mobs:crate::scalar_snapshot::Column<byond_dmb::dmb::MobType>,pub(crate) map_objects:crate::scalar_snapshot::Column<byond_dmb::dmb::MapObject>,pub(crate) resources:crate::scalar_snapshot::Column<byond_dmb::dmb::ResourceRef>,pub(crate) references:crate::scalar_snapshot::Column<u32>,pub(crate) instances:crate::scalar_snapshot::Column<byond_dmb::dmb::Instance>,named_procedures:crate::procedure_names::Producer,pub(crate) string_prefix:crate::typed_table::PrefixVersion,mutation_count:usize,attachments:VecDeque<OwnerAttachment>,pub(crate) metadata:Dmb,pub(crate) strings:crate::string_table::StringObjectTable,pub(crate) lists:ListObjectTable,pub(crate) classes:crate::typed_table::TypedTable<Class>,pub(crate) procs:crate::typed_table::TypedTable<Proc>,pub(crate) variables:crate::typed_table::TypedTable<Variable>}
impl WireImageBuilder {
    pub(crate) fn record_scalar_append(&mut self,role:byond_dmb::dmb::ScalarReferenceRole,start:usize){self.scalar_references.append(role,start,1);}
    pub(crate) fn append_scalar_reference(&mut self,row:u32)->io::Result<()>{let start=self.references.len();self.references.append(row)?;self.scalar_references.append(byond_dmb::dmb::ScalarReferenceRole::ProcedureReference,start,1);crate::assembly::AssemblyImage::promote_object_ids(self);Ok(())}
    pub(crate) fn append_scalar_instance(&mut self,row:byond_dmb::dmb::Instance)->io::Result<()>{let start=self.instances.len();self.instances.append(row)?;self.scalar_references.append(byond_dmb::dmb::ScalarReferenceRole::Instance,start,1);crate::assembly::AssemblyImage::promote_object_ids(self);Ok(())}
    pub fn bind_native_wire_windows(&mut self,store:dm_store::Store,scope:String){self.native_windows=Some(crate::native_windows::NativeWindows::new(store,scope));}
    pub(crate) fn revoke_scalar_section(&mut self,section:&str){use byond_dmb::dmb::ScalarReferenceRole::*;let role=match section{"mobs"=>Mob,"instances"=>Instance,"grid"=>Grid,"map_objects"=>MapObject,"proc_references"=>ProcedureReference,_=>return};self.scalar_references.revoke(role);}
    pub fn from_native(mut image:Dmb,store:Option<Arc<CodeObjectStore>>)->Self {
        // Canonical assembly uses one fixed physical operand width, independent
        // of edit history and later table growth. Native import stays exact.
        image.header.flags|=0x4000_0000;
        let grid=crate::scalar_snapshot::Column::resident(std::mem::take(&mut image.grid));let mobs=crate::scalar_snapshot::Column::resident(std::mem::take(&mut image.mobs));let map_objects=crate::scalar_snapshot::Column::resident(std::mem::take(&mut image.map_objects));let resources=crate::scalar_snapshot::Column::resident(std::mem::take(&mut image.resources));let references=crate::scalar_snapshot::Column::resident(std::mem::take(&mut image.proc_references));let instances=crate::scalar_snapshot::Column::resident(std::mem::take(&mut image.instances));
        let strings=crate::string_table::StringObjectTable::from_rows(std::mem::take(&mut image.strings));
        let lists=std::mem::take(&mut image.lists);
        let classes=crate::typed_table::TypedTable::from_rows(std::mem::take(&mut image.classes)).with_backing(store.as_ref().and_then(|store|crate::typed_pages::TypedPages::open_with_factory(&store.root,store.store.cache_factory(),"wire-class-v1",1024*1024,|_|0).map(|pages|pages.with_projection(crate::typed_projection::CLASS_VALUE_LISTS)).ok()).map(|pages|Arc::new(Mutex::new(pages))));
        let procs=crate::typed_table::TypedTable::from_rows(std::mem::take(&mut image.procs)).with_backing(store.as_ref().and_then(|store|crate::typed_pages::TypedPages::open_with_factory(&store.root,store.store.cache_factory(),"wire-proc-v1",1024*1024,|_|0).map(|pages|pages.with_projection(crate::typed_projection::PROCEDURE_NAMES)).ok()).map(|pages|Arc::new(Mutex::new(pages))));
        let variables=crate::typed_table::TypedTable::from_rows(std::mem::take(&mut image.variables)).with_backing(store.as_ref().and_then(|store|crate::typed_pages::TypedPages::open_with_factory(&store.root,store.store.cache_factory(),"wire-variable-v1",1024*1024,|_|0).map(|pages|pages.with_projection(crate::typed_projection::PROCEDURE_VALUES)).ok()).map(|pages|Arc::new(Mutex::new(pages))));
        Self {inheritance_lookup:Default::default(),mob_lookup:Default::default(),native_windows:None,scalar_references:Default::default(),grid,mobs,map_objects,resources,references,instances,named_procedures:Default::default(),string_prefix:Default::default(),mutation_count:0,attachments:VecDeque::new(),strings,metadata:image,classes,procs,variables,lists:ListObjectTable {versions:Default::default(),append_prefix_versions:Default::default(),resident_width:None,resident_identity:Mutex::new(None),append_sources:Mutex::new(None),rows:lists.into_iter().map(ListObject::Resident).collect(),store}}
    }
    /// Capture the actual producer's append-only prefix provenance. Neither
    /// resident words nor addressed recipes are copied/read to mint this proof.
    pub fn initial_append_checkpoint(&self,class:u32)->io::Result<Option<InitialAppendCheckpoint>> {
        let id=self.classes.get(class as usize)?.lists_and_procs[3];if id==0xffff{return Ok(None);}
        let Some(lease)=initial_append_account().try_reserve(std::mem::size_of::<InitialAppendCheckpoint>()+256,BUDGET)else{return Ok(None);};
        let Some(prefix)=self.lists.append_prefix_versions.license(id as usize,self.lists.len())else{return Ok(None);};
        let words=self.lists.word_count(id as usize)?;
        let width=if self.metadata.header.flags&0x4000_0000!=0{4}else{2};
        if words>u16::MAX as usize{return Err(invalid("initial prefix word count invalid"));}
        Ok(Some(InitialAppendCheckpoint{class,id,words,width,prefix,store:self.lists.store.clone(),_lease:lease}))
    }
    /// Exact suffix additions remain checked by the semantic consumer. This
    /// license proves only that no producer operation changed the old prefix.
    pub fn accepts_initial_append(&self,proof:&InitialAppendCheckpoint)->io::Result<bool> {
        let same_store=match(&self.lists.store,&proof.store){(None,None)=>true,(Some(current),Some(old))=>Arc::ptr_eq(current,old),_=>false};
        if !same_store||self.classes.get(proof.class as usize)?.lists_and_procs[3]!=proof.id
            ||proof.width!=if self.metadata.header.flags&0x4000_0000!=0{4}else{2}
            ||!self.lists.append_prefix_versions.accepts(&proof.prefix,self.lists.len()){return Ok(false);}
        Ok(self.lists.word_count(proof.id as usize)? >= proof.words)
    }
    pub(crate) fn record_owner_attachment(&mut self,event:OwnerAttachment) {self.mutation_count=self.mutation_count.saturating_add(1);self.attachments.push_back(event);while self.attachments.len()>4096 {self.attachments.pop_front();}}
    pub fn range_cursor(&self)->PhysicalRangeCursor {PhysicalRangeCursor {mutations:self.mutation_count,header_flags:self.metadata.header.flags,classes:self.classes.len(),procs:self.procs.len(),variables:self.variables.len(),lists:self.lists.len(),strings:self.strings.len(),references:self.references.len(),instances:self.instances.len()}}
    pub fn export_range(&mut self,start:PhysicalRangeCursor)->io::Result<PhysicalRange> {
        RangeCaptureToken::finish_batch(vec![self.capture_range(start)?])?.pop().ok_or_else(||invalid("range capture disappeared"))
    }
    pub fn capture_range(&mut self,start:PhysicalRangeCursor)->io::Result<RangeCaptureToken> {
        let phase=std::time::Instant::now();
        let end=self.range_cursor();
        if end.header_flags&!0x4000_0000!=start.header_flags&!0x4000_0000 {return Err(invalid("physical range changes unsupported header flags"));}
        if start.classes!=end.classes {return Err(invalid("physical range changes class table"));}
        if start.procs>end.procs||start.variables>end.variables||start.lists>end.lists||start.strings>end.strings||start.references>end.references||start.instances>end.instances {return Err(invalid("invalid physical range cursor"));}
        let count=end.mutations.checked_sub(start.mutations).ok_or_else(||invalid("physical mutation cursor reversed"))?;
        if count>self.attachments.len() {return Err(invalid("physical mutation window expired"));}
        let attachments:Vec<_>=self.attachments.iter().skip(self.attachments.len()-count).cloned().collect();
        let mut final_targets=HashMap::new();for event in &attachments {final_targets.insert(event.target,event.after);}
        for (target,expected) in final_targets {let actual=match target {OwnerTarget::Class {class,slot}=>self.classes.get(class as usize)?.lists_and_procs[slot as usize],OwnerTarget::World=>self.metadata.world.ids[3],OwnerTarget::VariableFooter=>self.metadata.variable_footer};if actual!=expected {return Err(invalid("owner pointer changed outside recorded attachments"));}}
        let mut groups=HashMap::<u32,Vec<&OwnerAttachment>>::new();
        for event in &attachments {if event.before==event.after&&(event.after as usize)<start.lists {groups.entry(event.after).or_default().push(event);}}
        let mut ids:Vec<_>=groups.keys().copied().collect();ids.sort_unstable();
        let scratch=attachments.capacity()*std::mem::size_of::<OwnerAttachment>()+attachments.iter().map(|event|event.before_identity.as_ref().map_or(0,|identity|identity.digest.capacity())+event.tagged_value.as_ref().map_or(0,|words|words.capacity()*4)).sum::<usize>()+groups.capacity()*(std::mem::size_of::<(u32,Vec<&OwnerAttachment>)>()+16)+groups.values().map(|events|events.capacity()*std::mem::size_of::<&OwnerAttachment>()).sum::<usize>()+ids.capacity()*4+ids.len()*std::mem::size_of::<OwnerListPatch>()+4096;
        if scratch>BUDGET{return Err(io::Error::new(io::ErrorKind::Unsupported,"owner capture metadata budget"));}let mut patch_bytes=scratch;let mut patches=Vec::with_capacity(ids.len());
        for id in ids {let events=&groups[&id];let first=events[0];let mut length=first.before_len;
            for event in events {if event.prepend!=first.prepend||event.variable_flags.is_some()!=first.variable_flags.is_some()||event.tagged_value.is_some()!=first.tagged_value.is_some()||!event.valid_tagged()||event.before_len!=length{return Err(invalid("owner list mutation sequence mismatch"));}length=length.checked_add(event.word_len()).ok_or_else(||invalid("owner mutation size overflow"))?;}
            let mut produced_words:Vec<_>=events.iter().flat_map(|event|event.words()).collect();if first.prepend{produced_words.reverse();}
            if let Some(identity)=&first.before_identity{
                let source_charge=self.lists.addressed_handle(id as usize)?.map_or(0,|handle|handle.resident_bytes());let admission=source_charge.saturating_add(identity.digest.capacity()).saturating_add(produced_words.capacity()*4).saturating_add(512);
                if patch_bytes.saturating_add(admission)>BUDGET{return Err(io::Error::new(io::ErrorKind::Unsupported,"owner prefix recipe capture budget"));}
                if identity.words==first.before_len{if let Some(before_source)=self.lists.extension_prefix_handle(id as usize,identity,&produced_words,first.prepend)?{
                    patch_bytes+=admission;patches.push(OwnerListPatch{id,before_len:first.before_len,before_digest:[0;32],prepend:first.prepend,words:produced_words,variable_pairs:first.variable_flags.is_some(),before_identity:Some(identity.clone()),before_source:Some(before_source)});continue;
                }}
            }
            let addition_charge=produced_words.capacity()*4+128;if patch_bytes.saturating_add(addition_charge).saturating_add(length.saturating_mul(4))>BUDGET{return Err(io::Error::new(io::ErrorKind::Unsupported,"owner capture additions/transient budget"));}patch_bytes+=addition_charge;
            if first.variable_flags.is_some() {
                let words=produced_words;
                if words.len()*4>BUDGET||length>u16::MAX as usize{return Err(invalid("footer additions exceed bound"));}
                let current=self.lists.materialize_mut(id as usize)?;
                if current.len()!=length||current.get(first.before_len..)!=Some(words.as_slice()){return Err(invalid("footer append content mismatch"));}
                patches.push(OwnerListPatch {id,before_len:first.before_len,before_digest:[0;32],prepend:false,words,variable_pairs:true,before_identity:None,before_source:None});
                continue;
            }
            if self.lists.word_count(id as usize)?.checked_mul(4).is_none_or(|bytes|bytes>BUDGET) {return Err(invalid("owner mutation list exceeds bound"));}
            let current=self.lists.read_words(id as usize)?;if current.len()!=length {return Err(invalid("owner list changed outside recorded attachments"));}
            let words=produced_words;
            let (before,added)=if first.prepend {(&current[words.len()..],&current[..words.len()])}else {(&current[..first.before_len],&current[first.before_len..])};
            if added!=words {return Err(invalid("owner list mutation content mismatch"));}
            patches.push(OwnerListPatch {id,before_len:before.len(),before_digest:list_identity(before),prepend:first.prepend,words,variable_pairs:first.variable_flags.is_some(),before_identity:None,before_source:None});
        }
        let attachment_seconds=phase.elapsed().as_secs_f64();let phase=std::time::Instant::now();
        let proc_store=self.procs.backing_store().ok_or_else(||invalid("range capture proc backing missing"))?;
        let variable_store=self.variables.backing_store().ok_or_else(||invalid("range capture variable backing missing"))?;
        let mut proc_rows=crate::typed_table::TypedTable::default().with_backing(Some(proc_store));proc_rows.append_segments(self.procs.slice_segments(start.procs,end.procs)?)?;
        let mut variable_rows=crate::typed_table::TypedTable::default().with_backing(Some(variable_store));variable_rows.append_segments(self.variables.slice_segments(start.variables,end.variables)?)?;
        let procs=Vec::new();let variables=Vec::new();
        let typed_seconds=phase.elapsed().as_secs_f64();let phase=std::time::Instant::now();
        let mut lists=Vec::with_capacity(end.lists-start.lists);
        let width=if self.metadata.header.flags&0x4000_0000!=0 {4}else {2};
        if let Some(store)=self.lists.store.clone(){self.lists.stage_resident_range(start.lists..end.lists,width,&store)?;}
        for row in self.lists.rows.range(start.lists..end.lists) {let row=row?;
            lists.push(match row {ListObject::Addressed(handle)=>SnapshotList::Addressed(handle.clone()),ListObject::Resident(words)=>SnapshotList::Resident(words.clone())});
        }
        let list_seconds=phase.elapsed().as_secs_f64();let phase=std::time::Instant::now();
        // The range's consumer batches dependency commits before publishing
        // locators. Do not force one code-leaf transaction per source window.
        if std::env::var_os("DM_BUILD_TRACE").is_some() {
            #[derive(Default)]struct Totals {ranges:usize,attachment:f64,typed:f64,lists:f64,flush:f64,pages:usize,objects:usize}
            static TOTALS:std::sync::OnceLock<Mutex<Totals>>=std::sync::OnceLock::new();
            let mut totals=TOTALS.get_or_init(||Mutex::new(Totals::default())).lock().unwrap_or_else(|error|error.into_inner());
            totals.ranges+=1;totals.attachment+=attachment_seconds;totals.typed+=typed_seconds;totals.lists+=list_seconds;totals.flush+=phase.elapsed().as_secs_f64();totals.pages+=proc_rows.len()+variable_rows.len();totals.objects+=lists.len();
            eprintln!("DM_BUILD_TRACE physical range export totals: ranges={} attachment_seconds={:.3} typed_seconds={:.3} list_seconds={:.3} flush_seconds={:.3} typed_rows={} list_objects={}",totals.ranges,totals.attachment,totals.typed,totals.lists,totals.flush,totals.pages,totals.objects);
        }
        Ok(RangeCaptureToken {range:PhysicalRange {attachments,patches,start,end,procs,variables,lists,strings:self.strings.appended_rows(start.strings).ok_or_else(||invalid("string capture crosses immutable prefix"))?.to_vec(),references:self.references.collect_range(start.references,end.references)?,instances:self.instances.collect_range(start.instances,end.instances)?,publication:self.lists.store.as_ref().map(|store|CodePublicationBarrier {store:store.clone()})},procs:proc_rows,variables:variable_rows})
    }
    pub fn append_range(&mut self,range:&PhysicalRange)->io::Result<()> {let prepared=self.prepare_range_impl(range)?;self.append_prepared_once(prepared)}
    pub(crate) fn addressed_owner_entry_identity(&self,id:u32)->io::Result<Option<ListReferenceIdentity>>{
        let ListObject::Addressed(handle)=self.lists.rows.get_owned(id as usize)?else{return Ok(None);};
        let width=if self.metadata.header.flags&0x4000_0000!=0{4}else{2};if handle.width!=width{return Ok(None);}self.lists.reference_identity(id as usize,width)
    }
    /// Compare an exact current symbolic owner sequence using immutable bytes
    /// when available. Projected-plan identities are never byte digests.
    pub(crate) fn owner_words_match(&self,id:u32,expected:&[u32])->io::Result<(bool,bool)>{
        if let Some(words)=self.lists.resident_words(id as usize){return Ok((words.as_slice()==expected,true));}
        let width=if self.metadata.header.flags&0x4000_0000!=0{4}else{2};
        if let Some(identity)=self.lists.reference_identity(id as usize,width)?{
            if identity.words!=expected.len(){return Ok((false,true));}
            if matches!(identity.kind,ListReferenceIdentityKind::RawBytesSHA){
                return Ok((identity.digest==format!("{:x}",Sha256::digest(encode(expected,width)?)),true));
            }
        }
        Ok((self.lists.read_words(id as usize)?.as_slice()==expected,false))
    }
    pub fn capture_prepared_range(&mut self,range:Arc<PhysicalRange>)->io::Result<PreparedPhysicalRange> {
        if self.range_cursor()!=range.end{return Err(invalid("prepared range must be captured at its exact end"));}
        let store=self.lists.store.clone().ok_or_else(||invalid("prepared range requires code store"))?;
        let width=if range.end.header_flags&0x4000_0000!=0{4}else{2};
        let mut pointers=std::collections::BTreeMap::new();
        // OwnerTarget has no ordering contract: preserve first authored event.
        let mut ordered=Vec::<(OwnerTarget,u32,u32)>::new();
        for event in &range.attachments {
            if !event.valid_tagged()||matches!(event.target,OwnerTarget::Class{slot:3,..})!=event.tagged_value.is_some(){return Err(invalid("prepared tagged owner family mismatch"));}
            let key=match event.target{OwnerTarget::Class{class,slot}=>(0,class,slot),OwnerTarget::World=>(1,0,0),OwnerTarget::VariableFooter=>(2,0,0)};
            let index=*pointers.entry(key).or_insert_with(||{ordered.push((event.target,event.before,event.before));ordered.len()-1});
            if ordered[index].2!=event.before{return Err(invalid("prepared owner pointer sequence mismatch"));}ordered[index].2=event.after;
        }
        for &(target,_,after) in &ordered{if self.owner_pointer(target)?!=after{return Err(invalid("prepared owner final pointer mismatch"));}}
        let structure=range.own_resident_bytes().saturating_add(range.patches.len().saturating_mul(std::mem::size_of::<(u32,VerifiedCodeHandle,VerifiedCodeHandle)>()+std::mem::size_of::<(u32,Vec<u32>,ListWords)>()+512));if structure>BUDGET{return Err(io::Error::new(io::ErrorKind::Unsupported,"prepared owner metadata budget"));}let mut owners=Vec::with_capacity(range.patches.len());let mut bytes=structure;let mut snapshots=Vec::<(u32,Vec<u32>,ListWords)>::with_capacity(range.patches.len());
        for patch in &range.patches {
            if let Some(identity)=&patch.before_identity{
                let source_charge=self.lists.addressed_handle(patch.id as usize)?.map_or(0,|handle|handle.resident_bytes());let admission=source_charge.saturating_mul(2).saturating_add(identity.digest.capacity()).saturating_add(512);
                if bytes.saturating_add(admission)>BUDGET{return Err(io::Error::new(io::ErrorKind::Unsupported,"prepared owner recipe budget"));}
                if identity.width==width{if let Some(before)=self.lists.extension_prefix_handle(patch.id as usize,identity,&patch.words,patch.prepend)?{let ListObject::Addressed(after)=self.lists.rows.get_owned(patch.id as usize)?else{return Err(invalid("prepared owner source disappeared"));};bytes=bytes.checked_add(before.resident_bytes()+after.resident_bytes()+512).ok_or_else(||invalid("prepared owner source charge overflow"))?;if bytes>BUDGET{return Err(invalid("prepared owner sources exceed bound"));}owners.push((patch.id,before,after));continue;}}
                return Err(invalid("prepared owner source prefix mismatch"));
            }
            let resident_charge=self.lists.word_count(patch.id as usize)?.saturating_add(patch.before_len).saturating_mul(4).saturating_add(512);if bytes.saturating_add(resident_charge)>BUDGET{return Err(io::Error::new(io::ErrorKind::Unsupported,"prepared owner word snapshots budget"));}
            let words=self.lists.read_words(patch.id as usize)?;
            if words.len()!=patch.before_len+patch.words.len(){return Err(invalid("prepared owner final length mismatch"));}
            let (before,added)=if patch.prepend{(&words[patch.words.len()..],&words[..patch.words.len()])}else{(&words[..patch.before_len],&words[patch.before_len..])};
            if added!=patch.words.as_slice()||(!patch.variable_pairs&&list_identity(before)!=patch.before_digest){return Err(invalid("prepared owner prefix mismatch"));}
            bytes=bytes.checked_add((before.len()+words.len())*4+512).ok_or_else(||invalid("prepared owner charge overflow"))?;
            if bytes>BUDGET{return Err(invalid("prepared owner snapshots exceed bound"));}
            snapshots.push((patch.id,before.to_vec(),words));
        }
        // Publication/arena locks and backing checks are batched using the same
        // bounded producer protocol as ordinary code leaves.
        for window in snapshots.chunks(WINDOW/2){let input:Vec<_>=window.iter().flat_map(|(_,before,after)|[(before.as_slice(),width),(after.as_slice(),width)]).collect();let handles=store.stage_batch(&input)?;for((id,_,_),pair)in window.iter().zip(handles.chunks_exact(2)){owners.push((*id,pair[0].clone(),pair[1].clone()));}}
        let mut entry_identities=HashMap::new();
        for(id,before,_)in &owners{
            if let Some(identity)=range.patches.iter().find(|patch|patch.id==*id).and_then(|patch|patch.before_identity.as_ref()).or_else(||range.attachments.iter().find(|event|event.before==*id&&event.after==*id).and_then(|event|event.before_identity.as_ref())){
                if identity.words!=before.words||identity.width!=before.width||!before.valid()||range.patches.iter().any(|patch|patch.id==*id&&patch.before_identity.is_some())&&identity.digest!=before.digest{return Err(invalid("prepared tagged owner entry shape mismatch"));}
                entry_identities.insert(*id,identity.clone());
            }
        }
        let procs=self.procs.slice_segments(range.start.procs,range.end.procs)?;
        let variables=self.variables.slice_segments(range.start.variables,range.end.variables)?;
        let lists=self.lists.source_segments(range.start.lists,range.end.lists)?;
        Ok(PreparedPhysicalRange{range,procs,variables,lists,pointers:ordered,owners,entry_identities,store})
    }
    fn owner_pointer(&self,target:OwnerTarget)->io::Result<u32>{Ok(match target{OwnerTarget::Class{class,slot}=>{if slot>1&&slot!=4&&slot!=3{return Err(invalid("owner slot invalid"));}self.classes.get(class as usize)?.lists_and_procs[slot as usize]},OwnerTarget::World=>self.metadata.world.ids[3],OwnerTarget::VariableFooter=>self.metadata.variable_footer})}
    /// Install previously certified physical effects after exact current prefix
    /// observations. Final consumption still authenticates every code/page SHA.
    fn preflight_prepared_range(&mut self,prepared:&PreparedPhysicalRange)->io::Result<bool> {
        let range=&prepared.range;
        if self.range_cursor()!=range.start{prepared_observation(|stats|stats.cursor=stats.cursor.saturating_add(1));return Ok(false);}
        if !self.lists.store.as_ref().is_some_and(|store|Arc::ptr_eq(store,&prepared.store)){prepared_observation(|stats|stats.store=stats.store.saturating_add(1));return Ok(false);}
        for &(target,before,_) in &prepared.pointers{if self.owner_pointer(target)?!=before{prepared_observation(|stats|stats.pointer=stats.pointer.saturating_add(1));return Ok(false);}}
        for (id,before,_) in &prepared.owners {
            let fallback=ListReferenceIdentity{kind:ListReferenceIdentityKind::RawBytesSHA,digest:before.digest.clone(),words:before.words,width:before.width};
            let expected=prepared.entry_identities.get(id).unwrap_or(&fallback);
            if matches!(self.lists.rows.get_owned(*id as usize)?,ListObject::Addressed(handle) if handle.width!=expected.width){prepared_observation(|stats|stats.kind=stats.kind.saturating_add(1));return Ok(false);}
            let actual=self.lists.reference_identity(*id as usize,expected.width)?.ok_or_else(||invalid("prepared owner identity missing"))?;
            if actual.kind!=expected.kind{prepared_observation(|stats|stats.kind=stats.kind.saturating_add(1));return Ok(false);}
            if actual.digest!=expected.digest||actual.words!=expected.words||actual.width!=expected.width{prepared_observation(|stats|stats.content=stats.content.saturating_add(1));return Ok(false);}
        }
        self.procs.prepare_append_segments(&prepared.procs)?;self.variables.prepare_append_segments(&prepared.variables)?;self.lists.prepare_append_source_segments(&prepared.lists)?;
        for &(target,_,_) in &prepared.pointers{if let OwnerTarget::Class{class,..}=target{self.classes.row_mut(class as usize)?;}}
        Ok(true)
    }
    pub fn append_prepared_range(&mut self,prepared:&PreparedPhysicalRange)->io::Result<bool> {
        // A mismatched prefix is an ordinary cache miss before logical mutation.
        // Errors after admission propagate; callers must never replay twice.
        match self.preflight_prepared_range(prepared){Ok(true)=>{},Ok(false)=>return Ok(false),Err(error)=>{prepared_observation(|stats|stats.errors=stats.errors.saturating_add(1));return Err(error);}}
        let range=&prepared.range;
        self.procs.append_segments(prepared.procs.clone())?;self.variables.append_segments(prepared.variables.clone())?;self.lists.append_source_segments(prepared.lists.clone())?;
        self.strings.extend(&range.strings);for row in &range.references{self.append_scalar_reference(*row)?;}for row in &range.instances{self.append_scalar_instance(row.clone())?;}
        for (id,_,after) in &prepared.owners{self.lists.versions.mutate(*id as usize);self.lists.append_prefix_versions.mutate(*id as usize);self.lists.rows.replace(*id as usize,ListObject::Addressed(after.clone()))?;}
        for &(target,_,after) in &prepared.pointers{match target{OwnerTarget::Class{class,slot}=>self.classes.row_mut(class as usize)?.lists_and_procs[slot as usize]=after,OwnerTarget::World=>self.metadata.world.ids[3]=after,OwnerTarget::VariableFooter=>self.metadata.variable_footer=after};}
        self.mutation_count=range.end.mutations;self.attachments.clear();self.metadata.header.flags=range.end.header_flags;
        if self.range_cursor()!=range.end{return Err(invalid("prepared range end mismatch"));}prepared_observation(|stats|stats.hits=stats.hits.saturating_add(1));Ok(true)
    }
    pub fn append_prepared_subtree(&mut self,subtree:&PreparedPhysicalSubtree)->io::Result<bool>{
        if self.range_cursor()!=subtree.start{prepared_observation(|stats|stats.cursor=stats.cursor.saturating_add(1));return Ok(false);}
        if !self.lists.store.as_ref().is_some_and(|store|Arc::ptr_eq(store,&subtree.store)){prepared_observation(|stats|stats.store=stats.store.saturating_add(1));return Ok(false);}
        for &(target,before,_)in &subtree.pointers{if self.owner_pointer(target)?!=before{prepared_observation(|stats|stats.pointer=stats.pointer.saturating_add(1));return Ok(false);}}
        for(id,before,_)in &subtree.owners{if let Some(before)=before{
            let fallback=ListReferenceIdentity{kind:ListReferenceIdentityKind::RawBytesSHA,digest:before.digest.clone(),words:before.words,width:before.width};
            let expected=subtree.entry_identities.get(id).unwrap_or(&fallback);
            if matches!(self.lists.rows.get_owned(*id as usize)?,ListObject::Addressed(handle)if handle.width!=expected.width){prepared_observation(|stats|stats.kind=stats.kind.saturating_add(1));return Ok(false);}
            let current=self.lists.reference_identity(*id as usize,expected.width)?.ok_or_else(||invalid("prepared subtree owner identity missing"))?;
            if current.kind!=expected.kind{prepared_observation(|stats|stats.kind=stats.kind.saturating_add(1));return Ok(false);}
            if current.digest!=expected.digest||current.words!=expected.words||current.width!=expected.width{prepared_observation(|stats|stats.content=stats.content.saturating_add(1));return Ok(false);}
        }}
        let descriptor_bytes=subtree.children.iter().try_fold(0usize,|total,child|{
            let bytes=child.procs.len().checked_mul(std::mem::size_of::<crate::typed_table::TableSegment<Proc>>())?
                .checked_add(child.variables.len().checked_mul(std::mem::size_of::<crate::typed_table::TableSegment<Variable>>())?)?
                .checked_add(child.lists.len().checked_mul(std::mem::size_of::<ListSourceSegment>())?)?;
            total.checked_add(bytes)
        }).ok_or_else(||invalid("prepared subtree descriptor size overflow"))?;
        if descriptor_bytes>BUDGET{return Err(invalid("prepared subtree source descriptors exceed bound"));}
        let procs:Vec<_>=subtree.children.iter().flat_map(|child|child.procs.iter().cloned()).collect();let variables:Vec<_>=subtree.children.iter().flat_map(|child|child.variables.iter().cloned()).collect();let lists:Vec<_>=subtree.children.iter().flat_map(|child|child.lists.iter().cloned()).collect();
        let descriptor_bytes=procs.len()*std::mem::size_of::<crate::typed_table::TableSegment<Proc>>()+variables.len()*std::mem::size_of::<crate::typed_table::TableSegment<Variable>>()+lists.len()*std::mem::size_of::<ListSourceSegment>();if descriptor_bytes>BUDGET{return Err(invalid("prepared subtree source descriptors exceed bound"));}
        self.procs.prepare_append_segments(&procs)?;self.variables.prepare_append_segments(&variables)?;self.lists.prepare_append_source_segments(&lists)?;
        for &(target,_,_)in &subtree.pointers{if let OwnerTarget::Class{class,..}=target{self.classes.row_mut(class as usize)?;}}
        self.procs.append_segments(procs)?;self.variables.append_segments(variables)?;self.lists.append_source_segments(lists)?;
        for child in &subtree.children{self.strings.extend(&child.range.strings);for row in &child.range.references{self.append_scalar_reference(*row)?;}for row in &child.range.instances{self.append_scalar_instance(row.clone())?;}}
        for(id,_,after)in &subtree.owners{self.lists.versions.mutate(*id as usize);self.lists.append_prefix_versions.mutate(*id as usize);self.lists.rows.replace(*id as usize,ListObject::Addressed(after.clone()))?;}
        for &(target,_,after)in &subtree.pointers{match target{OwnerTarget::Class{class,slot}=>self.classes.row_mut(class as usize)?.lists_and_procs[slot as usize]=after,OwnerTarget::World=>self.metadata.world.ids[3]=after,OwnerTarget::VariableFooter=>self.metadata.variable_footer=after};}
        self.mutation_count=subtree.end.mutations;self.metadata.header.flags=subtree.end.header_flags;self.attachments.clear();
        if self.range_cursor()!=subtree.end{return Err(invalid("prepared subtree end mismatch"));}prepared_observation(|stats|stats.hits=stats.hits.saturating_add(1));Ok(true)
    }
    /// Same complete preparation as append, including exact owner-prefix
    /// observations. This may hydrate/seal representations but changes no
    /// logical row, allocation count, string membership or owner pointer.
    pub fn preflight_range(&mut self,range:&PhysicalRange)->io::Result<()> {self.prepare_range_impl(range).map(|_|())}
    pub fn prepare_range_append(&mut self,range:&PhysicalRange)->io::Result<PreparedRangeAppend>{
        let replacement_bytes=range.patches.iter().try_fold(0usize,|sum,patch|sum.checked_add((if patch.variable_pairs{patch.words.len()}else{patch.before_len.checked_add(patch.words.len())?}).checked_mul(4)?)).ok_or_else(||invalid("append preparation accounting overflow"))?;
        let metadata=range.attachments.len().saturating_mul(128).saturating_add(range.patches.len().saturating_mul(128).saturating_add(range.patches.iter().filter_map(|patch|patch.before_identity.as_ref()).map(|identity|identity.digest.capacity()+64).sum::<usize>())).saturating_add(range.procs.len().saturating_add(range.variables.len()).saturating_add(range.lists.len()).saturating_mul(256));
        if range.own_resident_bytes().saturating_add(replacement_bytes).saturating_add(metadata)>BUDGET{return Err(invalid("append preparation exceeds transient bound"));}
        self.prepare_range_impl(range)
    }
    fn prepare_range_impl(&mut self,range:&PhysicalRange)->io::Result<PreparedRangeAppend> {
        if self.range_cursor()!=range.start {return Err(invalid("physical range allocation mismatch"));}
        if range.end.header_flags&!0x4000_0000!=range.start.header_flags&!0x4000_0000 {return Err(invalid("unsupported physical range header flags"));}
        let proc_count=range.procs.iter().try_fold(0usize,|n,p|n.checked_add(p.end.checked_sub(p.start)?)).ok_or_else(||invalid("invalid proc page range"))?;
        let variable_count=range.variables.iter().try_fold(0usize,|n,p|n.checked_add(p.end.checked_sub(p.start)?)).ok_or_else(||invalid("invalid variable page range"))?;
        for (start,added,end) in [(range.start.procs,proc_count,range.end.procs),(range.start.variables,variable_count,range.end.variables),(range.start.lists,range.lists.len(),range.end.lists),(range.start.strings,range.strings.len(),range.end.strings),(range.start.references,range.references.len(),range.end.references),(range.start.instances,range.instances.len(),range.end.instances)] {if start.checked_add(added)!=Some(end) {return Err(invalid("physical range shape mismatch"));}}
        let promotes=[self.classes.len(),self.mobs.len(),self.map_objects.len(),self.resources.len(),range.end.procs,range.end.variables,range.end.lists,range.end.strings,range.end.references,range.end.instances].into_iter().any(|count|count>u16::MAX as usize);
        let expected_flags=range.start.header_flags|if promotes {0x4000_0000}else {0};
        if range.end.header_flags!=expected_flags {return Err(invalid("physical range header promotion mismatch"));}
        if range.end.classes!=range.start.classes {return Err(invalid("physical range class count changes"));}
        if range.end.mutations.checked_sub(range.start.mutations)!=Some(range.attachments.len()) {return Err(invalid("physical attachment count mismatch"));}
        let mut initial_targets=HashMap::<OwnerTarget,u32>::new();let mut targets=HashMap::<OwnerTarget,u32>::new();let mut observed=HashMap::<u32,Vec<&OwnerAttachment>>::new();
        for event in &range.attachments {
            let tagged=event.tagged_value.is_some();let variable=matches!(event.target,OwnerTarget::VariableFooter|OwnerTarget::Class{slot:4,..});let (start,end)=if tagged {(0,range.end.variables)}else if variable {(range.start.variables,range.end.variables)}else{(range.start.procs,range.end.procs)};
            if (event.proc_index as usize)<start||(event.proc_index as usize)>=end||event.variable_flags.is_some()!=variable||!event.valid_tagged()||event.prepend!=matches!(event.target,OwnerTarget::World) {return Err(invalid("invalid owner attachment operands"));}
            let current=match event.target {OwnerTarget::Class {class,slot}=>{if slot>1&&slot!=4&&!(slot==3&&tagged) {return Err(invalid("owner attachment slot invalid"));}self.classes.get(class as usize)?.lists_and_procs[slot as usize]},OwnerTarget::World=>self.metadata.world.ids[3],OwnerTarget::VariableFooter=>self.metadata.variable_footer};
            initial_targets.entry(event.target).or_insert(current);let expected=targets.entry(event.target).or_insert(current);if *expected!=event.before {return Err(invalid("owner attachment pointer witness mismatch"));}
            if event.before!=event.after {if event.before!=0xffff||(event.after as usize)<range.start.lists||(event.after as usize)>=range.end.lists||event.before_len!=0 {return Err(invalid("owner attachment new list mismatch"));}*expected=event.after;}
            else if (event.after as usize)<range.start.lists {observed.entry(event.after).or_default().push(event);}
        }
        for target in targets.keys() {if let OwnerTarget::Class {class,..}=target {self.classes.row_mut(*class as usize)?;}}
        let mut content_prefix_leases=Vec::new();let content_prefix_account=Arc::new(AllocationAccount::default());
        let source_width=if range.start.header_flags&0x4000_0000!=0{4}else{2};let mut prefixes=Vec::new();let mut replacements=Vec::new();let mut footer_appends=Vec::new();let mut source_prefixes=Vec::new();let mut source_replacements=Vec::new();let mut bytes=0usize;let mut patch_ids=std::collections::HashSet::new();
        for patch in &range.patches {
            if !patch_ids.insert(patch.id) {return Err(invalid("duplicate owner list patch"));}
            let events=observed.get(&patch.id).ok_or_else(||invalid("owner list patch lacks attachments"))?;
            let mut length=patch.before_len;for event in events {if event.before_len!=length||event.prepend!=patch.prepend||event.variable_flags.is_some()!=patch.variable_pairs{return Err(invalid("owner list patch observation mismatch"));}length=length.checked_add(event.word_len()).ok_or_else(||invalid("owner patch size overflow"))?;}
            if length.checked_sub(patch.before_len)!=Some(patch.words.len()){return Err(invalid("owner list patch observation mismatch"));}
            let mut expected:Vec<_>=events.iter().flat_map(|event|event.words()).collect();if patch.prepend {expected.reverse();}if expected!=patch.words {return Err(invalid("owner list patch operand mismatch"));}
            if let Some(identity)=&patch.before_identity{
                if !patch.before_source.as_ref().is_some_and(|handle|handle.valid()&&handle.digest==identity.digest&&handle.words==identity.words&&handle.width==identity.width)||patch.before_digest!=[0;32]||identity.words!=patch.before_len||identity.width!=source_width||patch.variable_pairs&&(patch.prepend||patch.before_len%2!=0||patch.words.len()%2!=0){return Err(invalid("owner source patch shape"));}
                let current=self.lists.reference_identity(patch.id as usize,source_width)?.ok_or_else(||invalid("owner source prefix missing"))?;
                let store=self.lists.store.as_ref().ok_or_else(||invalid("owner source store missing"))?;
                if current!=*identity {
                    if current.width!=identity.width||current.words!=identity.words||current.words>u16::MAX as usize{return Err(io::Error::new(io::ErrorKind::InvalidData,format!("owner source prefix changed: id={} saved_kind={:?} current_kind={:?} saved_words={} current_words={} saved_width={} current_width={}",patch.id,identity.kind,current.kind,identity.words,current.words,identity.width,current.width)));}
                    // Both decoded sequences and transient encoded buffers are admitted
                    // before demanding the authenticated saved/current producer sources.
                    let scratch=current.words.checked_mul(32).and_then(|n|n.checked_add(128*1024)).ok_or_else(||invalid("owner prefix comparison overflow"))?;
                    let _scratch=content_prefix_account.try_reserve(scratch,BUDGET).ok_or_else(||io::Error::new(io::ErrorKind::Unsupported,"owner prefix comparison workspace"))?;
                    let expected=patch.source_words(store)?.ok_or_else(||invalid("owner prefix source missing"))?;
                    let actual=self.lists.read_words(patch.id as usize)?;
                    if expected.as_slice()!=actual.as_slice(){let mismatch=expected.iter().zip(actual.iter()).position(|(a,b)|a!=b).unwrap_or(expected.len().min(actual.len()));return Err(io::Error::new(io::ErrorKind::InvalidData,format!("owner source prefix changed: id={} saved_kind={:?} current_kind={:?} first_mismatch={} saved_word={:?} current_word={:?} saved_words={} current_words={} width={}",patch.id,identity.kind,current.kind,mismatch,expected.get(mismatch).map(|word|format!("{word:08x}")),actual.get(mismatch).map(|word|format!("{word:08x}")),expected.len(),actual.len(),current.width)));}
                }
                // The actual current producer identity, not the saved recipe spelling,
                // is the entry witness consumed by append_prepared_once.
                let identity=&current;
                if let Some(words)=self.lists.resident_words(patch.id as usize){
                    let length=words.len().checked_add(patch.words.len()).ok_or_else(||invalid("owner list size overflow"))?;
                    if patch.variable_pairs&&length>u16::MAX as usize{return Err(invalid("footer append shape mismatch"));}
                    let retained=length.checked_mul(4).and_then(|n|n.checked_add(identity.digest.capacity()+512)).ok_or_else(||invalid("owner resident prefix accounting overflow"))?;
                    bytes=bytes.checked_add(retained).ok_or_else(||invalid("owner patch byte overflow"))?;if bytes>BUDGET{return Err(invalid("owner patch replay exceeds bound"));}
                    let lease=content_prefix_account.try_reserve(retained,BUDGET).ok_or_else(||io::Error::new(io::ErrorKind::Unsupported,"owner resident prefix workspace"))?;
                    let mut replacement=Vec::with_capacity(length);if patch.prepend{replacement.extend_from_slice(&patch.words);replacement.extend_from_slice(words);}else{replacement.extend_from_slice(words);replacement.extend_from_slice(&patch.words);}
                    source_prefixes.push((patch.id,identity.clone()));replacements.push((patch.id,replacement));content_prefix_leases.push(lease);continue;
                }
                let ListObject::Addressed(handle)=self.lists.rows.get_owned(patch.id as usize)?else{return Err(invalid("owner source prefix is not addressed"));};let output=self.lists.store.as_ref().ok_or_else(||invalid("owner source store missing"))?.extend_handle(&handle,&patch.words,patch.prepend)?;
                bytes=bytes.checked_add(output.resident_bytes()+identity.digest.capacity()+256).ok_or_else(||invalid("owner source patch charge overflow"))?;if bytes>BUDGET{return Err(invalid("owner source patch exceeds bound"));}source_prefixes.push((patch.id,identity.clone()));source_replacements.push((patch.id,output));continue;
            }
            if patch.before_source.is_some(){return Err(invalid("owner source identity missing"));}
            let current=self.lists.materialize_mut(patch.id as usize)?;
            if patch.variable_pairs {
                if patch.prepend||patch.before_digest!=[0;32]||current.len()!=patch.before_len||current.len()%2!=0||current.len()+patch.words.len()>u16::MAX as usize{return Err(invalid("footer append shape mismatch"));}
                bytes=bytes.checked_add(patch.words.len()*4).ok_or_else(||invalid("footer append overflow"))?;if bytes>BUDGET{return Err(invalid("footer append exceeds bound"));}
                prefixes.push((patch.id,current.len(),None));current.to_mut().reserve(patch.words.len());footer_appends.push((patch.id,patch.words.clone()));continue;
            }
            if current.len()!=patch.before_len||list_identity(current)!=patch.before_digest {return Err(invalid("owner list prefix witness mismatch"));}
            prefixes.push((patch.id,current.len(),Some(patch.before_digest)));let length=current.len().checked_add(patch.words.len()).ok_or_else(||invalid("owner list size overflow"))?;bytes=bytes.checked_add(length.checked_mul(4).ok_or_else(||invalid("owner list byte overflow"))?).ok_or_else(||invalid("owner patch byte overflow"))?;
            if bytes>BUDGET {return Err(invalid("owner patch replay exceeds bound"));}
            let mut words=Vec::with_capacity(length);if patch.prepend {words.extend_from_slice(&patch.words);words.extend_from_slice(current);}else {words.extend_from_slice(current);words.extend_from_slice(&patch.words);}replacements.push((patch.id,words));
        }
        if patch_ids.len()!=observed.len() {return Err(invalid("owner list patch omitted prefix mutation"));}
        let store=self.lists.store.clone().ok_or_else(||invalid("physical range requires addressed store"))?;
        // Construct and validate all source slices before mutating the target.
        let proc_store=self.procs.backing_store().ok_or_else(||invalid("physical range proc backing missing"))?;
        let variable_store=self.variables.backing_store().ok_or_else(||invalid("physical range variable backing missing"))?;
        let mut procs=crate::typed_table::TypedTable::default().with_backing(Some(proc_store.clone()));procs.append_page_slices(proc_store,range.procs.clone())?;
        let mut variables=crate::typed_table::TypedTable::default().with_backing(Some(variable_store.clone()));variables.append_page_slices(variable_store,range.variables.clone())?;
        let mut lists=ListObjectTable::new(Some(store.clone()));for row in &range.lists {match row {SnapshotList::Resident(words)=>{lists.append_resident(words.clone());},SnapshotList::Addressed(handle)=>{lists.append_verified(handle.clone())?;}}}
        let proc_segments=procs.segments()?;let variable_segments=variables.segments()?;let list_segments=lists.source_segments(0,lists.len())?;
        // Preparation may change tail representation but never logical rows.
        // All backing IO and bounds checks finish before any target append.
        self.procs.prepare_append_segments(&proc_segments)?;self.variables.prepare_append_segments(&variable_segments)?;self.lists.prepare_append_source_segments(&list_segments)?;
        for (current,added) in [(self.strings.len(),range.strings.len()),(self.references.len(),range.references.len()),(self.instances.len(),range.instances.len())] {u32::try_from(current.checked_add(added).ok_or_else(||invalid("physical range count overflow"))?).map_err(io::Error::other)?;}
        let targets=targets.into_iter().map(|(target,after)|(target,initial_targets[&target],after)).collect();
        Ok(PreparedRangeAppend{_content_prefix_leases:content_prefix_leases,range:Arc::new(range.clone()),procs:proc_segments,variables:variable_segments,lists:list_segments,targets,prefixes,replacements,footer_appends,source_prefixes,source_replacements,store})
    }
    /// Rechecks exact entry guards without rebuilding source segment tables.
    pub fn append_prepared_once(&mut self,prepared:PreparedRangeAppend)->io::Result<()> {
        let range=&prepared.range;
        if self.range_cursor()!=range.start||!self.lists.store.as_ref().is_some_and(|store|Arc::ptr_eq(store,&prepared.store)){return Err(invalid("prepared append entry changed"));}
        for &(target,before,_)in &prepared.targets{if self.owner_pointer(target)?!=before{return Err(invalid("prepared append owner pointer changed"));}}
        for &(id,len,digest)in &prepared.prefixes{
            let matches=match self.lists.rows.get(id as usize){Some(ListObject::Resident(words))=>words.len()==len&&digest.is_none_or(|expected|list_identity(words)==expected),_=>{let words=self.lists.read_words(id as usize)?;words.len()==len&&digest.is_none_or(|expected|list_identity(&words)==expected)}};
            if !matches{return Err(invalid("prepared append owner prefix changed"));}
        }
        for (id,identity)in &prepared.source_prefixes{if self.lists.reference_identity(*id as usize,identity.width)?.as_ref()!=Some(identity){return Err(invalid("prepared append source prefix changed"));}}
        // All fallible target/source preparation has already completed. The
        // exact cursor/store/prefix guards preserve its original entry state.
        self.procs.append_segments(prepared.procs)?;self.variables.append_segments(prepared.variables)?;self.lists.append_source_segments(prepared.lists)?;
        self.strings.extend(&range.strings);for row in &range.references{self.append_scalar_reference(*row)?;}for row in &range.instances{self.append_scalar_instance(row.clone())?;}
        // All fallible source reads completed during preflight. These slots
        // remain resident and all pointer indices were checked above.
        for (id,handle)in prepared.source_replacements{self.lists.rows.replace(id as usize,ListObject::Addressed(handle))?;self.lists.versions.mutate(id as usize);self.lists.append_prefix_versions.mutate(id as usize);}
        for (id,words) in prepared.replacements {*self.lists.materialize_mut(id as usize)?=words.into();}
        for (id,words) in prepared.footer_appends {self.lists.materialize_mut(id as usize)?.extend_from_slice(&words);}
        for (target,_,value) in prepared.targets {match target {OwnerTarget::Class {class,slot}=>self.classes.row_mut(class as usize)?.lists_and_procs[slot as usize]=value,OwnerTarget::World=>self.metadata.world.ids[3]=value,OwnerTarget::VariableFooter=>self.metadata.variable_footer=value};}
        self.mutation_count=range.end.mutations;self.attachments.clear();
        crate::assembly::AssemblyImage::promote_object_ids(self);
        Ok(())
    }
    /// Charge the actual backing arenas already retained by this live image.
    /// Consumers use the same ledger before charging optional shared effects,
    /// so their incremental allocation budget never exempts a different store.
    pub fn charge_backing_retained(&self,ledger:&mut crate::retained_memory::RetainedMemoryLedger){
        self.inheritance_lookup.lock().unwrap_or_else(|error|error.into_inner()).charge(ledger);
        self.mob_lookup.lock().unwrap_or_else(|error|error.into_inner()).account.charge(ledger);
        ledger.add_shared(Arc::as_ptr(&self.lists.rows.identity),96);
        if let Some(window)=self.lists.resident_identity.lock().unwrap_or_else(|error|error.into_inner()).as_ref(){ledger.add_shared(Arc::as_ptr(window),window.charge);}
        self.classes.charge_identity_retained(ledger);self.procs.charge_identity_retained(ledger);self.variables.charge_identity_retained(ledger);
        if let Some(source)=&self.native_windows{source.charge_retained(ledger);}
        self.grid.charge(ledger);self.mobs.charge(ledger);self.map_objects.charge(ledger);self.resources.charge(ledger);self.references.charge(ledger);self.instances.charge(ledger);self.strings.charge_retained(ledger);self.named_procedures.charge_retained(ledger);ledger.add_owned(self.scalar_references.bytes());
        if let Some(store)=&self.lists.store{store.charge_retained(ledger);}
        if let Some(store)=self.classes.backing_store(){store.lock().unwrap_or_else(|error|error.into_inner()).charge_retained(ledger);}
        if let Some(store)=self.procs.backing_store(){store.lock().unwrap_or_else(|error|error.into_inner()).charge_retained(ledger);}
        if let Some(store)=self.variables.backing_store(){store.lock().unwrap_or_else(|error|error.into_inner()).charge_retained(ledger);}
    }
    pub fn encode_prefix_to_sink(&self,sink:Box<dyn FnMut(&[u8])->io::Result<()>>)->io::Result<()> {
        self.metadata.encode_physical_to_sink(&self.lists,self,&mut DmbWireCache::default(),sink).map(|_|())
    }
    pub fn resident_bytes(&self)->usize {
        let metadata=&self.metadata;
        let mob_lookup_bytes=self.mob_lookup.lock().unwrap_or_else(|error|error.into_inner()).account.live_bytes();
        self.native_windows.as_ref().map_or(0,|source|source.bytes())+self.scalar_references.bytes()+self.named_procedures.retained_bytes()+self.grid.bytes()+self.mobs.bytes()+self.map_objects.bytes()+self.resources.bytes()+self.references.bytes()+self.instances.bytes()+self.strings.resident_bytes()+std::mem::size_of::<Self>()+self.attachments.capacity()*std::mem::size_of::<OwnerAttachment>()+self.attachments.iter().filter_map(|event|event.before_identity.as_ref()).map(|identity|identity.digest.capacity()).sum::<usize>()+self.attachments.iter().filter_map(|event|event.tagged_value.as_ref()).map(|words|words.capacity()*4).sum::<usize>()+self.typed_resident_bytes()+self.lists.rows.retained_bytes()+self.lists.versions.bytes()+self.lists.append_prefix_versions.bytes()+self.lists.resident_width_bytes()+self.lists.resident_identity_bytes()+self.lists.append_source_bytes()
        +mob_lookup_bytes+self.inheritance_lookup.lock().unwrap_or_else(|error|error.into_inner()).retained_bytes()+metadata.grid.capacity()*std::mem::size_of::<byond_dmb::dmb::GridRun>()
        +metadata.mobs.capacity()*std::mem::size_of::<byond_dmb::dmb::MobType>()+metadata.strings.capacity()*std::mem::size_of::<byond_dmb::dmb::DmString>()+metadata.strings.iter().map(|row|row.data.allocation().1).sum::<usize>()
        +metadata.proc_references.capacity()*4+metadata.instances.capacity()*std::mem::size_of::<byond_dmb::dmb::Instance>()+metadata.map_objects.capacity()*std::mem::size_of::<byond_dmb::dmb::MapObject>()+metadata.resources.capacity()*std::mem::size_of::<byond_dmb::dmb::ResourceRef>()
        +metadata.header.version_line.capacity()+metadata.header.compatibility_line.capacity()+metadata.header.executor_line.as_ref().map_or(0,Vec::capacity)
    }
    pub fn freeze_resident_lists(&mut self) {for chunk in &mut self.lists.rows.chunks{if chunk.source.is_some()||chunk.page.is_some(){continue;}if chunk.rows.iter().any(|row|matches!(row,ListObject::Resident(ListWords::Owned(_)))){self.lists.rows.origin=None;chunk.charge=Arc::new(Default::default());for row in Arc::make_mut(&mut chunk.rows){if let ListObject::Resident(words)=row{let old=std::mem::take(words);*words=match old{ListWords::Owned(value)=>ListWords::Shared(value.into()),other=>other};}}}}}
    pub fn snapshot(&self)->io::Result<Self> {
        let rows=self.lists.rows.clone();
        Ok(Self {inheritance_lookup:Default::default(),mob_lookup:Default::default(),native_windows:self.native_windows.clone(),scalar_references:self.scalar_references.clone(),grid:self.grid.clone(),mobs:self.mobs.clone(),map_objects:self.map_objects.clone(),resources:self.resources.clone(),references:self.references.clone(),instances:self.instances.clone(),named_procedures:self.named_procedures.clone(),string_prefix:self.string_prefix.clone(),mutation_count:self.mutation_count,attachments:self.attachments.clone(),metadata:self.metadata.clone(),strings:self.strings.clone(),lists:ListObjectTable {versions:self.lists.versions.clone(),append_prefix_versions:self.lists.append_prefix_versions.clone(),resident_width:self.lists.resident_width.clone(),resident_identity:Mutex::new(self.lists.resident_identity.lock().unwrap_or_else(|error|error.into_inner()).clone()),append_sources:Mutex::new(self.lists.append_sources.lock().unwrap_or_else(|error|error.into_inner()).as_ref().and_then(|window|window.snapshot())),rows,store:self.lists.store.clone()},classes:self.classes.shared_snapshot()?,procs:self.procs.shared_snapshot()?,variables:self.variables.shared_snapshot()?})
    }
    pub fn named_procedure_ids(&self)->io::Result<dm_store::AddressedMap<u32>>{self.named_procedures.current(self)}
    pub fn export_snapshot_addressed_strings(&mut self,store:&dm_store::Store)->io::Result<(PhysicalSnapshot,dm_store::ProducerStage)>{
        let started=std::time::Instant::now();let mut phase=started;let mut seconds=[0.0f64;8];
        let(handle,stage)=self.strings.publish(store)?;seconds[0]=phase.elapsed().as_secs_f64();phase=std::time::Instant::now();
        let named=match self.named_procedure_ids(){Ok(map)=>{let(map,_)=map.capture_owned(store,&stage)?;let occurrences=self.named_procedures.occurrences().map(|map|map.capture_owned(store,&stage).map(|(map,_)|map)).transpose()?;Some(crate::procedure_names::Snapshot{map,procs:self.procs.len(),strings:self.strings.len(),occurrences})},Err(error)if error.kind()==io::ErrorKind::Unsupported=>{if std::env::var_os("DM_BUILD_TRACE").is_some(){eprintln!("DM_BUILD_TRACE named procedure snapshot fallback: {error}");}None},Err(error)=>return Err(error)};
        seconds[1]=phase.elapsed().as_secs_f64();phase=std::time::Instant::now();
        self.freeze_resident_lists();let width=if self.metadata.header.flags&0x4000_0000!=0{4}else{2};if let Some(code)=self.lists.store.clone(){self.lists.stage_resident_range(0..self.lists.len(),width,&code)?;code.flush()?;}
        seconds[2]=phase.elapsed().as_secs_f64();phase=std::time::Instant::now();
        let list_handle=match self.lists.rows.publish_snapshot(store,&stage,width,self.lists.store.clone()){Ok(handle)=>Some(handle),Err(error)if error.kind()==io::ErrorKind::Unsupported=>{if std::env::var_os("DM_BUILD_TRACE").is_some(){eprintln!("DM_BUILD_TRACE addressed list snapshot publication omitted: {error}");}return Err(error)},Err(error)=>return Err(error)};
        seconds[3]=phase.elapsed().as_secs_f64();phase=std::time::Instant::now();
        let typed=match (||->io::Result<crate::typed_snapshot::Snapshot>{Ok(crate::typed_snapshot::Snapshot{classes:self.classes.publish_directory(store,&stage,"wire-class-v1",width)?,procs:self.procs.publish_directory(store,&stage,"wire-proc-v1",width)?,variables:self.variables.publish_directory(store,&stage,"wire-variable-v1",width)?})})(){Ok(typed)=>Some(typed),Err(error)if error.kind()==io::ErrorKind::Unsupported=>{if std::env::var_os("DM_BUILD_TRACE").is_some(){eprintln!("DM_BUILD_TRACE typed directory snapshot publication omitted: {error}");}return Err(error)},Err(error)=>return Err(error)};
        seconds[4]=phase.elapsed().as_secs_f64();phase=std::time::Instant::now();
        let scalars=match (||->io::Result<crate::scalar_snapshot::Snapshot>{Ok(crate::scalar_snapshot::Snapshot{references:self.references.publish(store,&stage,width)?,instances:self.instances.publish(store,&stage,width)?})})(){Ok(value)=>Some(value),Err(error)if error.kind()==io::ErrorKind::Unsupported=>{if std::env::var_os("DM_BUILD_TRACE").is_some(){eprintln!("DM_BUILD_TRACE scalar snapshot fallback: {error}");}None},Err(error)=>return Err(error)};
        seconds[5]=phase.elapsed().as_secs_f64();phase=std::time::Instant::now();
        let sections=match (||->io::Result<crate::scalar_snapshot::Sections>{Ok(crate::scalar_snapshot::Sections{grid:self.grid.publish(store,&stage,width)?,mobs:self.mobs.publish(store,&stage,width)?,map_objects:self.map_objects.publish(store,&stage,width)?,resources:self.resources.publish(store,&stage,width)?})})(){Ok(value)=>Some(value),Err(error)if error.kind()==io::ErrorKind::Unsupported=>{if std::env::var_os("DM_BUILD_TRACE").is_some(){eprintln!("DM_BUILD_TRACE scalar sections fallback: {error}");}None},Err(error)=>return Err(error)};
        seconds[6]=phase.elapsed().as_secs_f64();phase=std::time::Instant::now();
        let mut snapshot=self.export_snapshot_strings(Some(handle),list_handle.clone(),typed.clone(),scalars.clone(),sections.clone())?;
        if let Some(sections)=sections{self.grid=crate::scalar_snapshot::Column::open(store,sections.grid,width)?;self.mobs=crate::scalar_snapshot::Column::open(store,sections.mobs,width)?;self.map_objects=crate::scalar_snapshot::Column::open(store,sections.map_objects,width)?;self.resources=crate::scalar_snapshot::Column::open(store,sections.resources,width)?;}
        if let Some(scalars)=scalars{self.references=crate::scalar_snapshot::Column::open(store,scalars.references,width)?;self.instances=crate::scalar_snapshot::Column::open(store,scalars.instances,width)?;}
        if let Some(typed)=typed{self.classes.install_directory(crate::typed_snapshot::Reader::open(store,typed.classes,"wire-class-v1",width)?)?;self.procs.install_directory(crate::typed_snapshot::Reader::open(store,typed.procs,"wire-proc-v1",width)?)?;self.variables.install_directory(crate::typed_snapshot::Reader::open(store,typed.variables,"wire-variable-v1",width)?)?;}
        if let Some(list_handle)=list_handle{self.lists.rows=ListChunkRows::from_reader(crate::list_snapshot::Reader::open(store,list_handle)?,self.lists.store.clone())?;}snapshot.named_procedures=named;
        if let Some(names)=&snapshot.named_procedures{match self.named_procedures.install(self,names.map.clone(),names.occurrences.clone()){Ok(())=>{},Err(error)if error.kind()==io::ErrorKind::Unsupported=>{},Err(error)=>return Err(error)}}
        // Representation-only handoff from this successful producer. The
        // reader acquires its exact same-store root pin before replacing the
        // resident prefix; runtime string value/prefix issuers remain unchanged.
        // Later exports carry this owned directory plus only newly appended rows.
        self.strings=crate::string_table::StringObjectTable::addressed(store.clone(),snapshot.addressed_strings.as_ref().ok_or_else(||invalid("published string directory missing"))?.clone())?;
        seconds[7]=phase.elapsed().as_secs_f64();
        if std::env::var_os("DM_BUILD_TRACE").is_some(){eprintln!("DM_BUILD_TRACE physical snapshot components: strings={:.3} names={:.3} list_staging={:.3} lists={:.3} typed={:.3} scalars={:.3} sections={:.3} install={:.3} total={:.3} string_rows={} list_rows={} class_rows={} proc_rows={} variable_rows={}",seconds[0],seconds[1],seconds[2],seconds[3],seconds[4],seconds[5],seconds[6],seconds[7],started.elapsed().as_secs_f64(),self.strings.len(),self.lists.len(),self.classes.len(),self.procs.len(),self.variables.len());}
        Ok((snapshot,stage))
    }
    fn export_snapshot_strings(&mut self,addressed_strings:Option<crate::string_snapshot::AddressedStrings>,addressed_lists:Option<crate::list_snapshot::Handle>,addressed_typed:Option<crate::typed_snapshot::Snapshot>,addressed_scalars:Option<crate::scalar_snapshot::Snapshot>,addressed_sections:Option<crate::scalar_snapshot::Sections>)->io::Result<PhysicalSnapshot> {
        if addressed_strings.is_none()||addressed_lists.is_none()||addressed_typed.is_none()||addressed_scalars.is_none()||addressed_sections.is_none(){return Err(io::Error::new(io::ErrorKind::Unsupported,"incomplete owned physical snapshot"));}
        let mut metadata=self.metadata.clone();metadata.strings.clear();metadata.grid.clear();metadata.mobs.clear();metadata.map_objects.clear();metadata.resources.clear();metadata.proc_references.clear();metadata.instances.clear();
        Ok(PhysicalSnapshot{version:5,mutation_count:self.mutation_count,metadata,addressed_lists,addressed_strings,named_procedures:None,addressed_typed,addressed_scalars,addressed_sections})
    }
    pub fn restore_snapshot_addressed(mut snapshot:PhysicalSnapshot,store:Arc<CodeObjectStore>,source_store:&dm_store::Store)->io::Result<Self>{
        if snapshot.version!=5||!snapshot.metadata.classes.is_empty()||!snapshot.metadata.procs.is_empty()||!snapshot.metadata.variables.is_empty()||!snapshot.metadata.lists.is_empty()||!snapshot.metadata.strings.is_empty()||!snapshot.metadata.grid.is_empty()||!snapshot.metadata.mobs.is_empty()||!snapshot.metadata.map_objects.is_empty()||!snapshot.metadata.resources.is_empty()||!snapshot.metadata.proc_references.is_empty()||!snapshot.metadata.instances.is_empty(){return Err(invalid("invalid owned physical snapshot metadata"));}
        let sections=snapshot.addressed_sections.take().ok_or_else(||invalid("missing scalar sections"))?;
        let scalars=snapshot.addressed_scalars.take().ok_or_else(||invalid("missing scalar columns"))?;
        let typed=snapshot.addressed_typed.take().ok_or_else(||invalid("missing typed directory"))?;
        let lists=snapshot.addressed_lists.take().ok_or_else(||invalid("missing list directory"))?;
        let strings=crate::string_table::StringObjectTable::addressed(source_store.clone(),snapshot.addressed_strings.take().ok_or_else(||invalid("missing string directory"))?)?;
        let width=if snapshot.metadata.header.flags&0x4000_0000!=0{4}else{2};
        let class_store=Arc::new(Mutex::new(crate::typed_pages::TypedPages::open_with_factory(&store.root,store.store.cache_factory(),"wire-class-v1",1024*1024,|_|0)?.with_projection(crate::typed_projection::CLASS_VALUE_LISTS)));
        let proc_store=Arc::new(Mutex::new(crate::typed_pages::TypedPages::open_with_factory(&store.root,store.store.cache_factory(),"wire-proc-v1",1024*1024,|_|0)?.with_projection(crate::typed_projection::PROCEDURE_NAMES)));
        let variable_store=Arc::new(Mutex::new(crate::typed_pages::TypedPages::open_with_factory(&store.root,store.store.cache_factory(),"wire-variable-v1",1024*1024,|_|0)?.with_projection(crate::typed_projection::PROCEDURE_VALUES)));
        let classes=crate::typed_table::TypedTable::restore_directory(crate::typed_snapshot::Reader::open(source_store,typed.classes,"wire-class-v1",width)?,class_store)?;
        let procs=crate::typed_table::TypedTable::restore_directory(crate::typed_snapshot::Reader::open(source_store,typed.procs,"wire-proc-v1",width)?,proc_store)?;
        let variables=crate::typed_table::TypedTable::restore_directory(crate::typed_snapshot::Reader::open(source_store,typed.variables,"wire-variable-v1",width)?,variable_store)?;
        let mut list_table=ListObjectTable::new(Some(store));list_table.rows=ListChunkRows::from_reader(crate::list_snapshot::Reader::open(source_store,lists)?,list_table.store.clone())?;
        let image=Self{inheritance_lookup:Default::default(),mob_lookup:Default::default(),native_windows:None,scalar_references:Default::default(),grid:crate::scalar_snapshot::Column::open(source_store,sections.grid,width)?,mobs:crate::scalar_snapshot::Column::open(source_store,sections.mobs,width)?,map_objects:crate::scalar_snapshot::Column::open(source_store,sections.map_objects,width)?,resources:crate::scalar_snapshot::Column::open(source_store,sections.resources,width)?,references:crate::scalar_snapshot::Column::open(source_store,scalars.references,width)?,instances:crate::scalar_snapshot::Column::open(source_store,scalars.instances,width)?,named_procedures:Default::default(),strings,string_prefix:Default::default(),mutation_count:snapshot.mutation_count,attachments:VecDeque::new(),metadata:snapshot.metadata,lists:list_table,classes,procs,variables};
        if let Some(mut names)=snapshot.named_procedures{if names.procs!=image.procs.len()||names.strings!=image.strings.len()||names.map.len()>names.procs||names.occurrences.as_ref().is_some_and(|rows|rows.len()!=names.map.len()){return Err(invalid("named procedure snapshot extent"));}names.map.bind(source_store)?;if let Some(rows)=&mut names.occurrences{rows.bind(source_store)?;}image.named_procedures.install(&image,names.map,names.occurrences)?;}
        Ok(image)
    }
    pub fn append_verified_code(&mut self,handle:VerifiedCodeHandle)->io::Result<u32> {
        if self.lists.len()==0xffff {self.lists.append_resident(Vec::new());}
        let id=u32::try_from(self.lists.append_verified(handle)?).map_err(io::Error::other)?;
        crate::assembly::AssemblyImage::promote_object_ids(self);Ok(id)
    }
    pub fn relink_code(&self,handle:&VerifiedCodeHandle,plan:&crate::wire_relocation::RelocationPlan)->io::Result<VerifiedCodeHandle> {
        let store=self.lists.store.as_ref().ok_or_else(||invalid("wire code store missing"))?;
        store.stage_deferred_projection(handle,plan)
    }
    pub fn finish(self,cache:&mut byond_dmb::dmb::ReferenceValidationCache)->io::Result<WireImage> {
        let flush_started=std::time::Instant::now();
        if let Some(store)=&self.lists.store {store.flush()?;}
        self.classes.flush_backing()?;self.procs.flush_backing()?;self.variables.flush_backing()?;
        let flush_seconds=flush_started.elapsed().as_secs_f64();let validation_started=std::time::Instant::now();
        if let Some(source)=&self.native_windows{source.begin()?;}
        if let Err(error)=self.metadata.validate_physical_sources(&self.lists,&self,cache){if let Some(source)=&self.native_windows{source.finish(false)?;}return Err(error);}
        if std::env::var_os("DM_BUILD_TRACE").is_some(){eprintln!("DM_BUILD_TRACE physical finish: flush_seconds={:.3} validation_seconds={:.3}",flush_seconds,validation_started.elapsed().as_secs_f64());}
        Ok(WireImage {native_windows:self.native_windows,scalar_references:self.scalar_references,grid:self.grid,mobs:self.mobs,map_objects:self.map_objects,resources:self.resources,references:self.references,instances:self.instances,strings:self.strings,metadata:self.metadata,lists:self.lists,classes:self.classes,procs:self.procs,variables:self.variables})
    }
    pub fn materialize(&self)->io::Result<Dmb> {
        let mut native=self.metadata.clone();native.grid=self.grid.materialize()?;native.mobs=self.mobs.materialize()?;native.map_objects=self.map_objects.materialize()?;native.resources=self.resources.materialize()?;native.proc_references=self.references.materialize()?;native.instances=self.instances.materialize()?;native.strings=self.strings.materialize()?;let mut lists=Vec::with_capacity(self.lists.len());let mut until=0;
        for id in 0..self.lists.len() {if id>=until {until=self.lists.prepare_window(id,WINDOW)?;}lists.push(self.lists.read_words(id)?);}
        native.classes=self.classes.materialize()?;native.lists=lists.into();native.procs=self.procs.materialize()?;native.variables=self.variables.materialize()?;Ok(native)
    }
}
impl WireImage {
    pub fn from_native(image:Dmb)->io::Result<Self> {Self::from_native_with_validator(image,|image|image.reference_validated(&mut Default::default()))}
    pub fn from_native_with_validator<F>(mut image:Dmb,validate:F)->io::Result<Self>
        where F:for<'a> FnOnce(&'a Dmb)->io::Result<ReferenceValidatedImage<'a>> {
        {let proof=validate(&image)?;if !std::ptr::eq(proof.image(),&image) {return Err(invalid("wire image proof belongs to another image"));}}
        let grid=crate::scalar_snapshot::Column::resident(std::mem::take(&mut image.grid));let mobs=crate::scalar_snapshot::Column::resident(std::mem::take(&mut image.mobs));let map_objects=crate::scalar_snapshot::Column::resident(std::mem::take(&mut image.map_objects));let resources=crate::scalar_snapshot::Column::resident(std::mem::take(&mut image.resources));let references=crate::scalar_snapshot::Column::resident(std::mem::take(&mut image.proc_references));let instances=crate::scalar_snapshot::Column::resident(std::mem::take(&mut image.instances));
        let strings=crate::string_table::StringObjectTable::from_rows(std::mem::take(&mut image.strings));
        let lists=std::mem::take(&mut image.lists);
        let classes=crate::typed_table::TypedTable::from_rows(std::mem::take(&mut image.classes));
        let procs=crate::typed_table::TypedTable::from_rows(std::mem::take(&mut image.procs));
        let variables=crate::typed_table::TypedTable::from_rows(std::mem::take(&mut image.variables));
        Ok(Self {native_windows:None,scalar_references:Default::default(),grid,mobs,map_objects,resources,references,instances,strings,metadata:image,classes,procs,variables,lists:ListObjectTable {versions:Default::default(),append_prefix_versions:Default::default(),resident_width:None,resident_identity:Mutex::new(None),append_sources:Mutex::new(None),rows:lists.into_iter().map(ListObject::Resident).collect(),store:None}})
    }
    pub fn lists(&self)->&ListObjectTable {&self.lists}
    pub fn resources(&self)->io::Result<&[byond_dmb::dmb::ResourceRef]> {self.resources.resident_rows().map(Vec::as_slice)}
    pub fn resource_count(&self)->usize{self.resources.len()}
    pub fn resource_rows(&self,start:usize,end:usize)->io::Result<Vec<byond_dmb::dmb::ResourceRef>>{self.resources.rows(start,end)}
    /// Replace already certified native list ownership with addressed exact
    /// wire objects. No reference authorization changes during this move.
    pub fn archive_lists(&mut self,store:Arc<CodeObjectStore>)->io::Result<()> {
        if self.lists.rows.iter().try_fold(false,|any,row|row.map(|row|any||matches!(row,ListObject::Addressed(_))))?
            &&self.lists.store.as_ref().is_none_or(|old|!Arc::ptr_eq(old,&store)) {
            return Err(invalid("wire list objects belong to another store"));
        }
        self.lists.store=Some(Arc::clone(&store));
        let width=if self.metadata.header.flags&0x4000_0000!=0 {4}else{2};
        let count=self.lists.len();self.lists.stage_resident_range(0..count,width,&store)?;
        store.flush()?;
        self.lists.store=Some(store);Ok(())
    }
    pub fn materialize(&self)->io::Result<Dmb> {
        let mut native=self.metadata.clone();native.grid=self.grid.materialize()?;native.mobs=self.mobs.materialize()?;native.map_objects=self.map_objects.materialize()?;native.resources=self.resources.materialize()?;native.proc_references=self.references.materialize()?;native.instances=self.instances.materialize()?;native.strings=self.strings.materialize()?;let mut words=Vec::with_capacity(self.lists.len());
        let mut prepared_until=0;
        for index in 0..self.lists.len() {
            if index>=prepared_until {prepared_until=self.lists.prepare_window(index,WINDOW)?;}
            words.push(self.lists.read_words(index)?);
        }
        native.classes=self.classes.materialize()?;native.lists=words.into();native.procs=self.procs.materialize()?;native.variables=self.variables.materialize()?;Ok(native)
    }
    pub fn serialize_stored(&self,root:&std::path::Path,cache:&mut DmbWireCache)->io::Result<crate::chunks::StoredDmb> {
        if let Some(source)=&self.native_windows{source.begin_encoding()?;}
        let result=self.serialize_stored_inner(root,cache);
        if let Some(source)=&self.native_windows{source.finish(result.is_ok())?;}
        result
    }
    fn serialize_stored_inner(&self,root:&std::path::Path,cache:&mut DmbWireCache)->io::Result<crate::chunks::StoredDmb> {
        let before=self.lists.store.as_ref().map(|store|store.io_stats()).unwrap_or_default();
        let row_windows_before=(cache.window_hits,cache.window_misses);
        let encode_started=std::time::Instant::now();
        let builder=std::sync::Arc::new(std::sync::Mutex::new(crate::chunks::PageBuilder::new(root)));
        let sink=std::sync::Arc::clone(&builder);
        let encode_sink=Box::new(move |bytes:&[u8]|sink.lock().map_err(|_|invalid("page sink lock poisoned"))?.append(bytes));
        let projected=match (&self.native_windows,&self.lists.store){(Some(source),Some(code))=>Some(Arc::new(Mutex::new(Some(crate::projected_outputs::ProjectedOutputs::open(code.store.clone(),source.scope(),&source.account())?)))),_=>None};
        let encoded=std::thread::scope(|scope| {
            let projected_source=projected.clone();
            let (sender,receiver)=std::sync::mpsc::sync_channel(0);
            let producer=scope.spawn(move || {
                let mut start=0;
                while start<self.lists.len() {
                    let end=self.lists.window_end(start,ROW_WINDOW)?;
                    let handles:Vec<_>=self.lists.rows.range(start..end).filter_map(|row|match row {Ok(ListObject::Addressed(handle))=>Some(Ok(handle)),Ok(_)=>None,Err(error)=>Some(Err(error))}).collect::<io::Result<Vec<_>>>()?;
                    let window=if handles.is_empty() {Ok(ReadWindow::default())}else {{let store=self.lists.store.as_ref().ok_or_else(||invalid("pipelined code store missing"))?;if handles.iter().any(|handle|handle.projection.is_some()){if let Some(source)=&projected_source{let mut source=source.lock().map_err(|_|invalid("projected producer poisoned"))?;store.read_projected_owned_with(&handles,source.as_mut())}else{store.read_owned(&handles)}}else{store.read_owned(&handles)}}};
                    let failed=window.is_err();
                    if sender.send(window.map(|window|(start,end,window))).is_err()||failed {return Ok(());}
                    start=end;
                }Ok::<(),io::Error>(())
            });
            let source=PipelinedLists {lists:&self.lists,receiver:Mutex::new(receiver),current:Mutex::new((0,0,ReadWindow::default()))};
            let encoded=self.metadata.encode_physical_to_sink_receipt(&source,self,cache,encode_sink);
            drop(source); // unblock a send before joining on encoder failure
            let joined=producer.join().map_err(|_|invalid("code source producer panicked"))?;
            let encoded=encoded?;joined?;Ok::<_,io::Error>(encoded)
        });
        if let Some(source)=projected{if let Some(source)=source.lock().map_err(|_|invalid("projected producer poisoned"))?.take(){source.finish(encoded.is_ok())?;}}
        let encoded=encoded?;
        if std::env::var_os("DM_BUILD_TRACE").is_some() {
            let after=self.lists.store.as_ref().map(|store|store.io_stats()).unwrap_or_default();
            let arena=payload_arena_stats();eprintln!("DM_BUILD_TRACE physical code source: windows={} bytes={} read_seconds={:.3} pending_objects={} pending_bytes={} authenticated_hits={} authenticated_bytes={} authenticated_resident_bytes={} durable_stage_skips={} durable_stage_skipped_bytes={} committed_objects={} committed_bytes={} committed_batches={} arena_objects={} arena_payload_bytes={} arena_evictions={} arena_rejected_small={} projected_staged={} projected_staged_bytes={} projected_rendered={} projection_render_seconds={:.3}",after.windows-before.windows,after.bytes-before.bytes,after.read_seconds-before.read_seconds,after.pending_objects-before.pending_objects,after.pending_bytes-before.pending_bytes,after.authenticated_hits-before.authenticated_hits,after.authenticated_bytes-before.authenticated_bytes,authenticated_payload_resident_bytes(),after.durable_stage_skips-before.durable_stage_skips,after.durable_stage_skipped_bytes-before.durable_stage_skipped_bytes,after.committed_objects-before.committed_objects,after.committed_bytes-before.committed_bytes,after.committed_batches-before.committed_batches,arena.objects,arena.payload_bytes,arena.evictions,arena.rejected_small,after.projected_staged-before.projected_staged,after.projected_staged_bytes-before.projected_staged_bytes,after.projected_rendered-before.projected_rendered,after.projection_render_seconds-before.projection_render_seconds);
            eprintln!("DM_BUILD_TRACE physical metadata wire windows: hits={} misses={} resident_bytes={} encode_seconds={:.3}",cache.window_hits-row_windows_before.0,cache.window_misses-row_windows_before.1,cache.resident_bytes(),encode_started.elapsed().as_secs_f64());
        }
        std::sync::Arc::try_unwrap(builder).map_err(|_|invalid("page sink still retained"))?
            .into_inner().map_err(|_|invalid("page sink lock poisoned"))?.finish_with_resource_tail(encoded.len,encoded.list_spans,encoded.resource_tail)
    }
}
/// Exact map stage result. Appended records replay against the CURRENT prefix;
/// only the map columns/dimensions are replaced by their immutable producers.
/// The local head owns grid/object and adopted code/typed payload children.
/// Every carried payload is adopted into the actual parent ownership closure.
pub struct MapRangeStart{cursor:PhysicalRangeCursor,source:[u8;32],stable:[u8;32],strings:crate::typed_table::PrefixLicense,instances:crate::typed_table::RowVersions,references:crate::typed_table::RowVersions}
impl MapRangeStart{pub fn identity(&self)->[u8;32]{self.source}}
pub struct MapRange {source:[u8;32],input:[u8;32],range:Arc<PhysicalRange>,grid:crate::scalar_snapshot::Column<byond_dmb::dmb::GridRun>,objects:crate::scalar_snapshot::Column<byond_dmb::dmb::MapObject>,dimensions:[u16;3],pin:Option<dm_store::RootPin>,account:Arc<AllocationAccount>,_lease:AllocationReservation}
#[derive(Serialize,Deserialize)]struct StoredMapRange {version:u8,source:[u8;32],input:[u8;32],range:PhysicalRange,grid:crate::scalar_snapshot::Handle,objects:crate::scalar_snapshot::Handle,dimensions:[u16;3]}
#[derive(Serialize)]struct BorrowedMapRange<'a>{version:u8,source:[u8;32],input:[u8;32],range:&'a PhysicalRange,grid:&'a crate::scalar_snapshot::Handle,objects:&'a crate::scalar_snapshot::Handle,dimensions:[u16;3]}
struct MapBytes{bytes:Vec<u8>,exceeded:bool}
impl io::Write for MapBytes{
 fn write(&mut self,bytes:&[u8])->io::Result<usize>{let limit=1024*1024;let Some(end)=self.bytes.len().checked_add(bytes.len()).filter(|n|*n<=limit)else{self.exceeded=true;return Err(io::Error::new(io::ErrorKind::Unsupported,"map output record bound"))};if end>self.bytes.capacity(){let capacity=end.next_power_of_two().min(limit);self.bytes.try_reserve_exact(capacity-self.bytes.len()).map_err(|_|io::Error::new(io::ErrorKind::OutOfMemory,"map output allocation"))?;}self.bytes.extend_from_slice(bytes);Ok(bytes.len())}
 fn flush(&mut self)->io::Result<()>{Ok(())}
}
impl MapRange {
 const NS:&'static str="map-output-ranges-v1";
 pub fn resident_bytes(&self)->usize{let mut ledger=crate::retained_memory::RetainedMemoryLedger::new();self.account.charge(&mut ledger);ledger.add_owned(self.range.own_resident_bytes()+256+self.pin.as_ref().map_or(0,dm_store::RootPin::retained_bytes));for row in self.range.procs.iter().chain(&self.range.variables){row.charge_source(&mut ledger);}self.grid.charge(&mut ledger);self.objects.charge(&mut ledger);ledger.bytes()}
 pub fn persist(&mut self,store:&dm_store::Store,scope:&str)->io::Result<()> {
  let _scratch=self.account.reserve(BUDGET);let stage=store.begin_producer_stage(None)?;
  let width=if self.range.end.header_flags&0x4000_0000!=0{4}else{2};
  let grid=self.grid.publish(store,&stage,width)?;let objects=self.objects.publish(store,&stage,width)?;let mut dependencies=Arc::make_mut(&mut self.range).adopt_payloads(store,&stage)?;dependencies.extend([grid.key(),objects.key()]);
  if let Some(barrier)=&self.range.publication{barrier.commit()?;}
  let saved=BorrowedMapRange{version:2,source:self.source,input:self.input,range:self.range.as_ref(),grid:&grid,objects:&objects,dimensions:self.dimensions};
  let mut output=MapBytes{bytes:Vec::new(),exceeded:false};let encoded=saved.serialize(&mut rmp_serde::Serializer::new(&mut output));
  if output.exceeded{return Err(io::Error::new(io::ErrorKind::Unsupported,"map output record bound"));}encoded.map_err(io::Error::other)?;let payload=output.bytes;
  let results=dm_store::QueryResults::new(store.clone(),Self::NS)?;
  let descriptor=results.publish_owned(&[dm_store::QueryResultRecord{key:format!("map:{:x}",Sha256::digest(&payload)),payload,dependencies}],&stage,None)?.pop().ok_or_else(||invalid("map output result absent"))?;
  let pointer=rmp_serde::to_vec(&descriptor).map_err(io::Error::other)?;
  let key=dm_store::Key::new("map-output-heads-v1",format!("{:x}",Sha256::digest(&pointer)));
  let edges=std::collections::BTreeMap::from([(key.clone(),vec![descriptor.locator()])]);
  if !matches!(stage.write_named_owned(&[dm_store::Change::Put(key.clone(),pointer.clone())],&edges,None)?,dm_store::Commit::Applied){return Err(invalid("map output head conflict"));}
  let witness=dm_store::ReadWitness{key,value_digest:Some(format!("{:x}",Sha256::digest(&pointer)))};
  let pin=dm_store::ScopedRootPublisher::new(store.clone(),"map-output-scopes-v1",scope)?.publish(&witness,None)?;
  stage.mark_complete_packed_members(None)?;
  if !matches!(store.mark_retirable_root(&witness,None)?,dm_store::Commit::Applied){return Err(invalid("map output eligibility conflict"));}
  self.grid=crate::scalar_snapshot::Column::open(store,grid,width)?;self.objects=crate::scalar_snapshot::Column::open(store,objects,width)?;self.pin=Some(pin);Ok(())
 }
 pub fn load(store:&dm_store::Store,scope:&str,input:[u8;32])->io::Result<Option<Self>> {
  let account=Arc::new(AllocationAccount::default());let _scratch=account.reserve(BUDGET);
  let publisher=dm_store::ScopedRootPublisher::new(store.clone(),"map-output-scopes-v1",scope)?;let Some(pin)=publisher.pin_current(None)?else{return Ok(None)};
  if pin.root().namespace!="map-output-heads-v1"{return Err(invalid("map output root namespace"));}
  let pointer=store.read_many_bounded(&[pin.root().clone()],4096,4096,None)?.values.pop().flatten().ok_or_else(||invalid("map output pointer absent"))?;
  if pin.root().name!=format!("{:x}",Sha256::digest(&pointer)){return Err(invalid("map output pointer digest"));}
  let descriptor:dm_store::QueryResultDescriptor=rmp_serde::from_slice(&pointer).map_err(io::Error::other)?;let results=dm_store::QueryResults::new(store.clone(),Self::NS)?;
  let payload=results.read_many(&[descriptor.clone()],1024*1024,1024*1024,None)?.pop().flatten().ok_or_else(||invalid("map output result absent"))?;
  if descriptor.key()!=format!("map:{:x}",Sha256::digest(&payload)){return Err(invalid("map output result identity"));}
  let allowance=crate::list_snapshot::allocation_bound(&payload)?.filter(|n|n.saturating_add(payload.len())<=BUDGET).ok_or_else(||io::Error::new(io::ErrorKind::Unsupported,"map output decode bound"))?;
  let lease=account.reserve(allowance+payload.len());
  let mut saved:StoredMapRange=rmp_serde::from_slice(&payload).map_err(io::Error::other)?;if saved.version!=2{return Err(invalid("map output schema"));}saved.range.bind_payload_source(store)?;if saved.input!=input{return Ok(None);}
  let width=if saved.range.end.header_flags&0x4000_0000!=0{4}else{2};
  Ok(Some(Self{source:saved.source,input,range:Arc::new(saved.range),grid:crate::scalar_snapshot::Column::open(store,saved.grid,width)?,objects:crate::scalar_snapshot::Column::open(store,saved.objects,width)?,dimensions:saved.dimensions,pin:Some(pin),account,_lease:lease}))
 }
}
impl WireImageBuilder {
 pub fn map_input_identity(&self)->io::Result<[u8;32]>{
  let mut hash=crate::source_identity::SourceHash::new(b"map-input-producers-v1");
  hash.part(&(&self.metadata.header,&self.metadata.world,&self.metadata.dimensions,self.range_cursor()))?;
  hash.part(&self.classes.source_identity()?)?;hash.part(&self.strings.source_identity()?)?;
  hash.part(&self.resources.source_identity()?)?;hash.part(&self.instances.source_identity()?)?;hash.part(&self.mobs.source_identity()?)?;Ok(hash.finish())
 }
 fn map_stable_identity(&self)->io::Result<[u8;32]>{let mut hash=crate::source_identity::SourceHash::new(b"map-stable-prefix-v1");let mut header=self.metadata.header.clone();header.flags&=!0x4000_0000;hash.part(&(header,&self.metadata.world))?;hash.part(&self.classes.source_identity()?)?;hash.part(&self.mobs.source_identity()?)?;hash.part(&self.resources.source_identity()?)?;Ok(hash.finish())}
 pub fn map_range_start(&self)->io::Result<MapRangeStart>{Ok(MapRangeStart{cursor:self.range_cursor(),source:self.map_input_identity()?,stable:self.map_stable_identity()?,strings:self.string_prefix.license(self.strings.len()),instances:self.scalar_references.0[ScalarReferenceVersions::index(byond_dmb::dmb::ScalarReferenceRole::Instance)].clone(),references:self.scalar_references.0[ScalarReferenceVersions::index(byond_dmb::dmb::ScalarReferenceRole::ProcedureReference)].clone()})}
 pub fn capture_map_range(&mut self,start:MapRangeStart,input:[u8;32])->io::Result<MapRange>{
  if self.mutation_count!=start.cursor.mutations{return Err(io::Error::new(io::ErrorKind::Unsupported,"map stage mutates existing owners"));}
  if self.map_stable_identity()?!=start.stable||!self.string_prefix.accepts(&start.strings,self.strings.len())||self.scalar_references.0[ScalarReferenceVersions::index(byond_dmb::dmb::ScalarReferenceRole::Instance)].prefix_unchanged_from(&start.instances,start.cursor.instances)!=Some(true)||self.scalar_references.0[ScalarReferenceVersions::index(byond_dmb::dmb::ScalarReferenceRole::ProcedureReference)].prefix_unchanged_from(&start.references,start.cursor.references)!=Some(true){return Err(io::Error::new(io::ErrorKind::Unsupported,"map stage changes or expires incoming prefix authority"));}
  let range=self.export_range(start.cursor)?;if range.own_resident_bytes()>BUDGET{return Err(io::Error::new(io::ErrorKind::Unsupported,"map appended payload bound"));}
  let account=Arc::new(AllocationAccount::default());let lease=account.reserve(std::mem::size_of::<MapRange>());
  Ok(MapRange{source:start.source,input,range:Arc::new(range),grid:self.grid.clone(),objects:self.map_objects.clone(),dimensions:self.metadata.dimensions,pin:None,account,_lease:lease})
 }
 pub fn replay_map_range(&mut self,result:&MapRange,input:[u8;32])->io::Result<bool>{
  if result.input!=input||self.range_cursor()!=result.range.start||self.map_input_identity()?!=result.source{return Ok(false);}
  if result.range.start.mutations!=result.range.end.mutations||!result.range.attachments.is_empty()||!result.range.patches.is_empty(){return Err(invalid("map range owner effects"));}
  let prepared=self.prepare_range_append(&result.range)?;
  self.append_prepared_once(prepared)?;self.grid=result.grid.clone();self.map_objects=result.objects.clone();self.metadata.dimensions=result.dimensions;
  self.scalar_references.revoke(byond_dmb::dmb::ScalarReferenceRole::Grid);self.scalar_references.revoke(byond_dmb::dmb::ScalarReferenceRole::MapObject);crate::assembly::AssemblyImage::promote_object_ids(self);Ok(true)
 }
}
impl WireImageBuilder {
    /// Complete compact physical producer identity. This may conservatively
    /// change after representation changes; it never certifies native wire bytes.
    pub fn binding_source_identity(&self)->io::Result<Option<[u8;32]>>{
        let mut hash=crate::source_identity::SourceHash::new(b"binding-physical-producer-v1");
        hash.part(&(&self.metadata.header,&self.metadata.dimensions,&self.metadata.world,&self.metadata.variable_footer))?;
        hash.part(&(self.strings.len(),self.strings.source_identity()?))?;
        hash.part(&(self.classes.len(),self.classes.source_identity()?))?;
        hash.part(&(self.procs.len(),self.procs.source_identity()?))?;
        hash.part(&(self.variables.len(),self.variables.source_identity()?))?;
        hash.part(&(self.lists.len(),self.lists.rows.source_identity()?))?;
        hash.part(&self.grid.source_identity()?)?;hash.part(&self.mobs.source_identity()?)?;
        hash.part(&self.map_objects.source_identity()?)?;hash.part(&self.references.source_identity()?)?;
        hash.part(&self.instances.source_identity()?)?;hash.part(&self.resources.source_identity()?)?;
        Ok(Some(hash.finish()))
    }
    pub fn append_only_context_delta_from<'a>(&'a self,prefix:&Self)->io::Result<Option<BindingAppendDelta<'a>>> {
        let a=&self.metadata;let b=&prefix.metadata;
        if a.header!=b.header||a.dimensions!=b.dimensions||!self.grid.same_source(&prefix.grid)||!self.classes.same_prefix_as(&prefix.classes)||self.classes.len()!=prefix.classes.len()||!self.mobs.same_source(&prefix.mobs)
            ||a.variable_footer!=b.variable_footer||!self.references.same_source(&prefix.references)||!self.instances.same_source(&prefix.instances)
            ||!self.map_objects.same_source(&prefix.map_objects)||a.world!=b.world||!self.strings.same_prefix_as(&prefix.strings)||self.lists.rows.len()!=prefix.lists.rows.len()
            ||!self.procs.same_prefix_as(&prefix.procs)||!self.variables.same_prefix_as(&prefix.variables) {return Ok(None);}
        // Whole-source provenance is minted by every logical list writer. Pure
        // staging/freezing preserves it; all writes and append branches revoke it.
        if !self.lists.versions.same_complete_source(&prefix.lists.versions){return Ok(None);}
        let same_store=match(&self.lists.store,&prefix.lists.store){(None,None)=>true,(Some(a),Some(b))=>Arc::ptr_eq(a,b),_=>false};
        if !same_store{return Ok(None);}
        let resources=self.resources.source_identity()?;
        let base_variables=prefix.variables.len();let base_procedures=prefix.procs.len();
        if self.variables.len()-base_variables>1024||self.procs.len()-base_procedures>1024 {return Ok(None);}
        Ok(Some(BindingAppendDelta {resources,strings:self.strings.appended_rows(prefix.strings.len()).ok_or_else(||invalid("binding string append crosses prefix"))?,base_strings:prefix.strings.len(),
            base_variables,base_procedures,variables:self.variables.range(base_variables,self.variables.len())?,
            procedures:self.procs.range(base_procedures,self.procs.len())?}))
    }
}
impl WireImage {
    pub fn serialize_chunks(&self,cache:&mut DmbWireCache)->io::Result<ChunkedDmb> {
        if let Some(source)=&self.native_windows{source.begin_encoding()?;}
        let result=self.metadata.encode_physical_chunks(&self.lists,self,cache);
        if let Some(source)=&self.native_windows{source.finish(result.is_ok())?;}
        result
    }
}

impl WireRecordSource for WireImageBuilder {
 fn grid_count(&self)->Option<usize>{Some(self.grid.len())}
 fn grid_rows(&self,start:usize,end:usize)->io::Result<Vec<byond_dmb::dmb::GridRun>>{self.grid.rows(start,end)}
 fn mob_count(&self)->Option<usize>{Some(self.mobs.len())}
 fn mob_rows(&self,start:usize,end:usize)->io::Result<Vec<byond_dmb::dmb::MobType>>{self.mobs.rows(start,end)}
 fn map_object_count(&self)->Option<usize>{Some(self.map_objects.len())}
 fn map_object_rows(&self,start:usize,end:usize)->io::Result<Vec<byond_dmb::dmb::MapObject>>{self.map_objects.rows(start,end)}
 fn resource_count(&self)->Option<usize>{Some(self.resources.len())}
 fn resource_rows(&self,start:usize,end:usize)->io::Result<Vec<byond_dmb::dmb::ResourceRef>>{self.resources.rows(start,end)}
 fn grid_total_cells(&self)->io::Result<Option<usize>>{Ok(self.grid.total_cells())}

 fn procedure_reference_count(&self)->Option<usize>{Some(self.references.len())}
 fn procedure_reference_rows(&self,start:usize,end:usize)->io::Result<Vec<u32>>{self.references.rows(start,end)}
 fn instance_count(&self)->Option<usize>{Some(self.instances.len())}
 fn instance_rows(&self,start:usize,end:usize)->io::Result<Vec<byond_dmb::dmb::Instance>>{self.instances.rows(start,end)}
 fn reference_range_identity(&self,role:byond_dmb::dmb::RecordReferenceRole,start:usize,end:usize)->io::Result<Option<String>>{if !self.native_windows.as_ref().map(|source|source.active()).transpose()?.unwrap_or(false){return Ok(None);}match role{byond_dmb::dmb::RecordReferenceRole::Class=>self.classes.range_identity(start,end),byond_dmb::dmb::RecordReferenceRole::Procedure=>self.procs.range_identity(start,end),byond_dmb::dmb::RecordReferenceRole::Variable=>self.variables.range_identity(start,end)}.map(Some)}
 fn reference_window_certificate(&self,role:byond_dmb::dmb::RecordReferenceRole,start:usize,end:usize,identity:&str,width:usize)->io::Result<Option<byond_dmb::dmb::ReferenceWindowCertificate>>{match &self.native_windows{Some(source)=>source.reference(role,start,end,identity,width),None=>Ok(None)}}
 fn remember_reference_window_certificate(&self,certificate:&byond_dmb::dmb::ReferenceWindowCertificate)->io::Result<()>{if let Some(source)=&self.native_windows{source.remember_reference(certificate)?;}Ok(())}
 fn record_range_license(&self,role:byond_dmb::dmb::RecordReferenceRole,start:usize,end:usize)->io::Result<Option<Arc<dyn byond_dmb::dmb::ScalarWindowIdentity>>>{
  let count=match role{byond_dmb::dmb::RecordReferenceRole::Class=>self.classes.len(),byond_dmb::dmb::RecordReferenceRole::Procedure=>self.procs.len(),byond_dmb::dmb::RecordReferenceRole::Variable=>self.variables.len()};
  if start>end||end>count{return Err(invalid("record reference window out of bounds"));}
  let license=match role{byond_dmb::dmb::RecordReferenceRole::Class=>self.classes.row_range_license(start,end),byond_dmb::dmb::RecordReferenceRole::Procedure=>self.procs.row_range_license(start,end),byond_dmb::dmb::RecordReferenceRole::Variable=>self.variables.row_range_license(start,end)};
  Ok(license.map(|license|Arc::new(RecordReferenceWindow{role,license})as Arc<dyn byond_dmb::dmb::ScalarWindowIdentity>))
 }
 fn scalar_range_identity(&self,metadata:&Dmb,role:byond_dmb::dmb::ScalarReferenceRole,start:usize,end:usize)->io::Result<Option<Arc<dyn byond_dmb::dmb::ScalarWindowIdentity>>>{if !std::ptr::eq(metadata,&self.metadata){return Ok(None);}self.scalar_references.identity(metadata,self.references.len(),self.instances.len(),self.mobs.len(),self.grid.len(),self.map_objects.len(),role,start,end)}
 fn string_total_bytes(&self)->io::Result<Option<usize>>{self.strings.total_bytes()}
    fn string_count(&self)->Option<usize>{Some(self.strings.len())}
 fn string_row(&self,index:usize)->io::Result<byond_dmb::dmb::DmString>{self.strings.row(index).map(|row|row.row().clone())}
 fn string_rows(&self,start:usize,end:usize)->io::Result<Vec<byond_dmb::dmb::DmString>>{self.strings.range(start,end)}
 fn prepare_string_window(&self,start:usize,max_rows:usize)->io::Result<usize>{self.strings.prepare_window(start,max_rows)}
 fn proc_range_identity(&self,start:usize,end:usize)->io::Result<Option<String>> {self.procs.range_identity(start,end).map(Some)}
 fn variable_range_identity(&self,start:usize,end:usize)->io::Result<Option<String>> {self.variables.range_identity(start,end).map(Some)}
 fn class_range_identity(&self,start:usize,end:usize)->io::Result<Option<String>> {self.classes.range_identity(start,end).map(Some)}
 fn class_count(&self)->usize {self.classes.len()} fn class_row(&self,index:usize)->io::Result<Class> {self.classes.get(index)} fn class_rows(&self,start:usize,end:usize)->io::Result<Vec<Class>> {self.classes.range(start,end)}
 fn proc_count(&self)->usize {self.procs.len()} fn proc_row(&self,index:usize)->io::Result<Proc> {self.procs.get(index)}
 fn variable_count(&self)->usize {self.variables.len()} fn variable_row(&self,index:usize)->io::Result<Variable> {self.variables.get(index)}
 fn proc_rows(&self,start:usize,end:usize)->io::Result<Vec<Proc>> {self.procs.range(start,end)}
 fn variable_rows(&self,start:usize,end:usize)->io::Result<Vec<Variable>> {self.variables.range(start,end)}
}
impl WireRecordSource for WireImage {
 fn grid_count(&self)->Option<usize>{Some(self.grid.len())}
 fn grid_rows(&self,start:usize,end:usize)->io::Result<Vec<byond_dmb::dmb::GridRun>>{self.grid.rows(start,end)}
 fn mob_count(&self)->Option<usize>{Some(self.mobs.len())}
 fn mob_rows(&self,start:usize,end:usize)->io::Result<Vec<byond_dmb::dmb::MobType>>{self.mobs.rows(start,end)}
 fn map_object_count(&self)->Option<usize>{Some(self.map_objects.len())}
 fn map_object_rows(&self,start:usize,end:usize)->io::Result<Vec<byond_dmb::dmb::MapObject>>{self.map_objects.rows(start,end)}
 fn resource_count(&self)->Option<usize>{Some(self.resources.len())}
 fn resource_rows(&self,start:usize,end:usize)->io::Result<Vec<byond_dmb::dmb::ResourceRef>>{self.resources.rows(start,end)}
 fn grid_total_cells(&self)->io::Result<Option<usize>>{Ok(self.grid.total_cells())}

 fn procedure_reference_count(&self)->Option<usize>{Some(self.references.len())}
 fn procedure_reference_rows(&self,start:usize,end:usize)->io::Result<Vec<u32>>{self.references.rows(start,end)}
 fn instance_count(&self)->Option<usize>{Some(self.instances.len())}
 fn instance_rows(&self,start:usize,end:usize)->io::Result<Vec<byond_dmb::dmb::Instance>>{self.instances.rows(start,end)}
 fn reference_range_identity(&self,role:byond_dmb::dmb::RecordReferenceRole,start:usize,end:usize)->io::Result<Option<String>>{if !self.native_windows.as_ref().map(|source|source.active()).transpose()?.unwrap_or(false){return Ok(None);}match role{byond_dmb::dmb::RecordReferenceRole::Class=>self.classes.range_identity(start,end),byond_dmb::dmb::RecordReferenceRole::Procedure=>self.procs.range_identity(start,end),byond_dmb::dmb::RecordReferenceRole::Variable=>self.variables.range_identity(start,end)}.map(Some)}
 fn reference_window_certificate(&self,role:byond_dmb::dmb::RecordReferenceRole,start:usize,end:usize,identity:&str,width:usize)->io::Result<Option<byond_dmb::dmb::ReferenceWindowCertificate>>{match &self.native_windows{Some(source)=>source.reference(role,start,end,identity,width),None=>Ok(None)}}
 fn remember_reference_window_certificate(&self,certificate:&byond_dmb::dmb::ReferenceWindowCertificate)->io::Result<()>{if let Some(source)=&self.native_windows{source.remember_reference(certificate)?;}Ok(())}
 fn native_wire_window(&self,start:usize,end:usize,identity:&str,policy:byond_dmb::dmb::NativeWirePolicy)->io::Result<Option<Arc<[u8]>>>{match &self.native_windows{Some(source)=>source.read(start,end,identity,policy),None=>Ok(None)}}
 fn remember_native_wire_window(&self,start:usize,end:usize,identity:&str,policy:byond_dmb::dmb::NativeWirePolicy,bytes:&[u8])->io::Result<()>{if let Some(source)=&self.native_windows{source.remember(start,end,identity,policy,bytes)?;}Ok(())}
 fn record_range_license(&self,role:byond_dmb::dmb::RecordReferenceRole,start:usize,end:usize)->io::Result<Option<Arc<dyn byond_dmb::dmb::ScalarWindowIdentity>>>{
  let count=match role{byond_dmb::dmb::RecordReferenceRole::Class=>self.classes.len(),byond_dmb::dmb::RecordReferenceRole::Procedure=>self.procs.len(),byond_dmb::dmb::RecordReferenceRole::Variable=>self.variables.len()};
  if start>end||end>count{return Err(invalid("record reference window out of bounds"));}
  let license=match role{byond_dmb::dmb::RecordReferenceRole::Class=>self.classes.row_range_license(start,end),byond_dmb::dmb::RecordReferenceRole::Procedure=>self.procs.row_range_license(start,end),byond_dmb::dmb::RecordReferenceRole::Variable=>self.variables.row_range_license(start,end)};
  Ok(license.map(|license|Arc::new(RecordReferenceWindow{role,license})as Arc<dyn byond_dmb::dmb::ScalarWindowIdentity>))
 }
 fn scalar_range_identity(&self,metadata:&Dmb,role:byond_dmb::dmb::ScalarReferenceRole,start:usize,end:usize)->io::Result<Option<Arc<dyn byond_dmb::dmb::ScalarWindowIdentity>>>{if !std::ptr::eq(metadata,&self.metadata){return Ok(None);}self.scalar_references.identity(metadata,self.references.len(),self.instances.len(),self.mobs.len(),self.grid.len(),self.map_objects.len(),role,start,end)}
 fn string_total_bytes(&self)->io::Result<Option<usize>>{self.strings.total_bytes()}
    fn string_count(&self)->Option<usize>{Some(self.strings.len())}
 fn string_row(&self,index:usize)->io::Result<byond_dmb::dmb::DmString>{self.strings.row(index).map(|row|row.row().clone())}
 fn string_rows(&self,start:usize,end:usize)->io::Result<Vec<byond_dmb::dmb::DmString>>{self.strings.range(start,end)}
 fn prepare_string_window(&self,start:usize,max_rows:usize)->io::Result<usize>{self.strings.prepare_window(start,max_rows)}
 fn proc_range_identity(&self,start:usize,end:usize)->io::Result<Option<String>> {self.procs.range_identity(start,end).map(Some)}
 fn variable_range_identity(&self,start:usize,end:usize)->io::Result<Option<String>> {self.variables.range_identity(start,end).map(Some)}
 fn class_range_identity(&self,start:usize,end:usize)->io::Result<Option<String>> {self.classes.range_identity(start,end).map(Some)}
 fn class_count(&self)->usize {self.classes.len()} fn class_row(&self,index:usize)->io::Result<Class> {self.classes.get(index)} fn class_rows(&self,start:usize,end:usize)->io::Result<Vec<Class>> {self.classes.range(start,end)}
 fn proc_count(&self)->usize {self.procs.len()} fn proc_row(&self,index:usize)->io::Result<Proc> {self.procs.get(index)}
 fn variable_count(&self)->usize {self.variables.len()} fn variable_row(&self,index:usize)->io::Result<Variable> {self.variables.get(index)}
 fn proc_rows(&self,start:usize,end:usize)->io::Result<Vec<Proc>> {self.procs.range(start,end)}
 fn variable_rows(&self,start:usize,end:usize)->io::Result<Vec<Variable>> {self.variables.range(start,end)}
}
impl WireImageBuilder {
 pub fn procedure_segments(&mut self)->io::Result<Vec<crate::typed_table::TableSegment<Proc>>> {self.procs.segments()}
 pub fn variable_segments(&mut self)->io::Result<Vec<crate::typed_table::TableSegment<Variable>>> {self.variables.segments()}
 pub fn append_proc_segments(&mut self,segments:Vec<crate::typed_table::TableSegment<Proc>>)->io::Result<Range<usize>> {let range=self.procs.append_segments(segments)?;crate::assembly::AssemblyImage::promote_object_ids(self);Ok(range)}
 pub fn append_variable_segments(&mut self,segments:Vec<crate::typed_table::TableSegment<Variable>>)->io::Result<Range<usize>> {let range=self.variables.append_segments(segments)?;crate::assembly::AssemblyImage::promote_object_ids(self);Ok(range)}
 pub fn append_proc_pages(&mut self,store:Arc<Mutex<crate::typed_pages::TypedPages<Proc>>>,pages:Vec<crate::typed_pages::PageHandle>)->io::Result<Range<usize>> {let range=self.procs.append_pages(store,pages)?;crate::assembly::AssemblyImage::promote_object_ids(self);Ok(range)}
 pub fn append_variable_pages(&mut self,store:Arc<Mutex<crate::typed_pages::TypedPages<Variable>>>,pages:Vec<crate::typed_pages::PageHandle>)->io::Result<Range<usize>> {let range=self.variables.append_pages(store,pages)?;crate::assembly::AssemblyImage::promote_object_ids(self);Ok(range)}
 pub fn capture_proc_table(&mut self)->io::Result<crate::typed_table::TypedTable<Proc>> {self.procs.snapshot()}
 pub fn capture_variable_table(&mut self)->io::Result<crate::typed_table::TypedTable<Variable>> {self.variables.snapshot()}
 pub fn proc_segments_range(&self,start:usize,end:usize)->io::Result<Vec<crate::typed_table::TableSegment<Proc>>> {self.procs.slice_segments(start,end)}
 pub fn variable_segments_range(&self,start:usize,end:usize)->io::Result<Vec<crate::typed_table::TableSegment<Variable>>> {self.variables.slice_segments(start,end)}
 pub fn list_segments_range(&mut self,start:usize,end:usize)->io::Result<Vec<ListSourceSegment>> {self.lists.source_segments(start,end)}
 pub fn append_list_segments(&mut self,segments:Vec<ListSourceSegment>)->io::Result<Range<usize>> {let range=self.lists.append_source_segments(segments)?;crate::assembly::AssemblyImage::promote_object_ids(self);Ok(range)}
 pub fn splice_list_segments(&mut self,range:Range<usize>,segments:Vec<ListSourceSegment>)->io::Result<Range<usize>> {let range=self.lists.splice_source_segments(range,segments)?;crate::assembly::AssemblyImage::promote_object_ids(self);Ok(range)}
 pub fn typed_resident_bytes(&self)->usize {self.classes.resident_bytes()+self.procs.resident_bytes()+self.variables.resident_bytes()}
}

impl WireImageBuilder {
 // None means optional admission unavailable; Some(None) is exact absence.
 pub(crate) fn indexed_mob_record(&self,class:u32)->io::Result<Option<Option<usize>>>{
  let mut index=self.mob_lookup.lock().unwrap_or_else(|error|error.into_inner());
  let versions=&self.scalar_references.0[ScalarReferenceVersions::index(byond_dmb::dmb::ScalarReferenceRole::Mob)];
  let count=self.mobs.len();
  let Some(_scratch)=index.account.try_reserve(128*1024,usize::MAX)else{return Ok(None);};
  let changes=index.checkpoint.as_ref().and_then(|checkpoint|versions.changes_since(checkpoint));
  let mut rebuild=index.checkpoint.is_none()||changes.is_none()||count<index.classes.len()||count>index.classes.capacity();
  if !rebuild {
   for range in changes.as_ref().expect("mob index journal accepted"){
    let end=range.end.min(index.classes.len()).min(count);
    for start in (range.start.min(end)..end).step_by(1024){
     let until=(start+1024).min(end);let rows=self.mobs.rows(start,until)?;
     if rows.len()!=until-start{return Err(invalid("incomplete mob index change window"));}
     if rows.iter().enumerate().any(|(offset,row)|index.classes[start+offset]!=row.class){rebuild=true;break;}
    }
    if rebuild{break;}
   }
  }
  if rebuild {
   let capacity=count.max(16).checked_next_power_of_two().ok_or_else(||invalid("mob index capacity overflow"))?;
   // Includes Vec classes, hash buckets, keys, journal/scaffolding and geometric
   // capacities. Old index remains leased until its replacement is complete.
   let bytes=capacity.checked_mul(128).and_then(|bytes|bytes.checked_add(4096)).ok_or_else(||invalid("mob index metadata overflow"))?;
   let Some(lease)=index.account.try_reserve(bytes,usize::MAX)else{return Ok(None);};
   let mut classes=Vec::with_capacity(capacity);let mut first=HashMap::with_capacity(capacity);
   for start in (0..count).step_by(1024){let end=(start+1024).min(count);let rows=self.mobs.rows(start,end)?;
    if rows.len()!=end-start{return Err(invalid("incomplete mob index source window"));}
    for(offset,row)in rows.into_iter().enumerate(){classes.push(row.class);first.entry(row.class).or_insert(start+offset);}
   }
   index.classes=classes;index.first=first;index.lease=Some(lease);
   if std::env::var_os("DM_BUILD_TRACE").is_some(){eprintln!("DM_BUILD_TRACE mob lookup index rebuilt: rows={count} metadata_bytes={bytes}");}
  }else{
   let first_new=index.classes.len();
   for start in (first_new..count).step_by(1024){let end=(start+1024).min(count);let rows=self.mobs.rows(start,end)?;
    if rows.len()!=end-start{return Err(invalid("incomplete mob index append window"));}
    for(offset,row)in rows.into_iter().enumerate(){index.classes.push(row.class);index.first.entry(row.class).or_insert(start+offset);}
   }
  }
  index.checkpoint=Some(versions.checkpoint());Ok(Some(index.first.get(&class).copied()))
 }
}

impl WireImageBuilder {
 pub(crate) fn indexed_class_inherits(&self,class:u32,path:&[u8])->io::Result<Option<bool>>{self.inheritance_lookup.lock().unwrap_or_else(|error|error.into_inner()).lookup(self,class,path)}
}
