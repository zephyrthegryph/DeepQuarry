use std::collections::BTreeSet;

use rustydream_native_core::{RegexConstruction, RegexLimits, RegexObject};
use serde::Deserialize;

#[derive(Deserialize)]
struct Manifest {
    reference: Reference,
    find: FindCase,
    flag_case: FlagCase,
    replace: Vec<ReplaceCase>,
    explicit_divergences: Vec<Divergence>,
}

#[derive(Deserialize)]
struct Reference {
    object: String,
    native_procs: String,
}

#[derive(Deserialize)]
struct FindCase {
    pattern: String,
    flags: String,
    input: String,
    matches: Vec<ExpectedMatch>,
}

#[derive(Deserialize)]
struct FlagCase {
    pattern: String,
    flags: String,
    input: String,
    start: usize,
    index: usize,
    matched: String,
    next: usize,
}

#[derive(Deserialize)]
struct ExpectedMatch {
    index: usize,
    matched: String,
    groups: Vec<String>,
    next: usize,
}

#[derive(Deserialize)]
struct ReplaceCase {
    pattern: String,
    flags: String,
    input: String,
    replacement: String,
    output: String,
    count: usize,
}

#[derive(Deserialize)]
struct Divergence {
    id: String,
    opendream: String,
    rustydream: String,
}

fn manifest() -> Manifest {
    serde_json::from_str(include_str!(
        "../fixtures/regex_opendream_expectations.json"
    ))
    .expect("regex conformance manifest must be valid")
}

fn compile(pattern: &str, flags: &str) -> RegexObject {
    RegexObject::compile(
        &RegexConstruction {
            pattern: pattern.into(),
            flags: flags.into(),
        },
        RegexLimits::default(),
    )
    .expect("portable overlap case must compile")
}

#[test]
fn constructor_flags_and_find_state_match_the_portable_opendream_overlap() {
    let fixture = manifest();
    let case = fixture.flag_case;
    let mut regex = compile(&case.pattern, &case.flags);
    assert!(regex.find(&case.input, Some(case.start), None).unwrap());
    assert_eq!(regex.state().index, case.index);
    assert_eq!(regex.state().text.as_deref(), Some(case.matched.as_str()));
    assert_eq!(regex.state().next_search_position, case.next);
}

#[test]
fn global_find_resumes_and_exposes_index_match_groups_and_next() {
    let case = manifest().find;
    let mut regex = compile(&case.pattern, &case.flags);
    for expected in case.matches {
        assert!(regex.find(&case.input, None, None).unwrap());
        let state = regex.state();
        assert_eq!(state.index, expected.index);
        assert_eq!(state.text.as_deref(), Some(expected.matched.as_str()));
        assert_eq!(
            state.groups,
            expected
                .groups
                .into_iter()
                .map(Some)
                .collect::<Vec<Option<String>>>()
        );
        assert_eq!(state.next_search_position, expected.next);
    }
    assert!(!regex.find(&case.input, None, None).unwrap());
    assert_eq!(regex.state().index, 0);
    assert_eq!(regex.state().next_search_position, 0);
}

#[test]
fn replace_selects_first_or_all_from_the_global_flag() {
    for case in manifest().replace {
        let mut regex = compile(&case.pattern, &case.flags);
        let result = regex.replace(&case.input, &case.replacement).unwrap();
        assert_eq!(result.text, case.output);
        assert_eq!(result.replacements, case.count);
    }
}

#[test]
fn unsupported_or_intentionally_stricter_behavior_is_explicitly_inventoried() {
    let fixture = manifest();
    assert!(fixture.reference.object.ends_with("DreamObjectRegex.cs"));
    assert!(
        fixture
            .reference
            .native_procs
            .ends_with("DreamProcNativeRegex.cs")
    );

    let ids: BTreeSet<_> = fixture
        .explicit_divergences
        .iter()
        .map(|item| item.id.as_str())
        .collect();
    for required in [
        "find-public-vars",
        "constructor-copy",
        "flags-validation",
        "byond-escapes",
        "regex-engine",
        "unmatched-groups",
        "replace-range-and-proc",
        "replace-state",
        "index-units",
    ] {
        assert!(ids.contains(required), "missing divergence {required}");
    }
    assert!(
        fixture
            .explicit_divergences
            .iter()
            .all(|item| !item.opendream.is_empty() && !item.rustydream.is_empty())
    );
}
