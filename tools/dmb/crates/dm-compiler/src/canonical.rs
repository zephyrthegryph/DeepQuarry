//! Persistent canonical project state. Semantic identities exclude allocation
//! history and source offsets; each output generation receives fresh table IDs.
use super::*;
use dm_store::{Change, Key, Store};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::sync::{
    atomic::{AtomicUsize, Ordering},
    Mutex, OnceLock,
};

#[path = "skeleton_fragments.rs"]
mod skeleton_fragments;
#[path = "declaration_base.rs"]
mod declaration_base;
pub(super) use declaration_base::{DeclarationBase, declaration_base_key, declaration_base_key_fragments};
#[path = "declaration_delta.rs"]
mod declaration_delta;
#[path = "owner_binding_queries.rs"]
mod owner_binding_queries;
#[path = "invocation_queries.rs"]
mod invocation_queries;
pub(super) use invocation_queries::{InvocationQueries, MetadataContext, InvocationGroupRows};
pub(super) use owner_binding_queries::{OwnerBindingQueries,OwnerFieldTypes,ClassBindingReceipt,BindingReceiptFrontier,NamedDirectory};
pub(super) use owner_binding_queries::NamedFieldRecipe;
pub(super) use declaration_delta::DeclarationInputs;


#[derive(Clone, Serialize, Deserialize)]
pub(super) struct OwnedPendingProc {
    pub owner: Option<u32>,
    pub owner_path: Arc<str>,
    pub verb: bool,
}

/// Immutable wire lookup recipe. The decoded maps duplicate DMB text and are
/// only needed while allocating a generation, not while retaining a frontend.
#[derive(Clone,Serialize,Deserialize)]
pub(super) enum StringIndexRecipe {
    Indexed(Arc<StringIndexDirectory>),
}
/// Exact lookup IDs borrow the matching physical string payload at consumption.
#[derive(Clone,Serialize,Deserialize)]
pub(super) struct StringIndexDirectory{
    version:u8,#[serde(deserialize_with="bounded_literal_ids")] literals:Vec<u32>,
    #[serde(default)]source_count:Option<usize>,#[serde(default)]source_identity:Option<[u8;32]>,
    maps:[BTreeMap<String,u32>;4],special:Option<u32>,
}
fn bounded_literal_ids<'de,D:serde::Deserializer<'de>>(d:D)->Result<Vec<u32>,D::Error>{
 struct Ids;impl<'de>serde::de::Visitor<'de> for Ids{type Value=Vec<u32>;fn expecting(&self,f:&mut std::fmt::Formatter)->std::fmt::Result{write!(f,"bounded literal ID directory")}
 fn visit_seq<A:serde::de::SeqAccess<'de>>(self,mut seq:A)->Result<Self::Value,A::Error>{let mut rows=Vec::new();while let Some(row)=seq.next_element()?{if rows.len()>=2_000_000{return Err(serde::de::Error::custom("literal ID count bound"));}rows.push(row);}Ok(rows)}}d.deserialize_seq(Ids)
}
impl StringIndexRecipe {
    pub(super) fn capture(index:StringIndex,image:&impl AssemblyImage)->Result<Self,String>{
        if image.string_count()>2_000_000{return Err("literal source row bound".into());}
        let source=persistent_strings::LiteralLookup::from_image(image)?;
        if source.identity()!=index.0.identity(){return Err("literal lookup producer/image identity mismatch".into());}
        Ok(Self::Indexed(Arc::new(StringIndexDirectory{version:2,literals:Vec::new(),source_count:Some(image.string_count()),source_identity:Some(source.identity()),maps:[index.1.into_iter().collect(),index.2.into_iter().collect(),index.3.into_iter().collect(),index.4.into_iter().collect()],special:index.5})))
    }
    pub(super) fn decode_for(&self,image:&impl AssemblyImage)->Result<StringIndex,String>{
        let Self::Indexed(directory)=self;
        if directory.version!=2||directory.literals.len()>2_000_000{return Err("literal index directory shape".into());}
        let lookup=persistent_strings::LiteralLookup::from_image(image)?;
        if !directory.literals.is_empty()||directory.source_count!=Some(image.string_count())||directory.source_identity!=Some(lookup.identity()){return Err("literal source producer identity mismatch".into());}
        Ok(StringIndex(lookup,directory.maps[0].iter().map(|(key,id)|(key.clone(),*id)).collect(),directory.maps[1].iter().map(|(key,id)|(key.clone(),*id)).collect(),directory.maps[2].iter().map(|(key,id)|(key.clone(),*id)).collect(),directory.maps[3].iter().map(|(key,id)|(key.clone(),*id)).collect(),directory.special,None,None))
    }
    fn resident_bytes(&self)->usize {
        match self {
            Self::Indexed(directory)=>std::mem::size_of::<StringIndexDirectory>()+64+directory.literals.capacity()*4+directory.maps.iter().flat_map(|map|map.keys()).map(|key|key.capacity()+80).sum::<usize>(),
        }
    }
}

#[derive(Clone, Serialize, Deserialize)]
pub(super) struct SkeletonMetadata {
    pub strings: StringIndexRecipe,
    pub proc_paths: ProcPaths,
    pub class_paths: ClassPaths,
    pub pending: Vec<OwnedPendingProc>,
    pub dynamic: Vec<PendingDynamic>,
    #[serde(default)] pub source_backed_initializers:bool,
    pub initializers: Vec<initializer_pipeline::InitializerRecipe>,
    pub modified_initializers: Vec<initializer_pipeline::InitializerRecipe>,
    pub initializer_globals: Globals,
    pub global_proc_ids: ProcedureIds,
    pub shared: Arc<SharedLowerBindings>,
    pub invocations: Vec<InvocationPlan>,
    #[serde(default)] pub invocation_groups:Vec<(usize,usize,String)>,
}

#[derive(Clone, Serialize, Deserialize)]
pub(super) struct InvocationTemplate {
    pub path: String,
    pub params: Vec<ParsedParameter>,
    pub metadata: Arc<ProcMetadata>,
    pub bindings: Arc<InvocationOverlay>,
    pub frame_digest: String,
    pub statics: Vec<String>,
    pub declaration_identity: String,
    pub inherited_identity: String,
    #[serde(skip)] pub source_lease:Option<Arc<dm_output::retained_memory::AllocationReservation>>,
}

/// Only allocation-dependent static slots belong to a physical invocation.
#[derive(Clone, Serialize, Deserialize)]
pub(super) struct InvocationPlan {
    pub template: TemplateSource,
    #[serde(default)] pub authored_header:Option<Arc<invocation_queries::AuthoredInvocationHeader>>,
    #[serde(default)] pub authored_receipt:Option<invocation_queries::AuthoredSourceReceipt>,
    pub static_ids: HashMap<String, u32>,
}
impl std::ops::Deref for InvocationPlan {
    type Target = invocation_queries::InvocationProjection;
    fn deref(&self) -> &Self::Target { &self.template }
}
#[derive(Clone)]
pub(super) enum TemplateSource {
    Resident(Arc<InvocationTemplate>,invocation_queries::InvocationProjection),
    Lazy(invocation_queries::invocation_group_source::Handle),
}
impl From<Arc<InvocationTemplate>> for TemplateSource {
    fn from(row:Arc<InvocationTemplate>)->Self{let projection=invocation_queries::InvocationProjection::from_template(&row,String::new());Self::Resident(row,projection)}
}
impl std::ops::Deref for TemplateSource {
    type Target=invocation_queries::InvocationProjection;
    fn deref(&self)->&Self::Target{match self{Self::Resident(_,projection)=>projection,Self::Lazy(handle)=>handle.projection()}}
}
impl Serialize for TemplateSource {
    fn serialize<S:serde::Serializer>(&self,s:S)->Result<S::Ok,S::Error>{match self{Self::Resident(row,_)=>row.serialize(s),Self::Lazy(_)=>Err(serde::ser::Error::custom("lazy invocation requires owned directory transport"))}}
}
impl<'de> Deserialize<'de> for TemplateSource {
    fn deserialize<D:serde::Deserializer<'de>>(d:D)->Result<Self,D::Error>{Ok(Arc::<InvocationTemplate>::deserialize(d)?.into())}
}

/// Retained frames contain only authored invocation overlays. Parameter semantics
/// already live in `params`; empty lowering maps are created only on cache misses.
#[derive(Clone, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub(super) struct InvocationOverlay {
    #[serde(skip_serializing_if = "Option::is_none")]
    current_type_path: Option<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    fields: Vec<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    globals: Vec<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    field_types: Vec<(String, String)>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    global_types: Vec<(String, String)>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    global_procs: Vec<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    hidden_owner_fields: Vec<String>,
}
impl From<LowerBindings> for InvocationOverlay {
    fn from(frame: LowerBindings) -> Self {
        let mut field_types: Vec<_> = frame.field_types.into_iter().collect();
        let mut global_types: Vec<_> = frame.global_types.into_iter().collect();
        field_types.sort();
        global_types.sort();
        Self {
            current_type_path: frame.current_type_path,
            fields: frame.fields.into_iter().collect(),
            globals: frame.globals.into_iter().collect(),
            field_types,
            global_types,
            global_procs: frame.global_procs.into_iter().collect(),
            hidden_owner_fields: frame.hidden_owner_fields.into_iter().collect(),
        }
    }
}
impl InvocationPlan {
    pub(super) fn template_required(&self)->std::io::Result<Arc<InvocationTemplate>>{match &self.template{TemplateSource::Resident(row,_)=>Ok(row.clone()),TemplateSource::Lazy(handle)=>handle.template()}}
    pub(super) fn authored_identity(&self)->Option<([u8;32],Option<&str>)>{if let Some(receipt)=&self.authored_receipt{return Some((receipt.semantic,receipt.body_digest.as_deref()));}self.authored_header.as_ref().map(|header|(header.semantic_identity(),header.body_digest.as_deref()))}
    pub(super) fn authored_owner(&self)->Option<(&str,&str,[u8;32])>{if let Some(receipt)=&self.authored_receipt{return Some((&receipt.path,&receipt.owner,receipt.semantic));}self.authored_header.as_ref().map(|header|(header.path.as_str(),header.owner.as_str(),header.semantic_identity()))}
    pub(super) fn authored_body_digest(&self)->Option<&str>{self.authored_receipt.as_ref().and_then(|receipt|receipt.body_digest.as_deref()).or_else(||self.authored_header.as_ref().and_then(|header|header.body_digest.as_deref()))}
    pub(super) fn lower_bindings(&self) -> std::io::Result<LowerBindings> {
        let template=self.template_required()?;
        Ok(LowerBindings {
            current_proc_path: Some(self.path.clone()),
            current_type_path: template.bindings.current_type_path.clone(),
            parameters: template.params.iter().map(|p| p.name.clone()).collect(),
            parameter_type_flags: template.params.iter().map(|p| p.type_flags).collect(),
            parameter_value_sources: template.params.iter().map(|p| p.value_source).collect(),
            parameter_defaults: template.params.iter().map(|p| p.default.clone()).collect(),
            parameter_types: template
                .params
                .iter()
                .filter_map(|p| p.type_path.as_ref().map(|ty| (p.name.clone(), ty.clone())))
                .collect(),
            fields: template.bindings.fields.iter().cloned().collect(),
            globals: template.bindings.globals.iter().cloned().collect(),
            field_types: template.bindings.field_types.iter().cloned().collect(),
            global_types: template.bindings.global_types.iter().cloned().collect(),
            global_procs: template.bindings.global_procs.iter().cloned().collect(),
            hidden_owner_fields: template.bindings.hidden_owner_fields.iter().cloned().collect(),
            ..LowerBindings::default()
        })
    }
}

#[derive(Clone, Serialize, Deserialize)]
pub(super) struct InvocationSyntax {
    pub path: String,
    pub params: Vec<ParsedParameter>,
    pub metadata: ProcMetadata,
    pub statics: Vec<String>,
    #[serde(default)]
    pub frame: Option<(Arc<InvocationOverlay>, String)>,
    pub key: String,
}

/// Source offsets and executable body syntax do not participate in declaration
/// identity. A retained ancestor is significant only to reachability of settings.
pub(super) fn invocation_declaration_projection(items: &[Item]) -> Vec<Item> {
    items.iter().filter_map(|item| {
        let header = item.header.trim();
        let declaration = header.starts_with("set ") ||
            ["var/static/", "var/global/", "var/const/"].iter().any(|prefix| header.starts_with(prefix));
        let children = invocation_declaration_projection(&item.children);
        if !declaration && children.is_empty() { return None; }
        Some(Item { kind: item.kind, header: item.header.clone(), span: item.span, header_span: item.header_span, indent: item.indent, children })
    }).collect()
}

/// Content-addressed declaration fragments survive whole-prefix allocation
/// replay. A new declaration changes only its own signature/settings/static
/// syntax; inherited metadata is an explicit fragment input.
#[derive(Clone,Copy,Default)]
pub(super) struct InvocationCounters {pub signature_hits:usize,pub signature_misses:usize,pub syntax_hits:usize,pub syntax_misses:usize,pub frame_hits:usize,pub frame_misses:usize,pub point_reads:usize,pub batch_records:usize,pub parameter_hits:usize,pub parameter_derived:usize,pub parameter_restored:usize,pub parameter_errors:usize,pub parameter_batches:usize,pub parameter_parse_seconds:f64}
#[derive(Default)]
pub(super) struct InvocationFragments {
    entries: BTreeMap<String, Arc<InvocationSyntax>>,
    signatures: BTreeMap<String, Arc<(String, Vec<ParsedParameter>)>>,
    parameters:BTreeMap<String,Arc<Vec<ParsedParameter>>>,
    parameter_bytes:usize,
    requested_parameters:BTreeMap<String,Arc<Vec<ParsedParameter>>>,
    requested_parameter_bytes:usize,
    parameter_misses:BTreeSet<String>,
    parameter_errors:BTreeMap<String,String>,
    pending: BTreeMap<String, Vec<u8>>,
    pending_bytes: usize,
    store: Option<Store>,
    packed:Option<dm_store::PackedRecords>,
    bytes: usize,
    signature_misses: BTreeSet<String>,
    disk_syntax_ready: bool,
    requested_syntax: BTreeMap<String, Arc<InvocationSyntax>>,
    requested_bytes: usize,
    requested_encoded: BTreeMap<String,Vec<u8>>,
    requested_encoded_bytes: usize,
    requested_signatures: BTreeMap<String, Arc<(String, Vec<ParsedParameter>)>>,
    requested_signature_bytes: usize,
    syntax_misses: BTreeSet<String>,
    handle_misses: BTreeSet<String>,
    window_declarations: HashMap<usize,(String,String)>,
    pub(super) counters: InvocationCounters,
    handles: BTreeMap<[u8;32],[u8;32]>,
}
impl InvocationFragments {
    const LIMIT: usize = 32 * 1024 * 1024;
    fn open(root: &Path) -> Self {
        let mut cache = Self::default();
        cache.store = crate::cache_store::open(root.join("declaration-fragments.redb")).ok();
        cache.packed=cache.store.clone().and_then(|store|dm_store::PackedRecords::new(store,format!("invocation-fragments-packed-v1-{}",env!("DM_EMISSION_FINGERPRINT"))).ok());
        cache.disk_syntax_ready = cache.store.as_ref().and_then(|store|
            store.read_many(&[Key::new("declaration-fragment-ready", Self::namespace())],None).ok())
            .is_some_and(|record|record.values.first().is_some_and(Option::is_some));
        cache
    }
    /// Restore current packed records only, splitting oversized source windows.
    fn read_records(store:&Store,packed:Option<&dm_store::PackedRecords>,keys:&[Key],prefix:&str,max_record:usize,max_bytes:usize,visit:&mut impl FnMut(&Key,Option<Vec<u8>>)) {
        if keys.is_empty(){return;}
        let Some(packed)=packed else {for key in keys{visit(key,None);}return;};
        let names:Vec<_>=keys.iter().map(|key|format!("{prefix}{}",key.name)).collect();
        match packed.read_many(&names,max_record,max_bytes,None) {
            Ok(rows)=>for(key,row)in keys.iter().zip(rows){visit(key,row);},
            Err(error)if error.kind()==std::io::ErrorKind::InvalidInput&&keys.len()>1=>{let middle=keys.len()/2;Self::read_records(store,Some(packed),&keys[..middle],prefix,max_record,max_bytes,visit);Self::read_records(store,Some(packed),&keys[middle..],prefix,max_record,max_bytes,visit);},
            Err(_)=>for key in keys{visit(key,None);}
        }
    }
    fn read_record(&self,key:Key,prefix:&str)->Option<Vec<u8>> {
        let store=self.store.as_ref()?;let mut row=None;
        Self::read_records(store,self.packed.as_ref(),&[key],prefix,1024*1024,1024*1024,&mut |_,bytes|row=bytes);row
    }
    fn parameter_namespace()->String {format!("invocation-parameters-v1-{}",env!("DM_EMISSION_FINGERPRINT"))}
    fn parameter_source(item:&Item)->Result<&str,String> {
        let header=item.header.trim();
        let (_,params)=header.split_once('(').ok_or_else(||format!("unsupported procedure header {header}"))?;
        params.rsplit_once(") as ").map(|(params,_)|params).or_else(||params.strip_suffix(')')).ok_or_else(||format!("unsupported procedure header {header}"))
    }
    fn parameter_key(source:&str)->String {format!("{:x}",Sha256::digest(source.as_bytes()))}
    fn remember_parameters(&mut self,key:String,parameters:Vec<ParsedParameter>) {
        if let Ok(bytes)=rmp_serde::to_vec_named(&parameters) {
            let charge=bytes.len().saturating_mul(3)+key.len()+128;
            if !self.parameters.contains_key(&key)&&self.parameter_bytes.saturating_add(charge)<=8*1024*1024 {
                self.parameter_bytes+=charge;self.parameters.insert(key.clone(),Arc::new(parameters));
            }else if !self.requested_parameters.contains_key(&key)&&self.requested_parameter_bytes.saturating_add(charge)<=8*1024*1024 {
                self.requested_parameter_bytes+=charge;self.requested_parameters.insert(key.clone(),Arc::new(parameters));
            }
            if bytes.len()<=1024*1024 {
                self.queue_pending(format!("parameters:{key}"),bytes);
                if self.pending_bytes>4*1024*1024 {self.flush();}
            }
        }
    }
    fn prefetch_parameters(&mut self,inputs:&[(&Item,&str,bool)]) {
        self.parameter_errors.clear();self.requested_parameters.clear();self.requested_parameter_bytes=0;
        let sources:BTreeMap<_,_>=inputs.iter().filter_map(|(item,_,_)|Self::parameter_source(item).ok().map(|source|(Self::parameter_key(source),source))).collect();
        if let Some(store)=self.store.clone() {
            let packed=self.packed.clone();
            let keys:Vec<_>=sources.keys().filter(|key|!self.parameters.contains_key(*key)&&!self.parameter_misses.contains(*key)).map(|key|Key::new(Self::parameter_namespace(),key)).collect();
            self.counters.batch_records+=keys.len();
            Self::read_records(&store,packed.as_ref(),&keys,"parameters:",1024*1024,8*1024*1024,&mut |key,bytes| {
                if let Some(bytes)=bytes {
                    if let Ok(value)=rmp_serde::from_slice::<Vec<ParsedParameter>>(&bytes) {
                        let charge=bytes.len().saturating_mul(3)+key.name.len()+128;
                        if self.parameter_bytes.saturating_add(charge)<=8*1024*1024 {self.parameter_bytes+=charge;self.parameters.insert(key.name.clone(),Arc::new(value));self.counters.parameter_restored+=1;}
                        else if self.requested_parameter_bytes.saturating_add(charge)<=8*1024*1024 {self.requested_parameter_bytes+=charge;self.requested_parameters.insert(key.name.clone(),Arc::new(value));self.counters.parameter_restored+=1;}
                    }
                }else if self.parameter_misses.len()<128_000 {self.parameter_misses.insert(key.name.clone());}
            });
        }
        let missing:Vec<_>=sources.into_iter().filter(|(key,_)|!self.parameters.contains_key(key)&&!self.requested_parameters.contains_key(key)).collect();
        let limits=crate::work::WorkLimits::configured();
        let budget=limits.max_active_bytes.min(16*1024*1024);
        let estimate=|input:&(String,&str)|input.1.len().saturating_mul(8).saturating_add(1024);
        let mut start=0;
        while start<missing.len() {
            let mut end=start;let mut bytes=0usize;
            while end<missing.len() {
                let cost=estimate(&missing[end]);
                if end>start&&bytes.saturating_add(cost)>budget {break;}
                bytes=bytes.saturating_add(cost);end+=1;
            }
            // Only pure parameter parsing runs in parallel. Publication and all
            // inherited metadata/static allocation remain source ordered.
            let parse_started=std::time::Instant::now();
            let result=crate::work::map_ordered(&missing[start..end],limits,estimate,|(_,source)|parse_parameters(source));
            self.counters.parameter_parse_seconds+=parse_started.elapsed().as_secs_f64();self.counters.parameter_batches+=1;
            if let Ok(results)=result {
                for ((key,_),result) in missing[start..end].iter().zip(results) {
                    match result {Ok(value)=>{self.counters.parameter_derived+=1;self.remember_parameters(key.clone(),value);},Err(reason)=>{self.counters.parameter_errors+=1;self.parameter_errors.insert(key.clone(),reason);}}
                }
            }
            start=end;
        }
    }
    fn signature_namespace() -> String {
        format!("invocation-signatures-v2-{}", env!("DM_EMISSION_FINGERPRINT"))
    }
    fn namespace() -> String {
        format!("invocation-syntax-v4-{}", env!("DM_EMISSION_FINGERPRINT"))
    }
    fn handles_namespace() -> String { format!("invocation-syntax-handles-v3-{}",env!("DM_EMISSION_FINGERPRINT")) }
    fn digest_bytes(value:&str)->Option<[u8;32]> {if value.len()!=64{return None;}let mut bytes=[0u8;32];for(index,pair)in value.as_bytes().chunks_exact(2).enumerate(){let digit=|byte:u8|match byte {b'0'..=b'9'=>Some(byte-b'0'),b'a'..=b'f'=>Some(byte-b'a'+10),b'A'..=b'F'=>Some(byte-b'A'+10),_=>None};bytes[index]=(digit(pair[0])?<<4)|digit(pair[1])?;}Some(bytes)}
    fn digest_text(value:&[u8;32])->String {use std::fmt::Write;let mut result=String::with_capacity(64);for byte in value {let _=write!(result,"{byte:02x}");}result}
    fn remember_handle(&mut self,declaration:&str,payload:&str){if let Some((declaration,payload))=Self::digest_bytes(declaration).zip(Self::digest_bytes(payload)){if self.handles.contains_key(&declaration)||self.handles.len()<72_000 {self.handles.insert(declaration,payload);}}}
    pub(super) fn declaration_path(item:&Item,owner:&str,verb:bool)->Result<String,String> {
        let header=item.header.trim();let (raw,params)=header.split_once('(').ok_or_else(||format!("unsupported procedure header {header}"))?;
        if params.rsplit_once(") as ").is_none()&&!params.ends_with(')'){return Err(format!("unsupported procedure header {header}"));}
        let raw=raw.trim_end_matches('/');
        if owner.is_empty(){if !raw.starts_with("/proc/")||raw[6..].contains('/') {return Err(format!("bootstrap only supports global procs: {header}"));}return Ok(raw.into());}
        let marker=if verb {"verb/"}else{"proc/"};
        let name=raw.strip_prefix(marker).or_else(||raw.strip_prefix(&format!("{owner}/{marker}"))).or_else(||raw.strip_prefix(&format!("{owner}/"))).or_else(||(!raw.contains('/')).then_some(raw)).ok_or_else(||format!("unsupported member procedure header {header}"))?;
        if name.is_empty()||name.contains('/'){return Err(format!("unsupported procedure name: {header}"));}
        Ok(if raw==format!("{owner}/{name}"){raw.to_owned()}else if raw==name {format!("{owner}/{name}")}else{format!("{owner}/{marker}{name}")})
    }
    fn declaration_candidate(&self,item:&Item)->Option<Arc<InvocationSyntax>> {
        let (_,declaration)=self.window_declarations.get(&(item as *const Item as usize))?;
        let payload=Self::digest_text(self.handles.get(&Self::digest_bytes(declaration)?)?);
        self.entries.get(&payload).or_else(||self.requested_syntax.get(&payload)).cloned()
    }
    pub(super) fn declaration_key(item:&Item,path:&str)->String {
        fn relevant(node:&Item)->bool {let header=node.header.trim();header.starts_with("set ")||["var/static/","var/global/","var/const/"].iter().any(|prefix|header.starts_with(prefix))||node.children.iter().any(relevant)}
        fn items(hash:&mut Sha256,nodes:&[Item]) {
            hash.update((nodes.iter().filter(|node|relevant(node)).count() as u64).to_le_bytes());
            for item in nodes.iter().filter(|node|relevant(node)) {hash.update([item.kind as u8]);hash.update((item.header.len() as u64).to_le_bytes());hash.update(item.header.as_bytes());items(hash,&item.children);}
        }
        let mut hash=Sha256::new();hash.update(path.as_bytes());hash.update(item.header.as_bytes());
        items(&mut hash,&item.children);
        format!("{:x}",hash.finalize())
    }
    /// A declaration handle selects a candidate, never certifies inherited
    /// settings. `syntax` checks the complete current key, including its base.
    /// The bounded window is consumed immediately by the ordered allocator.
    pub(super) fn prefetch_syntax(&mut self,inputs:&[(&Item,&str,bool)]) {
        self.requested_syntax.clear(); self.requested_bytes=0;
        self.requested_encoded.clear();self.requested_encoded_bytes=0;
        self.window_declarations.clear();
        self.requested_signatures.clear();self.requested_signature_bytes=0;
        let Some(store)=self.store.clone() else {return;};
        let packed=self.packed.clone();
        let mut handles=Vec::new();
        let mut payloads=BTreeSet::new();
        for (item,owner,verb) in inputs {
            let Ok(path)=Self::declaration_path(item,owner,*verb) else {continue;};
            let key=Self::declaration_key(item,&path);
            self.window_declarations.insert(*item as *const Item as usize,(path,key.clone()));
            if let Some(identity)=Self::digest_bytes(&key).and_then(|key|self.handles.get(&key)).map(Self::digest_text) {
                if !self.entries.contains_key(&identity)&&!self.syntax_misses.contains(&identity){payloads.insert(Key::new(Self::namespace(),identity));}
            } else if !self.handle_misses.contains(&key) {handles.push(Key::new(Self::handles_namespace(),key));}
        }
        self.counters.batch_records+=handles.len();
        Self::read_records(&store,packed.as_ref(),&handles,"handle:",128,1024*1024,&mut |key,bytes| {
            if let Some(identity)=bytes.and_then(|bytes|String::from_utf8(bytes).ok()).filter(|identity|identity.len()==64&&identity.bytes().all(|b|b.is_ascii_hexdigit())) {
                self.remember_handle(&key.name,&identity);
                if !self.entries.contains_key(&identity)&&!self.syntax_misses.contains(&identity) {payloads.insert(Key::new(Self::namespace(),identity));}
            } else if self.handle_misses.len()<128_000 {self.handle_misses.insert(key.name.clone());}
        });
        let payloads:Vec<_>=payloads.into_iter().collect();
        self.counters.batch_records+=payloads.len();
        Self::read_records(&store,packed.as_ref(),&payloads,"",1024*1024,8*1024*1024,&mut |key,bytes| {
            if let Some(bytes)=bytes {
                let charge=bytes.len().saturating_mul(3)+key.name.len()+128;
                if self.requested_bytes.saturating_add(charge)<=16*1024*1024 {
                    if let Ok(value)=rmp_serde::from_slice::<InvocationSyntax>(&bytes) {if value.key==key.name {self.requested_bytes+=charge;self.requested_syntax.insert(key.name.clone(),Arc::new(value));}}
                } else {
                    let charge=bytes.len()+key.name.len()+128;
                    if self.requested_encoded_bytes.saturating_add(charge)<=16*1024*1024 {self.requested_encoded_bytes+=charge;self.requested_encoded.insert(key.name.clone(),bytes);}
                }
            } else if self.syntax_misses.len()<128_000 {self.syntax_misses.insert(key.name.clone());}
        });
        let missing:Vec<_>=inputs.iter().copied().filter(|(item,_,_)|self.declaration_candidate(item).is_none()).collect();
        self.prefetch_parameters(&missing);
        self.prefetch_signatures(&missing);
    }
    pub(super) fn prefetch_signatures(&mut self, inputs:&[(&Item,&str,bool)]) {
        let Some(store)=self.store.clone() else {return;};
        let packed=self.packed.clone();
        let keys:Vec<_>=inputs.iter().filter(|(item,_,_)|Self::parameter_source(item).ok().is_none_or(|source|!self.parameters.contains_key(&Self::parameter_key(source))&&!self.requested_parameters.contains_key(&Self::parameter_key(source)))).map(|(item,owner,verb)|crate::lower_cache::shared_binding_fingerprint(&(*owner,*verb,&item.header)))
            .collect::<BTreeSet<_>>().into_iter().filter(|key|!self.signatures.contains_key(key)&&!self.requested_signatures.contains_key(key)&&!self.signature_misses.contains(key)).map(|key|Key::new(Self::signature_namespace(),key)).collect();
        self.counters.batch_records+=keys.len();
        for keys in keys.chunks(4096) {
            Self::read_records(&store,packed.as_ref(),keys,"signature:",1024*1024,8*1024*1024,&mut |key,bytes| {
                if let Some(bytes)=bytes {
                    if let Ok(value)=rmp_serde::from_slice::<(String,Vec<ParsedParameter>)>(&bytes) {
                        let size=bytes.len()*3+key.name.len()+128;
                        if self.bytes.saturating_add(size)<=Self::LIMIT {self.bytes+=size;self.signatures.insert(key.name.clone(),Arc::new(value));}
                        else if self.requested_signature_bytes.saturating_add(size)<=16*1024*1024 {
                            self.requested_signature_bytes+=size;self.requested_signatures.insert(key.name.clone(),Arc::new(value));
                        }
                    }
                } else if self.signature_misses.len()<128_000 {self.signature_misses.insert(key.name.clone());}
            });
        }
    }
    pub(super) fn signature(
        &mut self,
        item: &Item,
        owner: &str,
        verb: bool,
    ) -> Result<(String, Vec<ParsedParameter>), String> {
        if let Some(candidate)=self.declaration_candidate(item) {
            self.counters.signature_hits+=1;return Ok((candidate.path.clone(),candidate.params.clone()));
        }
        let key = crate::lower_cache::shared_binding_fingerprint(&(owner, verb, &item.header));
        if let Some(value) = self.signatures.get(&key) {
            self.counters.signature_hits+=1;return Ok(value.as_ref().clone());
        }
        if let Some(value)=self.requested_signatures.get(&key) {self.counters.signature_hits+=1;return Ok(value.as_ref().clone());}
        self.counters.signature_misses+=1;
        let source=Self::parameter_source(item)?;
        let parameter_key=Self::parameter_key(source);
        if let Some(reason)=self.parameter_errors.get(&parameter_key){return Err(reason.clone());}
        if let Some(parameters)=self.parameters.get(&parameter_key).or_else(||self.requested_parameters.get(&parameter_key)) {
            self.counters.parameter_hits+=1;
            return Ok((Self::declaration_path(item,owner,verb)?,parameters.as_ref().clone()));
        }

        if !self.signature_misses.contains(&key) {
            self.counters.point_reads+=1;
            if let Some(bytes)=self.read_record(Key::new(Self::signature_namespace(),&key),"signature:") {
                if let Ok(value)=rmp_serde::from_slice::<(String,Vec<ParsedParameter>)>(&bytes) {
                    let size=bytes.len()*3+key.len()+128;
                    if self.bytes.saturating_add(size)<=Self::LIMIT {self.bytes+=size;self.signatures.insert(key.clone(),Arc::new(value.clone()));}
                    return Ok(value);
                }
            }
            if self.signature_misses.len()<128_000 {self.signature_misses.insert(key.clone());}
        }
        let value = member_signature(item, owner, verb)?;
        self.counters.parameter_derived+=1;
        let size = key.len()
            + value.0.len()
            + value
                .1
                .iter()
                .map(|p| {
                    std::mem::size_of::<ParsedParameter>()
                        + p.name.len()
                        + p.type_path.as_ref().map_or(0, String::len)
                        + p.source_expression.as_ref().map_or(0, String::len)
                        + p.default.as_ref().map_or(0, String::len)
                })
                .sum::<usize>()
            + 128;
        if self.bytes + size <= Self::LIMIT {
            self.bytes += size;
            self.signatures.insert(key.clone(), Arc::new(value.clone()));
        } else if self.requested_signature_bytes.saturating_add(size)<=16*1024*1024 {
            self.requested_signature_bytes+=size;
            self.requested_signatures.insert(key.clone(),Arc::new(value.clone()));
        }
        // Persistence is independent of whether the optional decoded cache has
        // room. Large projects must not repeatedly derive the uncached suffix.
        self.remember_parameters(parameter_key,value.1.clone());
        Ok(value)
    }
    pub(super) fn syntax(
        &mut self,
        item: &Item,
        path: &str,
        params: &[ParsedParameter],
        base: ProcMetadata,
    ) -> Result<Arc<InvocationSyntax>, String> {
        // The requested declaration window already hashed settings/statics.
        // Include inherited metadata in the final identity, and only build the
        // projected AST if semantic derivation is actually necessary.
        let declaration_key=self.window_declarations.get(&(item as *const Item as usize))
            .filter(|(cached,_)|cached==path).map(|(_,key)|key.clone())
            .unwrap_or_else(||Self::declaration_key(item,path));
        let mut hash=Sha256::new();hash.update(declaration_key.as_bytes());
        hash.update(serde_json::to_vec(&base).map_err(|e|e.to_string())?);
        let key=format!("{:x}",hash.finalize());
        if let Some(value) = self.entries.get(&key) {
            self.counters.syntax_hits+=1;return Ok(Arc::clone(value));
        }
        if let Some(value)=self.requested_syntax.get(&key) {self.counters.syntax_hits+=1;return Ok(Arc::clone(value));}
        if let Some(bytes)=self.requested_encoded.remove(&key) {
            self.requested_encoded_bytes=self.requested_encoded_bytes.saturating_sub(bytes.len()+key.len()+128);
            if let Ok(value)=rmp_serde::from_slice::<InvocationSyntax>(&bytes) {if value.key==key {self.counters.syntax_hits+=1;return Ok(Arc::new(value));}}
        }
        self.counters.syntax_misses+=1;
        if self.disk_syntax_ready && !self.syntax_misses.contains(&key) {
            self.counters.point_reads+=1;
            if let Some(bytes)=self.read_record(Key::new(Self::namespace(),&key),"") {
                if let Ok(value)=rmp_serde::from_slice::<InvocationSyntax>(&bytes) {
                    let value=Arc::new(value);self.queue_pending(format!("handle:{declaration_key}"),key.as_bytes().to_vec());self.retain(key,Arc::clone(&value),bytes.len());return Ok(value);
                }
            }
        }
        let declarations=invocation_declaration_projection(&item.children);
        let (metadata, mut body) = proc_metadata_from_base(&declarations, base)?;
        let mut statics = Vec::new();
        extract_static_declarations(&mut body, &mut statics);
        let value = Arc::new(InvocationSyntax {
            path: path.to_owned(),
            params: params.to_vec(),
            metadata,
            statics,
            frame: None,
            key: key.clone(),
        });
        if let Ok(bytes) = rmp_serde::to_vec_named(value.as_ref()) {
            let size = bytes.len();
            if size <= 1024 * 1024 {
                self.queue_pending(key.clone(), bytes);
                self.queue_pending(format!("handle:{declaration_key}"),key.as_bytes().to_vec());
                self.retain(key, Arc::clone(&value), size);
                if self.pending_bytes > 4 * 1024 * 1024 {
                    self.flush();
                }
            }
        }
        Ok(value)
    }
    pub(super) fn frame(
        &mut self,
        syntax: &Arc<InvocationSyntax>,
        overlay: InvocationOverlay,
    ) -> (Arc<InvocationOverlay>, String) {
        if let Some((cached, digest)) = &syntax.frame {
            if cached.as_ref() == &overlay {
                self.counters.frame_hits+=1;return (Arc::clone(cached), digest.clone());
            }
        }
        self.counters.frame_misses+=1;
        let overlay = Arc::new(overlay);
        // Hash the immutable semantic fragment directly, without constructing
        // and cloning a complete LowerBindings solely for serialization.
        let digest=crate::lower_cache::shared_binding_fingerprint(&(&syntax.path,&syntax.params,&overlay));
        {
            let mut updated = syntax.as_ref().clone();
            updated.frame = Some((Arc::clone(&overlay), digest.clone()));
            if let Ok(bytes) = rmp_serde::to_vec_named(&updated) {
                // The added immutable frame has a known typed footprint; do
                // not serialize the original syntax a second time to measure it.
                let strings=|values:&[String]|values.iter().map(|value|value.capacity()+std::mem::size_of::<String>()).sum::<usize>();
                let pairs=|values:&[(String,String)]|values.iter().map(|(name,value)|name.capacity()+value.capacity()+std::mem::size_of::<(String,String)>()).sum::<usize>();
                let extra=digest.capacity()+std::mem::size_of::<InvocationOverlay>()+overlay.current_type_path.as_ref().map_or(0,String::capacity)+strings(&overlay.fields)+strings(&overlay.globals)+strings(&overlay.global_procs)+strings(&overlay.hidden_owner_fields)+pairs(&overlay.field_types)+pairs(&overlay.global_types);
                let retained=self.entries.contains_key(&syntax.key);
                let requested_charge=if self.requested_syntax.contains_key(&syntax.key){extra}else{bytes.len().saturating_mul(3)+syntax.key.len()+128};
                if (retained&&self.bytes.saturating_add(extra)<=Self::LIMIT)
                    || (!retained&&self.requested_bytes.saturating_add(requested_charge)<=16*1024*1024) {
                    if retained {self.bytes+=extra;self.entries.insert(syntax.key.clone(),Arc::new(updated));}
                    else {self.requested_bytes+=requested_charge;self.requested_syntax.insert(syntax.key.clone(),Arc::new(updated));}
                }
                // Portable frame artifacts must survive even when the optional
                // decoded cache is full. Otherwise uncached suffixes repeatedly
                // restore frame-less syntax and rederive their frame every edit.
                if bytes.len()<=1024*1024 {
                    self.queue_pending(syntax.key.clone(),bytes);
                    if self.pending_bytes>4*1024*1024 {self.flush();}
                }
            }
        }
        (overlay, digest)
    }
    fn release_decoded(&mut self) {
        self.flush();
        if let Some(packed)=&self.packed{packed.clear_index_cache();}
        self.entries.clear();self.signatures.clear();self.bytes=0;
        self.parameters.clear();self.parameter_bytes=0;self.parameter_errors.clear();self.requested_parameters.clear();self.requested_parameter_bytes=0;
        self.requested_syntax.clear();self.requested_bytes=0;
        self.requested_encoded.clear();self.requested_encoded_bytes=0;
        self.requested_signatures.clear();self.requested_signature_bytes=0;
        self.window_declarations.clear();
    }
    fn retain(&mut self, key: String, value: Arc<InvocationSyntax>, wire_bytes: usize) {
        let size = wire_bytes.saturating_mul(2) + key.len() + 128;
        if self.bytes.saturating_add(size) <= Self::LIMIT {
            self.bytes += size;
            self.entries.insert(key, value);
        }
    }
    fn queue_pending(&mut self,key:String,bytes:Vec<u8>) {
        if self.pending.len()>=60_000 {self.flush();}
        if let Some(handle)=key.strip_prefix("handle:") {if let Ok(payload)=std::str::from_utf8(&bytes){self.remember_handle(handle,payload);}self.handle_misses.remove(handle);}
        else if let Some(parameter)=key.strip_prefix("parameters:") {self.parameter_misses.remove(parameter);}
        else if let Some(signature)=key.strip_prefix("signature:") {self.signature_misses.remove(signature);}
        else {self.syntax_misses.remove(&key);}
        self.pending_bytes=self.pending_bytes.saturating_add(bytes.len());
        if let Some(old)=self.pending.insert(key,bytes) {self.pending_bytes=self.pending_bytes.saturating_sub(old.len());}
    }
    fn flush(&mut self) {
        if self.pending.is_empty(){return;}
        let started=std::time::Instant::now();let records=self.pending.len();let bytes=self.pending_bytes;
        let Some(store) = &self.store else {
            self.pending.clear();self.pending_bytes=0;
            return;
        };
        let applied=if let Some(packed)=&self.packed {
            let records:Vec<_>=std::mem::take(&mut self.pending).into_iter().collect();
            packed.write_many(&records,None).is_ok_and(|commit|commit==dm_store::Commit::Applied)
        }else {false}
        ;
        if applied&&!self.disk_syntax_ready {
            if store.commit(&[],&[Change::Put(Key::new("declaration-fragment-ready",Self::namespace()),vec![1])],None).is_ok_and(|commit|commit==dm_store::Commit::Applied){self.disk_syntax_ready=true;}
        }
        // These are rebuildable optional artifacts; persistent contention or I/O
        // failure cannot grow a pending queue beyond its bounded publication.
        self.pending.clear();self.pending_bytes=0;
        if started.elapsed().as_millis()>100&&std::env::var_os("DM_BUILD_TRACE").is_some(){eprintln!("DM_BUILD_TRACE slow invocation publication: records={records} bytes={bytes} {:.3}s",started.elapsed().as_secs_f64());}
    }
    fn resident_bytes(&self) -> usize {
        self.bytes+self.parameter_bytes+self.requested_parameter_bytes
            + self.parameter_errors.iter().map(|(key,reason)|key.capacity()+reason.capacity()+96).sum::<usize>()
            + self.parameter_misses.len()*128
            + self.packed.as_ref().map_or(0,dm_store::PackedRecords::retained_index_bytes)
            + self.handles.len()*112
            + self.requested_bytes + self.requested_encoded_bytes + self.requested_signature_bytes
            + (self.syntax_misses.len()+self.handle_misses.len())*128
            + self
                .pending
                .iter()
                .map(|(key, bytes)| key.capacity() + bytes.capacity() + 128)
                .sum::<usize>()
    }
    fn release_requested(&mut self) {
        self.requested_parameters.clear();self.requested_parameter_bytes=0;self.parameter_errors.clear();
        self.requested_syntax.clear();self.requested_bytes=0;
        self.requested_encoded.clear();self.requested_encoded_bytes=0;
        self.requested_signatures.clear();self.requested_signature_bytes=0;
    }
}

#[derive(Default)]
pub(super) struct OwnerFrameQueries {
    snapshot_revision: String,
    current: HashMap<u32, (String, Arc<dm_codegen_byond::OwnerLowerBindings>,usize)>,
    current_bytes: usize,
    records: BTreeMap<String, (String, Arc<dm_codegen_byond::OwnerLowerBindings>, usize)>,
    bytes: usize,
    store: Option<Store>,
    pending: BTreeMap<String, Vec<u8>>,
    pending_bytes: usize,
}
#[derive(Serialize, Deserialize)]
struct OwnerFrameWire {
    path: String,
    identity: String,
    parent_identity: Option<String>,
    local: dm_codegen_byond::OwnerLowerBindings,
}
impl OwnerFrameQueries {
    const LIMIT: usize = 16 * 1024 * 1024;
    fn namespace() -> String {
        format!("owner-frame-recipes-v2-{}", env!("DM_EMISSION_FINGERPRINT"))
    }
    fn compose(parent:Option<&Arc<dm_codegen_byond::OwnerLowerBindings>>,local:&dm_codegen_byond::OwnerLowerBindings)->Arc<dm_codegen_byond::OwnerLowerBindings> {
        let mut frame=parent.map(|frame|frame.as_ref().clone()).unwrap_or_default();
        // im inserts can copy a shared tree path even for equal entries. Keep
        // inherited roots intact when local recipes repeat builtin inventories.
        for name in &local.fields {
            if !frame.fields.contains(name) { frame.fields.insert(name.clone()); }
        }
        for (name,ty) in &local.field_types {
            if frame.field_types.get(name) != Some(ty) {
                frame.field_types.insert(name.clone(),ty.clone());
            }
        }
        Arc::new(frame)
    }
    fn charge(path: &str, identity: &str, frame: &dm_codegen_byond::OwnerLowerBindings) -> usize {
        path.len()
            + identity.len()
            + 128
            + frame
                .fields
                .iter()
                .map(|name| name.len() + 64)
                .sum::<usize>()
            + frame
                .field_types
                .iter()
                .map(|(name, ty)| name.len() + ty.len() + 96)
                .sum::<usize>()
    }
    fn open(root: &Path) -> Self {
        let mut queries = Self::default();
        queries.store = crate::cache_store::open(root.join("declaration-fragments.redb")).ok();
        queries
    }
    fn flush(&mut self) {
        let Some(store) = &self.store else {
            self.pending.clear();
            self.pending_bytes = 0;
            return;
        };
        let changes: Vec<_> = self
            .pending
            .iter()
            .map(|(key, bytes)| Change::Put(Key::new(Self::namespace(), key), bytes.clone()))
            .collect();
        if store.commit(&[], &changes, None).is_ok() {
            self.pending.clear();
            self.pending_bytes = 0;
        }
    }
    fn resident_bytes(&self) -> usize {
        // Current and cross-revision indexes borrow the same immutable frames.
        // Charge their payload once, while charging each index entry separately.
        let mut seen=HashSet::new();
        let mut bytes=self.pending.iter().map(|(key,bytes)|key.capacity()+bytes.capacity()+128).sum::<usize>();
        for (path,(identity,frame,charge)) in &self.records {
            bytes+=path.capacity()+identity.capacity()+128;
            if seen.insert(Arc::as_ptr(frame) as usize) {bytes+=*charge;}
        }
        for (identity,frame,charge) in self.current.values() {
            bytes+=identity.capacity()+96;
            if seen.insert(Arc::as_ptr(frame) as usize) {bytes+=*charge;}
        }
        bytes
    }
    /// Resolved ancestor memoization is needed during a generation, but its
    /// unbounded inventory must not survive publication and evict the frontend.
    pub(super) fn release_generation(&mut self) {
        self.current.clear();self.current.shrink_to_fit();self.current_bytes=0;
    }
    pub(super) fn bind_revision(&mut self, revision: &str) {
        if self.snapshot_revision != revision {
            self.snapshot_revision = revision.to_owned();
            self.current.clear();
            self.current_bytes = 0;
        }
    }
    fn retain_current(
        &mut self,
        owner: u32,
        identity: &str,
        frame: &Arc<dm_codegen_byond::OwnerLowerBindings>,
        charge:usize,
    ) {
        // A generation must memoize every resolved owner. Capping this map
        // repeats ancestry resolution for every procedure after saturation.

        if !self.current.contains_key(&owner)
        {
            self.current_bytes += charge;
            self.current
                .insert(owner, (identity.to_owned(), Arc::clone(frame),charge));
        }
    }
    /// A frame depends only on its local field inventory/type annotations and
    /// its parent's resolved frame. Values/defaults and physical table IDs are
    /// deliberately excluded, so unrelated structural edits preserve the query.
    pub(super) fn resolve(
        &mut self,
        owner: u32,
        dmb: &impl dm_output::assembly::AssemblyImage,
        shared: &SharedLowerBindings,
    ) -> Result<Arc<dm_codegen_byond::OwnerLowerBindings>,String> {
        self.resolve_inner(owner, dmb, shared, &mut HashSet::new()).map(|(_,frame)|frame)
    }
    fn resolve_inner(
        &mut self,
        owner: u32,
        dmb: &impl dm_output::assembly::AssemblyImage,
        shared: &SharedLowerBindings,
        visited: &mut HashSet<u32>,
    ) -> Result<(String, Arc<dm_codegen_byond::OwnerLowerBindings>),String> {
        if let Some(value) = self.current.get(&owner) {
            return Ok((value.0.clone(),Arc::clone(&value.1)));
        }
        if !visited.insert(owner) {
            return Ok((String::new(), Arc::new(Default::default())));
        }
        let class = dmb.class(owner as usize).map_err(|error|error.to_string())?;
        let path = String::from_utf8_lossy(&dmb.string_value(class.path_string_id()).map_err(|error|error.to_string())?.ok_or("owner class path missing")?)
            .into_owned();
        let parent = class.parent_class_id();
        let inherited = if parent != 0xffff {
            Some(self.resolve_inner(parent, dmb, shared, visited)?)
        } else {
            None
        };
        let mut local = LowerBindings::default();
        seed_builtin_fields(&path, &mut local);
        let owner_bindings=shared.owner_bindings(&path)?;
        if let Some(types) = owner_bindings.as_ref().map(|guard|&guard.row().types) {
            for (name, ty) in types {
                local
                    .field_types
                    .entry(name.clone())
                    .or_insert_with(|| ty.clone());
            }
        }
        if let Some(fields)=owner_bindings.as_ref().map(|guard|&guard.row().fields) {
            local.fields.extend(fields.iter().cloned());
        } else if let Some(declarations) = dmb.class_variable_declarations(owner as usize).map_err(|error|error.to_string())? {
            for (id, _) in declarations {
                if let Some(name) = dmb.string_value(dmb.variable(id as usize).map_err(|error|format!("owner variable {id}: {error}"))?.name).map_err(|error|error.to_string())? {
                    local
                        .fields
                        .insert(String::from_utf8_lossy(&name).into_owned());
                }
            }
        }
        // Physical class declarations can repeat inherited inventories. Keep
        // only semantic additions/overrides, so descendant roots share the
        // parent allocation rather than replacing it with identical strings.
        if let Some((_,parent))=&inherited {
            local.fields.retain(|name|!parent.fields.contains(name));
            local.field_types.retain(|name,ty|parent.field_types.get(name)!=Some(ty));
        }
        let mut ordered_types: Vec<_> = local.field_types.iter().collect();
        ordered_types.sort_by(|a, b| a.0.cmp(b.0));
        let identity = crate::lower_cache::shared_binding_fingerprint(&(
            &path,
            &local.fields,
            &ordered_types,
            inherited.as_ref().map(|(digest, _)| digest),
        ));
        // Local rows and inherited identity are already derived and validated.
        // A per-owner disk read only repeats these inputs and costs a redb open;
        // persistent root composition is cheaper than restoring a recipe here.
        if let Some((stored, frame, charge)) = self.records.get(&path) {
            if stored == &identity {
                let charge=*charge;
                let frame = Arc::clone(frame);
                self.retain_current(owner, &identity, &frame,charge);
                visited.remove(&owner);
                return Ok((identity, frame));
            }
        }
        let local=dm_codegen_byond::OwnerLowerBindings {
            fields:local.fields.into_iter().collect(),field_types:local.field_types.into_iter().collect(),
        };
        let charge=Self::charge(&path,&identity,&local);
        let frame=Self::compose(inherited.as_ref().map(|(_,frame)|frame),&local);
        if let Some((_, _, old)) = self.records.remove(&path) {
            self.bytes = self.bytes.saturating_sub(old);
        }
        if charge <= Self::LIMIT {
            while self.bytes.saturating_add(charge) > Self::LIMIT {
                let Some(key) = self.records.keys().next().cloned() else {
                    break;
                };
                if let Some((_, _, old)) = self.records.remove(&key) {
                    self.bytes = self.bytes.saturating_sub(old);
                }
            }
            if let Ok(bytes) = serde_json::to_vec(&OwnerFrameWire {
                path: path.clone(),
                identity: identity.clone(),
                parent_identity: inherited.as_ref().map(|(identity,_)|identity.clone()),
                local,
            }) {
                if bytes.len() <= Self::LIMIT / 4 {
                    self.pending_bytes = self.pending_bytes.saturating_add(bytes.len());
                    if let Some(old) = self.pending.insert(identity.clone(), bytes) {
                        self.pending_bytes = self.pending_bytes.saturating_sub(old.len());
                    }
                }
                if self.pending_bytes > 4 * 1024 * 1024 {
                    self.flush();
                }
            }
            self.bytes += charge;
            self.records
                .insert(path, (identity.clone(), Arc::clone(&frame), charge));
        }
        self.retain_current(owner, &identity, &frame,charge);
        visited.remove(&owner);
        Ok((identity, frame))
    }
}

#[path="invocation_directory.rs"]
mod invocation_directory;
pub(super) use invocation_directory::{InvocationDirectory,InvocationHeader,InvocationSummary,InvocationView,argument_helper_key};
pub(crate) use invocation_directory::DescriptorSpanIdentity;

pub(super) struct FrozenSkeleton {
    pub image: dm_output::wire_image::WireImageBuilder,
    pub metadata: SkeletonMetadata,
    resident_charge: AtomicUsize,
    pub(super) invocation_directory:Option<Arc<InvocationDirectory>>,
    pub(super) binding_artifact_identity: OnceLock<[u8;32]>,
    pub(super) manifest_pin:Option<dm_store::RootPin>,
    pub(super) source_pins:Vec<dm_store::RootPin>,
}

impl FrozenSkeleton {
    pub(super) fn refresh_resident_charge(&self) {self.resident_charge.store(skeleton_heap(&self.image,&self.metadata),Ordering::Relaxed);}
    pub(super) fn directory_bytes(&self)->usize {self.invocation_directory.as_ref().map_or(0,|directory|directory.resident_bytes())+self.metadata.shared.lazy_owners.retained_bytes()+self.metadata.shared.lazy_declarations.retained_bytes()+self.manifest_pin.as_ref().map_or(0,dm_store::RootPin::retained_bytes)+self.source_pins.capacity()*std::mem::size_of::<dm_store::RootPin>()+self.source_pins.iter().map(dm_store::RootPin::retained_bytes).sum::<usize>()}
    pub(super) fn publish_invocations(&self,root:&Path,key:&str)->std::io::Result<InvocationDirectory> {
        InvocationDirectory::publish(root,key,&self.metadata.invocations,&self.metadata.invocation_groups)
    }
    pub(super) fn publish_physical_roster(&self,store:&Store,directory:&InvocationDirectory)->std::io::Result<(dm_store::QueryResultDescriptor,dm_store::ProducerStage)>{
        skeleton_fragments::publish_physical_roster(store,&self.metadata.pending,directory)
    }
    pub(super) fn new(mut image: dm_output::wire_image::WireImageBuilder, mut metadata: SkeletonMetadata) -> Self {
        image.freeze_resident_lists();
        // Invocation-local overlays are often identical for every procedure on
        // an owner. Hash by value while retaining one immutable allocation.
        let mut overlays=HashMap::<Arc<InvocationOverlay>,Arc<InvocationOverlay>>::new();
        let mut metadata_values=HashMap::<Arc<ProcMetadata>,Arc<ProcMetadata>>::new();
        for plan in &mut metadata.invocations {
            let TemplateSource::Resident(template,projection)=&mut plan.template else{continue};
            let plan=template.as_ref();
            let shared_metadata=Arc::clone(metadata_values.entry(Arc::clone(&plan.metadata)).or_insert_with(||Arc::clone(&plan.metadata)));
            let shared=Arc::clone(overlays.entry(Arc::clone(&plan.bindings)).or_insert_with(||Arc::clone(&plan.bindings)));
            let mutable=Arc::make_mut(template);mutable.metadata=shared_metadata.clone();mutable.bindings=shared;
            projection.metadata=shared_metadata;
        }
        let charge = skeleton_heap(&image, &metadata);
        Self {
            image,
            metadata,
            resident_charge: AtomicUsize::new(charge),
            invocation_directory:None,
            binding_artifact_identity: OnceLock::new(),
            manifest_pin:None,
            source_pins:Vec::new(),
        }
    }

}

/// Estimate owned heap allocations from decoded structures. JSON duplicates
/// parameter names and decimal encodings; using twice its size caused the pool
/// to evict an otherwise retainable prefix on every edited request.
fn skeleton_heap(image: &dm_output::wire_image::WireImageBuilder, metadata: &SkeletonMetadata) -> usize {
    fn vec_heap<T>(items: &Vec<T>) -> usize {
        items.capacity().saturating_mul(std::mem::size_of::<T>())
    }
    fn map_heap<K, V>(items: &HashMap<K, V>) -> usize {
        items
            .capacity()
            .saturating_mul(std::mem::size_of::<(K, V)>() + 16)
    }
    fn strings(items: &Vec<String>) -> usize {
        vec_heap(items) + items.iter().map(String::capacity).sum::<usize>()
    }
    fn pairs(items: &Vec<(String, String)>) -> usize {
        vec_heap(items)
            + items
                .iter()
                .map(|(a, b)| a.capacity() + b.capacity())
                .sum::<usize>()
    }
    fn text_map(items: &HashMap<String, String>) -> usize {
        map_heap(items)
            + items
                .iter()
                .map(|(a, b)| a.capacity() + b.capacity())
                .sum::<usize>()
    }
    fn id_map(items: &HashMap<String, u32>) -> usize {
        map_heap(items) + items.keys().map(String::capacity).sum::<usize>()
    }
    fn text_set(items: &BTreeSet<String>) -> usize {
        items
            .iter()
            .map(|s| s.capacity() + std::mem::size_of::<String>() + 32)
            .sum()
    }
    fn nested_map(items: &im::OrdMap<String, dm_codegen_byond::CompactMap<String, String>>,census:&mut dm_codegen_byond::AllocationCensus) -> usize {
        items.len()*96
            + items
                .iter()
                .map(|(name, members)| name.capacity() + census.claim(members.allocation_id(),members.storage_bytes() + members.iter().map(|(key,value)|key.capacity()+value.capacity()).sum::<usize>()))
                .sum::<usize>()
    }
    fn nested_set(items: &im::OrdMap<String, dm_codegen_byond::CompactSet<String>>,census:&mut dm_codegen_byond::AllocationCensus) -> usize {
        items.len()*96
            + items
                .iter()
                .map(|(name, members)| name.capacity() + census.claim(members.allocation_id(),members.storage_bytes() + members.iter().map(|value|value.capacity()).sum::<usize>()))
                .sum::<usize>()
    }
    let mut bytes=std::mem::size_of::<FrozenSkeleton>()+image.resident_bytes();
    let image_bytes=bytes;
    bytes += metadata.strings.resident_bytes();
    bytes += metadata.proc_paths.resident_bytes();
    bytes += metadata.class_paths.resident_bytes()
        + metadata.initializer_globals.resident_bytes()
        + metadata.global_proc_ids.resident_bytes();
    // The ordered pending roster shares producer-owned immutable path handles.
    // Charge each backing once; per-row Arc storage is included in vec_heap.
    let mut pending_paths=HashSet::new();
    bytes += vec_heap(&metadata.pending);
    for row in &metadata.pending {
        if pending_paths.insert(Arc::as_ptr(&row.owner_path) as *const () as usize) {
            bytes=bytes.saturating_add(row.owner_path.len()+32);
        }
    }
    bytes += vec_heap(&metadata.dynamic)
        + metadata
            .dynamic
            .iter()
            .map(|p| p.name.capacity() + p.expression.capacity())
            .sum::<usize>();
    for recipes in [&metadata.initializers,&metadata.modified_initializers] {
        bytes+=vec_heap(recipes)+recipes.iter().map(|recipe|recipe.key.path.capacity()+recipe.descriptor.body_digest.capacity()+recipe.descriptor.frame_digest.capacity()+recipe.source.digest.capacity()+recipe.reader.as_ref().and_then(|reader|reader.receiver.as_ref()).map_or(0,String::capacity)+64).sum::<usize>();
    }
    let declaration_bytes=bytes-image_bytes;
    bytes += vec_heap(&metadata.invocations);
    let mut overlay_seen=HashSet::new();
    let mut template_seen=HashSet::new();
    let mut source_stage_seen=HashSet::new();
    let mut proc_metadata_seen=HashSet::new();let mut authored_header_seen=HashSet::new();
    for plan in &metadata.invocations {
        bytes += id_map(&plan.static_ids);if let Some(receipt)=&plan.authored_receipt{bytes+=receipt.retained_bytes();}if let Some(header)=&plan.authored_header{if authored_header_seen.insert(Arc::as_ptr(header) as usize){bytes+=header.retained_bytes();}}
        match &plan.template {
            TemplateSource::Lazy(handle)=>{let pointer=Arc::as_ptr(&handle.source) as usize;if template_seen.insert(pointer){bytes+=handle.source.retained_bytes(&mut source_stage_seen);}continue},
            TemplateSource::Resident(template,projection)=>{bytes+=projection.retained_bytes();if !template_seen.insert(Arc::as_ptr(template) as usize){continue}},
        }
        let TemplateSource::Resident(plan,_)=&plan.template else{unreachable!()};
        bytes += std::mem::size_of::<InvocationTemplate>()
            + plan.declaration_identity.capacity() + plan.inherited_identity.capacity()
            + vec_heap(&plan.statics) + plan.statics.iter().map(String::capacity).sum::<usize>()
            + plan.path.capacity()
            + plan.frame_digest.capacity()
            + vec_heap(&plan.params);
        for param in &plan.params {
            bytes += param.name.capacity()
                + param.type_path.as_ref().map_or(0, String::capacity)
                + param.source_expression.as_ref().map_or(0, String::capacity)
                + param.default.as_ref().map_or(0, String::capacity);
        }
        if proc_metadata_seen.insert(Arc::as_ptr(&plan.metadata) as usize) {
            bytes += std::mem::size_of::<ProcMetadata>()+2*std::mem::size_of::<usize>();
            for value in [&plan.metadata.name,&plan.metadata.description,&plan.metadata.category] {
                bytes += value.as_ref().map_or(0, Vec::capacity);
            }
        }
        let overlay = &plan.bindings;
        if !overlay_seen.insert(Arc::as_ptr(overlay) as usize) {continue;}
        bytes += std::mem::size_of::<InvocationOverlay>()+overlay
            .current_type_path
            .as_ref()
            .map_or(0, String::capacity)
            + strings(&overlay.fields)
            + strings(&overlay.globals)
            + strings(&overlay.global_procs)
            + strings(&overlay.hidden_owner_fields)
            + pairs(&overlay.field_types)
            + pairs(&overlay.global_types);
    }
    let invocation_bytes=bytes-image_bytes-declaration_bytes;
    let shared = &metadata.shared;
    let mut census=dm_codegen_byond::AllocationCensus::default();
    bytes += std::mem::size_of::<SharedLowerBindings>();
    for map in [
        &shared.member_types,
        &shared.member_globals,
        &shared.member_procs,
        &shared.member_proc_return_types,
    ] {
        bytes += nested_map(map,&mut census);
    }
    for set in [&shared.known_member_fields, &shared.known_member_procs] {
        bytes += nested_set(set,&mut census);
    }
    for map in [
        &shared.modified_instances,
        &shared.member_type_fingerprints,
        &shared.global_proc_return_types,
        &shared.field_types,
        &shared.global_types,
        &shared.string_constants,
    ] {
        bytes += text_map(map);
    }
    for set in [&shared.fields, &shared.globals, &shared.global_procs] {
        bytes += text_set(set);
    }
    if let Some(oracle)=&shared.member_global_oracle{bytes+=std::mem::size_of_val(oracle)+oracle.iter().map(|(name,symbol)|name.capacity()+symbol.as_ref().map_or(0,String::capacity)+96).sum::<usize>();}
    bytes += shared.parent_types.iter().map(|(key,value)|key.capacity()+value.capacity()+96).sum::<usize>();
    bytes += id_map(&shared.numeric_constants) + shared.fingerprint.capacity();
    if std::env::var_os("DM_BUILD_TRACE").is_some() {
        eprintln!("DM_BUILD_TRACE skeleton heap components: image={} declaration_metadata={} invocation_templates={} shared_bindings={} total={}",
            image_bytes,declaration_bytes,invocation_bytes,bytes-image_bytes-declaration_bytes-invocation_bytes,bytes);
    }
    bytes
}

fn shared_skeletons() -> &'static Mutex<dm_store::SharedArtifacts<FrozenSkeleton>> {
    static SHARED: OnceLock<Mutex<dm_store::SharedArtifacts<FrozenSkeleton>>> = OnceLock::new();
    SHARED.get_or_init(|| Mutex::new(dm_store::SharedArtifacts::new(256)))
}

/// One state owner per worktree/configuration. Disk stages are content addressed
/// and shared; mutable query identities and source locations stay session local.
#[derive(Default)]
pub(crate) struct CanonicalSession {
    pub graph: crate::ProjectProcedureGraph,
    pub output_validation: byond_dmb::dmb::ReferenceValidationCache,
    pub output_projections: Arc<dm_codegen_byond::relocatable::OutputProjectionCache>,
    pub(super) emission_plans: super::emission_plans::EmissionPlans,
    pub(super) procedure_fragments: super::procedure_fragments::ProcedureFragments,
    pub(super) output_composition:super::output_composition::OutputComposition,
    pub(super) invocation_fragments: InvocationFragments,
    pub(super) invocation_queries: InvocationQueries,
    pub(super) physical_rows:crate::physical_rows::PhysicalRowsDirectory,
    pub(super) physical_projection:crate::physical_projection::Queries,
    pub(super) initializer_sources:initializer_pipeline::InitializerSources,
    pub(super) pending_initializer_ranges:Option<initializer_pipeline::InitializerRangeCohort>,
    pub(super) member_finalization:super::member_finalization::MemberFinalization,
    pub(super) declaration_source_receipts:declaration_base::Receipts,
    pub(super) constant_closures:super::constant_closures::ConstantClosures,
    pub(super) owner_bindings:OwnerBindingQueries,
    pub(super) owner_frames: Arc<Mutex<OwnerFrameQueries>>,
    pub maps: crate::maps::MapInitializerSession,
    pub active_keys: BTreeSet<crate::ProcKey>,
    project: Option<std::path::PathBuf>,
    artifact_root: Option<std::path::PathBuf>,
    configuration: Option<String>,
    skeleton: Option<(String, Arc<FrozenSkeleton>)>,
    declaration_base: Option<(String, declaration_base::EncodedBase)>,
    pub(super) declaration_inputs: Option<DeclarationInputs>,
    pub(super) semantic_declarations: Option<Arc<semantic_declarations::SemanticDeclarations>>,
    pub(super) semantic_artifacts: Option<Arc<semantic_declarations::SemanticArtifactContext>>,
    pub(super) owner_artifacts: Option<Arc<declaration_operations::OwnerArtifactContext>>,
    pub(super) semantic_base_revision: Option<String>,
    pub skeleton_revision: String,
    pub skeleton_hits: usize,
    pub skeleton_misses: usize,
    pub emission_stats: ArtifactReuseStats,
}

/// Optional output accelerators have an independent lifecycle from semantic
/// inputs. This owns the original CodeStore arena; it confers no query authority.
pub(crate) struct OutputResidency {
 project:Option<std::path::PathBuf>,configuration:Option<String>,namespace:Option<String>,
 fragments:super::procedure_fragments::ProcedureFragments,
 composition:super::output_composition::OutputComposition,
}
impl OutputResidency {
 pub(crate) fn resident_bytes(&self)->usize{
  let mut ledger=dm_output::retained_memory::RetainedMemoryLedger::new();let store=self.fragments.code_store();
  if let Some(store)=&store{store.charge_retained(&mut ledger);}self.composition.charge_retained(&mut ledger);
  ledger.bytes().saturating_add(self.fragments.resident_bytes().saturating_sub(store.as_ref().map_or(0,|store|store.resident_bytes())))
   .saturating_add(self.project.as_ref().map_or(0,|path|path.as_os_str().len()*4+64))
   .saturating_add(self.configuration.as_ref().map_or(0,String::capacity)).saturating_add(self.namespace.as_ref().map_or(0,String::capacity))+std::mem::size_of::<Self>()
 }
}
impl CanonicalSession {
    pub(crate) fn detach_output_residency(&mut self)->std::io::Result<OutputResidency>{
        self.procedure_fragments.flush_checked()?;
        self.procedure_fragments.trim_transient();self.procedure_fragments.clear_decoded();
        let namespace=self.procedure_fragments.composition_store().map(|(_,namespace)|namespace);
        Ok(OutputResidency{project:self.project.clone(),configuration:self.configuration.clone(),namespace,
            fragments:std::mem::take(&mut self.procedure_fragments),composition:std::mem::take(&mut self.output_composition)})
    }
    pub(crate) fn restore_output_residency(&mut self,residency:OutputResidency)->bool{
        let namespace=self.procedure_fragments.composition_store().map(|(_,namespace)|namespace);
        if self.project!=residency.project||self.configuration!=residency.configuration||namespace!=residency.namespace{return false;}
        self.procedure_fragments=residency.fragments;self.output_composition=residency.composition;
        self.output_composition.set_parent_code_store(self.procedure_fragments.code_store());true
    }
    pub(super) fn declaration_base(&mut self,key:&str,root:Option<&Path>)->Result<Option<DeclarationBase>,String> {
        let miss=|reason:&str|{if std::env::var_os("DM_BUILD_TRACE").is_some(){eprintln!("DM_BUILD_TRACE declaration base miss: reason={reason} input={key}");}};
        let cached=self.declaration_base.as_ref().filter(|(input,_)|input==key).map(|(_,value)|value.clone());
        let encoded=if let Some(value)=cached {value} else {
            let Some(root)=root else{miss("cache_root_unavailable");return Ok(None);};
            let Some(scope)=self.producer_scope() else{miss("producer_scope_unavailable");return Ok(None);};
            match declaration_base::load(root,key,&scope){
                Ok(Some(value))=>value,
                Ok(None)=>{miss("selector_or_matching_head_absent");return Ok(None);},
                Err(error) if dm_store::source_error::is_required_source_error(&error)=>return Err(format!("declaration base source restore: {error}")),
                Err(error)=>{if std::env::var_os("DM_BUILD_TRACE").is_some(){eprintln!("DM_BUILD_TRACE declaration base miss: reason=optional_load_rejected input={key} error={error}");}return Ok(None);}
            }
        };
        let Some(code)=self.procedure_fragments.code_store() else{miss("code_store_unavailable");return Ok(None);};
        let base=match declaration_base::decode(&encoded,code){
            Ok(base)=>base,
            Err(error) if !dm_store::source_error::is_required_source_error(&error)&&matches!(error.kind(),std::io::ErrorKind::Unsupported|std::io::ErrorKind::WouldBlock)=>{if std::env::var_os("DM_BUILD_TRACE").is_some(){eprintln!("DM_BUILD_TRACE declaration base miss: reason=optional_decode_rejected input={key} error={error}");}return Ok(None);},
            Err(error)=>return Err(format!("declaration base accepted source decode: {error}")),
        };
        self.declaration_base=Some((key.to_owned(),encoded));Ok(Some(base))
    }
    pub(super) fn store_declaration_base(&mut self,key:String,base:&mut DeclarationBase,root:Option<&Path>)->Result<bool,String> {
        let (Some(root),Some(scope))=(root,self.producer_scope()) else{return Ok(false);};
        match declaration_base::encode(base,root,&key,&scope) {
            Ok(encoded)=>{self.declaration_base=Some((key,encoded));Ok(true)},
            Err(error) if dm_store::source_error::is_required_source_error(&error)=>Err(format!("declaration base capture source: {error}")),
            Err(error)=>{if std::env::var_os("DM_BUILD_TRACE").is_some(){eprintln!("DM_BUILD_TRACE optional declaration base publication rejected: {error}");}Ok(false)}
        }
    }
    pub(crate) fn bind_configuration(
        &mut self,
        project: &Path,
        configuration: &str,
        cache_root: Option<&Path>,
    ) {
        let identity = std::fs::canonicalize(project).unwrap_or_else(|_| project.to_owned());
        let root = cache_root
            .map(Path::to_path_buf)
            .unwrap_or_else(|| crate::lower_cache::default_cache_root(project));
        let root_identity=std::fs::canonicalize(&root).unwrap_or_else(|_|root.clone());
        if self.project.as_ref() == Some(&identity)
            && self.configuration.as_deref() == Some(configuration)
            && self.artifact_root.as_ref()==Some(&root_identity)
        {
            return;
        }
        let project_identity = format!("{}\0{configuration}", identity.display());
        self.graph = crate::ProjectProcedureGraph::open(&root, &project_identity);
        self.declaration_inputs = None;
        self.semantic_declarations = None;
        self.semantic_base_revision = None;
        self.maps = crate::maps::MapInitializerSession::open(&root, &project_identity);
        self.skeleton = None;
        self.declaration_base = None;
        self.declaration_source_receipts.clear();
        self.output_validation = Default::default();
        self.bind_output_artifacts(&root,&project_identity);
        self.output_projections =
            Arc::new(dm_codegen_byond::relocatable::OutputProjectionCache::open_with_factory(
                &root,
                env!("DM_EMISSION_FINGERPRINT"),
                crate::cache_store::factory(),
            ));
        self.invocation_fragments = InvocationFragments::open(&root);
        self.invocation_queries = InvocationQueries::open(&root,&project_identity);
        self.physical_rows=crate::physical_rows::PhysicalRowsDirectory::open(&root,&project_identity);
        self.initializer_sources=initializer_pipeline::InitializerSources::open(&root);
        self.member_finalization=super::member_finalization::MemberFinalization::open(&root,&project_identity);
        self.constant_closures=super::constant_closures::ConstantClosures::open(&root);
        self.owner_bindings.bind(&root,&project_identity);
        self.owner_frames = Arc::new(Mutex::new(OwnerFrameQueries::open(&root)));
        const_eval::bind_cache(&root);
        self.semantic_artifacts=semantic_declarations::bind_cache_scoped(&root,&project_identity);
        default_plans::bind_cache(&root);
        declaration_operations::bind(&root);
        self.owner_artifacts=match declaration_operations::OwnerArtifactContext::open(&root,&project_identity){Ok(context)=>Some(context),Err(error)=>{eprintln!("owner artifact context unavailable: {error}");None}};
        self.artifact_root=Some(std::fs::canonicalize(&root).unwrap_or(root));
        self.project = Some(identity);
        self.configuration = Some(configuration.to_owned());
    }

    pub(crate) fn resident_bytes(&self) -> usize {
        // Prefixes with equal content identities share one immutable allocation
        // across sessions. Divide its conservative charge among live Arc owners.
        let mut output_ledger=dm_output::retained_memory::RetainedMemoryLedger::new();
        let code_store=self.procedure_fragments.code_store();
        if let Some(store)=&code_store {store.charge_retained(&mut output_ledger);}
        self.output_composition.charge_retained(&mut output_ledger);
        let fragment_bytes=self.procedure_fragments.resident_bytes().saturating_sub(code_store.as_ref().map_or(0,|store|store.resident_bytes()));
        self.graph
            .resident_bytes()
            .saturating_add(self.declaration_base.as_ref().map_or(0,|(_,value)|value.resident_bytes()))
            .saturating_add(self.maps.resident_bytes())
            .saturating_add(self.declaration_inputs.as_ref().map_or(0,DeclarationInputs::resident_bytes))
            .saturating_add(self.semantic_declarations.as_ref().map_or(0,|model|model.resident_bytes().div_ceil(Arc::strong_count(model).max(1))))
            .saturating_add(self.semantic_artifacts.as_ref().map_or(0,|context|context.resident_bytes().div_ceil(Arc::strong_count(context).max(1))))
            .saturating_add(self.owner_artifacts.as_ref().map_or(0,|context|context.resident_bytes().div_ceil(Arc::strong_count(context).max(1))))
            .saturating_add(self.output_validation.resident_bytes())
            .saturating_add(self.constant_closures.resident_bytes())
            .saturating_add(self.output_projections.resident_bytes())
            .saturating_add(self.emission_plans.resident_bytes())
            .saturating_add(fragment_bytes)
            .saturating_add(output_ledger.bytes())
            .saturating_add(self.invocation_fragments.resident_bytes())
            .saturating_add(self.invocation_queries.resident_bytes())
            .saturating_add(self.declaration_source_receipts.resident_bytes())
            .saturating_add(self.physical_rows.resident_bytes())
            .saturating_add(self.member_finalization.retained_bytes())
            .saturating_add(self.physical_projection.resident_bytes())
            .saturating_add(self.skeleton.as_ref().map_or_else(||self.owner_bindings.resident_bytes(),|(_,prefix)|self.owner_bindings.resident_bytes_excluding(&prefix.metadata.shared)))
            .saturating_add(
                self.owner_frames
                    .lock()
                    .unwrap_or_else(|e| e.into_inner())
                    .resident_bytes(),
            )
            .saturating_add(self.skeleton.as_ref().map_or(0, |(_, prefix)| {
                (prefix.resident_charge.load(Ordering::Relaxed)+prefix.directory_bytes())
                    .div_ceil(Arc::strong_count(prefix).max(1))
            }))
    }
    /// Diagnostic categories use the same resident accounting as the pool;
    /// they never demand producer payloads or reconstruct a metadata graph.
    pub(crate) fn trace_retained_breakdown(&self,stage:&str){
        if std::env::var_os("DM_BUILD_TRACE").is_none(){return;}
        let mut ledger=dm_output::retained_memory::RetainedMemoryLedger::new();
        let code_store=self.procedure_fragments.code_store();
        if let Some(store)=&code_store{store.charge_retained(&mut ledger);}
        self.output_composition.charge_retained(&mut ledger);
        let fragments=self.procedure_fragments.resident_bytes().saturating_sub(code_store.as_ref().map_or(0,|store|store.resident_bytes()));
        let rows=[
            ("graph",self.graph.resident_bytes()),
            ("declaration_base",self.declaration_base.as_ref().map_or(0,|(_,value)|value.resident_bytes())),
            ("maps",self.maps.resident_bytes()),
            ("declaration_inputs",self.declaration_inputs.as_ref().map_or(0,DeclarationInputs::resident_bytes)),
            ("semantic_model",self.semantic_declarations.as_ref().map_or(0,|model|model.resident_bytes().div_ceil(Arc::strong_count(model).max(1)))),
            ("semantic_context",self.semantic_artifacts.as_ref().map_or(0,|context|context.resident_bytes().div_ceil(Arc::strong_count(context).max(1)))),
            ("owner_context",self.owner_artifacts.as_ref().map_or(0,|context|context.resident_bytes().div_ceil(Arc::strong_count(context).max(1)))),
            ("output_validation",self.output_validation.resident_bytes()),
            ("constant_closures",self.constant_closures.resident_bytes()),
            ("output_projections",self.output_projections.resident_bytes()),
            ("emission_plans",self.emission_plans.resident_bytes()),
            ("procedure_fragments",fragments),
            ("output_sources",ledger.bytes()),
            ("invocation_fragments",self.invocation_fragments.resident_bytes()),
            ("invocation_queries",self.invocation_queries.resident_bytes()),
            ("declaration_receipts",self.declaration_source_receipts.resident_bytes()),
            ("physical_rows",self.physical_rows.resident_bytes()),
            ("member_finalization",self.member_finalization.retained_bytes()),
            ("physical_projection",self.physical_projection.resident_bytes()),
            ("owner_bindings",self.skeleton.as_ref().map_or_else(||self.owner_bindings.resident_bytes(),|(_,prefix)|self.owner_bindings.resident_bytes_excluding(&prefix.metadata.shared))),
            ("owner_frames",self.owner_frames.lock().unwrap_or_else(|error|error.into_inner()).resident_bytes()),
            ("frozen_prefix",self.skeleton.as_ref().map_or(0,|(_,prefix)|(prefix.resident_charge.load(Ordering::Relaxed)+prefix.directory_bytes()).div_ceil(Arc::strong_count(prefix).max(1)))),
        ];
        let total=rows.iter().fold(0usize,|sum,(_,bytes)|sum.saturating_add(*bytes));
        eprintln!("DM_BUILD_TRACE canonical retention breakdown: stage={stage} total_bytes={total}");
        for(name,bytes)in rows{eprintln!("DM_BUILD_TRACE canonical retention component: stage={stage} component={name} bytes={bytes}");}
    }
    pub(crate) fn flush_derived(&mut self) {
        self.emission_plans.flush();
        self.procedure_fragments.flush();
        self.invocation_fragments.flush();
        self.invocation_queries.flush();
        self.invocation_fragments.release_requested();
        {
            let mut owners = self.owner_frames.lock().unwrap_or_else(|e| e.into_inner());
            owners.flush();
            owners.release_generation();
        }
        const_eval::flush_cache();
        semantic_declarations::flush_cache();
        default_plans::flush_cache();
        declaration_operations::flush();
        if std::env::var_os("DM_BUILD_TRACE").is_some() {
            eprintln!("DM_BUILD_TRACE canonical retained: frozen={} invocation={} owner={} semantic={} declarations={} maps={}",
                self.skeleton.as_ref().map_or(0,|(_,skeleton)|skeleton.resident_charge.load(Ordering::Relaxed)+skeleton.directory_bytes()),
                self.invocation_fragments.resident_bytes(),
                self.owner_frames.lock().unwrap_or_else(|error|error.into_inner()).resident_bytes(),
                self.semantic_declarations.as_ref().map_or(0,|model|model.resident_bytes()),
                self.declaration_inputs.as_ref().map_or(0,DeclarationInputs::resident_bytes),self.maps.resident_bytes());
            self.trace_retained_breakdown("derived cleanup");
        }
    }
    /// Release duplicated encoding buffers before compact reuse handles and
    /// admitted procedure recipes. The pool can apply stronger pressure later.
    pub(crate) fn release_transient_output_buffers(&mut self) -> usize {
        let before = self.resident_bytes();
        let _ = self.output_projections.flush();
        self.output_projections.clear();
        self.output_validation.clear();
        self.constant_closures.clear();
        self.emission_plans.clear();
        self.invocation_fragments.release_decoded();
        self.procedure_fragments.trim_transient();
        before.saturating_sub(self.resident_bytes())
    }
    /// This compressed replay image is also durable on disk. It is needed only
    /// when declarations change, while admitted procedure rows serve every edit.
    pub(crate) fn release_invocation_admissions(&mut self) -> usize {
        let before=self.resident_bytes();
        self.invocation_fragments.release_decoded();
        self.invocation_queries.release_decoded();
        if let Some((_,prefix))=&self.skeleton {if let Some(directory)=&prefix.invocation_directory {directory.trim();}}
        before.saturating_sub(self.resident_bytes())
    }
    pub(crate) fn release_declaration_replay_buffer(&mut self) -> usize {
        self.declaration_base.take().map_or(0, |(_, value)| value.resident_bytes())
    }
    /// Accepted shared readers retain their own Store, descriptor directory and
    /// root pin. These declaration builders are not consumed during lowering.
    pub(crate) fn release_owner_derivation_caches(&mut self,shared:&SharedLowerBindings)->usize{
        let before=self.resident_bytes();
        self.owner_bindings.release_derivation_caches(shared);
        before.saturating_sub(self.resident_bytes())
    }
    pub(crate) fn release_declaration_builders(&mut self) -> usize {
        let before=self.resident_bytes();
        self.owner_bindings.clear();
        self.declaration_source_receipts.clear();
        before.saturating_sub(self.resident_bytes())
    }
    pub(crate) fn trim_output_recipe_bytes(&mut self, bytes: usize) -> usize {
        let target = self.procedure_fragments.decoded_bytes().saturating_sub(bytes);
        self.procedure_fragments.trim_to(target)
    }
    /// Output projections are expendable accelerators. Retain compact semantic
    /// owner/invocation fragments when releasing output buffers under pressure.
    pub(crate) fn release_auxiliary_caches(&mut self) -> usize {
        let before = self.resident_bytes();
        let _ = self.output_projections.flush();
        self.output_projections.clear();
        self.output_validation.clear();
        self.constant_closures.clear();
        self.declaration_base = None;
        self.declaration_source_receipts.clear();
        self.emission_plans.clear();
        self.physical_rows.clear();
        self.physical_projection.clear();
        self.member_finalization.clear();
        self.procedure_fragments.clear_decoded();
        // These are optional duplicate decoded declaration fragments; frozen
        // plans and addressed disk handles retain the authoritative inputs.
        self.invocation_fragments.release_decoded();
        self.invocation_queries.clear();
        // Compact handles are optional candidate selectors too. Release them
        // under pressure before sacrificing the frontend dependency graph.
        self.invocation_fragments.handles.clear();
        self.owner_bindings.clear();
        before.saturating_sub(self.resident_bytes())
    }
    /// Final pool-pressure fallback drops only the immutable prefix. Procedure
    /// identities, facts and prepared inputs survive its later reconstruction.
    pub(crate) fn release_skeleton(&mut self) -> usize {
        let before = self.resident_bytes();
        self.skeleton = None;
        self.declaration_base = None;
        self.declaration_source_receipts.clear();
        before.saturating_sub(self.resident_bytes())
    }
    /// Both entry points bind one coherent artifact arena and retention owner.
    fn bind_output_artifacts(&mut self,root:&Path,identity:&str){
        self.emission_plans=super::emission_plans::EmissionPlans::open(root,identity);
        self.procedure_fragments=super::procedure_fragments::ProcedureFragments::open(root,identity);
        self.output_composition.bind(self.procedure_fragments.composition_store());
        self.output_composition.set_parent_code_store(self.procedure_fragments.code_store());
    }
    pub(crate) fn producer_scope(&self)->Option<String>{self.project.as_ref().map(|project|match &self.configuration{Some(configuration)=>format!("{}\0{configuration}",project.display()),None=>project.to_string_lossy().into_owned()})}
    pub(crate) fn bind_project(&mut self, project: &Path, cache_root: &Path) {
        let bind_started = std::time::Instant::now();
        let identity = std::fs::canonicalize(project).unwrap_or_else(|_| project.to_owned());
        let root_identity=std::fs::canonicalize(cache_root).unwrap_or_else(|_|cache_root.to_owned());
        if self.project.as_ref() == Some(&identity)&&self.artifact_root.as_ref()==Some(&root_identity) {
            return;
        }
        self.graph = crate::ProjectProcedureGraph::open(cache_root, &identity.to_string_lossy());
        self.declaration_inputs = None;
        self.semantic_declarations = None;
        self.semantic_base_revision = None;
        self.maps =
            crate::maps::MapInitializerSession::open(cache_root, &identity.to_string_lossy());
        self.skeleton = None;
        self.declaration_base = None;
        self.declaration_source_receipts.clear();
        self.output_validation = Default::default();
        self.bind_output_artifacts(cache_root,&identity.to_string_lossy());
        self.output_projections =
            Arc::new(dm_codegen_byond::relocatable::OutputProjectionCache::open_with_factory(
                cache_root,
                env!("DM_EMISSION_FINGERPRINT"),
                crate::cache_store::factory(),
            ));
        self.member_finalization=super::member_finalization::MemberFinalization::open(cache_root,&identity.to_string_lossy());
        self.invocation_fragments = InvocationFragments::open(cache_root);
        self.constant_closures=super::constant_closures::ConstantClosures::open(cache_root);
        self.owner_bindings.bind(cache_root,&identity.to_string_lossy());
        self.owner_frames = Arc::new(Mutex::new(OwnerFrameQueries::open(cache_root)));
        const_eval::bind_cache(cache_root);
        self.semantic_artifacts=semantic_declarations::bind_cache_scoped(cache_root,&identity.to_string_lossy());
        default_plans::bind_cache(cache_root);
        declaration_operations::bind(cache_root);
        self.owner_artifacts=match declaration_operations::OwnerArtifactContext::open(cache_root,&identity.to_string_lossy()){Ok(context)=>Some(context),Err(error)=>{eprintln!("owner artifact context unavailable: {error}");None}};
        self.artifact_root=Some(std::fs::canonicalize(cache_root).unwrap_or_else(|_|cache_root.to_owned()));
        self.project = Some(identity);
        self.configuration = None;
        if std::env::var("DM_BUILD_TRACE").is_ok_and(|value| value != "0") {
            eprintln!("DM_BUILD_TRACE canonical project binding: seconds={:.3}", bind_started.elapsed().as_secs_f64());
        }
    }
    pub(super) fn skeleton(
        &mut self,
        key: &str,
        root: Option<&Path>,
    ) -> Option<Arc<FrozenSkeleton>> {
        if let Some((stored, skeleton)) = &self.skeleton {
            if stored == key {
                self.skeleton_hits += 1;
                return Some(Arc::clone(skeleton));
            }
        }
        // Keep semantic map roots/dependency indexes, but release the obsolete
        // physical image before composing a structural generation. Otherwise
        // old and new declaration table buffers coexist until store() replaces it.
        self.skeleton = None;
        self.declaration_base = None;
        if let Some(value) = shared_skeletons()
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .get(key)
        {
            if let (Some(root),Some(scope))=(root,self.producer_scope()){let _=skeleton_fragments::activate(root,&scope,key,&value);}
            self.skeleton = Some((key.to_owned(), Arc::clone(&value)));
            self.skeleton_revision = key.to_owned();
            self.skeleton_hits += 1;
            return Some(value);
        }
        let scope=self.producer_scope();
        let value = skeleton_fragments::load(root?,scope.as_deref(),key,self.procedure_fragments.code_store()?)?;
        if let (Some(root),Some(scope))=(root,scope.as_deref()){let _=skeleton_fragments::activate(root,scope,key,&value);}
        let value = shared_skeletons()
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .intern(key.to_owned(), value);
        self.skeleton = Some((key.to_owned(), Arc::clone(&value)));
        self.skeleton_revision = key.to_owned();
        self.skeleton_hits += 1;
        Some(value)
    }

    /// The installed producer belongs to the successfully selected current skeleton.
    pub(super) fn current_class_paths(&self) -> Option<super::ClassPaths> {
        self.skeleton.as_ref().filter(|(key,_)| key == &self.skeleton_revision)
            .map(|(_,value)| value.metadata.class_paths.clone())
    }

    pub(super) fn store(
        &mut self,
        key: String,
        mut value: FrozenSkeleton,
        root: Option<&Path>,
    ) -> Arc<FrozenSkeleton> {
        self.invocation_fragments.flush();
        self.owner_frames
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .flush();
        const_eval::flush_cache();
        semantic_declarations::flush_cache();
        default_plans::flush_cache();
        declaration_operations::flush();
        if let (Some(root),Some(scope))=(root,self.producer_scope()){let _=skeleton_fragments::store(root,&scope,&key,&mut value,&self.owner_bindings);}
        let value = shared_skeletons()
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .intern(key.clone(), value);
        self.skeleton_revision = key.clone();
        self.skeleton = Some((key, Arc::clone(&value)));
        self.skeleton_misses += 1;
        value
    }
}

pub(super) fn skeleton_key(
    ast: &dm_syntax::AstFile, modified: &ModifiedTypes, builtins: &[u8], world: &str,
    resource_ids: &HashMap<String,u32>, debug: bool,
) -> String {
    skeleton_key_roots(&[&ast.items],modified,builtins,world,resource_ids,debug,false)
}

pub(super) fn skeleton_key_fragments(
    receipts:&mut declaration_base::Receipts,fragments: &[(usize,Arc<dm_syntax::AstFile>)], modified: &ModifiedTypes,
    builtins: &[u8], world: &str, resource_ids: &HashMap<String,u32>, debug: bool,
) -> String {
    declaration_base::skeleton_fragment_key(receipts,fragments,modified,builtins,world,resource_ids,debug)
}
pub(super) fn visit_allocation_policies(receipts:&mut declaration_base::Receipts,fragments:&[(usize,Arc<dm_syntax::AstFile>)],modified:&ModifiedTypes,consume:&mut dyn FnMut(&declaration_base::OwnerAllocationPolicy)->Result<(),String>)->Result<(),String>{declaration_base::visit_allocation_policies(receipts,fragments,modified,consume)}
pub(super) fn normalize_fragments(receipts:&mut declaration_base::Receipts,fragments:Vec<(usize,Arc<dm_syntax::AstFile>)>,modified:&ModifiedTypes)->Vec<(usize,Arc<dm_syntax::AstFile>)>{declaration_base::normalize_fragments(receipts,fragments,modified)}

fn skeleton_key_roots(
    roots: &[&[Item]], modified: &ModifiedTypes, builtins: &[u8], world: &str,
    resource_ids: &HashMap<String,u32>, debug: bool, virtual_aliases: bool,
) -> String {
    fn node_hash(hash: &mut Sha256,node: &Item,modified: Option<&ModifiedTypes>) {
        let mut header = std::borrow::Cow::Borrowed(node.header.as_str());
        if let Some(modified) = modified.filter(|modified|!modified.aliases.is_empty()) {
            let mut edits=Vec::new();
            for span in modified_spans(&node.header) {
                if let Some(path)=modified.aliases.get(&modified_key(&node.header[span.range()])) { edits.push((span,path)); }
            }
            if !edits.is_empty() { for (span,path) in edits.into_iter().rev() { header.to_mut().replace_range(span.range(),path); } }
        }
        hash.update([node.kind as u8]);
        hash.update((header.len() as u64).to_le_bytes());
        hash.update(header.as_bytes());
        items(hash,&node.children,modified);
    }
    fn items(hash: &mut Sha256,nodes: &[Item],modified: Option<&ModifiedTypes>) {
        hash.update((nodes.len() as u64).to_le_bytes());
        for node in nodes { node_hash(hash,node,modified); }
    }
    let mut hash = Sha256::new();
    hash.update(b"canonical-skeleton-v3\0");
    hash.update(env!("DM_EMISSION_FINGERPRINT").as_bytes());
    hash.update(Sha256::digest(builtins));
    hash.update(world.as_bytes());
    hash.update([u8::from(debug)]);
    let count: usize = roots.iter().map(|nodes| nodes.len()).sum();
    hash.update((count as u64).to_le_bytes());
    for nodes in roots { for node in *nodes { node_hash(&mut hash,node,virtual_aliases.then_some(modified)); } }
    items(&mut hash, &modified.declarations, None);
    // Declaration defaults contain physical resource slots, not payload IDs.
    // A content edit can reuse the skeleton while replacing its archive refs;
    // changes to ordering/deduplication still invalidate the allocation plan.
    let mut resources: Vec<_> = resource_ids.iter().collect();
    resources.sort_by(|a, b| a.0.cmp(b.0));
    for (name, slot) in resources {
        hash.update((name.len() as u64).to_le_bytes());
        hash.update(name.as_bytes());
        hash.update(slot.to_le_bytes());
    }
    format!("{:x}", hash.finalize())
}

#[cfg(test)]
mod tests {
    use super::*;
    const BUILTINS: &[u8] = include_bytes!("../../../fixtures/native_template.bin");

    fn image(
        source: &str,
        frontend: &mut crate::frontend::OutlineSession,
        cache: &mut crate::lower_cache::ProcLoweringCache,
        catalog: Option<&dm_resources::ResourceCatalog>,
    ) -> Vec<u8> {
        let project = PreprocessedProject {
            text: source.to_owned(),
            origins: source
                .lines()
                .enumerate()
                .map(|(line, _)| dm_preprocess::Origin {
                    output_line: line + 1,
                    source_line: line + 1,
                    path: std::path::PathBuf::from("probe.dm").into(),
                })
                .collect(),
            ..Default::default()
        };
        let debug = crate::source_debug::SourceDebugIndex::new(&project, Path::new("."));
        let (dmb, _, _) = emit_global_procs_mode_with_frontend_catalog(
            source,
            BUILTINS,
            "canonical-probe",
            None,
            cache,
            None,
            2,
            Some(frontend),
            catalog,
            Some(&debug),
            None,
        )
        .unwrap();
        dmb.to_bytes().unwrap()
    }

    #[test]
    fn canonical_edit_history_matches_fresh_for_body_and_structural_changes() {
        let original = "var/global/base = 1\n/datum/probe\n    var/field = 2\n    var/static/shared = 3\n/datum/probe/proc/read()\n    var/static/local = 4\n    return field + shared + local + base\n/proc/other()\n    return 9\n";
        let edited_body = original.replace(
            "return field +",
            "var/temporary = 7\n    return temporary + field +",
        );
        let structural =
            format!("var/global/added = 5\n{edited_body}/proc/added()\n    return added\n");
        let changed_default = structural.replace("var/field = 2", "var/field = 8");
        let mut frontend = crate::frontend::OutlineSession::new(None);
        let mut cache = crate::lower_cache::ProcLoweringCache::disabled();
        for source in [
            original,
            &edited_body,
            &structural,
            &changed_default,
            original,
        ] {
            let incremental = image(source, &mut frontend, &mut cache, None);
            let fresh = image(
                source,
                &mut crate::frontend::OutlineSession::new(None),
                &mut crate::lower_cache::ProcLoweringCache::disabled(),
                None,
            );
            assert_eq!(
                incremental, fresh,
                "incremental generation differs for {source}"
            );
        }
        assert!(frontend.canonical.graph.stats().resident_hits > 0);
        assert!(frontend.canonical.skeleton_hits > 0);
    }

    #[test]
    fn canonical_cold_restore_and_asset_content_edit_reuse_declarations() {
        let root = std::env::temp_dir().join(format!(
            "dm-canonical-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        std::fs::create_dir_all(&root).unwrap();
        let source = "/obj/probe\n    icon = 'probe.dmi'\n/proc/read()\n    return 'probe.dmi'\n";
        let mut catalog = dm_resources::ResourceCatalog {
            fingerprint: [1; 32],
            entries: vec![dm_resources::ResourceDescriptor {
                archive_name: "probe.dmi".into(),
                id: 7,
                kind: 2,
                content_digest: [1; 32],
            }],
        };
        let first;
        {
            let mut frontend = crate::frontend::OutlineSession::new(Some(root.clone()));
            frontend.canonical.graph = crate::ProjectProcedureGraph::open(&root, "cold-probe");
            let mut cache = crate::lower_cache::ProcLoweringCache::open(root.clone());
            first = image(source, &mut frontend, &mut cache, Some(&catalog));
            frontend.canonical.graph.flush().unwrap();
        }
        {
            let mut frontend = crate::frontend::OutlineSession::new(Some(root.clone()));
            frontend.canonical.graph = crate::ProjectProcedureGraph::open(&root, "cold-probe");
            let mut cache = crate::lower_cache::ProcLoweringCache::open(root.clone());
            assert_eq!(
                first,
                image(source, &mut frontend, &mut cache, Some(&catalog))
            );
            assert_eq!(frontend.canonical.skeleton_hits, 1);
            assert!(frontend.canonical.graph.stats().disk_hits > 0);
            let misses = frontend.canonical.skeleton_misses;
            // Aggregate pool pressure can leave only semantic candidates and
            // disk handles. The production path must refill code and preserve
            // canonical output when resource content changes afterward.
            frontend.canonical.graph.release_encoded_snapshot();
            frontend.canonical.graph.trim_decoded_to(0);
            catalog.fingerprint = [2; 32];
            catalog.entries[0].id = 8;
            catalog.entries[0].content_digest = [2; 32];
            let edited = image(source, &mut frontend, &mut cache, Some(&catalog));
            let fresh = image(
                source,
                &mut crate::frontend::OutlineSession::new(None),
                &mut crate::lower_cache::ProcLoweringCache::disabled(),
                Some(&catalog),
            );
            assert_eq!(edited, fresh);
            assert_ne!(first, edited);
            assert_eq!(frontend.canonical.skeleton_misses, misses);
        }
        std::fs::remove_dir_all(root).unwrap();
    }
}
