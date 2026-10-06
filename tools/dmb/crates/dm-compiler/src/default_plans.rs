//! Authored declaration/default fragments independent of allocation history.
//! Resolution of names uses the constant observation query; paths/resources and
//! dynamic list constructors remain symbolic until current-generation encoding.
use super::*;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::sync::{Mutex, OnceLock};

const LIMIT: usize = 8 * 1024 * 1024;
pub(super) use super::declaration_source::{DefaultShape,ListEntryPlan,DeclarationDefaultPlan,OwnerFieldExpression,OwnerDeclarationPlan,declaration_members,owner_key,owner_derivation_reservation,owner,owner_batch};
#[derive(Default)]
struct Cache {
    entries: BTreeMap<String, Arc<DeclarationDefaultPlan>>,
    bytes: usize,
    store: Option<dm_store::Store>,
    packed:Option<dm_store::PackedRecords>,
    root: Option<std::path::PathBuf>,
    pending: Vec<(String, Vec<u8>)>,
    pending_bytes: usize,
    disk_ready: bool,
    missing: HashSet<String>,
}
fn cache() -> &'static Mutex<Cache> {
    static CACHE: OnceLock<Mutex<Cache>> = OnceLock::new();
    CACHE.get_or_init(|| Mutex::new(Cache::default()))
}
fn namespace() -> String {
    format!("default-plans-v1-{}", env!("DM_SEMANTIC_SOURCE_FINGERPRINT"))
}
fn charge(key: &str, plan: &DeclarationDefaultPlan) -> usize {
    key.len()
        + 192
        + plan.name.capacity()
        + plan.parts.capacity() * std::mem::size_of::<String>()
        + plan.parts.iter().map(String::capacity).sum::<usize>()
        + plan.initial.as_ref().map_or(0, String::capacity)
        + match &plan.dynamic {
            Ok(s) | Err(s) => s.capacity(),
        }
        + plan.list_entries.as_ref().map_or(0, |entries| {
            entries.capacity() * std::mem::size_of::<ListEntryPlan>()
                + entries
                    .iter()
                    .map(|entry| match entry {
                        ListEntryPlan::Value(value) => value.capacity(),
                        ListEntryPlan::Association { key, value } => {
                            key.capacity() + value.capacity()
                        }
                    })
                    .sum::<usize>()
        })
        + match &plan.shape {
            DefaultShape::Text(s)
            | DefaultShape::Resource(s)
            | DefaultShape::Path(s)
            | DefaultShape::Runtime(s) => s.capacity(),
            _ => 0,
        }
}
pub(super) fn bind_cache(root: &std::path::Path) {
    let mut cache = cache().lock().unwrap_or_else(|e| e.into_inner());
    if cache.root.as_deref() == Some(root) {
        return;
    }
    let mut next = Cache {
        root: Some(root.to_owned()),
        store: crate::cache_store::open(root.join("declaration-fragments.redb")).ok(),
        ..Default::default()
    };
    next.packed=next.store.clone().and_then(|store|dm_store::PackedRecords::new(store,format!("{}-packed-v1",namespace())).ok());
    next.disk_ready=packed_ready(next.packed.as_ref())||next.store.as_ref().and_then(|store|store.read_many(&[dm_store::Key::new("declaration-fragment-ready",namespace())],None).ok())
        .is_some_and(|read|read.values.first().is_some_and(Option::is_some));
    *cache = next;
}
pub(super) fn flush_cache() {
    let mut cache = cache().lock().unwrap_or_else(|e| e.into_inner());
    let packed=cache.packed.clone();let mut pending=std::mem::take(&mut cache.pending);let mut bytes=cache.pending_bytes;flush_named(&mut pending,&mut bytes,packed);cache.pending=pending;cache.pending_bytes=bytes;
    if cache.pending.is_empty(){cache.disk_ready=true;}
}
/// Warm pure authored fragments using the workspace's one bounded scheduler.
/// Wire allocation and dependent constant resolution retain deterministic order.
pub(super) fn prefetch(items: &[Item], workers: usize) {prefetch_roots(&[items],workers);}
pub(super) fn prefetch_roots(roots:&[&[Item]],workers:usize) {
    fn collect<'a>(items: &'a [Item], output: &mut BTreeSet<&'a str>) {
        for item in items {
            if item.kind == ItemKind::Var {
                output.insert(item.header.trim());
            }
            collect(&item.children, output);
        }
    }
    let mut unique = BTreeSet::new();
    for items in roots {collect(items, &mut unique);}
    let inputs: Vec<_> = unique
        .into_iter()
        .filter(|source| source.len().saturating_mul(8) + 512 <= 8 * 1024 * 1024)
        .collect();
    hydrate_defaults(&inputs);
    let limits = dm_work::WorkLimits {
        workers: workers.clamp(1, 4),
        max_active_bytes: 8 * 1024 * 1024,
    };
    let _ = dm_work::map_ordered(
        &inputs,
        limits,
        |source| source.len().saturating_mul(8) + 512,
        |source| {
            // Invalid authored syntax is diagnosed by the ordered allocation pass.
            // Prefetch owns neither diagnostics nor external semantic bindings.
            let _ = declaration(source);
        },
    );
}
pub(super) fn declaration(source: &str) -> Result<Arc<DeclarationDefaultPlan>, String> {
    let key = format!("{:x}", Sha256::digest(source.as_bytes()));
    if let Some(value) = cache()
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .entries
        .get(&key)
        .cloned()
    {
        return Ok(value);
    }
    if let Some(plan)=restore_default(&key) {return Ok(plan);}
    let plan=Arc::new(super::declaration_source::derive_declaration(source)?);
    let size = charge(&key, &plan);
    let mut cache = cache().lock().unwrap_or_else(|e| e.into_inner());
    if size <= LIMIT {
        while cache.bytes.saturating_add(size) > LIMIT {
            let Some(old) = cache.entries.keys().next().cloned() else {
                break;
            };
            if let Some(value) = cache.entries.remove(&old) {
                cache.bytes = cache.bytes.saturating_sub(charge(&old, &value));
            }
        }
        if let Ok(bytes) = serde_json::to_vec(plan.as_ref()) {
            let packed=cache.packed.clone();let Cache{pending,pending_bytes,..}=&mut *cache;queue_named(pending,pending_bytes,packed,key.clone(),bytes);
        }
        if let Some(old) = cache.entries.remove(&key) {
            cache.bytes = cache.bytes.saturating_sub(charge(&key, &old));
        }
        cache.bytes += size;
        cache.entries.insert(key, Arc::clone(&plan));
    }
    let flush = cache.pending_bytes > 4 * 1024 * 1024;
    drop(cache);
    if flush {
        flush_cache();
    }
    Ok(plan)
}

/// Amortize database ownership over many small records while keeping the same
/// strict byte bound. Large records split the requested window, never omit rows.
fn packed_ready(packed:Option<&dm_store::PackedRecords>)->bool{packed.and_then(|store|store.read_many(&["__ready".into()],16,16,None).ok()).is_some_and(|rows|rows.first().is_some_and(Option::is_some))}
fn flush_named(pending:&mut Vec<(String,Vec<u8>)>,bytes:&mut usize,packed:Option<dm_store::PackedRecords>){
 if pending.is_empty(){return;}let Some(packed)=packed else{pending.clear();*bytes=0;return;};
 // Named locators authenticate exactly the same versioned payload. The ready
 // row lives in the same atomic packed publication, not a second transaction.
 let mut records=std::mem::take(pending);records.push(("__ready".into(),vec![1]));
 if matches!(packed.write_many(&records,None),Ok(dm_store::Commit::Applied)){*bytes=0;}else{records.pop();*pending=records;}
}
fn queue_named(pending:&mut Vec<(String,Vec<u8>)>,bytes:&mut usize,packed:Option<dm_store::PackedRecords>,key:String,payload:Vec<u8>){
 let charge=payload.len()+key.len()+64;if charge>4*1024*1024{return;}
 if bytes.saturating_add(charge)>4*1024*1024{flush_named(pending,bytes,packed);}
 // Disk failures cannot turn optional derived artifacts into unbounded memory.
 if bytes.saturating_add(charge)>4*1024*1024{return;}*bytes+=charge;pending.push((key,payload));
}
pub(super) fn read_named_stage(packed:Option<&dm_store::PackedRecords>,store:&dm_store::Store,keys:&[dm_store::Key],max_record:usize,max_bytes:usize,visit:&mut impl FnMut(&dm_store::Key,Option<Vec<u8>>)){
 if keys.is_empty(){return;}
 let names:Vec<_>=keys.iter().map(|key|key.name.clone()).collect();
 let result=packed.map(|store|store.read_many(&names,max_record,max_bytes,None));
 if matches!(&result,Some(Err(error)) if error.kind()==std::io::ErrorKind::InvalidInput)&&keys.len()>1{let mid=keys.len()/2;read_named_stage(packed,store,&keys[..mid],max_record,max_bytes,visit);read_named_stage(packed,store,&keys[mid..],max_record,max_bytes,visit);return;}
 let rows=result.and_then(Result::ok).unwrap_or_else(||vec![None;keys.len()]);
 for (key,row) in keys.iter().zip(rows){visit(key,row);}
}
fn read_named_one(packed:Option<&dm_store::PackedRecords>,store:&dm_store::Store,key:dm_store::Key,max_record:usize)->Option<Vec<u8>>{let mut row=None;read_named_stage(packed,store,&[key],max_record,max_record,&mut |_,value|row=value);row}
pub(super) fn persistent_index_bytes()->usize{cache().lock().unwrap_or_else(|e|e.into_inner()).packed.as_ref().map_or(0,dm_store::PackedRecords::retained_index_bytes)}
pub(super) fn trim_persistent_indexes(){if let Some(store)=cache().lock().unwrap_or_else(|e|e.into_inner()).packed.as_ref(){store.clear_index_cache();}}

/// Semantic defaults contain no generation-local IDs. Constant query witnesses
/// cover inherited/global names (including failed lookups); resource identity
/// is encoded by the current generation only after semantic planning finishes.
#[derive(Clone, Serialize, Deserialize)]
pub(super) enum SymbolicDefaultValue {
    Constant(const_eval::Constant),
    Resource(String),
}
pub(super) fn resolve_value(
    initial: Option<&str>,
    declaration: &str,
    dmb: &impl AssemblyImage,
    strings: &StringIndex,
    owner: Option<u32>,
    blocked: &HashSet<String>,
) -> Result<SymbolicDefaultValue, String> {
    // Literal recipes carry no semantic dependencies and never enter the
    // scoped resolver or Salsa. Their physical payload is allocated later.
    match initial {
        None|Some("null")=>return Ok(SymbolicDefaultValue::Constant(const_eval::Constant::Null)),
        Some(source) if source.parse::<f32>().is_ok()=>return Ok(SymbolicDefaultValue::Constant(const_eval::Constant::Number(source.parse().unwrap()))),
        Some(source) if source.starts_with('\'')&&source.ends_with('\'')&&source.len()>=2=>return Ok(SymbolicDefaultValue::Resource(source[1..source.len()-1].replace('\\',"/"))),
        _=>{}
    }
    if let Some(value) = initial.map(|source|fold_constant_scoped(source,dmb,owner,blocked,strings)).transpose()?.flatten() {
        return Ok(SymbolicDefaultValue::Constant(value));
    }
    let shape = if declaration.starts_with("var/") || declaration.starts_with("/var/") {
        declaration_plan_shape(initial, declaration)
    } else { None };
    if let Some(value)=shape {
        return Ok(value);
    }
    match initial {
        None | Some("null") => Ok(SymbolicDefaultValue::Constant(const_eval::Constant::Null)),
        Some(number) if number.parse::<f32>().is_ok() => Ok(SymbolicDefaultValue::Constant(const_eval::Constant::Number(number.parse().unwrap()))),
        Some(text) if text.starts_with('"') && text.ends_with('"') && text.len()>=2 => Ok(SymbolicDefaultValue::Constant(const_eval::Constant::Text(text[1..text.len()-1].to_owned()))),
        Some(text) if text.starts_with('\'') && text.ends_with('\'') && text.len()>=2 => Ok(SymbolicDefaultValue::Resource(text[1..text.len()-1].replace('\\',"/"))),
        _ => Err(format!("unsupported initial value: {declaration}")),
    }
}
fn declaration_plan_shape(initial: Option<&str>, source: &str) -> Option<SymbolicDefaultValue> {
    let plan=declaration(source).ok()?;
    if plan.initial.as_deref()!=initial {return None;}
    Some(match &plan.shape {
        DefaultShape::Missing | DefaultShape::Null => SymbolicDefaultValue::Constant(const_eval::Constant::Null),
        DefaultShape::Number(bits) => SymbolicDefaultValue::Constant(const_eval::Constant::Number(f32::from_bits(*bits))),
        DefaultShape::Text(text) => SymbolicDefaultValue::Constant(const_eval::Constant::Text(text.clone())),
        DefaultShape::Resource(name) => SymbolicDefaultValue::Resource(name.clone()),
        DefaultShape::Path(_) | DefaultShape::Runtime(_) => return None,
    })
}

fn hydrate_defaults(sources:&[&str]) {
    let mut cache=cache().lock().unwrap_or_else(|error|error.into_inner());
    let Some(store)=cache.store.clone() else {return;};let packed=cache.packed.clone();
    let keys:Vec<_>=sources.iter().map(|source|format!("{:x}",Sha256::digest(source.as_bytes()))).filter(|key|!cache.entries.contains_key(key)&&!cache.missing.contains(key)).map(|key|dm_store::Key::new(namespace(),key)).collect();
    for keys in keys.chunks(4096) {
        read_named_stage(packed.as_ref(),&store,keys,1024*1024,8*1024*1024,&mut |key,bytes| {
            if let Some(plan)=bytes.as_deref().and_then(|bytes|serde_json::from_slice::<DeclarationDefaultPlan>(bytes).ok()) {
                retain_default(&mut cache,key.name.clone(),Arc::new(plan));
            } else if cache.missing.len()<128_000 {cache.missing.insert(key.name.clone());}
        });
    }
}
fn retain_default(cache:&mut Cache,key:String,plan:Arc<DeclarationDefaultPlan>) {
    let size=charge(&key,&plan);if size>LIMIT {return;}
    if let Some(old)=cache.entries.remove(&key) {cache.bytes=cache.bytes.saturating_sub(charge(&key,&old));}
    while cache.bytes.saturating_add(size)>LIMIT {
        let Some(key)=cache.entries.keys().next().cloned() else {break;};
        if let Some(old)=cache.entries.remove(&key) {cache.bytes=cache.bytes.saturating_sub(charge(&key,&old));}
    }
    cache.bytes+=size;cache.entries.insert(key,plan);
}
fn restore_default(key:&str)->Option<Arc<DeclarationDefaultPlan>> {
    let mut cache=cache().lock().unwrap_or_else(|error|error.into_inner());
    if !cache.disk_ready || cache.missing.contains(key) {return None;}
    let bytes=read_named_one(cache.packed.as_ref(),cache.store.as_ref()?,dm_store::Key::new(namespace(),key),1024*1024)?;
    let plan=Arc::new(serde_json::from_slice::<DeclarationDefaultPlan>(&bytes).ok()?);
    retain_default(&mut cache,key.to_owned(),Arc::clone(&plan));Some(plan)
}
