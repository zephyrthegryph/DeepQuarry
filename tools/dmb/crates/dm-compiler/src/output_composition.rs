//! Physical composition adapter. The graph and StringPlan range proof remain
//! semantic authority. Capturable contiguous regions have persistent ordered
//! directories; unsupported helper gaps continue through ordinary composition.
use dm_output::{composition_directory::{CompositionDirectory,CompositionRoot},object_directory::{AllocationCounts,AllocationMask,LinkedObject,ObjectPages,ObjectRange,ObjectWitness,OrderedDirectory},wire_image::{PhysicalRangeCursor,PreparedPhysicalRange,WireImageBuilder}};
use serde::{Deserialize,Serialize};
use std::{collections::{HashMap,HashSet},sync::Arc};
const RETAINED_LIMIT:usize=64*1024*1024;
const BLOCK_LIMIT:usize=4096;
const CHECKPOINT_LIMIT:usize=1024*1024;
struct Region {start:usize,end:usize,root:CompositionRoot}
#[derive(Serialize,Deserialize)]
struct RegionLocator {start:usize,end:usize,identity:dm_store::Digest256}
#[derive(Serialize,Deserialize)]
struct ForestCheckpoint {version:u8,#[serde(deserialize_with="decode_regions")] regions:Vec<RegionLocator>}
fn decode_regions<'de,D:serde::Deserializer<'de>>(d:D)->Result<Vec<RegionLocator>,D::Error>{
 struct Regions;impl<'de> serde::de::Visitor<'de> for Regions{type Value=Vec<RegionLocator>;
  fn expecting(&self,f:&mut std::fmt::Formatter)->std::fmt::Result{write!(f,"bounded ordered composition regions")}
  fn visit_seq<A:serde::de::SeqAccess<'de>>(self,mut seq:A)->Result<Self::Value,A::Error>{let mut rows=Vec::with_capacity(seq.size_hint().unwrap_or(0).min(BLOCK_LIMIT));while let Some(row)=seq.next_element()?{if rows.len()==BLOCK_LIMIT{return Err(serde::de::Error::custom("composition region count exceeds bound"));}rows.push(row);}Ok(rows)}
 }d.deserialize_seq(Regions)
}
#[derive(Default)]
pub(super) struct OutputComposition {
 directory:Option<CompositionDirectory>,regions:Vec<Region>,checkpoint:Option<(dm_store::Store,dm_store::Key)>,
 previous:Vec<LinkedObject>,current:Vec<LinkedObject>,
 live_proofs:HashSet<String>,
 prepared:HashMap<String,(Arc<PreparedPhysicalRange>,Arc<super::procedure_fragments::ProcedureRange>)>,retained:usize,
 pub reused:usize,pub admitted:usize,pub rejected:usize,
}
pub(super) fn counts(cursor:PhysicalRangeCursor)->Option<AllocationCounts>{Some(AllocationCounts{strings:cursor.strings.try_into().ok()?,variables:cursor.variables.try_into().ok()?,lists:cursor.lists.try_into().ok()?,procedures:cursor.procs.try_into().ok()?,references:cursor.references.try_into().ok()?,instances:cursor.instances.try_into().ok()?})}
impl OutputComposition {
 pub fn bind(&mut self,store:Option<(dm_store::Store,String)>){
  *self=Self::default();let Some((store,name))=store else{return;};let key=dm_store::Key::new("ordered-output-checkpoints-v2",name);let directory=CompositionDirectory::new(store.clone());
  let restored=(||->Option<(Vec<Region>,Vec<LinkedObject>)>{
   let bytes=store.read_many_bounded(&[key.clone()],CHECKPOINT_LIMIT,CHECKPOINT_LIMIT,None).ok()?.values.into_iter().next().flatten()?;
   let forest:ForestCheckpoint=rmp_serde::from_slice(&bytes).ok()?;if forest.version!=1{return None;}
   let mut regions=Vec::new();let mut previous=Vec::new();
   for locator in forest.regions{if locator.start!=previous.len()||locator.end<=locator.start||locator.end>BLOCK_LIMIT{return None;}
    let root=directory.restore(locator.identity).ok()?;if root.len()!=locator.end-locator.start{return None;}
    directory.visit_range(&root,0..root.len(),|_,objects|{previous.extend_from_slice(objects);Ok(())}).ok()?;
    regions.push(Region{start:locator.start,end:locator.end,root});
   }Some((regions,previous))
  })();
  if let Some((regions,previous))=restored{self.live_proofs=previous.iter().filter(|object|object.valid_ranges()).map(|object|object.pages.physical_manifest.clone()).collect();self.regions=regions;self.previous=previous;}
  self.directory=Some(directory);self.checkpoint=Some((store,key));
 }
 pub fn begin(&mut self){self.current.clear();self.reused=0;self.admitted=0;self.rejected=0;}
 pub fn resident_bytes(&self)->usize{self.retained+self.live_proofs.capacity()*(std::mem::size_of::<String>()+1)+self.live_proofs.iter().map(String::capacity).sum::<usize>()+self.directory.as_ref().map_or(0,CompositionDirectory::resident_bytes)+self.regions.capacity()*std::mem::size_of::<Region>()+self.previous.iter().chain(&self.current).map(|object|object.key.capacity()+object.witness.semantic_identity.capacity()+object.witness.recipe_identity.capacity()+object.witness.read_identities.iter().map(String::capacity).sum::<usize>()+object.pages.physical_manifest.capacity()+256).sum::<usize>()}
 pub fn prepared(&self,proof:&str)->Option<Arc<PreparedPhysicalRange>>{if !self.live_proofs.contains(proof){return None;}self.prepared.get(proof).map(|(prepared,_)|prepared.clone())}
 pub fn row(&self,proof:&str)->Option<Arc<super::procedure_fragments::ProcedureRange>>{
  // previous is loaded from authenticated directory leaves or checked local
  // publication. The locator is still selected by the current graph proof.
  if !self.live_proofs.contains(proof){return None;}
  self.prepared.get(proof).map(|(_,row)|row.clone())
 }
 pub fn record(&mut self,key:String,semantic:String,proof:String,debug:&str,incoming:[u8;32],context:&str,row:Arc<super::procedure_fragments::ProcedureRange>,image:&mut WireImageBuilder)->Option<()> {
  let range=&row.physical;let start=counts(range.start())?;let end=counts(range.end())?;
  let retained_row=self.prepared.get(&proof).is_some_and(|(_,previous)|Arc::ptr_eq(previous,&row));
  // Only the exact same immutable row can reuse a recipe byte identity. Equal
  // semantic/layout keys alone do not prove equal owner-prefix recipe bytes.
  let recipe=if retained_row{self.previous.iter().find(|object|object.pages.physical_manifest==proof&&object.key==key).map(|object|object.witness.recipe_identity.clone())}else{None}.or_else(||range.relocation_identity().ok())?;
  let object=LinkedObject{key,witness:ObjectWitness{semantic_identity:semantic,recipe_identity:recipe,start:start.clone(),allocation_mask:AllocationMask::ALL,symbol_ids:Vec::new(),string_ids:Vec::new(),debug_ids:Vec::new(),read_identities:vec![crate::incremental::digest(debug.as_bytes()),crate::content_hash::text(incoming),crate::incremental::digest(context.as_bytes())],scalar_reads:vec![range.start().mutations as u64,range.start().header_flags as u64,range.end().mutations as u64,range.end().header_flags as u64],unresolved_debug:Vec::new()},end:end.clone(),pages:ObjectPages{physical_manifest:proof.clone(),typed_manifests:Vec::new(),ranges:vec![ObjectRange{section:0,start:start.procedures,count:end.procedures.checked_sub(start.procedures)?},ObjectRange{section:1,start:start.variables,count:end.variables.checked_sub(start.variables)?},ObjectRange{section:2,start:start.lists,count:end.lists.checked_sub(start.lists)?}]}};
  if !object.valid_ranges()||self.current.len()==BLOCK_LIMIT{self.rejected+=1;return None;}
  self.current.push(object);
  // A structural block that acquired a new graph/layout proof no longer needs
  // the previous generation's preparation. Retire it before bounded admission.
  if let Some(old)=self.previous.iter().find(|object|object.key==self.current.last().unwrap().key&&object.pages.physical_manifest!=proof){if let Some((prepared,row))=self.prepared.remove(&old.pages.physical_manifest){self.retained=self.retained.saturating_sub(prepared.resident_bytes()+row.emitted.capacity()*std::mem::size_of::<usize>()+row.proof.capacity());}}
  if !self.prepared.contains_key(&proof){if self.retained<RETAINED_LIMIT{if let Ok(prepared)=image.capture_prepared_range(row.physical.clone()){
   let charge=prepared.resident_bytes()+row.emitted.capacity()*std::mem::size_of::<usize>()+row.proof.capacity();
   if self.retained.saturating_add(charge)<=RETAINED_LIMIT{self.retained+=charge;self.prepared.insert(proof,(Arc::new(prepared),row));self.admitted+=1;}else{self.rejected+=1;}
  }}}else{self.reused+=1;}
  Some(())
 }
 /// Checked dependencies precede every directory/checkpoint publication. Each
 /// region remains strictly contiguous; there is no proof for skipped helpers.
 pub fn publish(&mut self,fragments:&mut super::procedure_fragments::ProcedureFragments)->Result<(),String>{
  fragments.flush_checked().map_err(|error|error.to_string())?;let Some(directory)=self.directory.as_ref()else{return Ok(());};
  let mut regions=Vec::new();let mut start=0;
  while start<self.current.len(){let mut end=start+1;while end<self.current.len()&&self.current[end-1].end==self.current[end].witness.start{end+=1;}
   let old=self.regions.iter().find(|region|region.start==start&&region.end==end);
   let same=old.is_some()&&self.previous.get(start..end).is_some_and(|previous|previous.iter().zip(&self.current[start..end]).all(|(a,b)|a.key==b.key&&a.witness.start==b.witness.start&&a.end==b.end));
   let root=if same{let mut root=old.unwrap().root.clone();for(index,(a,b))in self.previous[start..end].iter().zip(&self.current[start..end]).enumerate(){if a!=b{root=directory.replace(&root,index..index+1,std::slice::from_ref(b)).map_err(|error|error.to_string())?;}}root}
    else{directory.build(&OrderedDirectory{version:1,objects:self.current[start..end].to_vec()}).map_err(|error|error.to_string())?};
   regions.push(Region{start,end,root});start=end;
  }
  let forest=ForestCheckpoint{version:1,regions:regions.iter().map(|region|RegionLocator{start:region.start,end:region.end,identity:region.root.identity()}).collect()};
  let bytes=rmp_serde::to_vec(&forest).map_err(|error|error.to_string())?;if bytes.len()>CHECKPOINT_LIMIT{return Err("ordered composition checkpoint exceeds bound".into());}
  if let Some((store,key))=&self.checkpoint{if !matches!(store.commit(&[],&[dm_store::Change::Put(key.clone(),bytes)],None).map_err(|error|error.to_string())?,dm_store::Commit::Applied){return Err("ordered composition checkpoint conflicted".into());}}
  self.regions=regions;self.previous=std::mem::take(&mut self.current);
  self.live_proofs=self.previous.iter().filter(|object|object.valid_ranges()).map(|object|object.pages.physical_manifest.clone()).collect();
  let live:HashSet<_>=self.previous.iter().map(|object|object.pages.physical_manifest.as_str()).collect();self.prepared.retain(|key,_|live.contains(key.as_str()));
  self.retained=self.prepared.values().map(|(prepared,row)|prepared.resident_bytes()+row.emitted.capacity()*std::mem::size_of::<usize>()+row.proof.capacity()).sum();Ok(())
 }
}
