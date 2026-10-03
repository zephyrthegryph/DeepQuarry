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
where F:FnMut(&RangeOperand,u32)->Result<u32,String>,P:FnMut(&range_recipe::StringRead)->Option<u32>{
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
 for read in &portable.strings{let before=previous(read);memberships.push((read.old,before));inputs.push(crate::physical_projection::PhysicalRead{locator:format!("{recipe}:literal-before:{}",read.old),value:before});
  let current=value(&RangeOperand::String{key:read.old.to_string()},read.old)?;strings.push(current);inputs.push(crate::physical_projection::PhysicalRead{locator:format!("{recipe}:literal-assigned:{}",read.old),value:Some(current)});
 }
 let membership=crate::content_hash::compact(b"observed-before-object-membership-v1",&memberships).map(crate::content_hash::text).ok_or("observed membership encoding")?;
 let scalars=vec![(header_flags&0x4000_0000)as u64];
 let policy=crate::content_hash::compact(b"observed-physical-scalar-policy-v1",&scalars).map(crate::content_hash::text).ok_or("observed policy encoding")?;
 Ok(ObservedLinks{recipe_key,inputs,symbols,strings,debug,reads:vec![crate::incremental::digest(b"observed-physical-links-v1"),portable.proof.clone(),recipe,membership,addition_identity,policy],scalars})
}
pub(super) fn captured_observations(portable:&range_recipe::PortableRange,source:&dm_output::wire_image::PhysicalRange)->Result<ObservedLinks,String>{
 let start=source.start();let additions=crate::content_hash::compact(b"observed-string-additions-v1",source.strings()).map(crate::content_hash::text).ok_or("observed addition encoding")?;
 observations(portable,start.header_flags,additions,|read|((read.old as usize)<start.strings).then_some(read.old),|_,expected|Ok(expected))
}
pub(super) fn current_observations<F>(portable:&range_recipe::PortableRange,image:&WireImageBuilder,index:&StringIndex,plan:&range_recipe::StringPlan,mut resolve:F)->Result<ObservedLinks,String>
where F:FnMut(&RangeOperand,&range_recipe::StringPlan)->std::io::Result<u32>{
 let cursor=image.range_cursor();let base=AllocationCounts{strings:cursor.strings.try_into().map_err(|_|"observed string overflow")?,variables:cursor.variables.try_into().map_err(|_|"observed variable overflow")?,lists:cursor.lists.try_into().map_err(|_|"observed list overflow")?,procedures:cursor.procs.try_into().map_err(|_|"observed proc overflow")?,references:cursor.references.try_into().map_err(|_|"observed reference overflow")?,instances:cursor.instances.try_into().map_err(|_|"observed instance overflow")?};
 let additions=crate::content_hash::compact(b"observed-string-additions-v1",&plan.additions).map(crate::content_hash::text).ok_or("observed addition encoding")?;
 observations(portable,cursor.header_flags,additions,|read|index.0.get(read.bytes.as_ref()).copied(),|operand,_|match operand{RangeOperand::Owned(reference)=>reference.resolve(&base).ok_or_else(||"observed owned assignment overflow".into()),RangeOperand::Absent=>Ok(0xffff),_=>resolve(operand,plan).map_err(|error|error.to_string())})
}

impl ObservedLinks {pub fn license(&mut self,queries:&mut crate::physical_projection::Queries)->Result<(),String>{let license=queries.license(self.recipe_key,&self.inputs,&self.reads)?;self.reads.push(license);Ok(())}}
