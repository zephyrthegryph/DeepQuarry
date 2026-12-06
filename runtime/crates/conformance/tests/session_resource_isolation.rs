use rustydream_protocol::{
    packet::kind::client,
    resources::{
        ResourceExchangePayload, ResourceRequest, ResourceTransferProgress,
        ResourceTransferTracker, decode_resource_exchange_payload,
        encode_client_resource_registration_payload, encode_compressed_resource_metadata_payload,
        encode_compressed_resource_part_payload, encode_resource_request_payload,
    },
    session::{ConnectionState, InboundPacket, SessionAction, SessionPhase},
    transport::advance_interactive_sequence,
};

fn send(
    state: &mut ConnectionState,
    sequence: &mut u16,
    kind: u16,
    payload: &[u8],
) -> Result<SessionAction, rustydream_protocol::session::SessionError> {
    let result = state.accept_packet(InboundPacket {
        sequence: *sequence,
        kind,
        payload,
    });
    *sequence = advance_interactive_sequence(*sequence);
    result
}

fn activate(state: &mut ConnectionState, sequence: &mut u16, registration: u32) {
    let phase_one = hex::decode(
        "0000dea6ad04bc2c2f6473cca807ba076b5c60357e7c0031b91e3f7f42adcfe54a1339c3b53286a49f3dc647160000000000",
    )
    .unwrap();
    send(state, sequence, client::PHASE_ONE, &phase_one).unwrap();
    send(state, sequence, client::PHASE_TWO_ACK, &[]).unwrap();
    send(state, sequence, client::INPUT_STATE, &[0; 2]).unwrap();
    send(state, sequence, client::VIEW_READY, &[0; 4]).unwrap();
    send(state, sequence, client::INITIALIZATION_ACK, &[]).unwrap();
    send(
        state,
        sequence,
        client::SELECT_RESOURCE,
        &encode_client_resource_registration_payload(registration),
    )
    .unwrap();
}

#[test]
fn interleaved_sessions_keep_sequences_selection_and_reset_independent() {
    let mut sequence_a = 0x1000;
    let mut sequence_b = 0x9000;
    let mut a = ConnectionState::new(sequence_a, 2);
    let mut b = ConnectionState::new(sequence_b, 2);
    activate(&mut a, &mut sequence_a, 0);
    activate(&mut b, &mut sequence_b, 1);

    let valid = encode_resource_request_payload(ResourceRequest::for_part(0x1111, 1));
    assert!(matches!(
        send(&mut a, &mut sequence_a, client::RESOURCE_REQUEST, &valid).unwrap(),
        SessionAction::RequestResource {
            registration: 0,
            ..
        }
    ));
    assert!(matches!(
        send(&mut b, &mut sequence_b, client::RESOURCE_REQUEST, &valid).unwrap(),
        SessionAction::RequestResource {
            registration: 1,
            ..
        }
    ));

    let mut malformed = ResourceRequest::for_part(0x1111, 1);
    malformed.reserved_prefix = 1;
    assert!(
        send(
            &mut a,
            &mut sequence_a,
            client::RESOURCE_REQUEST,
            &encode_resource_request_payload(malformed),
        )
        .is_err()
    );
    assert_eq!(a.selected_resource(), Some(0));
    assert_eq!(b.selected_resource(), Some(1));
    assert_eq!(b.expected_sequence(), sequence_b);

    a.begin_close();
    let reconnect_sequence = 0x4444;
    let fresh = ConnectionState::new(reconnect_sequence, 2);
    assert_eq!(fresh.phase(), SessionPhase::AwaitPhaseOne);
    assert_eq!(fresh.expected_sequence(), reconnect_sequence);
    assert_eq!(fresh.selected_resource(), None);
}

#[test]
fn interleaved_transfers_do_not_share_progress_or_restart_state() {
    fn tracker(id: u32) -> ResourceTransferTracker {
        let metadata =
            encode_compressed_resource_metadata_payload(id, 3, 20, "resources", 6).unwrap();
        ResourceTransferTracker::from_metadata(
            decode_resource_exchange_payload(&metadata, 1024).unwrap(),
            1024,
        )
        .unwrap()
    }
    fn part(id: u32, index: u32, bytes: &[u8]) -> Vec<u8> {
        encode_compressed_resource_part_payload(id, index, 3, bytes)
    }

    let mut a = tracker(0xaaaa);
    let mut b = tracker(0xbbbb);
    let a1_bytes = part(0xaaaa, 1, b"abc");
    let ResourceExchangePayload::Content(a1) =
        decode_resource_exchange_payload(&a1_bytes, 1024).unwrap()
    else {
        unreachable!()
    };
    let b1_bytes = part(0xbbbb, 1, b"123");
    let ResourceExchangePayload::Content(b1) =
        decode_resource_exchange_payload(&b1_bytes, 1024).unwrap()
    else {
        unreachable!()
    };
    a.accept(a1).unwrap();
    b.accept(b1).unwrap();
    a.interrupt();

    let b2_bytes = part(0xbbbb, 2, b"456");
    let ResourceExchangePayload::Content(b2) =
        decode_resource_exchange_payload(&b2_bytes, 1024).unwrap()
    else {
        unreachable!()
    };
    b.accept(b2).unwrap();
    assert_eq!(b.progress(), ResourceTransferProgress::Complete);
    assert_eq!(a.progress(), ResourceTransferProgress::Interrupted);
    assert!(a.accept(b1).is_err());

    let metadata =
        encode_compressed_resource_metadata_payload(0xaaaa, 3, 20, "resources", 6).unwrap();
    a.restart_from_metadata(
        decode_resource_exchange_payload(&metadata, 1024).unwrap(),
        1024,
    )
    .unwrap();
    assert!(matches!(
        a.progress(),
        ResourceTransferProgress::AwaitingPart { next_part: 1, .. }
    ));
    assert_eq!(b.progress(), ResourceTransferProgress::Complete);
}
