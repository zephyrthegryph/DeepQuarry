//! Disk-backed authored output DAG. Compact handles are independent of decoded
//! procedure bodies; source-order batches fetch only the flat output fragments
//! needed by the current generation. Semantic candidate identities gate reuse.
use std::collections::{HashMap, HashSet, VecDeque};
use std::sync::Arc;
use serde::{Serialize, Deserialize};
use byond_dmb::dmb::{Proc, Variable};
use dm_codegen_byond::relocatable::{OutputRelocation, OutputDebugRelocation};
use sha2::{Digest, Sha256};
const OBJECT_WINDOW: usize = 1024;

#[derive(Clone, Serialize, Deserialize)]
pub(super) enum StringRecipe {
    Bytes { old_id: u32, bytes: Arc<[u8]> },
    Debug { index: usize },
}
#[derive(Clone, Serialize, Deserialize)]
pub(super) struct HelperRecipe {
    pub parameter: usize,
    pub key: crate::ProcKey,
    pub descriptor: crate::ProcDescriptor,
    pub identity: String,
    pub dedup: String,
    pub statics: std::collections::BTreeMap<String, u32>,
}
pub(super) use dm_output::object_directory::{AllocationMask,ObjectWitness,WitnessObservation,ProcedureRowLayout,SiteKind};
#[derive(Serialize, Deserialize)]
pub(super) struct OutputFragment {
    pub body_base_relative: usize,
    pub debug_enabled: bool,
    pub unresolved_debug: Vec<usize>,
    pub strings: Vec<StringRecipe>,
    pub variables: Vec<Variable>,
    pub old_variable_base: u32,
    pub locals: Arc<[u32]>,
    pub arguments: Arc<[u32]>,
    pub record: Proc,
    pub relocations: Vec<OutputRelocation>,
    pub debug: Vec<OutputDebugRelocation>,
    pub helpers: Vec<HelperRecipe>,
    #[serde(default)] pub linked: Option<ObjectWitness>,
    #[serde(default)] pub code_word_count: Option<u32>,
    #[serde(default)] pub allocated_rows: Option<ProcedureRowLayout>,
    #[serde(default)] pub wire_code:Option<dm_output::wire_image::VerifiedCodeHandle>,
    #[serde(skip)]
    pub words: Arc<[u32]>,
}
impl OutputFragment {
    /// Bounds and immutable recipe proof available without restoring code.
    /// Operand contents are authorized by the separately verified code object
    /// and exact linked assignment witness before physical reuse.
    fn validate_metadata(&self)->bool {
        let Some(words)=self.code_word_count else {return false;};
        if words>u16::MAX as u32 {return false;}
        if self.wire_code.is_none() {return false;}
        if self.wire_code.as_ref().is_some_and(|handle|handle.word_count()!=words as usize) {return false;}
        if self.allocated_rows.as_ref().is_some_and(|layout|!layout.valid()
            ||layout.variable_count as usize!=self.variables.len()||self.record.code_locals_args!=[0,1,2]) {return false;}
        let valid_variable=|id:u32|if self.allocated_rows.is_some() {(id as usize)<self.variables.len()}
            else {id.checked_sub(self.old_variable_base).is_some_and(|offset|(offset as usize)<self.variables.len())};
        if self.locals.len()>u16::MAX as usize||self.arguments.len()>u16::MAX as usize||self.arguments.len()%4!=0
            ||self.locals.iter().any(|&id|!valid_variable(id))
            ||self.arguments.chunks_exact(4).any(|argument|!valid_variable(argument[2]))
            ||self.helpers.iter().any(|helper|helper.parameter>=self.arguments.len()/4)
            ||self.relocations.iter().any(|r|r.offset>=words||(r.packed_tag.is_some()&&r.offset.checked_add(1).is_none_or(|offset|offset>=words)))
            ||self.debug.iter().any(|mark|mark.file_offset>=words||mark.line_offset>=words)
            ||self.strings.iter().any(|recipe|matches!(recipe,StringRecipe::Debug{index} if *index>=self.debug.len())) {return false;}
        if let Some(linked)=&self.linked {
            if !linked.valid()||linked.start.variables!=self.old_variable_base||!self.helpers.is_empty()
                ||linked.symbol_ids.len()!=self.relocations.len()||linked.debug_ids.len()!=self.debug.len()
                ||linked.unresolved_debug!=self.unresolved_debug
                ||self.recipe_identity().as_deref()!=Some(linked.recipe_identity.as_str()) {return false;}
            let mut strings:Vec<_>=self.strings.iter().filter_map(|recipe|match recipe {StringRecipe::Bytes{old_id,..}=>Some(*old_id),_=>None}).collect();
            strings.sort_unstable();if strings!=linked.string_ids {return false;}
            let mapped=|id:u32|id==0xffff||strings.binary_search(&id).is_ok();
            if self.variables.iter().any(|variable|!mapped(variable.name))||self.record.strings.iter().any(|&id|!mapped(id)) {return false;}
            let required=if self.allocated_rows.is_some() {AllocationMask::NONE}else {
                AllocationMask::VARIABLES.union(AllocationMask::LISTS).union(AllocationMask::PROCEDURES).union(AllocationMask::REFERENCES)};
            if linked.allocation_mask!=required {return false;}
            if self.allocated_rows.is_none() {
                let mut next=linked.start.lists;
                for actual in self.record.code_locals_args {
                    if next==0xffff {next+=1;}if actual!=next {return false;}
                    let Some(value)=next.checked_add(1) else {return false;};next=value;
                }
            }
        } true
    }
    fn encode(&self) -> Option<Vec<u8>> {
        if self.wire_code.is_none() {return None;}
        let metadata = rmp_serde::to_vec(self).ok()?;
        let mut result = Vec::with_capacity(12 + metadata.len());
        result.extend_from_slice(b"DMOUTF04");
        result.extend_from_slice(&u32::try_from(metadata.len()).ok()?.to_le_bytes());
        result.extend_from_slice(&metadata);
        if result.len() > 16 * 1024 * 1024 { return None; }
        let compressed = lz4_flex::compress_prepend_size(&result);
        let mut encoded = Vec::with_capacity(8 + compressed.len());
        encoded.extend_from_slice(b"DMOCMP04");
        encoded.extend_from_slice(&self.code_word_count.unwrap_or(u32::try_from(self.words.len()).ok()?).to_le_bytes());
        encoded.extend_from_slice(&compressed);
        Some(encoded)
    }
    fn decode(encoded: &[u8]) -> Option<Self> {
        if encoded.get(..8)!=Some(b"DMOCMP04".as_slice()) {return None;}
        let compression_start=12;
        let declared_words=u32::from_le_bytes(encoded.get(8..12)?.try_into().ok()?);
        if declared_words>u16::MAX as u32 {return None;}
        let length=u32::from_le_bytes(encoded.get(compression_start..compression_start+4)?.try_into().ok()?) as usize;
        if length > 16 * 1024 * 1024 { return None; }
        let expanded = lz4_flex::decompress_size_prepended(encoded.get(compression_start..)?).ok()?;
        let bytes = expanded.as_slice();
        if bytes.get(..8)!=Some(b"DMOUTF04".as_slice()) {return None;}
        let length=u32::from_le_bytes(bytes.get(8..12)?.try_into().ok()?) as usize;
        let split=12usize.checked_add(length)?;
        if split!=bytes.len() {return None;}
        let fragment:Self=rmp_serde::from_slice(bytes.get(12..split)?).ok()?;
        if fragment.wire_code.is_none()||fragment.code_word_count!=Some(declared_words)||!fragment.validate_metadata(){return None;}
        Some(fragment)
    }
    fn recipe_identity(&self)->Option<String> {
        // The certificate is excluded; all immutable operation recipes and
        // addressed code content contribute. Dense IDs are part of the recipe.
        let digest=crate::content_hash::compact(b"procedure-output-recipe-v1",&(self.body_base_relative,self.debug_enabled,&self.unresolved_debug,&self.strings,
            &self.variables,self.old_variable_base,&self.locals,&self.arguments,&self.record,&self.relocations,
            &self.debug,&self.helpers,&self.code_word_count,&self.allocated_rows,&self.wire_code))?;
        Some(crate::content_hash::text(digest))
    }
    pub(crate) fn charge(&self) -> usize {
        self.words.len() * 4 + self.variables.capacity() * std::mem::size_of::<Variable>()
            + (self.locals.len() + self.arguments.len()) * 4
            + self.strings.iter().map(|recipe| match recipe { StringRecipe::Bytes { bytes, .. } => bytes.len() + 64,
                StringRecipe::Debug { .. } => 64 }).sum::<usize>()
            + self.relocations.iter().map(|r| r.symbol.key.capacity() + 96).sum::<usize>()
            + self.debug.capacity() * std::mem::size_of::<OutputDebugRelocation>()
            + self.unresolved_debug.capacity() * std::mem::size_of::<usize>()
            + self.linked.as_ref().map_or(0,|linked|linked.symbol_ids.capacity()*4+linked.string_ids.capacity()*4+linked.debug_ids.capacity()*8
                +linked.semantic_identity.capacity()+linked.recipe_identity.capacity()+linked.unresolved_debug.capacity()*std::mem::size_of::<usize>()+256)
            + self.allocated_rows.as_ref().map_or(0,|_|64)
            + self.wire_code.as_ref().map_or(0,|handle|handle.resident_bytes()+96)
            + self.helpers.iter().map(|h| h.key.path.capacity() + h.identity.capacity() + h.dedup.capacity()
                + h.descriptor.body_digest.capacity() + h.descriptor.frame_digest.capacity()
                + h.statics.keys().map(|key| key.capacity() + 64).sum::<usize>() + 160).sum::<usize>() + 256
    }
}
struct PendingMetadata {key:crate::ProcKey,handle:Handle,bytes:Vec<u8>}
#[derive(Clone, Serialize, Deserialize)]
struct Handle {
    descriptor: crate::ProcDescriptor,
    candidate: String,
    payload: String,
}
fn handle_charge(key: &crate::ProcKey, handle: &Handle) -> usize {
    key.path.capacity() + handle.descriptor.body_digest.capacity()
        + handle.descriptor.frame_digest.capacity() + handle.candidate.capacity()
        + handle.payload.capacity() + 192
}
/// Serialization fails before extending beyond the transient range budget.
struct RangeWriter(Vec<u8>);
impl std::io::Write for RangeWriter {
    fn write(&mut self,bytes:&[u8])->std::io::Result<usize> {
        if self.0.len().saturating_add(bytes.len())>16*1024*1024 {
            return Err(std::io::Error::new(std::io::ErrorKind::InvalidInput,"physical range exceeds 16 MiB"));
        }
        let needed=self.0.len()+bytes.len();
        if needed>self.0.capacity() {
            let capacity=self.0.capacity().saturating_mul(2).max(4096).max(needed).min(16*1024*1024);
            self.0.try_reserve_exact(capacity-self.0.len()).map_err(std::io::Error::other)?;
        }
        self.0.extend_from_slice(bytes);Ok(bytes.len())
    }
    fn flush(&mut self)->std::io::Result<()> {Ok(())}
}
#[derive(Serialize,Deserialize)]
pub(super) struct ProcedureRange {
    pub version:u8,
    pub proof:String,
    pub physical:Arc<dm_output::wire_image::PhysicalRange>,
    pub emitted:Vec<usize>,
}
#[derive(Default)]
pub(super) struct FragmentStats {
    pub portable_captured:usize,
    pub portable_capture_misses:usize,
    pub portable_attempts:usize,
    pub portable_hits:usize,
    pub portable_procedures:usize,
    pub portable_projection_misses:usize,
    pub portable_seconds:f64,
    pub reused: usize,
    pub relocated: usize,
    pub linked_rows_reused: usize,
    pub retained_projection_hits: usize,
    pub shared_projection_hits: usize,
    pub metadata_only_reused:usize,
    pub wire_relinked:usize,
    pub ranges_reused:usize,
    pub range_procedures_reused:usize,
    pub range_attempts:usize,
    pub range_semantic_misses:usize,
    pub range_disk_misses:usize,
    pub range_shape_misses:usize,
    pub range_membership_misses:usize,
    pub range_capture_failures:usize,
    pub range_proof_seconds:f64,
    pub range_debug_seconds:f64,
    pub range_capture_seconds:f64,
    pub code_read_bytes: usize,
    pub code_hydration_seconds: f64,
    pub built: usize,
    pub batches: usize,
    pub disk_bytes: usize,
    pub replay_seconds: f64,
    pub read_seconds: f64,
    pub decode_seconds: f64,
    pub encode_seconds: f64,
    pub flush_seconds: f64,
    pub dependency_flush_seconds:f64,
    pub write_batches: usize,
}
struct PendingPortable {key:dm_store::Key,bytes:Vec<u8>,physical:dm_store::Key}
struct PendingPhysical {key:dm_store::Key,proof:String,artifact:String,bytes:Vec<u8>,dependencies:Vec<dm_store::Key>}
struct PendingProjection {key:dm_store::Key,bytes:Vec<u8>,artifact:String,portable_proof:String,physical_proof:String,physical_artifact:String}
struct Resident { fragment: Arc<OutputFragment>, charge: usize, used: u64, admitted: bool, revision: u64 }
#[derive(Default)]
pub(super) struct ProcedureFragments {
    handles: HashMap<crate::ProcKey, Handle>,
    resident: HashMap<String, Resident>,
    recency: VecDeque<(String, u64)>,
    pending: Vec<dm_store::Change>,
    projection_pending:Vec<PendingProjection>,
    physical_pending:Vec<PendingPhysical>,
    portable_pending:Vec<PendingPortable>,
    physical_receipts:HashMap<String,String>,
    projection_stage:Option<dm_store::ProducerStage>,
    range_inventory:Option<std::sync::Mutex<super::scoped_artifact_inventory::ScopeArtifactInventory>>,
    projection_complete:Vec<dm_store::ReadWitness>,
    pending_bytes: usize,
    publication_dropped: bool,
    pending_range_barriers:Vec<dm_output::wire_image::CodePublicationBarrier>,
    pending_metadata:Vec<PendingMetadata>,
    pending_metadata_bytes:usize,
    ranges:String,
    resident_bytes: usize,
    admitted_bytes: usize,
    metadata_bytes: usize,
    tick: u64,
    revision: u64,
    workers: usize,
    store: Option<dm_store::Store>,
    packed: Option<dm_store::PackedRecords>,
    packed_pending: Vec<(String,Vec<u8>)>,
    body_stage:Option<Arc<dm_store::ProducerStage>>,
    body_stage_rows:usize,
    body_edges:std::collections::BTreeMap<dm_store::Key,Vec<dm_store::Key>>,
    body_inventory:Option<super::scoped_artifact_inventory::ScopeArtifactInventory>,
    code_store:Option<Arc<dm_output::wire_image::CodeObjectStore>>,
    pub stats: FragmentStats,
}
impl ProcedureFragments {
    pub fn open(root: &std::path::Path, identity: &str) -> Self {
        let store = crate::cache_store::open(root.join("output-fragments.redb")).ok();
        let body_inventory=store.clone().and_then(|store|super::scoped_artifact_inventory::ScopeArtifactInventory::open(store,"procedure-body-current-v1",&format!("{}:{identity}",env!("DM_EMISSION_FINGERPRINT"))).ok());
        let range_inventory=store.clone().and_then(|store|super::scoped_artifact_inventory::ScopeArtifactInventory::open(store,"procedure-range-current-v1",&format!("{}:{identity}",env!("DM_EMISSION_FINGERPRINT"))).ok().map(std::sync::Mutex::new));
        let code_store=dm_output::wire_image::CodeObjectStore::open_with_factory(root,crate::cache_store::factory()).ok();
        let packed=store.clone().and_then(|store|dm_store::PackedRecords::new(store,format!("output-recipes-packed-v2-{}-{}",env!("DM_EMISSION_FINGERPRINT"),crate::source_outline::digest(identity.as_bytes()))).ok());
        Self { store, packed, code_store,body_inventory,range_inventory,
            ranges:format!("output-ranges-v2-{}-{}",env!("DM_EMISSION_FINGERPRINT"),crate::source_outline::digest(identity.as_bytes())), ..Self::default() }
    }

    pub fn set_workers(&mut self, workers: usize) {
        self.workers = workers.clamp(1, 4);
        self.revision = self.revision.wrapping_add(1);
    }
    pub fn resident_bytes(&self) -> usize {
        self.resident_bytes + self.pending_bytes + self.pending_metadata_bytes
            +self.body_stage.as_ref().map_or(0,|stage|stage.retained_bytes())
            +self.body_inventory.as_ref().map_or(0,super::scoped_artifact_inventory::ScopeArtifactInventory::retained_bytes)
            +self.body_edges.iter().map(|(key,children)|key.namespace.capacity()+key.name.capacity()+128+children.capacity()*std::mem::size_of::<dm_store::Key>()+children.iter().map(|child|child.namespace.capacity()+child.name.capacity()).sum::<usize>()).sum::<usize>()
            +self.projection_stage.as_ref().map_or(0,dm_store::ProducerStage::retained_bytes)
            +self.range_inventory.as_ref().map_or(0,|inventory|inventory.lock().unwrap_or_else(|error|error.into_inner()).retained_bytes())
            +self.physical_receipts.capacity()*(std::mem::size_of::<(String,String)>()+16)
            +self.physical_receipts.iter().map(|(proof,artifact)|proof.capacity()+artifact.capacity()).sum::<usize>()
            +self.portable_pending.capacity()*std::mem::size_of::<PendingPortable>()
            +self.portable_pending.iter().map(|row|row.bytes.capacity()+row.key.namespace.capacity()+row.key.name.capacity()+row.physical.namespace.capacity()+row.physical.name.capacity()).sum::<usize>()
            +self.physical_pending.capacity()*std::mem::size_of::<PendingPhysical>()
            +self.physical_pending.iter().map(|row|row.key.namespace.capacity()+row.key.name.capacity()+row.proof.capacity()+row.artifact.capacity()+row.bytes.capacity()).sum::<usize>()
            +self.projection_pending.capacity()*std::mem::size_of::<PendingProjection>()
            +self.projection_pending.iter().map(|row|row.bytes.capacity()+row.key.namespace.capacity()+row.key.name.capacity()+row.artifact.capacity()+row.portable_proof.capacity()+row.physical_proof.capacity()+row.physical_artifact.capacity()).sum::<usize>()
            +self.projection_complete.capacity()*std::mem::size_of::<dm_store::ReadWitness>()
            +self.projection_complete.iter().map(|row|row.key.namespace.capacity()+row.key.name.capacity()+row.value_digest.as_ref().map_or(0,String::capacity)).sum::<usize>() + self.recency.capacity() * 96 + self.metadata_bytes
            +self.code_store.as_ref().map_or(0,|store|store.resident_bytes())
            +self.pending_range_barriers.capacity()*std::mem::size_of::<dm_output::wire_image::CodePublicationBarrier>()
            +self.pending_range_barriers.iter().filter(|barrier|self.code_store.as_ref().is_none_or(|store|Arc::as_ptr(store) as usize!=barrier.identity())).map(|barrier|barrier.resident_bytes()).sum::<usize>()
            +self.packed.as_ref().map_or(0,dm_store::PackedRecords::retained_index_bytes)+self.packed_pending.capacity()*64
    }
    pub fn decoded_bytes(&self)->usize {self.resident_bytes}
    pub fn code_store(&self)->Option<Arc<dm_output::wire_image::CodeObjectStore>> {self.code_store.clone()}
    pub fn composition_store(&self)->Option<(dm_store::Store,String)> {self.store.clone().map(|store|(store,self.ranges.clone()))}
    fn install_handle(&mut self, key: crate::ProcKey, handle: Handle) {
        if let Some(old) = self.handles.remove(&key) {
            self.metadata_bytes = self.metadata_bytes.saturating_sub(handle_charge(&key, &old));
        }
        self.metadata_bytes += handle_charge(&key, &handle);
        self.handles.insert(key, handle);
    }
    pub fn clear_decoded(&mut self) { self.flush(); if let Some(packed)=&self.packed {packed.clear_index_cache();} self.resident.clear(); self.recency.clear(); self.resident_bytes = 0; self.admitted_bytes = 0; }
    /// Drop only disposable current-window projections; preserve the stable
    /// admitted tier and compact handles until actual aggregate pressure asks
    /// for their space too.
    pub fn trim_transient(&mut self)->usize {
        let before=self.resident_bytes();
        self.resident.retain(|_,entry|entry.admitted);
        self.resident_bytes=self.admitted_bytes;
        self.recency.clear();self.recency.shrink_to_fit();
        before.saturating_sub(self.resident_bytes())
    }
    /// Target the decoded payload bytes, preferring admitted projections.
    /// Removal is oldest-use first within a tier, with digest ties deterministic.
    /// Handles and persistence buffers are not part of this payload target.
    pub fn trim_to(&mut self,limit:usize)->usize {
        let before=self.resident_bytes();
        let mut victims:Vec<_>=self.resident.iter().map(|(key,entry)|
            (entry.admitted,entry.used,key.clone())).collect();
        victims.sort_unstable();
        for (_,_,key) in victims {
            if self.resident_bytes<=limit {break;}
            if let Some(entry)=self.resident.remove(&key) {
                self.resident_bytes=self.resident_bytes.saturating_sub(entry.charge);
                if entry.admitted {self.admitted_bytes=self.admitted_bytes.saturating_sub(entry.charge);}
            }
        }
        self.recency.retain(|(key,tick)|self.resident.get(key).is_some_and(|entry|entry.used==*tick));
        self.recency.shrink_to_fit();
        before.saturating_sub(self.resident_bytes())
    }
    /// Range records are the physical composition query result. A current
    /// complete link/allocation/debug/semantic proof selects them directly;
    /// individual recipes are hydrated only on the normal miss route.
    pub fn read_range<T:serde::de::DeserializeOwned>(&mut self,proof:&str)->Option<T> {
        self.read_range_addressed(proof).map(|(row,_)|row)
    }
    pub fn read_range_addressed<T:serde::de::DeserializeOwned>(&mut self,proof:&str)->Option<(T,String)> {
        if proof.len()!=64||!proof.bytes().all(|byte|byte.is_ascii_hexdigit()) {return None;}
        let (store,stage)=self.begin_range_publication().ok()??;let started=std::time::Instant::now();
        let key=dm_store::Key::new(&self.ranges,proof);let witnesses=store.witness_many(std::slice::from_ref(&key),8*1024*1024,None).ok()?;
        if witnesses.iter().any(|row|row.value_digest.is_none())||stage.retain_named(&witnesses,None).ok()?!=dm_store::Commit::Applied{return None;}
        let batch=store.read_many_bounded(&[key],8*1024*1024,8*1024*1024,None).ok()?;if batch.witnesses!=witnesses{return None;}
        self.stats.read_seconds+=started.elapsed().as_secs_f64();
        let identity=batch.witnesses.first()?.value_digest.clone()?;
        let bytes=batch.values.into_iter().next()??;
        self.stats.disk_bytes+=bytes.len();self.stats.batches+=1;
        if bytes.get(..8)!=Some(b"DMORNG02".as_slice()) {return None;}
        let expanded=u32::from_le_bytes(bytes.get(8..12)?.try_into().ok()?) as usize;
        if expanded>16*1024*1024 {return None;}
        let started=std::time::Instant::now();
        let raw=lz4_flex::decompress_size_prepended(bytes.get(8..)?).ok()?;
        let row=rmp_serde::from_slice(&raw).ok();
        self.stats.decode_seconds+=started.elapsed().as_secs_f64();if row.is_some(){self.remember_range_witness(witnesses[0].clone());}row.map(|row|(row,identity))
    }
    pub(super) fn begin_range_publication(&mut self)->Result<Option<(dm_store::Store,dm_store::ProducerStage)>,String>{
      let Some(store)=self.store.clone()else{return Ok(None);};
      // Publish pending parents and hand their complete closure to the active
      // inventory before starting another bounded receiver frontier.
      if self.projection_stage.as_ref().is_some_and(|stage|stage.owned_member_count()>=4096||stage.retained_bytes()>=4*1024*1024){
        let receipts=std::mem::take(&mut self.physical_receipts);
        let finished=self.finish_projection_publication().map_err(|error|error.to_string());
        self.physical_receipts=receipts;
        finished?;
        if std::env::var_os("DM_BUILD_TRACE").is_some(){eprintln!("DM_BUILD_TRACE projection producer frontier rotated");}
      }
      if self.projection_stage.is_none(){self.projection_stage=Some(store.begin_producer_stage(None).map_err(|error|error.to_string())?);}
      Ok(Some((store,self.projection_stage.as_ref().unwrap().clone())))
    }
    pub(super) fn retain_owned_range<T:serde::Serialize>(&mut self,proof:String,value:&T,dependencies:Vec<dm_store::Key>,stage:&dm_store::ProducerStage)->Result<dm_store::Key,String>{
      if proof.len()!=64||!proof.bytes().all(|byte|byte.is_ascii_hexdigit()){return Err("range proof invalid".into());}let mut writer=RangeWriter(Vec::new());value.serialize(&mut rmp_serde::Serializer::new(&mut writer)).map_err(|error|error.to_string())?;let mut bytes=b"DMORNG02".to_vec();bytes.extend(lz4_flex::compress_prepend_size(&writer.0));if bytes.len()>8*1024*1024{return Err("range compressed bound".into());}
      let key=dm_store::Key::new(&self.ranges,proof);let digest=format!("{:x}",Sha256::digest(&bytes));if stage.write_named_owned(&[dm_store::Change::Put(key.clone(),bytes)],&Self::owned_range_edges(stage,&key,&dependencies).map_err(|error|error.to_string())?,None).map_err(|error|error.to_string())?!=dm_store::Commit::Applied{return Err("owned range publication conflict".into());}
      if self.projection_complete.len()>=8192{return Err("range receipt inventory bound".into());}self.projection_complete.push(dm_store::ReadWitness{key:key.clone(),value_digest:Some(digest)});Ok(key)
    }
    pub(super) fn retain_coarse_range<T:serde::Serialize>(&mut self,proof:String,value:&T,children:&[String])->Result<(),String>{
        self.flush_physical_objects().map_err(|error|error.to_string())?;
        let dependencies=children.iter().map(|child|self.physical_receipts.get(child).ok_or_else(||"coarse child physical receipt unavailable".to_owned()).and_then(|artifact|self.physical_range_key(artifact))).collect::<Result<Vec<_>,_>>()?;
        let Some((_,stage))=self.begin_range_publication()? else{return Ok(());};
        self.retain_owned_range(proof,value,dependencies,&stage).map(|_|())
    }
    pub fn retain_range_with_barrier<T:serde::Serialize>(&mut self,proof:String,value:&T,barrier:Option<dm_output::wire_image::CodePublicationBarrier>) {
        let _=self.retain_range_addressed(proof,value,barrier);
    }
    pub fn retain_range_addressed<T:serde::Serialize>(&mut self,proof:String,value:&T,barrier:Option<dm_output::wire_image::CodePublicationBarrier>)->Option<String> {
        if proof.len()!=64||!proof.bytes().all(|byte|byte.is_ascii_hexdigit()) {return None;}
        let started=std::time::Instant::now();
        let mut writer=RangeWriter(Vec::new());
        if value.serialize(&mut rmp_serde::Serializer::new(&mut writer)).is_err() {return None;}
        let raw=writer.0;
        let mut bytes=b"DMORNG02".to_vec();bytes.extend(lz4_flex::compress_prepend_size(&raw));
        if bytes.len()>8*1024*1024 {return None;}
        if let Some(barrier)=barrier {
            if !self.pending_range_barriers.iter().any(|old|old.identity()==barrier.identity()) {
                if self.pending_range_barriers.len()>=8 {self.flush();}
                if self.pending_range_barriers.len()>=8 {return None;}
                self.pending_range_barriers.push(barrier);
            }
        }
        self.stats.encode_seconds+=started.elapsed().as_secs_f64();
        let identity=format!("{:x}",Sha256::digest(&bytes));
        self.pending_bytes+=bytes.len();self.pending.push(dm_store::Change::Put(dm_store::Key::new(&self.ranges,proof),bytes));
        if self.pending_bytes.saturating_add(self.pending_metadata_bytes)>=8*1024*1024 {self.flush();}
        Some(identity)
    }
    pub(super) fn physical_range_key(&self,name:&str)->Result<dm_store::Key,String>{
        self.projection_descriptor_key(name)?;Ok(dm_store::Key::new(format!("{}-physical-objects-v1",self.ranges),name))
    }
    pub(super) fn retain_physical_range(&mut self,row:&ProcedureRange,barrier:Option<dm_output::wire_image::CodePublicationBarrier>)->Result<dm_store::Key,String>{
        let Some((store,stage))=self.begin_range_publication()?else{return Err("physical source store unavailable".into());};
        let mut physical=(*row.physical).clone();let dependencies=physical.adopt_payloads(&store,&stage).map_err(|error|error.to_string())?;
        let row=ProcedureRange{version:row.version,proof:row.proof.clone(),physical:Arc::new(physical),emitted:row.emitted.clone()};
        let mut writer=RangeWriter(Vec::new());row.serialize(&mut rmp_serde::Serializer::new(&mut writer)).map_err(|error|error.to_string())?;
        let mut bytes=b"DMORNG02".to_vec();bytes.extend(lz4_flex::compress_prepend_size(&writer.0));
        if bytes.len()>8*1024*1024{return Err("physical immutable writer exceeds bound".into());}
        let artifact=format!("{:x}",Sha256::digest(&bytes));let key=self.physical_range_key(&artifact)?;
        if self.physical_pending.len()>=4096||self.physical_pending.iter().map(|row|row.bytes.len()).sum::<usize>().saturating_add(bytes.len())>8*1024*1024{self.flush_checked().map_err(|error|error.to_string())?;}
        if let Some(barrier)=barrier{if !self.pending_range_barriers.iter().any(|old|old.identity()==barrier.identity()){
            if self.pending_range_barriers.len()>=8{self.flush_checked().map_err(|error|error.to_string())?;}
            self.pending_range_barriers.push(barrier);
        }}
        if self.physical_receipts.len()>=4096&&!self.physical_receipts.contains_key(&row.proof){return Err("physical writer receipt directory bound".into());}
        self.physical_receipts.insert(row.proof.clone(),artifact.clone());self.physical_pending.push(PendingPhysical{key:key.clone(),proof:row.proof.clone(),artifact,bytes,dependencies});Ok(key)
    }
    pub(super) fn read_physical_range(&self,key:&dm_store::Key)->Result<Option<ProcedureRange>,String>{
        if self.physical_range_key(&key.name).ok().as_ref()!=Some(key){return Ok(None);}let Some(store)=&self.store else{return Ok(None);};
        let batch=store.read_many_bounded(std::slice::from_ref(key),8*1024*1024,8*1024*1024,None).map_err(|error|error.to_string())?;
        let Some(bytes)=batch.values.into_iter().next().flatten()else{return Ok(None);};
        if format!("{:x}",Sha256::digest(&bytes))!=key.name{return Err("physical immutable range checksum mismatch".into());}
        let _pin=match store.pin_named_root(&batch.witnesses[0],None){Ok(pin)=>pin,Err(error)if error.kind()==std::io::ErrorKind::WouldBlock=>return Ok(None),Err(error)=>return Err(error.to_string())};
        if bytes.get(..8)!=Some(b"DMORNG02".as_slice()){return Err("physical immutable range codec mismatch".into());}
        let expanded=u32::from_le_bytes(bytes.get(8..12).ok_or("physical immutable range short header")?.try_into().map_err(|_|"physical range length")?)as usize;
        if expanded>16*1024*1024{return Err("physical immutable range expansion bound".into());}
        let raw=lz4_flex::decompress_size_prepended(&bytes[8..]).map_err(|error|error.to_string())?;
        let mut row:ProcedureRange=rmp_serde::from_slice(&raw).map_err(|error|error.to_string())?;Arc::make_mut(&mut row.physical).bind_payload_source(store).map_err(|error|error.to_string())?;self.remember_range_witness(batch.witnesses[0].clone());Ok(Some(row))
    }
    fn owned_range_edges(stage:&dm_store::ProducerStage,parent:&dm_store::Key,children:&[dm_store::Key])->std::io::Result<std::collections::BTreeMap<dm_store::Key,Vec<dm_store::Key>>>{
        if children.len()<=1024{return Ok(std::collections::BTreeMap::from([(parent.clone(),children.to_vec())]));}
        // The immutable range owns every actual payload. Collapse only the
        // ownership fanout, preserving the named writer's existing hard limit.
        if children.len()>128*1024{return Err(std::io::Error::new(std::io::ErrorKind::Unsupported,"range ownership fanout bound"));}
        let account=Arc::new(dm_work::retained_memory::AllocationAccount::default());
        let mut peak=0usize;
        for chunk in children.chunks(128){let bytes=chunk.iter().try_fold(64*1024usize,|sum,key|sum.checked_add(key.namespace.len().checked_add(key.name.len()).and_then(|n|n.checked_mul(4))?)).ok_or_else(||std::io::Error::new(std::io::ErrorKind::InvalidInput,"range ownership scratch overflow"))?;peak=peak.max(bytes);}
        peak=peak.checked_add(children.len().div_ceil(128)*512).ok_or_else(||std::io::Error::new(std::io::ErrorKind::InvalidInput,"range ownership root scratch overflow"))?;
        let _lease=account.try_reserve(peak,8*1024*1024).ok_or_else(||std::io::Error::new(std::io::ErrorKind::Unsupported,"range ownership scratch pressure"))?;
        let mut roots=Vec::with_capacity(children.len().div_ceil(128));
        for chunk in children.chunks(128){
            let bytes=rmp_serde::to_vec(chunk).map_err(|error|std::io::Error::new(std::io::ErrorKind::InvalidData,error.to_string()))?;
            let key=dm_store::Key::new("physical-payload-ownership-v1",format!("{:x}",Sha256::digest(&bytes)));
            let edges=std::collections::BTreeMap::from([(key.clone(),chunk.to_vec())]);
            if stage.write_named_owned(&[dm_store::Change::Put(key.clone(),bytes)],&edges,None)?!=dm_store::Commit::Applied{return Err(std::io::Error::new(std::io::ErrorKind::WouldBlock,"range payload fanout publication conflicted"));}
            roots.push(key);
        }
        if std::env::var_os("DM_BUILD_TRACE").is_some(){eprintln!("DM_BUILD_TRACE range payload fanout: children={} groups={}",children.len(),roots.len());}
        Ok(std::collections::BTreeMap::from([(parent.clone(),roots)]))
    }
    fn flush_physical_objects(&mut self)->std::io::Result<()>{
        if self.physical_pending.is_empty(){return Ok(());}let store=self.store.as_ref().ok_or_else(||std::io::Error::new(std::io::ErrorKind::NotConnected,"physical object store unavailable"))?.clone();
        if self.projection_stage.is_none(){self.projection_stage=Some(store.begin_producer_stage(None)?);}let stage=self.projection_stage.as_ref().unwrap().clone();
        let account=Arc::new(dm_work::retained_memory::AllocationAccount::default());
        let mut start=0;let mut batches=0;
        while start<self.physical_pending.len(){
            let mut end=start;let mut bytes=0usize;let mut edges=0usize;
            while end<self.physical_pending.len()&&end-start<64{
                let row=&self.physical_pending[end];
                let next_bytes=bytes.saturating_add(row.bytes.len()+row.key.namespace.len()+row.key.name.len()+128);
                let next_edges=edges.saturating_add(row.dependencies.iter().map(|key|key.namespace.len()+key.name.len()+128).sum::<usize>());
                if end>start&&(next_bytes>2*1024*1024||next_edges>1024*1024||self.physical_pending[start..end].iter().any(|seen|seen.key==row.key)){break;}
                bytes=next_bytes;edges=next_edges;end+=1;
            }
            let rows=&self.physical_pending[start..end];
            if self.projection_complete.len().saturating_add(rows.len())>8192{return Err(std::io::Error::new(std::io::ErrorKind::InvalidInput,"physical object receipt limit"));}
            // Borrow already-owned immutable payloads. A bounded window shares
            // one exact Applied publication rather than one transaction per row.
            // Large fanouts become bounded intermediate roots; a single large
            // direct row still receives its full metadata charge.
            let direct_edges=rows.iter().map(|row|if row.dependencies.len()>1024{row.dependencies.len().div_ceil(128)*512}else{row.dependencies.iter().map(|key|key.namespace.len()+key.name.len()+128).sum::<usize>()}).sum::<usize>();
            let charge=128*1024+direct_edges.saturating_mul(4);
            let _lease=account.try_reserve(charge,40*1024*1024).ok_or_else(||std::io::Error::new(std::io::ErrorKind::Unsupported,"physical publication metadata pressure"))?;
            let mut dependencies=std::collections::BTreeMap::new();
            let mut payloads=Vec::with_capacity(rows.len());
            for row in rows{
                if format!("{:x}",Sha256::digest(&row.bytes))!=row.artifact{return Err(std::io::Error::new(std::io::ErrorKind::InvalidData,"physical writer receipt changed"));}
                dependencies.extend(Self::owned_range_edges(&stage,&row.key,&row.dependencies)?);
                payloads.push((&row.key,row.bytes.as_slice()));
            }
            if !matches!(stage.write_named_borrowed(&payloads,&dependencies,None)?,dm_store::Commit::Applied){return Err(std::io::Error::new(std::io::ErrorKind::WouldBlock,"physical object publication conflicted"));}
            self.projection_complete.extend(rows.iter().map(|row|dm_store::ReadWitness{key:row.key.clone(),value_digest:Some(row.artifact.clone())}));
            batches+=1;start=end;
        }
        if std::env::var_os("DM_BUILD_TRACE").is_some(){eprintln!("DM_BUILD_TRACE physical parent publication: rows={} batches={batches}",self.physical_pending.len());}
        self.physical_pending.clear();Ok(())
    }
    pub(super) fn portable_source_key(&self,name:&str)->Result<dm_store::Key,String>{self.projection_descriptor_key(name)?;Ok(self.projection_source_key(name))}
    pub(super) fn retain_portable_range(&mut self,portable:&super::range_recipe::PortableRange,barrier:Option<dm_output::wire_image::CodePublicationBarrier>)->Result<(String,dm_store::Key),String>{
        let receipt=self.physical_receipts.get(&portable.physical_proof).ok_or("new portable source lacks physical producer receipt")?.clone();
        let physical=self.physical_range_key(&receipt)?;
        let physical_digest=dm_store::Digest256::new(super::portable_projection::receipt_digest(&receipt).ok_or("physical producer digest invalid")?);
        #[derive(Serialize)]struct Stored<'a>{version:u32,proof:&'a str,physical_proof:&'a str,recipe:&'a dm_output::range_relocation::RangeRelocationRecipe,strings:&'a[super::range_recipe::StringRead],emitted:&'a[dm_output::object_directory::OwnedReference],physical_artifact:Option<dm_store::Digest256>}
        let stored=Stored{version:portable.version,proof:&portable.proof,physical_proof:&portable.physical_proof,recipe:&portable.recipe,strings:&portable.strings,emitted:&portable.emitted,physical_artifact:Some(physical_digest)};
        let mut writer=RangeWriter(Vec::new());stored.serialize(&mut rmp_serde::Serializer::new(&mut writer)).map_err(|error|error.to_string())?;
        let mut bytes=b"DMORNG02".to_vec();bytes.extend(lz4_flex::compress_prepend_size(&writer.0));if bytes.len()>8*1024*1024{return Err("new portable source exceeds writer bound".into());}
        let artifact=format!("{:x}",Sha256::digest(&bytes));let key=self.portable_source_key(&artifact)?;
        if self.portable_pending.len()>=4096||self.portable_pending.iter().map(|row|row.bytes.len()).sum::<usize>().saturating_add(bytes.len())>8*1024*1024{self.flush_checked().map_err(|error|error.to_string())?;}
        if let Some(barrier)=barrier{if !self.pending_range_barriers.iter().any(|old|old.identity()==barrier.identity()){
            if self.pending_range_barriers.len()>=8{self.flush_checked().map_err(|error|error.to_string())?;}self.pending_range_barriers.push(barrier);
        }}
        self.portable_pending.push(PendingPortable{key:key.clone(),bytes,physical});Ok((artifact,key))
    }
    fn flush_portable_sources(&mut self)->std::io::Result<()>{
        if self.portable_pending.is_empty(){return Ok(());}let store=self.store.as_ref().ok_or_else(||std::io::Error::new(std::io::ErrorKind::NotConnected,"portable source store unavailable"))?.clone();
        if self.projection_stage.is_none(){self.projection_stage=Some(store.begin_producer_stage(None)?);}let stage=self.projection_stage.as_ref().unwrap().clone();
        let account=Arc::new(dm_work::retained_memory::AllocationAccount::default());
        let mut start=0;let mut batches=0;
        while start<self.portable_pending.len(){
            let mut end=start;let mut bytes=0usize;
            while end<self.portable_pending.len()&&end-start<64{
                let row=&self.portable_pending[end];
                let next=bytes.saturating_add(row.bytes.len()+row.key.namespace.len()+row.key.name.len()+128);
                if end>start&&(next>2*1024*1024||self.portable_pending[start..end].iter().any(|seen|seen.key==row.key)){break;}
                bytes=next;end+=1;
            }
            let rows=&self.portable_pending[start..end];
            if self.projection_complete.len().saturating_add(rows.len())>8192{return Err(std::io::Error::new(std::io::ErrorKind::InvalidInput,"portable receipt inventory bound"));}
            let charge=128*1024+rows.iter().map(|row|(row.key.namespace.len()+row.key.name.len()+row.physical.namespace.len()+row.physical.name.len()+512)*8).sum::<usize>();
            let _lease=account.try_reserve(charge,8*1024*1024).ok_or_else(||std::io::Error::new(std::io::ErrorKind::Unsupported,"portable publication metadata pressure"))?;
            let physical=rows.iter().map(|row|row.physical.clone()).collect::<Vec<_>>();
            let witnesses=store.witness_many(&physical,1024*1024,None)?;
            if witnesses.len()!=rows.len()||witnesses.iter().zip(rows).any(|(witness,row)|witness.key!=row.physical||witness.value_digest.as_deref()!=Some(row.physical.name.as_str())){return Err(std::io::Error::new(std::io::ErrorKind::InvalidData,"portable physical receipt missing or changed"));}
            if !matches!(stage.retain_named(&witnesses,None)?,dm_store::Commit::Applied){return Err(std::io::Error::new(std::io::ErrorKind::WouldBlock,"portable physical owner conflict"));}
            let dependencies=rows.iter().map(|row|(row.key.clone(),vec![row.physical.clone()])).collect();
            let payloads=rows.iter().map(|row|(&row.key,row.bytes.as_slice())).collect::<Vec<_>>();
            if !matches!(stage.write_named_borrowed(&payloads,&dependencies,None)?,dm_store::Commit::Applied){return Err(std::io::Error::new(std::io::ErrorKind::WouldBlock,"portable source publication conflict"));}
            self.projection_complete.extend(rows.iter().map(|row|dm_store::ReadWitness{key:row.key.clone(),value_digest:Some(row.key.name.clone())}));
            batches+=1;start=end;
        }
        if std::env::var_os("DM_BUILD_TRACE").is_some(){eprintln!("DM_BUILD_TRACE portable parent publication: rows={} batches={batches}",self.portable_pending.len());}
        self.portable_pending.clear();Ok(())
    }
    pub(super) fn read_portable_source(&self,key:&dm_store::Key)->Result<Option<(super::range_recipe::PortableRange,String,Option<dm_store::Key>)>,String>{
        if self.portable_source_key(&key.name).ok().as_ref()!=Some(key){return Ok(None);}let Some(store)=&self.store else{return Ok(None);};
        let batch=store.read_many_bounded(std::slice::from_ref(key),8*1024*1024,8*1024*1024,None).map_err(|error|error.to_string())?;
        let Some(bytes)=batch.values.into_iter().next().flatten()else{return Ok(None);};
        if format!("{:x}",Sha256::digest(&bytes))!=key.name||bytes.get(..8)!=Some(b"DMORNG02".as_slice()){return Err("portable immutable source checksum/codec mismatch".into());}
        let _pin=match store.pin_named_root(&batch.witnesses[0],None){Ok(pin)=>pin,Err(error)if error.kind()==std::io::ErrorKind::WouldBlock=>return Ok(None),Err(error)=>return Err(error.to_string())};
        let expanded=u32::from_le_bytes(bytes.get(8..12).ok_or("portable immutable short header")?.try_into().map_err(|_|"portable source length")?)as usize;if expanded>16*1024*1024{return Err("portable immutable expansion bound".into());}
        let raw=lz4_flex::decompress_size_prepended(&bytes[8..]).map_err(|error|error.to_string())?;let portable:super::range_recipe::PortableRange=rmp_serde::from_slice(&raw).map_err(|error|error.to_string())?;
        let physical=portable.physical_artifact.map(|receipt|self.physical_range_key(&crate::content_hash::text(receipt.into_bytes()))).transpose()?;
        self.remember_range_witness(batch.witnesses[0].clone());Ok(Some((portable,key.name.clone(),physical)))
    }
    pub(super) fn projection_descriptor_key(&self,name:&str)->Result<dm_store::Key,String>{
        if name.len()!=64||!name.bytes().all(|byte|byte.is_ascii_digit()||(b'a'..=b'f').contains(&byte)){return Err("projection descriptor digest invalid".into());}Ok(dm_store::Key::new(format!("{}-projection-inputs-v3",self.ranges),name))
    }
    fn projection_source_key(&self,artifact:&str)->dm_store::Key{dm_store::Key::new(format!("{}-projection-sources-v2",self.ranges),artifact)}
    pub(super) fn publish_projection_descriptor(&mut self,portable:&super::range_recipe::PortableRange,artifact:&str,mut descriptor:super::portable_projection::Descriptor)->Result<dm_store::Key,String>{
        let physical_key=dm_store::Key::new(&self.ranges,&portable.physical_proof);
        let physical_artifact=if let Some(receipt)=portable.physical_artifact{crate::content_hash::text(receipt.into_bytes())}else if let Some(receipt)=self.physical_receipts.get(&portable.physical_proof){receipt.clone()}else if let Some(bytes)=self.pending.iter().find_map(|change|match change{dm_store::Change::Put(key,bytes)if *key==physical_key=>Some(bytes),_=>None}){format!("{:x}",Sha256::digest(bytes))}else{self.store.as_ref().ok_or("projection physical store unavailable")?.witness_many(&[physical_key],8*1024*1024,None).map_err(|error|error.to_string())?.into_iter().next().and_then(|witness|witness.value_digest).ok_or("projection physical receipt missing")?};
        descriptor.set_physical(&physical_artifact)?;
        let mut writer=dm_store::BoundedBytes::new(8*1024*1024);descriptor.serialize(&mut rmp_serde::Serializer::new(&mut writer).with_struct_map()).map_err(|error|error.to_string())?;let bytes=writer.into_inner();
        if bytes.len()>8*1024*1024{return Err("projection descriptor exceeds bounded writer".into());}
        if self.projection_pending.len()>=1024||self.projection_pending.iter().map(|row|row.bytes.len()).sum::<usize>().saturating_add(bytes.len())>8*1024*1024{self.flush_checked().map_err(|error|error.to_string())?;}
        let name=format!("{:x}",Sha256::digest(&bytes));let key=self.projection_descriptor_key(&name)?;
        self.projection_pending.push(PendingProjection{key:key.clone(),bytes,artifact:artifact.into(),portable_proof:portable.proof.clone(),physical_proof:portable.physical_proof.clone(),physical_artifact});Ok(key)
    }
    fn flush_projection_descriptors(&mut self)->std::io::Result<()>{
        if self.projection_pending.is_empty(){return Ok(());}let store=self.store.as_ref().ok_or_else(||std::io::Error::new(std::io::ErrorKind::NotConnected,"projection store unavailable"))?.clone();
        if self.projection_stage.is_none(){self.projection_stage=Some(store.begin_producer_stage(None)?);}let stage=self.projection_stage.as_ref().unwrap().clone();
        for row in &self.projection_pending{
            let portable_key=dm_store::Key::new(&self.ranges,&row.portable_proof);let physical_key=dm_store::Key::new(&self.ranges,&row.physical_proof);
            let source=self.projection_source_key(&row.artifact);
            let existing=store.witness_many(std::slice::from_ref(&source),64*1024,None)?;
            if existing[0].value_digest.as_deref()==Some(row.artifact.as_str()){
                if !matches!(stage.retain_named(&existing,None)?,dm_store::Commit::Applied){return Err(std::io::Error::new(std::io::ErrorKind::WouldBlock,"projection source owner conflicted"));}
            }else{
            let bytes=if let Some(bytes)=self.pending.iter().find_map(|change|match change{dm_store::Change::Put(key,bytes)if *key==portable_key=>Some(bytes.clone()),_=>None}){bytes}else{store.read_many_bounded(&[portable_key.clone()],8*1024*1024,8*1024*1024,None)?.values.into_iter().next().flatten().ok_or_else(||std::io::Error::new(std::io::ErrorKind::NotFound,"projection original artifact missing"))?};
            if format!("{:x}",Sha256::digest(&bytes))!=row.artifact{return Err(std::io::Error::new(std::io::ErrorKind::InvalidData,"projection original artifact checksum mismatch"));}
            let immutable_physical=self.physical_range_key(&row.physical_artifact).map_err(|error|std::io::Error::new(std::io::ErrorKind::InvalidData,error))?;
            let witnesses=store.witness_many(&[immutable_physical.clone()],64*1024,None)?;
            if witnesses[0].value_digest.as_deref()==Some(row.physical_artifact.as_str()){
                if !matches!(stage.retain_named(&witnesses,None)?,dm_store::Commit::Applied){return Err(std::io::Error::new(std::io::ErrorKind::WouldBlock,"projection physical owner conflicted"));}
            }else{
                let raw=if let Some(bytes)=self.pending.iter().find_map(|change|match change{dm_store::Change::Put(key,bytes)if *key==physical_key=>Some(bytes.clone()),_=>None}){bytes}else{store.read_many_bounded(&[physical_key],8*1024*1024,8*1024*1024,None)?.values.into_iter().next().flatten().ok_or_else(||std::io::Error::new(std::io::ErrorKind::NotFound,"projection physical source absent"))?};
                if format!("{:x}",Sha256::digest(&raw))!=row.physical_artifact{return Err(std::io::Error::new(std::io::ErrorKind::InvalidData,"projection physical receipt changed"));}
                if raw.get(..8)!=Some(b"DMORNG02".as_slice()){return Err(std::io::Error::new(std::io::ErrorKind::InvalidData,"physical source codec"));}
                let expanded=u32::from_le_bytes(raw.get(8..12).ok_or_else(||std::io::Error::new(std::io::ErrorKind::InvalidData,"physical source extent"))?.try_into().unwrap())as usize;if expanded>16*1024*1024{return Err(std::io::Error::new(std::io::ErrorKind::InvalidData,"physical source expansion"));}
                let decoded=lz4_flex::decompress_size_prepended(&raw[8..]).map_err(std::io::Error::other)?;let mut physical:ProcedureRange=rmp_serde::from_slice(&decoded).map_err(std::io::Error::other)?;
                Arc::make_mut(&mut physical.physical).bind_payload_source(&store)?;let payload_children=Arc::make_mut(&mut physical.physical).adopt_payloads(&store,&stage)?;
                if !matches!(stage.write_named_owned(&[dm_store::Change::Put(immutable_physical.clone(),raw)],&std::collections::BTreeMap::from([(immutable_physical.clone(),payload_children)]),None)?,dm_store::Commit::Applied){return Err(std::io::Error::new(std::io::ErrorKind::WouldBlock,"projection physical source publication conflicted"));}
                self.projection_complete.push(dm_store::ReadWitness{key:immutable_physical.clone(),value_digest:Some(row.physical_artifact.clone())});
            }
            let edges=std::collections::BTreeMap::from([(source.clone(),vec![immutable_physical])]);
            if !matches!(stage.write_named_owned(&[dm_store::Change::Put(source.clone(),bytes)],&edges,None)?,dm_store::Commit::Applied){return Err(std::io::Error::new(std::io::ErrorKind::WouldBlock,"projection source publication conflicted"));}
            }
            let physical=self.physical_range_key(&row.physical_artifact).map_err(|error|std::io::Error::new(std::io::ErrorKind::InvalidData,error))?;
            let physical_witness=store.witness_many(std::slice::from_ref(&physical),64*1024,None)?;
            if physical_witness[0].value_digest.as_deref()!=Some(row.physical_artifact.as_str()){return Err(std::io::Error::new(std::io::ErrorKind::InvalidData,"projection descriptor physical receipt unavailable"));}
            if !matches!(stage.retain_named(&physical_witness,None)?,dm_store::Commit::Applied){return Err(std::io::Error::new(std::io::ErrorKind::WouldBlock,"projection descriptor physical owner conflicted"));}
            let edges=std::collections::BTreeMap::from([(row.key.clone(),vec![source.clone(),physical])]);
            if !matches!(stage.write_named_owned(&[dm_store::Change::Put(row.key.clone(),row.bytes.clone())],&edges,None)?,dm_store::Commit::Applied){return Err(std::io::Error::new(std::io::ErrorKind::WouldBlock,"projection input publication conflicted"));}
            if self.projection_complete.len().saturating_add(2)>8192{return Err(std::io::Error::new(std::io::ErrorKind::InvalidInput,"projection publication receipt limit"));}
            self.projection_complete.push(dm_store::ReadWitness{key:source,value_digest:Some(row.artifact.clone())});
            self.projection_complete.push(dm_store::ReadWitness{key:row.key.clone(),value_digest:Some(row.key.name.clone())});
        }
        self.projection_pending.clear();Ok(())
    }
    pub(super) fn read_projection_portable(&self,key:&dm_store::Key)->Result<Option<(super::range_recipe::PortableRange,String,Option<dm_store::Key>)>,String>{
        let Some((descriptor,_pin))=self.read_projection_descriptor(key)?else{return Ok(None);};
        let artifact=crate::content_hash::text(descriptor.artifact.into_bytes());let source=self.projection_source_key(&artifact);
        let store=self.store.as_ref().ok_or("projection source store unavailable")?;
        let bytes=store.read_many_bounded(&[source],8*1024*1024,8*1024*1024,None).map_err(|error|error.to_string())?.values.into_iter().next().flatten().ok_or("owned portable source missing")?;
        if format!("{:x}",Sha256::digest(&bytes))!=artifact||bytes.get(..8)!=Some(b"DMORNG02".as_slice()){return Err("owned portable source checksum/codec mismatch".into());}
        let expanded=u32::from_le_bytes(bytes.get(8..12).ok_or("portable source short header")?.try_into().map_err(|_|"portable source extent")?)as usize;
        if expanded>16*1024*1024{return Err("portable source expansion bound".into());}
        let raw=lz4_flex::decompress_size_prepended(&bytes[8..]).map_err(|error|error.to_string())?;
        let portable:super::range_recipe::PortableRange=rmp_serde::from_slice(&raw).map_err(|error|error.to_string())?;
        if portable.proof!=descriptor.proof{return Err("owned portable source proof mismatch".into());}
        let physical=descriptor.physical.map(|digest|self.physical_range_key(&crate::content_hash::text(digest.into_bytes()))).transpose()?;
        Ok(Some((portable,artifact,physical)))
    }
    pub(super) fn begin_range_generation(&mut self){if let Some(inventory)=&self.range_inventory{inventory.lock().unwrap_or_else(|error|error.into_inner()).begin();}}
    pub(super) fn remember_range_root(&self,key:dm_store::Key)->Result<(),String>{
      let Some(store)=&self.store else{return Ok(());};
      let row=store.witness_many(&[key],64*1024,None).map_err(|error|error.to_string())?.pop().ok_or("range inventory witness absent")?;
      if let Some(inventory)=&self.range_inventory{inventory.lock().unwrap_or_else(|error|error.into_inner()).remember(row);}Ok(())
    }
    pub(super) fn remember_range_witness(&self,row:dm_store::ReadWitness){if let Some(inventory)=&self.range_inventory{inventory.lock().unwrap_or_else(|error|error.into_inner()).remember(row);}}
    pub(super) fn finish_projection_publication(&mut self)->std::io::Result<()>{
        self.flush_checked()?;
        for row in &self.projection_complete{self.remember_range_witness(row.clone());}
        if let Some(store)=&self.store{for rows in self.projection_complete.chunks(128){if !matches!(store.mark_retirable_roots(rows,None)?,dm_store::Commit::Applied){return Err(std::io::Error::other("projection eligibility conflicted"));}}}
        if let (Some(inventory),Some(store),Some(_stage))=(&self.range_inventory,&self.store,&self.projection_stage){
            let inventory_stage=store.begin_producer_stage(None)?;
            if !inventory.lock().unwrap_or_else(|error|error.into_inner()).publish(&inventory_stage)?{return Err(std::io::Error::other("range inventory ownership handoff unavailable"));}
            inventory_stage.mark_complete_packed_members(None)?;
        }
        if let Some(stage)=&self.projection_stage{stage.mark_complete_packed_members(None)?;}
        self.projection_complete.clear();self.physical_receipts.clear();self.projection_stage=None;Ok(())
    }
    pub(super) fn read_projection_descriptor(&self,key:&dm_store::Key)->Result<Option<(super::portable_projection::Descriptor,dm_store::RootPin)>,String>{
        if self.projection_descriptor_key(&key.name).ok().as_ref()!=Some(key){return Ok(None);}let Some(store)=&self.store else{return Ok(None);};
        let batch=store.read_many_bounded(std::slice::from_ref(key),8*1024*1024,8*1024*1024,None).map_err(|error|error.to_string())?;
        let Some(bytes)=batch.values.into_iter().next().flatten()else{return Ok(None);};if format!("{:x}",Sha256::digest(&bytes))!=key.name{return Err("projection descriptor address mismatch".into());}
        let pin=match store.pin_named_root(&batch.witnesses[0],None){Ok(pin)=>pin,Err(error)if error.kind()==std::io::ErrorKind::WouldBlock=>return Ok(None),Err(error)=>return Err(error.to_string())};
        let descriptor:super::portable_projection::Descriptor=rmp_serde::from_slice(&bytes).map_err(|error|error.to_string())?;
        let artifact=crate::content_hash::text(descriptor.artifact.into_bytes());let source=self.projection_source_key(&artifact);
        let witnesses=store.witness_many(&[source],64*1024,None).map_err(|error|error.to_string())?;
        if witnesses[0].value_digest.as_deref()!=Some(&artifact){return Err("projection source receipt mismatch".into());}
        if let Some(receipt)=descriptor.physical{let digest=crate::content_hash::text(receipt.into_bytes());let physical=self.physical_range_key(&digest)?;let witnesses=store.witness_many(&[physical],64*1024,None).map_err(|error|error.to_string())?;if witnesses[0].value_digest.as_deref()!=Some(digest.as_str()){return Err("projection physical receipt mismatch".into());}}
        self.remember_range_witness(batch.witnesses[0].clone());Ok(Some((descriptor,pin)))
    }
    pub fn has_handle(&self, key: &crate::ProcKey) -> bool { self.handles.contains_key(key) }
    /// Addressed metadata-only window for the physical object composer. The
    /// returned selector must match current descriptor/candidate before use;
    /// no PreparedProc or code words are decoded here.
    pub fn read_metadata_batch(&mut self,keys:&[crate::ProcKey])->std::io::Result<Vec<Option<(crate::ProcDescriptor,String,Arc<OutputFragment>)>>> {
        if keys.len()>OBJECT_WINDOW {return Ok(keys.iter().map(|_|None).collect());}
        let Some(store)=self.store.clone() else {return Ok(keys.iter().map(|_|None).collect());};
        let payloads:Vec<_>=keys.iter().filter_map(|key|self.handles.get(key).map(|handle|handle.payload.clone())).collect();
        let mut decoded=HashMap::new();let mut retained=0usize;
        for payload in &payloads {if let Some(entry)=self.resident.get(payload) {
            let charge=entry.fragment.charge();if retained+charge<=32*1024*1024 {
                retained+=charge;decoded.insert(payload.clone(),Arc::clone(&entry.fragment));
                if entry.admitted&&entry.revision!=self.revision {self.stats.retained_projection_hits+=1;}
            }
        }}
        self.read_packed_metadata(keys,&mut decoded,&mut retained)?;
        let output:Vec<_>=keys.iter().map(|key| {let handle=self.handles.get(key)?;
            Some((handle.descriptor.clone(),handle.candidate.clone(),Arc::clone(decoded.get(&handle.payload)?)))
        }).collect();
        if let Some(store)=&self.code_store {
            let handles=output.iter().filter_map(|entry|entry.as_ref().and_then(|(_,_,fragment)|fragment.wire_code.clone())).collect();
            let _=store.set_lookahead(handles);
        }
        Ok(output)
    }
    fn read_packed_metadata(&mut self,keys:&[crate::ProcKey],decoded:&mut HashMap<String,Arc<OutputFragment>>,retained:&mut usize)->std::io::Result<()> {
        let Some(packed)=self.packed.clone() else {return Ok(());};
        let requested:Vec<_>=keys.iter().filter(|key|self.handles.get(*key).is_none_or(|handle|!decoded.contains_key(&handle.payload))).collect();
        if requested.is_empty() {return Ok(());}
        let names:Vec<_>=requested.iter().map(|key|crate::lower_cache::shared_binding_fingerprint(*key)).collect();
        let stage=packed.store().begin_producer_stage(None).map_err(dm_store::source_error::required)?;let stage=Arc::new(stage);
        let started=std::time::Instant::now();let result=packed.read_many_owned_receipts(&names,8*1024*1024,8*1024*1024,&stage,None);self.stats.read_seconds+=started.elapsed().as_secs_f64();
        let rows=match result {
            Ok(rows)=>rows,
            Err(error) if error.kind()==std::io::ErrorKind::InvalidInput&&keys.len()>1=>{
                let middle=keys.len()/2;self.read_packed_metadata(&keys[..middle],decoded,retained)?;self.read_packed_metadata(&keys[middle..],decoded,retained)?;return Ok(());
            }
            Err(error) if error.kind()==std::io::ErrorKind::InvalidInput=>return Ok(()),
            Err(error)=>return Err(dm_store::source_error::required(error)),
        };
        self.stats.batches+=1;
        for (key,bytes) in requested.into_iter().zip(rows) {
            let Some((bytes,_receipt))=bytes else {continue;};self.stats.disk_bytes+=bytes.len();
            let started=std::time::Instant::now();
            let decoded_row=(|| {
                if bytes.get(..8)!=Some(b"DMOREC01".as_slice()) {return None;}
                let length=u32::from_le_bytes(bytes.get(8..12)?.try_into().ok()?) as usize;
                if length>64*1024 {return None;}let end=12usize.checked_add(length)?;
                let handle:Handle=serde_json::from_slice(bytes.get(12..end)?).ok()?;
                let payload=bytes.get(end..)?;
                if format!("{:x}",Sha256::digest(payload))!=handle.payload {return None;}
                let fragment=OutputFragment::decode(payload)?;
                if !fragment.words.is_empty()||!fragment.validate_metadata() {return None;}
                Some((handle,fragment))
            })();
            self.stats.decode_seconds+=started.elapsed().as_secs_f64();
            let Some((handle,mut fragment))=decoded_row else {continue;};
            if !Self::bind_body_fragment(&mut fragment,packed.store(),stage.clone())?{continue;}
            let payload=handle.payload.clone();self.install_handle(key.clone(),handle);
            if decoded.contains_key(&payload) {continue;}
            let charge=fragment.charge();if retained.saturating_add(charge)>32*1024*1024 {continue;}
            *retained+=charge;let fragment=Arc::new(fragment);self.retain_metadata(payload.clone(),Arc::clone(&fragment));decoded.insert(payload,fragment);
        }
        Ok(())
    }
    fn bind_body_fragment(fragment:&mut OutputFragment,store:&dm_store::Store,stage:Arc<dm_store::ProducerStage>)->std::io::Result<bool>{
        let Some(code)=&mut fragment.wire_code else{return Ok(true);};
        match code.bind_payload_source_with_ownership(store,stage){
            Ok(())=>Ok(true),
            Err(error) if dm_store::source_error::is_required_source_error(&error)=>Err(error),
            Err(_)=>Ok(false), // Unsupported transport/policy is a candidate miss.
        }
    }
    fn seal_metadata_page(&mut self) {
        if self.pending_metadata.is_empty() {return;}
        let started=std::time::Instant::now();
        let rows=std::mem::take(&mut self.pending_metadata);self.pending_metadata_bytes=0;
        for row in rows {
            let Ok(header)=serde_json::to_vec(&row.handle) else {continue;};
            let Ok(length)=u32::try_from(header.len()) else {continue;};
            let mut bytes=Vec::with_capacity(12+header.len()+row.bytes.len());
            bytes.extend_from_slice(b"DMOREC01");bytes.extend_from_slice(&length.to_le_bytes());bytes.extend_from_slice(&header);bytes.extend_from_slice(&row.bytes);
            self.pending_bytes+=bytes.len();
            self.packed_pending.push((crate::lower_cache::shared_binding_fingerprint(&row.key),bytes));
        }
        self.stats.encode_seconds+=started.elapsed().as_secs_f64();
    }
    pub fn prefetch(&mut self,keys:&[crate::ProcKey])->std::io::Result<()> {
        for chunk in keys.chunks(OBJECT_WINDOW){self.read_metadata_batch(chunk)?;}
        Ok(())
    }
    /// The retained physical projection owns metadata only. Its verified leaf
    /// remains the authority for code; metadata admission never hydrates words.
    fn retain_metadata(&mut self,payload:String,mut fragment:Arc<OutputFragment>) {
        if fragment.wire_code.is_some() {
            if let Some(fragment)=Arc::get_mut(&mut fragment) {fragment.words=Arc::from([]);}
        }
        self.retain_decoded(payload,fragment);
    }
    fn retain_decoded(&mut self, payload: String, fragment: Arc<OutputFragment>) {
        if self.resident.contains_key(&payload) { return; }
        let charge = fragment.charge();
        if charge > 64 * 1024 * 1024 { return; }
        if charge > (64 * 1024 * 1024usize).saturating_sub(self.admitted_bytes) { return; }
        // Reserve half the existing budget for immutable, source-order admitted
        // projections. A whole-project sequential pass exceeds the cache and
        // otherwise evicts every earlier projection before the next revision.
        // Admission is stable, not an additional cache or a growing snapshot;
        // the other half remains the bounded current replay window.
        let admitted = self.admitted_bytes.saturating_add(charge) <= 32 * 1024 * 1024;
        while self.resident_bytes + charge > 64 * 1024 * 1024 {
            let Some((oldest, tick)) = self.recency.pop_front() else { break; };
            if self.resident.get(&oldest).is_some_and(|entry| entry.used == tick) {
                if let Some(old) = self.resident.remove(&oldest) { self.resident_bytes -= old.charge; }
            }
        }
        self.tick += 1; self.resident_bytes += charge;
        if admitted { self.admitted_bytes += charge; }
        else { self.recency.push_back((payload.clone(), self.tick)); }
        let stage=if fragment.words.is_empty()&&fragment.wire_code.is_some() {"output-metadata-fragment"}else{"output-fragment"};
        let fragment=crate::shared_artifacts::intern(stage,&payload,fragment);
        self.resident.insert(payload, Resident { fragment, charge, used: self.tick, admitted, revision: self.revision });
    }
    pub fn get(&mut self, key: &crate::ProcKey, descriptor: &crate::ProcDescriptor, candidate: &str) -> Option<Arc<OutputFragment>> {
        let handle = self.handles.get(key).filter(|handle| handle.descriptor == *descriptor && handle.candidate == candidate)?;
        let entry = self.resident.get_mut(&handle.payload)?;
        self.tick += 1; entry.used = self.tick;
        if entry.admitted {
            if entry.revision != self.revision { self.stats.retained_projection_hits += 1; }
        }
        else { self.recency.push_back((handle.payload.clone(), self.tick)); }
        Some(Arc::clone(&entry.fragment))
    }
    pub fn retain(&mut self,key:crate::ProcKey,descriptor:crate::ProcDescriptor,candidate:String,fragment:OutputFragment)->Result<(),String>{
        self.retain_many(vec![(key,descriptor,candidate,fragment)])
    }
    /// Synchronous source-order publication window; no metadata handle becomes
    /// available until its actual code payload has acquired producer ownership.
    pub fn retain_many(&mut self,mut rows:Vec<(crate::ProcKey,crate::ProcDescriptor,String,OutputFragment)>)->Result<(),String>{
        if rows.len()>64{return Err("body retention window exceeds64".into());}
        if rows.is_empty(){return Ok(());}
        if self.store.is_some()&&self.packed.is_none(){eprintln!("DM_STORE body publication fallback: owned metadata adapter unavailable");return Ok(());}
        let extent=rows.iter().try_fold(0usize,|total,(_,_,_,fragment)|total.checked_add(fragment.wire_code.as_ref().map_or(fragment.words.len(),|handle|handle.word_count()).checked_mul(4)?.checked_add(34)?));
        if extent.is_none_or(|bytes|bytes>1024*1024)&&rows.len()>1{
            let tail=rows.split_off(rows.len()/2);self.retain_many(rows)?;return self.retain_many(tail);
        }
        let account=Arc::new(dm_work::retained_memory::AllocationAccount::default());
        let scratch=rows.iter().try_fold(64*1024usize,|total,(_,_,_,fragment)|total.checked_add(fragment.wire_code.as_ref().map_or(0,|handle|handle.resident_bytes()))).ok_or_else(||"body window scratch overflow".to_owned())?;
        let Some(_scratch)=account.try_reserve(scratch,8*1024*1024)else{eprintln!("DM_STORE body publication fallback: window scratch pressure");return Ok(());};
        // Publish completed metadata parents before retiring this bounded raw
        // payload window. Escaped handles retain their own exact stage lease;
        // the durable active inventory is handed off separately at finish.
        if self.body_stage.as_ref().is_some_and(|stage|stage.retained_bytes()>=4*1024*1024||self.body_stage_rows.saturating_add(rows.len())>4096) {
            if let Err(error)=self.flush_checked(){if dm_store::source_error::is_required_source_error(&error){return Err(error.to_string());}eprintln!("DM_STORE body window publication fallback: {error}");return Ok(());}
            // An optional encode miss may have left a stage with no pending
            // parent rows, so the empty flush path does not consume it.
            if let Some(stage)=&self.body_stage {
                if let Err(error)=stage.mark_complete_packed_members(None){if dm_store::source_error::is_required_source_error(&error){return Err(error.to_string());}eprintln!("DM_STORE body window eligibility fallback: {error}");return Ok(());}
            }
            self.body_stage=None;
            self.body_stage_rows=0;
        }
        let adoption_started=std::time::Instant::now();
        for (_,_,_,fragment) in &mut rows{if fragment.wire_code.is_none(){fragment.wire_code=self.code_store.as_ref().and_then(|store|store.stage_words(&fragment.words,4).ok());}}
        let mut handles=rows.iter().filter_map(|(_,_,_,fragment)|fragment.wire_code.clone()).collect::<Vec<_>>();
        let keys=if let Some(store)=self.store.clone(){
            if self.body_stage.is_none(){match store.begin_producer_stage(None){Ok(stage)=>self.body_stage=Some(Arc::new(stage)),Err(error)=>{eprintln!("DM_STORE body payload stage fallback: {error}");return Ok(());}}}
            let mut adopter=dm_output::wire_image::CodePayloadAdopter::default();
            match adopter.adopt(&mut handles,&store,self.body_stage.as_ref().unwrap(),self.code_store.as_deref()){
                Ok(keys)=>{self.body_stage_rows+=keys.len();keys},
                Err(error)if dm_store::source_error::is_required_source_error(&error)=>return Err(error.to_string()),
                Err(error)=>{eprintln!("DM_STORE body payload publication fallback: {error}");return Ok(());}
            }
        }else{Vec::new()};
        self.stats.encode_seconds+=adoption_started.elapsed().as_secs_f64();
        if std::env::var_os("DM_BUILD_TRACE").is_some(){eprintln!("DM_BUILD_TRACE body payload window: rows={} payloads={} extent={} elapsed={:.6}s",rows.len(),handles.len(),extent.unwrap_or(usize::MAX),adoption_started.elapsed().as_secs_f64());}
        let mut handles=handles.into_iter();let mut keys=keys.into_iter();
        for (key,descriptor,candidate,mut fragment) in rows{
            if fragment.wire_code.is_none(){continue;}
            fragment.wire_code=handles.next();
            let children=keys.next().into_iter().collect();
            self.retain_adopted(key,descriptor,candidate,fragment,children)?;
        }
        Ok(())
    }
    fn retain_adopted(&mut self,key:crate::ProcKey,descriptor:crate::ProcDescriptor,candidate:String,mut fragment:OutputFragment,payload_children:Vec<dm_store::Key>)->Result<(),String>{
        let encode_start=std::time::Instant::now();
        fragment.code_word_count=Some(fragment.wire_code.as_ref().map_or(fragment.words.len(),|handle|handle.word_count()) as u32);
        if fragment.wire_code.is_none(){return Ok(());}
        let Some(recipe_identity)=fragment.recipe_identity() else {return Ok(());};
        if let Some(linked)=fragment.linked.as_mut() {linked.recipe_identity=recipe_identity;}
        let Some(bytes) = fragment.encode() else { return Ok(()); };
        self.stats.encode_seconds += encode_start.elapsed().as_secs_f64();
        let payload = format!("{:x}", Sha256::digest(&bytes));
        let handle=Handle {descriptor,candidate,payload:payload.clone()};
        if bytes.len()+80>8*1024*1024{return Ok(());}
        if let Some(packed)=&self.packed{self.body_edges.insert(packed.locator_key(&crate::lower_cache::shared_binding_fingerprint(&key)),payload_children);}
        let charge=bytes.len()+handle_charge(&key,&handle)+80;
        if self.pending_metadata.len()>=1024||self.pending_metadata_bytes.saturating_add(charge)>8*1024*1024 {self.seal_metadata_page();}
        self.pending_metadata_bytes+=charge;self.pending_metadata.push(PendingMetadata {key:key.clone(),handle:handle.clone(),bytes});
        self.install_handle(key, handle);
        self.retain_metadata(payload, Arc::new(fragment)); self.stats.built += 1;
        // Keep the byte bound unchanged; tiny immutable fragments can share
        // larger transactions instead of paying a synchronous commit per 1024
        // procedures. Source-order emission and atomicity remain unchanged.
        if self.pending_bytes.saturating_add(self.pending_metadata_bytes).saturating_add(self.body_edges.len()*1024) >= 8 * 1024 * 1024 || self.pending.len() >= 8192 { self.flush(); }
        Ok(())
    }
    pub fn flush(&mut self) {let _=self.flush_checked();}
    /// A composition root may be published only after this succeeds. Optional
    /// cache callers retain the existing best-effort wrapper above.
    pub fn flush_checked(&mut self)->std::io::Result<()> {
        if self.publication_dropped {self.pending.clear();self.packed_pending.clear();self.pending_metadata.clear();self.pending_metadata_bytes=0;self.pending_bytes=0;self.pending_range_barriers.clear();return Err(std::io::Error::new(std::io::ErrorKind::InvalidData,"output publication dropped pending artifacts; rebuild required"));}
        self.seal_metadata_page();
        let dependency_started=std::time::Instant::now();
        let dependencies=self.pending_range_barriers.iter().try_for_each(|barrier|barrier.commit());
        self.stats.dependency_flush_seconds+=dependency_started.elapsed().as_secs_f64();
        if let Err(error)=dependencies {
            if self.pending_bytes>=16*1024*1024 {self.publication_dropped=true;self.pending.clear();self.packed_pending.clear();self.pending_bytes=0;self.pending_range_barriers.clear();}
            return Err(error);
        }
        if let Some(store)=&self.code_store {if let Err(error)=store.flush() {
            if self.pending_bytes>=16*1024*1024 {self.publication_dropped=true;self.pending.clear();self.packed_pending.clear();self.pending_bytes=0;}
            return Err(error);
        }}
        self.pending_range_barriers.clear();
        if self.pending.is_empty()&&self.packed_pending.is_empty()&&self.projection_pending.is_empty()&&self.physical_pending.is_empty()&&self.portable_pending.is_empty() {return Ok(());}
        if !self.pending.is_empty() {
            let store=self.store.as_ref().ok_or_else(||std::io::Error::new(std::io::ErrorKind::NotConnected,"output fragment store unavailable"))?;
            let edges=self.body_edges.iter().filter(|(key,_)|self.pending.iter().any(|change|matches!(change,dm_store::Change::Put(current,_) if current==*key))).map(|(key,children)|(key.clone(),children.clone())).collect();
            let started=std::time::Instant::now();let write=store.commit_with_dependencies(&[],&self.pending,&edges,None);
            self.stats.flush_seconds+=started.elapsed().as_secs_f64();self.stats.write_batches+=1;
            match write {
                Ok(dm_store::Commit::Applied)=>{},
                failure=>{
                    if self.pending_bytes>=16*1024*1024 {self.publication_dropped=true;self.pending.clear();self.packed_pending.clear();self.pending_bytes=0;}
                    return Err(match failure {Err(error)=>error,_=>std::io::Error::new(std::io::ErrorKind::WouldBlock,"output fragment publication conflicted")});
                }
            }
        }
        if !self.packed_pending.is_empty() {
            let packed=self.packed.as_ref().ok_or_else(||std::io::Error::new(std::io::ErrorKind::NotConnected,"packed output fragment store unavailable"))?;
            let edges=self.body_edges.iter().filter(|(key,_)|self.packed_pending.iter().any(|(name,_)|packed.locator_key(name)==**key)).map(|(key,children)|(key.clone(),children.clone())).collect();
            let started=std::time::Instant::now();let write=packed.write_many_with_external_dependencies(&self.packed_pending,&edges,None);
            self.stats.flush_seconds+=started.elapsed().as_secs_f64();self.stats.write_batches+=1;
            match write {
                Ok(dm_store::Commit::Applied)=>{},
                failure=>{
                    if self.pending_bytes>=16*1024*1024 {self.publication_dropped=true;self.pending.clear();self.packed_pending.clear();self.pending_bytes=0;}
                    return Err(match failure {Err(error)=>error,_=>std::io::Error::new(std::io::ErrorKind::WouldBlock,"packed output fragment publication conflicted")});
                }
            }
        }
        self.flush_physical_objects()?;
        self.flush_portable_sources()?;
        self.flush_projection_descriptors()?;
        if let Some(stage)=&self.body_stage{stage.mark_complete_packed_members(None)?;}
        self.body_stage=None;self.body_stage_rows=0;self.body_edges.clear();
        self.packed_pending.clear();self.pending.clear();self.pending_bytes=0;Ok(())
    }
    pub fn finish(&mut self, active: &std::collections::BTreeSet<crate::ProcKey>)->std::io::Result<()> {
        self.handles.retain(|key, _| active.contains(key));
        self.metadata_bytes = self.handles.iter().map(|(key, handle)| handle_charge(key, handle)).sum::<usize>();
        let payloads: HashSet<_> = self.handles.values().map(|handle| handle.payload.as_str()).collect();
        self.resident.retain(|payload, _| payloads.contains(payload.as_str()));
        self.resident_bytes = self.resident.values().map(|entry| entry.charge).sum();
        self.admitted_bytes = self.resident.values().filter(|entry| entry.admitted).map(|entry| entry.charge).sum();
        self.recency.retain(|(key, tick)| self.resident.get(key).is_some_and(|entry| entry.used == *tick));
        if let Err(error)=self.flush_checked(){if dm_store::source_error::is_required_source_error(&error){return Err(error);}eprintln!("DM_STORE body inventory publication deferred: {error}");return Ok(());}
        if let Err(error)=self.publish_body_inventory(active){if dm_store::source_error::is_required_source_error(&error){return Err(error);}eprintln!("DM_STORE body inventory publication deferred: {error}");}
        if let Some(stage)=&self.body_stage{if let Err(error)=stage.mark_complete_packed_members(None){if dm_store::source_error::is_required_source_error(&error){return Err(error);}eprintln!("DM_STORE body final eligibility deferred: {error}");return Ok(());}}
        self.body_stage=None;self.body_stage_rows=0;Ok(())
    }
    /// Ownership inventory only: neither existence nor this head licenses a
    /// semantic cache hit. Each candidate still validates its current inputs.
    /// Observe only the active roster; range hits may retain their existing body
    /// artifact without loading its payload or accumulating historical keys.
    fn publish_body_inventory(&mut self,active:&std::collections::BTreeSet<crate::ProcKey>)->std::io::Result<()> {
        let (Some(store),Some(packed),Some(inventory))=(&self.store,&self.packed,&mut self.body_inventory) else{return Ok(());};
        let account=Arc::new(dm_work::retained_memory::AllocationAccount::default());
        let Some(_scratch)=account.try_reserve(1024*1024,1024*1024) else{return Ok(());};
        inventory.begin();
        let stage=store.begin_producer_stage(None)?;
        let mut keys=Vec::with_capacity(128);
        for key in active {
            keys.push(packed.locator_key(&crate::lower_cache::shared_binding_fingerprint(key)));
            if keys.len()==128 {
                for witness in store.witness_many(&keys,1024*1024,None)? {if witness.value_digest.is_some(){inventory.remember(witness);}}
                keys.clear();
            }
        }
        if !keys.is_empty(){for witness in store.witness_many(&keys,1024*1024,None)? {if witness.value_digest.is_some(){inventory.remember(witness);}}}
        inventory.publish(&stage)?;
        Ok(())
    }
}
