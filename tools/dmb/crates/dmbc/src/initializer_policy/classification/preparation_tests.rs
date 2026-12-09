use super::*;
fn rows(store: &InitializerArtifacts) -> Option<Arc<super::super::keyed_rows::KeyedRows>> {
    let mut rows = None;
    store.visit_rows(|current| rows = Some(current.clone()));
    rows
}
fn reused(store: &InitializerArtifacts) -> u64 {
    store.rows_reused.load(Ordering::Relaxed)
}
/// The keyed result equals a fresh classification: every write, its token and the runtime groups.
fn assert_fresh(
    actual: &ClassifiedInitializers,
    writes: &[InitializerWrite],
    symbols: &SymbolTable,
    factory: ParallelEvaluator<'_>,
    executor: &dm_exec::BuildExecutor,
) {
    let fresh = crate::initializer_policy::classify_with_token_mode_on_executor(
        writes, symbols, factory, false, executor,
    )
    .unwrap();
    assert_eq!(actual.writes.len(), fresh.writes.len());
    for (a, b) in actual.writes.iter().zip(&fresh.writes) {
        assert_eq!(a.write, b.write);
        assert_eq!(a.default, b.default);
        assert_eq!(a.phase, b.phase);
        assert_eq!(a.runtime_value, b.runtime_value);
        assert_eq!(a.source_ordinal, b.source_ordinal);
    }
    assert_eq!(
        actual
            .groups
            .iter()
            .map(|g| (&g.receiver, &g.writes))
            .collect::<Vec<_>>(),
        fresh
            .groups
            .iter()
            .map(|g| (&g.receiver, &g.writes))
            .collect::<Vec<_>>()
    );
}
#[test]
fn current_rows_share_interleaved_owners_and_exact_duplicate_locators() {
    let mut symbols = SymbolTable::default();
    let first = write("list(1,2)", &mut symbols);
    let mut other = first.clone();
    let owner = symbols.intern("/datum/other").unwrap();
    other.lexical_owner = owner;
    if let InitializerTarget::Shared { owner: target, .. } = &mut other.target {
        *target = owner;
    }
    let writes = vec![first.clone(), other, first];
    let host = Host {
        value: AtomicU32::new(7f32.to_bits()),
        version: AtomicU64::new(1),
    };
    let store = InitializerArtifacts::default();
    let evaluator = crate::driver_facts::DriverEvaluator {
        pure_calls: None,
        resource_search_context: None,
        resolver: &host,
        symbols: &symbols,
    };
    let factory = evaluator.parallel_evaluator().unwrap();
    let executor = dm_exec::BuildExecutor::new(2).unwrap();
    let reuse = InitializerReuse {
        store: &store,
        resolver: &host,
        policy: 1,
        resource_search_context: None,
    };
    let run = |writes: &[InitializerWrite], reuse| {
        crate::initializer_policy::classify_with_reuse_on_executor(
            writes, &symbols, factory, false, &executor, reuse,
        )
        .unwrap()
    };
    run(&writes, reuse);
    let old = rows(&store).unwrap();
    assert_eq!(old.rows, 3);
    assert_eq!(old.owners.len(), 2);
    let root = &old.owners[&writes[0].lexical_owner];
    assert_eq!(root.len(), 2);
    assert_ne!(
        root[0].key, root[1].key,
        "duplicate locators are keyed by their owner-local occurrence"
    );
    let actual = run(&writes, reuse);
    assert_eq!(reused(&store), 3);
    let current = rows(&store).unwrap();
    for (owner, bucket) in &old.owners {
        assert!(
            Arc::ptr_eq(bucket, &current.owners[owner]),
            "an owner whose rows were all kept is kept whole"
        );
    }
    assert_fresh(&actual, &writes, &symbols, factory, &executor);
    let changed_policy = InitializerReuse {
        resource_search_context: Some(4),
        ..reuse
    };
    run(&writes, changed_policy);
    assert_eq!(reused(&store), 3, "another configuration keys every write anew");
    let reversed = vec![writes[1].clone(), writes[0].clone(), writes[2].clone()];
    let before = reused(&store);
    let actual = run(&reversed, changed_policy);
    assert_eq!(
        reused(&store) - before,
        3,
        "a changed owner encounter order keeps every row by key"
    );
    assert_fresh(&actual, &reversed, &symbols, factory, &executor);
}
#[test]
fn added_and_removed_writes_keep_every_other_row_and_renumber_tokens() {
    let mut symbols = SymbolTable::default();
    let named = |index: usize, symbols: &mut SymbolTable| {
        let mut write = write(&format!("list({index}, {index})"), symbols);
        let name = symbols.intern(&format!("output{index}")).unwrap();
        if let InitializerTarget::Shared { name: target, .. } = &mut write.target {
            *target = name;
        }
        write
    };
    let all: Vec<_> = (0..5).map(|index| named(index, &mut symbols)).collect();
    let mut dependency = write("dependency", &mut symbols);
    if let InitializerTarget::Shared { name, .. } = &mut dependency.target {
        *name = symbols.intern("output_dependency").unwrap();
    }
    let host = Host {
        value: AtomicU32::new(7f32.to_bits()),
        version: AtomicU64::new(1),
    };
    let store = InitializerArtifacts::default();
    let evaluator = crate::driver_facts::DriverEvaluator {
        pure_calls: None,
        resource_search_context: None,
        resolver: &host,
        symbols: &symbols,
    };
    let factory = evaluator.parallel_evaluator().unwrap();
    let executor = dm_exec::BuildExecutor::new(2).unwrap();
    let reuse = InitializerReuse {
        store: &store,
        resolver: &host,
        policy: 1,
        resource_search_context: None,
    };
    let run = |writes: &[InitializerWrite]| {
        crate::initializer_policy::classify_with_reuse_on_executor(
            writes, &symbols, factory, false, &executor, reuse,
        )
        .unwrap()
    };
    let first = vec![all[0].clone(), all[1].clone(), all[2].clone(), all[3].clone()];
    let classified = run(&first);
    assert_fresh(&classified, &first, &symbols, factory, &executor);
    let old = rows(&store).unwrap();
    let held = |rows: &super::super::keyed_rows::KeyedRows, index: usize| {
        Arc::clone(&rows.owners[&all[0].lexical_owner][index])
    };

    // A write removed: every other row is kept by key (the same row, no visit), the tokens are renumbered densely.
    let removed = vec![all[0].clone(), all[2].clone(), all[3].clone()];
    let (hits, recomputed) = (
        store.hits.load(Ordering::Relaxed),
        store.recomputed.load(Ordering::Relaxed),
    );
    let classified = run(&removed);
    assert_eq!(reused(&store), 3);
    assert_eq!(store.hits.load(Ordering::Relaxed), hits, "no kept write visits the store");
    assert_eq!(store.recomputed.load(Ordering::Relaxed), recomputed);
    let current = rows(&store).unwrap();
    assert_eq!(current.rows, 3);
    for (now, before) in [(0, 0), (1, 2), (2, 3)] {
        assert!(Arc::ptr_eq(&held(&current, now), &held(&old, before)));
    }
    assert_fresh(&classified, &removed, &symbols, factory, &executor);
    let tokens = classified
        .writes
        .iter()
        .map(|write| match write.default {
            DefaultValue::InitializerExpression { token, .. } => token,
            _ => panic!("a list construction has a token"),
        })
        .collect::<Vec<_>>();
    assert_eq!(tokens, [0, 1, 2], "tokens stay dense in source order");

    // A write added in the middle: only it is classified, every other row is kept.
    let added = vec![all[0].clone(), all[4].clone(), all[2].clone(), all[3].clone()];
    let recomputed = store.recomputed.load(Ordering::Relaxed);
    let classified = run(&added);
    assert_eq!(reused(&store), 6);
    assert_eq!(store.recomputed.load(Ordering::Relaxed), recomputed + 1);
    let after = rows(&store).unwrap();
    for (now, before) in [(0, 0), (2, 1), (3, 2)] {
        assert!(Arc::ptr_eq(&held(&after, now), &held(&current, before)));
    }
    assert_fresh(&classified, &added, &symbols, factory, &executor);

    // A changed answer reaches the rows that read it: they are classified again, not kept.
    let dependent = vec![all[0].clone(), dependency.clone()];
    run(&dependent);
    let before = reused(&store);
    host.value.store(9f32.to_bits(), Ordering::Relaxed);
    let classified = run(&dependent);
    assert_eq!(reused(&store) - before, 1, "only the write that read no changed answer is kept");
    assert_eq!(
        classified.writes[1].default,
        DefaultValue::Scalar(SemanticValue::NumberBits(9f32.to_bits()))
    );
}
#[test]
fn failed_current_modifier_boundary_releases_previous_rows() {
    let mut symbols = SymbolTable::default();
    let valid = write("list(1)", &mut symbols);
    let host = Host {
        value: AtomicU32::new(7f32.to_bits()),
        version: AtomicU64::new(1),
    };
    let evaluator = crate::driver_facts::DriverEvaluator {
        pure_calls: None,
        resource_search_context: None,
        resolver: &host,
        symbols: &symbols,
    };
    let factory = evaluator.parallel_evaluator().unwrap();
    let store = InitializerArtifacts::default();
    let executor = dm_exec::BuildExecutor::new(2).unwrap();
    let reuse = InitializerReuse {
        store: &store,
        resolver: &host,
        policy: 1,
        resource_search_context: None,
    };
    crate::initializer_policy::classify_with_reuse_on_executor(
        &[valid.clone()],
        &symbols,
        factory,
        false,
        &executor,
        reuse,
    )
    .unwrap();
    let old = Arc::downgrade(&rows(&store).unwrap());
    let mut invalid = valid;
    invalid.declaration_flags = None;
    let failure = crate::initializer_policy::classify_with_reuse_on_executor(
        &[invalid],
        &symbols,
        factory,
        false,
        &executor,
        reuse,
    )
    .unwrap_err();
    assert_eq!(failure.issues[0].source_ordinal, 0);
    assert!(old.upgrade().is_none());
    store.visit_rows(|_| panic!("failed current modifier must release the rows"));
}
#[test]
fn an_owner_whose_writes_are_its_rows_is_taken_whole_by_position() {
    let mut symbols = SymbolTable::default();
    // Three owners: `a` and `b` keep their writes, `c` gains, loses or reorders one between requests.
    let owned = |owner: &str, index: usize, symbols: &mut SymbolTable| {
        let mut write = write(&format!("list({index}, {index})"), symbols);
        let owner = symbols.intern(owner).unwrap();
        let name = symbols.intern(&format!("output{index}")).unwrap();
        write.lexical_owner = owner;
        if let InitializerTarget::Shared {
            owner: target,
            name: target_name,
            ..
        } = &mut write.target
        {
            *target = owner;
            *target_name = name;
        }
        write
    };
    let a: Vec<_> = (0..2).map(|i| owned("/datum/a", i, &mut symbols)).collect();
    let b: Vec<_> = (2..4).map(|i| owned("/datum/b", i, &mut symbols)).collect();
    let c: Vec<_> = (4..7).map(|i| owned("/datum/c", i, &mut symbols)).collect();
    let host = Host {
        value: AtomicU32::new(7f32.to_bits()),
        version: AtomicU64::new(1),
    };
    let store = InitializerArtifacts::default();
    let evaluator = crate::driver_facts::DriverEvaluator {
        pure_calls: None,
        resource_search_context: None,
        resolver: &host,
        symbols: &symbols,
    };
    let factory = evaluator.parallel_evaluator().unwrap();
    let executor = dm_exec::BuildExecutor::new(2).unwrap();
    let reuse = InitializerReuse {
        store: &store,
        resolver: &host,
        policy: 1,
        resource_search_context: None,
    };
    let run = |writes: &[InitializerWrite]| {
        crate::initializer_policy::classify_with_reuse_on_executor(
            writes, &symbols, factory, false, &executor, reuse,
        )
        .unwrap()
    };
    let whole = || store.owners_whole.load(Ordering::Relaxed);
    // Owners interleave in source order; each owner's writes keep their own order.
    let request = |c: &[InitializerWrite]| {
        let mut writes = vec![a[0].clone(), b[0].clone()];
        writes.extend(c.iter().cloned());
        writes.extend([a[1].clone(), b[1].clone()]);
        writes
    };
    let first = request(&c);
    run(&first);
    assert_eq!(whole(), 0, "a first request has no rows");
    let old = rows(&store).unwrap();

    // Nothing changed: every owner is taken by position, every row is the previous one.
    let classified = run(&first);
    assert_eq!(whole(), 3);
    assert_fresh(&classified, &first, &symbols, factory, &executor);

    // A write of `c` removed: `a` and `b` are taken by position, `c` keeps its other rows by key.
    let removed = request(&[c[0].clone(), c[2].clone()]);
    let before = reused(&store);
    let classified = run(&removed);
    assert_eq!(whole(), 5, "only the owners whose writes are their rows are taken whole");
    assert_eq!(reused(&store) - before, 6, "every remaining write is kept");
    let now = rows(&store).unwrap();
    for owner in [a[0].lexical_owner, b[0].lexical_owner] {
        assert!(Arc::ptr_eq(&now.owners[&owner], &old.owners[&owner]));
    }
    assert!(Arc::ptr_eq(&now.owners[&c[0].lexical_owner][1], &old.owners[&c[0].lexical_owner][2]));
    assert_fresh(&classified, &removed, &symbols, factory, &executor);

    // A write of `c` added back and two of `c` moved: `c` takes the per-write path, the rest by position.
    let moved = request(&[c[2].clone(), c[1].clone(), c[0].clone()]);
    let before = reused(&store);
    let recomputed = store.recomputed.load(Ordering::Relaxed);
    let classified = run(&moved);
    assert_eq!(whole(), 7);
    assert_eq!(store.recomputed.load(Ordering::Relaxed) - recomputed, 1, "only the added write is classified");
    assert_eq!(reused(&store) - before, 6);
    assert_fresh(&classified, &moved, &symbols, factory, &executor);

    // A changed answer reaches every row: no owner is taken whole while a modifier or value receipt fails.
    host.value.store(9f32.to_bits(), Ordering::Relaxed);
    host.version.fetch_add(1, Ordering::Relaxed);
    let classified = run(&moved);
    assert_fresh(&classified, &moved, &symbols, factory, &executor);
}
