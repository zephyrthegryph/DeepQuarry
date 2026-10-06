//! Optional typed facets over an exact immutable list artifact.
//! Facets describe list structure only; referenced values remain consumer reads.
use serde::{Serialize,Deserialize};
use std::io;
#[derive(Clone,Copy,Debug,Eq,PartialEq,Serialize,Deserialize)]
/// VariablePairValues preserves complete ordered variable-ID/flags pairs.
/// It describes source words only; referenced variable/string reads remain guarded.
pub enum Schema{VariablePairs,InitialValues,VariablePairValues}
impl Schema{pub(crate) fn name(self)->&'static str{match self{Self::VariablePairs=>"variable-pairs-v1",Self::InitialValues=>"initial-values-v1",Self::VariablePairValues=>"variable-pair-values-v1"}}}
pub(crate) const MAX_WORDS:usize=65535;
pub(crate) const MAX_BYTES:usize=1024*1024;
#[derive(Serialize,Deserialize)]
pub(crate) struct Facet{pub version:u8,pub schema:Schema,pub words:usize,#[serde(deserialize_with="bounded_rows")] pub rows:Vec<[u32;2]>}
fn bounded_rows<'de,D:serde::Deserializer<'de>>(d:D)->Result<Vec<[u32;2]>,D::Error>{
 struct Rows;impl<'de> serde::de::Visitor<'de> for Rows{type Value=Vec<[u32;2]>;fn expecting(&self,f:&mut std::fmt::Formatter)->std::fmt::Result{write!(f,"bounded list projection")}
 fn visit_seq<A:serde::de::SeqAccess<'de>>(self,mut seq:A)->Result<Self::Value,A::Error>{let mut rows=Vec::new();while let Some(row)=seq.next_element()?{if rows.len()>=MAX_WORDS{return Err(serde::de::Error::custom("list projection row bound"));}rows.push(row);}Ok(rows)}}d.deserialize_seq(Rows)
}
pub fn derive(words:&[u32],schema:Schema)->io::Result<Vec<[u32;2]>>{
 if words.len()>MAX_WORDS{return Err(io::Error::new(io::ErrorKind::InvalidData,"list projection extent bound"));}
 let mut rows=Vec::new();match schema{
 Schema::VariablePairs=>{if words.len()%2!=0{return Err(io::Error::new(io::ErrorKind::InvalidData,"malformed declaration pairs"));}for(ordinal,pair)in words.chunks_exact(2).enumerate(){rows.push([pair[0],ordinal as u32]);}},
 Schema::VariablePairValues=>{if words.len()%2!=0{return Err(io::Error::new(io::ErrorKind::InvalidData,"malformed declaration pairs"));}rows.extend(words.chunks_exact(2).map(|pair|[pair[0],pair[1]]));},
 Schema::InitialValues=>{let mut at=0;while at<words.len(){let(_,size)=byond_dmb::operands::Value::decode(&words[at+1..]).map_err(|error|io::Error::other(format!("malformed initial value: {error:?}")))?;rows.push([words[at],at as u32]);at=at.checked_add(size+1).ok_or_else(||io::Error::other("list projection extent overflow"))?;}if at!=words.len(){return Err(io::Error::other("list projection coverage mismatch"));}}
 }Ok(rows)
}
impl Facet{pub(crate) fn validate(&self,schema:Schema,words:usize)->io::Result<()>{
 if self.version!=1||self.schema!=schema||self.words!=words||words>MAX_WORDS||self.rows.len()>words{return Err(io::Error::other("list projection shape mismatch"));}
 match schema{Schema::VariablePairValues=>{if words%2!=0||self.rows.len()!=words/2{return Err(io::Error::other("list projection pair coverage mismatch"));}},Schema::VariablePairs=>{if words%2!=0||self.rows.len()!=words/2||self.rows.iter().enumerate().any(|(at,row)|row[1]as usize!=at){return Err(io::Error::other("list projection pair ordinal mismatch"));}},Schema::InitialValues=>{if (words==0)!=self.rows.is_empty()||self.rows.first().is_some_and(|row|row[1]!=0)||self.rows.iter().any(|row|row[1]as usize>=words)||self.rows.len()>words/3||self.rows.windows(2).any(|pair|pair[0][1]>=pair[1][1]||!matches!(pair[1][1]-pair[0][1],3|4))||self.rows.last().is_some_and(|row|!matches!(words-row[1]as usize,3|4)){return Err(io::Error::other("list projection value ordinal mismatch"));}}}Ok(())
}}

impl Facet {
 /// Compose only independently complete grammar segments; otherwise the caller
 /// must authenticate and derive the complete rendered list.
 pub(crate) fn extend(&self,prefix:&[u32],suffix:&[u32])->io::Result<Option<Self>> {
  self.validate(self.schema,self.words)?;
  let words=prefix.len().checked_add(self.words).and_then(|n|n.checked_add(suffix.len())).filter(|n|*n<=MAX_WORDS).ok_or_else(||io::Error::other("extended facet extent bound"))?;
  let (Ok(mut before),Ok(after))=(derive(prefix,self.schema),derive(suffix,self.schema)) else{return Ok(None)};
  let shift=|n:usize|match self.schema{Schema::VariablePairs=>n/2,Schema::InitialValues=>n,Schema::VariablePairValues=>0};
  before.reserve(self.rows.len()+after.len());
  before.extend(self.rows.iter().map(|row|[row[0],row[1]+shift(prefix.len()) as u32]));
  before.extend(after.into_iter().map(|row|[row[0],row[1]+shift(prefix.len()+self.words) as u32]));
  let value=Self{version:1,schema:self.schema,words,rows:before};value.validate(self.schema,words)?;Ok(Some(value))
 }
}
