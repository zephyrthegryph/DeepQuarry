//! Disk-composable declaration allocation snapshots. Artifacts are primary;
//! decoded skeletons are an optional bounded acceleration layer.
use super::*;
use std::io::{self, Read, Write};
const CHUNK: usize = 4 * 1024 * 1024;
const MAX_COMPONENT: usize = 512 * 1024 * 1024;
const MAX_ITEMS: usize = 2_000_000;
const NAMESPACE: &str = "declaration-snapshot-fragments-v5";
const MANIFESTS: &str = "declaration-snapshot-manifest-v5";
#[derive(Serialize, Deserialize)]
struct Manifest {
    image: Vec<String>, strings: Vec<String>, proc_paths: Vec<String>, class_paths: Vec<String>,
    pending: Vec<Vec<String>>,
    #[serde(default)] pending_roster:Option<Vec<String>>,
    dynamic: Vec<Vec<String>>, initializer_globals: Vec<String>,
    initializers:Vec<Vec<String>>, modified_initializers:Vec<Vec<String>>,
    global_proc_ids: Vec<String>, shared: Vec<String>, invocations: Vec<Vec<String>>,
    #[serde(default)] invocation_directory:Option<String>,
    #[serde(default)] owner_bindings:Option<String>,
    #[serde(default)] source_backed_initializers:bool,
}
/// Physical assignment rows refer to a canonical symbolic path directory.
/// The directory is a representation of the current producer output, not a
/// lookup cache or a semantic admission proof. Repeated owner paths are never
/// encoded once per invocation or hydrated as independent String allocations.
#[derive(Serialize,Deserialize)]
struct PendingRoster {
    version:u32,
    paths:Vec<Arc<str>>,
    rows:Vec<(u32,Option<u32>,bool)>,
}
impl PendingRoster {
    fn capture(rows:&[OwnedPendingProc])->Option<Self> {
        if rows.len()>MAX_ITEMS{return None;}
        let names:BTreeSet<_>=rows.iter().map(|row|Arc::clone(&row.owner_path)).collect();
        // Temporary index/row metadata is bounded independently of serialized
        // text; handles borrow the already charged producer path backing.
        if names.len()>MAX_ITEMS||names.len().saturating_mul(80)
            .saturating_add(rows.len().saturating_mul(24))>16*1024*1024{return None;}
        let paths:Vec<_>=names.into_iter().collect();
        let mut ordered=Vec::with_capacity(rows.len());
        for row in rows {
            let at=paths.binary_search_by(|path|path.as_ref().cmp(row.owner_path.as_ref())).ok()?;
            ordered.push((u32::try_from(at).ok()?,row.owner,row.verb));
        }
        Some(Self{version:1,paths,rows:ordered})
    }
    fn restore(self)->Option<Vec<OwnedPendingProc>> {
        if self.version!=1||self.paths.len()>MAX_ITEMS||self.rows.len()>MAX_ITEMS
            ||self.paths.len().saturating_mul(80).saturating_add(self.rows.len().saturating_mul(24))>16*1024*1024
            ||self.paths.windows(2).any(|pair|pair[0]>=pair[1]){return None;}
        self.rows.into_iter().map(|(at,owner,verb)|Some(OwnedPendingProc {
            owner,verb,owner_path:Arc::clone(self.paths.get(at as usize)?),
        })).collect()
    }
}
struct Writes { store:Store, pending:Vec<Change>, bytes:usize, written:usize }
impl Writes {
    fn enqueue(&mut self,key:String,encoded:Vec<u8>)->io::Result<()> {
        self.enqueue_key(Key::new(NAMESPACE,key),encoded)
    }
    fn enqueue_key(&mut self,key:Key,encoded:Vec<u8>)->io::Result<()> {
        if self.bytes.saturating_add(encoded.len())>16*1024*1024 {self.flush()?;}
        self.bytes+=encoded.len();self.written+=encoded.len();self.pending.push(Change::Put(key,encoded));Ok(())
    }
    fn flush(&mut self)->io::Result<()> {
        if self.pending.is_empty() {return Ok(());}
        self.store.commit(&[],&self.pending,None)?;self.pending.clear();self.bytes=0;Ok(())
    }
}
struct FragmentWriter<'a> { writes: &'a mut Writes, current: Vec<u8>, keys: Vec<String>, total: usize }
impl FragmentWriter<'_> {
    fn flush_fragment(&mut self) -> io::Result<()> {
        if self.current.is_empty() { return Ok(()); }
        let key = format!("{:x}", Sha256::digest(&self.current));
        let encoded = lz4_flex::compress_prepend_size(&self.current);
        self.writes.enqueue(key.clone(),encoded)?;
        self.keys.push(key); self.current.clear(); Ok(())
    }
}
impl Write for FragmentWriter<'_> {
    fn write(&mut self, mut bytes: &[u8]) -> io::Result<usize> {
        let count = bytes.len();
        self.total = self.total.checked_add(count).ok_or_else(||io::Error::new(io::ErrorKind::InvalidData,"snapshot size overflow"))?;
        if self.total > MAX_COMPONENT { return Err(io::Error::new(io::ErrorKind::InvalidData,"snapshot component limit")); }
        while !bytes.is_empty() {
            let size = bytes.len().min(CHUNK-self.current.len());
            self.current.extend_from_slice(&bytes[..size]); bytes=&bytes[size..];
            if self.current.len()==CHUNK {self.flush_fragment()?;}
        }
        Ok(count)
    }
    fn flush(&mut self)->io::Result<()> {self.flush_fragment()}
}
fn put<T:Serialize + ?Sized>(writes:&mut Writes,value:&T)->Option<Vec<String>> {
    let mut writer=FragmentWriter {writes,current:Vec::with_capacity(CHUNK),keys:Vec::new(),total:0};
    rmp_serde::encode::write_named(&mut writer,value).ok()?; writer.flush_fragment().ok()?; Some(writer.keys)
}
const MIN_GROUP_ROWS:usize=64;
const MAX_GROUP_ROWS:usize=1024;
/// Structural anchors choose transport boundaries only. Exact serialized row
/// payloads and current physical binding proofs still govern all cache reuse.
fn structural_groups<T>(rows:&[T],mut anchor:impl FnMut(&T)->Option<[u8;32]>)->Option<Vec<&[T]>>{
 if rows.len()>MAX_ITEMS{return None;}
 let mut result=Vec::new();let mut first=0;
 for(ordinal,row)in rows.iter().enumerate(){
  let count=ordinal+1-first;
  if count<MIN_GROUP_ROWS{continue;}
  let identity=anchor(row)?;
  if crate::content_hash::ordered_anchor_boundary(count,MIN_GROUP_ROWS,MAX_GROUP_ROWS,&identity){result.push(&rows[first..ordinal+1]);first=ordinal+1;}
 }
 if first<rows.len(){result.push(&rows[first..]);}
 Some(result)
}
fn put_rows<T:Serialize>(writes:&mut Writes,rows:&[T],anchor:impl FnMut(&T)->Option<[u8;32]>)->Option<Vec<Vec<String>>> {
 structural_groups(rows,anchor)?.into_iter().map(|rows|put(writes,rows)).collect()
}
/// A row-group identity uses already-derived semantic invocation identities
/// plus the current physical static slots and metadata. Stable groups compose
/// their disk fragments directly without serializing their decoded plans again.
fn put_invocations(writes:&mut Writes,rows:&[InvocationPlan])->Option<Vec<Vec<String>>> {
    const GROUPS:&str="declaration-invocation-groups-v3";
    let groups=structural_groups(rows,|row|crate::content_hash::compact(b"snapshot-invocation-anchor-v1",&row.path))?;
    let keys:Vec<_>=groups.iter().map(|rows| {
        let mut hash=Sha256::new();hash.update(env!("DM_EMISSION_FINGERPRINT"));
        for row in *rows {
            hash.update((row.path.len() as u64).to_le_bytes());hash.update(row.path.as_bytes());hash.update(row.frame_digest.as_bytes());
            hash.update(serde_json::to_vec(&row.metadata).ok()?);
            // Current authored projection includes body/source query provenance
            // not necessarily present in the lowering frame digest. Preserve it
            // in this physical result key rather than replaying an old sidecar.
            hash.update(serde_json::to_vec(&row.authored_header).ok()?);
            hash.update(serde_json::to_vec(&row.authored_receipt).ok()?);
            hash.update(row.declaration_identity.as_bytes());hash.update(row.inherited_identity.as_bytes());
            hash.update((row.static_ids.len() as u64).to_le_bytes());
            let ordered:BTreeMap<_,_>=row.static_ids.iter().collect();
            for (name,id) in ordered {hash.update((name.len() as u64).to_le_bytes());hash.update(name.as_bytes());hash.update(id.to_le_bytes());}
        }
        Some(Key::new(GROUPS,format!("{:x}",hash.finalize())))
    }).collect::<Option<Vec<_>>>()?;
    let mut known=BTreeMap::new();
    for batch in keys.chunks(128) {
        if let Ok(read)=writes.store.read_many_bounded(batch,256*1024,8*1024*1024,None) {
            for (key,bytes) in batch.iter().zip(read.values) {
                if let Some(bytes)=bytes {
                    if let Ok(fragments)=serde_json::from_slice::<Vec<String>>(&bytes) {
                        if !fragments.is_empty()&&fragments.len()<=MAX_COMPONENT/CHUNK+1 {known.insert(key.name.clone(),fragments);}
                    }
                }
            }
        }
    }
    let mut result=Vec::with_capacity(groups.len());let mut reused=0;
    for (rows,key) in groups.into_iter().zip(keys) {
        if let Some(fragments)=known.remove(&key.name) {result.push(fragments);reused+=1;continue;}
        let fragments=put(writes,rows)?;
        writes.enqueue_key(key,serde_json::to_vec(&fragments).ok()?).ok()?;
        result.push(fragments);
    }
    if std::env::var_os("DM_BUILD_TRACE").is_some() {eprintln!("DM_BUILD_TRACE declaration invocation groups: {reused} reused, {} encoded",result.len()-reused);}
    Some(result)
}
struct FragmentReader<'a> { store:&'a Store, records:Option<&'a BTreeMap<String,Vec<u8>>>, keys:&'a [String], next:usize, bytes:Vec<u8>, position:usize, total:usize }
impl Read for FragmentReader<'_> {
    fn read(&mut self, output:&mut [u8])->io::Result<usize> {
        if output.is_empty() {return Ok(0);}
        if self.position==self.bytes.len() {
            let Some(key)=self.keys.get(self.next) else {return Ok(0)};
            let loaded;
            let bytes=if let Some(records)=self.records {
                records.get(key).map(Vec::as_slice)
            } else {
                loaded=self.store.read_many_bounded(&[Key::new(NAMESPACE,key)],CHUNK+64*1024,CHUNK+64*1024,None)?;
                loaded.values.first().and_then(Option::as_deref)
            }.ok_or_else(||io::Error::new(io::ErrorKind::NotFound,"snapshot fragment missing"))?;
            if bytes.len()<4 {return Err(io::Error::new(io::ErrorKind::InvalidData,"snapshot fragment header"));}
            let size=u32::from_le_bytes(bytes[..4].try_into().unwrap()) as usize;
            if size==0||size>CHUNK {return Err(io::Error::new(io::ErrorKind::InvalidData,"snapshot fragment size"));}
            self.total=self.total.saturating_add(size);
            if self.total>MAX_COMPONENT {return Err(io::Error::new(io::ErrorKind::InvalidData,"snapshot component size"));}
            self.bytes=lz4_flex::decompress_size_prepended(bytes).map_err(|error|io::Error::new(io::ErrorKind::InvalidData,error.to_string()))?;
            if format!("{:x}",Sha256::digest(&self.bytes))!=*key {return Err(io::Error::new(io::ErrorKind::InvalidData,"snapshot fragment identity"));}
            self.position=0;self.next+=1;
        }
        let size=output.len().min(self.bytes.len()-self.position);
        output[..size].copy_from_slice(&self.bytes[self.position..self.position+size]);self.position+=size;Ok(size)
    }
}
fn get<T:serde::de::DeserializeOwned>(store:&Store,keys:&[String])->Option<T> {
    let records=read_fragments(store,keys);
    get_from(store,keys,records.as_ref())
}
fn read_fragments(store:&Store,keys:&[String])->Option<BTreeMap<String,Vec<u8>>> {
    let keys:Vec<_>=keys.iter().map(|key|Key::new(NAMESPACE,key)).collect();
    let read=store.read_grouped_bounded(&keys,16,CHUNK+64*1024,64*1024*1024,64*1024*1024,None).ok()?;
    keys.into_iter().zip(read.values).map(|(key,bytes)|Some((key.name,bytes?))).collect()
}
fn get_from<T:serde::de::DeserializeOwned>(store:&Store,keys:&[String],records:Option<&BTreeMap<String,Vec<u8>>>)->Option<T> {
    if keys.is_empty()||keys.len()>MAX_COMPONENT/CHUNK+1 {return None;}
    let reader=FragmentReader {store,records,keys,next:0,bytes:Vec::new(),position:0,total:0};
    rmp_serde::from_read(std::io::BufReader::with_capacity(64*1024,reader)).ok()
}
fn get_rows<T:serde::de::DeserializeOwned>(store:&Store,groups:&[Vec<String>])->Option<Vec<T>> {
    if groups.len()>MAX_ITEMS/MIN_GROUP_ROWS+1 {return None;}
    let mut result=Vec::new();
    for groups in groups.chunks(64) {
        let keys:Vec<_>=groups.iter().flatten().cloned().collect();
        let records=read_fragments(store,&keys);
        for keys in groups {
        let mut rows:Vec<T>=get_from(store,keys,records.as_ref())?;
        if rows.len()>1024||result.len().saturating_add(rows.len())>MAX_ITEMS {return None;}
        result.append(&mut rows);
        }
    }
    Some(result)
}
pub(super) fn store(root:&Path,key:&str,value:&mut FrozenSkeleton,bindings:&OwnerBindingQueries)->Option<()> {
    let started=std::time::Instant::now();
    let store=Store::open(root.join("declaration-fragments.redb")).ok()?;
    let binding_descriptor=match bindings.publish_descriptor(){Ok(descriptor)=>descriptor,Err(error)=>{if std::env::var_os("DM_BUILD_TRACE").is_some(){eprintln!("DM_BUILD_TRACE owner binding descriptor fallback: {error}");}None}};
    let mut writes=Writes {store,pending:Vec::new(),bytes:0,written:0};
    let directory=match value.publish_invocations(root,key) {Ok(directory)=>Some(Arc::new(directory)),Err(error)=>{if std::env::var_os("DM_BUILD_TRACE").is_some(){eprintln!("DM_BUILD_TRACE addressed invocation publication fallback: {error}");}None}};
    let mut image=value.image.snapshot().ok()?.export_snapshot().ok()?;
    let string_stage=match image.address_strings(&writes.store){Ok(stage)=>Some(stage),Err(error)if error.kind()==io::ErrorKind::Unsupported=>None,Err(error)=>{if std::env::var_os("DM_BUILD_TRACE").is_some(){eprintln!("DM_BUILD_TRACE string snapshot publication rejected: {error}");}return None;}};
    let string_root=image.string_ownership_key();
    let metadata=&value.metadata;
    // One bounded borrowed physical-to-symbolic projection. Dense class IDs
    // stay in the payload; only symbolic owner/name keys choose boundaries.
    if metadata.class_paths.len()>100000{return None;}
    let mut owners=HashMap::<u32,&str>::with_capacity(metadata.class_paths.len());
    for(path,id)in &metadata.class_paths{owners.entry(*id).and_modify(|old|{if path.as_str()<*old{*old=path.as_str();}}).or_insert(path.as_str());}
    let owner_account=Arc::new(dm_output::retained_memory::AllocationAccount::default());
    let _owner_reservation=owner_account.reserve(owners.capacity()*(std::mem::size_of::<(u32,&str)>()+16)+64);

    if let Some(source)=&metadata.shared.lazy_owners.resolver{
        // A skipped resolver must never be serialized as an empty eager model.
        if binding_descriptor.as_deref()!=Some(source.identity()){return None;}
    }
    let mut shared_overlay=binding_descriptor.as_ref().map(|_|owner_binding_queries::snapshot::global_overlay(&metadata.shared));
    let manifest=Manifest {
        source_backed_initializers:metadata.source_backed_initializers,
        image:put(&mut writes,&image)?, strings:put(&mut writes,&metadata.strings)?,
        proc_paths:put(&mut writes,&metadata.proc_paths)?, class_paths:put(&mut writes,&metadata.class_paths)?,
        pending:Vec::new(),pending_roster:Some(put(&mut writes,&PendingRoster::capture(&metadata.pending)?)?), dynamic:put_rows(&mut writes,&metadata.dynamic,|row|crate::content_hash::compact(b"snapshot-dynamic-anchor-v1",&(row.owner.and_then(|id|owners.get(&id).copied()),&row.name)))?,
        initializers:put_rows(&mut writes,&metadata.initializers,|row|crate::content_hash::compact(b"snapshot-initializer-anchor-v1",&row.key.path))?,modified_initializers:put_rows(&mut writes,&metadata.modified_initializers,|row|crate::content_hash::compact(b"snapshot-initializer-anchor-v1",&row.key.path))?,
        initializer_globals:put(&mut writes,&metadata.initializer_globals)?,global_proc_ids:put(&mut writes,&metadata.global_proc_ids)?,
        shared:if let Some(overlay)=&shared_overlay{put(&mut writes,overlay)?}else{put(&mut writes,&metadata.shared)?},owner_bindings:binding_descriptor.clone(),invocations:if directory.is_some(){Vec::new()}else{put_invocations(&mut writes,&metadata.invocations)?},invocation_directory:directory.as_ref().map(|directory|directory.identity().to_owned()),
    };
    let bytes=serde_json::to_vec(&manifest).ok()?;
    let binding_identity:[u8;32]=Sha256::digest(&bytes).into();
    writes.flush().ok()?;
    // New manifests, their fragments and query descriptor roots live in one
    // transactional Store. Hierarchical edges bound fanout without cross-file
    // ownership assumptions. Legacy skeleton.redb remains read-only fallback.
    let packed=dm_store::PackedRecords::new(writes.store.clone(),"declaration-snapshot-manifest-v6").ok()?;
    let mut children:Vec<Key>=[&manifest.image,&manifest.strings,&manifest.proc_paths,&manifest.class_paths,&manifest.initializer_globals,&manifest.global_proc_ids,&manifest.shared].into_iter().flatten().map(|name|Key::new(NAMESPACE,name)).collect();
    if let Some(root)=string_root{children.push(root);}
    if metadata.source_backed_initializers{
        children.extend(metadata.initializers.iter().chain(&metadata.modified_initializers)
            .map(|recipe|Key::new(recipe.source.namespace(),&recipe.source.digest)));
    }
    if let Some(keys)=&manifest.pending_roster{children.extend(keys.iter().map(|name|Key::new(NAMESPACE,name)));}
    for groups in [&manifest.pending,&manifest.dynamic,&manifest.initializers,&manifest.modified_initializers,&manifest.invocations]{children.extend(groups.iter().flatten().map(|name|Key::new(NAMESPACE,name)));}
    if let Some(identity)=&binding_descriptor{children.push(owner_binding_queries::snapshot::locator(writes.store.clone(),identity).ok()?);}
    if let Some(directory)=&directory{children.push(directory.ownership_key(root).ok()?);}
    children.sort();children.dedup();let mut roots=Vec::new();
    for chunk in children.chunks(512){
        let payload=serde_json::to_vec(chunk).ok()?;
        let name=format!("owned:{:x}",Sha256::digest(&payload));
        let edges=BTreeMap::from([(packed.locator_key(&name),chunk.to_vec())]);
        if packed.write_many_with_external_dependencies(&[(name.clone(),payload)],&edges,None).ok()?!=dm_store::Commit::Applied{return None;}
        roots.push(packed.locator_key(&name));
    }
    if roots.len()>512{return None;}
    let name=format!("manifest:{key}");let edges=BTreeMap::from([(packed.locator_key(&name),roots)]);
    if packed.write_many_with_external_dependencies(&[(name.clone(),bytes)],&edges,None).ok()?!=dm_store::Commit::Applied{return None;}
    value.manifest_pin=Some(packed.pin(&name,None).ok()??);
    if let Some(stage)=string_stage{stage.mark_complete_packed_members(None).ok()?;drop(stage);}
    // The complete pinned manifest now owns every raw initializer body. On a
    // failed snapshot store, these temporary source leases stay with the eager
    // frozen value instead, so its later source demand remains protected.
    value.source_pins.clear();
    // Current-generation consumers use the same durable guards as cold-start
    // consumers. Publication failure leaves the original eager model intact.
    if let (Some(mut overlay),Some(identity))=(shared_overlay.take(),binding_descriptor.as_ref()){
        if let Ok(resolver)=owner_binding_queries::snapshot::open(writes.store.clone(),identity){overlay.lazy_owners=dm_codegen_byond::LazyOwnerBindings::new(resolver);value.metadata.shared=Arc::new(overlay);value.refresh_resident_charge();}
    }
    let _=value.binding_artifact_identity.set(binding_identity);
    if let Some(directory)=directory {value.invocation_directory=Some(directory);value.metadata.invocations=Vec::new();value.metadata.invocation_groups=Vec::new();value.refresh_resident_charge();}
    if std::env::var_os("DM_BUILD_TRACE").is_some() {eprintln!("DM_BUILD_TRACE declaration snapshot persisted {} bytes in {:.3}s",writes.written,started.elapsed().as_secs_f64());}
    Some(())
}
pub(super) fn load(root:&Path,key:&str,code_store:Arc<dm_output::wire_image::CodeObjectStore>)->Option<FrozenSkeleton> {
    let started=std::time::Instant::now();
    let current=Store::open(root.join("declaration-fragments.redb")).ok()?;
    let packed=dm_store::PackedRecords::new(current.clone(),"declaration-snapshot-manifest-v6").ok()?;
    let name=format!("manifest:{key}");
    let manifest_pin=packed.pin(&name,None).ok()?;
    let rows=packed.read_many(&[name],2*1024*1024,2*1024*1024,None).ok()?;
    let (store,manifest_bytes)=if let Some(bytes)=rows.into_iter().next().flatten(){if manifest_pin.is_none(){return None;}(current,bytes)}else{
        if manifest_pin.is_some(){return None;}
        let legacy=Store::open(root.join("skeleton.redb")).ok()?;
        let mut rows=legacy.read_many_bounded(&[Key::new(MANIFESTS,key)],2*1024*1024,2*1024*1024,None).ok()?.values;
        (legacy,rows.pop()??)
    };
    let manifest_bytes=manifest_bytes.as_slice();
    let binding_identity:[u8;32]=Sha256::digest(manifest_bytes).into();
    let manifest:Manifest=serde_json::from_slice(manifest_bytes).ok()?;
    let image=dm_output::wire_image::WireImageBuilder::restore_snapshot_addressed(get(&store,&manifest.image)?,code_store,&store).ok()?;
    let metadata=SkeletonMetadata {
        source_backed_initializers:manifest.source_backed_initializers,
        strings:get(&store,&manifest.strings)?,proc_paths:get(&store,&manifest.proc_paths)?,class_paths:get(&store,&manifest.class_paths)?,
        pending:if let Some(keys)=&manifest.pending_roster{get::<PendingRoster>(&store,keys)?.restore()?}else{
            // Legacy row payloads deserialize to Arc paths; normalize their
            // ownership before retaining this current producer projection.
            let mut rows:Vec<OwnedPendingProc>=get_rows(&store,&manifest.pending)?;
            let mut paths=BTreeMap::<Arc<str>,Arc<str>>::new();
            for row in &mut rows{row.owner_path=Arc::clone(paths.entry(Arc::clone(&row.owner_path)).or_insert_with(||Arc::clone(&row.owner_path)));}
            rows
        },dynamic:get_rows(&store,&manifest.dynamic)?,
        initializers:get_rows(&store,&manifest.initializers)?,modified_initializers:get_rows(&store,&manifest.modified_initializers)?,
        initializer_globals:get(&store,&manifest.initializer_globals)?,global_proc_ids:get(&store,&manifest.global_proc_ids)?,
        shared:if let Some(identity)=&manifest.owner_bindings{{let mut overlay:SharedLowerBindings=get(&store,&manifest.shared)?;if overlay.member_global_oracle.is_none(){return None;}overlay.lazy_owners=dm_codegen_byond::LazyOwnerBindings::new(owner_binding_queries::snapshot::open(store.clone(),identity).ok()?);Arc::new(overlay)}}else{get(&store,&manifest.shared)?},invocations:get_rows(&store,&manifest.invocations)?,invocation_groups:Vec::new(),
    };
    if std::env::var_os("DM_BUILD_TRACE").is_some() {
        let fragments=manifest.pending_roster.as_ref().map_or(0,Vec::len)+manifest.image.len()+manifest.strings.len()+manifest.proc_paths.len()+manifest.class_paths.len()+manifest.pending.iter().map(Vec::len).sum::<usize>()+manifest.dynamic.iter().map(Vec::len).sum::<usize>()+manifest.initializer_globals.len()+manifest.global_proc_ids.len()+manifest.shared.len()+manifest.invocations.iter().map(Vec::len).sum::<usize>();
        eprintln!("DM_BUILD_TRACE declaration snapshot restored {fragments} binary fragments in {:.3}s",started.elapsed().as_secs_f64());
    }
    let mut frozen=FrozenSkeleton::new(image,metadata);
    frozen.manifest_pin=manifest_pin;
    if let Some(identity)=&manifest.invocation_directory {
        let directory=InvocationDirectory::open(root,identity).ok()??;
        if directory.len()!=frozen.metadata.pending.len(){return None;}
        frozen.invocation_directory=Some(Arc::new(directory));
    }
    let _=frozen.binding_artifact_identity.set(binding_identity);
    Some(frozen)
}
