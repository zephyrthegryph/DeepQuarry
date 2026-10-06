//! Generated initializer queries use the same semantic graph and section materializer.
use super::*;

#[derive(Clone,serde::Serialize,serde::Deserialize)]
pub(super) struct InitializerRecipe {
    #[serde(default)] pub owner:Option<u32>,
    pub key:crate::ProcKey,
    pub descriptor:crate::ProcDescriptor,
    pub source:InitializerSourceHandle,
    #[serde(default)] pub reader:Option<InitializerReader>,
}
/// Exact generated-frame producer result, separate from physical owner IDs.
#[derive(Clone,serde::Serialize,serde::Deserialize)]
pub(super) struct InitializerReader {pub receiver:Option<String>,pub identity:[u8;32],pub attach:bool}
fn reader_identity(source:&InitializerSourceHandle,descriptor:&crate::ProcDescriptor,receiver:Option<&str>,attach:bool)->Option<[u8;32]>{
 if descriptor.body_digest!=source.digest||descriptor.frame_digest!="initializer-invocation-v2"||source.digest.len()!=64||!source.digest.bytes().all(|byte|byte.is_ascii_digit()||(b'a'..=b'f').contains(&byte)){return None;}
 crate::content_hash::compact(b"generated-initializer-reader-v1",&(&source.digest,source.bytes,&descriptor.frame_digest,receiver,attach))
}
#[derive(Clone)]
pub(super) struct InitializerReaders(Arc<[(crate::ProcKey,InitializerReader)]>,Option<[u8;32]>);
impl InitializerReaders {
 pub fn from_recipes(primary:&[InitializerRecipe],modified:&[InitializerRecipe])->Option<Self>{
  let mut rows=Vec::new();let mut charge=0usize;let mut complete=true;
  for recipe in primary.iter().chain(modified){let Some(reader)=&recipe.reader else{complete=false;continue};
   if reader_identity(&recipe.source,&recipe.descriptor,reader.receiver.as_deref(),reader.attach)!=Some(reader.identity){complete=false;continue;}
   let next=recipe.key.path.len()+reader.receiver.as_ref().map_or(0,String::len)+2*std::mem::size_of::<(crate::ProcKey,InitializerReader)>()+64;
   if rows.len()==100000||charge.saturating_add(next)>8*1024*1024{return None;}charge+=next;rows.push((recipe.key.clone(),reader.clone()));
  }
  rows.sort_unstable_by(|a,b|a.0.cmp(&b.0));if rows.windows(2).any(|pair|pair[0].0>=pair[1].0){return None;}let identity=if complete{crate::content_hash::compact(b"generated-initializer-roster-v1",&rows)}else{None};Some(Self(rows.into(),identity))
 }
 pub fn identity(&self)->Option<[u8;32]>{self.1}
 pub fn changed_keys(&self,previous:&Self)->Option<BTreeSet<crate::ProcKey>>{
  if self.identity().is_none()||previous.identity().is_none(){return None;}
  if self.identity()==previous.identity(){return Some(BTreeSet::new());}
  let mut changed=BTreeSet::new();let mut charge=0usize;let(mut left,mut right)=(0usize,0usize);
  let mut add=|key:&crate::ProcKey|->Option<()>{
   if changed.len()>=128000{return None;}charge=charge.checked_add(key.path.len()+128)?;
   if charge>8*1024*1024{return None;}changed.insert(key.clone());Some(())
  };
  while left<previous.0.len()||right<self.0.len(){
   match(previous.0.get(left),self.0.get(right)){
    (Some(old),Some(new))=>match old.0.cmp(&new.0){
     std::cmp::Ordering::Less=>{add(&old.0)?;left+=1;},
     std::cmp::Ordering::Greater=>{add(&new.0)?;right+=1;},
     std::cmp::Ordering::Equal=>{if old.1.identity!=new.1.identity{add(&new.0)?;}left+=1;right+=1;}
    },
    (Some(old),None)=>{add(&old.0)?;left+=1;},
    (None,Some(new))=>{add(&new.0)?;right+=1;},
    (None,None)=>break,
   }
  }Some(changed)
 }
 pub fn keys(&self)->Option<impl Iterator<Item=&crate::ProcKey>>{self.1?;Some(self.0.iter().map(|row|&row.0))}
 pub fn get(&self,key:&crate::ProcKey)->Option<&InitializerReader>{self.0.binary_search_by(|row|row.0.cmp(key)).ok().map(|at|&self.0[at].1)}
 pub fn resident_bytes(&self)->usize{std::mem::size_of::<Self>()+self.0.len()*std::mem::size_of::<(crate::ProcKey,InitializerReader)>()+self.0.iter().map(|(key,row)|key.path.capacity()+row.receiver.as_ref().map_or(0,String::capacity)).sum::<usize>()}
}
/// Portable content identity; decoded text is optional and never needed on a
/// prepared graph hit. The generated text is an immutable declaration output;
/// Fresh source derivation can retain the authored text until publication.
#[derive(Clone,serde::Serialize,serde::Deserialize)]
pub(super) struct InitializerSourceHandle {
    pub digest:String,
    pub bytes:usize,
    #[serde(deserialize_with="source_transport_version")]
    pub transport_version:u8,
    #[serde(skip)]
    resident:Option<Arc<str>>,
}
fn source_transport_version<'de,D:serde::Deserializer<'de>>(deserializer:D)->Result<u8,D::Error>{
 let value=<u8 as serde::Deserialize>::deserialize(deserializer)?;
 if value!=2{return Err(serde::de::Error::custom("unknown initializer source transport version"));}Ok(value)
}
impl InitializerSourceHandle{
 pub(super) fn owned_transport(&self)->bool{self.transport_version==2}
 pub(super) fn namespace(&self)->&'static str{"initializer-source-v2"}
}
#[derive(Default)]
pub(super) struct InitializerSources {store:Option<dm_store::Store>}
impl InitializerSources {
    pub(super) fn open(root:&Path)->Self {Self {store:crate::cache_store::open(root.join("declaration-fragments.redb")).ok()}}
    pub(super) fn available(&self)->bool {self.store.is_some()}
    /// Publish exact source bodies before discarding resident producer payloads.
    /// Failure retains every handle needed by the current generation and is
    /// propagated; it must never turn an unavailable body into an empty input.
    pub(super) fn archive(&self,recipes:&mut [InitializerRecipe])->Result<Vec<dm_store::RootPin>,String> {
        let store=self.store.as_ref().ok_or("initializer source store unavailable")?;
        let mut first=0usize;let mut pins=Vec::new();
        while first<recipes.len(){
            let mut end=first;let mut bytes=0usize;let mut pending=Vec::new();
            let mut seen=HashSet::new();
            while end<recipes.len(){
                let recipe=&recipes[end];
                if let Some(source)=&recipe.source.resident {
                    if source.len()>8*1024*1024{return Err("initializer source exceeds archive bound".into());}
                    let charge=source.len().saturating_add(recipe.source.digest.len()).saturating_add(recipe.source.namespace().len()).saturating_add(128);
                    if !seen.contains(&(recipe.source.namespace(),recipe.source.digest.as_str()))&&(!pending.is_empty())&&
                        (pending.len()==512||bytes.saturating_add(charge)>8*1024*1024){break;}
                    if source.len()!=recipe.source.bytes||crate::source_outline::digest(source.as_bytes())!=recipe.source.digest {
                        return Err("initializer source producer identity mismatch".into());
                    }
                    if seen.insert((recipe.source.namespace(),recipe.source.digest.as_str())){
                        bytes=bytes.saturating_add(charge);
                        pending.push((dm_store::Key::new(recipe.source.namespace(),&recipe.source.digest),source.as_bytes()));
                    }
                }
                end+=1;
            }
            if !pending.is_empty(){
                let stage=store.begin_producer_stage(None).map_err(|error|error.to_string())?;
                let commit=if bytes>8*1024*1024 {
                    // Preserve the existing <=8MiB source contract when only
                    // stage metadata exceeds its stricter transaction window.
                    if pending.len()!=1{return Err("initializer archive window exceeds bounds".into());}
                    if std::env::var_os("DM_BUILD_TRACE").is_some(){eprintln!("DM_BUILD_TRACE initializer archive maximum-size singleton: {} source bytes",pending[0].1.len());}
                    let commit=store.commit(&[],&[dm_store::Change::Put(pending[0].0.clone(),pending[0].1.to_vec())],None).map_err(|error|error.to_string())?;
                    if commit!=dm_store::Commit::Applied{return Err("initializer source publication conflicted".into());}
                    let witnesses=store.witness_many(&[pending[0].0.clone()],128*1024,None).map_err(|error|error.to_string())?;
                    if witnesses[0].value_digest.as_deref()!=Some(crate::source_outline::digest(pending[0].1).as_str()){return Err("initializer source singleton witness mismatch".into());}
                    stage.retain_named(&witnesses,None)
                }else{
                    let borrowed:Vec<_>=pending.iter().map(|(key,value)|(key,*value)).collect();
                    stage.write_named_borrowed(&borrowed,&BTreeMap::new(),None)
                }.map_err(|error|error.to_string())?;
                if commit!=dm_store::Commit::Applied{return Err("initializer source publication conflicted".into());}
                let mut children:Vec<_>=pending.iter().map(|(key,_)|key.clone()).collect();children.sort();
                let mut encoded=dm_store::BoundedBytes::new(128*1024);
                serde_json::to_writer(&mut encoded,&children).map_err(|error|error.to_string())?;
                let encoded=encoded.into_inner();let digest=crate::source_outline::digest(&encoded);
                let root=dm_store::Key::new("initializer-source-windows-v1",&digest);
                let edges=BTreeMap::from([(root.clone(),children)]);
                if stage.write_named_borrowed(&[(&root,encoded.as_slice())],&edges,None).map_err(|error|error.to_string())?!=dm_store::Commit::Applied{return Err("initializer source window publication conflicted".into());}
                let witnesses=store.witness_many(&[root],128*1024,None).map_err(|error|error.to_string())?;
                if witnesses[0].value_digest.as_deref()!=Some(digest.as_str()){return Err("initializer source window witness mismatch".into());}
                let pin=store.pin_named_root(&witnesses[0],None).map_err(|error|error.to_string())?;
                let body_keys:Vec<_>=pending.iter().filter(|(key,_)|key.namespace=="initializer-source-v2").map(|(key,_)|key.clone()).collect();
                // The accepted pin owns the complete archive window. Read
                // witnesses/eligibility in bounded metadata windows rather
                // than fitting all 512 SHA keys into a 128KiB request.
                for group in body_keys.chunks(128){
                    let body_witnesses=store.witness_many(group,128*1024,None).map_err(|error|format!("initializer source body witnesses: {error}"))?;
                    if body_witnesses.len()!=group.len()||body_witnesses.iter().any(|row|row.value_digest.as_deref()!=Some(row.key.name.as_str())){return Err("initializer source body witness mismatch".into());}
                    if store.mark_retirable_roots(&body_witnesses,None).map_err(|error|error.to_string())?!=dm_store::Commit::Applied{return Err("initializer source body eligibility conflicted".into());}
                }
                if store.mark_retirable_roots(&witnesses,None).map_err(|error|error.to_string())?!=dm_store::Commit::Applied{return Err("initializer source window eligibility conflicted".into());}
                pins.push(pin);
                // The exact pin owns new v2 bodies before their eligibility.
                // Legacy v1 rows remain protected; the snapshot owns these body
                // keys before the returned window pins may be released.
            }
            for recipe in &mut recipes[first..end]{recipe.source.resident=None;}
            first=end;
        }
        Ok(pins)
    }
    fn restore_batch(&self,plans:&[InitializerRecipe],start:usize,graph:&mut crate::ProjectProcedureGraph)->Result<HashMap<usize,Arc<str>>,String> {
        let mut restored=HashMap::new();let Some(store)=&self.store else{return Ok(restored);};
        let missing:Vec<_>=plans.iter().enumerate().filter(|(_,plan)|!matches!(graph.probe(&plan.key,&plan.descriptor),crate::ProcedureProbe::Resident(crate::ProcedureArtifact::Prepared(_)))).collect();
        let keys:Vec<_>=missing.iter().map(|(_,plan)|dm_store::Key::new(plan.source.namespace(),&plan.source.digest)).collect();
        if keys.is_empty(){return Ok(restored);}
        // The composition consumer bounds the current source window before
        // requesting bodies. Absence remains distinct from corrupt/unreadable
        // payloads, which must never be replaced by another source derivation.
        let read=store.read_many_bounded(&keys,8*1024*1024,8*1024*1024,None).map_err(|error|format!("initializer source read failed: {error}"))?;
        for ((index,plan),bytes) in missing.into_iter().zip(read.values) {
            if let Some(bytes)=bytes {
                if bytes.len()!=plan.source.bytes||crate::source_outline::digest(&bytes)!=plan.source.digest {
                    return Err(format!("initializer source identity mismatch: {}",plan.source.digest));
                }
                let source=String::from_utf8(bytes).map_err(|error|format!("invalid initializer source UTF-8: {error}"))?;
                restored.insert(start+index,Arc::from(source));
            }
        }
        Ok(restored)
    }
}
fn initializer_source(assignments:&[PendingDynamic],global:bool,dmb:&impl dm_output::assembly::AssemblyImage,strings:&StringIndex)->Result<String,String> {
    let mut assignments=assignments.iter().map(|assignment|Ok((if global&&!assignment.sized_array{!literal_initializer(&assignment.expression,dmb,strings)?}else{false},assignment))).collect::<Result<Vec<_>,String>>()?;
    if global {assignments.sort_by_key(|(rank,_)|*rank);}
    let mut source=String::from("/proc/__initializer()\n");
    for(_,assignment)in assignments {source.push_str(&format!("    {} = {}\n",assignment.name,assignment.expression));}
    Ok(source)
}
pub(super) fn recipes(groups:&[(Option<u32>,Vec<PendingDynamic>)],dmb:&impl dm_output::assembly::AssemblyImage,strings:&StringIndex,attach:bool)->Result<Vec<InitializerRecipe>,String> {
    groups.iter().map(|(owner,assignments)| {
        let source=initializer_source(assignments,owner.is_none(),dmb,strings)?;
        let path=owner.map(|id|dmb.class(id as usize).map_err(|e|e.to_string()).and_then(|row|dmb.string_value(row.path_string_id()).map_err(|e|e.to_string()))).transpose()?.flatten();
        let owner_path=path.as_ref().map(|path|String::from_utf8_lossy(path.as_ref())).unwrap_or_default();
        let digest=crate::source_outline::digest(source.as_bytes());
        let receiver=match owner{None=>Some(None),Some(_)=>path.as_ref().and_then(|path|std::str::from_utf8(path.as_ref()).ok()).map(|path|Some(path.to_owned()))};
        let descriptor=crate::ProcDescriptor{body_digest:digest.clone(),frame_digest:"initializer-invocation-v2".into()};
        let source=InitializerSourceHandle{digest:digest.clone(),bytes:source.len(),transport_version:2,resident:Some(Arc::from(source))};
        let reader=receiver.and_then(|receiver|reader_identity(&source,&descriptor,receiver.as_deref(),attach).map(|identity|InitializerReader{receiver,identity,attach}));
        Ok(InitializerRecipe {key:crate::ProcKey {path:format!("@initializer|{owner_path}|{attach}|{digest}"),occurrence:0},owner:*owner,descriptor,source,reader})
    }).collect()
}
pub(super) fn group_assignments(pending:Vec<PendingDynamic>)->Vec<(Option<u32>,Vec<PendingDynamic>)> {
    let mut groups=Vec::<(Option<u32>,Vec<PendingDynamic>)>::new();let mut indices=HashMap::new();
    for assignment in pending {
        let index=*indices.entry(assignment.owner).or_insert_with(||{let index=groups.len();groups.push((assignment.owner,Vec::new()));index});
        groups[index].1.push(assignment);
    }
    groups
}

#[cfg(test)]
pub(super) fn emit_dynamic_initializers_with_pool(
    dmb: &mut impl dm_output::assembly::AssemblyImage,
    pending: Vec<PendingDynamic>,
    strings: &mut StringIndex,
    classes: &ClassPaths,
    resources: &HashMap<String, u32>,
    globals: &Globals,
    global_procs: &ProcedureIds,
    project_bindings: &Arc<SharedLowerBindings>,
    prepared_member_globals: &PreparedMemberGlobals,
    lowering_cache: &mut crate::lower_cache::ProcLoweringCache,
    attach: bool,
    pool: Option<&mut procedure_pipeline::LoweringPool>,
    session: Option<&mut canonical::CanonicalSession>,
) -> Result<Vec<u32>, String> {
    let groups=group_assignments(pending);
    emit_initializer_groups_with_pool(dmb, groups, strings, classes, resources, globals, global_procs, project_bindings, prepared_member_globals, lowering_cache, attach, pool, session, None, None)
}

pub(super) fn emit_initializer_groups_with_pool(
    dmb: &mut impl dm_output::assembly::AssemblyImage,
    groups: Vec<(Option<u32>,Vec<PendingDynamic>)>,
    strings: &mut StringIndex,
    classes: &ClassPaths,
    resources: &HashMap<String, u32>,
    globals: &Globals,
    global_procs: &ProcedureIds,
    project_bindings: &Arc<SharedLowerBindings>,
    prepared_member_globals: &PreparedMemberGlobals,
    lowering_cache: &mut crate::lower_cache::ProcLoweringCache,
    attach: bool,
    mut pool: Option<&mut procedure_pipeline::LoweringPool>,
    mut session: Option<&mut canonical::CanonicalSession>,
    cached_recipes:Option<&[InitializerRecipe]>,
    mut range_capture:Option<&mut InitializerCapture>,
) -> Result<Vec<u32>, String> {
    let mut generated = Vec::new();
    let phase_started = std::time::Instant::now();
    let mut parse_time = std::time::Duration::ZERO;
    let mut binding_time = std::time::Duration::ZERO;
    let mut lowering_time = std::time::Duration::ZERO;
    let mut linking_time = std::time::Duration::ZERO;
    let mut graph_prefetch_time = std::time::Duration::ZERO;
    let mut source_restore_time = std::time::Duration::ZERO;
    let mut prepared_hits = 0;
    let mut lowered_groups = 0;
    let shared = Arc::clone(project_bindings);
    let derived;
    let plans=if let Some(plans)=cached_recipes {plans} else {
        derived=recipes(&groups,dmb,strings,attach)?;&derived
    };
    if plans.len()!=groups.len() {return Err("initializer recipe inventory mismatch".into());}
    let mut groups = groups.into_iter().enumerate().peekable();
    while groups.peek().is_some() {
        let start=groups.peek().map(|(ordinal,_)|*ordinal).unwrap_or(0);
        let end=(start+procedure_pipeline::LOWERING_WINDOW).min(plans.len());
        if let Some(session) = session.as_deref_mut() {
            let started = std::time::Instant::now();
            // Hydrate only the window being consumed. Loading every generated
            // body first can evict early payloads before their owner is emitted.
            let keys:Vec<_>=plans[start..end].iter().map(|plan|plan.key.clone()).collect();
            let _ = session.graph.prefetch(&keys);
            graph_prefetch_time += started.elapsed();
        }
        let source_restore_started = std::time::Instant::now();
        let mut hydrated_sources=match session.as_deref_mut(){Some(session)=>session.initializer_sources.restore_batch(&plans[start..end],start,&mut session.graph)?,None=>HashMap::new()};
        source_restore_time += source_restore_started.elapsed();
        let mut prepared = Vec::with_capacity(procedure_pipeline::LOWERING_WINDOW);
        let mut serial_results = Vec::with_capacity(procedure_pipeline::LOWERING_WINDOW);
        let mut submitted = 0;
        for _ in 0..procedure_pipeline::LOWERING_WINDOW {
            let Some((ordinal, (owner, assignments))) = groups.next() else {
                break;
            };
            let plan=&plans[ordinal];
            let key=plan.key.clone();
            let descriptor=plan.descriptor.clone();
            let cached_envelope = session.as_deref_mut().and_then(|session| {
                session.active_keys.insert(key.clone());
                match session.graph.probe(&key, &descriptor) {
                    crate::ProcedureProbe::Resident(crate::ProcedureArtifact::Prepared(
                        envelope,
                    )) => Some(envelope),
                    _ => None,
                }
            });
            if let Some(envelope) = &cached_envelope {
                // Materialization only needs relative metadata and relocations.
                // A hit neither constructs an owner frame nor parses the body.
                serial_results.push(procedure_pipeline::LoweringResult {
                    ordinal,
                    bindings: LowerBindings::default(),
                    compiled: Ok(envelope.metadata.clone()),
                    memo: None,
                    lowering_cache_hit: false,
                    body_base: None,
                    source_error: None,
                    phase:procedure_pipeline::LoweringPhase::Initializer,prepared: None,internal_panic: None,
                });
                prepared.push((
                    ordinal,
                    owner,
                    assignments,
                    key,
                    descriptor,
                    cached_envelope,
                ));
                prepared_hits += 1;
                continue;
            }
            lowered_groups += 1;
            let source=if let Some(source)=plan.source.resident.clone().or_else(||hydrated_sources.remove(&ordinal)){source}
                else if assignments.is_empty(){return Err(format!("initializer source unavailable: {}",plan.source.digest));}
                else{Arc::from(initializer_source(&assignments,owner.is_none(),dmb,strings)?)};
            if source.len()!=plan.source.bytes||crate::source_outline::digest(source.as_bytes())!=plan.source.digest {return Err("initializer source identity mismatch".into());}
            let parse_started = std::time::Instant::now();
            let mut ast = parse(&source);
            if !ast.diagnostics.is_empty() {
                return Err(format!("dynamic initializer syntax: {:?}", ast.diagnostics));
            }
            parse_time += parse_started.elapsed();
            let bindings_started = std::time::Instant::now();
            let referenced_globals=referenced_initializer_globals(&source,globals)?;
            let mut bindings = LowerBindings {
                globals: referenced_globals,
                shared: Some(Arc::clone(&shared)),
                prepared_member_globals: prepared_member_globals.clone(),
                ..LowerBindings::default()
            };
            if let Some(class_id)=owner {
                // Same exact owner source used by ordinary procedure frames:
                // nearest type wins, complete fields union, native fallback.
                collect_owner_fields(class_id,dmb,&shared,&mut bindings)?;
            }
            binding_time += bindings_started.elapsed();
            let lowering_started = std::time::Instant::now();
            let body = std::mem::take(&mut ast.items[0].children);
            if let Some(pool) = pool.as_deref_mut() {
                pool.submit_for_phase(
                    procedure_pipeline::LoweringPhase::Initializer,
                    ordinal,
                    body,
                    bindings,
                );
                submitted += 1;
            } else {
                let hits_before = lowering_cache.hits_count();
                let memo = lowering_cache.compile_memo(&body, &bindings).map(Arc::new);
                let lowering_cache_hit = lowering_cache.hits_count() > hits_before;
                let compiled = memo
                    .as_ref()
                    .map(|memo| memo.procedure.clone())
                    .map_err(Clone::clone);
                serial_results.push(procedure_pipeline::LoweringResult {
                    ordinal,
                    bindings,
                    compiled,
                    memo: memo.ok(),
                    lowering_cache_hit,
                    body_base: None,
                    source_error: None,
                    phase:procedure_pipeline::LoweringPhase::Initializer,prepared: None,internal_panic: None,
                });
            }
            lowering_time += lowering_started.elapsed();
            prepared.push((
                ordinal,
                owner,
                assignments,
                key,
                descriptor,
                cached_envelope,
            ));
        }
        let lowering_started = std::time::Instant::now();
        if let Some(pool) = pool.as_deref_mut() {
            serial_results.extend(pool.receive_batch(submitted));
        }
        serial_results.sort_by_key(|result| result.ordinal);
        let results = serial_results;
        lowering_time += lowering_started.elapsed();
        for ((ordinal, owner, assignments, key, descriptor, cached_envelope), result) in
            prepared.into_iter().zip(results)
        {
            assert_eq!(ordinal, result.ordinal, "initializer lowering order");
            let mut simple = result
                .compiled
                .map_err(|errors| format!("dynamic initializer: {errors:?}"))?;
            if let Some(session) = session.as_deref_mut() {
                if cached_envelope.is_some() {
                    session.emission_stats.generated_prepared_reused += 1;
                } else if result.lowering_cache_hit {
                    session.emission_stats.generated_cache_reused += 1;
                } else {
                    session.emission_stats.generated_lowered += 1;
                }
            }
            let linking_started = std::time::Instant::now();
            if cached_envelope.is_none() {
                for item in &mut simple.code.items {
                    if let CodeItem::Instruction(instruction) = item {
                        if owner.is_some() && instruction.opcode == opcode::SET_VAR {
                            if let [Word::Variable(VariableWord::Field(field))] =
                                instruction.operands.as_slice()
                            {
                                instruction.operands =
                                    vec![Word::Variable(VariableWord::SetCache(
                                        Box::new(VariableWord::Src),
                                        Box::new(VariableWord::SetCache(
                                            Box::new(VariableWord::Src),
                                            Box::new(VariableWord::Field(field.clone())),
                                        )),
                                    ))];
                            }
                        }
                    }
                }
                // Initializers finish with End, without a value-return epilogue.
                let code = &mut simple.code.items;
                if code.len() >= 3
                    && matches!(&code[code.len() - 3], CodeItem::Instruction(ins) if ins.opcode == opcode::PUSH_VAL && ins.operands == [Word::Value(ValueWord::Null)])
                    && matches!(&code[code.len() - 2], CodeItem::Instruction(ins) if ins.opcode == opcode::RET)
                    && matches!(&code[code.len() - 1], CodeItem::Instruction(ins) if ins.opcode == opcode::END)
                {
                    code.truncate(code.len() - 3);
                    code.push(CodeItem::Instruction(CodeInstruction {
                        opcode: opcode::END,
                        operands: vec![],
                    }));
                } else if !matches!(
                    code.last(),
                    Some(CodeItem::Instruction(CodeInstruction {
                        opcode: opcode::END,
                        ..
                    }))
                ) {
                    return Err("dynamic initializer contains an unsupported return path".into());
                }
            }
            let envelope = if let Some(envelope) = cached_envelope {
                envelope
            } else {
                // Initializer-specific instructions and End-only epilogue are
                // semantic output, so cache the section after those transforms.
                let envelope = Arc::new(
                    dm_codegen_byond::prepared_cache::PreparedProcedureEnvelope::prepare(&simple)
                        .map_err(|error| {
                        format!("dynamic initializer {owner:?}: prepare code section: {error}")
                    })?,
                );
                if let (Some(session), Some(memo)) = (session.as_deref_mut(), result.memo.as_ref())
                {
                    session.graph.install_prepared(
                        key,
                        descriptor,
                        Arc::clone(&envelope),
                        memo.dependencies.clone().into(),
                        None,
                    );
                }
                envelope
            };
            let mut ledger = Ledger::default();
            bind_builtin_global_vars(dmb, strings, &mut ledger)?;
            for key in &simple.strings {
                ledger
                    .bind(
                        Symbol::new(Table::String, key),
                        strings.intern_bytes(dmb, simple.string_bytes(key))?,
                    )
                    .map_err(|error| error.to_string())?;
            }
            for path in &simple.class_paths {
                let id = class_link_id(dmb, classes, path)?
                    .ok_or_else(|| format!("unresolved initializer type: {path}"))?;
                bind_class_link(&mut ledger, path, id)?;
            }
            for path in &simple.resources {
                let id = *resources
                    .get(path)
                    .ok_or_else(|| format!("unresolved initializer resource: {path}"))?;
                ledger
                    .bind_alias(Symbol::new(Table::Resource, path), id)
                    .map_err(|error| {
                        format!("dynamic initializer {owner:?}, resource {path}: {error}")
                    })?;
            }
            bind_prepared_references(
                &envelope.section,
                &strings,
                &mut ledger,
                globals,
                None,
                global_procs,
            )?;
            if let Some(session) = session.as_deref_mut() {
                envelope.section.attach_projection_cache(Arc::clone(&session.output_projections));
            }
            let words = envelope.section.materialize(&ledger).map_err(|error| {
                format!(
                    "dynamic initializer {owner:?} ({} of {} assignments): {error}",
                    assignments
                        .iter()
                        .take(3)
                        .map(|assignment| assignment.name.as_str())
                        .collect::<Vec<_>>()
                        .join(", "),
                    assignments.len()
                )
            })?;
            if let Some(capture)=range_capture.as_deref_mut() {
                match envelope.section.output_relocations(&[], |_|false) {
                    Ok((relocations,_))=>for relocation in relocations {
                        if let Some(expected)=ledger.id(&relocation.symbol) {
                            capture.bytes=capture.bytes.saturating_add(relocation.symbol.key.len()+128);
                            if capture.bytes>16*1024*1024||capture.code.len()>=262144||dmb.list_count()==0xffff {capture.failed=true;}
                            else {capture.code.push((dmb.list_count(),relocation.offset,relocation.packed_tag,expected,relocation.symbol));}
                        } else {capture.failed=true;}
                    },
                    Err(_)=>capture.failed=true,
                }
                for key in &simple.strings {if let Some(id)=strings.0.get(simple.string_bytes(key))? {capture.string(id,dmb)?;}}
            }
            let code_id = dmb.append_list(words.into()).map_err(|error|error.to_string())?;
            let local_ids = simple
                .local_names
                .iter()
                .map(|name| append_null_variable(dmb, strings, name))
                .collect::<Result<Vec<_>,_>>()?;
            if let Some(capture)=range_capture.as_deref_mut() {for name in &simple.local_names {
                if let Some(id)=strings.0.get(name.as_bytes())? {capture.string(id,dmb)?;}
            }}
            let local_id = dmb.append_list(local_ids.into()).map_err(|error|error.to_string())?;
            let empty_args = dmb.append_list(vec![].into()).map_err(|error|error.to_string())?;
            dmb.reserve_proc_sentinel().map_err(|error|error.to_string())?;
            let proc_id = dmb.append_proc(Proc {
                strings: [0xffff; 4],
                source_parameter: 255,
                source_kind: 0,
                // Native initializers wait for yielding callees before creation continues.
                flags: 4,
                extended_flags: None,
                code_locals_args: [code_id, local_id, empty_args],
            }).map_err(|error|error.to_string())?;
            generated.push(proc_id);
            linking_time += linking_started.elapsed();
            if !attach {
                continue;
            }
            if let Some(class_id) = owner {
                if dmb.class(class_id as usize).map_err(|error|error.to_string())?.initializer_proc_id() != 0xffff {
                    return Err(format!(
                        "class {class_id} already has an initializer procedure"
                    ));
                }
                dmb.class_mut(class_id as usize).map_err(|error|error.to_string())?.lists_and_procs[2] = proc_id;
            } else {
                if dmb.world().global_initializer_proc_id() != 0xffff {
                    return Err("world already has a global initializer procedure".into());
                }
                dmb.world_mut().ids[4] = proc_id;
            }
        }
    }
    if std::env::var_os("DM_BUILD_TRACE").is_some() {
        eprintln!("DM_BUILD_TRACE dynamic initializer phases: {} groups ({} prepared hits, {} lowered), graph prefetch {:.3}s, source restore {:.3}s, parse {:.3}s, bindings {:.3}s, lowering/cache {:.3}s, linking/emission {:.3}s, total {:.3}s", generated.len(), prepared_hits, lowered_groups, graph_prefetch_time.as_secs_f64(), source_restore_time.as_secs_f64(), parse_time.as_secs_f64(), binding_time.as_secs_f64(), lowering_time.as_secs_f64(), linking_time.as_secs_f64(), phase_started.elapsed().as_secs_f64());
    }
    Ok(generated)
}

/// The ordinary prepared section is the sole source of opcode relocation sites.
/// No decoding or integer guessing is used by this initializer adapter.
#[derive(Default)]
pub(super) struct InitializerCapture {
    strings:Vec<range_recipe::StringRead>,
    code:Vec<(usize,u32,Option<u8>,u32,Symbol)>,
    bytes:usize,failed:bool,
}
impl InitializerCapture {
    fn string(&mut self,id:u32,image:&impl AssemblyImage)->Result<(),String> {
        if self.failed||crate::native_reserved_string_id(id){return Ok(());}
        // Addressed rows cannot lend an evictable string through the native
        // borrowed-table adapter. Keep its owned source lease through capture.
        let Some(bytes)=image.string_value(id).map_err(|error|error.to_string())? else {self.failed=true;return Ok(());};
        self.bytes=self.bytes.saturating_add(bytes.len()+96);
        if self.bytes>16*1024*1024||self.strings.len()>=65536 {self.failed=true;return Ok(());}
        self.strings.push(range_recipe::StringRead{old:id,bytes:Arc::from(bytes.as_ref())});
        Ok(())
    }
}
#[derive(serde::Serialize,serde::Deserialize)]
struct InitializerPortableRange {
    version:u32,proof:String,physical_proof:String,
    recipe:dm_output::range_relocation::RangeRelocationRecipe,
    #[serde(deserialize_with="initializer_strings")]
    strings:Vec<range_recipe::StringRead>,
    #[serde(deserialize_with="initializer_generated")]
    generated:Vec<dm_output::object_directory::OwnedReference>,
}
fn initializer_bounded<'de,D,T>(deserializer:D)->Result<Vec<T>,D::Error>
where D:serde::Deserializer<'de>,T:serde::Deserialize<'de> {
    struct Visitor<T>(std::marker::PhantomData<T>);
    impl<'de,T:serde::Deserialize<'de>> serde::de::Visitor<'de> for Visitor<T> {
        type Value=Vec<T>;
        fn expecting(&self,f:&mut std::fmt::Formatter)->std::fmt::Result {write!(f,"at most 65536 initializer witnesses")}
        fn visit_seq<A:serde::de::SeqAccess<'de>>(self,mut seq:A)->Result<Self::Value,A::Error> {
            if seq.size_hint().is_some_and(|n|n>65536){return Err(serde::de::Error::custom("initializer witness count exceeds bound"));}
            let mut out=Vec::with_capacity(seq.size_hint().unwrap_or(0).min(65536));
            while out.len()<65536 {match seq.next_element()? {Some(value)=>out.push(value),None=>return Ok(out)}}
            if seq.next_element::<serde::de::IgnoredAny>()?.is_some(){return Err(serde::de::Error::custom("initializer witness count exceeds bound"));}
            Ok(out)
        }
    }
    deserializer.deserialize_seq(Visitor::<T>(std::marker::PhantomData))
}
fn initializer_strings<'de,D:serde::Deserializer<'de>>(d:D)->Result<Vec<range_recipe::StringRead>,D::Error>{initializer_bounded(d)}
fn initializer_generated<'de,D:serde::Deserializer<'de>>(d:D)->Result<Vec<dm_output::object_directory::OwnedReference>,D::Error>{initializer_bounded(d)}
fn initializer_external(symbol:&Symbol,image:&dm_output::wire_image::WireImageBuilder,
    classes:&ClassPaths,resources:&HashMap<String,u32>,globals:&Globals,
    global_procs:&ProcedureIds,strings:&StringIndex)->Result<Option<u32>,String> {
    Ok(match symbol.table {
        Table::Class=>class_link_id(image,classes,&symbol.key)?,
        Table::Resource=>resources.get(&symbol.key).copied(),
        Table::Variable if symbol.key==dm_codegen_byond::BUILTIN_GLOBAL_VARS_SYMBOL=>strings.5,
        Table::Variable=>globals.get(&symbol.key)?,
        Table::Proc=>global_procs.get(&symbol.key)?,
        Table::Instance=>strings.4.get(&symbol.key).copied(),
        _=>None,
    })
}

#[derive(serde::Serialize,serde::Deserialize)]
struct InitializerPhysicalRange {
    version:u32, proof:String, physical:dm_output::wire_image::PhysicalRange, generated:Vec<u32>,
}


struct PendingInitializerPortable {proof:String,sites:Vec<dm_output::range_relocation::RangeSite>,strings:Vec<range_recipe::StringRead>,generated:Vec<dm_output::object_directory::OwnedReference>}
struct PendingInitializerRange {token:dm_output::wire_image::RangeCaptureToken,proof:String,generated:Vec<u32>,portable:Result<PendingInitializerPortable,String>}
pub(super) struct InitializerRangeCohort {rows:Vec<PendingInitializerRange>,bytes:usize,metadata:usize,_lease:dm_work::retained_memory::AllocationReservation}
pub(super) fn begin_initializer_range_publication(session:&mut canonical::CanonicalSession){session.pending_initializer_ranges=None;}
pub(super) fn flush_initializer_range_publication(session:&mut canonical::CanonicalSession)->Result<(),String>{
 let Some(cohort)=session.pending_initializer_ranges.take()else{return Ok(());};
 let account=Arc::new(dm_work::retained_memory::AllocationAccount::default());
 let Some(_scratch)=account.try_reserve(9*1024*1024,9*1024*1024)else{if std::env::var_os("DM_BUILD_TRACE").is_some(){eprintln!("DM_BUILD_TRACE initializer range cohort sealing pressure");}return Ok(());};
 let count=cohort.rows.len();let started=std::time::Instant::now();
 let mut rows=Vec::with_capacity(cohort.rows.len());let mut tokens=Vec::with_capacity(cohort.rows.len());
 for pending in cohort.rows{tokens.push(pending.token);rows.push((pending.proof,pending.generated,pending.portable));}
 let physical=match dm_output::wire_image::RangeCaptureToken::finish_batch(tokens){Ok(rows)=>rows,Err(error)=>{if dm_store::source_error::is_required_source_error(&error){return Err(error.to_string());}if std::env::var_os("DM_BUILD_TRACE").is_some(){eprintln!("DM_BUILD_TRACE initializer range cohort unavailable: {error}");}return Ok(());}};
 for ((proof,generated,portable),physical)in rows.into_iter().zip(physical){
  let pending=PendingInitializerPublication{proof,generated,portable};
                    let proof=pending.proof;let portable=pending.portable.and_then(|portable|{
 let recipe=dm_output::range_relocation::RangeRelocationRecipe::new(&physical,portable.sites).map_err(|error|error.to_string())?;
 Ok(InitializerPortableRange{version:1,proof:portable.proof,physical_proof:proof.clone(),recipe,strings:portable.strings,generated:portable.generated})
});let barrier=physical.publication_barrier();
 let mut row=InitializerPhysicalRange {version:1,proof:proof.clone(),physical,generated:pending.generated};
                    let publication=session.procedure_fragments.begin_range_publication();
                    match publication {
                        Ok(Some((store,stage)))=>{
                            let dependencies=match row.physical.adopt_payloads(&store,&stage){
                                Ok(keys)=>Some(keys),
                                Err(error) if dm_store::source_error::is_required_source_error(&error)=>return Err(error.to_string()),
                                Err(error)=>{if std::env::var_os("DM_BUILD_TRACE").is_some(){eprintln!("DM_BUILD_TRACE initializer payload publication unavailable: {error}");}None}
                            };
                            if let Some(dependencies)=dependencies {
                                match session.procedure_fragments.retain_owned_range(proof,&row,dependencies,&stage){
                                    Ok(physical_key)=>match portable {
                                        Ok(portable)=>{if let Err(error)=session.procedure_fragments.retain_owned_range(portable.proof.clone(),&portable,vec![physical_key],&stage){if std::env::var_os("DM_BUILD_TRACE").is_some(){eprintln!("DM_BUILD_TRACE initializer portable publication unavailable: {error}");}}},
                                        Err(error)=>if std::env::var_os("DM_BUILD_TRACE").is_some(){eprintln!("DM_BUILD_TRACE initializer portable capture unavailable: {error}");}
                                    },
                                    Err(error)=>if std::env::var_os("DM_BUILD_TRACE").is_some(){eprintln!("DM_BUILD_TRACE initializer owned publication unavailable: {error}");}
                                }
                            }
                        },
                        Ok(None)=>{},
                        Err(error)=>if std::env::var_os("DM_BUILD_TRACE").is_some(){eprintln!("DM_BUILD_TRACE initializer publication unavailable: {error}");}
                    }
                    drop(barrier);
 }
 if std::env::var_os("DM_BUILD_TRACE").is_some(){eprintln!("DM_BUILD_TRACE initializer range publication cohort: ranges={count} seconds={:.3}",started.elapsed().as_secs_f64());}
 Ok(())
}
struct PendingInitializerPublication {proof:String,generated:Vec<u32>,portable:Result<PendingInitializerPortable,String>}
fn queue_initializer_range(session:&mut canonical::CanonicalSession,pending:PendingInitializerRange)->Result<(),String>{
 let bytes=pending.token.resident_bytes();
 let metadata=pending.proof.capacity()+pending.generated.capacity()*4+512+pending.portable.as_ref().map_or_else(|error|error.capacity(),|row|row.proof.capacity()+row.sites.capacity()*std::mem::size_of::<dm_output::range_relocation::RangeSite>()+row.sites.iter().map(|site|match &site.operand{dm_output::range_relocation::RangeOperand::String{key}|dm_output::range_relocation::RangeOperand::External{key,..}|dm_output::range_relocation::RangeOperand::Debug{key}=>key.capacity(),_=>0}).sum::<usize>()+row.strings.capacity()*std::mem::size_of::<range_recipe::StringRead>()+row.strings.iter().map(|read|read.bytes.len()).sum::<usize>()+row.generated.capacity()*std::mem::size_of::<dm_output::object_directory::OwnedReference>());
 if session.pending_initializer_ranges.as_ref().is_some_and(|row|row.rows.len()>=32||row.bytes.saturating_add(bytes)>8*1024*1024||row.metadata.saturating_add(metadata)>1024*1024){flush_initializer_range_publication(session)?;}
 if bytes>8*1024*1024||metadata>1024*1024{if std::env::var_os("DM_BUILD_TRACE").is_some(){eprintln!("DM_BUILD_TRACE initializer range cohort oversized: payload={bytes} metadata={metadata}");}return Ok(());}
 if session.pending_initializer_ranges.is_none(){let account=Arc::new(dm_work::retained_memory::AllocationAccount::default());let Some(lease)=account.try_reserve(9*1024*1024,9*1024*1024)else{if std::env::var_os("DM_BUILD_TRACE").is_some(){eprintln!("DM_BUILD_TRACE initializer range cohort workspace pressure");}return Ok(());};session.pending_initializer_ranges=Some(InitializerRangeCohort{rows:Vec::with_capacity(32),bytes:0,metadata:0,_lease:lease});}
 let cohort=session.pending_initializer_ranges.as_mut().expect("admitted initializer cohort");cohort.bytes+=bytes;cohort.metadata+=metadata;cohort.rows.push(pending);Ok(())
}

/// Generated procedures share the ordinary physical range composer. Attachments
/// are applied after composing the executable range, so the immutable result
/// contains only allocations; current class/world targets stay explicit inputs.
/// Stable owner anchors keep an insertion from shifting every subsequent range.
/// Chunks use the same semantic graph proof and typed projector as procedure
/// ranges; this is an allocation boundary, not a separate incremental cache.
pub(super) fn emit_initializer_composition(
    dmb:&mut dm_output::wire_image::WireImageBuilder,
    groups:Vec<(Option<u32>,Vec<PendingDynamic>)>,strings:&mut StringIndex,
    classes:&ClassPaths,resources:&HashMap<String,u32>,globals:&Globals,
    global_procs:&ProcedureIds,project_bindings:&Arc<SharedLowerBindings>,
    prepared_member_globals:&PreparedMemberGlobals,lowering_cache:&mut crate::lower_cache::ProcLoweringCache,
    attach:bool,mut pool:Option<&mut procedure_pipeline::LoweringPool>,
    mut session:Option<&mut canonical::CanonicalSession>,recipes:&[InitializerRecipe],context:Option<&str>,
    mut admit:Option<&mut dyn FnMut(&mut crate::project_graph::ProjectProcedureGraph,&[crate::ProcKey])->Result<(),String>>,
)->Result<Vec<u32>,String> {
    use dm_output::assembly::AssemblyImage;
    if groups.len()!=recipes.len(){return Err("initializer recipe inventory mismatch".into());}
    // Validate the full attachment inventory before the first chunk mutates the
    // image, including duplicate owners that happen to lie in different chunks.
    if attach {
        let mut targets=std::collections::BTreeSet::new();
        for (owner,_) in &groups {
            if !targets.insert(*owner){return Err(format!("duplicate initializer target {owner:?}"));}
            let current=match owner {Some(id)=>dmb.class(*id as usize).map_err(|error|error.to_string())?.initializer_proc_id(),
                None=>dmb.world().global_initializer_proc_id()};
            if current!=0xffff{return Err(format!("initializer target {owner:?} already has a procedure"));}
        }
    }
    // Complete producer proofs cover current values and absence without
    // hydrating unchanged disk pages or copying either name inventory. Shard
    // fingerprints cache exact base/overlay content; representation changes
    // conservatively miss reuse and cannot license a different assignment.
    let assignments=crate::content_hash::compact(b"initializer-binding-assignments-v2",&(
        globals.producer().producer_identity().map_err(|error|error.to_string())?,
        global_procs.producer().producer_identity().map_err(|error|error.to_string())?,
    ));
    const MAX_GROUPS:usize=32;
    const SOURCE_WINDOW:usize=1024*1024;
    let mut groups=groups.into_iter().enumerate().peekable();
    let mut generated=Vec::with_capacity(recipes.len());let mut chunks=0usize;
    while let Some((start,_))=groups.peek() {
        let start=*start;let mut window=Vec::with_capacity(MAX_GROUPS);let mut bytes=0usize;
        while let Some((ordinal,_))=groups.peek() {
            let ordinal=*ordinal;let recipe=&recipes[ordinal];
            if !window.is_empty()&&(window.len()>=MAX_GROUPS||bytes.saturating_add(recipe.source.bytes)>SOURCE_WINDOW){break;}
            // The final key component is the body digest. Excluding it makes
            // anchor positions independent of edits to an existing initializer.
            let owner=recipe.key.path.rsplit_once('|').map(|(owner,_)|owner).unwrap_or(&recipe.key.path);
            let mut anchor=0xcbf29ce484222325u64;
            for byte in owner.bytes(){anchor=(anchor^u64::from(byte)).wrapping_mul(0x100000001b3);}
            let (_,group)=groups.next().unwrap();bytes=bytes.saturating_add(recipe.source.bytes);window.push(group);
            if anchor&7==0 {break;}
        }
        let end=start+window.len();
        // Admit the exact consumed source-order chunk before either its
        // aggregate candidate or any leaf query can observe restored facts.
        // The resolver is a borrowed current producer lease owned by the caller;
        // no initializer stage copies a second semantic namespace.
        if let (Some(session),Some(admit))=(session.as_deref_mut(),admit.as_deref_mut()) {
            let keys:Vec<_>=recipes[start..end].iter().map(|recipe|recipe.key.clone()).collect();
            admit(&mut session.graph,&keys)?;
        }
        generated.extend(emit_initializer_chunk(dmb,window,strings,classes,resources,globals,global_procs,
            project_bindings,prepared_member_globals,lowering_cache,attach,pool.as_deref_mut(),session.as_deref_mut(),
            &recipes[start..end],context,assignments.as_ref())?);
        chunks+=1;
    }
    if let Some(session)=session.as_deref_mut(){session.procedure_fragments.flush();}
    if std::env::var_os("DM_BUILD_TRACE").is_some(){eprintln!("DM_BUILD_TRACE initializer chunk inventory: attach={attach} chunks={chunks} procedures={} max_groups={MAX_GROUPS} source_window={SOURCE_WINDOW}",generated.len());}
    Ok(generated)
}

fn emit_initializer_chunk(
    dmb:&mut dm_output::wire_image::WireImageBuilder,
    groups:Vec<(Option<u32>,Vec<PendingDynamic>)>,strings:&mut StringIndex,
    classes:&ClassPaths,resources:&HashMap<String,u32>,globals:&Globals,
    global_procs:&ProcedureIds,project_bindings:&Arc<SharedLowerBindings>,
    prepared_member_globals:&PreparedMemberGlobals,lowering_cache:&mut crate::lower_cache::ProcLoweringCache,
    attach:bool,pool:Option<&mut procedure_pipeline::LoweringPool>,
    mut session:Option<&mut canonical::CanonicalSession>,recipes:&[InitializerRecipe],context:Option<&str>,assignments:Option<&[u8;32]>,
)->Result<Vec<u32>,String> {
    use dm_output::assembly::AssemblyImage;
    let started=std::time::Instant::now();
    if groups.len()!=recipes.len(){return Err("initializer recipe inventory mismatch".into());}
    let owners:Vec<_>=groups.iter().map(|(owner,_)|*owner).collect();
    let mut targets=std::collections::BTreeSet::new();
    if attach {for owner in &owners {
        if !targets.insert(*owner){return Err(format!("duplicate initializer target {owner:?}"));}
        let current=match owner {Some(id)=>dmb.class(*id as usize).map_err(|e|e.to_string())?.initializer_proc_id(),
            None=>dmb.world().global_initializer_proc_id()};
        if current!=0xffff{return Err(format!("initializer target {owner:?} already has a procedure"));}
    }}
    let cursor=dmb.range_cursor();
    let proof=context.zip(strings.range_identity()).zip(assignments).and_then(|((context,prefix),assignments)|
        crate::content_hash::compact(b"dm-initializer-physical-range-v2",&(
            context,cursor,prefix,attach,&groups,recipes,assignments,
        )).map(crate::content_hash::text));
    let portable_proof=session.as_deref_mut().and_then(|session| {
        let keys:Vec<_>=recipes.iter().map(|recipe|recipe.key.clone()).collect();
        let descriptors:Vec<_>=recipes.iter().map(|recipe|recipe.descriptor.clone()).collect();
        session.graph.validated_range_identity(&keys,&descriptors).and_then(|identity|
            crate::content_hash::compact(b"initializer-portable-range-v1",&(identity,attach,&keys)).map(crate::content_hash::text))
    });
    let mut portable_capture=InitializerCapture::default();
    let mut source_binding_error=None;
    let candidate=proof.as_ref().and_then(|proof|{
        let fragments=&mut session.as_deref_mut()?.procedure_fragments;
        let mut row=fragments.read_range::<InitializerPhysicalRange>(proof)?;
        let(store,_)=fragments.composition_store()?;
        // This is a candidate proof check before payload acceptance. A foreign
        // or obsolete transport locator is a cache miss; actual source IO
        // must escape this optional candidate branch before derivation.
        if let Err(error)=row.physical.bind_payload_source(&store){if dm_store::source_error::is_required_source_error(&error){source_binding_error.get_or_insert_with(||error.to_string());return None;}if std::env::var_os("DM_BUILD_TRACE").is_some(){eprintln!("DM_BUILD_TRACE initializer source binding miss: {error}");}return None;}
        Some(row)
    });
    if let Some(error)=source_binding_error.take(){return Err(error);}
    let candidate=candidate.filter(|row|row.version==1&&Some(&row.proof)==proof.as_ref()
        &&row.physical.start()==cursor&&row.generated.len()==owners.len()
        &&row.generated.windows(2).all(|p|p[0]<p[1])
        &&row.generated.iter().all(|id|(*id as usize)>=cursor.procs&&(*id as usize)<row.physical.end().procs));
    let membership=candidate.as_ref().map(|row|strings.range_strings_match(&row.physical)).transpose()?.unwrap_or(false);
    let candidate=candidate.filter(|_|membership);
    let exact_hit=candidate.is_some();
    let candidate=candidate.or_else(|| {
        let key=portable_proof.as_ref()?;let session=session.as_deref_mut()?;
        let portable=session.procedure_fragments.read_range::<InitializerPortableRange>(key)?;
        if portable.version!=1||portable.proof!=*key||portable.generated.len()!=owners.len()
            ||portable.strings.len()>65536||portable.generated.len()>65536 {return None;}
        let mut source=session.procedure_fragments.read_range::<InitializerPhysicalRange>(&portable.physical_proof)?;
        let(store,_)=session.procedure_fragments.composition_store()?;
        if let Err(error)=source.physical.bind_payload_source(&store){if dm_store::source_error::is_required_source_error(&error){source_binding_error.get_or_insert_with(||error.to_string());return None;}if std::env::var_os("DM_BUILD_TRACE").is_some(){eprintln!("DM_BUILD_TRACE initializer portable source binding miss: {error}");}return None;}
        if source.version!=1||source.proof!=portable.physical_proof{return None;}
        let projected=(||->Result<InitializerPhysicalRange,String>{
            use dm_output::range_relocation::RangeOperand;
            let mut plan=range_recipe::plan_strings(&portable.strings,strings,cursor.strings)?;
            let additions=std::mem::take(&mut plan.additions);
            let mut external=HashMap::new();
            for site in &portable.recipe.sites {if let RangeOperand::External{key,..}=&site.operand {
                if !external.contains_key(key) {
                    let symbol=serde_json::from_str::<Symbol>(key).map_err(|error|error.to_string())?;
                    let id=initializer_external(&symbol,dmb,classes,resources,globals,global_procs,strings)?
                        .ok_or("initializer external assignment missing")?;
                    external.insert(key.clone(),id);
                }
            }}
            let projected=portable.recipe.project(&source.physical,dmb,additions,|operand|match operand {
                RangeOperand::String{key}=>key.parse::<u32>().ok().and_then(|id|plan.assignments.get(&id).copied())
                    .ok_or_else(||std::io::Error::other("initializer string assignment missing")),
                RangeOperand::External{key,..}=>external.get(key).copied()
                    .ok_or_else(||std::io::Error::other("initializer external assignment missing")),
                _=>Err(std::io::Error::other("unsupported initializer operand")),
            }).map_err(|error|{if dm_store::source_error::is_required_source_error(&error){source_binding_error.get_or_insert_with(||error.to_string());}error.to_string()})?;
            strings.validate_range_strings(projected.range())?;
            let base=dm_output::object_directory::AllocationCounts {
                strings:cursor.strings.try_into().map_err(|_|"initializer string overflow")?,
                variables:cursor.variables.try_into().map_err(|_|"initializer variable overflow")?,
                lists:cursor.lists.try_into().map_err(|_|"initializer list overflow")?,
                procedures:cursor.procs.try_into().map_err(|_|"initializer procedure overflow")?,
                references:cursor.references.try_into().map_err(|_|"initializer reference overflow")?,
                instances:cursor.instances.try_into().map_err(|_|"initializer instance overflow")?,
            };
            let generated=portable.generated.iter().map(|reference|reference.resolve(&base)
                .ok_or("initializer generated ID overflow")).collect::<Result<Vec<_>,_>>()?;
            if !generated.windows(2).all(|pair|pair[0]<pair[1])||generated.iter().any(|id|
                (*id as usize)<cursor.procs||(*id as usize)>=projected.range().end().procs) {return Err("initializer projected shape mismatch".into());}
            Ok(InitializerPhysicalRange{version:1,proof:proof.clone().unwrap_or_default(),physical:projected.into_range(),generated})
        })();
        match projected {Ok(row)=>Some(row),Err(error)=>{if std::env::var_os("DM_BUILD_TRACE").is_some(){eprintln!("DM_BUILD_TRACE initializer portable miss: {error}");}None}}
    });
    if let Some(error)=source_binding_error.take(){return Err(error);}
    let candidate=match candidate {Some(row)=>match dmb.append_range(&row.physical) {
        Ok(())=>Some(row),
        Err(error) if dm_store::source_error::is_required_source_error(&error)=>return Err(error.to_string()),
        Err(error) if dmb.range_cursor()==cursor=>{
            // Source preflight may reject an optional stale/corrupt range.
            // Derive only while the logical allocation is still untouched.
            if std::env::var_os("DM_BUILD_TRACE").is_some(){eprintln!("DM_BUILD_TRACE initializer range rejected: {error}");}
            None
        },
        Err(error)=>return Err(format!("initializer range composition: {error}")),
    },None=>None};
    let reused=candidate.is_some();
    let generated=if let Some(row)=candidate {
        strings.replay_range_strings(&row.physical)?;
        if let Some(session)=session.as_deref_mut(){session.emission_stats.generated_prepared_reused+=row.generated.len();
            session.active_keys.extend(recipes.iter().map(|recipe|recipe.key.clone()));}
        row.generated
    } else {
        let generated=emit_initializer_groups_with_pool(dmb,groups,strings,classes,resources,globals,
            global_procs,project_bindings,prepared_member_globals,lowering_cache,false,pool,
            session.as_deref_mut(),Some(recipes),Some(&mut portable_capture))?;
        if let (Some(proof),Some(session))=(proof.clone(),session.as_deref_mut()) {
            if strings.range_identity().is_some(){match dmb.capture_range(cursor) {
                Ok(token)=>{let physical=token.captured_range();
                    let portable=(||->Result<PendingInitializerPortable,String>{
                        use dm_output::range_relocation::{RangeOperand,RangeSite,RangeTarget,ListSiteEncoding};
                        if portable_capture.failed{return Err("initializer witness capture exceeds bounds".into());}
                        let keys:Vec<_>=recipes.iter().map(|recipe|recipe.key.clone()).collect();
                        let descriptors:Vec<_>=recipes.iter().map(|recipe|recipe.descriptor.clone()).collect();
                        let identity=session.graph.validated_range_identity(&keys,&descriptors).ok_or("initializer semantic range unavailable")?;
                        let portable_proof=crate::content_hash::compact(b"initializer-portable-range-v1",&(identity,attach,&keys))
                            .map(crate::content_hash::text).ok_or("initializer semantic proof unavailable")?;
                        let mut sites=token.schema_sites(dmb,|_,_|Err(std::io::Error::other("initializer schema has unsupported external reference")))
                            .map_err(|error|error.to_string())?;
                        for (list,offset,tag,expected,symbol) in &portable_capture.code {
                            let ordinal=list.checked_sub(cursor.lists).and_then(|n|u32::try_from(n).ok()).ok_or("initializer code ordinal overflow")?;
                            let operand=if symbol.table==Table::String {RangeOperand::String{key:expected.to_string()}}
                                else {RangeOperand::External{table:match symbol.table {
                                    Table::Class=>dm_output::range_relocation::TableKind::Class,
                                    Table::Variable=>dm_output::range_relocation::TableKind::Variable,
                                    Table::Proc=>dm_output::range_relocation::TableKind::Procedure,
                                    Table::Resource=>dm_output::range_relocation::TableKind::Resource,
                                    Table::Instance=>dm_output::range_relocation::TableKind::Instance,
                                    _=>return Err("unsupported initializer symbolic table".into()),
                                },key:serde_json::to_string(symbol).map_err(|error|error.to_string())?}};
                            sites.push(RangeSite{target:RangeTarget::List{ordinal,offset:*offset,
                                encoding:tag.map_or(ListSiteEncoding::Direct,|tag|ListSiteEncoding::Tagged{tag})},expected:*expected,operand});
                        }
                        let dictionary:HashSet<_>=portable_capture.strings.iter().map(|read|read.old).collect();
                        for site in &sites {if let RangeOperand::String{key}=&site.operand {
                            let old=key.parse::<u32>().map_err(|_|"malformed initializer string site")?;
                            if !dictionary.contains(&old){return Err("initializer string witness missing".into());}
                        }}
                        let generated=generated.iter().map(|id|range_recipe::owned(dm_output::object_directory::OwnedTable::Procedure,
                            *id,cursor.procs,physical.end().procs).ok_or("initializer generated procedure outside range"))
                            .collect::<Result<Vec<_>,_>>()?;
                        Ok(PendingInitializerPortable{proof:portable_proof,sites,strings:std::mem::take(&mut portable_capture.strings),generated})
                    })();
                    queue_initializer_range(session,PendingInitializerRange{token,proof,generated:generated.clone(),portable})?;
                    },
                Err(error) if dm_store::source_error::is_required_source_error(&error)=>return Err(error.to_string()),
                Err(error)=>if std::env::var_os("DM_BUILD_TRACE").is_some(){eprintln!("DM_BUILD_TRACE initializer range capture unavailable: {error}");},
            }}
        }
        generated
    };
    if attach {for (owner,id) in owners.into_iter().zip(&generated) {
        match owner {Some(owner)=>dmb.class_mut(owner as usize).map_err(|e|e.to_string())?.lists_and_procs[2]=*id,
            None=>dmb.world_mut().ids[4]=*id};
    }}
    if std::env::var_os("DM_BUILD_TRACE").is_some(){eprintln!("DM_BUILD_TRACE initializer physical composition: attach={attach} reused={reused} exact_hit={exact_hit} projected_hit={} procedures={} seconds={:.3}",reused&&!exact_hit,generated.len(),started.elapsed().as_secs_f64());}
    Ok(generated)
}

#[cfg(test)]
mod tests {
    use super::*;

    const BUILTINS: &[u8] = include_bytes!("../../../fixtures/native_template.bin");

    fn fixture(padding: bool) -> (Dmb, StringIndex, HashMap<String, u32>, HashMap<String, u32>) {
        let mut dmb = Dmb::from_bytes(BUILTINS).unwrap();
        let mut strings = StringIndex::new(&dmb).unwrap();
        let classes = strings.3.clone();
        if padding {
            append_null_variable(&mut dmb, &mut strings, "padding").unwrap();
        }
        let target = append_null_variable(&mut dmb, &mut strings, "target").unwrap();
        (
            dmb,
            strings,
            classes,
            HashMap::from([("target".into(), target)]),
        )
    }

    fn emit(
        padding: bool,
        owner: bool,
        expression: &str,
        shared: Arc<SharedLowerBindings>,
        session: Option<&mut canonical::CanonicalSession>,
    ) -> Dmb {
        let (mut dmb, mut strings, classes, globals) = fixture(padding);
        let owner_id = owner.then(|| *classes.get("/datum").unwrap());
        let index = PreparedMemberGlobals::new(Arc::clone(&shared));
        emit_dynamic_initializers_with_pool(
            &mut dmb,
            vec![PendingDynamic {
                owner: owner_id,
                name: if owner { "tag" } else { "target" }.into(),
                expression: expression.into(),
                sized_array: false,
            }],
            &mut strings,
            &classes,
            &HashMap::new(),
            &globals,
            &HashMap::new(),
            &shared,
            &index,
            &mut crate::lower_cache::ProcLoweringCache::disabled(),
            true,
            None,
            session,
        )
        .unwrap();
        dmb
    }

    fn shared() -> Arc<SharedLowerBindings> {
        Arc::new(SharedLowerBindings {
            globals: BTreeSet::from(["target".into()]),
            ..SharedLowerBindings::default()
        })
    }

    #[test]
    fn prepared_initializer_rebinds_current_output_ids_without_lowering() {
        let shared = shared();
        let mut session = canonical::CanonicalSession::default();
        emit(
            false,
            false,
            "list(1)",
            Arc::clone(&shared),
            Some(&mut session),
        );
        let installs = session.graph.stats().installs;
        let cached = emit(
            true,
            false,
            "list(1)",
            Arc::clone(&shared),
            Some(&mut session),
        );
        let fresh = emit(true, false, "list(1)", shared, None);
        assert_eq!(cached.to_bytes().unwrap(), fresh.to_bytes().unwrap());
        assert_eq!(session.graph.stats().installs, installs);
        assert_eq!(session.graph.stats().resident_hits, 1);
        assert!(session
            .active_keys
            .iter()
            .all(|key| key.path.starts_with("@initializer||true|")));
    }

    #[test]
    fn prepared_initializer_preserves_owner_store_and_end_epilogue() {
        let shared = shared();
        let mut session = canonical::CanonicalSession::default();
        let first = emit(
            false,
            true,
            "list(1)",
            Arc::clone(&shared),
            Some(&mut session),
        );
        let cached = emit(
            false,
            true,
            "list(1)",
            Arc::clone(&shared),
            Some(&mut session),
        );
        let fresh = emit(false, true, "list(1)", shared, None);
        assert_eq!(first.to_bytes().unwrap(), cached.to_bytes().unwrap());
        assert_eq!(cached.to_bytes().unwrap(), fresh.to_bytes().unwrap());
        let class = cached
            .classes
            .iter()
            .find(|class| cached.string(class.path_string_id()) == Some(b"/datum"))
            .unwrap();
        let words = cached
            .proc_code_words(class.initializer_proc_id() as usize)
            .unwrap();
        let code = byond_dmb::bytecode::decode(words).unwrap();
        assert_eq!(code.last().unwrap().opcode, opcode::END);
        assert!(!code
            .iter()
            .any(|instruction| instruction.opcode == opcode::RET));
        let store = code
            .iter()
            .find(|instruction| instruction.opcode == opcode::SET_VAR)
            .unwrap();
        // Builtin and authored fields can have different cache depths. Both
        // must address the owning src rather than a global or temporary slot.
        use byond_dmb::operands::Variable;
        let (mut variable, used) = Variable::decode(&store.operands).unwrap();
        assert_eq!(used, store.operands.len());
        let mut owner_layers = 0;
        loop {
            match variable {
                Variable::SetCache(owner, field) => {
                    assert_eq!(*owner, Variable::Src);
                    owner_layers += 1;
                    variable = *field;
                }
                Variable::Field(name) => {
                    assert_eq!(cached.string(name), Some(b"tag".as_slice()));
                    break;
                }
                other => panic!("initializer wrote a non-owner field: {other:?}"),
            }
        }
        assert!(owner_layers > 0);
        assert_eq!(session.graph.stats().resident_hits, 1);
    }

    #[test]
    fn prepared_initializer_source_change_is_a_distinct_graph_root() {
        let shared = shared();
        let mut session = canonical::CanonicalSession::default();
        let before = emit(
            false,
            false,
            "list(1)",
            Arc::clone(&shared),
            Some(&mut session),
        );
        let after = emit(
            false,
            false,
            "list(2)",
            Arc::clone(&shared),
            Some(&mut session),
        );
        let fresh = emit(false, false, "list(2)", shared, None);
        assert_ne!(before.to_bytes().unwrap(), after.to_bytes().unwrap());
        assert_eq!(after.to_bytes().unwrap(), fresh.to_bytes().unwrap());
        assert_eq!(session.graph.stats().installs, 2);
        assert_eq!(session.graph.stats().resident_hits, 0);
        assert_eq!(session.active_keys.len(), 2);
    }

    #[test]
    fn prepared_initializer_cold_restore_replays_facts_and_current_ids() {
        let root = std::env::temp_dir().join(format!(
            "dm-initializer-graph-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        std::fs::create_dir_all(&root).unwrap();
        let shared = shared();
        {
            let mut session = canonical::CanonicalSession::default();
            session.graph = crate::ProjectProcedureGraph::open(&root, "initializer-probe");
            emit(
                false,
                false,
                "list(target)",
                Arc::clone(&shared),
                Some(&mut session),
            );
            session.graph.flush().unwrap();
        }
        let mut restored = canonical::CanonicalSession::default();
        restored.graph = crate::ProjectProcedureGraph::open(&root, "initializer-probe");
        let frame = LowerBindings {
            globals: BTreeSet::from(["target".into()]),
            shared: Some(Arc::clone(&shared)),
            ..LowerBindings::default()
        };
        restored
            .graph
            .refresh_facts("current-frozen-declarations", |_, fact| {
                frame.binding_fact(fact)
            });
        let cached = emit(
            true,
            false,
            "list(target)",
            Arc::clone(&shared),
            Some(&mut restored),
        );
        let fresh = emit(true, false, "list(target)", shared, None);
        assert_eq!(cached.to_bytes().unwrap(), fresh.to_bytes().unwrap());
        assert_eq!(restored.graph.stats().disk_hits, 1);
        assert_eq!(restored.graph.stats().misses, 0);
        assert!(restored.graph.stats().fact_refreshes > 0);
        drop(restored);
        std::fs::remove_dir_all(root).unwrap();
    }
}
