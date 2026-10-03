//! Producer-owned ordered expansion composition. The current parser supplies the
//! structural roster; tracked source/macro receipts authorize the cached output.
use super::*;
const LIMIT:usize=64*1024*1024;
const PLAN_LIMIT:usize=8*1024*1024;
#[derive(Clone,Debug,Eq,PartialEq)]
pub(super) struct PlanNode{pub first:usize,pub end:usize,pub left:Option<usize>,pub right:Option<usize>,pub payload:[u8;32]}
#[derive(Clone,Debug,Eq,PartialEq)]
pub(super) struct Plan{pub nodes:Vec<PlanNode>,pub starts:Vec<Vec<usize>>}
impl Plan{
 pub fn new(blocks:&[stable_blocks::Block])->Option<Self>{
  if blocks.is_empty()||blocks.len().checked_mul(320)?>PLAN_LIMIT{return None;}
  fn build(blocks:&[stable_blocks::Block],first:usize,end:usize,nodes:&mut Vec<PlanNode>)->usize{
   let(left,right,payload)=if end-first==1{(None,None,blocks[first].payload)}else{
    let middle=first+(end-first)/2;let left=build(blocks,first,middle,nodes);let right=build(blocks,middle,end,nodes);
    let mut hash=Sha256::new();hash.update(b"ordered-transition-layout-v1");hash.update(nodes[left].payload);hash.update(nodes[right].payload);hash.update(((middle-first)as u64).to_le_bytes());hash.update(((end-middle)as u64).to_le_bytes());(Some(left),Some(right),hash.finalize().into())
   };let id=nodes.len();nodes.push(PlanNode{first,end,left,right,payload});id
  }
  let mut nodes=Vec::with_capacity(blocks.len()*2-1);build(blocks,0,blocks.len(),&mut nodes);let mut starts=vec![Vec::new();blocks.len()];
  for(id,node)in nodes.iter().enumerate(){starts[node.first].push(id);}for entries in &mut starts{entries.sort_by_key(|id|std::cmp::Reverse(nodes[*id].end));}Some(Self{nodes,starts})
 }
}
#[derive(Clone)]
struct Placed{node:Arc<Transition>,offset:usize}
enum Output{Leaf(Arc<ordered_blocks::BlockResult>),Branch(Placed,Placed)}
struct Transition{certificate:[u8;32],output:Output,result:Arc<child_results::ChildResult>,physical_start:usize,source_lines:usize,line_sensitive:bool,conditionals:Vec<Conditional>,charge:usize}
#[derive(Default)]
pub(super) struct Transitions{entries:BTreeMap<[u8;32],Vec<Arc<Transition>>>,bytes:usize,pub hits:usize,pub misses:usize}
impl Transitions{
 pub fn bytes(&self)->usize{self.bytes+self.entries.len()*128}
 pub fn clear(&mut self){*self=Self::default();}
 fn insert(&mut self,key:[u8;32],value:Arc<Transition>){
  if value.charge>LIMIT{return;}while self.bytes.saturating_add(value.charge)>LIMIT||self.entries.len()>=1024{let Some((_,old))=self.entries.pop_first()else{break;};self.bytes=self.bytes.saturating_sub(old.iter().map(|old|old.charge).sum::<usize>());}
  let rows=self.entries.entry(key).or_default();if let Some(index)=rows.iter().position(|old|old.result.license().expected==value.result.license().expected){self.bytes=self.bytes.saturating_sub(rows.remove(index).charge);}self.bytes+=value.charge;rows.push(value);if rows.len()>2{self.bytes=self.bytes.saturating_sub(rows.remove(0).charge);}
 }
}
struct Start{id:usize,key:[u8;32],scope:Option<MacroEnvironment>,reads:Option<usize>,physical_start:usize,children:Vec<Placed>}
#[derive(Default)]
pub(super) struct Run{active:Vec<Start>,pub skip_until:usize,admitted:bool,scope_bytes:usize}
fn key<P:SourceProvider>(context:&Context<'_,P>,path:&Path,node:&PlanNode,conditionals:&[Conditional])->[u8;32]{
 let mut hash=Sha256::new();hash.update(b"ordered-transition-current-layout-v1");hash.update(ordered_blocks::key(context,path,node.payload,0,0,conditionals));
 for path in &context.stack{let relative=path.strip_prefix(&context.project_dir).unwrap_or(path);let name=relative.to_string_lossy();hash.update((name.len()as u64).to_le_bytes());hash.update(name.as_bytes());}hash.finalize().into()
}
impl Run{
 pub fn new()->Self{Self{admitted:true,..Default::default()}}
 fn complete<P:SourceProvider>(&mut self,context:&mut Context<'_,P>,plan:&Plan,id:usize,node:Option<Arc<Transition>>,physical_start:usize){
  if let Some(parent)=self.active.last_mut(){if node.as_ref().is_none_or(|node|node.charge>LIMIT){self.admitted=false;}else{parent.children.push(Placed{node:node.unwrap(),offset:physical_start.saturating_sub(parent.physical_start)});}}
  while self.active.last().is_some_and(|start|plan.nodes[start.id].end==plan.nodes[id].end){
   let start=self.active.pop().unwrap();self.scope_bytes=self.scope_bytes.saturating_sub(start.scope.as_ref().map_or(0,MacroEnvironment::resident_bytes));let names=context.macro_reads.end(start.reads);
   let produced=if start.children.len()==2&&self.admitted&&start.scope.is_some()&&start.children[0].offset==0&&start.children[1].offset==start.children[0].node.source_lines{
    let mut children=start.children.into_iter();let left=children.next().unwrap();let right=children.next().unwrap();
    let source_lines=left.node.source_lines.checked_add(right.node.source_lines);let reads=dependency_reads::DependencyReads::compose(vec![dependency_reads::ReadRoot::Node(left.node.result.current()),dependency_reads::ReadRoot::Node(right.node.result.current())]);
    let mut effect=Sha256::new();effect.update(b"ordered-transition-effect-v1");effect.update(left.node.result.effect);effect.update(right.node.result.effect);
    let scope=start.scope.as_ref().expect("admitted entry scope");let expected=dependency_digest(names.as_deref(),scope,scope.digest(),start.key);let license=child_results::MacroLicense{names:names.map(Arc::from),expected};
    let certificate=context.cache.as_deref_mut().and_then(|cache|cache.include_queries.license_identity(&reads,&context.project_dir));
    source_lines.zip(certificate).and_then(|(source_lines,certificate)|child_results::ChildResult::restore(effect.finalize().into(),reads,license).map(|result|{
     let charge=left.node.charge.saturating_add(right.node.charge).saturating_add(result.license_budget).saturating_add(512+right.node.conditionals.len()*std::mem::size_of::<Conditional>());
     Arc::new(Transition{certificate,line_sensitive:left.node.line_sensitive||right.node.line_sensitive,conditionals:right.node.conditionals.clone(),output:Output::Branch(left,right),result,physical_start:start.physical_start,source_lines,charge})
    }))
   }else{None};
   if let Some(node)=&produced{if let Some(cache)=context.cache.as_deref_mut(){cache.transitions.insert(start.key,Arc::clone(node));}}
   if let Some(parent)=self.active.last_mut(){if let Some(node)=produced{parent.children.push(Placed{offset:start.physical_start.saturating_sub(parent.physical_start),node});}else{self.admitted=false;}}
  }
 }
 pub fn begin<P:SourceProvider>(&mut self,context:&mut Context<'_,P>,plan:&Plan,ordinal:usize,path:&Path,conditionals:&mut Vec<Conditional>,line:&mut usize)->bool{
  for &id in &plan.starts[ordinal]{let planned=&plan.nodes[id];if planned.end-planned.first==1{continue;}
   let key=key(context,path,planned,conditionals);let candidates=context.cache.as_ref().and_then(|cache|cache.transitions.entries.get(&key)).cloned().unwrap_or_default();
   for candidate in candidates{
    let license=candidate.result.license();let current=dependency_digest(license.names.as_deref(),&context.macros,context.macros.digest(),key);
    if context.cache.as_deref_mut().and_then(|cache|cache.include_queries.license_identity(&candidate.result.current(),&context.project_dir))!=Some(candidate.certificate){continue;}
    if candidate.line_sensitive&&candidate.physical_start!=*line{continue;}
    if context.cache.as_deref_mut().and_then(|cache|cache.include_queries.result_green(&candidate.result,current))!=Some(true){continue;}
    let position=*line;if context.replay_transition(&candidate,path,position){*line+=candidate.source_lines;*conditionals=candidate.conditionals.clone();self.skip_until=planned.end;if let Some(cache)=context.cache.as_deref_mut(){cache.transitions.hits+=1;}self.complete(context,plan,id,Some(candidate),position);return true;}
   }
   if let Some(cache)=context.cache.as_deref_mut(){cache.transitions.misses+=1;}
   let charge=context.macros.resident_bytes();let admitted=self.scope_bytes.saturating_add(charge)<=24*1024*1024;
   let scope=admitted.then(||{self.scope_bytes+=charge;context.macros.clone()});let reads=if admitted{context.macro_reads.begin()}else{None};
   self.active.push(Start{id,key,scope,reads,physical_start:*line,children:Vec::with_capacity(2)});
  }false
 }
 pub fn leaf<P:SourceProvider>(&mut self,context:&mut Context<'_,P>,plan:&Plan,ordinal:usize,physical_start:usize){
  let result=context.cache.as_deref_mut().and_then(|cache|cache.ordered_blocks.take_completed());
  let leaf=result.and_then(|leaf|{
   let effect=leaf.receipt.effect_identity(Some(&leaf.pieces))?;let reads=leaf.receipt.dependency_node.clone()?;
   let certificate=context.cache.as_deref_mut()?.include_queries.license_identity(&reads,&context.project_dir)?;
   let licence=child_results::MacroLicense{names:leaf.receipt.macro_dependencies.clone(),expected:leaf.receipt.input_digest};let result=child_results::ChildResult::restore(effect,reads,licence)?;
   Some(Arc::new(Transition{certificate,source_lines:leaf.source_lines,line_sensitive:leaf.line_sensitive,conditionals:leaf.conditionals.clone(),physical_start,charge:leaf.charge.saturating_add(512),output:Output::Leaf(leaf),result}))
  });
  let id=*plan.starts[ordinal].last().expect("leaf plan");self.complete(context,plan,id,leaf,physical_start);
 }
 pub fn finish<P:SourceProvider>(&mut self,context:&mut Context<'_,P>){while let Some(start)=self.active.pop(){context.macro_reads.end(start.reads);}}
}
impl<P:SourceProvider> Context<'_,P>{
 fn replay_transition(&mut self,node:&Arc<Transition>,path:&Path,start:usize)->bool{
  fn collect(node:&Arc<Transition>,start:usize,leaves:&mut Vec<(Arc<ordered_blocks::BlockResult>,usize)>)->bool{if leaves.len()>=65536{return false;}match &node.output{Output::Leaf(leaf)=>leaves.push((Arc::clone(leaf),start)),Output::Branch(left,right)=>{let Some(l)=start.checked_add(left.offset)else{return false;};let Some(r)=start.checked_add(right.offset)else{return false;};if !collect(&left.node,l,leaves)||!collect(&right.node,r,leaves){return false;}}}true}
  let mut leaves=Vec::new();if !collect(node,start,&mut leaves){return false;}let mut bytes=0usize;
  for(leaf,position)in &mut leaves{
   if leaf.line_sensitive&&leaf.physical_start!=*position{return false;}
   if !leaf.backing.is_empty(){let Some((_,store))=self.cache.as_ref().and_then(|cache|cache.disk_store.as_ref())else{return false;};let Ok(pieces)=ordered_blocks_disk::hydrate(store,leaf)else{return false;};let mut hydrated=(**leaf).clone();hydrated.pieces=pieces;hydrated.backing.clear();hydrated.deferred_bytes=0;*leaf=Arc::new(hydrated);}
   bytes=bytes.saturating_add(leaf.charge);if bytes>LIMIT{return false;}
   let Some(shift)=isize::try_from(*position).ok().and_then(|now|isize::try_from(leaf.physical_start).ok().and_then(|old|now.checked_sub(old)))else{return false;};
   if !ordered_blocks::valid_shift(&leaf.receipt,path,&self.project_dir,shift){return false;}
  }
  let first=self.reads.len();let license=node.result.license();self.macro_reads.import(license.names.as_deref());
  for(leaf,position)in leaves{let shift=position as isize-leaf.physical_start as isize;self.replay_receipt_shifted_mode(&leaf.receipt,path,Some(&leaf.pieces),shift,false);}
  self.reads.collapse_since(first,node.result.current());true
 }
}
