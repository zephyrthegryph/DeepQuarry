//! Demand-addressed owner/name inputs. Mutable maps only locate stable handles;
//! all semantic authority is in current authenticated Summary projections and
//! tracked presence/value/next reads. No catalog-wide dependency is observed.
use super::*;
use salsa::Setter as _;
#[derive(Clone,PartialEq,Eq)]
pub(super) struct SourceFacts {
 pub physical:bool,pub parent:Arc<[u8]>,pub fields:[u8;32],
 pub native:[[u8;32];2],pub types:[u8;32],pub authored:[u8;32],
}
#[salsa::input]
struct SourceInput { owner:Owner, #[returns(ref)] facts:Arc<SourceFacts> }
#[salsa::tracked(returns(clone))]
fn source_root(db:&dyn BindingDb,input:SourceInput)->Result<Arc<str>,String>{
 use receipts::{OwnerInputReads,OwnerInputFact as Fact};
 let facts=input.facts(db);let mut reads=OwnerInputReads::default();
 reads.record(Fact::Owner,input.owner(db).name(db).as_bytes().to_vec());
 reads.record(Fact::Physical,vec![facts.physical as u8]);
 reads.record(Fact::Parent,facts.parent.to_vec());
 reads.record(Fact::Fields,facts.fields.to_vec());reads.record(Fact::Types,facts.types.to_vec());
 for slot in 0..2{reads.record(Fact::Native(slot as u8),facts.native[slot].to_vec());}
 reads.record(Fact::Authored,facts.authored.to_vec());reads.identity().map(Arc::from)
}
#[salsa::input]
struct Owner {
 #[returns(ref)] name:String,
 present:bool,
 #[returns(ref)] globals:Vec<Name>,
 #[returns(ref)] fields:Vec<Name>,
}
#[salsa::input]
struct Name {
 owner:Owner,
 #[returns(ref)] name:String,
 available:bool,
 has_value:bool,
 #[returns(ref)] value:Option<String>,
 next:Option<Name>,
}
#[salsa::db]
trait BindingDb:salsa::Database {fn result_account(&self)->&Arc<dm_output::retained_memory::AllocationAccount>;}
#[salsa::db]
#[derive(Clone,Default)]
struct Database {storage:salsa::Storage<Self>,results:Arc<dm_output::retained_memory::AllocationAccount>}
#[salsa::db] impl salsa::Database for Database {}
#[salsa::db] impl BindingDb for Database {fn result_account(&self)->&Arc<dm_output::retained_memory::AllocationAccount>{&self.results}}
#[salsa::tracked(returns(clone))]
fn named_value(db:&dyn BindingDb,name:Name)->Result<Option<String>,String>{
 if !*name.available(db){return Err("unavailable current owner/name input".into());}
 if !*name.owner(db).present(db){return Ok(None);}
 Ok(name.value(db).clone())
}
#[salsa::tracked(returns(copy))]
fn named_presence(db:&dyn BindingDb,name:Name)->bool{*name.has_value(db)}
#[derive(Clone,PartialEq,Eq,Serialize,Deserialize)]
pub(super) struct RecordedInput{pub owner:String,pub name:Option<String>,pub roster:bool,pub stamp:[u8;32]}
#[derive(Clone,PartialEq,Eq,Serialize,Deserialize)]
pub(super) struct ContributionReceipt{pub version:u8,pub proof:[u8;32],#[serde(deserialize_with="read_recorded_inputs")]pub inputs:Vec<RecordedInput>}
fn read_recorded_inputs<'de,D:serde::Deserializer<'de>>(d:D)->Result<Vec<RecordedInput>,D::Error>{
 struct Rows;impl<'de>serde::de::Visitor<'de>for Rows{type Value=Vec<RecordedInput>;fn expecting(&self,f:&mut std::fmt::Formatter)->std::fmt::Result{f.write_str("bounded contribution inputs")}
 fn visit_seq<A:serde::de::SeqAccess<'de>>(self,mut seq:A)->Result<Self::Value,A::Error>{if seq.size_hint().is_some_and(|n|n>512){return Err(serde::de::Error::custom("contribution input bound"));}let mut rows=Vec::new();while let Some(row)=seq.next_element::<RecordedInput>()?{if rows.len()==512||row.owner.len()>16384||row.name.as_ref().is_some_and(|s|s.len()>16384){return Err(serde::de::Error::custom("contribution input bound"));}rows.push(row);}Ok(rows)}}d.deserialize_seq(Rows)
}
fn owner_stamp(db:&dyn BindingDb,owner:Owner,roster:bool)->Result<[u8;32],String>{
 if !roster{return crate::content_hash::compact(b"owner-contribution-presence-read-v1",&*owner.present(db)).ok_or("presence read encoding".into());}
 let globals:Vec<_>=owner.globals(db).iter().map(|name|name.name(db).as_str()).collect();
 let fields:Vec<_>=owner.fields(db).iter().map(|name|(name.owner(db).name(db).as_str(),name.name(db).as_str())).collect();
 crate::content_hash::compact(b"owner-contribution-owner-read-v1",&(*owner.present(db),globals,fields)).ok_or("owner read encoding".into())
}
fn name_stamp(db:&dyn BindingDb,name:Name)->Result<[u8;32],String>{
 let next=name.next(db).as_ref().map(|next|(next.owner(db).name(db).as_str(),next.name(db).as_str()));
 crate::content_hash::compact(b"owner-contribution-name-read-v1",&(*name.available(db),*name.has_value(db),name.value(db),next)).ok_or("name read encoding".into())
}
fn record_input(inputs:&mut BTreeMap<(String,Option<String>,bool),[u8;32]>,complete:&mut bool,key:(String,Option<String>,bool),stamp:[u8;32]){
 if !*complete{return;}if inputs.len()==512&&!inputs.contains_key(&key){inputs.clear();*complete=false;return;}inputs.insert(key,stamp);
}
struct LeasedContribution {row:oracle::Contribution,dependencies:Vec<String>,inputs:Vec<RecordedInput>,_lease:dm_output::retained_memory::AllocationReservation}
impl PartialEq for LeasedContribution {fn eq(&self,other:&Self)->bool{self.row==other.row&&self.dependencies==other.dependencies&&self.inputs==other.inputs}}
impl Eq for LeasedContribution {}
#[salsa::tracked(returns(clone),lru=16)]
fn contribution(db:&dyn BindingDb,owner:Owner)->Result<Arc<LeasedContribution>,String> {
 let mut reads=BTreeSet::from([owner.name(db).clone()]);
 let mut dependencies=reads.clone();
 let mut row=oracle::Contribution::default();
 let mut inputs=BTreeMap::new();let mut complete=true;
 record_input(&mut inputs,&mut complete,(owner.name(db).clone(),None,true),owner_stamp(db,owner,true)?);
 for name in owner.globals(db){
  record_input(&mut inputs,&mut complete,(name.owner(db).name(db).clone(),Some(name.name(db).clone()),false),name_stamp(db,*name)?);
  let value=named_value(db,*name)?.ok_or("current global name has no value")?;
  row.globals.push((name.name(db).clone(),value));
 }
 for start in owner.fields(db) {
  let mut current=Some(*start);let mut found=false;
  for _ in 0..64 {
   let Some(name)=current else{break};
   if !*name.available(db){return Err("unavailable current named ancestor input".into());}
   let ancestor=*name.owner(db);
   record_input(&mut inputs,&mut complete,(ancestor.name(db).clone(),None,false),owner_stamp(db,ancestor,false)?);
   record_input(&mut inputs,&mut complete,(ancestor.name(db).clone(),Some(name.name(db).clone()),false),name_stamp(db,name)?);
   // Negative owner presence is a real observed dependency too. Keep it in
   // runtime incidence even though no physical root exists to own on disk.
   dependencies.insert(ancestor.name(db).clone());
   // Explicit absent owner inputs invalidate readers when that owner appears.
   if !*ancestor.present(db){break;}
   reads.insert(ancestor.name(db).clone());
   if named_presence(db,name){found=true;break;}
   current=*name.next(db);
  }
  if !found{row.blocked.push(start.name(db).clone());}
 }
 row.reads=reads.into_iter().collect();
 let bytes=256+row.globals.iter().map(|(a,b)|a.capacity()+b.capacity()+64).sum::<usize>()+row.blocked.iter().chain(row.reads.iter()).map(|s|s.capacity()+32).sum::<usize>();
 // Reservation has no effect on the semantic result. Optional admission/GC is
 // outside this pure query; source bounds limit a single transient result.
 let dependencies:Vec<_>=dependencies.into_iter().collect();
 let bytes=bytes+dependencies.capacity()*std::mem::size_of::<String>()+dependencies.iter().map(String::capacity).sum::<usize>();
 // Oversized receipts decline optional cold admission, never the semantic row.
 let inputs:Vec<_>=inputs.into_iter().map(|((owner,name,roster),stamp)|RecordedInput{owner,name,roster,stamp}).collect();
 let bytes=bytes+inputs.capacity()*std::mem::size_of::<RecordedInput>()+inputs.iter().map(|input|input.owner.capacity()+input.name.as_ref().map_or(0,String::capacity)).sum::<usize>();
 let lease=db.result_account().reserve(bytes);Ok(Arc::new(LeasedContribution{row,dependencies,inputs,_lease:lease}))
}
#[salsa::tracked(returns(clone))]
fn identity(db:&dyn BindingDb,owner:Owner)->Result<[u8;32],String>{
 crate::content_hash::compact(b"owner-global-tracked-result-v1",&contribution(db,owner)?.row).ok_or_else(||"owner contribution identity encoding failed".into())
}
#[derive(Clone,PartialEq,Eq)]
struct SourceStamp {globals:[u8;32],fields:[u8;32],ancestor:[u8;32],alias:Option<String>}
struct NameEntry {slot:Name,stamp:Option<[u8;32]>}
struct OwnerEntry {slot:Owner,incidence:usize,source:Option<SourceStamp>,input:Option<SourceInput>,names:BTreeMap<String,NameEntry>}
/// Incidence of actual evaluated query reads, never a semantic result license.
/// A missing/bounded-out incidence frontier forces complete Salsa admission.
#[derive(Default)]
struct Consumers {
 slots:Vec<Owner>,forward:Vec<Vec<usize>>,reverse:Vec<Vec<usize>>,
 pending:BTreeSet<usize>,edge_bytes:usize,complete:bool,overflow:bool,
}
impl Consumers {
 const LIMIT:usize=8*1024*1024;
 fn register(&mut self,owner:Owner)->usize{
  let id=self.slots.len();self.slots.push(owner);
  if !self.overflow{self.forward.push(Vec::new());self.reverse.push(Vec::new());if self.bytes()>Self::LIMIT{self.disable();}}
  id
 }
 fn disable(&mut self){self.forward=Vec::new();self.reverse=Vec::new();self.pending.clear();self.edge_bytes=0;self.complete=false;self.overflow=true;}
 fn forget(&mut self,owner:usize){
  if self.overflow{return;}
  let reads=std::mem::take(&mut self.forward[owner]);
  self.edge_bytes=self.edge_bytes.saturating_sub(reads.capacity()*std::mem::size_of::<usize>());
  for source in reads{let readers=&mut self.reverse[source];if let Ok(at)=readers.binary_search(&owner){readers.remove(at);}}
 }
 fn observe(&mut self,owner:usize,mut reads:Vec<usize>){
  if self.overflow{return;}
  reads.sort_unstable();reads.dedup();if self.forward[owner]==reads{return;}self.forget(owner);
  // Reserve the exact vector growth before retaining any new edges. This is
  // compact incidence of stable Salsa input addresses, not duplicated paths.
  let growth=reads.capacity()*std::mem::size_of::<usize>()+reads.iter().map(|source|{let row=&self.reverse[*source];if row.len()==row.capacity(){row.capacity().max(4)*std::mem::size_of::<usize>()}else{0}}).sum::<usize>();
  if self.bytes().saturating_add(growth)>Self::LIMIT{self.disable();return;}
  for source in &reads{
   let readers=&mut self.reverse[*source];let old=readers.capacity();
   if let Err(at)=readers.binary_search(&owner){readers.insert(at,owner);}
   self.edge_bytes+=(readers.capacity()-old)*std::mem::size_of::<usize>();
  }
  self.edge_bytes+=reads.capacity()*std::mem::size_of::<usize>();self.forward[owner]=reads;
  if self.bytes()>Self::LIMIT{self.disable();}
 }
 fn invalidate(&mut self,owner:usize){
  if self.overflow{return;}
  let growth=(self.reverse[owner].len()+1)*64;
  if self.bytes().saturating_add(growth)>Self::LIMIT{self.pending.clear();self.complete=false;return;}
  self.pending.insert(owner);
  self.pending.extend(self.reverse[owner].iter().copied());
  if self.bytes()>Self::LIMIT{
   // Complete recomputation repairs this optional demand frontier; no result
   // becomes absent because candidate metadata could not be retained.
   self.pending.clear();self.complete=false;
  }
 }
 fn bytes(&self)->usize{
  self.slots.capacity()*std::mem::size_of::<Owner>()+(self.forward.capacity()+self.reverse.capacity())*std::mem::size_of::<Vec<usize>>()+self.edge_bytes+self.pending.len()*64
 }
}
#[derive(Default)]
pub(super) struct Queries {db:Database,owners:BTreeMap<String,OwnerEntry>,bytes:usize,nodes:usize,initialized:bool,aliases:BTreeMap<String,String>,consumers:Consumers}
impl Queries {
 const INPUT_LIMIT:usize=256*1024*1024;
 pub(super) fn begin_sources(&mut self){if self.bytes>Self::INPUT_LIMIT*3/4{*self=Self::default();}}
 pub fn bytes(&self)->usize{self.bytes+self.db.results.live_bytes()+self.aliases.iter().map(|(key,value)|key.capacity()+value.capacity()+96).sum::<usize>()+self.consumers.bytes()}
 fn owner(&mut self,path:&str,headers:&BTreeMap<String,summary::SummaryHandle>)->Result<Owner,String>{
  if let Some(entry)=self.owners.get(path){return Ok(entry.slot);}
  let charge=path.len()+512;
  if self.owners.len()>=100256||self.bytes.saturating_add(charge)>Self::INPUT_LIMIT{return Err("named owner input arena bound".into());}
  let slot=Owner::new(&self.db,path.to_owned(),headers.contains_key(path),Vec::new(),Vec::new());
  let incidence=self.consumers.register(slot);
  self.owners.insert(path.to_owned(),OwnerEntry{slot,incidence,source:None,input:None,names:BTreeMap::new()});self.bytes+=charge;Ok(slot)
 }
 pub(super) fn source_identity(&mut self,path:&str,facts:SourceFacts)->Result<Arc<str>,String>{
  let owner=self.owner(path,&BTreeMap::new())?;
  let old=self.owners.get(path).and_then(|entry|entry.input);
  let input=if let Some(input)=old{
   if input.facts(&self.db).as_ref()!=&facts{
    let charge=facts.parent.len()+std::mem::size_of::<SourceFacts>()+256;
    if self.bytes.saturating_add(charge)>Self::INPUT_LIMIT{return Err("owner source input arena bound".into());}
    self.bytes+=charge;input.set_facts(&mut self.db).to(Arc::new(facts));
   }input
  }else{
   let charge=facts.parent.len()+std::mem::size_of::<SourceFacts>()+512;
   if self.bytes.saturating_add(charge)>Self::INPUT_LIMIT{return Err("owner source input arena bound".into());}
   self.bytes+=charge;let input=SourceInput::new(&self.db,owner,Arc::new(facts));
   self.owners.get_mut(path).ok_or("missing owner source address")?.input=Some(input);input
  };
  source_root(&self.db,input)
 }
 fn name(&mut self,path:&str,name:&str,headers:&BTreeMap<String,summary::SummaryHandle>)->Result<Name,String>{
  let owner=self.owner(path,headers)?;
  if let Some(entry)=self.owners.get(path).and_then(|e|e.names.get(name)){return Ok(entry.slot);}
  // Includes both address-tree metadata and Salsa input/query cells, not just
  // string bytes. No uncharged parallel semantic map is retained.
  let value=headers.get(path).and_then(|r|r.globals.get(name)).cloned();
  let charge=name.len().saturating_mul(2)+value.as_ref().map_or(0,String::capacity)+768;
  if self.bytes.saturating_add(charge)>Self::INPUT_LIMIT{return Err("demanded named input arena bound".into());}
  let slot=Name::new(&self.db,owner,name.to_owned(),false,value.is_some(),value,None);
  self.owners.get_mut(path).ok_or("missing named owner address")?.names.insert(name.to_owned(),NameEntry{slot,stamp:None});
  self.bytes+=charge;self.nodes+=1;Ok(slot)
 }
 fn ensure_chain(&mut self,path:&str,name:&str,headers:&BTreeMap<String,summary::SummaryHandle>)->Result<Name,String>{
  let first=self.name(path,name,headers)?;let mut path=path.to_owned();let mut seen=BTreeSet::new();
  for _ in 0..64 {
   if !seen.insert(path.clone()){break;}
   let node=self.name(&path,name,headers)?;
   let header=headers.get(&path);
   let stamp=header.map(|r|r.ancestor_facts).unwrap_or([0;32]);
   if self.owners.get(&path).and_then(|r|r.names.get(name)).is_some_and(|r|r.stamp==Some(stamp)){break;}
   let value=header.and_then(|r|r.globals.get(name)).cloned();
   let parent=if value.is_some(){None}else{header.and_then(|r|r.parent.clone())};
   let next=parent.as_deref().map(|p|self.name(p,name,headers)).transpose()?;
   if *node.has_value(&self.db)!=value.is_some(){node.set_has_value(&mut self.db).to(value.is_some());}
   if node.value(&self.db)!=&value{self.bytes+=value.as_ref().map_or(0,String::len)+64;node.set_value(&mut self.db).to(value);}
   if *node.next(&self.db)!=next{self.bytes+=32;node.set_next(&mut self.db).to(next);}
   if !*node.available(&self.db){node.set_available(&mut self.db).to(true);}
   self.owners.get_mut(&path).and_then(|r|r.names.get_mut(name)).ok_or("missing named input stamp")?.stamp=Some(stamp);
   let Some(parent)=parent else{break};path=parent;
  }
  Ok(first)
 }
 pub fn update(&mut self,headers:&BTreeMap<String,summary::SummaryHandle>,shared:&SharedLowerBindings,transitions:&BTreeSet<String>,removals:&BTreeSet<String>)->Result<(),String>{
  let result=self.update_inner(headers,shared,transitions,removals);
  // Partial Salsa input writes cannot establish an accepted producer frontier.
  // Fail explicitly and force complete input admission on the next retry.
  if result.is_err(){*self=Self::default();}result
 }
 fn update_inner(&mut self,headers:&BTreeMap<String,summary::SummaryHandle>,shared:&SharedLowerBindings,transitions:&BTreeSet<String>,removals:&BTreeSet<String>)->Result<(),String>{
  let started=std::time::Instant::now();
  // Tombstones and old Salsa versions cannot be freed individually. Reset only
  // this optional memo/address arena before admitting the next bounded frontier.
  if self.bytes>Self::INPUT_LIMIT*3/4{*self=Self::default();}
  // Current authenticated SourceInput roots mint this delta at the directory
  // producer. Only initial/reset admission visits the complete owner roster.
  let initial=!self.initialized;
  let mut demanded: BTreeSet<String>=if initial{headers.keys().cloned().collect()}else{transitions.clone()};
  // Aliases are a distinct sparse input projection. An alias update can alter
  // a field's ancestor route without changing the owner's Summary root.
  for (owner,value) in &shared.modified_instances{if self.aliases.get(owner)!=Some(value){demanded.insert(owner.clone());}}
  for owner in self.aliases.keys(){if !shared.modified_instances.contains_key(owner){demanded.insert(owner.clone());}}
  if !initial{for owner in demanded.iter().chain(removals.iter()){if let Some(entry)=self.owners.get(owner){self.consumers.invalidate(entry.incidence);}}}
  let mut changed=Vec::new();let mut refreshed=0usize;let mut unchanged=0usize;
  for path in &demanded {
   let Some(header)=headers.get(path)else{continue};
   let slot=self.owner(path,headers)?;
   let stamp=SourceStamp{globals:header.globals_facts,fields:header.fields_facts,ancestor:header.ancestor_facts,alias:shared.modified_instances.get(path).cloned()};
   let prior=self.owners.get(path).and_then(|e|e.source.clone());
   if prior.as_ref()==Some(&stamp){unchanged+=1;continue;}
   if !*slot.present(&self.db){slot.set_present(&mut self.db).to(true);}
   // Only current changed semantic projections inspect payload inventories.
   if prior.as_ref().is_none_or(|p|p.globals!=stamp.globals){
    let names:Vec<_>=header.globals.keys().map(|name|self.ensure_chain(path,name,headers)).collect::<Result<_,_>>()?;
    self.bytes+=names.capacity()*std::mem::size_of::<Name>()+64;slot.set_globals(&mut self.db).to(names);
   }
   if prior.as_ref().is_none_or(|p|p.fields!=stamp.fields||p.alias!=stamp.alias){
    let start=stamp.alias.as_deref().unwrap_or(path);
    let names:Vec<_>=header.fields.iter().map(|name|self.ensure_chain(start,name,headers)).collect::<Result<_,_>>()?;
    self.bytes+=names.capacity()*std::mem::size_of::<Name>()+64;slot.set_fields(&mut self.db).to(names);
   }
   if prior.as_ref().is_none_or(|p|p.ancestor!=stamp.ancestor){changed.push(path.clone());}
   self.owners.get_mut(path).ok_or("missing current owner source stamp")?.source=Some(stamp);refreshed+=1;
  }
  let removed:Vec<_>=if initial{self.owners.iter().filter(|(path,e)|e.source.is_some()&&!headers.contains_key(*path)).map(|(path,_)|path.clone()).collect()}else{removals.iter().cloned().collect()};
  for path in removed {
   let Some(entry)=self.owners.get_mut(&path)else{continue};let slot=entry.slot;entry.source=None;
   slot.set_present(&mut self.db).to(false);slot.set_globals(&mut self.db).to(Vec::new());slot.set_fields(&mut self.db).to(Vec::new());changed.push(path);
  }
  // Changes refresh ONLY names already demanded at this owner. New ancestor
  // routes extend those exact chains, including explicit absent name/owner slots.
  for path in changed {
   let names:Vec<_>=self.owners.get(&path).ok_or("missing changed name owner")?.names.keys().cloned().collect();
   for name in names{self.ensure_chain(&path,&name,headers)?;}
  }
  if self.bytes>Self::INPUT_LIMIT{return Err("named input cumulative arena bound".into());}
  let alias_bytes=shared.modified_instances.iter().map(|(key,value)|key.len()+value.len()+96).sum::<usize>();
  if alias_bytes>8*1024*1024{return Err("named alias input projection bound".into());}
  self.aliases=shared.modified_instances.iter().map(|(key,value)|(key.clone(),value.clone())).collect();self.initialized=true;
  if std::env::var_os("DM_BUILD_TRACE").is_some(){eprintln!("DM_BUILD_TRACE owner named inputs: unchanged={unchanged} refreshed={refreshed} input_delta={} initial={initial} owners={} demanded_names={} resident_bytes={} seconds={:.3}",demanded.len(),self.owners.len(),self.nodes,self.bytes(),started.elapsed().as_secs_f64());}
  Ok(())
 }
 fn admit_result(&mut self)->Result<(),String>{
  if self.db.results.live_bytes()>12*1024*1024{
   // Salsa LRU releases values at revision boundaries. This private database
   // synthetic revision changes no authoritative input and no semantic output.
   salsa::Database::synthetic_write(&mut self.db,salsa::Durability::LOW);
  }
  if self.db.results.live_bytes()>32*1024*1024{return Err("owner contribution value admission bound".into());}Ok(())
 }
 pub fn candidates(&self,headers:&BTreeMap<String,summary::SummaryHandle>,cold:bool)->Vec<String>{
  if cold||!self.consumers.complete||self.consumers.overflow{headers.keys().cloned().collect()}else{self.consumers.pending.iter().map(|id|self.consumers.slots[*id].name(&self.db)).filter(|owner|headers.contains_key(*owner)).cloned().collect()}
 }
 pub fn accepted(&mut self,removed:&BTreeSet<String>){
  for owner in removed{if let Some(entry)=self.owners.get(owner){self.consumers.forget(entry.incidence);}}
  self.consumers.pending.clear();self.consumers.complete=!self.consumers.overflow;
 }
 pub fn identity(&mut self,path:&str)->Result<[u8;32],String>{
  self.admit_result()?;let owner=self.owners.get(path).ok_or("missing current tracked owner")?.slot;
  let proof=identity(&self.db,owner)?;let row=contribution(&self.db,owner)?;
  let owner=self.owners.get(path).ok_or("missing contribution incidence owner")?.incidence;
  let reads=row.dependencies.iter().map(|source|self.owners.get(source).map(|entry|entry.incidence)).collect::<Option<Vec<_>>>();
  if let Some(reads)=reads{self.consumers.observe(owner,reads);}else{self.consumers.disable();}Ok(proof)
 }
 pub fn row(&mut self,path:&str)->Result<oracle::Contribution,String>{self.admit_result()?;let owner=self.owners.get(path).ok_or("missing current tracked owner")?.slot;Ok(contribution(&self.db,owner)?.row.clone())}
 pub fn receipt(&mut self,path:&str,proof:[u8;32])->Result<ContributionReceipt,String>{self.admit_result()?;let owner=self.owners.get(path).ok_or("missing current tracked owner")?.slot;let row=contribution(&self.db,owner)?;Ok(ContributionReceipt{version:1,proof,inputs:row.inputs.clone()})}
 pub fn admit_receipt(&mut self,path:&str,proof:[u8;32],receipt:&ContributionReceipt)->Result<bool,String>{
  if receipt.version!=1||receipt.proof!=proof||receipt.inputs.is_empty()||receipt.inputs.len()>512{return Ok(false);}
  let mut previous=None;let mut dependencies=BTreeSet::new();let mut own=false;
  for input in &receipt.inputs{
   if input.owner.len()>16384||input.name.as_ref().is_some_and(|name|name.len()>16384){return Ok(false);}
   let key=(&input.owner,&input.name,input.roster);if previous.is_some_and(|old|old>=key){return Ok(false);}previous=Some(key);
   let Some(entry)=self.owners.get(&input.owner)else{return Ok(false)};
   let stamp=if let Some(name)=&input.name{let Some(named)=entry.names.get(name)else{return Ok(false)};name_stamp(&self.db,named.slot)?}else{if input.owner==path&&input.roster{own=true;}owner_stamp(&self.db,entry.slot,input.roster)?};
   if stamp!=input.stamp{return Ok(false);}dependencies.insert(entry.incidence);
  }
  if !own{return Ok(false);}let Some(owner)=self.owners.get(path)else{return Ok(false)};
  self.consumers.observe(owner.incidence,dependencies.into_iter().collect());Ok(!self.consumers.overflow)
 }
}
