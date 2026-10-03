//! Immutable declaration field-type results. Authored fragment roots select
//! ordered owner outputs; unchanged outputs remain addressed on disk.
use super::*;
use dm_store::{PackedRecords,QueryResults,QueryResultDescriptor,QueryResultRecord};
#[derive(Clone,Serialize,Deserialize)]
struct Value {root:[u8;32],types:CompactMap<String,String>}
#[derive(Clone,Serialize,Deserialize)]
enum Payload {Stored(QueryResultDescriptor),Owned(CompactMap<String,String>)}
#[derive(Clone,Serialize,Deserialize)]
struct Handle {input:String,root:[u8;32],payload:Payload,charge:usize}
#[derive(Clone,Default,Serialize,Deserialize)]
pub(crate) struct OwnerFieldTypes {
 entries:im::OrdMap<String,Arc<Handle>>,
 charge:usize,
 #[serde(skip)] reader:Option<Arc<QueryResults>>,
}
fn namespace(kind:&str)->String{format!("owner-field-types-{kind}-v1-{}",env!("DM_EMISSION_FINGERPRINT"))}
fn empty_root()->[u8;32]{static ROOT:std::sync::OnceLock<[u8;32]>=std::sync::OnceLock::new();*ROOT.get_or_init(||{let mut hash=Sha256::new();hash.update(b"owner-binding-field-types-v1");hash.update([0x90]);hash.finalize().into()})}
pub(crate) fn type_root(types:&CompactMap<String,String>)->Result<[u8;32],String>{
 let ordered:Vec<_>=types.iter().collect();crate::content_hash::compact(b"owner-binding-field-types-v1",&ordered).ok_or_else(||"field-type result identity failed".into())
}
impl OwnerFieldTypes {
 pub fn bind(&mut self,store:Option<&Store>)->Result<(),String>{self.reader=store.map(|s|QueryResults::new(s.clone(),namespace("results")).map(Arc::new).map_err(|e|e.to_string())).transpose()?;Ok(())}
 pub fn root(&self,owner:&str)->[u8;32]{self.entries.get(owner).map_or_else(empty_root,|h|h.root)}
 pub fn values(&self,owner:&str)->Result<Option<CompactMap<String,String>>,String>{
  let Some(handle)=self.entries.get(owner)else{return Ok(None)};
  match &handle.payload {
   Payload::Owned(values)=>Ok(Some(values.clone())),
   Payload::Stored(descriptor)=>{
    if descriptor.key()!=handle.input{return Err("field-type descriptor input mismatch".into());}
    let reader=self.reader.as_ref().ok_or("field-type addressed reader unavailable")?;
    let mut rows=reader.read_many(&[descriptor.clone()],1024*1024,1024*1024,None).map_err(|e|e.to_string())?;
    let bytes=rows.pop().flatten().ok_or("addressed field-type output missing")?;
    let value:Value=rmp_serde::from_slice(&bytes).map_err(|e|e.to_string())?;
    if value.root!=handle.root{return Err("field-type output root mismatch".into());}
    Ok(Some(value.types))
   }
  }
 }
 // Demand only payloads needed to derive missing Root outputs. The caller
 // owns this bounded window until those Roots have consumed it.
 pub fn demand(&self,owners:&[&str])->Result<(BTreeMap<String,CompactMap<String,String>>,usize),String>{
  if owners.len()>64{return Err("field-type demand owner bound".into());}
  let mut result=BTreeMap::new();let mut descriptors=Vec::new();let mut targets=Vec::new();let mut charge=0usize;
  for owner in owners{
   let Some(handle)=self.entries.get(*owner)else{continue};
   match &handle.payload{
    Payload::Owned(values)=>{charge+=handle.charge+owner.len()+128;result.insert((*owner).to_owned(),values.clone());},
    Payload::Stored(descriptor)=>{if descriptor.key()!=handle.input{return Err("field-type demand input mismatch".into());}descriptors.push(descriptor.clone());targets.push((*owner,handle));}
   }
  }
  if !descriptors.is_empty(){
   let reader=self.reader.as_ref().ok_or("field-type demand reader unavailable")?;
   let rows=reader.read_many(&descriptors,1024*1024,8*1024*1024,None).map_err(|e|e.to_string())?;
   if rows.len()!=targets.len(){return Err("field-type demand extent".into());}
   for((owner,handle),bytes)in targets.into_iter().zip(rows){
    let bytes=bytes.ok_or("addressed field-type demand missing")?;
    if charge.saturating_add(bytes.len().saturating_mul(4))>32*1024*1024{return Err("field-type demand decode bound".into());}
    let value:Value=rmp_serde::from_slice(&bytes).map_err(|e|e.to_string())?;
    if value.root!=handle.root{return Err("field-type demand result root mismatch".into());}
    charge+=owner.len()+128+value.types.storage_bytes()+value.types.iter().map(|(a,b)|a.capacity()+b.capacity()+64).sum::<usize>();
    if charge>32*1024*1024{return Err("field-type demand resident bound".into());}
    result.insert(owner.to_owned(),value.types);
   }
  }
  Ok((result,charge))
 }
 fn insert(&mut self,owner:String,row:Arc<Handle>){if let Some(old)=self.entries.remove(&owner){self.charge=self.charge.saturating_sub(owner.len()+128+old.charge);}self.charge+=owner.len()+128+row.charge;self.entries.insert(owner,row);}
 pub fn bytes(&self)->usize{self.charge}
 pub fn legacy(values:HashMap<String,HashMap<String,String>>)->Result<Self,String>{
  let mut result=Self::default();for(owner,values)in values{let types:CompactMap<_,_>=values.into_iter().collect();if types.is_empty(){continue;}
   let root=type_root(&types)?;let charge=types.storage_bytes()+types.iter().map(|(a,b)|a.capacity()+b.capacity()+64).sum::<usize>();
   result.insert(owner,Arc::new(Handle{input:String::new(),root,payload:Payload::Owned(types),charge}));}Ok(result)
 }
}
struct Fragment {root:[u8;32],types:CompactMap<String,String>}
pub(crate) struct Builder {previous:OwnerFieldTypes,store:Option<Store>,fragments:BTreeMap<String,Vec<Fragment>>,bytes:usize}
impl Builder {
 pub fn new(previous:OwnerFieldTypes,store:Option<Store>)->Self{Self{previous,store,fragments:BTreeMap::new(),bytes:0}}
 pub fn append(&mut self,owner:&str,plan:&crate::bootstrap::default_plans::OwnerDeclarationPlan)->Result<(),String>{
  // Empty fragments are true no-ops for the original last-declaration-wins map.
  if plan.field_types.is_empty(){return Ok(());}
  let root=if plan.field_types_root==[0;32]{type_root(&plan.field_types)?}else{plan.field_types_root};
  let charge=if plan.field_types_bytes==0{plan.field_types.storage_bytes()+plan.field_types.iter().map(|(a,b)|a.len()+b.len()+64).sum::<usize>()}else{plan.field_types_bytes};
  self.bytes+=owner.len()+128+charge;
  if self.bytes>64*1024*1024{return Err("field-type fragment working frontier bound".into());}
  self.fragments.entry(owner.to_owned()).or_default().push(Fragment{root,types:plan.field_types.clone()});Ok(())
 }
 pub fn finish(self)->Result<OwnerFieldTypes,String>{
  let started=std::time::Instant::now();let mut output=OwnerFieldTypes::default();output.bind(self.store.as_ref())?;
  let selectors=self.store.clone().map(|s|PackedRecords::new(s,namespace("selectors")).map_err(|e|e.to_string())).transpose()?;
  let results=self.store.clone().map(|s|QueryResults::new(s,namespace("results")).map_err(|e|e.to_string())).transpose()?;
  let leaves=self.store.clone().map(|s|QueryResults::new(s,namespace("fragments")).map_err(|e|e.to_string())).transpose()?;
  let mut reused=0usize;let mut restored=0usize;let mut derived=0usize;
  let mut requested=Vec::new();
  for(owner,fragments)in self.fragments {
   let roots:Vec<_>=fragments.iter().map(|f|f.root).collect();
   let input=crate::content_hash::compact(b"owner-field-type-input-v1",&(owner.as_str(),roots)).map(crate::content_hash::text).ok_or("field-type input identity failed")?;
   if let Some(handle)=self.previous.entries.get(&owner).filter(|h|h.input==input){output.insert(owner,Arc::clone(handle));reused+=1;}
   else{requested.push((owner,input,fragments));}
  }
  // Only changed current fragment-root lists consult durable owner selectors.
  for window in requested.chunks(128){
   let names:Vec<_>=window.iter().map(|(_,input,_)|input.clone()).collect();
   let known=if let Some(selectors)=&selectors{selectors.read_many(&names,1024*1024,8*1024*1024,None).map_err(|e|e.to_string())?}else{vec![None;window.len()]};
   if known.len()!=window.len(){return Err("field-type selector batch extent".into());}

   let mut missing=Vec::new();
   for ((owner,input,fragments),known)in window.iter().zip(known){
    if let Some(bytes)=known{
     let handle:Handle=rmp_serde::from_slice(&bytes).map_err(|e|e.to_string())?;
     if handle.input!=*input{return Err("field-type selector current input mismatch".into());}
     match &handle.payload{Payload::Stored(d)if d.key()==input=>{},_=>return Err("field-type selector is not an addressed output".into())}
     output.insert(owner.clone(),Arc::new(handle));restored+=1;
    }else{missing.push((owner,input,fragments));}
   }
   let mut leaf_keys=BTreeMap::new();
   if let Some(leaves)=&leaves{
    let mut distinct=BTreeMap::new();
    for(_,_,fragments)in &missing{for fragment in fragments.iter(){distinct.entry(snapshot::key_string(&fragment.root)).or_insert(fragment);}}
    let mut rows=Vec::new();let mut roots=Vec::new();let mut bytes=0usize;
    for(root,fragment)in distinct{
     let payload=rmp_serde::to_vec_named(&Value{root:fragment.root,types:fragment.types.clone()}).map_err(|e|e.to_string())?;
     if !rows.is_empty()&&(bytes+payload.len()>4*1024*1024||rows.len()>=256){
      let descriptors=leaves.publish(&rows,None).map_err(|e|e.to_string())?;
      if descriptors.len()!=roots.len(){return Err("field-type fragment publication extent".into());}
      for(root,descriptor)in roots.drain(..).zip(descriptors){leaf_keys.insert(root,descriptor.locator().clone());}rows.clear();bytes=0;
     }
     bytes+=payload.len();roots.push(root.clone());rows.push(QueryResultRecord{key:format!("fragment:{root}"),payload,dependencies:Vec::new()});
    }
    if !rows.is_empty(){let descriptors=leaves.publish(&rows,None).map_err(|e|e.to_string())?;if descriptors.len()!=roots.len(){return Err("field-type fragment publication extent".into());}for(root,descriptor)in roots.into_iter().zip(descriptors){leaf_keys.insert(root,descriptor.locator().clone());}}
   }
   let mut pending=Vec::new();let mut targets=Vec::new();let mut pending_bytes=0usize;
   let mut writes=Vec::new();let mut edges=BTreeMap::new();
   fn flush(results:&QueryResults,selectors:Option<&PackedRecords>,pending:&mut Vec<QueryResultRecord>,targets:&mut Vec<(String,String,[u8;32])>,output:&mut OwnerFieldTypes,writes:&mut Vec<(String,Vec<u8>)>,edges:&mut BTreeMap<Key,Vec<Key>>)->Result<(),String>{
    if pending.is_empty(){return Ok(());}
    let descriptors=results.publish(pending,None).map_err(|e|e.to_string())?;
    if descriptors.len()!=targets.len(){return Err("field-type owner publication extent".into());}
    for((owner,input,root),descriptor)in targets.drain(..).zip(descriptors){
     let charge=rmp_serde::to_vec_named(&descriptor).map_err(|e|e.to_string())?.len()+256;
     let handle=Handle{input:input.clone(),root,payload:Payload::Stored(descriptor.clone()),charge};
     if let Some(selectors)=selectors{let bytes=rmp_serde::to_vec_named(&handle).map_err(|e|e.to_string())?;edges.insert(selectors.locator_key(&input),vec![descriptor.locator().clone()]);writes.push((input,bytes));}
     output.insert(owner,Arc::new(handle));
    }pending.clear();Ok(())
   }
   for(owner,input,fragments)in missing{
    let mut types=CompactMap::default();let mut dependencies=Vec::new();
    for fragment in fragments{
     types.extend(fragment.types.iter().map(|(a,b)|(a.clone(),b.clone())));
     if results.is_some(){dependencies.push(leaf_keys.get(&snapshot::key_string(&fragment.root)).ok_or("field-type fragment locator missing")?.clone());}
    }
    let root=type_root(&types)?;
    if let Some(results)=&results{
     dependencies.sort();dependencies.dedup();
     while dependencies.len()>512{let mut next=Vec::new();for chunk in dependencies.chunks(512){let payload=rmp_serde::to_vec_named(chunk).map_err(|e|e.to_string())?;let key=crate::content_hash::text(Sha256::digest(&payload).into());let descriptors=results.publish(&[QueryResultRecord{key:format!("dependencies:{key}"),payload,dependencies:chunk.to_vec()}],None).map_err(|e|e.to_string())?;next.push(descriptors[0].locator().clone());}dependencies=next;}
     let payload=rmp_serde::to_vec_named(&Value{root,types}).map_err(|e|e.to_string())?;
     let charge=payload.len()+dependencies.iter().map(|key|key.namespace.len()+key.name.len()+128).sum::<usize>()+input.len()+512;
     if !pending.is_empty()&&(pending_bytes+charge>4*1024*1024||pending.len()>=128){flush(results,selectors.as_ref(),&mut pending,&mut targets,&mut output,&mut writes,&mut edges)?;pending_bytes=0;}
     pending_bytes+=charge;targets.push((owner.clone(),input.clone(),root));pending.push(QueryResultRecord{key:input.clone(),payload,dependencies});
    }else{
     let charge=types.storage_bytes()+types.iter().map(|(a,b)|a.capacity()+b.capacity()+64).sum::<usize>();
     output.insert(owner.clone(),Arc::new(Handle{input:input.clone(),root,payload:Payload::Owned(types),charge}));
    }derived+=1;
   }
   if let Some(results)=&results{flush(results,selectors.as_ref(),&mut pending,&mut targets,&mut output,&mut writes,&mut edges)?;}

   if let Some(selectors)=&selectors{if !writes.is_empty(){match selectors.write_many_with_external_dependencies(&writes,&edges,None).map_err(|e|e.to_string())?{dm_store::Commit::Applied=>{},dm_store::Commit::Conflict=>return Err("field-type selector publication conflict".into())}}}
   if output.bytes()>64*1024*1024{return Err("field-type result directory bound".into());}
  }
  // Addressed selector rows conservatively retain owner results and their exact
  // fragment dependency closure; no retirement of historical selectors is done.
  if std::env::var_os("DM_BUILD_TRACE").is_some(){eprintln!("DM_BUILD_TRACE field-type owner outputs: reused={reused} restored={restored} derived={derived} decoded_unchanged_payloads=0 resident_bytes={} seconds={:.3}",output.bytes(),started.elapsed().as_secs_f64());}
  Ok(output)
 }
}
