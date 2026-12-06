use rustydream_protocol::{
    inventory::OUTER_SELECTOR_INVENTORY_516_1687,
    session::{
        IDLE_DEADLINE_LAYER_516_1687, IdleDeadlineLayer, application_idle_deadline_ms_516_1687,
    },
};
use serde::Deserialize;
use std::{fs, path::PathBuf};

#[derive(Debug, Deserialize)]
struct Manifest {
    target: String,
    method: String,
    socket_wait: SocketWait,
    negative_boundaries: NegativeBoundaries,
    classification: String,
    claim_boundary: String,
}

#[derive(Debug, Deserialize)]
struct SocketWait {
    symbol: String,
    rva: String,
    winsock_import: String,
    interpretation: String,
}

#[derive(Debug, Deserialize)]
struct NegativeBoundaries {
    wire_keepalive_selector_in_inventory: bool,
    application_keepalive_in_300_second_capture: bool,
    timeout_specific_disconnect_code_recovered: bool,
    per_client_idle_configuration_recovered: bool,
    timer_or_select_path_linked_to_game_session_disconnect: bool,
}

#[test]
fn idle_deadline_is_documented_as_host_policy_not_a_missing_selector() {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../docs/idle-policy-static-516.1687.json");
    let manifest: Manifest = serde_json::from_slice(&fs::read(path).expect("idle manifest"))
        .expect("valid idle manifest");

    assert_eq!(manifest.target, "516.1687");
    assert!(manifest.method.contains("offline"));
    assert_eq!(manifest.socket_wait.rva, "0x2bab20");
    assert!(manifest.socket_wait.symbol.contains("WaitForSocketIO"));
    assert!(manifest.socket_wait.winsock_import.contains("select"));
    assert!(manifest.socket_wait.interpretation.contains("event-loop"));
    assert_eq!(
        manifest.classification,
        "host_operational_policy_not_wire_protocol"
    );
    assert!(manifest.claim_boundary.contains("does not claim"));

    let negative = manifest.negative_boundaries;
    assert!(!negative.wire_keepalive_selector_in_inventory);
    assert!(!negative.application_keepalive_in_300_second_capture);
    assert!(!negative.timeout_specific_disconnect_code_recovered);
    assert!(!negative.per_client_idle_configuration_recovered);
    assert!(!negative.timer_or_select_path_linked_to_game_session_disconnect);

    // A protocol keepalive cannot silently appear without updating both the
    // canonical selector inventory and this reviewed completion manifest.
    assert!(OUTER_SELECTOR_INVENTORY_516_1687.iter().all(|entry| {
        !entry.name.to_ascii_lowercase().contains("keepalive")
            && !entry.name.to_ascii_lowercase().contains("heartbeat")
    }));
    assert_eq!(application_idle_deadline_ms_516_1687(), None);
    assert_eq!(
        IDLE_DEADLINE_LAYER_516_1687,
        IdleDeadlineLayer::HostOperationalPolicy
    );
}
