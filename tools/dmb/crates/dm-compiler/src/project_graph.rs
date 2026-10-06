//! Persistent procedure queries, independent of syntax and output table IDs.
//!
//! A body-only edit changes one descriptor. Declaration changes refresh only
//! previously observed semantic facts, including unsuccessful resolutions.
//! Query hits require neither an AST nor reconstruction of LowerBindings.
#[path="project_graph_context.rs"]
mod context;
#[path="project_graph_payload_pages.rs"]
mod payload_pages;
pub use context::BindingContextProof;
use crate::{
    semantic_queries::{fact_heap, memo_heap, value_heap},
    ProcedureMemo,
};
use dm_codegen_byond::{
    prepared_cache::PreparedProcedureEnvelope, BindingFact, BindingWitness, FactValue,
};
use salsa::Setter;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::{
    collections::{BTreeMap, BTreeSet},
    io,
    path::Path,
    sync::Arc,
};

const DISK_STAGE: &str = env!("DM_LOWERING_FINGERPRINT");
const MAX_HEADER: usize = 4 * 1024 * 1024;
const MAX_PAYLOAD: usize = 32 * 1024 * 1024;
const SNAPSHOT_BYTES: usize = 128 * 1024 * 1024;
// Outer graph storage codec; decoded prepared-procedure semantics are unchanged.
const GRAPH_PAYLOAD_MAGIC:&[u8;8]=b"DMGRAF01";
fn encode_graph_payload(raw:Vec<u8>)->Option<Vec<u8>> {
    if raw.len()>MAX_PAYLOAD{return None;}
    if raw.len()<256||raw.len()>8*1024*1024{return Some(raw);}
    let compressed=lz4_flex::compress(&raw);
    if compressed.len().saturating_add(44)>=raw.len(){return Some(raw);}
    let mut bytes=Vec::with_capacity(compressed.len()+44);bytes.extend_from_slice(GRAPH_PAYLOAD_MAGIC);
    bytes.extend_from_slice(&(raw.len() as u32).to_le_bytes());bytes.extend_from_slice(&Sha256::digest(&raw));bytes.extend_from_slice(&compressed);Some(bytes)
}
/// Worker-produced immutable prepared payload. Private encoded fields tie the
/// identity to the envelope producer; the coordinator still records and checks
/// every ordinary typed semantic dependency before candidate installation.
pub(crate) struct WorkerPrepared {
    pub(crate) envelope:Arc<PreparedProcedureEnvelope>,
    encoded:Option<(Vec<u8>,String,usize)>,
}
impl WorkerPrepared {
    pub(crate) fn encoded_bytes(&self)->usize{self.encoded.as_ref().map_or(0,|(bytes,_,_)|bytes.len())}
    pub(crate) fn new(envelope:Arc<PreparedProcedureEnvelope>)->Self{
        // Four authored jobs share an 8 MiB completed-payload allowance.
        const WORKER_PAYLOAD_BYTES:usize=2*1024*1024;
        let encoded=envelope.encode().ok().filter(|raw|raw.len()<=WORKER_PAYLOAD_BYTES).and_then(|raw|{
            let raw_bytes=raw.len();let payload=encode_graph_payload(raw)?;
            if payload.len()>WORKER_PAYLOAD_BYTES{return None;}
            let identity=format!("{:x}",Sha256::digest(&payload));Some((payload,identity,raw_bytes))
        });
        Self{envelope,encoded}
    }
}
fn decode_graph_payload(bytes:&[u8])->io::Result<std::borrow::Cow<'_,[u8]>> {
    if !bytes.starts_with(GRAPH_PAYLOAD_MAGIC){return Ok(std::borrow::Cow::Borrowed(bytes));}
    let length=bytes.get(8..12).and_then(|bytes|bytes.try_into().ok()).map(u32::from_le_bytes).ok_or_else(||io::Error::new(io::ErrorKind::InvalidData,"truncated graph payload"))? as usize;
    if length>MAX_PAYLOAD||bytes.len()<44{return Err(io::Error::new(io::ErrorKind::InvalidData,"graph payload size bound"));}
    let raw=lz4_flex::decompress(&bytes[44..],length).map_err(|error|io::Error::new(io::ErrorKind::InvalidData,error.to_string()))?;
    if raw.len()!=length||Sha256::digest(&raw).as_slice()!=&bytes[12..44]{return Err(io::Error::new(io::ErrorKind::InvalidData,"graph payload decoded identity mismatch"));}
    Ok(std::borrow::Cow::Owned(raw))
}
const PENDING_BYTES: usize = 32 * 1024 * 1024;
// Limit the temporary raw + checksum-decoded read batch independently of the
// retained startup snapshot. Larger individual records are read on demand.
const PREFETCH_BATCH_BYTES: usize = 8 * 1024 * 1024;
// Salsa 0.28 retains 8/12-byte dependency edges. Charge 16 bytes per edge,
// including the three ProcedureInput fields, in addition to witness storage.
const QUERY_EDGE_BYTES: usize = 16;
// Include tree nodes and retained string/Vec allocations, not just wire bytes.
const BUFFER_ENTRY_OVERHEAD: usize = 160;
const MAX_PENDING_RECORDS: usize = 64_000;
const WITNESS_MEMO_BYTES: usize = 8 * 1024 * 1024;
const COMMITTED_WITNESS_ROWS: usize = 32_768;

#[derive(Clone, Eq, PartialEq, Ord, PartialOrd)]
enum WitnessValueKey { Absent, Boolean(bool), Text(String), Bits(u32), Unavailable(String) }
impl From<&FactValue> for WitnessValueKey {
    fn from(value: &FactValue) -> Self {
        match value {
            FactValue::Unavailable(error) => Self::Unavailable(error.clone()),
            FactValue::Absent => Self::Absent,
            FactValue::Boolean(v) => Self::Boolean(*v),
            FactValue::Text(v) => Self::Text(v.clone()),
            FactValue::Bits(v) => Self::Bits(*v),
        }
    }
}
#[derive(Clone)]
struct WitnessRow { name: String, bytes: Arc<[u8]> }
impl WitnessRow {
    fn encode(value: &impl Serialize) -> Option<Self> {
        let bytes = serde_json::to_vec(value).ok()?;
        Some(Self { name: format!("{:x}", Sha256::digest(&bytes)), bytes: bytes.into() })
    }
    fn charge(&self) -> usize { self.bytes.len().saturating_add(256) }
}

#[path = "project_graph_dag.rs"]
mod dag;
#[path = "project_graph_pages.rs"]
mod pages;
#[path = "project_graph_msgpack_budget.rs"]
mod msgpack_budget;

fn pending_record_bytes(key: &dm_store::Key, bytes: &Vec<u8>) -> usize {
    BUFFER_ENTRY_OVERHEAD
        .saturating_add(key.namespace.capacity())
        .saturating_add(key.name.capacity())
        .saturating_add(bytes.capacity())
}

/// Occurrences preserve authored override order; offsets and output IDs are not
/// identities. The frontend adapter owns matching occurrences across revisions.
#[derive(Clone, Debug, Eq, PartialEq, Ord, PartialOrd, Hash, Serialize, Deserialize)]
pub struct ProcKey {
    pub path: String,
    pub occurrence: u32,
}

/// Body includes relative debug span shape. Frame includes signature, defaults,
/// current owner and static aliases, but excludes unrelated declaration facts.
#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct ProcDescriptor {
    pub body_digest: String,
    pub frame_digest: String,
}

/// Opaque portable cache handle. The adapter owns its namespace and decoding;
/// it must include the implementation fingerprint and exact semantic result.
#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct ProcedureMemoRef {
    pub key: String,
}

/// Prepared code must be independent of current absolute source locations.
/// Apply the current source-origin sidecar during output materialization.
#[derive(Clone)]
pub enum ProcedureArtifact {
    Symbolic(Arc<ProcedureMemo>),
    Prepared(Arc<PreparedProcedureEnvelope>),
}
impl ProcedureArtifact {
    fn resident_bytes(&self) -> usize {
        match self {
            Self::Symbolic(memo) => memo_heap(memo),
            Self::Prepared(envelope) => {
                let p = &envelope.metadata;
                let mut bytes = std::mem::size_of::<PreparedProcedureEnvelope>()
                    .saturating_add(envelope.section.resident_bytes())
                    .saturating_add(envelope.reference_origin_bytes());
                for strings in [
                    &p.strings,
                    &p.class_paths,
                    &p.instance_paths,
                    &p.resources,
                    &p.local_names,
                    &p.argument_names,
                ] {
                    bytes =
                        bytes.saturating_add(strings.capacity() * std::mem::size_of::<String>());
                    for text in strings {
                        bytes = bytes.saturating_add(text.capacity());
                    }
                }
                bytes = bytes
                    .saturating_add(
                        p.statement_origins.capacity()
                            * std::mem::size_of::<dm_codegen_byond::debug::StatementOrigin>(),
                    )
                    .saturating_add(p.argument_type_flags.capacity() * 4)
                    .saturating_add(p.argument_value_sources.capacity() * 4);
                for (key, value) in &p.format_templates {
                    bytes = bytes
                        .saturating_add(128)
                        .saturating_add(key.capacity())
                        .saturating_add(value.capacity());
                }
                bytes
            }
        }
    }
}

#[derive(Clone)]
pub enum ProcedureProbe {
    Resident(ProcedureArtifact),
    /// Its witnesses have already been checked by Salsa. Disk decoding can
    /// replace the resident artifact without parsing or rebuilding a frame.
    Disk(ProcedureMemoRef),
    Miss,
}

/// Artifact and metadata budgets are independent. Counts include every input
/// ever allocated in this session: removing a proc cannot bypass the bounds.
#[derive(Clone, Copy, Debug)]
pub struct ProjectGraphLimits {
    pub resident_bytes: usize,
    pub metadata_bytes: usize,
    pub procedures: usize,
    pub facts: usize,
}
impl Default for ProjectGraphLimits {
    fn default() -> Self {
        Self {
            resident_bytes: 96 * 1024 * 1024,
            metadata_bytes: 256 * 1024 * 1024,
            procedures: 128_000,
            facts: 1_000_000,
        }
    }
}

#[derive(Clone, Copy, Debug, Default)]
pub struct ProjectGraphStats {
    pub invalidated_procedures: usize,
    pub metadata_nodes_rebuilt: usize,
    pub metadata_bytes_rebuilt: usize,
    pub header_read_batches: usize,
    pub identity_probes: usize,
    pub range_page_hits:usize,
    pub range_row_fallbacks:usize,
    pub range_subset_hits:usize,
    pub range_subset_procedures:usize,
    pub context_order_hits:usize,
    pub prepared_header_seconds: f64,
    pub fact_refresh_seconds: f64,
    pub identity_probe_seconds: f64,
    pub prepared_persist_seconds: f64,
    pub prepared_payload_raw_bytes:usize,
    pub prepared_payload_stored_bytes:usize,
    pub candidate_install_seconds: f64,
    pub resident_hits: usize,
    pub disk_hits: usize,
    pub misses: usize,
    pub installs: usize,
    pub evictions: usize,
    pub refused_installs: usize,
    pub fact_refreshes: usize,
    pub changed_facts: usize,
    pub procedures: usize,
    pub facts: usize,
    pub resident_bytes: usize,
    pub metadata_bytes: usize,
    pub disk_decodes: usize,
    pub corrupt_records: usize,
    pub restored_procedures: usize,
    pub snapshot_bytes: usize,
    pub snapshot_complete: bool,
    pub prefetch_batches: usize,
    pub prefetched_payloads: usize,
    pub payload_single_reads: usize,
}

#[derive(Clone, Serialize, Deserialize)]
struct DiskHeader {
    key: ProcKey,
    descriptor: ProcDescriptor,
    #[serde(default)]
    dependencies: Vec<BindingWitness>,
    #[serde(default)]
    readset: Option<String>,
    payload: String,
}
#[derive(Serialize, Deserialize)]
struct DiskReadSet { witnesses: Vec<(String, String)> }
#[derive(Default)]
struct DecodedDagNodes {
    facts: BTreeMap<String, FactId>,
    values: BTreeMap<String, Arc<FactValue>>,
    bytes: usize,
}
struct Persistence {
    store: dm_store::Store,
    // Physical producer ownership only; never part of a semantic graph key.
    context_publisher: std::sync::Mutex<dm_store::ScopedRootPublisher>,
    context_pages_publisher: std::sync::Mutex<dm_store::ScopedRootPublisher>,
    admitted_context_pin: std::sync::Mutex<Option<dm_store::RootPin>>,
    admitted_index_pin: std::sync::Mutex<Option<dm_store::RootPin>>,
    certificate_artifacts:BTreeMap<dm_store::Digest256,pages::ArtifactReceipt>,
    certificate_artifacts_namespace:String,
    certificate_reader_pins:BTreeMap<dm_store::Digest256,dm_store::RootPin>,
    headers_namespace: String,
    payloads_namespace: String,
    readsets_namespace: String,
    facts_namespace: String,
    values_namespace: String,
    headers_seen: BTreeSet<ProcKey>,
    payloads: BTreeMap<String, EncodedPayload>,
    payload_lru: BTreeSet<(u64, String)>,
    payload_clock: u64,
    bulk_read_failed: bool,
    pending: BTreeMap<dm_store::Key, Vec<u8>>,
    pending_bytes: usize,
    pending_dependencies: BTreeMap<dm_store::Key,Vec<dm_store::Key>>,
    pending_range_stage: Option<dm_store::ProducerStage>,
    // Exact typed identities avoid JSON serialization and hashing for every
    // reader of a shared fact. These accelerators never authorize query reuse.
    fact_rows: BTreeMap<FactId, WitnessRow>,
    value_rows: BTreeMap<WitnessValueKey, WitnessRow>,
    witness_memo_bytes: usize,
    committed_witnesses: BTreeSet<dm_store::Key>,
    certificate_heads_namespace: String,
    certificate_pages_namespace: String,
    pending_certificates: Vec<pages::PendingCertificate>,
    pending_certificate_bytes: usize,
}
struct EncodedPayload {
    // A missing disk row is also a bounded cache observation. It does not
    // authorize output reuse and avoids reopening the store for every miss.
    bytes: Option<Vec<u8>>,
    touched: u64,
}
fn encoded_payload_bytes(name: &str, bytes: &Option<Vec<u8>>) -> usize {
    BUFFER_ENTRY_OVERHEAD
        .saturating_mul(2)
        .saturating_add(name.len().saturating_mul(2))
        .saturating_add(bytes.as_ref().map_or(0, Vec::capacity))
}

#[salsa::input]
struct FactInput {
    #[returns(ref)]
    value: Option<Arc<FactValue>>,
}
type FactId = u32;
#[path="project_graph_frontier.rs"]
mod fact_frontier;
pub(crate) use fact_frontier::BindingChangeFrontier;

#[derive(Clone, Eq, PartialEq)]
struct CompactWitness { fact: FactId, value: Arc<FactValue> }
#[derive(Clone, Eq, PartialEq)]
struct Candidate {
    generation: u64,
    descriptor: ProcDescriptor,
    dependencies: Arc<[CompactWitness]>,
    disk: Option<ProcedureMemoRef>,
}
struct DecodedArtifact {
    // Code is usable only after this exact candidate has been validated.
    generation: u64,
    artifact: ProcedureArtifact,
}
#[salsa::input]
struct ProcedureInput {
    #[returns(ref)]
    descriptor: ProcDescriptor,
    #[returns(ref)]
    candidate: Option<Arc<Candidate>>,
    #[returns(ref)]
    facts: Vec<FactInput>,
}
#[salsa::db]
trait GraphDb: salsa::Database {}
#[salsa::db]
#[derive(Clone, Default)]
struct Database {
    storage: salsa::Storage<Self>,
}
#[salsa::db]
impl salsa::Database for Database {}
#[salsa::db]
impl GraphDb for Database {}

#[salsa::tracked]
fn current_candidate(db: &dyn GraphDb, input: ProcedureInput) -> Option<Arc<Candidate>> {
    let candidate = input.candidate(db).as_ref()?;
    if &candidate.descriptor != input.descriptor(db) {
        return None;
    }
    let facts = input.facts(db);
    if facts.len() != candidate.dependencies.len() {
        return None;
    }
    for (input, witness) in facts.iter().zip(candidate.dependencies.iter()) {
        if input.value(db).as_ref() != Some(&witness.value) {
            return None;
        }
    }
    Some(Arc::clone(candidate))
}

struct ObservedFact {
    input: FactInput,
    value_bytes: usize,
}
struct Record {
    id: u32,
    input: ProcedureInput,
    descriptor: ProcDescriptor,
    facts: BTreeMap<FactId, ObservedFact>,
    witness_bytes: usize,
    resident_bytes: usize,
    artifact: Option<DecodedArtifact>,
    touched: u64,
    active: bool,
    descriptor_bytes: usize,
}

/// Canonical SHA identities occupy inline bytes; noncanonical public/test
/// descriptors retain their exact spelling rather than being normalized.
mod compact_digest_wire {
    use super::*;
    pub fn serialize<S:serde::Serializer>(value:&[u8;32],serializer:S)->Result<S::Ok,S::Error>{dm_store::Digest256::new(*value).serialize(serializer)}
    pub fn deserialize<'de,D:serde::Deserializer<'de>>(deserializer:D)->Result<[u8;32],D::Error>{dm_store::Digest256::deserialize(deserializer).map(dm_store::Digest256::into_bytes)}
}
#[derive(Clone, Eq, PartialEq, Ord, PartialOrd, Serialize, Deserialize)]
enum CompactIdentity { Sha256(#[serde(with="compact_digest_wire")] [u8;32]), Literal(String) }
impl CompactIdentity {
    fn new(text: &str) -> Self {
        if text.len()==64 && text.bytes().all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b)) {
            let mut digest=[0;32];
            for (index,pair) in text.as_bytes().chunks_exact(2).enumerate() {
                let digit=|byte:u8| if byte<=b'9' {byte-b'0'} else {byte-b'a'+10};
                digest[index]=(digit(pair[0])<<4)|digit(pair[1]);
            }
            Self::Sha256(digest)
        } else {Self::Literal(text.to_owned())}
    }
    fn text(&self)->String {match self {
        Self::Sha256(digest)=>crate::content_hash::text(*digest),
        Self::Literal(text)=>text.clone(),
    }}
    fn heap_bytes(&self)->usize {match self {Self::Sha256(_)=>0,Self::Literal(text)=>text.capacity()}}
}
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
struct CompactDescriptor { body:CompactIdentity, frame:CompactIdentity }
impl CompactDescriptor {
    fn new(value:&ProcDescriptor)->Self {Self {body:CompactIdentity::new(&value.body_digest),frame:CompactIdentity::new(&value.frame_digest)}}
    fn matches(&self,value:&ProcDescriptor)->bool {self.body==CompactIdentity::new(&value.body_digest)&&self.frame==CompactIdentity::new(&value.frame_digest)}
    fn expanded(&self)->ProcDescriptor {ProcDescriptor {body_digest:self.body.text(),frame_digest:self.frame.text()}}
    fn heap_bytes(&self)->usize {self.body.heap_bytes()+self.frame.heap_bytes()}
}
struct ValidatedCertificate {
    id: u32,
    descriptor: CompactDescriptor,
    disk: CompactIdentity,
    facts: Vec<FactId>,
    valid: bool,
    active: bool,
    context_only: bool,
}

fn certificate_heap(key:&ProcKey,certificate:&ValidatedCertificate)->usize {
    // Account for the actual compact record and a conservative tree-node
    // allowance; digest fields occupy the record, not separate string heaps.
    std::mem::size_of::<(ProcKey,ValidatedCertificate)>()+96+key.path.capacity()
        +certificate.descriptor.heap_bytes()+certificate.disk.heap_bytes()
        +certificate.facts.capacity()*std::mem::size_of::<FactId>()
}

/// One graph per project/worktree session. The shared disk cache remains
/// content addressed; this live graph tracks the worktree's current facts.
pub(crate) struct FieldReaderUniverse {
    pub(crate) keys: BTreeSet<ProcKey>,
    _lease: dm_output::retained_memory::AllocationReservation,
}

pub struct ProjectProcedureGraph {
    db: Database,
    records: BTreeMap<ProcKey, Record>,
    certificates: BTreeMap<ProcKey, ValidatedCertificate>,
    /// Declaration-scoped observations have one Salsa input across all procedures.
    shared_facts: BTreeMap<FactId, ObservedFact>,
    fact_ids: BTreeMap<Arc<BindingFact>, FactId>,
    fact_names: Vec<Arc<BindingFact>>,
    fact_sources:fact_frontier::FactSourceIndex,
    frontier_account:Arc<dm_work::retained_memory::AllocationAccount>,
    values: BTreeMap<Vec<u8>, Arc<FactValue>>,
    reverse: BTreeMap<FactId, BTreeSet<u32>>,
    compact_reverse: BTreeMap<FactId, Vec<u32>>,
    procedure_names: Vec<ProcKey>,
    readsets: BTreeMap<Vec<(FactId, usize)>, std::sync::Weak<[CompactWitness]>>,
    decoded_nodes: DecodedDagNodes,
    dirty: BTreeSet<ProcKey>,
    pending_shared: BTreeSet<FactId>,
    pending_private: BTreeSet<(u32, FactId)>,
    lru: BTreeSet<(u64, ProcKey)>,
    revision: Option<String>,
    clock: u64,
    limits: ProjectGraphLimits,
    stats: ProjectGraphStats,
    persistence: Option<Persistence>,
    configured_identity: Option<String>,
    accepted_context: Option<BindingContextProof>,
    range_projections:BTreeMap<[u8;32],context::RangeProjectionMemo>,
    range_projection_bytes:usize,
    context_candidate_pages:context::ContextCandidatePages,
    private_scopes:BTreeMap<ProcKey,BTreeMap<BindingFact,[u8;32]>>,
    private_scope_bytes:usize,
}
impl Default for ProjectProcedureGraph {
    fn default() -> Self {
        Self::new(ProjectGraphLimits::default())
    }
}
pub(crate) fn private_fact_kind(fact:&BindingFact)->Option<usize> {
    match fact {BindingFact::Field(_)=>Some(0),BindingFact::Global(_)=>Some(1),BindingFact::GlobalProc(_)=>Some(2),
        BindingFact::FieldType(_)=>Some(3),BindingFact::GlobalType(_)=>Some(4),_=>None}
}
impl ProjectProcedureGraph {
    pub(crate) fn begin_private_scopes(&mut self) {self.private_scopes.clear();self.private_scope_bytes=0;}
    pub(crate) fn capture_private_scopes(&mut self,key:&ProcKey,scopes:BTreeMap<BindingFact,[u8;32]>) {
        let bytes=key.path.capacity()+128+scopes.keys().map(|fact|fact_heap(fact)+128).sum::<usize>();
        if self.private_scopes.contains_key(key){return;}
        if self.private_scopes.len()<128000&&self.private_scope_bytes.saturating_add(bytes)<=32*1024*1024 {
            self.private_scopes.insert(key.clone(),scopes);self.private_scope_bytes+=bytes;
        }
    }
    pub fn new(limits: ProjectGraphLimits) -> Self {
        Self {
            db: Database::default(),
            records: BTreeMap::new(),
            certificates: BTreeMap::new(),
            shared_facts: BTreeMap::new(),
            fact_ids: BTreeMap::new(), fact_names: Vec::new(),fact_sources:Default::default(),frontier_account:Arc::new(Default::default()), values: BTreeMap::new(),
            reverse: BTreeMap::new(), dirty: BTreeSet::new(), procedure_names: Vec::new(), readsets: BTreeMap::new(), decoded_nodes: DecodedDagNodes::default(),
            compact_reverse: BTreeMap::new(),
            pending_shared: BTreeSet::new(), pending_private: BTreeSet::new(),
            lru: BTreeSet::new(),
            revision: None,
            clock: 0,
            limits,
            stats: ProjectGraphStats{metadata_bytes:std::mem::size_of::<fact_frontier::FactSourceIndex>(),..Default::default()},
            persistence: None,
            configured_identity: None,
            accepted_context: None,range_projections:BTreeMap::new(),range_projection_bytes:0,context_candidate_pages:Default::default(),
            private_scopes:BTreeMap::new(),private_scope_bytes:0,
        }
    }
    pub fn stats(&self) -> ProjectGraphStats {
        self.stats
    }

    /// The project identity selects an independent latest-procedure manifest
    /// for each worktree. Prepared payloads remain shared and content addressed.
    /// I/O failures disable persistence; fresh compilation remains available.
    pub fn open(root: &Path, project_identity: &str) -> Self {
        let mut graph = Self::default();
        graph.configured_identity = Some(format!("{}\0{project_identity}", root.display()));
        let Ok(store) = crate::cache_store::open(root.join("procedure-graph.redb")) else {
            return graph;
        };
        let identity = format!("{:x}", Sha256::digest(project_identity.as_bytes()));
        let headers_namespace = format!("graph-headers-v1-{DISK_STAGE}-{identity}");
        let payloads_namespace = format!("graph-payloads-v1-{DISK_STAGE}");
        let Ok(context_publisher)=dm_store::ScopedRootPublisher::new(store.clone(),format!("graph-context-current-v1-{DISK_STAGE}"),project_identity) else{return graph;};
        let Ok(context_pages_publisher)=dm_store::ScopedRootPublisher::new(store.clone(),format!("graph-context-pages-current-v1-{DISK_STAGE}"),project_identity) else{return graph;};
        graph.persistence = Some(Persistence {
            store,
            context_publisher:std::sync::Mutex::new(context_publisher),
            context_pages_publisher:std::sync::Mutex::new(context_pages_publisher),
            admitted_context_pin:std::sync::Mutex::new(None),
            admitted_index_pin:std::sync::Mutex::new(None),
            certificate_artifacts:BTreeMap::new(),certificate_reader_pins:BTreeMap::new(),certificate_artifacts_namespace:format!("graph-certificate-heads-v1-{DISK_STAGE}-{identity}-artifact-roots-v1"),
            headers_namespace,
            payloads_namespace,
            readsets_namespace: format!("graph-readsets-v2-{DISK_STAGE}"),
            facts_namespace: format!("graph-facts-v2-{DISK_STAGE}"),
            values_namespace: format!("graph-values-v2-{DISK_STAGE}"),
            headers_seen: BTreeSet::new(),
            payloads: BTreeMap::new(),
            payload_lru: BTreeSet::new(),
            payload_clock: 0,
            bulk_read_failed: false,
            pending: BTreeMap::new(),
            pending_dependencies: BTreeMap::new(),
            pending_range_stage: None,
            pending_bytes: 0,
            fact_rows: BTreeMap::new(),
            value_rows: BTreeMap::new(),
            witness_memo_bytes: 0,
            committed_witnesses: BTreeSet::new(),
            certificate_heads_namespace: format!("graph-certificate-heads-v1-{DISK_STAGE}-{identity}"),
            certificate_pages_namespace: format!("graph-certificate-pages-v1-{DISK_STAGE}"),
            pending_certificates: Vec::new(),
            pending_certificate_bytes: 0,
        });
        // Restored inputs deliberately start unavailable. The adapter must
        // refresh against its current skeleton before any cached result is used.
        graph.revision = None;
        // Payloads are fetched in bounded caller-supplied source order. Eager
        // loading here would retain arbitrary manifest order before emission.
        graph.trace_memory("startup");
        graph
    }

    pub fn known_keys(&self) -> impl Iterator<Item = &ProcKey> {
        self.records.keys().chain(self.certificates.keys())
    }
    fn fact_has_active_readers(&self,id:FactId)->bool {
        self.reverse.get(&id).is_some_and(|readers|readers.iter().any(|reader|
            self.procedure_names.get(*reader as usize).and_then(|key|self.records.get(key)).is_some_and(|record|record.active)))
        ||self.compact_reverse.get(&id).is_some_and(|readers|readers.iter().any(|reader|
            self.procedure_names.get(*reader as usize).and_then(|key|self.certificates.get(key)).is_some_and(|c|c.facts.binary_search(&id).is_ok())))
    }
    /// Complete incidence comes from the sole fact intern path and the existing
    /// exact reverse edges. This is not a source-roster or payload traversal.
    pub(crate) fn field_reader_universe(&self)->Option<FieldReaderUniverse> {
        const LIMIT:usize=8*1024*1024;
        let mut lease=self.frontier_account.reserve(LIMIT);
        let mut keys=BTreeSet::new();let mut bytes=std::mem::size_of_val(&keys);
        let mut admit=|id:u32|->Option<()> {
            let key=self.procedure_names.get(id as usize)?;
            if !keys.contains(key) {
                let charge=key.path.len().saturating_add(256);
                if bytes.saturating_add(charge)>LIMIT||keys.len()>=128000{return None;}
                keys.insert(key.clone());bytes+=charge;
            }
            Some(())
        };
        for fact in self.fact_sources.field_ids() {
            if !matches!(self.fact_names.get(fact as usize)?.as_ref(),BindingFact::Field(_)|BindingFact::FieldType(_)){return None;}
            for reader in self.reverse.get(&fact).into_iter().flatten() {
                let key=self.procedure_names.get(*reader as usize)?;
                if self.records.get(key).is_some_and(|record|record.active&&record.facts.contains_key(&fact)){admit(*reader)?;}
            }
            for reader in self.compact_reverse.get(&fact).into_iter().flatten() {
                let key=self.procedure_names.get(*reader as usize)?;
                if self.certificates.get(key).is_some_and(|row|row.facts.binary_search(&fact).is_ok()){admit(*reader)?;}
            }
        }
        drop(admit);lease.resize(bytes);
        Some(FieldReaderUniverse{keys,_lease:lease})
    }

    pub fn observed_facts(&self)->impl Iterator<Item=&BindingFact>{
        self.fact_names.iter().enumerate().filter(|(id,_)|self.fact_has_active_readers(*id as FactId)).map(|(_,fact)|fact.as_ref())
    }
    pub fn observed_facts_frontier<'a>(&'a self,frontier:&'a BindingChangeFrontier)->Box<dyn Iterator<Item=&'a BindingFact>+'a> {
        self.observed_facts_frontier_with_members(frontier,|_|true)
    }
    pub(crate) fn observed_facts_frontier_with_members<'a>(&'a self,frontier:&'a BindingChangeFrontier,changed:impl FnMut(&BindingFact)->bool)->Box<dyn Iterator<Item=&'a BindingFact>+'a> {
        self.observed_facts_frontier_selected(frontier,|_|true,changed)
    }
    pub(crate) fn observed_facts_frontier_with_member_owners<'a>(&'a self,frontier:&'a BindingChangeFrontier,changed:impl FnMut(&str)->bool)->Box<dyn Iterator<Item=&'a BindingFact>+'a> {
        self.observed_facts_frontier_selected(frontier,changed,|_|true)
    }
    fn observed_facts_frontier_selected<'a>(&'a self,frontier:&'a BindingChangeFrontier,mut owner_changed:impl FnMut(&str)->bool,mut changed:impl FnMut(&BindingFact)->bool)->Box<dyn Iterator<Item=&'a BindingFact>+'a> {
        const LIMIT:usize=8*1024*1024/std::mem::size_of::<FactId>();
        // Both caller-owned sets remain alive through collection; charge their combined metadata.
        let key_bytes=[frontier.private_readers.as_ref(),frontier.field_readers.as_ref()].into_iter().flatten().fold(0usize,|total,keys|total.saturating_add(keys.iter().fold(std::mem::size_of_val(keys),|bytes,key|bytes.saturating_add(key.path.capacity()+128))));
        let key_reservation=self.frontier_account.reserve(key_bytes.saturating_add(40*1024));
        if key_bytes>8*1024*1024-40*1024{return Box::new(self.observed_facts().map(move|fact|{let _lease=&key_reservation;fact}));}
        let mut reservation=self.frontier_account.reserve(8*1024*1024);
        // One fixed bounded allocation avoids transient old+new Vec growth.
        let mut ids=Vec::with_capacity(LIMIT);let mut complete=true;
        for id in self.fact_sources.selected(frontier){
            if ids.len()>=LIMIT{complete=false;break;}ids.push(id);
        }
        // Owner-qualified shared facts have a separate complete graph index.
        // The private, nonpersisted index is populated only by intern_fact from
        // the actual immutable fact, and groups exactly six owner-qualified roles.
        // After active incidence, an accepted owner source excludes the remaining
        // bucket selection walk. Unique/global roles retain their gates.
        if frontier.other&&complete {
            for(owner,members)in self.fact_sources.member_groups(){
                // Do not demand source receipts for historical buckets with no
                // actual active full/compact reader. Usually the first ID proves
                // incidence; unchanged owners never walk the remaining members.
                if !members.iter().any(|id|self.fact_has_active_readers(*id)){continue;}
                if !owner_changed(owner){continue;}
                for id in members {
                    if !self.fact_has_active_readers(*id){continue;}
                    let Some(fact)=self.fact_names.get(*id as usize)else{complete=false;break;};
                    let actual_owner=match fact.as_ref(){BindingFact::MemberType(owner,_)|BindingFact::MemberGlobal(owner,_)|BindingFact::MemberProc(owner,_)|BindingFact::DeclaredMemberProc(owner,_)|BindingFact::MemberProcReturnType(owner,_)|BindingFact::ParentProcReturnType(owner,_)=>Some(owner.as_str()),_=>None};
                    if actual_owner!=Some(owner){complete=false;break;}
                    if !changed(fact){continue;}
                    if ids.len()>=LIMIT{complete=false;break;}ids.push(*id);
                }
                if !complete{break;}
            }
        }
        let mut all_private=frontier.private_readers.is_none();
        if let Some(keys)=&frontier.private_readers{
            for key in keys{
                let facts:Option<Box<dyn Iterator<Item=FactId>+'_>>=if let Some(record)=self.records.get(key).filter(|row|row.active){Some(Box::new(record.facts.keys().copied()))}
                    else{self.certificates.get(key).filter(|row|row.valid).map(|row|Box::new(row.facts.iter().copied())as Box<dyn Iterator<Item=FactId>>)};
                let Some(facts)=facts else{all_private=true;break;};
                for id in facts{
                    if self.fact_names.get(id as usize).is_none(){all_private=true;break;}
                    if !self.fact_names[id as usize].is_shared(){if ids.len()>=LIMIT{complete=false;break;}ids.push(id);}
                }
                if !complete{break;}
            }
        }
        if all_private&&complete{
            for(id,fact)in self.fact_names.iter().enumerate(){if !fact.is_shared(){if ids.len()>=LIMIT{complete=false;break;}ids.push(id as FactId);}}
        }
        // Field candidates use the same graph-owned readsets, independently of other roles.
        // Unknown readers or malformed readsets select all fields, never semantic absence.
        let mut all_fields=false;
        if !all_private&&complete {
            if let Some(keys)=&frontier.field_readers {
                for key in keys {
                    let facts:Option<Box<dyn Iterator<Item=FactId>+'_>>=if let Some(record)=self.records.get(key).filter(|row|row.active){Some(Box::new(record.facts.keys().copied()))}
                        else{self.certificates.get(key).filter(|row|row.valid).map(|row|Box::new(row.facts.iter().copied())as Box<dyn Iterator<Item=FactId>>)};
                    let Some(facts)=facts else{all_fields=true;break;};
                    for id in facts {
                        let Some(fact)=self.fact_names.get(id as usize) else{all_fields=true;break;};
                        if matches!(fact.as_ref(),BindingFact::Field(_)|BindingFact::FieldType(_)) {
                            if ids.len()>=LIMIT{complete=false;break;}ids.push(id);
                        }
                    }
                    if all_fields||!complete{break;}
                }
            }
            if all_fields&&complete {
                for(id,fact)in self.fact_names.iter().enumerate() {
                    if matches!(fact.as_ref(),BindingFact::Field(_)|BindingFact::FieldType(_)) {
                        if ids.len()>=LIMIT{complete=false;break;}ids.push(id as FactId);
                    }
                }
            }
        }
        if !complete{return Box::new(self.observed_facts().map(move|fact|{let _lease=&key_reservation;fact}));}
        ids.sort_unstable();ids.dedup();reservation.resize(ids.capacity()*std::mem::size_of::<FactId>());
        Box::new(ids.into_iter().filter(move|id|self.fact_has_active_readers(*id)).filter_map(move|id|{
            let _lease=(&reservation,&key_reservation);self.fact_names.get(id as usize).map(AsRef::as_ref)
        }))
    }

    /// Read nearby portable payloads in caller-supplied emission order. This
    /// fetches bytes only: probe still validates the current descriptor/facts.
    /// Refills an encoded LRU after pressure trimming instead of reopening the
    /// store for each procedure. Errors are optional cache misses at the caller.
    pub fn prefetch(&mut self, keys: &[ProcKey]) -> io::Result<usize> {
        let mut names = Vec::new();
        let mut seen = BTreeSet::new();
        for key in keys {
            if let Some(certificate) = self.certificates.get(key).filter(|c| c.valid) {
                let name=certificate.disk.text();
                if seen.insert(name.clone()) { names.push(name); }
                continue;
            }
            let Some(record) = self.records.get(key) else {
                continue;
            };
            let Some(candidate) = record.input.candidate(&self.db).as_ref() else {
                continue;
            };
            if record
                .artifact
                .as_ref()
                .is_some_and(|a| a.generation == candidate.generation)
            {
                continue;
            }
            let Some(reference) = &candidate.disk else {
                continue;
            };
            if seen.insert(reference.key.clone()) {
                names.push(reference.key.clone());
            }
        }
        drop(seen);
        if self.persistence.is_none() || names.is_empty() {
            return Ok(0);
        }
        let mut fetched = 0;
        for chunk in names.chunks(256) {
            let p = self.persistence.as_mut().unwrap();
            let mut reads = Vec::new();
            for name in chunk {
                let key = dm_store::Key::new(&p.payloads_namespace, name);
                if p.pending.contains_key(&key) {
                    continue;
                }
                if p.payloads.contains_key(name) {
                    Self::touch_encoded(p, name);
                } else {
                    reads.push(key);
                }
            }
            if reads.is_empty() {
                continue;
            }
            fetched += self.prefetch_batch(&reads)?;
        }
        self.stats.prefetched_payloads += fetched;
        Ok(fetched)
    }

    fn prefetch_batch(&mut self, keys: &[dm_store::Key]) -> io::Result<usize> {
        self.stats.prefetch_batches += 1;
        let result = self.persistence.as_ref().unwrap().store.read_many_bounded(
            keys,
            MAX_PAYLOAD,
            PREFETCH_BATCH_BYTES,
            None,
        );
        match result {
            Ok(batch) => {
                self.persistence.as_mut().unwrap().bulk_read_failed = false;
                let mut fetched = 0;
                for (key, bytes) in keys.iter().zip(batch.values) {
                    fetched += usize::from(bytes.is_some());
                    self.retain_encoded(key.name.clone(), bytes);
                }
                Ok(fetched)
            }
            Err(error) if error.kind() == io::ErrorKind::InvalidInput => {
                // A batch limit is not evidence of missing data. Split only
                // typed budget failures; an unusually large individual payload
                // remains available through the bounded on-demand reader.
                if keys.len() == 1 {
                    self.persistence.as_mut().unwrap().bulk_read_failed = false;
                    return Ok(0);
                }
                let (left, right) = keys.split_at(keys.len() / 2);
                Ok(self.prefetch_batch(left)? + self.prefetch_batch(right)?)
            }
            Err(error) => {
                // Do not turn one optional failed batch into hundreds of
                // individual opens. The next explicit refill retries I/O.
                self.persistence.as_mut().unwrap().bulk_read_failed = true;
                Err(error)
            }
        }
    }

    fn touch_encoded(p: &mut Persistence, name: &str) {
        let Some(payload) = p.payloads.get_mut(name) else {
            return;
        };
        p.payload_lru.remove(&(payload.touched, name.to_owned()));
        p.payload_clock = p.payload_clock.wrapping_add(1);
        payload.touched = p.payload_clock;
        p.payload_lru.insert((payload.touched, name.to_owned()));
    }

    fn retain_encoded(&mut self, name: String, bytes: Option<Vec<u8>>) {
        let charge = encoded_payload_bytes(&name, &bytes);
        if charge > SNAPSHOT_BYTES {
            return;
        }
        let p = self.persistence.as_mut().unwrap();
        if let Some(old) = p.payloads.remove(&name) {
            p.payload_lru.remove(&(old.touched, name.clone()));
            self.stats.snapshot_bytes = self
                .stats
                .snapshot_bytes
                .saturating_sub(encoded_payload_bytes(&name, &old.bytes));
        }
        while self.stats.snapshot_bytes.saturating_add(charge) > SNAPSHOT_BYTES {
            let Some((_, old_name)) = p.payload_lru.pop_first() else {
                break;
            };
            if let Some(old) = p.payloads.remove(&old_name) {
                self.stats.snapshot_bytes = self
                    .stats
                    .snapshot_bytes
                    .saturating_sub(encoded_payload_bytes(&old_name, &old.bytes));
            }
        }
        p.payload_clock = p.payload_clock.wrapping_add(1);
        p.payload_lru.insert((p.payload_clock, name.clone()));
        p.payloads.insert(
            name,
            EncodedPayload {
                bytes,
                touched: p.payload_clock,
            },
        );
        self.stats.snapshot_bytes += charge;
        self.stats.snapshot_complete = false;
    }

    pub fn configure(&mut self, root: &Path, project_identity: &str) {
        let identity = format!("{}\0{project_identity}", root.display());
        if self.configured_identity.as_deref() == Some(&identity) {
            return;
        }
        let _ = self.flush();
        *self = Self::open(root, project_identity);
    }

    /// Includes encoded startup/pending buffers, not only decoded code. Used by
    /// the coordinator's aggregate retained-session budget.
    pub fn resident_bytes(&self) -> usize {
        self.stats
            .resident_bytes
            .saturating_add(self.stats.metadata_bytes)
            .saturating_add(self.frontier_account.live_bytes()+std::mem::size_of::<dm_work::retained_memory::AllocationAccount>()+32)
            .saturating_add(self.stats.snapshot_bytes)
            .saturating_add(self.persistence.as_ref().map_or(0,|p|p.context_publisher.lock().unwrap_or_else(|e|e.into_inner()).retained_bytes()))
            .saturating_add(self.persistence.as_ref().map_or(0,|p|p.context_pages_publisher.lock().unwrap_or_else(|e|e.into_inner()).retained_bytes()+p.admitted_context_pin.lock().unwrap_or_else(|e|e.into_inner()).as_ref().map_or(0,dm_store::RootPin::retained_bytes)))
            .saturating_add(self.persistence.as_ref().map_or(0,|p|p.admitted_index_pin.lock().unwrap_or_else(|e|e.into_inner()).as_ref().map_or(0,dm_store::RootPin::retained_bytes)))
            .saturating_add(self.persistence.as_ref().map_or(0,|p|p.certificate_artifacts_namespace.capacity()+p.certificate_artifacts.iter().map(|(_,receipt)|32+receipt.retained_bytes()+96).sum::<usize>()+p.certificate_reader_pins.values().map(|pin|pin.retained_bytes()+32+96).sum::<usize>()))
            .saturating_add(self.persistence.as_ref().map_or(0, |p| p.pending_bytes.saturating_add(p.pending_range_stage.as_ref().map_or(0,dm_store::ProducerStage::retained_bytes)).saturating_add(p.pending_certificate_bytes).saturating_add(p.witness_memo_bytes).saturating_add(p.committed_witnesses.len().saturating_mul(512))))
            .saturating_add((self.pending_shared.len()+self.pending_private.len()).saturating_mul(64))
            .saturating_add(self.private_scope_bytes).saturating_add(self.range_projection_bytes).saturating_add(self.context_candidate_pages.resident_bytes())
    }
    pub fn release_encoded_snapshot(&mut self) {
        let _ = self.flush();
        if let Some(p) = self.persistence.as_mut() {
            p.payloads.clear();
            p.payload_lru.clear();
            p.bulk_read_failed = false;
        }
        self.stats.snapshot_bytes = 0;
        self.stats.snapshot_complete = false;
    }

    /// Release decoded code under aggregate session pressure without losing
    /// procedure identities, fact observations or persisted payload handles.
    /// Future installs still obey the graph's configured resident-byte limit.
    /// Returns the charged decoded bytes released by this call.
    pub fn trim_decoded_to(&mut self, limit: usize) -> usize {
        let before = self.stats.resident_bytes;
        self.trim_to(limit);
        before.saturating_sub(self.stats.resident_bytes)
    }

    /// Drop optional interning/restore indexes without dropping live query
    /// witnesses. Candidates and Salsa inputs retain their immutable payloads;
    /// subsequent installs can rebuild these acceleration indexes on demand.
    pub fn trim_metadata_accelerators(&mut self) -> usize {
        let before = self.stats.metadata_bytes;
        let mut freed = self.decoded_nodes.bytes.saturating_add(self.range_projection_bytes);
        self.range_projections.clear();self.range_projection_bytes=0;
        self.decoded_nodes = DecodedDagNodes::default();
        for (key, value) in &self.values {
            freed = freed.saturating_add(key.capacity() + 96);
            if Arc::strong_count(value) == 1 {
                freed = freed.saturating_add(value_heap(value));
            }
        }
        self.values.clear();
        if let Some(p) = self.persistence.as_mut() {
            p.fact_rows.clear();
            p.value_rows.clear();
            p.witness_memo_bytes = 0;
            p.committed_witnesses.clear();
        }
        for (key, value) in &self.readsets {
            freed = freed.saturating_add(
                key.capacity() * std::mem::size_of::<(FactId, usize)>() + 96,
            );
            if value.strong_count() == 0 {
                freed = freed.saturating_add(
                    key.len() * std::mem::size_of::<CompactWitness>(),
                );
            }
        }
        self.readsets.clear();
        self.stats.metadata_bytes = self.stats.metadata_bytes.saturating_sub(freed);
        before.saturating_sub(self.stats.metadata_bytes)
    }

    /// Publication pressure tier: retain validated disk identities and compact
    /// dependency edges, restoring exact witness pages only for affected readers.
    pub fn compact_validated_candidates(&mut self) -> usize {
        if self.persistence.is_none() || self.flush().is_err() { return 0; }
        let before = self.resident_bytes();
        for (key, record) in &self.records {
            if !record.active { continue; }
            let Some(candidate) = current_candidate(&self.db, record.input) else { continue; };
            let Some(disk) = candidate.disk.clone() else { continue; };
            let mut facts: Vec<_> = candidate.dependencies.iter().map(|w|w.fact).collect();
            facts.sort_unstable();
            self.certificates.insert(key.clone(), ValidatedCertificate {
                id: record.id, descriptor: CompactDescriptor::new(&candidate.descriptor), disk:CompactIdentity::new(&disk.key),
                facts, valid: true, active:true, context_only:false,
            });
        }
        let mut reverse: BTreeMap<FactId, Vec<u32>> = BTreeMap::new();
        // Source IDs are monotonic: vector edges need neither a node per reader
        // nor sorting, and can be shared while only affected witnesses restore.
        let mut certificates: Vec<_> = self.certificates.values().collect();
        certificates.sort_unstable_by_key(|certificate| certificate.id);
        for certificate in certificates {
            for fact in &certificate.facts { reverse.entry(*fact).or_default().push(certificate.id); }
        }
        self.compact_reverse = reverse.into_iter().map(|(fact,readers)|(fact,readers.into())).collect();
        self.reverse.clear();
        self.records.clear(); self.shared_facts.clear(); self.values.clear(); self.readsets.clear();
        self.decoded_nodes = DecodedDagNodes::default();
        self.pending_shared.clear(); self.pending_private.clear(); self.lru.clear(); self.dirty.clear();
        self.db = Database::default();
        self.stats.resident_bytes = 0;
        self.stats.facts = 0;
        self.stats.procedures = self.certificates.len();
        self.stats.metadata_bytes = self.certificates.iter().map(|(key,c)|
            certificate_heap(key,c)).sum::<usize>()
            + self.fact_names.iter().map(|fact| fact_heap(fact)+96).sum::<usize>()+self.fact_sources.charge()
            + self.compact_reverse.values().map(|readers| 96+readers.len()*4).sum::<usize>()
            + self.procedure_names.iter().map(|key| key.path.capacity()+96).sum::<usize>();
        before.saturating_sub(self.resident_bytes())
    }

    /// Bound the live Salsa validation frontier independently of the decoded
    /// artifact budget. Immutable exact witnesses remain in packed disk pages;
    /// compact certificates authorize only already validated current candidates.
    pub fn finish_validation_window(&mut self)->usize {
        let frontier_bytes:usize=self.records.values().map(|record|record.witness_bytes+record.descriptor_bytes+512).sum();
        if self.records.len()<4096&&frontier_bytes<32*1024*1024 {return 0;}
        if self.persistence.is_none()||self.flush().is_err() {return 0;}
        let before=self.resident_bytes();
        let mut misses=Vec::new();let mut edges:BTreeMap<FactId,Vec<u32>>=BTreeMap::new();
        for (key,record) in &self.records {
            let candidate=record.input.candidate(&self.db).as_ref();
            if let Some(candidate)=candidate.filter(|candidate|candidate.disk.is_some()) {
                let valid=record.active&&!self.dirty.contains(key)&&current_candidate(&self.db,record.input).is_some();
                let mut facts:Vec<_>=candidate.dependencies.iter().map(|witness|witness.fact).collect();facts.sort_unstable();facts.dedup();
                for &fact in &facts {edges.entry(fact).or_default().push(record.id);}
                self.certificates.insert(key.clone(),ValidatedCertificate {id:record.id,descriptor:CompactDescriptor::new(&record.descriptor),
                    disk:CompactIdentity::new(&candidate.disk.as_ref().unwrap().key),facts,valid,active:record.active,context_only:false});
                if !valid {self.dirty.insert(key.clone());if let Some(p)=&mut self.persistence {p.headers_seen.remove(key);}}
            } else {
                // A descriptor without persisted witnesses is a miss, never a
                // reusable certificate. Preserve it across the epoch boundary.
                misses.push((key.clone(),record.descriptor.clone(),record.active,record.id));
            }
        }
        for (fact,mut added) in edges {
            added.sort_unstable();added.dedup();let readers=self.compact_reverse.entry(fact).or_default();
            if readers.last().zip(added.first()).is_none_or(|(old,new)|old<new) {readers.extend(added);}
            else {for id in added {if let Err(at)=readers.binary_search(&id) {readers.insert(at,id);}}}
        }
        self.records.clear();self.shared_facts.clear();self.reverse.clear();self.values.clear();self.readsets.clear();
        self.decoded_nodes=DecodedDagNodes::default();self.pending_shared.clear();self.pending_private.clear();self.lru.clear();
        self.db=Database::default();self.stats.resident_bytes=0;self.stats.facts=0;
        if let Some(p)=&mut self.persistence {p.fact_rows.clear();p.value_rows.clear();p.witness_memo_bytes=0;}
        self.stats.procedures=self.certificates.len();
        self.stats.metadata_bytes=self.certificates.iter().map(|(key,c)|certificate_heap(key,c)).sum::<usize>()
            +self.fact_names.iter().map(|fact|fact_heap(fact)+96).sum::<usize>()+self.fact_sources.charge()
            +self.compact_reverse.values().map(|readers|96+readers.capacity()*4).sum::<usize>()
            +self.procedure_names.iter().map(|key|key.path.capacity()+96).sum::<usize>();
        for (key,descriptor,active,id) in misses {
            let input=ProcedureInput::new(&self.db,descriptor.clone(),None,Vec::new());
            let descriptor_bytes=(descriptor.body_digest.len()+descriptor.frame_digest.len())*4;
            self.stats.metadata_bytes+=512+key.path.capacity()*2+descriptor_bytes;self.stats.procedures+=1;
            self.records.insert(key,Record {id,input,descriptor,facts:BTreeMap::new(),witness_bytes:0,resident_bytes:0,
                artifact:None,touched:0,active,descriptor_bytes});
        }
        before.saturating_sub(self.resident_bytes())
    }

    fn restore_certificate_readers(&mut self, ids: &BTreeSet<FactId>) {
        self.restore_certificate_readers_selected(ids,&|_,_|true);
    }
    fn restore_certificate_readers_selected(&mut self, ids:&BTreeSet<FactId>, selected:&impl Fn(&ProcKey,&BindingFact)->bool) {
        let readers: BTreeSet<_> = ids.iter().flat_map(|id|
            self.compact_reverse.get(id).into_iter().flat_map(|readers|readers.iter()))
            .copied().collect();
        let keys: Vec<_> = readers.into_iter().filter_map(|id| {
            let key = &self.procedure_names[id as usize];
            let certificate = self.certificates.get_mut(key)?;
            if !certificate.facts.iter().any(|id|ids.contains(id)&&{
                let fact=&self.fact_names[*id as usize];fact.is_shared()||selected(key,fact)
            }) {return None;}
            certificate.valid = false;
            Some(key.clone())
        }).collect();
        for key in &keys {self.invalidate_context_candidate(key);}
        if let Some(p) = self.persistence.as_mut() {
            for key in &keys { p.headers_seen.remove(key); }
        }
        // Failed or corrupt reads leave revoked certificates, forcing lowering.
        let _ = self.prepare_keys(&keys);
    }

    pub fn dependencies(&self, key: &ProcKey) -> Option<Arc<[BindingWitness]>> {
        let record = self.records.get(key)?;
        record
            .input
            .candidate(&self.db)
            .as_ref()
            .map(|c| c.dependencies.iter().map(|w| BindingWitness {
                fact: (*self.fact_names[w.fact as usize]).clone(),
                value: (*w.value).clone(),
            }).collect::<Vec<_>>().into())
    }

    pub fn flush(&mut self) -> io::Result<()> {
        let Some(persistence) = self.persistence.as_mut() else {
            return Ok(());
        };
        pages::seal(persistence);
        if persistence.pending.is_empty() {
            return Ok(());
        }
        // Retain ownership of the exact encoded batch until Applied. Failure
        // restores the bounded pending records; no witness can claim a failed
        // or conflicted publication was durable.
        let pending=std::mem::take(&mut persistence.pending);
        let committed:Vec<_>=pending.keys().filter(|key|key.namespace==persistence.facts_namespace||key.namespace==persistence.values_namespace).cloned().collect();
        let mut changes=pending.into_iter().map(|(key,bytes)|dm_store::Change::Put(key,bytes)).collect::<Vec<_>>();
        let result=pages::publish_pending(persistence,&mut changes);
        if !matches!(result,Ok(dm_store::Commit::Applied)) {
            for change in changes {if let dm_store::Change::Put(key,bytes)=change{persistence.pending.insert(key,bytes);}}
            return match result{Err(error)=>Err(error),_=>Err(io::Error::new(io::ErrorKind::WouldBlock,"procedure graph publication conflicted"))};
        }
        persistence.pending_bytes=0;
        persistence.pending_dependencies.clear();
        persistence.pending_range_stage=None;
        if persistence.committed_witnesses.len().saturating_add(committed.len())
            > COMMITTED_WITNESS_ROWS {
            persistence.committed_witnesses.clear();
        }
        persistence.committed_witnesses.extend(committed.into_iter().take(COMMITTED_WITNESS_ROWS));
        Ok(())
    }

    fn ensure_record(&mut self, key: &ProcKey, descriptor: &ProcDescriptor) -> bool {
        // Reading an unchanged live query is not a semantic mutation. Preserve
        // its authenticated output page; actual descriptor/candidate/fact
        // changes revoke the page through the ordinary mutation paths below.
        if self.records.get(key).is_some_and(|record|record.active && record.descriptor==*descriptor) {return true;}
        self.invalidate_context_candidate(key);
        if key.path.len() > 16 * 1024
            || descriptor.body_digest.len() > 256
            || descriptor.frame_digest.len() > 256
        {
            return false;
        }
        if let Some(record) = self.records.get_mut(key) {
            record.active = true;
            if record.descriptor != *descriptor {
                let bytes = (descriptor.body_digest.len() + descriptor.frame_digest.len()) * 4;
                let growth = bytes.saturating_sub(record.descriptor_bytes);
                self.stats.metadata_bytes += growth;
                self.stats.metadata_nodes_rebuilt += 1;
                self.stats.metadata_bytes_rebuilt += descriptor.body_digest.len()+descriptor.frame_digest.len();
                record.descriptor_bytes = record.descriptor_bytes.max(bytes);
                // Old outputs must cease to be observable immediately, even
                // when lowering the replacement later fails.
                record
                    .input
                    .set_descriptor(&mut self.db)
                    .to(descriptor.clone());
                record.descriptor = descriptor.clone();
            }
            return true;
        }
        let bytes = 512usize
            .saturating_add(key.path.len() * 2)
            .saturating_add(descriptor.body_digest.len() * 4)
            .saturating_add(descriptor.frame_digest.len() * 4);
        if self.stats.procedures >= self.limits.procedures {
            return false;
        }
        let input = ProcedureInput::new(&self.db, descriptor.clone(), None, Vec::new());
        let id = if let Some(certificate) = self.certificates.remove(key) {
            self.stats.procedures = self.stats.procedures.saturating_sub(1);
            self.stats.metadata_bytes = self.stats.metadata_bytes.saturating_sub(
                certificate_heap(key,&certificate),
            );
            for fact in certificate.facts {
                if let Some(readers) = self.reverse.get_mut(&fact) { readers.remove(&certificate.id); }
            }
            certificate.id
        } else {
            let id = u32::try_from(self.procedure_names.len()).expect("procedure index exceeds address space");
            self.procedure_names.push(key.clone()); id
        };
        self.records.insert(
            key.clone(),
            Record {
                id,
                input,
                descriptor: descriptor.clone(),
                facts: BTreeMap::new(),
                witness_bytes: 0,
                resident_bytes: 0,
                artifact: None,
                touched: 0,
                active: true,
                descriptor_bytes: (descriptor.body_digest.len() + descriptor.frame_digest.len())
                    * 4,
            },
        );
        self.stats.procedures += 1;
        self.stats.metadata_bytes += bytes;
        self.stats.metadata_nodes_rebuilt += 1;
        self.stats.metadata_bytes_rebuilt += bytes;
        true
    }

    pub fn probe(&mut self, key: &ProcKey, descriptor: &ProcDescriptor) -> ProcedureProbe {
        if let Some(disk) = self.certificates.get(key).filter(|c| c.valid && c.descriptor.matches(descriptor)).map(|c| ProcedureMemoRef {key:c.disk.text()}) {
            if let Some(envelope) = self.load_payload(&disk) {
                self.stats.disk_hits += 1;
                return ProcedureProbe::Resident(ProcedureArtifact::Prepared(envelope));
            }
            self.invalidate_context_candidate(key);
            if let Some(certificate) = self.certificates.get_mut(key) { certificate.valid = false; }
            self.stats.misses += 1;
            return ProcedureProbe::Miss;
        }
        if !self.ensure_record(key, descriptor) {
            self.stats.misses += 1;
            return ProcedureProbe::Miss;
        }
        let input = self.records[key].input;
        let candidate = current_candidate(&self.db, input);
        if let Some(candidate) = candidate {
            if let Some(decoded) = self.records[key]
                .artifact
                .as_ref()
                .filter(|decoded| decoded.generation == candidate.generation)
            {
                let artifact = decoded.artifact.clone();
                self.touch(key);
                self.stats.resident_hits += 1;
                return ProcedureProbe::Resident(artifact);
            }
            if let Some(disk) = &candidate.disk {
                let disk = disk.clone();
                let generation = candidate.generation;
                if let Some(envelope) = self.load_payload(&disk) {
                    let artifact = ProcedureArtifact::Prepared(Arc::clone(&envelope));
                    // Residency never mutates semantic candidates or rebuilds
                    // a portable readset. Its exact candidate was just checked.
                    let record = self.records.get_mut(key).unwrap();
                    self.stats.resident_bytes = self.stats.resident_bytes.saturating_sub(record.resident_bytes);
                    record.resident_bytes = artifact.resident_bytes();
                    self.stats.resident_bytes += record.resident_bytes;
                    record.artifact = Some(DecodedArtifact { generation, artifact: artifact.clone() });
                    self.touch(key);
                    self.trim();
                    self.stats.disk_hits += 1;
                    return ProcedureProbe::Resident(artifact);
                }
                self.stats.misses += 1;
                return ProcedureProbe::Miss;
            }
        }
        self.stats.misses += 1;
        ProcedureProbe::Miss
    }

    /// A memo returned by compile_memo has been validated against the current
    /// frozen frame. The descriptor must still be current when workers finish.
    pub fn install(
        &mut self,
        key: ProcKey,
        descriptor: ProcDescriptor,
        memo: Arc<ProcedureMemo>,
        disk: Option<ProcedureMemoRef>,
    ) -> bool {
        let dependencies: Arc<[BindingWitness]> = memo.dependencies.clone().into();
        self.install_candidate(
            key,
            descriptor,
            dependencies,
            Some(ProcedureArtifact::Symbolic(memo)),
            disk,
            false,
        )
    }

    /// Prepared metadata must have empty symbolic code and current relative
    /// statement origins. Absolute DBG locations are applied after this stage.
    pub fn install_prepared(
        &mut self,
        key: ProcKey,
        descriptor: ProcDescriptor,
        envelope: Arc<PreparedProcedureEnvelope>,
        dependencies: Arc<[BindingWitness]>,
        disk: Option<ProcedureMemoRef>,
    ) -> bool {
        self.install_prepared_inner(key,descriptor,envelope,dependencies,disk,None)
    }
    pub(crate) fn install_worker_prepared(&mut self,key:ProcKey,descriptor:ProcDescriptor,prepared:WorkerPrepared,dependencies:Arc<[BindingWitness]>)->bool{
        self.install_prepared_inner(key,descriptor,prepared.envelope,dependencies,None,prepared.encoded)
    }
    fn install_prepared_inner(&mut self,key:ProcKey,descriptor:ProcDescriptor,envelope:Arc<PreparedProcedureEnvelope>,dependencies:Arc<[BindingWitness]>,disk:Option<ProcedureMemoRef>,encoded:Option<(Vec<u8>,String,usize)>)->bool{
        if !envelope.metadata.code.items.is_empty() {
            return false;
        }
        if self
            .records
            .get(&key)
            .is_some_and(|r| r.descriptor != descriptor)
        {
            return false;
        }
        let persisted = std::time::Instant::now();
        let persisted_reference = self.persist_prepared(&key, &descriptor, &envelope, &dependencies,encoded);
        let envelope = if let Some(reference)=&persisted_reference {
            crate::shared_artifacts::intern("prepared-procedure",&reference.key,envelope)
        } else {envelope};
        let disk = persisted_reference.or(disk);
        self.stats.prepared_persist_seconds += persisted.elapsed().as_secs_f64();
        let installed = std::time::Instant::now();
        let result = self.install_candidate(
            key,
            descriptor,
            dependencies,
            Some(ProcedureArtifact::Prepared(envelope)),
            disk,
            false,
        );
        self.stats.candidate_install_seconds += installed.elapsed().as_secs_f64();
        result
    }

    /// Restore only a compact witness/reference record on cold start. Resolve
    /// actual current facts before trusting persisted witnesses; the producer
    /// must also verify the disk record's checksum and stage fingerprint.
    pub fn restore_disk(
        &mut self,
        key: ProcKey,
        descriptor: ProcDescriptor,
        dependencies: Arc<[BindingWitness]>,
        disk: ProcedureMemoRef,
        mut resolve: impl FnMut(&ProcKey, &BindingFact) -> FactValue,
    ) -> bool {
        if dependencies
            .iter()
            .any(|w| resolve(&key, &w.fact) != w.value)
        {
            return false;
        }
        self.install_candidate(key, descriptor, dependencies, None, Some(disk), false)
    }

    fn intern_fact(&mut self, fact: &BindingFact) -> FactId {
        if let Some(id) = self.fact_ids.get(fact) { return *id; }
        let id = u32::try_from(self.fact_names.len()).expect("semantic fact index exceeds address space");
        let fact = Arc::new(fact.clone());
        self.stats.metadata_bytes += fact_heap(&fact)+96;
        self.stats.metadata_nodes_rebuilt += 1;
        self.stats.metadata_bytes_rebuilt += fact_heap(&fact)+96;
        let index_bytes=self.fact_sources.insert(&fact,id);
        self.stats.metadata_bytes+=index_bytes;self.stats.metadata_bytes_rebuilt+=index_bytes;
        self.fact_ids.insert(Arc::clone(&fact), id);
        self.fact_names.push(fact);
        id
    }
    fn intern_value(&mut self, value: &FactValue) -> Arc<FactValue> {
        let key = serde_json::to_vec(value).expect("semantic value serialization");
        if let Some(value) = self.values.get(&key) { return Arc::clone(value); }
        let value = Arc::new(value.clone());
        self.stats.metadata_bytes += key.capacity()+value_heap(&value)+96;
        self.stats.metadata_nodes_rebuilt += 1;
        self.stats.metadata_bytes_rebuilt += key.capacity()+value_heap(&value)+96;
        self.values.insert(key, Arc::clone(&value));
        value
    }

    fn install_candidate(
        &mut self, key: ProcKey, descriptor: ProcDescriptor,
        dependencies: Arc<[BindingWitness]>, artifact: Option<ProcedureArtifact>,
        disk: Option<ProcedureMemoRef>, untrusted: bool,
    ) -> bool {
        let coherent = dependencies.iter().any(|w| w.fact == BindingFact::SharedPresence)
            && dependencies.windows(2).all(|p| p[0].fact < p[1].fact);
        if !coherent {
            self.stats.refused_installs += 1;
            return false;
        }
        let compact: Vec<CompactWitness> = dependencies.iter().map(|w| {
            CompactWitness { fact: self.intern_fact(&w.fact), value: self.intern_value(&w.value) }
        }).collect();
        self.install_compact_candidate(key, descriptor, compact, artifact, disk, untrusted)
    }

    // Packed certificate arenas already own canonical facts and values. Admit
    // their compact edges through exactly the same validation and Salsa path as
    // fresh lowering, without cloning/serializing descriptors for every reader.
    fn install_compact_candidate(
        &mut self, key: ProcKey, descriptor: ProcDescriptor,
        compact: Vec<CompactWitness>, artifact: Option<ProcedureArtifact>,
        disk: Option<ProcedureMemoRef>, untrusted: bool,
    ) -> bool {

        let coherent = compact.iter().any(|w| self.fact_names[w.fact as usize].as_ref() == &BindingFact::SharedPresence)
            && compact.windows(2).all(|p| self.fact_names[p[0].fact as usize] < self.fact_names[p[1].fact as usize]);
        if !coherent || disk.as_ref().is_some_and(|r| r.key.is_empty() || r.key.len()>1024)
            || self.records.get(&key).is_some_and(|r| r.descriptor != descriptor)
            || !self.ensure_record(&key, &descriptor) {
            self.stats.refused_installs += 1;
            return false;
        }
        let readset_key: Vec<_> = compact.iter().map(|w| (w.fact, Arc::as_ptr(&w.value) as usize)).collect();
        let dependencies: Arc<[CompactWitness]> = if let Some(shared) = self.readsets.get(&readset_key).and_then(std::sync::Weak::upgrade) { shared }
            else {
                if let Some((old_key, _)) = self.readsets.remove_entry(&readset_key) {
                    self.stats.metadata_bytes = self.stats.metadata_bytes.saturating_sub(old_key.capacity()*std::mem::size_of::<(FactId,usize)>()+old_key.len()*std::mem::size_of::<CompactWitness>()+96);
                }
                let shared: Arc<[CompactWitness]> = compact.into();
                self.stats.metadata_bytes += readset_key.capacity()*std::mem::size_of::<(FactId,usize)>()+shared.len()*std::mem::size_of::<CompactWitness>()+96;
                self.readsets.insert(readset_key, Arc::downgrade(&shared)); shared
            };
        // Available facts certify the current revision. An asynchronous lowering
        // result cannot overwrite a conflicting positive OR negative observation.
        if !untrusted && dependencies.iter().any(|w| {
            let facts = if self.fact_names[w.fact as usize].is_shared() { &self.shared_facts } else { &self.records[&key].facts };
            facts.get(&w.fact).is_some_and(|f| f.input.value(&self.db).as_ref().is_some_and(|value| value != &w.value))
        }) {
            self.stats.refused_installs += 1;
            return false;
        }
        let input = self.records[&key].input;
        let procedure_id = self.records[&key].id;
        self.clear_pending_private(procedure_id);
        let old_candidate = input.candidate(&self.db).as_ref().cloned();
        let mut inputs = Vec::with_capacity(dependencies.len());
        for witness in dependencies.iter() {
            let facts = if self.fact_names[witness.fact as usize].is_shared() { &mut self.shared_facts }
                else { &mut self.records.get_mut(&key).unwrap().facts };
            let fact = facts.entry(witness.fact).or_insert_with(|| {
                self.stats.facts += 1;
                self.stats.metadata_bytes += 64;
                ObservedFact { input: FactInput::new(&self.db, (!untrusted).then(|| Arc::clone(&witness.value))), value_bytes: 0 }
            });
            if !untrusted && fact.input.value(&self.db).is_none() {
                fact.input.set_value(&mut self.db).to(Some(Arc::clone(&witness.value)));
            }
            if fact.input.value(&self.db).is_none() {
                if self.fact_names[witness.fact as usize].is_shared() { self.pending_shared.insert(witness.fact); }
                else { self.pending_private.insert((procedure_id,witness.fact)); }
            } else {
                if self.fact_names[witness.fact as usize].is_shared() { self.pending_shared.remove(&witness.fact); }
                else { self.pending_private.remove(&(procedure_id,witness.fact)); }
            }
            inputs.push(fact.input);
        }
        let candidate = if let Some(old) = old_candidate.as_ref().filter(|old| old.descriptor == descriptor && old.dependencies == dependencies && old.disk == disk) {
            Arc::clone(old)
        } else {
            if let Some(old) = &old_candidate { for witness in old.dependencies.iter() {
                if let Some(readers) = self.reverse.get_mut(&witness.fact) { readers.remove(&procedure_id); }
            } }
            for witness in dependencies.iter() { self.reverse.entry(witness.fact).or_default().insert(procedure_id); }
            self.stats.metadata_nodes_rebuilt += 1;
            self.stats.metadata_bytes_rebuilt += std::mem::size_of::<Candidate>()+descriptor.body_digest.len()+descriptor.frame_digest.len();
            Arc::new(Candidate { generation: old_candidate.as_ref().map_or(1, |old| old.generation.checked_add(1).expect("candidate generation overflow")), descriptor, dependencies, disk })
        };
        // Rehydrating the same immutable candidate is a residency event, not
        // an output change. Revoke only when its semantic identity changes.
        let candidate_changed=old_candidate.as_ref().is_none_or(|old| !Arc::ptr_eq(old, &candidate));
        if candidate_changed {self.invalidate_context_candidate(&key);}
        let witness_bytes = candidate.dependencies.len()*(std::mem::size_of::<FactInput>()+QUERY_EDGE_BYTES+32)+128
            +candidate.disk.as_ref().map_or(0, |r| r.key.len()+64);
        let record = self.records.get_mut(&key).unwrap();
        self.stats.metadata_bytes = self.stats.metadata_bytes.saturating_sub(record.witness_bytes)+witness_bytes;
        record.witness_bytes = witness_bytes;
        self.stats.resident_bytes = self.stats.resident_bytes.saturating_sub(record.resident_bytes);
        record.resident_bytes = artifact.as_ref().map_or(0, ProcedureArtifact::resident_bytes);
        self.stats.resident_bytes += record.resident_bytes;
        self.lru.remove(&(record.touched, key.clone()));
        if input.facts(&self.db) != &inputs { input.set_facts(&mut self.db).to(inputs); }
        if candidate_changed {
            input.set_candidate(&mut self.db).to(Some(Arc::clone(&candidate)));
        }
        record.artifact = artifact.map(|artifact| DecodedArtifact { generation: candidate.generation, artifact });
        self.dirty.remove(&key);
        let _ = current_candidate(&self.db, input);
        self.stats.installs += 1;
        // Full interner collection is linear in the graph. Geometric cold
        // thresholds keep total collection work linear rather than rescanning
        // a growing project once every 64 installed procedures.
        if self.stats.installs.is_power_of_two() && self.stats.installs >= 1024 {
            self.collect_unused_interns();
        }
        self.touch(&key);
        self.trim();
        true
    }

    fn collect_unused_interns(&mut self) {
        let mut freed = 0usize;
        self.readsets.retain(|key, value| {
            let live = value.strong_count() != 0;
            if !live { freed += key.capacity()*std::mem::size_of::<(FactId,usize)>()+key.len()*std::mem::size_of::<CompactWitness>()+96; }
            live
        });
        self.values.retain(|key, value| {
            let live = Arc::strong_count(value)>1;
            if !live { freed += key.capacity()+value_heap(value)+96; }
            live
        });
        self.stats.metadata_bytes = self.stats.metadata_bytes.saturating_sub(freed);
    }

    fn trace_memory(&self, stage: &str) {
        if std::env::var_os("DM_BUILD_TRACE").is_none() {
            return;
        }
        let pending_bytes = self.persistence.as_ref().map_or(0, |p| p.pending_bytes);
        eprintln!(
            "DM_BUILD_TRACE procedure graph {stage}: {} procedures, {} facts, {} installs, {} refusals, {} evictions, {} resident bytes, {} metadata bytes, {} snapshot bytes, {} pending bytes, {} prefetch batches, {} single reads",
            self.stats.procedures,
            self.stats.facts,
            self.stats.installs,
            self.stats.refused_installs,
            self.stats.evictions,
            self.stats.resident_bytes,
            self.stats.metadata_bytes,
            self.stats.snapshot_bytes,
            pending_bytes,
            self.stats.prefetch_batches,
            self.stats.payload_single_reads,
        );
    }

    fn persist_prepared(
        &mut self,
        key: &ProcKey,
        descriptor: &ProcDescriptor,
        envelope: &PreparedProcedureEnvelope,
        dependencies: &[BindingWitness],
        encoded:Option<(Vec<u8>,String,usize)>,
    ) -> Option<ProcedureMemoRef> {
        self.persistence.as_ref()?;
        let (payload,name,raw_bytes)=if let Some(encoded)=encoded{encoded}else{
            let raw=envelope.encode().ok()?;let raw_bytes=raw.len();let payload=encode_graph_payload(raw)?;
            let name=format!("{:x}",Sha256::digest(&payload));(payload,name,raw_bytes)
        };
        self.stats.prepared_payload_raw_bytes+=raw_bytes;self.stats.prepared_payload_stored_bytes+=payload.len();
        if payload.len() > MAX_PAYLOAD {
            return None;
        }
        let mut records = Vec::new();
        let mut witnesses = Vec::with_capacity(dependencies.len());
        let mut packed_witnesses = Vec::with_capacity(dependencies.len());
        let mut certificate_charge = key.path.len()+descriptor.body_digest.len()+descriptor.frame_digest.len()+512;
        for witness in dependencies {
            let fact_id = self.intern_fact(&witness.fact);
            let p = self.persistence.as_mut()?;
            if p.witness_memo_bytes >= WITNESS_MEMO_BYTES {
                p.fact_rows.clear();
                p.value_rows.clear();
                p.witness_memo_bytes = 0;
            }
            let fact = if let Some(row) = p.fact_rows.get(&fact_id) {
                row.clone()
            } else {
                let row = WitnessRow::encode(&witness.fact)?;
                if p.witness_memo_bytes.saturating_add(row.charge()) <= WITNESS_MEMO_BYTES {
                    p.witness_memo_bytes += row.charge();
                    p.fact_rows.insert(fact_id, row.clone());
                }
                row
            };
            let value_key = WitnessValueKey::from(&witness.value);
            let value = if let Some(row) = p.value_rows.get(&value_key) {
                row.clone()
            } else {
                let row = WitnessRow::encode(&witness.value)?;
                let key_heap = match &value_key { WitnessValueKey::Text(v) => v.capacity(), _ => 0 };
                let charge = row.charge().saturating_add(key_heap);
                if p.witness_memo_bytes.saturating_add(charge) <= WITNESS_MEMO_BYTES {
                    p.witness_memo_bytes += charge;
                    p.value_rows.insert(value_key, row.clone());
                }
                row
            };
            certificate_charge = certificate_charge.saturating_add(fact.charge()+value.charge()+128);
            packed_witnesses.push((fact.clone(),value.clone()));
            witnesses.push((fact.name, value.name));
        }
        let p = self.persistence.as_ref()?;
        let packed=certificate_charge<=8*1024*1024;
        // A candidate has one witness representation. Keeping the entire
        // legacy graph beside every packed page doubles locator/readset writes.
        // Existing legacy rows remain readable; oversized candidates still use
        // that representation, and missing derived rows always permit lowering.
        let readset_name=if packed {None} else {
            for (fact,value) in &packed_witnesses {
                for (namespace,row) in [(&p.facts_namespace,fact),(&p.values_namespace,value)] {
                    let key=dm_store::Key::new(namespace,&row.name);
                    if !p.pending.contains_key(&key)&&!p.committed_witnesses.contains(&key) {
                        records.push((key,row.bytes.to_vec()));
                    }
                }
            }
            let readset=serde_json::to_vec(&DiskReadSet{witnesses}).ok()?;
            let name=format!("{:x}",Sha256::digest(&readset));
            records.push((dm_store::Key::new(&p.readsets_namespace,&name),readset));
            Some(name)
        };
        let disk_header = DiskHeader {
            key:key.clone(),descriptor:descriptor.clone(),dependencies:Vec::new(),readset:readset_name,payload:name.clone(),
        };
        if !packed {
            let header=serde_json::to_vec(&disk_header).ok()?;
            if header.len()>MAX_HEADER {return None;}
            let header_name=format!("{:x}",Sha256::digest(serde_json::to_vec(key).ok()?));
            records.push((dm_store::Key::new(&p.headers_namespace,header_name),header));
        }
        records.push((dm_store::Key::new(&p.payloads_namespace,&name),payload));
        // Shared witness rows commonly recur across thousands of procedures.
        // Budget their actual unique pending growth, rather than repeatedly
        // flushing because duplicate rows were charged as additional storage.
        let records: BTreeMap<_, _> = records.into_iter().collect();
        let record_bytes = records.iter().fold(0usize, |total, (key, bytes)|
            total.saturating_add(pending_record_bytes(key, bytes)));
        let incoming_bytes = records.iter().fold(0usize, |total, (key, bytes)| {
            let old = p.pending.get_key_value(key)
                .map_or(0, |(key, bytes)| pending_record_bytes(key, bytes));
            total.saturating_add(pending_record_bytes(key, bytes).saturating_sub(old))
        });
        let incoming_records = records.keys().filter(|key| !p.pending.contains_key(*key)).count();
        if record_bytes > PENDING_BYTES || records.len() > MAX_PENDING_RECORDS {
            return None;
        }
        if p.pending_bytes.saturating_add(p.pending_certificate_bytes).saturating_add(incoming_bytes).saturating_add(certificate_charge.min(8*1024*1024)) > PENDING_BYTES
            || p.pending.len().saturating_add(incoming_records) > MAX_PENDING_RECORDS.saturating_sub(1025)
        {
            if self.flush().is_err() {
                // Keep the bounded uncommitted batch for retry and decline
                // this new optional cache admission without growing memory.
                return None;
            }
        }
        let p = self.persistence.as_mut()?;
        for (key, bytes) in records {
            let charge = pending_record_bytes(&key, &bytes);
            let previous_charge = p
                .pending
                .get_key_value(&key)
                .map_or(0, |(key, bytes)| pending_record_bytes(key, bytes));
            p.pending_bytes = p.pending_bytes.saturating_add(charge);
            let previous = p.pending.insert(key, bytes);
            if previous.is_some() {
                p.pending_bytes = p.pending_bytes.saturating_sub(previous_charge);
            }
        }
        // A bounded pending certificate arena shares encoded fact/value rows.
        // Page and addressed locator publication use the very same transaction
        // as the compatibility header and prepared procedure payload.
        if packed {
            if p.pending_certificate_bytes.saturating_add(certificate_charge)>8*1024*1024
                || p.pending_certificates.len()>=1024 { pages::seal(p); }
            p.pending_certificate_bytes += certificate_charge;
            p.pending_certificates.push(pages::PendingCertificate {
                header: disk_header, witnesses: packed_witnesses,
            });
        }
        Some(ProcedureMemoRef { key: name })
    }

    fn load_payload(
        &mut self,
        reference: &ProcedureMemoRef,
    ) -> Option<Arc<PreparedProcedureEnvelope>> {
        if let Some(envelope)=crate::shared_artifacts::get("prepared-procedure",&reference.key) {
            return Some(envelope);
        }
        let p = self.persistence.as_mut()?;
        let key = dm_store::Key::new(&p.payloads_namespace, &reference.key);
        if !p.pending.contains_key(&key) && !p.payloads.contains_key(&reference.key) {
            if p.bulk_read_failed {
                return None;
            }
            self.stats.payload_single_reads += 1;
            let read =
                match p
                    .store
                    .read_many_bounded(&[key.clone()], MAX_PAYLOAD, MAX_PAYLOAD + 32, None)
                {
                    Ok(mut batch) => batch.values.pop()?,
                    Err(_) => {
                        p.bulk_read_failed = true;
                        return None;
                    }
                };
            let read=if read.is_some(){read}else{match payload_pages::read(p,&reference.key){Ok(bytes)=>bytes,Err(error)=>{if std::env::var_os("DM_BUILD_TRACE").is_some(){eprintln!("DM_BUILD_TRACE graph paged payload unavailable: {error}");}return None;}}};
            self.retain_encoded(reference.key.clone(), read);
        }
        // Bulk raw prefetch deliberately leaves oversized manifests lazy. Its
        // absence observation must not hide a demanded current paged payload.
        let p=self.persistence.as_ref()?;
        if !p.pending.contains_key(&key)&&p.payloads.get(&reference.key).is_some_and(|payload|payload.bytes.is_none()){
            match payload_pages::read(p,&reference.key){
                Ok(Some(bytes))=>self.retain_encoded(reference.key.clone(),Some(bytes)),
                Ok(None)=>{},
                Err(error)=>{if std::env::var_os("DM_BUILD_TRACE").is_some(){eprintln!("DM_BUILD_TRACE graph paged payload unavailable: {error}");}return None;}
            }
        }
        let p = self.persistence.as_mut()?;
        Self::touch_encoded(p, &reference.key);
        let bytes = p
            .pending
            .get(&key)
            .or_else(|| {
                p.payloads
                    .get(&reference.key)
                    .and_then(|payload| payload.bytes.as_ref())
            })?
            .as_slice();
        if bytes.len() > MAX_PAYLOAD || format!("{:x}", Sha256::digest(bytes)) != reference.key {
            self.stats.corrupt_records += 1;
            return None;
        }
        match decode_graph_payload(bytes).and_then(|raw|PreparedProcedureEnvelope::decode(&raw).map_err(|error|io::Error::new(io::ErrorKind::InvalidData,error.to_string()))) {
            Ok(envelope) => {
                self.stats.disk_decodes += 1;
                Some(crate::shared_artifacts::intern("prepared-procedure",&reference.key,Arc::new(envelope)))
            }
            Err(_) => {
                self.stats.corrupt_records += 1;
                None
            }
        }
    }

    /// Call once per changed skeleton, before probing procedures. Body-only
    /// edits reuse the same revision and perform no semantic fact replay.
    /// The resolver must include each procedure's owner/static overlays.
    pub fn refresh_facts(&mut self, revision: &str, mut resolve: impl FnMut(&ProcKey, &BindingFact) -> FactValue) -> usize {
        if self.revision.as_deref() == Some(revision) {
            let changed = self.refresh_pending(&mut resolve);
            self.reconcile_validated_candidates();
            return changed;
        }
        let ids: BTreeSet<_> = self.reverse.keys().chain(self.compact_reverse.keys()).copied().collect();
        self.restore_certificate_readers(&ids);
        let changed = self.refresh_fact_ids(&ids, &mut resolve);
        self.pending_shared.clear(); self.pending_private.clear();
        self.revision = Some(revision.to_owned());
        self.reconcile_validated_candidates();
        changed
    }

    /// Declaration deltas identify the exact observed keys, including absent
    /// names that became present. Only readers of these keys enter the closure.
    pub fn refresh_changed_facts(&mut self, revision: &str, facts: &BTreeSet<BindingFact>, resolve: impl FnMut(&ProcKey, &BindingFact)->FactValue) -> BTreeSet<ProcKey> {
        self.refresh_changed_facts_scoped(revision,facts,|_,_|true,resolve)
    }

    /// Narrow private readers only with an authenticated producer comparison.
    /// Unknown/legacy readers must be selected. Shared inputs and unresolved
    /// pending observations always retain their complete validation path.
    pub fn refresh_changed_facts_scoped(&mut self, revision:&str, facts:&BTreeSet<BindingFact>, selected:impl Fn(&ProcKey,&BindingFact)->bool, mut resolve:impl FnMut(&ProcKey,&BindingFact)->FactValue)->BTreeSet<ProcKey> {
        let ids:BTreeSet<_>=facts.iter().filter_map(|fact|self.fact_ids.get(fact).copied()).collect();
        self.restore_certificate_readers_selected(&ids,&selected);
        self.refresh_fact_ids_selected(&ids,&selected,&mut resolve);
        self.refresh_pending(&mut resolve);
        self.revision=Some(revision.to_owned());
        self.reconcile_validated_candidates();
        self.dirty.clone()
    }

    /// Resolving an unknown disk fact changes its Salsa input from None even
    /// when its value equals the persisted witness. That is a validation event,
    /// not necessarily a semantic invalidation. Admit only candidates whose
    /// complete current dependency set (including negative observations) and
    /// descriptor pass the normal Salsa query before retiring their dirty flag.
    fn reconcile_validated_candidates(&mut self) {
        let validated: Vec<_> = self.dirty.iter().filter(|key| {
            self.records.get(*key).is_some_and(|record|
                record.active && current_candidate(&self.db, record.input).is_some())
        }).cloned().collect();
        for key in validated { self.dirty.remove(&key); }
        self.stats.invalidated_procedures = self.dirty.len();
    }
    pub fn dirty_keys(&self) -> impl Iterator<Item=&ProcKey> { self.dirty.iter() }
    pub fn has_pending_validation(&self) -> bool { !self.pending_shared.is_empty() || !self.pending_private.is_empty() }
    fn clear_pending_private(&mut self,procedure:u32) {
        let edges:Vec<_>=self.pending_private.range((procedure,0)..=(procedure,u32::MAX)).copied().collect();
        for edge in edges {self.pending_private.remove(&edge);}
    }

    /// Disk candidates add unknown edges, independently of declaration changes.
    /// Replay only those private edges in authored procedure order; shared facts
    /// use one input and one resolution regardless of their reader count.
    fn refresh_pending(&mut self, resolve:&mut impl FnMut(&ProcKey,&BindingFact)->FactValue) -> usize {
        let started=std::time::Instant::now();
        let mut changed=0;
        for id in std::mem::take(&mut self.pending_shared) {
            if self.shared_facts.get(&id).is_none_or(|fact|fact.input.value(&self.db).is_some()) {continue;}
            let fact=Arc::clone(&self.fact_names[id as usize]);
            let resolved={
                let Some(key)=self.reverse.get(&id).into_iter().flatten()
                    .map(|id|&self.procedure_names[*id as usize])
                    .find(|key|self.records.get(*key).is_some_and(|record|record.active)) else {continue;};
                resolve(key,&fact)
            };
            let value=self.intern_value(&resolved);
            self.shared_facts[&id].input.set_value(&mut self.db).to(Some(value));
            // Unknown shared inputs must still dirty every current reader.
            self.dirty_active_shared_readers(id); self.stats.fact_refreshes+=1; changed+=1;
        }
        for (procedure,id) in std::mem::take(&mut self.pending_private) {
            let key=self.procedure_names[procedure as usize].clone();
            let Some(record)=self.records.get(&key).filter(|record|record.active) else {continue;};
            let Some(input)=record.facts.get(&id).filter(|fact|fact.input.value(&self.db).is_none()).map(|fact|fact.input) else {continue;};
            let fact=Arc::clone(&self.fact_names[id as usize]);
            let value=self.intern_value(&resolve(&key,&fact));
            input.set_value(&mut self.db).to(Some(value));
            self.dirty.insert(key); self.stats.fact_refreshes+=1; changed+=1;
        }
        self.stats.changed_facts+=changed;
        self.stats.invalidated_procedures=self.dirty.len();
        self.stats.fact_refresh_seconds+=started.elapsed().as_secs_f64();
        changed
    }

    /// Reader keys are retained only for a changed (or previously unknown)
    /// shared value. Unchanged facts need one active resolution, not a fanout.
    fn dirty_active_shared_readers(&mut self,id:FactId) {
        let names=&self.procedure_names;
        let records=&self.records;
        self.dirty.extend(self.reverse.get(&id).into_iter().flatten()
            .map(|id|&names[*id as usize])
            .filter(|key|records.get(*key).is_some_and(|record|record.active)).cloned());
    }

    fn refresh_fact_ids(&mut self, ids: &BTreeSet<FactId>, resolve: &mut impl FnMut(&ProcKey,&BindingFact)->FactValue) -> usize {
        self.refresh_fact_ids_selected(ids,&|_,_|true,resolve)
    }
    fn refresh_fact_ids_selected(&mut self, ids:&BTreeSet<FactId>, selected:&impl Fn(&ProcKey,&BindingFact)->bool, resolve:&mut impl FnMut(&ProcKey,&BindingFact)->FactValue)->usize {
        let started = std::time::Instant::now();
        let mut changed = 0;
        for id in ids {
            let fact = Arc::clone(&self.fact_names[*id as usize]);
            if fact.is_shared() {
                let resolved={
                    let Some(key)=self.reverse.get(id).into_iter().flatten()
                        .map(|id|&self.procedure_names[*id as usize])
                        .find(|key|self.records.get(*key).is_some_and(|record|record.active)) else {continue;};
                    resolve(key,&fact)
                };
                self.stats.fact_refreshes += 1;
                let value = self.intern_value(&resolved);
                let Some(observed) = self.shared_facts.get_mut(id) else { continue; };
                if observed.input.value(&self.db).as_ref() != Some(&value) {
                    observed.input.set_value(&mut self.db).to(Some(value));
                    self.dirty_active_shared_readers(*id); changed += 1;
                }
            } else {
                let readers:Vec<_>=self.reverse.get(id).into_iter().flatten()
                    .map(|id|&self.procedure_names[*id as usize])
                    .filter(|key|self.records.get(*key).is_some_and(|record|record.active)&&selected(key,&fact)).cloned().collect();
                for key in readers {
                    self.stats.fact_refreshes += 1;
                    let value = self.intern_value(&resolve(&key, &fact));
                    let Some(observed) = self.records.get_mut(&key).and_then(|record| record.facts.get_mut(id)) else { continue; };
                    if observed.input.value(&self.db).as_ref() != Some(&value) {
                        observed.input.set_value(&mut self.db).to(Some(value));
                        self.dirty.insert(key); changed += 1;
                    }
                }
            }
        }
        self.stats.changed_facts += changed;
        self.stats.invalidated_procedures = self.dirty.len();
        self.stats.fact_refresh_seconds += started.elapsed().as_secs_f64();
        changed
    }

    fn touch(&mut self, key: &ProcKey) {
        let record = self.records.get_mut(key).unwrap();
        self.lru.remove(&(record.touched, key.clone()));
        self.clock = self.clock.wrapping_add(1);
        record.touched = self.clock;
        if record.resident_bytes != 0 {
            self.lru.insert((self.clock, key.clone()));
        }
    }
    fn trim(&mut self) {
        self.trim_to(self.limits.resident_bytes);
    }
    fn trim_to(&mut self, limit: usize) {
        while self.stats.resident_bytes > limit {
            let Some((_, key)) = self.lru.pop_first() else {
                break;
            };
            self.evict_artifact(&key);
        }
    }
    fn evict_artifact(&mut self, key: &ProcKey) {
        let record = self.records.get_mut(key).unwrap();
        self.stats.resident_bytes = self
            .stats
            .resident_bytes
            .saturating_sub(record.resident_bytes);
        record.resident_bytes = 0;
        self.lru.remove(&(record.touched, key.clone()));
        record.artifact = None;
        self.stats.evictions += 1;
    }

    /// Deletion immediately removes both resident and disk observations. Input
    /// handles remain bounded and stable if that authored proc later returns.
    pub fn remove(&mut self, key: &ProcKey) {
        self.invalidate_context_candidate(key);
        // A disk-only deletion retires its stable certificate directly. It
        // needs neither a decoded payload nor a newly allocated query input.
        if !self.records.contains_key(key) {
            // Removing a disk-only root must not require capacity for a new
            // live Salsa record. Retire the root even at the metadata limit,
            // then publish the same durable tombstones as resident deletion.
            let Some(certificate)=self.certificates.get_mut(key) else {return;};
            certificate.active=false;
            certificate.valid=false;
        } else {
            self.evict_artifact(key);
            let id=self.records[key].id;
            self.clear_pending_private(id);
            let record = self.records.get_mut(key).unwrap();
            if let Some(candidate) = record.input.candidate(&self.db).as_ref() {
                for witness in candidate.dependencies.iter() {
                    if let Some(readers) = self.reverse.get_mut(&witness.fact) { readers.remove(&record.id); }
                }
            }
            self.dirty.remove(key);
            record.input.set_candidate(&mut self.db).to(None);
            record.input.set_facts(&mut self.db).to(Vec::new());
            let _ = current_candidate(&self.db, record.input);
            // Retain bounded handles, but none of this deleted invocation's facts
            // is current. A re-added body can observe a different subset before a
            // later edit reads one of these dormant facts again.
            for observed in record.facts.values_mut() {
                if observed.input.value(&self.db).is_some() {
                    observed.input.set_value(&mut self.db).to(None);
                }
                self.stats.metadata_bytes = self
                    .stats
                    .metadata_bytes
                    .saturating_sub(observed.value_bytes);
                observed.value_bytes = 0;
            }
            self.stats.metadata_bytes = self
                .stats
                .metadata_bytes
                .saturating_sub(record.witness_bytes);
            record.witness_bytes = 0;
            record.active = false;
        }
        let tombstones = self.persistence.as_ref().and_then(|p| {
            let bytes=serde_json::to_vec(key).ok()?;
            let name=format!("{:x}",Sha256::digest(bytes));
            Some([dm_store::Key::new(&p.headers_namespace,&name),dm_store::Key::new(&p.certificate_heads_namespace,name)])
        });
        if let Some(tombstones)=tombstones {
            // A not-yet-sealed page must not resurrect an invocation after its
            // tombstone. Retaining the conservative byte charge until sealing
            // is safe and avoids rescanning the shared arena for accounting.
            if let Some(p)=self.persistence.as_mut() {p.pending_certificates.retain(|certificate|certificate.header.key!=*key);if let Ok(digest)=pages::artifact_digest(&tombstones[1].name){p.certificate_artifacts.remove(&digest);}}
            let charge=tombstones.iter().map(|key|pending_record_bytes(key,&Vec::new())).sum::<usize>();
            let needs_flush=self.persistence.as_ref().is_some_and(|p|p.pending_bytes.saturating_add(charge)>PENDING_BYTES
                || p.pending.len().saturating_add(2)>MAX_PENDING_RECORDS.saturating_sub(1025));
            if needs_flush && self.flush().is_err() {return;}
            let p=self.persistence.as_mut().unwrap();
            for key in tombstones {
                let charge=pending_record_bytes(&key,&Vec::new());
                let previous_charge=p.pending.get_key_value(&key).map_or(0,|(key,bytes)|pending_record_bytes(key,bytes));
                p.pending.insert(key,Vec::new());
                p.pending_bytes=p.pending_bytes.saturating_sub(previous_charge).saturating_add(charge);
            }
        }
    }
    pub fn retain_keys(&mut self, keys: &BTreeSet<ProcKey>) {
        // A completed generation owns both resident queries and disk-only roots.
        // Omitting certificates lets deleted authored procedures reappear as
        // apparent helper roots during the next output composition.
        let removed: BTreeSet<_> = self.records.iter()
            .filter(|(key,record)|record.active && !keys.contains(*key))
            .map(|(key,_)|key.clone())
            .chain(self.certificates.iter()
                .filter(|(key,certificate)|certificate.active && !keys.contains(*key))
                .map(|(key,_)|key.clone()))
            .collect();
        for key in removed {self.remove(&key);}
    }
}
impl Drop for ProjectProcedureGraph {
    fn drop(&mut self) {
        let _ = self.flush();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn trim_decoded_releases_last_query_arc_without_erasing_fact_tracking() {
        let mut graph = ProjectProcedureGraph::default();
        let key = ProcKey {
            path: "/proc/trim".into(),
            occurrence: 0,
        };
        let descriptor = ProcDescriptor {
            body_digest: "body".into(),
            frame_digest: "frame".into(),
        };
        let envelope = Arc::new(
            PreparedProcedureEnvelope::prepare(&dm_codegen_byond::SimpleProc::default()).unwrap(),
        );
        let weak = Arc::downgrade(&envelope);
        let dependencies: Arc<[BindingWitness]> = vec![BindingWitness {
            fact: BindingFact::SharedPresence,
            value: FactValue::Boolean(true),
        }]
        .into();
        graph.refresh_facts("initial", |_, _| FactValue::Boolean(true));
        assert!(graph.install_prepared(key.clone(), descriptor, envelope, dependencies, None,));
        let before = graph.stats().resident_bytes;
        let revision = salsa::plumbing::current_revision(&graph.db);
        let candidate = current_candidate(&graph.db, graph.records[&key].input)
            .clone()
            .unwrap();
        assert!(before > 0);
        assert!(weak.upgrade().is_some());
        assert_eq!(graph.trim_decoded_to(0), before);
        assert_eq!(graph.stats().resident_bytes, 0);
        assert_eq!(
            salsa::plumbing::current_revision(&graph.db),
            revision,
            "code eviction must not advance the semantic query revision"
        );
        assert!(Arc::ptr_eq(
            &candidate,
            current_candidate(&graph.db, graph.records[&key].input)
                .as_ref()
                .unwrap()
        ));
        assert!(
            weak.upgrade().is_none(),
            "the semantic query must not own the evicted code"
        );
        assert_eq!(graph.stats().procedures, 1);
        assert_eq!(graph.stats().facts, 1);
        assert_eq!(graph.dependencies(&key).unwrap().len(), 1);
        assert_eq!(
            graph.refresh_facts("changed", |_, _| FactValue::Boolean(false)),
            1
        );
    }

    #[test]
    fn bulk_refill_after_pressure_trim_avoids_per_procedure_reads_and_query_writes() {
        let root = std::env::temp_dir().join(format!(
            "dm-graph-bulk-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos(),
        ));
        let descriptor = ProcDescriptor {
            body_digest: "body".into(),
            frame_digest: "frame".into(),
        };
        let dependencies: Arc<[BindingWitness]> = vec![BindingWitness {
            fact: BindingFact::SharedPresence,
            value: FactValue::Boolean(true),
        }]
        .into();
        let mut graph = ProjectProcedureGraph::open(&root, "bulk-test");
        let keys: Vec<_> = (0..32)
            .map(|i| ProcKey {
                path: format!("/proc/p{i}"),
                occurrence: 0,
            })
            .collect();
        for (i, key) in keys.iter().enumerate() {
            let simple = dm_codegen_byond::SimpleProc {
                strings: vec![format!("payload-{i}")],
                ..Default::default()
            };
            assert!(graph.install_prepared(
                key.clone(),
                descriptor.clone(),
                Arc::new(PreparedProcedureEnvelope::prepare(&simple).unwrap()),
                Arc::clone(&dependencies),
                None
            ));
        }
        graph.flush().unwrap();
        graph.trim_decoded_to(0);
        graph.release_encoded_snapshot();
        assert_eq!(graph.stats().snapshot_bytes, 0);
        let revision = salsa::plumbing::current_revision(&graph.db);
        assert_eq!(graph.prefetch(&keys).unwrap(), keys.len());
        assert_eq!(graph.stats().prefetch_batches, 1);
        let charged = graph.stats().snapshot_bytes;
        assert!(charged > 0 && charged <= SNAPSHOT_BYTES);
        for (i, key) in keys.iter().enumerate() {
            let ProcedureProbe::Resident(ProcedureArtifact::Prepared(envelope)) =
                graph.probe(key, &descriptor)
            else {
                panic!("prefetched payload must restore without individual store reads");
            };
            assert_eq!(envelope.metadata.strings, [format!("payload-{i}")]);
        }
        assert_eq!(graph.stats().payload_single_reads, 0);
        assert_eq!(
            salsa::plumbing::current_revision(&graph.db),
            revision,
            "restoring identical code must not mutate semantic inputs"
        );
        graph.trim_decoded_to(0);
        assert_eq!(
            graph.prefetch(&keys).unwrap(),
            0,
            "existing encoded rows need no disk refill"
        );
        assert_eq!(graph.stats().prefetch_batches, 1);
        assert_eq!(graph.stats().snapshot_bytes, charged);
        let missing = ProcKey {
            path: "/proc/missing-payload".into(),
            occurrence: 0,
        };
        assert!(graph.restore_disk(
            missing.clone(),
            descriptor.clone(),
            dependencies,
            ProcedureMemoRef {
                key: "0".repeat(64)
            },
            |_, _| FactValue::Boolean(true)
        ));
        assert_eq!(graph.prefetch(std::slice::from_ref(&missing)).unwrap(), 0);
        for _ in 0..3 {
            assert!(matches!(
                graph.probe(&missing, &descriptor),
                ProcedureProbe::Miss
            ));
        }
        assert_eq!(
            graph.stats().payload_single_reads,
            0,
            "a missing row in a successful bulk read must not reopen the store"
        );
        graph.refresh_facts("removed", |_, _| FactValue::Boolean(false));
        assert!(
            matches!(graph.probe(&keys[0], &descriptor), ProcedureProbe::Miss),
            "prefetched bytes cannot bypass witness validation"
        );
        drop(graph);
        std::fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn prepared_candidate_tracks_positive_and_negative_facts_and_rejects_stale_install() {
        let mut graph = ProjectProcedureGraph::default();
        let key = ProcKey {
            path: "/proc/read".into(),
            occurrence: 0,
        };
        let descriptor = ProcDescriptor {
            body_digest: "body-a".into(),
            frame_digest: "frame".into(),
        };
        let envelope = Arc::new(
            PreparedProcedureEnvelope::prepare(&dm_codegen_byond::SimpleProc::default()).unwrap(),
        );
        let dependencies: Arc<[BindingWitness]> = vec![
            BindingWitness {
                fact: BindingFact::Field("missing".into()),
                value: FactValue::Boolean(false),
            },
            BindingWitness {
                fact: BindingFact::Field("present".into()),
                value: FactValue::Boolean(true),
            },
            BindingWitness {
                fact: BindingFact::SharedPresence,
                value: FactValue::Boolean(true),
            },
        ]
        .into();
        let resolve = |present: bool, missing: bool, fact: &BindingFact| match fact {
            BindingFact::Field(name) if name == "present" => FactValue::Boolean(present),
            BindingFact::Field(name) if name == "missing" => FactValue::Boolean(missing),
            BindingFact::SharedPresence => FactValue::Boolean(true),
            _ => panic!("unexpected observed fact: {fact:?}"),
        };
        graph.refresh_facts("initial", |_, fact| resolve(true, false, fact));
        assert!(graph.install_prepared(
            key.clone(),
            descriptor.clone(),
            Arc::clone(&envelope),
            Arc::clone(&dependencies),
            None
        ));
        for _ in 0..2 {
            let ProcedureProbe::Resident(ProcedureArtifact::Prepared(hit)) =
                graph.probe(&key, &descriptor)
            else {
                panic!("unchanged descriptor and facts must reuse the prepared candidate");
            };
            assert!(Arc::ptr_eq(&hit, &envelope));
        }

        assert_eq!(
            graph.refresh_facts("positive-removed", |_, fact| resolve(false, false, fact)),
            1
        );
        assert!(matches!(
            graph.probe(&key, &descriptor),
            ProcedureProbe::Miss
        ));
        assert_eq!(
            graph.refresh_facts("positive-restored", |_, fact| resolve(true, false, fact)),
            1
        );
        assert!(matches!(
            graph.probe(&key, &descriptor),
            ProcedureProbe::Resident(_)
        ));
        assert_eq!(
            graph.refresh_facts("negative-became-present", |_, fact| resolve(
                true, true, fact
            )),
            1
        );
        assert!(matches!(
            graph.probe(&key, &descriptor),
            ProcedureProbe::Miss
        ));
        graph.refresh_facts("negative-restored", |_, fact| resolve(true, false, fact));

        let current = ProcDescriptor {
            body_digest: "body-b".into(),
            ..descriptor.clone()
        };
        assert!(matches!(graph.probe(&key, &current), ProcedureProbe::Miss));
        assert!(
            !graph.install_prepared(key.clone(), descriptor, envelope, dependencies, None),
            "the completed body-a job must not replace the current body-b input"
        );
        assert!(matches!(graph.probe(&key, &current), ProcedureProbe::Miss));
    }

    #[test]
    fn readded_procedure_can_populate_dormant_facts_but_cannot_overwrite_current_values() {
        let mut graph = ProjectProcedureGraph::default();
        let key = ProcKey {
            path: "/proc/readded".into(),
            occurrence: 0,
        };
        let descriptor = ProcDescriptor {
            body_digest: "old".into(),
            frame_digest: "frame".into(),
        };
        let envelope = Arc::new(
            PreparedProcedureEnvelope::prepare(&dm_codegen_byond::SimpleProc::default()).unwrap(),
        );
        let shared = BindingWitness {
            fact: BindingFact::SharedPresence,
            value: FactValue::Boolean(true),
        };
        let old_dependencies: Arc<[BindingWitness]> = vec![
            BindingWitness {
                fact: BindingFact::FieldType("dormant".into()),
                value: FactValue::Text("/old".into()),
            },
            shared.clone(),
        ]
        .into();
        assert!(graph.install_prepared(
            key.clone(),
            descriptor.clone(),
            Arc::clone(&envelope),
            Arc::clone(&old_dependencies),
            None
        ));
        let charged = graph.stats().metadata_bytes;
        graph.remove(&key);
        assert!(graph.stats().metadata_bytes < charged);
        assert_eq!(
            graph.stats().facts,
            2,
            "deleted input handles still count toward the bound"
        );
        assert_eq!(
            graph.refresh_facts("changed-while-deleted", |_, _| panic!(
                "inactive facts must not be replayed"
            )),
            0
        );

        let no_read = ProcDescriptor {
            body_digest: "without-dormant-read".into(),
            ..descriptor.clone()
        };
        assert!(matches!(graph.probe(&key, &no_read), ProcedureProbe::Miss));
        assert!(graph.install_prepared(
            key.clone(),
            no_read,
            Arc::clone(&envelope),
            vec![shared.clone()].into(),
            None
        ));

        let current = ProcDescriptor {
            body_digest: "reads-dormant-again".into(),
            ..descriptor
        };
        assert!(matches!(graph.probe(&key, &current), ProcedureProbe::Miss));
        let current_dependencies: Arc<[BindingWitness]> = vec![
            BindingWitness {
                fact: BindingFact::FieldType("dormant".into()),
                value: FactValue::Text("/new".into()),
            },
            shared,
        ]
        .into();
        assert!(graph.install_prepared(
            key.clone(),
            current.clone(),
            Arc::clone(&envelope),
            current_dependencies,
            None
        ));
        assert_eq!(
            graph.stats().facts,
            2,
            "re-addition must reuse the bounded fact handles"
        );
        assert!(matches!(
            graph.probe(&key, &current),
            ProcedureProbe::Resident(_)
        ));
        assert!(
            !graph.install_prepared(
                key.clone(),
                current.clone(),
                envelope,
                old_dependencies,
                None
            ),
            "a fresh install cannot overwrite a conflicting available fact"
        );
        assert!(matches!(
            graph.probe(&key, &current),
            ProcedureProbe::Resident(_)
        ));
    }
}
