//! Content addressed ordered source partitions. This planner does not license
//! expansion replay: current macro reads and source-origin effects still do.
//!
//! A block's payload key excludes its position. Identical payloads share that
//! key, while their deterministic occurrence ordinal distinguishes current
//! manifest sites. Occurrence ordinals are never semantic dependency inputs.
use super::LogicalLine;
use sha2::{Digest,Sha256};
use std::{collections::BTreeMap,ops::Range};

const MIN_LINES:usize=4;
const MAX_LINES:usize=64;
const METADATA_LIMIT:usize=8*1024*1024;

#[derive(Clone,Debug,Eq,PartialEq)]
pub(super) struct Block {
 pub logical:Range<usize>,
 /// Zero based physical line offset within the current source.
 pub physical_start:usize,
 pub source_lines:usize,
 pub payload:[u8;32],
 pub occurrence:u32,
}

/// A local content anchor resynchronizes after an insertion without using the
/// preceding block ordinal. The hard bound handles repetitive/no-anchor text.
/// The minimum bound limits tiny partitions around common repeated directives.
pub(super) fn plan(lines:&[LogicalLine])->Result<Vec<Block>,String>{
 let mut blocks=Vec::new();let mut occurrences=BTreeMap::<[u8;32],u32>::new();
 let mut first=0usize;let mut physical=0usize;let mut metadata=0usize;
 while first<lines.len(){
  let limit=first.saturating_add(MAX_LINES).min(lines.len());
  let mut end=limit;
  for ordinal in first.saturating_add(MIN_LINES).min(limit)..limit{
   let anchor=u64::from_le_bytes(lines[ordinal-1].identity[..8].try_into().expect("digest width"));
   if anchor&15==0{end=ordinal;break;}
  }
  let mut hash=Sha256::new();hash.update(b"ordered-program-fragment-v1");
  let mut count=0usize;
  for line in &lines[first..end]{
   hash.update(line.identity);
   count=count.checked_add(line.source_lines).ok_or("stable block physical extent overflow")?;
  }
  let payload:[u8;32]=hash.finalize().into();
  // Charge both the retained block and optional duplicate-address index, with
  // conservative vector growth/node overhead. Fallback selection owns this
  // bounded planner result; no hidden cache survives the current source plan.
  metadata=metadata.saturating_add(2*std::mem::size_of::<Block>());
  if !occurrences.contains_key(&payload){metadata=metadata.saturating_add(160);}
  if blocks.len()>=65536||metadata>METADATA_LIMIT{return Err("stable block metadata admission bound".into());}
  let next=occurrences.entry(payload).or_default();let occurrence=*next;
  *next=next.checked_add(1).ok_or("stable block occurrence overflow")?;
  blocks.push(Block{logical:first..end,physical_start:physical,source_lines:count,payload,occurrence});
  physical=physical.checked_add(count).ok_or("stable block physical offset overflow")?;
  first=end;
 }
 Ok(blocks)
}
