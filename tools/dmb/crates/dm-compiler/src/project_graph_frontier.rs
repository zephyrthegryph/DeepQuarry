//! Address index over interned semantic facts. Partition selection is supplied
//! by authenticated current producer differences; active readers remain graph-owned.
use super::{BindingFact,FactId,ProcKey};
use std::collections::{BTreeMap,BTreeSet};
use sha2::{Digest,Sha256};
#[derive(Clone)]
pub(crate) struct BindingChangeFrontier {
 pub globals:Option<[u64;4]>,pub global_types:Option<[u64;4]>,pub global_procs:Option<[u64;4]>,pub other:bool,
 /// Complete authenticated changed-reader set; None preserves full private selection.
 pub private_readers:Option<BTreeSet<ProcKey>>,
 /// Complete field-reader candidates; None selects every Field/FieldType source.
 pub field_readers:Option<BTreeSet<ProcKey>>,
}
impl Default for BindingChangeFrontier{fn default()->Self{Self{globals:None,global_types:None,global_procs:None,other:true,private_readers:None,field_readers:None}}}
pub(super) struct FactSourceIndex {named:[[Vec<FactId>;256];3],other:Vec<FactId>,fields:Vec<FactId>,members:BTreeMap<String,Vec<FactId>>}
impl Default for FactSourceIndex{fn default()->Self{Self{named:std::array::from_fn(|_|std::array::from_fn(|_|Vec::new())),other:Vec::new(),fields:Vec::new(),members:BTreeMap::new()}}}
impl FactSourceIndex {
 pub fn charge(&self)->usize{std::mem::size_of::<Self>()+self.named.iter().flat_map(|rows|rows.iter()).map(|ids|ids.capacity()*std::mem::size_of::<FactId>()).sum::<usize>()+self.other.capacity()*std::mem::size_of::<FactId>()+self.fields.capacity()*std::mem::size_of::<FactId>()+self.members.iter().map(|(owner,ids)|owner.capacity()+128+ids.capacity()*std::mem::size_of::<FactId>()).sum::<usize>()}
 pub fn insert(&mut self,fact:&BindingFact,id:FactId)->usize{
  if let BindingFact::MemberType(owner,_)|BindingFact::MemberGlobal(owner,_)|BindingFact::MemberProc(owner,_)|BindingFact::DeclaredMemberProc(owner,_)|BindingFact::MemberProcReturnType(owner,_)|BindingFact::ParentProcReturnType(owner,_)=fact{
   let fresh=!self.members.contains_key(owner);if fresh{self.members.insert(owner.clone(),Vec::new());}let rows=self.members.get_mut(owner).expect("inserted owner fact bucket");
   let before=rows.capacity();rows.push(id);
   return (if fresh{owner.len()+128}else{0})+rows.capacity().saturating_sub(before)*std::mem::size_of::<FactId>();
  }
  let rows=match fact {
   BindingFact::Global(name)=>&mut self.named[0][Sha256::digest(name.as_bytes())[0]as usize],
   BindingFact::GlobalType(name)=>&mut self.named[1][Sha256::digest(name.as_bytes())[0]as usize],
   BindingFact::GlobalProc(name)=>{let mut hash=Sha256::new();hash.update(b"/proc/");hash.update(name.as_bytes());&mut self.named[2][hash.finalize()[0]as usize]},
   BindingFact::Field(_)|BindingFact::FieldType(_)=>&mut self.fields,
   _=>&mut self.other,
  };
  let before=rows.capacity();rows.push(id);rows.capacity().saturating_sub(before)*std::mem::size_of::<FactId>()
 }
 pub fn field_ids(&self)->impl Iterator<Item=FactId>+'_ {self.fields.iter().copied()}
 pub fn member_groups(&self)->impl Iterator<Item=(&str,&[FactId])>{self.members.iter().map(|(owner,ids)|(owner.as_str(),ids.as_slice()))}
 pub fn selected<'a>(&'a self,frontier:&'a BindingChangeFrontier)->impl Iterator<Item=FactId>+'a{
  self.named.iter().enumerate().flat_map(move|(kind,partitions)|{
   let mask=match kind{0=>frontier.globals,1=>frontier.global_types,_=>frontier.global_procs};
   partitions.iter().enumerate().filter(move|(partition,_)|mask.is_none_or(|mask|mask[*partition/64]&(1u64<<(*partition%64))!=0)).flat_map(|(_,ids)|ids.iter().copied())
  }).chain(self.other.iter().copied().filter(move |_|frontier.other))
   .chain(self.fields.iter().copied().filter(move |_|frontier.field_readers.is_none()))
 }
}
