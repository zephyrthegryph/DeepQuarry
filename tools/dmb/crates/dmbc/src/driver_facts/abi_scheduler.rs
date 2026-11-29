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
    // Rows proved at the answer table's current generation need no answer asked again (`ProvenRows`): only a row whose
    // own unit or receipt is new, or any row after an answer moved, is proved against the table. The generation is read
    // before and after validation; rows are remembered only when no answer moved in between. A proven row is also this
    // request's candidate for its unit (the store holds the same variant: rows recomputed since are forgotten,
    // `forget_recomputed`), so only the other units are looked up in the store.
    let generation = store
        .query_db
        .as_ref()
        .and_then(|db| db.answers_generation())
        .filter(|_| admission.is_some_and(|admission| admission.has_oracle()));
    let proven = {
        let mut held = store.proven.lock().unwrap_or_else(|error| error.into_inner());
        if generation.is_some() && held.generation == generation {
            std::mem::take(&mut held.rows)
        } else {
            *held = Default::default();
            Default::default()
        }
    };
    let identities: Vec<UnitIdentity> = entries.iter().map(|entry| identity(entry.identity)).collect();
    let mut unit_keys: Vec<Arc<[u8]>> = Vec::with_capacity(entries.len());
    let mut candidates: Vec<Option<Candidate>> = Vec::with_capacity(entries.len());
    let mut proven_row = vec![false; entries.len()];
    // The units left to the store, by key.
    let mut wanted: HashMap<Arc<[u8]>, usize> = HashMap::new();
    for (ordinal, unit_identity) in identities.iter().enumerate() {
        match proven.get(unit_identity) {
            Some(row) => {
                unit_keys.push(Arc::clone(&row.key));
                candidates.push(Some(Candidate {
                    unit: Arc::clone(&row.unit),
                    value: row.value.clone(),
                    reads: row.reads.clone(),
                }));
                proven_row[ordinal] = true;
            }
            None => {
                let key = abi_artifacts::observations::locator(*unit_identity);
                wanted.insert(Arc::clone(&key), ordinal);
                unit_keys.push(key);
                candidates.push(None);
            }
        }
    }
    drop(proven);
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
    let proven_hits = std::sync::atomic::AtomicUsize::new(0);
    // Every row takes full, independent validation against the session's current answers.
    // Decline reasons: no candidate, predecessor lookup, predecessor moved,
    // inherited admission, changed receipt read.
    let mut reasons = [0usize; 5];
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
            let proven_admission = admission.filter(|_| proven_row[ordinal]);
            let changed = match proven_admission {
                Some(admission) => {
                    proven_hits.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                    abi_artifacts::admission::changed_after_proof(&candidate.reads, &current, admission)
                }
                None => abi_artifacts::admission::changed(&candidate.reads, &current, admission),
            };
            if changed.is_some() {
                return Err(4);
            }
            Ok(candidate.clone())
    };
    // Run validation on the worker pool, then merge in roster order.
    let parallel: Vec<Result<Candidate, usize>> = entries
        .par_iter()
        .enumerate()
        .map(|(ordinal, entry)| validate_full(ordinal, entry))
        .collect();
    let generation_after = store.query_db.as_ref().and_then(|db| db.answers_generation());
    let mut proved = BTreeMap::new();
    let remember = generation.is_some() && generation_after == generation;
    for (ordinal, valid) in parallel.into_iter().enumerate() {
        match valid {
            Ok(candidate) => {
                if remember {
                    proved.insert(
                        identities[ordinal],
                        abi_artifacts::ProvenRow {
                            key: Arc::clone(&unit_keys[ordinal]),
                            unit: Arc::clone(&candidate.unit),
                            reads: candidate.reads.clone(),
                            value: candidate.value.clone(),
                        },
                    );
                }
                accepted.insert(ordinal, candidate);
            }
            Err(reason) => {
                reasons[reason] += 1;
                dirty.insert(ordinal);
            }
        }
    }
    store
        .proven_reused
        .fetch_add(proven_hits.load(std::sync::atomic::Ordering::Relaxed), std::sync::atomic::Ordering::Relaxed);
    if remember {
        *store.proven.lock().unwrap_or_else(|error| error.into_inner()) =
            abi_artifacts::ProvenRows { generation, rows: proved };
    }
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
        "native ABI schedule: entries={} candidates={} proven_earlier={} accepted={} dirty_roots={} propagated_provisional={} dirty_total={} declines(no_candidate,predecessor_lookup,predecessor_moved,inherited,changed)={:?} collect={collected:.3}s validate={:.3}s total={:.3}s",
        entries.len(),
        candidates.iter().filter(|candidate| candidate.is_some()).count(),
        proven_hits.load(std::sync::atomic::Ordering::Relaxed),
        accepted_now.len(),
        dirty_roots,
        provisional.len(),
        dirty.len(),
        reasons,
        validated - collected,
        started.elapsed().as_secs_f64(),
    );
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
    }
}

/// Forget the proven rows of units the waves recomputed this request: the store now holds their new variant, which is
/// this request's (and the next one's) candidate, not the remembered one.
pub(super) fn forget_recomputed(store: &AbiArtifacts, recomputed: impl IntoIterator<Item = UnitIdentity>) {
    let mut held = store.proven.lock().unwrap_or_else(|error| error.into_inner());
    for unit in recomputed {
        held.rows.remove(&unit);
    }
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
