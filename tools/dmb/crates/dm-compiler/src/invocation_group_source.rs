//! Source-owned invocation groups. Compact rows are admitted with the recorded
//! metadata program; executable parameter/overlay payloads remain demanded.
use super::*;
use dm_store::{PackedRecords, RootPin, ProducerStage, OwnedPackedReceipt, ScopedRootPublisher};
use std::io;
#[path="project_graph_msgpack_budget.rs"]
mod source_budget;

const LIMIT:usize=8*1024*1024;
#[derive(Clone,Serialize,Deserialize)]
pub(crate) struct Projection {
 pub path:String,pub metadata:Arc<ProcMetadata>,pub frame_digest:String,
 pub declaration_identity:String,pub inherited_identity:String,
 pub static_count:usize,pub receiver:Option<String>,pub helpers:Vec<usize>,
 pub template:String,
}
impl Projection {
 pub(crate) fn from_template(row:&InvocationTemplate,name:String)->Self{Self{path:row.path.clone(),metadata:row.metadata.clone(),frame_digest:row.frame_digest.clone(),declaration_identity:row.declaration_identity.clone(),inherited_identity:row.inherited_identity.clone(),static_count:row.statics.len(),receiver:row.bindings.current_type_path.clone(),helpers:row.params.iter().enumerate().filter_map(|(at,p)|p.source_expression.as_ref().map(|_|at)).collect(),template:name}}
 pub(crate) fn retained_bytes(&self)->usize{std::mem::size_of::<Self>()+self.path.capacity()+self.frame_digest.capacity()+self.declaration_identity.capacity()+self.inherited_identity.capacity()+self.receiver.as_ref().map_or(0,String::capacity)+self.helpers.capacity()*std::mem::size_of::<usize>()+self.template.capacity()+rmp_serde::to_vec_named(&self.metadata).map_or(0,|b|b.len()*3)}
}
#[derive(Serialize,Deserialize)]
struct Group {version:u8,key:String,identity:String,events:Vec<MetadataEvent>,rows:Vec<Projection>,headers:String,summaries:String}
#[derive(Serialize,Deserialize)]
#[serde(deny_unknown_fields)]
struct Selector {root:String}
#[derive(Clone)]
enum Ownership {Pinned(RootPin),Owned(OwnedPackedReceipt,Arc<SharedStage>)}
struct SharedStage {stage:ProducerStage}
pub(crate) struct Source {records:PackedRecords,pub(crate) store:Store,ownership:Ownership,root:String,selector:String,pub(crate) rows:Vec<Projection>,pub(crate) headers:String,pub(crate) summaries:String,pub(crate) emission_metadata:bool}
impl Source {pub(crate) fn retained_bytes(&self,stages:&mut HashSet<usize>)->usize{let ownership=match &self.ownership{Ownership::Pinned(pin)=>pin.retained_bytes(),Ownership::Owned(receipt,stage)=>receipt.retained_bytes()+if stages.insert(Arc::as_ptr(stage)as usize){stage.stage.retained_bytes()}else{0}};std::mem::size_of::<Self>()+ownership+self.rows.capacity()*std::mem::size_of::<Projection>()+self.rows.iter().map(|row|row.retained_bytes()-std::mem::size_of::<Projection>()).sum::<usize>()+self.headers.capacity()+self.summaries.capacity()+self.root.capacity()+self.selector.capacity()+256}}
#[derive(Clone)]
pub(crate) struct Handle {pub(crate) source:Arc<Source>,pub(crate) ordinal:usize}
impl Handle {
 pub(crate) fn projection(&self)->&Projection{&self.source.rows[self.ordinal]}
 fn headers(&self)->io::Result<Vec<invocation_directory::InvocationHeader>>{
  let records=directory(self.source.store.clone())?;
  let bytes=records.read_many(&[self.source.headers.clone()],4*1024*1024,4*1024*1024,None)?.pop().flatten().ok_or_else(||io::Error::new(io::ErrorKind::InvalidData,"owned invocation headers missing"))?;
  if self.source.headers!=format!("headers:{}",crate::content_hash::text(Sha256::digest(&bytes).into())){return Err(io::Error::new(io::ErrorKind::InvalidData,"invocation header content identity"));}
  let bound=preflight(&bytes)?;let lease=reserve(bound.saturating_add(bytes.capacity()))?;
  let mut rows:Vec<invocation_directory::InvocationHeader>=rmp_serde::from_slice(&bytes).map_err(io::Error::other)?;
  if rows.len()!=self.source.rows.len()||self.ordinal>=rows.len(){return Err(io::Error::new(io::ErrorKind::InvalidData,"invocation header source extent"));}
  let lease=Arc::new(lease);for row in &mut rows{row.source_lease=Some(lease.clone());}Ok(rows)
 }
 pub(crate) fn template(&self)->io::Result<Arc<InvocationTemplate>>{
  let row=self.projection();let bytes=self.source.records.read_many(&[row.template.clone()],LIMIT,LIMIT,None)?.pop().flatten().ok_or_else(||io::Error::new(io::ErrorKind::InvalidData,"owned invocation template missing"))?;
  let allowance=preflight(&bytes)?;let lease=reserve(allowance.saturating_add(bytes.capacity()))?;
  if row.template!=format!("template:{}",crate::content_hash::text(Sha256::digest(&bytes).into())){return Err(io::Error::new(io::ErrorKind::InvalidData,"invocation template content identity"));}
  let mut template:InvocationTemplate=rmp_serde::from_slice(&bytes).map_err(io::Error::other)?;template.source_lease=Some(Arc::new(lease));
  let actual=Projection::from_template(&template,row.template.clone());
  if encode(&actual)?!=encode(row)?{return Err(io::Error::new(io::ErrorKind::InvalidData,"invocation source projection mismatch"));}Ok(Arc::new(template))
 }
}
/// Header projection consumes owned source pages, never executable templates.
/// The current Plan remains authority for physical static slots/authored data.
pub(crate) fn headers_required(plans:&[InvocationPlan])->io::Result<Vec<invocation_directory::InvocationHeader>>{
 if plans.len()>128{return Err(io::Error::new(io::ErrorKind::InvalidInput,"invocation header source window"));}
 let mut headers=Vec::with_capacity(plans.len());let mut source_headers:Option<(Arc<Source>,Vec<invocation_directory::InvocationHeader>)>=None;
 for plan in plans{let mut header=match &plan.template{
  TemplateSource::Lazy(handle)=>{
   if !source_headers.as_ref().is_some_and(|(source,_)|Arc::ptr_eq(source,&handle.source)){source_headers=Some((handle.source.clone(),handle.headers()?));}
   let source=&source_headers.as_ref().unwrap().1[handle.ordinal];
   let encoded=encode(source)?;let bound=preflight(&encoded)?;let lease=reserve(bound.saturating_add(encoded.capacity()))?;
   let mut header=source.clone();header.source_lease=Some(Arc::new(lease));header
  },_=>invocation_directory::InvocationHeader::required(plan)?};
  header.static_ids=plan.static_ids.clone();header.authored_header=plan.authored_header.clone();headers.push(header);
 }
 Ok(headers)
}
pub(crate) struct Rows {pub(crate) source:Arc<Source>}
impl Rows {
 pub(crate) fn len(&self)->usize{self.source.rows.len()}
 pub(crate) fn row(&self,ordinal:usize)->Result<InvocationPlan,String>{if ordinal>=self.len(){return Err("invocation source ordinal missing".into());}Ok(InvocationPlan{template:TemplateSource::Lazy(Handle{source:self.source.clone(),ordinal}),authored_header:None,authored_receipt:None,static_ids:HashMap::new()})}
}
pub(crate) fn records(store:Store)->io::Result<PackedRecords>{family(store,2)}
fn family(store:Store,version:u8)->io::Result<PackedRecords>{PackedRecords::new(store,format!("invocation-group-source-v{version}-{}",env!("DM_EMISSION_FINGERPRINT")))}
fn directory(store:Store)->io::Result<PackedRecords>{PackedRecords::new(store,format!("addressed-invocations-v9-{}",env!("DM_EMISSION_FINGERPRINT")))}
fn encode<T:Serialize+?Sized>(row:&T)->io::Result<Vec<u8>>{let mut bytes=dm_store::BoundedBytes::new(LIMIT);row.serialize(&mut rmp_serde::Serializer::new(&mut bytes).with_struct_map()).map_err(io::Error::other)?;Ok(bytes.into_inner())}
fn account()->&'static Arc<dm_output::retained_memory::AllocationAccount>{static ACCOUNT:std::sync::OnceLock<Arc<dm_output::retained_memory::AllocationAccount>>=std::sync::OnceLock::new();ACCOUNT.get_or_init(Default::default)}
#[derive(Debug)]struct WorkingSetPressure;
impl std::fmt::Display for WorkingSetPressure{fn fmt(&self,f:&mut std::fmt::Formatter<'_>)->std::fmt::Result{f.write_str("invocation source working set pressure")}}
impl std::error::Error for WorkingSetPressure{}
fn reserve(bytes:usize)->io::Result<dm_output::retained_memory::AllocationReservation>{static ADMISSION:std::sync::Mutex<()>=std::sync::Mutex::new(());let _guard=ADMISSION.lock().map_err(|_|io::Error::other("invocation source admission poisoned"))?;if account().live_bytes().saturating_add(bytes)>16*1024*1024{return Err(io::Error::new(io::ErrorKind::InvalidInput,WorkingSetPressure));}Ok(account().reserve(bytes))}
pub(crate) fn projection_preflight(bytes:&[u8])->io::Result<()>{preflight(bytes).map(|_|())}
fn preflight(bytes:&[u8])->io::Result<usize>{let bound=source_budget::allocation_bound(bytes)?.ok_or_else(||io::Error::new(io::ErrorKind::InvalidData,"invocation source framing unsupported"))?;if bytes.len()>LIMIT||bound.saturating_add(bytes.len())>16*1024*1024{return Err(io::Error::new(io::ErrorKind::InvalidInput,"invocation source allocation bound"));}Ok(bound)}
fn applied(result:dm_store::Commit)->io::Result<()>{match result{dm_store::Commit::Applied=>Ok(()),dm_store::Commit::Conflict=>Err(io::Error::new(io::ErrorKind::WouldBlock,"invocation source publication conflict"))}}
fn valid_root(name:&str)->bool{name.strip_prefix("group:").is_some_and(|digest|digest.len()==64&&digest.bytes().all(|byte|byte.is_ascii_digit()||(b'a'..=b'f').contains(&byte)))}
fn load_family(store:&Store,key:&str,version:u8)->io::Result<Option<(String,Vec<MetadataEvent>,Rows,dm_output::retained_memory::AllocationReservation)>>{
 let records=family(store.clone(),version)?;let selector_name=format!("selector:{key}");
 // Acquire selector closure ownership BEFORE its payload or child is read.
 let Some(pin)=records.pin(&selector_name,None)?else{return Ok(None)};
 let bytes=records.read_many(&[selector_name.clone()],64*1024,64*1024,None)?.pop().flatten().ok_or_else(||io::Error::new(io::ErrorKind::InvalidData,"pinned invocation selector missing"))?;
 let selector:Selector=rmp_serde::from_slice(&bytes).map_err(io::Error::other)?;
 if !valid_root(&selector.root){return Err(io::Error::new(io::ErrorKind::InvalidData,"invocation source root name"));}
 let bytes=records.read_many(&[selector.root.clone()],LIMIT,LIMIT,None)?.pop().flatten().ok_or_else(||io::Error::new(io::ErrorKind::InvalidData,"invocation source group missing"))?;
 decode(store,records,key,selector_name,selector.root,&bytes,Ownership::Pinned(pin)).map(Some)
}
fn decode(store:&Store,records:PackedRecords,key:&str,selector:String,root:String,bytes:&[u8],ownership:Ownership)->io::Result<(String,Vec<MetadataEvent>,Rows,dm_output::retained_memory::AllocationReservation)>{
 let allowance=preflight(bytes)?;let lease=reserve(allowance.saturating_add(bytes.len()))?;if root!=format!("group:{}",crate::content_hash::text(Sha256::digest(bytes).into())){return Err(io::Error::new(io::ErrorKind::InvalidData,"invocation group content identity"));}
 let group:Group=rmp_serde::from_slice(bytes).map_err(io::Error::other)?;
 if !(1..=2).contains(&group.version)||group.key!=key||group.rows.is_empty()||group.rows.len()>128{return Err(io::Error::new(io::ErrorKind::InvalidData,"invocation group shape"));}
 let identity=crate::content_hash::named(b"semantic-invocation-group-source-v1",&(key,&group.events,&group.rows)).map(crate::content_hash::text);
 if identity.as_deref()!=Some(group.identity.as_str()){return Err(io::Error::new(io::ErrorKind::InvalidData,"invocation group semantic identity"));}
 let source=Arc::new(Source{records,store:store.clone(),ownership,root,selector,rows:group.rows,headers:group.headers,summaries:group.summaries,emission_metadata:group.version>=2});
 Ok((group.identity,group.events,Rows{source},lease))
}
pub(crate) fn load(store:&Store,key:&str)->io::Result<Option<(String,Vec<MetadataEvent>,Rows,dm_output::retained_memory::AllocationReservation)>>{match load_family(store,key,2)?{Some(row)=>Ok(Some(row)),None=>load_family(store,key,1)}}

/// A bounded address/payload window, not an independent semantic result cache.
pub(crate) struct Window {records:PackedRecords,stage:Arc<SharedStage>,rows:HashMap<String,Option<(String,Vec<u8>,OwnedPackedReceipt,dm_output::retained_memory::AllocationReservation)>>,selectors:HashMap<String,String>,bytes:usize}
impl Window {
 pub(crate) fn retained_bytes(&self)->usize{self.bytes+self.stage.stage.retained_bytes()+self.rows.len()*128+self.selectors.iter().map(|(key,value)|key.capacity()+value.capacity()+96).sum::<usize>()}
 pub(crate) fn selected(&self,key:&str)->bool{self.selectors.contains_key(key)}
 pub(crate) fn raw_bytes(&self)->usize{self.bytes}
 fn load_direct(&mut self,store:&Store,key:&str,legacy:bool)->io::Result<Option<(String,Vec<MetadataEvent>,Rows,dm_output::retained_memory::AllocationReservation)>>{
  let result=if legacy{load_family(store,key,1)}else{load(store,key)};
  match result{Err(error)if error.get_ref().is_some_and(|error|error.is::<WorkingSetPressure>())=>{self.rows.clear();self.bytes=0;if legacy{load_family(store,key,1)}else{load(store,key)}},result=>result}
 }
 pub(crate) fn load(&mut self,store:&Store,key:&str)->io::Result<Option<(String,Vec<MetadataEvent>,Rows,dm_output::retained_memory::AllocationReservation)>>{
  let Some(row)=self.rows.remove(key)else{return self.load_direct(store,key,false)};
  let Some((root,bytes,receipt,raw_lease))=row else{return self.load_direct(store,key,true)};
  self.bytes=self.bytes.saturating_sub(bytes.capacity()+key.len()+root.len()+receipt.retained_bytes()+128);
  drop(raw_lease);
  let ownership=Ownership::Owned(receipt,self.stage.clone());
  match decode(store,self.records.clone(),key,format!("selector:{key}"),root.clone(),&bytes,ownership.clone()){
   Err(error)if error.get_ref().is_some_and(|error|error.is::<WorkingSetPressure>())=>{
    // Discard optional siblings, never the demanded semantic source. Retry the
    // exact owned bytes after releasing their cache leases; no legacy answer.
    self.rows.clear();self.bytes=0;decode(store,self.records.clone(),key,format!("selector:{key}"),root,&bytes,ownership).map(Some)
   },
   result=>result.map(Some),
  }
 }
}
pub(crate) fn prefetch(store:&Store,keys:&[String])->io::Result<Window>{
 if keys.len()>32{return Err(io::Error::new(io::ErrorKind::InvalidInput,"invocation source prefetch group bound"));}
 let records=records(store.clone())?;let stage=Arc::new(SharedStage{stage:store.begin_producer_stage(None)?});let names=keys.iter().map(|key|format!("selector:{key}")).collect::<Vec<_>>();
 let selectors=records.read_many_owned_receipts(&names,64*1024,LIMIT,&stage.stage,None)?;
 let mut window=Window{records:records.clone(),stage,rows:HashMap::new(),selectors:HashMap::new(),bytes:0};let mut requests=Vec::new();
 for(key,row)in keys.iter().zip(selectors){match row{
  None=>{window.rows.insert(key.clone(),None);},
  Some((bytes,_receipt))=>{let selector:Selector=rmp_serde::from_slice(&bytes).map_err(io::Error::other)?;if !valid_root(&selector.root){return Err(io::Error::new(io::ErrorKind::InvalidData,"invocation source root name"));}window.selectors.insert(key.clone(),selector.root.clone());requests.push((key.clone(),selector.root));},
 }}
 fn read(records:&PackedRecords,requests:&[(String,String)],window:&mut Window)->io::Result<()>{
  if requests.is_empty()||window.bytes>=LIMIT{return Ok(())}
  let names=requests.iter().map(|row|row.1.clone()).collect::<Vec<_>>();
  let allowance=LIMIT.saturating_sub(window.bytes);
  match records.read_many_owned_receipts(&names,LIMIT,allowance,&window.stage.stage,None){
   Ok(rows)=>for((key,root),row)in requests.iter().zip(rows){let(bytes,receipt)=row.ok_or_else(||io::Error::new(io::ErrorKind::InvalidData,"owned invocation group missing"))?;let charge=bytes.capacity()+key.len()+root.len()+receipt.retained_bytes()+128;if window.bytes.saturating_add(charge)<=LIMIT{match reserve(charge){Ok(lease)=>{window.bytes+=charge;window.rows.insert(key.clone(),Some((root.clone(),bytes,receipt,lease)));},Err(error)if error.kind()==io::ErrorKind::InvalidInput=>{},Err(error)=>return Err(error)}}},
   Err(error)if error.kind()==io::ErrorKind::InvalidInput&&requests.len()>1=>{let middle=requests.len()/2;read(records,&requests[..middle],window)?;read(records,&requests[middle..],window)?;},
   Err(error)if error.kind()==io::ErrorKind::InvalidInput&&allowance<LIMIT=>{},
   Err(error)=>return Err(error),
  }Ok(())
 }read(&records,&requests,&mut window)?;Ok(window)
}

#[derive(Clone,PartialEq,Serialize)]
struct TemplateRoute {family:u8,key:[u8;32],group:[u8;32],ordinal:u8,count:u16}
impl<'de> Deserialize<'de> for TemplateRoute{
 fn deserialize<D:serde::Deserializer<'de>>(deserializer:D)->Result<Self,D::Error>{
  #[derive(Deserialize)]#[serde(untagged)]enum Digest{Fixed([u8;32]),Legacy(String)}
  impl Digest{fn required<E:serde::de::Error>(self)->Result<[u8;32],E>{match self{Self::Fixed(value)=>Ok(value),Self::Legacy(value)=>InvocationFragments::digest_bytes(value.strip_prefix("group:").unwrap_or(&value)).ok_or_else(||E::custom("invocation route digest"))}}}
  #[derive(Deserialize)]struct Wire{family:u8,key:Digest,group:Digest,ordinal:u8,count:u16}
  let wire=Wire::deserialize(deserializer)?;Ok(Self{family:wire.family,key:wire.key.required()?,group:wire.group.required()?,ordinal:wire.ordinal,count:wire.count})
 }
}
impl TemplateRoute{fn group_name(&self)->String{format!("group:{}",crate::content_hash::text(self.group))}fn key_name(&self)->String{crate::content_hash::text(self.key)}}
impl dm_store::AddressedValue for TemplateRoute{fn retained_bytes(&self)->usize{std::mem::size_of::<Self>()}}
#[derive(Serialize,Deserialize)]
struct Generation {version:u8,#[serde(default)]route_encoding:u8,count:usize,pages:Vec<String>,routes:dm_store::AddressedMap<TemplateRoute>}
pub(crate) fn route_key(path:&str,declaration:&str)->String{crate::content_hash::text(crate::content_hash::named(b"invocation-source-template-route-v1",&(path,declaration)).expect("bounded invocation route encoding"))}

struct PendingGroup {name:String,bytes:Vec<u8>,children:Vec<Key>,selector:String,selector_bytes:Vec<u8>}
impl PendingGroup {fn charge(&self)->usize{2*std::mem::size_of::<Self>()+self.name.capacity()+self.bytes.capacity()+self.selector.capacity()+self.selector_bytes.capacity()+self.children.capacity()*std::mem::size_of::<Key>()+self.children.iter().map(|key|key.namespace.capacity()+key.name.capacity()).sum::<usize>()}}
fn leaf_charge(row:&(String,Vec<u8>))->usize{2*std::mem::size_of::<(String,Vec<u8>)>()+row.0.capacity()+row.1.capacity()}
struct Selection {selector:Key,root:Key,_ownership:Option<Ownership>}
pub(crate) struct Publisher {
 store:Store,records:PackedRecords,directory:PackedRecords,scope:ScopedRootPublisher,
 previous:Option<RootPin>,local:ProducerStage,outer:ProducerStage,
 source_pending:Vec<(String,Vec<u8>)>,directory_pending:Vec<(String,Vec<u8>)>,groups:Vec<PendingGroup>,bytes:usize,
 selected:Vec<Selection>,pages:Vec<String>,active:bool,
 routes:dm_store::AddressedMap<TemplateRoute>,previous_routes:Option<dm_store::AddressedMap<TemplateRoute>>,previous_route_encoding:u8,
}
impl Publisher {
 pub(crate) fn new(store:Store,scope:&str)->io::Result<Self>{Ok(Self{records:records(store.clone())?,directory:directory(store.clone())?,scope:ScopedRootPublisher::new(store.clone(),format!("invocation-group-current-v2-{}",env!("DM_EMISSION_FINGERPRINT")),scope)?,previous:None,local:store.begin_producer_stage(None)?,outer:store.begin_producer_stage(None)?,store,source_pending:Vec::new(),directory_pending:Vec::new(),groups:Vec::new(),bytes:0,selected:Vec::new(),pages:Vec::new(),active:false,routes:Default::default(),previous_routes:None,previous_route_encoding:0})}
 pub(crate) fn begin(&mut self)->io::Result<()>{let previous=self.scope.pin_current(None)?;let local=self.store.begin_producer_stage(None)?;let outer=self.store.begin_producer_stage(None)?;let mut previous_route_encoding=0;let previous_routes=if let Some(pin)=&previous{
 let bytes=self.records.read_many(&[pin.root().name.clone()],LIMIT,LIMIT,None)?.pop().flatten().ok_or_else(||io::Error::new(io::ErrorKind::InvalidData,"pinned invocation generation missing"))?;let bound=preflight(&bytes)?;let _lease=reserve(bound.saturating_add(bytes.capacity()))?;if pin.root().name!=format!("generation:{}",crate::content_hash::text(Sha256::digest(&bytes).into())){return Err(io::Error::new(io::ErrorKind::InvalidData,"invocation generation content identity"));}
 if bytes.first().is_some_and(|byte|(*byte&0xf0)==0x90||*byte==0xdc||*byte==0xdd){let pages:Vec<String>=rmp_serde::from_slice(&bytes).map_err(io::Error::other)?;if pages.len()>1023{return Err(io::Error::new(io::ErrorKind::InvalidData,"legacy invocation generation extent"));}None}
 else{let mut head:Generation=rmp_serde::from_slice(&bytes).map_err(io::Error::other)?;if head.version!=2||head.route_encoding>1||head.pages.len()>1022||head.count>2_000_000{return Err(io::Error::new(io::ErrorKind::InvalidData,"invocation generation schema"));}previous_route_encoding=head.route_encoding;head.routes.bind(&self.store)?;if head.routes.len()!=head.count{return Err(io::Error::new(io::ErrorKind::InvalidData,"invocation route complete count"));}Some(head.routes)}
 }else{None};self.routes=Default::default();self.previous_routes=previous_routes;self.previous_route_encoding=previous_route_encoding;self.previous=previous;self.local=local;self.outer=outer;self.source_pending.clear();self.directory_pending.clear();self.groups.clear();self.selected.clear();self.pages.clear();self.bytes=0;self.active=true;Ok(())}
 pub(crate) fn retained_bytes(&self)->usize{self.routes.retained_bytes()+self.previous_routes.as_ref().map_or(0,dm_store::AddressedMap::retained_bytes)+self.scope.retained_bytes()+self.previous.as_ref().map_or(0,RootPin::retained_bytes)+self.local.retained_bytes()+self.outer.retained_bytes()+self.bytes+self.selected.capacity()*std::mem::size_of::<Selection>()+self.selected.iter().map(|row|row.selector.namespace.capacity()+row.selector.name.capacity()+row.root.namespace.capacity()+row.root.name.capacity()+match &row._ownership{Some(Ownership::Pinned(pin))=>pin.retained_bytes(),Some(Ownership::Owned(receipt,_))=>receipt.retained_bytes(),None=>0}).sum::<usize>()+self.pages.capacity()*std::mem::size_of::<String>()+self.pages.iter().map(|name|name.capacity()+32).sum::<usize>()}
 fn leaves(&mut self)->io::Result<()>{if !self.source_pending.is_empty(){applied(self.records.write_many_owned(&self.source_pending,&BTreeMap::new(),&self.local,None)?)?;self.bytes=self.bytes.saturating_sub(self.source_pending.iter().map(leaf_charge).sum::<usize>());self.source_pending.clear();}if !self.directory_pending.is_empty(){applied(self.directory.write_many_owned(&self.directory_pending,&BTreeMap::new(),&self.local,None)?)?;self.bytes=self.bytes.saturating_sub(self.directory_pending.iter().map(leaf_charge).sum::<usize>());self.directory_pending.clear();}Ok(())}
 fn leaf(&mut self,directory:bool,name:String,bytes:Vec<u8>)->io::Result<()>{let row=(name,bytes);let charge=leaf_charge(&row);if charge>LIMIT{return Err(io::Error::new(io::ErrorKind::InvalidInput,"invocation source leaf buffer bound"));}if self.bytes.saturating_add(charge)>LIMIT{self.flush()?;}self.bytes+=charge;if directory{self.directory_pending.push(row)}else{self.source_pending.push(row)}Ok(())}
 fn flush(&mut self)->io::Result<()>{
  self.leaves()?;if self.groups.is_empty(){return Ok(())}
  let rows=self.groups.iter().map(|row|(row.name.as_str(),row.bytes.as_slice())).collect::<Vec<_>>();let edges=self.groups.iter().map(|row|(self.records.locator_key(&row.name),row.children.clone())).collect();
  applied(self.records.write_many_borrowed_owned(&rows,&edges,&self.local,None)?)?;
  let rows=self.groups.iter().map(|row|(row.selector.as_str(),row.selector_bytes.as_slice())).collect::<Vec<_>>();let edges=self.groups.iter().map(|row|(self.records.locator_key(&row.selector),vec![self.records.locator_key(&row.name)])).collect();
  applied(self.records.write_many_borrowed_owned(&rows,&edges,&self.local,None)?)?;
  self.bytes=self.bytes.saturating_sub(self.groups.iter().map(PendingGroup::charge).sum::<usize>());self.groups.clear();Ok(())
 }
 fn routes(&mut self,key:&str,group:&str,family:u8,rows:&[Projection])->io::Result<()>{
  for(ordinal,row)in rows.iter().enumerate(){self.routes.insert(route_key(&row.path,&row.declaration_identity),TemplateRoute{family,key:InvocationFragments::digest_bytes(key).ok_or_else(||io::Error::new(io::ErrorKind::InvalidData,"invocation route key digest"))?,group:InvocationFragments::digest_bytes(group.strip_prefix("group:").ok_or_else(||io::Error::new(io::ErrorKind::InvalidData,"invocation route group name"))?).ok_or_else(||io::Error::new(io::ErrorKind::InvalidData,"invocation route group digest"))?,ordinal:ordinal as u8,count:rows.len() as u16})?;}Ok(())
 }
 pub(crate) fn prefetch_routes(&self,requests:&[(String,String)])->io::Result<HashMap<String,Handle>>{
  let mut output=HashMap::new();let Some(routes)=&self.previous_routes else{return Ok(output)};
  if requests.len()>4096{return Err(io::Error::new(io::ErrorKind::InvalidInput,"invocation route request extent"));}
  let request_bytes=requests.iter().map(|(path,decl)|path.capacity()+decl.capacity()+256).sum::<usize>();if request_bytes>LIMIT{return Ok(output)};
  let keys=requests.iter().map(|(path,decl)|route_key(path,decl)).collect::<Vec<_>>();let mut selected=Vec::new();
  for(first,chunk)in keys.chunks(1024).enumerate(){let borrowed=chunk.iter().map(String::as_str).collect::<Vec<_>>();for(at,row)in routes.get_many(&borrowed)?.into_iter().enumerate(){if let Some(row)=row{if !(1..=2).contains(&row.family)||row.count==0||row.count>128||u16::from(row.ordinal)>=row.count{return Err(io::Error::new(io::ErrorKind::InvalidData,"invocation template route"));}selected.push((first*1024+at,row));}}}
  let stage=Arc::new(SharedStage{stage:self.store.begin_producer_stage(None)?});let mut groups=BTreeMap::<(u8,String,String),Vec<(usize,TemplateRoute)>>::new();
  for(at,row)in selected{groups.entry((row.family,row.group_name(),row.key_name())).or_default().push((at,row));}
  let mut bytes_live=0usize;
  for family_id in [1,2]{let records=family(self.store.clone(),family_id)?;let family_groups=groups.iter().filter(|((id,_,_),_)|*id==family_id).collect::<Vec<_>>();
   fn read(publisher:&Publisher,records:&PackedRecords,groups:&[(&(u8,String,String),&Vec<(usize,TemplateRoute)>)],stage:&Arc<SharedStage>,requests:&[(String,String)],keys:&[String],output:&mut HashMap<String,Handle>,bytes_live:&mut usize)->io::Result<()>{
    if groups.is_empty()||*bytes_live>=LIMIT{return Ok(())}let names=groups.iter().map(|((_,name,_),_)|name.clone()).collect::<Vec<_>>();
    let rows=match records.read_many_owned_receipts(&names,LIMIT,LIMIT.saturating_sub(*bytes_live),&stage.stage,None){Ok(rows)=>rows,Err(error)if error.kind()==io::ErrorKind::InvalidInput&&groups.len()>1=>{let mid=groups.len()/2;read(publisher,records,&groups[..mid],stage,requests,keys,output,bytes_live)?;return read(publisher,records,&groups[mid..],stage,requests,keys,output,bytes_live)},Err(error)if error.kind()==io::ErrorKind::InvalidInput&&*bytes_live>0=>return Ok(()),Err(error)=>return Err(error)};
    for (((_,root,key),wanted),row)in groups.iter().zip(rows){let(bytes,receipt)=row.ok_or_else(||io::Error::new(io::ErrorKind::InvalidData,"owned invocation route group missing"))?;
     let decoded=decode(&publisher.store,records.clone(),key,format!("selector:{key}"),root.clone(),&bytes,Ownership::Owned(receipt,stage.clone()));
     let(_,_,source,lease)=match decoded{Ok(row)=>row,Err(error)if error.get_ref().is_some_and(|error|error.is::<WorkingSetPressure>())=>continue,Err(error)=>return Err(error)};
     let charge=source.source.retained_bytes(&mut HashSet::new())+wanted.iter().map(|(at,_)|keys[*at].capacity()+128).sum::<usize>();if bytes_live.saturating_add(charge)>LIMIT{continue;}*bytes_live+=charge;
     for(at,route)in wanted.iter(){if usize::from(route.count)!=source.len(){return Err(io::Error::new(io::ErrorKind::InvalidData,"invocation route count mismatch"));}let row=&source.source.rows[usize::from(route.ordinal)];if row.path!=requests[*at].0||row.declaration_identity!=requests[*at].1{return Err(io::Error::new(io::ErrorKind::InvalidData,"invocation route projection mismatch"));}output.insert(keys[*at].clone(),Handle{source:source.source.clone(),ordinal:usize::from(route.ordinal)});}drop(lease);
    }Ok(())
   }
   for chunk in family_groups.chunks(32){read(self,&records,chunk,&stage,requests,&keys,&mut output,&mut bytes_live)?;}
  }Ok(output)
 }
 pub(crate) fn boundary(&mut self)->io::Result<()>{if self.selected.len()==32{self.page()?;}Ok(())}
 pub(crate) fn carry(&mut self,rows:&Rows)->io::Result<()>{if !self.active{return Err(io::Error::other("invocation source generation not active"));}if self.selected.len()==32{self.page()?;}let source=&rows.source;let family=if source.records.locator_key(&source.root).namespace==self.records.locator_key(&source.root).namespace{2}else{1};self.routes(source.selector.strip_prefix("selector:").ok_or_else(||io::Error::new(io::ErrorKind::InvalidData,"source selector key"))?,&source.root,family,&source.rows)?;self.selected.push(Selection{selector:source.records.locator_key(&source.selector),root:source.records.locator_key(&source.root),_ownership:Some(source.ownership.clone())});Ok(())}
 fn page(&mut self)->io::Result<()>{self.flush()?;if self.selected.is_empty(){return Ok(())}if self.pages.len()>=1022{return Err(io::Error::new(io::ErrorKind::InvalidInput,"invocation source generation page bound"));}let keys=self.selected.iter().flat_map(|row|[row.selector.clone(),row.root.clone()]).collect::<Vec<_>>();let witnesses=self.store.witness_many(&keys,128*1024,None)?;if witnesses.len()!=keys.len()||witnesses.iter().any(|row|row.value_digest.is_none()){return Err(io::Error::new(io::ErrorKind::InvalidData,"current invocation source selection missing"));}applied(self.local.retain_named(&witnesses,None)?)?;let bytes=encode(&(&keys,&witnesses))?;let name=format!("generation-page:{}",crate::content_hash::text(Sha256::digest(&bytes).into()));applied(self.records.write_many_owned(&[(name.clone(),bytes)],&BTreeMap::from([(self.records.locator_key(&name),keys)]),&self.outer,None)?)?;self.pages.push(name);self.selected.clear();self.local.mark_complete_packed_members(None)?;self.local=self.store.begin_producer_stage(None)?;Ok(())}
 pub(crate) fn finish(&mut self)->io::Result<()>{if !self.active{return Ok(())}self.page()?;if self.pages.len()>1022{return Err(io::Error::new(io::ErrorKind::InvalidInput,"invocation source generation page bound"));}let reconciled=if self.previous_route_encoding==1{if let Some(previous)=&self.previous_routes{previous.reconcile_complete(&self.routes)?}else{self.routes.clone()}}else{self.routes.clone()};
 let (routes,route_root)=reconciled.capture_owned_with_dependencies(&self.store,&self.outer,&|_,route|Ok(vec![family(self.store.clone(),route.family)?.locator_key(&route.group_name())]))?;
 let bytes=encode(&Generation{version:2,route_encoding:1,count:routes.len(),pages:self.pages.clone(),routes:routes.clone()})?;let name=format!("generation:{}",crate::content_hash::text(Sha256::digest(&bytes).into()));let mut children:Vec<_>=self.pages.iter().map(|name|self.records.locator_key(name)).collect();children.push(route_root);applied(self.records.write_many_owned(&[(name.clone(),bytes)],&BTreeMap::from([(self.records.locator_key(&name),children)]),&self.outer,None)?)?;let witness=self.store.witness_many(&[self.records.locator_key(&name)],64*1024,None)?.pop().ok_or_else(||io::Error::other("invocation generation witness missing"))?;self.scope.publish(&witness,None)?;self.outer.mark_complete_packed_members(None)?;self.previous=None;self.previous_routes=Some(routes.clone());self.previous_route_encoding=1;self.routes=routes;self.pages.clear();self.active=false;Ok(())}
 pub(super) fn publish(&mut self,key:&str,events:Vec<MetadataEvent>,plans:&[InvocationPlan])->io::Result<()>{
 if !self.active{return Err(io::Error::other("invocation source generation not active"));}
 if self.selected.len()==32{self.page()?;}
 if plans.is_empty()||plans.len()>128{return Err(io::Error::new(io::ErrorKind::InvalidInput,"invocation group count"));}
 if plans.iter().any(|plan|plan.authored_header.is_some()){return Err(io::Error::new(io::ErrorKind::InvalidInput,"legacy authored invocation requires resident group"));}
 for plan in plans{if let TemplateSource::Lazy(handle)=&plan.template{if !handle.source.store.same_store(&self.store){return Err(io::Error::new(io::ErrorKind::InvalidInput,"invocation template source store mismatch"));}}}
 let carried=plans.iter().filter_map(|plan|match &plan.template{TemplateSource::Lazy(handle)if handle.source.records.locator_key(&handle.projection().template).namespace==self.records.locator_key(&handle.projection().template).namespace=>Some(handle),_=>None}).collect::<Vec<_>>();
 // Accepted source handles remain alive throughout exact locator retention.
 // This transfers immutable children before any new group parent can be written.
 let keys=carried.iter().map(|handle|handle.source.records.locator_key(&handle.projection().template)).collect::<Vec<_>>();
 if !keys.is_empty(){let witnesses=self.store.witness_many(&keys,128*1024,None)?;if witnesses.len()!=keys.len()||witnesses.iter().any(|row|row.value_digest.is_none()){return Err(io::Error::new(io::ErrorKind::InvalidData,"owned invocation template locator missing"));}applied(self.local.retain_named(&witnesses,None)?)?;}
 let mut rows=Vec::with_capacity(plans.len());let mut children=Vec::new();
 for plan in plans {
  if let TemplateSource::Lazy(handle)=&plan.template{
   if !handle.source.store.same_store(&self.store){return Err(io::Error::new(io::ErrorKind::InvalidInput,"invocation template source store mismatch"));}
   let projection=handle.projection();
   if handle.source.records.locator_key(&projection.template).namespace==self.records.locator_key(&projection.template).namespace{
    children.push(handle.source.records.locator_key(&projection.template));rows.push(projection.clone());
   }else{
    // Explicit protected v1 compatibility: migrate actual bytes into the v2 family.
    let template=handle.template()?;let bytes=encode(template.as_ref())?;preflight(&bytes)?;let name=format!("template:{}",crate::content_hash::text(Sha256::digest(&bytes).into()));
    children.push(self.records.locator_key(&name));rows.push(Projection::from_template(&template,name.clone()));self.leaf(false,name,bytes)?;
   }
  }else{
   let template=plan.template_required()?;let bytes=encode(template.as_ref())?;preflight(&bytes)?;let name=format!("template:{}",crate::content_hash::text(Sha256::digest(&bytes).into()));
   children.push(self.records.locator_key(&name));rows.push(Projection::from_template(&template,name.clone()));self.leaf(false,name,bytes)?;
  }
 }
 let mut headers=headers_required(plans)?;for header in &mut headers{header.static_ids.clear();}
 let header_bytes=encode(&headers)?;let header_name=format!("headers:{}",crate::content_hash::text(Sha256::digest(&header_bytes).into()));
 let mut summaries:Vec<_>=plans.iter().map(invocation_directory::InvocationSummary::from).collect();for row in &mut summaries{row.static_ids.clear();}
 let summary_bytes=encode(&summaries)?;let summary_name=format!("summaries:{}",crate::content_hash::text(Sha256::digest(&summary_bytes).into()));
 if header_bytes.len()>4*1024*1024||summary_bytes.len()>4*1024*1024{return Err(io::Error::new(io::ErrorKind::InvalidInput,"invocation directory projection page bound"));}
 self.leaf(true,header_name.clone(),header_bytes)?;self.leaf(true,summary_name.clone(),summary_bytes)?;
 children.extend([self.directory.locator_key(&header_name),self.directory.locator_key(&summary_name)]);
 let identity=crate::content_hash::named(b"semantic-invocation-group-source-v1",&(key,&events,&rows)).map(crate::content_hash::text).ok_or_else(||io::Error::other("invocation group digest"))?;
 let group=Group{version:2,key:key.to_owned(),identity,events,rows,headers:header_name,summaries:summary_name};let bytes=encode(&group)?;preflight(&bytes)?;let name=format!("group:{}",crate::content_hash::text(Sha256::digest(&bytes).into()));
 self.routes(key,&name,2,&group.rows)?;
 let selector=format!("selector:{key}");let selector_bytes=encode(&Selector{root:name.clone()})?;
 let pending=PendingGroup{name:name.clone(),bytes,children,selector:selector.clone(),selector_bytes};let charge=pending.charge();if charge>LIMIT{return Err(io::Error::new(io::ErrorKind::InvalidInput,"invocation source parent buffer bound"));}if self.bytes.saturating_add(charge)>LIMIT{self.flush()?;}
 self.bytes+=charge;self.groups.push(pending);
 self.selected.push(Selection{selector:self.records.locator_key(&selector),root:self.records.locator_key(&name),_ownership:None});Ok(())
 }
}
