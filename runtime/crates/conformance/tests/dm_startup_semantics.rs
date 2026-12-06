use serde::Deserialize;
use std::{collections::BTreeSet, fs, path::PathBuf};

#[derive(Debug, Deserialize)]
struct LocalAssertions {
    format_version: u32,
    evidence: String,
    observations: Vec<(String, String)>,
}

#[derive(Debug, Deserialize)]
struct OracleManifest {
    format_version: u32,
    status: String,
    byond_version: String,
    probes: Vec<OracleProbe>,
}

#[derive(Debug, Deserialize)]
struct OracleProbe {
    label: String,
    reason: String,
}

fn fixture_dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../fixtures/byond-516/dm-startup-semantics")
}

fn emitted_labels(source: &str) -> BTreeSet<String> {
    source
        .lines()
        .filter_map(|line| {
            let tail = line.trim().strip_prefix("emit(\"")?;
            Some(tail.split_once('\"')?.0.to_owned())
        })
        .collect()
}

#[test]
fn startup_semantics_fixture_has_complete_disjoint_manifests() {
    let root = fixture_dir();
    let source = fs::read_to_string(root.join("startup_semantics.dm")).unwrap();
    let local: LocalAssertions =
        serde_json::from_str(&fs::read_to_string(root.join("locally-asserted.json")).unwrap())
            .unwrap();
    let oracle: OracleManifest =
        serde_json::from_str(&fs::read_to_string(root.join("oracle-needed.json")).unwrap())
            .unwrap();

    assert_eq!(local.format_version, 1);
    assert_eq!(oracle.format_version, 1);
    assert_eq!(oracle.status, "pending_official_run");
    assert_eq!(oracle.byond_version, "516.1687");
    assert_eq!(
        local.evidence,
        "language_contract_or_existing_516_1687_oracle"
    );

    let emitted = emitted_labels(&source);
    let local_labels: BTreeSet<_> = local
        .observations
        .iter()
        .map(|(label, value)| {
            assert!(!value.is_empty(), "local assertion {label} has no value");
            label.clone()
        })
        .collect();
    let oracle_labels: BTreeSet<_> = oracle
        .probes
        .iter()
        .map(|probe| {
            assert!(
                !probe.reason.trim().is_empty(),
                "oracle probe {} has no reason",
                probe.label
            );
            probe.label.clone()
        })
        .collect();

    assert!(local_labels.is_disjoint(&oracle_labels));
    assert_eq!(
        emitted,
        local_labels.union(&oracle_labels).cloned().collect()
    );
}

#[test]
fn fixture_covers_every_startup_semantics_family() {
    let source = fs::read_to_string(fixture_dir().join("startup_semantics.dm")).unwrap();
    for required in [
        "list.numeric.",
        "list.assoc.",
        "list.alias.",
        "text2num.",
        "copytext.",
        "round.",
        "dispatch.child.",
        "dispatch.parent.",
        "init.global.",
        "init.base.",
        "init.child.",
        "scheduler.spawn0",
        "scheduler.spawn_negative",
        "scheduler.spawn_fractional",
        "scheduler.after_sleep0",
        "scheduler.after_sleep_fractional",
    ] {
        assert!(
            source.contains(required),
            "missing semantic family {required}"
        );
    }
}
