mod common;

use rustydream_protocol::{
    packet::{ClientPacket, ServerDecodeContext, ServerPacket, StatefulServerDecoder},
    resources::{decode_resource_content_payload, decode_resource_request},
    transport::decode_encrypted_server_frame,
    ui::{decode_browser_content, decode_targeted_output},
    world::{
        AreaComposition, AreaInstanceAppearance, TileAppearanceOperation, WorldStreamState,
        decode_appearance_assignment, encode_area_composition,
    },
};

#[test]
fn fixed_size_packets_reject_every_truncation() {
    common::every_truncation(&[0; 9], |input| {
        assert!(decode_appearance_assignment(input).is_err());
    });
    common::every_truncation(&[0; 13], |input| {
        assert!(decode_resource_request(input).is_err());
    });
}

#[test]
fn delimited_packets_reject_missing_or_extra_structure() {
    for malformed in [&b"html"[..], &b"html\0options"[..], &b"html\0options\0"[..]] {
        assert!(decode_browser_content(malformed).is_err());
    }
    for malformed in [
        &b"text"[..],
        &b"text\0control"[..],
        &b"text\0control\0tail"[..],
    ] {
        assert!(decode_targeted_output(malformed).is_err());
    }
}

#[test]
fn encrypted_and_resource_frames_reject_truncation() {
    let encrypted = rustydream_protocol::transport::encode_encrypted_server_frame(
        0x0027,
        b"hello\0",
        0x1234_5678,
    )
    .unwrap();
    common::every_truncation(&encrypted, |input| {
        assert!(decode_encrypted_server_frame(input, 0x1234_5678, 1024).is_err());
    });

    let content = rustydream_protocol::resources::encode_resource_content_payload(7, b"hello");
    common::every_truncation(&content[..20], |input| {
        assert!(decode_resource_content_payload(input).is_err());
    });
}

#[test]
fn public_server_dispatch_rejects_fixed_shape_truncation_and_trailing_bytes() {
    let phase_two = common::hex(
        "00000100000100000000000040a100000402ea01000000436f6d6d616e647300ff9706000004020000",
    );
    let fixtures: Vec<(u16, Vec<u8>)> = vec![
        (0x0000, vec![0, 0]),
        (0x0009, vec![0; 9]),
        (0x003b, phase_two),
        (0x00ef, vec![0xff, 0xff, 0xff, 0xff, 0, 0, 0]),
        (0x003e, vec![0; 24]),
        (0x006d, vec![0; 9]),
        (0x00c8, vec![32, 0, 32, 0, 0, 0]),
        (0x0071, vec![0; 4]),
    ];
    for (kind, payload) in fixtures {
        ServerPacket::decode(kind, &payload)
            .unwrap_or_else(|error| panic!("valid fixture 0x{kind:04x} failed: {error}"));
        common::every_truncation(&payload, |truncated| {
            assert!(
                ServerPacket::decode(kind, truncated).is_err(),
                "0x{kind:04x}"
            );
        });
        let mut overlong = payload;
        overlong.push(0);
        assert!(
            ServerPacket::decode(kind, &overlong).is_err(),
            "0x{kind:04x}"
        );
    }

    // 0x0038 has two statically proven forms: the reference alone, or the
    // reference followed by four signed pixel-bound words.
    for invalid_len in [0, 1, 2, 3, 5, 6, 7, 8, 9, 10, 11, 13] {
        assert!(
            ServerPacket::decode(0x0038, &vec![0; invalid_len]).is_err(),
            "0x0038 length {invalid_len}"
        );
    }
    for invalid_len in [0, 1, 2, 3, 5, 6, 7, 9] {
        assert!(
            ServerPacket::decode(0x0037, &vec![0; invalid_len]).is_err(),
            "0x0037 length {invalid_len}"
        );
    }
}

#[test]
fn public_dispatch_rejects_impossible_counts_and_resource_limits() {
    assert!(ServerPacket::decode(0x000e, &[1, 0, 0, 0]).is_err());
    assert!(ServerPacket::decode(0x0076, &[1, 4, 9]).is_err());
    let alert = [0, 0, 0, 0, 0, 0, 2, 0, b'A', 0];
    assert!(ServerPacket::decode(0x0092, &alert).is_err());

    let metadata =
        rustydream_protocol::resources::encode_resource_metadata_payload(7, "probe.txt", 1024)
            .unwrap();
    assert!(
        ServerPacket::decode_with_context(
            0x009f,
            &metadata,
            ServerDecodeContext {
                maximum_resource_len: 16,
                ..ServerDecodeContext::default()
            },
        )
        .is_err()
    );
}

#[test]
fn stateful_dispatch_rejects_every_truncated_context_payload_transactionally() {
    let area = encode_area_composition(&AreaComposition {
        instance_operations: vec![
            TileAppearanceOperation::Appearance(1),
            TileAppearanceOperation::RepeatPrevious {
                additional_minus_one: 2,
            },
        ],
        mappings: vec![AreaInstanceAppearance {
            instance_id: 1,
            appearance_id: 0,
        }],
    })
    .unwrap();
    for end in 0..area.len() {
        let mut decoder = StatefulServerDecoder::new(
            WorldStreamState::with_default_limit([2, 2, 1]).unwrap(),
            ServerDecodeContext::default(),
        );
        assert!(decoder.decode(0x0020, &area[..end]).is_err());
    }

    let bootstrap = common::hex("010000000000000000000000");
    for end in 0..bootstrap.len() {
        let mut decoder = StatefulServerDecoder::new(
            WorldStreamState::with_default_limit([1, 1, 1]).unwrap(),
            ServerDecodeContext::default(),
        );
        assert!(decoder.decode(0x0008, &bootstrap[..end]).is_err());
        assert!(!decoder.world().has_atom(1));
    }
}

#[test]
fn delimited_and_client_dispatch_matrix_uses_public_entry_points() {
    let server_fixtures: Vec<(u16, &[u8])> = vec![
        (0x0027, b"text\0"),
        (0x00a7, b"text\0control\0"),
        (0x00a8, b"control\0property=value\0"),
        (0x0084, b"html\0window=x\0\0"),
        (0x00fe, b"\x01\0\0\0name.dmi\0"),
        (0x0062, b"title\0default\0help\0\x03\0\0\0\x04\0\x05\0\0\0"),
        (0x0092, b"\x07\0\0\0help\0title\0\x01\0OK\0"),
    ];
    for (kind, payload) in server_fixtures {
        ServerPacket::decode(kind, payload).unwrap();
        common::every_truncation(payload, |truncated| {
            assert!(
                ServerPacket::decode(kind, truncated).is_err(),
                "0x{kind:04x}"
            );
        });
    }

    let client_fixtures: Vec<(u16, &[u8])> = vec![
        (0x000b, &[0; 4]),
        (0x000d, &[0; 2]),
        (0x003c, &[0; 4]),
        (0x009f, &[0; 13]),
        (0x0092, b"\x01\0\0\0OK\0"),
        (0x0062, b"\x02text\0\x01\0\0\0"),
    ];
    for (kind, payload) in client_fixtures {
        ClientPacket::decode(kind, payload).unwrap();
        common::every_truncation(payload, |truncated| {
            assert!(
                ClientPacket::decode(kind, truncated).is_err(),
                "0x{kind:04x}"
            );
        });
        let mut overlong = payload.to_vec();
        overlong.push(0xff);
        assert!(
            ClientPacket::decode(kind, &overlong).is_err(),
            "0x{kind:04x}"
        );
    }
}
