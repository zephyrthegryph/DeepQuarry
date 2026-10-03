//! Tracked physical observations for linked output reuse. Semantic validity is
//! licensed separately by the existing recipe and source/debug authorities.
use std::collections::BTreeMap;
use salsa::Setter;

#[derive(Clone,Debug,PartialEq,Eq)]
pub(crate) struct PhysicalRead {
    pub locator:String,
    /// None records actual absence, never an uninitialized producer value.
    pub value:Option<u32>,
}
#[salsa::input]
struct Observation { value:Option<u32> }
#[salsa::input]
struct Projection {
    #[returns(ref)] recipe:[u8;32],
    #[returns(ref)] observations:Vec<Observation>,
    #[returns(ref)] locators:Vec<String>,
    #[returns(ref)] roots:Vec<String>,
}
#[salsa::db]
trait Db:salsa::Database {}
#[salsa::db]
#[derive(Clone,Default)]
struct Database {storage:salsa::Storage<Self>}
#[salsa::db] impl salsa::Database for Database {}
#[salsa::db] impl Db for Database {}

#[salsa::tracked]
fn identity(db:&dyn Db,input:Projection)->Result<[u8;32],String> {
    let values:Vec<_>=input.observations(db).iter().map(|slot|*slot.value(db)).collect();
    crate::content_hash::compact(b"linked-physical-observations-v1",&(input.recipe(db),input.locators(db),input.roots(db),values))
        .ok_or_else(||"physical observation identity encoding failed".into())
}
struct Recipe {input:Projection,locators:Vec<String>,sources:Option<Vec<ReadSource>>,domains:Vec<String>,timeline:Vec<PhysicalRead>}
/// The mutable maps locate stable inputs only. Salsa records every observed
/// value; no separate validity bits or manual reverse invalidation exist.
#[derive(Default)]
pub(crate) struct Queries {
    db:Database,
    observations:BTreeMap<([u8;32],String),Observation>,
    recipes:BTreeMap<[u8;32],Recipe>,
    bytes:usize,
    domains:BTreeMap<String,Domain>,domain_bytes:usize,epoch:u64,
    artifacts:BTreeMap<String,[u8;32]>,
}
impl std::fmt::Debug for Queries {
    fn fmt(&self,f:&mut std::fmt::Formatter<'_>)->std::fmt::Result {
        f.debug_struct("PhysicalProjectionQueries").field("observations",&self.observations.len())
            .field("recipes",&self.recipes.len()).field("bytes",&self.bytes).finish()
    }
}
impl Queries {
    pub fn resident_bytes(&self)->usize {self.bytes+self.domain_bytes}
    pub fn clear(&mut self) {*self=Self::default();}
    /// Current exact observations come from the existing symbolic/physical
    /// recorder. Initially inputs are recipe-scoped: allocation and before-object
    /// membership observations must never alias observations from another object.
    pub fn license(&mut self,recipe:[u8;32],reads:&[PhysicalRead],roots:&[String])->Result<String,String> {
        const LIMIT:usize=128*1024*1024;
        if reads.len()>16384 || roots.len()>64 || reads.iter().any(|r|r.locator.len()>16384)
            || roots.iter().any(|r|r.len()>16384) {
            return Err("physical observation window exceeds bounds".into());
        }
        let charge=512+reads.iter().map(|r|r.locator.len()*2+256).sum::<usize>()
            +roots.iter().map(|r|r.len()*2+64).sum::<usize>();
        if charge>8*1024*1024 {return Err("physical observation metadata exceeds bounds".into());}
        // Reset only an optional memo frontier, outside semantic evaluation.
        // The caller still supplies exact current observations after a reset.
        if self.bytes.saturating_add(charge)>LIMIT {self.reset_memos();}
        let mut unique=BTreeMap::new();
        for read in reads {
            if let Some(previous)=unique.insert(&read.locator,read.value) {
                if previous!=read.value {return Err("conflicting physical observation for one locator".into());}
            }
        }
        let mut slots=Vec::with_capacity(reads.len());
        for read in reads {
            let key=(recipe,read.locator.clone());
            let slot=if let Some(slot)=self.observations.get(&key).copied() {slot}
                else {let slot=Observation::new(&self.db,read.value);self.observations.insert(key,slot);
                    self.bytes+=read.locator.len()+256;slot};
            if *slot.value(&self.db)!=read.value {slot.set_value(&mut self.db).to(read.value);self.bytes+=64;}
            slots.push(slot);
        }
        let locators:Vec<_>=reads.iter().map(|r|r.locator.clone()).collect();
        let input=if let Some(saved)=self.recipes.get(&recipe) {
            saved.input
        } else {
            let input=Projection::new(&self.db,recipe,slots.clone(),locators.clone(),roots.to_vec());
            self.bytes+=512+locators.iter().map(|s|s.len()*2+192).sum::<usize>()
                +roots.iter().map(|s|s.len()+64).sum::<usize>();
            self.recipes.insert(recipe,Recipe{input,locators:locators.clone(),sources:None,domains:Vec::new(),timeline:Vec::new()});input
        };
        // Dynamic recorder paths are part of the license, not a hidden catalog.
        if input.locators(&self.db)!=&locators {
            self.bytes+=locators.iter().map(|s|s.len()*2+192).sum::<usize>();
            input.set_locators(&mut self.db).to(locators.clone());
            input.set_observations(&mut self.db).to(slots);
            self.recipes.get_mut(&recipe).unwrap().locators=locators;
        }
        if input.roots(&self.db)!=roots {
            self.bytes+=roots.iter().map(|s|s.len()+64).sum::<usize>();
            input.set_roots(&mut self.db).to(roots.to_vec());
        }
        identity(&self.db,input).clone().map(crate::content_hash::text)
    }
}

/// Current complete producer receipt. It cannot be forged from a caller dirty
/// list or reused across compiler generations.
#[derive(Clone,Debug)]
pub(crate) struct DomainReceipt {domain:String,identity:String,epoch:u64}
#[derive(Clone,Debug,PartialEq,Eq)]
pub(crate) enum ReadSource {
    Named {domain:String,locator:String},
    Timeline(PhysicalRead),
}
struct Domain {
    identity:String,epoch:u64,values:BTreeMap<String,Option<u32>>,
    slots:BTreeMap<String,Observation>,bytes:usize,
}
impl Queries {
    /// Start before the generation's assignment producers. Values and named
    /// handles survive, but only a producer can renew their current authority.
    pub fn begin_generation(&mut self) {
        if let Some(epoch)=self.epoch.checked_add(1) {self.epoch=epoch;}
        else {*self=Self::default();self.epoch=1;}
    }
    pub fn publish_domain<I>(&mut self,domain:&str,identity:&str,rows:I)->Result<DomainReceipt,String>
    where I:IntoIterator<Item=(String,Option<u32>)> {
        if domain.len()>16384 || identity.len()>16384 {return Err("physical producer receipt exceeds bounds".into());}
        if let Some(current)=self.domains.get_mut(domain).filter(|d|d.identity==identity) {
            current.epoch=self.epoch;
            return Ok(DomainReceipt{domain:domain.into(),identity:identity.into(),epoch:self.epoch});
        }
        let mut values=BTreeMap::new();let mut charge=domain.len()+identity.len()+256;
        for(key,value)in rows {
            if key.len()>16384 || values.len()>=100256 {return Err("physical producer inventory exceeds bounds".into());}
            if let Some(old)=values.insert(key.clone(),value) {
                if old!=value {return Err("conflicting physical producer assignment".into());}
            }else {charge+=key.len()+128;}
            if charge>32*1024*1024 {return Err("physical producer payload exceeds bounds".into());}
        }
        let old_bytes=self.domains.get(domain).map_or(0,|d|d.bytes);
        if self.domain_bytes.saturating_sub(old_bytes).saturating_add(charge)>64*1024*1024 {
            return Err("physical producer domain residency exceeds bounds".into());
        }
        let slots=if let Some(previous)=self.domains.remove(domain) {previous.slots}else{BTreeMap::new()};
        // Only demanded names have Salsa cells. Complete producer absence is an
        // explicit None; removed names update their old readers immediately.
        for(key,slot)in &slots {
            let value=values.get(key).copied().flatten();
            if *slot.value(&self.db)!=value {slot.set_value(&mut self.db).to(value);self.bytes+=64;}
        }
        self.domain_bytes=self.domain_bytes.saturating_sub(old_bytes)+charge;
        self.domains.insert(domain.into(),Domain{identity:identity.into(),epoch:self.epoch,values,slots,bytes:charge});
        Ok(DomainReceipt{domain:domain.into(),identity:identity.into(),epoch:self.epoch})
    }
    fn admit_domains(&self,names:&[String],receipts:&[DomainReceipt])->Result<(),String> {
        for name in names {
            let current=self.domains.get(name).ok_or("unknown physical assignment domain")?;
            if current.epoch!=self.epoch || !receipts.iter().any(|r|r.domain==*name && r.epoch==self.epoch && r.identity==current.identity) {
                return Err("physical assignment producer has no current receipt".into());
            }
        }
        Ok(())
    }
    /// Register an immutable artifact's read roles once. Subsequent generations
    /// use license_current and never rediscover its named operands.
    pub fn license_named(&mut self,recipe:[u8;32],reads:&[ReadSource],roots:&[String],receipts:&[DomainReceipt])->Result<String,String> {
        if reads.len()>16384 || roots.len()>64 || roots.iter().any(|r|r.len()>16384) {
            return Err("named physical projection exceeds bounds".into());
        }
        let names:Vec<_>=reads.iter().filter_map(|r|match r {ReadSource::Named{domain,..}=>Some(domain.clone()),_=>None})
            .collect::<std::collections::BTreeSet<_>>().into_iter().collect();
        self.admit_domains(&names,receipts)?;
        let charge=512+reads.iter().map(|r|match r {
            ReadSource::Named{domain,locator}=>domain.len()*2+locator.len()*3+384,
            ReadSource::Timeline(read)=>read.locator.len()*3+384,
        }).sum::<usize>()+roots.iter().map(|r|r.len()*2+64).sum::<usize>();
        if charge>8*1024*1024 {return Err("named physical projection residency exceeds bounds".into());}
        if self.bytes.saturating_add(charge)>128*1024*1024 {self.reset_memos();}
        let mut timeline_values=BTreeMap::new();
        for read in reads {if let ReadSource::Timeline(read)=read {
            if let Some(previous)=timeline_values.insert(&read.locator,read.value) {
                if previous!=read.value {return Err("conflicting physical timeline assignments".into());}
            }
        }}
        let mut slots=Vec::with_capacity(reads.len());let mut locators=Vec::with_capacity(reads.len());
        for read in reads {
            match read {
                ReadSource::Named{domain,locator}=>{
                    if locator.len()>16384 {return Err("physical name exceeds bounds".into());}
                    let current=self.domains.get_mut(domain).ok_or("physical assignment domain disappeared")?;
                    let slot=if let Some(slot)=current.slots.get(locator).copied(){slot}
                        else {let value=current.values.get(locator).copied().flatten();let slot=Observation::new(&self.db,value);
                            current.slots.insert(locator.clone(),slot);self.bytes+=locator.len()+256;slot};
                    slots.push(slot);locators.push(format!("named:{}:{domain}:{locator}",domain.len()));
                }
                ReadSource::Timeline(read)=>{
                    let key=(recipe,read.locator.clone());
                    let slot=if let Some(slot)=self.observations.get(&key).copied(){slot}
                        else {let slot=Observation::new(&self.db,read.value);self.observations.insert(key,slot);self.bytes+=read.locator.len()+256;slot};
                    if *slot.value(&self.db)!=read.value {slot.set_value(&mut self.db).to(read.value);self.bytes+=64;}
                    slots.push(slot);locators.push(format!("timeline:{}",read.locator));
                }
            }
        }
        let input=if let Some(saved)=self.recipes.get(&recipe) {saved.input}
            else {let input=Projection::new(&self.db,recipe,slots.clone(),locators.clone(),roots.to_vec());
                self.bytes+=charge;self.recipes.insert(recipe,Recipe{input,locators:locators.clone(),sources:None,domains:Vec::new(),timeline:Vec::new()});input};
        if input.locators(&self.db)!=&locators || input.observations(&self.db)!=&slots {
            input.set_locators(&mut self.db).to(locators.clone());input.set_observations(&mut self.db).to(slots);self.bytes+=charge;
        }
        if input.roots(&self.db)!=roots {input.set_roots(&mut self.db).to(roots.to_vec());self.bytes+=roots.iter().map(|r|r.len()+64).sum::<usize>();}
        let saved=self.recipes.get_mut(&recipe).unwrap();
        if saved.sources.as_deref()!=Some(reads) {self.bytes+=charge;saved.timeline=reads.iter().filter_map(|r|match r {ReadSource::Timeline(read)=>Some(read.clone()),_=>None}).collect();saved.sources=Some(reads.to_vec());saved.domains=names;}
        saved.locators=locators;
        identity(&self.db,input).clone().map(crate::content_hash::text)
    }
    /// Timeline inputs are exact current allocation/membership observations.
    /// Named inputs were already updated by the complete assignment producers.
    pub fn license_current(&mut self,recipe:[u8;32],timeline:&[PhysicalRead],roots:&[String],receipts:&[DomainReceipt])->Result<String,String> {
        let saved=self.recipes.get(&recipe).ok_or("physical recipe inventory unavailable")?;
        if saved.sources.is_none(){return Err("physical recipe has no named observation inventory".into());}
        self.admit_domains(&saved.domains,receipts)?;
        let expected=&saved.timeline;
        if expected.len()!=timeline.len() || expected.iter().zip(timeline).any(|(old,read)|old.locator!=read.locator) {
            return Err("physical timeline observation inventory mismatch".into());
        }
        if roots.len()>64 || timeline.len()>16384 || roots.iter().any(|r|r.len()>16384) {
            return Err("physical current projection window exceeds bounds".into());
        }
        let charge=roots.iter().map(|r|r.len()+64).sum::<usize>()+timeline.len()*64;
        if self.bytes.saturating_add(charge)>128*1024*1024 {return Err("physical current projection residency exceeds bounds".into());}
        let mut timeline_values=BTreeMap::new();
        for read in timeline {
            if let Some(previous)=timeline_values.insert(&read.locator,read.value) {
                if previous!=read.value {return Err("conflicting physical timeline assignments".into());}
            }
        }
        let input=saved.input;
        for read in timeline {
            let slot=self.observations.get(&(recipe,read.locator.clone())).copied().ok_or("missing physical timeline input")?;
            if *slot.value(&self.db)!=read.value {slot.set_value(&mut self.db).to(read.value);self.bytes+=64;}
        }
        if input.roots(&self.db)!=roots {input.set_roots(&mut self.db).to(roots.to_vec());self.bytes+=roots.iter().map(|r|r.len()+64).sum::<usize>();}
        identity(&self.db,input).clone().map(crate::content_hash::text)
    }
}
impl Queries {
    pub fn has_named_recipe(&self,recipe:[u8;32])->bool {
        self.recipes.get(&recipe).is_some_and(|r|r.sources.is_some())
    }
    pub fn timeline_sources(&self,recipe:[u8;32])->Option<&[PhysicalRead]> {
        let row=self.recipes.get(&recipe)?;row.sources.as_ref()?;Some(&row.timeline)
    }
    pub fn read_sources(&self,recipe:[u8;32])->Option<&[ReadSource]> {
        self.recipes.get(&recipe)?.sources.as_deref()
    }
    /// Used only when linking is required. Current named cells are producer
    /// assignments, timeline cells were refreshed by license_current/named.
    pub fn resolved_values(&self,recipe:[u8;32],receipts:&[DomainReceipt])->Result<Vec<Option<u32>>,String> {
        let row=self.recipes.get(&recipe).ok_or("physical recipe inventory unavailable")?;
        self.admit_domains(&row.domains,receipts)?;
        Ok(row.input.observations(&self.db).iter().map(|slot|*slot.value(&self.db)).collect())
    }
    fn reset_memos(&mut self) {
        // Keep complete producer snapshots and their current capabilities. A
        // pressure reset may drop optional query residency, never assignment
        // authority or turn an unknown name into an absent one.
        let mut domains=std::mem::take(&mut self.domains);
        for domain in domains.values_mut(){domain.slots.clear();}
        let domain_bytes=self.domain_bytes;let epoch=self.epoch;
        *self=Self::default();self.domains=domains;self.domain_bytes=domain_bytes;self.epoch=epoch;
    }
}
impl Queries {
    /// Address lookup only. Callers must authenticate the exact artifact bytes
    /// before using this memo; a semantic proof locator is insufficient.
    pub fn artifact_recipe(&self,artifact:&str)->Option<[u8;32]> {
        self.artifacts.get(artifact).copied()
    }
    pub fn remember_artifact(&mut self,artifact:&str,recipe:[u8;32])->Result<(),String> {
        if artifact.len()!=64 || !artifact.bytes().all(|b|b.is_ascii_hexdigit()) {
            return Err("invalid authenticated physical artifact digest".into());
        }
        if let Some(previous)=self.artifacts.get(artifact) {
            return if *previous==recipe {Ok(())}else{Err("one physical artifact has conflicting recipe identities".into())};
        }
        let charge=artifact.len()+192;
        if self.bytes.saturating_add(charge)>128*1024*1024 {self.reset_memos();}
        self.bytes+=charge;self.artifacts.insert(artifact.into(),recipe);Ok(())
    }
}
