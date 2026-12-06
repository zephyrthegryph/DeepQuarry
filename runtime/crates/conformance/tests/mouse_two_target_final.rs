use rustydream_protocol::{codec::WireDecode, input::MouseCommand};
use serde::Deserialize;
use std::{fs, path::PathBuf};

#[derive(Debug, Deserialize)]
struct Evidence {
    target: String,
    server_identity_traffic: IdentityTraffic,
    probes: Vec<Probe>,
    semantic_correction: String,
    two_target_boundary: String,
    processes: Vec<Process>,
}

#[derive(Debug, Deserialize)]
struct IdentityTraffic {
    appearance_ids: Vec<u32>,
    table_a_assignment_0009_frames: Vec<String>,
    conclusion: String,
}

#[derive(Debug, Deserialize)]
struct Probe {
    label: String,
    payload_hex: String,
    result: Option<String>,
}

#[derive(Debug, Deserialize)]
struct Process {
    stopped_exact_pid: bool,
}

#[test]
fn final_official_campaign_preserves_the_two_target_evidence_boundary() {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../captures/headless-mouse-two-target-final-516.1687/evidence.json");
    let evidence: Evidence = serde_json::from_slice(&fs::read(path).expect("mouse evidence"))
        .expect("valid mouse evidence");
    assert_eq!(evidence.target, "516.1687");
    assert_eq!(evidence.server_identity_traffic.appearance_ids, [8, 9]);
    assert_eq!(
        evidence
            .server_identity_traffic
            .table_a_assignment_0009_frames,
        ["000000000500000000", "000000000500000000"]
    );
    assert!(
        evidence
            .server_identity_traffic
            .conclusion
            .contains("only index 0")
    );
    assert!(evidence.semantic_correction.contains("MouseEntered"));
    assert!(evidence.two_target_boundary.contains("no genuine second"));
    assert!(
        evidence
            .processes
            .iter()
            .all(|process| process.stopped_exact_pid)
    );

    let op8 = evidence
        .probes
        .iter()
        .find(|probe| probe.label == "op8-index0")
        .expect("op8 observation");
    assert!(
        op8.result
            .as_deref()
            .is_some_and(|result| result.starts_with("MouseEntered|src=LEFT"))
    );
    let decoded = hex::decode(&op8.payload_hex).expect("payload hex");
    let command = MouseCommand::decode_exact(&decoded).expect("typed mouse packet");
    // Raw operation 8 has a client-producer label, but no singular official
    // receiver proc projection: the observed receiver behavior is stateful.
    assert_eq!(command.operation, 8);
    assert_eq!(
        command.operation_kind().official_receiver_proc_516_1687(),
        None
    );

    for label in [
        "op7-index0",
        "op29-index0",
        "op7-index1-candidate",
        "op29-index1-candidate",
    ] {
        assert_eq!(
            evidence
                .probes
                .iter()
                .find(|probe| probe.label == label)
                .unwrap()
                .result,
            None,
            "{label} remains a negative observation"
        );
    }
}
