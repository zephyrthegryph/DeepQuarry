//! Tracked source-leaf reads for ordered include occurrence results.
//! Dependencies come exclusively from the expansion recorder's cached readset.
use super::*;
use salsa::Setter;
const LIMIT:usize=16*1024*1024;
static FRONTIERS:AtomicU64=AtomicU64::new(1);
/// Cache-issued authority for one exact accepted source inventory. This is an
/// ephemeral capability, never an output identity or durable semantic proof.
#[derive(Clone,Copy,Debug)]
pub struct SourceFrontier { id:u64 }

#[salsa::input]
struct SourceLeaf {#[returns(ref)] path:PathBuf,digest:Option<[u8;32]>}
#[salsa::input]
struct IncludeInput {#[returns(ref)] reads:Vec<(SourceLeaf,[u8;32])>}
#[salsa::input]
struct TreeInput {#[returns(ref)] reads:Vec<(SourceLeaf,[u8;32])>,#[returns(ref)] children:Vec<TreeInput>,#[returns(ref)] results:Vec<(ResultInput,[u8;32])>,acyclic:bool}
#[salsa::input]
struct ResultInput {reads:TreeInput,effect:[u8;32],expected_macro:[u8;32],current_macro:[u8;32]}
#[salsa::input]
struct ProgramInput {#[returns(ref)] source:Arc<str>}
#[salsa::input]
struct LicenseScope {#[returns(ref)] path:PathBuf}
#[salsa::tracked]
fn ordered_program(db:&dyn IncludeDb,input:ProgramInput)->Arc<LogicalProgram>{
 Arc::new(LogicalProgram::new(logical_lines(&strip_source_comments(input.source(db)))))
}
#[salsa::db]
trait IncludeDb:salsa::Database{}
#[salsa::db]
#[derive(Clone,Default)]
struct Database {storage:salsa::Storage<Self>}
#[salsa::db]
impl salsa::Database for Database{}
#[salsa::db]
impl IncludeDb for Database{}
#[salsa::tracked]
fn current(db:&dyn IncludeDb,input:IncludeInput)->bool{input.reads(db).iter().all(|(leaf,expected)|*leaf.digest(db)==Some(*expected))}
#[salsa::tracked]
fn current_tree(db:&dyn IncludeDb,input:TreeInput)->bool{*input.acyclic(db)&&input.reads(db).iter().all(|(leaf,expected)|*leaf.digest(db)==Some(*expected))&&input.children(db).iter().all(|child|*current_tree(db,*child))&&input.results(db).iter().all(|(result,expected)|*current_result(db,*result)==Some(*expected))}
#[salsa::tracked]
fn current_result(db:&dyn IncludeDb,input:ResultInput)->Option<[u8;32]>{(*input.expected_macro(db)==*input.current_macro(db)&&*current_tree(db,*input.reads(db))).then_some(*input.effect(db))}
/// Current license identity is separate from semantic effects. A child may
/// converge in emitted bytes while adding a newly observed macro dependency.
#[salsa::tracked]
fn tree_license(db:&dyn IncludeDb,input:TreeInput,scope:LicenseScope)->[u8;32]{
 let mut hash=Sha256::new();hash.update(b"ordered-current-read-license-v1");
 for(leaf,expected)in input.reads(db){hash.update([0]);let path=leaf.path(db);let relative=path.strip_prefix(scope.path(db));hash.update([u8::from(relative.is_err())]);let name=relative.unwrap_or(path).to_string_lossy().replace('\\',"/");hash.update((name.len()as u64).to_le_bytes());hash.update(name.as_bytes());hash.update(expected);}
 for child in input.children(db){hash.update([1]);hash.update(*tree_license(db,*child,scope));}
 for(result,effect)in input.results(db){hash.update([2]);hash.update(effect);hash.update(*result.expected_macro(db));hash.update(*tree_license(db,*result.reads(db),scope));}hash.finalize().into()
}
#[derive(Default)]
pub(super) struct IncludeQueries {
 db:Database,sources:BTreeMap<PathBuf,SourceLeaf>,nodes:BTreeMap<[u8;32],Node>,trees:BTreeMap<[u8;32],TreeInput>,results:BTreeMap<[u8;32],ResultInput>,programs:ProgramQueries,
 licence_scope:Option<(PathBuf,LicenseScope)>,bytes:usize,frontier:Option<u64>,armed:bool,active:bool,pub hits:usize,pub validations:usize,pub invalidated:usize,
}
struct Node {input:IncludeInput,dependencies:BTreeSet<PathBuf>}
/// Decoded parser residency is disposable and independent of the source/readset
/// database. Evicting text cannot revoke a verified source frontier or force
/// unrelated include dependency metadata out of its bounded arena.
#[derive(Default)]
struct ProgramQueries {db:Database,inputs:BTreeMap<[u8;32],ProgramInput>,bytes:usize}
impl ProgramQueries {
 fn current_source(&self,digest:[u8;32],decoded_len:usize)->Option<Arc<str>>{
  let source=self.inputs.get(&digest)?.source(&self.db);
  (source.len()==decoded_len).then(||Arc::clone(source))
 }
 fn program(&mut self,source:&str,digest:[u8;32])->Arc<LogicalProgram>{
  if let Some(input)=self.inputs.get(&digest){return Arc::clone(ordered_program(&self.db,*input));}
  // Source input, stripped logical text and one row per physical line. Admission
  // occurs outside the pure tracked parser; budget pressure never becomes truth.
  let lines=source.bytes().filter(|byte|*byte==b'\n').count().saturating_add(1);
  let charge=source.len().saturating_mul(3).saturating_add(lines.saturating_mul(288)).saturating_add(512);
  const PROGRAM_LIMIT:usize=32*1024*1024;
  if charge>PROGRAM_LIMIT{return Arc::new(LogicalProgram::new(logical_lines(&strip_source_comments(source))));}
  if self.bytes.saturating_add(charge)>PROGRAM_LIMIT{*self=Self::default();}
  let input=ProgramInput::new(&self.db,Arc::<str>::from(source));
  let result=Arc::clone(ordered_program(&self.db,input));
  self.bytes+=charge;self.inputs.insert(digest,input);result
 }
}
impl IncludeQueries {
 pub fn license_identity(&mut self,node:&Arc<dependency_reads::ReadNode>,project:&Path)->Option<[u8;32]>{
  if !self.active{return None;}let scope=if let Some((path,scope))=&self.licence_scope{if path!=project{return None;}*scope}else{
   let charge=project.as_os_str().len().saturating_mul(4)+256;if charge>16*1024||self.bytes.saturating_add(charge)>LIMIT{return None;}self.bytes+=charge;let scope=LicenseScope::new(&self.db,project.to_path_buf());self.licence_scope=Some((project.to_path_buf(),scope));scope
  };let input=self.tree_input(node,0)?;Some(*tree_license(&self.db,input,scope))
 }
 pub fn program(&mut self,source:&str,digest:[u8;32])->Arc<LogicalProgram>{self.programs.program(source,digest)}
 pub fn current_program_source(&self,digest:[u8;32],decoded_len:usize)->Option<Arc<str>>{self.programs.current_source(digest,decoded_len)}
 pub fn clear_programs(&mut self){self.programs=Default::default();}
 pub(super) fn current_composed(&mut self,node:&Arc<dependency_reads::ReadNode>)->Option<bool>{
  if !self.active{return None;}
  let input=self.tree_input(node,0)?;Some(*current_tree(&self.db,input))
 }
 pub fn current_receipt(&mut self,key:[u8;32],dependencies:&BTreeMap<PathBuf,[u8;32]>,base:&Path,stack:&[PathBuf],node:Option<&Arc<dependency_reads::ReadNode>>)->Option<bool>{
  // Reuse the already-required compact receipt map for ancestor membership;
  // source query nodes therefore remain shared across all occurrence stacks.
  if stack.iter().any(|path|dependencies.contains_key(path.strip_prefix(base).unwrap_or(path))){return Some(false);}
  match node{Some(node)=>self.current_composed(node),None=>self.current(key,dependencies,base,stack)}
 }
 fn tree_input(&mut self,node:&Arc<dependency_reads::ReadNode>,depth:usize)->Option<TreeInput>{
  if depth>256{return None;}
  let key=node.identity;
  if let Some(input)=self.trees.get(&key){self.hits+=1;return Some(*input);}
  let mut reads=Vec::new();let mut children=Vec::new();let mut results=Vec::new();
  for part in node.parts(){match part{
   dependency_reads::ReadPart::Source(path,digest)=>{let leaf=*self.sources.get(path)?;if leaf.digest(&self.db).is_none(){return None;}reads.push((leaf,digest));},
   dependency_reads::ReadPart::Legacy(base,relative)=>{for(path,digest)in relative{let path=normalize(base.join(path));let leaf=*self.sources.get(&path)?;if leaf.digest(&self.db).is_none(){return None;}reads.push((leaf,*digest));}},
   dependency_reads::ReadPart::Child(child)=>children.push(self.tree_input(child,depth+1)?),
   dependency_reads::ReadPart::Result(result)=>results.push((self.result_input(result,depth+1)?,result.effect)),
  }}
  let charge=256+reads.capacity()*std::mem::size_of::<(SourceLeaf,[u8;32])>()+children.capacity()*std::mem::size_of::<TreeInput>()+results.capacity()*std::mem::size_of::<(ResultInput,[u8;32])>();if self.bytes.saturating_add(charge)>LIMIT{return None;}
  self.bytes+=charge;self.validations+=1;let input=TreeInput::new(&self.db,reads,children,results,true);self.trees.insert(key,input);Some(input)
 }
 fn result_input(&mut self,result:&Arc<child_results::ChildResult>,depth:usize)->Option<ResultInput>{
  let reads=self.tree_input(&result.current(),depth)?;
  let expected=result.license().expected;
  if let Some(input)=self.results.get(&result.key).copied(){if *input.reads(&self.db)!=reads{input.set_reads(&mut self.db).to(reads);}if *input.expected_macro(&self.db)!=expected{input.set_expected_macro(&mut self.db).to(expected);input.set_current_macro(&mut self.db).to(expected);}return Some(input);}
  if self.bytes.saturating_add(256)>LIMIT{return None;}self.bytes+=256;
  let input=ResultInput::new(&self.db,reads,result.effect,expected,expected);self.results.insert(result.key,input);Some(input)
 }
 pub fn refresh_result(&mut self,result:&Arc<child_results::ChildResult>){let _=self.result_input(result,0);}
 /// A partial verified frontier is not evidence that an unlisted source is
 /// missing. Observe only unknown leaves through the current provider before
 /// retrying the unchanged tracked read tree and its exact macro license.
 pub fn observe_missing_sources(&mut self,node:&Arc<dependency_reads::ReadNode>,mut fingerprint:impl FnMut(&Path)->Result<[u8;32],String>)->bool{
  if !self.active{return false;}
  const WORKSPACE:usize=2*1024*1024;
  let account=Arc::new(dm_work::retained_memory::AllocationAccount::default());
  let Some(_scratch)=account.try_reserve(WORKSPACE,WORKSPACE)else{return false;};
  fn gather(queries:&IncludeQueries,node:&dependency_reads::ReadNode,depth:usize,seen:&mut BTreeSet<[u8;32]>,paths:&mut BTreeSet<PathBuf>,bytes:&mut usize,work:&mut usize)->bool{
   if depth>256||*work>=32768{return false;}*work+=1;
   if seen.contains(&node.identity){return true;}
   *bytes=bytes.saturating_add(128);if *bytes>WORKSPACE{return false;}seen.insert(node.identity);
   fn source(queries:&IncludeQueries,path:&Path,paths:&mut BTreeSet<PathBuf>,bytes:&mut usize)->bool{
    // A present digest was already observed in this expansion. Even if it
    // differs from the old expected digest, keep it: Salsa must reject reuse.
    if queries.sources.get(path).is_some_and(|leaf|leaf.digest(&queries.db).is_some()){return true;}
    if paths.contains(path){return true;}
    *bytes=bytes.saturating_add(path.as_os_str().len().saturating_mul(4)+256);
    if paths.len()>=8192||*bytes>WORKSPACE{return false;}paths.insert(path.to_path_buf());true
   }
   for part in node.parts(){
    *work+=1;if *work>32768{return false;}
    match part{
     dependency_reads::ReadPart::Source(path,_)=>if !source(queries,path,paths,bytes){return false;},
     dependency_reads::ReadPart::Legacy(base,relative)=>for path in relative.keys(){*work+=1;if *work>32768||!source(queries,&normalize(base.join(path)),paths,bytes){return false;}},
     dependency_reads::ReadPart::Child(child)=>if !gather(queries,child,depth+1,seen,paths,bytes,work){return false;},
     dependency_reads::ReadPart::Result(result)=>if !gather(queries,&result.current(),depth+1,seen,paths,bytes,work){return false;},
    }
   }true
  }
  let mut paths=BTreeSet::new();let mut seen=BTreeSet::new();let mut bytes=0;let mut work=0;
  if !gather(self,node,0,&mut seen,&mut paths,&mut bytes,&mut work){return false;}
  let count=paths.len();
  for path in paths{let Ok(digest)=fingerprint(&path)else{return false;};self.observe(path,digest);if !self.active{return false;}}
  if count!=0&&std::env::var_os("DM_BUILD_TRACE").is_some(){eprintln!("DM_BUILD_TRACE include partial frontier authenticated: sources={count} observations={work}");}true
 }
 pub fn result_green(&mut self,result:&Arc<child_results::ChildResult>,current:[u8;32])->Option<bool>{
  if !self.active{return None;}let input=self.result_input(result,0)?;if *input.current_macro(&self.db)!=current{input.set_current_macro(&mut self.db).to(current);}Some(*current_result(&self.db,input)==Some(result.effect))
 }
 pub fn advance(&mut self,sources:BTreeMap<PathBuf,[u8;32]>)->Option<SourceFrontier>{
  let new_bytes:usize=sources.keys().filter(|path|!self.sources.contains_key(*path)).map(|path|path.as_os_str().len()*4+256).sum();
  if self.bytes.saturating_add(new_bytes)>LIMIT{self.armed=false;self.active=false;self.frontier=None;return None;}
  for(path,input)in &self.sources{let value=sources.get(path).copied();if *input.digest(&self.db)!=value{input.set_digest(&mut self.db).to(value);self.invalidated+=1;}}
  for(path,digest)in sources{if !self.sources.contains_key(&path){let leaf=SourceLeaf::new(&self.db,path.clone(),Some(digest));self.sources.insert(path,leaf);}}
  self.bytes+=new_bytes;self.armed=true;Some(self.issue_frontier())
 }
 fn issue_frontier(&mut self)->SourceFrontier{let id=FRONTIERS.fetch_add(1,Ordering::Relaxed);self.frontier=Some(id);SourceFrontier{id}}
 pub fn delta(&mut self,prior:SourceFrontier,changes:Vec<(PathBuf,Option<[u8;32]>)>)->Option<SourceFrontier>{
  if self.frontier!=Some(prior.id){return None;}
  let charge:usize=changes.iter().filter(|(path,_)|!self.sources.contains_key(path)).map(|(path,_)|path.as_os_str().len()*4+256).sum();
  if self.bytes.saturating_add(charge)>LIMIT{self.armed=false;self.active=false;self.frontier=None;return None;}
  for(path,value)in changes{if let Some(input)=self.sources.get(&path){if *input.digest(&self.db)!=value{input.set_digest(&mut self.db).to(value);self.invalidated+=1;}}else{let input=SourceLeaf::new(&self.db,path.clone(),value);self.sources.insert(path,input);}}
  self.bytes+=charge;self.armed=true;Some(self.issue_frontier())
 }
 pub fn observe(&mut self,path:PathBuf,digest:[u8;32]){
  if !self.active{return;}
  if let Some(input)=self.sources.get(&path){if *input.digest(&self.db)!=Some(digest){input.set_digest(&mut self.db).to(Some(digest));self.invalidated+=1;}return;}
  let charge=path.as_os_str().len()*4+256;if self.bytes.saturating_add(charge)>LIMIT{self.active=false;self.frontier=None;return;}
  self.bytes+=charge;let input=SourceLeaf::new(&self.db,path.clone(),Some(digest));self.sources.insert(path,input);
 }
 pub fn accept(&mut self,prior:SourceFrontier,contains:impl Fn(&Path)->bool)->Option<SourceFrontier>{
  if self.frontier!=Some(prior.id){return None;}
  // Only compact roster membership is inspected here; source values and rich
  // query results stay untouched. Removed leaves are explicitly withdrawn.
  for(path,input)in &self.sources{if !contains(path)&&input.digest(&self.db).is_some(){input.set_digest(&mut self.db).to(None);self.invalidated+=1;}}
  Some(self.issue_frontier())
 }
 pub fn start(&mut self){self.active=self.armed;self.armed=false;}
 pub fn bytes(&self)->usize{self.bytes+self.programs.bytes}
 pub fn current(&mut self,key:[u8;32],dependencies:&BTreeMap<PathBuf,[u8;32]>,base:&Path,stack:&[PathBuf])->Option<bool>{
  if !self.active{return None;}
  if let Some(node)=self.nodes.get(&key){if stack.iter().any(|path|node.dependencies.contains(path)){return Some(false);}self.hits+=1;return Some(*current(&self.db,node.input));}
  self.validations+=1;let absolute:BTreeMap<_,_>=dependencies.iter().map(|(path,digest)|(normalize(base.join(path)),*digest)).collect();
  if absolute.keys().any(|path|self.sources.get(path).is_none_or(|leaf|leaf.digest(&self.db).is_none())){return None;}
  if stack.iter().any(|path|absolute.contains_key(path)){return Some(false);}
  let charge=384+absolute.keys().map(|path|path.as_os_str().len()*2+256).sum::<usize>();if self.bytes.saturating_add(charge)>LIMIT{return None;}
  let reads=absolute.iter().map(|(path,digest)|(self.sources[path],*digest)).collect();let input=IncludeInput::new(&self.db,reads);let valid=*current(&self.db,input);
  self.bytes+=charge;self.nodes.insert(key,Node{input,dependencies:absolute.into_keys().collect()});Some(valid)
 }
}
pub(super) fn dependency_identity(dependencies:&BTreeMap<PathBuf,[u8;32]>)->[u8;32]{let mut hash=Sha256::new();hash.update(b"include-recorded-readset-v1");for(path,digest)in dependencies{let name=path.to_string_lossy();hash.update((name.len()as u64).to_le_bytes());hash.update(name.as_bytes());hash.update(digest);}hash.finalize().into()}
pub(super) fn node_key(path:&Path,source:[u8;32],input:[u8;32],dependencies:[u8;32])->[u8;32]{let mut hash=Sha256::new();hash.update(b"include-occurrence-input-v2");let name=path.to_string_lossy();hash.update((name.len()as u64).to_le_bytes());hash.update(name.as_bytes());hash.update(source);hash.update(input);hash.update(dependencies);hash.finalize().into()}
