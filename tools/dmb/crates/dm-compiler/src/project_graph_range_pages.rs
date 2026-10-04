//! Immutable candidate-page certificates from the completed context transaction.
//! Ordinary candidate mutation revokes only the affected page license. Pages
//! never replace dependency recording; uncertain state uses exact candidate checks.
use super::*;
impl ProjectProcedureGraph {
    pub(super) fn capture_recorded_range(&self,candidates:&[(ProcKey,CompactIdentity)])->io::Result<Option<(Arc<RecordedRangeReads>,Vec<dm_store::ReadWitness>)>>{
        let Some(p)=self.persistence.as_ref()else{return Ok(None);};
        let keys:Vec<_>=candidates.iter().map(|(key,_)|key.clone()).collect();
        let mut descriptors=vec![None;candidates.len()];let mut reads:BTreeMap<(Option<ProcKey>,BindingFact),[u8;32]>=BTreeMap::new();let mut sources=BTreeMap::new();let mut charge=0usize;
        let mut session=pages::WitnessVisitSession::default();
        let result=pages::visit_recorded_range_witnesses_bounded(&mut session,p,&keys,|key,descriptor,payload,witnesses,_,source|{
            let Some(at)=candidates.iter().position(|(saved,_)|saved==key)else{return Err(io::Error::other("range witness key"));};
            if descriptors[at].is_some()||CompactIdentity::new(payload)!=candidates[at].1||!witnesses.iter().any(|w|*w.fact==BindingFact::SharedPresence){return Err(io::Error::other("incomplete range witness"));}
            let matches=self.records.get(key).is_some_and(|row|row.active&&row.descriptor==*descriptor&&current_candidate(&self.db,row.input).is_some())||self.certificates.get(key).is_some_and(|row|row.active&&row.valid&&!row.context_only&&row.descriptor.matches(descriptor)&&row.disk==candidates[at].1);
            if !matches{return Err(io::Error::other("range witness candidate"));}
            charge=charge.saturating_add(std::mem::size_of::<ProcDescriptor>()+descriptor.body_digest.len()+descriptor.frame_digest.len());
            if charge>128*1024{return Err(io::Error::new(io::ErrorKind::InvalidInput,"range descriptor budget"));}
            descriptors[at]=Some(descriptor.clone());
            for witness in witnesses{
                let scope=(!witness.fact.is_shared()).then_some(key);
                if let Some((_,old))=reads.iter().find(|((saved,fact),_)|saved.as_ref()==scope&&fact==witness.fact){if old!=&witness.value{return Err(io::Error::other("conflicting range witness"));}continue;}
                charge=charge.saturating_add(128+fact_heap(witness.fact)+scope.map_or(0,|key|key.path.len()));
                if reads.len()>=2048||charge>128*1024{return Err(io::Error::new(io::ErrorKind::InvalidInput,"range witness budget"));}
                let address=(scope.cloned(),witness.fact.clone());
                reads.insert(address,witness.value);
            }
            sources.insert(source.key.clone(),source.clone());Ok(())
        });
        match result{Ok(count) if count==candidates.len()=>{},Ok(_)=>return Ok(None),Err(error) if error.kind()==io::ErrorKind::InvalidInput=>return Ok(None),Err(error)=>return Err(error)}
        let Some(descriptors)=descriptors.into_iter().collect::<Option<Vec<_>>>()else{return Ok(None);};
        let observed=Arc::new(RecordedRangeReads{version:1,descriptors,reads:reads.into_iter().map(|((key,fact),value)|(key,fact,value.into())).collect(),descriptor_span:Default::default()});
        if observed.charge()>128*1024{return Ok(None);}
        Ok(Some((observed,sources.into_values().collect())))
    }
}
#[derive(Default)]
pub(in crate::project_graph) struct ContextCandidatePages {
    pub(in crate::project_graph) order:String,
    pub(in crate::project_graph) complete:bool,
    pages:Vec<Option<dm_store::Digest256>>,
    positions:Vec<usize>,
    pub(super) row_ids:Vec<u32>,
    pub(super) durable_pages:Vec<String>,
}
impl ContextCandidatePages {
    pub(in crate::project_graph) fn restore(head:&ContextHead,ids:Vec<u32>,count:usize)->Self {
        if ids.len()!=head.count||count>128000||head.pages.len()!=head.count.div_ceil(1024){return Self::default();}
        let mut positions=vec![usize::MAX;count];
        for (position,id) in ids.iter().copied().enumerate(){let Some(slot)=positions.get_mut(id as usize)else{return Self::default();};if *slot!=usize::MAX{return Self::default();}*slot=position;}
        let pages=head.pages.iter().map(|name|match CompactIdentity::new(name){CompactIdentity::Sha256(bytes)=>Some(bytes.into()),_=>None}).collect();
        Self{order:head.keys.clone(),complete:true,pages,positions,row_ids:ids,durable_pages:head.pages.clone()}
    }
    /// Reconcile stable candidate IDs without licensing a changed ordinal page.
    /// An unchanged page keeps its authenticated identity; insertion, deletion,
    /// reordering and changed tail length revoke exactly the affected pages.
    pub(super) fn reconcile(&mut self,ids:Vec<u32>,count:usize)->bool {
        if ids.is_empty()||ids.len()>128000||count>128000{return false;}
        let mut positions=vec![usize::MAX;count];
        for (position,id) in ids.iter().copied().enumerate(){
            let Some(slot)=positions.get_mut(id as usize)else{return false;};
            if *slot!=usize::MAX{return false;}*slot=position;
        }
        let mut pages=Vec::with_capacity(ids.len().div_ceil(1024));
        let mut durable=Vec::with_capacity(pages.capacity());
        for (page,group) in ids.chunks(1024).enumerate(){
            let old=self.row_ids.get(page*1024..(page*1024+1024).min(self.row_ids.len()));
            let unchanged=old==Some(group);
            pages.push(if unchanged{self.pages.get(page).copied().flatten()}else{None});
            durable.push(if unchanged{self.durable_pages.get(page).cloned().unwrap_or_default()}else{String::new()});
        }
        self.complete=pages.iter().all(Option::is_some);
        self.pages=pages;self.durable_pages=durable;self.row_ids=ids;self.positions=positions;true
    }
    pub(in crate::project_graph) fn resident_bytes(&self)->usize{self.row_ids.capacity()*4+self.durable_pages.capacity()*std::mem::size_of::<String>()+self.durable_pages.iter().map(|p|p.capacity()).sum::<usize>()+self.order.capacity()+self.pages.capacity()*std::mem::size_of::<Option<dm_store::Digest256>>()+self.positions.capacity()*std::mem::size_of::<usize>()}
    pub(in crate::project_graph) fn invalidate(&mut self,id:Option<u32>){self.complete=false;if let Some(position)=id.and_then(|id|self.positions.get(id as usize)).filter(|position|**position!=usize::MAX){if let Some(page)=self.pages.get_mut(*position/1024){*page=None;}}else {for page in &mut self.pages{*page=None;}}}
    pub(super) fn revoked(&self,id:u32)->bool{self.positions.get(id as usize).and_then(|position|self.pages.get(*position/1024)).is_some_and(|page|page.is_none())}
    pub(super) fn dirty_pages(&self)->impl Iterator<Item=usize>+'_ {self.pages.iter().enumerate().filter_map(|(i,p)|p.is_none().then_some(i))}
    pub(in crate::project_graph) fn matches(&self,proofs:&[(usize,dm_store::Digest256)])->bool{!proofs.is_empty()&&proofs.len()<=3&&proofs.windows(2).all(|pair|pair[0].0+1==pair[1].0)&&proofs.iter().all(|(page,digest)|self.pages.get(*page)==Some(&Some(*digest)))}
    pub(super) fn matches_aggregate(&self,proofs:&[(usize,dm_store::Digest256)])->bool{
        !proofs.is_empty()&&proofs.len()<=192&&proofs.windows(2).all(|pair|pair[0].0<pair[1].0)
            &&proofs.iter().all(|(page,digest)|self.pages.get(*page)==Some(&Some(*digest)))
    }
    fn proof(&self,ids:&[u32])->Option<Vec<(usize,dm_store::Digest256)>>{
        let first=*self.positions.get(*ids.first()? as usize)?;if first==usize::MAX{return None;}
        for (relative,id) in ids.iter().enumerate(){if self.positions.get(*id as usize)!=Some(&(first+relative)){return None;}}
        let end=first.checked_add(ids.len())?;let mut proofs=Vec::new();for page in first/1024..end.div_ceil(1024){proofs.push((page,self.pages.get(page).copied().flatten()?));}Some(proofs)
    }
}
impl ProjectProcedureGraph {
    pub(in crate::project_graph) fn invalidate_context_candidate(&mut self,key:&ProcKey){
        let id=self.certificates.get(key).map(|certificate|certificate.id).or_else(||self.records.get(key).map(|record|record.id));
        self.context_candidate_pages.invalidate(id);
    }
    /// Promote a validated row snapshot to immutable candidate-page proofs only
    /// after the current complete context and its pages were durably committed.
    pub(in crate::project_graph) fn refresh_range_page_proofs(&mut self){
        if !self.context_candidate_pages.complete{return;}
        // Fresh candidate arenas may not exist until the ordinary graph flush.
        // Mint the same optional projection again at its completed producer boundary.
        let missing:Vec<_>=self.range_projections.iter().filter(|(_,memo)|memo.observed.is_none()&&memo.children.is_empty()&&self.accepted_context.as_ref()==Some(&memo.context)).map(|(key,_)|*key).collect();
        for key in missing {
            let candidates=&self.range_projections[&key].candidates;
            let captured=match self.capture_recorded_range(candidates){Ok(value)=>value,Err(error)=>{eprintln!("recorded range source fallback: {error}");None}};let Some((reads,sources))=captured else{continue;};
            if self.range_projection_bytes.saturating_add(reads.charge())>16*1024*1024{continue;}
            let memo=self.range_projections.get_mut(&key).expect("current range memo");memo.observed=Some(reads);
            let mut encoded=dm_store::BoundedBytes::new(512*1024);
            let record=RangeProjectionRecord{version:1,key:key.into(),memo:RangeProjectionMemo{children:Vec::new(),context:memo.context.clone(),root:memo.root.clone(),candidates:memo.candidates.clone(),pages:memo.pages.clone(),observed:memo.observed.clone()}};
            let admitted=record.serialize(&mut rmp_serde::Serializer::new(&mut encoded)).is_ok()&&self.persistence.as_mut().is_some_and(|p|{
                let row=dm_store::Key::new(format!("{}-range-projections-v1",p.headers_namespace),crate::content_hash::text(key));
                match pages::queue_recorded_range(p,row,encoded.into_inner(),&sources){Ok(value)=>value,Err(error)=>{eprintln!("recorded range publication fallback: {error}");false}}
            });
            if !admitted{self.range_projections.get_mut(&key).expect("current range memo").observed=None;}
            else{self.range_projection_bytes=self.range_projections.values().map(range_projection_cost).sum();}
        }
        let Some(context)=self.accepted_context.as_ref()else{return;};let Some(p)=self.persistence.as_mut()else{return;};
        for (key,memo) in &mut self.range_projections {
            // Union-bearing records own their recorded source-page closure.
            // Do not rewrite them through the legacy dependency-free queue.
            if memo.observed.is_some(){continue;}
            if &memo.context!=context||!memo.children.is_empty(){continue;}
            if self.context_candidate_pages.matches(&memo.pages){continue;}
            let Some(ids)=memo.candidates.iter().map(|(key,disk)|{
                if let Some(record)=self.records.get(key) {
                    if !record.active{return None;}
                    let candidate=current_candidate(&self.db,record.input).as_ref()?;
                    if candidate.disk.as_ref().is_none_or(|value|CompactIdentity::new(&value.key)!=*disk){return None;}
                    Some(record.id)
                }else{
                    self.certificates.get(key).filter(|certificate|certificate.active&&certificate.valid&&certificate.disk==*disk).map(|certificate|certificate.id)
                }
            }).collect::<Option<Vec<_>>>()else{memo.pages.clear();continue;};
            let Some(pages)=self.context_candidate_pages.proof(&ids)else{memo.pages.clear();continue;};memo.pages=pages;
            let Ok(bytes)=rmp_serde::to_vec(&RangeProjectionRecord{version:1,key:(*key).into(),memo:RangeProjectionMemo{children:Vec::new(),context:memo.context.clone(),root:memo.root.clone(),candidates:memo.candidates.clone(),pages:memo.pages.clone(),observed:memo.observed.clone()}})else{continue;};
            if bytes.len()>512*1024||p.pending_bytes.saturating_add(bytes.len())>16*1024*1024{continue;}
            let byte_len=bytes.len();
            let row=dm_store::Key::new(format!("{}-range-projections-v1",p.headers_namespace),crate::content_hash::text(*key));
            if let Some(previous)=p.pending.insert(row,bytes){p.pending_bytes=p.pending_bytes.saturating_sub(previous.len());}p.pending_bytes+=byte_len;
        }
        self.range_projection_bytes=self.range_projections.values().map(range_projection_cost).sum();
        if self.range_projection_bytes>16*1024*1024{self.range_projections.clear();self.range_projection_bytes=0;}
    }
}
