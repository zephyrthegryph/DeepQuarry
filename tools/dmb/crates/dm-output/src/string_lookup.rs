//! Exact same-producer string equality index. Filter policies are evaluated at
//! demand; a missing immutable page is an error, never a negative observation.
use std::{io,sync::{Arc,Mutex},collections::HashMap};
use serde::{Serialize,Deserialize};
use sha2::{Digest,Sha256};
use dm_store::{Store,QueryResults,QueryResultDescriptor,QueryResultRecord,ProducerStage};
use byond_dmb::{dmb::DmString,shared_bytes::SharedBytes};
use crate::retained_memory::{AllocationAccount,AllocationReservation,RetainedMemoryLedger};
const ROW:usize=1024*1024;
const RESULTS:&str="physical-string-lookup-results-v1";
const BRANCH_RESULTS:&str="physical-string-lookup-branches-v1";
fn legacy_version()->u8{1}
fn all_shards()->[u8;32]{[255;32]}
#[derive(Clone,Serialize,Deserialize)]
pub(crate) struct LookupRoot {pub count:usize,pub result:QueryResultDescriptor,#[serde(default="legacy_version")]version:u8,#[serde(default)]height:u8,#[serde(default="all_shards")]shards:[u8;32],#[serde(default)]has_summary:bool}
#[derive(Serialize,Deserialize)]
struct Branch {version:u8,count:usize,height:u8,shards:[u8;32],children:[LookupRoot;2]}
fn presence(shards:&[Option<ShardRef>])->[u8;32]{let mut bits=[0u8;32];for(i,shard)in shards.iter().enumerate(){if shard.is_some(){bits[i/8]|=1<<(i%8);}}bits}
fn joined_presence(left:[u8;32],right:[u8;32])->[u8;32]{let mut bits=[0u8;32];for i in 0..32{bits[i]=left[i]|right[i];}bits}
#[derive(Serialize,Deserialize)]
struct Root {version:u8,count:usize,#[serde(deserialize_with="bounded256")]shards:Vec<Option<ShardRef>>}
#[derive(Clone,Serialize,Deserialize)]
struct ShardRef {count:usize,result:QueryResultDescriptor}
#[derive(Serialize,Deserialize)]
struct Shard {version:u8,shard:u8,#[serde(deserialize_with="bounded1024")]leaves:Vec<LeafRef>}
#[derive(Clone,Serialize,Deserialize)]
struct LeafRef {min:[u8;32],max:[u8;32],count:usize,result:QueryResultDescriptor}
#[derive(Clone,Serialize,Deserialize)]
struct Candidate {digest:[u8;32],ordinal:u32}
#[derive(Serialize,Deserialize)]
struct Leaf {version:u8,shard:u8,#[serde(deserialize_with="bounded8192")]rows:Vec<Candidate>}
macro_rules! bounded {($name:ident,$limit:expr)=>{fn $name<'de,D:serde::Deserializer<'de>,T:Deserialize<'de>>(d:D)->Result<Vec<T>,D::Error>{struct Rows<T>(std::marker::PhantomData<T>);impl<'de,T:Deserialize<'de>>serde::de::Visitor<'de> for Rows<T>{type Value=Vec<T>;fn expecting(&self,f:&mut std::fmt::Formatter)->std::fmt::Result{write!(f,"bounded lookup rows")}fn visit_seq<A:serde::de::SeqAccess<'de>>(self,mut seq:A)->Result<Self::Value,A::Error>{let mut rows=Vec::new();while let Some(row)=seq.next_element()?{if rows.len()>=$limit{return Err(serde::de::Error::custom("lookup count bound"));}rows.push(row);}Ok(rows)}}d.deserialize_seq(Rows(std::marker::PhantomData))}}}
bounded!(bounded256,256);bounded!(bounded1024,1024);bounded!(bounded8192,8192);
fn invalid(message:&str)->io::Error{io::Error::new(io::ErrorKind::InvalidData,message)}
fn put<T:Serialize>(results:&QueryResults,stage:&ProducerStage,value:&T,children:Vec<dm_store::Key>)->io::Result<QueryResultDescriptor>{let payload=rmp_serde::to_vec_named(value).map_err(io::Error::other)?;if payload.len()>ROW{return Err(invalid("lookup payload bound"));}let key=format!("lookup:{:x}",Sha256::digest(&payload));results.publish_owned(&[QueryResultRecord{key,payload,dependencies:children}],stage,None)?.pop().ok_or_else(||invalid("lookup publication extent"))}
struct Pending {shard:usize,min:[u8;32],max:[u8;32],count:usize,record:QueryResultRecord}
fn flush(shard:usize,rows:&mut Vec<Candidate>,pending:&mut Vec<Pending>)->io::Result<()>{if rows.is_empty(){return Ok(());}rows.sort_unstable_by_key(|row|(row.digest,row.ordinal));let values=std::mem::take(rows);let min=values.first().expect("nonempty").digest;let max=values.last().expect("nonempty").digest;let count=values.len();let payload=rmp_serde::to_vec_named(&Leaf{version:1,shard:shard as u8,rows:values}).map_err(io::Error::other)?;if payload.len()>ROW{return Err(invalid("lookup leaf payload bound"));}let key=format!("lookup:{:x}",Sha256::digest(&payload));pending.push(Pending{shard,min,max,count,record:QueryResultRecord{key,payload,dependencies:Vec::new()}});Ok(())}
fn drain(results:&QueryResults,stage:&ProducerStage,pending:&mut Vec<Pending>,leaves:&mut[Vec<LeafRef>])->io::Result<()>{if pending.is_empty(){return Ok(());}let mut meta=Vec::new();let records:Vec<_>=pending.drain(..).map(|row|{meta.push((row.shard,row.min,row.max,row.count));row.record}).collect();let published=results.publish_owned(&records,stage,None)?;if published.len()!=meta.len(){return Err(invalid("lookup leaf publication extent"));}for((shard,min,max,count),result)in meta.into_iter().zip(published){if leaves[shard].len()>=1023{return Err(io::Error::new(io::ErrorKind::Unsupported,"lookup shard runs bound"));}leaves[shard].push(LeafRef{min,max,count,result});}Ok(())}
fn advance_identity(identity:[u8;32],bytes:&SharedBytes,id:u32)->[u8;32]{let mut hash=Sha256::new();hash.update(b"string-lookup-view-append-v1");hash.update(identity);hash.update(id.to_le_bytes());hash.update(bytes.content_digest());hash.finalize().into()}
pub(crate) fn extend_identity(mut identity:[u8;32],rows:&[DmString],start:usize)->[u8;32]{for(i,row)in rows.iter().enumerate(){identity=advance_identity(identity,&row.data,(start+i)as u32);}identity}
pub(crate) fn publish(store:&Store,strings:&[DmString],stage:&ProducerStage)->io::Result<LookupRoot>{
 if strings.len()>2_000_000{return Err(invalid("lookup source count"));}
 let results=QueryResults::new(store.clone(),RESULTS)?;let mut rows:Vec<Vec<Candidate>>=(0..256).map(|_|Vec::new()).collect();let mut leaves:Vec<Vec<LeafRef>>=(0..256).map(|_|Vec::new()).collect();let mut staged=0usize;let mut allocated=0usize;let mut pending=Vec::new();
 for (ordinal,value) in strings.iter().enumerate(){let digest=value.data.content_digest();let shard=digest[0] as usize;let before=rows[shard].capacity();rows[shard].push(Candidate{digest,ordinal:ordinal as u32});allocated+=(rows[shard].capacity()-before)*std::mem::size_of::<Candidate>();
  if rows[shard].len()>=8192||allocated>=4*1024*1024{let target=if rows[shard].len()>=8192{shard}else{rows.iter().enumerate().max_by_key(|(_,rows)|rows.len()).map(|(i,_)|i).unwrap_or(shard)};allocated=allocated.saturating_sub(rows[target].capacity()*std::mem::size_of::<Candidate>());flush(target,&mut rows[target],&mut pending)?;staged+=1;if staged>7000{return Err(io::Error::new(io::ErrorKind::Unsupported,"lookup producer stage bound"));}if pending.len()>=32||pending.iter().map(|row|row.record.payload.len()).sum::<usize>()>=ROW{drain(&results,stage,&mut pending,&mut leaves)?;}}
 }
 for shard in 0..256{flush(shard,&mut rows[shard],&mut pending)?;if pending.len()>=32||pending.iter().map(|row|row.record.payload.len()).sum::<usize>()>=ROW{drain(&results,stage,&mut pending,&mut leaves)?;}}drain(&results,stage,&mut pending,&mut leaves)?;
 let mut shards=vec![None;256];let mut records=Vec::new();let mut metadata=Vec::new();
 for shard in 0..256{if leaves[shard].is_empty(){continue;}let children=leaves[shard].iter().map(|leaf|leaf.result.locator()).collect();let value=Shard{version:1,shard:shard as u8,leaves:std::mem::take(&mut leaves[shard])};let count=value.leaves.iter().map(|leaf|leaf.count).sum();let payload=rmp_serde::to_vec_named(&value).map_err(io::Error::other)?;if payload.len()>ROW{return Err(invalid("lookup shard payload bound"));}let key=format!("lookup:{:x}",Sha256::digest(&payload));metadata.push((shard,count));records.push(QueryResultRecord{key,payload,dependencies:children});if records.len()>=32||records.iter().map(|row|row.payload.len()).sum::<usize>()>=ROW{let published=results.publish_owned(&records,stage,None)?;if published.len()!=metadata.len(){return Err(invalid("lookup shard publication extent"));}for((shard,count),result)in metadata.drain(..).zip(published){shards[shard]=Some(ShardRef{count,result});}records.clear();}}
 if !records.is_empty(){let published=results.publish_owned(&records,stage,None)?;if published.len()!=metadata.len(){return Err(invalid("lookup shard publication extent"));}for((shard,count),result)in metadata.into_iter().zip(published){shards[shard]=Some(ShardRef{count,result});}}
 let children=shards.iter().flatten().map(|shard|shard.result.locator()).collect();let summary=presence(&shards);let result=put(&results,stage,&Root{version:1,count:strings.len(),shards},children)?;Ok(LookupRoot{count:strings.len(),result,version:1,height:0,shards:summary,has_summary:true})
}
/// Binary carry composition changes metadata only. The source directory owns
/// the resulting ordered frontier; old reader pins protect retained children.
pub(crate) fn compose(store:&Store,roots:Vec<LookupRoot>,stage:&ProducerStage)->io::Result<Vec<LookupRoot>>{
 if roots.len()>256{return Err(invalid("lookup legacy frontier bound"));}let keys:Vec<_>=roots.iter().map(|root|root.result.locator()).collect();for window in keys.chunks(256){let witnesses=store.witness_many(window,8*1024*1024,None)?;if witnesses.iter().any(|row|row.value_digest.is_none()){return Err(invalid("lookup composition child missing"));}if stage.retain_named(&witnesses,None)?!=dm_store::Commit::Applied{return Err(io::Error::new(io::ErrorKind::WouldBlock,"lookup composition child conflict"));}}
 let results=QueryResults::new(store.clone(),BRANCH_RESULTS)?;let mut frontier:Vec<LookupRoot>=Vec::new();
 for mut root in roots{if !matches!(root.version,1|2)||root.height>31{return Err(invalid("lookup composition child shape"));}loop{let Some(previous)=frontier.last()else{break};if previous.height!=root.height{break;}let left=frontier.pop().expect("frontier last");let count=left.count.checked_add(root.count).filter(|count|*count<=2_000_000).ok_or_else(||invalid("lookup composed count"))?;let height=left.height.checked_add(1).filter(|height|*height<=31).ok_or_else(||invalid("lookup composition height"))?;let shards=joined_presence(left.shards,root.shards);let children=[left,root];let dependencies=children.iter().map(|child|child.result.locator()).collect();let result=put(&results,stage,&Branch{version:1,count,height,shards,children},dependencies)?;root=LookupRoot{count,result,version:2,height,shards,has_summary:true};}frontier.push(root);}
 if frontier.len()>32||frontier.windows(2).any(|pair|pair[0].height<=pair[1].height){return Err(invalid("lookup carry frontier order"));}Ok(frontier)
}
struct CachedBranch {branch:Branch,_reservation:AllocationReservation}
struct CachedRoot {root:Root,_reservation:AllocationReservation}
struct CachedLeaf {leaf:Leaf,_reservation:AllocationReservation}
struct CachedShard {shard:Shard,_reservation:AllocationReservation}
#[derive(Default)]
struct Cache {leaves:HashMap<String,Arc<CachedLeaf>>,shards:HashMap<String,Arc<CachedShard>>,roots:HashMap<String,Arc<CachedRoot>>,branches:HashMap<String,Arc<CachedBranch>>}
#[derive(Default)]
pub(crate) struct LookupCache {cache:Mutex<Cache>,account:Arc<AllocationAccount>}
pub(crate) struct LookupIndex {store:Store,results:QueryResults,handle:LookupRoot,shared:Arc<LookupCache>}
impl LookupIndex {
 pub fn open(store:&Store,handle:&LookupRoot,shared:Arc<LookupCache>)->io::Result<Self>{let results=QueryResults::new(store.clone(),match handle.version{1=>RESULTS,2=>BRANCH_RESULTS,_=>return Err(invalid("lookup representation version"))})?;results.validate_descriptor(&handle.result)?;if handle.height>31||(handle.version==1&&handle.height!=0)||handle.count>2_000_000{return Err(invalid("lookup source count"));}Ok(Self{store:store.clone(),results,handle:handle.clone(),shared})}
 fn read(&self,descriptor:&QueryResultDescriptor)->io::Result<Vec<u8>>{let bytes=self.results.read_many(&[descriptor.clone()],ROW,ROW,None)?.pop().flatten().ok_or_else(||invalid("lookup addressed metadata missing"))?;if descriptor.key()!=format!("lookup:{:x}",Sha256::digest(&bytes)){return Err(invalid("lookup metadata identity"));}Ok(bytes)}
 fn room(&self,cache:&mut Cache,charge:usize)->io::Result<()>{if self.shared.account.live_bytes().saturating_add(charge)>8*1024*1024{*cache=Cache::default();}if self.shared.account.live_bytes().saturating_add(charge)>8*1024*1024{return Err(io::Error::new(io::ErrorKind::OutOfMemory,"lookup metadata leases exceed8MiB"));}Ok(())}
 pub fn find(&self,bytes:&[u8],offset:u32,eligible:&dyn Fn(u32)->bool,row:&dyn Fn(usize)->io::Result<DmString>)->io::Result<Option<u32>>{let digest:[u8;32]=Sha256::digest(bytes).into();if self.handle.shards[digest[0]as usize/8]&(1<<(digest[0]%8))==0{return Ok(None);}if self.handle.version==2{return self.find_branch(bytes,digest,offset,eligible,row);}let mut cache=self.shared.cache.lock().map_err(|_|invalid("lookup cache poisoned"))?;
  let root_key=self.handle.result.locator().name;
  let root=if let Some(root)=cache.roots.get(&root_key){root.clone()}else{let payload=self.read(&self.handle.result)?;let root:Root=rmp_serde::from_slice(&payload).map_err(io::Error::other)?;if root.version!=1||root.count!=self.handle.count||root.shards.len()!=256||(self.handle.has_summary&&presence(&root.shards)!=self.handle.shards)||root.shards.iter().flatten().fold(0usize,|sum,shard|sum.saturating_add(shard.count))!=root.count{return Err(invalid("lookup root shape"));}let charge=root.shards.capacity()*std::mem::size_of::<Option<ShardRef>>()+root.shards.iter().flatten().count()*512+root_key.capacity()+256;self.room(&mut cache,charge)?;let value=Arc::new(CachedRoot{root,_reservation:self.shared.account.reserve(charge)});cache.roots.insert(root_key,value.clone());value};
  let Some(descriptor)=&root.root.shards[digest[0]as usize]else{return Ok(None)};let shard_key=descriptor.result.locator().name;
  let shard=if let Some(value)=cache.shards.get(&shard_key){value.clone()}else{let payload=self.read(&descriptor.result)?;let shard:Shard=rmp_serde::from_slice(&payload).map_err(io::Error::other)?;if shard.version!=1||shard.shard!=digest[0]||shard.leaves.is_empty()||shard.leaves.iter().fold(0usize,|sum,leaf|sum.saturating_add(leaf.count))!=descriptor.count||shard.leaves.iter().any(|leaf|leaf.count==0||leaf.count>8192||leaf.min>leaf.max||leaf.min[0]!=digest[0]||leaf.max[0]!=digest[0]){return Err(invalid("lookup shard shape"));}let charge=shard.leaves.capacity()*std::mem::size_of::<LeafRef>()+shard.leaves.len()*512+shard_key.capacity()+256;self.room(&mut cache,charge)?;let value=Arc::new(CachedShard{shard,_reservation:self.shared.account.reserve(charge)});cache.shards.insert(shard_key,value.clone());value};let mut best=None;
  for locator in &shard.shard.leaves{if digest<locator.min||digest>locator.max{continue;}let key=locator.result.locator().name;
   let leaf=if let Some(value)=cache.leaves.get(&key){value.clone()}else{let payload=self.read(&locator.result)?;let leaf:Leaf=rmp_serde::from_slice(&payload).map_err(io::Error::other)?;if leaf.version!=1||leaf.shard!=digest[0]||leaf.rows.len()!=locator.count||leaf.rows.first().map(|row|row.digest)!=Some(locator.min)||leaf.rows.last().map(|row|row.digest)!=Some(locator.max)||leaf.rows.windows(2).any(|pair|(pair[0].digest,pair[0].ordinal)>=(pair[1].digest,pair[1].ordinal))||leaf.rows.iter().any(|value|value.digest[0]!=digest[0]||value.ordinal as usize>=self.handle.count){return Err(invalid("lookup leaf shape/order"));}let charge=leaf.rows.capacity()*std::mem::size_of::<Candidate>()+key.capacity()+256;self.room(&mut cache,charge)?;let value=Arc::new(CachedLeaf{leaf,_reservation:self.shared.account.reserve(charge)});cache.leaves.insert(key,value.clone());value};
   let start=leaf.leaf.rows.partition_point(|value|value.digest<digest);for candidate in leaf.leaf.rows[start..].iter().take_while(|value|value.digest==digest){let id=offset.checked_add(candidate.ordinal).ok_or_else(||invalid("lookup offset overflow"))?;if eligible(id)&&best.is_none_or(|old|id<old)&&row(candidate.ordinal as usize)?.data==bytes{best=Some(id);}}
  }Ok(best)
 }
 fn find_branch(&self,bytes:&[u8],_digest:[u8;32],offset:u32,eligible:&dyn Fn(u32)->bool,row:&dyn Fn(usize)->io::Result<DmString>)->io::Result<Option<u32>>{
  let key=self.handle.result.locator().name;let branch={let mut cache=self.shared.cache.lock().map_err(|_|invalid("lookup branch cache poisoned"))?;if let Some(branch)=cache.branches.get(&key){branch.clone()}else{let payload=self.read(&self.handle.result)?;let branch:Branch=rmp_serde::from_slice(&payload).map_err(io::Error::other)?;if branch.version!=1||branch.count!=self.handle.count||branch.height!=self.handle.height||branch.shards!=self.handle.shards||branch.children[0].height!=branch.children[1].height||branch.children[0].height.checked_add(1)!=Some(branch.height)||branch.children[0].count.checked_add(branch.children[1].count)!=Some(branch.count)||joined_presence(branch.children[0].shards,branch.children[1].shards)!=branch.shards{return Err(invalid("lookup branch shape/coverage"));}let charge=std::mem::size_of::<Branch>()+1536+key.capacity();self.room(&mut cache,charge)?;let value=Arc::new(CachedBranch{branch,_reservation:self.shared.account.reserve(charge)});cache.branches.insert(key,value.clone());value}};
  let left=LookupIndex::open(&self.store,&branch.branch.children[0],self.shared.clone())?;if let Some(id)=left.find(bytes,offset,eligible,row)?{return Ok(Some(id));}let base=branch.branch.children[0].count;let right=LookupIndex::open(&self.store,&branch.branch.children[1],self.shared.clone())?;right.find(bytes,offset.checked_add(base as u32).ok_or_else(||invalid("lookup branch offset"))?,eligible,&|ordinal|row(base+ordinal))
 }
 pub fn charge(&self,ledger:&mut RetainedMemoryLedger){self.shared.account.charge(ledger);ledger.add_shared(self as *const Self,1024);ledger.add_shared(Arc::as_ptr(&self.shared),256);}

}
struct Addition {bytes:SharedBytes,id:u32,_reservation:AllocationReservation}
#[derive(Clone)]
pub struct LookupView {prefix:Option<Arc<crate::string_snapshot::StringReader>>,overlay:im::HashMap<[u8;32],im::Vector<Arc<Addition>>>,account:Arc<AllocationAccount>,identity:[u8;32],last:Option<u32>}
impl Default for LookupView{fn default()->Self{Self{prefix:None,overlay:im::HashMap::new(),account:Arc::new(AllocationAccount::default()),identity:[0;32],last:None}}}
impl LookupView {
 pub fn extent(&self)->usize{self.last.map_or(0,|id|id as usize+1)}
 pub fn from_rows(rows:&[DmString])->io::Result<Self>{Self::new(None,rows)}
 pub(crate) fn new(prefix:Option<Arc<crate::string_snapshot::StringReader>>,rows:&[DmString])->io::Result<Self>{let base=prefix.as_ref().map_or(0,|reader|reader.len());let mut identity=[0;32];if let Some(reader)=&prefix{identity=reader.lookup_identity()?;}let mut view=Self{prefix,overlay:im::HashMap::new(),account:Arc::new(AllocationAccount::default()),identity,last:base.checked_sub(1).map(|id|id as u32)};for(i,row)in rows.iter().enumerate(){view.append_shared(row.data.clone(),(base+i)as u32)?;}Ok(view)}
 pub fn append_shared(&mut self,bytes:SharedBytes,id:u32)->io::Result<()>{if self.last.is_some_and(|last|id<=last){return Err(invalid("lookup append order"));}let charge=Self::insertion_reservation_bound(bytes.allocation().1);let reservation=self.account.reserve(charge);self.identity=advance_identity(self.identity,&bytes,id);let digest=bytes.content_digest();self.overlay.entry(digest).or_default().push_back(Arc::new(Addition{bytes,id,_reservation:reservation}));self.last=Some(id);Ok(())}
 pub fn find_first(&self,bytes:&[u8],eligible:impl Fn(u32)->bool)->io::Result<Option<u32>>{if let Some(prefix)=&self.prefix{if let Some(id)=prefix.find_first(bytes,&eligible)?{return Ok(Some(id));}}let digest:[u8;32]=Sha256::digest(bytes).into();Ok(self.overlay.get(&digest).and_then(|rows|rows.iter().find(|row|eligible(row.id)&&row.bytes==bytes)).map(|row|row.id))}
 pub fn get(&self,bytes:&[u8])->io::Result<Option<u32>>{self.find_first(bytes,|_|true)}
 pub fn legacy_entries(&self,eligible:impl Fn(u32)->bool)->io::Result<Vec<(SharedBytes,u32)>>{if self.prefix.is_some(){return Err(io::Error::new(io::ErrorKind::Unsupported,"addressed lookup requires indexed transport"));}let mut rows:Vec<_>=self.overlay.values().flat_map(|rows|rows.iter()).filter(|row|eligible(row.id)).map(|row|(row.bytes.clone(),row.id)).collect();rows.sort_unstable_by(|a,b|a.0.cmp(&b.0).then(a.1.cmp(&b.1)));rows.dedup_by(|a,b|a.0==b.0);Ok(rows)}
 pub fn identity(&self)->[u8;32]{self.identity}
 pub fn shares_account(&self,other:&Self)->bool{Arc::ptr_eq(&self.account,&other.account)}
 pub fn allocation_bytes(&self)->usize{self.account.live_bytes()}
 pub fn insertion_reservation_bound(bytes:usize)->usize{bytes.saturating_add(512)}
 pub fn charge_retained(&self,ledger:&mut RetainedMemoryLedger){self.account.charge(ledger);ledger.add_shared(self as *const Self,4096);if let Some(prefix)=&self.prefix{prefix.charge_retained(ledger);}}
}
