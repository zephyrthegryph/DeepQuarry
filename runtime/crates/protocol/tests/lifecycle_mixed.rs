use rustydream_protocol::{
    packet::{OutboundServerBuilder, ServerPacket, kind},
    world::{
        LifecycleHeader5161687, LifecycleInterpolatedPosition, LifecycleInterpolationScalar,
        LifecycleMixedCodecContext, LifecycleMixedPacket, LifecycleMixedRecord,
        LifecycleMixedState, LifecyclePackedRectangle, LifecycleReferencePair,
        LifecycleReferenceWidth, LifecycleSection2Coordinates, LifecycleTypedValueEntry,
        LifecycleVisualStateBlock, decode_lifecycle_mixed_packet, encode_lifecycle_mixed_packet,
    },
};

fn record<T>(primary: u32, value: T) -> LifecycleMixedRecord<T> {
    LifecycleMixedRecord {
        primary,
        context: Some(7),
        value,
    }
}

fn all_sections() -> LifecycleMixedPacket {
    LifecycleMixedPacket {
        header: LifecycleHeader5161687 {
            raw_flags: 1,
            optional_word_02: None,
            optional_word_04: None,
        },
        section_1: vec![],
        section_2: vec![record(
            10,
            LifecycleSection2Coordinates::Absolute {
                x: 20,
                y: 30,
                scalar: Some(2),
            },
        )],
        section_3: vec![record(10, LifecycleReferencePair { secondary: 10 })],
        section_4: vec![record(10, 4)],
        section_5: vec![record(10, LifecycleReferencePair { secondary: 99 })],
        section_6: vec![record(
            10,
            LifecyclePackedRectangle {
                x: -2,
                y: 3,
                width: 32,
                height: 64,
            },
        )],
        section_7: vec![record(
            10,
            LifecyclePackedRectangle {
                x: 0,
                y: 0,
                width: 64,
                height: 64,
            },
        )],
        section_8: vec![record(
            10,
            LifecycleInterpolatedPosition {
                x: 21,
                y: 31,
                scalar: LifecycleInterpolationScalar::ExplicitBits(0x3f80_0000),
            },
        )],
        section_9: vec![record(
            10,
            vec![LifecycleTypedValueEntry { tag: 2, value: 44 }],
        )],
        trailing_state: None,
        section_10: Some(record(
            10,
            LifecycleVisualStateBlock {
                scalar_0c: 1,
                scalar_0e: 2,
                scalar_14: 3,
                scalar_10_bits: 0x3f80_0000,
                fixed_words: [0; 9],
                matrix_values: vec![1, 2],
                gradient_stops: vec![[3, 4]],
                gradient_flags: Some([5, 6]),
                property_tail: vec![0, 0],
            },
        )),
    }
}

#[test]
fn mixed_packet_round_trips_every_section_and_builder() {
    let context = LifecycleMixedCodecContext::PINNED_516_1687;
    let packet = all_sections();
    let bytes = encode_lifecycle_mixed_packet(&packet, context).unwrap();
    assert_eq!(
        decode_lifecycle_mixed_packet(&bytes, context).unwrap(),
        packet
    );
    let typed = ServerPacket::LifecycleMixed(Box::new(packet));
    let encoded = OutboundServerBuilder::new().encode(&typed).unwrap();
    assert_eq!(encoded.kind, kind::server::ATOM_LIFECYCLE);
    assert_eq!(encoded.payload, bytes);
    let contextual = OutboundServerBuilder::new()
        .encode_lifecycle_mixed(typed_lifecycle(&typed), context)
        .unwrap();
    assert_eq!(contextual, encoded);
    assert!(matches!(
        ServerPacket::decode_lifecycle_mixed(&bytes, context).unwrap(),
        ServerPacket::LifecycleMixed(_)
    ));
}

fn typed_lifecycle<'a>(packet: &'a ServerPacket<'_>) -> &'a LifecycleMixedPacket {
    match packet {
        ServerPacket::LifecycleMixed(value) => value,
        _ => unreachable!(),
    }
}

#[test]
fn legacy_section_two_uses_explicit_origin_and_no_optional_record_context() {
    let context = LifecycleMixedCodecContext {
        protocol_revision: 0x01bf,
        primary_reference_width: LifecycleReferenceWidth::CompactU16,
        secondary_reference_width: LifecycleReferenceWidth::CompactU16,
        legacy_section_2_origin: [100, 200],
        ..LifecycleMixedCodecContext::PINNED_516_1687
    };
    let mut packet = all_sections();
    packet.section_2 = vec![LifecycleMixedRecord {
        primary: 10,
        context: None,
        value: LifecycleSection2Coordinates::LegacyDelta {
            delta_x: -5,
            delta_y: 7,
        },
    }];
    packet.section_3.clear();
    packet.section_4.clear();
    packet.section_5.clear();
    packet.section_6.clear();
    packet.section_7.clear();
    packet.section_8.clear();
    packet.section_9.clear();
    packet.section_10 = None;
    let bytes = encode_lifecycle_mixed_packet(&packet, context).unwrap();
    let decoded = decode_lifecycle_mixed_packet(&bytes, context).unwrap();
    assert_eq!(
        decoded.section_2[0]
            .value
            .resolved(context.legacy_section_2_origin),
        Some([95, 207])
    );
    let mut state = LifecycleMixedState::default();
    state.apply(&decoded, context).unwrap();
    assert_eq!(state.coordinates(10), Some([95, 207]));
}

#[test]
fn section_ten_is_terminal_bounded_and_rejects_trailing_or_multiple_records() {
    let context = LifecycleMixedCodecContext::PINNED_516_1687;
    let mut bytes = encode_lifecycle_mixed_packet(&all_sections(), context).unwrap();
    bytes.extend_from_slice(&[0xaa]);
    assert!(decode_lifecycle_mixed_packet(&bytes, context).is_err());

    let empty = LifecycleMixedPacket {
        header: LifecycleHeader5161687 {
            raw_flags: 0,
            optional_word_02: None,
            optional_word_04: None,
        },
        section_1: vec![],
        section_2: vec![],
        section_3: vec![],
        section_4: vec![],
        section_5: vec![],
        section_6: vec![],
        section_7: vec![],
        section_8: vec![],
        section_9: vec![],
        section_10: None,
        trailing_state: None,
    };
    let mut malformed = encode_lifecycle_mixed_packet(&empty, context).unwrap();
    *malformed.last_mut().unwrap() = 2;
    assert!(decode_lifecycle_mixed_packet(&malformed, context).is_err());
}

#[test]
fn state_application_is_transactional_on_late_invalid_ownership() {
    let context = LifecycleMixedCodecContext::PINNED_516_1687;
    let mut state = LifecycleMixedState::default();
    let good = all_sections();
    state.apply(&good, context).unwrap();
    let before = state.clone();
    let mut bad = all_sections();
    bad.header.raw_flags = 0;
    bad.section_2.clear();
    bad.section_9.push(record(777, vec![]));
    assert!(state.apply(&bad, context).is_err());
    assert_eq!(state, before);
}

#[test]
fn all_header_flag_bytes_are_either_strictly_typed_or_rejected() {
    let context = LifecycleMixedCodecContext::PINNED_516_1687;
    for flags in 0u8..=255 {
        let packet = LifecycleMixedPacket {
            header: LifecycleHeader5161687 {
                raw_flags: flags,
                optional_word_02: (flags & 2 != 0).then_some(1),
                optional_word_04: (flags & 4 != 0).then_some(2),
            },
            section_1: vec![],
            section_2: vec![],
            section_3: vec![],
            section_4: vec![],
            section_5: vec![],
            section_6: vec![],
            section_7: vec![],
            section_8: vec![],
            section_9: vec![],
            section_10: None,
            trailing_state: None,
        };
        let bytes = encode_lifecycle_mixed_packet(&packet, context).unwrap();
        assert_eq!(
            decode_lifecycle_mixed_packet(&bytes, context).is_ok(),
            flags & !7 == 0
        );
    }
}

#[test]
fn every_structural_truncation_of_a_complete_mixed_packet_is_rejected() {
    let context = LifecycleMixedCodecContext::PINNED_516_1687;
    let bytes = encode_lifecycle_mixed_packet(&all_sections(), context).unwrap();
    // An empty property stream after the length-delimited visual body is
    // receiver-valid, so removing its optional 00 00 terminator is not a
    // structural truncation. Every earlier cut must fail.
    for end in 0..bytes.len() - 2 {
        assert!(
            decode_lifecycle_mixed_packet(&bytes[..end], context).is_err(),
            "accepted truncation at {end} of {}",
            bytes.len()
        );
    }
    assert!(decode_lifecycle_mixed_packet(&bytes[..bytes.len() - 1], context).is_err());
}

#[test]
fn revision_boundaries_select_exact_context_coordinate_and_section_gates() {
    for revision in [
        0x01bf, 0x01c0, 0x01cf, 0x01d0, 0x01ff, 0x0200, 0x0201, 0x0202,
    ] {
        let context = LifecycleMixedCodecContext {
            protocol_revision: revision,
            ..LifecycleMixedCodecContext::PINNED_516_1687
        };
        let record_context = (revision >= 0x01c0).then_some(9);
        let coordinates = if revision < 0x01d0 {
            LifecycleSection2Coordinates::LegacyDelta {
                delta_x: 1,
                delta_y: -1,
            }
        } else {
            LifecycleSection2Coordinates::Absolute {
                x: 1,
                y: 2,
                scalar: (revision >= 0x0200).then_some(3),
            }
        };
        let packet = LifecycleMixedPacket {
            header: LifecycleHeader5161687 {
                raw_flags: 0,
                optional_word_02: None,
                optional_word_04: None,
            },
            section_1: vec![],
            section_2: vec![LifecycleMixedRecord {
                primary: 1,
                context: record_context,
                value: coordinates,
            }],
            section_3: vec![],
            section_4: vec![],
            section_5: vec![],
            section_6: vec![],
            section_7: vec![],
            section_8: vec![],
            section_9: vec![],
            section_10: None,
            trailing_state: None,
        };
        let bytes = encode_lifecycle_mixed_packet(&packet, context).unwrap();
        assert_eq!(
            decode_lifecycle_mixed_packet(&bytes, context).unwrap(),
            packet
        );
    }
}

#[test]
fn encoder_rejects_u8_section_overflow_without_emitting_a_packet() {
    let context = LifecycleMixedCodecContext::PINNED_516_1687;
    let mut packet = all_sections();
    packet.section_1 = (0..=u8::MAX)
        .map(|primary| record(u32::from(primary), ()))
        .collect();
    assert!(encode_lifecycle_mixed_packet(&packet, context).is_err());
}
