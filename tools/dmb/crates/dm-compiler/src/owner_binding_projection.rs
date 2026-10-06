//! Exact physical inputs projected once into immutable semantic binding rows.
use super::*;
#[derive(Clone)]
pub(super) struct Field {pub id:u32,pub flags:u32,pub name:Vec<u8>,pub present:bool,pub kind:Option<u8>}
#[derive(Clone)]
pub(super) struct Native {pub path:Vec<u8>,pub display:Vec<u8>,pub path_present:bool,pub display_present:bool}
#[derive(Clone)]
struct Witness {id:u32,identity:String,strings:Vec<(u32,Option<Vec<u8>>)>,license:Option<dm_output::typed_table::RowLicense>}
trait OrderedCharge { fn nested_charge(&self)->usize; }
impl OrderedCharge for Field {fn nested_charge(&self)->usize{self.name.capacity()}}
impl OrderedCharge for Witness {fn nested_charge(&self)->usize{64+self.identity.capacity()+self.strings.capacity()*std::mem::size_of::<(u32,Option<Vec<u8>>)>()+self.strings.iter().map(|(_,value)|value.as_ref().map_or(0,Vec::capacity)).sum::<usize>()}}
struct OrderedSegment<T>{rows:Vec<T>,_lease:Arc<dm_output::retained_memory::AllocationReservation>}
struct OrderedRoot<T>{segments:Vec<Arc<OrderedSegment<T>>>,len:usize,_lease:Arc<dm_output::retained_memory::AllocationReservation>}
pub(super) struct OrderedRows<T>{resident:Vec<T>,root:Option<Arc<OrderedRoot<T>>>,pending:Vec<Arc<OrderedSegment<T>>>,lease:Option<Arc<dm_output::retained_memory::AllocationReservation>>,charge:usize}
impl<T> Default for OrderedRows<T>{fn default()->Self{Self{resident:Vec::new(),root:None,pending:Vec::new(),lease:None,charge:0}}}
impl<T:Clone> Clone for OrderedRows<T>{fn clone(&self)->Self{assert!(self.pending.is_empty()&&self.resident.is_empty(),"only sealed shared rows cloned");Self{resident:Vec::new(),root:self.root.clone(),pending:Vec::new(),lease:self.lease.clone(),charge:self.charge}}}
pub(super) struct OrderedIter<'a,T>{rows:&'a OrderedRows<T>,segment:usize,offset:usize,at:usize}
impl<'a,T> Iterator for OrderedIter<'a,T>{type Item=&'a T;fn next(&mut self)->Option<Self::Item>{if let Some(root)=&self.rows.root{while let Some(segment)=root.segments.get(self.segment){if let Some(value)=segment.rows.get(self.offset){self.offset+=1;self.at+=1;return Some(value);}self.segment+=1;self.offset=0;}}let value=self.rows.resident.get(self.offset)?;self.offset+=1;self.at+=1;Some(value)}fn size_hint(&self)->(usize,Option<usize>){let left=self.rows.len()-self.at;(left,Some(left))}}
impl<T> OrderedRows<T>{
 fn len(&self)->usize{self.root.as_ref().map_or(0,|root|root.len)+self.resident.len()}
 fn is_empty(&self)->bool{self.len()==0}
 fn get(&self,mut at:usize)->Option<&T>{if let Some(root)=&self.root{for segment in &root.segments{if at<segment.rows.len(){return segment.rows.get(at);}at-=segment.rows.len();}}self.resident.get(at)}
 fn iter(&self)->OrderedIter<'_,T>{OrderedIter{rows:self,segment:0,offset:0,at:0}}
 fn shared(&self)->bool{self.root.is_some()&&self.resident.is_empty()&&self.pending.is_empty()}
 fn room(&self)->bool{self.root.as_ref().is_some_and(|root|root.segments.len()<32)}
 fn index_bound()->usize{std::mem::size_of::<OrderedRoot<T>>()+std::mem::size_of::<OrderedSegment<T>>()+128+32*std::mem::size_of::<Arc<OrderedSegment<T>>>()}
 fn append_with(&mut self,lease:&Arc<dm_output::retained_memory::AllocationReservation>,added:usize){if added==0{return;}assert!(self.room());self.pending=Vec::with_capacity(32);self.pending.extend(self.root.as_ref().unwrap().segments.iter().cloned());self.resident=Vec::with_capacity(added);self.lease=Some(Arc::clone(lease));self.charge=self.charge.saturating_add(Self::index_bound()+added*std::mem::size_of::<T>());}
 fn seal(&mut self,lease:&Arc<dm_output::retained_memory::AllocationReservation>){if self.shared(){return;}let len=self.len();let rows=std::mem::take(&mut self.resident);let segment=Arc::new(OrderedSegment{rows,_lease:Arc::clone(lease)});if self.pending.is_empty(){self.pending=Vec::with_capacity(32);}self.pending.push(segment);self.root=Some(Arc::new(OrderedRoot{segments:std::mem::take(&mut self.pending),len,_lease:Arc::clone(lease)}));self.lease=Some(Arc::clone(lease));}
}
impl<T:OrderedCharge> OrderedRows<T>{fn push(&mut self,value:T){self.charge=self.charge.saturating_add(value.nested_charge());self.resident.push(value);}}
impl<T> std::ops::Index<usize> for OrderedRows<T>{type Output=T;fn index(&self,at:usize)->&T{self.get(at).expect("ordered row index")}}
impl<'a,T> IntoIterator for &'a OrderedRows<T>{type Item=&'a T;type IntoIter=OrderedIter<'a,T>;fn into_iter(self)->Self::IntoIter{self.iter()}}
fn current_strings(image:&impl AssemblyImage,strings:&[(u32,Option<Vec<u8>>)]) -> Result<bool,String>{
 for(id,expected)in strings{let value=image.string_value(*id).map_err(|e|e.to_string())?;if value.as_deref()!=expected.as_deref(){return Ok(false);}}Ok(true)
}
#[derive(Clone,Default)]
pub(super) struct Projection {pub fields:OrderedRows<Field>,pub statics:OrderedRows<Field>,pub native:Vec<Native>,pub digest:[u8;32],witnesses:OrderedRows<Witness>,strings_license:Option<dm_output::typed_table::PrefixLicense>,binding_license:Option<dm_output::assembly::BindingPrefixLicense>,field_hash:Option<Sha256>,_append_lease:Option<Arc<dm_output::retained_memory::AllocationReservation>>}
fn hash_field(hash:&mut Sha256,field:&Field){hash.update([field.present as u8]);hash.update((field.name.len()as u64).to_le_bytes());hash.update(&field.name);hash.update(field.flags.to_le_bytes());hash.update([field.kind.is_some()as u8]);if let Some(kind)=field.kind{hash.update([kind]);}}
fn projection_current(row:&Projection,image:&impl AssemblyImage)->Result<bool,String>{
 if row.binding_license.as_ref().is_some_and(|license|image.accepts_binding_prefix(license)){return Ok(true);}
 let strings_green=row.strings_license.as_ref().is_some_and(|license|image.accepts_string_prefix(license));
 for witness in &row.witnesses{
  if !witness.license.as_ref().is_some_and(|license|image.accepts_variable_row(license))&&image.variable_row_identity(witness.id as usize).map_err(|error|error.to_string())?.as_deref()!=Some(&witness.identity){return Ok(false);}
  if !strings_green&&!current_strings(image,&witness.strings)?{return Ok(false);}
 }Ok(true)
}
/// Complete ordered physical field projection from the actual current producer.
/// The auxiliary sorted ordinals do not duplicate names or invent source IDs.
pub(crate) struct NamedFields {source:Arc<Projection>,order:Vec<usize>}
impl NamedFields {
 pub(super) fn source_allocation(&self)->usize{if self.source.fields.is_empty(){if self.source.digest==[0;32]{0}else{1}}else{Arc::as_ptr(&self.source) as usize}}
 pub(super) fn shares_source(&self,other:&Self)->bool{Arc::ptr_eq(&self.source,&other.source)||(self.source.fields.is_empty()&&other.source.fields.is_empty()&&self.source.digest==other.source.digest)}
 pub(super) fn directory_row(&self,list:u32)->Option<NamedDirectoryRow>{let mut rows=Vec::new();let mut bytes=0usize;for field in &self.source.fields{if rows.len()>=4096{return None;}let name=std::str::from_utf8(&field.name).ok()?.to_owned();bytes=bytes.saturating_add(name.len()+64);if name.len()>65536||bytes>1024*1024{return None;}rows.push(NamedFieldRow{name,flags:field.flags,ordinal:field.id,kind:field.kind});}rows.sort_by(|left,right|left.name.cmp(&right.name));Some(NamedDirectoryRow{list,rows})}
 pub(super) fn capture(source:Arc<Projection>)->Option<Arc<Self>>{
  if source.fields.len().saturating_mul(std::mem::size_of::<usize>())>4*1024*1024||source.fields.iter().any(|row|!row.present||std::str::from_utf8(&row.name).is_err()){return None;}
  let mut order:Vec<_>=(0..source.fields.len()).collect();order.sort_unstable_by(|a,b|source.fields[*a].name.cmp(&source.fields[*b].name).then(a.cmp(b)));
  let row=Self{source,order};(row.charge()<=16*1024*1024).then(||Arc::new(row))
 }
 pub fn local_kind(&self,name:&str)->Option<(u32,u32,Option<u8>)>{let at=self.order.partition_point(|ordinal|self.source.fields[*ordinal].name.as_slice()<name.as_bytes());let field=self.source.fields.get(*self.order.get(at)?)?;(field.name.as_slice()==name.as_bytes()).then_some((field.id,field.flags,field.kind))}
 pub fn charge(&self)->usize{std::mem::size_of::<Self>()+64+self.order.capacity()*std::mem::size_of::<usize>()+self.source.charge()}
 pub fn owned_recipe(&self,list:u32,start:dm_output::wire_image::PhysicalRangeCursor)->Option<NamedFieldRecipe>{
  let list=if list==0xffff{if !self.source.fields.is_empty(){return None;}None}else{let mut ordinal=list.checked_sub(u32::try_from(start.lists).ok()?)?;if start.lists<=0xffff&&list>0xffff{ordinal=ordinal.checked_sub(1)?;}Some(ordinal)};
  let mut rows=Vec::new();let mut bytes=0usize;for field in &self.source.fields{if rows.len()>=4096{return None;}let ordinal=field.id.checked_sub(u32::try_from(start.variables).ok()?)?;let name=std::str::from_utf8(&field.name).ok()?.to_owned();bytes=bytes.saturating_add(name.len()+64);if name.len()>65536||bytes>1024*1024{return None;}rows.push(NamedFieldRow{name,flags:field.flags,ordinal,kind:field.kind});}
  Some(NamedFieldRecipe{version:1,source:String::new(),fields:self.source.digest,list,rows})
 }
}
#[derive(Clone,PartialEq,Serialize,Deserialize)]
struct NamedFieldRow{#[serde(deserialize_with="named_field_name")]name:String,flags:u32,ordinal:u32,#[serde(default)]kind:Option<u8>}
/// Complete physical directory owned by the exact declaration-base image.
/// These IDs are never used as historical semantic or relocated identities.
#[derive(Clone,PartialEq,Serialize,Deserialize)]
pub(crate) struct NamedDirectoryRow{pub list:u32,#[serde(deserialize_with="named_directory_rows")]rows:Vec<NamedFieldRow>}
impl dm_store::AddressedValue for NamedDirectoryRow{fn retained_bytes(&self)->usize{std::mem::size_of::<Self>()+self.rows.capacity()*std::mem::size_of::<NamedFieldRow>()+self.rows.iter().map(|row|row.name.capacity()).sum::<usize>()}}
fn named_directory_rows<'de,D:serde::Deserializer<'de>>(d:D)->Result<Vec<NamedFieldRow>,D::Error>{let rows=named_field_rows(d)?;if rows.windows(2).any(|pair|pair[0].name>pair[1].name){return Err(serde::de::Error::custom("field directory order"));}Ok(rows)}
impl NamedDirectoryRow{pub(super) fn local_kind(&self,name:&str)->Option<(u32,u32,Option<u8>)>{let at=self.rows.partition_point(|row|row.name.as_str()<name);self.rows.get(at).filter(|row|row.name==name).map(|row|(row.ordinal,row.flags,row.kind))}}
#[derive(Clone,Serialize,Deserialize)]
pub(crate) struct NamedFieldRecipe{version:u8,#[serde(deserialize_with="named_field_source")]pub source:String,fields:[u8;32],list:Option<u32>,#[serde(deserialize_with="named_field_rows")]rows:Vec<NamedFieldRow>}
fn named_field_source<'de,D:serde::Deserializer<'de>>(d:D)->Result<String,D::Error>{let source=named_field_name(d)?;if source.len()!=64||!source.bytes().all(|byte|byte.is_ascii_hexdigit()){return Err(serde::de::Error::custom("field source digest"));}Ok(source)}
fn named_field_name<'de,D:serde::Deserializer<'de>>(d:D)->Result<String,D::Error>{struct V;impl<'de>serde::de::Visitor<'de> for V{type Value=String;fn expecting(&self,f:&mut std::fmt::Formatter)->std::fmt::Result{f.write_str("bounded field name")}fn visit_str<E:serde::de::Error>(self,s:&str)->Result<String,E>{if s.len()>65536{return Err(E::custom("field name bound"));}Ok(s.to_owned())}fn visit_string<E:serde::de::Error>(self,s:String)->Result<String,E>{if s.len()>65536{return Err(E::custom("field name bound"));}Ok(s)}}d.deserialize_string(V)}
fn named_field_rows<'de,D:serde::Deserializer<'de>>(d:D)->Result<Vec<NamedFieldRow>,D::Error>{struct V;impl<'de>serde::de::Visitor<'de> for V{type Value=Vec<NamedFieldRow>;fn expecting(&self,f:&mut std::fmt::Formatter)->std::fmt::Result{f.write_str("bounded complete field recipe")}fn visit_seq<A:serde::de::SeqAccess<'de>>(self,mut seq:A)->Result<Self::Value,A::Error>{let mut rows=Vec::new();let mut bytes=0usize;while let Some(row)=seq.next_element::<NamedFieldRow>()?{bytes=bytes.saturating_add(row.name.len()+64);if rows.len()>=4096||bytes>1024*1024{return Err(serde::de::Error::custom("field recipe bound"));}rows.push(row);}Ok(rows)}}d.deserialize_seq(V)}
impl NamedFieldRecipe{
 pub fn retained_bytes(&self)->usize{std::mem::size_of::<Self>()+self.source.capacity()+self.rows.capacity()*std::mem::size_of::<NamedFieldRow>()+self.rows.iter().map(|row|row.name.capacity()).sum::<usize>()}
 pub fn matches_fields(&self,root:[u8;32])->bool{self.fields==root}
 pub fn materialize(&self,start:dm_output::wire_image::PhysicalRangeCursor,end:dm_output::wire_image::PhysicalRangeCursor,row:&byond_dmb::dmb::Class)->Option<Arc<NamedFields>>{
  use dm_output::object_directory::{AllocationCounts,OwnedReference,OwnedTable};if self.version!=1||self.source.len()!=64||!self.source.bytes().all(|byte|byte.is_ascii_hexdigit())||self.rows.len().saturating_mul(128).saturating_add(self.rows.iter().map(|row|row.name.len()).sum::<usize>())>1024*1024{return None;}let base=AllocationCounts{strings:u32::try_from(start.strings).ok()?,variables:u32::try_from(start.variables).ok()?,lists:u32::try_from(start.lists).ok()?,procedures:u32::try_from(start.procs).ok()?,references:u32::try_from(start.references).ok()?,instances:u32::try_from(start.instances).ok()?};
  let list=match self.list{Some(ordinal)=>{let id=(OwnedReference{table:OwnedTable::List,ordinal}).resolve(&base)?;if id as usize>=end.lists{return None;}id},None=>{if !self.rows.is_empty(){return None;}0xffff}};if row.defining_variable_list_id()!=list{return None;}
  let mut source=Projection::default();source.digest=self.fields;for field in &self.rows{let id=(OwnedReference{table:OwnedTable::Variable,ordinal:field.ordinal}).resolve(&base)?;if id as usize>=end.variables{return None;}source.fields.push(Field{id,flags:field.flags,name:field.name.as_bytes().to_vec(),present:true,kind:field.kind});}
  NamedFields::capture(Arc::new(source))
 }
}
impl Projection {
 fn charge(&self)->usize{512+std::mem::size_of::<Sha256>()+self.fields.charge+self.statics.charge+self.witnesses.charge+self.fields.resident.capacity()*std::mem::size_of::<Field>()+self.statics.resident.capacity()*std::mem::size_of::<Field>()+self.witnesses.resident.capacity()*std::mem::size_of::<Witness>()+self.native.capacity()*std::mem::size_of::<Native>()+self.native.iter().map(|row|row.path.capacity()+row.display.capacity()).sum::<usize>()}
 fn persistent(&self)->bool{self.fields.shared()&&self.statics.shared()&&self.witnesses.shared()}
 fn room(&self)->bool{self.persistent()&&self.fields.room()&&self.statics.room()&&self.witnesses.room()}
 fn index_bound()->usize{2*OrderedRows::<Field>::index_bound()+OrderedRows::<Witness>::index_bound()}
 fn promote(&mut self,account:&Arc<dm_output::retained_memory::AllocationAccount>){if self.persistent()||!self.native.is_empty(){return;}let backing=self.fields.resident.capacity()*std::mem::size_of::<Field>()+self.statics.resident.capacity()*std::mem::size_of::<Field>()+self.witnesses.resident.capacity()*std::mem::size_of::<Witness>();let bound=self.charge().saturating_add(backing).saturating_add(Self::index_bound());let Some(lease)=account.try_reserve(bound,8*1024*1024)else{return;};let lease=Arc::new(lease);self.fields.charge+=self.fields.resident.capacity()*std::mem::size_of::<Field>()+OrderedRows::<Field>::index_bound();self.statics.charge+=self.statics.resident.capacity()*std::mem::size_of::<Field>()+OrderedRows::<Field>::index_bound();self.witnesses.charge+=self.witnesses.resident.capacity()*std::mem::size_of::<Witness>()+OrderedRows::<Witness>::index_bound();self.fields.seal(&lease);self.statics.seal(&lease);self.witnesses.seal(&lease);self._append_lease=Some(lease);}
 fn append_with(&mut self,lease:Arc<dm_output::retained_memory::AllocationReservation>,added:usize,statics:usize){self.fields.append_with(&lease,added);self.statics.append_with(&lease,statics);self.witnesses.append_with(&lease,added);self._append_lease=Some(lease);}
 fn seal_append(&mut self){if let Some(lease)=&self._append_lease{self.fields.seal(lease);self.statics.seal(lease);self.witnesses.seal(lease);}}
}
/// Guard for a producer-issued semantic result over the existing authenticated
/// list/typed-row/string source path. No numeric cursor licenses this receipt.
pub(super) struct DependencyGuard {id:u32,native:bool,identity:String,row:Arc<Projection>}
impl DependencyGuard {
 fn list_key(image:&impl AssemblyImage,id:u32)->Result<Option<String>,String>{Ok(image.list_reference_identity(id).map_err(|e|e.to_string())?.map(|identity|format!("{}:{}:{}:{}",identity.kind as u8,identity.digest,identity.words,identity.width)))}
 pub fn capture(image:&impl AssemblyImage,id:u32,native:bool,row:Arc<Projection>)->Result<Option<Self>,String>{
  let Some(identity)=Self::list_key(image,id)?else{return Ok(None);};
  let extent=if native{row.native.len()}else{row.fields.len()};
  if row.witnesses.len()!=extent{return Ok(None);}
  Ok(Some(Self{id,native,identity,row}))
 }
 pub fn valid(&self,image:&impl AssemblyImage)->Result<bool,String>{
  if Self::list_key(image,self.id)?.as_deref()!=Some(&self.identity){return Ok(false);}
  let strings_green=self.row.strings_license.as_ref().is_some_and(|license|image.accepts_string_prefix(license));
  for witness in &self.row.witnesses{
   let row_green=witness.license.as_ref().is_some_and(|license|if self.native{image.accepts_proc_row(license)}else{image.accepts_variable_row(license)});
   if !row_green {
    let current=if self.native{image.proc_row_identity(witness.id as usize)}else{image.variable_row_identity(witness.id as usize)}.map_err(|e|e.to_string())?;
    if current.as_deref()!=Some(&witness.identity){return Ok(false);}
   }
   if !strings_green&&!current_strings(image,&witness.strings)?{return Ok(false);}
  }Ok(true)
 }
 pub fn charge(&self)->usize{self.identity.capacity()+self.row.charge()+std::mem::size_of::<Self>()+32}
}
#[derive(Default)]
pub(super) struct Cache {rows:HashMap<(bool,String),(Arc<Projection>,usize)>,order:std::collections::VecDeque<(bool,String)>,variables:HashMap<u32,(Arc<VariableObservation>,usize)>,variable_order:std::collections::VecDeque<u32>,variable_account:Arc<dm_output::retained_memory::AllocationAccount>,projection_account:Arc<dm_output::retained_memory::AllocationAccount>,variable_bytes:usize,bytes:usize,variable_hits:usize,variable_misses:usize}
struct VariableObservation {name_id:u32,name:Vec<u8>,present:bool,kind:u8,identity:Option<String>,license:Option<dm_output::typed_table::RowLicense>,strings:Option<dm_output::typed_table::PrefixLicense>,_lease:Option<dm_output::retained_memory::AllocationReservation>}

impl Cache {
 fn make_room(&mut self,bytes:usize){while self.bytes.saturating_sub(self.variable_bytes).saturating_add(bytes)>8*1024*1024{let Some(key)=self.order.pop_front()else{break;};if let Some((_,charge))=self.rows.remove(&key){self.bytes=self.bytes.saturating_sub(charge);}}}
 fn variable_room(&mut self,bytes:usize){while self.variable_bytes.saturating_add(bytes)>8*1024*1024{let Some(id)=self.variable_order.pop_front()else{break;};if let Some((_,charge))=self.variables.remove(&id){self.variable_bytes=self.variable_bytes.saturating_sub(charge);self.bytes=self.bytes.saturating_sub(charge);}}}
 fn variable(&mut self,image:&impl AssemblyImage,id:u32)->Result<Arc<VariableObservation>,String>{
  if let Some((row,_))=self.variables.get(&id){if row.license.as_ref().is_some_and(|license|image.accepts_variable_row(license))&&row.strings.as_ref().is_some_and(|license|image.accepts_string_prefix(license)){self.variable_hits=self.variable_hits.saturating_add(1);return Ok(Arc::clone(row));}}
  self.variable_misses=self.variable_misses.saturating_add(1);
  if let Some((_,charge))=self.variables.remove(&id){self.variable_bytes=self.variable_bytes.saturating_sub(charge);self.bytes=self.bytes.saturating_sub(charge);self.variable_order.retain(|old|*old!=id);}
  let variable=image.variable(id as usize).map_err(|error|error.to_string())?;
  let value=image.string_value(variable.name).map_err(|error|error.to_string())?;
  let charge=value.as_ref().map_or(0,|value|value.len()).saturating_mul(2).saturating_add(1024);
  self.variable_room(charge);
  let lease=if charge<=8*1024*1024{self.variable_account.try_reserve(charge,8*1024*1024)}else{None};
  let row=Arc::new(VariableObservation{name_id:variable.name,name:value.as_deref().unwrap_or_default().to_vec(),present:value.is_some(),kind:variable.kind,identity:image.variable_row_identity(id as usize).map_err(|error|error.to_string())?,license:image.variable_row_license(id as usize),strings:((variable.name as usize)<image.string_count()).then(||image.string_prefix_license()).flatten(),_lease:lease});
  if row._lease.is_some()&&row.identity.is_some()&&row.license.is_some()&&row.strings.is_some()&&self.variables.len()<32768{self.variable_bytes=self.variable_bytes.saturating_add(charge);self.bytes=self.bytes.saturating_add(charge);self.variable_order.push_back(id);self.variables.insert(id,(Arc::clone(&row),charge));}
  Ok(row)
 }
 pub fn clear(&mut self){*self=Self::default();}pub fn bytes(&self)->usize{self.bytes.saturating_add(self.variables.capacity().saturating_mul(std::mem::size_of::<(u32,(Arc<VariableObservation>,usize))>()+16)).saturating_add(self.variable_order.capacity().saturating_mul(std::mem::size_of::<u32>()))}
 fn admit(&mut self,key:(bool,String),row:Arc<Projection>,payload_charge:usize){let charge=payload_charge+key.1.capacity()+128;if charge>8*1024*1024{return;}self.make_room(charge);if self.rows.contains_key(&key){return;}self.bytes+=charge;self.order.push_back(key.clone());self.rows.insert(key,(row,charge));}
}
pub(super) struct Build<'a> {cache:&'a mut Cache,validated:HashMap<(bool,u32),Option<String>>,current:HashMap<(bool,u32),Arc<Projection>>,current_bytes:usize,hits:usize,derived:usize,licensed_rows:usize,licensed_strings:usize,append_counts:[usize;7]}
impl<'a> Build<'a> {
 pub fn new(cache:&'a mut Cache)->Self{Self{cache,validated:HashMap::new(),current:HashMap::new(),current_bytes:0,hits:0,derived:0,licensed_rows:0,licensed_strings:0,append_counts:[0;7]}}
 pub fn get(&mut self,dmb:&impl AssemblyImage,id:u32,native:bool)->Result<Arc<Projection>,String>{
  if id==0xffff{return Ok(Arc::new(Projection::default()));}
  if let Some(row)=self.current.get(&(native,id)){self.hits+=1;return Ok(Arc::clone(row));}
  let identity=dmb.list_reference_identity(id).map_err(|error|error.to_string())?;
  let key=identity.map(|identity|(native,format!("{}:{}:{}:{}",identity.kind as u8,identity.digest,identity.words,identity.width)));
  // The immutable payload's exact capacity charge was captured on admission.
  // Use the stored key's capacity, not this lookup key's independent allocation.
  if let Some((row,payload_charge))=key.as_ref().and_then(|key|self.cache.rows.get_key_value(key)).map(|(stored,(row,charge))|(Arc::clone(row),charge-stored.1.capacity()-128)){
   let strings_green=row.strings_license.as_ref().is_some_and(|license|dmb.accepts_string_prefix(license));
   // The aggregate producer license covers every captured variable/procedure
   // and string prefix. Keep per-operand validation when it is unavailable.
   let binding_green=!native&&row.binding_license.as_ref().is_some_and(|license|dmb.accepts_binding_prefix(license));
   let mut valid=true;if !binding_green{for witness in &row.witnesses{
    let row_green=witness.license.as_ref().is_some_and(|license|if native{dmb.accepts_proc_row(license)}else{dmb.accepts_variable_row(license)});
    if row_green{self.licensed_rows+=1;}
    if strings_green{self.licensed_strings+=witness.strings.len();}
    if !row_green {
     let current=if let Some(identity)=self.validated.get(&(native,witness.id)){identity.clone()}else{let identity=if native{dmb.proc_row_identity(witness.id as usize)}else{dmb.variable_row_identity(witness.id as usize)}.map_err(|error|error.to_string())?;if self.validated.len()<32768{self.validated.insert((native,witness.id),identity.clone());}identity};
     if current.as_deref()!=Some(&witness.identity){valid=false;break;}
    }
    if !strings_green&&!current_strings(dmb,&witness.strings)?{valid=false;break;}
   }}
   if valid{if !native{dmb.observe_variable_pair_projection(id).map_err(|error|error.to_string())?;}self.hits+=1;if self.current_bytes+payload_charge<=8*1024*1024{self.current_bytes+=payload_charge;self.current.insert((native,id),Arc::clone(&row));}return Ok(row);}
   if let Some(key)=&key{if let Some((_,charge))=self.cache.rows.remove(key){self.cache.bytes=self.cache.bytes.saturating_sub(charge);self.cache.order.retain(|old|old!=key);}}
  }
  self.derived+=1;let mut row=Projection::default();let mut cacheable=key.is_some();
  let mut field_hash=Sha256::new();field_hash.update(b"owner-field-projection-kind-v2");
  let mut append_parts=None;
  let mut suffix_observations:[Option<Arc<VariableObservation>>;32]=std::array::from_fn(|_|None);
  if !native{
   if let Some(parts)=dmb.variable_pair_append_parts(id).map_err(|error|error.to_string())?{
    self.append_counts[0]+=1;
    let identity=parts.base_identity();let base_key=(false,format!("{}:{}:{}:{}",identity.kind as u8,identity.digest,identity.words,identity.width));
    if let Some(base)=self.cache.rows.get(&base_key).map(|(row,_)|Arc::clone(row)){
     if dmb.accepts_list_row(parts.row_license())&&parts.suffix_pairs().len()<=32&&base.fields.len().checked_mul(2)==Some(identity.words)&&base.witnesses.len()==base.fields.len()&&base.field_hash.is_some()&&base.room()&&projection_current(&base,dmb)?{
      // Obtain independently admitted immutable observations first. The fixed
      // stack retains <=32 Arcs; no suffix Field/Witness payload is cloned yet.
      let mut admitted=true;let mut bound=Projection::index_bound().saturating_add(8192);
      for (at,pair) in parts.suffix_pairs().iter().enumerate(){
       let variable=self.cache.variable(dmb,pair[0])?;
       if variable._lease.is_none(){self.append_counts[4]+=1;admitted=false;break;}
       if variable.name.len()>65536{self.append_counts[5]+=1;admitted=false;break;}
       let static_row=usize::from(pair[1]&1!=0);
       let fields=1+static_row;
       // Field names, optional static duplicate, witness name and identity.
       // Source capacities dominate the exact cloned Vec/String lengths.
       let names=fields+usize::from(variable.identity.is_some()&&variable.present);
       let payload=fields*std::mem::size_of::<Field>()+std::mem::size_of::<Witness>()
        +names.saturating_mul(variable.name.capacity())
        +variable.identity.as_ref().map_or(0,|identity|identity.capacity()+std::mem::size_of::<(u32,Option<Vec<u8>>)>()+256);
       bound=bound.saturating_add(payload);suffix_observations[at]=Some(variable);
      }
      if admitted{
       if let Some(lease)=self.cache.projection_account.try_reserve(bound,8*1024*1024){
        // Share inherited roots only after actual suffix/index admission;
        // hash continuation preserves the original semantic byte stream.
        field_hash=base.field_hash.clone().expect("checked field hash");row=base.as_ref().clone();let statics=parts.suffix_pairs().iter().filter(|pair|pair[1]&1!=0).count();row.append_with(Arc::new(lease),parts.suffix_pairs().len(),statics);append_parts=Some(parts);self.append_counts[1]+=1;
       }else{self.append_counts[4]+=1;}
      }
     }else{self.append_counts[3]+=1;}
    }else{self.append_counts[2]+=1;}
   }else{self.append_counts[6]+=1;}
  }
  if native {let words=dmb.list_words(id).map_err(|error|error.to_string())?;for id in &words {let proc=dmb.proc(*id as usize).map_err(|error|error.to_string())?;
   let path_value=dmb.string_value(proc.strings[0]).map_err(|e|e.to_string())?;let display_value=dmb.string_value(proc.strings[1]).map_err(|e|e.to_string())?;
   let path=path_value.as_deref().unwrap_or_default().to_vec();let display=display_value.as_deref().unwrap_or_default().to_vec();
   row.native.push(Native{path:path.clone(),display:display.clone(),path_present:path_value.is_some(),display_present:display_value.is_some()});
   let identity=dmb.proc_row_identity(*id as usize).map_err(|error|error.to_string())?;if let Some(identity)=identity{row.witnesses.push(Witness{id:*id,identity,license:dmb.proc_row_license(*id as usize),strings:vec![(proc.strings[0],path_value.map(|_|path)),(proc.strings[1],display_value.map(|_|display))]});}else{cacheable=false;}}}
  else {let pairs=if let Some(parts)=&append_parts{std::borrow::Cow::Borrowed(parts.suffix_pairs())}else{std::borrow::Cow::Owned(match dmb.list_projection(id,dm_output::list_projection::Schema::VariablePairValues){Ok(rows)=>rows,Err(error)if error.kind()==std::io::ErrorKind::Unsupported&&!dm_output::source_error::is_required_source_error(&error)=>{let words=dmb.list_words(id).map_err(|error|error.to_string())?;if words.len()%2!=0{return Err("malformed class declaration list".into());}words.chunks_exact(2).map(|pair|[pair[0],pair[1]]).collect()},Err(error)=>return Err(error.to_string())})};for (at,pair) in pairs.iter().enumerate(){let variable=if append_parts.is_some(){Arc::clone(suffix_observations[at].as_ref().expect("admitted suffix observation"))}else{self.cache.variable(dmb,pair[0])?};
   let field=Field{id:pair[0],flags:pair[1],name:variable.name.clone(),present:variable.present,kind:Some(variable.kind)};hash_field(&mut field_hash,&field);if field.flags&1!=0{row.statics.push(field.clone());}row.fields.push(field);if let Some(identity)=&variable.identity{row.witnesses.push(Witness{id:pair[0],identity:identity.clone(),license:variable.license.clone(),strings:vec![(variable.name_id,variable.present.then(||variable.name.clone()))]});}else{cacheable=false;}}}

  // Appending strings preserves an existing prefix but can make a previously
  // out-of-range negative ID valid. Only covered operands receive this license.
  if row.witnesses.iter().flat_map(|witness|witness.strings.iter()).all(|(id,_)|(*id as usize)<dmb.string_count()) {
   row.strings_license=dmb.string_prefix_license();
  }
  if !native&&cacheable&&row.strings_license.is_some(){row.binding_license=dmb.binding_prefix_license();}else{row.binding_license=None;}
  let mut hash=if native{Sha256::new()}else{row.field_hash=Some(field_hash.clone());field_hash};for native in &row.native{hash.update([native.path_present as u8,native.display_present as u8]);for bytes in [&native.path,&native.display]{hash.update((bytes.len() as u64).to_le_bytes());hash.update(bytes);}}row.digest=hash.finalize().into();
  if append_parts.is_some(){row.seal_append();}else if !native&&cacheable{row.promote(&self.cache.projection_account);}
  let row=Arc::new(row);let payload_charge=row.charge();if cacheable{if let Some(key)=key{self.cache.admit(key,Arc::clone(&row),payload_charge);}}if self.current_bytes+payload_charge<=8*1024*1024{self.current_bytes+=payload_charge;self.current.insert((native,id),Arc::clone(&row));}if !native{dmb.observe_variable_pair_projection(id).map_err(|error|error.to_string())?;}Ok(row)
 }
}

impl Drop for Build<'_>{fn drop(&mut self){if std::env::var_os("DM_BUILD_TRACE").is_some(){eprintln!("DM_BUILD_TRACE binding input projections: reused={} derived={} resident_bytes={} generation_bytes={} validated_rows={} licensed_rows={} licensed_strings={} variable_observation_hits={} variable_observation_misses={} append_parts_offered={} append_parts_reused={} append_base_miss={} append_guard_invalid={} append_pressure={} append_suffix_fallback={} append_parts_unavailable={}",self.hits,self.derived,self.cache.bytes,self.current_bytes,self.validated.len(),self.licensed_rows,self.licensed_strings,self.cache.variable_hits,self.cache.variable_misses,self.append_counts[0],self.append_counts[1],self.append_counts[2],self.append_counts[3],self.append_counts[4],self.append_counts[5],self.append_counts[6]);}}}
