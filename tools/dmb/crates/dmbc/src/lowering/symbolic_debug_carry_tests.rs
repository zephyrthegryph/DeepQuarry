//! The carried debug origins equal a fresh rebase through every kind of edit around a unit.
use super::*;
use crate::debug_sources::{FrozenDebugOrigins, RelativeDebugAnchor};
use std::{collections::BTreeMap, path::Path};
struct Source(String);
impl dm_preprocess::SourceProvider for Source {
    fn read(&self, _: &Path) -> Result<String, String> {
        Ok(self.0.clone())
    }
}
fn build(
    state: &mut dm_tree::frontend::RetainedSemanticTree,
    text: &str,
    engine: &crate::runner_host::EnginePayload,
    executor: &dm_exec::BuildExecutor,
) -> ColdFrontend {
    let seed = engine.snapshot.frontend_seed();
    dm_tree::frontend::build_with_executor_and_semantic_state(
        Path::new("carry.dme"),
        &Source(text.into()),
        &BTreeMap::new(),
        dm_tree::frontend::FrontendConfig {
            workers: 1,
            engine: Some(&seed),
            observer: None,
        },
        None,
        executor,
        Some(state),
    )
    .unwrap()
}
/// Anchors at the start, in the middle, a cursor inside the body and the cursor after its last character.
fn anchors(body: &BodyOccurrence) -> Arc<[RelativeDebugAnchor]> {
    let length = body.expanded_span.end - body.expanded_span.start;
    Arc::from(vec![
        RelativeDebugAnchor::AtBodyOffset(0),
        RelativeDebugAnchor::AtBodyOffset(length / 2),
        RelativeDebugAnchor::LexerCursorAfterBodyOffset(length / 2 + 1),
        RelativeDebugAnchor::LexerCursorAfterBodyOffset(length),
    ])
}
const FIRST: &str = "/datum/a/proc/p()\n    var/x = 1\n    return x\n";
const SECOND: &str = "/datum/b/proc/q()\n    return 2\n";
#[test]
fn carried_origins_equal_a_fresh_rebase_through_edits_before_inside_and_after_a_unit() {
    let mut session = crate::runner_host::BuildHost::default();
    let engine = session
        .engine(
            "carry.dme".into(),
            Default::default(),
            true,
            include_bytes!("../../../../fixtures/native_template.bin").to_vec(),
        )
        .unwrap();
    let executor = dm_exec::BuildExecutor::new(1).unwrap();
    let mut state = dm_tree::frontend::RetainedSemanticTree::default();
    let carries = debug_carry::DebugCarries::default();
    let mut previous: Vec<FrozenDebugOrigins> = Vec::new();
    // Same text twice (a carry hit), a line shift above, an edit inside the first unit, text after the last unit that
    // moves the lexer cursor after it, and back.
    let texts = [
        format!("{FIRST}{SECOND}"),
        format!("{FIRST}{SECOND}"),
        format!("\n\n{FIRST}{SECOND}"),
        format!("{}{SECOND}", FIRST.replace("var/x = 1", "var/x = 1\n    var/y = 2")),
        format!("{FIRST}{SECOND}\n\n\n/datum/c/proc/r()\n    return 3\n"),
        format!("{FIRST}{SECOND}\n/datum/c/proc/r()\n    return 3\n"),
        format!("{FIRST}{SECOND}"),
    ];
    let mut current_round: Vec<FrozenDebugOrigins> = Vec::new();
    for (round, text) in texts.iter().enumerate() {
        let current = build(&mut state, text, &engine, &executor);
        let roster = PreparedBodyRoster::issue(&current).unwrap();
        for position in 0..roster.len() {
            let row = roster.at(position);
            let body = row.body();
            let anchors = anchors(body);
            let fresh: FrozenDebugOrigins =
                crate::lowering_memo::rebase_debug(&current, body, &anchors).unwrap().into();
            let carried = carries
                .bind(&current, row.source().identity, body, row.code_identity(), &anchors)
                .expect("a body whose anchors bind");
            assert_eq!(carried, fresh, "round {round}, body {position}: carried origins differ from a fresh rebase");
            match round {
                // Nothing changed: the carry answers with the same roster.
                1 => assert!(carried.same_storage(&previous[position]), "body {position} must be carried"),
                // Every line moved: the origins are bound again.
                2 => assert!(!carried.same_storage(&previous[position]), "body {position} must be rebound"),
                _ => {}
            }
            if position == 0 {
                current_round.clear();
            }
            current_round.push(carried);
        }
        previous = std::mem::take(&mut current_round);
    }
}
