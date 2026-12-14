//! Bounded admission and consuming cold completion before source-ordered aggregation.
use super::*;

pub struct CompletedUnit<T> {
    pub identity: UnitIdentity,
    pub effective: bool,
    pub value: T,
}
pub struct CompletedLoweringBatch<T, E> {
    pub units: Vec<CompletedUnit<T>>,
    pub diagnostics: Vec<LoweringDiagnostic>,
    /// Source ordered separately: callers report all lowering diagnostics first,
    /// then the first completion error at its original pipeline stage.
    pub completion_errors: Vec<(BodyOccurrence, E)>,
    /// Units kept from the last request by position (`symbolic_carry.rs`), not completed again.
    pub kept: usize,
    /// `DMB_LOWERING_VERIFY=1` with kept units: every position was completed, and these are the units that would have been
    /// kept and the positions that would have been completed (dirty: not compared), for the caller to compare by position.
    pub verify_kept: Option<(Vec<CompletedUnit<T>>, Vec<usize>)>,
    /// What the unit vector's consumer left with the last request's units (`SessionSymbolicMemo::return_units`: link's
    /// unit order), present only when the vector was kept and every completed position holds the same unit identity and
    /// effectiveness as the unit it replaced: the consumer's order of the units is then this request's.
    pub kept_order: Option<Arc<dyn std::any::Any + Send + Sync>>,
}
impl<T, E> Default for CompletedLoweringBatch<T, E> {
    fn default() -> Self {
        Self {
            units: Vec::new(),
            diagnostics: Vec::new(),
            completion_errors: Vec::new(),
            kept: 0,
            verify_kept: None,
            kept_order: None,
        }
    }
}
impl<T, E> CompletedLoweringBatch<T, E> {
    pub fn identity_index(&self) -> Result<BTreeMap<UnitIdentity, usize>, UnitIdentity> {
        let mut index = BTreeMap::new();
        for (position, unit) in self.units.iter().enumerate() {
            if index.insert(unit.identity, position).is_some() {
                return Err(unit.identity);
            }
        }
        Ok(index)
    }
}
/// Borrow the producer's exact current order; only explicit/custom selections own rows.
enum CurrentBodies<'request, 'frontend> {
    Prepared(&'request PreparedBodyRoster<'frontend>),
    Selected(
        Vec<(
            &'frontend BodyOccurrence,
            Option<&'request PreparedBody<'frontend>>,
        )>,
    ),
}
impl<'request, 'frontend> CurrentBodies<'request, 'frontend> {
    fn len(&self) -> usize {
        match self {
            Self::Prepared(r) => r.len(),
            Self::Selected(v) => v.len(),
        }
    }
    fn at(
        &self,
        index: usize,
    ) -> (
        &'frontend BodyOccurrence,
        Option<&'request PreparedBody<'frontend>>,
    ) {
        match self {
            Self::Prepared(r) => {
                let roster: &'request PreparedBodyRoster<'frontend> = *r;
                let row = roster.at(index);
                (row.body(), Some(row))
            }
            Self::Selected(v) => v[index],
        }
    }
}
#[allow(clippy::too_many_arguments)]
pub fn lower_frontend_completed_on_execution<
    'frontend,
    R: Resolver,
    P: AbiPolicy,
    T: Send + 'static,
    E: Send,
>(
    frontend: &'frontend ColdFrontend,
    host: &R,
    policy: &P,
    config: LoweringConfig,
    startup: Option<&crate::startup::CapturedStartup<'frontend>>,
    memo: Option<&crate::lowering_memo::ProcedureMemo>,
    execution: LoweringExecution<'_, 'frontend>,
    complete: &(impl Fn(LoweredUnit) -> Result<T, E> + Sync),
) -> CompletedLoweringBatch<T, E> {
    lower_frontend_completed_input_on_execution(
        frontend,
        host,
        policy,
        config,
        startup,
        memo,
        execution,
        false,
        &|input| complete(input.into_lowered()),
    )
}
#[allow(clippy::too_many_arguments)]
pub fn lower_frontend_completed_input_on_execution<
    'frontend,
    R: Resolver,
    P: AbiPolicy,
    T: Send + 'static,
    E: Send,
>(
    frontend: &'frontend ColdFrontend,
    host: &R,
    policy: &P,
    config: LoweringConfig,
    startup: Option<&crate::startup::CapturedStartup<'frontend>>,
    memo: Option<&crate::lowering_memo::ProcedureMemo>,
    execution: LoweringExecution<'_, 'frontend>,
    symbolic: bool,
    complete: &(impl Fn(CompletedInput) -> Result<T, E> + Sync),
) -> CompletedLoweringBatch<T, E> {
    let executor = execution.executor;
    let prepared = execution
        .prepared_roster
        .filter(|roster| roster.authenticates(frontend));
    // A foreign request owner is never authority; compatibility callers take
    // the ordinary current-input path, including its own diagnostics.
    // Receipts are certified by the session's current answers when it has a query database.
    let answer = |query: &dm_ir::ResolveQuery| -> dm_ir::ResolvedMeaning {
        use dm_session::ObservationHost;
        host.answer_for_admission(query)
    };
    let answers = memo
        .and_then(|memo| memo.query_db())
        .map(|db| db.request_answers(&answer));
    let request_admission = memo
        .and_then(|memo| memo.symbolic.as_ref())
        .filter(|_| !host.observes_reads())
        .map(|_| {
            symbolic_input::RequestAdmission::with_oracle(
                host,
                answers.as_ref().map(|answers| {
                    answers
                        as &dyn dm_session::AnswerOracle<dm_ir::ResolveQuery, dm_ir::ResolvedMeaning>
                }),
            )
        });
    let request_admission = request_admission.as_ref();
    // A complete current body issuer is required alongside the already admitted
    // ABI graph. Custom policies and absent current rosters decline.
    let local_inputs_timer = dm_profile::detail_timer("lowering.local_inputs");
    let local_inputs = prepared.and_then(|_| {
        policy.current_local_inputs(
            frontend,
            startup.map_or(frontend.snapshot.tree.symbols(), |startup| {
                startup.symbols().as_ref()
            }),
        )
    });
    drop(local_inputs_timer);
    // Lowering by dirty set (`symbolic_carry.rs`): the unchanged-local path's preconditions, and the published units
    // carried while the answer generation holds. Every unit admitted is recorded for the next request.
    let carry = memo
        .filter(|memo| {
            symbolic
                && !execution.capture_references
                && !execution.selections_only
                && !memo.verification.enabled()
                && !host.observes_reads()
                && request_admission.is_some()
                && local_inputs.is_some()
                && prepared.is_some()
        })
        .and_then(|memo| {
            memo.symbolic.as_ref()?.begin_carry(prepared.map_or(0, |roster| roster.len()), &|| {
                prepared.map_or_else(Vec::new, |roster| roster.ordered().map(|row| row.source().identity).collect())
            })
        });
    let carrying = carry.as_ref().is_some_and(|carry| carry.carries());
    // Kept units (`symbolic_carry.rs`): the request's basis, and the last request's completed units when it is theirs.
    let kept_timer = dm_profile::detail_timer("lowering.kept_units");
    let basis = match (carry.as_ref(), local_inputs.as_ref(), memo) {
        (Some(carry), Some(roster), Some(memo)) if execution.keeps_units => Some(
            symbolic_input::UnitsBasis::of(carry.epoch(), memo.facts_policy, roster, frontend),
        ),
        _ => None,
    };
    let (held, held_order): (Option<(Vec<CompletedUnit<T>>, Vec<symbolic_input::UnitCert>)>, _) =
        match (carry.as_ref(), basis.as_ref(), memo.and_then(|memo| memo.symbolic.as_ref())) {
            (Some(carry), Some(basis), Some(store)) if carrying => match store.take_held_units::<T>(carry, basis) {
                Some((units, certs, order)) => (Some((units, certs)), order),
                None => (None, None),
            },
            _ => (None, None),
        };
    drop(kept_timer);
    // Retention prunes the receipt groups of dropped units; a carried roster dropped only its few dirty units' receipts,
    // whose weak handles go with their bucket's next use or the next request that does not carry.
    let retain_timer = dm_profile::detail_timer("lowering.retain_current");
    if symbolic && !carrying {
        if let Some(store) = memo.and_then(|memo| memo.symbolic.as_ref()) {
            store.retain_current(frontend, prepared);
        }
    }
    drop(retain_timer);
    let candidate_timer = dm_profile::detail_timer("lowering.candidate_roster");
    // With the carry the clean units need no candidate; the walk is built only to verify it.
    let candidate_roster = request_admission
        .filter(|_| (symbolic || execution.selections_only) && !execution.capture_references)
        .filter(|_| !carrying || carry.as_ref().is_some_and(|carry| carry.verifies()))
        .and_then(|admission| {
            memo.and_then(|memo| memo.symbolic.as_ref())?
                .candidate_roster(admission)
        });
    drop(candidate_timer);
    if execution.progress_enabled {
        // One line per stage: which precondition of the unchanged-local fast path
        // holds, so a miss is attributable without a profiler.
        crate::daemon_eprintln!(
            "native lowering local fast path: symbolic={} capture_references={} selections_only={} store={} prepared_roster={} local_inputs={} candidate_roster={} observes_reads={} verification={}",
            symbolic,
            execution.capture_references,
            execution.selections_only,
            memo.is_some_and(|memo| memo.symbolic.is_some()),
            prepared.is_some(),
            local_inputs.is_some(),
            candidate_roster.is_some(),
            host.observes_reads(),
            memo.is_some_and(|memo| memo.verification.enabled()),
        );
    }
    let chunk = config.max_chunk.clamp(1, 256);
    let bodies_timer = dm_profile::detail_timer("lowering.bodies_setup");
    let bodies = if execution.selected_bodies.is_none() && prepared.is_some() {
        CurrentBodies::Prepared(prepared.expect("checked current roster"))
    } else {
        let mut rows: Vec<_> = execution.selected_bodies.map_or_else(
            || frontend.bodies.iter().map(|body| (body, None)).collect(),
            |selected| {
                selected
                    .iter()
                    .map(|body| (*body, prepared.and_then(|roster| roster.selected(body))))
                    .collect()
            },
        );
        rows.sort_by_key(|(body, _)| {
            (
                body.source.encounter_ordinal,
                body.expanded_span.start,
                body.declaration.0,
            )
        });
        CurrentBodies::Selected(rows)
    };
    if execution.selected_bodies.is_some() {
        let mut seen = std::collections::BTreeSet::new();
        let mut invalid = Vec::new();
        for position in 0..bodies.len() {
            let (body, row) = bodies.at(position);
            let admitted = if prepared.is_some() {
                row.is_some()
            } else {
                frontend.body_input(body).is_ok()
            };
            if !admitted || !seen.insert(body.declaration.0) {
                invalid.push(LoweringDiagnostic {
                    related: Vec::new(),
                    kind: DiagnosticKind::Internal,
                    identity: None,
                    origin: body.source.clone(),
                    message: "reference query requires unique current body issuance".into(),
                });
            }
        }
        if !invalid.is_empty() {
            return CompletedLoweringBatch {
                diagnostics: invalid,
                ..Default::default()
            };
        }
    }
    let internal = |body: &BodyOccurrence, message: String| {
        vec![LoweringDiagnostic {
            related: Vec::new(),
            kind: DiagnosticKind::Internal,
            identity: None,
            origin: body.source.clone(),
            message,
        }]
    };
    // Summed worker elapsed time can exceed request wall time under parallelism.
    // These request-local counters are absent when progress is disabled.
    let worker_elapsed = execution.progress_enabled.then(|| {
        (
            std::sync::atomic::AtomicU64::new(0),
            std::sync::atomic::AtomicU64::new(0),
        )
    });
    let consume = |position: usize, input: Result<CompletedInput, Vec<LoweringDiagnostic>>| {
        std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            input.map(|unit| {
                let identity = unit.identity();
                let effective = unit.effective();
                let started = worker_elapsed.as_ref().map(|_| std::time::Instant::now());
                let completed = complete(unit);
                if let (Some(started), Some((_, completion))) = (started, &worker_elapsed) {
                    completion.fetch_add(
                        started.elapsed().as_nanos().min(u64::MAX as u128) as u64,
                        std::sync::atomic::Ordering::Relaxed,
                    );
                }
                completed
                    .map(|value| CompletedUnit {
                        identity,
                        effective,
                        value,
                    })
                    .map_err(|error| Box::new((bodies.at(position).0.clone(), error)))
            })
        }))
        .unwrap_or_else(|_| {
            Err(internal(
                bodies.at(position).0,
                "procedure lowering worker panicked".into(),
            ))
        })
    };
    drop(bodies_timer);
    // With kept units only the positions whose certificate differs are completed; the rest keep their unit in place. The
    // verify flag completes every position and hands the kept units back for comparison.
    let dirty_timer = dm_profile::detail_timer("lowering.kept_units.dirty");
    let verify_kept = carry.as_ref().is_some_and(|carry| carry.verifies());
    let mut held = held;
    let mut moved = 0usize;
    // Why positions are dirty (diagnostic): the first reason each one met.
    let mut reasons: std::collections::BTreeMap<&'static str, usize> = Default::default();
    let dirty: Option<Vec<usize>> = held.as_mut().map(|(units, certs)| {
        let carry = carry.as_ref().expect("kept units only with a carry");
        (0..bodies.len())
            .filter(|position| {
                let position = *position;
                let (_, row) = bodies.at(position);
                let Some(row) = row else {
                    *reasons.entry("no row").or_default() += 1;
                    return true;
                };
                if !carry.carries_row(position, row.source().identity) {
                    *reasons.entry("not carried").or_default() += 1;
                    return true;
                }
                match certs[position].check(row) {
                    symbolic_input::CertVerdict::Holds => false,
                    symbolic_input::CertVerdict::Dirty(field) => {
                        *reasons.entry(field).or_default() += 1;
                        true
                    }
                    // The body only moved in the expanded text: the unit is kept with its origin at the new place, unless
                    // it holds other absolute positions (then it is completed again).
                    symbolic_input::CertVerdict::Moved => {
                        let rebased = execution.rebase_kept.is_some_and(|rebase| {
                            rebase(&mut units[position].value as &mut dyn std::any::Any, row.body())
                        });
                        if rebased {
                            certs[position].moved_to(row);
                            moved += 1;
                        } else {
                            *reasons.entry("moved, not rebased").or_default() += 1;
                        }
                        !rebased
                    }
                }
            })
            .collect()
    });
    if let Some(dirty) = dirty.as_ref() {
        crate::daemon_eprintln!(
            "native lowering kept units: {moved} moved and rebased; {} dirty by first reason: {}",
            dirty.len(),
            reasons.iter().map(|(reason, count)| format!("{reason} {count}")).collect::<Vec<_>>().join(", ")
        );
    }
    // Verify completes every position; the dirty ones are not compared (their kept unit is the stale one by design).
    let (positions, verify_dirty) = if verify_kept { (None, dirty) } else { (dirty, None) };
    drop(dirty_timer);
    let count = positions.as_ref().map_or(bodies.len(), Vec::len);
    let position_at = |index: usize| positions.as_ref().map_or(index, |positions| positions[index]);
    if let (Some(positions), Some(carry)) = (positions.as_ref(), carry.as_ref()) {
        let kept = bodies.len() - positions.len();
        carry.count_kept(kept);
        if let Some(memo) = memo {
            memo.counts
                .resident_hits
                .fetch_add(kept as u64, std::sync::atomic::Ordering::Relaxed);
        }
        crate::daemon_eprintln!(
            "native lowering kept units: {kept} of {} kept, {} completed",
            bodies.len(),
            positions.len()
        );
    }
    let _loop_timer = dm_profile::detail_timer("lowering.admission_loop_and_aggregate");
    let mut outcomes: Vec<_> = (0..count).map(|_| None).collect();
    // Bound live miss preparation to one worker-sized window. Cold requests
    // must not retain every parsed body and proof ledger before producing code.
    let window_size = chunk.saturating_mul(executor.workers().max(1)).max(1);
    let progress_started = execution.progress_enabled.then(std::time::Instant::now);
    let mut last_progress = progress_started;
    let mut last_completed = 0usize;
    let mut admission_elapsed = std::time::Duration::ZERO;
    let mut lowering_elapsed = std::time::Duration::ZERO;
    for start in (0..count).step_by(window_size) {
        let end = start.saturating_add(window_size).min(count);
        let window: Vec<_> = (start..end).map(|index| bodies.at(position_at(index))).collect();
        // Current admission remains exhaustive. Only declined candidates enter the
        // cold lowering queue; neither phase creates another cache or model.
        let indexed: Vec<_> = window.iter().enumerate().collect();
        let admission_started = progress_started.map(|_| std::time::Instant::now());
        let admitted = memo::map_stage(executor, &indexed, chunk, &|(
            local_position,
            (body, prepared_body),
        )| {
            crate::daemon::control::checkpoint()
                .map_err(|error| internal(body, error.to_string()))?;
            // Fully qualified unchanged rows bypass key/ABI preparation. Current
            // origins/helpers are still rebound through the same contribution core.
            if let (Some(carry), Some(store), Some(roster), Some(row), Some(memo)) = (
                carry.as_ref(),
                memo.and_then(|memo| memo.symbolic.as_ref()),
                local_inputs.as_ref(),
                *prepared_body,
                memo,
            ) {
                let position = position_at(start + *local_position);
                if let Some(input) = store.carried_unit(
                    carry,
                    roster,
                    candidate_roster.as_ref(),
                    memo.facts_policy,
                    host,
                    frontend,
                    row,
                    position,
                    execution.bodies,
                ) {
                    memo.counts
                        .resident_hits
                        .fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                    return Ok((Some(consume(position, Ok(input))), None));
                }
                carry.not_carried(position, row.source().identity);
            }
            if symbolic && !execution.capture_references && !execution.selections_only {
                if let (Some(store), Some(roster), Some(candidates), Some(row), Some(memo)) = (
                    memo.and_then(|memo| memo.symbolic.as_ref()),
                    local_inputs.as_ref(),
                    candidate_roster.as_ref(),
                    *prepared_body,
                    memo,
                ) {
                    if !memo.verification.enabled() {
                        memo.counts
                            .local_attempts
                            .fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                        let local_started = std::time::Instant::now();
                        let local = store.lookup_unchanged_local(
                            roster,
                            candidates,
                            memo.facts_policy,
                            host,
                            frontend,
                            row,
                            execution.bodies,
                        );
                        memo.counts.local_ns.fetch_add(
                            local_started.elapsed().as_nanos().min(u64::MAX as u128) as u64,
                            std::sync::atomic::Ordering::Relaxed,
                        );
                        if let Some(input) = local {
                            memo.counts
                                .resident_hits
                                .fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                            memo.counts
                                .local_hits
                                .fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                            return Ok((Some(consume(position_at(start + *local_position), Ok(input))), None));
                        }
                    }
                }
            }
            let keyed_started = std::time::Instant::now();
            let keyed = memo::admit_one_input(
                frontend,
                body,
                host,
                request_admission,
                candidate_roster.as_ref(),
                local_inputs.as_ref(),
                policy,
                startup,
                memo,
                execution.bodies,
                symbolic,
                execution.capture_references,
                execution.selections_only,
                execution.disk_replay_bindings,
                *prepared_body,
            );
            if let Some(memo) = memo {
                memo.counts.keyed_ns.fetch_add(
                    keyed_started.elapsed().as_nanos().min(u64::MAX as u128) as u64,
                    std::sync::atomic::Ordering::Relaxed,
                );
            }
            keyed.map(|attempt| match attempt {
                memo::Admission::Admitted(input) => {
                    (Some(consume(position_at(start + *local_position), Ok(input))), None)
                }
                pending @ memo::Admission::NeedsLowering(_) => (None, Some(pending)),
            })
        });
        let mut pending = Vec::new();
        if let Some(started) = admission_started {
            admission_elapsed += started.elapsed();
        }
        // `index` counts the positions this request completes; `position_at(index)` is the roster position.
        for (local_position, input) in admitted.into_iter().enumerate() {
            let index = start + local_position;
            match input {
                Some(Ok((Some(completed), None))) => outcomes[index] = Some(completed),
                Some(Ok((None, Some(attempt)))) => {
                    pending.push((index, std::sync::Mutex::new(Some(attempt))))
                }
                Some(Err(errors)) => outcomes[index] = Some(Err(errors)),
                None | Some(Ok(_)) => {
                    outcomes[index] = Some(Err(internal(
                        bodies.at(position_at(index)).0,
                        "procedure admission worker panicked".into(),
                    )))
                }
            }
        }
        let lowering_started = progress_started.map(|_| std::time::Instant::now());
        let produced = memo::map_stage(executor, &pending, chunk, &|(index, slot)| {
            let _profile = dm_profile::stage("cold.procedure_lowering");
            let position = &position_at(*index);
            let attempt = slot
                .lock()
                .unwrap_or_else(|error| error.into_inner())
                .take()
                .expect("each pending producer runs once");
            let input = crate::daemon::control::checkpoint()
                .map_err(|error| internal(bodies.at(*position).0, error.to_string()))
                .and_then(|_| {
                    let started = worker_elapsed.as_ref().map(|_| std::time::Instant::now());
                    let produced = attempt.finish();
                    if let (Some(started), Some((production, _))) = (started, &worker_elapsed) {
                        production.fetch_add(
                            started.elapsed().as_nanos().min(u64::MAX as u128) as u64,
                            std::sync::atomic::Ordering::Relaxed,
                        );
                    }
                    produced
                });
            consume(*position, input)
        });
        for ((index, _), result) in pending.into_iter().zip(produced) {
            outcomes[index] = Some(result.unwrap_or_else(|| {
                Err(internal(
                    bodies.at(position_at(index)).0,
                    "procedure lowering worker panicked".into(),
                ))
            }));
        }
        if let Some(started) = lowering_started {
            lowering_elapsed += started.elapsed();
        }
        if let (Some(started), Some(previous)) = (progress_started, last_progress) {
            if end == count
                || end.saturating_sub(last_completed) >= 1024
                || previous.elapsed() >= std::time::Duration::from_secs(2)
            {
                crate::daemon_eprintln!(
                    "native procedure lowering completed={}/{} elapsed={:.3}s admission_windows={:.3}s lowering_windows={:.3}s production_worker_elapsed_sum={:.3}s completion_worker_elapsed_sum={:.3}s",
                    end,
                    count,
                    started.elapsed().as_secs_f64(),
                    admission_elapsed.as_secs_f64(),
                    lowering_elapsed.as_secs_f64(),
                    worker_elapsed.as_ref().map_or(0.0, |(production, _)| {
                        production.load(std::sync::atomic::Ordering::Relaxed) as f64 / 1e9
                    }),
                    worker_elapsed.as_ref().map_or(0.0, |(_, completion)| {
                        completion.load(std::sync::atomic::Ordering::Relaxed) as f64 / 1e9
                    })
                );
                last_completed = end;
                last_progress = Some(std::time::Instant::now());
            }
        }
    }
    if let (Some(carry), Some(store)) = (carry.as_ref(), memo.and_then(|memo| memo.symbolic.as_ref())) {
        store.finish_carry(carry);
    }
    let mut batch = CompletedLoweringBatch::default();
    let complete_all = positions.is_none();
    // Kept units: the held vector is this request's, with the completed positions swapped in place.
    let (mut kept_units, held_certs) = match held {
        Some((units, certs)) => (Some(units), Some(certs)),
        None => (None, None),
    };
    if complete_all {
        batch.verify_kept = kept_units.take().map(|units| (units, verify_dirty.unwrap_or_default()));
    }
    let finish_timer = dm_profile::detail_timer("lowering.kept_units.swap");
    // Whether every swapped position names the unit it named before (then the consumer's unit order still holds).
    let mut same_identities = kept_units.is_some();
    for (index, outcome) in outcomes.into_iter().enumerate() {
        let position = position_at(index);
        match outcome.unwrap_or_else(|| {
            Err(internal(
                bodies.at(position).0,
                "procedure lowering job did not complete".into(),
            ))
        }) {
            Ok(Ok(unit)) => match kept_units.as_mut() {
                Some(units) => {
                    same_identities &=
                        units[position].identity == unit.identity && units[position].effective == unit.effective;
                    units[position] = unit
                }
                None => batch.units.push(unit),
            },
            Ok(Err(error)) => {
                same_identities = false;
                batch.completion_errors.push(*error)
            }
            Err(errors) => {
                same_identities = false;
                batch.diagnostics.extend(errors)
            }
        }
    }
    // Under `DMB_LOWERING_VERIFY=1` every position was completed: the order holds when the walked units name the held
    // ones position by position, so the held order is used (and checked by `DMB_LINK_VERIFY=1`) in verify sessions too.
    if complete_all && same_identities_clean(&batch) {
        if let Some((held_units, _)) = batch.verify_kept.as_ref() {
            same_identities = held_units.len() == batch.units.len()
                && held_units
                    .iter()
                    .zip(&batch.units)
                    .all(|(held, unit)| held.identity == unit.identity && held.effective == unit.effective);
        }
    }
    if same_identities {
        batch.kept_order = held_order;
    }
    if let Some(units) = kept_units {
        batch.kept = units.len() - count;
        batch.units = units;
    }
    // The certificates of every position's unit, for the next request: the held ones with the completed positions
    // reissued, or all of them issued now.
    if let (Some(carry), Some(basis)) = (carry.as_ref(), basis) {
        let certs = match (held_certs, positions.as_ref()) {
            (Some(mut certs), Some(positions)) => {
                for &position in positions {
                    if let (_, Some(row)) = bodies.at(position) {
                        certs[position] = symbolic_input::UnitCert::of(row);
                    }
                }
                Some(certs)
            }
            _ => (0..bodies.len())
                .map(|position| bodies.at(position).1.map(symbolic_input::UnitCert::of))
                .collect::<Option<Vec<_>>>(),
        };
        if let Some(certs) = certs.filter(|certs| certs.len() == batch.units.len()) {
            carry.keep_certs(basis, certs);
        }
    }
    drop(finish_timer);
    batch
}

/// No completion error or diagnostic: every position holds a unit.
fn same_identities_clean<T, E>(batch: &CompletedLoweringBatch<T, E>) -> bool {
    batch.completion_errors.is_empty() && batch.diagnostics.is_empty()
}
