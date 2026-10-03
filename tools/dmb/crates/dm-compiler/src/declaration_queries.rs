//! Current logical declaration inputs over the authoritative typed read path.
//! These receipts describe observed facts, never historical output authority.
use byond_dmb::dmb::{Class,ClassReferenceSite};
use serde::Serialize;
fn serialize_root<S:serde::Serializer>(root:&[u8;32],serializer:S)->Result<S::Ok,S::Error>{serializer.serialize_bytes(root)}
#[derive(Clone,Serialize)]
pub(super) struct ClassFact {pub site:ClassReferenceSite,#[serde(serialize_with="serialize_root")] pub root:[u8;32]}
#[derive(Clone,Serialize)]
pub(super) struct LogicalClassInput {#[serde(serialize_with="serialize_root")] pub scalar_root:[u8;32],pub references:Vec<ClassFact>,#[serde(serialize_with="serialize_root")] pub ancestry_root:[u8;32],#[serde(serialize_with="serialize_root")] pub root:[u8;32]}
struct Bytes<'a>(&'a [u8]);
impl Serialize for Bytes<'_>{fn serialize<S:serde::Serializer>(&self,serializer:S)->Result<S::Ok,S::Error>{serializer.serialize_bytes(self.0)}}
impl LogicalClassInput {
 pub fn identity(&self)->String{crate::content_hash::text(self.root)}
 /// Each reference receipt has already consumed its complete typed current
 /// value/list/binding witness. The neutral class retains all nonreference
 /// scalars; the ordered ancestry receipt retains current name/text policy.
 pub fn observe(neutral:&Class,references:&[(ClassReferenceSite,Vec<u8>)],ancestry:&[(Vec<u8>,bool)])->Option<Self>{
  if references.len()!=ClassReferenceSite::ALL.len()||ancestry.len()>256{return None;}
  let scalar_root=crate::content_hash::compact(b"declaration-class-scalars-v1",neutral)?;
  let references:Vec<_>=references.iter().map(|(site,value)|Some(ClassFact{site:*site,root:crate::content_hash::compact(b"declaration-class-fact-v1",&(*site,Bytes(value)))?})).collect::<Option<_>>()?;
  if references.iter().zip(ClassReferenceSite::ALL).any(|(fact,site)|fact.site!=site){return None;}
  let ancestry_root=crate::content_hash::compact(b"declaration-current-ancestry-policy-v1",ancestry)?;
  let root=crate::content_hash::compact(b"declaration-logical-class-input-v1",&(Bytes(&scalar_root),&references,Bytes(&ancestry_root)))?;
  Some(Self{scalar_root,references,ancestry_root,root})
 }
}
