//! Transactional lazy-reader ownership. Pins are persistent named graph roots;
//! Exact OS-held lifetime registrations allow abandoned pins to be reclaimed.
use super::*;
use std::sync::Arc;
pub(super) const PIN_NAMESPACE:&str="reader-root-pins-v1";
pub(super) const ELIGIBLE:&str="retirable-named-roots-v1";
#[derive(Clone,Debug)]
pub struct RootPin(Arc<Pin>);
#[derive(Debug)]
struct Pin{store:Store,source:ReadWitness,_release:Arc<PinRelease>}
struct PinRelease{store:Store,witnesses:Vec<ReadWitness>,registrations:Vec<ReadWitness>,lifetime:Arc<crate::protection_registry::ProtectionLifetime>}
impl std::fmt::Debug for PinRelease{fn fmt(&self,f:&mut std::fmt::Formatter<'_>)->std::fmt::Result{f.debug_struct("PinRelease").field("witnesses",&self.witnesses).field("registrations",&self.registrations).finish_non_exhaustive()}}
impl RootPin{
 pub fn root(&self)->&Key{&self.0.source.key}
 pub(crate) fn matches_source(&self,store:&Store,source:&ReadWitness)->bool{self.0.store.same_store(store)&&self.0.source==*source}
 /// Canonical store location for explicit cross-store lifetime handoffs only.
 pub fn database_path(&self)->&std::path::Path{self.0.store.database_path()}
 pub fn cache_factory(&self)->crate::CacheStoreFactory{self.0.store.cache_factory()}
 /// Conservative inclusive metadata charge; clones share one backing owner.
 pub fn retained_bytes(&self)->usize{std::mem::size_of::<Pin>()+4096+self.0.source.key.namespace.capacity()+self.0.source.key.name.capacity()+self.0.source.value_digest.as_ref().map_or(0,String::capacity)+self.0._release.witnesses.iter().chain(&self.0._release.registrations).map(|row|row.key.namespace.capacity()+row.key.name.capacity()+row.value_digest.as_ref().map_or(0,String::capacity)+std::mem::size_of::<ReadWitness>()).sum::<usize>()+self.0._release.lifetime.retained_bytes()}
}
impl Drop for PinRelease{fn drop(&mut self){let witnesses=self.witnesses.iter().chain(&self.registrations).cloned().collect::<Vec<_>>();let changes=witnesses.iter().map(|row|Change::Delete(row.key.clone())).collect::<Vec<_>>();match self.store.commit(&witnesses,&changes,None){Ok(Commit::Applied)=>{},result=>eprintln!("DM_STORE root pin window retained protection: roots={} result={result:?}",self.witnesses.len())}}}
#[derive(Default,Debug)]
pub struct RootRetirementStats{pub scanned:usize,pub metadata_bytes:usize,pub complete_pass:bool,pub deleted:usize,pub protected:usize,pub conflicts:usize,pub absent:usize}
pub(super) fn marker(key:&Key)->io::Result<Key>{Ok(Key::new(ELIGIBLE,format!("{:x}",Sha256::digest(key.encode()?.as_bytes()))))}
fn present(witness:&ReadWitness)->io::Result<()>{if witness.value_digest.as_ref().is_none_or(|digest|digest.len()!=64||!digest.bytes().all(|b|b.is_ascii_hexdigit())){return Err(io::Error::new(io::ErrorKind::InvalidInput,"ownership requires a present authenticated named witness"));}Ok(())}
impl Store{
    /// Acquire an exact immutable head, not a mutable producer selector. A changed
    /// head conflicts; callers must reacquire their producer descriptor. While
    /// pinned, the store rejects content or dependency changes to this key.
    pub fn pin_named_root(&self,root:&ReadWitness,cancel:Option<&AtomicBool>)->io::Result<RootPin>{
        self.pin_named_roots(std::slice::from_ref(root),cancel)?.pop().ok_or_else(||invalid_data("reader pin missing"))
    }
    /// Acquire a bounded immutable-root window atomically. All returned handles
    /// share one release owner: the complete window remains pinned until its last
    /// handle drops, then all exact pin rows retire in one durable transaction.
    pub fn pin_named_roots(&self,roots:&[ReadWitness],cancel:Option<&AtomicBool>)->io::Result<Vec<RootPin>>{
        if roots.len()>64{return Err(io::Error::new(io::ErrorKind::InvalidInput,"reader pin window exceeds64"));}
        if roots.is_empty(){return Ok(Vec::new());}
        let lifetime=crate::protection_registry::ProtectionLifetime::for_store(self)?;
        let mut payloads=Vec::with_capacity(roots.len());let mut bytes=0usize;
        for root in roots{present(root)?;let estimate=root.key.namespace.len().saturating_add(root.key.name.len()).saturating_mul(48).saturating_add(2048);if bytes.saturating_add(estimate)>4*1024*1024{return Err(io::Error::new(io::ErrorKind::InvalidInput,"reader pin metadata exceeds window"));}let payload=serde_json::to_vec(root).map_err(error)?;bytes=bytes.saturating_add(payload.len()*8+1024);if payload.len()>64*1024||bytes>4*1024*1024{return Err(io::Error::new(io::ErrorKind::InvalidInput,"reader pin metadata exceeds window"));}payloads.push(payload);}
        let counter=Key::new(PIN_NAMESPACE,"counter");
        for _ in 0..32{
            let state=self.read_many_bounded(std::slice::from_ref(&counter),8,8+32,cancel)?;
            let current=match state.values[0].as_deref(){None=>0,Some(bytes)=>u64::from_le_bytes(bytes.try_into().map_err(|_|invalid_data("invalid reader pin counter"))?)};
            let next=current.checked_add(roots.len()as u64).ok_or_else(||invalid_data("reader pin counter exhausted"))?;
            let mut witnesses=state.witnesses;witnesses.extend_from_slice(roots);
            let mut changes=vec![Change::Put(counter.clone(),next.to_le_bytes().to_vec())];let mut dependencies=BTreeMap::new();let mut issued=Vec::with_capacity(roots.len());
            for(index,(root,payload))in roots.iter().zip(&payloads).enumerate(){let key=Key::new(PIN_NAMESPACE,format!("pin:{:016x}",current+index as u64+1));witnesses.push(ReadWitness{key:key.clone(),value_digest:None});dependencies.insert(key.clone(),vec![root.key.clone()]);changes.push(Change::Put(key.clone(),payload.clone()));issued.push(ReadWitness{key,value_digest:Some(format!("{:x}",Sha256::digest(payload)))});}
            let pin_keys=issued.iter().map(|row|row.key.clone()).collect::<Vec<_>>();
            let registrations=lifetime.registrations(&pin_keys)?;let mut registered=Vec::with_capacity(registrations.len());let mut registration_scratch=Vec::with_capacity(registrations.len());let mut registration_bytes=0usize;
            for registration in registrations{
                registration_bytes=registration_bytes.saturating_add(registration.issued.key.namespace.len()+registration.issued.key.name.len()+512);
                if bytes.saturating_add(registration_bytes)>4*1024*1024{return Err(io::Error::new(io::ErrorKind::InvalidInput,"reader pin registration metadata exceeds window"));}
                registration_scratch.push(registration.scratch);witnesses.push(registration.absent);changes.push(registration.change);registered.push(registration.issued);
            }
            if matches!(self.commit_with_dependencies(&witnesses,&changes,&dependencies,cancel)?,Commit::Applied){let release=Arc::new(PinRelease{store:self.clone(),witnesses:issued,registrations:registered,lifetime:lifetime.clone()});return Ok(roots.iter().map(|root|RootPin(Arc::new(Pin{store:self.clone(),source:root.clone(),_release:release.clone()}))).collect());}
            if matches!(self.commit(roots,&[],cancel)?,Commit::Conflict){return Err(io::Error::new(io::ErrorKind::WouldBlock,"reader roots changed during pin acquisition"));}
        }
        Err(io::Error::new(io::ErrorKind::WouldBlock,"reader pin counter publication conflicted"))
    }
    /// Explicit producer assertion that this immutable node has complete recorded
    /// child edges and may retire after all owners/readers release it. Legacy roots
    /// must never be registered without that migration proof.
    pub fn mark_retirable_root(&self,root:&ReadWitness,cancel:Option<&AtomicBool>)->io::Result<Commit>{
        self.mark_retirable_roots(std::slice::from_ref(root),cancel)
    }
    /// One bounded transaction records a complete immutable-node window.
    pub fn mark_retirable_roots(&self,roots:&[ReadWitness],cancel:Option<&AtomicBool>)->io::Result<Commit>{
        if roots.len()>1024{return Err(io::Error::new(io::ErrorKind::InvalidInput,"eligibility window exceeds1024"));}
        let mut changes=Vec::with_capacity(roots.len());let mut bytes=0usize;
        for root in roots{
            present(root)?;let payload=serde_json::to_vec(root).map_err(error)?;bytes=bytes.saturating_add(payload.len());
            if payload.len()>64*1024||bytes>8*1024*1024{return Err(io::Error::new(io::ErrorKind::InvalidInput,"eligibility metadata exceeds window"));}
            changes.push(Change::Put(marker(&root.key)?,payload));
        }
        self.commit(roots,&changes,cancel)
    }
    /// Demand-bounded retirement; no namespace guesses. Exact witnessed head and
    /// marker deletes plus zero incoming-edge checks are in one write transaction.
    pub fn collect_retirable_roots(&self,keys:&[Key],cancel:Option<&AtomicBool>)->io::Result<RootRetirementStats>{
        self.collect_retirable_roots_until(keys,cancel,None)
    }
    pub(super) fn collect_retirable_roots_until(&self,keys:&[Key],cancel:Option<&AtomicBool>,deadline:Option<Instant>)->io::Result<RootRetirementStats>{
        if keys.len()>1024{return Err(io::Error::new(io::ErrorKind::InvalidInput,"retirement window exceeds1024"));}
        let markers=keys.iter().map(marker).collect::<io::Result<Vec<_>>>()?;
        let rows=self.read_many_bounded(&markers,64*1024,8*1024*1024,cancel)?;let mut stats=RootRetirementStats::default();
        for (i,key) in keys.iter().enumerate(){
            if deadline.is_some_and(|end|Instant::now()>=end){break;}
            let Some(bytes)=rows.values[i].as_ref() else{stats.absent+=1;continue};
            let root:ReadWitness=serde_json::from_slice(bytes).map_err(error)?;present(&root)?;
            if root.key!=*key{return Err(invalid_data("retirement marker key mismatch"));}
            match self.commit(&[root,rows.witnesses[i].clone()],&[Change::Delete(key.clone()),Change::Delete(markers[i].clone())],cancel){
                Ok(Commit::Applied)=>stats.deleted+=1,Ok(Commit::Conflict)=>stats.conflicts+=1,
                Err(e) if e.kind()==io::ErrorKind::WouldBlock=>stats.protected+=1,Err(e)=>return Err(e),
            }
        }Ok(stats)
    }
}
