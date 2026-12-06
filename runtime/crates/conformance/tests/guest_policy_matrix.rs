use serde::Deserialize;
use std::{fs, path::PathBuf};

#[derive(Debug, Deserialize)]
struct MatrixResult {
    name: String,
    success: bool,
    exit_code: i32,
    stdout: String,
}

fn workspace_root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..")
}

#[test]
fn retained_guest_matrix_proves_policy_rejection_not_wire_acceptance() {
    let root = workspace_root();
    let summary_path = root.join("captures/guest-phase-one-516.1687/summary.json");
    let results: Vec<MatrixResult> =
        serde_json::from_slice(&fs::read(summary_path).expect("retained guest summary"))
            .expect("valid guest summary JSON");

    assert_eq!(results.len(), 9);
    let control = results
        .iter()
        .find(|result| result.name == "nonguest-control")
        .expect("non-guest control");
    assert!(control.success);
    assert_eq!(control.exit_code, 0);
    let control_output = fs::read_to_string(root.join(&control.stdout)).expect("control output");
    assert!(
        control_output
            .lines()
            .any(|line| line == "type=0x0018 len=0 hex=")
    );
    assert!(
        !control_output
            .lines()
            .any(|line| line.starts_with("type=0x0000 "))
    );

    let expected_guests = [
        "guest-zero-crc",
        "guest-one-crc",
        "guest-ffffffff-crc",
        "guest-derived-lower-crc",
        "guest-derived-upper-crc",
        "guest-zero-id",
        "guest-one-id",
        "guest-max-id",
    ];
    for name in expected_guests {
        let result = results
            .iter()
            .find(|result| result.name == name)
            .unwrap_or_else(|| panic!("missing retained guest case {name}"));
        assert!(!result.success, "guest case unexpectedly accepted: {name}");
        assert_eq!(result.exit_code, 1, "guest case exit code: {name}");
        let output = fs::read_to_string(root.join(&result.stdout)).expect("guest output");
        assert_eq!(output, "type=0x0000 len=2 hex=0600\n", "guest case {name}");
    }
}
