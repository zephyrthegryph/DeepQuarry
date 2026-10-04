//! Persistent owner recipes and immutable declaration-map roots. Body syntax,
//! offsets and physical allocation IDs never enter these nodes.
use super::*;
use dm_store::{Store,Key,Change};
const LIMIT:usize=32*1024*1024;
#[derive(Default)]
struct Artifacts {
    root:Option<std::path::PathBuf>,scope:Option<String>,publisher:Option<Arc<Mutex<dm_store::ScopedRootPublisher>>>,store:Option<Store>,packed:BTreeMap<String,dm_store::PackedRecords>,
    owners:BTreeMap<String,(Arc<Owner>,usize)>,seeds:BTreeMap<String,(Arc<BuiltinModel>,usize)>,
    missing:BTreeSet<String>,bytes:usize,pending:Vec<(Key,Vec<u8>)>,pending_bytes:usize,
}
fn artifacts()->&'static Mutex<Artifacts> {
    static CACHE:OnceLock<Mutex<Artifacts>>=OnceLock::new();
    CACHE.get_or_init(||Mutex::new(Artifacts::default()))
}
fn namespace()->String {format!("symbolic-owner-recipes-v2-{}",env!("DM_EMISSION_FINGERPRINT"))}
fn seeds_namespace()->String {format!("symbolic-builtin-schema-v1-{}",env!("DM_EMISSION_FINGERPRINT"))}
pub(super) fn bind(root:&std::path::Path,scope:Option<&str>) {
    let mut cache=artifacts().lock().unwrap_or_else(|error|error.into_inner());
    if cache.root.as_deref()==Some(root) {
        if cache.scope.as_deref()!=scope{
            cache.publisher=cache.store.clone().zip(scope).and_then(|(store,scope)|dm_store::ScopedRootPublisher::new(store,format!("semantic-owner-current-v1-{}",env!("DM_EMISSION_FINGERPRINT")),scope).ok()).map(|publisher|Arc::new(Mutex::new(publisher)));
            cache.scope=scope.map(str::to_owned);
        }
        return;
    }
    flush_locked(&mut cache);
    let store=Store::open(root.join("resolved-declarations.redb")).ok();let mut packed=BTreeMap::new();
    if let Some(store)=&store{for namespace in [namespace(),shard_namespace(),frontier_namespace()]{if let Ok(records)=dm_store::PackedRecords::new(store.clone(),format!("{namespace}-packed-v1")){packed.insert(namespace,records);}}}
    let publisher=store.clone().zip(scope).and_then(|(store,scope)|dm_store::ScopedRootPublisher::new(store,format!("semantic-owner-current-v1-{}",env!("DM_EMISSION_FINGERPRINT")),scope).ok()).map(|publisher|Arc::new(Mutex::new(publisher)));
    *cache=Artifacts {root:Some(root.to_owned()),scope:scope.map(str::to_owned),publisher,store,packed,..Default::default()};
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
 // Native schema seeds and unusually large source shards remain bounded single
 // legacy records. Ordinary owner/shard rows use the same packed authority.
 if !cache.packed.contains_key(&key.namespace)||charge>4*1024*1024 {flush_locked(cache);if let Some(store)=&cache.store{let _=store.commit(&[],&[Change::Put(key,bytes)],None);}return;}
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
        if let Some(store)=&cache.store {
            if let Ok(read)=store.read_many_bounded(&[Key::new(seeds_namespace(),identity)],16*1024*1024,16*1024*1024,None) {
                if let Some(bytes)=read.values.first().and_then(Option::as_deref) {
                    if let Ok(model)=rmp_serde::from_slice::<BuiltinModel>(bytes) {return Arc::new(model);}
                }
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
    owner_slots:BTreeMap<String,Vec<usize>>,
    #[serde(skip)]
    retained_bytes:usize,
    #[serde(default)]
    frontier_only:bool,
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
fn shard_namespace()->String {format!("semantic-source-declarations-v4-{}",env!("DM_EMISSION_FINGERPRINT"))}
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
fn derive_shard(items:&[Item],identity:String,workers:usize)->Arc<SourceShard> {derive_prepared_shard(items,identity,workers,None)}
fn derive_prepared_shard(items:&[Item],identity:String,workers:usize,prepared:Option<Vec<Arc<default_plans::OwnerDeclarationPlan>>>)->Arc<SourceShard> {
    let mut types=Vec::new();collect_type_items(items,&mut types);
    let plans=if let Some(plans)=prepared {plans} else {default_plans::prefetch(items,workers);default_plans::owner_batch(&types,workers)};
    let owners:Vec<_>=types.into_iter().zip(plans).map(|(item,plan)|(item.header.trim().to_owned(),plan)).collect();
    let mut owner_slots=BTreeMap::<String,Vec<usize>>::new();
    for (index,(path,_)) in owners.iter().enumerate() {owner_slots.entry(path.clone()).or_default().push(index);}
    let mut globals=Vec::new();
    for item in items.iter().filter(|item|item.kind==ItemKind::Var) {
        if let Ok(plan)=default_plans::declaration(item.header.trim()) {
            let name=plan.name.split('[').next().unwrap_or(&plan.name).to_owned();
            let expression=if plan.name.contains('[') {"list()".to_owned()} else {plan.initial.clone().unwrap_or_else(||"null".to_owned())};
            globals.push((name,Field {expression:Some(expression),constant:plan.is_const,override_only:false,imported:None}));
        }
    }
    let mut shard=SourceShard {identity,owners,globals,owner_slots,retained_bytes:0,frontier_only:false};
    shard.retained_bytes=shard_charge(&shard);
    let shard=Arc::new(shard);
    if let Ok(bytes)=rmp_serde::to_vec_named(shard.as_ref()) {
        if bytes.len()<=8*1024*1024 {queue(&mut artifacts().lock().unwrap_or_else(|e|e.into_inner()),Key::new(shard_namespace(),&shard.identity),bytes);}
    }
    shard
}
fn shard_charge(shard:&SourceShard)->usize {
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
    256+shard.identity.capacity()+shard.owners.capacity()*std::mem::size_of::<(String,Arc<default_plans::OwnerDeclarationPlan>)>()
        +shard.owners.iter().map(|(path,plan)|path.capacity()+plan_charge(plan)).sum::<usize>()
        +shard.owner_slots.iter().map(|(path,slots)|path.capacity()+slots.capacity()*std::mem::size_of::<usize>()+96).sum::<usize>()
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
    if items.len()==shard.owners.len(){
        for(slot,(item,(path,plan)))in items.iter().zip(&shard.owners).enumerate(){
            // The exact current AST receipt is minted at source admission,
            // including exact ordered authored operation inputs. Consumers never
            // substitute path membership for this producer identity check.
            if item.header.trim()==path.as_str()&&default_plans::owner_key(item)==plan.identity{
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
fn produced_owner_plan(item:&Item)->Option<Arc<default_plans::OwnerDeclarationPlan>>{
    let pointer=item as *const Item as usize;
    let cache=source_shards().lock().unwrap_or_else(|e|e.into_inner());
    let source=*cache.item_sources.get(&pointer)?;let entry=cache.entries.get(&source)?;
    let ast=entry.source.upgrade()?;
    if Arc::as_ptr(&ast)as usize!=source{return None;}
    let index=entry.occurrences.binary_search_by_key(&pointer,|(item,_)|*item).ok()?;
    let shard=entry.shard.upgrade()?;
    let(path,plan)=shard.owners.get(entry.occurrences[index].1)?;
    (path.as_str()==item.header.trim()).then(||Arc::clone(plan))
}
fn shards_for(asts:&[&Arc<dm_syntax::AstFile>],workers:usize,previous:Option<&Arc<SemanticDeclarations>>)->Vec<Arc<SourceShard>> {
    let (store,packed)={let cache=artifacts().lock().unwrap_or_else(|e|e.into_inner());(cache.store.clone(),cache.packed.get(&shard_namespace()).cloned())};
    let previous_shards:BTreeMap<_,_>=previous.and_then(|model|model.source_index.as_ref()).into_iter().flat_map(|index|index.shards.iter()).filter(|shard|!shard.frontier_only).map(|shard|(shard.identity.as_str(),shard)).collect();
    let mut result=Vec::with_capacity(asts.len());
    // Address only changed source fragments. Hydration has one shared bounded
    // read path; no namespace inventories or per-fragment database sessions.
    for window in asts.chunks(128) {
        let mut candidates:Vec<_>=window.iter().map(|ast|cached_shard(ast)).collect();
        let identities:Vec<_>=window.iter().zip(&candidates).map(|(ast,candidate)|candidate.is_none().then(||shard_identity(&ast.items))).collect();
        for ((ast,candidate),identity) in window.iter().zip(candidates.iter_mut()).zip(&identities) {if candidate.is_none() {if let Some(shard)=identity.as_ref().and_then(|identity|previous_shards.get(identity.as_str())) {retain_shard(ast,shard);*candidate=Some(Arc::clone(shard));}}}
        let keys:Vec<_>=identities.iter().zip(&candidates).filter_map(|(identity,candidate)|candidate.is_none().then(||identity.as_ref()).flatten()).map(|identity|Key::new(shard_namespace(),identity)).collect();
        let mut restored=BTreeMap::new();
        if let Some(store)=&store {default_plans::read_named_stage(packed.as_ref(),store,&keys,8*1024*1024,8*1024*1024,&mut |key,bytes| {
            if let Some(mut shard)=bytes.as_deref().and_then(|bytes|rmp_serde::from_slice::<SourceShard>(bytes).ok()).filter(|shard|shard.identity==key.name) {shard.retained_bytes=shard_charge(&shard);restored.insert(key.name.clone(),Arc::new(shard));}
        });}
        // Batch pure syntax derivation for all missing shards in this window.
        // This uses the configured scheduler once, rather than starting a pool
        // and opening authored-plan sessions for every individual source file.
        let roots:Vec<_>=window.iter().zip(&candidates).zip(&identities)
            .filter(|((_,candidate),identity)|candidate.is_none()&&identity.as_ref().is_some_and(|identity|!restored.contains_key(identity)))
            .map(|((ast,_),_)|ast.items.as_slice()).collect();
        default_plans::prefetch_roots(&roots,workers);
        let mut owner_items=Vec::new();for items in &roots {collect_type_items(items,&mut owner_items);}
        let mut plans=default_plans::owner_batch(&owner_items,workers).into_iter();
        for ((ast,candidate),identity) in window.iter().zip(candidates.iter_mut()).zip(identities) {
            let shard=if let Some(shard)=candidate.take() {shard} else {
                let identity=identity.expect("missing source shard identity");
                let shard=if let Some(shard)=restored.get(&identity) {Arc::clone(shard)} else {
                    let mut types=Vec::new();collect_type_items(&ast.items,&mut types);
                    let prepared=plans.by_ref().take(types.len()).collect();
                    derive_prepared_shard(&ast.items,identity,workers,Some(prepared))
                };
                retain_shard(ast,&shard);shard
            };
            result.push(shard);
        }
    }
    result
}
// A frontier is a directory over existing owner/shard query artifacts, not a
// second semantic model. Its compact pages survive whole frontend eviction.
fn frontier_namespace()->String {format!("semantic-owner-frontier-v1-{}",env!("DM_EMISSION_FINGERPRINT"))}
const FRONTIER_BYTES:usize=24*1024*1024;
#[derive(Serialize,Deserialize)]
struct FrontierHead {version:u32,builtin:String,#[serde(deserialize_with="frontier_keys")] pages:Vec<String>,#[serde(default,deserialize_with="frontier_parts")] parts:Vec<FrontierPartLocator>}
#[derive(Serialize,Deserialize)]
struct FrontierPartLocator{role:u8,bucket:u16,start:usize,end:usize,source:Option<[u8;32]>}
fn frontier_parts<'de,D:serde::Deserializer<'de>>(d:D)->Result<Vec<FrontierPartLocator>,D::Error>{frontier_bounded::<D,FrontierPartLocator,800>(d)}
#[derive(Clone,Default)]
struct FrontierPartition{members:im::OrdSet<Arc<str>>,key_bytes:usize,pages:Arc<[String]>,source:Option<[u8;32]>,encoded_bytes:usize}
#[derive(Clone,Default)]
pub(super) struct FrontierDirectory{parts:im::OrdMap<(u8,u16),Arc<FrontierPartition>>}
impl FrontierDirectory{
 pub(super) fn resident_bytes(&self)->usize{std::mem::size_of::<Self>()+self.parts.values().map(|part|192+part.members.len()*96+part.key_bytes+part.pages.len()*std::mem::size_of::<String>()+part.pages.iter().map(String::capacity).sum::<usize>()).sum::<usize>()}
 fn bucket(name:&str)->u16{Sha256::digest(name.as_bytes())[0]as u16}
 fn update(&mut self,role:u8,name:&str,present:bool)->bool{
  let key=(role,Self::bucket(name));let mut part=self.parts.get(&key).map(|part|(**part).clone()).unwrap_or_default();
  let exists=part.members.contains(name);if exists!=present{if present{part.members.insert(Arc::from(name));part.key_bytes+=name.len();}else{part.members.remove(name);part.key_bytes=part.key_bytes.saturating_sub(name.len());}}
  self.parts.insert(key,Arc::new(part));true
 }
}
#[derive(Deserialize)]
struct FrontierPage(#[serde(deserialize_with="frontier_rows")] Vec<Vec<u8>>);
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
fn frontier_rows<'de,D:serde::Deserializer<'de>>(d:D)->Result<Vec<Vec<u8>>,D::Error>{frontier_bounded::<D,Vec<u8>,256>(d)}
#[derive(Serialize,Deserialize)]
enum FrontierRow {
    Owner(String,String),Global(String,Field),AuthoredGlobal(String,Field),
    Source {identity:String,owner_slots:BTreeMap<String,Vec<usize>>,globals:Vec<String>},
}
fn persist_frontier(model:&SemanticDeclarations,publisher:Option<&Arc<Mutex<dm_store::ScopedRootPublisher>>>,authored_changed:&BTreeSet<String>)->Option<(dm_store::RootPin,Arc<FrontierDirectory>)> {
    let Some(index)=model.source_index.as_ref()else{return None;};
    let publisher=publisher?;
    let (store,packed,owner_records,source_records)={let mut cache=artifacts().lock().unwrap_or_else(|error|error.into_inner());
        flush_locked(&mut cache);if !cache.pending.is_empty(){return None;}
        (cache.store.clone(),cache.packed.get(&frontier_namespace()).cloned(),cache.packed.get(&namespace()).cloned(),cache.packed.get(&shard_namespace()).cloned())};
    let (Some(store),Some(packed),Some(owner_records),Some(source_records))=(store,packed,owner_records,source_records)else{return None;};
    let stage=store.begin_producer_stage(None).ok()?;
    let cold=model.frontier_directory.is_none();
    let mut directory=model.frontier_directory.as_ref().map(|directory|(**directory).clone()).unwrap_or_default();
    let mut dirty=BTreeSet::new();
    if cold{
        for name in model.recipes.keys(){directory.update(0,name,true);dirty.insert((0,FrontierDirectory::bucket(name)));}
        for name in model.globals.keys(){directory.update(1,name,true);dirty.insert((1,FrontierDirectory::bucket(name)));}
        for name in index.authored_globals.keys(){directory.update(2,name,true);dirty.insert((2,FrontierDirectory::bucket(name)));}
    }else{
        for name in &model.changes.owners{directory.update(0,name,model.recipes.contains_key(name));dirty.insert((0,FrontierDirectory::bucket(name)));}
        for name in &model.changes.globals{directory.update(1,name,model.globals.contains_key(name));dirty.insert((1,FrontierDirectory::bucket(name)));}
        for name in authored_changed{directory.update(2,name,index.authored_globals.contains_key(name));dirty.insert((2,FrontierDirectory::bucket(name)));}
    }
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
            for (target,legacy) in dependencies.get(name).into_iter().flatten() {
                children.push(if available.contains(target){target.clone()}else{legacy.clone()});
            }
            children.sort();children.dedup();logical.insert(packed.locator_key(name),children);
        }
        if !matches!(packed.write_many_owned(pending,&logical,stage,None),Ok(dm_store::Commit::Applied)){return None;}
        pending.clear();dependencies.clear();*bytes=0;Some(())
    }
    fn flush_page(store:&Store,packed:&dm_store::PackedRecords,stage:&dm_store::ProducerStage,encoded_total:&mut usize,page:&mut Vec<Vec<u8>>,bytes:&mut usize,pages:&mut Vec<String>,pending:&mut Vec<(String,Vec<u8>)>,pending_bytes:&mut usize,page_dependencies:&mut Vec<(Key,Key)>,pending_dependencies:&mut BTreeMap<String,Vec<(Key,Key)>>)->Option<()> {
        if page.is_empty(){return Some(());}
        let encoded=rmp_serde::to_vec(page).ok()?;*encoded_total=encoded_total.saturating_add(encoded.len());let key=format!("{:x}",Sha256::digest(&encoded));
        // Record edges also consume bounded publication memory; sparse source
        // metadata must not create an unbounded dependency directory.
        let edge_bytes:usize=pending_dependencies.values().chain(std::iter::once(&*page_dependencies)).flatten().map(|(packed,legacy)|packed.namespace.len()+packed.name.len()+legacy.namespace.len()+legacy.name.len()+128).sum();
        if edge_bytes>1024*1024 {flush_pending(store,packed,stage,pending,pending_bytes,pending_dependencies)?;}
        if pending_bytes.saturating_add(encoded.len())>4*1024*1024 {flush_pending(store,packed,stage,pending,pending_bytes,pending_dependencies)?;}
        *pending_bytes=pending_bytes.saturating_add(encoded.len());pending.push((key.clone(),encoded));
        pending_dependencies.insert(key.clone(),std::mem::take(page_dependencies));
        pages.push(key);page.clear();*bytes=0;Some(())
    }
    let result=(||->Option<(dm_store::RootPin,Arc<FrontierDirectory>)> {
        for key in &dirty{
            let mut part=directory.parts.get(key).map(|part|(**part).clone()).unwrap_or_default();
            let begin=pages.len();let begin_bytes=page_encoded_total;
        let mut append=|row:FrontierRow|->Option<()> {
            let dependency=match &row {
                FrontierRow::Owner(_,identity)=>Some((owner_records.locator_key(identity),Key::new(namespace(),identity))),
                FrontierRow::Source {identity,..}=>Some((source_records.locator_key(identity),Key::new(shard_namespace(),identity))),
                _=>None,
            };
            let bytes=rmp_serde::to_vec(&row).ok()?;
            if bytes.len()>1024*1024{return None;}
            total=total.saturating_add(bytes.len());if total>FRONTIER_BYTES{return None;}
            if page.len()>=256||page_bytes.saturating_add(bytes.len())>1024*1024 {flush_page(&store,&packed,&stage,&mut page_encoded_total,&mut page,&mut page_bytes,&mut pages,&mut pending,&mut pending_bytes,&mut page_dependencies,&mut pending_dependencies)?;}
            page_bytes+=bytes.len();page.push(bytes);if let Some(dependency)=dependency {page_dependencies.push(dependency);}Some(())
        };
            match key.0{
                0=>for name in &part.members{append(FrontierRow::Owner(name.to_string(),model.recipes.get(name.as_ref())?.clone()))?;},
                1=>for name in &part.members{append(FrontierRow::Global(name.to_string(),model.globals.get(name.as_ref())?.clone()))?;},
                2=>for name in &part.members{append(FrontierRow::AuthoredGlobal(name.to_string(),index.authored_globals.get(name.as_ref())?.clone()))?;},
                3=>{let start=usize::from(key.1)*256;for shard in &index.shards[start..(start+256).min(index.shards.len())]{append(FrontierRow::Source{identity:shard.identity.clone(),owner_slots:shard.owner_slots.clone(),globals:shard.globals.iter().map(|(name,_)|name.clone()).collect()})?;}},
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
        let head=rmp_serde::to_vec(&FrontierHead {version:2,builtin:model.builtin_identity.clone(),pages:pages.clone(),parts}).ok()?;
        if head.len()>512*1024{return None;}
        let mut records=Vec::new();let mut dependencies=BTreeMap::new();let mut roots=Vec::new();
        for group in pages.chunks(512){
            let bytes=rmp_serde::to_vec(group).ok()?;let name=format!("fanout-{:x}",Sha256::digest(&bytes));let key=packed.locator_key(&name);
            dependencies.insert(key.clone(),group.iter().map(|page|packed.locator_key(page)).collect());roots.push(key);records.push((name,bytes));
        }
        let name=format!("head:{:x}",Sha256::digest(&head));let key=packed.locator_key(&name);dependencies.insert(key.clone(),roots);records.push((name,head));
        if packed.write_many_owned(&records,&dependencies,&stage,None).ok()?!=dm_store::Commit::Applied{return None;}
        let observed=store.read_many_bounded(&[key],36,36,None).ok()?;
        let pin=match publisher.lock().unwrap_or_else(|error|error.into_inner()).publish(observed.witnesses.first()?,None){Ok(pin)=>pin,Err(error)=>{eprintln!("DM_STORE semantic frontier scoped publication retained prior root: {error}");return None;}};
        // Eligibility is maintenance, not semantic authority. Once the alias
        // accepted this root, the model must retain its pin even if marking an
        // optional retirement receipt fails conservatively.
        if let Err(error)=stage.mark_complete_packed_members(None){eprintln!("DM_STORE semantic frontier retirement receipts retained conservatively: {error}");}
        Some((pin,Arc::new(directory)))
    })();
    if std::env::var_os("DM_BUILD_TRACE").is_some(){eprintln!("DM_BUILD_TRACE semantic owner frontier publication: success={} metadata_bytes={total} rebuilt_partitions={} cold_inventory={cold}",result.is_some(),dirty.len());}
    result
}
pub(super) fn restore_frontier(builtin:&Dmb,builtin_image:&[u8])->Option<Arc<SemanticDeclarations>> {
    let started=std::time::Instant::now();let identity=format!("{:x}",Sha256::digest(builtin_image));
    fn rejected(reason:&str){if std::env::var_os("DM_BUILD_TRACE").is_some(){eprintln!("DM_BUILD_TRACE semantic owner frontier rejected: {reason}");}}
    let (store,packed,publisher)={let cache=artifacts().lock().unwrap_or_else(|error|error.into_inner());
        let (Some(store),Some(packed))=(cache.store.clone(),cache.packed.get(&frontier_namespace()).cloned())else{rejected("unbound artifact store");return None;};(store,packed,cache.publisher.clone())};
    let frontier_pin=match publisher.as_ref(){Some(publisher)=>match publisher.lock().unwrap_or_else(|error|error.into_inner()).pin_current(None){Ok(pin)=>pin,Err(error)=>{rejected(&format!("scoped root pin: {error}"));return None;}},None=>None};
    let head=if let Some(pin)=&frontier_pin{
        let name=&pin.root().name;if packed.locator_key(name)!=*pin.root(){rejected("scoped root namespace");return None;}
        let bytes=match packed.read_many(std::slice::from_ref(name),512*1024,512*1024,None){Ok(mut rows)=>rows.pop().flatten(),Err(error)=>{rejected(&format!("scoped head read: {error}"));return None;}}?;
        if name!=&format!("head:{:x}",Sha256::digest(&bytes)){rejected("scoped head identity");return None;}bytes
    }else{
        // Legacy unscoped roots remain protected and are never rewritten here.
        let read=match store.read_many_bounded(&[Key::new(frontier_namespace(),"latest")],512*1024,512*1024,None){Ok(read)=>read,Err(error)=>{rejected(&format!("legacy head read: {error}"));return None;}};
        let Some(head)=read.values.into_iter().next().flatten()else{rejected("head absent");return None;};head
    };
    let head:FrontierHead=match rmp_serde::from_slice(&head){Ok(head)=>head,Err(error)=>{rejected(&format!("head schema: {error}"));return None;}};
    if !matches!(head.version,1|2)||(head.version==1&&!head.parts.is_empty()) {rejected("head version");return None;}
    if head.builtin!=identity {rejected("builtin identity");return None;}
    if head.pages.is_empty()||head.pages.len()>4096 {rejected("head page count");return None;}
    let mut directory=if head.version==2{Some(FrontierDirectory::default())}else{None};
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
    let builtins=builtin_model(builtin,&identity);let mut recipes=im::HashMap::new();let mut globals=im::HashMap::new();
    let mut authored=im::HashMap::new();let mut shards=Vec::new();let mut total=0usize;let mut valid=true;let mut failure:Option<String>=None;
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
            let rows=match rmp_serde::from_slice::<FrontierPage>(&bytes){Ok(FrontierPage(rows))=>rows,Err(error)=>{valid=false;failure.get_or_insert_with(||format!("page schema: {error}"));continue;}};
            if rows.len()>256 {valid=false;failure.get_or_insert_with(||"page row count".into());continue;}
            for bytes in rows {
                let row=match rmp_serde::from_slice::<FrontierRow>(&bytes){Ok(row)=>row,Err(error)=>{valid=false;failure.get_or_insert_with(||format!("row schema: {error}"));continue;}};
                if let (Some(directory),Some(part_key))=(&mut directory,part_key){
                    let (role,name)=match &row{FrontierRow::Owner(name,_)=>(0,Some(name.as_str())),FrontierRow::Global(name,_)=>(1,Some(name.as_str())),FrontierRow::AuthoredGlobal(name,_)=>(2,Some(name.as_str())),FrontierRow::Source{identity,..}=>{source_parts.entry(part_key).or_default().push(identity.clone());(3,None)}};
                    if role!=part_key.0||name.is_some_and(|name|FrontierDirectory::bucket(name)!=part_key.1){rejected("partition row domain");return None;}
                    if let Some(name)=name{directory.update(role,name,true);}

                }
                match row {
                    FrontierRow::Owner(path,key)=>{if key.len()!=64||!key.bytes().all(|byte|byte.is_ascii_hexdigit())||recipes.insert(path,key).is_some(){valid=false;}},
                    FrontierRow::Global(name,field)=>{if globals.insert(name,field).is_some(){valid=false;}},
                    FrontierRow::AuthoredGlobal(name,field)=>{if authored.insert(name,field).is_some(){valid=false;}},
                    FrontierRow::Source {identity,owner_slots,globals}=> {
                        if identity.len()!=64||!identity.bytes().all(|byte|byte.is_ascii_hexdigit())||owner_slots.len()>65536||owner_slots.values().map(Vec::len).sum::<usize>()>65536||globals.len()>65536 {valid=false;failure.get_or_insert_with(||format!("source schema: identity_len={} owners={} slots={} globals={}",identity.len(),owner_slots.len(),owner_slots.values().map(Vec::len).sum::<usize>(),globals.len()));continue;}
                        let mut shard=SourceShard {identity,owners:Vec::new(),owner_slots,
                            globals:globals.into_iter().map(|name|(name,Field {expression:None,constant:false,override_only:false,imported:None})).collect(),retained_bytes:0,frontier_only:true};
                        shard.retained_bytes=shard_charge(&shard);shards.push(Arc::new(shard));
                    }
                }
            }
        }
        if !valid {rejected(failure.as_deref().unwrap_or("row identity or duplicate key"));return None;}
        if recipes.len()>128000||globals.len()>65536||shards.len()>8192 {rejected("directory count bound");return None;}
    }
    if !valid{return None;}
    if let Some(directory)=&directory{
        let mut next=0u16;
        for((role,bucket),part)in &directory.parts{if *role==3{
            let ids=source_parts.get(&(*role,*bucket))?;
            if *bucket!=next||ids.is_empty()||ids.len()>256||crate::content_hash::compact(b"semantic-frontier-source-part-v1",ids)!=part.source{rejected("source partition identity");return None;}next+=1;
        }}
    }
    let owners=builtins.owners.iter().filter(|(path,_)|!recipes.contains_key(*path)).map(|(path,owner)|(path.clone(),Arc::clone(owner))).collect();
    let model=Arc::new(SemanticDeclarations {generation:next_model_generation(),frontier_pin,frontier_directory:directory.map(Arc::new),owners,globals,recipes,
        builtin_identity:identity,builtins,source_index:Some(Arc::new(SourceDeclarationIndex {shards,owners:im::HashMap::new(),authored_globals:authored})),
        previous_generation:None,changes:DeclarationChanges::default()});
    if std::env::var_os("DM_BUILD_TRACE").is_some(){eprintln!("DM_BUILD_TRACE semantic owner frontier restored: owners={} metadata_bytes={total} resident_bytes={} seconds={:.3}",model.recipes.len(),model.resident_bytes(),started.elapsed().as_secs_f64());}
    Some(model)
}

pub(super) fn build(items:&[Item],modified:&[Item],builtin:&Dmb,builtin_image:&[u8],previous:Option<&Arc<SemanticDeclarations>>,workers:usize)->Arc<SemanticDeclarations> {
    let shard=derive_shard(items,shard_identity(items),workers);
    compose_shards(&[shard],modified,builtin,builtin_image,previous,workers)
}
pub(super) fn build_fragments(fragments:&[dm_analysis::FrontendFragment],modified:&[Item],builtin:&Dmb,builtin_image:&[u8],previous:Option<&Arc<SemanticDeclarations>>,workers:usize)->Arc<SemanticDeclarations> {
    let asts:Vec<_>=fragments.iter().map(|fragment|&fragment.ast).collect();
    let shards=shards_for(&asts,workers,previous);
    compose_shards(&shards,modified,builtin,builtin_image,previous,workers)
}
pub(super) fn build_local_fragments(fragments:&[(usize,Arc<dm_syntax::AstFile>)],modified:&[Item],builtin:&Dmb,builtin_image:&[u8],previous:Option<&Arc<SemanticDeclarations>>,workers:usize)->Arc<SemanticDeclarations> {
    let asts:Vec<_>=fragments.iter().map(|(_,ast)|ast).collect();
    let shards=shards_for(&asts,workers,previous);
    compose_shards(&shards,modified,builtin,builtin_image,previous,workers)
}
pub(super) struct SourceDeclarationIndex {
    shards:Vec<Arc<SourceShard>>,
    owners:im::HashMap<String,Arc<Vec<Arc<default_plans::OwnerDeclarationPlan>>>>,
    authored_globals:im::HashMap<String,Field>,
}
impl SourceDeclarationIndex {
    pub(super) fn plans(&self,path:&str)->Option<Vec<Arc<default_plans::OwnerDeclarationPlan>>> {
        self.owners.get(path).map(|plans|plans.as_ref().clone())
    }
    pub(super) fn owner_plan(&self,item:&Item)->Option<Arc<default_plans::OwnerDeclarationPlan>> {
        let selected=self.owners.get(item.header.trim())?;
        if let Some(plan)=produced_owner_plan(item){
            // The current model must actually select this exact producer output;
            // an old still-live source receipt alone cannot authorize a result.
            if selected.iter().any(|current|Arc::ptr_eq(current,&plan)){return Some(plan);}
        }
        let key=default_plans::owner_key(item);
        selected.iter().find(|plan|plan.identity==key).map(Arc::clone)
    }
    pub(super) fn resident_bytes(&self)->usize {
        let mut seen=HashSet::new();
        self.owners.len()*128+self.authored_globals.len()*160+self.shards.capacity()*std::mem::size_of::<Arc<SourceShard>>()
            +self.shards.iter().map(|shard| {
                if !seen.insert(Arc::as_ptr(shard) as usize) {return 0;}
                // Shared immutable plans are charged by ownership. The index
                // payload and its distinct source-order contribution arrays
                // remain charged even when the source AST has been discarded.
                shard.retained_bytes/Arc::strong_count(shard).max(1)
            }).sum::<usize>()
            +self.owners.values().map(|plans|plans.capacity()*std::mem::size_of::<Arc<default_plans::OwnerDeclarationPlan>>()+64).sum::<usize>()
    }
}
fn compose_shards(shards:&[Arc<SourceShard>],modified:&[Item],builtin:&Dmb,builtin_image:&[u8],previous:Option<&Arc<SemanticDeclarations>>,workers:usize)->Arc<SemanticDeclarations> {
    let publisher=artifacts().lock().unwrap_or_else(|error|error.into_inner()).publisher.clone();
    let started=std::time::Instant::now();let identity=format!("{:x}",Sha256::digest(builtin_image));
    let previous=previous.filter(|model|model.builtin_identity==identity);
    let builtins=previous.map(|model|Arc::clone(&model.builtins)).unwrap_or_else(||builtin_model(builtin,&identity));
    let mut owners=previous.map(|model|model.owners.clone()).unwrap_or_else(||builtins.owners.clone());
    let mut globals=previous.map(|model|model.globals.clone()).unwrap_or_else(||builtins.globals.clone());
    let mut recipes=previous.map(|model|model.recipes.clone()).unwrap_or_default();
    let modified_shard=derive_shard(modified,shard_identity(modified),workers);
    let current:Vec<_>=shards.iter().cloned().chain(std::iter::once(modified_shard)).collect();
    let old_index=previous.and_then(|model|model.source_index.as_ref());
    // Occurrence keys preserve repeated includes and source-order overrides.
    fn occurrences(shards:&[Arc<SourceShard>])->Vec<(String,usize)> {
        let mut counts=BTreeMap::<&str,usize>::new();
        shards.iter().map(|shard| {let count=counts.entry(&shard.identity).or_default();let key=(shard.identity.clone(),*count);*count+=1;key}).collect()
    }
    let new_order=occurrences(&current);
    let old_order=old_index.map(|index|occurrences(&index.shards)).unwrap_or_default();
    if old_order==new_order&&old_index.is_some_and(|index|index.shards.iter().all(|shard|!shard.frontier_only)) {if let Some(previous)=previous {return Arc::clone(previous);}}
    let old_keys:BTreeSet<_>=old_order.iter().cloned().collect();let new_keys:BTreeSet<_>=new_order.iter().cloned().collect();
    let common_old:Vec<_>=old_order.iter().filter(|key|new_keys.contains(*key)).collect();
    let common_new:Vec<_>=new_order.iter().filter(|key|old_keys.contains(*key)).collect();
    let reordered=common_old!=common_new;
    let mut affected=BTreeSet::new();let mut affected_globals=BTreeSet::new();
    let old_shards=old_index.map(|index|index.shards.as_slice()).unwrap_or(&[]);
    for (shard,key) in old_shards.iter().zip(&old_order).chain(current.iter().zip(&new_order)) {
        if reordered||!old_keys.contains(key)||!new_keys.contains(key) {
            affected.extend(shard.owner_slots.keys().cloned());affected_globals.extend(shard.globals.iter().map(|(name,_)|name.clone()));
        }
    }
    let mut groups=old_index.map(|index|index.owners.clone()).unwrap_or_default();
    let mut authored=old_index.map(|index|index.authored_globals.clone()).unwrap_or_default();
    let mut requested=BTreeMap::<String,Vec<Arc<default_plans::OwnerDeclarationPlan>>>::new();
    let mut selected_globals=BTreeMap::new();
    // Address the existing authenticated per-shard owner index for a narrow
    // declaration delta. Broad/cold changes keep one linear ordered traversal.
    let indexed_work=affected.len().saturating_mul(current.len());
    let linear_work=current.iter().map(|shard|shard.owners.len()).sum::<usize>();
    if indexed_work<linear_work {
        for path in &affected {for shard in &current {if let Some(slots)=shard.owner_slots.get(path){
            for slot in slots {if let Some((actual,plan))=shard.owners.get(*slot).filter(|(actual,_)|actual==path){requested.entry(actual.clone()).or_default().push(Arc::clone(plan));}}
        }}}
    } else {
        for shard in &current {for (path,plan) in &shard.owners {if affected.contains(path) {requested.entry(path.clone()).or_default().push(Arc::clone(plan));}}}
    }
    if !affected_globals.is_empty(){for shard in shards {for (name,field) in &shard.globals {if affected_globals.contains(name) {selected_globals.insert(name.clone(),field.clone());}}}}
    let mut next=BTreeMap::new();
    for path in &affected {
        let Some(plans)=requested.remove(path) else {groups.remove(path);continue;};
        let mut hash=Sha256::new();hash.update(b"symbolic-owner-input-v3\0");hash.update(identity.as_bytes());hash.update((path.len() as u64).to_le_bytes());hash.update(path.as_bytes());
        for plan in &plans {hash.update(plan.semantic_identity.as_bytes());}
        next.insert(path.clone(),format!("{:x}",hash.finalize()));groups.insert(path.clone(),Arc::new(plans));
    }
    for name in &affected_globals {
        if let Some(field)=selected_globals.remove(name) {authored.insert(name.clone(),field);} else {authored.remove(name);}
    }
    // A restored frontier carries source occurrence/slot metadata, not decoded
    // owner programs. Current parsed shards supply the authoritative plan index.
    if old_index.is_some_and(|index|index.owners.is_empty()) {
        let mut complete=BTreeMap::<String,Vec<Arc<default_plans::OwnerDeclarationPlan>>>::new();
        for shard in &current {for (path,plan) in &shard.owners {complete.entry(path.clone()).or_default().push(Arc::clone(plan));}}
        groups=complete.into_iter().map(|(path,plans)|(path,Arc::new(plans))).collect();
    }
    let source_index=Arc::new(SourceDeclarationIndex {shards:current,owners:groups.clone(),authored_globals:authored.clone()});
    let changed:Vec<_>=next.iter().filter(|(path,identity)|recipes.get(*path)!=Some(*identity)).map(|(_,identity)|identity.clone()).collect();hydrate(&changed);
    let removed:Vec<_>=affected.iter().filter(|path|!groups.contains_key(*path)&&recipes.contains_key(*path)).cloned().collect();
    let changed_paths:BTreeSet<_>=next.iter().filter(|(path,identity)|recipes.get(*path)!=Some(*identity)).map(|(path,_)|path.clone()).chain(removed.iter().cloned()).collect();
    let _owners_changed=!changed.is_empty()||!removed.is_empty();
    for path in removed {recipes.remove(&path);if let Some(base)=builtins.owners.get(&path) {owners.insert(path,Arc::clone(base));} else {owners.remove(&path);}}
    let mut reused=0;let mut rebuilt=0;
    for (path,recipe) in next {
        if recipes.get(&path)==Some(&recipe) {reused+=1;continue;}
        let owner=owner_fragment(&recipe,builtins.owners.get(&path),&path,&groups[&path]);owners.insert(path.clone(),owner);recipes.insert(path,recipe);rebuilt+=1;
    }
    let mut globals_changed=false;let mut changed_globals=BTreeSet::new();
    for name in &affected_globals {
        let selected=authored.get(name).or_else(||builtins.globals.get(name));
        if field_identity(globals.get(name))!=field_identity(selected) {
            globals_changed=true;changed_globals.insert(name.clone());
            if let Some(field)=selected {globals.insert(name.clone(),field.clone());} else {globals.remove(name);}
        }
    }
    let mut model=SemanticDeclarations {generation:next_model_generation(),frontier_pin:previous.and_then(|model|model.frontier_pin.clone()),frontier_directory:previous.and_then(|model|model.frontier_directory.clone()),owners,globals,recipes,builtin_identity:identity,builtins,source_index:Some(source_index),previous_generation:previous.map(|model|model.generation),changes:DeclarationChanges {owners:changed_paths.clone(),globals:changed_globals}};
    hydrate_values(&model,previous.map(|_|&changed_paths),globals_changed||previous.is_none());
    if let Some((pin,directory))=persist_frontier(&model,publisher.as_ref(),&affected_globals){model.frontier_pin=Some(pin);model.frontier_directory=Some(directory);}else{model.frontier_directory=None;}
    let model=Arc::new(model);
    if std::env::var_os("DM_BUILD_TRACE").is_some() {eprintln!("DM_BUILD_TRACE symbolic owner DAG: {reused} unchanged, {rebuilt} changed/imported cached shard recipes in {:.3}s",started.elapsed().as_secs_f64());}
    model
}
pub(super) fn resident_bytes()->usize {
    let cache=artifacts().lock().unwrap_or_else(|error|error.into_inner());
    source_shards().lock().unwrap_or_else(|e|e.into_inner()).bytes+cache.scope.as_ref().map_or(0,String::capacity)+cache.publisher.as_ref().map_or(0,|publisher|publisher.lock().unwrap_or_else(|error|error.into_inner()).retained_bytes())+cache.pending_bytes+cache.packed.values().map(dm_store::PackedRecords::retained_index_bytes).sum::<usize>()+cache.owners.iter().map(|(key,(owner,size))|key.capacity()+96+size.div_ceil(Arc::strong_count(owner).max(1))).sum::<usize>()+cache.seeds.values().map(|(model,size)|size.div_ceil(Arc::strong_count(model).max(1))).sum::<usize>()
        +cache.seeds.values().map(|(model,size)|size.div_ceil(Arc::strong_count(model).max(1))).sum::<usize>()+cache.missing.len()*96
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
