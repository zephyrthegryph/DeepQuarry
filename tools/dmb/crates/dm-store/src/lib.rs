//! Transactional metadata and immutable blobs shared by independent compiler processes.
//! Bounded reusable ownership windows share redb connections between batches.
//! An idle/age reaper releases OS locks for independent compiler processes.
use fs2::FileExt;
mod shared_artifacts;
pub mod source_error;
mod digest;
mod query_results;
mod bounded_text_list;
pub use bounded_text_list::BoundedTextListSeed;
mod bounded_bytes;
pub use bounded_bytes::BoundedBytes;
mod addressed_map;
pub use addressed_map::{AddressedMap,AddressedValue};
mod partitioned_string_map;
pub use partitioned_string_map::PartitionedStringMap;
pub use query_results::{QueryResults,QueryResultRecord,QueryResultDescriptor};
pub use digest::Digest256;
mod packed_records;
mod immutable_records;
mod payload_gc;
mod dependency_gc;
mod root_ownership;
pub use root_ownership::{RootPin,RootRetirementStats};
mod producer_attachment;
pub use producer_attachment::ProducerAttachment;
mod protection_registry;
pub use protection_registry::ProtectionReclamationStats;
mod producer_stage;
pub use producer_stage::ProducerStage;
mod scoped_roots;
pub use scoped_roots::ScopedRootPublisher;
mod object_records;
mod prepared_payload;
use prepared_payload::{AuthenticatedPayload,PreparedChange,PublicationChange,EncodedPayload};
pub use dependency_gc::DependencyGcStats;
pub use payload_gc::PayloadGcStats;
pub use immutable_records::{VerifiedRecord,SharedReadBatch};
pub use packed_records::{OwnedChildClosure,OwnedPackedReceipt, PackedReceiptIdentity,PackedRecords,PackedReadStats,packed_page_resident_bytes,clear_packed_pages};
mod sessions;
mod automatic_maintenance;
mod store_trace;
use redb::{Database, ReadableTable, TableDefinition};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
pub use shared_artifacts::SharedArtifacts;
use std::{
    collections::BTreeMap,
    fs::{self, File, OpenOptions},
    io,
    path::{Path, PathBuf},
    sync::atomic::{AtomicBool, Ordering},
    time::{Duration, Instant},
};

const METADATA: TableDefinition<&str, &[u8]> = TableDefinition::new("schema_v8");
const SCHEMA_KEY: &str = "@schema";
const SCHEMA: &[u8] = b"dm-store-v8-current-heads";
const HEADS: TableDefinition<&str, &[u8]> = TableDefinition::new("named_heads_v3");
const PAYLOADS: TableDefinition<&str, &[u8]> = TableDefinition::new("immutable_payloads_v3");
const MAX_RECORD: usize = 256 * 1024 * 1024;

fn error(e: impl std::fmt::Display) -> io::Error {
    io::Error::other(e.to_string())
}
fn invalid_data(e: impl std::fmt::Display) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, e.to_string())
}
fn digest(bytes: &[u8]) -> String {
    format!("{:x}", Sha256::digest(bytes))
}

fn encode_record(bytes: &[u8]) -> Vec<u8> {
    let mut encoded = Vec::with_capacity(32 + bytes.len());
    encoded.extend_from_slice(&Sha256::digest(bytes));
    encoded.extend_from_slice(bytes);
    encoded
}
fn decode_record(bytes: &[u8]) -> io::Result<Vec<u8>> {
    if bytes.len() < 32 || Sha256::digest(&bytes[32..]).as_slice() != &bytes[..32] {
        return Err(invalid_data("store record checksum mismatch"));
    }
    Ok(bytes[32..].to_vec())
}

#[derive(Clone, Debug, Serialize, Deserialize, Eq, PartialEq, Ord, PartialOrd)]
pub struct Key {
    pub namespace: String,
    pub name: String,
}
impl Key {
    pub fn new(namespace: impl Into<String>, name: impl Into<String>) -> Self {
        Self {
            namespace: namespace.into(),
            name: name.into(),
        }
    }
    fn encode(&self) -> io::Result<String> {
        if self.namespace.is_empty() || self.namespace.starts_with('@') {
            return Err(error("invalid store namespace"));
        }
        serde_json::to_string(self).map_err(error)
    }
}
#[derive(Clone, Debug, Serialize, Deserialize, Eq, PartialEq)]
pub struct ReadWitness {
    pub key: Key,
    pub value_digest: Option<String>,
}
#[derive(Clone, Debug)]
pub struct ReadBatch {
    pub values: Vec<Option<Vec<u8>>>,
    pub witnesses: Vec<ReadWitness>,
}
#[derive(Clone, Debug)]
pub struct NamespaceSnapshot {
    pub records: Vec<(Key, Vec<u8>)>,
    pub complete: bool,
}
#[derive(Clone, Debug)]
pub enum Change {
    Put(Key, Vec<u8>),
    Delete(Key),
}
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Commit {
    Applied,
    Conflict,
}
#[derive(Clone, Debug)]
pub struct Store {
    path: PathBuf,
    timeout: Duration,
    cache_bytes: usize,
    session: std::sync::Arc<sessions::Session>,
    policy: std::sync::Arc<sessions::PolicyRegistration>,
}
/// Factory for caches whose clients all implement the Store request-lock protocol.
/// Generic Store::open remains compatible with older/direct-redb clients.
#[derive(Clone,Copy,Debug,Default)]
pub struct CacheStoreFactory { managed:bool }
impl CacheStoreFactory {
    pub const fn compatible()->Self{Self{managed:false}}
    /// All cooperating peers must use Store acquisition, including transport
    /// reopens. Older direct-redb clients may wait for idle/pressure release.
    pub const fn request_managed()->Self{Self{managed:true}}
    pub fn open(&self,path:impl AsRef<Path>)->io::Result<Store>{Store::open_with_factory(path,*self)}
}
struct Lock(File);
impl Drop for Lock {
    fn drop(&mut self) {
        let _ = FileExt::unlock(&self.0);
    }
}

impl Store {
    /// Runtime authority identity for transferring already-owned immutable
    /// references. This never enters a semantic result or persisted key.
    /// Canonical database location for authenticated backing transport, not semantic identity.
    pub fn database_path(&self)->&Path {&self.path}
    /// Preserve this handle's policy when opening related transport databases.
    pub fn cache_factory(&self)->CacheStoreFactory{CacheStoreFactory{managed:self.policy.managed()}}
    pub fn same_store(&self,other:&Self)->bool {
        self.path==other.path&&std::sync::Arc::ptr_eq(&self.session,&other.session)
    }
    /// Resolve the physical database path without opening or creating it.
    pub fn resolved_database_path(path: impl AsRef<Path>) -> io::Result<PathBuf> {
        let requested=path.as_ref();
        let path=if requested.file_name().is_some_and(|name|name.to_string_lossy().ends_with(".v8.redb")){requested.to_path_buf()}else{requested.with_extension("v8.redb")};
        sessions::canonical_path(&path)
    }
    /// `path` names the database, not a directory. The default eight MiB cache
    /// permits eight active databases within the unchanged shared64MiB pool,
    /// avoiding eviction solely from the ordinary multi-database working set.
    /// DM_STORE_CACHE_MIB optionally selects1..16MiB, once per process; explicit
    /// with_limits callers keep their existing independent configuration.
    pub fn open(path: impl AsRef<Path>) -> io::Result<Self> {CacheStoreFactory::compatible().open(path)}
    fn open_with_factory(path:impl AsRef<Path>,factory:CacheStoreFactory)->io::Result<Self>{
        static DEFAULT_CACHE:std::sync::OnceLock<Result<usize,String>>=std::sync::OnceLock::new();
        let cache_bytes=*DEFAULT_CACHE.get_or_init(||{
            match std::env::var("DM_STORE_CACHE_MIB"){
                Err(std::env::VarError::NotPresent)=>Ok(8*1024*1024),
                Ok(value)=>value.parse::<usize>().ok().filter(|mib|(1..=16).contains(mib)).map(|mib|mib*1024*1024).ok_or_else(||"DM_STORE_CACHE_MIB must be an integer from1 through16".to_owned()),
                Err(std::env::VarError::NotUnicode(_))=>Err("DM_STORE_CACHE_MIB must be an integer from1 through16".to_owned()),
            }
        }).as_ref().map_err(|message|io::Error::new(io::ErrorKind::InvalidInput,message.clone()))?;
        let path = Self::resolved_database_path(path)?;
        let session=sessions::session(&path);
        let policy=session.register_policy(factory.managed)?;
        let store = Self {
            session,policy,
            path,
            timeout: Duration::from_secs(30),
            cache_bytes,
        };
        store.access(None, |_| Ok(()))?;
        Ok(store)
    }
    pub fn with_limits(mut self, timeout: Duration, cache_bytes: usize) -> Self {
        self.timeout = timeout;
        self.cache_bytes = cache_bytes.clamp(1024 * 1024, 64 * 1024 * 1024);
        self
    }
    fn request_gate(&self)->io::Result<File>{OpenOptions::new().create(true).truncate(false).read(true).write(true).open(self.path.with_extension("request-lock"))}
    fn lock(&self, cancel: Option<&AtomicBool>) -> io::Result<Lock> {
        if let Some(parent) = self
            .path
            .parent()
            .filter(|path| !path.as_os_str().is_empty())
        {
            fs::create_dir_all(parent)?;
        }
        // A waiting process holds this separate advisory gate until the real
        // database lock is acquired. Live holders can observe contention without
        // timestamps or stale process markers; OS locks clear on process death.
        let request=self.request_gate()?;let requested_at=Instant::now();
        loop{
            if cancel.is_some_and(|flag|flag.load(Ordering::Relaxed)){return Err(io::Error::new(io::ErrorKind::Interrupted,"store request cancelled"));}
            match request.try_lock_exclusive(){Ok(())=>break,Err(error)if error.kind()==io::ErrorKind::WouldBlock||error.raw_os_error()==Some(33)=>{},Err(error)=>return Err(error)}
            if requested_at.elapsed()>=self.timeout{return Err(io::Error::new(io::ErrorKind::TimedOut,"store request timed out"));}
            std::thread::sleep(Duration::from_millis(5));
        }
        let _request=Lock(request);
        let lock = OpenOptions::new()
            .create(true)
            .truncate(false)
            .read(true)
            .write(true)
            .open(self.path.with_extension("lock"))?;
        let start = requested_at;
        loop {
            if cancel.is_some_and(|flag| flag.load(Ordering::Relaxed)) {
                return Err(io::Error::new(
                    io::ErrorKind::Interrupted,
                    "store acquisition cancelled",
                ));
            }
            match lock.try_lock_exclusive() {
                Ok(()) => return Ok(Lock(lock)),
                Err(e) if e.kind() == io::ErrorKind::WouldBlock || e.raw_os_error() == Some(33) => {
                }
                Err(e) => return Err(e),
            }
            if start.elapsed() >= self.timeout {
                return Err(io::Error::new(
                    io::ErrorKind::TimedOut,
                    "store acquisition timed out",
                ));
            }
            std::thread::sleep(Duration::from_millis(5));
        }
    }
    fn access<T>(
        &self,
        cancel: Option<&AtomicBool>,
        f: impl FnOnce(&Database) -> io::Result<T>,
    ) -> io::Result<T> {
        self.session.access(self, cancel, f)
    }
    fn open_database(&self) -> io::Result<Database> {
        let started=Instant::now();
        let mut builder = Database::builder();
        builder.set_cache_size(self.cache_bytes);
        let path=self.path.clone();
        let repair_timeout=self.timeout;
        builder.set_repair_callback(move |repair| {
            if std::env::var_os("DM_BUILD_TRACE").is_some() {
                eprintln!("DM_BUILD_TRACE store recovery: {} progress={:.3} elapsed={:.3}s",path.display(),repair.progress(),started.elapsed().as_secs_f64());
            }
            if started.elapsed()>=repair_timeout {repair.abort();}
        });
        let db = builder.create(&self.path).map_err(|failure| {
            if std::env::var_os("DM_BUILD_TRACE").is_some() {
                eprintln!("DM_BUILD_TRACE store connection open failed: {} {:.3}s: {failure}",self.path.display(),started.elapsed().as_secs_f64());
            }
            error(failure)
        })?;
        let schema = {
            let tx = db.begin_read().map_err(error)?;
            let schema=match tx.open_table(METADATA) {
                Ok(table) => table.get(SCHEMA_KEY).map_err(error)?.map(|v| v.value().to_vec()),
                Err(redb::TableError::TableDoesNotExist(_)) => None,
                Err(e) => return Err(error(e)),
            };
            if schema.is_none(){
                // Immediate implicit accounting is licensed only by an empty
                // database, never by a missing tag on pre-existing cache data.
                for definition in [METADATA,HEADS,PAYLOADS]{
                    let table=match tx.open_table(definition){
                        Ok(table)=>table,
                        Err(redb::TableError::TableDoesNotExist(_))=>continue,
                        Err(failure)=>return Err(error(failure)),
                    };
                    let mut rows=table.iter().map_err(error)?;
                    if rows.next().transpose().map_err(error)?.is_some(){return Err(invalid_data("nonempty dm-store lacks a schema tag"));}
                }
            }
            schema
        };
        match schema {
            Some(value) if value != SCHEMA => return Err(invalid_data("unsupported dm-store schema")),
            Some(_) => {},
            None => {
                let mut tx=db.begin_write().map_err(error)?;tx.set_quick_repair(true);
                {let mut table=tx.open_table(METADATA).map_err(error)?;table.insert(SCHEMA_KEY,SCHEMA).map_err(error)?;}
                tx.open_table(HEADS).map_err(error)?;tx.open_table(PAYLOADS).map_err(error)?;
                payload_gc::initialize(&tx)?;
                dependency_gc::initialize(&tx)?;
                object_records::initialize(&tx)?;
                tx.commit().map_err(error)?;
            }
        }
        store_trace::opened();
        if store_trace::detailed() {
            eprintln!("DM_BUILD_TRACE store connection open: {} {:.3}s",self.path.display(),started.elapsed().as_secs_f64());
        }
        Ok(db)
    }
    /// One database open/read transaction for all requested keys, including misses.
    pub fn read_many(&self, keys: &[Key], cancel: Option<&AtomicBool>) -> io::Result<ReadBatch> {
        self.read_many_bounded(keys, MAX_RECORD, 128 * 1024 * 1024, cancel)
    }

    /// Check stored lengths before copying payloads. Stages with small records
    /// can enforce their own allocation budget even if a cache row is oversized.
    /// Exceeding either bound fails the batch; omitted data never proves absence.
    pub fn read_many_bounded(
        &self,
        keys: &[Key],
        max_record_bytes: usize,
        max_batch_bytes: usize,
        cancel: Option<&AtomicBool>,
    ) -> io::Result<ReadBatch> {
        self.read_grouped_bounded(keys, keys.len().max(1), max_record_bytes,
            max_batch_bytes, max_batch_bytes, cancel)
    }

    /// Hydrate several allocation groups under one short database ownership
    /// window. All bytes are copied before releasing the lock; decoding and
    /// compiler work happen after this returns. Never holds a database between
    /// stages or across independent compiler processes.
    pub fn read_grouped_bounded(
        &self, keys: &[Key], group_records: usize, max_record_bytes: usize,
        max_group_bytes: usize, max_session_bytes: usize,
        cancel: Option<&AtomicBool>,
    ) -> io::Result<ReadBatch> {
        self.read_grouped_bounded_mode(keys,group_records,max_record_bytes,max_group_bytes,max_session_bytes,cancel,false)
    }

    /// Return only the leading requested keys that fit a bounded hydration
    /// window. Unreturned keys have no witness and must never count as misses.
    /// This permits nearby-key prefetch under one database ownership window.
    pub fn read_prefix_bounded(
        &self, keys: &[Key], max_record_bytes: usize, max_batch_bytes: usize,
        cancel: Option<&AtomicBool>,
    ) -> io::Result<ReadBatch> {
        self.read_grouped_bounded_mode(keys,keys.len().max(1),max_record_bytes,max_batch_bytes,max_batch_bytes,cancel,true)
    }

    fn read_grouped_bounded_mode(
        &self, keys: &[Key], group_records: usize, max_record_bytes: usize,
        max_group_bytes: usize, max_session_bytes: usize,
        cancel: Option<&AtomicBool>, prefix: bool,
    ) -> io::Result<ReadBatch> {
        let shared=self.read_shared_grouped(keys,&BTreeMap::new(),group_records,max_record_bytes,max_group_bytes,max_session_bytes,cancel,prefix)?;
        Ok(ReadBatch {values:shared.values.into_iter().map(|value|value.map(|value|value.bytes().to_vec())).collect(),witnesses:shared.witnesses})
    }

    /// All witness comparisons and writes occur in one transaction. A conflict writes nothing.
    /// Durably checkpoint all prior derived-cache writes before an explicit handoff.
    pub fn flush_durable(&self)->io::Result<()> {self.session.flush(self)}

    pub fn commit(
        &self,
        witnesses: &[ReadWitness],
        changes: &[Change],
        cancel: Option<&AtomicBool>,
    ) -> io::Result<Commit> {
        self.commit_bounded(witnesses,changes,cancel,64_000,None,None)
    }
    /// One consistent transactional snapshot for staged named-page admission.
    fn with_read_snapshot<T>(&self,cancel:Option<&AtomicBool>,f:impl FnOnce(&redb::ReadTransaction)->io::Result<T>)->io::Result<T>{
        self.access(cancel,|db|{let tx=db.begin_read().map_err(error)?;f(&tx)})
    }
    // PackedRecords adds at most1024 immutable pages to its public64000 rows.
    // This private allowance keeps the general Store API's64000 change limit.
    fn commit_packed(&self,changes:&[PreparedChange],locator_namespace:&str,dependencies:Option<&BTreeMap<Key,Vec<Key>>>,admissions:&[dependency_gc::PackedAdmission],cancel:Option<&AtomicBool>)->io::Result<Commit> {
        let changes=changes.iter().map(|change|PublicationChange::Prepared(&change.key,&change.payload)).collect::<Vec<_>>();
        self.commit_admitted_publication(&[],&changes,cancel,65_024,Some(locator_namespace),dependencies,None,admissions)
    }
    /// Atomically publish exact named-record dependencies with changes. Named
    /// sources remain roots until explicitly deleted; opaque payloads are never
    /// inspected for references. Targets must exist in this or an earlier commit.
    pub fn commit_with_dependencies(&self,witnesses:&[ReadWitness],changes:&[Change],dependencies:&BTreeMap<Key,Vec<Key>>,cancel:Option<&AtomicBool>)->io::Result<Commit>{
        self.commit_bounded(witnesses,changes,cancel,64_000,None,Some(dependencies))
    }
    /// Retire one exact observed named root. A concurrent replacement returns
    /// Conflict without removing its dependencies. No descendant is collected
    /// here; callers must own producer edges and live-reader protection.
    pub fn retire_named_root(&self,witness:&ReadWitness,cancel:Option<&AtomicBool>)->io::Result<Commit>{
        let Some(digest)=witness.value_digest.as_ref() else{return Err(io::Error::new(io::ErrorKind::InvalidInput,"retirement requires a present named-root witness"));};
        if digest.len()!=64||!digest.bytes().all(|byte|byte.is_ascii_hexdigit()) {return Err(io::Error::new(io::ErrorKind::InvalidInput,"invalid named-root witness digest"));}
        self.commit(std::slice::from_ref(witness),&[Change::Delete(witness.key.clone())],cancel)
    }
    fn commit_bounded(&self,witnesses:&[ReadWitness],changes:&[Change],cancel:Option<&AtomicBool>,max_changes:usize,locator_namespace:Option<&str>,dependencies:Option<&BTreeMap<Key,Vec<Key>>>)->io::Result<Commit> {
        self.commit_content(witnesses,changes,cancel,max_changes,locator_namespace,dependencies,None)
    }
    fn commit_content(&self,witnesses:&[ReadWitness],changes:&[Change],cancel:Option<&AtomicBool>,max_changes:usize,locator_namespace:Option<&str>,dependencies:Option<&BTreeMap<Key,Vec<Key>>>,objects:Option<&object_records::Prepared>)->io::Result<Commit>{
        if changes.len()>max_changes||witnesses.len()>64_000{return Err(error("batch exceeds record limit"));}
        let changes=changes.iter().map(PublicationChange::Raw).collect::<Vec<_>>();
        self.commit_publication(witnesses,&changes,cancel,max_changes,locator_namespace,dependencies,objects)
    }
    fn commit_publication(&self,witnesses:&[ReadWitness],changes:&[PublicationChange<'_>],cancel:Option<&AtomicBool>,max_changes:usize,locator_namespace:Option<&str>,dependencies:Option<&BTreeMap<Key,Vec<Key>>>,objects:Option<&object_records::Prepared>)->io::Result<Commit>{
        self.commit_admitted_publication(witnesses,changes,cancel,max_changes,locator_namespace,dependencies,objects,&[])
    }
    fn commit_admitted_publication(&self,witnesses:&[ReadWitness],changes:&[PublicationChange<'_>],cancel:Option<&AtomicBool>,max_changes:usize,locator_namespace:Option<&str>,dependencies:Option<&BTreeMap<Key,Vec<Key>>>,objects:Option<&object_records::Prepared>,admissions:&[dependency_gc::PackedAdmission])->io::Result<Commit>{
        self.commit_admitted_publication_transaction(witnesses,changes,cancel,max_changes,locator_namespace,dependencies,objects,admissions,None)
    }
    // A supplied transaction belongs to this Store. Its caller commits before
    // accepting any ownership state delta; this executor never commits it.
    fn commit_admitted_publication_transaction(&self,witnesses:&[ReadWitness],changes:&[PublicationChange<'_>],cancel:Option<&AtomicBool>,max_changes:usize,locator_namespace:Option<&str>,dependencies:Option<&BTreeMap<Key,Vec<Key>>>,objects:Option<&object_records::Prepared>,admissions:&[dependency_gc::PackedAdmission],transaction:Option<&redb::WriteTransaction>)->io::Result<Commit>{
        object_records::validate_changes(witnesses,changes,objects)?;
        if changes.len() > max_changes || witnesses.len() > 64_000 || admissions.len()>64_000 {
            return Err(error("batch exceeds record limit"));
        }
        let bytes = changes.iter().try_fold(0usize, |total, change| {
            let key=change.key();let payload=change.payload().map_or(0,<[u8]>::len);
            total
                .checked_add(key.namespace.len())
                .and_then(|n| n.checked_add(key.name.len()))
                .and_then(|n| n.checked_add(payload))
                .ok_or_else(|| error("batch size overflow"))
        })?;
        if bytes > 128 * 1024 * 1024 {
            return Err(error("batch exceeds 128 MiB"));
        }
        // Key encoding and content hashing happen before acquiring the DB lock.
        let mut encoded = BTreeMap::new();
        for change in changes {
            let key=change.key();
            let value=if let Some(bytes)=change.payload(){
                if bytes.len()>MAX_RECORD{return Err(error("record exceeds 256 MiB limit"));}
                let value=if let Some(prepared)=change.prepared(){EncodedPayload::Prepared(prepared)}else{EncodedPayload::Owned(AuthenticatedPayload::borrowed(bytes))};
                if key.namespace=="blob-v1"&&immutable_records::hex(value.token().identity().as_bytes())!=key.name{return Err(error("blob key does not match content"));}
                Some(value)
            }else{None};
            encoded.insert(key.encode()?,value);
        }
        let dependency_updates=dependency_gc::prepare(changes,locator_namespace,dependencies,admissions)?;
        let trace = store_trace::enabled();
        let (object_leaves,object_bytes)=objects.map_or((0,0),object_records::Prepared::publication_stats);
        let encoded_bytes = {encoded.iter().map(|(key,value)|key.len()+value.as_ref().map_or(0,|value|value.token().envelope().len())).sum::<usize>().saturating_add(object_bytes)};
        let transaction_started = Instant::now();
        // Optional transaction-local acceleration for exact witnessed deletes.
        // JSON key escaping is at most six bytes per input byte. Preadmit the
        // key/digest/tree storage; larger windows or pressure use ordinary probes.
        let head_cache_bound=if witnesses.len()<=1024&&encoded.values().any(Option::is_none){
            witnesses.iter().try_fold(0usize,|sum,row|row.key.namespace.len().checked_add(row.key.name.len()).and_then(|n|n.checked_mul(6)).and_then(|n|n.checked_add(512)).and_then(|n|sum.checked_add(n))).filter(|&bytes|bytes<=2*1024*1024)
        }else{None};
        let head_cache_lease=head_cache_bound.and_then(|bytes|std::sync::Arc::new(dm_work::retained_memory::AllocationAccount::default()).try_reserve(bytes,2*1024*1024));
        let publish = |tx:&redb::WriteTransaction| {
            let mut witnessed_delete_heads=BTreeMap::new();
            {
                                let mut heads=tx.open_table(HEADS).map_err(error)?;
                let mut payloads=tx.open_table(PAYLOADS).map_err(error)?;
                let mut gc_counts=tx.open_table(payload_gc::COUNTS).map_err(error)?;
                for witness in witnesses {
                    let name=witness.key.encode()?;
                    let actual=if let Some(head)=heads.get(name.as_str()).map_err(error)? {
                        Some(immutable_records::decode_head(head.value())?.0)
                    } else {None};
                    if actual != witness.value_digest {
                        return Ok(Commit::Conflict);
                    }
                    if head_cache_lease.is_some()&&encoded.get(&name).is_some_and(Option::is_none){
                        witnessed_delete_heads.insert(name,actual);
                    }
                }
                if !dependency_gc::validate_packed_admissions(&tx,admissions,&heads,&payloads)?{return Ok(Commit::Conflict);}
                if let Some(objects)=objects{
                    if !object_records::immutable_root_matches(objects,&heads,&payloads)?{return Ok(Commit::Conflict);}
                    object_records::publish_payloads(objects,&mut payloads,cancel)?;
                }
                dependency_gc::publish(&tx,&dependency_updates,&heads,&payloads)?;
                for (key, value) in encoded {
                    if cancel.is_some_and(|flag|flag.load(Ordering::Relaxed)) {
                        return Err(io::Error::new(io::ErrorKind::Interrupted,"store publication cancelled"));
                    }
                    object_records::replace_owner(&tx,&mut gc_counts,&key,objects)?;
                    // Dependency/object publication does not mutate HEADS. Each
                    // encoded key is unique, and consuming the cached observation
                    // before its actual mutation prevents stale reuse.
                    let old_identity=match witnessed_delete_heads.remove(&key){Some(identity)=>identity,None=>heads.get(key.as_str()).map_err(error)?.map(|head|immutable_records::decode_head(head.value()).map(|identity|identity.0)).transpose()?};
                    let new_identity=value.as_ref().map(|value|immutable_records::hex(value.token().identity().as_bytes()));
                    payload_gc::replace(&mut gc_counts,&key,old_identity.as_deref(),new_identity.as_deref())?;
                    match value {
                        Some(value) => {
                            let value=value.token().envelope();
                            let name=immutable_records::hex(&value[..32]);
                            let already=payloads.get(name.as_str()).map_err(error)?.is_some_and(|old|old.value()==value);
                            if !already {payloads.insert(name.as_str(),value).map_err(error)?;}
                            let head=immutable_records::encode_head(&value[..32],value.len()-32);
                            let same_head=heads.get(key.as_str()).map_err(error)?.is_some_and(|old|old.value()==head.as_slice());
                            if !same_head {heads.insert(key.as_str(),head.as_slice()).map_err(error)?;}
                        }
                        None => {
                            heads.remove(key.as_str()).map_err(error)?;
                        }
                    }
                }
            }
            Ok(Commit::Applied)
        };
        let result=match transaction{Some(tx)=>publish(tx),None=>self.session.commit(self,cancel,encoded_bytes,publish)};
        store_trace::transaction(changes.len(),witnesses.len(),encoded_bytes,transaction_started.elapsed(),&result);
        if trace&&(store_trace::detailed()||!matches!(result,Ok(Commit::Applied))) {
            eprintln!("DM_BUILD_TRACE store transaction: {} changes={} witnesses={} encoded_bytes={} elapsed={:.3}s outcome={:?} object_leaves={} object_bytes={} committed_here={}",
                self.path.display(),changes.len(),witnesses.len(),encoded_bytes,transaction_started.elapsed().as_secs_f64(),result.as_ref().map_err(|failure|failure.kind()),object_leaves,object_bytes,transaction.is_none());
        }
        result
    }
    /// Bounded stage snapshot. Omitted entries never prove semantic absence;
    /// callers can recompute or use read_many when `complete=false`.
    pub fn snapshot_namespace(
        &self,
        namespace: &str,
        max_records: usize,
        max_bytes: usize,
        cancel: Option<&AtomicBool>,
    ) -> io::Result<NamespaceSnapshot> {
        Key::new(namespace, "").encode()?;
        // Read snapshots need to cover projects larger than one write batch.
        // The byte budget is unchanged, and transactions still cap writes at 64k.
        let max_records = max_records.min(128_000);
        let max_bytes = max_bytes.min(128 * 1024 * 1024);
        let prefix = format!(
            "{{\"namespace\":{},\"name\":",
            serde_json::to_string(namespace).map_err(error)?
        );
        let upper = format!("{prefix}~");
        self.access(cancel, |db| {
            let tx=db.begin_read().map_err(error)?;
            let heads=tx.open_table(HEADS).map_err(error)?;
            let payloads=tx.open_table(PAYLOADS).map_err(error)?;
            let mut records=BTreeMap::new();let mut bytes=0usize;let mut complete=true;
            {
                let table=&heads;
                for row in table.range(prefix.as_str()..upper.as_str()).map_err(error)? {
                    if cancel.is_some_and(|flag|flag.load(Ordering::Relaxed)){return Err(io::Error::new(io::ErrorKind::Interrupted,"store snapshot cancelled"));}
                    let (name,raw)=row.map_err(error)?;
                    let key:Key=serde_json::from_str(name.value()).map_err(error)?;
                    if key.namespace!=namespace{return Err(invalid_data("namespace index mismatch"));}
                    let size=immutable_records::decode_head(raw.value())?.1;
                    let cost=size.saturating_add(32).saturating_add(key.namespace.len()).saturating_add(key.name.len());
                    if records.len()==max_records||cost>max_bytes.saturating_sub(bytes){complete=false;break;}
                    let value={
                        let (identity,len)=immutable_records::decode_head(raw.value())?;
                        let payload=payloads.get(identity.as_str()).map_err(error)?.ok_or_else(||invalid_data("snapshot immutable payload missing"))?;
                        if payload.value().len()!=len.saturating_add(32){return Err(invalid_data("snapshot immutable payload wire length mismatch"));}
                        let value=decode_record(payload.value())?;
                        if value.len()!=len||immutable_records::hex(&payload.value()[..32])!=identity{return Err(invalid_data("snapshot payload/head mismatch"));}value
                    };
                    bytes+=cost;records.insert(key,value);
                }
            }
            Ok(NamespaceSnapshot {records:records.into_iter().collect(),complete})
        })
    }
    pub fn put_many(
        &self,
        records: Vec<(Key, Vec<u8>)>,
        cancel: Option<&AtomicBool>,
    ) -> io::Result<Commit> {
        let changes = records
            .into_iter()
            .map(|(key, value)| Change::Put(key, value))
            .collect::<Vec<_>>();
        self.commit(&[], &changes, cancel)
    }
    pub fn blob_key(bytes: &[u8]) -> Key {
        Key::new("blob-v1", digest(bytes))
    }
    pub fn read_blobs(&self, keys: &[Key], cancel: Option<&AtomicBool>) -> io::Result<ReadBatch> {
        let batch = self.read_many(keys, cancel)?;
        for (key, value) in keys.iter().zip(&batch.values) {
            if key.namespace != "blob-v1"
                || value
                    .as_ref()
                    .is_some_and(|value| digest(value) != key.name)
            {
                return Err(error("invalid content-addressed blob"));
            }
        }
        Ok(batch)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stage_read_budgets_reject_oversize_without_inventing_absence() {
        let path = temporary();
        let store = Store::open(&path).unwrap();
        let keys = [Key::new("stage", "first"), Key::new("stage", "second")];
        store
            .put_many(
                keys.iter().map(|key| (key.clone(), vec![7; 64])).collect(),
                None,
            )
            .unwrap();
        let expected = store.read_many(&keys, None).unwrap();
        let bounded = store.read_many_bounded(&keys, 64, 192, None).unwrap();
        assert_eq!(bounded.values, expected.values);
        assert_eq!(bounded.witnesses, expected.witnesses);
        assert_eq!(
            store.read_many_bounded(&keys, 63, 192, None).unwrap_err().kind(),
            io::ErrorKind::InvalidInput,
        );
        assert_eq!(
            store.read_many_bounded(&keys, 64, 191, None).unwrap_err().kind(),
            io::ErrorKind::InvalidInput,
        );
        let missing = store
            .read_many_bounded(&[Key::new("stage", "missing")], 1, 1, None)
            .unwrap();
        assert_eq!(missing.values, vec![None]);
        assert_eq!(missing.witnesses[0].value_digest, None);
        drop(store);
        fs::remove_dir_all(path.parent().unwrap()).unwrap();
    }
    fn temporary() -> PathBuf {
        std::env::temp_dir()
            .join(format!(
                "dm-store-{}-{}",
                std::process::id(),
                std::time::SystemTime::now()
                    .duration_since(std::time::UNIX_EPOCH)
                    .unwrap()
                    .as_nanos()
            ))
            .join("store.v8.redb")
    }
    #[test]
    fn witnesses_detect_update_delete_and_new_negative_dependency_atomically() {
        let path = temporary();
        let store = Store::open(&path).unwrap();
        let a = Key::new("facts", "a");
        let b = Key::new("facts", "b");
        let baseline = store.read_many(&[a.clone(), b.clone()], None).unwrap();
        store
            .commit(&[], &[Change::Put(a.clone(), b"new".to_vec())], None)
            .unwrap();
        assert_eq!(
            store
                .commit(
                    &baseline.witnesses,
                    &[Change::Put(b.clone(), b"wrong".to_vec())],
                    None
                )
                .unwrap(),
            Commit::Conflict
        );
        assert!(store.read_many(&[b.clone()], None).unwrap().values[0].is_none());
        let fresh = store.read_many(&[a.clone(), b.clone()], None).unwrap();
        assert_eq!(
            store
                .commit(
                    &fresh.witnesses,
                    &[
                        Change::Delete(a.clone()),
                        Change::Put(b.clone(), b"ok".to_vec())
                    ],
                    None
                )
                .unwrap(),
            Commit::Applied
        );
        let reopened = Store::open(&path).unwrap();
        assert_eq!(
            reopened.read_many(&[a, b], None).unwrap().values,
            vec![None, Some(b"ok".to_vec())]
        );
        fs::remove_dir_all(path.parent().unwrap()).unwrap();
    }
    #[test]
    fn cancelled_and_timed_out_acquisition_do_not_modify_database() {
        let path = temporary();
        let store = Store::open(&path)
            .unwrap()
            .with_limits(Duration::from_millis(10), 1024 * 1024);
        let cancelled = AtomicBool::new(true);
        assert_eq!(
            store.read_many(&[], Some(&cancelled)).unwrap_err().kind(),
            io::ErrorKind::Interrupted
        );
        let lock = store.lock(None).unwrap();
        assert_eq!(
            store.read_many(&[], None).unwrap_err().kind(),
            io::ErrorKind::TimedOut
        );
        drop(lock);
        fs::remove_dir_all(path.parent().unwrap()).unwrap();
    }
    #[test]
    fn schema_and_blob_identity_reject_incompatible_persistence() {
        let path = temporary();
        let store = Store::open(&path).unwrap();
        let blob = Store::blob_key(b"content");
        assert!(store
            .commit(&[], &[Change::Put(blob.clone(), b"wrong".to_vec())], None)
            .is_err());
        store
            .commit(&[], &[Change::Put(blob.clone(), b"content".to_vec())], None)
            .unwrap();
        assert_eq!(
            store.read_blobs(&[blob], None).unwrap().values[0].as_deref(),
            Some(b"content".as_slice())
        );
        {
            let _lock = store.lock(None).unwrap();
            let db = Database::create(&path).unwrap();
            let tx = db.begin_write().unwrap();
            {
                let mut table = tx.open_table(METADATA).unwrap();
                table
                    .insert(SCHEMA_KEY, b"future-schema".as_slice())
                    .unwrap();
            }
            tx.commit().unwrap();
        }
        assert!(Store::open(&path).is_err());
        fs::remove_dir_all(path.parent().unwrap()).unwrap();
    }

    #[test]
    fn stage_snapshot_spans_multiple_write_batches_within_byte_budget() {
        let path = temporary();
        let store = Store::open(&path).unwrap();
        for range in [0..32_001, 32_001..64_001] {
            store
                .put_many(
                    range
                        .map(|i| (Key::new("procedures", format!("{i:05}")), vec![7]))
                        .collect(),
                    None,
                )
                .unwrap();
        }
        let snapshot = store
            .snapshot_namespace("procedures", 128_000, 8 * 1024 * 1024, None)
            .unwrap();
        assert!(snapshot.complete);
        assert_eq!(snapshot.records.len(), 64_001);
        let bounded = store
            .snapshot_namespace("procedures", 128_000, 1024, None)
            .unwrap();
        assert!(!bounded.complete);
        assert!(bounded.records.len() < snapshot.records.len());
        fs::remove_dir_all(path.parent().unwrap()).unwrap();
    }

    #[test]
    fn namespace_snapshot_bounds_and_checksum_validation() {
        let path = temporary();
        let store = Store::open(&path).unwrap();
        let a = Key::new("lowering", "a");
        let b = Key::new("lowering", "b");
        store
            .put_many(
                vec![
                    (a.clone(), b"first".to_vec()),
                    (b.clone(), b"second".to_vec()),
                    (Key::new("other", "x"), b"other".to_vec()),
                ],
                None,
            )
            .unwrap();
        let full = store
            .snapshot_namespace("lowering", 64, 1024, None)
            .unwrap();
        assert!(full.complete);
        assert_eq!(full.records.len(), 2);
        let capped = store.snapshot_namespace("lowering", 1, 1024, None).unwrap();
        assert!(!capped.complete);
        assert_eq!(capped.records.len(), 1);
        assert!(
            !store
                .snapshot_namespace("lowering", 64, 1, None)
                .unwrap()
                .complete
        );
        assert!(
            store
                .snapshot_namespace("absent", 64, 1024, None)
                .unwrap()
                .complete
        );
        {
            let _lock = store.lock(None).unwrap();
            let db = Database::create(&path).unwrap();
            let tx = db.begin_write().unwrap();
            {
                let mut table = tx.open_table(HEADS).unwrap();
                table
                    .insert(a.encode().unwrap().as_str(), b"corrupt payload".as_slice())
                    .unwrap();
            }
            tx.commit().unwrap();
        }
        assert!(store.read_many(&[a], None).is_err());
        assert!(store
            .snapshot_namespace("lowering", 64, 1024, None)
            .is_err());
        fs::remove_dir_all(path.parent().unwrap()).unwrap();
    }

    #[test]
    fn process_worker() {
        let Some(path) = std::env::var_os("DM_STORE_TEST_PATH") else {
            return;
        };
        let client = std::env::var("DM_STORE_TEST_CLIENT").unwrap();
        let store = Store::open(path).unwrap();
        let keys = (0..64)
            .map(|row| Key::new("clients", format!("{client}:{row}")))
            .collect::<Vec<_>>();
        for i in 0u32..8 {
            let batch = store.read_many(&keys, None).unwrap();
            let changes = keys
                .iter()
                .map(|key| Change::Put(key.clone(), i.to_le_bytes().to_vec()))
                .collect::<Vec<_>>();
            assert_eq!(
                store.commit(&batch.witnesses, &changes, None).unwrap(),
                Commit::Applied
            );
        }
    }

    #[test]
    fn six_independent_processes_share_transactional_store() {
        let path = temporary();
        let store = Store::open(&path).unwrap();
        let started = Instant::now();
        let mut children = (0..6)
            .map(|i| {
                std::process::Command::new(std::env::current_exe().unwrap())
                    .args(["--exact", "tests::process_worker", "--nocapture"])
                    .env("DM_STORE_TEST_PATH", &path)
                    .env("DM_STORE_TEST_CLIENT", i.to_string())
                    .stdout(std::process::Stdio::null())
                    .spawn()
                    .unwrap()
            })
            .collect::<Vec<_>>();
        for child in &mut children {
            assert!(child.wait().unwrap().success());
        }
        let keys = (0..6)
            .flat_map(|client| {
                (0..64).map(move |row| Key::new("clients", format!("{client}:{row}")))
            })
            .collect::<Vec<_>>();
        eprintln!(
            "six clients, 48 read+commit batches, 3072 writes: {:?}",
            started.elapsed()
        );
        assert!(store
            .read_many(&keys, None)
            .unwrap()
            .values
            .iter()
            .all(|v| v.as_deref() == Some(7u32.to_le_bytes().as_slice())));
        fs::remove_dir_all(path.parent().unwrap()).unwrap();
    }
}
