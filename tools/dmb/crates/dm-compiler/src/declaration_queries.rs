//! Current logical declaration inputs over the authoritative typed read path.
//! These receipts describe observed facts, never historical output authority.
use byond_dmb::dmb::{Class,ClassReferenceSite};
use serde::Serialize;
fn serialize_root<S:serde::Serializer>(root:&[u8;32],serializer:S)->Result<S::Ok,S::Error>{serializer.serialize_bytes(root)}
#[derive(Clone,Serialize)]
pub(super) struct ClassFact {pub site:ClassReferenceSite,#[serde(serialize_with="serialize_root")] pub root:[u8;32]}
#[derive(Clone,Serialize)]
pub(super) struct LogicalClassInput {#[serde(serialize_with="serialize_root")] pub scalar_root:[u8;32],pub references:Vec<ClassFact>,#[serde(serialize_with="serialize_root")] pub ancestry_root:[u8;32],#[serde(serialize_with="serialize_root")] pub root:[u8;32]}
struct Bytes<'a>(&'a [u8]);
impl Serialize for Bytes<'_>{fn serialize<S:serde::Serializer>(&self,serializer:S)->Result<S::Ok,S::Error>{serializer.serialize_bytes(self.0)}}
impl LogicalClassInput {
 pub fn observe_roots(scalar_root:[u8;32],references:&[(ClassReferenceSite,Vec<u8>)],ancestry_root:[u8;32],partial:bool)->Option<Self>{
  if references.len()>ClassReferenceSite::ALL.len()||(!partial&&references.len()!=ClassReferenceSite::ALL.len()){return None;}
  let mut facts=Vec::new();for site in ClassReferenceSite::ALL{if let Some((_,value))=references.iter().find(|(candidate,_)|*candidate==site){facts.push(Self::fact(site,value)?);}}
  if facts.len()!=references.len(){return None;}
  let domain=if partial{b"declaration-partial-class-input-v1".as_slice()}else{b"declaration-logical-class-input-v2".as_slice()};
  let root=crate::content_hash::compact(domain,&(Bytes(&scalar_root),&facts,Bytes(&ancestry_root)))?;Some(Self{scalar_root,references:facts,ancestry_root,root})
 }
 pub fn scalar_root(row:&Class)->Option<[u8;32]>{let mut neutral=row.clone();for site in ClassReferenceSite::ALL{site.write(&mut neutral,0);}crate::content_hash::compact(b"declaration-class-scalars-v1",&neutral)}
 /// A demand projection is never a complete class-input identity. Consumers
 /// must use consumed_identity and reconstruct a full observation on fallback.
 pub fn observe_selected(neutral:&Class,references:&[(ClassReferenceSite,Vec<u8>)],ancestry:&[(Vec<u8>,bool)])->Option<Self>{
  if references.len()>ClassReferenceSite::ALL.len()||ancestry.len()>256{return None;}
  let scalar_root=crate::content_hash::compact(b"declaration-class-scalars-v1",neutral)?;
  let mut facts=Vec::new();for site in ClassReferenceSite::ALL{if let Some((_,value))=references.iter().find(|(candidate,_)|*candidate==site){facts.push(Self::fact(site,value)?);}}
  if facts.len()!=references.len(){return None;}
  let mut ancestry_root=crate::content_hash::compact(b"declaration-ancestry-empty-v2",&())?;for(path,authored)in ancestry.iter().rev(){ancestry_root=Self::ancestry_step(path,*authored,ancestry_root)?;}
  let root=crate::content_hash::compact(b"declaration-partial-class-input-v1",&(Bytes(&scalar_root),&facts,Bytes(&ancestry_root)))?;
  Some(Self{scalar_root,references:facts,ancestry_root,root})
 }
 pub fn identity(&self)->String{crate::content_hash::text(self.root)}
 /// Exact consumed references from a complete closed producer program. Scalar
 /// and ancestry policy remain whole witnesses; passthrough references do not
 /// become derivation dependencies merely because the class row copies them.
 pub fn consumed_identity(&self,sites:&[ClassReferenceSite])->Option<String>{
  if sites.len()>ClassReferenceSite::ALL.len(){return None;}let mut references=Vec::new();for site in ClassReferenceSite::ALL{if sites.contains(&site){references.push(self.references.iter().find(|fact|fact.site==site)?);}}
  Some(crate::content_hash::text(crate::content_hash::compact(b"declaration-consumed-class-input-v3",&(Bytes(&self.scalar_root),references,Bytes(&self.ancestry_root)))?))
 }
 pub fn ancestry_step(path:&[u8],authored:bool,parent:[u8;32])->Option<[u8;32]>{crate::content_hash::compact(b"declaration-ancestry-node-v2",&(Bytes(path),authored,Bytes(&parent)))}
 pub fn fact(site:ClassReferenceSite,value:&[u8])->Option<ClassFact>{Some(ClassFact{site,root:crate::content_hash::compact(b"declaration-class-fact-v1",&(site,Bytes(value)))?})}
 pub fn compose(neutral:&Class,references:Vec<ClassFact>,ancestry_root:[u8;32])->Option<Self>{
  if references.len()!=ClassReferenceSite::ALL.len()||references.iter().zip(ClassReferenceSite::ALL).any(|(fact,site)|fact.site!=site){return None;}
  let scalar_root=crate::content_hash::compact(b"declaration-class-scalars-v1",neutral)?;
  let root=crate::content_hash::compact(b"declaration-logical-class-input-v2",&(Bytes(&scalar_root),&references,Bytes(&ancestry_root)))?;Some(Self{scalar_root,references,ancestry_root,root})
 }

 /// Each reference receipt has already consumed its complete typed current
 /// value/list/binding witness. The neutral class retains all nonreference
 /// scalars; the ordered ancestry receipt retains current name/text policy.
 pub fn observe(neutral:&Class,references:&[(ClassReferenceSite,Vec<u8>)],ancestry:&[(Vec<u8>,bool)])->Option<Self>{
  if references.len()!=ClassReferenceSite::ALL.len()||ancestry.len()>256{return None;}
  let scalar_root=crate::content_hash::compact(b"declaration-class-scalars-v1",neutral)?;
  let references:Vec<_>=references.iter().map(|(site,value)|Some(ClassFact{site:*site,root:crate::content_hash::compact(b"declaration-class-fact-v1",&(*site,Bytes(value)))?})).collect::<Option<_>>()?;
  if references.iter().zip(ClassReferenceSite::ALL).any(|(fact,site)|fact.site!=site){return None;}
  let mut ancestry_root=crate::content_hash::compact(b"declaration-ancestry-empty-v2",&())?;for(path,authored)in ancestry.iter().rev(){ancestry_root=Self::ancestry_step(path,*authored,ancestry_root)?;}
  let root=crate::content_hash::compact(b"declaration-logical-class-input-v2",&(Bytes(&scalar_root),&references,Bytes(&ancestry_root)))?;
  Some(Self{scalar_root,references,ancestry_root,root})
 }
}

/// Current-stage receipts produced by inheritance/member emission. Exact live
/// rows and protected-list identities must be rechecked by the consumer.
#[derive(Clone)]
pub(super) enum SemanticValueGuard{Variable(dm_output::typed_table::RowLicense),Procedure(dm_output::typed_table::RowLicense)}
#[derive(Clone,Default)]
pub(super) struct SemanticGuards {
 pub inherited:Option<std::sync::Arc<InheritanceReceipt>>,
 pub strings:Vec<dm_output::assembly::StringValueLicense>,
 pub values:Vec<SemanticValueGuard>,
 pub classes:Vec<dm_output::typed_table::RowLicense>,
 pub lists:Vec<dm_output::typed_table::RowLicense>,
 pub resources:Vec<(u32,[u8;32])>,pub complete:bool,
}
impl SemanticGuards {
 pub fn valid(&self,image:&impl dm_output::assembly::AssemblyImage,names:&std::collections::HashMap<u32,String>)->bool {self.valid_at(image,names,0)}
 fn valid_at(&self,image:&impl dm_output::assembly::AssemblyImage,names:&std::collections::HashMap<u32,String>,depth:usize)->bool {
  depth<256&&self.inherited.as_ref().is_none_or(|parent|parent.guards.valid_at(image,names,depth+1))&&self.valid_local(image,names)
 }
 fn valid_local(&self,image:&impl dm_output::assembly::AssemblyImage,names:&std::collections::HashMap<u32,String>)->bool{self.complete&&self.strings.iter().all(|value|image.accepts_string_value(value))&&self.values.iter().all(|row|match row{SemanticValueGuard::Variable(license)=>image.accepts_variable_row(license),SemanticValueGuard::Procedure(license)=>image.accepts_proc_row(license)})&&self.classes.iter().all(|row|image.accepts_class_row(row))&&self.lists.iter().all(|row|image.accepts_list_row(row))&&self.resources.iter().all(|(id,root)|names.get(id).zip(image.resource_row(*id as usize).ok()).and_then(|(name,row)|crate::content_hash::compact(b"incoming-resource-guard-v1",&(name,&row)))==Some(*root))}
 fn bytes(&self)->usize{std::mem::size_of::<Self>()+self.strings.capacity()*std::mem::size_of::<dm_output::assembly::StringValueLicense>()+self.strings.iter().map(|value|value.retained_bytes()).sum::<usize>()+self.values.capacity()*std::mem::size_of::<SemanticValueGuard>()+self.classes.capacity()*std::mem::size_of::<dm_output::typed_table::RowLicense>()+self.lists.capacity()*std::mem::size_of::<dm_output::typed_table::RowLicense>()+self.resources.capacity()*std::mem::size_of::<(u32,[u8;32])>()}
}
// Inherited lists can exceed 1024 distinct variables; retain their bounded working set.
const VARIABLE_COMPONENT_SLOTS:usize=8192;
const VARIABLE_COMPONENT_BYTES:usize=4*1024*1024;
static VARIABLE_COMPONENT_STATS:[std::sync::atomic::AtomicU64;5]=[const{std::sync::atomic::AtomicU64::new(0)};5];
pub(super) fn variable_component_stat(kind:usize){VARIABLE_COMPONENT_STATS[kind].fetch_add(1,std::sync::atomic::Ordering::Relaxed);}
pub(super) fn variable_component_stats()->[u64;5]{std::array::from_fn(|index|VARIABLE_COMPONENT_STATS[index].load(std::sync::atomic::Ordering::Relaxed))}
struct VariableComponentSlot{id:u32,receipt:std::sync::Arc<SemanticVariableReceipt>,recent:bool}
/// Receiver-independent components of the existing variable witness tuple.
/// The ID is only a lookup candidate; exact producer guards license each hit.
pub(super) struct SemanticVariableReceipt {pub name:Vec<u8>,pub value:Vec<u8>,pub guards:SemanticGuards,pub row:dm_output::typed_table::RowLicense,pub bytes:usize,pub rows:usize,charge:usize,_reservation:dm_output::retained_memory::AllocationReservation}
#[derive(Clone,Copy,PartialEq,Eq,Hash)]
pub(super) enum SemanticListKey {Scoped(u32,u8,u32),Artifact{site:u8,kind:u8,digest:[u8;32],words:usize,width:usize}}
pub(super) struct SemanticListReceipt {pub root:[u8;32],pub guards:SemanticGuards,pub bytes:usize,pub rows:usize,_reservation:dm_output::retained_memory::AllocationReservation}
/// One immutable ancestry step, charged to the shared frontier account.
/// Parent leases survive LRU eviction; no child duplicates its chain payload.
pub(super) struct AncestryNode {pub value:(u32,u32,u32,bool),pub parent:Option<std::sync::Arc<AncestryNode>>,pub depth:usize,pub root:[u8;32],path:Option<dm_output::assembly::StringValueLicense>,class_license:Option<dm_output::typed_table::RowLicense>,_reservation:dm_output::retained_memory::AllocationReservation}
pub(super) struct AncestryIter<'a>(Option<&'a AncestryNode>);
impl<'a> Iterator for AncestryIter<'a>{type Item=&'a (u32,u32,u32,bool);fn next(&mut self)->Option<Self::Item>{let node=self.0?;self.0=node.parent.as_deref();Some(&node.value)}}
impl AncestryNode {pub fn iter(&self)->AncestryIter<'_>{AncestryIter(Some(self))}pub fn matches(&self,rows:&[(u32,u32,u32,bool)])->bool{self.iter().eq(rows.iter())}}
pub(super) struct InheritanceReceipt {pub row:Class,pub scalar_root:[u8;32],pub class_license:Option<dm_output::typed_table::RowLicense>,pub overrides_identity:Vec<u8>,pub overrides_license:Option<dm_output::typed_table::RowLicense>,pub override_fact:ClassFact,pub ancestry_root:[u8;32],pub ancestry_proof:std::sync::Arc<AncestryNode>,pub input:Option<LogicalClassInput>,pub guards:SemanticGuards,_reservation:dm_output::retained_memory::AllocationReservation}
/// Optional acceleration confined to one immutable image/resource/policy borrow.
/// Retaining each Arc prevents pointer reuse; depth is part of the guard key.
/// Capacity pressure performs the same exact validation without remembering it.
pub(super) struct RequestValidation<'a,I>{image:&'a I,names:&'a std::collections::HashMap<u32,String>,authored:&'a std::collections::HashSet<u32>,account:std::sync::Arc<dm_output::retained_memory::AllocationAccount>,guards:std::collections::HashMap<(usize,usize),(std::sync::Arc<InheritanceReceipt>,bool,dm_output::retained_memory::AllocationReservation)>,ancestry:std::collections::HashMap<usize,(std::sync::Arc<AncestryNode>,bool,dm_output::retained_memory::AllocationReservation)>}
impl<'a,I:dm_output::assembly::AssemblyImage> RequestValidation<'a,I>{
 pub fn new(image:&'a I,names:&'a std::collections::HashMap<u32,String>,authored:&'a std::collections::HashSet<u32>,frontier:&ClassReceiptFrontier)->Self{Self{image,names,authored,account:std::sync::Arc::clone(&frontier.account),guards:Default::default(),ancestry:Default::default()}}
 fn admission(&self)->Option<dm_output::retained_memory::AllocationReservation>{if self.guards.len()+self.ancestry.len()>=4096||self.account.live_bytes().saturating_add(192)>7*1024*1024{return None;}Some(self.account.reserve(192))}
 pub fn guards(&mut self,receipt:&std::sync::Arc<InheritanceReceipt>)->bool{self.guards_at(receipt,0)}
 fn guards_at(&mut self,receipt:&std::sync::Arc<InheritanceReceipt>,depth:usize)->bool{if depth>=256{return false;}let key=(std::sync::Arc::as_ptr(receipt) as usize,depth);if let Some((_,value,_))=self.guards.get(&key){return *value;}let valid=receipt.guards.inherited.as_ref().is_none_or(|parent|self.guards_at(parent,depth+1))&&receipt.guards.valid_local(self.image,self.names);if let Some(lease)=self.admission(){self.guards.insert(key,(std::sync::Arc::clone(receipt),valid,lease));}valid}
 pub fn ancestry(&mut self,node:&std::sync::Arc<AncestryNode>)->Result<bool,String>{let key=std::sync::Arc::as_ptr(node) as usize;if let Some((_,value,_))=self.ancestry.get(&key){return Ok(*value);}if node.depth>256{return Ok(false);}let(id,parent,path,authored)=node.value;let class_valid=if node.class_license.as_ref().is_some_and(|license|self.image.accepts_class_row(license)){true}else{let row=self.image.class(id as usize).map_err(|error|error.to_string())?;row.parent_class_id()==parent&&row.path_string_id()==path};let valid=class_valid&&self.authored.contains(&id)==authored&&node.path.as_ref().is_some_and(|license|self.image.accepts_string_value(license))&&match &node.parent{Some(parent)=>self.ancestry(parent)?,None=>true};if let Some(lease)=self.admission(){self.ancestry.insert(key,(std::sync::Arc::clone(node),valid,lease));}Ok(valid)}
}
#[derive(Default)]
pub(super) struct ClassReceiptFrontier {rows:std::collections::HashMap<u32,std::sync::Arc<InheritanceReceipt>>,order:std::collections::VecDeque<u32>,semantic_lists:std::collections::HashMap<SemanticListKey,std::sync::Arc<SemanticListReceipt>>,semantic_order:std::collections::VecDeque<SemanticListKey>,semantic_variables:Vec<Option<VariableComponentSlot>>,semantic_variable_index:std::collections::HashMap<u32,usize>,semantic_variable_clock:usize,semantic_variable_bytes:usize,semantic_variable_slots:Option<dm_output::retained_memory::AllocationReservation>,account:std::sync::Arc<dm_output::retained_memory::AllocationAccount>,hits:usize,misses:usize}
impl ClassReceiptFrontier {
 pub fn ancestry_node(&mut self,image:&impl dm_output::assembly::AssemblyImage,value:(u32,u32,u32,bool),parent:Option<std::sync::Arc<AncestryNode>>)->Result<Option<std::sync::Arc<AncestryNode>>,String>{
  let depth=parent.as_ref().map_or(1,|node|node.depth+1);if depth>256{return Ok(None);}
  // License only a tuple checked against the actual current class producer.
  let row=image.class(value.0 as usize).map_err(|error|error.to_string())?;
  if row.parent_class_id()!=value.1||row.path_string_id()!=value.2{return Ok(None);}
  let class_license=image.class_row_license(value.0 as usize);
  let Some(text)=image.string_value(value.2).map_err(|error|error.to_string())?else{return Ok(None)};
  let Some(parent_root)=parent.as_ref().map(|node|node.root).or_else(||crate::content_hash::compact(b"declaration-ancestry-empty-v2",&()))else{return Ok(None)};
  let Some(root)=LogicalClassInput::ancestry_step(&text,value.3,parent_root)else{return Ok(None)};let path=image.string_value_license(value.2);
  let bytes=std::mem::size_of::<AncestryNode>()+64+path.as_ref().map_or(0,|license|license.retained_bytes()+64)+if class_license.is_some(){64}else{0};
  while self.account.live_bytes().saturating_add(bytes)>7*1024*1024{if let Some(old)=self.order.pop_front(){self.rows.remove(&old);}else if let Some(old)=self.semantic_order.pop_front(){self.semantic_lists.remove(&old);}else{return Ok(None);}}
  Ok(Some(std::sync::Arc::new(AncestryNode{value,parent,depth,root,path,class_license,_reservation:self.account.reserve(bytes)})))
 }
 pub fn ancestry_chain(&mut self,image:&impl dm_output::assembly::AssemblyImage,rows:&[(u32,u32,u32,bool)])->Result<Option<std::sync::Arc<AncestryNode>>,String>{
  let mut parent=None;for value in rows.iter().rev(){let Some(node)=self.ancestry_node(image,*value,parent)?else{return Ok(None)};parent=Some(node);}Ok(parent)
 }
 pub fn semantic_variable(&mut self,id:u32)->Option<std::sync::Arc<SemanticVariableReceipt>>{
  let Some(at)=self.semantic_variable_index.get(&id).copied()else{variable_component_stat(1);return None;};
  let slot=self.semantic_variables[at].as_mut()?;slot.recent=true;Some(std::sync::Arc::clone(&slot.receipt))
 }
 fn evict_semantic_variable(&mut self)->Option<usize>{
  // At most two passes: the first consumes reference bits; the second evicts.
  for _ in 0..VARIABLE_COMPONENT_SLOTS*2{
   let at=self.semantic_variable_clock;self.semantic_variable_clock=(at+1)%VARIABLE_COMPONENT_SLOTS;
   let Some(slot)=self.semantic_variables[at].as_mut()else{continue;};if slot.recent{slot.recent=false;continue;}
   let slot=self.semantic_variables[at].take().unwrap();self.semantic_variable_index.remove(&slot.id);self.semantic_variable_bytes=self.semantic_variable_bytes.saturating_sub(slot.receipt.charge);variable_component_stat(4);return Some(at);
  }None
 }
 pub fn retain_semantic_variable(&mut self,id:u32,name:&[u8],value:&[u8],guards:&SemanticGuards,row:dm_output::typed_table::RowLicense,bytes:usize,rows:usize){
  if !guards.complete{return;}let charge=std::mem::size_of::<SemanticVariableReceipt>()+name.len()+value.len()+guards.bytes()+256;
  if charge>VARIABLE_COMPONENT_BYTES{variable_component_stat(3);return;}
  if self.semantic_variable_slots.is_none(){
   // Covers fixed slots, HashMap geometric bucket/control backing, and headers.
   let backing=VARIABLE_COMPONENT_SLOTS*(std::mem::size_of::<Option<VariableComponentSlot>>()+4*(std::mem::size_of::<(u32,usize)>()+16))+4096;
   let Some(lease)=self.account.try_reserve(backing,7*1024*1024)else{variable_component_stat(3);return;};
   self.semantic_variables.resize_with(VARIABLE_COMPONENT_SLOTS,||None);self.semantic_variable_index.reserve(VARIABLE_COMPONENT_SLOTS);self.semantic_variable_slots=Some(lease);
  }
  let mut vacant=None;
  if let Some(at)=self.semantic_variable_index.remove(&id){vacant=Some(at);if let Some(slot)=self.semantic_variables[at].take(){self.semantic_variable_bytes=self.semantic_variable_bytes.saturating_sub(slot.receipt.charge);}}
  while self.semantic_variable_index.len()>=VARIABLE_COMPONENT_SLOTS||self.semantic_variable_bytes.saturating_add(charge)>VARIABLE_COMPONENT_BYTES{match self.evict_semantic_variable(){Some(at)=>vacant=Some(at),None=>{variable_component_stat(3);return;}}}
  let Some(reservation)=self.account.try_reserve(charge,7*1024*1024)else{variable_component_stat(3);return;};
  let receipt=std::sync::Arc::new(SemanticVariableReceipt{name:name.to_vec(),value:value.to_vec(),guards:guards.clone(),row,bytes,rows,charge,_reservation:reservation});
  // Reuse the eviction slot directly: restarting just after it would scan the
  // entire full clock on every miss. Only initial sparse admission seeks a slot.
  if let Some(at)=vacant{self.semantic_variables[at]=Some(VariableComponentSlot{id,receipt,recent:true});self.semantic_variable_index.insert(id,at);self.semantic_variable_bytes+=charge;return;}
  for _ in 0..VARIABLE_COMPONENT_SLOTS{let at=self.semantic_variable_clock;self.semantic_variable_clock=(at+1)%VARIABLE_COMPONENT_SLOTS;if self.semantic_variables[at].is_none(){self.semantic_variables[at]=Some(VariableComponentSlot{id,receipt,recent:true});self.semantic_variable_index.insert(id,at);self.semantic_variable_bytes+=charge;return;}}
 }
 pub fn semantic_list(&self,key:SemanticListKey)->Option<std::sync::Arc<SemanticListReceipt>>{self.semantic_lists.get(&key).cloned()}
 pub fn retain_semantic_list(&mut self,key:SemanticListKey,root:[u8;32],guards:SemanticGuards,work_bytes:usize,work_rows:usize){
  if !guards.complete{return;}let bytes=std::mem::size_of::<SemanticListReceipt>()+256+guards.bytes();if bytes>1024*1024{return;}
  self.semantic_lists.remove(&key);self.semantic_order.retain(|old|*old!=key);
  while self.semantic_lists.len()>=4096||self.account.live_bytes().saturating_add(bytes)>7*1024*1024{if let Some(old)=self.semantic_order.pop_front(){self.semantic_lists.remove(&old);}else if let Some(old)=self.order.pop_front(){self.rows.remove(&old);}else{return;}}
  let row=std::sync::Arc::new(SemanticListReceipt{root,guards,bytes:work_bytes,rows:work_rows,_reservation:self.account.reserve(bytes)});self.semantic_lists.insert(key,row);self.semantic_order.push_back(key);
 }
 pub fn get(&mut self,class:u32)->Option<std::sync::Arc<InheritanceReceipt>>{let row=self.rows.get(&class).cloned();if row.is_some(){self.hits+=1}else{self.misses+=1}row}
 pub fn retain(&mut self,class:u32,row:Class,scalar_root:[u8;32],class_license:Option<dm_output::typed_table::RowLicense>,overrides_identity:Vec<u8>,overrides_license:Option<dm_output::typed_table::RowLicense>,override_fact:ClassFact,ancestry_root:[u8;32],ancestry_proof:std::sync::Arc<AncestryNode>,input:Option<LogicalClassInput>,guards:SemanticGuards){
  let bytes=std::mem::size_of::<InheritanceReceipt>()+64+guards.bytes()+overrides_identity.capacity()+(if overrides_license.is_some(){64}else{0})+(if class_license.is_some(){64}else{0})+input.as_ref().map_or(0,|input|input.references.capacity()*std::mem::size_of::<ClassFact>());
  if bytes>7*1024*1024{return;}self.rows.remove(&class);self.order.retain(|old|*old!=class);
  while self.rows.len()>=4096||self.account.live_bytes().saturating_add(bytes)>7*1024*1024{if let Some(old)=self.order.pop_front(){self.rows.remove(&old);}else if let Some(old)=self.semantic_order.pop_front(){self.semantic_lists.remove(&old);}else{return;}}
  let receipt=std::sync::Arc::new(InheritanceReceipt{row,scalar_root,class_license,overrides_identity,overrides_license,override_fact,ancestry_root,ancestry_proof,input,guards,_reservation:self.account.reserve(bytes)});self.rows.insert(class,receipt);self.order.push_back(class);
 }
 pub fn charge_retained(&self,ledger:&mut dm_output::retained_memory::RetainedMemoryLedger){self.account.charge(ledger);ledger.add_owned(std::mem::size_of::<Self>()+self.rows.capacity()*(std::mem::size_of::<(u32,std::sync::Arc<InheritanceReceipt>)>()+16)+self.order.capacity()*std::mem::size_of::<u32>()+self.semantic_lists.capacity()*(std::mem::size_of::<(SemanticListKey,std::sync::Arc<SemanticListReceipt>)>()+16)+self.semantic_order.capacity()*std::mem::size_of::<SemanticListKey>());}
 pub fn stats(&self)->(usize,usize){(self.hits,self.misses)}
}
