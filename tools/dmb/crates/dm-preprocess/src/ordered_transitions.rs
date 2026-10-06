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
pub(super) struct Placed{pub(super) node:Arc<Transition>,pub(super) offset:usize}
#[derive(Clone)]
pub(super) enum Output{Leaf{family:[u8;32],value:Arc<ordered_blocks::BlockResult>},Branch(Placed,Placed)}
#[derive(Clone)]
pub(super) struct Transition{pub(super) unit_emission:Option<(usize,[u8;32])>,pub(super) literals:Arc<[(usize,usize,[u8;32])]>,pub(super) flat_unit:Option<(usize,[u8;32])>,pub(super) certificate:[u8;32],pub(super) output:Output,pub(super) result:Arc<child_results::ChildResult>,pub(super) physical_start:usize,pub(super) source_lines:usize,pub(super) line_sensitive:bool,pub(super) conditionals:Vec<Conditional>,pub(super) charge:usize}
#[derive(Default)]
pub(super) struct Transitions{entries:BTreeMap<[u8;32],Vec<Arc<Transition>>>,bytes:usize,dirty:BTreeSet<[u8;32]>,attempted:BTreeSet<[u8;32]>,pub hits:usize,pub misses:usize}
impl Transitions{
 pub(super) fn refresh_literals(&mut self,produced:&literal_receipts::Produced){
  fn owner(node:&Transition)->&Path{match &node.output{Output::Leaf{value,..}=>&value.owner,Output::Branch(left,_)=>owner(&left.node)}}
  fn refresh(node:&Arc<Transition>,produced:&literal_receipts::Produced,remaining:&mut usize)->Arc<Transition>{
   let value=refresh_content(node,produced,remaining);let Some((bytes,digest))=value.unit_emission else{return value;};let Some(literals)=produced.owner(owner(&value),bytes,digest)else{return value;};if literals==value.literals{return value;}
   let charge=value.charge.saturating_sub(value.literals.len()*std::mem::size_of::<(usize,usize,[u8;32])>()).saturating_add(literals.len()*std::mem::size_of::<(usize,usize,[u8;32])>());if charge>LIMIT{return value;}let mut next=(*value).clone();next.literals=literals;next.charge=charge;Arc::new(next)
  }
  fn refresh_content(node:&Arc<Transition>,produced:&literal_receipts::Produced,remaining:&mut usize)->Arc<Transition>{
   if *remaining==0{return Arc::clone(node);}*remaining-=1;
   let(output,charge)=match &node.output{
    Output::Leaf{family,value}=>{let Some(receipt)=value.receipt.with_literal_receipts(produced)else{return Arc::clone(node);};let mut leaf=(**value).clone();leaf.charge=leaf.charge.saturating_sub(leaf.receipt.resident_bytes()).saturating_add(receipt.resident_bytes());leaf.receipt=receipt;leaf.metadata=Default::default();let charge=node.charge.saturating_sub(value.charge).saturating_add(leaf.charge);(Output::Leaf{family:*family,value:Arc::new(leaf)},charge)},
    Output::Branch(left,right)=>{let a=refresh(&left.node,produced,remaining);let b=refresh(&right.node,produced,remaining);if Arc::ptr_eq(&a,&left.node)&&Arc::ptr_eq(&b,&right.node){return Arc::clone(node);}let charge=node.charge.saturating_sub(left.node.charge).saturating_sub(right.node.charge).saturating_add(a.charge).saturating_add(b.charge);(Output::Branch(Placed{node:a,offset:left.offset},Placed{node:b,offset:right.offset}),charge)}
   };
   if charge>LIMIT{return Arc::clone(node);}Arc::new(Transition{unit_emission:node.unit_emission,literals:Arc::clone(&node.literals),flat_unit:node.flat_unit,certificate:node.certificate,output,result:Arc::clone(&node.result),physical_start:node.physical_start,source_lines:node.source_lines,line_sensitive:node.line_sensitive,conditionals:node.conditionals.clone(),charge})
  }
  let mut remaining=65536;
  for(key,rows)in &mut self.entries{for row in rows{let next=refresh(row,produced,&mut remaining);if Arc::ptr_eq(row,&next)||self.bytes.saturating_sub(row.charge).saturating_add(next.charge)>LIMIT{continue;}self.bytes=self.bytes.saturating_sub(row.charge).saturating_add(next.charge);*row=next;self.dirty.insert(*key);}}
 }
 pub fn bytes(&self)->usize{self.bytes+self.entries.len()*128+(self.dirty.len()+self.attempted.len())*96}
 pub fn clear(&mut self){*self=Self::default();}
 pub fn pending(&self)->bool{!self.dirty.is_empty()}
 pub fn publish_pending(&mut self,store:&dm_store::Store,queries:&mut include_queries::IncludeQueries)->Result<(),String>{
  fn project(node:&Transition)->&Path{match &node.output{Output::Leaf{value,..}=>&value.project,Output::Branch(left,_)=>project(&left.node)}}
  let mut requests=Vec::new();let mut completed=Vec::new();
  for key in self.dirty.iter().copied().collect::<Vec<_>>(){
   if let Some(rows)=self.entries.get(&key){let rows=rows.iter().filter(|row|queries.license_identity(&row.result.current(),project(row))==Some(row.certificate)&&queries.current_composed(&row.result.current())==Some(true)).cloned().collect::<Vec<_>>();if let Some(first)=rows.first(){requests.push((project(first).to_path_buf(),key,rows));}}completed.push(key);
  }
  ordered_transitions_disk::publish_many(store,&requests)?;
  for key in completed{self.dirty.remove(&key);}Ok(())
 }
 fn insert(&mut self,key:[u8;32],value:Arc<Transition>){
  if value.charge>LIMIT{return;}self.dirty.insert(key);while self.bytes.saturating_add(value.charge)>LIMIT||self.entries.len()>=1024{let Some((removed,old))=self.entries.pop_first()else{break;};self.dirty.remove(&removed);self.bytes=self.bytes.saturating_sub(old.iter().map(|old|old.charge).sum::<usize>());}
  let rows=self.entries.entry(key).or_default();if let Some(index)=rows.iter().position(|old|old.result.license().expected==value.result.license().expected){self.bytes=self.bytes.saturating_sub(rows.remove(index).charge);}self.bytes+=value.charge;rows.push(value);if rows.len()>2{self.bytes=self.bytes.saturating_sub(rows.remove(0).charge);}
 }
}
struct Start{id:usize,key:[u8;32],scope:Option<MacroEnvironment>,registration:Option<dm_work::retained_memory::RetainedRegistration>,reads:Option<usize>,physical_start:usize,children:Vec<Placed>}
#[derive(Default)]
pub(super) struct Run{root:Option<([u8;32],Arc<Transition>)>,active:Vec<Start>,pub skip_until:usize,admitted:bool,scopes:dm_work::retained_memory::RetainedRegistry}
fn key<P:SourceProvider>(context:&Context<'_,P>,path:&Path,node:&PlanNode,conditionals:&[Conditional])->[u8;32]{
 let mut hash=Sha256::new();hash.update(b"ordered-transition-current-layout-v1");hash.update(ordered_blocks::key(context,path,node.payload,0,0,conditionals));
 for path in &context.stack{let relative=path.strip_prefix(&context.project_dir).unwrap_or(path);let name=relative.to_string_lossy();hash.update((name.len()as u64).to_le_bytes());hash.update(name.as_bytes());}hash.finalize().into()
}
impl Run{
 pub fn certify_emission<P:SourceProvider>(&mut self,context:&mut Context<'_,P>,bytes:usize,lines:usize,digest:[u8;32]){let Some((key,root))=&mut self.root else{return;};if root.physical_start!=0||root.source_lines!=lines||root.unit_emission==Some((bytes,digest)){return;}let mut value=(**root).clone();value.unit_emission=Some((bytes,digest));let value=Arc::new(value);*root=Arc::clone(&value);if let Some(cache)=context.cache.as_deref_mut(){cache.transitions.insert(*key,value);}}
 pub fn flat_digest(&self,bytes:usize,lines:usize)->Option<[u8;32]>{let (_,root)=self.root.as_ref()?;if root.physical_start!=0||root.source_lines!=lines{return None;}root.flat_unit.filter(|(extent,_)|*extent==bytes).map(|(_,digest)|digest)}
 pub fn certify_flat<P:SourceProvider>(&mut self,context:&mut Context<'_,P>,bytes:usize,lines:usize,digest:[u8;32]){let Some((key,root))=&self.root else{return;};if root.physical_start!=0||root.source_lines!=lines||root.flat_unit==Some((bytes,digest)){return;}let mut value=(**root).clone();value.flat_unit=Some((bytes,digest));if let Some(cache)=context.cache.as_deref_mut(){cache.transitions.insert(*key,Arc::new(value));}}
 pub fn new()->Self{Self{admitted:true,..Default::default()}}
 fn complete<P:SourceProvider>(&mut self,context:&mut Context<'_,P>,plan:&Plan,id:usize,node:Option<Arc<Transition>>,physical_start:usize){

  if let Some(parent)=self.active.last_mut(){if node.as_ref().is_none_or(|node|node.charge>LIMIT){self.admitted=false;}else{parent.children.push(Placed{node:node.unwrap(),offset:physical_start.saturating_sub(parent.physical_start)});}}
  while self.active.last().is_some_and(|start|plan.nodes[start.id].end==plan.nodes[id].end){
   let start=self.active.pop().unwrap();if let Some(registration)=&start.registration{self.scopes.remove(registration);}let names=context.macro_reads.end(start.reads);
   let produced=if start.children.len()==2&&self.admitted&&start.scope.is_some()&&start.children[0].offset==0&&start.children[1].offset==start.children[0].node.source_lines{
    let mut children=start.children.into_iter();let left=children.next().unwrap();let right=children.next().unwrap();
    let source_lines=left.node.source_lines.checked_add(right.node.source_lines);let reads=dependency_reads::DependencyReads::compose(vec![dependency_reads::ReadRoot::Node(left.node.result.current()),dependency_reads::ReadRoot::Node(right.node.result.current())]);
    let mut effect=Sha256::new();effect.update(b"ordered-transition-effect-v1");effect.update(left.node.result.effect);effect.update(right.node.result.effect);
    let scope=start.scope.as_ref().expect("admitted entry scope");let expected=dependency_digest(names.as_deref(),scope,scope.digest(),start.key);let license=child_results::MacroLicense{names:names.map(Arc::from),expected};
    let certificate=context.cache.as_deref_mut().and_then(|cache|cache.include_queries.license_identity(&reads,&context.project_dir));
    source_lines.zip(certificate).and_then(|(source_lines,certificate)|child_results::ChildResult::restore(effect.finalize().into(),reads,license).map(|result|{
     let charge=left.node.charge.saturating_add(right.node.charge).saturating_add(result.license_budget).saturating_add(512+right.node.conditionals.len()*std::mem::size_of::<Conditional>());
     Arc::new(Transition{unit_emission:None,literals:Arc::from([]),flat_unit:None,certificate,line_sensitive:left.node.line_sensitive||right.node.line_sensitive,conditionals:right.node.conditionals.clone(),output:Output::Branch(left,right),result,physical_start:start.physical_start,source_lines,charge})
    }))
   }else{None};
   if start.id+1==plan.nodes.len(){self.root=produced.as_ref().map(|node|(start.key,Arc::clone(node)));}
   if let Some(node)=&produced{if let Some(cache)=context.cache.as_deref_mut(){cache.transitions.insert(start.key,Arc::clone(node));}}
   if let Some(parent)=self.active.last_mut(){if let Some(node)=produced{parent.children.push(Placed{offset:start.physical_start.saturating_sub(parent.physical_start),node});}else{self.admitted=false;}}
  }
 }
 pub fn begin<P:SourceProvider>(&mut self,context:&mut Context<'_,P>,plan:&Plan,ordinal:usize,path:&Path,conditionals:&mut Vec<Conditional>,line:&mut usize)->bool{
  for &id in &plan.starts[ordinal]{let planned=&plan.nodes[id];if planned.end-planned.first==1{continue;}
   let key=key(context,path,planned,conditionals);
   if let Some(cache)=context.cache.as_deref_mut(){if !cache.transitions.entries.contains_key(&key)&&cache.transitions.attempted.len()<1024&&cache.transitions.attempted.insert(key){
    if cache.disk_store.is_none(){if let Some((database,_))=&cache.disk{if let Ok(store)=cache.cache_factory.open(database){cache.disk_store=Some((database.clone(),store));}}}
    if let Some((_,store))=&cache.disk_store{match ordered_transitions_disk::read(store,&context.project_dir,key,&mut cache.include_queries){Ok(rows)=>{for row in rows{cache.transitions.insert(key,row);}cache.transitions.dirty.remove(&key);},Err(error)=>{if std::env::var_os("DM_BUILD_TRACE").is_some(){eprintln!("DM_BUILD_TRACE ordered transition rejected: {error}");}}}}
   }}let candidates=context.cache.as_ref().and_then(|cache|cache.transitions.entries.get(&key)).cloned().unwrap_or_default();
   for candidate in candidates{
    let license=candidate.result.license();let current=dependency_digest(license.names.as_deref(),&context.macros,context.macros.digest(),key);
    if context.cache.as_deref_mut().and_then(|cache|cache.include_queries.license_identity(&candidate.result.current(),&context.project_dir))!=Some(candidate.certificate){continue;}
    if candidate.line_sensitive&&candidate.physical_start!=*line{continue;}
    if context.cache.as_deref_mut().and_then(|cache|cache.include_queries.result_green(&candidate.result,current))!=Some(true){continue;}
    let position=*line;if context.replay_transition(&candidate,path,position){if id+1==plan.nodes.len(){self.root=Some((key,Arc::clone(&candidate)));}*line+=candidate.source_lines;*conditionals=candidate.conditionals.clone();self.skip_until=planned.end;if let Some(cache)=context.cache.as_deref_mut(){cache.transitions.hits+=1;}self.complete(context,plan,id,Some(candidate),position);return true;}
   }
   if let Some(cache)=context.cache.as_deref_mut(){cache.transitions.misses+=1;}
   let registration=context.macros.snapshot_registration();self.scopes.add(&registration);
   let metadata=self.active.iter().filter_map(|start|start.registration.as_ref()).map(|registration|registration.metadata_bytes()).sum::<usize>();
   let admitted=self.scopes.bytes().saturating_add(self.scopes.metadata_bytes()).saturating_add(metadata+registration.metadata_bytes())<=24*1024*1024;
   if !admitted{self.scopes.remove(&registration);}
   let scope=admitted.then(||context.macros.clone());let registration=admitted.then_some(registration);let reads=if admitted{context.macro_reads.begin()}else{None};
   self.active.push(Start{id,key,scope,registration,reads,physical_start:*line,children:Vec::with_capacity(2)});
  }false
 }
 pub fn leaf<P:SourceProvider>(&mut self,context:&mut Context<'_,P>,plan:&Plan,ordinal:usize,physical_start:usize,family:[u8;32]){
  let result=context.cache.as_deref_mut().and_then(|cache|cache.ordered_blocks.take_completed());
  let leaf=result.and_then(|leaf|{
   let effect=leaf.effect.or_else(||(!leaf.pieces.is_empty()||leaf.backing.is_empty()).then(||leaf.receipt.effect_identity(Some(&leaf.pieces))).flatten())?;let reads=leaf.receipt.dependency_node.clone()?;
   let certificate=context.cache.as_deref_mut()?.include_queries.license_identity(&reads,&context.project_dir)?;
   let licence=child_results::MacroLicense{names:leaf.receipt.macro_dependencies.clone(),expected:leaf.receipt.input_digest};let result=child_results::ChildResult::restore(effect,reads,licence)?;
   Some(Arc::new(Transition{unit_emission:None,literals:Arc::from([]),flat_unit:None,certificate,source_lines:leaf.source_lines,line_sensitive:leaf.line_sensitive,conditionals:leaf.conditionals.clone(),physical_start,charge:leaf.charge.saturating_add(512),output:Output::Leaf{family,value:leaf},result}))
  });
  let id=*plan.starts[ordinal].last().expect("leaf plan");self.complete(context,plan,id,leaf,physical_start);
 }
 pub fn finish<P:SourceProvider>(&mut self,context:&mut Context<'_,P>){while let Some(start)=self.active.pop(){if let Some(registration)=&start.registration{self.scopes.remove(registration);}context.macro_reads.end(start.reads);}}
}
impl<P:SourceProvider> Context<'_,P>{
 fn replay_transition(&mut self,node:&Arc<Transition>,path:&Path,start:usize)->bool{
  fn collect(node:&Arc<Transition>,start:usize,leaves:&mut Vec<(Arc<ordered_blocks::BlockResult>,usize)>)->bool{if leaves.len()>=65536{return false;}match &node.output{Output::Leaf{value:leaf,..}=>leaves.push((Arc::clone(leaf),start)),Output::Branch(left,right)=>{let Some(l)=start.checked_add(left.offset)else{return false;};let Some(r)=start.checked_add(right.offset)else{return false;};if !collect(&left.node,l,leaves)||!collect(&right.node,r,leaves){return false;}}}true}
  let mut leaves=Vec::new();if !collect(node,start,&mut leaves){return false;}
  // Authentication completes before any semantic effects. Read one bounded leaf
  // at a time into the output-boundary rope; keep only borrowed piece ranges,
  // never a second collection of hydrated receipts or retained-cache text.
  let mut staged=ExpansionWriter::default();let mut ranges=Vec::with_capacity(leaves.len());let mut metadata=0usize;let mut producer_bytes=0usize;let mut staged_payload=0usize;
  for(leaf,position)in &leaves{
   if leaf.line_sensitive&&leaf.physical_start!=*position{return false;}
   metadata=metadata.saturating_add(leaf.charge);if metadata>LIMIT{return false;}
   let Some(shift)=isize::try_from(*position).ok().and_then(|now|isize::try_from(leaf.physical_start).ok().and_then(|old|now.checked_sub(old)))else{return false;};
   if !ordered_blocks::valid_shift(&leaf.receipt,path,&self.project_dir,shift){return false;}
   let lazy=leaf.pieces.is_empty()&&!leaf.backing.is_empty()&&leaf.layouts.len()==leaf.backing.len()&&leaf.pin.is_some();
   let payload=if !leaf.segments.is_empty(){leaf.segments.iter().map(|piece|piece.text.len()).sum::<usize>()}else if lazy{0}else if !leaf.pieces.is_empty()||leaf.backing.is_empty(){leaf.pieces.iter().map(|piece|piece.len()).sum::<usize>()}else{leaf.deferred_bytes};
   if staged_payload.saturating_add(payload).saturating_add(ranges.capacity()*std::mem::size_of::<std::ops::Range<usize>>())>LIMIT&&!lazy{return false;}
   let first=staged.pieces.len();
   if !leaf.segments.is_empty(){for segment in &leaf.segments{producer_bytes=producer_bytes.saturating_add(output_segments::layout(segment).bytes()+std::mem::size_of::<dm_syntax::SourceSegment>()+128+segment.backing.as_ref().map_or(0,|backing|backing.resident_bytes()));staged.push_segment(segment.clone());}}
   else if lazy{
    let Some((_,store))=self.cache.as_ref().and_then(|cache|cache.disk_store.as_ref())else{return false;};
    let Some(pin)=leaf.pin.as_ref()else{return false;};
    for(layout,descriptor)in leaf.layouts.iter().zip(&leaf.backing){let segment=output_segments::addressed(layout,Arc::from(""),descriptor,store,pin);producer_bytes=producer_bytes.saturating_add(layout.bytes()+std::mem::size_of::<dm_syntax::SourceSegment>()+128+segment.backing.as_ref().map_or(0,|backing|backing.resident_bytes()));staged.push_segment(segment);}
   }else if !leaf.pieces.is_empty()||leaf.backing.is_empty(){for piece in &leaf.pieces{staged.push_shared(Arc::clone(piece));}}
   else{
    let Some((_,store))=self.cache.as_ref().and_then(|cache|cache.disk_store.as_ref())else{return false;};let Ok(pieces)=ordered_blocks_disk::hydrate(store,leaf)else{return false;};for piece in pieces{staged.push_shared(piece);}
   }
   let range=first..staged.pieces.len();staged_payload=staged_payload.saturating_add(staged.pieces[range.clone()].iter().map(|piece|piece.len()).sum::<usize>());

   if !lazy&&leaf.layouts.len()==range.len(){for(index,layout)in leaf.layouts.iter().enumerate(){let piece=Arc::clone(&staged.pieces[first+index]);
    let segment=match (leaf.backing.get(index),leaf.pin.as_ref(),self.cache.as_ref().and_then(|cache|cache.disk_store.as_ref())){(Some(descriptor),Some(pin),Some((_,store)))=>output_segments::addressed(layout,piece,descriptor,store,pin),_=>layout.segment(piece,None)};
    producer_bytes=producer_bytes.saturating_add(layout.bytes()+std::mem::size_of::<dm_syntax::SourceSegment>()+128+segment.backing.as_ref().map_or(0,|backing|backing.resident_bytes()));
    staged.producer.insert(first+index,segment);
   }}ranges.push(range);
   // The shared rope becomes final emitted output, not optional cache residency.
   // Capacity and range metadata are included in the unchanged output limit.
   let charge=staged_payload.saturating_add(producer_bytes).saturating_add(staged.pieces.capacity()*std::mem::size_of::<Arc<str>>()).saturating_add(staged.offsets.capacity()*std::mem::size_of::<usize>()).saturating_add(ranges.capacity()*std::mem::size_of::<std::ops::Range<usize>>());
   if charge>LIMIT{return false;}
  }
  let byte_start=self.expanded.len();let emitted_bytes=staged.len();
  let first=self.reads.len();let license=node.result.license();self.macro_reads.import(license.names.as_deref());
  for((leaf,position),range)in leaves.into_iter().zip(ranges){let shift=position as isize-leaf.physical_start as isize;self.expanded.commit();self.replay_receipt_shifted_mode(&leaf.receipt,path,Some(&[]),shift,false);for source in range{if let Some(segment)=staged.producer.remove(&source){self.expanded.push_segment(segment);}else{self.expanded.push_shared(Arc::clone(&staged.pieces[source]));}}}
  if node.unit_emission.is_some_and(|(bytes,_)|bytes==emitted_bytes){literal_receipts::replay_ranges(&node.literals,emitted_bytes,byte_start,&mut self.literal_receipts);}
  self.reads.collapse_since(first,node.result.current());true
 }
}
