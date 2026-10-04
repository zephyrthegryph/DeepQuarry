//! Disk-composable declaration allocation snapshots. Artifacts are primary;
//! decoded skeletons are an optional bounded acceleration layer.
use super::*;
use std::io::{self, Read, Write};
const CHUNK: usize = 4 * 1024 * 1024;
const MAX_COMPONENT: usize = 512 * 1024 * 1024;
const MAX_ITEMS: usize = 2_000_000;
const LEGACY_FRAGMENTS:&str="declaration-snapshot-fragments-v5";
const PRIOR_FRAGMENTS:&str="declaration-snapshot-fragments-v6";
const NAMESPACE: &str = "declaration-snapshot-fragments-v7";
const PRIOR_MANIFESTS:&str="declaration-snapshot-manifest-v7";
const CURRENT_MANIFESTS:&str="declaration-snapshot-manifest-v8";
const SCOPES:&str="declaration-snapshot-scopes-v2";
const SELECTORS:&str="declaration-snapshot-input-selectors-v1";
const MANIFESTS: &str = "declaration-snapshot-manifest-v5";
#[derive(Serialize, Deserialize)]
struct Manifest {
    #[serde(default)] fragment_version:u8,
    #[serde(default)] input_key:String,
    image: Vec<String>, strings: Vec<String>, proc_paths: Vec<String>, class_paths: Vec<String>,
    pending: Vec<Vec<String>>,
    #[serde(default)] pending_roster:Option<Vec<String>>,
    #[serde(default)] physical_roster:Option<dm_store::QueryResultDescriptor>,
    dynamic: Vec<Vec<String>>, initializer_globals: Vec<String>,
    initializers:Vec<Vec<String>>, modified_initializers:Vec<Vec<String>>,
    global_proc_ids: Vec<String>, shared: Vec<String>, invocations: Vec<Vec<String>>,
    #[serde(default)] invocation_directory:Option<String>,
    #[serde(default)] owner_bindings:Option<String>,
    #[serde(default)] shared_declarations:Option<Vec<String>>,
    #[serde(default)] source_backed_initializers:bool,
}
/// Transport facets of the same shared declaration producer, owned by the
/// complete skeleton manifest. This is not an independent semantic selector.
#[derive(Serialize,Deserialize)]
struct SharedDeclarations {identity:String,globals:Globals,types:GlobalTypes,#[serde(default)] procedures:Option<ProcedureIds>}
/// Physical assignment rows refer to a canonical symbolic path directory.
/// The directory is a representation of the current producer output, not a
/// lookup cache or a semantic admission proof. Repeated owner paths are never
/// encoded once per invocation or hydrated as independent String allocations.
#[derive(Serialize,Deserialize)]
struct PendingRoster {
    version:u32,
    #[serde(deserialize_with="bounded_roster_values")]
    paths:Vec<Arc<str>>,
    #[serde(deserialize_with="bounded_roster_values")]
    rows:Vec<(u32,Option<u32>,bool)>,
}
const PHYSICAL_ROSTER_RESULTS:&str="declaration-physical-roster-results-v1";
const PHYSICAL_ROSTER_SELECTORS:&str="declaration-physical-roster-selectors-v1";
#[derive(Serialize,Deserialize)]
struct PhysicalRosterPage{input:String,count:usize,result:dm_store::QueryResultDescriptor}
#[derive(Serialize,Deserialize)]
struct PhysicalRosterBranch{version:u8,#[serde(deserialize_with="bounded_roster_parts")]pages:Vec<PhysicalRosterPage>}
#[derive(Serialize,Deserialize)]
struct PhysicalRosterRoot{version:u8,count:usize,order:[u8;32],#[serde(deserialize_with="bounded_roster_parts")]branches:Vec<dm_store::QueryResultDescriptor>}
#[derive(Deserialize)]
struct PhysicalRosterValues{version:u32,#[serde(deserialize_with="bounded_roster_page_values")]paths:Vec<Arc<str>>,#[serde(deserialize_with="bounded_roster_page_values")]rows:Vec<(u32,Option<u32>,bool)>}
fn bounded_roster_values<'de,D:serde::Deserializer<'de>,T:Deserialize<'de>>(deserializer:D)->Result<Vec<T>,D::Error>{
 struct Visitor<T>(std::marker::PhantomData<T>);impl<'de,T:Deserialize<'de>>serde::de::Visitor<'de>for Visitor<T>{type Value=Vec<T>;fn expecting(&self,f:&mut std::fmt::Formatter)->std::fmt::Result{f.write_str("bounded physical roster values")}fn visit_seq<A:serde::de::SeqAccess<'de>>(self,mut seq:A)->Result<Self::Value,A::Error>{let mut rows=Vec::new();while let Some(row)=seq.next_element()?{if rows.len()==MAX_ITEMS{return Err(serde::de::Error::custom("physical roster item bound"))}rows.push(row)}Ok(rows)}}deserializer.deserialize_seq(Visitor(std::marker::PhantomData))
}
fn bounded_roster_parts<'de,D:serde::Deserializer<'de>,T:Deserialize<'de>>(deserializer:D)->Result<Vec<T>,D::Error>{
 struct Visitor<T>(std::marker::PhantomData<T>);impl<'de,T:Deserialize<'de>>serde::de::Visitor<'de>for Visitor<T>{type Value=Vec<T>;fn expecting(&self,f:&mut std::fmt::Formatter)->std::fmt::Result{f.write_str("bounded physical roster parts")}fn visit_seq<A:serde::de::SeqAccess<'de>>(self,mut seq:A)->Result<Self::Value,A::Error>{let mut rows=Vec::new();while let Some(row)=seq.next_element()?{if rows.len()==512{return Err(serde::de::Error::custom("physical roster part bound"))}rows.push(row)}Ok(rows)}}deserializer.deserialize_seq(Visitor(std::marker::PhantomData))
}
fn bounded_roster_page_values<'de,D:serde::Deserializer<'de>,T:Deserialize<'de>>(deserializer:D)->Result<Vec<T>,D::Error>{
 struct Visitor<T>(std::marker::PhantomData<T>);impl<'de,T:Deserialize<'de>>serde::de::Visitor<'de>for Visitor<T>{type Value=Vec<T>;fn expecting(&self,f:&mut std::fmt::Formatter)->std::fmt::Result{f.write_str("at most1024 physical roster page values")}fn visit_seq<A:serde::de::SeqAccess<'de>>(self,mut seq:A)->Result<Self::Value,A::Error>{let mut rows=Vec::new();while let Some(row)=seq.next_element()?{if rows.len()==MAX_GROUP_ROWS{return Err(serde::de::Error::custom("physical roster page item bound"))}rows.push(row)}Ok(rows)}}deserializer.deserialize_seq(Visitor(std::marker::PhantomData))
}
fn roster_encode<T:Serialize+?Sized>(value:&T)->io::Result<Vec<u8>>{let mut bytes=dm_store::BoundedBytes::new(1024*1024);value.serialize(&mut rmp_serde::Serializer::new(&mut bytes).with_struct_map()).map_err(|error|io::Error::new(io::ErrorKind::Unsupported,error.to_string()))?;Ok(bytes.into_inner())}
fn roster_text(hash:&mut Sha256,text:&str){hash.update((text.len()as u64).to_le_bytes());hash.update(text.as_bytes());}
fn physical_roster_page_input(rows:&[OwnedPendingProc],order:&[crate::ProcKey])->io::Result<String>{
 if rows.len()!=order.len(){return Err(io::Error::new(io::ErrorKind::InvalidData,"physical roster page order extent"))}
 let mut hash=Sha256::new();hash.update(b"physical-roster-page-input-v1");hash.update((rows.len()as u64).to_le_bytes());
 for(row,key)in rows.iter().zip(order){roster_text(&mut hash,&key.path);hash.update(key.occurrence.to_le_bytes());roster_text(&mut hash,&row.owner_path);hash.update([row.verb as u8,row.owner.is_some()as u8]);if let Some(owner)=row.owner{hash.update(owner.to_le_bytes());}}
 Ok(format!("page:{:x}",hash.finalize()))
}
/// One output producer observes physical owner/verb rows plus actual authored
/// key order. Local dictionaries never renumber an unrelated roster page.
pub(super) fn publish_physical_roster(store:&Store,rows:&[OwnedPendingProc],directory:&InvocationDirectory)->io::Result<(dm_store::QueryResultDescriptor,dm_store::ProducerStage)>{
 if rows.len()>MAX_ITEMS||rows.len()!=directory.len(){return Err(io::Error::new(io::ErrorKind::Unsupported,"physical roster extent unsupported"))}
 let order=directory.order();let results=dm_store::QueryResults::new(store.clone(),PHYSICAL_ROSTER_RESULTS)?;let selectors=dm_store::PackedRecords::new(store.clone(),PHYSICAL_ROSTER_SELECTORS)?;
 let outer=store.begin_producer_stage(None)?;let mut boundaries=Vec::new();let mut first=0;
 for(ordinal,key)in order.iter().enumerate(){let count=ordinal+1-first;if count<MIN_GROUP_ROWS{continue}let anchor=crate::content_hash::compact(b"physical-roster-anchor-v1",key).ok_or_else(||io::Error::other("physical roster anchor encode"))?;if crate::content_hash::ordered_anchor_boundary(count,MIN_GROUP_ROWS,MAX_GROUP_ROWS,&anchor){boundaries.push((first,ordinal+1));first=ordinal+1;}}
 if first<rows.len(){boundaries.push((first,rows.len()));}
 if boundaries.len().div_ceil(128)>512{return Err(io::Error::new(io::ErrorKind::Unsupported,"physical roster branch bound"))}
 let account=Arc::new(dm_output::retained_memory::AllocationAccount::default());
 let _directory_reservation=account.reserve(boundaries.capacity()*std::mem::size_of::<(usize,usize)>()+512*640+128);
 let mut branches=Vec::new();let mut reused=0usize;let mut encoded=0usize;
 for group in boundaries.chunks(128){
  let stage=store.begin_producer_stage(None)?;let mut inputs=Vec::with_capacity(group.len());
  for &(start,end)in group{inputs.push(physical_roster_page_input(&rows[start..end],&order[start..end])?);}
  // Acquire optional selectors before payload demand. Their exact producer
  // edges protect result locators while this current generation is composed.
  let selector_keys=inputs.iter().map(|name|selectors.locator_key(name)).collect::<Vec<_>>();let witnessed=store.witness_many(&selector_keys,128*1024,None)?;let positions=witnessed.iter().enumerate().filter_map(|(index,row)|row.value_digest.is_some().then_some(index)).collect::<Vec<_>>();let present=witnessed.into_iter().filter(|row|row.value_digest.is_some()).collect::<Vec<_>>();
  if !present.is_empty(){applied(stage.retain_named(&present,None)?)?;}
  let present_names=positions.iter().map(|index|inputs[*index].clone()).collect::<Vec<_>>();let observed=selectors.read_many(&present_names,16*1024,4*1024*1024,None)?;let mut known=vec![None;inputs.len()];
  for(position,value)in positions.into_iter().zip(observed){known[position]=Some(value.ok_or_else(||io::Error::new(io::ErrorKind::InvalidData,"pinned physical roster selector disappeared"))?);}
  // Account the bounded encoded window and its writer copy, compact selectors,
  // local dictionaries, and descriptor planning metadata separately from the
  // already-owned source Arc paths. No source backing is cloned into this budget.
  let _window_reservation=account.reserve(8*1024*1024+known.iter().flatten().map(Vec::capacity).sum::<usize>()+group.len()*2048+MAX_GROUP_ROWS*128);
  let mut pages=Vec::<Option<PhysicalRosterPage>>::with_capacity(group.len());let mut pending=Vec::<dm_store::QueryResultRecord>::new();let mut pending_positions=Vec::<usize>::new();let mut pending_bytes=0usize;
  for(index,(&(start,end),input))in group.iter().zip(&inputs).enumerate(){
   let descriptor=if let Some(bytes)=&known[index]{let descriptor:dm_store::QueryResultDescriptor=rmp_serde::from_slice(bytes).map_err(io::Error::other)?;results.validate_descriptor(&descriptor)?;if descriptor.key()!=input{return Err(io::Error::new(io::ErrorKind::InvalidData,"physical roster selector input mismatch"))}reused+=1;Some(descriptor)}else{None};
   if let Some(descriptor)=descriptor{pages.push(Some(PhysicalRosterPage{input:input.clone(),count:end-start,result:descriptor}));continue}
   let local=PendingRoster::capture(&rows[start..end]).ok_or_else(||io::Error::new(io::ErrorKind::Unsupported,"physical roster page metadata bound"))?;let payload=roster_encode(&local)?;
   if !pending.is_empty()&&pending_bytes.saturating_add(payload.len()+256)>4*1024*1024{let published=results.publish_owned(&pending,&stage,None)?;for(position,descriptor)in pending_positions.drain(..).zip(published){pages[position]=Some(PhysicalRosterPage{input:inputs[position].clone(),count:group[position].1-group[position].0,result:descriptor});}pending.clear();pending_bytes=0;}
   pending_bytes+=payload.len()+256;pending.push(dm_store::QueryResultRecord{key:input.clone(),payload,dependencies:Vec::new()});pending_positions.push(index);pages.push(None);encoded+=1;
  }
  if !pending.is_empty(){let published=results.publish_owned(&pending,&stage,None)?;for(position,descriptor)in pending_positions.into_iter().zip(published){pages[position]=Some(PhysicalRosterPage{input:inputs[position].clone(),count:group[position].1-group[position].0,result:descriptor});}}
  let pages=pages.into_iter().collect::<Option<Vec<_>>>().ok_or_else(||io::Error::other("physical roster publication incomplete"))?;
  let existing=pages.iter().map(|page|page.result.locator()).filter(|key|!stage.owns(key)).collect::<Vec<_>>();if !existing.is_empty(){let witnessed=store.witness_many(&existing,128*1024,None)?;applied(stage.retain_named(&witnessed,None)?)?;}
  // Selectors are producer-owned optional accelerators; the final branch owns
  // actual result pages directly and does not rely on selector permanence.
  let selector_rows=pages.iter().zip(&known).filter(|(_,known)|known.is_none()).map(|(page,_)|Ok((page.input.clone(),roster_encode(&page.result)?))).collect::<io::Result<Vec<_>>>()?;
  if !selector_rows.is_empty(){let edges=pages.iter().filter(|page|selector_rows.iter().any(|(name,_)|name==&page.input)).map(|page|(selectors.locator_key(&page.input),vec![page.result.locator()])).collect();applied(selectors.write_many_owned(&selector_rows,&edges,&stage,None)?)?;}
  let branch=PhysicalRosterBranch{version:1,pages};let payload=roster_encode(&branch)?;let key=format!("branch:{:x}",Sha256::digest(&payload));let dependencies=branch.pages.iter().map(|page|page.result.locator()).collect();let descriptor=results.publish_owned(&[dm_store::QueryResultRecord{key,payload,dependencies}],&stage,None)?.pop().ok_or_else(||io::Error::other("physical roster branch result missing"))?;
  let witnessed=store.witness_many(&[descriptor.locator()],128*1024,None)?;applied(outer.retain_named(&witnessed,None)?)?;stage.mark_complete_packed_members(None)?;branches.push(descriptor);
 }
 let root=PhysicalRosterRoot{version:1,count:rows.len(),order:directory.physical_roster_order_identity(),branches};let payload=roster_encode(&root)?;let key=format!("root:{:x}",Sha256::digest(&payload));let dependencies=root.branches.iter().map(dm_store::QueryResultDescriptor::locator).collect();let descriptor=results.publish_owned(&[dm_store::QueryResultRecord{key,payload,dependencies}],&outer,None)?.pop().ok_or_else(||io::Error::other("physical roster root result missing"))?;
 if std::env::var_os("DM_BUILD_TRACE").is_some(){eprintln!("DM_BUILD_TRACE physical pending roster: pages_reused={reused} pages_encoded={encoded} current_rows={}",rows.len());}Ok((descriptor,outer))
}
fn restore_physical_roster(store:&Store,descriptor:&dm_store::QueryResultDescriptor,directory:&InvocationDirectory)->io::Result<Vec<OwnedPendingProc>>{
 let results=dm_store::QueryResults::new(store.clone(),PHYSICAL_ROSTER_RESULTS)?;results.validate_descriptor(descriptor)?;
 let payload=results.read_many(std::slice::from_ref(descriptor),1024*1024,1024*1024,None)?.pop().flatten().ok_or_else(||io::Error::new(io::ErrorKind::InvalidData,"physical roster root absent"))?;
 if descriptor.key()!=format!("root:{:x}",Sha256::digest(&payload)){return Err(io::Error::new(io::ErrorKind::InvalidData,"physical roster root input mismatch"))}
 let root:PhysicalRosterRoot=rmp_serde::from_slice(&payload).map_err(io::Error::other)?;
 if root.version!=1||root.count>MAX_ITEMS||root.count!=directory.len()||root.order!=directory.physical_roster_order_identity(){return Err(io::Error::new(io::ErrorKind::InvalidData,"physical roster current order mismatch"))}
 let account=Arc::new(dm_output::retained_memory::AllocationAccount::default());let mut reservation=account.reserve(4*1024*1024);
 let order=directory.order();let mut rows=Vec::new();let mut paths=BTreeMap::<Arc<str>,Arc<str>>::new();let mut charge=0usize;
 for branch_descriptor in root.branches{results.validate_descriptor(&branch_descriptor)?;let payload=results.read_many(std::slice::from_ref(&branch_descriptor),1024*1024,1024*1024,None)?.pop().flatten().ok_or_else(||io::Error::new(io::ErrorKind::InvalidData,"physical roster branch absent"))?;
  if branch_descriptor.key()!=format!("branch:{:x}",Sha256::digest(&payload)){return Err(io::Error::new(io::ErrorKind::InvalidData,"physical roster branch input mismatch"))}
  let branch:PhysicalRosterBranch=rmp_serde::from_slice(&payload).map_err(io::Error::other)?;if branch.version!=1||branch.pages.len()>128{return Err(io::Error::new(io::ErrorKind::InvalidData,"physical roster branch shape"))}
  for group in branch.pages.chunks(4){let descriptors=group.iter().map(|page|page.result.clone()).collect::<Vec<_>>();let values=results.read_many(&descriptors,1024*1024,4*1024*1024,None)?;
   for(page,payload)in group.iter().zip(values){if page.count==0||page.count>MAX_GROUP_ROWS||page.result.key()!=page.input{return Err(io::Error::new(io::ErrorKind::InvalidData,"physical roster page shape"))}let payload=payload.ok_or_else(||io::Error::new(io::ErrorKind::InvalidData,"physical roster page absent"))?;let encoded:PhysicalRosterValues=rmp_serde::from_slice(&payload).map_err(io::Error::other)?;
    let restored=PendingRoster{version:encoded.version,paths:encoded.paths,rows:encoded.rows}.restore().ok_or_else(||io::Error::new(io::ErrorKind::InvalidData,"physical roster values invalid"))?;if restored.len()!=page.count||rows.len().saturating_add(restored.len())>root.count{return Err(io::Error::new(io::ErrorKind::InvalidData,"physical roster page extent mismatch"))}
    if physical_roster_page_input(&restored,&order[rows.len()..rows.len()+restored.len()])?!=page.input{return Err(io::Error::new(io::ErrorKind::InvalidData,"physical roster page current input mismatch"))}
    for mut row in restored{if let Some(path)=paths.get(&row.owner_path){row.owner_path=Arc::clone(path);}else{charge=charge.saturating_add(row.owner_path.len()+80);paths.insert(Arc::clone(&row.owner_path),Arc::clone(&row.owner_path));}charge=charge.saturating_add(2*std::mem::size_of::<OwnedPendingProc>());if charge>16*1024*1024{return Err(io::Error::new(io::ErrorKind::InvalidData,"physical roster restore metadata bound"))}reservation.resize(charge+4*1024*1024);rows.push(row);}
   }
  }
 }
 if rows.len()!=root.count{return Err(io::Error::new(io::ErrorKind::InvalidData,"physical roster total extent mismatch"))}Ok(rows)
}
impl PendingRoster {
    fn capture(rows:&[OwnedPendingProc])->Option<Self> {
        if rows.len()>MAX_ITEMS{return None;}
        let names:BTreeSet<_>=rows.iter().map(|row|Arc::clone(&row.owner_path)).collect();
        // Temporary index/row metadata is bounded independently of serialized
        // text; handles borrow the already charged producer path backing.
        if names.len()>MAX_ITEMS||names.len().saturating_mul(80)
            .saturating_add(rows.len().saturating_mul(24))>16*1024*1024{return None;}
        let paths:Vec<_>=names.into_iter().collect();
        let mut ordered=Vec::with_capacity(rows.len());
        for row in rows {
            let at=paths.binary_search_by(|path|path.as_ref().cmp(row.owner_path.as_ref())).ok()?;
            ordered.push((u32::try_from(at).ok()?,row.owner,row.verb));
        }
        Some(Self{version:1,paths,rows:ordered})
    }
    fn restore(self)->Option<Vec<OwnedPendingProc>> {
        if self.version!=1||self.paths.len()>MAX_ITEMS||self.rows.len()>MAX_ITEMS
            ||self.paths.len().saturating_mul(80).saturating_add(self.rows.len().saturating_mul(24))>16*1024*1024
            ||self.paths.windows(2).any(|pair|pair[0]>=pair[1]){return None;}
        self.rows.into_iter().map(|(at,owner,verb)|Some(OwnedPendingProc {
            owner,verb,owner_path:Arc::clone(self.paths.get(at as usize)?),
        })).collect()
    }
}
struct Writes {store:Store,pending:Vec<Change>,bytes:usize,written:usize,pins:Vec<dm_store::RootPin>,pin_bytes:usize,dependencies:BTreeMap<Key,Vec<Key>>,group_roots:Vec<Key>}
fn applied(commit:dm_store::Commit)->io::Result<()>{if commit==dm_store::Commit::Applied{Ok(())}else{Err(io::Error::new(io::ErrorKind::WouldBlock,"snapshot publication conflicted"))}}
impl Writes {
 fn enqueue(&mut self,key:String,encoded:Vec<u8>)->io::Result<()>{self.enqueue_key(Key::new(NAMESPACE,key),encoded)}
 fn enqueue_key(&mut self,key:Key,encoded:Vec<u8>)->io::Result<()> {
  let charge=encoded.len().saturating_add(key.namespace.len()).saturating_add(key.name.len()).saturating_add(128);
  if charge>8*1024*1024{return Err(io::Error::new(io::ErrorKind::InvalidData,"snapshot write exceeds window"));}
  if self.pending.len()==512||self.bytes.saturating_add(charge)>8*1024*1024{self.flush()?;}
  self.bytes+=charge;self.written+=encoded.len();self.pending.push(Change::Put(key,encoded));Ok(())
 }
 fn flush(&mut self)->io::Result<()> {
  if self.pending.is_empty(){return Ok(());}
  let stage=self.store.begin_producer_stage(None)?;
  let mut members:Vec<_>=self.pending.iter().map(|row|match row{Change::Put(key,_)=>key.clone(),_=>unreachable!()}).collect();members.sort();members.dedup();
  // A repeated content fragment in this window needs only one exact writer.
  let mut unique=BTreeMap::new();for row in &self.pending{if let Change::Put(key,value)=row{unique.insert(key,value.as_slice());}}
  let rows:Vec<_>=unique.into_iter().collect();
  let edges:BTreeMap<_,_>=self.dependencies.iter().filter(|(key,_)|members.binary_search(key).is_ok()).map(|(key,children)|(key.clone(),children.clone())).collect();
  let mut reused:Vec<_>=edges.values().flatten().filter(|key|members.binary_search(key).is_err()).cloned().collect();reused.sort();reused.dedup();
  for keys in reused.chunks(512){let witnesses=self.store.witness_many(keys,128*1024,None)?;applied(stage.retain_named(&witnesses,None)?)?;}
  applied(stage.write_named_borrowed(&rows,&edges,None)?)?;
  let mut payload=dm_store::BoundedBytes::new(128*1024);serde_json::to_writer(&mut payload,&members).map_err(io::Error::other)?;let payload=payload.into_inner();
  let root=Key::new("declaration-snapshot-windows-v2",format!("{:x}",Sha256::digest(&payload)));
  applied(stage.write_named_borrowed(&[(&root,payload.as_slice())],&BTreeMap::from([(root.clone(),members.clone())]),None)?)?;
  let root_witness=self.store.witness_many(&[root],128*1024,None)?;let pin=self.store.pin_named_root(&root_witness[0],None)?;
  let charge=pin.retained_bytes()+2*std::mem::size_of::<dm_store::RootPin>();if self.pin_bytes.saturating_add(charge)>8*1024*1024{return Err(io::Error::new(io::ErrorKind::InvalidData,"snapshot publication pin window"));}
  let mut complete=root_witness;complete.extend(self.store.witness_many(&members,128*1024,None)?);applied(self.store.mark_retirable_roots(&complete,None)?)?;
  self.pin_bytes+=charge;self.pins.push(pin);for key in &members{self.dependencies.remove(key);}self.pending.clear();self.bytes=0;Ok(())
 }
}
struct FragmentWriter<'a> { writes: &'a mut Writes, current: Vec<u8>, keys: Vec<String>, total: usize }
impl FragmentWriter<'_> {
    fn flush_fragment(&mut self) -> io::Result<()> {
        if self.current.is_empty() { return Ok(()); }
        let key = format!("{:x}", Sha256::digest(&self.current));
        let encoded = lz4_flex::compress_prepend_size(&self.current);
        self.writes.enqueue(key.clone(),encoded)?;
        self.keys.push(key); self.current.clear(); Ok(())
    }
}
impl Write for FragmentWriter<'_> {
    fn write(&mut self, mut bytes: &[u8]) -> io::Result<usize> {
        let count = bytes.len();
        self.total = self.total.checked_add(count).ok_or_else(||io::Error::new(io::ErrorKind::InvalidData,"snapshot size overflow"))?;
        if self.total > MAX_COMPONENT { return Err(io::Error::new(io::ErrorKind::InvalidData,"snapshot component limit")); }
        while !bytes.is_empty() {
            let size = bytes.len().min(CHUNK-self.current.len());
            self.current.extend_from_slice(&bytes[..size]); bytes=&bytes[size..];
            if self.current.len()==CHUNK {self.flush_fragment()?;}
        }
        Ok(count)
    }
    fn flush(&mut self)->io::Result<()> {self.flush_fragment()}
}
fn put<T:Serialize + ?Sized>(writes:&mut Writes,value:&T)->Option<Vec<String>> {
    let mut writer=FragmentWriter {writes,current:Vec::with_capacity(CHUNK),keys:Vec::new(),total:0};
    rmp_serde::encode::write_named(&mut writer,value).ok()?; writer.flush_fragment().ok()?; Some(writer.keys)
}
const MIN_GROUP_ROWS:usize=64;
const MAX_GROUP_ROWS:usize=1024;
/// Structural anchors choose transport boundaries only. Exact serialized row
/// payloads and current physical binding proofs still govern all cache reuse.
fn structural_groups<T>(rows:&[T],mut anchor:impl FnMut(&T)->Option<[u8;32]>)->Option<Vec<&[T]>>{
 if rows.len()>MAX_ITEMS{return None;}
 let mut result=Vec::new();let mut first=0;
 for(ordinal,row)in rows.iter().enumerate(){
  let count=ordinal+1-first;
  if count<MIN_GROUP_ROWS{continue;}
  let identity=anchor(row)?;
  if crate::content_hash::ordered_anchor_boundary(count,MIN_GROUP_ROWS,MAX_GROUP_ROWS,&identity){result.push(&rows[first..ordinal+1]);first=ordinal+1;}
 }
 if first<rows.len(){result.push(&rows[first..]);}
 Some(result)
}
fn put_rows<T:Serialize>(writes:&mut Writes,rows:&[T],anchor:impl FnMut(&T)->Option<[u8;32]>)->Option<Vec<Vec<String>>> {
 structural_groups(rows,anchor)?.into_iter().map(|rows|put(writes,rows)).collect()
}
/// A row-group identity uses already-derived semantic invocation identities
/// plus the current physical static slots and metadata. Stable groups compose
/// their disk fragments directly without serializing their decoded plans again.
fn put_invocations(writes:&mut Writes,rows:&[InvocationPlan])->Option<Vec<Vec<String>>> {
    const GROUPS:&str="declaration-invocation-groups-v5";
    let groups=structural_groups(rows,|row|crate::content_hash::compact(b"snapshot-invocation-anchor-v1",&row.path))?;
    let keys:Vec<_>=groups.iter().map(|rows| {
        let mut hash=Sha256::new();hash.update(env!("DM_EMISSION_FINGERPRINT"));
        for row in *rows {
            hash.update((row.path.len() as u64).to_le_bytes());hash.update(row.path.as_bytes());hash.update(row.frame_digest.as_bytes());
            hash.update(serde_json::to_vec(&row.metadata).ok()?);
            // Current authored projection includes body/source query provenance
            // not necessarily present in the lowering frame digest. Preserve it
            // in this physical result key rather than replaying an old sidecar.
            hash.update(serde_json::to_vec(&row.authored_header).ok()?);
            hash.update(serde_json::to_vec(&row.authored_receipt).ok()?);
            hash.update(row.declaration_identity.as_bytes());hash.update(row.inherited_identity.as_bytes());
            hash.update((row.static_ids.len() as u64).to_le_bytes());
            let ordered:BTreeMap<_,_>=row.static_ids.iter().collect();
            for (name,id) in ordered {hash.update((name.len() as u64).to_le_bytes());hash.update(name.as_bytes());hash.update(id.to_le_bytes());}
        }
        Some(Key::new(GROUPS,format!("{:x}",hash.finalize())))
    }).collect::<Option<Vec<_>>>()?;
    let mut known=BTreeMap::new();
    for batch in keys.chunks(128) {
        if let Ok(read)=writes.store.read_many_bounded(batch,256*1024,8*1024*1024,None) {
            for (key,bytes) in batch.iter().zip(read.values) {
                if let Some(bytes)=bytes {
                    if let Ok(fragments)=serde_json::from_slice::<Vec<String>>(&bytes) {
                        if !fragments.is_empty()&&fragments.len()<=MAX_COMPONENT/CHUNK+1 {known.insert(key.name.clone(),fragments);}
                    }
                }
            }
        }
    }
    let mut result=Vec::with_capacity(groups.len());let mut reused=0;
    for (rows,key) in groups.into_iter().zip(keys) {
        if let Some(fragments)=known.remove(&key.name) {
            let witnesses=writes.store.witness_many(std::slice::from_ref(&key),128*1024,None).ok()?;
            let pin=writes.store.pin_named_root(&witnesses[0],None).ok()?;
            let charge=pin.retained_bytes()+2*std::mem::size_of::<dm_store::RootPin>();if writes.pin_bytes.saturating_add(charge)>8*1024*1024{return None;}
            writes.pin_bytes+=charge;writes.pins.push(pin);writes.group_roots.push(key);result.push(fragments);reused+=1;continue;
        }
        let fragments=put(writes,rows)?;
        writes.dependencies.insert(key.clone(),fragments.iter().map(|name|Key::new(NAMESPACE,name)).collect());
        writes.enqueue_key(key.clone(),serde_json::to_vec(&fragments).ok()?).ok()?;writes.group_roots.push(key);
        result.push(fragments);
    }
    if std::env::var_os("DM_BUILD_TRACE").is_some() {eprintln!("DM_BUILD_TRACE declaration invocation groups: {reused} reused, {} encoded",result.len()-reused);}
    Some(result)
}
struct FragmentReader<'a> { store:&'a Store, namespace:&'static str, records:Option<&'a BTreeMap<String,Vec<u8>>>, keys:&'a [String], next:usize, bytes:Vec<u8>, position:usize, total:usize }
impl Read for FragmentReader<'_> {
    fn read(&mut self, output:&mut [u8])->io::Result<usize> {
        if output.is_empty() {return Ok(0);}
        if self.position==self.bytes.len() {
            let Some(key)=self.keys.get(self.next) else {return Ok(0)};
            let loaded;
            let bytes=if let Some(records)=self.records {
                records.get(key).map(Vec::as_slice)
            } else {
                loaded=self.store.read_many_bounded(&[Key::new(self.namespace,key)],CHUNK+64*1024,CHUNK+64*1024,None)?;
                loaded.values.first().and_then(Option::as_deref)
            }.ok_or_else(||io::Error::new(io::ErrorKind::NotFound,"snapshot fragment missing"))?;
            if bytes.len()<4 {return Err(io::Error::new(io::ErrorKind::InvalidData,"snapshot fragment header"));}
            let size=u32::from_le_bytes(bytes[..4].try_into().unwrap()) as usize;
            if size==0||size>CHUNK {return Err(io::Error::new(io::ErrorKind::InvalidData,"snapshot fragment size"));}
            self.total=self.total.saturating_add(size);
            if self.total>MAX_COMPONENT {return Err(io::Error::new(io::ErrorKind::InvalidData,"snapshot component size"));}
            self.bytes=lz4_flex::decompress_size_prepended(bytes).map_err(|error|io::Error::new(io::ErrorKind::InvalidData,error.to_string()))?;
            if format!("{:x}",Sha256::digest(&self.bytes))!=*key {return Err(io::Error::new(io::ErrorKind::InvalidData,"snapshot fragment identity"));}
            self.position=0;self.next+=1;
        }
        let size=output.len().min(self.bytes.len()-self.position);
        output[..size].copy_from_slice(&self.bytes[self.position..self.position+size]);self.position+=size;Ok(size)
    }
}
fn get<T:serde::de::DeserializeOwned>(store:&Store,namespace:&'static str,keys:&[String])->Option<T> {
    let records=read_fragments(store,namespace,keys);
    get_from(store,namespace,keys,records.as_ref())
}
fn read_fragments(store:&Store,namespace:&'static str,keys:&[String])->Option<BTreeMap<String,Vec<u8>>> {
    let keys:Vec<_>=keys.iter().map(|key|Key::new(namespace,key)).collect();
    let read=store.read_grouped_bounded(&keys,16,CHUNK+64*1024,64*1024*1024,64*1024*1024,None).ok()?;
    keys.into_iter().zip(read.values).map(|(key,bytes)|Some((key.name,bytes?))).collect()
}
fn get_from<T:serde::de::DeserializeOwned>(store:&Store,namespace:&'static str,keys:&[String],records:Option<&BTreeMap<String,Vec<u8>>>)->Option<T> {
    if keys.is_empty()||keys.len()>MAX_COMPONENT/CHUNK+1 {return None;}
    let reader=FragmentReader {store,namespace,records,keys,next:0,bytes:Vec::new(),position:0,total:0};
    rmp_serde::from_read(std::io::BufReader::with_capacity(64*1024,reader)).ok()
}
fn get_rows<T:serde::de::DeserializeOwned>(store:&Store,namespace:&'static str,groups:&[Vec<String>])->Option<Vec<T>> {
    if groups.len()>MAX_ITEMS/MIN_GROUP_ROWS+1 {return None;}
    let mut result=Vec::new();
    for groups in groups.chunks(64) {
        let keys:Vec<_>=groups.iter().flatten().cloned().collect();
        let records=read_fragments(store,namespace,&keys);
        for keys in groups {
        let mut rows:Vec<T>=get_from(store,namespace,keys,records.as_ref())?;
        if rows.len()>1024||result.len().saturating_add(rows.len())>MAX_ITEMS {return None;}
        result.append(&mut rows);
        }
    }
    Some(result)
}
pub(super) fn store(root:&Path,scope:&str,key:&str,value:&mut FrozenSkeleton,bindings:&OwnerBindingQueries)->Option<()> {
    let started=std::time::Instant::now();
    let store=Store::open(root.join("declaration-fragments.redb")).ok()?;
    let binding_descriptor=match bindings.publish_descriptor(){Ok(descriptor)=>descriptor,Err(error)=>{if std::env::var_os("DM_BUILD_TRACE").is_some(){eprintln!("DM_BUILD_TRACE owner binding descriptor fallback: {error}");}None}};
    let mut writes=Writes {store,pending:Vec::new(),bytes:0,written:0,pins:Vec::new(),pin_bytes:0,dependencies:BTreeMap::new(),group_roots:Vec::new()};
    let directory=if let Some(directory)=&value.invocation_directory{Some(Arc::clone(directory))}else{match value.publish_invocations(root,key) {Ok(directory)=>Some(Arc::new(directory)),Err(error)=>{if std::env::var_os("DM_BUILD_TRACE").is_some(){eprintln!("DM_BUILD_TRACE addressed invocation publication fallback: {error}");}None}}};
    let (physical_roster,roster_stage)=if let Some(directory)=&directory{
        match value.publish_physical_roster(&writes.store,directory){Ok((descriptor,stage))=>(Some(descriptor),Some(stage)),Err(error)if error.kind()==io::ErrorKind::Unsupported=>{if std::env::var_os("DM_BUILD_TRACE").is_some(){eprintln!("DM_BUILD_TRACE physical roster legacy fallback: {error}");}(None,None)},Err(error)=>{if std::env::var_os("DM_BUILD_TRACE").is_some(){eprintln!("DM_BUILD_TRACE physical roster publication rejected: {error}");}return None;}}
    }else{(None,None)};
    let mut snapshot=value.image.snapshot().ok()?;
    let (image,string_stage)=match snapshot.export_snapshot_addressed_strings(&writes.store){
        Ok((image,stage))=>(image,Some(stage)),
        Err(error)if error.kind()==io::ErrorKind::Unsupported=>(snapshot.export_snapshot().ok()?,None),
        Err(error)=>{if std::env::var_os("DM_BUILD_TRACE").is_some(){eprintln!("DM_BUILD_TRACE string snapshot publication rejected: {error}");}return None;}
    };
    let string_root=image.string_ownership_key();
    let list_root=image.list_ownership_key();
    let named_procedure_roots=image.named_procedure_ownership_keys();
    let metadata=&value.metadata;
    // One bounded borrowed physical-to-symbolic projection. Dense class IDs
    // stay in the payload; only symbolic owner/name keys choose boundaries.
    if metadata.class_paths.len()>100000{return None;}
    let mut owners=HashMap::<u32,String>::new();
    if metadata.dynamic.iter().any(|row|row.owner.is_some()){metadata.class_paths.visit(&mut |path,id|{owners.entry(id).and_modify(|old|{if path<old.as_str(){*old=path.to_owned();}}).or_insert_with(||path.to_owned());Ok(())}).ok()?;}
    let class_stage=writes.store.begin_producer_stage(None).ok()?;
    let (class_paths,class_root)=metadata.class_paths.capture_owned(&writes.store,&class_stage).ok()?;
    let (initializer_globals,globals_root)=metadata.initializer_globals.capture_owned(&writes.store,&class_stage).ok()?;
    let (proc_paths,proc_root)=metadata.proc_paths.capture_owned(&writes.store,&class_stage).ok()?;
    let (global_proc_ids,procedures_root)=metadata.global_proc_ids.capture_owned(&writes.store,&class_stage).ok()?;
    let mut declaration_roots=Vec::new();
    let shared_declarations=if let Some(identity)=metadata.shared.lazy_declarations.identity(){
        if !metadata.shared.globals.is_empty()||!metadata.shared.global_types.is_empty(){return None;}
        let (globals,types)=metadata.shared.lazy_declarations.maps()?;
        let (globals,global_root)=globals.capture_owned(&writes.store,&class_stage).ok()?;
        let (types,type_root)=types.capture_owned(&writes.store,&class_stage).ok()?;
        declaration_roots.extend([global_root,type_root]);
        let procedures=if let Some(procedures)=metadata.shared.lazy_declarations.procedures(){
            if !metadata.shared.global_procs.is_empty(){return None;}
            let (procedures,root)=procedures.capture_owned(&writes.store,&class_stage).ok()?;
            declaration_roots.push(root);Some(ProcedureIds::from_producer(procedures))
        }else{None};
        Some(SharedDeclarations{identity:identity.to_owned(),globals:Globals::from_producer(globals),types:GlobalTypes::from_producer(types),procedures})
    }else{None};
    let owner_account=Arc::new(dm_output::retained_memory::AllocationAccount::default());
    let _owner_reservation=owner_account.reserve(owners.capacity()*(std::mem::size_of::<(u32,String)>()+16)+owners.values().map(String::capacity).sum::<usize>()+64);

    if let Some(source)=&metadata.shared.lazy_owners.resolver{
        // A skipped resolver must never be serialized as an empty eager model.
        if binding_descriptor.as_deref()!=Some(source.identity()){return None;}
    }
    let mut shared_overlay=binding_descriptor.as_ref().map(|_|owner_binding_queries::snapshot::global_overlay(&metadata.shared));
    let manifest=Manifest {fragment_version:7,input_key:key.to_owned(),
        source_backed_initializers:metadata.source_backed_initializers,
        image:put(&mut writes,&image)?, strings:put(&mut writes,&metadata.strings)?,
        proc_paths:put(&mut writes,&proc_paths)?, class_paths:put(&mut writes,&class_paths)?,
        pending:Vec::new(),pending_roster:if physical_roster.is_some(){None}else{Some(put(&mut writes,&PendingRoster::capture(&metadata.pending)?)?)},physical_roster:physical_roster.clone(), dynamic:put_rows(&mut writes,&metadata.dynamic,|row|crate::content_hash::compact(b"snapshot-dynamic-anchor-v1",&(row.owner.and_then(|id|owners.get(&id).map(String::as_str)),&row.name)))?,
        initializers:put_rows(&mut writes,&metadata.initializers,|row|crate::content_hash::compact(b"snapshot-initializer-anchor-v1",&row.key.path))?,modified_initializers:put_rows(&mut writes,&metadata.modified_initializers,|row|crate::content_hash::compact(b"snapshot-initializer-anchor-v1",&row.key.path))?,
        initializer_globals:put(&mut writes,&initializer_globals)?,global_proc_ids:put(&mut writes,&global_proc_ids)?,
        shared:if let Some(overlay)=&shared_overlay{put(&mut writes,overlay)?}else{put(&mut writes,&metadata.shared)?},owner_bindings:binding_descriptor.clone(),shared_declarations:if let Some(rows)=&shared_declarations{Some(put(&mut writes,rows)?)}else{None},invocations:if directory.is_some(){Vec::new()}else{put_invocations(&mut writes,&metadata.invocations)?},invocation_directory:directory.as_ref().map(|directory|directory.identity().to_owned()),
    };
    let mut bytes=dm_store::BoundedBytes::new(2*1024*1024);serde_json::to_writer(&mut bytes,&manifest).ok()?;let bytes=bytes.into_inner();
    let binding_identity:[u8;32]=Sha256::digest(&bytes).into();
    writes.flush().ok()?;
    // New manifests, their fragments and query descriptor roots live in one
    // transactional Store. Hierarchical edges bound fanout without cross-file
    // ownership assumptions. Legacy skeleton.redb remains read-only fallback.
    let packed=dm_store::PackedRecords::new(writes.store.clone(),CURRENT_MANIFESTS).ok()?;
    let mut children:Vec<Key>=[&manifest.image,&manifest.strings,&manifest.proc_paths,&manifest.class_paths,&manifest.initializer_globals,&manifest.global_proc_ids,&manifest.shared].into_iter().flatten().map(|name|Key::new(NAMESPACE,name)).collect();
    if let Some(root)=string_root{children.push(root);}
    if let Some(root)=list_root{children.push(root);}
    children.extend(named_procedure_roots);
    children.push(class_root);children.push(globals_root);children.push(proc_root);children.push(procedures_root);children.extend(declaration_roots);
    if let Some(keys)=&manifest.shared_declarations{children.extend(keys.iter().map(|name|Key::new(NAMESPACE,name)));}
    if metadata.source_backed_initializers{
        children.extend(metadata.initializers.iter().chain(&metadata.modified_initializers)
            .map(|recipe|Key::new(recipe.source.namespace(),&recipe.source.digest)));
    }
    if let Some(keys)=&manifest.pending_roster{children.extend(keys.iter().map(|name|Key::new(NAMESPACE,name)));}
    if let Some(descriptor)=&physical_roster{children.push(descriptor.locator());}
    for groups in [&manifest.pending,&manifest.dynamic,&manifest.initializers,&manifest.modified_initializers,&manifest.invocations]{children.extend(groups.iter().flatten().map(|name|Key::new(NAMESPACE,name)));}
    if let Some(identity)=&binding_descriptor{children.push(owner_binding_queries::snapshot::locator(writes.store.clone(),identity).ok()?);}
    if let Some(directory)=&directory{children.push(directory.ownership_key(root).ok()?);}
    children.extend(writes.group_roots.iter().cloned());
    children.sort();children.dedup();if children.len()>512*512{return None;}let mut roots=Vec::new();
    let final_stage=writes.store.begin_producer_stage(None).ok()?;
    for chunk in children.chunks(512){
        let local=writes.store.begin_producer_stage(None).ok()?;
        let witnesses=writes.store.witness_many(chunk,128*1024,None).ok()?;
        applied(local.retain_named(&witnesses,None).ok()?).ok()?;
        let payload=serde_json::to_vec(chunk).ok()?;
        let name=format!("owned:{:x}",Sha256::digest(&payload));
        let edges=BTreeMap::from([(packed.locator_key(&name),chunk.to_vec())]);
        if packed.write_many_owned(&[(name.clone(),payload)],&edges,&local,None).ok()?!=dm_store::Commit::Applied{return None;}
        let locator=packed.locator_key(&name);let witness=writes.store.witness_many(std::slice::from_ref(&locator),128*1024,None).ok()?;
        applied(final_stage.retain_named(&witness,None).ok()?).ok()?;
        applied(writes.store.mark_retirable_roots(&witness,None).ok()?).ok()?;
        roots.push(locator);
    }
    if roots.len()>512{return None;}
    let name=format!("manifest:{:x}",Sha256::digest(&bytes));let edges=BTreeMap::from([(packed.locator_key(&name),roots)]);
    if packed.write_many_owned(&[(name.clone(),bytes)],&edges,&final_stage,None).ok()?!=dm_store::Commit::Applied{return None;}
    let manifest_witness=writes.store.witness_many(&[packed.locator_key(&name)],128*1024,None).ok()?;
    let mut publisher=dm_store::ScopedRootPublisher::new(writes.store.clone(),SCOPES,scope).ok()?;
    value.manifest_pin=Some(publisher.publish(&manifest_witness[0],None).ok()?);
    // Exact immutable manifest pin now owns the complete staged fragment DAG.
    applied(writes.store.mark_retirable_roots(&manifest_witness,None).ok()?).ok()?;
    // Optional lookup selectors may be collected; the stable project scope and
    // live immutable reader pins independently own the accepted generation.
    if let Err(error)=publish_selector(&writes.store,key,&manifest_witness[0]){if std::env::var_os("DM_BUILD_TRACE").is_some(){eprintln!("DM_BUILD_TRACE snapshot optional selector rejected: {error}");}}
    if let Some(stage)=string_stage{stage.mark_complete_packed_members(None).ok()?;drop(stage);}
    class_stage.mark_complete_packed_members(None).ok()?;
    if let Some(stage)=roster_stage{stage.mark_complete_packed_members(None).ok()?;drop(stage);}
    // The complete pinned manifest now owns every raw initializer body. On a
    // failed snapshot store, these temporary source leases stay with the eager
    // frozen value instead, so its later source demand remains protected.
    // Construct fallible adapters before changing the live frozen value. Its
    // charge is refreshed once after all addressed handoffs, so eager procedure
    // metadata is not inventoried repeatedly just before being released.
    let declaration_adapter=if let Some(declarations)=shared_declarations{
        let mut adapter=dm_codegen_byond::LazyDeclarationBindings::new(declarations.identity,declarations.globals.producer().clone(),declarations.types.producer().clone());
        if let Some(procedures)=declarations.procedures{adapter=adapter.with_procedures(procedures.producer().clone()).ok()?;}
        Some(adapter)
    }else{None};
    value.source_pins.clear();
    value.metadata.class_paths=class_paths;value.metadata.initializer_globals=initializer_globals;value.metadata.proc_paths=proc_paths;value.metadata.global_proc_ids=global_proc_ids;
    if let Some(adapter)=declaration_adapter{
        Arc::make_mut(&mut value.metadata.shared).lazy_declarations=adapter.clone();
        if let Some(overlay)=&mut shared_overlay{overlay.lazy_declarations=adapter;}
    }
    // Current-generation consumers use the same durable guards as cold-start
    // consumers. Publication failure leaves the original eager model intact.
    if let (Some(mut overlay),Some(identity))=(shared_overlay.take(),binding_descriptor.as_ref()){
        if let Ok(resolver)=owner_binding_queries::snapshot::open(writes.store.clone(),identity){overlay.lazy_owners=dm_codegen_byond::LazyOwnerBindings::new(resolver);value.metadata.shared=Arc::new(overlay);}
    }
    let _=value.binding_artifact_identity.set(binding_identity);
    if let Some(directory)=directory {value.invocation_directory=Some(directory);value.metadata.invocations=Vec::new();value.metadata.invocation_groups=Vec::new();}
    value.refresh_resident_charge();
    if std::env::var_os("DM_BUILD_TRACE").is_some() {eprintln!("DM_BUILD_TRACE declaration snapshot persisted {} bytes in {:.3}s",writes.written,started.elapsed().as_secs_f64());}
    Some(())
}
#[derive(Serialize,Deserialize)]
struct InputSelector{version:u8,input_key:String,root:dm_store::ReadWitness}
fn selector_key(input:&str)->Key{Key::new(SELECTORS,format!("{:x}",Sha256::digest(input.as_bytes())))}
fn publish_selector(store:&Store,input:&str,root:&dm_store::ReadWitness)->io::Result<()>{
    if input.len()>1024{return Err(io::Error::new(io::ErrorKind::InvalidInput,"snapshot input selector extent"));}
    let mut payload=dm_store::BoundedBytes::new(64*1024);serde_json::to_writer(&mut payload,&InputSelector{version:1,input_key:input.to_owned(),root:root.clone()}).map_err(io::Error::other)?;
    let payload=payload.into_inner();let key=selector_key(input);let stage=store.begin_producer_stage(None)?;
    applied(stage.retain_named(std::slice::from_ref(root),None)?)?;
    applied(stage.write_named_borrowed(&[(&key,payload.as_slice())],&BTreeMap::from([(key.clone(),vec![root.key.clone()])]),None)?)?;
    let witnesses=store.witness_many(std::slice::from_ref(&key),128*1024,None)?;
    let digest=format!("{:x}",Sha256::digest(&payload));
    if witnesses[0].value_digest.as_deref()!=Some(digest.as_str()){return Err(io::Error::new(io::ErrorKind::WouldBlock,"snapshot input selector changed before eligibility"));}
    applied(store.mark_retirable_roots(&witnesses,None)?)?;Ok(())
}
fn manifest_bytes(store:&Store,pin:&dm_store::RootPin,family:&str)->Option<Vec<u8>>{
    let packed=dm_store::PackedRecords::new(store.clone(),family).ok()?;let name=&pin.root().name;
    if !name.starts_with("manifest:")||name.len()!=73||packed.locator_key(name)!=*pin.root(){return None;}
    let bytes=packed.read_many(&[name.clone()],2*1024*1024,2*1024*1024,None).ok()?.pop()??;
    (name==&format!("manifest:{:x}",Sha256::digest(&bytes))).then_some(bytes)
}
/// Renew stable ownership on an in-memory hit without encoding its payload.
pub(super) fn activate(root:&Path,scope:&str,input:&str,value:&FrozenSkeleton)->Option<()>{
    let pin=value.manifest_pin.as_ref()?;let store=Store::open(root.join("declaration-fragments.redb")).ok()?;
    let packed=dm_store::PackedRecords::new(store.clone(),CURRENT_MANIFESTS).ok()?;
    if packed.locator_key(&pin.root().name)!=*pin.root(){return None;}
    let witness=store.witness_many(std::slice::from_ref(pin.root()),128*1024,None).ok()?.pop()?;
    let mut publisher=dm_store::ScopedRootPublisher::new(store.clone(),SCOPES,scope).ok()?;
    let _accepted=publisher.publish(&witness,None).ok()?;
    let _=publish_selector(&store,input,&witness);Some(())
}
pub(super) fn load(root:&Path,scope:Option<&str>,key:&str,code_store:Arc<dm_output::wire_image::CodeObjectStore>)->Option<FrozenSkeleton> {
    let started=std::time::Instant::now();let current=Store::open(root.join("declaration-fragments.redb")).ok()?;
    let mut manifest_pin=None;let mut selected=None;
    if let Some(scope)=scope{
        let publisher=dm_store::ScopedRootPublisher::new(current.clone(),SCOPES,scope).ok()?;
        if let Some(pin)=publisher.pin_current(None).ok()?{
            let bytes=manifest_bytes(&current,&pin,CURRENT_MANIFESTS)?;let manifest:Manifest=serde_json::from_slice(&bytes).ok()?;
            if manifest.fragment_version!=7{return None;}
            if manifest.input_key==key{manifest_pin=Some(pin);selected=Some(bytes);}
        }
    }
    if selected.is_none(){
        let selector=selector_key(key);let rows=current.read_many_bounded(std::slice::from_ref(&selector),64*1024,64*1024,None).ok()?;
        if let Some(bytes)=rows.values[0].as_ref(){
            let selector_pin=current.pin_named_root(&rows.witnesses[0],None).ok()?;
            let descriptor:InputSelector=serde_json::from_slice(bytes).ok()?;
            if descriptor.version!=1||descriptor.input_key!=key{return None;}
            let pin=current.pin_named_root(&descriptor.root,None).ok()?;let bytes=manifest_bytes(&current,&pin,CURRENT_MANIFESTS)?;
            let manifest:Manifest=serde_json::from_slice(&bytes).ok()?;if manifest.fragment_version!=7||manifest.input_key!=key{return None;}
            manifest_pin=Some(pin);selected=Some(bytes);drop(selector_pin);
        }
    }
    let (store,manifest_bytes)=if let Some(bytes)=selected{(current,bytes)}else{
        // Older per-input scopes remain protected and are read-only fallback.
        let publisher=dm_store::ScopedRootPublisher::new(current.clone(),"declaration-snapshot-scopes-v1",key).ok()?;
        manifest_pin=publisher.pin_current(None).ok()?;
        if let Some(pin)=&manifest_pin{(current.clone(),manifest_bytes(&current,pin,PRIOR_MANIFESTS)?)}else{
            let packed=dm_store::PackedRecords::new(current.clone(),"declaration-snapshot-manifest-v6").ok()?;
            let name=format!("manifest:{key}");manifest_pin=packed.pin(&name,None).ok()?;
            let rows=packed.read_many(&[name],2*1024*1024,2*1024*1024,None).ok()?;
            if let Some(bytes)=rows.into_iter().next().flatten(){if manifest_pin.is_none(){return None;}(current,bytes)}else{
                if manifest_pin.is_some(){return None;}let legacy=Store::open(root.join("skeleton.redb")).ok()?;
                let mut rows=legacy.read_many_bounded(&[Key::new(MANIFESTS,key)],2*1024*1024,2*1024*1024,None).ok()?.values;(legacy,rows.pop()??)
            }
        }
    };
    let manifest_bytes=manifest_bytes.as_slice();
    let binding_identity:[u8;32]=Sha256::digest(manifest_bytes).into();
    let manifest:Manifest=serde_json::from_slice(manifest_bytes).ok()?;
    let namespace=match manifest.fragment_version{0|5=>LEGACY_FRAGMENTS,6=>PRIOR_FRAGMENTS,7=>NAMESPACE,_=>return None};
    let directory=if let Some(identity)=&manifest.invocation_directory{Some(Arc::new(InvocationDirectory::open(root,identity).ok()??))}else{None};
    let image=dm_output::wire_image::WireImageBuilder::restore_snapshot_addressed(get(&store,namespace,&manifest.image)?,code_store,&store).ok()?;
    let mut class_paths:ClassPaths=get(&store,namespace,&manifest.class_paths)?;
    class_paths.bind(&store).ok()?;
    let mut initializer_globals:Globals=get(&store,namespace,&manifest.initializer_globals)?;initializer_globals.bind(&store).ok()?;
    let mut proc_paths:ProcPaths=get(&store,namespace,&manifest.proc_paths)?;
    proc_paths.bind(&store).ok()?;
    let mut global_proc_ids:ProcedureIds=get(&store,namespace,&manifest.global_proc_ids)?;global_proc_ids.bind(&store).ok()?;
    let mut shared:Arc<SharedLowerBindings>=if let Some(identity)=&manifest.owner_bindings{{let mut overlay:SharedLowerBindings=get(&store,namespace,&manifest.shared)?;if overlay.member_global_oracle.is_none(){return None;}overlay.lazy_owners=dm_codegen_byond::LazyOwnerBindings::new(owner_binding_queries::snapshot::open(store.clone(),identity).ok()?);Arc::new(overlay)}}else{get(&store,namespace,&manifest.shared)?};
    if let Some(keys)=&manifest.shared_declarations{
        let mut declarations:SharedDeclarations=get(&store,namespace,keys)?;
        if declarations.identity.len()>16384||!shared.globals.is_empty()||!shared.global_types.is_empty(){return None;}
        declarations.globals.bind(&store).ok()?;declarations.types.bind(&store).ok()?;
        let mut adapter=dm_codegen_byond::LazyDeclarationBindings::new(declarations.identity,declarations.globals.producer().clone(),declarations.types.producer().clone());
        if let Some(procedures)=&mut declarations.procedures{if !shared.global_procs.is_empty(){return None;}procedures.bind(&store).ok()?;adapter=adapter.with_procedures(procedures.producer().clone()).ok()?;}
        Arc::make_mut(&mut shared).lazy_declarations=adapter;
    }
    let metadata=SkeletonMetadata {
        source_backed_initializers:manifest.source_backed_initializers,
        strings:get(&store,namespace,&manifest.strings)?,proc_paths,class_paths,
        pending:if let Some(descriptor)=&manifest.physical_roster{restore_physical_roster(&store,descriptor,directory.as_deref()?).ok()?}else if let Some(keys)=&manifest.pending_roster{get::<PendingRoster>(&store,namespace,keys)?.restore()?}else{
            // Legacy row payloads deserialize to Arc paths; normalize their
            // ownership before retaining this current producer projection.
            let mut rows:Vec<OwnedPendingProc>=get_rows(&store,namespace,&manifest.pending)?;
            let mut paths=BTreeMap::<Arc<str>,Arc<str>>::new();
            for row in &mut rows{row.owner_path=Arc::clone(paths.entry(Arc::clone(&row.owner_path)).or_insert_with(||Arc::clone(&row.owner_path)));}
            rows
        },dynamic:get_rows(&store,namespace,&manifest.dynamic)?,
        initializers:get_rows(&store,namespace,&manifest.initializers)?,modified_initializers:get_rows(&store,namespace,&manifest.modified_initializers)?,
        initializer_globals,global_proc_ids,
        shared,invocations:get_rows(&store,namespace,&manifest.invocations)?,invocation_groups:Vec::new(),
    };
    if std::env::var_os("DM_BUILD_TRACE").is_some() {
        let fragments=manifest.pending_roster.as_ref().map_or(0,Vec::len)+manifest.image.len()+manifest.strings.len()+manifest.proc_paths.len()+manifest.class_paths.len()+manifest.pending.iter().map(Vec::len).sum::<usize>()+manifest.dynamic.iter().map(Vec::len).sum::<usize>()+manifest.initializer_globals.len()+manifest.global_proc_ids.len()+manifest.shared.len()+manifest.invocations.iter().map(Vec::len).sum::<usize>();
        eprintln!("DM_BUILD_TRACE declaration snapshot restored {fragments} binary fragments in {:.3}s",started.elapsed().as_secs_f64());
    }
    let mut frozen=FrozenSkeleton::new(image,metadata);
    frozen.manifest_pin=manifest_pin;
    if let Some(directory)=directory {
        if directory.len()!=frozen.metadata.pending.len(){return None;}
        frozen.invocation_directory=Some(directory);
    }
    let _=frozen.binding_artifact_identity.set(binding_identity);
    Some(frozen)
}
