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
pub(super) struct ProducerInput {pub owner:Arc<str>,pub parent:Arc<[u8]>,pub receipt:Arc<ClassBindingReceipt>}
struct Entry {row_license:Option<dm_output::typed_table::RowLicense>,parent_license:Option<dm_output::typed_table::RowLicense>,input:Option<Arc<ProducerInput>>,parent_index:usize,legacy_row:Option<Box<byond_dmb::dmb::Class>>,receipt:Arc<ClassBindingReceipt>,guards:Vec<projection::DependencyGuard>,prefix:Option<dm_output::assembly::BindingPrefixLicense>,lists:Vec<ListGuard>,_reservation:dm_output::retained_memory::AllocationReservation}
#[derive(Default)]
pub(crate) struct BindingReceiptFrontier {
 rows:HashMap<u32,Entry>,projections:projection::Cache,
 account:Arc<dm_output::retained_memory::AllocationAccount>,hits:usize,derived:usize,
}
impl BindingReceiptFrontier {
 const LIMIT:usize=24*1024*1024;
 /// Minted by the actual declaration producer after this owner's last write.
 /// This frontier is generation-local, never restored from an old image.
 pub fn capture(&mut self,image:&impl AssemblyImage,class:u32)->Result<Option<Arc<ClassBindingReceipt>>,String>{
  let row=image.class(class as usize).map_err(|e|e.to_string())?;
  let mut projections=projection::Build::new(&mut self.projections);
  let fields=projections.get(image,row.defining_variable_list_id(),false)?;
  let native=[projections.get(image,row.lists_and_procs[0],true)?,projections.get(image,row.lists_and_procs[1],true)?];
  let receipt=Arc::new(ClassBindingReceipt{fields:fields.digest,native:[native[0].digest,native[1].digest]});drop(projections);
  let mut guards=Vec::new();let mut supported=true;
  if image.binding_prefix_license().is_none(){for (id,is_native,projection) in [(row.defining_variable_list_id(),false,fields),(row.lists_and_procs[0],true,Arc::clone(&native[0])),(row.lists_and_procs[1],true,Arc::clone(&native[1]))]{
   if id==0xffff{continue;}
   if let Some(guard)=projection::DependencyGuard::capture(image,id,is_native,projection)?{guards.push(guard);}else{supported=false;}
  }
  }
  self.derived+=1;
  if supported{self.retain(image,class,row,Arc::clone(&receipt),guards)?;}else{self.rows.remove(&class);}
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
   self.retain(image,class,row,receipt,Vec::new())?;return Ok(());
  }
  let current=self.capture(image,class)?;
  if current.as_ref().is_none_or(|current|current.fields!=receipt.fields||current.native!=receipt.native){self.rows.remove(&class);}
  Ok(())
 }
 fn retain(&mut self,image:&impl AssemblyImage,class:u32,row:byond_dmb::dmb::Class,receipt:Arc<ClassBindingReceipt>,guards:Vec<projection::DependencyGuard>)->Result<(),String>{
  let prefix=image.binding_prefix_license();let ids=[row.defining_variable_list_id(),row.lists_and_procs[0],row.lists_and_procs[1]];let mut lists=Vec::with_capacity(ids.iter().filter(|id|**id!=0xffff).count());
  if prefix.is_some(){for id in ids{
   if id==0xffff{continue;}
   let witness=if let Some(license)=image.list_row_license(id as usize){ListWitness::Row(license)}else{
    let Some(identity)=image.list_reference_identity(id).map_err(|e|e.to_string())?.and_then(ListIdentity::compact)else{self.rows.remove(&class);return Ok(())};ListWitness::Exact(identity)
   };
   lists.push(ListGuard{id,witness});
  }}
  let row_license=image.class_row_license(class as usize);
  let parent_license=image.class_row_license(row.parent_class_id()as usize);
  let input=if prefix.is_some()&&row_license.is_some(){
   image.string(row.path_string_id()).and_then(|bytes|std::str::from_utf8(bytes).ok()).map(|owner|{
    let parent=image.class(row.parent_class_id()as usize).ok().and_then(|parent|image.string(parent.path_string_id())).unwrap_or(&[]);
    Arc::new(ProducerInput{owner:Arc::from(owner),parent:Arc::from(parent),receipt:Arc::clone(&receipt)})
   })
  }else{None};
  let parent_index=row.parent_class_id()as usize;let legacy_row=row_license.is_none().then(||Box::new(row));
  self.rows.remove(&class);let charge=std::mem::size_of::<Entry>()+std::mem::size_of::<ClassBindingReceipt>()+64+legacy_row.as_ref().map_or(0,|_|std::mem::size_of::<byond_dmb::dmb::Class>()+32)+guards.capacity()*std::mem::size_of::<projection::DependencyGuard>()+guards.iter().map(|guard|guard.charge()).sum::<usize>()+lists.capacity()*std::mem::size_of::<ListGuard>()+input.as_ref().map_or(0,|input|input.owner.len()+input.parent.len()+std::mem::size_of::<ProducerInput>()+128);
  if self.rows.len()>=100000||self.account.live_bytes().saturating_add(charge)>Self::LIMIT{return Ok(());}
  self.rows.insert(class,Entry{row_license,parent_license,input,parent_index,legacy_row,receipt,guards,prefix,lists,_reservation:self.account.reserve(charge)});Ok(())
 }

 fn valid(image:&impl AssemblyImage,entry:&Entry)->Result<bool,String>{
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
  let Some(entry)=self.rows.get(&class)else{return Ok(None)};
  if entry.row_license.is_none()||!Self::valid(image,entry)?{return Ok(None);}
  let parent_valid=if let Some(license)=&entry.parent_license{image.accepts_class_row(license)}else{entry.parent_index>=image.class_count()};
  if !parent_valid{return Ok(None);}
  let result=entry.input.clone();if result.is_some(){self.hits+=1;}Ok(result)
 }
 pub fn get(&mut self,image:&impl AssemblyImage,class:u32)->Result<Option<Arc<ClassBindingReceipt>>,String>{
  let Some(entry)=self.rows.get(&class)else{return Ok(None)};
  if entry.row_license.is_none(){let Some(row)=&entry.legacy_row else{return Ok(None)};if image.class(class as usize).map_err(|e|e.to_string())?!=**row{return Ok(None);}}
  let result=Self::valid(image,entry)?.then(||Arc::clone(&entry.receipt));
  if result.is_some(){self.hits+=1;}Ok(result)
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
