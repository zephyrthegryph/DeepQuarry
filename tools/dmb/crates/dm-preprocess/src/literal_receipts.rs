//! Exact emitted-byte receipts minted by the real terminal recipe producer.
//! Source digests and recipe ordinals alone never authorize literal reuse.
use super::*;
const LIMIT:usize=16*1024*1024;
#[derive(Clone,Debug,Eq,PartialEq,Serialize,Deserialize)]
pub(super) struct LiteralReceipt{pub unit:usize,pub start:usize,pub end:usize,pub digest:[u8;32]}
#[derive(Clone,Eq,PartialEq,Ord,PartialOrd)]
struct UnitKey{path:PathBuf,bytes:usize,digest:[u8;32]}
pub(super) struct Produced{units:BTreeMap<UnitKey,Arc<[(usize,usize,[u8;32])]>>}
impl Produced{pub(super) fn owner(&self,path:&Path,bytes:usize,digest:[u8;32])->Option<Arc<[(usize,usize,[u8;32])]>>{self.units.get(&UnitKey{path:path.to_path_buf(),bytes,digest}).cloned()}}
pub(super) fn replay_ranges(rows:&[(usize,usize,[u8;32])],bytes:usize,base:usize,output:&mut BTreeMap<(usize,usize),[u8;32]>){
 if output.contains_key(&(usize::MAX,usize::MAX)){return;}
 for &(start,end,digest)in rows{if start>=end||end>bytes{continue;}let Some(start)=base.checked_add(start)else{continue;};let Some(end)=base.checked_add(end)else{continue;};if output.len().saturating_mul(128)>=LIMIT{return;}
 if output.get(&(start,end)).is_some_and(|value|*value!=digest){output.clear();output.insert((usize::MAX,usize::MAX),[0;32]);return;}output.insert((start,end),digest);}
}
impl CachedUnit{
 pub(super) fn with_literal_receipts(&self,produced:&Produced)->Option<Self>{
  let mut receipts=Vec::new();
  for(unit_id,(unit,digest))in self.units.iter().zip(&self.unit_digests).enumerate(){let key=UnitKey{path:unit.path.clone(),bytes:unit.output_span.end.checked_sub(unit.output_span.start)?,digest:*digest};if let Some(rows)=produced.units.get(&key){for &(start,end,digest)in rows.iter(){receipts.push(LiteralReceipt{unit:unit_id,start:start.checked_add(unit.output_span.start)?,end:end.checked_add(unit.output_span.start)?,digest});}}}
  receipts.sort_by_key(|row|(row.start,row.end,row.unit));receipts.dedup();if receipts.len()*std::mem::size_of::<LiteralReceipt>()>LIMIT||receipts.as_slice()==self.literal_receipts.as_ref(){return None;}
  let mut value=self.clone();value.literal_receipts=receipts.into();Some(value)
 }
}
pub(super) fn replay(entry:&CachedUnit,base:usize,output:&mut BTreeMap<(usize,usize),[u8;32]>){
 if output.contains_key(&(usize::MAX,usize::MAX)){return;}
 for receipt in entry.literal_receipts.iter(){let Some(unit)=entry.units.get(receipt.unit)else{continue;};if receipt.start>=receipt.end||receipt.start<unit.output_span.start||receipt.end>unit.output_span.end{continue;}
  let Some(start)=base.checked_add(receipt.start)else{continue;};let Some(end)=base.checked_add(receipt.end)else{continue;};if output.len().saturating_mul(128)>=LIMIT{return;}
  if output.get(&(start,end)).is_some_and(|digest|*digest!=receipt.digest){output.clear();output.insert((usize::MAX,usize::MAX),[0;32]);return;}output.insert((start,end),receipt.digest);
 }
}
pub(super) fn mint(cache:&mut PreprocessCache,project:&PreprocessedProject,identity:&SourceSemanticIdentity,directory:&Path){
 let mut produced=Produced{units:BTreeMap::new()};let mut charge=0usize;
 for(index,(unit,recipe))in project.units.iter().zip(&identity.recipes).enumerate(){let Some(digest)=project.unit_digests.get(index)else{continue;};if !project.unit_digest_validity.get(index).copied().unwrap_or(false){continue;}
  let Some(bytes)=unit.output_span.end.checked_sub(unit.output_span.start)else{continue;};let mut rows=Vec::new();for part in &recipe.parts{if let emission_identity::EmissionPart::Literal{span,digest}=part{if span.start<unit.output_span.start||span.end>unit.output_span.end{return;}rows.push((span.start-unit.output_span.start,span.end-unit.output_span.start,*digest));}}
  let key=UnitKey{path:unit.path.strip_prefix(directory).unwrap_or(&unit.path).to_path_buf(),bytes,digest:*digest};charge=charge.saturating_add(rows.capacity()*std::mem::size_of::<(usize,usize,[u8;32])>()+key.path.as_os_str().len()*2+256);if charge>LIMIT{break;}produced.units.entry(key).or_insert_with(||rows.into());
 }
 for(path,entries)in &mut cache.entries{for entry in entries.iter_mut(){if let Some(value)=entry.with_literal_receipts(&produced){let old=entry.resident_bytes();let new=value.resident_bytes();if cache.resident_bytes.saturating_sub(old).saturating_add(new)>MAX_CACHE_RESIDENT_BYTES{continue;}cache.resident_bytes=cache.resident_bytes.saturating_sub(old).saturating_add(new);*entry=value;cache.dirty.insert(path.clone());}}}
 cache.ordered_blocks.refresh_literals(&produced);cache.transitions.refresh_literals(&produced);
}
