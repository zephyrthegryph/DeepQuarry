use rustydream_protocol::{
    codec::{WireDecode, WireEncode, WireError, WireWriter},
    initialization::{
        AcknowledgementPayloadKind, ClientAcknowledgement, decode_client_acknowledgement,
        decode_client_acknowledgement_with_limit, encode_client_acknowledgement_payload,
    },
    input::{
        ClientCommand, InputState, InputStateKind, MouseCommand, MouseCommandValues,
        MouseOperation, MovementCommand, VerbInvocation, ViewReady, ViewReadyKind, kind,
    },
    packet::ClientPacket,
    typed_value::ClientTypedValue,
};

#[test]
fn acknowledgement_payloads_are_canonical_or_explicitly_ignored_extensions() {
    let canonical = decode_client_acknowledgement(&[]).unwrap();
    assert_eq!(canonical.kind(), AcknowledgementPayloadKind::Canonical);
    let extension = decode_client_acknowledgement(&[0xa5; 256]).unwrap();
    assert_eq!(
        extension.kind(),
        AcknowledgementPayloadKind::IgnoredExtension(&[0xa5; 256])
    );
    assert_eq!(
        encode_client_acknowledgement_payload(ClientAcknowledgement {
            ignored_extension: &[1, 2, 3],
        })
        .unwrap(),
        [1, 2, 3]
    );
    assert!(decode_client_acknowledgement_with_limit(&[1, 2], 1).is_err());
}

#[test]
fn fixed_initialization_signals_round_trip_exactly() {
    assert_eq!(
        InputState::decode_exact(&[0x7f, 0])
            .unwrap()
            .encode_to_vec()
            .unwrap(),
        [0x7f, 0]
    );
    assert_eq!(
        ViewReady::decode_exact(&[0; 4])
            .unwrap()
            .encode_to_vec()
            .unwrap(),
        [0; 4]
    );
    assert_eq!((kind::INPUT_STATE, kind::VIEW_READY), (0x000d, 0x000b));
    assert_eq!(
        InputState::decode_exact(&[0x7f, 0]).unwrap().kind(),
        InputStateKind::PinnedInitializationProfile
    );
    assert_eq!(
        ViewReady::decode_exact(&[0; 4]).unwrap().kind(),
        ViewReadyKind::PinnedInitializationReady
    );
    assert_eq!(
        InputState::decode_exact(&[1, 2]).unwrap().kind(),
        InputStateKind::Unknown([1, 2])
    );
    assert_eq!(
        ViewReady::decode_exact(&[1, 0, 0, 0]).unwrap().kind(),
        ViewReadyKind::Unknown([1, 0, 0, 0])
    );
}

#[test]
fn fixed_signals_reject_every_wrong_size() {
    for bytes in [&[][..], &[0][..], &[0, 0, 0][..]] {
        assert!(InputState::decode_exact(bytes).is_err());
    }
    for bytes in [&[][..], &[0, 0, 0][..], &[0, 0, 0, 0, 0][..]] {
        assert!(ViewReady::decode_exact(bytes).is_err());
    }
}

#[test]
fn zero_argument_registered_verb_has_count_field() {
    let bytes = [2, 0, 3, 0, 2, 0, 0, 0, 0, 0];
    let invocation = VerbInvocation::omitted(3);
    assert_eq!(invocation.encode_to_vec().unwrap(), bytes);
    assert_eq!(VerbInvocation::decode_exact(&bytes).unwrap(), invocation);
    assert_eq!(kind::INVOKE_VERB, 0x0002);
}

#[test]
fn captured_text_and_number_arguments_round_trip() {
    let text = [2, 0, 3, 0, 2, 0, 0, 0, 0, 1, 2, b'T', b'e', b's', b't', 0];
    let decoded = VerbInvocation::decode_exact(&text).unwrap();
    assert_eq!(decoded.arguments, [ClientTypedValue::Text(b"Test")]);
    assert_eq!(decoded.encode_to_vec().unwrap(), text);
    let number = [2, 0, 4, 0, 2, 0, 0, 0, 0, 1, 1, 0, 0, 0xf6, 0x42];
    let decoded = VerbInvocation::decode_exact(&number).unwrap();
    assert_eq!(decoded.arguments[0].as_number(), Some(123.0));
    assert_eq!(decoded.encode_to_vec().unwrap(), number);
}

#[test]
fn registered_verbs_share_the_bounded_multi_value_codec() {
    let invocation = VerbInvocation {
        verb_index: 9,
        arguments: vec![
            ClientTypedValue::TaggedZero {
                discriminator: 7,
                scalar_bits: 0x4433_2211,
            },
            ClientTypedValue::number(123.0),
            ClientTypedValue::Text(b"binary\xfftext"),
            ClientTypedValue::TaggedThree {
                first: 0x1234,
                second: 0xabcd,
                trailing: b"ref",
            },
            ClientTypedValue::TaggedFour(b"path"),
        ],
    };
    let encoded = invocation.encode_to_vec().unwrap();
    assert_eq!(&encoded[..10], &[2, 0, 9, 0, 2, 0, 0, 0, 0, 5]);
    assert_eq!(VerbInvocation::decode_exact(&encoded).unwrap(), invocation);

    for end in 0..encoded.len() {
        assert!(VerbInvocation::decode_exact(&encoded[..end]).is_err());
    }
    let mut impossible_count = encoded.clone();
    impossible_count[6..10].copy_from_slice(&u32::MAX.to_be_bytes());
    assert!(matches!(
        VerbInvocation::decode_exact(&impossible_count),
        Err(WireError::LengthLimit { .. })
    ));

    let malformed = VerbInvocation {
        verb_index: 9,
        arguments: vec![
            ClientTypedValue::NumberBits(0),
            ClientTypedValue::Text(b"bad\0value"),
        ],
    };
    let mut writer = WireWriter::new();
    writer.write_u8(0xaa);
    assert!(malformed.encode(&mut writer).is_err());
    assert_eq!(writer.as_slice(), &[0xaa]);
}

#[test]
fn verb_invocation_rejects_malformed_values() {
    for length in 0..10 {
        assert!(VerbInvocation::decode_exact(&[0; 10][..length]).is_err());
    }
    assert!(matches!(
        VerbInvocation::decode_exact(&[3, 0, 1, 0, 2, 0, 0, 0, 0, 0]),
        Err(WireError::InvalidValue { offset: 0, .. })
    ));
    assert!(VerbInvocation::decode_exact(&[2, 0, 1, 0, 3, 0, 0, 0, 0, 1]).is_err());
    assert!(VerbInvocation::decode_exact(&[2, 0, 3, 0, 2, 0, 0, 0, 0, 1, 3]).is_err());
    assert!(VerbInvocation::decode_exact(&[2, 0, 3, 0, 2, 0, 0, 0, 0, 1, 1, 0]).is_err());
    assert!(VerbInvocation::decode_exact(&[2, 0, 3, 0, 2, 0, 0, 0, 0, 0, 9]).is_err());
}

#[test]
fn all_captured_movement_indices_round_trip() {
    for index in [1u16, 2, 4, 8] {
        let command = MovementCommand { index };
        let mut bytes = vec![0, 0];
        bytes.extend_from_slice(&index.to_le_bytes());
        bytes.extend_from_slice(&[0, 0xff, 0xff, 0, 0, 0]);
        assert_eq!(command.encode_to_vec().unwrap(), bytes);
        assert_eq!(
            ClientCommand::decode_exact(&bytes).unwrap(),
            ClientCommand::Movement(command)
        );
    }
    assert!(MovementCommand::decode_exact(&[0, 0, 1, 0, 0, 0xff, 0, 0, 0, 0]).is_err());
}

#[test]
fn movement_direction_bits_cover_diagonals_without_losing_unknowns() {
    use rustydream_protocol::input::MovementDirection;

    let northeast = MovementDirection::from_raw(MovementDirection::NORTH | MovementDirection::EAST);
    assert!(northeast.is_known());
    assert!(northeast.is_diagonal());
    assert_eq!(northeast.raw(), 5);

    let future = MovementDirection::from_raw(0x100);
    assert!(!future.is_known());
    assert_eq!(future.raw(), 0x100);
}

#[test]
fn command_dispatch_classifies_registered_verbs() {
    let bytes = [2, 0, 3, 0, 2, 0, 0, 0, 0, 1, 2, b'x', 0];
    assert!(matches!(
        ClientCommand::decode_exact(&bytes),
        Ok(ClientCommand::Verb(_))
    ));
}

#[test]
fn decodes_live_desktop_instant_verb_invocation() {
    let bytes = hex::decode("020055000875ea2a1101023232312e303038373600").unwrap();
    let command = ClientCommand::decode_exact(&bytes).unwrap();
    assert_eq!(
        command,
        ClientCommand::Verb(VerbInvocation {
            verb_index: 0x55,
            arguments: vec![ClientTypedValue::Text(b"221.00876")],
        })
    );
}

#[test]
fn mouse_command_preserves_the_proven_0002_form_losslessly() {
    let bytes = [8, 0, 0xaa, 0xbb, 3, 0, 0, 0, 0, 2, 2, 0, 4, 0];
    assert_eq!(
        ClientCommand::decode_exact(&bytes),
        Ok(ClientCommand::Mouse(MouseCommand {
            operation: 8,
            command_reference: 0xbbaa,
            target_reference_kind: 3,
            target_reference_payload: 0,
            value_count: 2,
            encoded_values: &bytes[10..],
        }))
    );
    assert_eq!(
        MouseCommand {
            operation: 8,
            command_reference: 0xbbaa,
            target_reference_kind: 3,
            target_reference_payload: 0,
            value_count: 2,
            encoded_values: &bytes[10..],
        }
        .encode_to_vec()
        .unwrap(),
        bytes
    );
    assert_eq!(
        MouseCommand::decode_exact(&bytes).unwrap().operation_kind(),
        MouseOperation::Drag
    );
}

#[test]
fn mouse_header_exposes_stock_reference_boundaries() {
    use rustydream_protocol::input::{MouseCommandReference, MouseTargetReference};

    let bytes = [3, 0, 0xff, 0xff, 4, 0x78, 0x56, 0x34, 0x12, 0];
    let decoded = MouseCommand::decode_exact(&bytes).unwrap();
    assert_eq!(
        decoded.command_reference_kind(),
        MouseCommandReference::StockSentinel
    );
    assert_eq!(
        decoded.target_reference(),
        MouseTargetReference {
            kind: 4,
            payload: 0x1234_5678,
        }
    );
    assert!(decoded.target_reference().is_stock_kind());
    assert_eq!(MouseCommandReference::Other(7).raw(), 7);

    assert!(
        MouseCommandValues {
            operation: MouseOperation::Click,
            command_reference: u16::MAX,
            target_reference_kind: 11,
            target_reference_payload: 0,
            values: &[],
        }
        .encode_to_vec()
        .is_err()
    );
}

#[test]
fn mouse_command_validates_the_complete_shared_value_array() {
    let unknown_tag = [8, 0, 0, 0, 3, 0, 0, 0, 0, 1, 0xff];
    assert!(MouseCommand::decode_exact(&unknown_tag).is_err());

    let truncated_number = [8, 0, 0, 0, 3, 0, 0, 0, 0, 1, 1, 0, 0];
    assert!(MouseCommand::decode_exact(&truncated_number).is_err());

    let trailing_after_count = [8, 0, 0, 0, 3, 0, 0, 0, 0, 1, 2, 0, 0xff];
    assert!(MouseCommand::decode_exact(&trailing_after_count).is_err());

    let constructed = MouseCommand {
        operation: 3,
        command_reference: 0,
        target_reference_kind: 0,
        target_reference_payload: 0,
        value_count: 1,
        encoded_values: &[0xff],
    };
    assert!(constructed.encode_to_vec().is_err());
}

#[test]
fn mouse_operation_target_shape_matches_static_generator_paths() {
    use rustydream_protocol::input::{MouseOperation, MouseTargetShape};

    for operation in [
        MouseOperation::Click,
        MouseOperation::DoubleClick,
        MouseOperation::MouseUp,
        MouseOperation::MouseDown,
        MouseOperation::MouseOver,
        MouseOperation::MouseMove,
    ] {
        assert_eq!(operation.target_shape(), MouseTargetShape::OneTarget);
        assert_eq!(operation.target_shape().target_count(), Some(1));
    }
    for operation in [
        MouseOperation::Drop,
        MouseOperation::Drag,
        MouseOperation::DragMove,
    ] {
        assert_eq!(operation.target_shape(), MouseTargetShape::SourceAndTarget);
        assert_eq!(operation.target_shape().target_count(), Some(2));
    }
    assert_eq!(
        MouseOperation::Unknown(0xff).target_shape(),
        MouseTargetShape::Unknown
    );
    assert_eq!(MouseTargetShape::Unknown.target_count(), None);
}

#[test]
fn mouse_reference_roles_follow_producer_order_across_interleaved_values() {
    use rustydream_protocol::input::{MouseOperation, MouseReferenceRoles, mouse_reference_roles};

    let reference = |kind, index| ClientTypedValue::reference(kind, index, b"atom");
    assert_eq!(
        mouse_reference_roles(
            MouseOperation::Click,
            &[reference(2, 1), ClientTypedValue::number(3.0)],
        ),
        Some(MouseReferenceRoles::TargetHeader)
    );
    assert_eq!(
        mouse_reference_roles(
            MouseOperation::Drag,
            &[
                ClientTypedValue::number(3.0),
                ClientTypedValue::Text(b"icon-x=3"),
                reference(1, 7),
            ],
        ),
        Some(MouseReferenceRoles::SourceHeaderAndTargetValue {
            target_value_index: 2,
        })
    );
    assert_eq!(
        mouse_reference_roles(MouseOperation::Drop, &[ClientTypedValue::number(1.0)]),
        None
    );
}

#[test]
fn one_target_mouse_slots_follow_the_pinned_producer_order() {
    use rustydream_protocol::input::{MouseOperation, one_target_mouse_slots};

    let values = [
        ClientTypedValue::number(12.0),
        ClientTypedValue::number(-7.0),
        ClientTypedValue::number(5.0),
        ClientTypedValue::Text(b"map"),
        ClientTypedValue::Text(b"icon-x=12&icon-y=-7&left=1&shift=1"),
    ];
    let slots = one_target_mouse_slots(MouseOperation::Click, &values).unwrap();
    assert_eq!(slots.icon_x, 12.0);
    assert_eq!(slots.icon_y, -7.0);
    assert_eq!(slots.button_modifiers, 5.0);
    assert_eq!(slots.control, b"map");
    assert_eq!(slots.params, b"icon-x=12&icon-y=-7&left=1&shift=1");

    let screen_target = [
        ClientTypedValue::number(3.0),
        ClientTypedValue::number(4.0),
        ClientTypedValue::number(1.0),
        ClientTypedValue::Text(b"map"),
        ClientTypedValue::Text(b"icon-x=3&icon-y=4&left=1"),
    ];
    assert!(one_target_mouse_slots(MouseOperation::MouseMove, &screen_target).is_some());
}

#[test]
fn one_target_mouse_slots_reject_other_shapes_and_types() {
    use rustydream_protocol::input::{MouseOperation, one_target_mouse_slots};

    let valid = [
        ClientTypedValue::number(1.0),
        ClientTypedValue::number(2.0),
        ClientTypedValue::number(0.0),
        ClientTypedValue::Text(b"map"),
        ClientTypedValue::Text(b""),
    ];
    assert!(one_target_mouse_slots(MouseOperation::Click, &valid).is_some());
    assert!(one_target_mouse_slots(MouseOperation::Drag, &valid).is_none());
    assert!(one_target_mouse_slots(MouseOperation::Click, &valid[..4]).is_none());

    let mut wrong_type = valid;
    wrong_type[2] = ClientTypedValue::Text(b"left");
    assert!(one_target_mouse_slots(MouseOperation::Click, &wrong_type).is_none());
}

#[test]
fn drag_drop_slots_follow_the_pinned_two_target_builder() {
    use rustydream_protocol::input::{
        MouseOperation, MouseSourceAndTargetSlots, mouse_source_and_target_slots,
    };

    let values = [
        ClientTypedValue::number(17.0),
        ClientTypedValue::number(23.0),
        ClientTypedValue::reference(2, 9, b"target"),
        ClientTypedValue::Text(b"icon-x=4&icon-y=6"),
        ClientTypedValue::Text(b"icon-x=17&icon-y=23"),
    ];
    assert_eq!(
        mouse_source_and_target_slots(MouseOperation::Drag, &values),
        Some(MouseSourceAndTargetSlots::PINNED_516_1687)
    );
    for operation in [MouseOperation::Drop, MouseOperation::DragMove] {
        assert!(mouse_source_and_target_slots(operation, &values).is_some());
    }
    let mut malformed = values;
    malformed[1] = ClientTypedValue::Text(b"23");
    assert!(mouse_source_and_target_slots(MouseOperation::Drag, &malformed).is_none());
    assert!(mouse_source_and_target_slots(MouseOperation::Click, &values).is_none());
}

#[test]
fn mouse_wheel_uses_selector_30_and_exact_four_value_wire_tail() {
    use rustydream_protocol::input::{MouseOperation, MouseTargetShape, mouse_wheel_slots};
    let values = [
        ClientTypedValue::Text(b"map"),
        ClientTypedValue::Text(b"icon-x=5&icon-y=9"),
        ClientTypedValue::number(5.0),
        ClientTypedValue::number(9.0),
    ];
    assert_eq!(MouseOperation::MouseWheel.raw(), 0x1e);
    assert_eq!(MouseOperation::from(0x1e), MouseOperation::MouseWheel);
    assert_eq!(
        MouseOperation::MouseWheel.target_shape(),
        MouseTargetShape::OneTarget
    );
    let slots = mouse_wheel_slots(MouseOperation::MouseWheel, &values).unwrap();
    assert_eq!([slots.delta_x, slots.delta_y], [5.0, 9.0]);
    assert_eq!(slots.params, Some(b"icon-x=5&icon-y=9".as_slice()));
    assert!(mouse_wheel_slots(MouseOperation::MouseWheel, &values[..3]).is_none());
    assert!(mouse_wheel_slots(MouseOperation::Click, &values).is_none());
}

#[test]
fn remaining_mouse_selectors_preserve_the_exact_receiver_evidence_boundary() {
    assert!(MouseOperation::MouseOver.drives_hover_transition_516_1687());
    assert_eq!(
        MouseOperation::MouseOver.official_receiver_proc_516_1687(),
        None
    );
    for operation in [
        MouseOperation::Drop,
        MouseOperation::Drag,
        MouseOperation::DragMove,
        MouseOperation::MouseMove,
        MouseOperation::MouseWheel,
    ] {
        assert_eq!(operation.official_receiver_proc_516_1687(), None);
    }
    for raw in 0u16..=0x40 {
        let known = matches!(raw, 3..=9 | 0x1c..=0x1e);
        assert_eq!(MouseOperation::from(raw).is_proven(), known);
    }
}

#[test]
fn every_pinned_mouse_operation_builder_enforces_its_promoted_tail_shape() {
    let one = [
        ClientTypedValue::number(1.0),
        ClientTypedValue::number(2.0),
        ClientTypedValue::number(0.0),
        ClientTypedValue::Text(b"map"),
        ClientTypedValue::Text(b""),
    ];
    let two = [
        ClientTypedValue::number(1.0),
        ClientTypedValue::number(2.0),
        ClientTypedValue::reference(1, 7, b"target"),
        ClientTypedValue::Text(b""),
        ClientTypedValue::Text(b""),
    ];
    let wheel = [
        ClientTypedValue::Text(b"map"),
        ClientTypedValue::Text(b"delta=1"),
        ClientTypedValue::number(1.0),
        ClientTypedValue::number(2.0),
    ];
    for operation in [
        MouseOperation::Click,
        MouseOperation::DoubleClick,
        MouseOperation::MouseUp,
        MouseOperation::MouseDown,
        MouseOperation::MouseOver,
        MouseOperation::MouseMove,
    ] {
        let bytes = MouseCommandValues {
            operation,
            command_reference: 1,
            target_reference_kind: 1,
            target_reference_payload: 2,
            values: &one,
        }
        .encode_to_vec()
        .unwrap();
        assert_eq!(MouseCommand::decode_exact(&bytes).unwrap().value_count, 5);
    }
    for operation in [
        MouseOperation::Drop,
        MouseOperation::Drag,
        MouseOperation::DragMove,
    ] {
        let bytes = MouseCommandValues {
            operation,
            command_reference: 1,
            target_reference_kind: 1,
            target_reference_payload: 2,
            values: &two,
        }
        .encode_to_vec()
        .unwrap();
        assert_eq!(MouseCommand::decode_exact(&bytes).unwrap().value_count, 5);
    }
    let bytes = MouseCommandValues {
        operation: MouseOperation::MouseWheel,
        command_reference: 1,
        target_reference_kind: 1,
        target_reference_payload: 2,
        values: &wheel,
    }
    .encode_to_vec()
    .unwrap();
    assert_eq!(MouseCommand::decode_exact(&bytes).unwrap().value_count, 4);
    assert!(
        MouseCommandValues {
            operation: MouseOperation::Drag,
            command_reference: 1,
            target_reference_kind: 1,
            target_reference_payload: 2,
            values: &one
        }
        .encode_to_vec()
        .is_err()
    );
    assert!(
        MouseCommandValues {
            operation: MouseOperation::MouseWheel,
            command_reference: 1,
            target_reference_kind: 1,
            target_reference_payload: 2,
            values: &one
        }
        .encode_to_vec()
        .is_err()
    );
}

#[test]
fn typed_mouse_builder_produces_an_exact_dispatchable_0002_payload() {
    let values = [
        ClientTypedValue::number(7.0),
        ClientTypedValue::number(11.0),
        ClientTypedValue::number(1.0),
        ClientTypedValue::Text(b"map"),
        ClientTypedValue::Text(b"icon-x=7&icon-y=11"),
    ];
    let command = MouseCommandValues {
        operation: MouseOperation::Click,
        command_reference: 0xbbaa,
        target_reference_kind: 1,
        target_reference_payload: 0x0403_0201,
        values: &values,
    };
    let payload = command.encode_to_vec().unwrap();

    assert_eq!(&payload[..10], &[3, 0, 0xaa, 0xbb, 1, 1, 2, 3, 4, 5]);

    let decoded = ClientPacket::decode(kind::INVOKE_VERB, &payload).unwrap();
    let ClientPacket::Command(ClientCommand::Mouse(decoded)) = decoded else {
        panic!("typed mouse payload did not dispatch as a mouse command");
    };
    assert_eq!(decoded.command_reference, 0xbbaa);
    assert_eq!(decoded.operation_kind(), MouseOperation::Click);
    assert_eq!(decoded.target_reference_kind, 1);
    assert_eq!(decoded.target_reference_payload, 0x0403_0201);
    assert_eq!(decoded.typed_values().unwrap(), values);
}

#[test]
fn typed_mouse_builder_is_bounded_and_transactional() {
    let too_many = vec![ClientTypedValue::null(); 256];
    assert!(
        MouseCommandValues {
            command_reference: 0,
            operation: MouseOperation::Click,
            target_reference_kind: 0,
            target_reference_payload: 0,
            values: &too_many,
        }
        .encode_to_vec()
        .is_err()
    );

    let malformed = [ClientTypedValue::Text(b"embedded\0nul")];
    let mut writer = WireWriter::new();
    writer.write_u8(0x5a);
    assert!(
        MouseCommandValues {
            command_reference: 0,
            operation: MouseOperation::Unknown(0xfe),
            target_reference_kind: 0,
            target_reference_payload: 0,
            values: &malformed,
        }
        .encode(&mut writer)
        .is_err()
    );
    assert_eq!(writer.as_slice(), &[0x5a]);

    let unknown_operation = MouseCommandValues {
        command_reference: 0,
        operation: MouseOperation::Unknown(0xfe),
        target_reference_kind: 0,
        target_reference_payload: 0,
        values: &[],
    };
    assert!(unknown_operation.encode_to_vec().is_err());
}

#[test]
fn physical_input_classification_does_not_invent_key_release_or_mouse_slots() {
    use rustydream_protocol::input::{MouseTargetShape, PhysicalInputEvidence};

    let movement = ClientCommand::Movement(MovementCommand { index: 5 });
    assert!(matches!(
        movement.physical_input_evidence(),
        PhysicalInputEvidence::MovementPulse(direction)
            if direction.is_diagonal() && direction.raw() == 5
    ));

    let raw_unknown = ClientCommand::Mouse(MouseCommand {
        operation: 0xfe,
        command_reference: 1,
        target_reference_kind: 0,
        target_reference_payload: 0,
        value_count: 0,
        encoded_values: &[],
    });
    assert_eq!(
        raw_unknown.physical_input_evidence(),
        PhysicalInputEvidence::UnknownMouseOperation(0xfe)
    );
    assert_eq!(
        MouseOperation::Unknown(0xfe).target_shape(),
        MouseTargetShape::Unknown
    );
}

#[test]
fn verb_reference_and_choice_validation_tracks_evidence_strength() {
    use rustydream_protocol::{
        input::{VerbArgumentEvidence, classify_verb_argument},
        packet::VerbInputClass,
    };

    assert_eq!(
        classify_verb_argument(
            VerbInputClass::Reference,
            false,
            ClientTypedValue::unresolved_reference(4, b"target"),
        ),
        VerbArgumentEvidence::ProvenCompatible
    );
    assert_eq!(
        classify_verb_argument(
            VerbInputClass::Reference,
            false,
            ClientTypedValue::Text(b"target")
        ),
        VerbArgumentEvidence::ProvenIncompatible
    );
    assert_eq!(
        classify_verb_argument(VerbInputClass::Reference, true, ClientTypedValue::null()),
        VerbArgumentEvidence::ProvenCompatible
    );
    assert_eq!(
        classify_verb_argument(
            VerbInputClass::ChoiceList,
            false,
            ClientTypedValue::Text(b"red")
        ),
        VerbArgumentEvidence::UnprovenChoiceRepresentation
    );
    assert_eq!(
        classify_verb_argument(VerbInputClass::ChoiceList, true, ClientTypedValue::null()),
        VerbArgumentEvidence::ProvenCompatible
    );
    assert_eq!(
        classify_verb_argument(VerbInputClass::ChoiceList, false, ClientTypedValue::null()),
        VerbArgumentEvidence::ProvenIncompatible
    );
}

#[test]
fn physical_key_evidence_does_not_claim_key_state_framing() {
    use rustydream_protocol::input::{
        PHYSICAL_KEY_WIRE_EVIDENCE_516_1687, PhysicalKeyWireEvidence,
    };
    assert_eq!(
        PHYSICAL_KEY_WIRE_EVIDENCE_516_1687,
        PhysicalKeyWireEvidence::MovementMacroPulseOnly
    );
}
