//! Lowering by dirty set: the last published request's admitted units, carried except the units a change to an answer
//! they read reached (tools/dmb/doc/incremental_core.md sections 18 and 23).
//!
//! A published request leaves, per unit, the record its roster claims, and enters each record in the answer table's
//! reader index (`QueryDb::note_unit_reads`). The next request takes the units a changed answer reached since then
//! (`QueryDb::units_dirty_since`); every other unit needs no proof of its record's reads: its pending lease takes every published claim in one pass (`claim_all_held_by`, a bit per variant), the
//! candidate roster (a snapshot of every stored variant, its proof and the sharded roster) is not built, and each body
//! asks its carried record only the unit's own local witnesses (the local certificate: body text, ABI, inputs, metadata)
//! before the same rebind the unchanged-local path does. A unit whose witness fails is dirty: it takes the ordinary keyed
//! or lowering path, and the claim the carry made for its old record is released afterwards unless the unit came back to
//! that record. `DMB_LOWERING_VERIFY=1` also builds the candidate roster, admits every carried unit through the
//! unchanged-local path and compares records, contributions and the pending lease's claims.
//!
//! The completed units themselves are kept too (section 20, part 1): after publication the session holds the request's
//! per-unit result vector with a certificate per position (unit identity, code identity, body occurrence) and one for the
//! request (the answer index epoch, the prepared ABI units, the callable ABI graph, the semantic tree and the policy, each held
//! by its allocation). The next request with the same request certificate takes the vector as a whole, finds the positions
//! whose certificate differs by one pass of pointer and span comparisons, admits only those, and swaps their results in
//! place: a clean unit is not admitted, rebound or prepared again. `DMB_LOWERING_VERIFY=1` admits every position as well
//! and compares each kept unit with what the walk built.
use super::*;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};

const SHARDS: usize = 16;

/// The units the last published request admitted, by position in its prepared body roster, and where the answer reader
/// index stood when it began lowering (a change after that mark reaches the units that read it). A body edit keeps every
/// position; a roster of another length (a body added or removed) takes each row at its unit's new position
/// (`RequestCarry::aligned`).
#[derive(Clone, Default)]
pub(super) struct LoweringCarry {
    mark: Option<crate::query_db::ReaderMark>,
    rows: Vec<Option<(UnitIdentity, Arc<Record>)>>,
}
impl LoweringCarry {
    fn units(&self) -> usize {
        self.rows.iter().filter(|row| row.is_some()).count()
    }
}

/// What a request's lowering read for all units at once: units kept from it are valid while every part is the same.
#[derive(Clone)]
pub(in crate::lowering) struct UnitsBasis {
    /// The answer index epoch (`RequestCarry::epoch`); the units a change reached are not carried rows.
    epoch: u64,
    policy: u128,
    /// The declarations the units were completed under (a body edit rebuilds the tree's `Arc` but keeps this).
    declarations: u128,
    abi: Arc<crate::driver_facts::PreparedAbiUnits>,
    graph: Option<Arc<dm_tree::frontend::CallableAbiGraph>>,
}
impl UnitsBasis {
    pub(in crate::lowering) fn of(
        epoch: u64,
        policy: u128,
        roster: &LocalInputRoster<'_>,
        frontend: &ColdFrontend,
    ) -> Self {
        Self {
            epoch,
            policy,
            declarations: frontend.snapshot.tree.declaration_identity(),
            abi: Arc::clone(roster.units_owner()),
            graph: roster.graph().cloned(),
        }
    }
    /// Whether units completed under `other` are this request's where their certificate holds; the reason when not. The
    /// answer index epoch and the facts policy decide; a unit a changed answer reached is not a carried row
    /// (`RequestCarry::carries_row`), so it is completed again. The declaration identity, the prepared ABI units and the
    /// graph are only reported: a unit reads the declarations through answers, its body through its certificate (a kept
    /// unit is also checked by position under `DMB_LOWERING_VERIFY=1`).
    fn differs(&self, other: &Self) -> Option<&'static str> {
        if self.epoch != other.epoch {
            return Some("answer index epoch");
        }
        if self.policy != other.policy {
            return Some("facts policy");
        }
        None
    }
    /// Which of the per-request handles were re-issued (diagnostic only).
    fn reissued(&self, other: &Self) -> String {
        let graph = match (&self.graph, &other.graph) {
            (Some(a), Some(b)) => Arc::ptr_eq(a, b),
            (None, None) => true,
            _ => false,
        };
        format!(
            "declarations {}, abi {}, graph {}",
            if self.declarations == other.declarations { "same" } else { "changed" },
            if Arc::ptr_eq(&self.abi, &other.abi) { "same" } else { "re-issued" },
            if graph { "same" } else { "re-issued" }
        )
    }
}

/// What one position's kept unit was completed from: the unit, its code identity (held, so the allocation cannot be
/// reissued) and its body occurrence (every span and origin it binds).
pub(in crate::lowering) struct UnitCert {
    identity: UnitIdentity,
    code: Arc<dm_tree::frontend::BodyCodeIdentity>,
    body: BodyOccurrence,
}
impl UnitCert {
    pub(in crate::lowering) fn of(row: &PreparedBody<'_>) -> Self {
        Self {
            identity: row.source().identity,
            code: Arc::clone(row.code_identity()),
            body: row.body().clone(),
        }
    }
    /// Whether the kept unit is the one `row` would complete: `Holds` as it is; `Moved` when only the body's place
    /// differs (its span start in the expanded text, its declaration occurrence and member ids and its path in the file's
    /// syntax tree, which an earlier edit shifts, or a re-minted code identity over the same text): the unit is the same but for its origin, which the
    /// completion's owner rebases; else `Dirty` with the first field that differs.
    pub(in crate::lowering) fn check(&self, row: &PreparedBody<'_>) -> CertVerdict {
        let body = row.body();
        let length = |span: &dm_syntax::Span| span.end - span.start;
        let code = row.code_identity();
        let same_code = Arc::ptr_eq(&self.code, code)
            || matches!((self.code.held_digest(), code.held_digest()), (Some(a), Some(b)) if a == b);
        let dirty = if self.identity != row.source().identity {
            Some("identity")
        } else if !same_code {
            Some("code")
        } else if length(&self.body.expanded_span) != length(&body.expanded_span) {
            Some("length")
        } else if let Some(field) = place_differs(&self.body.source, &body.source) {
            Some(field)
        } else if self.body.setting_context_origins.len() != body.setting_context_origins.len()
            || !self.body.setting_context_origins.iter().zip(body.setting_context_origins.iter()).all(|(a, b)| same_place(a, b))
        {
            Some("setting origins")
        } else {
            None
        };
        match dirty {
            Some(field) => CertVerdict::Dirty(field),
            None if Arc::ptr_eq(&self.code, code)
                && self.body.source == body.source
                && self.body.setting_context_origins == body.setting_context_origins
                && self.body.expanded_span == body.expanded_span
                && self.body.declaration == body.declaration
                && self.body.member == body.member
                && self.body.ast_path == body.ast_path =>
            {
                CertVerdict::Holds
            }
            None => CertVerdict::Moved,
        }
    }
    /// The kept unit was rebased to `row`'s place (`CertVerdict::Moved`).
    pub(in crate::lowering) fn moved_to(&mut self, row: &PreparedBody<'_>) {
        self.code = Arc::clone(row.code_identity());
        self.body = row.body().clone();
    }
}
/// Whether two source locations name the same place in the same file: the same path, line, span offsets and macro
/// expansions. They may differ only in the include numbering (the span's file id, encounter ordinal, include occurrence
/// and chain), which a file added to or removed from the include order shifts for every later file: such a unit only
/// moved (`CertVerdict::Moved`).
fn same_place(a: &dm_tree::frontend::SourceLocation, b: &dm_tree::frontend::SourceLocation) -> bool {
    place_differs(a, b).is_none()
}
/// The first part of the place that differs (the dirty reason `UnitCert::check` reports).
fn place_differs(a: &dm_tree::frontend::SourceLocation, b: &dm_tree::frontend::SourceLocation) -> Option<&'static str> {
    if a.path != b.path || a.semantic_path != b.semantic_path {
        Some("source path")
    } else if a.line != b.line {
        Some("source line")
    } else if (a.span.start, a.span.end) != (b.span.start, b.span.end) {
        Some("source span")
    } else if a.macro_expansions != b.macro_expansions {
        Some("source macro expansions")
    } else {
        None
    }
}
/// `UnitCert::check`.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(in crate::lowering) enum CertVerdict {
    Holds,
    Moved,
    /// The first certificate field that differs.
    Dirty(&'static str),
}

/// The last published request's completed units, by roster position, with what they were completed from. The vector is
/// the completion's own value type (`CompletedUnit<T>`), boxed so the session need not name it.
pub(super) struct HeldUnits {
    basis: UnitsBasis,
    certs: Vec<UnitCert>,
    units: Box<dyn std::any::Any + Send>,
    /// What the units' consumer derived from the vector's identities (link's unit order and licenses), handed back with
    /// the units while no position names another unit.
    order: Option<Arc<dyn std::any::Any + Send + Sync>>,
}

/// One request's use of the carry and what it admitted otherwise.
pub(in crate::lowering) struct RequestCarry {
    /// The carry this request reads: present only when the answer index kept its entries since the carry's mark and the
    /// pending lease holds exactly its claims.
    previous: Option<Arc<LoweringCarry>>,
    /// Where the answer reader index stood when this request began lowering.
    mark: Option<crate::query_db::ReaderMark>,
    /// Units of the carry a change to an answer their record read reached since the carry's mark (`unit_key`).
    dirty: std::collections::HashSet<u128>,
    /// When the roster changed length: this request's unit at each position, by which the carry's rows (and the kept units)
    /// were moved to their unit's new position.
    aligned: Option<Vec<UnitIdentity>>,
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
    /// The certificates of this request's completed units (all positions) and the basis, once lowering finished; the
    /// units come back after linking (`return_units`), and all three are held together after publication.
    certs: Mutex<Option<(UnitsBasis, Vec<UnitCert>)>>,
    returned: Mutex<Option<(Box<dyn std::any::Any + Send>, Option<Arc<dyn std::any::Any + Send + Sync>>)>>,
}

fn verify_enabled() -> bool {
    static VERIFY: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *VERIFY.get_or_init(|| std::env::var_os("DMB_LOWERING_VERIFY").is_some_and(|value| value == "1"))
}
/// A unit's key in the answer reader index.
fn unit_key(identity: &UnitIdentity) -> u128 {
    let mut hash = xxhash_rust::xxh3::Xxh3::new();
    hash.update(b"dmbc-lowered-unit\0");
    hash.update(&identity.owner.bits().to_le_bytes());
    hash.update(&identity.name.bits().to_le_bytes());
    hash.update(&identity.occurrence.to_le_bytes());
    hash.update(&[u8::from(matches!(identity.namespace, Namespace::Verb))]);
    hash.digest128()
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
    /// The answer index epoch this request read before lowering (0: no index).
    pub(in crate::lowering) fn epoch(&self) -> u64 {
        self.mark.map_or(0, |mark| mark.epoch())
    }
    /// A row the carry did not admit: what it admits instead is taken into the next carry at this position.
    pub(in crate::lowering) fn not_carried(&self, position: usize, identity: UnitIdentity) {
        self.positions
            .lock()
            .unwrap_or_else(|error| error.into_inner())
            .push((position, identity));
    }
    /// Whether the carried row at `position` names this unit (a kept unit is valid only where the carry is).
    pub(in crate::lowering) fn carries_row(&self, position: usize, identity: UnitIdentity) -> bool {
        self.previous
            .as_ref()
            .and_then(|previous| previous.rows.get(position))
            .is_some_and(|row| row.as_ref().is_some_and(|(held, _)| *held == identity))
            && !self.dirty.contains(&unit_key(&identity))
    }
    /// Units kept from the last request count as carried.
    pub(in crate::lowering) fn count_kept(&self, kept: usize) {
        self.carried.fetch_add(kept, Ordering::Relaxed);
    }
    /// This request's completed units' certificates, by position.
    pub(in crate::lowering) fn keep_certs(&self, basis: UnitsBasis, certs: Vec<UnitCert>) {
        *self.certs.lock().unwrap_or_else(|error| error.into_inner()) = Some((basis, certs));
    }
    fn admitted(&self, identity: UnitIdentity, record: Arc<Record>) {
        self.admitted[shard_of(&identity)]
            .lock()
            .unwrap_or_else(|error| error.into_inner())
            .push((identity, record));
    }
}

/// A held unit is found by an aligned cursor over the held positions: the identity at the cursor, or within this many
/// positions after it (both rosters are in declaration order, so a body added or removed shifts the rest by a few).
const ALIGN_WINDOW: usize = 256;

/// Where each of `identities` was held (`held`: the last request's positions, `None` for an empty one), and the held
/// positions no identity takes (units gone). An aligned cursor matches what moved by a few positions; a unit moved farther
/// (an identity unmatched by the cursor that a gone position holds) is matched through a map of the gone positions only,
/// which are few. Positions are matched by identity alone, so the answer is the map a whole-roster lookup gives when
/// identities are unique (a duplicate takes its first position, as the cursor meets it).
fn align_positions(held: &[Option<UnitIdentity>], identities: &[UnitIdentity]) -> (Vec<Option<usize>>, Vec<usize>) {
    let mut from = vec![None; identities.len()];
    let mut taken = vec![false; held.len()];
    let mut cursor = 0usize;
    let mut unmatched = Vec::new();
    for (position, identity) in identities.iter().enumerate() {
        let at = held[cursor.min(held.len())..]
            .iter()
            .take(ALIGN_WINDOW)
            .position(|held| held.as_ref() == Some(identity))
            .map(|offset| cursor + offset);
        match at {
            Some(at) => {
                from[position] = Some(at);
                taken[at] = true;
                cursor = at + 1;
            }
            None => unmatched.push(position),
        }
    }
    if !unmatched.is_empty() {
        let mut gone: std::collections::HashMap<UnitIdentity, usize> = std::collections::HashMap::new();
        for (at, identity) in held.iter().enumerate() {
            if let (false, Some(identity)) = (taken[at], identity) {
                gone.entry(*identity).or_insert(at);
            }
        }
        for position in unmatched {
            if let Some(at) = gone.remove(&identities[position]) {
                from[position] = Some(at);
                taken[at] = true;
            }
        }
    }
    let gone: Vec<usize> = (0..held.len()).filter(|at| !taken[*at] && held[*at].is_some()).collect();
    dm_profile::detail_note(format_args!(
        "detail lowering.align: {} positions, {} held, {} matched, {} gone",
        identities.len(),
        held.len(),
        from.iter().filter(|at| at.is_some()).count(),
        gone.len()
    ));
    (from, gone)
}

impl SessionSymbolicMemo {
    /// Start this request's carry. Called once per lowering stage, before any body is admitted.
    pub(in crate::lowering) fn begin_carry(
        &self,
        roster_len: usize,
        identities: &dyn Fn() -> Vec<UnitIdentity>,
    ) -> Option<Arc<RequestCarry>> {
        let attempt = self.attempt.as_ref()?;
        let owner = self.publication.as_ref()?;
        let db = self.query_db.as_deref()?;
        let timer = dm_profile::detail_timer("lowering.carry.begin");
        let mark = db.reader_mark();
        let verify = verify_enabled();
        let held = owner
            .carry
            .lock()
            .unwrap_or_else(|error| error.into_inner())
            .clone();
        let mut reason = "no carry";
        let mut units = 0;
        let mut dirty = std::collections::HashSet::new();
        let previous = held.filter(|carry| {
            match carry.mark.and_then(|from| db.units_dirty_since(from)) {
                Some(reached) => dirty = reached,
                None => {
                    reason = "the answer reader index was emptied";
                    return false;
                }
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
        // A body added or removed moves every later position: each row goes to its unit's position in this roster, and the
        // rows of units no longer in it are released at the end of the stage unless their unit comes back (`replaced`).
        let mut removed = Vec::new();
        let mut aligned = None;
        let previous = previous.map(|carry| {
            if carry.rows.len() == roster_len {
                return carry;
            }
            let _timer = dm_profile::detail_timer("lowering.carry.align");
            let identities = identities();
            let held: Vec<Option<UnitIdentity>> =
                carry.rows.iter().map(|row| row.as_ref().map(|(identity, _)| *identity)).collect();
            let (from, gone) = align_positions(&held, &identities);
            let rows: Vec<_> = from
                .iter()
                .zip(&identities)
                .map(|(at, identity)| {
                    at.and_then(|at| carry.rows[at].as_ref()).map(|(_, record)| (*identity, Arc::clone(record)))
                })
                .collect();
            let added = rows.iter().filter(|row| row.is_none()).count();
            removed = gone
                .into_iter()
                .filter_map(|at| carry.rows[at].as_ref().map(|(identity, record)| (*identity, Arc::clone(record))))
                .collect();
            crate::daemon_eprintln!(
                "native lowering carry: the roster changed length ({} to {roster_len}): rows moved to their unit's position, {} units gone, {added} positions new",
                carry.rows.len(),
                removed.len()
            );
            aligned = Some(identities);
            Arc::new(LoweringCarry { mark: carry.mark, rows })
        });
        drop(timer);
        if previous.is_some() {
            crate::daemon_eprintln!(
                "native lowering carry: {units} units, {} reached by a changed answer{}",
                dirty.len(),
                if verify { " (verify)" } else { "" }
            );
        } else {
            crate::daemon_eprintln!("native lowering carry: none ({reason})");
        }
        let request = Arc::new(RequestCarry {
            previous,
            mark: Some(mark),
            dirty,
            aligned,
            verify,
            admitted: (0..SHARDS).map(|_| Mutex::new(Vec::new())).collect(),
            replaced: Mutex::new(removed),
            positions: Mutex::new(Vec::new()),
            roster_len,
            units,
            carried: AtomicUsize::new(0),
            mismatches: AtomicUsize::new(0),
            complete: AtomicBool::new(false),
            certs: Mutex::new(None),
            returned: Mutex::new(None),
        });
        *self.carry.lock().unwrap_or_else(|error| error.into_inner()) = Some(Arc::clone(&request));
        Some(request)
    }

    /// The last request's completed units, when this request's basis is theirs and the carry is in use: the vector moves
    /// out of the session (a request that does not publish leaves none, and the next one completes every unit).
    pub(in crate::lowering) fn take_held_units<T: 'static>(
        &self,
        carry: &RequestCarry,
        basis: &UnitsBasis,
    ) -> Option<(Vec<CompletedUnit<T>>, Vec<UnitCert>, Option<Arc<dyn std::any::Any + Send + Sync>>)> {
        let owner = self.publication.as_ref()?;
        let held = owner.units.lock().unwrap_or_else(|error| error.into_inner()).take();
        let reason = match held {
            None => "none held",
            Some(_) if !carry.carries() => "no carry",
            Some(held) if held.basis.differs(basis).is_some() => {
                let reason = held.basis.differs(basis).unwrap_or_default();
                crate::daemon_eprintln!("native lowering kept units: none (basis: {reason} changed)");
                return None;
            }
            Some(held) if held.certs.len() != carry.roster_len => match carry.aligned.as_deref() {
                Some(identities) => match Self::align_units::<T>(held, identities) {
                    Ok((units, certs)) => return Some((units, certs, None)),
                    Err(reason) => reason,
                },
                None => "roster length changed",
            },
            Some(held) => match held.units.downcast::<Vec<CompletedUnit<T>>>() {
                Ok(units) if units.len() == held.certs.len() => {
                    dm_profile::detail_note(format_args!(
                        "detail lowering.kept_units basis: held ({})",
                        held.basis.reissued(basis)
                    ));
                    return Some((*units, held.certs, held.order));
                }
                Ok(_) => "unit count differs",
                Err(_) => "another completion type",
            },
        };
        crate::daemon_eprintln!("native lowering kept units: none ({reason})");
        None
    }

    /// The held units moved to their unit's position in this request's roster (`identities`), when every position's unit is
    /// held: a removed body's unit is dropped, the rest keep their certificate, which the dirty pass checks as usual. The
    /// consumer's order is not handed back (it names the old positions).
    fn align_units<T: 'static>(
        held: HeldUnits,
        identities: &[UnitIdentity],
    ) -> Result<(Vec<CompletedUnit<T>>, Vec<UnitCert>), &'static str> {
        let _timer = dm_profile::detail_timer("lowering.kept_units.align");
        let HeldUnits { certs, units, .. } = held;
        let units = units.downcast::<Vec<CompletedUnit<T>>>().map_err(|_| "another completion type")?;
        if units.len() != certs.len() {
            return Err("unit count differs");
        }
        if units.iter().zip(&certs).any(|(unit, cert)| unit.identity != cert.identity) {
            return Err("a unit held twice");
        }
        let held: Vec<Option<UnitIdentity>> = certs.iter().map(|cert| Some(cert.identity)).collect();
        let (from, gone) = align_positions(&held, identities);
        let mut slots: Vec<Option<(CompletedUnit<T>, UnitCert)>> = units.into_iter().zip(certs).map(Some).collect();
        let mut aligned_units = Vec::with_capacity(identities.len());
        let mut aligned_certs = Vec::with_capacity(identities.len());
        for at in from {
            // A position no held unit moves to, or a unit held twice (its second position finds the slot taken).
            let at = at.ok_or("a body added")?;
            let (unit, cert) = slots[at].take().ok_or("a unit held twice")?;
            aligned_units.push(unit);
            aligned_certs.push(cert);
        }
        crate::daemon_eprintln!(
            "native lowering kept units: moved to the new roster ({} positions, {} units gone)",
            identities.len(),
            gone.len()
        );
        Ok((aligned_units, aligned_certs))
    }

    /// After linking: the request's completed units, kept for the next request once this one publishes, with what the
    /// consumer derived from their identities (`order`: handed back while the vector names the same units).
    pub(crate) fn return_units<T: Send + 'static>(
        &self,
        units: Vec<CompletedUnit<T>>,
        order: Option<Arc<dyn std::any::Any + Send + Sync>>,
    ) {
        if let Some(carry) = self.carry.lock().unwrap_or_else(|error| error.into_inner()).as_ref() {
            *carry.returned.lock().unwrap_or_else(|error| error.into_inner()) = Some((Box::new(units), order));
        }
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
        if *held != identity || carry.dirty.contains(&unit_key(&identity)) {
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
    pub(super) fn install_carry(&self, published: bool, executor: Option<&dm_exec::BuildExecutor>) {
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
            *owner.units.lock().unwrap_or_else(|error| error.into_inner()) = None;
            return;
        };
        // The completed units with their certificates, when both came back.
        let certs = request.certs.lock().unwrap_or_else(|error| error.into_inner()).take();
        let returned = request.returned.lock().unwrap_or_else(|error| error.into_inner()).take();
        *owner.units.lock().unwrap_or_else(|error| error.into_inner()) = match (certs, returned) {
            (Some((basis, certs)), Some((units, order))) => Some(HeldUnits { basis, certs, units, order }),
            _ => None,
        };
        let _timer = dm_profile::detail_timer("lowering.carry.install");
        let admitted: BTreeMap<UnitIdentity, Arc<Record>> = request
            .admitted
            .iter()
            .flat_map(|shard| std::mem::take(&mut *shard.lock().unwrap_or_else(|error| error.into_inner())))
            .collect();
        // A unit lowered fresh read its answers outside the table: enter them under this request's pair, so the carry rests
        // only on answers a later rebind proves (`QueryDb::note_reads`, `carry_rebind`). Units proven by their receipts
        // were read through the table already and enter nothing.
        if let Some(db) = self.query_db.as_deref() {
            let _timer = dm_profile::detail_timer("lowering.carry.note_reads");
            // A session that admitted every unit from disk notes all of them (133,805 units, 11.8 s on one thread): each
            // leaf's proof hashes its reads, so the records are noted on the build's workers in chunks.
            let entered = std::sync::atomic::AtomicUsize::new(0);
            let restamped = std::sync::atomic::AtomicUsize::new(0);
            let (answer_nanos, reader_nanos) = (AtomicUsize::new(0), AtomicUsize::new(0));
            let note = |chunk: &[(&UnitIdentity, &Arc<Record>)]| {
                let (mut e_sum, mut r_sum) = (0usize, 0usize);
                let (mut answers, mut readers) = (std::time::Duration::ZERO, std::time::Duration::ZERO);
                for (identity, record) in chunk {
                    let started = std::time::Instant::now();
                    let (e, r) = db.note_reads(&record.reads);
                    let between = std::time::Instant::now();
                    e_sum += e;
                    r_sum += r;
                    db.note_unit_reads(unit_key(identity), &record.reads);
                    answers += between - started;
                    readers += between.elapsed();
                }
                entered.fetch_add(e_sum, Ordering::Relaxed);
                restamped.fetch_add(r_sum, Ordering::Relaxed);
                answer_nanos.fetch_add(answers.as_nanos() as usize, Ordering::Relaxed);
                reader_nanos.fetch_add(readers.as_nanos() as usize, Ordering::Relaxed);
            };
            let rows: Vec<(&UnitIdentity, &Arc<Record>)> = admitted.iter().collect();
            const CHUNK: usize = 1024;
            match executor.filter(|executor| executor.workers() > 1 && rows.len() > CHUNK) {
                Some(executor) => {
                    let next = std::sync::atomic::AtomicUsize::new(0);
                    let chunks: Vec<&[(&UnitIdentity, &Arc<Record>)]> = rows.chunks(CHUNK).collect();
                    executor.scope(|scope| {
                        for _ in 0..executor.workers().min(chunks.len()) {
                            let (next, chunks, note) = (&next, &chunks, &note);
                            scope.spawn(move |_| {
                                while let Some(chunk) = chunks.get(next.fetch_add(1, Ordering::Relaxed)) {
                                    note(chunk);
                                }
                            });
                        }
                    });
                }
                None => note(&rows),
            }
            let (entered, restamped) = (entered.into_inner(), restamped.into_inner());
            dm_profile::detail_note(format_args!(
                "detail lowering.carry.note_split: answers {:.3}s, readers {:.3}s (worker time)",
                answer_nanos.into_inner() as f64 / 1e9,
                reader_nanos.into_inner() as f64 / 1e9
            ));
            crate::daemon_eprintln!(
                "native lowering carry: {} admitted records noted in the answer table ({entered} reads entered, {restamped} restamped)",
                admitted.len()
            );
        }
        let positions = std::mem::take(&mut *request.positions.lock().unwrap_or_else(|error| error.into_inner()));
        let mark = request.mark;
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
        *held = Some(Arc::new(LoweringCarry { mark, rows }));
    }
    /// Note every unit of the published carry in the dependency index under `world`, the answer world the request proved
    /// them under: a new session (a daemon restart, a one-shot compile) then certifies each one's stored record by its id
    /// instead of replaying its reads. A live session carries its units without a replay, so without this the index held
    /// only what the session's first request and its relowered units noted, and a restart after body edits replayed
    /// every read again. Once per world: the units a later request of the same world admits are noted when they are
    /// written or replayed. Each record holds its stored form's id (`Record::disk_id`, set when it was written or
    /// admitted from disk); a record without one (admitted from another session's resident store) is not noted.
    pub(crate) fn note_carry_in_index(&self, index: &crate::dep_index::DepIndex, world: u128) {
        let Some(owner) = self.publication.as_ref() else {
            return;
        };
        let mut indexed = owner.indexed_world.lock().unwrap_or_else(|error| error.into_inner());
        if *indexed == Some(world) {
            return;
        }
        let Some(carry) = owner.carry.lock().unwrap_or_else(|error| error.into_inner()).clone() else {
            return;
        };
        let _timer = dm_profile::detail_timer("lowering.carry.index");
        let mut noted = 0usize;
        for (_, record) in carry.rows.iter().flatten() {
            if let Some(id) = record.disk_id {
                index.note(world, id);
                noted += 1;
            }
        }
        crate::daemon_eprintln!(
            "native lowering carry: {noted} of {} carried records noted in the dependency index under world {world:032x}",
            carry.rows.len()
        );
        *indexed = Some(world);
    }
}

#[cfg(test)]
mod align_tests {
    use super::*;
    fn unit(name: &str) -> UnitIdentity {
        UnitIdentity {
            owner: SymbolId::of("/datum"),
            name: SymbolId::of(name),
            namespace: crate::lowering::Namespace::Proc,
            occurrence: 0,
        }
    }
    fn held(names: &[&str]) -> Vec<Option<UnitIdentity>> {
        names.iter().map(|name| (!name.is_empty()).then(|| unit(name))).collect()
    }
    fn now(names: &[&str]) -> Vec<UnitIdentity> {
        names.iter().map(|name| unit(name)).collect()
    }
    #[test]
    fn positions_follow_units_added_removed_and_moved() {
        // Added in front and in the middle: the rest keep their rows.
        let (from, gone) = align_positions(&held(&["a", "b", "c"]), &now(&["n", "a", "b", "m", "c"]));
        assert_eq!(from, vec![None, Some(0), Some(1), None, Some(2)]);
        assert!(gone.is_empty());
        // Removed: its row is gone, an empty held position is not.
        let (from, gone) = align_positions(&held(&["a", "", "b", "c"]), &now(&["a", "c"]));
        assert_eq!((from, gone), (vec![Some(0), Some(3)], vec![2]));
        // Moved past the others (the cursor passes it) and moved farther than the window: matched by identity.
        let (from, gone) = align_positions(&held(&["a", "b", "c"]), &now(&["b", "c", "a"]));
        assert_eq!((from, gone), (vec![Some(1), Some(2), Some(0)], vec![]));
        let names: Vec<String> = (0..2 * ALIGN_WINDOW).map(|n| format!("u{n}")).collect();
        let mut moved: Vec<&str> = names.iter().map(String::as_str).collect();
        let last = moved.pop().unwrap();
        moved.insert(0, last);
        let previous: Vec<&str> = names.iter().map(String::as_str).collect();
        let (from, gone) = align_positions(&held(&previous), &now(&moved));
        assert!(gone.is_empty());
        assert_eq!(from[0], Some(names.len() - 1));
        assert!(from[1..].iter().enumerate().all(|(at, from)| *from == Some(at)));
    }
}
