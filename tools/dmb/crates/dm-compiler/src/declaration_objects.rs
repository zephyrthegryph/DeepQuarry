//! Owner adapters over the shared typed ObjectWitness operation engine.
//! Unsupported declarations are explicit derivation steps, preserving side effects.
use std::{cell::{RefCell,Cell},collections::{HashMap,HashSet},sync::Arc};
use super::{declaration_operations,ClassPaths};
use dm_syntax::Item;
use std::sync::atomic::{AtomicUsize,Ordering};
static REUSED:AtomicUsize=AtomicUsize::new(0);static DERIVED:AtomicUsize=AtomicUsize::new(0);
static PHYSICAL_PREFLIGHT_DIAGNOSTICS:AtomicUsize=AtomicUsize::new(0);
static OUTPUT_REUSED:AtomicUsize=AtomicUsize::new(0);static OUTPUT_MISSED:AtomicUsize=AtomicUsize::new(0);static OUTPUT_RECORDED:AtomicUsize=AtomicUsize::new(0);static OUTPUT_UNSUPPORTED:AtomicUsize=AtomicUsize::new(0);
static HEADER_REUSED:AtomicUsize=AtomicUsize::new(0);static HEADER_MISSED:AtomicUsize=AtomicUsize::new(0);static HEADER_RECORDED:AtomicUsize=AtomicUsize::new(0);
pub(super) fn stats()->(usize,usize) {(REUSED.load(Ordering::Relaxed),DERIVED.load(Ordering::Relaxed))}
pub(super) fn output_stats()->(usize,usize,usize,usize){(OUTPUT_REUSED.load(Ordering::Relaxed),OUTPUT_MISSED.load(Ordering::Relaxed),OUTPUT_RECORDED.load(Ordering::Relaxed),OUTPUT_UNSUPPORTED.load(Ordering::Relaxed))}
pub(super) fn header_stats()->(usize,usize,usize){(HEADER_REUSED.load(Ordering::Relaxed),HEADER_MISSED.load(Ordering::Relaxed),HEADER_RECORDED.load(Ordering::Relaxed))}
const REJECTION_NAMES:[&str;27]=["template_absent","incoming_semantic","recipe_integrity","dynamic_owner","cursor_unavailable","relocation_absent","string_plan","string_assignment","external_owner","builder_unavailable","range_projection","string_membership","physical_preflight","class_projection","static_attachment","append_rejected","capture_plan_resources","capture_resource_alias","capture_protected_content","capture_protected_family","capture_token","capture_relocations","capture_statics","capture_budget","capture_member_missing","capture_member_unsupported","capture_resource_missing"];
static REJECTIONS:[AtomicUsize;27]=[const {AtomicUsize::new(0)};27];
fn rejected(reason:usize){REJECTIONS[reason].fetch_add(1,Ordering::Relaxed);}
pub(super) fn rejection_stats()->[usize;27]{std::array::from_fn(|index|REJECTIONS[index].load(Ordering::Relaxed))}
pub(super) fn rejection_report(before:[usize;27])->String{let now=rejection_stats();REJECTION_NAMES.iter().enumerate().filter_map(|(index,name)|{let count=now[index].saturating_sub(before[index]);(count>0).then(||format!("{name}={count}"))}).collect::<Vec<_>>().join(" ")}
const TIMING_NAMES:[&str;14]=["incoming","incoming_lists","replay","strings","projection","preflight","class_recipe","append","finalization","prefetch","group_read","group_decode","capture","protected_list"];
static TIMING_CALLS:[AtomicUsize;14]=[const {AtomicUsize::new(0)};14];
static TIMING_NANOS:[std::sync::atomic::AtomicU64;14]=[const {std::sync::atomic::AtomicU64::new(0)};14];
// Counts identify declining proof gates, not unique owners; nested callers may decline together.
const INCOMING_DECLINE_NAMES:[&str;8]=["proof_bytes","proof_rows","list_words","scope_slots","variable_slots","path_bytes","wanted_variables","header_list_unavailable"];
static INCOMING_DECLINES:[std::sync::atomic::AtomicU64;8]=[const {std::sync::atomic::AtomicU64::new(0)};8];
fn incoming_decline<T>(reason:usize)->Option<T>{if timing_enabled(){INCOMING_DECLINES[reason].fetch_add(1,Ordering::Relaxed);}None}
static PROOF_BYTES:[std::sync::atomic::AtomicU64;4]=[const {std::sync::atomic::AtomicU64::new(0)};4];
fn timing_enabled()->bool{static ENABLED:std::sync::OnceLock<bool>=std::sync::OnceLock::new();*ENABLED.get_or_init(||std::env::var_os("DM_BUILD_TRACE").is_some())}
pub(super) struct TimingScope {stage:usize,start:std::time::Instant}
impl Drop for TimingScope {fn drop(&mut self){TIMING_CALLS[self.stage].fetch_add(1,Ordering::Relaxed);TIMING_NANOS[self.stage].fetch_add(self.start.elapsed().as_nanos().min(u64::MAX as u128) as u64,Ordering::Relaxed);}}
pub(super) fn timing(stage:usize)->Option<TimingScope>{timing_enabled().then(||TimingScope{stage,start:std::time::Instant::now()})}
fn proof_bytes(kind:usize,bytes:usize){if timing_enabled(){PROOF_BYTES[kind].fetch_add(bytes as u64,Ordering::Relaxed);}}
pub(super) struct TimingSnapshot {calls:[usize;14],nanos:[u64;14],bytes:[u64;4],variable_components:[u64;5],incoming_declines:[u64;8]}
pub(super) fn timing_snapshot()->TimingSnapshot{TimingSnapshot{calls:std::array::from_fn(|index|TIMING_CALLS[index].load(Ordering::Relaxed)),nanos:std::array::from_fn(|index|TIMING_NANOS[index].load(Ordering::Relaxed)),bytes:std::array::from_fn(|index|PROOF_BYTES[index].load(Ordering::Relaxed)),variable_components:crate::declaration_queries::variable_component_stats(),incoming_declines:std::array::from_fn(|index|INCOMING_DECLINES[index].load(Ordering::Relaxed))}}
pub(super) fn timing_report(before:&TimingSnapshot)->String{let now=timing_snapshot();let mut parts:Vec<_>=TIMING_NAMES.iter().enumerate().filter_map(|(index,name)|{let count=now.calls[index].saturating_sub(before.calls[index]);(count>0).then(||format!("{name}={:.3}s/{count}",now.nanos[index].saturating_sub(before.nanos[index]) as f64/1e9))}).collect();parts.push(format!("ancestor_list_bytes={} copied_list_bytes={} encoded_proof_bytes={} protected_prefix_bytes={}",now.bytes[0].saturating_sub(before.bytes[0]),now.bytes[1].saturating_sub(before.bytes[1]),now.bytes[2].saturating_sub(before.bytes[2]),now.bytes[3].saturating_sub(before.bytes[3])));parts.push(format!("variable_component_hits={} absent={} invalid={} admission={} evictions={}",now.variable_components[0].saturating_sub(before.variable_components[0]),now.variable_components[1].saturating_sub(before.variable_components[1]),now.variable_components[2].saturating_sub(before.variable_components[2]),now.variable_components[3].saturating_sub(before.variable_components[3]),now.variable_components[4].saturating_sub(before.variable_components[4])));for(index,name)in INCOMING_DECLINE_NAMES.iter().enumerate(){let count=now.incoming_declines[index].saturating_sub(before.incoming_declines[index]);if count>0{parts.push(format!("incoming_decline_{name}={count}"));}}parts.join(" ")}
#[derive(Clone,serde::Serialize,serde::Deserialize)]
pub(super) struct OwnerOutput {#[serde(skip)]pub publication_lease:Option<Arc<dm_work::retained_memory::AllocationReservation>>,pub physical:dm_output::wire_image::PhysicalRange,pub recipe:dm_output::class_recipe::SymbolicClassRecipe,pub input:String,pub class:u32,pub strings:Vec<(Vec<u8>,u32)>,pub resources:Vec<(String,u32)>,pub dynamic:Vec<crate::bootstrap::PendingDynamic>,#[serde(default)] pub relocation:Option<dm_output::range_relocation::RangeRelocationRecipe>,#[serde(default)] pub string_reads:Vec<super::range_recipe::StringRead>,#[serde(default)] pub statics:Vec<(String,u32,bool)>,#[serde(default)] pub variable_bindings:Vec<declaration_operations::OwnerVariableBinding>,#[serde(default)] pub binding_receipt:Option<Arc<crate::bootstrap::canonical::ClassBindingReceipt>>,#[serde(default,deserialize_with="declaration_operations::bounded_readsets")] pub declaration_reads:Option<Vec<declaration_operations::DeclarationReadSet>>,#[serde(default)] pub named_fields:Option<crate::bootstrap::canonical::NamedFieldRecipe>}
pub(super) struct OutputCapture {cursor:dm_output::wire_image::PhysicalRangeCursor,dynamic_start:usize,prefix_lists:Vec<(u32,String)>,initial_values:Option<(u32,usize,[u8;32])>,initial_checkpoint:Option<dm_output::wire_image::InitialAppendCheckpoint>}
const SCHEMA_BYTES:usize=8*1024*1024;
fn schema_account()->Arc<dm_work::retained_memory::AllocationAccount>{static ACCOUNT:std::sync::OnceLock<Arc<dm_work::retained_memory::AllocationAccount>>=std::sync::OnceLock::new();ACCOUNT.get_or_init(||Arc::new(Default::default())).clone()}
#[derive(Debug)] struct SchemaPressure;
impl std::fmt::Display for SchemaPressure{fn fmt(&self,f:&mut std::fmt::Formatter<'_>)->std::fmt::Result{f.write_str("owner schema capture budget")}}
impl std::error::Error for SchemaPressure{}
struct PendingOutput {
 schema_leases:Vec<dm_work::retained_memory::AllocationReservation>,
 token:dm_output::wire_image::RangeCaptureToken,
 object:Arc<OwnerObject>,recipe:dm_output::class_recipe::SymbolicClassRecipe,
 input:String,class:u32,strings:Vec<(Vec<u8>,u32)>,resources:Vec<(String,u32)>,dynamic:Vec<crate::bootstrap::PendingDynamic>,sites:Vec<dm_output::range_relocation::RangeSite>,string_reads:Vec<super::range_recipe::StringRead>,statics:Vec<(String,u32,bool)>,prefix_lists:Vec<(u32,String)>,variable_bindings:Vec<declaration_operations::OwnerVariableBinding>,binding_receipt:Option<Arc<crate::bootstrap::canonical::ClassBindingReceipt>>,declaration_reads:Option<Vec<declaration_operations::DeclarationReadSet>>,named_fields:Option<crate::bootstrap::canonical::NamedFieldRecipe>,
}
#[derive(Default)]
struct OutputWindow {pending:Vec<PendingOutput>,bytes:usize}
thread_local! {static OUTPUT_WINDOW:RefCell<OutputWindow>=RefCell::new(OutputWindow::default());}
/// Each token freezes list history immediately; only typed page publication is
/// deferred. A reopened owner cannot change an earlier fragment's list bytes.
pub(super) fn discard_output_window(){OUTPUT_WINDOW.with(|window|*window.borrow_mut()=OutputWindow::default());declaration_operations::discard_owner_publications();}
/// Seal deferred owners before admitting another member source. Pending
/// OwnerObjects retain source leases even when the optional cache evicts them.
/// Keep 2.5 MiB of the fixed 4 MiB workspace available for authoring scratch.
pub(super) fn prepare_owner_admission(image:&mut impl dm_output::assembly::AssemblyImage)->Result<(),String>{
 let live=declaration_operations::trim_cache_only_member_sources(1536*1024);
 let pending=OUTPUT_WINDOW.with(|window|window.borrow().pending.len());
 if pending>0&&live>=1536*1024 {
  if std::env::var_os("DM_BUILD_TRACE").is_some(){eprintln!("DM_BUILD_TRACE owner output admission seal: owners={pending} member_workspace_bytes={live}");}
  flush_output_window(image)?;
  declaration_operations::flush_owner_publications()?;
 }
 Ok(())
}
pub(super) fn flush_output_window(image:&mut impl dm_output::assembly::AssemblyImage)->Result<(),String>{
 let _timing=timing(8);
 // Seal frozen rows independently of the bounded storage queue. Its size,
 // same-owner reads, prefetch and generation completion retain flush barriers.
 let window=OUTPUT_WINDOW.with(|window|std::mem::take(&mut *window.borrow_mut()));
 if window.pending.is_empty(){return Ok(());}
 let mut metadata=Vec::with_capacity(window.pending.len());let mut tokens=Vec::with_capacity(window.pending.len());
 for pending in window.pending {tokens.push(pending.token);metadata.push((pending.object,pending.recipe,pending.input,pending.class,pending.strings,pending.resources,pending.dynamic,pending.sites,pending.string_reads,pending.statics,pending.prefix_lists,pending.variable_bindings,pending.binding_receipt,pending.declaration_reads,pending.named_fields,pending.schema_leases));}
 let ranges=dm_output::wire_image::RangeCaptureToken::finish_batch(tokens).map_err(|error|error.to_string())?;
 if ranges.len()!=metadata.len(){return Err("owner output capture batch length mismatch".into());}
 for (physical,(object,recipe,input,class,strings,resources,dynamic,sites,string_reads,statics,_prefix_lists,variable_bindings,binding_receipt,declaration_reads,mut named_fields,_schema_leases)) in ranges.into_iter().zip(metadata){
  let relocation=Some(dm_output::range_relocation::RangeRelocationRecipe::new(&physical,sites).map_err(|error|error.to_string())?);
  if let Some(names)=&mut named_fields{names.source=physical.relocation_identity().map_err(|error|error.to_string())?;}
  let output=Arc::new(OwnerOutput{publication_lease:None,physical,recipe,input,class,strings,resources,dynamic,relocation,string_reads,statics,variable_bindings,binding_receipt,declaration_reads,named_fields});
  *object.output.borrow_mut()=Some(output);object.output_dirty.set(true);object.output_pending.set(false);
  declaration_operations::publish_owner(&object.key,&object.expected,&object.plans.borrow(),&object.encoded.borrow(),&object.members,object.header.borrow().clone(),object.output.borrow().clone(),object.context.as_ref(),object.restoration)?;
  OUTPUT_RECORDED.fetch_add(1,Ordering::Relaxed);
 }
 Ok(())
}
// The admitted source envelope survives optional handoff eviction through
// nested scopes and pending output. Publication reserves its own copies first.
struct OwnerObject {restoration:declaration_operations::OwnerRestoration,_handoff_lease:Option<Arc<dm_work::retained_memory::AllocationReservation>>,context:Option<Arc<declaration_operations::OwnerArtifactContext>>,key:String,expected:Vec<String>,keys_by_child:Vec<Option<usize>>,closed_member_program:bool,expected_set:HashSet<String>,encoded_bytes:Cell<usize>,plans:RefCell<HashMap<String,Arc<declaration_operations::Plan>>>,members:declaration_operations::OwnerMemberBytes,closed_prefetch:Option<Arc<declaration_operations::OwnedClosedPrefetch>>,header:RefCell<Option<Arc<dm_output::class_recipe::SymbolicClassRecipe>>>,header_dirty:Cell<bool>,output:RefCell<Option<Arc<OwnerOutput>>>,output_dirty:Cell<bool>,output_pending:Cell<bool>,encoded:RefCell<HashMap<String,Vec<u8>>>,dirty:bool}
thread_local! {static ACTIVE:RefCell<Option<Arc<OwnerObject>>>=const {RefCell::new(None)};}
pub(super) struct OwnerScope(Option<Arc<OwnerObject>>);
impl OwnerScope {
 pub(super) fn finish(self)->Result<(),String> {
  let current=ACTIVE.with(|active|active.borrow().clone());
  if let Some(current)=current {if !current.output_pending.get()&&(current.dirty||current.header_dirty.get()||current.output_dirty.get()||!current.encoded.borrow().is_empty()) {
   declaration_operations::publish_owner(&current.key,&current.expected,&current.plans.borrow(),&current.encoded.borrow(),&current.members,current.header.borrow().clone(),current.output.borrow().clone(),current.context.as_ref(),current.restoration)?;
  }}
  Ok(())
 }
}
impl Drop for OwnerScope {fn drop(&mut self){ACTIVE.with(|active|*active.borrow_mut()=self.0.take());}}
pub(super) fn activate(item:&Item,plan:&super::default_plans::OwnerDeclarationPlan,context:Option<Arc<declaration_operations::OwnerArtifactContext>>)->Result<OwnerScope,String> {
 let members:Vec<_>=super::default_plans::declaration_members(item).map(|(index,_)|index).collect();
 let projected=plan.operation_members.as_ref().filter(|rows|{
  rows.len()==plan.operation_keys.len()&&rows.iter().enumerate().all(|(at,(member,key))|*member<members.len()&&*key==at&&(at==0||rows[at-1].0<*member))
 });
 let mut keys_by_child=vec![None;item.children.len()];
 let expected=if let Some(rows)=projected{
  // Source query ordinals bind to current raw AST positions only here. Proc
  // insertions change provenance, not the ordered authored operation result.
  for(member,key)in rows{keys_by_child[members[*member]]=Some(*key);}
  plan.operation_keys.clone()
 }else{
  // Excluded producer schemas remain the original exact source path.
  let mut keys=Vec::new();for(index,child)in item.children.iter().enumerate(){if declaration_operations::eligible(&child.header){keys_by_child[index]=Some(keys.len());keys.push(declaration_operations::key(item.header.trim(),&child.header));}}keys
 };
 let key=declaration_operations::owner_key(&expected);
 let (plans,members,header,output,closed_prefetch,grouped,handoff_lease,restoration)=declaration_operations::owner_plans(&key,&expected,context.as_ref())?;
 let expected_set=expected.iter().cloned().collect();
 let object=Arc::new(OwnerObject {restoration,_handoff_lease:handoff_lease,context,key,expected,keys_by_child,closed_member_program:plan.closed_member_program,expected_set,encoded_bytes:Cell::new(0),plans:RefCell::new(plans),members,closed_prefetch,header:RefCell::new(header),header_dirty:Cell::new(false),output:RefCell::new(output),output_dirty:Cell::new(false),output_pending:Cell::new(false),encoded:RefCell::new(HashMap::new()),dirty:!grouped});Ok(OwnerScope(ACTIVE.with(|active|active.replace(Some(object)))))
}
impl Drop for OwnerObject{fn drop(&mut self){declaration_operations::member_sources_released();}}
impl OwnerObject {
 fn plan(&self,key:&str)->Result<Option<Arc<declaration_operations::Plan>>,String> {
  if let Some(plan)=self.plans.borrow().get(key){return Ok(Some(Arc::clone(plan)));}
  let bytes=match self.members.get(key){Ok(Some(bytes))=>bytes,Ok(None)=>return Ok(None),Err(error)if error.kind()==std::io::ErrorKind::Unsupported&&!dm_store::source_error::is_required_source_error(&error)=>return Ok(None),Err(error)=>return Err(error.to_string())};
  let Some(plan)=declaration_operations::decode_member(key,&bytes[..]) else{return Ok(None);};
  self.plans.borrow_mut().insert(key.to_owned(),Arc::clone(&plan));Ok(Some(plan))
 }
 fn materialize(&self)->Result<bool,String> {for key in &self.expected{if self.plan(key)?.is_none(){return Ok(false);}}Ok(true)}
}
pub(super) fn current_plan(key:&str)->Result<Option<Arc<declaration_operations::Plan>>,String> {ACTIVE.with(|active|match active.borrow().as_ref(){Some(object)=>object.plan(key),None=>Ok(None)})}

pub(super) fn recorded(key:&str,plan:Arc<declaration_operations::Plan>,bytes:&[u8]) {ACTIVE.with(|active| {if let Some(active)=active.borrow().as_ref() {if active.expected_set.contains(key)&&active.encoded_bytes.get().saturating_add(bytes.len())<=1024*1024 {active.encoded_bytes.set(active.encoded_bytes.get()+bytes.len());active.plans.borrow_mut().insert(key.to_owned(),plan);active.encoded.borrow_mut().insert(key.to_owned(),bytes.to_vec());}}});}

pub(super) struct HeaderInput {key:String,row:byond_dmb::dmb::Class,identity:String,query:crate::declaration_queries::LogicalClassInput,partial:bool,base:dm_output::object_directory::AllocationCounts,
 // Fixed class schema bounds this inventory. These are authenticated incoming
 // typed sites, never historical numeric IDs admitted without their contents.
 protected_lists:Vec<(byond_dmb::dmb::ClassReferenceSite,u32,ProtectedListWitness)>}
/// Runtime producer provenance is exact branch-local authority, never a
/// semantic identity. Native/untracked images retain the decoded exact path.
enum ProtectedListWitness {Producer(dm_output::typed_table::RowLicense),Exact(Vec<u8>)}
impl ProtectedListWitness {
 fn capture(image:&impl dm_output::assembly::AssemblyImage,id:u32)->Result<Self,String>{
  match image.list_row_license(id as usize){Some(license)=>Ok(Self::Producer(license)),None=>Ok(Self::Exact(header_list_identity(image,id)?))}
 }
 fn accepts(&self,image:&impl dm_output::assembly::AssemblyImage,id:u32)->Result<bool,String>{match self{Self::Producer(license)=>Ok(image.accepts_list_row(license)),Self::Exact(identity)=>Ok(header_list_identity(image,id)?==*identity)}}
 // Two possible Arc marker allocations survive their producer eviction. A
 // conservative per-handle charge covers both without pointer-based proof.
 fn retained_extra(&self)->usize{match self{Self::Producer(_)=>64,Self::Exact(identity)=>identity.capacity()}}
}
fn header_list_identity(image:&impl dm_output::assembly::AssemblyImage,id:u32)->Result<Vec<u8>,String> {
 let _timing=timing(13);
 if let Some(identity)=image.list_reference_identity(id).map_err(|error|error.to_string())? {
  let mut bytes=vec![identity.kind as u8];bytes.extend_from_slice(identity.digest.as_bytes());bytes.extend_from_slice(&(identity.words as u64).to_le_bytes());
  bytes.extend_from_slice(&(identity.width as u64).to_le_bytes());Ok(bytes)
 } else {
  let words=image.list_words(id).map_err(|error|error.to_string())?;
  Ok(crate::content_hash::named(b"owner-header-list-v1",words.as_slice()).ok_or("class header list identity failed")?.to_vec())
 }
}
/// One frozen binding directory per declaration generation. Its bounded Arc
/// is shared by metadata snapshots and never persisted as semantic truth.
pub(super) fn resource_binding_names(resources:&HashMap<String,u32>)->Arc<HashMap<u32,String>> {
 let mut names=HashMap::<u32,String>::new();let mut bytes=0usize;
 for (name,id) in resources {
  if name.len()>16384{return Arc::new(HashMap::new());}
  match names.entry(*id) {
   std::collections::hash_map::Entry::Vacant(entry)=>{
    bytes=bytes.saturating_add(name.len()+96);if bytes>4*1024*1024{return Arc::new(HashMap::new());}
    entry.insert(name.clone());
   },
   std::collections::hash_map::Entry::Occupied(mut entry)=>{if name<entry.get(){bytes=bytes.saturating_sub(entry.get().len()).saturating_add(name.len());entry.insert(name.clone());}},
  }
 }
 let bytes=names.capacity().saturating_mul(std::mem::size_of::<(u32,String)>()+8)
  .saturating_add(names.values().map(String::capacity).sum::<usize>());
 if bytes>4*1024*1024{return Arc::new(HashMap::new());}
 if std::env::var_os("DM_BUILD_TRACE").is_some(){eprintln!("DM_BUILD_TRACE incoming resource binding directory: entries={} charged_bytes={bytes}",names.len());}
 Arc::new(names)
}
// Resolve only authoritative typed declaration schemas. Dense assignments are
// projection inputs; names, values, flags and ordered membership are reads.
/// Opaque canonical receipts are MessagePack byte strings, not integer arrays.
/// Their containing typed site supplies the schema domain.
struct WitnessBytes(Vec<u8>);
impl serde::Serialize for WitnessBytes {fn serialize<S:serde::Serializer>(&self,serializer:S)->Result<S::Ok,S::Error>{serializer.serialize_bytes(&self.0)}}
/// Borrow nested canonical receipts as bytes; encoding them as integer sequences
/// recursively expands each witness at every containing schema layer.
struct WitnessSlice<'a>(&'a [u8]);
impl serde::Serialize for WitnessSlice<'_> {fn serialize<S:serde::Serializer>(&self,serializer:S)->Result<S::Ok,S::Error>{serializer.serialize_bytes(self.0)}}
// Unknown value families stay on ordinary derivation rather than losing a read.
struct IncomingWitness<'a,I:dm_output::assembly::AssemblyImage> {
 image:&'a I,resources:&'a HashMap<u32,String>,directories:Option<&'a std::sync::Mutex<crate::variable_directories::VariableDirectories>>,frontier:Option<&'a std::sync::Mutex<crate::declaration_queries::ClassReceiptFrontier>>,guards:crate::declaration_queries::SemanticGuards,class:u32,scopes:Option<HashMap<u32,(Arc<[u8]>,usize)>>,variables:HashMap<u32,Arc<[u8]>>,bytes:usize,rows:usize,
}
impl<I:dm_output::assembly::AssemblyImage> IncomingWitness<'_,I> {
 fn within_bytes(&self)->bool{if self.bytes>1024*1024{let _:Option<()>=incoming_decline(0);false}else{true}}
 fn within_limits(&self)->bool{if !self.within_bytes(){return false;}if self.rows>65536{let _:Option<()>=incoming_decline(1);false}else{true}}
 fn variable_slot_available(&self)->bool{if self.variables.len()>=16384{let _:Option<()>=incoming_decline(4);false}else{true}}
 fn guard_class(&mut self,id:u32){if let Some(license)=self.image.class_row_license(id as usize){if self.guards.strings.len()+self.guards.values.len()+self.guards.classes.len()+self.guards.lists.len()+self.guards.resources.len()<4096{self.guards.classes.push(license);}else{self.guards.complete=false;}}else{self.guards.complete=false;}}
 fn guard_list(&mut self,id:u32){if let Some(license)=self.image.list_row_license(id as usize){if self.guards.strings.len()+self.guards.values.len()+self.guards.classes.len()+self.guards.lists.len()+self.guards.resources.len()<4096{self.guards.lists.push(license);}else{self.guards.complete=false;}}else{self.guards.complete=false;}}
 fn string(&mut self,id:u32)->Option<Vec<u8>>{
  if let Some(license)=self.image.string_value_license(id){let bytes=license.retained_bytes();if self.guards.strings.len()+self.guards.values.len()+self.guards.classes.len()+self.guards.lists.len()+self.guards.resources.len()<4096&&self.bytes.saturating_add(bytes)<=1024*1024{self.bytes+=bytes;self.guards.strings.push(license);}else{self.guards.complete=false;}}else{self.guards.complete=false;}
  self.image.string_value(id).ok().flatten().map(|bytes|bytes.to_vec())
 }
 fn guard_value(&mut self,id:u32,procedure:bool){
  let license=if procedure{self.image.proc_row_license(id as usize)}else{self.image.variable_row_license(id as usize)};
  if let Some(license)=license{if self.guards.strings.len()+self.guards.values.len()+self.guards.classes.len()+self.guards.lists.len()+self.guards.resources.len()<4096{self.guards.values.push(if procedure{crate::declaration_queries::SemanticValueGuard::Procedure(license)}else{crate::declaration_queries::SemanticValueGuard::Variable(license)});}else{self.guards.complete=false;}}else{self.guards.complete=false;}
 }
 fn encode<T:serde::Serialize>(&mut self,value:&T)->Option<Vec<u8>> {
  // These witnesses are opaque equality commitments: no consumer decodes
  // their intermediate representation. Stream each exact typed node into a
  // fixed root, so parents cannot re-encode an ever-growing child byte tree.
  let (root,encoded)=crate::content_hash::compact_with_bytes(b"owner-incoming-node-v3",value)?;
  proof_bytes(2,encoded);self.bytes=self.bytes.saturating_add(root.len());self.rows+=1;
  (self.within_limits()).then(||root.to_vec())
 }
 fn class(&mut self,id:u32)->Option<Vec<u8>> {
  self.guard_class(id);
  let row=self.image.class(id as usize).ok()?;let path=self.string(row.path_string_id())?;
  self.encode(&WitnessSlice(&path))
 }
 fn resource(&mut self,id:u32)->Option<Vec<u8>> {
  let name=self.resources.get(&id)?.clone();
  // The path binding and native resource kind/content index together describe
  // the exact generation resource; no integer resemblance creates a reference.
  let row=self.image.resource_row(id as usize).ok()?;if self.guards.strings.len()+self.guards.values.len()+self.guards.classes.len()+self.guards.lists.len()+self.guards.resources.len()<4096{self.guards.resources.push((id,crate::content_hash::compact(b"incoming-resource-guard-v1",&(&name,&row))?));}else{self.guards.complete=false;}self.encode(&(name,row))
 }
 fn procedure(&mut self,id:u32)->Option<Vec<u8>> {
  self.guard_value(id,true);
  let row=self.image.proc(id as usize).ok()?;
  let mut strings=Vec::new();for id in row.strings {strings.push(if id==0xffff{None}else{Some(self.string(id)?)});}
  let mut lists=Vec::new();for id in row.code_locals_args {if id!=0xffff{self.guard_list(id);}lists.push(if id==0xffff{None}else{Some(header_list_identity(self.image,id).ok()?)});}
  let strings:Vec<_>=strings.iter().map(|value|value.as_deref().map(WitnessSlice)).collect();
  let lists:Vec<_>=lists.iter().map(|value|value.as_deref().map(WitnessSlice)).collect();
  self.encode(&(strings,row.source_parameter,row.source_kind,row.flags,row.extended_flags,lists))
 }
 fn value(&mut self,tag:u8,payload:u32)->Option<Vec<u8>> {
  let value=match tag {
   0|42=>self.encode(&payload)?,
   6=>{let bytes=self.string(payload)?;self.encode(&WitnessSlice(&bytes))?},
   12=>self.resource(payload)?,
   8=>{self.guards.complete=false;let class=self.image.mob_row(payload as usize).ok()?.class;self.class(class)?},
   59 if payload==0=>self.encode(&b"/client".as_slice())?,
   36|39|40 if payload==0=>self.encode(&(tag,0u32))?,
   9|10|11|32|36|39|40|63|89=>self.class(payload)?,
   38=>self.procedure(payload)?,
   _=>return None,
  };self.encode(&(tag,WitnessSlice(&value)))
 }
 fn variable(&mut self,id:u32)->Option<Vec<u8>> {
  // This accessor borrows one immutable current image for the entire header.
  // Repeated typed sites therefore consume the same already-derived immutable variable receipt.
  if let Some(root)=self.variables.get(&id){return Some(root.to_vec());}
  self.guard_value(id,false);
  if self.scopes.is_none() {
   // Address only variable IDs actually consumed by the typed incoming
   // schemas. Unrelated ancestor fields must not become decoded query reads.
   let incoming=self.image.class(self.class as usize).ok()?;
   let mut wanted=HashSet::new();wanted.insert(id);
   for (slot,pairs) in [(incoming.defining_variable_list_id(),true),(incoming.initialized_variable_list_id(),false)] {
    if slot==0xffff{continue;}self.guard_list(slot);
    // Consume the same exact list directory as ancestor lookup: its producer
    // already observed IDs/ordinals. Values and owner paths remain later reads.
    let directory=if pairs {self.directories.and_then(|directories|directories.lock().unwrap_or_else(|error|error.into_inner()).lookup(self.image,slot).ok().flatten())}else{None};
    if let Some(directory)=directory {wanted.extend(directory.ids());}
    else {
     let schema=if pairs{dm_output::list_projection::Schema::VariablePairs}else{dm_output::list_projection::Schema::InitialValues};
     let rows=self.image.list_projection(slot,schema).ok()?;for row in rows{wanted.insert(row[0]);}
    }
    if wanted.len()>16384{return incoming_decline(6);}
   }
   self.bytes=self.bytes.saturating_add(wanted.capacity()*(std::mem::size_of::<u32>()+8));if !self.within_bytes(){return None;}
   let mut scopes=HashMap::new();let mut next=self.class;let mut seen=HashSet::new();
   while next!=0xffff {
    if !seen.insert(next)||seen.len()>256{return None;}
    self.guard_class(next);let owner=self.image.class(next as usize).ok()?;if owner.defining_variable_list_id()!=0xffff{self.guard_list(owner.defining_variable_list_id());}let path:Arc<[u8]>=Arc::from(self.string(owner.path_string_id())?);
    if path.len()>16384{return incoming_decline(5);}
    self.bytes=self.bytes.saturating_add(path.len()+32);if !self.within_bytes(){return None;}
    if owner.defining_variable_list_id()!=0xffff {
     let directory=match self.directories {Some(directories)=>directories.lock().unwrap_or_else(|error|error.into_inner()).lookup(self.image,owner.defining_variable_list_id()).ok().flatten(),None=>None};
     if let Some(directory)=directory {
      // The directory certifies only ID/ordinal structure under the exact
      // current immutable list identity. Owner/path and typed variable values
      // remain this consuming witness's reads, and nearest scope wins.
      for variable in &wanted {if scopes.contains_key(variable){continue;}if let Some(ordinal)=directory.ordinal(*variable){if scopes.len()>=16384{return incoming_decline(3);}self.bytes=self.bytes.saturating_add(96);if !self.within_bytes(){return None;}scopes.insert(*variable,(Arc::clone(&path),ordinal));}}
     }else{
      // Optional directory pressure must retain the same producer projection
      // path; only native/resident sources decode words in the generic adapter.
      let projected=self.image.list_projection(owner.defining_variable_list_id(),dm_output::list_projection::Schema::VariablePairs).ok()?;
      if projected.len()>32768{return None;}
      for pair in projected{
       if !wanted.contains(&pair[0]){continue;}
       if scopes.len()>=16384{return incoming_decline(3);}
       if let std::collections::hash_map::Entry::Vacant(entry)=scopes.entry(pair[0]) {self.bytes=self.bytes.saturating_add(96);if !self.within_bytes(){return None;}entry.insert((Arc::clone(&path),pair[1]as usize));}
      }
     }
    }
    if scopes.len()==wanted.len(){break;}
    next=owner.parent_class_id();
   }
   self.scopes=Some(scopes);
  }
  let scope=self.scopes.as_ref()?.get(&id)?.clone();
  let cached=self.frontier.and_then(|frontier|frontier.lock().unwrap_or_else(|error|error.into_inner()).semantic_variable(id)).filter(|receipt|{let valid=self.image.accepts_variable_row(&receipt.row)&&receipt.guards.valid(self.image,self.resources);crate::declaration_queries::variable_component_stat(if valid{0}else{2});valid});
  let components=if let Some(receipt)=cached{receipt}else{
   let row=self.image.variable(id as usize).ok()?;
   let mut isolated=IncomingWitness{image:self.image,resources:self.resources,directories:self.directories,frontier:self.frontier,guards:crate::declaration_queries::SemanticGuards{complete:true,..Default::default()},class:self.class,scopes:None,variables:HashMap::new(),bytes:0,rows:0};
   let name=isolated.string(row.name)?;let value=isolated.value(row.kind,row.value)?;
   if let Some(license)=self.image.variable_row_license(id as usize){if let Some(frontier)=self.frontier{frontier.lock().unwrap_or_else(|error|error.into_inner()).retain_semantic_variable(id,&name,&value,&isolated.guards,license,isolated.bytes,isolated.rows);}}
   // A declined optional memo still consumes exactly the derived components.
   self.bytes=self.bytes.saturating_add(isolated.bytes);self.rows=self.rows.saturating_add(isolated.rows);self.merge_list_guards(&isolated.guards);
   if !self.within_limits(){return None;}
   let root=self.encode(&((WitnessSlice(&scope.0),scope.1),WitnessSlice(&name),WitnessSlice(&value)))?;
   self.bytes=self.bytes.saturating_add(64+root.len());if !self.within_bytes()||!self.variable_slot_available(){return None;}
   self.variables.insert(id,Arc::from(root.as_slice()));return Some(root);
  };
  // Retain the original logical work admission even though no payload is read.
  self.bytes=self.bytes.saturating_add(components.bytes);self.rows=self.rows.saturating_add(components.rows);self.merge_list_guards(&components.guards);
  if !self.within_limits(){return None;}
  let root=self.encode(&((WitnessSlice(&scope.0),scope.1),WitnessSlice(&components.name),WitnessSlice(&components.value)))?;
  self.bytes=self.bytes.saturating_add(64+root.len());if !self.within_bytes()||!self.variable_slot_available(){return None;}
  self.variables.insert(id,Arc::from(root.as_slice()));Some(root)
 }
 fn tagged(&mut self,value:byond_dmb::operands::Value)->Option<Vec<u8>> {
  if value.tag()==42 {return self.encode(&(value.tag_word,value.data_word,value.extra_word));}
  let target=self.value(value.tag(),value.id())?;
  // Keep non-ID tag/data bits exact, including unusual scalar flags.
  self.encode(&(value.tag_word&!0xff00,value.data_word&!0xffff,value.extra_word,WitnessSlice(&target)))
 }
 fn merge_list_guards(&mut self,guards:&crate::declaration_queries::SemanticGuards){
  self.guards.complete &= guards.complete;
  if self.guards.strings.len()+self.guards.values.len()+self.guards.classes.len()+self.guards.lists.len()+self.guards.resources.len()+guards.strings.len()+guards.values.len()+guards.classes.len()+guards.lists.len()+guards.resources.len()<=4096{
   self.guards.strings.extend(guards.strings.iter().cloned());self.guards.values.extend(guards.values.iter().cloned());self.guards.classes.extend(guards.classes.iter().cloned());self.guards.lists.extend(guards.lists.iter().cloned());self.guards.resources.extend(guards.resources.iter().copied());
  }else{self.guards.complete=false;}
 }
 fn list(&mut self,site:byond_dmb::dmb::ClassReferenceSite,id:u32)->Result<Option<Vec<u8>>,String> {
  use byond_dmb::dmb::ClassReferenceSite as Site;
  use crate::declaration_queries::SemanticListKey;
  if !matches!(site,Site::Verbs|Site::Procedures|Site::Overrides){return Ok(self.list_inner(site,id,false,SemanticListKey::Scoped(self.class,site as u8,id)));}
  // Exact current immutable producer identity, never a receiver or pointer key.
  let identity=match self.image.list_reference_identity(id){Ok(value)=>value,Err(error)if error.kind()==std::io::ErrorKind::Unsupported&&!dm_output::source_error::is_required_source_error(&error)=>None,Err(error)=>return Err(error.to_string())};
  let key=identity.and_then(|identity|{
   if !matches!(identity.width,2|4)||identity.digest.len()!=64{return None;}
   let mut digest=[0;32];for(at,pair)in identity.digest.as_bytes().chunks_exact(2).enumerate(){let hex=|byte:u8|match byte{b'0'..=b'9'=>Some(byte-b'0'),b'a'..=b'f'=>Some(byte-b'a'+10),b'A'..=b'F'=>Some(byte-b'A'+10),_=>None};digest[at]=(hex(pair[0])?<<4)|hex(pair[1])?;}
   Some(SemanticListKey::Artifact{site:site as u8,kind:identity.kind as u8,digest,words:identity.words,width:identity.width})
  }).unwrap_or(SemanticListKey::Scoped(u32::MAX,site as u8,id));
  let mut isolated=IncomingWitness{image:self.image,resources:self.resources,directories:self.directories,frontier:self.frontier,guards:crate::declaration_queries::SemanticGuards{complete:true,..Default::default()},class:self.class,scopes:None,variables:HashMap::new(),bytes:0,rows:0};
  let result=isolated.list_inner(site,id,true,key);
  self.bytes=self.bytes.saturating_add(isolated.bytes);self.rows=self.rows.saturating_add(isolated.rows);
  self.merge_list_guards(&isolated.guards);
  Ok(result.filter(|_|self.within_limits()))
 }
 fn list_inner(&mut self,site:byond_dmb::dmb::ClassReferenceSite,id:u32,receiver_independent:bool,key:crate::declaration_queries::SemanticListKey)->Option<Vec<u8>> {
  if receiver_independent{self.guard_list(id);}
  if let Some(receipt)=self.frontier.and_then(|frontier|frontier.lock().unwrap_or_else(|error|error.into_inner()).semantic_list(key)).filter(|receipt|receipt.guards.valid(self.image,self.resources)){
   if receiver_independent{self.bytes=self.bytes.saturating_add(receipt.bytes);self.rows=self.rows.saturating_add(receipt.rows);if !self.within_limits(){return None;}}
   self.merge_list_guards(&receipt.guards);return Some(receipt.root.to_vec());
  }
  if !receiver_independent{self.guard_class(self.class);self.guard_list(id);}
  let _timing=timing(1);
  use byond_dmb::dmb::ClassReferenceSite as Site;
  let borrowed=self.image.list_words(id).ok()?;
  if borrowed.len()>65536{return incoming_decline(2);}
  proof_bytes(1,borrowed.len().saturating_mul(4));let words=borrowed.as_slice();
  let mut members=Vec::new();
  match site {
   Site::Declarations=>{if words.len()%2!=0{return None;}for pair in words.chunks_exact(2){let variable=self.variable(pair[0])?;members.push(self.encode(&(WitnessSlice(&variable),pair[1]))?);}},
   Site::Verbs|Site::Procedures=>{for id in words.iter(){members.push(self.procedure(*id)?);}},
   Site::InitialValues|Site::Overrides=>{
    let mut at=0;while at<words.len(){let key=*words.get(at)?;
     let (value,len)=byond_dmb::operands::Value::decode(words.get(at+1..)?).ok()?;
     let key=if site==Site::InitialValues{self.variable(key)?}else{let bytes=self.string(key)?;self.encode(&WitnessSlice(&bytes))?};
     let value=self.tagged(value)?;members.push(self.encode(&(WitnessSlice(&key),WitnessSlice(&value)))?);at=at.checked_add(len+1)?;
    }
   },_=>return None,
  }
  // The typed list is the immutable composition boundary. Header parents
  // consume its fixed root rather than embedding the full member proof tree;
  // every member schema/value still enters this canonical streamed digest.
  let members:Vec<_>=members.into_iter().map(WitnessBytes).collect();
  let (root,encoded)=crate::content_hash::compact_with_bytes(b"owner-incoming-list-v3-binary",&(site,members))?;
  proof_bytes(2,encoded);self.bytes=self.bytes.saturating_add(encoded);self.rows+=1;
  if !self.within_limits(){return None;}
  if let Some(frontier)=self.frontier{frontier.lock().unwrap_or_else(|error|error.into_inner()).retain_semantic_list(key,root,self.guards.clone(),self.bytes,self.rows);}Some(root.to_vec())
 }
}
fn ancestry_proof(class:u32,image:&impl dm_output::assembly::AssemblyImage,metadata:&crate::bootstrap::TypeMetadataState)->Option<Vec<(u32,u32,u32,bool)>>{
 let mut proof=Vec::new();let mut next=class;let mut seen=HashSet::new();while next!=0xffff{if !seen.insert(next)||seen.len()>256{return None;}let row=image.class(next as usize).ok()?;proof.push((next,row.parent_class_id(),row.path_string_id(),metadata.authored_texts.contains(&next)));next=row.parent_class_id();}Some(proof)
}
fn ancestry_receipt(proof:&[(u32,u32,u32,bool)],image:&impl dm_output::assembly::AssemblyImage)->Option<[u8;32]>{
 let mut root=crate::content_hash::compact(b"declaration-ancestry-empty-v2",&())?;for(_,_,path,authored)in proof.iter().rev(){root=crate::declaration_queries::LogicalClassInput::ancestry_step(&image.string_value(*path).ok()??,*authored,root)?;}Some(root)
}
fn current_receipt(class:u32,image:&impl dm_output::assembly::AssemblyImage,metadata:&crate::bootstrap::TypeMetadataState)->Result<Option<Arc<crate::declaration_queries::InheritanceReceipt>>,String>{
 current_receipt_with_validation(class,image,metadata,None)
}
fn current_receipt_with_validation<'a,I:dm_output::assembly::AssemblyImage>(class:u32,image:&'a I,metadata:&'a crate::bootstrap::TypeMetadataState,validation:Option<&mut crate::declaration_queries::RequestValidation<'a,I>>)->Result<Option<Arc<crate::declaration_queries::InheritanceReceipt>>,String>{
 current_source_receipt_with_validation(class,image,metadata,validation,false)
}
/// Partial entry consumes scalar/ancestry policy independently of untouched
/// reference facts. Full replay/capture retains the complete guard path.
fn current_source_receipt_with_validation<'a,I:dm_output::assembly::AssemblyImage>(class:u32,image:&'a I,metadata:&'a crate::bootstrap::TypeMetadataState,validation:Option<&mut crate::declaration_queries::RequestValidation<'a,I>>,ancestry_only:bool)->Result<Option<Arc<crate::declaration_queries::InheritanceReceipt>>,String>{
 let Some(frontier)=&metadata.class_receipts else{return Ok(None);};let Some(receipt)=frontier.lock().unwrap_or_else(|error|error.into_inner()).get(class)else{return Ok(None);};
 let mut local={let frontier=frontier.lock().unwrap_or_else(|error|error.into_inner());crate::declaration_queries::RequestValidation::new(image,&metadata.resource_names,&metadata.authored_texts,&frontier)};
 let validation=validation.unwrap_or(&mut local);
 if !ancestry_only&&(!validation.guards(&receipt)||image.class(class as usize).map_err(|error|error.to_string())?!=receipt.row){return Ok(None);}
 let id=receipt.row.overrides;
 // The cached digest is owned by the exact producer row version. A changed
 // branch or an untracked image must validate through the original identity.
 if !ancestry_only&&!receipt.overrides_license.as_ref().is_some_and(|license|image.accepts_list_row(license)){
  let identity=if id==0xffff{Vec::new()}else{header_list_identity(image,id)?};if identity!=receipt.overrides_identity{return Ok(None);}
 }
 if !validation.ancestry(&receipt.ancestry_proof)?||(ancestry_only&&receipt.ancestry_root!=receipt.ancestry_proof.root){return Ok(None);}Ok(Some(receipt))
}
fn site_value<I:dm_output::assembly::AssemblyImage>(incoming:&mut IncomingWitness<'_,I>,site:byond_dmb::dmb::ClassReferenceSite,id:u32)->Result<Option<Vec<u8>>,String>{
 use byond_dmb::dmb::ClassReferenceTable as Table;
 if id==0xffff{return Ok(Some(Vec::new()));}
 if site.table()==Table::List{return incoming.list(site,id);}
 Ok((||{match site.table(){Table::String=>incoming.string(id),Table::Class=>{incoming.guard_class(id);let row=incoming.image.class(id as usize).ok()?;incoming.string(row.path_string_id())},Table::List=>unreachable!(),Table::Resource=>incoming.resource(id),Table::Procedure=>incoming.procedure(id)}})())
}
pub(super) fn record_final_receipt(class:u32,image:&impl dm_output::assembly::AssemblyImage,metadata:&crate::bootstrap::TypeMetadataState)->Result<(),String>{
 if let Some(frontier)=&metadata.binding_receipts{let mut frontier=frontier.lock().unwrap_or_else(|e|e.into_inner());if frontier.get(image,class)?.is_none(){frontier.capture(image,class)?;}}
 record_receipt(class,image,metadata,false)
}
fn record_receipt(class:u32,image:&impl dm_output::assembly::AssemblyImage,metadata:&crate::bootstrap::TypeMetadataState,force:bool)->Result<(),String>{
 use byond_dmb::dmb::ClassReferenceSite as Site;use crate::declaration_queries::LogicalClassInput;
 let Some(frontier)=&metadata.class_receipts else{return Ok(());};
 let mut validation={let frontier=frontier.lock().unwrap_or_else(|error|error.into_inner());crate::declaration_queries::RequestValidation::new(image,&metadata.resource_names,&metadata.authored_texts,&frontier)};
 let previous=frontier.lock().unwrap_or_else(|error|error.into_inner()).get(class);if previous.is_none()&&!force{return Ok(());}let row=image.class(class as usize).map_err(|error|error.to_string())?;
 let overrides_identity=if row.overrides==0xffff{Vec::new()}else if let Some(old)=previous.as_ref().filter(|old|old.row.overrides==row.overrides&&old.overrides_license.as_ref().is_some_and(|license|image.accepts_list_row(license))){old.overrides_identity.clone()}else{header_list_identity(image,row.overrides)?};
 let overrides_license=if row.overrides==0xffff{None}else{image.list_row_license(row.overrides as usize)};
 // Current source validation precedes any flattened ancestry reconstruction.
 // The receipt's root alone cannot license physical parent/path tuples.
 let shared_ancestry=match previous.as_ref(){Some(old)if old.ancestry_proof.value.0==class&&old.ancestry_root==old.ancestry_proof.root&&validation.ancestry(&old.ancestry_proof)?=>Some(Arc::clone(&old.ancestry_proof)),_=>None};
 let ancestry_rows=if shared_ancestry.is_some(){None}else{let Some(rows)=ancestry_proof(class,image,metadata)else{return Ok(());};Some(rows)};
 let ancestry_root=if let Some(proof)=&shared_ancestry{proof.root}else{let rows=ancestry_rows.as_ref().expect("unshared ancestry has current rows");match previous.as_ref().filter(|old|old.ancestry_proof.matches(rows)&&validation.guards(old)){Some(old)=>old.ancestry_root,None=>match ancestry_receipt(rows,image){Some(root)=>root,None=>return Ok(())}}};
 let (override_fact,mut guards)=if let Some(old)=previous.as_ref().filter(|old|old.overrides_identity==overrides_identity&&validation.guards(old)){(old.override_fact.clone(),crate::declaration_queries::SemanticGuards{complete:true,inherited:Some(Arc::clone(old)),..Default::default()})}else{
  let mut incoming=IncomingWitness{image,resources:&metadata.resource_names,directories:metadata.variable_directories.as_deref(),frontier:metadata.class_receipts.as_deref(),guards:crate::declaration_queries::SemanticGuards{complete:true,..Default::default()},class,scopes:None,variables:HashMap::new(),bytes:0,rows:0};
  let Some(value)=site_value(&mut incoming,Site::Overrides,row.overrides)?else{return Ok(());};let Some(fact)=LogicalClassInput::fact(Site::Overrides,&value)else{return Ok(());};(fact,incoming.guards)
 };
 // Release optional request metadata before admitting the newly produced node.
 drop(validation);
 let ancestry_proof=if let Some(proof)=shared_ancestry{proof}else{let Some(proof)=frontier.lock().unwrap_or_else(|error|error.into_inner()).ancestry_chain(image,ancestry_rows.as_ref().expect("unshared ancestry has current rows"))?else{return Ok(());};proof};
 if guards.inherited.as_ref().is_none_or(|old|!Arc::ptr_eq(&old.ancestry_proof,&ancestry_proof)&&!old.ancestry_proof.iter().eq(ancestry_proof.iter())){for(_,_,path,_)in ancestry_proof.iter(){if let Some(license)=image.string_value_license(*path){if guards.strings.len()+guards.values.len()+guards.classes.len()+guards.lists.len()+guards.resources.len()<4096{guards.strings.push(license);}else{guards.complete=false;}}else{guards.complete=false;}}}
 let scalar_root=if let Some(old)=previous.as_ref().filter(|old|old.row==row&&old.class_license.as_ref().is_some_and(|license|image.accepts_class_row(license))){old.scalar_root}else{let Some(root)=LogicalClassInput::scalar_root(&row)else{return Ok(());};root};let class_license=image.class_row_license(class as usize);
 frontier.lock().unwrap_or_else(|error|error.into_inner()).retain(class,row,scalar_root,class_license,overrides_identity,overrides_license,override_fact,ancestry_root,ancestry_proof,None,guards);Ok(())
}
/// Called only by the actual inherited-header copy producer. The parent receipt
/// is checked against its current full row/protected list before reuse; copied
/// override words are compared exactly before their typed fact root is shared.
pub(super) fn prepare_inherited_receipt(class:u32,parent:u32,image:&impl dm_output::assembly::AssemblyImage,metadata:&crate::bootstrap::TypeMetadataState)->Result<(),String>{
 // A source-selected complete output footprint can observe its own current
 // demand without eagerly minting a complete inherited input. Full fallback
 // still reads the authoritative image; this receipt is optional acceleration.
 if ACTIVE.with(|active|active.borrow().as_ref().is_some_and(|object|object.output.borrow().as_ref().is_some_and(|output|output.declaration_reads.as_ref().and_then(|reads|declaration_operations::consumed_sites(reads)).is_some()))){return Ok(());}
 use byond_dmb::dmb::ClassReferenceSite as Site;use crate::declaration_queries::LogicalClassInput;
 let Some(frontier)=&metadata.class_receipts else{return Ok(());};
 let parent_receipt=match current_receipt(parent,image,metadata)?{Some(receipt)=>Some(receipt),None=>{record_receipt(parent,image,metadata,true)?;current_receipt(parent,image,metadata)?}};
 let Some(parent_receipt)=parent_receipt else{return Ok(());};let row=image.class(class as usize).map_err(|error|error.to_string())?;
 if row.parent_class_id()!=parent||row.lists_and_procs.iter().any(|id|*id!=0xffff){return Ok(());}
 if (row.overrides==0xffff)!=(parent_receipt.row.overrides==0xffff){return Ok(());}
 let parent_source_current=parent_receipt.overrides_license.as_ref().is_some_and(|license|image.accepts_list_row(license));
 let shared_source=row.overrides!=0xffff&&parent_source_current&&image.list_rows_share_source(row.overrides,parent_receipt.row.overrides).map_err(|error|error.to_string())?==Some(true);
 let overrides_identity=if row.overrides==0xffff{Vec::new()}else if shared_source{
  // The actual borrowed producer certifies identical immutable list source.
  // No sharing flag escapes this observation; the child gets its own current
  // row license below, and the parent's semantic guards were checked above.
  parent_receipt.overrides_identity.clone()
 }else{
  let child_identity=header_list_identity(image,row.overrides)?;let parent_identity=&parent_receipt.overrides_identity;
  // Equal current immutable artifacts certify the producer copy. Different
  // representations retain the previous exact decoded-word compatibility path.
  if child_identity!=*parent_identity&&image.list_words(row.overrides).map_err(|error|error.to_string())?.as_slice()!=image.list_words(parent_receipt.row.overrides).map_err(|error|error.to_string())?.as_slice(){return Ok(());}
  child_identity
 };
 let Some(path)=image.string_value(row.path_string_id()).map_err(|error|error.to_string())?else{return Ok(());};let Some(ancestry_root)=LogicalClassInput::ancestry_step(&path,metadata.authored_texts.contains(&class),parent_receipt.ancestry_root)else{return Ok(());};
 let mut neutral=row.clone();let mut references=Vec::new();let mut incoming=IncomingWitness{image,resources:&metadata.resource_names,directories:metadata.variable_directories.as_deref(),frontier:metadata.class_receipts.as_deref(),guards:crate::declaration_queries::SemanticGuards{complete:true,..Default::default()},class,scopes:None,variables:HashMap::new(),bytes:0,rows:0};
 incoming.guards.inherited=Some(Arc::clone(&parent_receipt));let _=incoming.string(row.path_string_id());
 for site in Site::ALL{site.write(&mut neutral,0);let fact=if site==Site::Overrides{parent_receipt.override_fact.clone()}else{let Some(value)=site_value(&mut incoming,site,site.read(&row))?else{return Ok(());};let Some(fact)=LogicalClassInput::fact(site,&value)else{return Ok(());};fact};references.push(fact);}
 let Some(ancestry_proof)=frontier.lock().unwrap_or_else(|error|error.into_inner()).ancestry_node(image,(class,parent,row.path_string_id(),metadata.authored_texts.contains(&class)),Some(Arc::clone(&parent_receipt.ancestry_proof)))?else{return Ok(());};
 let Some(input)=LogicalClassInput::compose(&neutral,references,ancestry_root)else{return Ok(());};
 let overrides_license=if row.overrides==0xffff{None}else{image.list_row_license(row.overrides as usize)};
 let scalar_root=input.scalar_root;let class_license=image.class_row_license(class as usize);
 frontier.lock().unwrap_or_else(|error|error.into_inner()).retain(class,row,scalar_root,class_license,overrides_identity,overrides_license,parent_receipt.override_fact.clone(),ancestry_root,ancestry_proof,Some(input),incoming.guards);Ok(())
}
pub(super) fn begin_header(_item:&Item,class:u32,image:&impl dm_output::assembly::AssemblyImage,metadata:&crate::bootstrap::TypeMetadataState)->Result<Option<HeaderInput>,String> {
 begin_header_with_validation(class,image,metadata,None,false)
}
pub(super) fn begin_output_header(class:u32,image:&impl dm_output::assembly::AssemblyImage,metadata:&crate::bootstrap::TypeMetadataState)->Result<Option<HeaderInput>,String>{begin_header_with_validation(class,image,metadata,None,true)}
fn begin_header_with_validation<'a,I:dm_output::assembly::AssemblyImage>(class:u32,image:&'a I,metadata:&'a crate::bootstrap::TypeMetadataState,mut validation:Option<&mut crate::declaration_queries::RequestValidation<'a,I>>,selective:bool)->Result<Option<HeaderInput>,String>{
 use byond_dmb::dmb::{ClassReferenceSite as Site,ClassReferenceTable as Table};
 let _timing=timing(0);
 // Builtin changes propagate to descendants and are deliberately derived.
 if (class as usize)<metadata.first_generated_class||ACTIVE.with(|active|active.borrow().as_ref().is_none_or(|object|!object.closed_member_program)){return Ok(None);}
 let Some(key)=ACTIVE.with(|active|active.borrow().as_ref().filter(|object|!object.expected.is_empty()).map(|object|object.key.clone()))else{return Ok(None);};
 let selected=if selective{ACTIVE.with(|active|active.borrow().as_ref().and_then(|object|object.output.borrow().as_ref().and_then(|output|output.declaration_reads.as_ref().and_then(|reads|declaration_operations::consumed_sites(reads)))))}else{None};
 let partial=selected.is_some();
 let row=image.class(class as usize).map_err(|error|error.to_string())?;
 let current=current_source_receipt_with_validation(class,image,metadata,validation.as_deref_mut(),partial)?;
 if !partial{if let Some(receipt)=&current{if let Some(query)=&receipt.input{
  let mut protected_lists=Vec::new();for site in Site::ALL{let id=site.read(&row);if site.table()==Table::List&&site!=Site::Declarations&&id!=0xffff{protected_lists.push((site,id,ProtectedListWitness::capture(image,id)?));}}
  let base=dm_output::object_directory::AllocationCounts{strings:image.string_count() as u32,variables:image.variable_count() as u32,lists:image.list_count() as u32,procedures:image.proc_count() as u32,references:image.reference_count() as u32,instances:image.instance_count() as u32};
  return Ok(Some(HeaderInput{key,row,identity:query.identity(),query:query.clone(),partial:false,base,protected_lists}));
 }}}
 let mut neutral=row.clone();let mut reads=Vec::new();let mut protected_lists=Vec::new();
 let source=if partial{if current.is_some(){current.clone()}else if row.parent_class_id()!=0xffff{current_source_receipt_with_validation(row.parent_class_id(),image,metadata,validation.as_deref_mut(),true)?}else{None}}else if current.as_ref().is_some_and(|receipt|receipt.class_license.as_ref().is_some_and(|license|image.accepts_class_row(license))){current.clone()}else if row.parent_class_id()!=0xffff{current_receipt(row.parent_class_id(),image,metadata)?.filter(|receipt|receipt.class_license.as_ref().is_some_and(|license|image.accepts_class_row(license)))}else{None};
 let mut incoming=IncomingWitness {image,resources:&metadata.resource_names,directories:metadata.variable_directories.as_deref(),frontier:metadata.class_receipts.as_deref(),guards:crate::declaration_queries::SemanticGuards{complete:true,..Default::default()},class,scopes:None,variables:HashMap::new(),bytes:0,rows:0};
 for site in Site::ALL {let id=site.read(&row);site.write(&mut neutral,0);
 if site.table()==Table::List&&site!=Site::Declarations&&id!=0xffff {protected_lists.push((site,id,ProtectedListWitness::capture(image,id)?));}
 if selected.as_ref().is_some_and(|sites|!sites.contains(&site)){continue;}
 let value=if id==0xffff {Vec::new()}else {match site.table() {
  Table::String=>image.string_value(id).map_err(|error|error.to_string())?.ok_or("class header string missing")?.to_vec(),
  Table::Class=>{let parent=image.class(id as usize).map_err(|error|error.to_string())?;image.string_value(parent.path_string_id()).map_err(|error|error.to_string())?.ok_or("class header parent path missing")?.to_vec()},
  Table::List=>{let Some(value)=incoming.list(site,id)?else{let _:Option<()>=incoming_decline(7);return Ok(None);};value},
  Table::Resource=>{let Some(value)=incoming.resource(id)else{return Ok(None);};value},
  Table::Procedure=>{let Some(value)=incoming.procedure(id)else{return Ok(None);};value},
 }};
 reads.push((site,value));}
 let scalar_root=source.as_ref().filter(|receipt|{let mut old=receipt.row.clone();for site in Site::ALL{site.write(&mut old,0);}old==neutral}).map(|receipt|receipt.scalar_root).or_else(||crate::declaration_queries::LogicalClassInput::scalar_root(&row));let Some(scalar_root)=scalar_root else{return Ok(None);};
 let ancestry_root=if let Some(receipt)=&source{if current.as_ref().is_some_and(|old|Arc::ptr_eq(old,receipt)){Some(receipt.ancestry_root)}else{let path=image.string_value(row.path_string_id()).map_err(|error|error.to_string())?.ok_or("class ancestry path missing")?;crate::declaration_queries::LogicalClassInput::ancestry_step(&path,metadata.authored_texts.contains(&class),receipt.ancestry_root)}}else{
  let mut ancestry=Vec::new();let mut next=class;let mut seen=HashSet::new();while next!=0xffff {if !seen.insert(next){return Err("class header cyclic ancestry".into());}let ancestor=image.class(next as usize).map_err(|error|error.to_string())?;ancestry.push((image.string_value(ancestor.path_string_id()).map_err(|error|error.to_string())?.ok_or("class ancestry path missing")?.to_vec(),metadata.authored_texts.contains(&next)));next=ancestor.parent_class_id();}
  let mut root=crate::content_hash::compact(b"declaration-ancestry-empty-v2",&());for(path,authored)in ancestry.iter().rev(){root=root.and_then(|root|crate::declaration_queries::LogicalClassInput::ancestry_step(path,*authored,root));}root
 };let Some(ancestry_root)=ancestry_root else{return Ok(None);};
 let Some(query)=crate::declaration_queries::LogicalClassInput::observe_roots(scalar_root,&reads,ancestry_root,partial)else{return Ok(None);};
 let identity=crate::content_hash::text(query.root);
 let base=dm_output::object_directory::AllocationCounts {strings:image.string_count() as u32,variables:image.variable_count() as u32,lists:image.list_count() as u32,procedures:image.proc_count() as u32,references:image.reference_count() as u32,instances:image.instance_count() as u32};
 Ok(Some(HeaderInput {key,row,identity,query,partial,base,protected_lists}))
}
/// Preflight the exact named class sites before optional recipe callbacks.
/// Storage failures must not be converted to an unresolved semantic operand.
fn named_class_bindings(recipe:&dm_output::class_recipe::SymbolicClassRecipe,classes:&ClassPaths)->Result<HashMap<Vec<u8>,u32>,String>{
 use byond_dmb::dmb::ClassReferenceTable as Table;
 let mut values=HashMap::new();for(table,name)in recipe.named_sites(){if table!=Table::Class{continue;}let Ok(path)=std::str::from_utf8(name)else{continue;};if let Some(id)=classes.get(path)?{values.insert(name.to_vec(),id);}}Ok(values)
}
pub(super) fn replay_header(input:&HeaderInput,class:u32,image:&mut impl dm_output::assembly::AssemblyImage,strings:&mut crate::bootstrap::StringIndex,resources:&HashMap<String,u32>,classes:&ClassPaths)->Result<bool,String> {
 if input.partial{return Ok(false);}
 use byond_dmb::dmb::ClassReferenceTable as Table;
 let Some(recipe)=ACTIVE.with(|active|active.borrow().as_ref().and_then(|object|object.header.borrow().clone()))else{HEADER_MISSED.fetch_add(1,Ordering::Relaxed);return Ok(false);};
 let current=image.class(class as usize).map_err(|error|error.to_string())?;
 let named_classes=named_class_bindings(&recipe,classes)?;
 let resolve=|table:Table,name:&[u8]|match table {Table::String=>Some(0),Table::Class=>named_classes.get(name).copied(),Table::Resource=>std::str::from_utf8(name).ok().and_then(|name|resources.get(name).copied()),_=>None};
 if recipe.project(&input.key,&input.identity,&input.row,&current,&input.base,resolve).is_none(){HEADER_MISSED.fetch_add(1,Ordering::Relaxed);return Ok(false);}
 let mut named_strings=HashMap::new();for(table,name)in recipe.named_sites(){if table==Table::String{named_strings.insert(name,strings.intern_bytes(image,name)?);}}
 let Some(row)=recipe.project(&input.key,&input.identity,&input.row,&current,&input.base,|table,name|match table {Table::String=>named_strings.get(name).copied(),Table::Class=>named_classes.get(name).copied(),Table::Resource=>std::str::from_utf8(name).ok().and_then(|name|resources.get(name).copied()),_=>None})else{return Err("preflighted class recipe rejected".into());};
 image.replace_class(class as usize,row).map_err(|error|error.to_string())?;HEADER_REUSED.fetch_add(1,Ordering::Relaxed);Ok(true)
}
pub(super) fn record_header(input:&HeaderInput,class:u32,member_row:&byond_dmb::dmb::Class,image:&impl dm_output::assembly::AssemblyImage,resources:&HashMap<String,u32>)->Result<(),String> {
 if input.partial{return Ok(());}
 use byond_dmb::dmb::{ClassReferenceSite as Site,ClassReferenceTable as Table};use dm_output::{class_recipe::{ClassOperand,SymbolicClassRecipe},object_directory::{OwnedReference,OwnedTable}};
 let closed=ACTIVE.with(|active|->Result<bool,String>{let active=active.borrow();let Some(object)=active.as_ref()else{return Ok(false);};if object.encoded.borrow().is_empty()&&object.plans.borrow().values().all(|plan|declaration_operations::closed_owner_plan(plan,resources))&&(object.closed_prefetch.as_ref().is_some_and(|proof|proof.accepts(&object.members,&object.expected,resources))||declaration_operations::closed_owner_metadata(&object.key,&object.expected,resources)){return Ok(true);}for key in &object.expected{if !object.plan(key)?.is_some_and(|plan|declaration_operations::closed_owner_plan(&plan,resources)){return Ok(false);}}Ok(true)})?;if !closed{return Ok(());}
 let row=image.class(class as usize).map_err(|error|error.to_string())?;let mut operands=Vec::new();
 for site in Site::ALL {let id=site.read(&row);let operand=if id==site.read(member_row){ClassOperand::Current(site)}else if id==0xffff {ClassOperand::Absent}else if id==site.read(&input.row){ClassOperand::Incoming(site)}else {match site.table() {
  Table::String=>ClassOperand::Named {table:Table::String,name:image.string_value(id).map_err(|error|error.to_string())?.ok_or("class recipe string missing")?.to_vec()},
  Table::Class=>{let target=image.class(id as usize).map_err(|error|error.to_string())?;ClassOperand::Named {table:Table::Class,name:image.string_value(target.path_string_id()).map_err(|error|error.to_string())?.ok_or("class recipe path missing")?.to_vec()}},
  Table::Resource=>{let Some(name)=resources.iter().filter(|(_,value)|**value==id).map(|(name,_)|name).min()else{return Ok(());};ClassOperand::Named {table:Table::Resource,name:name.as_bytes().to_vec()}},
  Table::List if id>=input.base.lists&&(id as usize)<image.list_count()=>{let Some(mut ordinal)=id.checked_sub(input.base.lists)else{return Ok(());};if input.base.lists<=0xffff&&id>0xffff {let Some(value)=ordinal.checked_sub(1)else{return Ok(());};ordinal=value;}ClassOperand::Owned(OwnedReference {table:OwnedTable::List,ordinal})},
  _=>return Ok(()),
 }};operands.push(operand);}
 let recipe=SymbolicClassRecipe::capture(&input.key,&input.identity,row,operands).map_err(|error|error.to_string())?;
 ACTIVE.with(|active|{if let Some(object)=active.borrow().as_ref(){*object.header.borrow_mut()=Some(Arc::new(recipe));object.header_dirty.set(true);}});HEADER_RECORDED.fetch_add(1,Ordering::Relaxed);Ok(())
}

pub(super) fn replay_members(item:&Item,plan:&super::default_plans::OwnerDeclarationPlan,class:u32,image:&mut impl dm_output::assembly::AssemblyImage,strings:&mut crate::bootstrap::StringIndex,resources:&std::collections::HashMap<String,u32>,metadata:&mut crate::bootstrap::TypeMetadataState,pending:&mut Vec<crate::bootstrap::PendingDynamic>)->Result<bool,String> {
 let is_member=|child:&Item|matches!(child.kind,dm_syntax::ItemKind::Var|dm_syntax::ItemKind::Unknown|dm_syntax::ItemKind::Statement)&&!child.header.trim().starts_with("parent_type");
 let is_const=|child:&Item|child.kind==dm_syntax::ItemKind::Var&&child.header.split('=').next().is_some_and(|header|header.split('/').any(|part|part.trim()=="const"));
 let mut source_error=None;
 let program=ACTIVE.with(|active| {
  let active=active.borrow();let active=active.as_ref()?;
  let mut output=Vec::new();
  // Resolve the complete closed owner program before applying any writes.
  let mut append=|index:usize|->Option<()> {let child=item.children.get(index)?;if !is_member(child){return Some(());}let key=active.expected.get(*active.keys_by_child.get(index)?.as_ref()?)?;let operation=match active.plan(key){Ok(value)=>value?,Err(error)=>{source_error=Some(error);return None;}};if !declaration_operations::closed_owner_plan_at(&operation,image,class,resources){return None;}output.push((key.clone(),operation.clone()));Some(())};
  let members:Vec<_>=super::default_plans::declaration_members(item).collect();
  let mut constants=HashSet::new();for ordinal in &plan.const_member_ordinals {let(index,child)=*members.get(*ordinal)?;if !constants.insert(index)||!is_const(child){return None;}append(index)?;}
  if item.children.iter().enumerate().any(|(index,child)|is_const(child)&&!constants.contains(&index)) {return None;}
  for (index,child) in item.children.iter().enumerate() {if is_const(child){continue;}append(index)?;}
  Some(output)
 });
 if let Some(error)=source_error{return Err(error);}
 let Some(program)=program else {DERIVED.fetch_add(1,Ordering::Relaxed);return Ok(false);};
 declaration_operations::replay_closed_program(&program,class,image,strings,resources,metadata,pending)?;
 REUSED.fetch_add(1,Ordering::Relaxed);Ok(true)
}

pub(super) fn begin_output(input:&HeaderInput,class:u32,image:&impl dm_output::assembly::AssemblyImage,pending:&[crate::bootstrap::PendingDynamic])->Result<Option<OutputCapture>,String>{
 let initial_checkpoint=match image.wire_builder(){Some(builder)=>builder.initial_append_checkpoint(class).map_err(|error|error.to_string())?,None=>None};
 Ok((|| {
 if input.partial{return None;}
 // Nonempty inherited proc/verb/initializer/override lists may be carried
 // through as Incoming class operands. Their exact typed identities are checked
 // after normal derivation; mutations to these families remain unsupported.
 if input.protected_lists.len()>byond_dmb::dmb::ClassReferenceSite::ALL.len(){OUTPUT_UNSUPPORTED.fetch_add(1,Ordering::Relaxed);return None;}
 let mut prefix_lists=Vec::new();let defining=input.row.lists_and_procs[4];if defining!=0xffff{let path=String::from_utf8(image.string_value(input.row.path_string_id()).ok()??.to_vec()).ok()?;prefix_lists.push((defining,format!("owner:{path}")));}let footer=*image.variable_footer();if footer!=0xffff{if prefix_lists.iter().any(|(id,_)|*id==footer){OUTPUT_UNSUPPORTED.fetch_add(1,Ordering::Relaxed);return None;}prefix_lists.push((footer,"footer".into()));}
 let initial_id=input.row.lists_and_procs[3];let initial_values=if initial_id==0xffff {Some((initial_id,0,crate::content_hash::named(b"owner-initial-prefix-v1",&[] as &[u32])?))}else if let Some(checkpoint)=&initial_checkpoint{let path=String::from_utf8(image.string_value(input.row.path_string_id()).ok()??.to_vec()).ok()?;if prefix_lists.iter().any(|(id,_)|*id==initial_id){return None;}prefix_lists.push((initial_id,format!("initial-values:{path}")));Some((initial_id,checkpoint.word_count(),[0;32]))}else{let words=image.list_words(initial_id).ok()?;if words.len()>65536{return None;}let digest=crate::content_hash::named(b"owner-initial-prefix-v1",words.as_slice())?;let length=words.len();proof_bytes(3,length.saturating_mul(4));drop(words);let path=String::from_utf8(image.string_value(input.row.path_string_id()).ok()??.to_vec()).ok()?;if prefix_lists.iter().any(|(id,_)|*id==initial_id){return None;}prefix_lists.push((initial_id,format!("initial-values:{path}")));Some((initial_id,length,digest))};
 Some(OutputCapture{cursor:image.physical_range_cursor()?,dynamic_start:pending.len(),prefix_lists,initial_values,initial_checkpoint})
 })())
}
fn authorize_output(input:&HeaderInput,class:u32,image:&impl dm_output::assembly::AssemblyImage)->Result<(Arc<OwnerOutput>,HashMap<String,u32>),usize>{
 let Some(output)=ACTIVE.with(|active|active.borrow().as_ref().and_then(|object|object.output.borrow().clone()))else{return Err(0);};
 let consumed=output.declaration_reads.as_ref().and_then(|reads|declaration_operations::consumed_input(reads,&input.query));if input.partial&&consumed.is_none(){return Err(1);}let observed_input=consumed.unwrap_or_else(||input.query.identity());
 if output.input!=observed_input{return Err(1);}
 if let Some(reads)=&output.declaration_reads{if reads.len()>4096||reads.iter().any(|read|!read.validate(image,class).unwrap_or(false)){return Err(1);}}
 if !output.recipe.valid(){return Err(2);}
 if output.dynamic.iter().any(|assignment|assignment.owner.is_some()&&assignment.owner!=Some(output.class)){return Err(3);}
 let mut variable_resolutions=HashMap::new();for binding in &output.variable_bindings{let Some(id)=declaration_operations::resolve_owner_variable(binding,image,class)else{return Err(8);};variable_resolutions.insert(binding.key.clone(),id);}
 Ok((output,variable_resolutions))
}
pub(super) fn replay_output(input:&HeaderInput,class:u32,image:&mut impl dm_output::assembly::AssemblyImage,strings:&mut crate::bootstrap::StringIndex,resources:&HashMap<String,u32>,classes:&ClassPaths,pending:&mut Vec<crate::bootstrap::PendingDynamic>,metadata:&mut crate::bootstrap::TypeMetadataState)->Result<bool,String>{
 use byond_dmb::dmb::ClassReferenceTable as Table;
 let _replay_timing=timing(2);
 OUTPUT_MISSED.fetch_add(1,Ordering::Relaxed);
 let reject=|reason|{rejected(reason);Ok(false)};
 let (output,variable_resolutions)=match authorize_output(input,class,image){Ok(authorized)=>authorized,Err(reason)=>return reject(reason)};
 let Some(cursor)=image.physical_range_cursor()else{return reject(4);};
 let named_classes=named_class_bindings(&output.recipe,classes)?;
 let current_resources=|table:Table,name:&[u8]|match table{Table::Class=>named_classes.get(name).copied(),Table::Resource=>std::str::from_utf8(name).ok().and_then(|name|resources.get(name).copied()),_=>None};
 let projected;let mut prepared_append=None;let mut strings_preflighted=false;
 let mut strings_current=true;for(bytes,id)in &output.strings{strings_current &= strings.0.get(bytes)?==Some(*id);}
 let physical=if cursor==output.physical.start()&&output.class==class&&output.resources.iter().all(|(name,id)|resources.get(name)==Some(id))&&output.variable_bindings.iter().all(|binding|variable_resolutions.get(&binding.key)==Some(&binding.old))&&strings_current&&strings.range_strings_match(&output.physical)?{
  if let Some(builder)=image.wire_builder_mut(){prepared_append=match builder.prepare_range_append(&output.physical){Ok(prepared)=>Some(prepared),Err(error)=>{if dm_output::source_error::is_required_source_error(&error){return Err(error.to_string());}if timing_enabled()&&PHYSICAL_PREFLIGHT_DIAGNOSTICS.fetch_add(1,Ordering::Relaxed)<16{eprintln!("DM_BUILD_TRACE owner physical preflight rejected: phase=prepare class={class} error={error}");}return reject(12)}};}
  strings_preflighted=true;
  &output.physical
 }else{
  let Some(relocation)=output.relocation.as_ref()else{return reject(5);};
  let string_timing=timing(3);let mut current_literals=HashMap::new();for read in &output.string_reads{current_literals.insert(read.bytes.as_ref(),strings.0.get(read.bytes.as_ref())?);}
  let plan=match super::range_recipe::plan_strings_with_lookup(&output.string_reads,cursor.strings,|bytes|Ok(current_literals.get(bytes).copied().flatten())){Ok(plan)=>plan,Err(_)=>return reject(6)};
  // External strings can disappear after an earlier structural edit. Admit
  // them only through the same complete read/assignment witness that supplies
  // new strings to the generic range projector, before mutating either image.
  if output.strings.iter().any(|(bytes,old)|plan.assignments.get(old).is_none_or(|current|
   plan.by_bytes.get(bytes.as_slice())!=Some(current))){return reject(7);}
  let assignments=plan.assignments;let additions=plan.additions;drop(string_timing);
  let footer=*image.variable_footer();let mut prefix_resolutions=HashMap::new();for site in &relocation.sites{if let dm_output::range_relocation::RangeOperand::External{table:dm_output::range_relocation::TableKind::List,key}=&site.operand{if let Some(path)=key.strip_prefix("initial-values:"){let Some(owner)=classes.get(path)?else{return reject(8);};let row=image.class(owner as usize).map_err(|error|error.to_string())?;prefix_resolutions.insert(key.clone(),row.lists_and_procs[3]);}else if let Some(path)=key.strip_prefix("owner:"){let Some(owner)=classes.get(path)?else{return reject(8);};let row=image.class(owner as usize).map_err(|error|error.to_string())?;prefix_resolutions.insert(key.clone(),row.lists_and_procs[4]);}}}
  let Some(builder)=image.wire_builder_mut()else{return reject(9);};
  let projection_timing=timing(4);projected=match relocation.project_prepared(&output.physical,builder,additions,|operand|{
   use dm_output::range_relocation::{RangeOperand,TableKind};
   match operand{RangeOperand::String{key}=>key.parse::<u32>().ok().and_then(|old|assignments.get(&old).copied()),RangeOperand::External{table:TableKind::Resource,key}=>resources.get(key).copied(),RangeOperand::External{table:TableKind::Variable,key}=>variable_resolutions.get(key).copied(),RangeOperand::External{table:TableKind::List,key} if key=="footer"=>Some(footer),RangeOperand::External{table:TableKind::List,key}=>prefix_resolutions.get(key).copied(),RangeOperand::External{table:TableKind::Class,key}=>classes.get(key).map_err(std::io::Error::other)?,_=>None}.ok_or_else(||std::io::Error::new(std::io::ErrorKind::InvalidData,"owner relocation operand unavailable"))
  }){Ok((projected,prepared))=>{prepared_append=Some(prepared);projected.into_range()},Err(_)=>return reject(10)};
  drop(projection_timing);&projected
 };
 // Replay membership itself is a preflight: a duplicate or conflicting
 // addition must reject the optional recipe before any declaration writes.
 let preflight_timing=timing(5);if !strings_preflighted&&!strings.range_strings_match(physical)?{return reject(11);}
 if prepared_append.is_none(){if let Some(builder)=image.wire_builder_mut(){if let Err(error)=builder.preflight_range(physical){if dm_output::source_error::is_required_source_error(&error){return Err(error.to_string());}if timing_enabled()&&PHYSICAL_PREFLIGHT_DIAGNOSTICS.fetch_add(1,Ordering::Relaxed)<16{eprintln!("DM_BUILD_TRACE owner physical preflight rejected: phase=preflight class={class} error={error}");}return reject(12);}}}
 drop(preflight_timing);let class_timing=timing(6);
 let mut named_strings=HashMap::new();for(table,name)in output.recipe.named_sites(){if table==Table::String{named_strings.insert(name,strings.0.get(name)?.or_else(||physical.strings().iter().position(|row|row.data==name).map(|offset|(physical.start().strings+offset) as u32)));}}
 let resolve=|table:Table,name:&[u8]|match table{Table::String=>named_strings.get(name).copied().flatten(),_=>current_resources(table,name)};
 let Some(row)=output.recipe.project(&input.key,&output.input,&input.row,&input.row,&input.base,resolve)else{return reject(13);};drop(class_timing);
 let named_fields=output.named_fields.as_ref().filter(|names|output.binding_receipt.as_ref().is_some_and(|receipt|names.matches_fields(receipt.fields))&&output.relocation.as_ref().is_some_and(|relocation|names.source==relocation.payload_digest)).and_then(|names|names.materialize(physical.start(),physical.end(),&row));
 let mut static_outputs=Vec::new();for (name,ordinal,dynamic) in &output.statics{let Some(id)=(dm_output::object_directory::OwnedReference{table:dm_output::object_directory::OwnedTable::Variable,ordinal:*ordinal}).resolve(&input.base).filter(|id|(*id as usize)>=physical.start().variables&&(*id as usize)<physical.end().variables)else{return reject(14);};static_outputs.push((name.clone(),id,*dynamic));}
 let replacement=match dm_output::class_effects::PreparedClassReplacement::prepare(image,physical,class,row){Ok(replacement)=>replacement,Err(_)=>return reject(13)};
 let append_timing=timing(7);
 if let Some(prepared)=prepared_append {
  // The projector/entry preparation already authenticated typed/list source
  // segments. Consumption rechecks exact cursor/store/prefix witnesses once.
  image.wire_builder_mut().ok_or("prepared owner append lost wire builder")?.append_prepared_once(prepared).map_err(|error|error.to_string())?;
 }else if !image.append_physical_range(physical).map_err(|error|error.to_string())?{return reject(15);}
 strings.replay_range_strings(physical)?;replacement.apply(image).map_err(|error|error.to_string())?;drop(append_timing);
 for assignment in &output.dynamic {let mut assignment=assignment.clone();if assignment.owner==Some(output.class){assignment.owner=Some(class);}pending.push(assignment);}
 for (name,id,dynamic) in static_outputs{metadata.static_ids.insert(name.clone(),id)?;if dynamic{metadata.dynamic_static_scopes.insert(name,class)?;}}
 if let (Some(frontier),Some(receipt))=(&metadata.binding_receipts,&output.binding_receipt){let mut frontier=frontier.lock().unwrap_or_else(|e|e.into_inner());if let Some(names)=named_fields{frontier.accepted_names(image,class,Arc::clone(receipt),names)?;}else{frontier.accepted(image,class,Arc::clone(receipt))?;}}
 OUTPUT_MISSED.fetch_sub(1,Ordering::Relaxed);OUTPUT_REUSED.fetch_add(1,Ordering::Relaxed);Ok(true)
}
static COMPOSED_ATTEMPTS:AtomicUsize=AtomicUsize::new(0);static COMPOSED_HITS:AtomicUsize=AtomicUsize::new(0);static COMPOSED_OWNERS:AtomicUsize=AtomicUsize::new(0);
pub(super) fn composition_stats()->(usize,usize,usize){(COMPOSED_ATTEMPTS.load(Ordering::Relaxed),COMPOSED_HITS.load(Ordering::Relaxed),COMPOSED_OWNERS.load(Ordering::Relaxed))}
const COMPOSED_REASONS:[&str;18]=["class_binding","header_input","current_semantic","owner_effects","relocation_absent","cursor_overflow","string_plan","string_assignment","scratch_budget","builder","projection","class_recipe","static_attachment","join","joined_strings","append_prepare","retained_budget","short_prefix"];
static COMPOSED_REJECTS:[AtomicUsize;18]=[const{AtomicUsize::new(0)};18];
fn composition_reject(reason:usize){COMPOSED_REJECTS[reason].fetch_add(1,Ordering::Relaxed);}
pub(super) fn composition_rejections()->[usize;18]{std::array::from_fn(|index|COMPOSED_REJECTS[index].load(Ordering::Relaxed))}
pub(super) fn composition_report(before:[usize;18])->String{let now=composition_rejections();COMPOSED_REASONS.iter().enumerate().filter_map(|(index,name)|{let count=now[index].saturating_sub(before[index]);(count>0).then(||format!("{name}={count}"))}).collect::<Vec<_>>().join(" ")}
/// Current independent headers and operation roots authorize every child.
/// Only the allocation-only physical family may be projected ahead of the
/// live image: footer/owner-prefix writes keep sequential replay authority.
pub(super) fn replay_independent_group(items:&[&Item],plans:&[Arc<super::default_plans::OwnerDeclarationPlan>],image:&mut impl dm_output::assembly::AssemblyImage,strings:&mut crate::bootstrap::StringIndex,resources:&HashMap<String,u32>,classes:&ClassPaths,pending:&mut Vec<crate::bootstrap::PendingDynamic>,metadata:&mut crate::bootstrap::TypeMetadataState,context:Option<Arc<declaration_operations::OwnerArtifactContext>>)->Result<usize,String>{
 use byond_dmb::dmb::ClassReferenceTable as Table;
 use dm_output::{range_relocation::{RangeOperand,TableKind},wire_image::{PhysicalRange,VirtualRangeView}};
 prepare_owner_admission(image)?;
 if items.len()<2||items.len()>64||items.len()!=plans.len(){return Ok(0);}COMPOSED_ATTEMPTS.fetch_add(1,Ordering::Relaxed);
 // Mint current header facts during one immutable admission borrow. Inherited
 // parent DAGs share validation here; the memo is dropped before mutable output
 // preparation. Keep only compact headers, never a group of source templates.
 let mut headers=Vec::with_capacity(items.len());let mut header_charge=0usize;
 {
  let mut validation=metadata.class_receipts.as_ref().map(|frontier|{let frontier=frontier.lock().unwrap_or_else(|error|error.into_inner());crate::declaration_queries::RequestValidation::new(&*image,&metadata.resource_names,&metadata.authored_texts,&frontier)});
  for(item,plan)in items.iter().zip(plans){
   let Ok(Some(class))=classes.get(item.header.trim())else{composition_reject(0);break;};
   let _scope=activate(item,plan,context.clone())?;
   // Optional lookahead failures return to the normal source-ordered path,
   // which performs required reads and propagates their errors at that owner.
   let Ok(Some(input))=begin_header_with_validation(class,&*image,metadata,validation.as_mut(),true)else{composition_reject(1);break;};
   let Ok((output,_))=authorize_output(&input,class,&*image)else{composition_reject(2);break;};
   if !output.physical.supports_virtual_declarations(){composition_reject(3);break;}if output.relocation.is_none(){composition_reject(4);break;}
   let bytes=std::mem::size_of::<HeaderInput>()+input.key.capacity()+input.identity.capacity()+input.query.references.capacity()*std::mem::size_of::<crate::declaration_queries::ClassFact>()+input.protected_lists.capacity()*std::mem::size_of::<(byond_dmb::dmb::ClassReferenceSite,u32,ProtectedListWitness)>()+input.protected_lists.iter().map(|(_,_,witness)|witness.retained_extra()).sum::<usize>();
   if header_charge.saturating_add(bytes)>8*1024*1024{composition_reject(8);break;}header_charge+=bytes;headers.push((class,input));_scope.finish()?;
  }
 }
 if headers.len()<2{composition_reject(17);return Ok(0);}
 let Some(builder)=image.wire_builder_mut()else{composition_reject(9);return Ok(0);};
 let mut view=match VirtualRangeView::new(builder){Ok(view)=>view,Err(_)=>{composition_reject(15);return Ok(0)}};
 let mut ranges=Vec::with_capacity(items.len());let mut rows=Vec::with_capacity(items.len());let mut outputs=Vec::with_capacity(items.len());
 let mut overlay=HashMap::<Arc<[u8]>,u32>::new();let mut static_outputs=Vec::new();let mut charge=header_charge;
 'owners: for ((item,plan),(class,mut input)) in items.iter().zip(plans).zip(headers) {
  let cursor=view.cursor();
  let _scope=activate(item,plan,context.clone())?;
  let Ok((output,variables))=authorize_output(&input,class,image)else{composition_reject(2);break 'owners;};
  if !output.physical.supports_virtual_declarations(){composition_reject(3);break 'owners;}let Some(relocation)=&output.relocation else{composition_reject(4);break 'owners;};
  // Virtual allocations are dense and ordered; semantic input facts still
  // come exclusively from the current preprepared inheritance frontier.
  input.base=dm_output::object_directory::AllocationCounts{strings:match u32::try_from(cursor.strings){Ok(id)=>id,Err(_)=>{composition_reject(5);break 'owners}},variables:match u32::try_from(cursor.variables){Ok(id)=>id,Err(_)=>{composition_reject(5);break 'owners}},lists:match u32::try_from(cursor.lists){Ok(id)=>id,Err(_)=>{composition_reject(5);break 'owners}},procedures:match u32::try_from(cursor.procs){Ok(id)=>id,Err(_)=>{composition_reject(5);break 'owners}},references:match u32::try_from(cursor.references){Ok(id)=>id,Err(_)=>{composition_reject(5);break 'owners}},instances:match u32::try_from(cursor.instances){Ok(id)=>id,Err(_)=>{composition_reject(5);break 'owners}}};
  let mut current_literals=HashMap::new();for read in &output.string_reads{current_literals.insert(read.bytes.as_ref(),strings.0.get(read.bytes.as_ref())?.or_else(||overlay.get(read.bytes.as_ref()).copied()));}
  let plan=match super::range_recipe::plan_strings_with_lookup(&output.string_reads,cursor.strings,|bytes|Ok(current_literals.get(bytes).copied().flatten())){Ok(plan)=>plan,Err(_)=>{composition_reject(6);break 'owners}};
  if output.strings.iter().any(|(bytes,old)|plan.assignments.get(old).is_none_or(|current|plan.by_bytes.get(bytes.as_slice())!=Some(current))){composition_reject(7);break 'owners;}
  for(bytes,id)in &plan.by_bytes{if !strings.0.contains_key(bytes.as_ref())?&&!overlay.contains_key(bytes.as_ref()){charge=charge.saturating_add(bytes.len()+96);overlay.insert(Arc::clone(bytes),*id);}}
  if charge>8*1024*1024{composition_reject(8);break 'owners;}
  let assignments=plan.assignments;let Some(builder)=image.wire_builder_mut()else{composition_reject(9);break 'owners;};
  let projected=match relocation.project_with_view(&output.physical,builder,&view,plan.additions,|operand|{
   match operand{RangeOperand::String{key}=>key.parse::<u32>().ok().and_then(|old|assignments.get(&old).copied()),RangeOperand::External{table:TableKind::Variable,key}=>variables.get(key).copied(),RangeOperand::External{table:TableKind::Resource,key}=>resources.get(key).copied(),RangeOperand::External{table:TableKind::Class,key}=>classes.get(key).map_err(std::io::Error::other)?,RangeOperand::External{table:TableKind::List,key} if key=="footer"=>Some(view.footer_id()),_=>None}.ok_or_else(||std::io::Error::new(std::io::ErrorKind::InvalidData,"virtual owner operand unavailable"))
  }){Ok(projected)=>projected.into_range(),Err(_)=>{composition_reject(10);break 'owners}};
  charge=charge.saturating_add(projected.own_resident_bytes());
  if charge>8*1024*1024{composition_reject(8);break 'owners;}
  let mut named_strings=HashMap::new();for(table,name)in output.recipe.named_sites(){if table==Table::String{named_strings.insert(name,strings.0.get(name)?.or_else(||overlay.get(name).copied()));}}
  let named_classes=named_class_bindings(&output.recipe,classes)?;
  let resolve=|table:Table,name:&[u8]|match table{Table::String=>named_strings.get(name).copied().flatten(),Table::Class=>named_classes.get(name).copied(),Table::Resource=>std::str::from_utf8(name).ok().and_then(|name|resources.get(name).copied()),_=>None};
  let Some(row)=output.recipe.project(&input.key,&output.input,&input.row,&input.row,&input.base,resolve)else{composition_reject(11);break 'owners;};
  let named_fields=output.named_fields.as_ref().filter(|names|output.binding_receipt.as_ref().is_some_and(|receipt|names.matches_fields(receipt.fields))&&output.relocation.as_ref().is_some_and(|relocation|names.source==relocation.payload_digest)).and_then(|names|names.materialize(projected.start(),projected.end(),&row));if let Some(names)=&named_fields{charge=charge.saturating_add(names.charge());}
  let mut child_statics=Vec::new();for(name,ordinal,dynamic)in &output.statics{let Some(id)=(dm_output::object_directory::OwnedReference{table:dm_output::object_directory::OwnedTable::Variable,ordinal:*ordinal}).resolve(&input.base).filter(|id|(*id as usize)>=projected.start().variables&&(*id as usize)<projected.end().variables)else{composition_reject(12);break 'owners;};charge=charge.saturating_add(name.len()+64);child_statics.push((name.clone(),id,*dynamic,class));}
  if charge>8*1024*1024{composition_reject(8);break 'owners;}let mut dynamics=Vec::with_capacity(output.dynamic.len());charge=charge.saturating_add(output.dynamic.len()*std::mem::size_of::<crate::bootstrap::PendingDynamic>());
  for assignment in &output.dynamic{charge=charge.saturating_add(assignment.name.len()+assignment.expression.len());if charge>8*1024*1024{composition_reject(8);break 'owners;}let mut assignment=assignment.clone();if assignment.owner==Some(output.class){assignment.owner=Some(class);}dynamics.push(assignment);}
  if view.advance(&projected).is_err(){composition_reject(10);break 'owners;}
  static_outputs.extend(child_statics);ranges.push(projected);rows.push((class,row));outputs.push((class,dynamics,output.binding_receipt.clone(),named_fields));_scope.finish()?;
 }
 let admitted=outputs.len();if admitted<2{composition_reject(17);return Ok(0);}
 let joined=match PhysicalRange::compose_ordered_effects(ranges){Ok(joined)=>joined,Err(_)=>{composition_reject(13);return Ok(0)}};
 if !strings.range_strings_match(&joined)?{composition_reject(14);return Ok(0);}
 let Some(builder)=image.wire_builder_mut()else{return Ok(0);};
 let prepared=match dm_output::class_effects::PreparedClassGroup::prepare(builder,joined,rows){Ok(prepared)=>prepared,Err(_)=>{composition_reject(15);return Ok(0)}};
 let mut ledger=dm_output::retained_memory::RetainedMemoryLedger::new();builder.charge_backing_retained(&mut ledger);let baseline=ledger.bytes();prepared.charge_retained(&mut ledger);if ledger.bytes().saturating_sub(baseline).saturating_add(charge)>16*1024*1024{composition_reject(16);return Ok(0);}
 // Every fallible optional gate above precedes the first logical write.
 let joined=prepared.apply(builder).map_err(|error|error.to_string())?;strings.replay_range_strings(&joined)?;
 for(class,dynamics,receipt,names)in outputs{pending.extend(dynamics);metadata.group_preapplied.insert(class);if let (Some(frontier),Some(receipt))=(&metadata.binding_receipts,receipt){let mut frontier=frontier.lock().unwrap_or_else(|e|e.into_inner());if let Some(names)=names{frontier.accepted_names(image,class,receipt,names)?;}else{frontier.accepted(image,class,receipt)?;}}}
 for(name,id,dynamic,class)in static_outputs{metadata.static_ids.insert(name.clone(),id)?;if dynamic{metadata.dynamic_static_scopes.insert(name,class)?;}}
 COMPOSED_HITS.fetch_add(1,Ordering::Relaxed);COMPOSED_OWNERS.fetch_add(admitted,Ordering::Relaxed);OUTPUT_REUSED.fetch_add(admitted,Ordering::Relaxed);Ok(admitted)
}

fn capture_relocations(input:&HeaderInput,cursor:dm_output::wire_image::PhysicalRangeCursor,final_row:&byond_dmb::dmb::Class,image:&impl dm_output::assembly::AssemblyImage,resources:&HashMap<String,u32>)->Result<Option<(Vec<dm_output::range_relocation::RangeSite>,Vec<super::range_recipe::StringRead>)>,String>{
 use dm_output::{range_relocation::{RangeSite,RangeTarget,RangeOperand,VariableReferenceSite,ListSiteEncoding,TableKind},object_directory::{OwnedReference,OwnedTable}};
 // Closed owner member programs allocate variables and declaration pairs only.
 // Other typed families need their authoritative producer before admission.
 let Some(end)=image.physical_range_cursor()else{return Ok(None);};
 if end.procs!=cursor.procs||end.references!=cursor.references||end.instances!=cursor.instances||end.variables.saturating_sub(cursor.variables)>65536||end.strings.saturating_sub(cursor.strings)>65536{return Ok(None);}
 let mut sites=Vec::new();let mut reads=std::collections::BTreeMap::<u32,Arc<[u8]>>::new();
 for id in cursor.strings..end.strings {let id=u32::try_from(id).map_err(|_|"owner string overflow")?;if !crate::native_reserved_string_id(id){reads.insert(id,Arc::from(image.string_value(id).map_err(|error|error.to_string())?.ok_or("owner string missing")?.as_ref()));}}
 for start in (cursor.variables..end.variables).step_by(1024){for (offset,row) in image.variable_range(start,(start+1024).min(end.variables)).map_err(|error|error.to_string())?.into_iter().enumerate(){
  if sites.len()>262140||reads.len()>65536{return Ok(None);}
  let ordinal=u32::try_from(start+offset-cursor.variables).map_err(|_|"owner variable overflow")?;
  let mut string_site=|field,id:u32|->Result<(),String>{let bytes=image.string_value(id).map_err(|error|error.to_string())?.ok_or("owner variable string missing")?;reads.insert(id,Arc::from(bytes.as_ref()));sites.push(RangeSite{target:RangeTarget::Variable{ordinal,field},expected:id,operand:RangeOperand::String{key:id.to_string()}});Ok(())};
  string_site(VariableReferenceSite::Name,row.name)?;
  if row.kind==6 {string_site(VariableReferenceSite::Value{tag:6},row.value)?;}
  else if row.kind==12 {let Some(path)=resources.iter().filter(|(_,id)|**id==row.value).map(|(path,_)|path).min()else{return Ok(None);};sites.push(RangeSite{target:RangeTarget::Variable{ordinal,field:VariableReferenceSite::Value{tag:12}},expected:row.value,operand:RangeOperand::External{table:TableKind::Resource,key:path.clone()}});}
  else if !matches!(row.kind,0|42|62){return Ok(None);}
 }}
 let defining=final_row.lists_and_procs[4];let initial=final_row.lists_and_procs[3];
 if initial!=0xffff{let words=image.list_words(initial).map_err(|error|error.to_string())?;if words.len()>65536{return Ok(None);}let mut at=0;while at<words.len(){let (value,len)=byond_dmb::operands::Value::decode(words.get(at+1..).ok_or("owner initial value missing")?).map_err(|error|format!("{error:?}"))?;if value.tag()==6{reads.insert(value.id(),Arc::from(image.string_value(value.id()).map_err(|error|error.to_string())?.ok_or("owner initial string missing")?.as_ref()));}at+=1+len;}}
 for id in cursor.lists..end.lists {if id==0xffff{continue;}if id==initial as usize {continue;}if id!=defining as usize&&id!=*image.variable_footer() as usize{return Ok(None);}
  let words=image.list_words(id as u32).map_err(|error|error.to_string())?;if words.len()%2!=0{return Ok(None);}
  for (offset,pair) in words.chunks_exact(2).enumerate(){if sites.len()>=262144{return Ok(None);}let variable=pair[0];if (variable as usize)<cursor.variables||(variable as usize)>=end.variables{return Ok(None);}
   sites.push(RangeSite{target:RangeTarget::List{ordinal:u32::try_from(id-cursor.lists).map_err(|_|"owner list overflow")?,offset:u32::try_from(offset*2).map_err(|_|"owner list offset overflow")?,encoding:ListSiteEncoding::Direct},expected:variable,operand:RangeOperand::Owned(OwnedReference{table:OwnedTable::Variable,ordinal:variable-cursor.variables as u32})});
  }
 }
 // Original appended string order is the canonical interning program. External
 // strings are only accepted when already present in the current namespace.
 let mut ordered=Vec::new();for id in cursor.strings..end.strings {if let Some(bytes)=reads.remove(&(id as u32)){ordered.push(super::range_recipe::StringRead{old:id as u32,bytes});}}
 ordered.extend(reads.into_iter().map(|(old,bytes)|super::range_recipe::StringRead{old,bytes}));
 let _=input;if ordered.len()>65536{return Ok(None);}Ok(Some((sites,ordered)))
}
pub(super) fn record_output(input:&HeaderInput,capture:OutputCapture,class:u32,image:&mut impl dm_output::assembly::AssemblyImage,resources:&HashMap<String,u32>,pending:&[crate::bootstrap::PendingDynamic],metadata:&crate::bootstrap::TypeMetadataState)->Result<(),String>{
 if input.partial{return Err("partial declaration input cannot capture output".into());}
 use byond_dmb::dmb::{ClassReferenceSite as Site,ClassReferenceTable as Table};use dm_output::{class_recipe::{ClassOperand,SymbolicClassRecipe},object_directory::{OwnedReference,OwnedTable}};
 let _timing=timing(12);
 let materialized=ACTIVE.with(|active|match active.borrow().as_ref(){Some(object)=>object.materialize(),None=>Ok(false)})?;
 let resource_reads=ACTIVE.with(|active|{
  let active=active.borrow();let Some(object)=active.as_ref()else{return Err(24);};
  if !materialized{return Err(24);}
  let plans=object.plans.borrow();declaration_operations::fragment_resources(&plans,resources).map_err(|failure|match failure{declaration_operations::FragmentResourceFailure::UnsupportedPlan=>25,declaration_operations::FragmentResourceFailure::MissingBinding=>26})
 });
 let resource_reads=match resource_reads {Ok(reads)=>reads,Err(reason)=>{rejected(16);rejected(reason);OUTPUT_UNSUPPORTED.fetch_add(1,Ordering::Relaxed);return Ok(());}};
 let mut resource_names=HashSet::new();if resource_reads.iter().any(|(_,id)|!resource_names.insert(*id)){rejected(17);OUTPUT_UNSUPPORTED.fetch_add(1,Ordering::Relaxed);return Ok(());}
 let member_resources:HashMap<String,u32>=resource_reads.iter().cloned().collect();
 let final_row=image.class(class as usize).map_err(|error|error.to_string())?;
 let Some(mut variable_bindings)=ACTIVE.with(|active|active.borrow().as_ref().and_then(|object|declaration_operations::fragment_variable_bindings(&object.plans.borrow(),image,class)))else{rejected(21);OUTPUT_UNSUPPORTED.fetch_add(1,Ordering::Relaxed);return Ok(());};
 variable_bindings.retain(|binding|(binding.old as usize)<capture.cursor.variables);
 let initial_append=match capture.initial_values {Some((old,start,digest))=>{let current=final_row.lists_and_procs[3];let prefix=if old==0xffff{current!=0xffff&&start==0}else if let Some(checkpoint)=&capture.initial_checkpoint{match image.wire_builder(){Some(builder)=>builder.accepts_initial_append(checkpoint).map_err(|error|error.to_string())?,None=>false}}else{current==old&&image.list_range(current,0,start).ok().and_then(|words|crate::content_hash::named(b"owner-initial-prefix-v1",words.as_slice()))==Some(digest)};prefix&&ACTIVE.with(|active|active.borrow().as_ref().is_some_and(|object|declaration_operations::initial_values_delta(&object.expected,&object.plans.borrow(),image,class,start,resources)))},None=>false};
 // Closed declaration replay only owns variable declarations/footer appends.
 // An inherited typed list must keep both its incoming slot and exact content;
 // aliasing a mutated declaration/footer list is rejected by this same check.
 for (site,id,witness) in &input.protected_lists {
  if *site==Site::InitialValues&&initial_append{continue;}
  if site.read(&final_row)!=*id||!witness.accepts(image,*id)? {
   rejected(18);OUTPUT_UNSUPPORTED.fetch_add(1,Ordering::Relaxed);return Ok(());
  }
 }
 // An absent protected family becoming nonempty is a mutation too, including
 // allocations that the generic class recipe might otherwise encode as Owned.
 for site in Site::ALL {if (site.table()==Table::Procedure||(site.table()==Table::List&&site!=Site::Declarations))
  &&!(site==Site::InitialValues&&initial_append)&&site.read(&final_row)!=site.read(&input.row) {rejected(19);OUTPUT_UNSUPPORTED.fetch_add(1,Ordering::Relaxed);return Ok(());}}
 let mut operands=Vec::new();let mut external_strings=std::collections::BTreeMap::new();
 let token=match image.capture_physical_range(capture.cursor){Ok(Some(token))=>token,Err(error)if dm_output::source_error::is_required_source_error(&error)=>return Err(error.to_string()),_=>{rejected(20);OUTPUT_UNSUPPORTED.fetch_add(1,Ordering::Relaxed);return Ok(());}};
 // Closed variables use null, number, string or resource values only. Every
 // external string used by the typed rows is checked against current interning.
 for start in (capture.cursor.variables..image.variable_count()).step_by(1024){for row in image.variable_range(start,(start+1024).min(image.variable_count())).map_err(|error|error.to_string())?{for id in std::iter::once(row.name).chain((row.kind==6).then_some(row.value)){if (id as usize)<capture.cursor.strings{let Some(bytes)=image.string_value(id).map_err(|error|error.to_string())?else{return Ok(());};external_strings.insert(bytes.to_vec(),id);}}}}
 let declaration_reads=ACTIVE.with(|active|{let active=active.borrow();let object=active.as_ref()?;let reads=declaration_operations::fragment_readsets(&object.expected,&object.plans.borrow(),capture.cursor.variables);reads});
 let observed_input=declaration_reads.as_ref().and_then(|reads|declaration_operations::consumed_input(reads,&input.query)).unwrap_or_else(||input.identity.clone());
 for site in Site::ALL{let id=site.read(&final_row);let explicit_literal_write=matches!(site.table(),Table::String|Table::Resource)&&declaration_reads.as_ref().is_some_and(|reads|reads.iter().any(|read|read.writes(site)));let operand=if id==site.read(&input.row)&&!explicit_literal_write{ClassOperand::Incoming(site)}else if id==0xffff{ClassOperand::Absent}else{match site.table(){
  Table::String=>{let Some(name)=image.string_value(id).map_err(|error|error.to_string())?else{return Ok(());};ClassOperand::Named{table:Table::String,name:name.to_vec()}},
  Table::Class=>{let row=image.class(id as usize).map_err(|error|error.to_string())?;let Some(name)=image.string_value(row.path_string_id()).map_err(|error|error.to_string())?else{return Ok(());};ClassOperand::Named{table:Table::Class,name:name.to_vec()}},
  Table::Resource=>{let Some(name)=member_resources.iter().filter(|(_,value)|**value==id).map(|(name,_)|name).min()else{return Ok(());};ClassOperand::Named{table:Table::Resource,name:name.as_bytes().to_vec()}},
  Table::List if (id as usize)>=capture.cursor.lists&&(id as usize)<image.list_count()=>{let Some(mut ordinal)=id.checked_sub(input.base.lists)else{return Ok(());};if input.base.lists<=0xffff&&id>0xffff{ordinal=match ordinal.checked_sub(1){Some(value)=>value,None=>return Ok(())};}ClassOperand::Owned(OwnedReference{table:OwnedTable::List,ordinal})},_=>return Ok(()),}};operands.push(operand);}
 let Some((mut sites,string_reads))=capture_relocations(input,capture.cursor,&final_row,image,&member_resources)?else{rejected(21);OUTPUT_UNSUPPORTED.fetch_add(1,Ordering::Relaxed);return Ok(());};
 let recipe=SymbolicClassRecipe::capture(&input.key,&observed_input,final_row,operands).map_err(|error|error.to_string())?;
 let Some(statics)=ACTIVE.with(|active|match active.borrow().as_ref(){Some(object)=>declaration_operations::fragment_statics(&object.plans.borrow(),metadata,class,capture.cursor.variables,image.variable_count()),None=>Ok(None)})?else{rejected(22);OUTPUT_UNSUPPORTED.fetch_add(1,Ordering::Relaxed);return Ok(());};
 let strings:Vec<(Vec<u8>,u32)>=external_strings.into_iter().collect();let dynamic=pending[capture.dynamic_start..].to_vec();
 let owner_charge=ACTIVE.with(|active|active.borrow().as_ref().map(|object|object.encoded_bytes.get().saturating_add(object.expected.iter().map(|key|key.capacity()*2+128).sum::<usize>()).saturating_add(object.keys_by_child.capacity()*std::mem::size_of::<Option<usize>>()).saturating_add(object.plans.borrow().capacity()*64).saturating_add(object.members.resident_bytes())).unwrap_or(0));
 let binding_receipt=if let Some(frontier)=&metadata.binding_receipts{frontier.lock().unwrap_or_else(|e|e.into_inner()).capture(image,class)?}else{None};
 let named_fields=if let Some(frontier)=&metadata.binding_receipts{frontier.lock().unwrap_or_else(|e|e.into_inner()).captured_names(image,class,capture.cursor)?}else{None};
 // Enumerate the token's frozen rows before sealing them into typed pages.
 // Admission precedes schema allocation; leases survive until finalization.
 let account=schema_account();
 let existing_key_bytes=sites.iter().fold(0usize,|sum,site|sum.saturating_add(match &site.operand{dm_output::range_relocation::RangeOperand::External{key,..}|dm_output::range_relocation::RangeOperand::String{key}|dm_output::range_relocation::RangeOperand::Debug{key}=>key.capacity(),_=>0}));
 let schema_bound=existing_key_bytes.saturating_add(token.schema_site_allocation_bound(0)).saturating_mul(2).saturating_add(sites.capacity().saturating_mul(std::mem::size_of::<dm_output::range_relocation::RangeSite>()+128));
 let mut base=account.try_reserve(schema_bound,SCHEMA_BYTES);
 if base.is_none(){flush_output_window(image)?;declaration_operations::flush_owner_publications()?;base=account.try_reserve(schema_bound,SCHEMA_BYTES);}
 let Some(base)=base else{rejected(23);OUTPUT_UNSUPPORTED.fetch_add(1,Ordering::Relaxed);return Ok(());};
 let mut schema_leases=vec![base];let mut schema_key_charge=0usize;
 let Some(builder)=image.wire_builder()else{return Err("owner output capture lost addressed source".into());};
  let schema=token.schema_sites(builder,|table,id|{use dm_output::range_relocation::{RangeOperand,TableKind};let mut own_key=|key:&str|->std::io::Result<String>{let lease=account.try_reserve(key.len().saturating_mul(2).saturating_add(64),SCHEMA_BYTES).ok_or_else(||std::io::Error::new(std::io::ErrorKind::Unsupported,SchemaPressure))?;schema_key_charge=schema_key_charge.saturating_add(key.len().saturating_mul(2).saturating_add(64));schema_leases.push(lease);Ok(key.to_owned())};let key=match table{TableKind::List=>capture.prefix_lists.iter().find(|(old,_)|*old==id).map(|(_,key)|key.as_str()).ok_or_else(||std::io::Error::new(std::io::ErrorKind::InvalidData,"owner prefix scope missing")) .and_then(&mut own_key)?,TableKind::Class=>{let row=image.class(id as usize).map_err(std::io::Error::other)?;{let bytes=image.string_value(row.path_string_id())?.ok_or_else(||std::io::Error::new(std::io::ErrorKind::InvalidData,"owner class path missing"))?;own_key(std::str::from_utf8(bytes.as_ref()).map_err(std::io::Error::other)?)?}},TableKind::Variable=>variable_bindings.iter().find(|binding|binding.old==id).map(|binding|binding.key.as_str()).ok_or_else(||std::io::Error::new(std::io::ErrorKind::InvalidData,"owner variable witness missing")) .and_then(&mut own_key)?,TableKind::Resource=>resource_reads.iter().find(|(_,value)|*value==id).map(|(name,_)|name.as_str()).ok_or_else(||std::io::Error::new(std::io::ErrorKind::InvalidData,"owner resource witness missing")) .and_then(&mut own_key)?,_=>return Err(std::io::Error::new(std::io::ErrorKind::InvalidData,"owner external schema unsupported"))};Ok(RangeOperand::External{table,key})});
 let schema=match schema{Ok(value)=>value,Err(error) if error.get_ref().is_some_and(|inner|inner.is::<SchemaPressure>())=>{rejected(23);OUTPUT_UNSUPPORTED.fetch_add(1,Ordering::Relaxed);return Ok(());},Err(error)=>return Err(error.to_string())};
 let mut targets:HashSet<_>=sites.iter().map(|site|site.target.clone()).collect();for site in schema{if targets.insert(site.target.clone()){sites.push(site);}}
 drop(targets);
 let retained_sites=existing_key_bytes.saturating_add(sites.capacity().saturating_mul(std::mem::size_of::<dm_output::range_relocation::RangeSite>()+128)).saturating_add(schema_leases.capacity().saturating_mul(std::mem::size_of::<dm_work::retained_memory::AllocationReservation>())).saturating_add(4096);
 let schema_base_charge=schema_bound.min(retained_sites);schema_leases[0].resize(schema_base_charge);
 let mut semantic_encoded=dm_store::BoundedBytes::new(8*1024*1024);
 if serde::Serialize::serialize(&(&recipe,&strings,&resource_reads,&dynamic,&sites,&string_reads,&statics,&capture.prefix_lists,&variable_bindings,&declaration_reads,&named_fields),&mut rmp_serde::Serializer::new(&mut semantic_encoded).with_struct_map()).is_err(){rejected(23);OUTPUT_UNSUPPORTED.fetch_add(1,Ordering::Relaxed);return Ok(());}
 let semantic_bytes=semantic_encoded.len();drop(semantic_encoded);
 let schema_charge=schema_base_charge.saturating_add(schema_key_charge);
 let charge=token.resident_bytes().saturating_add(semantic_bytes).saturating_add(schema_charge).saturating_add(owner_charge).saturating_add(256);
 if charge>8*1024*1024 {rejected(23);OUTPUT_UNSUPPORTED.fetch_add(1,Ordering::Relaxed);return Ok(());}
 let full=OUTPUT_WINDOW.with(|window|{let window=window.borrow();window.pending.len()>=1024||window.bytes.saturating_add(charge)>8*1024*1024});
 if full {flush_output_window(image)?;}
 let Some(object)=ACTIVE.with(|active|active.borrow().clone())else{return Ok(());};object.output_pending.set(true);
 OUTPUT_WINDOW.with(|window|{let mut window=window.borrow_mut();window.bytes+=charge;window.pending.push(PendingOutput{schema_leases,token,object,recipe,input:observed_input,class,strings,resources:resource_reads,dynamic,sites,string_reads,statics,prefix_lists:capture.prefix_lists,variable_bindings,binding_receipt,declaration_reads,named_fields});});
 Ok(())
}
