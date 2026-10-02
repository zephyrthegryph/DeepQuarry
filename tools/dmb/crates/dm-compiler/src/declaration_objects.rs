//! Owner adapters over the shared typed ObjectWitness operation engine.
//! Unsupported declarations are explicit derivation steps, preserving side effects.
use std::{cell::{RefCell,Cell},collections::{HashMap,HashSet},sync::Arc};
use super::declaration_operations;
use dm_syntax::Item;
use std::sync::atomic::{AtomicUsize,Ordering};
static REUSED:AtomicUsize=AtomicUsize::new(0);static DERIVED:AtomicUsize=AtomicUsize::new(0);
static OUTPUT_REUSED:AtomicUsize=AtomicUsize::new(0);static OUTPUT_MISSED:AtomicUsize=AtomicUsize::new(0);static OUTPUT_RECORDED:AtomicUsize=AtomicUsize::new(0);static OUTPUT_UNSUPPORTED:AtomicUsize=AtomicUsize::new(0);
static HEADER_REUSED:AtomicUsize=AtomicUsize::new(0);static HEADER_MISSED:AtomicUsize=AtomicUsize::new(0);static HEADER_RECORDED:AtomicUsize=AtomicUsize::new(0);
pub(super) fn stats()->(usize,usize) {(REUSED.load(Ordering::Relaxed),DERIVED.load(Ordering::Relaxed))}
pub(super) fn output_stats()->(usize,usize,usize,usize){(OUTPUT_REUSED.load(Ordering::Relaxed),OUTPUT_MISSED.load(Ordering::Relaxed),OUTPUT_RECORDED.load(Ordering::Relaxed),OUTPUT_UNSUPPORTED.load(Ordering::Relaxed))}
pub(super) fn header_stats()->(usize,usize,usize){(HEADER_REUSED.load(Ordering::Relaxed),HEADER_MISSED.load(Ordering::Relaxed),HEADER_RECORDED.load(Ordering::Relaxed))}
#[derive(Clone,serde::Serialize,serde::Deserialize)]
pub(super) struct OwnerOutput {pub physical:dm_output::wire_image::PhysicalRange,pub recipe:dm_output::class_recipe::SymbolicClassRecipe,pub input:String,pub class:u32,pub strings:Vec<(Vec<u8>,u32)>,pub resources:Vec<(String,u32)>,pub dynamic:Vec<crate::bootstrap::PendingDynamic>}
pub(super) struct OutputCapture {cursor:dm_output::wire_image::PhysicalRangeCursor,dynamic_start:usize}
struct PendingOutput {
 token:dm_output::wire_image::RangeCaptureToken,
 object:Arc<OwnerObject>,recipe:dm_output::class_recipe::SymbolicClassRecipe,
 input:String,class:u32,strings:Vec<(Vec<u8>,u32)>,resources:Vec<(String,u32)>,dynamic:Vec<crate::bootstrap::PendingDynamic>,
}
#[derive(Default)]
struct OutputWindow {pending:Vec<PendingOutput>,bytes:usize}
thread_local! {static OUTPUT_WINDOW:RefCell<OutputWindow>=RefCell::new(OutputWindow::default());}
/// Each token freezes list history immediately; only typed page publication is
/// deferred. A reopened owner cannot change an earlier fragment's list bytes.
pub(super) fn discard_output_window(){OUTPUT_WINDOW.with(|window|*window.borrow_mut()=OutputWindow::default());}
pub(super) fn flush_output_window()->Result<(),String>{
 let window=OUTPUT_WINDOW.with(|window|std::mem::take(&mut *window.borrow_mut()));
 if window.pending.is_empty(){return Ok(());}
 let mut metadata=Vec::with_capacity(window.pending.len());let mut tokens=Vec::with_capacity(window.pending.len());
 for pending in window.pending {tokens.push(pending.token);metadata.push((pending.object,pending.recipe,pending.input,pending.class,pending.strings,pending.resources,pending.dynamic));}
 let ranges=dm_output::wire_image::RangeCaptureToken::finish_batch(tokens).map_err(|error|error.to_string())?;
 if ranges.len()!=metadata.len(){return Err("owner output capture batch length mismatch".into());}
 for (physical,(object,recipe,input,class,strings,resources,dynamic)) in ranges.into_iter().zip(metadata){
  let output=Arc::new(OwnerOutput{physical,recipe,input,class,strings,resources,dynamic});
  *object.output.borrow_mut()=Some(output);object.output_dirty.set(true);object.output_pending.set(false);
  declaration_operations::publish_owner(&object.key,&object.expected,&object.plans.borrow(),&object.encoded.borrow(),object.header.borrow().clone(),object.output.borrow().clone());
  OUTPUT_RECORDED.fetch_add(1,Ordering::Relaxed);
 }
 Ok(())
}
struct OwnerObject {key:String,expected:Vec<String>,keys_by_child:Vec<Option<String>>,expected_set:HashSet<String>,encoded_bytes:Cell<usize>,plans:RefCell<HashMap<String,Arc<declaration_operations::Plan>>>,header:RefCell<Option<Arc<dm_output::class_recipe::SymbolicClassRecipe>>>,header_dirty:Cell<bool>,output:RefCell<Option<Arc<OwnerOutput>>>,output_dirty:Cell<bool>,output_pending:Cell<bool>,encoded:RefCell<HashMap<String,Vec<u8>>>,dirty:bool}
thread_local! {static ACTIVE:RefCell<Option<Arc<OwnerObject>>>=const {RefCell::new(None)};}
pub(super) struct OwnerScope(Option<Arc<OwnerObject>>);
impl Drop for OwnerScope {fn drop(&mut self) {ACTIVE.with(|active| {
 let current=active.borrow().clone();
 if let Some(current)=current {if !current.output_pending.get()&&(current.dirty||current.header_dirty.get()||current.output_dirty.get()||!current.encoded.borrow().is_empty()) {declaration_operations::publish_owner(&current.key,&current.expected,&current.plans.borrow(),&current.encoded.borrow(),current.header.borrow().clone(),current.output.borrow().clone());}}
 *active.borrow_mut()=self.0.take();
 });}}
pub(super) fn activate(item:&Item)->OwnerScope {
 let keys_by_child:Vec<_>=item.children.iter().map(|child|declaration_operations::eligible(&child.header).then(||declaration_operations::key(item.header.trim(),&child.header))).collect();
 let expected:Vec<_>=keys_by_child.iter().flatten().cloned().collect();
 let key=declaration_operations::owner_key(&expected);
 let (plans,header,output,grouped)=declaration_operations::owner_plans(&key,&expected);
 let expected_set=expected.iter().cloned().collect();
 let object=Arc::new(OwnerObject {key,expected,keys_by_child,expected_set,encoded_bytes:Cell::new(0),plans:RefCell::new(plans),header:RefCell::new(header),header_dirty:Cell::new(false),output:RefCell::new(output),output_dirty:Cell::new(false),output_pending:Cell::new(false),encoded:RefCell::new(HashMap::new()),dirty:!grouped});OwnerScope(ACTIVE.with(|active|active.replace(Some(object))))
}
pub(super) fn current_plan(key:&str)->Option<Arc<declaration_operations::Plan>> {ACTIVE.with(|active| {let active=active.borrow();let object=active.as_ref()?;let plan=object.plans.borrow().get(key).cloned();plan})}

pub(super) fn recorded(key:&str,plan:Arc<declaration_operations::Plan>,bytes:&[u8]) {ACTIVE.with(|active| {if let Some(active)=active.borrow().as_ref() {if active.expected_set.contains(key)&&active.encoded_bytes.get().saturating_add(bytes.len())<=1024*1024 {active.encoded_bytes.set(active.encoded_bytes.get()+bytes.len());active.plans.borrow_mut().insert(key.to_owned(),plan);active.encoded.borrow_mut().insert(key.to_owned(),bytes.to_vec());}}});}

pub(super) struct HeaderInput {key:String,row:byond_dmb::dmb::Class,identity:String,base:dm_output::object_directory::AllocationCounts}
pub(super) fn begin_header(item:&Item,class:u32,image:&impl dm_output::assembly::AssemblyImage,metadata:&crate::bootstrap::TypeMetadataState)->Result<Option<HeaderInput>,String> {
 use byond_dmb::dmb::{ClassReferenceSite as Site,ClassReferenceTable as Table};
 // Builtin changes propagate to descendants and are deliberately derived.
 if (class as usize)<metadata.first_generated_class||item.children.iter().any(|child|matches!(child.kind,dm_syntax::ItemKind::Var|dm_syntax::ItemKind::Unknown|dm_syntax::ItemKind::Statement)&&!child.header.trim().starts_with("parent_type")&&!declaration_operations::eligible(&child.header)){return Ok(None);}
 let Some(key)=ACTIVE.with(|active|active.borrow().as_ref().filter(|object|!object.expected.is_empty()).map(|object|object.key.clone()))else{return Ok(None);};
 let row=image.class(class as usize).map_err(|error|error.to_string())?;let mut neutral=row.clone();let mut reads=Vec::new();
 for site in Site::ALL {let id=site.read(&row);site.write(&mut neutral,0);let value=if id==0xffff {Vec::new()}else {match site.table() {
  Table::String=>image.string(id).ok_or("class header string missing")?.to_vec(),
  Table::Class=>{let parent=image.class(id as usize).map_err(|error|error.to_string())?;image.string(parent.path_string_id()).ok_or("class header parent path missing")?.to_vec()},
  Table::List=>{if let Some(identity)=image.list_reference_identity(id).map_err(|error|error.to_string())?{let mut bytes=identity.digest.into_bytes();bytes.extend_from_slice(&(identity.words as u64).to_le_bytes());bytes.extend_from_slice(&(identity.width as u64).to_le_bytes());bytes}else{let words=image.list_words(id).map_err(|error|error.to_string())?;crate::content_hash::named(b"owner-header-list-v1",words.as_slice()).ok_or("class header list identity failed")?.to_vec()}},
  Table::Resource|Table::Procedure=>id.to_le_bytes().to_vec(),
 }};reads.push((site,value));}
 let mut ancestry=Vec::new();let mut next=class;let mut seen=HashSet::new();while next!=0xffff {if !seen.insert(next){return Err("class header cyclic ancestry".into());}let ancestor=image.class(next as usize).map_err(|error|error.to_string())?;ancestry.push((image.string(ancestor.path_string_id()).ok_or("class ancestry path missing")?.to_vec(),metadata.authored_texts.contains(&next)));next=ancestor.parent_class_id();}
 let identity=crate::content_hash::text(crate::content_hash::named(b"owner-inherited-header-v2",&(neutral,reads,ancestry)).ok_or("class header identity failed")?);
 let base=dm_output::object_directory::AllocationCounts {strings:image.strings().len() as u32,variables:image.variable_count() as u32,lists:image.list_count() as u32,procedures:image.proc_count() as u32,references:image.proc_references().len() as u32,instances:image.instances().len() as u32};
 Ok(Some(HeaderInput {key,row,identity,base}))
}
pub(super) fn replay_header(input:&HeaderInput,class:u32,image:&mut impl dm_output::assembly::AssemblyImage,strings:&mut crate::bootstrap::StringIndex,resources:&HashMap<String,u32>,classes:&HashMap<String,u32>)->Result<bool,String> {
 use byond_dmb::dmb::ClassReferenceTable as Table;
 let Some(recipe)=ACTIVE.with(|active|active.borrow().as_ref().and_then(|object|object.header.borrow().clone()))else{HEADER_MISSED.fetch_add(1,Ordering::Relaxed);return Ok(false);};
 let current=image.class(class as usize).map_err(|error|error.to_string())?;
 let resolve=|table:Table,name:&[u8]|match table {Table::String=>Some(0),Table::Class=>std::str::from_utf8(name).ok().and_then(|name|classes.get(name).copied()),Table::Resource=>std::str::from_utf8(name).ok().and_then(|name|resources.get(name).copied()),_=>None};
 if recipe.project(&input.key,&input.identity,&input.row,&current,&input.base,resolve).is_none(){HEADER_MISSED.fetch_add(1,Ordering::Relaxed);return Ok(false);}
 let Some(row)=recipe.project(&input.key,&input.identity,&input.row,&current,&input.base,|table,name|match table {Table::String=>Some(strings.intern_bytes(image,name)),Table::Class=>std::str::from_utf8(name).ok().and_then(|name|classes.get(name).copied()),Table::Resource=>std::str::from_utf8(name).ok().and_then(|name|resources.get(name).copied()),_=>None})else{return Err("preflighted class recipe rejected".into());};
 image.replace_class(class as usize,row).map_err(|error|error.to_string())?;HEADER_REUSED.fetch_add(1,Ordering::Relaxed);Ok(true)
}
pub(super) fn record_header(input:&HeaderInput,class:u32,member_row:&byond_dmb::dmb::Class,image:&impl dm_output::assembly::AssemblyImage,resources:&HashMap<String,u32>)->Result<(),String> {
 use byond_dmb::dmb::{ClassReferenceSite as Site,ClassReferenceTable as Table};use dm_output::{class_recipe::{ClassOperand,SymbolicClassRecipe},object_directory::{OwnedReference,OwnedTable}};
 let closed=ACTIVE.with(|active|active.borrow().as_ref().is_some_and(|object|object.expected.iter().all(|key|object.plans.borrow().get(key).is_some_and(|plan|declaration_operations::closed_owner_plan(plan,resources)))));if !closed{return Ok(());}
 let row=image.class(class as usize).map_err(|error|error.to_string())?;let mut operands=Vec::new();
 for site in Site::ALL {let id=site.read(&row);let operand=if id==site.read(member_row){ClassOperand::Current(site)}else if id==0xffff {ClassOperand::Absent}else if id==site.read(&input.row){ClassOperand::Incoming(site)}else {match site.table() {
  Table::String=>ClassOperand::Named {table:Table::String,name:image.string(id).ok_or("class recipe string missing")?.to_vec()},
  Table::Class=>{let target=image.class(id as usize).map_err(|error|error.to_string())?;ClassOperand::Named {table:Table::Class,name:image.string(target.path_string_id()).ok_or("class recipe path missing")?.to_vec()}},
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
 let program=ACTIVE.with(|active| {
  let active=active.borrow();let active=active.as_ref()?;let plans=active.plans.borrow();
  let mut output=Vec::new();
  // Resolve the complete closed owner program before applying any writes.
  let mut append=|index:usize|->Option<()> {let child=item.children.get(index)?;if !is_member(child){return Some(());}let key=active.keys_by_child.get(index)?.as_ref()?;let operation=plans.get(key)?;if !declaration_operations::closed_owner_plan(operation,resources){return None;}output.push((key.clone(),operation.clone()));Some(())};
  let mut constants=HashSet::new();for index in &plan.const_indexes {if !constants.insert(*index)||!is_const(item.children.get(*index)?) {return None;}append(*index)?;}
  if item.children.iter().enumerate().any(|(index,child)|is_const(child)&&!constants.contains(&index)) {return None;}
  for (index,child) in item.children.iter().enumerate() {if is_const(child){continue;}append(index)?;}
  Some(output)
 });
 let Some(program)=program else {DERIVED.fetch_add(1,Ordering::Relaxed);return Ok(false);};
 declaration_operations::replay_closed_program(&program,class,image,strings,resources,metadata,pending)?;
 REUSED.fetch_add(1,Ordering::Relaxed);Ok(true)
}

pub(super) fn begin_output(input:&HeaderInput,image:&impl dm_output::assembly::AssemblyImage,pending:&[crate::bootstrap::PendingDynamic])->Option<OutputCapture>{
 if input.row.overrides!=0xffff||input.row.lists_and_procs.iter().any(|id|*id!=0xffff){OUTPUT_UNSUPPORTED.fetch_add(1,Ordering::Relaxed);return None;}
 Some(OutputCapture{cursor:image.physical_range_cursor()?,dynamic_start:pending.len()})
}
pub(super) fn replay_output(input:&HeaderInput,class:u32,image:&mut impl dm_output::assembly::AssemblyImage,strings:&mut crate::bootstrap::StringIndex,resources:&HashMap<String,u32>,classes:&HashMap<String,u32>,pending:&mut Vec<crate::bootstrap::PendingDynamic>)->Result<bool,String>{
 use byond_dmb::dmb::ClassReferenceTable as Table;
 OUTPUT_MISSED.fetch_add(1,Ordering::Relaxed);
 let Some(output)=ACTIVE.with(|active|active.borrow().as_ref().and_then(|object|object.output.borrow().clone()))else{return Ok(false);};
 if output.input!=input.identity||output.class!=class||image.physical_range_cursor()!=Some(output.physical.start())||!output.recipe.valid()||output.resources.iter().any(|(name,id)|resources.get(name)!=Some(id))||output.strings.iter().any(|(bytes,id)|strings.0.get(bytes)!=Some(id))||strings.validate_range_strings(&output.physical).is_err(){return Ok(false);}
 let resolve=|table:Table,name:&[u8]|match table{Table::String=>strings.0.get(name).copied().or_else(||output.physical.strings().iter().position(|row|row.data==name).map(|offset|(output.physical.start().strings+offset) as u32)),Table::Class=>std::str::from_utf8(name).ok().and_then(|name|classes.get(name).copied()),Table::Resource=>std::str::from_utf8(name).ok().and_then(|name|resources.get(name).copied()),_=>None};
 let Some(row)=output.recipe.project(&input.key,&input.identity,&input.row,&input.row,&input.base,resolve)else{return Ok(false);};
 // Preflight row access before appending allocations; errors never fall back
 // after a partially composed owner fragment.
 image.class_mut(class as usize).map_err(|error|error.to_string())?;
 if !image.append_physical_range(&output.physical).map_err(|error|error.to_string())?{return Ok(false);}
 strings.replay_range_strings(&output.physical)?;image.replace_class(class as usize,row).map_err(|error|error.to_string())?;
 pending.extend(output.dynamic.iter().cloned());OUTPUT_MISSED.fetch_sub(1,Ordering::Relaxed);OUTPUT_REUSED.fetch_add(1,Ordering::Relaxed);Ok(true)
}
pub(super) fn record_output(input:&HeaderInput,capture:OutputCapture,class:u32,image:&mut impl dm_output::assembly::AssemblyImage,resources:&HashMap<String,u32>,pending:&[crate::bootstrap::PendingDynamic])->Result<(),String>{
 use byond_dmb::dmb::{ClassReferenceSite as Site,ClassReferenceTable as Table};use dm_output::{class_recipe::{ClassOperand,SymbolicClassRecipe},object_directory::{OwnedReference,OwnedTable}};
 let Some(resource_reads)=ACTIVE.with(|active|active.borrow().as_ref().and_then(|object|{let plans=object.plans.borrow();if object.expected.iter().any(|key|!plans.contains_key(key)){return None;}declaration_operations::fragment_resources(&plans,resources)}))else{OUTPUT_UNSUPPORTED.fetch_add(1,Ordering::Relaxed);return Ok(());};
 let final_row=image.class(class as usize).map_err(|error|error.to_string())?;let mut operands=Vec::new();let mut string_reads=std::collections::BTreeMap::new();
 let token=match image.capture_physical_range(capture.cursor){Ok(Some(token))=>token,_=>{OUTPUT_UNSUPPORTED.fetch_add(1,Ordering::Relaxed);return Ok(());}};
 // Closed variables use null, number, string or resource values only. Every
 // external string used by the typed rows is checked against current interning.
 for start in (capture.cursor.variables..image.variable_count()).step_by(1024){for row in image.variable_range(start,(start+1024).min(image.variable_count())).map_err(|error|error.to_string())?{for id in std::iter::once(row.name).chain((row.kind==6).then_some(row.value)){if (id as usize)<capture.cursor.strings{let Some(bytes)=image.string(id)else{return Ok(());};string_reads.insert(bytes.to_vec(),id);}}}}
 for site in Site::ALL{let id=site.read(&final_row);let operand=if id==site.read(&input.row){ClassOperand::Incoming(site)}else if id==0xffff{ClassOperand::Absent}else{match site.table(){
  Table::String=>{let Some(name)=image.string(id)else{return Ok(());};ClassOperand::Named{table:Table::String,name:name.to_vec()}},
  Table::Class=>{let row=image.class(id as usize).map_err(|error|error.to_string())?;let Some(name)=image.string(row.path_string_id())else{return Ok(());};ClassOperand::Named{table:Table::Class,name:name.to_vec()}},
  Table::Resource=>{let Some(name)=resources.iter().filter(|(_,value)|**value==id).map(|(name,_)|name).min()else{return Ok(());};ClassOperand::Named{table:Table::Resource,name:name.as_bytes().to_vec()}},
  Table::List if (id as usize)>=capture.cursor.lists&&(id as usize)<image.list_count()=>{let Some(mut ordinal)=id.checked_sub(input.base.lists)else{return Ok(());};if input.base.lists<=0xffff&&id>0xffff{ordinal=match ordinal.checked_sub(1){Some(value)=>value,None=>return Ok(())};}ClassOperand::Owned(OwnedReference{table:OwnedTable::List,ordinal})},_=>return Ok(()),}};operands.push(operand);}
 let recipe=SymbolicClassRecipe::capture(&input.key,&input.identity,final_row,operands).map_err(|error|error.to_string())?;
 let strings:Vec<_>=string_reads.into_iter().collect();let dynamic=pending[capture.dynamic_start..].to_vec();
 let owner_charge=ACTIVE.with(|active|active.borrow().as_ref().map(|object|object.encoded_bytes.get().saturating_add(object.expected.iter().map(|key|key.capacity()*2+128).sum::<usize>()).saturating_add(object.keys_by_child.iter().map(|key|32+key.as_ref().map_or(0,String::capacity)).sum::<usize>()).saturating_add(object.plans.borrow().capacity()*64)).unwrap_or(0));
 let semantic_bytes=rmp_serde::to_vec_named(&(&recipe,&strings,&resource_reads,&dynamic)).map_err(|error|error.to_string())?.len();
 let charge=token.resident_bytes().saturating_add(semantic_bytes).saturating_add(owner_charge).saturating_add(256);
 if charge>8*1024*1024 {OUTPUT_UNSUPPORTED.fetch_add(1,Ordering::Relaxed);return Ok(());}
 let full=OUTPUT_WINDOW.with(|window|{let window=window.borrow();window.pending.len()>=1024||window.bytes.saturating_add(charge)>8*1024*1024});
 if full {flush_output_window()?;}
 let Some(object)=ACTIVE.with(|active|active.borrow().clone())else{return Ok(());};object.output_pending.set(true);
 OUTPUT_WINDOW.with(|window|{let mut window=window.borrow_mut();window.bytes+=charge;window.pending.push(PendingOutput{token,object,recipe,input:input.identity.clone(),class,strings,resources:resource_reads,dynamic});});
 Ok(())
}
