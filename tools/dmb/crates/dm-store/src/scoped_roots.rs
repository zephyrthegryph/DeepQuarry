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
