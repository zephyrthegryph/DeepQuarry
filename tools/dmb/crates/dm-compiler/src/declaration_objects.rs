//! Owner adapters over the shared typed ObjectWitness operation engine.
//! Unsupported declarations are explicit derivation steps, preserving side effects.
use std::{cell::{RefCell,Cell},collections::{HashMap,HashSet},sync::Arc};
use super::declaration_operations;
use dm_syntax::Item;
use std::sync::atomic::{AtomicUsize,Ordering};
static REUSED:AtomicUsize=AtomicUsize::new(0);static DERIVED:AtomicUsize=AtomicUsize::new(0);
pub(super) fn stats()->(usize,usize) {(REUSED.load(Ordering::Relaxed),DERIVED.load(Ordering::Relaxed))}
struct OwnerObject {key:String,expected:Vec<String>,keys_by_child:Vec<Option<String>>,expected_set:HashSet<String>,encoded_bytes:Cell<usize>,plans:RefCell<HashMap<String,Arc<declaration_operations::Plan>>>,encoded:RefCell<HashMap<String,Vec<u8>>>,dirty:bool}
thread_local! {static ACTIVE:RefCell<Option<Arc<OwnerObject>>>=const {RefCell::new(None)};}
pub(super) struct OwnerScope(Option<Arc<OwnerObject>>);
impl Drop for OwnerScope {fn drop(&mut self) {ACTIVE.with(|active| {
 let current=active.borrow().clone();
 if let Some(current)=current {if current.dirty||!current.encoded.borrow().is_empty() {declaration_operations::publish_owner(&current.key,&current.expected,&current.plans.borrow(),&current.encoded.borrow());}}
 *active.borrow_mut()=self.0.take();
 });}}
pub(super) fn activate(item:&Item)->OwnerScope {
 let keys_by_child:Vec<_>=item.children.iter().map(|child|declaration_operations::eligible(&child.header).then(||declaration_operations::key(item.header.trim(),&child.header))).collect();
 let expected:Vec<_>=keys_by_child.iter().flatten().cloned().collect();
 let key=declaration_operations::owner_key(&expected);
 let (plans,grouped)=declaration_operations::owner_plans(&key,&expected);
 let expected_set=expected.iter().cloned().collect();
 let object=Arc::new(OwnerObject {key,expected,keys_by_child,expected_set,encoded_bytes:Cell::new(0),plans:RefCell::new(plans),encoded:RefCell::new(HashMap::new()),dirty:!grouped});OwnerScope(ACTIVE.with(|active|active.replace(Some(object))))
}
pub(super) fn current_plan(key:&str)->Option<Arc<declaration_operations::Plan>> {ACTIVE.with(|active| {let active=active.borrow();let object=active.as_ref()?;let plan=object.plans.borrow().get(key).cloned();plan})}

pub(super) fn recorded(key:&str,plan:Arc<declaration_operations::Plan>,bytes:&[u8]) {ACTIVE.with(|active| {if let Some(active)=active.borrow().as_ref() {if active.expected_set.contains(key)&&active.encoded_bytes.get().saturating_add(bytes.len())<=1024*1024 {active.encoded_bytes.set(active.encoded_bytes.get()+bytes.len());active.plans.borrow_mut().insert(key.to_owned(),plan);active.encoded.borrow_mut().insert(key.to_owned(),bytes.to_vec());}}});}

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
