//! Ordered class-row effects over the same authenticated physical ranges.
//! These tokens certify physical write preconditions, never semantic query reuse.
use crate::{assembly::AssemblyImage,wire_image::{PhysicalRange,PhysicalRangeCursor,OwnerTarget}};
use byond_dmb::dmb::Class;
use std::io;
fn invalid(message:&'static str)->io::Error{io::Error::new(io::ErrorKind::InvalidData,message)}
/// A resolved class write installed immediately after its allocation/list range.
/// The compiler must authorize its symbolic recipe through current dependencies.
pub struct PreparedClassReplacement {class:u32,expected:Class,row:Class,end:PhysicalRangeCursor}
impl PreparedClassReplacement {
 pub fn prepare(image:&mut impl AssemblyImage,range:&PhysicalRange,class:u32,row:Class)->io::Result<Self>{
  if image.physical_range_cursor()!=Some(range.start()){return Err(invalid("class effect entry cursor mismatch"))}
  let mut expected=image.class(class as usize)?;
  for event in &range.attachments{if let OwnerTarget::Class{class:owner,slot}=event.target{if owner!=class{continue;}let field=expected.lists_and_procs.get_mut(slot as usize).ok_or_else(||invalid("class effect slot invalid"))?;if *field!=event.before{return Err(invalid("class effect owner pointer mismatch"))}*field=event.after;}}
  // Resolve the mutable destination representation before any logical append.
  image.class_mut(class as usize)?;
  Ok(Self{class,expected,row,end:range.end()})
 }
 pub fn apply(self,image:&mut impl AssemblyImage)->io::Result<()>{
  if image.physical_range_cursor()!=Some(self.end)||image.class(self.class as usize)?!=self.expected{return Err(invalid("class effect post-range witness mismatch"))}
  image.replace_class(self.class as usize,self.row)
 }
 pub fn resident_bytes(&self)->usize{std::mem::size_of::<Self>()}
}
