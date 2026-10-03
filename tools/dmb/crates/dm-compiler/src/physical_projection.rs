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
struct Recipe {input:Projection,locators:Vec<String>}
/// The mutable maps locate stable inputs only. Salsa records every observed
/// value; no separate validity bits or manual reverse invalidation exist.
#[derive(Default)]
pub(crate) struct Queries {
    db:Database,
    observations:BTreeMap<([u8;32],String),Observation>,
    recipes:BTreeMap<[u8;32],Recipe>,
    bytes:usize,
}
impl std::fmt::Debug for Queries {
    fn fmt(&self,f:&mut std::fmt::Formatter<'_>)->std::fmt::Result {
        f.debug_struct("PhysicalProjectionQueries").field("observations",&self.observations.len())
            .field("recipes",&self.recipes.len()).field("bytes",&self.bytes).finish()
    }
}
impl Queries {
    pub fn resident_bytes(&self)->usize {self.bytes}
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
        if self.bytes.saturating_add(charge)>LIMIT {*self=Self::default();}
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
            self.recipes.insert(recipe,Recipe{input,locators:locators.clone()});input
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
