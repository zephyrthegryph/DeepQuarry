//! Addressed projection inputs minted by the ordinary portable recipe producer.
//! This is a consumed result projection, never an independent semantic cache.
use super::*;
use serde::{Serialize,Deserialize};
use crate::physical_projection::{ReadSource,PhysicalRead,Queries,DomainReceipt};
use dm_output::range_relocation::RangeOperand;
use dm_output::object_directory::{ObjectWitness,OwnedReference};

const MAX_READS:usize=16384;
#[derive(Clone,Serialize,Deserialize)]
pub(super) struct Descriptor {
 pub version:u8,pub proof:String,pub artifact:dm_store::Digest256,pub recipe:dm_store::Digest256,
 #[serde(default)]pub physical:Option<dm_store::Digest256>,
 #[serde(deserialize_with="range_recipe::bounded_vec::<_,_,65536>")]
 pub strings:Vec<range_recipe::StringRead>,
 #[serde(deserialize_with="range_recipe::bounded_vec::<_,_,1024>")]
 pub emitted:Vec<OwnedReference>,
 #[serde(deserialize_with="range_recipe::bounded_vec::<_,_,16384>")]
 sources:Vec<ReadSource>,
 #[serde(deserialize_with="range_recipe::bounded_vec::<_,_,16384>")]
 operands:Vec<(String,RangeOperand)>,
 #[serde(deserialize_with="range_recipe::bounded_vec::<_,_,6>")]
 roots:Vec<String>,
 // Minted with the exact ordinary tracked observation inventory; older descriptors lack this authority.
 #[serde(default)] observed_license:Option<dm_store::Digest256>,
}
impl Descriptor {
 pub fn locator(proof:&str)->String{crate::incremental::digest(format!("portable-projection-v1:{proof}").as_bytes())}
 pub fn capture(portable:&range_recipe::PortableRange,artifact:&str,observed:&procedure_linker::ObservedLinks,queries:&Queries)->Result<Self,String>{
  let artifact=receipt_digest(artifact).ok_or("projection artifact receipt invalid")?;
  let sources=queries.read_sources(observed.recipe_key).ok_or("projection producer inventory missing")?;
  if sources.len()>MAX_READS||observed.reads.len()!=7{return Err("projection descriptor producer extent".into());}
  let all:Vec<_>=portable.recipe.sites.iter().map(|site|&site.operand).chain(portable.recipe.owner_prefixes.iter().flat_map(|prefix|prefix.members.iter())).collect();
  let mut operands=Vec::new();
  for source in sources{if let ReadSource::Timeline(read)=source{if let Some(slot)=read.locator.rsplit_once(":operand:").and_then(|(_,slot)|slot.parse::<usize>().ok()){
   operands.push((read.locator.clone(),(**all.get(slot).ok_or("projection producer operand outside recipe")?).clone()));
  }}}
  operands.sort_unstable_by(|a,b|a.0.cmp(&b.0));
  Ok(Self{version:5,observed_license:Some(receipt_digest(&observed.reads[6]).ok_or("projection producer license invalid")?.into()),physical:None,proof:portable.proof.clone(),artifact:artifact.into(),recipe:observed.recipe_key.into(),strings:portable.strings.clone(),emitted:portable.emitted.clone(),sources:sources.to_vec(),operands,roots:observed.reads[..6].to_vec()})
 }
 pub fn set_physical(&mut self,receipt:&str)->Result<(),String>{self.physical=Some(receipt_digest(receipt).ok_or("projection physical receipt invalid")?.into());Ok(())}
 pub fn valid(&self,proof:&str,count:usize)->bool{
  matches!(self.version,3|4|5)&&self.physical.is_some()&&self.proof==proof&&proof.len()==64&&self.emitted.len()==count&&count<=1024&&self.roots.len()==6
   &&self.roots[0]==crate::incremental::digest(b"observed-physical-links-v2")&&self.roots[1]==proof&&self.roots[2]==crate::content_hash::text(self.recipe.into_bytes())
   &&self.sources.len()<=MAX_READS&&self.operands.len()<=MAX_READS&&(self.version<5||self.operands.windows(2).all(|pair|pair[0].0<pair[1].0))
 }
 pub fn license<F>(&self,previous:&ObjectWitness,image:&dm_output::wire_image::WireImageBuilder,index:&StringIndex,plan:&range_recipe::StringPlan,queries:&mut Queries,receipts:&[DomainReceipt],resolve:F)->Result<String,String>
 where F:FnMut(&RangeOperand,&range_recipe::StringPlan)->std::io::Result<u32>{
  if previous.read_identities.len()!=7||previous.read_identities[2]!=self.roots[2]{return Err("projection descriptor linked recipe mismatch".into());}
  self.current_license(image,index,plan,queries,receipts,resolve)
 }
 /// Covers every recorded role, including current authored-prefix procedure IDs.
 /// The descriptor is authenticated by its pinned source/physical closure before use.
 /// The saved composition row and descriptor must own the same exact encoded physical program, not merely equal operand roles.
 pub fn binds_physical(&self,pages:&dm_output::object_directory::ObjectPages)->bool{
  let Some(receipt)=self.physical else{return false;};let digest=crate::content_hash::text(receipt.into_bytes());
  pages.typed_manifests.iter().filter(|(kind,_)|kind=="physical-range-v1").map(|(_,name)|name).eq(std::iter::once(&digest))
 }
 pub fn expected_license(&self)->Option<String>{if !matches!(self.version,4|5){return None;}self.observed_license.map(|digest|crate::content_hash::text(digest.into_bytes()))}
 pub fn current_license<F>(&self,image:&dm_output::wire_image::WireImageBuilder,index:&StringIndex,plan:&range_recipe::StringPlan,queries:&mut Queries,receipts:&[DomainReceipt],mut resolve:F)->Result<String,String>
 where F:FnMut(&RangeOperand,&range_recipe::StringPlan)->std::io::Result<u32>{
  let current_lookup=image.string_lookup_view().map_err(|error|error.to_string())?;
  if current_lookup.identity()!=index.0.identity(){return Err("projection string lookup does not match current image".into());}
  self.current_license_at(image.range_cursor(),Some(current_lookup.identity()),|bytes|index.0.get(bytes),plan,queries,receipts,resolve)
 }
 /// Ordered subtree preview uses the same current recorder at its exact virtual entry.
 pub fn current_license_at<F,L>(&self,cursor:dm_output::wire_image::PhysicalRangeCursor,lookup_identity:Option<[u8;32]>,mut lookup:L,plan:&range_recipe::StringPlan,queries:&mut Queries,receipts:&[DomainReceipt],mut resolve:F)->Result<String,String>
 where F:FnMut(&RangeOperand,&range_recipe::StringPlan)->std::io::Result<u32>,L:FnMut(&[u8])->Result<Option<u32>,String>{
  let key=self.recipe.into_bytes();
  let base=output_composition::counts(cursor).ok_or("projection allocation overflow")?;
  let before=plan.before_membership(&self.strings,cursor.strings,lookup_identity)?;
  // Legacy descriptors retain their original unsorted metadata validation.
  let mut legacy_operands=HashMap::new();if self.version<5{for(locator,operand)in &self.operands{if legacy_operands.insert(locator.as_str(),operand).is_some(){return Err("projection duplicate timeline operand".into());}}}
  let mut legacy_literals=HashMap::new();if before.is_none(){for read in &self.strings{if legacy_literals.insert(read.old,read.bytes.as_ref()).is_some_and(|old|old!=read.bytes.as_ref()){return Err("projection conflicting literal".into());}}}
  let operand=|locator:&str|if self.version>=5{self.operands.binary_search_by(|row|row.0.as_str().cmp(locator)).ok().map(|slot|&self.operands[slot].1)}else{legacy_operands.get(locator).copied()};
  let base_value=|locator:&str|->Result<u32,String>{match locator.strip_prefix("owned-base:"){
   Some("variables")=>Ok(base.variables),Some("lists")=>Ok(base.lists),Some("procedures")=>Ok(base.procedures),Some("references")=>Ok(base.references),Some("instances")=>Ok(base.instances),_=>Err("projection unknown allocation role".into())}};
  let mut value=|read:&PhysicalRead|->Result<Option<u32>,String>{
    if read.locator.starts_with("owned-base:"){Ok(Some(base_value(&read.locator)?))}else if let Some(operand)=operand(&read.locator){
     Ok(Some(match operand{RangeOperand::Owned(reference)=>reference.resolve(&base).ok_or("projection owned overflow")?,RangeOperand::Absent=>0xffff,_=>resolve(operand,plan).map_err(|e|e.to_string())?}))
    }else if let Some(old)=read.locator.rsplit_once(":literal-before:").and_then(|(_,old)|old.parse::<u32>().ok()){
     match before{Some(before)=>before.get(&old).copied().ok_or_else(||"projection before membership missing".into()),None=>lookup(*legacy_literals.get(&old).ok_or("projection literal missing")?)}
    }else if let Some(old)=read.locator.rsplit_once(":literal-assigned:").and_then(|(_,old)|old.parse::<u32>().ok()){
     Ok(Some(*plan.assignments.get(&old).ok_or("projection assigned literal missing")?))
    }else{Err("projection unknown timeline role".into())}
  };
  let registered=queries.has_named_recipe(key);let mut sources=None;let mut recorded_values=None;
  if registered{
   recorded_values=Some(queries.timeline_sources(key).ok_or("projection recorded timeline missing")?.iter()
    .map(&mut value).collect::<Result<Vec<_>,String>>()?);
  }else{
   let mut timeline=BTreeMap::<String,Option<u32>>::new();
   let mut initial=self.sources.clone();for source in &mut initial{match source{
    ReadSource::Owned{base:read,..}=>{read.value=Some(base_value(&read.locator)?);timeline.insert(read.locator.clone(),read.value);},
    ReadSource::Timeline(read)=>{read.value=value(read)?;if timeline.insert(read.locator.clone(),read.value).is_some_and(|old|old!=read.value){return Err("projection conflicting timeline role".into());}},_=>{}
   }}sources=Some(initial);
  }
  drop(value);
  let mut roots=self.roots.clone();let membership:Vec<_>=self.strings.iter().map(|read|{let id=match before{Some(before)=>before.get(&read.old).copied().ok_or_else(||"projection membership missing".to_owned()),None=>lookup(read.bytes.as_ref())}?;Ok((read.old,id))}).collect::<Result<_,String>>()?;
  roots[3]=crate::content_hash::text(crate::content_hash::compact(b"observed-before-object-membership-v1",&membership).ok_or("projection membership encoding")?);
  roots[4]=crate::content_hash::text(crate::content_hash::compact(b"observed-string-additions-v1",&plan.additions).ok_or("projection addition encoding")?);
  roots[5]=crate::content_hash::text(crate::content_hash::compact(b"observed-physical-scalar-policy-v1",&vec![(cursor.header_flags&0x4000_0000)as u64]).ok_or("projection policy encoding")?);
  if registered{queries.license_recorded_current(key,recorded_values.as_deref().ok_or("projection recorded values missing")?,&roots,receipts)}else{queries.license_named(key,sources.as_deref().ok_or("projection initial inventory missing")?,&roots,receipts)}
 }
}

pub(super) fn receipt_digest(text:&str)->Option<[u8;32]>{
 if text.len()!=64{return None;}let mut out=[0u8;32];
 for(index,pair)in text.as_bytes().chunks_exact(2).enumerate(){let digit=|byte|match byte{b'0'..=b'9'=>Some(byte-b'0'),b'a'..=b'f'=>Some(byte-b'a'+10),_=>None};out[index]=(digit(pair[0])?<<4)|digit(pair[1])?;}Some(out)
}

/// A demand-only adapter over the same authenticated descriptor and tracked license.
/// Failure is a normal full-witness fallback; no compact shape authorizes reuse.
pub(super) fn certify_child<F>(fragments:&procedure_fragments::ProcedureFragments,locator:&dm_output::composition_directory::ObjectLocator,capture:&ProcedureRangeCapture,row:&procedure_fragments::ProcedureRange,lookup:&persistent_strings::LiteralLookup,actual_cursor:dm_output::wire_image::PhysicalRangeCursor,queries:&mut Queries,receipts:&[DomainReceipt],resolve:F)->Result<bool,String>
where F:FnMut(&RangeOperand,&range_recipe::StringPlan)->std::io::Result<u32>{
 if locator.is_legacy_inline()||locator.pages.physical_manifest!=row.proof||output_composition::counts(capture.cursor).as_ref()!=Some(&locator.start)||output_composition::counts(row.physical.end()).as_ref()!=Some(&locator.end)||row.physical.relocation_identity().map_err(|error|error.to_string())?!=locator.recipe_identity{return Ok(false);}
 let Some((_,name))=locator.pages.typed_manifests.iter().find(|(kind,_)|kind=="projection-input-v3")else{return Ok(false);};
 let key=fragments.projection_descriptor_key(name)?;let Some((descriptor,_pin))=fragments.read_projection_descriptor(&key)?else{return Ok(false);};
 let Some(semantic)=capture.semantic_override.as_deref()else{return Ok(false);};let proof=range_recipe::proof(semantic,&capture.debug).ok_or("subtree current symbolic proof")?;
 if !descriptor.valid(&proof,capture.end-capture.start)||!descriptor.binds_physical(&locator.pages){return Ok(false);}
 // Earlier subtree pointer effects are not visible in the entry image. Without a virtual owner-prefix view, this role must retain the full-witness fallback.
 if capture.cursor!=actual_cursor&&descriptor.operands.iter().any(|(_,operand)|range_recipe::needs_virtual_owner_image(operand)){return Ok(false);}
 let Some(expected)=descriptor.expected_license()else{return Ok(false);};
 let mut plan=range_recipe::plan_strings_with_lookup(&descriptor.strings,capture.cursor.strings,|bytes|lookup.get(bytes))?;plan.bind_lookup(lookup.identity());
 let license=descriptor.current_license_at(capture.cursor,Some(lookup.identity()),|bytes|lookup.get(bytes),&plan,queries,receipts,resolve)?;
 if license!=expected{return Ok(false);}
 let base=output_composition::counts(capture.cursor).ok_or("subtree current allocation overflow")?;
 Ok(descriptor.emitted.iter().map(|reference|reference.resolve(&base).map(|id|id as usize)).eq(row.emitted.iter().copied().map(Some)))
}
