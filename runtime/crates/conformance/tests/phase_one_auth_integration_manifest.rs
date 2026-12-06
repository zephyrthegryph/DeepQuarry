use rustydream_protocol::{
    initialization::{
        ClientPhaseOneIdentityDecision5161687, ClientPhaseOneIdentityRequest5161687,
        ClientPhaseOneIdentityVerifier5161687,
    },
    session::{ConnectionState, InboundPacket, SessionAction, SessionError, SessionPhase},
};
use serde::Deserialize;
use std::{fs, path::PathBuf};

#[derive(Debug, Deserialize)]
struct Manifest {
    target: String,
    selector: String,
    classification: String,
    protocol_obligations: Vec<String>,
    external_verifier_owns: Vec<String>,
    ordinary_ss13_policy: String,
    authenticated_policy: String,
    security_boundary: String,
}

struct Reject;

impl ClientPhaseOneIdentityVerifier5161687 for Reject {
    fn verify(
        &self,
        _: ClientPhaseOneIdentityRequest5161687<'_>,
    ) -> ClientPhaseOneIdentityDecision5161687 {
        ClientPhaseOneIdentityDecision5161687::RejectReasonSix
    }
}

#[test]
fn manifest_matches_the_opaque_default_and_external_rejection_contract() {
    let retained_phase_one = hex::decode(
        "0000dea6ad04bc2c2f6473cca807ba076b5c60357e7c0031b91e3f7f42adcfe54a1339c3b53286a49f3dc647160000000000",
    )
    .expect("retained phase one hex");
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../docs/phase-one-auth-integration-516.1687.json");
    let manifest: Manifest = serde_json::from_slice(&fs::read(path).expect("auth manifest"))
        .expect("valid auth manifest");
    assert_eq!(manifest.target, "516.1687");
    assert_eq!(manifest.selector, "0x001a");
    assert_eq!(
        manifest.classification,
        "external_authentication_policy_not_protocol_implementation_gap"
    );
    assert!(manifest.protocol_obligations.len() >= 5);
    assert!(manifest.external_verifier_owns.len() >= 5);
    assert!(manifest.ordinary_ss13_policy.contains("accept_packet"));
    assert!(
        manifest
            .authenticated_policy
            .contains("accept_packet_with_phase_one_verifier")
    );
    assert!(manifest.security_boundary.contains("does not"));

    let mut opaque = ConnectionState::new(0x83ce, 1);
    let action = opaque
        .accept_packet(InboundPacket {
            sequence: 0x83ce,
            kind: 0x001a,
            payload: &retained_phase_one,
        })
        .expect("ordinary opaque policy accepts a structurally valid form");
    assert!(matches!(action, SessionAction::ClientPhaseOne { .. }));
    assert_eq!(opaque.phase(), SessionPhase::AwaitPhaseTwoAck);

    let mut authenticated = ConnectionState::new(0x83ce, 1);
    assert_eq!(
        authenticated.accept_packet_with_phase_one_verifier(
            InboundPacket {
                sequence: 0x83ce,
                kind: 0x001a,
                payload: &retained_phase_one,
            },
            &Reject,
        ),
        Err(SessionError::PhaseOneIdentityRejectedReasonSix)
    );
    assert_eq!(authenticated.phase(), SessionPhase::AwaitPhaseOne);
    assert_ne!(authenticated.expected_sequence(), 0x83ce);
}
