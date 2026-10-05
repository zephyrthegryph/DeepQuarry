//! Addressed ordered transition DAGs. A scoped selector owns a compact directory;
//! a reader pins it before loading node metadata or deferred expansion pieces.
use super::*;
use super::ordered_transitions::{Output,Placed,Transition};
use dm_store::{QueryResultDescriptor as Descriptor,QueryResultRecord as Record,QueryResults,Store};
const NODES:&str="preprocess-transition-nodes-v1";
const DIRECTORIES:&str="preprocess-transition-directories-v1";
const ALIASES:&str="preprocess-transition-scopes-v1";
const MAX_NODES:usize=8191;
// A producer stage retains both tree nodes and leaf block roots. Keep their
// combined inventory below its existing8192-member authority bound.
const MAX_OWNED_NODES:usize=MAX_NODES*2/3;
const MAX_ENCODED:usize=16*1024*1024;
#[derive(Serialize,Deserialize)]
struct Wire {#[serde(default)] unit_emission:Option<(usize,[u8;32])>,#[serde(default)] literals:Vec<(usize,usize,[u8;32])>,#[serde(default)] flat_unit:Option<(usize,[u8;32])>,version:u8,compiler:String,effect:[u8;32],license:child_results::MacroLicense,physical_start:usize,source_lines:usize,line_sensitive:bool,conditionals:Vec<[u8;4]>,output:WireOutput}
#[derive(Serialize,Deserialize)]
enum WireOutput {Leaf{family:[u8;32],block:Descriptor},Branch{left:Descriptor,right:Descriptor,left_offset:usize,right_offset:usize}}
#[derive(Serialize,Deserialize)]
struct Directory{version:u8,compiler:String,family:[u8;32],roots:Vec<Descriptor>}
fn descriptor_bytes(descriptor:&Descriptor)->usize{let locator=descriptor.locator();descriptor.key().len()+locator.namespace.len()+locator.name.len()+512}
fn wire_bytes(wire:&Wire)->usize{
 let license=wire.license.names.as_ref().map_or(0,|names|names.len()*std::mem::size_of::<String>()+names.iter().map(|name|name.capacity()).sum::<usize>());
 let output=match &wire.output{WireOutput::Leaf{block,..}=>descriptor_bytes(block),WireOutput::Branch{left,right,..}=>descriptor_bytes(left)+descriptor_bytes(right)};
 wire.literals.capacity()*std::mem::size_of::<(usize,usize,[u8;32])>()+std::mem::size_of::<Wire>()+wire.compiler.capacity()+wire.conditionals.capacity()*4+license+output+256
}
fn publisher(store:&Store,project:&Path,family:[u8;32])->Result<dm_store::ScopedRootPublisher,String>{
 let scope=format!("{}:{:x}",project.to_string_lossy(),Sha256::digest(family));dm_store::ScopedRootPublisher::new(store.clone(),ALIASES,&scope).map_err(|e|e.to_string())
}
struct Writer<'a>{store:&'a Store,query:QueryResults,stage:dm_store::ProducerStage,memo:BTreeMap<usize,Descriptor>,pending:Vec<Record>,bytes:usize,total:usize,direct_leaf:bool}
impl Writer<'_>{
 fn flush(&mut self)->Result<(),PublicationError>{if !self.pending.is_empty(){self.query.publish_owned(&self.pending,&self.stage,None).map_err(PublicationError::from)?;self.pending.clear();self.bytes=0;}Ok(())}
 fn node(&mut self,node:&Arc<Transition>,depth:usize)->Result<Descriptor,PublicationError>{
  let address=Arc::as_ptr(node)as usize;if let Some(value)=self.memo.get(&address){return Ok(value.clone());}
  if depth>32||self.memo.len()>=MAX_OWNED_NODES{return Err("transition DAG bound".into());}
  let(output,dependencies)=match &node.output{
   Output::Leaf{family,value}=>{let block=if let Some(block)=ordered_blocks_disk::carry_block(self.store,*family,value,&self.stage)?{block}else if self.direct_leaf{ordered_blocks_disk::prepare_roots_into(self.store,*family,std::slice::from_ref(value),&self.stage)?.pop().ok_or("transition leaf root missing")?}else{let pending=ordered_blocks_disk::prepare(self.store,*family,std::slice::from_ref(value))?;pending.transfer(self.store,&self.stage)?.pop().ok_or("transition leaf root missing")?};(WireOutput::Leaf{family:*family,block:block.clone()},vec![block.locator()])},
   Output::Branch(left,right)=>{let l=self.node(&left.node,depth+1)?;let r=self.node(&right.node,depth+1)?;(WireOutput::Branch{left:l.clone(),right:r.clone(),left_offset:left.offset,right_offset:right.offset},vec![l.locator(),r.locator()])}
  };
  let wire=Wire{unit_emission:node.unit_emission,literals:node.literals.to_vec(),flat_unit:node.flat_unit,version:1,compiler:cache_compiler_fingerprint(),effect:node.result.effect,license:node.result.license(),physical_start:node.physical_start,source_lines:node.source_lines,line_sensitive:node.line_sensitive,conditionals:node.conditionals.iter().map(|c|[c.parent_active as u8,c.branch_taken as u8,c.active as u8,c.else_seen as u8]).collect(),output};
  let payload=serde_json::to_vec(&wire).map_err(|e|e.to_string())?;if payload.len()>1024*1024{return Err("transition node payload bound".into());}
  self.total=self.total.saturating_add(payload.len()+1024);if self.total>MAX_ENCODED{return Err("transition encoded DAG bound".into());}
  if self.bytes.saturating_add(payload.len()+1024)>4*1024*1024||self.pending.len()>=128{self.flush()?;}
  let record=Record{key:format!("{:x}",Sha256::digest(&payload)),payload,dependencies};let descriptor=self.query.planned_descriptor(&record).map_err(|e|e.to_string())?;
  self.bytes+=record.payload.len()+1024;self.pending.push(record);self.memo.insert(address,descriptor.clone());Ok(descriptor)
 }
}
fn writer(store:&Store)->Result<Writer<'_>,String>{Ok(Writer{store,query:QueryResults::new(store.clone(),NODES).map_err(|e|e.to_string())?,stage:store.begin_producer_stage(None).map_err(|e|e.to_string())?,memo:BTreeMap::new(),pending:Vec::new(),bytes:0,total:0,direct_leaf:true})}
fn finish_window(writer:&mut Writer<'_>,publishers:&mut Vec<dm_store::ScopedRootPublisher>,witnesses:&mut Vec<dm_store::ReadWitness>)->Result<(),String>{
 if witnesses.is_empty(){return Ok(());}
 let _pins=dm_store::ScopedRootPublisher::publish_many(publishers,witnesses,None).map_err(|e|e.to_string())?;
 writer.stage.mark_complete_packed_members(None).map_err(|e|e.to_string())?;
 publishers.clear();witnesses.clear();Ok(())
}
/// One immutable publication invocation shares exact node descriptors while its
/// bounded writer stage owns their closures. Window rotation publishes all roots
/// before releasing that memo; no validity flag or cross-request pointer escapes.
pub(super) fn publish_many(store:&Store,requests:&[(PathBuf,[u8;32],Vec<Arc<Transition>>)]) ->Result<(),String>{
 let mut writer=writer(store)?;let mut publishers=Vec::new();let mut witnesses=Vec::new();
 for(project,family,rows)in requests{
  if !witnesses.is_empty()&&(witnesses.len()==32||writer.stage.retained_bytes().saturating_add(writer.memo.len()*1024)>4*1024*1024){finish_window(&mut writer,&mut publishers,&mut witnesses)?;writer=self::writer(store)?;}
  let roots=match rows.iter().map(|row|writer.node(row,0)).collect::<Result<Vec<_>,_>>(){
   Ok(roots)=>roots,
   Err(error)if error.is_capacity()||( !witnesses.is_empty()&&matches!(&error,PublicationError::Message(message)if message=="transition DAG bound"||message=="transition encoded DAG bound"))=>{
    // Complete accepted families before rotating; the rejected partial stage
    // is never advertised. A single large family collapses leaf closures in
    // bounded local stages on this one retry, retaining only their roots.
    let collapse=error.is_capacity();
    finish_window(&mut writer,&mut publishers,&mut witnesses)?;writer=self::writer(store)?;writer.direct_leaf=!collapse;
    rows.iter().map(|row|writer.node(row,0)).collect::<Result<Vec<_>,_>>()?
   },
   Err(error)=>return Err(error.into()),
  };writer.flush()?;
  let directory=Directory{version:1,compiler:cache_compiler_fingerprint(),family:*family,roots};let payload=serde_json::to_vec(&directory).map_err(|e|e.to_string())?;if payload.len()>32*1024{return Err("transition directory bound".into());}
  let name=format!("{:x}",Sha256::digest(&payload));let packed=dm_store::PackedRecords::new(store.clone(),DIRECTORIES).map_err(|e|e.to_string())?;let key=packed.locator_key(&name);
  let edges=BTreeMap::from([(key.clone(),directory.roots.iter().map(Descriptor::locator).collect())]);
  if packed.write_many_owned(&[(name,payload)],&edges,&writer.stage,None).map_err(|e|e.to_string())?!=dm_store::Commit::Applied{return Err("transition directory publication conflict".into());}
  let observed=store.witness_many(&[key],4096,None).map_err(|e|e.to_string())?;witnesses.push(observed.into_iter().next().ok_or("transition directory witness missing")?);publishers.push(publisher(store,project,*family)?);
 }
 finish_window(&mut writer,&mut publishers,&mut witnesses)
}
pub(super) fn read(store:&Store,project:&Path,family:[u8;32],queries:&mut include_queries::IncludeQueries)->Result<Vec<Arc<Transition>>,String>{
 let Some(pin)=publisher(store,project,family)?.pin_current(None).map_err(|e|e.to_string())? else{return Ok(Vec::new());};
 let packed=dm_store::PackedRecords::new(store.clone(),DIRECTORIES).map_err(|e|e.to_string())?;let key=pin.root();
 if packed.locator_key(&key.name)!=*key{return Err("transition directory namespace mismatch".into());}
 let bytes=packed.read_many(&[key.name.clone()],32*1024,32*1024,None).map_err(|e|e.to_string())?.pop().flatten().ok_or("transition directory missing")?;
 if key.name!=format!("{:x}",Sha256::digest(&bytes)){return Err("transition directory address mismatch".into());}
 let directory:Directory=serde_json::from_slice(&bytes).map_err(|e|e.to_string())?;if directory.version!=1||directory.compiler!=cache_compiler_fingerprint()||directory.family!=family||directory.roots.len()>2{return Err("transition directory identity".into());}
 let query=QueryResults::new(store.clone(),NODES).map_err(|e|e.to_string())?;let mut frontier=directory.roots.clone();let mut wires=BTreeMap::<String,Wire>::new();let mut total=0usize;let mut decoded=0usize;
 while !frontier.is_empty(){let mut next=Vec::new();for batch in frontier.chunks(8){let values=query.read_many(batch,1024*1024,8*1024*1024,None).map_err(|e|e.to_string())?;for(descriptor,payload)in batch.iter().zip(values){if wires.contains_key(descriptor.key()){continue;}let payload=payload.ok_or("transition node missing")?;total=total.saturating_add(payload.len()+1024);if total>MAX_ENCODED||wires.len()>=MAX_NODES{return Err("transition restore bound".into());}
 if descriptor.key()!=format!("{:x}",Sha256::digest(&payload)){return Err("transition node address".into());}let wire:Wire=serde_json::from_slice(&payload).map_err(|e|e.to_string())?;decoded=decoded.saturating_add(wire_bytes(&wire));if decoded>16*1024*1024||wire.license.names.as_ref().is_some_and(|names|names.len()>8192){return Err("transition decoded metadata bound".into());}if wire.version!=1||wire.compiler!=cache_compiler_fingerprint()||wire.source_lines>64*1024||wire.conditionals.len()>1024||wire.conditionals.iter().flatten().any(|v|*v>1){return Err("transition node shape".into());}
 if let WireOutput::Branch{left,right,..}=&wire.output{next.push(left.clone());next.push(right.clone());}wires.insert(descriptor.key().to_owned(),wire);
 }}next.retain(|d|!wires.contains_key(d.key()));if next.len()>MAX_NODES{return Err("transition frontier bound".into());}frontier=next;}
 fn build(descriptor:&Descriptor,wires:&BTreeMap<String,Wire>,memo:&mut BTreeMap<String,Arc<Transition>>,store:&Store,project:&Path,pin:&dm_store::RootPin,queries:&mut include_queries::IncludeQueries,live:&mut usize,depth:usize)->Result<Arc<Transition>,String>{
  if let Some(value)=memo.get(descriptor.key()){return Ok(value.clone());}if depth>32{return Err("transition cycle/depth bound".into());}let wire=wires.get(descriptor.key()).ok_or("transition child absent")?;
  let(output,reads,charge)=match &wire.output{
   WireOutput::Leaf{family,block}=>{let mut values=ordered_blocks_disk::read_descriptors(store,*family,std::slice::from_ref(block),project,Some(pin))?;let mut value=values.pop().ok_or("transition leaf missing")?;if value.effect!=Some(wire.effect)||value.source_lines!=wire.source_lines||(wire.line_sensitive&&value.physical_start!=wire.physical_start)||value.line_sensitive!=wire.line_sensitive||value.receipt.input_digest!=wire.license.expected||value.receipt.macro_dependencies.as_deref()!=wire.license.names.as_deref(){return Err("transition leaf license mismatch".into());}let reads=value.receipt.dependency_node.clone().ok_or("transition leaf lacks readset")?;
    // Deferred text is not a retained allocation. The replay boundary separately
    // reserves/authenticates its emitted rope before committing any effects.
    value.charge=value.layouts.iter().map(output_segments::PieceLayout::bytes).sum::<usize>()+value.receipt.resident_bytes()+value.backing.len()*1024+value.pin.as_ref().map_or(0,dm_store::RootPin::retained_bytes)+1024;let charge=value.charge;*live=live.saturating_add(charge);if *live>48*1024*1024{return Err("transition decoded leaf window bound".into());}(Output::Leaf{family:*family,value:Arc::new(value)},reads,charge)},
   WireOutput::Branch{left,right,left_offset,right_offset}=>{let l=build(left,wires,memo,store,project,pin,queries,live,depth+1)?;let r=build(right,wires,memo,store,project,pin,queries,live,depth+1)?;if *left_offset!=0||*right_offset!=l.source_lines||l.source_lines.checked_add(r.source_lines)!=Some(wire.source_lines)||wire.line_sensitive!=(l.line_sensitive||r.line_sensitive){return Err("transition branch extent".into());}
    let mut hash=Sha256::new();hash.update(b"ordered-transition-effect-v1");hash.update(l.result.effect);hash.update(r.result.effect);let effect:[u8;32]=hash.finalize().into();if effect!=wire.effect{return Err("transition branch effect mismatch".into());}
    let reads=dependency_reads::DependencyReads::compose(vec![dependency_reads::ReadRoot::Node(l.result.current()),dependency_reads::ReadRoot::Node(r.result.current())]);let charge=l.charge.saturating_add(r.charge);(Output::Branch(Placed{node:l,offset:*left_offset},Placed{node:r,offset:*right_offset}),reads,charge)}
  };
  let result=child_results::ChildResult::restore(wire.effect,reads.clone(),wire.license.clone()).ok_or("transition runtime slot unavailable")?;*live=live.saturating_add(result.license_budget+1024);if *live>48*1024*1024{return Err("transition decoded node window bound".into());}let charge=charge.saturating_add(result.license_budget+1024).saturating_add(wire.literals.len()*std::mem::size_of::<(usize,usize,[u8;32])>());if charge>64*1024*1024{return Err("transition retained bound".into());}
  let certificate=queries.license_identity(&reads,project).ok_or("transition query admission")?;let value=Arc::new(Transition{unit_emission:wire.unit_emission,literals:wire.literals.clone().into(),flat_unit:wire.flat_unit,certificate,output,result,physical_start:wire.physical_start,source_lines:wire.source_lines,line_sensitive:wire.line_sensitive,conditionals:wire.conditionals.iter().map(|c|Conditional{parent_active:c[0]!=0,branch_taken:c[1]!=0,active:c[2]!=0,else_seen:c[3]!=0}).collect(),charge});memo.insert(descriptor.key().to_owned(),value.clone());Ok(value)
 }
 let mut memo=BTreeMap::new();let mut live=0;directory.roots.iter().map(|root|build(root,&wires,&mut memo,store,project,&pin,queries,&mut live,0)).collect()
}

