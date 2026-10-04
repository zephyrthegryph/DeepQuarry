//! Salsa validity queries fed by the exact portable observations persisted with
//! resolved defaults. Evaluation remains in the semantic resolver.
use super::*;
use salsa::Setter as _;
#[salsa::input]
struct ObservedInput { #[returns(ref)] value: String }
#[salsa::input]
struct DefaultInput {
    #[returns(ref)] expected: Vec<String>,
    #[returns(ref)] inputs: Vec<ObservedInput>,
}
#[salsa::db]
trait DefaultDb: salsa::Database {}
#[salsa::db]
#[derive(Clone,Default)]
struct Database { storage:salsa::Storage<Self> }
#[salsa::db]
impl salsa::Database for Database {}
#[salsa::db]
impl DefaultDb for Database {}
#[salsa::tracked]
fn valid(db:&dyn DefaultDb,input:DefaultInput)->bool {
    let expected=input.expected(db);
    let inputs=input.inputs(db);
    inputs.len()==expected.len() && crate::observed_dependencies::validate(
        inputs.iter().zip(expected.iter()), |input|input.value(db))
}
struct Candidate { record:Arc<ResolvedValue>, input:DefaultInput, admitted:Option<(u64,u64,u64)> }
struct Queries {
    db:Database, candidates:BTreeMap<(String,String),Candidate>,
    observed:BTreeMap<SemanticRead,(ObservedInput,u64)>, bytes:usize, origin:Option<u64>, epoch:Option<u64>,
}
// Each reset has a non-recycled origin. Overflow disables the optional receipt
// permanently; it never wraps into a license for an older arena or admission.
impl Default for Queries{fn default()->Self{
 static ORIGIN:std::sync::atomic::AtomicU64=std::sync::atomic::AtomicU64::new(1);
 let origin=ORIGIN.fetch_update(std::sync::atomic::Ordering::AcqRel,std::sync::atomic::Ordering::Acquire,|value|value.checked_add(1)).ok();
 Self{db:Default::default(),candidates:Default::default(),observed:Default::default(),bytes:std::mem::size_of::<Self>(),origin,epoch:Some(0)}
}}
impl Queries{
 fn changed(&mut self){self.epoch=self.epoch.and_then(|epoch|epoch.checked_add(1));}
 fn receipt(&self,generation:u64)->Option<(u64,u64,u64)>{Some((self.origin?,self.epoch?,generation))}
}
// Identities are gathered successfully before this arena mutation boundary.
fn input_for(queries:&mut Queries,model:&SemanticDeclarations,key:&SemanticRead,current:String)->Result<ObservedInput,String> {
    model.check_source_error()?;
    if let Some((input,generation))=queries.observed.get(key).copied() {
        if generation!=model.generation {
            queries.changed();
            if input.value(&queries.db)!=&current {input.set_value(&mut queries.db).to(current);}
            queries.observed.get_mut(key).unwrap().1=model.generation;
        }
        return Ok(input);
    }
    let charge=128+current.len()+match key {
        SemanticRead::Field(owner,name)=>owner.len()+name.len(),
        SemanticRead::Parent(owner)|SemanticRead::Global(owner)|SemanticRead::Builtin(owner)=>owner.len(),
    };
    queries.changed();
    let input=ObservedInput::new(&queries.db,current);
    queries.bytes+=charge;
    queries.observed.insert(key.clone(),(input,model.generation));
    Ok(input)
}
fn queries()->&'static Mutex<Queries> {
    static QUERIES:OnceLock<Mutex<Queries>>=OnceLock::new();
    QUERIES.get_or_init(||Mutex::new(Queries::default()))
}
pub(super) fn reset() { *queries().lock().unwrap_or_else(|e|e.into_inner())=Queries::default(); }
pub(super) fn resident_bytes()->usize { queries().lock().unwrap_or_else(|e|e.into_inner()).bytes }
pub(super) fn validate(model:&SemanticDeclarations,record:&Arc<ResolvedValue>)->Result<bool,String> {
    model.check_source_error()?;
    // Literal/closed expressions have no edges to invalidate. Their source is
    // already part of the portable candidate key; no Salsa arena is needed.
    if record.reads.is_empty() {return Ok(true);}
    // A complete immutable model generation admitted these reads at this exact
    // arena origin/input epoch. Any other producer admission revokes the receipt.
    // Keep its current-generation fast path; cold IO never holds the arena lock.
    {let queries=queries().lock().unwrap_or_else(|e|e.into_inner());
     if let Some(candidate)=queries.candidates.get(&(record.owner.clone(),record.name.clone())){
      if Arc::ptr_eq(&candidate.record,record)&&queries.receipt(model.generation).is_some_and(|receipt|candidate.admitted==Some(receipt)){
       model.check_source_error()?;return Ok(*valid(&queries.db,candidate.input));
      }
     }
    }
    // Failed observations must not publish unavailable identities or candidates.
    let mut current=Vec::new();let mut scratch=0usize;
    for (key,_) in &record.reads {let value=model.read_identity_required(key)?;scratch=scratch.saturating_add(value.capacity()+128);if scratch>16*1024*1024{model.check_source_error()?;return Ok(false);}current.push(value);}
    model.check_source_error()?;
    let key=(record.owner.clone(),record.name.clone());
    let mut queries=queries().lock().unwrap_or_else(|e|e.into_inner());
    model.check_source_error()?;
    let same=queries.candidates.get(&key).is_some_and(|candidate|Arc::ptr_eq(&candidate.record,record));
    if !same {
        // Salsa arena inputs cannot be individually freed. Bound the arena and
        // rebuild only its optional memo layer when replacing many candidates.
        let charge=record.reads.iter().map(|(key,value)|128+value.len()+match key {
            SemanticRead::Field(owner,name)=>owner.len()+name.len(),
            SemanticRead::Parent(owner)|SemanticRead::Global(owner)|SemanticRead::Builtin(owner)=>owner.len(),
        }).sum::<usize>()+256+std::mem::size_of::<Candidate>();
        let admission=charge.saturating_add(scratch).saturating_add(256);
        if admission>16*1024*1024{return Ok(false);}
        if queries.bytes.saturating_add(admission)>16*1024*1024 { *queries=Queries::default(); }
        let inputs=record.reads.iter().zip(&current).map(|((key,_),value)|input_for(&mut queries,model,key,value.clone())).collect::<Result<Vec<_>,String>>()?;
        let expected=record.reads.iter().map(|(_,value)|value.clone()).collect();
        queries.changed();
        let input=DefaultInput::new(&queries.db,expected,inputs);
        queries.bytes+=charge;
        queries.candidates.insert(key.clone(),Candidate {record:Arc::clone(record),input,admitted:None});
    }
    let input=queries.candidates[&key].input;
    // Shared stage facts are refreshed once for each immutable model generation.
    // Monotonic generation IDs avoid allocator address reuse across cold starts.
    for ((key,_),value) in record.reads.iter().zip(current) { input_for(&mut queries,model,key,value)?; }
    model.check_source_error()?;
    let result=*valid(&queries.db,input);
    let admitted=queries.receipt(model.generation);
    queries.candidates.get_mut(&key).expect("admitted candidate").admitted=admitted;
    Ok(result)
}
