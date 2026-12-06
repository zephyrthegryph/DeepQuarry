mod common;

use rustydream_protocol::transport::{
    ClientHandshakeCapabilities, ClientHandshakeExtension, DmbExFlag, InteractiveClientHandshake,
    InteractiveServerHandshake, PermanentPortFlag, PinnedClientCompatibilityError,
    PinnedServerHandshakeCompatibilityError, ServerHandshakeCapabilities5161687,
    add_server_key_contribution, advance_interactive_sequence, decode_encrypted_server_frame,
    decode_interactive_client_handshake_with_limit,
    decode_interactive_server_handshake_plaintext_with_limit, encode_encrypted_server_frame,
    encode_interactive_client_handshake, generate_server_handshake_padding,
    pinned_516_1687_session_key, recover_interactive_key, terminates_server_handshake_padding_one,
    terminates_server_handshake_padding_two,
};

#[test]
fn runsub_matches_published_golden_vector() {
    let mut encoder = rustydream_protocol::transport::RunsubState::new(0x1234_5678, 0);
    assert_eq!(
        encoder.encrypt_message(&[1, 2, 3]),
        common::hex("79 3f d5 06")
    );

    let mut decoder = rustydream_protocol::transport::RunsubState::new(0x1234_5678, 0);
    assert_eq!(
        decoder
            .decrypt_message(&common::hex("79 3f d5 06"))
            .unwrap(),
        [1, 2, 3]
    );
}

#[test]
fn client_handshake_extension_is_typed_bounded_and_exactly_encodable() {
    let handshake = InteractiveClientHandshake {
        byond_version: 516,
        minimum_version: 276,
        encryption_key_modified: 0x4a91_763a,
        first_sequence: 0xdb8a,
        byond_minor_version: 1687,
        extension: &[0, 0, 0xa0, 0xc0],
    };
    assert_eq!(
        handshake.extension_kind(),
        ClientHandshakeExtension::CapabilityWord {
            raw: ClientHandshakeCapabilities::PINNED_516_1687,
            trailing: &[],
        }
    );
    assert!(handshake.capabilities().unwrap().matches_pinned_516_1687());
    assert_eq!(handshake.validate_exact_pinned_516_1687(), Ok(handshake));
    assert_eq!(
        handshake.capabilities().unwrap().retained_unknown_bits(),
        ClientHandshakeCapabilities::PINNED_516_1687
    );
    assert_eq!(
        handshake
            .capabilities()
            .unwrap()
            .difference_from_pinned_516_1687(),
        0
    );
    let encoded = encode_interactive_client_handshake(handshake).unwrap();
    let (decoded, tail) = decode_interactive_client_handshake_with_limit(&encoded, 4).unwrap();
    assert_eq!(decoded, handshake);
    assert!(tail.is_empty());
    assert!(decode_interactive_client_handshake_with_limit(&encoded, 3).is_err());

    let partial = InteractiveClientHandshake {
        extension: &[1, 2, 3],
        ..handshake
    };
    assert_eq!(
        partial.extension_kind(),
        ClientHandshakeExtension::Partial(&[1, 2, 3])
    );
    assert_eq!(
        partial.validate_516_1687(),
        Err(PinnedClientCompatibilityError::MissingPinnedExtension(3))
    );

    let changed = InteractiveClientHandshake {
        extension: &[1, 0, 0xa0, 0xc0],
        ..handshake
    };
    assert_eq!(changed.validate_516_1687(), Ok(changed));
    assert_eq!(
        changed.validate_exact_pinned_516_1687(),
        Err(PinnedClientCompatibilityError::CapabilityWordMismatch(
            0xc0a0_0001
        ))
    );
    assert_eq!(
        changed
            .capabilities()
            .unwrap()
            .difference_from_pinned_516_1687(),
        1
    );
    let trailing = InteractiveClientHandshake {
        extension: &[0, 0, 0xa0, 0xc0, 0x55],
        ..handshake
    };
    assert_eq!(trailing.validate_516_1687(), Ok(trailing));
    assert_eq!(
        trailing.validate_exact_pinned_516_1687(),
        Err(PinnedClientCompatibilityError::UnexpectedTrailingExtension(
            1
        ))
    );
}

#[test]
fn target_version_and_server_flags_are_typed_without_hiding_extensions() {
    assert!(
        ServerHandshakeCapabilities5161687 {
            raw: ServerHandshakeCapabilities5161687::PINNED_OBSERVED,
        }
        .matches_pinned_observed()
    );
    let client = InteractiveClientHandshake {
        byond_version: 516,
        minimum_version: 490,
        encryption_key_modified: 0,
        first_sequence: 1,
        byond_minor_version: 1687,
        extension: b"future",
    };
    assert_eq!(client.validate_516_1687(), Ok(client));
    assert_eq!(
        InteractiveClientHandshake {
            byond_minor_version: 1688,
            ..client
        }
        .validate_516_1687(),
        Err(PinnedClientCompatibilityError::WrongMinorVersion(1688))
    );

    let mut plaintext = Vec::new();
    plaintext.extend_from_slice(&516u32.to_le_bytes());
    plaintext.extend_from_slice(&490u32.to_le_bytes());
    plaintext.extend_from_slice(&[1, 1, 0]);
    plaintext.extend_from_slice(&0x06be_b95eu32.to_le_bytes());
    plaintext.extend_from_slice(&7u32.to_le_bytes());
    plaintext.extend_from_slice(&0x69b7_216bu32.to_le_bytes());
    let server = decode_interactive_server_handshake_plaintext_with_limit(&plaintext, 1).unwrap();
    assert_eq!(server.permanent_port_flag(), PermanentPortFlag::Permanent);
    assert_eq!(server.dmb_ex_flag(), DmbExFlag::Present);
    assert!(!server.capabilities().uses_extended_ids());
    assert_eq!(server.capabilities().retained_unknown_bits(), 0);
    assert!(!server.capabilities().matches_pinned_observed());
    assert_eq!(server.validate_516_1687(), Ok(server));
    assert_eq!(
        InteractiveServerHandshake {
            is_permanent_port: 2,
            ..server
        }
        .validate_516_1687(),
        Err(PinnedServerHandshakeCompatibilityError::InvalidPermanentPortFlag(2))
    );
    assert_eq!(
        InteractiveServerHandshake {
            dmb_flags_has_ex: 3,
            ..server
        }
        .validate_516_1687(),
        Err(PinnedServerHandshakeCompatibilityError::InvalidDmbExFlag(3))
    );
    assert!(decode_interactive_server_handshake_plaintext_with_limit(&plaintext, 0).is_err());
}

#[test]
fn server_handshake_capability_and_padding_generation_are_bounded() {
    let mut plaintext = Vec::new();
    plaintext.extend_from_slice(&516u32.to_le_bytes());
    plaintext.extend_from_slice(&490u32.to_le_bytes());
    plaintext.extend_from_slice(&[1, 1, 0x83]);
    plaintext.extend_from_slice(&0x06be_b95eu32.to_le_bytes());
    plaintext.extend_from_slice(&7u32.to_le_bytes());
    plaintext.extend_from_slice(&0x69b7_216bu32.to_le_bytes());
    let server = decode_interactive_server_handshake_plaintext_with_limit(&plaintext, 1).unwrap();
    assert!(server.capabilities().uses_extended_ids());
    assert_eq!(server.capabilities().retained_unknown_bits(), 0x81);
    assert!(!server.capabilities().matches_pinned_observed());
    assert_eq!(
        server.validate_516_1687(),
        Err(PinnedServerHandshakeCompatibilityError::ExtendedIdsUnsupported)
    );

    assert_eq!(
        generate_server_handshake_padding(
            [0x1ed6_88b0, 0x06be_b95e, 0xdead_beef],
            3,
            terminates_server_handshake_padding_one,
        )
        .unwrap(),
        [0x1ed6_88b0, 0x06be_b95e]
    );
    assert!(
        generate_server_handshake_padding(
            [0x1ed6_88b0],
            1,
            terminates_server_handshake_padding_one,
        )
        .is_err()
    );
    assert!(
        generate_server_handshake_padding(
            [0x69b7_216b],
            0,
            terminates_server_handshake_padding_two,
        )
        .is_err()
    );
}

#[test]
fn pinned_key_derivation_is_composable() {
    let client_key: u32 = 0x1234_5678;
    assert_eq!(
        pinned_516_1687_session_key(client_key),
        add_server_key_contribution(client_key, 0x26e6_95b6)
    );
    let minimum = 515;
    let version = 1687;
    let modified = client_key.wrapping_sub(minimum * 0x1_0000 + version);
    assert_eq!(
        recover_interactive_key(modified, minimum, version),
        client_key
    );
}

#[test]
fn sequence_and_encrypted_frame_round_trip() {
    let key = pinned_516_1687_session_key(0x1020_3040);
    let sequence = 0x1234;
    let frame = encode_encrypted_server_frame(0x0027, b"hello\0", key).unwrap();
    let (packet_type, payload, tail) = decode_encrypted_server_frame(&frame, key, 1024).unwrap();
    assert_eq!(packet_type, 0x0027);
    assert_eq!(payload, b"hello\0");
    assert!(tail.is_empty());
    assert_ne!(advance_interactive_sequence(sequence), sequence);
}
