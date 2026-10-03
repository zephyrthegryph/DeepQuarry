//! Current owner inputs and actual named ancestry reads. Persisted results remain
//! owned by the same Root locators; Salsa supplies changed-result propagation.
use super::*;
use salsa::Setter as _;
#[salsa::input]
struct Owner {
 #[returns(ref)] name:String,
 present:bool,
 #[returns(ref)] globals:CompactMap<String,String>,
 #[returns(ref)] fields:CompactSet<String>,
 parent:Option<Owner>,
 alias:Option<Owner>,
}
#[salsa::db]
trait BindingDb:salsa::Database {fn result_account(&self)->&Arc<dm_output::retained_memory::AllocationAccount>;}
#[salsa::db]
#[derive(Clone,Default)]
struct Database {storage:salsa::Storage<Self>,results:Arc<dm_output::retained_memory::AllocationAccount>}
#[salsa::db] impl salsa::Database for Database {}
#[salsa::db] impl BindingDb for Database {fn result_account(&self)->&Arc<dm_output::retained_memory::AllocationAccount>{&self.results}}
// The name is part of the query key, including absent names. Adding a name to
// the current map invalidates the named query; unchanged answers stop propagation.
#[salsa::tracked]
fn named_global(db:&dyn BindingDb,owner:Owner,name:String)->(bool,Vec<String>) {
 lookup(db,owner,&name)
}
fn lookup(db:&dyn BindingDb,owner:Owner,name:&str)->(bool,Vec<String>) {
 let mut current=Some(owner);let mut reads=Vec::new();
 for _ in 0..64 {let Some(node)=current else{break};
  // Record absent owner slots too: later introduction changes this exact input.
  if !node.present(db){break;}
  reads.push(node.name(db).clone());
  if node.globals(db).contains_key(name){return (true,reads);}
  current=*node.parent(db);
 }
 (false,reads)
}
struct LeasedContribution {row:oracle::Contribution,_lease:dm_output::retained_memory::AllocationReservation}
impl PartialEq for LeasedContribution {fn eq(&self,other:&Self)->bool{self.row==other.row}}
impl Eq for LeasedContribution {}
#[salsa::tracked]
fn contribution(db:&dyn BindingDb,owner:Owner,named:bool)->Arc<LeasedContribution> {
 let mut reads=BTreeSet::from([owner.name(db).clone()]);
 let mut row=oracle::Contribution {globals:owner.globals(db).iter().map(|(a,b)|(a.clone(),b.clone())).collect(),blocked:Vec::new(),reads:Vec::new()};
 let start=owner.alias(db).unwrap_or(owner);
 for name in owner.fields(db) {
  let(found,visited)=if named {named_global(db,start,name.clone()).clone()}else{lookup(db,start,name)};
  reads.extend(visited);if !found{row.blocked.push(name.clone());}
 }
 row.reads=reads.into_iter().collect();
 let bytes=256+row.globals.iter().map(|(a,b)|a.capacity()+b.capacity()+64).sum::<usize>()+row.blocked.iter().chain(row.reads.iter()).map(|s|s.capacity()+32).sum::<usize>();
 let lease=db.result_account().reserve(bytes);Arc::new(LeasedContribution{row,_lease:lease})
}
#[salsa::tracked]
fn identity(db:&dyn BindingDb,owner:Owner,named:bool)->Option<[u8;32]> {
 // Read paths are part of the durable ownership receipt. No broad ancestor hash.
 crate::content_hash::compact(b"owner-global-tracked-result-v1",&contribution(db,owner,named).row)
}
#[derive(Default)]
pub(super) struct Queries {db:Database,owners:BTreeMap<String,Owner>,bytes:usize,named:bool}
impl Queries {
 pub fn bytes(&self)->usize{self.bytes+self.db.results.live_bytes()}
 pub fn update(&mut self,headers:&BTreeMap<String,summary::SummaryHandle>,shared:&SharedLowerBindings)->Result<(),String>{
  let mut names:BTreeSet<String>=headers.keys().cloned().collect();
  for row in headers.values(){if let Some(parent)=&row.parent{names.insert(parent.clone());}}
  for(owner,target)in &shared.modified_instances{if headers.contains_key(owner){names.insert(target.clone());}}
  let payload=headers.iter().map(|(name,row)|name.len()+256+row.globals.iter().map(|(a,b)|a.len()+b.len()+96).sum::<usize>()+row.fields.iter().map(|a|a.len()+64).sum::<usize>()).sum::<usize>();
  if names.len()>100256||payload>64*1024*1024{return Err("owner tracked input arena bound".into());}
  // Salsa arenas retain old versions. Bound cumulative replacements as well as
  // current payload, resetting only the optional query arena, never disk truth.
  if self.owners.len().saturating_add(names.iter().filter(|n|!self.owners.contains_key(*n)).count())>100256||self.bytes.saturating_add(payload)>96*1024*1024{*self=Self::default();}
  self.named=headers.values().map(|row|row.fields.len()).sum::<usize>()<=1024;
  for name in &names{if !self.owners.contains_key(name){let slot=Owner::new(&self.db,name.clone(),false,CompactMap::default(),CompactSet::default(),None,None);self.owners.insert(name.clone(),slot);self.bytes+=name.len()+256;}}
  for(name,slot)in &self.owners {
   let header=headers.get(name);
   let present=header.is_some();if *slot.present(&self.db)!=present{slot.set_present(&mut self.db).to(present);}
   let globals=header.map(|r|r.globals.clone()).unwrap_or_default();
   if slot.globals(&self.db)!=&globals{self.bytes+=globals.iter().map(|(a,b)|a.len()+b.len()+96).sum::<usize>();slot.set_globals(&mut self.db).to(globals);}
   let fields=header.map(|r|r.fields.clone()).unwrap_or_default();
   if slot.fields(&self.db)!=&fields{self.bytes+=fields.iter().map(|a|a.len()+64).sum::<usize>();slot.set_fields(&mut self.db).to(fields);}
   let parent=header.and_then(|r|r.parent.as_ref()).and_then(|p|self.owners.get(p)).copied();
   if *slot.parent(&self.db)!=parent{slot.set_parent(&mut self.db).to(parent);self.bytes+=64;}
   let alias=shared.modified_instances.get(name).and_then(|p|self.owners.get(p)).copied();
   if *slot.alias(&self.db)!=alias{slot.set_alias(&mut self.db).to(alias);self.bytes+=64;}
  }
  // Conservative full live result charge; CompactMap/Set backing is accounted
  // here independently of Summary leases and cannot outlive this arena uncharged.
  let named_bytes=if self.named {1024usize.saturating_mul(64).saturating_mul(names.iter().map(String::len).max().unwrap_or(0)+64)}else{0};
  self.bytes=self.bytes.max(payload.saturating_mul(2).saturating_add(named_bytes));Ok(())
 }
 pub fn identity(&self,owner:&str)->Result<[u8;32],String>{if self.db.results.live_bytes()>32*1024*1024{return Err("owner contribution arena admission bound".into());}let slot=self.owners.get(owner).copied().ok_or("missing current tracked owner")?;identity(&self.db,slot,self.named).ok_or_else(||"owner contribution identity encoding failed".into())}
 pub fn row(&self,owner:&str)->Result<oracle::Contribution,String>{if self.db.results.live_bytes()>32*1024*1024{return Err("owner contribution arena admission bound".into());}let slot=self.owners.get(owner).copied().ok_or("missing current tracked owner")?;Ok(contribution(&self.db,slot,self.named).row.clone())}
}
