//! Symbolic class rows over the shared object witness. Dense row assignments
//! are projection parameters; all scalar fields and reference sites are exact.
use byond_dmb::dmb::{Class,ClassReferenceSite,ClassReferenceTable};
use crate::object_directory::{AllocationCounts,AllocationMask,ObjectWitness,WitnessObservation,OwnedReference,OwnedTable};
use serde::{Serialize,Deserialize};
use sha2::{Digest,Sha256};
use std::io;
#[derive(Clone,Serialize,Deserialize)]
pub enum ClassOperand {Absent,Incoming(ClassReferenceSite),Current(ClassReferenceSite),Owned(OwnedReference),Named {table:ClassReferenceTable,name:Vec<u8>}}
#[derive(Clone,Serialize,Deserialize)]
pub struct SymbolicClassRecipe {row:Class,sites:Vec<ClassOperand>,witness:ObjectWitness}
fn identity(row:&Class,sites:&[ClassOperand])->io::Result<String> {let bytes=rmp_serde::to_vec(&(row,sites)).map_err(io::Error::other)?;Ok(format!("{:x}",Sha256::digest(bytes)))}
impl SymbolicClassRecipe {
    /// Conservative owned capacity charge; shared witness backing is counted
    /// in full so an escaped recipe never relies on another owner's admission.
    pub fn resident_bytes(&self)->usize {
        fn shared<T>(values:&crate::shared_values::SharedValues<T>)->usize {
            32usize.saturating_add(std::mem::size_of::<Vec<T>>()).saturating_add(values.capacity().saturating_mul(std::mem::size_of::<T>()))
        }
        let witness=&self.witness;
        let mut bytes=std::mem::size_of::<Self>().saturating_add(32)
            .saturating_add(self.sites.capacity().saturating_mul(std::mem::size_of::<ClassOperand>()))
            .saturating_add(witness.semantic_identity.capacity()).saturating_add(witness.recipe_identity.capacity())
            .saturating_add(shared(&witness.symbol_ids)).saturating_add(shared(&witness.string_ids))
            .saturating_add(shared(&witness.debug_ids)).saturating_add(shared(&witness.read_identities))
            .saturating_add(shared(&witness.scalar_reads)).saturating_add(shared(&witness.unresolved_debug));
        for operand in &self.sites {if let ClassOperand::Named{name,..}=operand{bytes=bytes.saturating_add(name.capacity());}}
        for identity in &witness.read_identities {bytes=bytes.saturating_add(identity.capacity());}
        bytes
    }
    pub fn capture(semantic_identity:&str,incoming_identity:&str,mut row:Class,sites:Vec<ClassOperand>)->io::Result<Self> {
        if sites.len()!=ClassReferenceSite::ALL.len(){return Err(io::Error::new(io::ErrorKind::InvalidData,"class recipe footprint incomplete"));}
        for site in ClassReferenceSite::ALL {site.write(&mut row,0);}
        let recipe_identity=identity(&row,&sites)?;
        let witness=ObjectWitness {semantic_identity:semantic_identity.to_owned(),recipe_identity,start:AllocationCounts::default(),allocation_mask:AllocationMask::NONE,
            symbol_ids:Vec::new().into(),string_ids:Vec::new().into(),debug_ids:Vec::new().into(),read_identities:vec![incoming_identity.to_owned()].into(),scalar_reads:Vec::new().into(),unresolved_debug:Vec::new().into()};
        if !witness.valid(){return Err(io::Error::new(io::ErrorKind::InvalidData,"class recipe identity invalid"));}
        Ok(Self {row,sites,witness})
    }
    pub fn valid(&self)->bool {self.sites.len()==ClassReferenceSite::ALL.len()&&self.witness.valid()
        &&identity(&self.row,&self.sites).is_ok_and(|identity|identity==self.witness.recipe_identity)
        &&ClassReferenceSite::ALL.iter().all(|site|site.read(&self.row)==0)}
    /// Resolve every site before returning a row. Failed optional cache recipes
    /// cause no class mutation; the caller preflights named interning effects.
    pub fn project(&self,semantic_identity:&str,incoming_identity:&str,incoming:&Class,current:&Class,base:&AllocationCounts,
        mut resolve:impl FnMut(ClassReferenceTable,&[u8])->Option<u32>)->Option<Class> {
        let reads=[incoming_identity.to_owned()];
        if !self.valid()||!self.witness.matches_observation(&WitnessObservation {semantic_identity,recipe_identity:&self.witness.recipe_identity,start:base.clone(),read_identities:&reads,scalar_reads:&[],unresolved_debug:&[]}){return None;}
        let mut row=self.row.clone();
        for (site,operand) in ClassReferenceSite::ALL.into_iter().zip(&self.sites) {
            let id=match operand {ClassOperand::Absent=>0xffff,ClassOperand::Incoming(source) if source.table()==site.table()=>source.read(incoming),
                ClassOperand::Current(source) if source.table()==site.table()=>source.read(current),
                ClassOperand::Owned(reference) if site.table()==ClassReferenceTable::List&&reference.table==OwnedTable::List=>reference.resolve(base)?,
                ClassOperand::Named {table,name} if *table==site.table()=>resolve(*table,name)?,_=>return None};
            site.write(&mut row,id);
        }Some(row)
    }
    pub fn named_sites(&self)->impl Iterator<Item=(ClassReferenceTable,&[u8])> {self.sites.iter().filter_map(|operand|match operand {ClassOperand::Named {table,name}=>Some((*table,name.as_slice())),_=>None})}
}
