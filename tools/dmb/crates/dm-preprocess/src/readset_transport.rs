//! Bounded authenticated transport of the expansion recorder's child DAG.
//! These nodes describe reads; current source leaves remain the Salsa authority.
use super::*;
use dm_store::{QueryResults,QueryResultRecord,QueryResultDescriptor,Store,ProducerStage};
use dependency_reads::{ReadNode,ReadPart,ReadRoot,DependencyReads};
const NAMESPACE:&str="preprocess-readset-nodes-v1";
const ROW:usize=512*1024;
const BUDGET:usize=16*1024*1024;
const ENCODED_BUDGET:usize=4*1024*1024;
#[derive(Serialize,Deserialize)]
struct WireNode{version:u8,sources:Vec<(PathBuf,[u8;32])>,children:Vec<QueryResultDescriptor>}
pub(super) struct PublishedReads{pub descriptor:QueryResultDescriptor,stage:ProducerStage}
impl PublishedReads{
 pub fn retained_bytes(&self)->usize{self.stage.retained_bytes()}
 /// Only call after an Applied parent publication owns descriptor.locator().
 pub fn parent_published(self)->Result<(),String>{
  self.stage.mark_complete_packed_members(None).map_err(|e|e.to_string())
 }
}
pub(super) fn publish(store:&Store,node:&Arc<ReadNode>,project:&Path)->Result<PublishedReads,String>{
    let query=QueryResults::new(store.clone(),NAMESPACE).map_err(|e|e.to_string())?;
    let stage=store.begin_producer_stage(None).map_err(|e|e.to_string())?;
    let mut writer=Writer{query,stage:stage.clone(),project,memo:BTreeMap::new(),bytes:0,rows:0,pending:Vec::new(),pending_bytes:0};let result=writer.node(node,0)?;writer.flush()?;Ok(PublishedReads{descriptor:result,stage})
}
/// A publication-call-local immutable read graph workspace. Each returned lease
/// retains the actual writer stage; rotating the bounded memo never releases a
/// source still awaiting its parent handoff.
pub(super) struct Session<'a>{store:&'a Store,project:&'a Path,writer:Option<Writer<'a>>}
impl<'a> Session<'a>{
 pub fn new(store:&'a Store,project:&'a Path)->Self{Self{store,project,writer:None}}
 fn reset(&mut self)->Result<(),String>{let stage=self.store.begin_producer_stage(None).map_err(|e|e.to_string())?;self.writer=Some(Writer{query:QueryResults::new(self.store.clone(),NAMESPACE).map_err(|e|e.to_string())?,stage,project:self.project,memo:BTreeMap::new(),bytes:0,rows:0,pending:Vec::new(),pending_bytes:0});Ok(())}
 pub fn publish(&mut self,node:&Arc<ReadNode>)->Result<PublishedReads,String>{
  if self.writer.is_none(){self.reset()?;}
  let result=self.writer.as_mut().unwrap().node(node,0);
  let descriptor=match result{
   Ok(value)=>value,
   Err(error)if error=="readset transport byte bound"||error=="readset transport node bound"=>{
    // Only local capacity rotates. Storage/schema/source failures propagate.
    // Previously issued leases continue to own the old writer independently.
    self.reset()?;self.writer.as_mut().unwrap().node(node,0)?
   },
   Err(error)=>return Err(error),
  };
  let writer=self.writer.as_mut().unwrap();writer.flush()?;Ok(PublishedReads{descriptor,stage:writer.stage.clone()})
 }
}
struct Writer<'a>{query:QueryResults,stage:ProducerStage,project:&'a Path,memo:BTreeMap<[u8;32],QueryResultDescriptor>,bytes:usize,rows:usize,pending:Vec<QueryResultRecord>,pending_bytes:usize}
impl Writer<'_>{
 fn flush(&mut self)->Result<(),String>{if self.pending.is_empty(){return Ok(());}self.query.publish_owned(&self.pending,&self.stage,None).map_err(|e|e.to_string())?;self.pending.clear();self.pending_bytes=0;Ok(())}
 fn row(&mut self,sources:Vec<(PathBuf,[u8;32])>,children:Vec<QueryResultDescriptor>)->Result<QueryResultDescriptor,String>{
  let dependencies=children.iter().map(QueryResultDescriptor::locator).collect();
  let payload=serde_json::to_vec(&WireNode{version:1,sources,children}).map_err(|e|e.to_string())?;
  if payload.len()>ROW||self.bytes.saturating_add(payload.len())>ENCODED_BUDGET||self.rows>=8192{return Err("readset transport byte bound".into());}self.bytes+=payload.len();self.rows+=1;
  let key=format!("{:x}",Sha256::digest(&payload));let record=QueryResultRecord{key,payload,dependencies};
  let descriptor=self.query.planned_descriptor(&record).map_err(|e|e.to_string())?;
  // Conservative shared-store publication charge, including edge identities.
  let charge=(record.key.len()+record.payload.len())*2+1024+record.dependencies.iter().map(|key|(key.name.len()+key.namespace.len())*2+256).sum::<usize>();
  if self.pending.len()>=256||self.pending_bytes.saturating_add(charge)>4*1024*1024{self.flush()?;}
  self.pending_bytes+=charge;self.pending.push(record);Ok(descriptor)
 }
 fn node(&mut self,node:&Arc<ReadNode>,depth:usize)->Result<QueryResultDescriptor,String>{
  if depth>64{return Err("readset transport node bound".into());}
  if let Some(found)=self.memo.get(&node.identity){return Ok(found.clone());}
  if self.memo.len()>=8192{return Err("readset transport node bound".into());}
  let mut sources=BTreeMap::new();let mut children=Vec::new();
  for part in node.parts(){match part{
   ReadPart::Source(path,digest)=>{let path=path.strip_prefix(self.project).unwrap_or(path).to_path_buf();if sources.insert(path,digest).is_some_and(|old|old!=digest){return Err("conflicting recorded source".into());}},
   ReadPart::Legacy(base,relative)=>{for(path,digest)in relative{let path=normalize(base.join(path));let path=path.strip_prefix(self.project).unwrap_or(&path).to_path_buf();if sources.insert(path,*digest).is_some_and(|old|old!=*digest){return Err("conflicting recorded source".into());}}},
   ReadPart::Child(child)=>children.push(self.node(child,depth+1)?),
   // Legacy durable consumers retain the current authenticated source closure;
   // the in-memory semantic result slot is never serialized as unchecked truth.
   ReadPart::Result(result)=>children.push(self.node(&result.current(),depth+1)?),
  }}
  // Compact bounded fanout; no ancestor repeats its children's source vectors.
  let sources=sources.into_iter().collect::<Vec<_>>();let mut groups=Vec::new();
  for group in sources.chunks(64){groups.push(self.row(group.to_vec(),Vec::new())?);}
  for group in children.chunks(256){groups.push(self.row(Vec::new(),group.to_vec())?);}
  while groups.len()>256{let mut next=Vec::new();for group in groups.chunks(256){next.push(self.row(Vec::new(),group.to_vec())?);}groups=next;}
  let result=self.row(Vec::new(),groups)?;self.memo.insert(node.identity,result.clone());Ok(result)
 }
}
pub(super) fn read(store:&Store,descriptor:&QueryResultDescriptor,project:&Path)->Result<Arc<ReadNode>,String>{
 // Pin the named root before any lazy descendant demand. Its immutable
 // ownership closure then protects the entire bounded read walk.
 let observed=store.read_many_bounded(&[descriptor.locator()],4096,4096,None).map_err(|e|e.to_string())?;
 let witness=observed.witnesses.first().ok_or("readset root witness missing")?;
 let _pin=store.pin_named_root(witness,None).map_err(|e|e.to_string())?;
 let query=QueryResults::new(store.clone(),NAMESPACE).map_err(|e|e.to_string())?;
 let mut reader=Reader{query,project,memo:BTreeMap::new(),wire:BTreeMap::new(),bytes:0,encoded:0};reader.load(descriptor)?;reader.node(descriptor,0)
}
struct Reader<'a>{query:QueryResults,project:&'a Path,memo:BTreeMap<dm_store::Key,Arc<ReadNode>>,wire:BTreeMap<dm_store::Key,WireNode>,bytes:usize,encoded:usize}
impl Reader<'_>{
 fn load(&mut self,root:&QueryResultDescriptor)->Result<(),String>{
  let mut pending=BTreeMap::from([(root.locator(),root.clone())]);
  while !pending.is_empty(){
   if self.wire.len()+pending.len()>8192{return Err("readset restore node bound".into());}
   let mut batch=Vec::new();while batch.len()<8{let Some((key,descriptor))=pending.pop_first()else{break;};if !self.wire.contains_key(&key){batch.push(descriptor);}}
   if batch.is_empty(){continue;}
   let values=self.query.read_many(&batch,ROW,8*ROW,None).map_err(|e|e.to_string())?;
   for(descriptor,bytes)in batch.into_iter().zip(values){let bytes=bytes.ok_or("readset child missing")?;
    if descriptor.key()!=format!("{:x}",Sha256::digest(&bytes)){return Err("readset addressed identity mismatch".into());}
    let charge=bytes.len().saturating_mul(3)+256;if self.bytes.saturating_add(charge)>BUDGET||self.encoded.saturating_add(bytes.len())>ENCODED_BUDGET{return Err("readset restore byte bound".into());}self.bytes+=charge;self.encoded+=bytes.len();
    let wire:WireNode=serde_json::from_slice(&bytes).map_err(|e|e.to_string())?;if wire.version!=1||wire.sources.len()>64||wire.children.len()>256{return Err("readset node shape mismatch".into());}
    for child in &wire.children{if !self.wire.contains_key(&child.locator()){pending.insert(child.locator(),child.clone());}}
    self.wire.insert(descriptor.locator(),wire);
   }
  }Ok(())
 }
 fn node(&mut self,descriptor:&QueryResultDescriptor,depth:usize)->Result<Arc<ReadNode>,String>{
  if depth>256||self.memo.len()>=8192{return Err("readset restore node bound".into());}
  if let Some(node)=self.memo.get(&descriptor.locator()){return Ok(Arc::clone(node));}
  let wire=self.wire.remove(&descriptor.locator()).ok_or("readset cycle or missing staged child")?;
  let mut roots=Vec::with_capacity(wire.sources.len()+wire.children.len());
  for(path,digest)in wire.sources{roots.push(ReadRoot::Source(normalize(self.project.join(path)),digest));}
  for child in wire.children{roots.push(ReadRoot::Node(self.node(&child,depth+1)?));}
  let node=DependencyReads::compose(roots);self.memo.insert(descriptor.locator(),Arc::clone(&node));Ok(node)
 }
}
