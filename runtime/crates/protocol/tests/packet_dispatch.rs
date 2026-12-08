mod common;

use rustydream_protocol::{
    initialization::{decode_server_phase_two_516_1687, encode_server_phase_two_516_1687},
    input::{ClientCommand, MovementCommand},
    packet::{
        ClientPacket, ConnectionProtocolError, ConnectionProtocolState, RawPacket,
        ServerDecodeContext, ServerPacket, ServerPacketEncodeError, StatefulServerDecoder,
        StatefulServerPacket, decode_large_server_packet, kind,
    },
    resources::{
        ResourceExchangePayload, encode_large_server_frame, encode_resource_metadata_payload,
    },
    session::SessionAction,
    typed_value::{ClientCidTarget, ClientTypedValue, OwnedClientTypedValue},
    world::{
        AreaComposition, AreaInstanceAppearance, AtomLifecyclePayload, MapUpdateForm,
        TileAppearanceOperation, ViewportUpdate, WorldStreamState, encode_area_composition,
    },
};

fn connection_appearance(id: u32) -> Vec<u8> {
    let mut payload = vec![
        0, 0, 0, 0, b'o', b'b', b'j', b'e', b'c', b't', 0, 0, 0xff, 0xff, 0, 0, 0, b'p', 0, 0, 32,
        0, 32, 0, 0, 0, 0, 0, 2, 0x46, 0, 0, 0, 0, 0, 1, 0xff, 0xff, 0, 0, 1, 0, 3, 0, 0, 0, 0, 0,
        0, 0, 0x80, 0x40, 0, 0,
    ];
    payload[..4].copy_from_slice(&id.to_le_bytes());
    payload
}

fn connection_creation(reference: u16, appearance_id: u32) -> Vec<u8> {
    let mut record = [0u8; 53];
    for at in [4, 17, 28, 36, 47] {
        record[at..at + 2].copy_from_slice(&reference.to_le_bytes());
    }
    record[30] = 2;
    record[38..42].copy_from_slice(&appearance_id.to_le_bytes());
    let mut payload = vec![1, 0, 1];
    payload.extend_from_slice(&record);
    payload.extend_from_slice(&[0; 9]);
    payload
}

#[test]
fn connection_visual_ownership_tracks_lifecycle_removal_and_reuse() {
    let mut state = ConnectionProtocolState::new(
        WorldStreamState::new([2, 2, 1], 4).unwrap(),
        ServerDecodeContext::default(),
    );
    state
        .decode_and_apply_server(kind::server::APPEARANCE, &connection_appearance(7))
        .unwrap();
    let creation = connection_creation(2, 7);
    state
        .decode_and_apply_server(kind::server::ATOM_LIFECYCLE, &creation)
        .unwrap();
    assert!(state.visuals().has_registered_atom_reference(2));
    let table_b_action = SessionAction::PromptReply {
        prompt_id: 1,
        value: OwnedClientTypedValue::TaggedThree {
            first: 2,
            second: 0,
            trailing: b"atom".to_vec(),
        },
    };
    assert_eq!(
        state.resolve_action_client_cid(&table_b_action, 0),
        Some(ClientCidTarget::TableB {
            index: 0,
            generation: 2,
        })
    );

    state
        .decode_and_apply_server(
            kind::server::ASSIGN_APPEARANCE,
            &[42, 0, 0, 0, 7, 0, 0, 0, 0],
        )
        .unwrap();
    let table_a_action = SessionAction::InvokeVerb {
        verb_index: 4,
        arguments: vec![OwnedClientTypedValue::TaggedThree {
            first: 1,
            second: 42,
            trailing: b"atom".to_vec(),
        }],
    };
    assert_eq!(
        state.resolve_action_client_cid(&table_a_action, 0),
        Some(ClientCidTarget::TableA { index: 42 })
    );
    let mouse_target = SessionAction::Mouse {
        command_reference: u16::MAX,
        operation: rustydream_protocol::input::MouseOperation::Click,
        target_reference_kind: 1,
        target_reference_payload: 42,
        values: vec![],
    };
    assert_eq!(
        state.resolve_mouse_primary_target(&mouse_target),
        Some(ClientCidTarget::TableA { index: 42 })
    );
    assert_eq!(
        mouse_target.resolve_mouse_target(state.client_cids()),
        state.resolve_mouse_primary_target(&mouse_target)
    );
    assert_eq!(mouse_target.resolve_mouse_source(state.client_cids()), None);

    // A rejected lifecycle packet never reaches ownership synchronization.
    assert!(
        state
            .decode_and_apply_server(kind::server::ATOM_LIFECYCLE, &[1, 0, 1])
            .is_err()
    );
    assert!(state.visuals().has_registered_atom_reference(2));

    let first_screen = common::hex("020e000200000000020007000000");
    state
        .decode_and_apply_server(kind::server::SCREEN_UPDATE, &first_screen)
        .unwrap();

    let mut removal = vec![1, 1];
    removal.extend_from_slice(&0u32.to_le_bytes());
    removal.extend_from_slice(&2u16.to_le_bytes());
    removal.extend_from_slice(&[0; 10]);
    state
        .decode_and_apply_server(kind::server::ATOM_LIFECYCLE, &removal)
        .unwrap();
    assert!(!state.visuals().has_registered_atom_reference(2));
    assert_eq!(state.resolve_action_client_cid(&table_b_action, 0), None);

    let second_screen = common::hex("020e000201000000020007000000");
    assert!(matches!(
        state.decode_and_apply_server(kind::server::SCREEN_UPDATE, &second_screen),
        Err(ConnectionProtocolError::Visual(
            rustydream_protocol::world::ClientVisualStateError::UnknownAtomReference(2)
        ))
    ));
    assert_eq!(state.visuals().screen(1), None);

    state
        .decode_and_apply_server(kind::server::ATOM_LIFECYCLE, &creation)
        .unwrap();
    assert!(state.visuals().has_registered_atom_reference(2));
    state
        .decode_and_apply_server(kind::server::SCREEN_UPDATE, &second_screen)
        .unwrap();
    assert!(state.visuals().screen(1).is_some());
}

#[test]
fn connection_visual_ownership_tracks_bootstrap_initialization() {
    let mut state = ConnectionProtocolState::new(
        WorldStreamState::new([5, 5, 1], 25).unwrap(),
        ServerDecodeContext::default(),
    );
    let bootstrap = common::hex(
        "01000200000000020001000200000001000000030003000200000002000000000200ffff0000010000000300ffff000002000000000200020100000003000202000000000200040000000100000003000400000002000000000200000000000000000001000000030000000000000000000000000000",
    );

    state
        .decode_and_apply_server(kind::server::ATOM_LIFECYCLE, &bootstrap)
        .unwrap();

    assert!(state.visuals().has_registered_atom_reference(2));
    assert!(state.visuals().has_registered_atom_reference(3));
}

#[test]
fn fixed_control_encoders_match_typed_dispatch() {
    use rustydream_protocol::packet::{
        ClientMobReference, ServerPacket, ViewCenterAppearance, encode_empty_control_payload,
        encode_server_control_payload, kind,
    };

    let world = ViewCenterAppearance {
        appearance_reference: 0x0707_0707,
        pixel_bounds: Some([0x0707; 4]),
    }
    .encode_payload();
    assert_eq!(
        ServerPacket::decode(kind::server::WORLD_CONTROL, &world).unwrap(),
        ServerPacket::ViewCenterAppearance(rustydream_protocol::packet::ViewCenterAppearance {
            appearance_reference: 0x0707_0707,
            pixel_bounds: Some([0x0707; 4]),
        })
    );
    let server = encode_server_control_payload(ClientMobReference {
        reference: 0x0403_0201,
    });
    assert_eq!(
        ServerPacket::decode(kind::server::SERVER_CONTROL, &server).unwrap(),
        ServerPacket::ClientMobReference(rustydream_protocol::packet::ClientMobReference {
            reference: 0x0403_0201,
        })
    );
    let empty = encode_empty_control_payload();
    assert_eq!(
        ServerPacket::decode(kind::server::INITIALIZATION_CONTROL_A, &empty).unwrap(),
        ServerPacket::InitializationControlA
    );
}

#[test]
fn connection_state_applies_complete_server_initialization_order() {
    use rustydream_protocol::initialization::InitializationStage;

    let mut state = ConnectionProtocolState::new(
        WorldStreamState::new([2, 2, 1], 4).unwrap(),
        ServerDecodeContext::default(),
    );
    let phase_two = common::hex(
        "00000100000100000000000040a100000402ea01000000436f6d6d616e647300ff9706000004020000",
    );
    state
        .decode_and_apply_server(kind::server::PHASE_TWO, &phase_two)
        .unwrap();
    assert_eq!(
        state.initialization().stage(),
        InitializationStage::AwaitingPhaseThree
    );
    state
        .decode_and_apply_server(kind::server::PHASE_THREE, &common::hex("ffffffff000000"))
        .unwrap();
    state
        .decode_and_apply_server(kind::server::INITIALIZATION_CONTROL_B, &[])
        .unwrap();
    state
        .decode_and_apply_server(kind::server::INITIALIZATION_CONTROL_A, &[])
        .unwrap();
    state
        .decode_and_apply_server(kind::server::INITIALIZATION_COMPLETE, &[])
        .unwrap();
    assert_eq!(
        state.initialization().stage(),
        InitializationStage::Complete
    );
}

#[test]
fn connection_state_rejects_out_of_order_initialization_transactionally() {
    use rustydream_protocol::initialization::InitializationStage;

    let mut state = ConnectionProtocolState::new(
        WorldStreamState::new([2, 2, 1], 4).unwrap(),
        ServerDecodeContext::default(),
    );
    assert!(matches!(
        state.decode_and_apply_server(kind::server::INITIALIZATION_COMPLETE, &[]),
        Err(ConnectionProtocolError::Initialization(_))
    ));
    assert_eq!(
        state.initialization().stage(),
        InitializationStage::AwaitingPhaseTwo
    );
}

#[test]
fn connection_retains_view_and_mob_controls_transactionally() {
    use rustydream_protocol::packet::{
        ClientMobReference, ViewCenterAppearance, encode_server_control_payload, kind,
    };

    let mut state = ConnectionProtocolState::new(
        WorldStreamState::new([1, 1, 1], 1).unwrap(),
        ServerDecodeContext::default(),
    );
    let view = ViewCenterAppearance {
        appearance_reference: 17,
        pixel_bounds: Some([-1, 2, -3, 4]),
    };
    state
        .decode_and_apply_server(kind::server::WORLD_CONTROL, &view.encode_payload())
        .unwrap();
    let mob = ClientMobReference { reference: 23 };
    state
        .decode_and_apply_server(
            kind::server::SERVER_CONTROL,
            &encode_server_control_payload(mob),
        )
        .unwrap();
    assert_eq!(state.view_center(), Some(view));
    assert_eq!(state.client_mob_reference(), Some(mob));

    assert!(
        state
            .decode_and_apply_server(kind::server::WORLD_CONTROL, &[0; 5])
            .is_err()
    );
    assert_eq!(state.view_center(), Some(view));
    assert_eq!(state.client_mob_reference(), Some(mob));
}

#[test]
fn view_center_accepts_only_the_statically_proven_forms() {
    use rustydream_protocol::packet::{ServerPacket, ViewCenterAppearance, kind};

    assert_eq!(
        ServerPacket::decode(kind::server::WORLD_CONTROL, &7u32.to_le_bytes()).unwrap(),
        ServerPacket::ViewCenterAppearance(ViewCenterAppearance {
            appearance_reference: 7,
            pixel_bounds: None,
        })
    );

    let value = ViewCenterAppearance {
        appearance_reference: 9,
        pixel_bounds: Some([-1, 2, -300, 400]),
    };
    let encoded = value.encode_payload();
    assert_eq!(
        ServerPacket::decode(kind::server::WORLD_CONTROL, &encoded).unwrap(),
        ServerPacket::ViewCenterAppearance(value)
    );

    assert!(ServerPacket::decode(kind::server::WORLD_CONTROL, &[0; 8]).is_err());
}

#[test]
fn phase_two_round_trip_preserves_unknown_fields() {
    let payload: [u8; 41] = [
        1, 0, 1, 1, 0, 1, 0, 0, 2, 0, 0, 0, 4, 0xa3, 0x80, 0, 4, 2, 0xea, 1, 0, 0, 0, b'C', b'o',
        b'm', b'm', b'a', b'n', b'd', b's', 0, 0xff, 0x97, 6, 0, 0, 4, 2, 0, 0,
    ];
    let decoded = decode_server_phase_two_516_1687(&payload).unwrap();
    assert_eq!(encode_server_phase_two_516_1687(decoded), payload);
}

#[test]
fn server_dispatch_decodes_fixed_shape_packets() {
    let tick_payload = 100u32.to_le_bytes().repeat(2);
    let packet =
        ServerPacket::decode(kind::server::TICK_INTERVAL, &tick_payload).expect("tick interval");
    assert_eq!(
        packet,
        ServerPacket::TickInterval(
            rustydream_protocol::initialization::TickInterval::duplicated(100,)
        )
    );
    assert_eq!(packet.kind(), kind::server::TICK_INTERVAL);

    let dimensions = [32, 0, 48, 0, 0, 0];
    let packet =
        ServerPacket::decode(kind::server::ICON_DIMENSIONS, &dimensions).expect("icon dimensions");
    assert_eq!(packet.kind(), kind::server::ICON_DIMENSIONS);
}

#[test]
fn context_dispatches_resource_exchange_and_large_wrapper() {
    let metadata = encode_resource_metadata_payload(7, "probe.txt", 5).unwrap();
    assert!(matches!(
        ServerPacket::decode_with_context(
            kind::server::RESOURCE_EXCHANGE,
            &metadata,
            ServerDecodeContext {
                maximum_resource_len: 64,
                ..ServerDecodeContext::default()
            },
        )
        .unwrap(),
        ServerPacket::ResourceExchange(ResourceExchangePayload::PlainMetadata(value))
            if value.resource_id == 7 && value.content_len == 5
    ));

    let frame = encode_large_server_frame(kind::server::TEXT, b"hello\0", 0x1234_5678).unwrap();
    let (large, tail) = decode_large_server_packet(&frame, 0x1234_5678, 1024).unwrap();
    assert!(tail.is_empty());
    assert_eq!(
        large.decode(ServerDecodeContext::default()).unwrap(),
        ServerPacket::Text(rustydream_protocol::packet::IncomingText { bytes: b"hello" })
    );
    assert!(decode_large_server_packet(&frame, 0x1234_5678, 2).is_err());
}

#[test]
fn malformed_known_server_packets_are_errors() {
    assert!(ServerPacket::decode(kind::server::VIEW_BOUNDS, &[0; 23]).is_err());
    assert!(ServerPacket::decode(kind::server::INITIALIZATION_COMPLETE, &[1]).is_err());
    assert!(ServerPacket::decode(kind::server::TEXT, b"unterminated").is_err());
}

#[test]
fn typed_lifecycle_extended_transport_and_unknown_are_distinct_and_lossless() {
    let lifecycle =
        ServerPacket::decode(kind::server::ATOM_LIFECYCLE, &[1, 2, 3]).expect("lifecycle family");
    let extended = ServerPacket::decode(kind::server::EXTENDED_TRANSPORT, &[6, 7])
        .expect("extended transport");
    let unknown = ServerPacket::decode(0xdead, &[4, 5]).expect("unknown packet family");

    assert!(
        matches!(lifecycle, ServerPacket::AtomLifecycle(AtomLifecyclePayload::Unknown(raw)) if raw == [1, 2, 3])
    );
    assert!(matches!(extended, ServerPacket::ExtendedTransport(raw) if raw.payload == [6, 7]));
    assert!(matches!(unknown, ServerPacket::Unknown(raw) if raw.payload == [4, 5]));
}

#[test]
fn canonical_world_packets_honor_dispatch_bounds() {
    let context = ServerDecodeContext {
        maximum_world_payload_len: 2,
        ..ServerDecodeContext::default()
    };
    assert!(matches!(
        ServerPacket::decode_with_context(kind::server::MAP_UPDATE, &[0x55, 1, 2], context),
        Err(rustydream_protocol::transport::DecodeError::FrameTooLarge { .. })
    ));
    assert!(matches!(
        ServerPacket::decode_with_context(kind::server::ATOM_LIFECYCLE, &[1, 2, 3], context),
        Err(rustydream_protocol::transport::DecodeError::FrameTooLarge { .. })
    ));
}

#[test]
fn interface_dispatch_honors_definition_limit_and_preserves_legacy_bytes() {
    let payload = [0xff, 0, 0, 0, 0];
    let context = ServerDecodeContext {
        maximum_interface_definition_len: 1,
        ..ServerDecodeContext::default()
    };
    let packet = ServerPacket::decode_with_context(kind::server::INTERFACE, &payload, context)
        .expect("one-byte legacy DMF");
    assert_eq!(packet.encode_payload().unwrap(), payload);

    let too_small = ServerDecodeContext {
        maximum_interface_definition_len: 0,
        ..ServerDecodeContext::default()
    };
    assert!(matches!(
        ServerPacket::decode_with_context(kind::server::INTERFACE, &payload, too_small),
        Err(rustydream_protocol::transport::DecodeError::FrameTooLarge { .. })
    ));
}

#[test]
fn browser_dispatch_enforces_html_and_option_limits() {
    let payload =
        rustydream_protocol::ui::encode_browser_content_payload(b"html", b"window=docs", 0)
            .unwrap();
    let html_limited = ServerDecodeContext {
        maximum_browser_html_len: 3,
        ..ServerDecodeContext::default()
    };
    assert!(matches!(
        ServerPacket::decode_with_context(kind::server::BROWSER_CONTENT, &payload, html_limited),
        Err(rustydream_protocol::transport::DecodeError::FrameTooLarge { .. })
    ));
    let options_limited = ServerDecodeContext {
        maximum_browser_options_len: 4,
        ..ServerDecodeContext::default()
    };
    assert!(matches!(
        ServerPacket::decode_with_context(kind::server::BROWSER_CONTENT, &payload, options_limited),
        Err(rustydream_protocol::transport::DecodeError::FrameTooLarge { .. })
    ));
}

#[test]
fn targeted_output_dispatch_enforces_independent_field_limits() {
    let payload =
        rustydream_protocol::ui::encode_targeted_output_payload(b"value", b"output").unwrap();
    let value_limited = ServerDecodeContext {
        maximum_targeted_output_value_len: 4,
        ..ServerDecodeContext::default()
    };
    assert!(matches!(
        ServerPacket::decode_with_context(kind::server::OUTPUT, &payload, value_limited),
        Err(rustydream_protocol::transport::DecodeError::FrameTooLarge { .. })
    ));
    let control_limited = ServerDecodeContext {
        maximum_targeted_output_control_len: 5,
        ..ServerDecodeContext::default()
    };
    assert!(matches!(
        ServerPacket::decode_with_context(kind::server::OUTPUT, &payload, control_limited),
        Err(rustydream_protocol::transport::DecodeError::FrameTooLarge { .. })
    ));
}

#[test]
fn winset_dispatch_enforces_control_and_parameter_limits() {
    let payload =
        rustydream_protocol::ui::encode_winset_command_payload(b"control", b"text=value").unwrap();
    let control_limited = ServerDecodeContext {
        maximum_winset_control_len: 6,
        ..ServerDecodeContext::default()
    };
    assert!(matches!(
        ServerPacket::decode_with_context(kind::server::WINSET, &payload, control_limited),
        Err(rustydream_protocol::transport::DecodeError::FrameTooLarge { .. })
    ));
    let parameters_limited = ServerDecodeContext {
        maximum_winset_parameters_len: 9,
        ..ServerDecodeContext::default()
    };
    assert!(matches!(
        ServerPacket::decode_with_context(kind::server::WINSET, &payload, parameters_limited),
        Err(rustydream_protocol::transport::DecodeError::FrameTooLarge { .. })
    ));
}

#[test]
fn stateful_dispatch_routes_and_applies_context_dependent_families() {
    let world = WorldStreamState::new([2, 1, 1], 2).unwrap();
    let mut decoder = StatefulServerDecoder::new(world, ServerDecodeContext::default());

    let empty_lifecycle = [1, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0];
    let lifecycle = decoder
        .decode(kind::server::ATOM_LIFECYCLE, &empty_lifecycle)
        .unwrap();
    assert!(matches!(
        &lifecycle,
        StatefulServerPacket::Packet(ServerPacket::AtomLifecycle(
            AtomLifecyclePayload::Creation(batch)
        )) if batch.record_count == 0
    ));
    assert_eq!(lifecycle.kind(), kind::server::ATOM_LIFECYCLE);

    let area = AreaComposition {
        instance_operations: vec![
            TileAppearanceOperation::Appearance(3),
            TileAppearanceOperation::Appearance(4),
        ],
        mappings: vec![
            AreaInstanceAppearance {
                instance_id: 3,
                appearance_id: 9,
            },
            AreaInstanceAppearance {
                instance_id: 4,
                appearance_id: 9,
            },
        ],
    };
    let payload = encode_area_composition(&area).unwrap();
    assert!(matches!(
        decoder.decode(kind::server::AREA_STREAM, &payload).unwrap(),
        StatefulServerPacket::Packet(ServerPacket::AreaComposition(value)) if value == area
    ));
}

#[test]
fn dispatcher_types_all_capture_backed_cache_turf_viewport_and_animation_forms() {
    let cache = ServerPacket::decode(kind::server::CACHE_LIST, &[]).unwrap();
    assert_eq!(cache, ServerPacket::CacheList(vec![]));

    let turf = [0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0xff, 0xff, 0xff, 0xff, 7];
    assert!(matches!(
        ServerPacket::decode(kind::server::TURF_STREAM, &turf).unwrap(),
        ServerPacket::TurfStream(stream) if stream.encoded_runs == &turf[10..]
    ));

    assert_eq!(
        ServerPacket::decode(kind::server::VIEWPORT_UPDATE, &[4, 0, 0, 0, 0, 0, 0, 0]).unwrap(),
        ServerPacket::ViewportUpdate(ViewportUpdate::CacheHitAcknowledgement)
    );

    let inactive_animation = [2, 0, 0, 0, 0, 2, 0, 0, 0, 0, 0, 0, 0, 0];
    assert!(matches!(
        ServerPacket::decode(kind::server::ANIMATION, &inactive_animation).unwrap(),
        ServerPacket::Animation(update) if !update.active && update.reference == 2
    ));

    // Ensure the unrelated map classifier remains independent of these forms.
    assert_ne!(MapUpdateForm::Unknown(4), MapUpdateForm::Unknown(8));
}

#[test]
fn dispatcher_preserves_parallel_animation_continuation() {
    let bytes = common::hex(
        "020000000002000000a0c0010200040000000900000000004041010000008000010000000000090000000a0000000000004101000000000400000000020000000000",
    );
    assert!(matches!(
        ServerPacket::decode(kind::server::ANIMATION, &bytes).unwrap(),
        ServerPacket::Animation(update) if update.parallel_continuation.is_some()
    ));
}

#[test]
fn newly_typed_packet_families_reject_malformed_payloads() {
    assert!(ServerPacket::decode(kind::server::CACHE_LIST, &[0]).is_err());
    assert!(ServerPacket::decode(kind::server::TURF_STREAM, &[0; 9]).is_err());
    assert!(ServerPacket::decode(kind::server::VIEWPORT_UPDATE, &[4; 8]).is_err());
    assert!(ServerPacket::decode(kind::server::ANIMATION, &[0; 14]).is_err());
}

#[test]
fn fixed_shape_control_packets_are_no_longer_opaque() {
    let world = [2, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0];
    assert_eq!(
        ServerPacket::decode(kind::server::WORLD_CONTROL, &world).unwrap(),
        ServerPacket::ViewCenterAppearance(rustydream_protocol::packet::ViewCenterAppearance {
            appearance_reference: u32::from_le_bytes(world[..4].try_into().unwrap()),
            pixel_bounds: Some([0, 0, 0, 0]),
        })
    );
    assert_eq!(
        ServerPacket::decode(kind::server::SERVER_CONTROL, &[0; 4]).unwrap(),
        ServerPacket::ClientMobReference(rustydream_protocol::packet::ClientMobReference {
            reference: 0,
        })
    );
    assert_eq!(
        ServerPacket::decode(kind::server::INITIALIZATION_CONTROL_A, &[]).unwrap(),
        ServerPacket::InitializationControlA
    );
    assert_eq!(
        ServerPacket::decode(kind::server::INITIALIZATION_CONTROL_B, &[]).unwrap(),
        ServerPacket::InitializationControlB
    );
    assert!(ServerPacket::decode(kind::server::WORLD_CONTROL, &[0; 11]).is_err());
    assert!(ServerPacket::decode(kind::server::SERVER_CONTROL, &[0; 3]).is_err());
    assert!(ServerPacket::decode(kind::server::INITIALIZATION_CONTROL_A, &[0]).is_err());
    assert!(ServerPacket::decode(kind::server::INITIALIZATION_CONTROL_B, &[0]).is_err());
    // A world's client.script (interface_probe.dm under DreamDaemon): the script, NUL, `\n`, NUL.
    let script = b"<style>body{color:#123456}</style>\0\n\0";
    let packet = ServerPacket::decode(kind::server::INITIALIZATION_CONTROL_A, script).unwrap();
    assert_eq!(packet, ServerPacket::ClientScript(b"<style>body{color:#123456}</style>"));
    assert_eq!(packet.encode_payload().unwrap(), script);
    assert!(ServerPacket::decode(kind::server::INITIALIZATION_CONTROL_A, b"a\0b\0\n\0").is_err());
}

#[test]
fn client_known_shapes_remain_strict() {
    assert!(ClientPacket::decode(kind::client::VIEW_READY, &[0; 3]).is_err());
    assert!(ClientPacket::decode(kind::client::INPUT_STATE, &[0; 1]).is_err());
}

#[test]
fn client_dispatch_uses_capture_backed_command_grammar() {
    let movement = [0x00, 0x00, 0x04, 0x00, 0x00, 0xff, 0xff, 0x00, 0x00, 0x00];
    assert_eq!(
        ClientPacket::decode(kind::client::INVOKE_VERB, &movement).unwrap(),
        ClientPacket::Command(ClientCommand::Movement(MovementCommand { index: 4 }))
    );

    let text = [
        0x02, 0x00, 0x03, 0x00, 0x02, 0x00, 0x00, 0x00, 0x00, 0x01, 0x02, b'T', b'e', b's', b't',
        b'i', b'n', b'g', b' ', b'v', b'e', b'r', b'b', b'!', 0x00,
    ];
    assert!(matches!(
        ClientPacket::decode(kind::client::INVOKE_VERB, &text).unwrap(),
        ClientPacket::Command(ClientCommand::Verb(invocation))
            if invocation.verb_index == 3
                && invocation.arguments == [ClientTypedValue::Text(b"Testing verb!")]
    ));
}

#[test]
fn unified_server_encoder_round_trips_every_payload_variant() {
    fn round_trip(kind: u16, payload: &[u8]) {
        let packet = ServerPacket::decode(kind, payload)
            .unwrap_or_else(|error| panic!("failed to decode {kind:#06x} fixture: {error}"));
        assert_eq!(
            packet.encode_payload().unwrap(),
            payload,
            "kind {kind:#06x}"
        );
    }

    let phase_two: [u8; 41] = [
        1, 0, 1, 1, 0, 1, 0, 0, 2, 0, 0, 0, 4, 0xa3, 0x80, 0, 4, 2, 0xea, 1, 0, 0, 0, b'C', b'o',
        b'm', b'm', b'a', b'n', b'd', b's', 0, 0xff, 0x97, 6, 0, 0, 4, 2, 0, 0,
    ];
    let mut prompt = b"title\0default\0help\0".to_vec();
    prompt.extend_from_slice(&3_u32.to_le_bytes());
    prompt.extend_from_slice(&4_u16.to_le_bytes());
    prompt.extend_from_slice(&5_u32.to_le_bytes());
    let mut alert = 7_u32.to_le_bytes().to_vec();
    alert.extend_from_slice(b"help\0title\0");
    alert.extend_from_slice(&2_u16.to_le_bytes());
    alert.extend_from_slice(b"yes\0no\0");
    let turf = [0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0xff, 0xff, 0xff, 0xff, 7];
    let animation = [2, 0, 0, 0, 0, 2, 0, 0, 0, 0, 0, 0, 0, 0];
    let metadata = encode_resource_metadata_payload(7, "probe.txt", 5).unwrap();

    let fixtures: Vec<(u16, &[u8])> = vec![
        (kind::server::DISCONNECT, &[1, 0]),
        (
            kind::server::REGISTER_VERB,
            &[1, 0, b'v', 0, 0, 0, 0xff, 0, 4, 0],
        ),
        (kind::server::INITIALIZATION_COMPLETE, &[]),
        (kind::server::TEXT, b"hello\0"),
        (
            kind::server::ASSIGN_APPEARANCE,
            &[1, 0, 0, 0, 2, 0, 0, 0, 3],
        ),
        (
            kind::server::APPEARANCE,
            &[
                1, 0, 0, 0, b'o', b'b', b'j', b'e', b'c', b't', 0, 0, 0xff, 0xff, 0, 0, 0, b'p', 0,
                0, 32, 0, 32, 0, 0, 0, 0, 0, 2, 0x46, 0, 0, 0, 0, 0, 1, 0xff, 0xff, 0, 0, 1, 0, 3,
                0, 0, 0, 0, 0, 0, 0, 0x80, 0x40, 0, 0,
            ],
        ),
        (kind::server::MAP_UPDATE, &[0x55, 1, 2]),
        (
            kind::server::AREA_STREAM,
            &[0, 0, 0, 0, 1, 0, 0, 0, 0, 0, 1, 0, 0, 0],
        ),
        (
            kind::server::IMAGE_ADD,
            &[1, 0, 0, 0, 2, 0, 0, 0, 9, 0, 0, 0, 0, 0, 0],
        ),
        (kind::server::IMAGE_REMOVE, &[1, 0, 0, 0]),
        (kind::server::SCREEN_UPDATE, &[1, 3, 9]),
        (kind::server::PHASE_TWO, &phase_two),
        (kind::server::PHASE_THREE, &[1, 0, 0, 0, 0, 0, 0]),
        (kind::server::VIEW_BOUNDS, &[0; 24]),
        (kind::server::TICK_INTERVAL, &[10, 0, 0, 0, 10, 0, 0, 0]),
        (kind::server::PROMPT, &prompt),
        (kind::server::ALERT, &alert),
        (kind::server::SOUND, &[1, 0, 2, 0, 0, 0, 3, 4, 5]),
        (kind::server::INFORMATION, b"world\0opaque"),
        (kind::server::BROWSER_CONTENT, b"html\0window=x\0\0"),
        (kind::server::OUTPUT, b"text\0control\0"),
        (kind::server::WINSET, b"control\0param=value\0"),
        (kind::server::INTERFACE, &[b'd', b'm', b'f', 0, 0, 0, 0]),
        (kind::server::ICON_DIMENSIONS, &[32, 0, 32, 0, 0, 0]),
        (kind::server::RESOURCE_NAME, &[1, 0, 0, 0, b'a', 0]),
        (kind::server::CACHE_LIST, &[]),
        (kind::server::RESOURCE_EXCHANGE, &metadata),
        (kind::server::TURF_STREAM, &turf),
        (kind::server::VIEWPORT_UPDATE, &[4, 0, 0, 0, 0, 0, 0, 0]),
        (kind::server::ANIMATION, &animation),
        (kind::server::WORLD_CONTROL, &[0; 12]),
        (kind::server::SERVER_CONTROL, &[0; 4]),
        (kind::server::INITIALIZATION_CONTROL_A, &[]),
        (kind::server::INITIALIZATION_CONTROL_B, &[]),
        (kind::server::ATOM_LIFECYCLE, &[1, 2, 3]),
        (kind::server::EXTENDED_TRANSPORT, &[4, 5]),
        (0xdead, &[6, 7]),
    ];
    for (kind, payload) in fixtures {
        round_trip(kind, payload);
    }
}

#[test]
fn unified_server_encoder_reports_unrepresentable_constructed_fields() {
    let packet = ServerPacket::Text(rustydream_protocol::packet::IncomingText {
        bytes: b"interior\0nul",
    });
    assert!(matches!(
        packet.encode_payload(),
        Err(
            rustydream_protocol::packet::ServerPacketEncodeError::InvalidPacket {
                kind: kind::server::TEXT
            }
        )
    ));
}

#[test]
fn unified_server_encoder_rejects_raw_bypass_for_every_known_selector() {
    use rustydream_protocol::inventory::{Direction, OUTER_SELECTOR_INVENTORY_516_1687};

    for entry in OUTER_SELECTOR_INVENTORY_516_1687
        .iter()
        .filter(|entry| entry.direction == Direction::ServerToClient)
    {
        let packet = ServerPacket::Unknown(RawPacket {
            kind: entry.selector,
            payload: &[],
        });
        assert!(matches!(
            packet.encode_payload(),
            Err(ServerPacketEncodeError::RawKnownSelectorRequiresTypedVariant { kind })
                if kind == entry.selector
        ));
    }

    let unknown = ServerPacket::Unknown(RawPacket {
        kind: 0xdead,
        payload: &[1, 2, 3],
    });
    assert_eq!(unknown.encode_payload().unwrap(), [1, 2, 3]);
}
