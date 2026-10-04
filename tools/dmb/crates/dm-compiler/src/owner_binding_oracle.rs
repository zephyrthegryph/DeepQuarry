//! Incremental counted reduction of authoritative owner-global query outputs.
//! Current consumed-fact roots license every contribution; a latest-state row
//! is only an optional accelerator and never authorizes a semantic result.
use super::*;
use dm_store::PackedRecords;
#[derive(Clone,Default,Serialize,Deserialize)]
struct Count{blocked:usize,symbols:BTreeMap<String,usize>}
#[derive(Clone,Default)]
struct State{proofs:im::OrdMap<String,[u8;32]>,counts:im::OrdMap<String,Count>,bytes:usize}
#[derive(Clone,Default,PartialEq,Eq,Serialize,Deserialize)]
pub(super) struct Contribution{pub globals:Vec<(String,String)>,pub blocked:Vec<String>,pub reads:Vec<String>}
#[derive(Serialize,Deserialize)]
struct Index{version:u32,owner_count:usize,owners:Vec<String>,counts:Vec<String>}
#[derive(Default)]
pub(super) struct Oracle{state:Option<State>,bytes:usize,queries:tracked::Queries,result:Option<im::OrdMap<String,Option<String>>>,result_bytes:usize,durable:bool}
fn records(store:Store)->Result<PackedRecords,String>{PackedRecords::new(store,format!("owner-global-oracle-v3-{}",env!("DM_EMISSION_FINGERPRINT"))).map_err(|e|e.to_string())}
fn encode<T:Serialize+?Sized>(value:&T)->Result<Vec<u8>,String>{rmp_serde::to_vec_named(value).map_err(|e|e.to_string())}
fn publish(records:&PackedRecords,rows:&[(String,Vec<u8>)],edges:&BTreeMap<Key,Vec<Key>>)->Result<(),String>{match records.write_many_with_external_dependencies(rows,edges,None).map_err(|e|e.to_string())?{dm_store::Commit::Applied=>Ok(()),dm_store::Commit::Conflict=>Err("owner oracle publication conflict".into())}}
fn charge(state:&State)->usize{state.proofs.iter().map(|(owner,_)|owner.capacity()+128).sum::<usize>()+state.counts.iter().map(|(name,row)|name.capacity()+128+row.symbols.iter().map(|(symbol,_)|symbol.capacity()+96).sum::<usize>()).sum::<usize>()}
fn apply(state:&mut State,row:&Contribution,add:bool)->Result<BTreeSet<String>,String>{
 fn ensure(state:&mut State,name:&str){if !state.counts.contains_key(name){state.counts.insert(name.to_owned(),Count::default());state.bytes+=name.len()+128;}}
 let mut touched=BTreeSet::new();
 for(name,symbol)in &row.globals{ensure(state,name);touched.insert(name.clone());let count=state.counts.get_mut(name).ok_or("missing owner oracle name")?;
  if add{if !count.symbols.contains_key(symbol){state.bytes+=symbol.len()+96;}let value=count.symbols.entry(symbol.clone()).or_default();*value=value.checked_add(1).ok_or("owner oracle count overflow")?;}
  else{let value=count.symbols.get_mut(symbol).ok_or("owner oracle symbol count missing")?;*value=value.checked_sub(1).ok_or("owner oracle symbol count mismatch")?;if *value==0{let(key,_)=count.symbols.remove_entry(symbol).ok_or("owner oracle missing symbol")?;state.bytes=state.bytes.saturating_sub(key.capacity()+96);}}
 }
 for name in &row.blocked{ensure(state,name);touched.insert(name.clone());let count=state.counts.get_mut(name).ok_or("missing owner oracle name")?;if add{count.blocked=count.blocked.checked_add(1).ok_or("owner oracle blocker overflow")?;}else{count.blocked=count.blocked.checked_sub(1).ok_or("owner oracle blocker count mismatch")?;}}
 for name in &touched{if state.counts.get(name).is_some_and(|row|row.blocked==0&&row.symbols.is_empty()){state.counts.remove(name).ok_or("owner oracle count missing")?;state.bytes=state.bytes.saturating_sub(name.len()+128);}}
 Ok(touched)
}

fn load_contribution(records:&PackedRecords,proof:&[u8;32])->Result<Option<Contribution>,String>{let rows=records.read_many(&[format!("contribution:{}",snapshot::key_string(proof))],1024*1024,1024*1024,None).map_err(|e|e.to_string())?;rows.into_iter().next().flatten().map(|bytes|rmp_serde::from_slice(&bytes).map_err(|e|e.to_string())).transpose()}
impl Oracle{
 pub(super) fn begin_sources(&mut self){self.queries.begin_sources();}
 pub(super) fn source_identity(&mut self,owner:&str,facts:tracked::SourceFacts)->Result<Arc<str>,String>{self.queries.source_identity(owner,facts)}
 pub fn clear(&mut self){*self=Self::default();}pub fn bytes(&self)->usize{self.bytes+self.result_bytes+self.queries.bytes()}
 pub fn build(&mut self,store:&Store,descriptor:&str,headers:&BTreeMap<String,summary::SummaryHandle>,directory:&im::OrdMap<String,DirectoryEntry>,shared:&SharedLowerBindings,transitions:&BTreeSet<String>,removals:&BTreeSet<String>)->Result<im::OrdMap<String,Option<String>>,String>{
  let started=std::time::Instant::now();let records=records(store.clone())?;
  if self.state.is_none(){self.result=None;self.result_bytes=0;self.durable=false;match restore(&records){Ok(state)=>{self.durable=state.is_some();self.state=state;},Err(error)=>{if std::env::var_os("DM_BUILD_TRACE").is_some(){eprintln!("DM_BUILD_TRACE owner oracle prior state rejected: {error}");}}}}
  self.queries.update(headers,shared,transitions,removals)?;
  let candidates=self.queries.candidates(headers,self.state.is_none());
  let full=candidates.len()==headers.len();
  let mut proofs=if full{im::OrdMap::new()}else{self.state.as_ref().map(|state|state.proofs.clone()).unwrap_or_default()};
  for owner in removals{proofs.remove(owner);}
  for owner in &candidates{proofs.insert(owner.clone(),self.queries.identity(owner)?);}
  // Persistent nodes keep the accepted aggregate intact until publication.
  // Only candidate proof/count entries copy; errors preserve the old frontier.
  let mut state=self.state.clone().unwrap_or_default();let mut rebuild=false;let mut removed=0usize;let mut touched=BTreeSet::new();
  let mut affected:BTreeSet<_>=candidates.iter().chain(removals.iter()).cloned().collect();
  if full{affected.extend(state.proofs.keys().filter(|owner|!headers.contains_key(*owner)).cloned());}
  // Subtract changed contributions one at a time; a large structural change
  // cannot retain the entire old decoded field inventory as rollback storage.
  for owner in &affected{if let Some(proof)=state.proofs.get(owner).copied(){if proofs.get(owner)!=Some(&proof){
   let row=match load_contribution(&records,&proof){Ok(Some(row)) if crate::content_hash::compact(b"owner-global-tracked-result-v1",&row)==Some(proof)=>Some(row),_=>None};
   if let Some(row)=row{touched.extend(apply(&mut state,&row,false)?);removed+=1;state.proofs.remove(owner);state.bytes=state.bytes.saturating_sub(owner.len()+128);}else{rebuild=true;break;}
  }}}
  if rebuild{state=State::default();touched.clear();
  }
  let mut reused=0usize;let mut derived=0usize;let unchanged;
  let mut pending=Vec::new();let mut edges=BTreeMap::new();let mut pending_bytes=0usize;
  let changed:Vec<_>=if rebuild{proofs.iter().collect()}else{candidates.iter().filter_map(|owner|proofs.get(owner).map(|proof|(owner,proof))).filter(|(owner,proof)|state.proofs.get(*owner)!=Some(*proof)).collect()};
  unchanged=proofs.len().saturating_sub(changed.len());
  for window in changed.chunks(128) {
   let names:Vec<_>=window.iter().map(|(_,proof)|format!("contribution:{}",snapshot::key_string(proof))).collect();
   let known=records.read_many(&names,1024*1024,8*1024*1024,None).map_err(|e|e.to_string())?;
   if known.len()!=window.len(){return Err("owner oracle contribution batch extent".into());}
   for ((owner,proof),known) in window.iter().copied().zip(known) {
   let known=known.and_then(|bytes|rmp_serde::from_slice::<Contribution>(&bytes).ok()).filter(|row|crate::content_hash::compact(b"owner-global-tracked-result-v1",row)==Some(*proof));
   let row=if let Some(row)=known{reused+=1;row}else{derived+=1;self.queries.row(owner)?};
   if crate::content_hash::compact(b"owner-global-tracked-result-v1",&row)!=Some(*proof){return Err("owner oracle current contribution proof mismatch".into());}
   // Rebind a reused consumed-fact output to CURRENT exact root locators. The
   // immutable result key may survive unrelated proc/type edits, its ownership
   // edges must not keep an obsolete full root as the only source authority.
   let name=format!("contribution:{}",snapshot::key_string(proof));let bytes=encode(&row)?;
   if bytes.len()>1024*1024||row.reads.len()>512{return Err("owner oracle contribution limit".into());}
   let mut children=Vec::new();for dependency in &row.reads{
    let key=directory.get(dependency.as_str()).ok_or_else(||format!("missing owner oracle source locator: {dependency}"))?;
    children.push(Key::new(OwnerBindingQueries::namespace(),snapshot::key_string(&key.root)));
   }
   edges.insert(records.locator_key(&name),children);pending_bytes+=bytes.len();pending.push((name,bytes));
   if pending.len()>=256||pending_bytes>=1024*1024{publish(&records,&pending,&edges)?;pending.clear();edges.clear();pending_bytes=0;}
   touched.extend(apply(&mut state,&row,true)?);if state.proofs.insert(owner.clone(),*proof).is_none(){state.bytes+=owner.len()+128;}
   if state.bytes>24*1024*1024{return Err("owner oracle counted frontier exceeds 24 MiB".into());}
  }
  }
  if !pending.is_empty(){publish(&records,&pending,&edges)?;}
  // This is a projection of the authenticated counted state, not another
  // semantic authority. Unchanged proof rosters share the existing result;
  // accepted contribution deltas replace only the names they actually touch.
  let mut result_bytes=if rebuild{0}else{self.result_bytes};
  let mut result=if rebuild{None}else{self.result.clone()}.unwrap_or_else(||{
   result_bytes=0;
   state.counts.iter().map(|(name,count)|{
    let value=if count.blocked==0&&count.symbols.len()==1{count.symbols.keys().next().cloned()}else{None};
    result_bytes+=name.len()+128+value.as_ref().map_or(0,|value|value.len()+64);
    (name.clone(),value)
   }).collect()
  });
  for name in touched{
   if let Some(old)=result.remove(&name){result_bytes=result_bytes.saturating_sub(name.len()+128+old.as_ref().map_or(0,|value|value.len()+64));}
   if let Some(count)=state.counts.get(&name){
    let value=if count.blocked==0&&count.symbols.len()==1{count.symbols.keys().next().cloned()}else{None};
    result_bytes+=name.len()+128+value.as_ref().map_or(0,|value|value.len()+64);
    result.insert(name,value);
   }
  }
  if result_bytes>24*1024*1024{return Err("owner oracle result projection bound".into());}
  if !self.durable||rebuild||removed!=0||!changed.is_empty(){
   persist(&records,descriptor,&state)?;
  }
  self.durable=true;self.result=Some(result.clone());self.result_bytes=result_bytes;self.bytes=state.bytes;self.state=Some(state);
  self.queries.accepted(removals);
  if std::env::var_os("DM_BUILD_TRACE").is_some(){eprintln!("DM_BUILD_TRACE owner global oracle aggregate: candidates={} unchanged={unchanged} reused={reused} derived={derived} removed={} resident_bytes={} seconds={:.3}",candidates.len(),removed,self.bytes,started.elapsed().as_secs_f64());}
  Ok(result)
 }
}
fn owned_part(records:&PackedRecords,prefix:&str,bytes:Vec<u8>,children:Vec<Key>)->Result<String,String>{if bytes.len()>2*1024*1024||children.len()>512{return Err("owner oracle part bound".into());}let name=format!("{prefix}:{:x}",Sha256::digest(&bytes));publish(records,&[(name.clone(),bytes)],&BTreeMap::from([(records.locator_key(&name),children)]))?;Ok(name)}
fn persist(records:&PackedRecords,_descriptor:&str,state:&State)->Result<(),String>{
 // Stable owner/name buckets avoid shifting every persisted page when one new
 // declaration sorts near the front. Same transactional writer authenticates
 // exact payload+edges and only publishes changed records.
 let mut owner_buckets:BTreeMap<u8,Vec<(&String,&[u8;32])>>=BTreeMap::new();
 for (owner,proof) in &state.proofs{owner_buckets.entry(Sha256::digest(owner.as_bytes())[0]).or_default().push((owner,proof));}
 let mut count_buckets:BTreeMap<u8,Vec<(&String,&Count)>>=BTreeMap::new();
 for (name,count) in &state.counts{count_buckets.entry(Sha256::digest(name.as_bytes())[0]).or_default().push((name,count));}
 let mut pending=Vec::new();let mut edges=BTreeMap::new();let mut pending_bytes=0usize;
 let mut owners=Vec::new();let mut counts=Vec::new();
 fn enqueue(records:&PackedRecords,prefix:&str,bytes:Vec<u8>,children:Vec<Key>,pending:&mut Vec<(String,Vec<u8>)>,edges:&mut BTreeMap<Key,Vec<Key>>,pending_bytes:&mut usize)->Result<String,String>{
  if bytes.len()>2*1024*1024||children.len()>512{return Err("owner oracle part bound".into());}
  let name=format!("{prefix}:{:x}",Sha256::digest(&bytes));
  if !pending.is_empty()&&pending_bytes.saturating_add(bytes.len())>2*1024*1024{publish(records,pending,edges)?;pending.clear();edges.clear();*pending_bytes=0;}
  *pending_bytes+=bytes.len();edges.insert(records.locator_key(&name),children);pending.push((name.clone(),bytes));
  if pending.len()>=64{publish(records,pending,edges)?;pending.clear();edges.clear();*pending_bytes=0;}
  Ok(name)
 }
 for bucket in owner_buckets.values(){for rows in bucket.chunks(512){
  let children:BTreeSet<_>=rows.iter().map(|(_,proof)|records.locator_key(&format!("contribution:{}",snapshot::key_string(proof)))).collect();
  owners.push(enqueue(records,"owners",encode(rows)?,children.into_iter().collect(),&mut pending,&mut edges,&mut pending_bytes)?);
 }}
 for bucket in count_buckets.values(){for rows in bucket.chunks(512){counts.push(enqueue(records,"counts",encode(rows)?,Vec::new(),&mut pending,&mut edges,&mut pending_bytes)?);}}
 if !pending.is_empty(){publish(records,&pending,&edges)?;}
 let index=Index{version:2,owner_count:state.proofs.len(),owners,counts};
 let children=index.owners.iter().chain(&index.counts).map(|name|records.locator_key(name)).collect();
 let name=owned_part(records,"state",encode(&index)?,children)?;
 publish(records,&[("head".into(),encode(&name)?)],&BTreeMap::from([(records.locator_key("head"),vec![records.locator_key(&name)])]))
}
fn read_part(records:&PackedRecords,name:&str,prefix:&str)->Result<Option<Vec<u8>>,String>{let Some(digest)=name.strip_prefix(&format!("{prefix}:"))else{return Err("owner oracle part name".into())};if snapshot::parse_digest(digest).is_none(){return Err("owner oracle part digest".into());}let rows=records.read_many(&[name.to_owned()],2*1024*1024,2*1024*1024,None).map_err(|e|e.to_string())?;let Some(bytes)=rows.into_iter().next().flatten()else{return Ok(None)};if format!("{:x}",Sha256::digest(&bytes))!=digest{return Err("owner oracle part identity".into());}Ok(Some(bytes))}
fn restore(records:&PackedRecords)->Result<Option<State>,String>{
 let rows=records.read_many(&["head".into()],1024,1024,None).map_err(|e|e.to_string())?;let Some(bytes)=rows.into_iter().next().flatten()else{return Ok(None)};let name:String=rmp_serde::from_slice(&bytes).map_err(|e|e.to_string())?;
 let Some(bytes)=read_part(records,&name,"state")?else{return Ok(None)};let index:Index=rmp_serde::from_slice(&bytes).map_err(|e|e.to_string())?;if index.version!=2||index.owner_count>100000||index.owners.len()+index.counts.len()>512{return Err("owner oracle index bounds".into());}
 let mut state=State::default();
 for name in index.owners{let Some(bytes)=read_part(records,&name,"owners")?else{return Ok(None)};let rows:Vec<(String,[u8;32])>=rmp_serde::from_slice(&bytes).map_err(|e|e.to_string())?;if rows.len()>512{return Err("owner oracle owner extent".into());}for(owner,proof)in rows{if owner.len()>16384||state.proofs.insert(owner,proof).is_some(){return Err("owner oracle duplicate owner".into());}}if charge(&state)>24*1024*1024{return Err("owner oracle frontier bound".into());}}
 for name in index.counts{let Some(bytes)=read_part(records,&name,"counts")?else{return Ok(None)};let rows:Vec<(String,Count)>=rmp_serde::from_slice(&bytes).map_err(|e|e.to_string())?;if rows.len()>512{return Err("owner oracle count extent".into());}for(name,count)in rows{if name.len()>16384||count.symbols.keys().any(|symbol|symbol.len()>16384)||count.symbols.values().any(|count|*count==0)||state.counts.insert(name,count).is_some(){return Err("owner oracle invalid count row".into());}}if charge(&state)>24*1024*1024{return Err("owner oracle frontier bound".into());}}
 if state.proofs.len()!=index.owner_count{return Err("owner oracle count mismatch".into());}state.bytes=charge(&state);Ok(Some(state))
}
