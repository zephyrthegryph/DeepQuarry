//! Sparse typed relocation for immutable physical allocation ranges.
//! Compiler adapters supply authoritative sites; no word-pattern scanning occurs.
use byond_dmb::dmb::WireListSource;
use crate::{object_directory::{AllocationCounts,OwnedReference},typed_table::TypedTable,
 wire_image::{PhysicalRange,PhysicalRangeCursor,WireImageBuilder,SnapshotList,OwnerTarget,CodePublicationBarrier,VirtualRangeView},
 wire_relocation::{RelocationPlan,RelocationSite}};
use byond_dmb::dmb::{Proc,Variable,DmString};
use serde::{Serialize,Deserialize};use sha2::{Digest,Sha256};
use std::{io,collections::{HashMap,HashSet}};
fn invalid(message:&'static str)->io::Error {io::Error::new(io::ErrorKind::InvalidData,message)}
const MAX_SITES:usize=262144;
#[derive(Clone,Copy,Debug,Eq,PartialEq,Hash,Serialize,Deserialize)]
pub enum TableKind {String,Variable,List,Procedure,ProcedureReference,Instance,Class,Resource}
#[derive(Clone,Debug,Eq,PartialEq,Serialize,Deserialize)]
pub enum RangeOperand {Owned(OwnedReference),External{table:TableKind,key:String},String{key:String},Debug{key:String},Absent}
#[derive(Clone,Copy,Debug,Eq,PartialEq,Hash,Serialize,Deserialize)]
pub enum ProcReferenceSite {String(u8),List(u8)}
#[derive(Clone,Copy,Debug,Eq,PartialEq,Hash,Serialize,Deserialize)]
pub enum VariableReferenceSite {Name,Value{tag:u8}}
#[derive(Clone,Copy,Debug,Eq,PartialEq,Hash,Serialize,Deserialize)]
pub enum InstanceReferenceSite {Class,Initializer}
#[derive(Clone,Copy,Debug,Eq,PartialEq,Hash,Serialize,Deserialize)]
pub enum AttachmentReferenceSite {Class,Before,After,Procedure,Variable}
#[derive(Clone,Copy,Debug,Eq,PartialEq,Hash,Serialize,Deserialize)]
pub enum ListSiteEncoding {Direct,Tagged{tag:u8}}
#[derive(Clone,Copy,Debug,Eq,PartialEq,Hash,Serialize,Deserialize)]
pub enum RangeTarget {
 Proc{ordinal:u32,field:ProcReferenceSite},Variable{ordinal:u32,field:VariableReferenceSite},
 List{ordinal:u32,offset:u32,encoding:ListSiteEncoding},Reference{ordinal:u32},
 Instance{ordinal:u32,field:InstanceReferenceSite},Attachment{ordinal:u32,field:AttachmentReferenceSite},
 PatchList{ordinal:u32},PatchWord{ordinal:u32,word:u32},
 AttachmentValue{ordinal:u32,tag:u8},PatchValue{ordinal:u32,word:u32,tag:u8},
}
#[derive(Clone,Debug,Eq,PartialEq,Serialize,Deserialize)]
pub struct RangeSite {pub target:RangeTarget,pub expected:u32,pub operand:RangeOperand}
#[derive(Clone,Serialize,Deserialize)]
pub struct OwnerPrefixRecipe {pub patch:u32,#[serde(deserialize_with="deserialize_membership_ids")] pub expected:Vec<u32>,#[serde(deserialize_with="deserialize_membership_operands")] pub members:Vec<RangeOperand>}
#[derive(Clone,Serialize,Deserialize)]
pub struct RangeRelocationRecipe {pub version:u32,pub payload_digest:String,#[serde(deserialize_with="deserialize_sites")] pub sites:Vec<RangeSite>,#[serde(default,deserialize_with="deserialize_prefixes")] pub owner_prefixes:Vec<OwnerPrefixRecipe>}
struct HashSink(Sha256);impl io::Write for HashSink {fn write(&mut self,bytes:&[u8])->io::Result<usize>{self.0.update(bytes);Ok(bytes.len())}fn flush(&mut self)->io::Result<()>{Ok(())}}
impl PhysicalRange {
 pub fn relocation_identity(&self)->io::Result<String>{let mut sink=HashSink(Sha256::new());sink.0.update(b"physical-relocation-content-v2");self.serialize_relocation_content(&mut rmp_serde::Serializer::new(&mut sink)).map_err(io::Error::other)?;Ok(format!("{:x}",sink.0.finalize()))}
}
/// Opaque fully preflighted projection; allocation and publication still use the
/// existing append path and the source store's durability barrier.
pub struct ProjectedPhysicalRange {range:PhysicalRange}
impl ProjectedPhysicalRange {pub fn range(&self)->&PhysicalRange {&self.range}pub fn into_range(self)->PhysicalRange {self.range}}
fn tables(builder:&WireImageBuilder,range:&PhysicalRange)->io::Result<(TypedTable<Proc>,TypedTable<Variable>)>{
 let ps=builder.procs.backing_store().ok_or_else(||invalid("range proc backing missing"))?;
 let vs=builder.variables.backing_store().ok_or_else(||invalid("range variable backing missing"))?;
 let mut procs=TypedTable::default().with_backing(Some(ps.clone()));procs.append_page_slices(ps,range.procs.clone())?;
 let mut vars=TypedTable::default().with_backing(Some(vs.clone()));vars.append_page_slices(vs,range.variables.clone())?;
 if Some(procs.len())!=range.end.procs.checked_sub(range.start.procs)||Some(vars.len())!=range.end.variables.checked_sub(range.start.variables){return Err(invalid("range typed count mismatch"));}Ok((procs,vars))
}
fn proc_operand(row:&Proc,field:ProcReferenceSite)->io::Result<u32>{match field{ProcReferenceSite::String(slot)=>row.strings.get(slot as usize),ProcReferenceSite::List(slot)=>row.code_locals_args.get(slot as usize)}.copied().ok_or_else(||invalid("invalid proc reference site"))}
fn replace_proc_operand(row:&mut Proc,field:ProcReferenceSite,id:u32)->io::Result<()>{let slot=match field{ProcReferenceSite::String(slot)=>row.strings.get_mut(slot as usize),ProcReferenceSite::List(slot)=>row.code_locals_args.get_mut(slot as usize)}.ok_or_else(||invalid("invalid proc reference site"))?;*slot=id;Ok(())}
fn variable_operand(row:&Variable,field:VariableReferenceSite)->io::Result<u32>{match field{VariableReferenceSite::Name=>Ok(row.name),VariableReferenceSite::Value{tag} if row.kind==tag=>Ok(row.value),_=>Err(invalid("variable kind witness mismatch"))}}
fn replace_variable_operand(row:&mut Variable,field:VariableReferenceSite,id:u32)->io::Result<()>{match field{VariableReferenceSite::Name=>row.name=id,VariableReferenceSite::Value{tag} if row.kind==tag=>row.value=id,_=>return Err(invalid("variable kind witness mismatch"))}Ok(())}
fn rebase_end(old_start:usize,old_end:usize,new_start:usize)->io::Result<usize>{new_start.checked_add(old_end.checked_sub(old_start).ok_or_else(||invalid("range cursor reversed"))?).ok_or_else(||invalid("range cursor overflow"))}
impl RangeRelocationRecipe {
 pub fn new(source:&PhysicalRange,sites:Vec<RangeSite>)->io::Result<Self>{if sites.len()>MAX_SITES{return Err(invalid("range relocation site bound exceeded"));}let mut seen=HashSet::new();if sites.iter().any(|site|!seen.insert(&site.target)){return Err(invalid("duplicate range relocation target"));}Ok(Self {version:1,payload_digest:source.relocation_identity()?,sites,owner_prefixes:Vec::new()})}
 pub fn with_owner_prefixes(mut self,prefixes:Vec<OwnerPrefixRecipe>)->io::Result<Self>{
  if prefixes.len()>4096{return Err(invalid("owner prefix recipe count exceeds bound"));}let mut seen=HashSet::new();let mut words=0usize;
  for prefix in &prefixes {if !seen.insert(prefix.patch)||prefix.expected.len()!=prefix.members.len()||prefix.expected.len()>u16::MAX as usize{return Err(invalid("invalid owner prefix recipe shape"));}words=words.checked_add(prefix.expected.len()).ok_or_else(||invalid("owner prefix recipe size overflow"))?;if words>MAX_SITES{return Err(invalid("owner prefix recipe payload exceeds bound"));}}
  self.owner_prefixes=prefixes;Ok(self)
 }
 /// Resolves strings in a compiler-side membership overlay before calling this
 /// method. `strings` contains only actual new strings in canonical intern order.
 /// The resolver must also authorize every external semantic/debug dependency.
 pub fn project<F>(&self,source:&PhysicalRange,builder:&mut WireImageBuilder,strings:Vec<DmString>,mut resolve:F)->io::Result<ProjectedPhysicalRange>
 where F:FnMut(&RangeOperand)->io::Result<u32> {
  self.project_impl(source,builder,strings,resolve,false,None,None).map(|(range,_)|range)
 }
 /// Resolve and prepare once; the caller consumes the opaque token immediately
 /// after its remaining current semantic/string/class gates succeed.
 pub fn project_prepared<F>(&self,source:&PhysicalRange,builder:&mut WireImageBuilder,strings:Vec<DmString>,resolve:F)->io::Result<(ProjectedPhysicalRange,crate::wire_image::PreparedRangeAppend)>
 where F:FnMut(&RangeOperand)->io::Result<u32>{
  let(range,prepared)=self.project_impl(source,builder,strings,resolve,true,None,None)?;Ok((range,prepared.ok_or_else(||invalid("projected append preparation missing"))?))
 }
 /// Project an allocation-only leaf at a licensed virtual cursor. Physical
 /// authority is checked once by the joined range's normal append preparation.
 pub fn project_at<F>(&self,source:&PhysicalRange,builder:&mut WireImageBuilder,entry:PhysicalRangeCursor,strings:Vec<DmString>,resolve:F)->io::Result<ProjectedPhysicalRange>
 where F:FnMut(&RangeOperand)->io::Result<u32>{
  if !source.is_allocation_only()||!self.owner_prefixes.is_empty(){return Err(invalid("virtual projection requires allocation-only effects"));}
  self.project_impl(source,builder,strings,resolve,false,Some(entry),None).map(|(range,_)|range)
 }
 /// Project licensed ordered declaration effects without mutating the live image.
 /// The final joined normal preparation authenticates every protected prefix.
 pub fn project_with_view<F>(&self,source:&PhysicalRange,builder:&mut WireImageBuilder,view:&VirtualRangeView,strings:Vec<DmString>,resolve:F)->io::Result<ProjectedPhysicalRange>
 where F:FnMut(&RangeOperand)->io::Result<u32>{
  if !view.matches(builder)||!source.supports_virtual_declarations()||!self.owner_prefixes.is_empty(){return Err(invalid("virtual declaration proof/family mismatch"));}
  self.project_impl(source,builder,strings,resolve,false,Some(view.cursor()),Some(view)).map(|(range,_)|range)
 }
 fn project_impl<F>(&self,source:&PhysicalRange,builder:&mut WireImageBuilder,strings:Vec<DmString>,mut resolve:F,prepare_once:bool,virtual_cursor:Option<PhysicalRangeCursor>,virtual_view:Option<&VirtualRangeView>)->io::Result<(ProjectedPhysicalRange,Option<crate::wire_image::PreparedRangeAppend>)>
 where F:FnMut(&RangeOperand)->io::Result<u32>{
  let projection_started=std::time::Instant::now();let identity_started=std::time::Instant::now();
  if self.version!=1||self.sites.len()>MAX_SITES||source.relocation_identity()?!=self.payload_digest{return Err(invalid("range recipe source witness mismatch"));}
  let identity_seconds=identity_started.elapsed().as_secs_f64();let sites_started=std::time::Instant::now();
  let cursor=virtual_cursor.unwrap_or_else(||builder.range_cursor());
  if cursor.classes!=builder.range_cursor().classes||(virtual_view.is_none()&&cursor.mutations!=builder.range_cursor().mutations){return Err(invalid("virtual projection class/mutation frontier changed"));}
  // Crossing the reserved physical slots changes inventory shape. Derive that
  // affected object instead of silently shifting dense rows or inventing holes.
  for (a,b,c) in [(source.start.procs,source.end.procs,cursor.procs),(source.start.lists,source.end.lists,cursor.lists)] {if ((a<=0xffff&&b>0xffff)||(c<=0xffff&&rebase_end(a,b,c)?>0xffff))&&a!=c{return Err(invalid("range projection crosses reserved slot policy"));}}
  let (mut procs,mut vars)=tables(builder,source)?;let mut projected=source.clone();for event in &mut projected.attachments{event.before_identity=None;}let mut changed_procs=false;let mut changed_vars=false;
  let base=AllocationCounts {strings:u32::try_from(cursor.strings).map_err(io::Error::other)?,variables:u32::try_from(cursor.variables).map_err(io::Error::other)?,lists:u32::try_from(cursor.lists).map_err(io::Error::other)?,procedures:u32::try_from(cursor.procs).map_err(io::Error::other)?,references:u32::try_from(cursor.references).map_err(io::Error::other)?,instances:u32::try_from(cursor.instances).map_err(io::Error::other)?};
  let mut seen=HashSet::new();let mut list_sites=HashMap::<usize,Vec<RelocationSite>>::new();
  let mut typed_row_writes=0usize;let mut typed_field_writes=0usize;let mut proc_row:Option<(u32,Proc,bool)>=None;let mut variable_row:Option<(u32,Variable,bool)>=None;
  for site in &self.sites {
   if !seen.insert(&site.target){return Err(invalid("duplicate range relocation target"));}
   let current=match &site.operand {RangeOperand::Owned(reference)=>reference.resolve(&base).ok_or_else(||invalid("range owned operand overflow"))?,RangeOperand::Absent=>0xffff,_=>resolve(&site.operand)?};
   let expected=site.expected;
   match site.target {
    RangeTarget::Proc{ordinal,field}=>{
     if proc_row.as_ref().is_some_and(|(previous,_,_)|*previous!=ordinal){if let Some((previous,row,dirty))=proc_row.take(){if dirty{procs.replace(previous as usize,row)?;typed_row_writes+=1;}}}
     if proc_row.is_none(){proc_row=Some((ordinal,procs.get(ordinal as usize)?,false));}
     let (_,row,dirty)=proc_row.as_mut().ok_or_else(||invalid("proc projection buffer missing"))?;
     if proc_operand(row,field)?!=expected{return Err(invalid("proc operand witness mismatch"));}
     if current!=expected{replace_proc_operand(row,field,current)?;*dirty=true;changed_procs=true;typed_field_writes+=1;}
    },
    RangeTarget::Variable{ordinal,field}=>{
     if variable_row.as_ref().is_some_and(|(previous,_,_)|*previous!=ordinal){if let Some((previous,row,dirty))=variable_row.take(){if dirty{vars.replace(previous as usize,row)?;typed_row_writes+=1;}}}
     if variable_row.is_none(){variable_row=Some((ordinal,vars.get(ordinal as usize)?,false));}
     let (_,row,dirty)=variable_row.as_mut().ok_or_else(||invalid("variable projection buffer missing"))?;
     if variable_operand(row,field)?!=expected{return Err(invalid("variable kind witness mismatch"));}
     if current!=expected{replace_variable_operand(row,field,current)?;*dirty=true;changed_vars=true;typed_field_writes+=1;}
    },
    RangeTarget::List{ordinal,offset,encoding}=>{if ordinal as usize>=source.lists.len(){return Err(invalid("range list ordinal invalid"));}list_sites.entry(ordinal as usize).or_default().push(match encoding{ListSiteEncoding::Direct=>RelocationSite::Direct{offset,expected,current},ListSiteEncoding::Tagged{tag}=>RelocationSite::Tagged{offset,tag,expected,current}});},
    RangeTarget::Reference{ordinal}=>{let id=projected.references.get_mut(ordinal as usize).ok_or_else(||invalid("range reference ordinal invalid"))?;if *id!=expected{return Err(invalid("reference witness mismatch"));}*id=current;},
    RangeTarget::Instance{ordinal,field}=>{let row=projected.instances.get_mut(ordinal as usize).ok_or_else(||invalid("range instance ordinal invalid"))?;let id=match field {InstanceReferenceSite::Class=>&mut row.class,InstanceReferenceSite::Initializer=>&mut row.initializer};if *id!=expected{return Err(invalid("instance witness mismatch"));}*id=current;},
    RangeTarget::AttachmentValue{ordinal,tag}=>{let event=projected.attachments.get_mut(ordinal as usize).ok_or_else(||invalid("tagged attachment ordinal"))?;let words=event.tagged_value.as_mut().ok_or_else(||invalid("tagged attachment missing"))?;replace_tagged(words,0,tag,expected,current)?;},
    RangeTarget::PatchValue{ordinal,word,tag}=>{let patch=projected.patches.get_mut(ordinal as usize).ok_or_else(||invalid("tagged patch ordinal"))?;replace_tagged(&mut patch.words,word as usize,tag,expected,current)?;},
    RangeTarget::Attachment{ordinal,field}=>{let event=projected.attachments.get_mut(ordinal as usize).ok_or_else(||invalid("range attachment ordinal invalid"))?;if matches!(field,AttachmentReferenceSite::Variable)!=(event.variable_flags.is_some()||event.tagged_value.is_some())&&matches!(field,AttachmentReferenceSite::Procedure|AttachmentReferenceSite::Variable){return Err(invalid("attachment typed operand mismatch"));}let id=match field {AttachmentReferenceSite::Before=>&mut event.before,AttachmentReferenceSite::After=>&mut event.after,AttachmentReferenceSite::Procedure|AttachmentReferenceSite::Variable=>&mut event.proc_index,AttachmentReferenceSite::Class=>match &mut event.target {OwnerTarget::Class{class,..}=>class,_=>return Err(invalid("world has no class attachment site"))}};if *id!=expected{return Err(invalid("attachment witness mismatch"));}*id=current;},
    RangeTarget::PatchList{ordinal}=>{let patch=projected.patches.get_mut(ordinal as usize).ok_or_else(||invalid("range patch ordinal invalid"))?;if patch.id!=expected{return Err(invalid("patch list witness mismatch"));}patch.id=current;},
    RangeTarget::PatchWord{ordinal,word}=>{let id=projected.patches.get_mut(ordinal as usize).and_then(|patch|patch.words.get_mut(word as usize)).ok_or_else(||invalid("range patch operand invalid"))?;if *id!=expected{return Err(invalid("patch word witness mismatch"));}*id=current;},
   }
  }
  // Commit each authenticated row once after all adjacent field sites. This
  // retains exact old-operand checks while avoiding repeated overlay updates
  // and identity-cache invalidation for every field of the same typed row.
  if let Some((ordinal,row,true))=proc_row.take(){procs.replace(ordinal as usize,row)?;typed_row_writes+=1;}
  if let Some((ordinal,row,true))=variable_row.take(){vars.replace(ordinal as usize,row)?;typed_row_writes+=1;}
  let sites_seconds=sites_started.elapsed().as_secs_f64();
  let prefix_started=std::time::Instant::now();
  if self.owner_prefixes.len()>4096{return Err(invalid("owner prefix recipe count exceeds bound"));}
  let mut prefix_seen=HashSet::new();let mut prefix_words=0usize;let mut prefix_identity_hits=0usize;let mut prefix_decode_fallbacks=0usize;
  for prefix in &self.owner_prefixes {
   if !prefix_seen.insert(prefix.patch)||prefix.expected.len()!=prefix.members.len(){return Err(invalid("owner prefix recipe duplicate or shape mismatch"));}
   prefix_words=prefix_words.checked_add(prefix.expected.len()).ok_or_else(||invalid("owner prefix recipe size overflow"))?;if prefix_words>MAX_SITES{return Err(invalid("owner prefix recipe payload exceeds bound"));}
   let old=source.patches.get(prefix.patch as usize).ok_or_else(||invalid("owner prefix patch ordinal invalid"))?;if old.variable_pairs{return Err(invalid("procedure prefix recipe targets variable footer"));}
   let source_matches=match old.source_words(builder.lists.store.as_ref().ok_or_else(||invalid("owner source store missing"))?)?{Some(words)=>words==prefix.expected,None=>crate::wire_image::list_identity(&prefix.expected)==old.before_digest};if prefix.expected.len()!=old.before_len||!source_matches{return Err(invalid("original owner membership witness mismatch"));}
   let patch=projected.patches.get_mut(prefix.patch as usize).ok_or_else(||invalid("owner prefix projection patch missing"))?;
   let current=prefix.members.iter().map(|member|match member{
    RangeOperand::Owned(reference)=>reference.resolve(&base).ok_or_else(||invalid("owner prefix owned operand overflow")),RangeOperand::Absent=>Ok(0xffff),_=>resolve(member)
   }).collect::<io::Result<Vec<_>>>()?;
   let (matches,identity)=builder.owner_words_match(patch.id,&current)?;
   if identity{prefix_identity_hits+=1;}else{prefix_decode_fallbacks+=1;}
   if !matches{return Err(invalid("current symbolic owner membership changed"));}
   patch.before_digest=crate::wire_image::list_identity(&current);patch.before_identity=None;patch.before_source=None;
   if let Some(handle)=builder.lists.addressed_handle(patch.id as usize)?{if let Some(identity)=builder.addressed_owner_entry_identity(patch.id)?{patch.before_digest=[0;32];patch.before_identity=Some(identity);patch.before_source=Some(handle);}}
  }
  // Footer appends read no historical membership. Rebase offsets against the
  // actual current footer while preserving its exact existing contents.
  let mut append_lengths=std::collections::HashMap::new();
  for event in &mut projected.attachments {if event.variable_flags.is_some() {
   if event.before!=0xffff&&(event.before as usize)<cursor.lists {
    let id=match event.target {OwnerTarget::VariableFooter=>virtual_view.map_or(builder.metadata.variable_footer,VirtualRangeView::footer_id),OwnerTarget::Class{class,slot:4}=>builder.classes.get(class as usize)?.lists_and_procs[4],_=>return Err(invalid("variable append target invalid"))};
    if id==0xffff{return Err(invalid("variable append allocation presence changed"));}event.before=id;event.after=id;
    let length=match append_lengths.get(&event.target).copied() {Some(length)=>length,None=>if matches!(event.target,OwnerTarget::VariableFooter){match virtual_view{Some(view)=>view.footer_len(),None=>builder.lists.word_count(id as usize)?}}else{builder.lists.word_count(id as usize)?}};event.before_len=length;append_lengths.insert(event.target,length.checked_add(2).ok_or_else(||invalid("variable append length overflow"))?);
   }
  }}
  for patch in &mut projected.patches {if patch.variable_pairs {patch.before_identity=None;patch.before_source=None;patch.before_len=match virtual_view{Some(view) if patch.id==view.footer_id()=>view.footer_len(),Some(_)=>return Err(invalid("virtual patch is not current footer")),None=>builder.lists.word_count(patch.id as usize)?};}}
  let prefix_seconds=prefix_started.elapsed().as_secs_f64();
  let store=builder.lists.store.clone().ok_or_else(||invalid("range code store missing"))?;
  let io_before=store.io_stats();let code_started=std::time::Instant::now();let code_windows=0usize;let mut objects=0usize;
  // Group each authored site in expected constant time, then sort object
  // ordinals once. Sites within each object retain their original order;
  // publication/window traversal remains deterministic and bounded.
  let mut grouped_sites:Vec<_>=list_sites.into_iter().collect();
  grouped_sites.sort_unstable_by_key(|(ordinal,_)|*ordinal);
  let mut pending=grouped_sites.into_iter().peekable();
  while pending.peek().is_some() {
   let mut group=Vec::new();let mut bytes=0usize;
   while group.len()<256 {
    let Some((ordinal,_))=pending.peek() else {break;};
    let charge=match &source.lists[*ordinal] {SnapshotList::Addressed(handle)=>2+handle.word_count()*handle.object_width()+handle.resident_bytes(),SnapshotList::Resident(words)=>2+words.len()*if cursor.header_flags&0x4000_0000!=0 {4}else{2}};
    if !group.is_empty()&&bytes+charge>8*1024*1024 {break;}
    let (ordinal,sites)=pending.next().ok_or_else(||invalid("range list iterator disappeared"))?;
    let handle=match &source.lists[ordinal] {SnapshotList::Addressed(handle)=>handle.clone(),SnapshotList::Resident(words)=>store.stage_words(words,if cursor.header_flags&0x4000_0000!=0 {4}else{2})?};
    bytes+=charge;group.push((ordinal,sites,handle));
   }
   objects+=group.len();
   for (ordinal,sites,handle) in group {
    let plan=RelocationPlan::new(&handle,sites)?;
    // Preserve even no-op witnesses in the deferred recipe. Final bounded
    // consumption checks their actual original operands against the base SHA.
    projected.lists[ordinal]=SnapshotList::Addressed(store.stage_deferred_projection(&handle,&plan)?);
   }
  }
  let code_seconds=code_started.elapsed().as_secs_f64();let rows_started=std::time::Instant::now();
  if changed_procs {projected.procs=procs.export_page_slices(0,procs.len())?;}if changed_vars {projected.variables=vars.export_page_slices(0,vars.len())?;}
  projected.start=cursor;projected.end=PhysicalRangeCursor {mutations:rebase_end(source.start.mutations,source.end.mutations,cursor.mutations)?,header_flags:cursor.header_flags|source.end.header_flags&0x4000_0000,classes:cursor.classes,
   procs:rebase_end(source.start.procs,source.end.procs,cursor.procs)?,variables:rebase_end(source.start.variables,source.end.variables,cursor.variables)?,lists:rebase_end(source.start.lists,source.end.lists,cursor.lists)?,strings:cursor.strings.checked_add(strings.len()).ok_or_else(||invalid("string range overflow"))?,references:rebase_end(source.start.references,source.end.references,cursor.references)?,instances:rebase_end(source.start.instances,source.end.instances,cursor.instances)?};
  projected.strings=strings;projected.publication=Some(CodePublicationBarrier::from_store(store.clone()));
  let rows_seconds=rows_started.elapsed().as_secs_f64();let preflight_started=std::time::Instant::now();let prepared=if prepare_once{Some(builder.prepare_range_append(&projected)?)}else if virtual_cursor.is_some(){None}else{builder.preflight_range(&projected)?;None};
  if std::env::var_os("DM_BUILD_TRACE").is_some(){let io_after=store.io_stats();eprintln!("DM_BUILD_TRACE range sparse projection: prefix_identity_hits={prefix_identity_hits} prefix_decode_fallbacks={prefix_decode_fallbacks} typed_row_writes={typed_row_writes} typed_field_writes={typed_field_writes} sites={} objects={} code_windows={} identity_seconds={:.3} sites_seconds={:.3} prefix_seconds={:.3} code_seconds={:.3} durable_read_seconds={:.3} durable_windows={} rows_seconds={:.3} preflight_seconds={:.3} total_seconds={:.3}",self.sites.len(),objects,code_windows,identity_seconds,sites_seconds,prefix_seconds,code_seconds,io_after.read_seconds-io_before.read_seconds,io_after.windows-io_before.windows,rows_seconds,preflight_started.elapsed().as_secs_f64(),projection_started.elapsed().as_secs_f64());}
  Ok((ProjectedPhysicalRange{range:projected},prepared))
 }
}
impl WireImageBuilder {
 pub fn append_projected_range(&mut self,range:&ProjectedPhysicalRange)->io::Result<()> {self.append_range(&range.range)}
 /// Bounded schema view for compiler adapters. Code instructions stay raw;
 /// only actual proc metadata rows are decoded, at most 1024 per call.
 pub fn range_proc_rows(&self,range:&PhysicalRange,start:usize,end:usize)->io::Result<Vec<Proc>> {tables(self,range)?.0.range(start,end)}
 pub fn range_variable_rows(&self,range:&PhysicalRange,start:usize,end:usize)->io::Result<Vec<Variable>> {tables(self,range)?.1.range(start,end)}
}

fn tagged_table(tag:u8)->io::Result<Option<TableKind>>{match tag{0|42|62=>Ok(None),6=>Ok(Some(TableKind::String)),12=>Ok(Some(TableKind::Resource)),9|10|11|32|63|89=>Ok(Some(TableKind::Class)),38=>Ok(Some(TableKind::Procedure)),_=>Err(invalid("unsupported tagged owner value"))}}
fn replace_tagged(words:&mut [u32],offset:usize,tag:u8,expected:u32,current:u32)->io::Result<()>{let(value,_)=byond_dmb::operands::Value::decode(words.get(offset..).ok_or_else(||invalid("tagged owner offset"))?).map_err(|error|io::Error::other(format!("{error:?}")))?;if value.tag()!=tag||value.id()!=expected||current>0xffffff{return Err(invalid("tagged owner witness mismatch"));}words[offset]=(words[offset]&!0xff00)|((current>>16)<<8);words[offset+1]=(words[offset+1]&!0xffff)|(current&0xffff);Ok(())}
fn captured_operand<F>(range:&PhysicalRange,table:TableKind,id:u32,external:&mut F)->io::Result<RangeOperand>
where F:FnMut(TableKind,u32)->io::Result<RangeOperand> {
 if id==0xffff&&table!=TableKind::Variable{return Ok(RangeOperand::Absent);}
 if table==TableKind::String{return Ok(RangeOperand::String{key:id.to_string()});}
 let owned=match table {TableKind::Variable=>Some((crate::object_directory::OwnedTable::Variable,range.start.variables,range.end.variables)),TableKind::List=>Some((crate::object_directory::OwnedTable::List,range.start.lists,range.end.lists)),TableKind::Procedure=>Some((crate::object_directory::OwnedTable::Procedure,range.start.procs,range.end.procs)),TableKind::ProcedureReference=>Some((crate::object_directory::OwnedTable::ProcedureReference,range.start.references,range.end.references)),TableKind::Instance=>Some((crate::object_directory::OwnedTable::Instance,range.start.instances,range.end.instances)),_=>None};
 if let Some((table,start,end))=owned {if (id as usize)>=start&&(id as usize)<end {let mut ordinal=id as usize-start;if matches!(table,crate::object_directory::OwnedTable::List|crate::object_directory::OwnedTable::Procedure)&&start<=0xffff&&id>0xffff{ordinal=ordinal.checked_sub(1).ok_or_else(||invalid("reserved ordinal inverse invalid"))?;}return Ok(RangeOperand::Owned(OwnedReference{table,ordinal:u32::try_from(ordinal).map_err(io::Error::other)?}));}}
 external(table,id)
}
fn metadata_list_words(builder:&WireImageBuilder,range:&PhysicalRange,id:u32)->io::Result<Vec<u32>> {
 let ordinal=(id as usize).checked_sub(range.start.lists).filter(|ordinal|*ordinal<range.lists.len()).ok_or_else(||invalid("proc metadata list outside captured range"))?;
 match &range.lists[ordinal] {SnapshotList::Resident(words)=>Ok(words.to_vec()),SnapshotList::Addressed(handle)=>{
  let store=builder.lists.store.as_ref().ok_or_else(||invalid("range metadata store missing"))?;let bytes=store.restore(handle)?;let width=handle.object_width();
  Ok(bytes[2..].chunks_exact(width).map(|word|if width==2 {u16::from_le_bytes(word.try_into().unwrap()) as u32}else {u32::from_le_bytes(word.try_into().unwrap())}).collect())
 }}
}
impl PhysicalRange {
 /// Enumerates only schema-known metadata/list operands. Instruction sites are
 /// supplied separately by the compiler's authoritative relocation recorder.
 pub fn schema_sites<F>(&self,builder:&WireImageBuilder,mut external:F)->io::Result<Vec<RangeSite>>
 where F:FnMut(TableKind,u32)->io::Result<RangeOperand> {
  let (procs,variables)=tables(builder,self)?;
  self.schema_sites_with_tables(builder,&procs,&variables,external)
 }
 pub(crate) fn schema_sites_with_tables<F>(&self,builder:&WireImageBuilder,procs:&TypedTable<Proc>,variables:&TypedTable<Variable>,mut external:F)->io::Result<Vec<RangeSite>>
 where F:FnMut(TableKind,u32)->io::Result<RangeOperand> {
  if Some(procs.len())!=self.end.procs.checked_sub(self.start.procs)||Some(variables.len())!=self.end.variables.checked_sub(self.start.variables){return Err(invalid("range typed count mismatch"));}
  let mut sites=Vec::new();
  let mut add=|target,table,id|->io::Result<()>{if sites.len()>=MAX_SITES{return Err(invalid("range schema site limit exceeded"));}sites.push(RangeSite{target,expected:id,operand:captured_operand(self,table,id,&mut external)?});Ok(())};
  let mut list_roles=HashSet::new();
  for start in (0..procs.len()).step_by(1024){let end=(start+1024).min(procs.len());for (relative,row) in procs.range(start,end)?.into_iter().enumerate(){let ordinal=u32::try_from(start+relative).map_err(io::Error::other)?;
   if self.start.procs+start+relative==0xffff {continue;}
   for (slot,id) in row.strings.iter().copied().enumerate(){add(RangeTarget::Proc{ordinal,field:ProcReferenceSite::String(slot as u8)},TableKind::String,id)?;}
   for (slot,id) in row.code_locals_args.iter().copied().enumerate(){add(RangeTarget::Proc{ordinal,field:ProcReferenceSite::List(slot as u8)},TableKind::List,id)?;}
   for slot in [1usize,2] {let id=row.code_locals_args[slot];if !list_roles.insert((id,slot)){continue;}let words=metadata_list_words(builder,self,id)?;
    if slot==2&&words.len()%4!=0{return Err(invalid("argument metadata shape invalid"));}
    if slot==2&&words.chunks_exact(4).any(|argument|argument[1]&0xff==0x40){return Err(invalid("packed argument source projection unsupported"));}
    for offset in if slot==1 {(0..words.len()).collect::<Vec<_>>()}else{(2..words.len()).step_by(4).collect()} {
     let list_ordinal=u32::try_from(id as usize-self.start.lists).map_err(io::Error::other)?;
     add(RangeTarget::List{ordinal:list_ordinal,offset:u32::try_from(offset).map_err(io::Error::other)?,encoding:ListSiteEncoding::Direct},TableKind::Variable,words[offset])?;
    }
   }
  }}
  for start in (0..variables.len()).step_by(1024){let end=(start+1024).min(variables.len());for (relative,row) in variables.range(start,end)?.into_iter().enumerate(){let ordinal=u32::try_from(start+relative).map_err(io::Error::other)?;add(RangeTarget::Variable{ordinal,field:VariableReferenceSite::Name},TableKind::String,row.name)?;
   let table=match row.kind {0|42|62=>None,6=>Some(TableKind::String),12=>Some(TableKind::Resource),_=>return Err(invalid("unsupported variable tag in portable range"))};
   if let Some(table)=table {add(RangeTarget::Variable{ordinal,field:VariableReferenceSite::Value{tag:row.kind}},table,row.value)?;}
  }}
  let mut initial_lists=HashSet::new();for event in &self.attachments{if event.tagged_value.is_none()||(event.after as usize)<self.start.lists||!initial_lists.insert(event.after){continue;}
   let words=metadata_list_words(builder,self,event.after)?;let ordinal=u32::try_from(event.after as usize-self.start.lists).map_err(io::Error::other)?;let mut at=0;
   while at<words.len(){add(RangeTarget::List{ordinal,offset:at as u32,encoding:ListSiteEncoding::Direct},TableKind::Variable,words[at])?;let(value,count)=byond_dmb::operands::Value::decode(&words[at+1..]).map_err(|error|io::Error::other(format!("{error:?}")))?;if let Some(table)=tagged_table(value.tag())?{add(RangeTarget::List{ordinal,offset:(at+1) as u32,encoding:ListSiteEncoding::Tagged{tag:value.tag()}},table,value.id())?;}at+=1+count;}
  }
  for (ordinal,id) in self.references.iter().copied().enumerate(){add(RangeTarget::Reference{ordinal:u32::try_from(ordinal).map_err(io::Error::other)?},TableKind::Procedure,id)?;}
  for (ordinal,row) in self.instances.iter().enumerate(){let ordinal=u32::try_from(ordinal).map_err(io::Error::other)?;if row.kind==8{return Err(invalid("mob descriptor projection unsupported"));}add(RangeTarget::Instance{ordinal,field:InstanceReferenceSite::Class},TableKind::Class,row.class)?;add(RangeTarget::Instance{ordinal,field:InstanceReferenceSite::Initializer},TableKind::Procedure,row.initializer)?;}
  for (ordinal,event) in self.attachments.iter().enumerate(){let ordinal=u32::try_from(ordinal).map_err(|error|io::Error::other(format!("{error:?}")))?;if let OwnerTarget::Class{class,..}=event.target {add(RangeTarget::Attachment{ordinal,field:AttachmentReferenceSite::Class},TableKind::Class,class)?;}add(RangeTarget::Attachment{ordinal,field:AttachmentReferenceSite::Before},TableKind::List,event.before)?;add(RangeTarget::Attachment{ordinal,field:AttachmentReferenceSite::After},TableKind::List,event.after)?;let variable=event.variable_flags.is_some()||event.tagged_value.is_some();add(RangeTarget::Attachment{ordinal,field:if variable {AttachmentReferenceSite::Variable}else{AttachmentReferenceSite::Procedure}},if variable {TableKind::Variable}else{TableKind::Procedure},event.proc_index)?;if let Some(words)=&event.tagged_value{let(value,count)=byond_dmb::operands::Value::decode(words).map_err(|error|io::Error::other(format!("{error:?}")))?;if count!=words.len(){return Err(invalid("tagged attachment shape"));}if let Some(table)=tagged_table(value.tag())?{add(RangeTarget::AttachmentValue{ordinal,tag:value.tag()},table,value.id())?;}}}
  for (ordinal,patch) in self.patches.iter().enumerate(){let ordinal=u32::try_from(ordinal).map_err(io::Error::other)?;add(RangeTarget::PatchList{ordinal},TableKind::List,patch.id)?;if self.attachments.iter().any(|event|event.before==patch.id&&event.after==patch.id&&event.tagged_value.is_some()){
    let mut at=0;while at<patch.words.len(){let variable=patch.words[at];add(RangeTarget::PatchWord{ordinal,word:at as u32},TableKind::Variable,variable)?;let(value,count)=byond_dmb::operands::Value::decode(&patch.words[at+1..]).map_err(|error|io::Error::other(format!("{error:?}")))?;if let Some(table)=tagged_table(value.tag())?{add(RangeTarget::PatchValue{ordinal,word:(at+1) as u32,tag:value.tag()},table,value.id())?;}at+=1+count;}
    continue;
   }for (word,id) in patch.words.iter().copied().enumerate(){if patch.variable_pairs&&word%2==1 {continue;}add(RangeTarget::PatchWord{ordinal,word:u32::try_from(word).map_err(io::Error::other)?},if patch.variable_pairs {TableKind::Variable}else{TableKind::Procedure},id)?;}}
  Ok(sites)
 }
}

impl PhysicalRange {
 /// Existing owner-member list IDs need semantic owner/slot keys, not captured
 /// numeric ListIDs. Compiler adapters translate these class IDs to paths.
 pub fn owner_list_observations(&self)->Vec<(Option<(u32,u8)>,u32)> {
  let mut rows=Vec::new();for event in &self.attachments {if event.variable_flags.is_some(){continue;}let owner=match event.target {OwnerTarget::Class{class,slot}=>Some((class,slot)),OwnerTarget::World=>None,OwnerTarget::VariableFooter=>continue};
   for id in [event.before,event.after] {if id!=0xffff&&(id as usize)<self.start.lists&&!rows.contains(&(owner,id)){rows.push((owner,id));}}
  }rows
 }
}

impl PhysicalRange {
 /// Actual typed ProcID membership before this captured owner mutation. Reverse
 /// only recorded append/prepend operations and authenticate the original SHA.
 pub fn owner_prefix_reads(&self,builder:&WireImageBuilder)->io::Result<Vec<(u32,Vec<u32>)>> {
  if self.patches.len()>4096{return Err(invalid("owner prefix read count exceeds bound"));}let mut result=Vec::with_capacity(self.patches.len());let mut total=0usize;
  for (ordinal,patch) in self.patches.iter().enumerate(){if patch.variable_pairs {continue;}if self.attachments.iter().any(|event|event.before==patch.id&&event.tagged_value.is_some()){return Err(invalid("tagged class values require typed prefix observations"));}
   if let Some(identity)=&patch.before_identity{if builder.lists.extension_prefix_handle(patch.id as usize,identity,&patch.words,patch.prepend)?.is_none(){return Err(invalid("captured owner source changed"));}let before=patch.source_words(builder.lists.store.as_ref().ok_or_else(||invalid("owner source store missing"))?)?.ok_or_else(||invalid("owner source prefix missing"))?;total=total.checked_add(before.len()).ok_or_else(||invalid("owner prefix read size overflow"))?;if total>MAX_SITES{return Err(invalid("owner prefix read exceeds bound"));}result.push((u32::try_from(ordinal).map_err(io::Error::other)?,before));continue;}
   let words=builder.lists.read_words(patch.id as usize)?;
   if patch.before_len.checked_add(patch.words.len())!=Some(words.len()){return Err(invalid("captured owner list shape changed"));}
   let (before,added)=if patch.prepend {(&words[patch.words.len()..],&words[..patch.words.len()])}else{(&words[..patch.before_len],&words[patch.before_len..])};
   if added!=patch.words.as_slice()||crate::wire_image::list_identity(before)!=patch.before_digest{return Err(invalid("captured owner membership witness mismatch"));}
   total=total.checked_add(before.len()).ok_or_else(||invalid("owner prefix read size overflow"))?;if total>MAX_SITES{return Err(invalid("owner prefix read exceeds bound"));}
   result.push((u32::try_from(ordinal).map_err(io::Error::other)?,before.to_vec()));
  }Ok(result)
 }
}

fn deserialize_bounded<'de,D,T>(deserializer:D,limit:usize)->Result<Vec<T>,D::Error>
where D:serde::Deserializer<'de>,T:Deserialize<'de> {
 struct Bounded<T>{limit:usize,item:std::marker::PhantomData<T>}
 impl<'de,T:Deserialize<'de>> serde::de::Visitor<'de> for Bounded<T> {
  type Value=Vec<T>;
  fn expecting(&self,f:&mut std::fmt::Formatter)->std::fmt::Result{write!(f,"at most {} relocation records",self.limit)}
  fn visit_seq<A:serde::de::SeqAccess<'de>>(self,mut sequence:A)->Result<Self::Value,A::Error>{
   if sequence.size_hint().is_some_and(|size|size>self.limit){return Err(serde::de::Error::custom("relocation record count exceeds bound"));}
   let mut values=Vec::with_capacity(sequence.size_hint().unwrap_or(0).min(self.limit).min(1024));
   while let Some(value)=sequence.next_element()?{if values.len()>=self.limit{return Err(serde::de::Error::custom("relocation record count exceeds bound"));}values.push(value);}Ok(values)
  }
 }
 deserializer.deserialize_seq(Bounded{limit,item:std::marker::PhantomData})
}
fn deserialize_sites<'de,D:serde::Deserializer<'de>>(de:D)->Result<Vec<RangeSite>,D::Error>{deserialize_bounded(de,MAX_SITES)}
fn deserialize_prefixes<'de,D:serde::Deserializer<'de>>(de:D)->Result<Vec<OwnerPrefixRecipe>,D::Error>{
 struct Prefixes;impl<'de> serde::de::Visitor<'de> for Prefixes {type Value=Vec<OwnerPrefixRecipe>;
  fn expecting(&self,f:&mut std::fmt::Formatter)->std::fmt::Result{write!(f,"bounded owner-prefix recipes")}
  fn visit_seq<A:serde::de::SeqAccess<'de>>(self,mut sequence:A)->Result<Self::Value,A::Error>{
   if sequence.size_hint().is_some_and(|size|size>4096){return Err(serde::de::Error::custom("owner prefix count exceeds bound"));}
   let mut values=Vec::new();let mut total=0usize;
   while let Some(prefix)=sequence.next_element::<OwnerPrefixRecipe>()? {
    total=total.checked_add(prefix.expected.len().max(prefix.members.len())).ok_or_else(||serde::de::Error::custom("owner prefix budget overflow"))?;
    if values.len()>=4096||total>MAX_SITES{return Err(serde::de::Error::custom("owner prefix aggregate budget exceeded"));}values.push(prefix);
   }Ok(values)
  }
 }de.deserialize_seq(Prefixes)
}
fn deserialize_membership_ids<'de,D:serde::Deserializer<'de>>(de:D)->Result<Vec<u32>,D::Error>{deserialize_bounded(de,u16::MAX as usize)}
fn deserialize_membership_operands<'de,D:serde::Deserializer<'de>>(de:D)->Result<Vec<RangeOperand>,D::Error>{deserialize_bounded(de,u16::MAX as usize)}
