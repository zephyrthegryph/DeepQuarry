//! Per-type independent evaluation; token issuance and output ordering remain serial.
use super::keyed_rows::{BucketRows, KeyedRows, Row, ValuePart};
use super::token_roster::preparation::{Bucket, Preparation};
use super::*;
use crate::initializer_policy::modifier_facts::{self, ModifierKey, ModifierPart};
use std::collections::HashMap;
use std::sync::{
    atomic::{AtomicUsize, Ordering},
    OnceLock,
};
fn map_buckets<T: Send + Sync>(
    buckets: &[Bucket],
    evaluator: ParallelEvaluator<'_>,
    executor: &dm_exec::BuildExecutor,
    operation: impl Fn(usize, &Bucket, &dyn CapturedInitializerEvaluator) -> T + Sync,
) -> Result<Vec<T>, ClassificationError> {
    let next = AtomicUsize::new(0);
    // Keep a lexical owner intact, but start its long classification
    // chains early. Results are consumed in the original owner order.
    let outputs: Vec<OnceLock<T>> = (0..buckets.len()).map(|_| OnceLock::new()).collect();
    let mut order: Vec<usize> = (0..buckets.len()).collect();
    if executor.workers() > 1 {
        order.sort_by_key(|&index| std::cmp::Reverse(buckets[index].ordinals.len()));
    }
    std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        executor.scope(|scope| {
            for _ in 0..executor.workers().min(buckets.len()) {
                let next = &next;
                let outputs = &outputs;
                let order = &order;
                let operation = &operation;
                scope.spawn(move |_| {
                    let _stage = dm_profile::stage("initializer.classification");
                    let mut calls = 0;
                    evaluator
                        .factory
                        .with_evaluator(evaluator.engine, &mut |worker| {
                            calls += 1;
                            assert_eq!(calls, 1, "initializer factory invoked its operation twice");
                            loop {
                                let Some(&index) = order.get(next.fetch_add(1, Ordering::Relaxed)) else {
                                    break;
                                };
                                assert!(outputs[index].set(operation(index, &buckets[index], worker)).is_ok(),
                                    "duplicate initializer bucket");
                            }
                        });
                    assert_eq!(calls, 1, "initializer factory did not invoke its operation");
                });
            }
        })
    }))
    .map_err(|_| ClassificationError {
        issues: vec![ClassificationIssue {
            kind: ClassificationIssueKind::Unsupported,
            source_ordinal: 0,
            reason: "initializer classification worker panicked".into(),
        }],
    })?;
    Ok(outputs
        .into_iter()
        .map(|output| {
            output
                .into_inner()
                .expect("initializer evaluator factory must call its operation once")
        })
        .collect())
}
pub(in crate::initializer_policy) fn classify(
    writes: &[InitializerWrite],
    symbols: &SymbolTable,
    evaluator: ParallelEvaluator<'_>,
    debug_defined: bool,
    executor: &dm_exec::BuildExecutor,
) -> Result<ClassifiedInitializers, ClassificationError> {
    classify_with_reuse(writes, symbols, evaluator, debug_defined, executor, None)
}
/// `DMB_INIT_VERIFY=1`: every write is also classified through the stores (the path each write took before the rows by
/// key), and the issued tokens and groups are compared with a fresh issue (`native init verify: ...`).
fn verify_enabled() -> bool {
    static VERIFY: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *VERIFY.get_or_init(|| std::env::var_os("DMB_INIT_VERIFY").is_some_and(|value| value == "1"))
}
pub(in crate::initializer_policy) fn classify_with_reuse(
    writes: &[InitializerWrite],
    symbols: &SymbolTable,
    evaluator: ParallelEvaluator<'_>,
    debug_defined: bool,
    executor: &dm_exec::BuildExecutor,
    reuse: Option<artifact::InitializerReuse<'_>>,
) -> Result<ClassifiedInitializers, ClassificationError> {
    match (reuse, evaluator.factory.recording_policy_identity()) {
        (Some(reuse), Some(policy)) => classify_keyed(
            writes,
            symbols,
            evaluator,
            debug_defined,
            executor,
            reuse,
            policy,
        ),
        (reuse, _) => {
            if let Some(reuse) = reuse {
                artifact::retain_roster(reuse, &[]);
                reuse.store.roster.clear();
                reuse.store.modifiers.retain_keys(&[]);
                reuse
                    .store
                    .declined
                    .fetch_add(writes.len() as u64, Ordering::Relaxed);
            }
            classify_fresh(writes, symbols, evaluator, debug_defined, executor)
        }
    }
}
/// No store: every write is classified by the evaluator.
fn classify_fresh(
    writes: &[InitializerWrite],
    symbols: &SymbolTable,
    evaluator: ParallelEvaluator<'_>,
    debug_defined: bool,
    executor: &dm_exec::BuildExecutor,
) -> Result<ClassifiedInitializers, ClassificationError> {
    let phase = dm_profile::detail_timer("init.classify.preparation");
    let preparation = Preparation::new(writes);
    drop(phase);
    let buckets = preparation.buckets.as_ref();
    let phase = dm_profile::detail_timer("init.classify.modifier_facts");
    let facts = map_buckets(buckets, evaluator, executor, |_, bucket, worker| {
        modifier_facts_indexed(
            bucket.ordinals.iter().map(|&ordinal| &writes[ordinal]),
            symbols,
            worker,
            Some(&bucket.ordinals),
        )
    })?;
    drop(phase);
    let mut issues = Vec::new();
    let mut admitted = Vec::with_capacity(facts.len());
    for facts in facts {
        match facts {
            Ok(facts) => admitted.push(facts),
            Err(error) => issues.extend(error.issues),
        }
    }
    if !issues.is_empty() {
        issues.sort_by_key(|issue| issue.source_ordinal);
        return Err(ClassificationError { issues });
    }
    let phase = dm_profile::detail_timer("init.classify.values");
    let classified = map_buckets(buckets, evaluator, executor, |index, bucket, worker| {
        let mut ordinal = 0;
        classify_pending(
            bucket.ordinals.iter().map(|&ordinal| &writes[ordinal]),
            symbols,
            worker,
            &admitted[index],
            &mut ordinal,
        )
        .map_err(|failure| failure.into_issues(bucket.ordinals[ordinal]))
    })?;
    drop(phase);
    let _phase = dm_profile::detail_timer("init.classify.finish");
    let mut ordered: Vec<Option<PendingWrite>> = (0..writes.len()).map(|_| None).collect();
    let mut errors = Vec::new();
    for (bucket, result) in buckets.iter().zip(classified) {
        match result {
            Ok(pending) => {
                for (ordinal, mut pending) in bucket.ordinals.iter().copied().zip(pending) {
                    pending.write.source_ordinal = ordinal;
                    ordered[ordinal] = Some(pending);
                }
            }
            Err(error) => errors.push(error),
        }
    }
    if let Some(issues) = errors
        .into_iter()
        .min_by_key(|issues| issues[0].source_ordinal)
    {
        return Err(ClassificationError { issues });
    }
    let mut source_ordinal = 0;
    let mut tokens = super::token_owner::RequestTokens::new(debug_defined, None);
    finish_pending_shared(
        ordered
            .into_iter()
            .map(|pending| pending.expect("all successful initializer buckets cover source roster")),
        &mut source_ordinal,
        tokens.issuer(),
    )
    .map_err(|reason| ClassificationError {
        issues: vec![ClassificationIssue {
            kind: ClassificationIssueKind::Unsupported,
            source_ordinal,
            reason,
        }],
    })
}
/// One write's keys and modifier fact, and the previous row it may be taken from.
struct Keyed {
    modifier: ModifierKey,
    fact: ModifierFact,
    modifier_part: Option<ModifierPart>,
    /// Whether the modifier fact is the previous row's (its receipt held).
    modifier_kept: bool,
    class_key: Arc<[u8]>,
    /// The previous row whose modifier half this write took and whose class key is this write's: the row is taken as it
    /// is when its value receipt holds too.
    held: Option<Arc<Row>>,
}
type KeyedRow = (PendingWrite, Arc<Row>, bool);
/// Classification with the stores and the rows by key (`keyed_rows`, incremental_core.md section 23, piece 7).
#[allow(clippy::too_many_arguments)]
fn classify_keyed(
    writes: &[InitializerWrite],
    symbols: &SymbolTable,
    evaluator: ParallelEvaluator<'_>,
    debug_defined: bool,
    executor: &dm_exec::BuildExecutor,
    reuse: artifact::InitializerReuse<'_>,
    factory_policy: u128,
) -> Result<ClassifiedInitializers, ClassificationError> {
    // One provider-bound context spans both modifier and value passes; mutex/cell synchronization comes from the
    // ReceiptAdmission, and observing providers still replay exactly.
    let admission_host = super::super::current_admission::Host(reuse.resolver);
    // Receipts are certified by the session's current answers when it has a query database.
    let answer = |query: &dm_ir::ResolveQuery| -> dm_ir::ResolvedMeaning {
        use dm_session::ObservationHost;
        admission_host.answer_for_admission(query)
    };
    let answers = reuse
        .store
        .query_db
        .as_deref()
        .map(|db| db.request_answers(&answer));
    let admission = dm_session::observations::ReceiptAdmission::with_oracle(
        &admission_host,
        answers.as_ref().map(|answers| {
            answers as &dyn dm_session::AnswerOracle<dm_ir::ResolveQuery, dm_ir::ResolvedMeaning>
        }),
    );
    let fail = |error: ClassificationError| {
        reuse.store.roster.clear_rows();
        error
    };

    let phase = dm_profile::detail_timer("init.classify.preparation");
    let preparation = Preparation::new(writes);
    let buckets = preparation.buckets.as_ref();
    let mut previous = reuse
        .store
        .roster_enabled
        .then(|| reuse.store.roster.rows())
        .flatten();
    // The pending leases take every published claim; the rows not kept release theirs at the end. Claims the rows do
    // not name exactly (a published lease that lost variants, claims beyond the rows, no published lease) are settled by
    // retaining the current keys instead.
    let mut carried = None;
    let mut exact = false;
    if let Some(rows) = &previous {
        let claims = (
            reuse.store.modifiers.carry_published_claims(),
            reuse.store.carry_value_claims(),
        );
        carried = Some(claims);
        if let (Some(modifiers), Some(values)) = claims {
            if modifiers < rows.claims.0 || values < rows.claims.1 {
                crate::daemon_eprintln!(
                    "native init rows: none kept (published claims {modifiers}+{values} miss the rows' {}+{})",
                    rows.claims.0,
                    rows.claims.1
                );
                previous = None;
            } else {
                exact = (modifiers, values) == rows.claims;
            }
        }
    }
    drop(phase);
    let modifier_context = modifier_facts::modifier_context(evaluator, reuse)
        .expect("a recording factory has a modifier context");
    let class_context = artifact::key_context(reuse, factory_policy);

    // Keys, modifier facts and class keys. A write equal to its row whose modifier receipt holds keeps the row's fact.
    // No value is classified unless every modifier boundary was admitted.
    let phase = dm_profile::detail_timer("init.classify.modifier_facts");
    let whole = (AtomicUsize::new(0), AtomicUsize::new(0));
    let keyed = map_buckets(buckets, evaluator, executor, |_, bucket, worker| {
        let owner = writes[bucket.ordinals[0]].lexical_owner;
        let group = previous.as_ref().and_then(|rows| rows.owners.get(&owner));
        // An owner whose writes are its rows' writes, position for position, keeps every key: no locator, key or
        // duplicate count is computed for it (`take_owner_whole`).
        if let Some(keyed) = group.and_then(|group| {
            take_owner_whole(
                group,
                &bucket.ordinals,
                writes,
                modifier_context,
                class_context,
                &admission,
            )
        }) {
            whole.0.fetch_add(1, Ordering::Relaxed);
            whole.1.fetch_add(keyed.len(), Ordering::Relaxed);
            return Ok(keyed);
        }
        let held = BucketRows::new(group);
        let mut modifier_duplicates = HashMap::<Vec<u8>, u32>::new();
        let mut class_duplicates = HashMap::<Vec<u8>, u32>::new();
        let mut keyed = Vec::with_capacity(bucket.ordinals.len());
        let mut issues = Vec::new();
        for (local, &ordinal) in bucket.ordinals.iter().enumerate() {
            let write = &writes[ordinal];
            let locator = crate::initializer_lowering::receipts::fragment_locator(write);
            let duplicate = modifier_duplicates.entry(locator.clone()).or_default();
            let bytes = modifier_facts::modifier_key_bytes(modifier_context, &locator, *duplicate);
            *duplicate += 1;
            let row = held.find(local, &bytes).filter(|row| {
                row.complete()
                    && row.input.as_ref() == write
                    && row.modifier.as_ref().is_some_and(|part| {
                        admission
                            .first_changed_receipted(&part.receipt, |_| {})
                            .is_none()
                    })
            });
            let (modifier, fact, modifier_part) = match row {
                Some(row) => (
                    ModifierKey::new(Arc::clone(&row.key), Arc::clone(&row.input)),
                    row.fact,
                    row.modifier.clone(),
                ),
                None => {
                    let located = super::token_roster::preparation::shared_locator(bytes, write);
                    let key = ModifierKey::new(located.bytes, located.input);
                    match modifier_facts::modifier_fact_one(
                        write,
                        symbols,
                        worker,
                        ordinal,
                        evaluator,
                        reuse,
                        &key,
                        Some(&admission),
                    ) {
                        Ok((fact, part)) => (key, fact, part),
                        Err(reason) => {
                            issues.push(ClassificationIssue {
                                kind: ClassificationIssueKind::Unsupported,
                                source_ordinal: ordinal,
                                reason,
                            });
                            continue;
                        }
                    }
                }
            };
            let mut class_key = artifact::key_in(class_context, write, fact, &locator);
            let duplicate = class_duplicates.entry(class_key.clone()).or_default();
            class_key.extend_from_slice(&duplicate.to_le_bytes());
            *duplicate += 1;
            let modifier_kept = row.is_some();
            let held = row
                .filter(|row| {
                    row.value
                        .as_ref()
                        .is_some_and(|part| part.key[..] == class_key[..])
                })
                .cloned();
            let class_key = match held.as_ref().and_then(|row| row.value.as_ref()) {
                Some(part) => Arc::clone(&part.key),
                None => Arc::from(class_key),
            };
            keyed.push(Keyed {
                modifier,
                fact,
                modifier_part,
                modifier_kept,
                class_key,
                held,
            });
        }
        if issues.is_empty() {
            Ok(keyed)
        } else {
            Err(ClassificationError { issues })
        }
    })
    .map_err(fail)?;
    drop(phase);
    let mut issues = Vec::new();
    let mut keys = Vec::with_capacity(keyed.len());
    for bucket in keyed {
        match bucket {
            Ok(bucket) => keys.push(bucket),
            Err(error) => issues.extend(error.issues),
        }
    }
    if !issues.is_empty() {
        issues.sort_by_key(|issue| issue.source_ordinal);
        return Err(fail(ClassificationError { issues }));
    }
    let keyed = keys;

    // Values: a row whose value receipt holds is taken as it is; every other write is classified through the store.
    let phase = dm_profile::detail_timer("init.classify.values");
    let mut tokens =
        super::token_owner::RequestTokens::new(debug_defined, Some(reuse.store.roster.as_ref()));
    let receipt_pool = crate::shared_store::receipt_pool::<_, _, _>("initializer.classification");
    let classified = map_buckets(buckets, evaluator, executor, |index, bucket, worker| {
        let mut rows: Vec<KeyedRow> = Vec::with_capacity(bucket.ordinals.len());
        for (local, &ordinal) in bucket.ordinals.iter().enumerate() {
            let write = &writes[ordinal];
            let keyed = &keyed[index][local];
            let held = keyed.held.as_ref().and_then(|row| {
                let part = row.value.as_ref()?;
                admission
                    .first_changed_receipted(&part.receipt, |_| {})
                    .is_none()
                    .then_some((row, part))
            });
            if let Some((row, part)) = held {
                let pending = part.value.reused_pending(write, ordinal, part.runtime.clone());
                rows.push((pending, Arc::clone(row), true));
                continue;
            }
            let (pending, receipt) = artifact::classify_one_recorded(
                write,
                symbols,
                worker,
                keyed.fact,
                ordinal,
                evaluator,
                reuse,
                Some(&keyed.class_key),
                Some(&*receipt_pool).filter(|_| bucket.ordinals.len() > 1),
                Some(keyed.modifier.shared_input()),
                Some(&tokens),
                Some(&admission),
            )
            .map_err(|failure| failure.into_issues(ordinal))?;
            let value = pending
                .accepted
                .clone()
                .zip(receipt)
                .map(|(value, receipt)| ValuePart {
                    key: Arc::clone(&keyed.class_key),
                    value,
                    receipt,
                    runtime: pending.write.runtime_value.clone(),
                });
            let row = Arc::new(Row {
                key: Arc::clone(keyed.modifier.bytes()),
                input: Arc::clone(keyed.modifier.shared_input()),
                fact: keyed.fact,
                modifier: keyed.modifier_part.clone(),
                value,
            });
            rows.push((pending, row, false));
        }
        Ok::<_, Vec<ClassificationIssue>>(rows)
    })
    .map_err(fail)?;
    drop(phase);

    let finish_phase = dm_profile::detail_timer("init.classify.finish");
    let mut ordered: Vec<Option<PendingWrite>> = (0..writes.len()).map(|_| None).collect();
    let mut errors = Vec::new();
    let mut owners = HashMap::with_capacity(buckets.len());
    let (mut kept_rows, mut kept_owners, mut modifier_kept) = (0usize, 0usize, 0usize);
    for ((bucket, result), keyed) in buckets.iter().zip(classified).zip(&keyed) {
        match result {
            Ok(rows) => {
                let owner = writes[bucket.ordinals[0]].lexical_owner;
                let mut bucket_rows = Vec::with_capacity(rows.len());
                for ((&ordinal, (pending, row, kept)), keyed) in
                    bucket.ordinals.iter().zip(rows).zip(keyed)
                {
                    ordered[ordinal] = Some(pending);
                    bucket_rows.push(row);
                    kept_rows += usize::from(kept);
                    modifier_kept += usize::from(keyed.modifier_kept && !kept);
                }
                let held = previous.as_ref().and_then(|rows| rows.owners.get(&owner));
                let bucket_rows = match held {
                    Some(held)
                        if held.len() == bucket_rows.len()
                            && held.iter().zip(&bucket_rows).all(|(a, b)| Arc::ptr_eq(a, b)) =>
                    {
                        kept_owners += 1;
                        Arc::clone(held)
                    }
                    _ => Arc::from(bucket_rows),
                };
                owners.insert(owner, bucket_rows);
            }
            Err(error) => errors.push(error),
        }
    }
    if let Some(issues) = errors
        .into_iter()
        .min_by_key(|issues| issues[0].source_ordinal)
    {
        return Err(fail(ClassificationError { issues }));
    }
    let rows = KeyedRows::new(owners);
    let released = match previous.as_ref().filter(|_| exact) {
        Some(previous) => Some(super::keyed_rows::release_unkept(
            previous,
            &rows.owners,
            reuse.store,
        )),
        None => {
            reuse.store.modifiers.retain_current(
                keyed
                    .iter()
                    .flatten()
                    .map(|keyed| keyed.modifier.bytes().as_ref()),
            );
            artifact::retain_roster(
                reuse,
                &keyed
                    .iter()
                    .flatten()
                    .map(|keyed| Arc::clone(&keyed.class_key))
                    .collect::<Vec<_>>(),
            );
            None
        }
    };
    reuse
        .store
        .rows_reused
        .fetch_add(kept_rows as u64, Ordering::Relaxed);
    reuse
        .store
        .owners_whole
        .fetch_add(whole.0.load(Ordering::Relaxed) as u64, Ordering::Relaxed);
    let pending: Vec<PendingWrite> = ordered
        .into_iter()
        .map(|pending| pending.expect("all successful initializer buckets cover source roster"))
        .collect();
    drop(finish_phase);
    let verified = verify_enabled().then(|| {
        let _phase = dm_profile::detail_timer("init.classify.verify");
        verify_classification(
            writes,
            symbols,
            evaluator,
            executor,
            reuse,
            buckets,
            &keyed,
            &admission,
            &pending,
            factory_policy,
        )
    });
    let _phase = dm_profile::detail_timer("init.classify.tokens");
    crate::daemon_eprintln!(
        "native init rows: {kept_rows} of {} writes kept by key, {} classified through the stores ({modifier_kept} of them kept the modifier fact); owners kept whole {kept_owners} of {}; owners taken by position {} ({} writes, no key computed); claims carried {}, released {}",
        writes.len(),
        writes.len() - kept_rows,
        buckets.len(),
        whole.0.load(Ordering::Relaxed),
        whole.1.load(Ordering::Relaxed),
        match carried {
            Some((Some(modifiers), Some(values))) => format!("{modifiers}+{values}"),
            Some(_) => "none (no published lease)".into(),
            None => "none (no rows)".into(),
        },
        match released {
            Some((modifiers, values)) => format!("{modifiers}+{values}"),
            None => "by retaining the current keys".into(),
        },
    );
    let mut source_ordinal = 0;
    let result = if reuse.store.roster_enabled {
        reuse.store.roster.finish_shared(
            pending,
            debug_defined,
            &mut source_ordinal,
            tokens.issuer(),
        )
    } else {
        finish_pending_shared(pending.into_iter(), &mut source_ordinal, tokens.issuer())
    };
    let classified = result.map_err(|reason| {
        fail(ClassificationError {
            issues: vec![ClassificationIssue {
                kind: ClassificationIssueKind::Unsupported,
                source_ordinal,
                reason,
            }],
        })
    })?;
    if let Some(Some(full)) = verified {
        verify_tokens(full, &classified, debug_defined);
    }
    if reuse.store.roster_enabled {
        reuse.store.roster.set_rows(Arc::new(rows));
    }
    Ok(classified)
}
/// One owner's keys taken from its previous rows by position (incremental_core.md section 23, piece 7b): the owner has as
/// many writes as rows, each write equals its row's write, each row is complete, was keyed under this request's two
/// contexts (the digest a modifier and a class key carry after their tag byte) and its modifier receipt holds. Then each
/// write's locator, duplicate counts and both keys are its row's (they are functions of the owner's writes in order, the
/// contexts and the modifier fact), so none is computed. Any other owner takes the per-write path; a value receipt is
/// still checked per row by the value pass.
fn take_owner_whole(
    rows: &[Arc<Row>],
    ordinals: &[usize],
    writes: &[InitializerWrite],
    modifier_context: u128,
    class_context: u128,
    admission: &super::super::current_admission::Admission<'_, '_>,
) -> Option<Vec<Keyed>> {
    if rows.len() != ordinals.len() {
        return None;
    }
    let (modifier_context, class_context) = (modifier_context.to_le_bytes(), class_context.to_le_bytes());
    let mut keyed = Vec::with_capacity(rows.len());
    for (row, &ordinal) in rows.iter().zip(ordinals) {
        let value = row.value.as_ref()?;
        let modifier = row.modifier.as_ref()?;
        if row.key.get(1..17) != Some(&modifier_context[..])
            || value.key.get(1..17) != Some(&class_context[..])
            || row.input.as_ref() != &writes[ordinal]
            || admission
                .first_changed_receipted(&modifier.receipt, |_| {})
                .is_some()
        {
            return None;
        }
        keyed.push(Keyed {
            modifier: ModifierKey::new(Arc::clone(&row.key), Arc::clone(&row.input)),
            fact: row.fact,
            modifier_part: Some(modifier.clone()),
            modifier_kept: true,
            class_key: Arc::clone(&value.key),
            held: Some(Arc::clone(row)),
        });
    }
    Some(keyed)
}
/// `DMB_INIT_VERIFY`: classify every write through the stores as well (the path every write took before the rows) and
/// compare each with the keyed result. Returns the full path's pending writes for the token comparison.
#[allow(clippy::too_many_arguments)]
fn verify_classification(
    writes: &[InitializerWrite],
    symbols: &SymbolTable,
    evaluator: ParallelEvaluator<'_>,
    executor: &dm_exec::BuildExecutor,
    reuse: artifact::InitializerReuse<'_>,
    buckets: &[Bucket],
    keyed: &[Vec<Keyed>],
    admission: &super::super::current_admission::Admission<'_, '_>,
    pending: &[PendingWrite],
    factory_policy: u128,
) -> Option<Vec<PendingWrite>> {
    let modifier_context = modifier_facts::modifier_context(evaluator, reuse)
        .expect("a recording factory has a modifier context");
    let class_context = artifact::key_context(reuse, factory_policy);
    let full = map_buckets(buckets, evaluator, executor, |index, bucket, worker| {
        // The keys as the per-write path computes them, to check the keys an owner took by position.
        let mut modifier_duplicates = HashMap::<Vec<u8>, u32>::new();
        let mut class_duplicates = HashMap::<Vec<u8>, u32>::new();
        bucket
            .ordinals
            .iter()
            .enumerate()
            .map(|(local, &ordinal)| {
                let write = &writes[ordinal];
                let keyed = &keyed[index][local];
                let locator = crate::initializer_lowering::receipts::fragment_locator(write);
                let duplicate = modifier_duplicates.entry(locator.clone()).or_default();
                let modifier_bytes = modifier_facts::modifier_key_bytes(modifier_context, &locator, *duplicate);
                *duplicate += 1;
                let key = ModifierKey::new(
                    Arc::clone(keyed.modifier.bytes()),
                    Arc::clone(&keyed.modifier.input),
                );
                let (fact, _) = modifier_facts::modifier_fact_one(
                    write,
                    symbols,
                    worker,
                    ordinal,
                    evaluator,
                    reuse,
                    &key,
                    Some(admission),
                )?;
                let (pending, _) = artifact::classify_one_recorded(
                    write,
                    symbols,
                    worker,
                    fact,
                    ordinal,
                    evaluator,
                    reuse,
                    Some(&keyed.class_key),
                    None,
                    Some(key.shared_input()),
                    None,
                    Some(admission),
                )
                .map_err(|failure| failure.to_string())?;
                let mut class_key = artifact::key_in(class_context, write, fact, &locator);
                let duplicate = class_duplicates.entry(class_key.clone()).or_default();
                class_key.extend_from_slice(&duplicate.to_le_bytes());
                *duplicate += 1;
                let keys_same = keyed.modifier.bytes()[..] == modifier_bytes[..] && keyed.class_key[..] == class_key[..];
                Ok((fact, pending, keys_same))
            })
            .collect::<Vec<Result<(ModifierFact, PendingWrite, bool), String>>>()
    });
    let Ok(full) = full else {
        crate::daemon_eprintln!("native init verify: 0 writes compared, 1 differ MISMATCH (the full path panicked)");
        return None;
    };
    let mut compared = 0usize;
    let mut differ = Vec::new();
    let mut ordered: Vec<Option<PendingWrite>> = (0..writes.len()).map(|_| None).collect();
    for ((bucket, results), keyed) in buckets.iter().zip(full).zip(keyed) {
        for ((&ordinal, result), keyed) in bucket.ordinals.iter().zip(results).zip(keyed) {
            compared += 1;
            let kept = &pending[ordinal];
            let what = match result {
                Err(reason) => Some(format!("full path failed: {reason}")),
                Ok((fact, full, keys_same)) => {
                    let accepted_same = match (&full.accepted, &kept.accepted) {
                        (Some(a), Some(b)) => Arc::ptr_eq(a, b),
                        (None, None) => true,
                        _ => false,
                    };
                    let what = if !keys_same {
                        Some("modifier or class key".into())
                    } else if fact != keyed.fact {
                        Some(format!("modifier fact {:?} != {fact:?}", keyed.fact))
                    } else if full.write.write != kept.write.write {
                        Some("write".into())
                    } else if full.write.default != kept.write.default {
                        Some(format!(
                            "default {:?} != {:?}",
                            kept.write.default, full.write.default
                        ))
                    } else if full.write.phase != kept.write.phase {
                        Some("phase".into())
                    } else if full.write.runtime_value != kept.write.runtime_value {
                        Some("runtime value".into())
                    } else if full.write.source_features != kept.write.source_features {
                        Some("source features".into())
                    } else if !accepted_same {
                        Some("accepted classification".into())
                    } else {
                        None
                    };
                    ordered[ordinal] = Some(full);
                    what
                }
            };
            if let Some(what) = what {
                differ.push((ordinal, keyed.held.is_some(), what));
            }
        }
    }
    report_verify(compared, &differ, writes);
    ordered.into_iter().collect()
}
fn report_verify(compared: usize, differ: &[(usize, bool, String)], writes: &[InitializerWrite]) {
    crate::daemon_eprintln!(
        "native init verify: {compared} writes compared, {} differ{}",
        differ.len(),
        if differ.is_empty() { "" } else { " MISMATCH" }
    );
    for (ordinal, kept, what) in differ.iter().take(6) {
        crate::daemon_eprintln!(
            "native init verify:   write {ordinal} ({}{:?}): {what}",
            if *kept { "kept by key, " } else { "" },
            writes.get(*ordinal).map(|write| &write.target)
        );
    }
}
/// `DMB_INIT_VERIFY`: issue the full path's tokens and groups afresh and compare them with the keyed result's.
fn verify_tokens(full: Vec<PendingWrite>, classified: &ClassifiedInitializers, debug_defined: bool) {
    let mut ordinal = 0;
    let mut tokens = crate::initializer_tokens::Tokens::new(debug_defined);
    let fresh = match finish_pending_shared(full.into_iter(), &mut ordinal, &mut tokens) {
        Ok(fresh) => fresh,
        Err(reason) => {
            crate::daemon_eprintln!(
                "native init verify: 0 tokens compared, 1 differ MISMATCH (not issued: {reason})"
            );
            return;
        }
    };
    let mut differ = Vec::new();
    for (index, (a, b)) in classified.writes.iter().zip(&fresh.writes).enumerate() {
        if a.default != b.default || a.source_ordinal != b.source_ordinal {
            differ.push((index, format!("token {:?} != {:?}", a.default, b.default)));
        }
    }
    if classified.writes.len() != fresh.writes.len() {
        differ.push((0, "write count".into()));
    }
    let groups = |value: &ClassifiedInitializers| {
        value
            .groups
            .iter()
            .map(|group| (group.receiver, group.declaration_presence, group.writes.clone()))
            .collect::<Vec<_>>()
    };
    let groups_equal = groups(classified) == groups(&fresh);
    if !groups_equal {
        differ.push((0, "groups".into()));
    }
    crate::daemon_eprintln!(
        "native init verify: {} tokens compared, {} differ ({} groups){}",
        fresh.writes.len(),
        differ.len(),
        fresh.groups.len(),
        if differ.is_empty() { "" } else { " MISMATCH" }
    );
    for (index, what) in differ.iter().take(6) {
        crate::daemon_eprintln!("native init verify:   write {index}: {what}");
    }
}
