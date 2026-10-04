//! Transactional publication ownership. A stage protects newly published and
//! reused immutable locators until a complete consumer root owns their DAG.
//! Process crashes retain the stage conservatively; time never grants validity.
use super::*;
use std::sync::{Arc,Mutex,atomic::AtomicU64};
const NAMESPACE:&str="producer-stage-roots-v1";
const MEMBERS:usize=8192;
const METADATA:usize=8*1024*1024;
static NEXT:AtomicU64=AtomicU64::new(1);
#[derive(Clone,Debug)]
pub struct ProducerStage(Arc<Stage>);
#[derive(Debug)]
struct Stage{store:Store,state:Mutex<State>}
#[derive(Debug)]
struct State{witness:ReadWitness,buckets:Vec<ReadWitness>,members:std::collections::BTreeSet<Key>,bytes:usize}
impl ProducerStage{
    pub(crate) fn same_store(&self,store:&Store)->bool{self.0.store.same_store(store)}
    pub fn members(&self)->Vec<Key>{self.0.state.lock().unwrap_or_else(|e|e.into_inner()).members.iter().cloned().collect()}
    /// Producer assertion: every retained member is an immutable packed locator
    /// with complete child edges, and an Applied parent (or root pin) now owns
    /// the result. Mark exact heads eligible before this stage is released.
    /// This does not infer completeness from namespace names or age.
    pub fn mark_complete_packed_members(&self,cancel:Option<&AtomicBool>)->io::Result<()>{
        for group in self.members().chunks(512){
            let observed=self.0.store.read_many_bounded(group,4096,2*1024*1024,cancel)?;
            if observed.values.iter().any(Option::is_none){return Err(invalid_data("staged packed member disappeared"));}
            if !matches!(self.0.store.mark_retirable_roots(&observed.witnesses,cancel)?,Commit::Applied){return Err(io::Error::new(io::ErrorKind::WouldBlock,"staged member eligibility conflicted"));}
        }Ok(())
    }
    pub fn owns(&self,key:&Key)->bool{self.0.state.lock().unwrap_or_else(|e|e.into_inner()).members.contains(key)}
    /// Retain observed existing roots without copying their payloads. The exact
    /// witnesses and ownership edges are checked in the same write transaction.
    pub fn retain_named(&self,roots:&[ReadWitness],cancel:Option<&AtomicBool>)->io::Result<Commit>{
        if roots.len()>1024||roots.iter().any(|root|root.value_digest.is_none()){return Err(io::Error::new(io::ErrorKind::InvalidInput,"producer root witness window exceeds bounds"));}
        let keys=roots.iter().map(|root|root.key.clone()).collect::<Vec<_>>();
        self.commit_owned(&self.0.store,&[],None,&BTreeMap::new(),&[],&keys,roots,cancel)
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
    pub fn retained_bytes(&self)->usize{let state=self.0.state.lock().unwrap_or_else(|e|e.into_inner());state.bytes+std::mem::size_of::<Stage>()+4096+state.buckets.capacity()*std::mem::size_of::<ReadWitness>()+state.buckets.iter().map(|row|row.key.namespace.capacity()+row.key.name.capacity()+row.value_digest.as_ref().map_or(0,String::capacity)).sum::<usize>()}
    pub(super) fn commit_packed(&self,store:&Store,changes:&[PreparedChange],namespace:&str,dependencies:&BTreeMap<Key,Vec<Key>>,admissions:&[dependency_gc::PackedAdmission],members:&[Key],cancel:Option<&AtomicBool>)->io::Result<Commit>{
        self.commit_owned(store,changes,Some(namespace),dependencies,admissions,members,&[],cancel)
    }
    fn commit_owned(&self,store:&Store,changes:&[PreparedChange],namespace:Option<&str>,dependencies:&BTreeMap<Key,Vec<Key>>,admissions:&[dependency_gc::PackedAdmission],members:&[Key],observed:&[ReadWitness],cancel:Option<&AtomicBool>)->io::Result<Commit>{
        if self.0.store.path!=store.path{return Err(io::Error::new(io::ErrorKind::InvalidInput,"producer stage belongs to another store"));}
        let mut state=self.0.state.lock().map_err(|_|invalid_data("producer stage poisoned"))?;
        let mut next=state.members.clone();let mut bytes=state.bytes;
        for key in members{if next.insert(key.clone()){bytes=bytes.saturating_add(key.namespace.len()+key.name.len()+256);}}
        if next.len()>MEMBERS||bytes>METADATA{return Err(io::Error::new(io::ErrorKind::InvalidInput,"producer stage ownership exceeds bounds"));}
        // Stage roots obey the same bounded fanout as every other DAG node.
        // Dense ownership pages are mutable only inside this unique stage.
        let members=next.iter().cloned().collect::<Vec<_>>();let mut bucket_changes=Vec::new();let mut bucket_witnesses=Vec::new();let mut edges=dependencies.clone();
        for (ordinal,group) in members.chunks(512).enumerate(){
            let key=Key::new(NAMESPACE,format!("{}/group:{ordinal:04x}",state.witness.key.name));let bytes=serde_json::to_vec(group).map_err(error)?;
            bucket_witnesses.push(ReadWitness{key:key.clone(),value_digest:Some(format!("{:x}",Sha256::digest(&bytes)))});
            edges.insert(key.clone(),group.to_vec());bucket_changes.push(PreparedChange{key,payload:AuthenticatedPayload::owned(bytes)});
        }
        let bucket_keys=bucket_witnesses.iter().map(|witness|witness.key.clone()).collect::<Vec<_>>();
        let payload=serde_json::to_vec(&bucket_keys).map_err(error)?;
        if payload.len()>METADATA{return Err(io::Error::new(io::ErrorKind::InvalidInput,"producer stage payload exceeds bounds"));}
        let owner=PreparedChange{key:state.witness.key.clone(),payload:AuthenticatedPayload::owned(payload.clone())};
        let mut publication=changes.iter().map(|change|PublicationChange::Prepared(&change.key,&change.payload)).collect::<Vec<_>>();
        publication.extend(bucket_changes.iter().map(|change|PublicationChange::Prepared(&change.key,&change.payload)));
        publication.push(PublicationChange::Prepared(&owner.key,&owner.payload));
        edges.insert(owner.key.clone(),bucket_keys);
        let mut witnesses=Vec::with_capacity(bucket_witnesses.len()+1);witnesses.push(state.witness.clone());
        witnesses.extend_from_slice(observed);
        for (ordinal,new) in bucket_witnesses.iter().enumerate(){witnesses.push(state.buckets.get(ordinal).cloned().unwrap_or_else(||ReadWitness{key:new.key.clone(),value_digest:None}));}
        let result=store.commit_admitted_publication(&witnesses,&publication,cancel,65_042,namespace,Some(&edges),None,admissions)?;
        if matches!(result,Commit::Applied){state.witness.value_digest=Some(format!("{:x}",Sha256::digest(&payload)));state.buckets=bucket_witnesses;state.members=next;state.bytes=bytes;}
        Ok(result)
    }
}
impl Drop for Stage{fn drop(&mut self){let state=self.state.get_mut().unwrap_or_else(|e|e.into_inner());let mut witnesses=state.buckets.clone();witnesses.push(state.witness.clone());let changes=witnesses.iter().map(|witness|Change::Delete(witness.key.clone())).collect::<Vec<_>>();match self.store.commit(&witnesses,&changes,None){Ok(Commit::Applied)=>{},result=>eprintln!("DM_STORE producer stage retained protection: root={:?} result={result:?}",state.witness.key)}}}
impl Store{
    pub fn begin_producer_stage(&self,cancel:Option<&AtomicBool>)->io::Result<ProducerStage>{
        for _ in 0..32{
            let serial=NEXT.fetch_update(Ordering::Relaxed,Ordering::Relaxed,|value|value.checked_add(1)).map_err(|_|invalid_data("producer stage issuer exhausted"))?;
            let time=std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_err(error)?.as_nanos();
            let key=Key::new(NAMESPACE,format!("{}:{time:032x}:{serial:016x}",std::process::id()));let payload=b"[]".to_vec();
            let witness=ReadWitness{key:key.clone(),value_digest:None};let edges=BTreeMap::from([(key.clone(),Vec::new())]);
            if matches!(self.commit_with_dependencies(std::slice::from_ref(&witness),&[Change::Put(key.clone(),payload.clone())],&edges,cancel)?,Commit::Applied){
                let witness=ReadWitness{key,value_digest:Some(format!("{:x}",Sha256::digest(&payload)))};
                return Ok(ProducerStage(Arc::new(Stage{store:self.clone(),state:Mutex::new(State{witness,buckets:Vec::new(),members:Default::default(),bytes:0})})));
            }
        }Err(io::Error::new(io::ErrorKind::WouldBlock,"producer stage creation conflicted"))
    }
}
