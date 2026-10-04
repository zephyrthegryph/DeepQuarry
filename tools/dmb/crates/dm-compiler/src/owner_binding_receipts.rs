//! Current declaration-producer receipts; historical row IDs never license reuse.
use super::*;
#[derive(Clone,Serialize,Deserialize)]
pub(crate) struct ClassBindingReceipt {pub fields:[u8;32],pub native:[[u8;32];2]}
#[derive(Eq,PartialEq)]
struct ListIdentity{kind:byond_dmb::dmb::ListReferenceIdentityKind,digest:[u8;32],words:usize,width:usize}
impl ListIdentity{
 fn compact(identity:byond_dmb::dmb::ListReferenceIdentity)->Option<Self>{
  use byond_dmb::dmb::ListReferenceIdentityKind;
  let text=match identity.kind{ListReferenceIdentityKind::RawBytesSHA=>identity.digest.as_str(),ListReferenceIdentityKind::ProjectedPlanIdentity=>identity.digest.strip_prefix("projected-plan-v2:")?};
  Some(Self{kind:identity.kind,digest:snapshot::parse_digest(text)?,words:identity.words,width:identity.width})
 }
}
enum ListWitness{Row(dm_output::typed_table::RowLicense),Exact(ListIdentity)}
struct ListGuard{id:u32,witness:ListWitness}
pub(super) struct ProducerInput {pub owner:Arc<str>,pub parent:Arc<[u8]>,pub parent_terminal:bool,pub receipt:Arc<ClassBindingReceipt>}
enum Authority {Journal{parent:u32,lists:[u32;3]},Exact(Box<ExactAuthority>)}
struct ExactAuthority {row_license:Option<dm_output::typed_table::RowLicense>,legacy_row:Option<Box<byond_dmb::dmb::Class>>,guards:Vec<projection::DependencyGuard>,prefix:Option<dm_output::assembly::BindingPrefixLicense>,lists:Vec<ListGuard>}
struct RetainedNames{names:Arc<projection::NamedFields>,_reservation:dm_output::retained_memory::AllocationReservation}
struct Entry {authority:Authority,input:Option<Arc<ProducerInput>>,receipt:Arc<ClassBindingReceipt>,names:Option<Arc<RetainedNames>>,_reservation:dm_output::retained_memory::AllocationReservation}
#[derive(Clone,Default,Serialize,Deserialize)]
pub(crate) struct NamedDirectory{lists:dm_store::AddressedMap<String>,payloads:dm_store::AddressedMap<projection::NamedDirectoryRow>}
impl NamedDirectory{
 pub(crate) fn bind(&mut self,store:&Store)->std::io::Result<()>{self.lists.bind(store)?;self.payloads.bind(store)}
 fn retained_bytes(&self)->usize{self.lists.retained_bytes()+self.payloads.retained_bytes()+std::mem::size_of::<Self>()}
 fn capture_owned(&self,store:&Store,stage:&dm_store::ProducerStage)->std::io::Result<(Self,Vec<Key>)>{let(lists,list_root)=self.lists.capture_owned(store,stage)?;let(payloads,payload_root)=self.payloads.capture_owned(store,stage)?;Ok((Self{lists,payloads},vec![list_root,payload_root]))}
}
struct BaseDirectory{map:NamedDirectory,lists:Vec<std::ops::Range<usize>>,_reservation:dm_output::retained_memory::AllocationReservation}
impl Entry {
 fn dependencies(&self,class:u32)->Vec<(u8,usize)>{match &self.authority{Authority::Journal{parent,lists}=>{
  let mut keys=vec![(0,class as usize),(0,*parent as usize)];for id in lists{if *id!=0xffff{keys.push((1,*id as usize));}}keys.sort_unstable();keys.dedup();keys
 },Authority::Exact(_)=>Vec::new()}}
}
#[derive(Default)]
pub(crate) struct BindingReceiptFrontier {
 base_directory:Option<BaseDirectory>,
 shared_names:BTreeMap<usize,std::sync::Weak<RetainedNames>>,shared_names_reservation:Option<dm_output::retained_memory::AllocationReservation>,
 rows:HashMap<u32,Entry>,projections:projection::Cache,
 dependents:BTreeMap<(u8,usize),Vec<u32>>,reverse_bytes:usize,reverse_reservation:Option<dm_output::retained_memory::AllocationReservation>,parent_names:BTreeMap<u32,Arc<[u8]>>,parent_bytes:usize,parent_reservation:Option<dm_output::retained_memory::AllocationReservation>,checkpoint:Option<(dm_output::typed_table::RowChangeCheckpoint,dm_output::typed_table::RowChangeCheckpoint)>,checkpoint_prefix:Option<dm_output::assembly::BindingPrefixLicense>,
 account:Arc<dm_output::retained_memory::AllocationAccount>,hits:usize,derived:usize,journal_invalidated:usize,journal_resets:usize,
}
impl BindingReceiptFrontier {
 const LIMIT:usize=24*1024*1024;
 fn charge_reverse(&mut self){self.reverse_reservation.get_or_insert_with(||self.account.reserve(0)).resize(self.reverse_bytes);}
 fn charge_parents(&mut self){self.parent_reservation.get_or_insert_with(||self.account.reserve(0)).resize(self.parent_bytes);}
 fn parent_name(&mut self,image:&impl AssemblyImage,id:u32)->Result<Arc<[u8]>,String>{
  if let Some(name)=self.parent_names.get(&id){return Ok(name.clone());}
  let value=if (id as usize)<image.class_count(){let row=image.class(id as usize).map_err(|e|e.to_string())?;image.string_value(row.path_string_id()).map_err(|e|e.to_string())?}else{None};
  let name:Arc<[u8]>=Arc::from(value.as_deref().unwrap_or_default());
  let charge=name.len()+144;
  if self.parent_bytes.saturating_add(charge)<=4*1024*1024&&self.account.live_bytes().saturating_add(charge)<Self::LIMIT{
   self.parent_bytes+=charge;self.parent_names.insert(id,name.clone());self.charge_parents();
  }Ok(name)
 }
 fn remove(&mut self,class:u32){if let Some(entry)=self.rows.remove(&class){for dependency in entry.dependencies(class){if let Some(owners)=self.dependents.get_mut(&dependency){if let Ok(at)=owners.binary_search(&class){owners.remove(at);}if owners.is_empty(){self.reverse_bytes=self.reverse_bytes.saturating_sub(112+owners.capacity()*4);self.dependents.remove(&dependency);}}}self.charge_reverse();}}
 fn invalidate_all(&mut self){self.base_directory=None;self.journal_invalidated+=self.rows.len();self.journal_resets+=1;self.rows.clear();self.dependents.clear();self.reverse_bytes=0;self.charge_reverse();self.parent_names.clear();self.parent_bytes=0;self.charge_parents();}
 /// Producer-boundary reconciliation, using the same row mutation authority as
 /// individual licenses. Unknown/overflowed history revokes optional receipts.
 fn reconcile(&mut self,image:&impl AssemblyImage)->bool{
  let Some(current)=image.binding_changes_checkpoint()else{return false};
  let Some(prefix)=image.binding_prefix_license()else{return false};
  if let Some(checkpoint)=&self.checkpoint{
   let changes=if self.checkpoint_prefix.as_ref().is_some_and(|old|image.accepts_binding_prefix(old)){image.binding_changes_since(checkpoint)}else{None};
   if let Some((classes,lists))=changes{
    let mut invalid=BTreeSet::new();
    for(kind,ranges)in [(0u8,classes),(1u8,lists)]{for range in ranges{
     if kind==0{let names:Vec<_>=self.parent_names.range((range.start as u32)..).take_while(|(id,_)|(**id as usize)<range.end).map(|(id,_)|*id).collect();for id in names{if let Some(name)=self.parent_names.remove(&id){self.parent_bytes=self.parent_bytes.saturating_sub(name.len()+144);}}self.charge_parents();}
     if kind==1{if let Some(base)=&mut self.base_directory{if base.lists.len()<4096{base.lists.push(range.clone());}else{self.base_directory=None;}}}
     for(_,owners)in self.dependents.range((kind,range.start)..(kind,range.end)){invalid.extend(owners.iter().copied());}
    }}
    self.journal_invalidated+=invalid.len();for class in invalid{self.remove(class);}
   }else{self.invalidate_all();}
  }else{self.invalidate_all();}
  self.checkpoint=Some(current);self.checkpoint_prefix=Some(prefix);true
 }
 pub(super) fn sealed_roster(&mut self,image:&impl AssemblyImage)->Option<Vec<Option<Arc<ProducerInput>>>>{
  if !self.reconcile(image){return None;}
  let rows=(0..image.class_count()).map(|class|self.rows.get(&(class as u32)).and_then(|entry|entry.input.clone())).collect::<Vec<_>>();
  self.hits+=rows.iter().filter(|row|row.is_some()).count();
  if std::env::var_os("DM_BUILD_TRACE").is_some(){eprintln!("DM_BUILD_TRACE owner producer sealed roster: classes={} accepted={} journal_invalidated={} journal_resets={} dependency_keys={} frontier_bytes={} reverse_bytes={} shared_parent_bytes={} entry_bytes={}",rows.len(),rows.iter().filter(|row|row.is_some()).count(),self.journal_invalidated,self.journal_resets,self.dependents.len(),self.account.live_bytes(),self.reverse_bytes,self.parent_bytes,std::mem::size_of::<Entry>());}Some(rows)
 }

 /// Minted by the actual declaration producer after this owner's last write.
 /// This frontier is generation-local, never restored from an old image.
 pub fn capture(&mut self,image:&impl AssemblyImage,class:u32)->Result<Option<Arc<ClassBindingReceipt>>,String>{
  let row=image.class(class as usize).map_err(|e|e.to_string())?;
  let mut projections=projection::Build::new(&mut self.projections);
  let fields=projections.get(image,row.defining_variable_list_id(),false)?;
  let native=[projections.get(image,row.lists_and_procs[0],true)?,projections.get(image,row.lists_and_procs[1],true)?];
  let receipt=Arc::new(ClassBindingReceipt{fields:fields.digest,native:[native[0].digest,native[1].digest]});drop(projections);
  let names=if image.binding_changes_checkpoint().is_some()&&image.binding_prefix_license().is_some(){projection::NamedFields::capture(Arc::clone(&fields))}else{None};
  let mut guards=Vec::new();let mut supported=true;
  if image.binding_prefix_license().is_none(){for (id,is_native,projection) in [(row.defining_variable_list_id(),false,fields),(row.lists_and_procs[0],true,Arc::clone(&native[0])),(row.lists_and_procs[1],true,Arc::clone(&native[1]))]{
   if id==0xffff{continue;}
   if let Some(guard)=projection::DependencyGuard::capture(image,id,is_native,projection)?{guards.push(guard);}else{supported=false;}
  }
  }
  self.derived+=1;
  if supported{self.retain(image,class,row,Arc::clone(&receipt),guards,names)?;}else{self.remove(class);}
  Ok(Some(receipt))
 }
 /// Forwarding requires the current producer's exact backing guard as well as
 /// the authenticated historical symbolic projection; source IDs are not proof.
 pub fn accepted(&mut self,image:&impl AssemblyImage,class:u32,receipt:Arc<ClassBindingReceipt>)->Result<(),String>{
  // The caller has already accepted the CURRENT semantic incoming identity,
  // authenticated symbolic range and exact class replacement. Forward that
  // producer result under current prefix/list authority, without re-decoding
  // all referenced physical names. Unsupported images keep exact fallback.
  if image.binding_prefix_license().is_some(){
   let row=image.class(class as usize).map_err(|e|e.to_string())?;
   self.retain(image,class,row,receipt,Vec::new(),None)?;return Ok(());
  }
  let current=self.capture(image,class)?;
  if current.as_ref().is_none_or(|current|current.fields!=receipt.fields||current.native!=receipt.native){self.remove(class);}
  Ok(())
 }
 fn retain(&mut self,image:&impl AssemblyImage,class:u32,row:byond_dmb::dmb::Class,receipt:Arc<ClassBindingReceipt>,guards:Vec<projection::DependencyGuard>,names:Option<Arc<projection::NamedFields>>)->Result<(),String>{
  let journal=self.reconcile(image);let ids=[row.defining_variable_list_id(),row.lists_and_procs[0],row.lists_and_procs[1]];
  let parent=if journal{Some(self.parent_name(image,row.parent_class_id())?)}else{None};
  let parent_extra=if journal&&!self.parent_names.contains_key(&row.parent_class_id()){parent.as_ref().map_or(0,|name|name.len()+32)}else{0};
  let owner_value=if journal{image.string_value(row.path_string_id()).map_err(|e|e.to_string())?}else{None};
  let input=if journal{owner_value.as_ref().and_then(|bytes|std::str::from_utf8(bytes.as_ref()).ok()).map(|owner|{
   Arc::new(ProducerInput{owner:Arc::from(owner),parent_terminal:row.parent_class_id()==0xffff,parent:parent.expect("current parent producer result"),receipt:Arc::clone(&receipt)})
  })}else{None};
  let mut extra=0usize;
  let authority=if journal{Authority::Journal{parent:row.parent_class_id(),lists:ids}}else{
   let prefix=image.binding_prefix_license();let mut lists=Vec::new();
   if prefix.is_some(){for id in ids{if id==0xffff{continue;}let witness=if let Some(license)=image.list_row_license(id as usize){ListWitness::Row(license)}else{
    let Some(identity)=image.list_reference_identity(id).map_err(|e|e.to_string())?.and_then(ListIdentity::compact)else{self.remove(class);return Ok(())};ListWitness::Exact(identity)
   };lists.push(ListGuard{id,witness});}}
   let row_license=image.class_row_license(class as usize);let legacy_row=row_license.is_none().then(||Box::new(row));
   extra=std::mem::size_of::<ExactAuthority>()+32+legacy_row.as_ref().map_or(0,|_|std::mem::size_of::<byond_dmb::dmb::Class>()+32)+guards.capacity()*std::mem::size_of::<projection::DependencyGuard>()+guards.iter().map(|guard|guard.charge()).sum::<usize>()+lists.capacity()*std::mem::size_of::<ListGuard>();
   Authority::Exact(Box::new(ExactAuthority{row_license,legacy_row,guards,prefix,lists}))
  };
  self.remove(class);
  let mut entry=Entry{authority,input,receipt,names:None,_reservation:self.account.reserve(0)};let dependencies=entry.dependencies(class);
  // Charge actual shared key nodes and packed incidence capacity once.
  let reverse_growth=dependencies.iter().map(|dependency|match self.dependents.get(dependency){None=>112+16,Some(owners)if owners.len()==owners.capacity()=>owners.capacity().max(4)*4,Some(_)=>0}).sum::<usize>();
  let charge=std::mem::size_of::<Entry>()+std::mem::size_of::<ClassBindingReceipt>()+48+extra+parent_extra+entry.input.as_ref().map_or(0,|input|input.owner.len()+std::mem::size_of::<ProducerInput>()+64);
  if self.rows.len()>=100000||self.account.live_bytes().saturating_add(charge).saturating_add(reverse_growth)>Self::LIMIT{return Ok(());}
  if journal{if let Some(names)=names{let key=names.source_allocation();let shared=self.shared_names.get(&key).and_then(std::sync::Weak::upgrade).filter(|shared|names.shares_source(&shared.names));
   if let Some(shared)=shared{entry.names=Some(shared);}else{let payload_charge=names.charge()+std::mem::size_of::<RetainedNames>()+64;
    let index_charge=if self.shared_names_reservation.is_none(){4096*96}else{0};
    if self.account.live_bytes().saturating_add(charge).saturating_add(reverse_growth).saturating_add(payload_charge).saturating_add(index_charge)<=Self::LIMIT{
     self.shared_names_reservation.get_or_insert_with(||self.account.reserve(4096*96));if self.shared_names.len()>=4096{self.shared_names.retain(|_,weak|weak.strong_count()>0);}
     let shared=Arc::new(RetainedNames{names,_reservation:self.account.reserve(payload_charge)});if self.shared_names.len()<4096{self.shared_names.insert(key,Arc::downgrade(&shared));}entry.names=Some(shared);
    }
   }
  }}
  for dependency in dependencies{
   if !self.dependents.contains_key(&dependency){self.reverse_bytes+=112;self.dependents.insert(dependency,Vec::new());}
   let owners=self.dependents.get_mut(&dependency).expect("admitted reverse key");let old=owners.capacity();
   if owners.len()==old{let wanted=if old==0{4}else{old*2};owners.reserve_exact(wanted-owners.len());}
   self.reverse_bytes+=(owners.capacity()-old)*4;
   if let Err(at)=owners.binary_search(&class){owners.insert(at,class);}
  }self.charge_reverse();
  entry._reservation=self.account.reserve(charge);self.rows.insert(class,entry);Ok(())
 }

 fn valid(image:&impl AssemblyImage,entry:&ExactAuthority)->Result<bool,String>{
  let row_valid=entry.row_license.as_ref().is_none_or(|license|image.accepts_class_row(license));
  // Native/untracked rows use the original exact class read below in get.
  if entry.row_license.is_some()&&!row_valid{return Ok(false);}
  if let Some(prefix)=&entry.prefix{
   if !image.accepts_binding_prefix(prefix){return Ok(false);}
   for guard in &entry.lists{let valid=match &guard.witness{
    ListWitness::Row(license)=>image.accepts_list_row(license),
    ListWitness::Exact(identity)=>image.list_reference_identity(guard.id).map_err(|e|e.to_string())?.and_then(ListIdentity::compact).as_ref()==Some(identity)
   };if !valid{return Ok(false);}}
  }else{for guard in &entry.guards{if !guard.valid(image)?{return Ok(false);}}}
  Ok(true)
 }
 pub(super) fn producer_input(&mut self,image:&impl AssemblyImage,class:u32)->Result<Option<Arc<ProducerInput>>,String>{
  if !self.reconcile(image){return Ok(None);}
  let result=self.rows.get(&class).and_then(|entry|entry.input.clone());if result.is_some(){self.hits+=1;}Ok(result)
 }
 /// Outer None means no current complete producer projection. Inner None is
 /// authenticated absence in that complete directory, never budget absence.
 /// The optional kind is part of the same complete current variable projection.
 /// Legacy payloads retain authoritative membership but demand the row kind.
 pub(crate) fn local_kind(&mut self,image:&impl AssemblyImage,class:u32,name:&str)->Result<Option<Option<(u32,u32,Option<u8>)>>,String>{
  if !self.reconcile(image){return Ok(None);}
  if let Some(entry)=self.rows.get(&class){if matches!(&entry.authority,Authority::Journal{..}){if let Some(names)=&entry.names{return Ok(Some(names.names.local_kind(name)));}}}
  let Some(base)=&self.base_directory else{return Ok(None)};
  // Each generic demand may acquire one bounded directory and leaf. Reserve
  // that worst case inside the existing component envelope before reading.
  if base.map.retained_bytes().saturating_add(8*1024*1024)>14*1024*1024{return Ok(None);}
  let row=image.class(class as usize).map_err(|error|error.to_string())?;let list=row.defining_variable_list_id();if base.lists.iter().any(|range|range.contains(&(list as usize))){return Ok(None);}
  let Some(payload)=base.map.lists.get(&list.to_string()).map_err(|error|error.to_string())?else{return Ok(None)};
  if payload.len()!=64||!payload.bytes().all(|byte|byte.is_ascii_hexdigit()){return Err("named directory payload key invalid".into());}
  if base.map.retained_bytes().saturating_add(8*1024*1024)>14*1024*1024{return Ok(None);}
  let Some(directory)=base.map.payloads.get(&payload).map_err(|error|error.to_string())?else{return Err("named directory payload missing".into())};
  let temporary=dm_store::AddressedValue::retained_bytes(&directory)+base.lists.capacity()*std::mem::size_of::<std::ops::Range<usize>>();
  if base.map.retained_bytes().saturating_add(temporary)>14*1024*1024{self.base_directory=None;return Ok(None);}
  Ok(Some(directory.local_kind(name)))
 }
 /// Only the declaration-base decoder may attach this component, immediately
 /// after restoring the image owned by the same authenticated snapshot head.
 pub(crate) fn attach_base_directory(&mut self,image:&impl AssemblyImage,map:NamedDirectory)->Result<(),String>{if !self.reconcile(image)||map.retained_bytes()>14*1024*1024||self.account.live_bytes().saturating_add(14*1024*1024)>Self::LIMIT{return Ok(());}self.base_directory=Some(BaseDirectory{map,lists:Vec::new(),_reservation:self.account.reserve(14*1024*1024)});Ok(())}
 /// Capture only complete actual producer exports; uncovered owners retain
 /// the exact fallback. The fixed bound includes resident builder metadata.
 pub(crate) fn capture_base_directory(&mut self,image:&impl AssemblyImage,store:&Store,stage:&dm_store::ProducerStage)->std::io::Result<Option<(NamedDirectory,Vec<Key>)>>{
  if !self.reconcile(image){return Ok(None);}
  // Reusing an unchanged pinned component needs no payload builder. Changed
  // captures reserve the bounded map writer/row scratch before cloning rows.
  if let Some(base)=self.base_directory.as_ref().filter(|base|base.lists.is_empty()){return base.map.capture_owned(store,stage).map(Some);}
  if self.account.live_bytes().saturating_add(10*1024*1024)>Self::LIMIT{return Ok(None);}let _scratch=self.account.reserve(10*1024*1024);let mut map=NamedDirectory::default();
  // A canonical roster makes optional bounded coverage history independent.
  let mut classes:Vec<_>=self.rows.keys().copied().collect();classes.sort_unstable();let roster_charge=classes.capacity()*4;
  if self.account.live_bytes().saturating_add(roster_charge)>Self::LIMIT{return Ok(None);}let mut lease=self.account.reserve(roster_charge);let mut bytes=0usize;
  // Source handles remain live throughout this immutable producer borrow.
  // The address index merely avoids repeated encoding; emitted keys always
  // hash the exact complete physical projection, never a runtime pointer.
  let mut sources=BTreeMap::<usize,String>::new();
  for class in classes{let entry=&self.rows[&class];let Authority::Journal{lists,..}=&entry.authority else{continue};let Some(names)=&entry.names else{continue};let list_key=lists[0].to_string();if map.lists.get(&list_key)?.is_some(){continue;}
   let source=names.names.source_allocation();let mut fresh=None;let payload=if let Some(key)=sources.get(&source){key.clone()}else{let Some(row)=names.names.directory_row(0xffff)else{continue};let mut encoded=dm_store::BoundedBytes::new(240*1024);if serde_json::to_writer(&mut encoded,&row).is_err(){continue;}let key=format!("{:x}",Sha256::digest(encoded.as_slice()));fresh=Some(row);key};
   let fresh_charge=fresh.as_ref().map_or(0,|row|dm_store::AddressedValue::retained_bytes(row)+payload.len()+512);let charge=fresh_charge+list_key.len()+payload.len()+384;
   if bytes.saturating_add(charge)>7*1024*1024||self.account.live_bytes().saturating_add(charge)>Self::LIMIT{continue;}
   if let Some(row)=fresh{if map.payloads.get(&payload)?.is_none(){map.payloads.insert(payload.clone(),row)?;}if sources.len()<4096{sources.insert(source,payload.clone());}}
   map.lists.insert(list_key,payload)?;bytes+=charge;lease.resize(roster_charge+bytes);
  }
  if map.lists.is_empty(){return Ok(None);}map.capture_owned(store,stage).map(Some)
 }
 pub(crate) fn captured_names(&mut self,image:&impl AssemblyImage,class:u32,start:dm_output::wire_image::PhysicalRangeCursor)->Result<Option<projection::NamedFieldRecipe>,String>{
  if !self.reconcile(image){return Ok(None);}let Some(entry)=self.rows.get(&class)else{return Ok(None)};let Authority::Journal{lists,..}=&entry.authority else{return Ok(None)};
  Ok(entry.names.as_ref().and_then(|names|names.names.owned_recipe(lists[0],start)))
 }
 /// Called only after the existing exact range producer and class replacement
 /// have committed. Optional metadata cannot turn pressure into absence.
 pub(crate) fn accepted_names(&mut self,image:&impl AssemblyImage,class:u32,receipt:Arc<ClassBindingReceipt>,names:Arc<projection::NamedFields>)->Result<(),String>{
  let row=image.class(class as usize).map_err(|e|e.to_string())?;self.retain(image,class,row,receipt,Vec::new(),Some(names))
 }
 pub fn get(&mut self,image:&impl AssemblyImage,class:u32)->Result<Option<Arc<ClassBindingReceipt>>,String>{
  let journal=self.reconcile(image);let Some(entry)=self.rows.get(&class)else{return Ok(None)};
  let valid=match &entry.authority{
   Authority::Journal{..}=>journal,
   Authority::Exact(exact)=>{if exact.row_license.is_none(){let Some(row)=&exact.legacy_row else{return Ok(None)};if image.class(class as usize).map_err(|e|e.to_string())?!=**row{return Ok(None);}}Self::valid(image,exact)?}
  };
  let result=valid.then(||Arc::clone(&entry.receipt));if result.is_some(){self.hits+=1;}Ok(result)
 }
 pub fn charge_retained(&self,ledger:&mut dm_output::retained_memory::RetainedMemoryLedger){self.account.charge(ledger);ledger.add_owned(self.projections.bytes()+self.rows.capacity()*(std::mem::size_of::<(u32,Entry)>()+16));}
 pub fn stats(&self)->(usize,usize){(self.hits,self.derived)}
}

/// The one binding-producer dependency receipt. Components are results of the
/// authoritative declaration/header inputs, not an additional replay oracle.
#[derive(Clone,Copy,Eq,PartialEq,Ord,PartialOrd,Serialize,Deserialize)]
pub(super) enum OwnerInputFact {Owner,Physical,Parent,Fields,Types,Native(u8),Authored}
#[derive(Default)]
pub(super) struct OwnerInputReads {facts:BTreeMap<OwnerInputFact,Vec<u8>>}
impl OwnerInputReads {
 pub fn record(&mut self,key:OwnerInputFact,value:Vec<u8>){crate::observed_dependencies::record(&mut self.facts,key,value);}
 pub fn identity(&self)->Result<String,String>{crate::content_hash::compact(b"owner-binding-observed-input-v6",&self.facts).map(crate::content_hash::text).ok_or_else(||"owner binding dependency receipt encoding failed".into())}
}
