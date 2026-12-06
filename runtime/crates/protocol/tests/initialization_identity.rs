use rustydream_protocol::initialization::{
    CLIENT_PHASE_ONE_COMMON_IDENTITY_EVIDENCE_516_1687,
    CLIENT_PHASE_ONE_PROOF_ALGORITHM_EVIDENCE_516_1687,
    CLIENT_PHASE_ONE_WORLD_WORD_EVIDENCE_516_1687, ClientIdentityForm5161687,
    ClientPhaseOneAuthorization5161687, ClientPhaseOneCommonIdentityEvidence5161687,
    ClientPhaseOneForm5161687, ClientPhaseOneGuestExtension5161687, ClientPhaseOnePayload5161687,
    ClientPhaseOneProofAlgorithmEvidence5161687, ClientPhaseOneServiceProof5161687,
    ClientPhaseOneSuffixProfile5161687, ClientPhaseOneWorldWordEvidence5161687,
    DefaultInterfaceIdentityError, InterfaceResourceSelection,
    PINNED_DEFAULT_INTERFACE_TOKEN_516_1687, ServerInterfaceProfile5161687,
    ServerPhaseThree5161687, ServerPhaseTwo5161687, compose_server_instance_word_516_1687,
    decode_client_phase_one_form_516_1687, decode_client_phase_one_payload_516_1687,
    decode_server_information_516_1687, decode_server_information_remainder_516_1687,
    decode_server_information_tail_516_1687, decode_server_phase_three_516_1687,
    decode_server_phase_two_516_1687, encode_client_phase_one_form_516_1687,
    encode_client_phase_one_payload_516_1687, encode_configured_server_information_516_1687,
    encode_pinned_default_server_information_516_1687, encode_server_information_516_1687,
    encode_server_information_remainder_516_1687, encode_server_information_tail_516_1687,
    encode_server_phase_three_516_1687, encode_server_phase_two_516_1687,
    server_instance_reseed_516_1687,
};

#[test]
fn pinned_default_server_information_constructor_has_explicit_provenance_bounds() {
    let payload =
        encode_pinned_default_server_information_516_1687("resource_probe_v5", "", 0x067b_7e7e)
            .unwrap();
    assert_eq!(
        payload,
        bytes(
            "7265736f757263655f70726f62655f7635005352000000000000000000007e7e7b0601000064656661756c740004020000000000000100000063326438376231316365623534343631373533663834333433313164396138300004020000"
        )
    );
    let decoded = decode_server_information_516_1687(&payload).unwrap();
    assert!(decoded.instance_word_is_generator_shaped());
    decoded
        .remainder
        .validate_pinned_default_interface()
        .unwrap();
    assert_eq!(
        decoded.remainder.interface_profile(),
        ServerInterfaceProfile5161687::PinnedDefaultInterface
    );

    assert!(encode_pinned_default_server_information_516_1687("world", "", 0x8000_0000).is_err());
    assert!(encode_pinned_default_server_information_516_1687("bad\0world", "", 1).is_err());
    assert!(encode_pinned_default_server_information_516_1687("world", "bad\0status", 1).is_err());
}

#[test]
fn configured_server_information_requires_an_explicit_world_hub_referent() {
    let referent = rustydream_protocol::initialization::ServerInformationRemainder5161687 {
        format: 1,
        world_hub: "rustydream.custom",
        reserved_zero: 0,
        interface_name: "custom",
        marker: [4, 2],
        reserved_zeros: [0; 6],
        opaque_word: 2,
        token: "00112233445566778899aabbccddeeff",
        token_bytes: bytes("00112233445566778899aabbccddeeff")
            .try_into()
            .unwrap(),
        suffix: [4, 2, 0, 0],
    };
    let payload =
        encode_configured_server_information_516_1687("custom world", "ready", 7, &referent)
            .unwrap();
    let decoded = decode_server_information_516_1687(&payload).unwrap();
    assert_eq!(decoded.world_name, "custom world");
    assert_eq!(decoded.tail.status, "ready");
    assert_eq!(decoded.remainder.world_hub, "rustydream.custom");
    assert_eq!(decoded.remainder, referent);
    assert_eq!(
        decoded.remainder.interface_profile(),
        ServerInterfaceProfile5161687::CustomOrUnknownInterface
    );

    let invalid = rustydream_protocol::initialization::ServerInformationRemainder5161687 {
        reserved_zeros: [1; 6],
        ..referent
    };
    assert!(encode_configured_server_information_516_1687("world", "", 7, &invalid).is_err());
}

#[test]
fn official_world_hub_differential_separates_hub_from_interface_token() {
    let cases = [
        (
            "rustydream.alpha",
            "5275737479447265616d20776f726c642068756220616c7068610053520000000000000000000046f0bb7f017275737479647265616d2e616c706861000064656661756c740004020000000000000100000063326438376231316365623534343631373533663834333433313164396138300004020000",
        ),
        (
            "rustydream.beta",
            "5275737479447265616d20776f726c6420687562206265746100535200000000000000000000cd535c51017275737479647265616d2e62657461000064656661756c740004020000000000000100000063326438376231316365623534343631373533663834333433313164396138300004020000",
        ),
    ];
    for (world_hub, hex) in cases {
        let payload = bytes(hex);
        let decoded = decode_server_information_516_1687(&payload).unwrap();
        assert_eq!(decoded.remainder.world_hub, world_hub);
        assert_eq!(decoded.remainder.interface_name, "default");
        assert_eq!(
            decoded.remainder.token,
            PINNED_DEFAULT_INTERFACE_TOKEN_516_1687
        );
        assert_eq!(
            encode_server_information_516_1687(&decoded).unwrap(),
            payload
        );
    }
}

#[test]
fn official_custom_dmf_differential_keeps_0072_interface_identity_constant() {
    let alpha_bytes = bytes(
        "5275737479447265616d20637573746f6d20444d4620646966666572656e7469616c0053520000000000000000000015db4436017275737479647265616d2e696e746572666163652e636f6e74726f6c000064656661756c740004020000000000000100000063326438376231316365623534343631373533663834333433313164396138300004020000",
    );
    let beta_bytes = bytes(
        "5275737479447265616d20637573746f6d20444d4620646966666572656e7469616c00535200000000000000000000533f300f017275737479647265616d2e696e746572666163652e636f6e74726f6c000064656661756c740004020000000000000100000063326438376231316365623534343631373533663834333433313164396138300004020000",
    );
    let alpha = decode_server_information_516_1687(&alpha_bytes).unwrap();
    let beta = decode_server_information_516_1687(&beta_bytes).unwrap();
    assert_eq!(alpha.remainder, beta.remainder);
    assert_eq!(alpha.remainder.world_hub, "rustydream.interface.control");
    assert_eq!(alpha.remainder.interface_name, "default");
    alpha.remainder.validate_pinned_default_interface().unwrap();

    let alpha_phase_three_bytes =
        bytes("3b8722e27275737479647265616d2e696e746572666163652e636f6e74726f6c000000");
    let beta_phase_three_bytes =
        bytes("3d3306987275737479647265616d2e696e746572666163652e636f6e74726f6c000000");
    let alpha_phase_three = decode_server_phase_three_516_1687(&alpha_phase_three_bytes).unwrap();
    let beta_phase_three = decode_server_phase_three_516_1687(&beta_phase_three_bytes).unwrap();
    assert_eq!(alpha_phase_three.interface_resource_id, 0xe222_873b);
    assert_eq!(beta_phase_three.interface_resource_id, 0x9806_333d);
    assert_eq!(alpha_phase_three.world_hub, alpha.remainder.world_hub);
    assert_eq!(beta_phase_three.world_hub, beta.remainder.world_hub);
}

#[test]
fn instance_word_static_rng_assembly_is_exact_and_bounded() {
    assert_eq!(
        compose_server_instance_word_516_1687([0x1234, 0x4567, 0x2345]),
        Some(0x3456_7345)
    );
    assert_eq!(
        server_instance_reseed_516_1687(0xffff_ff00, [0, 0, 0x234]),
        Some(0x0000_0134)
    );
    assert_eq!(compose_server_instance_word_516_1687([0x8000, 0, 0]), None);
}

fn bytes(hex: &str) -> Vec<u8> {
    assert_eq!(hex.len() % 2, 0);
    hex.as_bytes()
        .chunks_exact(2)
        .map(|pair| {
            let text = std::str::from_utf8(pair).unwrap();
            u8::from_str_radix(text, 16).unwrap()
        })
        .collect()
}

#[test]
fn phase_three_distinguishes_default_and_custom_interface_resources() {
    let default_bytes = bytes("ffffffff000000");
    let default = decode_server_phase_three_516_1687(&default_bytes).unwrap();
    assert_eq!(default.selection(), InterfaceResourceSelection::Default);
    assert_eq!(
        encode_server_phase_three_516_1687(ServerPhaseThree5161687::default_interface()),
        Ok(bytes("ffffffff000000"))
    );

    let custom = ServerPhaseThree5161687::custom_interface(0x56ca_6b5d, "rustydream.custom");
    assert_eq!(
        custom.selection(),
        InterfaceResourceSelection::Resource(0x56ca_6b5d)
    );
    assert_eq!(
        decode_server_phase_three_516_1687(&encode_server_phase_three_516_1687(custom).unwrap())
            .unwrap(),
        custom
    );
}

#[test]
fn server_information_has_a_strict_lossless_516_1687_shape() {
    let payload = bytes(
        "535200000000000000000000cf781e5f01000064656661756c740004020000000000000100000063326438376231316365623534343631373533663834333433313164396138300004020000",
    );
    let tail = decode_server_information_tail_516_1687(&payload).unwrap();
    assert_eq!(tail.instance_word, 0x5f1e_78cf);
    let remainder = decode_server_information_remainder_516_1687(tail.opaque_remainder).unwrap();
    assert_eq!(remainder.interface_name, "default");
    assert_eq!(remainder.token, PINNED_DEFAULT_INTERFACE_TOKEN_516_1687);
    remainder.validate_pinned_default_interface().unwrap();
    assert_eq!(
        remainder.token_bytes,
        bytes("c2d87b11ceb54461753f8434311d9a80").as_slice()
    );
    assert_eq!(
        encode_server_information_remainder_516_1687(&remainder).unwrap(),
        tail.opaque_remainder
    );
    assert_eq!(
        encode_server_information_tail_516_1687(&tail).unwrap(),
        payload
    );
}

#[test]
fn complete_server_information_validator_composes_every_nested_boundary() {
    let payload = bytes(
        "5275737479447265616d203531362e313638372050726f746f636f6c2050726f6265005352000000000000000000002074036701000064656661756c740004020000000000000100000063326438376231316365623534343631373533663834333433313164396138300004020000",
    );
    let value = decode_server_information_516_1687(&payload).unwrap();
    assert_eq!(value.world_name, "RustyDream 516.1687 Protocol Probe");
    assert_eq!(value.tail.status, "");
    assert!(value.instance_word_is_generator_shaped());
    value.remainder.validate_pinned_default_interface().unwrap();
    assert_eq!(encode_server_information_516_1687(&value).unwrap(), payload);

    for end in 0..payload.len() {
        assert!(decode_server_information_516_1687(&payload[..end]).is_err());
    }
}

#[test]
fn default_interface_identity_validator_reports_the_changed_field() {
    let payload = bytes(
        "01000064656661756c740004020000000000000100000063326438376231316365623534343631373533663834333433313164396138300004020000",
    );
    let value = decode_server_information_remainder_516_1687(&payload).unwrap();
    assert_eq!(value.validate_pinned_default_interface(), Ok(()));
    assert_eq!(
        value.interface_profile(),
        ServerInterfaceProfile5161687::PinnedDefaultInterface
    );

    assert_eq!(
        rustydream_protocol::initialization::ServerInformationRemainder5161687 {
            interface_name: "custom",
            ..value
        }
        .validate_pinned_default_interface(),
        Err(DefaultInterfaceIdentityError::InterfaceName)
    );
    assert_eq!(
        rustydream_protocol::initialization::ServerInformationRemainder5161687 {
            interface_name: "custom",
            ..value
        }
        .interface_profile(),
        ServerInterfaceProfile5161687::CustomOrUnknownInterface
    );
    assert_eq!(
        rustydream_protocol::initialization::ServerInformationRemainder5161687 {
            opaque_word: 2,
            ..value
        }
        .validate_pinned_default_interface(),
        Err(DefaultInterfaceIdentityError::OpaqueWord)
    );
    assert_eq!(
        rustydream_protocol::initialization::ServerInformationRemainder5161687 {
            token: "00000000000000000000000000000000",
            token_bytes: [0; 16],
            ..value
        }
        .validate_pinned_default_interface(),
        Err(DefaultInterfaceIdentityError::Token)
    );
}

#[test]
fn phase_one_has_an_exact_owned_round_trip() {
    let payload = bytes(
        "0000dea6ad04bc2c2f6473cca807ba076b5c60357e7c0031b91e3f7f42adcfe54a1339c3b53286a49f3dc647160000000000",
    );
    let decoded = decode_client_phase_one_payload_516_1687(&payload).unwrap();
    assert_eq!(
        decoded.suffix_profile(),
        ClientPhaseOneSuffixProfile5161687::RetainedDesktopNonGuest
    );
    assert_eq!(decoded.world_scoped_word, 0x3f1e_b931);
    let expected_token: [u8; 16] = bytes("7f42adcfe54a1339c3b53286a49f3dc6")
        .try_into()
        .unwrap();
    assert_eq!(decoded.persistent_client_token, expected_token);
    assert_eq!(decoded.identity_form(), ClientIdentityForm5161687::NonGuest);
    assert_eq!(
        decoded.prefix_field_boundary(),
        Some((&[][..], &decoded.opaque_prefix[1..]))
    );
    assert_eq!(
        encode_client_phase_one_payload_516_1687(decoded),
        payload.as_slice()
    );

    for end in 0..payload.len() {
        assert!(decode_client_phase_one_payload_516_1687(&payload[..end]).is_err());
    }
    let mut overlong = payload;
    overlong.push(0);
    assert!(decode_client_phase_one_payload_516_1687(&overlong).is_err());

    let mut truncated_guest = encode_client_phase_one_payload_516_1687(decoded);
    truncated_guest[44] = 0x1a;
    assert!(decode_client_phase_one_payload_516_1687(&truncated_guest).is_err());
    truncated_guest[44] = 0x17;
    assert!(decode_client_phase_one_payload_516_1687(&truncated_guest).is_err());

    let mut wrong_form = decoded;
    wrong_form.identity_form = 0x17;
    assert!(
        encode_client_phase_one_form_516_1687(ClientPhaseOneForm5161687::NonGuest(wrong_form))
            .is_err()
    );
}

#[test]
fn phase_one_common_identity_partition_matches_the_headless_rejection_boundary() {
    let payload = bytes(
        "0000dea6ad04bc2c2f6473cca807ba076b5c60357e7c0031b91e3f7f42adcfe54a1339c3b53286a49f3dc647160000000000",
    );
    let decoded = decode_client_phase_one_payload_516_1687(&payload).unwrap();
    let fields = decoded.common_identity_fields().unwrap();
    assert_eq!(fields.proof_marker, 0);
    assert_eq!(fields.proof, payload[2..22]);
    assert_eq!(fields.trailing, 0);
    assert_eq!(
        CLIENT_PHASE_ONE_COMMON_IDENTITY_EVIDENCE_516_1687,
        ClientPhaseOneCommonIdentityEvidence5161687::PerByteReasonSixRejectionBoundary
    );

    let mut noncanonical = decoded;
    noncanonical.opaque_prefix[0] = 1;
    assert_eq!(noncanonical.common_identity_fields(), None);
}

#[test]
fn phase_one_twenty_byte_proof_has_no_guessed_digest_semantics() {
    assert_eq!(
        CLIENT_PHASE_ONE_PROOF_ALGORITHM_EVIDENCE_516_1687,
        ClientPhaseOneProofAlgorithmEvidence5161687::ServiceSuppliedOpaqueBlobNoLocalTransformProven
    );
}

#[test]
fn phase_one_service_proof_boundary_is_an_exact_identity_transform() {
    let service_bytes = [
        0xde, 0xa6, 0xad, 0x04, 0xbc, 0x2c, 0x2f, 0x64, 0x73, 0xcc, 0xa8, 0x07, 0xba, 0x07, 0x6b,
        0x5c, 0x60, 0x35, 0x7e, 0x7c,
    ];
    assert_eq!(
        ClientPhaseOneServiceProof5161687::from_service_response(service_bytes).into_packet_bytes(),
        service_bytes
    );
}

#[test]
fn opaque_verification_request_excludes_unproven_adjacent_inputs() {
    let raw = bytes(
        "0000dea6ad04bc2c2f6473cca807ba076b5c60357e7c0031b91e3f7f42adcfe54a1339c3b53286a49f3dc647160000000000",
    );
    let payload = decode_client_phase_one_payload_516_1687(&raw).unwrap();
    let request = ClientPhaseOneForm5161687::NonGuest(payload)
        .opaque_verification_request()
        .unwrap();
    assert_eq!(request.marker, payload.opaque_prefix[1]);
    assert_eq!(
        request.service_proof.into_packet_bytes(),
        payload.opaque_prefix[2..22]
    );

    let form = ClientPhaseOneForm5161687::NonGuest(payload);
    let policy_request =
        rustydream_protocol::initialization::ClientPhaseOneIdentityRequest5161687::from_form(&form);
    assert_eq!(policy_request.form, &form);
    assert_eq!(
        policy_request.common.unwrap().trailing,
        payload.opaque_prefix[22]
    );
    assert_eq!(
        policy_request.service_proof.unwrap().into_packet_bytes(),
        payload.opaque_prefix[2..22]
    );
}

#[test]
fn phase_one_encoder_places_the_world_word_at_the_proven_boundary() {
    let value = ClientPhaseOnePayload5161687 {
        opaque_prefix: [0x11; 23],
        world_scoped_word: 0x4433_2211,
        persistent_client_token: [0x22; 16],
        opaque_post_token: 0x55,
        identity_form: 0x44,
        opaque_trailer: [0x33; 5],
    };
    let encoded = encode_client_phase_one_payload_516_1687(value);
    assert_eq!(&encoded[..23], &[0x11; 23]);
    assert_eq!(&encoded[23..27], &[0x11, 0x22, 0x33, 0x44]);
    assert_eq!(&encoded[27..43], &[0x22; 16]);
    assert_eq!(encoded[43], 0x55);
    assert_eq!(encoded[44], 0x44);
    assert_eq!(&encoded[45..], &[0x33; 5]);
    assert_eq!(
        value.identity_form(),
        ClientIdentityForm5161687::Unknown(0x44)
    );
}

#[test]
fn phase_one_world_word_evidence_does_not_claim_instance_or_cache_identity() {
    assert_eq!(
        CLIENT_PHASE_ONE_WORLD_WORD_EVIDENCE_516_1687,
        ClientPhaseOneWorldWordEvidence5161687::WorldScopedOpaqueNoInstanceOrResourceMatch
    );
}

#[test]
fn phase_one_guest_extension_matches_the_static_serializer_layout() {
    let canonical = bytes(
        "0000dea6ad04bc2c2f6473cca807ba076b5c60357e7c0031b91e3f7f42adcfe54a1339c3b53286a49f3dc6471a0000000000",
    );
    let common = ClientPhaseOnePayload5161687 {
        opaque_prefix: canonical[..23].try_into().unwrap(),
        world_scoped_word: u32::from_le_bytes(canonical[23..27].try_into().unwrap()),
        persistent_client_token: canonical[27..43].try_into().unwrap(),
        opaque_post_token: canonical[43],
        identity_form: 0x1a,
        opaque_trailer: canonical[45..].try_into().unwrap(),
    };
    let value = ClientPhaseOneForm5161687::GuestExtended {
        common,
        guest: ClientPhaseOneGuestExtension5161687 {
            steam_account_id: 123_456_789,
            identity_crc: 0x4433_2211,
        },
    };
    let encoded = encode_client_phase_one_form_516_1687(value).unwrap();
    let expected = bytes(
        "00ff31323334353637383940737465616d0000dea6ad04bc2c2f6473cca807ba076b5c60357e7c0031b91e3f7f42adcfe54a1339c3b53286a49f3dc647112233441a0000000000",
    );
    assert_eq!(encoded, expected);
    assert_eq!(decode_client_phase_one_form_516_1687(&encoded), Ok(value));
    assert_eq!(
        value.authorization_class(),
        ClientPhaseOneAuthorization5161687::RequiresGuestAuthorization
    );

    // Prefixes through the original 50-byte boundary can themselves be valid
    // non-guest bodies because that branch deliberately retains opaque bytes.
    for end in 51..encoded.len() {
        assert!(decode_client_phase_one_form_516_1687(&encoded[..end]).is_err());
    }
    let maximum = ClientPhaseOneForm5161687::GuestExtended {
        common,
        guest: ClientPhaseOneGuestExtension5161687 {
            steam_account_id: u64::MAX,
            identity_crc: 0,
        },
    };
    let maximum = encode_client_phase_one_form_516_1687(maximum).unwrap();
    assert_eq!(maximum.len(), 82);
    assert!(matches!(
        decode_client_phase_one_form_516_1687(&maximum),
        Ok(ClientPhaseOneForm5161687::GuestExtended {
            guest: ClientPhaseOneGuestExtension5161687 {
                steam_account_id: u64::MAX,
                identity_crc: 0,
            },
            ..
        })
    ));
}

#[test]
fn phase_one_guest_extension_rejects_noncanonical_identity_text() {
    let valid = bytes(
        "0031323334353637383940737465616d00ff00dea6ad04bc2c2f6473cca807ba076b5c60357e7c0031b91e3f7f42adcfe54a1339c3b53286a49f3dc647112233441a0000000000",
    );
    for replacement in [b'x', b'/', 0x80] {
        let mut malformed = valid.clone();
        malformed[1] = replacement;
        assert!(decode_client_phase_one_form_516_1687(&malformed).is_err());
    }
    let mut wrong_provider = valid.clone();
    wrong_provider[11] = b'X';
    assert!(decode_client_phase_one_form_516_1687(&wrong_provider).is_err());
    let mut wrong_selector = valid;
    let selector = wrong_selector.len() - 6;
    wrong_selector[selector] = 0x16;
    assert!(decode_client_phase_one_form_516_1687(&wrong_selector).is_err());
}

#[test]
fn phase_two_exposes_only_controlled_feature_differentials() {
    let base = decode_server_phase_two_516_1687(&bytes(
        "00000100000100000000000040a100000402ea01000000436f6d6d616e647300ff9706000004020000",
    ))
    .unwrap();
    assert_eq!(&base.command_category, b"Commands\0");
    assert!(!base.has_custom_input_proc());
    assert!(!base.has_custom_click_proc());
    assert!(base.authentication_disabled());
    assert!(base.flags().authentication_disabled());
    assert_eq!(base.flags().unknown_bits(), 0x2140);

    let click = decode_server_phase_two_516_1687(&bytes(
        "01000100000100000000000044a300000402ea01000000436f6d6d616e647300ff9706000004020000",
    ))
    .unwrap();
    assert!(click.has_custom_input_proc());
    assert!(click.has_custom_click_proc());

    let authenticated = decode_server_phase_two_516_1687(&bytes(
        "000001000001000000000000402100000402ea01000000436f6d6d616e647300ff9706000004020000",
    ))
    .unwrap();
    assert!(!authenticated.authentication_disabled());
    assert_eq!(
        encode_server_phase_two_516_1687(authenticated),
        authenticated.raw_payload
    );
}

#[test]
fn empty_initialization_controls_form_strict_barriers() {
    use rustydream_protocol::initialization::{
        InitializationControlState, InitializationSignal, InitializationStage,
    };
    let mut state = InitializationControlState::default();
    assert!(state.apply(InitializationSignal::CacheFinalized).is_err());
    assert_eq!(state.stage(), InitializationStage::AwaitingPhaseTwo);
    for (signal, expected) in [
        (
            InitializationSignal::PhaseTwo,
            InitializationStage::AwaitingPhaseThree,
        ),
        (
            InitializationSignal::PhaseThree,
            InitializationStage::AwaitingCacheFinalization,
        ),
        (
            InitializationSignal::CacheFinalized,
            InitializationStage::AwaitingBootstrapControl,
        ),
        (
            InitializationSignal::BootstrapControl,
            InitializationStage::AwaitingCompletion,
        ),
        (
            InitializationSignal::Complete,
            InitializationStage::Complete,
        ),
    ] {
        state.apply(signal).unwrap();
        assert_eq!(state.stage(), expected);
    }
    assert!(state.apply(InitializationSignal::Complete).is_err());
    assert_eq!(state.stage(), InitializationStage::Complete);
}

#[test]
fn phase_two_requires_the_fixed_command_category_terminator() {
    let mut payload =
        bytes("00000100000100000000000040a100000402ea01000000436f6d6d616e647300ff9706000004020000");
    payload[31] = b'!';
    assert!(decode_server_phase_two_516_1687(&payload).is_err());

    let decoded = decode_server_phase_two_516_1687(&bytes(
        "00000100000100000000000040a100000402ea01000000436f6d6d616e647300ff9706000004020000",
    ))
    .unwrap();
    let invalid = ServerPhaseTwo5161687 {
        command_category: [b'x'; 9],
        ..decoded
    };
    assert_eq!(encode_server_phase_two_516_1687(invalid)[31], 0);
}
