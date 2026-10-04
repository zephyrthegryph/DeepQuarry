//! Tracked physical observations for linked output reuse. Semantic validity is
//! licensed separately by the existing recipe and source/debug authorities.
use std::collections::BTreeMap;
use salsa::Setter;

#[derive(Clone,Debug,PartialEq,Eq,serde::Serialize,serde::Deserialize)]
pub(crate) struct PhysicalRead {
    pub locator:String,
    /// None records actual absence, never an uninitialized producer value.
    pub value:Option<u32>,
}
#[salsa::input]
#[derive(Debug)]
struct Observation { value:Option<u32> }
#[salsa::input]
struct Projection {
    #[returns(ref)] transforms:Vec<Transform>,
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

#[derive(Clone,Copy,Debug,PartialEq,Eq)]
enum Transform {
    Direct,
    Fallback(Observation),
    Owned(dm_output::object_directory::OwnedReference),
}
fn resolved(db:&dyn Db,input:Projection)->Result<Vec<Option<u32>>,String> {
    if input.observations(db).len()!=input.transforms(db).len() {return Err("physical projection transform extent mismatch".into());}
    input.observations(db).iter().zip(input.transforms(db)).map(|(slot,transform)|{
        let value=*slot.value(db);
        match transform {
            Transform::Direct=>Ok(value),
            Transform::Fallback(fallback)=>Ok(match value {Some(value)=>Some(value),None=>*fallback.value(db)}),
            Transform::Owned(reference)=>{
                let start=value.ok_or("missing current owned allocation base")?;
                let mut base=dm_output::object_directory::AllocationCounts::default();
                use dm_output::object_directory::OwnedTable;
                match reference.table {OwnedTable::Variable=>base.variables=start,OwnedTable::List=>base.lists=start,
                    OwnedTable::Procedure=>base.procedures=start,OwnedTable::ProcedureReference=>base.references=start,OwnedTable::Instance=>base.instances=start}
                reference.resolve(&base).map(Some).ok_or_else(||"owned allocation reference overflow".into())
            }
        }
    }).collect()
}
#[salsa::tracked]
fn identity(db:&dyn Db,input:Projection)->Result<[u8;32],String> {
    let values=resolved(db,input)?;
    crate::content_hash::compact(b"linked-physical-observations-v1",&(input.recipe(db),input.locators(db),input.roots(db),values))
        .ok_or_else(||"physical observation identity encoding failed".into())
}
struct Recipe {input:Projection,locators:Vec<String>,sources:Option<Vec<ReadSource>>,domains:Vec<String>,timeline:Vec<PhysicalRead>,timeline_slots:Vec<Observation>}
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
    pub fn resident_bytes(&self)->usize {self.bytes+self.domains.values().map(Domain::retained_bytes).sum::<usize>()}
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
        let transforms=vec![Transform::Direct;reads.len()];
        let input=if let Some(saved)=self.recipes.get(&recipe) {
            saved.input
        } else {
            let input=Projection::new(&self.db,transforms.clone(),recipe,slots.clone(),locators.clone(),roots.to_vec());
            self.bytes+=512+locators.iter().map(|s|s.len()*2+192).sum::<usize>()
                +roots.iter().map(|s|s.len()+64).sum::<usize>();
            self.recipes.insert(recipe,Recipe{input,locators:locators.clone(),sources:None,domains:Vec::new(),timeline:Vec::new(),timeline_slots:Vec::new()});input
        };
        if input.transforms(&self.db)!=&transforms {input.set_transforms(&mut self.db).to(transforms);}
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
#[derive(Clone,Debug,PartialEq,Eq,serde::Serialize,serde::Deserialize)]
pub(crate) enum ReadSource {
    Named {domain:String,locator:String},
    Timeline(PhysicalRead),
    Fallback {primary_domain:String,primary_locator:String,fallback_domain:String,fallback_locator:String},
    Owned {reference:dm_output::object_directory::OwnedReference,base:PhysicalRead},
}
struct Domain {
    identity:String,epoch:u64,values:DomainValues,
    slots:dm_store::PartitionedStringMap<Observation>,bytes:usize,
}
enum DomainValues {
    Resident(BTreeMap<String,Option<u32>>),
    Addressed(dm_store::AddressedMap<u32>),
}
impl DomainValues {
    fn get(&self,key:&str)->Result<Option<u32>,String>{match self{Self::Resident(rows)=>Ok(rows.get(key).copied().flatten()),Self::Addressed(rows)=>rows.get(key).map_err(|error|error.to_string())}}
}
impl Domain {
    fn retained_bytes(&self)->usize{self.bytes+match &self.values{DomainValues::Resident(_)=>0,DomainValues::Addressed(rows)=>rows.retained_bytes()}}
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
        self.domain_bytes=self.domains.values().map(Domain::retained_bytes).sum();
        if domain.len()>16384 || identity.len()>16384 {return Err("physical producer receipt exceeds bounds".into());}
        if let Some(current)=self.domains.get_mut(domain).filter(|d|d.identity==identity) {
            current.epoch=self.epoch;
            return Ok(DomainReceipt{domain:domain.into(),identity:identity.into(),epoch:self.epoch});
        }
        let mut values=BTreeMap::new();let mut charge=domain.len()+identity.len()+256+std::mem::size_of::<dm_store::PartitionedStringMap<Observation>>();
        for(key,value)in rows {
            if key.len()>16384 || values.len()>=100256 {return Err("physical producer inventory exceeds bounds".into());}
            if let Some(old)=values.insert(key.clone(),value) {
                if old!=value {return Err("conflicting physical producer assignment".into());}
            }else {charge+=key.len()+128;}
            if charge>32*1024*1024 {return Err("physical producer payload exceeds bounds".into());}
        }
        let old_bytes=self.domains.get(domain).map_or(0,Domain::retained_bytes);
        if self.domain_bytes.saturating_sub(old_bytes).saturating_add(charge)>64*1024*1024 {
            return Err("physical producer domain residency exceeds bounds".into());
        }
        let slots=if let Some(previous)=self.domains.remove(domain) {previous.slots}else{dm_store::PartitionedStringMap::default()};
        // Only demanded names have Salsa cells. Complete producer absence is an
        // explicit None; removed names update their old readers immediately.
        for(key,slot)in slots.iter() {
            let value=values.get(key).copied().flatten();
            if *slot.value(&self.db)!=value {slot.set_value(&mut self.db).to(value);self.bytes+=64;}
        }
        self.domain_bytes=self.domain_bytes.saturating_sub(old_bytes)+charge;
        self.domains.insert(domain.into(),Domain{identity:identity.into(),epoch:self.epoch,values:DomainValues::Resident(values),slots,bytes:charge});
        Ok(DomainReceipt{domain:domain.into(),identity:identity.into(),epoch:self.epoch})
    }
    /// Consume the complete producer's owned map directly. Only previously
    /// demanded names are refreshed; absence is proved by the pinned map root.
    pub fn publish_addressed_domain(&mut self,domain:&str,identity:&str,rows:&dm_store::AddressedMap<u32>)->Result<DomainReceipt,String>{
        if domain.len()>16384||identity.len()>16384||rows.len()>100256{return Err("physical producer inventory exceeds bounds".into());}
        if let Some(current)=self.domains.get_mut(domain).filter(|value|value.identity==identity){current.epoch=self.epoch;return Ok(DomainReceipt{domain:domain.into(),identity:identity.into(),epoch:self.epoch});}
        let bytes=domain.len()+identity.len()+256+std::mem::size_of::<dm_store::PartitionedStringMap<Observation>>();
        // Authenticated unchanged shards preserve both positive and negative
        // observations. Unknown comparisons conservatively refresh every demand.
        // Finish all fallible reads before changing any Salsa input or authority.
        let mut updates=Vec::new();
        if let Some(previous)=self.domains.get(domain){
            let changed=match &previous.values{DomainValues::Addressed(old)=>rows.changed_partitions(old),DomainValues::Resident(_)=>None};
            let mut refresh=|key:&String,slot:&Observation|->Result<(),String>{
                updates.push((*slot,rows.get(key).map_err(|error|error.to_string())?));Ok(())
            };
            if let Some(changed)=changed{
                for id in 0..256usize{
                    if changed[id/64]&(1u64<<(id%64))!=0{
                        for(key,slot)in previous.slots.partition(id as u8).iter(){refresh(key,slot)?;}
                    }
                }
            }else{for(key,slot)in previous.slots.iter(){refresh(key,slot)?;}}
        }
        self.domain_bytes=self.domains.values().map(Domain::retained_bytes).sum();
        let old=self.domains.get(domain).map_or(0,Domain::retained_bytes);
        let charge=bytes.saturating_add(rows.retained_bytes());
        if charge>32*1024*1024||self.domain_bytes.saturating_sub(old).saturating_add(charge)>64*1024*1024{return Err("physical producer domain residency exceeds bounds".into());}
        let slots=self.domains.remove(domain).map_or_else(dm_store::PartitionedStringMap::default,|previous|previous.slots);
        for(slot,value)in updates{if *slot.value(&self.db)!=value{slot.set_value(&mut self.db).to(value);self.bytes+=64;}}
        self.domains.insert(domain.into(),Domain{identity:identity.into(),epoch:self.epoch,values:DomainValues::Addressed(rows.clone()),slots,bytes});
        self.domain_bytes=self.domain_bytes.saturating_sub(old).saturating_add(charge);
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
    /// use license_recorded_current and never rediscover its named operands.
    pub fn license_named(&mut self,recipe:[u8;32],reads:&[ReadSource],roots:&[String],receipts:&[DomainReceipt])->Result<String,String> {
        if reads.len()>16384 || roots.len()>64 || roots.iter().any(|r|r.len()>16384) {return Err("named physical projection exceeds bounds".into());}
        let mut names=std::collections::BTreeSet::new();let mut charge=512;
        let mut timeline=BTreeMap::new();
        for read in reads {
            let strings:Vec<&str>=match read {
                ReadSource::Named{domain,locator}=>{names.insert(domain.clone());vec![domain,locator]},
                ReadSource::Fallback{primary_domain,primary_locator,fallback_domain,fallback_locator}=>{
                    names.insert(primary_domain.clone());names.insert(fallback_domain.clone());
                    vec![primary_domain,primary_locator,fallback_domain,fallback_locator]
                },
                ReadSource::Timeline(read)|ReadSource::Owned{base:read,..}=>{
                    if let Some(previous)=timeline.insert(read.locator.clone(),read.clone()) {
                        if previous.value!=read.value {return Err("conflicting physical timeline assignments".into());}
                    }
                    vec![&read.locator]
                },
            };
            if strings.iter().any(|s|s.len()>16384) {return Err("physical observation role exceeds bounds".into());}
            charge+=strings.iter().map(|s|s.len()*4+512).sum::<usize>();
        }
        charge+=roots.iter().map(|r|r.len()*2+64).sum::<usize>();
        let names:Vec<_>=names.into_iter().collect();self.admit_domains(&names,receipts)?;
        if charge>8*1024*1024 {return Err("named physical projection residency exceeds bounds".into());}
        if self.bytes.saturating_add(charge)>128*1024*1024 {self.reset_memos();}
        let mut slots=Vec::with_capacity(reads.len());let mut locators=Vec::with_capacity(reads.len());let mut transforms=Vec::with_capacity(reads.len());
        for read in reads {
            match read {
                ReadSource::Named{domain,locator}=>{
                    slots.push(self.named_slot(domain,locator)?);transforms.push(Transform::Direct);
                    locators.push(format!("named:{}:{domain}:{locator}",domain.len()));
                },
                ReadSource::Fallback{primary_domain,primary_locator,fallback_domain,fallback_locator}=>{
                    slots.push(self.named_slot(primary_domain,primary_locator)?);
                    transforms.push(Transform::Fallback(self.named_slot(fallback_domain,fallback_locator)?));
                    let role=crate::content_hash::compact(b"physical-fallback-role-v1",&(primary_domain,primary_locator,fallback_domain,fallback_locator))
                        .map(crate::content_hash::text).ok_or("physical fallback role encoding failed")?;
                    locators.push(format!("fallback:{role}"));
                },
                ReadSource::Timeline(read)=>{
                    slots.push(self.timeline_slot(recipe,read));transforms.push(Transform::Direct);
                    locators.push(format!("timeline:{}",read.locator));
                },
                ReadSource::Owned{reference,base}=>{
                    slots.push(self.timeline_slot(recipe,base));transforms.push(Transform::Owned(*reference));
                    locators.push(format!("owned:{:?}:{}",reference.table,reference.ordinal));
                },
            }
        }
        let input=if let Some(saved)=self.recipes.get(&recipe) {saved.input}
            else {let input=Projection::new(&self.db,transforms.clone(),recipe,slots.clone(),locators.clone(),roots.to_vec());
                self.bytes+=charge;self.recipes.insert(recipe,Recipe{input,locators:locators.clone(),sources:None,domains:Vec::new(),timeline:Vec::new(),timeline_slots:Vec::new()});input};
        if input.locators(&self.db)!=&locators || input.observations(&self.db)!=&slots || input.transforms(&self.db)!=&transforms {
            input.set_locators(&mut self.db).to(locators.clone());input.set_observations(&mut self.db).to(slots);
            input.set_transforms(&mut self.db).to(transforms);self.bytes+=charge;
        }
        if input.roots(&self.db)!=roots {input.set_roots(&mut self.db).to(roots.to_vec());self.bytes+=roots.iter().map(|r|r.len()+64).sum::<usize>();}
        // The producer already deduplicated and ordered these exact timeline observations.
        // Keep their Salsa handles with the inventory instead of rebuilding locator maps on replay.
        let timeline:Vec<_>=timeline.into_values().collect();
        let timeline_slots=timeline.iter().map(|read|self.observations.get(&(recipe,read.locator.clone())).copied()
            .ok_or_else(||"missing physical timeline producer input".to_owned())).collect::<Result<Vec<_>,_>>()?;
        let saved=self.recipes.get_mut(&recipe).unwrap();
        if saved.sources.as_deref()!=Some(reads) {
            self.bytes+=charge;saved.timeline=timeline;saved.timeline_slots=timeline_slots;saved.sources=Some(reads.to_vec());saved.domains=names;
        }
        saved.locators=locators;
        identity(&self.db,input).clone().map(crate::content_hash::text)
    }
    fn named_slot(&mut self,domain:&str,locator:&str)->Result<Observation,String> {
        let current=self.domains.get(domain).ok_or("unknown physical assignment domain")?;
        if let Some(slot)=current.slots.get(locator).copied(){return Ok(slot);}
        let value=current.values.get(locator)?;
        // Deferred map demand can grow a bounded leaf cache. Recheck the live
        // producer residency before creating a Salsa input or admitting its read.
        self.domain_bytes=self.domains.values().map(Domain::retained_bytes).sum();
        if self.domain_bytes>64*1024*1024{return Err("physical producer domain residency exceeds bounds".into());}
        let slot=Observation::new(&self.db,value);
        self.domains.get_mut(domain).expect("validated domain").slots.insert(locator.into(),slot);
        self.bytes+=locator.len()+256;Ok(slot)
    }
    fn timeline_slot(&mut self,recipe:[u8;32],read:&PhysicalRead)->Observation {
        let key=(recipe,read.locator.clone());
        let slot=if let Some(slot)=self.observations.get(&key).copied(){slot}
            else {let slot=Observation::new(&self.db,read.value);self.observations.insert(key,slot);self.bytes+=read.locator.len()+256;slot};
        if *slot.value(&self.db)!=read.value {slot.set_value(&mut self.db).to(read.value);self.bytes+=64;}slot
    }
    /// Timeline inputs are exact current allocation/membership observations.
    /// Named inputs were already updated by the complete assignment producers.
    /// Values follow the producer-owned sorted, unique timeline exposed by timeline_sources.
    /// No caller-supplied locators or independent inventory can authorize this path.
    pub fn license_recorded_current(&mut self,recipe:[u8;32],values:&[Option<u32>],roots:&[String],receipts:&[DomainReceipt])->Result<String,String> {
        let saved=self.recipes.get(&recipe).ok_or("physical recipe inventory unavailable")?;
        if saved.sources.is_none(){return Err("physical recipe has no named observation inventory".into());}
        self.admit_domains(&saved.domains,receipts)?;
        if saved.timeline.len()!=values.len()||saved.timeline_slots.len()!=values.len(){return Err("physical recorded timeline extent mismatch".into());}
        if roots.len()>64||values.len()>16384||roots.iter().any(|r|r.len()>16384){return Err("physical current projection window exceeds bounds".into());}
        let charge=roots.iter().map(|r|r.len()+64).sum::<usize>()+values.len()*64;
        if self.bytes.saturating_add(charge)>128*1024*1024{return Err("physical current projection residency exceeds bounds".into());}
        let input=saved.input;
        for (slot,value) in saved.timeline_slots.iter().zip(values){
            if slot.value(&self.db)!=value{slot.set_value(&mut self.db).to(*value);self.bytes+=64;}
        }
        if input.roots(&self.db)!=roots{input.set_roots(&mut self.db).to(roots.to_vec());self.bytes+=roots.iter().map(|r|r.len()+64).sum::<usize>();}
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
    /// assignments, timeline cells were refreshed by license_recorded_current/named.
    pub fn resolved_values(&self,recipe:[u8;32],receipts:&[DomainReceipt])->Result<Vec<Option<u32>>,String> {
        let row=self.recipes.get(&recipe).ok_or("physical recipe inventory unavailable")?;
        self.admit_domains(&row.domains,receipts)?;
        resolved(&self.db,row.input)
    }
    fn reset_memos(&mut self) {
        // Keep complete producer snapshots and their current capabilities. A
        // pressure reset may drop optional query residency, never assignment
        // authority or turn an unknown name into an absent one.
        let mut domains=std::mem::take(&mut self.domains);
        for domain in domains.values_mut(){domain.slots=dm_store::PartitionedStringMap::default();}
        let domain_bytes=domains.values().map(Domain::retained_bytes).sum();let epoch=self.epoch;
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
