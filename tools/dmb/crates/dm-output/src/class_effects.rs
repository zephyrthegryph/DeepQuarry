//! Ordered class-row effects over the same authenticated physical ranges.
//! These tokens certify physical write preconditions, never semantic query reuse.
use crate::{assembly::AssemblyImage,wire_image::{PhysicalRange,PhysicalRangeCursor,OwnerTarget}};
use byond_dmb::dmb::Class;
use std::io;
fn invalid(message:&'static str)->io::Error{io::Error::new(io::ErrorKind::InvalidData,message)}
/// A resolved class write installed immediately after its allocation/list range.
/// The compiler must authorize its symbolic recipe through current dependencies.
pub struct PreparedClassReplacement {class:u32,entry:Class,expected:Class,row:Class,end:PhysicalRangeCursor}
impl PreparedClassReplacement {
 pub fn prepare(image:&mut impl AssemblyImage,range:&PhysicalRange,class:u32,row:Class)->io::Result<Self>{
  if image.physical_range_cursor()!=Some(range.start()){return Err(invalid("class effect entry cursor mismatch"))}
  let entry=image.class(class as usize)?;let mut expected=entry.clone();
  for event in &range.attachments{if let OwnerTarget::Class{class:owner,slot}=event.target{if owner!=class{continue;}let field=expected.lists_and_procs.get_mut(slot as usize).ok_or_else(||invalid("class effect slot invalid"))?;if *field!=event.before{return Err(invalid("class effect owner pointer mismatch"))}*field=event.after;}}
  // Resolve the mutable destination representation before any logical append.
  image.class_mut(class as usize)?;
  Ok(Self{class,entry,expected,row,end:range.end()})
 }
 pub fn apply(self,image:&mut impl AssemblyImage)->io::Result<()>{
  if image.physical_range_cursor()!=Some(self.end)||image.class(self.class as usize)?!=self.expected{return Err(invalid("class effect post-range witness mismatch"))}
  image.replace_class(self.class as usize,self.row)
 }
 pub fn resident_bytes(&self)->usize{std::mem::size_of::<Self>()}
}

/// Ordered independent class writes coupled to one allocation-only append.
/// The current compiler dependency/readset license remains external authority.
pub struct PreparedClassGroup {append:crate::wire_image::PreparedRangeAppend,rows:Vec<PreparedClassReplacement>}
impl PreparedClassGroup {
 pub fn prepare(image:&mut crate::wire_image::WireImageBuilder,range:PhysicalRange,rows:Vec<(u32,Class)>)->io::Result<Self>{
  if !range.supports_virtual_declarations()||rows.is_empty()||rows.len()>64{return Err(invalid("class group effect bound"));}
  let mut seen=std::collections::HashSet::new();let mut writes=Vec::with_capacity(rows.len());
  for(class,row)in rows{if !seen.insert(class){return Err(invalid("class group repeats owner"));}writes.push(PreparedClassReplacement::prepare(image,&range,class,row)?);}
  let append=image.prepare_range_append(&range)?;Ok(Self{append,rows:writes})
 }
 pub fn range(&self)->&PhysicalRange{self.append.range()}
 pub fn apply(self,image:&mut crate::wire_image::WireImageBuilder)->io::Result<std::sync::Arc<PhysicalRange>>{
  // All class preconditions are checked before the first logical allocation.
  for write in &self.rows{if image.class(write.class as usize)?!=write.entry{return Err(invalid("class group current owner changed"));}}
  let range=self.append.shared_range();image.append_prepared_once(self.append)?;for write in self.rows{write.apply(image)?;}Ok(range)
 }
 pub fn charge_retained(&self,ledger:&mut crate::retained_memory::RetainedMemoryLedger){ledger.add_owned(std::mem::size_of::<Self>()+self.rows.capacity()*std::mem::size_of::<PreparedClassReplacement>());self.append.charge_retained(ledger);}
}
