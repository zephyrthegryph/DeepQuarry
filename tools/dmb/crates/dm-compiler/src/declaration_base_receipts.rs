//! Current immutable syntax producer projections for allocation-base inputs.
//! Weak source handles license only acceleration; all result keys are content.
use super::*;
use std::sync::Weak;
const LIMIT:usize=16*1024*1024;
#[derive(Default)]
pub(crate) struct Receipts {rows:HashMap<usize,(Weak<dm_syntax::AstFile>,Arc<Receipt>,usize,u64)>,bytes:usize,clock:u64}
struct Observation {path:String,explicit:String,result:[u8;32]}
struct Receipt {full_atoms:Vec<[u8;32]>,alias_reads:Vec<(String,Option<String>)>,normalized:Option<Arc<dm_syntax::AstFile>>,declarations:Vec<[u8;32]>,references:Vec<String>,owners:Vec<String>,observations:Vec<Observation>}
fn field(hash:&mut Sha256,text:&str){hash.update((text.len() as u64).to_le_bytes());hash.update(text.as_bytes());}
fn declarations(hash:&mut Sha256,items:&[Item],references:&mut Vec<String>){
 for item in items{
  if matches!(item.kind,ItemKind::Proc|ItemKind::Verb){continue;}
  hash.update([item.kind as u8]);field(hash,&item.header);
  if let Some((_,value))=item.header.split_once('='){
   if value.contains("/proc")||value.contains("/verb")||value.contains("::")||value.trim_start().starts_with('/') {references.push(value.to_owned());}
  }
  declarations(hash,&item.children,references);hash.update([255]);
 }
}
fn observe(items:&[Item],owner:&str,rows:&mut Vec<Observation>){
 for item in items{
  if matches!(item.kind,ItemKind::Proc|ItemKind::Verb){
   let raw=item.header.split('(').next().unwrap_or("").trim();
   let path=if raw.starts_with('/'){raw.to_owned()}else{format!("{owner}/{}",raw.trim_start_matches('/'))};
   let explicit=if raw.starts_with('/'){path.clone()}else{format!("{owner}/{}/{}",if item.kind==ItemKind::Verb{"verb"}else{"proc"},raw.trim_start_matches("proc/").trim_start_matches("verb/"))};
   let mut hash=Sha256::new();hash.update(b"declaration-target-observation-v1");field(&mut hash,&item.header);
   declarations(&mut hash,&item.children,&mut Vec::new());
   rows.push(Observation{path,explicit,result:hash.finalize().into()});
  }else{observe(&item.children,if item.kind==ItemKind::Type{item.header.trim()}else{owner},rows);}
 }
}
fn derive(items:&[Item])->Receipt{
 let mut atoms=Vec::new();let mut references=Vec::new();
 for item in items.iter().filter(|item|!matches!(item.kind,ItemKind::Proc|ItemKind::Verb)){
  let mut hash=Sha256::new();hash.update(b"declaration-semantic-atom-v1");
  declarations(&mut hash,std::slice::from_ref(item),&mut references);atoms.push(hash.finalize().into());
 }
 let mut owners=Vec::new();let mut seen=HashSet::new();
 for item in items.iter().filter(|item|matches!(item.kind,ItemKind::Proc|ItemKind::Verb)){
  let raw=item.header.split('(').next().unwrap_or("").trim().trim_end_matches('/');
  let owner=raw.rsplit_once("/proc/").or_else(||raw.rsplit_once("/verb/")).or_else(||raw.rsplit_once('/')).map(|(owner,_)|owner).unwrap_or("");
  if !owner.is_empty()&&!matches!(owner,"/proc"|"/verb"|"/world")&&seen.insert(owner){owners.push(owner.to_owned());}
 }
 let mut observations=Vec::new();observe(items,"",&mut observations);
 Receipt{full_atoms:full_atoms(items),alias_reads:Vec::new(),normalized:None,declarations:atoms,references,owners,observations}
}
fn full_atoms(items:&[Item])->Vec<[u8;32]>{
 fn node(hash:&mut Sha256,item:&Item){hash.update([item.kind as u8]);field(hash,&item.header);hash.update((item.children.len() as u64).to_le_bytes());for child in &item.children{node(hash,child);}}
 items.iter().map(|item|{let mut hash=Sha256::new();hash.update(b"skeleton-semantic-node-v1");node(&mut hash,item);hash.finalize().into()}).collect()
}
fn derive_current(ast:&Arc<dm_syntax::AstFile>,modified:&ModifiedTypes)->Receipt{
 fn reads(items:&[Item],modified:&ModifiedTypes,out:&mut BTreeMap<String,Option<String>>){
  for item in items{
   // No modified type can be read without an initializer brace. This lexical
   // guard avoids tokenizing every unrelated compact header even on misses.
   if item.header.contains('{'){for span in modified_spans(&item.header){let key=modified_key(&item.header[span.range()]);out.entry(key.clone()).or_insert_with(||modified.aliases.get(&key).cloned());}}
   reads(&item.children,modified,out);
  }
 }
 let mut observed=BTreeMap::new();reads(&ast.items,modified,&mut observed);
 let normalized=if observed.values().any(Option::is_some){let mut current=ast.as_ref().clone();rewrite_modified_items(&mut current.items,modified);Some(Arc::new(current))}else{None};
 let mut receipt=derive(normalized.as_deref().unwrap_or(ast.as_ref()).items.as_slice());
 receipt.alias_reads=observed.into_iter().collect();receipt.normalized=normalized;receipt
}
fn ast_bytes(ast:&dm_syntax::AstFile)->usize{
 fn nodes(items:&Vec<Item>)->usize{items.capacity()*std::mem::size_of::<Item>()+items.iter().map(|item|item.header.capacity()+nodes(&item.children)).sum::<usize>()}
 nodes(&ast.items)+ast.tokens.capacity()*std::mem::size_of::<dm_syntax::Token>()+ast.tokens.iter().map(|token|token.text.capacity()).sum::<usize>()
  +ast.diagnostics.capacity()*std::mem::size_of::<dm_syntax::Diagnostic>()
  +ast.diagnostics.iter().map(|diagnostic|diagnostic.message.capacity()).sum::<usize>()
  +std::mem::size_of::<dm_syntax::AstFile>()+64
}
impl Receipt{
 fn charge(&self)->usize{std::mem::size_of::<Self>()+std::mem::size_of::<dm_syntax::AstFile>()+64+self.full_atoms.capacity()*32+self.alias_reads.capacity()*std::mem::size_of::<(String,Option<String>)>()+self.alias_reads.iter().map(|(key,value)|key.capacity()+value.as_ref().map_or(0,String::capacity)).sum::<usize>()+self.normalized.as_ref().map_or(0,|ast|ast_bytes(ast))+self.declarations.capacity()*32+self.references.capacity()*std::mem::size_of::<String>()+self.owners.capacity()*std::mem::size_of::<String>()+self.observations.capacity()*std::mem::size_of::<Observation>()+self.references.iter().chain(&self.owners).map(String::capacity).sum::<usize>()+self.observations.iter().map(|row|row.path.capacity()+row.explicit.capacity()).sum::<usize>()}
}
impl Receipts{
 pub(crate) fn clear(&mut self){*self=Self::default();}
 pub(crate) fn resident_bytes(&self)->usize{self.bytes+self.rows.capacity()*(std::mem::size_of::<(usize,(Weak<dm_syntax::AstFile>,Arc<Receipt>,usize,u64))>()+16)}
 fn current(&mut self,ast:&Arc<dm_syntax::AstFile>,modified:&ModifiedTypes)->Arc<Receipt>{
  let address=Arc::as_ptr(ast) as usize;
  if let Some((source,receipt,_,_))=self.rows.get(&address){
   if source.upgrade().is_some_and(|old|Arc::ptr_eq(&old,ast))&&receipt.alias_reads.iter().all(|(key,value)|modified.aliases.get(key)==value.as_ref()){return Arc::clone(receipt);}
  }
  if let Some((_,_,bytes,_))=self.rows.remove(&address){self.bytes=self.bytes.saturating_sub(bytes);}
  let receipt=Arc::new(derive_current(ast,modified));let charge=receipt.charge();
  if charge<=LIMIT/2{
   while self.resident_bytes().saturating_add(charge+256)>LIMIT&&!self.rows.is_empty(){
    let oldest=self.rows.iter().min_by_key(|(_,(_,_,_,age))|*age).map(|(address,_)|*address).unwrap();
    if let Some((_,_,bytes,_))=self.rows.remove(&oldest){self.bytes=self.bytes.saturating_sub(bytes);}
   }
   if self.rows.len()==self.rows.capacity(){self.rows.reserve(1);}
   if self.resident_bytes()>LIMIT{self.clear();}
   if self.resident_bytes().saturating_add(charge)<=LIMIT{
    self.clock=self.clock.saturating_add(1);self.bytes+=charge;
    self.rows.insert(address,(Arc::downgrade(ast),Arc::clone(&receipt),charge,self.clock));
   }
  }
  receipt
 }
 pub(super) fn normalize(&mut self,fragments:Vec<(usize,Arc<dm_syntax::AstFile>)>,modified:&ModifiedTypes)->Vec<(usize,Arc<dm_syntax::AstFile>)>{
  fragments.into_iter().map(|(offset,ast)|{let receipt=self.current(&ast,modified);(offset,receipt.normalized.as_ref().map_or(ast,Arc::clone))}).collect()
 }
 pub(super) fn skeleton_key(&mut self,fragments:&[(usize,Arc<dm_syntax::AstFile>)],modified:&ModifiedTypes,builtins:&[u8],world:&str,resources:&HashMap<String,u32>,debug:bool)->String{
  let mut hash=Sha256::new();hash.update(b"canonical-skeleton-semantic-blocks-v4");hash.update(env!("DM_EMISSION_FINGERPRINT"));hash.update(Sha256::digest(builtins));field(&mut hash,world);hash.update([u8::from(debug)]);
  let mut blocks=SemanticBlocks::default();
  for(_,ast)in fragments{let receipt=self.current(ast,modified);for atom in &receipt.full_atoms{blocks.push(&mut hash,atom);}}
  blocks.finish(&mut hash);hash.update([252]);
  let mut modified_blocks=SemanticBlocks::default();for atom in full_atoms(&modified.declarations){modified_blocks.push(&mut hash,&atom);}modified_blocks.finish(&mut hash);
  hash.update([253]);let mut ordered:Vec<_>=resources.iter().collect();ordered.sort_by(|a,b|a.0.cmp(b.0));for(name,id)in ordered{field(&mut hash,name);hash.update(id.to_le_bytes());}
  format!("{:x}",hash.finalize())
 }
 pub(super) fn key(&mut self,fragments:&[(usize,Arc<dm_syntax::AstFile>)],modified:&ModifiedTypes,builtins:&[u8],world:&str,resources:&HashMap<String,u32>,debug:bool)->String{
  let mut hash=Sha256::new();hash.update(b"declaration-allocation-semantic-block-inputs-v5");hash.update(env!("DM_EMISSION_FINGERPRINT"));hash.update(Sha256::digest(builtins));field(&mut hash,world);hash.update([u8::from(debug)]);
  // First compose declaration fields and reference names without retaining all
  // source projections. A second demand pass selects exact named observations.
  let mut references=HashSet::new();let mut seen_owners=HashSet::new();
  let mut owner_root=Sha256::new();owner_root.update(b"declaration-implicit-owner-order-v1");
  let mut blocks=SemanticBlocks::default();
  for (_,ast) in fragments{
   let receipt=self.current(ast,modified);
   for atom in &receipt.declarations{blocks.push(&mut hash,atom);}
   for owner in &receipt.owners{if seen_owners.insert(owner.clone()){field(&mut owner_root,owner);}}
   for value in &receipt.references{absolute_names(value,&mut references);}
  }
  // Flush at this semantic boundary, never at an expanded source shard edge.
  blocks.finish(&mut hash);hash.update([252]);hash.update(owner_root.finalize());
  let modified_receipt=derive(&modified.declarations);let mut modified_blocks=SemanticBlocks::default();
  for atom in &modified_receipt.declarations{modified_blocks.push(&mut hash,atom);}
  modified_blocks.finish(&mut hash);
  for value in &modified_receipt.references{absolute_names(value,&mut references);}
  hash.update([254]);
  if !references.is_empty(){for (_,ast) in fragments{let receipt=self.current(ast,modified);for row in &receipt.observations{if references.contains(&row.path)||references.contains(&row.explicit){hash.update(row.result);}}}}
  hash.update([253]);let mut resources:Vec<_>=resources.iter().collect();resources.sort_by(|a,b|a.0.cmp(b.0));
  for(name,id)in resources{field(&mut hash,name);hash.update(id.to_le_bytes());}
  format!("{:x}",hash.finalize())
 }
}
fn absolute_names(value:&str,result:&mut HashSet<String>){
 let bytes=value.as_bytes();let mut at=0;
 while at<bytes.len(){if bytes[at]!=b'/'{at+=1;continue;}let first=at;at+=1;while at<bytes.len()&&(bytes[at].is_ascii_alphanumeric()||matches!(bytes[at],b'/'|b'_')){at+=1;}result.insert(value[first..at].to_owned());}
}

/// One streaming block accumulator for the current ordered semantic atoms.
/// Empty source fragments produce no atom/block and therefore no input edge.
#[derive(Default)]
struct SemanticBlocks {count:usize,hash:Sha256}
impl SemanticBlocks {
 fn push(&mut self,output:&mut Sha256,atom:&[u8;32]){
  if self.count==0{self.hash.update(b"declaration-semantic-block-v1");}
  self.hash.update(atom);self.count+=1;
  if crate::content_hash::ordered_anchor_boundary(self.count,64,1024,atom){self.finish(output);}
 }
 fn finish(&mut self,output:&mut Sha256){
  if self.count==0{return;}
  output.update((self.count as u64).to_le_bytes());
  output.update(std::mem::take(&mut self.hash).finalize());self.count=0;
 }
}
