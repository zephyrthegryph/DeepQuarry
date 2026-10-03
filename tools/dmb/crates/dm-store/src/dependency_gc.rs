//! Named ownership with typed implicit physical locator dependencies. All mutation
//! and collection is under
//! the same redb transaction as named heads; no file leases or payload scanning.
//! Packed locator migration is resumable and collection is disabled until both
//! the legacy locator/page inventory and explicit-edge compaction are complete.
use super::*;
const RETIRE_CURSOR:TableDefinition<&str,&str>=TableDefinition::new("eligible_retirement_cursor_v1");
const IMMUTABLE:TableDefinition<&str,&[u8]>=TableDefinition::new("eligible_immutable_nodes_v1");
const PIN_COUNTS:TableDefinition<&str,u64>=TableDefinition::new("reader_pin_incoming_v1");
const EDGES:TableDefinition<&str,&[u8]>=TableDefinition::new("named_edges_v5");
const COUNTS:TableDefinition<&str,u64>=TableDefinition::new("named_incoming_v5");
const PAGES:TableDefinition<&str,u64>=TableDefinition::new("packed_pages_gc_v5");
const PROTECTED:TableDefinition<&str,u8>=TableDefinition::new("legacy_packed_roots_v5");
const STATE:TableDefinition<&str,&[u8]>=TableDefinition::new("dependency_gc_v5");
const LOCATORS:&str="-packed-locators-v4";
const PAGE_SUFFIX:&str="-packed-pages-v2";
#[derive(Default,Serialize,Deserialize)]
struct State{phase:u8,cursor:Option<String>,sweep:Option<String>,#[serde(default)] implicit:bool,#[serde(default)] compact_cursor:Option<String>}
#[derive(Clone,Copy,Debug,Default)]
pub struct DependencyGcStats{pub scanned:usize,pub migrated_sources:usize,pub pages_deleted:usize,pub reclaimed_bytes:usize,pub migration_complete:bool}
pub(super) struct Update<'a>{key:&'a Key,source:String,targets:Vec<String>,physical:Option<String>,locator:bool,delete:bool,page:bool,size:usize,payload:Option<&'a [u8]>}
fn decode_key(name:&str)->io::Result<Key>{serde_json::from_str(name).map_err(error)}
fn legacy_pages(namespace:&str)->Option<String>{
    let (base,version)=namespace.rsplit_once("-packed-locators-v")?;
    (version!="4").then(||format!("{base}{PAGE_SUFFIX}"))
}
fn locator_target(key:&Key,bytes:&[u8])->io::Result<Key>{
    let base=key.namespace.strip_suffix(LOCATORS).ok_or_else(||invalid_data("not a packed locator namespace"))?;
    if bytes.len()!=36||u32::from_le_bytes(bytes[32..].try_into().unwrap())>=1024{return Err(invalid_data("invalid packed locator dependency"));}
    Ok(Key::new(format!("{base}{PAGE_SUFFIX}"),immutable_records::hex(&bytes[..32])))
}
pub(super) fn prepare<'a>(changes:&'a [PublicationChange<'_>],_inline:Option<&str>,dependencies:Option<&BTreeMap<Key,Vec<Key>>>,admissions:&[PackedAdmission])->io::Result<Vec<Update<'a>>>{
    let mut updates=BTreeMap::new();let mut bytes=0usize;
    for change in changes{
        let key=change.key();let value=change.payload();
        let mut targets=dependencies.and_then(|d|d.get(key)).cloned().unwrap_or_default();
        let locator=key.namespace.ends_with(LOCATORS);
        let physical=if locator{value.map(|value|locator_target(key,value).and_then(|target|target.encode())).transpose()?}else{None};
        targets.sort_by(|a,b|(&a.namespace,&a.name).cmp(&(&b.namespace,&b.name)));targets.dedup();
        if value.is_none()&&!targets.is_empty(){return Err(io::Error::new(io::ErrorKind::InvalidInput,"deleted source has dependencies"));}
        if key.namespace==root_ownership::PIN_NAMESPACE&&key.name.starts_with("pin:"){
            if let Some(value)=value{
                let pin:ReadWitness=serde_json::from_slice(value).map_err(error)?;
                if targets.as_slice()!=std::slice::from_ref(&pin.key)||pin.value_digest.is_none(){return Err(invalid_data("reader pin target/payload mismatch"));}
            }
        }
        let source=key.encode()?;let mut targets=targets.iter().map(Key::encode).collect::<io::Result<Vec<_>>>()?;targets.sort();
        if let Some(physical)=&physical{targets.retain(|target|target!=physical);}
        let complete=visit_dependencies(&targets,physical.as_deref());
        if complete.len()>1024{return Err(io::Error::new(io::ErrorKind::InvalidInput,"named edge count exceeds1024"));}
        if serde_json::to_vec(&complete).map_err(error)?.len()>2*1024*1024-32{return Err(io::Error::new(io::ErrorKind::InvalidInput,"named dependency row exceeds2MiB"));}
        bytes=bytes.saturating_add(std::mem::size_of::<&Key>()+source.len()+targets.iter().map(String::len).sum::<usize>()+physical.as_ref().map_or(0,String::len));
        if bytes>64*1024*1024{return Err(io::Error::new(io::ErrorKind::InvalidInput,"named edge batch exceeds64MiB"));}
        updates.insert(source.clone(),Update{key,source,targets,physical,locator,delete:value.is_none(),page:key.namespace.ends_with(PAGE_SUFFIX),size:value.map_or(0,|v|v.len()+32),payload:value});
    }
    let admitted=admissions.iter().map(|proof|&proof.source).collect::<std::collections::BTreeSet<_>>();
    if let Some(dependencies)=dependencies{for key in dependencies.keys(){if !updates.contains_key(&key.encode()?)&&!admitted.contains(key){return Err(io::Error::new(io::ErrorKind::InvalidInput,"dependency source is not in change batch"));}}}
    Ok(updates.into_values().collect())
}
pub(super) struct PackedAdmission{pub source:Key,pub source_identity:String,pub page:Key,pub page_identity:String,pub logical_identity:Digest256}
fn parse_state(bytes:&[u8])->io::Result<State>{
    if bytes.len()>2*1024*1024{return Err(invalid_data("oversize dependency GC state"));}
    let state:State=serde_json::from_slice(&decode_record(bytes)?).map_err(error)?;
    if state.phase>2||state.implicit&&state.phase!=2||state.compact_cursor.is_some()&&state.phase!=2{return Err(invalid_data("invalid dependency migration phase"));}Ok(state)
}
fn implicit_source(state:&State,source:&str)->bool{state.implicit||state.phase==2&&state.compact_cursor.as_deref().is_some_and(|cursor|source<=cursor)}
fn logical_edges(bytes:Option<&[u8]>,physical:&str,implicit:bool)->io::Result<Option<Vec<String>>>{
    let mut targets=bytes.map(decode_edges).transpose()?.unwrap_or_default();
    let physical_at=targets.binary_search_by(|target|target.as_str().cmp(physical));
    if !implicit&&physical_at.is_err(){return Ok(None);}
    if let Ok(at)=physical_at{targets.remove(at);}Ok(Some(targets))
}
fn immutable_edge_identity(targets:&[String])->io::Result<[u8;32]>{
 let bytes=serde_json::to_vec(targets).map_err(error)?;
 if targets.len()>1024||bytes.len()>2*1024*1024-32{return Err(io::Error::new(io::ErrorKind::InvalidInput,"immutable child proof exceeds bound"));}
 Ok(Sha256::digest(bytes).into())
}
pub(super) fn logical_identity(targets:&[String])->io::Result<Digest256>{
    let bytes=serde_json::to_vec(targets).map_err(error)?;
    if targets.len()>1023||bytes.len()>2*1024*1024-32{return Err(io::Error::new(io::ErrorKind::InvalidInput,"packed logical admission proof exceeds bound"));}
    Ok(Digest256::new(Sha256::digest(bytes).into()))
}
/// Filter provisional payload proofs against one dependency snapshot. Table
/// handles and migration state are shared across the complete bounded batch.
pub(super) fn retain_logical_admissions(tx:&redb::ReadTransaction,proofs:&mut Vec<PackedAdmission>,cancel:Option<&AtomicBool>)->io::Result<()> {
    if proofs.is_empty(){return Ok(());}
    let state_table=tx.open_table(STATE).map_err(error)?;let state=state_table.get("state").map_err(error)?.ok_or_else(||invalid_data("missing dependency GC state"))?;let state=parse_state(state.value())?;
    let edges=tx.open_table(EDGES).map_err(error)?;let counts=tx.open_table(COUNTS).map_err(error)?;let heads=tx.open_table(HEADS).map_err(error)?;let records=tx.open_table(RECORDS).map_err(error)?;
    let mut index=0;
    while index<proofs.len(){
        if cancel.is_some_and(|flag|flag.load(Ordering::Relaxed)){return Err(io::Error::new(io::ErrorKind::Interrupted,"packed dependency admission cancelled"));}
        let proof=&proofs[index];let source=proof.source.encode()?;let physical=proof.page.encode()?;
        let row=edges.get(source.as_str()).map_err(error)?;
        let Some(targets)=logical_edges(row.as_ref().map(|row|row.value()),&physical,implicit_source(&state,&source))? else{proofs.swap_remove(index);continue;};
        for target in targets.iter().chain(std::iter::once(&physical)){
            if counts.get(target.as_str()).map_err(error)?.is_none_or(|count|count.value()==0){return Err(invalid_data("admitted dependency has no positive incoming count"));}
            if heads.get(target.as_str()).map_err(error)?.is_none()&&records.get(target.as_str()).map_err(error)?.is_none(){return Err(invalid_data("admitted dependency target missing"));}
        }
        if logical_identity(&targets)?!=proof.logical_identity {proofs.swap_remove(index);continue;}
        index+=1;
    }Ok(())
}
pub(super) fn validate_packed_admissions(tx:&redb::WriteTransaction,proofs:&[PackedAdmission],heads:&redb::Table<'_,&str,&[u8]>,records:&redb::Table<'_,&str,&[u8]>)->io::Result<bool>{
    if proofs.is_empty(){return Ok(true);}
    let state=load(tx)?;let edges=tx.open_table(EDGES).map_err(error)?;let counts=tx.open_table(COUNTS).map_err(error)?;
    for proof in proofs{
        let source=proof.source.encode()?;
        // Packed readers require inline authority, never a shadowing CAS HEAD.
        if heads.get(source.as_str()).map_err(error)?.is_some(){return Ok(false);}
        let Some(locator)=records.get(source.as_str()).map_err(error)? else{return Ok(false);};
        if locator.value().len()!=68{return Err(invalid_data("invalid admitted locator envelope"));}
        let body=decode_record(locator.value())?;
        if immutable_records::hex(&locator.value()[..32])!=proof.source_identity{return Ok(false);}
        if locator_target(&proof.source,&body)?!=proof.page{return Ok(false);}
        let page=proof.page.encode()?;
        let page_identity=if let Some(head)=heads.get(page.as_str()).map_err(error)?{Some(immutable_records::decode_head(head.value())?.0)}
            else{records.get(page.as_str()).map_err(error)?.map(|raw|decode_record(raw.value()).map(|_|immutable_records::hex(&raw.value()[..32]))).transpose()?};
        if page_identity.as_deref()!=Some(proof.page_identity.as_str()){return Ok(false);}
        let row=edges.get(source.as_str()).map_err(error)?;
        let Some(logical)=logical_edges(row.as_ref().map(|row|row.value()),&page,implicit_source(&state,&source))? else{return Ok(false);};
        if logical_identity(&logical)?!=proof.logical_identity{return Ok(false);}
        for target in logical.iter().chain(std::iter::once(&page)){
            if counts.get(target.as_str()).map_err(error)?.is_none_or(|count|count.value()==0){return Err(invalid_data("admitted dependency has no positive incoming count"));}
            if heads.get(target.as_str()).map_err(error)?.is_none()&&records.get(target.as_str()).map_err(error)?.is_none(){return Err(invalid_data("admitted dependency target missing"));}
        }
    }
    Ok(true)
}
fn load(tx:&redb::WriteTransaction)->io::Result<State>{
    let table=tx.open_table(STATE).map_err(error)?;
    let value=table.get("state").map_err(error)?.ok_or_else(||invalid_data("missing dependency GC state"))?;
    parse_state(value.value())
}
fn save(tx:&redb::WriteTransaction,state:&State)->io::Result<()>{
    let bytes=encode_record(&serde_json::to_vec(state).map_err(error)?);tx.open_table(STATE).map_err(error)?.insert("state",bytes.as_slice()).map_err(error)?;Ok(())
}
pub(super) fn initialize(tx:&redb::WriteTransaction,fresh:bool)->io::Result<()>{
    tx.open_table(EDGES).map_err(error)?;tx.open_table(COUNTS).map_err(error)?;tx.open_table(PAGES).map_err(error)?;tx.open_table(PROTECTED).map_err(error)?;save(tx,&State{phase:if fresh{2}else{0},implicit:fresh,..Default::default()})
}
// v5/v6 HEAD inventory did not include possible generic named locators.
// Revisit that bounded phase before compacting; existing counts are preserved.
pub(super) fn upgrade_implicit(tx:&redb::WriteTransaction)->io::Result<()>{
    let mut state=load(tx)?;
    if state.phase>=1{state.phase=1;state.cursor=None;}
    state.implicit=false;state.compact_cursor=None;state.sweep=None;save(tx,&state)
}
fn decode_edges(bytes:&[u8])->io::Result<Vec<String>>{
    if bytes.len()>2*1024*1024{return Err(invalid_data("oversize named dependency row"));}
    let bytes=decode_record(bytes)?;
    let edges:Vec<String>=serde_json::from_slice(&bytes).map_err(error)?;
    if edges.len()>1024||!edges.windows(2).all(|p|p[0]<p[1]){return Err(invalid_data("invalid named dependency order"));}Ok(edges)
}
fn adjust(table:&mut redb::Table<'_,&str,u64>,key:&str,add:bool)->io::Result<()>{
    let old=table.get(key).map_err(error)?.map_or(0,|v|v.value());
    let next=if add{old.checked_add(1)}else{old.checked_sub(1)}.ok_or_else(||invalid_data("named dependency count overflow/underflow"))?;
    table.insert(key,next).map_err(error)?;Ok(())
}
fn replace(edges:&mut redb::Table<'_,&str,&[u8]>,counts:&mut redb::Table<'_,&str,u64>,source:&str,targets:&[String],delete:bool)->io::Result<()>{
    let old=edges.get(source).map_err(error)?.map(|v|decode_edges(v.value())).transpose()?.unwrap_or_default();
    for target in &old{if counts.get(target.as_str()).map_err(error)?.is_none_or(|v|v.value()==0){return Err(invalid_data("live named edge has no positive count"));}}
    if old!=targets{for target in &old{adjust(counts,target,false)?;}for target in targets{adjust(counts,target,true)?;}}
    if old.is_empty()&&targets.is_empty()&&!delete{return Ok(());}
    if delete{edges.remove(source).map_err(error)?;}else if edges.get(source).map_err(error)?.is_none()||old!=targets{
        let wire=encode_record(&serde_json::to_vec(targets).map_err(error)?);edges.insert(source,wire.as_slice()).map_err(error)?;
    }Ok(())
}
// Transaction-local accounting avoids a redb count lookup/write for every
// locator on the same immutable packed page. Original counts license old edges;
// additions cannot mask an inconsistent count for the pre-transaction graph.
#[derive(Default)]
struct IncomingDelta {initial:u64,removed:u64,added:u64}
fn incoming<'a>(deltas:&'a mut BTreeMap<String,IncomingDelta>,counts:&redb::Table<'_,&str,u64>,target:&str,bytes:&mut usize)->io::Result<&'a mut IncomingDelta>{
    if !deltas.contains_key(target){
        *bytes=bytes.saturating_add(target.len()+std::mem::size_of::<IncomingDelta>()+96);
        if *bytes>64*1024*1024{return Err(io::Error::new(io::ErrorKind::InvalidInput,"named count batch exceeds64MiB"));}
        let initial=counts.get(target).map_err(error)?.map_or(0,|value|value.value());
        deltas.insert(target.to_owned(),IncomingDelta {initial,..Default::default()});
    }
    Ok(deltas.get_mut(target).expect("incoming target just admitted"))
}
// One visitor defines both representations: physical locator dependencies are
// typed from authenticated bodies; persisted extras are exact named targets.
fn visit_dependencies(extras:&[String],physical:Option<&str>)->Vec<String>{
    let mut targets=extras.to_vec();if let Some(physical)=physical{targets.push(physical.to_owned());}targets.sort();targets.dedup();targets
}
fn current_locator_target(key:&Key,source:&str,heads:&redb::Table<'_,&str,&[u8]>,records:&redb::Table<'_,&str,&[u8]>,payloads:&redb::Table<'_,&str,&[u8]>)->io::Result<Option<String>>{
    let body=if let Some(head)=heads.get(source).map_err(error)?{
        let (identity,len)=immutable_records::decode_head(head.value())?;if len!=36{return Err(invalid_data("invalid packed locator head length"));}
        let payload=payloads.get(identity.as_str()).map_err(error)?.ok_or_else(||invalid_data("packed locator payload missing"))?;
        Some(immutable_records::verify_payload(payload.value(),Some((&identity,len)))?.bytes().to_vec())
    }else{records.get(source).map_err(error)?.map(|value|{
        if value.value().len()!=68{return Err(invalid_data("invalid packed locator envelope length"));}decode_record(value.value())
    }).transpose()?};
    body.map(|body|locator_target(key,&body).and_then(|target|target.encode())).transpose()
}
fn replace_batched(edges:&mut redb::Table<'_,&str,&[u8]>,counts:&redb::Table<'_,&str,u64>,deltas:&mut BTreeMap<String,IncomingDelta>,bytes:&mut usize,source:&str,extras:&[String],delete:bool,old_physical:Option<&str>,new_physical:Option<&str>,implicit:bool,inventory_complete:bool)->io::Result<()>{
    let previous=edges.get(source).map_err(error)?.map(|value|decode_edges(value.value())).transpose()?;
    let stored=previous.as_deref().unwrap_or_default();
    // The common schema7 packed record has precisely one implicit physical
    // edge. Avoid allocating/sorting two target vectors per locator while
    // retaining the same authenticated old edge/count arithmetic.
    if implicit&&previous.is_none()&&extras.is_empty(){
        if let Some(old)=old_physical {if incoming(deltas,counts,old,bytes)?.initial==0{return Err(invalid_data("live named edge has no positive count"));}}
        if old_physical!=new_physical {
            if let Some(old)=old_physical {let count=incoming(deltas,counts,old,bytes)?;count.removed=count.removed.checked_add(1).ok_or_else(||invalid_data("named removed count overflow"))?;}
            if let Some(new)=new_physical {let count=incoming(deltas,counts,new,bytes)?;count.added=count.added.checked_add(1).ok_or_else(||invalid_data("named added count overflow"))?;}
        }
        return Ok(());
    }
    if !implicit{if let Some(physical)=old_physical{
        if previous.is_some()&&!stored.iter().any(|target|target==physical){return Err(invalid_data("explicit locator edge disagrees with authenticated body"));}
        if previous.is_none()&&inventory_complete{return Err(invalid_data("inventoried locator lacks explicit physical edge"));}
    }}
    // Before inventory, absent explicit rows describe uncounted legacy sources.
    let old=visit_dependencies(stored,old_physical.filter(|_|implicit||previous.is_some()));
    let targets=visit_dependencies(extras,new_physical);
    let next_stored=if implicit{extras.to_vec()}else{targets.clone()};
    for target in &old{if incoming(deltas,counts,target,bytes)?.initial==0{return Err(invalid_data("live named edge has no positive count"));}}
    if old!=targets{
        for target in &old{let count=incoming(deltas,counts,target,bytes)?;count.removed=count.removed.checked_add(1).ok_or_else(||invalid_data("named removed count overflow"))?;}
        for target in &targets{let count=incoming(deltas,counts,target,bytes)?;count.added=count.added.checked_add(1).ok_or_else(||invalid_data("named added count overflow"))?;}
    }
    if delete||next_stored.is_empty(){if previous.is_some(){edges.remove(source).map_err(error)?;}}
    else if stored!=next_stored{let wire=encode_record(&serde_json::to_vec(&next_stored).map_err(error)?);edges.insert(source,wire.as_slice()).map_err(error)?;}
    Ok(())
}
pub(super) fn publish(tx:&redb::WriteTransaction,updates:&[Update<'_>],heads:&redb::Table<'_,&str,&[u8]>,records:&redb::Table<'_,&str,&[u8]>,payloads:&redb::Table<'_,&str,&[u8]>)->io::Result<()>{
    // Legacy locator ownership is not fully counted until migration completes.
    // Reject explicit page deletion as well as automatic collection in that window.
    let state=if updates.iter().any(|update|update.locator||update.page&&update.delete){Some(load(tx)?)}else{None};
    if updates.iter().any(|update|update.page&&update.delete)&&state.as_ref().is_some_and(|state|state.phase<2||!state.implicit){
        return Err(io::Error::new(io::ErrorKind::InvalidInput,"cannot delete packed pages before dependency migration completes"));
    }
    let mut edges=tx.open_table(EDGES).map_err(error)?;let mut counts=tx.open_table(COUNTS).map_err(error)?;
    let mut pages=tx.open_table(PAGES).map_err(error)?;
    let mut protected=tx.open_table(PROTECTED).map_err(error)?;
    // Explicit migration stores immutable bytes AND canonical child-edge proof.
    // This applies only to eligible addressed nodes, never mutable input selectors.
    let mut immutable=tx.open_table(IMMUTABLE).map_err(error)?;
    for update in updates.iter().filter(|u|u.key.namespace==root_ownership::ELIGIBLE){
        let payload=if let Some(payload)=update.payload{payload.to_vec()}else{
            if let Some(head)=heads.get(update.source.as_str()).map_err(error)?{
                let (identity,len)=immutable_records::decode_head(head.value())?;
                let raw=payloads.get(identity.as_str()).map_err(error)?.ok_or_else(||invalid_data("eligibility marker payload missing"))?;
                immutable_records::verify_payload(raw.value(),Some((&identity,len)))?.bytes().to_vec()
            }else{records.get(update.source.as_str()).map_err(error)?.map(|raw|decode_record(raw.value())).transpose()?.ok_or_else(||invalid_data("eligibility marker missing"))?}
        };
        if payload.len()>64*1024{return Err(invalid_data("eligibility marker exceeds64KiB"));}
        let witness:ReadWitness=serde_json::from_slice(&payload).map_err(error)?;
        if root_ownership::marker(&witness.key)?!=*update.key{return Err(invalid_data("eligibility marker address mismatch"));}
        let source=witness.key.encode()?;
        if update.delete{
            if !updates.iter().any(|u|u.source==source&&u.delete){return Err(io::Error::new(io::ErrorKind::InvalidInput,"eligibility removal requires retiring its node"));}
            immutable.remove(source.as_str()).map_err(error)?;continue;
        }
        let digest=if let Some(head)=heads.get(source.as_str()).map_err(error)?{Some(immutable_records::decode_head(head.value())?.0)}
            else{records.get(source.as_str()).map_err(error)?.map(|raw|decode_record(raw.value()).map(|_|immutable_records::hex(&raw.value()[..32]))).transpose()?};
        if digest.is_none()||digest!=witness.value_digest{return Err(io::Error::new(io::ErrorKind::WouldBlock,"eligible node head changed"));}
        let old=edges.get(source.as_str()).map_err(error)?.map(|row|decode_edges(row.value())).transpose()?.unwrap_or_default();
        let physical=if witness.key.namespace.ends_with(LOCATORS){current_locator_target(&witness.key,&source,heads,records,payloads)?}else{None};
        let proof=(digest.expect("present eligibility head"),immutable_edge_identity(&visit_dependencies(&old,physical.as_deref()))?);
        let bytes=encode_record(&serde_json::to_vec(&proof).map_err(error)?);
        if let Some(old)=immutable.get(source.as_str()).map_err(error)?{if old.value()!=bytes.as_slice(){return Err(io::Error::new(io::ErrorKind::WouldBlock,"eligible immutable proof changed"));}}
        immutable.insert(source.as_str(),bytes.as_slice()).map_err(error)?;
    }
    // Representation authority ends at actual zero-reference retirement. A later
    // valid resurrection may occupy another packed page/slot; it is freshly
    // authenticated and explicitly marked again by its producer.
    for update in updates.iter().filter(|u|u.delete){immutable.remove(update.source.as_str()).map_err(error)?;}
    for update in updates.iter().filter(|u|!u.delete){
        if let Some(proof)=immutable.get(update.source.as_str()).map_err(error)?{
            let (digest,edge_digest):(String,[u8;32])=serde_json::from_slice(&decode_record(proof.value())?).map_err(error)?;
            if update.payload.map(|value|format!("{:x}",Sha256::digest(value))).as_deref()!=Some(digest.as_str())||immutable_edge_identity(&visit_dependencies(&update.targets,update.physical.as_deref()))?!=edge_digest{
                return Err(io::Error::new(io::ErrorKind::WouldBlock,"cannot change eligible immutable node"));
            }
        }
    }
    let mut pinned_edges=BTreeMap::new();let mut pinned_bytes=0usize;
    {let pins=tx.open_table(PIN_COUNTS).map_err(error)?;
        let newly_pinned=updates.iter().filter(|u|u.key.namespace==root_ownership::PIN_NAMESPACE&&u.key.name.starts_with("pin:")&&!u.delete).flat_map(|u|u.targets.iter()).collect::<std::collections::BTreeSet<_>>();
        for update in updates{if pins.get(update.source.as_str()).map_err(error)?.is_some_and(|v|v.value()>0)||newly_pinned.contains(&update.source){
            let old=edges.get(update.source.as_str()).map_err(error)?.map(|v|decode_edges(v.value())).transpose()?.unwrap_or_default();
            let physical=if update.locator{current_locator_target(update.key,&update.source,heads,records,payloads)?}else{None};
            let old=visit_dependencies(&old,physical.as_deref());
            pinned_bytes=pinned_bytes.saturating_add(update.source.len()+128+old.iter().map(|key|key.len()+std::mem::size_of::<String>()).sum::<usize>());
            if pinned_bytes>64*1024*1024{return Err(io::Error::new(io::ErrorKind::InvalidInput,"pinned dependency guard exceeds64MiB"));}
            pinned_edges.insert(update.source.clone(),old);
        }}
    }
    let mut deltas=BTreeMap::new();let mut delta_bytes=0usize;
    let changed:BTreeMap<_,_>=updates.iter().map(|u|(u.source.as_str(),!u.delete)).collect();
    // Tables are unchanged during this dependency pass. Borrow target strings
    // from bounded updates, so dedup adds no second copy of long key payloads.
    let mut verified_targets=std::collections::BTreeSet::<&str>::new();
    // Register batch-wide legacy protection before validating any deletion.
    for update in updates{if !update.delete{if let Some(namespace)=legacy_pages(&update.key.namespace){protected.insert(namespace.as_str(),1).map_err(error)?;}}}
    for update in updates{
        if update.page&&update.delete&&protected.get(update.key.namespace.as_str()).map_err(error)?.is_some(){
            return Err(io::Error::new(io::ErrorKind::InvalidInput,"cannot delete a packed page protected by legacy locators"));
        }
        for target in update.targets.iter().chain(update.physical.iter()){
            if changed.get(target.as_str())==Some(&false){return Err(invalid_data("named dependency target deleted in batch"));}
            if changed.get(target.as_str())!=Some(&true)&&!verified_targets.contains(target.as_str()) {
                if heads.get(target.as_str()).map_err(error)?.is_none()&&records.get(target.as_str()).map_err(error)?.is_none(){return Err(invalid_data("named dependency target missing"));}
                // Bounded acceleration only; excess distinct targets use the
                // exact ordinary probes rather than retaining unbounded nodes.
                if verified_targets.len()<4096 {verified_targets.insert(target.as_str());}
            }
        }
        let old_physical=if update.locator{current_locator_target(update.key,&update.source,heads,records,payloads)?}else{None};
        let implicit=update.locator&&state.as_ref().is_some_and(|state|implicit_source(state,&update.source));
        replace_batched(&mut edges,&counts,&mut deltas,&mut delta_bytes,&update.source,&update.targets,update.delete,old_physical.as_deref(),update.physical.as_deref(),implicit,state.as_ref().is_some_and(|state|state.phase==2))?;
        if update.page{if update.delete{pages.remove(update.source.as_str()).map_err(error)?;}else{pages.insert(update.source.as_str(),update.size as u64).map_err(error)?;}}
    }
    for (target,delta) in deltas {
        let next=delta.initial.checked_sub(delta.removed).and_then(|count|count.checked_add(delta.added)).ok_or_else(||invalid_data("named dependency count overflow/underflow"))?;
        if next!=delta.initial{counts.insert(target.as_str(),next).map_err(error)?;}
    }
    // Reader pins are graph edges plus a dedicated immutable-head guard. The
    // counter is bookkeeping only and has no targets. Update protection under
    // this same transaction before validating any pinned target publication.
    let mut pins=tx.open_table(PIN_COUNTS).map_err(error)?;
    for update in updates.iter().filter(|u|u.key.namespace==root_ownership::PIN_NAMESPACE&&u.key.name.starts_with("pin:")){
        let old=records.get(update.source.as_str()).map_err(error)?.map(|raw|decode_record(raw.value())).transpose()?;
        let old=if let Some(head)=heads.get(update.source.as_str()).map_err(error)?{
            let (identity,len)=immutable_records::decode_head(head.value())?;
            let raw=payloads.get(identity.as_str()).map_err(error)?.ok_or_else(||invalid_data("pin payload missing"))?;
            Some(immutable_records::verify_payload(raw.value(),Some((&identity,len)))?.bytes().to_vec())
        }else{old};
        let old=old.as_deref().map(|bytes|serde_json::from_slice::<ReadWitness>(bytes).map_err(error)).transpose()?;
        if let Some(old)=old{
            if !update.delete{
                let old_digest=if let Some(head)=heads.get(update.source.as_str()).map_err(error)?{immutable_records::decode_head(head.value())?.0}
                    else{let raw=records.get(update.source.as_str()).map_err(error)?.ok_or_else(||invalid_data("pin head missing"))?;immutable_records::hex(&raw.value()[..32])};
                if update.payload.map(|value|format!("{:x}",Sha256::digest(value))).as_deref()!=Some(old_digest.as_str())||update.targets.as_slice()!=[old.key.encode()?]{return Err(io::Error::new(io::ErrorKind::WouldBlock,"cannot rewrite reader pin"));}
            }
            adjust(&mut pins,&old.key.encode()?,false)?;
        }
        if !update.delete{
            if update.targets.len()!=1||update.physical.is_some(){return Err(invalid_data("reader pin requires exactly one named target"));}
            adjust(&mut pins,&update.targets[0],true)?;
        }
    }
    for update in updates{
        if update.delete&&counts.get(update.source.as_str()).map_err(error)?.is_some_and(|v|v.value()>0){return Err(io::Error::new(io::ErrorKind::WouldBlock,"cannot delete referenced named record"));}
        if pins.get(update.source.as_str()).map_err(error)?.is_some_and(|v|v.value()>0){
            let old_digest=if let Some(head)=heads.get(update.source.as_str()).map_err(error)?{Some(immutable_records::decode_head(head.value())?.0)}
                else{records.get(update.source.as_str()).map_err(error)?.map(|raw|decode_record(raw.value()).map(|_|immutable_records::hex(&raw.value()[..32]))).transpose()?};
            if old_digest!=update.payload.map(|value|format!("{:x}",Sha256::digest(value))){return Err(io::Error::new(io::ErrorKind::WouldBlock,"cannot change pinned named head"));}
            // replace_batched has already staged edges: compare new logical
            // targets to the old transaction's authenticated source edges.
            // Original edges were captured before that mutation.
            if pinned_edges.get(&update.source).is_some_and(|old|old!=&visit_dependencies(&update.targets,update.physical.as_deref())){
                return Err(io::Error::new(io::ErrorKind::WouldBlock,"cannot change pinned named dependencies"));
            }
        }
    }
    Ok(())
}
impl Store{
    /// Scan ONLY explicit migrated immutable nodes. Cursor state is acceleration,
    /// never ownership authority. Every deletion rechecks current heads and
    /// incoming counts in its own bounded write transaction; pins are durable
    /// graph roots. No timestamp or process liveness permits reclamation.
    pub fn maintain_retirable_roots(&self,max_rows:usize,max_bytes:usize,cancel:Option<&AtomicBool>)->io::Result<crate::RootRetirementStats>{
        if max_rows==0||max_rows>1024||max_bytes==0||max_bytes>8*1024*1024{return Err(io::Error::new(io::ErrorKind::InvalidInput,"invalid named retirement budget"));}
        let (keys,bytes,complete)=self.access(cancel,|db|{
            let tx=db.begin_write().map_err(error)?;
            let mut state=tx.open_table(RETIRE_CURSOR).map_err(error)?;
            let cursor=state.get("cursor").map_err(error)?.map(|value|value.value().to_owned());
            let inventory=tx.open_table(IMMUTABLE).map_err(error)?;
            let mut keys=Vec::new();let mut bytes=0usize;let mut last=None;let mut complete=true;
            for row in inventory.range(cursor.as_deref().unwrap_or("")..).map_err(error)?{
                if cancel.is_some_and(|flag|flag.load(Ordering::Relaxed)){return Err(io::Error::new(io::ErrorKind::Interrupted,"named retirement scan cancelled"));}
                let (source,proof)=row.map_err(error)?;let source=source.value();
                if cursor.as_deref()==Some(source){continue;}
                let cost=source.len().saturating_add(proof.value().len()).saturating_add(128);
                if keys.len()==max_rows||cost>max_bytes.saturating_sub(bytes){
                    if keys.is_empty(){return Err(io::Error::new(io::ErrorKind::InvalidInput,"eligible node metadata exceeds scan budget"));}
                    complete=false;break;
                }
                // Inventory corruption must never be mistaken for absent proof.
                let _: (String,[u8;32])=serde_json::from_slice(&decode_record(proof.value())?).map_err(error)?;
                keys.push(decode_key(source)?);last=Some(source.to_owned());bytes+=cost;
            }
            drop(inventory);
            if complete{state.remove("cursor").map_err(error)?;}else if let Some(last)=last{state.insert("cursor",last.as_str()).map_err(error)?;}
            drop(state);tx.commit().map_err(error)?;
            Ok((keys,bytes,complete))
        })?;
        let mut stats=self.collect_retirable_roots(&keys,cancel)?;
        stats.scanned=keys.len();stats.metadata_bytes=bytes;stats.complete_pass=complete;Ok(stats)
    }
    /// Bounded explicit maintenance. Named query locators remain roots; only
    /// packed pages whose exact registered incoming count is zero are removed.
    /// Generic historical DAG roots require explicit caller-owned retirement.
    /// Raw payload collection is a separate maintain_payloads step.
    pub fn maintain_dependencies(&self,max_rows:usize,max_bytes:usize,cancel:Option<&AtomicBool>)->io::Result<DependencyGcStats>{
        if max_rows==0||max_rows>1024||max_bytes==0||max_bytes>MAX_RECORD{return Err(io::Error::new(io::ErrorKind::InvalidInput,"invalid dependency GC budget"));}
        self.access(cancel,|db|{
            let tx=db.begin_write().map_err(error)?;let mut state=load(&tx)?;let mut stats=DependencyGcStats::default();
            if state.phase<2{
                let mut rows=Vec::new();let mut bytes=0usize;let mut exhausted=true;let mut legacy=Vec::new();
                let table=tx.open_table(if state.phase==0{RECORDS}else{HEADS}).map_err(error)?;
                let payloads=tx.open_table(PAYLOADS).map_err(error)?;
                for row in table.range(state.cursor.as_deref().unwrap_or("")..).map_err(error)?{
                    let (key,value)=row.map_err(error)?;let key=key.value();if state.cursor.as_deref()==Some(key){continue;}
                    if cancel.is_some_and(|c|c.load(Ordering::Relaxed)){return Err(io::Error::new(io::ErrorKind::Interrupted,"dependency GC cancelled"));}
                    let parsed=if key==SCHEMA_KEY{None}else{Some(decode_key(key)?)};
                    if let Some(namespace)=parsed.as_ref().and_then(|k|legacy_pages(&k.namespace)){legacy.push(namespace);}
                    let relevant=parsed.as_ref().is_some_and(|key|key.namespace.ends_with(LOCATORS)||key.namespace.ends_with(PAGE_SUFFIX));
                    let cost=key.len()+if relevant{value.value().len()}else{0};
                    if rows.len()==max_rows||cost>max_bytes.saturating_sub(bytes){if rows.is_empty(){return Err(io::Error::new(io::ErrorKind::InvalidInput,"dependency migration row exceeds budget"));}exhausted=false;break;}
                    bytes+=cost;
                    let action=if let Some(parsed)=&parsed{
                        if parsed.namespace.ends_with(LOCATORS){
                            let body=if state.phase==0{if value.value().len()!=68{return Err(invalid_data("invalid legacy locator envelope length"));}decode_record(value.value())?}else{
                                let (identity,len)=immutable_records::decode_head(value.value())?;if len!=36{return Err(invalid_data("invalid legacy locator head length"));}
                                let raw=payloads.get(identity.as_str()).map_err(error)?.ok_or_else(||invalid_data("legacy locator payload missing"))?;
                                immutable_records::verify_payload(raw.value(),Some((&identity,len)))?.bytes().to_vec()
                            };
                            Some((Some(locator_target(parsed,&body)?.encode()?),0))
                        }
                        else if parsed.namespace.ends_with(PAGE_SUFFIX){let size=if state.phase==1{let (_,len)=immutable_records::decode_head(value.value())?;len+32}else{decode_record(value.value())?.len()+32};Some((None,size))}else{None}
                    }else{None};rows.push((key.to_owned(),action));
                }drop(table);drop(payloads);
                let mut protected=tx.open_table(PROTECTED).map_err(error)?;for namespace in legacy{protected.insert(namespace.as_str(),1).map_err(error)?;}
                let mut edges=tx.open_table(EDGES).map_err(error)?;let mut counts=tx.open_table(COUNTS).map_err(error)?;let mut pages=tx.open_table(PAGES).map_err(error)?;
                for (key,action) in rows{if let Some((target,size))=action{
                    if let Some(target)=target{let existing=edges.get(key.as_str()).map_err(error)?.map(|v|decode_edges(v.value())).transpose()?;if let Some(existing)=existing{if !existing.contains(&target){return Err(invalid_data("migrated locator dependency mismatch"));}for child in &existing{if counts.get(child.as_str()).map_err(error)?.is_none_or(|v|v.value()==0){return Err(invalid_data("migrated locator dependency count missing"));}}}else{replace(&mut edges,&mut counts,&key,&[target],false)?;stats.migrated_sources+=1;}}
                    else{pages.insert(key.as_str(),size as u64).map_err(error)?;}
                }state.cursor=Some(key);stats.scanned+=1;}
                if exhausted{state.phase+=1;state.cursor=None;}
            }else if !state.implicit{
                // Inventory is authoritative before any representation changes.
                // Counts remain untouched while explicit physical edges compact.
                let mut rows=Vec::new();let mut bytes=0usize;let mut exhausted=true;
                let edges=tx.open_table(EDGES).map_err(error)?;let counts=tx.open_table(COUNTS).map_err(error)?;
                let heads=tx.open_table(HEADS).map_err(error)?;let records=tx.open_table(RECORDS).map_err(error)?;let payloads=tx.open_table(PAYLOADS).map_err(error)?;
                for row in edges.range(state.compact_cursor.as_deref().unwrap_or("")..).map_err(error)?{
                    let (source,value)=row.map_err(error)?;let source=source.value();if state.compact_cursor.as_deref()==Some(source){continue;}
                    if cancel.is_some_and(|flag|flag.load(Ordering::Relaxed)){return Err(io::Error::new(io::ErrorKind::Interrupted,"dependency compaction cancelled"));}
                    let key=decode_key(source)?;let locator=key.namespace.ends_with(LOCATORS);
                    let cost=source.len().saturating_add(value.value().len()).saturating_add(if locator{68}else{0});
                    if rows.len()==max_rows||cost>max_bytes.saturating_sub(bytes){if rows.is_empty(){return Err(io::Error::new(io::ErrorKind::InvalidInput,"dependency compaction row exceeds budget"));}exhausted=false;break;}bytes+=cost;
                    let next=if locator{
                        let physical=current_locator_target(&key,source,&heads,&records,&payloads)?.ok_or_else(||invalid_data("explicit locator dependency has no source"))?;
                        let mut targets=decode_edges(value.value())?;
                        let at=targets.binary_search(&physical).map_err(|_|invalid_data("explicit locator dependency disagrees with body"))?;
                        for target in &targets{if counts.get(target.as_str()).map_err(error)?.is_none_or(|value|value.value()==0){return Err(invalid_data("compacting locator has no positive dependency count"));}}
                        targets.remove(at);Some(targets)
                    }else{None};rows.push((source.to_owned(),next));
                }
                drop(edges);drop(counts);drop(heads);drop(records);drop(payloads);
                let mut edges=tx.open_table(EDGES).map_err(error)?;
                for (source,next) in rows{
                    if let Some(targets)=next{if targets.is_empty(){edges.remove(source.as_str()).map_err(error)?;}else{let wire=encode_record(&serde_json::to_vec(&targets).map_err(error)?);edges.insert(source.as_str(),wire.as_slice()).map_err(error)?;}stats.migrated_sources+=1;}
                    state.compact_cursor=Some(source);stats.scanned+=1;
                }
                if exhausted{state.implicit=true;state.compact_cursor=None;}
            }else{
                let mut removals=Vec::new();let mut bytes=0usize;let mut exhausted=true;
                let protected=tx.open_table(PROTECTED).map_err(error)?;let pages=tx.open_table(PAGES).map_err(error)?;let counts=tx.open_table(COUNTS).map_err(error)?;
                for row in pages.range(state.sweep.as_deref().unwrap_or("")..).map_err(error)?{
                    let (key,size)=row.map_err(error)?;let key=key.value();if state.sweep.as_deref()==Some(key){continue;}
                    if cancel.is_some_and(|c|c.load(Ordering::Relaxed)){return Err(io::Error::new(io::ErrorKind::Interrupted,"dependency GC cancelled"));}
                    if stats.scanned==max_rows{exhausted=false;break;}
                    let refs=counts.get(key).map_err(error)?.map_or(0,|v|v.value());let size=usize::try_from(size.value()).map_err(error)?;
                    let namespace=decode_key(key)?.namespace;
                    if refs==0&&protected.get(namespace.as_str()).map_err(error)?.is_none()&&size<=max_bytes.saturating_sub(bytes){bytes+=size;removals.push((key.to_owned(),size));}
                    state.sweep=Some(key.to_owned());stats.scanned+=1;
                }drop(pages);drop(counts);drop(protected);
                let gc=payload_gc::load(&tx)?;let mut payload_counts=tx.open_table(payload_gc::COUNTS).map_err(error)?;
                let mut heads=tx.open_table(HEADS).map_err(error)?;let mut records=tx.open_table(RECORDS).map_err(error)?;let mut pages=tx.open_table(PAGES).map_err(error)?;
                let mut edges=tx.open_table(EDGES).map_err(error)?;let mut counts=tx.open_table(COUNTS).map_err(error)?;
                for (key,size) in removals{
                    // A page can also be an explicit dependency source.
                    replace(&mut edges,&mut counts,&key,&[],true)?;
                    let old=heads.get(key.as_str()).map_err(error)?.map(|h|immutable_records::decode_head(h.value()).map(|h|h.0)).transpose()?;
                    payload_gc::replace(&mut payload_counts,&gc,&key,old.as_deref(),None)?;
                    heads.remove(key.as_str()).map_err(error)?;records.remove(key.as_str()).map_err(error)?;pages.remove(key.as_str()).map_err(error)?;
                    stats.pages_deleted+=1;stats.reclaimed_bytes+=size;
                }if exhausted{state.sweep=None;}
            }
            stats.migration_complete=state.phase==2&&state.implicit;save(&tx,&state)?;tx.commit().map_err(error)?;Ok(stats)
        })
    }
}
