//! Typed declaration operation plans with exact replay witnesses. Unsupported
//! mutation families continue deriving normally; no unobserved table patch is
//! accepted. The same immutable plan can back declaration pages and analysis.
use super::*;
use dm_output::assembly::AssemblyImage;
use std::sync::{Mutex,OnceLock};
use std::sync::atomic::Ordering;
use std::collections::{VecDeque,BTreeSet};
use sha2::{Digest,Sha256};
use serde::{Serialize,Deserialize};
use dm_store::{Store,Key};
use dm_output::object_directory::{AllocationCounts,AllocationMask,ObjectWitness,WitnessObservation,OwnedReference,OwnedTable};
// Source addresses are stable; physical operation payloads remain emitter-specific.
const NAMESPACE:&str=concat!("typed-declaration-operations-v7-",env!("DM_EMISSION_FINGERPRINT"));
const LIMIT:usize=4*1024*1024;
#[derive(Serialize,Deserialize)]
struct Witness {allocation:bool,defining_list:u32,variables:usize,lists:usize,footer:u32,list_lengths:Vec<(u32,usize)>,resource:Option<(String,u32)>,#[serde(default)] initial_values:Option<(u32,usize)>}
pub(super) struct Snapshot {witness:Witness,start:AllocationCounts,reads:ReadScope}
#[derive(Clone,Serialize,Deserialize)]
struct LocalRead {depth:u16,#[serde(deserialize_with="bounded_owner_bytes")]owner:Vec<u8>,#[serde(deserialize_with="bounded_name")]name:String,result:Option<(u32,u8)>,source_variable:Option<u32>}
/// Observations from the actual closed declaration producer, in authored read
/// order. Unknown/legacy programs retain the full incoming-header gate.
#[derive(Clone,Serialize,Deserialize)]
pub(super) struct DeclarationReadSet {version:u8,#[serde(deserialize_with="bounded_sites")]sites:Vec<byond_dmb::dmb::ClassReferenceSite>,#[serde(deserialize_with="bounded_local_reads")]locals:Vec<LocalRead>,#[serde(default,deserialize_with="bounded_optional_sites")]writes:Option<Vec<byond_dmb::dmb::ClassReferenceSite>>,#[serde(default)]closed_source:bool}
fn bounded_rows<'de,D:serde::Deserializer<'de>,T:Deserialize<'de>>(d:D,limit:usize)->Result<Vec<T>,D::Error>{struct Rows<T>{limit:usize,_type:std::marker::PhantomData<T>}impl<'de,T:Deserialize<'de>>serde::de::Visitor<'de> for Rows<T>{type Value=Vec<T>;fn expecting(&self,f:&mut std::fmt::Formatter)->std::fmt::Result{write!(f,"bounded declaration observations")}fn visit_seq<A:serde::de::SeqAccess<'de>>(self,mut seq:A)->Result<Self::Value,A::Error>{let mut rows=Vec::new();while let Some(row)=seq.next_element()?{if rows.len()>=self.limit{return Err(serde::de::Error::custom("declaration observation count"));}rows.push(row);}Ok(rows)}}d.deserialize_seq(Rows{limit,_type:std::marker::PhantomData})}
fn bounded_owner_bytes<'de,D:serde::Deserializer<'de>>(d:D)->Result<Vec<u8>,D::Error>{bounded_rows(d,65536)}
fn bounded_sites<'de,D:serde::Deserializer<'de>>(d:D)->Result<Vec<byond_dmb::dmb::ClassReferenceSite>,D::Error>{bounded_rows(d,15)}
fn bounded_name<'de,D:serde::Deserializer<'de>>(d:D)->Result<String,D::Error>{struct Name;impl<'de>serde::de::Visitor<'de> for Name{type Value=String;fn expecting(&self,f:&mut std::fmt::Formatter)->std::fmt::Result{write!(f,"bounded declaration name")}fn visit_str<E:serde::de::Error>(self,value:&str)->Result<String,E>{if value.len()>65536{return Err(E::custom("declaration name bound"));}Ok(value.to_owned())}}d.deserialize_str(Name)}
fn bounded_optional_sites<'de,D:serde::Deserializer<'de>>(d:D)->Result<Option<Vec<byond_dmb::dmb::ClassReferenceSite>>,D::Error>{struct Sites;impl<'de>serde::de::Visitor<'de> for Sites{type Value=Option<Vec<byond_dmb::dmb::ClassReferenceSite>>;fn expecting(&self,f:&mut std::fmt::Formatter)->std::fmt::Result{write!(f,"optional declaration written sites")}fn visit_none<E:serde::de::Error>(self)->Result<Self::Value,E>{Ok(None)}fn visit_unit<E:serde::de::Error>(self)->Result<Self::Value,E>{Ok(None)}fn visit_some<D:serde::Deserializer<'de>>(self,d:D)->Result<Self::Value,D::Error>{Ok(Some(bounded_sites(d)?))}}d.deserialize_option(Sites)}
fn bounded_local_reads<'de,D:serde::Deserializer<'de>>(d:D)->Result<Vec<LocalRead>,D::Error>{struct Rows;impl<'de>serde::de::Visitor<'de> for Rows{type Value=Vec<LocalRead>;fn expecting(&self,f:&mut std::fmt::Formatter)->std::fmt::Result{write!(f,"bounded declaration local reads")}fn visit_seq<A:serde::de::SeqAccess<'de>>(self,mut seq:A)->Result<Self::Value,A::Error>{let mut rows=Vec::new();let mut bytes=256usize;while let Some(row)=seq.next_element::<LocalRead>()?{bytes=bytes.saturating_add(row.owner.len()+row.name.len()+192);if rows.len()>=4096||bytes>1024*1024{return Err(serde::de::Error::custom("declaration observation bound"));}rows.push(row);}Ok(rows)}}d.deserialize_seq(Rows)}
pub(super) fn bounded_readsets<'de,D:serde::Deserializer<'de>>(d:D)->Result<Option<Vec<DeclarationReadSet>>,D::Error>{struct Optional;impl<'de>serde::de::Visitor<'de> for Optional{type Value=Option<Vec<DeclarationReadSet>>;fn expecting(&self,f:&mut std::fmt::Formatter)->std::fmt::Result{write!(f,"optional bounded declaration readsets")}fn visit_none<E:serde::de::Error>(self)->Result<Self::Value,E>{Ok(None)}fn visit_unit<E:serde::de::Error>(self)->Result<Self::Value,E>{Ok(None)}fn visit_some<D:serde::Deserializer<'de>>(self,d:D)->Result<Self::Value,D::Error>{struct Rows;impl<'de>serde::de::Visitor<'de> for Rows{type Value=Vec<DeclarationReadSet>;fn expecting(&self,f:&mut std::fmt::Formatter)->std::fmt::Result{write!(f,"bounded declaration readset rows")}fn visit_seq<A:serde::de::SeqAccess<'de>>(self,mut seq:A)->Result<Self::Value,A::Error>{let mut rows=Vec::new();let mut bytes=0usize;while let Some(row)=seq.next_element::<DeclarationReadSet>()?{bytes=bytes.saturating_add(row.retained_bytes());if rows.len()>=4096||bytes>1024*1024{return Err(serde::de::Error::custom("declaration readset byte bound"));}rows.push(row);}Ok(rows)}}Ok(Some(d.deserialize_seq(Rows)?))}}d.deserialize_option(Optional)}
struct ReadRecording {class:u32,reads:DeclarationReadSet,bytes:usize,complete:bool}
thread_local!{static READ_RECORDING:std::cell::RefCell<Option<std::rc::Weak<std::cell::RefCell<ReadRecording>>>>=const{std::cell::RefCell::new(None)};}
struct ReadScope {recording:std::rc::Rc<std::cell::RefCell<ReadRecording>>,previous:Option<std::rc::Weak<std::cell::RefCell<ReadRecording>>>}
impl Drop for ReadScope{fn drop(&mut self){READ_RECORDING.with(|active|{let mut active=active.borrow_mut();if active.as_ref().is_some_and(|value|value.ptr_eq(&std::rc::Rc::downgrade(&self.recording))){*active=self.previous.take();}});}}
impl ReadScope {
 fn new(class:u32,source:&str)->Self{let recording=std::rc::Rc::new(std::cell::RefCell::new(ReadRecording{class,reads:DeclarationReadSet{version:4,sites:Vec::new(),locals:Vec::new(),writes:Some(Vec::new()),closed_source:closed_producer_source(source)},bytes:256,complete:true}));let previous=READ_RECORDING.with(|active|active.replace(Some(std::rc::Rc::downgrade(&recording))));Self{recording,previous}}
 fn finish(&mut self)->Option<DeclarationReadSet>{let reads={let mut recording=self.recording.borrow_mut();if recording.complete{Some(std::mem::replace(&mut recording.reads,DeclarationReadSet{version:2,sites:Vec::new(),locals:Vec::new(),writes:Some(Vec::new()),closed_source:false}))}else{None}};READ_RECORDING.with(|active|{let mut active=active.borrow_mut();if active.as_ref().is_some_and(|value|value.ptr_eq(&std::rc::Rc::downgrade(&self.recording))){*active=self.previous.take();}});reads}
}
impl DeclarationReadSet {
 pub fn validate(&self,image:&impl AssemblyImage,class:u32)->Result<bool,String>{
  if self.version!=4||self.writes.as_ref().is_some_and(|writes|writes.len()>15)||self.locals.len()>4096||self.sites.iter().any(|site|!matches!(site,byond_dmb::dmb::ClassReferenceSite::Declarations|byond_dmb::dmb::ClassReferenceSite::InitialValues|byond_dmb::dmb::ClassReferenceSite::Overrides)){return Ok(false);}
  let mut bytes=256usize;for read in &self.locals{bytes=bytes.saturating_add(read.owner.len()+read.name.len()+192);if bytes>1024*1024||read.depth>=256{return Ok(false);}let mut current=class;for _ in 0..read.depth{if current==0xffff{return Ok(false);}current=image.class(current as usize).map_err(|error|error.to_string())?.parent_class_id();}if current==0xffff{return Ok(false);}let row=image.class(current as usize).map_err(|error|error.to_string())?;let path=image.string_value(row.path_string_id()).map_err(|error|error.to_string())?.ok_or("declaration read owner path missing")?;if path.as_ref()!=read.owner.as_slice(){return Ok(false);}let found=wire_declarations::local_kind(image,current,&read.name)?;let result=found.map(|(_,flags,kind)|(flags,kind));if result!=read.result{return Ok(false);}}
  Ok(true)
 }
}
/// Same authoritative local query; observation records both presence and absence.
pub(super) fn observed_local(image:&impl AssemblyImage,class:u32,name:&str)->Result<Option<(u32,u32)>,String>{
 Ok(observed_local_kind(image,class,name)?.map(|(id,flags,_)|(id,flags)))
}
fn observed_local_kind(image:&impl AssemblyImage,class:u32,name:&str)->Result<Option<(u32,u32,u8)>,String>{
 // The actual name query below records each positive/negative owner probe.
 // It consumes that name's flags/kind, not every unrelated declaration row.
 let found=wire_declarations::local_kind(image,class,name)?;
 let recording=READ_RECORDING.with(|active|active.borrow().as_ref().and_then(std::rc::Weak::upgrade));
 if let Some(recording)=recording{let mut recording=recording.borrow_mut();let observation=(||->Result<Option<LocalRead>,String>{let mut current=recording.class;let mut depth=0usize;while current!=class&&current!=0xffff&&depth<256{current=image.class(current as usize).map_err(|error|error.to_string())?.parent_class_id();depth+=1;}if current!=class||depth>=256{return Ok(None);}let row=image.class(class as usize).map_err(|error|error.to_string())?;let path=image.string_value(row.path_string_id()).map_err(|error|error.to_string())?.ok_or("declaration read owner path missing")?;let bytes=path.len().saturating_add(name.len()).saturating_add(192);if recording.reads.locals.len()>=4096||recording.bytes.saturating_add(bytes)>1024*1024{return Ok(None);}let result=found.map(|(_,flags,kind)|(flags,kind));Ok(Some(LocalRead{depth:depth as u16,owner:path.to_vec(),name:name.to_owned(),result,source_variable:found.map(|(id,_,_)|id)}))})();match observation{Ok(Some(read))=>{recording.bytes+=read.owner.len()+read.name.len()+192;recording.reads.locals.push(read);},_=>recording.complete=false}}
 Ok(found)
}
pub(super) fn observed_site(site:byond_dmb::dmb::ClassReferenceSite){READ_RECORDING.with(|active|{if let Some(recording)=active.borrow().as_ref().and_then(std::rc::Weak::upgrade){let mut recording=recording.borrow_mut();if !recording.reads.sites.contains(&site){recording.reads.sites.push(site);}}});}
pub(super) fn observed_write(site:byond_dmb::dmb::ClassReferenceSite){READ_RECORDING.with(|active|{if let Some(recording)=active.borrow().as_ref().and_then(std::rc::Weak::upgrade){let mut recording=recording.borrow_mut();if let Some(writes)=&mut recording.reads.writes{if !writes.contains(&site){writes.push(site);}}}});}
pub(super) fn consumed_sites(reads:&[DeclarationReadSet])->Option<Vec<byond_dmb::dmb::ClassReferenceSite>>{if reads.is_empty()||reads.len()>4096{return None;}let mut sites=Vec::new();for read in reads{if read.version!=4||!read.closed_source||read.writes.is_none(){return None;}for site in &read.sites{if !sites.contains(site){sites.push(*site);}}}Some(sites)}
pub(super) fn consumed_input(reads:&[DeclarationReadSet],query:&crate::declaration_queries::LogicalClassInput)->Option<String>{query.consumed_identity(&consumed_sites(reads)?)}
pub(super) fn fragment_readsets(keys:&[String],plans:&HashMap<String,Arc<Plan>>,entry_variables:usize)->Option<Vec<DeclarationReadSet>>{
 if keys.len()>4096{return None;}
 let mut inputs=Vec::with_capacity(keys.len());
 for key in keys{let reads=plans.get(key)?.reads.as_ref()?;if reads.locals.iter().any(|read|read.source_variable.is_some_and(|id|id as usize>=entry_variables)){return None;}inputs.push(reads);}
 // Only complete observations from actual v4 producers compose. Older or
 // uncertain records keep their original exact read order and admission path.
 let original=||{let mut rows=Vec::new();let mut bytes=0usize;for reads in &inputs{bytes=bytes.saturating_add(reads.retained_bytes());if bytes>1024*1024{return None;}rows.push((**reads).clone());}Some(rows)};
 if inputs.is_empty()||inputs.iter().any(|reads|reads.version!=4||!reads.closed_source||reads.writes.is_none()){return original();}
 let compact=(||{
 let mut aggregate=DeclarationReadSet{version:4,sites:Vec::new(),locals:Vec::new(),writes:Some(Vec::new()),closed_source:true};
 let mut observed:BTreeMap<(u16,&[u8],&str),usize>=BTreeMap::new();
 let mut charge=256usize.saturating_add(inputs.capacity()*std::mem::size_of::<&DeclarationReadSet>());
 for reads in &inputs{
  for site in &reads.sites{if !aggregate.sites.contains(site){aggregate.sites.push(*site);}}
  for site in reads.writes.as_ref().expect("complete producer writes"){let writes=aggregate.writes.as_mut().expect("aggregate writes");if !writes.contains(site){writes.push(*site);}}
  for read in &reads.locals{
   let address=(read.depth,read.owner.as_slice(),read.name.as_str());
   if let Some(at)=observed.get(&address){let previous=&aggregate.locals[*at];if previous.result!=read.result||previous.source_variable!=read.source_variable{return None;}continue;}
   // The shared borrowed incidence index and cloned output live together only
   // in this bounded producer call. Admit before cloning any owned text.
   charge=charge.saturating_add(read.owner.len()+read.name.len()+256);
   if observed.len()>=4096||charge>1024*1024{return None;}
   observed.insert(address,aggregate.locals.len());aggregate.locals.push(read.clone());
  }
 }
 if aggregate.retained_bytes()>1024*1024{return None;}
 Some(aggregate)
 })();
 compact.map(|row|vec![row]).or_else(original)
}
impl DeclarationReadSet{pub fn writes(&self,site:byond_dmb::dmb::ClassReferenceSite)->bool{self.version==4&&self.writes.as_ref().is_some_and(|writes|writes.contains(&site))}pub fn retained_bytes(&self)->usize{std::mem::size_of::<Self>()+(self.sites.capacity()+self.writes.as_ref().map_or(0,Vec::capacity))*std::mem::size_of::<byond_dmb::dmb::ClassReferenceSite>()+self.locals.capacity()*std::mem::size_of::<LocalRead>()+self.locals.iter().map(|read|read.owner.capacity()+read.name.capacity()).sum::<usize>()}}
#[derive(Clone,Serialize,Deserialize)]
enum ClassProperty {Initial(u8),Text,Maptext,Suffix,Direction,Layer,Geometry(u8),Flags(u64),DefiningList}
impl ClassProperty {
 fn assign(&self,row:&mut byond_dmb::dmb::Class,value:u64){use byond_dmb::dmb::ClassReferenceSite as Site;match self {Self::Initial(slot)=>[Site::Path,Site::Parent,Site::Name,Site::Description,Site::Icon,Site::IconState][*slot as usize].write(row,value as u32),Self::Text=>Site::Text.write(row,value as u32),Self::Maptext=>Site::MapText.write(row,value as u32),Self::Suffix=>Site::Suffix.write(row,value as u32),Self::Direction=>row.direction=value as u8,Self::Layer=>row.layer_bits=value as u32,Self::Geometry(slot)=>row.maptext_geometry[*slot as usize]=value as u16,Self::Flags(mask)=>row.flags=(row.flags&!mask)|(value&mask),Self::DefiningList=>Site::Declarations.write(row,value as u32)}}
}
#[derive(Serialize,Deserialize)]
enum Operation {Intern {bytes:Vec<u8>,id:u32},WriteProperty {property:ClassProperty,value:u64},AppendVariable(byond_dmb::dmb::Variable),AppendList(Vec<u32>),ExtendList {id:u32,words:Vec<u32>},SetFooter(u32),StaticId {name:String,id:u32}}
#[derive(Serialize,Deserialize)]
pub(super) struct Plan {witness:Witness,object:ObjectWitness,operations:Vec<Operation>,variable:Option<VariableRecipe>,property:Option<PropertyRecipe>,#[serde(default)] override_value:Option<OverrideRecipe>,#[serde(default)] reads:Option<DeclarationReadSet>}
/// Closed property writes preserve interning order but bind string/resource IDs
/// in the current image. They never inherit historical allocation prefixes.
#[derive(Serialize,Deserialize)]
struct PropertyRecipe {property:ClassProperty,value:PropertyValue,intern:Vec<Vec<u8>>}
#[derive(Serialize,Deserialize)]
enum PropertyValue {Scalar(u64),Text(Vec<u8>),Resource(String)}
fn property_recipe(property:&ClassProperty,value:u64,operations:&[Operation],snapshot:&Snapshot,dmb:&impl AssemblyImage)->Option<PropertyRecipe> {
 if snapshot.witness.allocation||operations.iter().any(|operation|!matches!(operation,Operation::Intern {..}|Operation::WriteProperty {..})){return None;}
 let intern=operations.iter().filter_map(|operation|match operation {Operation::Intern {bytes,..}=>Some(bytes.clone()),_=>None}).collect();
 let value=match property {
  ClassProperty::Initial(2|3|5)|ClassProperty::Text|ClassProperty::Maptext|ClassProperty::Suffix if value!=0xffff=>PropertyValue::Text(dmb.string_value(u32::try_from(value).ok()?).ok()??.to_vec()),
  ClassProperty::Initial(4) if value!=0xffff=>PropertyValue::Resource(snapshot.witness.resource.as_ref()?.0.clone()),
  ClassProperty::Initial(2|3|4|5)|ClassProperty::Text|ClassProperty::Maptext|ClassProperty::Suffix|ClassProperty::Direction|ClassProperty::Layer|ClassProperty::Geometry(_)|ClassProperty::Flags(_)=>PropertyValue::Scalar(value),
  _=>return None,
 };
 Some(PropertyRecipe {property:property.clone(),value,intern})
}
/// A closed assignment may target a user declaration shadowing a builtin.
/// Its variable slot is resolved by the existing declaration index each build.
#[derive(Serialize,Deserialize)]
struct OverrideRecipe {owner:Vec<u8>,name:String,flags:u32,declared_kind:u8,kind:u8,value:PropertyValue,intern:Vec<Vec<u8>>}
fn override_binding(image:&impl AssemblyImage,mut class:u32,name:&str)->Result<Option<(u32,u32,u8,Vec<u8>)>,String>{
 let mut seen=HashSet::new();while class!=0xffff&&seen.len()<256&&seen.insert(class){
  if let Some((variable,flags,kind))=observed_local_kind(image,class,name)?{let row=image.class(class as usize).map_err(|error|error.to_string())?;let path=image.string_value(row.path_string_id()).map_err(|error|error.to_string())?.ok_or("override owner path missing")?;return Ok(Some((variable,flags,kind,path.to_vec())));}
  class=image.class(class as usize).map_err(|error|error.to_string())?.parent_class_id();
 }Ok(None)
}
fn override_recipe(source:&str,class:u32,snapshot:&Snapshot,image:&impl AssemblyImage,operations:&[Operation])->Option<OverrideRecipe>{
 if snapshot.witness.allocation||image.variable_count()!=snapshot.witness.variables{return None;}
 let name=source.split_once('=')?.0.trim();let (variable,flags,declared_kind,owner)=override_binding(image,class,name).ok()??;if flags&3==1{return None;}
 let list=image.class(class as usize).ok()?.lists_and_procs[3];if list==0xffff{return None;}
 let (old,start)=snapshot.witness.initial_values?;if old!=0xffff&&old!=list{return None;}
 let words=image.list_range(list,start,image.list_len(list).ok()?).ok()?;
 if words.first().copied()!=Some(variable){return None;}
 let (value,len)=byond_dmb::operands::Value::decode(&words[1..]).ok()?;if words.len()!=len+1{return None;}
 let payload=if value.tag()==42{value.number_bits()?}else{value.id()};if encode_tagged_constant(value.tag(),payload)!=words[1..]{return None;}
 if operations.iter().any(|operation|!matches!(operation,Operation::Intern{..}|Operation::AppendList(_)|Operation::ExtendList{..})){return None;}
 // Only the observed destination list may change; unknown families stay exact.
 if operations.iter().any(|operation|match operation{Operation::ExtendList{id,..}=>*id!=list,Operation::AppendList(_)=>old!=0xffff||image.list_count()!=snapshot.witness.lists+1,_=>false}){return None;}
 let symbolic=match value.tag(){0=>PropertyValue::Scalar(value.id() as u64),42=>PropertyValue::Scalar(value.number_bits()? as u64),6=>PropertyValue::Text(image.string_value(value.id()).ok()??.to_vec()),12=>PropertyValue::Resource(snapshot.witness.resource.as_ref()?.0.clone()),_=>return None};
 let intern=operations.iter().filter_map(|operation|match operation{Operation::Intern{bytes,..}=>Some(bytes.clone()),_=>None}).collect();
 Some(OverrideRecipe{owner,name:name.to_owned(),flags,declared_kind,kind:value.tag(),value:symbolic,intern})
}
fn replay_override(recipe:&OverrideRecipe,class:u32,image:&mut impl AssemblyImage,strings:&mut StringIndex,resources:&HashMap<String,u32>)->Result<bool,String>{
 let Some((variable,flags,kind,owner))=override_binding(image,class,&recipe.name)?else{return Ok(false);};if owner!=recipe.owner||flags!=recipe.flags||flags&3==1||kind!=recipe.declared_kind{return Ok(false);}
 let resource=match &recipe.value{PropertyValue::Resource(path)=>match resources.get(path){Some(id)=>Some(*id),None=>return Ok(false)},_=>None};
 let list=image.class(class as usize).map_err(|error|error.to_string())?.lists_and_procs[3];
 if list!=0xffff{if let Err(error)=image.list_len(list){if member_source::is_required_source_error(&error){return Err(error.to_string());}return Ok(false);}}image.class_mut(class as usize).map_err(|error|error.to_string())?;
 for bytes in &recipe.intern{strings.intern_bytes(image,bytes)?;}
 let data=match &recipe.value{PropertyValue::Scalar(value)=>*value as u32,PropertyValue::Text(bytes)=>strings.intern_bytes(image,bytes)?,PropertyValue::Resource(_)=>resource.unwrap()};
 image.append_initial_value(class,variable,encode_tagged_constant(recipe.kind,data)).map_err(|error|error.to_string())?;Ok(true)
}
fn replay_property(recipe:&PropertyRecipe,class:u32,dmb:&mut impl AssemblyImage,strings:&mut StringIndex,resources:&HashMap<String,u32>)->Result<bool,String> {
 // Resolve fallible resource reads before applying any interning writes.
 let resource=match &recipe.value {PropertyValue::Resource(path)=>match resources.get(path){Some(id)=>Some(*id),None=>return Ok(false)},_=>None};
 // Materialize the sparse row before any logical writes. A corrupt addressed
 // class page must not leave interned strings behind when replay falls back.
 if dmb.class_mut(class as usize).is_err(){return Ok(false);}
 for bytes in &recipe.intern {strings.intern_bytes(dmb,bytes)?;}
 let value=match &recipe.value {PropertyValue::Scalar(value)=>*value,PropertyValue::Text(bytes)=>strings.intern_bytes(dmb,bytes)? as u64,PropertyValue::Resource(_)=>resource.unwrap() as u64};
 let Ok(row)=dmb.class_mut(class as usize)else{return Ok(false);};recipe.property.assign(row,value);Ok(true)
}
/// Allocation-independent writes for closed literal declarations. Destinations
/// are current owner/footer lists, never historical absolute row addresses.
#[derive(Serialize,Deserialize)]
struct VariableRecipe {name:Vec<u8>,kind:u8,value:u32,text:Option<Vec<u8>>,resource:Option<String>,flags:u32,static_name:Option<String>,dynamic:Option<String>,intern:Vec<Vec<u8>>}
fn variable_recipe(source:&str,class:u32,snapshot:&Snapshot,dmb:&impl AssemblyImage,metadata:Option<&TypeMetadataState>)->Option<VariableRecipe>{
 if !snapshot.witness.allocation||dmb.variable_count()!=snapshot.witness.variables+1{return None;}
 let row=dmb.variable(snapshot.witness.variables).ok()?;
 if !matches!(row.kind,0|6|12|42){return None;}
 let declaration=default_plans::declaration(source).ok()?;
 // Failed nonconst evaluation can emit a null placeholder plus dynamic work.
 // A closed recipe must never hide those side effects.
 let dynamic=if row.kind==0&&declaration.initial.as_deref().is_some_and(|value|value.trim()!="null") {
  if !declaration.initial.as_deref().is_some_and(closed_list){return None;}Some(declaration.dynamic.clone().ok()?)
 }else{None};
 let static_name=if declaration.is_static||declaration.is_const {
  let name=class_static_symbol(dmb,class,&declaration.name).ok()?;if metadata?.static_ids.get(&name).ok()??!=snapshot.witness.variables as u32{return None;}Some(name)
 }else{None};
 Some(VariableRecipe {name:dmb.string_value(row.name).ok()??.to_vec(),kind:row.kind,value:row.value,
 text:if row.kind==6 {Some(dmb.string_value(row.value).ok()??.to_vec())}else{None},
 resource:if row.kind==12 {Some(snapshot.witness.resource.as_ref()?.0.clone())}else{None},
 flags:(if declaration.is_const {3}else if declaration.is_static {1}else{0})|if declaration.is_tmp {4}else{0},static_name,dynamic,intern:Vec::new()})
}
fn replay_variable(recipe:&VariableRecipe,class:u32,dmb:&mut impl AssemblyImage,strings:&mut StringIndex,resources:&HashMap<String,u32>,mut metadata:Option<&mut TypeMetadataState>,pending:&mut Vec<PendingDynamic>)->Result<bool,String>{
 if recipe.static_name.is_some()&&metadata.is_none(){return Ok(false);}
 let defining=dmb.class(class as usize).map_err(|error|error.to_string())?.lists_and_procs[4];let footer=*dmb.variable_footer();
 if defining!=0xffff{if let Err(error)=dmb.list_len(defining){if member_source::is_required_source_error(&error){return Err(error.to_string());}return Ok(false);}}
 if recipe.static_name.is_some()&&footer!=0xffff{if let Err(error)=dmb.list_len(footer){if member_source::is_required_source_error(&error){return Err(error.to_string());}return Ok(false);}}
 let base=counts(dmb);let Some(variable)=(OwnedReference {table:OwnedTable::Variable,ordinal:0}).resolve(&base)else{return Ok(false);};
 if recipe.kind==6&&recipe.text.is_none(){return Ok(false);}
 let resource=if recipe.kind==12 {let Some(id)=recipe.resource.as_ref().and_then(|path|resources.get(path))else{return Ok(false);};Some(*id)}else{None};
 if recipe.dynamic.is_some()&&recipe.static_name.is_none()&&std::str::from_utf8(&recipe.name).is_err(){return Ok(false);}
 // Preserve every original intern, including intermediates produced before a
 // dynamic initializer was selected. Physical writes are otherwise redundant.
 for bytes in &recipe.intern {strings.intern_bytes(dmb,bytes)?;}
 let value=match recipe.kind {6=>strings.intern_bytes(dmb,recipe.text.as_ref().unwrap())?,12=>resource.unwrap(),_=>recipe.value};
 if let Some(expression)=&recipe.dynamic {
  let name=if let Some(name)=&recipe.static_name {name.clone()}else{let Some(name)=std::str::from_utf8(&recipe.name).ok()else{return Ok(false);};name.to_owned()};
  pending.push(PendingDynamic {owner:if recipe.static_name.is_some(){None}else{Some(class)},name:name.clone(),expression:expression.clone(),sized_array:false});
  if recipe.static_name.is_some(){metadata.as_deref_mut().unwrap().dynamic_static_scopes.insert(name,class)?;}
 }
 let name=strings.intern_bytes(dmb,&recipe.name)?;
 dmb.append_variable(Variable {kind:recipe.kind,value,name}).map_err(|error|error.to_string())?;
 if let Some(name)=&recipe.static_name {
  metadata.as_deref_mut().unwrap().static_ids.insert(name.clone(),variable)?;
  dmb.attach_variable_to_footer(variable,recipe.flags).map_err(|error|error.to_string())?;
 }
 dmb.attach_variable_to_owner(class,variable,recipe.flags).map_err(|error|error.to_string())?;
 Ok(true)
}
#[path="project_graph_msgpack_budget.rs"]
mod owner_budget;
#[path="declaration_member_source.rs"]
mod member_source;
pub(super) type OwnerMemberBytes=Arc<member_source::MemberSet>;
#[derive(Serialize,Deserialize)]
struct OwnerMetadata {
 version:u8,
 #[serde(deserialize_with="prefetch_rows")] ordered_keys:Vec<String>,#[serde(deserialize_with="prefetch_rows")] members:Vec<member_source::MemberLocator>,
 header:Option<dm_output::class_recipe::SymbolicClassRecipe>,
 output:Option<declaration_objects::OwnerOutput>,prefetch:Option<ClosedPrefetch>,
 #[serde(deserialize_with="prefetch_rows")] dependencies:Vec<Key>,
}
#[derive(Serialize)]
struct BorrowedOwnerMetadata<'a> {
 version:u8, ordered_keys:&'a [String],members:&'a [member_source::MemberLocator],
 header:Option<&'a dm_output::class_recipe::SymbolicClassRecipe>,
 output:Option<&'a declaration_objects::OwnerOutput>,prefetch:Option<&'a ClosedPrefetch>,
 dependencies:&'a [Key],
}
struct ReaderEpoch {context:Arc<OwnerArtifactContext>,stage:Arc<dm_store::ProducerStage>,inputs:usize,_lease:dm_work::retained_memory::AllocationReservation}
#[derive(Default)]
struct Cache {reader_epoch:Option<ReaderEpoch>,failed_member_trim:Option<(u64,usize,usize)>,member_trim_skips:usize,groups:HashMap<String,(OwnerMemberBytes,Option<Arc<dm_output::class_recipe::SymbolicClassRecipe>>,Option<Arc<declaration_objects::OwnerOutput>>,Option<ClosedPrefetch>,usize)>,group_bytes:usize,group_order:VecDeque<String>,group_absent:HashSet<String>,group_absent_context:Option<std::sync::Weak<OwnerArtifactContext>>,group_demand_reads:usize,group_demand_hits:usize,root:Option<std::path::PathBuf>,store:Option<Store>,packed:Option<dm_store::PackedRecords>,rows:HashMap<String,(Arc<Plan>,usize)>,order:VecDeque<String>,missing:HashSet<String>,bytes:usize,pending:Vec<(String,Vec<u8>)>,pending_bytes:usize,hits:usize,misses:usize,declines:[usize;6],pressure_drops:usize,window_drops:usize,miss_absent:usize,miss_authority:usize}
#[derive(Clone,Serialize,Deserialize)]
struct ClosedPrefetch {version:u8,root:String,#[serde(deserialize_with="prefetch_rows")] families:Vec<u8>,#[serde(deserialize_with="prefetch_rows")] resources:Vec<String>}
fn prefetch_rows<'de,D:serde::Deserializer<'de>,T:Deserialize<'de>>(decoder:D)->Result<Vec<T>,D::Error>{
 struct Rows<T>(std::marker::PhantomData<T>);
 impl<'de,T:Deserialize<'de>> serde::de::Visitor<'de> for Rows<T>{type Value=Vec<T>;fn expecting(&self,f:&mut std::fmt::Formatter)->std::fmt::Result{f.write_str("bounded prefetch observations")}fn visit_seq<A:serde::de::SeqAccess<'de>>(self,mut rows:A)->Result<Vec<T>,A::Error>{let mut result=Vec::new();while let Some(row)=rows.next_element()?{if result.len()>=4096{return Err(serde::de::Error::custom("prefetch observation limit"));}result.push(row);}Ok(result)}}
 decoder.deserialize_seq(Rows(std::marker::PhantomData))
}
impl ClosedPrefetch {
 fn charge(&self)->usize{self.root.capacity()+self.families.capacity()+self.resources.capacity()*std::mem::size_of::<String>()+self.resources.iter().map(String::capacity).sum::<usize>()+std::mem::size_of::<Self>()}
 fn accepts(&self,keys:&[String],resources:&HashMap<String,u32>)->bool {
  self.version==1&&self.charge()<=64*1024&&self.root==owner_key(keys)&&self.families.len()==keys.len()&&self.families.iter().all(|kind|matches!(kind,1..=3))&&self.resources.iter().all(|name|resources.contains_key(name))
 }
}
fn closed_prefetch(expected:&[String],plans:&HashMap<String,Arc<Plan>>)->Option<ClosedPrefetch>{
 if expected.len()>4096{return None;}
 let mut families=Vec::with_capacity(expected.len());let mut resources=BTreeSet::new();let mut charge=expected.len();
 for key in expected {let plan=plans.get(key)?;if plan.object.semantic_identity!=*key{return None;}
  let (family,resource)=if let Some(value)=&plan.variable{(1,value.resource.as_ref())}else if let Some(value)=&plan.override_value{(2,match &value.value{PropertyValue::Resource(name)=>Some(name),_=>None})}else if let Some(value)=&plan.property{(3,match &value.value{PropertyValue::Resource(name)=>Some(name),_=>None})}else{return None;};
  families.push(family);if let Some(name)=resource{if !resources.contains(name){charge=charge.saturating_add(name.len()+64);if charge>64*1024{return None;}resources.insert(name.clone());}}
 }
 Some(ClosedPrefetch{version:1,root:owner_key(expected),families,resources:resources.into_iter().collect()})
}
fn encode_owner<T:Serialize>(value:&T,named:bool)->Result<Vec<u8>,rmp_serde::encode::Error> {
 let mut sink=dm_store::BoundedBytes::new(1024*1024);
 if named {value.serialize(&mut rmp_serde::Serializer::new(&mut sink).with_struct_map())?;}
 else {value.serialize(&mut rmp_serde::Serializer::new(&mut sink))?;}
 Ok(sink.into_inner())
}
fn cache()->&'static Mutex<Cache>{static CACHE:OnceLock<Mutex<Cache>>=OnceLock::new();CACHE.get_or_init(||Mutex::new(Cache::default()))}
pub(super) use super::declaration_source::operation_key as key;
fn owner(dmb:&impl AssemblyImage,id:u32)->Option<String>{String::from_utf8(dmb.string_value(dmb.class(id as usize).ok()?.path_string_id()).ok()??.to_vec()).ok()}
fn resource(source:&str,resources:&HashMap<String,u32>)->Option<(String,u32)>{let(name,value)=source.split_once('=')?;if name.trim()!="icon"&&!name.trim().starts_with("var/"){return None;}let path=value.trim().strip_prefix('\'')?.strip_suffix('\'')?.replace('\\',"/");Some((path.clone(),*resources.get(&path)?))}
pub(super) use super::declaration_source::{numeric,closed_arithmetic,closed_expression,closed_list,closed_producer_source,literal_scalar,literal,eligible_variable,eligible};
fn flush_locked(cache:&mut Cache){if cache.pending.is_empty(){return;}if let Some(store)=&cache.packed {if !matches!(store.write_many(&cache.pending,None),Ok(dm_store::Commit::Applied)){return;}}cache.pending.clear();cache.pending_bytes=0;}
pub(super) fn flush(){let mut cache=cache().lock().unwrap_or_else(|error|error.into_inner());cache.reader_epoch=None;flush_locked(&mut cache);}
pub(super) fn bind(root:&Path){let mut cache=cache().lock().unwrap_or_else(|error|error.into_inner());cache.reader_epoch=None;if cache.root.as_deref()==Some(root){return;}flush_locked(&mut cache);let store=crate::cache_store::open(root.join("declaration-operations.redb")).ok();let packed=store.clone().and_then(|store|dm_store::PackedRecords::new(store,format!("{NAMESPACE}-packed-v1")).ok());*cache=Cache {root:Some(root.to_owned()),store,packed,..Default::default()};}
fn retain(cache:&mut Cache,key:String,plan:Arc<Plan>,size:usize){
 if size>LIMIT{return;}let existing=cache.rows.remove(&key);let mut queued=existing.is_some();if let Some((_,old))=&existing {cache.bytes=cache.bytes.saturating_sub(*old);}
 while cache.bytes.saturating_add(size)>LIMIT {let Some(old)=cache.order.pop_front()else{break;};if old==key {queued=false;}if let Some((_,charge))=cache.rows.remove(&old){cache.bytes=cache.bytes.saturating_sub(charge);}}
 if !queued{cache.order.push_back(key.clone());}cache.bytes+=size;cache.missing.remove(&key);cache.rows.insert(key,(plan,size));
}
struct PrefetchedOwner {
 context:Arc<OwnerArtifactContext>,members:OwnerMemberBytes,
 header:Option<Arc<dm_output::class_recipe::SymbolicClassRecipe>>,output:Option<Arc<declaration_objects::OwnerOutput>>,proof:Option<ClosedPrefetch>,
 _lease:Arc<dm_work::retained_memory::AllocationReservation>,charge:usize,
}
#[derive(Default)] struct OwnerHandoff {context:Option<Arc<OwnerArtifactContext>>,rows:HashMap<String,PrefetchedOwner>,bytes:usize,hits:usize,misses:usize,declines:[usize;6],pressure_drops:usize,window_drops:usize,miss_absent:usize,miss_authority:usize}
thread_local!{static OWNER_HANDOFF:std::cell::RefCell<OwnerHandoff>=std::cell::RefCell::new(Default::default());}
fn handoff_owner(key:&str,members:&OwnerMemberBytes,header:&Option<Arc<dm_output::class_recipe::SymbolicClassRecipe>>,output:&mut Option<Arc<declaration_objects::OwnerOutput>>,proof:&Option<ClosedPrefetch>,charge:usize){
 OWNER_HANDOFF.with(|handoff|{let mut handoff=handoff.borrow_mut();let Some(context)=handoff.context.clone()else{return;};
  let decline=if handoff.rows.len()>=32{Some(1)}else if handoff.rows.contains_key(key){Some(2)}else if !members.bound_to(&context.records){Some(3)}else{None};
  if let Some(reason)=decline{handoff.declines[reason]+=1;return;}
  let charge=charge.saturating_add(proof.as_ref().map_or(0,ClosedPrefetch::charge)).saturating_add(header.as_ref().map_or(0,|row|row.resident_bytes())).saturating_add(output.as_ref().map_or(0,|row|queued_output_bytes(row,context.records.store()))).saturating_add(key.len()+512);
  if handoff.bytes.saturating_add(charge)>LIMIT{handoff.declines[4]+=1;return;}
  let Some(lease)=publication_account().try_reserve(charge,LIMIT)else{handoff.declines[5]+=1;return;};
  let lease=Arc::new(lease);
  // Attach before sharing the fresh output Arc; its lease follows activation
  // and every escaped output; dropping the optional handoff cannot uncharge it.
  if let Some(row)=output.as_mut(){Arc::make_mut(row).publication_lease=Some(lease.clone());}
  handoff.bytes+=charge;handoff.rows.insert(key.to_owned(),PrefetchedOwner{context,members:members.clone(),header:header.clone(),output:output.clone(),proof:proof.clone(),_lease:lease,charge});
 });
}
fn discard_owner_handoff(){OWNER_HANDOFF.with(|handoff|{let mut handoff=handoff.borrow_mut();let dropped=handoff.rows.len();handoff.pressure_drops+=dropped;handoff.rows=HashMap::new();handoff.bytes=0;});member_sources_released();}
#[derive(Default)] struct PrefetchPhases{active:bool,seconds:[f64;11],calls:[u64;11]}
thread_local!{static PREFETCH_PHASES:std::cell::RefCell<PrefetchPhases>=std::cell::RefCell::new(Default::default());}
#[derive(Default)] struct OwnerFinishPhases{seconds:[f64;3],calls:[u64;3]}
thread_local!{static OWNER_FINISH_PHASES:std::cell::RefCell<OwnerFinishPhases>=std::cell::RefCell::new(Default::default());}
struct OwnerFinishPhase{kind:usize,start:Option<std::time::Instant>}
impl OwnerFinishPhase{fn new(kind:usize)->Self{Self{kind,start:std::env::var_os("DM_BUILD_TRACE").is_some().then(std::time::Instant::now)}}}
impl Drop for OwnerFinishPhase{fn drop(&mut self){if let Some(start)=self.start{OWNER_FINISH_PHASES.with(|p|{let mut p=p.borrow_mut();p.seconds[self.kind]+=start.elapsed().as_secs_f64();p.calls[self.kind]+=1;});}}}
fn owner_finish_phase_report()->String{OWNER_FINISH_PHASES.with(|p|{let p=p.borrow();["finish_reserve","finish_encode","finish_commit"].iter().enumerate().map(|(i,name)|format!("{name}={:.3}s/{}",p.seconds[i],p.calls[i])).collect::<Vec<_>>().join(" ")})}
struct PrefetchPhase{kind:usize,start:Option<std::time::Instant>}
impl PrefetchPhase{fn new(kind:usize)->Self{Self{kind,start:PREFETCH_PHASES.with(|p|p.borrow().active.then(std::time::Instant::now))}}}
impl Drop for PrefetchPhase{fn drop(&mut self){if let Some(start)=self.start{PREFETCH_PHASES.with(|p|{let mut p=p.borrow_mut();p.seconds[self.kind]+=start.elapsed().as_secs_f64();p.calls[self.kind]+=1;});}}}
struct PrefetchTrace;
impl Drop for PrefetchTrace{fn drop(&mut self){PREFETCH_PHASES.with(|p|p.borrow_mut().active=false);}}
fn prefetch_phase_report()->String{PREFETCH_PHASES.with(|p|{let p=p.borrow();["selector_read","metadata_read","digest_checks","selection_handoff","decode_validate","member_prepare","finish_total","payload_bind","member_handoff","cache_admit","publication_drain"].iter().enumerate().map(|(i,name)|format!("{name}={:.3}s/{}",p.seconds[i],p.calls[i])).collect::<Vec<_>>().join(" ")})}
pub(super) fn prefetch(plans:&[Arc<default_plans::OwnerDeclarationPlan>],context:Option<&Arc<OwnerArtifactContext>>)->Result<(),String> {
 let diagnostic_trace=std::env::var_os("DM_BUILD_TRACE").is_some();
 PREFETCH_PHASES.with(|p|p.borrow_mut().active=diagnostic_trace);let _diagnostic=PrefetchTrace;
 {
  let _phase=PrefetchPhase::new(10);
  // Keep unrelated pending owners in their bounded publication cohort. A
  // requested group must be visible before its selector is read, and changing
  // explicit contexts must finish the previous context's cohort first.
  let flush=OWNER_PUBLICATIONS.with(|queue|{
   let queue=queue.borrow();
   queue.rows.iter().any(|row|context.is_none_or(|current|!Arc::ptr_eq(current,&row.context)))
    ||plans.iter().filter(|plan|!plan.operation_keys.is_empty()).any(|plan|{
     let digest=owner_key_hash(&plan.operation_keys).finalize();
     let mut group=[0u8;64];
     const HEX:&[u8;16]=b"0123456789abcdef";
     for(at,byte)in digest.iter().enumerate(){group[at*2]=HEX[(byte>>4)as usize];group[at*2+1]=HEX[(byte&15)as usize];}
     queue.rows.iter().any(|row|row.group.as_bytes()==group)
    })
  });
  if flush{flush_owner_publications()?;}
 }
 let packed_before=context.map(|context|context.records.read_stats());
 OWNER_HANDOFF.with(|handoff|{let mut handoff=handoff.borrow_mut();let dropped=handoff.rows.len();handoff.window_drops+=dropped;handoff.rows=HashMap::new();handoff.bytes=0;handoff.context=context.cloned();});

 let _timing=declaration_objects::timing(9);
 let trace=std::env::var_os("DM_BUILD_TRACE").is_some();let started=std::time::Instant::now();
 if trace{eprintln!("DM_BUILD_TRACE operation prefetch start: owners={} members={}",plans.len(),plans.iter().map(|plan|plan.operation_keys.len()).sum::<usize>());}
 let mut cache=cache().lock().unwrap_or_else(|error|error.into_inner());if cache.reader_epoch.as_ref().is_some_and(|epoch|context.is_none_or(|current|!Arc::ptr_eq(current,&epoch.context))){cache.reader_epoch=None;}let Some(store)=cache.store.clone()else{OWNER_HANDOFF.with(|handoff|handoff.borrow_mut().context=None);return Ok(());};let packed=cache.packed.clone();
 // Absence hints live only for this bounded prefetch/consumption window. They
 // never authorize output and are renewed on the next authoritative read.
 cache.group_absent.clear();
 let owners:Vec<_>=plans.iter().map(|plan|&plan.operation_keys).collect();
 let group_keys:Vec<_>=owners.iter().map(|keys|owner_key(keys)).collect();
 if let Some(context)=context {
  // Visit every current compact selector, including resident hits: the complete
  // generation must own current selections before releasing its prior root.
  let current:Vec<_>=group_keys.iter().zip(&owners).filter(|(_,keys)|!keys.is_empty()).map(|(key,_)|key.clone()).collect();
  let result=read_owner_groups(&mut cache,context,&current);
  OWNER_HANDOFF.with(|handoff|handoff.borrow_mut().context=None);
  result?;
 }
 let grouped_keys:HashSet<_>=group_keys.iter().filter_map(|key|cache.groups.get(key)).flat_map(|(plans,_,_,_,_)|plans.keys().cloned()).collect();
 let keys:Vec<_>=owners.iter().flat_map(|keys|keys.iter().map(|key|Key::new(NAMESPACE,key.clone()))).filter(|key|!grouped_keys.contains(&key.name)&&!cache.rows.contains_key(&key.name)&&!cache.missing.contains(&key.name)).collect();
 for batch in keys.chunks(4096){default_plans::read_named_stage(packed.as_ref(),&store,batch,64*1024,4*1024*1024,&mut |key,bytes|{if let Some(bytes)=bytes {if let Some(plan)=decode_plan(&bytes){retain(&mut cache,key.name.clone(),Arc::new(plan),bytes.len()*2+key.name.len()+128);return;}}if cache.missing.len()<16_384 {cache.missing.insert(key.name.clone());}});}
 if trace{OWNER_HANDOFF.with(|handoff|{let h=handoff.borrow();eprintln!("DM_BUILD_TRACE operation prefetch complete: owners={} groups={} elapsed={:.3}s handoff_hits={} handoff_misses={} handoff_declines_no_output={} handoff_declines_count={} handoff_declines_duplicate={} handoff_declines_store={} handoff_declines_bytes={} handoff_declines_admission={} handoff_pressure_drops={} handoff_window_drops={} handoff_miss_absent={} handoff_miss_authority={} durable_demand_reads={} durable_demand_hits={}",plans.len(),group_keys.len(),started.elapsed().as_secs_f64(),h.hits,h.misses,h.declines[0],h.declines[1],h.declines[2],h.declines[3],h.declines[4],h.declines[5],h.pressure_drops,h.window_drops,h.miss_absent,h.miss_authority,cache.group_demand_reads,cache.group_demand_hits);});}
 if trace{
  eprintln!("DM_BUILD_TRACE operation prefetch subphases cumulative: {} {}",prefetch_phase_report(),owner_finish_phase_report());
  if let(Some(before),Some(context))=(packed_before,context){let after=context.records.read_stats();
   eprintln!("DM_BUILD_TRACE operation prefetch packed delta: calls={} records={} pages={} cached_pages={} decoded_hits={} decoded_bytes={} physical_bytes={} requested_bytes={} locator={:.3}s read={:.3}s verification={:.3}s",after.calls.saturating_sub(before.calls),after.records.saturating_sub(before.records),after.pages.saturating_sub(before.pages),after.cached_pages.saturating_sub(before.cached_pages),after.decoded_hits.saturating_sub(before.decoded_hits),after.decoded_bytes.saturating_sub(before.decoded_bytes),after.physical_bytes.saturating_sub(before.physical_bytes),after.requested_bytes.saturating_sub(before.requested_bytes),after.locator_ns.saturating_sub(before.locator_ns) as f64/1e9,after.read_ns.saturating_sub(before.read_ns) as f64/1e9,after.verification_ns.saturating_sub(before.verification_ns) as f64/1e9);
  }
 }
 Ok(())
}
fn read_owner_groups(cache:&mut Cache,context:&Arc<OwnerArtifactContext>,keys:&[String])->Result<(),String> {
 match context.seal_publications(){Ok(())=>{},Err(error)if member_source::is_required_source_error(&error)=>return Err(error.to_string()),Err(error)=>eprintln!("DM_STORE owner selector publication fallback: {error}")};
 // The existing1MiB transport guard recursively splits oversized cohorts.
 for batch in keys.chunks(32){read_modern_owner_window(cache,&context.records,context,batch)?;}Ok(())
}
// Release only optional cache references on pressure. Escaped source/payload
// leases remain charged and can still force the conservative derivation path.
/// Release one optional lookahead facade only when its two Arc owners are
/// exactly this cache entry and this handoff row. Escaped sources stay leased.
fn release_one_handoff_source(cache:&mut Cache)->bool{
 let count=cache.group_order.len();let mut retained=0usize;
 for _ in 0..count{
  let Some(key)=cache.group_order.pop_front()else{break;};
  let released=cache.groups.get(&key).is_some_and(|(members,_,_,_,_)|{
   if Arc::strong_count(members)!=2{return false;}
   OWNER_HANDOFF.with(|handoff|{
    let mut handoff=handoff.borrow_mut();
    let exact=handoff.rows.get(&key).is_some_and(|row|Arc::ptr_eq(members,&row.members)&&members.bound_to(&row.context.records)&&handoff.context.as_ref().is_some_and(|context|Arc::ptr_eq(context,&row.context)));
    if !exact{return false;}
    let row=handoff.rows.remove(&key).expect("checked exact handoff source");
    handoff.bytes=handoff.bytes.saturating_sub(row.charge);handoff.pressure_drops+=1;drop(row);true
   })
  });
  if released{
   if let Some((_,_,_,_,charge))=cache.groups.remove(&key){cache.group_bytes=cache.group_bytes.saturating_sub(charge);}
   cache.group_order.rotate_right(retained);member_sources_released();return true;
  }
  if cache.groups.contains_key(&key){cache.group_order.push_back(key);retained+=1;}
 }
 cache.group_order.rotate_right(retained);false
}
fn reserve_owner_scratch(cache:&mut Cache,bytes:usize)->std::io::Result<dm_work::retained_memory::AllocationReservation>{
 loop{match member_source::reserve_scratch(bytes){Ok(lease)=>return Ok(lease),Err(error)if error.kind()==std::io::ErrorKind::Unsupported&&!member_source::is_required_source_error(&error)=>{
  // Preserve immediately consumable receipts while unrelated cache-only
  // sources can release workspace. Escaped owners remain protected as well.
  let count=cache.group_order.len();let mut evicted=false;let mut retained=0usize;
  for _ in 0..count{
   let Some(key)=cache.group_order.pop_front()else{break;};
   if cache.groups.get(&key).is_some_and(|(members,_,_,_,_)|Arc::strong_count(members)==1){
    if let Some((_,_,_,_,charge))={member_sources_released();cache.groups.remove(&key)}{cache.group_bytes=cache.group_bytes.saturating_sub(charge);}
    evicted=true;break;
   }else if cache.groups.contains_key(&key){cache.group_order.push_back(key);retained+=1;}
  }
  cache.group_order.rotate_right(retained);
  if evicted{continue;}
  if cache.reader_epoch.take().is_some(){continue;}
  if release_one_handoff_source(cache){continue;}
  if OWNER_HANDOFF.with(|handoff|!handoff.borrow().rows.is_empty()){discard_owner_handoff();continue;}
  return Err(error);
 },Err(error)=>return Err(error)}}
}
struct PendingMemberGroup {
 key:String,value:OwnerMetadata,prepared:member_source::PreparedMemberSet,charge:usize,
 _decode:dm_work::retained_memory::AllocationReservation,
}
fn finish_member_groups(cache:&mut Cache,pending:&mut Vec<PendingMemberGroup>,pages:&mut usize)->Result<(),String>{
 if pending.is_empty(){return Ok(());}
 let _phase=PrefetchPhase::new(6);
 let mut metadata=Vec::with_capacity(pending.len());let mut prepared=Vec::with_capacity(pending.len());
 for row in std::mem::take(pending){let PendingMemberGroup{key,value,prepared:source,charge,_decode}=row;metadata.push((key,value,charge,_decode));prepared.push(source);}
 let source_store=prepared.first().map(|source|source.source_store().clone());
 if let Some(store)=source_store{let mut ranges:Vec<_>=metadata.iter_mut().filter_map(|(_,value,_,_)|value.output.as_mut().map(|output|&mut output.physical)).collect();match {let _phase=PrefetchPhase::new(7);dm_output::wire_image::PhysicalRange::bind_payload_sources_many(&mut ranges,&store)}{Ok(())=>{},Err(error)if error.kind()==std::io::ErrorKind::Unsupported&&!member_source::is_required_source_error(&error)=>{*pages=0;return Ok(());},Err(error)=>return Err(format!("owner output payload sources: {error}"))};}
 let members=match {let _phase=PrefetchPhase::new(8);member_source::MemberSet::finish_many(prepared)}{Ok(members)=>members,Err(error)if error.kind()==std::io::ErrorKind::Unsupported&&!member_source::is_required_source_error(&error)=>{*pages=0;return Ok(());},Err(error)=>return Err(format!("owner member source: {error}"))};
 if members.len()!=metadata.len(){return Err("owner member cohort extent mismatch".into());}
 let _cache_phase=PrefetchPhase::new(9);
 for ((key,value,charge,_decode),members) in metadata.into_iter().zip(members){
  let charge=charge.saturating_add(members.resident_bytes());
  let members=Arc::new(members);let header=value.header.map(Arc::new);let mut output=value.output.map(Arc::new);
  handoff_owner(&key,&members,&header,&mut output,&value.prefetch,charge);
  retain_group(cache,key,members,header,output,value.prefetch,charge);
 }
 *pages=0;Ok(())
}
fn reserve_member_cohort_scratch(cache:&mut Cache,pending:&mut Vec<PendingMemberGroup>,pages:&mut usize,bytes:usize)->Result<Option<dm_work::retained_memory::AllocationReservation>,String>{
 // Finish private decoded/wire reservations before considering eviction of
 // already accepted current-window handles. No source errors are deferred.
 match member_source::reserve_scratch(bytes){Ok(lease)=>Ok(Some(lease)),Err(error)if error.kind()==std::io::ErrorKind::Unsupported&&!member_source::is_required_source_error(&error)=>{
  if !pending.is_empty(){finish_member_groups(cache,pending,pages)?;}
  match reserve_owner_scratch(cache,bytes){Ok(lease)=>Ok(Some(lease)),Err(error)if error.kind()==std::io::ErrorKind::Unsupported&&!member_source::is_required_source_error(&error)=>Ok(None),Err(error)=>Err(error.to_string())}
 },Err(error)=>Err(error.to_string())}
}
// Read-only source stages can span a small actual-context epoch. Every read
// still witnesses the current HEAD and retains its exact closure before decode.
// Accepted member cohorts contain at most64 page keys per input owner:32
// inputs therefore add at most2112 named members, below the8192 stage bound.
fn reader_epoch_stage(cache:&mut Cache,records:&dm_store::PackedRecords,context:&Arc<OwnerArtifactContext>,keys:&[String])->Result<Arc<dm_store::ProducerStage>,String>{
 let namespace=records.locator_key("__probe").namespace;
 let allowance=keys.len().saturating_mul(66).saturating_mul(namespace.len().saturating_mul(6).saturating_add(80*6+512));
 let bounded=keys.len()<=32&&keys.iter().all(|key|key.len()<=80)&&namespace.len()<=256&&allowance<=4*1024*1024
  &&namespace==context.records.locator_key("__probe").namespace&&records.store().same_store(context.records.store());
 let reusable=bounded&&cache.reader_epoch.as_ref().is_some_and(|epoch|
  Arc::ptr_eq(&epoch.context,context)&&epoch.stage.same_store(records.store())
  &&epoch.inputs.saturating_add(keys.len())<=32&&epoch.stage.owned_member_count()<2048
  &&epoch.stage.retained_bytes().saturating_add(allowance)<=4*1024*1024);
 if reusable{let epoch=cache.reader_epoch.as_mut().unwrap();epoch.inputs+=keys.len();return Ok(Arc::clone(&epoch.stage));}
 cache.reader_epoch=None;
 let stage=Arc::new(records.store().begin_producer_stage(None).map_err(|error|error.to_string())?);
 if bounded{
  let account=Arc::new(dm_work::retained_memory::AllocationAccount::default());
  if let Some(lease)=account.try_reserve(std::mem::size_of::<ReaderEpoch>()+256,1024){
   cache.reader_epoch=Some(ReaderEpoch{context:Arc::clone(context),stage:Arc::clone(&stage),inputs:keys.len(),_lease:lease});
  }
 }
 Ok(stage)
}
fn read_modern_owner_window(cache:&mut Cache,records:&dm_store::PackedRecords,context:&Arc<OwnerArtifactContext>,keys:&[String])->Result<(),String> {
 if !cache.group_absent_context.as_ref().and_then(std::sync::Weak::upgrade).is_some_and(|observed|Arc::ptr_eq(&observed,context)){cache.group_absent.clear();cache.group_absent_context=Some(Arc::downgrade(context));}
 let transport=match reserve_owner_scratch(cache,1024*1024){Ok(lease)=>lease,Err(error)if error.kind()==std::io::ErrorKind::Unsupported=>return Ok(()),Err(error)=>return Err(error.to_string())};
 let stage=reader_epoch_stage(cache,records,context,keys)?;
 let rows=match {let _phase=PrefetchPhase::new(0);records.read_many_owned_receipts(keys,1024*1024,1024*1024,&stage,None)} {
  Ok(rows)=>rows,
  Err(error)if error.kind()==std::io::ErrorKind::InvalidInput&&keys.len()>1=>{
   drop(stage);drop(transport);let middle=keys.len()/2;read_modern_owner_window(cache,records,context,&keys[..middle])?;
   return read_modern_owner_window(cache,records,context,&keys[middle..]);
  },Err(error)=>return Err(format!("owner metadata source: {error}")),
 };
 if rows.len()!=keys.len(){return Err("owner metadata source extent".into());}
 let mut selected=Vec::new();
 for (key,row) in keys.iter().zip(rows) {
  let Some((bytes,receipt))=row else{if let Some((_,_,_,_,charge))={member_sources_released();cache.groups.remove(key)}{cache.group_bytes=cache.group_bytes.saturating_sub(charge);}cache.group_absent.insert(key.clone());continue;};
  // Observed presence revokes an earlier absent hint even if decode admission declines.
  cache.group_absent.remove(key);
  let root=std::str::from_utf8(&bytes).map_err(|e|e.to_string())?;
  if !root.strip_prefix("owner-metadata:").is_some_and(|sha|sha.len()==64&&sha.bytes().all(|b|b.is_ascii_digit()||(b'a'..=b'f').contains(&b))){return Err("owner metadata selector malformed".into());}
  selected.push((key,root.to_owned(),receipt));
 }
 let names:Vec<_>=selected.iter().map(|(_,root,_)|root.clone()).collect();
 let metadata=match {let _phase=PrefetchPhase::new(1);records.read_many_owned_receipts(&names,1024*1024,1024*1024,&stage,None)}{Ok(rows)=>rows,Err(error)if error.kind()==std::io::ErrorKind::InvalidInput&&keys.len()>1=>{drop(stage);drop(transport);drop(selected);drop(names);let middle=keys.len()/2;read_modern_owner_window(cache,records,context,&keys[..middle])?;return read_modern_owner_window(cache,records,context,&keys[middle..]);},Err(error)=>return Err(error.to_string())};
 if metadata.len()!=selected.len(){return Err("owner metadata extent mismatch".into());}
 // Existing owned receipts retain both source heads before selection handoff.
 // Verify the actual immutable metadata digest before recording current roots.
 let mut selections=Vec::new();
 let digest_phase=PrefetchPhase::new(2);
 for ((key,root,selector),row) in selected.iter().zip(&metadata){
  let Some((bytes,result))=row else{return Err("owned owner metadata missing".into());};
  if format!("owner-metadata:{:x}",Sha256::digest(bytes))!=*root{return Err("owner metadata payload digest".into());}
  selections.push((key.as_str(),root.as_str(),selector,result));
 }
 drop(digest_phase);
 {let _phase=PrefetchPhase::new(3);context.select_many(&selections).map_err(|e|e.to_string())?;}drop(selections);
 let mut pending_members=Vec::new();let mut pending_pages=0usize;
 for ((key,_root,_selector),row) in selected.into_iter().zip(metadata) {
  let Some((bytes,receipt))=row else{return Err("owned owner metadata missing".into());};
  let decode_phase=PrefetchPhase::new(4);
  let (allowance,scaffolding)=owner_budget::owner_allocation_bound(&bytes).map_err(|e|e.to_string())?.ok_or("owner metadata framing unsupported")?;
  if allowance>4*1024*1024{continue;}
  let Some(scratch)=reserve_member_cohort_scratch(cache,&mut pending_members,&mut pending_pages,allowance.saturating_add(scaffolding))?else{continue;};
  let mut value:OwnerMetadata=rmp_serde::from_slice(&bytes).map_err(|e|format!("owner metadata decode: {e}"))?;
  let expected=&value.ordered_keys;let member_keys:HashSet<_>=value.members.iter().map(|row|row.key()).collect();let expected_keys:HashSet<_>=expected.iter().map(String::as_str).collect();
  if value.version!=3||value.dependencies.len()>4096||value.dependencies.windows(2).any(|keys|keys[0]>=keys[1])||expected.len()>4096||member_keys!=expected_keys||member_keys.len()!=value.members.len()||owner_key(expected)!=*key
    ||value.header.as_ref().is_some_and(|row|!row.valid())||value.output.as_ref().is_some_and(|row|!row.recipe.valid()){
   return Err("owner metadata source identity mismatch".into());
  }
  drop(decode_phase);
  let prepare_phase=PrefetchPhase::new(5);
  let Some(future)=reserve_member_cohort_scratch(cache,&mut pending_members,&mut pending_pages,member_source::MemberSet::metadata_reservation_bound(&value.members).saturating_add(64*1024))?else{continue;};
  // Transfer the whole admitted metadata/witness frontier into the escaped
  // source; no drop/reacquire gap and no second reservation during allocation.
  let prepared=match member_source::MemberSet::prepare_admitted(records.clone(),Arc::clone(&stage),std::mem::take(&mut value.members),future) {
   Ok(members)=>members.with_parent(&receipt).map_err(|error|format!("owner member parent source: {error}"))?,
   Err(error)if error.kind()==std::io::ErrorKind::Unsupported&&!member_source::is_required_source_error(&error)=>continue,
   Err(error)=>return Err(format!("owner member source: {error}")),
  };
  drop(prepare_phase);
  if pending_members.len()>=32||pending_pages.saturating_add(prepared.page_count())>64{finish_member_groups(cache,&mut pending_members,&mut pending_pages)?;}
  pending_pages+=prepared.page_count();
  pending_members.push(PendingMemberGroup{key:key.clone(),value,prepared,charge:bytes.len().saturating_mul(2),_decode:scratch});
 }
 finish_member_groups(cache,&mut pending_members,&mut pending_pages)?;
 Ok(())
}

/// Speculative default preparation may be omitted only when every authored
/// member has an authenticated, dependency-free operation recipe. Emission
/// still resolves current bindings and validates the recipe before applying it.
pub(super) fn closed_prefetch_candidates(plans:&[Arc<default_plans::OwnerDeclarationPlan>],resources:&HashMap<String,u32>)->Vec<bool> {
 let cache=cache().lock().unwrap_or_else(|error|error.into_inner());
 plans.iter().map(|plan| {
  let keys=&plan.operation_keys;
  if keys.is_empty(){return false;}
  let group=owner_key(&keys);
  if let Some((_,_,_,Some(observation),_))=cache.groups.get(&group){if observation.accepts(keys,resources){return true;}}
  if let Some((members,_,Some(output),_,_))=cache.groups.get(&group) {
   // This independently validated closed output proof is checked again by the
   // consuming projector. Prefetch need not hydrate redundant member plans.
   return keys.iter().all(|key|members.contains_key(key))&&output.resources.iter().all(|(name,_)|resources.contains_key(name));
  }
  keys.iter().all(|key|cache.groups.get(&group).and_then(|(members,_,_,_,_)|members.resident_get(key)).and_then(|bytes|decode_member(key,&bytes[..]))
   .or_else(||cache.rows.get(key).map(|(plan,_)|Arc::clone(plan))).is_some_and(|plan|plan.object.semantic_identity==*key&&closed_owner_plan(&plan,resources)))
 }).collect()
}
/// Actual captured recipe family/resource closure, owned by the authenticated
/// ordered member metadata head. This schedules/certifies only the same closed
/// family check; applying operations still validates their current read guards.
/// Runtime receipt retains the exact accepted modern member source and its proof lease.
pub(super) struct OwnedClosedPrefetch {source:OwnerMemberBytes,proof:ClosedPrefetch,_lease:dm_work::retained_memory::AllocationReservation}
impl OwnedClosedPrefetch {
 fn new(source:&OwnerMemberBytes,proof:&ClosedPrefetch)->Option<Arc<Self>> {
  source.ownership()?;
  let lease=member_source::reserve_scratch(proof.charge().saturating_add(std::mem::size_of::<Self>()+64)).ok()?;
  Some(Arc::new(Self{source:Arc::clone(source),proof:proof.clone(),_lease:lease}))
 }
 pub(super) fn accepts(&self,source:&OwnerMemberBytes,keys:&[String],resources:&HashMap<String,u32>)->bool {
  Arc::ptr_eq(&self.source,source)&&self.proof.accepts(keys,resources)
 }
}
pub(super) fn closed_owner_metadata(group:&str,keys:&[String],resources:&HashMap<String,u32>)->bool{
 let cache=cache().lock().unwrap_or_else(|e|e.into_inner());
 cache.groups.get(group).and_then(|(_,_,_,prefetch,_)|prefetch.as_ref()).is_some_and(|prefetch|prefetch.accepts(keys,resources))
}
pub(super) fn closed_owner_plan(plan:&Plan,resources:&HashMap<String,u32>)->bool {
 if let Some(variable)=&plan.variable {return variable.resource.as_ref().is_none_or(|name|resources.contains_key(name));}
 if let Some(recipe)=&plan.override_value {return match &recipe.value{PropertyValue::Resource(name)=>resources.contains_key(name),_=>true};}
 if let Some(property)=&plan.property {return match &property.value {PropertyValue::Resource(name)=>resources.contains_key(name),_=>true};}
 false
}
pub(super) fn closed_owner_plan_at(plan:&Plan,image:&impl AssemblyImage,class:u32,resources:&HashMap<String,u32>)->bool{
 if !closed_owner_plan(plan,resources){return false;}
 if plan.reads.as_ref().is_some_and(|reads|!reads.validate(image,class).unwrap_or(false)){return false;}
 let Some(recipe)=&plan.override_value else{return true;};
 let Ok(Some((_,flags,kind,owner)))=override_binding(image,class,&recipe.name)else{return false;};
 flags==recipe.flags&&owner==recipe.owner&&flags&3!=1&&kind==recipe.declared_kind
}
#[derive(Clone,Serialize,Deserialize)]
pub(super) struct OwnerVariableBinding {pub key:String,pub old:u32,owner:Vec<u8>,name:String,flags:u32,kind:u8}
pub(super) fn resolve_owner_variable(binding:&OwnerVariableBinding,image:&impl AssemblyImage,class:u32)->Option<u32>{
 let (variable,flags,kind,owner)=override_binding(image,class,&binding.name).ok()??;
 (flags==binding.flags&&owner==binding.owner&&kind==binding.kind).then_some(variable)
}
pub(super) fn fragment_variable_bindings(plans:&HashMap<String,Arc<Plan>>,image:&impl AssemblyImage,class:u32)->Option<Vec<OwnerVariableBinding>>{
 let mut bindings=BTreeMap::new();for plan in plans.values(){let Some(recipe)=&plan.override_value else{continue;};
  let (old,flags,kind,owner)=override_binding(image,class,&recipe.name).ok()??;
  if flags!=recipe.flags||owner!=recipe.owner||kind!=recipe.declared_kind{return None;}
  let key=format!("owner-variable:{}",crate::content_hash::text(crate::content_hash::named(b"owner-variable-binding-v1",&(&owner,&recipe.name,flags,kind))?));
  bindings.insert(key.clone(),OwnerVariableBinding{key,old,owner,name:recipe.name.clone(),flags,kind});
 }Some(bindings.into_values().collect())
}
/// Certify the authored append program against the exact observed typed suffix.
/// The incoming prefix is checked independently by the physical range witness.
pub(super) fn initial_values_delta(expected:&[String],plans:&HashMap<String,Arc<Plan>>,image:&impl AssemblyImage,class:u32,start:usize,resources:&HashMap<String,u32>)->bool{
 let Ok(row)=image.class(class as usize)else{return false;};let list=row.lists_and_procs[3];
 let count=expected.iter().filter(|key|plans.get(*key).is_some_and(|plan|plan.override_value.is_some())).count();
 if count==0{return false;}if list==0xffff{return false;}let Ok(end)=image.list_len(list)else{return false;};if end<start||end-start>65536{return false;}
 let Ok(words)=image.list_range(list,start,end)else{return false;};let mut at=0;
 for key in expected {let Some(plan)=plans.get(key)else{return false;};let Some(recipe)=&plan.override_value else{continue;};
  let Ok(Some((variable,flags,kind,owner)))=override_binding(image,class,&recipe.name)else{return false;};
  if flags!=recipe.flags||owner!=recipe.owner||kind!=recipe.declared_kind||words.get(at).copied()!=Some(variable){return false;}
  let Some(value_words)=words.get(at+1..)else{return false;};let Ok((value,len))=byond_dmb::operands::Value::decode(value_words)else{return false;};if value.tag()!=recipe.kind{return false;}
  let matches=match &recipe.value{PropertyValue::Scalar(payload)=>if recipe.kind==42{value.number_bits()==Some(*payload as u32)}else{value.id()==*payload as u32},PropertyValue::Text(bytes)=>image.string_value(value.id()).ok().flatten().is_some_and(|value|value.as_ref()==bytes.as_slice()),PropertyValue::Resource(name)=>resources.get(name).copied()==Some(value.id())};if !matches{return false;}at+=1+len;
 }at==words.len()
}
pub(super) fn fragment_safe(plan:&Plan)->bool{plan.variable.is_some()||plan.property.is_some()||plan.override_value.is_some()}
/// Select metadata outputs from this authored member program, without walking
/// unrelated project statics. Physical slots are retained as owned offsets.
pub(super) fn fragment_statics(plans:&HashMap<String,Arc<Plan>>,metadata:&TypeMetadataState,class:u32,start:usize,end:usize)->Result<Option<Vec<(String,u32,bool)>>,String>{
 let mut outputs=BTreeMap::new();for plan in plans.values(){let Some(variable)=&plan.variable else{continue;};let Some(name)=&variable.static_name else{continue;};let Some(id)=metadata.static_ids.get(name)?else{return Ok(None);};if (id as usize)<start||(id as usize)>=end{return Ok(None);}let dynamic=match metadata.dynamic_static_scopes.get(name)?{Some(owner) if owner==class=>true,Some(_)=>return Ok(None),None=>false};outputs.insert(name.clone(),(id-start as u32,dynamic));}
 Ok(Some(outputs.into_iter().map(|(name,(ordinal,dynamic))|(name,ordinal,dynamic)).collect()))
}
pub(super) enum FragmentResourceFailure {UnsupportedPlan,MissingBinding}
pub(super) fn fragment_resources(plans:&HashMap<String,Arc<Plan>>,resources:&HashMap<String,u32>)->Result<Vec<(String,u32)>,FragmentResourceFailure>{
 let mut reads=BTreeMap::new();for plan in plans.values(){if !fragment_safe(plan){return Err(FragmentResourceFailure::UnsupportedPlan);}let name=plan.variable.as_ref().and_then(|value|value.resource.as_ref()).or_else(||plan.property.as_ref().and_then(|value|match &value.value{PropertyValue::Resource(name)=>Some(name),_=>None})).or_else(||plan.override_value.as_ref().and_then(|value|match &value.value{PropertyValue::Resource(name)=>Some(name),_=>None}));if let Some(name)=name{reads.insert(name.clone(),*resources.get(name).ok_or(FragmentResourceFailure::MissingBinding)?);}}Ok(reads.into_iter().collect())
}
fn owner_key_hash(keys:&[String])->Sha256 {let mut hash=Sha256::new();hash.update(b"closed-owner-operations-v1");hash.update(env!("DM_EMISSION_FINGERPRINT"));for key in keys {hash.update((key.len() as u64).to_le_bytes());hash.update(key);}hash}
pub(super) fn owner_key(keys:&[String])->String {format!("{:x}",owner_key_hash(keys).finalize())}
fn retain_group(cache:&mut Cache,key:String,plans:OwnerMemberBytes,header:Option<Arc<dm_output::class_recipe::SymbolicClassRecipe>>,output:Option<Arc<declaration_objects::OwnerOutput>>,prefetch:Option<ClosedPrefetch>,charge:usize) {
 let prefetch=prefetch.filter(|value|value.charge()<=64*1024);let charge=charge.saturating_add(prefetch.as_ref().map_or(0,ClosedPrefetch::charge));
 cache.group_absent.remove(&key);
 if charge>LIMIT {return;}if let Some((_,_,_,_,old))={member_sources_released();cache.groups.remove(&key)}{cache.group_bytes=cache.group_bytes.saturating_sub(old);cache.group_order.retain(|old|old!=&key);}
 while cache.group_bytes.saturating_add(charge)>LIMIT {let Some(old)=cache.group_order.pop_front()else{break;};if let Some((_,_,_,_,charge))={member_sources_released();cache.groups.remove(&old)}{cache.group_bytes=cache.group_bytes.saturating_sub(charge);}}
 cache.group_bytes+=charge;cache.group_order.push_back(key.clone());member_sources_released();cache.groups.insert(key,(plans,header,output,prefetch,charge));
}
#[derive(Clone,Copy,PartialEq,Eq)]
// Absent is a scoped read observation, not a CAS against external writers.
pub(super) enum OwnerRestoration {Accepted,Absent,Unknown}
pub(super) fn owner_plans(group:&str,keys:&[String],context:Option<&Arc<OwnerArtifactContext>>)->Result<(HashMap<String,Arc<Plan>>,OwnerMemberBytes,Option<Arc<dm_output::class_recipe::SymbolicClassRecipe>>,Option<Arc<declaration_objects::OwnerOutput>>,Option<Arc<OwnedClosedPrefetch>>,bool,Option<Arc<dm_work::retained_memory::AllocationReservation>>,OwnerRestoration),String> {

 if OWNER_PUBLICATIONS.with(|queue|queue.borrow().rows.iter().any(|row|row.group==group)){flush_owner_publications()?;}
 // Lookahead, virtual composition and ordinary emission can activate the same
 // owner repeatedly. Keep its admitted source through this bounded window.
 let (handoff,absent)=OWNER_HANDOFF.with(|handoff|{let handoff=handoff.borrow();let absent=!handoff.rows.contains_key(group);
  let result=handoff.rows.get(group).filter(|row|context.is_some_and(|current|Arc::ptr_eq(current,&row.context))&&row.members.bound_to(&row.context.records)&&owner_key(keys)==group).map(|row|{
   let receipt=row.proof.as_ref().and_then(|proof|OwnedClosedPrefetch::new(&row.members,proof));
   (HashMap::new(),row.members.clone(),row.header.clone(),row.output.clone(),receipt,true,Some(Arc::clone(&row._lease)),OwnerRestoration::Accepted)
  });(result,absent)
 });
 if let Some(row)=handoff{
  OWNER_HANDOFF.with(|handoff|handoff.borrow_mut().hits+=1);
  return Ok(row);
 }
 OWNER_HANDOFF.with(|handoff|{let mut h=handoff.borrow_mut();h.misses+=1;if absent{h.miss_absent+=1;}else{h.miss_authority+=1;}});
 let mut cache=cache().lock().unwrap_or_else(|error|error.into_inner());
 if !context.is_some_and(|current|cache.group_absent_context.as_ref().and_then(std::sync::Weak::upgrade).is_some_and(|observed|Arc::ptr_eq(current,&observed))){cache.group_absent.clear();cache.group_absent_context=None;}
 // Prefetch is speculative and larger than the bounded resident envelope cache.
 // An evicted group is still a durable recipe, not a derivation miss. Restore it
 // at consumption through the same authenticated/schema-checked packed reader;
 // the existing retention budget remains authoritative for decoded envelopes.
 if !keys.is_empty()&&owner_key(keys)==group {
  if let Some(context)=context {
   if !cache.groups.get(group).is_some_and(|(members,_,_,_,_)|members.bound_to(&context.records)){{member_sources_released();cache.groups.remove(group)};}
   if !cache.groups.contains_key(group)&&!cache.group_absent.contains(group){
    cache.group_demand_reads=cache.group_demand_reads.saturating_add(1);
    read_owner_groups(&mut cache,context,&[group.to_owned()])?;
    if cache.groups.contains_key(group){cache.group_demand_hits=cache.group_demand_hits.saturating_add(1);}
   }
  }else{{member_sources_released();cache.groups.remove(group)};}
 }
 if let Some((members,header,output,prefetch,_))=cache.groups.get(group) {let receipt=prefetch.as_ref().and_then(|proof|OwnedClosedPrefetch::new(members,proof));return Ok((HashMap::new(),Arc::clone(members),header.clone(),output.clone(),receipt,true,None,OwnerRestoration::Accepted));}
 let restoration=if owner_key(keys)==group&&context.is_some_and(|current|cache.group_absent_context.as_ref().and_then(std::sync::Weak::upgrade).is_some_and(|observed|Arc::ptr_eq(current,&observed)&&current.records.store().same_store(observed.records.store())))&&cache.group_absent.contains(group){OwnerRestoration::Absent}else{OwnerRestoration::Unknown};
 Ok((keys.iter().filter_map(|key|cache.rows.get(key).map(|(plan,_)|(key.clone(),plan.clone()))).collect(),Arc::new(member_source::MemberSet::default()),None,None,None,false,None,restoration))
}
// Deferred output metadata owns an explicit lease independent of the caller's
// schema window. It follows every escaped Arc through cache retention/eviction.
fn output_metadata_account()->Arc<dm_work::retained_memory::AllocationAccount>{static ACCOUNT:OnceLock<Arc<dm_work::retained_memory::AllocationAccount>>=OnceLock::new();ACCOUNT.get_or_init(||Arc::new(Default::default())).clone()}
fn queued_output_bytes(output:&declaration_objects::OwnerOutput,target:&dm_store::Store)->usize{
 use dm_output::range_relocation::RangeOperand;
 let operand=|value:&RangeOperand|match value{RangeOperand::External{key,..}|RangeOperand::String{key}|RangeOperand::Debug{key}=>key.capacity(),_=>0};
 let mut bytes=std::mem::size_of::<declaration_objects::OwnerOutput>()+64+output.physical.own_resident_bytes()+output.recipe.resident_bytes()+output.input.capacity();
 // Runtime source metadata is independently leased; this allowance includes
 // owned descriptor strings rewritten during adoption before metadata publish.
 bytes=bytes.saturating_add(output.physical.payload_adoption_metadata_bytes(target));
 bytes=bytes.saturating_add(output.strings.capacity()*std::mem::size_of::<(Vec<u8>,u32)>()+output.strings.iter().map(|(value,_)|value.capacity()).sum::<usize>());
 bytes=bytes.saturating_add(output.resources.capacity()*std::mem::size_of::<(String,u32)>()+output.resources.iter().map(|(name,_)|name.capacity()).sum::<usize>());
 bytes=bytes.saturating_add(output.dynamic.capacity()*std::mem::size_of::<crate::bootstrap::PendingDynamic>()+output.dynamic.iter().map(|value|value.name.capacity()+value.expression.capacity()).sum::<usize>());
 if let Some(recipe)=&output.relocation{
  bytes=bytes.saturating_add(recipe.payload_digest.capacity()+recipe.sites.capacity()*std::mem::size_of::<dm_output::range_relocation::RangeSite>()+recipe.sites.iter().map(|site|operand(&site.operand)).sum::<usize>());
  bytes=bytes.saturating_add(recipe.owner_prefixes.capacity()*std::mem::size_of::<dm_output::range_relocation::OwnerPrefixRecipe>()+recipe.owner_prefixes.iter().map(|row|row.expected.capacity()*4+row.members.capacity()*std::mem::size_of::<RangeOperand>()+row.members.iter().map(operand).sum::<usize>()).sum::<usize>());
 }
 bytes=bytes.saturating_add(output.string_reads.capacity()*std::mem::size_of::<super::range_recipe::StringRead>()+output.string_reads.iter().map(|row|row.bytes.len()+32).sum::<usize>());
 bytes=bytes.saturating_add(output.statics.capacity()*std::mem::size_of::<(String,u32,bool)>()+output.statics.iter().map(|(name,_,_)|name.capacity()).sum::<usize>());
 bytes=bytes.saturating_add(output.variable_bindings.capacity()*std::mem::size_of::<OwnerVariableBinding>()+output.variable_bindings.iter().map(|row|row.key.capacity()+row.owner.capacity()+row.name.capacity()).sum::<usize>());
 if let Some(rows)=&output.declaration_reads{bytes=bytes.saturating_add(rows.capacity()*std::mem::size_of::<DeclarationReadSet>()+rows.iter().map(DeclarationReadSet::retained_bytes).sum::<usize>());}
 if output.binding_receipt.is_some(){bytes=bytes.saturating_add(std::mem::size_of::<crate::bootstrap::canonical::ClassBindingReceipt>()+32);}
 if let Some(names)=&output.named_fields{bytes=bytes.saturating_add(names.retained_bytes());}
 bytes
}
struct PendingOwner {
 group:String,expected:Vec<String>,changed:HashMap<String,Arc<[u8]>>,inherited:OwnerMemberBytes,
 header:Option<Arc<dm_output::class_recipe::SymbolicClassRecipe>>,output:Option<Arc<declaration_objects::OwnerOutput>>,
 prefetch:Option<ClosedPrefetch>,context:Arc<OwnerArtifactContext>,_lease:dm_work::retained_memory::AllocationReservation,
}
#[derive(Default)] struct OwnerPublicationWindow{rows:Vec<PendingOwner>,bytes:usize}
thread_local!{static OWNER_PUBLICATIONS:std::cell::RefCell<OwnerPublicationWindow>=std::cell::RefCell::new(Default::default());}
pub(super) fn discard_owner_publications(){OWNER_PUBLICATIONS.with(|queue|*queue.borrow_mut()=Default::default());}
fn publication_account()->Arc<dm_work::retained_memory::AllocationAccount>{static ACCOUNT:OnceLock<Arc<dm_work::retained_memory::AllocationAccount>>=OnceLock::new();ACCOUNT.get_or_init(||Arc::new(Default::default())).clone()}
/// Drain before exposing matching groups or replacing the current generation.
pub(super) fn flush_owner_publications()->Result<(),String>{
 let window=OWNER_PUBLICATIONS.with(|queue|std::mem::take(&mut *queue.borrow_mut()));
 if window.rows.is_empty(){return Ok(());}
 let context=window.rows[0].context.clone();
 let stage=match context.publication_cohort_stage(){Ok(Some(stage))=>stage,Ok(None)=>return Ok(()),Err(error)if member_source::is_required_source_error(&error)=>return Err(error.to_string()),Err(error)=>{eprintln!("DM_STORE owner cohort window fallback: {error}");return Ok(());}};
 let mut writer=match member_source::MemberCaptureWriter::new(context.records.clone(),stage.clone()){Ok(value)=>value,Err(error)=>{eprintln!("DM_STORE owner cohort publication fallback: {error}");return Ok(());}};
 let mut captures=Vec::with_capacity(window.rows.len());
 for owner in window.rows{
  let mut seen=HashSet::new();let unique:Vec<_>=owner.expected.iter().filter(|key|seen.insert(key.as_str())).cloned().collect();
  match member_source::MemberSet::capture_prepared(&mut writer,&unique,&owner.changed,&owner.inherited){
   Ok((locators,children))=>captures.push((owner,locators,children)),
   Err(error)if member_source::is_required_source_error(&error)=>return Err(error.to_string()),
   Err(error)=>eprintln!("DM_STORE owner cohort capture fallback: {error}"),
  }
 }
 context.with_output_adopter(|adopter| {
 let mut pending=Vec::new();let mut prepared=Vec::new();let mut pages=0usize;
 for (owner,locators,children) in captures{
  if !pending.is_empty()&&(pending.len()>=32||pages.saturating_add(children.len())>64){finish_owner_captures(&stage,&mut writer,&mut pending,&mut prepared,adopter)?;pages=0;}
  let allowance=member_source::MemberSet::metadata_reservation_bound(&locators).saturating_add(64*1024);
  let admission={let mut cache=cache().lock().unwrap_or_else(|e|e.into_inner());reserve_owner_scratch(&mut cache,allowance)};
  let lease=match admission{Ok(lease)=>lease,Err(error)=>{eprintln!("DM_STORE owner cohort facade fallback: {error}");continue;}};
  match member_source::MemberSet::prepare_admitted(context.records.clone(),stage.clone(),locators.clone(),lease){
   Ok(source)=>{pages=pages.saturating_add(source.page_count());pending.push((owner,locators,children));prepared.push(source);},
   Err(error)if member_source::is_required_source_error(&error)=>return Err(error.to_string()),
   Err(error)=>eprintln!("DM_STORE owner cohort facade fallback: {error}"),
  }
 }
 finish_owner_captures(&stage,&mut writer,&mut pending,&mut prepared,adopter)
 })
}
fn finish_owner_captures(stage:&Arc<dm_store::ProducerStage>,writer:&mut member_source::MemberCaptureWriter,pending:&mut Vec<(PendingOwner,Vec<member_source::MemberLocator>,Vec<Key>)>,prepared:&mut Vec<member_source::PreparedMemberSet>,adopter:&mut dm_output::wire_image::OutputPayloadAdopter)->Result<(),String>{
 if pending.is_empty(){return Ok(());}
 let store=pending[0].0.context.records.store().clone();
 let mut indices=Vec::new();let mut ranges=Vec::new();
 for(at,(owner,_,_))in pending.iter_mut().enumerate(){if let Some(output)=owner.output.as_mut(){indices.push(at);ranges.push(&mut Arc::make_mut(output).physical);}}
 let adoption=dm_output::wire_image::PhysicalRange::adopt_payloads_many_with(&mut ranges,adopter,&store,stage);
 drop(ranges);
 let roots=match adoption{Ok(roots)=>roots,Err(error)if member_source::is_required_source_error(&error)=>return Err(error.to_string()),Err(error)=>{eprintln!("DM_STORE owner cohort payload adoption fallback: {error}");pending.clear();prepared.clear();return Ok(());}};

 if roots.len()!=indices.len(){return Err("owner cohort payload adoption extent".into());}
 for(at,roots)in indices.into_iter().zip(roots){pending[at].2.extend(roots);}
 // Prepare every parent privately. The original queue owns source bytes;
 // cohort scratch precedes encoding and each returned parent owns its lease.
 let context=pending[0].0.context.clone();let mut parents=Vec::with_capacity(pending.len());let mut parent_charge=0usize;let mut cache_charges=Vec::with_capacity(pending.len());
 // One reusable encode workspace covers the largest row in this bounded
 // cohort. Each escaped parent gets its own exact lease before the next row.
 let scratch_bound=pending.iter().map(|(owner,locators,_)|(1024usize*1024).saturating_add(locators.len().saturating_mul(256)).saturating_add(4096).saturating_add(owner.group.len().saturating_mul(4))).max().unwrap_or(0);
 let scratch={let _phase=OwnerFinishPhase::new(0);let mut cache=cache().lock().unwrap_or_else(|e|e.into_inner());reserve_owner_scratch(&mut cache,scratch_bound)};
 let scratch=match scratch{Ok(lease)=>Some(lease),Err(error)if member_source::is_required_source_error(&error)=>return Err(error.to_string()),Err(_)=>None};
 let mut combined=scratch.is_some();
 for(owner,locators,children)in pending.iter_mut(){
  if !combined{break;}
  children.sort();children.dedup();
  if children.len()>4096{combined=false;break;}
  let prepared_parent=(||->std::io::Result<_>{
   let encode_phase=OwnerFinishPhase::new(1);
   let bytes=encode_owner(&BorrowedOwnerMetadata{version:3,ordered_keys:&owner.expected,members:locators,header:owner.header.as_deref(),output:owner.output.as_deref(),prefetch:owner.prefetch.as_ref(),dependencies:children},false).map_err(|error|std::io::Error::new(std::io::ErrorKind::InvalidData,error.to_string()))?;
   drop(encode_phase);
   if let Some(barrier)=owner.output.as_ref().and_then(|output|output.physical.publication_barrier()){let _phase=OwnerFinishPhase::new(2);barrier.commit()?;}
   let root=format!("owner-metadata:{:x}",Sha256::digest(&bytes));
   // The encode scratch remains live until the exact parent lease is admitted,
   // including the dependency copy and borrowed publication scaffolding.
   let copy_charge=children.iter().fold(children.capacity().saturating_mul(std::mem::size_of::<Key>()).saturating_add(4096),|n,key|n.saturating_add(key.namespace.capacity()).saturating_add(key.name.capacity()).saturating_add(128));
   let _copy=publication_account().try_reserve(copy_charge,LIMIT).ok_or_else(||std::io::Error::new(std::io::ErrorKind::Unsupported,"owner combined dependency scratch"))?;
   context.prepare_publication(&owner.group,root,bytes,children.clone())
  })();
  match prepared_parent{
   Ok(parent)=>{parent_charge=parent_charge.saturating_add(OwnerArtifactContext::publication_charge(&parent));if parent_charge>1024*1024{combined=false;break;}cache_charges.push(OwnerArtifactContext::publication_payload_bytes(&parent).saturating_mul(2));parents.push(parent);},
   Err(error)if member_source::is_required_source_error(&error)=>return Err(error.to_string()),
   Err(_)=>{combined=false;break;},
  }
 }
 drop(scratch);
 let published=if combined{
  let _phase=OwnerFinishPhase::new(2);
  match context.publish_member_cohort(parents,writer,stage){Ok(())=>true,Err(error)if member_source::is_required_source_error(&error)=>return Err(error.to_string()),Err(error)=>{eprintln!("DM_STORE owner combined publication fallback: {error}");false}}
 }else{drop(parents);false};
 if !published{match writer.flush(){Ok(())=>{},Err(error)if member_source::is_required_source_error(&error)=>return Err(error.to_string()),Err(error)=>{eprintln!("DM_STORE owner cohort child publication fallback: {error}");pending.clear();prepared.clear();return Ok(());}}}
 let members=match member_source::MemberSet::finish_many(std::mem::take(prepared)){Ok(value)=>value,Err(error)if member_source::is_required_source_error(&error)=>return Err(error.to_string()),Err(error)=>{eprintln!("DM_STORE owner cohort retention fallback: {error}");pending.clear();return Ok(());}};
 if members.len()!=pending.len(){return Err("owner publication cohort extent mismatch".into());}
 for (at,((owner,locators,children),members))in std::mem::take(pending).into_iter().zip(members).enumerate(){
  if published{
   let PendingOwner{group,header,output,prefetch,..}=owner;
   let charge=members.resident_bytes().saturating_add(cache_charges[at]);
   let mut cache=cache().lock().unwrap_or_else(|e|e.into_inner());retain_group(&mut cache,group,Arc::new(members),header,output,prefetch,charge);
  }else{publish_captured_owner(owner,stage,members,locators,children,adopter)?;}
 }
 Ok(())
}
pub(super) fn publish_owner(group:&str,expected:&[String],plans:&HashMap<String,Arc<Plan>>,encoded:&HashMap<String,Vec<u8>>,inherited:&OwnerMemberBytes,header:Option<Arc<dm_output::class_recipe::SymbolicClassRecipe>>,output:Option<Arc<declaration_objects::OwnerOutput>>,context:Option<&Arc<OwnerArtifactContext>>,restoration:OwnerRestoration)->Result<(),String>{
 // Optional restoration decline is not proof that no richer durable template exists.
 if output.is_none()&&restoration==OwnerRestoration::Unknown{return Ok(());}
 if expected.is_empty()||expected.iter().any(|key|!plans.contains_key(key)&&!inherited.contains_key(key)){return Ok(());}
 let Some(context)=context else{return Ok(());};
 let input_charge=expected.iter().fold(4096usize,|sum,key|sum.saturating_add(key.capacity().saturating_mul(4)).saturating_add(4096)).saturating_add(encoded.values().map(|row|row.capacity()+128).sum::<usize>()).saturating_add(group.len()*4);
 let output_charge=output.as_ref().map_or(0,|value|queued_output_bytes(value,context.records.store()));
 let header_charge=header.as_ref().map_or(0,|value|value.resident_bytes()+32);
 let charge=input_charge.saturating_add(output_charge).saturating_add(header_charge);
 let flush=OWNER_PUBLICATIONS.with(|queue|{let queue=queue.borrow();queue.rows.len()>=32||queue.bytes.saturating_add(charge)>LIMIT||queue.rows.iter().any(|row|row.group==group||!Arc::ptr_eq(&row.context,context))});
 if flush{flush_owner_publications()?;}
 if charge>LIMIT{return publish_owner_singleton(group,expected,plans,encoded,inherited,header,output,Some(context));}
 let Some(lease)=publication_account().try_reserve(input_charge.saturating_add(header_charge),LIMIT)else{flush_owner_publications()?;return publish_owner_singleton(group,expected,plans,encoded,inherited,header,output,Some(context));};
 let scratch={let mut cache=cache().lock().unwrap_or_else(|e|e.into_inner());match reserve_owner_scratch(&mut cache,1024*1024+expected.len().saturating_mul(256)+4096){Ok(value)=>value,Err(error)=>{eprintln!("DM_STORE owner publication prepare fallback: {error}");return Ok(());}}};
 let mut changed=HashMap::new();let mut total=0usize;
 for key in expected{
  let bytes=if let Some(bytes)=encoded.get(key){Some(Arc::<[u8]>::from(bytes.as_slice()))}else if inherited.contains_key(key){None}else{Some(Arc::<[u8]>::from(match encode_owner(plans[key].as_ref(),true){Ok(bytes)=>bytes,Err(error)=>{eprintln!("DM_STORE owner publication encode fallback: {error}");return Ok(());}}))};
  if let Some(bytes)=bytes{total=total.saturating_add(bytes.len()+key.len()+128);if total>1024*1024{return Ok(());}changed.insert(key.clone(),bytes);}
 }
 let prefetch=closed_prefetch(expected,plans).or_else(||if !encoded.is_empty()||!plans.is_empty(){None}else{cache().lock().unwrap_or_else(|e|e.into_inner()).groups.get(group).and_then(|(_,_,_,proof,_)|proof.clone())});
 // Include newly encoded bytes before retaining them; the reservation precedes
 // all queue copies. Oversize uses the synchronous existing publication path.
 let full=charge.saturating_add(total);
 let input_full=input_charge.saturating_add(header_charge).saturating_add(total);
 if full>LIMIT{drop(changed);drop(scratch);drop(lease);return publish_owner_singleton(group,expected,plans,encoded,inherited,header,output,Some(context));}
 let mut lease=lease;
 if input_full>input_charge.saturating_add(header_charge){drop(lease);let Some(admitted)=publication_account().try_reserve(input_full,LIMIT)else{drop(changed);drop(scratch);flush_owner_publications()?;return publish_owner_singleton(group,expected,plans,encoded,inherited,header,output,Some(context));};lease=admitted;}
 drop(scratch);
 if OWNER_PUBLICATIONS.with(|queue|queue.borrow().bytes.saturating_add(full)>LIMIT){flush_owner_publications()?;}
 let mut output=output;
 if let Some(value)=output.as_mut(){
  // Preadmit the actual cloned metadata before Arc::make_mut allocates it.
  // The input/output aggregate still obeys the fixed4MiB queue guard, while
  // escaped output leases use only the existing process AdmissionBudget.
  let Some(output_lease)=output_metadata_account().try_reserve(output_charge,usize::MAX)else{drop(changed);drop(lease);flush_owner_publications()?;return publish_owner_singleton(group,expected,plans,encoded,inherited,header,output,Some(context));};
  Arc::make_mut(value).publication_lease=Some(Arc::new(output_lease));
 }
 OWNER_PUBLICATIONS.with(|queue|{let mut queue=queue.borrow_mut();queue.bytes=queue.bytes.saturating_add(full);queue.rows.push(PendingOwner{group:group.to_owned(),expected:expected.to_vec(),changed,inherited:inherited.clone(),header,output,prefetch,context:context.clone(),_lease:lease});});
 let full=OWNER_PUBLICATIONS.with(|queue|queue.borrow().rows.len()>=32);
 if full{flush_owner_publications()?;}Ok(())
}

fn publish_captured_owner(owner:PendingOwner,stage:&Arc<dm_store::ProducerStage>,members:member_source::MemberSet,locators:Vec<member_source::MemberLocator>,mut children:Vec<Key>,_adopter:&mut dm_output::wire_image::OutputPayloadAdopter)->Result<(),String>{
 let PendingOwner{group,expected,header,output,prefetch,context,_lease,..}=owner;
 let records=context.records.clone();let group=group.as_str();let expected=expected.as_slice();
 let mut required_failure=None;
 let result=(||->Result<(),String>{
  let _metadata_scratch={
   let mut cache=cache().lock().unwrap_or_else(|e|e.into_inner());
   reserve_owner_scratch(&mut cache,1024*1024+locators.len().saturating_mul(256)+4096+group.len().saturating_mul(4)).map_err(|e|e.to_string())?
  };
  let mut output=output;
  // The complete cohort adopted all payloads into this exact stage before
  // reaching metadata serialization; its returned roots are already children.
  children.sort();children.dedup();
  if children.len()>4096{return Err("owner metadata dependency inventory bound".into());}
  let bytes=encode_owner(&BorrowedOwnerMetadata {version:3,ordered_keys:expected,members:&locators,header:header.as_deref(),output:output.as_deref(),prefetch:prefetch.as_ref(),dependencies:&children},false).map_err(|e|e.to_string())?;
  let barrier=output.as_ref().and_then(|output|output.physical.publication_barrier());
  if let Some(barrier)=&barrier{barrier.commit().map_err(|e|{if member_source::is_required_source_error(&e){required_failure=Some(e.to_string());}e.to_string()})?;}
  // The canonical payload includes the exact sorted child inventory. Its SHA
  // binds both metadata and immutable edges, including runtime adoption groups.
  let root=format!("owner-metadata:{:x}",Sha256::digest(&bytes));
  // Both authored rows become visible together. The selector owns the new
  // immutable metadata, whose complete member/output closure is already staged.
  // Borrow the payloads so batching adds no second metadata allocation.
  let charge=bytes.len().saturating_mul(2).saturating_add(members.resident_bytes());
  context.queue_publication(group,root,bytes,children,stage).map_err(|e|e.to_string())?;
  // The context retains queued payloads and the actual member-owning stage.
  // Generation selection occurs only after its bounded metadata batch Applied;
  // no queued selector is treated as a persisted receipt.

  let mut cache=cache().lock().unwrap_or_else(|e|e.into_inner());
  retain_group(&mut cache,group.to_owned(),Arc::new(members),header,output,prefetch,charge);Ok(())
 })();
 if let Err(error)=result{eprintln!("DM_STORE owner metadata publication fallback: {error}");}
 match required_failure{Some(error)=>Err(error),None=>Ok(())}
}
fn publish_owner_singleton(group:&str,expected:&[String],plans:&HashMap<String,Arc<Plan>>,encoded:&HashMap<String,Vec<u8>>,inherited:&OwnerMemberBytes,header:Option<Arc<dm_output::class_recipe::SymbolicClassRecipe>>,output:Option<Arc<declaration_objects::OwnerOutput>>,context:Option<&Arc<OwnerArtifactContext>>)->Result<(),String> {
 publish_owner_immediate(group,expected,plans,encoded,inherited,header,output,context,&mut Default::default())
}
fn publish_owner_immediate(group:&str,expected:&[String],plans:&HashMap<String,Arc<Plan>>,encoded:&HashMap<String,Vec<u8>>,inherited:&OwnerMemberBytes,header:Option<Arc<dm_output::class_recipe::SymbolicClassRecipe>>,output:Option<Arc<declaration_objects::OwnerOutput>>,context:Option<&Arc<OwnerArtifactContext>>,adopter:&mut dm_output::wire_image::OutputPayloadAdopter)->Result<(),String> {
 if expected.is_empty()||expected.iter().any(|key|!plans.contains_key(key)&&!inherited.contains_key(key)){return Ok(());}
 let mut required_failure=None;
 let result=(||->Result<(),String>{
  let _producer_scratch={
   let mut cache=cache().lock().unwrap_or_else(|e|e.into_inner());
   reserve_owner_scratch(&mut cache,1024*1024+expected.len().saturating_mul(256)+4096).map_err(|e|e.to_string())?
  };
  let mut changed=HashMap::new();let mut total=0usize;
  for key in expected {
   let bytes=if let Some(bytes)=encoded.get(key){Some(Arc::<[u8]>::from(bytes.as_slice()))}
    else if inherited.contains_key(key){None}
    else{Some(Arc::<[u8]>::from(encode_owner(plans[key].as_ref(),true).map_err(|e|e.to_string())?))};
   if let Some(bytes)=bytes{total=total.saturating_add(bytes.len()+key.len()+128);if total>1024*1024{return Ok(());}changed.insert(key.clone(),bytes);}
  }
  let prefetch=closed_prefetch(expected,plans).or_else(||if !encoded.is_empty()||!plans.is_empty(){None}else{cache().lock().unwrap_or_else(|e|e.into_inner()).groups.get(group).and_then(|(_,_,_,observation,_)|observation.clone())});
  let Some(context)=context else{return Ok(());};
  let records=context.records.clone();
  let Some(stage)=context.publication_stage().map_err(|e|e.to_string())? else{return Ok(());};
  let mut seen=HashSet::new();let unique_expected:Vec<_>=expected.iter().filter(|key|seen.insert(key.as_str())).cloned().collect();
  let (members,locators,mut children)=loop{
   match member_source::MemberSet::capture_owned(&records,&stage,&unique_expected,&changed,inherited){
    Ok(value)=>break value,
    Err(error)if error.kind()==std::io::ErrorKind::Unsupported&&!member_source::is_required_source_error(&error)=>{
     // Only optional cache references are released. Inherited/escaped sources
     // keep their actual leases; deterministic partial writes remain stage-owned.
     let mut cache=cache().lock().unwrap_or_else(|e|e.into_inner());
     let Some(key)=cache.group_order.pop_front()else{return Err(error.to_string());};
     if let Some((_,_,_,_,charge))={member_sources_released();cache.groups.remove(&key)}{cache.group_bytes=cache.group_bytes.saturating_sub(charge);}
    },
    Err(error)=>{if member_source::is_required_source_error(&error){required_failure=Some(error.to_string());}return Err(error.to_string());},
   }
  };
  drop(changed);drop(unique_expected);drop(seen);drop(_producer_scratch);
  let _metadata_scratch={
   let mut cache=cache().lock().unwrap_or_else(|e|e.into_inner());
   reserve_owner_scratch(&mut cache,1024*1024+locators.len().saturating_mul(256)+4096+group.len().saturating_mul(4)).map_err(|e|e.to_string())?
  };
  let mut output=output;
  if let Some(output)=output.as_mut(){children.extend(Arc::make_mut(output).physical.adopt_payloads_with(adopter,records.store(),&stage).map_err(|e|{if member_source::is_required_source_error(&e){required_failure=Some(e.to_string());}e.to_string()})?);}
  children.sort();children.dedup();
  if children.len()>4096{return Err("owner metadata dependency inventory bound".into());}
  let bytes=encode_owner(&BorrowedOwnerMetadata {version:3,ordered_keys:expected,members:&locators,header:header.as_deref(),output:output.as_deref(),prefetch:prefetch.as_ref(),dependencies:&children},false).map_err(|e|e.to_string())?;
  let barrier=output.as_ref().and_then(|output|output.physical.publication_barrier());
  if let Some(barrier)=&barrier{barrier.commit().map_err(|e|{if member_source::is_required_source_error(&e){required_failure=Some(e.to_string());}e.to_string()})?;}
  // The canonical payload includes the exact sorted child inventory. Its SHA
  // binds both metadata and immutable edges, including runtime adoption groups.
  let root=format!("owner-metadata:{:x}",Sha256::digest(&bytes));
  // Both authored rows become visible together. The selector owns the new
  // immutable metadata, whose complete member/output closure is already staged.
  // Borrow the payloads so batching adds no second metadata allocation.
  let charge=bytes.len().saturating_mul(2).saturating_add(members.resident_bytes());
  context.queue_publication(group,root,bytes,children,&stage).map_err(|e|e.to_string())?;
  // The context retains queued payloads and the actual member-owning stage.
  // Generation selection occurs only after its bounded metadata batch Applied;
  // no queued selector is treated as a persisted receipt.

  let mut cache=cache().lock().unwrap_or_else(|e|e.into_inner());
  retain_group(&mut cache,group.to_owned(),Arc::new(members),header,output,prefetch,charge);Ok(())
 })();
 if let Err(error)=result{eprintln!("DM_STORE owner metadata publication fallback: {error}");}
 match required_failure{Some(error)=>Err(error),None=>Ok(())}
}

fn counts(dmb:&impl AssemblyImage)->AllocationCounts {AllocationCounts {strings:dmb.string_count() as u32,variables:dmb.variable_count() as u32,lists:dmb.list_count() as u32,procedures:dmb.proc_count() as u32,references:dmb.reference_count() as u32,instances:dmb.instance_count() as u32}}
fn scalars(witness:&Witness,dmb:Option<&dyn AssemblyImage>,class:u32,resource:Option<&(String,u32)>)->Result<Vec<u64>,String> {
 let mut reads=Vec::new();
 if witness.allocation {
  let defining=match dmb {Some(image)=>image.class(class as usize).map_err(|error|error.to_string())?.lists_and_procs[4],None=>witness.defining_list};
  reads.push(defining as u64);reads.push(dmb.map_or(witness.footer,|image|*image.variable_footer()) as u64);
  for(id,length)in &witness.list_lengths {reads.push(*id as u64);let length=match dmb {Some(image)=>image.list_len(*id).map_err(|error|error.to_string())?,None=>*length};reads.push(length as u64);}
 }
 reads.push(resource.map_or(u64::MAX,|(_,id)|*id as u64));Ok(reads)
}
fn recipe_identity(operations:&[Operation],variable:Option<&VariableRecipe>,property:Option<&PropertyRecipe>,override_value:Option<&OverrideRecipe>)->Option<String>{Some(crate::content_hash::text(crate::content_hash::named(b"",&(operations,variable,property,override_value))?))}
pub(super) fn decode_member(key:&str,bytes:&[u8])->Option<Arc<Plan>>{let plan=decode_plan(bytes)?;(plan.object.semantic_identity==key).then(||Arc::new(plan))}
fn decode_plan(bytes:&[u8])->Option<Plan>{let plan:Plan=rmp_serde::from_slice(bytes).ok()?;if !plan.object.valid()||([plan.variable.is_some(),plan.property.is_some(),plan.override_value.is_some()].into_iter().filter(|present|*present).count()>1)||recipe_identity(&plan.operations,plan.variable.as_ref(),plan.property.as_ref(),plan.override_value.as_ref())?!=plan.object.recipe_identity {return None;}Some(plan)}
pub(super) fn replay_closed_program(program:&[(String,Arc<Plan>)],class:u32,dmb:&mut impl AssemblyImage,strings:&mut StringIndex,resources:&HashMap<String,u32>,metadata:&mut TypeMetadataState,pending:&mut Vec<PendingDynamic>)->Result<(),String> {
 if class as usize>=dmb.class_count()||program.iter().any(|(key,plan)|plan.object.semantic_identity!=*key||!closed_owner_plan(plan,resources)) {return Err("closed owner program witness mismatch".into());}
 // Resolve every typed declaration witness before the first logical write.
 for (_,plan) in program {if let Some(recipe)=&plan.override_value {let Some((_,flags,kind,owner))=override_binding(dmb,class,&recipe.name)?else{return Err("closed override declaration missing".into());};if flags!=recipe.flags||owner!=recipe.owner||flags&3==1||kind!=recipe.declared_kind{return Err("closed override declaration witness mismatch".into());}}}
 for (_,plan) in program {
  let accepted=if let Some(recipe)=&plan.variable {replay_variable(recipe,class,dmb,strings,resources,Some(&mut *metadata),pending)?}else if let Some(recipe)=&plan.property {replay_property(recipe,class,dmb,strings,resources)?}else if let Some(recipe)=&plan.override_value{replay_override(recipe,class,dmb,strings,resources)?}else {false};
  if !accepted {return Err("closed owner program unexpectedly rejected".into());}
 }
 let mut cache=cache().lock().unwrap_or_else(|error|error.into_inner());cache.hits=cache.hits.saturating_add(program.len());Ok(())
}
pub(super) fn replay(source:&str,class:u32,dmb:&mut impl AssemblyImage,strings:&mut StringIndex,resources:&HashMap<String,u32>,mut metadata:Option<&mut TypeMetadataState>,pending:&mut Vec<PendingDynamic>)->Result<bool,String> {
 let Some(owner)=owner(dmb,class)else{return Ok(false);};let key=key(&owner,source);
 let plan=super::declaration_objects::current_plan(&key)?.or_else(||{let mut cache=cache().lock().unwrap_or_else(|error|error.into_inner());cache.misses+=1;cache.rows.get(&key).map(|(plan,_)|Arc::clone(plan))});let Some(plan)=plan else{return Ok(false);};
 if let Some(reads)=&plan.reads{if !reads.validate(dmb,class)?{return Ok(false);}}
 if plan.object.semantic_identity!=key{return Ok(false);}
 if let Some(recipe)=&plan.variable {
  if !replay_variable(recipe,class,dmb,strings,resources,metadata,pending)?{return Ok(false);}
  let mut cache=cache().lock().unwrap_or_else(|error|error.into_inner());cache.misses=cache.misses.saturating_sub(1);cache.hits+=1;return Ok(true);
 }
 if let Some(recipe)=&plan.property {
  if !replay_property(recipe,class,dmb,strings,resources)?{return Ok(false);}
  let mut cache=cache().lock().unwrap_or_else(|error|error.into_inner());cache.misses=cache.misses.saturating_sub(1);cache.hits+=1;return Ok(true);
 }
 if let Some(recipe)=&plan.override_value {if !replay_override(recipe,class,dmb,strings,resources)?{return Ok(false);}let mut cache=cache().lock().unwrap_or_else(|error|error.into_inner());cache.misses=cache.misses.saturating_sub(1);cache.hits+=1;return Ok(true);}
 if resource(source,resources)!=plan.witness.resource{return Ok(false);}for (id,_) in &plan.witness.list_lengths{if let Err(error)=dmb.list_len(*id){if member_source::is_required_source_error(&error){return Err(error.to_string());}return Ok(false);}}
 let scalar_reads=scalars(&plan.witness,Some(dmb),class,resource(source,resources).as_ref())?;
 let observation=WitnessObservation {semantic_identity:&key,recipe_identity:&plan.object.recipe_identity,start:counts(dmb),read_identities:&plan.object.read_identities,scalar_reads:&scalar_reads,unresolved_debug:&[]};
 if metadata.is_none()&&plan.operations.iter().any(|operation|matches!(operation,Operation::StaticId {..})){return Ok(false);}
 let mut next=dmb.string_count() as u32;let mut new=HashMap::<&[u8],u32>::new();let mut observed_strings=Vec::new();
 for operation in &plan.operations {if let Operation::Intern {bytes,id}=operation {
  let observed=strings.0.get(bytes.as_slice())?.or_else(||new.get(bytes.as_slice()).copied()).unwrap_or_else(||{while crate::native_reserved_string_id(next){next+=1;}let assigned=next;next+=1;new.insert(bytes,assigned);assigned});
  let _=id;observed_strings.push(observed);
 }}
 if !plan.object.matches(&observation,std::iter::once(class),observed_strings,std::iter::empty()){return Ok(false);}
 for operation in &plan.operations {match operation {Operation::Intern {bytes,..}=>{strings.intern_bytes(dmb,bytes)?;},Operation::WriteProperty {property,value}=>property.assign(dmb.class_mut(class as usize).map_err(|error|error.to_string())?,*value),Operation::AppendVariable(row)=>{dmb.append_variable(row.clone()).map_err(|error|error.to_string())?;},Operation::AppendList(words)=>{dmb.append_list(words.clone().into()).map_err(|error|error.to_string())?;},Operation::ExtendList {id,words}=>{dmb.extend_list_words(*id,words,false).map_err(|error|error.to_string())?;},Operation::SetFooter(id)=>*dmb.variable_footer_mut()=*id,Operation::StaticId {name,id}=>{metadata.as_deref_mut().unwrap().static_ids.insert(name.clone(),*id)?;}}}
 {let mut cache=cache().lock().unwrap_or_else(|error|error.into_inner());cache.misses=cache.misses.saturating_sub(1);cache.hits+=1;}
 Ok(true)
}
pub(super) fn begin(source:&str,class:u32,dmb:&impl AssemblyImage,resources:&HashMap<String,u32>)->Result<Snapshot,String> {
 let defining_list=dmb.class(class as usize).map_err(|error|error.to_string())?.lists_and_procs[4];let mut list_lengths=Vec::new();
 for id in [defining_list,*dmb.variable_footer()] {if id!=0xffff&&!list_lengths.iter().any(|(other,_)|*other==id) {match dmb.list_len(id){Ok(length)=>list_lengths.push((id,length)),Err(error)if member_source::is_required_source_error(&error)=>return Err(error.to_string()),Err(_)=>{}}}}
 Ok(Snapshot {start:counts(dmb),witness:Witness {allocation:eligible_variable(source),defining_list,variables:dmb.variable_count(),lists:dmb.list_count(),footer:*dmb.variable_footer(),list_lengths,resource:resource(source,resources),initial_values:Some({let id=dmb.class(class as usize).map_err(|error|error.to_string())?.lists_and_procs[3];(id,if id==0xffff{0}else{dmb.list_len(id).map_err(|error|error.to_string())?})})},reads:ReadScope::new(class,source)})
}
fn capture_source<T>(result:std::io::Result<T>)->Result<Option<T>,String>{match result{Ok(value)=>Ok(Some(value)),Err(error)if member_source::is_required_source_error(&error)=>Err(error.to_string()),Err(_)=>Ok(None)}}
pub(super) fn record(source:&str,class:u32,mut snapshot:Snapshot,dmb:&impl AssemblyImage,strings:Vec<procedure_fragments::StringRecipe>,metadata:Option<&TypeMetadataState>)->Result<(),String>{
 let mut reads=snapshot.reads.finish();
 let Some(owner)=owner(dmb,class)else{return Ok(());};let key=key(&owner,source);
 let mut operations=Vec::new();for operation in strings {match operation {procedure_fragments::StringRecipe::Bytes {old_id,bytes}=>operations.push(Operation::Intern {bytes:bytes.to_vec(),id:old_id}),procedure_fragments::StringRecipe::Debug {..}=>return Ok(()),}}
 for (id,length) in &snapshot.witness.list_lengths {let Some(end)=capture_source(dmb.list_len(*id))?else{return Ok(());};if end<*length{return Ok(());}if end>*length {let Some(words)=capture_source(dmb.list_range(*id,*length,end))?else{return Ok(());};operations.push(Operation::ExtendList {id:*id,words});}}
 for id in snapshot.witness.variables..dmb.variable_count() {let Some(row)=capture_source(dmb.variable(id))?else{return Ok(());};operations.push(Operation::AppendVariable(row));}
 for id in snapshot.witness.lists..dmb.list_count() {let Some(words)=capture_source(dmb.list_words(id as u32))?else{return Ok(());};operations.push(Operation::AppendList(words.to_vec()));}
 if *dmb.variable_footer()!=snapshot.witness.footer {operations.push(Operation::SetFooter(*dmb.variable_footer()));}
 if let Some(metadata)=metadata {
  if let Ok(plan)=default_plans::declaration(source) {if plan.is_static||plan.is_const {
   let Ok(name)=class_static_symbol(dmb,class,&plan.name)else{return Ok(());};let Ok(Some(id))=metadata.static_ids.get(&name)else{return Ok(());};
   operations.push(Operation::StaticId {name,id});
  }}
 }
 if let Some((id,length))=snapshot.witness.initial_values {if id!=0xffff&&!snapshot.witness.list_lengths.iter().any(|(other,_)|*other==id){let Some(end)=capture_source(dmb.list_len(id))?else{return Ok(());};if end<length{return Ok(());}if end>length{let Some(words)=capture_source(dmb.list_range(id,length,end))?else{return Ok(());};operations.push(Operation::ExtendList{id,words});}}}
 let override_value=override_recipe(source,class,&snapshot,dmb,&operations);
 let Some(row)=capture_source(dmb.class(class as usize))?else{return Ok(());};
 let name=source.split('=').next().unwrap_or(source).trim();
 let (property,value)=match name {
  "name"=>(ClassProperty::Initial(2),row.initial_ids[2] as u64),"desc"=>(ClassProperty::Initial(3),row.initial_ids[3] as u64),"icon"=>(ClassProperty::Initial(4),row.initial_ids[4] as u64),"icon_state"=>(ClassProperty::Initial(5),row.initial_ids[5] as u64),
  "text"=>(ClassProperty::Text,row.text as u64),"maptext"=>(ClassProperty::Maptext,row.maptext as u64),"suffix"=>(ClassProperty::Suffix,row.suffix as u64),"dir"=>(ClassProperty::Direction,row.direction as u64),"layer"=>(ClassProperty::Layer,row.layer_bits as u64),
  "maptext_width"=>(ClassProperty::Geometry(0),row.maptext_geometry[0] as u64),"maptext_height"=>(ClassProperty::Geometry(1),row.maptext_geometry[1] as u64),"maptext_x"=>(ClassProperty::Geometry(2),row.maptext_geometry[2] as u64),"maptext_y"=>(ClassProperty::Geometry(3),row.maptext_geometry[3] as u64),
  "density"=>(ClassProperty::Flags(2),row.flags&2),"opacity"=>(ClassProperty::Flags(1),row.flags&1),"mouse_opacity"=>(ClassProperty::Flags(0x3000),row.flags&0x3000),"animate_movement"=>(ClassProperty::Flags(0xc400),row.flags&0xc400),
  _ if snapshot.witness.allocation=>(ClassProperty::DefiningList,row.lists_and_procs[4] as u64),_=>return Ok(()),
 };
 let symbolic_property=property_recipe(&property,value,&operations,&snapshot,dmb);
 operations.push(Operation::WriteProperty {property,value});
 let property=symbolic_property;
 let mut variable=variable_recipe(source,class,&snapshot,dmb,metadata);
 if let Some(recipe)=&mut variable {recipe.intern=operations.iter().filter_map(|operation|match operation {Operation::Intern {bytes,..}=>Some(bytes.clone()),_=>None}).collect();}
 if snapshot.witness.allocation&&variable.is_none(){return Ok(());}
 // Symbolic plans do not need duplicate physical writes and old string IDs.
 if variable.is_some()||property.is_some()||override_value.is_some(){operations.clear();}
 let Some(recipe)=recipe_identity(&operations,variable.as_ref(),property.as_ref(),override_value.as_ref())else{return Ok(());};
 let Ok(scalar_reads)=scalars(&snapshot.witness,None,class,snapshot.witness.resource.as_ref())else{return Ok(());};
 let string_ids=operations.iter().filter_map(|operation|if let Operation::Intern {id,..}=operation{Some(*id)}else{None}).collect();
 let object=ObjectWitness {semantic_identity:key.clone(),recipe_identity:recipe,start:snapshot.start,allocation_mask:if snapshot.witness.allocation {AllocationMask::VARIABLES.union(AllocationMask::LISTS)}else{AllocationMask::NONE},symbol_ids:vec![class].into(),string_ids,debug_ids:Vec::new().into(),read_identities:Vec::new().into(),scalar_reads:scalar_reads.into(),unresolved_debug:Vec::new().into()};
 if let Some(reads)=&mut reads{
  use byond_dmb::dmb::ClassReferenceSite as Site;
  // Actual captured family plus executed hooks licenses the narrower v4
  // footprint. A missing hook/unknown path keeps the whole-input fallback.
  let covered=if variable.is_some(){reads.sites.contains(&Site::Declarations)}else if override_value.is_some(){reads.sites.contains(&Site::InitialValues)&&!reads.locals.is_empty()}else{property.is_some()&&!reads.locals.is_empty()};
  reads.closed_source&=covered;
 }
 let plan=Arc::new(Plan {witness:snapshot.witness,object,operations,variable,property,override_value,reads});let mut encoded=dm_store::BoundedBytes::new(64*1024);if plan.serialize(&mut rmp_serde::Serializer::new(&mut encoded).with_struct_map()).is_err(){return Ok(());}let bytes=encoded.into_inner();
 super::declaration_objects::recorded(&key,plan.clone(),&bytes);
 let mut cache=cache().lock().unwrap_or_else(|error|error.into_inner());retain(&mut cache,key.clone(),plan,bytes.len()*2+key.len()+128);
 if cache.store.is_some(){let charge=bytes.len()+key.len()+64;if cache.pending_bytes.saturating_add(charge)>4*1024*1024{flush_locked(&mut cache);}if cache.pending_bytes.saturating_add(charge)>4*1024*1024 {cache.pending.clear();cache.pending_bytes=0;}cache.pending_bytes+=charge;cache.pending.push((key,bytes));}
 Ok(())
}
/// Drop only optional cache ownership before sealing a live producer cohort.
/// Escaped page views and member facades retain their independently charged leases.
static MEMBER_TRIM_EPOCH:std::sync::atomic::AtomicU64=std::sync::atomic::AtomicU64::new(0);
pub(super) fn member_sources_released(){MEMBER_TRIM_EPOCH.fetch_add(1,Ordering::Relaxed);}
pub(super) fn trim_cache_only_member_sources(target:usize)->usize {
 let mut live=member_source::workspace_bytes();
 if live<target{return live;}
 let mut cache=cache().lock().unwrap_or_else(|error|error.into_inner());
 let epoch=MEMBER_TRIM_EPOCH.load(Ordering::Relaxed);
 // Other escaped source handles can disappear without changing allocated bytes.
 // Periodically retry even when no explicit owner/cache release was observed.
 if cache.failed_member_trim==Some((epoch,live,target))&&cache.member_trim_skips<15{cache.member_trim_skips+=1;return live;}
 cache.member_trim_skips=0;
 let before=live;let count=cache.group_order.len();let mut retained=0usize;
 for _ in 0..count {
  if live<target{break;}
  let Some(key)=cache.group_order.pop_front()else{break;};
  let removable=cache.groups.get(&key).is_some_and(|(members,_,_,_,_)|Arc::strong_count(members)==1);
  if removable {
   if let Some((_,_,_,_,charge))={member_sources_released();cache.groups.remove(&key)}{cache.group_bytes=cache.group_bytes.saturating_sub(charge);}
   live=member_source::workspace_bytes();
  }else if cache.groups.contains_key(&key){cache.group_order.push_back(key);retained+=1;}
 }
 // Restore the relative LRU order of retained entries after a bounded scan.
 cache.group_order.rotate_right(retained);
 cache.failed_member_trim=if live>=target&&live==before{Some((MEMBER_TRIM_EPOCH.load(Ordering::Relaxed),live,target))}else{None};
 live
}
pub(super) fn member_workspace_bytes()->usize{member_source::workspace_bytes()}
pub(super) fn resident_bytes()->usize{let cache=cache().lock().unwrap_or_else(|error|error.into_inner());member_source::workspace_bytes()+{let mut stages=HashSet::new();cache.groups.values().filter_map(|(members,_,_,_,_)|members.ownership()).chain(cache.reader_epoch.iter().map(|epoch|&epoch.stage)).filter(|stage|stages.insert(Arc::as_ptr(stage) as usize)).map(|stage|stage.retained_bytes()).sum::<usize>()}+cache.reader_epoch.as_ref().map_or(0,|_|std::mem::size_of::<ReaderEpoch>()+256)+cache.packed.as_ref().map_or(0,dm_store::PackedRecords::retained_index_bytes)+cache.bytes+cache.pending_bytes+cache.group_bytes+cache.group_order.iter().map(|key|key.capacity()+32).sum::<usize>()+cache.order.iter().map(|key|key.capacity()+32).sum::<usize>()+cache.missing.iter().map(|key|key.len()+40).sum::<usize>()+cache.group_absent.iter().map(|key|key.capacity()+40).sum::<usize>()+cache.group_absent.capacity()*std::mem::size_of::<String>()}
pub(super) fn trim(){let mut cache=cache().lock().unwrap_or_else(|error|error.into_inner());cache.reader_epoch=None;flush_locked(&mut cache);cache.rows.clear();cache.order.clear();cache.missing.clear();cache.bytes=0;member_sources_released();cache.groups.clear();cache.group_order.clear();cache.group_absent.clear();cache.group_bytes=0;if let Some(store)=&cache.packed{store.clear_index_cache();}}

pub(super) fn stats()->(usize,usize){let cache=cache().lock().unwrap_or_else(|error|error.into_inner());(cache.hits,cache.misses)}

/// Bounded-cache eviction recovery, separate from semantic operation reuse.
pub(super) fn owner_demand_stats()->(usize,usize){let cache=cache().lock().unwrap_or_else(|error|error.into_inner());(cache.group_demand_reads,cache.group_demand_hits)}

#[path="owner_artifact_context.rs"] mod owner_artifact_context;
pub(crate) use owner_artifact_context::OwnerArtifactContext;
