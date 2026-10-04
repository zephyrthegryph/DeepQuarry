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
  Ok(Self{version:4,observed_license:Some(receipt_digest(&observed.reads[6]).ok_or("projection producer license invalid")?.into()),physical:None,proof:portable.proof.clone(),artifact:artifact.into(),recipe:observed.recipe_key.into(),strings:portable.strings.clone(),emitted:portable.emitted.clone(),sources:sources.to_vec(),operands,roots:observed.reads[..6].to_vec()})
 }
 pub fn set_physical(&mut self,receipt:&str)->Result<(),String>{self.physical=Some(receipt_digest(receipt).ok_or("projection physical receipt invalid")?.into());Ok(())}
 pub fn valid(&self,proof:&str,count:usize)->bool{
  matches!(self.version,3|4)&&self.physical.is_some()&&self.proof==proof&&proof.len()==64&&self.emitted.len()==count&&count<=1024&&self.roots.len()==6
   &&self.roots[0]==crate::incremental::digest(b"observed-physical-links-v2")&&self.roots[1]==proof&&self.roots[2]==crate::content_hash::text(self.recipe.into_bytes())
   &&self.sources.len()<=MAX_READS&&self.operands.len()<=MAX_READS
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
 pub fn expected_license(&self)->Option<String>{if self.version!=4{return None;}self.observed_license.map(|digest|crate::content_hash::text(digest.into_bytes()))}
 pub fn current_license<F>(&self,image:&dm_output::wire_image::WireImageBuilder,index:&StringIndex,plan:&range_recipe::StringPlan,queries:&mut Queries,receipts:&[DomainReceipt],mut resolve:F)->Result<String,String>
 where F:FnMut(&RangeOperand,&range_recipe::StringPlan)->std::io::Result<u32>{
  let key=self.recipe.into_bytes();
  let cursor=image.range_cursor();let base=output_composition::counts(cursor).ok_or("projection allocation overflow")?;
  let mut operands=HashMap::new();for(locator,operand)in &self.operands{if operands.insert(locator.as_str(),operand).is_some(){return Err("projection duplicate timeline operand".into());}}
  let mut literals=HashMap::new();for read in &self.strings{if literals.insert(read.old,read.bytes.as_ref()).is_some_and(|old|old!=read.bytes.as_ref()){return Err("projection conflicting literal".into());}}
  let base_value=|locator:&str|->Result<u32,String>{match locator.strip_prefix("owned-base:"){
   Some("variables")=>Ok(base.variables),Some("lists")=>Ok(base.lists),Some("procedures")=>Ok(base.procedures),Some("references")=>Ok(base.references),Some("instances")=>Ok(base.instances),_=>Err("projection unknown allocation role".into())}};
  let mut sources=self.sources.clone();let mut timeline=BTreeMap::<String,Option<u32>>::new();
  for source in &mut sources{match source{
   ReadSource::Owned{base:read,..}=>{read.value=Some(base_value(&read.locator)?);timeline.insert(read.locator.clone(),read.value);},
   ReadSource::Timeline(read)=>{
    read.value=if read.locator.starts_with("owned-base:"){Some(base_value(&read.locator)?)}else if let Some(operand)=operands.get(read.locator.as_str()){
     Some(match operand{RangeOperand::Owned(reference)=>reference.resolve(&base).ok_or("projection owned overflow")?,RangeOperand::Absent=>0xffff,_=>resolve(operand,plan).map_err(|e|e.to_string())?})
    }else if let Some(old)=read.locator.rsplit_once(":literal-before:").and_then(|(_,old)|old.parse::<u32>().ok()){
     index.0.get(*literals.get(&old).ok_or("projection literal missing")?).copied()
    }else if let Some(old)=read.locator.rsplit_once(":literal-assigned:").and_then(|(_,old)|old.parse::<u32>().ok()){
     Some(*plan.assignments.get(&old).ok_or("projection assigned literal missing")?)
    }else{return Err("projection unknown timeline role".into());};
    if timeline.insert(read.locator.clone(),read.value).is_some_and(|old|old!=read.value){return Err("projection conflicting timeline role".into());}
   },_=>{}
  }}
  let mut roots=self.roots.clone();let membership:Vec<_>=self.strings.iter().map(|read|(read.old,index.0.get(read.bytes.as_ref()).copied())).collect();
  roots[3]=crate::content_hash::text(crate::content_hash::compact(b"observed-before-object-membership-v1",&membership).ok_or("projection membership encoding")?);
  roots[4]=crate::content_hash::text(crate::content_hash::compact(b"observed-string-additions-v1",&plan.additions).ok_or("projection addition encoding")?);
  roots[5]=crate::content_hash::text(crate::content_hash::compact(b"observed-physical-scalar-policy-v1",&vec![(cursor.header_flags&0x4000_0000)as u64]).ok_or("projection policy encoding")?);
  if queries.has_named_recipe(key){let timeline=timeline.into_iter().map(|(locator,value)|PhysicalRead{locator,value}).collect::<Vec<_>>();queries.license_current(key,&timeline,&roots,receipts)}else{queries.license_named(key,&sources,&roots,receipts)}
 }
}

pub(super) fn receipt_digest(text:&str)->Option<[u8;32]>{
 if text.len()!=64{return None;}let mut out=[0u8;32];
 for(index,pair)in text.as_bytes().chunks_exact(2).enumerate(){let digit=|byte|match byte{b'0'..=b'9'=>Some(byte-b'0'),b'a'..=b'f'=>Some(byte-b'a'+10),_=>None};out[index]=(digit(pair[0])?<<4)|digit(pair[1])?;}Some(out)
}
