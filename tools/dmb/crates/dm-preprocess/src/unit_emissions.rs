//! Canonical producer outputs. Flat compatibility checksums are independent.
use super::*;
#[derive(Clone,Debug,Serialize,Deserialize)]
pub(super) struct UnitEmission{pub recipe:Arc<emission_identity::EmissionRecipe>,pub digest:[u8;32]}
#[derive(Default)]
pub(super) struct Emissions{pub recipes:Vec<Arc<emission_identity::EmissionRecipe>>,pub digests:Vec<[u8;32]>,pub literal_hits:std::cell::Cell<usize>,pub hashed_bytes:std::cell::Cell<usize>}
pub(super) fn relocated(recipe:&emission_identity::EmissionRecipe,bytes:isize,units:isize)->Option<Arc<emission_identity::EmissionRecipe>>{
 let mut recipe=recipe.clone();for part in &mut recipe.parts{match part{emission_identity::EmissionPart::Literal{span,..}=>{span.start=span.start.checked_add_signed(bytes)?;span.end=span.end.checked_add_signed(bytes)?;},emission_identity::EmissionPart::Child{unit}=>*unit=unit.checked_add_signed(units)?}}Some(Arc::new(recipe))
}
impl UnitEmission{pub fn bytes(&self)->usize{self.recipe.key.len()+self.recipe.parts.capacity()*std::mem::size_of::<emission_identity::EmissionPart>()+128}}
impl CachedUnit{
 pub(super) fn valid_emissions(&self)->bool{
  if self.unit_emissions.len()!=self.units.len()||self.unit_digests.len()!=self.units.len()||self.unit_flat_validity.len()!=self.units.len()||self.output_extent>MAX_CACHE_RESIDENT_BYTES{return false;}
  let Some(root)=&self.output_emission else{return false;};
  let project=PreprocessedProject{units:self.units.clone(),unit_parents:self.unit_parents.clone(),..Default::default()};
  SourceSemanticIdentity::from_producer_recipes(&project,self.output_extent,self.unit_emissions.iter().map(|value|Arc::clone(&value.recipe)).collect(),Arc::clone(&root.recipe)).is_ok_and(|identity|identity.root==root.digest&&identity.units.iter().zip(&self.unit_emissions).all(|(digest,value)|*digest==value.digest))
 }
 pub(super) fn valid_emitted_text(&self)->bool{
  self.valid_emissions()&&self.output_text.len()==self.output_extent&&self.units.iter().zip(&self.unit_digests).zip(&self.unit_flat_validity).all(|((unit,digest),valid)|!valid||self.output_text.get(unit.output_span.start..unit.output_span.end).is_some_and(|text|<[u8;32]>::from(Sha256::digest(text.as_bytes()))==*digest))&&self.unit_emissions.iter().chain(self.output_emission.iter()).all(|value|value.recipe.parts.iter().all(|part|match part{emission_identity::EmissionPart::Child{..}=>true,emission_identity::EmissionPart::Literal{span,digest}=>self.output_text.get(span.start..span.end).is_some_and(|text|<[u8;32]>::from(Sha256::digest(text.as_bytes()))==*digest)}))
 }
}
impl<P:SourceProvider> Context<'_,P>{
 pub(super) fn compose_emission(&self,key:String,span:Span,children:&[(usize,Span)])->Result<UnitEmission,String>{
  let(recipe,digest)=SourceSemanticIdentity::compose_unit_recipe(key,span,children,&self.emissions.digests,|span|{if let Some(digest)=self.literal_receipts.get(&(span.start,span.end)){self.emissions.literal_hits.set(self.emissions.literal_hits.get()+1);Ok(*digest)}else{self.emissions.hashed_bytes.set(self.emissions.hashed_bytes.get().saturating_add(span.end-span.start));self.expanded.digest(span.start,span.end)}})?;
  Ok(UnitEmission{recipe:Arc::new(recipe),digest})
 }
 pub(super) fn capture_emissions(&self,checkpoint:ordered_blocks::Checkpoint,end:usize)->Option<(Vec<UnitEmission>,UnitEmission)>{
  let bytes=-isize::try_from(checkpoint.bytes).ok()?;let units=-isize::try_from(checkpoint.units).ok()?;
  let rows=self.emissions.recipes[checkpoint.units..].iter().zip(&self.emissions.digests[checkpoint.units..]).map(|(recipe,digest)|Some(UnitEmission{recipe:relocated(recipe,bytes,units)?,digest:*digest})).collect::<Option<Vec<_>>>()?;
  let children=self.output.units.iter().enumerate().skip(checkpoint.units).filter(|(index,_)|self.output.unit_parents[*index].is_none()).map(|(index,unit)|(index,unit.output_span)).collect::<Vec<_>>();
  let output=self.compose_emission("<expansion-effects>".into(),Span::new(checkpoint.bytes,end),&children).ok()?;
  Some((rows,UnitEmission{recipe:relocated(&output.recipe,bytes,units)?,digest:output.digest}))
 }
}
