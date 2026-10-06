//! Bounded source artifact publication and runtime ownership transport.
//! Authored schemas, keys and derivation remain in the parent producer.
use super::*;
// Matches the common atomic pin window; two ordinary parent rows per source
// still fit the existing128-row parent queue. Byte/stage guards rotate earlier.
const SOURCE_ROOT_WINDOW:usize=64;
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
        let charge=records.iter().map(|record|record.payload.capacity()+record.key.capacity()+512).sum::<usize>();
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
        *writer=None;Ok(())
    }
}
