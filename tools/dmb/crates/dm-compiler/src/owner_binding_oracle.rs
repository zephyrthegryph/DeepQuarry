//! Incremental counted reduction of authoritative owner-global query outputs.
//! Current consumed-fact roots license every contribution; a latest-state row
//! is only an optional accelerator and never authorizes a semantic result.
use super::*;
use dm_store::{PackedRecords,PartitionedStringMap,RootPin,ProducerStage};
#[derive(Clone,Default,Serialize,Deserialize)]
struct Count{blocked:usize,#[serde(deserialize_with="read_symbols")]symbols:BTreeMap<String,usize>}
#[derive(Clone)]
struct State{proofs:PartitionedStringMap<[u8;32]>,counts:PartitionedStringMap<Count>,count_sources:[Option<Arc<[String]>>;256],count_bytes:usize,bytes:usize}
impl Default for State{fn default()->Self{let proofs=PartitionedStringMap::default();let counts=PartitionedStringMap::default();let bytes=proofs.fixed_metadata_bytes()+counts.fixed_metadata_bytes()+std::mem::size_of::<[Option<Arc<[String]>>;256]>();Self{proofs,counts,count_sources:std::array::from_fn(|_|None),count_bytes:0,bytes}}}
#[derive(Clone)]
struct Publication{owners:[Arc<[String]>;256],counts:[Arc<[String]>;256],resolved:[Arc<[String]>;256],projected:bool,readsets:bool,pin:RootPin}
impl Publication{fn bytes(&self)->usize{std::mem::size_of::<Self>()+self.pin.retained_bytes()+self.owners.iter().chain(self.counts.iter()).chain(self.resolved.iter()).map(|pages|pages.len()*std::mem::size_of::<String>()+pages.iter().map(String::capacity).sum::<usize>()+32).sum::<usize>()}}
#[derive(Clone,Default,PartialEq,Eq,Serialize,Deserialize)]
pub(super) struct Contribution{pub globals:Vec<(String,String)>,pub blocked:Vec<String>,pub reads:Vec<String>}
#[derive(Serialize,Deserialize)]
struct Index{version:u32,owner_count:usize,#[serde(deserialize_with="read_names")]owners:Vec<String>,#[serde(deserialize_with="read_names")]counts:Vec<String>,#[serde(default,deserialize_with="read_names")]resolved:Vec<String>}
#[derive(Serialize,Deserialize)]
struct CountProjection{version:u8,#[serde(deserialize_with="read_source")]source:String,#[serde(deserialize_with="read_resolved")]rows:Vec<(String,Option<String>)>}
#[derive(Serialize)]
struct CountProjectionRef<'a>{version:u8,source:&'a str,rows:Vec<(&'a String,Option<&'a String>)>}
fn read_resolved<'de,D:serde::Deserializer<'de>>(d:D)->Result<Vec<(String,Option<String>)>,D::Error>{Ok(PageRows::<(BoundedText,Option<BoundedText>)>::deserialize(d)?.0.into_iter().map(|(name,value)|(name.0,value.map(|value|value.0))).collect())}
fn read_source<'de,D:serde::Deserializer<'de>>(d:D)->Result<String,D::Error>{Ok(BoundedText::deserialize(d)?.0)}
fn resolve_count(count:&Count)->Option<String>{if count.blocked==0&&count.symbols.len()==1{count.symbols.keys().next().cloned()}else{None}}
fn resolve_count_ref(count:&Count)->Option<&String>{if count.blocked==0&&count.symbols.len()==1{count.symbols.keys().next()}else{None}}
fn count_charge(name:&str,count:&Count)->usize{name.len()+128+count.symbols.iter().map(|(symbol,_)|symbol.capacity()+96).sum::<usize>()}
struct BoundedText(String);
impl<'de> Deserialize<'de> for BoundedText{
 fn deserialize<D:serde::Deserializer<'de>>(d:D)->Result<Self,D::Error>{
  struct Text;impl<'de> serde::de::Visitor<'de> for Text{type Value=BoundedText;fn expecting(&self,f:&mut std::fmt::Formatter)->std::fmt::Result{f.write_str("oracle text no larger than16KiB")}
   fn visit_str<E:serde::de::Error>(self,s:&str)->Result<Self::Value,E>{if s.len()>16384{return Err(E::custom("oracle text extent"));}Ok(BoundedText(s.to_owned()))}
   fn visit_string<E:serde::de::Error>(self,s:String)->Result<Self::Value,E>{if s.len()>16384{return Err(E::custom("oracle text extent"));}Ok(BoundedText(s))}
  }d.deserialize_string(Text)
 }
}
struct PageRows<T>(Vec<T>);
impl<'de,T:Deserialize<'de>> Deserialize<'de> for PageRows<T>{
 fn deserialize<D:serde::Deserializer<'de>>(d:D)->Result<Self,D::Error>{
  struct Rows<T>(std::marker::PhantomData<T>);impl<'de,T:Deserialize<'de>> serde::de::Visitor<'de> for Rows<T>{type Value=PageRows<T>;
   fn expecting(&self,f:&mut std::fmt::Formatter)->std::fmt::Result{f.write_str("at most512 oracle rows")}
   fn visit_seq<A:serde::de::SeqAccess<'de>>(self,mut sequence:A)->Result<Self::Value,A::Error>{
    use serde::de::Error as _;
    if sequence.size_hint().is_some_and(|len|len>512){return Err(A::Error::custom("oracle sequence extent"));}
    let mut rows=Vec::new();while rows.len()<512{let Some(row)=sequence.next_element()?else{return Ok(PageRows(rows))};rows.push(row);}
    if sequence.next_element::<serde::de::IgnoredAny>()?.is_some(){return Err(A::Error::custom("oracle sequence extent"));}Ok(PageRows(rows))
   }
  }d.deserialize_seq(Rows(std::marker::PhantomData))
 }
}
fn read_names<'de,D:serde::Deserializer<'de>>(d:D)->Result<Vec<String>,D::Error>{Ok(PageRows::<BoundedText>::deserialize(d)?.0.into_iter().map(|name|name.0).collect())}
fn read_symbols<'de,D:serde::Deserializer<'de>>(d:D)->Result<BTreeMap<String,usize>,D::Error>{
 struct Symbols;impl<'de> serde::de::Visitor<'de> for Symbols{type Value=BTreeMap<String,usize>;
  fn expecting(&self,f:&mut std::fmt::Formatter)->std::fmt::Result{f.write_str("bounded oracle symbol counts")}
  fn visit_map<A:serde::de::MapAccess<'de>>(self,mut map:A)->Result<Self::Value,A::Error>{
   use serde::de::Error as _;
   if map.size_hint().is_some_and(|len|len>100000){return Err(A::Error::custom("oracle symbol extent"));}
   let mut result=BTreeMap::new();while let Some(key)=map.next_key::<BoundedText>()?{if result.len()>=100000{return Err(A::Error::custom("oracle symbol extent"));}let value=map.next_value()?;if result.insert(key.0,value).is_some(){return Err(A::Error::custom("oracle duplicate symbol"));}}Ok(result)
  }
 }d.deserialize_map(Symbols)
}
#[derive(Default)]
pub(super) struct Oracle{state:Option<State>,publication:Option<Publication>,bytes:usize,queries:tracked::Queries,result:Option<im::OrdMap<String,Option<String>>>,result_bytes:usize,durable:bool}
fn records(store:Store)->Result<PackedRecords,String>{PackedRecords::new(store,format!("owner-global-oracle-v3-{}",env!("DM_EMISSION_FINGERPRINT"))).map_err(|e|e.to_string())}
fn encode_limited<T:Serialize+?Sized>(value:&T,limit:usize)->Result<Vec<u8>,String>{
 let mut bytes=dm_store::BoundedBytes::new(limit);value.serialize(&mut rmp_serde::Serializer::new(&mut bytes).with_struct_map()).map_err(|e|e.to_string())?;Ok(bytes.into_inner())
}
fn encode<T:Serialize+?Sized>(value:&T)->Result<Vec<u8>,String>{encode_limited(value,2*1024*1024)}
fn publish(records:&PackedRecords,rows:&[(String,Vec<u8>)],edges:&BTreeMap<Key,Vec<Key>>)->Result<(),String>{match records.write_many_with_external_dependencies(rows,edges,None).map_err(|e|e.to_string())?{dm_store::Commit::Applied=>Ok(()),dm_store::Commit::Conflict=>Err("owner oracle publication conflict".into())}}
impl State{
 fn demand_count(&mut self,records:&PackedRecords,name:&str)->Result<(),String>{
  let bucket=PartitionedStringMap::<Count>::partition_for(name);
  let Some(pages)=self.count_sources[bucket as usize].clone()else{return Ok(())};
  if !self.counts.partition(bucket).is_empty(){return Err("oracle count shard mixes resident and addressed rows".into());}
  let mut decoded=Vec::new();let mut charge=0usize;let mut previous=None;let mut previous_extent=None;
  for batch in pages.chunks(4){
   let payloads=records.read_many(batch,2*1024*1024,8*1024*1024,None).map_err(|e|e.to_string())?;
   if payloads.len()!=batch.len(){return Err("oracle count demand extent".into());}
   for (page,bytes) in batch.iter().zip(payloads){let bytes=authenticate_part(page,"counts",bytes)?.ok_or("oracle addressed count page missing")?;
    let rows=decode_count_rows(&bytes,bucket)?;
    if previous_extent.is_some_and(|extent|extent!=512){return Err("oracle count demand page boundary".into());}
    previous_extent=Some(rows.len());
    if previous.as_ref().is_some_and(|last:&String|last>=&rows[0].0){return Err("oracle count demand order".into());}
    previous=rows.last().map(|(name,_)|name.clone());
    for(name,count)in rows{charge=charge.saturating_add(count_charge(&name,&count));if self.bytes.saturating_add(charge)>24*1024*1024{return Err("owner oracle frontier bound".into());}decoded.push((name,count));}
   }
  }
  // Only a completely authenticated shard is installed. A read failure leaves
  // the accepted addressed input intact and never means semantic absence.
  for(name,count)in decoded{self.counts.insert(name,count);}
  self.count_sources[bucket as usize]=None;self.count_bytes+=charge;self.bytes+=charge;
  if std::env::var_os("DM_BUILD_TRACE").is_some(){eprintln!("DM_BUILD_TRACE owner count shard demand: shard={bucket} pages={} bytes={charge}",pages.len());}
  Ok(())
 }
 fn address_counts(&mut self,publication:&Publication){
  self.counts=PartitionedStringMap::default();self.bytes=self.bytes.saturating_sub(self.count_bytes);self.count_bytes=0;
  self.count_sources=std::array::from_fn(|at|(!publication.counts[at].is_empty()).then(||publication.counts[at].clone()));
 }
}
fn apply(records:&PackedRecords,state:&mut State,row:&Contribution,add:bool)->Result<BTreeSet<String>,String>{
 fn ensure(records:&PackedRecords,state:&mut State,name:&str)->Result<(),String>{state.demand_count(records,name)?;if !state.counts.contains_key(name){state.counts.insert(name.to_owned(),Count::default());state.bytes+=name.len()+128;state.count_bytes+=name.len()+128;}Ok(())}
 let mut touched=BTreeSet::new();
 for(name,symbol)in &row.globals{ensure(records,state,name)?;touched.insert(name.clone());let count=state.counts.get_mut(name).ok_or("missing owner oracle name")?;
  if add{if !count.symbols.contains_key(symbol){state.bytes+=symbol.len()+96;state.count_bytes+=symbol.len()+96;}let value=count.symbols.entry(symbol.clone()).or_default();*value=value.checked_add(1).ok_or("owner oracle count overflow")?;}
  else{let value=count.symbols.get_mut(symbol).ok_or("owner oracle symbol count missing")?;*value=value.checked_sub(1).ok_or("owner oracle symbol count mismatch")?;if *value==0{let(key,_)=count.symbols.remove_entry(symbol).ok_or("owner oracle missing symbol")?;state.bytes=state.bytes.saturating_sub(key.capacity()+96);state.count_bytes=state.count_bytes.saturating_sub(key.capacity()+96);}}
 }
 for name in &row.blocked{ensure(records,state,name)?;touched.insert(name.clone());let count=state.counts.get_mut(name).ok_or("missing owner oracle name")?;if add{count.blocked=count.blocked.checked_add(1).ok_or("owner oracle blocker overflow")?;}else{count.blocked=count.blocked.checked_sub(1).ok_or("owner oracle blocker count mismatch")?;}}
 for name in &touched{if state.counts.get(name).is_some_and(|row|row.blocked==0&&row.symbols.is_empty()){state.counts.remove(name).ok_or("owner oracle count missing")?;state.bytes=state.bytes.saturating_sub(name.len()+128);state.count_bytes=state.count_bytes.saturating_sub(name.len()+128);}}
 Ok(touched)
}

fn load_contribution(records:&PackedRecords,proof:&[u8;32])->Result<Option<Contribution>,String>{let rows=records.read_many(&[format!("contribution:{}",snapshot::key_string(proof))],1024*1024,1024*1024,None).map_err(|e|e.to_string())?;rows.into_iter().next().flatten().map(|bytes|rmp_serde::from_slice(&bytes).map_err(|e|e.to_string())).transpose()}
impl Oracle{
 pub(super) fn begin_sources(&mut self){self.queries.begin_sources();}
 pub(super) fn source_identity(&mut self,owner:&str,facts:tracked::SourceFacts)->Result<Arc<str>,String>{self.queries.source_identity(owner,facts)}
 pub fn clear(&mut self){*self=Self::default();}pub fn bytes(&self)->usize{self.bytes+self.result_bytes+self.queries.bytes()+self.publication.as_ref().map_or(0,Publication::bytes)}
 pub fn build(&mut self,store:&Store,descriptor:&str,headers:&BTreeMap<String,summary::SummaryHandle>,directory:&im::OrdMap<String,DirectoryEntry>,shared:&SharedLowerBindings,transitions:&BTreeSet<String>,removals:&BTreeSet<String>)->Result<im::OrdMap<String,Option<String>>,String>{
  let started=std::time::Instant::now();let records=records(store.clone())?;
  if self.state.is_none(){self.result=None;self.result_bytes=0;self.durable=false;self.publication=None;match restore(&store,&records){Ok(Some((state,publication,result)))=>{self.durable=true;self.state=Some(state);self.publication=Some(publication);if let Some((result,bytes))=result{self.result=Some(result);self.result_bytes=bytes;}},Ok(None)=>{},Err(error)=>{if std::env::var_os("DM_BUILD_TRACE").is_some(){eprintln!("DM_BUILD_TRACE owner oracle prior state rejected: {error}");}}}}
  self.queries.update(headers,shared,transitions,removals)?;
  let candidates=self.queries.candidates(headers,self.state.is_none());
  let full=candidates.len()==headers.len();
  let mut proofs=if full{PartitionedStringMap::default()}else{self.state.as_ref().map(|state|state.proofs.clone()).unwrap_or_default()};
  for owner in removals{proofs.remove(owner);}
  let mut receipt_hits=0usize;let mut receipt_needed=Vec::new();
  for (batch,window)in candidates.chunks(128).enumerate(){
   let names:Vec<_>=window.iter().map(|owner|self.state.as_ref().and_then(|state|state.proofs.get(owner)).map(|proof|format!("receipt:{}",snapshot::key_string(proof))).unwrap_or_else(||"receipt:absent".into())).collect();
   let known=if self.publication.as_ref().is_some_and(|p|p.readsets){records.read_many(&names,64*1024,8*1024*1024,None).map_err(|e|e.to_string())?}else{vec![None;window.len()]};
   if known.len()!=window.len(){return Err("contribution receipt batch extent".into());}
   for(offset,(owner,bytes))in window.iter().zip(known).enumerate(){
    let old=self.state.as_ref().and_then(|state|state.proofs.get(owner)).copied();
    let receipt=bytes.as_deref().and_then(|bytes|rmp_serde::from_slice::<tracked::ContributionReceipt>(bytes).ok());
    let admitted=if let(Some(proof),Some(receipt))=(old,receipt.as_ref()){self.queries.admit_receipt(owner,proof,receipt)?}else{false};
    let proof=if admitted{receipt_hits+=1;old.ok_or("missing admitted proof")?}else{self.queries.identity(owner)?};
    if old!=Some(proof)||bytes.is_none(){receipt_needed.push((batch*128+offset,proof));}
    proofs.insert(owner.clone(),proof);
   }
  }
  if std::env::var_os("DM_BUILD_TRACE").is_some(){eprintln!("DM_BUILD_TRACE owner contribution readset admission: candidates={} hits={receipt_hits}",candidates.len());}
  // Persistent nodes keep the accepted aggregate intact until publication.
  // Only candidate proof/count entries copy; errors preserve the old frontier.
  let mut state=self.state.clone().unwrap_or_default();let mut rebuild=false;let mut removed=0usize;let mut touched=BTreeSet::new();
  let mut affected:BTreeSet<_>=candidates.iter().chain(removals.iter()).cloned().collect();
  if full{affected.extend(state.proofs.keys().filter(|owner|!headers.contains_key(*owner)).cloned());}
  // Subtract changed contributions one at a time; a large structural change
  // cannot retain the entire old decoded field inventory as rollback storage.
  for owner in &affected{if let Some(proof)=state.proofs.get(owner).copied(){if proofs.get(owner)!=Some(&proof){
   let row=match load_contribution(&records,&proof){Ok(Some(row)) if crate::content_hash::compact(b"owner-global-tracked-result-v1",&row)==Some(proof)=>Some(row),_=>None};
   if let Some(row)=row{touched.extend(apply(&records,&mut state,&row,false)?);removed+=1;state.proofs.remove(owner);state.bytes=state.bytes.saturating_sub(owner.len()+128);}else{rebuild=true;break;}
  }}}
  if rebuild{state=State::default();touched.clear();
  }
  let mut reused=0usize;let mut derived=0usize;let unchanged;
  let mut pending=Vec::new();let mut edges=BTreeMap::new();let mut pending_bytes=0usize;
  let changed:Vec<_>=if rebuild{proofs.iter().collect()}else{candidates.iter().filter_map(|owner|proofs.get(owner).map(|proof|(owner,proof))).filter(|(owner,proof)|state.proofs.get(*owner)!=Some(*proof)).collect()};
  unchanged=proofs.len().saturating_sub(changed.len());
  let contribution_stage=if changed.is_empty(){None}else{Some(store.begin_producer_stage(None).map_err(|e|e.to_string())?)};
  for window in changed.chunks(128) {
   let names:Vec<_>=window.iter().map(|(_,proof)|format!("contribution:{}",snapshot::key_string(proof))).collect();
   // Matching addressed results keep their immutable recorded source closure.
   // Broader CURRENT owner roots are validated by Salsa, not rebound into an
   // already-owned content key. Historical broad-root retention is conservative.
   let locators:Vec<_>=names.iter().map(|name|records.locator_key(name)).collect();
   let read=store.read_many_bounded(&locators,64*1024,8*1024*1024,None).map_err(|e|e.to_string())?;
   let witnesses:Vec<_>=read.witnesses.into_iter().filter(|w|w.value_digest.is_some()).collect();
   if !witnesses.is_empty(){match contribution_stage.as_ref().ok_or("missing contribution stage")?.retain_named(&witnesses,None).map_err(|e|e.to_string())?{dm_store::Commit::Applied=>{},dm_store::Commit::Conflict=>return Err("owner contribution retention conflict".into())}}
   let known=records.read_many(&names,1024*1024,8*1024*1024,None).map_err(|e|e.to_string())?;
   if known.len()!=window.len(){return Err("owner oracle contribution batch extent".into());}
   for ((owner,proof),known) in window.iter().copied().zip(known) {
   let known=known.map(|bytes|rmp_serde::from_slice::<Contribution>(&bytes).map_err(|e|e.to_string())).transpose()?;
   let existing=known.is_some();let row=if let Some(row)=known{reused+=1;row}else{derived+=1;self.queries.row(owner)?};
   if crate::content_hash::compact(b"owner-global-tracked-result-v1",&row)!=Some(*proof){return Err("owner oracle current contribution proof mismatch".into());}
   if row.reads.len()>512{return Err("owner oracle contribution limit".into());}
   if !existing{
    let name=format!("contribution:{}",snapshot::key_string(proof));let bytes=encode_limited(&row,1024*1024)?;
    let mut children=Vec::new();for dependency in &row.reads{
     let key=directory.get(dependency.as_str()).ok_or_else(||format!("missing owner oracle source locator: {dependency}"))?;
     children.push(Key::new(OwnerBindingQueries::namespace(),snapshot::key_string(&key.root)));
    }
    edges.insert(records.locator_key(&name),children);pending_bytes+=bytes.len();pending.push((name,bytes));
   }
   if pending.len()>=256||pending_bytes>=1024*1024{publish_owned(&records,&pending,&edges,contribution_stage.as_ref().ok_or("missing contribution stage")?)?;pending.clear();edges.clear();pending_bytes=0;}
   touched.extend(apply(&records,&mut state,&row,true)?);if state.proofs.insert(owner.clone(),*proof).is_none(){state.bytes+=owner.len()+128;}
   if state.bytes>24*1024*1024{return Err("owner oracle counted frontier exceeds 24 MiB".into());}
  }
  }
  if !pending.is_empty(){publish_owned(&records,&pending,&edges,contribution_stage.as_ref().ok_or("missing contribution stage")?)?;}
  // Contributions are durably authored before receipt edges point at them.
  // A first immutable receipt retains its historical recorded source closure;
  // same-result changes may decline admission, but never rebind owned edges.
  let receipt_stage=if receipt_needed.is_empty(){None}else{Some(store.begin_producer_stage(None).map_err(|e|e.to_string())?)};
  for window in receipt_needed.chunks(128){
   let names:Vec<_>=window.iter().map(|(_,proof)|format!("receipt:{}",snapshot::key_string(proof))).collect();
   let locators:Vec<_>=names.iter().map(|name|records.locator_key(name)).collect();
   let read=store.read_many_bounded(&locators,64*1024,8*1024*1024,None).map_err(|e|e.to_string())?;
   let witnesses:Vec<_>=read.witnesses.into_iter().filter(|w|w.value_digest.is_some()).collect();
   let stage=receipt_stage.as_ref().ok_or("missing receipt stage")?;
   if !witnesses.is_empty()&&stage.retain_named(&witnesses,None).map_err(|e|e.to_string())?!=dm_store::Commit::Applied{return Err("receipt retention conflict".into());}
   let existing=records.read_many(&names,64*1024,8*1024*1024,None).map_err(|e|e.to_string())?;
   if existing.len()!=window.len(){return Err("receipt publication extent".into());}
   let mut rows=Vec::new();let mut edges=BTreeMap::new();let mut bytes=0usize;
   for(((ordinal,proof),name),old)in window.iter().zip(names).zip(existing){if old.is_none(){
    let owner=candidates.get(*ordinal).ok_or("missing receipt owner")?;let proof=*proof;
    let mut receipt=self.queries.receipt(owner,proof)?;let payload=match encode_limited(&receipt,64*1024){Ok(bytes)=>bytes,Err(_)=>{receipt.inputs.clear();encode_limited(&receipt,64*1024)?}};
    if !rows.is_empty()&&bytes+payload.len()>4*1024*1024{publish_owned(&records,&rows,&edges,stage)?;rows.clear();edges.clear();bytes=0;}
    bytes+=payload.len();edges.insert(records.locator_key(&name),vec![records.locator_key(&format!("contribution:{}",snapshot::key_string(&proof)))]);rows.push((name,payload));
   }}
   if !rows.is_empty(){publish_owned(&records,&rows,&edges,stage)?;}
  }
  // This is a projection of the authenticated counted state, not another
  // semantic authority. Unchanged proof rosters share the existing result;
  // accepted contribution deltas replace only the names they actually touch.
  if !rebuild&&self.result.is_none()&&state.count_sources.iter().any(Option::is_some){return Err("oracle addressed counts lack resolved projection".into());}
  let mut result_bytes=if rebuild{0}else{self.result_bytes};
  let mut result=if rebuild{None}else{self.result.clone()}.unwrap_or_else(||{
   result_bytes=0;
   state.counts.iter().map(|(name,count)|{
    let value=resolve_count(count);
    result_bytes+=name.len()+128+value.as_ref().map_or(0,|value|value.len()+64);
    (name.clone(),value)
   }).collect()
  });
  for name in touched{
   let value=state.counts.get(&name).map(resolve_count);
   if result.get(&name)==value.as_ref(){continue;}
   if let Some(old)=result.remove(&name){result_bytes=result_bytes.saturating_sub(name.len()+128+old.as_ref().map_or(0,|value|value.len()+64));}
   if let Some(value)=value{
    result_bytes+=name.len()+128+value.as_ref().map_or(0,|value|value.len()+64);
    result.insert(name,value);
   }
  }
  if result_bytes>24*1024*1024{return Err("owner oracle result projection bound".into());}
  let publication=if !self.durable||rebuild||removed!=0||!changed.is_empty()||self.publication.as_ref().is_some_and(|publication|!publication.projected||!publication.readsets){Some(persist(&store,&records,descriptor,&state,if rebuild{None}else{self.state.as_ref()},if rebuild{None}else{self.publication.as_ref()})?)}else{self.publication.clone()};
  // Complete parent index ownership and its reader pin precede eligibility of
  // these newly authored contribution rows. Existing legacy roots stay safe.
  if let Some(stage)=contribution_stage{stage.mark_complete_packed_members(None).map_err(|e|e.to_string())?;}
  if let Some(stage)=receipt_stage{stage.mark_complete_packed_members(None).map_err(|e|e.to_string())?;}
  if let Some(publication)=&publication{state.address_counts(publication);}
  state.proofs.clear_touched();state.counts.clear_touched();
  self.durable=true;self.result=Some(result.clone());self.result_bytes=result_bytes;self.bytes=state.bytes;self.state=Some(state);self.publication=publication;
  self.queries.accepted(removals);
  if std::env::var_os("DM_BUILD_TRACE").is_some(){eprintln!("DM_BUILD_TRACE owner global oracle aggregate: candidates={} unchanged={unchanged} reused={reused} derived={derived} removed={} resident_bytes={} seconds={:.3}",candidates.len(),removed,self.bytes,started.elapsed().as_secs_f64());}
  Ok(result)
 }
}
fn publish_owned(records:&PackedRecords,rows:&[(String,Vec<u8>)],edges:&BTreeMap<Key,Vec<Key>>,stage:&ProducerStage)->Result<(),String>{match records.write_many_owned(rows,edges,stage,None).map_err(|e|e.to_string())?{dm_store::Commit::Applied=>Ok(()),dm_store::Commit::Conflict=>Err("owner oracle staged publication conflict".into())}}
fn pin_part(_store:&Store,records:&PackedRecords,name:&str)->Result<RootPin,String>{
 records.pin(name,None).map_err(|e|e.to_string())?.ok_or_else(||"owner oracle index locator missing".into())
}
fn persist(store:&Store,records:&PackedRecords,_descriptor:&str,state:&State,prior:Option<&State>,accepted:Option<&Publication>)->Result<Publication,String>{
 // Shards are the authoritative producer maps, not a second lookup index.
 // Accepted index ownership licenses unchanged page descriptors throughout
 // this transaction; changed pages remain staged until their parent owns them.
 let stage=store.begin_producer_stage(None).map_err(|e|e.to_string())?;
 let mut owners=accepted.map(|p|p.owners.clone()).unwrap_or_else(||std::array::from_fn(|_|Arc::from([])));
 let mut counts=accepted.map(|p|p.counts.clone()).unwrap_or_else(||std::array::from_fn(|_|Arc::from([])));
 let mut resolved=accepted.map(|p|p.resolved.clone()).unwrap_or_else(||std::array::from_fn(|_|Arc::from([])));
 let mut pending=Vec::new();let mut edges=BTreeMap::new();let mut pending_bytes=0usize;
 fn enqueue(records:&PackedRecords,prefix:&str,bytes:Vec<u8>,children:Vec<Key>,pending:&mut Vec<(String,Vec<u8>)>,edges:&mut BTreeMap<Key,Vec<Key>>,pending_bytes:&mut usize,stage:&ProducerStage)->Result<String,String>{
  if bytes.len()>2*1024*1024||children.len()>512{return Err("owner oracle part bound".into());}
  let name=format!("{prefix}:{:x}",Sha256::digest(&bytes));
  if !pending.is_empty()&&pending_bytes.saturating_add(bytes.len())>2*1024*1024{publish_owned(records,pending,edges,stage)?;pending.clear();edges.clear();*pending_bytes=0;}
  *pending_bytes+=bytes.len();edges.insert(records.locator_key(&name),children);pending.push((name.clone(),bytes));
  if pending.len()>=64{publish_owned(records,pending,edges,stage)?;pending.clear();edges.clear();*pending_bytes=0;}
  Ok(name)
 }
 let full=prior.is_none()||accepted.is_none();let mut changed_owners=0usize;let mut changed_counts=0usize;let mut encoded_bytes=0usize;
 let full_owners=full||accepted.is_some_and(|p|!p.readsets);
 let owner_shards:Vec<_>=if full_owners{(0..=255).collect()}else{state.proofs.touched_partitions().collect()};
 for id in owner_shards{
  if !full_owners&&prior.is_some_and(|old|state.proofs.unchanged_partition(&old.proofs,id)){continue;}
  changed_owners+=1;let mut pages=Vec::new();let mut iterator=state.proofs.partition(id).iter();
  loop{let rows:Vec<_>=iterator.by_ref().take(512).collect();if rows.is_empty(){break;}
  let children:BTreeSet<_>=rows.iter().map(|(_,proof)|records.locator_key(&format!("receipt:{}",snapshot::key_string(proof)))).collect();
  let bytes=encode(&rows)?;encoded_bytes+=bytes.len();pages.push(enqueue(records,"owners-readsets",bytes,children.into_iter().collect(),&mut pending,&mut edges,&mut pending_bytes,&stage)?);
  }owners[id as usize]=pages.into();
 }
 let full_counts=full||accepted.is_some_and(|publication|!publication.projected);
 let count_shards:Vec<_>=if full_counts{(0..=255).collect()}else{state.counts.touched_partitions().collect()};
 for id in count_shards{
  if !full_counts&&prior.is_some_and(|old|old.count_sources[id as usize].is_none()&&state.counts.unchanged_partition(&old.counts,id)){continue;}
  if state.count_sources[id as usize].is_some(){return Err("oracle changed count shard is still addressed".into());}
  changed_counts+=1;let mut pages=Vec::new();let mut facets=Vec::new();let mut iterator=state.counts.partition(id).iter();
  loop{let rows:Vec<_>=iterator.by_ref().take(512).collect();if rows.is_empty(){break;}
   let bytes=encode(&rows)?;encoded_bytes+=bytes.len();let source=enqueue(records,"counts",bytes,Vec::new(),&mut pending,&mut edges,&mut pending_bytes,&stage)?;
   // This facet is minted by the same Count producer, bound to its exact
   // immutable page. It does not independently cache or derive semantic truth.
   let projection=CountProjectionRef{version:1,source:&source,rows:rows.iter().map(|(name,count)|(*name,resolve_count_ref(count))).collect()};
   let bytes=encode(&projection)?;encoded_bytes+=bytes.len();let facet=enqueue(records,"resolved",bytes,vec![records.locator_key(&source)],&mut pending,&mut edges,&mut pending_bytes,&stage)?;
   pages.push(source);facets.push(facet);
  }
  counts[id as usize]=pages.into();resolved[id as usize]=facets.into();
 }
 if !pending.is_empty(){publish_owned(records,&pending,&edges,&stage)?;}
 let index=Index{version:4,owner_count:state.proofs.len(),owners:owners.iter().flat_map(|pages|pages.iter().cloned()).collect(),counts:counts.iter().flat_map(|pages|pages.iter().cloned()).collect(),resolved:resolved.iter().flat_map(|pages|pages.iter().cloned()).collect()};
 if index.owners.len()+index.counts.len()>512{return Err("owner oracle index bounds".into());}
 if index.counts.len()!=index.resolved.len(){return Err("oracle resolved page coverage".into());}
 let children=index.owners.iter().chain(&index.resolved).map(|name|records.locator_key(name)).collect();
 let bytes=encode(&index)?;if bytes.len()>2*1024*1024{return Err("owner oracle index payload bound".into());}
 let name=format!("state:{:x}",Sha256::digest(&bytes));publish_owned(records,&[(name.clone(),bytes)],&BTreeMap::from([(records.locator_key(&name),children)]),&stage)?;
 let pin=pin_part(store,records,&name)?;
 // Keep the pre-existing mutable hint's conservative legacy root policy. It
 // owns the complete index; no blanket eligibility is assigned to this hint.
 publish(records,&[("head".into(),encode(&name)?)],&BTreeMap::from([(records.locator_key("head"),vec![records.locator_key(&name)])]))?;
 stage.mark_complete_packed_members(None).map_err(|e|e.to_string())?;
 if std::env::var_os("DM_BUILD_TRACE").is_some(){eprintln!("DM_BUILD_TRACE owner oracle shard publication: owner_shards={changed_owners} count_shards={changed_counts} encoded_bytes={encoded_bytes} full={full}");}
 Ok(Publication{owners,counts,resolved,projected:true,readsets:true,pin})
}
fn authenticate_part(name:&str,prefix:&str,bytes:Option<Vec<u8>>)->Result<Option<Vec<u8>>,String>{let Some(digest)=name.strip_prefix(&format!("{prefix}:"))else{return Err("owner oracle part name".into())};if snapshot::parse_digest(digest).is_none(){return Err("owner oracle part digest".into());}let Some(bytes)=bytes else{return Ok(None)};if format!("{:x}",Sha256::digest(&bytes))!=digest{return Err("owner oracle part identity".into());}Ok(Some(bytes))}
fn read_part(records:&PackedRecords,name:&str,prefix:&str)->Result<Option<Vec<u8>>,String>{let rows=records.read_many(&[name.to_owned()],2*1024*1024,2*1024*1024,None).map_err(|e|e.to_string())?;authenticate_part(name,prefix,rows.into_iter().next().flatten())}
fn decode_count_rows(bytes:&[u8],bucket:u8)->Result<Vec<(String,Count)>,String>{
 let decoded:PageRows<(BoundedText,Count)>=rmp_serde::from_slice(bytes).map_err(|e|e.to_string())?;
 let rows:Vec<_>=decoded.0.into_iter().map(|(name,count)|(name.0,count)).collect();
 if rows.is_empty()||rows.len()>512||rows.windows(2).any(|rows|rows[0].0>=rows[1].0){return Err("oracle count page extent/order".into());}
 if rows.iter().any(|(name,count)|PartitionedStringMap::<Count>::partition_for(name)!=bucket||count.symbols.values().any(|value|*value==0)){return Err("oracle count page semantic shape".into());}
 Ok(rows)
}
type ResolvedMap=im::OrdMap<String,Option<String>>;
type Restored=(State,Publication,Option<(ResolvedMap,usize)>);
fn restore(store:&Store,records:&PackedRecords)->Result<Option<Restored>,String>{
 let rows=records.read_many(&["head".into()],1024,1024,None).map_err(|e|e.to_string())?;let Some(bytes)=rows.into_iter().next().flatten()else{return Ok(None)};let name:String=rmp_serde::from_slice(&bytes).map_err(|e|e.to_string())?;
 let pin=pin_part(store,records,&name)?;
 let Some(bytes)=read_part(records,&name,"state")?else{return Ok(None)};let index:Index=rmp_serde::from_slice(&bytes).map_err(|e|e.to_string())?;if !matches!(index.version,2|3|4)||index.owner_count>100000||index.owners.len()+index.counts.len()>512||index.resolved.len()>512{return Err("owner oracle index bounds".into());}
 if (index.version>=3&&index.counts.len()!=index.resolved.len())||(index.version==2&&!index.resolved.is_empty()){return Err("oracle projection version/coverage".into());}
 if index.counts.iter().any(|name|name.strip_prefix("counts:").and_then(snapshot::parse_digest).is_none()){return Err("oracle count source identity".into());}
 let mut state=State::default();
 let mut owners:[Vec<String>;256]=std::array::from_fn(|_|Vec::new());let mut counts:[Vec<String>;256]=std::array::from_fn(|_|Vec::new());
 let mut resolved:[Vec<String>;256]=std::array::from_fn(|_|Vec::new());let mut result=im::OrdMap::new();let mut result_bytes=0usize;
 let mut owner_extents=[0usize;256];let mut count_extents=[0usize;256];let mut owner_bucket=None;let mut count_bucket=None;
 for page in index.owners{
  let Some(bytes)=read_part(records,&page,if index.version>=4{"owners-readsets"}else{"owners"})?else{return Ok(None)};let decoded:PageRows<(BoundedText,[u8;32])>=rmp_serde::from_slice(&bytes).map_err(|e|e.to_string())?;
  let rows:Vec<_>=decoded.0.into_iter().map(|(name,proof)|(name.0,proof)).collect();
  if rows.is_empty()||rows.len()>512{return Err("owner oracle owner extent".into());}
  let bucket=PartitionedStringMap::<[u8;32]>::partition_for(&rows[0].0);
  if owner_bucket.is_some_and(|old|old>bucket)||(!owners[bucket as usize].is_empty()&&owner_extents[bucket as usize]!=512)||state.proofs.partition(bucket).iter().next_back().is_some_and(|(key,_)|key>=&rows[0].0){return Err("owner oracle owner partition order".into());}
  owner_bucket=Some(bucket);owner_extents[bucket as usize]=rows.len();
  if rows.windows(2).any(|rows|rows[0].0>=rows[1].0){return Err("owner oracle owner page order".into());}
  for(owner,proof)in rows{let charge=owner.capacity()+128;if state.bytes.saturating_add(charge)>24*1024*1024{return Err("owner oracle frontier bound".into());}if owner.len()>16384||PartitionedStringMap::<[u8;32]>::partition_for(&owner)!=bucket||state.proofs.insert(owner,proof).is_some(){return Err("owner oracle duplicate or mispartitioned owner".into());}state.bytes+=charge;}
  owners[bucket as usize].push(page);
 }
 if index.version==2{for page in index.counts{
  let Some(bytes)=read_part(records,&page,"counts")?else{return Ok(None)};let decoded:PageRows<(BoundedText,Count)>=rmp_serde::from_slice(&bytes).map_err(|e|e.to_string())?;
  let rows:Vec<_>=decoded.0.into_iter().map(|(name,count)|(name.0,count)).collect();
  if rows.is_empty()||rows.len()>512{return Err("owner oracle count extent".into());}
  let bucket=PartitionedStringMap::<Count>::partition_for(&rows[0].0);
  if count_bucket.is_some_and(|old|old>bucket)||(!counts[bucket as usize].is_empty()&&count_extents[bucket as usize]!=512)||state.counts.partition(bucket).iter().next_back().is_some_and(|(key,_)|key>=&rows[0].0){return Err("owner oracle count partition order".into());}
  count_bucket=Some(bucket);count_extents[bucket as usize]=rows.len();
  if rows.windows(2).any(|rows|rows[0].0>=rows[1].0){return Err("owner oracle count page order".into());}
  for(name,count)in rows{let charge=count_charge(&name,&count);if state.bytes.saturating_add(charge)>24*1024*1024{return Err("owner oracle frontier bound".into());}if name.len()>16384||PartitionedStringMap::<Count>::partition_for(&name)!=bucket||count.symbols.keys().any(|symbol|symbol.len()>16384)||count.symbols.values().any(|count|*count==0)||state.counts.insert(name,count).is_some(){return Err("owner oracle invalid count row".into());}state.bytes+=charge;state.count_bytes+=charge;}
  counts[bucket as usize].push(page);
 }}else{
  let mut previous_name=None;
  for (group,batch)in index.resolved.chunks(4).enumerate(){
   let payloads=records.read_many(batch,2*1024*1024,8*1024*1024,None).map_err(|e|e.to_string())?;
   if payloads.len()!=batch.len(){return Err("oracle resolved restore extent".into());}
   for(offset,(page,bytes))in batch.iter().zip(payloads).enumerate(){
    let Some(bytes)=authenticate_part(page,"resolved",bytes)?else{return Ok(None)};
    let projection:CountProjection=rmp_serde::from_slice(&bytes).map_err(|e|e.to_string())?;
    let source=&index.counts[group*4+offset];
    if projection.version!=1||&projection.source!=source||projection.rows.is_empty(){return Err("oracle resolved source/shape".into());}
    let bucket=PartitionedStringMap::<Count>::partition_for(&projection.rows[0].0);
    if count_bucket.is_some_and(|old|old>bucket)||(!counts[bucket as usize].is_empty()&&count_extents[bucket as usize]!=512){return Err("oracle resolved partition order".into());}
    if count_bucket==Some(bucket)&&previous_name.as_ref().is_some_and(|last:&String|last>=&projection.rows[0].0){return Err("oracle resolved page order".into());}
    if projection.rows.windows(2).any(|rows|rows[0].0>=rows[1].0){return Err("oracle resolved row order".into());}
    previous_name=projection.rows.last().map(|(name,_)|name.clone());count_bucket=Some(bucket);count_extents[bucket as usize]=projection.rows.len();
    for(name,value)in projection.rows{
     if PartitionedStringMap::<Count>::partition_for(&name)!=bucket||result.contains_key(&name){return Err("oracle resolved duplicate/mispartitioned name".into());}
     result_bytes+=name.capacity()+128+value.as_ref().map_or(0,|value:&String|value.capacity()+64);if result_bytes>24*1024*1024{return Err("owner oracle result projection bound".into());}result.insert(name,value);
    }
    counts[bucket as usize].push(source.clone());resolved[bucket as usize].push(page.clone());
   }
  }
 }
 if state.proofs.len()!=index.owner_count{return Err("owner oracle count mismatch".into());}
 state.proofs.clear_touched();state.counts.clear_touched();
 let publication=Publication{owners:owners.map(Arc::from),counts:counts.map(Arc::from),resolved:resolved.map(Arc::from),projected:index.version>=3,readsets:index.version>=4,pin};
 if publication.projected{state.address_counts(&publication);}
 if std::env::var_os("DM_BUILD_TRACE").is_some(){eprintln!("DM_BUILD_TRACE owner oracle cold restore: lazy_counts={} count_pages={} eager_count_rows={} resolved_names={}",publication.projected,publication.counts.iter().map(|pages|pages.len()).sum::<usize>(),state.counts.len(),result.len());}
 Ok(Some((state,publication,(index.version>=3).then_some((result,result_bytes)))))
}
