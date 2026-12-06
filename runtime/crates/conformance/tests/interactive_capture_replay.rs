use rustydream_conformance::{Capture, Direction};
use rustydream_protocol::{
    input::ClientCommand,
    packet::{ClientPacket, ServerPacket},
    transport::{
        DEFAULT_MAX_FRAME_LEN, RunsubState, add_server_key_contribution,
        decode_encrypted_client_frame, decode_encrypted_client_phase_one,
        decode_encrypted_server_frame, decode_interactive_client_handshake,
        decode_interactive_server_handshake_plaintext, recover_interactive_key,
    },
};

#[test]
fn complete_interactive_capture_replays_through_public_dispatch() {
    let capture: Capture = serde_json::from_str(include_str!(
        "../../../captures/official-516.1687-interactive-matrix.json"
    ))
    .unwrap();
    capture.validate().unwrap();
    let client = capture
        .directional_bytes(Direction::ClientToServer)
        .unwrap();
    let server = capture
        .directional_bytes(Direction::ServerToClient)
        .unwrap();

    let (hello, client_tail) = decode_interactive_client_handshake(&client).unwrap();
    let initial_key = recover_interactive_key(
        hello.encryption_key_modified,
        hello.minimum_version,
        hello.byond_version,
    );
    let server_hello_len = u16::from_be_bytes([server[2], server[3]]) as usize;
    let mut cipher = RunsubState::new(initial_key, 0);
    let plaintext = cipher
        .decrypt_message(&server[4..4 + server_hello_len])
        .unwrap();
    let server_hello = decode_interactive_server_handshake_plaintext(&plaintext).unwrap();
    let session_key = add_server_key_contribution(initial_key, server_hello.key_contribution);

    let (_, phase_one, mut tail) =
        decode_encrypted_client_phase_one(client_tail, session_key, DEFAULT_MAX_FRAME_LEN).unwrap();
    ClientPacket::decode(0x001a, &phase_one).unwrap();
    let mut movements = 0;
    let mut typed_verbs = 0;
    let mut prompt_replies = 0;
    let mut alert_replies = 0;
    while !tail.is_empty() {
        let (_, kind, payload, rest) =
            decode_encrypted_client_frame(tail, session_key, DEFAULT_MAX_FRAME_LEN).unwrap();
        match ClientPacket::decode(kind, &payload).unwrap() {
            ClientPacket::Command(ClientCommand::Movement(_)) => movements += 1,
            ClientPacket::Command(ClientCommand::Verb(_)) => typed_verbs += 1,
            ClientPacket::PromptReply(_) => prompt_replies += 1,
            ClientPacket::AlertReply(_) => alert_replies += 1,
            _ => {}
        }
        tail = rest;
    }
    assert_eq!(
        (movements, typed_verbs, prompt_replies, alert_replies),
        (4, 2, 1, 1)
    );

    let mut tail = &server[4 + server_hello_len..];
    let mut dispatched = 0;
    while !tail.is_empty() {
        let (kind, payload, rest) =
            decode_encrypted_server_frame(tail, session_key, DEFAULT_MAX_FRAME_LEN).unwrap();
        ServerPacket::decode(kind, &payload).unwrap_or_else(|error| {
            panic!(
                "server packet #{dispatched} kind {kind:#06x} len {}: {error}",
                payload.len()
            )
        });
        dispatched += 1;
        tail = rest;
    }
    assert!(dispatched >= 30);
}
