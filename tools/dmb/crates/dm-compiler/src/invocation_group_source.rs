//! Source-owned invocation groups. Compact rows are admitted with the recorded
//! metadata program; executable parameter/overlay payloads remain demanded.
use super::*;
use dm_store::{PackedRecords, RootPin};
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
struct Selector {root:String}
pub(crate) struct Source {records:PackedRecords,pub(crate) store:Store,_pin:RootPin,pub(crate) rows:Vec<Projection>,pub(crate) headers:String,pub(crate) summaries:String}
impl Source {pub(crate) fn retained_bytes(&self)->usize{std::mem::size_of::<Self>()+self._pin.retained_bytes()+self.rows.capacity()*std::mem::size_of::<Projection>()+self.rows.iter().map(|row|row.retained_bytes()-std::mem::size_of::<Projection>()).sum::<usize>()+self.headers.capacity()+self.summaries.capacity()+256}}
#[derive(Clone)]
pub(crate) struct Handle {pub(crate) source:Arc<Source>,pub(crate) ordinal:usize}
impl Handle {
 pub(crate) fn projection(&self)->&Projection{&self.source.rows[self.ordinal]}
 pub(crate) fn template(&self)->io::Result<Arc<InvocationTemplate>>{
  let row=self.projection();let bytes=self.source.records.read_many(&[row.template.clone()],LIMIT,LIMIT,None)?.pop().flatten().ok_or_else(||io::Error::new(io::ErrorKind::InvalidData,"owned invocation template missing"))?;
  let allowance=preflight(&bytes)?;let lease=reserve(allowance.saturating_add(bytes.capacity()))?;
  if row.template!=format!("template:{}",crate::content_hash::text(Sha256::digest(&bytes).into())){return Err(io::Error::new(io::ErrorKind::InvalidData,"invocation template content identity"));}
  let mut template:InvocationTemplate=rmp_serde::from_slice(&bytes).map_err(io::Error::other)?;template.source_lease=Some(Arc::new(lease));
  let actual=Projection::from_template(&template,row.template.clone());
  if encode(&actual)?!=encode(row)?{return Err(io::Error::new(io::ErrorKind::InvalidData,"invocation source projection mismatch"));}Ok(Arc::new(template))
 }
}
pub(crate) struct Rows {pub(crate) source:Arc<Source>}
impl Rows {
 pub(crate) fn len(&self)->usize{self.source.rows.len()}
 pub(crate) fn row(&self,ordinal:usize)->Result<InvocationPlan,String>{if ordinal>=self.len(){return Err("invocation source ordinal missing".into());}Ok(InvocationPlan{template:TemplateSource::Lazy(Handle{source:self.source.clone(),ordinal}),authored_header:None,authored_receipt:None,static_ids:HashMap::new()})}
}
pub(crate) fn records(store:Store)->io::Result<PackedRecords>{PackedRecords::new(store,format!("invocation-group-source-v1-{}",env!("DM_EMISSION_FINGERPRINT")))}
pub(crate) fn selected(store:&Store,keys:&[String])->io::Result<Vec<bool>>{let names=keys.iter().map(|key|format!("selector:{key}")).collect::<Vec<_>>();Ok(records(store.clone())?.read_many(&names,64*1024,LIMIT,None)?.into_iter().map(|row|row.is_some()).collect())}
fn directory(store:Store)->io::Result<PackedRecords>{PackedRecords::new(store,format!("addressed-invocations-v9-{}",env!("DM_EMISSION_FINGERPRINT")))}
fn encode<T:Serialize+?Sized>(row:&T)->io::Result<Vec<u8>>{let mut bytes=dm_store::BoundedBytes::new(LIMIT);row.serialize(&mut rmp_serde::Serializer::new(&mut bytes).with_struct_map()).map_err(io::Error::other)?;Ok(bytes.into_inner())}
fn account()->&'static Arc<dm_output::retained_memory::AllocationAccount>{static ACCOUNT:std::sync::OnceLock<Arc<dm_output::retained_memory::AllocationAccount>>=std::sync::OnceLock::new();ACCOUNT.get_or_init(Default::default)}
fn reserve(bytes:usize)->io::Result<dm_output::retained_memory::AllocationReservation>{static ADMISSION:std::sync::Mutex<()>=std::sync::Mutex::new(());let _guard=ADMISSION.lock().map_err(|_|io::Error::other("invocation source admission poisoned"))?;if account().live_bytes().saturating_add(bytes)>16*1024*1024{return Err(io::Error::new(io::ErrorKind::InvalidInput,"invocation source working set pressure"));}Ok(account().reserve(bytes))}
fn preflight(bytes:&[u8])->io::Result<usize>{let bound=source_budget::allocation_bound(bytes)?.ok_or_else(||io::Error::new(io::ErrorKind::InvalidData,"invocation source framing unsupported"))?;if bytes.len()>LIMIT||bound>16*1024*1024{return Err(io::Error::new(io::ErrorKind::InvalidInput,"invocation source allocation bound"));}Ok(bound)}
fn applied(result:dm_store::Commit)->io::Result<()>{match result{dm_store::Commit::Applied=>Ok(()),dm_store::Commit::Conflict=>Err(io::Error::new(io::ErrorKind::WouldBlock,"invocation source publication conflict"))}}
pub(crate) fn load(store:&Store,key:&str)->io::Result<Option<(String,Vec<MetadataEvent>,Rows,dm_output::retained_memory::AllocationReservation)>>{
 let records=records(store.clone())?;let selector=format!("selector:{key}");
 let Some(bytes)=records.read_many(&[selector],64*1024,64*1024,None)?.pop().flatten()else{return Ok(None)};
 let selector:Selector=rmp_serde::from_slice(&bytes).map_err(io::Error::other)?;
 if !selector.root.starts_with("group:"){return Err(io::Error::new(io::ErrorKind::InvalidData,"invocation source root name"));}
 let pin=records.pin(&selector.root,None)?.ok_or_else(||io::Error::new(io::ErrorKind::InvalidData,"invocation source root missing"))?;
 let bytes=records.read_many(&[selector.root.clone()],LIMIT,LIMIT,None)?.pop().flatten().ok_or_else(||io::Error::new(io::ErrorKind::InvalidData,"invocation source group missing"))?;
 let allowance=preflight(&bytes)?;let lease=reserve(allowance.saturating_add(bytes.capacity()))?;if selector.root!=format!("group:{}",crate::content_hash::text(Sha256::digest(&bytes).into())){return Err(io::Error::new(io::ErrorKind::InvalidData,"invocation group content identity"));}
 let group:Group=rmp_serde::from_slice(&bytes).map_err(io::Error::other)?;
 if group.version!=1||group.key!=key||group.rows.is_empty()||group.rows.len()>128{return Err(io::Error::new(io::ErrorKind::InvalidData,"invocation group shape"));}
 let identity=crate::content_hash::named(b"semantic-invocation-group-source-v1",&(key,&group.events,&group.rows)).map(crate::content_hash::text);
 if identity.as_deref()!=Some(group.identity.as_str()){return Err(io::Error::new(io::ErrorKind::InvalidData,"invocation group semantic identity"));}
 let source=Arc::new(Source{records,store:store.clone(),_pin:pin,rows:group.rows,headers:group.headers,summaries:group.summaries});
 Ok(Some((group.identity,group.events,Rows{source},lease)))
}
pub(crate) fn publish(store:&Store,key:&str,events:Vec<MetadataEvent>,plans:&[InvocationPlan])->io::Result<()>{
 if plans.is_empty()||plans.len()>128{return Err(io::Error::new(io::ErrorKind::InvalidInput,"invocation group count"));}
 if plans.iter().any(|plan|plan.authored_header.is_some()){return Err(io::Error::new(io::ErrorKind::InvalidInput,"legacy authored invocation requires resident group"));}
 let records=records(store.clone())?;let directory=directory(store.clone())?;let stage=store.begin_producer_stage(None)?;
 let mut rows=Vec::with_capacity(plans.len());let mut children=Vec::new();let mut pending=Vec::new();let mut pending_bytes=0usize;
 for plan in plans {
  let template=plan.template_required()?;let bytes=encode(template.as_ref())?;let name=format!("template:{}",crate::content_hash::text(Sha256::digest(&bytes).into()));
  if pending_bytes.saturating_add(bytes.len())>LIMIT&&!pending.is_empty(){applied(records.write_many_owned(&pending,&BTreeMap::new(),&stage,None)?)?;pending.clear();pending_bytes=0;}
  pending_bytes+=bytes.len();children.push(records.locator_key(&name));rows.push(Projection::from_template(&template,name.clone()));pending.push((name,bytes));
 }
 if !pending.is_empty(){applied(records.write_many_owned(&pending,&BTreeMap::new(),&stage,None)?)?;}
 let mut headers=Vec::new();for plan in plans{let mut header=invocation_directory::InvocationHeader::required(plan)?;header.static_ids.clear();headers.push(header);}
 let header_bytes=encode(&headers)?;let header_name=format!("headers:{}",crate::content_hash::text(Sha256::digest(&header_bytes).into()));
 let mut summaries:Vec<_>=plans.iter().map(invocation_directory::InvocationSummary::from).collect();for row in &mut summaries{row.static_ids.clear();}
 let summary_bytes=encode(&summaries)?;let summary_name=format!("summaries:{}",crate::content_hash::text(Sha256::digest(&summary_bytes).into()));
 if header_bytes.len()>4*1024*1024||summary_bytes.len()>4*1024*1024{return Err(io::Error::new(io::ErrorKind::InvalidInput,"invocation directory projection page bound"));}
 applied(directory.write_many_owned(&[(header_name.clone(),header_bytes)],&BTreeMap::new(),&stage,None)?)?;
 applied(directory.write_many_owned(&[(summary_name.clone(),summary_bytes)],&BTreeMap::new(),&stage,None)?)?;
 children.extend([directory.locator_key(&header_name),directory.locator_key(&summary_name)]);
 let identity=crate::content_hash::named(b"semantic-invocation-group-source-v1",&(key,&events,&rows)).map(crate::content_hash::text).ok_or_else(||io::Error::other("invocation group digest"))?;
 let group=Group{version:1,key:key.to_owned(),identity,events,rows,headers:header_name,summaries:summary_name};let bytes=encode(&group)?;let name=format!("group:{}",crate::content_hash::text(Sha256::digest(&bytes).into()));
 applied(records.write_many_owned(&[(name.clone(),bytes)],&BTreeMap::from([(records.locator_key(&name),children)]),&stage,None)?)?;
 let pin=records.pin(&name,None)?.ok_or_else(||io::Error::other("published invocation group missing"))?;
 let selector=format!("selector:{key}");applied(records.write_many_with_external_dependencies(&[(selector.clone(),encode(&Selector{root:name.clone()})?)],&BTreeMap::from([(records.locator_key(&selector),vec![records.locator_key(&name)])]),None)?)?;
 stage.mark_complete_packed_members(None)?;drop(pin);Ok(())
}
