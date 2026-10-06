//! Transactional publication ownership. A stage protects newly published and
//! reused immutable locators until a complete consumer root owns their DAG.
//! Registered stages are crash-reclaimable only through an OS lifetime lock.
//! Time and PID never grant validity; unregistered historical roots remain.
use super::*;
use std::sync::{Arc,Mutex,atomic::AtomicU64};
const NAMESPACE:&str="producer-stage-roots-v1";
const MEMBERS:usize=8192;
// Small append windows rewrite fewer old member keys. The compact owner
// directory grows to at most128 roots, within existing1024 edge fanout.
const BUCKET:usize=64;
const METADATA:usize=8*1024*1024;
static APPEND_COMMITS:AtomicU64=AtomicU64::new(0);
static DIRECTORY_WRITES:AtomicU64=AtomicU64::new(0);
static RESERIALIZED_KEYS:AtomicU64=AtomicU64::new(0);
static ADMITTED_KEYS:AtomicU64=AtomicU64::new(0);
static ELIGIBLE_ROOTS:AtomicU64=AtomicU64::new(0);
static GROUP_HANDOFFS:AtomicU64=AtomicU64::new(0);
pub(super) fn trace_lifecycle(){
    eprintln!("DM_BUILD_TRACE producer lifecycle totals: append_commits={} existing_bucket_keys_reserialized={} newly_admitted_keys={} eligibility_roots={} group_handoffs={} directory_writes={}",APPEND_COMMITS.load(Ordering::Relaxed),RESERIALIZED_KEYS.load(Ordering::Relaxed),ADMITTED_KEYS.load(Ordering::Relaxed),ELIGIBLE_ROOTS.load(Ordering::Relaxed),GROUP_HANDOFFS.load(Ordering::Relaxed),DIRECTORY_WRITES.load(Ordering::Relaxed));
}
static NEXT:AtomicU64=AtomicU64::new(1);
#[derive(Clone,Debug)]
pub struct ProducerStage(Arc<Stage>);
#[derive(Debug)]
struct Stage{store:Store,lifetime:Arc<crate::protection_registry::ProtectionLifetime>,state:Mutex<State>}
#[derive(Debug)]
struct State{witness:ReadWitness,buckets:Vec<ReadWitness>,members:std::collections::BTreeSet<Key>,ordered:Vec<Key>,written:BTreeMap<Key,Digest256>,written_bytes:usize,bytes:usize}
struct OwnershipDelta{publication_bytes:usize,reserialized:usize,witness_digest:Option<String>,buckets:Vec<(usize,ReadWitness)>,additions:Vec<Key>,bytes:usize,written:Vec<(Key,Digest256)>,written_bytes:usize}
impl OwnershipDelta{fn apply(self,state:&mut State){if !self.additions.is_empty(){APPEND_COMMITS.fetch_add(1,Ordering::Relaxed);RESERIALIZED_KEYS.fetch_add(self.reserialized as u64,Ordering::Relaxed);ADMITTED_KEYS.fetch_add(self.additions.len() as u64,Ordering::Relaxed);}if let Some(digest)=self.witness_digest{DIRECTORY_WRITES.fetch_add(1,Ordering::Relaxed);state.witness.value_digest=Some(digest);}for(ordinal,witness)in self.buckets{if ordinal<state.buckets.len(){state.buckets[ordinal]=witness;}else{debug_assert_eq!(ordinal,state.buckets.len());state.buckets.push(witness);}}for key in self.additions{state.members.insert(key.clone());state.ordered.push(key);}state.bytes=self.bytes;for(key,digest)in self.written{state.written.insert(key,digest);}state.written_bytes=self.written_bytes;}}
#[derive(Debug)]
struct CapacityError(&'static str);
impl std::fmt::Display for CapacityError{fn fmt(&self,f:&mut std::fmt::Formatter<'_>)->std::fmt::Result{f.write_str(self.0)}}
impl std::error::Error for CapacityError{}
fn capacity_error(message:&'static str)->io::Error{io::Error::new(io::ErrorKind::InvalidInput,CapacityError(message))}
impl ProducerStage{
    /// Only bounded stage admission exhaustion permits producer-window rotation.
    /// Source IO, corrupt witnesses and dependency policy errors never match.
    pub fn is_capacity_error(error:&io::Error)->bool{error.get_ref().is_some_and(|inner|inner.is::<CapacityError>())}
    /// Compares the actual owning store; this does not acquire or validate a root.
    pub fn same_store(&self,store:&Store)->bool{self.0.store.same_store(store)}
    /// Runtime identity comparison only; grants no ownership or HEAD proof.
    pub fn same_owner(&self,other:&Self)->bool{Arc::ptr_eq(&self.0,&other.0)}
    /// Collapse an actual leaf producer's complete payload closure into one
    /// immutable root owned by the receiving stage. Payload handles may keep
    /// this leaf stage alive; the receiver never imports its flat inventory.
    pub fn handoff_owned_group(&self,children:&[Key],receiver:&ProducerStage)->io::Result<Key>{
        if children.is_empty()||children.len()>128||!receiver.same_store(&self.0.store)||Arc::ptr_eq(&self.0,&receiver.0){return Err(io::Error::new(io::ErrorKind::InvalidInput,"owned payload group requires distinct same-store stages and1..128 children"));}
        let mut size=12usize;
        for child in children{
            let bytes=child.namespace.len().checked_add(child.name.len()).ok_or_else(||invalid_data("owned payload key overflow"))?;
            if bytes>16*1024{return Err(io::Error::new(io::ErrorKind::InvalidInput,"owned payload group key bound"));}
            size=size.checked_add(bytes).and_then(|n|n.checked_add(8)).ok_or_else(||invalid_data("owned payload group overflow"))?;
        }
        let peak=size.checked_mul(4).and_then(|n|n.checked_add(64*1024)).ok_or_else(||invalid_data("owned payload group scratch overflow"))?;
        let account=Arc::new(dm_work::retained_memory::AllocationAccount::default());
        let _lease=account.try_reserve(peak,METADATA).ok_or_else(||io::Error::new(io::ErrorKind::Unsupported,"owned payload group scratch pressure"))?;
        let mut unique=children.iter().collect::<Vec<_>>();unique.sort_unstable();unique.dedup();
        {let state=self.0.state.lock().map_err(|_|invalid_data("producer stage poisoned"))?;
            if state.members.iter().any(|key|unique.binary_search(&key).is_err()){return Err(io::Error::new(io::ErrorKind::InvalidInput,"owned payload group must cover complete leaf inventory"));}
        }
        let mut bytes=Vec::with_capacity(size);bytes.extend_from_slice(b"DMPGRP01");bytes.extend_from_slice(&(unique.len() as u32).to_le_bytes());
        for child in &unique{bytes.extend_from_slice(&(child.namespace.len() as u32).to_le_bytes());bytes.extend_from_slice(child.namespace.as_bytes());bytes.extend_from_slice(&(child.name.len() as u32).to_le_bytes());bytes.extend_from_slice(child.name.as_bytes());}
        let digest=format!("{:x}",Sha256::digest(&bytes));let key=Key::new("owned-payload-groups-v1",&digest);
        let child_keys=unique.into_iter().cloned().collect::<Vec<_>>();
        let dependencies=BTreeMap::from([(key.clone(),child_keys.clone())]);
        // Preadmit the worst case in which every bounded child is authored,
        // before cloning writer/source witnesses or encoding marker keys.
        let marker_charge=child_keys.iter().try_fold(64*1024usize,|sum,key|sum.checked_add((key.namespace.len()+key.name.len()).checked_mul(24)?).and_then(|n|n.checked_add(2048))).ok_or_else(||invalid_data("owned payload eligibility scratch overflow"))?;
        let _eligibility_lease=account.try_reserve(marker_charge,METADATA).ok_or_else(||io::Error::new(io::ErrorKind::Unsupported,"owned payload eligibility scratch pressure"))?;
        // Snapshot the actual leaf capability and its writer receipts without
        // holding both stage mutexes. Opposite-direction handoffs must not
        // create a leaf/receiver lock inversion. The live self keeps its roots
        // protected until the receiving transaction has completed.
        let (mut observed,written)={
            let state=self.0.state.lock().map_err(|_|invalid_data("producer stage poisoned"))?;
            if state.members.iter().any(|member|child_keys.binary_search(member).is_err())||child_keys.iter().any(|child|!state.members.contains(child)){
                return Err(io::Error::new(io::ErrorKind::InvalidInput,"owned payload group must equal complete leaf inventory"));
            }
            let mut observed=state.buckets.clone();observed.push(state.witness.clone());
            let written=state.written.iter().map(|(key,digest)|(key.clone(),*digest)).collect::<Vec<_>>();
            (observed,written)
        };
        // These are the same actual child HEADs the backend must accept when
        // installing the group edges. Authored children additionally match the
        // leaf's exact successful writer frontier before issuing eligibility.
        let child_heads=self.0.store.witness_many(&child_keys,2*1024*1024,None)?;
        if child_heads.len()!=child_keys.len()||child_heads.iter().zip(&child_keys).any(|(head,key)|head.key!=*key||head.value_digest.is_none()){
            return Err(invalid_data("owned payload group child source missing"));
        }
        for (key,digest) in &written{
            let index=child_keys.binary_search(key).map_err(|_|invalid_data("owned payload writer outside complete group"))?;
            if child_heads[index].value_digest.as_deref()!=Some(immutable_records::hex(digest.as_bytes()).as_str()){
                return Err(io::Error::new(io::ErrorKind::WouldBlock,"owned payload group child writer changed"));
            }
        }
        let mut changes=Vec::with_capacity(written.len()+1);
        changes.push(PreparedChange{key:key.clone(),payload:AuthenticatedPayload::borrowed(&bytes)});
        for (child,digest) in &written{
            let witness=ReadWitness{key:child.clone(),value_digest:Some(immutable_records::hex(digest.as_bytes()))};
            let payload=serde_json::to_vec(&witness).map_err(error)?;
            if payload.len()>64*1024{return Err(invalid_data("owned payload eligibility marker exceeds bound"));}
            changes.push(PreparedChange{key:root_ownership::marker(child)?,payload:AuthenticatedPayload::owned(payload)});
        }
        observed.extend(child_heads);
        // Specialized handoff: complete live leaf ownership plus these exact
        // witnesses authorizes children not already in the receiver inventory.
        // Keep write_named_borrowed's ordinary owned-child guard unchanged.
        // Group bytes/edges, receiving protection and actual child eligibility
        // are one atomic publication. The group itself remains in the receiver
        // writer frontier until that stage's eventual parent handoff.
        if receiver.commit_owned(&self.0.store,&changes,None,&dependencies,&[],std::slice::from_ref(&key),&observed,None)?!=Commit::Applied{
            return Err(io::Error::new(io::ErrorKind::WouldBlock,"owned payload group handoff conflicted"));
        }
        GROUP_HANDOFFS.fetch_add(1,Ordering::Relaxed);
        ELIGIBLE_ROOTS.fetch_add(written.len() as u64,Ordering::Relaxed);
        let mut state=self.0.state.lock().map_err(|_|invalid_data("producer stage poisoned"))?;
        for (key,digest) in written{
            if state.written.get(&key)==Some(&digest){state.written.remove(&key);state.written_bytes=state.written_bytes.saturating_sub(key.namespace.len()+key.name.len()+128);}
        }
        Ok(key)
    }
    /// Current flat ownership inventory size; no completeness or source proof.
    pub fn owned_member_count(&self)->usize{self.0.state.lock().unwrap_or_else(|e|e.into_inner()).members.len()}
    pub fn members(&self)->Vec<Key>{self.0.state.lock().unwrap_or_else(|e|e.into_inner()).members.iter().cloned().collect()}
    /// Producer assertion: actual written result members have complete child
    /// edges, and an Applied parent (or root pin) now owns the results. Only the
    /// exact successful writer frontier becomes eligible; carried roots retain
    /// their existing eligibility policy.
    /// This does not infer completeness from namespace names or age.
    pub fn mark_complete_packed_members(&self,cancel:Option<&AtomicBool>)->io::Result<()>{
        let mut state=self.0.state.lock().map_err(|_|invalid_data("producer stage poisoned"))?;
        while !state.written.is_empty(){
            let expected=state.written.iter().take(512).map(|(key,digest)|ReadWitness{key:key.clone(),value_digest:Some(crate::immutable_records::hex(digest.as_bytes()))}).collect::<Vec<_>>();
            // These are actual Applied writer receipts. The eligibility commit
            // compares their exact HEADs atomically; a preceding read snapshot
            // repeats that check without granting any additional authority.
            let mut metadata=0usize;
            for row in &expected{let encoded=row.key.encode()?;metadata=metadata.saturating_add(encoded.len()).saturating_add(row.key.namespace.len()).saturating_add(row.key.name.len());if metadata>2*1024*1024{return Err(io::Error::new(io::ErrorKind::InvalidInput,"witness metadata exceeds bound"));}}
            if !matches!(self.0.store.mark_retirable_roots(&expected,cancel)?,Commit::Applied){return Err(io::Error::new(io::ErrorKind::WouldBlock,"staged member eligibility conflicted"));}
            ELIGIBLE_ROOTS.fetch_add(expected.len() as u64,Ordering::Relaxed);
            for witness in expected{if state.written.remove(&witness.key).is_some(){state.written_bytes=state.written_bytes.saturating_sub(witness.key.namespace.len()+witness.key.name.len()+128);}}
        }Ok(())
    }
    /// Explicit mutable-selector policy for actual Applied owned members.
    /// Their complete child closure remains stage-owned, but these authored
    /// receipts must not assert immutable representation eligibility. This does
    /// not clear persisted eligibility; callers must migrate any wrongly marked
    /// selector namespace. Call before completion, without concurrent completion.
    pub fn keep_written_members_mutable(&self,keys:&[Key])->io::Result<()> {
        if keys.len()>1024{return Err(io::Error::new(io::ErrorKind::InvalidInput,"mutable selector window exceeds bounds"));}
        let mut state=self.0.state.lock().map_err(|_|invalid_data("producer stage poisoned"))?;
        if keys.iter().any(|key|!state.members.contains(key)){return Err(io::Error::new(io::ErrorKind::InvalidInput,"mutable selector is not an Applied owned member"));}
        for key in keys{if state.written.remove(key).is_some(){state.written_bytes=state.written_bytes.saturating_sub(key.namespace.len()+key.name.len()+128);}}
        Ok(())
    }
    pub fn owns(&self,key:&Key)->bool{self.0.state.lock().unwrap_or_else(|e|e.into_inner()).members.contains(key)}
    /// Retain observed existing roots without copying their payloads. The exact
    /// witnesses and ownership edges are checked in the same write transaction.
    pub fn retain_named(&self,roots:&[ReadWitness],cancel:Option<&AtomicBool>)->io::Result<Commit>{
        if roots.len()>1024||roots.iter().any(|root|root.value_digest.is_none()){return Err(io::Error::new(io::ErrorKind::InvalidInput,"producer root witness window exceeds bounds"));}
        let keys=roots.iter().map(|root|root.key.clone()).collect::<Vec<_>>();
        self.commit_owned(&self.0.store,&[],None,&BTreeMap::new(),&[],&keys,roots,cancel)
    }
    /// Compare source-owned exact heads and retain current matches in one write
    /// transaction. The mask is exposed only after ownership is Applied.
    pub(crate) fn retain_matching_named(&self,roots:&[(&ReadWitness,&ProducerStage)],cancel:Option<&AtomicBool>)->io::Result<Vec<bool>>{
        if roots.len()>256{return Err(io::Error::new(io::ErrorKind::InvalidInput,"matching ownership window exceeds bounds"));}
        if roots.is_empty(){return Ok(Vec::new());}
        let mut charge=roots.len().saturating_mul(256);
        for(witness,source)in roots{charge=charge.saturating_add(witness.key.namespace.len().saturating_add(witness.key.name.len()).saturating_mul(4)).saturating_add(witness.value_digest.as_ref().map_or(0,String::len));if charge>1024*1024{return Err(io::Error::new(io::ErrorKind::InvalidInput,"matching ownership metadata exceeds bounds"));}if witness.value_digest.is_none()||!source.same_store(&self.0.store)||!source.owns(&witness.key){return Err(io::Error::new(io::ErrorKind::InvalidInput,"matching ownership requires live source-owned roots"));}}
        let keys=roots.iter().map(|(witness,_)|witness.key.clone()).collect::<Vec<_>>();
        let mut state=self.0.state.lock().map_err(|_|invalid_data("producer stage poisoned"))?;
        let(mask,delta)=self.0.store.session.transaction(&self.0.store,cancel,|tx|{
            let current=crate::immutable_records::witness_write_transaction(tx,&keys,1024*1024,MAX_RECORD,cancel)?;
            let mask=current.iter().zip(roots).map(|(actual,(expected,_))|actual==*expected).collect::<Vec<_>>();
            let matched=current.into_iter().zip(&mask).filter_map(|(row,accepted)|accepted.then_some(row)).collect::<Vec<_>>();
            let members=matched.iter().map(|row|row.key.clone()).collect::<Vec<_>>();
            // Exact current heads are validated while both source stages and
            // target ownership remain live. Existing ownership needs no write;
            // dropping this transaction also handles an all-false mask.
            if members.iter().all(|key|state.members.contains(key)){
                if cancel.is_some_and(|flag|flag.load(Ordering::Relaxed)){return Err(io::Error::new(io::ErrorKind::Interrupted,"store publication cancelled"));}
                return Ok((Commit::Conflict,(mask,None),0));
            }
            // Matched heads were checked in this exact write transaction; only
            // the accepted stage/group witnesses still need publication checks.
            let(result,delta)=self.commit_owned_transaction(&self.0.store,&[],None,&BTreeMap::new(),&[],&members,&[],cancel,&state,Some(tx))?;
            if !matches!(result,Commit::Applied){return Err(io::Error::new(io::ErrorKind::WouldBlock,"matching ownership publication conflicted"));}
            let bytes=delta.as_ref().map_or(0,|delta|delta.publication_bytes);
            Ok((Commit::Applied,(mask,delta),bytes))
        })?;
        if let Some(delta)=delta{delta.apply(&mut state);}Ok(mask)
    }
    /// Publish bounded raw named results and their ownership in one transaction.
    /// Reused children must first be acquired with retain_named while their
    /// previous reader root is pinned; this never guesses child existence.
    pub fn write_named_owned(&self,changes:&[Change],dependencies:&BTreeMap<Key,Vec<Key>>,cancel:Option<&AtomicBool>)->io::Result<Commit>{
        if changes.len()>1024{return Err(io::Error::new(io::ErrorKind::InvalidInput,"named producer row window exceeds bounds"));}
        let rows=changes.iter().map(|change|match change {
            Change::Put(key,bytes)=>Ok((key,bytes.as_slice())),
            Change::Delete(_)=>Err(io::Error::new(io::ErrorKind::InvalidInput,"named producer publication requires puts")),
        }).collect::<io::Result<Vec<_>>>()?;
        self.write_named_borrowed(&rows,dependencies,cancel)
    }
    /// Same bounded publication path, borrowing immutable producer payloads.
    /// The transaction completes while the caller's source lease is live.
    pub fn write_named_borrowed(&self,rows:&[(&Key,&[u8])],dependencies:&BTreeMap<Key,Vec<Key>>,cancel:Option<&AtomicBool>)->io::Result<Commit>{
        if rows.len()>1024{return Err(io::Error::new(io::ErrorKind::InvalidInput,"named producer row window exceeds bounds"));}
        let mut keys=std::collections::BTreeSet::new();let mut bytes=0usize;
        let key_size=|key:&Key|->io::Result<usize>{
            let size=key.namespace.len().saturating_add(key.name.len());
            if size>16*1024{return Err(io::Error::new(io::ErrorKind::InvalidInput,"named producer key exceeds bounds"));}Ok(size+128)
        };
        for &(key,value) in rows {
            if key.namespace==NAMESPACE||!keys.insert(key.clone()){return Err(io::Error::new(io::ErrorKind::InvalidInput,"named producer key is reserved or duplicated"));}
            bytes=bytes.saturating_add(value.len()).saturating_add(key_size(key)?);
            if bytes>8*1024*1024{return Err(io::Error::new(io::ErrorKind::InvalidInput,"named producer payload window exceeds bounds"));}
        }
        let mut edge_bytes=0usize;
        {
            let state=self.0.state.lock().map_err(|_|invalid_data("producer stage poisoned"))?;
            for(key,children)in dependencies {
                if !keys.contains(key)||children.len()>1024{return Err(io::Error::new(io::ErrorKind::InvalidInput,"named producer dependency source/fanout invalid"));}
                edge_bytes=edge_bytes.saturating_add(key_size(key)?);
                for child in children {
                    edge_bytes=edge_bytes.saturating_add(key_size(child)?);
                    if !keys.contains(child)&&!state.members.contains(child){return Err(io::Error::new(io::ErrorKind::InvalidInput,"named producer child is not owned"));}
                }
                if edge_bytes>8*1024*1024{return Err(io::Error::new(io::ErrorKind::InvalidInput,"named producer dependency window exceeds bounds"));}
            }
        }
        let prepared=rows.iter().map(|&(key,bytes)|PreparedChange{key:key.clone(),payload:AuthenticatedPayload::borrowed(bytes)}).collect::<Vec<_>>();
        self.commit_owned(&self.0.store,&prepared,None,dependencies,&[],&keys.into_iter().collect::<Vec<_>>(),&[],cancel)
    }
    pub fn retained_bytes(&self)->usize{let state=self.0.state.lock().unwrap_or_else(|e|e.into_inner());state.bytes+state.written_bytes+state.ordered.capacity()*std::mem::size_of::<Key>()+std::mem::size_of::<Stage>()+4096+self.0.lifetime.retained_bytes()+state.buckets.capacity()*std::mem::size_of::<ReadWitness>()+state.buckets.iter().map(|row|row.key.namespace.capacity()+row.key.name.capacity()+row.value_digest.as_ref().map_or(0,String::capacity)).sum::<usize>()}
    pub(super) fn commit_packed(&self,store:&Store,changes:&[PreparedChange],namespace:&str,dependencies:&BTreeMap<Key,Vec<Key>>,admissions:&[dependency_gc::PackedAdmission],members:&[Key],cancel:Option<&AtomicBool>)->io::Result<Commit>{
        self.commit_owned(store,changes,Some(namespace),dependencies,admissions,members,&[],cancel)
    }
    fn commit_owned(&self,store:&Store,changes:&[PreparedChange],namespace:Option<&str>,dependencies:&BTreeMap<Key,Vec<Key>>,admissions:&[dependency_gc::PackedAdmission],members:&[Key],observed:&[ReadWitness],cancel:Option<&AtomicBool>)->io::Result<Commit>{
        let mut state=self.0.state.lock().map_err(|_|invalid_data("producer stage poisoned"))?;
        if changes.is_empty()&&dependencies.is_empty()&&admissions.is_empty()&&members.iter().all(|key|state.members.contains(key)){
            // Ownership is already present. Still authenticate the same exact
            // source/stage HEAD witnesses under the ordinary write snapshot,
            // but abort that unchanged snapshot instead of advancing redb's
            // transaction/allocator history and the checkpoint commit counter.
            // Internal Conflict is the Session abort instruction; the returned
            // public result remains the validated Applied/Conflict outcome.
            return store.session.transaction(store,cancel,|tx|{
                let (result,_delta)=self.commit_owned_transaction(store,changes,namespace,dependencies,admissions,members,observed,cancel,&state,Some(tx))?;
                if cancel.is_some_and(|flag|flag.load(Ordering::Relaxed)){return Err(io::Error::new(io::ErrorKind::Interrupted,"store publication cancelled"));}
                Ok((Commit::Conflict,result,0))
            });
        }
        let(result,delta)=self.commit_owned_transaction(store,changes,namespace,dependencies,admissions,members,observed,cancel,&state,None)?;
        if let Some(delta)=delta{delta.apply(&mut state);}Ok(result)
    }
    fn commit_owned_transaction(&self,store:&Store,changes:&[PreparedChange],namespace:Option<&str>,dependencies:&BTreeMap<Key,Vec<Key>>,admissions:&[dependency_gc::PackedAdmission],members:&[Key],observed:&[ReadWitness],cancel:Option<&AtomicBool>,state:&State,transaction:Option<&redb::WriteTransaction>)->io::Result<(Commit,Option<OwnershipDelta>)>{
        if self.0.store.path!=store.path{return Err(io::Error::new(io::ErrorKind::InvalidInput,"producer stage belongs to another store"));}
        // Membership is authoritative in the set; append order is stage-local
        // ownership layout only. New children never reshuffle accepted groups.
        let mut additions=std::collections::BTreeSet::new();let mut bytes=state.bytes;
        for key in members{if !state.members.contains(key)&&!additions.contains(key){
            let next_bytes=bytes.saturating_add((key.namespace.len()+key.name.len()).saturating_mul(2)+320);
            if state.members.len().saturating_add(additions.len())>=MEMBERS||next_bytes.saturating_add(state.written_bytes)>METADATA{return Err(capacity_error("producer stage ownership exceeds bounds"));}
            additions.insert(key.clone());bytes=next_bytes;
        }}
        if state.members.len().saturating_add(additions.len())>MEMBERS||bytes>METADATA{return Err(capacity_error("producer stage ownership exceeds bounds"));}
        let additions=additions.into_iter().collect::<Vec<_>>();
        // Only actual result-member writes issue eligibility receipts. Carried
        // and snapshot-admitted members preserve their previous lifecycle policy.
        let mut written=Vec::new();let mut written_bytes=state.written_bytes;
        for change in changes{if state.members.contains(&change.key)||additions.binary_search(&change.key).is_ok(){
            if !state.written.contains_key(&change.key){written_bytes=written_bytes.saturating_add(change.key.namespace.len()+change.key.name.len()+128);}
            if bytes.saturating_add(written_bytes)>METADATA{return Err(capacity_error("producer writer frontier exceeds bounds"));}
            written.push((change.key.clone(),change.payload.identity()));
        }}

        let mut bucket_changes=Vec::new();let mut changed_witnesses=Vec::new();let mut bucket_witnesses=Vec::new();let mut edges=dependencies.clone();
        if !additions.is_empty(){
            let start=state.ordered.len()/BUCKET;let suffix_start=start*BUCKET;
            let suffix=state.ordered[suffix_start..].iter().chain(additions.iter()).collect::<Vec<_>>();
            for(offset,group)in suffix.chunks(BUCKET).enumerate(){
                let ordinal=start+offset;let key=Key::new(NAMESPACE,format!("{}/group:{ordinal:04x}",state.witness.key.name));
                changed_witnesses.push(state.buckets.get(ordinal).cloned().unwrap_or_else(||ReadWitness{key:key.clone(),value_digest:None}));
                let payload=serde_json::to_vec(group).map_err(error)?;
                let witness=ReadWitness{key:key.clone(),value_digest:Some(format!("{:x}",Sha256::digest(&payload)))};
                bucket_witnesses.push((ordinal,witness));
                edges.insert(key.clone(),group.iter().map(|key|(*key).clone()).collect());
                bucket_changes.push(PreparedChange{key,payload:AuthenticatedPayload::owned(payload)});
            }
        }
        // The root addresses stable bucket keys. Updating an existing tail's
        // payload/edges atomically needs its exact witness, not an identical
        // rewrite of every bucket address in the root directory.
        let directory_changed=bucket_witnesses.last().is_some_and(|(ordinal,_)|*ordinal>=state.buckets.len());
        let bucket_keys=if directory_changed{state.buckets.iter().map(|witness|witness.key.clone()).chain(bucket_witnesses.iter().filter(|(ordinal,_)|*ordinal>=state.buckets.len()).map(|(_,witness)|witness.key.clone())).collect::<Vec<_>>()}else{Vec::new()};
        let payload=if directory_changed{serde_json::to_vec(&bucket_keys).map_err(error)?}else{Vec::new()};
        if payload.len()>METADATA{return Err(io::Error::new(io::ErrorKind::InvalidInput,"producer stage payload exceeds bounds"));}
        let owner=PreparedChange{key:state.witness.key.clone(),payload:AuthenticatedPayload::borrowed(&payload)};
        // Register only newly authored temporary roots, in the very same
        // transaction as their ownership edges. Existing tail updates need no
        // registry rewrite: abandonment is certified by the held OS lock.
        let mut protection_keys=bucket_witnesses.iter().filter(|(ordinal,_)|*ordinal>=state.buckets.len()).map(|(_,w)|w.key.clone()).collect::<Vec<_>>();
        if state.witness.value_digest.is_none()&&directory_changed{protection_keys.push(state.witness.key.clone());}
        let registrations=self.0.lifetime.registrations(&protection_keys)?;
        let registry_changes=registrations.iter().map(|r|match &r.change{Change::Put(key,payload)=>PreparedChange{key:key.clone(),payload:AuthenticatedPayload::borrowed(payload)},_=>unreachable!()}).collect::<Vec<_>>();
        let mut publication=changes.iter().map(|change|PublicationChange::Prepared(&change.key,&change.payload)).collect::<Vec<_>>();
        publication.extend(registry_changes.iter().map(|change|PublicationChange::Prepared(&change.key,&change.payload)));
        publication.extend(bucket_changes.iter().map(|change|PublicationChange::Prepared(&change.key,&change.payload)));
        if directory_changed{publication.push(PublicationChange::Prepared(&owner.key,&owner.payload));edges.insert(owner.key.clone(),bucket_keys);}
        let mut witnesses=Vec::with_capacity(bucket_changes.len()+1+observed.len());witnesses.push(state.witness.clone());witnesses.extend_from_slice(observed);
        witnesses.extend(changed_witnesses);witnesses.extend(registrations.iter().map(|row|row.absent.clone()));
        // Conservative logical encoded accounting includes payload envelopes,
        // named keys, complete dependency rows and transaction witnesses. This
        // controls checkpoint cadence, not resident-memory admission.
        let publication_bytes=if transaction.is_some(){publication.iter().fold(0usize,|sum,row|sum.saturating_add(row.key().namespace.len()).saturating_add(row.key().name.len()).saturating_add(row.payload().map_or(0,<[u8]>::len)).saturating_add(128))
            .saturating_add(edges.iter().fold(0usize,|sum,(key,children)|sum.saturating_add(key.namespace.len()).saturating_add(key.name.len()).saturating_add(128).saturating_add(children.iter().fold(0usize,|sum,key|sum.saturating_add(key.namespace.len()).saturating_add(key.name.len()).saturating_add(128)))))
            .saturating_add(witnesses.iter().fold(0usize,|sum,row|sum.saturating_add(row.key.namespace.len()).saturating_add(row.key.name.len()).saturating_add(128)))}else{0};
        let result=store.commit_admitted_publication_transaction(&witnesses,&publication,cancel,65_300,namespace,Some(&edges),None,admissions,transaction)?;
        let delta=matches!(result,Commit::Applied).then(||OwnershipDelta{publication_bytes,reserialized:if additions.is_empty(){0}else{state.ordered.len()%BUCKET},witness_digest:directory_changed.then(||format!("{:x}",Sha256::digest(&payload))),buckets:bucket_witnesses,additions,bytes,written,written_bytes});
        Ok((result,delta))
    }
}
impl Drop for Stage{fn drop(&mut self){let state=self.state.get_mut().unwrap_or_else(|e|e.into_inner());if state.witness.value_digest.is_none(){return;}let mut witnesses=state.buckets.clone();witnesses.push(state.witness.clone());let mut changes=witnesses.iter().map(|witness|Change::Delete(witness.key.clone())).collect::<Vec<_>>();let roots=witnesses.iter().map(|w|w.key.clone()).collect::<Vec<_>>();let registrations=match self.lifetime.registrations(&roots){Ok(rows)=>rows,Err(error)=>{eprintln!("DM_STORE producer protection cleanup retained: {error}");return;}};for row in &registrations{changes.push(Change::Delete(row.issued.key.clone()));witnesses.push(row.issued.clone());}match self.store.commit(&witnesses,&changes,None){Ok(Commit::Applied)=>{},result=>eprintln!("DM_STORE producer stage retained protection: root={:?} result={result:?}",state.witness.key)}}}
impl Store{
    pub fn begin_producer_stage(&self,cancel:Option<&AtomicBool>)->io::Result<ProducerStage>{
        if cancel.is_some_and(|flag|flag.load(Ordering::Relaxed)){return Err(io::Error::new(io::ErrorKind::Interrupted,"producer stage creation cancelled"));}
        let serial=NEXT.fetch_update(Ordering::Relaxed,Ordering::Relaxed,|value|value.checked_add(1)).map_err(|_|invalid_data("producer stage issuer exhausted"))?;
        let time=std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_err(error)?.as_nanos();
        let key=Key::new(NAMESPACE,format!("{}:{time:032x}:{serial:016x}",std::process::id()));
        // No payload exists before the first publication. Its absent-root witness
        // creates ownership atomically with the actual members and child edges.
        // Failed/unused stages therefore need neither an empty-root transaction
        // nor a retirement transaction; no published source is left unowned.
        let witness=ReadWitness{key,value_digest:None};
        let lifetime=crate::protection_registry::ProtectionLifetime::for_store(self)?;
        Ok(ProducerStage(Arc::new(Stage{store:self.clone(),lifetime,state:Mutex::new(State{witness,buckets:Vec::new(),members:Default::default(),ordered:Vec::new(),written:Default::default(),written_bytes:0,bytes:0})})))
    }
}
