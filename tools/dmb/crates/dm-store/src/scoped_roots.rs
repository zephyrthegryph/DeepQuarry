//! Scoped producer selectors for immutable result directories.
//! Scope chooses ownership only; it must never enter semantic output identity.
//! Both generations remain pinned until the exact alias transaction succeeds.
use super::*;

const ALIAS_BYTES:usize=64*1024;
#[derive(Debug)]
pub struct ScopedRootPublisher{store:Store,alias:Key,current:Option<RootPin>}
impl ScopedRootPublisher{
    pub fn new(store:Store,namespace:impl Into<String>,scope:&str)->io::Result<Self>{
        if scope.len()>1024*1024{return Err(io::Error::new(io::ErrorKind::InvalidInput,"producer scope exceeds bounds"));}
        let mut hash=Sha256::new();hash.update(b"scoped-result-owner-v1");hash.update((scope.len()as u64).to_le_bytes());hash.update(scope.as_bytes());
        let alias=Key::new(namespace,format!("{:x}",hash.finalize()));alias.encode()?;
        Ok(Self{store,alias,current:None})
    }
    pub fn retained_bytes(&self)->usize{std::mem::size_of::<Self>()+self.alias.namespace.capacity()+self.alias.name.capacity()+self.current.as_ref().map_or(0,RootPin::retained_bytes)}
    fn read_alias(&self,cancel:Option<&AtomicBool>)->io::Result<(ReadWitness,Option<ReadWitness>)>{
        let mut batch=self.store.read_many_bounded(std::slice::from_ref(&self.alias),ALIAS_BYTES,ALIAS_BYTES,cancel)?;
        let alias=batch.witnesses.pop().ok_or_else(||invalid_data("producer alias witness missing"))?;
        let root=match batch.values.pop().flatten(){None=>None,Some(bytes)=>{
            let root:ReadWitness=serde_json::from_slice(&bytes).map_err(invalid_data)?;
            root.key.encode()?;
            if root.value_digest.as_ref().is_none_or(|digest|digest.len()!=64||!digest.bytes().all(|byte|byte.is_ascii_hexdigit())){return Err(invalid_data("producer alias root witness invalid"));}
            Some(root)
        }};
        Ok((alias,root))
    }
    // The caller has just observed the current alias. Reuse only an exact
    // same-session immutable source witness; unknown generations acquire a pin.
    fn pin_observed(&self,root:&ReadWitness,cancel:Option<&AtomicBool>)->io::Result<RootPin>{
        if let Some(pin)=&self.current{if pin.matches_source(&self.store,root){return Ok(pin.clone());}}
        self.store.pin_named_root(root,cancel)
    }
    /// Pin the currently selected generation before demand-loading its children.
    /// A concurrent selector replacement does not invalidate the pinned result.
    pub fn pin_current(&self,cancel:Option<&AtomicBool>)->io::Result<Option<RootPin>>{
        let (_,root)=self.read_alias(cancel)?;
        root.as_ref().map(|root|self.pin_observed(root,cancel)).transpose()
    }
    /// The caller supplies a complete immutable directory root and keeps its
    /// producer stage until this returns. The alias owns that root only after
    /// Applied; a failed publication retains the previous selected generation.
    pub fn publish(&mut self,root:&ReadWitness,cancel:Option<&AtomicBool>)->io::Result<RootPin>{
        let (alias,previous)=self.read_alias(cancel)?;
        let old_pin=previous.as_ref().map(|old|self.pin_observed(old,cancel)).transpose()?;
        if previous.as_ref().is_some_and(|old|old==root){
            // The exact alias read and immutable root pin are a valid
            // publication point. Re-selecting this accepted generation needs
            // no metadata rewrite; concurrent publishers may select later ones.
            let pin=old_pin.expect("present previous root pinned");
            self.current=Some(pin.clone());return Ok(pin);
        }
        let new_pin=self.store.pin_named_root(root,cancel)?;
        let payload=serde_json::to_vec(root).map_err(error)?;
        if payload.len()>ALIAS_BYTES{return Err(io::Error::new(io::ErrorKind::InvalidInput,"producer alias payload exceeds bounds"));}
        let edges=BTreeMap::from([(self.alias.clone(),vec![root.key.clone()])]);
        match self.store.commit_with_dependencies(&[alias,root.clone()],&[Change::Put(self.alias.clone(),payload)],&edges,cancel)?{
            Commit::Applied=>{self.current=Some(new_pin.clone());drop(old_pin);Ok(new_pin)},
            Commit::Conflict=>Err(io::Error::new(io::ErrorKind::WouldBlock,"producer alias changed during publication")),
        }
    }
    /// Publish distinct current scoped aliases in one bounded transaction. The
    /// old aliases own their generations until Applied; existing reader pins
    /// remain live throughout. Returned pins conservatively share window release.
    pub fn publish_many(publishers:&mut [Self],roots:&[ReadWitness],cancel:Option<&AtomicBool>)->io::Result<Vec<RootPin>>{
        if publishers.len()!=roots.len()||roots.len()>64{return Err(io::Error::new(io::ErrorKind::InvalidInput,"scoped publication window invalid"));}
        if roots.is_empty(){return Ok(Vec::new());}
        let store=publishers[0].store.clone();let mut aliases=std::collections::BTreeSet::new();let mut payloads=Vec::with_capacity(roots.len());let mut bytes=0usize;
        for(publisher,root)in publishers.iter().zip(roots){if !publisher.store.same_store(&store)||!aliases.insert(publisher.alias.clone()){return Err(io::Error::new(io::ErrorKind::InvalidInput,"scoped publication requires distinct aliases in one store"));}let estimate=root.key.namespace.len().saturating_add(root.key.name.len()).saturating_add(publisher.alias.namespace.len()).saturating_add(publisher.alias.name.len()).saturating_mul(48).saturating_add(2048);if bytes.saturating_add(estimate)>4*1024*1024{return Err(io::Error::new(io::ErrorKind::InvalidInput,"scoped publication metadata exceeds window"));}root.key.encode()?;if root.value_digest.as_ref().is_none_or(|digest|digest.len()!=64||!digest.bytes().all(|byte|byte.is_ascii_hexdigit())){return Err(invalid_data("producer root witness invalid"));}let payload=serde_json::to_vec(root).map_err(error)?;bytes=bytes.saturating_add(payload.len()*8+(publisher.alias.namespace.len()+publisher.alias.name.len())*8+1024);if payload.len()>ALIAS_BYTES||bytes>4*1024*1024{return Err(io::Error::new(io::ErrorKind::InvalidInput,"scoped publication metadata exceeds window"));}payloads.push(payload);}
        // Only alias HEADs are needed: this operation never reads an old payload
        // or assumes its closure valid. The old alias edges stay authoritative
        // until the exact witness-controlled replacement transaction succeeds.
        let keys=publishers.iter().map(|publisher|publisher.alias.clone()).collect::<Vec<_>>();
        let mut witnesses=store.witness_many(&keys,4*1024*1024,cancel)?;witnesses.extend_from_slice(roots);
        let pins=store.pin_named_roots(roots,cancel)?;
        let changes=publishers.iter().zip(payloads).map(|(publisher,payload)|Change::Put(publisher.alias.clone(),payload)).collect::<Vec<_>>();
        let dependencies=publishers.iter().zip(roots).map(|(publisher,root)|(publisher.alias.clone(),vec![root.key.clone()])).collect::<BTreeMap<_,_>>();
        match store.commit_with_dependencies(&witnesses,&changes,&dependencies,cancel)?{
            Commit::Applied=>{for(publisher,pin)in publishers.iter_mut().zip(&pins){publisher.current=Some(pin.clone());}Ok(pins)},
            Commit::Conflict=>Err(io::Error::new(io::ErrorKind::WouldBlock,"producer aliases changed during window publication")),
        }
    }
    /// Explicit migration of known fingerprinted producer aliases for this
    /// exact scope. A complete current stable alias/root must already be Applied
    /// and pinned; both current witnesses guard every legacy deletion. This is
    /// never a generic namespace/age-based eviction capability.
    pub fn retire_previous_namespaces(&self,prefixes:&[&str],max_rows:usize,max_bytes:usize,cancel:Option<&AtomicBool>)->io::Result<RootRetirementStats>{
        const CURSOR:TableDefinition<&str,&str>=TableDefinition::new("scoped_alias_migration_cursor_v1");
        if max_rows==0||max_rows>64||max_bytes==0||max_bytes>256*1024||prefixes.is_empty()||prefixes.len()>2{return Err(io::Error::new(io::ErrorKind::InvalidInput,"scoped alias migration bounds"));}
        let permitted=match self.alias.namespace.as_str(){"semantic-owner-current-v2"=>"semantic-owner-current-v1-","declaration-owner-current-v3"=>"declaration-owner-current-v2-",_=>return Err(io::Error::new(io::ErrorKind::InvalidInput,"unknown stable producer alias family"))};
        if prefixes.iter().any(|prefix|*prefix!=permitted){return Err(io::Error::new(io::ErrorKind::InvalidInput,"unknown previous producer alias family"));}
        let (current_alias,current_root)=self.read_alias(cancel)?;
        let root=current_root.ok_or_else(||io::Error::new(io::ErrorKind::WouldBlock,"stable producer alias has no current root"))?;
        if !self.current.as_ref().is_some_and(|pin|pin.matches_source(&self.store,&root)){return Err(io::Error::new(io::ErrorKind::WouldBlock,"stable producer alias is not the pinned Applied generation"));}
        let account=std::sync::Arc::new(dm_work::retained_memory::AllocationAccount::default());
        let _lease=account.try_reserve(max_bytes.saturating_mul(4).saturating_add(64*1024),2*1024*1024).ok_or_else(||io::Error::new(io::ErrorKind::Unsupported,"scoped alias migration scratch pressure"))?;
        let range_prefix=format!("{{\"namespace\":\"{permitted}");
        let cursor_name=format!("{:x}",Sha256::digest(self.alias.encode()?.as_bytes()));
        let (old,scanned,bytes,complete)=self.store.session.transaction(&self.store,cancel,|tx|{
            let mut state=tx.open_table(CURSOR).map_err(error)?;
            let previous=state.get(cursor_name.as_str()).map_err(error)?.map(|value|{let value=value.value();if value.len()>max_bytes||!value.starts_with(&range_prefix){return Err(invalid_data("invalid scoped alias migration cursor"));}Ok(value.to_owned())}).transpose()?;
            let heads=tx.open_table(HEADS).map_err(error)?;
            let mut old=Vec::new();let mut scanned=0usize;let mut bytes=0usize;let mut last=None;let mut complete=true;
            for row in heads.range(previous.as_deref().unwrap_or(&range_prefix)..).map_err(error)?{
                if cancel.is_some_and(|flag|flag.load(Ordering::Relaxed)){return Err(io::Error::new(io::ErrorKind::Interrupted,"scoped alias migration cancelled"));}
                let (name,head)=row.map_err(error)?;let name=name.value();
                if !name.starts_with(&range_prefix){break;}
                if previous.as_deref()==Some(name){continue;}
                let cost=name.len().saturating_add(head.value().len()).saturating_add(256);
                if scanned==max_rows||cost>max_bytes.saturating_sub(bytes){if scanned==0{return Err(io::Error::new(io::ErrorKind::InvalidInput,"scoped alias migration row exceeds budget"));}complete=false;break;}
                scanned+=1;bytes+=cost;last=Some(name.to_owned());
                let key:Key=serde_json::from_str(name).map_err(error)?;
                let suffix=key.namespace.strip_prefix(permitted).unwrap_or("");
                if key.name==self.alias.name&&suffix.len()==64&&suffix.bytes().all(|byte|byte.is_ascii_hexdigit()){
                    old.push(ReadWitness{key,value_digest:Some(immutable_records::decode_head(head.value())?.0)});
                }
            }
            drop(heads);
            let next=if complete{None}else{last.or_else(||previous.clone())};let changed=next!=previous;
            if changed{if let Some(next)=&next{state.insert(cursor_name.as_str(),next.as_str()).map_err(error)?;}else{state.remove(cursor_name.as_str()).map_err(error)?;}}
            drop(state);
            Ok((if changed{Commit::Applied}else{Commit::Conflict},(old,scanned,bytes,complete),next.as_ref().map_or(256,|value|value.len()+256)))
        })?;
        let mut stats=RootRetirementStats{scanned,metadata_bytes:bytes,complete_pass:complete,..Default::default()};
        if old.is_empty(){return Ok(stats);}
        let changes=old.iter().map(|row|Change::Delete(row.key.clone())).collect::<Vec<_>>();
        let mut witnesses=old;witnesses.push(current_alias);witnesses.push(root);
        match self.store.commit(&witnesses,&changes,cancel){
            Ok(Commit::Applied)=>stats.deleted=changes.len(),Ok(Commit::Conflict)=>stats.conflicts=changes.len(),
            Err(error)if error.kind()==io::ErrorKind::WouldBlock=>stats.protected=changes.len(),Err(error)=>return Err(error),
        }
        Ok(stats)
    }
    /// Explicitly release this scope's persistent ownership. Live reader pins
    /// continue to protect their immutable generations independently.
    pub fn clear(&mut self,cancel:Option<&AtomicBool>)->io::Result<()>{
        let (alias,previous)=self.read_alias(cancel)?;
        let old_pin=previous.as_ref().map(|root|self.pin_observed(root,cancel)).transpose()?;
        match self.store.commit(std::slice::from_ref(&alias),&[Change::Delete(self.alias.clone())],cancel)?{
            Commit::Applied=>{self.current=None;drop(old_pin);Ok(())},
            Commit::Conflict=>Err(io::Error::new(io::ErrorKind::WouldBlock,"producer alias changed during release")),
        }
    }
}
