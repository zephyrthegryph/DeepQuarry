use rustydream_protocol::{
    transport::DecodeError,
    world::{
        ADDITIONAL_ATOM_LIFECYCLE_GRAMMAR_EVIDENCE_516_1687, ATOM_LIFECYCLE_FORMS_516_1687,
        ATOM_LIFECYCLE_RECEIVER_TOPOLOGY_516_1687, AdditionalAtomLifecycleGrammarEvidence,
        AtomLifecycleForm, AtomLifecyclePayload, LIFECYCLE_RECEIVER_EFFECTS_516_1687,
        LIFECYCLE_SECTION_DESCRIPTORS_516_1687, LIFECYCLE_SECTION_SEMANTICS_516_1687,
        LifecycleReferenceWidth, LifecycleSectionSemantic, LifecycleTypedValueEntry,
        MAP_DETACH_REINSERT_GRAMMAR_EVIDENCE_516_1687, MAP_RELOCATION_GRAMMAR_BOUNDARY_516_1687,
        MapDetachReinsertGrammarEvidence, MapInternalValueCodecContext, MapUpdateForm,
        MapUpdatePayload, OpaqueAtomLifecycleEvidence, OpaqueMapUpdateEvidence, SpatialUpdateAxis,
        WorldStateError, WorldStreamState, classify_map_update,
        decode_atom_lifecycle_payload_bounded, decode_lifecycle_typed_value_list,
        decode_map_update_payload_bounded, decode_map_world_update_516_1687,
        encode_atom_lifecycle_payload, encode_lifecycle_typed_value_list,
        encode_map_update_payload, lifecycle_reference_width_bytes,
    },
};

#[test]
fn section_nine_typed_value_list_has_exact_multi_record_boundaries() {
    let entries = [
        LifecycleTypedValueEntry {
            tag: 1,
            value: 0x1122_3344,
        },
        LifecycleTypedValueEntry {
            tag: 7,
            value: 0xaabb_ccdd,
        },
    ];
    let encoded = encode_lifecycle_typed_value_list(&entries).unwrap();
    assert_eq!(encoded.len(), 12);
    assert_eq!(
        decode_lifecycle_typed_value_list(&encoded).unwrap(),
        entries
    );
    for length in 0..encoded.len() {
        assert_eq!(
            decode_lifecycle_typed_value_list(&encoded[..length]),
            Err(DecodeError::InvalidInitializationPacket)
        );
    }
    let mut trailing = encoded;
    trailing.push(0);
    assert_eq!(
        decode_lifecycle_typed_value_list(&trailing),
        Err(DecodeError::InvalidInitializationPacket)
    );
}

#[test]
fn canonical_world_update_exposes_counted_records_not_implicit_scalars() {
    let raw = hex(
        "6702000200010002000130460200000000000000000000000000420200010000040000000001000000000100000000010002000100000001000000000100ffff0000010000000001000801000000000100040000000100000000010000000000000000000000000000",
    );
    let decoded = decode_map_world_update_516_1687(
        &raw,
        MapInternalValueCodecContext {
            reference_width: LifecycleReferenceWidth::ExtendedU32,
            maximum_depth: 32,
            maximum_list_count: u16::MAX as usize,
        },
    )
    .unwrap();
    assert_eq!(decoded.sections.section_1.len(), 0);
    assert_eq!(decoded.sections.section_2.len(), 1);
    assert_eq!(decoded.sections.section_3.len(), 1);
    assert_eq!(decoded.sections.section_4.len(), 1);
    assert_eq!(decoded.sections.section_5.len(), 1);
    assert_eq!(decoded.sections.section_6.len(), 1);
    assert!(decoded.sections.section_7.is_empty());
    assert!(decoded.sections.section_8.is_empty());
    assert!(decoded.sections.section_9.is_empty());
    assert!(decoded.sections.section_10.is_empty());

    let section_2 = decoded.sections.section_2[0];
    assert_eq!(section_2.primary, 0);
    assert_eq!(section_2.context, Some(1));
    assert!(matches!(
        section_2.value,
        rustydream_protocol::world::LifecycleSection2Coordinates::Absolute {
            x: 2,
            y: 1,
            scalar: Some(0)
        }
    ));
    assert_eq!(decoded.sections.section_4[0].value, 8);
    assert_eq!(decoded.sections.section_5[0].value.secondary, 4);
    assert_eq!(decoded.sections.trailing_state, Some(0));
    assert!(decoded.sections.ignored_padding.is_empty());
}

#[test]
fn pinned_static_grammar_provenance_is_explicit_and_bounded() {
    assert_eq!(ATOM_LIFECYCLE_FORMS_516_1687.len(), 6);
    assert!(!ATOM_LIFECYCLE_FORMS_516_1687.contains(&AtomLifecycleForm::Unknown));
    assert_eq!(
        ADDITIONAL_ATOM_LIFECYCLE_GRAMMAR_EVIDENCE_516_1687,
        AdditionalAtomLifecycleGrammarEvidence::NoAdditionalReceiverBranchRecovered
    );
    assert_eq!(
        MAP_DETACH_REINSERT_GRAMMAR_EVIDENCE_516_1687,
        MapDetachReinsertGrammarEvidence::CapturedExactBodies
    );
    assert_eq!(
        MAP_RELOCATION_GRAMMAR_BOUNDARY_516_1687.fixed_lengths,
        [47, 53, 57, 95, 105]
    );
    assert_eq!(
        MAP_RELOCATION_GRAMMAR_BOUNDARY_516_1687.operations_per_payload,
        1
    );
    assert_eq!(
        (
            MAP_RELOCATION_GRAMMAR_BOUNDARY_516_1687.has_explicit_child_reference,
            MAP_RELOCATION_GRAMMAR_BOUNDARY_516_1687.has_record_count,
        ),
        (false, false)
    );
    assert_eq!(
        ATOM_LIFECYCLE_RECEIVER_TOPOLOGY_516_1687.header_optional_u16_mask,
        0x06
    );
    assert_eq!(
        ATOM_LIFECYCLE_RECEIVER_TOPOLOGY_516_1687.counted_sections,
        10
    );
    assert_eq!(
        lifecycle_reference_width_bytes(LifecycleReferenceWidth::CompactU16),
        2
    );
    assert_eq!(
        lifecycle_reference_width_bytes(LifecycleReferenceWidth::ExtendedU32),
        4
    );
    assert_eq!(LIFECYCLE_SECTION_DESCRIPTORS_516_1687.len(), 10);
    assert_eq!(
        LIFECYCLE_SECTION_DESCRIPTORS_516_1687[1].fixed_u16_fields,
        3
    );
    assert!(LIFECYCLE_SECTION_DESCRIPTORS_516_1687[2].secondary_reference);
    assert_eq!(
        LIFECYCLE_SECTION_DESCRIPTORS_516_1687[8].version_gate,
        Some(0x0200)
    );
    assert_eq!(
        LIFECYCLE_SECTION_DESCRIPTORS_516_1687[9].version_gate,
        Some(0x0202)
    );
    assert_eq!(
        &LIFECYCLE_SECTION_SEMANTICS_516_1687[..5],
        &[
            LifecycleSectionSemantic::Removal,
            LifecycleSectionSemantic::CreationOrSpatial,
            LifecycleSectionSemantic::Unresolved,
            LifecycleSectionSemantic::Direction,
            LifecycleSectionSemantic::Appearance,
        ]
    );
    assert!(matches!(
        LIFECYCLE_RECEIVER_EFFECTS_516_1687[2],
        rustydream_protocol::world::LifecycleReceiverEffect::DirectReferenceLink {
            field_offset: 0x64
        }
    ));
    assert!(matches!(
        LIFECYCLE_RECEIVER_EFFECTS_516_1687[5],
        rustydream_protocol::world::LifecycleReceiverEffect::PackedRectangleStore {
            callee: 0x1007_aee0,
            ..
        }
    ));
    assert!(matches!(
        LIFECYCLE_RECEIVER_EFFECTS_516_1687[9],
        rustydream_protocol::world::LifecycleReceiverEffect::VisualStateReplacement
    ));
}

#[test]
fn captured_forms_map_to_receiver_section_counts() {
    let cases = [
        (
            "010100000000020000000000000000000000",
            [1, 0, 0, 0, 0, 0, 0, 0, 0, 0],
        ),
        (
            "01000000000100000000020008000000000000000000",
            [0, 0, 0, 0, 1, 0, 0, 0, 0, 0],
        ),
        (
            "01000100000000020001000000000001000000000200ffff00000000000000000000",
            [0, 1, 0, 0, 0, 0, 0, 0, 0, 0],
        ),
        (
            "0100000001000000000200040100000000020007000000000000000000",
            [0, 0, 0, 1, 0, 0, 0, 0, 0, 0],
        ),
        (
            "01000100000000020001000100000001000000000200ffff000001000000000200040100000000020007000000000000000000",
            [0, 1, 0, 1, 0, 0, 0, 0, 0, 0],
        ),
    ];
    for (raw, expected) in cases {
        let raw = hex(raw);
        let decoded = decode_atom_lifecycle_payload_bounded(&raw, raw.len()).unwrap();
        assert_eq!(decoded.section_counts(), Some(expected));
    }

    let two_create = hex(
        "0100020000000002000100030000000100000003000100030000000200000000020001000000010000000300ffff000002000000000200020100000003000202000000000200080000000100000003000800000002000000000200000000000000000001000000030000000000000000000000000000",
    );
    let decoded = decode_atom_lifecycle_payload_bounded(&two_create, two_create.len()).unwrap();
    assert_eq!(decoded.section_counts().unwrap()[1], 2);
}

#[test]
fn every_unrecognized_header_byte_remains_bounded_and_lossless() {
    for header in 0u8..=u8::MAX {
        let raw = [header];
        let decoded = decode_atom_lifecycle_payload_bounded(&raw, 1).unwrap();
        assert!(matches!(decoded, AtomLifecyclePayload::Unknown(_)));
        assert_eq!(encode_atom_lifecycle_payload(decoded).unwrap(), raw);
    }
    for malformed in [&[1, 0][..], &[1, 1][..]] {
        assert_eq!(
            decode_atom_lifecycle_payload_bounded(malformed, 2),
            Err(DecodeError::InvalidInitializationPacket)
        );
    }
}

fn hex(value: &str) -> Vec<u8> {
    (0..value.len())
        .step_by(2)
        .map(|at| u8::from_str_radix(&value[at..at + 2], 16).unwrap())
        .collect()
}

#[test]
fn map_forms_are_bounded_and_round_trip_opaque_bytes() {
    let y_move = hex(
        "050100010001304600000000000000000000000000004201000100000100000000010001000100000001000000000100ffff00000000000000000000",
    );
    assert_eq!(
        classify_map_update(&y_move),
        Ok(MapUpdateForm::SpatialChange)
    );
    let decoded = decode_map_update_payload_bounded(&y_move, 60).unwrap();
    assert_eq!(decoded.changed_axis(), Some(SpatialUpdateAxis::Vertical));
    assert!(matches!(
        decoded,
        MapUpdatePayload::SpatialChange {
            discriminator: 5,
            ..
        }
    ));
    assert_eq!(encode_map_update_payload(decoded).unwrap(), y_move);

    let unknown = [0x44, 1, 2, 3];
    let decoded = decode_map_update_payload_bounded(&unknown, unknown.len()).unwrap();
    assert_eq!(encode_map_update_payload(decoded).unwrap(), unknown);
    assert!(matches!(
        decode_map_update_payload_bounded(&unknown, 3),
        Err(DecodeError::FrameTooLarge {
            declared: 4,
            maximum: 3
        })
    ));
}

#[test]
fn detach_and_reinsertion_sized_unknown_forms_remain_lossless_and_state_neutral() {
    // The captures recorded these lengths but did not retain their plaintext
    // bodies. Exercise selector collisions to ensure the decoder does not
    // force them through the narrower 22/60/77-byte known grammars.
    for mut raw in [vec![0_u8; 12], vec![0_u8; 105]] {
        for discriminator in [0x01, 0x03, 0x05] {
            raw[0] = discriminator;
            assert_eq!(
                classify_map_update(&raw),
                Ok(MapUpdateForm::Unknown(discriminator))
            );
            let decoded = decode_map_update_payload_bounded(&raw, 105).unwrap();
            assert_eq!(
                decoded.opaque_evidence(),
                if raw.len() == 12 {
                    OpaqueMapUpdateEvidence::DetachSized
                } else {
                    OpaqueMapUpdateEvidence::ReinsertionSized
                }
            );
            assert_eq!(encode_map_update_payload(decoded.clone()).unwrap(), raw);

            let mut state = WorldStreamState::new([1, 1, 1], 1).unwrap();
            let before_position = state.implicit_map_position();
            let before_appearance = state.implicit_map_appearance();
            assert!(matches!(
                state.apply_map_update(&decoded).unwrap(),
                rustydream_protocol::world::MapStateDelta::Unknown {
                    discriminator: value
                } if value == discriminator
            ));
            assert_eq!(state.implicit_map_position(), before_position);
            assert_eq!(state.implicit_map_appearance(), before_appearance);
        }
    }
}

#[test]
fn retained_interactive_corpus_77_byte_map_update_is_typed_and_lossless() {
    let payload = hex(
        "030300020001304602000000000000000000000000004203000200000100000000010003000200000001000000000100ffff000001000000000100040100000000010006000000000000000000",
    );
    let decoded = decode_map_update_payload_bounded(&payload, 77).unwrap();
    assert!(matches!(
        decoded,
        MapUpdatePayload::SpatialAndAppearanceChange {
            discriminator: 0x03,
            coordinates,
            appearance_id: 6,
            ..
        } if coordinates.x_minus_one == 3 && coordinates.y_minus_one == 2
    ));
    assert_eq!(encode_map_update_payload(decoded.clone()).unwrap(), payload);

    let world = WorldStreamState::new([1, 1, 1], 1).unwrap();
    assert_eq!(
        world.validate_map_update(&decoded),
        Err(WorldStateError::UnknownAppearance(6))
    );
}

#[test]
fn headless_detach_visibility_and_mob_class_lifecycle_are_typed() {
    let detach = vec![0; 12];
    let decoded = decode_map_update_payload_bounded(&detach, 105).unwrap();
    assert!(matches!(decoded, MapUpdatePayload::Detach(_)));
    assert_eq!(encode_map_update_payload(decoded).unwrap(), detach);

    let reinsert = hex(
        "6701000100010001000130460000000000000000000000000000420100010000040000000001000000000100000000010001000100000001000000000100ffff0000010000000001000201000000000100050000000100000000010000000000000000000000000000",
    );
    let decoded = decode_map_update_payload_bounded(&reinsert, 105).unwrap();
    assert!(matches!(decoded, MapUpdatePayload::WorldUpdate { .. }));
    assert_eq!(encode_map_update_payload(decoded).unwrap(), reinsert);

    for (raw, added) in [
        (
            hex("01000000000000000001000000000100010002000000000000"),
            true,
        ),
        (hex("0100000000000000000100000000010000000000"), false),
    ] {
        let decoded = decode_map_update_payload_bounded(&raw, 105).unwrap();
        assert!(
            matches!(decoded, MapUpdatePayload::VisibilityChange { added: value, .. } if value == added)
        );
        assert_eq!(encode_map_update_payload(decoded).unwrap(), raw);
    }

    let creation = hex(
        "01000101000000030000000200000001010000000300ffff0000010100000003000201010000000300060000000101000000030000000000000000000000000000",
    );
    let movement = hex("01000101000000030002000200000001010000000300ffff00000000000000000000");
    let removal = hex("010101000000030000000000000000000000");
    for raw in [&creation, &movement, &removal] {
        let decoded = decode_map_update_payload_bounded(raw, 105).unwrap();
        assert!(matches!(decoded, MapUpdatePayload::AtomLifecycle(_)));
        assert_eq!(encode_map_update_payload(decoded).unwrap(), *raw);
    }
}

#[test]
fn reinsertion_matrix_maps_counted_records_without_inventing_implicit_state() {
    let samples = [
        (
            "6700000200000002000130460000000000000000000000000000420000000000040000000001000000000100000000010000000000000001000000000100ffff0000010000000001000201000000000100050000000100000000010000000000000000000000000000",
            [0, 0],
            2,
            5,
        ),
        (
            "6702000200010002000130460000000000000000000000000000420200010000040000000001000000000100000000010002000100000001000000000100ffff0000010000000001000201000000000100050000000100000000010000000000000000000000000000",
            [2, 1],
            2,
            5,
        ),
        (
            "6702000200010002000130460200000000000000000000000000420200010000040000000001000000000100000000010002000100000001000000000100ffff0000010000000001000801000000000100040000000100000000010000000000000000000000000000",
            [2, 1],
            8,
            4,
        ),
        (
            "6702000200010002000130460200000000000000000000000000420200010000040000000001000000000100000000010002000100000001000000000100ffff0000010000000001000801000000000100060000000100000000010000000000000000000000000000",
            [2, 1],
            8,
            6,
        ),
    ];
    for (raw, coordinates, section_4_value, section_5_secondary) in samples {
        let raw = hex(raw);
        let decoded = decode_map_update_payload_bounded(&raw, 105).unwrap();
        let MapUpdatePayload::WorldUpdate { update, .. } = &decoded else {
            panic!("expected canonical world update");
        };
        let rustydream_protocol::world::LifecycleSection2Coordinates::Absolute { x, y, .. } =
            update.sections.section_2[0].value
        else {
            panic!("expected absolute section-2 coordinates");
        };
        assert_eq!([x, y], coordinates);
        assert_eq!(update.sections.section_4[0].value, section_4_value);
        assert_eq!(
            update.sections.section_5[0].value.secondary,
            section_5_secondary
        );
        assert_eq!(encode_map_update_payload(decoded).unwrap(), raw);
    }

    let mut malformed = hex(samples[0].0);
    malformed[42] = 0xff;
    assert_eq!(
        decode_map_update_payload_bounded(&malformed, 105),
        Err(DecodeError::InvalidInitializationPacket)
    );

    let baseline = hex(samples[0].0);
    let decoded = decode_map_update_payload_bounded(&baseline, 105).unwrap();
    let mut state = WorldStreamState::new([4, 4, 1], 16).unwrap();
    let delta = state.apply_map_update(&decoded).unwrap();
    assert_eq!(state.implicit_map_position(), None);
    assert_eq!(state.implicit_map_appearance(), None);
    assert!(matches!(
        delta,
        rustydream_protocol::world::MapStateDelta::WorldUpdated {
            section_counts: [0, 1, 1, 1, 1, 1, 0, 0, 0, 0]
        }
    ));
}

#[test]
fn container_and_turf_relocation_differentials_are_typed_and_transactional() {
    use rustydream_protocol::world::{
        MAP_UPDATE_GENERIC_VALUE_EVIDENCE_516_1687, MapUpdateExtendedFlags,
        MapUpdateGenericValueEvidence5161687,
    };

    let all_extended = MapUpdateExtendedFlags::new(0xff);
    assert_eq!(all_extended.payload_width_516_1687(), 34);
    assert!(all_extended.contains(MapUpdateExtendedFlags::RESERVED_80));
    assert_eq!(
        MAP_UPDATE_GENERIC_VALUE_EVIDENCE_516_1687,
        MapUpdateGenericValueEvidence5161687::InternalIValue42TypeSwitchNotClientFiveTag
    );

    let contained = hex(
        "0701000200010002000002000000003046000000000000000000000000000042010001000100000000010000000000000000000000",
    );
    let decoded = decode_map_update_payload_bounded(&contained, 105).unwrap();
    let MapUpdatePayload::ContainerRelocation { fields, .. } = decoded else {
        panic!("expected container relocation");
    };
    assert_eq!(fields.container_slot, 0);
    assert_eq!(fields.header_flags.raw(), 0x07);
    assert!(
        fields
            .header_flags
            .contains(rustydream_protocol::world::MapUpdateHeaderFlags::READ_PRIMARY_U16_PAIR)
    );
    assert!(
        fields
            .header_flags
            .contains(rustydream_protocol::world::MapUpdateHeaderFlags::READ_SECONDARY_U16_PAIR)
    );
    assert_eq!(fields.header_flags.direct_optional_width(), 8);
    assert_eq!(
        fields.source,
        rustydream_protocol::world::ContainerRelocationSource::Turf
    );
    assert_eq!(
        [
            fields.coordinates.x_minus_one,
            fields.coordinates.y_minus_one
        ],
        [1, 1]
    );
    assert_eq!(
        encode_map_update_payload(decoded.clone()).unwrap(),
        contained
    );

    let detached = hex(
        "670300020002000200000202000000304600000000000000000000000000004203000200000400000000010000000000000000000000000000",
    );
    let decoded_detached = decode_map_update_payload_bounded(&detached, 105).unwrap();
    let MapUpdatePayload::ContainerRelocation { fields, .. } = decoded_detached else {
        panic!("expected detached-to-container relocation");
    };
    assert_eq!(
        fields.source,
        rustydream_protocol::world::ContainerRelocationSource::Detached
    );
    assert_eq!(fields.container_slot, 2);
    assert_eq!(fields.header_flags.raw(), 0x67);
    assert!(
        fields
            .header_flags
            .contains(rustydream_protocol::world::MapUpdateHeaderFlags::READ_CLIENT_STATE_BYTE)
    );
    assert!(
        fields
            .header_flags
            .contains(rustydream_protocol::world::MapUpdateHeaderFlags::READ_GENERIC_VALUE)
    );
    assert_eq!(fields.header_flags.direct_optional_width(), 9);
    assert_eq!(
        [
            fields.coordinates.x_minus_one,
            fields.coordinates.y_minus_one
        ],
        [3, 2]
    );
    assert_eq!(
        encode_map_update_payload(decoded_detached).unwrap(),
        detached
    );

    let container_to_container = hex(
        "0701000200010002000002010000003046020000000000000000000000000042010001000000000000000000000000",
    );
    let decoded_chain = decode_map_update_payload_bounded(&container_to_container, 105).unwrap();
    let MapUpdatePayload::ContainerRelocation { fields, .. } = decoded_chain else {
        unreachable!()
    };
    assert_eq!(fields.source_container_slot, Some(2));
    let contradictory = MapUpdatePayload::ContainerRelocation {
        fields: rustydream_protocol::world::ContainerRelocationFields {
            source_container_slot: Some(1),
            ..fields
        },
        raw: &container_to_container,
    };
    assert!(encode_map_update_payload(contradictory).is_err());
    assert!(matches!(
        decoded_chain,
        MapUpdatePayload::ContainerRelocation {
            fields: rustydream_protocol::world::ContainerRelocationFields {
                source: rustydream_protocol::world::ContainerRelocationSource::Container,
                ..
            },
            ..
        }
    ));
    assert_eq!(
        encode_map_update_payload(decoded_chain.clone()).unwrap(),
        container_to_container
    );
    let concatenated = [
        container_to_container.as_slice(),
        container_to_container.as_slice(),
    ]
    .concat();
    assert!(matches!(
        decode_map_update_payload_bounded(&concatenated, concatenated.len()).unwrap(),
        MapUpdatePayload::Unknown { .. }
    ));

    let mut nested = WorldStreamState::new([4, 4, 1], 16).unwrap();
    nested
        .apply_atom_lifecycle(&hex(
            "01000200000000020001000200000001000000030003000200000002000000000200ffff0000010000000300ffff000002000000000200020100000003000202000000000200040000000100000003000400000002000000000200000000000000000001000000030000000000000000000000000000",
        ))
        .unwrap();
    nested.apply_map_update(&decoded_chain).unwrap();
    assert!(matches!(
        nested.implicit_map_location(),
        rustydream_protocol::world::ImplicitMapLocation::Container { slot: 1, .. }
    ));
    assert!(matches!(
        nested.apply_map_update(&decoded_chain),
        Err(WorldStateError::MapRelocationSourceMismatch { .. })
    ));
    assert!(matches!(
        nested.implicit_map_location(),
        rustydream_protocol::world::ImplicitMapLocation::Container { slot: 1, .. }
    ));

    let turf = hex(
        "07000002000000020001304602000000000000000000000000004200000000000100000000010000000000000001000000000100ffff0000010000000001000801000000000100070000000100000000010000000000000000000000000000",
    );
    let decoded_turf = decode_map_update_payload_bounded(&turf, 105).unwrap();
    let MapUpdatePayload::WorldUpdate { update, .. } = &decoded_turf else {
        panic!("expected canonical world update");
    };
    // A creation record in DreamDaemon's form (positions, link, direction, appearance, rect),
    // then empty sections 7-10 and the trailing state byte.
    assert!(update.sections.section_1.is_empty());
    for len in [
        update.sections.section_2.len(),
        update.sections.section_3.len(),
        update.sections.section_4.len(),
        update.sections.section_5.len(),
        update.sections.section_6.len(),
    ] {
        assert_eq!(len, 1);
    }
    assert!(update.sections.section_7.is_empty());
    assert!(update.sections.section_9.is_empty());
    assert!(update.sections.section_10.is_empty());
    assert_eq!(update.sections.trailing_state, Some(0));
    assert_eq!(
        encode_map_update_payload(decoded_turf.clone()).unwrap(),
        turf
    );

    let mut state = WorldStreamState::new([4, 4, 1], 16).unwrap();
    assert_eq!(
        state.apply_map_update(&decoded),
        Err(WorldStateError::UnknownContainerSlot(0))
    );
    state
        .register_appearance(&hex(
            "04000000636f6e7461696e6572000000000000626c75650063000020002000000000000204000000000001ffff0000000000000000000040400000",
        ))
        .unwrap();
    state
        .apply_atom_lifecycle(&hex(
            "01000100000000020001000100000001000000000200ffff0000010000000002000201000000000200040000000100000000020000000000000000000000000000",
        ))
        .unwrap();
    state.apply_map_update(&decoded).unwrap();
    assert_eq!(state.implicit_map_position(), Some([1, 1]));
    assert_eq!(
        state.implicit_map_location(),
        rustydream_protocol::world::ImplicitMapLocation::Container {
            slot: 0,
            x_minus_one: 1,
            y_minus_one: 1,
        }
    );

    // The 53-byte grammar says the source is turf. Once the same connection
    // has established containment, replaying it is a source-class mismatch
    // and must not mutate location state.
    assert!(matches!(
        state.apply_map_update(&decoded),
        Err(WorldStateError::MapRelocationSourceMismatch {
            expected: rustydream_protocol::world::ContainerRelocationSource::Turf,
            ..
        })
    ));
    assert_eq!(
        state.implicit_map_location(),
        rustydream_protocol::world::ImplicitMapLocation::Container {
            slot: 0,
            x_minus_one: 1,
            y_minus_one: 1,
        }
    );

    assert!(matches!(
        state.apply_map_update(&decoded_turf).unwrap(),
        rustydream_protocol::world::MapStateDelta::WorldUpdated {
            section_counts: [0, 1, 1, 1, 1, 1, 0, 0, 0, 0]
        }
    ));
    assert_eq!(state.implicit_map_position(), Some([1, 1]));
    assert_eq!(state.implicit_map_appearance(), None);
    assert_eq!(
        state.implicit_map_location(),
        rustydream_protocol::world::ImplicitMapLocation::Container {
            slot: 0,
            x_minus_one: 1,
            y_minus_one: 1,
        }
    );
    assert!(matches!(
        state.apply_map_update(&decoded),
        Err(WorldStateError::MapRelocationSourceMismatch { .. })
    ));

    let detach = decode_map_update_payload_bounded(&[0; 12], 12).unwrap();
    state.apply_map_update(&detach).unwrap();
    assert_eq!(
        state.implicit_map_location(),
        rustydream_protocol::world::ImplicitMapLocation::Detached
    );
    let detached_to_slot_zero = hex(
        "670100020001000200000200000000304600000000000000000000000000004201000100000400000000010000000000000000000000000000",
    );
    let detached_to_slot_zero =
        decode_map_update_payload_bounded(&detached_to_slot_zero, 57).unwrap();
    state.apply_map_update(&detached_to_slot_zero).unwrap();
    assert!(matches!(
        state.last_map_delta(),
        Some(
            rustydream_protocol::world::MapStateDelta::ContainerRelocated {
                source: rustydream_protocol::world::ContainerRelocationSource::Detached,
                container_slot: 0,
                ..
            }
        )
    ));

    let mut malformed = contained;
    malformed[32] ^= 1;
    assert_eq!(
        decode_map_update_payload_bounded(&malformed, 105),
        Err(DecodeError::InvalidInitializationPacket)
    );
}

#[test]
fn map_state_deltas_validate_dimensions_and_commit_transactionally() {
    let move_y = hex(
        "050100010001304600000000000000000000000000004201000100000100000000010001000100000001000000000100ffff00000000000000000000",
    );
    let update = decode_map_update_payload_bounded(&move_y, 60).unwrap();
    let mut state = WorldStreamState::new([2, 2, 1], 4).unwrap();
    let delta = state.apply_map_update(&update).unwrap();
    assert_eq!(state.implicit_map_position(), Some([1, 1]));
    assert_eq!(state.last_map_delta(), Some(delta));

    let mut too_small = WorldStreamState::new([1, 1, 1], 1).unwrap();
    assert_eq!(
        too_small.apply_map_update(&update),
        Err(WorldStateError::CoordinateOverflow)
    );
    assert_eq!(too_small.implicit_map_position(), None);
    assert_eq!(too_small.last_map_delta(), None);

    let unknown_bytes = [0x44, 1];
    let unknown = decode_map_update_payload_bounded(&unknown_bytes, 2).unwrap();
    too_small.apply_map_update(&unknown).unwrap();
    assert_eq!(too_small.implicit_map_position(), None);
    assert!(matches!(
        too_small.last_map_delta(),
        Some(rustydream_protocol::world::MapStateDelta::Unknown {
            discriminator: 0x44
        })
    ));
}

#[test]
fn lifecycle_known_and_unknown_forms_round_trip_losslessly() {
    let samples = [
        hex("010000000000000000000000"),
        hex("010100000000020000000000000000000000"),
        hex("01000000000100000000020008000000000000000000"),
        hex("01000100000000020001000000000001000000000200ffff00000000000000000000"),
        hex("0100000001000000000200040100000000020007000000000000000000"),
        hex(
            "01000100000000020001000100000001000000000200ffff000001000000000200040100000000020007000000000000000000",
        ),
        vec![0x7f, 3, 2, 1],
    ];
    for sample in samples {
        let decoded = decode_atom_lifecycle_payload_bounded(&sample, sample.len()).unwrap();
        assert_eq!(encode_atom_lifecycle_payload(decoded).unwrap(), sample);
    }

    let combined = hex(
        "01000100000000020001000100000001000000000200ffff000001000000000200040100000000020007000000000000000000",
    );
    assert!(matches!(
        decode_atom_lifecycle_payload_bounded(&combined, combined.len()).unwrap(),
        AtomLifecyclePayload::CombinedChange { .. }
    ));
    assert_eq!(
        decode_atom_lifecycle_payload_bounded(&combined, combined.len())
            .unwrap()
            .form(),
        AtomLifecycleForm::CombinedChange
    );

    let malformed_known = [1, 1, 0];
    assert_eq!(
        decode_atom_lifecycle_payload_bounded(&malformed_known, 32),
        Err(DecodeError::InvalidInitializationPacket)
    );
    let malformed_creation_prefix = [1, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0];
    assert_eq!(
        decode_atom_lifecycle_payload_bounded(
            &malformed_creation_prefix,
            malformed_creation_prefix.len()
        ),
        Err(DecodeError::InvalidInitializationPacket)
    );
    assert!(
        encode_atom_lifecycle_payload(AtomLifecyclePayload::Unknown(&malformed_creation_prefix))
            .is_err(),
        "unknown representation bypassed a malformed creation-family prefix"
    );
    for length in 2..65 {
        if [12, 22, 29, 34, 51].contains(&length) {
            continue;
        }
        let mut candidate = vec![0; length];
        candidate[..2].copy_from_slice(&[1, 0]);
        assert!(
            decode_atom_lifecycle_payload_bounded(&candidate, length).is_err(),
            "shared known prefix accepted unproven length {length}"
        );
        assert!(
            encode_atom_lifecycle_payload(AtomLifecyclePayload::Unknown(&candidate)).is_err(),
            "unknown encoder bypassed shared known prefix at length {length}"
        );
    }
    assert!(matches!(
        decode_atom_lifecycle_payload_bounded(&[0; 8], 7),
        Err(DecodeError::FrameTooLarge { .. })
    ));

    let unknown = decode_atom_lifecycle_payload_bounded(&[0x7f], 1).unwrap();
    assert_eq!(unknown.form(), AtomLifecycleForm::Unknown);
    assert!(matches!(unknown, AtomLifecyclePayload::Unknown([0x7f])));
    assert_eq!(
        unknown.opaque_evidence(),
        Some(OpaqueAtomLifecycleEvidence::UnrecognizedPrefix(0x7f))
    );

    let empty = decode_atom_lifecycle_payload_bounded(&[], 0).unwrap();
    assert_eq!(
        empty.opaque_evidence(),
        Some(OpaqueAtomLifecycleEvidence::Empty)
    );

    let mut state = WorldStreamState::new([1, 1, 1], 1).unwrap();
    assert!(matches!(
        state.apply_atom_lifecycle(&[0x7f, 3, 2, 1]).unwrap(),
        rustydream_protocol::world::AtomLifecycle::Unknown {
            discriminator: Some(0x7f),
            length: 4
        }
    ));
    assert!(state.atom(0x0203).is_none());

    let creation = hex("010000000000000000000000");
    assert!(
        encode_atom_lifecycle_payload(AtomLifecyclePayload::Unknown(&creation)).is_err(),
        "unknown representation bypassed the known creation grammar"
    );
    let removal = hex("010100000000020000000000000000000000");
    assert!(encode_atom_lifecycle_payload(AtomLifecyclePayload::Unknown(&removal)).is_err());
}
