//! Immutable declaration templates and exact inherited metadata queries.
//! Physical allocation is deliberately outside this semantic database.
use super::*;
#[path="invocation_group_source.rs"]
pub(crate) mod invocation_group_source;
pub(crate) use invocation_group_source::Projection as InvocationProjection;
pub(crate) enum InvocationGroupRows {Addressed(invocation_group_source::Rows),Legacy(Vec<Arc<InvocationTemplate>>)}
impl InvocationGroupRows {
 pub(crate) fn len(&self)->usize{match self{Self::Addressed(rows)=>rows.len(),Self::Legacy(rows)=>rows.len()}}
 pub(crate) fn row(&self,index:usize)->Result<InvocationPlan,String>{match self{Self::Addressed(rows)=>rows.row(index),Self::Legacy(rows)=>{let template=rows.get(index).ok_or("legacy invocation group ordinal")?.clone();Ok(InvocationPlan{template:template.into(),authored_header:None,authored_receipt:None,static_ids:HashMap::new()})}}}
}
use crate::frontend::OutlineSession;
use std::collections::VecDeque;

type Named = (String, String, bool);
#[derive(Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
enum MetadataRead { Parent(String), Declaration(Named), Native(Named), Resolved(Named) }
#[derive(Clone, Serialize, Deserialize)]
struct MetadataRecord {
    reads: Vec<(MetadataRead, String)>,
    parent_identity: String,
    value: Option<Arc<ProcMetadata>>,
    identity: String,
    semantic_identity:String,
}
#[path="invocation_metadata_source.rs"]
mod metadata_source;
struct Declaration<'a> { item: &'a Item, ordinal:usize, source_offset:usize, requires_recipe:bool }
/// Source-order publication overlays the frozen declaration index. A previously
/// published override has the same precedence as the original ordered resolver.
pub(crate) struct MetadataContext<'a,'debug> {
    source_debug:Option<&'debug crate::source_debug::SourceDebugIndex<'debug>>,
    native_source: metadata_source::Source,
    source_error:std::cell::RefCell<Option<String>>,
    declarations: HashMap<Named, Declaration<'a>>,
    authored:&'a AuthoredHeaders,authored_ordinals:HashMap<usize,usize>,
    observations: HashMap<MetadataRead, String>,
    current: HashMap<Named, Arc<MetadataRecord>>,
    published: HashMap<Named, Arc<MetadataRecord>>,
    dependents: HashMap<Named, HashSet<Named>>,
    generation:u64,
    default_metadata:Arc<ProcMetadata>,
    default_identity:String,
    default_semantic_identity:String,
    absent_identity:String,
    program:Option<Vec<MetadataEvent>>,
}
impl<'a,'debug> MetadataContext<'a,'debug> {
    pub(crate) fn new(dmb:&dm_output::wire_image::WireImageBuilder,class_paths:&ClassPaths,pending:&[PendingProc<'a>],source_debug:Option<&'debug crate::source_debug::SourceDebugIndex<'debug>>,_queries:&mut InvocationQueries,_fragments:Option<&[(usize,Arc<dm_syntax::AstFile>)]>,authored:&'a AuthoredHeaders)->Result<Self,String> {
        let native_source=metadata_source::Source::new(dmb.snapshot().map_err(|e|e.to_string())?,class_paths.clone());
        if authored.len()!=pending.len(){return Err("authored metadata input extent mismatch".into());}
        let mut declarations=HashMap::new();let mut authored_ordinals=HashMap::new();
        for (ordinal,proc) in pending.iter().enumerate() {
            let fact=authored.rows.fact(ordinal)?;let requires_recipe=fact.requires_recipe;
            if fact.owner!=proc.owner_path||fact.verb!=proc.verb{return Err("authored metadata current context mismatch".into());}
            let name=fact.name();
            authored_ordinals.insert(proc.item as *const Item as usize,ordinal);
            if proc.owner.is_none(){continue;}
            declarations.insert((proc.owner_path.clone(),name.to_owned(),proc.verb),Declaration {item:proc.item,ordinal,source_offset:proc.source_offset,requires_recipe});
        }
        let default_metadata=Arc::new(proc_metadata(&[],None)?.0);
        let default_identity=crate::lower_cache::shared_binding_fingerprint(default_metadata.as_ref());
        let default_semantic_identity=crate::lower_cache::shared_binding_fingerprint(&Some(default_metadata.as_ref()));
        let absent_identity=crate::lower_cache::shared_binding_fingerprint(&Option::<&ProcMetadata>::None);
        static NEXT_MODEL:std::sync::atomic::AtomicU64=std::sync::atomic::AtomicU64::new(1);
        let generation=NEXT_MODEL.fetch_add(1,std::sync::atomic::Ordering::Relaxed);
        Ok(Self {source_debug,native_source,source_error:Default::default(),declarations,authored,authored_ordinals,observations:HashMap::new(),current:HashMap::new(),published:HashMap::new(),dependents:HashMap::new(),generation,default_metadata,default_identity,default_semantic_identity,absent_identity,program:None})
    }
    pub(crate) fn check_source(&self)->Result<(),String>{match self.source_error.borrow().as_ref(){Some(error)=>Err(error.clone()),None=>Ok(())}}
    fn parent(&self,owner:&str)->Result<Option<Option<String>>,String>{self.native_source.parent(owner)}
    fn native_value(&self,key:&Named)->Result<Option<Arc<ProcMetadata>>,String>{self.native_source.value(key)}
    fn source_observation(&self,value:Result<String,String>)->String {match value {Ok(value)=>value,Err(error)=>{*self.source_error.borrow_mut()=Some(error);String::new()}}}
    fn observation_epoch(&self,key:&MetadataRead)->(u64,Option<[u8;32]>) {
        // The already authenticated semantic digest versions named outputs.
        // No duplicate project-sized publication/version inventory is needed.
        let version=if let MetadataRead::Resolved(name)=key {
            self.published.get(name).or_else(||self.current.get(name)).and_then(|record|InvocationFragments::digest_bytes(&record.semantic_identity))
        }else{None};
        (self.generation,version)
    }
    pub(crate) fn descriptor(&self,item:&Item)->(String,String) { self.authored.rows.fact(self.authored_ordinals[&(item as *const Item as usize)]).expect("validated authored ordinal").identity() }
    pub(crate) fn descriptor_name(&self,item:&Item)->&str { self.authored.rows.fact(self.authored_ordinals[&(item as *const Item as usize)]).expect("validated authored ordinal").name() }
    pub(crate) fn declaration_identity(&self,item:&Item)->String { self.authored.rows.fact(self.authored_ordinals[&(item as *const Item as usize)]).expect("validated authored ordinal").declaration_text() }
    pub(crate) fn authored_receipt(&self,item:&Item)->Result<AuthoredSourceReceipt,String>{let ordinal=self.authored_ordinals.get(&(item as *const Item as usize)).ok_or("authored metadata item ordinal missing")?;self.authored.source_receipt(*ordinal)}
    pub(crate) fn authored_header(&self,item:&Item)->Result<Arc<AuthoredInvocationHeader>,String>{let ordinal=self.authored_ordinals.get(&(item as *const Item as usize)).ok_or("authored metadata item ordinal missing")?;self.authored.header(*ordinal)}
    fn read(&mut self,key:&MetadataRead)->String {
        if !matches!(key,MetadataRead::Resolved(_)) {if let Some(value)=self.observations.get(key){if let Some(program)=&mut self.program {program.push(MetadataEvent::Observe(key.clone(),value.clone()));}return value.clone();}}
        let value=match key {
            MetadataRead::Parent(owner)=>self.source_observation(self.parent(owner).map(|value|crate::lower_cache::shared_binding_fingerprint(&value.as_ref()))),
            MetadataRead::Declaration(key)=>self.declarations.get(key).map(|d|self.authored.rows.fact(d.ordinal).expect("validated authored ordinal").declaration_text()).unwrap_or_else(||self.absent_identity.clone()),
            MetadataRead::Native(key)=>self.source_observation(self.native_value(key).map(|value|value.as_ref().map_or_else(||self.absent_identity.clone(),|value|crate::lower_cache::shared_binding_fingerprint(&Some(value))))),
            MetadataRead::Resolved(key)=>self.published.get(key).or_else(||self.current.get(key)).map(|record|record.semantic_identity.clone()).unwrap_or_default(),
        };
        if !matches!(key,MetadataRead::Resolved(_)){self.observations.insert(key.clone(),value.clone());}
        if !matches!(key,MetadataRead::Resolved(_)){if let Some(program)=&mut self.program {program.push(MetadataEvent::Observe(key.clone(),value.clone()));}}value
    }
    pub(crate) fn publish(&mut self,owner:&str,name:&str,verb:bool,metadata:&ProcMetadata) {
        let key=(owner.to_owned(),name.to_owned(),verb);
        let semantic_identity=crate::lower_cache::shared_binding_fingerprint(&Some(metadata));
        if let Some(program)=&mut self.program {program.push(MetadataEvent::Publish(key.clone(),semantic_identity.clone()));}
        let value=if semantic_identity==self.default_semantic_identity {Arc::clone(&self.default_metadata)}else{Arc::new(metadata.clone())};
        // Published records are generation-local value overlays, never persisted
        // as proof recipes. Downstream observations consume semantic_identity.
        let record=Arc::new(MetadataRecord {reads:Vec::new(),parent_identity:String::new(),value:Some(value),identity:semantic_identity.clone(),semantic_identity});
        let changed=self.current.get(&key).is_some_and(|old|old.semantic_identity!=record.semantic_identity);
        self.published.insert(key.clone(),record);
        if changed {
            let mut queue=vec![key];let mut seen=HashSet::new();
            while let Some(key)=queue.pop(){if !seen.insert(key.clone()){continue;}
                if let Some(children)=self.dependents.get(&key){queue.extend(children.iter().cloned());}
                if !self.published.contains_key(&key){self.current.remove(&key);}
            }
        }
    }
}
#[derive(Default)]
pub(crate) struct InvocationQueries {
    descriptor_cache:HashMap<usize,DescriptorShard>,descriptor_bytes:usize,
    group_window:HashMap<String,Option<Vec<u8>>>,group_window_bytes:usize,
    templates: HashMap<String, (Arc<InvocationTemplate>,usize)>,
    handles: HashMap<[u8;32], std::sync::Weak<InvocationTemplate>>,
    order: VecDeque<String>, bytes:usize,
    metadata: HashMap<Named, (Arc<MetadataRecord>,usize)>,
    metadata_bytes:usize,
    requested_metadata:HashMap<Named,Arc<MetadataRecord>>,requested_metadata_bytes:usize,
    metadata_negative:HashSet<[u8;32]>,template_negative:HashSet<[u8;32]>,
    validity: ValidityArena,
    store:Option<Store>,
    packed_metadata:Option<dm_store::PackedRecords>,
    source_results:Option<dm_store::QueryResults>,
    source_selectors:Option<dm_store::PackedRecords>,
    source_publisher:Option<dm_store::ScopedRootPublisher>,
    group_sources:Option<invocation_group_source::Publisher>,
    group_source_error:Option<String>,
    source_group_window:Option<invocation_group_source::Window>,
    rejected_source_group:Option<invocation_group_source::Rows>,
    routed_source_candidates:HashMap<String,invocation_group_source::Handle>,
    pending_metadata:Vec<(String,Vec<u8>)>, pending:Vec<Change>, pending_bytes:usize,
    pub hits:usize,pub misses:usize,
    pub metadata_restored:usize,pub metadata_reused:usize,pub metadata_derived:usize,pub metadata_projected:usize,
    pub semantic_groups_reused:usize,pub semantic_groups_derived:usize,pub semantic_groups_rejected:usize,
    pub persistence_batches:usize,pub persistence_seconds:f64,
}
impl InvocationQueries {
    const LIMIT:usize=16*1024*1024;
    const WRITE_BATCH:usize=8*1024*1024;
    fn namespace()->String {format!("invocation-templates-v1-{}",env!("DM_EMISSION_FINGERPRINT"))}
    pub(crate) fn open(root:&Path,scope:&str)->Self {
        let store=Store::open(root.join("declaration-fragments.redb")).ok();
        let packed_metadata=store.clone().and_then(|store|dm_store::PackedRecords::new(store,format!("invocation-metadata-packed-v1-{}",env!("DM_EMISSION_FINGERPRINT"))).ok());
        let source_results=store.clone().and_then(|store|dm_store::QueryResults::new(store,format!("invocation-source-results-v1-{}",env!("DM_EMISSION_FINGERPRINT"))).ok());
        let source_selectors=store.clone().and_then(|store|dm_store::PackedRecords::new(store,format!("invocation-source-inputs-v5-{}",env!("DM_EMISSION_FINGERPRINT"))).ok());
        let (source_publisher,source_publisher_error)=match store.clone(){None=>(None,None),Some(store)=>match dm_store::ScopedRootPublisher::new(store,format!("invocation-source-current-v1-{}",env!("DM_EMISSION_FINGERPRINT")),scope){Ok(source)=>(Some(source),None),Err(error)=>(None,Some(error.to_string()))}};
        let (group_sources,group_source_error)=match store.clone(){None=>(None,None),Some(store)=>match invocation_group_source::Publisher::new(store,scope){Ok(source)=>(Some(source),None),Err(error)=>(None,Some(error.to_string()))}};
        let group_source_error=source_publisher_error.or(group_source_error);
        Self {store,packed_metadata,source_results,source_selectors,source_publisher,group_sources,group_source_error,..Default::default()}
    }
    pub(crate) fn reset_counters(&mut self){self.semantic_groups_reused=0;self.semantic_groups_derived=0;self.semantic_groups_rejected=0;self.hits=0;self.misses=0;self.metadata_restored=0;self.metadata_reused=0;self.metadata_derived=0;self.metadata_projected=0;self.persistence_batches=0;self.persistence_seconds=0.0;}
    pub(crate) fn clear(&mut self){self.source_group_window=None;self.rejected_source_group=None;self.routed_source_candidates.clear();if let Some(packed)=&self.packed_metadata{packed.clear_index_cache();}if let Some(results)=&mut self.source_results{results.clear_index_cache();}if let Some(selectors)=&self.source_selectors{selectors.clear_index_cache();}self.descriptor_cache.clear();self.descriptor_bytes=0;self.group_window.clear();self.group_window_bytes=0;self.templates.clear();self.handles.clear();self.order.clear();self.bytes=0;self.metadata.clear();self.metadata_bytes=0;self.requested_metadata.clear();self.requested_metadata_bytes=0;self.metadata_negative.clear();self.template_negative.clear();self.validity.clear();}
    pub(crate) fn release_decoded(&mut self) {
        self.source_group_window=None;self.rejected_source_group=None;self.routed_source_candidates.clear();self.flush();if let Some(packed)=&self.packed_metadata{packed.clear_index_cache();}if let Some(results)=&mut self.source_results{results.clear_index_cache();}if let Some(selectors)=&self.source_selectors{selectors.clear_index_cache();}self.group_window.clear();self.group_window_bytes=0;self.descriptor_cache.clear();self.descriptor_bytes=0;self.templates.clear();self.order.clear();self.bytes=0;
        self.metadata.clear();self.metadata_bytes=0;self.requested_metadata.clear();self.requested_metadata_bytes=0;self.validity.clear();
        // Weak handles continue selecting templates retained by frozen plans.
    }
    pub(crate) fn resident_bytes(&self)->usize {let mut sources=HashSet::new();let mut stages=HashSet::new();let routed=self.routed_source_candidates.iter().map(|(key,handle)|key.capacity()+128+if sources.insert(Arc::as_ptr(&handle.source)as usize){handle.source.retained_bytes(&mut stages)}else{0}).sum::<usize>();routed+self.rejected_source_group.as_ref().map_or(0,|rows|rows.source.retained_bytes(&mut HashSet::new()))+self.group_sources.as_ref().map_or(0,invocation_group_source::Publisher::retained_bytes)+self.source_group_window.as_ref().map_or(0,invocation_group_source::Window::retained_bytes)+self.group_source_error.as_ref().map_or(0,String::capacity)+self.source_publisher.as_ref().map_or(0,dm_store::ScopedRootPublisher::retained_bytes)+self.bytes+self.metadata_bytes+self.pending_bytes+self.descriptor_bytes+self.group_window_bytes+self.packed_metadata.as_ref().map_or(0,dm_store::PackedRecords::retained_index_bytes)+self.source_results.as_ref().map_or(0,dm_store::QueryResults::retained_index_bytes)+self.source_selectors.as_ref().map_or(0,dm_store::PackedRecords::retained_index_bytes)+self.handles.len()*96+self.validity.bytes+self.requested_metadata_bytes+(self.metadata_negative.len()+self.template_negative.len())*48}
    pub(crate) fn flush(&mut self){
        if self.pending.is_empty()&&self.pending_metadata.is_empty(){return;}
        let started=std::time::Instant::now();
        if let Some(packed)=&self.packed_metadata {
            let mut records=std::mem::take(&mut self.pending_metadata);
            for change in std::mem::take(&mut self.pending) {
                if let Change::Put(key,bytes)=change {records.push((format!("template:{}",key.name),bytes));}
            }
            if !records.is_empty(){let _=packed.write_many(&records,None);}
        }else if !self.pending.is_empty(){if let Some(store)=&self.store{let _=store.commit(&[],&self.pending,None);}}
        self.persistence_seconds+=started.elapsed().as_secs_f64();self.persistence_batches+=1;
        self.pending.clear();self.pending_metadata.clear();self.pending_bytes=0;
    }
    pub(crate) fn prefetch(&mut self,keys:&[String]) {
        // Old weak pointers are selectors, never a permanently growing history.
        if self.handles.len()>=72_000 {self.handles.retain(|_,template|template.strong_count()>0);}
        let Some(store)=self.store.clone()else{return;};
        let mut keys:Vec<_>=keys.iter().filter(|key|self.authored_candidate(key).is_none()&&!InvocationFragments::digest_bytes(key).is_some_and(|key|self.template_negative.contains(&key))).map(|key|Key::new(Self::namespace(),key)).collect();
        if let Some(packed)=self.packed_metadata.clone() {
            let mut restored=HashSet::new();
            for chunk in keys.chunks(1024) {
                let names:Vec<_>=chunk.iter().map(|key|format!("template:{}",key.name)).collect();
                read_packed_requested(&packed,&names,&mut |name,bytes| {
                    let key=name.strip_prefix("template:").unwrap_or(name);
                    if let Some(bytes)=bytes {if let Ok(template)=rmp_serde::from_slice::<InvocationTemplate>(&bytes) {if template.declaration_identity==key {self.admit(Arc::new(template),bytes.len());restored.insert(key.to_owned());}}}
                });
            }
            keys.retain(|key|!restored.contains(&key.name));
        }
        default_plans::read_stage_batch(&store,&keys,1024*1024,8*1024*1024,&mut |key,bytes| {
            if let Some(bytes)=bytes {if let Ok(template)=rmp_serde::from_slice::<InvocationTemplate>(&bytes) {if template.declaration_identity==key.name {self.admit(Arc::new(template),bytes.len());}}}
            else if self.template_negative.len()<72_000 {if let Some(digest)=InvocationFragments::digest_bytes(&key.name){self.template_negative.insert(digest);}}
        });
    }

    fn metadata_namespace()->String {format!("invocation-metadata-v2-{}",env!("DM_EMISSION_FINGERPRINT"))}
    fn metadata_addresses()->String {format!("invocation-metadata-addresses-v2-{}",env!("DM_EMISSION_FINGERPRINT"))}
    /// Hydrate only named parent queries requested by this ordered window. Both
    /// locator and immutable record reads are grouped; no namespace scans or
    /// per-ancestor database opens occur during semantic resolution.
    pub(crate) fn prefetch_metadata(&mut self,context:&MetadataContext,roots:&[(Option<&str>,&str,bool)]) {
        self.requested_metadata.clear();self.requested_metadata_bytes=0;
        let Some(store)=self.store.clone()else{return;};
        let mut requested=BTreeMap::new();
        for (owner,name,verb) in roots {
            let Some(owner)=owner else {continue;};
            let mut parent=match context.parent(owner){Ok(value)=>value.flatten(),Err(error)=>{*context.source_error.borrow_mut()=Some(error);return;}};let mut visited=HashSet::new();
            while let Some(owner)=parent {
                if !visited.insert(owner.clone()){break;}
                let query=(owner.clone(),(*name).to_owned(),*verb);
                if context.current.contains_key(&query)||context.published.contains_key(&query){break;}
                if context.declarations.get(&query).is_some_and(|declaration|declaration.requires_recipe)&&!self.metadata.contains_key(&query) {
                    let address=crate::lower_cache::shared_binding_fingerprint(&query);
                    if !InvocationFragments::digest_bytes(&address).is_some_and(|key|self.metadata_negative.contains(&key)) {
                        requested.insert(address,query.clone());
                    }
                }
                if !context.declarations.contains_key(&query)&&match context.native_value(&query){Ok(value)=>value.is_some(),Err(error)=>{*context.source_error.borrow_mut()=Some(error);return;}}{break;}
                parent=match context.parent(&owner){Ok(value)=>value.flatten(),Err(error)=>{*context.source_error.borrow_mut()=Some(error);return;}};
            }
        }
        if let Some(packed)=self.packed_metadata.clone() {
            let addresses:Vec<_>=requested.keys().cloned().collect();
            for chunk in addresses.chunks(1024) {
                read_packed_requested(&packed,chunk,&mut |address,bytes| {
                    if let Some(bytes)=bytes {
                        if let Some(query)=requested.get(address) {
                            if let Some(record)=decode_metadata_record(&bytes,query) {
                                let charge=bytes.len().saturating_mul(3)+192;
                                if self.requested_metadata_bytes+charge<=Self::LIMIT {
                                    self.requested_metadata_bytes+=charge;self.metadata_restored+=1;
                                    self.requested_metadata.insert(query.clone(),Arc::new(record));
                                    requested.remove(address);
                                }
                            }
                        }
                    }
                });
            }
        }
        let addresses:Vec<_>=requested.keys().map(|key|Key::new(Self::metadata_addresses(),key)).collect();
        let mut records=BTreeMap::new();
        default_plans::read_stage_batch(&store,&addresses,128,1024*1024,&mut |key,bytes| {
            if let Some(identity)=bytes.and_then(|bytes|String::from_utf8(bytes).ok()).filter(|identity|InvocationFragments::digest_bytes(identity).is_some()) {
                if let Some(query)=requested.get(&key.name){records.insert(identity,query.clone());}
            }else if self.metadata_negative.len()<128_000 {if let Some(digest)=InvocationFragments::digest_bytes(&key.name){self.metadata_negative.insert(digest);}}
        });
        let keys:Vec<_>=records.keys().map(|key|Key::new(Self::metadata_namespace(),key)).collect();
        default_plans::read_stage_batch(&store,&keys,1024*1024,8*1024*1024,&mut |key,bytes| {
            if let Some(bytes)=bytes {
                let charge=bytes.len().saturating_mul(3)+192;
                if self.requested_metadata_bytes+charge>Self::LIMIT{return;}
                if let Ok(record)=rmp_serde::from_slice::<MetadataRecord>(&bytes) {
                    // The portable witness/value checksum rejects damaged rows;
                    // consuming queries still validate every observed input.
                    let identity=crate::lower_cache::shared_binding_fingerprint(&(&record.reads,&record.parent_identity,record.value.as_ref()));
                    if record.identity==key.name&&identity==key.name&&record.semantic_identity==crate::lower_cache::shared_binding_fingerprint(&record.value) {
                        if let Some(query)=records.get(&key.name){self.requested_metadata_bytes+=charge;self.metadata_restored+=1;self.requested_metadata.insert(query.clone(),Arc::new(record));}
                    }
                }
            }
        });
    }
    fn admit(&mut self,template:Arc<InvocationTemplate>,wire:usize) {
        let key=template.declaration_identity.clone();
        if let Some(digest)=InvocationFragments::digest_bytes(&key) {self.template_negative.remove(&digest);if self.handles.len()<72_000||self.handles.contains_key(&digest){self.handles.insert(digest,Arc::downgrade(&template));}}
        if let Some((_,old_charge))=self.templates.remove(&key) {
            self.bytes=self.bytes.saturating_sub(old_charge);self.order.retain(|old|old!=&key);
        }
        let charge=wire.saturating_mul(3)+key.len()+128;
        if charge>Self::LIMIT{return;}
        while self.bytes.saturating_add(charge)>Self::LIMIT {
            let Some(old)=self.order.pop_front()else{break;};
            if let Some((_,charge))=self.templates.remove(&old){self.bytes=self.bytes.saturating_sub(charge);}
        }
        self.bytes+=charge;self.order.push_back(key.clone());self.templates.insert(key,(template,charge));
    }
    pub(crate) fn remember(&mut self,template:Arc<InvocationTemplate>) {
        let Ok(bytes)=rmp_serde::to_vec_named(template.as_ref())else{return;};
        self.admit(Arc::clone(&template),bytes.len());
        if bytes.len()>1024*1024{return;}
        if self.pending_bytes+bytes.len()>Self::WRITE_BATCH||self.pending.len()+self.pending_metadata.len()>=60_000{self.flush();}
        self.pending_bytes+=bytes.len();self.pending.push(Change::Put(Key::new(Self::namespace(),&template.declaration_identity),bytes));
    }
    pub(crate) fn authored_candidate(&self,key:&str)->Option<Arc<InvocationTemplate>> {
        self.templates.get(key).map(|(template,_)|Arc::clone(template)).or_else(||InvocationFragments::digest_bytes(key).and_then(|key|self.handles.get(&key)).and_then(std::sync::Weak::upgrade))
    }
    pub(crate) fn candidate(&mut self,key:&str,inherited:&str)->Option<Arc<InvocationTemplate>> {
        let value=self.authored_candidate(key).filter(|value|value.inherited_identity==inherited);
        if value.is_some(){self.hits+=1;}else{self.misses+=1;}value
    }
    pub(crate) fn base(&mut self,context:&mut MetadataContext,owner:Option<&str>,name:&str,verb:bool)->Result<(ProcMetadata,String),String> {
        let Some(owner)=owner else {return Ok((context.default_metadata.as_ref().clone(),context.default_identity.clone()));};
        let parent=context.parent(owner)?.flatten();
        let parent_record=if let Some(parent)=parent {Some(self.resolve(context,(parent,name.to_owned(),verb),&mut HashSet::new())?)}else{None};
        // A declared ancestor resolves against the default metadata; absent
        // ancestors can still leave an intrinsic native row on the current owner.
        let value=match parent_record.as_ref().and_then(|r|r.value.as_ref().map(Arc::clone)){Some(value)=>value,None=>context.native_value(&(owner.to_owned(),name.to_owned(),verb))?.unwrap_or_else(||Arc::clone(&context.default_metadata))};
        let mut reads=BTreeMap::new();
        let key=MetadataRead::Parent(owner.to_owned());let observation=context.read(&key);crate::observed_dependencies::record(&mut reads,key,observation);
        if parent_record.as_ref().is_none_or(|record|record.value.is_none()) {
            let key=MetadataRead::Native((owner.to_owned(),name.to_owned(),verb));let value=context.read(&key);crate::observed_dependencies::record(&mut reads,key,value);
        }
        let observations:Vec<_>=reads.into_iter().collect();
        let identity=crate::lower_cache::shared_binding_fingerprint(&(observations,parent_record.as_ref().map(|r|&r.semantic_identity),value.as_ref()));
        context.check_source()?;
        Ok((value.as_ref().clone(),identity))
    }
    fn resolve(&mut self,context:&mut MetadataContext,key:Named,active:&mut HashSet<Named>)->Result<Arc<MetadataRecord>,String> {
        context.check_source()?;let result=self.resolve_inner(context,key,active);context.check_source()?;result
    }
    fn resolve_inner(&mut self,context:&mut MetadataContext,key:Named,active:&mut HashSet<Named>)->Result<Arc<MetadataRecord>,String> {
        if let Some(record)=context.published.get(&key).or_else(||context.current.get(&key)).cloned(){context.record_dependencies(&key,&record,&mut HashSet::new());return Ok(record);}
        if !active.insert(key.clone()){return Err("cyclic procedure metadata ancestry".into());}
        // Persisted recipes already contain the complete observation program.
        // Restore that DAG directly before constructing a second fresh proof.
        // Failed local observations do not require any ancestor restoration.
        let requires_recipe=context.declarations.get(&key).is_some_and(|declaration|declaration.requires_recipe);
        let candidate=requires_recipe.then(||self.metadata.get(&key).map(|(record,_)|Arc::clone(record))
            .or_else(||self.requested_metadata.get(&key).cloned())).flatten();
        if let Some(record)=candidate {
            let local_valid=crate::observed_dependencies::validate(
                record.reads.iter().filter(|(read,_)|!matches!(read,MetadataRead::Resolved(_))).map(|(read,value)|(read,value)),
                |read|context.read(read));
            if local_valid {
                for (read,_) in &record.reads {
                    if let MetadataRead::Resolved(parent)=read {
                        context.dependents.entry(parent.clone()).or_default().insert(key.clone());
                        self.resolve(context,parent.clone(),active)?;
                    }
                }
                if self.validity.validate(&record,context) {
                    self.metadata_reused+=1;
                    active.remove(&key);
                    context.current.insert(key.clone(),Arc::clone(&record));
                    context.record_dependencies(&key,&record,&mut HashSet::new());return Ok(record);
                }
            }
        }
        let mut reads=BTreeMap::new();
        let declaration=context.declarations.get(&key).map(|d|d.item);
        let declaration_offset=context.declarations.get(&key).map_or(0,|d|d.source_offset);
        let read=MetadataRead::Declaration(key.clone());let value=context.read(&read);crate::observed_dependencies::record(&mut reads,read,value);
        let native=if declaration.is_none(){
            let read=MetadataRead::Native(key.clone());let value=context.read(&read);crate::observed_dependencies::record(&mut reads,read,value);
            context.native_value(&key)?
        }else{None};
        let parent=if declaration.is_some()||native.is_none() {
            let read=MetadataRead::Parent(key.0.clone());let value=context.read(&read);crate::observed_dependencies::record(&mut reads,read,value);
            if let Some(owner)=context.parent(&key.0)?.flatten() {
                let parent_key=(owner,key.1.clone(),key.2);
                context.dependents.entry(parent_key.clone()).or_default().insert(key.clone());
                let parent=self.resolve(context,parent_key.clone(),active)?;
                crate::observed_dependencies::record(&mut reads,MetadataRead::Resolved(parent_key),parent.semantic_identity.clone());
                Some(parent)
            }else{None}
        }else{None};
        let parent_identity=parent.as_ref().map(|p|p.semantic_identity.clone()).unwrap_or_default();
        let record={
            self.metadata_derived+=1;
            if !requires_recipe {self.metadata_projected+=1;}
            let base=parent.as_ref().and_then(|p|p.value.as_ref().map(Arc::clone));
            let (value,semantic_identity)=if let Some(item)=declaration {
                let base=base.unwrap_or_else(||Arc::clone(&context.default_metadata));
                let declarations=if requires_recipe {invocation_declaration_projection(&item.children)}else{Vec::new()};
                if declarations.is_empty() {
                    // Empty projections forward immutable metadata unchanged.
                    let semantic=parent.as_ref().filter(|parent|parent.value.is_some()).map(|parent|parent.semantic_identity.clone()).unwrap_or_else(||context.default_semantic_identity.clone());
                    (Some(base),semantic)
                }else {
                    let value=Some(Arc::new(proc_metadata_from_base(&declarations,base.as_ref().clone())
                        .map_err(|reason|source_error(context.source_debug,declaration_offset+item.header_span.start,&item.header,&reason))?.0));
                    let semantic=crate::lower_cache::shared_binding_fingerprint(&value);
                    (value,semantic)
                }
            }else if let Some(native)=native {
                let semantic=context.read(&MetadataRead::Native(key.clone()));
                (Some(native),semantic)
            }else {
                let semantic=parent.as_ref().map(|parent|parent.semantic_identity.clone()).unwrap_or_else(||context.absent_identity.clone());
                (base,semantic)
            };
            let reads:Vec<_>=reads.into_iter().collect();
            let identity=crate::lower_cache::shared_binding_fingerprint(&(&reads,&parent_identity,value.as_ref()));
            let record=Arc::new(MetadataRecord {reads,parent_identity,value,identity,semantic_identity});
            // Forwarding/absence/native nodes are pure projections of inputs
            // already resident in this immutable model. Persisting and hydrating
            // them duplicates the ancestor graph without saving semantic work.
            // Their exact observations remain on the live query record and feed
            // dependent semantic identities; only authored metadata recipes need
            // a durable payload.
            let encoded=if requires_recipe {rmp_serde::to_vec_named(record.as_ref()).ok()}else{None};
            let charge=encoded.as_ref().map_or(192,|bytes|bytes.len()*3+192);
            if requires_recipe {
                if self.metadata_bytes+charge>Self::LIMIT {self.metadata.clear();self.metadata_bytes=0;}
                if let Some((_,old_charge))=self.metadata.remove(&key){self.metadata_bytes=self.metadata_bytes.saturating_sub(old_charge);}
                self.metadata_bytes+=charge;self.metadata.insert(key.clone(),(Arc::clone(&record),charge));
            }
            if let Some(bytes)=encoded {
                if bytes.len()<=1024*1024 {
                    if self.pending_bytes+bytes.len()+record.identity.len()>Self::WRITE_BATCH||self.pending.len()+self.pending_metadata.len()>=60_000 {self.flush();}
                    let address=crate::lower_cache::shared_binding_fingerprint(&key);
                    if let Some(digest)=InvocationFragments::digest_bytes(&address){self.metadata_negative.remove(&digest);}
                    self.pending_bytes+=bytes.len()+address.len();
                    if self.packed_metadata.is_some() {
                        self.pending_metadata.push((address,bytes));
                    }else {
                        self.pending.push(Change::Put(Key::new(Self::metadata_namespace(),&record.identity),bytes));
                        self.pending.push(Change::Put(Key::new(Self::metadata_addresses(),address),record.identity.as_bytes().to_vec()));
                    }
                }
            }
            record
        };
        active.remove(&key);context.current.insert(key.clone(),Arc::clone(&record));context.record_dependencies(&key,&record,&mut HashSet::new());Ok(record)
    }
}

fn read_packed_requested(packed:&dm_store::PackedRecords,keys:&[String],visit:&mut impl FnMut(&str,Option<Vec<u8>>)) {
    if keys.is_empty(){return;}
    match packed.read_many(keys,1024*1024,8*1024*1024,None) {
        Ok(rows)=>for (key,row) in keys.iter().zip(rows){visit(key,row);},
        Err(error) if error.kind()==std::io::ErrorKind::InvalidInput&&keys.len()>1=>{
            let middle=keys.len()/2;
            read_packed_requested(packed,&keys[..middle],visit);
            read_packed_requested(packed,&keys[middle..],visit);
        }
        Err(_)=>for key in keys {visit(key,None);},
    }
}

fn decode_metadata_record(bytes:&[u8],query:&Named)->Option<MetadataRecord> {
    let record=rmp_serde::from_slice::<MetadataRecord>(bytes).ok()?;
    let identity=crate::lower_cache::shared_binding_fingerprint(&(&record.reads,&record.parent_identity,record.value.as_ref()));
    if identity!=record.identity||record.semantic_identity!=crate::lower_cache::shared_binding_fingerprint(&record.value)||!record.reads.iter().any(|(read,_)|matches!(read,MetadataRead::Declaration(name) if name==query)){return None;}
    Some(record)
}

// The portable observations above are also the sole Salsa dependency inputs.
// Shared observed keys are interned once; the semantic context supplies values.
use salsa::Setter as _;
#[salsa::input]
struct ObservationInput { #[returns(ref)] value:String }
#[salsa::input]
struct ValidityInput {
    #[returns(ref)] expected:Vec<String>,
    #[returns(ref)] observations:Vec<ObservationInput>,
}
#[salsa::db]
trait MetadataDb:salsa::Database {}
#[salsa::db]
#[derive(Clone,Default)]
struct Database {storage:salsa::Storage<Self>}
#[salsa::db]
impl salsa::Database for Database {}
#[salsa::db]
impl MetadataDb for Database {}
#[salsa::tracked]
fn valid(db:&dyn MetadataDb,input:ValidityInput)->bool {
    crate::observed_dependencies::validate(input.observations(db).iter().zip(input.expected(db)),|input|input.value(db))
}
#[derive(Default)]
struct ValidityArena {
    db:Database, observations:BTreeMap<MetadataRead,(ObservationInput,(u64,Option<[u8;32]>))>,
    candidates:HashMap<String,ValidityInput>,bytes:usize,
}
impl ValidityArena {
    fn clear(&mut self){*self=Self::default();}
    fn validate(&mut self,record:&MetadataRecord,context:&mut MetadataContext)->bool {self.validate_reads(&record.identity,&record.reads,context)}
    fn validate_reads(&mut self,identity:&str,reads:&[(MetadataRead,String)],context:&mut MetadataContext)->bool {
        if self.bytes>8*1024*1024 {self.clear();}
        let mut inputs=Vec::with_capacity(reads.len());
        for (key,_) in reads {
            let epoch=context.observation_epoch(key);
            let input=if let Some((input,refreshed))=self.observations.get(key).copied() {
                // Each immutable input refreshes once per model. Named resolved
                // values carry their own source-order publication version.
                if refreshed!=epoch {
                    let current=context.read(key);
                    if input.value(&self.db)!=&current {input.set_value(&mut self.db).to(current);}
                    self.observations.insert(key.clone(),(input,epoch));
                }
                input
            }else {
                let current=context.read(key);
                self.bytes+=rmp_serde::to_vec_named(key).map_or(192,|bytes|bytes.len()+192)+current.len();
                let input=ObservationInput::new(&self.db,current);self.observations.insert(key.clone(),(input,epoch));input
            };
            inputs.push(input);
        }
        let input=if let Some(input)=self.candidates.get(identity).copied(){input}else {
            let expected:Vec<_>=reads.iter().map(|(_,value)|value.clone()).collect();
            self.bytes+=expected.iter().map(|value|value.len()+64).sum::<usize>()+identity.len()+128;
            let input=ValidityInput::new(&self.db,expected,inputs);self.candidates.insert(identity.to_owned(),input);input
        };
        context.check_source().is_ok() && *valid(&self.db,input)
    }
}

/// Match the existing declaration projection without cloning source syntax.
/// Nested authored set/static/const forms still retain a durable recipe.
fn contains_invocation_metadata(items:&[Item])->bool {
    items.iter().any(|item| {
        let header=item.header.trim();
        header.starts_with("set ")||["var/static/","var/global/","var/const/"].iter().any(|prefix|header.starts_with(prefix))
            ||contains_invocation_metadata(&item.children)
    })
}

#[derive(Clone,Serialize,Deserialize)]
enum MetadataEvent {Observe(MetadataRead,String),Published(Named,String),Publish(Named,String)}
#[derive(Serialize,Deserialize)]
struct SemanticGroup {key:String,identity:String,events:Vec<MetadataEvent>,templates:Vec<Arc<InvocationTemplate>>}
impl MetadataContext<'_,'_> {
    pub(crate) fn begin_group(&mut self){self.program=Some(Vec::new());}
    fn record_dependencies(&mut self,key:&Named,record:&MetadataRecord,seen:&mut HashSet<Named>){
        if self.program.is_none()||!seen.insert(key.clone()){return;}
        if self.published.contains_key(key) {if let Some(program)=&mut self.program {program.push(MetadataEvent::Published(key.clone(),record.semantic_identity.clone()));}return;}
        for (read,value) in &record.reads {
            if let MetadataRead::Resolved(parent)=read {
                if let Some(parent_record)=self.published.get(parent).or_else(||self.current.get(parent)).cloned(){self.record_dependencies(parent,&parent_record,seen);}
            }else if let Some(program)=&mut self.program {program.push(MetadataEvent::Observe(read.clone(),value.clone()));}
        }
    }
}
impl InvocationQueries {
    pub(crate) fn begin_source_groups(&mut self)->Result<(),String>{self.source_group_window=None;self.rejected_source_group=None;self.routed_source_candidates.clear();if let Some(error)=&self.group_source_error{return Err(error.clone())}if let Some(source)=&mut self.group_sources{source.begin().map_err(|error|error.to_string())?;}Ok(())}
    pub(crate) fn finish_source_groups(&mut self)->Result<(),String>{self.source_group_window=None;self.rejected_source_group=None;self.routed_source_candidates.clear();if let Some(source)=&mut self.group_sources{source.finish().map_err(|error|error.to_string())?;}Ok(())}
    /// Transport cuts use current authored declaration content, never positions.
    /// The group key still covers exact ordered identities, including duplicates.
    pub(crate) fn group_end(context:&MetadataContext,rows:&[PendingProc<'_>],start:usize)->usize {
        let Some(first)=rows.get(start)else{return start};let mut end=start;
        while end<rows.len()&&rows[end].source_offset==first.source_offset {
            let identity: [u8;32]=Sha256::digest(context.declaration_identity(rows[end].item).as_bytes()).into();
            end+=1;
            if crate::content_hash::ordered_anchor_boundary_target(end-start,16,64,128,&identity){break;}
        }
        end
    }
    pub(crate) fn group_key(context:&MetadataContext,rows:&[PendingProc<'_>])->String {
        crate::lower_cache::shared_binding_fingerprint(&rows.iter().map(|row|context.declaration_identity(row.item)).collect::<Vec<_>>())
    }
    pub(crate) fn group(&mut self,key:&str,context:&mut MetadataContext)->Result<Option<InvocationGroupRows>,String> {
        self.rejected_source_group=None;context.check_source()?;
        if let Some(store)=&self.store {
            let loaded=if let Some(window)=&mut self.source_group_window{window.load(store,key)}else{invocation_group_source::load(store,key)}.map_err(|error|error.to_string())?;
            match loaded {
                Some((identity,events,rows,_decode_lease))=>{
                    self.semantic_groups_rejected+=1;
                    if self.validate_group(&identity,&events,context)?{if let Some(source)=&mut self.group_sources{source.carry(&rows).map_err(|error|error.to_string())?;}self.semantic_groups_rejected-=1;self.semantic_groups_reused+=1;return Ok(Some(InvocationGroupRows::Addressed(rows)));}
                    self.rejected_source_group=Some(rows);return Ok(None);
                },
                None=>{},
            }
        }
        Ok(self.legacy_group(key,context)?.map(InvocationGroupRows::Legacy))
    }
    /// The caller must have just resolved the current inherited source query.
    /// This is the standalone template criterion, applied to owned compact rows.
    pub(crate) fn prefetch_group_routes(&mut self,requests:&[(String,String,String)])->Result<(),String>{
        self.routed_source_candidates.clear();let Some(publisher)=&self.group_sources else{return Ok(())};
        if requests.len()>4096{return Err("invocation route request extent".into());}
        let wanted=requests.iter().filter(|(group,_,_)|!self.source_group_window.as_ref().is_some_and(|window|window.selected(group))).map(|(_,path,decl)|(path.clone(),decl.clone())).collect::<Vec<_>>();
        self.routed_source_candidates=publisher.prefetch_routes(&wanted).map_err(|error|error.to_string())?;Ok(())
    }
    pub(crate) fn has_rejected_authored(&self,declaration:&str)->bool{
        self.rejected_source_group.as_ref().is_some_and(|rows|rows.source.rows.iter().any(|row|row.declaration_identity==declaration))||self.routed_source_candidates.values().any(|handle|handle.projection().declaration_identity==declaration)
    }
    pub(crate) fn rejected_authored_candidate(&self,path:&str,declaration:&str)->Result<Option<InvocationPlan>,String>{
        if let Some(rows)=&self.rejected_source_group{if let Some(ordinal)=rows.source.rows.iter().position(|row|row.path==path&&row.declaration_identity==declaration){return rows.row(ordinal).map(Some)}}
        Ok(self.routed_source_candidates.get(&invocation_group_source::route_key(path,declaration)).map(|handle|InvocationPlan{template:TemplateSource::Lazy(handle.clone()),authored_header:None,authored_receipt:None,static_ids:HashMap::new()}))
    }
    /// Current base query, not the transport directory, certifies reuse.
    pub(crate) fn rejected_source_candidate(&self,path:&str,declaration:&str,inherited:&str)->Result<Option<InvocationPlan>,String>{
        Ok(self.rejected_authored_candidate(path,declaration)?.filter(|row|row.inherited_identity==inherited))
    }
    fn legacy_group(&mut self,key:&str,context:&mut MetadataContext)->Result<Option<Vec<Arc<InvocationTemplate>>>,String> {
        let name=format!("semantic-group-v2:{key}");
        let bytes=if let Some(row)=self.group_window.remove(&name){self.group_window_bytes=self.group_window_bytes.saturating_sub(name.len()+96+row.as_ref().map_or(0,Vec::capacity));row}else{self.packed_metadata.as_ref().and_then(|packed|packed.read_many(&[name],8*1024*1024,8*1024*1024,None).ok()).and_then(|mut rows|rows.pop().flatten())};
        let Some(bytes)=bytes else{return Ok(None)};
        self.semantic_groups_rejected+=1;
        let Ok(group)=rmp_serde::from_slice::<SemanticGroup>(&bytes)else{return Ok(None)};
        if group.key!=key||group.templates.len()>128||Some(group.identity.as_str())!=semantic_group_identity(&group.key,&group.events,&group.templates).as_deref(){return Ok(None);}
        if !self.validate_group(&group.identity,&group.events,context)?{return Ok(None)}
        self.semantic_groups_rejected-=1;self.semantic_groups_reused+=1;
        Ok(Some(group.templates))
    }
    fn validate_group(&mut self,identity:&str,events:&[MetadataEvent],context:&mut MetadataContext)->Result<bool,String>{
        let mut observed=BTreeMap::new();
        for event in events {if let MetadataEvent::Observe(read,value)=event {
            if matches!(read,MetadataRead::Resolved(_)){return Ok(false);}
            if observed.insert(read.clone(),value.clone()).is_some_and(|old|old!=*value){return Ok(false);}
        }}
        let observations:Vec<_>=observed.into_iter().collect();
        let valid=self.validity.validate_reads(identity,&observations,context);context.check_source()?;
        if !valid{return Ok(false);}
        let mut speculative=HashMap::<Named,String>::new();
        for event in events {match event {
            MetadataEvent::Observe(_,_)=>{},
            MetadataEvent::Published(name,value)=>if speculative.get(name).or_else(||context.published.get(name).map(|record|&record.semantic_identity))!=Some(value){return Ok(false);},
            MetadataEvent::Publish(name,value)=>{speculative.insert(name.clone(),value.clone());},
        }}
        // Publications are replayed by the ordinary ordered compiler loop.
        // Successful validation never installs future definitions prematurely.
        context.check_source()?;Ok(true)
    }
    pub(crate) fn finish_group(&mut self,key:&str,context:&mut MetadataContext,plans:&[InvocationPlan])->Result<(),String>{
        context.check_source()?;
        let Some(mut events)=context.program.take()else{return Ok(());};
        self.semantic_groups_derived+=1;
        let mut seen=BTreeMap::new();
        // Namespace inputs are immutable within the model. Keep one recorded
        // read per key; named publication observations retain their timeline.
        events.retain(|event|match event {MetadataEvent::Observe(key,value)=>seen.insert(key.clone(),value.clone()).is_none(),_=>true});
        // Only the explicit historical authored-header representation uses the
        // old full group codec. Modern durability/ownership errors are required.
        if !plans.iter().any(|plan|plan.authored_header.is_some()){if let Some(source)=&mut self.group_sources{source.publish(key,events,plans).map_err(|error|error.to_string())?;return Ok(());}}
        let templates:Vec<_>=plans.iter().map(InvocationPlan::template_required).collect::<Result<_,_>>().map_err(|e|e.to_string())?;
        let Some(identity)=semantic_group_identity(key,&events,&templates)else{return Ok(());};
        let group=SemanticGroup {key:key.to_owned(),identity,events,templates};
        let Ok(bytes)=rmp_serde::to_vec_named(&group)else{return Ok(());};if bytes.len()>8*1024*1024{return Ok(());}
        if self.pending_bytes+bytes.len()>Self::WRITE_BATCH {self.flush();}
        self.pending_bytes+=bytes.len();self.pending_metadata.push((format!("semantic-group-v2:{key}"),bytes));
        Ok(())
    }
}

/// Source-authored binding facts, before inherited metadata or dense linking.
#[derive(Clone,Serialize,Deserialize)]
pub(crate) struct AuthoredInvocationHeader{
 pub path:String,pub owner:String,pub verb:bool,pub return_annotation:Option<Option<String>>,
 pub has_name_setting:bool,pub declaration_identity:String,
 #[serde(default)] pub body_digest:Option<String>,
}
impl AuthoredInvocationHeader{
 fn from_source(procedure:&PendingProc<'_>,identity:&(String,String))->Result<Self,String>{
  Ok(Self{path:identity.0.clone(),owner:procedure.owner_path.clone(),verb:procedure.verb,
   return_annotation:declared_proc_return_type(&procedure.item.header)?,has_name_setting:has_proc_name_setting(&procedure.item.children),declaration_identity:identity.1.clone(),body_digest:None})
 }
 pub(crate) fn semantic_identity(&self)->[u8;32]{crate::content_hash::compact(b"authored-invocation-binding-header-v1",&(&self.path,&self.owner,self.verb,&self.return_annotation,self.has_name_setting)).expect("typed header serializes")}
 pub(crate) fn retained_bytes(&self)->usize{std::mem::size_of::<Self>()+32+self.path.capacity()+self.owner.capacity()+self.declaration_identity.capacity()+self.body_digest.as_ref().map_or(0,String::capacity)+self.return_annotation.as_ref().and_then(|value|value.as_ref()).map_or(0,String::capacity)}
}
pub(crate) struct AuthoredOwnerPartition{pub ordinals:Vec<usize>,pub root:[u8;32]}
// Compact authenticated roster: full headers remain addressed and demand-loaded.
// Path tails share their owner prefix logically; declaration SHA is binary.
#[derive(Clone,Serialize,Deserialize,PartialEq,Eq)]
struct AuthoredRowFact{path_tail:String,owner:String,owner_relative:bool,declaration:dm_store::Digest256,verb:bool,requires_recipe:bool,has_return_annotation:bool,semantic:dm_store::Digest256,#[serde(default)]body:Option<dm_store::Digest256>}
impl AuthoredRowFact{
 fn from_row(row:&SourceQueryRow)->Result<Self,String>{
  let header=&row.header;
  let declaration=InvocationFragments::digest_bytes(&header.declaration_identity).ok_or("authored declaration digest invalid")?;
  if InvocationFragments::digest_text(&declaration)!=header.declaration_identity{return Err("authored declaration digest noncanonical".into());}
  let tail=if header.owner.is_empty(){None}else{header.path.strip_prefix(&header.owner).filter(|tail|tail.starts_with('/'))};
  Ok(Self{path_tail:tail.unwrap_or(&header.path).to_owned(),owner:header.owner.clone(),owner_relative:tail.is_some(),declaration:dm_store::Digest256::new(declaration),verb:header.verb,requires_recipe:row.requires_recipe,has_return_annotation:header.return_annotation.is_some(),semantic:dm_store::Digest256::new(header.semantic_identity()),body:header.body_digest.as_deref().map(|body|{let bytes=InvocationFragments::digest_bytes(body).ok_or("authored body digest invalid")?;if InvocationFragments::digest_text(&bytes)!=body{return Err("authored body digest noncanonical");}Ok(dm_store::Digest256::new(bytes))}).transpose()?})
 }
 fn valid_shape(&self)->bool{(!self.owner_relative||(!self.owner.is_empty()&&self.path_tail.starts_with('/')))&&self.path_tail.starts_with('/')}
 fn name(&self)->&str{self.path_tail.rsplit('/').next().unwrap_or("")}
 fn declaration_text(&self)->String{InvocationFragments::digest_text(self.declaration.as_bytes())}
 fn path(&self)->String{if self.owner_relative{format!("{}{}",self.owner,self.path_tail)}else{self.path_tail.clone()}}
 fn identity(&self)->(String,String){(self.path(),self.declaration_text())}
 fn retained_bytes(&self)->usize{std::mem::size_of::<Self>()+self.owner.capacity()+self.path_tail.capacity()}
}
#[derive(Serialize,Deserialize)]
struct SourceSelector{descriptor:dm_store::QueryResultDescriptor,facts:Vec<AuthoredRowFact>}
struct AuthoredPage {len:usize,key:String,facts:Vec<AuthoredRowFact>,descriptor:Option<dm_store::QueryResultDescriptor>,charge:usize}
#[derive(Default)]
struct AuthoredPageCache {rows:BTreeMap<usize,(Arc<SourceQueryPartition>,usize)>,bytes:usize}
fn authored_descriptor_charge(descriptor:&dm_store::QueryResultDescriptor)->usize{std::mem::size_of::<dm_store::QueryResultDescriptor>()+rmp_serde::to_vec_named(descriptor).map_or(0,|bytes|bytes.len()*2)}
struct AuthoredRows {len:usize,cache_limit:usize,index_charge:usize,pin:Option<dm_store::RootPin>,ownership:Option<SourceOwnership>,requests:std::sync::atomic::AtomicU64,demand_reads:std::sync::atomic::AtomicU64,pages:BTreeMap<usize,AuthoredPage>,results:Option<dm_store::QueryResults>,cache:std::sync::Mutex<AuthoredPageCache>}
impl AuthoredRows {
 fn new(len:usize,results:Option<dm_store::QueryResults>)->Self{Self{len,cache_limit:24*1024*1024,index_charge:0,pin:None,ownership:None,requests:Default::default(),demand_reads:Default::default(),pages:BTreeMap::new(),results,cache:Default::default()}}
 fn page(&self,ordinal:usize)->Result<(usize,&AuthoredPage),String>{let(start,page)=self.pages.range(..=ordinal).next_back().ok_or("authored query ordinal missing")?;if ordinal>=start+page.len{return Err("authored query ordinal gap".into());}Ok((*start,page))}
 fn insert(&mut self,start:usize,partition:Arc<SourceQueryPartition>,descriptor:Option<dm_store::QueryResultDescriptor>)->Result<(),String>{
  let len=partition.rows.len();if len==0||start.checked_add(len).is_none_or(|end|end>self.len){return Err("authored result page extent invalid".into());}
  if self.pages.contains_key(&start){return Err("authored result page duplicate".into());}
  let key=partition.key.clone();let charge=partition.retained_bytes()+128;
  let facts=partition.rows.iter().map(AuthoredRowFact::from_row).collect::<Result<Vec<_>,_>>()?;
  let page_charge=facts.capacity()*std::mem::size_of::<AuthoredRowFact>()+facts.iter().map(|fact|fact.retained_bytes()-std::mem::size_of::<AuthoredRowFact>()).sum::<usize>()+128+std::mem::size_of::<AuthoredPage>()+key.capacity()+descriptor.as_ref().map_or(0,authored_descriptor_charge);
  self.index_charge=self.index_charge.saturating_add(page_charge);
  if self.index_charge>24*1024*1024{return Err("authored addressed page index exceeds bounded stage".into());}
  self.pages.insert(start,AuthoredPage{len,key,facts,descriptor,charge:page_charge});
  let cache=self.cache.get_mut().map_err(|_|"authored result cache poisoned")?;cache.bytes=cache.bytes.saturating_add(charge);cache.rows.insert(start,(partition,charge));
  self.cache_limit=(32*1024*1024usize).saturating_sub(self.index_charge).min(24*1024*1024);self.trim(self.cache_limit)?;Ok(())
 }
 fn insert_addressed(&mut self,start:usize,key:String,selected:SourceSelector)->Result<(),String>{
  let len=selected.facts.len();if selected.facts.iter().any(|fact|!fact.valid_shape()){return Err("authored compact roster path shape invalid".into());}if len==0||start.checked_add(len).is_none_or(|end|end>self.len)||self.pages.contains_key(&start)||selected.descriptor.key()!=key{return Err("authored addressed roster extent/key invalid".into());}
  let charge=128+std::mem::size_of::<AuthoredPage>()+key.capacity()+authored_descriptor_charge(&selected.descriptor)+selected.facts.capacity()*std::mem::size_of::<AuthoredRowFact>()+selected.facts.iter().map(|fact|fact.retained_bytes()-std::mem::size_of::<AuthoredRowFact>()).sum::<usize>();
  self.index_charge=self.index_charge.saturating_add(charge);if self.index_charge>24*1024*1024{return Err("authored addressed roster exceeds bounded stage".into());}
  self.pages.insert(start,AuthoredPage{len,key,facts:selected.facts,descriptor:Some(selected.descriptor),charge});self.cache_limit=(32*1024*1024usize).saturating_sub(self.index_charge).min(24*1024*1024);self.trim(self.cache_limit)?;Ok(())
 }
 fn fact(&self,ordinal:usize)->Result<&AuthoredRowFact,String>{let(start,page)=self.page(ordinal)?;page.facts.get(ordinal-start).ok_or("authored roster row missing".into())}
 fn published(&mut self,start:usize,len:usize,key:&str,descriptor:dm_store::QueryResultDescriptor)->Result<(),String>{let page=self.pages.get_mut(&start).ok_or("published authored page missing")?;if page.len!=len||page.key!=key||descriptor.key()!=key{return Err("authored publication locator mismatch".into());}let additional=authored_descriptor_charge(&descriptor);if page.descriptor.is_some(){return Err("authored result locator already published".into());}
  page.charge=page.charge.saturating_add(additional);self.index_charge=self.index_charge.saturating_add(additional);
  if self.index_charge>24*1024*1024{return Err("authored addressed page index exceeds bounded stage".into());}
  page.descriptor=Some(descriptor);self.cache_limit=(32*1024*1024usize).saturating_sub(self.index_charge).min(24*1024*1024);self.trim(self.cache_limit)?;Ok(())}
 fn trim(&mut self,limit:usize)->Result<(),String>{let cache=self.cache.get_mut().map_err(|_|"authored result cache poisoned")?;
  while cache.bytes>limit{let Some(start)=cache.rows.keys().copied().find(|start|self.pages.get(start).is_some_and(|page|page.descriptor.is_some()))else{return Err("authored undurable result window exceeds budget".into());};if let Some((_,charge))=cache.rows.remove(&start){cache.bytes=cache.bytes.saturating_sub(charge);}}
  Ok(())
 }
 fn row(&self,ordinal:usize)->Result<SourceQueryRow,String>{
  self.requests.fetch_add(1,std::sync::atomic::Ordering::Relaxed);
  let(start,page)=self.page(ordinal)?;
  let mut cache=self.cache.lock().map_err(|_|"authored result cache poisoned")?;
  if !cache.rows.contains_key(&start){
   let descriptor=page.descriptor.as_ref().ok_or("authored result missing durable locator")?;let results=self.results.as_ref().ok_or("authored result store unavailable")?;
   self.demand_reads.fetch_add(1,std::sync::atomic::Ordering::Relaxed);
   let bytes=results.read_many(&[descriptor.clone()],1024*1024,2*1024*1024,None).map_err(|error|format!("authored result demand read failed: {error}"))?.pop().flatten().ok_or("authored addressed result missing")?;
   let partition:SourceQueryPartition=rmp_serde::from_slice(&bytes).map_err(|error|format!("invalid authored result page: {error}"))?;
   if partition.key!=page.key||partition.rows.len()!=page.len||partition.rows.iter().zip(&page.facts).any(|(row,fact)|AuthoredRowFact::from_row(row).as_ref()!=Ok(fact)){return Err("authored addressed page key/roster mismatch".into());}
   let charge=partition.retained_bytes()+128;if charge>2*1024*1024{return Err("authored decoded page exceeds bounded demand window".into());}
   if charge>self.cache_limit{let row=partition.rows.get(ordinal-start).ok_or("authored query row unavailable")?;return Ok(SourceQueryRow{header:Arc::clone(&row.header),requires_recipe:row.requires_recipe});}
   while cache.bytes.saturating_add(charge)>self.cache_limit{let Some(old)=cache.rows.keys().copied().find(|old|self.pages.get(old).is_some_and(|page|page.descriptor.is_some()))else{return Err("authored demand window cannot evict undurable rows".into());};if let Some((_,bytes))=cache.rows.remove(&old){cache.bytes=cache.bytes.saturating_sub(bytes);}}
   cache.bytes+=charge;cache.rows.insert(start,(Arc::new(partition),charge));
  }
  let row=cache.rows.get(&start).and_then(|(page,_)|page.rows.get(ordinal-start)).ok_or("authored query row unavailable")?;
  Ok(SourceQueryRow{header:Arc::clone(&row.header),requires_recipe:row.requires_recipe})
 }
 fn index_bytes(&self)->usize{self.index_charge+self.pin.as_ref().map_or(0,dm_store::RootPin::retained_bytes)+self.ownership.as_ref().map_or(0,SourceOwnership::retained_bytes)}
 fn retained_bytes(&self)->usize{self.index_bytes()+self.cache.lock().map(|cache|cache.bytes).unwrap_or(0)}
}
/// Compact output of the authenticated source producer; no source/header page
/// demand is needed merely to compose invocation directory identities.
#[derive(Clone,Serialize,Deserialize)]
pub(crate) struct AuthoredSourceReceipt{pub path:String,pub owner:String,pub semantic:[u8;32],pub body_digest:Option<String>}
impl AuthoredSourceReceipt{pub(crate) fn retained_bytes(&self)->usize{std::mem::size_of::<Self>()+self.path.capacity()+self.owner.capacity()+self.body_digest.as_ref().map_or(0,String::capacity)}}
pub(crate) struct AuthoredHeaders{rows:AuthoredRows,pub owners:BTreeMap<String,AuthoredOwnerPartition>}
impl AuthoredHeaders{
 pub(crate) fn source_receipt(&self,ordinal:usize)->Result<AuthoredSourceReceipt,String>{let fact=self.rows.fact(ordinal)?;Ok(AuthoredSourceReceipt{path:fact.path(),owner:fact.owner.clone(),semantic:fact.semantic.into_bytes(),body_digest:fact.body.map(|digest|crate::content_hash::text(digest.into_bytes()))})}
 pub(crate) fn len(&self)->usize{self.rows.len}
 pub(crate) fn annotated_ordinals(&self)->impl Iterator<Item=usize>+'_ {self.rows.pages.iter().flat_map(|(start,page)|page.facts.iter().enumerate().filter_map(move |(offset,fact)|fact.has_return_annotation.then_some(*start+offset)))}
 pub(crate) fn header(&self,ordinal:usize)->Result<Arc<AuthoredInvocationHeader>,String>{Ok(self.rows.row(ordinal)?.header)}

 pub(crate) fn changed_owners(&self,previous:&Self)->BTreeSet<String>{self.owners.iter().filter(|(owner,current)|previous.owners.get(*owner).is_none_or(|old|old.root!=current.root)).map(|(owner,_)|owner.clone()).chain(previous.owners.keys().filter(|owner|!self.owners.contains_key(*owner)).cloned()).collect()}
 pub(crate) fn retained_bytes(&self)->usize{self.rows.retained_bytes()+self.owners.iter().map(|(owner,partition)|owner.capacity()+128+partition.ordinals.capacity()*std::mem::size_of::<usize>()).sum::<usize>()}
}
impl Drop for AuthoredHeaders {fn drop(&mut self){if std::env::var_os("DM_BUILD_TRACE").is_some(){eprintln!("DM_BUILD_TRACE authored result demand: rows={} requests={} demand_page_reads={} retained_bytes={}",self.len(),self.rows.requests.load(std::sync::atomic::Ordering::Relaxed),self.rows.demand_reads.load(std::sync::atomic::Ordering::Relaxed),self.retained_bytes());}}}
struct DescriptorValue {owner:String,verb:bool,value:Arc<(String,String)>,header:Arc<AuthoredInvocationHeader>,requires_recipe:bool,charge:usize}
struct DescriptorShard {source:std::sync::Weak<dm_syntax::AstFile>,procedures:HashSet<usize>,rows:HashMap<usize,DescriptorValue>,bytes:usize}
impl InvocationQueries {
    fn descriptor_shards(&mut self,fragments:Option<&[(usize,Arc<dm_syntax::AstFile>)]>,frontend:Option<&OutlineSession>)->HashMap<usize,usize> {
        const LIMIT:usize=16*1024*1024;
        let expired:Vec<_>=self.descriptor_cache.iter().filter(|(_,shard)|shard.source.strong_count()==0).map(|(key,_)|*key).collect();
        for key in expired {if let Some(shard)=self.descriptor_cache.remove(&key){self.descriptor_bytes=self.descriptor_bytes.saturating_sub(shard.bytes);}}
        let mut offsets=HashMap::new();
        let Some(fragments)=fragments else{return offsets;};
        fn collect(items:&[Item],output:&mut HashSet<usize>){for item in items {if matches!(item.kind,ItemKind::Proc|ItemKind::Verb){output.insert(item as *const Item as usize);}else{collect(&item.children,output);}}}
        for (offset,source) in fragments {
            let key=Arc::as_ptr(source) as usize;
            if !self.descriptor_cache.get(&key).is_some_and(|shard|shard.source.upgrade().is_some_and(|old|Arc::ptr_eq(&old,source))) {
                if let Some(old)=self.descriptor_cache.remove(&key){self.descriptor_bytes=self.descriptor_bytes.saturating_sub(old.bytes);}
                let mut procedures=HashSet::new();let mut indexed=Vec::new();
                if frontend.is_some_and(|frontend|frontend.visit_declaration_procedures(*offset,source,&mut indexed)){
                    procedures.extend(indexed.into_iter().map(|(item,_)|item as *const Item as usize));
                }else{collect(&source.items,&mut procedures);}
                let bytes=procedures.capacity()*32+256;
                if self.descriptor_bytes+bytes>LIMIT {continue;}
                self.descriptor_bytes+=bytes;self.descriptor_cache.insert(key,DescriptorShard {source:Arc::downgrade(source),procedures,rows:HashMap::new(),bytes});
            }
            offsets.insert(*offset,key);
        }offsets
    }
    fn descriptor(&mut self,procedure:&PendingProc<'_>,shard:Option<usize>)->Result<(Arc<(String,String)>,bool,Arc<AuthoredInvocationHeader>),String> {
        let item=procedure.item as *const Item as usize;
        let eligible=shard.filter(|shard|self.descriptor_cache.get(shard).is_some_and(|source|source.procedures.contains(&item)));
        if let Some(row)=eligible.and_then(|shard|self.descriptor_cache.get(&shard)).and_then(|shard|shard.rows.get(&item)).filter(|row|row.owner==procedure.owner_path&&row.verb==procedure.verb){return Ok((Arc::clone(&row.value),row.requires_recipe,Arc::clone(&row.header)));}
        let path=InvocationFragments::declaration_path(procedure.item,&procedure.owner_path,procedure.verb)?;
        let identity=InvocationFragments::declaration_key(procedure.item,&path);
        let value=Arc::new((path,identity));let header=Arc::new(AuthoredInvocationHeader::from_source(procedure,value.as_ref())?);let requires_recipe=contains_invocation_metadata(&procedure.item.children);
        let charge=header.retained_bytes()+std::mem::size_of::<DescriptorValue>()+96+procedure.owner_path.len()+value.0.capacity()+value.1.capacity()+2*std::mem::size_of::<usize>();
        if self.descriptor_bytes+charge<=16*1024*1024 {if let Some(shard)=eligible.and_then(|shard|self.descriptor_cache.get_mut(&shard)){
            if let Some(old)=shard.rows.remove(&item){shard.bytes=shard.bytes.saturating_sub(old.charge);self.descriptor_bytes=self.descriptor_bytes.saturating_sub(old.charge);}
            shard.rows.insert(item,DescriptorValue {owner:procedure.owner_path.clone(),verb:procedure.verb,value:Arc::clone(&value),header:Arc::clone(&header),requires_recipe,charge});shard.bytes+=charge;self.descriptor_bytes+=charge;
        }}Ok((value,requires_recipe,header))
    }
    /// Reuse the existing immutable authored-source query result. No semantic
    /// header fact is reconstructed from inherited metadata or physical IDs.
    pub(crate) fn authored_headers(&mut self,pending:&[PendingProc<'_>],fragments:Option<&[(usize,Arc<dm_syntax::AstFile>)]>,source_debug:Option<&crate::source_debug::SourceDebugIndex<'_>>,frontend:Option<&OutlineSession>)->Result<AuthoredHeaders,String>{
        if let Some(error)=&self.group_source_error{return Err(error.clone())}
        let shards=self.descriptor_shards(fragments,frontend);
        let mut rows=self.restore_source_partitions(pending,fragments,frontend,source_debug,&shards)?;
        // Unlicensed rewritten syntax still has one authoritative producer. Its
        // current typed output is transported through the same addressed reader,
        // never reconstructed by consumers when an optional memo is absent.
        self.complete_authored_rows(&mut rows,pending,source_debug,frontend,&shards)?;
        if let Some(ownership)=rows.ownership.take(){
            let publisher=self.source_publisher.as_mut().ok_or("source producer scope unavailable")?;
            rows.pin=ownership.finish(publisher)?;
        }
        let mut owners=BTreeMap::<String,AuthoredOwnerPartition>::new();
        for ordinal in 0..pending.len(){let fact=rows.fact(ordinal)?;
            if fact.owner!=pending[ordinal].owner_path||fact.verb!=pending[ordinal].verb{return Err("authored current context mismatch".into());}
            owners.entry(fact.owner.clone()).or_insert_with(||AuthoredOwnerPartition{ordinals:Vec::new(),root:[0;32]}).ordinals.push(ordinal);
        }
        for partition in owners.values_mut(){let inputs=partition.ordinals.iter().map(|ordinal|rows.fact(*ordinal).map(|fact|fact.semantic.into_bytes())).collect::<Result<Vec<_>,_>>()?;partition.root=crate::content_hash::compact(b"authored-owner-header-partition-v1",&inputs).ok_or("authored header partition encoding")?;}
        let owner_bytes=owners.iter().map(|(owner,partition)|owner.capacity()+128+partition.ordinals.capacity()*std::mem::size_of::<usize>()).sum::<usize>();
        let fixed=owner_bytes.saturating_add(rows.index_bytes());if fixed>32*1024*1024{return Err("authored query locator/owner index exceeds bounded stage".into());}
        rows.cache_limit=(32*1024*1024-fixed).min(24*1024*1024);
        rows.trim(rows.cache_limit)?;
        let output=AuthoredHeaders{rows,owners};
        if std::env::var_os("DM_BUILD_TRACE").is_some(){eprintln!("DM_BUILD_TRACE authored invocation reader: rows={} pages={} owners={} retained_bytes={} optional_descriptor_cache_is_authority=false",output.len(),output.rows.pages.len(),output.owners.len(),output.retained_bytes());}
        Ok(output)
    }
    pub(crate) fn prefetch_groups(&mut self,keys:&[String])->Result<(),String> {
        if let Some(source)=&mut self.group_sources{source.boundary().map_err(|error|error.to_string())?;}
        self.group_window.clear();self.group_window_bytes=0;self.source_group_window=self.store.as_ref().map(|store|invocation_group_source::prefetch(store,keys)).transpose().map_err(|error|error.to_string())?;
        let Some(packed)=self.packed_metadata.as_ref()else{return Ok(());};
        // A modern source selection never prefetches the legacy full-template
        // payload. Failed modern demand can still use the exact legacy reader.
        let names:Vec<_>=keys.iter().filter(|key|!self.source_group_window.as_ref().is_some_and(|window|window.selected(key))).map(|key|format!("semantic-group-v2:{key}")).collect();
        let cache_limit=(8*1024*1024usize).saturating_sub(self.source_group_window.as_ref().map_or(0,invocation_group_source::Window::raw_bytes));
        fn read(packed:&dm_store::PackedRecords,names:&[String],outputs:&mut HashMap<String,Option<Vec<u8>>>,bytes:&mut usize,cache_limit:usize){
            match packed.read_many(names,8*1024*1024,8*1024*1024,None){
                Ok(rows)=>for (name,row) in names.iter().zip(rows){let charge=name.len()+96+row.as_ref().map_or(0,Vec::capacity);if *bytes+charge<=cache_limit {*bytes+=charge;outputs.insert(name.clone(),row);}},
                Err(error) if names.len()>1&&error.kind()==std::io::ErrorKind::InvalidInput=>{let middle=names.len()/2;read(packed,&names[..middle],outputs,bytes,cache_limit);read(packed,&names[middle..],outputs,bytes,cache_limit);},
                _=>{},
            }
        }read(packed,&names,&mut self.group_window,&mut self.group_window_bytes,cache_limit);Ok(())
    }
}

fn semantic_group_identity(key:&str,events:&[MetadataEvent],templates:&[Arc<InvocationTemplate>])->Option<String> {crate::content_hash::named(b"semantic-invocation-group-v2",&(key,events,templates)).map(crate::content_hash::text)}

#[derive(Serialize,Deserialize)]
struct SourceQueryRow { header:Arc<AuthoredInvocationHeader>,requires_recipe:bool }
#[derive(Serialize,Deserialize)]
struct SourceQueryPartition { key:String,rows:Vec<SourceQueryRow> }
impl SourceQueryPartition {fn retained_bytes(&self)->usize{std::mem::size_of::<Self>()+32+self.key.capacity()+self.rows.capacity()*std::mem::size_of::<SourceQueryRow>()+self.rows.iter().map(|row|row.header.retained_bytes()).sum::<usize>()}}
struct SourceRequest{start:usize,end:usize,offset:usize,key:String,selector:String,input_name:String,input:Vec<u8>}
struct SourcePublication {start:usize,len:usize,key:String,input_name:String,input:Vec<u8>,payload:Vec<u8>}
/// Physical lifetime directory. Semantic authority remains the current source
/// query input and its authenticated compact roster, never this ownership index.
struct SourceOwnership{store:Store,records:dm_store::PackedRecords,local:dm_store::ProducerStage,outer:dm_store::ProducerStage,names:Vec<String>,pages:Vec<String>}
impl SourceOwnership{
 fn new(store:Store,records:dm_store::PackedRecords)->Result<Self,String>{
  Ok(Self{local:store.begin_producer_stage(None).map_err(|e|e.to_string())?,outer:store.begin_producer_stage(None).map_err(|e|e.to_string())?,store,records,names:Vec::new(),pages:Vec::new()})
 }
 fn retained_bytes(&self)->usize{std::mem::size_of::<Self>()+self.local.retained_bytes()+self.outer.retained_bytes()+(self.names.capacity()+self.pages.capacity())*std::mem::size_of::<String>()+self.names.iter().chain(&self.pages).map(String::capacity).sum::<usize>()}
 fn flush(&mut self)->Result<(),String>{if self.names.is_empty(){return Ok(());}let names=std::mem::take(&mut self.names);self.handoff(&names)}
 fn handoff(&mut self,names:&[String])->Result<(),String>{
  for chunk in names.chunks(512){
   if self.pages.len()>=4096{return Err("source ownership directory exceeds bounded pages".into());}
   let bytes=rmp_serde::to_vec_named(chunk).map_err(|e|e.to_string())?;
   let name=format!("ownership-page:{:x}",Sha256::digest(&bytes));
   let edges=BTreeMap::from([(self.records.locator_key(&name),chunk.iter().map(|name|self.records.locator_key(name)).collect())]);
   if self.records.write_many_owned(&[(name.clone(),bytes)],&edges,&self.outer,None).map_err(|e|e.to_string())?!=dm_store::Commit::Applied{return Err("source ownership-page publication conflicted".into());}
   self.pages.push(name);
  }
  self.local.mark_complete_packed_members(None).map_err(|e|e.to_string())?;
  self.local=self.store.begin_producer_stage(None).map_err(|e|e.to_string())?;
  Ok(())
 }
 fn finish(mut self,publisher:&mut dm_store::ScopedRootPublisher)->Result<Option<dm_store::RootPin>,String>{
  self.flush()?;
  if self.pages.is_empty(){publisher.clear(None).map_err(|e|e.to_string())?;return Ok(None);}
  let mut level=std::mem::take(&mut self.pages);
  loop{
   let mut next=Vec::new();
   for children in level.chunks(512){
    let bytes=rmp_serde::to_vec_named(children).map_err(|e|e.to_string())?;
    let name=format!("ownership-index:{:x}",Sha256::digest(&bytes));
    let edges=BTreeMap::from([(self.records.locator_key(&name),children.iter().map(|child|self.records.locator_key(child)).collect())]);
    if self.records.write_many_owned(&[(name.clone(),bytes)],&edges,&self.outer,None).map_err(|e|e.to_string())?!=dm_store::Commit::Applied{return Err("source ownership-index publication conflicted".into());}
    next.push(name);
   }
   if next.len()==1{
    let key=self.records.locator_key(&next[0]);let batch=self.store.read_many_bounded(&[key],36,36,None).map_err(|e|e.to_string())?;
    let witness=batch.witnesses.first().ok_or("source index root witness missing")?;
    let pin=publisher.publish(witness,None).map_err(|e|e.to_string())?;
    self.outer.mark_complete_packed_members(None).map_err(|e|e.to_string())?;
    if std::env::var_os("DM_BUILD_TRACE").is_some(){eprintln!("DM_BUILD_TRACE authored source ownership: immutable_root={} complete_members={} retained_bytes={} lazy_payloads_pinned=true",witness.key.name,self.outer.members().len(),self.retained_bytes());}
    return Ok(Some(pin));
   }
   level=next;
  }
 }
}
fn publish_source_window(selectors:&dm_store::PackedRecords,results:&dm_store::QueryResults,pending:&mut Vec<SourcePublication>,output:&mut AuthoredRows)->Result<(),String>{
    if pending.is_empty(){return Ok(());}
    let ownership=output.ownership.as_mut().ok_or("source publication ownership unavailable")?;
    ownership.flush()?;
    let stage=ownership.local.clone();
    // Transfer buffer ownership between phases; no duplicated source payload tree.
    let inputs:Vec<_>=pending.iter_mut().map(|row|(row.input_name.clone(),std::mem::take(&mut row.input))).collect();
    match selectors.write_many_owned(&inputs,&BTreeMap::new(),&stage,None).map_err(|error|format!("source query input publication failed: {error}"))?{
        dm_store::Commit::Applied=>{},dm_store::Commit::Conflict=>return Err("source query input publication conflict; retry build".into())
    }
    drop(inputs);
    let records:Vec<_>=pending.iter_mut().map(|row|dm_store::QueryResultRecord{key:row.key.clone(),payload:std::mem::take(&mut row.payload),dependencies:vec![selectors.locator_key(&row.input_name)]}).collect();
    let descriptors=results.publish_owned(&records,&stage,None).map_err(|error|format!("source query result publication failed: {error}"))?;
    drop(records);
    if descriptors.len()!=pending.len(){return Err("source query publication descriptor extent mismatch".into());}
    let mut rows=Vec::with_capacity(pending.len());let mut edges=BTreeMap::new();
    for (row,descriptor)in pending.iter().zip(descriptors){
        if descriptor.key()!=row.key{return Err("source query publication descriptor key mismatch".into());}
        output.published(row.start,row.len,&row.key,descriptor.clone())?;
        let selector=format!("selector:{}",row.key);
        edges.insert(selectors.locator_key(&selector),vec![descriptor.locator(),selectors.locator_key(&row.input_name)]);
        let facts=output.pages.get(&row.start).ok_or("source publication roster missing")?.facts.clone();
        rows.push((selector,rmp_serde::to_vec_named(&SourceSelector{descriptor,facts}).map_err(|error|error.to_string())?));
    }
    match selectors.write_many_owned(&rows,&edges,&stage,None).map_err(|error|format!("source query selector publication failed: {error}"))?{
        dm_store::Commit::Applied=>{},dm_store::Commit::Conflict=>return Err("source query selector publication conflict; retry build".into())
    }
    output.ownership.as_mut().ok_or("source publication ownership missing")?.handoff(&rows.iter().map(|(name,_)|name.clone()).collect::<Vec<_>>())?;
    pending.clear();output.trim(output.cache_limit)?;Ok(())
}
impl InvocationQueries {
    fn install_source_row(&mut self,procedure:&PendingProc<'_>,shard:Option<usize>,row:SourceQueryRow) {
        let item=procedure.item as *const Item as usize;
        let Some(shard)=shard.and_then(|key|self.descriptor_cache.get_mut(&key))else{return;};
        if !shard.procedures.contains(&item){return;}
        let value=Arc::new((row.header.path.clone(),row.header.declaration_identity.clone()));
        let charge=row.header.retained_bytes()+std::mem::size_of::<DescriptorValue>()+96+procedure.owner_path.len()+value.0.capacity()+value.1.capacity()+2*std::mem::size_of::<usize>();
        if self.descriptor_bytes.saturating_add(charge)>Self::LIMIT{return;}
        if let Some(old)=shard.rows.remove(&item){shard.bytes=shard.bytes.saturating_sub(old.charge);self.descriptor_bytes=self.descriptor_bytes.saturating_sub(old.charge);}
        shard.rows.insert(item,DescriptorValue{owner:procedure.owner_path.clone(),verb:procedure.verb,value,header:row.header,requires_recipe:row.requires_recipe,charge});
        shard.bytes+=charge;self.descriptor_bytes+=charge;
    }
    fn restore_source_partitions(&mut self,pending:&[PendingProc<'_>],fragments:Option<&[(usize,Arc<AstFile>)]>,frontend:Option<&OutlineSession>,source_debug:Option<&crate::source_debug::SourceDebugIndex<'_>>,shards:&HashMap<usize,usize>)->Result<AuthoredRows,String>{
        let mut output=AuthoredRows::new(pending.len(),self.source_results.clone());
        if let(Some(store),Some(selectors))=(&self.store,&self.source_selectors){output.ownership=Some(SourceOwnership::new(store.clone(),selectors.clone())?);}
        let (Some(frontend),Some(fragments),Some(results),Some(selectors))=(frontend,fragments,self.source_results.clone(),self.source_selectors.clone())else{return Ok(output);};
        let sources:HashMap<_,_>=fragments.iter().map(|(offset,source)|(*offset,source)).collect();
        let mut restored=0usize;let mut derived=0usize;let mut oversized=0usize;let mut unlicensed=0usize;let mut split=0usize;
        let mut publications=Vec::<SourcePublication>::new();let mut publication_bytes=0usize;let mut publication_windows=0usize;let mut admission_windows=0usize;let mut admitted_selectors=0usize;
        // The pending inventory is already source-ordered. A partition never crosses
        // a current immutable chunk and is bounded independently of project size.
        let mut requests=VecDeque::new();let mut next=0;
        while next<pending.len()||!requests.is_empty(){
          let mut planned=Vec::new();let mut planning_bytes=0usize;
          while (next<pending.len()||!requests.is_empty())&&planned.len()<256&&planning_bytes<2*1024*1024{
            if requests.is_empty(){let mut end=next+1;while end<pending.len()&&pending[end].source_offset==pending[next].source_offset&&end-next<512{end+=1;}requests.push_back((next,end));next=end;}
            let (start,end)=requests.pop_front().expect("source partition request exists");
            let offset=pending[start].source_offset;
            let current=&pending[start..end];
            let Some(source)=sources.get(&offset)else{unlicensed+=current.len();continue;};
            let Some(chunk)=frontend.declaration_chunk_identity(offset,source)else{unlicensed+=current.len();continue;};
            let contexts:Vec<_>=current.iter().map(|procedure|(procedure.item.span.start,procedure.item.span.end,&procedure.owner_path,procedure.verb)).collect();
            let context_bytes=current.iter().fold(chunk.len()+128,|bytes,procedure|bytes.saturating_add(procedure.owner_path.len()+64));
            if context_bytes>768*1024{
                if end-start>1{let middle=start+(end-start)/2;requests.push_front((middle,end));requests.push_front((start,middle));split+=1;}else{oversized+=1;}
                continue;
            }
            let input=rmp_serde::to_vec_named(&(chunk,&contexts)).map_err(|error|error.to_string())?.into_boxed_slice().into_vec();
            if input.len()>1024*1024{
                if end-start>1{let middle=start+(end-start)/2;requests.push_front((middle,end));requests.push_front((start,middle));split+=1;}else{oversized+=1;}
                continue;
            }
            let key=crate::content_hash::text(crate::content_hash::compact(b"authored-invocation-shard-v1",&(chunk,&contexts)).ok_or("source query input encoding")?);
            let selector=format!("selector:{key}");let input_name=format!("input:{key}");
            planning_bytes=planning_bytes.saturating_add(input.capacity()+key.capacity()+selector.capacity()+input_name.capacity()+128);
            planned.push(SourceRequest{start,end,offset,key,selector,input_name,input});
          }
          if planned.is_empty(){continue;}admission_windows+=1;
          let store=self.store.clone().ok_or("source planning store unavailable")?;
          let read_stage=store.begin_producer_stage(None).map_err(|error|error.to_string())?;
          let selector_keys=planned.iter().map(|request|selectors.locator_key(&request.selector)).collect::<Vec<_>>();
          let heads=store.read_many_bounded(&selector_keys,36,1024*1024,None).map_err(|error|format!("source selector window heads: {error}"))?;
          if heads.witnesses.len()!=planned.len(){return Err("source selector window witness extent".into());}
          let present=heads.witnesses.iter().map(|head|head.value_digest.is_some()).collect::<Vec<_>>();
          admitted_selectors+=present.iter().filter(|present|**present).count();
          let retained=heads.witnesses.iter().filter(|head|head.value_digest.is_some()).cloned().collect::<Vec<_>>();
          if !retained.is_empty()&&read_stage.retain_named(&retained,None).map_err(|error|error.to_string())?!=dm_store::Commit::Applied{return Err("source selector window ownership conflicted".into());}
          let mut accepted_names=Vec::new();let mut accepted_heads=Vec::new();let mut child_keys=Vec::new();
          let mut planned=planned.into_iter().enumerate();
          loop{
            let current_requests=planned.by_ref().take(4).collect::<Vec<_>>();if current_requests.is_empty(){break;}
            let mut selected_rows=vec![None;current_requests.len()];let mut input_rows=vec![None;current_requests.len()];
            let wanted=current_requests.iter().enumerate().filter_map(|(position,(ordinal,_))|present[*ordinal].then_some(position)).collect::<Vec<_>>();
            // Four1MiB compact rows are consumed immediately. Planning never
            // retains all window payloads, and no full header result is read.
            let names=wanted.iter().map(|position|current_requests[*position].1.selector.clone()).collect::<Vec<_>>();
            let values=selectors.read_many(&names,1024*1024,8*1024*1024,None).map_err(|error|format!("source selector window read: {error}"))?;
            if values.len()!=wanted.len(){return Err("source selector window extent".into());}
            for(position,value)in wanted.iter().zip(values){selected_rows[*position]=Some(value.ok_or("retained source selector missing")?);}
            let names=wanted.iter().map(|position|current_requests[*position].1.input_name.clone()).collect::<Vec<_>>();
            let values=selectors.read_many(&names,1024*1024,8*1024*1024,None).map_err(|error|format!("source input window read: {error}"))?;
            if values.len()!=wanted.len(){return Err("source input window extent".into());}
            for(position,value)in wanted.iter().zip(values){input_rows[*position]=Some(value.ok_or("located source query input missing")?);}
            for((ordinal,request),(selected,receipt))in current_requests.into_iter().zip(selected_rows.into_iter().zip(input_rows)){
            let SourceRequest{start,end,offset,key,selector,input_name,input}=request;
            let current=&pending[start..end];
            let locator=None;
            let partition=if let Some(bytes)=selected{
                let receipt=receipt.ok_or("located source query input missing")?;
                if receipt!=input{return Err("source query producer input mismatch".into());}
                let selected:SourceSelector=rmp_serde::from_slice(&bytes).map_err(|error|format!("invalid source query roster: {error}"))?;
                if selected.descriptor.key()!=key||selected.facts.len()!=current.len(){return Err("source query roster identity/extent mismatch".into());}
                for(procedure,fact)in current.iter().zip(&selected.facts){if fact.owner!=procedure.owner_path||fact.verb!=procedure.verb{return Err("source query roster current context mismatch".into());}}
                accepted_heads.push(heads.witnesses[ordinal].clone());
                child_keys.push(selectors.locator_key(&input_name));child_keys.push(selected.descriptor.locator());
                accepted_names.push(selector);
                output.insert_addressed(start,key.clone(),selected)?;restored+=current.len();continue;
            }else{
                let mut rows=Vec::with_capacity(current.len());let mut decoded_bytes=0usize;
                for procedure in current{
                    let (_,requires_recipe,header)=self.descriptor(procedure,shards.get(&offset).copied()).map_err(|reason|source_error(source_debug,procedure.span().start,&procedure.item.header,&reason))?;
                    let mut header=(*header).clone();header.body_digest=frontend.procedure_digest_at(procedure.span()).map(str::to_owned);
                    decoded_bytes=decoded_bytes.saturating_add(header.retained_bytes()+std::mem::size_of::<SourceQueryRow>());
                    rows.push(SourceQueryRow{header:Arc::new(header),requires_recipe});
                    if decoded_bytes>1024*1024{break;}
                }
                if decoded_bytes>1024*1024{
                    if end-start>1{let middle=start+(end-start)/2;requests.push_front((middle,end));requests.push_front((start,middle));split+=1;}else{oversized+=1;}
                    continue;
                }
                let partition=SourceQueryPartition{key:key.clone(),rows};
                let bytes=rmp_serde::to_vec_named(&partition).map_err(|error|error.to_string())?.into_boxed_slice().into_vec();
                if bytes.len()>1024*1024{
                    if end-start>1{let middle=start+(end-start)/2;requests.push_front((middle,end));requests.push_front((start,middle));split+=1;}else{oversized+=1;}
                    continue;
                }
                let charge=input.capacity()+bytes.capacity()+key.capacity()+input_name.capacity()+256;
                if publication_bytes.saturating_add(charge)>3*1024*1024||publications.len()>=1024{
                    publish_source_window(&selectors,&results,&mut publications,&mut output)?;publication_windows+=1;publication_bytes=0;
                }
                publication_bytes=publication_bytes.saturating_add(charge);
                publications.push(SourcePublication{start,len:current.len(),key:key.clone(),input_name,input,payload:bytes});
                derived+=current.len();partition
            };
            if partition.key!=key||partition.rows.len()!=current.len(){return Err("source query partition extent mismatch".into());}
            for (procedure,row)in current.iter().zip(&partition.rows){
                if row.header.owner!=procedure.owner_path||row.header.verb!=procedure.verb{return Err("source query authored context mismatch".into());}
                self.install_source_row(procedure,shards.get(&offset).copied(),SourceQueryRow{header:Arc::clone(&row.header),requires_recipe:row.requires_recipe});
            }
            output.insert(start,Arc::new(partition),locator)?;
            }
          }
          if !accepted_names.is_empty(){
            let children=store.read_many_bounded(&child_keys,36,1024*1024,None).map_err(|error|format!("source dependency window heads: {error}"))?;
            if children.witnesses.len()!=child_keys.len()||children.witnesses.iter().any(|head|head.value_digest.is_none()){return Err("source window dependency missing".into());}
            accepted_heads.extend(children.witnesses);
            let ownership=output.ownership.as_mut().ok_or("source window ownership unavailable")?;
            if ownership.local.retain_named(&accepted_heads,None).map_err(|error|error.to_string())?!=dm_store::Commit::Applied{return Err("source validated window ownership conflicted".into());}
            ownership.handoff(&accepted_names)?;
          }
          drop(read_stage);
        }
        if !publications.is_empty(){publish_source_window(&selectors,&results,&mut publications,&mut output)?;publication_windows+=1;}
        if std::env::var_os("DM_BUILD_TRACE").is_some(){eprintln!("DM_BUILD_TRACE immutable source query partitions: restored_rows={restored} derived_rows={derived} oversized_partitions={oversized} unlicensed_source_rows={unlicensed} split_partitions={split} publication_windows={publication_windows} admission_windows={admission_windows} admitted_selectors={admitted_selectors}");}
        Ok(output)
    }
}

impl InvocationQueries {
 fn complete_authored_rows(&mut self,output:&mut AuthoredRows,pending:&[PendingProc<'_>],source_debug:Option<&crate::source_debug::SourceDebugIndex<'_>>,frontend:Option<&OutlineSession>,shards:&HashMap<usize,usize>)->Result<(),String>{
  let results=self.source_results.clone();let selectors=self.source_selectors.clone();
  let mut publications=Vec::new();let mut publication_bytes=0usize;let mut derived=0usize;let mut next=0;
  while next<pending.len(){
   if let Ok((start,page))=output.page(next){next=start+page.len;continue;}
   let start=next;let next_page=output.pages.range(start..).next().map_or(pending.len(),|(start,_)|*start);
   let mut rows=Vec::new();let mut bytes=0usize;
   while next<next_page&&rows.len()<512{
    let procedure=&pending[next];let(_,requires_recipe,header)=self.descriptor(procedure,shards.get(&procedure.source_offset).copied()).map_err(|reason|source_error(source_debug,procedure.span().start,&procedure.item.header,&reason))?;
    let mut header=(*header).clone();header.body_digest=frontend.and_then(|frontend|frontend.procedure_digest_at(procedure.span())).map(str::to_owned);
    let charge=header.retained_bytes()+std::mem::size_of::<SourceQueryRow>();
    if !rows.is_empty()&&bytes.saturating_add(charge)>768*1024{break;}
    if charge>1024*1024{return Err("one authored producer row exceeds bounded result transport".into());}
    bytes+=charge;rows.push(SourceQueryRow{header:Arc::new(header),requires_recipe});next+=1;derived+=1;
   }
   let input=rmp_serde::to_vec_named(&rows).map_err(|error|error.to_string())?.into_boxed_slice().into_vec();
   let key=crate::content_hash::text(crate::content_hash::compact(b"current-authored-producer-output-v1",&rows).ok_or("authored producer output encoding")?);
   let partition=SourceQueryPartition{key:key.clone(),rows};let len=partition.rows.len();
   if let (Some(results),Some(selectors))=(&results,&selectors){
    let payload=rmp_serde::to_vec_named(&partition).map_err(|error|error.to_string())?.into_boxed_slice().into_vec();if input.len()>1024*1024||payload.len()>1024*1024{return Err("authored producer transport exceeds bounded row".into());}
    let input_name=format!("input:{key}");let charge=input.capacity()+payload.capacity()+key.capacity()+input_name.capacity()+256;
    if publication_bytes.saturating_add(charge)>3*1024*1024||publications.len()>=1024{publish_source_window(selectors,results,&mut publications,output)?;publication_bytes=0;}
    publication_bytes+=charge;publications.push(SourcePublication{start,len,key:key.clone(),input_name,input,payload});
   }
   output.insert(start,Arc::new(partition),None)?;
  }
  if let (Some(results),Some(selectors))=(&results,&selectors){publish_source_window(selectors,results,&mut publications,output)?;}
  if std::env::var_os("DM_BUILD_TRACE").is_some(){eprintln!("DM_BUILD_TRACE direct authored producer fallback: derived_once_rows={derived}");}
  Ok(())
 }
}
