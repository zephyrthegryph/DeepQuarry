use std::{collections::BTreeMap, fs, path::PathBuf};

use rustydream_protocol::{
    codec::WireDecode,
    input::{MouseCommand, MouseOperation, MouseTargetShape, OfficialMouseProc5161687},
    session::SessionAction,
    typed_value::OwnedClientTypedValue,
};
use serde::Deserialize;

#[derive(Debug, Deserialize)]
struct Manifest {
    target: String,
    direction: String,
    outer_selector: u16,
    completion_result: String,
    wire_layout: Vec<Field>,
    operations: Operations,
    producer_slots: ProducerSlots,
    receiver_boundary: ReceiverBoundary,
    retained_evidence: Vec<String>,
    unresolved: Vec<String>,
}

#[test]
fn official_one_target_receiver_projection_is_bounded_to_proven_proc_arguments() {
    let action = SessionAction::Mouse {
        command_reference: 0xbeef,
        operation: MouseOperation::Click,
        target_reference_kind: 1,
        target_reference_payload: 7,
        values: vec![
            OwnedClientTypedValue::Text(b"location".to_vec()),
            OwnedClientTypedValue::Text(b"control".to_vec()),
            OwnedClientTypedValue::Text(b"params".to_vec()),
            OwnedClientTypedValue::Text(b"ignored".to_vec()),
        ],
    };
    assert_eq!(
        action.official_mouse_proc_516_1687(),
        Some(OfficialMouseProc5161687::Click)
    );
    assert_eq!(action.mouse_target_reference().unwrap().kind, 1);
    assert!(matches!(
        action.official_mouse_argument_516_1687(0),
        Some(OwnedClientTypedValue::Text(value)) if value == b"location"
    ));
    assert!(action.official_mouse_argument_516_1687(3).is_none());

    let unresolved = SessionAction::Mouse {
        command_reference: 0xffff,
        operation: MouseOperation::MouseOver,
        target_reference_kind: 1,
        target_reference_payload: 7,
        values: Vec::new(),
    };
    assert_eq!(unresolved.official_mouse_proc_516_1687(), None);
    assert!(unresolved.official_mouse_argument_516_1687(0).is_none());

    for operation in [
        MouseOperation::MouseOver,
        MouseOperation::MouseMove,
        MouseOperation::MouseWheel,
    ] {
        let action = SessionAction::Mouse {
            command_reference: 0xffff,
            operation,
            target_reference_kind: 1,
            target_reference_payload: 0,
            values: Vec::new(),
        };
        assert_eq!(action.official_mouse_proc_516_1687(), None);
        assert!(action.official_mouse_argument_516_1687(0).is_none());
    }
}

#[derive(Debug, Deserialize)]
struct Field {
    name: String,
    offset: usize,
    width: Option<usize>,
    encoding: String,
    status: String,
}

#[derive(Debug, Deserialize)]
struct Operations {
    one_target: Vec<u16>,
    source_and_target: Vec<u16>,
    wheel_operation: u16,
    official_receiver_procs: BTreeMap<String, String>,
}

#[derive(Debug, Deserialize)]
struct ProducerSlots {
    one_target: Vec<String>,
    source_and_target: Vec<String>,
    wheel: Vec<String>,
}

#[derive(Debug, Deserialize)]
struct ReceiverBoundary {
    target: String,
    one_target_arguments: String,
    command_reference: String,
}

#[derive(Debug, Deserialize)]
struct StaticBoundary {
    target: String,
    corrected_provenance: CorrectedProvenance,
    receiver_boundary: StaticReceiverBoundary,
    claim_boundary: String,
}

#[derive(Debug, Deserialize)]
struct CorrectedProvenance {
    classification: String,
    proof: String,
}

#[derive(Debug, Deserialize)]
struct StaticReceiverBoundary {
    successful_official_observations: Vec<u16>,
    unobserved_operations: Vec<u16>,
    hover_enter_exit_sequence: String,
}

#[test]
fn client_dispatch_tables_are_not_promoted_to_official_receiver_semantics() {
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..");
    let audit: StaticBoundary = serde_json::from_slice(
        &fs::read(root.join("docs/mouse-op9-28-30-static-boundary-516.1687.json")).unwrap(),
    )
    .unwrap();
    assert_eq!(audit.target, "516.1687");
    assert!(
        audit
            .corrected_provenance
            .classification
            .contains("client event")
    );
    assert!(
        audit
            .corrected_provenance
            .proof
            .contains("outbound record builders")
    );
    assert_eq!(
        audit.receiver_boundary.successful_official_observations,
        [3, 4, 5, 6]
    );
    assert_eq!(audit.receiver_boundary.unobserved_operations, [9, 28, 30]);
    assert_eq!(
        audit.receiver_boundary.hover_enter_exit_sequence,
        "unresolved on DreamDaemon"
    );
    assert!(audit.claim_boundary.contains("no OfficialMouseProc"));
}

#[test]
fn corrected_mouse_manifest_matches_executable_516_1687_grammar() {
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..");
    let manifest: Manifest = serde_json::from_slice(
        &fs::read(root.join("docs/mouse-command-completion-516.1687.json")).unwrap(),
    )
    .unwrap();
    assert_eq!(manifest.target, "516.1687");
    assert_eq!(manifest.direction, "client_to_server");
    assert_eq!(manifest.outer_selector, 2);
    assert!(
        manifest
            .completion_result
            .contains("wire_envelope_complete")
    );
    assert_eq!(
        manifest
            .wire_layout
            .iter()
            .map(|field| field.name.as_str())
            .collect::<Vec<_>>(),
        [
            "operation",
            "command_reference",
            "target_reference_kind",
            "target_reference_payload",
            "value_count",
            "values"
        ]
    );
    assert_eq!(
        manifest
            .wire_layout
            .iter()
            .map(|field| field.offset)
            .collect::<Vec<_>>(),
        [0, 2, 4, 5, 9, 10]
    );
    assert_eq!(manifest.wire_layout[0].width, Some(2));
    assert_eq!(manifest.wire_layout[3].width, Some(4));
    assert_eq!(manifest.wire_layout[5].width, None);
    assert!(
        manifest
            .wire_layout
            .iter()
            .all(|field| !field.encoding.is_empty() && !field.status.is_empty())
    );

    for raw in manifest.operations.one_target {
        assert_eq!(
            MouseOperation::from(raw).target_shape(),
            MouseTargetShape::OneTarget
        );
    }
    for raw in manifest.operations.source_and_target {
        assert_eq!(
            MouseOperation::from(raw).target_shape(),
            MouseTargetShape::SourceAndTarget
        );
    }
    assert_eq!(
        MouseOperation::from(manifest.operations.wheel_operation),
        MouseOperation::MouseWheel
    );
    assert_eq!(
        manifest
            .operations
            .official_receiver_procs
            .get("3")
            .map(String::as_str),
        Some("Click")
    );
    assert_eq!(
        manifest
            .operations
            .official_receiver_procs
            .get("6")
            .map(String::as_str),
        Some("MouseDown")
    );
    assert_eq!(
        manifest.producer_slots.one_target,
        [
            "target",
            "icon_x",
            "icon_y",
            "button_modifiers",
            "control",
            "params"
        ]
    );
    assert_eq!(manifest.producer_slots.source_and_target.len(), 6);
    assert_eq!(manifest.producer_slots.wheel.len(), 4);
    assert!(manifest.receiver_boundary.target.contains("proc src"));
    assert!(
        manifest
            .receiver_boundary
            .one_target_arguments
            .contains("first three")
    );
    assert!(
        manifest
            .receiver_boundary
            .command_reference
            .contains("0000 and beef")
    );
    assert_eq!(manifest.unresolved.len(), 4);
    for evidence in manifest.retained_evidence {
        assert!(root.join(evidence).is_file());
    }

    let payload = [
        3, 0, 0xff, 0xff, 1, 0, 0, 0, 0, 3, 2, b'l', 0, 2, b'c', 0, 2, b'p', 0,
    ];
    let decoded = MouseCommand::decode_exact(&payload).unwrap();
    assert_eq!(decoded.operation_kind(), MouseOperation::Click);
    assert_eq!(decoded.command_reference, 0xffff);
    assert_eq!(decoded.target_reference_kind, 1);
    assert_eq!(decoded.target_reference_payload, 0);
    assert_eq!(decoded.typed_values().unwrap().len(), 3);
}
