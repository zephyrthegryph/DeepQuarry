//! The session's query database (doc/incremental_core.md, migration step 1).
//!
//! One [`dm_query::Db`] per retained session. Each request is a revision: its inputs are the
//! prepared source files (`source(path)`, content-hashed) and the project configuration
//! (`project`). The derived `program` query reads every input in canonical order; it is green
//! exactly when no input changed. Later steps hang the frontend, per-unit and output queries off
//! these inputs and replace the per-stage stores.
use dm_query::{Db, Key, Kind, Outcome, QueryError, Value};
use std::collections::BTreeMap;
use std::path::PathBuf;
use dm_preprocess::regions::prepared_source::PreparedSource;
use std::sync::{Arc, Mutex};

const SOURCE: Kind = Kind(1);
const PROJECT: Kind = Kind(2);
const PROGRAM: Kind = Kind(3);

fn source_key(path: &std::path::Path) -> Key {
    Key::new(SOURCE, dm_query::hash_bytes(path.as_os_str().as_encoded_bytes()))
}
const PROJECT_KEY: Key = Key { kind: PROJECT, id: 0 };
const PROGRAM_KEY: Key = Key { kind: PROGRAM, id: 0 };

/// What one revision did.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Revision {
    pub revision: u64,
    pub sources: usize,
    pub changed: usize,
    pub removed: usize,
    /// The program query revalidated without running (no input changed).
    pub green: bool,
}

pub struct QueryDb {
    /// Names this database inside a revision token (see `SourceChanges`): a token from another
    /// database, or from before a restart, is not one this log can answer for.
    id: u64,
    db: Db,
    /// Current answers of every query a stored unit read (see `answer` below).
    answers: Answers,
    /// Read lists of the stored lowering units, rebuilt only for new stored values.
    unit_proofs: UnitProofs,
    /// The answer table's reader index (`AnswerReaders`).
    readers: AnswerReaders,
    /// Sources of the previous revision by path: key, the prepared owner (held, so an unchanged
    /// capture is recognised by identity without rehashing) and its content hash.
    sources: Mutex<BTreeMap<PathBuf, (Key, Arc<PreparedSource>, u128)>>,
    /// What each recent revision changed, so a consumer that last saw revision `r` can ask which
    /// sources differ now (`SourceChanges::changes_since`).
    changes: Mutex<std::collections::VecDeque<RevisionChange>>,
}
/// The sources one request changed or removed, between two revisions of the database.
struct RevisionChange {
    before: u64,
    after: u64,
    paths: Arc<Vec<PathBuf>>,
}
/// Requests whose changes are kept; a consumer older than this asks for a full comparison.
const CHANGE_LOG: usize = 64;
impl Default for QueryDb {
    fn default() -> Self {
        let db = Db::new();
        db.define_input(SOURCE, "source");
        db.define_input(PROJECT, "project");
        db.define(PROGRAM, "program", |ctx, params| {
            let keys = params
                .downcast_ref::<Vec<Key>>()
                .ok_or(QueryError::Missing(PROGRAM_KEY))?;
            let mut hasher = xxhash_rust::xxh3::Xxh3::new();
            hasher.update(&ctx.observe_input(PROJECT_KEY)?.to_le_bytes());
            for key in keys {
                hasher.update(&key.id.to_le_bytes());
                hasher.update(&ctx.observe_input(*key)?.to_le_bytes());
            }
            let hash = hasher.digest128();
            Ok(Outcome::new(hash, hash, 16))
        });
        static NEXT_ID: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(1);
        Self {
            id: NEXT_ID.fetch_add(1, std::sync::atomic::Ordering::Relaxed),
            db,
            answers: Answers::default(),
            unit_proofs: UnitProofs::default(),
            readers: AnswerReaders::default(),
            sources: Mutex::new(BTreeMap::new()),
            changes: Mutex::new(std::collections::VecDeque::new()),
        }
    }
}
impl QueryDb {
    pub fn db(&self) -> &Db {
        &self.db
    }
    /// Advance to this request's inputs and revalidate the program query.
    pub fn revise(
        &self,
        sources: &dm_preprocess::regions::prepared_source::PreparedSources,
        project: u128,
    ) -> Result<Revision, QueryError> {
        let computed_before = self.db.stats(PROGRAM).computed;
        let revision_before = self.db.revision();
        let mut changed_paths = Vec::new();
        // A new request: every answer is proven again (or carried) before it is used.
        self.answers.next_request();
        // The previous revision's map is updated in place: a source whose prepared owner is the held one is unchanged
        // without a lookup of its hash or a copy of its path, and a removal is looked for only when the walk did not
        // account for every held path. `DMB_INPUTS_VERIFY=1` rehashes every source and compares with the held hashes.
        let sources_timer = dm_profile::detail_timer("query_db.revise.sources");
        let mut previous = self.sources.lock().unwrap_or_else(|error| error.into_inner());
        let mut changed = 0;
        let mut held = 0usize;
        let mut added = 0usize;
        let mut verify_differ = 0usize;
        let verify = crate::input_snapshot::inputs_verify();
        for (path, source) in sources.iter() {
            match previous.get_mut(path) {
                Some((key, owner, hash)) => {
                    held += 1;
                    if Arc::ptr_eq(owner, source) {
                        if verify && dm_query::hash_bytes(source.original().as_str().as_bytes()) != *hash {
                            verify_differ += 1;
                        }
                        continue;
                    }
                    *hash = dm_query::hash_bytes(source.original().as_str().as_bytes());
                    *owner = Arc::clone(source);
                    if self.db.set_input(*key, (), *hash) {
                        changed += 1;
                        changed_paths.push(path.clone());
                    }
                }
                None => {
                    added += 1;
                    let key = source_key(path);
                    let hash = dm_query::hash_bytes(source.original().as_str().as_bytes());
                    if self.db.set_input(key, (), hash) {
                        changed += 1;
                        changed_paths.push(path.clone());
                    }
                    previous.insert(path.clone(), (key, Arc::clone(source), hash));
                }
            }
        }
        let mut removed = 0;
        if held + added != previous.len() {
            let current: std::collections::HashSet<&std::path::Path> =
                sources.iter().map(|(path, _)| path.as_path()).collect();
            let gone: Vec<PathBuf> =
                previous.keys().filter(|path| !current.contains(path.as_path())).cloned().collect();
            for path in gone {
                if let Some((key, _, _)) = previous.remove(&path) {
                    if self.db.remove(key) {
                        removed += 1;
                        changed_paths.push(path);
                    }
                }
            }
        }
        if verify {
            crate::daemon_eprintln!(
                "native inputs verify: query db {} held sources rehashed, {verify_differ} differ{}",
                held,
                if verify_differ > 0 { " MISMATCH" } else { "" }
            );
        }
        if self.db.set_input(PROJECT_KEY, (), project) {
            // Defines and engine policy reach answers outside the declaration change set.
            self.answers.clear();
        }
        let keys: Vec<Key> = previous.values().map(|(key, _, _)| *key).collect();
        let count = keys.len();
        drop(previous);
        drop(sources_timer);
        let _program_timer = dm_profile::detail_timer("query_db.revise.program");
        let params: Value = Arc::new(keys);
        self.db.hash(PROGRAM_KEY, params)?;
        {
            let mut log = self.changes.lock().unwrap_or_else(|error| error.into_inner());
            log.push_back(RevisionChange {
                before: revision_before,
                after: self.db.revision(),
                paths: Arc::new(changed_paths),
            });
            while log.len() > CHANGE_LOG {
                log.pop_front();
            }
        }
        Ok(Revision {
            revision: self.db.revision(),
            sources: count,
            changed,
            removed,
            green: self.db.stats(PROGRAM).computed == computed_before,
        })
    }
}

/// Bits of a token that hold the database revision; the rest name the database.
const TOKEN_REVISION_BITS: u32 = 40;
impl dm_preprocess::SourceChanges for QueryDb {
    fn revision(&self) -> u64 {
        (self.id << TOKEN_REVISION_BITS) | self.db.revision()
    }
    /// The sources changed or removed by every request after `revision`; `None` when the log no
    /// longer reaches back to it, or `revision` is not one this database has had.
    fn changes_since(&self, token: u64) -> Option<Arc<std::collections::BTreeSet<PathBuf>>> {
        if token >> TOKEN_REVISION_BITS != self.id {
            return None;
        }
        let revision = token & ((1 << TOKEN_REVISION_BITS) - 1);
        let current = self.db.revision();
        if revision > current {
            return None;
        }
        if revision == current {
            return Some(Arc::new(std::collections::BTreeSet::new()));
        }
        let log = self.changes.lock().unwrap_or_else(|error| error.into_inner());
        let mut entries = log.iter().skip_while(|entry| entry.after <= revision);
        let first = entries.next()?;
        // The log must reach back to `revision`: its first later entry starts at or before it.
        if first.before > revision {
            return None;
        }
        let mut changed: std::collections::BTreeSet<PathBuf> = first.paths.iter().cloned().collect();
        for entry in entries {
            changed.extend(entry.paths.iter().cloned());
        }
        Some(Arc::new(changed))
    }
}

// --- Answers (migration step 4) ------------------------------------------------------------
//
// `answer(query)` is the current meaning of one `ResolveQuery` in this revision, kept as its
// canonical hash. A stored unit (lowering record, initializer receipt, ABI receipt) is unchanged
// exactly when every answer it recorded equals the current one; there are no domain versions or
// certificates. Each answer is resolved at most once per request and shared by every stage. A
// positive structural answer the tree's classified declaration change cannot reach is carried
// from the tree it was last proven under without resolving it.

const ANSWER_SHARDS: usize = 64;

/// What an answer is, apart from when and under which tree a session proved it: the question (so the whole table can
/// be asked again, see [`QueryDb::prove_against_base`]), the hash of its answer and whether it was positive. Equal
/// values of two sessions (the same declarations in two worktrees, the game and the test variant) are one allocation,
/// held by every slot that names it; a slot keeps only its own bookkeeping.
pub(crate) struct AnswerValue {
    hash: u128,
    positive: bool,
    query: dm_ir::ResolveQuery,
}
const VALUE_SHARDS: usize = 64;
/// The intern pool of answer values by the low half of the query id (an entry is 16 bytes, not the 32 a `u128` key
/// aligns to; the pooled value's own query settles a collision): weak, so nothing is kept alive by it. A value whose
/// key is already pooled with another query or hash (two sessions disagreeing about one answer) is simply not pooled.
pub(crate) struct AnswerValues {
    /// Interning outcomes (diagnostic, `DMB_MEM_MARKS`): found equal, found with another answer, found for another query, new.
    pub(crate) outcomes: [std::sync::atomic::AtomicU64; 4],
    shards: Box<[Mutex<std::collections::HashMap<u64, std::sync::Weak<AnswerValue>>>]>,
}
impl Default for AnswerValues {
    fn default() -> Self {
        Self { outcomes: Default::default(), shards: (0..VALUE_SHARDS).map(|_| Mutex::new(Default::default())).collect() }
    }
}
impl AnswerValues {
    fn intern(&self, id: u128, query: &dm_ir::ResolveQuery, meaning: &dm_ir::ResolvedMeaning) -> Arc<AnswerValue> {
        let hash = answer_hash(meaning);
        let mut pooled = self.shards[(id as usize) % VALUE_SHARDS].lock().unwrap_or_else(|error| error.into_inner());
        use std::sync::atomic::Ordering::Relaxed;
        if let Some(held) = pooled.get(&(id as u64)).and_then(std::sync::Weak::upgrade) {
            if held.hash == hash && held.query == *query {
                self.outcomes[0].fetch_add(1, Relaxed);
                return held;
            }
            self.outcomes[if held.query == *query { 1 } else { 2 }].fetch_add(1, Relaxed);
        } else if pooled.contains_key(&(id as u64)) {
            self.outcomes[2].fetch_add(1, Relaxed);
        } else {
            self.outcomes[3].fetch_add(1, Relaxed);
        }
        let value = Arc::new(AnswerValue { hash, positive: positive_answer(meaning), query: *query });
        pooled.insert(id as u64, Arc::downgrade(&value));
        value
    }
    /// Drop entries whose last slot is gone (a weak entry would otherwise keep its allocation).
    fn prune(&self) {
        for shard in self.shards.iter() {
            shard.lock().unwrap_or_else(|error| error.into_inner()).retain(|_, value| value.strong_count() > 0);
        }
    }
}
/// Requests are numbered per table and a slot keeps the low 32 bits: a slot is compared with the request that is open,
/// and a table would need four billion requests for a stale slot to be mistaken for a current one.
fn slot_request(request: u64) -> u32 {
    request as u32
}
#[derive(Clone)]
struct AnswerSlot {
    /// Request that last proved the slot (`slot_request`).
    request: u32,
    /// Request that first held this id (the slot is `fresh` in that request).
    born: u32,
    /// Request in which the hash last differed from the slot it replaced (0: never).
    changed: u32,
    /// The declaration identity of the tree and the answer-world version the slot was proven under, as an index into
    /// `AnswerRequest::stamps` (identity 0: unknown, never carried; world 0: never carried by world). A table holds a
    /// handful of distinct pairs, so a slot does not carry the 32 bytes itself.
    stamp: u32,
    value: Arc<AnswerValue>,
    /// The value this slot had when the retained output was last published (None: the slot did not
    /// exist then, or no output is published). See [`QueryDb::mark_published`].
    base: Option<Arc<AnswerValue>>,
}
impl AnswerSlot {
    /// The slot `proved` becomes when it replaces `self`: the same id, so `born` is kept and
    /// `changed` moves to this request when the answer's value differs.
    fn replaced_by(prior: Option<AnswerSlot>, mut proved: AnswerSlot) -> AnswerSlot {
        match prior {
            Some(prior) => {
                proved.born = prior.born;
                proved.base = prior.base;
                proved.changed = if prior.value.hash != proved.value.hash { proved.request } else { prior.changed };
            }
            None => proved.born = proved.request,
        }
        proved
    }
}
struct AnswerRequest {
    request: u64,
    tree: Option<Arc<dm_tree::SemanticTree>>,
    /// Version of every answer this request's resolvers give (the static resolver's
    /// `ReadDomain::Tree` version: declarations, procedure statics, engine configuration and
    /// catalogs); 0 when the resolver cannot version its answers.
    world: u128,
    /// The part of `world` that no declaration of a procedure static contributes (the underlying resolver's world); equal
    /// to `world` unless [`QueryDb::set_answer_core`] named it. A retained output built from answers that differ only in
    /// the static inventory still proves every answer it read one by one (`QueryDb::prove_against_base`).
    core: u128,
    /// Index of this request's (declaration identity, world) pair in `stamps`.
    stamp: u32,
    /// Every (declaration identity, world) pair a slot of the table may name; index 0 is (0, 0). Only grows, except
    /// when the table is cleared.
    stamps: Vec<(u128, u128)>,
    /// Digest of the procedure static inventory under each stamp (0: not known), parallel to `stamps`.
    stamp_statics: Vec<u128>,
    /// The digest this request's answers were given under (`QueryDb::set_answer_statics`).
    statics: u128,
    /// The (declaration identity, world) pair the last [`QueryDb::begin_answers`] bound: a request binding another pair moves
    /// [`Answers::generation`].
    bound: Option<(u128, u128)>,
}
impl Default for AnswerRequest {
    fn default() -> Self {
        Self {
            request: 0,
            tree: None,
            world: 0,
            core: 0,
            stamp: 0,
            stamps: vec![(0, 0)],
            stamp_statics: vec![0],
            statics: 0,
            bound: None,
        }
    }
}
impl AnswerRequest {
    fn identity(&self) -> u128 {
        self.tree.as_ref().map_or(0, |tree| tree.declaration_identity())
    }
    /// Make `(identity, world)` this request's stamp.
    fn bind(&mut self, tree: Option<Arc<dm_tree::SemanticTree>>, world: u128) {
        self.tree = tree;
        self.world = world;
        self.core = world;
        self.statics = 0;
        let pair = (self.identity(), world);
        self.stamp = match self.stamps.iter().rposition(|held| *held == pair) {
            Some(index) => index as u32,
            None => {
                self.stamps.push(pair);
                self.stamp_statics.push(0);
                (self.stamps.len() - 1) as u32
            }
        };
    }
}
struct Answers {
    values: Arc<AnswerValues>,
    shards: Box<[Mutex<std::collections::HashMap<u128, AnswerSlot>>]>,
    current: std::sync::RwLock<AnswerRequest>,
    requests: std::sync::atomic::AtomicU64,
    resolved: std::sync::atomic::AtomicUsize,
    /// Slots this request replaced (a slot already held, answered again: a changed or re-proven answer).
    replaced: std::sync::atomic::AtomicUsize,
    carried: std::sync::atomic::AtomicUsize,
    /// Answers resolved and carried this request, by query kind (`QUERY_KINDS`; diagnostic).
    kind_counts: [(std::sync::atomic::AtomicUsize, std::sync::atomic::AtomicUsize); 30],
    /// Answers a stage's own resolver disagreed with (verification only).
    mismatches: std::sync::atomic::AtomicUsize,
    /// The first mismatches' descriptions, printed by the next unit proof (a worker thread's line reaches no request).
    mismatch_notes: Mutex<Vec<String>>,
    /// Request that last dropped the whole table (project change); its slots are all fresh.
    cleared: std::sync::atomic::AtomicU64,
    /// How many times the whole table was dropped, and the count when the published output's
    /// answers were marked: unequal means the marks are gone.
    drops: std::sync::atomic::AtomicU64,
    marked_drops: std::sync::atomic::AtomicU64,
    /// Number of the last marking (0: none); a retained output holds the number of the marking
    /// made for it and is compared only while that is still the last.
    epoch: std::sync::atomic::AtomicU64,
    /// Every resource search the table holds: the world version does not cover the filesystem,
    /// so these are proven again when a request opens (see [`QueryDb::begin_answers`]).
    resource_queries: Mutex<std::collections::HashMap<u128, dm_ir::ResolveQuery>>,
    /// Moves whenever an answer the table gives may differ from the one it gave before: another (declaration identity,
    /// world) pair is bound, a held slot is answered with another value (a resource search, or any answer resolved again),
    /// or the table is dropped. Equal generations at two points therefore mean every answer asked at the first gives the
    /// same value at the second (`QueryDb::answers_generation`).
    generation: std::sync::atomic::AtomicU64,
    /// The changes the reader index follows (`AnswerReaders`): ids of held answers whose value changed or that were
    /// dropped as changed, since the index last took them.
    changes: Mutex<Vec<u128>>,
    pending_changes: std::sync::atomic::AtomicBool,
    /// Moves when answers may have changed in a way no id names (the table dropped, a world with no version, a pair bound
    /// with no classified change from the previous one): the reader index is emptied.
    untracked: std::sync::atomic::AtomicU64,
}
impl Default for Answers {
    fn default() -> Self {
        Self {
            values: crate::shared_store::answer_values(),
            shards: (0..ANSWER_SHARDS).map(|_| Mutex::new(Default::default())).collect(),
            current: Default::default(),
            requests: std::sync::atomic::AtomicU64::new(0),
            resolved: Default::default(),
            replaced: Default::default(),
            carried: Default::default(),
            kind_counts: Default::default(),
            mismatches: Default::default(),
            mismatch_notes: Default::default(),
            cleared: Default::default(),
            drops: Default::default(),
            marked_drops: Default::default(),
            epoch: Default::default(),
            resource_queries: Default::default(),
            generation: Default::default(),
            changes: Default::default(),
            pending_changes: Default::default(),
            untracked: Default::default(),
        }
    }
}
impl Answers {
    /// A held answer `id` changed value or was dropped as changed: its readers are reached (`AnswerReaders::sync`).
    fn changed(&self, id: u128) {
        self.changes.lock().unwrap_or_else(|error| error.into_inner()).push(id);
        self.pending_changes.store(true, std::sync::atomic::Ordering::SeqCst);
    }
    /// Answers may have changed with no id to name: every reader is to be proven again.
    fn changed_untracked(&self) {
        self.untracked.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
    }
    fn next_request(&self) {
        use std::sync::atomic::Ordering;
        if std::env::var_os("DMB_MEM_MARKS").is_some() {
            let o = |i: usize| self.values.outcomes[i].load(Ordering::Relaxed);
            eprintln!(
                "answer table: request {} ended (resolved {}, carried {}, replaced {}); slots {}, values: same={} other_answer={} dead={} absent={}",
                self.requests.load(Ordering::Relaxed),
                self.resolved.load(Ordering::Relaxed),
                self.carried.load(Ordering::Relaxed),
                self.replaced.load(Ordering::Relaxed),
                self.len(),
                o(0),
                o(1),
                o(2),
                o(3)
            );
        }
        let request = self.requests.fetch_add(1, Ordering::SeqCst) + 1;
        let mut current = self.current.write().unwrap_or_else(|error| error.into_inner());
        current.request = request;
        current.bind(None, 0);
        self.resolved.store(0, Ordering::Relaxed);
        self.replaced.store(0, Ordering::Relaxed);
        self.carried.store(0, Ordering::Relaxed);
        for (resolved, carried) in &self.kind_counts {
            resolved.store(0, Ordering::Relaxed);
            carried.store(0, Ordering::Relaxed);
        }
    }
    fn clear(&self) {
        self.generation.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
        self.changed_untracked();
        let request = self.current.read().unwrap_or_else(|error| error.into_inner()).request;
        self.cleared.store(request, std::sync::atomic::Ordering::Relaxed);
        self.drops.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        for shard in self.shards.iter() {
            shard.lock().unwrap_or_else(|error| error.into_inner()).clear();
        }
        self.resource_queries.lock().unwrap_or_else(|error| error.into_inner()).clear();
        {
            // No slot names a stamp now: keep only the open request's.
            let mut current = self.current.write().unwrap_or_else(|error| error.into_inner());
            let open = current.stamps[current.stamp as usize];
            let open_statics = current.stamp_statics[current.stamp as usize];
            current.stamps = vec![(0, 0)];
            current.stamp_statics = vec![0];
            if open != (0, 0) {
                current.stamps.push(open);
                current.stamp_statics.push(open_statics);
                current.stamp = 1;
            } else {
                current.stamp = 0;
            }
        }
        self.values.prune();
    }
    fn len(&self) -> usize {
        self.shards
            .iter()
            .map(|shard| shard.lock().unwrap_or_else(|error| error.into_inner()).len())
            .sum()
    }
}

/// The answers of one request that differ from the table before it (see
/// [`QueryDb::answer_diff`]).
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub(crate) struct AnswerDiff {
    pub request: u64,
    /// Ids (`query_id`) of answers held before whose value changed, sorted.
    pub changed: Vec<u128>,
    /// Answers asked for the first time this request (or since the table was cleared) that equal
    /// what asked them recorded, or that nothing recorded.
    pub fresh: usize,
    /// The table was dropped when the request opened (project change): nothing is comparable.
    pub cleared: bool,
    /// Slots in the table.
    pub held: usize,
}
impl AnswerDiff {
    /// One line for a decline reason or a log.
    pub(crate) fn summary(&self) -> String {
        let shown: Vec<String> =
            self.changed.iter().take(8).map(|id| format!("{:08x}", (*id >> 96) as u32)).collect();
        format!(
            "request {}: {} answers changed [{}{}], {} fresh, {} held{}",
            self.request,
            self.changed.len(),
            shown.join(" "),
            if self.changed.len() > shown.len() { " ..." } else { "" },
            self.fresh,
            self.held,
            if self.cleared { ", table cleared" } else { "" },
        )
    }
}

/// `DMB_QUERY_VERIFY=1` (and every debug build) re-resolves each shared or carried answer through
/// the asking stage's resolver.
/// `DMB_UNITS_VERIFY=1`: a unit proof carried by the answer generation (`QueryDb::proven_unchanged`) is checked leaf by
/// leaf as well, and a refuted carry is counted (`native unit proof verify: N mismatches`).
fn verify_units() -> bool {
    static VERIFY: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *VERIFY.get_or_init(|| std::env::var_os("DMB_UNITS_VERIFY").is_some_and(|value| value == "1"))
}
fn verify_answers() -> bool {
    static VERIFY: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *VERIFY.get_or_init(|| {
        cfg!(debug_assertions) || std::env::var_os("DMB_QUERY_VERIFY").is_some_and(|value| value == "1")
    })
}
fn query_id(query: &dm_ir::ResolveQuery) -> u128 {
    use std::hash::{Hash, Hasher};
    let mut low = std::collections::hash_map::DefaultHasher::new();
    (0u8, query).hash(&mut low);
    let mut high = std::collections::hash_map::DefaultHasher::new();
    (1u8, query).hash(&mut high);
    (u128::from(high.finish()) << 64) | u128::from(low.finish())
}
/// The variant of a query, for the per-kind counters of the answer table (diagnostic).
const QUERY_KINDS: [&str; 30] = [
    "ProcedureStatic", "Type", "Parent", "Ancestry", "Var", "HasMemberVar", "DeclaredVarType", "VarStorage", "Proc",
    "ProcedureValue", "OverrideChain", "Signature", "GlobalVar", "GlobalProc", "Constant", "Resource", "RuntimeType",
    "StaticVar", "UniqueStaticVar", "HasMemberProc", "PredefinedConstant", "ResourceIn", "MethodProcedureValue",
    "DeclarationChain", "MemberCallableName", "MemberCallableVerbName", "HasNamespaceMembers", "?", "?", "?",
];
fn query_kind(query: &dm_ir::ResolveQuery) -> usize {
    use dm_ir::ResolveQuery as Q;
    match query {
        Q::ProcedureStatic { .. } => 0,
        Q::Type(_) => 1,
        Q::Parent(_) => 2,
        Q::Ancestry(_) => 3,
        Q::Var { .. } => 4,
        Q::HasMemberVar { .. } => 5,
        Q::DeclaredVarType { .. } => 6,
        Q::VarStorage { .. } => 7,
        Q::Proc { .. } => 8,
        Q::ProcedureValue { .. } => 9,
        Q::OverrideChain { .. } => 10,
        Q::Signature(_) => 11,
        Q::GlobalVar(_) => 12,
        Q::GlobalProc(_) => 13,
        Q::Constant { .. } => 14,
        Q::Resource(_) => 15,
        Q::RuntimeType(_) => 16,
        Q::StaticVar { .. } => 17,
        Q::UniqueStaticVar(_) => 18,
        Q::HasMemberProc { .. } => 19,
        Q::PredefinedConstant(_) => 20,
        Q::ResourceIn { .. } => 21,
        Q::MethodProcedureValue { .. } => 22,
        Q::DeclarationChain { .. } => 23,
        Q::MemberCallableName(_) => 24,
        Q::MemberCallableVerbName(_) => 25,
        Q::HasNamespaceMembers { .. } => 26,
    }
}
fn positive_answer(answer: &dm_ir::ResolvedMeaning) -> bool {
    !matches!(
        answer,
        dm_ir::ResolvedMeaning::Missing
            | dm_ir::ResolvedMeaning::Presence(false)
            | dm_ir::ResolvedMeaning::Unsupported(_)
    )
}
/// Whether a classified declaration change can alter the structural answer to `query`, whatever the answer was (a
/// presence, a member, or an absence: the answer is a function of the owner's ancestor chain and the member rows of
/// `name`, which is exactly what the change set reports). Value-bearing queries (constants, defaults, global variables:
/// a default can fold other declarations) and every other kind always resolve.
fn answer_reachable(
    change: &dm_tree::change_set::ChangeSince,
    tree: &dm_tree::SemanticTree,
    query: &dm_ir::ResolveQuery,
) -> bool {
    use dm_ir::ResolveQuery as Q;
    match *query {
        Q::HasMemberVar { owner, name }
        | Q::DeclaredVarType { owner, name }
        | Q::VarStorage { owner, name }
        | Q::StaticVar { owner, name }
        | Q::HasMemberProc { owner, name }
        | Q::Proc { owner, name, .. }
        | Q::ProcedureValue { owner, name, .. }
        | Q::OverrideChain { owner, name, .. }
        | Q::MethodProcedureValue { owner, name, .. }
        | Q::DeclarationChain { owner, name, .. } => change.owner_name_dirty(tree, owner, name),
        Q::Type(path) | Q::Parent(path) | Q::Ancestry(path) => {
            change.owner_name_dirty(tree, path, dm_ir::SymbolId::of("\0dm-query-no-member"))
        }
        // A root procedure is the member `name` of the root type (see the tree's `resolve`).
        Q::GlobalProc(name) => change.owner_name_dirty(tree, dm_ir::SymbolId::of("/"), name),
        _ => true,
    }
}
pub(crate) fn answer_hash(answer: &dm_ir::ResolvedMeaning) -> u128 {
    dm_query::hash_bytes(&answer.canonical_bytes())
}

/// The parts of an answer version: the declarations' identity, the answer world and every
/// resource search the table held with its answer hash. `version` and `context` hash them exactly
/// as `QueryDb::answers_version` and `answers_context` always have, so a retained output that keeps
/// its facts can prove its answers in a later process, where the table starts empty and holds
/// only the searches that process asked.
#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub(crate) struct AnswerFacts {
    pub tree: u128,
    pub world: u128,
    /// `world` without the procedure static inventory (equal to it when the resolver did not split them).
    pub core: u128,
    /// Sorted by (query id, answer hash).
    pub searches: Vec<(dm_ir::ResolveQuery, u128)>,
}
impl AnswerFacts {
    pub(crate) fn context(&self) -> u128 {
        let mut hash = xxhash_rust::xxh3::Xxh3::new();
        hash.update(b"dm-answers-context-v1\0");
        hash.update(&self.core.to_le_bytes());
        for (query, answer) in &self.searches {
            hash.update(&query_id(query).to_le_bytes());
            hash.update(&answer.to_le_bytes());
        }
        hash.digest128()
    }
    pub(crate) fn version(&self) -> u128 {
        let mut hash = xxhash_rust::xxh3::Xxh3::new();
        hash.update(b"dm-answers-version-v2\0");
        hash.update(&self.tree.to_le_bytes());
        hash.update(&self.context().to_le_bytes());
        if self.world != self.core {
            hash.update(&self.world.to_le_bytes());
        }
        hash.digest128()
    }
}

/// The answers a retained output was built from that this request answers differently, and were admitted to (see
/// [`QueryDb::prove_facts_except`]): each `(query, recorded hash, current hash)`, with the number of answers proven.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct ChangedAnswers {
    pub held: usize,
    pub changed: Vec<(dm_ir::ResolveQuery, u128, u128)>,
}

/// One request's view of the answer table: the resolver that answers a query not yet proven in
/// this request. Every stage of a request uses the same semantic resolver.
pub(crate) struct RequestAnswers<'a> {
    db: &'a QueryDb,
    answer: &'a (dyn Fn(&dm_ir::ResolveQuery) -> dm_ir::ResolvedMeaning + Sync),
}
impl RequestAnswers<'_> {
    /// The current answer hash of `query` (`id` is its [`query_id`]).
    fn current(&self, id: u128, query: &dm_ir::ResolveQuery) -> u128 {
        let answers = &self.db.answers;
        let current = answers.current.read().unwrap_or_else(|error| error.into_inner());
        let identity = current.identity();
        let shard = &answers.shards[(id as usize) % ANSWER_SHARDS];
        let open = slot_request(current.request);
        {
            let mut slots = shard.lock().unwrap_or_else(|error| error.into_inner());
            if let Some(slot) = slots.get_mut(&id) {
                let (slot_tree, slot_world) = current.stamps[slot.stamp as usize];
                if slot.request == open && slot_tree == identity {
                    let hash = slot.value.hash;
                    drop(slots);
                    if verify_answers() {
                        self.verify(query, hash, "proven earlier in this request");
                    }
                    return hash;
                }
                // The same resolver inputs give the same answer: carry it without resolving.
                // Resource searches read the filesystem, which the world version does not cover.
                let same_world = current.world != 0
                    && slot_world == current.world
                    && slot_tree == identity
                    && !matches!(query.domain(), dm_ir::ReadDomain::ResourceSearch);
                if same_world {
                    slot.request = open;
                    let hash = slot.value.hash;
                    drop(slots);
                    answers.carried.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                    answers.kind_counts[query_kind(query)].1.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                    if verify_answers() {
                        self.verify(query, hash, "carried from the same answer world");
                    }
                    return hash;
                }
                let carried = identity != 0
                    && slot_tree != 0
                    && current.tree.as_ref().is_some_and(|tree| {
                        // The same declarations are an empty structural change.
                        static UNCHANGED: std::sync::LazyLock<dm_tree::change_set::ChangeSince> =
                            std::sync::LazyLock::new(|| dm_tree::change_set::ChangeSince {
                                from_identity: 0,
                                set: Default::default(),
                            });
                        if slot_tree == identity {
                            return !answer_reachable(&UNCHANGED, tree, query);
                        }
                        tree.change_since().is_some_and(|change| {
                            change.from_identity == slot_tree && !answer_reachable(change, tree, query)
                        })
                    });
                // A procedure static is a function of the static inventory alone: equal inventories give every
                // one of their answers again, whatever the declarations did.
                let statics_equal = matches!(query, dm_ir::ResolveQuery::ProcedureStatic { .. })
                    && current.statics != 0
                    && current.stamp_statics.get(slot.stamp as usize) == Some(&current.statics);
                if carried || statics_equal {
                    slot.request = open;
                    slot.stamp = current.stamp;
                    let hash = slot.value.hash;
                    drop(slots);
                    answers.carried.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                    answers.kind_counts[query_kind(query)].1.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                    if verify_answers() {
                        self.verify(query, hash, if statics_equal { "carried by the equal static inventory" } else { "carried by the unreached change set" });
                    }
                    return hash;
                }
            }
        }
        static RESOLVE: dm_profile::Accumulator = dm_profile::Accumulator::new("query.answer.resolve");
        let timer = RESOLVE.time();
        let meaning = (self.answer)(query);
        drop(timer);
        let value = answers.values.intern(id, query, &meaning);
        let prior = shard.lock().unwrap_or_else(|error| error.into_inner()).get(&id).cloned();
        if let Some(prior) = &prior {
            answers.replaced.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
            if prior.value.hash != value.hash {
                answers.generation.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
                answers.changed(id);
            }
        }
        let slot = AnswerSlot::replaced_by(
            prior,
            AnswerSlot {
                request: open,
                stamp: current.stamp,
                value,
                born: 0,
                changed: 0,
                base: None,
            },
        );
        answers.resolved.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        answers.kind_counts[query_kind(query)].0.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        if matches!(query.domain(), dm_ir::ReadDomain::ResourceSearch) {
            answers
                .resource_queries
                .lock()
                .unwrap_or_else(|error| error.into_inner())
                .insert(id, *query);
        }
        let hash = slot.value.hash;
        shard.lock().unwrap_or_else(|error| error.into_inner()).insert(id, slot);
        hash
    }
    /// Every stage shares one answer per query, so every stage's resolver must give it: a
    /// stage reading an answer another stage proved (or one carried from an earlier request)
    /// resolves it again through its own resolver and must find the same meaning.
    fn verify(&self, query: &dm_ir::ResolveQuery, hash: u128, how: &str) {
        let own = answer_hash(&(self.answer)(query));
        if own != hash {
            let mismatches = self.db.answers.mismatches.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
            if mismatches < 8 {
                crate::daemon_eprintln!("native answer mismatch ({how}): {query:?}");
                // A worker thread has no request sink: the request's unit proof prints the notes (`proven_unchanged`).
                self.db
                    .answers
                    .mismatch_notes
                    .lock()
                    .unwrap_or_else(|error| error.into_inner())
                    .push(format!("({how}) {query:?}"));
            }
            debug_assert_eq!(own, hash, "answer resolvers disagree ({how}) on {query:?}");
        }
    }
    /// Whether the current answer to `query` has the recorded hash.
    pub(crate) fn unchanged_hash(&self, query: &dm_ir::ResolveQuery, recorded: u128) -> bool {
        self.matches(query_id(query), query, recorded)
    }
    /// Whether the current answer has the hash a stored unit recorded. A different value marks
    /// the slot changed in this request: the slot is created by the first stage to ask, so the
    /// recorded hash is the only earlier value there is to compare with.
    fn matches(&self, id: u128, query: &dm_ir::ResolveQuery, recorded: u128) -> bool {
        let hash = self.current(id, query);
        if hash == recorded {
            return true;
        }
        let answers = &self.db.answers;
        let request = slot_request(answers.current.read().unwrap_or_else(|error| error.into_inner()).request);
        let shard = &answers.shards[(id as usize) % ANSWER_SHARDS];
        if let Some(slot) = shard.lock().unwrap_or_else(|error| error.into_inner()).get_mut(&id) {
            slot.changed = request;
        }
        false
    }
}
impl dm_session::AnswerOracle<dm_ir::ResolveQuery, dm_ir::ResolvedMeaning> for RequestAnswers<'_> {
    fn unchanged(
        &self,
        query: &dm_ir::ResolveQuery,
        recorded: &dm_ir::ResolvedMeaning,
    ) -> Option<bool> {
        Some(self.unchanged_hash(query, answer_hash(recorded)))
    }
    fn leaf_clean(&self, address: usize) -> bool {
        self.db.readers.clean(address, &self.db.answers)
    }
    fn note_leaf_reads(
        &self,
        address: usize,
        keep: Box<dyn dm_session::KeptLeaf>,
        reads: &mut dyn Iterator<Item = &dm_ir::ResolveQuery>,
    ) {
        self.db.readers.note(address, keep, reads.map(query_id), None, &self.db.answers);
    }
    fn verify_leaf_proofs(&self) -> bool {
        verify_answers()
    }
    fn proven_leaf_differs(&self, address: usize) {
        let differed = self.db.readers.differed.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        if differed < 4 {
            crate::daemon_eprintln!("native answer verify: a clean leaf differs (leaf {address:#x})");
        }
    }
}

/// The reader index of the answer table (`incremental_core.md` section 23): every read leaf proven against the table,
/// entered under each answer it read, with the lowered units whose record holds it. A change to a held answer
/// (`Answers::changed`) reaches exactly the leaves that read it and makes them dirty, and with them their units; a leaf no
/// change reached is clean and holds without its reads being asked again (`dm_session::AnswerOracle::leaf_clean`), and a
/// unit no change reached is carried by the lowering (`QueryDb::units_dirty_since`). A request costs the readers a change
/// reached, not every reader. A change no id names (`Answers::changed_untracked`) empties the index and moves its epoch.
/// Each leaf entry holds its leaf, so its address is not reused while the entry lives; entries nothing else holds are
/// dropped as the index grows.
struct AnswerReaders {
    leaves: Vec<Mutex<std::collections::HashMap<usize, ReaderLeaf>>>,
    /// Answer id -> the addresses of the leaves that read it (an address may be stale: marking it is then a no-op).
    readers: Vec<Mutex<std::collections::HashMap<u128, Vec<usize>>>>,
    /// The `Answers::untracked` count the index follows: the epoch of everything it holds.
    synced: std::sync::atomic::AtomicU64,
    /// Serializes `sync` and `prune`.
    serial: Mutex<()>,
    /// Units a change reached, with the change sequence that reached them last (`QueryDb::units_dirty_since`).
    dirty_units: Mutex<std::collections::HashMap<u128, u64>>,
    /// Moves with every batch of changes `sync` takes.
    sequence: std::sync::atomic::AtomicU64,
    /// Leaves held after the last pruning; the index prunes when it holds twice as many.
    kept: std::sync::atomic::AtomicUsize,
    held: std::sync::atomic::AtomicUsize,
    /// Leaves a change reached (diagnostic, since the daemon started).
    reached: std::sync::atomic::AtomicUsize,
    /// Leaves found clean whose proof failed in a verify run (`DMB_QUERY_VERIFY=1`).
    differed: std::sync::atomic::AtomicUsize,
}
struct ReaderLeaf {
    keep: Box<dyn dm_session::KeptLeaf>,
    dirty: bool,
    /// The lowered units whose record holds this leaf (`QueryDb::note_unit_reads`).
    units: Vec<u128>,
}
const READER_SHARDS: usize = 64;
impl Default for AnswerReaders {
    fn default() -> Self {
        Self {
            leaves: (0..READER_SHARDS).map(|_| Mutex::new(Default::default())).collect(),
            readers: (0..READER_SHARDS).map(|_| Mutex::new(Default::default())).collect(),
            synced: Default::default(),
            serial: Mutex::new(()),
            dirty_units: Default::default(),
            sequence: Default::default(),
            kept: std::sync::atomic::AtomicUsize::new(1 << 16),
            held: Default::default(),
            reached: Default::default(),
            differed: Default::default(),
        }
    }
}
impl AnswerReaders {
    fn leaf_shard(&self, address: usize) -> std::sync::MutexGuard<'_, std::collections::HashMap<usize, ReaderLeaf>> {
        self.leaves[(address >> 4) % READER_SHARDS].lock().unwrap_or_else(|error| error.into_inner())
    }
    fn reader_shard(&self, id: u128) -> std::sync::MutexGuard<'_, std::collections::HashMap<u128, Vec<usize>>> {
        self.readers[(id as usize) % READER_SHARDS].lock().unwrap_or_else(|error| error.into_inner())
    }
    /// Take the answer changes since the last call: each one's readers become dirty; an untracked change empties the index.
    fn sync(&self, answers: &Answers) {
        use std::sync::atomic::Ordering;
        let _serial = self.serial.lock().unwrap_or_else(|error| error.into_inner());
        let untracked = answers.untracked.load(Ordering::SeqCst);
        if self.synced.load(Ordering::SeqCst) != untracked {
            for shard in &self.leaves {
                shard.lock().unwrap_or_else(|error| error.into_inner()).clear();
            }
            for shard in &self.readers {
                shard.lock().unwrap_or_else(|error| error.into_inner()).clear();
            }
            self.dirty_units.lock().unwrap_or_else(|error| error.into_inner()).clear();
            self.held.store(0, Ordering::Relaxed);
            answers.changes.lock().unwrap_or_else(|error| error.into_inner()).clear();
            answers.pending_changes.store(false, Ordering::SeqCst);
            self.synced.store(untracked, Ordering::SeqCst);
            crate::daemon_eprintln!("native answer readers: emptied (an answer change no id names)");
            return;
        }
        if !answers.pending_changes.swap(false, Ordering::SeqCst) {
            return;
        }
        let changed = std::mem::take(&mut *answers.changes.lock().unwrap_or_else(|error| error.into_inner()));
        let sequence = self.sequence.fetch_add(1, Ordering::SeqCst) + 1;
        let (mut reached, mut units) = (0usize, Vec::new());
        for id in &changed {
            let Some(addresses) = self.reader_shard(*id).remove(id) else {
                continue;
            };
            for address in addresses {
                if let Some(entry) = self.leaf_shard(address).get_mut(&address) {
                    reached += usize::from(!entry.dirty);
                    entry.dirty = true;
                    units.extend(entry.units.iter().copied());
                }
            }
        }
        let unit_count = units.len();
        {
            let mut dirty = self.dirty_units.lock().unwrap_or_else(|error| error.into_inner());
            for unit in units {
                dirty.insert(unit, sequence);
            }
        }
        self.reached.fetch_add(reached, Ordering::Relaxed);
        crate::daemon_eprintln!(
            "native answer readers: {} answers changed, {reached} leaves and {unit_count} unit reads reached",
            changed.len()
        );
    }
    fn needs_sync(&self, answers: &Answers) -> bool {
        use std::sync::atomic::Ordering;
        answers.pending_changes.load(Ordering::SeqCst)
            || self.synced.load(Ordering::SeqCst) != answers.untracked.load(Ordering::SeqCst)
    }
    fn clean(&self, address: usize, answers: &Answers) -> bool {
        if self.needs_sync(answers) {
            self.sync(answers);
        }
        self.leaf_shard(address).get(&address).is_some_and(|entry| !entry.dirty)
    }
    /// Enter a leaf proven against the table now (clean), with the unit whose record holds it, if any.
    fn note(
        &self,
        address: usize,
        keep: Box<dyn dm_session::KeptLeaf>,
        reads: impl Iterator<Item = u128>,
        unit: Option<u128>,
        answers: &Answers,
    ) {
        use std::sync::atomic::Ordering;
        if self.needs_sync(answers) {
            self.sync(answers);
        }
        let enter = {
            let mut shard = self.leaf_shard(address);
            match shard.get_mut(&address) {
                // Held and clean: its reads are entered; a unit joins it.
                Some(entry) if !entry.dirty => {
                    if let Some(unit) = unit.filter(|unit| !entry.units.contains(unit)) {
                        entry.units.push(unit);
                    }
                    false
                }
                // A dirty leaf proven again enters its reads again (the change that reached it took that answer's
                // entries; the duplicates the others gain are dropped by `prune`).
                Some(entry) => {
                    entry.dirty = false;
                    if let Some(unit) = unit.filter(|unit| !entry.units.contains(unit)) {
                        entry.units.push(unit);
                    }
                    true
                }
                None => {
                    shard.insert(address, ReaderLeaf { keep, dirty: false, units: unit.into_iter().collect() });
                    if self.held.fetch_add(1, Ordering::Relaxed) + 1 > 2 * self.kept.load(Ordering::Relaxed) {
                        drop(shard);
                        for id in reads {
                            self.reader_shard(id).entry(id).or_default().push(address);
                        }
                        self.prune();
                        return;
                    }
                    true
                }
            }
        };
        if enter {
            for id in reads {
                self.reader_shard(id).entry(id).or_default().push(address);
            }
        }
    }
    /// Drop the leaves only the index holds, and reader entries naming no held leaf.
    fn prune(&self) {
        use std::sync::atomic::Ordering;
        let _serial = self.serial.lock().unwrap_or_else(|error| error.into_inner());
        let mut held = 0usize;
        let mut live = std::collections::HashSet::new();
        for shard in &self.leaves {
            let mut shard = shard.lock().unwrap_or_else(|error| error.into_inner());
            shard.retain(|_, entry| entry.keep.holders() > 1);
            held += shard.len();
            live.extend(shard.keys().copied());
        }
        for shard in &self.readers {
            let mut shard = shard.lock().unwrap_or_else(|error| error.into_inner());
            shard.retain(|_, addresses| {
                addresses.retain(|address| live.contains(address));
                addresses.sort_unstable();
                addresses.dedup();
                !addresses.is_empty()
            });
        }
        self.held.store(held, Ordering::Relaxed);
        self.kept.store(held.max(1 << 16), Ordering::Relaxed);
        crate::daemon_eprintln!("native answer readers: pruned to {held} leaves");
    }
    /// Where the index stands now.
    fn mark(&self) -> ReaderMark {
        use std::sync::atomic::Ordering;
        ReaderMark { epoch: self.synced.load(Ordering::SeqCst), sequence: self.sequence.load(Ordering::SeqCst) }
    }
    /// The units a change reached after `mark`; None when the index was emptied since (nothing it held then stands).
    /// Entries `mark` already saw are dropped: a reader asks with the mark of the last result it kept.
    fn units_dirty_since(&self, mark: ReaderMark) -> Option<std::collections::HashSet<u128>> {
        use std::sync::atomic::Ordering;
        let _serial = self.serial.lock().unwrap_or_else(|error| error.into_inner());
        if self.synced.load(Ordering::SeqCst) != mark.epoch {
            return None;
        }
        let mut dirty = self.dirty_units.lock().unwrap_or_else(|error| error.into_inner());
        dirty.retain(|_, sequence| *sequence > mark.sequence);
        Some(dirty.keys().copied().collect())
    }
    /// (leaves held, leaves a change reached since the daemon started).
    pub(crate) fn counts(&self) -> (usize, usize) {
        use std::sync::atomic::Ordering;
        (self.held.load(Ordering::Relaxed), self.reached.load(Ordering::Relaxed))
    }
}

/// Where a reader of the answer index stands: the index's epoch and the last change sequence it took
/// (`QueryDb::reader_mark`, `QueryDb::units_dirty_since`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct ReaderMark {
    epoch: u64,
    sequence: u64,
}
impl ReaderMark {
    pub(crate) fn epoch(&self) -> u64 {
        self.epoch
    }
}

type ReadLeaf = Arc<[dm_session::Observation<dm_ir::ResolveQuery, dm_ir::ResolvedMeaning, dm_ir::ReadDomain>]>;
/// One interned read leaf with, per read, its (query id, recorded answer hash). Equal leaves are one allocation in every
/// unit, session and variant (the receipt pool interns them), so their proof lists are derived once. The query itself is
/// the leaf's own (same order), not a second copy: a derived entry is 32 bytes, not 64.
struct LeafReads {
    owner: ReadLeaf,
    reads: Vec<(u128, u128)>,
    /// The last verdict given on this leaf: `(proof stamp << 1) | holds`. Units share their leaves (the receipt pool interns
    /// them), and one request's answers do not change while it checks, so a leaf is checked once per request, not once per
    /// unit that holds it. 0: never checked.
    verdict: std::sync::atomic::AtomicU64,
}
impl LeafReads {
    /// Whether every read of the leaf still has its recorded answer, under the proof `stamp` (`QueryDb::proof_stamp`).
    fn holds(&self, stamp: u64, answers: &RequestAnswers<'_>) -> bool {
        use std::sync::atomic::Ordering::Relaxed;
        let known = self.verdict.load(Relaxed);
        if known != 0 && known >> 1 == stamp {
            return known & 1 == 1;
        }
        let holds = self
            .owner
            .iter()
            .zip(self.reads.iter())
            .all(|(read, (id, recorded))| answers.matches(*id, &read.query, *recorded));
        self.verdict.store((stamp << 1) | u64::from(holds), Relaxed);
        holds
    }
}
/// A stored unit's recorded reads: its receipt's leaves, each with its derived list.
struct UnitReads {
    _owner: Arc<dyn std::any::Any + Send + Sync>,
    leaves: Vec<Arc<LeafReads>>,
    /// The answer generation (`QueryDb::generation_key`) under which every leaf last held (0: none). While the database's
    /// generation stays there, every answer the leaves read gives the value it gave then, so the unit still holds without
    /// visiting its leaves (`QueryDb::proven_unchanged`).
    held: std::sync::atomic::AtomicU64,
}
/// Derived read lists by leaf address (the held leaf keeps the address from being reused while an entry is alive; entries
/// die with their last unit). Daemon-wide when the daemon runs.
#[derive(Default)]
pub(crate) struct LeafProofs {
    leaves: Mutex<std::collections::HashMap<usize, std::sync::Weak<LeafReads>>>,
}
impl LeafProofs {
    fn proof(&self, leaf: &ReadLeaf) -> Arc<LeafReads> {
        let address = Arc::as_ptr(leaf) as *const () as usize;
        let mut leaves = self.leaves.lock().unwrap_or_else(|error| error.into_inner());
        if let Some(held) = leaves.get(&address).and_then(std::sync::Weak::upgrade) {
            return held;
        }
        let proof = Arc::new(LeafReads {
            owner: Arc::clone(leaf),
            reads: leaf.iter().map(|read| (query_id(&read.query), answer_hash(&read.answer))).collect(),
            verdict: Default::default(),
        });
        leaves.insert(address, Arc::downgrade(&proof));
        proof
    }
    /// Drop entries whose last unit is gone.
    fn prune(&self) {
        self.leaves.lock().unwrap_or_else(|error| error.into_inner()).retain(|_, proof| proof.strong_count() > 0);
    }
}

/// Read lists of stored units, by stored value address; the held owner keeps the address from
/// being reused while the entry lives.
pub(crate) struct UnitProofs {
    units: Mutex<std::collections::HashMap<usize, Arc<UnitReads>>>,
    leaves: Arc<LeafProofs>,
}
impl Default for UnitProofs {
    fn default() -> Self {
        Self { units: Default::default(), leaves: crate::shared_store::leaf_proofs() }
    }
}

pub(crate) type Stored<T> = (
    Arc<[u8]>,
    dm_session::ObservedArtifact<T, dm_ir::ResolveQuery, dm_ir::ResolvedMeaning, dm_ir::ReadDomain>,
);

/// `DMB_CLASS_DELTA_CENSUS=1`: on every rebind to other declarations, count the held answers the classified change can
/// reach (`answer_reachable`) and what a per-answer class set would cost (lane 18, part 4 measurement).
fn class_delta_census() -> bool {
    static ON: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ON.get_or_init(|| std::env::var_os("DMB_CLASS_DELTA_CENSUS").is_some_and(|value| value == "1"))
}
impl QueryDb {
    /// The part 4 census (`class_delta_census`): of the answers held, how many the change since `from` reaches (by the
    /// hierarchy, by a member name on a changed owner's line), how many name an owner type at all, and the ancestor rows
    /// an explicit per-answer class set would hold (each owner's chain, 4 bytes a class).
    fn class_delta_census(&self, tree: &dm_tree::SemanticTree, from: u128) {
        use dm_ir::ResolveQuery as Q;
        let started = std::time::Instant::now();
        let Some(change) = tree.change_since() else {
            crate::daemon_eprintln!("native class delta census: no classified change on the new tree (a full rebind)");
            return;
        };
        if change.from_identity != from {
            crate::daemon_eprintln!(
                "native class delta census: the change is from another tree than the one bound ({:032x} vs {from:032x})",
                change.from_identity
            );
            return;
        }
        let set = &change.set;
        let mut depth_memo: std::collections::HashMap<dm_ir::SymbolId, usize> = Default::default();
        let mut depth = |owner: dm_ir::SymbolId| -> usize {
            *depth_memo.entry(owner).or_insert_with(|| {
                let mut count = 0usize;
                let mut at = tree.lookup_type(owner);
                while let Some(id) = at {
                    count += 1;
                    if count > tree.types().len() {
                        break;
                    }
                    at = tree.parent(id);
                }
                count
            })
        };
        let (mut held, mut reached, mut owned, mut owned_reached, mut chain_rows) = (0usize, 0usize, 0usize, 0usize, 0usize);
        let mut owners: std::collections::HashSet<dm_ir::SymbolId> = Default::default();
        for shard in self.answers.shards.iter() {
            let slots = shard.lock().unwrap_or_else(|error| error.into_inner());
            for slot in slots.values() {
                let query = &slot.value.query;
                held += 1;
                let dirty = answer_reachable(change, tree, query);
                reached += usize::from(dirty);
                let owner = match *query {
                    Q::HasMemberVar { owner, .. }
                    | Q::DeclaredVarType { owner, .. }
                    | Q::VarStorage { owner, .. }
                    | Q::StaticVar { owner, .. }
                    | Q::HasMemberProc { owner, .. }
                    | Q::Proc { owner, .. }
                    | Q::ProcedureValue { owner, .. }
                    | Q::OverrideChain { owner, .. }
                    | Q::MethodProcedureValue { owner, .. }
                    | Q::DeclarationChain { owner, .. } => Some(owner),
                    Q::Type(path) | Q::Parent(path) | Q::Ancestry(path) => Some(path),
                    _ => None,
                };
                if let Some(owner) = owner {
                    owned += 1;
                    owned_reached += usize::from(dirty);
                    chain_rows += depth(owner);
                    owners.insert(owner);
                }
            }
        }
        crate::daemon_eprintln!(
            "native class delta census: held={held} reached={reached} (owner-keyed {owned}, reached {owned_reached}); change: hierarchy={} member_owners={} names={} rows={} order_changed={} unclassified={:?}; explicit class sets: {chain_rows} rows ({} MiB at 4 bytes, {} owners); {:.3}s",
            set.hierarchy.len(),
            set.member_owners.len(),
            set.names.len(),
            set.rows_changed,
            set.order_changed,
            set.unclassified,
            chain_rows * 4 / (1024 * 1024),
            owners.len(),
            started.elapsed().as_secs_f64()
        );
    }
}
impl QueryDb {
    /// A rebind from the pair stamped `from_stamp` (declaration identity `from_identity`) to this request's pair `stamp`:
    /// whether every answer asked under the previous pair gives its value again, so the answer generation stands. An
    /// owner-keyed answer the classified change does not reach (`answer_reachable`) is carried as it is; every other one
    /// (value-bearing answers: constants, defaults, global variables, procedure statics; and reached owner-keyed ones) is
    /// resolved again now and compared. Each proven slot takes the new stamp, so the stages carry it without resolving; a
    /// differing one keeps its old stamp, so the stage that asks it resolves it through its own resolver. False (the generation must move) when the tree holds no classified change from
    /// the previous declarations, or any answer differs. Resource searches are proven by `begin_answers` itself.
    fn carry_rebind(
        &self,
        tree: &dm_tree::SemanticTree,
        from_identity: u128,
        from_stamp: u32,
        stamp: u32,
        resolve: &(dyn Fn(&dm_ir::ResolveQuery) -> dm_ir::ResolvedMeaning + Sync),
    ) -> bool {
        use rayon::prelude::*;
        static UNCHANGED: std::sync::LazyLock<dm_tree::change_set::ChangeSince> =
            std::sync::LazyLock::new(|| dm_tree::change_set::ChangeSince { from_identity: 0, set: Default::default() });
        let _timer = dm_profile::detail_timer("query.rebind");
        let started = std::time::Instant::now();
        let change = if from_identity == tree.declaration_identity() {
            Some(&*UNCHANGED)
        } else {
            tree.change_since().filter(|change| change.from_identity == from_identity).map(|change| &**change)
        };
        let Some(change) = change else {
            crate::daemon_eprintln!("native answer rebind: no classified change from the bound declarations, generation moves");
            self.answers.changed_untracked();
            return false;
        };
        let (mut carried, mut other) = (0usize, 0usize);
        let mut asked: Vec<(u128, dm_ir::ResolveQuery)> = Vec::new();
        for shard in self.answers.shards.iter() {
            let mut slots = shard.lock().unwrap_or_else(|error| error.into_inner());
            for (id, slot) in slots.iter_mut() {
                let query = &slot.value.query;
                if slot.stamp != from_stamp || matches!(query.domain(), dm_ir::ReadDomain::ResourceSearch) {
                    other += 1;
                    continue;
                }
                if answer_reachable(change, tree, query) {
                    asked.push((*id, *query));
                } else {
                    slot.stamp = stamp;
                    carried += 1;
                }
            }
        }
        let resolve_started = std::time::Instant::now();
        let answered: Vec<(u128, dm_ir::ResolveQuery, u128)> = asked
            .par_iter()
            .map(|(id, query)| (*id, *query, answer_hash(&resolve(query))))
            .collect();
        let resolve_seconds = resolve_started.elapsed().as_secs_f64();
        let (mut equal, mut differed) = (0usize, 0usize);
        for (id, query, value) in answered {
            let shard = &self.answers.shards[(id as usize) % ANSWER_SHARDS];
            let mut slots = shard.lock().unwrap_or_else(|error| error.into_inner());
            let Some(prior) = slots.get(&id) else {
                continue;
            };
            self.answers.resolved.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
            self.answers.kind_counts[query_kind(&query)].0.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
            if prior.value.hash == value {
                slots.get_mut(&id).expect("held above").stamp = stamp;
                equal += 1;
            } else {
                // Dropped: the generation moves with this rebind, and the stage that asks it next resolves it through
                // its own resolver with no prior to differ from (a held prior would move the generation a second time,
                // after this request's carry read it, and the next request would carry nothing).
                slots.remove(&id);
                self.answers.changed(id);
                if differed < 4 {
                    crate::daemon_eprintln!("native answer rebind: differs: {query:?}");
                }
                differed += 1;
            }
        }
        crate::daemon_eprintln!(
            "native answer rebind: carried {carried} unreached, resolved {} ({equal} equal, {differed} differ, {resolve_seconds:.3}s), {other} not asked under the bound pair; generation {}; {:.3}s",
            equal + differed,
            if differed == 0 { "stands" } else { "moves" },
            started.elapsed().as_secs_f64()
        );
        differed == 0
    }
}
impl QueryDb {
    /// Bind this request's answers to `tree`: answers proven under an older tree are carried only
    /// through its classified change. Called once per request (after [`Self::revise`] opened it)
    /// before any stage reads; without it nothing is carried.
    /// `world` versions every answer the request's resolvers give (see `AnswerRequest::world`);
    /// an answer proven under the same tree and world is carried without resolving.
    ///
    /// Resource searches read the filesystem, which the world does not version: every one the
    /// table holds is proven again here through `resolve`.
    pub(crate) fn begin_answers(
        &self,
        tree: &Arc<dm_tree::SemanticTree>,
        world: Option<u128>,
        resolve: &(dyn Fn(&dm_ir::ResolveQuery) -> dm_ir::ResolvedMeaning + Sync),
    ) {
        let world = world.unwrap_or(0);
        let (request, stamp, rebind) = {
            let mut current =
                self.answers.current.write().unwrap_or_else(|error| error.into_inner());
            let previous = current.bound;
            let previous_stamp = previous.and_then(|pair| current.stamps.iter().rposition(|held| *held == pair));
            current.bind(Some(Arc::clone(tree)), world);
            let pair = (current.identity(), world);
            // Another (declaration identity, world) pair: the generation stands when every answer asked under the
            // previous pair is proven to give its value again (`carry_rebind`), else it moves.
            let mut rebind = None;
            if world == 0 {
                self.answers.generation.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
                self.answers.changed_untracked();
            } else if current.bound != Some(pair) {
                match (previous, previous_stamp) {
                    (Some(previous), Some(from)) if previous.0 != 0 && previous.1 != 0 && pair.0 != 0 => {
                        rebind = Some((previous.0, from as u32))
                    }
                    _ => {
                        self.answers.generation.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
                        self.answers.changed_untracked();
                    }
                }
            }
            if class_delta_census() && previous.is_some_and(|(identity, _)| identity != pair.0) {
                self.class_delta_census(tree, previous.map_or(0, |(identity, _)| identity));
            }
            current.bound = Some(pair);
            (current.request, current.stamp, rebind)
        };
        if let Some((from_identity, from_stamp)) = rebind {
            if !self.carry_rebind(tree, from_identity, from_stamp, stamp, resolve) {
                self.answers.generation.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
            }
        }
        let queries: Vec<(u128, dm_ir::ResolveQuery)> = self
            .answers
            .resource_queries
            .lock()
            .unwrap_or_else(|error| error.into_inner())
            .iter()
            .map(|(id, query)| (*id, *query))
            .collect();
        for (id, query) in queries {
            let meaning = resolve(&query);
            let value = self.answers.values.intern(id, &query, &meaning);
            let shard = &self.answers.shards[(id as usize) % ANSWER_SHARDS];
            let mut slots = shard.lock().unwrap_or_else(|error| error.into_inner());
            let prior = slots.get(&id).cloned();
            if prior.as_ref().is_some_and(|prior| prior.value.hash != value.hash) {
                self.answers.generation.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
                self.answers.changed(id);
            }
            slots.insert(
                id,
                AnswerSlot::replaced_by(
                    prior,
                    AnswerSlot { request: slot_request(request), stamp, value, born: 0, changed: 0, base: None },
                ),
            );
        }
    }
    /// Reads a stage made outside the table this request (a freshly lowered unit's receipt): each enters the table under
    /// this request's pair with its recorded answer, so a later rebind (`carry_rebind`) proves it like any answer asked
    /// through the table, and a result kept by the generation never rests on a read the table did not see. A held slot of
    /// this pair that gave another value (two resolvers disagreeing) moves the generation. Returns (entered, restamped).
    pub(crate) fn note_reads(
        &self,
        receipt: &dm_session::Receipt<dm_ir::ResolveQuery, dm_ir::ResolvedMeaning, dm_ir::ReadDomain>,
    ) -> (usize, usize) {
        let current = self.answers.current.read().unwrap_or_else(|error| error.into_inner());
        if current.world == 0 || current.tree.is_none() {
            return (0, 0);
        }
        let (stamp, open) = (current.stamp, slot_request(current.request));
        let (mut entered, mut restamped, mut differed) = (0usize, 0usize, 0usize);
        for leaf in receipt.leaves() {
            let proof = self.unit_proofs.leaves.proof(leaf);
            for (read, (id, hash)) in proof.owner.iter().zip(proof.reads.iter()) {
                let shard = &self.answers.shards[(*id as usize) % ANSWER_SHARDS];
                let mut slots = shard.lock().unwrap_or_else(|error| error.into_inner());
                match slots.get_mut(id) {
                    Some(slot) if slot.value.hash == *hash => {
                        if slot.stamp != stamp {
                            slot.stamp = stamp;
                            restamped += 1;
                        }
                    }
                    held => {
                        if held.as_ref().is_some_and(|slot| slot.stamp == stamp) {
                            differed += 1;
                            if differed <= 4 {
                                crate::daemon_eprintln!("native answer note: a read differs from the table: {:?}", read.query);
                            }
                        }
                        let prior = held.map(|slot| slot.clone());
                        let value = self.answers.values.intern(*id, &read.query, &read.answer);
                        if prior.as_ref().is_some_and(|prior| prior.value.hash != value.hash) {
                            self.answers.changed(*id);
                        }
                        if prior.is_some() {
                            differed += usize::from(prior.as_ref().is_some_and(|slot| slot.stamp != stamp));
                        }
                        slots.insert(
                            *id,
                            AnswerSlot::replaced_by(
                                prior,
                                AnswerSlot { request: open, stamp, value, born: 0, changed: 0, base: None },
                            ),
                        );
                        entered += 1;
                        if matches!(read.query.domain(), dm_ir::ReadDomain::ResourceSearch) {
                            drop(slots);
                            self.answers
                                .resource_queries
                                .lock()
                                .unwrap_or_else(|error| error.into_inner())
                                .insert(*id, read.query);
                        }
                    }
                }
            }
        }
        if differed > 0 {
            self.answers.generation.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
        }
        (entered, restamped)
    }
    /// The version of every answer the table holds now: the tree, the answer world and each
    /// resource search's current answer (None when the resolver does not version its answers).
    /// Equal versions at two points mean every answer read in between and still held is equal,
    /// so a stage whose other inputs are equal too may reuse its whole earlier output.
    /// Whether this request's answers are bound to `tree` itself ([`Self::begin_answers`] ran with it): only then may a
    /// stage that resolves through `tree` share the table.
    pub(crate) fn answers_bound_to(&self, tree: &dm_tree::SemanticTree) -> bool {
        let current = self.answers.current.read().unwrap_or_else(|error| error.into_inner());
        current.tree.as_deref().is_some_and(|bound| std::ptr::eq(bound, tree))
    }
    /// The answer generation (see `Answers::generation`), None while no versioned world is bound. A result computed from
    /// answers at generation `g` stands, as far as answers go, at any later point whose generation is still `g`.
    /// Where the answer reader index stands now (after taking the changes made so far).
    pub(crate) fn reader_mark(&self) -> ReaderMark {
        if self.readers.needs_sync(&self.answers) {
            self.readers.sync(&self.answers);
        }
        self.readers.mark()
    }
    /// The lowered units (keys of `note_unit_reads`) a change to an answer their records read reached after `mark`; None
    /// when the index was emptied since.
    pub(crate) fn units_dirty_since(&self, mark: ReaderMark) -> Option<std::collections::HashSet<u128>> {
        if self.readers.needs_sync(&self.answers) {
            self.readers.sync(&self.answers);
        }
        self.readers.units_dirty_since(mark)
    }
    /// Enter the record of the lowered unit `unit` in the reader index: each leaf of its receipt under the answers it read,
    /// after `note_reads` made the table give those answers. A later change to one of them reaches the unit.
    pub(crate) fn note_unit_reads(
        &self,
        unit: u128,
        receipt: &dm_session::Receipt<dm_ir::ResolveQuery, dm_ir::ResolvedMeaning, dm_ir::ReadDomain>,
    ) {
        for leaf in receipt.leaves() {
            let proof = self.unit_proofs.leaves.proof(leaf);
            self.readers.note(
                Arc::as_ptr(leaf) as *const () as usize,
                Box::new(Arc::clone(leaf)),
                proof.reads.iter().map(|(id, _)| *id),
                Some(unit),
                &self.answers,
            );
        }
    }
    /// (leaves the reader index holds, leaves a change reached since the daemon started).
    pub(crate) fn reader_counts(&self) -> (usize, usize) {
        self.readers.counts()
    }
    pub(crate) fn answers_generation(&self) -> Option<(u64, u64)> {
        let current = self.answers.current.read().unwrap_or_else(|error| error.into_inner());
        if current.world == 0 || current.identity() == 0 {
            return None;
        }
        Some((self.id, self.answers.generation.load(std::sync::atomic::Ordering::SeqCst)))
    }
    /// Name the part of this request's answer world that excludes the procedure static inventory.
    pub(crate) fn set_answer_core(&self, core: u128) {
        let mut current = self.answers.current.write().unwrap_or_else(|error| error.into_inner());
        if current.world != 0 && core != 0 {
            current.core = core;
        }
    }
    /// Name the digest of this request's procedure static inventory: a slot proven under a stamp that held the same
    /// digest keeps every `ProcedureStatic` answer (they read nothing else).
    pub(crate) fn set_answer_statics(&self, digest: u128) {
        let mut current = self.answers.current.write().unwrap_or_else(|error| error.into_inner());
        if current.world != 0 && digest != 0 {
            current.statics = digest;
            let stamp = current.stamp as usize;
            current.stamp_statics[stamp] = digest;
        }
    }
    pub(crate) fn answers_version(&self) -> Option<u128> {
        self.answer_facts().map(|facts| facts.version())
    }
    /// What `answers_version` holds besides the tree: the answer world and each resource
    /// search's current answer. Two requests with equal contexts and different trees may still
    /// give every answer the same value; [`Self::prove_against_base`] decides that per answer.
    pub(crate) fn answers_context(&self) -> Option<u128> {
        self.answer_facts().map(|facts| facts.context())
    }
    /// The parts `answers_version` and `answers_context` hash, so an output retained with them can
    /// prove the same thing in another process (see [`AnswerFacts`]). None when the resolver does
    /// not version its answers or no tree is bound.
    pub(crate) fn answer_facts(&self) -> Option<AnswerFacts> {
        let (tree, world, core) = {
            let current = self.answers.current.read().unwrap_or_else(|error| error.into_inner());
            (current.tree.as_ref()?.declaration_identity(), current.world, current.core)
        };
        if world == 0 {
            return None;
        }
        let mut searches: Vec<(u128, dm_ir::ResolveQuery, u128)> = {
            let queries =
                self.answers.resource_queries.lock().unwrap_or_else(|error| error.into_inner());
            queries
                .iter()
                .map(|(id, query)| {
                    let shard = &self.answers.shards[(*id as usize) % ANSWER_SHARDS];
                    let slots = shard.lock().unwrap_or_else(|error| error.into_inner());
                    (*id, *query, slots.get(id).map_or(0, |slot| slot.value.hash))
                })
                .collect()
        };
        searches.sort_unstable_by_key(|(id, _, hash)| (*id, *hash));
        Some(AnswerFacts {
            tree,
            world,
            core,
            searches: searches.into_iter().map(|(_, query, hash)| (query, hash)).collect(),
        })
    }
    /// Prove, in this request, the answers an output restored from storage was built from: the
    /// declarations and the answer world are the stored ones (so every answer they determine is
    /// equal), and each stored resource search still answers as it did. Asking a search holds it
    /// in the table, so the table afterwards holds every search the stored output read.
    pub(crate) fn prove_facts(&self, answers: &RequestAnswers<'_>, facts: &AnswerFacts) -> Result<usize, String> {
        self.prove_facts_except(answers, facts, &|_, _, _| false).map(|changed| changed.held)
    }
    /// As [`Self::prove_facts`], except that a stored resource search may answer differently when `admits(query, recorded
    /// hash, current answer)` holds: those are returned as this request's changed answers (the caller patches what reads
    /// them). Every other search must answer as it did.
    pub(crate) fn prove_facts_except(
        &self,
        answers: &RequestAnswers<'_>,
        facts: &AnswerFacts,
        admits: &dyn Fn(&dm_ir::ResolveQuery, u128, &dm_ir::ResolvedMeaning) -> bool,
    ) -> Result<ChangedAnswers, String> {
        static PROVE: dm_profile::Accumulator = dm_profile::Accumulator::new("query.answer.prove_facts");
        let _timer = PROVE.time();
        {
            let current = self.answers.current.read().unwrap_or_else(|error| error.into_inner());
            if current.tree.as_ref().map(|tree| tree.declaration_identity()) != Some(facts.tree) {
                return Err("the declarations differ from the stored output's".into());
            }
            if current.world == 0 || current.world != facts.world {
                return Err("the answer world differs from the stored output's".into());
            }
        }
        let mut changed = Vec::new();
        let mut differing = 0usize;
        for (query, hash) in &facts.searches {
            if answers.unchanged_hash(query, *hash) {
                continue;
            }
            let meaning = (answers.answer)(query);
            if admits(query, *hash, &meaning) {
                changed.push((*query, *hash, answer_hash(&meaning)));
            } else {
                differing += 1;
            }
        }
        if differing > 0 {
            return Err(format!("{differing} of {} resource searches answer differently", facts.searches.len()));
        }
        Ok(ChangedAnswers { held: facts.searches.len(), changed })
    }
    /// Whether the table still holds the answers marked as `marks`: no later marking and no drop since.
    pub(crate) fn marks_stand(&self, marks: u64) -> bool {
        use std::sync::atomic::Ordering::Relaxed;
        marks != 0
            && self.answers.epoch.load(Relaxed) == marks
            && self.answers.drops.load(Relaxed) == self.answers.marked_drops.load(Relaxed)
    }
    /// Record every held answer as the answer of the output that was just published. Called
    /// once the request's output is the retained one (its tree is the current tree, so each
    /// slot a stage asked holds the value that output was built from). The number returned
    /// goes with that output: a later marking (for another output) retires it.
    pub(crate) fn mark_published(&self) -> u64 {
        use std::sync::atomic::Ordering::Relaxed;
        for shard in self.answers.shards.iter() {
            for slot in shard.lock().unwrap_or_else(|error| error.into_inner()).values_mut() {
                slot.base = Some(Arc::clone(&slot.value));
            }
        }
        self.answers.values.prune();
        self.answers.marked_drops.store(self.answers.drops.load(Relaxed), Relaxed);
        self.answers.epoch.fetch_add(1, Relaxed) + 1
    }
    /// Ask again, under this request's tree, every answer the published output was built from
    /// and compare with the value it had then. This is the per-answer form of "the answers are
    /// the same", independent of which stage asked what this request: every slot marked at
    /// publication is asked, so no unasked answer is assumed equal. `Ok` carries the number of
    /// answers asked; `Err` says why the published output cannot stand on the answers.
    ///
    /// Answers asked for the first time after the mark (no base) cannot have been read by the
    /// published output's units, so they are not compared; a unit that reads them is new and
    /// is lowered by the caller.
    pub(crate) fn prove_against_base(
        &self,
        answers: &RequestAnswers<'_>,
        marks: u64,
        workers: usize,
    ) -> Result<usize, String> {
        static PROVE: dm_profile::Accumulator = dm_profile::Accumulator::new("query.answer.prove_base");
        let _timer = PROVE.time();
        use std::sync::atomic::Ordering::Relaxed;
        if marks == 0 || self.answers.epoch.load(Relaxed) != marks {
            return Err("the published answers were marked for another output".into());
        }
        if self.answers.drops.load(Relaxed) != self.answers.marked_drops.load(Relaxed) {
            return Err("the answer table was dropped since the output was published".into());
        }
        let mut held: Vec<(u128, dm_ir::ResolveQuery, u128)> = Vec::new();
        for shard in self.answers.shards.iter() {
            let slots = shard.lock().unwrap_or_else(|error| error.into_inner());
            held.extend(
                slots
                    .iter()
                    .filter_map(|(id, slot)| slot.base.as_ref().map(|base| (*id, base.query, base.hash))),
            );
        }
        let threads = workers.clamp(1, 16);
        let chunk = held.len().div_ceil(threads).max(1);
        let differing: usize = std::thread::scope(|scope| {
            let handles: Vec<_> = held
                .chunks(chunk)
                .map(|part| {
                    scope.spawn(move || {
                        part.iter().filter(|(id, query, base)| !answers.matches(*id, query, *base)).count()
                    })
                })
                .collect();
            handles.into_iter().map(|handle| handle.join().expect("answer proof worker")).sum()
        });
        if differing > 0 {
            return Err(format!("{differing} of {} published answers changed", held.len()));
        }
        Ok(held.len())
    }
    /// Which answers this request holds with a value different from the one before it: from the
    /// slot this table held, else from the hash a stored unit recorded when a proof asked it
    /// (`matches`). It is the per-slot form of what [`Self::answers_version`] compares as one
    /// hash. Only answers some stage asked are slots, and a proof stops at the first differing
    /// read of a unit, so the set is the changed answers the request's stages met, not every
    /// answer the edit could reach.
    pub(crate) fn answer_diff(&self) -> AnswerDiff {
        static DIFF: dm_profile::Accumulator = dm_profile::Accumulator::new("query.answer.diff");
        let _timer = DIFF.time();
        use std::sync::atomic::Ordering;
        let request = self.answers.current.read().unwrap_or_else(|error| error.into_inner()).request;
        let cleared = self.answers.cleared.load(Ordering::Relaxed) == request;
        let open = slot_request(request);
        let mut diff = AnswerDiff { request, cleared, ..Default::default() };
        for shard in self.answers.shards.iter() {
            let slots = shard.lock().unwrap_or_else(|error| error.into_inner());
            diff.held += slots.len();
            for (id, slot) in slots.iter() {
                if slot.changed == open {
                    diff.changed.push(*id);
                } else if slot.born == open {
                    diff.fresh += 1;
                }
            }
        }
        diff.changed.sort_unstable();
        diff
    }
    /// Answers a stage's resolver disagreed with in verification (see [`RequestAnswers`]).
    pub(crate) fn answer_mismatches(&self) -> usize {
        self.answers.mismatches.load(std::sync::atomic::Ordering::Relaxed)
    }
    /// Open a request without source inputs (fixtures): every answer is proven again.
    #[cfg(test)]
    pub(crate) fn next_request(&self) {
        self.answers.next_request();
    }
    /// This request's answers, resolving through `answer`.
    pub(crate) fn request_answers<'a>(
        &'a self,
        answer: &'a (dyn Fn(&dm_ir::ResolveQuery) -> dm_ir::ResolvedMeaning + Sync),
    ) -> RequestAnswers<'a> {
        RequestAnswers { db: self, answer }
    }
    /// `(resolved, carried, held)` answers of the current request.
    /// This request's resolved and carried answers by query kind, for the detail log.
    pub(crate) fn answer_kind_summary(&self) -> String {
        use std::sync::atomic::Ordering::Relaxed;
        let mut parts = Vec::new();
        for (index, (resolved, carried)) in self.answers.kind_counts.iter().enumerate() {
            let (resolved, carried) = (resolved.load(Relaxed), carried.load(Relaxed));
            if resolved + carried > 0 {
                parts.push(format!("{}={}/{}", QUERY_KINDS[index], resolved, carried));
            }
        }
        parts.join(" ")
    }
    pub(crate) fn answer_counts(&self) -> (usize, usize, usize) {
        use std::sync::atomic::Ordering::Relaxed;
        (
            self.answers.resolved.load(Relaxed),
            self.answers.carried.load(Relaxed),
            self.answers.len(),
        )
    }

    /// Names this database's current request in a leaf verdict (`LeafReads::holds`): the database, then the request. Never 0.
    fn proof_stamp(&self) -> u64 {
        let request = self.answers.current.read().unwrap_or_else(|error| error.into_inner()).request;
        (self.id << TOKEN_REVISION_BITS | (request & ((1 << TOKEN_REVISION_BITS) - 1))).max(1)
    }
    /// A nonzero key of this database and its answer generation (`Answers::generation`), 0 while no versioned world is
    /// bound. Equal keys at two points mean every answer asked at the first gives the same value at the second.
    pub(crate) fn generation_key(&self) -> u64 {
        self.answers_generation()
            .map_or(0, |(id, generation)| xxhash_rust::xxh3::xxh3_64(&[id.to_le_bytes(), generation.to_le_bytes()].concat()).max(1))
    }
    /// The stored units whose every recorded answer equals the current one.
    pub(crate) fn proven_unchanged<T: Send + Sync + 'static>(
        &self,
        stored: Vec<Stored<T>>,
        answers: &RequestAnswers<'_>,
        workers: usize,
    ) -> Vec<Stored<T>> {
        let detail = std::env::var_os("DMB_TIMINGS_DETAIL").is_some_and(|value| value == "1");
        let started = std::time::Instant::now();
        // Each unit's read list, built once per stored value.
        let units: Vec<Arc<UnitReads>> = {
            let mut cache = self.unit_proofs.units.lock().unwrap_or_else(|error| error.into_inner());
            let mut live = std::collections::HashMap::with_capacity(stored.len());
            let units = stored
                .iter()
                .map(|(_, artifact)| {
                    let address = Arc::as_ptr(&artifact.value) as *const () as usize;
                    let unit = cache.remove(&address).unwrap_or_else(|| {
                        let leaves = artifact.reads.leaves().map(|leaf| self.unit_proofs.leaves.proof(leaf)).collect();
                        let owner: Arc<dyn std::any::Any + Send + Sync> = artifact.value.clone();
                        Arc::new(UnitReads { _owner: owner, leaves, held: Default::default() })
                    });
                    live.insert(address, Arc::clone(&unit));
                    unit
                })
                .collect();
            *cache = live;
            units
        };
        self.unit_proofs.leaves.prune();
        let after_units = started.elapsed();
        let threads = workers.clamp(1, 16);
        let chunk = units.len().div_ceil(threads).max(1);
        let stamp = self.proof_stamp();
        // A unit that held under this answer generation holds again without visiting its leaves; the generation is read
        // before the check, so a change any read makes during it leaves the next request a different key.
        let generation = self.generation_key();
        let verify = verify_units();
        let carried = std::sync::atomic::AtomicUsize::new(0);
        let mismatched = std::sync::atomic::AtomicUsize::new(0);
        let verdicts: Vec<bool> = std::thread::scope(|scope| {
            let handles: Vec<_> = units
                .chunks(chunk)
                .map(|part| {
                    let (carried, mismatched) = (&carried, &mismatched);
                    scope.spawn(move || {
                        part.iter()
                            .map(|unit| {
                                use std::sync::atomic::Ordering::Relaxed;
                                if generation != 0 && unit.held.load(Relaxed) == generation {
                                    carried.fetch_add(1, Relaxed);
                                    if verify && !unit.leaves.iter().all(|leaf| leaf.holds(stamp, answers)) {
                                        mismatched.fetch_add(1, Relaxed);
                                    }
                                    return true;
                                }
                                let holds = unit.leaves.iter().all(|leaf| leaf.holds(stamp, answers));
                                unit.held.store(if holds { generation } else { 0 }, Relaxed);
                                holds
                            })
                            .collect::<Vec<_>>()
                    })
                })
                .collect();
            handles
                .into_iter()
                .flat_map(|handle| handle.join().expect("unit proof worker"))
                .collect()
        });
        let (carried, mismatched) = (carried.into_inner(), mismatched.into_inner());
        for note in std::mem::take(&mut *self.answers.mismatch_notes.lock().unwrap_or_else(|error| error.into_inner())) {
            crate::daemon_eprintln!("native answer mismatch: {note}");
        }
        if verify {
            crate::daemon_eprintln!(
                "native unit proof verify: {mismatched} mismatches ({carried} units carried by answer generation)"
            );
            if mismatched > 0 {
                // A carried verdict that the leaves refute: forget every carried verdict so the next request checks all.
                for unit in &units {
                    unit.held.store(0, std::sync::atomic::Ordering::Relaxed);
                }
            }
        }
        let proven: Vec<Stored<T>> = stored
            .into_iter()
            .zip(verdicts)
            .filter_map(|(item, unchanged)| unchanged.then_some(item))
            .collect();
        if detail {
            let check = started.elapsed() - after_units;
            let _census = dm_profile::detail_timer("query.unit_census");
            let (resolved, answers_carried, held) = self.answer_counts();
            if carried < units.len() {
                dm_profile::detail_note(format_args!("detail query answers: {}", self.answer_diff().summary()));
                dm_profile::detail_note(format_args!("detail query kinds (resolved/carried): {}", self.answer_kind_summary()));
                let visits: usize = units.iter().map(|unit| unit.leaves.len()).sum();
                let distinct: std::collections::HashSet<usize> =
                    units.iter().flat_map(|unit| unit.leaves.iter().map(|leaf| Arc::as_ptr(leaf) as usize)).collect();
                dm_profile::detail_note(format_args!("detail query leaves: {visits} unit leaves, {} distinct", distinct.len()));
            } else {
                // No leaf was visited: the answer and leaf census would only repeat the last request's.
                dm_profile::detail_note(format_args!("detail query leaves: every unit carried by answer generation, census skipped"));
            }
            dm_profile::detail_note(format_args!(
                "detail query units: stored={} proven={} carried by generation={carried} answers resolved={} carried={} held={} mismatches={} reads={:.3}s check={:.3}s",
                units.len(),
                proven.len(),
                resolved,
                answers_carried,
                held,
                self.answer_mismatches(),
                after_units.as_secs_f64(),
                check.as_secs_f64(),
            ));
        }
        proven
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use dm_preprocess::regions::prepared_source::PreparedSources;

    #[test]
    fn a_change_reaches_exactly_the_leaves_that_read_it() {
        let answers = Answers::default();
        let readers = AnswerReaders::default();
        let (a, b) = (std::sync::Arc::new(1u8), std::sync::Arc::new(2u8));
        let (at_a, at_b) = (std::sync::Arc::as_ptr(&a) as usize, std::sync::Arc::as_ptr(&b) as usize);
        assert!(!readers.clean(at_a, &answers), "a leaf the index does not hold is proven read by read");
        readers.note(at_a, Box::new(a.clone()), [1u128, 2].into_iter(), None, &answers);
        readers.note(at_b, Box::new(b.clone()), [3u128].into_iter(), Some(7), &answers);
        assert!(readers.clean(at_a, &answers) && readers.clean(at_b, &answers));
        let mark = readers.mark();
        answers.changed(2);
        assert!(!readers.clean(at_a, &answers), "a read changed");
        assert!(readers.clean(at_b, &answers), "no read of this leaf changed");
        assert_eq!(readers.units_dirty_since(mark), Some(Default::default()), "no unit holds the changed leaf");
        readers.note(at_a, Box::new(a.clone()), [1u128, 2].into_iter(), None, &answers);
        assert!(readers.clean(at_a, &answers), "proven again");
        answers.changed(9);
        assert!(readers.clean(at_a, &answers) && readers.clean(at_b, &answers), "an answer nobody read");
        answers.changed(3);
        assert!(!readers.clean(at_b, &answers));
        assert_eq!(readers.units_dirty_since(mark), Some([7u128].into_iter().collect()), "the unit holding the leaf");
        answers.changed_untracked();
        assert!(!readers.clean(at_a, &answers) && !readers.clean(at_b, &answers), "an untracked change empties the index");
        assert_eq!(readers.units_dirty_since(mark), None, "a mark from before an untracked change carries nothing");
    }

    fn sources(files: &[(&str, &str)]) -> PreparedSources {
        PreparedSources::from_prepared(files.iter().map(|(path, text)| {
            (PathBuf::from(path), Arc::new(PreparedSource::new(Arc::from(*text))))
        }))
        .unwrap()
    }

    #[test]
    fn program_is_green_only_when_no_input_changed() {
        let db = QueryDb::default();
        let first = db.revise(&sources(&[("a.dm", "x"), ("b.dm", "y")]), 1).unwrap();
        assert!(!first.green);
        assert_eq!((first.sources, first.changed), (2, 2));
        let same = db.revise(&sources(&[("a.dm", "x"), ("b.dm", "y")]), 1).unwrap();
        assert!(same.green, "{same:?}");
        let edited = db.revise(&sources(&[("a.dm", "x2"), ("b.dm", "y")]), 1).unwrap();
        assert!(!edited.green);
        assert_eq!(edited.changed, 1);
        let removed = db.revise(&sources(&[("a.dm", "x2")]), 1).unwrap();
        assert!(!removed.green);
        assert_eq!(removed.removed, 1);
        let project = db.revise(&sources(&[("a.dm", "x2")]), 2).unwrap();
        assert!(!project.green);
        assert!(db.revise(&sources(&[("a.dm", "x2")]), 2).unwrap().green);
    }

    struct Text(String);
    impl dm_preprocess::SourceProvider for Text {
        fn read(&self, _: &std::path::Path) -> Result<String, String> {
            Ok(self.0.clone())
        }
    }
    fn tree(text: &str) -> Arc<dm_tree::SemanticTree> {
        let engine = crate::runner_host::EnginePayload::capture(
            include_bytes!("../../../fixtures/native_template.bin").to_vec(),
            1,
            true,
            0,
        )
        .unwrap();
        let seed = engine.snapshot.frontend_seed();
        let front = dm_tree::frontend::build_with_config(
            std::path::Path::new("slots.dme"),
            &Text(text.into()),
            &Default::default(),
            dm_tree::frontend::FrontendConfig { workers: 1, engine: Some(&seed), observer: None },
        )
        .unwrap();
        Arc::clone(&front.snapshot.tree)
    }
    fn symbol(text: &str) -> dm_ir::SymbolId {
        dm_ir::SymbolId::of(text)
    }
    /// The queries a unit reading `/datum/a`'s default, its proc and a neighbour would ask.
    fn asked() -> Vec<dm_ir::ResolveQuery> {
        use dm_ir::ResolveQuery as Q;
        let owner = symbol("/datum/a");
        vec![
            Q::Var { owner, name: symbol("charges") },
            Q::Var { owner, name: symbol("label") },
            Q::HasMemberVar { owner, name: symbol("charges") },
            Q::HasMemberProc { owner, name: symbol("run") },
            Q::HasMemberProc { owner, name: symbol("extra") },
            Q::Proc { owner, name: symbol("run"), verb: false },
        ]
    }
    /// Open a request on `text`, ask every query, and return the diff against the request before.
    fn request(db: &QueryDb, text: &str) -> (AnswerDiff, Vec<(u128, u128)>) {
        let tree = tree(text);
        db.next_request();
        db.begin_answers(&tree, None, &|query| dm_ir::Resolver::resolve(tree.as_ref(), *query));
        let resolver = |query: &dm_ir::ResolveQuery| dm_ir::Resolver::resolve(tree.as_ref(), *query);
        let answers = db.request_answers(&resolver);
        let hashes = asked().iter().map(|q| (query_id(q), answers.current(query_id(q), q))).collect();
        (db.answer_diff(), hashes)
    }
    const BASE: &str = "/datum/a
	var/charges = 25
	var/label = \"x\"
/datum/a/proc/run()
	return 1
";

    #[test]
    fn one_edited_default_changes_exactly_one_answer() {
        let db = QueryDb::default();
        let (first, base) = request(&db, BASE);
        assert_eq!((first.changed.len(), first.fresh), (0, asked().len()), "{first:?}");
        let (same, _) = request(&db, BASE);
        assert_eq!(same.changed, Vec::<u128>::new(), "{same:?}");
        assert_eq!(same.fresh, 0);
        let (edited, now) = request(&db, &BASE.replace("= 25", "= 26"));
        let differing: Vec<u128> =
            base.iter().zip(&now).filter(|(a, b)| a.1 != b.1).map(|(a, _)| a.0).collect();
        assert_eq!(edited.changed, differing, "{edited:?}");
        assert_eq!(edited.changed.len(), 1, "{edited:?}");
        assert_eq!(edited.changed[0], query_id(&asked()[0]));
        assert!(!edited.cleared);
    }

    #[test]
    fn an_edited_body_changes_no_declaration_answer() {
        let db = QueryDb::default();
        request(&db, BASE);
        let (edited, _) = request(&db, &BASE.replace("return 1", "return 2"));
        assert_eq!(edited.changed, Vec::<u128>::new(), "{edited:?}");
        assert_eq!(edited.fresh, 0);
    }

    #[test]
    fn an_added_proc_changes_only_the_answers_that_named_it() {
        let db = QueryDb::default();
        request(&db, BASE);
        let (added, _) = request(&db, &format!("{BASE}/datum/a/proc/extra()
	return 3
"));
        assert_eq!(added.changed, vec![query_id(&asked()[4])], "{added:?}");
        assert!(added.summary().contains(": 1 answers changed"), "{}", added.summary());
    }

    #[test]
    fn dropping_the_table_makes_every_answer_fresh() {
        let db = QueryDb::default();
        request(&db, BASE);
        db.answers.next_request();
        db.answers.clear();
        let diff = db.answer_diff();
        assert!(diff.cleared);
        assert_eq!(diff.held, 0);
    }

    #[test]
    fn a_fresh_table_reports_the_answers_that_differ_from_what_units_recorded() {
        // A table that never saw the earlier revision (a proof opens the slots): the recorded
        // hashes of the earlier revision are the only earlier values.
        let (_, recorded) = request(&QueryDb::default(), BASE);
        let db = QueryDb::default();
        let edited = tree(&BASE.replace("= 25", "= 26"));
        db.next_request();
        db.begin_answers(&edited, None, &|query| dm_ir::Resolver::resolve(edited.as_ref(), *query));
        let resolver = |query: &dm_ir::ResolveQuery| dm_ir::Resolver::resolve(edited.as_ref(), *query);
        let answers = db.request_answers(&resolver);
        for (query, (id, hash)) in asked().iter().zip(&recorded) {
            assert_eq!(answers.matches(*id, query, *hash), *id != query_id(&asked()[0]));
        }
        let diff = db.answer_diff();
        assert_eq!(diff.changed, vec![query_id(&asked()[0])], "{diff:?}");
        assert_eq!(diff.fresh, asked().len() - 1);
    }

    /// Open a request on `text` and ask again every answer marked for the output (`marks`).
    fn prove(db: &QueryDb, text: &str, marks: u64) -> Result<usize, String> {
        let tree = tree(text);
        db.next_request();
        db.begin_answers(&tree, None, &|query| dm_ir::Resolver::resolve(tree.as_ref(), *query));
        let resolver = |query: &dm_ir::ResolveQuery| dm_ir::Resolver::resolve(tree.as_ref(), *query);
        db.prove_against_base(&db.request_answers(&resolver), marks, 2)
    }

    #[test]
    fn a_tree_that_differs_but_gives_every_marked_answer_again_is_admitted() {
        let db = QueryDb::default();
        request(&db, BASE);
        let marks = db.mark_published();
        // A body edit, and a proc nothing marked asked about: the declaration identity differs
        // for the second, every marked answer is the same.
        assert_eq!(prove(&db, &BASE.replace("return 1", "return 2"), marks), Ok(asked().len()));
        let unrelated = format!("{BASE}/datum/a/proc/other()
	return 3
");
        assert_ne!(tree(BASE).declaration_identity(), tree(&unrelated).declaration_identity());
        assert_eq!(prove(&db, &unrelated, marks), Ok(asked().len()));
    }

    #[test]
    fn an_edited_default_or_an_added_proc_that_was_asked_about_is_declined() {
        let db = QueryDb::default();
        request(&db, BASE);
        let marks = db.mark_published();
        let default = prove(&db, &BASE.replace("= 25", "= 26"), marks).unwrap_err();
        assert!(default.starts_with("1 of "), "{default}");
        let proc = prove(&db, &format!("{BASE}/datum/a/proc/extra()
	return 3
"), marks).unwrap_err();
        assert!(proc.starts_with("1 of "), "{proc}");
    }

    #[test]
    fn the_proof_asks_answers_no_stage_asked_this_request() {
        // Nothing asks the answers in the proving request except the proof itself: the edited
        // default is still found, because the proof walks the marked table, not the asked set.
        let db = QueryDb::default();
        request(&db, BASE);
        let marks = db.mark_published();
        assert!(prove(&db, &BASE.replace("= 25", "= 27"), marks).is_err());
        assert!(db.answer_diff().changed.contains(&query_id(&asked()[0])));
    }

    #[test]
    fn marks_that_no_longer_describe_the_output_are_declined() {
        let db = QueryDb::default();
        assert!(prove(&db, BASE, 0).is_err(), "nothing marked");
        request(&db, BASE);
        let first = db.mark_published();
        let second = db.mark_published();
        assert!(prove(&db, BASE, first).unwrap_err().contains("another output"));
        assert!(prove(&db, BASE, second).is_ok());
        db.answers.clear();
        assert!(prove(&db, BASE, second).unwrap_err().contains("dropped"));
    }

    /// A request on `text` in answer world `world`, whose resource searches all answer `present`; asks `asked` and `searches`.
    fn open_with_searches(
        db: &QueryDb,
        text: &str,
        world: u128,
        present: bool,
        asked: &[dm_ir::ResolveQuery],
        searches: &[&str],
    ) -> (Arc<dm_tree::SemanticTree>, Box<dyn Fn(&dm_ir::ResolveQuery) -> dm_ir::ResolvedMeaning + Sync>) {
        let tree = tree(text);
        let resolver_tree = Arc::clone(&tree);
        let resolve = move |query: &dm_ir::ResolveQuery| match query {
            dm_ir::ResolveQuery::Resource(_) => dm_ir::ResolvedMeaning::Presence(present),
            other => dm_ir::Resolver::resolve(resolver_tree.as_ref(), *other),
        };
        db.next_request();
        db.begin_answers(&tree, Some(world), &resolve);
        {
            let answers = db.request_answers(&resolve);
            for query in asked {
                answers.current(query_id(query), query);
            }
            for path in searches {
                let query = dm_ir::ResolveQuery::Resource(symbol(path));
                answers.current(query_id(&query), &query);
            }
        }
        (tree, Box::new(resolve))
    }

    /// A carried answer (an absence the change set cannot reach, a global procedure) equals a fresh resolve in every
    /// revision of an edit sequence.
    #[test]
    fn carried_absences_equal_a_fresh_resolve_in_every_revision() {
        let db = QueryDb::default();
        let revisions = [
            BASE.to_string(),
            format!("{BASE}/datum/b\n\tvar/other = 1\n"),
            format!("{BASE}/datum/b\n\tvar/other = 1\n/datum/a/proc/extra()\n\treturn 2\n"),
            format!("{BASE}/datum/b\n\tvar/other = 1\n"),
            BASE.to_string(),
        ];
        for (index, text) in revisions.iter().enumerate() {
            let (_, carried) = request(&db, text);
            let (_, fresh) = request(&QueryDb::default(), text);
            assert_eq!(carried, fresh, "revision {index} answered differently carried than fresh");
        }
        // The edit that adds `extra` flips its absence; the unrelated type leaves it alone.
        let (_, without) = request(&QueryDb::default(), &revisions[1]);
        let (_, with) = request(&QueryDb::default(), &revisions[2]);
        assert_ne!(without[4], with[4]);
        assert_eq!(without[..4], with[..4]);
    }

    #[test]
    fn facts_prove_a_stored_output_in_a_table_that_starts_empty() {
        let searches = ["icons/a.dmi", "icons/b.dmi"];
        // The build the output was retained from: every query asked, two resource searches held.
        let built = QueryDb::default();
        open_with_searches(&built, BASE, 9, true, &asked(), &searches);
        let facts = built.answer_facts().expect("a bound tree and a versioned world");
        assert_eq!(facts.searches.len(), 2);
        assert_eq!(Some(facts.version()), built.answers_version());
        assert_eq!(Some(facts.context()), built.answers_context());
        // A later process asked less before its patch admission: the version differs only by the searches it held.
        let later = QueryDb::default();
        let (_, resolve) = open_with_searches(&later, BASE, 9, true, &asked()[..3], &[]);
        assert_ne!(later.answers_version(), built.answers_version());
        assert_eq!(later.prove_facts(&later.request_answers(&resolve), &facts), Ok(2));
        // Asking the stored searches holds them: the table now describes the same answers as the stored output.
        assert_eq!(later.answers_context(), built.answers_context());
        assert_eq!(later.answer_facts().map(|facts| facts.searches), Some(facts.searches.clone()));
        // A search that answers differently, other declarations and another answer world are each refused.
        let moved = QueryDb::default();
        let (_, resolve) = open_with_searches(&moved, BASE, 9, false, &asked()[..3], &[]);
        let error = moved.prove_facts(&moved.request_answers(&resolve), &facts).unwrap_err();
        assert!(error.starts_with("2 of 2 resource searches"), "{error}");
        let edited = QueryDb::default();
        let (_, resolve) = open_with_searches(&edited, &BASE.replace("= 25", "= 26"), 9, true, &[], &[]);
        assert!(edited.prove_facts(&edited.request_answers(&resolve), &facts).unwrap_err().contains("declarations"));
        let other_world = QueryDb::default();
        let (_, resolve) = open_with_searches(&other_world, BASE, 10, true, &[], &[]);
        assert!(other_world.prove_facts(&other_world.request_answers(&resolve), &facts).unwrap_err().contains("world"));
        // No world, no facts: the table cannot version its answers.
        let unversioned = QueryDb::default();
        let tree = tree(BASE);
        unversioned.next_request();
        unversioned.begin_answers(&tree, None, &|query| dm_ir::Resolver::resolve(tree.as_ref(), *query));
        assert!(unversioned.answer_facts().is_none() && unversioned.answers_version().is_none());
    }

    #[test]
    fn the_answer_generation_stands_exactly_while_no_answer_can_differ() {
        let searches = ["icons/a.dmi"];
        let db = QueryDb::default();
        open_with_searches(&db, BASE, 9, true, &asked(), &searches);
        let first = db.answers_generation().expect("a bound tree and a versioned world");
        // The same declarations and world again, then a body edit: no answer can differ.
        open_with_searches(&db, BASE, 9, true, &asked(), &searches);
        assert_eq!(db.answers_generation(), Some(first));
        open_with_searches(&db, &BASE.replace("return 1", "return 2"), 9, true, &asked(), &searches);
        assert_eq!(db.answers_generation(), Some(first), "a body edit");
        // A declaration edit that an asked answer reads, a declaration change without a classified change set (each tree
        // here is built fresh), a resource search that answers otherwise and a dropped table each move it; asking again
        // under the same pair keeps the new one. Another answer world (a changed startup input) under which every asked
        // answer gives its value again keeps it (`carry_rebind`).
        let mut seen = vec![first];
        let mut moved = |label: &str, generation: Option<(u64, u64)>| {
            let generation = generation.expect("still versioned");
            assert!(!seen.contains(&generation), "{label} moves the answer generation");
            seen.push(generation);
            generation
        };
        open_with_searches(&db, &BASE.replace("= 25", "= 26"), 9, true, &asked(), &searches);
        let declaration = moved("a declaration edit", db.answers_generation());
        open_with_searches(&db, &BASE.replace("= 25", "= 26"), 9, true, &asked(), &searches);
        assert_eq!(db.answers_generation(), Some(declaration), "the same declarations again");
        let layout = format!("{BASE}/datum/a\n\tvar/added = 1\n");
        open_with_searches(&db, &layout, 9, true, &asked(), &searches);
        let added = moved("an added var with no classified change", db.answers_generation());
        open_with_searches(&db, &layout, 10, true, &asked(), &searches);
        assert_eq!(db.answers_generation(), Some(added), "another answer world that answers alike");
        open_with_searches(&db, &layout, 10, false, &asked(), &searches);
        moved("a resource search that answers otherwise", db.answers_generation());
        db.answers.clear();
        moved("a dropped table", db.answers_generation());
        // No versioned world, no generation: nothing may be reused on it.
        let tree = tree(BASE);
        db.next_request();
        db.begin_answers(&tree, None, &|query| dm_ir::Resolver::resolve(tree.as_ref(), *query));
        assert!(db.answers_generation().is_none());
    }

    #[test]
    fn a_published_output_whose_table_was_cleared_is_proven_by_its_facts() {
        let searches = ["icons/a.dmi", "icons/b.dmi"];
        let db = QueryDb::default();
        open_with_searches(&db, BASE, 9, true, &asked(), &searches);
        let facts = db.answer_facts().expect("a bound tree and a versioned world");
        let marks = db.mark_published();
        assert!(db.marks_stand(marks));
        assert!(!db.marks_stand(marks + 1) && !db.marks_stand(0));
        // A define-set switch clears the table: the marks no longer stand and the table holds none of the searches.
        db.answers.clear();
        assert!(!db.marks_stand(marks));
        let (_, resolve) = open_with_searches(&db, BASE, 9, true, &[], &[]);
        assert_eq!(db.answer_facts().map(|now| now.searches.len()), Some(0));
        // The retained output's facts still prove it: same declarations, same world, each search asked again.
        assert_eq!(db.prove_facts(&db.request_answers(&resolve), &facts), Ok(2));
        assert_eq!(db.answer_facts().map(|now| now.searches), Some(facts.searches.clone()));
        // A changed declaration, a changed world and a search that now answers differently decline.
        let edited = QueryDb::default();
        let (_, resolve) = open_with_searches(&edited, &BASE.replace("= 25", "= 26"), 9, true, &[], &[]);
        assert!(edited.prove_facts(&edited.request_answers(&resolve), &facts).unwrap_err().contains("declarations"));
        let world = QueryDb::default();
        let (_, resolve) = open_with_searches(&world, BASE, 10, true, &[], &[]);
        assert!(world.prove_facts(&world.request_answers(&resolve), &facts).unwrap_err().contains("world"));
        let moved = QueryDb::default();
        let (_, resolve) = open_with_searches(&moved, BASE, 9, false, &[], &[]);
        assert!(moved.prove_facts(&moved.request_answers(&resolve), &facts).unwrap_err().contains("resource searches"));
    }

    #[test]
    fn an_answer_first_asked_after_the_mark_is_not_compared() {
        let db = QueryDb::default();
        request(&db, BASE);
        let marks = db.mark_published();
        // A stage asks something new in the next request (a new unit's read): it has no base.
        let tree = tree(BASE);
        db.next_request();
        db.begin_answers(&tree, None, &|query| dm_ir::Resolver::resolve(tree.as_ref(), *query));
        let resolver = |query: &dm_ir::ResolveQuery| dm_ir::Resolver::resolve(tree.as_ref(), *query);
        let answers = db.request_answers(&resolver);
        let novel = dm_ir::ResolveQuery::HasMemberVar { owner: symbol("/datum/a"), name: symbol("novel") };
        answers.current(query_id(&novel), &novel);
        assert_eq!(db.prove_against_base(&answers, marks, 1), Ok(asked().len()));
    }

    #[test]
    fn the_change_log_answers_which_sources_changed_since_a_revision() {
        use dm_preprocess::SourceChanges;
        let db = QueryDb::default();
        db.revise(&sources(&[("a.dm", "x"), ("b.dm", "y")]), 1).unwrap();
        let at_first = db.revision();
        assert!(db.changes_since(at_first).unwrap().is_empty());
        db.revise(&sources(&[("a.dm", "x2"), ("b.dm", "y")]), 1).unwrap();
        let after_a = db.revision();
        db.revise(&sources(&[("a.dm", "x2"), ("b.dm", "y"), ("c.dm", "z")]), 1).unwrap();
        db.revise(&sources(&[("a.dm", "x2"), ("c.dm", "z")]), 1).unwrap();
        let path = |name: &str| PathBuf::from(name);
        let since_first = db.changes_since(at_first).unwrap();
        assert_eq!(
            since_first.iter().cloned().collect::<Vec<_>>(),
            vec![path("a.dm"), path("b.dm"), path("c.dm")]
        );
        let since_a = db.changes_since(after_a).unwrap();
        assert_eq!(
            since_a.iter().cloned().collect::<Vec<_>>(),
            vec![path("b.dm"), path("c.dm")]
        );
        assert!(db.changes_since(db.revision()).unwrap().is_empty());
        // A revision the database never had, one of another database, or one the log no longer reaches.
        assert!(db.changes_since(db.revision() + 1).is_none());
        assert!(QueryDb::default().changes_since(at_first).is_none());
        for step in 0..(CHANGE_LOG + 2) {
            db.revise(&sources(&[("a.dm", &format!("v{step}")), ("c.dm", "z")]), 1).unwrap();
        }
        assert!(db.changes_since(at_first).is_none());
    }
}
