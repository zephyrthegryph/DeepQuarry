//! Bounded authenticated transport of the expansion recorder's child DAG.
//! These nodes describe reads; current source leaves remain the Salsa authority.
use super::*;
use dm_store::{QueryResults,QueryResultRecord,QueryResultDescriptor,Store};
use dependency_reads::{ReadNode,ReadPart,ReadRoot,DependencyReads};
const NAMESPACE:&str="preprocess-readset-nodes-v1";
const ROW:usize=512*1024;
const BUDGET:usize=16*1024*1024;
#[derive(Serialize,Deserialize)]
struct WireNode{version:u8,sources:Vec<(PathBuf,[u8;32])>,children:Vec<QueryResultDescriptor>}
pub(super) fn publish(store:&Store,node:&Arc<ReadNode>,project:&Path)->Result<QueryResultDescriptor,String>{
    let query=QueryResults::new(store.clone(),NAMESPACE).map_err(|e|e.to_string())?;
    let mut writer=Writer{query,project,memo:BTreeMap::new(),bytes:0};writer.node(node,0)
}
struct Writer<'a>{query:QueryResults,project:&'a Path,memo:BTreeMap<[u8;32],QueryResultDescriptor>,bytes:usize}
impl Writer<'_>{
 fn row(&mut self,sources:Vec<(PathBuf,[u8;32])>,children:Vec<QueryResultDescriptor>)->Result<QueryResultDescriptor,String>{
  let dependencies=children.iter().map(QueryResultDescriptor::locator).collect();
  let payload=serde_json::to_vec(&WireNode{version:1,sources,children}).map_err(|e|e.to_string())?;
  if payload.len()>ROW||self.bytes.saturating_add(payload.len())>BUDGET{return Err("readset transport byte bound".into());}self.bytes+=payload.len();
  let key=format!("{:x}",Sha256::digest(&payload));self.query.publish(&[QueryResultRecord{key,payload,dependencies}],None).map_err(|e|e.to_string())?.pop().ok_or("readset result absent".into())
 }
 fn node(&mut self,node:&Arc<ReadNode>,depth:usize)->Result<QueryResultDescriptor,String>{
  if depth>64||self.memo.len()>=8192{return Err("readset transport node bound".into());}
  if let Some(found)=self.memo.get(&node.identity){return Ok(found.clone());}
  let mut sources=BTreeMap::new();let mut children=Vec::new();
  for part in node.parts(){match part{
   ReadPart::Source(path,digest)=>{let path=path.strip_prefix(self.project).unwrap_or(path).to_path_buf();if sources.insert(path,digest).is_some_and(|old|old!=digest){return Err("conflicting recorded source".into());}},
   ReadPart::Legacy(base,relative)=>{for(path,digest)in relative{let path=normalize(base.join(path));let path=path.strip_prefix(self.project).unwrap_or(&path).to_path_buf();if sources.insert(path,*digest).is_some_and(|old|old!=*digest){return Err("conflicting recorded source".into());}}},
   ReadPart::Child(child)=>children.push(self.node(child,depth+1)?),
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
 let query=QueryResults::new(store.clone(),NAMESPACE).map_err(|e|e.to_string())?;
 let mut reader=Reader{query,project,memo:BTreeMap::new(),bytes:0};reader.node(descriptor,0)
}
struct Reader<'a>{query:QueryResults,project:&'a Path,memo:BTreeMap<String,Arc<ReadNode>>,bytes:usize}
impl Reader<'_>{
 fn node(&mut self,descriptor:&QueryResultDescriptor,depth:usize)->Result<Arc<ReadNode>,String>{
  if depth>256||self.memo.len()>=8192{return Err("readset restore node bound".into());}
  if let Some(node)=self.memo.get(descriptor.key()){return Ok(Arc::clone(node));}
  let bytes=self.query.read_many(std::slice::from_ref(descriptor),ROW,ROW,None).map_err(|e|e.to_string())?.pop().flatten().ok_or("readset child missing")?;
  if descriptor.key()!=format!("{:x}",Sha256::digest(&bytes)){return Err("readset addressed identity mismatch".into());}
  if self.bytes.saturating_add(bytes.len().saturating_mul(3))>BUDGET{return Err("readset restore byte bound".into());}self.bytes+=bytes.len()*3;
  let wire:WireNode=serde_json::from_slice(&bytes).map_err(|e|e.to_string())?;
  if wire.version!=1||wire.sources.len()>64||wire.children.len()>256{return Err("readset node shape mismatch".into());}
  let mut roots=Vec::with_capacity(wire.sources.len()+wire.children.len());
  for(path,digest)in wire.sources{roots.push(ReadRoot::Source(normalize(self.project.join(path)),digest));}
  for child in wire.children{roots.push(ReadRoot::Node(self.node(&child,depth+1)?));}
  let node=DependencyReads::compose(roots);self.memo.insert(descriptor.key().to_owned(),Arc::clone(&node));Ok(node)
 }
}
