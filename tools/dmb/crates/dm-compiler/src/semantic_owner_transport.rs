//! Bounded source artifact publication and runtime ownership transport.
//! Authored schemas, keys and derivation remain in the parent producer.
use super::*;
/// Binding transport can share an exact already-pinned empty reader. Every
/// roster's authored header, slots and query descriptors are still validated
/// by the hashed decoder before its returned source is admitted.
pub(super) fn bind_source_global_fields(fields:&mut GlobalFields,store:&Store,context:Option<&SemanticArtifactContext>,parent:Option<(&dm_store::OwnedPackedReceipt,&dm_store::ProducerStage)>)->Result<(),String>{
    if let Some(context)=context.filter(|context|context.store.same_store(store)).filter(|_|fields.is_empty()){
        let mut empty=context.empty_fields.lock().unwrap_or_else(|error|error.into_inner());
        if let Some(source)=empty.as_ref(){
            if fields.bind_from_empty_source(store,source)?{
                context.empty_field_reuses.fetch_add(1,std::sync::atomic::Ordering::Relaxed);
                return Ok(());
            }
        }
        fields.bind(store)?;
        *empty=Some(fields.clone());
        return Ok(());
    }
    if let Some((receipt,stage))=parent{
        let records=dm_store::PackedRecords::new(store.clone(),format!("{}-packed-v1",shard_namespace())).map_err(|error|error.to_string())?;
        return fields.bind_with_parent(store,&records,receipt,stage);
    }
    fields.bind(store)
}
// Matches the common atomic pin window; two ordinary parent rows per source
// still fit the existing128-row parent queue. Byte/stage guards rotate earlier.
const SOURCE_ROOT_WINDOW:usize=64;
fn source_record_charge(record:&dm_store::QueryResultRecord)->usize{
    // Vec growth may leave spare slots; two slots per retained record cover
    // geometric capacity, while nested dependency buffers remain charged until
    // the pending records are released after their synchronous Applied write.
    record.payload.capacity().saturating_add(record.key.capacity()).saturating_add(512)
        .saturating_add(record.dependencies.capacity().saturating_mul(std::mem::size_of::<Key>()))
        .saturating_add(record.dependencies.iter().map(|key|key.namespace.capacity().saturating_add(key.name.capacity()).saturating_add(64)).fold(0usize,usize::saturating_add))
}
/// Large sources keep the existing128-owner group format, but author up to
/// four groups under one bounded leaf owner. Planned descriptors remain private
/// until plans, groups and the receiver's exact ownership transfer are Applied.
pub(super) struct SourceLeafCohort {
    pub(super) stage:Arc<dm_store::ProducerStage>,
    store:Store,
    query:dm_store::QueryResults,
    packed:dm_store::PackedRecords,
    plans:Vec<dm_store::QueryResultRecord>,
    groups:Vec<(String,Vec<u8>)>,
    edges:BTreeMap<Key,Vec<Key>>,
    pending_bytes:usize,
    owners:usize,
    lease:SourceLease,
    bytes:usize,
}
impl SourceLeafCohort {
    pub(super) fn new(store:&Store,query:&dm_store::QueryResults,packed:&dm_store::PackedRecords)->Result<Self,String>{
        let stage=Arc::new(store.begin_producer_stage(None).map_err(|e|e.to_string())?);
        let bytes=stage.retained_bytes()+256;
        let lease=reserve_source(bytes).ok_or("source leaf cohort exceeds working admission")?;
        Ok(Self{stage,store:store.clone(),query:query.clone(),packed:packed.clone(),plans:Vec::new(),groups:Vec::new(),edges:BTreeMap::new(),pending_bytes:0,owners:0,lease,bytes})
    }
    fn refresh(&mut self)->Result<(),String>{
        let next=self.stage.retained_bytes().saturating_add(self.pending_bytes).saturating_add(256);
        if !resize_source(&mut self.lease,self.bytes,next){return Err("source leaf cohort exceeds working admission".into());}
        self.bytes=next;Ok(())
    }
    pub(super) fn full(&self)->bool{
        self.groups.len()>=4||self.owners>=512||self.stage.owned_member_count()>=2048||self.stage.retained_bytes()>=4*1024*1024
    }
    fn flush_plans(&mut self)->Result<(),String>{
        if self.plans.is_empty(){return Ok(());}
        self.query.publish_owned(&self.plans,&self.stage,None).map_err(|e|e.to_string())?;
        self.plans=Vec::new();
        self.pending_bytes=self.group_charge();
        self.refresh()
    }
    fn group_charge(&self)->usize{
        self.groups.iter().map(|(name,bytes)|name.capacity()+bytes.capacity()+256).sum::<usize>()
            +self.edges.iter().map(|(key,children)|key.namespace.capacity()+key.name.capacity()+256+children.capacity()*std::mem::size_of::<Key>()+children.iter().map(|key|key.namespace.capacity()+key.name.capacity()+64).sum::<usize>()).sum::<usize>()
    }
    pub(super) fn publish_plans(&mut self,records:Vec<dm_store::QueryResultRecord>)->Result<Vec<dm_store::QueryResultDescriptor>,String>{
        let charge=records.iter().map(source_record_charge).fold(0usize,usize::saturating_add);
        if self.pending_bytes.saturating_add(charge)>2*1024*1024||self.plans.len()+records.len()>512{self.flush_plans()?;}
        if self.pending_bytes.saturating_add(charge)>2*1024*1024{
            // An unusually large existing128-row producer batch remains a
            // synchronous publication, covered by its caller's encoding lease.
            let result=self.query.publish_owned(&records,&self.stage,None).map_err(|e|e.to_string())?;
            self.refresh()?;return Ok(result);
        }
        let descriptors=records.iter().map(|record|self.query.planned_descriptor(record).map_err(|e|e.to_string())).collect::<Result<Vec<_>,_>>()?;
        let old=self.pending_bytes;self.pending_bytes=self.pending_bytes.saturating_add(charge);
        if let Err(error)=self.refresh(){self.pending_bytes=old;return Err(error);}
        for record in records{
            if let Some(prior)=self.plans.iter().find(|prior|prior.key==record.key){if prior.payload!=record.payload{return Err("current source owner identity produced different payloads".into());}}
            else{self.plans.push(record);}
        }
        Ok(descriptors)
    }
    pub(super) fn group(&mut self,name:String,bytes:Vec<u8>,children:Vec<Key>,owners:usize)->Result<(),String>{
        if self.groups.len()>=4||self.owners.saturating_add(owners)>512{return Err("source leaf cohort row bound".into());}
        let key=self.packed.locator_key(&name);
        let charge=name.capacity()+bytes.capacity()+512+children.capacity()*std::mem::size_of::<Key>()+children.iter().map(|key|key.namespace.capacity()+key.name.capacity()+64).sum::<usize>()+key.namespace.capacity()+key.name.capacity();
        if self.pending_bytes.saturating_add(charge)>2*1024*1024{self.flush_plans()?;}
        if self.pending_bytes.saturating_add(charge)>2*1024*1024{return Err("source leaf cohort group metadata exceeds2MiB".into());}
        let old=self.pending_bytes;self.pending_bytes=self.pending_bytes.saturating_add(charge);
        if let Err(error)=self.refresh(){self.pending_bytes=old;return Err(error);}
        if let Some(prior)=self.groups.iter().find(|prior|prior.0==name){
            if prior.1!=bytes||self.edges.get(&key)!=Some(&children){return Err("current source group identity mismatch".into());}
        }else{self.groups.push((name,bytes));self.edges.insert(key,children);}
        self.owners+=owners;Ok(())
    }
    pub(super) fn finish(mut self,receiver:&dm_store::ProducerStage)->Result<(),String>{
        self.flush_plans()?;
        if self.groups.is_empty(){return Ok(());}
        // Preserve the prior exact existing-group payload check, now across the
        // whole small cohort. Its read receipts protect old closures until the
        // fresh complete groups and receiver transfer have both Applied.
        let _read_lease=reserve_source(1024*1024).ok_or("source group read exceeds working admission")?;
        let names=self.groups.iter().map(|(name,_)|name.clone()).collect::<Vec<_>>();
        let old=self.packed.read_many_owned_receipts(&names,128*1024,512*1024,receiver,None).map_err(|e|e.to_string())?;
        if old.len()!=self.groups.len(){return Err("source group read extent mismatch".into());}
        let mut reuse=[false;4];
        for (at,((name,bytes),prior))in self.groups.iter().zip(&old).enumerate(){
            if let Some((prior,receipt))=prior{
                if prior!=bytes{return Err("source plan group content mismatch".into());}
                let children=self.edges.get(&self.packed.locator_key(name)).ok_or("source group dependencies absent")?;
                // The receipt already transferred this exact parent into the
                // receiver. Reuse only an immutable complete closure; pressure
                // or an older unmarked group keeps the ordinary rewrite path.
                let mut immutable=!children.is_empty();
                for children in children.chunks(64){
                    if self.packed.owned_child_closure(receipt,children,None).map_err(|e|e.to_string())?.is_none(){immutable=false;break;}
                }
                reuse[at]=immutable;
            }
        }
        let mut at=0;
        self.groups.retain(|_|{let keep=!reuse[at];at+=1;keep});
        self.edges.retain(|key,_|self.groups.iter().any(|(name,_)|self.packed.locator_key(name)==*key));
        if self.groups.is_empty(){
            self.stage.mark_complete_packed_members(None).map_err(|e|e.to_string())?;
            return Ok(());
        }
        if self.packed.write_many_owned(&self.groups,&self.edges,&self.stage,None).map_err(|e|e.to_string())?!=dm_store::Commit::Applied{return Err("source leaf cohort groups conflicted".into());}
        let keys=self.groups.iter().map(|(name,_)|self.packed.locator_key(name)).collect::<Vec<_>>();
        let witnesses=self.store.witness_many(&keys,128*1024,None).map_err(|e|e.to_string())?;
        if witnesses.len()!=keys.len()||witnesses.iter().zip(&keys).any(|(row,key)|row.key!=*key||row.value_digest.is_none()){return Err("source leaf cohort group disappeared".into());}
        if receiver.retain_named(&witnesses,None).map_err(|e|e.to_string())?!=dm_store::Commit::Applied{return Err("source leaf cohort ownership conflicted".into());}
        self.stage.mark_complete_packed_members(None).map_err(|e|e.to_string())?;
        if std::env::var_os("DM_BUILD_TRACE").is_some(){eprintln!("DM_BUILD_TRACE source leaf cohort: owners={} groups={}",self.owners,self.groups.len());}
        Ok(())
    }
}
pub(super) struct SourcePublication {
    pub(super) store:Store,
    pub(super) query:dm_store::QueryResults,
    pub(super) packed:dm_store::PackedRecords,
    pub(super) state:Mutex<SourcePublicationState>,
}
pub(super) struct SourcePublicationState {
    pub(super) stage:Option<Arc<dm_store::ProducerStage>>,
    pub(super) roots:Vec<Key>,
    pub(super) pins:Vec<dm_store::RootPin>,
    pub(super) plans:Vec<dm_store::QueryResultRecord>,
    pub(super) rows:Vec<(String,Vec<u8>)>,
    pub(super) edges:BTreeMap<Key,Vec<Key>>,
    pub(super) pending_bytes:usize,
    pub(super) lease:SourceLease,
    pub(super) bytes:usize,
}
impl SourcePublication {
    pub(super) fn stage(&self)->Result<Arc<dm_store::ProducerStage>,String>{
        self.state.lock().unwrap_or_else(|e|e.into_inner()).stage.clone().ok_or_else(||"source publication window already closed".into())
    }
    pub(super) fn bytes(&self)->usize{self.state.lock().unwrap_or_else(|e|e.into_inner()).bytes}
    pub(super) fn owns(&self,key:&Key)->bool{
        let state=self.state.lock().unwrap_or_else(|e|e.into_inner());
        state.stage.as_ref().is_some_and(|stage|stage.owns(key))||state.pins.iter().any(|pin|pin.root()==key)
    }
    pub(super) fn pin(&self,key:&Key)->Option<dm_store::RootPin>{self.state.lock().unwrap_or_else(|e|e.into_inner()).pins.iter().find(|pin|pin.root()==key).cloned()}
    // Planned descriptors are private construction metadata. No source handle
    // is returned by shards_for until finish has applied leaves and parents.
    pub(super) fn refresh(state:&mut SourcePublicationState)->Result<(),String>{
        let next=state.stage.as_ref().map_or(0,|stage|stage.retained_bytes())+state.pending_bytes
            +state.roots.capacity()*std::mem::size_of::<Key>()+state.roots.iter().map(|key|key.namespace.capacity()+key.name.capacity()).sum::<usize>()+256;
        let old=state.bytes;
        if !resize_source(&mut state.lease,old,next){return Err("source publication window exceeds working admission".into());}
        state.bytes=next;Ok(())
    }
    pub(super) fn flush_locked(&self,state:&mut SourcePublicationState)->Result<(),String>{
        let stage=state.stage.as_ref().ok_or("source publication window already closed")?;
        // Keep all buffers and the live stage on failure. A later retry may
        // reapply exact immutable leaves but cannot publish missing ownership.
        if !state.plans.is_empty(){self.query.publish_owned(&state.plans,stage,None).map_err(|e|e.to_string())?;}
        if !state.rows.is_empty()&&self.packed.write_many_owned(&state.rows,&state.edges,stage,None).map_err(|e|e.to_string())?!=dm_store::Commit::Applied{return Err("source cohort parent publication conflicted".into());}
        if std::env::var_os("DM_BUILD_TRACE").is_some()&&(!state.plans.is_empty()||!state.rows.is_empty()){
            eprintln!("DM_BUILD_TRACE source publication cohort: plans={} parents={} bytes={}",state.plans.len(),state.rows.len(),state.pending_bytes);
        }
        state.plans=Vec::new();state.rows=Vec::new();state.edges=BTreeMap::new();state.pending_bytes=0;
        Self::refresh(state)
    }
    pub(super) fn flush(&self)->Result<(),String>{let mut state=self.state.lock().unwrap_or_else(|e|e.into_inner());self.flush_locked(&mut state)}
    pub(super) fn publish_plans(&self,records:Vec<dm_store::QueryResultRecord>,defer:bool)->Result<Vec<dm_store::QueryResultDescriptor>,String>{
        let mut state=self.state.lock().unwrap_or_else(|e|e.into_inner());
        let charge=records.iter().map(source_record_charge).fold(0usize,usize::saturating_add);
        if !defer||charge>2*1024*1024{
            self.flush_locked(&mut state)?;
            return self.query.publish_owned(&records,state.stage.as_ref().ok_or("source publication window closed")?,None).map_err(|e|e.to_string());
        }
        if state.pending_bytes.saturating_add(charge)>2*1024*1024||state.plans.len()+records.len()>512{self.flush_locked(&mut state)?;}
        let descriptors=records.iter().map(|record|self.query.planned_descriptor(record).map_err(|e|e.to_string())).collect::<Result<Vec<_>,_>>()?;
        let old_pending=state.pending_bytes;state.pending_bytes=state.pending_bytes.saturating_add(charge);
        if let Err(error)=Self::refresh(&mut state){state.pending_bytes=old_pending;return Err(error);}
        for record in records{
            if let Some(prior)=state.plans.iter().find(|prior|prior.key==record.key){
                if prior.payload!=record.payload{return Err("current source owner identity produced different payloads".into());}
            }else{state.plans.push(record);}
        }
        Ok(descriptors)
    }
    pub(super) fn publish_parents(&self,rows:Vec<(String,Vec<u8>)>,edges:BTreeMap<Key,Vec<Key>>,defer:bool)->Result<(),String>{
        let mut state=self.state.lock().unwrap_or_else(|e|e.into_inner());
        let charge=rows.iter().map(|(name,bytes)|name.capacity()+bytes.capacity()+256).sum::<usize>()
            +edges.iter().map(|(key,children)|key.namespace.capacity()+key.name.capacity()+256+children.capacity()*std::mem::size_of::<Key>()+children.iter().map(|key|key.namespace.capacity()+key.name.capacity()+64).sum::<usize>()).sum::<usize>();
        if !defer||charge>2*1024*1024{
            self.flush_locked(&mut state)?;
            if self.packed.write_many_owned(&rows,&edges,state.stage.as_ref().ok_or("source publication window closed")?,None).map_err(|e|e.to_string())?!=dm_store::Commit::Applied{return Err("source shard publication conflicted".into());}return Ok(());
        }
        if state.pending_bytes.saturating_add(charge)>2*1024*1024||state.rows.len()+rows.len()>128{self.flush_locked(&mut state)?;}
        let old_pending=state.pending_bytes;state.pending_bytes=state.pending_bytes.saturating_add(charge);
        if let Err(error)=Self::refresh(&mut state){state.pending_bytes=old_pending;return Err(error);}
        for row in rows{
            if let Some(prior)=state.rows.iter().find(|prior|prior.0==row.0){if prior.1!=row.1{return Err("current source head identity produced different payloads".into());}}
            else{state.rows.push(row);}
        }
        for(key,children)in edges{if let Some(prior)=state.edges.get(&key){if prior!=&children{return Err("current source parent dependency mismatch".into());}}else{state.edges.insert(key,children);}}
        Ok(())
    }
    pub(super) fn record(&self,key:Key)->Result<(),String>{
        let mut state=self.state.lock().unwrap_or_else(|e|e.into_inner());
        if !state.roots.contains(&key){state.roots.push(key);}
        Self::refresh(&mut state)
    }
    pub(super) fn finish(&self)->Result<(),String>{
        let mut state=self.state.lock().unwrap_or_else(|e|e.into_inner());
        let Some(stage)=state.stage.clone()else{return Ok(());};
        self.flush_locked(&mut state)?;
        if state.roots.len()>SOURCE_ROOT_WINDOW{return Err("source publication root window exceeds64".into());}
        let witnesses=self.store.witness_many(&state.roots,128*1024,None).map_err(|e|e.to_string())?;
        if witnesses.len()!=state.roots.len()||witnesses.iter().any(|row|row.value_digest.is_none()){return Err("published source window disappeared".into());}
        let next=state.bytes+state.roots.iter().map(|key|key.namespace.len()+key.name.len()+2048).sum::<usize>()+8192;
        let old=state.bytes;
        if !resize_source(&mut state.lease,old,next){return Err("source pin window exceeds working admission".into());}
        state.bytes=next;
        let pins=self.store.pin_named_roots(&witnesses,None).map_err(|e|e.to_string())?;
        if pins.len()!=state.roots.len(){return Err("source pin window incomplete".into());}
        // All issued pins share one release owner. Charge that common backing
        // once, plus each additional Pin's source witness and fixed structure.
        let pin_bytes=pins.first().map_or(0,dm_store::RootPin::retained_bytes)+pins.iter().skip(1).map(|pin|256+pin.root().namespace.capacity()+pin.root().name.capacity()+64).sum::<usize>()+pins.capacity()*std::mem::size_of::<dm_store::RootPin>()+256;
        state.pins=pins;
        stage.mark_complete_packed_members(None).map_err(|e|e.to_string())?;
        state.stage=None;state.roots=Vec::new();
        drop(stage);
        let old=state.bytes;
        if !resize_source(&mut state.lease,old,pin_bytes){return Err("source pin metadata exceeds working admission".into());}
        state.bytes=pin_bytes;Ok(())
    }
}
impl SemanticArtifactContext {
    pub(super) fn source_publication(&self)->Result<Arc<SourcePublication>,String>{
        let mut writer=self.source_writer.lock().unwrap_or_else(|e|e.into_inner());
        if let Some(current)=writer.as_ref(){
            let state=current.state.lock().unwrap_or_else(|e|e.into_inner());
            let rotate=state.stage.is_none()||state.roots.len()>=SOURCE_ROOT_WINDOW||state.stage.as_ref().is_some_and(|stage|stage.owned_member_count()>=2048||stage.retained_bytes()>=4*1024*1024);
            drop(state);
            if !rotate{return Ok(Arc::clone(current));}
            current.finish()?;
        }
        let stage=Arc::new(self.store.begin_producer_stage(None).map_err(|e|e.to_string())?);
        let bytes=stage.retained_bytes()+256;
        let lease=reserve_source(bytes).ok_or("source publication stage exceeds working admission")?;
        let current=Arc::new(SourcePublication{store:self.store.clone(),query:dm_store::QueryResults::new(self.store.clone(),source_plan_namespace()).map_err(|e|e.to_string())?,packed:self.packed.get(&shard_namespace()).cloned().ok_or("source packed publisher absent")?,state:Mutex::new(SourcePublicationState{stage:Some(stage),roots:Vec::new(),pins:Vec::new(),plans:Vec::new(),rows:Vec::new(),edges:BTreeMap::new(),pending_bytes:0,lease,bytes})});
        *writer=Some(Arc::clone(&current));Ok(current)
    }
    pub(super) fn finish_source_publication(&self)->Result<(),String>{
        let _operation=self.source_publication_gate.lock().unwrap_or_else(|e|e.into_inner());
        let mut writer=self.source_writer.lock().unwrap_or_else(|e|e.into_inner());
        if let Some(current)=writer.as_ref(){current.finish()?;}
        *writer=None;
        let reuses=self.empty_field_reuses.swap(0,std::sync::atomic::Ordering::Relaxed);
        if reuses!=0&&std::env::var_os("DM_BUILD_TRACE").is_some(){eprintln!("DM_BUILD_TRACE source empty field reader reuse: count={reuses}");}
        Ok(())
    }
}

pub(super) fn publish_source_plans(shard:&mut SourceShard,types:&[&Item],workers:usize,previous:Option<&Arc<SemanticDeclarations>>,context:Option<&Arc<SemanticArtifactContext>>)->Result<(),String>{
 let(store,packed)=context.map(|context|(Some(context.store.clone()),context.packed.get(&shard_namespace()).cloned())).unwrap_or_default();
 let(Some(store),Some(packed))=(store,packed)else{return Ok(());};
 if types.len()>65536{return Err("source owner roster count exceeds bound".into());}
 let context=context.ok_or("source publication context absent")?;
 // Keep one shard publication indivisible with respect to stage rotation and
 // final pin acquisition. Pure owner_batch derivation still uses its workers;
 // source_publication's internal rotation calls finish without reacquiring this.
 let _operation=context.source_publication_gate.lock().unwrap_or_else(|e|e.into_inner());
 let publication=context.source_publication()?;
 let stage=publication.stage()?;
 let mut stage_bytes=stage.retained_bytes()+128;
 let mut stage_lease=reserve_source(stage_bytes).ok_or("source ownership stage exceeds working admission")?;
 let query=dm_store::QueryResults::new(store.clone(),source_plan_namespace()).map_err(|e|e.to_string())?;
 let mut roster_bytes=types.len().saturating_mul(std::mem::size_of::<SourcePlanRow>());
 let mut roster_lease=reserve_source(roster_bytes).ok_or("source compact roster exceeds working admission")?;
 let _pending_group_lease=reserve_source(256*1024).ok_or("source grouped parent window exceeds working admission")?;
 let mut roster=Vec::with_capacity(types.len());let mut children=Vec::new();let mut pending_groups=Vec::new();let mut pending_edges=BTreeMap::new();let mut reused=0usize;let mut published=0usize;let mut inline=0usize;let mut addressed=0usize;let mut carry_window=SourceCarryWindow::new();
 let mut leaf_cohort:Option<SourceLeafCohort>=None;
 for items in types.chunks(128){
  // Ordinary small source fragments publish their plan rows directly into the
  // bounded shared window. Large files preserve the same128-row group bytes,
  // but share one bounded leaf owner across up to four adjacent groups.
  let leaf_stage=if types.len()<=128{Arc::clone(&stage)}else{
   if leaf_cohort.as_ref().is_some_and(SourceLeafCohort::full){leaf_cohort.take().unwrap().finish(&stage)?;}
   if leaf_cohort.is_none(){leaf_cohort=Some(SourceLeafCohort::new(&store,&query,&packed)?);}
   Arc::clone(&leaf_cohort.as_ref().unwrap().stage)
  };
  let first=roster.len();
  // Current input keys are the exact existing authored owner projection.
  // Complete prior source rows can license reuse without decoding or deriving
  // their plan payload; ordinary changed inputs still use the same producer.
  let input_bytes=items.iter().map(|item|item.header.len().saturating_mul(2).saturating_add(1024)).fold(0usize,usize::saturating_add);
  let _inputs_lease=carry_window.reserve_required(input_bytes).ok_or("source owner key window exceeds working admission")?;
  let inputs=items.iter().map(|item|(item.header.trim().to_owned(),default_plans::owner_key(item))).collect::<Vec<_>>();
  let mut rows=carry_source_plans(&mut carry_window,types,previous,&inputs,&store,&packed,&query,&leaf_stage)?;
  reused+=rows.iter().filter(|row|row.is_some()).count();
  let missing=items.iter().enumerate().filter(|(index,_)|rows[*index].is_none()).map(|(index,item)|(index,*item)).collect::<Vec<_>>();
  let mut at=0;
  while at<missing.len(){
   let mut end=at;let mut allowance=0usize;
   while end<missing.len(){let next=allowance.saturating_add(default_plans::owner_derivation_reservation(missing[end].1));
    if end>at&&next>4*1024*1024{break;}allowance=next;end+=1;
   }
   let mut admission=carry_window.reserve_required(allowance);
   while admission.is_none()&&end-at>1{end=at+(end-at)/2;allowance=missing[at..end].iter().map(|(_,item)|default_plans::owner_derivation_reservation(item)).fold(0usize,usize::saturating_add);admission=carry_window.reserve_required(allowance);}
   let mut batch_lease=admission.ok_or("source changed owner derivation exceeds working admission")?;
   let batch=missing[at..end].iter().map(|(_,item)|*item).collect::<Vec<_>>();
   let plans=default_plans::owner_batch(&batch,workers);
   let batch_bytes=plans.capacity()*std::mem::size_of::<Arc<default_plans::OwnerDeclarationPlan>>()+plans.iter().map(|plan|plan_charge(plan)).sum::<usize>()+batch.capacity()*std::mem::size_of::<&Item>();
   if !resize_source(&mut batch_lease,allowance,batch_bytes){return Err("source changed plan batch exceeds working admission".into());}
   // Account both the pending publication window and one encoding buffer.
   // Three MiB pending plus one MiB scratch stays inside the existing four
   // MiB transport admission; actual charged bytes select the batch boundary.
   let _encoded_lease=carry_window.reserve_required(4*1024*1024).ok_or("source plan encoding exceeds working admission")?;
   let mut first=0;
   while first<plans.len(){
    let mut records=Vec::new();let mut positions=Vec::new();let mut charge=0usize;let mut last=first;
    while last<plans.len()&&records.len()<128{
     let plan=&plans[last];let index=missing[at+last].0;
     if plan.identity!=inputs[index].1{return Err("derived current source owner key mismatch".into());}
     if super::super::declaration_source::is_empty_owner_plan(plan){
      rows[index]=Some(SourcePlanRow{path:inputs[index].0.clone(),identity:plan.identity.clone(),semantic:plan.semantic_identity.clone(),result:None});last+=1;continue;
     }
     let payload=bounded_encode(plan.as_ref(),1024*1024)?;
     let next=charge.saturating_add(payload.capacity()).saturating_add(plan.identity.len()).saturating_add(256);
     if !records.is_empty()&&next>3*1024*1024{break;}
     charge=next;positions.push(last);records.push(dm_store::QueryResultRecord{key:plan.identity.clone(),payload,dependencies:Vec::new()});last+=1;
    }
    if records.is_empty(){first=last;continue;}
    let descriptors=if Arc::ptr_eq(&leaf_stage,&stage){publication.publish_plans(records,true)?}
     else{leaf_cohort.as_mut().ok_or("source leaf cohort missing")?.publish_plans(records)?};
    if descriptors.len()!=positions.len(){return Err("source plan publication extent mismatch".into());}
    published+=descriptors.len();
    for(local,result)in descriptors.into_iter().enumerate(){let position=positions[local];let plan=&plans[position];let index=missing[at+position].0;
     rows[index]=Some(SourcePlanRow{path:inputs[index].0.clone(),identity:plan.identity.clone(),semantic:plan.semantic_identity.clone(),result:Some(result)});
    }
    first=last;
   }
   at=end;
  }
  // Preserve current source order including duplicate authored declarations.
  for row in rows{
   let row=row.ok_or("source plan publication incomplete")?;
   if row.result.is_none(){inline+=1;}else{addressed+=1;}
   let next=roster_bytes.saturating_add(row.path.len()+row.identity.len()+row.semantic.len()+512+row.result.as_ref().map_or(0,|result|result.key().len()+result.locator().name.len()));
   if !resize_source(&mut roster_lease,roster_bytes,next){return Err("source compact roster exceeds working admission".into());}roster_bytes=next;
   roster.push(row);
  }
  let _group_lease=carry_window.reserve_required(512*1024).ok_or("source group transport exceeds working admission")?;
  let keys=roster[first..].iter().filter_map(|row|row.result.as_ref().map(|result|result.locator())).collect::<Vec<_>>();
  if keys.is_empty(){continue;}
  let (name,bytes)=encode_source_plan_group(&keys)?;
  let edges=BTreeMap::from([(packed.locator_key(&name),keys)]);
  // The exact ordered content-addressed group can be carried only after the
  // common reader authenticates its current payload and retains its closure.
  if types.len()<=128 {
   // The ordinary source has one small group. Publish it atomically with its
   // head, avoiding a singleton acquisition and a separate parent transaction.
   // The scheduler applies all leaf children before applying these parents.
   pending_edges.extend(edges);pending_groups.push((name.clone(),bytes));
  }else{
   let keys=edges.into_values().next().ok_or("source plan group children missing")?;
   leaf_cohort.as_mut().ok_or("source leaf cohort missing")?.group(name.clone(),bytes,keys,items.len())?;
  }
  // Large-file groups remain private and protected by their cohort's live leaf
  // stage until its final exact transfer into the parent stage.
  children.push(packed.locator_key(&name));
  let next=stage.retained_bytes()+128+children.capacity()*std::mem::size_of::<Key>()+children.iter().map(|key|key.name.capacity()+key.namespace.capacity()).sum::<usize>();
  if !resize_source(&mut stage_lease,stage_bytes,next){return Err("source ownership stage exceeds working admission".into());}stage_bytes=next;
 }
 if let Some(cohort)=leaf_cohort.take(){cohort.finish(&stage)?;}
 let next=stage.retained_bytes()+128+children.capacity()*std::mem::size_of::<Key>()+children.iter().map(|key|key.name.capacity()+key.namespace.capacity()).sum::<usize>();
 if !resize_source(&mut stage_lease,stage_bytes,next){return Err("source ownership stage exceeds working admission".into());}
 // Every child closure is now owned by the parent stage; optional old
 // transport working-set leases need not compete with final head encoding.
 drop(carry_window);
 // Empty fields are still represented by the current owned map descriptor.
 // Share its immutable reader/root within the captured session producer instead
 // of rebuilding the same 256-partition directory for every source fragment.
 let global_fields=if let Some(fields)=&shard.global_fields{
  let(fields,key)=if fields.is_empty(){
   let mut empty=context.empty_fields.lock().unwrap_or_else(|error|error.into_inner());
   if let Some(producer)=empty.as_ref(){
    // The shared window already owns this exact immutable directory. Carry the
    // issued facade instead of rebuilding/re-retaining its empty partitions.
    if let Some(key)=producer.ownership_key().filter(|key|stage.owns(key)){(producer.clone(),key)}
    else{producer.capture_owned(&store,&stage)?}
   }
   else{let(producer,key)=fields.capture_owned(&store,&stage)?;*empty=Some(producer.clone());(producer,key)}
  }else{fields.capture_owned(&store,&stage)?};
  children.push(key);Some(fields)
 }else{None};
 let _wire_lease=reserve_source(8*1024*1024).ok_or("source roster encoding exceeds working admission")?;
 let bytes=encode_source_shard_publication(shard,&global_fields,&roster)?;
 // Preserve the common packed8MiB batch bound for an unusually large head.
 // Ordinary compact heads share the group transaction; oversized combined
 // windows retain the same topological two-step publication.
 let combined=bytes.len().saturating_add(pending_groups.iter().map(|(name,payload)|name.len()+payload.len()+256).sum::<usize>()).saturating_add(256*1024);
 if !pending_groups.is_empty()&&combined>8*1024*1024 {
  publication.flush()?;
  if packed.write_many_owned(&pending_groups,&pending_edges,&stage,None).map_err(|e|e.to_string())?!=dm_store::Commit::Applied{return Err("source plan group publication conflicted".into());}
  pending_groups.clear();pending_edges.clear();
 }
 pending_edges.insert(packed.locator_key(&shard.identity),children);
 pending_groups.push((shard.identity.clone(),bytes));
 publication.publish_parents(pending_groups,pending_edges,true)?;
 // Pending compact heads remain private to the construction cohort. Transfer its lease
 // into the source handle before any optional retirement work, and release the
 // temporary generated payloads even when subsequent pin/eligibility fails.
 shard.plan_rows=Some(roster);shard.global_fields=global_fields;shard.source_store=Some(store);
 shard.source_publication=Some(Arc::clone(&publication));
 shard.owners.clear();shard.owners.shrink_to_fit();
 publication.record(packed.locator_key(&shard.identity))?;
 // The caller flushes this cohort before exposing any semantic plan demand.
 // Its bounded root window acquires exact pins before retirement/release.
 if std::env::var_os("DM_BUILD_TRACE").is_some(){eprintln!("DM_BUILD_TRACE source owner plan publication: reused={reused} published={published} inline={inline} addressed={addressed} retained_resident_plans={}",shard.owners.len());}
 Ok(())

}

// Runtime transport only. This window is minted beside the accepted frontier
// pin and attached only to that generation's compact source rows.
pub(super) struct OwnedSourceRosterWindow {
    store: Store,
    pin: dm_store::RootPin,
    _roster: [u8; 32],
    namespace: String,
    rows: Mutex<BTreeMap<String, OwnedSourceRosterEntry>>,
    _lease: SourceLease,
}
struct OwnedSourceRosterEntry {
    source: Arc<SourceShard>,
    _lease: SourceLease,
}
impl OwnedSourceRosterWindow {
    pub(super) fn new(store: &Store, pin: &dm_store::RootPin, roster: [u8;32]) -> Option<Arc<Self>> {
        let mut window = source_plan_window().lock().unwrap_or_else(|e| e.into_inner());
        window.roster_windows.retain(|_, (owner, _)| owner.strong_count() != 0);
        if window.roster_windows.len() >= 64 { return None; }
        let metadata = std::mem::size_of::<Self>() + pin.retained_bytes() + 2048;
        let lease = window.account.try_reserve(metadata, LIMIT)?;
        let node = window.account.try_reserve(512, LIMIT)?;
        let owner = Arc::new(Self {
            store: store.clone(), pin: pin.clone(), _roster: roster,
            namespace: format!("{}-packed-v1", shard_namespace()),
            rows: Mutex::new(BTreeMap::new()), _lease: lease,
        });
        window.roster_windows.insert(Arc::as_ptr(&owner) as usize, (Arc::downgrade(&owner), node));
        Some(owner)
    }
    fn accepts(&self, requested: &SourceShard) -> bool {
        // Two live pins of the same key in the actual Store cannot protect
        // different HEADs: pin acquisition forbids mutation until both drop.
        requested.frontier_only
            && requested.source_store.as_ref().is_some_and(|store| self.store.same_store(store))
            && requested.source_pin.as_ref().is_some_and(|pin| pin.root() == self.pin.root())
    }
    fn validate(requested: &SourceShard, source: &SourceShard) -> Result<(), String> {
        if source.frontier_only || source.identity != requested.identity
            || source.owner_slots != requested.owner_slots
            || !source.global_names().eq(requested.global_names()) {
            return Err("cached prior source slot projection mismatch".into());
        }
        Ok(())
    }
    pub(super) fn get(&self, requested: &SourceShard) -> Result<Option<Arc<SourceShard>>, String> {
        if !self.accepts(requested) { return Ok(None); }
        let found = self.rows.lock().unwrap_or_else(|e| e.into_inner())
            .get(&requested.identity).map(|entry| Arc::clone(&entry.source));
        if let Some(source) = &found { Self::validate(requested, source)?; }
        Ok(found)
    }
    pub(super) fn remember(&self, requested: &SourceShard, source: &Arc<SourceShard>) -> Result<(), String> {
        if !self.accepts(requested) { return Ok(()); }
        Self::validate(requested, source)?;
        if source.owned_source_window.is_some() || source.source_read_lease.is_none()
            || !source.source_store.as_ref().is_some_and(|store| self.store.same_store(store))
            || !source.source_pin.as_ref().is_some_and(|pin| {
                pin.root().namespace == format!("{}-packed-locators-v4", self.namespace)
                    && pin.root().name == source.identity
            }) { return Err("cached prior source lacks exact owned payload".into()); }
        // Decoded roster bytes already carry their source_read_lease. Only the
        // new map node/key/Arc and direct pin metadata need an additional lease.
        let bytes = requested.identity.len().checked_add(512)
            .and_then(|n| n.checked_add(source.source_pin.as_ref().map_or(0, dm_store::RootPin::retained_bytes)))
            .ok_or("prior source cache metadata overflow")?;
        let retired = {
            let mut rows = self.rows.lock().unwrap_or_else(|e| e.into_inner());
            if rows.contains_key(&requested.identity) { return Ok(()); }
            if rows.len() >= 64 { rows.pop_first() } else { None }
        };
        drop(retired);
        let lease = source_plan_window().lock().unwrap_or_else(|e| e.into_inner()).account.try_reserve(bytes, LIMIT);
        let Some(lease) = lease else { return Ok(()); };
        let mut rows = self.rows.lock().unwrap_or_else(|e| e.into_inner());
        if rows.contains_key(&requested.identity) { return Ok(()); }
        let retired = if rows.len() >= 64 { rows.pop_first() } else { None };
        rows.insert(requested.identity.clone(), OwnedSourceRosterEntry { source: Arc::clone(source), _lease: lease });
        drop(rows); drop(retired);
        Ok(())
    }
    pub(super) fn clear(&self) { let rows = std::mem::take(&mut *self.rows.lock().unwrap_or_else(|e| e.into_inner())); drop(rows); }
    pub(super) fn resident_bytes(&self) -> usize {
        let rows = self.rows.lock().unwrap_or_else(|e| e.into_inner());
        std::mem::size_of::<Self>() + self.pin.retained_bytes() + self.namespace.capacity() + 1024
            + rows.iter().map(|(key, entry)| key.capacity() + 512 + shard_charge(&entry.source)).sum::<usize>()
    }
}
pub(super) fn clear_owned_source_rosters() {
    // Bounded stack snapshot. Release the source account mutex before window
    // mutexes or RootPin drops can perform Store IO.
    let windows: [Option<Arc<OwnedSourceRosterWindow>>; 64] = {
        let mut state = source_plan_window().lock().unwrap_or_else(|e| e.into_inner());
        state.roster_windows.retain(|_, (owner, _)| owner.strong_count() != 0);
        let mut rows = state.roster_windows.values();
        std::array::from_fn(|_| rows.next().and_then(|(owner, _)| owner.upgrade()))
    };
    for window in windows.into_iter().flatten() { window.clear(); }
}
