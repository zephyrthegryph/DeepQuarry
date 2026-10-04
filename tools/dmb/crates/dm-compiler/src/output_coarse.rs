//! Coarse current-input probes index existing graph licenses; they never
//! authorize reuse independently of the graph and committed physical forest.
use super::*;
use serde::{Serialize,Deserialize};
pub(super) const CHILDREN:usize=8;
pub(super) enum Miss{License,Physical,Preparation,Sidecars,Strings,Effects,Preflight}
#[derive(Clone)]
pub(super) struct Plan {pub probe:[u8;32],pub start:usize,pub end:usize,pub lengths:Vec<usize>,pub context:crate::project_graph::BindingContextProof}
#[derive(Clone,Serialize,Deserialize)]
pub(super) struct Child {pub query:[u8;32],pub semantic:String,pub debug:String,pub physical:String,pub length:usize}
#[derive(Clone,Serialize,Deserialize)]
pub(super) struct Record {pub version:u8,pub probe:[u8;32],pub aggregate:[u8;32],pub semantic:String,#[serde(deserialize_with="decode_children")]pub children:Vec<Child>}
fn decode_children<'de,D:serde::Deserializer<'de>>(d:D)->Result<Vec<Child>,D::Error>{struct Rows;impl<'de> serde::de::Visitor<'de> for Rows{type Value=Vec<Child>;fn expecting(&self,f:&mut std::fmt::Formatter)->std::fmt::Result{write!(f,"bounded coarse child licenses")}fn visit_seq<A:serde::de::SeqAccess<'de>>(self,mut seq:A)->Result<Self::Value,A::Error>{let mut rows=Vec::with_capacity(seq.size_hint().unwrap_or(0).min(CHILDREN));while let Some(row)=seq.next_element()?{if rows.len()==CHILDREN{return Err(serde::de::Error::custom("coarse child bound"));}rows.push(row);}Ok(rows)}}d.deserialize_seq(Rows)}
fn sha(text:&str)->bool{text.len()==64&&text.bytes().all(|byte|byte.is_ascii_hexdigit())}
impl Record {
 pub fn valid(&self,plan:&Plan)->bool{self.version==1&&self.probe==plan.probe&&self.children.len()>=2&&self.children.len()<=CHILDREN&&self.children.len()==plan.lengths.len()&&sha(&self.semantic)&&self.children.iter().zip(&plan.lengths).all(|(child,length)|child.length==*length&&child.length>=8&&child.length<=1024&&sha(&child.semantic)&&sha(&child.physical)&&(sha(&child.debug)||child.debug=="debug-disabled"))}
 pub fn resident_bytes(&self)->usize{std::mem::size_of::<Self>()+32+self.semantic.capacity()+self.children.capacity()*std::mem::size_of::<Child>()+self.children.iter().map(|child|child.semantic.capacity()+child.debug.capacity()+child.physical.capacity()).sum::<usize>()}
 pub fn locator(probe:[u8;32])->String{crate::content_hash::text(crate::content_hash::compact(b"dm-coarse-probe-locator-v1",&probe).expect("fixed coarse probe digest serializes"))}
}
pub(super) fn current_plan(bounds:&[(usize,usize)],group:usize,binding:Option<&crate::project_graph::BindingContextProof>,invocations:&canonical::InvocationView<'_>,frontend:Option<&crate::frontend::OutlineSession>,debug:Option<&crate::source_debug::SourceDebugIndex<'_>>,headers:&[dm_syntax::Span],bodies:&[dm_syntax::Span])->Option<Arc<Plan>>{
 let candidates=bounds.get(group..bounds.len().min(group+CHILDREN))?;let count=candidates.windows(2).position(|pair|pair[0].1!=pair[1].0).map_or(candidates.len(),|at|at+1);let bounds=&candidates[..count];if bounds.len()<2{return None;}
 let first=bounds.first()?.0;let last=bounds.last()?.1;let binding=binding?;
 let order=invocations.range_identity(first,last)?;let source=frontend?.procedure_range_identity(*headers.get(first)?,*bodies.get(last-1)?)?;
 let debug=match debug{Some(index)=>index.cover_identity(*headers.get(first)?,*bodies.get(last-1)?)?,None=>"debug-disabled".into()};
 let lengths:Vec<_>=bounds.iter().map(|(start,end)|end-start).collect();let endpoints=(bodies.get(first)?.start.checked_sub(headers.get(first)?.start)?,bodies.get(last-1)?.end.checked_sub(headers.get(first)?.start)?);
 let probe=crate::content_hash::compact(b"dm-current-coarse-inputs-v2",&(order,source,debug,&lengths,endpoints))?;
 Some(Arc::new(Plan{probe,start:first,end:last,lengths,context:binding.clone()}))
}
/// Sidecars are presentation metadata, reconstructed from current licensed keys
/// and authenticated emitted IDs when the optional resident copy was evicted.
/// Charge both shared and newly allocated rows to the same selector bound.
pub(super) fn current_sidecars(composition:&output_composition::OutputComposition,proof:&str,row:&procedure_fragments::ProcedureRange,keys:&[crate::ProcKey],charged:&mut usize)->Option<Arc<[PhysicalEmittedProc]>>{
 if keys.len()>1024||row.emitted.len()!=keys.len(){return None;}
 let bytes=32usize.saturating_add(keys.len().saturating_mul(std::mem::size_of::<PhysicalEmittedProc>())).saturating_add(keys.iter().map(|key|key.path.len()).sum::<usize>());
 *charged=charged.saturating_add(bytes);if *charged>1024*1024{return None;}
 if let Some(rows)=composition.sidecars(proof){
  if rows.len()!=keys.len()||!rows.iter().zip(keys).zip(&row.emitted).all(|((value,key),id)|value.path==key.path&&value.proc_index==*id){return None;}
  let extra=rows.iter().zip(keys).map(|(value,key)|value.path.capacity().saturating_sub(key.path.len())).sum::<usize>();*charged=charged.saturating_add(extra);if *charged>1024*1024{return None;}return Some(rows);
 }
 Some(keys.iter().zip(&row.emitted).map(|(key,id)|PhysicalEmittedProc{path:key.path.clone(),proc_index:*id}).collect::<Vec<_>>().into())
}
/// Ephemeral aggregate of ordinary current leaf-query admissions. It carries
/// no persisted semantic authority and cannot be constructed from old roots.
pub(super) struct CurrentAdmission{probe:[u8;32],children:Vec<([u8;32],String)>}
pub(super) fn admit_current<F>(plan:&Plan,record:&Record,graph:&mut crate::ProjectProcedureGraph,revision:&str,keys:&[crate::ProcKey],mut descriptors:F)->Result<Option<CurrentAdmission>,String>
where F:FnMut(usize,usize)->Result<Vec<crate::ProcDescriptor>,String>{
 if !record.valid(plan){return Ok(None);}let mut start=plan.start;let mut children=Vec::with_capacity(record.children.len());
 for child in &record.children{let end=start.checked_add(child.length).filter(|end|*end<=plan.end).ok_or("current symbolic child bounds")?;
  let descriptors=descriptors(start,end)?;
  let Some(root)=graph.admit_current_range_projection(&child.query,revision,keys.get(start..end).ok_or("current symbolic key bounds")?,&descriptors)else{return Ok(None);};
  if root!=child.semantic{return Ok(None);}children.push((child.query,root));start=end;
 }
 if start!=plan.end{return Ok(None);}
 if std::env::var_os("DM_BUILD_TRACE").is_some(){eprintln!("DM_BUILD_TRACE current symbolic coarse admitted: children={} start={} end={} whole_context_required=false",children.len(),plan.start,plan.end);}
 Ok(Some(CurrentAdmission{probe:plan.probe,children}))
}
/// Admit only the exact recorded read union against current resolver answers.
/// The result is ephemeral; individual graph readers keep their ordinary gates.
pub(super) fn admit_recorded_current<F,S,R>(plan:&Plan,record:&Record,graph:&mut crate::ProjectProcedureGraph,keys:&[crate::ProcKey],mut descriptors:F,mut descriptor_span:S,mut resolve:R)->Result<Option<CurrentAdmission>,String>
where F:FnMut(usize,usize)->Result<Vec<crate::ProcDescriptor>,String>,S:FnMut(usize,usize)->Option<crate::descriptor_span::DescriptorSpanIdentity>,R:FnMut(&crate::ProcKey,&dm_codegen_byond::BindingFact)->dm_codegen_byond::FactValue{
 if !record.valid(plan){return Ok(None);}let mut start=plan.start;let mut children=Vec::with_capacity(record.children.len());
 for child in &record.children{
  let end=start.checked_add(child.length).filter(|end|*end<=plan.end).ok_or("recorded symbolic child bounds")?;
  let current_keys=keys.get(start..end).ok_or("recorded symbolic key bounds")?;
  let mut admitted=match descriptor_span(start,end){Some(span)=>graph.admit_recorded_range_projection_with_span(&child.query,current_keys,&span,&mut resolve)
   .map_err(|error|format!("recorded descriptor-span admission failed: {error}"))?,None=>None};
  if admitted.is_none(){
   let current=descriptors(start,end)?;
   admitted=graph.admit_recorded_range_projection(&child.query,current_keys,&current,&mut resolve)
    .map_err(|error|format!("recorded symbolic read admission failed: {error}"))?;
  }
  let Some(root)=admitted else{return Ok(None);};
  if root!=child.semantic{return Ok(None);}children.push((child.query,root));start=end;
 }
 if start!=plan.end{return Ok(None);}
 if std::env::var_os("DM_BUILD_TRACE").is_some(){eprintln!("DM_BUILD_TRACE recorded symbolic coarse admitted: children={} start={} end={} child_graph_preparation=false",children.len(),plan.start,plan.end);}
 Ok(Some(CurrentAdmission{probe:plan.probe,children}))
}
pub(super) struct Pending {pub plan:Arc<Plan>,pub children:Vec<Child>,pub next:usize,pub end_cursor:Option<dm_output::wire_image::PhysicalRangeCursor>}
pub(super) struct Hit {pub children:Vec<(ProcedureRangeCapture,Arc<procedure_fragments::ProcedureRange>,Arc<[PhysicalEmittedProc]>,Option<dm_output::composition_directory::ObjectLocator>)>,pub end:usize}
/// The caller's probe covers current source/order/header partition/origin map.
/// The old descriptor contributes locators only; current graph license and exact
/// image/interner entry witnesses authorize each constituent physical effect.
pub(super) fn replay(plan:&Plan,record:&Record,graph:&mut crate::ProjectProcedureGraph,composition:&mut output_composition::OutputComposition,context:&str,keys:&[crate::ProcKey],strings:&mut StringIndex,image:&mut dm_output::wire_image::WireImageBuilder,current:Option<&CurrentAdmission>,mut certify:impl FnMut(&ProcedureRangeCapture,&procedure_fragments::ProcedureRange,&persistent_strings::LiteralLookup,&dm_output::wire_image::WireImageBuilder,&StringIndex,Option<&dm_output::composition_directory::ObjectLocator>)->Option<dm_output::composition_directory::ObjectLocator>)->Result<Option<Hit>,String>{
 let miss=|reason|{composition.observe_coarse(Some(reason));Ok(None)};
 if !record.valid(plan){return miss(Miss::License);}
 let licenses:Vec<_>=record.children.iter().map(|child|(child.query,child.semantic.clone())).collect();let provenance:Vec<_>=record.children.iter().map(|child|(child.length,child.debug.clone())).collect();
 let Some((key,root))=range_recipe::aggregate_inputs(graph,&plan.context,&licenses,&provenance)else{return miss(Miss::License);};
 if root!=record.semantic{return miss(Miss::License);}
 let current_licensed=current.is_some_and(|proof|proof.probe==plan.probe&&proof.children==licenses);
 if !current_licensed&&graph.projected_range_identity(&key).as_ref()!=Some(&root){if !graph.retain_aggregate_projection(key,&licenses,&root,&plan.context)||graph.projected_range_identity(&key).as_ref()!=Some(&root){return miss(Miss::License);}}
 let Some(incoming)=strings.range_identity()else{return miss(Miss::Strings);};let Some(mut preview)=strings.capture_transition(incoming)else{return miss(Miss::Strings);};let baseline=preview.lookup.allocation_bytes();
 let mut sidecar_bytes=0usize;let mut certificate_bytes=0usize;let mut cursor=image.range_cursor();let mut ordinal=plan.start;let mut children=Vec::with_capacity(record.children.len());let mut physical=Vec::with_capacity(record.children.len());
 for child in &record.children{
  let end=ordinal.checked_add(child.length).ok_or("coarse ordinal overflow")?;if end>plan.end{return miss(Miss::Physical);}
  let capture=ProcedureRangeCapture{start:ordinal,end,cursor,incoming_strings:preview.outgoing,debug:child.debug.clone(),descriptors:Vec::new(),emitted_start:0,argument_sources:0,portable:Default::default(),semantic_override:Some(child.semantic.clone()),projection_key:Some(child.query),projection_context:Some(plan.context.clone()),coarse_plan:None};
  if procedure_range_proof(graph,keys,&capture,context).as_ref()!=Some(&child.physical){return miss(Miss::Physical);}
  let Some(row)=composition.row(&child.physical)else{return miss(Miss::Physical);};let Some(prepared)=composition.prepared(&child.physical)else{return miss(Miss::Preparation);};let Some(sidecars)=current_sidecars(composition,&child.physical,&row,keys.get(ordinal..end).ok_or("coarse key bounds")?,&mut sidecar_bytes)else{return miss(Miss::Sidecars);};
  if row.version!=2||row.proof!=child.physical||row.physical.start()!=cursor||row.emitted.len()!=child.length||sidecars.len()!=child.length||!row.emitted.windows(2).all(|pair|pair[0]<pair[1])||row.emitted.iter().any(|&id|id<cursor.procs||id>=row.physical.end().procs){return miss(Miss::Physical);}
  let locator=crate::content_hash::compact(b"dm-ordered-procedure-block-v1",&keys[ordinal..end]).map(crate::content_hash::text).and_then(|key|composition.prior_symbolic_object(&key,&child.semantic));
  let mut certified=certify(&capture,&row,&preview.lookup,image,strings,locator);
  if let Some(locator)=&certified{let mut ledger=dm_output::retained_memory::RetainedMemoryLedger::new();locator.charge_retained(&mut ledger);let bytes=ledger.bytes()+std::mem::size_of::<dm_output::composition_directory::ObjectLocator>();if certificate_bytes.saturating_add(bytes)>256*1024{certified=None;}else{certificate_bytes+=bytes;}}
  let next=match preview.preview_range_strings(&row.physical,baseline,7*1024*1024){Ok(next)=>next,Err(error)=>{if std::env::var_os("DM_BUILD_TRACE").is_some(){eprintln!("DM_BUILD_TRACE coarse string preview miss: group_start={} child_start={ordinal} child_end={end} appended_strings={} newly_retained_bytes={} budget_bytes={} reason={error}",plan.start,row.physical.strings().len(),preview.lookup.allocation_bytes().saturating_sub(baseline),7*1024*1024);}
   // The full current aggregate license covers these exact child licenses.
   // Consume its already validated prefix instead of discarding useful work
   // when the next child exceeds the shared allocation reservation.
   if children.len()>=2&&error=="subtree literal preview allocation bound"{composition.observe_coarse(Some(Miss::Strings));break;}
   return miss(Miss::Strings)}};
  cursor=row.physical.end();ordinal=end;physical.push(prepared);children.push((capture,row,sidecars,certified));preview=next;
 }
 if ordinal>plan.end||children.len()<2{return miss(Miss::Physical);}let transition=StringTransition{incoming,outgoing:preview.outgoing,lookup:preview.lookup};
 let subtree=match dm_output::wire_image::PreparedPhysicalSubtree::compose(&physical){Ok(subtree)=>subtree,Err(_)=>return miss(Miss::Effects)};
 if subtree.composition_metadata_bytes().saturating_add(children.len()*4096).saturating_add(sidecar_bytes).saturating_add(certificate_bytes).saturating_add(256*1024)>1024*1024||!strings.transition_current(&transition){return miss(Miss::Effects);}
 if !image.append_prepared_subtree(&subtree).map_err(|error|error.to_string())?{return miss(Miss::Preflight);}
 if !strings.install_transition(&transition){return Err("coarse interner entry changed after physical append".into());}
 if std::env::var_os("DM_BUILD_TRACE").is_some(){eprintln!("DM_BUILD_TRACE coarse observed role certificates: children={} certified={} certificate_bytes={certificate_bytes} virtual_owner_image_fallback=true",children.len(),children.iter().filter(|(_,_,_,certificate)|certificate.is_some()).count());}
 composition.observe_coarse(None);Ok(Some(Hit{children,end:ordinal}))
}
