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
        // A new request: every answer is proven again (or carried) before it is used; the leaves the last one proved are
        // entered in the reader index.
        self.next_request();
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
    /// Per stamp, the stamp its slots hold under (parallel to `stamps`; itself when none): a rebind from stamp `s` to `t`
    /// (`QueryDb::carry_rebind`) proves the slots of `s` a change reached and leaves the others as they are, valid under
    /// `t`. Every entry names a stamp whose own entry is itself (`carry_stamp` redirects), so one step finds it.
    carried: Vec<u32>,
    /// The digest this request's answers were given under (`QueryDb::set_answer_statics`).
    statics: u128,
    /// The (declaration identity, world) pair the last [`QueryDb::begin_answers`] bound: a request binding another pair
    /// proves the answers asked under the previous one again (`QueryDb::carry_rebind`).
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
            carried: vec![0],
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
                self.carried.push(self.stamps.len() as u32 - 1);
                (self.stamps.len() - 1) as u32
            }
        };
        // The pair is bound again: its slots hold under it by their own stamp (same declarations, same world), not under
        // the stamp a later rebind carried them to.
        self.carried[self.stamp as usize] = self.stamp;
    }
    /// The stamp the slots of `stamp` hold under.
    fn holds_under(&self, stamp: u32) -> u32 {
        self.carried.get(stamp as usize).copied().unwrap_or(stamp)
    }
    /// The slots of `from` that a rebind did not reach hold under `to` (`QueryDb::carry_rebind`).
    fn carry_stamp(&mut self, from: u32, to: u32) {
        if from == to {
            return;
        }
        for entry in self.carried.iter_mut() {
            if *entry == from {
                *entry = to;
            }
        }
        self.carried[from as usize] = to;
        self.carried[to as usize] = to;
    }
}
struct Answers {
    values: Arc<AnswerValues>,
    shards: Box<[Mutex<std::collections::HashMap<u128, AnswerSlot>>]>,
    /// Per shard of `shards`, the slots by what a declaration change reaches them through (`Reach`).
    reach: Box<[Mutex<Reach>]>,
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
            reach: (0..ANSWER_SHARDS).map(|_| Mutex::new(Default::default())).collect(),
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
            changes: Default::default(),
            pending_changes: Default::default(),
            untracked: Default::default(),
        }
    }
}
/// The slots of one answer shard by what a declaration change reaches them through (`answer_reachable`), so a rebind
/// (`QueryDb::carry_rebind`) visits the slots a change may reach, not every slot: an owner-keyed answer under its owner
/// and its member name, a hierarchy answer under its type, and every value-bearing answer (reached by any change). An id
/// is entered when its slot is created; an id whose slot was dropped stays until the index is rebuilt (`Answers::reach`).
#[derive(Default)]
struct Reach {
    by_owner: std::collections::HashMap<dm_ir::SymbolId, Vec<u128>>,
    by_name: std::collections::HashMap<dm_ir::SymbolId, Vec<u128>>,
    valued: Vec<u128>,
    /// Ids entered (an id entered under both an owner and a name counts once).
    entered: usize,
}
/// The member name a hierarchy answer is reached through: none (`answer_reachable`).
fn no_member() -> dm_ir::SymbolId {
    dm_ir::SymbolId::of("\0dm-query-no-member")
}
/// What a declaration change reaches `query` through (`answer_reachable`): its owner and member name, or None for an
/// answer any change reaches. Resource searches are proven by `begin_answers`, not by a rebind: never entered.
enum ReachKey {
    Owner(dm_ir::SymbolId, dm_ir::SymbolId),
    Valued,
    Resource,
}
fn reach_key(query: &dm_ir::ResolveQuery) -> ReachKey {
    use dm_ir::ResolveQuery as Q;
    if matches!(query.domain(), dm_ir::ReadDomain::ResourceSearch) {
        return ReachKey::Resource;
    }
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
        | Q::DeclarationChain { owner, name, .. } => ReachKey::Owner(owner, name),
        Q::Type(path) | Q::Parent(path) | Q::Ancestry(path) => ReachKey::Owner(path, no_member()),
        Q::GlobalProc(name) => ReachKey::Owner(dm_ir::SymbolId::of("/"), name),
        _ => ReachKey::Valued,
    }
}
impl Reach {
    fn enter(&mut self, id: u128, query: &dm_ir::ResolveQuery) {
        match reach_key(query) {
            ReachKey::Owner(owner, name) => {
                self.by_owner.entry(owner).or_default().push(id);
                if name != no_member() {
                    self.by_name.entry(name).or_default().push(id);
                }
            }
            ReachKey::Valued => self.valued.push(id),
            ReachKey::Resource => return,
        }
        self.entered += 1;
    }
    /// The ids `change` may reach (a superset: `answer_reachable` decides each).
    fn reached(&self, change: &dm_tree::change_set::ChangeSince, tree: &dm_tree::SemanticTree, out: &mut Vec<u128>) {
        out.extend_from_slice(&self.valued);
        if !change.set.hierarchy.is_empty() {
            for (owner, ids) in &self.by_owner {
                if change.owner_name_dirty(tree, *owner, no_member()) {
                    out.extend_from_slice(ids);
                }
            }
        }
        for name in &change.set.names {
            if let Some(ids) = self.by_name.get(name) {
                out.extend_from_slice(ids);
            }
        }
    }
}
impl Answers {
    /// A new slot `id` for `query` is held in shard `shard`: enter it in that shard's reach index.
    fn reach_new(&self, id: u128, query: &dm_ir::ResolveQuery) {
        self.reach[(id as usize) % ANSWER_SHARDS].lock().unwrap_or_else(|error| error.into_inner()).enter(id, query);
    }
    /// Rebuild the reach index from the held slots when it holds twice as many entries as there are slots (ids of
    /// dropped slots accumulate).
    fn reach_compact(&self) {
        for (shard, reach) in self.shards.iter().zip(self.reach.iter()) {
            let slots = shard.lock().unwrap_or_else(|error| error.into_inner());
            let mut reach = reach.lock().unwrap_or_else(|error| error.into_inner());
            if reach.entered > 2 * slots.len().max(1024) {
                let mut fresh = Reach::default();
                for (id, slot) in slots.iter() {
                    fresh.enter(*id, &slot.value.query);
                }
                *reach = fresh;
            }
        }
    }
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
        self.changed_untracked();
        let request = self.current.read().unwrap_or_else(|error| error.into_inner()).request;
        self.cleared.store(request, std::sync::atomic::Ordering::Relaxed);
        self.drops.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        for shard in self.shards.iter() {
            shard.lock().unwrap_or_else(|error| error.into_inner()).clear();
        }
        for reach in self.reach.iter() {
            *reach.lock().unwrap_or_else(|error| error.into_inner()) = Reach::default();
        }
        self.resource_queries.lock().unwrap_or_else(|error| error.into_inner()).clear();
        {
            // No slot names a stamp now: keep only the open request's.
            let mut current = self.current.write().unwrap_or_else(|error| error.into_inner());
            let open = current.stamps[current.stamp as usize];
            let open_statics = current.stamp_statics[current.stamp as usize];
            current.stamps = vec![(0, 0)];
            current.stamp_statics = vec![0];
            current.carried = vec![0];
            if open != (0, 0) {
                current.stamps.push(open);
                current.stamp_statics.push(open_statics);
                current.carried.push(1);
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
/// `DMB_UNITS_VERIFY=1`: a unit proof carried by the reader index (`QueryDb::proven_unchanged`) is checked leaf by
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
            change.owner_name_dirty(tree, path, no_member())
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
                // A slot a rebind carried to this request's stamp (no change reached it): it holds as it is.
                if slot.stamp != current.stamp
                    && current.holds_under(slot.stamp) == current.stamp
                    && !matches!(query.domain(), dm_ir::ReadDomain::ResourceSearch)
                {
                    slot.request = open;
                    slot.stamp = current.stamp;
                    let hash = slot.value.hash;
                    drop(slots);
                    answers.carried.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                    answers.kind_counts[query_kind(query)].1.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                    if verify_answers() {
                        self.verify(query, hash, "carried by the rebind");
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
        let new = shard.lock().unwrap_or_else(|error| error.into_inner()).insert(id, slot).is_none();
        if new {
            answers.reach_new(id, query);
        }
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
    /// Whether the reader index holds the leaf at `address` clean (`dm_session::AnswerOracle::leaf_clean`). Only under
    /// a versioned answer world (`QueryDb::answers_versioned`): changes reach the index when the table proves what it
    /// holds as a request binds its pair (`QueryDb::begin_answers`); before that, or without a world version, nothing has
    /// proven that an answer no reader asks still stands.
    pub(crate) fn leaf_clean(&self, address: usize) -> bool {
        self.db.answers_versioned() && self.db.readers.clean(address, &self.db.answers)
    }
    /// Enter a leaf whose every read the table gave again now in the reader index, under the answers `reads` names
    /// (`dm_session::AnswerOracle::note_leaf_reads`).
    pub(crate) fn note_leaf<'q>(
        &self,
        address: usize,
        keep: Box<dyn dm_session::KeptLeaf>,
        reads: impl Iterator<Item = &'q dm_ir::ResolveQuery>,
    ) {
        self.db.readers.note(address, keep, reads.map(query_id), None, &self.db.answers);
    }
    /// A leaf the index held clean failed its proof in a verify run (`DMB_QUERY_VERIFY=1`).
    pub(crate) fn clean_leaf_differs(&self, address: usize) {
        let differed = self.db.readers.differed.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        if differed < 4 {
            crate::daemon_eprintln!("native answer verify: a clean leaf differs (leaf {address:#x})");
        }
    }
    /// Whether clean leaves are proven anyway and compared (`DMB_QUERY_VERIFY=1`).
    pub(crate) fn verifies(&self) -> bool {
        verify_answers()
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
        RequestAnswers::leaf_clean(self, address)
    }
    fn note_leaf_reads(
        &self,
        address: usize,
        keep: Box<dyn dm_session::KeptLeaf>,
        reads: &mut dyn Iterator<Item = &dm_ir::ResolveQuery>,
    ) {
        self.note_leaf(address, keep, reads);
    }
    fn verify_leaf_proofs(&self) -> bool {
        self.verifies()
    }
    fn proven_leaf_differs(&self, address: usize) {
        self.clean_leaf_differs(address);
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
/// A proven leaf is first queued on its thread's own list and entered in batches (`flush`): many threads prove leaves at
/// once, and entering each read under a shared lock as it is proven made them wait on each other. Every taking of changes
/// (`sync`) enters the queued leaves first, so a change reaches every leaf proven before it; a queued leaf is not yet
/// clean, so until it is entered it is only proven again.
struct AnswerReaders {
    leaves: Vec<Mutex<std::collections::HashMap<usize, ReaderLeaf>>>,
    /// Answer id -> the addresses of the leaves that read it (an address may be stale: marking it is then a no-op).
    readers: Vec<Mutex<std::collections::HashMap<u128, Vec<usize>>>>,
    /// Proven leaves not yet entered, one list per thread slot (`queue_slot`).
    queued: Vec<Mutex<Vec<NotedLeaf>>>,
    /// The `Answers::untracked` count the index follows: the epoch of everything it holds.
    synced: std::sync::atomic::AtomicU64,
    /// Serializes `sync`, `flush` and `prune`.
    serial: Mutex<()>,
    /// Units a change reached, with the change sequence that reached them last (`QueryDb::units_dirty_since`).
    dirty_units: Mutex<std::collections::HashMap<u128, u64>>,
    /// The leaves each batch of changes reached, by change sequence, oldest first (`QueryDb::leaves_reached_since`): a
    /// reader that holds proofs of its own (the ABI rows retained by identity) asks which of its leaves a change reached
    /// after its mark without asking each leaf. Bounded: the older half is dropped past `REACHED_LOG_LIMIT` rows, and a
    /// mark older than what remains is answered `None`.
    reached_log: Mutex<ReachedLog>,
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
#[derive(Default)]
struct ReachedLog {
    rows: std::collections::VecDeque<(u64, usize)>,
    /// Changes up to this sequence may have reached leaves no longer listed.
    floor: u64,
}
const REACHED_LOG_LIMIT: usize = 1 << 20;
struct ReaderLeaf {
    keep: Box<dyn dm_session::KeptLeaf>,
    dirty: bool,
    /// The lowered units whose record holds this leaf (`QueryDb::note_unit_reads`).
    units: Vec<u128>,
}
/// A leaf proven against the table, queued to be entered (`AnswerReaders::note`).
struct NotedLeaf {
    address: usize,
    keep: Box<dyn dm_session::KeptLeaf>,
    reads: Box<[u128]>,
    unit: Option<u128>,
}
const READER_SHARDS: usize = 64;
/// A thread's queue is entered when it holds this many leaves.
const QUEUE_BATCH: usize = 4096;
/// The queue list of the calling thread: threads are numbered as they first note, so up to `READER_SHARDS` threads never
/// share a list.
fn queue_slot() -> usize {
    static NEXT: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
    thread_local! {
        static SLOT: usize = NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed) % READER_SHARDS;
    }
    SLOT.with(|slot| *slot)
}
impl Default for AnswerReaders {
    fn default() -> Self {
        Self {
            leaves: (0..READER_SHARDS).map(|_| Mutex::new(Default::default())).collect(),
            readers: (0..READER_SHARDS).map(|_| Mutex::new(Default::default())).collect(),
            queued: (0..READER_SHARDS).map(|_| Mutex::new(Vec::new())).collect(),
            synced: Default::default(),
            serial: Mutex::new(()),
            dirty_units: Default::default(),
            reached_log: Default::default(),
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
    /// Take the answer changes since the last call: the queued leaves are entered first, then each change's readers
    /// become dirty; an untracked change empties the index (queued leaves included).
    fn sync(&self, answers: &Answers) {
        use std::sync::atomic::Ordering;
        let _serial = self.serial.lock().unwrap_or_else(|error| error.into_inner());
        let untracked = answers.untracked.load(Ordering::SeqCst);
        if self.synced.load(Ordering::SeqCst) != untracked {
            for shard in &self.queued {
                shard.lock().unwrap_or_else(|error| error.into_inner()).clear();
            }
            for shard in &self.leaves {
                shard.lock().unwrap_or_else(|error| error.into_inner()).clear();
            }
            for shard in &self.readers {
                shard.lock().unwrap_or_else(|error| error.into_inner()).clear();
            }
            self.dirty_units.lock().unwrap_or_else(|error| error.into_inner()).clear();
            {
                let mut log = self.reached_log.lock().unwrap_or_else(|error| error.into_inner());
                log.rows.clear();
                log.floor = self.sequence.load(Ordering::SeqCst);
            }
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
        self.enter_queued();
        let changed = std::mem::take(&mut *answers.changes.lock().unwrap_or_else(|error| error.into_inner()));
        let sequence = self.sequence.fetch_add(1, Ordering::SeqCst) + 1;
        let (mut reached, mut units, mut leaves) = (0usize, Vec::new(), Vec::new());
        for id in &changed {
            let Some(addresses) = self.reader_shard(*id).remove(id) else {
                continue;
            };
            for address in addresses {
                if let Some(entry) = self.leaf_shard(address).get_mut(&address) {
                    reached += usize::from(!entry.dirty);
                    entry.dirty = true;
                    units.extend(entry.units.iter().copied());
                    leaves.push(address);
                }
            }
        }
        {
            let mut log = self.reached_log.lock().unwrap_or_else(|error| error.into_inner());
            log.rows.extend(leaves.into_iter().map(|address| (sequence, address)));
            if log.rows.len() > REACHED_LOG_LIMIT {
                let drop = log.rows.len() / 2;
                let floor = log.rows[drop - 1].0;
                log.rows.drain(..drop);
                // Rows of the floor's own sequence that stayed are dropped too: a mark at the floor is answered `None`.
                while log.rows.front().is_some_and(|(sequence, _)| *sequence <= floor) {
                    log.rows.pop_front();
                }
                log.floor = floor;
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
    /// Queue a leaf proven against the table now, with the unit whose record holds it, if any; it is entered clean by the
    /// next `flush` or `sync`, or when its thread's queue is full.
    fn note(
        &self,
        address: usize,
        keep: Box<dyn dm_session::KeptLeaf>,
        reads: impl Iterator<Item = u128>,
        unit: Option<u128>,
        answers: &Answers,
    ) {
        if self.needs_sync(answers) {
            self.sync(answers);
        }
        let slot = queue_slot();
        let full = {
            let mut queue = self.queued[slot].lock().unwrap_or_else(|error| error.into_inner());
            queue.push(NotedLeaf { address, keep, reads: reads.collect(), unit });
            queue.len() >= QUEUE_BATCH
        };
        if full {
            let _serial = self.serial.lock().unwrap_or_else(|error| error.into_inner());
            let batch = std::mem::take(&mut *self.queued[slot].lock().unwrap_or_else(|error| error.into_inner()));
            self.enter(batch);
        }
    }
    /// Enter every queued leaf (a request's end: the next request finds them clean).
    fn flush(&self) {
        let _serial = self.serial.lock().unwrap_or_else(|error| error.into_inner());
        self.enter_queued();
    }
    /// Enter every queued leaf; the caller holds `serial`.
    fn enter_queued(&self) {
        let mut batch = Vec::new();
        for queue in &self.queued {
            batch.append(&mut queue.lock().unwrap_or_else(|error| error.into_inner()));
        }
        if !batch.is_empty() {
            self.enter(batch);
        }
    }
    /// Enter proven leaves clean, each shard locked once per batch; the caller holds `serial`.
    fn enter(&self, batch: Vec<NotedLeaf>) {
        use std::sync::atomic::Ordering;
        let mut by_leaf: Vec<Vec<NotedLeaf>> = (0..READER_SHARDS).map(|_| Vec::new()).collect();
        for noted in batch {
            by_leaf[(noted.address >> 4) % READER_SHARDS].push(noted);
        }
        let mut by_reader: Vec<Vec<(u128, usize)>> = (0..READER_SHARDS).map(|_| Vec::new()).collect();
        let mut added = 0usize;
        for (shard, noted) in self.leaves.iter().zip(by_leaf) {
            if noted.is_empty() {
                continue;
            }
            let mut shard = shard.lock().unwrap_or_else(|error| error.into_inner());
            for NotedLeaf { address, keep, reads, unit } in noted {
                let enter = match shard.get_mut(&address) {
                    // Held and clean: its reads are entered; a unit joins it.
                    Some(entry) if !entry.dirty => {
                        if let Some(unit) = unit.filter(|unit| !entry.units.contains(unit)) {
                            entry.units.push(unit);
                        }
                        false
                    }
                    // A dirty leaf proven again enters its reads again (the change that reached it took that answer's
                    // entries; the duplicates the others gain are dropped by `prune_held`).
                    Some(entry) => {
                        entry.dirty = false;
                        if let Some(unit) = unit.filter(|unit| !entry.units.contains(unit)) {
                            entry.units.push(unit);
                        }
                        true
                    }
                    None => {
                        shard.insert(address, ReaderLeaf { keep, dirty: false, units: unit.into_iter().collect() });
                        added += 1;
                        true
                    }
                };
                if enter {
                    for &id in reads.iter() {
                        by_reader[(id as usize) % READER_SHARDS].push((id, address));
                    }
                }
            }
        }
        for (shard, entries) in self.readers.iter().zip(by_reader) {
            if entries.is_empty() {
                continue;
            }
            let mut shard = shard.lock().unwrap_or_else(|error| error.into_inner());
            for (id, address) in entries {
                shard.entry(id).or_default().push(address);
            }
        }
        if self.held.fetch_add(added, Ordering::Relaxed) + added > 2 * self.kept.load(Ordering::Relaxed) {
            self.prune_held();
        }
    }
    /// Drop the leaves only the index holds, and reader entries naming no held leaf; the caller holds `serial`.
    fn prune_held(&self) {
        use std::sync::atomic::Ordering;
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
        ReaderMark { db: 0, epoch: self.synced.load(Ordering::SeqCst), sequence: self.sequence.load(Ordering::SeqCst) }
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
    /// The leaf addresses a change reached after `mark`; None when the index was emptied since, or the log no longer
    /// reaches back to `mark`. Asking prunes nothing: several readers ask with marks of their own.
    fn leaves_reached_since(&self, mark: ReaderMark) -> Option<std::collections::HashSet<usize>> {
        use std::sync::atomic::Ordering;
        let _serial = self.serial.lock().unwrap_or_else(|error| error.into_inner());
        if self.synced.load(Ordering::SeqCst) != mark.epoch {
            return None;
        }
        let log = self.reached_log.lock().unwrap_or_else(|error| error.into_inner());
        if mark.sequence < log.floor {
            return None;
        }
        let from = log.rows.partition_point(|(sequence, _)| *sequence <= mark.sequence);
        Some(log.rows.range(from..).map(|(_, address)| *address).collect())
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
    /// The database (`QueryDb::id`): a mark names a point of one database's index.
    db: u64,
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
}
/// Derived read lists by leaf address (the held leaf keeps the address from being reused while an entry is alive; entries
/// die with their last unit). Daemon-wide when the daemon runs.
pub(crate) struct LeafProofs {
    shards: [Mutex<std::collections::HashMap<usize, std::sync::Weak<LeafReads>>>; LEAF_SHARDS],
}
/// Leaf proofs are made by every worker noting a fresh session's units at once: sharded by address, and each read list is
/// hashed outside the lock.
const LEAF_SHARDS: usize = 64;
impl Default for LeafProofs {
    fn default() -> Self {
        Self { shards: std::array::from_fn(|_| Default::default()) }
    }
}
impl LeafProofs {
    fn shard(&self, address: usize) -> std::sync::MutexGuard<'_, std::collections::HashMap<usize, std::sync::Weak<LeafReads>>> {
        // Allocations are at least 16-byte aligned: shard on the bits above.
        self.shards[(address >> 4) % LEAF_SHARDS].lock().unwrap_or_else(|error| error.into_inner())
    }
    fn proof(&self, leaf: &ReadLeaf) -> Arc<LeafReads> {
        let address = Arc::as_ptr(leaf) as *const () as usize;
        if let Some(held) = self.shard(address).get(&address).and_then(std::sync::Weak::upgrade) {
            return held;
        }
        let proof = Arc::new(LeafReads {
            owner: Arc::clone(leaf),
            reads: leaf.iter().map(|read| (query_id(&read.query), answer_hash(&read.answer))).collect(),
            verdict: Default::default(),
        });
        let mut leaves = self.shard(address);
        // Another worker may have made the same leaf's proof meanwhile: the first one entered is everyone's.
        if let Some(held) = leaves.get(&address).and_then(std::sync::Weak::upgrade) {
            return held;
        }
        leaves.insert(address, Arc::downgrade(&proof));
        proof
    }
    /// Drop entries whose last unit is gone.
    fn prune(&self) {
        for shard in &self.shards {
            shard.lock().unwrap_or_else(|error| error.into_inner()).retain(|_, proof| proof.strong_count() > 0);
        }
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
    /// every answer asked under the previous pair is proven to give its value again, or reported changed. An owner-keyed
    /// answer the classified change does not reach (`answer_reachable`) is carried as it is; every other one (value-bearing
    /// answers: constants, defaults, global variables, procedure statics; and reached owner-keyed ones) is resolved again
    /// now and compared. Each proven slot takes the new stamp, so the stages carry it without resolving; a differing one is
    /// dropped and reported to the reader index (`Answers::changed`), so the stage that asks it resolves it through its own
    /// resolver. When the tree holds no classified change from the previous declarations, no answer can be named: the
    /// change is untracked (`Answers::changed_untracked`). Resource searches are proven by `begin_answers` itself.
    fn carry_rebind(
        &self,
        tree: &dm_tree::SemanticTree,
        from_identity: u128,
        from_stamp: u32,
        stamp: u32,
        resolve: &(dyn Fn(&dm_ir::ResolveQuery) -> dm_ir::ResolvedMeaning + Sync),
    ) {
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
            crate::daemon_eprintln!("native answer rebind: no classified change from the bound declarations, every reader proves again");
            self.answers.changed_untracked();
            return;
        };
        // Only the slots the change may reach are visited (`Reach`): each one held under the previous pair that the change
        // reaches (`answer_reachable`) is resolved again; every other slot of that pair holds as it is under this request's
        // pair (`AnswerRequest::carry_stamp`, below), without being visited.
        self.answers.reach_compact();
        let holds_under: Vec<u32> =
            self.answers.current.read().unwrap_or_else(|error| error.into_inner()).carried.clone();
        let under_previous = |slot: &AnswerSlot| holds_under.get(slot.stamp as usize).copied().unwrap_or(slot.stamp) == from_stamp;
        let per_shard: Vec<(usize, Vec<(u128, dm_ir::ResolveQuery)>)> = (0..ANSWER_SHARDS)
            .into_par_iter()
            .map(|index| {
                let mut candidates = Vec::new();
                self.answers.reach[index].lock().unwrap_or_else(|error| error.into_inner()).reached(change, tree, &mut candidates);
                candidates.sort_unstable();
                candidates.dedup();
                let slots = self.answers.shards[index].lock().unwrap_or_else(|error| error.into_inner());
                let asked = candidates
                    .iter()
                    .filter_map(|id| {
                        let slot = slots.get(id)?;
                        let query = &slot.value.query;
                        (under_previous(slot)
                            && !matches!(query.domain(), dm_ir::ReadDomain::ResourceSearch)
                            && answer_reachable(change, tree, query))
                        .then_some((*id, *query))
                    })
                    .collect();
                (candidates.len(), asked)
            })
            .collect();
        let visited: usize = per_shard.iter().map(|(visited, _)| visited).sum();
        let asked: Vec<(u128, dm_ir::ResolveQuery)> = per_shard.into_iter().flat_map(|(_, asked)| asked).collect();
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
                // Dropped and reported: its readers are reached, and the stage that asks it next resolves it through its
                // own resolver with no prior to differ from (a held prior would report it a second time, after this
                // request's carry read it).
                slots.remove(&id);
                self.answers.changed(id);
                if differed < 4 {
                    crate::daemon_eprintln!("native answer rebind: differs: {query:?}");
                }
                differed += 1;
            }
        }
        self.answers.current.write().unwrap_or_else(|error| error.into_inner()).carry_stamp(from_stamp, stamp);
        crate::daemon_eprintln!(
            "native answer rebind: visited {visited} of {} held, resolved {} ({equal} equal, {differed} differ, {resolve_seconds:.3}s); the rest carried unvisited; {:.3}s",
            self.answers.len(),
            equal + differed,
            started.elapsed().as_secs_f64()
        );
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
            // Another (declaration identity, world) pair: every answer asked under the previous pair is proven to give its
            // value again or reported changed (`carry_rebind`); without a previous pair to prove from, the change is
            // untracked.
            let mut rebind = None;
            if world == 0 {
                self.answers.changed_untracked();
            } else if current.bound != Some(pair) {
                match (previous, previous_stamp) {
                    (Some(previous), Some(from)) if previous.0 != 0 && previous.1 != 0 && pair.0 != 0 => {
                        rebind = Some((previous.0, from as u32))
                    }
                    _ => {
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
            self.carry_rebind(tree, from_identity, from_stamp, stamp, resolve);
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
    /// through the table, and a result kept by the reader index never rests on a read the table did not see. A held slot
    /// that gave another value is reported changed (`Answers::changed`). Returns (entered, restamped).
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
                        } else {
                            self.answers.reach_new(*id, &read.query);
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
    /// Where the answer reader index stands now (after taking the changes made so far). Equal marks at two points mean no
    /// answer the table held changed in between: a result computed from answers at the first stands, as far as answers go,
    /// at the second.
    pub(crate) fn reader_mark(&self) -> ReaderMark {
        if self.readers.needs_sync(&self.answers) {
            self.readers.sync(&self.answers);
        }
        ReaderMark { db: self.id, ..self.readers.mark() }
    }
    /// [`Self::reader_mark`], None while no versioned world is bound (nothing may be kept on such answers).
    pub(crate) fn versioned_mark(&self) -> Option<ReaderMark> {
        self.answers_versioned().then(|| self.reader_mark())
    }
    /// Whether this request bound a versioned answer world (`begin_answers` with a declaration identity and a world
    /// version): only then has every change to a held answer been reported to the reader index (`carry_rebind`, the
    /// resource searches), so a reader no change reached may stand without asking.
    pub(crate) fn answers_versioned(&self) -> bool {
        let current = self.answers.current.read().unwrap_or_else(|error| error.into_inner());
        current.world != 0 && current.identity() != 0
    }
    /// The lowered units (keys of `note_unit_reads`) a change to an answer their records read reached after `mark`; None
    /// when the index was emptied since.
    pub(crate) fn units_dirty_since(&self, mark: ReaderMark) -> Option<std::collections::HashSet<u128>> {
        if mark.db != self.id || !self.answers_versioned() {
            return None;
        }
        if self.readers.needs_sync(&self.answers) {
            self.readers.sync(&self.answers);
        }
        self.readers.units_dirty_since(mark)
    }
    /// The leaves (by address) a change to an answer they read reached after `mark`; None when the index was emptied or
    /// its log of reached leaves no longer reaches back to `mark` (nothing proven before then may stand unasked).
    pub(crate) fn leaves_reached_since(&self, mark: ReaderMark) -> Option<std::collections::HashSet<usize>> {
        if mark.db != self.id || !self.answers_versioned() {
            return None;
        }
        if self.readers.needs_sync(&self.answers) {
            self.readers.sync(&self.answers);
        }
        self.readers.leaves_reached_since(mark)
    }
    /// Enter every queued proven leaf now (as the end of a request does), so a reader that keeps proofs of its own finds
    /// the leaves its request proved held.
    pub(crate) fn flush_readers(&self) {
        self.readers.flush();
    }
    /// Whether the index holds the leaf at `address` clean (entered, no change reached it since) under a versioned answer
    /// world: a later change to an answer it read reaches it (`leaves_reached_since`).
    pub(crate) fn leaf_held_clean(&self, address: usize) -> bool {
        self.answers_versioned() && self.readers.clean(address, &self.answers)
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
    /// The answer world this request's answers are bound to (`begin_answers`); None when it named none.
    pub(crate) fn answer_world(&self) -> Option<u128> {
        let current = self.answers.current.read().unwrap_or_else(|error| error.into_inner());
        (current.world != 0).then_some(current.world)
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
    /// Open a request (`revise`, or a fixture without source inputs): every answer is proven again, and the leaves the
    /// last request proved are entered in the reader index.
    pub(crate) fn next_request(&self) {
        self.readers.flush();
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
                        Arc::new(UnitReads { _owner: owner, leaves })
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
        // A leaf the reader index holds clean (no change reached it since it was proven) holds again without its reads
        // being asked; any other is proven read by read and, when it holds, entered clean. A unit whose every leaf is
        // clean is carried.
        let verify = verify_units();
        let versioned = self.answers_versioned();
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
                                let mut all_clean = true;
                                let holds = unit.leaves.iter().all(|leaf| {
                                    let address = Arc::as_ptr(&leaf.owner) as *const () as usize;
                                    if versioned && self.readers.clean(address, &self.answers) {
                                        return true;
                                    }
                                    all_clean = false;
                                    let holds = leaf.holds(stamp, answers);
                                    if holds {
                                        self.readers.note(
                                            address,
                                            Box::new(Arc::clone(&leaf.owner)),
                                            leaf.reads.iter().map(|(id, _)| *id),
                                            None,
                                            &self.answers,
                                        );
                                    }
                                    holds
                                });
                                if all_clean {
                                    carried.fetch_add(1, Relaxed);
                                    if verify && !unit.leaves.iter().all(|leaf| leaf.holds(stamp, answers)) {
                                        mismatched.fetch_add(1, Relaxed);
                                    }
                                }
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
                "native unit proof verify: {mismatched} mismatches ({carried} units carried by the reader index)"
            );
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
                dm_profile::detail_note(format_args!("detail query leaves: every unit carried by the reader index, census skipped"));
            }
            dm_profile::detail_note(format_args!(
                "detail query units: stored={} proven={} carried by the reader index={carried} answers resolved={} carried={} held={} mismatches={} reads={:.3}s check={:.3}s",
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
        assert!(!readers.clean(at_a, &answers), "a queued leaf is not clean before it is entered");
        readers.flush();
        assert!(readers.clean(at_a, &answers) && readers.clean(at_b, &answers));
        let mark = readers.mark();
        answers.changed(2);
        assert!(!readers.clean(at_a, &answers), "a read changed");
        assert!(readers.clean(at_b, &answers), "no read of this leaf changed");
        assert_eq!(readers.units_dirty_since(mark), Some(Default::default()), "no unit holds the changed leaf");
        readers.note(at_a, Box::new(a.clone()), [1u128, 2].into_iter(), None, &answers);
        answers.changed(9);
        assert!(readers.clean(at_a, &answers), "proven again: taking a change enters the queued leaves first");
        answers.changed(9);
        assert!(readers.clean(at_a, &answers) && readers.clean(at_b, &answers), "an answer nobody read");
        answers.changed(3);
        assert!(!readers.clean(at_b, &answers));
        assert_eq!(readers.units_dirty_since(mark), Some([7u128].into_iter().collect()), "the unit holding the leaf");
        let c = std::sync::Arc::new(3u8);
        let at_c = std::sync::Arc::as_ptr(&c) as usize;
        readers.note(at_c, Box::new(c.clone()), [5u128].into_iter(), None, &answers);
        answers.changed(5);
        assert!(!readers.clean(at_c, &answers), "a change reaches a leaf proven before it and still queued");
        answers.changed_untracked();
        assert!(!readers.clean(at_a, &answers) && !readers.clean(at_b, &answers), "an untracked change empties the index");
        assert_eq!(readers.units_dirty_since(mark), None, "a mark from before an untracked change carries nothing");
    }

    #[test]
    fn the_leaves_a_change_reached_are_listed_for_every_mark_after_them() {
        let answers = Answers::default();
        let readers = AnswerReaders::default();
        let (a, b) = (std::sync::Arc::new(1u8), std::sync::Arc::new(2u8));
        let (at_a, at_b) = (std::sync::Arc::as_ptr(&a) as usize, std::sync::Arc::as_ptr(&b) as usize);
        readers.note(at_a, Box::new(a.clone()), [1u128].into_iter(), None, &answers);
        readers.note(at_b, Box::new(b.clone()), [2u128].into_iter(), None, &answers);
        readers.flush();
        let first = readers.mark();
        assert_eq!(readers.leaves_reached_since(first), Some(Default::default()));
        answers.changed(1);
        assert!(!readers.clean(at_a, &answers));
        let second = readers.mark();
        answers.changed(2);
        assert!(!readers.clean(at_b, &answers));
        // Asking prunes nothing: two readers with their own marks each see what reached their leaves after it.
        assert_eq!(readers.leaves_reached_since(first), Some([at_a, at_b].into_iter().collect()));
        assert_eq!(readers.leaves_reached_since(second), Some([at_b].into_iter().collect()));
        assert_eq!(readers.leaves_reached_since(first), Some([at_a, at_b].into_iter().collect()));
        assert_eq!(readers.leaves_reached_since(readers.mark()), Some(Default::default()));
        answers.changed_untracked();
        assert!(!readers.clean(at_a, &answers));
        assert_eq!(readers.leaves_reached_since(second), None, "a mark from before an untracked change carries nothing");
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

    /// The slots a rebind did not reach hold under the stamp it carried them to, through any number of rebinds, and a
    /// pair bound again holds its own slots by its own stamp (no cycle).
    #[test]
    fn rebinds_carry_unreached_slots_forward_by_stamp() {
        let mut request = AnswerRequest::default();
        request.bind(None, 1);
        let a = request.stamp;
        request.bind(None, 2);
        let b = request.stamp;
        request.carry_stamp(a, b);
        assert_eq!((request.holds_under(a), request.holds_under(b)), (b, b));
        request.bind(None, 1);
        assert_eq!(request.stamp, a, "a pair bound again takes its stamp");
        assert_eq!(request.holds_under(a), a, "and holds its slots by it");
        request.carry_stamp(b, a);
        assert_eq!((request.holds_under(a), request.holds_under(b)), (a, a));
        request.bind(None, 3);
        let c = request.stamp;
        request.carry_stamp(a, c);
        assert_eq!(
            (request.holds_under(a), request.holds_under(b), request.holds_under(c)),
            (c, c, c),
            "a stamp carried to one that is carried on follows it in one step"
        );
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
    fn the_reader_mark_stands_exactly_while_no_answer_can_differ() {
        let searches = ["icons/a.dmi"];
        let db = QueryDb::default();
        open_with_searches(&db, BASE, 9, true, &asked(), &searches);
        let first = db.versioned_mark().expect("a bound tree and a versioned world");
        // The same declarations and world again, then a body edit: no answer can differ.
        open_with_searches(&db, BASE, 9, true, &asked(), &searches);
        assert_eq!(db.versioned_mark(), Some(first));
        open_with_searches(&db, &BASE.replace("return 1", "return 2"), 9, true, &asked(), &searches);
        assert_eq!(db.versioned_mark(), Some(first), "a body edit");
        // A declaration edit that an asked answer reads, a declaration change without a classified change set (each tree
        // here is built fresh), a resource search that answers otherwise and a dropped table each move it; asking again
        // under the same pair keeps the new one. Another answer world (a changed startup input) under which every asked
        // answer gives its value again keeps it (`carry_rebind`).
        let mut seen = vec![first];
        let mut moved = |label: &str, mark: Option<ReaderMark>| {
            let mark = mark.expect("still versioned");
            assert!(!seen.contains(&mark), "{label} moves the reader mark");
            seen.push(mark);
            mark
        };
        open_with_searches(&db, &BASE.replace("= 25", "= 26"), 9, true, &asked(), &searches);
        let declaration = moved("a declaration edit", db.versioned_mark());
        open_with_searches(&db, &BASE.replace("= 25", "= 26"), 9, true, &asked(), &searches);
        assert_eq!(db.versioned_mark(), Some(declaration), "the same declarations again");
        let layout = format!("{BASE}/datum/a\n\tvar/added = 1\n");
        open_with_searches(&db, &layout, 9, true, &asked(), &searches);
        let added = moved("an added var with no classified change", db.versioned_mark());
        open_with_searches(&db, &layout, 10, true, &asked(), &searches);
        assert_eq!(db.versioned_mark(), Some(added), "another answer world that answers alike");
        open_with_searches(&db, &layout, 10, false, &asked(), &searches);
        moved("a resource search that answers otherwise", db.versioned_mark());
        db.answers.clear();
        moved("a dropped table", db.versioned_mark());
        // No versioned world, no mark: nothing may be reused on it.
        let tree = tree(BASE);
        db.next_request();
        db.begin_answers(&tree, None, &|query| dm_ir::Resolver::resolve(tree.as_ref(), *query));
        assert!(db.versioned_mark().is_none());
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
