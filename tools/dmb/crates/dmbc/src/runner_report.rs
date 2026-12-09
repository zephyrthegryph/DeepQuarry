//! Small owned telemetry snapshots independent of compiler source owners.
use crate as dmbc;
pub(super) fn replay_warnings(warnings: &[String]) -> std::io::Result<()> {
    use std::io::Write;
    let mut output = dmbc::daemon::stderr_writer();
    for warning in warnings {
        dmbc::diagnostics::count_rendered_warning(warning);
        output.write_all(warning.as_bytes())?;
    }
    Ok(())
}
pub(super) fn memo_statistics(
    memo: &dmbc::lowering_memo::ProcedureMemo,
    retention_status: &serde_json::Value,
) -> serde_json::Value {
    use std::sync::atomic::Ordering::Relaxed;
    let (verification_checked, verification_mismatches) = memo.procedure_verification_counts();
    serde_json::json!({
        "policy":format!("{:032x}",memo.policy),
        "host":retention_status,
        "disk_hits":memo.counts.disk_hits.load(Relaxed),
        "compact_disk_hits":memo.counts.compact_disk_hits.load(Relaxed),
        "compact_disk_encoded":memo.counts.compact_disk_encoded.load(Relaxed),
        "compact_fallback_encoding":memo.counts.compact_fallback_encoding.load(Relaxed),
        "compact_fallback_ineligible":memo.counts.compact_fallback_ineligible.load(Relaxed),
        "resident_hits":memo.counts.resident_hits.load(Relaxed),
        "resident_dropped":memo.counts.resident_dropped.load(Relaxed),
        "resident_retention":format!("{:?}",memo.resident_retention()),
        "symbolic_declines":memo.symbolic.as_ref().map(|store| store.decline_stats()),
        "procedure_verification": {
            "scope": "current_request_procedure_memo_hits_only",
            "checked": verification_checked,
            "mismatches": verification_mismatches
        },
        "initializer_fragment_verification":memo.initializer_fragments.as_ref().map(|store| {
            let (checked,mismatches)=store.fragment_verification_counts();
            serde_json::json!({
                "scope":"current_request_assignment_initializer_fragment_hits",
                "checked":checked,
                "mismatches":mismatches
            })
        }),
        "modified_initializer_fragment_verification":memo.initializer_fragments.as_ref().map(|store| {
            let (checked,mismatches)=store.modified_fragment_verification_counts();
            serde_json::json!({
                "scope":"current_request_modified_initializer_fragment_hits",
                "checked":checked,
                "mismatches":mismatches
            })
        }),
        "initializer_assembly_verification":memo.initializer_assemblies.as_ref().map(|store| {
            let (checked,mismatches)=store.assembly_verification_counts();
            serde_json::json!({
                "scope":"current_request_initializer_assembly_hits",
                "checked":checked,
                "mismatches":mismatches
            })
        }),
        "link_assignments":memo.link_bindings.as_ref().map(|store| serde_json::json!({
            "scope":"process_local_cumulative",
            "reuses":store.assignment_reuses()
        })),
        "required_type_ancestry":memo.required_types.as_ref().map(|store| serde_json::json!({
            "scope":"process_local_cumulative",
            "hits":store.hits.load(Relaxed),
            "recomputed":store.recomputed.load(Relaxed)
        })),
        "issued_preparations":memo.counts.issued_preparations.load(Relaxed),
        "borrowed_abi_views":memo.counts.borrowed_abi_views.load(Relaxed),
        "policy_issued_preparations":memo.counts.policy_issued_preparations.load(Relaxed),
        "parsed_preparations":memo.counts.parsed_preparations.load(Relaxed),
        "preparation_counts_scope": {
            "scope":"memo_admission_calls",
            "issued_preparations":"borrowed_abi_views_plus_policy_issued_preparations",
            "borrowed_abi_views":"views_from_already_admitted_current_abi_batch",
            "policy_issued_preparations":"successful_prepare_issued_results_not_semantic_recomputations",
            "parsed_preparations":"policy_prepare_captured_attempts",
            "excludes":"unchanged_local_admissions_without_key_preparation",
            "key_preparation_seconds":"summed_worker_elapsed_not_request_wall"
        },
        "recomputed":memo.counts.recomputed.load(Relaxed),
        "pending_dropped":memo.counts.pending_dropped.load(Relaxed),
        "staged_records":memo.counts.staged_records.load(Relaxed),
        "staging_failed":memo.counts.staging_failed.load(Relaxed),
        "key_preparation_seconds":memo.counts.key_preparation_ns.load(Relaxed) as f64 / 1e9,
        "lookup_seconds":memo.counts.lookup_ns.load(Relaxed) as f64 / 1e9,
        "occurrence_reads_seconds":memo.counts.occurrence_reads_ns.load(Relaxed) as f64 / 1e9,
        "explanation_seconds":memo.counts.explanation_ns.load(Relaxed) as f64 / 1e9,
        "encode_seconds":memo.counts.encode_ns.load(Relaxed) as f64 / 1e9,
        "staging_wall_seconds":memo.counts.staging_ns.load(Relaxed) as f64 / 1e9,
        "staging_errors":memo.staging_errors()
    })
}
pub(super) struct FrontendReport {
    pub frontend_seconds: f64,
    pub declaration_reuse: serde_json::Value,
    pub frontend_stage_wall_seconds: serde_json::Value,
    pub metadata_resolution: serde_json::Value,
}
impl FrontendReport {
    pub fn capture(frontend: &dm_tree::frontend::ColdFrontend) -> Self {
        let d = &frontend.timings.declaration_reuse;
        Self {
            frontend_seconds: frontend.timings.total.as_secs_f64(),
            frontend_stage_wall_seconds: frontend_stage_wall_seconds(&frontend.timings),
            metadata_resolution: serde_json::Value::Null,
            declaration_reuse: serde_json::json!({"duration_scope":"stage_wall_and_summed_worker_wall","worker_duration_scope":"sum_of_worker_elapsed_not_cpu_or_critical_wall","chunks":d.chunks,"region_hits":d.region_hits,"independent_hits":d.independent_hits,"facts_hits":d.facts_hits,"parsed_chunks":d.parsed_chunks,"descriptor_scan_seconds":d.descriptor_scan.as_secs_f64(),"worker_lookup_decode_and_parse_seconds":d.worker_lookup_decode_and_parse.as_secs_f64(),"worker_fresh_facts_seconds":d.worker_fresh_facts.as_secs_f64(),"ordered_merge_seconds":d.ordered_merge.as_secs_f64()}),
        }
    }
    pub fn capture_metadata(&mut self, state: Option<&dm_tree::frontend::RetainedSemanticTree>) {
        self.metadata_resolution = state.map_or(serde_json::Value::Null, |state| {
            let counts = state.metadata_resolution_stats();
            serde_json::json!({
                "scope": "retained_metadata_owner_cumulative_artifact_stage",
                "excludes": "separate_unchanged_roster_updates",
                "common_resolved_members": counts.common_resolved_members,
                "structurally_reused_members": counts.structurally_reused_members,
                "structurally_dirty_members": counts.structurally_dirty_members,
                "symbol_only_rebinds": state.symbol_only_rebinds(),
            })
        });
    }
}
/// Existing stage timers only; these values are elapsed wall durations.
/// Expansion includes the joined arena; no independent join timer is available.
fn frontend_stage_wall_seconds(t: &dm_tree::frontend::FrontendTimings) -> serde_json::Value {
    serde_json::json!({
        "scope": "existing_frontend_stage_elapsed_wall",
        "directive_planning": t.directive_planning.as_secs_f64(),
        "expansion_including_join": t.expansion.as_secs_f64(),
        "declaration_parsing": t.declaration_parsing.as_secs_f64(),
        "tree_resolution": t.tree_resolution.as_secs_f64(),
        "provenance_and_body_indexing": t.provenance_and_body_indexing.as_secs_f64(),
        "total": t.total.as_secs_f64(),
    })
}
#[cfg(test)]
mod frontend_timing_tests {
    #[test]
    fn preparation_report_distinguishes_shared_abi_views_without_semantic_recompute_claims() {
        use std::sync::atomic::Ordering::Relaxed;
        let memo = crate::lowering_memo::ProcedureMemo::new(1);
        memo.counts.issued_preparations.store(3, Relaxed);
        memo.counts.borrowed_abi_views.store(2, Relaxed);
        memo.counts.policy_issued_preparations.store(1, Relaxed);
        memo.counts.parsed_preparations.store(4, Relaxed);
        let statistics = super::memo_statistics(&memo, &serde_json::Value::Null);
        assert_eq!(statistics["issued_preparations"], 3);
        assert_eq!(statistics["borrowed_abi_views"], 2);
        assert_eq!(statistics["policy_issued_preparations"], 1);
        assert_eq!(statistics["parsed_preparations"], 4);
        assert_eq!(
            statistics["preparation_counts_scope"]["policy_issued_preparations"],
            "successful_prepare_issued_results_not_semantic_recomputations"
        );
        assert_eq!(
            statistics["preparation_counts_scope"]["key_preparation_seconds"],
            "summed_worker_elapsed_not_request_wall"
        );
    }
    #[test]
    fn existing_stage_durations_are_exported_as_wall_without_worker_sum() {
        use std::time::Duration;
        let timings = dm_tree::frontend::FrontendTimings {
            directive_planning: Duration::from_millis(125),
            expansion: Duration::from_millis(250),
            declaration_parsing: Duration::from_millis(375),
            tree_resolution: Duration::from_millis(500),
            provenance_and_body_indexing: Duration::from_millis(625),
            total: Duration::from_secs(2),
            declaration_reuse: dm_tree::frontend::DeclarationReuseStats {
                worker_fresh_facts: Duration::from_secs(99),
                ..Default::default()
            },
            phases: Vec::new(),
            reused_origins: 0,
            reused_terminations: 0,
        };
        let value = super::frontend_stage_wall_seconds(&timings);
        assert_eq!(value["directive_planning"], 0.125);
        assert_eq!(value["expansion_including_join"], 0.25);
        assert_eq!(value["declaration_parsing"], 0.375);
        assert_eq!(value["tree_resolution"], 0.5);
        assert_eq!(value["provenance_and_body_indexing"], 0.625);
        assert_eq!(value["total"], 2.0);
        assert_eq!(value["scope"], "existing_frontend_stage_elapsed_wall");
    }
}
/// The per-procedure memo explanations as compact JSON text (an array). They are made before the compilation and only written
/// to the stats file after publication; one `serde_json::Value` object per procedure held across the compilation was about
/// 60 MB at the request's peak, the text is a fraction of that. `explanations_value` turns it back into the same value.
pub(super) fn explanations(
    frontend: &dm_tree::frontend::ColdFrontend,
    memo: Option<&dmbc::lowering_memo::ProcedureMemo>,
) -> String {
    let symbols = frontend.snapshot.tree.symbols();
    let mut out = String::from("[");
    for entry in memo.map(|memo| memo.explain()).unwrap_or_default() {
        let owner = symbols.text(entry.identity.owner).unwrap_or("<unknown>");
        let name = symbols.text(entry.identity.name).unwrap_or("<unknown>");
        let namespace = if entry.identity.verb { "verb" } else { "proc" };
        let path = format!("{}/{namespace}/{name}", owner.trim_end_matches('/'));
        let value = serde_json::json!({"path":path,"occurrence":entry.identity.occurrence,"outcome":format!("{:?}",entry.outcome),"reason":entry.reason.map(|reason|format!("{reason:?}")),"changed_query":entry.changed_query.map(explained_query)});
        if out.len() > 1 {
            out.push(',');
        }
        out.push_str(&value.to_string());
    }
    out.push(']');
    out.shrink_to_fit();
    out
}
/// The explanations text of [`explanations`] as the JSON array the stats file carries.
pub(super) fn explanations_value(text: &str) -> serde_json::Value {
    serde_json::from_str(text).expect("explanations are JSON made by `explanations`")
}

/// Resource search identities are full 128-bit values. JSON's numeric value
/// representation cannot carry them; encode that identity losslessly as hex.
/// This is reporting only and does not alter resolver keys or persisted receipts.
fn explained_query(query: dm_ir::ResolveQuery) -> serde_json::Value {
    match query {
        dm_ir::ResolveQuery::ResourceIn {
            path,
            search_context,
        } => serde_json::json!({
            "ResourceIn": { "path": path, "search_context": format!("{search_context:032x}") }
        }),
        query => serde_json::json!(query),
    }
}

#[cfg(test)]
mod resource_explanation_tests {
    #[test]
    fn explanation_text_reads_back_as_the_array_it_was_made_from() {
        let entries = vec![
            serde_json::json!({"path":"/proc/a","occurrence":0,"outcome":"DiskHit","reason":null,"changed_query":null}),
            serde_json::json!({"path":"/obj/proc/b","occurrence":2,"outcome":"Recomputed","reason":"Changed","changed_query":{"ResourceIn":{"path":7,"search_context":"ff"}}}),
        ];
        let text = format!("[{}]", entries.iter().map(|value| value.to_string()).collect::<Vec<_>>().join(","));
        assert_eq!(super::explanations_value(&text), serde_json::Value::Array(entries));
        assert_eq!(super::explanations_value("[]"), serde_json::json!([]));
    }
    #[test]
    fn resource_search_identity_is_lossless_above_json_integer_range() {
        let path = dm_ir::SymbolId::of("contract-resource.txt");
        let value = super::explained_query(dm_ir::ResolveQuery::ResourceIn {
            path,
            search_context: u128::MAX.into(),
        });
        assert_eq!(
            value["ResourceIn"]["search_context"],
            "ffffffffffffffffffffffffffffffff"
        );
        assert_eq!(value["ResourceIn"]["path"], serde_json::json!(path));
        let encoded = serde_json::to_string(&value).unwrap();
        assert_eq!(
            serde_json::from_str::<serde_json::Value>(&encoded).unwrap(),
            value
        );
        assert_eq!(
            super::explained_query(dm_ir::ResolveQuery::GlobalProc(path)),
            serde_json::json!(dm_ir::ResolveQuery::GlobalProc(path))
        );
    }
}

pub(super) fn initializer_totals(
    memo: Option<&dmbc::lowering_memo::ProcedureMemo>,
) -> Option<serde_json::Value> {
    use std::sync::atomic::Ordering::Relaxed;
    memo.and_then(|memo| memo.initializers.as_ref())
        .map(|store| {
            let (modifier_hits, modifier_recomputed) = store.modifier_reuse_counts();
            let (token_roster_hits, token_roster_recomputed) = store.token_roster_reuse_counts();
            serde_json::json!({
                "scope": "current_request",
                "hits": store.hits.load(Relaxed),
                "recomputed": store.recomputed.load(Relaxed),
                "declined": store.declined.load(Relaxed),
                "rows_reused": store.rows_reused.load(Relaxed),
                "owners_whole": store.owners_whole.load(Relaxed),
                "modifier_hits": modifier_hits,
                "modifier_recomputed": modifier_recomputed,
                "token_roster_hits": token_roster_hits,
                "token_roster_recomputed": token_roster_recomputed,
            })
        })
}

pub(super) fn startup_totals(
    memo: Option<&dmbc::lowering_memo::ProcedureMemo>,
) -> Option<serde_json::Value> {
    use std::sync::atomic::Ordering::Relaxed;
    memo.and_then(|memo| memo.startup.as_ref()).map(|store| {
        serde_json::json!({
            "scope": "current_request",
            "hits": store.hits.load(Relaxed),
            "recomputed": store.recomputed.load(Relaxed),
        })
    })
}

pub(super) fn abi_totals(
    memo: Option<&dmbc::lowering_memo::ProcedureMemo>,
) -> Option<serde_json::Value> {
    memo.and_then(|memo| memo.abi.as_ref()).map(|store| {
        let (hits, recomputed) = store.totals();
        serde_json::json!({
            "scope": "retained_session_total",
            "hits": hits,
            "recomputed": recomputed,
            "clean_leaves": store.clean_leaves(),
        })
    })
}

pub(super) fn initializer_fragment_totals(
    memo: Option<&dmbc::lowering_memo::ProcedureMemo>,
) -> Option<serde_json::Value> {
    use std::sync::atomic::Ordering::Relaxed;
    memo.and_then(|memo| memo.initializer_fragments.as_ref())
        .map(|store| {
            serde_json::json!({
                "scope": "current_request",
                "hits": store.hits.load(Relaxed),
                "recomputed": store.recomputed.load(Relaxed),
                "declined": store.declined.load(Relaxed),
            })
        })
}
