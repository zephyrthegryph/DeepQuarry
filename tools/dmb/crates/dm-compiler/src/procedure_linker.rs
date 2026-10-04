//! Dense physical linking of currently admitted immutable symbolic fragments.
//! Current graph/readset authorization remains the caller's responsibility;
//! this module never derives semantic authority from cached source or IDs.
use super::{procedure_fragments,range_recipe,StringIndex};
use dm_output::{object_directory::AllocationCounts,range_relocation::RangeOperand,
 wire_image::{WireImageBuilder,PreparedRangeAppend}};
use std::sync::Arc;
/// A current graph query result paired with exact current debug provenance.
/// All inputs must come from the caller's ordinary current query admission.
pub(super) struct CurrentLicense<'a>{pub semantic:&'a str,pub debug:&'a str,pub physical_proof:&'a str,pub procedures:usize}
/// This performs allocation/string relocation only. Current bindings are
/// resolved by the caller from the same authoritative query fact set.
pub(super) fn link<F>(license:CurrentLicense<'_>,portable:&range_recipe::PortableRange,source:&procedure_fragments::ProcedureRange,
 image:&mut WireImageBuilder,index:&StringIndex,mut plan:range_recipe::StringPlan,mut resolve:F)->Result<(procedure_fragments::ProcedureRange,PreparedRangeAppend),String>
where F:FnMut(&RangeOperand,&range_recipe::StringPlan)->std::io::Result<u32>{
 if portable.version!=2||source.version!=2||portable.physical_proof!=source.proof
  ||range_recipe::proof(license.semantic,license.debug).as_ref()!=Some(&portable.proof)
  ||portable.emitted.len()!=license.procedures||source.emitted.len()!=license.procedures{return Err("symbolic linker current license/source mismatch".into());}
 let cursor=image.range_cursor();let additions=std::mem::take(&mut plan.additions);
 let (projected,append)=portable.recipe.project_prepared(&source.physical,image,additions,|operand|resolve(operand,&plan)).map_err(|error|error.to_string())?;
 index.validate_range_strings(projected.range())?;
 let base=AllocationCounts{strings:cursor.strings.try_into().map_err(|_|"portable string base overflow")?,variables:cursor.variables.try_into().map_err(|_|"portable variable base overflow")?,lists:cursor.lists.try_into().map_err(|_|"portable list base overflow")?,procedures:cursor.procs.try_into().map_err(|_|"portable proc base overflow")?,references:cursor.references.try_into().map_err(|_|"portable reference base overflow")?,instances:cursor.instances.try_into().map_err(|_|"portable instance base overflow")?};
 let emitted=portable.emitted.iter().map(|reference|reference.resolve(&base).map(|id|id as usize).ok_or("portable emitted ID overflow")).collect::<Result<Vec<_>,_>>()?;
 if !emitted.windows(2).all(|pair|pair[0]<pair[1])||emitted.iter().any(|id|*id<cursor.procs||*id>=projected.range().end().procs){return Err("portable emitted shape mismatch".into());}
 Ok((procedure_fragments::ProcedureRange{version:2,proof:license.physical_proof.to_owned(),physical:Arc::new(projected.into_range()),emitted},append))
}

/// Exact physical observations in immutable recipe order. The directory owns
/// this certificate; semantic licenses continue to come from current queries.
pub(super) struct ObservedLinks {pub recipe_key:[u8;32],pub inputs:Vec<crate::physical_projection::PhysicalRead>,pub symbols:Vec<u32>,pub strings:Vec<u32>,pub debug:Vec<(u32,u32)>,pub reads:Vec<String>,pub scalars:Vec<u64>}
fn observations<F,P>(portable:&range_recipe::PortableRange,header_flags:u32,addition_identity:String,mut previous:P,mut value:F)->Result<ObservedLinks,String>
where F:FnMut(&RangeOperand,u32)->Result<u32,String>,P:FnMut(&range_recipe::StringRead)->Result<Option<u32>,String>{
 let count=portable.recipe.sites.len().saturating_add(portable.recipe.owner_prefixes.iter().map(|prefix|prefix.members.len()).sum::<usize>()).saturating_add(portable.strings.len().saturating_mul(2));
 if count>16384{return Err("observed physical read inventory exceeds bounded query window".into());}
 let recipe_key=crate::content_hash::compact(b"observed-physical-recipe-v1",&(&portable.recipe,&portable.strings,&portable.emitted)).ok_or("observed recipe encoding")?;
 let recipe=crate::content_hash::text(recipe_key);
 let mut inputs=Vec::new();let mut symbols=Vec::new();let mut strings=Vec::new();let mut debug=Vec::new();
 let mut slot=0u32;
 for(operand,expected)in portable.recipe.sites.iter().map(|site|(&site.operand,site.expected)).chain(portable.recipe.owner_prefixes.iter().flat_map(|prefix|prefix.members.iter().zip(prefix.expected.iter().copied()))){
  let current=value(operand,expected)?;inputs.push(crate::physical_projection::PhysicalRead{locator:format!("{recipe}:operand:{slot}"),value:Some(current)});match operand{RangeOperand::String{..}=>strings.push(current),RangeOperand::Debug{..}=>debug.push((slot,current)),_=>symbols.push(current)};slot=slot.checked_add(1).ok_or("observed physical slot overflow")?;
 }
 let mut memberships=Vec::with_capacity(portable.strings.len());
 for read in &portable.strings{let before=previous(read)?;memberships.push((read.old,before));inputs.push(crate::physical_projection::PhysicalRead{locator:format!("{recipe}:literal-before:{}",read.old),value:before});
  let current=value(&RangeOperand::String{key:read.old.to_string()},read.old)?;strings.push(current);inputs.push(crate::physical_projection::PhysicalRead{locator:format!("{recipe}:literal-assigned:{}",read.old),value:Some(current)});
 }
 let membership=crate::content_hash::compact(b"observed-before-object-membership-v1",&memberships).map(crate::content_hash::text).ok_or("observed membership encoding")?;
 let scalars=vec![(header_flags&0x4000_0000)as u64];
 let policy=crate::content_hash::compact(b"observed-physical-scalar-policy-v1",&scalars).map(crate::content_hash::text).ok_or("observed policy encoding")?;
 Ok(ObservedLinks{recipe_key,inputs,symbols,strings,debug,reads:vec![crate::incremental::digest(b"observed-physical-links-v2"),portable.proof.clone(),recipe,membership,addition_identity,policy],scalars})
}
pub(super) fn captured_observations(portable:&range_recipe::PortableRange,source:&dm_output::wire_image::PhysicalRange)->Result<ObservedLinks,String>{
 let start=source.start();let additions=crate::content_hash::compact(b"observed-string-additions-v1",source.strings()).map(crate::content_hash::text).ok_or("observed addition encoding")?;
 observations(portable,start.header_flags,additions,|read|Ok(((read.old as usize)<start.strings).then_some(read.old)),|_,expected|Ok(expected))
}
pub(super) fn current_observations<F>(portable:&range_recipe::PortableRange,image:&WireImageBuilder,index:&StringIndex,plan:&range_recipe::StringPlan,mut resolve:F)->Result<ObservedLinks,String>
where F:FnMut(&RangeOperand,&range_recipe::StringPlan)->std::io::Result<u32>{
 let cursor=image.range_cursor();let base=AllocationCounts{strings:cursor.strings.try_into().map_err(|_|"observed string overflow")?,variables:cursor.variables.try_into().map_err(|_|"observed variable overflow")?,lists:cursor.lists.try_into().map_err(|_|"observed list overflow")?,procedures:cursor.procs.try_into().map_err(|_|"observed proc overflow")?,references:cursor.references.try_into().map_err(|_|"observed reference overflow")?,instances:cursor.instances.try_into().map_err(|_|"observed instance overflow")?};
 let additions=crate::content_hash::compact(b"observed-string-additions-v1",&plan.additions).map(crate::content_hash::text).ok_or("observed addition encoding")?;
 observations(portable,cursor.header_flags,additions,|read|index.0.get(read.bytes.as_ref()),|operand,_|match operand{RangeOperand::Owned(reference)=>reference.resolve(&base).ok_or_else(||"observed owned assignment overflow".into()),RangeOperand::Absent=>Ok(0xffff),_=>resolve(operand,plan).map_err(|error|error.to_string())})
}

impl ObservedLinks {pub fn license(&mut self,queries:&mut crate::physical_projection::Queries)->Result<(),String>{let license=queries.license(self.recipe_key,&self.inputs,&self.reads)?;self.reads.push(license);Ok(())}}

/// Complete finalized producer snapshots, minted once per generation. Their
/// receipt is admission authority, never a broad dependency of a projection.
pub(super) fn publish_assignments(queries:&mut crate::physical_projection::Queries,domain:&str,identity:&str,rows:&std::collections::HashMap<String,u32>)->Result<crate::physical_projection::DomainReceipt,String>{
 queries.publish_domain(domain,identity,rows.iter().map(|(key,value)|(key.clone(),Some(*value))))
}
impl ObservedLinks {
 pub fn license_with_domains(&mut self,portable:&range_recipe::PortableRange,queries:&mut crate::physical_projection::Queries,receipts:&[crate::physical_projection::DomainReceipt],base:&AllocationCounts,keys:&[crate::ProcKey])->Result<(),String>{
  use crate::physical_projection::ReadSource;
  let license=if queries.has_named_recipe(self.recipe_key){
   let sources=queries.timeline_sources(self.recipe_key).ok_or("missing recorded timeline sources")?;
   let inputs:std::collections::HashMap<_,_>=self.inputs.iter().map(|read|(read.locator.as_str(),read.value)).collect();
   let timeline=sources.iter().map(|source|{
    let value=if let Some(table)=source.locator.strip_prefix("owned-base:"){Some(base_by_name(base,table).ok_or("unknown owned base role")?)}else{*inputs.get(source.locator.as_str()).ok_or("recorded timeline input missing")?};
    Ok(crate::physical_projection::PhysicalRead{locator:source.locator.clone(),value})
   }).collect::<Result<Vec<_>,String>>()?;
   queries.license_current(self.recipe_key,&timeline,&self.reads,receipts)?
  }else{
   let operands:Vec<_>=portable.recipe.sites.iter().map(|site|&site.operand).chain(portable.recipe.owner_prefixes.iter().flat_map(|prefix|prefix.members.iter())).collect();
   let sources:Vec<_>=self.inputs.iter().enumerate().map(|(slot,read)|{
    if let Some(operand)=operands.get(slot){
     if let RangeOperand::Owned(reference)=operand{return crate::physical_projection::ReadSource::Owned{reference:*reference,base:crate::physical_projection::PhysicalRead{locator:format!("owned-base:{}",owned_name(reference.table)),value:base_by_name(base,owned_name(reference.table))}};}
     if let Some((primary_locator,fallback_locator))=range_recipe::scoped_variable_operand(operand,keys){return ReadSource::Fallback{primary_domain:"scoped-statics".into(),primary_locator,fallback_domain:"globals".into(),fallback_locator};}
     if let Some((domain,locator))=range_recipe::named_operand(operand){return ReadSource::Named{domain:domain.into(),locator};}
    }ReadSource::Timeline(read.clone())
   }).collect();
   queries.license_named(self.recipe_key,&sources,&self.reads,receipts)?
  };
  // A producer certificate must agree with the exact ordinary linked operands,
  // including absence; an incomplete or differently scoped map cannot mint it.
  let values=queries.resolved_values(self.recipe_key,receipts)?;
  if !values.iter().copied().eq(self.inputs.iter().map(|read|read.value)){return Err("producer assignments disagree with ordinary physical observations".into());}
  self.reads.push(license);Ok(())
 }
}

/// Existing recipes read producer-updated named cells directly. No symbolic
/// lookup or invocation-summary revalidation is needed for these assignments.
pub(super) fn named_values(portable:&range_recipe::PortableRange,queries:&crate::physical_projection::Queries,receipts:&[crate::physical_projection::DomainReceipt])->Result<std::collections::HashMap<(dm_output::range_relocation::TableKind,String),u32>,String>{
 let key=crate::content_hash::compact(b"observed-physical-recipe-v1",&(&portable.recipe,&portable.strings,&portable.emitted)).ok_or("observed recipe encoding")?;
 let Some(sources)=queries.read_sources(key)else{return Ok(Default::default());};
 let values=queries.resolved_values(key,receipts)?;
 if sources.len()!=values.len(){return Err("named assignment result extent mismatch".into());}
 let mut result=std::collections::HashMap::new();
 let operands:Vec<_>=portable.recipe.sites.iter().map(|site|&site.operand).chain(portable.recipe.owner_prefixes.iter().flat_map(|prefix|prefix.members.iter())).collect();
 for(slot,(source,value))in sources.iter().zip(values).enumerate(){if matches!(source,crate::physical_projection::ReadSource::Named{..}|crate::physical_projection::ReadSource::Fallback{..}){
  let value=value.ok_or("observed physical named assignment now absent")?;
  let Some(RangeOperand::External{table,key})=operands.get(slot).copied()else{return Err("named read is not an external operand".into());};
  result.insert((*table,key.clone()),value);
 }}Ok(result)
}

pub(super) fn recipe_key(portable:&range_recipe::PortableRange)->Result<[u8;32],String>{crate::content_hash::compact(b"observed-physical-recipe-v1",&(&portable.recipe,&portable.strings,&portable.emitted)).ok_or_else(||"observed recipe encoding".into())}
/// Demand only recorded timeline roles. Named assignments have already advanced
/// their tracked producer cells; no named operand discovery/vector hydration.
pub(super) fn current_license<F>(portable:&range_recipe::PortableRange,key:[u8;32],previous:&dm_output::object_directory::ObjectWitness,image:&WireImageBuilder,index:&StringIndex,plan:&range_recipe::StringPlan,queries:&mut crate::physical_projection::Queries,receipts:&[crate::physical_projection::DomainReceipt],mut resolve:F)->Result<String,String>
where F:FnMut(&RangeOperand,&range_recipe::StringPlan)->std::io::Result<u32>{
 if previous.read_identities.len()!=7||previous.read_identities[2]!=crate::content_hash::text(key){return Err("legacy or different physical projection witness".into());}
 let sources=queries.timeline_sources(key).ok_or("indexed timeline inventory unavailable")?;
 let cursor=image.range_cursor();let base=super::output_composition::counts(cursor).ok_or("timeline allocation cursor overflow")?;
 let by_old:std::collections::HashMap<_,_>=portable.strings.iter().map(|read|(read.old,read.bytes.as_ref())).collect();
 let mut prefix_starts=Vec::with_capacity(portable.recipe.owner_prefixes.len());let mut prefix_end=portable.recipe.sites.len();
 for prefix in &portable.recipe.owner_prefixes{prefix_starts.push(prefix_end);prefix_end=prefix_end.checked_add(prefix.members.len()).ok_or("timeline prefix extent overflow")?;}
 let mut timeline=Vec::with_capacity(sources.len());
 for source in sources {
  let value=if let Some(table)=source.locator.strip_prefix("owned-base:"){Some(base_by_name(&base,table).ok_or("unknown owned base role")?)}else if let Some(slot)=source.locator.rsplit_once(":operand:").and_then(|(_,slot)|slot.parse::<usize>().ok()){
   let operand=if let Some(site)=portable.recipe.sites.get(slot){&site.operand}else{
    let group=prefix_starts.partition_point(|start|*start<=slot).checked_sub(1).ok_or("timeline site ordinal underflow")?;
    portable.recipe.owner_prefixes.get(group).and_then(|prefix|prefix.members.get(slot-prefix_starts[group])).ok_or("timeline site ordinal outside recipe")?
   };
   Some(match operand{RangeOperand::Owned(reference)=>reference.resolve(&base).ok_or("timeline owned assignment overflow")?,RangeOperand::Absent=>0xffff,_=>resolve(operand,plan).map_err(|error|error.to_string())?})
  }else if let Some(old)=source.locator.rsplit_once(":literal-before:").and_then(|(_,old)|old.parse::<u32>().ok()){
   let bytes=by_old.get(&old).ok_or("timeline literal identity missing")?;index.0.get(*bytes)?
  }else if let Some(old)=source.locator.rsplit_once(":literal-assigned:").and_then(|(_,old)|old.parse::<u32>().ok()){
   Some(*plan.assignments.get(&old).ok_or("timeline assigned literal missing")?)
  }else{return Err("unknown recorded timeline role".into());};
  timeline.push(crate::physical_projection::PhysicalRead{locator:source.locator.clone(),value});
 }
 let mut roots=previous.read_identities[..6].to_vec();
 let memberships:Vec<_>=portable.strings.iter().map(|read|index.0.get(read.bytes.as_ref()).map(|id|(read.old,id))).collect::<Result<_,String>>()?;
 roots[3]=crate::content_hash::text(crate::content_hash::compact(b"observed-before-object-membership-v1",&memberships).ok_or("timeline membership encoding")?);
 roots[4]=crate::content_hash::text(crate::content_hash::compact(b"observed-string-additions-v1",&plan.additions).ok_or("timeline additions encoding")?);
 roots[5]=crate::content_hash::text(crate::content_hash::compact(b"observed-physical-scalar-policy-v1",&vec![(cursor.header_flags&0x4000_0000)as u64]).ok_or("timeline policy encoding")?);
 queries.license_current(key,&timeline,&roots,receipts)
}

fn owned_name(table:dm_output::object_directory::OwnedTable)->&'static str{use dm_output::object_directory::OwnedTable;match table{OwnedTable::Variable=>"variables",OwnedTable::List=>"lists",OwnedTable::Procedure=>"procedures",OwnedTable::ProcedureReference=>"references",OwnedTable::Instance=>"instances"}}
fn base_by_name(base:&AllocationCounts,table:&str)->Option<u32>{Some(match table{"variables"=>base.variables,"lists"=>base.lists,"procedures"=>base.procedures,"references"=>base.references,"instances"=>base.instances,_=>return None})}
