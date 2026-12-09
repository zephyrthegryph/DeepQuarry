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
