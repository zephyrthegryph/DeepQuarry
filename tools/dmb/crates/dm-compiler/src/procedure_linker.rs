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
