//! Lowering by dirty set: the last published request's admitted units, carried while the answer generation holds
//! (tools/dmb/doc/incremental_core.md section 18).
//!
//! A published request leaves, per unit, the record its roster claims. The next request whose answer generation is the
//! same (`QueryDb::generation_key`: every answer asked then gives the same value now) needs no proof of those records'
//! reads: its pending lease takes every published claim in one pass (`claim_all_held_by`, a bit per variant), the
//! candidate roster (a snapshot of every stored variant, its proof and the sharded roster) is not built, and each body
//! asks its carried record only the unit's own local witnesses (the local certificate: body text, ABI, inputs, metadata)
//! before the same rebind the unchanged-local path does. A unit whose witness fails is dirty: it takes the ordinary keyed
//! or lowering path, and the claim the carry made for its old record is released afterwards unless the unit came back to
//! that record. `DMB_LOWERING_VERIFY=1` also builds the candidate roster, admits every carried unit through the
//! unchanged-local path and compares records, contributions and the pending lease's claims.
use super::*;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};

const SHARDS: usize = 16;

/// The units the last published request admitted, by position in its prepared body roster, and the answer generation
/// it read before lowering. A body edit keeps every position; a request whose roster has another length carries nothing.
#[derive(Clone, Default)]
pub(super) struct LoweringCarry {
    generation: u64,
    rows: Vec<Option<(UnitIdentity, Arc<Record>)>>,
}
impl LoweringCarry {
    fn units(&self) -> usize {
        self.rows.iter().filter(|row| row.is_some()).count()
    }
}

/// One request's use of the carry and what it admitted otherwise.
pub(in crate::lowering) struct RequestCarry {
    /// The carry this request reads: present only when its generation is the request's and the pending lease holds
    /// exactly its claims.
    previous: Option<Arc<LoweringCarry>>,
    generation: u64,
    verify: bool,
    /// Units admitted other than by the carry (keyed, unchanged-local or freshly lowered), with the record claimed.
    admitted: Box<[Mutex<Vec<(UnitIdentity, Arc<Record>)>>]>,
    /// Carried rows whose witness failed (or whose position names another unit now), with the record the carry
    /// claimed there.
    replaced: Mutex<Vec<(UnitIdentity, Arc<Record>)>>,
    /// Rows not admitted from the carry, by position: where the next carry takes what they admitted.
    positions: Mutex<Vec<(usize, UnitIdentity)>>,
    /// The carried roster's length.
    roster_len: usize,
    /// Units the previous carry held (the published claims).
    units: usize,
    carried: AtomicUsize,
    mismatches: AtomicUsize,
    /// The lowering stage ran to its end, so what it admitted is the request's whole roster.
    complete: AtomicBool,
}

fn verify_enabled() -> bool {
    static VERIFY: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *VERIFY.get_or_init(|| std::env::var_os("DMB_LOWERING_VERIFY").is_some_and(|value| value == "1"))
}
fn shard_of(identity: &UnitIdentity) -> usize {
    use std::hash::{Hash, Hasher};
    let mut hasher = std::collections::hash_map::DefaultHasher::new();
    (identity.owner, identity.name, identity.occurrence).hash(&mut hasher);
    hasher.finish() as usize % SHARDS
}

impl RequestCarry {
    /// Whether bodies are admitted from the carry (else every unit takes the ordinary path and is recorded).
    pub(in crate::lowering) fn carries(&self) -> bool {
        self.previous.is_some()
    }
    pub(in crate::lowering) fn verifies(&self) -> bool {
        self.verify
    }
    /// A row the carry did not admit: what it admits instead is taken into the next carry at this position.
    pub(in crate::lowering) fn not_carried(&self, position: usize, identity: UnitIdentity) {
        self.positions
            .lock()
            .unwrap_or_else(|error| error.into_inner())
            .push((position, identity));
    }
    fn admitted(&self, identity: UnitIdentity, record: Arc<Record>) {
        self.admitted[shard_of(&identity)]
            .lock()
            .unwrap_or_else(|error| error.into_inner())
            .push((identity, record));
    }
}

impl SessionSymbolicMemo {
    /// Start this request's carry. Called once per lowering stage, before any body is admitted.
    pub(in crate::lowering) fn begin_carry(&self, roster_len: usize) -> Option<Arc<RequestCarry>> {
        let attempt = self.attempt.as_ref()?;
        let owner = self.publication.as_ref()?;
        let db = self.query_db.as_deref()?;
        let timer = dm_profile::detail_timer("lowering.carry.begin");
        let generation = db.generation_key();
        let verify = verify_enabled();
        let held = owner
            .carry
            .lock()
            .unwrap_or_else(|error| error.into_inner())
            .clone();
        let mut reason = "no carry";
        let mut units = 0;
        let previous = held.filter(|carry| {
            if generation == 0 || carry.generation != generation {
                reason = "answer generation changed";
                return false;
            }
            if carry.rows.len() != roster_len {
                reason = "the body roster changed length";
                return false;
            }
            units = carry.units();
            // The pending lease takes every published claim; the carry names each of them, else it is not this roster.
            let claimed = owner
                .publication
                .with_published(|published| {
                    attempt.with_pending(|pending| pending.records.claim_all_held_by(&published.records))
                })
                .flatten();
            if claimed == Some(units) {
                return true;
            }
            reason = "published claims differ from the carry";
            attempt.with_pending(|pending| pending.records.retain_where(|_| false));
            false
        });
        drop(timer);
        if previous.is_some() {
            crate::daemon_eprintln!(
                "native lowering carry: {units} units carried by answer generation{}",
                if verify { " (verify)" } else { "" }
            );
        } else {
            crate::daemon_eprintln!("native lowering carry: none ({reason})");
        }
        let request = Arc::new(RequestCarry {
            previous,
            generation,
            verify,
            admitted: (0..SHARDS).map(|_| Mutex::new(Vec::new())).collect(),
            replaced: Mutex::new(Vec::new()),
            positions: Mutex::new(Vec::new()),
            roster_len,
            units,
            carried: AtomicUsize::new(0),
            mismatches: AtomicUsize::new(0),
            complete: AtomicBool::new(false),
        });
        *self.carry.lock().unwrap_or_else(|error| error.into_inner()) = Some(Arc::clone(&request));
        Some(request)
    }

    /// Record a unit admitted other than by the carry, with the record this request's lease claims for it.
    pub(super) fn note_admitted(&self, identity: UnitIdentity, record: &Arc<Record>) {
        if let Some(carry) = self.carry.lock().unwrap_or_else(|error| error.into_inner()).as_ref() {
            carry.admitted(identity, Arc::clone(record));
        }
    }

    /// The unit from the carry: its record's local witnesses hold for the current body and it rebinds to it.
    #[allow(clippy::too_many_arguments)]
    pub(in crate::lowering) fn carried_unit<R: Resolver>(
        &self,
        carry: &RequestCarry,
        roster: &LocalInputRoster<'_>,
        candidates: Option<&RequestCandidates<'_, '_, R>>,
        policy: u128,
        host: &R,
        frontend: &ColdFrontend,
        row: &PreparedBody<'_>,
        position: usize,
        bodies: &dm_tree::frontend::BodyArena<'_>,
    ) -> Option<CompletedInput> {
        let previous = carry.previous.as_ref()?;
        let identity = row.source().identity;
        let (held, record) = previous.rows.get(position)?.as_ref()?;
        if *held != identity {
            // The position names another unit now: its claim is released unless that unit comes back to it.
            carry
                .replaced
                .lock()
                .unwrap_or_else(|error| error.into_inner())
                .push((*held, Arc::clone(record)));
            return None;
        }
        let input = record
            .local
            .as_ref()
            .and_then(|local| local.holds(roster, row, policy, record))
            .and_then(|prepared| {
                self.rebind_record(record, host, frontend, row.body(), &prepared, bodies, false, false, row)
            });
        let Some(input) = input else {
            carry
                .replaced
                .lock()
                .unwrap_or_else(|error| error.into_inner())
                .push((identity, Arc::clone(record)));
            return None;
        };
        carry.carried.fetch_add(1, Ordering::Relaxed);
        if carry.verify {
            // The walk: the candidate roster's unchanged-local admission of the same body.
            let walked = candidates.and_then(|candidates| {
                self.lookup_unchanged_local(roster, candidates, policy, host, frontend, row, bodies)
            });
            let same = walked.as_ref().is_some_and(|walked| {
                match (walked.verification_prepared(), input.verification_prepared()) {
                    (Some(walked), Some(carried)) => {
                        Arc::ptr_eq(&walked.shared_artifact(), &carried.shared_artifact())
                            && walked.verification_equal(carried)
                    }
                    _ => false,
                }
            });
            if !same {
                let count = carry.mismatches.fetch_add(1, Ordering::Relaxed);
                if count < 20 {
                    let symbols = frontend.snapshot.tree.symbols();
                    crate::daemon_eprintln!(
                        "native lowering carry mismatch: {:?} {:?} occurrence={}: the walk {}",
                        symbols.text(identity.owner),
                        symbols.text(identity.name),
                        identity.occurrence,
                        if walked.is_some() { "admits another contribution" } else { "does not admit it" }
                    );
                }
            }
        }
        Some(input)
    }

    /// End of the lowering stage: release the claims the carry made for rows that did not come back to their record.
    pub(in crate::lowering) fn finish_carry(&self, carry: &RequestCarry) {
        let _timer = dm_profile::detail_timer("lowering.carry.finish");
        let Some(attempt) = self.attempt.as_ref() else {
            return;
        };
        let admitted: BTreeMap<UnitIdentity, Arc<Record>> = carry
            .admitted
            .iter()
            .flat_map(|shard| shard.lock().unwrap_or_else(|error| error.into_inner()).clone())
            .collect();
        let replaced = carry.replaced.lock().unwrap_or_else(|error| error.into_inner()).clone();
        let carried = carry.carried.load(Ordering::Relaxed);
        let mut released = 0usize;
        if carry.previous.is_some() {
            attempt.with_pending(|pending| {
                for (identity, record) in &replaced {
                    if admitted.get(identity).is_some_and(|now| Arc::ptr_eq(now, record)) {
                        continue;
                    }
                    released += usize::from(pending.records.release_claim(record.key.owner(), record));
                }
            });
        }
        if carry.verify && carry.previous.is_some() {
            // Claims: the pending lease holds exactly the next carry's records.
            let expected: Vec<Arc<Record>> =
                self.next_rows(carry, &admitted).into_iter().flatten().map(|(_, record)| record).collect();
            let (claimed, total) = attempt
                .with_pending(|pending| {
                    let claimed = expected
                        .iter()
                        .filter(|record| pending.records.claims(record.key.owner(), record))
                        .count();
                    (claimed, pending.records.claimed())
                })
                .unwrap_or_default();
            let wrong = expected.len() - claimed + total.abs_diff(expected.len());
            crate::daemon_eprintln!(
                "native lowering carry verify: {carried} carried, {} contribution mismatches; claims {claimed}/{} expected held, {total} held{}",
                carry.mismatches.load(Ordering::Relaxed),
                expected.len(),
                if wrong > 0 { " MISMATCH" } else { "" }
            );
        }
        crate::daemon_eprintln!(
            "native lowering carry: {carried} of {} carried, {} dirty, {} admitted otherwise, {released} claims released",
            carry.units,
            replaced.len(),
            admitted.len()
        );
        carry.complete.store(true, Ordering::Release);
    }

    /// The next carry's rows: the previous rows, each row that was not carried replaced by what it admitted.
    fn next_rows(
        &self,
        carry: &RequestCarry,
        admitted: &BTreeMap<UnitIdentity, Arc<Record>>,
    ) -> Vec<Option<(UnitIdentity, Arc<Record>)>> {
        let mut rows = carry
            .previous
            .as_ref()
            .map_or_else(|| vec![None; carry.roster_len], |previous| previous.rows.clone());
        for (position, identity) in carry.positions.lock().unwrap_or_else(|error| error.into_inner()).iter() {
            if let Some(row) = rows.get_mut(*position) {
                *row = admitted.get(identity).map(|record| (*identity, Arc::clone(record)));
            }
        }
        rows
    }

    /// After this request published: its carry becomes the session's. A request that did not finish lowering leaves none.
    pub(super) fn install_carry(&self, published: bool) {
        let Some(owner) = self.publication.as_ref() else {
            return;
        };
        let request = self.carry.lock().unwrap_or_else(|error| error.into_inner()).take();
        if !published {
            return;
        }
        let mut held = owner.carry.lock().unwrap_or_else(|error| error.into_inner());
        let Some(request) = request.filter(|request| request.complete.load(Ordering::Acquire)) else {
            *held = None;
            return;
        };
        let _timer = dm_profile::detail_timer("lowering.carry.install");
        let admitted: BTreeMap<UnitIdentity, Arc<Record>> = request
            .admitted
            .iter()
            .flat_map(|shard| std::mem::take(&mut *shard.lock().unwrap_or_else(|error| error.into_inner())))
            .collect();
        let positions = std::mem::take(&mut *request.positions.lock().unwrap_or_else(|error| error.into_inner()));
        let generation = request.generation;
        let roster_len = request.roster_len;
        // Update the session's carry in place by what changed: drop this request's and the session's reference first.
        let previous = Arc::try_unwrap(request).ok().and_then(|request| request.previous);
        drop(held.take());
        let mut rows = match previous {
            Some(previous) => Arc::try_unwrap(previous).map_or_else(|shared| shared.rows.clone(), |carry| carry.rows),
            None => vec![None; roster_len],
        };
        for (position, identity) in positions {
            if let Some(row) = rows.get_mut(position) {
                *row = admitted.get(&identity).map(|record| (identity, Arc::clone(record)));
            }
        }
        *held = Some(Arc::new(LoweringCarry { generation, rows }));
    }
}
