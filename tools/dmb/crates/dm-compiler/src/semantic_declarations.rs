//! Declaration expression resolution over an allocation-independent owner model.
//! Wire tables are consulted only once to import the immutable builtin schema.
#[path = "analysis_model.rs"]
pub(super) mod analysis_model;
#[path="semantic_default_queries.rs"]
mod default_queries;
use super::*;
#[path="global_fields.rs"]
mod global_fields;
use global_fields::GlobalFields;
use std::cell::RefCell;
use std::sync::{Mutex, OnceLock};
use serde::{Serialize, Deserialize};
use std::sync::atomic::{AtomicU64,Ordering};
use sha2::{Digest, Sha256};

fn next_model_generation()->u64 {
    static GENERATION:AtomicU64=AtomicU64::new(1);
    GENERATION.fetch_add(1,Ordering::Relaxed)
}

#[derive(Clone,PartialEq,Serialize,Deserialize)]
struct Field {
    expression: Option<String>,
    constant: bool,
    override_only: bool,
    imported: Option<const_eval::Constant>,
}
#[derive(Clone, Default,Serialize,Deserialize)]
struct Owner {
    parent: Option<String>,
    fields: BTreeMap<String, Field>,
}
#[derive(Default,Clone)]
pub(super) struct DeclarationChanges {
    pub owners:BTreeSet<String>,
    pub globals:BTreeSet<String>,
}
#[derive(Default)]
pub(super) struct SemanticDeclarations {
    generation:u64,
    source_error:Mutex<Option<String>>,
    frontier_pin:Option<dm_store::RootPin>,
    frontier_directory:Option<Arc<owner_dag::FrontierDirectory>>,
    owners: im::HashMap<String, Arc<Owner>>,
    globals: GlobalFields,
    recipes: im::HashMap<String, String>,
    builtin_identity: String,
    builtins: Arc<BuiltinModel>,
    source_index:Option<Arc<owner_dag::SourceDeclarationIndex>>,
    previous_generation:Option<u64>,
    changes:DeclarationChanges,
}
#[path = "semantic_owner_dag.rs"]
mod owner_dag;
#[derive(Clone,Default,Serialize,Deserialize)]
struct BuiltinModel { owners:im::HashMap<String,Arc<Owner>>, globals:im::HashMap<String,Field> }
static QUERIES:AtomicU64=AtomicU64::new(0);
static HITS:AtomicU64=AtomicU64::new(0);
static MISSES:AtomicU64=AtomicU64::new(0);
pub(super) fn stats()->(u64,u64,u64) {(QUERIES.load(Ordering::Relaxed),HITS.load(Ordering::Relaxed),MISSES.load(Ordering::Relaxed))}
thread_local! {
    static ACTIVE: RefCell<Option<Arc<SemanticDeclarations>>> = const { RefCell::new(None) };
}
pub(super) struct ActiveModel(Option<Arc<SemanticDeclarations>>);
impl Drop for ActiveModel {
    fn drop(&mut self) { ACTIVE.with(|active| *active.borrow_mut() = self.0.take()); }
}
pub(super) fn activate(model: Arc<SemanticDeclarations>) -> ActiveModel {
    ActiveModel(ACTIVE.with(|active| active.replace(Some(model))))
}
pub(super) fn capture_active() -> Option<Arc<SemanticDeclarations>> {
    ACTIVE.with(|active| active.borrow().clone())
}
pub(super) fn activate_optional(model: Option<Arc<SemanticDeclarations>>) -> ActiveModel {
    ActiveModel(ACTIVE.with(|active| active.replace(model)))
}
/// None means no semantic model is installed (legacy isolated helper callers).
/// Some(None) is a witnessed missing/dynamic binding and never consults wire IDs.
pub(super) fn evaluate(source: &str, owner: Option<&str>, blocked: &HashSet<String>) -> Result<Option<Option<const_eval::Constant>>,String> {
    let Some(model)=ACTIVE.with(|active|active.borrow().clone())else{return Ok(None);};
    model.check_source_error()?;
    QUERIES.fetch_add(1,Ordering::Relaxed);
    let owner = owner.unwrap_or("");
    // Literal recipes are scope independent. Avoid polluting syntax/default
    // query caches with hundreds of thousands of repeated wire projections.
    if source=="null" {return Ok(Some(Some(const_eval::Constant::Null)));}
    if let Some(number)=literal_number(source) {return Ok(Some(Some(const_eval::Constant::Number(number))));}
    if source.starts_with('/') && source.bytes().all(|byte|byte.is_ascii_alphanumeric()||matches!(byte,b'/'|b'_')) {
        return Ok(Some(Some(const_eval::Constant::TypePath(source.to_owned()))));
    }
    if source.starts_with('\'')&&source.ends_with('\'') {return Ok(Some(None));}
    if source.starts_with('"')&&source.ends_with('"')&&source.len()>=2 {
        let text=&source[1..source.len()-1];
        if !text.bytes().any(|byte|matches!(byte,b'\\'|b'['|b'"')) {return Ok(Some(Some(const_eval::Constant::Text(text.to_owned()))));}
    }
    let name=expression_key(source,blocked);
    let key=(owner.to_owned(),name.clone());
    let candidate=value_cache().lock().unwrap_or_else(|error|error.into_inner()).entries.get(&key).map(|(record,_)|Arc::clone(record));
    if let Some(record)=candidate {
        if default_queries::validate(&model,&record)? {
            HITS.fetch_add(1,Ordering::Relaxed);
            return Ok(Some(record.value.clone()));
        }
    }
    MISSES.fetch_add(1,Ordering::Relaxed);
    let reads=RefCell::new(BTreeMap::new());
    let result=const_eval::evaluate(source, |name|model.resolve(owner,name,blocked,&mut HashSet::new(),&reads));
    model.check_source_error()?;
    model.retain_resolved(key,Arc::new(ResolvedValue {owner:owner.to_owned(),name,value:result.clone(),reads:reads.into_inner().into_iter().collect()}))?;
    Ok(Some(result))
}
// Rust accepts identifier spellings such as NaN/inf; DM must resolve those
// through the symbol model. Only authored numeric syntax bypasses dependencies.
fn literal_number(source:&str)->Option<f32> {
    if !source.bytes().any(|byte|byte.is_ascii_digit()) || !source.bytes().all(|byte|
        byte.is_ascii_digit() || matches!(byte,b'.'|b'+'|b'-'|b'e'|b'E')) { return None; }
    source.parse().ok()
}
/// Plan only the next physical allocation window. Workers share immutable
/// declaration roots and publish portable witnessed values; no wire IDs or
/// mutable DMB state enter this stage.
pub(super) fn prefetch_owner_defaults(items:&[&Item],plans:&[Arc<default_plans::OwnerDeclarationPlan>],closed:&[bool],workers:usize) {
    let Some(model)=capture_active() else {return;};
    let empty_set=HashSet::new();
    let empty=&empty_set;
    let jobs:Vec<_>=items.iter().zip(plans).enumerate().filter(|(index,_)|!closed.get(*index).copied().unwrap_or(false)).flat_map(|(_,(item,plan))| {
        plan.expressions.iter().filter_map(move |field|field.expression.as_deref()
            .filter(|source|!dependency_free_literal(source))
            .map(move |source|(item.header.trim(),source,if field.override_only {empty} else {&plan.mutable_names})))
    }).collect();
    let configured=dm_work::WorkLimits::configured();
    let limits=dm_work::WorkLimits {workers:workers.min(configured.workers).clamp(1,4),max_active_bytes:configured.max_active_bytes.min(8*1024*1024)};
    // A resident candidate is validated by the consuming query. Prefetch only
    // genuine candidate misses; do not replay every cached readset twice.
    let cache=value_cache().lock().unwrap_or_else(|error|error.into_inner());
    let jobs:Vec<_>=jobs.into_iter().filter(|(owner,source,blocked)|!cache.entries.contains_key(&(owner.to_string(),expression_key(source,blocked)))).collect();
    drop(cache);
    if jobs.is_empty() {return;}
    let _=dm_work::map_ordered(&jobs,limits,|(_,source,blocked)|source.len()+blocked.len()*64+256,|(owner,source,blocked)| {
        let _active=activate(Arc::clone(&model));
        let _=evaluate(source,Some(owner),blocked);
    });
}

fn dependency_free_literal(source:&str)->bool {
    source=="null" || literal_number(source).is_some()
        || (source.starts_with('/')&&source.bytes().all(|byte|byte.is_ascii_alphanumeric()||matches!(byte,b'/'|b'_')))
        || (source.starts_with('\'')&&source.ends_with('\''))
        || (source.starts_with('"')&&source.ends_with('"')&&source.len()>=2&&!source[1..source.len()-1].bytes().any(|byte|matches!(byte,b'\\'|b'['|b'"')))
}
fn expression_key(source:&str,blocked:&HashSet<String>)->String {
    let mut hash=Sha256::new();
    hash.update(b"default-expression-v1\0");
    hash.update((source.len() as u64).to_le_bytes());hash.update(source.as_bytes());
    let mut blocked:Vec<_>=blocked.iter().collect();blocked.sort();
    for name in blocked {hash.update((name.len() as u64).to_le_bytes());hash.update(name.as_bytes());}
    format!("\0expression:{:x}",hash.finalize())
}
impl SemanticDeclarations {
    pub(super) fn build(items:&[Item],modified:&[Item],builtin:&Dmb,builtin_image:&[u8],previous:Option<&Arc<Self>>,workers:usize)->Result<Arc<Self>,String> {
        owner_dag::build(items,modified,builtin,builtin_image,previous,workers)
    }
    pub(super) fn build_local_fragments(fragments:&[(usize,Arc<dm_syntax::AstFile>)],modified:&[Item],builtin:&Dmb,builtin_image:&[u8],previous:Option<&Arc<Self>>,workers:usize)->Result<Arc<Self>,String> {
        owner_dag::build_local_fragments(fragments,modified,builtin,builtin_image,previous,workers)
    }
    pub(super) fn authored_owner_plans(&self,items:&[&Item],workers:usize)->Result<Vec<Arc<default_plans::OwnerDeclarationPlan>>,String>{
        self.check_source_error()?;
        let mut plans=items.iter().map(|item|match &self.source_index{Some(index)=>index.owner_plan(item),None=>Ok(None)}).collect::<Result<Vec<_>,String>>()?;
        let missing:Vec<_>=items.iter().zip(&plans).filter_map(|(item,plan)|plan.is_none().then_some(*item)).collect();
        let mut derived=default_plans::owner_batch(&missing,workers).into_iter();
        Ok(plans.iter_mut().map(|plan|plan.take().unwrap_or_else(||derived.next().expect("missing ordered authored owner plan"))).collect())
    }
    pub(super) fn check_source_error(&self)->Result<(),String>{
        match &*self.source_error.lock().unwrap_or_else(|e|e.into_inner()){Some(error)=>Err(error.clone()),None=>Ok(())}
    }
    fn retain_resolved(&self,key:(String,String),record:Arc<ResolvedValue>)->Result<(),String>{
        // Admission and the first required error are serialized. A parallel
        // prefetch cannot publish a value after another worker failed its source.
        let error=self.source_error.lock().unwrap_or_else(|e|e.into_inner());
        if let Some(error)=error.as_ref(){return Err(error.clone());}
        retain_value(key,record);Ok(())
    }
    fn record_source_error(&self,error:String){
        self.source_error.lock().unwrap_or_else(|e|e.into_inner()).get_or_insert(error);
    }
    pub(super) fn restore_frontier(builtin:&Dmb,builtin_image:&[u8])->Option<Arc<Self>> {
        owner_dag::restore_frontier(builtin,builtin_image)
    }
    /// The recipe directory is authoritative; decoded owners are bounded
    /// optional working sets shared with ordinary owner derivation.
    fn owner_required(&self,path:&str)->Result<Option<Arc<Owner>>,String>{
        self.check_source_error()?;
        if let Some(owner)=self.owners.get(path){return Ok(Some(Arc::clone(owner)));}
        let Some(identity)=self.recipes.get(path)else{return Ok(None);};
        if let Some(owner)=owner_dag::load_owner(identity){return Ok(Some(owner));}
        let index=self.source_index.as_ref().ok_or("required owner source index absent")?;
        let plans=index.plans(path)?.ok_or("required owner source route absent")?;
        Ok(Some(owner_dag::owner_fragment(identity,self.builtins.owners.get(path),path,&plans)))
    }
    fn owner(&self,path:&str)->Option<Arc<Owner>>{
        match self.owner_required(path){Ok(owner)=>owner,Err(error)=>{self.record_source_error(error);None}}
    }
    pub(super) fn owner_recipe_identity(&self,path:&str)->Option<&str> {self.recipes.get(path).map(String::as_str)}
    pub(super) fn changes_from(&self,previous:Option<&Self>)->DeclarationChanges {
        if previous.is_some_and(|model|model.generation==self.generation) {return DeclarationChanges::default();}
        if previous.map(|model|model.generation)==self.previous_generation {return self.changes.clone();}
        // A caller which skipped generations cannot use a narrow certificate.
        // Exact symbolic recipe comparison supplies the conservative fallback.
        let owners=self.recipes.keys().chain(previous.into_iter().flat_map(|model|model.recipes.keys()))
            .filter(|path|self.recipes.get(*path)!=previous.and_then(|model|model.recipes.get(*path))).cloned().collect();
        let globals=self.globals.keys().chain(previous.into_iter().flat_map(|model|model.globals.keys()))
            .filter(|name|self.globals.identity(name)!=previous.map(|model|model.globals.identity(name)).unwrap_or_else(||field_identity(None))).cloned().collect();
        DeclarationChanges {owners,globals}
    }
    pub(super) fn resident_bytes(&self)->usize {
        let pin_bytes=self.frontier_pin.as_ref().map_or(0,dm_store::RootPin::retained_bytes)+self.frontier_directory.as_ref().map_or(0,|directory|directory.resident_bytes());
        let map_charge=self.owners.keys().map(|path|path.capacity()+96).sum::<usize>()
            +self.globals.retained_bytes()
            +self.recipes.iter().map(|(path,key)|path.capacity()+key.capacity()+96).sum::<usize>()+self.builtin_identity.capacity();
        let owners=self.owners.values().map(|owner|owner_dag::charge(owner).div_ceil(Arc::strong_count(owner).max(1))).sum::<usize>();
        pin_bytes+map_charge+owners+self.changes.owners.iter().chain(&self.changes.globals).map(|name|name.capacity()+64).sum::<usize>()+self.source_index.as_ref().map_or(0,|index|index.resident_bytes())
    }
    fn global_field(&self,name:&str)->Option<Field>{
        match self.globals.get(name){Ok(field)=>field,Err(error)=>{self.record_source_error(error);None}}
    }
    fn resolve(&self,owner:&str,name:&str,blocked:&HashSet<String>,active:&mut HashSet<(String,String)>,reads:&RefCell<BTreeMap<SemanticRead,String>>) -> Option<const_eval::Constant> {
        if let Some((path,field))=name.split_once("::") {return self.field(path,field,true,active,reads);}
        if blocked.contains(name) {return None;}
        let mut path=owner.to_owned();
        let mut visited=HashSet::new();
        while !path.is_empty() && visited.insert(path.clone()) {
            self.observe(SemanticRead::Field(path.to_owned(),name.to_owned()),reads);
            self.observe(SemanticRead::Parent(path.to_owned()),reads);
            let Some(scope)=self.owner(&path) else {
                path = lexical_parent(&path)?.to_owned();
                continue;
            };
            if let Some(field)=scope.fields.get(name) {
                let constant = field.constant || (field.override_only && self.inherited_constant(scope.parent.as_deref(), name, reads));
                return if constant {self.value(&path,name,field,active,reads)} else {None};
            }
            path=scope.parent.clone().unwrap_or_default();
        }
        self.observe(SemanticRead::Global(name.to_owned()),reads);
        if let Some(field)=self.global_field(name) {
            return if field.constant {self.value("",name,&field,active,reads)} else {None};
        }
        self.observe(SemanticRead::Builtin(name.to_owned()),reads);
        builtin_constant(name)
    }
    fn field(&self,path:&str,name:&str,allow_mutable:bool,active:&mut HashSet<(String,String)>,reads:&RefCell<BTreeMap<SemanticRead,String>>) -> Option<const_eval::Constant> {
        let mut path=path.to_owned();
        let mut visited=HashSet::new();
        while visited.insert(path.clone()) {
            self.observe(SemanticRead::Field(path.to_owned(),name.to_owned()),reads);
            self.observe(SemanticRead::Parent(path.to_owned()),reads);
            let Some(scope)=self.owner(&path) else {
                path=lexical_parent(&path)?.to_owned();
                continue;
            };
            if let Some(field)=scope.fields.get(name) {
                return if allow_mutable||field.constant {self.value(&path,name,field,active,reads)} else {None};
            }
            path=scope.parent.clone()?;
        }
        None
    }
    fn inherited_constant(&self,path:Option<&str>,name:&str,reads:&RefCell<BTreeMap<SemanticRead,String>>)->bool {
        let mut path=path.map(str::to_owned);let mut visited=HashSet::new();
        while let Some(current)=path {
            if !visited.insert(current.clone()){return false;}
            self.observe(SemanticRead::Field(current.clone(),name.to_owned()),reads);
            self.observe(SemanticRead::Parent(current.clone()),reads);
            let Some(owner)=self.owner(&current) else {path=lexical_parent(&current).map(str::to_owned);continue;};
            if let Some(field)=owner.fields.get(name){if field.constant{return true;}if !field.override_only{return false;}}
            path=owner.parent.clone();
        }
        false
    }
    fn observe(&self, key:SemanticRead, reads:&RefCell<BTreeMap<SemanticRead,String>>) {
        let identity=self.read_identity(&key);crate::observed_dependencies::record(&mut reads.borrow_mut(),key,identity);
    }
    fn read_identity_required(&self,key:&SemanticRead)->Result<String,String>{
        self.check_source_error()?;let identity=self.read_identity(key);self.check_source_error()?;Ok(identity)
    }
    fn read_identity(&self,key:&SemanticRead)->String {
        match key {
            SemanticRead::Field(path,name)=>self.owner(path).map(|owner|field_identity(owner.fields.get(name))).unwrap_or_else(||field_identity(None)),
            SemanticRead::Global(name)=>self.globals.identity(name),
            SemanticRead::Parent(path)=>self.owner(path).map(|owner|format!("owner:{}",owner.parent.as_deref().unwrap_or(""))).unwrap_or_else(||"missing".to_owned()),
            SemanticRead::Builtin(name)=>field_identity(Some(&Field {expression:None,constant:true,override_only:false,imported:builtin_constant(name)})),
        }
    }
    fn value(&self,owner:&str,name:&str,field:&Field,active:&mut HashSet<(String,String)>,reads:&RefCell<BTreeMap<SemanticRead,String>>) -> Option<const_eval::Constant> {
        if self.check_source_error().is_err(){return None;}
        let key=(owner.to_owned(),name.to_owned());
        if !active.insert(key.clone()) {return None;}
        let candidate=value_cache().lock().unwrap_or_else(|error|error.into_inner()).entries.get(&key).map(|(record,_)|Arc::clone(record));
        if let Some(record)=candidate {
            let valid=match default_queries::validate(self,&record){Ok(valid)=>valid,Err(error)=>{self.record_source_error(error);active.remove(&key);return None;}};
            if valid {
                HITS.fetch_add(1,Ordering::Relaxed);
                reads.borrow_mut().extend(record.reads.iter().cloned());
                active.remove(&key);return record.value.clone();
            }
        }
        MISSES.fetch_add(1,Ordering::Relaxed);
        let local=RefCell::new(BTreeMap::new());
        self.observe(if owner.is_empty() {SemanticRead::Global(name.to_owned())} else {SemanticRead::Field(owner.to_owned(),name.to_owned())},&local);
        let result = match &field.expression {
            Some(expression)=>{
                let active=RefCell::new(&mut *active);
                const_eval::evaluate(expression,|name|self.resolve(owner,name,&HashSet::new(),&mut **active.borrow_mut(),&local))
            },
            None=>field.imported.clone(),
        };
        active.remove(&key);
        let observations:Vec<_>=local.into_inner().into_iter().collect();
        reads.borrow_mut().extend(observations.iter().cloned());
        if self.check_source_error().is_err(){return None;}
        let record=Arc::new(ResolvedValue {owner:owner.to_owned(),name:name.to_owned(),value:result.clone(),reads:observations});
        if self.retain_resolved(key,Arc::clone(&record)).is_err(){return None;}
        result
    }

}

fn lexical_parent(path:&str)->Option<&str> {
    if path == "/datum" { return None; }
    Some(path.rsplit_once('/').map(|(parent,_)|parent).filter(|parent|!parent.is_empty()).unwrap_or("/datum"))
}

pub(super) fn resident_bytes()->usize {
    let values = value_cache().lock().unwrap_or_else(|error|error.into_inner());
    values.bytes + values.pending_bytes + values.packed.as_ref().map_or(0,dm_store::PackedRecords::retained_index_bytes)+default_plans::persistent_index_bytes() + owner_dag::resident_bytes() + default_queries::resident_bytes() + declaration_operations::resident_bytes()
}
/// Auxiliary process cache trimming drops indexes only; active requests retain
/// their immutable owner Arcs until completion.
pub(super) fn trim_to(max_bytes:usize) {
    default_plans::trim_persistent_indexes();
    owner_dag::trim_to(max_bytes/3);
    if declaration_operations::resident_bytes()>max_bytes/16 {declaration_operations::trim();}
    if default_queries::resident_bytes()>max_bytes/6 { default_queries::reset(); }
    let mut values=value_cache().lock().unwrap_or_else(|error|error.into_inner());
    flush_values(&mut values);if let Some(store)=&values.packed{store.clear_index_cache();}
    while values.bytes>max_bytes/2 {
        let Some(key)=values.entries.keys().next().cloned() else {break};
        if let Some((_,old))=values.entries.remove(&key) {values.bytes=values.bytes.saturating_sub(old);}
    }
}

#[derive(Clone, Ord, PartialOrd, Eq, PartialEq, Serialize, Deserialize)]
enum SemanticRead { Field(String,String), Parent(String), Global(String), Builtin(String) }
#[derive(Serialize, Deserialize)]
struct ResolvedValue { owner:String, name:String, value:Option<const_eval::Constant>, reads:Vec<(SemanticRead,String)> }
#[derive(Default)]
struct ValueArtifacts {
    root:Option<std::path::PathBuf>,store:Option<dm_store::Store>,packed:Option<dm_store::PackedRecords>,
    entries:BTreeMap<(String,String),(Arc<ResolvedValue>,usize)>,bytes:usize,
    pending:Vec<(String,Vec<u8>)>,pending_bytes:usize,
}
fn value_cache()->&'static Mutex<ValueArtifacts> {
    static VALUES:OnceLock<Mutex<ValueArtifacts>>=OnceLock::new();
    VALUES.get_or_init(||Mutex::new(ValueArtifacts::default()))
}
fn value_namespace()->String {format!("resolved-owner-defaults-v1-{}",env!("DM_EMISSION_FINGERPRINT"))}
fn field_identity(field:Option<&Field>)->String {
    let Some(field)=field else {return "missing".to_owned()};
    let mut hash=Sha256::new();
    hash.update([field.constant as u8,field.override_only as u8,field.expression.is_some() as u8]);
    let expression=field.expression.as_deref().unwrap_or("");hash.update((expression.len() as u64).to_le_bytes());hash.update(expression);
    match &field.imported {
        None=>hash.update([0]),Some(const_eval::Constant::Null)=>hash.update([1]),
        Some(const_eval::Constant::Number(number))=>{hash.update([2]);hash.update(number.to_bits().to_le_bytes());},
        Some(const_eval::Constant::Text(text))=>{hash.update([3]);hash.update(text);},
        Some(const_eval::Constant::EncodedText(text))=>{hash.update([4]);hash.update(text);},
        Some(const_eval::Constant::TypePath(path))=>{hash.update([5]);hash.update(path);},
    }
    format!("{:x}",hash.finalize())
}
fn flush_values(cache:&mut ValueArtifacts) {
    if cache.pending.is_empty(){return;}
    let Some(store)=&cache.packed else {cache.pending.clear();cache.pending_bytes=0;return;};
    if matches!(store.write_many(&cache.pending,None),Ok(dm_store::Commit::Applied)) {cache.pending.clear();cache.pending_bytes=0;}
}
pub(super) fn bind_cache(root:&std::path::Path) {
    owner_dag::bind(root,None);
    bind_values(root);
}
pub(super) fn bind_cache_scoped(root:&std::path::Path,scope:&str){
    owner_dag::bind(root,Some(scope));
    bind_values(root);
}
fn bind_values(root:&std::path::Path){
    let mut cache=value_cache().lock().unwrap_or_else(|error|error.into_inner());
    if cache.root.as_deref()==Some(root) {return;}
    default_queries::reset();
    flush_values(&mut cache);
    let store=dm_store::Store::open(root.join("resolved-declarations.redb")).ok();let packed=store.clone().and_then(|store|dm_store::PackedRecords::new(store,format!("{}-packed-v1",value_namespace())).ok());
    let next=ValueArtifacts {root:Some(root.to_owned()),store,packed,..Default::default()};
    *cache=next;
}
pub(super) fn flush_cache() {owner_dag::flush();flush_values(&mut value_cache().lock().unwrap_or_else(|error|error.into_inner()));}
fn retain_value(key:(String,String),record:Arc<ResolvedValue>) {
    let Ok(bytes)=serde_json::to_vec(record.as_ref()) else {return;};
    if bytes.len()>1024*1024 {return;}
    let size=bytes.len()*3+128;
    let mut cache=value_cache().lock().unwrap_or_else(|error|error.into_inner());
    if let Some((_,old))=cache.entries.remove(&key) {cache.bytes=cache.bytes.saturating_sub(old);}
    while cache.bytes.saturating_add(size)>32*1024*1024 {
        let Some(key)=cache.entries.keys().next().cloned() else {break;};
        if let Some((_,old))=cache.entries.remove(&key) {cache.bytes=cache.bytes.saturating_sub(old);}
    }
    cache.bytes+=size;cache.entries.insert(key.clone(),(record,size));
    if cache.store.is_some() {
        let identity=format!("{:x}",Sha256::digest(serde_json::to_vec(&key).unwrap_or_default()));
        let charge=bytes.len()+identity.len()+64;if cache.pending_bytes.saturating_add(charge)>4*1024*1024 {flush_values(&mut cache);}
        if cache.pending_bytes.saturating_add(charge)<=4*1024*1024{cache.pending.push((identity,bytes));cache.pending_bytes+=charge;}
    }
}

/// Bulk addressed restore in authored owner order. Entries absent from this
/// revision are neither fetched nor decoded. The cache remains optional.
fn hydrate_values(model:&SemanticDeclarations,changed_owners:Option<&BTreeSet<String>>,globals_changed:bool) {
    let mut cache=value_cache().lock().unwrap_or_else(|error|error.into_inner());
    let Some(store)=cache.store.clone() else {return;};let packed=cache.packed.clone();
    let mut slots:Vec<_>=model.owners.iter().filter(|(owner,_)|changed_owners.is_none_or(|changed|changed.contains(*owner))).flat_map(|(owner,scope)|scope.fields.keys().map(move|name|(owner.clone(),name.clone())))
        .chain(model.globals.keys().filter(|_|globals_changed).map(|name|(String::new(),name.clone()))).filter(|key|!cache.entries.contains_key(key)).collect();
    for (owner,scope) in model.owners.iter().filter(|(owner,_)|changed_owners.is_none_or(|changed|changed.contains(*owner))) {
        let blocked:HashSet<_>=scope.fields.iter().filter(|(_,field)|!field.constant).map(|(name,_)|name.clone()).collect();
        for field in scope.fields.values() {
            if let Some(source)=field.expression.as_deref().filter(|source|!dependency_free_literal(source)) {
                slots.push((owner.clone(),expression_key(source,&HashSet::new())));
                slots.push((owner.clone(),expression_key(source,&blocked)));
            }
        }
    }
    // Expression cache hydration is optional. Global fields stay on their
    // producer source until actual evaluation; do not decode every expression
    // merely to prefetch optional cached values during a cold restore.
    slots.sort();slots.dedup();
    slots.retain(|key|!cache.entries.contains_key(key));
    for slots in slots.chunks(4096) {
        let keys:Vec<_>=slots.iter().map(|key|dm_store::Key::new(value_namespace(),format!("{:x}",Sha256::digest(serde_json::to_vec(key).unwrap_or_default())))).collect();
        let mut restored=Vec::with_capacity(keys.len());default_plans::read_named_stage(packed.as_ref(),&store,&keys,1024*1024,8*1024*1024,&mut |_,bytes|restored.push(bytes));
        for (key,bytes) in slots.iter().zip(restored) {
            let Some(bytes)=bytes else {continue;};
            let Ok(record)=serde_json::from_slice::<ResolvedValue>(&bytes) else {continue;};
            if record.owner!=key.0||record.name!=key.1 {continue;}
            let size=bytes.len()*3+128;
            if size>32*1024*1024 {continue;}
            while cache.bytes.saturating_add(size)>32*1024*1024 {
                let Some(key)=cache.entries.keys().next().cloned() else {break;};
                if let Some((_,old))=cache.entries.remove(&key) {cache.bytes=cache.bytes.saturating_sub(old);}
            }
            if let Some((_,old))=cache.entries.remove(key) {cache.bytes=cache.bytes.saturating_sub(old);}
            cache.bytes+=size;cache.entries.insert(key.clone(),(Arc::new(record),size));
        }
    }
}
