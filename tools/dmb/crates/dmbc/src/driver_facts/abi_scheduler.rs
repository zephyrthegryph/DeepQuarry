//! Current-request scheduling over actual retained ABI receipts.
use super::*;
use crate::procedure_policy::PreparedAbi;
use abi_artifacts::{
    observations::{Answer, Current, Domain, Inputs, Query},
    Artifact,
};
use dm_session::{ObservedArtifactStorageView, Receipt};
use std::{collections::BTreeSet, sync::Mutex};

#[derive(Clone)]
struct Candidate {
    unit: Arc<abi_artifacts::UnitArtifact>,
    /// The stored variant the unit belongs to, claimed by the session once the scheduler accepts the row (a batch recipe
    /// row has none: recipes only exist in private stores).
    value: Option<Arc<Artifact>>,
    reads: Receipt<Query, Answer, Domain>,
}
/// No verdict survives this request. Missing certificates use ordinary exact
/// replay; local Inputs and the actual current predecessor are never certified
/// by reverse incidence or a semantic-tree identity.
#[allow(clippy::too_many_arguments)]
pub(super) fn admitted(
    store: &AbiArtifacts,
    frontend: &ColdFrontend,
    engine: &EngineSnapshot,
    evaluator: &DriverEvaluator<'_>,
    boundaries: &BTreeMap<UnitIdentity, BoundaryAbi>,
    resource: Option<u128>,
    lexical: bool,
    index: &BTreeMap<UnitIdentity, MemberId>,
    admission: Option<&abi_artifacts::admission::Admission<'_>>,
    batch: Option<&abi_artifacts::batch::Inputs>,
    keys: &Mutex<Vec<Arc<[u8]>>>,
    capture: Option<&abi_artifacts::batch::Capture>,
    rows_allowed: bool,
) -> Admitted {
    let Some(batch) = batch else {
        return Admitted::default();
    };
    let Ok(roster) = frontend.callable_roster() else {
        return Admitted::default();
    };
    let started = std::time::Instant::now();
    let collect_stage = dm_profile::stage("abi.sched.collect");
    let Ok(Some(current_roster)) = frontend.callable_abi_roster() else {
        return Admitted::default();
    };
    let entries = current_roster.entries();
    // A row's semantic leaves are admitted by the shared admission: clean in the answer reader index (no answer they read
    // changed since they were proven) or proven against the table and entered clean.
    let identities: Vec<UnitIdentity> = entries.iter().map(|entry| identity(entry.identity)).collect();
    let mut candidates: Vec<Option<Candidate>> = vec![None; entries.len()];
    // The rows of the last preparation that stand as they are (`retained::Rows`): admitted without a lookup or a
    // validation. Every other row is looked up in the store and validated.
    let retained = rows_retained(store, batch, current_roster.graph(), rows_allowed);
    let mut unit_keys: Vec<Option<Arc<[u8]>>> = vec![None; entries.len()];
    let mut from_rows: Vec<Option<usize>> = vec![None; entries.len()];
    if let Some(retained) = &retained {
        for (ordinal, at) in retained.from_rows.iter().enumerate() {
            if let Some(row) = at.and_then(|at| retained.rows.rows[at].as_ref()) {
                candidates[ordinal] = Some(Candidate { unit: Arc::clone(&row.unit), value: None, reads: row.reads.clone() });
                unit_keys[ordinal] = Some(Arc::clone(&row.key));
                from_rows[ordinal] = *at;
            }
        }
    }
    // The units to look up in the store, by key.
    let mut wanted: HashMap<Arc<[u8]>, usize> = HashMap::new();
    for (ordinal, unit_identity) in identities.iter().enumerate() {
        if from_rows[ordinal].is_some() {
            continue;
        }
        let key = abi_artifacts::observations::locator(*unit_identity);
        wanted.insert(Arc::clone(&key), ordinal);
        unit_keys[ordinal] = Some(key);
    }
    let unit_keys: Vec<Arc<[u8]>> = unit_keys.into_iter().map(|key| key.expect("every ordinal has a key")).collect();
    // The existing batch is a source of candidates, never an admission verdict.
    // Structural roster changes retain exact per-unit receipts on that same owner.
    store
        .store
        .visit_candidates(std::iter::once(abi_artifacts::batch::KEY), |view, _| {
            if let ObservedArtifactStorageView::Entry { value, .. } = view {
                if let Artifact::Batch(recipe) = value.as_ref() {
                    for row in recipe.rows.iter() {
                        let key = abi_artifacts::observations::locator(identity(row.identity));
                        if let Some(&ordinal) = wanted.get(&key) {
                            candidates[ordinal] = Some(Candidate {
                                unit: row.unit.clone(),
                                value: None,
                                reads: row.reads.clone(),
                            });
                            store
                                .batch_rows_selected
                                .fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                        }
                    }
                }
            }
        });
    let mut missing: Vec<(usize, Arc<[u8]>)> = wanted
        .iter()
        .filter(|(_, &ordinal)| candidates[ordinal].is_none())
        .map(|(key, &ordinal)| (ordinal, Arc::clone(key)))
        .collect();
    missing.sort_unstable_by_key(|(ordinal, _)| *ordinal);
    let mut claimed: BTreeSet<Arc<[u8]>> = BTreeSet::new();
    // Snapshot only actual current callable candidates, using the existing exact
    // key bucket index. No other artifact/batch/output owner is cloned or scanned.
    store
        .store
        .visit_candidates(missing.iter().map(|(_, key)| key.as_ref()), |view, held| {
            if let ObservedArtifactStorageView::Entry {
                key,
                reads,
                value,
                ..
            } = view
            {
                let Artifact::Unit(unit) = value.as_ref() else {
                    return;
                };
                let Some(&ordinal) = wanted.get(key) else {
                    return;
                };
                store
                    .candidate_rows_collected
                    .fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                // A private store holds one variant per exact key; a shared core also holds the
                // variants of sibling sessions, and this session's own claim is the better guess.
                // The selection is only a hint: current Inputs and the complete semantic
                // receipt below still authorize reuse; a nonmatching selected variant merely misses.
                if !held && claimed.contains(key) {
                    return;
                }
                if held {
                    claimed.insert(key.clone());
                }
                candidates[ordinal] = Some(Candidate {
                    unit: unit.clone(),
                    value: Some(Arc::clone(value)),
                    reads: reads.clone(),
                });
            }
        });
    let mut layouts = HashMap::new();
    for (entry, candidate) in entries.iter().zip(&candidates) {
        if let Some(candidate) = candidate {
            layouts.insert(entry.member, candidate.unit.abi.clone());
        }
    }

    drop(collect_stage);
    let collected = started.elapsed().as_secs_f64();
    dm_profile::request_mark("abi.sched.collected");
    let validate_stage = dm_profile::stage("abi.sched.validate");
    let inherited = DriverInheritedFacts {
        frontend,
        engine,
        source_layouts: &layouts,
        boundaries,
        unit_members: index,
    };
    let mut accepted = BTreeMap::new();
    let mut dirty = BTreeSet::new();
    let clean_before = store.clean_leaves.load(std::sync::atomic::Ordering::Relaxed);
    // Every row takes full, independent validation against the session's current answers.
    // Decline reasons: no candidate, predecessor lookup, predecessor moved,
    // inherited admission, changed receipt read.
    let mut reasons = [0usize; 5];
    let rows_verify = super::abi_artifacts::retained::verify();
    let validate_full = |ordinal: usize, entry: &dm_tree::frontend::CallableAbiEntry| -> Result<Candidate, usize> {
        let identity = identities[ordinal];
            let Some(candidate) = candidates[ordinal].as_ref() else {
                return Err(0);
            };
            let Ok(predecessor) = inherited.source_predecessor(entry.member) else {
                return Err(1);
            };
            if predecessor != entry.predecessor {
                return Err(2);
            }
            let context = AbiContext {
                identity,
                symbols: evaluator.symbols,
                origin: &frontend.bodies[ordinal].source,
                resolver: evaluator.resolver,
            };
            let structural_stage = dm_profile::stage("abi.sched.structural");
            let structural = abi_artifacts::observations::structural_inputs(frontend, entry.member);
            drop(structural_stage);
            let current = Current {
                inputs: Arc::new(Inputs {
                    definition: structural.as_ref().map(|(definition, _)| *definition),
                    ancestry: structural.map(|(_, ancestry)| ancestry),
                    metadata: entry.metadata.clone(),
                    predecessor: predecessor.and_then(|id| layouts.get(&id).cloned()),
                    engine: batch.engine.clone(),
                    boundary: abi_artifacts::observations::Boundary::capture(
                        boundaries.get(&identity),
                    ),
                    resource,
                    evaluation_resource: evaluator.resource_search_context,
                    lexical,
                    pure_policy: batch.pure_policy,
                }),
                resolver: evaluator.resolver,
            };
            // Unissued, observing or uncovered candidates retain full validation.
            let inherited_stage = dm_profile::stage("abi.sched.inherited");
            if inherited.inherited(&context).is_err() {
                return Err(3);
            }
            drop(inherited_stage);
            let _changed_stage = dm_profile::stage("abi.sched.changed");
            if abi_artifacts::admission::changed(&candidate.reads, &current, admission).is_some() {
                return Err(4);
            }
            Ok(candidate.clone())
    };
    // Run validation on the worker pool, then merge in roster order. A row taken from the retained rows is admitted as it
    // is (`DMB_ABI_RETAIN_VERIFY=1`: validated anyway and compared).
    let parallel: Vec<Option<Result<Candidate, usize>>> = entries
        .par_iter()
        .enumerate()
        .map(|(ordinal, entry)| {
            if from_rows[ordinal].is_some() && !rows_verify {
                return None;
            }
            Some(validate_full(ordinal, entry))
        })
        .collect();
    let mut rows_differ = 0usize;
    for (ordinal, valid) in parallel.into_iter().enumerate() {
        if from_rows[ordinal].is_some() {
            let retained = candidates[ordinal].clone().expect("a retained row is a candidate");
            if let Some(valid) = valid {
                let same = valid.as_ref().is_ok_and(|valid| Arc::ptr_eq(&valid.unit, &retained.unit));
                if !same {
                    rows_differ += 1;
                    if rows_differ <= 5 {
                        crate::daemon_eprintln!(
                            "native ABI rows verify: MISMATCH {:?}: retained unasked, validation says {}",
                            identities[ordinal],
                            match &valid {
                                Ok(_) => "another candidate".to_string(),
                                Err(reason) => format!("decline {reason}"),
                            }
                        );
                    }
                }
            }
            accepted.insert(ordinal, retained);
            continue;
        }
        match valid.expect("every row not retained is validated") {
            Ok(candidate) => {
                accepted.insert(ordinal, candidate);
            }
            Err(reason) => {
                reasons[reason] += 1;
                dirty.insert(ordinal);
            }
        }
    }
    let rows_report = match &retained {
        Some(retained) => {
            let taken = from_rows.iter().filter(|at| at.is_some()).count();
            store.rows_unasked.fetch_add(taken, std::sync::atomic::Ordering::Relaxed);
            let verify = if rows_verify {
                format!(
                    "; verify: {taken} retained rows validated, {rows_differ} differ{}",
                    if rows_differ > 0 { " MISMATCH" } else { "" }
                )
            } else {
                String::new()
            };
            format!(
                "native ABI rows: {taken} of {} retained unasked (previous rows {}; unmatched {}, meaning {}, ancestry {}, boundary {}, reached {}, not held {}; {} leaves reached, {} owners and {} boundaries changed){verify}",
                entries.len(),
                retained.rows.rows.len(),
                retained.counts[0],
                retained.counts[1],
                retained.counts[2],
                retained.counts[3],
                retained.counts[4],
                retained.counts[5],
                retained.reached,
                retained.owners_changed,
                retained.boundaries_changed,
            )
        }
        None => String::new(),
    };
    drop(validate_stage);
    let validated = started.elapsed().as_secs_f64();
    dm_profile::request_mark("abi.sched.validated");
    // Immediate edges retain failure blocking. Formal edges separately carry
    // selected inherited layouts across intervening nonformal overrides.
    let mut formal = vec![Vec::new(); entries.len()];
    for (ordinal, entry) in entries.iter().enumerate() {
        if let Some(parent) = entry.predecessor.and_then(|member| roster.ordinal(member)) {
            formal[parent].push(ordinal);
        }
    }
    let dirty_roots_len = dirty.len();
    let mut pending: Vec<_> = dirty.iter().copied().collect();
    while let Some(ordinal) = pending.pop() {
        for &child in roster
            .dependents(ordinal)
            .iter()
            .chain(formal[ordinal].iter())
        {
            if dirty.insert(child) {
                pending.push(child);
            }
        }
    }
    // Individually valid rows that are dirty only through an ancestor stay
    // provisional: the wave loop accepts one once every direct parent's final
    // ABI equals the candidate layout this row was validated against.
    let tree = &frontend.snapshot.tree;
    let mut provisional = BTreeMap::new();
    let mut accepted_now = BTreeMap::new();
    let dirty_roots = dirty_roots_len;
    for (ordinal, candidate) in accepted {
        if dirty.contains(&ordinal) {
            let member = entries[ordinal].member;
            provisional.insert(
                ordinal,
                Provisional {
                    candidate,
                    identity: identities[ordinal],
                    key: Arc::clone(&unit_keys[ordinal]),
                    parents: [
                        tree.member(member).and_then(|node| node.previous),
                        entries[ordinal].predecessor,
                    ],
                },
            );
        } else {
            accepted_now.insert(ordinal, candidate);
        }
    }
    // Printed by the caller: this runs on a worker of the build's pool, whose output a daemon client never sees.
    let report = format!(
        "native ABI schedule: entries={} candidates={} clean_leaves={} accepted={} dirty_roots={} propagated_provisional={} dirty_total={} declines(no_candidate,predecessor_lookup,predecessor_moved,inherited,changed)={:?} collect={collected:.3}s validate={:.3}s total={:.3}s",
        entries.len(),
        candidates.iter().filter(|candidate| candidate.is_some()).count(),
        store.clean_leaves.load(std::sync::atomic::Ordering::Relaxed) - clean_before,
        accepted_now.len(),
        dirty_roots,
        provisional.len(),
        dirty.len(),
        reasons,
        validated - collected,
        started.elapsed().as_secs_f64(),
    );
    let report = if rows_report.is_empty() { report } else { format!("{report}\n{rows_report}") };
    let accepted = accepted_now
        .into_iter()
        .map(|(ordinal, candidate)| {
            (ordinal, finish(store, keys, capture, identities[ordinal], &unit_keys[ordinal], &candidate))
        })
        .collect();
    Admitted {
        accepted,
        provisional,
        candidate_layouts: layouts,
        report,
        rows: retained.map(|retained| retained.rows),
        from_rows,
    }
}

/// The retained rows that stand for this request (`retained::Rows`), by current ordinal.
struct RowsTaken {
    rows: Arc<abi_artifacts::retained::Rows>,
    /// Per current ordinal: the row it is admitted as, if any.
    from_rows: Vec<Option<usize>>,
    /// Rows not taken: no row of that identity, meaning, ancestry, boundary, a leaf reached, not held.
    counts: [usize; 6],
    reached: usize,
    owners_changed: usize,
    boundaries_changed: usize,
}

/// A previous row is found by an aligned cursor over the previous graph (the identity at the cursor, or within this many
/// rows after it): the rosters are both in declaration order, so no map of identities is built.
const ROW_ALIGN_WINDOW: usize = 256;

/// Which current roster entries the retained rows admit unasked: the same engine and policies as the rows were prepared
/// with, an answer index that can say which leaves a change reached since the rows' mark, and per entry the same graph
/// meaning, owner ancestry and boundary, and no reached semantic leaf. `None`: no row stands (nothing retained, or the
/// request cannot rely on the reader index).
fn rows_retained(
    store: &AbiArtifacts,
    batch: &abi_artifacts::batch::Inputs,
    graph: &Arc<dm_tree::frontend::CallableAbiGraph>,
    allowed: bool,
) -> Option<RowsTaken> {
    if !allowed {
        return None;
    }
    let rows = store.retained_rows.lock().unwrap_or_else(|error| error.into_inner()).clone()?;
    let previous = &rows.inputs;
    if !abi_artifacts::observations::same_engine(&previous.engine, &batch.engine)
        || (previous.resource, previous.evaluation_resource, previous.lexical, previous.pure_policy)
            != (batch.resource, batch.evaluation_resource, batch.lexical, batch.pure_policy)
    {
        return None;
    }
    let reached = store.query_db.as_ref()?.leaves_reached_since(rows.mark)?;
    // Owners whose ancestry differs (both lists are sorted by owner).
    let mut owners_changed: std::collections::HashSet<SymbolId> = std::collections::HashSet::new();
    previous.graph.visit_storage(|_, before| graph.visit_storage(|_, now| {
        let (mut a, mut b) = (before.iter().peekable(), now.iter().peekable());
        loop {
            match (a.peek(), b.peek()) {
                (None, None) => break,
                (Some((owner, _)), None) => {
                    owners_changed.insert(*owner);
                    a.next();
                }
                (None, Some((owner, _))) => {
                    owners_changed.insert(*owner);
                    b.next();
                }
                (Some((x, old)), Some((y, new))) => match x.cmp(y) {
                    std::cmp::Ordering::Less => {
                        owners_changed.insert(*x);
                        a.next();
                    }
                    std::cmp::Ordering::Greater => {
                        owners_changed.insert(*y);
                        b.next();
                    }
                    std::cmp::Ordering::Equal => {
                        if !(Arc::ptr_eq(old, new) || old == new) {
                            owners_changed.insert(*x);
                        }
                        a.next();
                        b.next();
                    }
                },
            }
        }
    }));
    // Units whose boundary differs (both maps are ordered by identity).
    let mut boundaries_changed: std::collections::HashSet<UnitIdentity> = std::collections::HashSet::new();
    {
        let (mut a, mut b) = (previous.boundaries.iter().peekable(), batch.boundaries.iter().peekable());
        loop {
            match (a.peek(), b.peek()) {
                (None, None) => break,
                (Some((id, _)), None) => {
                    boundaries_changed.insert(**id);
                    a.next();
                }
                (None, Some((id, _))) => {
                    boundaries_changed.insert(**id);
                    b.next();
                }
                (Some((x, old)), Some((y, new))) => match x.cmp(y) {
                    std::cmp::Ordering::Less => {
                        boundaries_changed.insert(**x);
                        a.next();
                    }
                    std::cmp::Ordering::Greater => {
                        boundaries_changed.insert(**y);
                        b.next();
                    }
                    std::cmp::Ordering::Equal => {
                        if old != new {
                            boundaries_changed.insert(**x);
                        }
                        a.next();
                        b.next();
                    }
                },
            }
        }
    }
    let before = previous.graph.entries();
    let now = graph.entries();
    let mut from_rows = vec![None; now.len()];
    let mut counts = [0usize; 6];
    let mut cursor = 0usize;
    for (ordinal, meaning) in now.iter().enumerate() {
        let at = before[cursor.min(before.len())..]
            .iter()
            .take(ROW_ALIGN_WINDOW)
            .position(|held| held.identity == meaning.identity)
            .map(|offset| cursor + offset);
        let Some(at) = at else {
            counts[0] += 1;
            continue;
        };
        cursor = at + 1;
        if before[at] != *meaning {
            counts[1] += 1;
            continue;
        }
        if owners_changed.contains(&meaning.identity.owner) {
            counts[2] += 1;
            continue;
        }
        if boundaries_changed.contains(&identity(meaning.identity)) {
            counts[3] += 1;
            continue;
        }
        let Some(row) = rows.rows.get(at).and_then(Option::as_ref) else {
            counts[5] += 1;
            continue;
        };
        if !reached.is_empty() {
            let Some(leaves) = abi_artifacts::retained::semantic_leaves(&row.reads) else {
                counts[5] += 1;
                continue;
            };
            if leaves.iter().any(|address| reached.contains(address)) {
                counts[4] += 1;
                continue;
            }
        }
        from_rows[ordinal] = Some(at);
    }
    Some(RowsTaken {
        reached: reached.len(),
        owners_changed: owners_changed.len(),
        boundaries_changed: boundaries_changed.len(),
        rows,
        from_rows,
        counts,
    })
}

/// Scheduler verdicts for this request (see [`admitted`]).
#[derive(Default)]
pub(super) struct Admitted {
    pub(super) accepted: BTreeMap<usize, crate::procedure_policy::PreparedUnit>,
    pub(super) provisional: BTreeMap<usize, Provisional>,
    /// The retained candidate layout per member that validation compared with.
    pub(super) candidate_layouts: HashMap<MemberId, Arc<PreparedAbi>>,
    /// The schedule's one-line summary, for the caller to print.
    pub(super) report: String,
    /// The retained rows this request took rows from, and per ordinal the row it took (`retained::Rows`).
    pub(super) rows: Option<Arc<abi_artifacts::retained::Rows>>,
    pub(super) from_rows: Vec<Option<usize>>,
}

pub(super) struct Provisional {
    candidate: Candidate,
    identity: UnitIdentity,
    key: Arc<[u8]>,
    /// Immediate (`previous`) and formal predecessor members.
    pub(super) parents: [Option<MemberId>; 2],
}

impl Provisional {
    pub(super) fn accept(
        &self,
        store: &AbiArtifacts,
        keys: &Mutex<Vec<Arc<[u8]>>>,
        capture: Option<&abi_artifacts::batch::Capture>,
    ) -> crate::procedure_policy::PreparedUnit {
        store
            .provisional_reused
            .fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        finish(store, keys, capture, self.identity, &self.key, &self.candidate)
    }
}

fn finish(
    store: &AbiArtifacts,
    keys: &Mutex<Vec<Arc<[u8]>>>,
    capture: Option<&abi_artifacts::batch::Capture>,
    identity: UnitIdentity,
    key: &Arc<[u8]>,
    candidate: &Candidate,
) -> crate::procedure_policy::PreparedUnit {
    let unit = &candidate.unit;
    if let Some(value) = &candidate.value {
        store.store.claim(key, value);
    }
    keys.lock().unwrap_or_else(|e| e.into_inner()).push(Arc::clone(key));
    abi_artifacts::batch::record(capture, identity, unit, &candidate.reads);
    store
        .scheduled_reused
        .fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    store
        .reused
        .fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    crate::procedure_policy::PreparedUnit {
        canonical: unit.canonical.clone(),
        inputs: unit.inputs.clone(),
        abi: Some(unit.abi.clone()),
        executable_body: Vec::new(),
    }
}
fn identity(value: dm_ir::ProcedureIdentity) -> UnitIdentity {
    UnitIdentity {
        owner: value.owner,
        name: value.name,
        namespace: if value.verb {
            Namespace::Verb
        } else {
            Namespace::Proc
        },
        occurrence: value.occurrence,
    }
}

/// Current scheduler admission already closes both immediate failure and formal
/// inherited-layout edges. Seed those exact owners once, leaving only dirty
/// roots for the existing executor; this is not source-only skip authority.
pub(super) struct Seed {
    pub(super) layouts: HashMap<MemberId, Arc<PreparedAbi>>,
    pub(super) remaining: Vec<bool>,
    pub(super) results: Vec<Option<crate::procedure_policy::PreparedUnit>>,
    pub(super) ready: Vec<usize>,
}
pub(super) fn seed(
    frontend: &ColdFrontend,
    roster: &dm_tree::frontend::CallableRoster,
    admitted: BTreeMap<usize, crate::procedure_policy::PreparedUnit>,
) -> Result<Seed, AbiError> {
    let mut seed = Seed {
        layouts: HashMap::new(),
        remaining: vec![true; frontend.bodies.len()],
        results: (0..frontend.bodies.len()).map(|_| None).collect(),
        ready: Vec::new(),
    };
    let mut roots: BTreeSet<_> = roster.ready().iter().copied().collect();
    for (ordinal, mut unit) in admitted {
        let body = frontend
            .bodies
            .get(ordinal)
            .ok_or_else(|| AbiError::invariant("admitted ABI ordinal outside current frontend"))?;
        unit.require_production_abi()?;
        unit.executable_body = Vec::new();
        if unit.canonical.is_none() {
            unit.issue_canonical();
        }
        seed.layouts.insert(
            body.member,
            unit.abi.as_ref().expect("validated production ABI").clone(),
        );
        seed.results[ordinal] = Some(unit);
        seed.remaining[ordinal] = false;
        roots.extend(roster.dependents(ordinal).iter().copied());
    }
    seed.ready = roots
        .into_iter()
        .filter(|ordinal| seed.remaining[*ordinal])
        .collect();
    Ok(seed)
}
