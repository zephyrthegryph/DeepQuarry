//! Persistent owner recipes and immutable declaration-map roots. Body syntax,
//! offsets and physical allocation IDs never enter these nodes.
use super::*;
use dm_store::{Store,Key,Change};
#[path="project_graph_msgpack_budget.rs"]
mod source_budget;
const LIMIT:usize=32*1024*1024;
// Matches the common atomic pin window; two ordinary parent rows per source
// still fit the existing128-row parent queue. Byte/stage guards rotate earlier.
const SOURCE_ROOT_WINDOW:usize=64;
#[derive(Default)]
struct Artifacts {
    root:Option<std::path::PathBuf>,store:Option<Store>,packed:BTreeMap<String,dm_store::PackedRecords>,
    owners:BTreeMap<String,(Arc<Owner>,usize)>,seeds:BTreeMap<String,(Arc<BuiltinModel>,usize)>,
    missing:BTreeSet<String>,bytes:usize,pending:Vec<(Key,Vec<u8>)>,pending_bytes:usize,
}
fn artifacts()->&'static Mutex<Artifacts> {
    static CACHE:OnceLock<Mutex<Artifacts>>=OnceLock::new();
    CACHE.get_or_init(||Mutex::new(Artifacts::default()))
}
fn namespace()->String {format!("symbolic-owner-recipes-v2-{}",env!("DM_EMISSION_FINGERPRINT"))}
fn seeds_namespace()->String {format!("symbolic-builtin-schema-v1-{}",env!("DM_EMISSION_FINGERPRINT"))}
/// Session-owned publication capability. A later worker bind cannot redirect it.
pub(crate) struct SemanticArtifactContext {
    store:Store,
    packed:BTreeMap<String,dm_store::PackedRecords>,
    publisher:Option<Arc<Mutex<dm_store::ScopedRootPublisher>>>,
    empty_fields:Mutex<Option<GlobalFields>>,
    source_writer:Mutex<Option<Arc<SourcePublication>>>,
    source_publication_gate:Mutex<()>,
}
struct SourcePublication {
    store:Store,
    query:dm_store::QueryResults,
    packed:dm_store::PackedRecords,
    state:Mutex<SourcePublicationState>,
}
struct SourcePublicationState {
    stage:Option<Arc<dm_store::ProducerStage>>,
    roots:Vec<Key>,
    pins:Vec<dm_store::RootPin>,
    plans:Vec<dm_store::QueryResultRecord>,
    rows:Vec<(String,Vec<u8>)>,
    edges:BTreeMap<Key,Vec<Key>>,
    pending_bytes:usize,
    lease:SourceLease,
    bytes:usize,
}
impl SourcePublication {
    fn stage(&self)->Result<Arc<dm_store::ProducerStage>,String>{
        self.state.lock().unwrap_or_else(|e|e.into_inner()).stage.clone().ok_or_else(||"source publication window already closed".into())
    }
    fn bytes(&self)->usize{self.state.lock().unwrap_or_else(|e|e.into_inner()).bytes}
    fn owns(&self,key:&Key)->bool{
        let state=self.state.lock().unwrap_or_else(|e|e.into_inner());
        state.stage.as_ref().is_some_and(|stage|stage.owns(key))||state.pins.iter().any(|pin|pin.root()==key)
    }
    fn pin(&self,key:&Key)->Option<dm_store::RootPin>{self.state.lock().unwrap_or_else(|e|e.into_inner()).pins.iter().find(|pin|pin.root()==key).cloned()}
    // Planned descriptors are private construction metadata. No source handle
    // is returned by shards_for until finish has applied leaves and parents.
    fn refresh(state:&mut SourcePublicationState)->Result<(),String>{
        let next=state.stage.as_ref().map_or(0,|stage|stage.retained_bytes())+state.pending_bytes
            +state.roots.capacity()*std::mem::size_of::<Key>()+state.roots.iter().map(|key|key.namespace.capacity()+key.name.capacity()).sum::<usize>()+256;
        let old=state.bytes;
        if !resize_source(&mut state.lease,old,next){return Err("source publication window exceeds working admission".into());}
        state.bytes=next;Ok(())
    }
    fn flush_locked(&self,state:&mut SourcePublicationState)->Result<(),String>{
        let stage=state.stage.as_ref().ok_or("source publication window already closed")?;
        // Keep all buffers and the live stage on failure. A later retry may
        // reapply exact immutable leaves but cannot publish missing ownership.
        if !state.plans.is_empty(){self.query.publish_owned(&state.plans,stage,None).map_err(|e|e.to_string())?;}
        if !state.rows.is_empty()&&self.packed.write_many_owned(&state.rows,&state.edges,stage,None).map_err(|e|e.to_string())?!=dm_store::Commit::Applied{return Err("source cohort parent publication conflicted".into());}
        if std::env::var_os("DM_BUILD_TRACE").is_some()&&(!state.plans.is_empty()||!state.rows.is_empty()){
            eprintln!("DM_BUILD_TRACE source publication cohort: plans={} parents={} bytes={}",state.plans.len(),state.rows.len(),state.pending_bytes);
        }
        state.plans=Vec::new();state.rows=Vec::new();state.edges=BTreeMap::new();state.pending_bytes=0;
        Self::refresh(state)
    }
    fn flush(&self)->Result<(),String>{let mut state=self.state.lock().unwrap_or_else(|e|e.into_inner());self.flush_locked(&mut state)}
    fn publish_plans(&self,records:Vec<dm_store::QueryResultRecord>,defer:bool)->Result<Vec<dm_store::QueryResultDescriptor>,String>{
        let mut state=self.state.lock().unwrap_or_else(|e|e.into_inner());
        let charge=records.iter().map(|record|record.payload.capacity()+record.key.capacity()+512).sum::<usize>();
        if !defer||charge>2*1024*1024{
            self.flush_locked(&mut state)?;
            return self.query.publish_owned(&records,state.stage.as_ref().ok_or("source publication window closed")?,None).map_err(|e|e.to_string());
        }
        if state.pending_bytes.saturating_add(charge)>2*1024*1024||state.plans.len()+records.len()>512{self.flush_locked(&mut state)?;}
        let descriptors=records.iter().map(|record|self.query.planned_descriptor(record).map_err(|e|e.to_string())).collect::<Result<Vec<_>,_>>()?;
        let old_pending=state.pending_bytes;state.pending_bytes=state.pending_bytes.saturating_add(charge);
        if let Err(error)=Self::refresh(&mut state){state.pending_bytes=old_pending;return Err(error);}
        for record in records{
            if let Some(prior)=state.plans.iter().find(|prior|prior.key==record.key){
                if prior.payload!=record.payload{return Err("current source owner identity produced different payloads".into());}
            }else{state.plans.push(record);}
        }
        Ok(descriptors)
    }
    fn publish_parents(&self,rows:Vec<(String,Vec<u8>)>,edges:BTreeMap<Key,Vec<Key>>,defer:bool)->Result<(),String>{
        let mut state=self.state.lock().unwrap_or_else(|e|e.into_inner());
        let charge=rows.iter().map(|(name,bytes)|name.capacity()+bytes.capacity()+256).sum::<usize>()
            +edges.iter().map(|(key,children)|key.namespace.capacity()+key.name.capacity()+256+children.capacity()*std::mem::size_of::<Key>()+children.iter().map(|key|key.namespace.capacity()+key.name.capacity()+64).sum::<usize>()).sum::<usize>();
        if !defer||charge>2*1024*1024{
            self.flush_locked(&mut state)?;
            if self.packed.write_many_owned(&rows,&edges,state.stage.as_ref().ok_or("source publication window closed")?,None).map_err(|e|e.to_string())?!=dm_store::Commit::Applied{return Err("source shard publication conflicted".into());}return Ok(());
        }
        if state.pending_bytes.saturating_add(charge)>2*1024*1024||state.rows.len()+rows.len()>128{self.flush_locked(&mut state)?;}
        let old_pending=state.pending_bytes;state.pending_bytes=state.pending_bytes.saturating_add(charge);
        if let Err(error)=Self::refresh(&mut state){state.pending_bytes=old_pending;return Err(error);}
        for row in rows{
            if let Some(prior)=state.rows.iter().find(|prior|prior.0==row.0){if prior.1!=row.1{return Err("current source head identity produced different payloads".into());}}
            else{state.rows.push(row);}
        }
        for(key,children)in edges{if let Some(prior)=state.edges.get(&key){if prior!=&children{return Err("current source parent dependency mismatch".into());}}else{state.edges.insert(key,children);}}
        Ok(())
    }
    fn record(&self,key:Key)->Result<(),String>{
        let mut state=self.state.lock().unwrap_or_else(|e|e.into_inner());
        if !state.roots.contains(&key){state.roots.push(key);}
        Self::refresh(&mut state)
    }
    fn finish(&self)->Result<(),String>{
        let mut state=self.state.lock().unwrap_or_else(|e|e.into_inner());
        let Some(stage)=state.stage.clone()else{return Ok(());};
        self.flush_locked(&mut state)?;
        if state.roots.len()>SOURCE_ROOT_WINDOW{return Err("source publication root window exceeds64".into());}
        let witnesses=self.store.witness_many(&state.roots,128*1024,None).map_err(|e|e.to_string())?;
        if witnesses.len()!=state.roots.len()||witnesses.iter().any(|row|row.value_digest.is_none()){return Err("published source window disappeared".into());}
        let next=state.bytes+state.roots.iter().map(|key|key.namespace.len()+key.name.len()+2048).sum::<usize>()+8192;
        let old=state.bytes;
        if !resize_source(&mut state.lease,old,next){return Err("source pin window exceeds working admission".into());}
        state.bytes=next;
        let pins=self.store.pin_named_roots(&witnesses,None).map_err(|e|e.to_string())?;
        if pins.len()!=state.roots.len(){return Err("source pin window incomplete".into());}
        // All issued pins share one release owner. Charge that common backing
        // once, plus each additional Pin's source witness and fixed structure.
        let pin_bytes=pins.first().map_or(0,dm_store::RootPin::retained_bytes)+pins.iter().skip(1).map(|pin|256+pin.root().namespace.capacity()+pin.root().name.capacity()+64).sum::<usize>()+pins.capacity()*std::mem::size_of::<dm_store::RootPin>()+256;
        state.pins=pins;
        stage.mark_complete_packed_members(None).map_err(|e|e.to_string())?;
        state.stage=None;state.roots=Vec::new();
        drop(stage);
        let old=state.bytes;
        if !resize_source(&mut state.lease,old,pin_bytes){return Err("source pin metadata exceeds working admission".into());}
        state.bytes=pin_bytes;Ok(())
    }
}
impl SemanticArtifactContext {
    pub(crate) fn resident_bytes(&self)->usize {
        std::mem::size_of::<Self>()+self.packed.iter().map(|(key,records)|key.capacity()+96+records.retained_index_bytes()).sum::<usize>()
            +self.publisher.as_ref().map_or(0,|publisher|publisher.lock().unwrap_or_else(|error|error.into_inner()).retained_bytes())
            +self.empty_fields.lock().unwrap_or_else(|error|error.into_inner()).as_ref().map_or(0,GlobalFields::retained_bytes)
            +self.source_writer.lock().unwrap_or_else(|e|e.into_inner()).as_ref().map_or(0,|window|window.bytes())
    }
    fn source_publication(&self)->Result<Arc<SourcePublication>,String>{
        let mut writer=self.source_writer.lock().unwrap_or_else(|e|e.into_inner());
        if let Some(current)=writer.as_ref(){
            let state=current.state.lock().unwrap_or_else(|e|e.into_inner());
            let rotate=state.stage.is_none()||state.roots.len()>=SOURCE_ROOT_WINDOW||state.stage.as_ref().is_some_and(|stage|stage.owned_member_count()>=2048||stage.retained_bytes()>=4*1024*1024);
            drop(state);
            if !rotate{return Ok(Arc::clone(current));}
            current.finish()?;
        }
        let stage=Arc::new(self.store.begin_producer_stage(None).map_err(|e|e.to_string())?);
        let bytes=stage.retained_bytes()+256;
        let lease=reserve_source(bytes).ok_or("source publication stage exceeds working admission")?;
        let current=Arc::new(SourcePublication{store:self.store.clone(),query:dm_store::QueryResults::new(self.store.clone(),source_plan_namespace()).map_err(|e|e.to_string())?,packed:self.packed.get(&shard_namespace()).cloned().ok_or("source packed publisher absent")?,state:Mutex::new(SourcePublicationState{stage:Some(stage),roots:Vec::new(),pins:Vec::new(),plans:Vec::new(),rows:Vec::new(),edges:BTreeMap::new(),pending_bytes:0,lease,bytes})});
        *writer=Some(Arc::clone(&current));Ok(current)
    }
    fn finish_source_publication(&self)->Result<(),String>{
        let _operation=self.source_publication_gate.lock().unwrap_or_else(|e|e.into_inner());
        let mut writer=self.source_writer.lock().unwrap_or_else(|e|e.into_inner());
        if let Some(current)=writer.as_ref(){current.finish()?;}
        *writer=None;Ok(())
    }
    fn accepts_shard(&self,shard:&SourceShard)->bool {
        shard.source_store.as_ref().is_none_or(|store|self.store.same_store(store))
    }
}
pub(super) fn bind(root:&std::path::Path,scope:Option<&str>)->Option<Arc<SemanticArtifactContext>> {
    let store=Store::open(root.join("resolved-declarations.redb")).ok()?;
    let mut packed=BTreeMap::new();
    for namespace in [namespace(),shard_namespace(),frontier_namespace(),seeds_namespace()]{
        packed.insert(namespace.clone(),dm_store::PackedRecords::new(store.clone(),format!("{namespace}-packed-v1")).ok()?);
    }
    let publisher=match scope {
        Some(scope)=>Some(Arc::new(Mutex::new(dm_store::ScopedRootPublisher::new(store.clone(),format!("semantic-owner-current-v1-{}",env!("DM_EMISSION_FINGERPRINT")),scope).ok()?))),
        None=>None,
    };
    let context=Arc::new(SemanticArtifactContext{store:store.clone(),packed:packed.clone(),publisher,empty_fields:Mutex::new(None),source_writer:Mutex::new(None),source_publication_gate:Mutex::new(())});
    // This registry serves content-addressed answers only. Publication authority
    // always travels with the captured context, never with this mutable binding.
    let mut cache=artifacts().lock().unwrap_or_else(|error|error.into_inner());
    if cache.root.as_deref()!=Some(root){
        flush_locked(&mut cache);
        *cache=Artifacts{root:Some(root.to_owned()),store:Some(store),packed,..Default::default()};
    }
    Some(context)
}
fn flush_locked(cache:&mut Artifacts) {
 if cache.pending.is_empty(){return;}
 let mut batches=BTreeMap::<String,Vec<(String,Vec<u8>)>>::new();for (key,bytes) in &cache.pending{batches.entry(key.namespace.clone()).or_default().push((key.name.clone(),bytes.clone()));}
 for (namespace,records) in batches{let Some(store)=cache.packed.get(&namespace)else{return;};if !matches!(store.write_many(&records,None),Ok(dm_store::Commit::Applied)){return;}}
 cache.pending.clear();cache.pending_bytes=0;
}
pub(super) fn flush() {flush_locked(&mut artifacts().lock().unwrap_or_else(|error|error.into_inner()));}
fn queue(cache:&mut Artifacts,key:Key,bytes:Vec<u8>) {
 let charge=bytes.len()+key.name.len()+key.namespace.len()+96;
 if !cache.packed.contains_key(&key.namespace)||charge>4*1024*1024{return;}
 if cache.pending_bytes.saturating_add(charge)>4*1024*1024{flush_locked(cache);}
 if cache.pending_bytes.saturating_add(charge)>4*1024*1024{return;}cache.pending_bytes+=charge;cache.pending.push((key,bytes));
}

pub(super) fn charge(owner:&Owner)->usize {
    128+owner.parent.as_ref().map_or(0,String::capacity)+owner.fields.iter().map(|(name,field)|
        128+name.capacity()+field.expression.as_ref().map_or(0,String::capacity)+match &field.imported {
            Some(const_eval::Constant::Text(text))|Some(const_eval::Constant::TypePath(text))=>text.capacity(),
            Some(const_eval::Constant::EncodedText(text))=>text.capacity(),_=>0,
        }).sum::<usize>()
}
fn retain(cache:&mut Artifacts,key:String,owner:Arc<Owner>) {
    let size=charge(&owner);
    if size>LIMIT {return;}
    if let Some((_,old))=cache.owners.remove(&key) {cache.bytes=cache.bytes.saturating_sub(old);}
    while cache.bytes.saturating_add(size)>LIMIT {
        let Some(key)=cache.owners.keys().next().cloned() else {break;};
        if let Some((_,old))=cache.owners.remove(&key) {cache.bytes=cache.bytes.saturating_sub(old);}
    }
    cache.bytes+=size;cache.owners.insert(key, (owner,size));
}
fn hydrate(identities:&[String]) {
    let mut cache=artifacts().lock().unwrap_or_else(|error|error.into_inner());
    let Some(store)=cache.store.clone() else {return;};let packed=cache.packed.get(&namespace()).cloned();
    let keys:Vec<_>=identities.iter().filter(|identity|!cache.owners.contains_key(*identity)&&!cache.missing.contains(*identity)).map(|identity|Key::new(namespace(),identity)).collect();
    for keys in keys.chunks(4096) {
        default_plans::read_named_stage(packed.as_ref(),&store,keys,2*1024*1024,8*1024*1024,&mut |key,bytes| {
            if let Some(bytes)=bytes {
                if let Ok(owner)=rmp_serde::from_slice::<Owner>(&bytes) {retain(&mut cache,key.name.clone(),Arc::new(owner));}
            } else if cache.missing.len()<128_000 {cache.missing.insert(key.name.clone());}
        });
    }
}
pub(super) fn load_owner(identity:&str)->Option<Arc<Owner>> {
    if let Some(owner)=artifacts().lock().unwrap_or_else(|error|error.into_inner()).owners.get(identity).map(|(owner,_)|Arc::clone(owner)){return Some(owner);}
    hydrate(&[identity.to_owned()]);
    artifacts().lock().unwrap_or_else(|error|error.into_inner()).owners.get(identity).map(|(owner,_)|Arc::clone(owner))
}
pub(super) fn owner_fragment(identity:&str,base:Option<&Arc<Owner>>,path:&str,plans:&[Arc<default_plans::OwnerDeclarationPlan>])->Arc<Owner> {
    if let Some(owner)=artifacts().lock().unwrap_or_else(|error|error.into_inner()).owners.get(identity).map(|(owner,_)|Arc::clone(owner)) {return owner;}
    let lexical=lexical_parent(path).map(str::to_owned);
    let mut owner=base.map(|owner|owner.as_ref().clone()).unwrap_or_else(||Owner {parent:lexical,fields:BTreeMap::new()});
    for plan in plans {
        if let Some(parent)=&plan.explicit_parent {owner.parent=Some(parent.clone());}
        for expression in &plan.expressions {
            if expression.override_only {
                let field=owner.fields.entry(expression.name.clone()).or_insert(Field {expression:None,constant:false,override_only:true,imported:None});
                field.expression=expression.expression.clone();field.imported=None;field.override_only=true;
            } else {
                owner.fields.insert(expression.name.clone(),Field {expression:expression.expression.clone(),constant:expression.constant,override_only:false,imported:None});
            }
        }
    }
    let owner=Arc::new(owner);
    let mut cache=artifacts().lock().unwrap_or_else(|error|error.into_inner());
    if let Ok(bytes)=rmp_serde::to_vec_named(owner.as_ref()) {
        if bytes.len()<=2*1024*1024 {queue(&mut cache,Key::new(namespace(),identity),bytes);}
    }
    retain(&mut cache,identity.to_owned(),Arc::clone(&owner));owner
}
fn builtin_model(image:&Dmb,identity:&str)->Arc<BuiltinModel> {
    {
        let cache=artifacts().lock().unwrap_or_else(|error|error.into_inner());
        if let Some((model,_))=cache.seeds.get(identity) {return Arc::clone(model);}
        if let Some(packed)=cache.packed.get(&seeds_namespace()){
            if let Ok(mut rows)=packed.read_many(&[identity.to_owned()],16*1024*1024,16*1024*1024,None){
                if let Some(bytes)=rows.pop().flatten(){if let Ok(model)=rmp_serde::from_slice::<BuiltinModel>(&bytes){return Arc::new(model);}}
            }
        }
    }
    let mut model=BuiltinModel::default();let strings=StringIndex::new(image).expect("validated native builtin image");
    for (class_id,class) in image.classes.iter().enumerate() {
        let Some(path)=image.string(class.path_string_id()).and_then(|path|std::str::from_utf8(path).ok()) else {continue;};
        let parent=image.classes.get(class.parent_class_id() as usize).and_then(|class|image.string(class.path_string_id())).and_then(|path|std::str::from_utf8(path).ok()).map(str::to_owned);
        let mut owner=Owner {parent,fields:BTreeMap::new()};
        for (id,flags) in image.class_variable_declarations(class_id).unwrap_or_default() {
            let variable=&image.variables[id as usize];
            let Some(name)=image.string(variable.name).and_then(|name|std::str::from_utf8(name).ok()) else {continue;};
            owner.fields.insert(name.to_owned(),Field {expression:None,constant:flags&2!=0,override_only:false,imported:constant_from_variable(image,id,&strings).expect("validated native constant rows")});
        }
        for value in image.class_initial_values(class_id).unwrap_or_default() {
            let Some(name)=image.string(image.variables[value.variable_id as usize].name).and_then(|name|std::str::from_utf8(name).ok()) else {continue;};
            let imported=constant_from_value(image,&Variable {name:0,kind:value.value.tag(),value:value.value.number_bits().unwrap_or_else(||value.value.id())},&strings).expect("validated native constant rows");
            owner.fields.entry(name.to_owned()).or_insert(Field {expression:None,constant:false,override_only:false,imported:None}).imported=imported;
        }
        model.owners.insert(path.to_owned(),Arc::new(owner));
    }
    for (name,id) in &strings.1 {model.globals.insert(name.clone(),Field {expression:None,constant:true,override_only:false,imported:constant_from_variable(image,*id,&strings).expect("validated native constant rows")});}
    let size=model.owners.values().map(|owner|charge(owner)).sum::<usize>()+model.globals.len()*128;
    let model=Arc::new(model);let mut cache=artifacts().lock().unwrap_or_else(|error|error.into_inner());
    if let Ok(bytes)=rmp_serde::to_vec_named(model.as_ref()) {if bytes.len()<=16*1024*1024 {queue(&mut cache,Key::new(seeds_namespace(),identity),bytes);}}
    // Two native versions suffice for ordinary version-policy transitions.
    if size<=16*1024*1024 {
        while cache.seeds.len()>=2 {if let Some(key)=cache.seeds.keys().next().cloned() {cache.seeds.remove(&key);} else {break;}}
        cache.seeds.insert(identity.to_owned(),(Arc::clone(&model),size));
    }
    model
}
/// Immutable source declaration outputs. Procedure bodies, offsets and physical
/// IDs are absent; source order is preserved by the caller's shard sequence.
#[derive(Clone,Serialize,Deserialize)]
struct SourceShard {
    identity:String,
    owners:Vec<(String,Arc<default_plans::OwnerDeclarationPlan>)>,
    globals:Vec<(String,Field)>,
    #[serde(default)] global_slots:Option<Vec<SourceGlobalSlot>>,
    #[serde(default)] global_fields:Option<GlobalFields>,
    owner_slots:BTreeMap<String,Vec<usize>>,
    #[serde(skip)]
    retained_bytes:usize,
    #[serde(default)]
    frontier_only:bool,
    #[serde(default)] plan_rows:Option<Vec<SourcePlanRow>>,
    #[serde(skip)] source_pin:Option<dm_store::RootPin>,
    #[serde(skip)] source_store:Option<Store>,
    #[serde(skip)] source_receipt:Option<dm_store::OwnedPackedReceipt>,
    #[serde(skip)] source_stage:Option<Arc<dm_store::ProducerStage>>,
    #[serde(skip)] source_publication:Option<Arc<SourcePublication>>,
    #[serde(skip)] source_read_lease:Option<Arc<SourceLease>>,
}
#[derive(Clone,Serialize,Deserialize)]
struct SourceGlobalSlot{name:String,identity:String}
#[derive(Clone,Serialize,Deserialize)]
struct SourcePlanRow {path:String,identity:String,semantic:String,result:dm_store::QueryResultDescriptor}
#[derive(Clone)]
struct OwnerPlanRoute {shard:Arc<SourceShard>,slot:usize,occurrence:Option<usize>,read_lease:Option<Arc<SourceLease>>}
impl OwnerPlanRoute {fn plan(&self)->Result<Arc<default_plans::OwnerDeclarationPlan>,String>{self.shard.plan(self.slot)}}
// Group only genuinely requested routes by their captured producer. Pointer
// equality selects a transport group; plans_many still authenticates every
// exact current descriptor and preserves each requested slot.
fn demanded_route_plans(routes:&[&OwnerPlanRoute])->Result<Option<Vec<Arc<default_plans::OwnerDeclarationPlan>>>,String>{
    if routes.len()>64{return Err("changed owner route window exceeds64".into());}
    let Some(_metadata)=reserve_source(routes.len().saturating_mul(1024).saturating_add(4096))else{return Ok(None);};
    let mut output=vec![None;routes.len()];
    let mut done=[false;64];
    for first in 0..routes.len(){
        if done[first]{continue;}
        let shard=&routes[first].shard;
        let mut positions=Vec::with_capacity(routes.len());let mut slots=Vec::with_capacity(routes.len());
        for(at,route)in routes.iter().enumerate(){if !done[at]&&Arc::ptr_eq(shard,&route.shard){positions.push(at);slots.push(route.slot);done[at]=true;}}
        let Some(plans)=shard.plans_many_optional(&slots)?else{return Ok(None);};
        if plans.len()!=positions.len(){return Err("changed owner route batch extent mismatch".into());}
        for(at,plan)in positions.into_iter().zip(plans){output[at]=Some(plan);}
    }
    output.into_iter().map(|plan|plan.ok_or_else(||"changed owner route batch incomplete".into())).collect::<Result<Vec<_>,_>>().map(Some)
}
struct SourceRoutePage {bytes:Vec<u8>,_lease:SourceLease}
#[derive(Default)]
struct SourcePlanWindow {rows:BTreeMap<String,Arc<default_plans::OwnerDeclarationPlan>>,route_pages:BTreeMap<String,Arc<SourceRoutePage>>,account:Arc<dm_output::retained_memory::AllocationAccount>}
fn source_plan_window()->&'static Mutex<SourcePlanWindow>{static WINDOW:OnceLock<Mutex<SourcePlanWindow>>=OnceLock::new();WINDOW.get_or_init(||Mutex::new(SourcePlanWindow::default()))}
fn source_plan_namespace()->String{format!("semantic-source-owner-plans-v2-{}",env!("DM_SEMANTIC_SOURCE_FINGERPRINT"))}
impl SourceShard {
 fn global_len(&self)->usize{self.global_slots.as_ref().map_or(self.globals.len(),Vec::len)}
 fn global_names(&self)->impl Iterator<Item=&str>{self.global_slots.iter().flat_map(|rows|rows.iter().map(|row|row.name.as_str())).chain(self.globals.iter().map(|(name,_)|name.as_str()))}
 fn global_name(&self,slot:usize)->Option<&str>{match &self.global_slots{Some(rows)=>rows.get(slot).map(|row|row.name.as_str()),None=>self.globals.get(slot).map(|(name,_)|name.as_str())}}
 fn global(&self,slot:usize)->Result<Field,String>{
  if self.frontier_only{return self.owned_source()?.global(slot);}
  if let Some(rows)=&self.global_slots{
   let row=rows.get(slot).ok_or("source global ordinal invalid")?;
   let field=self.global_fields.as_ref().ok_or("source global producer unavailable")?.get(&slot.to_string())?.ok_or("required source global field absent")?;
   if field_identity(Some(&field))!=row.identity{return Err("source global slot identity mismatch".into());}Ok(field)
  }else{self.globals.get(slot).map(|(_,field)|field.clone()).ok_or_else(||"source global ordinal invalid".into())}
 }
 fn owned_source(&self)->Result<SourceShard,String>{
   let store=self.source_store.clone().ok_or("prior source store unavailable")?;
   let packed=dm_store::PackedRecords::new(store.clone(),format!("{}-packed-v1",shard_namespace())).map_err(|e|e.to_string())?;
   let key=packed.locator_key(&self.identity);
   let publication=self.source_publication.as_ref().filter(|lease|lease.store.same_store(&store)&&lease.owns(&key));
   if !self.source_pin.as_ref().is_some_and(|pin|pin.database_path()==store.database_path())&&publication.is_none(){return Err("prior source ownership unavailable".into());}
   let pin=match publication.and_then(|lease|lease.pin(&key)){Some(pin)=>pin,None=>packed.pin(&self.identity,None).map_err(|e|e.to_string())?.ok_or("owned prior source head absent")?};
   let _raw=reserve_source(8*1024*1024).ok_or("prior source read exceeds working admission")?;
   let bytes=packed.read_many(&[self.identity.clone()],8*1024*1024,8*1024*1024,None).map_err(|e|e.to_string())?.pop().flatten().ok_or("owned prior source payload absent")?;
   let allowance=source_roster_allocation(&bytes)?;
   let _decoded=reserve_source(allowance).ok_or("prior source decode exceeds working admission")?;
   let mut source=decode_source_roster_admitted(&bytes,&self.identity,&store)?;
   if source.owner_slots!=self.owner_slots||!source.global_names().eq(self.global_names()){return Err("prior source slot projection mismatch".into());}
   source.source_store=Some(store);source.source_pin=Some(pin);source.source_read_lease=Some(Arc::new(_decoded));Ok(source)
 }
 fn len(&self)->usize{self.plan_rows.as_ref().map_or(self.owners.len(),Vec::len)}
 fn descriptor(&self,slot:usize)->Option<(&str,&str,&str)>{if let Some(rows)=&self.plan_rows{let row=rows.get(slot)?;Some((&row.path,&row.identity,&row.semantic))}else{let(path,plan)=self.owners.get(slot)?;Some((path,&plan.identity,&plan.semantic_identity))}}
 fn plan(&self,slot:usize)->Result<Arc<default_plans::OwnerDeclarationPlan>,String>{
  if self.frontier_only {
   return self.owned_source()?.plan(slot);
  }
  if let Some((_,plan))=self.owners.get(slot){return Ok(Arc::clone(plan));}
  let rows=self.plan_rows.as_ref().ok_or("source owner plans unavailable")?;
  let wanted=rows.get(slot).ok_or("source owner ordinal invalid")?;
  if wanted.result.key()!=wanted.identity{return Err("source owner result key mismatch".into());}
  {let window=source_plan_window().lock().unwrap_or_else(|e|e.into_inner());
   if let Some(plan)=window.rows.get(&wanted.identity){if plan.semantic_identity!=wanted.semantic{return Err("cached source owner semantic mismatch".into());}return Ok(Arc::clone(plan));}
  }
  // Owner composition visits lexical paths, not adjacent source slots. Only
  // demand the required descriptor: neighboring plans otherwise get decoded
  // repeatedly after the bounded window evicts them.
  let _transport=reserve_source(1024*1024).ok_or("source owner transport exceeds working admission")?;
  let store=self.source_store.clone().ok_or("source owner store unavailable")?;
  let query=dm_store::QueryResults::new(store,source_plan_namespace()).map_err(|e|e.to_string())?;
  let bytes=query.read_many(std::slice::from_ref(&wanted.result),1024*1024,1024*1024,None).map_err(|e|e.to_string())?.pop().flatten().ok_or("owned source owner payload absent")?;
  Self::decode_plan(wanted,&bytes)
 }
 fn plans_many(&self,slots:&[usize])->Result<Vec<Arc<default_plans::OwnerDeclarationPlan>>,String>{
  if slots.len()>1024{return Err("source owner batch input exceeds1024".into());}
  if self.frontier_only{return self.owned_source()?.plans_many(slots);}
  let Some(rows)=self.plan_rows.as_ref()else{return slots.iter().map(|slot|self.plan(*slot)).collect();};
  let selected=slots.iter().map(|slot|rows.get(*slot).ok_or_else(||"source owner ordinal invalid".to_owned())).collect::<Result<Vec<_>,_>>()?;
  let store=self.source_store.as_ref().ok_or("source owner store unavailable")?;
  Self::read_plan_rows(store,&selected)
 }
 // Optional grouping may fall back to the original per-owner traversal when
 // escaped decoded leases prevent simultaneous batch admission.
 fn plans_many_optional(&self,slots:&[usize])->Result<Option<Vec<Arc<default_plans::OwnerDeclarationPlan>>>,String>{
  if self.frontier_only{return self.owned_source()?.plans_many_optional(slots);}
  let Some(rows)=self.plan_rows.as_ref()else{return self.plans_many(slots).map(Some);};
  let selected=slots.iter().map(|slot|rows.get(*slot).ok_or_else(||"source owner ordinal invalid".to_owned())).collect::<Result<Vec<_>,_>>()?;
  Self::read_plan_rows_inner(self.source_store.as_ref().ok_or("source owner store unavailable")?,&selected,true)
 }
 // Callers retain every issued shard/root throughout this shared transport.
 // Only same-store current descriptors enter; decoding/admission remains the
 // existing single source-plan producer cache, never a second answer cache.
 fn read_plan_rows(store:&Store,rows:&[&SourcePlanRow])->Result<Vec<Arc<default_plans::OwnerDeclarationPlan>>,String>{
  Self::read_plan_rows_inner(store,rows,false)?.ok_or_else(||"source owner batch unexpectedly deferred".into())
 }
 fn read_plan_rows_inner(store:&Store,rows:&[&SourcePlanRow],optional:bool)->Result<Option<Vec<Arc<default_plans::OwnerDeclarationPlan>>>,String>{
  if rows.len()>1024{return Err("source owner batch input exceeds1024".into());}
  let _metadata=match reserve_source(rows.len().saturating_mul(512)+4096){Some(lease)=>lease,None if optional=>return Ok(None),None=>return Err("source owner batch metadata exceeds admission".into())};
  let mut output=vec![None;rows.len()];let mut missing=Vec::new();
  {let window=source_plan_window().lock().unwrap_or_else(|e|e.into_inner());
   for(at,wanted)in rows.iter().enumerate(){
    if wanted.result.key()!=wanted.identity{return Err("source owner result key mismatch".into());}
    if let Some(plan)=window.rows.get(&wanted.identity){if plan.semantic_identity!=wanted.semantic{return Err("cached source owner semantic mismatch".into());}output[at]=Some(Arc::clone(plan));}else{missing.push(at);}
   }
  }
  if !missing.is_empty(){
   let namespace=source_plan_namespace();
   let query=dm_store::QueryResults::new(store.clone(),namespace.clone()).map_err(|e|e.to_string())?;
   let mut cursor=0;
   while cursor<missing.len(){
    let mut count=(missing.len()-cursor).min(8);
    let _transport=loop{
     let group=&missing[cursor..cursor+count];
     let descriptor_bytes=group.iter().map(|at|rows[*at].identity.len()*8+namespace.len()*4+1024).sum::<usize>();
     if let Some(lease)=reserve_source(count*1024*1024+descriptor_bytes+4096){break lease;}
     if count==1{if optional{return Ok(None);}return Err("source owner batch transport exceeds working admission".into());}
     count=(count/2).max(1);
    };
    let group=&missing[cursor..cursor+count];
    let descriptors=group.iter().map(|at|rows[*at].result.clone()).collect::<Vec<_>>();
    // Canonical locator reconstruction enforces this exact query namespace.
    // A descriptor from another producer cannot redirect the common reader.
    let bytes=query.read_many(&descriptors,1024*1024,8*1024*1024,None).map_err(|e|e.to_string())?;
    if bytes.len()!=group.len(){return Err("source owner batch extent mismatch".into());}
    if optional{
     let allowance=bytes.iter().try_fold(0usize,|sum,bytes|->Result<usize,String>{
      let bytes=bytes.as_ref().ok_or("owned source owner payload absent")?;
      let bound=source_budget::allocation_bound(bytes).map_err(|e|e.to_string())?.ok_or("unsupported source owner allocation framing")?;
      sum.checked_add(bound).ok_or_else(||"source owner batch allocation overflow".into())
     })?;
     let mut window=source_plan_window().lock().unwrap_or_else(|e|e.into_inner());
     if window.account.live_bytes().saturating_add(allowance)>LIMIT{window.rows.clear();window.route_pages.clear();}
     if window.account.live_bytes().saturating_add(allowance)>LIMIT{return Ok(None);}
    }
    for(at,bytes)in group.iter().zip(bytes){let bytes=bytes.ok_or("owned source owner payload absent")?;let Some(plan)=Self::decode_plan_inner(rows[*at],&bytes,optional)?else{return Ok(None);};output[*at]=Some(plan);}
    cursor+=count;
   }
  }
  output.into_iter().map(|row|row.ok_or_else(||"source owner batch omitted row".into())).collect::<Result<Vec<_>,_>>().map(Some)
 }
 fn decode_plan(wanted:&SourcePlanRow,bytes:&[u8])->Result<Arc<default_plans::OwnerDeclarationPlan>,String>{
  Self::decode_plan_inner(wanted,bytes,false)?.ok_or_else(||"source owner decode unexpectedly deferred".into())
 }
 fn decode_plan_inner(wanted:&SourcePlanRow,bytes:&[u8],optional:bool)->Result<Option<Arc<default_plans::OwnerDeclarationPlan>>,String>{
  let account=Arc::clone(&source_plan_window().lock().unwrap_or_else(|e|e.into_inner()).account);
  let allowance=source_budget::allocation_bound(bytes).map_err(|e|e.to_string())?.ok_or("unsupported source owner allocation framing")?;
  let mut reservation={let mut window=source_plan_window().lock().unwrap_or_else(|e|e.into_inner());
   if let Some(plan)=window.rows.get(&wanted.identity){if plan.semantic_identity!=wanted.semantic{return Err("cached source owner semantic mismatch".into());}return Ok(Some(Arc::clone(plan)));}
   if account.live_bytes().saturating_add(allowance)>LIMIT||window.rows.len()>=64{window.rows.clear();window.route_pages.clear();}
   match account.try_reserve(allowance,LIMIT){Some(lease)=>lease,None if optional=>return Ok(None),None=>return Err("source owner concurrent decode exceeds retained bound".into())}};
  let mut plan:default_plans::OwnerDeclarationPlan=rmp_serde::from_slice(bytes).map_err(|e|format!("source owner payload: {e}"))?;
  if plan.identity!=wanted.identity||plan.semantic_identity!=wanted.semantic{return Err("source owner payload identity mismatch".into());}
  let charge=plan_charge(&plan)+wanted.identity.len()+128;
  let mut window=source_plan_window().lock().unwrap_or_else(|e|e.into_inner());
  if let Some(existing)=window.rows.get(&wanted.identity){if existing.semantic_identity!=wanted.semantic{return Err("cached source owner semantic mismatch".into());}return Ok(Some(Arc::clone(existing)));}
  if charge>allowance{return Err("source owner decoded allocation exceeds admitted bound".into());}
  reservation.resize(charge);plan.source_lease=Some(Arc::new(reservation));let plan=Arc::new(plan);
  window.rows.insert(wanted.identity.clone(),Arc::clone(&plan));Ok(Some(plan))

 }

}
struct SourceShardEntry {
    source:std::sync::Weak<dm_syntax::AstFile>,shard:std::sync::Weak<SourceShard>,bytes:usize,
    // Source producer occurrence receipts, never serialized semantic keys.
    occurrences:Vec<(usize,usize)>,
}
#[derive(Default)]
struct SourceShards {entries:BTreeMap<usize,SourceShardEntry>,item_sources:BTreeMap<usize,usize>,bytes:usize}
impl SourceShards{
    fn remove(&mut self,key:usize){if let Some(entry)=self.entries.remove(&key){
        self.bytes=self.bytes.saturating_sub(entry.bytes);
        for(item,_)in entry.occurrences{if self.item_sources.get(&item)==Some(&key){self.item_sources.remove(&item);}}
    }}
}
fn source_shards()->&'static Mutex<SourceShards> {
    static SHARDS:OnceLock<Mutex<SourceShards>>=OnceLock::new();
    SHARDS.get_or_init(||Mutex::new(SourceShards::default()))
}
fn shard_namespace()->String {format!("semantic-source-declarations-v6-{}",env!("DM_SEMANTIC_SOURCE_FINGERPRINT"))}
fn shard_identity(items:&[Item])->String {
    fn rows(hash:&mut Sha256,items:&[Item]) {
        let mut index=0u64;
        for item in items {
            if matches!(item.kind,ItemKind::Proc|ItemKind::Verb) {continue;}
            // Ordinal belongs to the declaration projection. Procedure source
            // positions are remapped by current consumers and do not invalidate
            // unchanged constant/default plans.
            hash.update(index.to_le_bytes());index+=1;hash.update([item.kind as u8]);hash.update((item.header.len() as u64).to_le_bytes());hash.update(item.header.as_bytes());
            rows(hash,&item.children);hash.update([255]);
        }
    }
    let mut hash=Sha256::new();hash.update(b"semantic-source-declarations-v4\0");rows(&mut hash,items);format!("{:x}",hash.finalize())
}
fn derive_shard(items:&[Item],identity:String,workers:usize,previous:Option<&Arc<SemanticDeclarations>>,context:Option<&Arc<SemanticArtifactContext>>)->Result<Arc<SourceShard>,String> {
    // Direct model/modified-overlay construction has the same immutable source
    // authority as shards_for. Do not republish its complete owner roster on
    // every process restart merely because no previous live model exists.
    if let Some(context)=context {
        if let Some(shard)=previous.and_then(|model|model.source_index.as_ref()).and_then(|index|index.shards.iter().find(|shard|!shard.frontier_only&&shard.identity==identity&&context.accepts_shard(shard))) {
            return Ok(Arc::clone(shard));
        }
        if let Some(packed)=context.packed.get(&shard_namespace()) {
            let mut restored=None;
            visit_source_rosters(&context.store,packed,&[identity.clone()],&mut |names,rows,stage| {
                if let Some((bytes,receipt))=rows.into_iter().next().flatten() {
                    let mut shard=decode_source_roster(&bytes,&names[0],&context.store)?;
                    shard.source_receipt=Some(receipt);shard.source_stage=Some(stage);shard.source_store=Some(context.store.clone());
                    shard.retained_bytes=shard_charge(&shard);restored=Some(Arc::new(shard));
                }
                Ok(())
            })?;
            if let Some(shard)=restored{return Ok(shard);}
        }
    }
    derive_prepared_shard(items,identity,workers,previous,context)
}
fn derive_prepared_shard(items:&[Item],identity:String,workers:usize,previous:Option<&Arc<SemanticDeclarations>>,context:Option<&Arc<SemanticArtifactContext>>)->Result<Arc<SourceShard>,String> {
    let mut types=Vec::new();collect_type_items(items,&mut types);
    let mut owner_slots=BTreeMap::<String,Vec<usize>>::new();
    for (index,item) in types.iter().enumerate() {owner_slots.entry(item.header.trim().to_owned()).or_default().push(index);}
    let mut global_slots=Vec::new();let mut global_fields=GlobalFields::default();
    for item in items.iter().filter(|item|item.kind==ItemKind::Var) {
        if let Ok(plan)=default_plans::declaration(item.header.trim()) {
            let name=plan.name.split('[').next().unwrap_or(&plan.name).to_owned();
            let expression=if plan.name.contains('[') {"list()".to_owned()} else {plan.initial.clone().unwrap_or_else(||"null".to_owned())};
            let field=Field {expression:Some(expression),constant:plan.is_const,override_only:false,imported:None};
            let slot=global_slots.len();global_slots.push(SourceGlobalSlot{name,identity:field_identity(Some(&field))});
            global_fields.insert(slot.to_string(),field)?;
        }
    }
    let mut shard=SourceShard {identity,owners:Vec::new(),globals:Vec::new(),global_slots:Some(global_slots),global_fields:Some(global_fields),owner_slots,retained_bytes:0,frontier_only:false,plan_rows:None,source_pin:None,source_store:None,source_receipt:None,source_stage:None,source_publication:None,source_read_lease:None};
    publish_source_plans(&mut shard,&types,workers,previous,context)?;
    // Cache-free source derivation owns current resident plans; it is never serialized as a historical shard.
    if shard.plan_rows.is_none(){shard.owners=types.chunks(128).flat_map(|items|items.iter().zip(default_plans::owner_batch(items,workers)).map(|(item,plan)|(item.header.trim().to_owned(),plan))).collect();}
    shard.retained_bytes=shard_charge(&shard);
    let shard=Arc::new(shard);
    Ok(shard)
}
fn bounded_encode<T:Serialize>(value:&T,limit:usize)->Result<Vec<u8>,String>{
 let mut bytes=dm_store::BoundedBytes::new(limit);
 value.serialize(&mut rmp_serde::Serializer::new(&mut bytes).with_struct_map()).map_err(|e|e.to_string())?;
 Ok(bytes.into_inner())
}
type SourceLease=dm_output::retained_memory::AllocationReservation;
fn reserve_source(bytes:usize)->Option<SourceLease>{
 let mut window=source_plan_window().lock().unwrap_or_else(|e|e.into_inner());
 if window.account.live_bytes().saturating_add(bytes)>LIMIT{window.rows.clear();window.route_pages.clear();}
 (window.account.live_bytes().saturating_add(bytes)<=LIMIT).then(||window.account.reserve(bytes))
}
fn resize_source(lease:&mut SourceLease,old:usize,next:usize)->bool{
 let mut window=source_plan_window().lock().unwrap_or_else(|e|e.into_inner());let extra=next.saturating_sub(old);
 if window.account.live_bytes().saturating_add(extra)>LIMIT{window.rows.clear();window.route_pages.clear();}
 if window.account.live_bytes().saturating_add(extra)>LIMIT{return false;}lease.resize(next);true
}
/// Publication-local transport working set. Its entries are authenticated source
/// rosters, never semantic answers or cross-generation validity flags.
struct SourceCarryRoster{source:SourceShard,_lease:SourceLease,_stage_lease:Arc<SourceLease>}
struct SourceCarryWindow{
 routes:Option<BTreeMap<String,Vec<usize>>>,ready:bool,routing_bytes:usize,routing_lease:SourceLease,
 rosters:BTreeMap<String,Arc<SourceCarryRoster>>,
}
impl SourceCarryWindow{
 fn new()->Self{Self{routes:None,ready:false,routing_bytes:0,routing_lease:reserve_source(0).expect("zero source reservation"),rosters:BTreeMap::new()}}
 fn reserve_required(&mut self,bytes:usize)->Option<SourceLease>{
  if let Some(lease)=reserve_source(bytes){return Some(lease);}
  self.rosters.clear();reserve_source(bytes)
 }
 fn routes(&mut self,index:&SourceDeclarationIndex,owners:&[&Item]){
  if self.ready{return;}self.ready=true;
  let Some(_scratch)=reserve_source(owners.len().saturating_mul(96))else{return;};
  let wanted=owners.iter().map(|row|row.header.trim()).collect::<HashSet<_>>();
  let mut routes=BTreeMap::<String,Vec<usize>>::new();
  for(ordinal,source)in index.shards.iter().enumerate().filter(|(_,source)|source.frontier_only){
   for path in source.owner_slots.keys().filter(|path|wanted.contains(path.as_str())){
    let old_capacity=routes.get(path).map_or(0,Vec::capacity);
    let old_len=routes.get(path).map_or(0,Vec::len);
    let capacity=if old_len==old_capacity{old_capacity.saturating_mul(2).max(4)}else{old_capacity};
    let next=self.routing_bytes.saturating_add(if old_capacity==0{path.len()+192}else{0}).saturating_add((capacity-old_capacity)*std::mem::size_of::<usize>());
    if !resize_source(&mut self.routing_lease,self.routing_bytes,next){
     routes.clear();self.routing_lease.resize(0);self.routing_bytes=0;return;
    }
    self.routing_bytes=next;let rows=routes.entry(path.clone()).or_default();
    if capacity>old_capacity{rows.reserve_exact(capacity-rows.len());}rows.push(ordinal);
   }
  }
  self.routes=Some(routes);
 }
 fn admit(&mut self,name:&str,bytes:&[u8],receipt:dm_store::OwnedPackedReceipt,stage:&Arc<dm_store::ProducerStage>,stage_lease:&Arc<SourceLease>,store:&Store)->Result<Option<Arc<SourceCarryRoster>>,String>{
  if let Some(row)=self.rosters.get(name){return Ok(Some(Arc::clone(row)));}
  let allowance=source_roster_allocation(bytes)?;
  if self.rosters.len()>=64{if let Some(key)=self.rosters.keys().next().cloned(){self.rosters.remove(&key);}}
  let mut lease=match reserve_source(allowance){Some(lease)=>lease,None=>{self.rosters.clear();let Some(lease)=reserve_source(allowance)else{return Ok(None);};lease}};
  let mut source=decode_source_roster_admitted(bytes,name,store)?;
  if source.plan_rows.is_none(){return Ok(None);}
  source.source_receipt=Some(receipt);source.source_stage=Some(Arc::clone(stage));source.source_store=Some(store.clone());
  let charge=shard_charge(&source)+name.len()+192;
  if !resize_source(&mut lease,allowance,charge){return Ok(None);}
  source.retained_bytes=shard_charge(&source);
  let row=Arc::new(SourceCarryRoster{source,_lease:lease,_stage_lease:Arc::clone(stage_lease)});
  self.rosters.insert(name.to_owned(),Arc::clone(&row));Ok(Some(row))
 }
}
/// Reuse only current source-owned plan descriptors. The current plan identity
/// comes from the current AST projection. The semantic result is reused only
/// from its authenticated same-schema source row, before plan derivation.
fn collect_carried_rows(source:&SourceShard,owners:&[(String,String)],carried:&mut [Option<SourcePlanRow>],accept:&impl Fn(&SourcePlanRow,&str,&str)->Result<Option<SourcePlanRow>,String>)->Result<(),String>{
 let Some(rows)=&source.plan_rows else{return Ok(());};
 for(at,(path,input))in owners.iter().enumerate(){if carried[at].is_none(){if let Some(slots)=source.owner_slots.get(path){for slot in slots{
  if let Some(result)=accept(&rows[*slot],path,input)?{carried[at]=Some(result);break;}
 }}}}Ok(())
}
fn carry_source_plans(window:&mut SourceCarryWindow,all_owners:&[&Item],previous:Option<&Arc<SemanticDeclarations>>,owners:&[(String,String)],store:&Store,packed:&dm_store::PackedRecords,query:&dm_store::QueryResults,stage:&dm_store::ProducerStage)->Result<Vec<Option<SourcePlanRow>>,String>{
 let mut carried=vec![None;owners.len()];
 let Some(model)=previous.filter(|model|model.check_source_error().is_ok())else{return Ok(carried);};
 let Some(index)=&model.source_index else{return Ok(carried);};
 let accept=|row:&SourcePlanRow,path:&str,input:&str|->Result<Option<SourcePlanRow>,String>{
  if row.path!=path||row.identity!=input{return Ok(None);}
  if row.result.key()!=input||row.semantic.len()!=64||!row.semantic.bytes().all(|byte|byte.is_ascii_hexdigit()){return Err("carried source plan key/semantic mismatch".into());}
  query.validate_descriptor(&row.result).map_err(|e|e.to_string())?;Ok(Some(row.clone()))
 };
 for (at,(path,input))in owners.iter().enumerate(){if let Some(routes)=index.owners.get(path){for route in routes.iter(){
  let source=&route.shard;
  if !source.source_store.as_ref().is_some_and(|old|old.same_store(store))||source.source_pin.is_none()&&source.source_receipt.is_none()&&!source.source_stage.as_ref().is_some_and(|stage|stage.owns(&packed.locator_key(&source.identity)))&&!source.source_publication.as_ref().is_some_and(|lease|lease.owns(&packed.locator_key(&source.identity))){continue;}
  if let Some(row)=source.plan_rows.as_ref().and_then(|rows|rows.get(route.slot)){
   if let Some(result)=accept(row,path,input)?{carried[at]=Some(result);break;}
  }
 }}}
 // A cold accepted frontier has only source-slot directories. Read the relevant
 // old compact rosters, never their plan payloads; each bounded window is owned
 // by the same stage before its descriptors are carried into a new parent.
 if carried.iter().any(Option::is_none)&&model.frontier_pin.as_ref().is_some_and(|pin|pin.database_path()==store.database_path()){
  window.routes(index,all_owners);
  if let Some(routes)=&window.routes{
   if let Some(_scratch)=reserve_source(index.shards.len().saturating_mul(192)){
   let ordinals=owners.iter().enumerate().filter(|(at,_)|carried[*at].is_none()).flat_map(|(_,row)|routes.get(&row.0).into_iter().flatten().copied()).collect::<BTreeSet<_>>();
   let names=ordinals.into_iter().map(|ordinal|index.shards[ordinal].identity.clone()).collect::<BTreeSet<_>>();
   let mut missing=Vec::new();
   for name in names{
    if let Some(row)=window.rosters.get(&name){
     collect_carried_rows(&row.source,owners,&mut carried,&accept)?;
    }else{missing.push(name);}
   }
   for names in missing.chunks(64){
    if carried.iter().all(Option::is_some){break;}
    visit_source_rosters(store,packed,names,&mut |names,rows,source_stage|{
     // Each successful bounded batch has an immutable ownership stage. Adaptive
     // pressure splits are consumed immediately, never concatenated as raw bytes.
     let Some(stage_lease)=reserve_source(source_stage.retained_bytes()+128)else{return Ok(());};let stage_lease=Arc::new(stage_lease);
     for(name,row)in names.iter().zip(rows){let Some((bytes,receipt))=row else{continue;};
      if let Some(row)=window.admit(name,&bytes,receipt,&source_stage,&stage_lease,store)?{collect_carried_rows(&row.source,owners,&mut carried,&accept)?;}
     }Ok(())
    })?;
   }

   }
  }

 }
 let keys=carried.iter().flatten().map(|row|row.result.locator()).collect::<Vec<_>>();
 if !keys.is_empty(){let witnesses=store.witness_many(&keys,256*1024,None).map_err(|e|e.to_string())?;
  if witnesses.iter().any(|row|row.value_digest.is_none()){return Err("owned carried source plan disappeared".into());}
  if stage.retain_named(&witnesses,None).map_err(|e|e.to_string())?!=dm_store::Commit::Applied{return Err("carried source plan ownership conflicted".into());}
 }
 Ok(carried)
}
fn publish_source_plans(shard:&mut SourceShard,types:&[&Item],workers:usize,previous:Option<&Arc<SemanticDeclarations>>,context:Option<&Arc<SemanticArtifactContext>>)->Result<(),String>{
 let(store,packed)=context.map(|context|(Some(context.store.clone()),context.packed.get(&shard_namespace()).cloned())).unwrap_or_default();
 let(Some(store),Some(packed))=(store,packed)else{return Ok(());};
 if types.len()>65536{return Err("source owner roster count exceeds bound".into());}
 let context=context.ok_or("source publication context absent")?;
 // Keep one shard publication indivisible with respect to stage rotation and
 // final pin acquisition. Pure owner_batch derivation still uses its workers;
 // source_publication's internal rotation calls finish without reacquiring this.
 let _operation=context.source_publication_gate.lock().unwrap_or_else(|e|e.into_inner());
 let publication=context.source_publication()?;
 let stage=publication.stage()?;
 if types.len()>128{publication.flush()?;}
 let mut stage_bytes=stage.retained_bytes()+128;
 let mut stage_lease=reserve_source(stage_bytes).ok_or("source ownership stage exceeds working admission")?;
 let query=dm_store::QueryResults::new(store.clone(),source_plan_namespace()).map_err(|e|e.to_string())?;
 let mut roster_bytes=types.len().saturating_mul(std::mem::size_of::<SourcePlanRow>());
 let mut roster_lease=reserve_source(roster_bytes).ok_or("source compact roster exceeds working admission")?;
 let _pending_group_lease=reserve_source(256*1024).ok_or("source grouped parent window exceeds working admission")?;
 let mut roster=Vec::with_capacity(types.len());let mut children=Vec::new();let mut pending_groups=Vec::new();let mut pending_edges=BTreeMap::new();let mut reused=0usize;let mut published=0usize;let mut carry_window=SourceCarryWindow::new();
 for items in types.chunks(128){
  // Ordinary small source fragments publish their plan rows directly into the
  // bounded shared window. Large files still collapse128-row leaf closures,
  // preventing the outer stage from retaining an entire huge plan roster.
  let leaf_stage=if types.len()<=128{Arc::clone(&stage)}else{Arc::new(store.begin_producer_stage(None).map_err(|e|e.to_string())?)};
  let first=roster.len();
  // Current input keys are the exact existing authored owner projection.
  // Complete prior source rows can license reuse without decoding or deriving
  // their plan payload; ordinary changed inputs still use the same producer.
  let input_bytes=items.iter().map(|item|item.header.len().saturating_mul(2).saturating_add(1024)).fold(0usize,usize::saturating_add);
  let _inputs_lease=carry_window.reserve_required(input_bytes).ok_or("source owner key window exceeds working admission")?;
  let inputs=items.iter().map(|item|(item.header.trim().to_owned(),default_plans::owner_key(item))).collect::<Vec<_>>();
  let mut rows=carry_source_plans(&mut carry_window,types,previous,&inputs,&store,&packed,&query,&leaf_stage)?;
  reused+=rows.iter().filter(|row|row.is_some()).count();
  let missing=items.iter().enumerate().filter(|(index,_)|rows[*index].is_none()).map(|(index,item)|(index,*item)).collect::<Vec<_>>();
  let mut at=0;
  while at<missing.len(){
   let mut end=at;let mut allowance=0usize;
   while end<missing.len(){let next=allowance.saturating_add(default_plans::owner_derivation_reservation(missing[end].1));
    if end>at&&next>4*1024*1024{break;}allowance=next;end+=1;
   }
   let mut admission=carry_window.reserve_required(allowance);
   while admission.is_none()&&end-at>1{end=at+(end-at)/2;allowance=missing[at..end].iter().map(|(_,item)|default_plans::owner_derivation_reservation(item)).fold(0usize,usize::saturating_add);admission=carry_window.reserve_required(allowance);}
   let mut batch_lease=admission.ok_or("source changed owner derivation exceeds working admission")?;
   let batch=missing[at..end].iter().map(|(_,item)|*item).collect::<Vec<_>>();
   let plans=default_plans::owner_batch(&batch,workers);
   let batch_bytes=plans.capacity()*std::mem::size_of::<Arc<default_plans::OwnerDeclarationPlan>>()+plans.iter().map(|plan|plan_charge(plan)).sum::<usize>()+batch.capacity()*std::mem::size_of::<&Item>();
   if !resize_source(&mut batch_lease,allowance,batch_bytes){return Err("source changed plan batch exceeds working admission".into());}
   // Account both the pending publication window and one encoding buffer.
   // Three MiB pending plus one MiB scratch stays inside the existing four
   // MiB transport admission; actual charged bytes select the batch boundary.
   let _encoded_lease=carry_window.reserve_required(4*1024*1024).ok_or("source plan encoding exceeds working admission")?;
   let mut first=0;
   while first<plans.len(){
    let mut records=Vec::new();let mut charge=0usize;let mut last=first;
    while last<plans.len()&&records.len()<128{
     let plan=&plans[last];let index=missing[at+last].0;
     if plan.identity!=inputs[index].1{return Err("derived current source owner key mismatch".into());}
     let payload=bounded_encode(plan.as_ref(),1024*1024)?;
     let next=charge.saturating_add(payload.capacity()).saturating_add(plan.identity.len()).saturating_add(256);
     if !records.is_empty()&&next>3*1024*1024{break;}
     charge=next;records.push(dm_store::QueryResultRecord{key:plan.identity.clone(),payload,dependencies:Vec::new()});last+=1;
    }
    let descriptors=if Arc::ptr_eq(&leaf_stage,&stage){publication.publish_plans(records,true)?}
     else{query.publish_owned(&records,&leaf_stage,None).map_err(|e|e.to_string())?};
    if descriptors.len()!=last-first{return Err("source plan publication extent mismatch".into());}
    published+=descriptors.len();
    for(local,result)in descriptors.into_iter().enumerate(){let plan=&plans[first+local];let index=missing[at+first+local].0;
     rows[index]=Some(SourcePlanRow{path:inputs[index].0.clone(),identity:plan.identity.clone(),semantic:plan.semantic_identity.clone(),result});
    }
    first=last;
   }
   at=end;
  }
  // Preserve current source order including duplicate authored declarations.
  for row in rows{
   let row=row.ok_or("source plan publication incomplete")?;
   let next=roster_bytes.saturating_add(row.path.len()+row.identity.len()+row.semantic.len()+512+row.result.key().len()+row.result.locator().name.len());
   if !resize_source(&mut roster_lease,roster_bytes,next){return Err("source compact roster exceeds working admission".into());}roster_bytes=next;
   roster.push(row);
  }
  let _group_lease=carry_window.reserve_required(512*1024).ok_or("source group transport exceeds working admission")?;
  let keys=roster[first..].iter().map(|row|row.result.locator()).collect::<Vec<_>>();
  let bytes=bounded_encode(&keys,128*1024)?;let name=format!("plan-group-{:x}",Sha256::digest(&bytes));
  let edges=BTreeMap::from([(packed.locator_key(&name),keys)]);
  // The exact ordered content-addressed group can be carried only after the
  // common reader authenticates its current payload and retains its closure.
  if types.len()<=128 {
   // The ordinary source has one small group. Publish it atomically with its
   // head, avoiding a singleton acquisition and a separate parent transaction.
   // All leaf children are already Applied in this same actual stage.
   pending_edges.extend(edges);pending_groups.push((name.clone(),bytes));
  }else{
   let old=packed.read_many_owned_receipts(&[name.clone()],128*1024,128*1024,&stage,None).map_err(|e|e.to_string())?;
   if let Some((prior,_))=old.into_iter().next().flatten(){
    if prior!=bytes{return Err("source plan group content mismatch".into());}
   }else if packed.write_many_owned(&[(name.clone(),bytes)],&edges,&stage,None).map_err(|e|e.to_string())?!=dm_store::Commit::Applied{return Err("source plan group publication conflicted".into());}
  }
  // The parent stage now owns the entire child closure before leaf eligibility.
  if !Arc::ptr_eq(&leaf_stage,&stage){leaf_stage.mark_complete_packed_members(None).map_err(|e|e.to_string())?;}
  children.push(packed.locator_key(&name));
  let next=stage.retained_bytes()+128+children.capacity()*std::mem::size_of::<Key>()+children.iter().map(|key|key.name.capacity()+key.namespace.capacity()).sum::<usize>();
  if !resize_source(&mut stage_lease,stage_bytes,next){return Err("source ownership stage exceeds working admission".into());}stage_bytes=next;
 }
 // Every child closure is now owned by the parent stage; optional old
 // transport working-set leases need not compete with final head encoding.
 drop(carry_window);
 // Empty fields are still represented by the current owned map descriptor.
 // Share its immutable reader/root within the captured session producer instead
 // of rebuilding the same 256-partition directory for every source fragment.
 let global_fields=if let Some(fields)=&shard.global_fields{
  let(fields,key)=if fields.is_empty(){
   let mut empty=context.empty_fields.lock().unwrap_or_else(|error|error.into_inner());
   if let Some(producer)=empty.as_ref(){
    // The shared window already owns this exact immutable directory. Carry the
    // issued facade instead of rebuilding/re-retaining its empty partitions.
    if let Some(key)=producer.ownership_key().filter(|key|stage.owns(key)){(producer.clone(),key)}
    else{producer.capture_owned(&store,&stage)?}
   }
   else{let(producer,key)=fields.capture_owned(&store,&stage)?;*empty=Some(producer.clone());(producer,key)}
  }else{fields.capture_owned(&store,&stage)?};
  children.push(key);Some(fields)
 }else{None};
 #[derive(Serialize)]
 struct Wire<'a>{identity:&'a str,owners:&'a [(String,Arc<default_plans::OwnerDeclarationPlan>)],globals:&'a [(String,Field)],global_slots:&'a Option<Vec<SourceGlobalSlot>>,global_fields:&'a Option<GlobalFields>,owner_slots:&'a BTreeMap<String,Vec<usize>>,frontier_only:bool,plan_rows:&'a [SourcePlanRow]}
 let _wire_lease=reserve_source(8*1024*1024).ok_or("source roster encoding exceeds working admission")?;
 let bytes=bounded_encode(&Wire{identity:&shard.identity,owners:&[],globals:&shard.globals,global_slots:&shard.global_slots,global_fields:&global_fields,owner_slots:&shard.owner_slots,frontier_only:false,plan_rows:&roster},8*1024*1024)?;
 // The writer and every restore/carry path share the exact same schema gate.
 // Never persist a valid-looking accelerator its next process cannot admit.
 source_roster_allocation(&bytes)?;
 // Preserve the common packed8MiB batch bound for an unusually large head.
 // Ordinary compact heads share the group transaction; oversized combined
 // windows retain the same topological two-step publication.
 let combined=bytes.len().saturating_add(pending_groups.iter().map(|(name,payload)|name.len()+payload.len()+256).sum::<usize>()).saturating_add(256*1024);
 if !pending_groups.is_empty()&&combined>8*1024*1024 {
  publication.flush()?;
  if packed.write_many_owned(&pending_groups,&pending_edges,&stage,None).map_err(|e|e.to_string())?!=dm_store::Commit::Applied{return Err("source plan group publication conflicted".into());}
  pending_groups.clear();pending_edges.clear();
 }
 pending_edges.insert(packed.locator_key(&shard.identity),children);
 pending_groups.push((shard.identity.clone(),bytes));
 publication.publish_parents(pending_groups,pending_edges,types.len()<=128)?;
 // Pending compact heads remain private to the construction cohort. Transfer its lease
 // into the source handle before any optional retirement work, and release the
 // temporary generated payloads even when subsequent pin/eligibility fails.
 shard.plan_rows=Some(roster);shard.global_fields=global_fields;shard.source_store=Some(store);
 shard.source_publication=Some(Arc::clone(&publication));
 shard.owners.clear();shard.owners.shrink_to_fit();
 publication.record(packed.locator_key(&shard.identity))?;
 // The caller flushes this cohort before exposing any semantic plan demand.
 // Its bounded root window acquires exact pins before retirement/release.
 if std::env::var_os("DM_BUILD_TRACE").is_some(){eprintln!("DM_BUILD_TRACE source owner plan publication: reused={reused} published={published} retained_resident_plans={}",shard.owners.len());}
 Ok(())

}

fn plan_charge(plan:&default_plans::OwnerDeclarationPlan)->usize {
        std::mem::size_of::<default_plans::OwnerDeclarationPlan>()+64+plan.identity.capacity()+plan.semantic_identity.capacity()+plan.explicit_parent.as_ref().map_or(0,String::capacity)
            +plan.expressions.capacity()*std::mem::size_of::<default_plans::OwnerFieldExpression>()
            +plan.expressions.iter().map(|field|field.name.capacity()+field.expression.as_ref().map_or(0,String::capacity)).sum::<usize>()
            +plan.const_member_ordinals.capacity()*std::mem::size_of::<usize>()
            +plan.operation_keys.capacity()*std::mem::size_of::<String>()+plan.operation_keys.iter().map(String::capacity).sum::<usize>()
            +plan.operation_members.as_ref().map_or(0,|rows|rows.capacity()*std::mem::size_of::<(usize,usize)>())
            +plan.mutable_names.iter().map(|name|name.capacity()+64).sum::<usize>()
            +plan.field_types.iter().map(|(name,kind)|name.capacity()+kind.capacity()+96).sum::<usize>()
    }

fn shard_charge(shard:&SourceShard)->usize {
    shard.source_receipt.as_ref().map_or(0,dm_store::OwnedPackedReceipt::retained_bytes)+shard.source_pin.as_ref().map_or(0,dm_store::RootPin::retained_bytes)+shard.plan_rows.as_ref().map_or(0,|rows|rows.capacity()*std::mem::size_of::<SourcePlanRow>()+rows.iter().map(|row|row.path.capacity()+row.identity.capacity()+row.semantic.capacity()+512+row.result.key().len()+row.result.locator().name.len()).sum::<usize>())+256+shard.identity.capacity()+shard.owners.capacity()*std::mem::size_of::<(String,Arc<default_plans::OwnerDeclarationPlan>)>()
        +shard.owners.iter().map(|(path,plan)|path.capacity()+plan_charge(plan)).sum::<usize>()
        +shard.owner_slots.iter().map(|(path,slots)|path.capacity()+slots.capacity()*std::mem::size_of::<usize>()+96).sum::<usize>()
        +shard.global_slots.as_ref().map_or(0,|rows|rows.capacity()*std::mem::size_of::<SourceGlobalSlot>()+rows.iter().map(|row|row.name.capacity()+row.identity.capacity()).sum::<usize>())+shard.global_fields.as_ref().map_or(0,GlobalFields::retained_bytes)
        +shard.globals.capacity()*std::mem::size_of::<(String,Field)>()
        +shard.globals.iter().map(|(name,field)|name.capacity()+field.expression.as_ref().map_or(0,String::capacity)+128).sum::<usize>()
}
fn cached_shard(ast:&Arc<dm_syntax::AstFile>)->Option<Arc<SourceShard>> {
    let cache=source_shards().lock().unwrap_or_else(|e|e.into_inner());
    let entry=cache.entries.get(&(Arc::as_ptr(ast) as usize))?;
    entry.source.upgrade().filter(|source|Arc::ptr_eq(source,ast)).and_then(|_|entry.shard.upgrade())
}
fn retain_shard(ast:&Arc<dm_syntax::AstFile>,shard:&Arc<SourceShard>) {
    let pointer=Arc::as_ptr(ast) as usize;
    let mut items=Vec::new();collect_type_items(&ast.items,&mut items);
    let mut occurrences=Vec::new();
    if items.len()==shard.len(){
        for(slot,item)in items.iter().enumerate(){
            let Some((path,_,_))=shard.descriptor(slot)else{continue;};
            // The exact current AST receipt is minted at source admission,
            // including exact ordered authored operation inputs. Consumers never
            // substitute path membership for this producer identity check.
            if item.header.trim()==path{
                occurrences.push((*item as *const Item as usize,slot));
            }
        }
    }
    occurrences.sort_unstable();occurrences.shrink_to_fit();
    // Charge compact occurrence storage plus the shared BTree address index.
    let bytes=384+occurrences.capacity()*std::mem::size_of::<(usize,usize)>()+occurrences.len()*96;
    let mut cache=source_shards().lock().unwrap_or_else(|e|e.into_inner());cache.remove(pointer);
    while cache.bytes.saturating_add(bytes)>16*1024*1024||cache.entries.len()>=8192{
        let Some(key)=cache.entries.keys().next().copied()else{break;};cache.remove(key);
    }
    if bytes<=16*1024*1024{
        for(item,_)in &occurrences{cache.item_sources.insert(*item,pointer);}
        cache.bytes+=bytes;cache.entries.insert(pointer,SourceShardEntry{source:Arc::downgrade(ast),shard:Arc::downgrade(shard),occurrences,bytes});
    }
}
/// Runtime source-occurrence acceleration, licensed by a live immutable AST
/// producer and its exact authenticated output. Neither pointer enters identity.
fn produced_owner_route(item:&Item)->Option<OwnerPlanRoute>{
 let pointer=item as *const Item as usize;let cache=source_shards().lock().unwrap_or_else(|e|e.into_inner());
 let source=*cache.item_sources.get(&pointer)?;let entry=cache.entries.get(&source)?;
 let ast=entry.source.upgrade()?;if Arc::as_ptr(&ast)as usize!=source{return None;}
 let index=entry.occurrences.binary_search_by_key(&pointer,|(item,_)|*item).ok()?;
 let shard=entry.shard.upgrade()?;let slot=entry.occurrences[index].1;
 (shard.descriptor(slot)?.0==item.header.trim()).then_some(OwnerPlanRoute{shard,slot,occurrence:None,read_lease:None})
}

// The generic query scanner charges every scalar as a potential large enum.
// A source roster has a fixed schema: digest bytes are stack scalars, plan rows
// contain only strings/descriptors, and slot arrays contain usize values. Walk
// its borrowed framing and charge those actual collection layouts before serde.
fn source_roster_allocation(bytes:&[u8])->Result<usize,String>{
 #[derive(Deserialize)]
 struct KeyAdmission<'a>{namespace:&'a str,name:&'a str}
 #[derive(Deserialize)]
 struct ResultAdmission<'a>{key:&'a str,address:&'a str,#[serde(borrow)] locator:KeyAdmission<'a>,#[serde(rename="digest")] _digest:serde::de::IgnoredAny,#[serde(rename="dependencies")] _dependencies:serde::de::IgnoredAny}
 #[derive(Deserialize)]
 struct PlanAdmission<'a>{path:&'a str,identity:&'a str,semantic:&'a str,#[serde(borrow)] result:ResultAdmission<'a>}
 #[derive(Deserialize)]
 struct GlobalAdmission<'a>{name:&'a str,identity:&'a str}
 fn text(bytes:&[u8])->Result<&str,String>{rmp_serde::from_slice(bytes).map_err(|e|format!("source roster text: {e}"))}
 fn strings(values:&[&str])->Result<usize,String>{
  if values.iter().any(|value|value.len()>16384){return Err("source roster string bound".into());}
  Ok(values.iter().map(|value|value.len().saturating_mul(4)+64).sum())
 }
 if bytes.len()>8*1024*1024{return Err("source roster wire bound".into());}
 if source_budget::allocation_bound(bytes).map_err(|e|e.to_string())?.is_none(){return Err("source roster framing/depth unsupported".into());}
 let mut map=source_budget::Map::new(bytes,9).map_err(|e|e.to_string())?;
 let mut charge=std::mem::size_of::<SourceShard>()+4096;let mut seen=0u16;
 while let Some((key,value))=map.next().map_err(|e|e.to_string())?{
  let name=text(key)?;
  let bit=match name{"identity"=>1,"owners"=>2,"globals"=>4,"global_slots"=>8,"global_fields"=>16,"owner_slots"=>32,"frontier_only"=>64,"plan_rows"=>128,_=>return Err("unsupported source roster field".into())};
  if seen&bit!=0{return Err("duplicate source roster field".into());}seen|=bit;
  match name{
   "identity"=>charge=charge.saturating_add(strings(&[text(value)?])?),
   "owners"|"globals"=>{let rows=source_budget::Array::new(value,0).map_err(|e|e.to_string())?;rows.finish().map_err(|e|e.to_string())?;},
   "frontier_only"=>{if rmp_serde::from_slice::<bool>(value).map_err(|e|e.to_string())?{return Err("source roster frontier-only payload".into());}},
   "plan_rows"=>{
    let mut rows=source_budget::Array::new(value,65536).map_err(|e|e.to_string())?;
    charge=charge.saturating_add(rows.len().saturating_mul(2*std::mem::size_of::<SourcePlanRow>()+512));
    while let Some(row)=rows.next().map_err(|e|e.to_string())?{
     let row:PlanAdmission<'_>=rmp_serde::from_slice(row).map_err(|e|format!("source roster plan framing: {e}"))?;
     charge=charge.saturating_add(strings(&[row.path,row.identity,row.semantic,row.result.key,row.result.address,row.result.locator.namespace,row.result.locator.name])?);
    }rows.finish().map_err(|e|e.to_string())?;
   },
   "global_slots"=>{
    let mut rows=source_budget::Array::new(value,65536).map_err(|e|e.to_string())?;
    charge=charge.saturating_add(rows.len().saturating_mul(2*std::mem::size_of::<SourceGlobalSlot>()+128));
    while let Some(row)=rows.next().map_err(|e|e.to_string())?{let row:GlobalAdmission<'_>=rmp_serde::from_slice(row).map_err(|e|e.to_string())?;charge=charge.saturating_add(strings(&[row.name,row.identity])?);}
    rows.finish().map_err(|e|e.to_string())?;
   },
   "owner_slots"=>{
    let mut owners=source_budget::Map::new(value,65536).map_err(|e|e.to_string())?;let mut total=0usize;
    while let Some((name,slots))=owners.next().map_err(|e|e.to_string())?{
     charge=charge.saturating_add(strings(&[text(name)?])?).saturating_add(256);
     let mut slots=source_budget::Array::new(slots,65536).map_err(|e|e.to_string())?;total=total.saturating_add(slots.len());
     if total>65536{return Err("source roster total slot bound".into());}
     charge=charge.saturating_add(slots.len().saturating_mul(2*std::mem::size_of::<usize>()+2));
     while let Some(slot)=slots.next().map_err(|e|e.to_string())?{rmp_serde::from_slice::<usize>(slot).map_err(|e|e.to_string())?;}
     slots.finish().map_err(|e|e.to_string())?;
    }owners.finish().map_err(|e|e.to_string())?;
   },
   "global_fields"=>{
    charge=charge.saturating_add(32768);
    let mut fields=source_budget::Map::new(value,2).map_err(|e|e.to_string())?;let mut field_seen=0u8;
    while let Some((key,value))=fields.next().map_err(|e|e.to_string())?{match text(key)?{
     "fields"=>{if field_seen&1!=0{return Err("duplicate source fields descriptor".into());}field_seen|=1;
      charge=charge.saturating_add(source_budget::allocation_bound(value).map_err(|e|e.to_string())?.ok_or("source field descriptor framing")?);
     },
     "identities"=>{if field_seen&2!=0{return Err("duplicate source field identities".into());}field_seen|=2;
      let mut identities=source_budget::Map::new(value,65536).map_err(|e|e.to_string())?;
      while let Some((key,value))=identities.next().map_err(|e|e.to_string())?{charge=charge.saturating_add(strings(&[text(key)?,text(value)?])?).saturating_add(256);}
      identities.finish().map_err(|e|e.to_string())?;
     },_=>return Err("unsupported source fields member".into()),
    }}fields.finish().map_err(|e|e.to_string())?;if field_seen!=3{return Err("incomplete source fields framing".into());}
   },_=>unreachable!(),
  }
  if charge>LIMIT{return Err(format!("source roster allocation bound: wire={} decoded_allowance={charge} limit={LIMIT}",bytes.len()));}
 }
 map.finish().map_err(|e|e.to_string())?;
 if seen!=255{return Err("incomplete source roster framing".into());}
 Ok(charge)
}
fn decode_source_roster(bytes:&[u8],identity:&str,store:&Store)->Result<SourceShard,String>{
 let allowance=source_roster_allocation(bytes)?;
 let _decode=reserve_source(allowance).ok_or("source roster concurrent decode exceeds working admission")?;
 decode_source_roster_admitted(bytes,identity,store)
}
fn decode_source_roster_admitted(bytes:&[u8],identity:&str,store:&Store)->Result<SourceShard,String>{
 let mut shard:SourceShard=rmp_serde::from_slice(bytes).map_err(|e|format!("source roster: {e}"))?;
 if shard.identity!=identity||shard.frontier_only||!shard.owners.is_empty()||shard.plan_rows.is_none()||shard.global_slots.is_none()||shard.global_fields.is_none()||shard.len()>65536||shard.global_len()>65536{return Err("source roster identity/count mismatch".into());}
 if let Some(rows)=&shard.global_slots{
  if !shard.globals.is_empty(){return Err("source global producer mixed with legacy fields".into());}
  let fields=shard.global_fields.as_mut().ok_or("source global producer absent")?;
  if fields.len()!=rows.len(){return Err("source global complete slot count mismatch".into());}
  for(slot,row)in rows.iter().enumerate(){if row.name.len()>16384||row.identity!=fields.identity(&slot.to_string()){return Err("source global slot projection mismatch".into());}}
  fields.bind(store)?;
 }else if shard.global_fields.is_some(){return Err("source global producer lacks slots".into());}
 let mut covered=vec![false;shard.len()];
 for(path,slots)in &shard.owner_slots{for slot in slots{
  let bit=covered.get_mut(*slot).ok_or("source roster ordinal out of bounds")?;
  if *bit||shard.descriptor(*slot).is_none_or(|row|row.0!=path){return Err("source roster coverage mismatch".into());}*bit=true;
 }}
 if covered.iter().any(|bit|!*bit){return Err("source roster incomplete".into());}
 if let Some(rows)=&shard.plan_rows{let query=dm_store::QueryResults::new(store.clone(),source_plan_namespace()).map_err(|e|e.to_string())?;for row in rows{if row.result.key()!=row.identity{return Err("source plan descriptor mismatch".into());}
  query.validate_descriptor(&row.result).map_err(|e|e.to_string())?;
 }}
 Ok(shard)
}
fn check_source_roster_header(bytes:&[u8],expected:&str)->Result<(),String>{
 // Required framing and source-key checks do not allocate the ignored plan or
 // directory fields, even when optional carry cannot admit a decoded roster.
 source_budget::allocation_bound(bytes).map_err(|e|e.to_string())?.ok_or("unsupported source roster framing")?;
 #[derive(Deserialize)]
 struct Header<'a>{#[serde(borrow)] identity:&'a str,#[serde(default)] frontier_only:bool}
 let header:Header<'_>=rmp_serde::from_slice(bytes).map_err(|e|format!("source roster header: {e}"))?;
 if header.identity!=expected||header.frontier_only{return Err("source roster header identity mismatch".into());}Ok(())
}
fn visit_source_rosters(store:&Store,packed:&dm_store::PackedRecords,names:&[String],visit:&mut impl FnMut(&[String],Vec<Option<(Vec<u8>,dm_store::OwnedPackedReceipt)>>,Arc<dm_store::ProducerStage>)->Result<(),String>)->Result<(),String>{
 if names.is_empty(){return Ok(());}
 let stage=Arc::new(store.begin_producer_stage(None).map_err(|e|e.to_string())?);
 match packed.read_many_owned_receipts(names,8*1024*1024,8*1024*1024,&stage,None){
  Ok(rows)=>{for(name,row)in names.iter().zip(&rows){if let Some((bytes,_))=row{check_source_roster_header(bytes,name)?;}}visit(names,rows,stage)},
  Err(error)if error.kind()==std::io::ErrorKind::InvalidInput&&names.len()>1=>{
   // Failed stages own no returned payload. Release them before entering the
   // next bounded batch; the caller consumes each success before the next read.
   drop(stage);let middle=names.len()/2;
   visit_source_rosters(store,packed,&names[..middle],visit)?;
   visit_source_rosters(store,packed,&names[middle..],visit)
  },Err(error)=>Err(error.to_string()),
 }
}

fn shards_for(asts:&[&Arc<dm_syntax::AstFile>],workers:usize,previous:Option<&Arc<SemanticDeclarations>>,context:Option<&Arc<SemanticArtifactContext>>)->Result<Vec<Arc<SourceShard>>,String> {
    let (store,packed)=context.map(|context|(Some(context.store.clone()),context.packed.get(&shard_namespace()).cloned())).unwrap_or_default();
    let previous_shards:BTreeMap<_,_>=previous.and_then(|model|model.source_index.as_ref()).into_iter().flat_map(|index|index.shards.iter()).filter(|shard|!shard.frontier_only&&context.is_none_or(|context|context.accepts_shard(shard))).map(|shard|(shard.identity.as_str(),shard)).collect();
    let mut result=Vec::with_capacity(asts.len());
    // Address only changed source fragments. Hydration has one shared bounded
    // read path; no namespace inventories or per-fragment database sessions.
    for window in asts.chunks(128) {
        let mut candidates:Vec<_>=window.iter().map(|ast|cached_shard(ast).filter(|shard|context.is_none_or(|context|context.accepts_shard(shard)))).collect();
        let identities:Vec<_>=window.iter().zip(&candidates).map(|(ast,candidate)|candidate.is_none().then(||shard_identity(&ast.items))).collect();
        for ((ast,candidate),identity) in window.iter().zip(candidates.iter_mut()).zip(&identities) {if candidate.is_none() {if let Some(shard)=identity.as_ref().and_then(|identity|previous_shards.get(identity.as_str())) {retain_shard(ast,shard);*candidate=Some(Arc::clone(shard));}}}
        let keys:Vec<_>=identities.iter().zip(&candidates).filter_map(|(identity,candidate)|candidate.is_none().then(||identity.as_ref()).flatten()).map(|identity|Key::new(shard_namespace(),identity)).collect();
        let mut restored=BTreeMap::new();
        if let (Some(store),Some(packed))=(&store,&packed){
         // One exact before/after witness and stage acquisition per bounded
         // source window. Every decoded roster retains that producer closure.
         let names=keys.iter().map(|key|key.name.clone()).collect::<Vec<_>>();
         visit_source_rosters(store,packed,&names,&mut |names,rows,stage|{
          for(name,row)in names.iter().zip(rows){
           let Some((bytes,receipt))=row else{continue;};
           let mut shard=decode_source_roster(&bytes,name,store)?;
           shard.source_receipt=Some(receipt);shard.source_stage=Some(Arc::clone(&stage));shard.source_store=Some(store.clone());shard.retained_bytes=shard_charge(&shard);
           restored.insert(name.clone(),Arc::new(shard));
          }Ok(())
         })?;

        }
        // Batch pure syntax derivation for all missing shards in this window.
        // Required changed owner/global producers demand their own defaults.
        // Prefetching every Var subtree here would hydrate unchanged and
        // procedure-local declarations before descriptor carry can select misses.
        for ((ast,candidate),identity) in window.iter().zip(candidates.iter_mut()).zip(identities) {
            let shard=if let Some(shard)=candidate.take() {shard} else {
                let identity=identity.expect("missing source shard identity");
                let shard=if let Some(shard)=restored.get(&identity) {Arc::clone(shard)} else {
                    derive_prepared_shard(&ast.items,identity,workers,previous,context)?
                };
                shard
            };
            result.push(shard);
        }
    }
    if let Some(context)=context{context.finish_source_publication()?;}
    // Global content-cache visibility starts only after the complete cohort
    // owns Applied parents. Another session cannot observe planned descriptors
    // whose leaves/head are still pending in this session's private writer.
    for(ast,shard)in asts.iter().zip(&result){retain_shard(ast,shard);}
    Ok(result)
}
// A frontier is a directory over existing owner/shard query artifacts, not a
// second semantic model. Its compact pages survive whole frontend eviction.
fn frontier_namespace()->String {format!("semantic-owner-frontier-v1-{}",env!("DM_EMISSION_FINGERPRINT"))}
const FRONTIER_BYTES:usize=24*1024*1024;
#[derive(Serialize,Deserialize)]
struct FrontierHead {version:u32,builtin:String,#[serde(deserialize_with="frontier_keys")] pages:Vec<String>,#[serde(default,deserialize_with="frontier_parts")] parts:Vec<FrontierPartLocator>,#[serde(default)] source_roster:Option<[u8;32]>,#[serde(default)] global_capsules:Option<[String;2]>}
#[derive(Serialize,Deserialize)]
struct FrontierPartLocator{role:u8,bucket:u16,start:usize,end:usize,source:Option<[u8;32]>}
fn frontier_parts<'de,D:serde::Deserializer<'de>>(d:D)->Result<Vec<FrontierPartLocator>,D::Error>{frontier_bounded::<D,FrontierPartLocator,800>(d)}
#[derive(Clone,Default)]
struct FrontierPartition{members:im::OrdSet<Arc<str>>,key_bytes:usize,pages:Arc<[String]>,source:Option<[u8;32]>,encoded_bytes:usize}
#[derive(Clone,Default)]
pub(super) struct FrontierDirectory{parts:im::OrdMap<(u8,u16),Arc<FrontierPartition>>,routes_complete:bool}
impl FrontierDirectory{
 pub(super) fn resident_bytes(&self)->usize{std::mem::size_of::<Self>()+self.parts.values().map(|part|192+part.members.len()*96+part.key_bytes+part.pages.len()*std::mem::size_of::<String>()+part.pages.iter().map(String::capacity).sum::<usize>()).sum::<usize>()}
 fn bucket(name:&str)->u16{Sha256::digest(name.as_bytes())[0]as u16}
 fn update(&mut self,role:u8,name:&str,present:bool)->bool{
  let key=(role,Self::bucket(name));let mut part=self.parts.get(&key).map(|part|(**part).clone()).unwrap_or_default();
  let exists=part.members.contains(name);if exists!=present{if present{part.members.insert(Arc::from(name));part.key_bytes+=name.len();}else{part.members.remove(name);part.key_bytes=part.key_bytes.saturating_sub(name.len());}}
  self.parts.insert(key,Arc::new(part));true
 }
}
fn frontier_bounded<'de,D,T,const LIMIT:usize>(d:D)->Result<Vec<T>,D::Error>
where D:serde::Deserializer<'de>,T:Deserialize<'de> {
    struct Visitor<T,const LIMIT:usize>(std::marker::PhantomData<T>);
    impl<'de,T:Deserialize<'de>,const LIMIT:usize> serde::de::Visitor<'de> for Visitor<T,LIMIT> {
        type Value=Vec<T>;
        fn expecting(&self,f:&mut std::fmt::Formatter)->std::fmt::Result{write!(f,"at most {LIMIT} frontier records")}
        fn visit_seq<A:serde::de::SeqAccess<'de>>(self,mut seq:A)->Result<Self::Value,A::Error>{
            if seq.size_hint().is_some_and(|n|n>LIMIT){return Err(serde::de::Error::custom("frontier record count exceeds bound"));}
            let mut out=Vec::with_capacity(seq.size_hint().unwrap_or(0).min(LIMIT));
            while out.len()<LIMIT {match seq.next_element()?{Some(row)=>out.push(row),None=>return Ok(out)}}
            if seq.next_element::<serde::de::IgnoredAny>()?.is_some(){return Err(serde::de::Error::custom("frontier record count exceeds bound"));}Ok(out)
        }
    }
    d.deserialize_seq(Visitor::<T,LIMIT>(std::marker::PhantomData))
}
fn frontier_keys<'de,D:serde::Deserializer<'de>>(d:D)->Result<Vec<String>,D::Error>{frontier_bounded::<D,String,4096>(d)}
#[derive(Serialize,Deserialize)]
enum FrontierRow {
    Source {identity:String,owner_slots:BTreeMap<String,Vec<usize>>,globals:Vec<String>},
    OwnerRoutes {path:String,key:String,roster:[u8;32],count:usize,#[serde(deserialize_with="source_route_slots")] routes:Vec<SourceRouteSlot>},
}
#[derive(Clone,Serialize,Deserialize)]
struct SourceRouteSlot {source:String,occurrence:usize,slot:usize}
fn source_route_slots<'de,D:serde::Deserializer<'de>>(d:D)->Result<Vec<SourceRouteSlot>,D::Error>{frontier_bounded::<D,SourceRouteSlot,65536>(d)}
/// Header-only restore deliberately ignores route arrays after framing preflight.
#[derive(Deserialize)]
enum FrontierRowHeader {
 Source {identity:String,owner_slots:BTreeMap<String,Vec<usize>>,globals:Vec<String>},
 OwnerRoutes {path:String,key:String,roster:[u8;32],count:usize,routes:serde::de::IgnoredAny},
}
struct SourceRouteReader {store:Store,packed:dm_store::PackedRecords,pin:dm_store::RootPin,shards:Arc<[Arc<SourceShard>]>,positions:Arc<BTreeMap<(String,usize),usize>>,roster:[u8;32]}
#[derive(Clone)]
struct StoredOwnerRoutes {page:String,row:usize,path:String,key:String,count:usize,roster:[u8;32]}
fn source_roster_identity(shards:&[Arc<SourceShard>])->[u8;32]{
 let mut hash=Sha256::new();hash.update(b"semantic-source-route-roster-v1\0");
 hash.update((shards.len()as u64).to_le_bytes());
 for source in shards {hash.update((source.identity.len()as u64).to_le_bytes());hash.update(source.identity.as_bytes());}
 hash.finalize().into()
}
fn source_positions(shards:&[Arc<SourceShard>])->BTreeMap<(String,usize),usize>{
 let mut ranks=BTreeMap::<&str,usize>::new();let mut rows=BTreeMap::new();
 for(ordinal,source)in shards.iter().enumerate(){let rank=ranks.entry(&source.identity).or_default();rows.insert((source.identity.clone(),*rank),ordinal);*rank+=1;}rows
}

fn source_route_identity(path:&str,key:&str,rows:&[SourceRouteSlot])->[u8;32]{
 let mut hash=Sha256::new();hash.update(b"semantic-owner-route-projection-v1\0");
 for value in [path,key]{hash.update((value.len()as u64).to_le_bytes());hash.update(value.as_bytes());}
 hash.update((rows.len()as u64).to_le_bytes());
 for row in rows{hash.update((row.source.len()as u64).to_le_bytes());hash.update(row.source.as_bytes());hash.update((row.occurrence as u64).to_le_bytes());hash.update((row.slot as u64).to_le_bytes());}
 hash.finalize().into()
}
impl SourceRouteReader {
 fn page(&self,name:&str)->Result<Option<Arc<SourceRoutePage>>,String>{
  if self.pin.database_path()!=self.store.database_path(){return Err("source route pin/store mismatch".into());}
  let cache_key=format!("{:x}:{name}",Sha256::digest(self.roster));
  {let window=source_plan_window().lock().unwrap_or_else(|e|e.into_inner());if let Some(page)=window.route_pages.get(&cache_key){return Ok(Some(Arc::clone(page)));}}
  let Some(mut lease)=reserve_source(2*1024*1024+256)else{return Ok(None);};
  let bytes=self.packed.read_many(&[name.to_owned()],2*1024*1024,2*1024*1024,None).map_err(|e|e.to_string())?.pop().flatten().ok_or("owned source route page absent")?;
  if name!=format!("{:x}",Sha256::digest(&bytes)){return Err("source route page identity mismatch".into());}
  if !resize_source(&mut lease,2*1024*1024+256,bytes.capacity()+cache_key.len()+256){return Ok(None);}
  let page=Arc::new(SourceRoutePage{bytes,_lease:lease});let mut window=source_plan_window().lock().unwrap_or_else(|e|e.into_inner());
  if let Some(existing)=window.route_pages.get(&cache_key){return Ok(Some(Arc::clone(existing)));}
  if window.route_pages.len()>=8{if let Some(key)=window.route_pages.keys().next().cloned(){window.route_pages.remove(&key);}}
  window.route_pages.insert(cache_key,Arc::clone(&page));Ok(Some(page))
 }
}
impl StoredOwnerRoutes {
 fn resolve(&self,current:&SourceDeclarationIndex)->Result<Option<Arc<Vec<OwnerPlanRoute>>>,String>{
  let reader=current.route_reader.as_ref().ok_or("owned source route reader absent")?;
  let Some(page)=reader.page(&self.page)?else{return Ok(None);};
  let mut array=source_budget::Array::new(&page.bytes,256).map_err(|e|e.to_string())?;
  if self.row>=array.len(){return Err("source route row ordinal invalid".into());}
  let Some(_raw)=reserve_source(1024*1024)else{return Ok(None);};
  let mut target=None;let mut ordinal=0usize;
  while let Some(row)=array.next().map_err(|e|e.to_string())?{if ordinal==self.row{target=Some(source_budget::bytes(row,1024*1024).map_err(|e|e.to_string())?);}ordinal+=1;}
  array.finish().map_err(|e|e.to_string())?;
  let bytes=target.ok_or("source route row absent")?;
  let allowance=source_budget::allocation_bound(&bytes).map_err(|e|e.to_string())?.ok_or("source route row framing unsupported")?;
  let Some(mut lease)=reserve_source(allowance)else{return Ok(None);};
  let row:FrontierRow=rmp_serde::from_slice(&bytes).map_err(|e|format!("source route row: {e}"))?;
  let FrontierRow::OwnerRoutes{path,key,roster,count,routes}=row else{return Err("source route row tag mismatch".into());};
  if path!=self.path||key!=self.key||roster!=self.roster||count!=self.count||count!=routes.len()||count==0{return Err("source route header mismatch".into());}
  if source_route_identity(&path,&key,&routes)!=roster{return Err("source route projection identity mismatch".into());}
  let prior_positions=&reader.positions;
  let mut output=Vec::with_capacity(routes.len());let mut previous=None;
  for row in routes{
   let old=*prior_positions.get(&(row.source.clone(),row.occurrence)).ok_or("source route prior occurrence absent")?;
   if previous.is_some_and(|previous|previous>=(old,row.slot)){return Err("source route order/duplicate invalid".into());}previous=Some((old,row.slot));
   if !reader.shards[old].owner_slots.get(&path).is_some_and(|slots|slots.contains(&row.slot)){return Err("source route prior slot/owner mismatch".into());}
   let ordinal=*current.positions.get(&(row.source,row.occurrence)).ok_or("source route current occurrence absent")?;
   let shard=&current.shards[ordinal];
   if !shard.owner_slots.get(&path).is_some_and(|slots|slots.contains(&row.slot)){return Err("source route current slot/owner mismatch".into());}
   output.push(OwnerPlanRoute{shard:Arc::clone(shard),slot:row.slot,occurrence:Some(row.occurrence),read_lease:None});
  }
  let retained=output.capacity()*std::mem::size_of::<OwnerPlanRoute>()+128;
  if !resize_source(&mut lease,allowance,retained){return Ok(None);}
  let lease=Arc::new(lease);for row in &mut output{row.read_lease=Some(Arc::clone(&lease));}Ok(Some(Arc::new(output)))
 }
}

fn persist_frontier(model:&SemanticDeclarations,authored_changed:&BTreeSet<String>,routes_changed:&BTreeSet<String>)->Option<(dm_store::RootPin,Arc<FrontierDirectory>,GlobalFields,GlobalFields)> {
    let Some(index)=model.source_index.as_ref()else{return None;};
    let context=index.context.as_ref()?;
    let publisher=context.publisher.as_ref()?;
    let store=context.store.clone();
    let packed=context.packed.get(&frontier_namespace())?.clone();
    let owner_records=context.packed.get(&namespace())?.clone();
    let source_records=context.packed.get(&shard_namespace())?.clone();
    flush();
    // Existing page/pending/edge/row caps reserve one bounded publication
    // window, including simultaneous row and positional-byte page encoding.
    let _publication_lease=reserve_source(10*1024*1024)?;
    let stage=store.begin_producer_stage(None).ok()?;
    let cold=model.frontier_directory.is_none();
    let mut directory=model.frontier_directory.as_ref().map(|directory|(**directory).clone()).unwrap_or_default();
    let mut dirty=BTreeSet::new();
    if cold||!directory.routes_complete{
        for name in model.recipes.keys(){directory.update(0,name,true);dirty.insert((0,FrontierDirectory::bucket(name)));}
    }
    if !cold{
        for name in model.changes.owners.iter().chain(routes_changed){directory.update(0,name,model.recipes.contains_key(name));dirty.insert((0,FrontierDirectory::bucket(name)));}
    }
    let old_global_parts=directory.parts.keys().copied().filter(|(role,_)|matches!(*role,1|2)).collect::<Vec<_>>();
    for key in old_global_parts{directory.parts.remove(&key);}
    let _=authored_changed;
    // Immutable source identities preserve encounter order and repeated includes.
    // This scans compact current IDs only, never unchanged owner-slot metadata.
    let source_count=index.shards.len().div_ceil(256);
    if source_count>32{return None;}
    for (ordinal,shards) in index.shards.chunks(256).enumerate(){
        let identity=crate::content_hash::compact(b"semantic-frontier-source-part-v1",&shards.iter().map(|shard|shard.identity.as_str()).collect::<Vec<_>>())?;
        let key=(3,u16::try_from(ordinal).ok()?);
        if directory.parts.get(&key).is_some_and(|part|part.source==Some(identity)){continue;}
        let mut part=FrontierPartition::default();part.source=Some(identity);directory.parts.insert(key,Arc::new(part));dirty.insert(key);
    }
    let removed=directory.parts.keys().copied().filter(|(role,bucket)|*role==3&&usize::from(*bucket)>=source_count).collect::<Vec<_>>();
    for key in removed{directory.parts.remove(&key);}

    let mut page=Vec::<Vec<u8>>::new();let mut page_bytes=0usize;let mut total=0usize;let mut page_encoded_total=0usize;let mut pages=Vec::new();
    let mut pending=Vec::<(String,Vec<u8>)>::new();let mut pending_bytes=0usize;
    let mut page_dependencies=Vec::<(Key,Key)>::new();
    let mut pending_dependencies=BTreeMap::<String,Vec<(Key,Key)>>::new();
    fn flush_pending(store:&Store,packed:&dm_store::PackedRecords,stage:&dm_store::ProducerStage,pending:&mut Vec<(String,Vec<u8>)>,bytes:&mut usize,dependencies:&mut BTreeMap<String,Vec<(Key,Key)>>)->Option<()> {
        if pending.is_empty(){return Some(());}
        // Publish locator heads through PackedRecords itself. An ordinary Put
        // changes their mandatory inline envelope into a CAS envelope, which
        // cannot be decoded by the packed reader. Rewriting the bounded page
        // batch also repairs legacy malformed heads without trusting them.
        let targets:Vec<_>=dependencies.values().flat_map(|rows|rows.iter().map(|(packed,_)|packed.clone())).collect::<std::collections::BTreeSet<_>>().into_iter().collect();
        if targets.len()>8192{return None;}
        let reads=store.begin_producer_stage(None).ok()?;
        let mut observed_values=Vec::new();
        for group in targets.chunks(1024){let observed=store.read_many_bounded(group,1024,8*1024*1024,None).ok()?;
            let present=observed.witnesses.iter().filter(|w|w.value_digest.is_some()).cloned().collect::<Vec<_>>();
            if !present.is_empty()&&reads.retain_named(&present,None).ok()?!=dm_store::Commit::Applied{return None;}
            observed_values.extend(observed.values);
        }
        let available:BTreeSet<_>=targets.iter().zip(&observed_values).filter_map(|(key,value)|value.is_some().then_some(key.clone())).collect();
        let mut logical=BTreeMap::new();
        for (name,_) in pending.iter() {
            let mut children=Vec::new();
            for (target,_) in dependencies.get(name).into_iter().flatten() {
                if !available.contains(target){return None;}children.push(target.clone());
            }
            children.sort();children.dedup();logical.insert(packed.locator_key(name),children);
        }
        if !matches!(packed.write_many_owned(pending,&logical,stage,None),Ok(dm_store::Commit::Applied)){return None;}
        pending.clear();dependencies.clear();*bytes=0;Some(())
    }
    fn flush_page(store:&Store,packed:&dm_store::PackedRecords,stage:&dm_store::ProducerStage,encoded_total:&mut usize,page:&mut Vec<Vec<u8>>,bytes:&mut usize,pages:&mut Vec<String>,pending:&mut Vec<(String,Vec<u8>)>,pending_bytes:&mut usize,page_dependencies:&mut Vec<(Key,Key)>,pending_dependencies:&mut BTreeMap<String,Vec<(Key,Key)>>)->Option<()> {
        if page.is_empty(){return Some(());}
        let encoded=bounded_encode(page,2*1024*1024).ok()?;*encoded_total=encoded_total.saturating_add(encoded.len());let key=format!("{:x}",Sha256::digest(&encoded));
        // Record edges also consume bounded publication memory; sparse source
        // metadata must not create an unbounded dependency directory.
        let edge_bytes:usize=pending_dependencies.values().chain(std::iter::once(&*page_dependencies)).flatten().map(|(packed,legacy)|packed.namespace.len()+packed.name.len()+legacy.namespace.len()+legacy.name.len()+128).sum();
        if edge_bytes>1024*1024 {flush_pending(store,packed,stage,pending,pending_bytes,pending_dependencies)?;}
        if pending_bytes.saturating_add(encoded.len())>4*1024*1024 {flush_pending(store,packed,stage,pending,pending_bytes,pending_dependencies)?;}
        *pending_bytes=pending_bytes.saturating_add(encoded.len());pending.push((key.clone(),encoded));
        pending_dependencies.insert(key.clone(),std::mem::take(page_dependencies));
        pages.push(key);page.clear();*bytes=0;Some(())
    }
    let result=(||->Option<(dm_store::RootPin,Arc<FrontierDirectory>,GlobalFields,GlobalFields)> {
        for key in &dirty{
            let mut part=directory.parts.get(key).map(|part|(**part).clone()).unwrap_or_default();
            let begin=pages.len();let begin_bytes=page_encoded_total;
        let mut append=|row:FrontierRow|->Option<()> {
            let dependencies=match &row {
                FrontierRow::OwnerRoutes{key,routes,..}=>{
                    let mut edges=vec![(owner_records.locator_key(key),Key::new(namespace(),key))];
                    for source in routes.iter().map(|row|row.source.as_str()).collect::<BTreeSet<_>>(){edges.push((source_records.locator_key(source),Key::new(shard_namespace(),source)));}edges
                },
                FrontierRow::Source {identity,..}=>vec![(source_records.locator_key(identity),Key::new(shard_namespace(),identity))],
                _=>Vec::new(),
            };
            let bytes=bounded_encode(&row,1024*1024).ok()?;
            if bytes.len()>1024*1024{return None;}
            total=total.saturating_add(bytes.len());if total>FRONTIER_BYTES{return None;}
            if page.len()>=256||page_bytes.saturating_add(bytes.len())>1024*1024 {flush_page(&store,&packed,&stage,&mut page_encoded_total,&mut page,&mut page_bytes,&mut pages,&mut pending,&mut pending_bytes,&mut page_dependencies,&mut pending_dependencies)?;}
            page_bytes+=bytes.len();page.push(bytes);page_dependencies.extend(dependencies);Some(())
        };
            match key.0{
                0=>for name in &part.members{
                    let key=model.recipes.get(name.as_ref())?.clone();
                    let selected=match index.routes(name){Ok(Some(rows))=>rows,Ok(None)=>return None,Err(error)=>{eprintln!("DM_STORE semantic route publication retained prior frontier: {error}");return None;}};
                    let projection_bytes=selected.len().saturating_mul(std::mem::size_of::<SourceRouteSlot>())+selected.iter().map(|row|row.shard.identity.len()).sum::<usize>();
                    if projection_bytes>1024*1024{return None;}
                    let rows=selected.iter().map(|row|Some(SourceRouteSlot{source:row.shard.identity.clone(),occurrence:row.occurrence?,slot:row.slot})).collect::<Option<Vec<_>>>()?;
                    let roster=source_route_identity(name,&key,&rows);
                    append(FrontierRow::OwnerRoutes{path:name.to_string(),key,roster,count:rows.len(),routes:rows})?;
                },

                3=>{let start=usize::from(key.1)*256;for shard in &index.shards[start..(start+256).min(index.shards.len())]{append(FrontierRow::Source{identity:shard.identity.clone(),owner_slots:shard.owner_slots.clone(),globals:shard.global_names().map(str::to_owned).collect()})?;}},
                _=>return None,
            }
            drop(append);flush_page(&store,&packed,&stage,&mut page_encoded_total,&mut page,&mut page_bytes,&mut pages,&mut pending,&mut pending_bytes,&mut page_dependencies,&mut pending_dependencies)?;
            part.pages=Arc::from(pages[begin..].to_vec());part.encoded_bytes=page_encoded_total-begin_bytes;
            if part.pages.is_empty(){directory.parts.remove(key);}else{directory.parts.insert(*key,Arc::new(part));}
        }
        flush_pending(&store,&packed,&stage,&mut pending,&mut pending_bytes,&mut pending_dependencies)?;
        let encoded_bytes=directory.parts.values().map(|part|part.encoded_bytes).sum::<usize>();if encoded_bytes>FRONTIER_BYTES{return None;}
        // This bounds only compact address/membership metadata; no owner
        // payload is retained here. The model's existing ledger charges it.
        if directory.resident_bytes()>64*1024*1024{return None;}
        let mut pages=Vec::new();let mut parts=Vec::new();
        for ((role,bucket),part) in &directory.parts{let start=pages.len();pages.extend(part.pages.iter().cloned());parts.push(FrontierPartLocator{role:*role,bucket:*bucket,start,end:pages.len(),source:part.source});}
        if pages.len()>4096{return None;}
        let (selected_globals,selected_root)=model.globals.capture_owned(&store,&stage).ok()?;
        let (authored_globals,authored_root)=index.authored_globals.capture_owned(&store,&stage).ok()?;
        let _capsule_encoding_lease=reserve_source(16*1024*1024)?;
        let selected_bytes=bounded_encode(&selected_globals,8*1024*1024).ok()?;
        let authored_bytes=bounded_encode(&authored_globals,8*1024*1024).ok()?;
        if encoded_bytes.saturating_add(selected_bytes.len()).saturating_add(authored_bytes.len())>FRONTIER_BYTES{return None;}
        let capsule_names=[format!("global-selected:{:x}",Sha256::digest(&selected_bytes)),format!("global-authored:{:x}",Sha256::digest(&authored_bytes))];
        let capsule_records=vec![(capsule_names[0].clone(),selected_bytes),(capsule_names[1].clone(),authored_bytes)];
        let capsule_dependencies=BTreeMap::from([(packed.locator_key(&capsule_names[0]),vec![selected_root]),(packed.locator_key(&capsule_names[1]),vec![authored_root])]);
        if packed.write_many_owned(&capsule_records,&capsule_dependencies,&stage,None).ok()?!=dm_store::Commit::Applied{return None;}
        let head=rmp_serde::to_vec(&FrontierHead {version:4,builtin:model.builtin_identity.clone(),pages:pages.clone(),parts,source_roster:Some(source_roster_identity(&index.shards)),global_capsules:Some(capsule_names.clone())}).ok()?;
        if head.len()>512*1024{return None;}
        let mut records=Vec::new();let mut dependencies=BTreeMap::new();let mut roots=Vec::new();
        for group in pages.chunks(512){
            let bytes=rmp_serde::to_vec(group).ok()?;let name=format!("fanout-{:x}",Sha256::digest(&bytes));let key=packed.locator_key(&name);
            dependencies.insert(key.clone(),group.iter().map(|page|packed.locator_key(page)).collect());roots.push(key);records.push((name,bytes));
        }
        let name=format!("head:{:x}",Sha256::digest(&head));let key=packed.locator_key(&name);roots.extend(capsule_names.iter().map(|name|packed.locator_key(name)));dependencies.insert(key.clone(),roots);records.push((name,head));
        if packed.write_many_owned(&records,&dependencies,&stage,None).ok()?!=dm_store::Commit::Applied{return None;}
        let observed=store.read_many_bounded(&[key],36,36+32,None).ok()?;
        let pin=match publisher.lock().unwrap_or_else(|error|error.into_inner()).publish(observed.witnesses.first()?,None){Ok(pin)=>pin,Err(error)=>{eprintln!("DM_STORE semantic frontier scoped publication retained prior root: {error}");return None;}};
        // Eligibility is maintenance, not semantic authority. Once the alias
        // accepted this root, the model must retain its pin even if marking an
        // optional retirement receipt fails conservatively.
        if let Err(error)=stage.mark_complete_packed_members(None){eprintln!("DM_STORE semantic frontier retirement receipts retained conservatively: {error}");}
        directory.routes_complete=true;
        Some((pin,Arc::new(directory),selected_globals,authored_globals))
    })();
    if std::env::var_os("DM_BUILD_TRACE").is_some(){eprintln!("DM_BUILD_TRACE semantic owner frontier publication: success={} metadata_bytes={total} rebuilt_partitions={} cold_inventory={cold}",result.is_some(),dirty.len());}
    result
}
pub(super) fn restore_frontier(builtin:&Dmb,builtin_image:&[u8],context:Option<Arc<SemanticArtifactContext>>)->Option<Arc<SemanticDeclarations>> {
    let started=std::time::Instant::now();let identity=format!("{:x}",Sha256::digest(builtin_image));
    fn rejected(reason:&str){if std::env::var_os("DM_BUILD_TRACE").is_some(){eprintln!("DM_BUILD_TRACE semantic owner frontier rejected: {reason}");}}
    let context=context?;
    let store=context.store.clone();
    let packed=context.packed.get(&frontier_namespace())?.clone();
    let publisher=context.publisher.clone();
    let frontier_pin=match publisher.as_ref(){Some(publisher)=>match publisher.lock().unwrap_or_else(|error|error.into_inner()).pin_current(None){Ok(pin)=>pin,Err(error)=>{rejected(&format!("scoped root pin: {error}"));return None;}},None=>None};
    let head=if let Some(pin)=&frontier_pin{
        let name=&pin.root().name;if packed.locator_key(name)!=*pin.root(){rejected("scoped root namespace");return None;}
        let bytes=match packed.read_many(std::slice::from_ref(name),512*1024,512*1024,None){Ok(mut rows)=>rows.pop().flatten(),Err(error)=>{rejected(&format!("scoped head read: {error}"));return None;}}?;
        if name!=&format!("head:{:x}",Sha256::digest(&bytes)){rejected("scoped head identity");return None;}bytes
    }else{return None;};
    let head:FrontierHead=match rmp_serde::from_slice(&head){Ok(head)=>head,Err(error)=>{rejected(&format!("head schema: {error}"));return None;}};
    if head.version!=4 {rejected("head version");return None;}
    if head.source_roster.is_none(){rejected("source route roster absent");return None;}
    if head.builtin!=identity {rejected("builtin identity");return None;}
    if head.pages.is_empty()||head.pages.len()>4096 {rejected("head page count");return None;}
    let mut directory=Some(FrontierDirectory::default());
    let mut page_parts=Vec::new();
    if let Some(directory)=&mut directory{
        let mut next=0usize;let mut previous=None;
        for part in &head.parts{
            let key=(part.role,part.bucket);
            if part.role>3||(part.role<3&&part.bucket>255)||(part.role==3&&part.bucket>31)||part.start!=next||part.end<=part.start||part.end>head.pages.len()||previous.is_some_and(|previous|previous>=key)||(part.role==3)!=part.source.is_some(){rejected("partition directory shape");return None;}
            directory.parts.insert(key,Arc::new(FrontierPartition{pages:Arc::from(head.pages[part.start..part.end].to_vec()),source:part.source,..Default::default()}));
            page_parts.extend(std::iter::repeat_n(key,part.end-part.start));next=part.end;previous=Some(key);
        }
        if next!=head.pages.len(){rejected("partition directory extent");return None;}
    }
    let mut source_parts=BTreeMap::<(u8,u16),Vec<String>>::new();let mut page_ordinal=0usize;
    let builtins=builtin_model(builtin,&identity);let mut recipes=im::HashMap::new();
    let mut route_rows=Vec::new();let mut shards=Vec::new();let mut total=0usize;let mut valid=true;let mut failure:Option<String>=None;
    for pages in head.pages.chunks(8) {
        let keys:Vec<_>=pages.iter().map(|page|Key::new(frontier_namespace(),page)).collect();
        // Frontier pages have no legacy producer. Preserve packed integrity
        // errors instead of turning a malformed locator into an absent page.
        let rows=match packed.read_many(pages,2*1024*1024,8*1024*1024,None){Ok(rows)=>rows,Err(error)=>{rejected(&format!("packed page read: {error}"));return None;}};
        for (key,bytes) in keys.iter().zip(rows) {
            let part_key=page_parts.get(page_ordinal).copied();page_ordinal+=1;
            let Some(bytes)=bytes else{valid=false;failure.get_or_insert_with(||"page unavailable".into());continue;};total=total.saturating_add(bytes.len());
            if total>FRONTIER_BYTES {valid=false;failure.get_or_insert_with(||"aggregate byte bound".into());continue;}
            if format!("{:x}",Sha256::digest(&bytes))!=key.name {valid=false;failure.get_or_insert_with(||"page content identity".into());continue;}
            if let (Some(directory),Some(part_key))=(&mut directory,part_key){let Some(part)=directory.parts.get_mut(&part_key)else{return None;};Arc::make_mut(part).encoded_bytes+=bytes.len();}
            let mut rows=match source_budget::Array::new(&bytes,256){Ok(rows)=>rows,Err(error)=>{rejected(&format!("page framing: {error}"));return None;}};
            let mut row_ordinal=0usize;
            while let Some(raw)=match rows.next(){Ok(row)=>row,Err(error)=>{rejected(&format!("page row framing: {error}"));return None;}}{
                let selected_ordinal=row_ordinal;row_ordinal+=1;let page_name=key.name.clone();
                let bytes=match source_budget::bytes(raw,1024*1024){Ok(bytes)=>bytes,Err(error)=>{rejected(&format!("row bytes: {error}"));return None;}};
                if !source_budget::preflight(&bytes,LIMIT).unwrap_or(false){rejected("frontier row allocation/framing bound");return None;}
                let row=match rmp_serde::from_slice::<FrontierRowHeader>(&bytes){Ok(row)=>row,Err(error)=>{valid=false;failure.get_or_insert_with(||format!("row schema: {error}"));continue;}};
                if let (Some(directory),Some(part_key))=(&mut directory,part_key){
                    let (role,name)=match &row{FrontierRowHeader::OwnerRoutes{path,..}=>(0,Some(path.as_str())),FrontierRowHeader::Source{identity,..}=>{source_parts.entry(part_key).or_default().push(identity.clone());(3,None)}};
                    if role!=part_key.0||name.is_some_and(|name|FrontierDirectory::bucket(name)!=part_key.1){rejected("partition row domain");return None;}
                    if let Some(name)=name{directory.update(role,name,true);}

                }
                match row {
                    FrontierRowHeader::OwnerRoutes{path,key,roster,count,routes:_}=>{
                        if count==0||count>65536||key.len()!=64||!key.bytes().all(|byte|byte.is_ascii_hexdigit())||recipes.insert(path.clone(),key.clone()).is_some(){valid=false;continue;}
                        route_rows.push((path,key,roster,count,page_name,selected_ordinal));
                    },
                    FrontierRowHeader::Source {identity,owner_slots,globals}=> {
                        if identity.len()!=64||!identity.bytes().all(|byte|byte.is_ascii_hexdigit())||owner_slots.len()>65536||owner_slots.values().map(Vec::len).sum::<usize>()>65536||globals.len()>65536 {valid=false;failure.get_or_insert_with(||format!("source schema: identity_len={} owners={} slots={} globals={}",identity.len(),owner_slots.len(),owner_slots.values().map(Vec::len).sum::<usize>(),globals.len()));continue;}
                        let mut shard=SourceShard {identity,owners:Vec::new(),owner_slots,
                            globals:Vec::new(),global_slots:Some(globals.into_iter().map(|name|SourceGlobalSlot{name,identity:String::new()}).collect()),global_fields:None,retained_bytes:0,frontier_only:true,plan_rows:None,source_pin:frontier_pin.clone(),source_store:Some(store.clone()),source_receipt:None,source_stage:None,source_publication:None,source_read_lease:None};
                        shard.retained_bytes=shard_charge(&shard);shards.push(Arc::new(shard));
                    }
                }
            }
            if let Err(error)=rows.finish(){rejected(&format!("page extent: {error}"));return None;}
        }
        if !valid {rejected(failure.as_deref().unwrap_or("row identity or duplicate key"));return None;}
        if recipes.len()>128000||shards.len()>8192 {rejected("directory count bound");return None;}
    }
    if !valid{return None;}
    if let Some(directory)=&directory{
        let mut next=0u16;
        for((role,bucket),part)in &directory.parts{if *role==3{
            let ids=source_parts.get(&(*role,*bucket))?;
            if *bucket!=next||ids.is_empty()||ids.len()>256||crate::content_hash::compact(b"semantic-frontier-source-part-v1",ids)!=part.source{rejected("source partition identity");return None;}next+=1;
        }}
    }
    let positions=Arc::new(source_positions(&shards));let mut stored_routes=im::HashMap::new();let mut route_reader=None;
    {
        let roster=source_roster_identity(&shards);
        if head.source_roster!=Some(roster)||route_rows.len()!=recipes.len(){rejected("source route complete roster mismatch");return None;}
        let expected=shards.iter().flat_map(|shard|shard.owner_slots.keys().map(String::as_str)).collect::<BTreeSet<_>>();
        if expected.len()!=recipes.len()||expected.iter().any(|path|!recipes.contains_key(*path)){rejected("source route negative coverage mismatch");return None;}
        let Some(pin)=frontier_pin.clone()else{rejected("source routes require owned head");return None;};
        let reader=Arc::new(SourceRouteReader{store:store.clone(),packed:packed.clone(),pin,shards:Arc::from(shards.clone()),positions:Arc::clone(&positions),roster});
        for(path,key,roster,count,page,row)in route_rows{stored_routes.insert(path.clone(),StoredOwnerRoutes{path,key,roster,count,page,row});}
        route_reader=Some(reader);
        if let Some(directory)=&mut directory{directory.routes_complete=true;}
    }
    let (globals,authored)={
        let names=head.global_capsules.as_ref()?;
        if frontier_pin.is_none(){rejected("global capsules require unmixed owned head");return None;}
        for(name,prefix)in names.iter().zip(["global-selected:","global-authored:"]){
            let Some(digest)=name.strip_prefix(prefix)else{rejected("global capsule role");return None;};
            if digest.len()!=64||!digest.bytes().all(|byte|byte.is_ascii_hexdigit()){rejected("global capsule key");return None;}
        }
        if directory.as_ref().is_some_and(|directory|directory.parts.keys().any(|(role,_)|matches!(*role,1|2))){rejected("modern global capsule mixed with legacy field rows");return None;}
        let mut maps=Vec::with_capacity(2);
        for name in names{
            let _raw_lease=reserve_source(8*1024*1024)?;
            let bytes=match packed.read_many(std::slice::from_ref(name),8*1024*1024,8*1024*1024,None){Ok(mut rows)=>rows.pop().flatten(),Err(error)=>{rejected(&format!("global capsule read: {error}"));return None;}};
            let Some(bytes)=bytes else{rejected("required global capsule unavailable");return None;};
            total=total.saturating_add(bytes.len());if total>FRONTIER_BYTES{rejected("global capsule aggregate byte bound");return None;}
            let suffix=name.split_once(':')?.1;
            if format!("{:x}",Sha256::digest(&bytes))!=suffix{rejected("global capsule identity");return None;}
            let allocation=match source_budget::allocation_bound(&bytes){Ok(Some(bound))=>bound,_=>{rejected("global capsule allocation/framing bound");return None;}};
            let Some(_decode_lease)=reserve_source(allocation)else{rejected("global capsule working admission");return None;};
            let mut map:GlobalFields=match rmp_serde::from_slice(&bytes){Ok(map)=>map,Err(error)=>{rejected(&format!("global capsule schema: {error}"));return None;}};
            if map.len()>65536{rejected("global capsule count bound");return None;}
            if let Err(error)=map.bind(&store){rejected(&format!("global capsule binding: {error}"));return None;}
            maps.push(map);
        }
        let authored=maps.pop()?;let globals=maps.pop()?;(globals,authored)
    };
    let owners=builtins.owners.iter().filter(|(path,_)|!recipes.contains_key(*path)).map(|(path,owner)|(path.clone(),Arc::clone(owner))).collect();
    let model=Arc::new(SemanticDeclarations {generation:next_model_generation(),frontier_pin,frontier_directory:directory.map(Arc::new),owners,globals,recipes,
        builtin_identity:identity,builtins,source_index:Some(Arc::new(SourceDeclarationIndex {context:Some(Arc::clone(&context)),shards,owners:im::HashMap::new(),authored_globals:authored,global_routes:None,occurrence_routes:true,stored_routes,positions,route_reader})),
        source_error:Mutex::new(None),previous_generation:None,changes:DeclarationChanges::default()});
    if std::env::var_os("DM_BUILD_TRACE").is_some(){eprintln!("DM_BUILD_TRACE semantic owner frontier restored: owners={} metadata_bytes={total} resident_bytes={} seconds={:.3}",model.recipes.len(),model.resident_bytes(),started.elapsed().as_secs_f64());}
    Some(model)
}

pub(super) fn build(items:&[Item],modified:&[Item],builtin:&Dmb,builtin_image:&[u8],previous:Option<&Arc<SemanticDeclarations>>,workers:usize,context:Option<Arc<SemanticArtifactContext>>)->Result<Arc<SemanticDeclarations>,String> {
    let shard=derive_shard(items,shard_identity(items),workers,previous,context.as_ref())?;
    if let Some(context)=context.as_ref(){context.finish_source_publication()?;}
    compose_shards(&[shard],modified,builtin,builtin_image,previous,workers,context)
}
pub(super) fn build_fragments(fragments:&[dm_analysis::FrontendFragment],modified:&[Item],builtin:&Dmb,builtin_image:&[u8],previous:Option<&Arc<SemanticDeclarations>>,workers:usize,context:Option<Arc<SemanticArtifactContext>>)->Result<Arc<SemanticDeclarations>,String> {
    let asts:Vec<_>=fragments.iter().map(|fragment|&fragment.ast).collect();
    let shards=shards_for(&asts,workers,previous,context.as_ref())?;
    compose_shards(&shards,modified,builtin,builtin_image,previous,workers,context)
}
pub(super) fn build_local_fragments(fragments:&[(usize,Arc<dm_syntax::AstFile>)],modified:&[Item],builtin:&Dmb,builtin_image:&[u8],previous:Option<&Arc<SemanticDeclarations>>,workers:usize,context:Option<Arc<SemanticArtifactContext>>)->Result<Arc<SemanticDeclarations>,String> {
    let asts:Vec<_>=fragments.iter().map(|(_,ast)|ast).collect();
    let shards=shards_for(&asts,workers,previous,context.as_ref())?;
    compose_shards(&shards,modified,builtin,builtin_image,previous,workers,context)
}
pub(super) struct SourceDeclarationIndex {
    context:Option<Arc<SemanticArtifactContext>>,
    shards:Vec<Arc<SourceShard>>,
    owners:im::HashMap<String,Arc<Vec<OwnerPlanRoute>>>,
    authored_globals:GlobalFields,
    // Complete ordered authored global contributions; source slots, never cached answers.
    global_routes:Option<im::HashMap<String,Arc<Vec<SourceRouteSlot>>>>,
    // Capability minted only while composing complete current source occurrences.
    // Cold/legacy indexes must reconstruct exact routes before delta selection.
    occurrence_routes:bool,
    // Disjoint with resident owners: these are producer-owned route components,
    // not remembered answers. Changed/removed owners retract their stored rows.
    stored_routes:im::HashMap<String,StoredOwnerRoutes>,
    positions:Arc<BTreeMap<(String,usize),usize>>,
    route_reader:Option<Arc<SourceRouteReader>>,
}
impl SourceDeclarationIndex {
    fn routes(&self,path:&str)->Result<Option<Arc<Vec<OwnerPlanRoute>>>,String>{
        if let Some(rows)=self.owners.get(path){return Ok(Some(Arc::clone(rows)));}
        let Some(stored)=self.stored_routes.get(path)else{return Ok(None);};
        if let Some(rows)=stored.resolve(self)?{return Ok(Some(rows));}
        // Optional transport pressure cannot become semantic absence. The
        // current complete source roster supplies the exact ordinary traversal.
        let mut rows=Vec::new();let mut ranks=BTreeMap::<&str,usize>::new();
        for shard in &self.shards{let rank=ranks.entry(&shard.identity).or_default();
            if let Some(slots)=shard.owner_slots.get(path){for slot in slots{rows.push(OwnerPlanRoute{shard:Arc::clone(shard),slot:*slot,occurrence:Some(*rank),read_lease:None});}}*rank+=1;
        }
        if rows.is_empty(){return Err("required source route coverage absent".into());}Ok(Some(Arc::new(rows)))
    }
    pub(super) fn plans(&self,path:&str)->Result<Option<Vec<Arc<default_plans::OwnerDeclarationPlan>>>,String>{
        self.routes(path)?.map(|routes|routes.iter().map(OwnerPlanRoute::plan).collect()).transpose()
    }
    fn owner_route(&self,item:&Item)->Result<Option<OwnerPlanRoute>,String>{
        // This receipt was issued from the live immutable AST and its accepted
        // source output. Authenticate current membership/descriptor before
        // demanding a persisted route page solely to rediscover the same row.
        if let Some(route)=produced_owner_route(item){
            if let Some(ordinal)=self.positions.get(&(route.shard.identity.clone(),0)){
                if let Some(current)=self.shards.get(*ordinal){
                    if !current.frontier_only
                        &&self.context.as_ref().is_none_or(|context|context.accepts_shard(&route.shard)&&context.accepts_shard(current))
                        &&current.owner_slots.get(item.header.trim()).is_some_and(|slots|slots.contains(&route.slot))
                        &&current.descriptor(route.slot)==route.shard.descriptor(route.slot){
                        return Ok(Some(OwnerPlanRoute{shard:Arc::clone(current),slot:route.slot,occurrence:None,read_lease:None}));
                    }
                    // A restored compact roster has no plan descriptors, but
                    // its accepted source identity/slot inventory can match the
                    // issued live source receipt. Require unique occurrence and
                    // that receipt's actual head lease; a semantic key alone is
                    // never an ownership capability.
                    if current.frontier_only&&!route.shard.frontier_only
                        &&!self.positions.contains_key(&(route.shard.identity.clone(),1))
                        &&current.owner_slots.get(item.header.trim()).is_some_and(|slots|slots.contains(&route.slot)){
                        if let Some(context)=self.context.as_ref(){
                            if route.shard.source_store.as_ref().is_some_and(|store|context.store.same_store(store))
                                &&current.source_store.as_ref().is_some_and(|store|context.store.same_store(store)){
                                if let Some(packed)=context.packed.get(&shard_namespace()){
                                    let head=packed.locator_key(&route.shard.identity);
                                    let owned=route.shard.source_pin.as_ref().is_some_and(|pin|pin.database_path()==context.store.database_path()&&pin.root()==&head)
                                        ||route.shard.source_stage.as_ref().is_some_and(|stage|stage.same_store(&context.store)&&stage.owns(&head))
                                        ||route.shard.source_publication.as_ref().is_some_and(|publication|publication.store.same_store(&context.store)&&publication.owns(&head));
                                    if owned{return Ok(Some(route));}
                                }
                            }
                        }
                    }
                }
            }
        }
        let Some(selected)=self.routes(item.header.trim())?else{return Ok(None);};
        let key=default_plans::owner_key(item);
        Ok(selected.iter().find(|route|route.shard.descriptor(route.slot).is_some_and(|row|row.1==key)).cloned())
    }
    pub(super) fn owner_plan(&self,item:&Item)->Result<Option<Arc<default_plans::OwnerDeclarationPlan>>,String>{self.owner_route(item)?.map(|route|route.plan()).transpose()}
    pub(super) fn owner_plans(&self,items:&[&Item])->Result<Vec<Option<Arc<default_plans::OwnerDeclarationPlan>>>,String>{
        if items.len()>1024{return Err("source owner input window exceeds bound".into());}
        let _scratch=reserve_source(items.len()*512+4096).ok_or("source owner routing window exceeds admission")?;
        let routes=items.iter().map(|item|self.owner_route(item)).collect::<Result<Vec<_>,_>>()?;
        let mut output=vec![None;items.len()];
        if let Some(context)=self.context.as_ref().filter(|context|routes.iter().flatten().all(|route|
            !route.shard.frontier_only&&route.shard.plan_rows.is_some()
                &&route.shard.source_store.as_ref().is_some_and(|store|context.store.same_store(store)))){
            // Keep `routes` alive through decode so every escaped source pin or
            // Applied stage retains its actual leaf closure across shared reads.
            let mut selected=Vec::new();let mut positions=Vec::new();
            for(at,route)in routes.iter().enumerate(){if let Some(route)=route{
                let row=route.shard.plan_rows.as_ref().and_then(|rows|rows.get(route.slot)).ok_or("source owner ordinal invalid")?;
                selected.push(row);positions.push(at);
            }}
            let plans=SourceShard::read_plan_rows(&context.store,&selected)?;
            for(at,plan)in positions.into_iter().zip(plans){output[at]=Some(plan);}
            return Ok(output);
        }
        // Non-addressed or frontier-only sources preserve their existing owned
        // demand adapter. First-occurrence grouping preserves error order.
        let mut positions=BTreeMap::<usize,usize>::new();
        let mut groups=Vec::<(Arc<SourceShard>,Vec<(usize,usize)>)>::new();
        for(at,route)in routes.into_iter().enumerate(){if let Some(route)=route{
            let pointer=Arc::as_ptr(&route.shard)as usize;
            let index=*positions.entry(pointer).or_insert_with(||{let index=groups.len();groups.push((Arc::clone(&route.shard),Vec::new()));index});
            groups[index].1.push((at,route.slot));
        }}
        for(shard,rows)in groups{let slots=rows.iter().map(|(_,slot)|*slot).collect::<Vec<_>>();let plans=shard.plans_many(&slots)?;for((at,_),plan)in rows.into_iter().zip(plans){output[at]=Some(plan);}}
        Ok(output)
    }
    pub(super) fn resident_bytes(&self)->usize {
        let mut seen=HashSet::new();let mut stages=HashSet::new();
        let context_bytes=self.context.as_ref().map_or(0,|context|context.resident_bytes().div_ceil(Arc::strong_count(context).max(1)));
        let publication_bytes=self.shards.iter().filter_map(|shard|shard.source_publication.as_ref()).filter(|lease|stages.insert(Arc::as_ptr(lease) as usize)).map(|lease|lease.bytes()).sum::<usize>();
        let stage_bytes=publication_bytes+self.shards.iter().filter_map(|shard|shard.source_stage.as_ref()).filter(|stage|stages.insert(Arc::as_ptr(stage) as usize)).map(|stage|stage.retained_bytes()).sum::<usize>();
        let position_bytes=|rows:&BTreeMap<(String,usize),usize>|rows.len()*128+rows.keys().map(|(key,_)|key.capacity()).sum::<usize>();
        let reader_bytes=self.route_reader.as_ref().map_or(0,|reader|{
            reader.pin.retained_bytes()+256+reader.shards.len()*std::mem::size_of::<Arc<SourceShard>>()
            +if Arc::ptr_eq(&reader.positions,&self.positions){0}else{position_bytes(&reader.positions)}
            +reader.shards.iter().filter(|shard|seen.insert(Arc::as_ptr(shard)as usize)).map(|shard|shard.retained_bytes).sum::<usize>()
        });
        let stored_bytes=self.stored_routes.iter().map(|(name,row)|name.capacity()+row.page.capacity()+row.path.capacity()+row.key.capacity()+std::mem::size_of::<StoredOwnerRoutes>()+128).sum::<usize>();
        context_bytes+self.global_routes.as_ref().map_or(0,|routes|routes.iter().map(|(name,rows)|name.capacity()+96+rows.capacity()*std::mem::size_of::<SourceRouteSlot>()+rows.iter().map(|row|row.source.capacity()).sum::<usize>()).sum::<usize>())+reader_bytes+stored_bytes+position_bytes(&self.positions)+stage_bytes+self.owners.len()*128+self.authored_globals.retained_bytes()+self.shards.capacity()*std::mem::size_of::<Arc<SourceShard>>()
            +self.shards.iter().map(|shard| {
                if !seen.insert(Arc::as_ptr(shard) as usize) {return 0;}
                // Shared immutable plans are charged by ownership. The index
                // payload and its distinct source-order contribution arrays
                // remain charged even when the source AST has been discarded.
                shard.retained_bytes
            }).sum::<usize>()
            +self.owners.values().map(|plans|plans.capacity()*std::mem::size_of::<OwnerPlanRoute>()+64).sum::<usize>()
    }
}
fn compose_shards(shards:&[Arc<SourceShard>],modified:&[Item],builtin:&Dmb,builtin_image:&[u8],previous:Option<&Arc<SemanticDeclarations>>,workers:usize,context:Option<Arc<SemanticArtifactContext>>)->Result<Arc<SemanticDeclarations>,String> {
    let started=std::time::Instant::now();let identity=format!("{:x}",Sha256::digest(builtin_image));
    let previous=previous.filter(|model|model.builtin_identity==identity&&model.check_source_error().is_ok()
        &&match (&context,model.source_index.as_ref().and_then(|index|index.context.as_ref())) {
            (Some(current),Some(old))=>current.store.same_store(&old.store),
            (None,None)=>true,_=>false,
        });
    let builtins=previous.map(|model|Arc::clone(&model.builtins)).unwrap_or_else(||builtin_model(builtin,&identity));
    let mut owners=previous.map(|model|model.owners.clone()).unwrap_or_else(||builtins.owners.clone());
    let mut globals=previous.map(|model|model.globals.clone()).unwrap_or_else(||GlobalFields::from_resident(builtins.globals.clone()));
    let mut recipes=previous.map(|model|model.recipes.clone()).unwrap_or_default();
    let modified_shard=derive_shard(modified,shard_identity(modified),workers,previous,context.as_ref())?;
    if let Some(context)=context.as_ref(){context.finish_source_publication()?;}
    let current:Vec<_>=shards.iter().cloned().chain(std::iter::once(modified_shard)).collect();
    let old_index=previous.and_then(|model|model.source_index.as_ref());
    // Occurrence keys preserve repeated includes and source-order overrides.
    fn occurrences(shards:&[Arc<SourceShard>])->Vec<(String,usize)> {
        let mut counts=BTreeMap::<&str,usize>::new();
        shards.iter().map(|shard| {let count=counts.entry(&shard.identity).or_default();let key=(shard.identity.clone(),*count);*count+=1;key}).collect()
    }
    // Charge the compact temporary occurrence copies, key-set tree nodes and
    // common-order vectors before allocating them. Source model payloads remain
    // separately reported by SourceDeclarationIndex::resident_bytes.
    let order_bytes=current.iter().chain(old_index.into_iter().flat_map(|index|index.shards.iter()))
        .map(|shard|shard.identity.len().saturating_mul(2).saturating_add(512)).fold(0usize,usize::saturating_add);
    let _order_lease=reserve_source(order_bytes).ok_or("source occurrence ordering exceeds working admission")?;
    let new_order=occurrences(&current);
    let old_order=old_index.map(|index|occurrences(&index.shards)).unwrap_or_default();
    if old_order==new_order&&old_index.is_some_and(|index|index.shards.iter().all(|shard|!shard.frontier_only)) {if let Some(previous)=previous {return Ok(Arc::clone(previous));}}
    let old_keys:BTreeSet<_>=old_order.iter().cloned().collect();let new_keys:BTreeSet<_>=new_order.iter().cloned().collect();
    let common_old:Vec<_>=old_order.iter().filter(|key|new_keys.contains(*key)).collect();
    let common_new:Vec<_>=new_order.iter().filter(|key|old_keys.contains(*key)).collect();
    let reordered=common_old!=common_new;
    let mut affected=BTreeSet::new();let mut affected_globals=BTreeSet::new();
    let old_shards=old_index.map(|index|index.shards.as_slice()).unwrap_or(&[]);
    for (shard,key) in old_shards.iter().zip(&old_order).chain(current.iter().zip(&new_order)) {
        if reordered||!old_keys.contains(key)||!new_keys.contains(key) {
            affected.extend(shard.owner_slots.keys().cloned());affected_globals.extend(shard.global_names().map(str::to_owned));
        }
    }
    let mut groups=old_index.map(|index|index.owners.clone()).unwrap_or_default();
    let mut stored_routes=old_index.map(|index|index.stored_routes.clone()).unwrap_or_default();
    let mut authored=old_index.map(|index|index.authored_globals.clone()).unwrap_or_default();
    let mut requested=BTreeMap::<String,Vec<OwnerPlanRoute>>::new();
    let mut selected_globals=BTreeMap::new();
    // Reuse the accepted producer's routes only when occurrence provenance is
    // complete. Source identities plus duplicate ranks distinguish repeated
    // includes; relative surviving order must remain unchanged.
    let warm_delta=!reordered&&old_index.is_some_and(|index|index.occurrence_routes);
    let route_scratch=if warm_delta{
        let surviving=affected.iter().filter_map(|path|groups.get(path)).map(|rows|rows.len()).sum::<usize>();
        let added=current.iter().zip(&new_order).filter(|(_,key)|!old_keys.contains(*key)).map(|(shard,_)|shard.len()).sum::<usize>();
        let key_bytes=affected.iter().map(|path|path.len().saturating_mul(3).saturating_add(192)).fold(0usize,usize::saturating_add);
        reserve_source(current.len().saturating_mul(192).saturating_add(key_bytes).saturating_add(surviving.saturating_add(added).saturating_mul(3*std::mem::size_of::<OwnerPlanRoute>()+64)))
    }else{None};
    if warm_delta&&route_scratch.is_some() {
        let added_sources=current.iter().zip(&new_order).enumerate().filter(|(_,(_,key))|!old_keys.contains(*key)).collect::<Vec<_>>();
        let current_positions:BTreeMap<_,_>=new_order.iter().enumerate().map(|(ordinal,key)|((key.0.as_str(),key.1),ordinal)).collect();
        for path in &affected {
            let mut selected=Vec::<(usize,OwnerPlanRoute)>::new();
            if let Some(routes)=old_index.ok_or("source route prior index absent")?.routes(path)?{for route in routes.iter(){
                let rank=route.occurrence.ok_or("accepted source route occurrence absent")?;
                if let Some(&ordinal)=current_positions.get(&(route.shard.identity.as_str(),rank)){
                    // The current source roster is the same exact content result;
                    // keep its live handle rather than retaining a detached old row.
                    selected.push((ordinal,OwnerPlanRoute{shard:Arc::clone(&current[ordinal]),slot:route.slot,occurrence:Some(rank),read_lease:route.read_lease.clone()}));
                }
            }}
            for &(ordinal,(shard,key)) in &added_sources{
                if let Some(slots)=shard.owner_slots.get(path){for slot in slots{
                    let(actual,_,_)=shard.descriptor(*slot).ok_or("new source roster slot absent")?;
                    if actual!=path{return Err("new source roster owner mismatch".into());}
                    selected.push((ordinal,OwnerPlanRoute{shard:Arc::clone(shard),slot:*slot,occurrence:Some(key.1),read_lease:None}));
                }}
            }
            selected.sort_by_key(|(ordinal,route)|(*ordinal,route.slot));
            if !selected.is_empty(){requested.insert(path.clone(),selected.into_iter().map(|(_,route)|route).collect());}
        }
    } else {
        // Unknown provenance, cold admission or reordered sources retain the
        // existing exact full/indexed traversal, and mint current route ranks.
        let indexed_work=affected.len().saturating_mul(current.len());
        let linear_work=current.iter().map(|shard|shard.len()).sum::<usize>();
        if indexed_work<linear_work {
            for path in &affected {for (ordinal,shard) in current.iter().enumerate() {if let Some(slots)=shard.owner_slots.get(path){
                for slot in slots {if let Some((actual,_,_))=shard.descriptor(*slot).filter(|row|row.0==path){requested.entry(actual.to_owned()).or_default().push(OwnerPlanRoute{shard:Arc::clone(shard),slot:*slot,occurrence:Some(new_order[ordinal].1),read_lease:None});}}
            }}}
        } else {
            for (ordinal,shard) in current.iter().enumerate() {for slot in 0..shard.len(){let(path,_,_)=shard.descriptor(slot).ok_or("source roster slot absent")?;if affected.contains(path){requested.entry(path.to_owned()).or_default().push(OwnerPlanRoute{shard:Arc::clone(shard),slot,occurrence:Some(new_order[ordinal].1),read_lease:None});}}}
        }
    }
    // Global contribution ordering deliberately excludes the synthetic modified
    // shard, matching ordinary authored-global composition. Retraction selects
    // the previous surviving contribution, including repeated source occurrences.
    let mut global_routes=old_index.and_then(|index|index.global_routes.clone());
    let full_globals=reordered||global_routes.is_none();
    let old_route_bytes=global_routes.as_ref().map_or(0,|routes|affected_globals.iter().filter_map(|name|routes.get(name)).flat_map(|rows|rows.iter()).map(|row|row.source.capacity()+3*std::mem::size_of::<SourceRouteSlot>()+128).fold(0usize,usize::saturating_add));
    let added_route_bytes=shards.iter().zip(&new_order).filter(|(_,key)|full_globals||!old_keys.contains(*key)).flat_map(|(shard,_)|shard.global_names().map(move |name|name.len().saturating_mul(2).saturating_add(shard.identity.len()).saturating_add(3*std::mem::size_of::<SourceRouteSlot>()+256))).fold(0usize,usize::saturating_add);
    let global_scratch_bytes=shards.len().saturating_mul(192).saturating_add(old_route_bytes).saturating_add(added_route_bytes);
    let _global_scratch=reserve_source(global_scratch_bytes);
    if _global_scratch.is_some() {
        let current_global_positions:BTreeMap<_,_>=new_order.iter().take(shards.len()).enumerate().map(|(ordinal,key)|((key.0.as_str(),key.1),ordinal)).collect();
        if reordered||global_routes.is_none() {
            let mut complete=im::HashMap::<String,Arc<Vec<SourceRouteSlot>>>::new();
            for (ordinal,shard) in shards.iter().enumerate(){for (slot,name) in shard.global_names().enumerate(){
                let rows=complete.entry(name.to_owned()).or_insert_with(||Arc::new(Vec::new()));
                Arc::make_mut(rows).push(SourceRouteSlot{source:shard.identity.clone(),occurrence:new_order[ordinal].1,slot});
            }}
            global_routes=Some(complete);
        } else if let Some(routes)=global_routes.as_mut() {
            let mut added_routes=BTreeMap::<&str,Vec<SourceRouteSlot>>::new();
            for(shard,key)in shards.iter().zip(&new_order).filter(|(_,key)|!old_keys.contains(*key)) {
                for(slot,name)in shard.global_names().enumerate(){added_routes.entry(name).or_default().push(SourceRouteSlot{source:shard.identity.clone(),occurrence:key.1,slot});}
            }
            for name in &affected_globals {
                let mut rows=routes.get(name).map(|rows|rows.iter().filter(|row|current_global_positions.contains_key(&(row.source.as_str(),row.occurrence))).cloned().collect::<Vec<_>>()).unwrap_or_default();
                if let Some(added)=added_routes.remove(name.as_str()){rows.extend(added);}
                rows.sort_by_key(|row|(current_global_positions[&(row.source.as_str(),row.occurrence)],row.slot));
                if rows.is_empty(){routes.remove(name);}else{routes.insert(name.clone(),Arc::new(rows));}
            }
        }
        if let Some(routes)=global_routes.as_ref(){for name in &affected_globals {if let Some(row)=routes.get(name).and_then(|rows|rows.last()){
            let ordinal=*current_global_positions.get(&(row.source.as_str(),row.occurrence)).ok_or("global source occurrence absent")?;
            let actual=shards[ordinal].global_name(row.slot).ok_or("global source slot absent")?;
            if actual!=name{return Err("global source contribution name mismatch".into());}
            selected_globals.insert(name.clone(),shards[ordinal].global(row.slot)?);
        }}}
    } else {
        global_routes=None;
        // Admission pressure retains the exact existing full contribution path.
        if !affected_globals.is_empty(){for shard in shards {for(slot,name)in shard.global_names().enumerate(){if affected_globals.contains(name){selected_globals.insert(name.to_owned(),shard.global(slot)?);}}}}
    }
    let mut next=BTreeMap::new();
    for path in &affected {
        stored_routes.remove(path);
        let Some(plans)=requested.remove(path) else {groups.remove(path);continue;};
        let mut hash=Sha256::new();hash.update(b"symbolic-owner-input-v3\0");hash.update(identity.as_bytes());hash.update((path.len() as u64).to_le_bytes());hash.update(path.as_bytes());
        for route in &plans {hash.update(route.shard.descriptor(route.slot).ok_or("source route absent")?.2.as_bytes());}
        next.insert(path.clone(),format!("{:x}",hash.finalize()));groups.insert(path.clone(),Arc::new(plans));
    }
    for name in &affected_globals {
        if let Some(field)=selected_globals.remove(name) {authored.insert(name.clone(),field)?;} else {authored.remove(name)?;}
    }
    // A restored frontier carries source occurrence/slot metadata, not decoded
    // owner programs. Current parsed shards supply the authoritative plan index.
    if old_index.is_some_and(|index|!index.occurrence_routes) {
        let mut complete=BTreeMap::<String,Vec<OwnerPlanRoute>>::new();
        for (ordinal,shard) in current.iter().enumerate(){for slot in 0..shard.len(){let(path,_,_)=shard.descriptor(slot).ok_or("source roster slot absent")?;complete.entry(path.to_owned()).or_default().push(OwnerPlanRoute{shard:Arc::clone(shard),slot,occurrence:Some(new_order[ordinal].1),read_lease:None});}}
        groups=complete.into_iter().map(|(path,plans)|(path,Arc::new(plans))).collect();stored_routes.clear();
    }
    let source_index=Arc::new(SourceDeclarationIndex {context:context.clone(),positions:Arc::new(source_positions(&current)),shards:current,owners:groups.clone(),authored_globals:authored.clone(),global_routes,occurrence_routes:true,stored_routes,route_reader:old_index.and_then(|index|index.route_reader.clone())});
    drop(route_scratch); // Transient routing work ended; the model owns resulting vectors.
    drop(common_old);drop(common_new);drop(old_keys);drop(new_keys);drop(old_order);drop(new_order);drop(_order_lease);
    let changed:Vec<_>=next.iter().filter(|(path,identity)|recipes.get(*path)!=Some(*identity)).map(|(_,identity)|identity.clone()).collect();hydrate(&changed);
    let removed:Vec<_>=affected.iter().filter(|path|!groups.contains_key(*path)&&recipes.contains_key(*path)).cloned().collect();
    let changed_paths:BTreeSet<_>=next.iter().filter(|(path,identity)|recipes.get(*path)!=Some(*identity)).map(|(path,_)|path.clone()).chain(removed.iter().cloned()).collect();
    let _owners_changed=!changed.is_empty()||!removed.is_empty();
    for path in removed {recipes.remove(&path);if let Some(base)=builtins.owners.get(&path) {owners.insert(path,Arc::clone(base));} else {owners.remove(&path);}}
    let mut reused=0;let mut rebuilt=0;let mut demand_batches=0usize;let mut batched_routes=0usize;let mut scalar_owners=0usize;
    let mut next=next.into_iter().peekable();
    while next.peek().is_some(){
        // Bounded compact owner window; no AST or speculative neighboring plans
        // are retained. A large single owner keeps the existing scalar fallback.
        let Some(_window)=reserve_source(64*1024)else{
            let(path,recipe)=next.next().expect("changed owner peeked");
            if recipes.get(&path)==Some(&recipe){reused+=1;continue;}
            let owner=if let Some(owner)=load_owner(&recipe){owner}else{
                scalar_owners+=1;
                let plans=groups[&path].iter().map(OwnerPlanRoute::plan).collect::<Result<Vec<_>,_>>()?;
                owner_fragment(&recipe,builtins.owners.get(&path),&path,&plans)
            };
            owners.insert(path.clone(),owner);recipes.insert(path,recipe);rebuilt+=1;continue;
        };
        let mut pending=Vec::with_capacity(32);let mut route_count=0usize;
        while let Some((path,recipe))=next.peek(){
            if recipes.get(path)==Some(recipe){reused+=1;next.next();continue;}
            let count=groups[path].len();
            if !pending.is_empty()&&(pending.len()>=32||route_count.saturating_add(count)>64){break;}
            let(path,recipe)=next.next().expect("changed owner peeked");
            // The complete current source routes minted this recipe. A restored
            // exact owner needs no plan demand at all.
            let cached=load_owner(&recipe);
            if cached.is_none(){route_count=route_count.saturating_add(count);}
            pending.push((path,recipe,cached));
            if route_count>64{break;}
        }
        let mut routes=Vec::with_capacity(route_count.min(64));
        if route_count<=64{for(path,_,cached)in &pending{if cached.is_none(){routes.extend(groups[path].iter());}}}
        let batch=if route_count<=64{demanded_route_plans(&routes)?}else{None};
        let batched=batch.is_some();if batched&&route_count>0{demand_batches+=1;batched_routes+=route_count;}let mut demanded=batch.unwrap_or_default().into_iter();
        for(path,recipe,cached)in pending{
            let owner=if let Some(owner)=cached{owner}else{
                let plans=if batched{
                    demanded.by_ref().take(groups[&path].len()).collect::<Vec<_>>()
                }else{scalar_owners+=1;groups[&path].iter().map(OwnerPlanRoute::plan).collect::<Result<Vec<_>,_>>()?};
                if plans.len()!=groups[&path].len(){return Err("changed owner demanded plan extent mismatch".into());}
                owner_fragment(&recipe,builtins.owners.get(&path),&path,&plans)
            };
            owners.insert(path.clone(),owner);recipes.insert(path,recipe);rebuilt+=1;
        }
    }
    let mut changed_globals=BTreeSet::new();
    for name in &affected_globals {
        let selected=authored.get(name)?.or_else(||builtins.globals.get(name).cloned());
        if globals.identity(name)!=field_identity(selected.as_ref()) {
            changed_globals.insert(name.clone());
            if let Some(field)=selected {globals.insert(name.clone(),field)?;} else {globals.remove(name)?;}
        }
    }
    let mut model=SemanticDeclarations {generation:next_model_generation(),frontier_pin:previous.and_then(|model|model.frontier_pin.clone()),frontier_directory:previous.and_then(|model|model.frontier_directory.clone()),owners,globals,recipes,builtin_identity:identity,builtins,source_index:Some(source_index),source_error:Mutex::new(None),previous_generation:previous.map(|model|model.generation),changes:DeclarationChanges {owners:changed_paths.clone(),globals:changed_globals}};
    if let Some((pin,directory,selected_globals,authored_globals))=persist_frontier(&model,&affected_globals,&affected){
        // Applied complete head owns both carried and new route pages. Switch
        // the common reader once, not every owner entry, before releasing the
        // prior context's pin/compact source backing.
        let index=Arc::get_mut(model.source_index.as_mut().ok_or("source index absent after publication")?).ok_or("published source index unexpectedly shared")?;
        let context=index.context.as_ref().ok_or("source route context absent")?;let store=context.store.clone();let packed=context.packed.get(&frontier_namespace()).cloned().ok_or("source route packed reader absent")?;
        index.authored_globals=authored_globals;
        model.globals=selected_globals;
        index.route_reader=Some(Arc::new(SourceRouteReader{store,packed,pin:pin.clone(),shards:Arc::from(index.shards.clone()),positions:Arc::clone(&index.positions),roster:source_roster_identity(&index.shards)}));
        model.frontier_pin=Some(pin);model.frontier_directory=Some(directory);
    }else{model.frontier_directory=None;}
    let model=Arc::new(model);
    if std::env::var_os("DM_BUILD_TRACE").is_some() {eprintln!("DM_BUILD_TRACE symbolic owner DAG: {reused} unchanged, {rebuilt} changed/imported cached shard recipes in {:.3}s demanded_batches={demand_batches} batched_routes={batched_routes} scalar_owners={scalar_owners}",started.elapsed().as_secs_f64());}
    Ok(model)
}
pub(super) fn resident_bytes()->usize {
    let cache=artifacts().lock().unwrap_or_else(|error|error.into_inner());
    source_plan_window().lock().unwrap_or_else(|e|e.into_inner()).account.live_bytes()+source_shards().lock().unwrap_or_else(|e|e.into_inner()).bytes+cache.pending_bytes+cache.packed.values().map(dm_store::PackedRecords::retained_index_bytes).sum::<usize>()+cache.owners.iter().map(|(key,(owner,size))|key.capacity()+96+size.div_ceil(Arc::strong_count(owner).max(1))).sum::<usize>()+cache.seeds.values().map(|(model,size)|size.div_ceil(Arc::strong_count(model).max(1))).sum::<usize>()
        +cache.missing.len()*96
}
pub(super) fn trim_to(max_bytes:usize) {
    {let mut shards=source_shards().lock().unwrap_or_else(|e|e.into_inner());
        let expired:Vec<_>=shards.entries.iter().filter(|(_,entry)|entry.source.strong_count()==0||entry.shard.strong_count()==0).map(|(&key,_)|key).collect();
        for key in expired{shards.remove(key);}
        while shards.bytes>max_bytes/4 {
            let Some(key)=shards.entries.keys().next().copied() else {break;};
            shards.remove(key);
        }
    }
    {let mut window=source_plan_window().lock().unwrap_or_else(|e|e.into_inner());window.rows.clear();window.route_pages.clear();}
    let mut cache=artifacts().lock().unwrap_or_else(|error|error.into_inner());flush_locked(&mut cache);for store in cache.packed.values(){store.clear_index_cache();}
    // Decoded lookup ownership is expendable; immutable models keep their Arc
    // fragments. Negative inventories and native seeds also count toward the
    // same requested budget, rather than escaping a trim of owner rows alone.
    cache.missing.clear();
    while cache.bytes+cache.seeds.values().map(|(_,size)|*size).sum::<usize>()>max_bytes {
        if let Some(key)=cache.seeds.keys().next().cloned() {cache.seeds.remove(&key);continue;}
        let Some(key)=cache.owners.keys().next().cloned() else {break;};
        if let Some((_,size))=cache.owners.remove(&key) {cache.bytes=cache.bytes.saturating_sub(size);}
    }
}
