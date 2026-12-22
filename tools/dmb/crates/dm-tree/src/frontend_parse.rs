use super::*;

/// Longest silence between declaration-parsing progress events.
const PROGRESS_INTERVAL: Duration = Duration::from_millis(250);

pub(super) struct ParsedDeclarations {
    pub(super) syntax: DeclarationSyntax,
    /// For each chunk: whether it and the chunk after it are the previous revision's two consecutive chunks, bound to the
    /// same contributions, inside one span the expansion copied (with the bytes between them). Text read from the end of a
    /// body in such a chunk up to the next chunk's first declaration is the previous revision's (`body_codes` reuses the
    /// previous termination). Empty when nothing was carried.
    pub(super) interior_chunks: Vec<bool>,
    pub(super) diagnostics: Vec<(usize, dm_syntax::Diagnostic)>,
    pub(super) adapted: crate::SharedAdaptedDeclarations,
    pub(super) allocation_ledger: crate::allocation_ledger::AllocationLedger,
    pub(super) declaration_errors: Vec<crate::AdapterError>,
    pub(super) reuse_stats: DeclarationReuseStats,
}

/// Grammar-safe descriptor discovery is serial; lexing/parsing is bounded by
/// worker count and two descriptors per worker in each joined batch. Workers
/// discard executable AST children before returning their compact declarations.
#[cfg(test)]
pub(super) fn parse_declarations(
    expanded: &ExpandedRegions,
    config: FrontendConfig<'_>,
    memo: Option<&dyn dm_preprocess::regions::ExpansionMemo>,
) -> Result<ParsedDeclarations, Vec<Diagnostic>> {
    let executor = dm_exec::BuildExecutor::new(config.workers).map_err(|error| {
        vec![internal(&format!(
            "declaration executor creation failed: {error}"
        ))]
    })?;
    parse_declarations_with_executor(expanded, config, memo, &executor)
}

#[cfg(test)]
pub(super) fn parse_declarations_with_executor(
    expanded: &ExpandedRegions,
    config: FrontendConfig<'_>,
    memo: Option<&dyn dm_preprocess::regions::ExpansionMemo>,
    executor: &dm_exec::BuildExecutor,
) -> Result<ParsedDeclarations, Vec<Diagnostic>> {
    parse_declarations_with_state(expanded, config, memo, executor, None)
}

pub(super) fn parse_declarations_with_state(
    expanded: &ExpandedRegions,
    config: FrontendConfig<'_>,
    memo: Option<&dyn dm_preprocess::regions::ExpansionMemo>,
    executor: &dm_exec::BuildExecutor,
    retained: Option<&super::declaration_state::RetainedDeclarations>,
) -> Result<ParsedDeclarations, Vec<Diagnostic>> {
    let source = expanded.text.as_ref();
    let parse_start = Instant::now();
    let profile_scan = dm_profile::stage("frontend.grammar_scan");
    let retained_descriptors = retained
        .map(|state| state.grammar.discover(expanded))
        .transpose()
        .map_err(|message| vec![internal(message)])?;
    let mut fresh_chunks = Vec::new();
    if retained_descriptors.is_none() {
        let report = dm_syntax::for_each_stable_source_chunk(
            source,
            source.len().max(1),
            32,
            |text, offset| fresh_chunks.push((offset, text.len())),
        );
        if report.skipped_declarations != 0 {
            return Err(vec![internal("grammar chunker omitted a declaration")]);
        }
    }
    let chunks = retained_descriptors
        .as_ref()
        .map_or(fresh_chunks.as_slice(), |roster| roster.spans().as_slice());
    let descriptor_scan = parse_start.elapsed();
    drop(profile_scan);
    let keys_started = Instant::now();
    let keys_timer = dm_profile::detail_timer("decl.retained_keys");
    // A chunk whose bytes the expansion copied from the previous revision's text, where the previous request had a chunk of
    // the same length: its key is that chunk's key (the key is a function of the bytes), and the contribution it was bound to
    // has a source equal to these bytes, so the lookup below need not compare them.
    let previous_chunks = retained
        .and_then(|state| state.chunk_table())
        .filter(|table| {
            expanded
                .carried
                .as_deref()
                .is_some_and(|carried| carried.describes(&expanded.text, &table.text))
        });
    let carried_chunks: Vec<Option<usize>> = match (&previous_chunks, expanded.carried.as_deref()) {
        (Some(table), Some(carried)) => chunks
            .iter()
            .map(|&(offset, len)| {
                let run = carried.run_holding(offset, len)?;
                table.chunk_at(dm_preprocess::regions::CarriedText::previous_offset(run, offset), len)
            })
            .collect(),
        _ => Vec::new(),
    };
    let carried_count = carried_chunks.iter().filter(|chunk| chunk.is_some()).count();
    let retained_keys = retained.map(|state| {
        let keys: Vec<_> = chunks
            .iter()
            .enumerate()
            .map(|(index, &(offset, len))| match (carried_chunks.get(index).copied().flatten(), &previous_chunks) {
                (Some(old), Some(table)) => Arc::clone(&table.keys[old]),
                _ => Arc::<[u8]>::from(super::declaration_state::RetainedDeclarations::key(&source[offset..offset + len])),
            })
            .collect();
        state.retain(&keys);
        keys
    });
    drop(keys_timer);
    let keys_elapsed = keys_started.elapsed();
    let workers_started = Instant::now();
    let workers_timer = dm_profile::detail_timer("decl.workers");
    let wave = retained.and_then(|s| s.waves.as_ref()).map(|w| w.join());
    let joined = std::sync::atomic::AtomicUsize::new(0);
    let region_hits = std::sync::atomic::AtomicUsize::new(0);
    let independent_hits = std::sync::atomic::AtomicUsize::new(0);
    let facts_hits = std::sync::atomic::AtomicUsize::new(0);
    let parsed_chunks = std::sync::atomic::AtomicUsize::new(0);
    let shared_ns = std::sync::atomic::AtomicU64::new(0);
    let lookup_ns = std::sync::atomic::AtomicU64::new(0);
    let facts_ns = std::sync::atomic::AtomicU64::new(0);
    let worker_count = executor.workers().min(chunks.len().max(1));
    let mut syntax_chunks = Vec::new();
    let mut diagnostics = Vec::new();
    // One bounded pool for the complete capture. Workers claim whole grammar-
    // safe descriptors; completion order never determines declaration identity.
    let next = std::sync::atomic::AtomicUsize::new(0);
    // Large generated units otherwise form a serial tail when they occur at
    // the end of the manifest. Schedule expensive misses first. The ordinal
    // remains the key for all reads, publication, and diagnostics.
    let mut schedule: Vec<_> = (0..chunks.len()).collect();
    if worker_count > 1 {
        schedule.sort_unstable_by_key(|&i| {
            let carried = carried_chunks.get(i).is_some_and(Option::is_some);
            (carried, std::cmp::Reverse(chunks[i].1), i)
        });
    }
    // Workers publish into the final ordinal, so large syntax records never
    // cross a channel or move through a reorder buffer. The caller owns the
    // non-Sync observer. At most one progress notification can be outstanding.
    let mut ordered: Vec<_> = (0..chunks.len()).map(|_| std::sync::OnceLock::new()).collect();
    let completed = std::sync::atomic::AtomicUsize::new(0);
    let parse = || {
        executor.scope(|scope| {
        let (sender, receiver) = std::sync::mpsc::sync_channel::<()>(1);
        for _ in 0..worker_count {
                    let sender = sender.clone();
                    let wave = wave.as_ref();
                    let joined = &joined;
                    let ordered = &ordered;
                    let completed = &completed;
                    let chunks = &chunks;
                    let retained_keys = &retained_keys;
                    let (carried_chunks, previous_chunks) = (&carried_chunks, &previous_chunks);
                    let schedule = &schedule;
                    let next = &next;
                    let (
                        region_hits,
                        independent_hits,
                        facts_hits,
                        parsed_chunks,
                        lookup_ns,
                        facts_ns,
                        shared_ns,
                    ) = (
                        &region_hits,
                        &independent_hits,
                        &facts_hits,
                        &parsed_chunks,
                        &lookup_ns,
                        &facts_ns,
                        &shared_ns,
                    );
                    scope.spawn(move |_| {
                        let _profile_worker = dm_profile::stage("frontend.declaration_parsing");
                        let publish = |index: usize, result| {
                            assert!(ordered[index].set(result).is_ok(), "duplicate declaration chunk");
                            let count = completed.fetch_add(1, std::sync::atomic::Ordering::Release) + 1;
                            if count % 16 == 0 || count == chunks.len() {
                                let _ = sender.try_send(());
                            }
                        };
                        loop {
                            let position = next.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                            let Some(&index) = schedule.get(position) else {
                                break;
                            };
                            let (offset, len) = chunks[index];
                            let text = &source[offset..offset + len];
                            let shared_started = Instant::now();
                            let known = carried_chunks
                                .get(index)
                                .copied()
                                .flatten()
                                .zip(previous_chunks.as_ref())
                                .map(|(old, table)| table.source(old));
                            let shared = retained.zip(retained_keys.as_ref())
                                .and_then(|(state, keys)| state.get_shared_known(&keys[index][..], text, offset, known));
                            shared_ns.fetch_add(
                                shared_started.elapsed().as_nanos().min(u64::MAX as u128) as u64,
                                std::sync::atomic::Ordering::Relaxed,
                            );
                            if let Some(current) = shared {
                                facts_hits.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                                publish(index, (offset, Vec::new(), None, Ok(current)));
                                continue;
                            }
                            let lookup_start = Instant::now();
                            let profile_lookup =
                                dm_profile::item("frontend.fragment_lookup_decode_parse");
                            let receipt_index = expanded
                                .receipts
                                .partition_point(|receipt| receipt.output_span().end <= offset);
                            let receipt = expanded.receipts.get(receipt_index).filter(|receipt| {
                                receipt.output_span().start <= offset
                                    && offset + len <= receipt.output_span().end
                            });
                            let relative = receipt.map(|receipt| {
                                dm_syntax::Span::new(
                                    offset - receipt.output_span().start,
                                    offset + len - receipt.output_span().start,
                                )
                            });
                            // Retain only the contained region's immutable bytes.
                            // A view into the joined project would pin unrelated
                            // historical regions after a one-chunk source edit.
                            let mut source_owner = receipt.zip(relative).and_then(|(receipt, span)| {
                                receipt.record().shared_output_text().checked_view(span.range())
                                    .filter(|owner| owner.as_ref() == text)
                            });
                            let cached = receipt
                                .zip(relative)
                                .and_then(|(receipt, span)| {
                                    receipt.record().fragment(parserwire::VERSION, span)
                                })
                                .and_then(|bytes| parserwire::decode_with_facts(bytes, text));
                            if cached.is_some() {
                                region_hits.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                            }
                            let independent = if cached.is_none() {
                                memo.and_then(|memo| {
                                    let key = dm_preprocess::regions::FragmentRecord::lookup_key(
                                        parserwire::VERSION,
                                        text,
                                    );
                                    let mut accepted = None;
                                    memo.visit_fragment_candidates(key, &mut |record| {
                                        if !record.matches(parserwire::VERSION, text) { return false; }
                                        accepted = parserwire::decode_with_facts(record.payload(), text);
                                        if accepted.is_some() {
                                            // This already validated exact sidecar owns just
                                            // this chunk, rather than a larger region arena.
                                            source_owner = Some(Arc::clone(record.shared_source()).into());
                                        }
                                        accepted.is_some()
                                    });
                                    accepted
                                })
                            } else {
                                None
                            };
                            let independent_hit = independent.is_some();
                            if independent_hit {
                                independent_hits.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                            }
                            let cached = cached.or(independent);
                            let cached_fragment_hit = cached.is_some();
                            // Join after disk lookup. The slot owner performs only
                            // local grammar, adaptation, encoding and capture. No
                            // recursive query, worker dispatch or disk I/O under it.
                            let slot = wave.zip(retained_keys.as_ref())
                                .filter(|_| !cached_fragment_hit)
                                .map(|(wave, keys)| wave.slot(&keys[index]));
                            let mut leaf = slot.as_ref().map(|s| s.lock().unwrap_or_else(|e| e.into_inner()));
                            if let Some(bound) = leaf.as_ref().and_then(|v|
                                super::declaration_state::wave::bind(v, text, offset)) {
                                drop(leaf);
                                joined.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                                facts_hits.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                                publish(index, (offset, Vec::new(), None, Ok(bound)));
                                continue;
                            }
                            let (mut parsed, errors, cached_facts) = match cached {
                                Some((items, errors, facts)) => (items, errors, facts),
                                None => {
                                    parsed_chunks
                                        .fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                                    let ast = dm_syntax::parse_declaration_skeleton(text);
                                    // Without an issued contained-region receipt, preserve
                                    // the original one-pass cold compaction/rebase path.
                                    let items = compact_declarations(
                                        ast.items,
                                        if receipt.is_some() || independent_hit {
                                            0
                                        } else {
                                            offset
                                        },
                                    );
                                    (items, ast.diagnostics, None)
                                }
                            };
                            if receipt.is_some() || independent_hit {
                                shift_items(&mut parsed, offset);
                            }
                            // Grammar-safe chunks are complete root-context units,
                            // including any declaration continued across include regions.
                            // Facts use a small local spelling table, never a cloned tree.
                            let ast = AstFile {
                                items: parsed,
                                ..AstFile::default()
                            };
                            let admitted_facts = cached_facts
                                .as_deref()
                                .and_then(|bytes| chunkfacts::decode(bytes, text, offset));
                            let has_cached_facts = admitted_facts.is_some();
                            drop(profile_lookup);
                            lookup_ns.fetch_add(
                                lookup_start.elapsed().as_nanos().min(u64::MAX as u128) as u64,
                                std::sync::atomic::Ordering::Relaxed,
                            );
                            if has_cached_facts {
                                facts_hits.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                            }
                            let facts_start = Instant::now();
                            let profile_facts =
                                dm_profile::item("frontend.fresh_declaration_facts");
                            let mut facts = if let Some(facts) = admitted_facts {
                                Ok(facts)
                            } else if errors.is_empty() {
                                crate::adapter::from_ast_with_source(&ast, SymbolTable::default(), FileId(0), 0, 0, source)
                                    .and_then(|mut adapted| {
                                        crate::allocation_ledger::capture(
                                            &ast.items,
                                            "/",
                                            &mut adapted.symbols,
                                        )
                                        .map(|ledger| (adapted, ledger))
                                        .map_err(|error| {
                                            vec![crate::AdapterError {
                                                kind: dm_syntax::DiagnosticKind::Unsupported,
                                                span: dm_ir::Span {
                                                    file: FileId(0),
                                                    start: error.span.start as u32,
                                                    end: error.span.end as u32,
                                                },
                                                message: error.message,
                                            }]
                                        })
                                    })
                            } else {
                                Err(Vec::new())
                            };
                            let parsed = ast.items;
                            drop(profile_facts);
                            facts_ns.fetch_add(
                                facts_start.elapsed().as_nanos().min(u64::MAX as u128) as u64,
                                std::sync::atomic::Ordering::Relaxed,
                            );
                            let produced_payload =
                                if memo.is_some() && (!cached_fragment_hit || !has_cached_facts) {
                                    let payload = facts
                                        .as_ref()
                                        .map_or(Ok(None), |(facts, ledger)| {
                                            chunkfacts::encode(facts, ledger, offset).map(Some)
                                        })
                                        .and_then(|facts_bytes| {
                                            parserwire::encode_with_facts(
                                                &parsed,
                                                &errors,
                                                offset,
                                                facts_bytes,
                                            )
                                        });
                                    match payload {
                                        Ok(bytes) => Some(Arc::<[u8]>::from(bytes)),
                                        Err(message) => {
                                            facts = Err(vec![crate::AdapterError {
                                                kind: dm_syntax::DiagnosticKind::Unsupported,
                                                span: dm_ir::Span {
                                                    file: FileId(0),
                                                    start: offset as u32,
                                                    end: offset as u32,
                                                },
                                                message: format!(
                                                    "cache population encoding failed: {message}"
                                                ),
                                            }]);
                                            None
                                        }
                                    }
                                } else {
                                    None
                                };
                            let fragment = if has_cached_facts {
                                None
                            } else {
                                receipt.zip(relative).and_then(|(_, span)| {
                                    produced_payload.as_ref().map(|bytes| (receipt_index, span, Arc::clone(bytes)))
                                })
                            };
                            let current = facts.and_then(|(facts,ledger)| {
                                let current = if let (Some(state),Some(keys))=(retained,retained_keys.as_ref()) {
                                    if let Some(owner) = source_owner {
                                        state.capture_source(&keys[index][..],owner,offset,parsed,facts,ledger)
                                    } else {
                                        state.capture(&keys[index][..],text,offset,parsed,facts,ledger)
                                    }
                                } else {
                                    if let Some(owner) = source_owner {
                                        super::declaration_state::CurrentContribution::fresh_source(owner,offset,parsed,facts,ledger)
                                    } else {
                                        super::declaration_state::CurrentContribution::fresh(text,offset,parsed,facts,ledger)
                                    }
                                };
                                current.ok_or_else(||vec![crate::AdapterError{kind:dm_syntax::DiagnosticKind::Unsupported,span:dm_ir::Span{file:FileId(0),start:offset as u32,end:offset as u32},message:"relative declaration binding failed".into()}])
                            });
                            if let (Some(slot), Ok(bound)) = (leaf.as_mut(), &current) {
                                **slot = Arc::downgrade(&bound.value);
                            }
                            drop(leaf);
                            if !cached_fragment_hit {
                                if let Some(memo) = memo {
                                    if let Some(bytes) = &produced_payload {
                                        if let Some(record) =
                                            dm_preprocess::regions::FragmentRecord::new_shared_source(
                                                parserwire::VERSION,
                                                current.as_ref().map_or_else(|_| Arc::from(text), |bound| bound.shared_source()),
                                                Arc::clone(bytes),
                                            )
                                        {
                                            memo.insert_fragment(Arc::new(record));
                                        }
                                    }
                                }
                            }
                            publish(index, (offset, errors, fragment, current));
                        }
                    });
                }
        drop(sender);
        let mut last_progress = parse_start;
        for () in receiver {
            let count = completed.load(std::sync::atomic::Ordering::Acquire);
            if count == chunks.len() || last_progress.elapsed() >= PROGRESS_INTERVAL {
                last_progress = Instant::now();
                observe(
                    config,
                    FrontendStage::DeclarationParsing,
                    ProgressKind::Advanced,
                    parse_start.elapsed(),
                    count,
                    chunks.len(),
                );
                if count == chunks.len() {
                    break;
                }
            }
        }
    })
    };
    std::panic::catch_unwind(std::panic::AssertUnwindSafe(parse))
        .map_err(|_| vec![internal("declaration parsing worker panicked")])?;
    if completed.into_inner() != chunks.len() {
        return Err(vec![internal("missing declaration chunk")]);
    }
    drop(workers_timer);
    let workers_elapsed = workers_started.elapsed();
    let adopt_started = Instant::now();
    let adopt_timer = dm_profile::detail_timer("decl.adopt_authored");
    if let Some(state) = retained {
        if ordered.iter().all(|slot| slot.get().is_some_and(|(_, _, _, current)| current.is_ok())) {
            state
                .adopt_authored(
                    ordered
                        .iter_mut()
                        .filter_map(|slot| slot.get_mut()?.3.as_mut().ok()),
                )
                .ok_or_else(|| vec![internal("exact authored declaration adoption failed")])?;
        }
    }
    drop(adopt_timer);
    let adopt_elapsed = adopt_started.elapsed();
    let merge_start = Instant::now();
    let _merge_timer = dm_profile::detail_timer("decl.ordered_merge");
    let _profile_merge = dm_profile::stage("frontend.ordered_declaration_merge");
    let mut updated = std::collections::BTreeMap::new();
    let mut adapted = crate::SharedAdaptedDeclarations {
        symbol_catalog: None,
        symbols: config
            .engine
            .map_or_else(SymbolTable::default, |engine| engine.symbols.clone()),
        skeletons: crate::skeleton_roster::SkeletonRoster::default(),
        origins: Vec::new().into(),
    };
    let mut allocation_leaves = Vec::new();
    let mut origin_leaves = crate::relative_origins::RelativeOriginRoster::default();
    let mut declaration_errors = Vec::new();
    let mut current_contributions = Vec::new();
    for slot in ordered {
        let (offset, errors, fragment, facts) = slot.into_inner().expect("all chunks published");
        match facts {
            Ok(current) => {
                if retained.is_none() {
                    adapted
                        .symbols
                        .merge_from(current.symbols())
                        .map_err(|error| vec![internal(&error.to_string())])?;
                }
                current_contributions.push(Arc::clone(&current.value));
                adapted.skeletons.push_leaf(current.skeletons());
                let (origin_leaf, origin_offset) = current.origin_leaf();
                origin_leaves
                    .push(origin_leaf, origin_offset)
                    .ok_or_else(|| {
                        vec![internal("relative declaration origin binding overflow")]
                    })?;
                allocation_leaves.push(current.event_leaf());
                syntax_chunks.push(current.syntax);
            }
            Err(errors) => declaration_errors.extend(errors),
        }
        if let Some((index, span, bytes)) = fragment {
            let record = updated
                .entry(index)
                .or_insert_with(|| expanded.receipts[index].record().as_ref().clone());
            record.append_fragment(parserwire::VERSION, span, bytes);
        }
        diagnostics.extend(errors.into_iter().map(|error| (offset, error)));
    }
    adapted.origins = crate::relative_origins::OriginRoster::Bound(origin_leaves);
    let merge_elapsed = merge_start.elapsed();
    if super::pipeline::verify_enabled() && carried_count > 0 {
        // Every carried chunk's reused key and contribution against its bytes.
        let mismatch = (carried_chunks.iter().enumerate())
            .filter(|(_, old)| old.is_some())
            .position(|(index, _)| {
                let (offset, len) = chunks[index];
                let text = &source[offset..offset + len];
                retained_keys.as_ref().is_some_and(|keys| *keys[index] != *super::declaration_state::RetainedDeclarations::key(text))
                    || current_contributions.get(index).is_some_and(|value| value.source_text() != text)
            });
        match mismatch {
            None => crate::change_set::record_outcome(format!(
                "frontend verify: {carried_count} carried chunks' keys and contributions equal their bytes"
            )),
            Some(at) => {
                eprintln!("frontend verify: CARRIED CHUNK MISMATCH at carried chunk {at}");
                crate::change_set::record_outcome(format!("frontend verify: CARRIED CHUNK MISMATCH at carried chunk {at}"));
            }
        }
    }
    let catalog_started = Instant::now();
    let complete = declaration_errors.is_empty() && current_contributions.len() == chunks.len();
    // What joined and left the active contributions since the previous request, from the carried chunks: a carried chunk
    // bound to the previous chunk's own contribution keeps it; every other chunk may add one, every unkept previous one may
    // leave (each checked against the whole other side, so a contribution shared by two chunks is counted once).
    let delta = previous_chunks.as_deref().filter(|_| complete && !carried_chunks.is_empty()).and_then(|table| {
        let mut kept = vec![false; table.values.len()];
        let mut added = Vec::new();
        for (index, value) in current_contributions.iter().enumerate() {
            match carried_chunks[index] {
                Some(old) if Arc::ptr_eq(value, &table.values[old]) => kept[old] = true,
                _ => {
                    added.push(Arc::clone(value));
                    if added.len() > 256 {
                        return None;
                    }
                }
            }
        }
        let removed: Vec<_> = table.values.iter().zip(&kept).filter(|(_, kept)| !**kept).map(|(value, _)| value).collect();
        if removed.len() > 256 {
            return None;
        }
        let once = |values: Vec<&Arc<super::declaration_state::Contribution>>, other: &[Arc<super::declaration_state::Contribution>]| {
            let mut out: Vec<Arc<super::declaration_state::Contribution>> = Vec::new();
            for value in values {
                if !other.iter().any(|o| Arc::ptr_eq(o, value)) && !out.iter().any(|o| Arc::ptr_eq(o, value)) {
                    out.push(Arc::clone(value));
                }
            }
            out
        };
        Some(super::declaration_state::CatalogDelta {
            table,
            removed: once(removed, &current_contributions),
            added: once(added.iter().collect(), &table.values),
        })
    });
    if let Some(state) = retained {
        let catalog = state
            .current_catalog(
                &current_contributions,
                config.engine.map(|engine| &engine.symbols),
                delta.as_ref(),
            )
            .map_err(|error| vec![internal(&error.to_string())])?;
        adapted.symbols = SymbolTable::overlay(Arc::clone(&catalog.symbols));
        adapted.symbol_catalog = Some(catalog);
    }
    drop(delta);
    let interior_chunks: Vec<bool> = match (previous_chunks.as_deref(), expanded.carried.as_deref()) {
        (Some(table), Some(carried)) if complete && !carried_chunks.is_empty() => {
            let kept = |index: usize| {
                carried_chunks[index].filter(|&old| Arc::ptr_eq(&current_contributions[index], &table.values[old]))
            };
            (0..chunks.len())
                .map(|index| {
                    let (Some(old), Some(next)) = (kept(index), (index + 1 < chunks.len()).then(|| kept(index + 1)).flatten()) else {
                        return false;
                    };
                    let (start, (next_start, next_len)) = (chunks[index].0, chunks[index + 1]);
                    next == old + 1 && carried.run_holding(start, next_start + next_len - start).is_some()
                })
                .collect()
        }
        _ => Vec::new(),
    };
    if let (Some(state), Some(keys)) = (retained, retained_keys.as_ref()) {
        if complete {
            state.record_chunk_table(super::declaration_state::ChunkTable::new(
                expanded.text.downgrade(),
                chunks.to_vec(),
                keys.clone(),
                current_contributions.clone(),
            ));
        }
    }
    let catalog_elapsed = catalog_started.elapsed();
    let publish_started = Instant::now();
    if let Some(memo) = memo {
        let records: Vec<_> = updated.into_values().map(Arc::new).collect();
        for batch in records.chunks(128) {
            memo.insert_batch(batch, executor);
        }
    }
    let publish_elapsed = publish_started.elapsed();
    let roster_started = Instant::now();
    let declaration_syntax = DeclarationSyntax::new(syntax_chunks)
        .map_err(|error| vec![internal(&format!("relative syntax roster: {error:?}"))])?;
    let joined_count = joined.load(std::sync::atomic::Ordering::Relaxed);
    crate::change_set::record_outcome(format!(
        "frontend parse detail: chunks={} carried={} worker_get_shared_sum={:.3}s scan={:.3}s keys={:.3}s workers={:.3}s adopt={:.3}s merge={:.3}s catalog={:.3}s memo_publish={:.3}s syntax_roster={:.3}s total={:.3}s joined={joined_count}",
        chunks.len(),
        carried_count,
        Duration::from_nanos(shared_ns.load(std::sync::atomic::Ordering::Relaxed)).as_secs_f64(),
        descriptor_scan.as_secs_f64(),
        keys_elapsed.as_secs_f64(),
        workers_elapsed.as_secs_f64(),
        adopt_elapsed.as_secs_f64(),
        merge_elapsed.as_secs_f64(),
        catalog_elapsed.as_secs_f64(),
        publish_elapsed.as_secs_f64(),
        roster_started.elapsed().as_secs_f64(),
        parse_start.elapsed().as_secs_f64(),
    ));
    Ok(ParsedDeclarations {
        syntax: declaration_syntax,
        interior_chunks,
        diagnostics,
        adapted,
        allocation_ledger: crate::allocation_ledger::AllocationLedger {
            events: crate::allocation_ledger::AllocationEvents::bind_leaves(allocation_leaves)
                .map_err(|error| {
                    vec![internal(&format!(
                        "allocation ledger binding failed: {error:?}"
                    ))]
                })?,
        },
        declaration_errors,
        reuse_stats: DeclarationReuseStats {
            chunks: chunks.len(),
            region_hits: region_hits.load(std::sync::atomic::Ordering::Relaxed),
            independent_hits: independent_hits.load(std::sync::atomic::Ordering::Relaxed),
            facts_hits: facts_hits.load(std::sync::atomic::Ordering::Relaxed),
            parsed_chunks: parsed_chunks.load(std::sync::atomic::Ordering::Relaxed),
            carried_chunks: carried_count,
            descriptor_scan,
            worker_lookup_decode_and_parse: Duration::from_nanos(
                lookup_ns.load(std::sync::atomic::Ordering::Relaxed),
            ),
            worker_fresh_facts: Duration::from_nanos(
                facts_ns.load(std::sync::atomic::Ordering::Relaxed),
            ),
            ordered_merge: merge_start.elapsed(),
        },
    })
}
