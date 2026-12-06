use std::panic::{AssertUnwindSafe, catch_unwind};

use rustydream_protocol::{
    inventory::{Direction, OUTER_SELECTOR_INVENTORY_516_1687},
    packet::{ClientPacket, OutboundServerBuilder, RawPacket, ServerPacket},
    transport::{
        DEFAULT_MAX_FRAME_LEN, decode_encrypted_client_frame, encode_encrypted_client_frame,
    },
};

fn hostile_payloads(selector: u16) -> Vec<Vec<u8>> {
    vec![
        vec![],
        vec![0],
        vec![0xff],
        vec![0, 0],
        vec![0xff, 0xff],
        vec![0; 8],
        vec![0xff; 8],
        vec![selector as u8; 31],
        {
            let mut value = vec![0; 17];
            value[..4].copy_from_slice(&u32::MAX.to_le_bytes());
            value
        },
        {
            let mut value = vec![0; 257];
            value[..2].copy_from_slice(&u16::MAX.to_le_bytes());
            value
        },
    ]
}

#[test]
fn every_selector_rejects_or_round_trips_deterministic_hostile_boundaries() {
    // Keep this pin in sync with the 516.1687 inventory. The inventory gained
    // three selectors; leaving the old count here prevented the workspace
    // verification matrix from exercising any selector at all.
    assert_eq!(OUTER_SELECTOR_INVENTORY_516_1687.len(), 54);
    for entry in OUTER_SELECTOR_INVENTORY_516_1687 {
        for payload in hostile_payloads(entry.selector) {
            match entry.direction {
                Direction::ClientToServer => {
                    let result = catch_unwind(AssertUnwindSafe(|| {
                        ClientPacket::decode(entry.selector, &payload)
                    }));
                    assert!(
                        result.is_ok(),
                        "client selector {:#06x} panicked",
                        entry.selector
                    );
                    if let Ok(packet) = result.unwrap() {
                        assert_eq!(packet.kind(), entry.selector);
                        if let ClientPacket::Unknown(raw) = packet {
                            assert_eq!(raw.payload, payload);
                        }
                    }
                }
                Direction::ServerToClient => {
                    let result = catch_unwind(AssertUnwindSafe(|| {
                        ServerPacket::decode(entry.selector, &payload)
                    }));
                    assert!(
                        result.is_ok(),
                        "server selector {:#06x} panicked",
                        entry.selector
                    );
                    if let Ok(packet) = result.unwrap() {
                        assert_eq!(packet.kind(), entry.selector);
                        if let ServerPacket::Unknown(raw) = &packet {
                            assert_eq!(raw.payload, payload);
                            continue;
                        }
                        let encoded = packet.encode_payload().expect("decoded packet must encode");
                        let decoded = ServerPacket::decode(entry.selector, &encoded)
                            .expect("encoded packet must decode");
                        assert_eq!(
                            decoded.encode_payload().unwrap(),
                            encoded,
                            "non-canonical round trip for {:#06x}",
                            entry.selector
                        );
                    }
                }
            }
        }
    }
}

#[test]
fn transport_fragmentation_coalescing_and_sequence_wrap_are_total() {
    let key = 0x5488_e1c8;
    let sequences = [u16::MAX - 1, u16::MAX, 0, 1];
    let mut coalesced = Vec::new();
    for (sequence, payload) in sequences
        .into_iter()
        .zip([b"a".as_slice(), b"bc", b"", b"tail"])
    {
        let frame = encode_encrypted_client_frame(sequence, 0x0081, payload, key).unwrap();
        for end in 0..frame.len() {
            let fragment = &frame[..end];
            let result = catch_unwind(AssertUnwindSafe(|| {
                decode_encrypted_client_frame(fragment, key, DEFAULT_MAX_FRAME_LEN)
            }));
            assert!(result.is_ok());
            assert!(result.unwrap().is_err());
        }
        let (decoded_sequence, kind, decoded, tail) =
            decode_encrypted_client_frame(&frame, key, DEFAULT_MAX_FRAME_LEN).unwrap();
        assert_eq!(
            (decoded_sequence, kind, decoded.as_slice(), tail),
            (sequence, 0x0081, payload, &[][..])
        );
        coalesced.extend_from_slice(&frame);
    }
    let mut remaining = coalesced.as_slice();
    for sequence in sequences {
        let (_, _, _, tail) =
            decode_encrypted_client_frame(remaining, key, DEFAULT_MAX_FRAME_LEN).unwrap();
        let consumed = remaining.len() - tail.len();
        let (actual, _, _, _) =
            decode_encrypted_client_frame(&remaining[..consumed], key, DEFAULT_MAX_FRAME_LEN)
                .unwrap();
        assert_eq!(actual, sequence);
        remaining = tail;
    }
    assert!(remaining.is_empty());
}

#[test]
fn failed_stateful_server_encoding_is_transactional_and_unknowns_are_lossless() {
    let mut outbound = OutboundServerBuilder::new();
    let protected = ServerPacket::Unknown(RawPacket {
        kind: 0x00fe,
        payload: b"hostile",
    });
    assert!(outbound.encode(&protected).is_err());
    assert!(!outbound.is_resource_registered(0));

    let unknown = ServerPacket::decode(0x7ffe, b"lossless\0\xff").unwrap();
    assert_eq!(unknown.kind(), 0x7ffe);
    assert_eq!(unknown.encode_payload().unwrap(), b"lossless\0\xff");
}
