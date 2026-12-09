//! The previous request's prepared ABI, returned by pointer when nothing it was proven from moved.
//!
//! Every input of the per-unit ABI admission (`abi_scheduler::admitted`) is one of: the callable ABI roster (its entries'
//! metadata, settings included, and the graph), the semantic tree's structural facts (definition, ancestry), the issued unit
//! index, the engine, the boundaries, the two resource contexts, the lexical flag, the pure-call policy, and the session's
//! answers. The roster is retained by pointer only while the semantic tree is the same `Arc`
//! (`CallableRoster::authenticates_tree`), so an equal roster pointer covers the first two; the answers are covered by the
//! answer reader index's mark (`QueryDb::reader_mark`: no answer the table held changed since every row was proven). When all of them are the ones the last successful preparation
//! ran on, the admission accepts every row as proven and the result is that preparation's units: a body edit that moves no
//! declaration and no answer (lane 15, `doc/incremental_core.md` section 17) reuses them without the 0.6-1.3 s walk over
//! every unit. `DMB_ABI_RETAIN_VERIFY=1` prepares in full anyway and names the first unit that differs.
use super::*;
use observations::Boundary;

/// What the retained units were prepared from.
pub(in crate::driver_facts) struct Key {
    roster: Arc<dm_tree::frontend::CallableAbiRoster>,
    members: Arc<BTreeMap<UnitIdentity, MemberId>>,
    mark: crate::query_db::ReaderMark,
    engine: std::sync::Weak<crate::runner_host::EnginePayload>,
    resource: Option<u128>,
    evaluation_resource: Option<u128>,
    lexical: bool,
    pure_policy: Option<u128>,
}

pub(in crate::driver_facts) struct Retained {
    key: Key,
    boundaries: Vec<(UnitIdentity, Boundary)>,
    units: Arc<crate::driver_facts::PreparedAbiUnits>,
}

/// Whether retention applies: `DMB_ABI_RETAIN=0` turns it off (every request admits per unit).
fn enabled() -> bool {
    static ENABLED: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ENABLED.get_or_init(|| std::env::var_os("DMB_ABI_RETAIN").is_none_or(|value| value != "0"))
}

/// `DMB_ABI_RETAIN_VERIFY=1`: a retained hit is prepared in full as well and compared.
pub(in crate::driver_facts) fn verify() -> bool {
    static VERIFY: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *VERIFY.get_or_init(|| std::env::var_os("DMB_ABI_RETAIN_VERIFY").is_some_and(|value| value == "1"))
}

/// This request's key, under the same conditions the per-unit admission runs (a store with an engine owner and a query
/// database, a resolver that does not observe reads, an issued unit index, a complete ABI roster, a pure-call policy with an
/// identity). `None`: no retention for this request.
#[allow(clippy::too_many_arguments)]
pub(in crate::driver_facts) fn key(
    store: &AbiArtifacts,
    frontend: &ColdFrontend,
    engine: &EngineSnapshot,
    evaluator: &DriverEvaluator<'_>,
    resource: Option<u128>,
    lexical: bool,
    members: Option<&Arc<BTreeMap<UnitIdentity, MemberId>>>,
) -> Option<Key> {
    if !enabled() || evaluator.resolver.observes_reads() {
        return None;
    }
    let engine = store
        .engine_owner
        .as_ref()
        .filter(|owner| std::ptr::eq(&owner.snapshot, engine))?;
    let roster = frontend.callable_abi_roster().ok()??;
    let pure_policy = evaluator.pure_calls.map(|calls| calls.immutable_policy_identity());
    if matches!(pure_policy, Some(None)) {
        return None;
    }
    Some(Key {
        roster: Arc::clone(roster),
        members: Arc::clone(members?),
        mark: store.query_db.as_ref()?.versioned_mark()?,
        engine: Arc::downgrade(engine),
        resource,
        evaluation_resource: evaluator.resource_search_context,
        lexical,
        pure_policy: pure_policy.flatten(),
    })
}

impl Key {
    /// The reason this key differs from the retained one's, or `None` when they are equal.
    fn differs(&self, retained: &Key) -> Option<&'static str> {
        if !Arc::ptr_eq(&self.roster, &retained.roster) {
            return Some("callable roster");
        }
        if !(Arc::ptr_eq(&self.members, &retained.members) || self.members == retained.members) {
            return Some("unit index");
        }
        if self.mark != retained.mark {
            return Some("an answer changed");
        }
        if !observations::same_engine(&self.engine, &retained.engine) {
            return Some("engine");
        }
        if (self.resource, self.evaluation_resource, self.lexical, self.pure_policy)
            != (retained.resource, retained.evaluation_resource, retained.lexical, retained.pure_policy)
        {
            return Some("configuration");
        }
        None
    }
}

fn same_boundaries(retained: &[(UnitIdentity, Boundary)], current: &BTreeMap<UnitIdentity, BoundaryAbi>) -> bool {
    retained.len() == current.len()
        && retained
            .iter()
            .zip(current)
            .all(|((a, boundary), (b, current))| a == b && *boundary == Boundary::capture(Some(current)))
}

/// The retained units for `key`, when they were prepared from exactly these inputs; the reason otherwise (for the log).
pub(in crate::driver_facts) fn lookup(
    store: &AbiArtifacts,
    key: &Key,
    boundaries: &BTreeMap<UnitIdentity, BoundaryAbi>,
    frontend: &ColdFrontend,
) -> Result<Arc<crate::driver_facts::PreparedAbiUnits>, &'static str> {
    let held = store.retained.lock().unwrap_or_else(|error| error.into_inner());
    let retained = held.as_ref().ok_or("nothing retained")?;
    if let Some(reason) = key.differs(&retained.key) {
        return Err(reason);
    }
    if !same_boundaries(&retained.boundaries, boundaries) {
        return Err("boundaries");
    }
    retained
        .units
        .admit(frontend, &key.members)
        .map_err(|_| "units not admitted by the current frontend")?;
    store
        .retained_reused
        .fetch_add(retained.units.entries().len(), std::sync::atomic::Ordering::Relaxed);
    Ok(Arc::clone(&retained.units))
}

/// Keep a successful preparation's units for the next request, when no answer changed while it ran.
pub(in crate::driver_facts) fn remember(
    store: &AbiArtifacts,
    key: Key,
    boundaries: &BTreeMap<UnitIdentity, BoundaryAbi>,
    units: &Arc<crate::driver_facts::PreparedAbiUnits>,
) {
    let now = store.query_db.as_ref().and_then(|db| db.versioned_mark());
    let mut held = store.retained.lock().unwrap_or_else(|error| error.into_inner());
    if now != Some(key.mark) {
        *held = None;
        return;
    }
    *held = Some(Retained {
        key,
        boundaries: boundaries.iter().map(|(id, b)| (*id, Boundary::capture(Some(b)))).collect(),
        units: Arc::clone(units),
    });
}

/// Drop the retained units (pressure release: they hold every unit's ABI).
pub(in crate::driver_facts) fn release(store: &AbiArtifacts) {
    *store.retained.lock().unwrap_or_else(|error| error.into_inner()) = None;
}

/// The first unit where `retained` and a full preparation differ, for `DMB_ABI_RETAIN_VERIFY=1`.
pub(in crate::driver_facts) fn first_difference(
    retained: &crate::driver_facts::PreparedAbiUnits,
    full: &crate::driver_facts::PreparedAbiUnits,
) -> Option<String> {
    let (a, b) = (retained.entries(), full.entries());
    if a.len() != b.len() {
        return Some(format!("unit count {} against {}", a.len(), b.len()));
    }
    if !(Arc::ptr_eq(retained.members(), full.members()) || retained.members() == full.members()) {
        return Some("unit index".into());
    }
    for (ordinal, ((member_a, unit_a), (member_b, unit_b))) in a.iter().zip(b).enumerate() {
        if member_a != member_b {
            return Some(format!("unit {ordinal}: member {member_a:?} against {member_b:?}"));
        }
        let same_abi = match (&unit_a.abi, &unit_b.abi) {
            (Some(x), Some(y)) => Arc::ptr_eq(x, y) || x == y,
            (None, None) => true,
            _ => false,
        };
        if !same_abi {
            return Some(format!("unit {ordinal} (member {member_a:?}): ABI layout"));
        }
        // `ProcedureInputs` has no equality: the same owner, else the same rendering (a verify run only).
        if !(Arc::ptr_eq(&unit_a.inputs, &unit_b.inputs) || format!("{:?}", unit_a.inputs) == format!("{:?}", unit_b.inputs)) {
            return Some(format!("unit {ordinal} (member {member_a:?}): procedure inputs"));
        }
        if unit_a.canonical.is_some() != unit_b.canonical.is_some() {
            return Some(format!("unit {ordinal} (member {member_a:?}): canonical form presence"));
        }
    }
    None
}

/// The rows of the last successful preparation by its roster order, for a request whose roster (or answers) differ
/// (`doc/incremental_core.md` section 23, piece 12). A row's admission read its graph meaning (definition, predecessor,
/// metadata), its owner's ancestry, its boundary, the engine and policies, its predecessor's layout and its semantic
/// leaves. A current entry whose meaning, owner ancestry and boundary are its row's, with the same engine and policies,
/// none of whose leaves an answer change reached since `mark`, is admitted as that row without a store lookup or a
/// validation; the predecessor's layout is the scheduler's dirty propagation, as for every admitted row.
pub(in crate::driver_facts) struct Rows {
    pub(in crate::driver_facts) inputs: Arc<batch::Inputs>,
    pub(in crate::driver_facts) mark: crate::query_db::ReaderMark,
    /// Per ordinal of `inputs.graph`: `None` when the row cannot be taken unasked (a receipt leaf mixing semantic and
    /// producer reads, or a semantic leaf the reader index does not hold clean, so a change might not reach it).
    pub(in crate::driver_facts) rows: Vec<Option<Row>>,
}
#[derive(Clone)]
pub(in crate::driver_facts) struct Row {
    pub(in crate::driver_facts) key: Arc<[u8]>,
    pub(in crate::driver_facts) unit: Arc<UnitArtifact>,
    pub(in crate::driver_facts) reads: dm_session::Receipt<Query, Answer, Domain>,
}

fn unit_identity(identity: dm_ir::ProcedureIdentity) -> UnitIdentity {
    UnitIdentity {
        owner: identity.owner,
        name: identity.name,
        namespace: if identity.verb { Namespace::Verb } else { Namespace::Proc },
        occurrence: identity.occurrence,
    }
}

/// The semantic leaves of `reads`, when every leaf is all semantic or has no semantic read; `None` otherwise.
pub(in crate::driver_facts) fn semantic_leaves(
    reads: &dm_session::Receipt<Query, Answer, Domain>,
) -> Option<Vec<usize>> {
    let mut leaves = Vec::new();
    for leaf in reads.leaves() {
        let semantic = leaf
            .iter()
            .filter(|read| matches!(read.query, Query::Semantic(_)) || matches!(read.domain, Domain::Semantic(_)))
            .count();
        if semantic == 0 {
            continue;
        }
        let all = leaf
            .iter()
            .all(|read| matches!(read.query, Query::Semantic(_)) && matches!(read.domain, Domain::Semantic(_)));
        if !all {
            return None;
        }
        leaves.push(Arc::as_ptr(leaf) as *const () as usize);
    }
    Some(leaves)
}

/// Keep the rows of a successful preparation (`inputs`: what it was prepared from; `mark`: the reader index before its
/// admission ran; `capture`: every unit's admitted artifact and reads). A row taken from the previous rows this request
/// (`from_rows[ordinal]`, its final artifact the same) is kept as it was; any other row is entered only when every
/// semantic leaf of its reads is held clean by the reader index now (the leaves this request proved are entered first).
/// Nothing is kept when an answer changed while the preparation ran.
pub(in crate::driver_facts) fn remember_rows(
    store: &AbiArtifacts,
    inputs: Arc<batch::Inputs>,
    mark: Option<crate::query_db::ReaderMark>,
    capture: &batch::Capture,
    previous: Option<&Arc<Rows>>,
    from_rows: &[Option<usize>],
    prepared: &crate::driver_facts::PreparedAbiUnits,
) {
    let mut held = store.retained_rows.lock().unwrap_or_else(|error| error.into_inner());
    *held = None;
    let Some(db) = store.query_db.as_ref() else { return };
    db.flush_readers();
    let now = db.versioned_mark();
    let Some(mark) = mark.filter(|mark| now == Some(*mark)) else {
        crate::daemon_eprintln!(
            "native ABI rows kept: none (the answer index moved while the preparation ran: {mark:?} then {now:?})"
        );
        return;
    };
    let capture = capture.lock().unwrap_or_else(|error| error.into_inner());
    let entries = inputs.graph.entries();
    let (mut kept, mut entered, mut not_held) = (0usize, 0usize, 0usize);
    let mut rows = Vec::with_capacity(entries.len());
    for (ordinal, meaning) in entries.iter().enumerate() {
        let selected = prepared.selected(ordinal);
        let carried = from_rows
            .get(ordinal)
            .copied()
            .flatten()
            .and_then(|at| previous?.rows.get(at)?.as_ref())
            .filter(|row| selected.is_some_and(|unit| Arc::ptr_eq(unit, &row.unit)));
        if let Some(row) = carried {
            kept += 1;
            rows.push(Some(row.clone()));
            continue;
        }
        let identity = unit_identity(meaning.identity);
        let row = capture.get(&identity).and_then(|(unit, reads)| {
            let leaves = semantic_leaves(reads)?;
            leaves.iter().all(|address| db.leaf_held_clean(*address)).then(|| Row {
                key: observations::locator(identity),
                unit: Arc::clone(unit),
                reads: reads.clone(),
            })
        });
        match row {
            Some(row) => {
                entered += 1;
                rows.push(Some(row));
            }
            None => {
                not_held += 1;
                rows.push(None);
            }
        }
    }
    crate::daemon_eprintln!(
        "native ABI rows kept: {} rows ({kept} carried from the previous rows, {entered} entered, {not_held} not held)",
        rows.len()
    );
    *held = Some(Arc::new(Rows { inputs, mark, rows }));
}
