//! Bounded generation-local ancestry projection from actual class producers.
use crate::{typed_table::{PrefixLicense,RowChangeCheckpoint},wire_image::WireImageBuilder};
use crate::retained_memory::{AllocationAccount,AllocationReservation};
use std::{io,sync::Arc};
const NONE:u32=u32::MAX;
const LIMIT:usize=8*1024*1024;
const PATHS:[&[u8];9]=[b"/atom",b"/mob",b"/area",b"/client",b"/datum",b"/obj",b"/turf",b"/image",b"/mutable_appearance"];
#[derive(Clone,Copy)]
struct Node {parent:u32,path:u32,own:u16,result:u16,loaded:bool,valid:bool,child:u32,next:u32,previous:u32,stamp:u64,invalidation_stamp:u64,position:usize}
impl Default for Node{fn default()->Self{Self{parent:NONE,path:NONE,own:0,result:0,loaded:false,valid:false,child:NONE,next:NONE,previous:NONE,stamp:0,invalidation_stamp:0,position:0}}}
#[derive(Default)]
pub(crate) struct InheritanceLookup {nodes:Vec<Node>,count:usize,checkpoint:Option<RowChangeCheckpoint>,strings:Option<PrefixLicense>,stamp:u64,invalidation_epoch:u64,dangling:bool,account:Arc<AllocationAccount>,lease:Option<AllocationReservation>}
impl InheritanceLookup {
 pub(crate) fn retained_bytes(&self)->usize{self.account.live_bytes()}
 pub(crate) fn charge(&self,ledger:&mut crate::retained_memory::RetainedMemoryLedger){self.account.charge(ledger);}
 fn clear(&mut self){self.nodes=Vec::new();self.lease=None;self.checkpoint=None;self.strings=None;self.count=0;self.dangling=false;}
 fn stamp(&mut self)->u64{if self.stamp==u64::MAX{for node in &mut self.nodes{node.stamp=0;}self.stamp=0;}self.stamp+=1;self.stamp}
 fn invalidate(&mut self,origin:usize){if self.invalidation_epoch==u64::MAX{for node in &mut self.nodes{node.invalidation_stamp=0;}self.invalidation_epoch=0;}self.invalidation_epoch+=1;let stamp=self.invalidation_epoch;let mut queue=vec![origin];while let Some(at)=queue.pop(){if at>=self.nodes.len()||self.nodes[at].invalidation_stamp==stamp{continue;}self.nodes[at].invalidation_stamp=stamp;self.nodes[at].valid=false;let mut child=self.nodes[at].child;while child!=NONE{queue.push(child as usize);child=self.nodes[child as usize].next;}}}
 fn update(&mut self,at:usize,parent:u32,path:u32,own:u16){
  let old=self.nodes[at];if old.loaded&&old.parent==parent&&old.path==path&&old.own==own{return;}
  self.invalidate(at);
  if old.loaded&&old.parent!=NONE{if old.previous!=NONE{self.nodes[old.previous as usize].next=old.next;}else{self.nodes[old.parent as usize].child=old.next;}if old.next!=NONE{self.nodes[old.next as usize].previous=old.previous;}}
  self.nodes[at].parent=parent;self.nodes[at].path=path;self.nodes[at].own=own;self.nodes[at].loaded=true;self.nodes[at].next=NONE;self.nodes[at].previous=NONE;
  if parent!=NONE{let first=self.nodes[parent as usize].child;self.nodes[at].next=first;if first!=NONE{self.nodes[first as usize].previous=at as u32;}self.nodes[parent as usize].child=at as u32;}
 }
 fn read_node(&mut self,image:&WireImageBuilder,at:usize)->io::Result<()> {
  let row=image.classes.get(at)?;let parent=row.parent_class_id();if parent!=0xffff&&(parent as usize)>=self.count{self.dangling=true;}let parent=if parent==0xffff||(parent as usize)>=self.count||parent as usize==at{NONE}else{parent};
  let path=row.path_string_id();let value=image.strings.value(path)?;let own=value.as_ref().map_or(0,|value|PATHS.iter().enumerate().fold(0u16,|bits,(bit,wanted)|bits|if value.as_ref()==*wanted{1u16<<bit}else{0}));
  self.update(at,parent,path,own);Ok(())
 }
 /// None means unsupported path or optional admission pressure. IO is required.
 pub(crate) fn lookup(&mut self,image:&WireImageBuilder,class:u32,path:&[u8])->io::Result<Option<bool>> {
  let Some(bit)=PATHS.iter().position(|wanted|*wanted==path)else{return Ok(None)};
  let count=image.classes.len();if class==0xffff||(class as usize)>=count{return Ok(Some(false));}
  let current=image.classes.changes_checkpoint();
  let known=self.strings.as_ref().is_some_and(|license|image.string_prefix.accepts(license,image.strings.len()));
  let changes=if known{self.checkpoint.as_ref().and_then(|checkpoint|image.classes.changes_since(checkpoint))}else{None};
  if changes.is_none()||count<self.count||count>self.nodes.capacity()||(count>self.count&&self.dangling){
   self.clear();
   let capacity=count.checked_add(1023).map(|count|count/1024*1024).ok_or_else(||io::Error::other("inheritance index capacity overflow"))?;
   // Node buffers, reverse links, journal ranges, traversal stacks and vector growth.
   let bytes=capacity.checked_mul(std::mem::size_of::<Node>()+48).and_then(|bytes|bytes.checked_add(128*1024)).ok_or_else(||io::Error::other("inheritance index allocation overflow"))?;
   let Some(lease)=self.account.try_reserve(bytes,LIMIT)else{return Ok(None)};
   self.nodes=Vec::with_capacity(capacity);self.nodes.resize(count,Node::default());self.lease=Some(lease);self.count=count;
   if std::env::var_os("DM_BUILD_TRACE").is_some(){eprintln!("DM_BUILD_TRACE inheritance lookup admitted: classes={count} metadata_bytes={bytes}");}
  }else{
   self.nodes.resize(count,Node::default());self.count=count;
   for range in changes.expect("accepted ancestry journal"){for at in range.start.min(count)..range.end.min(count){if at!=0xffff&&self.nodes[at].loaded{self.read_node(image,at)?;}}}
  }
  self.checkpoint=Some(current);self.strings=Some(image.string_prefix.license(image.strings.len()));
  let stamp=self.stamp();let mut chain=Vec::new();let mut at=class as usize;let mut result;
  loop{
   if !self.nodes[at].loaded{self.read_node(image,at)?;}
   let node=self.nodes[at];
   if node.valid{result=node.result;break;}
   if node.stamp==stamp{
    result=chain[node.position..].iter().fold(0u16,|bits,index:&usize|bits|self.nodes[*index].own);
    for index in chain.drain(node.position..){self.nodes[index].result=result;self.nodes[index].valid=true;}
    break;
   }
   self.nodes[at].stamp=stamp;self.nodes[at].position=chain.len();chain.push(at);
   if node.parent==NONE{result=0;break;}at=node.parent as usize;
  }
  for at in chain.into_iter().rev(){result|=self.nodes[at].own;self.nodes[at].result=result;self.nodes[at].valid=true;}
  Ok(Some(self.nodes[class as usize].result&(1u16<<bit)!=0))
 }
}
