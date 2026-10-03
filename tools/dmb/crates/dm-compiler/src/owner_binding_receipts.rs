//! Current declaration-producer receipts; historical row IDs never license reuse.
use super::*;
#[derive(Clone,Serialize,Deserialize)]
pub(crate) struct ClassBindingReceipt {pub fields:[u8;32],pub native:[[u8;32];2]}
struct ListGuard{id:u32,identity:byond_dmb::dmb::ListReferenceIdentity}
struct Entry {row:byond_dmb::dmb::Class,receipt:Arc<ClassBindingReceipt>,guards:Vec<projection::DependencyGuard>,prefix:Option<dm_output::assembly::BindingPrefixLicense>,lists:Vec<ListGuard>,_reservation:dm_output::retained_memory::AllocationReservation}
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
  let prefix=image.binding_prefix_license();let mut lists=Vec::new();
  if prefix.is_some(){for id in [row.defining_variable_list_id(),row.lists_and_procs[0],row.lists_and_procs[1]]{
   if id==0xffff{continue;}
   let Some(identity)=image.list_reference_identity(id).map_err(|e|e.to_string())?else{self.rows.remove(&class);return Ok(())};
   lists.push(ListGuard{id,identity});
  }}
  self.rows.remove(&class);let charge=std::mem::size_of::<Entry>()+std::mem::size_of::<ClassBindingReceipt>()+192+guards.capacity()*std::mem::size_of::<projection::DependencyGuard>()+guards.iter().map(|guard|guard.charge()).sum::<usize>()+lists.capacity()*std::mem::size_of::<ListGuard>()+lists.iter().map(|guard|guard.identity.digest.capacity()).sum::<usize>();
  if self.rows.len()>=100000||self.account.live_bytes().saturating_add(charge)>Self::LIMIT{return Ok(());}
  self.rows.insert(class,Entry{row,receipt,guards,prefix,lists,_reservation:self.account.reserve(charge)});Ok(())
 }

 pub fn get(&mut self,image:&impl AssemblyImage,class:u32)->Result<Option<Arc<ClassBindingReceipt>>,String>{
  let row=image.class(class as usize).map_err(|e|e.to_string())?;
  // Row equality is an additional current-stage guard, not the authority: only
  // capture/accepted can insert, and no frontier survives a stage boundary.
  let result=if let Some(entry)=self.rows.get(&class).filter(|entry|entry.row==row){
   let mut valid=true;
   if let Some(prefix)=&entry.prefix{
    valid=image.accepts_binding_prefix(prefix);
    if valid{for guard in &entry.lists{if image.list_reference_identity(guard.id).map_err(|e|e.to_string())?.as_ref()!=Some(&guard.identity){valid=false;break;}}}
   }else{for guard in &entry.guards{if !guard.valid(image)?{valid=false;break;}}}
   valid.then(||Arc::clone(&entry.receipt))
  }else{None};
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
