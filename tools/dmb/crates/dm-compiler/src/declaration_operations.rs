//! Typed declaration operation plans with exact replay witnesses. Unsupported
//! mutation families continue deriving normally; no unobserved table patch is
//! accepted. The same immutable plan can back declaration pages and analysis.
use super::*;
use dm_output::assembly::AssemblyImage;
use std::sync::{Mutex,OnceLock};
use std::collections::{VecDeque,BTreeSet};
use sha2::{Digest,Sha256};
use serde::{Serialize,Deserialize};
use dm_store::{Store,Key};
use dm_output::object_directory::{AllocationCounts,AllocationMask,ObjectWitness,WitnessObservation,OwnedReference,OwnedTable};
const NAMESPACE:&str="typed-declaration-operations-v6";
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
  if !matches!(self.version,1|2|3|4)||self.writes.as_ref().is_some_and(|writes|writes.len()>15)||self.locals.len()>4096||self.sites.iter().any(|site|!matches!(site,byond_dmb::dmb::ClassReferenceSite::Declarations|byond_dmb::dmb::ClassReferenceSite::InitialValues|byond_dmb::dmb::ClassReferenceSite::Overrides)){return Ok(false);}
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
pub(super) fn consumed_sites(reads:&[DeclarationReadSet])->Option<Vec<byond_dmb::dmb::ClassReferenceSite>>{if reads.is_empty()||reads.len()>4096{return None;}let mut sites=Vec::new();for read in reads{if !matches!(read.version,2|3|4)||!read.closed_source||read.writes.is_none(){return None;}for site in &read.sites{if !sites.contains(site){sites.push(*site);}}}Some(sites)}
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
impl DeclarationReadSet{pub fn writes(&self,site:byond_dmb::dmb::ClassReferenceSite)->bool{matches!(self.version,2|3|4)&&self.writes.as_ref().is_some_and(|writes|writes.contains(&site))}pub fn retained_bytes(&self)->usize{std::mem::size_of::<Self>()+(self.sites.capacity()+self.writes.as_ref().map_or(0,Vec::capacity))*std::mem::size_of::<byond_dmb::dmb::ClassReferenceSite>()+self.locals.capacity()*std::mem::size_of::<LocalRead>()+self.locals.iter().map(|read|read.owner.capacity()+read.name.capacity()).sum::<usize>()}}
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
 if list!=0xffff&&image.list_mut(list).is_err(){return Ok(false);}image.class_mut(class as usize).map_err(|error|error.to_string())?;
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
 if defining!=0xffff&&dmb.list_mut(defining).is_err(){return Ok(false);}
 if recipe.static_name.is_some()&&footer!=0xffff&&dmb.list_mut(footer).is_err(){return Ok(false);}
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
}
#[derive(Serialize)]
struct BorrowedOwnerMetadata<'a> {
 version:u8, ordered_keys:&'a [String],members:&'a [member_source::MemberLocator],
 header:Option<&'a dm_output::class_recipe::SymbolicClassRecipe>,
 output:Option<&'a declaration_objects::OwnerOutput>,prefetch:Option<&'a ClosedPrefetch>,
}
#[derive(Default)]
struct Cache {groups:HashMap<String,(OwnerMemberBytes,Option<Arc<dm_output::class_recipe::SymbolicClassRecipe>>,Option<Arc<declaration_objects::OwnerOutput>>,Option<ClosedPrefetch>,usize)>,group_bytes:usize,group_order:VecDeque<String>,group_absent:HashSet<String>,group_demand_reads:usize,group_demand_hits:usize,group_store:Option<dm_store::PackedRecords>,modern_group_store:Option<dm_store::PackedRecords>,group_pending:Vec<(String,Vec<u8>)>,group_pending_bytes:usize,group_barriers:HashMap<usize,dm_output::wire_image::CodePublicationBarrier>,root:Option<std::path::PathBuf>,store:Option<Store>,packed:Option<dm_store::PackedRecords>,rows:HashMap<String,(Arc<Plan>,usize)>,order:VecDeque<String>,missing:HashSet<String>,bytes:usize,pending:Vec<(String,Vec<u8>)>,pending_bytes:usize,hits:usize,misses:usize}
#[derive(Serialize,Deserialize)]
struct OwnerEnvelope {members:Vec<(String,Vec<u8>)>,header:Option<dm_output::class_recipe::SymbolicClassRecipe>,#[serde(default)] output:Option<declaration_objects::OwnerOutput>,#[serde(default)] prefetch:Option<ClosedPrefetch>}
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
// Borrow current producer payloads; the positional envelope stays reader-compatible.
#[derive(Serialize)]
struct BorrowedOwnerEnvelope<'a> {
 members: &'a [(&'a str, std::borrow::Cow<'a, [u8]>)],
 header: Option<&'a dm_output::class_recipe::SymbolicClassRecipe>,
 output: Option<&'a declaration_objects::OwnerOutput>,
 prefetch: Option<&'a ClosedPrefetch>,
}
fn encode_owner<T:Serialize>(value:&T,named:bool)->Result<Vec<u8>,rmp_serde::encode::Error> {
 let mut sink=dm_store::BoundedBytes::new(1024*1024);
 if named {value.serialize(&mut rmp_serde::Serializer::new(&mut sink).with_struct_map())?;}
 else {value.serialize(&mut rmp_serde::Serializer::new(&mut sink))?;}
 Ok(sink.into_inner())
}
fn cache()->&'static Mutex<Cache>{static CACHE:OnceLock<Mutex<Cache>>=OnceLock::new();CACHE.get_or_init(||Mutex::new(Cache::default()))}
pub(super) fn key(owner:&str,source:&str)->String {let mut hash=Sha256::new();hash.update(env!("DM_EMISSION_FINGERPRINT"));hash.update((owner.len() as u64).to_le_bytes());hash.update(owner);hash.update(source);format!("{:x}",hash.finalize())}
fn owner(dmb:&impl AssemblyImage,id:u32)->Option<String>{String::from_utf8(dmb.string_value(dmb.class(id as usize).ok()?.path_string_id()).ok()??.to_vec()).ok()}
fn resource(source:&str,resources:&HashMap<String,u32>)->Option<(String,u32)>{let(name,value)=source.split_once('=')?;if name.trim()!="icon"&&!name.trim().starts_with("var/"){return None;}let path=value.trim().strip_prefix('\'')?.strip_suffix('\'')?.replace('\\',"/");Some((path.clone(),*resources.get(&path)?))}
fn numeric(value:&str)->bool {value.bytes().any(|byte|byte.is_ascii_digit())&&value.bytes().all(|byte|byte.is_ascii_digit()||matches!(byte,b'.'|b'+'|b'-'|b'e'|b'E'))&&value.parse::<f32>().is_ok()}
/// Purity is syntactic: no symbol lookup, calls, mutation, or type binding.
/// Normal semantic evaluation still determines the value on the first build.
fn closed_arithmetic(value:&str)->bool {
 if !value.bytes().any(|byte|byte.is_ascii_digit()){return false;}
 // Cheap rejection prevents parsing ordinary named defaults during prefetch.
 if !value.bytes().all(|byte|byte.is_ascii_digit()||byte.is_ascii_whitespace()||matches!(byte,b'.'|b'e'|b'E'|b'+'|b'-'|b'*'|b'/'|b'%'|b'&'|b'|'|b'^'|b'~'|b'!'|b'<'|b'>'|b'='|b'('|b')'|b'?'|b':')){return false;}
 fn closed(expr:&dm_syntax::Expr)->bool {use dm_syntax::ExprKind;match &expr.kind {
  ExprKind::Literal(text)=>numeric(text),ExprKind::Group(value)=>closed(value),
  ExprKind::Unary {op,value}=>matches!(op.as_str(),"+"|"-"|"~"|"!")&&closed(value),
  ExprKind::Binary {op,lhs,rhs}=>matches!(op.as_str(),"+"|"-"|"*"|"/"|"%"|"**"|"&"|"|"|"^"|"<<"|">>"|"=="|"!="|"<"|">"|"<="|">="|"&&"|"||")&&closed(lhs)&&closed(rhs),
  ExprKind::Conditional {condition,then_value,else_value}=>closed(condition)&&closed(then_value)&&closed(else_value),_=>false,
 }}
 const_eval::parsed_expression(value).is_some_and(|expr|closed(&expr))
}
fn closed_expression(source:&str)->bool {
 fn closed(expr:&dm_syntax::Expr,depth:usize)->bool {
  if depth>64{return false;}use dm_syntax::ExprKind;
  match &expr.kind {
   ExprKind::Literal(value)=>literal_scalar(value),ExprKind::Ident(name)=>name=="null",
   ExprKind::Group(value)=>closed(value,depth+1),
   ExprKind::Unary {op,value}=>matches!(op.as_str(),"+"|"-"|"~"|"!")&&closed(value,depth+1),
   ExprKind::Binary {op,lhs,rhs}=>matches!(op.as_str(),"="|"+"|"-"|"*"|"/"|"%"|"**"|"&"|"|"|"^"|"<<"|">>"|"=="|"!="|"<"|">"|"<="|">="|"&&"|"||")&&closed(lhs,depth+1)&&closed(rhs,depth+1),
   ExprKind::Call {callee,args}=>matches!(&callee.kind,ExprKind::Ident(name) if name=="list")&&args.iter().all(|arg|closed(arg,depth+1)),_=>false,
  }
 }
 const_eval::parsed_expression(source).is_some_and(|expr|closed(&expr,0))
}
fn closed_list(source:&str)->bool{source.trim_start().starts_with("list(")&&closed_expression(source)}
fn closed_producer_source(source:&str)->bool{eligible(source)&&closed_expression(source.split_once('=').map_or("null",|(_,value)|value.trim()))}
fn literal_scalar(value:&str)->bool {value=="null"||numeric(value)||(value.len()>=2&&value.starts_with('"')&&value.ends_with('"')&&!value[1..value.len()-1].contains(['[',']','\\','"']))||(value.len()>=2&&value.starts_with('\'')&&value.ends_with('\''))}
fn literal(value:&str)->bool {value=="null"||numeric(value)||closed_arithmetic(value)||(value.len()>=2&&value.starts_with('"')&&value.ends_with('"')&&!value[1..value.len()-1].contains(['[',']','\\','"']))||(value.len()>=2&&value.starts_with('\'')&&value.ends_with('\''))}
pub(super) fn eligible_variable(source:&str)->bool {let (name,value)=source.split_once('=').unwrap_or((source,"null"));name.trim().starts_with("var/")&&!name.contains(['[',']'])&&(literal(value.trim())||closed_list(value.trim()))}
pub(super) fn eligible(source:&str)->bool {
 if eligible_variable(source){return true;}
 let Some((name,value))=source.split_once('=')else{return false;};let name=name.trim();let value=value.trim();
 match name {
  "name"|"desc"|"icon_state"|"maptext"|"text"|"suffix"=>value=="null"||(value.len()>=2&&value.starts_with('"')&&value.ends_with('"')&&!value[1..value.len()-1].contains(['[',']','\\','"'])),
  "icon"=>value=="null"||(value.len()>=2&&value.starts_with('\'')&&value.ends_with('\'')),
  "density"|"opacity"|"layer"|"dir"|"maptext_width"|"maptext_height"|"maptext_x"|"maptext_y"|"mouse_opacity"|"animate_movement"=>numeric(value),
  _=>false,
 }
}
fn flush_groups_locked(cache:&mut Cache) {
 if cache.group_pending.is_empty(){return;}
 for barrier in cache.group_barriers.values(){if barrier.commit().is_err(){return;}}
 if let Some(store)=&cache.group_store {if matches!(store.write_many(&cache.group_pending,None),Ok(dm_store::Commit::Applied)){cache.group_pending.clear();cache.group_pending_bytes=0;cache.group_barriers.clear();}store.clear_index_cache();}
}
fn flush_locked(cache:&mut Cache){if cache.pending.is_empty(){return;}if let Some(store)=&cache.packed {if !matches!(store.write_many(&cache.pending,None),Ok(dm_store::Commit::Applied)){return;}}cache.pending.clear();cache.pending_bytes=0;}
pub(super) fn flush(){let mut cache=cache().lock().unwrap_or_else(|error|error.into_inner());flush_locked(&mut cache);flush_groups_locked(&mut cache);}
pub(super) fn bind(root:&Path){let mut cache=cache().lock().unwrap_or_else(|error|error.into_inner());if cache.root.as_deref()==Some(root){return;}flush_locked(&mut cache);flush_groups_locked(&mut cache);let store=Store::open(root.join("declaration-operations.redb")).ok();let packed=store.clone().and_then(|store|dm_store::PackedRecords::new(store,format!("{NAMESPACE}-packed-v1")).ok());let group_store=store.clone().and_then(|store|dm_store::PackedRecords::new(store,"typed-owner-operations-v1").ok());let modern_group_store=store.clone().and_then(|store|dm_store::PackedRecords::new(store,"typed-owner-operations-v2").ok());*cache=Cache {root:Some(root.to_owned()),store,packed,group_store,modern_group_store,..Default::default()};}
fn retain(cache:&mut Cache,key:String,plan:Arc<Plan>,size:usize){
 if size>LIMIT{return;}let existing=cache.rows.remove(&key);let mut queued=existing.is_some();if let Some((_,old))=&existing {cache.bytes=cache.bytes.saturating_sub(*old);}
 while cache.bytes.saturating_add(size)>LIMIT {let Some(old)=cache.order.pop_front()else{break;};if old==key {queued=false;}if let Some((_,charge))=cache.rows.remove(&old){cache.bytes=cache.bytes.saturating_sub(charge);}}
 if !queued{cache.order.push_back(key.clone());}cache.bytes+=size;cache.missing.remove(&key);cache.rows.insert(key,(plan,size));
}
pub(super) fn prefetch(plans:&[Arc<default_plans::OwnerDeclarationPlan>])->Result<(),String> {

 let _timing=declaration_objects::timing(9);
 let mut cache=cache().lock().unwrap_or_else(|error|error.into_inner());let Some(store)=cache.store.clone()else{return Ok(());};let packed=cache.packed.clone();
 // Absence hints live only for this bounded prefetch/consumption window. They
 // never authorize output and are renewed on the next authoritative read.
 cache.group_absent.clear();
 let owners:Vec<_>=plans.iter().map(|plan|&plan.operation_keys).collect();
 let group_keys:Vec<_>=owners.iter().map(|keys|owner_key(keys)).collect();
 let requested:Vec<_>=group_keys.iter().zip(&owners).filter(|(key,keys)|!keys.is_empty()&&!cache.groups.contains_key(*key)).map(|(key,_)|key.clone()).collect();
 if let Some(groups)=cache.group_store.clone() {
  // Publication pages are SHA ordered; source-order prefix reads repeatedly
  // reload the same pages. Generic grouped reads visit each addressed page
  // once per bounded window, and budget splits retain optional miss behavior.
  read_owner_groups(&mut cache,&groups,&requested)?;
  groups.clear_index_cache();
 }
 let grouped_keys:HashSet<_>=group_keys.iter().filter_map(|key|cache.groups.get(key)).flat_map(|(plans,_,_,_,_)|plans.keys().cloned()).collect();
 let keys:Vec<_>=owners.iter().flat_map(|keys|keys.iter().map(|key|Key::new(NAMESPACE,key.clone()))).filter(|key|!grouped_keys.contains(&key.name)&&!cache.rows.contains_key(&key.name)&&!cache.missing.contains(&key.name)).collect();
 for batch in keys.chunks(4096){default_plans::read_named_stage(packed.as_ref(),&store,batch,64*1024,4*1024*1024,&mut |key,bytes|{if let Some(bytes)=bytes {if let Some(plan)=decode_plan(&bytes){retain(&mut cache,key.name.clone(),Arc::new(plan),bytes.len()*2+key.name.len()+128);return;}}if cache.missing.len()<16_384 {cache.missing.insert(key.name.clone());}});}
 Ok(())
}
fn read_owner_groups(cache:&mut Cache,legacy:&dm_store::PackedRecords,keys:&[String])->Result<(),String> {
 if keys.is_empty(){return Ok(());}
 let Some(records)=cache.modern_group_store.clone()else{read_legacy_owner_groups(cache,legacy,keys);return Ok(());};
 for batch in keys.chunks(4) {
  read_modern_owner_window(cache,&records,legacy,batch)?;
 }
 Ok(())
}
// Release only optional cache references on pressure. Escaped source/payload
// leases remain charged and can still force the conservative derivation path.
fn reserve_owner_scratch(cache:&mut Cache,bytes:usize)->std::io::Result<dm_work::retained_memory::AllocationReservation>{
 loop{match member_source::reserve_scratch(bytes){Ok(lease)=>return Ok(lease),Err(error)if error.kind()==std::io::ErrorKind::Unsupported&&!member_source::is_required_source_error(&error)=>{
  let Some(key)=cache.group_order.pop_front()else{return Err(error);};
  if let Some((_,_,_,_,charge))=cache.groups.remove(&key){cache.group_bytes=cache.group_bytes.saturating_sub(charge);}
 },Err(error)=>return Err(error)}}
}
fn owner_metadata_scaffolding(bytes:&[u8])->std::io::Result<usize>{
 let mut fields=owner_budget::Array::new(bytes,6)?;
 if fields.len()!=6{return Err(std::io::Error::new(std::io::ErrorKind::InvalidData,"owner metadata field count"));}
 fields.next()?;
 let ordered=owner_budget::Array::new(fields.next()?.ok_or_else(||std::io::Error::new(std::io::ErrorKind::InvalidData,"owner ordered keys absent"))?,4096)?.len();
 let members=owner_budget::Array::new(fields.next()?.ok_or_else(||std::io::Error::new(std::io::ErrorKind::InvalidData,"owner member locators absent"))?,4096)?.len();
 while fields.next()?.is_some(){}fields.finish()?;
 Ok((ordered+members).saturating_mul(64).saturating_add(4096))
}
fn read_modern_owner_window(cache:&mut Cache,records:&dm_store::PackedRecords,legacy:&dm_store::PackedRecords,keys:&[String])->Result<(),String> {
 let transport=match reserve_owner_scratch(cache,1024*1024){Ok(lease)=>lease,Err(error)if error.kind()==std::io::ErrorKind::Unsupported=>return Ok(()),Err(error)=>return Err(error.to_string())};
 let stage=Arc::new(records.store().begin_producer_stage(None).map_err(|e|e.to_string())?);
 let rows=match records.read_many_owned_receipts(keys,1024*1024,1024*1024,&stage,None) {
  Ok(rows)=>rows,
  Err(error)if error.kind()==std::io::ErrorKind::InvalidInput&&keys.len()>1=>{
   drop(stage);drop(transport);let middle=keys.len()/2;read_modern_owner_window(cache,records,legacy,&keys[..middle])?;
   return read_modern_owner_window(cache,records,legacy,&keys[middle..]);
  },Err(error)=>return Err(format!("owner metadata source: {error}")),
 };
 if rows.len()!=keys.len(){return Err("owner metadata source extent".into());}
 let mut missing=Vec::new();
 let mut selected=Vec::new();
 for (key,row) in keys.iter().zip(rows) {
  let Some((bytes,_receipt))=row else{missing.push(key.clone());continue;};
  let root=std::str::from_utf8(&bytes).map_err(|e|e.to_string())?;
  if !root.strip_prefix("owner-metadata:").is_some_and(|sha|sha.len()==64&&sha.bytes().all(|b|b.is_ascii_digit()||(b'a'..=b'f').contains(&b))){return Err("owner metadata selector malformed".into());}
  selected.push((key,root.to_owned()));
 }
 let names:Vec<_>=selected.iter().map(|(_,root)|root.clone()).collect();
 let metadata=match records.read_many_owned_receipts(&names,1024*1024,1024*1024,&stage,None){Ok(rows)=>rows,Err(error)if error.kind()==std::io::ErrorKind::InvalidInput&&keys.len()>1=>{drop(stage);drop(transport);drop(selected);drop(names);let middle=keys.len()/2;read_modern_owner_window(cache,records,legacy,&keys[..middle])?;return read_modern_owner_window(cache,records,legacy,&keys[middle..]);},Err(error)=>return Err(error.to_string())};
 if metadata.len()!=selected.len(){return Err("owner metadata extent mismatch".into());}
 for ((key,root),row) in selected.into_iter().zip(metadata) {
  let Some((bytes,_receipt))=row else{return Err("owned owner metadata missing".into());};
  if format!("owner-metadata:{:x}",Sha256::digest(&bytes))!=root{return Err("owner metadata payload digest".into());}
  let allowance=owner_budget::allocation_bound(&bytes).map_err(|e|e.to_string())?.ok_or("owner metadata framing unsupported")?;
  if allowance>4*1024*1024{continue;}
  let scaffolding=owner_metadata_scaffolding(&bytes).map_err(|e|e.to_string())?;
  let _scratch=match reserve_owner_scratch(cache,allowance.saturating_add(scaffolding)){Ok(lease)=>lease,Err(error)if error.kind()==std::io::ErrorKind::Unsupported=>continue,Err(error)=>return Err(error.to_string())};
  let value:OwnerMetadata=rmp_serde::from_slice(&bytes).map_err(|e|format!("owner metadata decode: {e}"))?;
  let expected=&value.ordered_keys;let member_keys:HashSet<_>=value.members.iter().map(|row|row.key()).collect();let expected_keys:HashSet<_>=expected.iter().map(String::as_str).collect();
  if value.version!=2||expected.len()>4096||member_keys!=expected_keys||member_keys.len()!=value.members.len()||owner_key(expected)!=*key
    ||value.header.as_ref().is_some_and(|row|!row.valid())||value.output.as_ref().is_some_and(|row|!row.recipe.valid()){
   return Err("owner metadata source identity mismatch".into());
  }
  let future=match reserve_owner_scratch(cache,member_source::MemberSet::metadata_reservation_bound(&value.members)){Ok(lease)=>lease,Err(error)if error.kind()==std::io::ErrorKind::Unsupported=>continue,Err(error)=>return Err(error.to_string())};
  // open rechecks the same live account. This pre-admission evicts cache refs
  // without retaining an estimate as source truth or double-charging the row.
  drop(future);
  let members=match member_source::MemberSet::open(records.clone(),Arc::clone(&stage),value.members) {
   Ok(members)=>members,
   Err(error)if error.kind()==std::io::ErrorKind::Unsupported&&!member_source::is_required_source_error(&error)=>continue,
   Err(error)=>return Err(format!("owner member source: {error}")),
  };
  let charge=bytes.len().saturating_mul(2).saturating_add(members.resident_bytes());
  retain_group(cache,key.clone(),Arc::new(members),value.header.map(Arc::new),value.output.map(Arc::new),value.prefetch,charge);
 }
 if !missing.is_empty(){read_legacy_owner_groups(cache,legacy,&missing);}
 Ok(())
}
fn read_legacy_owner_groups(cache:&mut Cache,store:&dm_store::PackedRecords,keys:&[String]) {
 if keys.is_empty(){return;}
 let read_timing=declaration_objects::timing(10);let rows=match store.read_many(keys,1024*1024,4*1024*1024,None) {
  Ok(rows)=>rows,
  Err(error) if error.kind()==std::io::ErrorKind::InvalidInput&&keys.len()>1=>{
   let middle=keys.len()/2;read_legacy_owner_groups(cache,store,&keys[..middle]);read_legacy_owner_groups(cache,store,&keys[middle..]);return;
  }
  Err(_)=>return,
 };
 drop(read_timing);let _decode_timing=declaration_objects::timing(11);
 for (group,bytes) in keys.iter().zip(rows) {
  let Some(bytes)=bytes else{if cache.group_absent.len()<1024 {cache.group_absent.insert(group.clone());}continue;};
  cache.group_absent.remove(group);
  let (rows,header,output,prefetch)=match rmp_serde::from_slice::<OwnerEnvelope>(&bytes) {Ok(envelope)=>(envelope.members,envelope.header.filter(|recipe|recipe.valid()).map(Arc::new),envelope.output.filter(|output|output.recipe.valid()).map(Arc::new),envelope.prefetch),Err(_)=>match rmp_serde::from_slice::<Vec<(String,Vec<u8>)>>(&bytes){Ok(rows)=>(rows,None,None,None),Err(_)=>continue}};
  let expected:Vec<_>=rows.iter().map(|(key,_)|key.clone()).collect();if owner_key(&expected)!=*group {continue;}
  // The envelope and output/header proof are authenticated now; member
  // operation schemas are decoded only if that member is actually consumed.
  // Failed optional member proofs take the ordinary derivation path.
  let members:HashMap<_,_>=rows.into_iter().map(|(key,bytes)|(key,Arc::<[u8]>::from(bytes))).collect();
  let Ok(members)=member_source::MemberSet::from_resident(members)else{continue;};
  let charge=bytes.len().saturating_mul(2).saturating_add(members.resident_bytes());
  retain_group(cache,group.clone(),Arc::new(members),header,output,prefetch,charge);
 }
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
pub(super) fn owner_key(keys:&[String])->String {let mut hash=Sha256::new();hash.update(b"closed-owner-operations-v1");hash.update(env!("DM_EMISSION_FINGERPRINT"));for key in keys {hash.update((key.len() as u64).to_le_bytes());hash.update(key);}format!("{:x}",hash.finalize())}
fn retain_group(cache:&mut Cache,key:String,plans:OwnerMemberBytes,header:Option<Arc<dm_output::class_recipe::SymbolicClassRecipe>>,output:Option<Arc<declaration_objects::OwnerOutput>>,prefetch:Option<ClosedPrefetch>,charge:usize) {
 let prefetch=prefetch.filter(|value|value.charge()<=64*1024);let charge=charge.saturating_add(prefetch.as_ref().map_or(0,ClosedPrefetch::charge));
 cache.group_absent.remove(&key);
 if charge>LIMIT {return;}if let Some((_,_,_,_,old))=cache.groups.remove(&key){cache.group_bytes=cache.group_bytes.saturating_sub(old);cache.group_order.retain(|old|old!=&key);}
 while cache.group_bytes.saturating_add(charge)>LIMIT {let Some(old)=cache.group_order.pop_front()else{break;};if let Some((_,_,_,_,charge))=cache.groups.remove(&old){cache.group_bytes=cache.group_bytes.saturating_sub(charge);}}
 cache.group_bytes+=charge;cache.group_order.push_back(key.clone());cache.groups.insert(key,(plans,header,output,prefetch,charge));
}
pub(super) fn owner_plans(group:&str,keys:&[String])->Result<(HashMap<String,Arc<Plan>>,OwnerMemberBytes,Option<Arc<dm_output::class_recipe::SymbolicClassRecipe>>,Option<Arc<declaration_objects::OwnerOutput>>,Option<Arc<OwnedClosedPrefetch>>,bool),String> {

 let mut cache=cache().lock().unwrap_or_else(|error|error.into_inner());
 // Prefetch is speculative and larger than the bounded resident envelope cache.
 // An evicted group is still a durable recipe, not a derivation miss. Restore it
 // at consumption through the same authenticated/schema-checked packed reader;
 // the existing retention budget remains authoritative for decoded envelopes.
 if !cache.groups.contains_key(group)&&!cache.group_absent.contains(group)&&!keys.is_empty()&&owner_key(keys)==group {
  if let Some(store)=cache.group_store.clone() {
   cache.group_demand_reads=cache.group_demand_reads.saturating_add(1);
   read_owner_groups(&mut cache,&store,&[group.to_owned()])?;
   if cache.groups.contains_key(group){cache.group_demand_hits=cache.group_demand_hits.saturating_add(1);}
  }
 }
 if let Some((members,header,output,prefetch,_))=cache.groups.get(group) {let receipt=prefetch.as_ref().and_then(|proof|OwnedClosedPrefetch::new(members,proof));return Ok((HashMap::new(),Arc::clone(members),header.clone(),output.clone(),receipt,true));}
 Ok((keys.iter().filter_map(|key|cache.rows.get(key).map(|(plan,_)|(key.clone(),plan.clone()))).collect(),Arc::new(member_source::MemberSet::default()),None,None,None,false))
}
pub(super) fn publish_owner(group:&str,expected:&[String],plans:&HashMap<String,Arc<Plan>>,encoded:&HashMap<String,Vec<u8>>,inherited:&OwnerMemberBytes,header:Option<Arc<dm_output::class_recipe::SymbolicClassRecipe>>,output:Option<Arc<declaration_objects::OwnerOutput>>)->Result<(),String> {
 if expected.is_empty()||expected.iter().any(|key|!plans.contains_key(key)&&!inherited.contains_key(key)){return Ok(());}
 let mut required_failure=None;
 let result=(||->Result<(),String>{
  let _producer_scratch=member_source::reserve_scratch(1024*1024+expected.len().saturating_mul(256)+4096).map_err(|e|e.to_string())?;
  let mut changed=HashMap::new();let mut total=0usize;
  for key in expected {
   let bytes=if let Some(bytes)=encoded.get(key){Some(Arc::<[u8]>::from(bytes.as_slice()))}
    else if inherited.contains_key(key){None}
    else{Some(Arc::<[u8]>::from(encode_owner(plans[key].as_ref(),true).map_err(|e|e.to_string())?))};
   if let Some(bytes)=bytes{total=total.saturating_add(bytes.len()+key.len()+128);if total>1024*1024{return Ok(());}changed.insert(key.clone(),bytes);}
  }
  let prefetch=closed_prefetch(expected,plans).or_else(||if !encoded.is_empty()||!plans.is_empty(){None}else{cache().lock().unwrap_or_else(|e|e.into_inner()).groups.get(group).and_then(|(_,_,_,observation,_)|observation.clone())});
  let records=cache().lock().unwrap_or_else(|e|e.into_inner()).modern_group_store.clone();
  let Some(records)=records else{return Ok(());};
  let stage=Arc::new(records.store().begin_producer_stage(None).map_err(|e|e.to_string())?);
  let mut seen=HashSet::new();let unique_expected:Vec<_>=expected.iter().filter(|key|seen.insert(key.as_str())).cloned().collect();
  let (members,locators,children)=member_source::MemberSet::capture_owned(&records,&stage,&unique_expected,&changed,inherited).map_err(|e|{if member_source::is_required_source_error(&e){required_failure=Some(e.to_string());}e.to_string()})?;
  drop(changed);drop(unique_expected);drop(seen);drop(_producer_scratch);
  let _metadata_scratch=member_source::reserve_scratch(1024*1024+locators.len().saturating_mul(256)+4096).map_err(|e|e.to_string())?;
  let bytes=encode_owner(&BorrowedOwnerMetadata {version:2,ordered_keys:expected,members:&locators,header:header.as_deref(),output:output.as_deref(),prefetch:prefetch.as_ref()},false).map_err(|e|e.to_string())?;
  let barrier=output.as_ref().and_then(|output|output.physical.publication_barrier());
  if let Some(barrier)=&barrier{barrier.commit().map_err(|e|e.to_string())?;}
  let root=format!("owner-metadata:{:x}",Sha256::digest(&bytes));
  let edges=BTreeMap::from([(records.locator_key(&root),children)]);
  if records.write_many_borrowed_owned(&[(&root,&bytes)],&edges,&stage,None).map_err(|e|e.to_string())?!=dm_store::Commit::Applied{return Err("owner metadata publication conflicted".into());}
  let selector_edges=BTreeMap::from([(records.locator_key(group),vec![records.locator_key(&root)])]);
  if records.write_many_with_external_dependencies(&[(group.to_owned(),root.into_bytes())],&selector_edges,None).map_err(|e|e.to_string())?!=dm_store::Commit::Applied{return Err("owner metadata selector publication conflicted".into());}
  // The same protected optional input locator owns its immutable child pages;
  // newly written children can retire only after that parent is Applied.
  stage.mark_complete_packed_members(None).map_err(|e|e.to_string())?;
  let charge=bytes.len().saturating_mul(2).saturating_add(members.resident_bytes());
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
 if resource(source,resources)!=plan.witness.resource||plan.witness.list_lengths.iter().any(|(id,_)|dmb.list_len(*id).is_err()){return Ok(false);}
 let scalar_reads=scalars(&plan.witness,Some(dmb),class,resource(source,resources).as_ref())?;
 let observation=WitnessObservation {semantic_identity:&key,recipe_identity:&plan.object.recipe_identity,start:counts(dmb),read_identities:&plan.object.read_identities,scalar_reads:&scalar_reads,unresolved_debug:&[]};
 if metadata.is_none()&&plan.operations.iter().any(|operation|matches!(operation,Operation::StaticId {..})){return Ok(false);}
 let mut next=dmb.string_count() as u32;let mut new=HashMap::<&[u8],u32>::new();let mut observed_strings=Vec::new();
 for operation in &plan.operations {if let Operation::Intern {bytes,id}=operation {
  let observed=strings.0.get(bytes.as_slice())?.or_else(||new.get(bytes.as_slice()).copied()).unwrap_or_else(||{while crate::native_reserved_string_id(next){next+=1;}let assigned=next;next+=1;new.insert(bytes,assigned);assigned});
  let _=id;observed_strings.push(observed);
 }}
 if !plan.object.matches(&observation,std::iter::once(class),observed_strings,std::iter::empty()){return Ok(false);}
 for operation in &plan.operations {match operation {Operation::Intern {bytes,..}=>{strings.intern_bytes(dmb,bytes)?;},Operation::WriteProperty {property,value}=>property.assign(dmb.class_mut(class as usize).map_err(|error|error.to_string())?,*value),Operation::AppendVariable(row)=>{dmb.append_variable(row.clone()).map_err(|error|error.to_string())?;},Operation::AppendList(words)=>{dmb.append_list(words.clone().into()).map_err(|error|error.to_string())?;},Operation::ExtendList {id,words}=>{let list=dmb.list_mut(*id).map_err(|error|error.to_string())?;list.extend(words.iter().copied());},Operation::SetFooter(id)=>*dmb.variable_footer_mut()=*id,Operation::StaticId {name,id}=>{metadata.as_deref_mut().unwrap().static_ids.insert(name.clone(),*id)?;}}}
 {let mut cache=cache().lock().unwrap_or_else(|error|error.into_inner());cache.misses=cache.misses.saturating_sub(1);cache.hits+=1;}
 Ok(true)
}
pub(super) fn begin(source:&str,class:u32,dmb:&impl AssemblyImage,resources:&HashMap<String,u32>)->Result<Snapshot,String> {
 let defining_list=dmb.class(class as usize).map_err(|error|error.to_string())?.lists_and_procs[4];let mut list_lengths=Vec::new();
 for id in [defining_list,*dmb.variable_footer()] {if id!=0xffff&&!list_lengths.iter().any(|(other,_)|*other==id) {if let Ok(length)=dmb.list_len(id){list_lengths.push((id,length));}}}
 Ok(Snapshot {start:counts(dmb),witness:Witness {allocation:eligible_variable(source),defining_list,variables:dmb.variable_count(),lists:dmb.list_count(),footer:*dmb.variable_footer(),list_lengths,resource:resource(source,resources),initial_values:Some({let id=dmb.class(class as usize).map_err(|error|error.to_string())?.lists_and_procs[3];(id,if id==0xffff{0}else{dmb.list_len(id).map_err(|error|error.to_string())?})})},reads:ReadScope::new(class,source)})
}
pub(super) fn record(source:&str,class:u32,mut snapshot:Snapshot,dmb:&impl AssemblyImage,strings:Vec<procedure_fragments::StringRecipe>,metadata:Option<&TypeMetadataState>){
 let mut reads=snapshot.reads.finish();
 let Some(owner)=owner(dmb,class)else{return;};let key=key(&owner,source);
 let mut operations=Vec::new();for operation in strings {match operation {procedure_fragments::StringRecipe::Bytes {old_id,bytes}=>operations.push(Operation::Intern {bytes:bytes.to_vec(),id:old_id}),procedure_fragments::StringRecipe::Debug {..}=>return,}}
 for (id,length) in &snapshot.witness.list_lengths {let Ok(end)=dmb.list_len(*id)else{return;};if end<*length{return;}if end>*length {let Ok(words)=dmb.list_range(*id,*length,end)else{return;};operations.push(Operation::ExtendList {id:*id,words});}}
 for id in snapshot.witness.variables..dmb.variable_count() {let Ok(row)=dmb.variable(id)else{return;};operations.push(Operation::AppendVariable(row));}
 for id in snapshot.witness.lists..dmb.list_count() {let Ok(words)=dmb.list_words(id as u32)else{return;};operations.push(Operation::AppendList(words.to_vec()));}
 if *dmb.variable_footer()!=snapshot.witness.footer {operations.push(Operation::SetFooter(*dmb.variable_footer()));}
 if let Some(metadata)=metadata {
  if let Ok(plan)=default_plans::declaration(source) {if plan.is_static||plan.is_const {
   let Ok(name)=class_static_symbol(dmb,class,&plan.name)else{return;};let Ok(Some(id))=metadata.static_ids.get(&name)else{return;};
   operations.push(Operation::StaticId {name,id});
  }}
 }
 if let Some((id,length))=snapshot.witness.initial_values {if id!=0xffff&&!snapshot.witness.list_lengths.iter().any(|(other,_)|*other==id){let Ok(end)=dmb.list_len(id)else{return;};if end<length{return;}if end>length{let Ok(words)=dmb.list_range(id,length,end)else{return;};operations.push(Operation::ExtendList{id,words});}}}
 let override_value=override_recipe(source,class,&snapshot,dmb,&operations);
 let Ok(row)=dmb.class(class as usize)else{return;};
 let name=source.split('=').next().unwrap_or(source).trim();
 let (property,value)=match name {
  "name"=>(ClassProperty::Initial(2),row.initial_ids[2] as u64),"desc"=>(ClassProperty::Initial(3),row.initial_ids[3] as u64),"icon"=>(ClassProperty::Initial(4),row.initial_ids[4] as u64),"icon_state"=>(ClassProperty::Initial(5),row.initial_ids[5] as u64),
  "text"=>(ClassProperty::Text,row.text as u64),"maptext"=>(ClassProperty::Maptext,row.maptext as u64),"suffix"=>(ClassProperty::Suffix,row.suffix as u64),"dir"=>(ClassProperty::Direction,row.direction as u64),"layer"=>(ClassProperty::Layer,row.layer_bits as u64),
  "maptext_width"=>(ClassProperty::Geometry(0),row.maptext_geometry[0] as u64),"maptext_height"=>(ClassProperty::Geometry(1),row.maptext_geometry[1] as u64),"maptext_x"=>(ClassProperty::Geometry(2),row.maptext_geometry[2] as u64),"maptext_y"=>(ClassProperty::Geometry(3),row.maptext_geometry[3] as u64),
  "density"=>(ClassProperty::Flags(2),row.flags&2),"opacity"=>(ClassProperty::Flags(1),row.flags&1),"mouse_opacity"=>(ClassProperty::Flags(0x3000),row.flags&0x3000),"animate_movement"=>(ClassProperty::Flags(0xc400),row.flags&0xc400),
  _ if snapshot.witness.allocation=>(ClassProperty::DefiningList,row.lists_and_procs[4] as u64),_=>return,
 };
 let symbolic_property=property_recipe(&property,value,&operations,&snapshot,dmb);
 operations.push(Operation::WriteProperty {property,value});
 let property=symbolic_property;
 let mut variable=variable_recipe(source,class,&snapshot,dmb,metadata);
 if let Some(recipe)=&mut variable {recipe.intern=operations.iter().filter_map(|operation|match operation {Operation::Intern {bytes,..}=>Some(bytes.clone()),_=>None}).collect();}
 if snapshot.witness.allocation&&variable.is_none(){return;}
 // Symbolic plans do not need duplicate physical writes and old string IDs.
 if variable.is_some()||property.is_some()||override_value.is_some(){operations.clear();}
 let Some(recipe)=recipe_identity(&operations,variable.as_ref(),property.as_ref(),override_value.as_ref())else{return;};
 let Ok(scalar_reads)=scalars(&snapshot.witness,None,class,snapshot.witness.resource.as_ref())else{return;};
 let string_ids=operations.iter().filter_map(|operation|if let Operation::Intern {id,..}=operation{Some(*id)}else{None}).collect();
 let object=ObjectWitness {semantic_identity:key.clone(),recipe_identity:recipe,start:snapshot.start,allocation_mask:if snapshot.witness.allocation {AllocationMask::VARIABLES.union(AllocationMask::LISTS)}else{AllocationMask::NONE},symbol_ids:vec![class].into(),string_ids,debug_ids:Vec::new().into(),read_identities:Vec::new().into(),scalar_reads:scalar_reads.into(),unresolved_debug:Vec::new().into()};
 if let Some(reads)=&mut reads{
  use byond_dmb::dmb::ClassReferenceSite as Site;
  // Actual captured family plus executed hooks licenses the narrower v4
  // footprint. A missing hook/unknown path keeps the whole-input fallback.
  let covered=if variable.is_some(){reads.sites.contains(&Site::Declarations)}else if override_value.is_some(){reads.sites.contains(&Site::InitialValues)&&!reads.locals.is_empty()}else{property.is_some()&&!reads.locals.is_empty()};
  reads.closed_source&=covered;
 }
 let plan=Arc::new(Plan {witness:snapshot.witness,object,operations,variable,property,override_value,reads});let mut encoded=dm_store::BoundedBytes::new(64*1024);if plan.serialize(&mut rmp_serde::Serializer::new(&mut encoded).with_struct_map()).is_err(){return;}let bytes=encoded.into_inner();
 super::declaration_objects::recorded(&key,plan.clone(),&bytes);
 let mut cache=cache().lock().unwrap_or_else(|error|error.into_inner());retain(&mut cache,key.clone(),plan,bytes.len()*2+key.len()+128);
 if cache.store.is_some(){let charge=bytes.len()+key.len()+64;if cache.pending_bytes.saturating_add(charge)>4*1024*1024{flush_locked(&mut cache);}if cache.pending_bytes.saturating_add(charge)>4*1024*1024 {cache.pending.clear();cache.pending_bytes=0;}cache.pending_bytes+=charge;cache.pending.push((key,bytes));}
}
pub(super) fn resident_bytes()->usize{let cache=cache().lock().unwrap_or_else(|error|error.into_inner());cache.modern_group_store.as_ref().map_or(0,dm_store::PackedRecords::retained_index_bytes)+cache.group_store.as_ref().map_or(0,dm_store::PackedRecords::retained_index_bytes)+member_source::workspace_bytes()+{let mut stages=HashSet::new();cache.groups.values().filter_map(|(members,_,_,_,_)|members.ownership()).filter(|stage|stages.insert(Arc::as_ptr(stage) as usize)).map(|stage|stage.retained_bytes()).sum::<usize>()}+cache.packed.as_ref().map_or(0,dm_store::PackedRecords::retained_index_bytes)+cache.bytes+cache.pending_bytes+cache.group_bytes+cache.group_pending_bytes+cache.group_barriers.values().map(|barrier|barrier.resident_bytes()+128).sum::<usize>()+cache.group_order.iter().map(|key|key.capacity()+32).sum::<usize>()+cache.order.iter().map(|key|key.capacity()+32).sum::<usize>()+cache.missing.iter().map(|key|key.len()+40).sum::<usize>()+cache.group_absent.iter().map(|key|key.capacity()+40).sum::<usize>()+cache.group_absent.capacity()*std::mem::size_of::<String>()}
pub(super) fn trim(){let mut cache=cache().lock().unwrap_or_else(|error|error.into_inner());flush_locked(&mut cache);flush_groups_locked(&mut cache);cache.rows.clear();cache.order.clear();cache.missing.clear();cache.bytes=0;cache.groups.clear();cache.group_order.clear();cache.group_absent.clear();cache.group_bytes=0;if let Some(store)=&cache.packed{store.clear_index_cache();}if let Some(store)=&cache.group_store {store.clear_index_cache();}if let Some(store)=&cache.modern_group_store {store.clear_index_cache();}}

pub(super) fn stats()->(usize,usize){let cache=cache().lock().unwrap_or_else(|error|error.into_inner());(cache.hits,cache.misses)}

/// Bounded-cache eviction recovery, separate from semantic operation reuse.
pub(super) fn owner_demand_stats()->(usize,usize){let cache=cache().lock().unwrap_or_else(|error|error.into_inner());(cache.group_demand_reads,cache.group_demand_hits)}
